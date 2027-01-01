use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::audit::ledger::{
    append_audit_entry, check_idempotency, record_idempotency, AuditWriteParams,
};
use crate::auth::local::full_name;
use crate::auth::rbac::{require_permission, Permission};
use crate::db::begin_immediate;
use crate::domain::filter_engine::compile_filter_group;
use crate::error::{AppError, AppResult};
use crate::models::{
    AssetGroupDto, AssetPatternDto, CaliberDto, CreateSiteRequest, FilterRuleGroup,
    ManufacturerDto, SiteDto, SiteLocationDto, UpdateSiteRequest, UserDto,
};
use crate::sync::engine::record_local_sync_op_tx;

fn map_site_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SiteDto> {
    let custom_types_raw: String = r.get(6)?;
    let custom_fields_raw: String = r.get(7)?;
    Ok(SiteDto {
        id: r.get(0)?,
        code: r.get(1)?,
        name: r.get(2)?,
        agency_division: r.get(3)?,
        address: r.get(4)?,
        tag_prefix: r.get(5)?,
        custom_asset_types_json: serde_json::from_str(&custom_types_raw)
            .unwrap_or_else(|_| json!([])),
        custom_fields_schema_json: serde_json::from_str(&custom_fields_raw)
            .unwrap_or_else(|_| json!([])),
        active: r.get::<_, i64>(8)? != 0,
        row_version: r.get(9)?,
        created_at: r.get(10)?,
        asset_count: r.get(11)?,
    })
}

pub fn get_site(conn: &Connection, id: &str) -> AppResult<SiteDto> {
    conn.query_row(
        "SELECT s.id, s.code, s.name, s.agency_division, s.address, s.tag_prefix,
                s.custom_asset_types_json, s.custom_fields_schema_json, s.active,
                s.row_version, s.created_at,
                (SELECT COUNT(*) FROM assets a WHERE a.site_id = s.id AND a.status != 'retired') AS asset_count
         FROM sites s WHERE s.id = ?1",
        params![id],
        map_site_row,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("Site '{id}' not found")))
}

pub fn list_sites(conn: &Connection) -> AppResult<Vec<SiteDto>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.code, s.name, s.agency_division, s.address, s.tag_prefix,
                s.custom_asset_types_json, s.custom_fields_schema_json, s.active,
                s.row_version, s.created_at,
                (SELECT COUNT(*) FROM assets a WHERE a.site_id = s.id AND a.status != 'retired') AS asset_count
         FROM sites s
         ORDER BY s.active DESC, s.name ASC",
    )?;
    let rows = stmt.query_map([], map_site_row)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn create_site(
    conn: &mut Connection,
    actor: &UserDto,
    req: CreateSiteRequest,
    workstation_id: &str,
) -> AppResult<SiteDto> {
    require_permission(actor, Permission::ManageSites)?;
    let code = req.code.trim().to_uppercase();
    let name = req.name.trim().to_string();
    if code.is_empty() || name.is_empty() {
        return Err(AppError::Validation(
            "Site code and name are required".to_string(),
        ));
    }

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let dup: i64 = tx.query_row(
        "SELECT COUNT(*) FROM sites WHERE UPPER(code) = ?1",
        params![code],
        |r| r.get(0),
    )?;
    if dup > 0 {
        return Err(AppError::Conflict(format!(
            "Site code '{}' already exists",
            code
        )));
    }

    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let tag_prefix = req
        .tag_prefix
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase())
        .unwrap_or_else(|| code.to_string());

    let custom_types = serde_json::to_string(
        &req.custom_asset_types_json.unwrap_or_else(|| json!([])),
    )?;
    let custom_fields = serde_json::to_string(
        &req.custom_fields_schema_json.unwrap_or_else(|| json!([])),
    )?;

    tx.execute(
        "INSERT INTO sites (
            id, code, name, agency_division, address, tag_prefix,
            custom_asset_types_json, custom_fields_schema_json, active, row_version, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, 1, ?9, ?9)",
        params![
            id,
            code,
            name,
            req.agency_division.as_deref().map(str::trim),
            req.address.as_deref().map(str::trim),
            tag_prefix,
            custom_types,
            custom_fields,
            now,
        ],
    )?;

    // Create default primary vault location
    let vault_id = Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO site_locations (id, site_id, parent_id, location_type, name, code, capacity)
         VALUES (?1, ?2, NULL, 'vault', 'Main Armory Vault', 'VAULT-01', 500)",
        params![vault_id, id],
    )?;

    let created = get_site(&tx, &id)?;
    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: Some(&created.id),
            action_type: "SITE_CREATE",
            entity_type: "site",
            entity_id: &created.id,
            batch_id: None,
            summary: &format!("Created armory site '{}' ({})", created.name, created.code),
            before_json: None,
            after_json: Some(serde_json::to_string(&created)?),
            reason_notes: None,
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "site",
        &created.id,
        Some(&created.code),
        "upsert_site",
        &actor.id,
        &actor_name,
        &serde_json::to_value(&created)?,
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&created)?)?;
    tx.commit()?;
    Ok(created)
}

