use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use include_dir::{include_dir, Dir};
use parking_lot::{Mutex, RwLock};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{oneshot, watch};
use tower_http::cors::CorsLayer;
use uuid::Uuid;

use crate::audit::ledger::{append_audit_entry, AuditWriteParams};
use crate::audit::verifier::verify_audit_integrity;
use crate::auth::local::{self, full_name};
use crate::auth::rbac::{require_permission, Permission};
use crate::db::{begin_immediate, get_config, set_config, DbPool};
use crate::domain::{ammo, analytics, assets, attachments, bom, maintenance, sites, transfers};
use crate::error::{AppError, AppResult};
use crate::io::barcode::generate_pairing_qr_svg;
use crate::models::{
    AdjustAmmoRequest, AssetQueryRequest, CheckInRequest, CheckOutRequest, ComponentActionRequest,
    CreateAssetRequest, LanServerInfoDto, MobileSyncBatchRequest, MobileSyncBatchResponse,
    MobileSyncItemResult, UploadAssetPhotoRequest, UserDto,
};
use crate::sync::discovery::{spawn_discovery_service, DISCOVERY_UDP_PORT};
use crate::sync::engine::{
    apply_remote_sync_ops, max_changelog_seq, query_sync_changes, trigger_sync_all,
    SyncChangesResponse, SyncInfoResponse, SyncPushRequest, SyncPushResponse,
};
use crate::sync::mobile_session::{E2eEnvelope, MobileSessionManager};

static EMBEDDED_DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../dist");

const MAX_MOBILE_SESSIONS: usize = 256;
const MOBILE_SESSION_TTL_HOURS: i64 = 12;
pub const DEFAULT_LAN_PORT: u16 = 8787;

struct RunningHub {
    port: u16,
    mode: String,
    auto_sync_enabled: bool,
    sync_interval_secs: u64,
    shutdown_tx: Option<oneshot::Sender<()>>,
    bg_shutdown_tx: Option<watch::Sender<bool>>,
}

impl Drop for RunningHub {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.bg_shutdown_tx.take() {
            let _ = tx.send(true);
        }
    }
}

pub struct LanHubManager {
    inner: Mutex<Option<RunningHub>>,
}

impl Default for LanHubManager {
    fn default() -> Self {
        Self::new()
    }
}

impl LanHubManager {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    pub fn stop(&self) {
        let mut guard = self.inner.lock();
        if let Some(mut hub) = guard.take() {
            if let Some(tx) = hub.shutdown_tx.take() {
                let _ = tx.send(());
            }
            if let Some(tx) = hub.bg_shutdown_tx.take() {
                let _ = tx.send(true);
            }
        }
    }

    pub fn is_running(&self) -> bool {
        self.inner.lock().is_some()
    }

    pub fn running_port(&self) -> Option<u16> {
        self.inner.lock().as_ref().map(|h| h.port)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_server(
        &self,
        pool: DbPool,
        photos_dir: PathBuf,
        node_id: String,
        workstation_id: String,
        mobile_session: Arc<MobileSessionManager>,
        port: u16,
        mode: String,
        auto_sync_enabled: bool,
        sync_interval_secs: u64,
    ) -> AppResult<u16> {
        self.stop();

        let bind_port = if port == 0 { DEFAULT_LAN_PORT } else { port };
        let bind_addr = SocketAddr::from(([0, 0, 0, 0], bind_port));
        let listener = tokio::net::TcpListener::bind(bind_addr)
            .await
            .map_err(|e| {
                AppError::Internal(format!(
                    "Failed to bind LAN & Mobile Companion server on port {bind_port}: {e}"
                ))
            })?;
        let actual_port = listener
            .local_addr()
            .map_err(|e| AppError::Internal(e.to_string()))?
            .port();

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let (bg_shutdown_tx, bg_shutdown_rx) = watch::channel(false);

        let hub_state = Arc::new(HubAppState {
            pool: pool.clone(),
            photos_dir: photos_dir.clone(),
            node_id: node_id.clone(),
            workstation_id: workstation_id.clone(),
            mobile_session,
            mobile_sessions: RwLock::new(HashMap::new()),
        });

        let router = build_router(hub_state);

        tokio::spawn(async move {
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async {
                    let _ = shutdown_rx.await;
                })
                .await;
        });

        // Spawn LAN UDP Auto-Discovery beacon when acting as server or peer_mesh
        if matches!(mode.as_str(), "peer_mesh" | "server") {
            spawn_discovery_service(
                pool.clone(),
                node_id.clone(),
                workstation_id.clone(),
                actual_port,
                bg_shutdown_rx.clone(),
            );
        }

        // Spawn periodic background peer sync worker if auto_sync_enabled
        let clamped_interval = sync_interval_secs.clamp(10, 3600);
        if auto_sync_enabled {
            let sync_pool = pool.clone();
            let sync_photos = photos_dir.clone();
            let sync_node = node_id.clone();
            let sync_ws = workstation_id.clone();
            let mut rx = bg_shutdown_rx;
            tokio::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_secs(clamped_interval));
                ticker.tick().await;
                loop {
                    tokio::select! {
                        _ = rx.changed() => {
                            if *rx.borrow() {
                                break;
                            }
                        }
                        _ = ticker.tick() => {
                            let _ = trigger_sync_all(&sync_pool, &sync_photos, &sync_node, &sync_ws, None).await;
                        }
                    }
                }
            });
        }

        let mut guard = self.inner.lock();
        *guard = Some(RunningHub {
            port: actual_port,
            mode,
            auto_sync_enabled,
            sync_interval_secs: clamped_interval,
            shutdown_tx: Some(shutdown_tx),
            bg_shutdown_tx: Some(bg_shutdown_tx),
        });

        Ok(actual_port)
    }

    pub fn get_server_info(
        &self,
        conn: &Connection,
        node_id: &str,
        workstation_id: &str,
    ) -> AppResult<LanServerInfoDto> {
        let guard = self.inner.lock();
        let running = guard.is_some();
        let (port, mode, auto_sync_enabled, sync_interval_secs) = match guard.as_ref() {
            Some(h) => (
                h.port,
                h.mode.clone(),
                h.auto_sync_enabled,
                h.sync_interval_secs,
            ),
            None => (
                get_config(conn, "lan_hub_port")?
                    .and_then(|s| s.parse::<u16>().ok())
                    .unwrap_or(DEFAULT_LAN_PORT),
                get_config(conn, "lan_hub_mode")?.unwrap_or_else(|| "standalone".to_string()),
                get_config(conn, "auto_sync_enabled")?.as_deref() != Some("false"),
                get_config(conn, "sync_interval_secs")?
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(60),
            ),
        };
        drop(guard);

        let local_ips = enumerate_local_ipv4_addresses();
        let primary_ip = local_ips
            .first()
            .cloned()
            .unwrap_or_else(|| "127.0.0.1".to_string());
        let primary_url = Some(format!("http://{primary_ip}:{port}"));
        let mobile_url = Some(format!("http://{primary_ip}:{port}/mobile"));
        let pairing_qr_svg = mobile_url
            .as_deref()
            .and_then(|u| generate_pairing_qr_svg(u).ok());

        Ok(LanServerInfoDto {
            has_deployment_relay: std::env::var_os("ARMORY_RELAY_URL").is_some(),
            tailscale_installed: super::proxy_tunnel::tailscale_cli().is_some(),
            running,
            mode,
            node_id: node_id.to_string(),
            workstation_id: workstation_id.to_string(),
            port,
            discovery_port: DISCOVERY_UDP_PORT,
            local_ips,
            primary_url,
            mobile_url,
            pairing_qr_svg,
            auto_sync_enabled,
            sync_interval_secs,
        })
    }
}

pub fn enumerate_local_ipv4_addresses() -> Vec<String> {
    let mut private_ips: Vec<String> = Vec::new();
    let mut other_ips: Vec<String> = Vec::new();

    if let Ok(ifaces) = local_ip_address::list_afinet_netifas() {
        for (_name, ip) in ifaces {
            if let IpAddr::V4(v4) = ip {
                if v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() {
                    continue;
                }
                let s = v4.to_string();
                if v4.is_private() {
                    if !private_ips.contains(&s) {
                        private_ips.push(s);
                    }
                } else if !other_ips.contains(&s) {
                    other_ips.push(s);
                }
            }
        }
    }

    private_ips.sort_by_key(|ip| {
        if ip.starts_with("192.168.") {
            0
        } else if ip.starts_with("10.") {
            1
        } else {
            2
        }
    });
    private_ips.extend(other_ips);
    if let Ok(IpAddr::V4(primary)) = local_ip_address::local_ip() {
        if let Some(index) = private_ips.iter().position(|ip| *ip == primary.to_string()) {
            private_ips.swap(0, index);
        }
    }
    if private_ips.is_empty() {
        if let Ok(IpAddr::V4(v4)) = local_ip_address::local_ip() {
            if !v4.is_loopback() {
                private_ips.push(v4.to_string());
            }
        }
    }
    private_ips
}

