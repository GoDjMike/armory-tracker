use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use base64::{
    engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD},
    Engine,
};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use hmac::{Hmac, Mac};
use parking_lot::RwLock;
use rand::RngCore;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use uuid::Uuid;

use crate::audit::ledger::{append_audit_entry, AuditWriteParams};
use crate::auth::local::{self, full_name, get_user_by_id};
use crate::auth::rbac::{require_permission, Permission};
use crate::db::{begin_immediate, DbPool};
use crate::error::{AppError, AppResult};
use crate::io::barcode::generate_pairing_qr_svg;
use crate::models::{
    MobileSessionStatusDto, PairedMobileDeviceDto, PendingPairingDeviceDto,
    StartMobileSessionRequest, UserDto,
};
use crate::sync::proxy_tunnel::{
    start_cloudflared_tunnel, start_relay_ws_tunnel, ProxyTunnelHandle,
};

type HmacSha256 = Hmac<Sha256>;

const PAIRING_QR_TTL_SECS: i64 = 120;
const MAX_FAILED_PIN_ATTEMPTS: u32 = 5;
const MAX_PENDING_DEVICES: usize = 32;
const MAX_PAIRED_DEVICES: usize = 32;

fn valid_data_sdp(sdp: &str) -> bool {
    if sdp.len() > 32_768 || !sdp.starts_with("v=0") || sdp.contains('\0') {
        return false;
    }
    let mut media = sdp.split(['\r', '\n']).map(str::trim).filter(|line| line.starts_with("m="));
    media.next().is_some_and(|line| line.starts_with("m=application ") && line.contains("SCTP"))
        && media.next().is_none()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct E2eEnvelope {
    pub iv_b64: String,
    pub ciphertext_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingRequestResponse {
    pub pending_id: String,
    pub verification_code: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinUnlockResult {
    pub unlocked: bool,
    pub user: UserDto,
    pub session_expires_in_secs: u64,
}

// One bounded, ephemeral signaling exchange per unlocked device. Removing the
// device or dropping the session immediately invalidates its channel binding.
struct PeerExchange {
    id: String,
    offer: String,
    reply: Option<tokio::sync::oneshot::Sender<String>>,
}

struct PairedDeviceInternal {
    peer: Option<PeerExchange>,
    pending_id: String,
    device_id: String,
    device_name: String,
    remote_ip: String,
    device_token: String,
    approved_at: DateTime<Utc>,
    approved_by: String,
    pin_unlocked: bool,
    last_seen_at: DateTime<Utc>,
    synced_ops_count: u64,
    e2e_encrypted: bool,
    active_user: UserDto,
}

struct ActiveMobileSession {
    session_id: String,
    ephemeral_slug: String,
    host_user: UserDto,
    hmac_secret: [u8; 32],
    aes_key: [u8; 32],
    proxy_mode: String,
    proxy_handle: ProxyTunnelHandle,
    route_ready: bool,
    route_error: Option<String>,
    initial_window_started: bool,
    pairing_open: bool,
    pairing_page_requested: bool,
    pairing_nonce: String,
    pairing_expires_at: DateTime<Utc>,
    nonce_burned: bool,
    require_pin: bool,
    wipe_cache_on_end: bool,
    allow_multiple_devices: bool,
    idle_timeout_minutes: u64,
    started_at: DateTime<Utc>,
    last_activity_at: DateTime<Utc>,
    pending_devices: Vec<PendingPairingDeviceDto>,
    rejected_pending_ids: HashSet<String>,
    paired_devices: HashMap<String, PairedDeviceInternal>, // keyed by device_id
    failed_pin_attempts: u32,
    watchdog_shutdown_tx: Option<watch::Sender<bool>>,
}

impl Drop for ActiveMobileSession {
    fn drop(&mut self) {
        if let Some(tx) = self.watchdog_shutdown_tx.take() {
            let _ = tx.send(true);
        }
        self.proxy_handle.shutdown();
        // Zero sensitive key material on drop
        self.hmac_secret.fill(0);
        self.aes_key.fill(0);
    }
}

impl ActiveMobileSession {
    fn idle_seconds_remaining(&self, now: DateTime<Utc>) -> u64 {
        let timeout_secs = (self.idle_timeout_minutes * 60) as i64;
        let elapsed = (now - self.last_activity_at).num_seconds().max(0);
        (timeout_secs - elapsed).max(0) as u64
    }

    fn is_idle_expired(&self, now: DateTime<Utc>) -> bool {
        self.idle_seconds_remaining(now) == 0
    }

    fn compute_pairing_signature(&self, nonce: &str, exp_unix: i64) -> String {
        let msg = format!("{}|{}|{}", self.ephemeral_slug, nonce, exp_unix);
        let mut mac = <HmacSha256 as Mac>::new_from_slice(&self.hmac_secret)
            .expect("HMAC accepts 32-byte key");
        mac.update(msg.as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }

    fn validate_pairing_token(&self, pairing_token: &str, now: DateTime<Utc>) -> AppResult<()> {
        if self.is_idle_expired(now) {
            return Err(AppError::Unauthorized);
        }
        if !self.pairing_open || self.nonce_burned {
            return Err(AppError::Forbidden(
                "Pairing QR has already been used or pairing window is closed".to_string(),
            ));
        }
        if now > self.pairing_expires_at {
            return Err(AppError::Forbidden(
                "Pairing QR has expired (120-second window elapsed)".to_string(),
            ));
        }

        // Parse "{nonce}.{exp_unix}.{sig_hex}"
        let parts: Vec<&str> = pairing_token.trim().split('.').collect();
        if parts.len() != 3 {
            return Err(AppError::Forbidden("Malformed pairing token".to_string()));
        }
        let (nonce, exp_str, sig_hex) = (parts[0], parts[1], parts[2]);
        let exp_unix: i64 = exp_str
            .parse()
            .map_err(|_| AppError::Forbidden("Invalid pairing token expiry".to_string()))?;

        if nonce != self.pairing_nonce || exp_unix != self.pairing_expires_at.timestamp() {
            return Err(AppError::Forbidden(
                "Pairing nonce mismatch or superseded".to_string(),
            ));
        }
        if now.timestamp() > exp_unix {
            return Err(AppError::Forbidden("Pairing token expired".to_string()));
        }

        let provided_sig = hex::decode(sig_hex)
            .map_err(|_| AppError::Forbidden("Invalid pairing signature hex".to_string()))?;
        let msg = format!("{}|{}|{}", self.ephemeral_slug, nonce, exp_unix);
        let mut mac =
            <HmacSha256 as Mac>::new_from_slice(&self.hmac_secret).expect("HMAC accepts 32-byte key");
        mac.update(msg.as_bytes());
        mac.verify_slice(&provided_sig).map_err(|_| {
            AppError::Forbidden("Invalid HMAC-SHA256 pairing signature".to_string())
        })?;
        Ok(())
    }

    fn build_pairing_url_and_qr(&self) -> (Option<String>, Option<String>) {
        if !self.pairing_open || self.nonce_burned {
            return (None, None);
        }
        let Some(base) = self.proxy_handle.public_url() else {
            return (None, None);
        };
        let exp_unix = self.pairing_expires_at.timestamp();
        let sig_hex = self.compute_pairing_signature(&self.pairing_nonce, exp_unix);
        let key_b64 = URL_SAFE_NO_PAD.encode(self.aes_key);
        let url = format!(
            "{}/s/{}/mobile?pair={}.{}.{}#k={}",
            base.trim_end_matches('/'),
            self.ephemeral_slug,
            self.pairing_nonce,
            exp_unix,
            sig_hex,
            key_b64
        );
        let qr = generate_pairing_qr_svg(&url).ok();
        (Some(url), qr)
    }

    fn to_status_dto(&self) -> MobileSessionStatusDto {
        let now = Utc::now();
        let ready = self.proxy_handle.is_connected() && self.route_ready;
        let pairing_still_valid =
            ready && self.pairing_open && !self.nonce_burned && now <= self.pairing_expires_at;
        let (pairing_url, pairing_qr_svg) = if pairing_still_valid {
            self.build_pairing_url_and_qr()
        } else {
            (None, None)
        };

        let paired_devices: Vec<PairedMobileDeviceDto> = self
            .paired_devices
            .values()
            .map(|d| PairedMobileDeviceDto {
                device_id: d.device_id.clone(),
                device_name: d.device_name.clone(),
                remote_ip: d.remote_ip.clone(),
                approved_at: d.approved_at.to_rfc3339(),
                approved_by: d.approved_by.clone(),
                pin_unlocked: d.pin_unlocked,
                last_seen_at: d.last_seen_at.to_rfc3339(),
                synced_ops_count: d.synced_ops_count,
                e2e_encrypted: d.e2e_encrypted,
                peer_id: d.peer.as_ref().map(|p| p.id.clone()),
                peer_offer: d.peer.as_ref().and_then(|p| {
                    p.reply.as_ref().filter(|tx| !tx.is_closed()).map(|_| p.offer.clone())
                }),
            })
            .collect();

        MobileSessionStatusDto {
            active: true,
            session_id: Some(self.session_id.clone()),
            ephemeral_slug: Some(self.ephemeral_slug.clone()),
            host_user_name: Some(full_name(&self.host_user)),
            proxy_mode: self.proxy_mode.clone(),
            proxy_connected: ready,
            proxy_public_url: self.proxy_handle.public_url(),
            proxy_error: self
                .proxy_handle
                .last_error()
                .or_else(|| self.route_error.clone()),
            allow_multiple_devices: self.allow_multiple_devices,
            pairing_open: pairing_still_valid,
            pairing_page_requested: self.pairing_page_requested,
            pairing_url,
            pairing_qr_svg,
            pairing_expires_at: if pairing_still_valid {
                Some(self.pairing_expires_at.to_rfc3339())
            } else {
                None
            },
            require_pin: self.require_pin,
            wipe_cache_on_end: self.wipe_cache_on_end,
            idle_timeout_minutes: self.idle_timeout_minutes,
            idle_seconds_remaining: self.idle_seconds_remaining(now),
            started_at: Some(self.started_at.to_rfc3339()),
            last_activity_at: Some(self.last_activity_at.to_rfc3339()),
            pending_devices: self.pending_devices.clone(),
            paired_devices,
            failed_pin_attempts: self.failed_pin_attempts,
        }
    }
}

pub struct MobileSessionManager {
    inner: RwLock<Option<ActiveMobileSession>>,
}

impl Default for MobileSessionManager {
    fn default() -> Self {
        Self::new()
    }
}

fn proxy_origin(input: Option<&str>) -> AppResult<String> {
    let invalid = || {
        AppError::Validation(
        "Enter the HTTPS origin reachable from the phone, without a path, credentials, query or fragment.".into()
    )
    };
    let mut url = reqwest::Url::parse(input.unwrap_or_default().trim()).map_err(|_| invalid())?;
    if url.scheme() == "wss" {
        url.set_scheme("https").map_err(|_| invalid())?;
    }
    let host = url.host_str().ok_or_else(invalid)?;
    if host.eq_ignore_ascii_case("localhost")
        || host.ends_with(".localhost")
        || host
            .trim_matches(&['[', ']'][..])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
    {
        return Err(AppError::Validation("A phone cannot reach this desktop using a loopback address. Use a reachable HTTPS hostname.".into()));
    }
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    Ok(url.origin().ascii_serialization())
}

// Probe the actual mobile shell and its entry point without sending or consuming a pairing token.
pub async fn check_mobile_route(base: &str, slug: &str) -> Result<(), String> {
    let mut builder = reqwest::Client::builder();
    if base.starts_with("http://") {
        // A direct listener must be checked locally, including on PCs that
        // send ordinary browser traffic through a corporate proxy.
        builder = builder.no_proxy();
    }
    let client = builder
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(6))
        .build()
        .map_err(|_| "Cannot initialize connection check.")?;
    let root = format!("{base}/s/{slug}");
    let response = client
        .get(format!("{root}/mobile"))
        .send()
        .await
        .map_err(|_| "Cannot reach mobile page. Check DNS, certificate and proxy forwarding.")?;
    if !response.status().is_success() {
        return Err(format!(
            "Mobile page returned HTTP {}. Check forwarding for /s/*.",
            response.status()
        ));
    }
    let html = response
        .text()
        .await
        .map_err(|_| "Cannot read mobile page.")?;
    let script = html
        .split("src=\"./assets/")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .filter(|s| {
            s.ends_with(".js")
                && !s.contains('/')
                && !s.contains("..")
                && html.contains("mobile-root")
        })
        .ok_or(
            "Expected the mobile app. Check for a proxy sign-in page or a missing frontend build.",
        )?;
    let asset = client
        .head(format!("{root}/assets/{script}"))
        .send()
        .await
        .map_err(|_| "Cannot reach the mobile script. Check /s/* forwarding.")?;
    if !asset.status().is_success()
        || !asset
            .headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .is_some_and(|s| s.contains("javascript"))
    {
        return Err(
            "Mobile script unavailable. Forward /s/* including assets and API requests.".into(),
        );
    }
    Ok(())
}

impl MobileSessionManager {
    pub fn shutdown_receiver(&self, id: Option<&str>) -> AppResult<watch::Receiver<bool>> {
        self.inner
            .read()
            .as_ref()
            .filter(|s| Some(s.session_id.as_str()) == id)
            .and_then(|s| s.watchdog_shutdown_tx.as_ref())
            .map(|tx| tx.subscribe())
            .ok_or_else(|| AppError::Conflict("Mobile session already closed".into()))
    }

    pub fn check_direct_listener(self: &Arc<Self>, id: Option<&str>) -> AppResult<MobileSessionStatusDto> {
        let shutdown = self.shutdown_receiver(id)?;
        let mut guard = self.inner.write();
        let s = guard.as_mut().filter(|s| s.proxy_mode == "direct_lan"
            && Some(s.session_id.as_str()) == id).ok_or(AppError::Unauthorized)?;
        s.route_ready = false;
        s.initial_window_started = false;
        self.monitor_route(s.session_id.clone(), shutdown);
        Ok(s.to_status_dto())
    }

    fn monitor_route(self: &Arc<Self>, id: String, mut shutdown: watch::Receiver<bool>) {
        let manager = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut delay = Duration::from_millis(250);
            loop {
                tokio::select! {
                    _ = shutdown.changed() => break,
                    _ = tokio::time::sleep(delay) => {}
                }
                let Some(mgr) = manager.upgrade() else { break };
                delay = Duration::from_secs(4);
                let (base, slug) = {
                    let mut guard = mgr.inner.write();
                    let Some(s) = guard.as_mut().filter(|s| s.session_id == id) else {
                        break;
                    };
                    if !s.proxy_handle.is_connected() {
                        s.route_ready = false;
                        continue;
                    }
                    let Some(base) = s.proxy_handle.public_url() else {
                        continue;
                    };
                    (base, s.ephemeral_slug.clone())
                };
                let result = tokio::select! {
                    _ = shutdown.changed() => break,
                    result = check_mobile_route(&base, &slug) => result,
                };
                let mut guard = mgr.inner.write();
                let Some(s) = guard.as_mut().filter(|s| s.session_id == id) else {
                    break;
                };
                s.route_error = result.err().map(|message| {
                    if s.proxy_mode == "direct_lan" {
                        format!("This PC could not load its own mobile page at {base}. Check the selected network address and app installation.")
                    } else { message }
                });
                s.route_ready = s.route_error.is_none() && s.proxy_handle.is_connected();
                if s.route_ready {
                    if !s.initial_window_started {
                        s.initial_window_started = true;
                        s.pairing_expires_at =
                            Utc::now() + ChronoDuration::seconds(PAIRING_QR_TTL_SECS);
                    }
                    delay = Duration::from_secs(30);
                }
            }
        });
    }

    pub fn new() -> Self {
        Self {
            inner: RwLock::new(None),
        }
    }

    pub fn closed_status() -> MobileSessionStatusDto {
        MobileSessionStatusDto {
            active: false,
            session_id: None,
            ephemeral_slug: None,
            host_user_name: None,
            proxy_mode: "direct_lan".to_string(),
            proxy_connected: false,
            proxy_public_url: None,
            proxy_error: None,
            allow_multiple_devices: false,
            pairing_open: false,
            pairing_page_requested: false,
            pairing_url: None,
            pairing_qr_svg: None,
            pairing_expires_at: None,
            require_pin: true,
            wipe_cache_on_end: true,
            idle_timeout_minutes: 60,
            idle_seconds_remaining: 0,
            started_at: None,
            last_activity_at: None,
            pending_devices: Vec::new(),
            paired_devices: Vec::new(),
            failed_pin_attempts: 0,
        }
    }

    pub fn get_status(&self) -> MobileSessionStatusDto {
        let guard = self.inner.read();
        match guard.as_ref() {
            Some(s) if !s.is_idle_expired(Utc::now()) => s.to_status_dto(),
            _ => Self::closed_status(),
        }
    }

    pub fn is_slug_active(&self, slug: &str) -> bool {
        let guard = self.inner.read();
        match guard.as_ref() {
            Some(s) => s.ephemeral_slug == slug && !s.is_idle_expired(Utc::now()),
            None => false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn start_session(
        self: &Arc<Self>,
        pool: DbPool,
        actor: &UserDto,
        workstation_id: &str,
        lan_port: u16,
        local_ips: &[String],
        req: StartMobileSessionRequest,
    ) -> AppResult<MobileSessionStatusDto> {
        require_permission(actor, Permission::CustodyOperations)?;

        let idle_mins = if req.idle_timeout_minutes == 0 {
            60
        } else {
            req.idle_timeout_minutes
        };
        if !(5..=480).contains(&idle_mins) {
            return Err(AppError::Validation(
                "idle_timeout_minutes must be between 5 and 480 minutes".to_string(),
            ));
        }

        let proxy_mode = req.proxy_mode.trim().to_lowercase();
        if proxy_mode == "cloudflared" && !cfg!(debug_assertions) {
            return Err(AppError::Validation(
                "Quick Tunnel is only available in development builds.".into(),
            ));
        }
        if !matches!(
            proxy_mode.as_str(),
            "direct_lan" | "relay_ws" | "cloudflared" | "custom_proxy_url" | "tailscale"
        ) {
            return Err(AppError::Validation(format!(
                "Invalid proxy_mode '{proxy_mode}'"
            )));
        }

        if req.require_pin && !get_user_by_id(&*pool.get()?, &actor.id)?.has_pin {
            return Err(AppError::Validation(
                "Set a Quick PIN in your user settings before starting PIN pairing.".into(),
            ));
        }
        if self.get_status().active {
            return Err(AppError::Conflict(
                "End the active mobile session before starting another.".into(),
            ));
        }

        let mut slug_bytes = [0u8; 16];
        let mut hmac_secret = [0u8; 32];
        let mut aes_key = [0u8; 32];
        let mut nonce_bytes = [0u8; 16];
        rand::rngs::OsRng.fill_bytes(&mut slug_bytes);
        rand::rngs::OsRng.fill_bytes(&mut hmac_secret);
        rand::rngs::OsRng.fill_bytes(&mut aes_key);
        rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);

        let session_id = Uuid::new_v4().to_string();
        let ephemeral_slug = hex::encode(slug_bytes);
        let pairing_nonce = hex::encode(nonce_bytes);
        let now = Utc::now();
        let pairing_expires_at = now + ChronoDuration::seconds(PAIRING_QR_TTL_SECS);

        // Initialize pluggable reverse proxy tunnel
        let proxy_handle = match proxy_mode.as_str() {
            "direct_lan" => {
                let ip = local_ips.first().ok_or_else(|| {
                    AppError::Validation(
                        "No LAN address found. Connect to Wi-Fi or Ethernet and refresh.".into(),
                    )
                })?;
                ProxyTunnelHandle::static_handle(
                    Some(format!("http://{ip}:{lan_port}")),
                    true,
                    None,
                )
            }
            "custom_proxy_url" => ProxyTunnelHandle::static_handle(
                Some(proxy_origin(req.proxy_url.as_deref())?),
                true,
                None,
            ),
            "relay_ws" => start_relay_ws_tunnel(
                &proxy_origin(req.proxy_url.as_deref())?,
                ephemeral_slug.clone(),
                req.relay_secret.clone(),
                lan_port,
            ),
            "cloudflared" => start_cloudflared_tunnel(lan_port).await,
            "tailscale" => super::proxy_tunnel::start_private_serve(lan_port)
                .await.map_err(AppError::Validation)?,
            _ => unreachable!(),
        };

        if proxy_mode == "cloudflared" && proxy_handle.public_url().is_none() {
            if let Some(error) = proxy_handle
                .last_error()
                .filter(|e| !e.starts_with("Timed out"))
            {
                return Err(AppError::Validation(error));
            }
        }

        let (watchdog_tx, mut watchdog_rx) = watch::channel(false);

        let session = ActiveMobileSession {
            session_id: session_id.clone(),
            ephemeral_slug: ephemeral_slug.clone(),
            host_user: actor.clone(),
            hmac_secret,
            aes_key,
            proxy_mode: proxy_mode.clone(),
            proxy_handle,
            route_ready: proxy_mode == "direct_lan",
            route_error: None,
            initial_window_started: proxy_mode == "direct_lan",
            pairing_open: true,
            pairing_nonce,
            pairing_page_requested: false,
            pairing_expires_at,
            nonce_burned: false,
            require_pin: req.require_pin,
            wipe_cache_on_end: req.wipe_cache_on_end,
            allow_multiple_devices: req.allow_multiple_devices,
            idle_timeout_minutes: idle_mins,
            started_at: now,
            last_activity_at: now,
            pending_devices: Vec::new(),
            rejected_pending_ids: HashSet::new(),
            paired_devices: HashMap::new(),
            failed_pin_attempts: 0,
            watchdog_shutdown_tx: Some(watchdog_tx),
        };

        let dto = session.to_status_dto();
        let mut guard = self.inner.write();
        if guard
            .as_ref()
            .is_some_and(|s| !s.is_idle_expired(Utc::now()))
        {
            return Err(AppError::Conflict(
                "A mobile session is already active.".into(),
            ));
        }
        // Write MOBILE_SESSION_STARTED audit entry
        {
            let mut conn = pool.get()?;
            let tx = begin_immediate(&mut conn)?;
            let actor_name = full_name(actor);
            append_audit_entry(
                &tx,
                AuditWriteParams {
                    actor_user_id: &actor.id,
                    actor_name: &actor_name,
                    actor_auth_mode: &actor.auth_source,
                    signature_hash: None,
                    site_id: actor.default_site_id.as_deref(),
                    action_type: "MOBILE_SESSION_STARTED",
                    entity_type: "mobile_session",
                    entity_id: &session_id,
                    batch_id: None,
                    summary: &format!(
                        "Started time-boxed mobile inventory session (slug: {}..., mode: {}, idle timeout: {}m, PIN: {})",
                        &ephemeral_slug[..8],
                        proxy_mode,
                        idle_mins,
                        req.require_pin
                    ),
                    before_json: None,
                    after_json: Some(
                        json!({
                            "session_id": session_id,
                            "proxy_mode": proxy_mode,
                            "idle_timeout_minutes": idle_mins,
                            "require_pin": req.require_pin,
                            "wipe_cache_on_end": req.wipe_cache_on_end,
                            "allow_multiple_devices": req.allow_multiple_devices,
                        })
                        .to_string(),
                    ),
                    reason_notes: None,
                    workstation_id,
                },
            )?;
            tx.commit()?;
        }

        *guard = Some(session);
        drop(guard);
        if proxy_mode != "direct_lan" {
            self.monitor_route(session_id.clone(), watchdog_rx.clone());
        }

        // Spawn lightweight 15-second idle timeout watchdog
        let mgr_weak = Arc::downgrade(self);
        let wd_pool = pool.clone();
        let wd_ws = workstation_id.to_string();
        let expected_session_id = session_id;
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(15));
            ticker.tick().await;
            loop {
                tokio::select! {
                    _ = watchdog_rx.changed() => {
                        if *watchdog_rx.borrow() {
                            break;
                        }
                    }
                    _ = ticker.tick() => {
                        let Some(mgr) = mgr_weak.upgrade() else {
                            break;
                        };
                        let should_expire = {
                            let guard = mgr.inner.read();
                            match guard.as_ref() {
                                Some(s) if s.session_id == expected_session_id => {
                                    s.is_idle_expired(Utc::now())
                                }
                                _ => {
                                    // Session already ended or replaced
                                    break;
                                }
                            }
                        };
                        if should_expire {
                            let _ = mgr.expire_session_for_idle(&wd_pool, &wd_ws);
                            break;
                        }
                    }
                }
            }
        });

        Ok(dto)
    }

    pub fn regenerate_pairing_qr(
        &self,
        conn: &mut Connection,
        actor: &UserDto,
        workstation_id: &str,
    ) -> AppResult<MobileSessionStatusDto> {
        require_permission(actor, Permission::CustodyOperations)?;
        let (session_id, dto) = {
            let mut guard = self.inner.write();
            let s = guard.as_mut().ok_or_else(|| {
                AppError::Conflict("No active mobile inventory session".to_string())
            })?;
            if !s.route_ready || !s.proxy_handle.is_connected() || s.is_idle_expired(Utc::now()) {
                return Err(AppError::Conflict(
                    "Wait for a working mobile connection before generating a code.".into(),
                ));
            }
            if !s.allow_multiple_devices && !s.paired_devices.is_empty() {
                return Err(AppError::Conflict(
                    "Revoke the existing device before pairing another.".into(),
                ));
            }
            let mut nonce_bytes = [0u8; 16];
            rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
            let now = Utc::now();
            s.pairing_nonce = hex::encode(nonce_bytes);
            s.pairing_page_requested = false;
            s.pairing_expires_at = now + ChronoDuration::seconds(PAIRING_QR_TTL_SECS);
            s.nonce_burned = false;
            s.pairing_open = true;
            s.last_activity_at = now;
            (s.session_id.clone(), s.to_status_dto())
        };

        let tx = begin_immediate(conn)?;
        let actor_name = full_name(actor);
        append_audit_entry(
            &tx,
            AuditWriteParams {
                actor_user_id: &actor.id,
                actor_name: &actor_name,
                actor_auth_mode: &actor.auth_source,
                signature_hash: None,
                site_id: actor.default_site_id.as_deref(),
                action_type: "MOBILE_PAIRING_QR_REGENERATED",
                entity_type: "mobile_session",
                entity_id: &session_id,
                batch_id: None,
                summary: "Generated fresh 120-second one-time HMAC-signed pairing QR code",
                before_json: None,
                after_json: None,
                reason_notes: None,
                workstation_id,
            },
        )?;
        tx.commit()?;
        Ok(dto)
    }

    // A link preview can fetch the page too. This only records reachability.
    // Never consume the QR, approve the device or extend the idle timer on GET.
    pub fn note_pairing_page_request(&self, slug: &str, token: &str) {
        let mut guard = self.inner.write();
        if let Some(s) = guard.as_mut().filter(|s| s.ephemeral_slug == slug) {
            if !s.pairing_page_requested && s.validate_pairing_token(token, Utc::now()).is_ok() {
                s.pairing_page_requested = true;
            }
        }
    }

    pub fn request_pairing(
        &self,
        slug: &str,
        pairing_token: &str,
        device_id: String,
        device_name: String,
        remote_ip: String,
        user_agent: String,
    ) -> AppResult<PairingRequestResponse> {
        let mut guard = self.inner.write();
        let s = guard
            .as_mut()
            .filter(|s| s.ephemeral_slug == slug)
            .ok_or_else(|| AppError::NotFound("Mobile session not found".to_string()))?;

        let now = Utc::now();
        s.validate_pairing_token(pairing_token, now)?;

        // Burn nonce immediately — strictly single-use!
        s.nonce_burned = true;
        s.last_activity_at = now;

        // Compute 6-digit visual SAS code
        let mut hasher = Sha256::new();
        hasher.update(s.hmac_secret);
        hasher.update(device_id.as_bytes());
        hasher.update(s.pairing_nonce.as_bytes());
        let digest = hasher.finalize();
        let num = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
        let verification_code = format!("{:03}-{:03}", num / 1000, num % 1000);

        let pending_id = Uuid::new_v4().to_string();
        if s.pending_devices.len() >= MAX_PENDING_DEVICES {
            s.pending_devices.remove(0);
        }
        s.pending_devices.push(PendingPairingDeviceDto {
            pending_id: pending_id.clone(),
            device_id,
            device_name: if device_name.trim().is_empty() {
                "Mobile Device".to_string()
            } else {
                device_name.trim().to_string()
            },
            remote_ip,
            user_agent,
            verification_code: verification_code.clone(),
            requested_at: now.to_rfc3339(),
        });

        Ok(PairingRequestResponse {
            pending_id,
            verification_code,
            status: "pending_approval".to_string(),
        })
    }

    pub fn check_pairing_status(
        &self,
        slug: &str,
        pending_id: &str,
        device_id: &str,
    ) -> AppResult<Value> {
        let guard = self.inner.read();
        let s = guard
            .as_ref()
            .filter(|s| s.ephemeral_slug == slug)
            .ok_or_else(|| AppError::NotFound("Mobile session not found".to_string()))?;

        let now = Utc::now();
        if s.is_idle_expired(now) {
            return Ok(json!({ "status": "expired" }));
        }

        if let Some(paired) = s
            .paired_devices
            .values()
            .find(|d| d.pending_id == pending_id && d.device_id == device_id)
        {
            return Ok(json!({
                "status": "approved",
                "device_token": paired.device_token,
                "require_pin": s.require_pin,
                "pin_unlocked": paired.pin_unlocked,
                "host_user_name": full_name(&s.host_user),
                "wipe_cache_on_end": s.wipe_cache_on_end,
                "idle_seconds_remaining": s.idle_seconds_remaining(now),
            }));
        }

        if let Some(pend) = s
            .pending_devices
            .iter()
            .find(|p| p.pending_id == pending_id && p.device_id == device_id)
        {
            return Ok(json!({
                "status": "pending_approval",
                "verification_code": pend.verification_code,
            }));
        }

        if s.rejected_pending_ids.contains(pending_id) {
            return Ok(json!({ "status": "rejected" }));
        }

        Ok(json!({ "status": "expired" }))
    }

    pub fn approve_pairing(
        &self,
        conn: &mut Connection,
        actor: &UserDto,
        workstation_id: &str,
        pending_id: &str,
    ) -> AppResult<MobileSessionStatusDto> {
        require_permission(actor, Permission::CustodyOperations)?;
        let actor_name = full_name(actor);

        let (session_id, dev_id, dev_name, remote_ip, dto) = {
            let mut guard = self.inner.write();
            let s = guard.as_mut().ok_or_else(|| {
                AppError::Conflict("No active mobile inventory session".to_string())
            })?;
            let idx = s
                .pending_devices
                .iter()
                .position(|p| p.pending_id == pending_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Pending pairing request '{pending_id}' not found"))
                })?;
            if !s.allow_multiple_devices && !s.paired_devices.is_empty() {
                return Err(AppError::Conflict(
                    "Revoke the existing device before approving another.".into(),
                ));
            }
            let pend = s.pending_devices.remove(idx);

            if s.paired_devices.len() >= MAX_PAIRED_DEVICES {
                return Err(AppError::Validation(
                    "Maximum paired mobile devices limit (32) reached".to_string(),
                ));
            }

            let mut token_bytes = [0u8; 32];
            rand::rngs::OsRng.fill_bytes(&mut token_bytes);
            let device_token = hex::encode(token_bytes);
            let now = Utc::now();

            s.paired_devices.insert(
                pend.device_id.clone(),
                PairedDeviceInternal {
                    peer: None,
                    pending_id: pend.pending_id,
                    device_id: pend.device_id.clone(),
                    device_name: pend.device_name.clone(),
                    remote_ip: pend.remote_ip.clone(),
                    device_token,
                    approved_at: now,
                    approved_by: actor_name.clone(),
                    pin_unlocked: !s.require_pin,
                    last_seen_at: now,
                    synced_ops_count: 0,
                    e2e_encrypted: false,
                    active_user: s.host_user.clone(),
                },
            );

            if !s.allow_multiple_devices {
                s.pairing_open = false;
            }
            s.last_activity_at = now;
            (
                s.session_id.clone(),
                pend.device_id,
                pend.device_name,
                pend.remote_ip,
                s.to_status_dto(),
            )
        };

        let tx = begin_immediate(conn)?;
        append_audit_entry(
            &tx,
            AuditWriteParams {
                actor_user_id: &actor.id,
                actor_name: &actor_name,
                actor_auth_mode: &actor.auth_source,
                signature_hash: None,
                site_id: actor.default_site_id.as_deref(),
                action_type: "MOBILE_DEVICE_PAIRED",
                entity_type: "mobile_session",
                entity_id: &session_id,
                batch_id: None,
                summary: &format!(
                    "Approved & whitelisted mobile device '{}' ({}) from {}",
                    dev_name, dev_id, remote_ip
                ),
                before_json: None,
                after_json: Some(
                    json!({
                        "device_id": dev_id,
                        "device_name": dev_name,
                        "remote_ip": remote_ip,
                    })
                    .to_string(),
                ),
                reason_notes: None,
                workstation_id,
            },
        )?;
        tx.commit()?;
        Ok(dto)
    }

    pub fn reject_pairing(
        &self,
        conn: &mut Connection,
        actor: &UserDto,
        workstation_id: &str,
        pending_id: &str,
    ) -> AppResult<MobileSessionStatusDto> {
        require_permission(actor, Permission::CustodyOperations)?;
        let (session_id, dev_name, dto) = {
            let mut guard = self.inner.write();
            let s = guard.as_mut().ok_or_else(|| {
                AppError::Conflict("No active mobile inventory session".to_string())
            })?;
            let idx = s
                .pending_devices
                .iter()
                .position(|p| p.pending_id == pending_id)
                .ok_or_else(|| {
                    AppError::NotFound(format!("Pending pairing request '{pending_id}' not found"))
                })?;
            let pend = s.pending_devices.remove(idx);
            s.rejected_pending_ids.insert(pend.pending_id);
            (s.session_id.clone(), pend.device_name, s.to_status_dto())
        };

        let tx = begin_immediate(conn)?;
        let actor_name = full_name(actor);
        append_audit_entry(
            &tx,
            AuditWriteParams {
                actor_user_id: &actor.id,
                actor_name: &actor_name,
                actor_auth_mode: &actor.auth_source,
                signature_hash: None,
                site_id: actor.default_site_id.as_deref(),
                action_type: "MOBILE_DEVICE_REJECTED",
                entity_type: "mobile_session",
                entity_id: &session_id,
                batch_id: None,
                summary: &format!("Rejected pairing request from mobile device '{}'", dev_name),
                before_json: None,
                after_json: None,
                reason_notes: None,
                workstation_id,
            },
        )?;
        tx.commit()?;
        Ok(dto)
    }

    pub fn revoke_device(
        &self,
        conn: &mut Connection,
        actor: &UserDto,
        workstation_id: &str,
        device_id: &str,
    ) -> AppResult<MobileSessionStatusDto> {
        require_permission(actor, Permission::CustodyOperations)?;
        let (session_id, dev_name, dto) = {
            let mut guard = self.inner.write();
            let s = guard.as_mut().ok_or_else(|| {
                AppError::Conflict("No active mobile inventory session".to_string())
            })?;
            let removed = s.paired_devices.remove(device_id).ok_or_else(|| {
                AppError::NotFound(format!("Paired device '{device_id}' not found"))
            })?;
            (s.session_id.clone(), removed.device_name, s.to_status_dto())
        };

        let tx = begin_immediate(conn)?;
        let actor_name = full_name(actor);
        append_audit_entry(
            &tx,
            AuditWriteParams {
                actor_user_id: &actor.id,
                actor_name: &actor_name,
                actor_auth_mode: &actor.auth_source,
                signature_hash: None,
                site_id: actor.default_site_id.as_deref(),
                action_type: "MOBILE_DEVICE_REVOKED",
                entity_type: "mobile_session",
                entity_id: &session_id,
                batch_id: None,
                summary: &format!(
                    "Revoked mobile device '{}' ({}) immediately",
                    dev_name, device_id
                ),
                before_json: None,
                after_json: None,
                reason_notes: None,
                workstation_id,
            },
        )?;
        tx.commit()?;
        Ok(dto)
    }

    pub fn verify_pin_unlock(
        &self,
        conn: &mut Connection,
        workstation_id: &str,
        slug: &str,
        device_token: &str,
        pin: &str,
    ) -> AppResult<PinUnlockResult> {
        // Validate slug & whitelisted token before hashing
        let host_user_id = {
            let guard = self.inner.read();
            let s = guard
                .as_ref()
                .filter(|s| s.ephemeral_slug == slug)
                .ok_or_else(|| AppError::NotFound("Mobile session not found".to_string()))?;
            if s.is_idle_expired(Utc::now()) {
                return Err(AppError::Unauthorized);
            }
            if !s
                .paired_devices
                .values()
                .any(|d| d.device_token == device_token)
            {
                return Err(AppError::Unauthorized);
            }
            s.host_user.id.clone()
        };

        // Only the signed-in custodian can unlock their session.
        let matched_user = if local::verify_user_pin(conn, &host_user_id, pin.trim())? {
            Some(get_user_by_id(conn, &host_user_id)?)
        } else {
            None
        };

        if let Some(user) = matched_user {
            let mut guard = self.inner.write();
            let s = guard
                .as_mut()
                .filter(|s| s.ephemeral_slug == slug)
                .ok_or_else(|| AppError::NotFound("Mobile session not found".to_string()))?;
            let dev = s
                .paired_devices
                .values_mut()
                .find(|d| d.device_token == device_token)
                .ok_or(AppError::Unauthorized)?;
            let now = Utc::now();
            dev.pin_unlocked = true;
            dev.last_seen_at = now;
            dev.active_user = user.clone();
            s.last_activity_at = now;
            s.failed_pin_attempts = 0;
            let remaining = s.idle_seconds_remaining(now);
            return Ok(PinUnlockResult {
                unlocked: true,
                user,
                session_expires_in_secs: remaining,
            });
        }

        // Failed PIN attempt — check lockout threshold (5 failures kills entire session!)
        let lockout_info: Option<(String, UserDto)> = {
            let mut guard = self.inner.write();
            if let Some(s) = guard.as_mut().filter(|s| s.ephemeral_slug == slug) {
                s.failed_pin_attempts += 1;
                if s.failed_pin_attempts >= MAX_FAILED_PIN_ATTEMPTS {
                    let terminated = guard.take().unwrap();
                    Some((terminated.session_id.clone(), terminated.host_user.clone()))
                } else {
                    let remaining = MAX_FAILED_PIN_ATTEMPTS - s.failed_pin_attempts;
                    return Err(AppError::Forbidden(format!(
                        "Invalid PIN ({remaining} attempt(s) remaining before session lockout)"
                    )));
                }
            } else {
                return Err(AppError::NotFound("Mobile session not found".to_string()));
            }
        };

        if let Some((session_id, host_user)) = lockout_info {
            let tx = begin_immediate(conn)?;
            let host_name = full_name(&host_user);
            append_audit_entry(
                &tx,
                AuditWriteParams {
                    actor_user_id: &host_user.id,
                    actor_name: &host_name,
                    actor_auth_mode: "mobile_security",
                    signature_hash: None,
                    site_id: host_user.default_site_id.as_deref(),
                    action_type: "MOBILE_SECURITY_LOCKOUT",
                    entity_type: "mobile_session",
                    entity_id: &session_id,
                    batch_id: None,
                    summary: "Terminated mobile inventory session immediately after 5 failed PIN attempts",
                    before_json: None,
                    after_json: Some(json!({"failed_pin_attempts": MAX_FAILED_PIN_ATTEMPTS}).to_string()),
                    reason_notes: Some("Automatic zero-trust PIN lockout"),
                    workstation_id,
                },
            )?;
            let notif_id = Uuid::now_v7().to_string();
            let now = Utc::now().to_rfc3339();
            tx.execute(
                "INSERT INTO notifications (id, user_id, severity, category, title, message, entity_type, entity_id, read, created_at)
                 VALUES (?1, ?2, 'critical', 'audit', 'Mobile Session Security Lockout',
                         'Mobile inventory session was terminated automatically after 5 failed PIN attempts.',
                         'mobile_session', ?3, 0, ?4)",
                params![notif_id, host_user.id, session_id, now],
            )?;
            tx.commit()?;
        }

        Err(AppError::Forbidden(
            "Security lockout: 5 failed PIN attempts — mobile session terminated immediately"
                .to_string(),
        ))
    }

    /// Validates whitelisted device bearer token, active slug, idle timer, and optional PIN unlock.
    /// Returns `(UserDto, device_id, idle_seconds_remaining, wipe_cache_on_end)`.
    pub fn authenticate_device(
        &self,
        slug: &str,
        bearer_token: &str,
        require_pin_unlocked: bool,
        mark_e2e: bool,
    ) -> AppResult<(UserDto, String, u64, bool)> {
        self.check_device(slug, bearer_token, require_pin_unlocked, mark_e2e, true)
    }

    pub async fn exchange_peer_offer(
        &self, slug: &str, token: &str, offer: String,
    ) -> AppResult<Value> {
        if !valid_data_sdp(&offer) {
            return Err(AppError::Validation("Expected a data-only WebRTC offer".into()));
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        {
            let mut guard = self.inner.write();
            let device = guard.as_mut()
                .filter(|s| s.ephemeral_slug == slug && !s.is_idle_expired(Utc::now()))
                .and_then(|s| s.paired_devices.values_mut()
                    .find(|d| d.device_token == token && d.pin_unlocked))
                .ok_or(AppError::Unauthorized)?;
            if device.peer.as_ref().and_then(|p| p.reply.as_ref()).is_some_and(|tx| !tx.is_closed()) {
                return Err(AppError::Conflict("Peer negotiation in progress".into()));
            }
            device.peer = Some(PeerExchange {
                id: Uuid::new_v4().to_string(), offer, reply: Some(tx),
            });
        }
        let answer = tokio::time::timeout(Duration::from_secs(12), rx).await
            .ok().and_then(Result::ok)
            .ok_or_else(|| AppError::Conflict("Peer negotiation unavailable".into()))?;
        Ok(json!({ "sdp": answer }))
    }

    pub fn answer_peer(&self, peer_id: &str, answer: String) -> AppResult<()> {
        if !valid_data_sdp(&answer) {
            return Err(AppError::Validation("Invalid WebRTC answer".into()));
        }
        let mut guard = self.inner.write();
        let peer = guard.as_mut()
            .filter(|s| !s.is_idle_expired(Utc::now()))
            .and_then(|s| s.paired_devices.values_mut().filter_map(|d| d.peer.as_mut())
                .find(|p| p.id == peer_id))
            .ok_or(AppError::Unauthorized)?;
        peer.offer = String::new();
        peer.reply.take().ok_or(AppError::Unauthorized)?
            .send(answer).map_err(|_| AppError::Unauthorized)
    }

    pub fn peer_slug(&self, peer_id: &str, token: &str) -> AppResult<String> {
        let guard = self.inner.read();
        let s = guard.as_ref().filter(|s| !s.is_idle_expired(Utc::now()))
            .ok_or(AppError::Unauthorized)?;
        if !s.paired_devices.values().any(|d| d.pin_unlocked && d.device_token == token
            && d.peer.as_ref().is_some_and(|p| p.id == peer_id && p.reply.is_none())) {
            return Err(AppError::Unauthorized);
        }
        Ok(s.ephemeral_slug.clone())
    }

    pub fn authenticate_ping(
        &self,
        slug: &str,
        bearer_token: &str,
        mark_e2e: bool,
    ) -> AppResult<(UserDto, String, u64, bool)> {
        self.check_device(slug, bearer_token, true, mark_e2e, false)
    }

    fn check_device(
        &self,
        slug: &str,
        bearer_token: &str,
        require_pin_unlocked: bool,
        mark_e2e: bool,
        refresh_idle: bool,
    ) -> AppResult<(UserDto, String, u64, bool)> {
        let mut guard = self.inner.write();
        let s = guard
            .as_mut()
            .filter(|s| s.ephemeral_slug == slug)
            .ok_or_else(|| AppError::NotFound("Mobile session not found".to_string()))?;

        let now = Utc::now();
        if s.is_idle_expired(now) {
            guard.take();
            return Err(AppError::Unauthorized);
        }

        let dev = s
            .paired_devices
            .values_mut()
            .find(|d| d.device_token == bearer_token)
            .ok_or(AppError::Unauthorized)?;

        if require_pin_unlocked && s.require_pin && !dev.pin_unlocked {
            return Err(AppError::Forbidden("PIN unlock required".to_string()));
        }

        dev.last_seen_at = now;
        if mark_e2e {
            dev.e2e_encrypted = true;
        }
        let user = dev.active_user.clone();
        let dev_id = dev.device_id.clone();
        let wipe = s.wipe_cache_on_end;
        if refresh_idle {
            s.last_activity_at = now;
        }
        let remaining = s.idle_seconds_remaining(now);

        Ok((user, dev_id, remaining, wipe))
    }

    pub fn record_device_synced_ops(&self, device_id: &str, count: u64) {
        if count == 0 {
            return;
        }
        let mut guard = self.inner.write();
        if let Some(s) = guard.as_mut() {
            if let Some(dev) = s.paired_devices.get_mut(device_id) {
                dev.synced_ops_count += count;
                dev.last_seen_at = Utc::now();
            }
            s.last_activity_at = Utc::now();
        }
    }

    pub fn decrypt_e2e_payload(&self, slug: &str, env: &E2eEnvelope) -> AppResult<Vec<u8>> {
        let aes_key = {
            let guard = self.inner.read();
            let s = guard
                .as_ref()
                .filter(|s| s.ephemeral_slug == slug && !s.is_idle_expired(Utc::now()))
                .ok_or_else(|| AppError::NotFound("Mobile session not found".to_string()))?;
            s.aes_key
        };

        let iv = B64
            .decode(env.iv_b64.trim())
            .map_err(|_| AppError::Validation("Invalid E2E iv_b64".to_string()))?;
        if iv.len() != 12 {
            return Err(AppError::Validation(
                "AES-256-GCM IV must be exactly 12 bytes".to_string(),
            ));
        }
        let ciphertext = B64
            .decode(env.ciphertext_b64.trim())
            .map_err(|_| AppError::Validation("Invalid E2E ciphertext_b64".to_string()))?;

        let cipher = Aes256Gcm::new_from_slice(&aes_key)
            .map_err(|_| AppError::Internal("Invalid AES-256 key".to_string()))?;
        let nonce = Nonce::from_slice(&iv);
        cipher
            .decrypt(
                nonce,
                Payload {
                    msg: &ciphertext,
                    aad: slug.as_bytes(),
                },
            )
            .map_err(|_| {
                AppError::Forbidden(
                    "AES-256-GCM decryption failed (invalid session key or tampered AAD)"
                        .to_string(),
                )
            })
    }

    pub fn encrypt_e2e_payload(&self, slug: &str, plaintext: &[u8]) -> AppResult<E2eEnvelope> {
        let aes_key = {
            let guard = self.inner.read();
            let s = guard
                .as_ref()
                .filter(|s| s.ephemeral_slug == slug)
                .ok_or_else(|| AppError::NotFound("Mobile session not found".to_string()))?;
            s.aes_key
        };

        let mut iv = [0u8; 12];
        rand::rngs::OsRng.fill_bytes(&mut iv);
        let cipher = Aes256Gcm::new_from_slice(&aes_key)
            .map_err(|_| AppError::Internal("Invalid AES-256 key".to_string()))?;
        let nonce = Nonce::from_slice(&iv);
        let ct = cipher
            .encrypt(
                nonce,
                Payload {
                    msg: plaintext,
                    aad: slug.as_bytes(),
                },
            )
            .map_err(|_| AppError::Internal("AES-256-GCM encryption failed".to_string()))?;

        Ok(E2eEnvelope {
            iv_b64: B64.encode(iv),
            ciphertext_b64: B64.encode(ct),
        })
    }

    pub fn end_session(
        &self,
        conn: &mut Connection,
        actor: Option<&UserDto>,
        workstation_id: &str,
        reason: Option<&str>,
    ) -> AppResult<MobileSessionStatusDto> {
        let removed = {
            let mut guard = self.inner.write();
            guard.take()
        };

        if let Some(ended) = removed {
            let audit_actor = actor.unwrap_or(&ended.host_user);
            let actor_name = full_name(audit_actor);
            let tx = begin_immediate(conn)?;
            append_audit_entry(
                &tx,
                AuditWriteParams {
                    actor_user_id: &audit_actor.id,
                    actor_name: &actor_name,
                    actor_auth_mode: &audit_actor.auth_source,
                    signature_hash: None,
                    site_id: audit_actor.default_site_id.as_deref(),
                    action_type: "MOBILE_SESSION_ENDED",
                    entity_type: "mobile_session",
                    entity_id: &ended.session_id,
                    batch_id: None,
                    summary: &format!(
                        "Ended mobile inventory session ({} device(s) revoked)",
                        ended.paired_devices.len()
                    ),
                    before_json: None,
                    after_json: Some(
                        json!({
                            "reason": reason.unwrap_or("manual_end"),
                            "paired_device_count": ended.paired_devices.len(),
                        })
                        .to_string(),
                    ),
                    reason_notes: reason,
                    workstation_id,
                },
            )?;
            tx.commit()?;
        }

        Ok(Self::closed_status())
    }

    pub fn expire_session_for_idle(&self, pool: &DbPool, workstation_id: &str) -> AppResult<()> {
        let removed = {
            let mut guard = self.inner.write();
            guard.take()
        };
        if let Some(ended) = removed {
            let mut conn = pool.get()?;
            let tx = begin_immediate(&mut conn)?;
            let host_name = full_name(&ended.host_user);
            append_audit_entry(
                &tx,
                AuditWriteParams {
                    actor_user_id: &ended.host_user.id,
                    actor_name: &host_name,
                    actor_auth_mode: "system_watchdog",
                    signature_hash: None,
                    site_id: ended.host_user.default_site_id.as_deref(),
                    action_type: "MOBILE_SESSION_EXPIRED_IDLE",
                    entity_type: "mobile_session",
                    entity_id: &ended.session_id,
                    batch_id: None,
                    summary: &format!(
                        "Mobile inventory session auto-expired after {} minutes of inactivity",
                        ended.idle_timeout_minutes
                    ),
                    before_json: None,
                    after_json: Some(
                        json!({ "idle_timeout_minutes": ended.idle_timeout_minutes }).to_string(),
                    ),
                    reason_notes: Some("Idle timeout watchdog"),
                    workstation_id,
                },
            )?;
            let nid = Uuid::now_v7().to_string();
            let now = Utc::now().to_rfc3339();
            tx.execute(
                "INSERT INTO notifications (id, user_id, severity, category, title, message, entity_type, entity_id, read, created_at)
                 VALUES (?1, ?2, 'info', 'audit', 'Mobile Session Auto-Expired (Idle)',
                         ?3, 'mobile_session', ?4, 0, ?5)",
                params![
                    nid,
                    ended.host_user.id,
                    format!(
                        "Mobile inventory session ended automatically after {} minutes of inactivity.",
                        ended.idle_timeout_minutes
                    ),
                    ended.session_id,
                    now,
                ],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    #[cfg(test)]
    fn force_last_activity_ago(&self, seconds: i64) {
        let mut guard = self.inner.write();
        if let Some(s) = guard.as_mut() {
            s.last_activity_at = Utc::now() - ChronoDuration::seconds(seconds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::verifier::verify_audit_integrity;
    use crate::auth::local::complete_onboarding;
    use crate::db::init_pool;
    use crate::models::OnboardingSetupRequest;

    #[test]
    fn proxy_requires_a_reachable_https_origin() {
        for url in [
            "https://localhost:8790",
            "http://192.168.0.10",
            "https://127.0.0.1",
            "https://[::1]",
            "https://example.org/prefix",
            "https://example.org?pair=test",
            "https://user:secret@example.org",
            "https://example.org/#test",
        ] {
            assert!(proxy_origin(Some(url)).is_err());
        }
        assert_eq!(
            proxy_origin(Some("wss://relay.example.org/")).unwrap(),
            "https://relay.example.org"
        );
    }

    fn create_test_pool() -> (tempfile::TempDir, DbPool, UserDto) {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("mobile_sec_test.db");
        let pool = init_pool(&db_path).unwrap();
        let mut conn = pool.get().unwrap();
        let (admin, _site_id) = complete_onboarding(
            &mut conn,
            OnboardingSetupRequest {
                client_op_id: "op-sec-onboard".to_string(),
                agency_name: "Armory Tracker".to_string(),
                auth_mode: "local".to_string(),
                admin_first_name: "Chief".to_string(),
                admin_last_name: "Armorer".to_string(),
                admin_email: None,
                admin_username: "chief".to_string(),
                admin_password: "StrongPassword123!".to_string(),
                admin_pin: Some("4821".to_string()),
                first_site_name: "HQ Vault".to_string(),
                first_site_code: "HQ".to_string(),
                first_site_address: None,
                entra_config: None,
                load_sample_data: false,
            },
            "WS-SEC",
        )
        .unwrap();
        (dir, pool, admin)
    }

    fn extract_pair_param(pairing_url: &str) -> String {
        let query_part = pairing_url.split("?pair=").nth(1).unwrap();
        query_part.split('#').next().unwrap().to_string()
    }

    #[tokio::test]
    async fn test_zero_trust_mobile_session_security_controls() {
        let (_dir, pool, admin) = create_test_pool();
        let mgr = Arc::new(MobileSessionManager::new());

        // Test 1: Inactive / wrong slug returns false / NotFound
        assert!(!mgr.is_slug_active("nonexistent-slug"));
        assert!(mgr
            .authenticate_device("nonexistent-slug", "fake-token", true, false)
            .is_err());

        // Start active Direct LAN session
        let status = mgr
            .start_session(
                pool.clone(),
                &admin,
                "WS-SEC",
                8787,
                &["192.168.1.50".to_string()],
                StartMobileSessionRequest {
                    idle_timeout_minutes: 60,
                    require_pin: true,
                    wipe_cache_on_end: true,
                    proxy_mode: "direct_lan".to_string(),
                    proxy_url: None,
                    relay_secret: None,
                    allow_multiple_devices: false,
                },
            )
            .await
            .unwrap();

        assert!(status.active);
        let slug = status.ephemeral_slug.clone().unwrap();
        let pairing_url = status.pairing_url.clone().unwrap();
        assert!(pairing_url.contains("#k="));
        assert!(mgr.is_slug_active(&slug));
        assert!(!mgr.is_slug_active("wrong-slug-0000"));

        // Test 2: Forged HMAC pairing signature rejected; valid one-time nonce accepted once & rejected on replay
        let first_token = extract_pair_param(&pairing_url);
        mgr.note_pairing_page_request(&slug, &first_token);
        assert!(mgr.get_status().pairing_page_requested);
        let next = mgr.regenerate_pairing_qr(&mut pool.get().unwrap(), &admin, "WS-SEC").unwrap();
        assert!(!next.pairing_page_requested);
        mgr.note_pairing_page_request(&slug, &first_token);
        assert!(!mgr.get_status().pairing_page_requested);
        let valid_pair_token = extract_pair_param(&next.pairing_url.unwrap());
        let forged_token = format!(
            "{}deadbeef",
            &valid_pair_token[..valid_pair_token.len() - 8]
        );
        assert!(mgr
            .request_pairing(
                &slug,
                &forged_token,
                "ipad-1".to_string(),
                "iPad Vault 1".to_string(),
                "192.168.1.99".to_string(),
                "Safari".to_string(),
            )
            .is_err());

        let pending = mgr
            .request_pairing(
                &slug,
                &valid_pair_token,
                "ipad-1".to_string(),
                "iPad Vault 1".to_string(),
                "192.168.1.99".to_string(),
                "Safari".to_string(),
            )
            .unwrap();
        assert_eq!(pending.status, "pending_approval");
        assert_eq!(pending.verification_code.len(), 7); // "NNN-NNN"

        // Immediate replay of same QR nonce MUST fail (burned one-time nonce!)
        assert!(mgr
            .request_pairing(
                &slug,
                &valid_pair_token,
                "ipad-2".to_string(),
                "Evil Device".to_string(),
                "192.168.1.200".to_string(),
                "curl".to_string(),
            )
            .is_err());

        // Test 3: Unapproved device cannot access protected endpoints; approving whitelists & closes pairing
        let st_before = mgr
            .check_pairing_status(&slug, &pending.pending_id, "ipad-1")
            .unwrap();
        assert_eq!(st_before["status"], "pending_approval");
        assert!(mgr
            .authenticate_device(&slug, "unapproved-token", true, false)
            .is_err());

        let approved_status = {
            let mut conn = pool.get().unwrap();
            mgr.approve_pairing(&mut conn, &admin, "WS-SEC", &pending.pending_id)
                .unwrap()
        };
        assert!(!approved_status.pairing_open); // closed automatically since allow_multiple_devices == false
        assert_eq!(approved_status.paired_devices.len(), 1);

        let st_after = mgr
            .check_pairing_status(&slug, &pending.pending_id, "ipad-1")
            .unwrap();
        assert_eq!(st_after["status"], "approved");
        assert_eq!(
            mgr.check_pairing_status(&slug, "other", "ipad-1").unwrap()["status"],
            "expired"
        );
        assert_eq!(
            mgr.check_pairing_status(&slug, &pending.pending_id, "other")
                .unwrap()["status"],
            "expired"
        );
        let dev_token = st_after["device_token"].as_str().unwrap().to_string();

        // Still blocked until PIN unlocked!
        assert!(mgr
            .authenticate_device(&slug, &dev_token, true, false)
            .is_err());

        // Unlock with valid PIN "4821"
        {
            let mut conn = pool.get().unwrap();
            let unlocked = mgr
                .verify_pin_unlock(&mut conn, "WS-SEC", &slug, &dev_token, "4821")
                .unwrap();
            assert!(unlocked.unlocked);
        }
        let (authed_user, authed_dev, _, _) = mgr
            .authenticate_device(&slug, &dev_token, true, true)
            .unwrap();
        assert_eq!(authed_user.id, admin.id);
        assert_eq!(authed_dev, "ipad-1");

        // Periodic connectivity checks must not keep an unattended tablet authorized.
        mgr.force_last_activity_ago(120);
        let last_activity = mgr.get_status().last_activity_at;
        for encrypted in [false, true] {
            let (_, _, remaining, _) = mgr.authenticate_ping(&slug, &dev_token, encrypted).unwrap();
            assert!(remaining <= 3480);
            assert_eq!(mgr.get_status().last_activity_at, last_activity);
        }
        mgr.authenticate_device(&slug, &dev_token, true, false).unwrap();
        assert_ne!(mgr.get_status().last_activity_at, last_activity);

        // Test 5: AES-256-GCM E2E envelope encrypt/decrypt round-trip & tampered AAD rejection
        let secret_msg = br#"{"path":"/bootstrap","secret":"MO-SN-77412"}"#;
        let envelope = mgr.encrypt_e2e_payload(&slug, secret_msg).unwrap();
        let decrypted = mgr.decrypt_e2e_payload(&slug, &envelope).unwrap();
        assert_eq!(decrypted, secret_msg);

        // Tampered ciphertext MUST fail
        let mut tampered_env = envelope.clone();
        tampered_env.ciphertext_b64.push('A');
        assert!(mgr.decrypt_e2e_payload(&slug, &tampered_env).is_err());

        // Wrong slug / AAD MUST fail
        assert!(mgr.decrypt_e2e_payload("wrong-slug", &envelope).is_err());

        // Test 4: 5 failed PIN attempts immediately terminate the session & log MOBILE_SECURITY_LOCKOUT
        {
            let mut conn = pool.get().unwrap();
            for attempt in 1..=5 {
                let res = mgr.verify_pin_unlock(&mut conn, "WS-SEC", &slug, &dev_token, "0000");
                assert!(res.is_err(), "Attempt {attempt} should fail");
            }
        }
        assert!(!mgr.is_slug_active(&slug));
        assert!(!mgr.get_status().active);

        {
            let conn = pool.get().unwrap();
            let lockout_logged: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM audit_ledger WHERE action_type = 'MOBILE_SECURITY_LOCKOUT'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(lockout_logged, 1);
            assert!(verify_audit_integrity(&conn).unwrap().valid);
        }

        // Test 6: Idle timeout auto-expiry revokes the session cleanly
        let st2 = mgr
            .start_session(
                pool.clone(),
                &admin,
                "WS-SEC",
                8787,
                &["192.168.1.50".to_string()],
                StartMobileSessionRequest {
                    idle_timeout_minutes: 5,
                    require_pin: false,
                    wipe_cache_on_end: true,
                    proxy_mode: "direct_lan".to_string(),
                    proxy_url: None,
                    relay_secret: None,
                    allow_multiple_devices: true,
                },
            )
            .await
            .unwrap();
        let slug2 = st2.ephemeral_slug.unwrap();
        assert!(mgr.is_slug_active(&slug2));
        let pending = mgr.request_pairing(
            &slug2, &extract_pair_param(&st2.pairing_url.unwrap()),
            "tablet".into(), "Tablet".into(), "LAN".into(), "Browser".into(),
        ).unwrap();
        mgr.approve_pairing(&mut pool.get().unwrap(), &admin, "WS-SEC", &pending.pending_id).unwrap();
        let status = mgr.check_pairing_status(&slug2, &pending.pending_id, "tablet").unwrap();
        let token = status["device_token"].as_str().unwrap();
        let sdp = "v=0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n";
        assert!(!valid_data_sdp(&format!("{sdp}m=audio 9 RTP/AVP 0\r\n")));
        let exchange = mgr.exchange_peer_offer(&slug2, token, sdp.into());
        let respond = async {
            let id = mgr.get_status().paired_devices[0].peer_id.clone().unwrap();
            mgr.answer_peer(&id, sdp.into()).unwrap();
            id
        };
        let (answer, id) = tokio::join!(biased; exchange, respond);
        assert_eq!(answer.unwrap()["sdp"], sdp);
        assert_eq!(mgr.peer_slug(&id, token).unwrap(), slug2);

        // Simulate 6 minutes of idle inactivity
        mgr.force_last_activity_ago(360);
        assert!(mgr.peer_slug(&id, token).is_err());
        assert!(!mgr.is_slug_active(&slug2));
        mgr.expire_session_for_idle(&pool, "WS-SEC").unwrap();
        assert!(!mgr.get_status().active);

        let conn = pool.get().unwrap();
        let expired_logged: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM audit_ledger WHERE action_type = 'MOBILE_SESSION_EXPIRED_IDLE'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(expired_logged, 1);
        assert!(verify_audit_integrity(&conn).unwrap().valid);
    }
}
