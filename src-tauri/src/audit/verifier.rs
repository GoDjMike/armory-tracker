use chrono::Utc;
use rusqlite::Connection;

use crate::audit::ledger::{compute_entry_hash, GENESIS_HASH};
use crate::error::AppResult;
use crate::models::AuditVerificationReport;

/// Streams all audit_ledger rows in ascending seq_id order using O(1) memory,
/// verifying hash linkage from GENESIS, strict sequential continuity, and exact
/// SHA-256 recomputation on every row.
pub fn verify_audit_integrity(conn: &Connection) -> AppResult<AuditVerificationReport> {
    let mut stmt = conn.prepare(
        "SELECT seq_id, occurred_at, actor_user_id, action_type, entity_type, entity_id,
                before_json, after_json, reason_notes, prev_hash, entry_hash
         FROM audit_ledger
         ORDER BY seq_id ASC",
    )?;

    let mut rows = stmt.query([])?;
    let mut expected_prev_hash = GENESIS_HASH.to_string();
    let mut expected_seq_id: i64 = 1;
    let mut total_checked: i64 = 0;
    let mut first_seq_id: Option<i64> = None;
    let mut last_seq_id: Option<i64> = None;
    let mut head_hash: Option<String> = None;
    let mut broken_seq_ids: Vec<i64> = Vec::new();

    while let Some(row) = rows.next()? {
        let seq_id: i64 = row.get(0)?;
        let occurred_at: String = row.get(1)?;
        let actor_user_id: String = row.get(2)?;
        let action_type: String = row.get(3)?;
        let entity_type: String = row.get(4)?;
        let entity_id: String = row.get(5)?;
        let before_json: Option<String> = row.get(6)?;
        let after_json: Option<String> = row.get(7)?;
        let reason_notes: Option<String> = row.get(8)?;
        let prev_hash: String = row.get(9)?;
        let entry_hash: String = row.get(10)?;

        if first_seq_id.is_none() {
            first_seq_id = Some(seq_id);
        }
        last_seq_id = Some(seq_id);

        let recomputed = compute_entry_hash(
            seq_id,
            &occurred_at,
            &actor_user_id,
            &action_type,
            &entity_type,
            &entity_id,
            before_json.as_deref(),
            after_json.as_deref(),
            reason_notes.as_deref(),
            &prev_hash,
        );

        let seq_ok = seq_id == expected_seq_id;
        let prev_ok = prev_hash == expected_prev_hash;
        let hash_ok = recomputed == entry_hash;

        if !(seq_ok && prev_ok && hash_ok) {
            // Cap reported broken IDs to prevent unbounded memory on massively corrupted DBs
            if broken_seq_ids.len() < 1000 {
                broken_seq_ids.push(seq_id);
            }
        }

        expected_prev_hash = entry_hash.clone();
        head_hash = Some(entry_hash);
        expected_seq_id = seq_id + 1;
        total_checked += 1;
    }

    let valid = broken_seq_ids.is_empty();
    let message = if total_checked == 0 {
        "Audit ledger is empty (GENESIS state verified).".to_string()
    } else if valid {
        format!(
            "Audit ledger integrity VERIFIED: {} immutable entries intact from seq #{} to #{}.",
            total_checked,
            first_seq_id.unwrap_or(1),
            last_seq_id.unwrap_or(total_checked)
        )
    } else {
        format!(
            "AUDIT INTEGRITY FAILURE: {} broken or tampered entry(ies) detected (first broken seq #{}).",
            broken_seq_ids.len(),
            broken_seq_ids[0]
        )
    };

    Ok(AuditVerificationReport {
        valid,
        total_entries_checked: total_checked,
        first_seq_id,
        last_seq_id,
        head_hash,
        broken_seq_ids,
        verified_at: Utc::now().to_rfc3339(),
        message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::ledger::{append_audit_entry, AuditWriteParams};
    use crate::db::migrations::run_migrations;
    use rusqlite::Connection;

    #[test]
    fn test_audit_chain_integrity_and_immutability_triggers() {
        let mut conn = Connection::open_in_memory().unwrap();
        run_migrations(&conn).unwrap();

        let empty_report = verify_audit_integrity(&conn).unwrap();
        assert!(empty_report.valid);
        assert_eq!(empty_report.total_entries_checked, 0);

        {
            let tx = conn.transaction().unwrap();
            for i in 1..=5 {
                let seq = append_audit_entry(
                    &tx,
                    AuditWriteParams {
                        actor_user_id: "u1",
                        actor_name: "Test Admin",
                        actor_auth_mode: "local",
                        signature_hash: None,
                        site_id: Some("s1"),
                        action_type: "TEST_EVENT",
                        entity_type: "asset",
                        entity_id: &format!("a-{i}"),
                        batch_id: None,
                        summary: &format!("Test audit entry #{i}"),
                        before_json: None,
                        after_json: Some(format!(r#"{{"idx":{i}}}"#)),
                        reason_notes: Some("unit test"),
                        workstation_id: "TEST-WS",
                    },
                )
                .unwrap();
                assert_eq!(seq, i);
            }
            tx.commit().unwrap();
        }

        let report = verify_audit_integrity(&conn).unwrap();
        assert!(report.valid);
        assert_eq!(report.total_entries_checked, 5);
        assert_eq!(report.first_seq_id, Some(1));
        assert_eq!(report.last_seq_id, Some(5));
        assert!(report.broken_seq_ids.is_empty());

        // Verify SQLite BEFORE UPDATE trigger blocks tampering
        let upd_err = conn
            .execute(
                "UPDATE audit_ledger SET summary = 'TAMPERED' WHERE seq_id = 3",
                [],
            )
            .unwrap_err();
        assert!(upd_err.to_string().contains("IMMUTABLE_AUDIT_VIOLATION"));

        // Verify SQLite BEFORE DELETE trigger blocks deletion
        let del_err = conn
            .execute("DELETE FROM audit_ledger WHERE seq_id = 2", [])
            .unwrap_err();
        assert!(del_err.to_string().contains("IMMUTABLE_AUDIT_VIOLATION"));
    }
}