struct HubAppState {
    pool: DbPool,
    photos_dir: PathBuf,
    node_id: String,
    workstation_id: String,
    mobile_session: Arc<MobileSessionManager>,
    mobile_sessions: RwLock<HashMap<String, (UserDto, DateTime<Utc>)>>,
}

impl HubAppState {
    fn issue_mobile_token(&self, user: UserDto) -> String {
        let now = Utc::now();
        let expiry = now + ChronoDuration::hours(MOBILE_SESSION_TTL_HOURS);
        let token = format!("mo_{}_{}", Uuid::now_v7().simple(), Uuid::new_v4().simple());

        let mut sessions = self.mobile_sessions.write();
        sessions.retain(|_, (_, exp)| *exp > now);
        while sessions.len() >= MAX_MOBILE_SESSIONS {
            if let Some(oldest_key) = sessions
                .iter()
                .min_by_key(|(_, (_, exp))| *exp)
                .map(|(k, _)| k.clone())
            {
                sessions.remove(&oldest_key);
            } else {
                break;
            }
        }
        sessions.insert(token.clone(), (user, expiry));
        token
    }

    fn verify_mobile_token(&self, token: &str) -> Option<UserDto> {
        let now = Utc::now();
        let sessions = self.mobile_sessions.read();
        sessions
            .get(token)
            .filter(|(_, exp)| *exp > now)
            .map(|(u, _)| u.clone())
    }
}

fn mobile_routes() -> Router<Arc<HubAppState>> {
    Router::new()
        .route("/s/:slug", get(serve_slug_mobile_html))
        .route("/s/:slug/mobile", get(serve_slug_mobile_html))
        .route("/s/:slug/mobile/", get(serve_slug_mobile_html))
        .route("/s/:slug/mobile-manifest.json", get(serve_slug_manifest))
        .route("/s/:slug/mobile-sw.js", get(serve_slug_service_worker))
        .route("/s/:slug/assets/*file", get(serve_slug_dist_asset))
        .route("/s/:slug/api/pair/request", post(slug_pair_request_handler))
        .route("/s/:slug/api/pair/status", get(slug_pair_status_handler))
        .route("/s/:slug/api/peer", post(slug_peer_offer_handler)
            .layer(DefaultBodyLimit::max(48 * 1024)))
        .route("/s/:slug/api/pin-unlock", post(slug_pin_unlock_handler))
        .route("/s/:slug/api/end-session", post(slug_end_session_handler))
        .route("/s/:slug/api/e2e", post(slug_e2e_handler))
        .route("/s/:slug/api/ping", get(slug_ping_handler))
        .route("/s/:slug/api/bootstrap", get(slug_bootstrap_handler))
        .route("/s/:slug/api/assets/lookup", get(slug_lookup_asset_handler))
        .route(
            "/s/:slug/api/assets/:id/photos",
            get(slug_list_photos_handler),
        )
        .route("/s/:slug/api/photos/:id/raw", get(slug_photo_raw_handler))
        .route("/s/:slug/api/sync-batch", post(slug_sync_batch_handler))
        .layer(DefaultBodyLimit::max(18 * 1024 * 1024))
}

// A tunnel must never publish desktop RPC, discovery or peer-sync endpoints.
pub fn serve_mobile_only(
    listener: tokio::net::TcpListener,
    app: &crate::AppState,
    mut shutdown: watch::Receiver<bool>,
) {
    let router = session_router(app);
    tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = shutdown.changed().await;
            })
            .await;
    });
}

fn session_router(app: &crate::AppState) -> Router {
    mobile_routes().with_state(Arc::new(HubAppState {
        pool: app.pool.clone(),
        photos_dir: app.photos_dir.clone(),
        node_id: app.node_id.clone(),
        workstation_id: app.workstation_id.clone(),
        mobile_session: app.mobile_session.clone(),
        mobile_sessions: RwLock::new(HashMap::new()),
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerRequest {
    token: String,
    method: String,
    path: String,
    body: Option<String>,
}

// Peer input never selects a Tauri command, a network host, or a desktop RPC.
// Re-enter the same mobile-only handlers, including their normal auth checks.
pub async fn dispatch_peer_request(
    app: &crate::AppState, peer_id: &str, req: PeerRequest,
) -> AppResult<Value> {
    use axum::body::{to_bytes, Body};
    use base64::{engine::general_purpose::STANDARD, Engine};
    use tower::ServiceExt;

    let slug = app.mobile_session.peer_slug(peer_id, &req.token)?;
    let path = req.path.split('?').next().unwrap_or_default();
    let allowed = match req.method.as_str() {
        "GET" => matches!(path, "/ping" | "/bootstrap" | "/assets/lookup")
            || (path.starts_with("/assets/") && path.ends_with("/photos"))
            || (path.starts_with("/photos/") && path.ends_with("/raw")),
        "POST" => matches!(path, "/e2e" | "/sync-batch" | "/end-session"),
        _ => false,
    };
    const LIMIT: usize = 18 * 1024 * 1024;
    let body = req.body.unwrap_or_default();
    if !allowed || req.path.len() > 4096 || path.contains("..") || body.len() > LIMIT {
        return Err(AppError::Validation("Unsupported mobile request".into()));
    }
    let request = axum::http::Request::builder()
        .method(req.method.as_str())
        .uri(format!("/s/{slug}/api{}", req.path))
        .header(header::AUTHORIZATION, format!("Bearer {}", req.token))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .map_err(|_| AppError::Validation("Invalid mobile request".into()))?;
    let response = session_router(app).oneshot(request).await.expect("infallible router");
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, LIMIT).await
        .map_err(|_| AppError::Validation("Mobile response too large".into()))?;
    let binary = path.starts_with("/photos/") && parts.status.is_success();
    let data = if binary { STANDARD.encode(bytes) } else {
        String::from_utf8(bytes.to_vec()).map_err(|_| AppError::Internal("Invalid JSON encoding".into()))?
    };
    Ok(json!({
        "status": parts.status.as_u16(), "body": data, "binary": binary,
        "contentType": parts.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok())
    }))
}

fn build_router(state: Arc<HubAppState>) -> Router {
    Router::new()
        // Locked root routes (never expose open login; require ephemeral signed QR!)
        .route("/", get(serve_locked_notice))
        .route("/mobile", get(serve_locked_notice))
        .route("/mobile/", get(serve_locked_notice))
        .route("/mobile-manifest.json", get(serve_gated_manifest))
        .route("/mobile-sw.js", get(serve_gated_service_worker))
        .route("/assets/*file", get(serve_gated_dist_asset))
        .merge(mobile_routes())
        // Legacy health & RPC
        .route("/api/health", get(health_handler))
        .route("/api/rpc", post(rpc_handler))
        // Legacy Mobile Companion REST API (kept for backwards compatibility)
        .route("/api/mobile/ping", get(mobile_ping_handler))
        .route("/api/mobile/login", post(mobile_login_handler))
        .route("/api/mobile/login-pin", post(mobile_login_pin_handler))
        .route("/api/mobile/bootstrap", get(mobile_bootstrap_handler))
        .route("/api/mobile/assets/lookup", get(mobile_lookup_asset_handler))
        .route(
            "/api/mobile/assets/:id/photos",
            get(mobile_list_photos_handler),
        )
        .route("/api/mobile/photos/:id/raw", get(mobile_photo_raw_handler))
        .route("/api/mobile/sync-batch", post(mobile_sync_batch_handler))
        // Multi-Desktop Peer Sync REST API
        .route("/api/sync/info", get(sync_info_handler))
        .route("/api/sync/changes", get(sync_changes_handler))
        .route("/api/sync/push", post(sync_push_handler))
        .route(
            "/api/sync/photos/:id",
            get(sync_photo_download_handler).post(sync_photo_upload_handler),
        )
        .layer(DefaultBodyLimit::max(18 * 1024 * 1024))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

// ============================================================================
// EMBEDDED + RUNTIME STATIC PWA FILE SERVING (SESSION-GATED)
// ============================================================================

fn load_dist_bytes(rel_path: &str) -> Option<Vec<u8>> {
    let clean = rel_path.trim_start_matches('/');
    if clean.is_empty() || clean.contains("..") || clean.contains('\\') {
        return None;
    }

    // A signed release may only serve the frontend embedded at build time.
    #[cfg(debug_assertions)]
    for base in [Path::new("dist"), Path::new("../dist")] {
        let candidate = base.join(clean);
        if candidate.is_file() {
            if let Ok(bytes) = std::fs::read(&candidate) {
                return Some(bytes);
            }
        }
    }

    EMBEDDED_DIST
        .get_file(clean)
        .map(|f| f.contents().to_vec())
}

fn content_type_for_path(path: &str) -> &'static str {
    let low = path.to_lowercase();
    if low.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if low.ends_with(".js") || low.ends_with(".mjs") {
        "application/javascript; charset=utf-8"
    } else if low.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if low.ends_with(".json") || low.ends_with(".webmanifest") {
        "application/json; charset=utf-8"
    } else if low.ends_with(".svg") {
        "image/svg+xml"
    } else if low.ends_with(".png") {
        "image/png"
    } else if low.ends_with(".ico") {
        "image/x-icon"
    } else if low.ends_with(".woff2") {
        "font/woff2"
    } else {
        "application/octet-stream"
    }
}

fn mobile_html_response() -> Response {
    if let Some(bytes) = load_dist_bytes("mobile.html") {
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8"),
             (header::CACHE_CONTROL, "no-store"), (header::REFERRER_POLICY, "no-referrer")],
            bytes,
        )
            .into_response();
    }
    Html(
        "<!doctype html><html><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'>\
         <title>Armory Tracker Mobile</title></head>\
         <body style='font-family:system-ui,sans-serif;background:#0b1320;color:#e2e8f0;padding:24px;'>\
         <h2>Armory Tracker — Mobile Companion Session Active</h2>\
         <p>Build frontend assets (<code>npm run build</code>) to populate <code>dist/mobile.html</code>.</p>\
         </body></html>"
            .to_string(),
    )
    .into_response()
}

