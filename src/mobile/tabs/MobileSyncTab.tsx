import React from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Clock,
  CloudUpload,
  Database,
  Loader2,
  LogOut,
  RefreshCw,
  Trash2,
  Wifi,
  WifiOff,
} from "lucide-react";
import { formatDateTime } from "../../lib/format";
import type { MobileBootstrapResponse, MobilePingResponse, UserDto } from "../../types/models";
import type { QueuedMutationRecord, SyncLogRecord } from "../offlineDb";

interface MobileSyncTabProps {
  online: boolean;
  syncing: boolean;
  useE2e: boolean;
  idleSecondsLeft: number | null;
  serverInfo: MobilePingResponse | null;
  user: UserDto | null;
  cache: (MobileBootstrapResponse & { cached_at?: string }) | null;
  queue: QueuedMutationRecord[];
  syncLogs: SyncLogRecord[];
  onSyncNow: () => Promise<void>;
  onRefreshCache: () => Promise<void>;
  onDeleteQueueItem: (id: number) => Promise<void>;
  onEndSession: () => Promise<void>;
}

export const MobileSyncTab: React.FC<MobileSyncTabProps> = ({
  online,
  syncing,
  useE2e,
  idleSecondsLeft,
  serverInfo,
  user,
  cache,
  queue,
  syncLogs,
  onSyncNow,
  onRefreshCache,
  onDeleteQueueItem,
  onEndSession,
}) => {
  return (
    <div className="space-y-4">
      {/* Connection & Cache Health Card */}
      <div className="card space-y-3 p-4">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            {online ? (
              <Wifi className="h-5 w-5 text-emerald-600" />
            ) : (
              <WifiOff className="h-5 w-5 text-amber-600" />
            )}
            <div>
              <div className="text-sm font-extrabold text-slate-900">
                {online
                  ? `Connected to ${serverInfo?.workstation_id || "Desktop Armory"}`
                  : "Offline Vault Mode Active"}
              </div>
              <div className="text-xs text-slate-500">
                {user ? `${user.first_name} ${user.last_name} (${user.role})` : "Whitelisted Device"} •{" "}
                <strong>{useE2e ? "AES-256-GCM E2E" : "LAN Token Auth"}</strong>
                {idleSecondsLeft !== null ? ` • ${Math.max(1, Math.ceil(idleSecondsLeft / 60))}m left` : ""}
              </div>
            </div>
          </div>
          <button
            type="button"
            onClick={onEndSession}
            className="btn-secondary btn-sm text-red-700"
          >
            <LogOut className="h-3.5 w-3.5" />
            End Session
          </button>
        </div>

        <div className="grid grid-cols-3 gap-2 text-center text-xs">
          <div className="rounded-lg bg-slate-50 p-2.5">
            <div className="text-lg font-extrabold text-accent-text">
              {cache?.assets.length ?? 0}
            </div>
            <div className="text-[10px] font-bold uppercase text-slate-500">Cached Assets</div>
          </div>
          <div className="rounded-lg bg-slate-50 p-2.5">
            <div className="text-lg font-extrabold text-accent-text">
              {cache?.patterns.length ?? 0}
            </div>
            <div className="text-[10px] font-bold uppercase text-slate-500">Patterns</div>
          </div>
          <div className="rounded-lg bg-slate-50 p-2.5">
            <div
              className={`text-lg font-extrabold ${
                queue.length > 0 ? "text-amber-700" : "text-emerald-700"
              }`}
            >
              {queue.length}
            </div>
            <div className="text-[10px] font-bold uppercase text-slate-500">Queued Ops</div>
          </div>
        </div>

        {cache?.cached_at && (
          <div className="flex items-center gap-1.5 text-[11px] text-slate-500">
            <Database className="h-3.5 w-3.5" />
            Vault cache refreshed: {formatDateTime(cache.cached_at)}
          </div>
        )}

        <div className="grid grid-cols-2 gap-2">
          <button
            type="button"
            disabled={!online || syncing}
            onClick={onSyncNow}
            className="btn-primary py-3"
          >
            {syncing ? (
              <Loader2 className="h-4 w-4 animate-spin" />
            ) : (
              <CloudUpload className="h-4 w-4" />
            )}
            {syncing ? "Syncing..." : `Sync Queue (${queue.length})`}
          </button>
          <button
            type="button"
            disabled={!online || syncing}
            onClick={onRefreshCache}
            className="btn-secondary py-3"
          >
            <RefreshCw className="h-4 w-4" />
            Refresh Vault Cache
          </button>
        </div>
      </div>

      {/* Queued Offline Mutations */}
      <div className="card p-4">
        <h3 className="mb-2.5 text-xs font-extrabold uppercase tracking-wide text-slate-500">
          Pending Offline Changes ({queue.length})
        </h3>
        {queue.length === 0 ? (
          <div className="flex items-center justify-center gap-2 py-6 text-sm font-bold text-emerald-700">
            <CheckCircle2 className="h-5 w-5" />
            Everything is synced with the Desktop Armory!
          </div>
        ) : (
          <div className="space-y-2">
            {queue.map((item) => (
              <div
                key={item.id ?? item.client_op_id}
                className={`rounded-xl border p-3 text-xs ${
                  item.status === "failed"
                    ? "border-red-300 bg-red-50"
                    : "border-amber-200 bg-amber-50/50"
                }`}
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      <span className="rounded bg-surface-sidebar px-1.5 py-0.5 font-mono text-[10px] font-bold uppercase text-white">
                        {item.kind}
                      </span>
                      <span className="font-bold text-slate-900">{item.label}</span>
                    </div>
                    <div className="mt-1 flex items-center gap-1 text-[11px] text-slate-500">
                      <Clock className="h-3 w-3" />
                      Queued {formatDateTime(item.queued_at)} • Status: {item.status}
                    </div>
                    {item.error && (
                      <div className="mt-1 flex items-center gap-1 font-semibold text-red-700">
                        <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                        {item.error}
                      </div>
                    )}
                  </div>
                  {item.id !== undefined && (
                    <button
                      type="button"
                      onClick={() => onDeleteQueueItem(item.id!)}
                      className="rounded p-1.5 text-slate-400 hover:bg-red-100 hover:text-red-700"
                      aria-label="Remove queued operation"
                    >
                      <Trash2 className="h-4 w-4" />
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Recent Sync History */}
      <div className="card p-4">
        <h3 className="mb-2.5 text-xs font-extrabold uppercase tracking-wide text-slate-500">
          Recent Sync History
        </h3>
        {syncLogs.length === 0 ? (
          <p className="text-center text-xs text-slate-400">No sync runs logged yet.</p>
        ) : (
          <div className="divide-y divide-slate-100 text-xs">
            {[...syncLogs].reverse().slice(0, 15).map((log, i) => (
              <div key={log.id ?? i} className="py-2">
                <div className="flex justify-between font-bold text-slate-800">
                  <span>{log.summary}</span>
                  <span className="font-normal text-slate-400">
                    {formatDateTime(log.occurred_at)}
                  </span>
                </div>
                <div className="text-[11px] text-slate-500">
                  Applied: {log.succeeded} • Deduplicated: {log.deduplicated} • Failed: {log.failed}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
