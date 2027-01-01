use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::{
    extract::{Query, State},
    response::Html,
    routing::get,
    Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::Utc;
use rand::RngCore;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{oneshot, Mutex};
use uuid::Uuid;

use crate::audit::ledger::{append_audit_entry, AuditWriteParams};
use crate::auth::dpapi::protect_string;
use crate::auth::local::{full_name, get_user_by_id};
use crate::auth::rbac::{is_valid_role, require_permission, Permission};
use crate::db::{begin_immediate, get_config, set_config, DbPool};
use crate::error::{AppError, AppResult};
use crate::models::{EntraConfigDto, UserDto};

pub fn default_entra_config() -> EntraConfigDto {
    EntraConfigDto {
        tenant_id: String::new(),
        client_id: String::new(),
        redirect_port: 19847,
        role_group_mappings_json: json!({
            "system_admin": "",
            "site_admin": "",
            "armorer": "",
            "quartermaster": "",
            "auditor": ""
        }),
        enabled: false,
    }
}

pub fn get_entra_config(conn: &Connection) -> AppResult<EntraConfigDto> {
    match get_config(conn, "entra_config")? {
        Some(raw) => Ok(serde_json::from_str(&raw).unwrap_or_else(|_| default_entra_config())),
        None => Ok(default_entra_config()),
    }
}

pub fn save_entra_config(
    conn: &mut Connection,
    actor: &UserDto,
    cfg: EntraConfigDto,
    workstation_id: &str,
) -> AppResult<EntraConfigDto> {
    require_permission(actor, Permission::ManageSystem)?;
    if cfg.enabled && (cfg.tenant_id.trim().is_empty() || cfg.client_id.trim().is_empty()) {
        return Err(AppError::Validation(
            "Tenant ID and Client ID are required when Microsoft Entra ID is enabled".to_string(),
        ));
    }
    let clean = EntraConfigDto {
        tenant_id: cfg.tenant_id.trim().to_string(),
        client_id: cfg.client_id.trim().to_string(),
        redirect_port: if cfg.redirect_port == 0 {
            19847
        } else {
            cfg.redirect_port
        },
        role_group_mappings_json: cfg.role_group_mappings_json,
        enabled: cfg.enabled,
    };

    let tx = begin_immediate(conn)?;
    let before = get_entra_config(&tx)?;
    set_config(&tx, "entra_config", &serde_json::to_string(&clean)?)?;

    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: actor.default_site_id.as_deref(),
            action_type: "ENTRA_CONFIG_UPDATE",
            entity_type: "system_config",
            entity_id: "entra_config",
            batch_id: None,
            summary: &format!(
                "Updated Microsoft Entra ID configuration (enabled: {}, tenant: {})",
                clean.enabled, clean.tenant_id
            ),
            before_json: Some(serde_json::to_string(&before)?),
            after_json: Some(serde_json::to_string(&clean)?),
            reason_notes: None,
            workstation_id,
        },
    )?;
    tx.commit()?;
    Ok(clean)
}

pub fn generate_pkce_pair() -> (String, String) {
    let mut verifier_bytes = [0u8; 48];
    rand::rngs::OsRng.fill_bytes(&mut verifier_bytes);
    let code_verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);

    let mut hasher = Sha256::new();
    hasher.update(code_verifier.as_bytes());
    let code_challenge = URL_SAFE_NO_PAD.encode(hasher.finalize());
    (code_verifier, code_challenge)
}

