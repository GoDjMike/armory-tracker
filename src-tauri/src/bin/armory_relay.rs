use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::{
    body::{to_bytes, Body},
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        DefaultBodyLimit, Path as AxumPath, Query, State,
    },
    http::{HeaderName, HeaderValue, Request, StatusCode},
    response::{IntoResponse, Response},
    routing::{any, get},
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use futures_util::{SinkExt, StreamExt};
use parking_lot::{Mutex, RwLock};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::{mpsc, oneshot};
use tower_http::cors::CorsLayer;
use uuid::Uuid;

use armory_tracker_lib::sync::proxy_tunnel::{TunnelHttpRequest, TunnelHttpResponse};

const MAX_ACTIVE_TUNNELS: usize = 64;
const MAX_BODY_BYTES: usize = 18 * 1024 * 1024;
const FORWARD_TIMEOUT_SECS: u64 = 30;

struct TunnelHandle {
    req_tx: mpsc::Sender<TunnelHttpRequest>,
    pending: Arc<Mutex<HashMap<String, oneshot::Sender<TunnelHttpResponse>>>>,
}

struct RelayState {
    secret: String,
    tunnels: RwLock<HashMap<String, Arc<TunnelHandle>>>,
}

#[derive(Debug, Deserialize)]
struct RegisterQuery {
    slug: String,
}

async fn health_handler(State(state): State<Arc<RelayState>>) -> Json<serde_json::Value> {
    let active = state.tunnels.read().len();
    Json(json!({
        "ok": true,
        "service": "armory-relay",
        "active_tunnels": active,
    }))
}

async fn register_tunnel_handler(
    State(state): State<Arc<RelayState>>,
    Query(q): Query<RegisterQuery>,
    headers: axum::http::HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    {
        let required = &state.secret;
        let supplied = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "));
        if supplied != Some(required.as_str()) {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "Invalid relay secret" })),
            )
                .into_response();
        }
    }

    let slug = q.slug.trim().to_string();
    if slug.len() < 8
        || slug.len() > 128
        || !slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Invalid ephemeral session slug" })),
        )
            .into_response();
    }

    if state.tunnels.read().len() >= MAX_ACTIVE_TUNNELS && !state.tunnels.read().contains_key(&slug)
    {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "Maximum concurrent tunnels reached" })),
        )
            .into_response();
    }

    ws.max_message_size(24 * 1024 * 1024)
        .on_upgrade(move |socket| handle_tunnel_socket(state, slug, socket))
}

async fn handle_tunnel_socket(state: Arc<RelayState>, slug: String, socket: WebSocket) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (req_tx, mut req_rx) = mpsc::channel::<TunnelHttpRequest>(64);
    let pending: Arc<Mutex<HashMap<String, oneshot::Sender<TunnelHttpResponse>>>> =
        Arc::new(Mutex::new(HashMap::new()));

    let handle = Arc::new(TunnelHandle {
        req_tx,
        pending: pending.clone(),
    });
    state.tunnels.write().insert(slug.clone(), handle.clone());

    let writer_task = tokio::spawn(async move {
        let mut ping_interval = tokio::time::interval(Duration::from_secs(20));
        loop {
            tokio::select! {
                _ = ping_interval.tick() => {
                    if ws_tx.send(Message::Ping(Vec::new())).await.is_err() {
                        break;
                    }
                }
                maybe_req = req_rx.recv() => {
                    match maybe_req {
                        Some(req) => {
                            if let Ok(text) = serde_json::to_string(&req) {
                                if ws_tx.send(Message::Text(text)).await.is_err() {
                                    break;
                                }
                            }
                        }
                        None => break,
                    }
                }
            }
        }
    });

    while let Some(frame) = ws_rx.next().await {
        match frame {
            Ok(Message::Text(text)) => {
                if let Ok(resp) = serde_json::from_str::<TunnelHttpResponse>(&text) {
                    if let Some(tx) = pending.lock().remove(&resp.req_id) {
                        let _ = tx.send(resp);
                    }
                }
            }
            Ok(Message::Close(_)) | Err(_) => break,
            _ => {}
        }
    }

    // Cleanup tunnel registration & drop all pending requests cleanly
    {
        let mut map = state.tunnels.write();
        if let Some(current) = map.get(&slug) {
            if Arc::ptr_eq(current, &handle) {
                map.remove(&slug);
            }
        }
    }
    pending.lock().clear();
    writer_task.abort();
}

