import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ClipboardCheck,
  ClipboardList,
  Clock,
  CloudUpload,
  Loader2,
  Lock,
  PlusSquare,
  PowerOff,
  ScanBarcode,
  Shield,
  Info,
  Wifi,
  WifiOff,
} from "lucide-react";
import type {
  AssetDto,
  JsonValue,
  MobileBootstrapResponse,
  MobileMutationKind,
  MobilePingResponse,
} from "../types/models";
import { parseAndStripSessionLaunchUrl } from "./e2eCrypto";
import { mobileApi, SessionExpiredError, type MobileSessionContext } from "./mobileApi";
import { MobilePairingFlow, type PairingEndReason } from "./MobilePairingFlow";
import {
  appendSyncLog,
  clearAuthCache,
  clearBootstrapCache,
  enqueueMutation,
  getOrCreateDeviceIdentity,
  getPendingQueueCount,
  listQueuedMutations,
  listSyncLogs,
  loadAuthCache,
  loadBootstrapCache,
  removeQueuedMutation,
  saveAuthCache,
  saveBootstrapCache,
  updateQueuedMutation,
  type MobileAuthCache,
  type QueuedMutationRecord,
  type SyncLogRecord,
} from "./offlineDb";
import { MobileAuditTab } from "./tabs/MobileAuditTab";
import { MobileCustodyTab } from "./tabs/MobileCustodyTab";
import { MobileRegisterTasksTab } from "./tabs/MobileRegisterTasksTab";
import { MobileScanTab } from "./tabs/MobileScanTab";
import { MobileSyncTab } from "./tabs/MobileSyncTab";

type MobileTab = "scan" | "custody" | "audit" | "register" | "sync";

// Capture & strip ?pair=...#k=... synchronously once before first render!
const INITIAL_LAUNCH = parseAndStripSessionLaunchUrl();

