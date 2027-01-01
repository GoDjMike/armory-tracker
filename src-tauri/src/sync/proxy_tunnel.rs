use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use futures_util::{SinkExt, StreamExt};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message};

/// Wire message sent by `armory-relay` over WebSocket to the Desktop client.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TunnelHttpRequest {
    pub req_id: String,
    pub method: String,
    pub path_and_query: String,
    pub headers: Vec<(String, String)>,
    pub body_b64: String,
}

/// Wire message sent back by the Desktop client over WebSocket to `armory-relay`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TunnelHttpResponse {
    pub req_id: String,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body_b64: String,
}

pub struct ProxyTunnelHandle {
    shutdown_tx: Option<watch::Sender<bool>>,
    connected: Arc<AtomicBool>,
    public_url: Arc<RwLock<Option<String>>>,
    last_error: Arc<RwLock<Option<String>>>,
}

impl ProxyTunnelHandle {
    pub fn static_handle(
        public_url: Option<String>,
        connected: bool,
        error: Option<String>,
    ) -> Self {
        Self {
            shutdown_tx: None,
            connected: Arc::new(AtomicBool::new(connected)),
            public_url: Arc::new(RwLock::new(public_url)),
            last_error: Arc::new(RwLock::new(error)),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn public_url(&self) -> Option<String> {
        self.public_url.read().clone()
    }

    pub fn last_error(&self) -> Option<String> {
        self.last_error.read().clone()
    }

    pub fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(true);
        }
        self.connected.store(false, Ordering::Relaxed);
    }
}

impl Drop for ProxyTunnelHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

pub fn tailscale_cli() -> Option<std::path::PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let path = std::path::PathBuf::from(std::env::var_os("ProgramFiles")?)
        .join(r"Tailscale\tailscale.exe");
    path.is_file().then_some(path)
}

fn tailscale_command() -> Result<tokio::process::Command, String> {
    let cli = tailscale_cli().ok_or("Tailscale is not installed on this PC.")?;
    let mut command = tokio::process::Command::new(cli);
    command.stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    Ok(command)
}

async fn tailscale_status(args: &[&str]) -> Result<serde_json::Value, String> {
    let mut command = tailscale_command()?;
    let output = tokio::time::timeout(Duration::from_secs(8), command.args(args).output())
        .await.map_err(|_| "Tailscale status timed out.")?
        .map_err(|_| "Cannot run Tailscale.")?;
    if !output.status.success() {
        return Err("Cannot read Tailscale status. Check that Tailscale is connected.".into());
    }
    serde_json::from_slice(&output.stdout).map_err(|_| "Unexpected Tailscale response.".into())
}

fn private_serve_origin(status: &serde_json::Value, config: &serde_json::Value) -> Result<String, String> {
    let name = status["Self"]["DNSName"].as_str().unwrap_or("").trim_end_matches('.');
    if status["BackendState"] != "Running" || status["Self"]["Online"] != true {
        return Err("Connect this PC and the tablet to the same Tailscale network.".into());
    }
    if !name.ends_with(".ts.net") || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        || !status["CertDomains"].as_array().is_some_and(|names| names.iter().any(|v| v == name))
    {
        return Err("Private HTTPS needs an existing Tailscale certificate domain. Contact your network administrator.".into());
    }
    if !(config.is_null() || config.as_object().is_some_and(|obj| obj.is_empty())) {
        return Err("This PC already has a Serve or Funnel configuration. It was left unchanged. Use a dedicated HTTPS proxy or stop the previous test route first.".into());
    }
    Ok(format!("https://{name}"))
}

