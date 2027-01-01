use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde_json::json;
use uuid::Uuid;

use crate::audit::ledger::{
    append_audit_entry, check_idempotency, compute_signature_hash, record_idempotency,
    AuditWriteParams,
};
use crate::auth::local::{full_name, verify_user_pin};
use crate::auth::rbac::{require_permission, Permission};
use crate::db::begin_immediate;
use crate::error::{AppError, AppResult};
use crate::models::{
    CreateTransferRequest, SignTransferRequest, SiteTransferDto, SiteTransferItemDto, UserDto,
};
use crate::sync::engine::record_local_sync_op_tx;

fn parse_iso_or_date(raw: &str) -> Option<DateTime<Utc>> {
    let trimmed = raw.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(d) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return d
            .and_hms_opt(23, 59, 59)
            .map(|ndt| DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc));
    }
    None
}

fn compute_expiry_flags(
    transfer_type: &str,
    status: &str,
    expires_at: Option<&str>,
    reminder_days: &[i64],
) -> (bool, bool) {
    if transfer_type != "temporary" || status != "active_temp" {
        return (false, false);
    }
    let Some(exp_str) = expires_at else {
        return (false, false);
    };
    let Some(exp_dt) = parse_iso_or_date(exp_str) else {
        return (false, false);
    };
    let now = Utc::now();
    if exp_dt < now {
        return (false, true);
    }
    let max_reminder = reminder_days.iter().copied().max().unwrap_or(7);
    let days_left = (exp_dt - now).num_days();
    (days_left <= max_reminder, false)
}

fn load_transfer_items(conn: &Connection, transfer_id: &str) -> AppResult<Vec<SiteTransferItemDto>> {
    let mut stmt = conn.prepare(
        "SELECT i.id, i.transfer_id, i.asset_id, a.asset_tag, a.serial_number, a.model,
                i.dispatched_verified, i.received_verified, i.returned_verified, i.discrepancy_notes
         FROM site_transfer_items i
         JOIN assets a ON a.id = i.asset_id
         WHERE i.transfer_id = ?1
         ORDER BY a.asset_tag ASC",
    )?;
    let rows = stmt.query_map(params![transfer_id], |r| {
        Ok(SiteTransferItemDto {
            id: r.get(0)?,
            transfer_id: r.get(1)?,
            asset_id: r.get(2)?,
            asset_tag: r.get(3)?,
            serial_number: r.get(4)?,
            model: r.get(5)?,
            dispatched_verified: r.get::<_, i64>(6)? != 0,
            received_verified: r.get::<_, i64>(7)? != 0,
            returned_verified: r.get::<_, i64>(8)? != 0,
            discrepancy_notes: r.get(9)?,
        })
    })?;
    let mut items = Vec::new();
    for r in rows {
        items.push(r?);
    }
    Ok(items)
}

pub fn get_transfer(conn: &Connection, transfer_id: &str) -> AppResult<SiteTransferDto> {
    let row = conn
        .query_row(
            "SELECT t.id, t.transfer_number, t.transfer_type, t.origin_site_id, os.name,
                    t.dest_site_id, ds.name, t.status, t.expires_at, t.reminder_days_json,
                    t.initiator_user_id, t.initiator_name, t.initiator_signed_at,
                    t.origin_approver_user_id, t.origin_approver_name, t.origin_approved_at,
                    t.receiver_user_id, t.receiver_name, t.received_at, t.returned_at,
                    t.notes, t.row_version, t.created_at
             FROM site_transfers t
             JOIN sites os ON os.id = t.origin_site_id
             JOIN sites ds ON ds.id = t.dest_site_id
             WHERE t.id = ?1",
            params![transfer_id],
            |r| {
                let ttype: String = r.get(2)?;
                let status: String = r.get(7)?;
                let expires_at: Option<String> = r.get(8)?;
                let rem_raw: String = r.get(9)?;
                let reminder_days: Vec<i64> =
                    serde_json::from_str(&rem_raw).unwrap_or_else(|_| vec![7, 3, 1]);
                let (is_expiring_soon, is_overdue) =
                    compute_expiry_flags(&ttype, &status, expires_at.as_deref(), &reminder_days);
                Ok(SiteTransferDto {
                    id: r.get(0)?,
                    transfer_number: r.get(1)?,
                    transfer_type: ttype,
                    origin_site_id: r.get(3)?,
                    origin_site_name: r.get(4)?,
                    dest_site_id: r.get(5)?,
                    dest_site_name: r.get(6)?,
                    status,
                    expires_at,
                    reminder_days,
                    is_expiring_soon,
                    is_overdue,
                    initiator_user_id: r.get(10)?,
                    initiator_name: r.get(11)?,
                    initiator_signed_at: r.get(12)?,
                    origin_approver_user_id: r.get(13)?,
                    origin_approver_name: r.get(14)?,
                    origin_approved_at: r.get(15)?,
                    receiver_user_id: r.get(16)?,
                    receiver_name: r.get(17)?,
                    received_at: r.get(18)?,
                    returned_at: r.get(19)?,
                    notes: r.get(20)?,
                    items: Vec::new(),
                    row_version: r.get(21)?,
                    created_at: r.get(22)?,
                })
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Transfer '{transfer_id}' not found")))?;

    let mut dto = row;
    dto.items = load_transfer_items(conn, &dto.id)?;
    Ok(dto)
}

pub fn list_transfers(
    conn: &Connection,
    site_id: Option<String>,
    status: Option<String>,
) -> AppResult<Vec<SiteTransferDto>> {
    let mut sql = String::from(
        "SELECT t.id FROM site_transfers t WHERE 1=1",
    );
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(sid) = site_id.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(sid));
        let idx = values.len();
        sql.push_str(&format!(
            " AND (t.origin_site_id = ?{idx} OR t.dest_site_id = ?{idx})"
        ));
    }
    if let Some(st) = status.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(st));
        sql.push_str(&format!(" AND t.status = ?{}", values.len()));
    }
    sql.push_str(" ORDER BY t.created_at DESC LIMIT 500");

    let mut stmt = conn.prepare(&sql)?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        out.push(get_transfer(conn, &id)?);
    }
    Ok(out)
}

