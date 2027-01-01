use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use chrono::{SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::audit::ledger::{append_audit_entry, AuditWriteParams};
use crate::auth::local::full_name;
use crate::auth::rbac::{require_permission, Permission};
use crate::db::{begin_immediate, get_config, set_config, DbPool};
use crate::error::{AppError, AppResult};
use crate::models::{
    AssetDto, SyncConflictDto, SyncOperationDto, SyncPeerDto, SyncRunSummaryDto, UserDto,
};

static HLC_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn next_hlc_ts() -> String {
    let seq = HLC_COUNTER.fetch_add(1, Ordering::Relaxed) % 1_000_000;
    format!(
        "{}#{:06}",
        Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
        seq
    )
}

pub fn ensure_node_id(conn: &Connection) -> AppResult<String> {
    if let Some(existing) = get_config(conn, "sync_node_id")?.filter(|s| !s.trim().is_empty()) {
        return Ok(existing);
    }
    let id = Uuid::new_v4().to_string();
    set_config(conn, "sync_node_id", &id)?;
    Ok(id)
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

#[allow(clippy::too_many_arguments)]
pub fn record_sync_op(
    tx: &Transaction<'_>,
    origin_node_id: &str,
    entity_type: &str,
    entity_id: &str,
    natural_key: Option<&str>,
    op_type: &str,
    actor_user_id: &str,
    actor_name: &str,
    payload_json: &Value,
) -> AppResult<i64> {
    let op_id = Uuid::now_v7().to_string();
    let hlc_ts = next_hlc_ts();
    let now = Utc::now().to_rfc3339();
    let payload_str = serde_json::to_string(payload_json)?;
    let payload_sha256 = sha256_hex(&payload_str);

    tx.execute(
        "INSERT INTO sync_changelog (
            op_id, origin_node_id, hlc_ts, entity_type, entity_id, natural_key,
            op_type, actor_user_id, actor_name, payload_json, payload_sha256, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            op_id,
            origin_node_id,
            hlc_ts,
            entity_type,
            entity_id,
            natural_key,
            op_type,
            actor_user_id,
            actor_name,
            payload_str,
            payload_sha256,
            now,
        ],
    )?;

    Ok(tx.last_insert_rowid())
}

/// Convenience wrapper for domain mutations: resolves local `sync_node_id` automatically.
#[allow(clippy::too_many_arguments)]
pub fn record_local_sync_op_tx(
    tx: &Transaction<'_>,
    entity_type: &str,
    entity_id: &str,
    natural_key: Option<&str>,
    op_type: &str,
    actor_user_id: &str,
    actor_name: &str,
    payload_json: &Value,
) -> AppResult<i64> {
    let node_id = ensure_node_id(tx)?;
    record_sync_op(
        tx,
        &node_id,
        entity_type,
        entity_id,
        natural_key,
        op_type,
        actor_user_id,
        actor_name,
        payload_json,
    )
}

pub fn max_changelog_seq(conn: &Connection) -> AppResult<i64> {
    let seq: i64 = conn.query_row(
        "SELECT COALESCE(MAX(seq_id), 0) FROM sync_changelog",
        [],
        |r| r.get(0),
    )?;
    Ok(seq)
}

pub fn query_sync_changes(
    conn: &Connection,
    since_seq: i64,
    exclude_node: Option<&str>,
    limit: i64,
) -> AppResult<(i64, Vec<SyncOperationDto>)> {
    let lim = limit.clamp(1, 1000);
    let max_seq = max_changelog_seq(conn)?;

    let mut sql = String::from(
        "SELECT seq_id, op_id, origin_node_id, hlc_ts, entity_type, entity_id,
                natural_key, op_type, actor_user_id, actor_name, payload_json,
                payload_sha256, created_at
         FROM sync_changelog
         WHERE seq_id > ?1",
    );
    let mut values: Vec<rusqlite::types::Value> = vec![rusqlite::types::Value::Integer(since_seq)];
    if let Some(ex) = exclude_node.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(ex.to_string()));
        sql.push_str(&format!(" AND origin_node_id != ?{}", values.len()));
    }
    values.push(rusqlite::types::Value::Integer(lim));
    sql.push_str(&format!(" ORDER BY seq_id ASC LIMIT ?{}", values.len()));

    let mut stmt = conn.prepare(&sql)?;
    let ops = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            let payload_raw: String = r.get(10)?;
            Ok(SyncOperationDto {
                seq_id: r.get(0)?,
                op_id: r.get(1)?,
                origin_node_id: r.get(2)?,
                hlc_ts: r.get(3)?,
                entity_type: r.get(4)?,
                entity_id: r.get(5)?,
                natural_key: r.get(6)?,
                op_type: r.get(7)?,
                actor_user_id: r.get(8)?,
                actor_name: r.get(9)?,
                payload_json: serde_json::from_str(&payload_raw).unwrap_or_else(|_| json!({})),
                payload_sha256: r.get(11)?,
                created_at: r.get(12)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok((max_seq, ops))
}

fn remote_hlc_wins(remote_hlc: &str, remote_node: &str, local_ts: &str, local_node: &str) -> bool {
    let remote_base = remote_hlc.split('#').next().unwrap_or(remote_hlc);
    let local_base = local_ts.split('#').next().unwrap_or(local_ts);
    if remote_base != local_base {
        return remote_base > local_base;
    }
    if remote_hlc != local_hlc_pad(local_ts) {
        return remote_hlc > local_ts;
    }
    remote_node > local_node
}

fn local_hlc_pad(local_ts: &str) -> String {
    if local_ts.contains('#') {
        local_ts.to_string()
    } else {
        format!("{local_ts}#000000")
    }
}

fn ensure_synced_user_exists_tx(
    tx: &Transaction<'_>,
    user_id: &str,
    actor_name: &str,
) -> AppResult<String> {
    if user_id.trim().is_empty() {
        let fallback: Option<String> = tx
            .query_row("SELECT id FROM users ORDER BY created_at ASC LIMIT 1", [], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(id) = fallback {
            return Ok(id);
        }
    }
    let exists: i64 = tx.query_row(
        "SELECT COUNT(*) FROM users WHERE id = ?1",
        params![user_id],
        |r| r.get(0),
    )?;
    if exists > 0 {
        return Ok(user_id.to_string());
    }
    let parts: Vec<&str> = actor_name.split_whitespace().collect();
    let first = parts.first().copied().unwrap_or("Synced");
    let last = if parts.len() > 1 {
        parts[1..].join(" ")
    } else {
        "Operator".to_string()
    };
    let uname = format!(
        "synced_{}",
        &user_id.replace('-', "")[..user_id.replace('-', "").len().min(12)]
    );
    let now = Utc::now().to_rfc3339();
    tx.execute(
        "INSERT OR IGNORE INTO users (
            id, username, first_name, last_name, email, badge_number, role, auth_source,
            entra_oid, password_hash, pin_hash, default_site_id, active, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, NULL, NULL, 'armorer', 'local', NULL, NULL, NULL, NULL, 1, ?5, ?5)",
        params![user_id, uname, first, last, now],
    )?;
    Ok(user_id.to_string())
}

fn ensure_synced_site_exists_tx(
    tx: &Transaction<'_>,
    site_id: &str,
    site_name: Option<&str>,
) -> AppResult<String> {
    let exists: i64 = tx.query_row(
        "SELECT COUNT(*) FROM sites WHERE id = ?1",
        params![site_id],
        |r| r.get(0),
    )?;
    if exists > 0 {
        return Ok(site_id.to_string());
    }
    // Check if there's an existing site with matching name
    if let Some(sname) = site_name.filter(|s| !s.trim().is_empty()) {
        if let Some(existing_id) = tx
            .query_row(
                "SELECT id FROM sites WHERE LOWER(name) = LOWER(?1) LIMIT 1",
                params![sname],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        {
            return Ok(existing_id);
        }
    }
    let clean_name = site_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Synced Remote Armory");
    let code = format!(
        "SYNC-{}",
        &site_id.replace('-', "")[..site_id.replace('-', "").len().min(6)].to_uppercase()
    );
    let now = Utc::now().to_rfc3339();
    tx.execute(
        "INSERT OR IGNORE INTO sites (
            id, code, name, agency_division, address, tag_prefix,
            custom_asset_types_json, custom_fields_schema_json, active, row_version, created_at, updated_at
         ) VALUES (?1, ?2, ?3, 'Synced Peer Site', NULL, ?2, '[]', '[]', 1, 1, ?4, ?4)",
        params![site_id, code, clean_name, now],
    )?;
    Ok(site_id.to_string())
}

#[allow(clippy::too_many_arguments)]
fn log_sync_conflict_tx(
    tx: &Transaction<'_>,
    op_id: &str,
    peer_node_id: &str,
    entity_type: &str,
    entity_id: &str,
    natural_key: Option<&str>,
    resolution: &str,
    summary: &str,
    local_snapshot: Option<&Value>,
    remote_snapshot: Option<&Value>,
) -> AppResult<()> {
    let cid = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let local_str = local_snapshot.map(serde_json::to_string).transpose()?;
    let remote_str = remote_snapshot.map(serde_json::to_string).transpose()?;
    tx.execute(
        "INSERT INTO sync_conflicts (
            id, op_id, peer_node_id, entity_type, entity_id, natural_key,
            resolution, summary, local_snapshot_json, remote_snapshot_json, resolved, occurred_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11)",
        params![
            cid,
            op_id,
            peer_node_id,
            entity_type,
            entity_id,
            natural_key,
            resolution,
            summary,
            local_str,
            remote_str,
            now,
        ],
    )?;
    Ok(())
}

