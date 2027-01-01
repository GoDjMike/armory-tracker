use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use uuid::Uuid;

use crate::audit::ledger::{
    append_audit_entry, check_idempotency, record_idempotency, AuditWriteParams,
};
use crate::auth::local::{full_name, get_user_by_id};
use crate::auth::rbac::{require_permission, Permission};
use crate::db::begin_immediate;
use crate::domain::filter_engine::compile_filter_group;
use crate::domain::transfers::evaluate_transfer_expirations_tx;
use crate::error::{AppError, AppResult};
use crate::models::{
    CreateMaintenanceScheduleRequest, FilterRuleGroup, MaintenanceScheduleDto, MaintenanceTaskDto,
    NotificationDto, UserDto,
};
use crate::sync::engine::record_local_sync_op_tx;

fn query_matching_asset_ids(
    conn: &Connection,
    ast: &FilterRuleGroup,
) -> AppResult<Vec<(String, String, i64, Option<String>)>> {
    let mut values = Vec::new();
    let where_clause = compile_filter_group(ast, "a", &mut values)?;
    let sql = format!(
        "SELECT a.id, a.asset_tag, a.round_count, a.last_cleaned_at
         FROM assets a
         JOIN sites s ON s.id = a.site_id
         WHERE a.status != 'retired' AND ({where_clause})"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

fn asset_matches_filter(conn: &Connection, asset_id: &str, ast: &FilterRuleGroup) -> AppResult<bool> {
    let mut values = vec![rusqlite::types::Value::Text(asset_id.to_string())];
    let where_clause = compile_filter_group(ast, "a", &mut values)?;
    let sql = format!(
        "SELECT COUNT(*) FROM assets a JOIN sites s ON s.id = a.site_id
         WHERE a.id = ?1 AND a.status != 'retired' AND ({where_clause})"
    );
    let cnt: i64 =
        conn.query_row(&sql, rusqlite::params_from_iter(values.iter()), |r| {
            r.get(0)
        })?;
    Ok(cnt > 0)
}

fn count_matching_assets(conn: &Connection, ast: &FilterRuleGroup) -> i64 {
    let mut values = Vec::new();
    let Ok(where_clause) = compile_filter_group(ast, "a", &mut values) else {
        return 0;
    };
    let sql = format!(
        "SELECT COUNT(*) FROM assets a JOIN sites s ON s.id = a.site_id
         WHERE a.status != 'retired' AND ({where_clause})"
    );
    conn.query_row(&sql, rusqlite::params_from_iter(values.iter()), |r| {
        r.get(0)
    })
    .unwrap_or(0)
}

pub fn list_maintenance_schedules(conn: &Connection) -> AppResult<Vec<MaintenanceScheduleDto>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, description, task_instructions, filter_rule_json, trigger_type,
                interval_days, interval_rounds, assigned_user_id, assigned_user_name,
                active, last_evaluated_at, created_at
         FROM maintenance_schedules
         ORDER BY active DESC, created_at DESC",
    )?;
    let rows: Vec<(
        String,
        String,
        Option<String>,
        String,
        String,
        String,
        Option<i64>,
        Option<i64>,
        String,
        String,
        i64,
        Option<String>,
        String,
    )> = stmt
        .query_map([], |r| {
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
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut out = Vec::with_capacity(rows.len());
    for (
        id,
        name,
        description,
        task_instructions,
        filter_raw,
        trigger_type,
        interval_days,
        interval_rounds,
        assigned_user_id,
        assigned_user_name,
        active,
        last_evaluated_at,
        created_at,
    ) in rows
    {
        let ast: FilterRuleGroup = serde_json::from_str(&filter_raw).unwrap_or(FilterRuleGroup {
            op: "AND".to_string(),
            rules: Vec::new(),
        });
        let matching_asset_count = count_matching_assets(conn, &ast);
        let pending_task_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM maintenance_tasks
             WHERE schedule_id = ?1 AND status IN ('pending', 'in_progress', 'overdue')",
            params![id],
            |r| r.get(0),
        )?;
        out.push(MaintenanceScheduleDto {
            id,
            name,
            description,
            task_instructions,
            filter_rule_json: ast,
            trigger_type,
            interval_days,
            interval_rounds,
            assigned_user_id,
            assigned_user_name,
            active: active != 0,
            matching_asset_count,
            pending_task_count,
            last_evaluated_at,
            created_at,
        });
    }
    Ok(out)
}

fn create_task_if_missing_tx(
    tx: &Transaction<'_>,
    schedule_id: &str,
    schedule_name: &str,
    asset_id: &str,
    asset_tag: &str,
    assigned_user_id: &str,
    assigned_user_name: &str,
    due_at: &str,
) -> AppResult<bool> {
    let open_exists: i64 = tx.query_row(
        "SELECT COUNT(*) FROM maintenance_tasks
         WHERE schedule_id = ?1 AND asset_id = ?2 AND status IN ('pending', 'in_progress', 'overdue')",
        params![schedule_id, asset_id],
        |r| r.get(0),
    )?;
    if open_exists > 0 {
        return Ok(false);
    }

    let task_id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    tx.execute(
        "INSERT INTO maintenance_tasks (
            id, schedule_id, asset_id, assigned_user_id, assigned_user_name,
            due_at, status, completed_at, completed_by_user_id, completed_by_name,
            completion_notes, work_order_id, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', NULL, NULL, NULL, NULL, NULL, ?7)",
        params![
            task_id,
            schedule_id,
            asset_id,
            assigned_user_id,
            assigned_user_name,
            due_at,
            now,
        ],
    )?;

    let notif_id = Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO notifications (
            id, user_id, severity, category, title, message, entity_type, entity_id, read, created_at
         ) VALUES (?1, ?2, 'info', 'maintenance', ?3, ?4, 'maintenance_task', ?5, 0, ?6)",
        params![
            notif_id,
            assigned_user_id,
            format!("Maintenance Task Assigned: {}", schedule_name),
            format!(
                "Asset {} requires scheduled maintenance '{}' (due {}).",
                asset_tag, schedule_name, due_at
            ),
            task_id,
            now,
        ],
    )?;

    Ok(true)
}

