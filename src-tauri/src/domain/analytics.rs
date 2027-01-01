use chrono::Utc;
use rusqlite::Connection;

use crate::domain::transfers::list_transfers;
use crate::error::AppResult;
use crate::models::{DashboardAnalyticsDto, NamedCount, RelationalFlowEdge};

pub fn get_dashboard_analytics(
    conn: &Connection,
    site_id: Option<String>,
) -> AppResult<DashboardAnalyticsDto> {
    let site_filter = site_id.filter(|s| !s.trim().is_empty());
    let mut site_params: Vec<rusqlite::types::Value> = Vec::new();
    let site_where = if let Some(ref sid) = site_filter {
        site_params.push(rusqlite::types::Value::Text(sid.clone()));
        " AND a.site_id = ?1"
    } else {
        ""
    };

    let count_with_status = |extra: &str| -> AppResult<i64> {
        let sql = format!("SELECT COUNT(*) FROM assets a WHERE 1=1 {site_where} {extra}");
        let cnt: i64 = conn.query_row(
            &sql,
            rusqlite::params_from_iter(site_params.iter()),
            |r| r.get(0),
        )?;
        Ok(cnt)
    };

    let total_assets = count_with_status("AND a.status != 'retired'")?;
    let in_vault = count_with_status("AND a.status = 'in_vault'")?;
    let checked_out = count_with_status("AND a.status = 'checked_out'")?;
    let in_repair = count_with_status("AND a.status = 'in_repair'")?;
    let in_transit_or_temp =
        count_with_status("AND a.status IN ('in_transit', 'temp_transferred')")?;
    let retired = count_with_status("AND a.status = 'retired'")?;

    let now_iso = Utc::now().to_rfc3339();

    // Overdue checkouts: checked_out assets whose latest checkout transaction has expected_return_at < now
    let overdue_checkouts: i64 = {
        let mut p = site_params.clone();
        p.push(rusqlite::types::Value::Text(now_iso.clone()));
        let now_idx = p.len();
        let sql = format!(
            "SELECT COUNT(*) FROM assets a
             WHERE a.status = 'checked_out' {site_where}
               AND EXISTS (
                   SELECT 1 FROM custody_transactions c
                   WHERE c.asset_id = a.id AND c.action = 'checkout'
                     AND c.expected_return_at IS NOT NULL AND c.expected_return_at < ?{now_idx}
                     AND c.occurred_at = (
                         SELECT MAX(c2.occurred_at) FROM custody_transactions c2 WHERE c2.asset_id = a.id
                     )
               )"
        );
        conn.query_row(&sql, rusqlite::params_from_iter(p.iter()), |r| r.get(0))?
    };

    let active_temp_transfers = list_transfers(conn, site_filter.clone(), Some("active_temp".to_string()))?;
    let expiring_transfers = active_temp_transfers
        .iter()
        .filter(|t| t.is_expiring_soon || t.is_overdue)
        .count() as i64;

    let overdue_maintenance: i64 = {
        let mut p = site_params.clone();
        p.push(rusqlite::types::Value::Text(now_iso));
        let now_idx = p.len();
        let sql = format!(
            "SELECT COUNT(*) FROM maintenance_tasks t
             JOIN assets a ON a.id = t.asset_id
             WHERE (t.status = 'overdue' OR (t.status = 'pending' AND t.due_at < ?{now_idx})) {site_where}"
        );
        conn.query_row(&sql, rusqlite::params_from_iter(p.iter()), |r| r.get(0))?
    };

    let low_stock_ammo_lots: i64 = if let Some(ref sid) = site_filter {
        conn.query_row(
            "SELECT COUNT(*) FROM ammo_lots WHERE site_id = ?1 AND qty_rounds <= low_stock_threshold",
            rusqlite::params![sid],
            |r| r.get(0),
        )?
    } else {
        conn.query_row(
            "SELECT COUNT(*) FROM ammo_lots WHERE qty_rounds <= low_stock_threshold",
            [],
            |r| r.get(0),
        )?
    };

    // By site
    let by_site: Vec<NamedCount> = {
        let sql = format!(
            "SELECT s.name, s.id, COUNT(a.id),
                    SUM(CASE WHEN a.status = 'checked_out' THEN 1 ELSE 0 END)
             FROM sites s
             LEFT JOIN assets a ON a.site_id = s.id AND a.status != 'retired'
             WHERE s.active = 1 {}
             GROUP BY s.id, s.name
             ORDER BY COUNT(a.id) DESC, s.name ASC",
            if site_filter.is_some() {
                "AND s.id = ?1"
            } else {
                ""
            }
        );
        let mut stmt = conn.prepare(&sql)?;
        let out = stmt
            .query_map(rusqlite::params_from_iter(site_params.iter()), |r| {
                Ok(NamedCount {
                    label: r.get(0)?,
                    id: r.get(1)?,
                    count: r.get(2)?,
                    secondary_count: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        out
    };

    // By category
    let by_category: Vec<NamedCount> = {
        let sql = format!(
            "SELECT a.category, COUNT(*)
             FROM assets a
             WHERE a.status != 'retired' {site_where}
             GROUP BY a.category
             ORDER BY COUNT(*) DESC, a.category ASC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let out = stmt
            .query_map(rusqlite::params_from_iter(site_params.iter()), |r| {
                Ok(NamedCount {
                    label: r.get(0)?,
                    id: None,
                    count: r.get(1)?,
                    secondary_count: None,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        out
    };

    // By caliber (top 15)
    let by_caliber: Vec<NamedCount> = {
        let sql = format!(
            "SELECT COALESCE(NULLIF(a.caliber_name, ''), 'Non-Firearm / N/A'), a.caliber_id, COUNT(*)
             FROM assets a
             WHERE a.status != 'retired' {site_where}
             GROUP BY COALESCE(NULLIF(a.caliber_name, ''), 'Non-Firearm / N/A'), a.caliber_id
             ORDER BY COUNT(*) DESC
             LIMIT 15"
        );
        let mut stmt = conn.prepare(&sql)?;
        let out = stmt
            .query_map(rusqlite::params_from_iter(site_params.iter()), |r| {
                Ok(NamedCount {
                    label: r.get(0)?,
                    id: r.get(1)?,
                    count: r.get(2)?,
                    secondary_count: None,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        out
    };

    // By manufacturer (top 15)
    let by_manufacturer: Vec<NamedCount> = {
        let sql = format!(
            "SELECT a.manufacturer_name, a.manufacturer_id, COUNT(*)
             FROM assets a
             WHERE a.status != 'retired' {site_where}
             GROUP BY a.manufacturer_name, a.manufacturer_id
             ORDER BY COUNT(*) DESC
             LIMIT 15"
        );
        let mut stmt = conn.prepare(&sql)?;
        let out = stmt
            .query_map(rusqlite::params_from_iter(site_params.iter()), |r| {
                Ok(NamedCount {
                    label: r.get(0)?,
                    id: r.get(1)?,
                    count: r.get(2)?,
                    secondary_count: None,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        out
    };

    // Relational Flow Edges: Site -> Category -> Status -> Custodian / Repair
    let mut relational_flows: Vec<RelationalFlowEdge> = Vec::new();

    // 1. Site -> Category
    {
        let sql = format!(
            "SELECT s.name, a.category, COUNT(*)
             FROM assets a
             JOIN sites s ON s.id = a.site_id
             WHERE a.status != 'retired' {site_where}
             GROUP BY s.name, a.category
             ORDER BY COUNT(*) DESC
             LIMIT 40"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(site_params.iter()), |r| {
            Ok(RelationalFlowEdge {
                source_type: "site".to_string(),
                source_label: r.get(0)?,
                target_type: "category".to_string(),
                target_label: r.get(1)?,
                status: "active".to_string(),
                count: r.get(2)?,
            })
        })?;
        for r in rows {
            relational_flows.push(r?);
        }
    }

    // 2. Category -> Status
    {
        let sql = format!(
            "SELECT a.category, a.status, COUNT(*)
             FROM assets a
             WHERE a.status != 'retired' {site_where}
             GROUP BY a.category, a.status
             ORDER BY COUNT(*) DESC
             LIMIT 40"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(site_params.iter()), |r| {
            let st: String = r.get(1)?;
            Ok(RelationalFlowEdge {
                source_type: "category".to_string(),
                source_label: r.get(0)?,
                target_type: "status".to_string(),
                target_label: st.clone(),
                status: st,
                count: r.get(2)?,
            })
        })?;
        for r in rows {
            relational_flows.push(r?);
        }
    }

    // 3. Status -> Custodian / Repair Bench
    {
        let sql = format!(
            "SELECT a.status,
                    CASE
                        WHEN a.status = 'checked_out' THEN COALESCE(NULLIF(a.assigned_user_name, ''), 'Assigned Officer')
                        WHEN a.status = 'in_repair' THEN 'Armorer Repair Bench'
                        WHEN a.status = 'temp_transferred' THEN 'Temp Host Site'
                        WHEN a.status = 'in_transit' THEN 'In Transit Courier'
                        ELSE 'Armory Vault Storage'
                    END AS dest_label,
                    COUNT(*)
             FROM assets a
             WHERE a.status != 'retired' {site_where}
             GROUP BY a.status, dest_label
             ORDER BY COUNT(*) DESC
             LIMIT 30"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(site_params.iter()), |r| {
            let st: String = r.get(0)?;
            Ok(RelationalFlowEdge {
                source_type: "status".to_string(),
                source_label: st.clone(),
                target_type: if st == "in_repair" {
                    "repair".to_string()
                } else {
                    "custodian".to_string()
                },
                target_label: r.get(1)?,
                status: st,
                count: r.get(2)?,
            })
        })?;
        for r in rows {
            relational_flows.push(r?);
        }
    }

    Ok(DashboardAnalyticsDto {
        total_assets,
        in_vault,
        checked_out,
        in_repair,
        in_transit_or_temp,
        retired,
        overdue_checkouts,
        expiring_transfers,
        overdue_maintenance,
        low_stock_ammo_lots,
        by_site,
        by_category,
        by_caliber,
        by_manufacturer,
        relational_flows,
        active_temp_transfers,
    })
}