pub fn create_transfer(
    conn: &mut Connection,
    actor: &UserDto,
    req: CreateTransferRequest,
    workstation_id: &str,
) -> AppResult<SiteTransferDto> {
    require_permission(actor, Permission::ManageTransfers)?;

    let ttype = req.transfer_type.trim().to_lowercase();
    if ttype != "temporary" && ttype != "permanent" {
        return Err(AppError::Validation(
            "transfer_type must be 'temporary' or 'permanent'".to_string(),
        ));
    }
    if req.origin_site_id == req.dest_site_id {
        return Err(AppError::Validation(
            "Origin site and destination site must be different".to_string(),
        ));
    }
    if req.asset_ids.is_empty() {
        return Err(AppError::Validation(
            "At least one asset must be included in a transfer".to_string(),
        ));
    }
    if ttype == "temporary"
        && req
            .expires_at
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .is_none()
    {
        return Err(AppError::Validation(
            "Temporary transfers require an expiration date (expires_at)".to_string(),
        ));
    }

    let pin_verified = match req.signer_pin.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(pin) => {
            if !verify_user_pin(conn, &actor.id, pin)? {
                return Err(AppError::Forbidden("Invalid signer PIN".to_string()));
            }
            true
        }
        None => false,
    };

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    // Verify sites exist
    let origin_ok: i64 = tx.query_row(
        "SELECT COUNT(*) FROM sites WHERE id = ?1",
        params![req.origin_site_id],
        |r| r.get(0),
    )?;
    let dest_ok: i64 = tx.query_row(
        "SELECT COUNT(*) FROM sites WHERE id = ?1",
        params![req.dest_site_id],
        |r| r.get(0),
    )?;
    if origin_ok == 0 || dest_ok == 0 {
        return Err(AppError::NotFound(
            "Origin or destination site does not exist".to_string(),
        ));
    }

    // Validate all selected assets belong to origin site and are in_vault
    let mut unique_ids = Vec::new();
    for aid in &req.asset_ids {
        if !unique_ids.contains(aid) {
            unique_ids.push(aid.clone());
        }
    }

    for aid in &unique_ids {
        let row: Option<(String, String, String)> = tx
            .query_row(
                "SELECT site_id, status, asset_tag FROM assets WHERE id = ?1",
                params![aid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let (asite, astatus, atag) =
            row.ok_or_else(|| AppError::NotFound(format!("Asset '{aid}' not found")))?;
        if asite != req.origin_site_id {
            return Err(AppError::Validation(format!(
                "Asset '{}' is not located at the selected origin site",
                atag
            )));
        }
        if astatus != "in_vault" {
            return Err(AppError::Conflict(format!(
                "Asset '{}' is not available in vault (current status: '{}')",
                atag, astatus
            )));
        }
        // Check asset is not already pending in another open transfer
        let pending_count: i64 = tx.query_row(
            "SELECT COUNT(*) FROM site_transfer_items i
             JOIN site_transfers t ON t.id = i.transfer_id
             WHERE i.asset_id = ?1 AND t.status IN ('pending_origin_approval', 'in_transit', 'active_temp', 'discrepancy')",
            params![aid],
            |r| r.get(0),
        )?;
        if pending_count > 0 {
            return Err(AppError::Conflict(format!(
                "Asset '{}' is already part of an open site transfer",
                atag
            )));
        }
    }

    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let prefix = if ttype == "permanent" { "XFER-P" } else { "XFER-T" };
    let count: i64 = tx.query_row("SELECT COUNT(*) FROM site_transfers", [], |r| r.get(0))?;
    let transfer_number = format!("{}-{}-{:04}", prefix, Utc::now().format("%Y%m"), count + 1);
    let actor_name = full_name(actor);
    let reminder_days = req.reminder_days.unwrap_or_else(|| vec![7, 3, 1]);
    let reminder_json = serde_json::to_string(&reminder_days)?;

    // Permanent transfers require origin counter-signature; temporary dispatches immediately into transit
    let initial_status = if ttype == "permanent" {
        "pending_origin_approval"
    } else {
        "in_transit"
    };

    tx.execute(
        "INSERT INTO site_transfers (
            id, transfer_number, transfer_type, origin_site_id, dest_site_id, status,
            expires_at, reminder_days_json, initiator_user_id, initiator_name,
            initiator_signed_at, origin_approver_user_id, origin_approver_name,
            origin_approved_at, receiver_user_id, receiver_name, received_at, returned_at,
            notes, row_version, created_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10,
            ?11, NULL, NULL,
            NULL, NULL, NULL, NULL, NULL,
            ?12, 1, ?11
         )",
        params![
            id,
            transfer_number,
            ttype,
            req.origin_site_id,
            req.dest_site_id,
            initial_status,
            req.expires_at.as_deref().map(str::trim),
            reminder_json,
            actor.id,
            actor_name,
            now,
            req.notes.as_deref().map(str::trim),
        ],
    )?;

    let dispatched_flag = if initial_status == "in_transit" { 1i64 } else { 0i64 };
    for aid in &unique_ids {
        let item_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO site_transfer_items (
                id, transfer_id, asset_id, dispatched_verified, received_verified,
                returned_verified, discrepancy_notes
             ) VALUES (?1, ?2, ?3, ?4, 0, 0, NULL)",
            params![item_id, id, aid, dispatched_flag],
        )?;
        if initial_status == "in_transit" {
            tx.execute(
                "UPDATE assets SET status = 'in_transit', row_version = row_version + 1, updated_at = ?1
                 WHERE id = ?2",
                params![now, aid],
            )?;
        }
    }

    let created = get_transfer(&tx, &id)?;
    let sig_hash = compute_signature_hash(&actor.id, "TRANSFER_CREATE", &id, &now, pin_verified);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: Some(&sig_hash),
            site_id: Some(&req.origin_site_id),
            action_type: "TRANSFER_CREATE",
            entity_type: "site_transfer",
            entity_id: &id,
            batch_id: Some(&id),
            summary: &format!(
                "Initiated {} transfer {} ({} asset(s): {} -> {})",
                ttype,
                created.transfer_number,
                unique_ids.len(),
                created.origin_site_name,
                created.dest_site_name
            ),
            before_json: None,
            after_json: Some(serde_json::to_string(&created)?),
            reason_notes: req.notes.as_deref(),
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "site_transfer",
        &created.id,
        Some(&created.transfer_number),
        "transfer_upsert",
        &actor.id,
        &actor_name,
        &serde_json::to_value(&created)?,
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&created)?)?;
    tx.commit()?;
    Ok(created)
}