// Explicit opt-in only. Never enable the tailnet's HTTPS feature, change network
// settings, run Funnel, replace existing paths, or leave a background route.
pub async fn start_private_serve(port: u16) -> Result<ProxyTunnelHandle, String> {
    let status = tailscale_status(&["status", "--json"]).await?;
    let config = tailscale_status(&["serve", "status", "--json"]).await?;
    let origin = private_serve_origin(&status, &config)?;
    let target = format!("http://127.0.0.1:{port}");
    let mut child = tailscale_command()?
        .args(["serve", "--https=443", &target])
        .stdout(Stdio::null()).stderr(Stdio::null()).spawn()
        .map_err(|_| "Cannot start Tailscale Serve.")?;
    let mut handle = ProxyTunnelHandle::static_handle(Some(origin), true, None);
    let (stop, mut shutdown) = watch::channel(false);
    handle.shutdown_tx = Some(stop);
    let connected = handle.connected.clone();
    let error = handle.last_error.clone();
    tokio::spawn(async move {
        tokio::select! {
            _ = shutdown.changed() => { let _ = child.kill().await; }
            _ = child.wait() => {
                *error.write() = Some("Tailscale Serve stopped. Check the tailnet and HTTPS permissions.".into());
            }
        }
        connected.store(false, Ordering::Relaxed);
    });
    Ok(handle)
}

#[test]
fn private_serve_requires_existing_certificate_and_unused_config() {
    use serde_json::json;
    let mut status = json!({"BackendState":"Running","Self":{"Online":true,"DNSName":"pc.test.ts.net."}});
    assert!(private_serve_origin(&status, &json!({})).is_err());
    status["CertDomains"] = json!(["pc.test.ts.net"]);
    assert_eq!(private_serve_origin(&status, &json!({})).unwrap(), "https://pc.test.ts.net");
    for key in ["AllowFunnel", "Web", "Foreground", "TCP"] {
        assert!(private_serve_origin(&status, &json!({(key): {}})).is_err());
    }
}

fn http_to_ws_url(base: &str) -> String {
    let trimmed = base.trim().trim_end_matches('/');
    if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if trimmed.starts_with("wss://") || trimmed.starts_with("ws://") {
        trimmed.to_string()
    } else {
        format!("wss://{trimmed}")
    }
}

