use chrono::Utc;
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
use crate::domain::filter_engine::compile_filter_group;
use crate::domain::maintenance::evaluate_asset_event_triggers_tx;
use crate::error::{AppError, AppResult};
use crate::models::{
    AssetDto, AssetQueryRequest, AssetQueryResponse, CheckInRequest, CheckOutRequest,
    CreateAssetRequest, CustodyTransactionDto, FilterRuleGroup, UpdateAssetRequest, UserDto,
};
use crate::sync::engine::record_local_sync_op_tx;

const ASSET_SELECT_SQL: &str = "
    SELECT a.id, a.asset_tag, a.barcode_value, a.serial_number, a.category, a.subcategory,
           a.manufacturer_id, a.manufacturer_name, a.model, a.caliber_id, a.caliber_name,
           a.action_type, a.barrel_length_in, a.overall_length_in, a.weight_oz, a.finish,
           a.site_id, s.name AS site_name, a.location_id, l.name AS location_name,
           a.status, a.condition, a.round_count, a.assigned_user_id, a.assigned_user_name,
           a.blueprint_id, a.nfa_regulated, a.nfa_tax_stamp, a.acquisition_date,
           a.acquisition_cost, a.last_cleaned_at, a.last_inspected_at, a.custom_fields_json,
           a.notes, a.row_version, a.created_at, a.updated_at
    FROM assets a
    JOIN sites s ON s.id = a.site_id
    LEFT JOIN site_locations l ON l.id = a.location_id
";

pub fn map_asset_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AssetDto> {
    let custom_raw: String = r.get(32)?;
    Ok(AssetDto {
        id: r.get(0)?,
        asset_tag: r.get(1)?,
        barcode_value: r.get(2)?,
        serial_number: r.get(3)?,
        category: r.get(4)?,
        subcategory: r.get(5)?,
        manufacturer_id: r.get(6)?,
        manufacturer_name: r.get(7)?,
        model: r.get(8)?,
        caliber_id: r.get(9)?,
        caliber_name: r.get(10)?,
        action_type: r.get(11)?,
        barrel_length_in: r.get(12)?,
        overall_length_in: r.get(13)?,
        weight_oz: r.get(14)?,
        finish: r.get(15)?,
        site_id: r.get(16)?,
        site_name: r.get(17)?,
        location_id: r.get(18)?,
        location_name: r.get(19)?,
        status: r.get(20)?,
        condition: r.get(21)?,
        round_count: r.get(22)?,
        assigned_user_id: r.get(23)?,
        assigned_user_name: r.get(24)?,
        blueprint_id: r.get(25)?,
        nfa_regulated: r.get::<_, i64>(26)? != 0,
        nfa_tax_stamp: r.get(27)?,
        acquisition_date: r.get(28)?,
        acquisition_cost: r.get(29)?,
        last_cleaned_at: r.get(30)?,
        last_inspected_at: r.get(31)?,
        custom_fields_json: serde_json::from_str(&custom_raw).unwrap_or_else(|_| json!({})),
        notes: r.get(33)?,
        row_version: r.get(34)?,
        created_at: r.get(35)?,
        updated_at: r.get(36)?,
    })
}

pub fn get_asset(conn: &Connection, id: &str) -> AppResult<AssetDto> {
    let sql = format!("{ASSET_SELECT_SQL} WHERE a.id = ?1");
    conn.query_row(&sql, params![id], map_asset_row)
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Asset '{id}' not found")))
}

pub fn lookup_asset_by_barcode(conn: &Connection, code: &str) -> AppResult<Option<AssetDto>> {
    let needle = code.trim();
    if needle.is_empty() {
        return Ok(None);
    }
    let sql = format!(
        "{ASSET_SELECT_SQL}
         WHERE LOWER(a.barcode_value) = LOWER(?1)
            OR LOWER(a.asset_tag) = LOWER(?1)
            OR LOWER(a.serial_number) = LOWER(?1)
         LIMIT 1"
    );
    let found = conn.query_row(&sql, params![needle], map_asset_row).optional()?;
    Ok(found)
}

