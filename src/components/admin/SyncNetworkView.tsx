import React, { useCallback, useEffect, useState } from "react";
import { confirm } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  CheckCircle2,
  Clock,
  Copy,
  Globe,
  KeyRound,
  Laptop,
  Loader2,
  Lock,
  Plus,
  Power,
  PowerOff,
  QrCode,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Smartphone,
  Trash2,
  Wifi,
  XCircle,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { isPeerConnected } from "../../peer/desktop";
import { api, extractErrorMessage } from "../../lib/api";
import { formatDateTime, formatNumber } from "../../lib/format";
import type {
  LanServerInfoDto,
  MobileProxyMode,
  SyncConflictDto,
  SyncPeerDto,
  SyncRunSummaryDto,
} from "../../types/models";

function formatMmSs(totalSecs: number): string {
  const safe = Math.max(0, Math.floor(totalSecs));
  const mins = Math.floor(safe / 60);
  const secs = safe % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

export const SyncNetworkView: React.FC = () => {
  const {
    mobileSession,
    setMobileSession,
    refreshMobileSession,
    refreshLanServerInfo,
    bumpDataRevision,
    addToast,
  } = useApp();

  const [serverInfo, setServerInfo] = useState<LanServerInfoDto | null>(null);
  const [peers, setPeers] = useState<SyncPeerDto[]>([]);
  const [conflicts, setConflicts] = useState<SyncConflictDto[]>([]);
  const [loading, setLoading] = useState(true);

  // Phase 3 Mobile Session Start Form state
  const [idleTimeoutMinutes, setIdleTimeoutMinutes] = useState(60);
  const [requirePin, setRequirePin] = useState(true);
  const [wipeCacheOnEnd, setWipeCacheOnEnd] = useState(true);
  const [allowMultipleDevices, setAllowMultipleDevices] = useState(false);
  const [proxyMode, setProxyMode] = useState<MobileProxyMode | "automatic">("automatic");
  const [lanIp, setLanIp] = useState("");
  const [profiles, setProfiles] = useState<Awaited<ReturnType<typeof api.mobileNetworkProfiles>>>([]);
  const [proxyUrl, setProxyUrl] = useState("");
  const [relaySecret, setRelaySecret] = useState("");
  const [sessionBusy, setSessionBusy] = useState(false);
  const [deviceActionId, setDeviceActionId] = useState<string | null>(null);

  // Local 1-second countdown ticks (idle timer + 120s QR expiry)
  const [idleCountdownSecs, setIdleCountdownSecs] = useState(0);
  const [qrSecondsLeft, setQrSecondsLeft] = useState(0);

  // Multi-Desktop LAN Server Controls
  const [lanPort, setLanPort] = useState("8787");
  const [lanMode, setLanMode] = useState("peer_mesh");
  const [autoSync, setAutoSync] = useState(true);
  const [syncIntervalSecs, setSyncIntervalSecs] = useState("30");
  const [togglingLan, setTogglingLan] = useState(false);

  // Sync trigger & results
  const [syncing, setSyncing] = useState(false);
  const [lastSyncSummary, setLastSyncSummary] = useState<SyncRunSummaryDto | null>(null);

  // Manual peer addition
  const [newPeerName, setNewPeerName] = useState("");
  const [newPeerUrl, setNewPeerUrl] = useState("");
  const [addingPeer, setAddingPeer] = useState(false);

  // Expanded conflict snapshot viewer
  const [expandedConflictId, setExpandedConflictId] = useState<string | null>(null);
  const [showResolved, setShowResolved] = useState(false);

  const loadAll = useCallback(async () => {
    setLoading(true);
    void api.mobileNetworkProfiles().then(setProfiles).catch(() => setProfiles([]));
    try {
      const [sess, info, peerList, conflictList] = await Promise.all([
        api.getMobileSessionStatus().catch(() => null),
        api.getLanServerInfo(),
        api.listSyncPeers(),
        api.listSyncConflicts(!showResolved),
      ]);
      if (sess) setMobileSession(sess);
      setServerInfo(info);
      setLanPort(String(info.port || 8787));
      setLanMode(info.mode || "peer_mesh");
      setAutoSync(info.auto_sync_enabled);
      setSyncIntervalSecs(String(info.sync_interval_secs || 30));
      setPeers(peerList);
      setConflicts(conflictList);
    } catch (err) {
      addToast("error", "Could not load Mobile & LAN Sync status", extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [showResolved, setMobileSession, addToast]);

  useEffect(() => {
    void loadAll();
    const timer = window.setInterval(() => {
      api
        .listSyncPeers()
        .then(setPeers)
        .catch(() => {});
    }, 15_000);
    return () => window.clearInterval(timer);
  }, [loadAll]);

  // Synchronize countdown numbers whenever mobileSession updates from backend
  useEffect(() => {
    if (!mobileSession?.active) {
      setIdleCountdownSecs(0);
      setQrSecondsLeft(0);
      return;
    }
    setIdleCountdownSecs(mobileSession.idle_seconds_remaining ?? 0);
    if (mobileSession.pairing_expires_at) {
      const diff = Math.floor(
        (new Date(mobileSession.pairing_expires_at).getTime() - Date.now()) / 1000
      );
      setQrSecondsLeft(Math.max(0, diff));
    } else {
      setQrSecondsLeft(0);
    }
  }, [mobileSession]);

  // Smooth 1-second local countdown tick while session is active (cleaned up on unmount!)
  useEffect(() => {
    if (!mobileSession?.active) return;
    const id = window.setInterval(() => {
      setIdleCountdownSecs((s) => Math.max(0, s - 1));
      setQrSecondsLeft((s) => Math.max(0, s - 1));
    }, 1000);
    return () => window.clearInterval(id);
  }, [mobileSession?.active]);

  const handleStartMobileSession = async (e: React.FormEvent) => {
    e.preventDefault();
    if ((proxyMode === "relay_ws" || proxyMode === "custom_proxy_url") && !proxyUrl.trim()) {
      addToast(
        "warning",
        "Reverse Proxy URL Required",
        "Enter your organization's HTTPS address or choose a direct connection."
      );
      return;
    }
    setSessionBusy(true);
    try {
      const st = await api.startMobileSession({
        idle_timeout_minutes: idleTimeoutMinutes,
        require_pin: requirePin,
        wipe_cache_on_end: wipeCacheOnEnd,
        proxy_mode: proxyMode,
        proxy_url:
          proxyMode === "relay_ws" || proxyMode === "custom_proxy_url"
            ? proxyUrl.trim()
            : proxyMode === "direct_lan" ? lanIp || null : null,
        relay_secret: proxyMode === "relay_ws" ? relaySecret.trim() || null : null,
        allow_multiple_devices: allowMultipleDevices,
      });
      setRelaySecret("");
      setMobileSession(st);
      await refreshLanServerInfo();
      addToast(
        "success",
        "Mobile Inventory Session Started",
        st.proxy_connected ? "Scan the code within two minutes." : "Checking the mobile connection before issuing a QR code."
      );
    } catch (err) {
      addToast("error", "Could not start Mobile Session", extractErrorMessage(err));
    } finally {
      setSessionBusy(false);
    }
  };

  const handleRegenerateQr = async () => {
    setSessionBusy(true);
    try {
      const st = await api.regenerateMobilePairingQr();
      setMobileSession(st);
      addToast("success", "Fresh 2-Minute QR Issued", "Previous QR nonce has been invalidated.");
    } catch (err) {
      addToast("error", "Could not generate fresh QR", extractErrorMessage(err));
    } finally {
      setSessionBusy(false);
    }
  };

  const handleEndMobileSession = async () => {
    if (
      !await confirm(
        "End this mobile inventory session immediately? All devices will be disconnected. Sync pending work first."
      )
    ) {
      return;
    }
    setSessionBusy(true);
    try {
      const st = await api.endMobileSession("Ended manually by armory custodian");
      setMobileSession(st);
      await refreshMobileSession();
      addToast(
        "info",
        "Mobile Session Closed",
        "All devices have been disconnected."
      );
    } catch (err) {
      addToast("error", "Could not end session", extractErrorMessage(err));
    } finally {
      setSessionBusy(false);
    }
  };

  const handleApprovePending = async (pendingId: string) => {
    setDeviceActionId(pendingId);
    try {
      const st = await api.approveMobilePairing(pendingId);
      setMobileSession(st);
      addToast("success", "Device approved");
    } catch (err) {
      addToast("error", "Approval Failed", extractErrorMessage(err));
    } finally {
      setDeviceActionId(null);
    }
  };

  const handleRejectPending = async (pendingId: string) => {
    setDeviceActionId(pendingId);
    try {
      const st = await api.rejectMobilePairing(pendingId);
      setMobileSession(st);
      addToast("warning", "Pairing Request Rejected");
    } catch (err) {
      addToast("error", "Rejection Failed", extractErrorMessage(err));
    } finally {
      setDeviceActionId(null);
    }
  };

  const handleRevokeDevice = async (deviceId: string, name: string) => {
    if (!await confirm(`Revoke access for "${name}" immediately?`)) return;
    setDeviceActionId(deviceId);
    try {
      const st = await api.revokeMobileDevice(deviceId);
      setMobileSession(st);
      addToast("info", "Device Revoked", `${name} can no longer access this session.`);
    } catch (err) {
      addToast("error", "Revoke Failed", extractErrorMessage(err));
    } finally {
      setDeviceActionId(null);
    }
  };

  // Multi-Desktop LAN Server handlers
  const handleStartLanServer = async () => {
    setTogglingLan(true);
    try {
      const info = await api.startLanServer(
        Number(lanPort) || 8787,
        lanMode,
        autoSync,
        Number(syncIntervalSecs) || 30
      );
      setServerInfo(info);
      await refreshLanServerInfo();
      addToast("success", "Multi-Desktop LAN Peer Server Running", `Listening on port ${info.port}`);
    } catch (err) {
      addToast("error", "Failed to Start LAN Server", extractErrorMessage(err));
    } finally {
      setTogglingLan(false);
    }
  };

  const handleStopLanServer = async () => {
    setTogglingLan(true);
    try {
      const info = await api.stopLanServer();
      setServerInfo(info);
      await refreshLanServerInfo();
      addToast("info", "LAN Peer Server Stopped");
    } catch (err) {
      addToast("error", "Failed to Stop LAN Server", extractErrorMessage(err));
    } finally {
      setTogglingLan(false);
    }
  };

  const handleTriggerSync = async (peerNodeId: string | null = null) => {
    setSyncing(true);
    try {
      const summary = await api.triggerSyncNow(peerNodeId);
      setLastSyncSummary(summary);
      await loadAll();
      bumpDataRevision();
      addToast(
        summary.errors.length > 0 ? "warning" : "success",
        "Multi-Desktop Sync Complete",
        `Pushed ${summary.ops_pushed}, pulled ${summary.ops_pulled}, applied ${summary.ops_applied}, deduplicated ${summary.ops_deduplicated}, photos synced ${summary.photos_synced}.`
      );
    } catch (err) {
      addToast("error", "Sync Failed", extractErrorMessage(err));
    } finally {
      setSyncing(false);
    }
  };

  const handleAddPeer = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newPeerName.trim() || !newPeerUrl.trim()) return;
    setAddingPeer(true);
    try {
      await api.addSyncPeer(newPeerName.trim(), newPeerUrl.trim());
      setNewPeerName("");
      setNewPeerUrl("");
      addToast("success", "Desktop Peer Added", "Workstation added to LAN sync roster.");
      await loadAll();
    } catch (err) {
      addToast("error", "Could not add peer", extractErrorMessage(err));
    } finally {
      setAddingPeer(false);
    }
  };

  const handleRemovePeer = async (nodeId: string, name: string) => {
    if (!await confirm(`Remove desktop peer "${name}" from this PC's sync list?`)) return;
    try {
      await api.removeSyncPeer(nodeId);
      addToast("info", "Peer Removed", `${name} removed.`);
      await loadAll();
    } catch (err) {
      addToast("error", "Remove Failed", extractErrorMessage(err));
    }
  };

  const handleResolveConflict = async (conflictId: string) => {
    try {
      await api.resolveSyncConflict(conflictId);
      addToast("success", "Conflict Marked Reviewed", "Audit log updated.");
      await loadAll();
    } catch (err) {
      addToast("error", "Could not update conflict", extractErrorMessage(err));
    }
  };

  const copyText = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      addToast("success", "Copied to Clipboard", `${label} copied.`);
    } catch {
      addToast("warning", label, "Clipboard unavailable. Select the link to copy it manually.");
    }
  };

  const isSessionActive = Boolean(mobileSession?.active);
  const usingLan = proxyMode === "direct_lan" || (proxyMode === "automatic" && !serverInfo?.has_deployment_relay);
  const chosenIp = proxyMode === "direct_lan" && lanIp ? lanIp : serverInfo?.local_ips[0];
  const currentProfile = profiles.find(p => p.ip === (isSessionActive
    ? mobileSession?.proxy_public_url?.split("/")[2]?.split(":")[0] : chosenIp));
  const describeIp = (ip: string) => {
    const profile = profiles.find(p => p.ip === ip);
    return profile ? `${profile.adapter} · ${ip}${profile.blocked ? " (blocked)" : ""}` : ip;
  };
  const blocked = currentProfile?.blocked && (
    <div className="space-y-2 rounded-lg border border-amber-300 bg-amber-50 p-3 text-sm text-amber-950" role="alert">
      <strong>Windows Firewall blocks this app on {currentProfile.adapter} ({currentProfile.profile}).</strong>
      <p>Use a network both devices can reach. If both use the same VPN, choose its address.</p>
      {!isSessionActive && serverInfo?.tailscale_installed &&
        <button type="button" className="btn-primary btn-sm mr-2" onClick={() => setProxyMode("tailscale")}>
          Use Tailscale HTTPS
        </button>}
      {!isSessionActive && profiles.filter(p => !p.blocked && serverInfo?.local_ips.includes(p.ip)).map(p =>
        <button type="button" key={p.ip} className="btn-secondary btn-sm"
          onClick={() => { setProxyMode("direct_lan"); setLanIp(p.ip); }}>
          Use {p.adapter} · {p.ip}
        </button>)}
    </div>
  );

  return (
    <div className="space-y-6">
      {/* Page Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
            Mobile &amp; sync
          </h1>
        </div>
        <button type="button" onClick={loadAll} className="btn-secondary">
          <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
          Refresh Status
        </button>
      </div>

      {/* ===================================================================== */}
      {/* SECTION 1: TIME-BOXED ZERO-TRUST MOBILE INVENTORY SESSION             */}
      {/* ===================================================================== */}
      <div className="card overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 bg-slate-50 px-5 py-4 dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center gap-3">
            <Smartphone className="h-5 w-5 text-slate-500" />
            <h2 className="font-semibold">{isSessionActive ? "Mobile inventory session" : "Connect a phone or tablet"}</h2>
          </div>
          {isSessionActive && (
            <button
              type="button"
              disabled={sessionBusy}
              onClick={handleEndMobileSession}
              className="btn-danger"
            >
              {sessionBusy ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <PowerOff className="h-4 w-4" />
              )}
              End session
            </button>
          )}
        </div>

        {/* SESSION CLOSED — SAFE DEFAULT */}
        {!isSessionActive ? (
          <form onSubmit={handleStartMobileSession} className="space-y-5 p-5">
            {(proxyMode === "direct_lan" || proxyMode === "automatic") && (
              <div className="space-y-1 text-sm">
                <p>Scan the QR code and approve your device. After unlock, the app tries a direct connection automatically.</p>
                <p className="text-slate-600 dark:text-slate-300">
                  {proxyMode === "automatic" && serverInfo?.has_deployment_relay
                    ? "Your organization’s HTTPS relay handles pairing and stays available if a direct connection fails."
                    : "The tablet must reach this PC for pairing. The page and fallback use unencrypted HTTP. Use a trusted network or protected VPN."}
                </p>
              </div>
            )}
            {usingLan && blocked}
            {proxyMode === "tailscale" && (
              <p className="text-sm">
                Connect both devices to the same Tailscale network. Start session runs private HTTPS on this PC until the session ends.
                Live scanning requires camera permission. Issuing a certificate publishes the PC’s DNS name in certificate transparency logs.
              </p>
            )}
            <details className="disclosure border-t border-slate-200 dark:border-slate-700">
              <summary>Connection settings
                <small>{proxyMode === "automatic" ? `Automatic · ${serverInfo?.has_deployment_relay ? "Organization relay" : "Local network"}`
                  : proxyMode === "direct_lan" ? `Direct · ${lanIp || serverInfo?.local_ips[0] || "Automatic"}`
                  : proxyMode === "tailscale" ? "Tailscale HTTPS"
                  : proxyMode === "relay_ws" ? "Self-hosted relay"
                  : proxyMode === "cloudflared" ? "Test tunnel" : "HTTPS proxy"}</small>
              </summary>
            <div className="grid gap-4 pb-4 md:grid-cols-2">
              <label>
                <span className="field-label">Connect through</span>
                <select className="input-field" value={proxyMode}
                  onChange={e => setProxyMode(e.target.value as typeof proxyMode)}>
                  <option value="automatic">Automatic</option>
                  <option value="direct_lan">Direct address</option>
                  {serverInfo?.tailscale_installed && <option value="tailscale">Tailscale HTTPS · Private</option>}
                  <option value="relay_ws">Self-hosted Armory relay</option>
                  <option value="custom_proxy_url">Organization’s HTTPS proxy</option>
                  {import.meta.env.DEV && <option value="cloudflared">Development · Cloudflare Quick Tunnel</option>}
                </select>
              </label>
            {proxyMode !== "direct_lan" && proxyMode !== "automatic" && <p className="self-center text-sm text-slate-600 dark:text-slate-300">
              {proxyMode === "tailscale"
                ? "Requires an HTTPS-enabled tailnet. Existing Serve routes will be left untouched."
                : proxyMode === "relay_ws"
                ? "Both devices must reach your HTTPS relay. The desktop connects to it over WebSocket."
                : proxyMode === "cloudflared"
                ? "Requires cloudflared on this PC. Starts a temporary public HTTPS tunnel for test data. Keep the app open."
                : `Forward only /s/* to this PC on HTTP port ${serverInfo?.port ?? lanPort}. Use a trusted HTTPS origin reachable from the phone.`}
            </p>}
            {proxyMode === "direct_lan" && Boolean(serverInfo?.local_ips.length) && (
              <label className="block max-w-sm">
                <span className="field-label">Desktop network address</span>
                <select className="input-field" value={lanIp} onChange={e => setLanIp(e.target.value)}>
                  <option value="">Automatic ({serverInfo?.local_ips[0]})</option>
                  {serverInfo?.local_ips.map(ip => <option key={ip} value={ip}>{describeIp(ip)}</option>)}
                </select>
              </label>
            )}

            {(proxyMode === "relay_ws" || proxyMode === "custom_proxy_url") && (
              <div className="grid grid-cols-1 gap-5 md:col-span-2 md:grid-cols-2">
                <div>
                  <label className="field-label">
                    {proxyMode === "relay_ws"
                      ? "Relay HTTPS address"
                      : "Proxy HTTPS address"}
                  </label>
                  <input
                    type="url"
                    required
                    className="input-field font-mono text-xs"
                    placeholder="https://relay.example.org"
                    aria-label="HTTPS origin"
                    onInvalid={e => e.currentTarget.closest("details")?.setAttribute("open", "")}
                    value={proxyUrl}
                    onChange={(e) => setProxyUrl(e.target.value)}
                  />
                </div>
                {proxyMode === "relay_ws" && (
                  <div>
                    <label className="field-label">Relay shared secret</label>
                    <input
                      type="password"
                      className="input-field font-mono text-xs"
                      placeholder="Required by your organization’s relay"
                      aria-label="Relay shared secret"
                      value={relaySecret}
                      onChange={(e) => setRelaySecret(e.target.value)}
                    />
                  </div>
                )}
              </div>
            )}

            </div>
            </details>

            <details className="disclosure border-y border-slate-200 dark:border-slate-700">
              <summary>Session settings
                <small>{requirePin ? "PIN required" : "No PIN"} · {idleTimeoutMinutes} min idle · {allowMultipleDevices ? "Multiple devices" : "One device"}</small>
              </summary>
            <label className="mb-4 block max-w-sm">
              <span className="field-label">End session after inactivity</span>
              <select className="input-field" value={idleTimeoutMinutes}
                onChange={e => setIdleTimeoutMinutes(Number(e.target.value))}>
                {[15, 30, 60, 120, 240].map(minutes => (
                  <option key={minutes} value={minutes}>{minutes} minutes</option>
                ))}
              </select>
            </label>
            <div className="grid grid-cols-1 gap-3 pb-4 md:grid-cols-3">
              <label className="flex cursor-pointer items-start gap-2.5 rounded-xl border border-slate-200 bg-slate-50 p-3.5 text-xs dark:border-slate-800 dark:bg-slate-800/40">
                <input
                  type="checkbox"
                  checked={requirePin}
                  onChange={(e) => setRequirePin(e.target.checked)}
                  className="mt-0.5 h-4 w-4 rounded"
                />
                <span>
                  <strong className="block text-slate-900 dark:text-white">
                    Require Quick PIN
                  </strong>
                  <span className="text-slate-500">5 failed PIN tries lock &amp; terminate session</span>
                </span>
              </label>

              <label className="flex cursor-pointer items-start gap-2.5 rounded-xl border border-slate-200 bg-slate-50 p-3.5 text-xs dark:border-slate-800 dark:bg-slate-800/40">
                <input
                  type="checkbox"
                  checked={wipeCacheOnEnd}
                  onChange={(e) => setWipeCacheOnEnd(e.target.checked)}
                  className="mt-0.5 h-4 w-4 rounded"
                />
                <span>
                  <strong className="block text-slate-900 dark:text-white">
                    Clear local cache on session end
                  </strong>
                  <span className="text-slate-500">Safely keeps any unsynced vault queue until uploaded</span>
                </span>
              </label>

              <label className="flex cursor-pointer items-start gap-2.5 rounded-xl border border-slate-200 bg-slate-50 p-3.5 text-xs dark:border-slate-800 dark:bg-slate-800/40">
                <input
                  type="checkbox"
                  checked={allowMultipleDevices}
                  onChange={(e) => setAllowMultipleDevices(e.target.checked)}
                  className="mt-0.5 h-4 w-4 rounded"
                />
                <span>
                  <strong className="block text-slate-900 dark:text-white">
                    Allow Multiple Mobile Devices
                  </strong>
                  <span className="text-slate-500">Each device needs a new QR code</span>
                </span>
              </label>
            </div>

            </details>
            <div className="flex justify-end pt-1">
              <button type="submit" disabled={sessionBusy} className="btn-primary px-6 py-3 text-base">
                {sessionBusy ? (
                  <Loader2 className="h-5 w-5 animate-spin" />
                ) : (
                  <QrCode className="h-5 w-5" />
                )}
                {sessionBusy ? "Opening Session..." : "Start session"}
              </button>
            </div>
          </form>
        ) : (
          /* SESSION ACTIVE — LIVE COUNTDOWN, ONE-TIME QR, PENDING & PAIRED DEVICES */
          <div className="space-y-6 p-5">
            {/* Status Strip: Idle Countdown + Proxy Connection Badge */}
            <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
              <div
                className={`rounded-xl border p-4 ${
                  idleCountdownSecs <= 600
                    ? "border-amber-300 bg-amber-50 dark:border-amber-800 dark:bg-amber-950/30"
                    : "border-emerald-300 bg-emerald-50/70 dark:border-emerald-800 dark:bg-emerald-950/30"
                }`}
              >
                <div className="flex items-center gap-1.5 text-xs font-semibold text-slate-600 dark:text-slate-300">
                  <Clock className="h-3.5 w-3.5" />
                  Idle Auto-Shutdown Countdown
                </div>
                <div className="mt-1 font-mono text-2xl font-semibold text-mo-navy dark:text-white">
                  {formatMmSs(idleCountdownSecs)}{" "}
                  <span className="font-sans text-xs font-semibold text-slate-500">
                    remaining
                  </span>
                </div>
              </div>

              <div className="rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-800/40">
                <div className="flex items-center gap-1.5 text-xs font-semibold text-slate-500">
                  <Globe className="h-3.5 w-3.5" />
                  Connection
                </div>
                <div className="mt-1 flex items-center gap-2 text-sm font-semibold text-slate-900 dark:text-white">
                  <span
                    className={`h-2.5 w-2.5 rounded-full ${
                      mobileSession?.proxy_connected ? "bg-emerald-500" : "bg-amber-500"
                    }`}
                  />
                  {mobileSession?.proxy_mode === "direct_lan"
                    ? "Direct address"
                    : mobileSession?.proxy_mode === "tailscale"
                    ? "Tailscale HTTPS"
                    : mobileSession?.proxy_mode === "relay_ws"
                    ? "Self-hosted relay"
                    : mobileSession?.proxy_mode === "cloudflared"
                    ? "Cloudflare HTTPS Tunnel"
                    : "Custom IT Reverse Proxy"}
                </div>
                {mobileSession?.proxy_error && (
                  <div className="mt-1 text-xs font-semibold text-red-600">
                    {mobileSession.proxy_error}
                  </div>
                )}
              </div>

              <div className="rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-800/40">
                <div className="flex items-center gap-1.5 text-xs font-semibold text-slate-500">
                  <Lock className="h-3.5 w-3.5" />
                  Session Security Policy
                </div>
                <div className="mt-1.5 flex flex-wrap gap-1.5 text-xs font-semibold">
                  <span className="rounded bg-mo-navy/10 px-2 py-0.5 text-mo-navy dark:bg-mo-gold/20 dark:text-teal-300">
                    {mobileSession?.require_pin ? "PIN Required" : "No PIN"}
                  </span>
                  <span className="rounded bg-emerald-100 px-2 py-0.5 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-200">
                    {mobileSession?.wipe_cache_on_end ? "Auto-Wipe On End" : "Keep Cache"}
                  </span>
                  <span className="rounded bg-slate-200 px-2 py-0.5 font-mono text-slate-700 dark:bg-slate-700 dark:text-slate-200">
                    Slug: {mobileSession?.ephemeral_slug?.slice(0, 8)}…
                  </span>
                </div>
              </div>
            </div>

            {!mobileSession?.proxy_connected ? (
              <div className="rounded-lg border border-slate-200 p-5 dark:border-slate-700" role="status">
                <h3 className="font-semibold">{mobileSession?.proxy_error ? "Connection unavailable" : "Checking the mobile page…"}</h3>
                <p className="mt-1 text-sm">
                  The code will appear when this PC can load the mobile page and its script.
                  {mobileSession?.proxy_mode === "direct_lan" && " The tablet still needs network access to this PC."}
                </p>
              </div>
            ) : (
            <div className="grid grid-cols-1 gap-5 rounded-xl border border-slate-200 bg-slate-50/70 p-5 dark:border-slate-800 dark:bg-slate-800/30 lg:grid-cols-12">
              <div className="flex flex-col items-center justify-center rounded-xl border border-slate-200 bg-white p-4 text-center dark:border-slate-700 dark:bg-slate-950 lg:col-span-5">
                {mobileSession?.pairing_qr_svg && qrSecondsLeft > 0 ? (
                  <>
                    <div className="mb-2 flex items-center gap-1.5 text-xs font-semibold text-mo-navy dark:text-teal-300">
                      <QrCode className="h-4 w-4" />
                      One-Time Signed Pairing QR
                    </div>
                    <div
                      className="mx-auto flex aspect-square w-full max-w-[288px] items-center justify-center rounded-xl border border-slate-200 bg-white p-3 shadow-inner [&>svg]:h-full [&>svg]:w-full"
                      dangerouslySetInnerHTML={{ __html: mobileSession.pairing_qr_svg }}
                    />
                    <div
                      className={`mt-2.5 inline-flex items-center gap-1.5 rounded-full px-3 py-1 font-mono text-xs font-semibold ${
                        qrSecondsLeft <= 25
                          ? "bg-amber-100 text-amber-900"
                          : "bg-emerald-100 text-emerald-800"
                      }`}
                    >
                      <Clock className="h-3.5 w-3.5" />
                      QR Expires in {formatMmSs(qrSecondsLeft)}
                    </div>
                  </>
                ) : (
                  <div className="space-y-3 py-8">
                    <Clock className="mx-auto h-10 w-10 text-amber-500" />
                    <div className="text-sm font-semibold text-amber-900 dark:text-amber-200">
                      {mobileSession?.pending_devices.length ? "Waiting for approval" : mobileSession?.paired_devices.length ? "Device paired" : "QR code expired"}
                    </div>
                  </div>
                )}

                {!mobileSession.allow_multiple_devices && mobileSession.paired_devices.length > 0 ? (
                  <p className="text-sm">Revoke the paired device below to connect a different one.</p>
                ) : (
                <button
                  type="button"
                  disabled={sessionBusy || Boolean(mobileSession.pending_devices.length)}
                  onClick={handleRegenerateQr}
                  className="btn-gold btn-sm mt-3 w-full"
                >
                  {sessionBusy ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <RefreshCw className="h-3.5 w-3.5" />
                  )}
                  Generate new code
                </button>
                )}
              </div>

              <div className="flex flex-col justify-between space-y-4 lg:col-span-7">
                <div className="space-y-3">
                  <h3 className="text-sm font-semibold text-slate-900 dark:text-white">
                    Pair your device
                  </h3>
                  <ol className="list-decimal space-y-2 pl-5 text-sm">
                    <li>Scan the code with your phone or tablet.</li>
                    <li>Compare the six digits on both screens before approving the device here.</li>
                    {mobileSession?.require_pin && <li>Enter your Quick PIN on the device.</li>}
                  </ol>
                  <p className="break-all text-sm text-slate-600 dark:text-slate-300">{mobileSession?.proxy_public_url}</p>
                  {mobileSession.proxy_mode === "direct_lan" && !mobileSession.pairing_page_requested && blocked}
                  {mobileSession.pairing_open && (
                    <div role="status" className="space-y-1 border-t border-slate-200 pt-3 text-sm dark:border-slate-700">
                      <strong>{mobileSession.pairing_page_requested
                        ? "Pairing link reached this PC"
                        : "Waiting for the pairing link to open"}</strong>
                      <p className="text-slate-600 dark:text-slate-300">
                        {mobileSession.pairing_page_requested
                          ? "Waiting for the device to request approval. Open the link in the tablet’s browser if you only see a preview."
                          : mobileSession.proxy_mode === "direct_lan"
                          ? "If you scanned and nothing opened, check the address above. Guest Wi-Fi may block access to this PC. A new code won’t change network access."
                          : "If you scanned and nothing opened, check whether the tablet can reach the HTTPS address above."}
                      </p>
                    </div>
                  )}
                </div>

                {mobileSession?.pairing_url && qrSecondsLeft > 0 && (
                  <details className="disclosure">
                    <summary>Show private pairing link</summary>
                    <div className="flex items-center gap-2">
                      <code className="flex-1 truncate rounded border border-amber-200 bg-white px-2.5 py-1.5 font-mono text-xs text-slate-800 dark:border-amber-900 dark:bg-slate-900 dark:text-slate-200">
                        {mobileSession.pairing_url}
                      </code>
                      <button
                        type="button"
                        onClick={() => copyText(mobileSession.pairing_url!, "One-Time Pairing Link")}
                        className="btn-secondary btn-sm shrink-0"
                      >
                        <Copy className="h-3.5 w-3.5" />
                        Copy
                      </button>
                    </div>
                  </details>
                )}
              </div>
            </div>

            )}

            {/* Pending Approval Requests (also popped up globally in AppShell!) */}
            {mobileSession && mobileSession.pending_devices.length > 0 && (
              <div className="space-y-2.5 rounded-xl border-2 border-mo-gold bg-mo-gold-pale/60 p-4 dark:border-amber-700 dark:bg-amber-950/30">
                <div className="flex items-center gap-2 text-sm font-semibold text-mo-navy dark:text-amber-200">
                  <ShieldAlert className="h-5 w-5 text-teal-700 dark:text-teal-300" />
                  Pending Pairing Approvals ({mobileSession.pending_devices.length})
                </div>
                {mobileSession.pending_devices.map((pd) => (
                  <div
                    key={pd.pending_id}
                    className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-200 bg-white p-3.5 dark:border-slate-700 dark:bg-slate-900"
                  >
                    <div>
                      <div className="flex items-center gap-2">
                        <span className="rounded bg-mo-navy px-2.5 py-1 font-mono text-base font-semibold tracking-widest text-teal-700 dark:text-teal-300">
                          {pd.verification_code}
                        </span>
                        <div>
                          <div className="text-sm font-semibold text-slate-900 dark:text-white">
                            {pd.device_name}
                          </div>
                          <div className="font-mono text-xs text-slate-500">
                            IP: {pd.remote_ip}
                          </div>
                        </div>
                      </div>
                    </div>
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        disabled={deviceActionId === pd.pending_id}
                        onClick={() => handleRejectPending(pd.pending_id)}
                        className="btn-danger btn-sm"
                      >
                        <XCircle className="h-3.5 w-3.5" />
                        Reject
                      </button>
                      <button
                        type="button"
                        disabled={deviceActionId === pd.pending_id}
                        onClick={() => handleApprovePending(pd.pending_id)}
                        className="inline-flex items-center gap-1.5 rounded-lg bg-emerald-700 px-3 py-1.5 text-xs font-semibold text-white hover:bg-emerald-800"
                      >
                        <CheckCircle2 className="h-3.5 w-3.5" />
                        Approve &amp; Whitelist
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}

            {/* Paired devices Table */}
            <div>
              <h3 className="mb-2 text-xs font-semibold text-slate-500">
                Whitelisted Paired Devices ({mobileSession?.paired_devices.length ?? 0})
              </h3>
              <div className="overflow-x-auto rounded-xl border border-slate-200 dark:border-slate-800">
                <table className="min-w-full divide-y divide-slate-200 text-xs dark:divide-slate-800">
                  <thead className="bg-slate-50 dark:bg-slate-800/60">
                    <tr>
                      <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Device &amp; IP</th>
                      <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Security State</th>
                      <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Last Activity</th>
                      <th className="px-4 py-2.5 text-right font-semibold uppercase text-slate-500">Synced Ops</th>
                      <th className="px-4 py-2.5 text-right font-semibold uppercase text-slate-500">Revoke</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                    {!mobileSession || mobileSession.paired_devices.length === 0 ? (
                      <tr>
                        <td colSpan={5} className="px-4 py-6 text-center text-slate-500">
                          No devices paired yet. Scan the 2-minute QR code above to connect an iPad or phone.
                        </td>
                      </tr>
                    ) : (
                      mobileSession.paired_devices.map((dev) => (
                        <tr key={dev.device_id} className="hover:bg-slate-50 dark:hover:bg-slate-800/40">
                          <td className="px-4 py-3">
                            <div className="font-semibold text-slate-900 dark:text-white">
                              {dev.device_name}
                            </div>
                            <div className="font-mono text-xs text-slate-500">
                              {dev.remote_ip}
                            </div>
                          </td>
                          <td className="px-4 py-3">
                            <div className="flex flex-wrap gap-1.5">
                              <span
                                className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-semibold ${
                                  dev.pin_unlocked
                                    ? "bg-emerald-100 text-emerald-800"
                                    : "bg-amber-100 text-amber-900"
                                }`}
                              >
                                <KeyRound className="h-3 w-3" />
                                {dev.pin_unlocked ? "PIN Unlocked" : "Awaiting PIN"}
                              </span>
                              <span
                                className={`inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-xs font-semibold ${
                                  dev.e2e_encrypted
                                    ? "bg-slate-100 text-slate-800"
                                    : "bg-slate-100 text-slate-800"
                                }`}
                              >
                                <Lock className="h-3 w-3" />
                                  {isPeerConnected(dev.peer_id) ? "WebRTC · Direct" : dev.e2e_encrypted ? "Encrypted session" : "HTTP"}
                              </span>
                            </div>
                          </td>
                          <td className="px-4 py-3 text-slate-500">
                            {formatDateTime(dev.last_seen_at)}
                          </td>
                          <td className="px-4 py-3 text-right font-mono font-semibold">
                            {formatNumber(dev.synced_ops_count)}
                          </td>
                          <td className="px-4 py-3 text-right">
                            <button
                              type="button"
                              disabled={deviceActionId === dev.device_id}
                              onClick={() => handleRevokeDevice(dev.device_id, dev.device_name)}
                              className="btn-secondary btn-sm text-red-700"
                            >
                              Revoke
                            </button>
                          </td>
                        </tr>
                      ))
                    )}
                  </tbody>
                </table>
              </div>
            </div>
          </div>
        )}
      </div>

      {/* ===================================================================== */}
      <details className="disclosure card px-5">
        <summary>Desktop LAN sync <small>{serverInfo?.running ? "Running" : "Stopped"} · {peers.length} peers</small></summary>
      {/* ===================================================================== */}
      <div className="card overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 bg-slate-50 px-5 py-4 dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-mo-navy/10 text-mo-navy dark:bg-mo-gold/20 dark:text-teal-300">
              <Laptop className="h-5 w-5" />
            </div>
            <div>
              <h2 className="text-base font-semibold text-slate-900 dark:text-white">
                Desktop connections
              </h2>
              {isSessionActive && <p className="text-sm">End mobile inventory before changing the listener.</p>}
              <p className="text-xs text-slate-500">
                This PC:{" "}
                <span className="font-mono font-semibold">{serverInfo?.workstation_id || "—"}</span> •
                Node ID:{" "}
                <span className="font-mono">{serverInfo?.node_id?.slice(0, 12) || "—"}</span>
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {serverInfo?.running ? (
              <button
                type="button"
                disabled={togglingLan || isSessionActive}
                onClick={handleStopLanServer}
                className="btn-secondary btn-sm text-red-700"
              >
                <PowerOff className="h-3.5 w-3.5" />
                Stop LAN Peer Listener
              </button>
            ) : (
              <button
                type="button"
                disabled={togglingLan || isSessionActive}
                onClick={handleStartLanServer}
                className="btn-secondary btn-sm"
              >
                <Power className="h-3.5 w-3.5" />
                Start LAN Peer Listener
              </button>
            )}

            <button
              type="button"
              disabled={syncing}
              onClick={() => handleTriggerSync(null)}
              className="btn-gold"
            >
              {syncing ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <RefreshCw className="h-4 w-4" />
              )}
              {syncing ? "Syncing Desktops..." : "Sync All Desktops Now"}
            </button>
          </div>
        </div>

        <div className="space-y-4 p-5">
          {/* Compact LAN Listener Settings */}
          <div className="grid grid-cols-1 items-end gap-3 rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-800/40 md:grid-cols-12">
            <div className="md:col-span-3">
              <label className="field-label">LAN Mode</label>
              <select
                className="input-field py-1.5 text-xs"
                value={lanMode}
                onChange={(e) => setLanMode(e.target.value)}
              >
                <option value="peer_mesh">Peer Mesh</option>
                <option value="server">LAN Hub Server</option>
                <option value="standalone">Standalone</option>
              </select>
            </div>
            <div className="md:col-span-2">
              <label className="field-label">Port</label>
              <input
                type="number"
                className="input-field py-1.5 font-mono text-xs"
                value={lanPort}
                onChange={(e) => setLanPort(e.target.value)}
              />
            </div>
            <div className="md:col-span-2">
              <label className="field-label">Auto-Sync (sec)</label>
              <input
                type="number"
                className="input-field py-1.5 font-mono text-xs"
                value={syncIntervalSecs}
                onChange={(e) => setSyncIntervalSecs(e.target.value)}
              />
            </div>
            <div className="flex items-center pb-1.5 md:col-span-3">
              <label className="flex cursor-pointer items-center gap-2 text-xs font-semibold">
                <input
                  type="checkbox"
                  checked={autoSync}
                  onChange={(e) => setAutoSync(e.target.checked)}
                  className="h-4 w-4 rounded"
                />
                Background Auto-Sync
              </label>
            </div>
            <div className="md:col-span-2">
              <button
                type="button"
                disabled={togglingLan || isSessionActive}
                onClick={handleStartLanServer}
                className="btn-secondary btn-sm w-full py-2"
              >
                Apply LAN
              </button>
            </div>
          </div>

          {/* Last Sync Run Summary */}
          {lastSyncSummary && (
            <div className="grid grid-cols-2 gap-3 rounded-xl border border-emerald-300 bg-emerald-50/70 p-4 text-center dark:border-emerald-800 dark:bg-emerald-950/30 sm:grid-cols-6">
              <div>
                <div className="text-lg font-semibold text-mo-navy dark:text-white">
                  {lastSyncSummary.peers_succeeded}/{lastSyncSummary.peers_contacted}
                </div>
                <div className="text-xs font-semibold text-slate-500">Peers Synced</div>
              </div>
              <div>
                <div className="text-lg font-semibold text-slate-700 dark:text-slate-400">
                  {lastSyncSummary.ops_pushed}
                </div>
                <div className="text-xs font-semibold text-slate-500">Ops Pushed</div>
              </div>
              <div>
                <div className="text-lg font-semibold text-slate-700 dark:text-slate-400">
                  {lastSyncSummary.ops_pulled}
                </div>
                <div className="text-xs font-semibold text-slate-500">Ops Pulled</div>
              </div>
              <div>
                <div className="text-lg font-semibold text-emerald-700 dark:text-emerald-400">
                  {lastSyncSummary.ops_applied}
                </div>
                <div className="text-xs font-semibold text-slate-500">Applied</div>
              </div>
              <div>
                <div className="text-lg font-semibold text-amber-700 dark:text-amber-400">
                  {lastSyncSummary.ops_deduplicated}
                </div>
                <div className="text-xs font-semibold text-slate-500">Deduplicated</div>
              </div>
              <div>
                <div className="text-lg font-semibold text-slate-700 dark:text-slate-400">
                  {lastSyncSummary.photos_synced}
                </div>
                <div className="text-xs font-semibold text-slate-500">Photos Synced</div>
              </div>
            </div>
          )}

          {/* Peers Table */}
          <div className="overflow-x-auto rounded-xl border border-slate-200 dark:border-slate-800">
            <table className="min-w-full divide-y divide-slate-200 text-xs dark:divide-slate-800">
              <thead className="bg-slate-50 dark:bg-slate-800/60">
                <tr>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Workstation &amp; Status</th>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">LAN Address</th>
                  <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Discovery / Last Sync</th>
                  <th className="px-4 py-2.5 text-right font-semibold uppercase text-slate-500">Remote Assets</th>
                  <th className="px-4 py-2.5 text-right font-semibold uppercase text-slate-500">Actions</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                {peers.length === 0 ? (
                  <tr>
                    <td colSpan={5} className="px-4 py-8 text-center text-slate-500">
                      No other armory desktops discovered on this LAN yet. Start the LAN Peer Listener on another PC or add one manually by IP below.
                    </td>
                  </tr>
                ) : (
                  peers.map((p) => (
                    <tr key={p.node_id} className="hover:bg-slate-50 dark:hover:bg-slate-800/40">
                      <td className="px-4 py-3">
                        <div className="flex items-center gap-2">
                          <span
                            className={`h-2.5 w-2.5 rounded-full ${
                              p.status === "online"
                                ? "bg-emerald-500"
                                : p.status === "syncing"
                                ? "bg-slate-500 animate-pulse"
                                : p.status === "error"
                                ? "bg-red-500"
                                : "bg-slate-400"
                            }`}
                          />
                          <strong className="text-sm text-slate-900 dark:text-white">{p.name}</strong>
                          <span className="rounded bg-slate-100 px-1.5 py-0.5 text-xs font-semibold text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                            {p.status}
                          </span>
                        </div>
                        {p.last_error && (
                          <div className="mt-0.5 text-xs text-red-600">{p.last_error}</div>
                        )}
                      </td>
                      <td className="px-4 py-3 font-mono text-slate-700 dark:text-slate-300">
                        {p.url}
                      </td>
                      <td className="px-4 py-3 text-slate-500">
                        <div>
                          Source:{" "}
                          <strong>{p.discovery_source === "lan_auto" ? "Auto-Discovered" : "Manual IP"}</strong>
                        </div>
                        <div className="text-xs">
                          Last Sync: {formatDateTime(p.last_sync_at)}
                        </div>
                      </td>
                      <td className="px-4 py-3 text-right font-mono font-semibold">
                        {p.remote_asset_count !== null ? formatNumber(p.remote_asset_count) : "—"}
                      </td>
                      <td className="px-4 py-3 text-right">
                        <div className="inline-flex items-center gap-1.5">
                          <button
                            type="button"
                            disabled={syncing}
                            onClick={() => handleTriggerSync(p.node_id)}
                            className="btn-secondary btn-sm"
                          >
                            <RefreshCw className="h-3.5 w-3.5" />
                            Sync
                          </button>
                          <button
                            type="button"
                            onClick={() => handleRemovePeer(p.node_id, p.name)}
                            className="rounded-lg p-1.5 text-slate-400 hover:bg-red-50 hover:text-red-600 dark:hover:bg-red-950"
                            title="Remove peer"
                          >
                            <Trash2 className="h-4 w-4" />
                          </button>
                        </div>
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>

          {/* Add Peer Manually by IP */}
          <form
            onSubmit={handleAddPeer}
            className="grid grid-cols-1 items-end gap-3 rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-800/40 md:grid-cols-12"
          >
            <div className="md:col-span-4">
              <label className="field-label">Manual Peer Workstation Name</label>
              <input
                type="text"
                required
                className="input-field text-xs"
                placeholder="e.g. Armory Counter PC #2"
                value={newPeerName}
                onChange={(e) => setNewPeerName(e.target.value)}
              />
            </div>
            <div className="md:col-span-5">
              <label className="field-label">LAN IP / URL (if UDP broadcast is blocked)</label>
              <input
                type="text"
                required
                className="input-field font-mono text-xs"
                placeholder="http://192.168.1.45:8787"
                value={newPeerUrl}
                onChange={(e) => setNewPeerUrl(e.target.value)}
              />
            </div>
            <div className="md:col-span-3">
              <button type="submit" disabled={addingPeer} className="btn-primary w-full py-2">
                {addingPeer ? <Loader2 className="h-4 w-4 animate-spin" /> : <Plus className="h-4 w-4" />}
                Add Peer by IP
              </button>
            </div>
          </form>
        </div>
      </div>

      {/* ===================================================================== */}
      </details>
      <details className="disclosure card px-5">
        <summary>Sync conflicts <small>{conflicts.length} {showResolved ? "total" : "unresolved"}</small></summary>
      {/* ===================================================================== */}
      <div className="card overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 bg-slate-50 px-5 py-4 dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center gap-3">
            <ShieldCheck className="h-5 w-5 text-mo-navy dark:text-teal-300" />
            <div>
              <h2 className="text-base font-semibold text-slate-900 dark:text-white">
                Conflict history ({conflicts.length})
              </h2>
              <p className="text-xs text-slate-500">
                When two offline PCs edit or register the same serial number, the sync engine merges automatically without duplicating assets and logs full snapshots here.
              </p>
            </div>
          </div>
          <label className="flex cursor-pointer items-center gap-2 text-xs font-semibold text-slate-600 dark:text-slate-300">
            <input
              type="checkbox"
              checked={showResolved}
              onChange={(e) => setShowResolved(e.target.checked)}
              className="h-4 w-4 rounded"
            />
            Show Reviewed Items
          </label>
        </div>

        <div className="p-5">
          {conflicts.length === 0 ? (
            <div className="flex items-center justify-center gap-2 rounded-xl border border-dashed border-slate-200 py-8 text-xs text-slate-500 dark:border-slate-800">
              <CheckCircle2 className="h-4 w-4 text-emerald-600" />
              All clean — zero unresolved sync conflicts or duplicate merges pending review.
            </div>
          ) : (
            <div className="space-y-3">
              {conflicts.map((c) => {
                const expanded = expandedConflictId === c.id;
                return (
                  <div
                    key={c.id}
                    className="rounded-xl border border-amber-200 bg-amber-50/40 p-4 text-xs dark:border-amber-900/60 dark:bg-amber-950/20"
                  >
                    <div className="flex flex-wrap items-start justify-between gap-3">
                      <div>
                        <div className="flex flex-wrap items-center gap-2">
                          <AlertTriangle className="h-4 w-4 text-amber-600" />
                          <span className="rounded bg-amber-200/80 px-2 py-0.5 font-mono text-xs font-semibold text-amber-950">
                            {c.resolution.replace(/_/g, " ")}
                          </span>
                          <span className="font-semibold text-slate-900 dark:text-white">
                            {c.entity_type} {c.natural_key ? `(${c.natural_key})` : ""}
                          </span>
                          <span className="text-slate-500">{formatDateTime(c.occurred_at)}</span>
                        </div>
                        <p className="mt-1 text-slate-700 dark:text-slate-300">{c.summary}</p>
                      </div>
                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          onClick={() => setExpandedConflictId(expanded ? null : c.id)}
                          className="btn-secondary btn-sm"
                        >
                          {expanded ? "Hide Diff" : "Inspect Snapshots"}
                        </button>
                        {!c.resolved && (
                          <button
                            type="button"
                            onClick={() => handleResolveConflict(c.id)}
                            className="btn-primary btn-sm"
                          >
                            <CheckCircle2 className="h-3.5 w-3.5" />
                            Mark Reviewed
                          </button>
                        )}
                      </div>
                    </div>

                    {expanded && (
                      <div className="mt-3 grid grid-cols-1 gap-3 border-t border-amber-200 pt-3 dark:border-amber-900 md:grid-cols-2">
                        <div>
                          <div className="mb-1 text-xs font-semibold text-slate-500">
                            Local PC Snapshot
                          </div>
                          <pre className="max-h-56 overflow-auto rounded-lg bg-slate-950 p-2.5 font-mono text-xs text-slate-200">
                            {c.local_snapshot_json
                              ? JSON.stringify(c.local_snapshot_json, null, 2)
                              : "—"}
                          </pre>
                        </div>
                        <div>
                          <div className="mb-1 text-xs font-semibold text-slate-500">
                            Remote Peer Snapshot
                          </div>
                          <pre className="max-h-56 overflow-auto rounded-lg bg-slate-950 p-2.5 font-mono text-xs text-slate-200">
                            {c.remote_snapshot_json
                              ? JSON.stringify(c.remote_snapshot_json, null, 2)
                              : "—"}
                          </pre>
                        </div>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>
      </details>
    </div>
  );
};
