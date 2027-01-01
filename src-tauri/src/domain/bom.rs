use std::collections::{HashMap, HashSet};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use serde_json::Value;
use uuid::Uuid;

use crate::audit::ledger::{
    append_audit_entry, check_idempotency, record_idempotency, AuditWriteParams,
};
use crate::error::{AppError, AppResult};
use crate::models::{
    AssetComponentDto, BomBlueprintDto, BomBlueprintNodeDto, ComponentActionRequest,
    ComponentHistoryDto, RepairWorkOrderDto, UserDto,
};

fn row_to_component(row: &Row<'_>) -> rusqlite::Result<AssetComponentDto> {
    Ok(AssetComponentDto {
        id: row.get(0)?,
        asset_id: row.get(1)?,
        blueprint_node_id: row.get(2)?,
        parent_component_id: row.get(3)?,
        part_code: row.get(4)?,
        subsystem: row.get(5)?,
        display_name: row.get(6)?,
        criticality: row.get(7)?,
        is_serialized: row.get::<_, i64>(8)? != 0,
        manufacturer_name: row.get(9)?,
        part_number: row.get(10)?,
        component_serial: row.get(11)?,
        is_aftermarket: row.get::<_, i64>(12)? != 0,
        condition: row.get(13)?,
        status: row.get(14)?,
        round_count: row.get(15)?,
        service_interval_rounds: row.get(16)?,
        service_interval_days: row.get(17)?,
        installed_at: row.get(18)?,
        removed_at: row.get(19)?,
        disposition: row.get(20)?,
        replaces_component_id: row.get(21)?,
        armorer_spec_notes: row.get(22)?,
        notes: row.get(23)?,
    })
}

const COMPONENT_SELECT_COLS: &str = "id, asset_id, blueprint_node_id, parent_component_id,
    part_code, subsystem, display_name, criticality, is_serialized,
    manufacturer_name, part_number, component_serial, is_aftermarket,
    condition, status, round_count, service_interval_rounds, service_interval_days,
    installed_at, removed_at, disposition, replaces_component_id, armorer_spec_notes, notes";