async fn serve_locked_notice() -> Response {
    (
        StatusCode::FORBIDDEN,
        Html(
            "<!doctype html><html><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'>\
             <title>Armory Tracker — Session Locked</title></head>\
             <body style='font-family:system-ui,sans-serif;background:#0b1320;color:#e2e8f0;display:flex;align-items:center;justify-content:center;min-height:100vh;margin:0;padding:24px;'>\
             <div style='max-width:440px;background:#111c30;border:1px solid #1e293b;border-radius:16px;padding:28px;text-align:center;'>\
             <div style='font-size:36px;margin-bottom:12px;'>&#128274;</div>\
             <h2 style='margin:0 0 10px 0;color:#f8fafc;'>No Active Mobile Inventory Session</h2>\
             <p style='color:#94a3b8;line-height:1.5;margin:0;'>Mobile companion access is closed by default. Ask an authorized armorer to click <strong>Start Mobile Inventory Session</strong> on the desktop workstation and scan the one-time signed QR code.</p>\
             </div></body></html>"
                .to_string(),
        ),
    )
        .into_response()
}

async fn serve_gated_manifest(State(state): State<Arc<HubAppState>>) -> Response {
    if !state.mobile_session.get_status().active {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve_manifest_bytes()
}

async fn serve_gated_service_worker(State(state): State<Arc<HubAppState>>) -> Response {
    if !state.mobile_session.get_status().active {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve_sw_bytes()
}

async fn serve_gated_dist_asset(
    State(state): State<Arc<HubAppState>>,
    AxumPath(file): AxumPath<String>,
) -> Response {
    if !state.mobile_session.get_status().active {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve_asset_bytes(&file)
}

async fn serve_slug_mobile_html(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if !state.mobile_session.is_slug_active(&slug) {
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Some(token) = query.get("pair") {
        state.mobile_session.note_pairing_page_request(&slug, token);
    }
    mobile_html_response()
}

async fn serve_slug_manifest(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
) -> Response {
    if !state.mobile_session.is_slug_active(&slug) {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve_manifest_bytes()
}

async fn serve_slug_service_worker(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
) -> Response {
    if !state.mobile_session.is_slug_active(&slug) {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve_sw_bytes()
}

async fn serve_slug_dist_asset(
    State(state): State<Arc<HubAppState>>,
    AxumPath((slug, file)): AxumPath<(String, String)>,
) -> Response {
    if !state.mobile_session.is_slug_active(&slug) {
        return StatusCode::NOT_FOUND.into_response();
    }
    serve_asset_bytes(&file)
}

fn serve_manifest_bytes() -> Response {
    match load_dist_bytes("mobile-manifest.json") {
        Some(bytes) => (
            StatusCode::OK,
            [(
                header::CONTENT_TYPE,
                "application/manifest+json; charset=utf-8",
            )],
            bytes,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "mobile-manifest.json not found").into_response(),
    }
}

fn serve_sw_bytes() -> Response {
    match load_dist_bytes("mobile-sw.js") {
        Some(bytes) => (
            StatusCode::OK,
            [
                (
                    header::CONTENT_TYPE,
                    "application/javascript; charset=utf-8",
                ),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            bytes,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "mobile-sw.js not found").into_response(),
    }
}

fn serve_asset_bytes(file: &str) -> Response {
    let rel = format!("assets/{}", file.trim_start_matches('/'));
    match load_dist_bytes(&rel) {
        Some(bytes) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, content_type_for_path(&rel))],
            bytes,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "Asset not found").into_response(),
    }
}

// ============================================================================
// PHASE 3: EPHEMERAL ZERO-TRUST SESSION API HANDLERS (/s/:slug/api/*)
// ============================================================================

fn app_err_to_http(err: AppError) -> (StatusCode, Json<Value>) {
    let status = match &err {
        AppError::NotFound(_) => StatusCode::NOT_FOUND,
        AppError::Unauthorized => StatusCode::UNAUTHORIZED,
        AppError::Forbidden(_) => StatusCode::FORBIDDEN,
        AppError::Validation(_) => StatusCode::BAD_REQUEST,
        AppError::Conflict(_) => StatusCode::CONFLICT,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, Json(json!({ "error": err.to_string() })))
}

#[derive(Debug, Deserialize)]
struct PairRequestBody {
    pairing_token: String,
    device_id: String,
    device_name: String,
}

async fn slug_pair_request_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Json(body): Json<PairRequestBody>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !state.mobile_session.is_slug_active(&slug) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        ));
    }
    let remote_ip = headers
        .get("x-forwarded-for")
        .or_else(|| headers.get("cf-connecting-ip"))
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or(s).trim().to_string())
        .unwrap_or_else(|| "LAN Client".to_string());
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("Mobile Browser")
        .chars()
        .take(120)
        .collect::<String>();

    let resp = state
        .mobile_session
        .request_pairing(
            &slug,
            &body.pairing_token,
            body.device_id,
            body.device_name,
            remote_ip,
            user_agent,
        )
        .map_err(app_err_to_http)?;
    Ok(Json(serde_json::to_value(resp).unwrap_or_else(|_| json!({}))))
}

#[derive(Debug, Deserialize)]
struct PairStatusQuery {
    pending_id: String,
    device_id: String,
}

async fn slug_pair_status_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
    Query(q): Query<PairStatusQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !state.mobile_session.is_slug_active(&slug) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        ));
    }
    let val = state
        .mobile_session
        .check_pairing_status(&slug, &q.pending_id, &q.device_id)
        .map_err(app_err_to_http)?;
    Ok(Json(val))
}

async fn slug_peer_offer_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let token = extract_bearer_token(&headers, None).ok_or_else(|| app_err_to_http(AppError::Unauthorized))?;
    let offer = body["sdp"].as_str().unwrap_or_default();
    state.mobile_session.exchange_peer_offer(&slug, &token, offer.to_owned())
        .await.map(Json).map_err(app_err_to_http)
}

#[derive(Debug, Deserialize)]
struct PinUnlockBody {
    pin: String,
}