fn normalize_http_base(base: &str) -> String {
    let trimmed = base.trim().trim_end_matches('/');
    if let Some(rest) = trimmed.strip_prefix("wss://") {
        format!("https://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("ws://") {
        format!("http://{rest}")
    } else if trimmed.starts_with("https://") || trimmed.starts_with("http://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    }
}

fn url_encode_component(input: &str) -> String {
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

/// Starts an outbound WebSocket reverse-proxy tunnel to `armory-relay`.
/// All incoming HTTP requests at `{relay_base_url}/s/{slug}/*` are forwarded through
/// this WebSocket directly to `http://127.0.0.1:{lan_port}` with zero open firewall ports.
pub fn start_relay_ws_tunnel(
    relay_base_url: &str,
    slug: String,
    relay_secret: Option<String>,
    lan_port: u16,
) -> ProxyTunnelHandle {
    let public_base = normalize_http_base(relay_base_url);
    let ws_base = http_to_ws_url(relay_base_url);
    let ws_url = format!(
        "{ws_base}/tunnel/register?slug={}",
        url_encode_component(&slug)
    );

    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let connected = Arc::new(AtomicBool::new(false));
    let public_url = Arc::new(RwLock::new(Some(public_base)));
    let last_error = Arc::new(RwLock::new(None));

    let conn_flag = connected.clone();
    let err_slot = last_error.clone();

    tokio::spawn(async move {
        let http_client = match reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(25))
            .build()
        {
            Ok(c) => c,
            Err(e) => {
                *err_slot.write() = Some(format!("Failed initializing local forward client: {e}"));
                return;
            }
        };

        loop {
            if *shutdown_rx.borrow() {
                break;
            }

            // Generate a new WebSocket handshake on each connection. Keep the
            // relay credential out of reverse proxy request URLs and access logs.
            let Ok(mut request) = ws_url.as_str().into_client_request() else {
                *err_slot.write() = Some("Invalid relay address".into());
                break;
            };
            if let Some(secret) = relay_secret
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let Ok(value) = format!("Bearer {secret}").parse() else {
                    *err_slot.write() = Some("Invalid characters in relay secret".into());
                    break;
                };
                request.headers_mut().insert("authorization", value);
            }
            let connect_res = tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() { break; }
                    continue;
                }
                res = tokio_tungstenite::connect_async(request) => res,
                _ = tokio::time::sleep(Duration::from_secs(10)) => {
                    *err_slot.write() = Some("Relay connection timed out. Check the HTTPS address and WebSocket forwarding.".into());
                    continue;
                }
            };

            let ws_stream = match connect_res {
                Ok((stream, _resp)) => {
                    conn_flag.store(true, Ordering::Relaxed);
                    *err_slot.write() = None;
                    stream
                }
                Err(e) => {
                    conn_flag.store(false, Ordering::Relaxed);
                    *err_slot.write() = Some(match e {
                        tokio_tungstenite::tungstenite::Error::Http(response) if response.status() == 401 =>
                            "Relay rejected the secret. Check the relay version and Authorization forwarding.".into(),
                        _ => format!("Relay connection failed: {e}"),
                    });
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() { break; }
                        }
                        _ = tokio::time::sleep(Duration::from_secs(3)) => {}
                    }
                    continue;
                }
            };

            let (mut ws_write, mut ws_read) = ws_stream.split();
            let (out_tx, mut out_rx) = mpsc::channel::<Message>(64);

            // Dedicated writer task
            let mut writer_shutdown = shutdown_rx.clone();
            let writer_task = tokio::spawn(async move {
                loop {
                    tokio::select! {
                        _ = writer_shutdown.changed() => {
                            if *writer_shutdown.borrow() {
                                let _ = ws_write.send(Message::Close(None)).await;
                                break;
                            }
                        }
                        msg = out_rx.recv() => {
                            match msg {
                                Some(m) => {
                                    if ws_write.send(m).await.is_err() {
                                        break;
                                    }
                                }
                                None => break,
                            }
                        }
                    }
                }
            });

            // Reader loop dispatching HTTP requests to local Axum server
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            break;
                        }
                    }
                    frame = ws_read.next() => {
                        match frame {
                            Some(Ok(Message::Text(text))) => {
                                if let Ok(treq) = serde_json::from_str::<TunnelHttpRequest>(&text) {
                                    let client = http_client.clone();
                                    let tx = out_tx.clone();
                                    tokio::spawn(async move {
                                        let tresp = forward_request_to_local(&client, lan_port, treq).await;
                                        if let Ok(json_str) = serde_json::to_string(&tresp) {
                                            let _ = tx.send(Message::Text(json_str)).await;
                                        }
                                    });
                                }
                            }
                            Some(Ok(Message::Ping(payload))) => {
                                let _ = out_tx.send(Message::Pong(payload)).await;
                            }
                            Some(Ok(Message::Close(_))) | None => {
                                break;
                            }
                            Some(Err(e)) => {
                                *err_slot.write() = Some(format!("Relay WebSocket error: {e}"));
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }

            conn_flag.store(false, Ordering::Relaxed);
            drop(out_tx);
            let _ = writer_task.await;

            if *shutdown_rx.borrow() {
                break;
            }
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() { break; }
                }
                _ = tokio::time::sleep(Duration::from_secs(2)) => {}
            }
        }
    });

    ProxyTunnelHandle {
        shutdown_tx: Some(shutdown_tx),
        connected,
        public_url,
        last_error,
    }
}

async fn forward_request_to_local(
    client: &reqwest::Client,
    lan_port: u16,
    req: TunnelHttpRequest,
) -> TunnelHttpResponse {
    let local_url = format!("http://127.0.0.1:{lan_port}{}", req.path_and_query);
    let method = reqwest::Method::from_bytes(req.method.as_bytes()).unwrap_or(reqwest::Method::GET);
    let mut builder = client.request(method, &local_url);

    for (k, v) in &req.headers {
        let lower = k.to_lowercase();
        if matches!(
            lower.as_str(),
            "host" | "connection" | "upgrade" | "content-length" | "transfer-encoding"
        ) {
            continue;
        }
        builder = builder.header(k.as_str(), v.as_str());
    }

    if !req.body_b64.is_empty() {
        if let Ok(bytes) = B64.decode(&req.body_b64) {
            builder = builder.body(bytes);
        }
    }

    match builder.send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let mut out_headers = Vec::new();
            for (k, v) in resp.headers() {
                let name = k.as_str().to_lowercase();
                if matches!(
                    name.as_str(),
                    "connection" | "transfer-encoding" | "content-length"
                ) {
                    continue;
                }
                if let Ok(val) = v.to_str() {
                    out_headers.push((k.as_str().to_string(), val.to_string()));
                }
            }
            let body_bytes = resp.bytes().await.unwrap_or_default();
            TunnelHttpResponse {
                req_id: req.req_id,
                status,
                headers: out_headers,
                body_b64: B64.encode(&body_bytes),
            }
        }
        Err(e) => TunnelHttpResponse {
            req_id: req.req_id,
            status: 502,
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body_b64: B64.encode(
                serde_json::json!({ "error": format!("Local armory server unreachable: {e}") })
                    .to_string()
                    .as_bytes(),
            ),
        },
    }
}