pub fn list_blueprints(conn: &Connection) -> AppResult<Vec<BomBlueprintDto>> {
    let mut stmt = conn.prepare(
        "SELECT b.id, b.code, b.name, b.platform_category, b.description,
                COUNT(n.id) AS node_count, b.is_builtin
         FROM bom_blueprints b
         LEFT JOIN bom_blueprint_nodes n ON n.blueprint_id = b.id
         GROUP BY b.id
         ORDER BY b.platform_category ASC, b.code ASC",
    )?;

    let rows = stmt.query_map([], |row| {
        Ok(BomBlueprintDto {
            id: row.get(0)?,
            code: row.get(1)?,
            name: row.get(2)?,
            platform_category: row.get(3)?,
            description: row.get(4)?,
            node_count: row.get(5)?,
            is_builtin: row.get::<_, i64>(6)? != 0,
        })
    })?;

    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_blueprint_nodes(
    conn: &Connection,
    blueprint_id: &str,
) -> AppResult<Vec<BomBlueprintNodeDto>> {
    // Allow lookup by either id or code
    let resolved_id: String = conn
        .query_row(
            "SELECT id FROM bom_blueprints WHERE id = ?1 OR code = ?1 LIMIT 1",
            params![blueprint_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("BOM blueprint not found: {}", blueprint_id)))?;

    let mut stmt = conn.prepare(
        "SELECT id, blueprint_id, parent_node_id, part_code, subsystem, display_name,
                criticality, is_serialized, service_interval_rounds, service_interval_days,
                armorer_spec_notes, sort_order
         FROM bom_blueprint_nodes
         WHERE blueprint_id = ?1
         ORDER BY sort_order ASC, part_code ASC",
    )?;

    let rows = stmt.query_map(params![resolved_id], |row| {
        Ok(BomBlueprintNodeDto {
            id: row.get(0)?,
            blueprint_id: row.get(1)?,
            parent_node_id: row.get(2)?,
            part_code: row.get(3)?,
            subsystem: row.get(4)?,
            display_name: row.get(5)?,
            criticality: row.get(6)?,
            is_serialized: row.get::<_, i64>(7)? != 0,
            service_interval_rounds: row.get(8)?,
            service_interval_days: row.get(9)?,
            armorer_spec_notes: row.get(10)?,
            sort_order: row.get(11)?,
        })
    })?;

    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Instantiates a BOM blueprint's nodes as live `asset_components` rows inside an active transaction.
/// Preserves hierarchical parent->child relationships and avoids duplicating already-installed part codes.
pub fn instantiate_blueprint_for_asset_tx(
    tx: &Transaction<'_>,
    asset_id: &str,
    blueprint_id: &str,
    default_manufacturer: Option<&str>,
) -> AppResult<Vec<AssetComponentDto>> {
    let nodes = get_blueprint_nodes(tx, blueprint_id)?;
    if nodes.is_empty() {
        return Ok(Vec::new());
    }

    let now = Utc::now().to_rfc3339();

    // Check existing live part_codes on this asset to avoid duplicates
    let mut existing_part_codes: HashSet<String> = HashSet::new();
    let mut node_to_comp_id: HashMap<String, String> = HashMap::new();
    {
        let mut stmt = tx.prepare(
            "SELECT id, blueprint_node_id, part_code
             FROM asset_components
             WHERE asset_id = ?1 AND removed_at IS NULL",
        )?;
        let rows = stmt.query_map(params![asset_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for r in rows {
            let (cid, bnode, pcode) = r?;
            existing_part_codes.insert(pcode);
            if let Some(bn) = bnode {
                node_to_comp_id.insert(bn, cid);
            }
        }
    }

    // Pre-assign UUIDs for all nodes to be inserted so parent_component_id resolves cleanly even out-of-order
    let mut pending_nodes: Vec<(&BomBlueprintNodeDto, String)> = Vec::new();
    for n in &nodes {
        if existing_part_codes.contains(&n.part_code) {
            continue;
        }
        let cid = Uuid::new_v4().to_string();
        node_to_comp_id.insert(n.id.clone(), cid.clone());
        pending_nodes.push((n, cid));
    }

    let mut created = Vec::with_capacity(pending_nodes.len());
    {
        let mut ins = tx.prepare(
            "INSERT INTO asset_components
             (id, asset_id, blueprint_node_id, parent_component_id, part_code, subsystem,
              display_name, criticality, is_serialized, manufacturer_name, part_number,
              component_serial, is_aftermarket, condition, status, round_count,
              service_interval_rounds, service_interval_days, installed_at, removed_at,
              disposition, replaces_component_id, armorer_spec_notes, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL, NULL, 0,
                     'serviceable', 'installed', 0, ?11, ?12, ?13, NULL, NULL, NULL, ?14, NULL)",
        )?;

        for (n, cid) in pending_nodes {
            let parent_comp_id = n
                .parent_node_id
                .as_ref()
                .and_then(|pid| node_to_comp_id.get(pid).cloned());

            ins.execute(params![
                cid,
                asset_id,
                n.id,
                parent_comp_id,
                n.part_code,
                n.subsystem,
                n.display_name,
                n.criticality,
                if n.is_serialized { 1 } else { 0 },
                default_manufacturer,
                n.service_interval_rounds,
                n.service_interval_days,
                &now,
                n.armorer_spec_notes
            ])?;

            created.push(AssetComponentDto {
                id: cid,
                asset_id: asset_id.to_string(),
                blueprint_node_id: Some(n.id.clone()),
                parent_component_id: parent_comp_id,
                part_code: n.part_code.clone(),
                subsystem: n.subsystem.clone(),
                display_name: n.display_name.clone(),
                criticality: n.criticality.clone(),
                is_serialized: n.is_serialized,
                manufacturer_name: default_manufacturer.map(|s| s.to_string()),
                part_number: None,
                component_serial: None,
                is_aftermarket: false,
                condition: "serviceable".to_string(),
                status: "installed".to_string(),
                round_count: 0,
                service_interval_rounds: n.service_interval_rounds,
                service_interval_days: n.service_interval_days,
                installed_at: now.clone(),
                removed_at: None,
                disposition: None,
                replaces_component_id: None,
                armorer_spec_notes: n.armorer_spec_notes.clone(),
                notes: None,
            });
        }
    }

    Ok(created)
}

pub fn get_asset_bom(
    conn: &Connection,
    asset_id: &str,
    include_historical: bool,
) -> AppResult<Vec<AssetComponentDto>> {
    let sql = if include_historical {
        format!(
            "SELECT {} FROM asset_components
             WHERE asset_id = ?1
             ORDER BY subsystem ASC, part_code ASC, installed_at ASC",
            COMPONENT_SELECT_COLS
        )
    } else {
        format!(
            "SELECT {} FROM asset_components
             WHERE asset_id = ?1 AND removed_at IS NULL AND status IN ('installed', 'repaired')
             ORDER BY subsystem ASC, part_code ASC, installed_at ASC",
            COMPONENT_SELECT_COLS
        )
    };

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![asset_id], row_to_component)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Point-in-time BOM reconstruction: returns the exact set of parts installed on `asset_id`
/// as of `as_of_iso` (ISO-8601 date or RFC-3339 timestamp).
pub fn get_asset_bom_at_date(
    conn: &Connection,
    asset_id: &str,
    as_of_iso: &str,
) -> AppResult<Vec<AssetComponentDto>> {
    let trimmed = as_of_iso.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "as_of_iso date/timestamp is required for historical BOM reconstruction".to_string(),
        ));
    }

    // If user passed YYYY-MM-DD, interpret as end-of-day UTC so installations on that date are visible
    let effective_ts = if trimmed.len() == 10 && !trimmed.contains('T') {
        format!("{}T23:59:59.999999999+00:00", trimmed)
    } else {
        trimmed.to_string()
    };

    let sql = format!(
        "SELECT {} FROM asset_components
         WHERE asset_id = ?1
           AND installed_at <= ?2
           AND (removed_at IS NULL OR removed_at > ?2)
         ORDER BY subsystem ASC, part_code ASC, installed_at ASC",
        COMPONENT_SELECT_COLS
    );

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![asset_id, effective_ts], row_to_component)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn assign_blueprint_to_asset(
    conn: &mut Connection,
    user: &UserDto,
    workstation_id: &str,
    client_op_id: &str,
    asset_id: &str,
    blueprint_id: &str,
) -> AppResult<Vec<AssetComponentDto>> {
    let tx = crate::db::begin_immediate(conn)?;

    if let Some(cached) = check_idempotency(&tx, client_op_id)? {
        let parsed: Vec<AssetComponentDto> = serde_json::from_str(&cached)?;
        return Ok(parsed);
    }

    let (asset_tag, site_id, mfr_name, prev_bp): (String, String, String, Option<String>) = tx
        .query_row(
            "SELECT asset_tag, site_id, manufacturer_name, blueprint_id FROM assets WHERE id = ?1",
            params![asset_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Asset not found: {}", asset_id)))?;

    let (bp_id, bp_code, bp_name): (String, String, String) = tx
        .query_row(
            "SELECT id, code, name FROM bom_blueprints WHERE id = ?1 OR code = ?1 LIMIT 1",
            params![blueprint_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Blueprint not found: {}", blueprint_id)))?;

    let now = Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE assets SET blueprint_id = ?1, row_version = row_version + 1, updated_at = ?2 WHERE id = ?3",
        params![&bp_id, &now, asset_id],
    )?;

    let newly_created =
        instantiate_blueprint_for_asset_tx(&tx, asset_id, &bp_id, Some(&mfr_name))?;

    let actor_name = format!("{} {}", user.first_name, user.last_name);
    for comp in &newly_created {
        tx.execute(
            "INSERT INTO component_history
             (id, asset_id, component_id, part_code, component_name, work_order_id, action,
              performed_by_user_id, performed_by_name, old_part_summary, new_part_summary,
              gauge_readings_json, notes, occurred_at)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, 'installed', ?6, ?7, NULL, ?8, NULL, ?9, ?10)",
            params![
                Uuid::new_v4().to_string(),
                asset_id,
                &comp.id,
                &comp.part_code,
                &comp.display_name,
                &user.id,
                &actor_name,
                format!("{} (Blueprint {})", comp.display_name, bp_code),
                format!("Instantiated from BOM blueprint {}", bp_name),
                &now
            ],
        )?;
    }

    let live_bom = get_asset_bom(&tx, asset_id, false)?;

    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &user.id,
            actor_name: &actor_name,
            actor_auth_mode: &user.auth_source,
            signature_hash: None,
            site_id: Some(&site_id),
            action_type: "BOM_BLUEPRINT_ASSIGNED",
            entity_type: "asset",
            entity_id: asset_id,
            batch_id: None,
            summary: &format!(
                "Assigned BOM blueprint {} ({}) to asset {} ({} components added)",
                bp_code,
                bp_name,
                asset_tag,
                newly_created.len()
            ),
            before_json: Some(serde_json::json!({ "blueprint_id": prev_bp }).to_string()),
            after_json: Some(
                serde_json::json!({
                    "blueprint_id": bp_id,
                    "blueprint_code": bp_code,
                    "components_added": newly_created.len(),
                    "total_live_components": live_bom.len()
                })
                .to_string(),
            ),
            reason_notes: None,
            workstation_id,
        },
    )?;

    let res_json = serde_json::to_string(&live_bom)?;
    record_idempotency(&tx, client_op_id, &res_json)?;

    tx.commit()?;
    Ok(live_bom)
}

pub fn perform_component_action(
    conn: &mut Connection,
    user: &UserDto,
    workstation_id: &str,
    req: ComponentActionRequest,
) -> AppResult<RepairWorkOrderDto> {
    let action = req.action.trim().to_lowercase();
    match action.as_str() {
        "inspect" | "clean" | "repair" | "replace" | "upgrade" | "remove" | "add" => {}
        _ => {
            return Err(AppError::Validation(format!(
                "Unsupported component action '{}'. Expected inspect, clean, repair, replace, upgrade, remove, or add.",
                req.action
            )));
        }
    }

    let tx = crate::db::begin_immediate(conn)?;

    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        let parsed: RepairWorkOrderDto = serde_json::from_str(&cached)?;
        return Ok(parsed);
    }

    let (asset_tag, asset_model, serial_number, site_id): (String, String, String, String) = tx
        .query_row(
            "SELECT asset_tag, model, serial_number, site_id FROM assets WHERE id = ?1",
            params![&req.asset_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Asset not found: {}", req.asset_id)))?;

    let now_dt = Utc::now();
    let now = now_dt.to_rfc3339();
    let actor_name = format!("{} {}", user.first_name, user.last_name);
    let wo_id = Uuid::new_v4().to_string();
    let wo_num = format!(
        "WO-{}-{}",
        now_dt.format("%Y%m%d"),
        &wo_id[..6].to_uppercase()
    );

    let gauge_str = req
        .gauge_readings_json
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;

    let work_type = match action.as_str() {
        "inspect" => "inspection",
        "clean" => "preventive_maintenance",
        "repair" => "repair",
        "replace" => "part_swap",
        "upgrade" => "upgrade",
        "remove" | "add" => "part_swap",
        _ => "repair",
    };

    let (target_comp_id, target_part_code, target_comp_name, history_action, old_summary, new_summary, before_snap, after_snap, priority) =
        if action == "add" {
            let new_comp_id = Uuid::new_v4().to_string();
            let part_code = req
                .new_part_code
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("ADD-ACC-{}", &new_comp_id[..4].to_uppercase()));
            let subsystem = req
                .new_subsystem
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Attachments & Add-Ons".to_string());
            let display_name = req
                .new_display_name
                .clone()
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    AppError::Validation("new_display_name is required when adding a component".to_string())
                })?;
            let cond = req
                .new_condition
                .clone()
                .unwrap_or_else(|| "new".to_string());
            let is_aftermarket = req.is_aftermarket.unwrap_or(true);
            let is_ser = req.new_component_serial.as_ref().map(|s| !s.trim().is_empty()).unwrap_or(false);

            tx.execute(
                "INSERT INTO asset_components
                 (id, asset_id, blueprint_node_id, parent_component_id, part_code, subsystem,
                  display_name, criticality, is_serialized, manufacturer_name, part_number,
                  component_serial, is_aftermarket, condition, status, round_count,
                  service_interval_rounds, service_interval_days, installed_at, removed_at,
                  disposition, replaces_component_id, armorer_spec_notes, notes)
                 VALUES (?1, ?2, NULL, NULL, ?3, ?4, ?5, 'OPTIC_ACCESSORY', ?6, ?7, ?8, ?9,
                         ?10, ?11, 'installed', 0, NULL, NULL, ?12, NULL, NULL, NULL, NULL, ?13)",
                params![
                    &new_comp_id,
                    &req.asset_id,
                    &part_code,
                    &subsystem,
                    &display_name,
                    if is_ser { 1 } else { 0 },
                    &req.new_manufacturer,
                    &req.new_part_number,
                    &req.new_component_serial,
                    if is_aftermarket { 1 } else { 0 },
                    &cond,
                    &now,
                    &req.notes
                ],
            )?;

            let new_sum = format_part_summary(
                req.new_manufacturer.as_deref(),
                &display_name,
                req.new_part_number.as_deref(),
                req.new_component_serial.as_deref(),
                is_aftermarket,
            );
            let after = serde_json::json!({
                "component_id": new_comp_id,
                "part_code": part_code,
                "display_name": display_name,
                "manufacturer": req.new_manufacturer,
                "part_number": req.new_part_number,
                "component_serial": req.new_component_serial,
                "condition": cond,
                "status": "installed"
            });

            (
                new_comp_id,
                part_code,
                display_name,
                "installed".to_string(),
                None,
                Some(new_sum),
                None,
                Some(after.to_string()),
                "normal".to_string(),
            )
        } else {
            let cid = req.component_id.as_deref().ok_or_else(|| {
                AppError::Validation(format!(
                    "component_id is required for component action '{}'",
                    action
                ))
            })?;

            let comp: AssetComponentDto = tx
                .query_row(
                    &format!(
                        "SELECT {} FROM asset_components WHERE id = ?1 AND asset_id = ?2",
                        COMPONENT_SELECT_COLS
                    ),
                    params![cid, &req.asset_id],
                    row_to_component,
                )
                .optional()?
                .ok_or_else(|| {
                    AppError::NotFound(format!(
                        "Component {} not found on asset {}",
                        cid, req.asset_id
                    ))
                })?;

            let before = serde_json::to_string(&comp)?;
            let old_sum = format_part_summary(
                comp.manufacturer_name.as_deref(),
                &comp.display_name,
                comp.part_number.as_deref(),
                comp.component_serial.as_deref(),
                comp.is_aftermarket,
            );
            let prio = if comp.criticality == "SAFETY_CRITICAL" {
                "safety_critical".to_string()
            } else {
                "normal".to_string()
            };

            match action.as_str() {
                "inspect" => {
                    let next_cond = req
                        .new_condition
                        .clone()
                        .unwrap_or_else(|| comp.condition.clone());
                    tx.execute(
                        "UPDATE asset_components SET condition = ?1, notes = ?2 WHERE id = ?3",
                        params![&next_cond, &req.notes, &comp.id],
                    )?;
                    tx.execute(
                        "UPDATE assets SET last_inspected_at = ?1 WHERE id = ?2",
                        params![&now, &req.asset_id],
                    )?;
                    let after = serde_json::json!({
                        "component_id": comp.id,
                        "part_code": comp.part_code,
                        "condition": next_cond,
                        "action": "inspected",
                        "function_check_passed": req.function_check_passed
                    });
                    (
                        comp.id.clone(),
                        comp.part_code.clone(),
                        comp.display_name.clone(),
                        "inspected".to_string(),
                        Some(old_sum.clone()),
                        Some(format!("Inspected — Condition: {}", next_cond)),
                        Some(before),
                        Some(after.to_string()),
                        prio,
                    )
                }
                "clean" => {
                    let next_cond = req
                        .new_condition
                        .clone()
                        .unwrap_or_else(|| comp.condition.clone());
                    tx.execute(
                        "UPDATE asset_components SET condition = ?1, notes = ?2 WHERE id = ?3",
                        params![&next_cond, &req.notes, &comp.id],
                    )?;
                    tx.execute(
                        "UPDATE assets SET last_cleaned_at = ?1 WHERE id = ?2",
                        params![&now, &req.asset_id],
                    )?;
                    let after = serde_json::json!({
                        "component_id": comp.id,
                        "part_code": comp.part_code,
                        "condition": next_cond,
                        "action": "cleaned"
                    });
                    (
                        comp.id.clone(),
                        comp.part_code.clone(),
                        comp.display_name.clone(),
                        "cleaned".to_string(),
                        Some(old_sum.clone()),
                        Some(format!("Cleaned — Condition: {}", next_cond)),
                        Some(before),
                        Some(after.to_string()),
                        prio,
                    )
                }
                "repair" => {
                    let next_cond = req.new_condition.clone().unwrap_or_else(|| {
                        if req.function_check_passed {
                            "serviceable".to_string()
                        } else {
                            "monitor".to_string()
                        }
                    });
                    tx.execute(
                        "UPDATE asset_components SET status = 'repaired', condition = ?1, notes = ?2 WHERE id = ?3",
                        params![&next_cond, &req.notes, &comp.id],
                    )?;
                    let after = serde_json::json!({
                        "component_id": comp.id,
                        "part_code": comp.part_code,
                        "status": "repaired",
                        "condition": next_cond,
                        "notes": req.notes
                    });
                    (
                        comp.id.clone(),
                        comp.part_code.clone(),
                        comp.display_name.clone(),
                        "repaired".to_string(),
                        Some(old_sum),
                        Some(format!("Repaired in-place (Condition: {})", next_cond)),
                        Some(before),
                        Some(after.to_string()),
                        prio,
                    )
                }
                "replace" | "upgrade" => {
                    let disp = req
                        .old_part_disposition
                        .clone()
                        .unwrap_or_else(|| "discarded".to_string());
                    // Archive old part preserving exact round_count & removal timestamp
                    tx.execute(
                        "UPDATE asset_components
                         SET status = 'replaced', removed_at = ?1, disposition = ?2
                         WHERE id = ?3",
                        params![&now, &disp, &comp.id],
                    )?;

                    let new_comp_id = Uuid::new_v4().to_string();
                    let new_code = req
                        .new_part_code
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| comp.part_code.clone());
                    let new_sub = req
                        .new_subsystem
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| comp.subsystem.clone());
                    let new_name = req
                        .new_display_name
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| comp.display_name.clone());
                    let new_mfr = req
                        .new_manufacturer
                        .clone()
                        .or_else(|| comp.manufacturer_name.clone());
                    let new_pn = req.new_part_number.clone();
                    let new_sn = req.new_component_serial.clone();
                    let is_aftermarket = req.is_aftermarket.unwrap_or(action == "upgrade");
                    let new_cond = req
                        .new_condition
                        .clone()
                        .unwrap_or_else(|| "new".to_string());

                    tx.execute(
                        "INSERT INTO asset_components
                         (id, asset_id, blueprint_node_id, parent_component_id, part_code, subsystem,
                          display_name, criticality, is_serialized, manufacturer_name, part_number,
                          component_serial, is_aftermarket, condition, status, round_count,
                          service_interval_rounds, service_interval_days, installed_at, removed_at,
                          disposition, replaces_component_id, armorer_spec_notes, notes)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                                 'installed', 0, ?15, ?16, ?17, NULL, NULL, ?18, ?19, ?20)",
                        params![
                            &new_comp_id,
                            &req.asset_id,
                            &comp.blueprint_node_id,
                            &comp.parent_component_id,
                            &new_code,
                            &new_sub,
                            &new_name,
                            &comp.criticality,
                            if comp.is_serialized { 1 } else { 0 },
                            &new_mfr,
                            &new_pn,
                            &new_sn,
                            if is_aftermarket { 1 } else { 0 },
                            &new_cond,
                            comp.service_interval_rounds,
                            comp.service_interval_days,
                            &now,
                            &comp.id,
                            &comp.armorer_spec_notes,
                            &req.notes
                        ],
                    )?;

                    let new_sum = format_part_summary(
                        new_mfr.as_deref(),
                        &new_name,
                        new_pn.as_deref(),
                        new_sn.as_deref(),
                        is_aftermarket,
                    );
                    let old_full = format!(
                        "{} ({} rds -> {})",
                        old_sum, comp.round_count, disp
                    );
                    let after = serde_json::json!({
                        "archived_component_id": comp.id,
                        "disposition": disp,
                        "new_component_id": new_comp_id,
                        "replaces_component_id": comp.id,
                        "part_code": new_code,
                        "manufacturer": new_mfr,
                        "part_number": new_pn,
                        "component_serial": new_sn,
                        "is_aftermarket": is_aftermarket,
                        "condition": new_cond
                    });

                    let hist_act = if action == "upgrade" {
                        "upgraded"
                    } else {
                        "replaced"
                    };

                    (
                        new_comp_id,
                        new_code,
                        new_name,
                        hist_act.to_string(),
                        Some(old_full),
                        Some(new_sum),
                        Some(before),
                        Some(after.to_string()),
                        prio,
                    )
                }
                "remove" => {
                    let disp = req
                        .old_part_disposition
                        .clone()
                        .unwrap_or_else(|| "returned_to_stock".to_string());
                    tx.execute(
                        "UPDATE asset_components
                         SET status = 'removed', removed_at = ?1, disposition = ?2, notes = ?3
                         WHERE id = ?4",
                        params![&now, &disp, &req.notes, &comp.id],
                    )?;
                    let after = serde_json::json!({
                        "component_id": comp.id,
                        "status": "removed",
                        "disposition": disp
                    });
                    (
                        comp.id.clone(),
                        comp.part_code.clone(),
                        comp.display_name.clone(),
                        "removed".to_string(),
                        Some(format!("{} ({} rds -> {})", old_sum, comp.round_count, disp)),
                        None,
                        Some(before),
                        Some(after.to_string()),
                        prio,
                    )
                }
                _ => unreachable!(),
            }
        };

    // If test-fire rounds were fired during armorer bench verification, increment asset & all live components
    if let Some(tf_rounds) = req.test_fire_rounds {
        if tf_rounds > 0 {
            tx.execute(
                "UPDATE assets SET round_count = round_count + ?1 WHERE id = ?2",
                params![tf_rounds, &req.asset_id],
            )?;
            tx.execute(
                "UPDATE asset_components SET round_count = round_count + ?1
                 WHERE asset_id = ?2 AND removed_at IS NULL",
                params![tf_rounds, &req.asset_id],
            )?;
        }
    }

    // Bump asset updated_at & row_version
    tx.execute(
        "UPDATE assets SET row_version = row_version + 1, updated_at = ?1 WHERE id = ?2",
        params![&now, &req.asset_id],
    )?;

    let summary = format!(
        "{}: {} [{}] on {}",
        capitalize(&history_action),
        target_comp_name,
        target_part_code,
        asset_tag
    );

    tx.execute(
        "INSERT INTO repair_work_orders
         (id, work_order_number, asset_id, batch_id, work_type, status, priority, summary,
          armorer_user_id, armorer_name, gauge_readings_json, function_check_passed,
          labor_minutes, parts_cost, detailed_notes, created_at, completed_at)
         VALUES (?1, ?2, ?3, NULL, ?4, 'completed', ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)",
        params![
            &wo_id,
            &wo_num,
            &req.asset_id,
            work_type,
            &priority,
            &summary,
            &user.id,
            &actor_name,
            &gauge_str,
            if req.function_check_passed { 1 } else { 0 },
            req.labor_minutes,
            req.parts_cost,
            &req.notes,
            &now
        ],
    )?;

    tx.execute(
        "INSERT INTO component_history
         (id, asset_id, component_id, part_code, component_name, work_order_id, action,
          performed_by_user_id, performed_by_name, old_part_summary, new_part_summary,
          gauge_readings_json, notes, occurred_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            Uuid::new_v4().to_string(),
            &req.asset_id,
            &target_comp_id,
            &target_part_code,
            &target_comp_name,
            &wo_id,
            &history_action,
            &user.id,
            &actor_name,
            &old_summary,
            &new_summary,
            &gauge_str,
            &req.notes,
            &now
        ],
    )?;

    let audit_action = format!("COMPONENT_{}", history_action.to_uppercase());
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &user.id,
            actor_name: &actor_name,
            actor_auth_mode: &user.auth_source,
            signature_hash: None,
            site_id: Some(&site_id),
            action_type: &audit_action,
            entity_type: "asset_component",
            entity_id: &target_comp_id,
            batch_id: None,
            summary: &summary,
            before_json: before_snap,
            after_json: after_snap,
            reason_notes: Some(&req.notes),
            workstation_id,
        },
    )?;

    let dto = RepairWorkOrderDto {
        id: wo_id,
        work_order_number: wo_num,
        asset_id: req.asset_id,
        asset_tag,
        asset_model,
        serial_number,
        batch_id: None,
        work_type: work_type.to_string(),
        status: "completed".to_string(),
        priority,
        summary,
        armorer_user_id: user.id.clone(),
        armorer_name: actor_name,
        gauge_readings_json: req.gauge_readings_json,
        function_check_passed: Some(req.function_check_passed),
        labor_minutes: req.labor_minutes,
        parts_cost: req.parts_cost,
        detailed_notes: req.notes,
        created_at: now.clone(),
        completed_at: Some(now),
    };

    let res_json = serde_json::to_string(&dto)?;
    record_idempotency(&tx, &req.client_op_id, &res_json)?;

    tx.commit()?;
    Ok(dto)
}