pub fn sign_transfer(
    conn: &mut Connection,
    actor: &UserDto,
    req: SignTransferRequest,
    workstation_id: &str,
) -> AppResult<SiteTransferDto> {
    require_permission(actor, Permission::ApproveTransfers)?;

    let pin_verified = match req.signer_pin.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(pin) => {
            if !verify_user_pin(conn, &actor.id, pin)? {
                return Err(AppError::Forbidden("Invalid signer PIN".to_string()));
            }
            true
        }
        None => false,
    };

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let before = get_transfer(&tx, &req.transfer_id)?;
    if before.row_version != req.row_version {
        return Err(AppError::Conflict(format!(
            "Transfer '{}' was updated concurrently (expected version {}, current {})",
            before.transfer_number, req.row_version, before.row_version
        )));
    }

    let now = Utc::now().to_rfc3339();
    let actor_name = full_name(actor);
    let stage = req.stage.trim().to_lowercase();

    let (action_type, audit_summary) = match stage.as_str() {
        "origin_approve" => {
            if before.status != "pending_origin_approval" {
                return Err(AppError::Conflict(format!(
                    "Transfer '{}' cannot be origin-approved from status '{}'",
                    before.transfer_number, before.status
                )));
            }
            // Enforce dual-signature separation of duties when another active approver exists
            if before.initiator_user_id == actor.id {
                let other_approvers: i64 = tx.query_row(
                    "SELECT COUNT(*) FROM users
                     WHERE active = 1 AND id != ?1
                       AND role IN ('system_admin', 'site_admin', 'armorer', 'quartermaster')",
                    params![actor.id],
                    |r| r.get(0),
                )?;
                if other_approvers > 0 && actor.role != "system_admin" {
                    return Err(AppError::Forbidden(
                        "Double-confirmation requires a different origin approver to counter-sign this permanent transfer"
                            .to_string(),
                    ));
                }
            }

            tx.execute(
                "UPDATE site_transfers
                 SET status = 'in_transit', origin_approver_user_id = ?1, origin_approver_name = ?2,
                     origin_approved_at = ?3, row_version = row_version + 1
                 WHERE id = ?4 AND row_version = ?5",
                params![actor.id, actor_name, now, before.id, req.row_version],
            )?;

            for item in &before.items {
                tx.execute(
                    "UPDATE site_transfer_items SET dispatched_verified = 1 WHERE id = ?1",
                    params![item.id],
                )?;
                tx.execute(
                    "UPDATE assets SET status = 'in_transit', row_version = row_version + 1, updated_at = ?1
                     WHERE id = ?2",
                    params![now, item.asset_id],
                )?;
            }

            (
                "TRANSFER_ORIGIN_APPROVE",
                format!(
                    "Origin counter-signed permanent transfer {} ({} asset(s) dispatched to {})",
                    before.transfer_number,
                    before.items.len(),
                    before.dest_site_name
                ),
            )
        }
        "receive" => {
            if before.status != "in_transit" && before.status != "discrepancy" {
                return Err(AppError::Conflict(format!(
                    "Transfer '{}' cannot be received from status '{}'",
                    before.transfer_number, before.status
                )));
            }

            let has_discrepancy_note = req
                .discrepancy_notes
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_some();

            // If verified_asset_ids is empty and no discrepancy note, treat as verifying all items
            let verified_set: Vec<String> = if req.verified_asset_ids.is_empty() && !has_discrepancy_note {
                before.items.iter().map(|i| i.asset_id.clone()).collect()
            } else {
                req.verified_asset_ids.clone()
            };

            let all_verified = before
                .items
                .iter()
                .all(|i| verified_set.contains(&i.asset_id));

            let has_discrepancy = has_discrepancy_note || !all_verified;
            let dest_loc = req
                .dest_location_id
                .as_deref()
                .filter(|s| !s.trim().is_empty());

            if has_discrepancy {
                tx.execute(
                    "UPDATE site_transfers
                     SET status = 'discrepancy', receiver_user_id = ?1, receiver_name = ?2,
                         notes = COALESCE(?3, notes), row_version = row_version + 1
                     WHERE id = ?4 AND row_version = ?5",
                    params![
                        actor.id,
                        actor_name,
                        req.discrepancy_notes.as_deref(),
                        before.id,
                        req.row_version
                    ],
                )?;

                for item in &before.items {
                    let is_ver = verified_set.contains(&item.asset_id);
                    let disc = if is_ver {
                        req.discrepancy_notes.as_deref()
                    } else {
                        Some(
                            req.discrepancy_notes
                                .as_deref()
                                .unwrap_or("Asset missing during receiving verification"),
                        )
                    };
                    tx.execute(
                        "UPDATE site_transfer_items
                         SET received_verified = ?1, discrepancy_notes = ?2
                         WHERE id = ?3",
                        params![if is_ver { 1i64 } else { 0i64 }, disc, item.id],
                    )?;
                }

                // Generate critical notification for discrepancy hold
                let notif_id = Uuid::now_v7().to_string();
                tx.execute(
                    "INSERT INTO notifications (id, user_id, severity, category, title, message, entity_type, entity_id, read, created_at)
                     VALUES (?1, NULL, 'critical', 'transfer_expiry', ?2, ?3, 'site_transfer', ?4, 0, ?5)",
                    params![
                        notif_id,
                        format!("Transfer Discrepancy Hold: {}", before.transfer_number),
                        format!(
                            "Receiving verification flagged a discrepancy on {} ({} -> {}).",
                            before.transfer_number, before.origin_site_name, before.dest_site_name
                        ),
                        before.id,
                        now,
                    ],
                )?;

                (
                    "TRANSFER_DISCREPANCY",
                    format!(
                        "Flagged discrepancy hold on transfer {} during receiving scan",
                        before.transfer_number
                    ),
                )
            } else {
                let new_transfer_status = if before.transfer_type == "permanent" {
                    "completed"
                } else {
                    "active_temp"
                };
                let new_asset_status = if before.transfer_type == "permanent" {
                    "in_vault"
                } else {
                    "temp_transferred"
                };

                tx.execute(
                    "UPDATE site_transfers
                     SET status = ?1, receiver_user_id = ?2, receiver_name = ?3,
                         received_at = ?4, row_version = row_version + 1
                     WHERE id = ?5 AND row_version = ?6",
                    params![
                        new_transfer_status,
                        actor.id,
                        actor_name,
                        now,
                        before.id,
                        req.row_version
                    ],
                )?;

                for item in &before.items {
                    tx.execute(
                        "UPDATE site_transfer_items
                         SET received_verified = 1, discrepancy_notes = NULL
                         WHERE id = ?1",
                        params![item.id],
                    )?;
                    tx.execute(
                        "UPDATE assets
                         SET site_id = ?1, location_id = ?2, status = ?3,
                             row_version = row_version + 1, updated_at = ?4
                         WHERE id = ?5",
                        params![
                            before.dest_site_id,
                            dest_loc,
                            new_asset_status,
                            now,
                            item.asset_id
                        ],
                    )?;
                }

                (
                    "TRANSFER_RECEIVE",
                    format!(
                        "Received & signed {} transfer {} at {} ({} asset(s) verified)",
                        before.transfer_type,
                        before.transfer_number,
                        before.dest_site_name,
                        before.items.len()
                    ),
                )
            }
        }
        "return_temp" => {
            if before.transfer_type != "temporary" || before.status != "active_temp" {
                return Err(AppError::Conflict(format!(
                    "Transfer '{}' is not an active temporary transfer",
                    before.transfer_number
                )));
            }

            let return_ids: Vec<String> = if req.verified_asset_ids.is_empty() {
                before
                    .items
                    .iter()
                    .filter(|i| !i.returned_verified)
                    .map(|i| i.asset_id.clone())
                    .collect()
            } else {
                req.verified_asset_ids.clone()
            };

            let origin_loc = req
                .dest_location_id
                .as_deref()
                .filter(|s| !s.trim().is_empty());

            for item in &before.items {
                if return_ids.contains(&item.asset_id) && !item.returned_verified {
                    tx.execute(
                        "UPDATE site_transfer_items SET returned_verified = 1 WHERE id = ?1",
                        params![item.id],
                    )?;
                    tx.execute(
                        "UPDATE assets
                         SET site_id = ?1, location_id = ?2, status = 'in_vault',
                             row_version = row_version + 1, updated_at = ?3
                         WHERE id = ?4",
                        params![before.origin_site_id, origin_loc, now, item.asset_id],
                    )?;
                }
            }

            let unreturned: i64 = tx.query_row(
                "SELECT COUNT(*) FROM site_transfer_items WHERE transfer_id = ?1 AND returned_verified = 0",
                params![before.id],
                |r| r.get(0),
            )?;

            if unreturned == 0 {
                tx.execute(
                    "UPDATE site_transfers
                     SET status = 'returned', returned_at = ?1, row_version = row_version + 1
                     WHERE id = ?2 AND row_version = ?3",
                    params![now, before.id, req.row_version],
                )?;
            } else {
                tx.execute(
                    "UPDATE site_transfers
                     SET row_version = row_version + 1
                     WHERE id = ?1 AND row_version = ?2",
                    params![before.id, req.row_version],
                )?;
            }

            (
                "TRANSFER_RETURN_TEMP",
                format!(
                    "Verified return of {} asset(s) on temporary transfer {} ({} remaining)",
                    return_ids.len(),
                    before.transfer_number,
                    unreturned
                ),
            )
        }
        "cancel" => {
            if !matches!(
                before.status.as_str(),
                "pending_origin_approval" | "in_transit" | "discrepancy"
            ) {
                return Err(AppError::Conflict(format!(
                    "Transfer '{}' cannot be cancelled from status '{}'",
                    before.transfer_number, before.status
                )));
            }

            tx.execute(
                "UPDATE site_transfers
                 SET status = 'cancelled', notes = COALESCE(?1, notes), row_version = row_version + 1
                 WHERE id = ?2 AND row_version = ?3",
                params![req.notes.as_deref(), before.id, req.row_version],
            )?;

            for item in &before.items {
                tx.execute(
                    "UPDATE assets
                     SET site_id = ?1, status = 'in_vault', row_version = row_version + 1, updated_at = ?2
                     WHERE id = ?3 AND status IN ('in_transit', 'temp_transferred')",
                    params![before.origin_site_id, now, item.asset_id],
                )?;
            }

            (
                "TRANSFER_CANCEL",
                format!("Cancelled site transfer {}", before.transfer_number),
            )
        }
        other => {
            return Err(AppError::Validation(format!(
                "Invalid transfer signing stage '{other}'"
            )))
        }
    };

    let after = get_transfer(&tx, &before.id)?;
    let sig_hash = compute_signature_hash(&actor.id, action_type, &before.id, &now, pin_verified);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: Some(&sig_hash),
            site_id: Some(&before.dest_site_id),
            action_type,
            entity_type: "site_transfer",
            entity_id: &before.id,
            batch_id: Some(&before.id),
            summary: &audit_summary,
            before_json: Some(serde_json::to_string(&before)?),
            after_json: Some(serde_json::to_string(&after)?),
            reason_notes: req.notes.as_deref().or(req.discrepancy_notes.as_deref()),
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "site_transfer",
        &after.id,
        Some(&after.transfer_number),
        "transfer_upsert",
        &actor.id,
        &actor_name,
        &serde_json::to_value(&after)?,
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&after)?)?;
    tx.commit()?;
    Ok(after)
}

