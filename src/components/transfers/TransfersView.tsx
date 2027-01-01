import React, { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  ArrowRight,
  ArrowRightLeft,
  CheckCircle2,
  Clock,
  FileText,
  KeyRound,
  Loader2,
  Plus,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  XCircle,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import {
  api,
  extractErrorMessage,
  newClientOpId,
  pickExportSavePath,
} from "../../lib/api";
import { daysUntil, formatDate, formatDateTime } from "../../lib/format";
import type { AssetDto, SiteLocationDto, SiteTransferDto } from "../../types/models";
import { Modal } from "../common/Modal";
import { StatusBadge } from "../common/StatusBadge";

export const TransfersView: React.FC = () => {
  const {
    sites,
    stagedAssetIds,
    stagedActionMode,
    clearStagedAssets,
    dataRevision,
    bumpDataRevision,
    addToast,
  } = useApp();

  const [transfers, setTransfers] = useState<SiteTransferDto[]>([]);
  const [statusFilter, setStatusFilter] = useState("");
  const [loading, setLoading] = useState(true);

  // Create Transfer Modal
  const [createOpen, setCreateOpen] = useState(false);
  const [transferType, setTransferType] = useState<"temporary" | "permanent">("temporary");
  const [originSiteId, setOriginSiteId] = useState(sites[0]?.id ?? "");
  const [destSiteId, setDestSiteId] = useState(sites[1]?.id ?? sites[0]?.id ?? "");
  const [siteAssets, setSiteAssets] = useState<AssetDto[]>([]);
  const [selectedAssetIds, setSelectedAssetIds] = useState<string[]>([]);
  const [expiresAt, setExpiresAt] = useState(() => {
    const d = new Date(Date.now() + 14 * 86400 * 1000);
    return d.toISOString().slice(0, 10);
  });
  const [reminderDaysText, setReminderDaysText] = useState("7, 3, 1");
  const [createNotes, setCreateNotes] = useState("");
  const [createPin, setCreatePin] = useState("");
  const [creating, setCreating] = useState(false);

  // Sign-Off / Double-Confirmation Modal
  const [signModalTransfer, setSignModalTransfer] = useState<SiteTransferDto | null>(null);
  const [signStage, setSignStage] = useState<
    "origin_approve" | "receive" | "return_temp" | "cancel"
  >("origin_approve");
  const [verifiedIds, setVerifiedIds] = useState<string[]>([]);
  const [destLocations, setDestLocations] = useState<SiteLocationDto[]>([]);
  const [destLocationId, setDestLocationId] = useState("");
  const [discrepancyNotes, setDiscrepancyNotes] = useState("");
  const [signNotes, setSignNotes] = useState("");
  const [signPin, setSignPin] = useState("");
  const [signing, setSigning] = useState(false);

  useEffect(() => {
    if (stagedAssetIds.length > 0 && stagedActionMode === "transfer") {
      setSelectedAssetIds(stagedAssetIds);
      setCreateOpen(true);
      clearStagedAssets();
    }
  }, [stagedAssetIds, stagedActionMode, clearStagedAssets]);

  const loadTransfers = async () => {
    setLoading(true);
    try {
      const list = await api.listTransfers(null, statusFilter || null);
      setTransfers(list);
    } catch (err) {
      addToast("error", "Could not load transfers", extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadTransfers();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [statusFilter, dataRevision]);

  useEffect(() => {
    if (!createOpen || !originSiteId) return;
    api
      .queryAssets({
        search: null,
        site_id: originSiteId,
        status: "in_vault",
        category: null,
        caliber_id: null,
        manufacturer_id: null,
        group_id: null,
        filter_ast: null,
        sort_by: "asset_tag",
        sort_dir: "asc",
        limit: 500,
        offset: 0,
      })
      .then((r) => setSiteAssets(r.items))
      .catch(() => setSiteAssets([]));
  }, [createOpen, originSiteId]);

  const openSignModal = (
    tr: SiteTransferDto,
    stage: "origin_approve" | "receive" | "return_temp" | "cancel"
  ) => {
    setSignModalTransfer(tr);
    setSignStage(stage);
    setVerifiedIds(tr.items.map((i) => i.asset_id));
    setDestLocationId("");
    setDiscrepancyNotes("");
    setSignNotes("");
    setSignPin("");
    const targetSiteId = stage === "return_temp" ? tr.origin_site_id : tr.dest_site_id;
    api
      .listSiteLocations(targetSiteId)
      .then(setDestLocations)
      .catch(() => setDestLocations([]));
  };

  const handleCreateTransfer = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!originSiteId || !destSiteId || originSiteId === destSiteId) {
      addToast("warning", "Choose Distinct Sites", "Origin and destination sites must be different.");
      return;
    }
    if (selectedAssetIds.length === 0) {
      addToast("warning", "Select Equipment", "Pick at least one in-vault asset to transfer.");
      return;
    }
    setCreating(true);
    try {
      const reminders = reminderDaysText
        .split(",")
        .map((s) => Number(s.trim()))
        .filter((n) => Number.isFinite(n) && n > 0);
      await api.createTransfer({
        client_op_id: newClientOpId(),
        transfer_type: transferType,
        origin_site_id: originSiteId,
        dest_site_id: destSiteId,
        asset_ids: selectedAssetIds,
        expires_at: transferType === "temporary" && expiresAt ? `${expiresAt}T17:00:00Z` : null,
        reminder_days: transferType === "temporary" ? reminders : null,
        notes: createNotes.trim() || null,
        signer_pin: createPin.trim() || null,
      });
      addToast(
        "success",
        "Batch Transfer Initiated",
        "Awaiting Origin Supervisor counter-signature before dispatch."
      );
      setCreateOpen(false);
      setSelectedAssetIds([]);
      setCreateNotes("");
      setCreatePin("");
      bumpDataRevision();
      await loadTransfers();
    } catch (err) {
      addToast("error", "Transfer Creation Failed", extractErrorMessage(err));
    } finally {
      setCreating(false);
    }
  };

  const handleSignSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!signModalTransfer) return;
    setSigning(true);
    try {
      await api.signTransfer({
        client_op_id: newClientOpId(),
        transfer_id: signModalTransfer.id,
        row_version: signModalTransfer.row_version,
        stage: signStage,
        verified_asset_ids: verifiedIds,
        dest_location_id: destLocationId || null,
        discrepancy_notes: discrepancyNotes.trim() || null,
        notes: signNotes.trim() || null,
        signer_pin: signPin.trim() || null,
      });
      addToast("success", "Transfer Sign-Off Recorded", `Transfer ${signModalTransfer.transfer_number} updated.`);
      setSignModalTransfer(null);
      bumpDataRevision();
      await loadTransfers();
    } catch (err) {
      addToast("error", "Sign-Off Failed", extractErrorMessage(err));
    } finally {
      setSigning(false);
    }
  };

  const handleExportManifest = async (tr: SiteTransferDto) => {
    try {
      const path = await pickExportSavePath(`Transfer-Manifest-${tr.transfer_number}`, "pdf");
      if (!path) return;
      await api.exportTransferManifestPdf(tr.id, path);
      addToast("success", "Manifest PDF Saved", `Saved official manifest to ${path}`);
    } catch (err) {
      addToast("error", "PDF Export Failed", extractErrorMessage(err));
    }
  };

  const stageTitle = useMemo(() => {
    switch (signStage) {
      case "origin_approve":
        return "Step 2: Origin Supervisor Counter-Signature & Dispatch";
      case "receive":
        return "Step 3: Receiving Custodian Scan-Verify & Final Sign-Off";
      case "return_temp":
        return "Return Temporary Transfer to Origin Vault";
      case "cancel":
        return "Cancel Pending Transfer";
    }
  }, [signStage]);

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
            Site-to-Site Batch Transfers
          </h1>
          <p className="text-sm text-slate-600 dark:text-slate-400">
            Temporary loans with automatic return reminders, or permanent transfers protected by strict Double-Confirmation Sign-Off.
          </p>
        </div>

        <div className="flex items-center gap-2.5">
          <select
            className="input-field w-48"
            value={statusFilter}
            onChange={(e) => setStatusFilter(e.target.value)}
          >
            <option value="">All Transfer Statuses</option>
            <option value="pending_origin_approval">Awaiting Supervisor Sign-Off</option>
            <option value="in_transit">In Transit</option>
            <option value="active_temp">Active Temp Transfer</option>
            <option value="completed">Completed</option>
            <option value="returned">Returned</option>
            <option value="discrepancy">Discrepancy Flagged</option>
          </select>
          <button type="button" onClick={loadTransfers} className="btn-secondary">
            <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
          </button>
          <button
            type="button"
            disabled={sites.length < 2}
            onClick={() => {
              setOriginSiteId(sites[0]?.id ?? "");
              setDestSiteId(sites[1]?.id ?? "");
              setCreateOpen(true);
            }}
            className="btn-primary"
            title={sites.length < 2 ? "Add a second storage site in Sites & Locations first" : undefined}
          >
            <Plus className="h-4 w-4" />
            Start Batch Transfer
          </button>
        </div>
      </div>

      {sites.length < 2 && (
        <div className="rounded-xl border border-amber-300 bg-amber-50 p-4 text-sm text-amber-900 dark:border-amber-800 dark:bg-amber-950/40 dark:text-amber-200">
          You currently have only 1 storage site configured. Add a second site in{" "}
          <strong>Sites &amp; Locations</strong> to transfer equipment between vaults.
        </div>
      )}

      {/* Transfers List */}
      {loading ? (
        <div className="flex items-center justify-center py-16 text-slate-500">
          <Loader2 className="h-6 w-6 animate-spin" />
        </div>
      ) : transfers.length === 0 ? (
        <div className="card p-12 text-center">
          <ArrowRightLeft className="mx-auto h-10 w-10 text-slate-300" />
          <h3 className="mt-3 text-base font-semibold text-slate-800 dark:text-slate-200">
            No Site Transfers Yet
          </h3>
          <p className="mt-1 text-xs text-slate-500">
            Start a temporary or permanent batch transfer to move equipment between storage sites with full chain-of-custody signatures.
          </p>
        </div>
      ) : (
        <div className="space-y-4">
          {transfers.map((tr) => {
            const days = daysUntil(tr.expires_at);
            return (
              <div key={tr.id} className="card overflow-hidden">
                <div className="flex flex-wrap items-start justify-between gap-4 border-b border-slate-200 bg-slate-50/80 px-5 py-4 dark:border-slate-800 dark:bg-slate-900/90">
                  <div>
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-mono text-sm font-semibold text-mo-navy dark:text-teal-300">
                        {tr.transfer_number}
                      </span>
                      <StatusBadge status={tr.status} size="md" />
                      <span
                        className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${
                          tr.transfer_type === "temporary"
                            ? "bg-slate-100 text-slate-800 dark:bg-slate-950 dark:text-slate-200"
                            : "bg-slate-200 text-slate-800 dark:bg-slate-800 dark:text-slate-200"
                        }`}
                      >
                        {tr.transfer_type} Transfer
                      </span>
                      {tr.transfer_type === "temporary" && tr.expires_at && (
                        <span
                          className={`inline-flex items-center gap-1 rounded-full px-2.5 py-0.5 text-xs font-semibold ${
                            tr.is_overdue
                              ? "bg-red-100 text-red-800"
                              : tr.is_expiring_soon
                              ? "bg-amber-100 text-amber-900"
                              : "bg-emerald-100 text-emerald-800"
                          }`}
                        >
                          <Clock className="h-3 w-3" />
                          Return by {formatDate(tr.expires_at)}
                          {days !== null
                            ? days < 0
                              ? ` (${Math.abs(days)}d OVERDUE)`
                              : ` (${days}d left)`
                            : ""}
                        </span>
                      )}
                    </div>

                    <div className="mt-2 flex items-center gap-2 text-base font-semibold text-slate-900 dark:text-white">
                      <span>{tr.origin_site_name}</span>
                      <ArrowRight className="h-4 w-4 text-teal-700 dark:text-teal-300" />
                      <span>{tr.dest_site_name}</span>
                      <span className="text-xs font-semibold text-slate-500">
                        ({tr.items.length} asset{tr.items.length === 1 ? "" : "s"})
                      </span>
                    </div>
                  </div>

                  {/* Stage Action Buttons */}
                  <div className="flex flex-wrap items-center gap-2">
                    <button
                      type="button"
                      onClick={() => handleExportManifest(tr)}
                      className="btn-secondary btn-sm"
                    >
                      <FileText className="h-3.5 w-3.5" />
                      PDF Manifest
                    </button>

                    {tr.status === "pending_origin_approval" && (
                      <>
                        <button
                          type="button"
                          onClick={() => openSignModal(tr, "origin_approve")}
                          className="btn-primary btn-sm"
                        >
                          <ShieldCheck className="h-3.5 w-3.5" />
                          Supervisor Counter-Sign &amp; Dispatch
                        </button>
                        <button
                          type="button"
                          onClick={() => openSignModal(tr, "cancel")}
                          className="btn-secondary btn-sm text-red-700"
                        >
                          <XCircle className="h-3.5 w-3.5" />
                          Cancel
                        </button>
                      </>
                    )}

                    {tr.status === "in_transit" && (
                      <button
                        type="button"
                        onClick={() => openSignModal(tr, "receive")}
                        className="btn-gold btn-sm"
                      >
                        <CheckCircle2 className="h-3.5 w-3.5" />
                        Receive &amp; Final Sign-Off
                      </button>
                    )}

                    {tr.status === "active_temp" && (
                      <button
                        type="button"
                        onClick={() => openSignModal(tr, "return_temp")}
                        className="btn-primary btn-sm"
                      >
                        <RotateCcw className="h-3.5 w-3.5" />
                        Record Return to Origin
                      </button>
                    )}
                  </div>
                </div>

                {/* 3-Step Double-Confirmation Signature Progress */}
                <div className="grid grid-cols-1 gap-3 border-b border-slate-100 bg-white px-5 py-3 text-xs dark:border-slate-800 dark:bg-slate-900 md:grid-cols-3">
                  <div className="rounded-lg border border-emerald-200 bg-emerald-50/50 p-2.5 dark:border-emerald-900/50 dark:bg-emerald-950/20">
                    <div className="text-xs font-semibold text-emerald-700 dark:text-emerald-300">
                      1. Initiator Signed
                    </div>
                    <div className="mt-0.5 font-semibold text-slate-900 dark:text-white">
                      {tr.initiator_name}
                    </div>
                    <div className="text-xs text-slate-500">
                      {formatDateTime(tr.initiator_signed_at)}
                    </div>
                  </div>

                  <div
                    className={`rounded-lg border p-2.5 ${
                      tr.origin_approved_at
                        ? "border-emerald-200 bg-emerald-50/50 dark:border-emerald-900/50 dark:bg-emerald-950/20"
                        : "border-dashed border-amber-300 bg-amber-50/40 dark:border-amber-900/50 dark:bg-amber-950/15"
                    }`}
                  >
                    <div className="text-xs font-semibold text-slate-500">
                      2. Origin Supervisor Counter-Sign
                    </div>
                    <div className="mt-0.5 font-semibold text-slate-900 dark:text-white">
                      {tr.origin_approver_name || "Pending Counter-Signature"}
                    </div>
                    <div className="text-xs text-slate-500">
                      {tr.origin_approved_at ? formatDateTime(tr.origin_approved_at) : "Required before transit"}
                    </div>
                  </div>

                  <div
                    className={`rounded-lg border p-2.5 ${
                      tr.received_at
                        ? "border-emerald-200 bg-emerald-50/50 dark:border-emerald-900/50 dark:bg-emerald-950/20"
                        : "border-dashed border-slate-200 bg-slate-50/40 dark:border-slate-800 dark:bg-slate-800/30"
                    }`}
                  >
                    <div className="text-xs font-semibold text-slate-500">
                      3. Receiving Custodian Sign-Off
                    </div>
                    <div className="mt-0.5 font-semibold text-slate-900 dark:text-white">
                      {tr.receiver_name || "Awaiting Physical Receipt"}
                    </div>
                    <div className="text-xs text-slate-500">
                      {tr.received_at ? formatDateTime(tr.received_at) : "Scan-verify all serials"}
                    </div>
                  </div>
                </div>

                {/* Manifest Items */}
                <details className="disclosure px-5" open={tr.items.some(item => Boolean(item.discrepancy_notes))}>
                  <summary>Manifest · {tr.items.length} assets
                    {tr.items.some(item => Boolean(item.discrepancy_notes)) && <span className="text-red-700 dark:text-red-300">Discrepancy</span>}
                  </summary>
                  <div className="flex flex-wrap gap-2 pb-3">
                    {tr.items.map((item) => (
                      <div
                        key={item.id}
                        className="inline-flex items-center gap-2 rounded-lg border border-slate-200 bg-slate-50 px-3 py-1.5 text-xs dark:border-slate-800 dark:bg-slate-800/40"
                      >
                        <span className="font-mono font-semibold text-mo-navy dark:text-teal-300">
                          {item.asset_tag}
                        </span>
                        <span className="text-slate-700 dark:text-slate-300">{item.model}</span>
                        <span className="font-mono text-xs text-slate-400">
                          ({item.serial_number})
                        </span>
                        {item.received_verified && (
                          <CheckCircle2 className="h-3.5 w-3.5 text-emerald-600" />
                        )}
                        {item.discrepancy_notes && (
                          <span className="inline-flex items-center gap-1 font-semibold text-red-600">
                            <AlertTriangle className="h-3 w-3" />
                            {item.discrepancy_notes}
                          </span>
                        )}
                      </div>
                    ))}
                  </div>
                </details>
              </div>
            );
          })}
        </div>
      )}

      {/* Create Transfer Wizard Modal */}
      <Modal
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        title="Start Site-to-Site Batch Transfer"
        subtitle="Creates Step 1 (Initiator Signature) and routes the manifest to the Origin Supervisor for counter-signature."
        size="lg"
      >
        <form onSubmit={handleCreateTransfer} className="space-y-4">
          <div className="grid grid-cols-2 gap-3">
            <button
              type="button"
              onClick={() => setTransferType("temporary")}
              className={`rounded-xl border-2 p-3.5 text-left transition ${
                transferType === "temporary"
                  ? "border-mo-navy bg-mo-navy/5 dark:border-mo-gold dark:bg-mo-gold/10"
                  : "border-slate-200 dark:border-slate-800"
              }`}
            >
              <div className="text-sm font-semibold">Temporary Transfer (Loan)</div>
              <div className="mt-0.5 text-xs text-slate-500">
                Includes return deadline and automated countdown reminders.
              </div>
            </button>
            <button
              type="button"
              onClick={() => setTransferType("permanent")}
              className={`rounded-xl border-2 p-3.5 text-left transition ${
                transferType === "permanent"
                  ? "border-mo-navy bg-mo-navy/5 dark:border-mo-gold dark:bg-mo-gold/10"
                  : "border-slate-200 dark:border-slate-800"
              }`}
            >
              <div className="text-sm font-semibold">Permanent Site Reassignment</div>
              <div className="mt-0.5 text-xs text-slate-500">
                Permanently moves vault ownership after double-confirmation sign-off.
              </div>
            </button>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div>
              <label className="field-label">Origin Site (Sending) *</label>
              <select
                className="input-field"
                value={originSiteId}
                onChange={(e) => {
                  setOriginSiteId(e.target.value);
                  setSelectedAssetIds([]);
                }}
              >
                {sites.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name} ({s.code})
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="field-label">Destination Site (Receiving) *</label>
              <select
                className="input-field"
                value={destSiteId}
                onChange={(e) => setDestSiteId(e.target.value)}
              >
                {sites.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name} ({s.code})
                  </option>
                ))}
              </select>
            </div>
          </div>

          {transferType === "temporary" && (
            <div className="grid grid-cols-1 gap-3 rounded-xl border border-slate-200 bg-slate-50/50 p-3.5 dark:border-slate-900 dark:bg-slate-950/30 md:grid-cols-2">
              <div>
                <label className="field-label">Scheduled Return Expiration Date *</label>
                <input
                  type="date"
                  required
                  className="input-field"
                  value={expiresAt}
                  onChange={(e) => setExpiresAt(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">Reminder Alert Days Before Expiry</label>
                <input
                  type="text"
                  className="input-field"
                  placeholder="7, 3, 1"
                  value={reminderDaysText}
                  onChange={(e) => setReminderDaysText(e.target.value)}
                />
              </div>
            </div>
          )}

          <div>
            <label className="field-label">
              Select In-Vault Equipment at Origin ({selectedAssetIds.length} Selected) *
            </label>
            <div className="max-h-48 space-y-1.5 overflow-y-auto rounded-lg border border-slate-200 p-2.5 dark:border-slate-800">
              {siteAssets.length === 0 ? (
                <div className="py-4 text-center text-xs text-slate-500">
                  No in-vault assets available at the selected origin site.
                </div>
              ) : (
                siteAssets.map((a) => {
                  const checked = selectedAssetIds.includes(a.id);
                  return (
                    <label
                      key={a.id}
                      className="flex cursor-pointer items-center gap-2.5 rounded-md px-2 py-1.5 text-xs hover:bg-slate-50 dark:hover:bg-slate-800"
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() =>
                          setSelectedAssetIds((prev) =>
                            prev.includes(a.id)
                              ? prev.filter((x) => x !== a.id)
                              : [...prev, a.id]
                          )
                        }
                      />
                      <span className="font-mono font-semibold">{a.asset_tag}</span>
                      <span>
                        {a.manufacturer_name} {a.model}
                      </span>
                      <span className="font-mono text-slate-400">({a.serial_number})</span>
                    </label>
                  );
                })
              )}
            </div>
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
            <div className="md:col-span-2">
              <label className="field-label">Transfer Purpose / Transport Notes</label>
              <input
                type="text"
                className="input-field"
                placeholder="e.g. Regional SWAT training exercise, courier badge #442"
                value={createNotes}
                onChange={(e) => setCreateNotes(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label flex items-center gap-1">
                <KeyRound className="h-3 w-3" /> Initiator PIN
              </label>
              <input
                type="password"
                inputMode="numeric"
                className="input-field font-mono"
                placeholder="Optional PIN"
                value={createPin}
                onChange={(e) => setCreatePin(e.target.value)}
              />
            </div>
          </div>

          <div className="flex justify-end gap-2 border-t border-slate-200 pt-4 dark:border-slate-800">
            <button type="button" className="btn-secondary" onClick={() => setCreateOpen(false)}>
              Cancel
            </button>
            <button type="submit" disabled={creating} className="btn-primary">
              {creating ? <Loader2 className="h-4 w-4 animate-spin" /> : <ShieldCheck className="h-4 w-4" />}
              Initiate &amp; Sign Transfer Manifest
            </button>
          </div>
        </form>
      </Modal>

      {/* Double-Confirmation Sign-Off Modal */}
      <Modal
        open={Boolean(signModalTransfer)}
        onClose={() => setSignModalTransfer(null)}
        title={stageTitle}
        subtitle={
          signModalTransfer
            ? `${signModalTransfer.transfer_number}: ${signModalTransfer.origin_site_name} → ${signModalTransfer.dest_site_name}`
            : undefined
        }
        size="md"
      >
        {signModalTransfer && (
          <form onSubmit={handleSignSubmit} className="space-y-4">
            {signStage !== "cancel" && (
              <div>
                <label className="field-label">
                  Physically Verify Each Serial Number ({verifiedIds.length}/
                  {signModalTransfer.items.length} Checked)
                </label>
                <div className="max-h-52 space-y-1.5 overflow-y-auto rounded-lg border border-slate-200 p-2.5 dark:border-slate-800">
                  {signModalTransfer.items.map((item) => {
                    const checked = verifiedIds.includes(item.asset_id);
                    return (
                      <label
                        key={item.id}
                        className="flex cursor-pointer items-center gap-2.5 rounded-md px-2 py-1.5 text-xs hover:bg-slate-50 dark:hover:bg-slate-800"
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          onChange={() =>
                            setVerifiedIds((prev) =>
                              prev.includes(item.asset_id)
                                ? prev.filter((x) => x !== item.asset_id)
                                : [...prev, item.asset_id]
                            )
                          }
                        />
                        <span className="font-mono font-semibold text-mo-navy dark:text-teal-300">
                          {item.asset_tag}
                        </span>
                        <span className="font-semibold">{item.model}</span>
                        <span className="font-mono text-slate-500">S/N: {item.serial_number}</span>
                      </label>
                    );
                  })}
                </div>
              </div>
            )}

            {(signStage === "receive" || signStage === "return_temp") &&
              destLocations.length > 0 && (
                <div>
                  <label className="field-label">Place Into Receiving Vault / Rack Location</label>
                  <select
                    className="input-field"
                    value={destLocationId}
                    onChange={(e) => setDestLocationId(e.target.value)}
                  >
                    <option value="">Main Vault (Default)</option>
                    {destLocations.map((loc) => (
                      <option key={loc.id} value={loc.id}>
                        [{loc.location_type.toUpperCase()}] {loc.name} ({loc.code})
                      </option>
                    ))}
                  </select>
                </div>
              )}

            {signStage !== "cancel" && (
              <div>
                <label className="field-label">Discrepancy Notes (Leave blank if all items match)</label>
                <input
                  type="text"
                  className="input-field"
                  placeholder="Report any missing magazine, damage, or serial mismatch..."
                  value={discrepancyNotes}
                  onChange={(e) => setDiscrepancyNotes(e.target.value)}
                />
              </div>
            )}

            <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
              <div className="md:col-span-2">
                <label className="field-label">Sign-Off Notes</label>
                <input
                  type="text"
                  className="input-field"
                  placeholder="Official confirmation remarks..."
                  value={signNotes}
                  onChange={(e) => setSignNotes(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label flex items-center gap-1">
                  <KeyRound className="h-3 w-3" /> Signer PIN
                </label>
                <input
                  type="password"
                  inputMode="numeric"
                  className="input-field font-mono"
                  placeholder="Optional PIN"
                  value={signPin}
                  onChange={(e) => setSignPin(e.target.value)}
                />
              </div>
            </div>

            <div className="flex justify-end gap-2 border-t border-slate-200 pt-4 dark:border-slate-800">
              <button
                type="button"
                className="btn-secondary"
                onClick={() => setSignModalTransfer(null)}
              >
                Cancel
              </button>
              <button
                type="submit"
                disabled={signing}
                className={signStage === "cancel" ? "btn-danger" : "btn-primary"}
              >
                {signing ? <Loader2 className="h-4 w-4 animate-spin" /> : <CheckCircle2 className="h-4 w-4" />}
                {signing ? "Signing..." : "Record Official Signature"}
              </button>
            </div>
          </form>
        )}
      </Modal>
    </div>
  );
};