async fn slug_pin_unlock_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Json(body): Json<PinUnlockBody>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !state.mobile_session.is_slug_active(&slug) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        ));
    }
    let token = extract_bearer_token(&headers, None).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Missing Authorization Bearer device token" })),
        )
    })?;
    let pool = state.pool.clone();
    let mgr = state.mobile_session.clone();
    let ws = format!("{} (Mobile)", state.workstation_id);
    let res = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        mgr.verify_pin_unlock(&mut conn, &ws, &slug, &token, &body.pin)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(app_err_to_http)?;

    Ok(Json(serde_json::to_value(res).unwrap_or_else(|_| json!({}))))
}

async fn slug_end_session_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !state.mobile_session.is_slug_active(&slug) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        ));
    }
    let token = extract_bearer_token(&headers, None).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Missing device token" })),
        )
    })?;
    let (user, _dev_id, _, _) = state
        .mobile_session
        .authenticate_device(&slug, &token, false, false)
        .map_err(app_err_to_http)?;

    let pool = state.pool.clone();
    let mgr = state.mobile_session.clone();
    let ws = format!("{} (Mobile)", state.workstation_id);
    tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        mgr.end_session(&mut conn, Some(&user), &ws, Some("Ended from mobile companion"))
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(app_err_to_http)?;

    Ok(Json(json!({ "ok": true, "ended": true })))
}

#[derive(Debug, Deserialize)]
struct E2eInnerRequest {
    #[allow(dead_code)]
    method: Option<String>,
    path: String,
    #[serde(default)]
    body: Value,
}

async fn slug_e2e_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Json(envelope): Json<E2eEnvelope>,
) -> Result<Json<E2eEnvelope>, (StatusCode, Json<Value>)> {
    if !state.mobile_session.is_slug_active(&slug) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        ));
    }
    let token = extract_bearer_token(&headers, None).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Missing Authorization Bearer device token" })),
        )
    })?;

    // Decrypt AES-256-GCM envelope (authenticated with slug AAD)
    let plaintext = state
        .mobile_session
        .decrypt_e2e_payload(&slug, &envelope)
        .map_err(app_err_to_http)?;
    let inner: E2eInnerRequest = serde_json::from_slice(&plaintext).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("Invalid E2E inner JSON: {e}") })),
        )
    })?;

    let path_clean = inner.path.trim();
    let (route_path, query_str) = match path_clean.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (path_clean, None),
    };

    let needs_pin = !matches!(route_path, "/pin-unlock" | "/end-session");
    let (user, device_id, remaining_secs, wipe_on_end) = if matches!(route_path, "/ping" | "/peer") {
        state.mobile_session.authenticate_ping(&slug, &token, true)
    } else {
        state.mobile_session.authenticate_device(&slug, &token, needs_pin, true)
    }
    .map_err(app_err_to_http)?;

    let response_json: Value = match route_path {
        "/peer" => {
            let sdp = inner.body["sdp"].as_str().unwrap_or_default();
            state.mobile_session.exchange_peer_offer(&slug, &token, sdp.to_owned())
                .await.map_err(app_err_to_http)?
        }
        "/pin-unlock" => {
            let pin = inner
                .body
                .get("pin")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let pool = state.pool.clone();
            let mgr = state.mobile_session.clone();
            let ws = format!("{} (Mobile E2E)", state.workstation_id);
            let sl = slug.clone();
            let tok = token.clone();
            let res = tokio::task::spawn_blocking(move || {
                let mut conn = pool.get()?;
                mgr.verify_pin_unlock(&mut conn, &ws, &sl, &tok, &pin)
            })
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
            .map_err(app_err_to_http)?;
            serde_json::to_value(res).unwrap_or_else(|_| json!({}))
        }
        "/end-session" => {
            let pool = state.pool.clone();
            let mgr = state.mobile_session.clone();
            let ws = format!("{} (Mobile E2E)", state.workstation_id);
            let u = user.clone();
            // Encrypt response BEFORE terminating session key!
            let enc = state
                .mobile_session
                .encrypt_e2e_payload(&slug, br#"{"ok":true,"ended":true}"#)
                .map_err(app_err_to_http)?;
            tokio::task::spawn_blocking(move || {
                let mut conn = pool.get()?;
                mgr.end_session(&mut conn, Some(&u), &ws, Some("Ended from mobile E2E"))
            })
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
            .map_err(app_err_to_http)?;
            return Ok(Json(enc));
        }
        "/ping" => {
            build_slug_ping_payload(&state, remaining_secs, wipe_on_end)
        }
        "/bootstrap" => {
            let pool = state.pool.clone();
            let u = user.clone();
            tokio::task::spawn_blocking(move || build_mobile_bootstrap(&pool, u))
                .await
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
                .map_err(app_err_to_http)?
        }
        "/assets/lookup" => {
            let code = query_str
                .and_then(|q| {
                    q.split('&')
                        .find_map(|kv| kv.strip_prefix("code="))
                        .map(percent_decode_simple)
                })
                .or_else(|| inner.body.get("code").and_then(Value::as_str).map(String::from))
                .unwrap_or_default();
            let pool = state.pool.clone();
            tokio::task::spawn_blocking(move || -> AppResult<Value> {
                let conn = pool.get()?;
                Ok(serde_json::to_value(assets::lookup_asset_by_barcode(&conn, &code)?)?)
            })
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
            .map_err(app_err_to_http)?
        }
        "/sync-batch" => {
            let batch: MobileSyncBatchRequest = serde_json::from_value(inner.body).map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": format!("Invalid sync batch payload: {e}") })),
                )
            })?;
            let pool = state.pool.clone();
            let photos_dir = state.photos_dir.clone();
            let ws = format!("{} ({})", state.workstation_id, batch.device_name);
            let u = user.clone();
            let resp = tokio::task::spawn_blocking(move || {
                let mut conn = pool.get()?;
                process_mobile_sync_batch(&mut conn, &photos_dir, &u, &ws, batch)
            })
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
            .map_err(app_err_to_http)?;
            let applied_cnt = resp.results.iter().filter(|r| r.ok && !r.deduplicated).count() as u64;
            state
                .mobile_session
                .record_device_synced_ops(&device_id, applied_cnt);
            serde_json::to_value(resp).unwrap_or_else(|_| json!({}))
        }
        other if other.starts_with("/assets/") && other.ends_with("/photos") => {
            let asset_id = other
                .trim_start_matches("/assets/")
                .trim_end_matches("/photos")
                .to_string();
            let pool = state.pool.clone();
            tokio::task::spawn_blocking(move || -> AppResult<Value> {
                let conn = pool.get()?;
                Ok(serde_json::to_value(attachments::list_asset_photos(&conn, &asset_id)?)?)
            })
            .await
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
            .map_err(app_err_to_http)?
        }
        other => {
            return Err((
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("Unknown E2E route '{other}'") })),
            ));
        }
    };

    let resp_bytes = serde_json::to_vec(&response_json).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
    })?;
    let encrypted = state
        .mobile_session
        .encrypt_e2e_payload(&slug, &resp_bytes)
        .map_err(app_err_to_http)?;
    Ok(Json(encrypted))
}

fn percent_decode_simple(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex_str, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn build_slug_ping_payload(state: &HubAppState, remaining_secs: u64, wipe_on_end: bool) -> Value {
    let (agency_name, total_assets) = match state.pool.get() {
        Ok(conn) => {
            let agency = get_config(&conn, "agency_name")
                .ok()
                .flatten()
                .unwrap_or_else(|| "Armory Tracker".to_string());
            let total: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM assets WHERE status != 'retired'",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            (agency, total)
        }
        Err(_) => ("Armory Tracker".to_string(), 0),
    };
    json!({
        "ok": true,
        "idle_seconds_remaining": remaining_secs,
        "wipe_cache_on_end": wipe_on_end,
        "e2e_supported": true,
        "agency_name": agency_name,
        "workstation_id": state.workstation_id,
        "total_assets": total_assets,
        "server_time": Utc::now().to_rfc3339(),
    })
}

async fn slug_ping_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !state.mobile_session.is_slug_active(&slug) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        ));
    }
    let token = extract_bearer_token(&headers, None).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Missing device token" })),
        )
    })?;
    let (_user, _dev_id, remaining, wipe) = state
        .mobile_session
        .authenticate_ping(&slug, &token, false)
        .map_err(app_err_to_http)?;
    Ok(Json(build_slug_ping_payload(&state, remaining, wipe)))
}

