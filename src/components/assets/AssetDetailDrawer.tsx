import React, { useEffect, useRef, useState } from "react";
import {
  Archive,
  Camera,
  ClipboardCheck,
  Edit3,
  FileText,
  History,
  Image as ImageIcon,
  Layers,
  Loader2,
  Printer,
  RotateCcw,
  ShieldCheck,
  Smartphone,
  Monitor,
  Trash2,
  Upload,
  Wrench,
  X,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage, newClientOpId, pickExportSavePath } from "../../lib/api";
import {
  formatCategory,
  formatCurrency,
  formatDate,
  formatDateTime,
  formatNumber,
  shortHash,
} from "../../lib/format";
import {
  compressImageFile,
  formatBytes,
  formatPhotoType,
  PHOTO_TYPE_OPTIONS,
} from "../../lib/imageUtils";
import type {
  AssetDto,
  AssetPhotoDto,
  AuditEntryDto,
  ComponentHistoryDto,
  CustodyTransactionDto,
  RepairWorkOrderDto,
} from "../../types/models";
import { AssetBomPanel } from "../bom/AssetBomPanel";
import { ConfirmModal } from "../common/ConfirmModal";
import { Modal } from "../common/Modal";
import { ConditionBadge, StatusBadge } from "../common/StatusBadge";
import { AssetRegistrationModal } from "./AssetRegistrationModal";