pub fn create_maintenance_schedule(
    conn: &mut Connection,
    actor: &UserDto,
    req: CreateMaintenanceScheduleRequest,
    workstation_id: &str,
) -> AppResult<MaintenanceScheduleDto> {
    require_permission(actor, Permission::ManageMaintenance)?;

    if req.name.trim().is_empty() || req.task_instructions.trim().is_empty() {
        return Err(AppError::Validation(
            "Schedule name and task instructions are required".to_string(),
        ));
    }
    let trigger = req.trigger_type.trim().to_lowercase();
    if !matches!(
        trigger.as_str(),
        "calendar" | "round_count" | "checkout_return" | "one_time"
    ) {
        return Err(AppError::Validation(format!(
            "Invalid trigger_type '{trigger}'; expected calendar|round_count|checkout_return|one_time"
        )));
    }

    // Validate filter AST compiles cleanly
    let mut dummy_params = Vec::new();
    compile_filter_group(&req.filter_rule_json, "a", &mut dummy_params)?;

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let assignee = get_user_by_id(&tx, &req.assigned_user_id)?;
    let assignee_name = full_name(&assignee);
    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let filter_str = serde_json::to_string(&req.filter_rule_json)?;

    tx.execute(
        "INSERT INTO maintenance_schedules (
            id, name, description, task_instructions, filter_rule_json, trigger_type,
            interval_days, interval_rounds, assigned_user_id, assigned_user_name,
            active, last_evaluated_at, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?11)",
        params![
            id,
            req.name.trim(),
            req.description.as_deref().map(str::trim),
            req.task_instructions.trim(),
            filter_str,
            trigger,
            req.interval_days,
            req.interval_rounds,
            assignee.id,
            assignee_name,
            now,
        ],
    )?;

    // Immediately generate tasks for one_time or calendar schedules matching existing assets
    let matched = query_matching_asset_ids(&tx, &req.filter_rule_json)?;
    if trigger == "one_time" || trigger == "calendar" {
        let due_at = req
            .due_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| {
                let days = req.interval_days.unwrap_or(7).max(1);
                (Utc::now() + Duration::days(days)).to_rfc3339()
            });
        for (aid, atag, _, _) in &matched {
            create_task_if_missing_tx(
                &tx,
                &id,
                req.name.trim(),
                aid,
                atag,
                &assignee.id,
                &assignee_name,
                &due_at,
            )?;
        }
    } else if trigger == "round_count" {
        let threshold = req.interval_rounds.unwrap_or(1000).max(1);
        let due_at = (Utc::now() + Duration::days(7)).to_rfc3339();
        for (aid, atag, rounds, _) in &matched {
            if *rounds >= threshold {
                create_task_if_missing_tx(
                    &tx,
                    &id,
                    req.name.trim(),
                    aid,
                    atag,
                    &assignee.id,
                    &assignee_name,
                    &due_at,
                )?;
            }
        }
    }

    let pending_task_count: i64 = tx.query_row(
        "SELECT COUNT(*) FROM maintenance_tasks WHERE schedule_id = ?1 AND status IN ('pending', 'in_progress', 'overdue')",
        params![id],
        |r| r.get(0),
    )?;

    let dto = MaintenanceScheduleDto {
        id: id.clone(),
        name: req.name.trim().to_string(),
        description: req.description,
        task_instructions: req.task_instructions.trim().to_string(),
        filter_rule_json: req.filter_rule_json,
        trigger_type: trigger,
        interval_days: req.interval_days,
        interval_rounds: req.interval_rounds,
        assigned_user_id: assignee.id,
        assigned_user_name: assignee_name,
        active: true,
        matching_asset_count: matched.len() as i64,
        pending_task_count,
        last_evaluated_at: Some(now.clone()),
        created_at: now,
    };

    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: actor.default_site_id.as_deref(),
            action_type: "MAINTENANCE_SCHEDULE_CREATE",
            entity_type: "maintenance_schedule",
            entity_id: &id,
            batch_id: None,
            summary: &format!(
                "Created maintenance schedule '{}' ({} matching assets, {} tasks queued)",
                dto.name, dto.matching_asset_count, dto.pending_task_count
            ),
            before_json: None,
            after_json: Some(serde_json::to_string(&dto)?),
            reason_notes: None,
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "maintenance_schedule",
        &dto.id,
        Some(&dto.name),
        "maintenance_schedule_upsert",
        &actor.id,
        &actor_name,
        &serde_json::to_value(&dto)?,
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&dto)?)?;
    tx.commit()?;
    Ok(dto)
}

