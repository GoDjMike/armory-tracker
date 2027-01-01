use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Algorithm, Argon2, Params, Version,
};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use crate::audit::ledger::{
    append_audit_entry, check_idempotency, record_idempotency, AuditWriteParams,
};
use crate::auth::rbac::{is_valid_role, require_permission, Permission};
use crate::db::{begin_immediate, get_config, set_config};
use crate::error::{AppError, AppResult};
use crate::models::{CreateUserRequest, OnboardingSetupRequest, UpdateUserRequest, UserDto};

fn argon2_instance() -> Argon2<'static> {
    // Argon2id v19 with secure, workstation-friendly parameters (19 MiB, 2 iterations, 1 lane)
    let params = Params::new(19 * 1024, 2, 1, None).unwrap_or_default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

pub fn hash_secret(secret: &str) -> AppResult<String> {
    if secret.is_empty() {
        return Err(AppError::Validation("Secret cannot be empty".to_string()));
    }
    let salt = SaltString::generate(&mut OsRng);
    let hash = argon2_instance()
        .hash_password(secret.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(format!("Password hashing failed: {e}")))?
        .to_string();
    Ok(hash)
}

pub fn verify_secret(secret: &str, encoded_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(encoded_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(secret.as_bytes(), &parsed)
        .is_ok()
}

pub fn verify_user_pin(conn: &Connection, user_id: &str, pin: &str) -> AppResult<bool> {
    let pin_hash: Option<String> = conn
        .query_row(
            "SELECT pin_hash FROM users WHERE id = ?1 AND active = 1",
            params![user_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    match pin_hash {
        Some(h) => Ok(verify_secret(pin, &h)),
        None => Ok(false),
    }
}

pub fn full_name(user: &UserDto) -> String {
    format!("{} {}", user.first_name.trim(), user.last_name.trim())
        .trim()
        .to_string()
}

fn map_user_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<UserDto> {
    let pin_hash: Option<String> = r.get(10)?;
    Ok(UserDto {
        id: r.get(0)?,
        username: r.get(1)?,
        first_name: r.get(2)?,
        last_name: r.get(3)?,
        email: r.get(4)?,
        badge_number: r.get(5)?,
        role: r.get(6)?,
        auth_source: r.get(7)?,
        entra_oid: r.get(8)?,
        default_site_id: r.get(9)?,
        has_pin: pin_hash.is_some(),
        active: r.get::<_, i64>(11)? != 0,
        created_at: r.get(12)?,
    })
}

pub fn get_user_by_id(conn: &Connection, user_id: &str) -> AppResult<UserDto> {
    conn.query_row(
        "SELECT id, username, first_name, last_name, email, badge_number, role, auth_source,
                entra_oid, default_site_id, pin_hash, active, created_at
         FROM users WHERE id = ?1",
        params![user_id],
        map_user_row,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("User '{user_id}' not found")))
}

pub fn list_users(conn: &Connection) -> AppResult<Vec<UserDto>> {
    let mut stmt = conn.prepare(
        "SELECT id, username, first_name, last_name, email, badge_number, role, auth_source,
                entra_oid, default_site_id, pin_hash, active, created_at
         FROM users
         ORDER BY active DESC, last_name ASC, first_name ASC",
    )?;
    let rows = stmt.query_map([], map_user_row)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn complete_onboarding(
    conn: &mut Connection,
    req: OnboardingSetupRequest,
    workstation_id: &str,
) -> AppResult<(UserDto, String)> {
    if req.agency_name.trim().is_empty() {
        return Err(AppError::Validation("Agency name is required".to_string()));
    }
    if req.admin_username.trim().is_empty()
        || req.admin_first_name.trim().is_empty()
        || req.admin_last_name.trim().is_empty()
    {
        return Err(AppError::Validation(
            "Administrator first name, last name, and username are required".to_string(),
        ));
    }
    if req.admin_password.len() < 8 {
        return Err(AppError::Validation(
            "Administrator password must be at least 8 characters".to_string(),
        ));
    }
    if req.first_site_name.trim().is_empty() || req.first_site_code.trim().is_empty() {
        return Err(AppError::Validation(
            "Initial armory site name and code are required".to_string(),
        ));
    }
    if !matches!(req.auth_mode.as_str(), "local" | "entra" | "hybrid") {
        return Err(AppError::Validation(
            "auth_mode must be 'local', 'entra', or 'hybrid'".to_string(),
        ));
    }

    let password_hash = hash_secret(&req.admin_password)?;
    let pin_hash = match req.admin_pin.as_deref().filter(|p| !p.trim().is_empty()) {
        Some(pin) => {
            if pin.trim().len() < 4 {
                return Err(AppError::Validation(
                    "PIN must be at least 4 characters".to_string(),
                ));
            }
            Some(hash_secret(pin.trim())?)
        }
        None => None,
    };

    let (admin_user, site_id) = {
        let tx = begin_immediate(conn)?;

        if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
            let parsed: (UserDto, String) = serde_json::from_str(&cached)?;
            return Ok(parsed);
        }

        if get_config(&tx, "initialized")?.as_deref() == Some("true") {
            return Err(AppError::Conflict(
                "System has already completed initial onboarding".to_string(),
            ));
        }

        let now = Utc::now().to_rfc3339();
        let site_id = Uuid::now_v7().to_string();
        let site_code = req.first_site_code.trim().to_uppercase();
        let tag_prefix = site_code.clone();

        tx.execute(
            "INSERT INTO sites (
                id, code, name, agency_division, address, tag_prefix,
                custom_asset_types_json, custom_fields_schema_json, active, row_version, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, '[]', '[]', 1, 1, ?7, ?7)",
            params![
                site_id,
                site_code,
                req.first_site_name.trim(),
                req.agency_name.trim(),
                req.first_site_address.as_deref().map(str::trim),
                tag_prefix,
                now,
            ],
        )?;

        let vault_id = Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO site_locations (id, site_id, parent_id, location_type, name, code, capacity)
             VALUES (?1, ?2, NULL, 'vault', 'Main Armory Vault', 'VAULT-01', 500)",
            params![vault_id, site_id],
        )?;

        let admin_id = Uuid::now_v7().to_string();
        let username = req.admin_username.trim().to_lowercase();
        let admin_email = req
            .admin_email
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);

        tx.execute(
            "INSERT INTO users (
                id, username, first_name, last_name, email, badge_number, role, auth_source,
                entra_oid, password_hash, pin_hash, default_site_id, active, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, NULL, 'system_admin', 'local', NULL, ?6, ?7, ?8, 1, ?9, ?9)",
            params![
                admin_id,
                username,
                req.admin_first_name.trim(),
                req.admin_last_name.trim(),
                admin_email,
                password_hash,
                pin_hash,
                site_id,
                now,
            ],
        )?;

        set_config(&tx, "initialized", "true")?;
        set_config(&tx, "agency_name", req.agency_name.trim())?;
        set_config(&tx, "auth_mode", &req.auth_mode)?;
        set_config(&tx, "lan_hub_mode", "standalone")?;
        set_config(&tx, "lan_hub_port", "8443")?;

        if let Some(entra_cfg) = &req.entra_config {
            let entra_json = serde_json::to_string(entra_cfg)?;
            set_config(&tx, "entra_config", &entra_json)?;
        }

        let admin_dto = get_user_by_id(&tx, &admin_id)?;
        let actor_name = full_name(&admin_dto);

        append_audit_entry(
            &tx,
            AuditWriteParams {
                actor_user_id: &admin_id,
                actor_name: &actor_name,
                actor_auth_mode: "local",
                signature_hash: None,
                site_id: Some(&site_id),
                action_type: "SYSTEM_ONBOARDING",
                entity_type: "system",
                entity_id: &site_id,
                batch_id: None,
                summary: &format!(
                    "Initialized {} with initial site {} ({}) and admin {}",
                    req.agency_name.trim(),
                    req.first_site_name.trim(),
                    site_code,
                    username
                ),
                before_json: None,
                after_json: Some(serde_json::to_string(&serde_json::json!({
                    "agency_name": req.agency_name.trim(),
                    "auth_mode": req.auth_mode,
                    "site_id": site_id,
                    "admin_user_id": admin_id,
                }))?),
                reason_notes: Some("Initial workstation onboarding"),
                workstation_id,
            },
        )?;

        let result_tuple = (admin_dto.clone(), site_id.clone());
        record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&result_tuple)?)?;
        tx.commit()?;
        result_tuple
    };

    if req.load_sample_data {
        let admin_name = full_name(&admin_user);
        crate::db::seed::seed_sample_data(
            conn,
            &admin_user.id,
            &admin_name,
            &site_id,
            workstation_id,
        )?;
    }

    Ok((admin_user, site_id))
}