pub fn update_site(
    conn: &mut Connection,
    actor: &UserDto,
    req: UpdateSiteRequest,
    workstation_id: &str,
) -> AppResult<SiteDto> {
    require_permission(actor, Permission::ManageSites)?;

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let before = get_site(&tx, &req.id)?;
    if before.row_version != req.row_version {
        return Err(AppError::Conflict(format!(
            "Site '{}' was modified by another user (expected version {}, current {})",
            before.name, req.row_version, before.row_version
        )));
    }

    let name = req
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&before.name)
        .to_string();
    let agency_division = req
        .agency_division
        .clone()
        .or_else(|| before.agency_division.clone());
    let address = req.address.clone().or_else(|| before.address.clone());
    let tag_prefix = req
        .tag_prefix
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase())
        .unwrap_or_else(|| before.tag_prefix.clone());
    let custom_types = serde_json::to_string(
        &req.custom_asset_types_json
            .unwrap_or_else(|| before.custom_asset_types_json.clone()),
    )?;
    let custom_fields = serde_json::to_string(
        &req.custom_fields_schema_json
            .unwrap_or_else(|| before.custom_fields_schema_json.clone()),
    )?;
    let active = req.active.unwrap_or(before.active);
    let now = Utc::now().to_rfc3339();

    let updated_rows = tx.execute(
        "UPDATE sites
         SET name = ?1, agency_division = ?2, address = ?3, tag_prefix = ?4,
             custom_asset_types_json = ?5, custom_fields_schema_json = ?6,
             active = ?7, row_version = row_version + 1, updated_at = ?8
         WHERE id = ?9 AND row_version = ?10",
        params![
            name,
            agency_division,
            address,
            tag_prefix,
            custom_types,
            custom_fields,
            if active { 1i64 } else { 0i64 },
            now,
            req.id,
            req.row_version,
        ],
    )?;
    if updated_rows == 0 {
        return Err(AppError::Conflict(
            "Optimistic concurrency check failed while updating site".to_string(),
        ));
    }

    let after = get_site(&tx, &req.id)?;
    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: Some(&after.id),
            action_type: "SITE_UPDATE",
            entity_type: "site",
            entity_id: &after.id,
            batch_id: None,
            summary: &format!("Updated site '{}' ({})", after.name, after.code),
            before_json: Some(serde_json::to_string(&before)?),
            after_json: Some(serde_json::to_string(&after)?),
            reason_notes: None,
            workstation_id,
        },
    )?;

    record_local_sync_op_tx(
        &tx,
        "site",
        &after.id,
        Some(&after.code),
        "upsert_site",
        &actor.id,
        &actor_name,
        &serde_json::to_value(&after)?,
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&after)?)?;
    tx.commit()?;
    Ok(after)
}