pub fn query_assets(conn: &Connection, req: AssetQueryRequest) -> AppResult<AssetQueryResponse> {
    let mut where_clauses: Vec<String> = vec!["1=1".to_string()];
    let mut values: Vec<rusqlite::types::Value> = Vec::new();

    if let Some(search) = req.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        values.push(rusqlite::types::Value::Text(format!("%{search}%")));
        let idx = values.len();
        where_clauses.push(format!(
            "(LOWER(a.asset_tag) LIKE LOWER(?{idx})
              OR LOWER(a.barcode_value) LIKE LOWER(?{idx})
              OR LOWER(a.serial_number) LIKE LOWER(?{idx})
              OR LOWER(a.manufacturer_name) LIKE LOWER(?{idx})
              OR LOWER(a.model) LIKE LOWER(?{idx})
              OR LOWER(COALESCE(a.caliber_name, '')) LIKE LOWER(?{idx})
              OR LOWER(COALESCE(a.assigned_user_name, '')) LIKE LOWER(?{idx})
              OR LOWER(COALESCE(a.notes, '')) LIKE LOWER(?{idx}))"
        ));
    }

    if let Some(site_id) = req.site_id.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(site_id));
        where_clauses.push(format!("a.site_id = ?{}", values.len()));
    }

    if let Some(status) = req.status.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(status));
        where_clauses.push(format!("LOWER(a.status) = LOWER(?{})", values.len()));
    }

    if let Some(category) = req.category.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(category));
        where_clauses.push(format!("LOWER(a.category) = LOWER(?{})", values.len()));
    }

    if let Some(caliber_id) = req.caliber_id.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(caliber_id));
        where_clauses.push(format!("a.caliber_id = ?{}", values.len()));
    }

    if let Some(mfr_id) = req.manufacturer_id.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(mfr_id));
        where_clauses.push(format!("a.manufacturer_id = ?{}", values.len()));
    }

    if let Some(group_id) = req.group_id.filter(|s| !s.trim().is_empty()) {
        let group_meta: Option<(String, Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT group_type, filter_rule_json, site_id FROM asset_groups WHERE id = ?1",
                params![group_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((gtype, filter_raw, gsite)) = group_meta {
            if gtype == "smart" {
                if let Some(raw) = filter_raw {
                    if let Ok(ast) = serde_json::from_str::<FilterRuleGroup>(&raw) {
                        let clause = compile_filter_group(&ast, "a", &mut values)?;
                        where_clauses.push(clause);
                    }
                }
                if let Some(sid) = gsite.filter(|s| !s.is_empty()) {
                    values.push(rusqlite::types::Value::Text(sid));
                    where_clauses.push(format!("a.site_id = ?{}", values.len()));
                }
            } else {
                values.push(rusqlite::types::Value::Text(group_id));
                where_clauses.push(format!(
                    "a.id IN (SELECT asset_id FROM asset_group_members WHERE group_id = ?{})",
                    values.len()
                ));
            }
        } else {
            where_clauses.push("1=0".to_string());
        }
    }

    if let Some(ast) = &req.filter_ast {
        let clause = compile_filter_group(ast, "a", &mut values)?;
        where_clauses.push(clause);
    }

    let where_sql = where_clauses.join(" AND ");

    let count_sql = format!(
        "SELECT COUNT(*) FROM assets a JOIN sites s ON s.id = a.site_id WHERE {where_sql}"
    );
    let total_count: i64 =
        conn.query_row(&count_sql, rusqlite::params_from_iter(values.iter()), |r| {
            r.get(0)
        })?;

    let sort_col = match req.sort_by.as_deref().unwrap_or("asset_tag") {
        "asset_tag" => "a.asset_tag",
        "serial_number" => "a.serial_number",
        "category" => "a.category",
        "manufacturer_name" => "a.manufacturer_name",
        "model" => "a.model",
        "caliber_name" => "a.caliber_name",
        "status" => "a.status",
        "condition" => "a.condition",
        "round_count" => "a.round_count",
        "barrel_length_in" => "a.barrel_length_in",
        "site_name" => "s.name",
        "created_at" => "a.created_at",
        "updated_at" => "a.updated_at",
        _ => "a.asset_tag",
    };
    let sort_dir = match req.sort_dir.as_deref().unwrap_or("asc").to_lowercase().as_str() {
        "desc" => "DESC",
        _ => "ASC",
    };

    let lim = req.limit.unwrap_or(200).clamp(1, 5000);
    let off = req.offset.unwrap_or(0).max(0);

    values.push(rusqlite::types::Value::Integer(lim));
    let lim_idx = values.len();
    values.push(rusqlite::types::Value::Integer(off));
    let off_idx = values.len();

    let data_sql = format!(
        "{ASSET_SELECT_SQL}
         WHERE {where_sql}
         ORDER BY {sort_col} {sort_dir}, a.id ASC
         LIMIT ?{lim_idx} OFFSET ?{off_idx}"
    );

    let mut stmt = conn.prepare(&data_sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values.iter()), map_asset_row)?;
    let mut items = Vec::new();
    for r in rows {
        items.push(r?);
    }

    Ok(AssetQueryResponse { items, total_count })
}