pub fn login_local(
    conn: &mut Connection,
    username: &str,
    password: &str,
    workstation_id: &str,
) -> AppResult<UserDto> {
    let uname = username.trim().to_lowercase();
    let row: Option<(String, Option<String>, i64)> = conn
        .query_row(
            "SELECT id, password_hash, active FROM users WHERE LOWER(username) = ?1",
            params![uname],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;

    let (user_id, password_hash, active) = row.ok_or(AppError::Unauthorized)?;
    if active == 0 {
        return Err(AppError::Forbidden("User account is inactive".to_string()));
    }
    let Some(hash) = password_hash else {
        return Err(AppError::Unauthorized);
    };
    if !verify_secret(password, &hash) {
        return Err(AppError::Unauthorized);
    }

    let user = get_user_by_id(conn, &user_id)?;
    let actor_name = full_name(&user);

    let tx = begin_immediate(conn)?;
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &user.id,
            actor_name: &actor_name,
            actor_auth_mode: "local",
            signature_hash: None,
            site_id: user.default_site_id.as_deref(),
            action_type: "USER_LOGIN_LOCAL",
            entity_type: "user",
            entity_id: &user.id,
            batch_id: None,
            summary: &format!("User '{}' authenticated via local password", user.username),
            before_json: None,
            after_json: None,
            reason_notes: None,
            workstation_id,
        },
    )?;
    tx.commit()?;

    Ok(user)
}

