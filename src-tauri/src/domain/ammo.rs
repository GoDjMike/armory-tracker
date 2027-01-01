use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::audit::ledger::{
    append_audit_entry, check_idempotency, record_idempotency, AuditWriteParams,
};
use crate::auth::local::full_name;
use crate::auth::rbac::{require_permission, Permission};
use crate::db::begin_immediate;
use crate::domain::maintenance::evaluate_asset_event_triggers_tx;
use crate::error::{AppError, AppResult};
use crate::models::{AdjustAmmoRequest, AmmoLotDto, CreateAmmoLotRequest, UserDto};
use crate::sync::engine::record_local_sync_op_tx;

fn map_ammo_lot_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AmmoLotDto> {
    let qty_rounds: i64 = r.get(10)?;
    let low_stock_threshold: i64 = r.get(12)?;
    Ok(AmmoLotDto {
        id: r.get(0)?,
        site_id: r.get(1)?,
        site_name: r.get(2)?,
        location_id: r.get(3)?,
        caliber_id: r.get(4)?,
        caliber_name: r.get(5)?,
        manufacturer_name: r.get(6)?,
        product_name: r.get(7)?,
        grain_weight: r.get(8)?,
        bullet_type: r.get(9)?,
        lot_number: r.get(16)?,
        qty_rounds,
        rounds_per_box: r.get(11)?,
        low_stock_threshold,
        is_low_stock: qty_rounds <= low_stock_threshold,
        cost_per_round: r.get(13)?,
        expiration_date: r.get(14)?,
        notes: r.get(15)?,
        row_version: r.get(17)?,
    })
}

const AMMO_SELECT_SQL: &str = "
    SELECT a.id, a.site_id, s.name AS site_name, a.location_id, a.caliber_id,
           a.caliber_name, a.manufacturer_name, a.product_name, a.grain_weight,
           a.bullet_type, a.qty_rounds, a.rounds_per_box, a.low_stock_threshold,
           a.cost_per_round, a.expiration_date, a.notes, a.lot_number, a.row_version
    FROM ammo_lots a
    JOIN sites s ON s.id = a.site_id
";

pub fn get_ammo_lot(conn: &Connection, id: &str) -> AppResult<AmmoLotDto> {
    let sql = format!("{AMMO_SELECT_SQL} WHERE a.id = ?1");
    conn.query_row(&sql, params![id], map_ammo_lot_row)
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Ammunition lot '{id}' not found")))
}

pub fn list_ammo_lots(conn: &Connection, site_id: Option<String>) -> AppResult<Vec<AmmoLotDto>> {
    let mut sql = format!("{AMMO_SELECT_SQL} WHERE 1=1");
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(sid) = site_id.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(sid));
        sql.push_str(&format!(" AND a.site_id = ?{}", values.len()));
    }
    sql.push_str(" ORDER BY a.caliber_name ASC, a.manufacturer_name ASC, a.lot_number ASC");

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values.iter()), map_ammo_lot_row)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn create_ammo_lot(
    conn: &mut Connection,
    actor: &UserDto,
    req: CreateAmmoLotRequest,
    workstation_id: &str,
) -> AppResult<AmmoLotDto> {
    require_permission(actor, Permission::ManageAmmo)?;

    if req.site_id.trim().is_empty()
        || req.caliber_name.trim().is_empty()
        || req.manufacturer_name.trim().is_empty()
        || req.lot_number.trim().is_empty()
    {
        return Err(AppError::Validation(
            "site_id, caliber_name, manufacturer_name, and lot_number are required".to_string(),
        ));
    }
    if req.qty_rounds < 0 {
        return Err(AppError::Validation(
            "qty_rounds cannot be negative".to_string(),
        ));
    }

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let rounds_per_box = req.rounds_per_box.unwrap_or(50).max(1);
    let low_thresh = req.low_stock_threshold.unwrap_or(500).max(0);
    let actor_name = full_name(actor);

    tx.execute(
        "INSERT INTO ammo_lots (
            id, site_id, location_id, caliber_id, caliber_name, manufacturer_name,
            product_name, grain_weight, bullet_type, lot_number, qty_rounds,
            rounds_per_box, low_stock_threshold, cost_per_round, expiration_date,
            notes, row_version, created_at, updated_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10, ?11,
            ?12, ?13, ?14, ?15,
            ?16, 1, ?17, ?17
         )",
        params![
            id,
            req.site_id,
            req.location_id.filter(|s| !s.trim().is_empty()),
            req.caliber_id.filter(|s| !s.trim().is_empty()),
            req.caliber_name.trim(),
            req.manufacturer_name.trim(),
            req.product_name.trim(),
            req.grain_weight,
            req.bullet_type.trim(),
            req.lot_number.trim(),
            req.qty_rounds,
            rounds_per_box,
            low_thresh,
            req.cost_per_round,
            req.expiration_date.as_deref().map(str::trim),
            req.notes.as_deref().map(str::trim),
            now,
        ],
    )?;

    if req.qty_rounds > 0 {
        let tx_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO ammo_transactions (
                id, ammo_lot_id, action, delta_rounds, actor_user_id, actor_name,
                recipient_name, linked_asset_id, notes, occurred_at
             ) VALUES (?1, ?2, 'receive', ?3, ?4, ?5, NULL, NULL, 'Initial lot receipt', ?6)",
            params![tx_id, id, req.qty_rounds, actor.id, actor_name, now],
        )?;
    }

    let created = get_ammo_lot(&tx, &id)?;
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: Some(&created.site_id),
            action_type: "AMMO_LOT_CREATE",
            entity_type: "ammo_lot",
            entity_id: &created.id,
            batch_id: None,
            summary: &format!(
                "Created ammo lot {} ({} {} {}, {} rds)",
                created.lot_number,
                created.caliber_name,
                created.manufacturer_name,
                created.product_name,
                created.qty_rounds
            ),
            before_json: None,
            after_json: Some(serde_json::to_string(&created)?),
            reason_notes: req.notes.as_deref(),
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "ammo_lot",
        &created.id,
        Some(&created.lot_number),
        "ammo_upsert",
        &actor.id,
        &actor_name,
        &serde_json::to_value(&created)?,
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&created)?)?;
    tx.commit()?;
    Ok(created)
}