fn generate_asset_tag(tx: &Transaction<'_>, site_id: &str) -> AppResult<String> {
    let prefix: String = tx
        .query_row(
            "SELECT tag_prefix FROM sites WHERE id = ?1",
            params![site_id],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_else(|| "ARM".to_string());
    let count: i64 = tx.query_row(
        "SELECT COUNT(*) FROM assets WHERE site_id = ?1",
        params![site_id],
        |r| r.get(0),
    )?;
    let mut seq = count + 1;
    loop {
        let candidate = format!("{}-{:05}", prefix, seq);
        let exists: i64 = tx.query_row(
            "SELECT COUNT(*) FROM assets WHERE asset_tag = ?1 OR barcode_value = ?1",
            params![candidate],
            |r| r.get(0),
        )?;
        if exists == 0 {
            return Ok(candidate);
        }
        seq += 1;
    }
}

pub fn create_asset(
    conn: &mut Connection,
    actor: &UserDto,
    req: CreateAssetRequest,
    workstation_id: &str,
) -> AppResult<AssetDto> {
    require_permission(actor, Permission::ManageAssets)?;

    if req.serial_number.trim().is_empty()
        || req.manufacturer_name.trim().is_empty()
        || req.model.trim().is_empty()
        || req.category.trim().is_empty()
        || req.site_id.trim().is_empty()
    {
        return Err(AppError::Validation(
            "serial_number, manufacturer_name, model, category, and site_id are required"
                .to_string(),
        ));
    }

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let site_exists: i64 = tx.query_row(
        "SELECT COUNT(*) FROM sites WHERE id = ?1",
        params![req.site_id],
        |r| r.get(0),
    )?;
    if site_exists == 0 {
        return Err(AppError::NotFound(format!(
            "Site '{}' not found",
            req.site_id
        )));
    }

    let serial_number = req.serial_number.trim().to_string();
    let dup_sn: i64 = tx.query_row(
        "SELECT COUNT(*) FROM assets WHERE LOWER(serial_number) = LOWER(?1)",
        params![serial_number],
        |r| r.get(0),
    )?;
    if dup_sn > 0 {
        return Err(AppError::Conflict(format!(
            "An asset with serial number '{}' already exists",
            serial_number
        )));
    }

    let asset_tag = match req
        .asset_tag
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(t) => t.to_uppercase(),
        None => generate_asset_tag(&tx, &req.site_id)?,
    };

    let barcode_value = match req
        .barcode_value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(b) => b.to_uppercase(),
        None => asset_tag.clone(),
    };

    let dup_tag: i64 = tx.query_row(
        "SELECT COUNT(*) FROM assets WHERE LOWER(asset_tag) = LOWER(?1) OR LOWER(barcode_value) = LOWER(?2)",
        params![asset_tag, barcode_value],
        |r| r.get(0),
    )?;
    if dup_tag > 0 {
        return Err(AppError::Conflict(format!(
            "Asset tag '{}' or barcode '{}' is already in use",
            asset_tag, barcode_value
        )));
    }

    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let condition = req
        .condition
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("serviceable")
        .to_string();
    let custom_json = serde_json::to_string(&req.custom_fields_json.unwrap_or_else(|| json!({})))?;
    let bp_id = req.blueprint_id.filter(|s| !s.trim().is_empty());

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
            ?17, ?18, 'in_vault', ?19, ?20, NULL,
            NULL, ?21, ?22, ?23,
            ?24, ?25, NULL, NULL,
            ?26, ?27, 1, ?28, ?28
         )",
        params![
            id,
            asset_tag,
            barcode_value,
            serial_number,
            req.category.trim().to_lowercase(),
            req.subcategory.as_deref().map(str::trim),
            req.manufacturer_id.filter(|s| !s.trim().is_empty()),
            req.manufacturer_name.trim(),
            req.model.trim(),
            req.caliber_id.filter(|s| !s.trim().is_empty()),
            req.caliber_name.as_deref().map(str::trim),
            req.action_type.as_deref().map(str::trim),
            req.barrel_length_in,
            req.overall_length_in,
            req.weight_oz,
            req.finish.as_deref().map(str::trim),
            req.site_id,
            req.location_id.filter(|s| !s.trim().is_empty()),
            condition,
            req.round_count.unwrap_or(0).max(0),
            bp_id,
            if req.nfa_regulated.unwrap_or(false) {
                1i64
            } else {
                0i64
            },
            req.nfa_tax_stamp.as_deref().map(str::trim),
            req.acquisition_date.as_deref().map(str::trim),
            req.acquisition_cost,
            custom_json,
            req.notes.as_deref().map(str::trim),
            now,
        ],
    )?;

    let actor_name = full_name(actor);
    if let Some(ref blueprint) = bp_id {
        crate::domain::bom::instantiate_blueprint_for_asset_tx(
            &tx,
            &id,
            blueprint,
            Some(req.manufacturer_name.trim()),
        )?;
    }

    let created = get_asset(&tx, &id)?;
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: Some(&created.site_id),
            action_type: "ASSET_CREATE",
            entity_type: "asset",
            entity_id: &created.id,
            batch_id: None,
            summary: &format!(
                "Registered {} {} {} (Tag: {}, S/N: {})",
                created.category,
                created.manufacturer_name,
                created.model,
                created.asset_tag,
                created.serial_number
            ),
            before_json: None,
            after_json: Some(serde_json::to_string(&created)?),
            reason_notes: None,
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "asset",
        &created.id,
        Some(&created.serial_number),
        "upsert_asset",
        &actor.id,
        &actor_name,
        &serde_json::to_value(&created)?,
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&created)?)?;
    tx.commit()?;
    Ok(created)
}