async fn slug_bootstrap_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !state.mobile_session.is_slug_active(&slug) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        ));
    }
    let token = extract_bearer_token(&headers, None).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Missing device token" })),
        )
    })?;
    let (user, _, _, _) = state
        .mobile_session
        .authenticate_device(&slug, &token, true, false)
        .map_err(app_err_to_http)?;

    let pool = state.pool.clone();
    let payload = tokio::task::spawn_blocking(move || build_mobile_bootstrap(&pool, user))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
        .map_err(app_err_to_http)?;
    Ok(Json(payload))
}

async fn slug_lookup_asset_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Query(q): Query<LookupQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !state.mobile_session.is_slug_active(&slug) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        ));
    }
    let token = extract_bearer_token(&headers, None).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Missing device token" })),
        )
    })?;
    let _ = state
        .mobile_session
        .authenticate_device(&slug, &token, true, false)
        .map_err(app_err_to_http)?;

    let pool = state.pool.clone();
    let res = tokio::task::spawn_blocking(move || -> AppResult<Value> {
        let conn = pool.get()?;
        Ok(serde_json::to_value(assets::lookup_asset_by_barcode(&conn, &q.code)?)?)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(app_err_to_http)?;
    Ok(Json(res))
}

async fn slug_list_photos_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath((slug, asset_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if !state.mobile_session.is_slug_active(&slug) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        ));
    }
    let token = extract_bearer_token(&headers, None).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Missing device token" })),
        )
    })?;
    let _ = state
        .mobile_session
        .authenticate_device(&slug, &token, true, false)
        .map_err(app_err_to_http)?;

    let pool = state.pool.clone();
    let res = tokio::task::spawn_blocking(move || -> AppResult<Value> {
        let conn = pool.get()?;
        Ok(serde_json::to_value(attachments::list_asset_photos(&conn, &asset_id)?)?)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(app_err_to_http)?;
    Ok(Json(res))
}

async fn slug_photo_raw_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath((slug, photo_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
) -> Response {
    if !state.mobile_session.is_slug_active(&slug) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(token) = extract_bearer_token(&headers, q.token.as_deref()) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Missing device token" })),
        )
            .into_response();
    };
    if let Err(err) = state
        .mobile_session
        .authenticate_device(&slug, &token, true, false)
    {
        return app_err_to_http(err).into_response();
    }
    let pool = state.pool.clone();
    let photos_dir = state.photos_dir.clone();
    let res = tokio::task::spawn_blocking(move || {
        let conn = pool.get()?;
        attachments::get_asset_photo_bytes(&conn, &photos_dir, &photo_id)
    })
    .await;

    match res {
        Ok(Ok((mime, bytes))) => (StatusCode::OK, [(header::CONTENT_TYPE, mime)], bytes).into_response(),
        Ok(Err(e)) => (StatusCode::NOT_FOUND, Json(json!({ "error": e.to_string() }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn slug_sync_batch_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath(slug): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<MobileSyncBatchRequest>,
) -> Result<Json<MobileSyncBatchResponse>, (StatusCode, Json<Value>)> {
    if !state.mobile_session.is_slug_active(&slug) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Session not found" })),
        ));
    }
    let token = extract_bearer_token(&headers, None).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Missing device token" })),
        )
    })?;
    let (user, device_id, _, _) = state
        .mobile_session
        .authenticate_device(&slug, &token, true, false)
        .map_err(app_err_to_http)?;

    let pool = state.pool.clone();
    let photos_dir = state.photos_dir.clone();
    let ws = format!("{} ({})", state.workstation_id, req.device_name);
    let resp = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        process_mobile_sync_batch(&mut conn, &photos_dir, &user, &ws, req)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(app_err_to_http)?;

    let applied_cnt = resp.results.iter().filter(|r| r.ok && !r.deduplicated).count() as u64;
    state
        .mobile_session
        .record_device_synced_ops(&device_id, applied_cnt);

    Ok(Json(resp))
}

// ============================================================================
// SHARED BOOTSTRAP & LEGACY MOBILE COMPANION REST API HANDLERS
// ============================================================================

fn build_mobile_bootstrap(pool: &DbPool, user: UserDto) -> AppResult<Value> {
    let conn = pool.get()?;
    let site_list = sites::list_sites(&conn)?;
    let mut all_locations = Vec::new();
    for s in &site_list {
        all_locations.extend(sites::list_site_locations(&conn, &s.id)?);
    }
    let patterns = sites::list_asset_patterns(&conn, None, None)?;
    let blueprints = bom::list_blueprints(&conn)?;
    let calibers = sites::list_calibers(&conn)?;
    let manufacturers = sites::list_manufacturers(&conn)?;
    let users_list = local::list_users(&conn)?;
    let ammo_lots = ammo::list_ammo_lots(&conn, None)?;
    let maintenance_tasks = maintenance::list_maintenance_tasks(&conn, None, None)?;
    let assets_res = assets::query_assets(
        &conn,
        AssetQueryRequest {
            search: None,
            site_id: None,
            status: None,
            category: None,
            caliber_id: None,
            manufacturer_id: None,
            group_id: None,
            filter_ast: None,
            sort_by: Some("asset_tag".to_string()),
            sort_dir: Some("asc".to_string()),
            limit: Some(5000),
            offset: Some(0),
        },
    )?;

    Ok(json!({
        "user": user,
        "sites": site_list,
        "locations": all_locations,
        "patterns": patterns,
        "blueprints": blueprints,
        "calibers": calibers,
        "manufacturers": manufacturers,
        "users": users_list,
        "ammo_lots": ammo_lots,
        "maintenance_tasks": maintenance_tasks,
        "assets": assets_res.items,
        "server_time": Utc::now().to_rfc3339(),
    }))
}

fn extract_bearer_token(headers: &HeaderMap, query_token: Option<&str>) -> Option<String> {
    if let Some(auth) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(tok) = auth
            .strip_prefix("Bearer ")
            .or_else(|| auth.strip_prefix("bearer "))
        {
            let trimmed = tok.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    query_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn require_mobile_user(
    state: &HubAppState,
    headers: &HeaderMap,
    query_token: Option<&str>,
) -> Result<UserDto, (StatusCode, Json<Value>)> {
    let tok = extract_bearer_token(headers, query_token).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Missing Authorization Bearer token" })),
        )
    })?;
    state.verify_mobile_token(&tok).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Session expired or invalid token" })),
        )
    })
}

async fn mobile_ping_handler(State(state): State<Arc<HubAppState>>) -> Json<Value> {
    let (agency_name, total_assets) = match state.pool.get() {
        Ok(conn) => {
            let agency = get_config(&conn, "agency_name")
                .ok()
                .flatten()
                .unwrap_or_else(|| "Armory Tracker".to_string());
            let total: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM assets WHERE status != 'retired'",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            (agency, total)
        }
        Err(_) => ("Armory Tracker".to_string(), 0),
    };
    Json(json!({
        "ok": true,
        "node_id": state.node_id,
        "workstation_id": state.workstation_id,
        "agency_name": agency_name,
        "server_time": Utc::now().to_rfc3339(),
        "total_assets": total_assets,
    }))
}

#[derive(Debug, Deserialize)]
struct MobileLoginBody {
    username: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct MobilePinBody {
    username: String,
    pin: String,
}

async fn mobile_login_handler(
    State(state): State<Arc<HubAppState>>,
    Json(body): Json<MobileLoginBody>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let pool = state.pool.clone();
    let ws = format!("{} (Mobile)", state.workstation_id);
    let user = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        local::login_local(&mut conn, &body.username, &body.password, &ws)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(|e| (StatusCode::UNAUTHORIZED, Json(json!({ "error": e.to_string() }))))?;

    let token = state.issue_mobile_token(user.clone());
    Ok(Json(json!({ "token": token, "user": user })))
}

async fn mobile_login_pin_handler(
    State(state): State<Arc<HubAppState>>,
    Json(body): Json<MobilePinBody>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let pool = state.pool.clone();
    let ws = format!("{} (Mobile)", state.workstation_id);
    let user = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        local::login_pin(&mut conn, &body.username, &body.pin, &ws)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(|e| (StatusCode::UNAUTHORIZED, Json(json!({ "error": e.to_string() }))))?;

    let token = state.issue_mobile_token(user.clone());
    Ok(Json(json!({ "token": token, "user": user })))
}

async fn mobile_bootstrap_handler(
    State(state): State<Arc<HubAppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let user = require_mobile_user(&state, &headers, None)?;
    let pool = state.pool.clone();
    let payload = tokio::task::spawn_blocking(move || build_mobile_bootstrap(&pool, user))
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))))?;

    Ok(Json(payload))
}