pub fn login_pin(
    conn: &mut Connection,
    username: &str,
    pin: &str,
    workstation_id: &str,
) -> AppResult<UserDto> {
    let uname = username.trim().to_lowercase();
    let row: Option<(String, Option<String>, i64)> = conn
        .query_row(
            "SELECT id, pin_hash, active FROM users WHERE LOWER(username) = ?1",
            params![uname],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;

    let (user_id, pin_hash, active) = row.ok_or(AppError::Unauthorized)?;
    if active == 0 {
        return Err(AppError::Forbidden("User account is inactive".to_string()));
    }
    let Some(hash) = pin_hash else {
        return Err(AppError::Unauthorized);
    };
    if !verify_secret(pin, &hash) {
        return Err(AppError::Unauthorized);
    }

    let user = get_user_by_id(conn, &user_id)?;
    let actor_name = full_name(&user);

    let tx = begin_immediate(conn)?;
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &user.id,
            actor_name: &actor_name,
            actor_auth_mode: "pin",
            signature_hash: None,
            site_id: user.default_site_id.as_deref(),
            action_type: "USER_LOGIN_PIN",
            entity_type: "user",
            entity_id: &user.id,
            batch_id: None,
            summary: &format!("User '{}' authenticated via quick PIN", user.username),
            before_json: None,
            after_json: None,
            reason_notes: None,
            workstation_id,
        },
    )?;
    tx.commit()?;

    Ok(user)
}

pub fn create_user(
    conn: &mut Connection,
    actor: &UserDto,
    req: CreateUserRequest,
    workstation_id: &str,
) -> AppResult<UserDto> {
    require_permission(actor, Permission::ManageUsers)?;

    let username = req.username.trim().to_lowercase();
    if username.is_empty() || req.first_name.trim().is_empty() || req.last_name.trim().is_empty() {
        return Err(AppError::Validation(
            "Username, first name, and last name are required".to_string(),
        ));
    }
    if !is_valid_role(&req.role) {
        return Err(AppError::Validation(format!("Invalid role '{}'", req.role)));
    }
    // Only system_admin can create another system_admin
    if req.role == "system_admin" && actor.role != "system_admin" {
        return Err(AppError::Forbidden(
            "Only system_admin may assign the system_admin role".to_string(),
        ));
    }

    let auth_source = req
        .auth_source
        .as_deref()
        .unwrap_or("local")
        .trim()
        .to_lowercase();
    if auth_source != "local" && auth_source != "entra" {
        return Err(AppError::Validation(
            "auth_source must be 'local' or 'entra'".to_string(),
        ));
    }

    let password_hash = match req.password.as_deref().filter(|s| !s.is_empty()) {
        Some(pwd) => {
            if pwd.len() < 8 {
                return Err(AppError::Validation(
                    "Password must be at least 8 characters".to_string(),
                ));
            }
            Some(hash_secret(pwd)?)
        }
        None => None,
    };

    let pin_hash = match req.pin.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(pin) => {
            if pin.trim().len() < 4 {
                return Err(AppError::Validation(
                    "PIN must be at least 4 characters".to_string(),
                ));
            }
            Some(hash_secret(pin.trim())?)
        }
        None => None,
    };

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let dup: i64 = tx.query_row(
        "SELECT COUNT(*) FROM users WHERE LOWER(username) = ?1",
        params![username],
        |r| r.get(0),
    )?;
    if dup > 0 {
        return Err(AppError::Conflict(format!(
            "Username '{}' already exists",
            username
        )));
    }

    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let email = req
        .email
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let badge = req
        .badge_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    tx.execute(
        "INSERT INTO users (
            id, username, first_name, last_name, email, badge_number, role, auth_source,
            entra_oid, password_hash, pin_hash, default_site_id, active, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1, ?13, ?13)",
        params![
            id,
            username,
            req.first_name.trim(),
            req.last_name.trim(),
            email,
            badge,
            req.role,
            auth_source,
            req.entra_oid,
            password_hash,
            pin_hash,
            req.default_site_id,
            now,
        ],
    )?;

    let created = get_user_by_id(&tx, &id)?;
    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: req.default_site_id.as_deref(),
            action_type: "USER_CREATE",
            entity_type: "user",
            entity_id: &created.id,
            batch_id: None,
            summary: &format!(
                "Created user '{}' ({} {}) with role '{}'",
                created.username, created.first_name, created.last_name, created.role
            ),
            before_json: None,
            after_json: Some(serde_json::to_string(&created)?),
            reason_notes: None,
            workstation_id,
        },
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&created)?)?;
    tx.commit()?;
    Ok(created)
}