pub fn update_asset(
    conn: &mut Connection,
    actor: &UserDto,
    req: UpdateAssetRequest,
    workstation_id: &str,
) -> AppResult<AssetDto> {
    require_permission(actor, Permission::ManageAssets)?;

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let before = get_asset(&tx, &req.id)?;
    if before.row_version != req.row_version {
        return Err(AppError::Conflict(format!(
            "Asset '{}' was updated concurrently (expected version {}, current {})",
            before.asset_tag, req.row_version, before.row_version
        )));
    }

    let asset_tag = req
        .asset_tag
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase())
        .unwrap_or_else(|| before.asset_tag.clone());
    let barcode_value = req
        .barcode_value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase())
        .unwrap_or_else(|| before.barcode_value.clone());
    let subcategory = req.subcategory.or_else(|| before.subcategory.clone());
    let manufacturer_id = req.manufacturer_id.or_else(|| before.manufacturer_id.clone());
    let manufacturer_name = req
        .manufacturer_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&before.manufacturer_name)
        .to_string();
    let model = req
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&before.model)
        .to_string();
    let caliber_id = req.caliber_id.or_else(|| before.caliber_id.clone());
    let caliber_name = req.caliber_name.or_else(|| before.caliber_name.clone());
    let action_type = req.action_type.or_else(|| before.action_type.clone());
    let barrel_length_in = req.barrel_length_in.or(before.barrel_length_in);
    let overall_length_in = req.overall_length_in.or(before.overall_length_in);
    let weight_oz = req.weight_oz.or(before.weight_oz);
    let finish = req.finish.or_else(|| before.finish.clone());
    let location_id = req.location_id.or_else(|| before.location_id.clone());
    let condition = req.condition.unwrap_or_else(|| before.condition.clone());
    let round_count = req.round_count.unwrap_or(before.round_count).max(0);
    let nfa_regulated = req.nfa_regulated.unwrap_or(before.nfa_regulated);
    let nfa_tax_stamp = req.nfa_tax_stamp.or_else(|| before.nfa_tax_stamp.clone());
    let custom_json = serde_json::to_string(
        &req.custom_fields_json
            .unwrap_or_else(|| before.custom_fields_json.clone()),
    )?;
    let notes = req.notes.or_else(|| before.notes.clone());
    let now = Utc::now().to_rfc3339();

    let updated = tx.execute(
        "UPDATE assets
         SET asset_tag = ?1, barcode_value = ?2, subcategory = ?3,
             manufacturer_id = ?4, manufacturer_name = ?5, model = ?6,
             caliber_id = ?7, caliber_name = ?8, action_type = ?9,
             barrel_length_in = ?10, overall_length_in = ?11, weight_oz = ?12,
             finish = ?13, location_id = ?14, condition = ?15, round_count = ?16,
             nfa_regulated = ?17, nfa_tax_stamp = ?18, custom_fields_json = ?19,
             notes = ?20, row_version = row_version + 1, updated_at = ?21
         WHERE id = ?22 AND row_version = ?23",
        params![
            asset_tag,
            barcode_value,
            subcategory,
            manufacturer_id,
            manufacturer_name,
            model,
            caliber_id,
            caliber_name,
            action_type,
            barrel_length_in,
            overall_length_in,
            weight_oz,
            finish,
            location_id,
            condition,
            round_count,
            if nfa_regulated { 1i64 } else { 0i64 },
            nfa_tax_stamp,
            custom_json,
            notes,
            now,
            req.id,
            req.row_version,
        ],
    )?;
    if updated == 0 {
        return Err(AppError::Conflict(
            "Optimistic concurrency check failed while updating asset".to_string(),
        ));
    }

    let after = get_asset(&tx, &req.id)?;
    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: Some(&after.site_id),
            action_type: "ASSET_UPDATE",
            entity_type: "asset",
            entity_id: &after.id,
            batch_id: None,
            summary: &format!(
                "Updated asset {} (S/N: {})",
                after.asset_tag, after.serial_number
            ),
            before_json: Some(serde_json::to_string(&before)?),
            after_json: Some(serde_json::to_string(&after)?),
            reason_notes: req.reason_notes.as_deref(),
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "asset",
        &after.id,
        Some(&after.serial_number),
        "upsert_asset",
        &actor.id,
        &actor_name,
        &serde_json::to_value(&after)?,
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&after)?)?;
    tx.commit()?;
    Ok(after)
}