fn resolve_canonical_asset_id_tx(
    tx: &Transaction<'_>,
    entity_id: &str,
    natural_key: Option<&str>,
    payload: &Value,
) -> AppResult<Option<String>> {
    if let Some(id) = tx
        .query_row(
            "SELECT id FROM assets WHERE id = ?1",
            params![entity_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?
    {
        return Ok(Some(id));
    }
    let sn = payload
        .get("serial_number")
        .and_then(Value::as_str)
        .or(natural_key);
    if let Some(s) = sn.filter(|s| !s.trim().is_empty()) {
        if let Some(id) = tx
            .query_row(
                "SELECT id FROM assets WHERE LOWER(serial_number) = LOWER(?1) OR LOWER(asset_tag) = LOWER(?1) OR LOWER(barcode_value) = LOWER(?1) LIMIT 1",
                params![s],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

/// Applies remote sync operations using Triple-Layer Deduplication:
/// 1. `op_id` deduplication against `sync_changelog`
/// 2. Natural-key deduplication (`serial_number`/`asset_tag`/`barcode_value`, `sites.code`, `users.username`)
/// 3. Deterministic HLC resolution with conflict logging + union merge for append-only events.
/// Returns `(applied, deduplicated, conflicts)`.
pub fn apply_remote_sync_ops(
    conn: &mut Connection,
    _photos_dir: &Path,
    local_node_id: &str,
    peer_node_id: &str,
    ops: &[SyncOperationDto],
    workstation_id: &str,
) -> AppResult<(usize, usize, usize)> {
    if ops.is_empty() {
        return Ok((0, 0, 0));
    }

    let tx = begin_immediate(conn)?;
    let mut applied = 0usize;
    let mut deduplicated = 0usize;
    let mut conflicts = 0usize;
    let now = Utc::now().to_rfc3339();

    for op in ops {
        // Layer 1 Dedup: op_id already present or originated from ourselves
        if op.origin_node_id == local_node_id {
            deduplicated += 1;
            continue;
        }
        let seen: i64 = tx.query_row(
            "SELECT COUNT(*) FROM sync_changelog WHERE op_id = ?1",
            params![op.op_id],
            |r| r.get(0),
        )?;
        if seen > 0 {
            deduplicated += 1;
            continue;
        }

        let mut audit_already_logged = false;
        let actor_uid = ensure_synced_user_exists_tx(&tx, &op.actor_user_id, &op.actor_name)?;

        match op.op_type.as_str() {
            "upsert_asset" => {
                if let Ok(remote_asset) = serde_json::from_value::<AssetDto>(op.payload_json.clone()) {
                    let target_site_id = ensure_synced_site_exists_tx(
                        &tx,
                        &remote_asset.site_id,
                        Some(&remote_asset.site_name),
                    )?;

                    // Check exact ID first
                    let local_by_id: Option<(String, String, i64, i64)> = tx
                        .query_row(
                            "SELECT id, updated_at, round_count, row_version FROM assets WHERE id = ?1",
                            params![remote_asset.id],
                            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                        )
                        .optional()?;

                    if let Some((lid, local_updated, local_rounds, _local_ver)) = local_by_id {
                        // Layer 3: Deterministic HLC Resolution on existing entity
                        let local_snap = crate::domain::assets::get_asset(&tx, &lid)
                            .ok()
                            .and_then(|a| serde_json::to_value(a).ok());
                        if remote_hlc_wins(&op.hlc_ts, &op.origin_node_id, &local_updated, local_node_id) {
                            let merged_rounds = local_rounds.max(remote_asset.round_count);
                            let custom_str = serde_json::to_string(&remote_asset.custom_fields_json)?;
                            tx.execute(
                                "UPDATE assets
                                 SET category = ?1, subcategory = ?2, manufacturer_name = ?3,
                                     model = ?4, caliber_name = ?5, action_type = ?6,
                                     barrel_length_in = ?7, overall_length_in = ?8, weight_oz = ?9,
                                     finish = ?10, site_id = ?11, status = ?12, condition = ?13,
                                     round_count = ?14, assigned_user_name = ?15,
                                     nfa_regulated = ?16, nfa_tax_stamp = ?17,
                                     last_cleaned_at = COALESCE(?18, last_cleaned_at),
                                     last_inspected_at = COALESCE(?19, last_inspected_at),
                                     custom_fields_json = ?20, notes = ?21,
                                     row_version = row_version + 1, updated_at = ?22
                                 WHERE id = ?23",
                                params![
                                    remote_asset.category,
                                    remote_asset.subcategory,
                                    remote_asset.manufacturer_name,
                                    remote_asset.model,
                                    remote_asset.caliber_name,
                                    remote_asset.action_type,
                                    remote_asset.barrel_length_in,
                                    remote_asset.overall_length_in,
                                    remote_asset.weight_oz,
                                    remote_asset.finish,
                                    target_site_id,
                                    remote_asset.status,
                                    remote_asset.condition,
                                    merged_rounds,
                                    remote_asset.assigned_user_name,
                                    if remote_asset.nfa_regulated { 1i64 } else { 0i64 },
                                    remote_asset.nfa_tax_stamp,
                                    remote_asset.last_cleaned_at,
                                    remote_asset.last_inspected_at,
                                    custom_str,
                                    remote_asset.notes,
                                    op.hlc_ts,
                                    lid,
                                ],
                            )?;
                            applied += 1;
                            if local_snap.as_ref() != Some(&op.payload_json) {
                                log_sync_conflict_tx(
                                    &tx,
                                    &op.op_id,
                                    peer_node_id,
                                    "asset",
                                    &lid,
                                    Some(&remote_asset.serial_number),
                                    "hlc_remote_won",
                                    &format!(
                                        "Concurrent update on {} (S/N {}); remote HLC won cleanly",
                                        remote_asset.asset_tag, remote_asset.serial_number
                                    ),
                                    local_snap.as_ref(),
                                    Some(&op.payload_json),
                                )?;
                                conflicts += 1;
                            }
                        } else {
                            log_sync_conflict_tx(
                                &tx,
                                &op.op_id,
                                peer_node_id,
                                "asset",
                                &lid,
                                Some(&remote_asset.serial_number),
                                "hlc_local_won",
                                &format!(
                                    "Concurrent update on {} (S/N {}); local HLC preserved",
                                    remote_asset.asset_tag, remote_asset.serial_number
                                ),
                                local_snap.as_ref(),
                                Some(&op.payload_json),
                            )?;
                            conflicts += 1;
                            deduplicated += 1;
                        }
                    } else {
                        // Layer 2 Natural-Key Dedup: check serial_number, asset_tag, barcode_value
                        let nat_match: Option<(String, String, i64, String)> = tx
                            .query_row(
                                "SELECT id, updated_at, round_count, asset_tag FROM assets
                                 WHERE LOWER(serial_number) = LOWER(?1)
                                    OR LOWER(asset_tag) = LOWER(?2)
                                    OR LOWER(barcode_value) = LOWER(?3)
                                 LIMIT 1",
                                params![
                                    remote_asset.serial_number,
                                    remote_asset.asset_tag,
                                    remote_asset.barcode_value
                                ],
                                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                            )
                            .optional()?;

                        if let Some((canonical_id, local_updated, local_rounds, local_tag)) = nat_match {
                            let local_snap = crate::domain::assets::get_asset(&tx, &canonical_id)
                                .ok()
                                .and_then(|a| serde_json::to_value(a).ok());

                            if remote_hlc_wins(&op.hlc_ts, &op.origin_node_id, &local_updated, local_node_id) {
                                let merged_rounds = local_rounds.max(remote_asset.round_count);
                                tx.execute(
                                    "UPDATE assets
                                     SET condition = ?1, round_count = ?2,
                                         barrel_length_in = COALESCE(?3, barrel_length_in),
                                         finish = COALESCE(?4, finish),
                                         last_cleaned_at = COALESCE(?5, last_cleaned_at),
                                         last_inspected_at = COALESCE(?6, last_inspected_at),
                                         notes = COALESCE(?7, notes),
                                         row_version = row_version + 1, updated_at = ?8
                                     WHERE id = ?9",
                                    params![
                                        remote_asset.condition,
                                        merged_rounds,
                                        remote_asset.barrel_length_in,
                                        remote_asset.finish,
                                        remote_asset.last_cleaned_at,
                                        remote_asset.last_inspected_at,
                                        remote_asset.notes,
                                        op.hlc_ts,
                                        canonical_id,
                                    ],
                                )?;
                            }

                            let merge_summary = format!(
                                "Deduplicated remote asset '{}' (S/N {}) into canonical local asset '{}' (zero duplicates created)",
                                remote_asset.asset_tag, remote_asset.serial_number, local_tag
                            );
                            log_sync_conflict_tx(
                                &tx,
                                &op.op_id,
                                peer_node_id,
                                "asset",
                                &canonical_id,
                                Some(&remote_asset.serial_number),
                                "dedup_merged",
                                &merge_summary,
                                local_snap.as_ref(),
                                Some(&op.payload_json),
                            )?;
                            append_audit_entry(
                                &tx,
                                AuditWriteParams {
                                    actor_user_id: &actor_uid,
                                    actor_name: &op.actor_name,
                                    actor_auth_mode: "peer_sync",
                                    signature_hash: None,
                                    site_id: Some(&target_site_id),
                                    action_type: "SYNC_DEDUP_MERGE",
                                    entity_type: "asset",
                                    entity_id: &canonical_id,
                                    batch_id: Some(&op.op_id),
                                    summary: &merge_summary,
                                    before_json: local_snap.map(|v| v.to_string()),
                                    after_json: Some(op.payload_json.to_string()),
                                    reason_notes: Some("Triple-layer natural-key deduplication"),
                                    workstation_id,
                                },
                            )?;
                            audit_already_logged = true;
                            deduplicated += 1;
                            conflicts += 1;
                        } else {
                            // Brand new asset from peer — insert cleanly
                            let custom_str = serde_json::to_string(&remote_asset.custom_fields_json)?;
                            let bp_valid: Option<String> = remote_asset
                                .blueprint_id
                                .as_deref()
                                .and_then(|bp| {
                                    tx.query_row(
                                        "SELECT id FROM bom_blueprints WHERE id = ?1 OR code = ?1 LIMIT 1",
                                        params![bp],
                                        |r| r.get(0),
                                    )
                                    .optional()
                                    .ok()
                                    .flatten()
                                });
                            let cal_valid: Option<String> = remote_asset
                                .caliber_id
                                .as_deref()
                                .and_then(|cid| {
                                    tx.query_row(
                                        "SELECT id FROM catalog_calibers WHERE id = ?1",
                                        params![cid],
                                        |r| r.get(0),
                                    )
                                    .optional()
                                    .ok()
                                    .flatten()
                                });
                            let mfr_valid: Option<String> = remote_asset
                                .manufacturer_id
                                .as_deref()
                                .and_then(|mid| {
                                    tx.query_row(
                                        "SELECT id FROM catalog_manufacturers WHERE id = ?1",
                                        params![mid],
                                        |r| r.get(0),
                                    )
                                    .optional()
                                    .ok()
                                    .flatten()
                                });

                            tx.execute(
                                "INSERT INTO assets (
                                    id, asset_tag, barcode_value, serial_number, category, subcategory,
                                    manufacturer_id, manufacturer_name, model, caliber_id, caliber_name,
                                    action_type, barrel_length_in, overall_length_in, weight_oz, finish,
                                    site_id, location_id, status, condition, round_count, assigned_user_id,
                                    assigned_user_name, blueprint_id, nfa_regulated, nfa_tax_stamp,
                                    acquisition_date, acquisition_cost, last_cleaned_at, last_inspected_at,
                                    custom_fields_json, notes, row_version, created_at, updated_at
                                 ) VALUES (
                                    ?1, ?2, ?3, ?4, ?5, ?6,
                                    ?7, ?8, ?9, ?10, ?11,
                                    ?12, ?13, ?14, ?15, ?16,
                                    ?17, NULL, ?18, ?19, ?20, NULL,
                                    ?21, ?22, ?23, ?24,
                                    ?25, ?26, ?27, ?28,
                                    ?29, ?30, ?31, ?32, ?33
                                 )",
                                params![
                                    remote_asset.id,
                                    remote_asset.asset_tag,
                                    remote_asset.barcode_value,
                                    remote_asset.serial_number,
                                    remote_asset.category,
                                    remote_asset.subcategory,
                                    mfr_valid,
                                    remote_asset.manufacturer_name,
                                    remote_asset.model,
                                    cal_valid,
                                    remote_asset.caliber_name,
                                    remote_asset.action_type,
                                    remote_asset.barrel_length_in,
                                    remote_asset.overall_length_in,
                                    remote_asset.weight_oz,
                                    remote_asset.finish,
                                    target_site_id,
                                    remote_asset.status,
                                    remote_asset.condition,
                                    remote_asset.round_count,
                                    remote_asset.assigned_user_name,
                                    bp_valid,
                                    if remote_asset.nfa_regulated { 1i64 } else { 0i64 },
                                    remote_asset.nfa_tax_stamp,
                                    remote_asset.acquisition_date,
                                    remote_asset.acquisition_cost,
                                    remote_asset.last_cleaned_at,
                                    remote_asset.last_inspected_at,
                                    custom_str,
                                    remote_asset.notes,
                                    remote_asset.row_version,
                                    remote_asset.created_at,
                                    op.hlc_ts,
                                ],
                            )?;
                            applied += 1;
                        }
                    }
                }
            }
            "upsert_site" => {
                let code = op
                    .payload_json
                    .get("code")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_uppercase();
                let name = op
                    .payload_json
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("Remote Site");
                let existing_by_code: Option<(String, String)> = tx
                    .query_row(
                        "SELECT id, updated_at FROM sites WHERE UPPER(code) = ?1 LIMIT 1",
                        params![code],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                if let Some((eid, local_upd)) = existing_by_code {
                    if eid != op.entity_id {
                        log_sync_conflict_tx(
                            &tx,
                            &op.op_id,
                            peer_node_id,
                            "site",
                            &eid,
                            Some(&code),
                            "dedup_merged",
                            &format!("Deduplicated site code '{code}' into canonical local site '{eid}'"),
                            None,
                            Some(&op.payload_json),
                        )?;
                        conflicts += 1;
                        deduplicated += 1;
                    } else if remote_hlc_wins(&op.hlc_ts, &op.origin_node_id, &local_upd, local_node_id) {
                        tx.execute(
                            "UPDATE sites SET name = ?1, row_version = row_version + 1, updated_at = ?2 WHERE id = ?3",
                            params![name, op.hlc_ts, eid],
                        )?;
                        applied += 1;
                    } else {
                        deduplicated += 1;
                    }
                } else if !code.is_empty() {
                    let tag_prefix = op
                        .payload_json
                        .get("tag_prefix")
                        .and_then(Value::as_str)
                        .unwrap_or(&code);
                    tx.execute(
                        "INSERT OR IGNORE INTO sites (
                            id, code, name, agency_division, address, tag_prefix,
                            custom_asset_types_json, custom_fields_schema_json, active, row_version, created_at, updated_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, '[]', '[]', 1, 1, ?7, ?7)",
                        params![
                            op.entity_id,
                            code,
                            name,
                            op.payload_json.get("agency_division").and_then(Value::as_str),
                            op.payload_json.get("address").and_then(Value::as_str),
                            tag_prefix,
                            op.hlc_ts,
                        ],
                    )?;
                    applied += 1;
                }
            }
            "custody_checkout" | "custody_checkin" => {
                if let Some(asset_id) = resolve_canonical_asset_id_tx(
                    &tx,
                    op.payload_json
                        .get("asset_id")
                        .and_then(Value::as_str)
                        .unwrap_or(&op.entity_id),
                    op.natural_key.as_deref(),
                    &op.payload_json,
                )? {
                    let tx_id = op
                        .payload_json
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or(&op.op_id);
                    let action = if op.op_type == "custody_checkout" {
                        "checkout"
                    } else {
                        "checkin"
                    };
                    let recipient_name = op
                        .payload_json
                        .get("recipient_name")
                        .and_then(Value::as_str)
                        .unwrap_or("Custodian");
                    let condition = op
                        .payload_json
                        .get("condition")
                        .and_then(Value::as_str)
                        .unwrap_or("serviceable");
                    let rounds_fired = op
                        .payload_json
                        .get("rounds_fired")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    let occurred_at = op
                        .payload_json
                        .get("occurred_at")
                        .and_then(Value::as_str)
                        .unwrap_or(&op.created_at);

                    let inserted = tx.execute(
                        "INSERT OR IGNORE INTO custody_transactions (
                            id, asset_id, action, actor_user_id, actor_name, recipient_user_id,
                            recipient_name, recipient_badge, purpose, expected_return_at,
                            condition, rounds_fired, malfunctions_reported, notes, occurred_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                        params![
                            tx_id,
                            asset_id,
                            action,
                            actor_uid,
                            op.actor_name,
                            recipient_name,
                            op.payload_json.get("recipient_badge").and_then(Value::as_str),
                            op.payload_json.get("purpose").and_then(Value::as_str),
                            op.payload_json.get("expected_return_at").and_then(Value::as_str),
                            condition,
                            rounds_fired,
                            op.payload_json.get("malfunctions_reported").and_then(Value::as_str),
                            op.payload_json.get("notes").and_then(Value::as_str),
                            occurred_at,
                        ],
                    )?;

                    if inserted > 0 {
                        let local_upd: String = tx.query_row(
                            "SELECT updated_at FROM assets WHERE id = ?1",
                            params![asset_id],
                            |r| r.get(0),
                        )?;
                        if remote_hlc_wins(&op.hlc_ts, &op.origin_node_id, &local_upd, local_node_id) {
                            let new_status = if action == "checkout" {
                                "checked_out"
                            } else {
                                "in_vault"
                            };
                            let assigned = if action == "checkout" {
                                Some(recipient_name)
                            } else {
                                None
                            };
                            tx.execute(
                                "UPDATE assets
                                 SET status = ?1, condition = ?2, assigned_user_name = ?3,
                                     round_count = round_count + ?4, row_version = row_version + 1, updated_at = ?5
                                 WHERE id = ?6",
                                params![new_status, condition, assigned, rounds_fired, op.hlc_ts, asset_id],
                            )?;
                        }
                        applied += 1;
                    } else {
                        deduplicated += 1;
                    }
                }
            }
            "spot_check" => {
                if let Some(asset_id) = resolve_canonical_asset_id_tx(
                    &tx,
                    &op.entity_id,
                    op.natural_key.as_deref(),
                    &op.payload_json,
                )? {
                    let inspected_at = op
                        .payload_json
                        .get("inspected_at")
                        .and_then(Value::as_str)
                        .unwrap_or(&op.created_at);
                    tx.execute(
                        "UPDATE assets SET last_inspected_at = ?1, updated_at = ?2 WHERE id = ?3",
                        params![inspected_at, op.hlc_ts, asset_id],
                    )?;
                    applied += 1;
                }
            }
            "photo_upload" => {
                if let Some(asset_id) = resolve_canonical_asset_id_tx(
                    &tx,
                    op.payload_json
                        .get("asset_id")
                        .and_then(Value::as_str)
                        .unwrap_or(&op.entity_id),
                    op.natural_key.as_deref(),
                    &op.payload_json,
                )? {
                    let photo_id = op
                        .payload_json
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or(&op.entity_id);
                    let sha = op
                        .payload_json
                        .get("sha256")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let dup_sha: i64 = tx.query_row(
                        "SELECT COUNT(*) FROM asset_photos WHERE asset_id = ?1 AND sha256 = ?2 AND active = 1",
                        params![asset_id, sha],
                        |r| r.get(0),
                    )?;
                    if dup_sha > 0 {
                        deduplicated += 1;
                    } else {
                        let rel_path = op
                            .payload_json
                            .get("storage_rel_path")
                            .and_then(Value::as_str)
                            .map(String::from)
                            .unwrap_or_else(|| format!("{sha}.jpg"));
                        tx.execute(
                            "INSERT OR IGNORE INTO asset_photos (
                                id, asset_id, file_name, mime_type, byte_size, sha256,
                                storage_rel_path, caption, photo_type, captured_by_user_id,
                                captured_by_name, source_device, captured_at, active
                             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 1)",
                            params![
                                photo_id,
                                asset_id,
                                op.payload_json.get("file_name").and_then(Value::as_str).unwrap_or("photo.jpg"),
                                op.payload_json.get("mime_type").and_then(Value::as_str).unwrap_or("image/jpeg"),
                                op.payload_json.get("byte_size").and_then(Value::as_i64).unwrap_or(0),
                                sha,
                                rel_path,
                                op.payload_json.get("caption").and_then(Value::as_str),
                                op.payload_json.get("photo_type").and_then(Value::as_str).unwrap_or("general"),
                                actor_uid,
                                op.actor_name,
                                op.payload_json.get("source_device").and_then(Value::as_str).unwrap_or("desktop"),
                                op.payload_json.get("captured_at").and_then(Value::as_str).unwrap_or(&op.created_at),
                            ],
                        )?;
                        applied += 1;
                    }
                }
            }
            "ammo_upsert" => {
                if let Some(site_id_raw) = op.payload_json.get("site_id").and_then(Value::as_str) {
                    let site_id = ensure_synced_site_exists_tx(
                        &tx,
                        site_id_raw,
                        op.payload_json.get("site_name").and_then(Value::as_str),
                    )?;
                    let lot_num = op
                        .payload_json
                        .get("lot_number")
                        .and_then(Value::as_str)
                        .unwrap_or("SYNC-LOT");
                    let cal_name = op
                        .payload_json
                        .get("caliber_name")
                        .and_then(Value::as_str)
                        .unwrap_or("Unknown");
                    let qty = op
                        .payload_json
                        .get("qty_rounds")
                        .and_then(Value::as_i64)
                        .unwrap_or(0);
                    let existing: Option<(String, String)> = tx
                        .query_row(
                            "SELECT id, updated_at FROM ammo_lots WHERE id = ?1 OR (site_id = ?2 AND lot_number = ?3 AND caliber_name = ?4) LIMIT 1",
                            params![op.entity_id, site_id, lot_num, cal_name],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .optional()?;
                    if let Some((eid, local_upd)) = existing {
                        if remote_hlc_wins(&op.hlc_ts, &op.origin_node_id, &local_upd, local_node_id) {
                            tx.execute(
                                "UPDATE ammo_lots SET qty_rounds = ?1, row_version = row_version + 1, updated_at = ?2 WHERE id = ?3",
                                params![qty, op.hlc_ts, eid],
                            )?;
                            applied += 1;
                        } else {
                            deduplicated += 1;
                        }
                    } else {
                        tx.execute(
                            "INSERT OR IGNORE INTO ammo_lots (
                                id, site_id, location_id, caliber_id, caliber_name, manufacturer_name,
                                product_name, grain_weight, bullet_type, lot_number, qty_rounds,
                                rounds_per_box, low_stock_threshold, cost_per_round, expiration_date,
                                notes, row_version, created_at, updated_at
                             ) VALUES (?1, ?2, NULL, NULL, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 1, ?15, ?15)",
                            params![
                                op.entity_id,
                                site_id,
                                cal_name,
                                op.payload_json.get("manufacturer_name").and_then(Value::as_str).unwrap_or("Federal"),
                                op.payload_json.get("product_name").and_then(Value::as_str).unwrap_or("Duty Load"),
                                op.payload_json.get("grain_weight").and_then(Value::as_f64),
                                op.payload_json.get("bullet_type").and_then(Value::as_str).unwrap_or("FMJ"),
                                lot_num,
                                qty,
                                op.payload_json.get("rounds_per_box").and_then(Value::as_i64).unwrap_or(50),
                                op.payload_json.get("low_stock_threshold").and_then(Value::as_i64).unwrap_or(500),
                                op.payload_json.get("cost_per_round").and_then(Value::as_f64),
                                op.payload_json.get("expiration_date").and_then(Value::as_str),
                                op.payload_json.get("notes").and_then(Value::as_str),
                                op.hlc_ts,
                            ],
                        )?;
                        applied += 1;
                    }
                }
            }
            _ => {
                // Other op types are preserved in sync_changelog and audit_ledger for full traceability
                applied += 1;
            }
        }

        // Preserve remote op_id with original origin_node_id so it will never loop back
        let payload_str = serde_json::to_string(&op.payload_json)?;
        tx.execute(
            "INSERT OR IGNORE INTO sync_changelog (
                op_id, origin_node_id, hlc_ts, entity_type, entity_id, natural_key,
                op_type, actor_user_id, actor_name, payload_json, payload_sha256, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                op.op_id,
                op.origin_node_id,
                op.hlc_ts,
                op.entity_type,
                op.entity_id,
                op.natural_key,
                op.op_type,
                op.actor_user_id,
                op.actor_name,
                payload_str,
                op.payload_sha256,
                now,
            ],
        )?;

        if !audit_already_logged {
            append_audit_entry(
                &tx,
                AuditWriteParams {
                    actor_user_id: &actor_uid,
                    actor_name: &op.actor_name,
                    actor_auth_mode: "peer_sync",
                    signature_hash: None,
                    site_id: None,
                    action_type: "SYNC_OP_APPLIED",
                    entity_type: &op.entity_type,
                    entity_id: &op.entity_id,
                    batch_id: Some(&op.op_id),
                    summary: &format!(
                        "Synced {} on {} ({}) from peer {}",
                        op.op_type,
                        op.entity_type,
                        op.natural_key.as_deref().unwrap_or(&op.entity_id),
                        peer_node_id
                    ),
                    before_json: None,
                    after_json: Some(payload_str),
                    reason_notes: Some("Multi-desktop LAN peer sync"),
                    workstation_id,
                },
            )?;
        }
    }

    tx.commit()?;
    Ok((applied, deduplicated, conflicts))
}

// ============================================================================
// SYNC PEERS & CONFLICTS CRUD
// ============================================================================

pub fn list_sync_peers(conn: &Connection) -> AppResult<Vec<SyncPeerDto>> {
    let mut stmt = conn.prepare(
        "SELECT node_id, name, url, discovery_source, status, last_seen_at,
                last_sync_at, last_pulled_seq, last_pushed_seq, remote_asset_count,
                last_error, enabled
         FROM sync_peers
         ORDER BY status = 'online' DESC, name ASC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(SyncPeerDto {
                node_id: r.get(0)?,
                name: r.get(1)?,
                url: r.get(2)?,
                discovery_source: r.get(3)?,
                status: r.get(4)?,
                last_seen_at: r.get(5)?,
                last_sync_at: r.get(6)?,
                last_pulled_seq: r.get(7)?,
                last_pushed_seq: r.get(8)?,
                remote_asset_count: r.get(9)?,
                last_error: r.get(10)?,
                enabled: r.get::<_, i64>(11)? != 0,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub async fn add_sync_peer(
    pool: &DbPool,
    actor: &UserDto,
    name: String,
    url: String,
    workstation_id: &str,
) -> AppResult<SyncPeerDto> {
    require_permission(actor, Permission::ManageSystem)?;
    let clean_name = name.trim().to_string();
    let clean_url = url.trim().trim_end_matches('/').to_string();
    if clean_name.is_empty() || !clean_url.starts_with("http") {
        return Err(AppError::Validation(
            "Peer name and valid http(s):// URL are required".to_string(),
        ));
    }

    // Attempt quick probe to learn peer's real node_id & asset count
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let probe: Option<SyncInfoResponse> = match client
        .get(format!("{clean_url}/api/sync/info"))
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => resp.json().await.ok(),
        _ => None,
    };

    let (node_id, status, remote_assets, seen_at) = match probe {
        Some(info) => (
            info.node_id,
            "online".to_string(),
            Some(info.total_assets),
            Some(Utc::now().to_rfc3339()),
        ),
        None => (
            format!("manual-{}", &sha256_hex(&clean_url)[..16]),
            "offline".to_string(),
            None,
            None,
        ),
    };

    let mut conn = pool.get()?;
    let tx = begin_immediate(&mut conn)?;
    tx.execute(
        "INSERT INTO sync_peers (
            node_id, name, url, discovery_source, status, last_seen_at,
            last_sync_at, last_pulled_seq, last_pushed_seq, remote_asset_count, last_error, enabled
         ) VALUES (?1, ?2, ?3, 'manual', ?4, ?5, NULL, 0, 0, ?6, NULL, 1)
         ON CONFLICT(node_id) DO UPDATE SET
            name = excluded.name,
            url = excluded.url,
            status = excluded.status,
            last_seen_at = COALESCE(excluded.last_seen_at, sync_peers.last_seen_at),
            remote_asset_count = COALESCE(excluded.remote_asset_count, sync_peers.remote_asset_count),
            enabled = 1",
        params![node_id, clean_name, clean_url, status, seen_at, remote_assets],
    )?;

    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: actor.default_site_id.as_deref(),
            action_type: "SYNC_PEER_ADD",
            entity_type: "sync_peer",
            entity_id: &node_id,
            batch_id: None,
            summary: &format!("Added LAN sync peer '{}' ({})", clean_name, clean_url),
            before_json: None,
            after_json: Some(json!({"node_id": node_id, "name": clean_name, "url": clean_url}).to_string()),
            reason_notes: None,
            workstation_id,
        },
    )?;
    tx.commit()?;

    let peers = list_sync_peers(&conn)?;
    peers
        .into_iter()
        .find(|p| p.node_id == node_id)
        .ok_or_else(|| AppError::NotFound("Peer not found after insert".to_string()))
}

pub fn remove_sync_peer(
    conn: &mut Connection,
    actor: &UserDto,
    node_id: &str,
    workstation_id: &str,
) -> AppResult<()> {
    require_permission(actor, Permission::ManageSystem)?;
    let tx = begin_immediate(conn)?;
    tx.execute("DELETE FROM sync_peers WHERE node_id = ?1", params![node_id])?;
    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: actor.default_site_id.as_deref(),
            action_type: "SYNC_PEER_REMOVE",
            entity_type: "sync_peer",
            entity_id: node_id,
            batch_id: None,
            summary: &format!("Removed LAN sync peer '{}'", node_id),
            before_json: None,
            after_json: None,
            reason_notes: None,
            workstation_id,
        },
    )?;
    tx.commit()?;
    Ok(())
}