pub fn adjust_ammo_lot(
    conn: &mut Connection,
    actor: &UserDto,
    req: AdjustAmmoRequest,
    workstation_id: &str,
) -> AppResult<AmmoLotDto> {
    require_permission(actor, Permission::ManageAmmo)?;

    let action = req.action.trim().to_lowercase();
    let signed_delta = match action.as_str() {
        "receive" => req.delta_rounds.abs(),
        "issue" | "range_consume" => -req.delta_rounds.abs(),
        "adjust" => req.delta_rounds,
        other => {
            return Err(AppError::Validation(format!(
                "Invalid ammo action '{other}'; expected receive|issue|range_consume|adjust"
            )))
        }
    };
    if signed_delta == 0 {
        return Err(AppError::Validation(
            "delta_rounds must be non-zero".to_string(),
        ));
    }

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let before = get_ammo_lot(&tx, &req.ammo_lot_id)?;
    if before.row_version != req.row_version {
        return Err(AppError::Conflict(format!(
            "Ammo lot '{}' was updated concurrently (expected version {}, current {})",
            before.lot_number, req.row_version, before.row_version
        )));
    }

    let new_qty = before.qty_rounds + signed_delta;
    if new_qty < 0 {
        return Err(AppError::Validation(format!(
            "Insufficient ammunition in lot '{}' ({} available, cannot deduct {})",
            before.lot_number,
            before.qty_rounds,
            signed_delta.abs()
        )));
    }

    let now = Utc::now().to_rfc3339();
    let actor_name = full_name(actor);

    let updated = tx.execute(
        "UPDATE ammo_lots
         SET qty_rounds = ?1, row_version = row_version + 1, updated_at = ?2
         WHERE id = ?3 AND row_version = ?4",
        params![new_qty, now, before.id, req.row_version],
    )?;
    if updated == 0 {
        return Err(AppError::Conflict(
            "Optimistic concurrency check failed while adjusting ammo lot".to_string(),
        ));
    }

    let linked_asset = req.linked_asset_id.filter(|s| !s.trim().is_empty());
    let atx_id = Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO ammo_transactions (
            id, ammo_lot_id, action, delta_rounds, actor_user_id, actor_name,
            recipient_name, linked_asset_id, notes, occurred_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            atx_id,
            before.id,
            action,
            signed_delta,
            actor.id,
            actor_name,
            req.recipient_name.as_deref().map(str::trim),
            linked_asset,
            req.notes.as_deref().map(str::trim),
            now,
        ],
    )?;

    // Optionally increment linked asset & its installed BOM components' round counts
    if req.increment_asset_rounds && signed_delta < 0 {
        if let Some(ref aid) = linked_asset {
            let fired = signed_delta.abs();
            tx.execute(
                "UPDATE assets SET round_count = round_count + ?1, row_version = row_version + 1, updated_at = ?2
                 WHERE id = ?3",
                params![fired, now, aid],
            )?;
            tx.execute(
                "UPDATE asset_components SET round_count = round_count + ?1
                 WHERE asset_id = ?2 AND status = 'installed'",
                params![fired, aid],
            )?;
            let _ = evaluate_asset_event_triggers_tx(&tx, aid, false)?;
        }
    }

    // Trigger low-stock alert notification if crossing into or below threshold
    if new_qty <= before.low_stock_threshold && signed_delta < 0 {
        let notif_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO notifications (id, user_id, severity, category, title, message, entity_type, entity_id, read, created_at)
             VALUES (?1, NULL, 'warning', 'ammo_low', ?2, ?3, 'ammo_lot', ?4, 0, ?5)",
            params![
                notif_id,
                format!("Low Ammunition Stock: {}", before.caliber_name),
                format!(
                    "Lot {} ({}) at {} now has {} rounds (threshold: {}).",
                    before.lot_number,
                    before.product_name,
                    before.site_name,
                    new_qty,
                    before.low_stock_threshold
                ),
                before.id,
                now,
            ],
        )?;
    }

    let after = get_ammo_lot(&tx, &before.id)?;
    let audit_action = format!("AMMO_{}", action.to_uppercase());
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: Some(&before.site_id),
            action_type: &audit_action,
            entity_type: "ammo_lot",
            entity_id: &before.id,
            batch_id: None,
            summary: &format!(
                "Ammo {} on lot {} ({}): {:+} rds (balance: {})",
                action, before.lot_number, before.caliber_name, signed_delta, new_qty
            ),
            before_json: Some(serde_json::to_string(&before)?),
            after_json: Some(serde_json::to_string(&after)?),
            reason_notes: req.notes.as_deref(),
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "ammo_lot",
        &after.id,
        Some(&after.lot_number),
        "ammo_upsert",
        &actor.id,
        &actor_name,
        &serde_json::to_value(&after)?,
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&after)?)?;
    tx.commit()?;
    Ok(after)
}