pub fn retire_asset(
    conn: &mut Connection,
    actor: &UserDto,
    client_op_id: String,
    id: String,
    row_version: i64,
    reason: String,
    workstation_id: &str,
) -> AppResult<AssetDto> {
    require_permission(actor, Permission::ManageAssets)?;
    if reason.trim().is_empty() {
        return Err(AppError::Validation(
            "A documented reason is required to retire an asset".to_string(),
        ));
    }

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let before = get_asset(&tx, &id)?;
    if before.row_version != row_version {
        return Err(AppError::Conflict(format!(
            "Asset '{}' version mismatch (expected {}, current {})",
            before.asset_tag, row_version, before.row_version
        )));
    }
    if matches!(
        before.status.as_str(),
        "checked_out" | "in_transit" | "temp_transferred"
    ) {
        return Err(AppError::Validation(format!(
            "Cannot retire asset '{}' while status is '{}'; return it to vault first",
            before.asset_tag, before.status
        )));
    }

    let now = Utc::now().to_rfc3339();
    let updated = tx.execute(
        "UPDATE assets
         SET status = 'retired', assigned_user_id = NULL, assigned_user_name = NULL,
             row_version = row_version + 1, updated_at = ?1
         WHERE id = ?2 AND row_version = ?3",
        params![now, id, row_version],
    )?;
    if updated == 0 {
        return Err(AppError::Conflict(
            "Optimistic concurrency check failed while retiring asset".to_string(),
        ));
    }

    let after = get_asset(&tx, &id)?;
    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: Some(&after.site_id),
            action_type: "ASSET_RETIRE",
            entity_type: "asset",
            entity_id: &after.id,
            batch_id: None,
            summary: &format!(
                "Retired asset {} (S/N: {}): {}",
                after.asset_tag,
                after.serial_number,
                reason.trim()
            ),
            before_json: Some(serde_json::to_string(&before)?),
            after_json: Some(serde_json::to_string(&after)?),
            reason_notes: Some(reason.trim()),
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "asset",
        &after.id,
        Some(&after.serial_number),
        "upsert_asset",
        &actor.id,
        &actor_name,
        &serde_json::to_value(&after)?,
    )?;

    record_idempotency(&tx, &client_op_id, &serde_json::to_string(&after)?)?;
    tx.commit()?;
    Ok(after)
}