pub fn list_sync_conflicts(
    conn: &Connection,
    unresolved_only: bool,
) -> AppResult<Vec<SyncConflictDto>> {
    let sql = if unresolved_only {
        "SELECT id, op_id, peer_node_id, entity_type, entity_id, natural_key,
                resolution, summary, local_snapshot_json, remote_snapshot_json, resolved, occurred_at
         FROM sync_conflicts WHERE resolved = 0 ORDER BY occurred_at DESC LIMIT 500"
    } else {
        "SELECT id, op_id, peer_node_id, entity_type, entity_id, natural_key,
                resolution, summary, local_snapshot_json, remote_snapshot_json, resolved, occurred_at
         FROM sync_conflicts ORDER BY resolved ASC, occurred_at DESC LIMIT 500"
    };
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt
        .query_map([], |r| {
            let local_raw: Option<String> = r.get(8)?;
            let remote_raw: Option<String> = r.get(9)?;
            Ok(SyncConflictDto {
                id: r.get(0)?,
                op_id: r.get(1)?,
                peer_node_id: r.get(2)?,
                entity_type: r.get(3)?,
                entity_id: r.get(4)?,
                natural_key: r.get(5)?,
                resolution: r.get(6)?,
                summary: r.get(7)?,
                local_snapshot_json: local_raw
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok()),
                remote_snapshot_json: remote_raw
                    .as_deref()
                    .and_then(|s| serde_json::from_str(s).ok()),
                resolved: r.get::<_, i64>(10)? != 0,
                occurred_at: r.get(11)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn resolve_sync_conflict(
    conn: &mut Connection,
    actor: &UserDto,
    conflict_id: &str,
    workstation_id: &str,
) -> AppResult<()> {
    require_permission(actor, Permission::ManageAssets)?;
    let tx = begin_immediate(conn)?;
    tx.execute(
        "UPDATE sync_conflicts SET resolved = 1 WHERE id = ?1",
        params![conflict_id],
    )?;
    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: actor.default_site_id.as_deref(),
            action_type: "SYNC_CONFLICT_RESOLVE",
            entity_type: "sync_conflict",
            entity_id: conflict_id,
            batch_id: None,
            summary: &format!("Marked sync conflict '{}' as reviewed/resolved", conflict_id),
            before_json: None,
            after_json: None,
            reason_notes: None,
            workstation_id,
        },
    )?;
    tx.commit()?;
    Ok(())
}

// ============================================================================
// HTTP PEER-TO-PEER SYNC PROTOCOL CLIENT
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncInfoResponse {
    pub node_id: String,
    pub workstation_id: String,
    pub agency_name: String,
    pub max_seq: i64,
    pub total_assets: i64,
    pub server_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncChangesResponse {
    pub node_id: String,
    pub max_seq: i64,
    pub ops: Vec<SyncOperationDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPushRequest {
    pub from_node_id: String,
    pub ops: Vec<SyncOperationDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPushResponse {
    pub applied: usize,
    pub deduplicated: usize,
    pub conflicts: usize,
    pub max_seq: i64,
}

pub async fn sync_with_peer(
    pool: &DbPool,
    photos_dir: &Path,
    local_node_id: &str,
    peer: &SyncPeerDto,
    workstation_id: &str,
) -> AppResult<SyncRunSummaryDto> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| AppError::Internal(format!("HTTP client error: {e}")))?;

    let base_url = peer.url.trim_end_matches('/');

    // 1. Fetch remote info
    let info: SyncInfoResponse = client
        .get(format!("{base_url}/api/sync/info"))
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Peer '{}' unreachable: {e}", peer.name)))?
        .error_for_status()
        .map_err(|e| AppError::Internal(format!("Peer '{}' info error: {e}", peer.name)))?
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("Invalid sync info JSON: {e}")))?;

    if info.node_id == local_node_id {
        return Ok(SyncRunSummaryDto {
            peers_contacted: 1,
            peers_succeeded: 1,
            ops_pushed: 0,
            ops_pulled: 0,
            ops_applied: 0,
            ops_deduplicated: 0,
            conflicts_logged: 0,
            photos_synced: 0,
            errors: Vec::new(),
            completed_at: Utc::now().to_rfc3339(),
        });
    }

    // 2. Pull unseen ops from peer
    let pull_url = format!(
        "{base_url}/api/sync/changes?since_seq={}&exclude_node={}&limit=500",
        peer.last_pulled_seq, local_node_id
    );
    let changes: SyncChangesResponse = client
        .get(&pull_url)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Pull failed from '{}': {e}", peer.name)))?
        .error_for_status()
        .map_err(|e| AppError::Internal(format!("Pull HTTP error: {e}")))?
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("Invalid changes JSON: {e}")))?;

    let ops_pulled = changes.ops.len();
    let new_pulled_seq = changes
        .ops
        .last()
        .map(|o| o.seq_id)
        .unwrap_or(peer.last_pulled_seq)
        .max(peer.last_pulled_seq);

    let (ops_applied, ops_deduplicated, conflicts_logged) = {
        let mut conn = pool.get()?;
        apply_remote_sync_ops(
            &mut conn,
            photos_dir,
            local_node_id,
            &info.node_id,
            &changes.ops,
            workstation_id,
        )?
    };

    // Fetch missing photo blobs referenced by pulled photo_upload ops
    let mut photos_synced = 0usize;
    for op in &changes.ops {
        if op.op_type == "photo_upload" {
            if let (Some(photo_id), Some(rel_path)) = (
                op.payload_json.get("id").and_then(Value::as_str),
                op.payload_json
                    .get("storage_rel_path")
                    .and_then(Value::as_str),
            ) {
                let target = photos_dir.join(rel_path);
                if !target.exists() {
                    if let Ok(resp) = client
                        .get(format!("{base_url}/api/sync/photos/{photo_id}"))
                        .send()
                        .await
                    {
                        if resp.status().is_success() {
                            if let Ok(bytes) = resp.bytes().await {
                                let _ = std::fs::create_dir_all(photos_dir);
                                if std::fs::write(&target, &bytes).is_ok() {
                                    photos_synced += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. Push unseen local ops to peer
    let (_local_max, local_ops) = {
        let conn = pool.get()?;
        query_sync_changes(&conn, peer.last_pushed_seq, Some(&info.node_id), 500)?
    };

    let mut ops_pushed = 0usize;
    let mut new_pushed_seq = peer.last_pushed_seq;

    if !local_ops.is_empty() {
        // Upload any referenced photo binaries first so peer has files ready
        for op in &local_ops {
            if op.op_type == "photo_upload" {
                if let (Some(photo_id), Some(rel_path)) = (
                    op.payload_json.get("id").and_then(Value::as_str),
                    op.payload_json
                        .get("storage_rel_path")
                        .and_then(Value::as_str),
                ) {
                    let src = photos_dir.join(rel_path);
                    if let Ok(bytes) = std::fs::read(&src) {
                        if let Ok(resp) = client
                            .post(format!("{base_url}/api/sync/photos/{photo_id}"))
                            .header("X-Storage-Rel-Path", rel_path)
                            .body(bytes)
                            .send()
                            .await
                        {
                            if resp.status().is_success() {
                                photos_synced += 1;
                            }
                        }
                    }
                }
            }
        }

        let push_resp: SyncPushResponse = client
            .post(format!("{base_url}/api/sync/push"))
            .json(&SyncPushRequest {
                from_node_id: local_node_id.to_string(),
                ops: local_ops.clone(),
            })
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("Push failed to '{}': {e}", peer.name)))?
            .error_for_status()
            .map_err(|e| AppError::Internal(format!("Push HTTP error: {e}")))?
            .json()
            .await
            .map_err(|e| AppError::Internal(format!("Invalid push response JSON: {e}")))?;

        let _ = push_resp;
        ops_pushed = local_ops.len();
        new_pushed_seq = local_ops
            .last()
            .map(|o| o.seq_id)
            .unwrap_or(peer.last_pushed_seq);
    }

    // 4. Update peer watermarks
    let now = Utc::now().to_rfc3339();
    {
        let conn = pool.get()?;
        conn.execute(
            "UPDATE sync_peers
             SET status = 'online', last_seen_at = ?1, last_sync_at = ?1,
                 last_pulled_seq = ?2, last_pushed_seq = ?3,
                 remote_asset_count = ?4, last_error = NULL
             WHERE node_id = ?5",
            params![
                now,
                new_pulled_seq,
                new_pushed_seq,
                info.total_assets,
                peer.node_id,
            ],
        )?;
    }

    Ok(SyncRunSummaryDto {
        peers_contacted: 1,
        peers_succeeded: 1,
        ops_pushed,
        ops_pulled,
        ops_applied,
        ops_deduplicated,
        conflicts_logged,
        photos_synced,
        errors: Vec::new(),
        completed_at: now,
    })
}

pub async fn trigger_sync_all(
    pool: &DbPool,
    photos_dir: &Path,
    local_node_id: &str,
    workstation_id: &str,
    specific_peer: Option<&str>,
) -> AppResult<SyncRunSummaryDto> {
    let peers: Vec<SyncPeerDto> = {
        let conn = pool.get()?;
        list_sync_peers(&conn)?
            .into_iter()
            .filter(|p| {
                p.enabled
                    && p.node_id != local_node_id
                    && specific_peer.map(|sp| sp == p.node_id).unwrap_or(true)
            })
            .collect()
    };

    let mut summary = SyncRunSummaryDto {
        peers_contacted: peers.len(),
        peers_succeeded: 0,
        ops_pushed: 0,
        ops_pulled: 0,
        ops_applied: 0,
        ops_deduplicated: 0,
        conflicts_logged: 0,
        photos_synced: 0,
        errors: Vec::new(),
        completed_at: Utc::now().to_rfc3339(),
    };

    for peer in peers {
        match sync_with_peer(pool, photos_dir, local_node_id, &peer, workstation_id).await {
            Ok(res) => {
                summary.peers_succeeded += 1;
                summary.ops_pushed += res.ops_pushed;
                summary.ops_pulled += res.ops_pulled;
                summary.ops_applied += res.ops_applied;
                summary.ops_deduplicated += res.ops_deduplicated;
                summary.conflicts_logged += res.conflicts_logged;
                summary.photos_synced += res.photos_synced;
            }
            Err(e) => {
                let err_msg = format!("{}: {}", peer.name, e);
                if let Ok(conn) = pool.get() {
                    let _ = conn.execute(
                        "UPDATE sync_peers SET status = 'error', last_error = ?1 WHERE node_id = ?2",
                        params![err_msg, peer.node_id],
                    );
                }
                summary.errors.push(err_msg);
            }
        }
    }

    summary.completed_at = Utc::now().to_rfc3339();
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::verifier::verify_audit_integrity;
    use crate::auth::local::complete_onboarding;
    use crate::db::migrations::run_migrations;
    use crate::db::seed::seed_reference_catalogs;
    use crate::domain::assets;
    use crate::models::{CreateAssetRequest, OnboardingSetupRequest};

    fn setup_node_db(agency: &str, site_code: &str) -> (Connection, UserDto, String, String) {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_reference_catalogs(&conn).unwrap();
        let node_id = ensure_node_id(&conn).unwrap();
        let (admin, site_id) = complete_onboarding(
            &mut conn,
            OnboardingSetupRequest {
                client_op_id: format!("op-onboard-{site_code}"),
                agency_name: agency.to_string(),
                auth_mode: "local".to_string(),
                admin_first_name: "Admin".to_string(),
                admin_last_name: site_code.to_string(),
                admin_email: None,
                admin_username: "admin".to_string(),
                admin_password: "Password123!".to_string(),
                admin_pin: Some("1234".to_string()),
                first_site_name: "Central Campus HQ Armory".to_string(),
                first_site_code: site_code.to_string(),
                first_site_address: None,
                entra_config: None,
                load_sample_data: false,
            },
            &format!("WS-{site_code}"),
        )
        .unwrap();
        (conn, admin, site_id, node_id)
    }

    #[test]
    fn test_multi_desktop_sync_zero_duplication_same_serial_offline() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut conn_a, admin_a, site_a, node_a) = setup_node_db("Armory Tracker", "JEF");
        let (mut conn_b, admin_b, site_b, node_b) = setup_node_db("Armory Tracker", "JEF");
        assert_ne!(node_a, node_b);

        // Both Node A and Node B independently register the EXACT SAME serial number offline!
        let asset_a = assets::create_asset(
            &mut conn_a,
            &admin_a,
            CreateAssetRequest {
                client_op_id: "op-a-1".to_string(),
                asset_tag: Some("MO-SYNC-01".to_string()),
                barcode_value: None,
                serial_number: "MO-SYNC-DUP-001".to_string(),
                category: "rifle".to_string(),
                subcategory: None,
                manufacturer_id: None,
                manufacturer_name: "Colt".to_string(),
                model: "M4A1".to_string(),
                caliber_id: None,
                caliber_name: Some("5.56x45mm NATO".to_string()),
                action_type: Some("semi_auto".to_string()),
                barrel_length_in: Some(14.5),
                overall_length_in: None,
                weight_oz: None,
                finish: None,
                site_id: site_a,
                location_id: None,
                condition: Some("new".to_string()),
                round_count: Some(10),
                blueprint_id: None,
                nfa_regulated: None,
                nfa_tax_stamp: None,
                acquisition_date: None,
                acquisition_cost: None,
                custom_fields_json: None,
                notes: Some("Registered on Desktop A".to_string()),
            },
            "WS-A",
        )
        .unwrap();

        let asset_b = assets::create_asset(
            &mut conn_b,
            &admin_b,
            CreateAssetRequest {
                client_op_id: "op-b-1".to_string(),
                asset_tag: Some("MO-SYNC-01B".to_string()),
                barcode_value: None,
                serial_number: "MO-SYNC-DUP-001".to_string(),
                category: "rifle".to_string(),
                subcategory: None,
                manufacturer_id: None,
                manufacturer_name: "Colt".to_string(),
                model: "M4A1".to_string(),
                caliber_id: None,
                caliber_name: Some("5.56x45mm NATO".to_string()),
                action_type: Some("semi_auto".to_string()),
                barrel_length_in: Some(14.5),
                overall_length_in: None,
                weight_oz: None,
                finish: None,
                site_id: site_b,
                location_id: None,
                condition: Some("serviceable".to_string()),
                round_count: Some(25),
                blueprint_id: None,
                nfa_regulated: None,
                nfa_tax_stamp: None,
                acquisition_date: None,
                acquisition_cost: None,
                custom_fields_json: None,
                notes: Some("Registered on Desktop B".to_string()),
            },
            "WS-B",
        )
        .unwrap();
        assert_ne!(asset_a.id, asset_b.id);

        // Exchange changelogs: B -> A and A -> B
        let (_, ops_from_b) = query_sync_changes(&conn_b, 0, Some(&node_a), 500).unwrap();
        let (_, ops_from_a) = query_sync_changes(&conn_a, 0, Some(&node_b), 500).unwrap();
        assert!(!ops_from_b.is_empty());
        assert!(!ops_from_a.is_empty());

        let (_app_a, dedup_a, conf_a) =
            apply_remote_sync_ops(&mut conn_a, tmp.path(), &node_a, &node_b, &ops_from_b, "WS-A")
                .unwrap();
        let (_app_b, dedup_b, conf_b) =
            apply_remote_sync_ops(&mut conn_b, tmp.path(), &node_b, &node_a, &ops_from_a, "WS-B")
                .unwrap();

        assert!(dedup_a >= 1);
        assert!(conf_a >= 1);
        assert!(dedup_b >= 1);
        assert!(conf_b >= 1);

        // Assert BOTH databases have exactly 1 firearm (ZERO duplicates!)
        let count_a: i64 = conn_a
            .query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0))
            .unwrap();
        let count_b: i64 = conn_b
            .query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count_a, 1);
        assert_eq!(count_b, 1);

        // Assert sync_conflicts recorded dedup_merged
        let conflicts_a = list_sync_conflicts(&conn_a, false).unwrap();
        assert!(conflicts_a.iter().any(|c| c.resolution == "dedup_merged"));

        // Replaying the exact same ops again must be 100% Layer-1 deduplicated (0 applied, 0 new conflicts)
        let (app_replay, dedup_replay, conf_replay) =
            apply_remote_sync_ops(&mut conn_a, tmp.path(), &node_a, &node_b, &ops_from_b, "WS-A")
                .unwrap();
        assert_eq!(app_replay, 0);
        assert_eq!(conf_replay, 0);
        assert_eq!(dedup_replay, ops_from_b.len());

        // Verify both audit chains remain cryptographically intact!
        assert!(verify_audit_integrity(&conn_a).unwrap().valid);
        assert!(verify_audit_integrity(&conn_b).unwrap().valid);
    }
}