#[derive(Debug, Deserialize)]
struct LookupQuery {
    code: String,
}

async fn mobile_lookup_asset_handler(
    State(state): State<Arc<HubAppState>>,
    headers: HeaderMap,
    Query(q): Query<LookupQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let _user = require_mobile_user(&state, &headers, None)?;
    let pool = state.pool.clone();
    let res = tokio::task::spawn_blocking(move || -> AppResult<Value> {
        let conn = pool.get()?;
        let found = assets::lookup_asset_by_barcode(&conn, &q.code)?;
        Ok(serde_json::to_value(found)?)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))))?;

    Ok(Json(res))
}

async fn mobile_list_photos_handler(
    State(state): State<Arc<HubAppState>>,
    headers: HeaderMap,
    AxumPath(asset_id): AxumPath<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let _user = require_mobile_user(&state, &headers, None)?;
    let pool = state.pool.clone();
    let res = tokio::task::spawn_blocking(move || -> AppResult<Value> {
        let conn = pool.get()?;
        let photos = attachments::list_asset_photos(&conn, &asset_id)?;
        Ok(serde_json::to_value(photos)?)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))))?;

    Ok(Json(res))
}

#[derive(Debug, Deserialize)]
struct TokenQuery {
    token: Option<String>,
}

async fn mobile_photo_raw_handler(
    State(state): State<Arc<HubAppState>>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
    AxumPath(photo_id): AxumPath<String>,
) -> Response {
    if let Err(err) = require_mobile_user(&state, &headers, q.token.as_deref()) {
        return err.into_response();
    }
    let pool = state.pool.clone();
    let photos_dir = state.photos_dir.clone();
    let res = tokio::task::spawn_blocking(move || {
        let conn = pool.get()?;
        attachments::get_asset_photo_bytes(&conn, &photos_dir, &photo_id)
    })
    .await;

    match res {
        Ok(Ok((mime, bytes))) => (StatusCode::OK, [(header::CONTENT_TYPE, mime)], bytes).into_response(),
        Ok(Err(e)) => (StatusCode::NOT_FOUND, Json(json!({ "error": e.to_string() }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn mobile_sync_batch_handler(
    State(state): State<Arc<HubAppState>>,
    headers: HeaderMap,
    Json(req): Json<MobileSyncBatchRequest>,
) -> Result<Json<MobileSyncBatchResponse>, (StatusCode, Json<Value>)> {
    let user = require_mobile_user(&state, &headers, None)?;
    let pool = state.pool.clone();
    let photos_dir = state.photos_dir.clone();
    let ws = format!("{} ({})", state.workstation_id, req.device_name);

    let resp = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get()?;
        process_mobile_sync_batch(&mut conn, &photos_dir, &user, &ws, req)
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))))?;

    Ok(Json(resp))
}

/// Processes a Mobile Companion offline sync batch in strict FIFO order with exact
/// `client_op_id` idempotency so retries after Wi-Fi drops NEVER duplicate records.
pub fn process_mobile_sync_batch(
    conn: &mut Connection,
    photos_dir: &Path,
    actor: &UserDto,
    workstation_id: &str,
    req: MobileSyncBatchRequest,
) -> AppResult<MobileSyncBatchResponse> {
    let mut results = Vec::with_capacity(req.mutations.len());

    for mut item in req.mutations {
        let op_id = item.client_op_id.trim().to_string();
        if op_id.is_empty() {
            results.push(MobileSyncItemResult {
                client_op_id: op_id,
                ok: false,
                deduplicated: false,
                message: "Missing client_op_id".to_string(),
                entity_id: None,
            });
            continue;
        }

        let already_processed: Option<String> = conn
            .query_row(
                "SELECT result_json FROM processed_operations WHERE client_op_id = ?1",
                params![op_id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(cached_json) = already_processed {
            let entity_id = serde_json::from_str::<Value>(&cached_json)
                .ok()
                .and_then(|v| {
                    v.get("id")
                        .and_then(Value::as_str)
                        .or_else(|| {
                            v.as_array()
                                .and_then(|a| a.first())
                                .and_then(|x| x.get("id"))
                                .and_then(Value::as_str)
                        })
                        .map(String::from)
                });
            results.push(MobileSyncItemResult {
                client_op_id: op_id,
                ok: true,
                deduplicated: true,
                message: "Already applied (deduplicated)".to_string(),
                entity_id,
            });
            continue;
        }

        if let Some(obj) = item.payload.as_object_mut() {
            obj.entry("client_op_id".to_string())
                .or_insert_with(|| Value::String(op_id.clone()));
        }

        let outcome: Result<(String, Option<String>), AppError> =
            match item.kind.trim().to_lowercase().as_str() {
                "checkout" => {
                    let parsed: CheckOutRequest = serde_json::from_value(item.payload)?;
                    let txs = assets::checkout_assets(conn, actor, parsed, workstation_id)?;
                    let eid = txs.first().map(|t| t.asset_id.clone());
                    Ok((format!("Checked out {} asset(s)", txs.len()), eid))
                }
                "checkin" => {
                    let parsed: CheckInRequest = serde_json::from_value(item.payload)?;
                    let txs = assets::checkin_assets(conn, actor, parsed, workstation_id)?;
                    let eid = txs.first().map(|t| t.asset_id.clone());
                    Ok((format!("Checked in {} asset(s)", txs.len()), eid))
                }
                "quick_register" => {
                    let parsed: CreateAssetRequest = serde_json::from_value(item.payload)?;
                    let created = assets::create_asset(conn, actor, parsed, workstation_id)?;
                    Ok((
                        format!("Registered asset {}", created.asset_tag),
                        Some(created.id),
                    ))
                }
                "photo_upload" => {
                    let mut parsed: UploadAssetPhotoRequest =
                        serde_json::from_value(item.payload)?;
                    if parsed.source_device.is_none() {
                        parsed.source_device = Some("mobile".to_string());
                    }
                    let photo = attachments::upload_asset_photo(
                        conn,
                        photos_dir,
                        actor,
                        workstation_id,
                        parsed,
                    )?;
                    Ok((format!("Uploaded photo {}", photo.file_name), Some(photo.id)))
                }
                "component_action" => {
                    require_permission(actor, Permission::BomAndRepairs)?;
                    let parsed: ComponentActionRequest = serde_json::from_value(item.payload)?;
                    let wo = bom::perform_component_action(conn, actor, workstation_id, parsed)?;
                    Ok((
                        format!("Logged work order {}", wo.work_order_number),
                        Some(wo.id),
                    ))
                }
                "spot_check" => {
                    let asset_id = item
                        .payload
                        .get("asset_id")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            AppError::Validation("spot_check requires asset_id".to_string())
                        })?;
                    let loc = item.payload.get("location_id").and_then(Value::as_str);
                    let cond = item.payload.get("condition").and_then(Value::as_str);
                    let notes = item.payload.get("notes").and_then(Value::as_str);
                    let checked = assets::spot_check_asset(
                        conn,
                        actor,
                        &op_id,
                        asset_id,
                        loc,
                        cond,
                        notes,
                        workstation_id,
                    )?;
                    Ok((
                        format!("Spot-check verified on {}", checked.asset_tag),
                        Some(checked.id),
                    ))
                }
                "maintenance_complete" => {
                    let task_id = item
                        .payload
                        .get("task_id")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            AppError::Validation(
                                "maintenance_complete requires task_id".to_string(),
                            )
                        })?
                        .to_string();
                    let notes = item
                        .payload
                        .get("notes")
                        .and_then(Value::as_str)
                        .unwrap_or("Completed via Mobile Companion")
                        .to_string();
                    let task = maintenance::complete_maintenance_task(
                        conn,
                        actor,
                        op_id.clone(),
                        task_id,
                        notes,
                        workstation_id,
                    )?;
                    Ok((
                        format!("Completed task '{}'", task.schedule_name),
                        Some(task.id),
                    ))
                }
                "ammo_adjust" => {
                    let parsed: AdjustAmmoRequest = serde_json::from_value(item.payload)?;
                    let lot = ammo::adjust_ammo_lot(conn, actor, parsed, workstation_id)?;
                    Ok((
                        format!("Updated ammo lot {} ({} rds)", lot.lot_number, lot.qty_rounds),
                        Some(lot.id),
                    ))
                }
                other => Err(AppError::Validation(format!(
                    "Unsupported mobile sync mutation kind '{other}'"
                ))),
            };

        match outcome {
            Ok((msg, entity_id)) => results.push(MobileSyncItemResult {
                client_op_id: op_id,
                ok: true,
                deduplicated: false,
                message: msg,
                entity_id,
            }),
            Err(e) => results.push(MobileSyncItemResult {
                client_op_id: op_id,
                ok: false,
                deduplicated: false,
                message: e.to_string(),
                entity_id: None,
            }),
        }
    }

    Ok(MobileSyncBatchResponse {
        processed_at: Utc::now().to_rfc3339(),
        results,
    })
}