pub fn checkout_assets(
    conn: &mut Connection,
    actor: &UserDto,
    req: CheckOutRequest,
    workstation_id: &str,
) -> AppResult<Vec<CustodyTransactionDto>> {
    require_permission(actor, Permission::CustodyOperations)?;
    if req.asset_ids.is_empty() {
        return Err(AppError::Validation(
            "At least one asset must be selected for check-out".to_string(),
        ));
    }
    if req.recipient_name.trim().is_empty() {
        return Err(AppError::Validation(
            "Recipient name is required for check-out".to_string(),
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

    let now = Utc::now().to_rfc3339();
    let actor_name = full_name(actor);
    let batch_id = if req.asset_ids.len() > 1 {
        Some(Uuid::now_v7().to_string())
    } else {
        None
    };

    let mut results = Vec::with_capacity(req.asset_ids.len());
    let mut first_asset_id: Option<String> = None;

    for asset_id in &req.asset_ids {
        let before = get_asset(&tx, asset_id)?;
        if before.status != "in_vault" {
            return Err(AppError::Conflict(format!(
                "Asset '{}' cannot be checked out because its current status is '{}'",
                before.asset_tag, before.status
            )));
        }
        if first_asset_id.is_none() {
            first_asset_id = Some(before.id.clone());
        }

        let updated = tx.execute(
            "UPDATE assets
             SET status = 'checked_out', condition = ?1,
                 assigned_user_id = ?2, assigned_user_name = ?3,
                 row_version = row_version + 1, updated_at = ?4
             WHERE id = ?5 AND row_version = ?6",
            params![
                req.condition_out.trim(),
                req.recipient_user_id.as_deref().filter(|s| !s.trim().is_empty()),
                req.recipient_name.trim(),
                now,
                before.id,
                before.row_version,
            ],
        )?;
        if updated == 0 {
            return Err(AppError::Conflict(format!(
                "Concurrent modification detected on asset '{}'",
                before.asset_tag
            )));
        }

        let tx_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO custody_transactions (
                id, asset_id, action, actor_user_id, actor_name,
                recipient_user_id, recipient_name, recipient_badge,
                purpose, expected_return_at, condition, rounds_fired,
                malfunctions_reported, notes, occurred_at
             ) VALUES (?1, ?2, 'checkout', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, NULL, ?11, ?12)",
            params![
                tx_id,
                before.id,
                actor.id,
                actor_name,
                req.recipient_user_id.as_deref().filter(|s| !s.trim().is_empty()),
                req.recipient_name.trim(),
                req.recipient_badge.as_deref().map(str::trim),
                req.purpose.trim(),
                req.expected_return_at.as_deref().filter(|s| !s.trim().is_empty()),
                req.condition_out.trim(),
                req.notes.as_deref().map(str::trim),
                now,
            ],
        )?;

        let after = get_asset(&tx, &before.id)?;
        let sig_hash = compute_signature_hash(&actor.id, "ASSET_CHECKOUT", &before.id, &now, pin_verified);
        append_audit_entry(
            &tx,
            AuditWriteParams {
                actor_user_id: &actor.id,
                actor_name: &actor_name,
                actor_auth_mode: &actor.auth_source,
                signature_hash: Some(&sig_hash),
                site_id: Some(&before.site_id),
                action_type: "ASSET_CHECKOUT",
                entity_type: "asset",
                entity_id: &before.id,
                batch_id: batch_id.as_deref(),
                summary: &format!(
                    "Checked out {} (S/N: {}) to {} (Purpose: {})",
                    before.asset_tag,
                    before.serial_number,
                    req.recipient_name.trim(),
                    req.purpose.trim()
                ),
                before_json: Some(serde_json::to_string(&before)?),
                after_json: Some(serde_json::to_string(&after)?),
                reason_notes: req.notes.as_deref(),
                workstation_id,
            },
        )?;

        let co_dto = CustodyTransactionDto {
            id: tx_id,
            asset_id: before.id.clone(),
            asset_tag: before.asset_tag.clone(),
            serial_number: before.serial_number.clone(),
            action: "checkout".to_string(),
            actor_user_id: actor.id.clone(),
            actor_name: actor_name.clone(),
            recipient_user_id: req.recipient_user_id.clone(),
            recipient_name: req.recipient_name.trim().to_string(),
            recipient_badge: req.recipient_badge.clone(),
            purpose: Some(req.purpose.trim().to_string()),
            expected_return_at: req.expected_return_at.clone(),
            condition: req.condition_out.trim().to_string(),
            rounds_fired: 0,
            malfunctions_reported: None,
            notes: req.notes.clone(),
            occurred_at: now.clone(),
        };
        record_local_sync_op_tx(
            &tx,
            "custody",
            &co_dto.id,
            Some(&before.serial_number),
            "custody_checkout",
            &actor.id,
            &actor_name,
            &serde_json::to_value(&co_dto)?,
        )?;
        results.push(co_dto);
    }

    // Optional atomic ammunition issue during checkout
    if let (Some(lot_id), Some(rounds)) = (
        req.ammo_lot_id.as_deref().filter(|s| !s.trim().is_empty()),
        req.ammo_rounds_issued.filter(|r| *r > 0),
    ) {
        let lot_row: Option<(String, String, String, i64, i64, i64)> = tx
            .query_row(
                "SELECT site_id, caliber_name, lot_number, qty_rounds, low_stock_threshold, row_version
                 FROM ammo_lots WHERE id = ?1",
                params![lot_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()?;
        let (lot_site_id, cal_name, lot_num, qty, low_thresh, lot_ver) =
            lot_row.ok_or_else(|| AppError::NotFound(format!("Ammo lot '{lot_id}' not found")))?;
        if qty < rounds {
            return Err(AppError::Validation(format!(
                "Insufficient ammunition in lot '{}' ({} rounds available, {} requested)",
                lot_num, qty, rounds
            )));
        }
        let new_qty = qty - rounds;
        tx.execute(
            "UPDATE ammo_lots SET qty_rounds = ?1, row_version = row_version + 1, updated_at = ?2
             WHERE id = ?3 AND row_version = ?4",
            params![new_qty, now, lot_id, lot_ver],
        )?;
        let atx_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO ammo_transactions (
                id, ammo_lot_id, action, delta_rounds, actor_user_id, actor_name,
                recipient_name, linked_asset_id, notes, occurred_at
             ) VALUES (?1, ?2, 'issue', ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                atx_id,
                lot_id,
                -rounds,
                actor.id,
                actor_name,
                req.recipient_name.trim(),
                first_asset_id,
                format!("Issued with checkout ({})", req.purpose.trim()),
                now,
            ],
        )?;
        append_audit_entry(
            &tx,
            AuditWriteParams {
                actor_user_id: &actor.id,
                actor_name: &actor_name,
                actor_auth_mode: &actor.auth_source,
                signature_hash: None,
                site_id: Some(&lot_site_id),
                action_type: "AMMO_ISSUE",
                entity_type: "ammo_lot",
                entity_id: lot_id,
                batch_id: batch_id.as_deref(),
                summary: &format!(
                    "Issued {} rounds of {} (Lot {}) to {} during asset checkout",
                    rounds,
                    cal_name,
                    lot_num,
                    req.recipient_name.trim()
                ),
                before_json: Some(json!({"qty_rounds": qty}).to_string()),
                after_json: Some(json!({"qty_rounds": new_qty}).to_string()),
                reason_notes: req.notes.as_deref(),
                workstation_id,
            },
        )?;
        if new_qty <= low_thresh {
            let notif_id = Uuid::now_v7().to_string();
            tx.execute(
                "INSERT INTO notifications (id, user_id, severity, category, title, message, entity_type, entity_id, read, created_at)
                 VALUES (?1, NULL, 'warning', 'ammo_low', ?2, ?3, 'ammo_lot', ?4, 0, ?5)",
                params![
                    notif_id,
                    format!("Low Ammunition Stock: {}", cal_name),
                    format!("Lot {} has {} rounds remaining (threshold: {}).", lot_num, new_qty, low_thresh),
                    lot_id,
                    now,
                ],
            )?;
        }
    }

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&results)?)?;
    tx.commit()?;
    Ok(results)
}

pub fn checkin_assets(
    conn: &mut Connection,
    actor: &UserDto,
    req: CheckInRequest,
    workstation_id: &str,
) -> AppResult<Vec<CustodyTransactionDto>> {
    require_permission(actor, Permission::CustodyOperations)?;
    if req.asset_ids.is_empty() {
        return Err(AppError::Validation(
            "At least one asset must be selected for check-in".to_string(),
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

    let now = Utc::now().to_rfc3339();
    let actor_name = full_name(actor);
    let rounds_fired = req.rounds_fired.unwrap_or(0).max(0);
    let batch_id = if req.asset_ids.len() > 1 {
        Some(Uuid::now_v7().to_string())
    } else {
        None
    };

    let mut results = Vec::with_capacity(req.asset_ids.len());

    for asset_id in &req.asset_ids {
        let before = get_asset(&tx, asset_id)?;
        if before.status != "checked_out" && before.status != "temp_transferred" {
            return Err(AppError::Conflict(format!(
                "Asset '{}' is not checked out (current status: '{}')",
                before.asset_tag, before.status
            )));
        }

        let new_status = if req.send_to_armorer {
            "in_repair"
        } else {
            "in_vault"
        };
        let new_location = req
            .return_location_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(String::from)
            .or_else(|| before.location_id.clone());
        let last_cleaned = if req.cleaned_before_return {
            Some(now.clone())
        } else {
            before.last_cleaned_at.clone()
        };
        let new_round_count = before.round_count + rounds_fired;

        let updated = tx.execute(
            "UPDATE assets
             SET status = ?1, condition = ?2, location_id = ?3,
                 round_count = ?4, assigned_user_id = NULL, assigned_user_name = NULL,
                 last_cleaned_at = ?5, row_version = row_version + 1, updated_at = ?6
             WHERE id = ?7 AND row_version = ?8",
            params![
                new_status,
                req.condition_in.trim(),
                new_location,
                new_round_count,
                last_cleaned,
                now,
                before.id,
                before.row_version,
            ],
        )?;
        if updated == 0 {
            return Err(AppError::Conflict(format!(
                "Concurrent modification detected on asset '{}'",
                before.asset_tag
            )));
        }

        // Propagate rounds fired to all currently installed BOM components
        if rounds_fired > 0 {
            tx.execute(
                "UPDATE asset_components
                 SET round_count = round_count + ?1
                 WHERE asset_id = ?2 AND status = 'installed'",
                params![rounds_fired, before.id],
            )?;
        }

        let returning_person = before
            .assigned_user_name
            .clone()
            .unwrap_or_else(|| "Custodian".to_string());
        let tx_id = Uuid::now_v7().to_string();
        let malfunctions = req
            .malfunctions_reported
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);

        tx.execute(
            "INSERT INTO custody_transactions (
                id, asset_id, action, actor_user_id, actor_name,
                recipient_user_id, recipient_name, recipient_badge,
                purpose, expected_return_at, condition, rounds_fired,
                malfunctions_reported, notes, occurred_at
             ) VALUES (?1, ?2, 'checkin', ?3, ?4, ?5, ?6, NULL, NULL, NULL, ?7, ?8, ?9, ?10, ?11)",
            params![
                tx_id,
                before.id,
                actor.id,
                actor_name,
                before.assigned_user_id,
                returning_person,
                req.condition_in.trim(),
                rounds_fired,
                malfunctions,
                req.notes.as_deref().map(str::trim),
                now,
            ],
        )?;

        // Auto-open armorer work order if routed to armorer bench
        if req.send_to_armorer {
            let wo_id = Uuid::now_v7().to_string();
            let wo_num = format!("WO-{}", &wo_id[wo_id.len().saturating_sub(8)..].to_uppercase());
            let priority = if malfunctions.is_some() { "high" } else { "normal" };
            let summary = match &malfunctions {
                Some(m) => format!("Check-in malfunction inspection: {m}"),
                None => "Post check-in armorer bench inspection".to_string(),
            };
            tx.execute(
                "INSERT INTO repair_work_orders (
                    id, work_order_number, asset_id, batch_id, work_type, status, priority,
                    summary, armorer_user_id, armorer_name, gauge_readings_json,
                    function_check_passed, labor_minutes, parts_cost, detailed_notes, created_at, completed_at
                 ) VALUES (?1, ?2, ?3, ?4, 'inspection', 'open', ?5, ?6, ?7, ?8, NULL, NULL, NULL, NULL, ?9, ?10, NULL)",
                params![
                    wo_id,
                    wo_num,
                    before.id,
                    batch_id,
                    priority,
                    summary,
                    actor.id,
                    actor_name,
                    req.notes.as_deref().unwrap_or(""),
                    now,
                ],
            )?;
        }

        // Trigger checkout_return and round_count maintenance schedules atomically
        let _ = evaluate_asset_event_triggers_tx(&tx, &before.id, true)?;

        let after = get_asset(&tx, &before.id)?;
        let sig_hash = compute_signature_hash(&actor.id, "ASSET_CHECKIN", &before.id, &now, pin_verified);
        append_audit_entry(
            &tx,
            AuditWriteParams {
                actor_user_id: &actor.id,
                actor_name: &actor_name,
                actor_auth_mode: &actor.auth_source,
                signature_hash: Some(&sig_hash),
                site_id: Some(&before.site_id),
                action_type: "ASSET_CHECKIN",
                entity_type: "asset",
                entity_id: &before.id,
                batch_id: batch_id.as_deref(),
                summary: &format!(
                    "Checked in {} (S/N: {}, +{} rds, status -> {})",
                    before.asset_tag, before.serial_number, rounds_fired, new_status
                ),
                before_json: Some(serde_json::to_string(&before)?),
                after_json: Some(serde_json::to_string(&after)?),
                reason_notes: req.notes.as_deref(),
                workstation_id,
            },
        )?;

        let ci_dto = CustodyTransactionDto {
            id: tx_id,
            asset_id: before.id.clone(),
            asset_tag: before.asset_tag.clone(),
            serial_number: before.serial_number.clone(),
            action: "checkin".to_string(),
            actor_user_id: actor.id.clone(),
            actor_name: actor_name.clone(),
            recipient_user_id: before.assigned_user_id,
            recipient_name: returning_person,
            recipient_badge: None,
            purpose: None,
            expected_return_at: None,
            condition: req.condition_in.trim().to_string(),
            rounds_fired,
            malfunctions_reported: malfunctions,
            notes: req.notes.clone(),
            occurred_at: now.clone(),
        };
        record_local_sync_op_tx(
            &tx,
            "custody",
            &ci_dto.id,
            Some(&before.serial_number),
            "custody_checkin",
            &actor.id,
            &actor_name,
            &serde_json::to_value(&ci_dto)?,
        )?;
        results.push(ci_dto);
    }

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&results)?)?;
    tx.commit()?;
    Ok(results)
}