/// Evaluates `checkout_return` and `round_count` schedules for a specific asset inside an active transaction.
pub fn evaluate_asset_event_triggers_tx(
    tx: &Transaction<'_>,
    asset_id: &str,
    is_checkout_return: bool,
) -> AppResult<i64> {
    let asset_meta: Option<(String, i64)> = tx
        .query_row(
            "SELECT asset_tag, round_count FROM assets WHERE id = ?1",
            params![asset_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((asset_tag, round_count)) = asset_meta else {
        return Ok(0);
    };

    let mut stmt = tx.prepare(
        "SELECT id, name, filter_rule_json, trigger_type, interval_rounds, assigned_user_id, assigned_user_name
         FROM maintenance_schedules
         WHERE active = 1 AND trigger_type IN ('checkout_return', 'round_count')",
    )?;
    let scheds: Vec<(String, String, String, String, Option<i64>, String, String)> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let mut created = 0i64;
    let due_at = (Utc::now() + Duration::days(3)).to_rfc3339();

    for (sid, sname, filter_raw, ttype, interval_rounds, uid, uname) in scheds {
        let Ok(ast) = serde_json::from_str::<FilterRuleGroup>(&filter_raw) else {
            continue;
        };
        if !asset_matches_filter(tx, asset_id, &ast)? {
            continue;
        }
        let should_trigger = match ttype.as_str() {
            "checkout_return" => is_checkout_return,
            "round_count" => {
                let interval = interval_rounds.unwrap_or(1000).max(1);
                let completed_count: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM maintenance_tasks
                     WHERE schedule_id = ?1 AND asset_id = ?2 AND status = 'completed'",
                    params![sid, asset_id],
                    |r| r.get(0),
                )?;
                round_count >= (completed_count + 1) * interval
            }
            _ => false,
        };

        if should_trigger
            && create_task_if_missing_tx(tx, &sid, &sname, asset_id, &asset_tag, &uid, &uname, &due_at)?
        {
            created += 1;
        }
    }

    Ok(created)
}

pub fn evaluate_maintenance_schedules(conn: &mut Connection) -> AppResult<i64> {
    let tx = begin_immediate(conn)?;
    let now = Utc::now();
    let now_iso = now.to_rfc3339();

    // Mark past-due pending tasks as overdue
    tx.execute(
        "UPDATE maintenance_tasks
         SET status = 'overdue'
         WHERE status = 'pending' AND due_at < ?1",
        params![now_iso],
    )?;

    let mut stmt = tx.prepare(
        "SELECT id, name, filter_rule_json, trigger_type, interval_days, interval_rounds,
                assigned_user_id, assigned_user_name
         FROM maintenance_schedules
         WHERE active = 1",
    )?;
    let scheds: Vec<(
        String,
        String,
        String,
        String,
        Option<i64>,
        Option<i64>,
        String,
        String,
    )> = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let mut new_tasks = 0i64;
    for (sid, sname, filter_raw, ttype, interval_days, interval_rounds, uid, uname) in scheds {
        let Ok(ast) = serde_json::from_str::<FilterRuleGroup>(&filter_raw) else {
            continue;
        };
        let matched = query_matching_asset_ids(&tx, &ast)?;

        for (aid, atag, round_count, last_cleaned) in matched {
            let needs_task = match ttype.as_str() {
                "calendar" => {
                    let days = interval_days.unwrap_or(30).max(1);
                    let last_done: Option<String> = tx
                        .query_row(
                            "SELECT MAX(completed_at) FROM maintenance_tasks
                             WHERE schedule_id = ?1 AND asset_id = ?2 AND status = 'completed'",
                            params![sid, aid],
                            |r| r.get(0),
                        )
                        .optional()?
                        .flatten()
                        .or(last_cleaned);
                    match last_done.and_then(|s| DateTime::parse_from_rfc3339(&s).ok()) {
                        Some(dt) => (now - dt.with_timezone(&Utc)).num_days() >= days,
                        None => true,
                    }
                }
                "round_count" => {
                    let interval = interval_rounds.unwrap_or(1000).max(1);
                    let completed_count: i64 = tx.query_row(
                        "SELECT COUNT(*) FROM maintenance_tasks
                         WHERE schedule_id = ?1 AND asset_id = ?2 AND status = 'completed'",
                        params![sid, aid],
                        |r| r.get(0),
                    )?;
                    round_count >= (completed_count + 1) * interval
                }
                _ => false,
            };

            if needs_task {
                let due_at = (now + Duration::days(7)).to_rfc3339();
                if create_task_if_missing_tx(
                    &tx, &sid, &sname, &aid, &atag, &uid, &uname, &due_at,
                )? {
                    new_tasks += 1;
                }
            }
        }

        tx.execute(
            "UPDATE maintenance_schedules SET last_evaluated_at = ?1 WHERE id = ?2",
            params![now_iso, sid],
        )?;
    }

    // Also evaluate temporary transfer expiration alerts
    let _ = evaluate_transfer_expirations_tx(&tx)?;

    tx.commit()?;
    Ok(new_tasks)
}

pub fn list_maintenance_tasks(
    conn: &Connection,
    assigned_user_id: Option<String>,
    status: Option<String>,
) -> AppResult<Vec<MaintenanceTaskDto>> {
    let mut sql = String::from(
        "SELECT t.id, t.schedule_id, ms.name, t.asset_id, a.asset_tag, a.model,
                a.serial_number, s.name, t.assigned_user_id, t.assigned_user_name,
                ms.task_instructions, t.due_at, t.status, t.completed_at,
                t.completed_by_name, t.completion_notes
         FROM maintenance_tasks t
         JOIN maintenance_schedules ms ON ms.id = t.schedule_id
         JOIN assets a ON a.id = t.asset_id
         JOIN sites s ON s.id = a.site_id
         WHERE 1=1",
    );
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(uid) = assigned_user_id.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(uid));
        sql.push_str(&format!(" AND t.assigned_user_id = ?{}", values.len()));
    }
    if let Some(st) = status.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(st));
        sql.push_str(&format!(" AND t.status = ?{}", values.len()));
    }
    sql.push_str(
        " ORDER BY CASE t.status WHEN 'overdue' THEN 1 WHEN 'pending' THEN 2 WHEN 'in_progress' THEN 3 ELSE 4 END, t.due_at ASC LIMIT 1000",
    );

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values.iter()), |r| {
        Ok(MaintenanceTaskDto {
            id: r.get(0)?,
            schedule_id: r.get(1)?,
            schedule_name: r.get(2)?,
            asset_id: r.get(3)?,
            asset_tag: r.get(4)?,
            asset_model: r.get(5)?,
            serial_number: r.get(6)?,
            site_name: r.get(7)?,
            assigned_user_id: r.get(8)?,
            assigned_user_name: r.get(9)?,
            task_instructions: r.get(10)?,
            due_at: r.get(11)?,
            status: r.get(12)?,
            completed_at: r.get(13)?,
            completed_by_name: r.get(14)?,
            completion_notes: r.get(15)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn get_maintenance_task(conn: &Connection, task_id: &str) -> AppResult<MaintenanceTaskDto> {
    conn.query_row(
        "SELECT t.id, t.schedule_id, ms.name, t.asset_id, a.asset_tag, a.model,
                a.serial_number, s.name, t.assigned_user_id, t.assigned_user_name,
                ms.task_instructions, t.due_at, t.status, t.completed_at,
                t.completed_by_name, t.completion_notes
         FROM maintenance_tasks t
         JOIN maintenance_schedules ms ON ms.id = t.schedule_id
         JOIN assets a ON a.id = t.asset_id
         JOIN sites s ON s.id = a.site_id
         WHERE t.id = ?1",
        params![task_id],
        |r| {
            Ok(MaintenanceTaskDto {
                id: r.get(0)?,
                schedule_id: r.get(1)?,
                schedule_name: r.get(2)?,
                asset_id: r.get(3)?,
                asset_tag: r.get(4)?,
                asset_model: r.get(5)?,
                serial_number: r.get(6)?,
                site_name: r.get(7)?,
                assigned_user_id: r.get(8)?,
                assigned_user_name: r.get(9)?,
                task_instructions: r.get(10)?,
                due_at: r.get(11)?,
                status: r.get(12)?,
                completed_at: r.get(13)?,
                completed_by_name: r.get(14)?,
                completion_notes: r.get(15)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("Maintenance task '{task_id}' not found")))
}

pub fn complete_maintenance_task(
    conn: &mut Connection,
    actor: &UserDto,
    client_op_id: String,
    task_id: String,
    notes: String,
    workstation_id: &str,
) -> AppResult<MaintenanceTaskDto> {
    require_permission(actor, Permission::CompleteMaintenance)?;

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let before = get_maintenance_task(&tx, &task_id)?;
    if before.status == "completed" {
        return Ok(before);
    }

    let now = Utc::now().to_rfc3339();
    let actor_name = full_name(actor);

    tx.execute(
        "UPDATE maintenance_tasks
         SET status = 'completed', completed_at = ?1, completed_by_user_id = ?2,
             completed_by_name = ?3, completion_notes = ?4
         WHERE id = ?5",
        params![now, actor.id, actor_name, notes.trim(), task_id],
    )?;

    // Update asset's last_cleaned_at and last_inspected_at timestamps
    tx.execute(
        "UPDATE assets
         SET last_cleaned_at = ?1, last_inspected_at = ?1, updated_at = ?1
         WHERE id = ?2",
        params![now, before.asset_id],
    )?;

    let site_id: Option<String> = tx
        .query_row(
            "SELECT site_id FROM assets WHERE id = ?1",
            params![before.asset_id],
            |r| r.get(0),
        )
        .optional()?;

    let after = get_maintenance_task(&tx, &task_id)?;
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: site_id.as_deref(),
            action_type: "MAINTENANCE_TASK_COMPLETE",
            entity_type: "maintenance_task",
            entity_id: &after.id,
            batch_id: None,
            summary: &format!(
                "Completed maintenance '{}' on {} (S/N: {})",
                after.schedule_name, after.asset_tag, after.serial_number
            ),
            before_json: Some(serde_json::to_string(&before)?),
            after_json: Some(serde_json::to_string(&after)?),
            reason_notes: Some(notes.trim()),
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "maintenance_task",
        &after.id,
        Some(&after.serial_number),
        "maintenance_task_complete",
        &actor.id,
        &actor_name,
        &serde_json::to_value(&after)?,
    )?;

    record_idempotency(&tx, &client_op_id, &serde_json::to_string(&after)?)?;
    tx.commit()?;
    Ok(after)
}

pub fn list_notifications(
    conn: &Connection,
    user_id: Option<&str>,
    unread_only: bool,
) -> AppResult<Vec<NotificationDto>> {
    let mut sql = String::from(
        "SELECT id, user_id, severity, category, title, message, entity_type, entity_id, read, created_at
         FROM notifications WHERE 1=1",
    );
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(uid) = user_id {
        values.push(rusqlite::types::Value::Text(uid.to_string()));
        sql.push_str(&format!(" AND (user_id = ?{} OR user_id IS NULL)", values.len()));
    }
    if unread_only {
        sql.push_str(" AND read = 0");
    }
    sql.push_str(" ORDER BY read ASC, created_at DESC LIMIT 200");

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values.iter()), |r| {
        Ok(NotificationDto {
            id: r.get(0)?,
            user_id: r.get(1)?,
            severity: r.get(2)?,
            category: r.get(3)?,
            title: r.get(4)?,
            message: r.get(5)?,
            entity_type: r.get(6)?,
            entity_id: r.get(7)?,
            read: r.get::<_, i64>(8)? != 0,
            created_at: r.get(9)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn mark_notification_read(conn: &mut Connection, notification_id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE notifications SET read = 1 WHERE id = ?1",
        params![notification_id],
    )?;
    Ok(())
}