async fn forward_root_handler(
    State(state): State<Arc<RelayState>>,
    AxumPath(slug): AxumPath<String>,
    req: Request<Body>,
) -> Response {
    forward_to_tunnel(state, slug, req).await
}

async fn forward_nested_handler(
    State(state): State<Arc<RelayState>>,
    AxumPath((slug, _rest)): AxumPath<(String, String)>,
    req: Request<Body>,
) -> Response {
    forward_to_tunnel(state, slug, req).await
}

async fn forward_to_tunnel(state: Arc<RelayState>, slug: String, req: Request<Body>) -> Response {
    let tunnel = match state.tunnels.read().get(&slug).cloned() {
        Some(t) => t,
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "No active mobile inventory session at this URL" })),
            )
                .into_response();
        }
    };

    let (parts, body) = req.into_parts();
    let path_and_query = parts
        .uri
        .path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| format!("/s/{slug}"));

    let body_bytes = match to_bytes(body, MAX_BODY_BYTES).await {
        Ok(b) => b,
        Err(_) => {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(json!({ "error": "Request body exceeds 18 MB limit" })),
            )
                .into_response();
        }
    };

    let mut headers_vec = Vec::new();
    for (k, v) in &parts.headers {
        if let Ok(val) = v.to_str() {
            headers_vec.push((k.as_str().to_string(), val.to_string()));
        }
    }

    let req_id = Uuid::new_v4().to_string();
    let (resp_tx, resp_rx) = oneshot::channel::<TunnelHttpResponse>();
    tunnel.pending.lock().insert(req_id.clone(), resp_tx);

    let treq = TunnelHttpRequest {
        req_id: req_id.clone(),
        method: parts.method.as_str().to_string(),
        path_and_query,
        headers: headers_vec,
        body_b64: B64.encode(&body_bytes),
    };

    if tunnel.req_tx.send(treq).await.is_err() {
        tunnel.pending.lock().remove(&req_id);
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "Desktop armory tunnel disconnected" })),
        )
            .into_response();
    }

    match tokio::time::timeout(Duration::from_secs(FORWARD_TIMEOUT_SECS), resp_rx).await {
        Ok(Ok(tresp)) => {
            let status = StatusCode::from_u16(tresp.status).unwrap_or(StatusCode::BAD_GATEWAY);
            let raw_body = B64.decode(&tresp.body_b64).unwrap_or_default();
            let mut builder = Response::builder().status(status);
            for (k, v) in tresp.headers {
                if let (Ok(hn), Ok(hv)) = (
                    HeaderName::from_bytes(k.as_bytes()),
                    HeaderValue::from_str(&v),
                ) {
                    builder = builder.header(hn, hv);
                }
            }
            builder
                .body(Body::from(raw_body))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Ok(Err(_)) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": "Desktop armory tunnel closed before responding" })),
        )
            .into_response(),
        Err(_) => {
            tunnel.pending.lock().remove(&req_id);
            (
                StatusCode::GATEWAY_TIMEOUT,
                Json(json!({ "error": "Timed out waiting for desktop armory workstation" })),
            )
                .into_response()
        }
    }
}

fn parse_cli_args() -> (String, Option<String>) {
    let mut bind =
        std::env::var("ARMORY_RELAY_BIND").unwrap_or_else(|_| "127.0.0.1:8790".to_string());
    let secret = std::env::var("ARMORY_RELAY_SECRET")
        .ok()
        .filter(|s| !s.trim().is_empty());

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--bind" | "-b" => {
                if let Some(val) = args.next() {
                    bind = val;
                }
            }
            "--help" | "-h" => {
                println!(
                    "Armory Tracker — Mobile Reverse Proxy Relay (armory-relay)\n\
                     Usage: armory-relay [--bind 127.0.0.1:8790]\n\
                     Env:   ARMORY_RELAY_BIND, ARMORY_RELAY_SECRET (required)"
                );
                std::process::exit(0);
            }
            _ => {
                eprintln!("Unknown relay option. Use --help for usage.");
                std::process::exit(2);
            }
        }
    }
    (bind, secret)
}