pub fn get_component_history(
    conn: &Connection,
    asset_id: &str,
) -> AppResult<Vec<ComponentHistoryDto>> {
    let mut stmt = conn.prepare(
        "SELECT id, asset_id, component_id, part_code, component_name, work_order_id,
                action, performed_by_user_id, performed_by_name, old_part_summary,
                new_part_summary, gauge_readings_json, notes, occurred_at
         FROM component_history
         WHERE asset_id = ?1
         ORDER BY occurred_at DESC, id DESC",
    )?;

    let rows = stmt.query_map(params![asset_id], |row| {
        let gauge_raw: Option<String> = row.get(11)?;
        let gauge_val: Option<Value> = gauge_raw
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok());
        Ok(ComponentHistoryDto {
            id: row.get(0)?,
            asset_id: row.get(1)?,
            component_id: row.get(2)?,
            part_code: row.get(3)?,
            component_name: row.get(4)?,
            work_order_id: row.get(5)?,
            action: row.get(6)?,
            performed_by_user_id: row.get(7)?,
            performed_by_name: row.get(8)?,
            old_part_summary: row.get(9)?,
            new_part_summary: row.get(10)?,
            gauge_readings_json: gauge_val,
            notes: row.get(12)?,
            occurred_at: row.get(13)?,
        })
    })?;

    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Smart heuristic to map an imported or newly created asset to its best-fitting built-in BOM blueprint.