export const MobileApp: React.FC = () => {
  const [booting, setBooting] = useState(true);
  const [auth, setAuth] = useState<MobileAuthCache | null>(null);
  const [endReason, setEndReason] = useState<PairingEndReason>("none");
  const [online, setOnline] = useState<boolean>(
    typeof navigator !== "undefined" ? navigator.onLine : true
  );
  const [serverInfo, setServerInfo] = useState<MobilePingResponse | null>(null);
  const [idleSecondsLeft, setIdleSecondsLeft] = useState<number | null>(null);
  const [cache, setCache] = useState<(MobileBootstrapResponse & { cached_at?: string }) | null>(
    null
  );
  const [queue, setQueue] = useState<QueuedMutationRecord[]>([]);
  const [syncLogs, setSyncLogs] = useState<SyncLogRecord[]>([]);
  const [syncing, setSyncing] = useState(false);
  const [direct, setDirect] = useState(false);
  const [cacheWarning, setCacheWarning] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<MobileTab>("scan");
  const [stagedCustody, setStagedCustody] = useState<{
    asset: AssetDto;
    mode: "checkout" | "checkin";
  } | null>(null);
  const [bannerToast, setBannerToast] = useState<string | null>(null);

  const syncingRef = useRef(false);
  const toastTimerRef = useRef<number | null>(null);

  const notify = useCallback((msg: string) => {
    setBannerToast(msg);
    if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => {
      setBannerToast(null);
      toastTimerRef.current = null;
    }, 3500);
  }, []);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
    };
  }, []);

  const sessionCtx = useMemo<MobileSessionContext | null>(() => {
    if (!auth || !auth.pin_unlocked) return null;
    return {
      slug: auth.slug,
      deviceToken: auth.device_token,
      e2eKeyB64: auth.e2e_key_b64,
      useE2e: auth.use_e2e,
    };
  }, [auth?.slug, auth?.pin_unlocked, auth?.device_token, auth?.use_e2e, auth?.e2e_key_b64]);

  useEffect(() => {
    setDirect(false);
    if (sessionCtx) return mobileApi.connectPeer(sessionCtx, setDirect);
  }, [sessionCtx]);

  const reloadLocalStores = useCallback(async () => {
    const [q, logs, cached] = await Promise.all([
      listQueuedMutations(),
      listSyncLogs(),
      loadBootstrapCache(),
    ]);
    setQueue(q);
    setSyncLogs(logs);
    setCache(cached);
  }, []);

  /**
   * Graceful Session Expiry / Auto-Wipe Handler:
   * - If pending queue == 0 and wipe_cache_on_end: wipes cached inventory & auth!
   * - If pending queue > 0: PRESERVES queued items & photos safely in IndexedDB,
   *   clears only the expired token, and shows the amber recovery screen!
   */
  const handleSessionTerminated = useCallback(
    async (wipeCache: boolean) => {
      const pendingCount = await getPendingQueueCount();
      await clearAuthCache();
      setAuth(null);
      setIdleSecondsLeft(null);
      if (pendingCount === 0 && wipeCache) {
        await clearBootstrapCache();
        setCache(null);
        setEndReason("wiped");
      } else if (pendingCount > 0) {
        setEndReason("expired_with_queue");
      } else {
        setEndReason("wiped");
      }
      await reloadLocalStores();
    },
    [reloadLocalStores]
  );

  const refreshBootstrap = useCallback(
    async (ctx: MobileSessionContext, wipeOnEnd: boolean) => {
      try {
        const snap = await mobileApi.bootstrap(ctx);
        await saveBootstrapCache(snap);
        setCache({ ...snap, cached_at: new Date().toISOString() });
        setCacheWarning(null);
        setAuth((prev) => {
          if (!prev) return prev;
          const next = { ...prev, user: snap.user };
          void saveAuthCache(next);
          return next;
        });
        return true;
      } catch (err) {
        if (err instanceof SessionExpiredError) {
          await handleSessionTerminated(wipeOnEnd);
        } else {
          setCacheWarning("Inventory didn’t refresh. Check the connection and device storage, then retry in Sync before working offline.");
        }
        return false;
      }
    },
    [handleSessionTerminated]
  );

  /**
   * FIFO Auto-Sync Engine: sends queued mutations in chunks of 10 via E2E or direct
   * session endpoint, removes acknowledged/deduplicated ops, and refreshes cache.
   */
  const drainSyncQueue = useCallback(
    async (ctx: MobileSessionContext, wipeOnEnd: boolean) => {
      if (syncingRef.current) return;
      syncingRef.current = true;
      let totalSucceeded = 0;
      let totalDedup = 0;
      let totalFailed = 0;

      try {
        const pending = await listQueuedMutations();
        if (pending.length === 0) return;
        setSyncing(true);
        const { deviceId, deviceName } = getOrCreateDeviceIdentity();
        for (let i = 0; i < pending.length; i += 10) {
          const chunk = pending.slice(i, i + 10);
          for (const rec of chunk) {
            await updateQueuedMutation({ ...rec, status: "syncing", error: null });
          }

          const resp = await mobileApi.syncBatch(ctx, {
            device_id: deviceId,
            device_name: deviceName,
            mutations: chunk.map((c) => ({
              client_op_id: c.client_op_id,
              queued_at: c.queued_at,
              device_name: c.device_name,
              kind: c.kind,
              payload: c.payload,
            })),
          });

          const byOpId = new Map(resp.results.map((r) => [r.client_op_id, r]));
          for (const rec of chunk) {
            const r = byOpId.get(rec.client_op_id);
            if (!r) continue;
            if (r.ok || r.deduplicated) {
              if (r.deduplicated) totalDedup += 1;
              else totalSucceeded += 1;
              if (rec.id !== undefined) await removeQueuedMutation(rec.id);
            } else {
              totalFailed += 1;
              await updateQueuedMutation({
                ...rec,
                status: "failed",
                error: r.message || "Rejected by desktop server",
              });
            }
          }
        }

        await appendSyncLog({
          occurred_at: new Date().toISOString(),
          succeeded: totalSucceeded,
          deduplicated: totalDedup,
          failed: totalFailed,
          summary:
            totalFailed > 0
              ? `Synced ${totalSucceeded + totalDedup} op(s), ${totalFailed} failed`
              : `Auto-synced ${totalSucceeded + totalDedup} change(s) to Desktop`,
        });

        await refreshBootstrap(ctx, wipeOnEnd);
        await reloadLocalStores();

        if (totalSucceeded + totalDedup > 0) {
          notify(`Synced ${totalSucceeded + totalDedup} change(s) to Desktop Armory.`);
        }
      } catch (err) {
        // Reset any 'syncing' items back to 'pending' so zero data is ever lost
        const latest = await listQueuedMutations();
        for (const rec of latest) {
          if (rec.status === "syncing") {
            await updateQueuedMutation({ ...rec, status: "pending" });
          }
        }
        await reloadLocalStores();

        if (err instanceof SessionExpiredError) {
          await handleSessionTerminated(wipeOnEnd);
        } else {
          setOnline(false);
        }
      } finally {
        syncingRef.current = false;
        setSyncing(false);
      }
    },
    [refreshBootstrap, reloadLocalStores, handleSessionTerminated, notify]
  );

  // Initial load from IndexedDB
  useEffect(() => {
    let active = true;
    (async () => {
      try {
        const [savedAuth] = await Promise.all([loadAuthCache(), reloadLocalStores()]);
        if (!active) return;

        // If launched with a fresh ?pair=... QR, always enter pairing flow (keeping any saved queue!)
        if (INITIAL_LAUNCH.slug && INITIAL_LAUNCH.pairingToken) {
          setAuth(null);
          return;
        }

        if (savedAuth && (!INITIAL_LAUNCH.slug || savedAuth.slug === INITIAL_LAUNCH.slug)) {
          setAuth(savedAuth);
        }
      } finally {
        if (active) setBooting(false);
      }
    })();
    return () => {
      active = false;
    };
  }, [reloadLocalStores]);

  // Automatic Connectivity & Idle Watcher while session is active & unlocked (8s poll + event cleanup)
  useEffect(() => {
    if (!sessionCtx || !auth) return;
    let active = true;
    const wipeOnEnd = auth.wipe_cache_on_end;

    const checkPing = async () => {
      try {
        const ping = await mobileApi.ping(sessionCtx);
        if (!active) return;
        setOnline(true);
        setServerInfo(ping);
        if (typeof ping.idle_seconds_remaining === "number") {
          setIdleSecondsLeft(ping.idle_seconds_remaining);
        }
        const pending = await listQueuedMutations();
        if (pending.some((p) => p.status === "pending")) {
          await drainSyncQueue(sessionCtx, wipeOnEnd);
        }
      } catch (err) {
        if (!active) return;
        if (err instanceof SessionExpiredError) {
          await handleSessionTerminated(wipeOnEnd);
        } else {
          setOnline(false);
        }
      }
    };

    void checkPing();
    const onOnline = () => void checkPing();
    const onOffline = () => setOnline(false);
    const onVis = () => {
      if (document.visibilityState === "visible") void checkPing();
    };

    window.addEventListener("online", onOnline);
    window.addEventListener("offline", onOffline);
    document.addEventListener("visibilitychange", onVis);
    const interval = window.setInterval(() => void checkPing(), 8000);
    const countdownTick = window.setInterval(() => {
      setIdleSecondsLeft((prev) => (prev !== null ? Math.max(0, prev - 1) : null));
    }, 1000);

    return () => {
      active = false;
      window.removeEventListener("online", onOnline);
      window.removeEventListener("offline", onOffline);
      document.removeEventListener("visibilitychange", onVis);
      window.clearInterval(interval);
      window.clearInterval(countdownTick);
    };
  }, [sessionCtx, auth, drainSyncQueue, handleSessionTerminated]);

  const handleSessionReady = useCallback(
    async (readyAuth: MobileAuthCache, initialIdleSecs?: number) => {
      await saveAuthCache(readyAuth);
      setAuth(readyAuth);
      setEndReason("none");
      if (typeof initialIdleSecs === "number") {
        setIdleSecondsLeft(initialIdleSecs);
      }

      const ctx: MobileSessionContext = {
        slug: readyAuth.slug,
        deviceToken: readyAuth.device_token,
        e2eKeyB64: readyAuth.e2e_key_b64,
        useE2e: readyAuth.use_e2e,
      };
      if (await refreshBootstrap(ctx, readyAuth.wipe_cache_on_end)) {
        notify("Inventory saved on this device.");
        await drainSyncQueue(ctx, readyAuth.wipe_cache_on_end);
      }
    },
    [refreshBootstrap, drainSyncQueue, notify]
  );

  const handleManualEndSession = async () => {
    if (!sessionCtx || !auth) return;
    const pendingCount = await getPendingQueueCount();
    const msg =
      pendingCount > 0
        ? `You still have ${pendingCount} unsynced item(s). End session now? Your queued items will stay safely saved on this device until you scan a fresh QR.`
        : "End mobile inventory session now and wipe cached armory data from this device?";
    if (!window.confirm(msg)) return;

    try {
      await mobileApi.endSession(sessionCtx);
    } catch {
      // Proceed with local cleanup even if already disconnected
    }
    await handleSessionTerminated(auth.wipe_cache_on_end);
  };

  const handleQueueAction = useCallback(
    async (params: {
      kind: MobileMutationKind;
      label: string;
      payload: JsonValue;
      clientOpId?: string;
    }) => {
      await enqueueMutation(params);
      await reloadLocalStores();
      if (online && sessionCtx && auth) {
        void drainSyncQueue(sessionCtx, auth.wipe_cache_on_end);
      }
    },
    [online, sessionCtx, auth, reloadLocalStores, drainSyncQueue]
  );

  if (booting) {
    return (
      <div className="flex min-h-screen flex-col items-center justify-center bg-surface-sidebar text-white">
        <Shield className="h-12 w-12 text-accent-text" />
        <div className="mt-3 flex items-center gap-2 text-sm font-bold">
          <Loader2 className="h-4 w-4 animate-spin" />
          Loading Armory Companion...
        </div>
      </div>
    );
  }

  if (!auth || !auth.pin_unlocked || !sessionCtx) {
    return (
      <MobilePairingFlow
        launchSlug={INITIAL_LAUNCH.slug}
        launchPairingToken={INITIAL_LAUNCH.pairingToken}
        launchE2eKeyB64={INITIAL_LAUNCH.e2eKeyB64}
        existingAuth={auth}
        pendingQueueCount={queue.length}
        endReason={endReason}
        onSessionReady={handleSessionReady}
      />
    );
  }

  const minsLeft =
    idleSecondsLeft !== null ? Math.max(1, Math.ceil(idleSecondsLeft / 60)) : null;

  return (
    <div className="flex min-h-screen flex-col bg-surface-canvas pb-20 text-ink-primary">
      {/* Sticky Top Header & Persistent Security / Wi-Fi / Queue Banner */}
      <header className="sticky top-0 z-30 shadow-md">
        <div className="flex items-center justify-between gap-2 bg-surface-sidebar px-3.5 py-2.5 text-ink-sidebar-active">
          <div className="flex min-w-0 items-center gap-2.5">
            <div className="squircle-inner flex h-8 w-8 shrink-0 items-center justify-center border border-line-sidebar bg-white/10 text-signal-ok-dot">
              <Shield className="h-4 w-4" />
            </div>
            <div className="min-w-0">
              <div className="truncate text-xs font-semibold tracking-tight text-ink-sidebar-active">
                {serverInfo?.agency_name || "Armory Tracker"}
              </div>
              <div className="flex flex-wrap items-center gap-1.5 text-[10px]">
                {direct ? (
                  <span className="inline-flex items-center gap-1 text-ink-sidebar">
                    <Lock className="h-3 w-3" /> WebRTC · Direct
                  </span>
                ) : auth.use_e2e ? (
                  <span className="inline-flex items-center gap-0.5 rounded bg-white/10 px-1.5 py-0.5 font-semibold text-[#97B89A]">
                    <Lock className="h-2.5 w-2.5" /> E2E Encrypted
                  </span>
                ) : (
                  <span className="inline-flex items-center gap-0.5 rounded bg-white/10 px-1.5 py-0.5 font-semibold text-ink-sidebar">
                    <Info className="h-2.5 w-2.5" /> {location.protocol === "https:" ? "HTTPS" : "LAN HTTP"}
                  </span>
                )}
                {minsLeft !== null && (
                  <span className="inline-flex items-center gap-0.5 font-mono text-ink-sidebar-muted">
                    <Clock className="h-2.5 w-2.5" /> {minsLeft}m left
                  </span>
                )}
              </div>
            </div>
          </div>

          <button
            type="button"
            onClick={handleManualEndSession}
            className="btn-danger btn-sm shrink-0 py-1.5 text-[11px]"
          >
            <PowerOff className="h-3.5 w-3.5" />
            End Session
          </button>
        </div>

        {/* Live Connectivity Status Bar */}
        <div
          className={`flex items-center justify-between px-4 py-1.5 text-xs font-extrabold ${
            syncing
              ? "bg-accent-hover text-accent-ink"
              : online
              ? "bg-accent-fill text-accent-ink"
              : "bg-amber-500 text-slate-950"
          }`}
        >
          <div className="flex items-center gap-1.5">
            {syncing ? (
              <>
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
                Syncing {queue.length} change{queue.length === 1 ? "" : "s"} to Desktop Armory...
              </>
            ) : online ? (
              <>
                <Wifi className="h-3.5 w-3.5" />
                Connected to Desktop Armory
                {queue.length > 0 ? ` — ${queue.length} pending` : ""}
              </>
            ) : (
              <>
                <WifiOff className="h-3.5 w-3.5" />
                Offline Vault Mode — {queue.length} Change{queue.length === 1 ? "" : "s"} Queued
                for Auto-Sync
              </>
            )}
          </div>
          {online && queue.length > 0 && !syncing && (
            <button
              type="button"
              onClick={() => void drainSyncQueue(sessionCtx, auth.wipe_cache_on_end)}
              className="rounded bg-white/20 px-2 py-0.5 text-[11px] font-extrabold"
            >
              Sync Now
            </button>
          )}
        </div>

        {cacheWarning && (
          <div role="alert" className="bg-amber-100 px-4 py-2 text-sm text-amber-950">{cacheWarning}</div>
        )}
        {bannerToast && (
          <div className="bg-surface-sidebar px-4 py-2 text-center text-xs font-bold text-amber-200">
            {bannerToast}
          </div>
        )}
      </header>

      {/* Main Responsive Content Container */}
      <main className="mx-auto w-full max-w-3xl flex-1 p-3.5 sm:p-5">
        {activeTab === "scan" && (
          <MobileScanTab
            sessionCtx={sessionCtx}
            online={online}
            cache={cache}
            onQueueAction={handleQueueAction}
            onJumpToCustody={(asset, mode) => {
              setStagedCustody({ asset, mode });
              setActiveTab("custody");
            }}
            onNotify={notify}
          />
        )}

        {activeTab === "custody" && (
          <MobileCustodyTab
            cache={cache}
            stagedAsset={stagedCustody}
            clearStagedAsset={() => setStagedCustody(null)}
            onQueueAction={handleQueueAction}
            onNotify={notify}
          />
        )}

        {activeTab === "audit" && (
          <MobileAuditTab
            cache={cache}
            onQueueAction={handleQueueAction}
            onNotify={notify}
          />
        )}

        {activeTab === "register" && (
          <MobileRegisterTasksTab
            cache={cache}
            onQueueAction={handleQueueAction}
            onNotify={notify}
          />
        )}

        {activeTab === "sync" && (
          <MobileSyncTab
            online={online}
            syncing={syncing}
            useE2e={auth.use_e2e}
            idleSecondsLeft={idleSecondsLeft}
            serverInfo={serverInfo}
            user={auth.user}
            cache={cache}
            queue={queue}
            syncLogs={syncLogs}
            onSyncNow={() => drainSyncQueue(sessionCtx, auth.wipe_cache_on_end)}
            onRefreshCache={async () => {
              if (await refreshBootstrap(sessionCtx, auth.wipe_cache_on_end)) {
                notify("Inventory refreshed.");
              }
            }}
            onDeleteQueueItem={async (id) => {
              await removeQueuedMutation(id);
              await reloadLocalStores();
            }}
            onEndSession={handleManualEndSession}
          />
        )}
      </main>

      {/* Bottom 5-Tab Thumb Navigation Bar */}
      <nav className="fixed bottom-0 left-0 right-0 z-30 border-t border-line-subtle bg-surface-raised pb-[env(safe-area-inset-bottom)] shadow-[0_-4px_16px_rgba(0,0,0,0.06)]">
        <div className="mx-auto grid max-w-3xl grid-cols-5">
          {[
            { id: "scan" as const, label: "Scan", icon: ScanBarcode },
            { id: "custody" as const, label: "In / Out", icon: ClipboardCheck },
            { id: "audit" as const, label: "Audit", icon: ClipboardList },
            { id: "register" as const, label: "Register", icon: PlusSquare },
            {
              id: "sync" as const,
              label: queue.length > 0 ? `Sync (${queue.length})` : "Sync",
              icon: CloudUpload,
            },
          ].map((t) => {
            const Icon = t.icon;
            const active = activeTab === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => setActiveTab(t.id)}
                className={`flex flex-col items-center justify-center gap-0.5 py-2.5 text-[11px] font-semibold transition-colors active:scale-[0.97] ${
                  active
                    ? "border-t-2 border-accent-bar bg-accent-soft text-accent-text"
                    : "text-ink-muted"
                }`}
              >
                <Icon className={`h-5 w-5 ${active ? "text-accent-text" : "text-ink-muted"}`} />
                <span>{t.label}</span>
              </button>
            );
          })}
        </div>
      </nav>
    </div>
  );
};
