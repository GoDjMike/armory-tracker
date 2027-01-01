use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use uuid::Uuid;

use crate::audit::ledger::{
    append_audit_entry, check_idempotency, record_idempotency, AuditWriteParams,
};
use crate::domain::bom::format_part_summary;
use crate::error::{AppError, AppResult};
use crate::models::{BulkRepairUpgradeRequest, RepairWorkOrderDto, UserDto};

pub fn list_repair_work_orders(
    conn: &Connection,
    asset_id: Option<&str>,
    limit: i64,
) -> AppResult<Vec<RepairWorkOrderDto>> {
    let clamped_limit = limit.clamp(1, 1000);
    let mut out = Vec::new();

    let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<RepairWorkOrderDto> {
        let gauge_raw: Option<String> = row.get(10)?;
        let gauge_val: Option<Value> = gauge_raw
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok());
        let fc_int: Option<i64> = row.get(11)?;
        Ok(RepairWorkOrderDto {
            id: row.get(0)?,
            work_order_number: row.get(1)?,
            asset_id: row.get(2)?,
            asset_tag: row.get(3)?,
            asset_model: row.get(4)?,
            serial_number: row.get(5)?,
            batch_id: row.get(6)?,
            work_type: row.get(7)?,
            status: row.get(8)?,
            priority: row.get(9)?,
            gauge_readings_json: gauge_val,
            function_check_passed: fc_int.map(|v| v != 0),
            summary: row.get(12)?,
            armorer_user_id: row.get(13)?,
            armorer_name: row.get(14)?,
            labor_minutes: row.get(15)?,
            parts_cost: row.get(16)?,
            detailed_notes: row.get(17)?,
            created_at: row.get(18)?,
            completed_at: row.get(19)?,
        })
    };

    if let Some(aid) = asset_id {
        let mut stmt = conn.prepare(
            "SELECT r.id, r.work_order_number, r.asset_id, a.asset_tag, a.model, a.serial_number,
                    r.batch_id, r.work_type, r.status, r.priority, r.gauge_readings_json,
                    r.function_check_passed, r.summary, r.armorer_user_id, r.armorer_name,
                    r.labor_minutes, r.parts_cost, r.detailed_notes, r.created_at, r.completed_at
             FROM repair_work_orders r
             JOIN assets a ON a.id = r.asset_id
             WHERE r.asset_id = ?1
             ORDER BY r.created_at DESC, r.id DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![aid, clamped_limit], map_row)?;
        for r in rows {
            out.push(r?);
        }
    } else {
        let mut stmt = conn.prepare(
            "SELECT r.id, r.work_order_number, r.asset_id, a.asset_tag, a.model, a.serial_number,
                    r.batch_id, r.work_type, r.status, r.priority, r.gauge_readings_json,
                    r.function_check_passed, r.summary, r.armorer_user_id, r.armorer_name,
                    r.labor_minutes, r.parts_cost, r.detailed_notes, r.created_at, r.completed_at
             FROM repair_work_orders r
             JOIN assets a ON a.id = r.asset_id
             ORDER BY r.created_at DESC, r.id DESC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![clamped_limit], map_row)?;
        for r in rows {
            out.push(r?);
        }
    }

    Ok(out)
}