export const AssetDetailDrawer: React.FC = () => {
  const {
    drawerAssetId,
    drawerInitialTab,
    closeAssetDrawer,
    stageAssetsForView,
    bumpDataRevision,
    addToast,
  } = useApp();

  const [tab, setTab] = useState<
    "overview" | "bom" | "repairs" | "photos" | "barcode" | "audit"
  >("overview");
  const [asset, setAsset] = useState<AssetDto | null>(null);
  const [loading, setLoading] = useState(false);
  const [custodyHistory, setCustodyHistory] = useState<CustodyTransactionDto[]>([]);
  const [repairs, setRepairs] = useState<RepairWorkOrderDto[]>([]);
  const [partHistory, setPartHistory] = useState<ComponentHistoryDto[]>([]);
  const [auditEntries, setAuditEntries] = useState<AuditEntryDto[]>([]);
  const [barcodeSvg, setBarcodeSvg] = useState<string>("");
  const [photos, setPhotos] = useState<AssetPhotoDto[]>([]);
  const [photoDataUrls, setPhotoDataUrls] = useState<Record<string, string>>({});
  const [loadingPhotos, setLoadingPhotos] = useState(false);
  const [uploadingPhoto, setUploadingPhoto] = useState(false);
  const [photoType, setPhotoType] = useState("general");
  const [photoCaption, setPhotoCaption] = useState("");
  const [lightboxPhoto, setLightboxPhoto] = useState<AssetPhotoDto | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [editOpen, setEditOpen] = useState(false);
  const [retireOpen, setRetireOpen] = useState(false);
  const [retiring, setRetiring] = useState(false);

  const loadAsset = async (id: string) => {
    setLoading(true);
    try {
      const a = await api.getAsset(id);
      setAsset(a);
    } catch (err) {
      addToast("error", "Could not open asset", extractErrorMessage(err));
      closeAssetDrawer();
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!drawerAssetId) {
      setAsset(null);
      setBarcodeSvg("");
      setPhotos([]);
      setPhotoDataUrls({});
      setLightboxPhoto(null);
      return;
    }
    setTab(drawerInitialTab);
    void loadAsset(drawerAssetId);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [drawerAssetId, drawerInitialTab]);

  const loadPhotos = async (assetId: string) => {
    setLoadingPhotos(true);
    try {
      const list = await api.listAssetPhotos(assetId);
      setPhotos(list);
      const urlMap: Record<string, string> = {};
      await Promise.all(
        list.map(async (p) => {
          try {
            urlMap[p.id] = await api.getAssetPhotoDataUrl(p.id);
          } catch {
            // ignore broken file
          }
        })
      );
      setPhotoDataUrls(urlMap);
    } catch (err) {
      addToast("error", "Could not load photos", extractErrorMessage(err));
    } finally {
      setLoadingPhotos(false);
    }
  };

  // Load tab-specific data lazily to keep memory footprint tiny
  useEffect(() => {
    if (!drawerAssetId) return;
    let active = true;
    if (tab === "overview") {
      api
        .listCustodyHistory(drawerAssetId, 30)
        .then((res) => {
          if (active) setCustodyHistory(res);
        })
        .catch(() => {});
    } else if (tab === "repairs") {
      Promise.all([
        api.listRepairWorkOrders(drawerAssetId, 50),
        api.getComponentHistory(drawerAssetId),
      ])
        .then(([wo, ph]) => {
          if (active) {
            setRepairs(wo);
            setPartHistory(ph);
          }
        })
        .catch(() => {});
    } else if (tab === "photos") {
      void loadPhotos(drawerAssetId);
    } else if (tab === "barcode") {
      api
        .generateBarcodeLabelsSvg([drawerAssetId])
        .then((svg) => {
          if (active) setBarcodeSvg(svg);
        })
        .catch(() => {});
    } else if (tab === "audit") {
      api
        .queryAuditLedger({
          entityType: null,
          entityId: drawerAssetId,
          actionType: null,
          limit: 100,
          offset: 0,
        })
        .then((entries) => {
          if (active) setAuditEntries(entries);
        })
        .catch(() => {});
    }
    return () => {
      active = false;
    };
  }, [drawerAssetId, tab]);

  // Escape key closes drawer
  useEffect(() => {
    if (!drawerAssetId) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !editOpen && !retireOpen) closeAssetDrawer();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [drawerAssetId, editOpen, retireOpen, closeAssetDrawer]);

  if (!drawerAssetId) return null;

  const handlePrintCustodyReceipt = async () => {
    if (!asset) return;
    try {
      const path = await pickExportSavePath(`Custody-Receipt-${asset.asset_tag}`, "pdf");
      if (!path) return;
      await api.exportCustodyReceiptPdf(asset.id, path);
      addToast("success", "Custody Receipt Saved", `PDF saved to ${path}`);
    } catch (err) {
      addToast("error", "PDF Export Failed", extractErrorMessage(err));
    }
  };

  const handleRetire = async ({ reason }: { reason: string }) => {
    if (!asset) return;
    setRetiring(true);
    try {
      const updated = await api.retireAsset(
        newClientOpId(),
        asset.id,
        asset.row_version,
        reason
      );
      setAsset(updated);
      setRetireOpen(false);
      bumpDataRevision();
      addToast("success", "Asset Retired", `${asset.asset_tag} has been decommissioned.`);
    } catch (err) {
      addToast("error", "Retire Failed", extractErrorMessage(err));
    } finally {
      setRetiring(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-40 flex justify-end bg-slate-950/50 backdrop-blur-[1px]"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) closeAssetDrawer();
      }}
    >
      <div className="flex h-full w-full max-w-4xl flex-col bg-white shadow-2xl dark:bg-slate-900">
        {/* Drawer Header */}
        <div className="flex items-start justify-between gap-4 border-b border-slate-200 bg-mo-navy px-6 py-4 text-white dark:border-slate-800 dark:bg-slate-950">
          {loading || !asset ? (
            <div className="flex items-center gap-2 py-2 text-sm">
              <Loader2 className="h-4 w-4 animate-spin" />
              Loading asset record...
            </div>
          ) : (
            <div>
              <div className="flex flex-wrap items-center gap-2">
                <span className="rounded bg-mo-gold px-2 py-0.5 font-mono text-xs font-semibold text-slate-950">
                  {asset.asset_tag}
                </span>
                <StatusBadge status={asset.status} size="md" />
                <ConditionBadge condition={asset.condition} />
                {asset.nfa_regulated && (
                  <span className="rounded bg-red-600 px-2 py-0.5 text-xs font-semibold text-white">
                    NFA Regulated
                  </span>
                )}
              </div>
              <h2 className="mt-1.5 text-xl font-semibold">
                {asset.manufacturer_name} {asset.model}
              </h2>
              <div className="mt-0.5 text-xs text-slate-300">
                {formatCategory(asset.category)} • Caliber:{" "}
                <strong>{asset.caliber_name || "N/A"}</strong> • Serial:{" "}
                <span className="font-mono font-semibold text-white">{asset.serial_number}</span>
              </div>
            </div>
          )}

          <button
            type="button"
            onClick={closeAssetDrawer}
            className="rounded-lg p-1.5 text-slate-300 hover:bg-white/10 hover:text-white"
            aria-label="Close detail drawer"
          >
            <X className="h-5 w-5" />
          </button>
        </div>

        {/* Action Strip */}
        {asset && (
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 bg-slate-50 px-6 py-2.5 dark:border-slate-800 dark:bg-slate-900/90">
            <div className="flex flex-wrap items-center gap-2">
              {asset.status === "in_vault" && (
                <button
                  type="button"
                  onClick={() => {
                    closeAssetDrawer();
                    stageAssetsForView("custody", [asset.id], "checkout");
                  }}
                  className="btn-primary btn-sm"
                >
                  <ClipboardCheck className="h-3.5 w-3.5" />
                  Sign Out to Officer
                </button>
              )}
              {asset.status === "checked_out" && (
                <button
                  type="button"
                  onClick={() => {
                    closeAssetDrawer();
                    stageAssetsForView("custody", [asset.id], "checkin");
                  }}
                  className="btn-primary btn-sm"
                >
                  <RotateCcw className="h-3.5 w-3.5" />
                  Return to Vault
                </button>
              )}
              <button
                type="button"
                onClick={handlePrintCustodyReceipt}
                className="btn-secondary btn-sm"
              >
                <FileText className="h-3.5 w-3.5" />
                PDF Custody Receipt
              </button>
              <button
                type="button"
                onClick={() => setEditOpen(true)}
                className="btn-secondary btn-sm"
              >
                <Edit3 className="h-3.5 w-3.5" />
                Edit Details
              </button>
            </div>
            {asset.status !== "retired" && (
              <button
                type="button"
                onClick={() => setRetireOpen(true)}
                className="inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-xs font-semibold text-red-700 hover:bg-red-50 dark:text-red-400 dark:hover:bg-red-950/50"
              >
                <Archive className="h-3.5 w-3.5" />
                Retire Asset
              </button>
            )}
          </div>
        )}

        {/* Tabs */}
        <div className="flex overflow-x-auto border-b border-slate-200 bg-white px-6 dark:border-slate-800 dark:bg-slate-900">
          {[
            { id: "overview" as const, label: "Overview & Custody", icon: ClipboardCheck },
            { id: "bom" as const, label: "Live BOM & Time-Travel", icon: Layers },
            { id: "repairs" as const, label: "Repair & Part History", icon: Wrench },
            { id: "photos" as const, label: `Photos (${photos.length})`, icon: Camera },
            { id: "barcode" as const, label: "QR / Barcode Label", icon: Printer },
            { id: "audit" as const, label: "Immutable Audit Trail", icon: ShieldCheck },
          ].map((t) => {
            const Icon = t.icon;
            const active = tab === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => setTab(t.id)}
                className={`inline-flex items-center gap-2 whitespace-nowrap border-b-2 px-4 py-3 text-xs font-semibold transition ${
                  active
                    ? "border-mo-navy text-mo-navy dark:border-mo-gold dark:text-teal-300"
                    : "border-transparent text-slate-500 hover:text-slate-800 dark:text-slate-400"
                }`}
              >
                <Icon className="h-3.5 w-3.5" />
                {t.label}
              </button>
            );
          })}
        </div>

        {/* Tab Body */}
        <div className="flex-1 overflow-y-auto p-6">
          {asset && tab === "overview" && (
            <div className="space-y-6">
              <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
                {[
                  { label: "Storage Site", val: asset.site_name },
                  { label: "Vault / Rack", val: asset.location_name || "Main Vault" },
                  { label: "Assigned Officer", val: asset.assigned_user_name || "In Vault" },
                  { label: "Total Rounds Fired", val: `${formatNumber(asset.round_count)} rds` },
                  {
                    label: "Barrel Length",
                    val: asset.barrel_length_in ? `${asset.barrel_length_in}"` : "—",
                  },
                  {
                    label: "Overall Length / Wt",
                    val: `${asset.overall_length_in ? `${asset.overall_length_in}"` : "—"} / ${
                      asset.weight_oz ? `${asset.weight_oz} oz` : "—"
                    }`,
                  },
                  { label: "Action / Finish", val: `${asset.action_type || "—"} • ${asset.finish || "—"}` },
                  {
                    label: "Acquisition",
                    val: `${formatDate(asset.acquisition_date)} (${formatCurrency(
                      asset.acquisition_cost
                    )})`,
                  },
                  { label: "Last Cleaned", val: formatDate(asset.last_cleaned_at) },
                  { label: "Last Inspected", val: formatDate(asset.last_inspected_at) },
                  { label: "Barcode Value", val: asset.barcode_value },
                  { label: "NFA Tax Stamp", val: asset.nfa_tax_stamp || "Not Applicable" },
                ].map((item) => (
                  <div
                    key={item.label}
                    className="rounded-lg border border-slate-200 bg-slate-50/70 p-3 dark:border-slate-800 dark:bg-slate-800/40"
                  >
                    <div className="text-xs font-semibold text-slate-400">{item.label}</div>
                    <div className="mt-0.5 text-xs font-semibold text-slate-900 dark:text-white">
                      {item.val}
                    </div>
                  </div>
                ))}
              </div>

              {asset.notes && (
                <div className="rounded-lg border border-slate-200 p-3.5 text-sm dark:border-slate-800">
                  <div className="text-xs font-semibold text-slate-400">Armory Notes</div>
                  <p className="mt-1 whitespace-pre-wrap text-slate-700 dark:text-slate-300">
                    {asset.notes}
                  </p>
                </div>
              )}

              <div>
                <h3 className="mb-2.5 flex items-center gap-2 text-sm font-semibold text-slate-900 dark:text-white">
                  <History className="h-4 w-4 text-mo-navy dark:text-teal-300" />
                  Recent Check-Out &amp; Return Logbook
                </h3>
                {custodyHistory.length === 0 ? (
                  <p className="rounded-lg border border-dashed border-slate-200 p-4 text-center text-xs text-slate-500 dark:border-slate-800">
                    No check-out or return transactions recorded for this asset yet.
                  </p>
                ) : (
                  <div className="space-y-2">
                    {custodyHistory.map((tx) => (
                      <div
                        key={tx.id}
                        className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-slate-200 p-3 text-xs dark:border-slate-800"
                      >
                        <div>
                          <span
                            className={`mr-2 inline-block rounded px-2 py-0.5 text-xs font-semibold ${
                              tx.action === "checkout"
                                ? "bg-slate-100 text-slate-800"
                                : "bg-emerald-100 text-emerald-800"
                            }`}
                          >
                            {tx.action === "checkout" ? "Signed Out" : "Returned to Vault"}
                          </span>
                          <strong>{tx.recipient_name}</strong>
                          {tx.recipient_badge ? ` (Badge #${tx.recipient_badge})` : ""}
                          {tx.purpose ? ` • ${tx.purpose}` : ""}
                          {tx.rounds_fired > 0 ? ` • ${tx.rounds_fired} rounds fired` : ""}
                          {tx.notes && <div className="mt-1 text-slate-500">{tx.notes}</div>}
                        </div>
                        <div className="text-right text-xs text-slate-500">
                          <div>{formatDateTime(tx.occurred_at)}</div>
                          <div>Clerk: {tx.actor_name}</div>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}

          {asset && tab === "bom" && (
            <AssetBomPanel
              asset={asset}
              onAssetUpdated={() => {
                void loadAsset(asset.id);
              }}
            />
          )}

          {asset && tab === "repairs" && (
            <div className="space-y-6">
              <div>
                <h3 className="mb-2.5 text-sm font-semibold text-slate-900 dark:text-white">
                  Repair Work Orders ({repairs.length})
                </h3>
                {repairs.length === 0 ? (
                  <p className="rounded-lg border border-dashed border-slate-200 p-4 text-center text-xs text-slate-500 dark:border-slate-800">
                    No repair work orders recorded.
                  </p>
                ) : (
                  <div className="space-y-2.5">
                    {repairs.map((wo) => (
                      <div
                        key={wo.id}
                        className="rounded-xl border border-slate-200 p-3.5 text-xs dark:border-slate-800"
                      >
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div className="flex items-center gap-2">
                            <span className="font-mono font-semibold text-mo-navy dark:text-teal-300">
                              {wo.work_order_number}
                            </span>
                            <StatusBadge status={wo.status} />
                            <span className="font-semibold text-slate-900 dark:text-white">
                              {wo.summary}
                            </span>
                          </div>
                          <span className="text-slate-500">{formatDateTime(wo.created_at)}</span>
                        </div>
                        <p className="mt-1.5 text-slate-600 dark:text-slate-300">
                          {wo.detailed_notes}
                        </p>
                        <div className="mt-2 flex flex-wrap gap-3 text-xs text-slate-500">
                          <span>Armorer: {wo.armorer_name}</span>
                          {wo.function_check_passed !== null && (
                            <span
                              className={
                                wo.function_check_passed
                                  ? "font-semibold text-emerald-700"
                                  : "font-semibold text-red-700"
                              }
                            >
                              Function Check: {wo.function_check_passed ? "PASSED" : "FAILED"}
                            </span>
                          )}
                          {wo.parts_cost ? <span>Parts: {formatCurrency(wo.parts_cost)}</span> : null}
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              <div>
                <h3 className="mb-2.5 text-sm font-semibold text-slate-900 dark:text-white">
                  Component Swap &amp; Maintenance Timeline ({partHistory.length})
                </h3>
                {partHistory.length === 0 ? (
                  <p className="rounded-lg border border-dashed border-slate-200 p-4 text-center text-xs text-slate-500 dark:border-slate-800">
                    No part-level history yet.
                  </p>
                ) : (
                  <div className="space-y-2">
                    {partHistory.map((h) => (
                      <div
                        key={h.id}
                        className="rounded-lg border border-slate-200 p-3 text-xs dark:border-slate-800"
                      >
                        <div className="flex justify-between gap-2">
                          <div>
                            <span className="mr-2 rounded bg-slate-100 px-1.5 py-0.5 font-mono text-xs font-semibold dark:bg-slate-800">
                              {h.action}
                            </span>
                            <strong>{h.component_name}</strong> ({h.part_code})
                          </div>
                          <span className="text-slate-500">{formatDateTime(h.occurred_at)}</span>
                        </div>
                        {h.old_part_summary && (
                          <div className="mt-1 text-red-700 dark:text-red-400">
                            Removed: {h.old_part_summary}
                          </div>
                        )}
                        {h.new_part_summary && (
                          <div className="mt-0.5 text-emerald-700 dark:text-emerald-400">
                            Installed: {h.new_part_summary}
                          </div>
                        )}
                        {h.notes && <div className="mt-1 text-slate-600 dark:text-slate-400">{h.notes}</div>}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}

          {asset && tab === "photos" && (
            <div className="space-y-5">
              {/* Upload / Snap Photo Card */}
              <div className="rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-800/40">
                <div className="mb-3 flex items-center justify-between gap-2">
                  <div>
                    <h3 className="text-sm font-semibold text-slate-900 dark:text-white">
                      Upload or Snap Asset Photo
                    </h3>
                    <p className="text-xs text-slate-500">
                      Photos are automatically compressed, hashed with SHA-256, and synced across desktops &amp; mobile tablets.
                    </p>
                  </div>
                </div>
                <div className="grid grid-cols-1 gap-3 md:grid-cols-12">
                  <div className="md:col-span-4">
                    <label className="field-label">Photo Type</label>
                    <select
                      className="input-field py-1.5 text-xs"
                      value={photoType}
                      onChange={(e) => setPhotoType(e.target.value)}
                    >
                      {PHOTO_TYPE_OPTIONS.map((o) => (
                        <option key={o.value} value={o.value}>
                          {o.label}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div className="md:col-span-5">
                    <label className="field-label">Caption / Notes (Optional)</label>
                    <input
                      type="text"
                      className="input-field py-1.5 text-xs"
                      placeholder="e.g. Receiver serial close-up, optic scratch..."
                      value={photoCaption}
                      onChange={(e) => setPhotoCaption(e.target.value)}
                    />
                  </div>
                  <div className="flex items-end md:col-span-3">
                    <input
                      ref={fileInputRef}
                      type="file"
                      accept="image/*"
                      capture="environment"
                      className="hidden"
                      onChange={async (e) => {
                        const file = e.target.files?.[0];
                        if (!file || !asset) return;
                        setUploadingPhoto(true);
                        try {
                          const compressed = await compressImageFile(file);
                          await api.uploadAssetPhoto({
                            client_op_id: newClientOpId(),
                            asset_id: asset.id,
                            file_name: compressed.fileName,
                            mime_type: compressed.mimeType,
                            data_base64: compressed.dataBase64,
                            caption: photoCaption.trim() || null,
                            photo_type: photoType,
                            source_device: "desktop",
                          });
                          setPhotoCaption("");
                          addToast("success", "Photo Added", "Photo saved and hashed to asset gallery.");
                          bumpDataRevision();
                          await loadPhotos(asset.id);
                        } catch (err) {
                          addToast("error", "Photo Upload Failed", extractErrorMessage(err));
                        } finally {
                          setUploadingPhoto(false);
                          if (fileInputRef.current) fileInputRef.current.value = "";
                        }
                      }}
                    />
                    <button
                      type="button"
                      disabled={uploadingPhoto}
                      onClick={() => fileInputRef.current?.click()}
                      className="btn-primary btn-sm w-full py-2"
                    >
                      {uploadingPhoto ? (
                        <Loader2 className="h-4 w-4 animate-spin" />
                      ) : (
                        <Upload className="h-4 w-4" />
                      )}
                      {uploadingPhoto ? "Uploading..." : "Upload / Snap Photo"}
                    </button>
                  </div>
                </div>
              </div>

              {/* Gallery Grid */}
              {loadingPhotos ? (
                <div className="flex items-center justify-center py-12 text-slate-500">
                  <Loader2 className="h-6 w-6 animate-spin" />
                </div>
              ) : photos.length === 0 ? (
                <div className="rounded-xl border border-dashed border-slate-300 p-10 text-center dark:border-slate-700">
                  <ImageIcon className="mx-auto h-10 w-10 text-slate-300" />
                  <div className="mt-2 text-sm font-semibold text-slate-700 dark:text-slate-300">
                    No Photos Attached Yet
                  </div>
                  <p className="mt-1 text-xs text-slate-500">
                    Upload a photo above or snap one right from an iPad/iPhone using the Mobile Companion app.
                  </p>
                </div>
              ) : (
                <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
                  {photos.map((p) => {
                    const src = photoDataUrls[p.id];
                    return (
                      <div
                        key={p.id}
                        className="card flex flex-col overflow-hidden"
                      >
                        <button
                          type="button"
                          onClick={() => setLightboxPhoto(p)}
                          className="relative aspect-[4/3] w-full overflow-hidden bg-slate-100 dark:bg-slate-800"
                        >
                          {src ? (
                            <img
                              src={src}
                              alt={p.caption || p.file_name}
                              className="h-full w-full object-cover transition hover:scale-105"
                            />
                          ) : (
                            <div className="flex h-full items-center justify-center text-xs text-slate-400">
                              Preview unavailable
                            </div>
                          )}
                          <span className="absolute left-2 top-2 rounded-full bg-mo-navy/90 px-2 py-0.5 text-xs font-semibold text-white">
                            {formatPhotoType(p.photo_type)}
                          </span>
                          <span className="absolute right-2 top-2 inline-flex items-center gap-1 rounded-full bg-black/70 px-2 py-0.5 text-xs font-semibold text-white">
                            {p.source_device === "mobile" ? (
                              <Smartphone className="h-2.5 w-2.5" />
                            ) : (
                              <Monitor className="h-2.5 w-2.5" />
                            )}
                            {p.source_device}
                          </span>
                        </button>
                        <div className="flex flex-1 flex-col justify-between p-3 text-xs">
                          <div>
                            <div className="font-semibold text-slate-900 dark:text-white">
                              {p.caption || p.file_name}
                            </div>
                            <div className="mt-1 text-xs text-slate-500">
                              By {p.captured_by_name} • {formatDateTime(p.captured_at)}
                            </div>
                            <div className="mt-0.5 font-mono text-xs text-slate-400">
                              {formatBytes(p.byte_size)} • SHA {shortHash(p.sha256)}
                            </div>
                          </div>
                          <div className="mt-2.5 flex justify-end border-t border-slate-100 pt-2 dark:border-slate-800">
                            <button
                              type="button"
                              onClick={async () => {
                                if (!window.confirm("Archive this photo? It remains recorded in the audit ledger.")) return;
                                try {
                                  await api.archiveAssetPhoto(newClientOpId(), p.id);
                                  addToast("info", "Photo Archived", "Removed from active gallery.");
                                  await loadPhotos(asset.id);
                                } catch (err) {
                                  addToast("error", "Archive Failed", extractErrorMessage(err));
                                }
                              }}
                              className="inline-flex items-center gap-1 text-xs font-semibold text-red-700 hover:underline dark:text-red-400"
                            >
                              <Trash2 className="h-3 w-3" />
                              Archive
                            </button>
                          </div>
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}

              {/* Full-Size Lightbox Modal */}
              <Modal
                open={Boolean(lightboxPhoto)}
                onClose={() => setLightboxPhoto(null)}
                title={lightboxPhoto ? `${formatPhotoType(lightboxPhoto.photo_type)} — ${asset.asset_tag}` : ""}
                subtitle={
                  lightboxPhoto
                    ? `${lightboxPhoto.caption || lightboxPhoto.file_name} • Captured by ${lightboxPhoto.captured_by_name} (${lightboxPhoto.source_device}) on ${formatDateTime(lightboxPhoto.captured_at)}`
                    : undefined
                }
                size="xl"
              >
                {lightboxPhoto && photoDataUrls[lightboxPhoto.id] && (
                  <div className="text-center">
                    <img
                      src={photoDataUrls[lightboxPhoto.id]}
                      alt={lightboxPhoto.caption || lightboxPhoto.file_name}
                      className="mx-auto max-h-[70vh] rounded-lg border border-slate-200 object-contain dark:border-slate-700"
                    />
                  </div>
                )}
              </Modal>
            </div>
          )}

          {asset && tab === "barcode" && (
            <div className="space-y-4">
              <div className="flex items-center justify-between">
                <div>
                  <h3 className="text-sm font-semibold">Printable QR &amp; Code-128 Barcode Label</h3>
                  <p className="text-xs text-slate-500">
                    Stick on rifle stock, case, or vault shelf hook for instant USB scanning.
                  </p>
                </div>
                <button
                  type="button"
                  disabled={!barcodeSvg}
                  onClick={() => window.print()}
                  className="btn-primary btn-sm"
                >
                  <Printer className="h-4 w-4" />
                  Print Label
                </button>
              </div>
              {barcodeSvg ? (
                <div
                  id="printable-barcode-area"
                  className="overflow-auto rounded-xl border border-slate-200 bg-white p-6 text-center"
                  dangerouslySetInnerHTML={{ __html: barcodeSvg }}
                />
              ) : (
                <div className="py-12 text-center text-xs text-slate-500">Generating label...</div>
              )}
            </div>
          )}

          {asset && tab === "audit" && (
            <div className="space-y-2.5">
              {auditEntries.length === 0 ? (
                <p className="py-8 text-center text-xs text-slate-500">No audit entries found.</p>
              ) : (
                auditEntries.map((ae) => (
                  <div
                    key={ae.seq_id}
                    className="rounded-lg border border-slate-200 p-3 text-xs dark:border-slate-800"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div>
                        <span className="mr-2 font-mono font-semibold text-slate-400">
                          #{ae.seq_id}
                        </span>
                        <span className="rounded bg-mo-navy/10 px-2 py-0.5 font-mono text-xs font-semibold text-mo-navy dark:bg-mo-gold/20 dark:text-teal-300">
                          {ae.action_type}
                        </span>
                        <span className="ml-2 font-semibold text-slate-900 dark:text-white">
                          {ae.summary}
                        </span>
                      </div>
                      <span className="text-slate-500">{formatDateTime(ae.occurred_at)}</span>
                    </div>
                    <div className="mt-1.5 flex flex-wrap items-center justify-between text-xs text-slate-500">
                      <span>Actor: {ae.actor_name}</span>
                      <span className="font-mono">SHA-256: {shortHash(ae.entry_hash)}</span>
                    </div>
                  </div>
                ))
              )}
            </div>
          )}
        </div>
      </div>

      {asset && (
        <>
          <AssetRegistrationModal
            open={editOpen}
            onClose={() => setEditOpen(false)}
            editingAsset={asset}
            onSaved={(updated) => setAsset(updated)}
          />
          <ConfirmModal
            open={retireOpen}
            onClose={() => setRetireOpen(false)}
            title={`Retire Asset ${asset.asset_tag}?`}
            description="Retiring marks this asset as decommissioned and removes it from active vault rotation. Its full history remains permanently locked in the audit ledger."
            confirmLabel="Retire Asset"
            danger
            requireReason
            reasonLabel="Decommission / Retirement Reason"
            busy={retiring}
            onConfirm={handleRetire}
          />
        </>
      )}
    </div>
  );
};
