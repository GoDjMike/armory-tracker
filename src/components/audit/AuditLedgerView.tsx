import React, { useEffect, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  AlertOctagon,
  CheckCircle2,
  Eye,
  Loader2,
  RefreshCw,
  ShieldCheck,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage } from "../../lib/api";
import { formatDateTime, formatNumber, shortHash } from "../../lib/format";
import type { AuditEntryDto, AuditVerificationReport } from "../../types/models";
import { Modal } from "../common/Modal";

function prettyJson(raw: string | null): string {
  if (!raw) return "— (None)";
  try {
    return JSON.stringify(JSON.parse(raw), null, 2);
  } catch {
    return raw;
  }
}

export const AuditLedgerView: React.FC = () => {
  const { dataRevision, addToast } = useApp();

  const [entries, setEntries] = useState<AuditEntryDto[]>([]);
  const [entityType, setEntityType] = useState("");
  const [actionType, setActionType] = useState("");
  const [loading, setLoading] = useState(true);
  const [verifying, setVerifying] = useState(false);
  const [report, setReport] = useState<AuditVerificationReport | null>(null);
  const [inspectEntry, setInspectEntry] = useState<AuditEntryDto | null>(null);

  const loadLedger = async () => {
    setLoading(true);
    try {
      const list = await api.queryAuditLedger({
        entityType: entityType || null,
        entityId: null,
        actionType: actionType.trim() || null,
        limit: 2000,
        offset: 0,
      });
      setEntries(list);
    } catch (err) {
      addToast("error", "Could not load audit ledger", extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadLedger();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [entityType, dataRevision]);

  const handleVerifyIntegrity = async () => {
    setVerifying(true);
    try {
      const res = await api.verifyAuditIntegrity();
      setReport(res);
      if (res.valid) {
        addToast(
          "success",
          "Cryptographic Hash Chain Verified",
          `All ${formatNumber(res.total_entries_checked)} immutable ledger entries passed SHA-256 verification.`
        );
      } else {
        addToast(
          "error",
          "AUDIT INTEGRITY ALERT",
          res.message
        );
      }
    } catch (err) {
      addToast("error", "Verification Failed", extractErrorMessage(err));
    } finally {
      setVerifying(false);
    }
  };

  // Virtualized audit table for 10,000+ entries with zero lag & zero memory leaks
  const scrollRef = useRef<HTMLDivElement>(null);
  const rowVirtualizer = useVirtualizer({
    count: entries.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => 56,
    overscan: 12,
  });

  return (
    <div className="flex h-full flex-col gap-4">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
            Immutable Audit Ledger &amp; Integrity Verifier
          </h1>
          <p className="text-sm text-slate-600 dark:text-slate-400">
            Every sign-in, check-out, part swap, transfer signature, and edit is permanently chained with SHA-256 cryptographic hashes.
          </p>
        </div>

        <button
          type="button"
          disabled={verifying}
          onClick={handleVerifyIntegrity}
          className="btn-primary px-5 py-2.5"
        >
          {verifying ? (
            <Loader2 className="h-4 w-4 animate-spin" />
          ) : (
            <ShieldCheck className="h-4 w-4" />
          )}
          {verifying ? "Verifying SHA-256 Chain..." : "Verify Cryptographic Hash Chain"}
        </button>
      </div>

      {/* Integrity Verification Result Banner */}
      {report && (
        <div
          className={`flex flex-wrap items-center justify-between gap-4 rounded-xl border-2 p-4 ${
            report.valid
              ? "border-emerald-400 bg-emerald-50 text-emerald-950 dark:border-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-100"
              : "border-red-500 bg-red-50 text-red-950 dark:border-red-700 dark:bg-red-950/60 dark:text-red-100"
          }`}
        >
          <div className="flex items-start gap-3">
            {report.valid ? (
              <CheckCircle2 className="mt-0.5 h-6 w-6 shrink-0 text-emerald-700 dark:text-emerald-400" />
            ) : (
              <AlertOctagon className="mt-0.5 h-6 w-6 shrink-0 text-red-700 dark:text-red-400" />
            )}
            <div>
              <div className="text-base font-semibold">
                {report.valid
                  ? "HASH CHAIN INTACT — ZERO TAMPERING DETECTED"
                  : "CRITICAL WARNING — HASH CHAIN MISMATCH DETECTED"}
              </div>
              <p className="mt-0.5 text-xs">{report.message}</p>
              <div className="mt-1.5 flex flex-wrap gap-4 font-mono text-xs opacity-85">
                <span>Checked: {formatNumber(report.total_entries_checked)} rows</span>
                <span>
                  Seq Range: #{report.first_seq_id ?? 0} → #{report.last_seq_id ?? 0}
                </span>
                <span>Head Hash: {shortHash(report.head_hash)}</span>
                <span>Verified: {formatDateTime(report.verified_at)}</span>
              </div>
              {report.broken_seq_ids.length > 0 && (
                <div className="mt-1 font-mono text-xs font-semibold text-red-700 dark:text-red-300">
                  Broken Sequence IDs: {report.broken_seq_ids.join(", ")}
                </div>
              )}
            </div>
          </div>
        </div>
      )}

      {/* Filters */}
      <div className="card flex flex-wrap items-center gap-3 p-3.5">
        <select
          className="input-field w-48 py-1.5 text-xs"
          value={entityType}
          onChange={(e) => setEntityType(e.target.value)}
        >
          <option value="">All Record Types</option>
          <option value="asset">Assets</option>
          <option value="asset_component">BOM Components</option>
          <option value="repair_work_order">Repair Work Orders</option>
          <option value="custody_transaction">Custody Transactions</option>
          <option value="site_transfer">Site Transfers</option>
          <option value="ammo_lot">Ammunition Lots</option>
          <option value="maintenance_task">Maintenance Tasks</option>
          <option value="user">Users &amp; Auth</option>
          <option value="site">Storage Sites</option>
        </select>

        <input
          type="text"
          className="input-field w-64 py-1.5 text-xs"
          placeholder="Filter by action (e.g. CHECKOUT, REPAIR)..."
          value={actionType}
          onChange={(e) => setActionType(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void loadLedger();
          }}
        />

        <button type="button" onClick={loadLedger} className="btn-secondary btn-sm">
          <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
          Reload ({formatNumber(entries.length)})
        </button>
      </div>

      {/* Virtualized Ledger Table */}
      <div className="card flex min-h-[420px] flex-1 flex-col overflow-hidden">
        <div className="grid grid-cols-12 items-center gap-2 border-b border-slate-200 bg-slate-50 px-4 py-2.5 text-xs font-semibold text-slate-600 dark:border-slate-800 dark:bg-slate-800/70 dark:text-slate-300">
          <div className="col-span-1">Seq #</div>
          <div className="col-span-2">Timestamp</div>
          <div className="col-span-2">Actor &amp; Mode</div>
          <div className="col-span-2">Action &amp; Type</div>
          <div className="col-span-3">Summary</div>
          <div className="col-span-2 text-right">SHA-256 / Diff</div>
        </div>

        <div ref={scrollRef} className="flex-1 overflow-y-auto">
          {loading && entries.length === 0 ? (
            <div className="flex items-center justify-center gap-2 py-16 text-sm text-slate-500">
              <Loader2 className="h-5 w-5 animate-spin" />
              Loading immutable audit entries...
            </div>
          ) : entries.length === 0 ? (
            <div className="py-16 text-center text-xs text-slate-500">
              No audit entries match your current filter.
            </div>
          ) : (
            <div
              style={{
                height: `${rowVirtualizer.getTotalSize()}px`,
                width: "100%",
                position: "relative",
              }}
            >
              {rowVirtualizer.getVirtualItems().map((vRow) => {
                const ae = entries[vRow.index];
                return (
                  <div
                    key={ae.seq_id}
                    style={{
                      position: "absolute",
                      top: 0,
                      left: 0,
                      width: "100%",
                      height: `${vRow.size}px`,
                      transform: `translateY(${vRow.start}px)`,
                    }}
                    onClick={() => setInspectEntry(ae)}
                    className="grid cursor-pointer grid-cols-12 items-center gap-2 border-b border-slate-100 px-4 text-xs transition hover:bg-slate-50 dark:border-slate-800/80 dark:hover:bg-slate-800/50"
                  >
                    <div className="col-span-1 font-mono font-semibold text-slate-500">
                      #{ae.seq_id}
                    </div>
                    <div className="col-span-2 truncate text-slate-600 dark:text-slate-300">
                      {formatDateTime(ae.occurred_at)}
                    </div>
                    <div className="col-span-2 min-w-0">
                      <div className="truncate font-semibold text-slate-900 dark:text-white">
                        {ae.actor_name}
                      </div>
                      <div className="truncate text-xs uppercase text-slate-400">
                        {ae.actor_auth_mode} • {ae.workstation_id}
                      </div>
                    </div>
                    <div className="col-span-2 min-w-0">
                      <span className="inline-block truncate rounded bg-mo-navy/10 px-1.5 py-0.5 font-mono text-xs font-semibold text-mo-navy dark:bg-mo-gold/20 dark:text-teal-300">
                        {ae.action_type}
                      </span>
                      <div className="truncate text-xs text-slate-500">{ae.entity_type}</div>
                    </div>
                    <div className="col-span-3 truncate font-medium text-slate-800 dark:text-slate-200">
                      {ae.summary}
                    </div>
                    <div className="col-span-2 flex items-center justify-end gap-2">
                      <span className="rounded bg-slate-100 px-1.5 py-0.5 font-mono text-xs text-slate-600 dark:bg-slate-800 dark:text-slate-300">
                        {shortHash(ae.entry_hash)}
                      </span>
                      <Eye className="h-3.5 w-3.5 text-slate-400" />
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      {/* Before/After JSON Diff Inspector Modal */}
      <Modal
        open={Boolean(inspectEntry)}
        onClose={() => setInspectEntry(null)}
        title={`Audit Entry #${inspectEntry?.seq_id ?? ""} — ${inspectEntry?.action_type ?? ""}`}
        subtitle={
          inspectEntry
            ? `${inspectEntry.summary} • Recorded ${formatDateTime(inspectEntry.occurred_at)}`
            : undefined
        }
        size="xl"
      >
        {inspectEntry && (
          <div className="space-y-4">
            <div className="grid grid-cols-2 gap-3 rounded-xl border border-slate-200 bg-slate-50 p-3.5 text-xs dark:border-slate-800 dark:bg-slate-800/40 md:grid-cols-4">
              <div>
                <div className="text-xs font-semibold text-slate-400">Actor</div>
                <div className="font-semibold">{inspectEntry.actor_name}</div>
              </div>
              <div>
                <div className="text-xs font-semibold text-slate-400">Auth / Workstation</div>
                <div className="font-mono">
                  {inspectEntry.actor_auth_mode} / {inspectEntry.workstation_id}
                </div>
              </div>
              <div>
                <div className="text-xs font-semibold text-slate-400">Entity</div>
                <div className="font-mono">
                  {inspectEntry.entity_type}: {inspectEntry.entity_id.slice(0, 12)}…
                </div>
              </div>
              <div>
                <div className="text-xs font-semibold text-slate-400">Event UUID</div>
                <div className="font-mono text-xs">{inspectEntry.event_uuid.slice(0, 18)}…</div>
              </div>
            </div>

            {inspectEntry.reason_notes && (
              <div className="rounded-lg border border-amber-200 bg-amber-50 p-3 text-xs text-amber-950 dark:border-amber-900 dark:bg-amber-950/30 dark:text-amber-200">
                <strong>Official Reason / Notes:</strong> {inspectEntry.reason_notes}
              </div>
            )}

            <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
              <div>
                <div className="mb-1 text-xs font-semibold text-red-700 dark:text-red-400">
                  Before State (JSON)
                </div>
                <pre className="max-h-72 overflow-auto rounded-lg border border-slate-200 bg-slate-950 p-3 font-mono text-xs text-slate-200 dark:border-slate-700">
                  {prettyJson(inspectEntry.before_json)}
                </pre>
              </div>
              <div>
                <div className="mb-1 text-xs font-semibold text-emerald-700 dark:text-emerald-400">
                  After State (JSON)
                </div>
                <pre className="max-h-72 overflow-auto rounded-lg border border-slate-200 bg-slate-950 p-3 font-mono text-xs text-slate-200 dark:border-slate-700">
                  {prettyJson(inspectEntry.after_json)}
                </pre>
              </div>
            </div>

            <div className="rounded-lg border border-slate-200 bg-slate-50 p-3 font-mono text-xs dark:border-slate-800 dark:bg-slate-800/40">
              <div>
                <span className="font-semibold text-slate-500">PREV HASH: </span>
                <span className="break-all">{inspectEntry.prev_hash}</span>
              </div>
              <div className="mt-1">
                <span className="font-semibold text-slate-500">ENTRY HASH: </span>
                <span className="break-all text-mo-navy dark:text-teal-300">
                  {inspectEntry.entry_hash}
                </span>
              </div>
            </div>
          </div>
        )}
      </Modal>
    </div>
  );
};