pub fn execute_bulk_repair_upgrade(
    conn: &mut Connection,
    user: &UserDto,
    workstation_id: &str,
    req: BulkRepairUpgradeRequest,
) -> AppResult<Vec<RepairWorkOrderDto>> {
    if req.asset_ids.is_empty() {
        return Err(AppError::Validation(
            "At least one asset must be selected for bulk repair/upgrade".to_string(),
        ));
    }

    let action = req.component_action.trim().to_lowercase();
    match action.as_str() {
        "inspect" | "clean" | "repair" | "replace" | "upgrade" => {}
        _ => {
            return Err(AppError::Validation(format!(
                "Invalid bulk component_action '{}'. Expected inspect, clean, repair, replace, or upgrade.",
                req.component_action
            )));
        }
    }

    let tx = crate::db::begin_immediate(conn)?;

    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        let parsed: Vec<RepairWorkOrderDto> = serde_json::from_str(&cached)?;
        return Ok(parsed);
    }

    let now_dt = Utc::now();
    let now = now_dt.to_rfc3339();
    let actor_name = format!("{} {}", user.first_name, user.last_name);
    let batch_id = format!(
        "BATCH-{}-{}",
        now_dt.format("%Y%m%d"),
        &Uuid::new_v4().to_string()[..6].to_uppercase()
    );
    let target_code = req
        .target_part_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut results = Vec::with_capacity(req.asset_ids.len());

    for (idx, asset_id) in req.asset_ids.iter().enumerate() {
        let (asset_tag, asset_model, serial_number, site_id): (String, String, String, String) = tx
            .query_row(
                "SELECT asset_tag, model, serial_number, site_id FROM assets WHERE id = ?1",
                params![asset_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("Asset not found: {}", asset_id)))?;

        let wo_id = Uuid::new_v4().to_string();
        let wo_num = format!(
            "WO-{}-{}-{:02}",
            now_dt.format("%Y%m%d"),
            &batch_id[batch_id.len() - 4..],
            idx + 1
        );

        let mut priority = "normal".to_string();
        let mut matched_comp_info: Option<(String, String, String)> = None; // (comp_id, part_code, display_name)
        let mut before_json: Option<String> = None;
        let mut after_json: Option<String> = None;

        if let Some(pcode) = target_code {
            // Find active installed component matching part_code (case-insensitive)
            let comp_row: Option<(
                String,
                Option<String>,
                Option<String>,
                String,
                String,
                String,
                String,
                i64,
                Option<String>,
                Option<String>,
                Option<String>,
                i64,
                i64,
                Option<i64>,
                Option<i64>,
                Option<String>,
            )> = tx
                .query_row(
                    "SELECT id, blueprint_node_id, parent_component_id, part_code, subsystem,
                            display_name, criticality, is_serialized, manufacturer_name, part_number,
                            component_serial, is_aftermarket, round_count, service_interval_rounds,
                            service_interval_days, armorer_spec_notes
                     FROM asset_components
                     WHERE asset_id = ?1 AND UPPER(part_code) = UPPER(?2) AND removed_at IS NULL
                     LIMIT 1",
                    params![asset_id, pcode],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                            r.get(6)?,
                            r.get(7)?,
                            r.get(8)?,
                            r.get(9)?,
                            r.get(10)?,
                            r.get(11)?,
                            r.get(12)?,
                            r.get(13)?,
                            r.get(14)?,
                            r.get(15)?,
                        ))
                    },
                )
                .optional()?;

            if let Some((
                cid,
                bnode,
                parent_cid,
                exact_code,
                subsystem,
                display_name,
                criticality,
                is_serialized,
                old_mfr,
                old_pn,
                old_sn,
                old_aftermarket,
                old_rounds,
                int_rounds,
                int_days,
                spec_notes,
            )) = comp_row
            {
                if criticality == "SAFETY_CRITICAL" {
                    priority = "safety_critical".to_string();
                }

                let old_sum = format_part_summary(
                    old_mfr.as_deref(),
                    &display_name,
                    old_pn.as_deref(),
                    old_sn.as_deref(),
                    old_aftermarket != 0,
                );
                before_json = Some(
                    serde_json::json!({
                        "component_id": cid,
                        "part_code": exact_code,
                        "manufacturer": old_mfr,
                        "part_number": old_pn,
                        "round_count": old_rounds
                    })
                    .to_string(),
                );

                let (hist_comp_id, hist_action, old_part_summary, new_part_summary) =
                    match action.as_str() {
                        "inspect" => {
                            tx.execute(
                                "UPDATE asset_components SET condition = 'serviceable', notes = ?1 WHERE id = ?2",
                                params![&req.detailed_notes, &cid],
                            )?;
                            tx.execute(
                                "UPDATE assets SET last_inspected_at = ?1 WHERE id = ?2",
                                params![&now, asset_id],
                            )?;
                            after_json = Some(
                                serde_json::json!({ "component_id": cid, "action": "inspected" })
                                    .to_string(),
                            );
                            (
                                cid.clone(),
                                "inspected",
                                Some(old_sum),
                                Some("Bulk Inspected — Serviceable".to_string()),
                            )
                        }
                        "clean" => {
                            tx.execute(
                                "UPDATE asset_components SET notes = ?1 WHERE id = ?2",
                                params![&req.detailed_notes, &cid],
                            )?;
                            tx.execute(
                                "UPDATE assets SET last_cleaned_at = ?1 WHERE id = ?2",
                                params![&now, asset_id],
                            )?;
                            after_json = Some(
                                serde_json::json!({ "component_id": cid, "action": "cleaned" })
                                    .to_string(),
                            );
                            (
                                cid.clone(),
                                "cleaned",
                                Some(old_sum),
                                Some("Bulk Cleaned".to_string()),
                            )
                        }
                        "repair" => {
                            let cond = if req.function_check_passed {
                                "serviceable"
                            } else {
                                "monitor"
                            };
                            tx.execute(
                                "UPDATE asset_components SET status = 'repaired', condition = ?1, notes = ?2 WHERE id = ?3",
                                params![cond, &req.detailed_notes, &cid],
                            )?;
                            after_json = Some(
                                serde_json::json!({ "component_id": cid, "status": "repaired", "condition": cond })
                                    .to_string(),
                            );
                            (
                                cid.clone(),
                                "repaired",
                                Some(old_sum),
                                Some(format!("Bulk Repaired ({})", cond)),
                            )
                        }
                        "replace" | "upgrade" => {
                            let disp = req
                                .old_part_disposition
                                .clone()
                                .unwrap_or_else(|| "discarded".to_string());
                            tx.execute(
                                "UPDATE asset_components SET status = 'replaced', removed_at = ?1, disposition = ?2 WHERE id = ?3",
                                params![&now, &disp, &cid],
                            )?;

                            let new_cid = Uuid::new_v4().to_string();
                            let new_mfr = req.new_manufacturer.clone().or(old_mfr);
                            let new_pn = req.new_part_number.clone();
                            let is_aft = req.is_aftermarket.unwrap_or(action == "upgrade");

                            tx.execute(
                                "INSERT INTO asset_components
                                 (id, asset_id, blueprint_node_id, parent_component_id, part_code, subsystem,
                                  display_name, criticality, is_serialized, manufacturer_name, part_number,
                                  component_serial, is_aftermarket, condition, status, round_count,
                                  service_interval_rounds, service_interval_days, installed_at, removed_at,
                                  disposition, replaces_component_id, armorer_spec_notes, notes)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, NULL, ?12,
                                         'new', 'installed', 0, ?13, ?14, ?15, NULL, NULL, ?16, ?17, ?18)",
                                params![
                                    &new_cid,
                                    asset_id,
                                    &bnode,
                                    &parent_cid,
                                    &exact_code,
                                    &subsystem,
                                    &display_name,
                                    &criticality,
                                    is_serialized,
                                    &new_mfr,
                                    &new_pn,
                                    if is_aft { 1 } else { 0 },
                                    int_rounds,
                                    int_days,
                                    &now,
                                    &cid,
                                    &spec_notes,
                                    &req.detailed_notes
                                ],
                            )?;

                            let new_sum = format_part_summary(
                                new_mfr.as_deref(),
                                &display_name,
                                new_pn.as_deref(),
                                None,
                                is_aft,
                            );
                            after_json = Some(
                                serde_json::json!({
                                    "archived_component_id": cid,
                                    "disposition": disp,
                                    "new_component_id": new_cid,
                                    "manufacturer": new_mfr,
                                    "part_number": new_pn,
                                    "is_aftermarket": is_aft
                                })
                                .to_string(),
                            );
                            let h_act = if action == "upgrade" {
                                "upgraded"
                            } else {
                                "replaced"
                            };
                            (
                                new_cid,
                                h_act,
                                Some(format!("{} ({} rds -> {})", old_sum, old_rounds, disp)),
                                Some(new_sum),
                            )
                        }
                        _ => unreachable!(),
                    };

                tx.execute(
                    "INSERT INTO component_history
                     (id, asset_id, component_id, part_code, component_name, work_order_id, action,
                      performed_by_user_id, performed_by_name, old_part_summary, new_part_summary,
                      gauge_readings_json, notes, occurred_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, NULL, ?12, ?13)",
                    params![
                        Uuid::new_v4().to_string(),
                        asset_id,
                        &hist_comp_id,
                        &exact_code,
                        &display_name,
                        &wo_id,
                        hist_action,
                        &user.id,
                        &actor_name,
                        &old_part_summary,
                        &new_part_summary,
                        &req.detailed_notes,
                        &now
                    ],
                )?;

                matched_comp_info = Some((hist_comp_id, exact_code, display_name));
            }
        } else {
            // Asset-level bulk maintenance (no specific part code targeted)
            if action == "clean" {
                tx.execute(
                    "UPDATE assets SET last_cleaned_at = ?1 WHERE id = ?2",
                    params![&now, asset_id],
                )?;
            } else if action == "inspect" {
                tx.execute(
                    "UPDATE assets SET last_inspected_at = ?1 WHERE id = ?2",
                    params![&now, asset_id],
                )?;
            }
        }

        tx.execute(
            "UPDATE assets SET row_version = row_version + 1, updated_at = ?1 WHERE id = ?2",
            params![&now, asset_id],
        )?;

        let wo_summary = if let Some((_, ref pcode, ref pname)) = matched_comp_info {
            format!("{} — {} [{}]", req.summary, pname, pcode)
        } else {
            req.summary.clone()
        };

        tx.execute(
            "INSERT INTO repair_work_orders
             (id, work_order_number, asset_id, batch_id, work_type, status, priority, summary,
              armorer_user_id, armorer_name, gauge_readings_json, function_check_passed,
              labor_minutes, parts_cost, detailed_notes, created_at, completed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, 'completed', ?6, ?7, ?8, ?9, NULL, ?10, NULL, NULL, ?11, ?12, ?12)",
            params![
                &wo_id,
                &wo_num,
                asset_id,
                &batch_id,
                &req.work_type,
                &priority,
                &wo_summary,
                &user.id,
                &actor_name,
                if req.function_check_passed { 1 } else { 0 },
                &req.detailed_notes,
                &now
            ],
        )?;

        append_audit_entry(
            &tx,
            AuditWriteParams {
                actor_user_id: &user.id,
                actor_name: &actor_name,
                actor_auth_mode: &user.auth_source,
                signature_hash: None,
                site_id: Some(&site_id),
                action_type: "BULK_REPAIR_UPGRADE",
                entity_type: "asset",
                entity_id: asset_id,
                batch_id: Some(&batch_id),
                summary: &format!("[{}] {}: {}", batch_id, asset_tag, wo_summary),
                before_json,
                after_json: after_json.or_else(|| {
                    Some(
                        serde_json::json!({
                            "work_order_number": wo_num,
                            "work_type": req.work_type,
                            "component_action": action,
                            "target_part_code": target_code,
                            "function_check_passed": req.function_check_passed
                        })
                        .to_string(),
                    )
                }),
                reason_notes: Some(&req.detailed_notes),
                workstation_id,
            },
        )?;

        results.push(RepairWorkOrderDto {
            id: wo_id,
            work_order_number: wo_num,
            asset_id: asset_id.clone(),
            asset_tag,
            asset_model,
            serial_number,
            batch_id: Some(batch_id.clone()),
            work_type: req.work_type.clone(),
            status: "completed".to_string(),
            priority,
            summary: wo_summary,
            armorer_user_id: user.id.clone(),
            armorer_name: actor_name.clone(),
            gauge_readings_json: None,
            function_check_passed: Some(req.function_check_passed),
            labor_minutes: None,
            parts_cost: None,
            detailed_notes: req.detailed_notes.clone(),
            created_at: now.clone(),
            completed_at: Some(now.clone()),
        });
    }

    let res_json = serde_json::to_string(&results)?;
    record_idempotency(&tx, &req.client_op_id, &res_json)?;

    tx.commit()?;
    Ok(results)
}