fn extract_trycloudflare_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let rest = &line[start..];
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '|' | '"' | '\'' | ')' | ']'))
        .unwrap_or(rest.len());
    let candidate = &rest[..end];
    if candidate
        .trim_end_matches('/')
        .ends_with(".trycloudflare.com")
    {
        Some(candidate.trim_end_matches('/').to_string())
    } else {
        None
    }
}

/// Launches `cloudflared tunnel --url http://127.0.0.1:{lan_port}` and awaits up to 8s
/// for the generated `https://*.trycloudflare.com` URL. Kills the child process cleanly on shutdown.
pub async fn start_cloudflared_tunnel(lan_port: u16) -> ProxyTunnelHandle {
    let target = format!("http://127.0.0.1:{lan_port}");
    let mut cmd = tokio::process::Command::new("cloudflared");
    cmd.args(["tunnel", "--no-autoupdate", "--url", &target])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(windows)]
    {
        // Hide console window on Windows when spawning cloudflared
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return ProxyTunnelHandle::static_handle(
                None,
                false,
                Some(format!(
                    "cloudflared binary not found or failed to launch ({e}). Install cloudflared or use Direct LAN / Relay WS mode."
                )),
            );
        }
    };

    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let connected = Arc::new(AtomicBool::new(false));
    let public_url = Arc::new(RwLock::new(None));
    let last_error = Arc::new(RwLock::new(None));

    let (url_tx, url_rx) = tokio::sync::oneshot::channel::<String>();
    let conn_flag = connected.clone();
    let url_slot = public_url.clone();
    let err_slot = last_error.clone();

    let stderr = child.stderr.take();
    tokio::spawn(async move {
        let mut url_tx_opt = Some(url_tx);
        if let Some(err_pipe) = stderr {
            let mut reader = BufReader::new(err_pipe).lines();
            loop {
                tokio::select! {
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            let _ = child.kill().await;
                            break;
                        }
                    }
                    line_res = reader.next_line() => {
                        match line_res {
                            Ok(Some(line)) => {
                                if let Some(found) = extract_trycloudflare_url(&line) {
                                    *url_slot.write() = Some(found.clone());
                                    conn_flag.store(true, Ordering::Relaxed);
                                    *err_slot.write() = None;
                                    if let Some(tx) = url_tx_opt.take() {
                                        let _ = tx.send(found);
                                    }
                                }
                            }
                            Ok(None) | Err(_) => {
                                conn_flag.store(false, Ordering::Relaxed);
                                *err_slot.write() = Some("Cloudflare tunnel exited. Check cloudflared and the network, then restart the session.".into());
                                break;
                            }
                        }
                    }
                }
            }
        } else {
            let _ = shutdown_rx.changed().await;
            let _ = child.kill().await;
        }
    });

    // Wait up to 8 seconds to capture the quick tunnel URL cleanly before returning status
    if tokio::time::timeout(Duration::from_secs(8), url_rx)
        .await
        .is_err()
        && public_url.read().is_none()
    {
        *last_error.write() = Some(
            "Timed out waiting 8s for cloudflared tunnel URL (still connecting in background)."
                .to_string(),
        );
    }

    ProxyTunnelHandle {
        shutdown_tx: Some(shutdown_tx),
        connected,
        public_url,
        last_error,
    }
}
