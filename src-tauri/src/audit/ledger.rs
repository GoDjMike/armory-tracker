use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::AppResult;
use crate::models::AuditEntryDto;

pub const GENESIS_HASH: &str = "GENESIS";

pub struct AuditWriteParams<'a> {
    pub actor_user_id: &'a str,
    pub actor_name: &'a str,
    pub actor_auth_mode: &'a str,
    pub signature_hash: Option<&'a str>,
    pub site_id: Option<&'a str>,
    pub action_type: &'a str,
    pub entity_type: &'a str,
    pub entity_id: &'a str,
    pub batch_id: Option<&'a str>,
    pub summary: &'a str,
    pub before_json: Option<String>,
    pub after_json: Option<String>,
    pub reason_notes: Option<&'a str>,
    pub workstation_id: &'a str,
}

#[allow(clippy::too_many_arguments)]
pub fn compute_entry_hash(
    seq_id: i64,
    occurred_at: &str,
    actor_user_id: &str,
    action_type: &str,
    entity_type: &str,
    entity_id: &str,
    before_json: Option<&str>,
    after_json: Option<&str>,
    reason_notes: Option<&str>,
    prev_hash: &str,
) -> String {
    let mut hasher = Sha256::new();
    let fields: [&str; 10] = [
        &seq_id.to_string(),
        occurred_at,
        actor_user_id,
        action_type,
        entity_type,
        entity_id,
        before_json.unwrap_or(""),
        after_json.unwrap_or(""),
        reason_notes.unwrap_or(""),
        prev_hash,
    ];
    for field in fields {
        hasher.update(field.as_bytes());
        hasher.update(b"\x1f");
    }
    hex::encode(hasher.finalize())
}

pub fn compute_signature_hash(
    user_id: &str,
    action_type: &str,
    entity_id: &str,
    occurred_at: &str,
    pin_verified: bool,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(user_id.as_bytes());
    hasher.update(b"|");
    hasher.update(action_type.as_bytes());
    hasher.update(b"|");
    hasher.update(entity_id.as_bytes());
    hasher.update(b"|");
    hasher.update(occurred_at.as_bytes());
    hasher.update(b"|");
    hasher.update(if pin_verified {
        b"PIN_VERIFIED".as_slice()
    } else {
        b"SESSION_SIGNED".as_slice()
    });
    hex::encode(hasher.finalize())
}

pub fn append_audit_entry(tx: &Transaction<'_>, p: AuditWriteParams<'_>) -> AppResult<i64> {
    let last_entry: Option<(i64, String)> = tx
        .query_row(
            "SELECT seq_id, entry_hash FROM audit_ledger ORDER BY seq_id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;

    let (next_seq_id, prev_hash) = match last_entry {
        Some((seq, hash)) => (seq + 1, hash),
        None => (1, GENESIS_HASH.to_string()),
    };

    let event_uuid = Uuid::now_v7().to_string();
    let occurred_at = Utc::now().to_rfc3339();
    let entry_hash = compute_entry_hash(
        next_seq_id,
        &occurred_at,
        p.actor_user_id,
        p.action_type,
        p.entity_type,
        p.entity_id,
        p.before_json.as_deref(),
        p.after_json.as_deref(),
        p.reason_notes,
        &prev_hash,
    );

    tx.execute(
        "INSERT INTO audit_ledger (
            seq_id, event_uuid, occurred_at, actor_user_id, actor_name, actor_auth_mode,
            signature_hash, site_id, action_type, entity_type, entity_id, batch_id,
            summary, before_json, after_json, reason_notes, workstation_id, prev_hash, entry_hash
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10, ?11, ?12,
            ?13, ?14, ?15, ?16, ?17, ?18, ?19
         )",
        params![
            next_seq_id,
            event_uuid,
            occurred_at,
            p.actor_user_id,
            p.actor_name,
            p.actor_auth_mode,
            p.signature_hash,
            p.site_id,
            p.action_type,
            p.entity_type,
            p.entity_id,
            p.batch_id,
            p.summary,
            p.before_json,
            p.after_json,
            p.reason_notes,
            p.workstation_id,
            prev_hash,
            entry_hash,
        ],
    )?;

    Ok(next_seq_id)
}

pub fn check_idempotency(tx: &Transaction<'_>, client_op_id: &str) -> AppResult<Option<String>> {
    if client_op_id.trim().is_empty() {
        return Ok(None);
    }
    let existing = tx
        .query_row(
            "SELECT result_json FROM processed_operations WHERE client_op_id = ?1",
            params![client_op_id],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    Ok(existing)
}

pub fn record_idempotency(
    tx: &Transaction<'_>,
    client_op_id: &str,
    result_json: &str,
) -> AppResult<()> {
    if client_op_id.trim().is_empty() {
        return Ok(());
    }
    let now = Utc::now().to_rfc3339();
    tx.execute(
        "INSERT OR IGNORE INTO processed_operations (client_op_id, result_json, created_at)
         VALUES (?1, ?2, ?3)",
        params![client_op_id, result_json, now],
    )?;
    Ok(())
}

pub fn query_audit_ledger(
    conn: &Connection,
    entity_type: Option<String>,
    entity_id: Option<String>,
    action_type: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> AppResult<Vec<AuditEntryDto>> {
    let mut sql = String::from(
        "SELECT seq_id, event_uuid, occurred_at, actor_user_id, actor_name, actor_auth_mode,
                site_id, action_type, entity_type, entity_id, batch_id, summary,
                before_json, after_json, reason_notes, workstation_id, prev_hash, entry_hash
         FROM audit_ledger WHERE 1=1",
    );
    let mut values: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(et) = entity_type.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(et));
        sql.push_str(&format!(" AND entity_type = ?{}", values.len()));
    }
    if let Some(eid) = entity_id.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(eid));
        sql.push_str(&format!(" AND entity_id = ?{}", values.len()));
    }
    if let Some(at) = action_type.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(at));
        sql.push_str(&format!(" AND action_type = ?{}", values.len()));
    }

    let lim = limit.unwrap_or(200).clamp(1, 2000);
    let off = offset.unwrap_or(0).max(0);
    values.push(rusqlite::types::Value::Integer(lim));
    let lim_idx = values.len();
    values.push(rusqlite::types::Value::Integer(off));
    let off_idx = values.len();

    sql.push_str(&format!(
        " ORDER BY seq_id DESC LIMIT ?{} OFFSET ?{}",
        lim_idx, off_idx
    ));

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values.iter()), |r| {
        Ok(AuditEntryDto {
            seq_id: r.get(0)?,
            event_uuid: r.get(1)?,
            occurred_at: r.get(2)?,
            actor_user_id: r.get(3)?,
            actor_name: r.get(4)?,
            actor_auth_mode: r.get(5)?,
            site_id: r.get(6)?,
            action_type: r.get(7)?,
            entity_type: r.get(8)?,
            entity_id: r.get(9)?,
            batch_id: r.get(10)?,
            summary: r.get(11)?,
            before_json: r.get(12)?,
            after_json: r.get(13)?,
            reason_notes: r.get(14)?,
            workstation_id: r.get(15)?,
            prev_hash: r.get(16)?,
            entry_hash: r.get(17)?,
        })
    })?;

    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