pub fn list_site_locations(conn: &Connection, site_id: &str) -> AppResult<Vec<SiteLocationDto>> {
    let mut stmt = conn.prepare(
        "SELECT id, site_id, parent_id, location_type, name, code, capacity
         FROM site_locations
         WHERE site_id = ?1
         ORDER BY CASE location_type
             WHEN 'vault' THEN 1
             WHEN 'cage' THEN 2
             WHEN 'safe' THEN 3
             WHEN 'rack' THEN 4
             WHEN 'bin' THEN 5
             ELSE 6
         END, name ASC",
    )?;
    let rows = stmt.query_map(params![site_id], |r| {
        Ok(SiteLocationDto {
            id: r.get(0)?,
            site_id: r.get(1)?,
            parent_id: r.get(2)?,
            location_type: r.get(3)?,
            name: r.get(4)?,
            code: r.get(5)?,
            capacity: r.get(6)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn create_site_location(
    conn: &mut Connection,
    actor: &UserDto,
    site_id: String,
    parent_id: Option<String>,
    location_type: String,
    name: String,
    code: String,
    capacity: Option<i64>,
    workstation_id: &str,
) -> AppResult<SiteLocationDto> {
    require_permission(actor, Permission::ManageSites)?;
    let loc_type = location_type.trim().to_lowercase();
    if !matches!(
        loc_type.as_str(),
        "vault" | "safe" | "cage" | "rack" | "bin"
    ) {
        return Err(AppError::Validation(format!(
            "Invalid location_type '{loc_type}'; expected vault|safe|cage|rack|bin"
        )));
    }
    if name.trim().is_empty() || code.trim().is_empty() {
        return Err(AppError::Validation(
            "Location name and code are required".to_string(),
        ));
    }

    let tx = begin_immediate(conn)?;
    let _ = get_site(&tx, &site_id)?;

    let id = Uuid::now_v7().to_string();
    let clean_code = code.trim().to_uppercase();
    let clean_name = name.trim().to_string();
    let parent_clean = parent_id.filter(|s| !s.trim().is_empty());

    tx.execute(
        "INSERT INTO site_locations (id, site_id, parent_id, location_type, name, code, capacity)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            site_id,
            parent_clean,
            loc_type,
            clean_name,
            clean_code,
            capacity,
        ],
    )?;

    let dto = SiteLocationDto {
        id: id.clone(),
        site_id: site_id.clone(),
        parent_id: parent_clean,
        location_type: loc_type,
        name: clean_name.clone(),
        code: clean_code.clone(),
        capacity,
    };

    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: Some(&site_id),
            action_type: "SITE_LOCATION_CREATE",
            entity_type: "site_location",
            entity_id: &id,
            batch_id: None,
            summary: &format!("Added storage location '{}' ({})", clean_name, clean_code),
            before_json: None,
            after_json: Some(serde_json::to_string(&dto)?),
            reason_notes: None,
            workstation_id,
        },
    )?;
    tx.commit()?;
    Ok(dto)
}

fn count_smart_group_members(
    conn: &Connection,
    site_id: Option<&str>,
    filter_json: Option<&Value>,
) -> AppResult<i64> {
    let Some(val) = filter_json else {
        return Ok(0);
    };
    let Ok(ast) = serde_json::from_value::<FilterRuleGroup>(val.clone()) else {
        return Ok(0);
    };
    let mut sql_params = Vec::new();
    let where_clause = compile_filter_group(&ast, "a", &mut sql_params)?;
    let mut sql = format!(
        "SELECT COUNT(*) FROM assets a JOIN sites s ON s.id = a.site_id WHERE a.status != 'retired' AND ({where_clause})"
    );
    if let Some(sid) = site_id.filter(|s| !s.is_empty()) {
        sql_params.push(rusqlite::types::Value::Text(sid.to_string()));
        sql.push_str(&format!(" AND a.site_id = ?{}", sql_params.len()));
    }
    let count: i64 =
        conn.query_row(&sql, rusqlite::params_from_iter(sql_params.iter()), |r| {
            r.get(0)
        })?;
    Ok(count)
}

pub fn list_asset_groups(
    conn: &Connection,
    site_id: Option<String>,
) -> AppResult<Vec<AssetGroupDto>> {
    let mut sql = String::from(
        "SELECT id, site_id, name, description, group_type, filter_rule_json, created_at
         FROM asset_groups WHERE 1=1",
    );
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(sid) = site_id.filter(|s| !s.trim().is_empty()) {
        values.push(rusqlite::types::Value::Text(sid));
        sql.push_str(&format!(" AND (site_id = ?{} OR site_id IS NULL)", values.len()));
    }
    sql.push_str(" ORDER BY name ASC");

    let mut stmt = conn.prepare(&sql)?;
    let raw_rows: Vec<(
        String,
        Option<String>,
        String,
        Option<String>,
        String,
        Option<String>,
        String,
    )> = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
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

    let mut out = Vec::with_capacity(raw_rows.len());
    for (id, sid, name, description, group_type, filter_raw, created_at) in raw_rows {
        let filter_val = filter_raw
            .as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok());
        let member_count = if group_type == "smart" {
            count_smart_group_members(conn, sid.as_deref(), filter_val.as_ref()).unwrap_or(0)
        } else {
            conn.query_row(
                "SELECT COUNT(*) FROM asset_group_members WHERE group_id = ?1",
                params![id],
                |r| r.get(0),
            )?
        };
        out.push(AssetGroupDto {
            id,
            site_id: sid,
            name,
            description,
            group_type,
            filter_rule_json: filter_val,
            member_count,
            created_at,
        });
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
pub fn create_asset_group(
    conn: &mut Connection,
    actor: &UserDto,
    name: String,
    description: Option<String>,
    site_id: Option<String>,
    group_type: String,
    filter_rule_json: Option<Value>,
    asset_ids: Vec<String>,
    workstation_id: &str,
) -> AppResult<AssetGroupDto> {
    require_permission(actor, Permission::ManageAssets)?;
    let clean_name = name.trim().to_string();
    if clean_name.is_empty() {
        return Err(AppError::Validation("Group name is required".to_string()));
    }
    let gtype = group_type.trim().to_lowercase();
    if gtype != "static" && gtype != "smart" {
        return Err(AppError::Validation(
            "group_type must be 'static' or 'smart'".to_string(),
        ));
    }
    if gtype == "smart" {
        let Some(ref v) = filter_rule_json else {
            return Err(AppError::Validation(
                "Smart asset groups require a filter_rule_json definition".to_string(),
            ));
        };
        let ast: FilterRuleGroup = serde_json::from_value(v.clone()).map_err(|e| {
            AppError::Validation(format!("Invalid filter_rule_json structure: {e}"))
        })?;
        let mut p = Vec::new();
        compile_filter_group(&ast, "a", &mut p)?;
    }

    let tx = begin_immediate(conn)?;
    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let filter_str = filter_rule_json
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    let sid_clean = site_id.filter(|s| !s.trim().is_empty());

    tx.execute(
        "INSERT INTO asset_groups (id, site_id, name, description, group_type, filter_rule_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            sid_clean,
            clean_name,
            description.as_deref().map(str::trim),
            gtype,
            filter_str,
            now,
        ],
    )?;

    if gtype == "static" {
        for aid in &asset_ids {
            tx.execute(
                "INSERT OR IGNORE INTO asset_group_members (group_id, asset_id, added_at)
                 VALUES (?1, ?2, ?3)",
                params![id, aid, now],
            )?;
        }
    }

    let member_count = if gtype == "smart" {
        count_smart_group_members(&tx, sid_clean.as_deref(), filter_rule_json.as_ref())?
    } else {
        tx.query_row(
            "SELECT COUNT(*) FROM asset_group_members WHERE group_id = ?1",
            params![id],
            |r| r.get(0),
        )?
    };

    let dto = AssetGroupDto {
        id: id.clone(),
        site_id: sid_clean.clone(),
        name: clean_name.clone(),
        description,
        group_type: gtype,
        filter_rule_json,
        member_count,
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
            site_id: sid_clean.as_deref(),
            action_type: "ASSET_GROUP_CREATE",
            entity_type: "asset_group",
            entity_id: &id,
            batch_id: None,
            summary: &format!(
                "Created {} asset group '{}' ({} matching members)",
                dto.group_type, clean_name, member_count
            ),
            before_json: None,
            after_json: Some(serde_json::to_string(&dto)?),
            reason_notes: None,
            workstation_id,
        },
    )?;

    tx.commit()?;
    Ok(dto)
}

pub fn list_calibers(conn: &Connection) -> AppResult<Vec<CaliberDto>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, category, aliases_json, metric_designation
         FROM catalog_calibers
         ORDER BY category ASC, name ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        let aliases_raw: String = r.get(3)?;
        Ok(CaliberDto {
            id: r.get(0)?,
            name: r.get(1)?,
            category: r.get(2)?,
            aliases_json: serde_json::from_str(&aliases_raw).unwrap_or_default(),
            metric_designation: r.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn list_manufacturers(conn: &Connection) -> AppResult<Vec<ManufacturerDto>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, category, country
         FROM catalog_manufacturers
         ORDER BY name ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(ManufacturerDto {
            id: r.get(0)?,
            name: r.get(1)?,
            category: r.get(2)?,
            country: r.get(3)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn add_custom_caliber(
    conn: &mut Connection,
    actor: &UserDto,
    name: String,
    category: String,
    aliases: Vec<String>,
    workstation_id: &str,
) -> AppResult<CaliberDto> {
    require_permission(actor, Permission::ManageAssets)?;
    let clean_name = name.trim().to_string();
    let clean_cat = category.trim().to_lowercase();
    if clean_name.is_empty() || clean_cat.is_empty() {
        return Err(AppError::Validation(
            "Caliber name and category are required".to_string(),
        ));
    }

    let tx = begin_immediate(conn)?;
    let dup: i64 = tx.query_row(
        "SELECT COUNT(*) FROM catalog_calibers WHERE LOWER(name) = LOWER(?1)",
        params![clean_name],
        |r| r.get(0),
    )?;
    if dup > 0 {
        return Err(AppError::Conflict(format!(
            "Caliber '{}' already exists in catalog",
            clean_name
        )));
    }

    let id = Uuid::now_v7().to_string();
    let aliases_json = serde_json::to_string(&aliases)?;
    tx.execute(
        "INSERT INTO catalog_calibers (id, name, category, aliases_json, metric_designation)
         VALUES (?1, ?2, ?3, ?4, NULL)",
        params![id, clean_name, clean_cat, aliases_json],
    )?;

    let dto = CaliberDto {
        id: id.clone(),
        name: clean_name.clone(),
        category: clean_cat,
        aliases_json: aliases,
        metric_designation: None,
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
            action_type: "CATALOG_CALIBER_ADD",
            entity_type: "catalog_caliber",
            entity_id: &id,
            batch_id: None,
            summary: &format!("Added custom caliber '{}'", clean_name),
            before_json: None,
            after_json: Some(serde_json::to_string(&dto)?),
            reason_notes: None,
            workstation_id,
        },
    )?;
    tx.commit()?;
    Ok(dto)
}

pub fn add_custom_manufacturer(
    conn: &mut Connection,
    actor: &UserDto,
    name: String,
    category: String,
    country: Option<String>,
    workstation_id: &str,
) -> AppResult<ManufacturerDto> {
    require_permission(actor, Permission::ManageAssets)?;
    let clean_name = name.trim().to_string();
    let clean_cat = category.trim().to_lowercase();
    if clean_name.is_empty() || clean_cat.is_empty() {
        return Err(AppError::Validation(
            "Manufacturer name and category are required".to_string(),
        ));
    }

    let tx = begin_immediate(conn)?;
    let dup: i64 = tx.query_row(
        "SELECT COUNT(*) FROM catalog_manufacturers WHERE LOWER(name) = LOWER(?1)",
        params![clean_name],
        |r| r.get(0),
    )?;
    if dup > 0 {
        return Err(AppError::Conflict(format!(
            "Manufacturer '{}' already exists in catalog",
            clean_name
        )));
    }

    let id = Uuid::now_v7().to_string();
    let clean_country = country
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    tx.execute(
        "INSERT INTO catalog_manufacturers (id, name, category, country)
         VALUES (?1, ?2, ?3, ?4)",
        params![id, clean_name, clean_cat, clean_country],
    )?;

    let dto = ManufacturerDto {
        id: id.clone(),
        name: clean_name.clone(),
        category: clean_cat,
        country: clean_country,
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
            action_type: "CATALOG_MANUFACTURER_ADD",
            entity_type: "catalog_manufacturer",
            entity_id: &id,
            batch_id: None,
            summary: &format!("Added custom manufacturer '{}'", clean_name),
            before_json: None,
            after_json: Some(serde_json::to_string(&dto)?),
            reason_notes: None,
            workstation_id,
        },
    )?;
    tx.commit()?;
    Ok(dto)
}

pub fn list_asset_patterns(
    conn: &Connection,
    category: Option<&str>,
    search: Option<&str>,
) -> AppResult<Vec<AssetPatternDto>> {
    let mut sql = String::from(
        "SELECT id, code, name, category, subcategory, manufacturer_name, model,
                caliber_name, action_type, barrel_length_in, overall_length_in,
                weight_oz, finish, blueprint_id, nfa_regulated, notes, tags_json
         FROM catalog_asset_patterns
         WHERE 1=1",
    );
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(cat) = category.map(str::trim).filter(|s| !s.is_empty()) {
        values.push(rusqlite::types::Value::Text(cat.to_string()));
        sql.push_str(&format!(" AND LOWER(category) = LOWER(?{})", values.len()));
    }
    if let Some(q) = search.map(str::trim).filter(|s| !s.is_empty()) {
        values.push(rusqlite::types::Value::Text(format!("%{q}%")));
        let idx = values.len();
        sql.push_str(&format!(
            " AND (LOWER(name) LIKE LOWER(?{idx})
              OR LOWER(code) LIKE LOWER(?{idx})
              OR LOWER(manufacturer_name) LIKE LOWER(?{idx})
              OR LOWER(model) LIKE LOWER(?{idx})
              OR LOWER(COALESCE(caliber_name, '')) LIKE LOWER(?{idx})
              OR LOWER(tags_json) LIKE LOWER(?{idx}))"
        ));
    }
    sql.push_str(" ORDER BY category ASC, manufacturer_name ASC, name ASC");

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            let tags_raw: String = r.get(16)?;
            Ok(AssetPatternDto {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                category: r.get(3)?,
                subcategory: r.get(4)?,
                manufacturer_name: r.get(5)?,
                model: r.get(6)?,
                caliber_name: r.get(7)?,
                action_type: r.get(8)?,
                barrel_length_in: r.get(9)?,
                overall_length_in: r.get(10)?,
                weight_oz: r.get(11)?,
                finish: r.get(12)?,
                blueprint_id: r.get(13)?,
                nfa_regulated: r.get::<_, i64>(14)? != 0,
                notes: r.get(15)?,
                tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}