/// Scans active temporary transfers and creates non-duplicate expiry/overdue notifications.
pub fn evaluate_transfer_expirations_tx(tx: &Transaction<'_>) -> AppResult<i64> {
    let mut stmt = tx.prepare(
        "SELECT id, transfer_number, expires_at, reminder_days_json, initiator_user_id
         FROM site_transfers
         WHERE transfer_type = 'temporary' AND status = 'active_temp' AND expires_at IS NOT NULL",
    )?;
    let rows: Vec<(String, String, String, String, String)> = stmt
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let now = Utc::now();
    let now_iso = now.to_rfc3339();
    let mut created_notifs = 0i64;

    for (tid, tnum, exp_str, rem_raw, initiator_id) in rows {
        let Some(exp_dt) = parse_iso_or_date(&exp_str) else {
            continue;
        };
        let reminder_days: Vec<i64> =
            serde_json::from_str(&rem_raw).unwrap_or_else(|_| vec![7, 3, 1]);
        let max_rem = reminder_days.iter().copied().max().unwrap_or(7);
        let days_left = (exp_dt - now).num_days();

        let (severity, title, message) = if exp_dt < now {
            (
                "critical",
                format!("OVERDUE Temporary Transfer: {tnum}"),
                format!(
                    "Temporary transfer {tnum} expired on {exp_str}. Immediate return verification required."
                ),
            )
        } else if days_left <= max_rem {
            (
                "warning",
                format!("Temporary Transfer Expiring Soon: {tnum}"),
                format!(
                    "Temporary transfer {tnum} expires in {days_left} day(s) ({exp_str})."
                ),
            )
        } else {
            continue;
        };

        let existing: i64 = tx.query_row(
            "SELECT COUNT(*) FROM notifications
             WHERE entity_type = 'site_transfer' AND entity_id = ?1 AND title = ?2 AND read = 0",
            params![tid, title],
            |r| r.get(0),
        )?;
        if existing == 0 {
            let nid = Uuid::now_v7().to_string();
            tx.execute(
                "INSERT INTO notifications (id, user_id, severity, category, title, message, entity_type, entity_id, read, created_at)
                 VALUES (?1, ?2, ?3, 'transfer_expiry', ?4, ?5, 'site_transfer', ?6, 0, ?7)",
                params![nid, initiator_id, severity, title, message, tid, now_iso],
            )?;
            created_notifs += 1;
        }
    }

    let _ = json!({}); // keep import clean if needed
    Ok(created_notifs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::verifier::verify_audit_integrity;
    use crate::auth::local::{complete_onboarding, create_user, login_local};
    use crate::db::migrations::run_migrations;
    use crate::db::seed::seed_reference_catalogs;
    use crate::domain::{ammo, analytics, assets, maintenance, sites};
    use crate::models::{
        AdjustAmmoRequest, AssetQueryRequest, CheckInRequest, CheckOutRequest,
        CreateAmmoLotRequest, CreateAssetRequest, CreateMaintenanceScheduleRequest,
        CreateSiteRequest, CreateUserRequest, FilterCondition, FilterRuleGroup, FilterRuleNode,
        OnboardingSetupRequest,
    };
    use chrono::Duration;
    use rusqlite::Connection;
    use serde_json::json;

    #[test]
    fn test_full_armory_lifecycle_transfers_custody_maintenance_and_audit() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_reference_catalogs(&conn).unwrap();

        // 1. Onboarding
        let (admin, site_a_id) = complete_onboarding(
            &mut conn,
            OnboardingSetupRequest {
                client_op_id: "op-onboard-1".to_string(),
                agency_name: "Armory Tracker".to_string(),
                auth_mode: "local".to_string(),
                admin_first_name: "Jane".to_string(),
                admin_last_name: "Commander".to_string(),
                admin_email: None,
                admin_username: "jcommander".to_string(),
                admin_password: "StrongPassword123!".to_string(),
                admin_pin: Some("4821".to_string()),
                first_site_name: "Central Campus HQ Armory".to_string(),
                first_site_code: "JEF".to_string(),
                first_site_address: Some("Training campus, building 1".to_string()),
                entra_config: None,
                load_sample_data: false,
            },
            "WS-TEST",
        )
        .unwrap();

        // Verify local login works
        let logged_in = login_local(&mut conn, "jcommander", "StrongPassword123!", "WS-TEST").unwrap();
        assert_eq!(logged_in.id, admin.id);

        // 2. Create second user (armorer) & second site (Site B)
        let armorer = create_user(
            &mut conn,
            &admin,
            CreateUserRequest {
                client_op_id: "op-user-2".to_string(),
                username: "marmorer".to_string(),
                first_name: "Mike".to_string(),
                last_name: "Armorer".to_string(),
                email: None,
                badge_number: Some("MO-104".to_string()),
                role: "armorer".to_string(),
                password: Some("ArmorerPass99!".to_string()),
                pin: Some("1234".to_string()),
                default_site_id: Some(site_a_id.clone()),
                auth_source: Some("local".to_string()),
                entra_oid: None,
            },
            "WS-TEST",
        )
        .unwrap();

        let site_b = sites::create_site(
            &mut conn,
            &admin,
            CreateSiteRequest {
                client_op_id: "op-site-b".to_string(),
                code: "STL".to_string(),
                name: "St. Louis Regional Armory".to_string(),
                agency_division: Some("Troop C".to_string()),
                address: None,
                tag_prefix: Some("MO-STL".to_string()),
                custom_asset_types_json: None,
                custom_fields_schema_json: None,
            },
            "WS-TEST",
        )
        .unwrap();

        // 3. Register a rifle with AR-15 BOM blueprint + an ammo lot
        let rifle = assets::create_asset(
            &mut conn,
            &admin,
            CreateAssetRequest {
                client_op_id: "op-asset-1".to_string(),
                asset_tag: None,
                barcode_value: None,
                serial_number: "COLT-MO-0001".to_string(),
                category: "rifle".to_string(),
                subcategory: Some("Patrol Carbine".to_string()),
                manufacturer_id: None,
                manufacturer_name: "Colt".to_string(),
                model: "M4A1 Patrol Carbine".to_string(),
                caliber_id: None,
                caliber_name: Some("5.56x45mm NATO".to_string()),
                action_type: Some("semi_auto".to_string()),
                barrel_length_in: Some(14.5),
                overall_length_in: Some(32.0),
                weight_oz: Some(112.0),
                finish: Some("Anodized Black".to_string()),
                site_id: site_a_id.clone(),
                location_id: None,
                condition: Some("new".to_string()),
                round_count: Some(0),
                blueprint_id: Some("BP-AR15-DI".to_string()),
                nfa_regulated: Some(true),
                nfa_tax_stamp: Some("MO-NFA-1001".to_string()),
                acquisition_date: Some("2025-01-10".to_string()),
                acquisition_cost: Some(1450.0),
                custom_fields_json: None,
                notes: None,
            },
            "WS-TEST",
        )
        .unwrap();

        // Verify idempotency returns exact same asset without duplication
        let rifle_dup = assets::create_asset(
            &mut conn,
            &admin,
            CreateAssetRequest {
                client_op_id: "op-asset-1".to_string(),
                asset_tag: None,
                barcode_value: None,
                serial_number: "COLT-MO-0001".to_string(),
                category: "rifle".to_string(),
                subcategory: None,
                manufacturer_id: None,
                manufacturer_name: "Colt".to_string(),
                model: "M4A1 Patrol Carbine".to_string(),
                caliber_id: None,
                caliber_name: Some("5.56x45mm NATO".to_string()),
                action_type: None,
                barrel_length_in: Some(14.5),
                overall_length_in: None,
                weight_oz: None,
                finish: None,
                site_id: site_a_id.clone(),
                location_id: None,
                condition: None,
                round_count: None,
                blueprint_id: None,
                nfa_regulated: None,
                nfa_tax_stamp: None,
                acquisition_date: None,
                acquisition_cost: None,
                custom_fields_json: None,
                notes: None,
            },
            "WS-TEST",
        )
        .unwrap();
        assert_eq!(rifle.id, rifle_dup.id);

        // Verify BOM was auto-instantiated
        let bom_parts = crate::domain::bom::get_asset_bom(&conn, &rifle.id, false).unwrap();
        assert!(bom_parts.len() >= 15);

        // 4. Create multi-property maintenance schedule (rifles with barrel_length_in > 9 on checkout_return)
        let sched = maintenance::create_maintenance_schedule(
            &mut conn,
            &admin,
            CreateMaintenanceScheduleRequest {
                client_op_id: "op-sched-1".to_string(),
                name: "Clean Long-Barrel Rifles After Use".to_string(),
                description: Some("Mandatory bore cleaning".to_string()),
                task_instructions: "Clean barrel, chamber, bolt carrier group, and lubricate.".to_string(),
                filter_rule_json: FilterRuleGroup {
                    op: "AND".to_string(),
                    rules: vec![
                        FilterRuleNode::Condition(FilterCondition {
                            field: "category".to_string(),
                            cmp: "eq".to_string(),
                            value: json!("rifle"),
                        }),
                        FilterRuleNode::Condition(FilterCondition {
                            field: "barrel_length_in".to_string(),
                            cmp: "gt".to_string(),
                            value: json!(9.0),
                        }),
                    ],
                },
                trigger_type: "checkout_return".to_string(),
                interval_days: None,
                interval_rounds: None,
                assigned_user_id: armorer.id.clone(),
                due_date: None,
            },
            "WS-TEST",
        )
        .unwrap();
        assert_eq!(sched.matching_asset_count, 1);

        // 5. Create ammo lot & check out rifle with ammo deduction
        let ammo_lot = ammo::create_ammo_lot(
            &mut conn,
            &admin,
            CreateAmmoLotRequest {
                client_op_id: "op-ammo-1".to_string(),
                site_id: site_a_id.clone(),
                location_id: None,
                caliber_id: None,
                caliber_name: "5.56x45mm NATO".to_string(),
                manufacturer_name: "Federal".to_string(),
                product_name: "XM193 55gr FMJ".to_string(),
                grain_weight: Some(55.0),
                bullet_type: "FMJ".to_string(),
                lot_number: "FED-2026-A1".to_string(),
                qty_rounds: 600,
                rounds_per_box: Some(20),
                low_stock_threshold: Some(500),
                cost_per_round: Some(0.45),
                expiration_date: None,
                notes: None,
            },
            "WS-TEST",
        )
        .unwrap();

        let co_txs = assets::checkout_assets(
            &mut conn,
            &admin,
            CheckOutRequest {
                client_op_id: "op-co-1".to_string(),
                asset_ids: vec![rifle.id.clone()],
                recipient_user_id: Some(armorer.id.clone()),
                recipient_name: "Mike Armorer".to_string(),
                recipient_badge: Some("MO-104".to_string()),
                purpose: "range_training".to_string(),
                expected_return_at: Some((Utc::now() + Duration::hours(8)).to_rfc3339()),
                ammo_lot_id: Some(ammo_lot.id.clone()),
                ammo_rounds_issued: Some(150),
                condition_out: "serviceable".to_string(),
                notes: Some("Annual rifle qualification".to_string()),
                signer_pin: Some("4821".to_string()),
            },
            "WS-TEST",
        )
        .unwrap();
        assert_eq!(co_txs.len(), 1);
        let lot_after_co = ammo::get_ammo_lot(&conn, &ammo_lot.id).unwrap();
        assert_eq!(lot_after_co.qty_rounds, 450);
        assert!(lot_after_co.is_low_stock);

        // 6. Check in rifle with 120 rounds fired -> propagates to BOM components & triggers maintenance task!
        assets::checkin_assets(
            &mut conn,
            &admin,
            CheckInRequest {
                client_op_id: "op-ci-1".to_string(),
                asset_ids: vec![rifle.id.clone()],
                return_location_id: None,
                condition_in: "serviceable".to_string(),
                rounds_fired: Some(120),
                malfunctions_reported: None,
                cleaned_before_return: false,
                send_to_armorer: false,
                notes: Some("Ran flawlessly".to_string()),
                signer_pin: Some("4821".to_string()),
            },
            "WS-TEST",
        )
        .unwrap();

        let rifle_after_ci = assets::get_asset(&conn, &rifle.id).unwrap();
        assert_eq!(rifle_after_ci.status, "in_vault");
        assert_eq!(rifle_after_ci.round_count, 120);

        let bom_after_ci = crate::domain::bom::get_asset_bom(&conn, &rifle.id, false).unwrap();
        assert!(bom_after_ci.iter().all(|c| c.round_count == 120));

        let tasks = maintenance::list_maintenance_tasks(&conn, Some(armorer.id.clone()), None).unwrap();
        assert_eq!(tasks.len(), 1);
        maintenance::complete_maintenance_task(
            &mut conn,
            &armorer,
            "op-mt-done-1".to_string(),
            tasks[0].id.clone(),
            "Bore scrubbed and oiled".to_string(),
            "WS-TEST",
        )
        .unwrap();

        // 7. Temporary transfer A -> B -> return
        let temp_xfer = create_transfer(
            &mut conn,
            &admin,
            CreateTransferRequest {
                client_op_id: "op-tx-temp-1".to_string(),
                transfer_type: "temporary".to_string(),
                origin_site_id: site_a_id.clone(),
                dest_site_id: site_b.id.clone(),
                asset_ids: vec![rifle.id.clone()],
                expires_at: Some((Utc::now() + Duration::days(3)).to_rfc3339()),
                reminder_days: Some(vec![7, 3, 1]),
                notes: Some("Mutual aid detail".to_string()),
                signer_pin: Some("4821".to_string()),
            },
            "WS-TEST",
        )
        .unwrap();
        assert_eq!(temp_xfer.status, "in_transit");

        let temp_rcvd = sign_transfer(
            &mut conn,
            &armorer,
            SignTransferRequest {
                client_op_id: "op-tx-temp-recv".to_string(),
                transfer_id: temp_xfer.id.clone(),
                row_version: temp_xfer.row_version,
                stage: "receive".to_string(),
                verified_asset_ids: vec![rifle.id.clone()],
                dest_location_id: None,
                discrepancy_notes: None,
                notes: None,
                signer_pin: Some("1234".to_string()),
            },
            "WS-TEST",
        )
        .unwrap();
        assert_eq!(temp_rcvd.status, "active_temp");
        assert!(temp_rcvd.is_expiring_soon);

        let temp_ret = sign_transfer(
            &mut conn,
            &admin,
            SignTransferRequest {
                client_op_id: "op-tx-temp-ret".to_string(),
                transfer_id: temp_rcvd.id.clone(),
                row_version: temp_rcvd.row_version,
                stage: "return_temp".to_string(),
                verified_asset_ids: vec![rifle.id.clone()],
                dest_location_id: None,
                discrepancy_notes: None,
                notes: None,
                signer_pin: None,
            },
            "WS-TEST",
        )
        .unwrap();
        assert_eq!(temp_ret.status, "returned");

        // 8. Permanent transfer A -> B with double-confirmation sign-off
        let perm_xfer = create_transfer(
            &mut conn,
            &armorer,
            CreateTransferRequest {
                client_op_id: "op-tx-perm-1".to_string(),
                transfer_type: "permanent".to_string(),
                origin_site_id: site_a_id.clone(),
                dest_site_id: site_b.id.clone(),
                asset_ids: vec![rifle.id.clone()],
                expires_at: None,
                reminder_days: None,
                notes: Some("Permanent reassignment to Troop C".to_string()),
                signer_pin: Some("1234".to_string()),
            },
            "WS-TEST",
        )
        .unwrap();
        assert_eq!(perm_xfer.status, "pending_origin_approval");

        // Same non-admin initiator cannot counter-sign own permanent transfer!
        let self_approve_err = sign_transfer(
            &mut conn,
            &armorer,
            SignTransferRequest {
                client_op_id: "op-tx-perm-self".to_string(),
                transfer_id: perm_xfer.id.clone(),
                row_version: perm_xfer.row_version,
                stage: "origin_approve".to_string(),
                verified_asset_ids: vec![],
                dest_location_id: None,
                discrepancy_notes: None,
                notes: None,
                signer_pin: None,
            },
            "WS-TEST",
        );
        assert!(self_approve_err.is_err());

        // Different approver (admin) counter-signs
        let perm_approved = sign_transfer(
            &mut conn,
            &admin,
            SignTransferRequest {
                client_op_id: "op-tx-perm-app".to_string(),
                transfer_id: perm_xfer.id.clone(),
                row_version: perm_xfer.row_version,
                stage: "origin_approve".to_string(),
                verified_asset_ids: vec![],
                dest_location_id: None,
                discrepancy_notes: None,
                notes: None,
                signer_pin: Some("4821".to_string()),
            },
            "WS-TEST",
        )
        .unwrap();
        assert_eq!(perm_approved.status, "in_transit");

        // Receiving custodian signs final acceptance
        let perm_done = sign_transfer(
            &mut conn,
            &armorer,
            SignTransferRequest {
                client_op_id: "op-tx-perm-done".to_string(),
                transfer_id: perm_approved.id.clone(),
                row_version: perm_approved.row_version,
                stage: "receive".to_string(),
                verified_asset_ids: vec![rifle.id.clone()],
                dest_location_id: None,
                discrepancy_notes: None,
                notes: None,
                signer_pin: Some("1234".to_string()),
            },
            "WS-TEST",
        )
        .unwrap();
        assert_eq!(perm_done.status, "completed");

        let moved_rifle = assets::get_asset(&conn, &rifle.id).unwrap();
        assert_eq!(moved_rifle.site_id, site_b.id);
        assert_eq!(moved_rifle.status, "in_vault");

        // 9. Adjust ammo lot with range_consume linked to asset
        ammo::adjust_ammo_lot(
            &mut conn,
            &admin,
            AdjustAmmoRequest {
                client_op_id: "op-ammo-adj".to_string(),
                ammo_lot_id: lot_after_co.id.clone(),
                row_version: lot_after_co.row_version,
                action: "range_consume".to_string(),
                delta_rounds: 50,
                recipient_name: Some("Range Master".to_string()),
                linked_asset_id: Some(rifle.id.clone()),
                increment_asset_rounds: true,
                notes: Some("Zeroing check".to_string()),
            },
            "WS-TEST",
        )
        .unwrap();
        assert_eq!(assets::get_asset(&conn, &rifle.id).unwrap().round_count, 170);

        // 10. Query & Analytics & Audit Hash Chain Integrity
        let qres = assets::query_assets(
            &conn,
            AssetQueryRequest {
                search: Some("COLT".to_string()),
                site_id: Some(site_b.id.clone()),
                status: None,
                category: None,
                caliber_id: None,
                manufacturer_id: None,
                group_id: None,
                filter_ast: None,
                sort_by: None,
                sort_dir: None,
                limit: None,
                offset: None,
            },
        )
        .unwrap();
        assert_eq!(qres.total_count, 1);

        let dash = analytics::get_dashboard_analytics(&conn, None).unwrap();
        assert_eq!(dash.total_assets, 1);
        assert_eq!(dash.low_stock_ammo_lots, 1);

        let audit_report = verify_audit_integrity(&conn).unwrap();
        assert!(audit_report.valid, "{}", audit_report.message);
        assert!(audit_report.total_entries_checked >= 12);
    }
}