fn relay_router(state: Arc<RelayState>) -> Router {
    Router::new()
        .route("/health", get(health_handler))
        .route("/tunnel/register", get(register_tunnel_handler))
        .route("/s/:slug", any(forward_root_handler))
        .route("/s/:slug/*rest", any(forward_nested_handler))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

#[tokio::main]
async fn main() {
    let (bind_str, secret) = parse_cli_args();
    let addr: SocketAddr = bind_str
        .parse()
        .expect("Invalid --bind address (expected e.g. 127.0.0.1:8790)");

    let state = Arc::new(RelayState {
        secret: secret.unwrap_or_else(|| {
            eprintln!("Set ARMORY_RELAY_SECRET before starting armory-relay.");
            std::process::exit(2);
        }),
        tunnels: RwLock::new(HashMap::new()),
    });

    let app = relay_router(state);

    println!("armory-relay listening on http://{addr}");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("Failed to bind armory-relay listener");
    axum::serve(listener, app)
        .await
        .expect("armory-relay server error");
}

#[cfg(test)]
mod tests {
    use super::*;
    use armory_tracker_lib::{
        auth::local::complete_onboarding,
        db::init_temp_pool,
        models::{OnboardingSetupRequest, StartMobileSessionRequest},
        sync::{
            lan_hub::{dispatch_peer_request, serve_mobile_only, PeerRequest},
            mobile_session::{check_mobile_route, E2eEnvelope},
            proxy_tunnel::start_relay_ws_tunnel,
        },
        AppState,
    };
    use serde_json::Value;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn loopback_relay_serves_mobile_assets_approval_pin_and_inventory() {
        let dir = tempfile::tempdir().unwrap();
        let pool = init_temp_pool(&dir.path().join("test.db")).unwrap();
        let mut conn = pool.get().unwrap();
        let (admin, _) = complete_onboarding(
            &mut conn,
            OnboardingSetupRequest {
                client_op_id: "test".into(),
                agency_name: "Test".into(),
                auth_mode: "local".into(),
                admin_first_name: "Test".into(),
                admin_last_name: "Officer".into(),
                admin_username: "admin".into(),
                admin_password: "test-only".into(),
                admin_pin: Some("4821".into()),
                admin_email: None,
                first_site_name: "Main".into(),
                first_site_code: "HQ".into(),
                first_site_address: None,
                entra_config: None,
                load_sample_data: true,
            },
            "TEST",
        )
        .unwrap();
        let desktop = AppState::new(
            pool.clone(),
            "TEST".into(),
            "node".into(),
            dir.path().into(),
        );
        let mgr = &desktop.mobile_session;
        let mobile = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = mobile.local_addr().unwrap().port();
        let status = mgr
            .start_session(
                pool,
                &admin,
                "TEST",
                port,
                &["127.0.0.1".into()],
                StartMobileSessionRequest {
                    proxy_mode: "direct_lan".into(),
                    proxy_url: None,
                    relay_secret: None,
                    require_pin: true,
                    wipe_cache_on_end: true,
                    idle_timeout_minutes: 15,
                    allow_multiple_devices: false,
                },
            )
            .await
            .unwrap();
        let slug = status.ephemeral_slug.unwrap();
        serve_mobile_only(
            mobile,
            &desktop,
            mgr.shutdown_receiver(status.session_id.as_deref()).unwrap(),
        );
        let checking = mgr.check_direct_listener(status.session_id.as_deref()).unwrap();
        assert!(!checking.proxy_connected && checking.pairing_url.is_none());
        let status = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let ready = mgr.get_status();
                if ready.proxy_connected { break ready; }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }).await.unwrap();
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap();
        for path in [
            "/api/rpc",
            "/api/sync/info",
            "/api/mobile/login",
            "/api/health",
        ] {
            assert_eq!(
                client
                    .get(format!("http://127.0.0.1:{port}{path}"))
                    .send()
                    .await
                    .unwrap()
                    .status(),
                404
            );
        }

        // Test transport on loopback without requiring an internet-facing TLS endpoint.
        let relay = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", relay.local_addr().unwrap());
        let router = relay_router(Arc::new(RelayState {
            secret: "test-secret".into(),
            tunnels: RwLock::new(HashMap::new()),
        }));
        let task = tokio::spawn(async move { axum::serve(relay, router).await.unwrap() });
        assert!(check_mobile_route(&base, &slug).await.is_err());
        let mut tunnel =
            start_relay_ws_tunnel(&base, slug.clone(), Some("test-secret".into()), port);
        for _ in 0..100 {
            if tunnel.is_connected() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        assert!(tunnel.is_connected(), "{:?}", tunnel.last_error());
        check_mobile_route(&base, &slug).await.unwrap();
        let url = reqwest::Url::parse(&status.pairing_url.unwrap()).unwrap();
        let token = url.query_pairs().find(|(k, _)| k == "pair").unwrap().1;
        // The desktop route probe and stale links aren't evidence of a QR scan.
        assert!(!mgr.get_status().pairing_page_requested);
        let page = format!("{base}/s/{slug}/mobile");
        client.get(format!("{page}?pair=invalid")).send().await.unwrap();
        assert!(!mgr.get_status().pairing_page_requested);
        client.get(format!("{page}?pair={token}")).send().await.unwrap()
            .error_for_status().unwrap();
        let seen = mgr.get_status();
        assert!(seen.pairing_page_requested && seen.pairing_open);
        assert!(seen.pending_devices.is_empty());
        assert_eq!(seen.last_activity_at, status.last_activity_at);
        let api = format!("{base}/s/{slug}/api");
        let pending: Value = client
            .post(format!("{api}/pair/request"))
            .json(&json!({"pairing_token":token,"device_id":"test-device","device_name":"Phone"}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let id = pending["pending_id"].as_str().unwrap();
        assert_eq!(
            mgr.get_status().pending_devices[0].verification_code,
            pending["verification_code"]
        );
        mgr.approve_pairing(&mut conn, &admin, "TEST", id).unwrap();
        let approved: Value = client
            .get(format!(
                "{api}/pair/status?device_id=test-device&pending_id={id}"
            ))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(approved["require_pin"], true);
        let bearer = approved["device_token"].as_str().unwrap();
        let sdp = "v=0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n";
        let signal = || client.post(format!("{api}/peer"))
            .bearer_auth(bearer).json(&json!({"sdp":sdp})).send();
        assert_eq!(signal().await.unwrap().status(), 401);
        assert!(mgr.get_status().paired_devices[0].peer_id.is_none());
        for body in [
            json!({"method":"POST","path":"/pin-unlock","body":{"pin":"4821"}}),
            json!({"method":"GET","path":"/bootstrap"}),
            json!({"method":"GET","path":"/ping"}),
        ] {
            let before = mgr.get_status().last_activity_at;
            let envelope = mgr
                .encrypt_e2e_payload(&slug, &serde_json::to_vec(&body).unwrap())
                .unwrap();
            let response: E2eEnvelope = client
                .post(format!("{api}/e2e"))
                .bearer_auth(bearer)
                .json(&envelope)
                .send()
                .await
                .unwrap()
                .error_for_status()
                .unwrap()
                .json()
                .await
                .unwrap();
            let result: Value =
                serde_json::from_slice(&mgr.decrypt_e2e_payload(&slug, &response).unwrap())
                    .unwrap();
            if body["method"] == "POST" {
                assert_eq!(result["unlocked"], true);
            } else if body["path"] == "/ping" {
                assert_eq!(result["ok"], true);
                assert_eq!(mgr.get_status().last_activity_at, before);
                client
                    .get(format!("http://127.0.0.1:{port}/s/{slug}/api/ping"))
                    .bearer_auth(bearer)
                    .send().await.unwrap().error_for_status().unwrap();
                assert_eq!(mgr.get_status().last_activity_at, before);
            } else {
                assert!(!result["assets"].as_array().unwrap().is_empty());
            }
        }
        // Exchange through the relay and dispatch through the same code that
        // processes the WebView's data channel. No desktop RPC is reachable.
        let last_activity = mgr.get_status().last_activity_at;
        let offer = tokio::spawn(signal());
        let peer_id = tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let device = &mgr.get_status().paired_devices[0];
                if let Some(id) = &device.peer_id {
                    assert_eq!(device.peer_offer.as_deref(), Some(sdp));
                    break id.clone();
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        }).await.unwrap();
        assert!(mgr.peer_slug(&peer_id, bearer).is_err());
        assert!(mgr.answer_peer("unrelated", sdp.into()).is_err());
        mgr.answer_peer(&peer_id, sdp.into()).unwrap();
        let answer: Value = offer.await.unwrap().unwrap().json().await.unwrap();
        assert_eq!(answer["sdp"], sdp);
        assert!(mgr.answer_peer(&peer_id, sdp.into()).is_err());
        assert_eq!(mgr.get_status().last_activity_at, last_activity);
        assert!(mgr.peer_slug(&peer_id, "other-token").is_err());
        let request = |path: &str| serde_json::from_value::<PeerRequest>(
            json!({"method":"GET","path":path,"token":bearer})
        ).unwrap();
        for path in ["/api/rpc", "/pair/status", "/../bootstrap", "https://example.org/"] {
            assert!(dispatch_peer_request(&desktop, &peer_id, request(path)).await.is_err());
        }
        let response = dispatch_peer_request(&desktop, &peer_id, request("/bootstrap")).await.unwrap();
        assert_eq!(response["status"], 200);
        let inventory: Value = serde_json::from_str(response["body"].as_str().unwrap()).unwrap();
        assert!(!inventory["assets"].as_array().unwrap().is_empty());
        let encrypted = |message: Value| mgr.encrypt_e2e_payload(
            &slug, &serde_json::to_vec(&message).unwrap()
        ).unwrap();
        let retry = encrypted(json!({"method":"POST","path":"/peer","body":{"sdp":sdp}}));
        let submitted = tokio::spawn(client.post(format!("{api}/e2e")).bearer_auth(bearer)
            .json(&retry).send());
        let new_id = tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let device = &mgr.get_status().paired_devices[0];
                if device.peer_offer.is_some() {
                    break device.peer_id.clone().unwrap();
                }
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
        }).await.unwrap();
        assert_ne!(new_id, peer_id);
        assert!(mgr.peer_slug(&peer_id, bearer).is_err());
        mgr.answer_peer(&new_id, sdp.into()).unwrap();
        let response: E2eEnvelope = submitted.await.unwrap().unwrap().json().await.unwrap();
        let answer: Value = serde_json::from_slice(&mgr.decrypt_e2e_payload(&slug, &response).unwrap()).unwrap();
        assert_eq!(answer["sdp"], sdp);
        let ping = encrypted(json!({"method":"GET","path":"/ping"}));
        let req = serde_json::from_value(json!({
            "method":"POST","path":"/e2e","token":bearer,"body":serde_json::to_string(&ping).unwrap()
        })).unwrap();
        let response = dispatch_peer_request(&desktop, &new_id, req).await.unwrap();
        let envelope = serde_json::from_str(response["body"].as_str().unwrap()).unwrap();
        let pong: Value = serde_json::from_slice(&mgr.decrypt_e2e_payload(&slug, &envelope).unwrap()).unwrap();
        assert_eq!(pong["ok"], true);
        mgr.revoke_device(&mut conn, &admin, "TEST", "test-device").unwrap();
        assert!(dispatch_peer_request(&desktop, &new_id, request("/ping")).await.is_err());
        mgr.end_session(&mut conn, Some(&admin), "TEST", None)
            .unwrap();
        assert!(check_mobile_route(&base, &slug).await.is_err());
        tunnel.shutdown();
        task.abort();
    }
}