// ============================================================================
// MULTI-DESKTOP PEER SYNC REST API HANDLERS
// ============================================================================

async fn sync_info_handler(
    State(state): State<Arc<HubAppState>>,
) -> Result<Json<SyncInfoResponse>, (StatusCode, Json<Value>)> {
    let pool = state.pool.clone();
    let node_id = state.node_id.clone();
    let ws = state.workstation_id.clone();

    let info = tokio::task::spawn_blocking(move || -> AppResult<SyncInfoResponse> {
        let conn = pool.get()?;
        let agency_name = get_config(&conn, "agency_name")?
            .unwrap_or_else(|| "Armory Tracker".to_string());
        let max_seq = max_changelog_seq(&conn)?;
        let total_assets: i64 = conn.query_row(
            "SELECT COUNT(*) FROM assets WHERE status != 'retired'",
            [],
            |r| r.get(0),
        )?;
        Ok(SyncInfoResponse {
            node_id,
            workstation_id: ws,
            agency_name,
            max_seq,
            total_assets,
            server_time: Utc::now().to_rfc3339(),
        })
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))))?;

    Ok(Json(info))
}

#[derive(Debug, Deserialize)]
struct ChangesQuery {
    since_seq: Option<i64>,
    exclude_node: Option<String>,
    limit: Option<i64>,
}

async fn sync_changes_handler(
    State(state): State<Arc<HubAppState>>,
    Query(q): Query<ChangesQuery>,
) -> Result<Json<SyncChangesResponse>, (StatusCode, Json<Value>)> {
    let pool = state.pool.clone();
    let node_id = state.node_id.clone();

    let resp = tokio::task::spawn_blocking(move || -> AppResult<SyncChangesResponse> {
        let conn = pool.get()?;
        let (max_seq, ops) = query_sync_changes(
            &conn,
            q.since_seq.unwrap_or(0),
            q.exclude_node.as_deref(),
            q.limit.unwrap_or(500),
        )?;
        Ok(SyncChangesResponse {
            node_id,
            max_seq,
            ops,
        })
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))))?;

    Ok(Json(resp))
}

async fn sync_push_handler(
    State(state): State<Arc<HubAppState>>,
    Json(req): Json<SyncPushRequest>,
) -> Result<Json<SyncPushResponse>, (StatusCode, Json<Value>)> {
    let pool = state.pool.clone();
    let photos_dir = state.photos_dir.clone();
    let local_node = state.node_id.clone();
    let ws = state.workstation_id.clone();

    let resp = tokio::task::spawn_blocking(move || -> AppResult<SyncPushResponse> {
        let mut conn = pool.get()?;
        let (applied, deduplicated, conflicts) = apply_remote_sync_ops(
            &mut conn,
            &photos_dir,
            &local_node,
            &req.from_node_id,
            &req.ops,
            &ws,
        )?;
        let max_seq = max_changelog_seq(&conn)?;
        Ok(SyncPushResponse {
            applied,
            deduplicated,
            conflicts,
            max_seq,
        })
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))))?
    .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))))?;

    Ok(Json(resp))
}

async fn sync_photo_download_handler(
    State(state): State<Arc<HubAppState>>,
    AxumPath(photo_id): AxumPath<String>,
) -> Response {
    let pool = state.pool.clone();
    let photos_dir = state.photos_dir.clone();
    let res = tokio::task::spawn_blocking(move || {
        let conn = pool.get()?;
        attachments::get_asset_photo_bytes(&conn, &photos_dir, &photo_id)
    })
    .await;

    match res {
        Ok(Ok((mime, bytes))) => (StatusCode::OK, [(header::CONTENT_TYPE, mime)], bytes).into_response(),
        Ok(Err(e)) => (StatusCode::NOT_FOUND, Json(json!({ "error": e.to_string() }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

async fn sync_photo_upload_handler(
    State(state): State<Arc<HubAppState>>,
    headers: HeaderMap,
    AxumPath(photo_id): AxumPath<String>,
    body: Bytes,
) -> Response {
    if body.is_empty() || body.len() > attachments::MAX_PHOTO_BYTES {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Photo blob must be between 1 byte and 12 MB" })),
        )
            .into_response();
    }
    let rel_path = headers
        .get("X-Storage-Rel-Path")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains("..") && !s.contains('/') && !s.contains('\\'))
        .map(String::from)
        .unwrap_or_else(|| format!("{photo_id}.jpg"));

    let target = state.photos_dir.join(&rel_path);
    if let Err(e) =
        std::fs::create_dir_all(&state.photos_dir).and_then(|_| std::fs::write(&target, &body))
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("Failed storing synced photo: {e}") })),
        )
            .into_response();
    }

    (StatusCode::OK, Json(json!({ "ok": true, "rel_path": rel_path }))).into_response()
}

// ============================================================================
// LEGACY HEALTH & JSON RPC ENDPOINTS
// ============================================================================

async fn health_handler(State(state): State<Arc<HubAppState>>) -> Json<Value> {
    Json(json!({
        "status": "ok",
        "service": "armory-lan-hub",
        "node_id": state.node_id,
        "workstation_id": state.workstation_id,
        "timestamp": Utc::now().to_rfc3339(),
    }))
}

#[derive(Debug, Deserialize)]
struct RpcRequest {
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Serialize)]
struct RpcResponse {
    ok: bool,
    result: Option<Value>,
    error: Option<String>,
}

async fn rpc_handler(
    State(state): State<Arc<HubAppState>>,
    Json(req): Json<RpcRequest>,
) -> (StatusCode, Json<RpcResponse>) {
    let pool = state.pool.clone();
    let method = req.method.clone();
    let params = req.params;

    let res = tokio::task::spawn_blocking(move || dispatch_rpc(&pool, &method, params)).await;

    match res {
        Ok(Ok(val)) => (
            StatusCode::OK,
            Json(RpcResponse {
                ok: true,
                result: Some(val),
                error: None,
            }),
        ),
        Ok(Err(e)) => (
            StatusCode::BAD_REQUEST,
            Json(RpcResponse {
                ok: false,
                result: None,
                error: Some(e.to_string()),
            }),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(RpcResponse {
                ok: false,
                result: None,
                error: Some(format!("RPC worker error: {e}")),
            }),
        ),
    }
}

fn dispatch_rpc(pool: &DbPool, method: &str, params: Value) -> AppResult<Value> {
    let conn = pool.get()?;
    match method {
        "list_sites" => Ok(serde_json::to_value(sites::list_sites(&conn)?)?),
        "list_calibers" => Ok(serde_json::to_value(sites::list_calibers(&conn)?)?),
        "list_manufacturers" => Ok(serde_json::to_value(sites::list_manufacturers(&conn)?)?),
        "query_assets" => {
            let q: AssetQueryRequest = serde_json::from_value(params)?;
            Ok(serde_json::to_value(assets::query_assets(&conn, q)?)?)
        }
        "lookup_asset_by_barcode" => {
            let code = params
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Ok(serde_json::to_value(assets::lookup_asset_by_barcode(
                &conn, code,
            )?)?)
        }
        "list_transfers" => {
            let site_id = params
                .get("site_id")
                .and_then(Value::as_str)
                .map(String::from);
            let status = params
                .get("status")
                .and_then(Value::as_str)
                .map(String::from);
            Ok(serde_json::to_value(transfers::list_transfers(
                &conn, site_id, status,
            )?)?)
        }
        "list_ammo_lots" => {
            let site_id = params
                .get("site_id")
                .and_then(Value::as_str)
                .map(String::from);
            Ok(serde_json::to_value(ammo::list_ammo_lots(&conn, site_id)?)?)
        }
        "get_dashboard_analytics" => {
            let site_id = params
                .get("site_id")
                .and_then(Value::as_str)
                .map(String::from);
            Ok(serde_json::to_value(analytics::get_dashboard_analytics(
                &conn, site_id,
            )?)?)
        }
        "verify_audit_integrity" => Ok(serde_json::to_value(verify_audit_integrity(&conn)?)?),
        other => Err(AppError::Validation(format!(
            "Unsupported LAN Hub RPC method '{other}'"
        ))),
    }
}