pub fn update_user(
    conn: &mut Connection,
    actor: &UserDto,
    req: UpdateUserRequest,
    workstation_id: &str,
) -> AppResult<UserDto> {
    require_permission(actor, Permission::ManageUsers)?;

    if let Some(role) = &req.role {
        if !is_valid_role(role) {
            return Err(AppError::Validation(format!("Invalid role '{role}'")));
        }
        if role == "system_admin" && actor.role != "system_admin" {
            return Err(AppError::Forbidden(
                "Only system_admin may assign the system_admin role".to_string(),
            ));
        }
    }

    let new_pwd_hash = match req.new_password.as_deref().filter(|s| !s.is_empty()) {
        Some(pwd) => {
            if pwd.len() < 8 {
                return Err(AppError::Validation(
                    "Password must be at least 8 characters".to_string(),
                ));
            }
            Some(hash_secret(pwd)?)
        }
        None => None,
    };

    let new_pin_hash = match req.new_pin.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(pin) => {
            if pin.trim().len() < 4 {
                return Err(AppError::Validation(
                    "PIN must be at least 4 characters".to_string(),
                ));
            }
            Some(hash_secret(pin.trim())?)
        }
        None => None,
    };

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let before = get_user_by_id(&tx, &req.user_id)?;
    let now = Utc::now().to_rfc3339();

    let first_name = req
        .first_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&before.first_name)
        .to_string();
    let last_name = req
        .last_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&before.last_name)
        .to_string();
    let email = match &req.email {
        Some(e) => {
            let trimmed = e.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        None => before.email.clone(),
    };
    let badge_number = match &req.badge_number {
        Some(b) => {
            let trimmed = b.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        None => before.badge_number.clone(),
    };
    let role = req.role.clone().unwrap_or_else(|| before.role.clone());
    let default_site_id = req
        .default_site_id
        .clone()
        .or_else(|| before.default_site_id.clone());
    let active = req.active.unwrap_or(before.active);

    // Prevent deactivating the last active system_admin
    if before.role == "system_admin" && (!active || role != "system_admin") {
        let remaining_admins: i64 = tx.query_row(
            "SELECT COUNT(*) FROM users WHERE role = 'system_admin' AND active = 1 AND id != ?1",
            params![before.id],
            |r| r.get(0),
        )?;
        if remaining_admins == 0 {
            return Err(AppError::Validation(
                "Cannot deactivate or demote the last active system administrator".to_string(),
            ));
        }
    }

    tx.execute(
        "UPDATE users
         SET first_name = ?1, last_name = ?2, email = ?3, badge_number = ?4,
             role = ?5, default_site_id = ?6, active = ?7, updated_at = ?8
         WHERE id = ?9",
        params![
            first_name,
            last_name,
            email,
            badge_number,
            role,
            default_site_id,
            if active { 1i64 } else { 0i64 },
            now,
            req.user_id,
        ],
    )?;

    if let Some(pwd_h) = new_pwd_hash {
        tx.execute(
            "UPDATE users SET password_hash = ?1, updated_at = ?2 WHERE id = ?3",
            params![pwd_h, now, req.user_id],
        )?;
    }
    if let Some(pin_h) = new_pin_hash {
        tx.execute(
            "UPDATE users SET pin_hash = ?1, updated_at = ?2 WHERE id = ?3",
            params![pin_h, now, req.user_id],
        )?;
    }

    let after = get_user_by_id(&tx, &req.user_id)?;
    let actor_name = full_name(actor);
    let action_type = if before.active && !after.active {
        "USER_DEACTIVATE"
    } else {
        "USER_UPDATE"
    };

    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: after.default_site_id.as_deref(),
            action_type,
            entity_type: "user",
            entity_id: &after.id,
            batch_id: None,
            summary: &format!(
                "Updated user '{}' (role: '{}', active: {})",
                after.username, after.role, after.active
            ),
            before_json: Some(serde_json::to_string(&before)?),
            after_json: Some(serde_json::to_string(&after)?),
            reason_notes: None,
            workstation_id,
        },
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&after)?)?;
    tx.commit()?;
    Ok(after)
}