pub fn list_custody_history(
    conn: &Connection,
    asset_id: Option<String>,
    limit: Option<i64>,
) -> AppResult<Vec<CustodyTransactionDto>> {
    let mut sql = String::from(
        "SELECT c.id, c.asset_id, a.asset_tag, a.serial_number, c.action,
                c.actor_user_id, c.actor_name, c.recipient_user_id, c.recipient_name,
                c.recipient_badge, c.purpose, c.expected_return_at, c.condition,
                c.rounds_fired, c.malfunctions_reported, c.notes, c.occurred_at
         FROM custody_transactions c
         JOIN assets a ON a.id = c.asset_id
         WHERE 1=1",
    );
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(aid) = asset_id.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(aid));
        sql.push_str(&format!(" AND c.asset_id = ?{}", values.len()));
    }
    let lim = limit.unwrap_or(100).clamp(1, 2000);
    values.push(rusqlite::types::Value::Integer(lim));
    sql.push_str(&format!(" ORDER BY c.occurred_at DESC LIMIT ?{}", values.len()));

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(values.iter()), |r| {
        Ok(CustodyTransactionDto {
            id: r.get(0)?,
            asset_id: r.get(1)?,
            asset_tag: r.get(2)?,
            serial_number: r.get(3)?,
            action: r.get(4)?,
            actor_user_id: r.get(5)?,
            actor_name: r.get(6)?,
            recipient_user_id: r.get(7)?,
            recipient_name: r.get(8)?,
            recipient_badge: r.get(9)?,
            purpose: r.get(10)?,
            expected_return_at: r.get(11)?,
            condition: r.get(12)?,
            rounds_fired: r.get(13)?,
            malfunctions_reported: r.get(14)?,
            notes: r.get(15)?,
            occurred_at: r.get(16)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Logs a verified physical inventory spot-check on an asset (idempotent via client_op_id).
pub fn spot_check_asset(
    conn: &mut Connection,
    actor: &UserDto,
    client_op_id: &str,
    asset_id: &str,
    location_id: Option<&str>,
    condition: Option<&str>,
    notes: Option<&str>,
    workstation_id: &str,
) -> AppResult<AssetDto> {
    require_permission(actor, Permission::ReadInventory)?;

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let before = get_asset(&tx, asset_id)?;
    let now = Utc::now().to_rfc3339();
    let new_loc = location_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or_else(|| before.location_id.clone());
    let new_cond = condition
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&before.condition)
        .to_string();

    tx.execute(
        "UPDATE assets
         SET location_id = ?1, condition = ?2, last_inspected_at = ?3,
             row_version = row_version + 1, updated_at = ?3
         WHERE id = ?4",
        params![new_loc, new_cond, now, before.id],
    )?;

    let after = get_asset(&tx, &before.id)?;
    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: Some(&after.site_id),
            action_type: "ASSET_SPOT_CHECK",
            entity_type: "asset",
            entity_id: &after.id,
            batch_id: None,
            summary: &format!(
                "Verified physical inventory spot-check on {} (S/N: {}, condition: {})",
                after.asset_tag, after.serial_number, after.condition
            ),
            before_json: Some(serde_json::to_string(&before)?),
            after_json: Some(serde_json::to_string(&after)?),
            reason_notes: notes,
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "asset",
        &after.id,
        Some(&after.serial_number),
        "spot_check",
        &actor.id,
        &actor_name,
        &json!({
            "asset_id": after.id,
            "serial_number": after.serial_number,
            "condition": after.condition,
            "location_id": after.location_id,
            "inspected_at": now,
            "notes": notes,
        }),
    )?;

    record_idempotency(&tx, client_op_id, &serde_json::to_string(&after)?)?;
    tx.commit()?;
    Ok(after)
}