// ============================================================================
// SERVER CONFIGURATION HELPERS
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub async fn configure_lan_hub(
    pool: &DbPool,
    photos_dir: &Path,
    node_id: &str,
    hub: &LanHubManager,
    mobile_session: Arc<MobileSessionManager>,
    actor: &UserDto,
    mode: String,
    port: u16,
    remote_url: Option<String>,
    auto_sync_enabled: bool,
    sync_interval_secs: u64,
    workstation_id: &str,
) -> AppResult<()> {
    require_permission(actor, Permission::ManageSystem)?;
    let clean_mode = mode.trim().to_lowercase();
    if !matches!(
        clean_mode.as_str(),
        "standalone" | "server" | "client" | "peer_mesh"
    ) {
        return Err(AppError::Validation(
            "mode must be 'standalone', 'server', 'client', or 'peer_mesh'".to_string(),
        ));
    }
    let clean_port = if port == 0 { DEFAULT_LAN_PORT } else { port };
    let clean_url = remote_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    if clean_mode == "client" && clean_url.is_none() {
        return Err(AppError::Validation(
            "remote_url is required when configuring LAN Hub client mode".to_string(),
        ));
    }

    let final_port = match clean_mode.as_str() {
        "server" | "peer_mesh" => {
            hub.start_server(
                pool.clone(),
                photos_dir.to_path_buf(),
                node_id.to_string(),
                workstation_id.to_string(),
                mobile_session,
                clean_port,
                clean_mode.clone(),
                auto_sync_enabled,
                sync_interval_secs,
            )
            .await?
        }
        _ => {
            hub.stop();
            clean_port
        }
    };

    let mut conn = pool.get()?;
    let tx = begin_immediate(&mut conn)?;
    set_config(&tx, "lan_hub_mode", &clean_mode)?;
    set_config(&tx, "lan_hub_port", &final_port.to_string())?;
    set_config(&tx, "lan_hub_url", clean_url.as_deref().unwrap_or(""))?;
    set_config(
        &tx,
        "auto_sync_enabled",
        if auto_sync_enabled { "true" } else { "false" },
    )?;
    set_config(&tx, "sync_interval_secs", &sync_interval_secs.to_string())?;

    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: actor.default_site_id.as_deref(),
            action_type: "LAN_HUB_CONFIGURE",
            entity_type: "system_config",
            entity_id: "lan_hub",
            batch_id: None,
            summary: &format!(
                "Configured LAN/Mobile server mode '{}' on port {} (auto_sync: {})",
                clean_mode, final_port, auto_sync_enabled
            ),
            before_json: None,
            after_json: Some(
                json!({
                    "mode": clean_mode,
                    "port": final_port,
                    "remote_url": clean_url,
                    "auto_sync_enabled": auto_sync_enabled,
                    "sync_interval_secs": sync_interval_secs,
                })
                .to_string(),
            ),
            reason_notes: None,
            workstation_id,
        },
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::verifier::verify_audit_integrity;
    use crate::auth::local::complete_onboarding;
    use crate::db::migrations::run_migrations;
    use crate::db::seed::seed_reference_catalogs;
    use crate::models::{MobileSyncMutation, OnboardingSetupRequest};
    use base64::{engine::general_purpose::STANDARD as B64, Engine};

    #[test]
    fn test_mobile_offline_batch_queue_idempotency_no_duplicates() {
        let tmp = tempfile::tempdir().unwrap();
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        run_migrations(&conn).unwrap();
        seed_reference_catalogs(&conn).unwrap();

        let (admin, site_id) = complete_onboarding(
            &mut conn,
            OnboardingSetupRequest {
                client_op_id: "op-mob-onboard".to_string(),
                agency_name: "Armory Tracker".to_string(),
                auth_mode: "local".to_string(),
                admin_first_name: "Sarah".to_string(),
                admin_last_name: "Quartermaster".to_string(),
                admin_email: None,
                admin_username: "sqm".to_string(),
                admin_password: "Password123!".to_string(),
                admin_pin: Some("1234".to_string()),
                first_site_name: "HQ Armory".to_string(),
                first_site_code: "HQ".to_string(),
                first_site_address: None,
                entra_config: None,
                load_sample_data: false,
            },
            "WS-DESK",
        )
        .unwrap();

        let rifle = assets::create_asset(
            &mut conn,
            &admin,
            CreateAssetRequest {
                client_op_id: "op-mob-asset".to_string(),
                asset_tag: Some("MO-MOB-001".to_string()),
                barcode_value: None,
                serial_number: "SN-MOB-999".to_string(),
                category: "pistol".to_string(),
                subcategory: None,
                manufacturer_id: None,
                manufacturer_name: "Glock".to_string(),
                model: "G17 Gen5".to_string(),
                caliber_id: None,
                caliber_name: Some("9x19mm Parabellum".to_string()),
                action_type: Some("semi_auto".to_string()),
                barrel_length_in: Some(4.49),
                overall_length_in: None,
                weight_oz: None,
                finish: None,
                site_id,
                location_id: None,
                condition: Some("serviceable".to_string()),
                round_count: Some(0),
                blueprint_id: None,
                nfa_regulated: None,
                nfa_tax_stamp: None,
                acquisition_date: None,
                acquisition_cost: None,
                custom_fields_json: None,
                notes: None,
            },
            "WS-DESK",
        )
        .unwrap();

        let fake_png_b64 = B64.encode(b"\x89PNG\r\n\x1a\nFAKE_ARMORY_PHOTO_PAYLOAD");

        let batch = MobileSyncBatchRequest {
            device_id: "ipad-vault-01".to_string(),
            device_name: "iPad Pro Vault 01".to_string(),
            mutations: vec![
                MobileSyncMutation {
                    client_op_id: "mob-op-checkout-1".to_string(),
                    queued_at: Utc::now().to_rfc3339(),
                    device_name: "iPad Pro Vault 01".to_string(),
                    kind: "checkout".to_string(),
                    payload: json!({
                        "asset_ids": [rifle.id],
                        "recipient_name": "Trooper Davis",
                        "recipient_badge": "MO-441",
                        "purpose": "duty",
                        "condition_out": "serviceable",
                        "notes": "Offline iPad checkout"
                    }),
                },
                MobileSyncMutation {
                    client_op_id: "mob-op-photo-1".to_string(),
                    queued_at: Utc::now().to_rfc3339(),
                    device_name: "iPad Pro Vault 01".to_string(),
                    kind: "photo_upload".to_string(),
                    payload: json!({
                        "asset_id": rifle.id,
                        "file_name": "serial_plate.png",
                        "mime_type": "image/png",
                        "data_base64": fake_png_b64,
                        "caption": "Serial number plate verified",
                        "photo_type": "serial_number"
                    }),
                },
                MobileSyncMutation {
                    client_op_id: "mob-op-spot-1".to_string(),
                    queued_at: Utc::now().to_rfc3339(),
                    device_name: "iPad Pro Vault 01".to_string(),
                    kind: "spot_check".to_string(),
                    payload: json!({
                        "asset_id": rifle.id,
                        "condition": "serviceable",
                        "notes": "Physical barcode scan verified"
                    }),
                },
            ],
        };

        let resp1 = process_mobile_sync_batch(&mut conn, tmp.path(), &admin, "WS-DESK (iPad)", batch.clone()).unwrap();
        assert_eq!(resp1.results.len(), 3);
        assert!(resp1.results.iter().all(|r| r.ok && !r.deduplicated));

        let resp2 = process_mobile_sync_batch(&mut conn, tmp.path(), &admin, "WS-DESK (iPad)", batch).unwrap();
        assert_eq!(resp2.results.len(), 3);
        assert!(resp2.results.iter().all(|r| r.ok && r.deduplicated));

        let custody_cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM custody_transactions", [], |r| r.get(0))
            .unwrap();
        let photo_cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM asset_photos WHERE active = 1", [], |r| r.get(0))
            .unwrap();
        assert_eq!(custody_cnt, 1);
        assert_eq!(photo_cnt, 1);
        assert!(verify_audit_integrity(&conn).unwrap().valid);
    }
}