pub(crate) fn auto_select_blueprint_code(
    category: &str,
    manufacturer: &str,
    model: &str,
    action_type: Option<&str>,
) -> Option<&'static str> {
    let cat = category.to_lowercase();
    let mfr = manufacturer.to_lowercase();
    let mdl = model.to_lowercase();
    let act = action_type.unwrap_or("").to_lowercase();

    match cat.as_str() {
        "rifle" => {
            if mdl.contains("10/22") || mdl.contains("10-22") || mdl.contains("22 lr") || act.contains("rimfire") {
                Some("BP-RIFLE-RIMFIRE")
            } else if act.contains("bolt") || mdl.contains("700") || mdl.contains("t3x") || mdl.contains("tikka") || mdl.contains("110") || mdl.contains("bergara") {
                Some("BP-RIFLE-BOLT")
            } else if act.contains("lever") || mfr.contains("henry") || mfr.contains("marlin") || mdl.contains("336") || mdl.contains("1895") {
                Some("BP-RIFLE-LEVER")
            } else if mdl.contains("ar-10") || mdl.contains("ar10") || mdl.contains("sr-25") || mdl.contains("sr25") || mdl.contains("mars-h") || mdl.contains("mws") || mdl.contains("scar 17") || mdl.contains("m110") {
                Some("BP-AR10-DI")
            } else if act.contains("piston") || mfr.contains("lwrc") || mfr.contains("pws") || mdl.contains("416") || mdl.contains("mcx") || mdl.contains("mr556") {
                Some("BP-AR15-PISTON")
            } else {
                Some("BP-AR15-DI")
            }
        }
        "pistol" => {
            if mfr.contains("glock") || mdl.contains("g17") || mdl.contains("g19") || mdl.contains("g45") || mdl.contains("g47") || mdl.contains("glock") {
                Some("BP-PISTOL-GLOCK")
            } else if mdl.contains("p320") || mdl.contains("p365") || mdl.contains("m17") || mdl.contains("m18") || mdl.contains("m&p") || mdl.contains("pdp") || act.contains("modular") {
                Some("BP-PISTOL-MODULAR")
            } else if act.contains("hammer") || mdl.contains("1911") || mdl.contains("2011") || mdl.contains("92") || mdl.contains("m9") || mdl.contains("p226") || mdl.contains("p229") || mdl.contains("cz 75") || mfr.contains("staccato") {
                Some("BP-PISTOL-HAMMER")
            } else {
                Some("BP-PISTOL-GLOCK")
            }
        }
        "revolver" => Some("BP-REVOLVER-DA"),
        "shotgun" => {
            if act.contains("semi") || mfr.contains("benelli") || mdl.contains("1301") || mdl.contains("1100") || mdl.contains("11-87") || mdl.contains("a300") || mdl.contains("m4") {
                Some("BP-SHOTGUN-SEMI")
            } else {
                Some("BP-SHOTGUN-PUMP")
            }
        }
        "smg_pcc" => Some("BP-PCC-SMG"),
        "launcher" => Some("BP-LAUNCHER-LL"),
        "crossbow" => Some("BP-CROSSBOW"),
        "knife" => {
            if act.contains("fold") || mdl.contains("para") || mdl.contains("bugout") || mdl.contains("griptilian") || mdl.contains("folder") || mdl.contains("pm2") {
                Some("BP-KNIFE-FOLDER")
            } else {
                Some("BP-KNIFE-FIXED")
            }
        }
        "optic" => Some("BP-OPTIC"),
        "suppressor" => Some("BP-SUPPRESSOR"),
        _ => None,
    }
}

pub(crate) fn format_part_summary(
    mfr: Option<&str>,
    name: &str,
    pn: Option<&str>,
    sn: Option<&str>,
    aftermarket: bool,
) -> String {
    let mut parts = Vec::new();
    if let Some(m) = mfr.filter(|s| !s.trim().is_empty()) {
        parts.push(m.to_string());
    }
    parts.push(name.to_string());
    if let Some(p) = pn.filter(|s| !s.trim().is_empty()) {
        parts.push(format!("PN: {}", p));
    }
    if let Some(s) = sn.filter(|s| !s.trim().is_empty()) {
        parts.push(format!("SN: {}", s));
    }
    if aftermarket {
        parts.push("[Aftermarket]".to_string());
    }
    parts.join(" ")
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
    }
}