fn generate_state_nonce() -> String {
    let mut bytes = [0u8; 24];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[derive(Debug, Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

struct CallbackState {
    expected_state: String,
    tx: Mutex<Option<oneshot::Sender<Result<String, String>>>>,
}

async fn handle_oauth_callback(
    State(state): State<Arc<CallbackState>>,
    Query(q): Query<CallbackQuery>,
) -> Html<String> {
    let result = if let Some(err) = q.error {
        Err(format!(
            "Entra ID authentication error: {} ({})",
            err,
            q.error_description.unwrap_or_default()
        ))
    } else if q.state.as_deref() != Some(state.expected_state.as_str()) {
        Err("OAuth state mismatch (possible CSRF)".to_string())
    } else if let Some(code) = q.code {
        Ok(code)
    } else {
        Err("Missing authorization code in callback".to_string())
    };

    let ok = result.is_ok();
    if let Some(sender) = state.tx.lock().await.take() {
        let _ = sender.send(result);
    }

    if ok {
        Html(
            "<!doctype html><html><body style='font-family:Segoe UI,sans-serif;padding:32px;background:#0f172a;color:#e2e8f0;'>\
             <h2>Armory Tracker</h2>\
             <p>Microsoft Entra ID sign-in succeeded. You may close this browser tab and return to the desktop application.</p>\
             </body></html>"
                .to_string(),
        )
    } else {
        Html(
            "<!doctype html><html><body style='font-family:Segoe UI,sans-serif;padding:32px;background:#0f172a;color:#fca5a5;'>\
             <h2>Authentication Failed</h2>\
             <p>Sign-in could not be completed. Please return to the application and try again.</p>\
             </body></html>"
                .to_string(),
        )
    }
}

fn open_system_browser(url: &str) -> AppResult<()> {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .map_err(|e| AppError::Internal(format!("Failed to launch browser: {e}")))?;
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct EntraTokenResponse {
    access_token: String,
    id_token: Option<String>,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

fn decode_jwt_payload(jwt: &str) -> Option<Value> {
    let parts: Vec<&str> = jwt.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    let decoded = URL_SAFE_NO_PAD.decode(parts[1]).ok()?;
    serde_json::from_slice(&decoded).ok()
}

fn resolve_role_from_groups(groups: &[String], mappings: &Value) -> String {
    let precedence = [
        "system_admin",
        "site_admin",
        "armorer",
        "quartermaster",
        "auditor",
        "standard_user",
    ];
    if let Some(obj) = mappings.as_object() {
        for role in precedence {
            if let Some(val) = obj.get(role) {
                match val {
                    Value::String(gid) if !gid.trim().is_empty() => {
                        if groups.iter().any(|g| g.eq_ignore_ascii_case(gid.trim())) {
                            return role.to_string();
                        }
                    }
                    Value::Array(arr) => {
                        for item in arr {
                            if let Some(gid) = item.as_str() {
                                if !gid.trim().is_empty()
                                    && groups.iter().any(|g| g.eq_ignore_ascii_case(gid.trim()))
                                {
                                    return role.to_string();
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    "standard_user".to_string()
}

pub async fn start_entra_login(pool: &DbPool, workstation_id: &str) -> AppResult<UserDto> {
    let cfg = {
        let conn = pool.get()?;
        get_entra_config(&conn)?
    };
    if !cfg.enabled || cfg.tenant_id.is_empty() || cfg.client_id.is_empty() {
        return Err(AppError::Validation(
            "Microsoft Entra ID is not configured or not enabled".to_string(),
        ));
    }

    let (code_verifier, code_challenge) = generate_pkce_pair();
    let expected_state = generate_state_nonce();

    let bind_addr = format!("127.0.0.1:{}", cfg.redirect_port);
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .map_err(|e| {
            AppError::Internal(format!(
                "Unable to bind local Entra callback server on {bind_addr}: {e}"
            ))
        })?;
    let actual_port = listener
        .local_addr()
        .map_err(|e| AppError::Internal(e.to_string()))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{}/callback", actual_port);

    let (code_tx, code_rx) = oneshot::channel::<Result<String, String>>();
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

    let cb_state = Arc::new(CallbackState {
        expected_state: expected_state.clone(),
        tx: Mutex::new(Some(code_tx)),
    });

    let app = Router::new()
        .route("/callback", get(handle_oauth_callback))
        .with_state(cb_state);

    let server_handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    let auth_url = format!(
        "https://login.microsoftonline.com/{}/oauth2/v2.0/authorize?client_id={}&response_type=code&redirect_uri={}&response_mode=query&scope={}&state={}&code_challenge={}&code_challenge_method=S256",
        url_encode(&cfg.tenant_id),
        url_encode(&cfg.client_id),
        url_encode(&redirect_uri),
        url_encode("openid profile email offline_access User.Read"),
        url_encode(&expected_state),
        url_encode(&code_challenge),
    );

    open_system_browser(&auth_url)?;

    let auth_code = match tokio::time::timeout(Duration::from_secs(180), code_rx).await {
        Ok(Ok(Ok(code))) => code,
        Ok(Ok(Err(msg))) => {
            let _ = shutdown_tx.send(());
            let _ = server_handle.await;
            return Err(AppError::Unauthorized.into_with_msg_or_internal(msg));
        }
        Ok(Err(_)) => {
            let _ = shutdown_tx.send(());
            let _ = server_handle.await;
            return Err(AppError::Internal(
                "Entra callback channel closed unexpectedly".to_string(),
            ));
        }
        Err(_) => {
            let _ = shutdown_tx.send(());
            let _ = server_handle.await;
            return Err(AppError::Validation(
                "Microsoft Entra ID sign-in timed out after 3 minutes".to_string(),
            ));
        }
    };

    let _ = shutdown_tx.send(());
    let _ = server_handle.await;

    // Exchange authorization code for tokens
    let token_url = format!(
        "https://login.microsoftonline.com/{}/oauth2/v2.0/token",
        cfg.tenant_id
    );
    let mut form = HashMap::new();
    form.insert("client_id", cfg.client_id.as_str());
    form.insert("grant_type", "authorization_code");
    form.insert("code", auth_code.as_str());
    form.insert("redirect_uri", redirect_uri.as_str());
    form.insert("code_verifier", code_verifier.as_str());
    form.insert("scope", "openid profile email offline_access User.Read");

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| AppError::Internal(format!("HTTP client error: {e}")))?;

    let resp = client
        .post(&token_url)
        .form(&form)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Entra token exchange request failed: {e}")))?;

    if !resp.status().is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(AppError::Internal(format!(
            "Entra token endpoint rejected request: {body}"
        )));
    }

    let token_resp: EntraTokenResponse = resp
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("Failed parsing Entra token JSON: {e}")))?;

    let id_claims = token_resp
        .id_token
        .as_deref()
        .and_then(decode_jwt_payload)
        .unwrap_or_else(|| json!({}));

    // Fetch Graph /me for reliable profile fields
    let graph_profile: Value = match client
        .get("https://graph.microsoft.com/v1.0/me")
        .bearer_auth(&token_resp.access_token)
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r.json().await.unwrap_or_else(|_| json!({})),
        _ => json!({}),
    };

    let oid = id_claims
        .get("oid")
        .and_then(Value::as_str)
        .or_else(|| graph_profile.get("id").and_then(Value::as_str))
        .ok_or_else(|| AppError::Internal("Entra response missing user OID".to_string()))?
        .to_string();

    let email = id_claims
        .get("preferred_username")
        .or_else(|| id_claims.get("email"))
        .or_else(|| graph_profile.get("mail"))
        .or_else(|| graph_profile.get("userPrincipalName"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string());

    let username = email
        .as_deref()
        .unwrap_or(&oid)
        .to_lowercase();

    let first_name = graph_profile
        .get("givenName")
        .or_else(|| id_claims.get("given_name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Entra")
        .to_string();

    let last_name = graph_profile
        .get("surname")
        .or_else(|| id_claims.get("family_name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("User")
        .to_string();

    let groups: Vec<String> = id_claims
        .get("groups")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();

    let mapped_role = resolve_role_from_groups(&groups, &cfg.role_group_mappings_json);
    let final_role = if is_valid_role(&mapped_role) {
        mapped_role
    } else {
        "standard_user".to_string()
    };

    // Protect tokens using Windows DPAPI before storing in local SQLite config
    let token_cache_payload = json!({
        "access_token": token_resp.access_token,
        "refresh_token": token_resp.refresh_token,
        "expires_in": token_resp.expires_in,
        "cached_at": Utc::now().to_rfc3339(),
    });
    let protected_tokens = protect_string(&token_cache_payload.to_string())?;

    let mut conn = pool.get()?;
    let tx = begin_immediate(&mut conn)?;
    let now = Utc::now().to_rfc3339();

    let existing_id: Option<String> = tx
        .query_row(
            "SELECT id FROM users WHERE entra_oid = ?1 OR LOWER(username) = ?2 LIMIT 1",
            params![oid, username],
            |r| r.get(0),
        )
        .optional()?;

    let user_id = if let Some(eid) = existing_id {
        tx.execute(
            "UPDATE users
             SET first_name = ?1, last_name = ?2, email = ?3, entra_oid = ?4,
                 auth_source = 'entra', updated_at = ?5
             WHERE id = ?6",
            params![first_name, last_name, email, oid, now, eid],
        )?;
        eid
    } else {
        let new_id = Uuid::now_v7().to_string();
        let default_site_id: Option<String> = tx
            .query_row(
                "SELECT id FROM sites WHERE active = 1 ORDER BY created_at ASC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        tx.execute(
            "INSERT INTO users (
                id, username, first_name, last_name, email, badge_number, role, auth_source,
                entra_oid, password_hash, pin_hash, default_site_id, active, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, 'entra', ?7, NULL, NULL, ?8, 1, ?9, ?9)",
            params![
                new_id,
                username,
                first_name,
                last_name,
                email,
                final_role,
                oid,
                default_site_id,
                now,
            ],
        )?;
        new_id
    };

    set_config(&tx, &format!("entra_token_cache:{oid}"), &protected_tokens)?;

    let user = get_user_by_id(&tx, &user_id)?;
    if !user.active {
        return Err(AppError::Forbidden("User account is inactive".to_string()));
    }
    let actor_name = full_name(&user);

    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &user.id,
            actor_name: &actor_name,
            actor_auth_mode: "entra",
            signature_hash: None,
            site_id: user.default_site_id.as_deref(),
            action_type: "USER_LOGIN_ENTRA",
            entity_type: "user",
            entity_id: &user.id,
            batch_id: None,
            summary: &format!(
                "User '{}' authenticated via Microsoft Entra ID (OID {})",
                user.username, oid
            ),
            before_json: None,
            after_json: None,
            reason_notes: None,
            workstation_id,
        },
    )?;

    tx.commit()?;
    Ok(user)
}

trait AuthErrExt {
    fn into_with_msg_or_internal(self, msg: String) -> AppError;
}

impl AuthErrExt for AppError {
    fn into_with_msg_or_internal(self, msg: String) -> AppError {
        AppError::Validation(msg)
    }
}
