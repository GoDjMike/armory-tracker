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
  Monitor,
  Printer,
  RotateCcw,
  ShieldCheck,
  Smartphone,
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
import { DraggableDrawer } from "../ui/DraggableDrawer";
import { PopoverMenu } from "../ui/PopoverMenu";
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

  useEffect(() => {
    if (!drawerAssetId) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !editOpen && !retireOpen && !lightboxPhoto) {
        closeAssetDrawer();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [drawerAssetId, editOpen, retireOpen, lightboxPhoto, closeAssetDrawer]);

  if (!drawerAssetId) return null;

  const handlePrintCustodyReceipt = async () => {
    if (!asset) return;
    try {
      const path = await pickExportSavePath(`Custody-Receipt-${asset.asset_tag}`, "pdf");
      if (!path) return;
      await api.exportCustodyReceiptPdf(asset.id, path);
      addToast("success", "Custody receipt saved", `PDF saved to ${path}.`);
    } catch (err) {
      addToast("error", "PDF export failed", extractErrorMessage(err));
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
      addToast("success", "Asset retired", `${asset.asset_tag} has been decommissioned.`);
    } catch (err) {
      addToast("error", "Retire failed", extractErrorMessage(err));
    } finally {
      setRetiring(false);
    }
  };

  return (
    <>
      <DraggableDrawer
        open={Boolean(drawerAssetId)}
        onClose={closeAssetDrawer}
        ariaLabel={asset ? `Asset details for ${asset.asset_tag}` : "Asset details"}
        maxWidthClass="max-w-3xl"
      >
        {/* Drawer Header */}
        <div className="flex items-start justify-between gap-4 border-b border-line-subtle bg-surface-elevated px-6 py-5">
          {loading || !asset ? (
            <div className="flex items-center gap-2 py-2 text-sm text-ink-secondary">
              <Loader2 className="h-4 w-4 animate-spin text-accent-text" />
              Loading asset record…
            </div>
          ) : (
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <span className="squircle-inner border border-accent-soft-border bg-accent-soft px-2 py-0.5 font-mono text-xs font-bold text-accent-text">
                  {asset.asset_tag}
                </span>
                <StatusBadge status={asset.status} size="md" />
                <ConditionBadge condition={asset.condition} />
                {asset.nfa_regulated && (
                  <span className="rounded border border-signal-danger-border bg-signal-danger-bg px-2 py-0.5 font-mono text-[10px] font-bold tracking-wider text-signal-danger-text">
                    NFA REGULATED
                  </span>
                )}
              </div>
              <h2 className="mt-2 text-xl font-semibold tracking-tight text-ink-primary">
                {asset.manufacturer_name} {asset.model}
              </h2>
              <div className="mt-0.5 text-xs text-ink-secondary">
                {formatCategory(asset.category)} · {asset.caliber_name || "No caliber"} · S/N{" "}
                <span className="font-mono font-semibold text-ink-primary">
                  {asset.serial_number}
                </span>
              </div>
            </div>
          )}

          <button
            type="button"
            onClick={closeAssetDrawer}
            className="btn-ghost squircle-inner border border-line-subtle p-1.5"
            aria-label="Close detail drawer"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* Action Strip (Hick's Law: primary task first, secondary options in JTBD overflow) */}
        {asset && (
          <div className="flex flex-wrap items-center justify-between gap-2 border-b border-line-subtle bg-surface-raised px-6 py-2.5">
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
                  Sign out to officer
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
                  Return to vault
                </button>
              )}
              <button
                type="button"
                onClick={() => {
                  closeAssetDrawer();
                  stageAssetsForView("armorer", [asset.id], "bulk_repair");
                }}
                className="btn-secondary btn-sm"
              >
                <Wrench className="h-3.5 w-3.5" />
                Log repair
              </button>
              <button
                type="button"
                onClick={() => setEditOpen(true)}
                className="btn-secondary btn-sm"
              >
                <Edit3 className="h-3.5 w-3.5" />
                Edit
              </button>
            </div>

            <PopoverMenu
              label="More asset actions"
              triggerClassName="btn-secondary btn-sm px-2"
              items={[
                {
                  id: "receipt",
                  label: "Export PDF custody receipt",
                  icon: <FileText className="h-4 w-4" />,
                  onSelect: () => void handlePrintCustodyReceipt(),
                },
                {
                  id: "barcode",
                  label: "View barcode label",
                  icon: <Printer className="h-4 w-4" />,
                  onSelect: () => setTab("barcode"),
                },
                ...(asset.status !== "retired"
                  ? [
                      {
                        id: "retire",
                        label: "Retire asset",
                        description: "Decommission from active rotation",
                        icon: <Archive className="h-4 w-4" />,
                        danger: true,
                        dividerBefore: true,
                        onSelect: () => setRetireOpen(true),
                      },
                    ]
                  : []),
              ]}
            />
          </div>
        )}

        {/* Tabs (Miller's Law: concise single-word labels) */}
        <div className="flex overflow-x-auto border-b border-line-subtle bg-surface-elevated px-6">
          {[
            { id: "overview" as const, label: "Overview", icon: ClipboardCheck },
            { id: "bom" as const, label: "Parts", icon: Layers },
            { id: "repairs" as const, label: "Repairs", icon: Wrench },
            { id: "photos" as const, label: `Photos (${photos.length})`, icon: Camera },
            { id: "barcode" as const, label: "Barcode", icon: Printer },
            { id: "audit" as const, label: "Audit", icon: ShieldCheck },
          ].map((t) => {
            const Icon = t.icon;
            const active = tab === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => setTab(t.id)}
                className={`inline-flex items-center gap-1.5 whitespace-nowrap border-b-2 px-3.5 py-3 text-xs font-semibold transition-colors ${
                  active
                    ? "border-accent-bar text-ink-primary"
                    : "border-transparent text-ink-muted hover:text-ink-primary"
                }`}
              >
                <Icon className="h-3.5 w-3.5 opacity-80" />
                {t.label}
              </button>
            );
          })}
        </div>

        {/* Tab Body */}
        <div className="flex-1 overflow-y-auto p-6">
          {asset && tab === "overview" && (
            <div className="space-y-6">
              {/* Proximity Group 1: Core Operational Specs */}
              <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-4">
                {[
                  { label: "Storage site", val: asset.site_name, sub: asset.location_name || "Main Vault" },
                  { label: "Assigned custody", val: asset.assigned_user_name || "In vault", sub: null },
                  { label: "Round count", val: `${formatNumber(asset.round_count)} rds`, mono: true },
                  {
                    label: "Barrel / OAL",
                    val: asset.barrel_length_in ? `${asset.barrel_length_in}" bbl` : "—",
                    sub: asset.overall_length_in ? `${asset.overall_length_in}" OAL` : undefined,
                  },
                  { label: "Action / finish", val: asset.action_type || "—", sub: asset.finish || undefined },
                  {
                    label: "Weight / acquisition",
                    val: asset.weight_oz ? `${asset.weight_oz} oz` : formatCurrency(asset.acquisition_cost),
                    sub: formatDate(asset.acquisition_date),
                  },
                  { label: "Cleaned / inspected", val: formatDate(asset.last_cleaned_at), sub: `Inspected ${formatDate(asset.last_inspected_at)}` },
                  { label: "Barcode / NFA", val: asset.barcode_value, mono: true, sub: asset.nfa_tax_stamp || undefined },
                ].map((item) => (
                  <div
                    key={item.label}
                    className="squircle-inner border border-line-subtle bg-surface-raised p-3"
                  >
                    <div className="kicker">{item.label}</div>
                    <div
                      className={`mt-1 truncate text-xs font-semibold text-ink-primary ${
                        item.mono ? "font-mono tabular-nums" : ""
                      }`}
                    >
                      {item.val}
                    </div>
                    {item.sub && (
                      <div className="mt-0.5 truncate text-[11px] text-ink-secondary">{item.sub}</div>
                    )}
                  </div>
                ))}
              </div>

              {asset.notes && (
                <div className="squircle-mid border border-line-subtle bg-surface-raised p-4 text-sm">
                  <div className="kicker">Armory notes</div>
                  <p className="mt-1.5 whitespace-pre-wrap text-xs leading-relaxed text-ink-secondary">
                    {asset.notes}
                  </p>
                </div>
              )}

              {/* Proximity Group 2: Custody Ledger */}
              <div>
                <h3 className="kicker mb-2.5 flex items-center gap-1.5">
                  <History className="h-3.5 w-3.5 text-accent-text" />
                  Recent custody ledger
                </h3>
                {custodyHistory.length === 0 ? (
                  <p className="squircle-mid border border-dashed border-line-strong p-5 text-center text-xs text-ink-muted">
                    No check-out or return transactions recorded for this asset yet.
                  </p>
                ) : (
                  <div className="squircle-mid divide-y divide-line-subtle overflow-hidden border border-line-subtle bg-surface-raised">
                    {custodyHistory.map((tx) => (
                      <div
                        key={tx.id}
                        className="flex flex-wrap items-start justify-between gap-2 px-4 py-3 text-xs"
                      >
                        <div>
                          <span
                            className={`mr-2 inline-block rounded px-1.5 py-0.5 text-[11px] font-semibold ${
                              tx.action === "checkout"
                                ? "border border-accent-soft-border bg-accent-soft text-accent-text"
                                : "border border-signal-ok-border bg-signal-ok-bg text-signal-ok-text"
                            }`}
                          >
                            {tx.action === "checkout" ? "Signed out" : "Returned"}
                          </span>
                          <strong className="text-ink-primary">{tx.recipient_name}</strong>
                          {tx.recipient_badge ? ` (Badge #${tx.recipient_badge})` : ""}
                          {tx.purpose ? ` · ${tx.purpose}` : ""}
                          {tx.rounds_fired > 0 ? ` · +${tx.rounds_fired} rds` : ""}
                          {tx.notes && <div className="mt-1 text-ink-secondary">{tx.notes}</div>}
                        </div>
                        <div className="text-right font-mono text-[11px] text-ink-muted">
                          <div>{formatDateTime(tx.occurred_at)}</div>
                          <div className="font-sans">Clerk: {tx.actor_name}</div>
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
                <h3 className="kicker mb-2.5">Repair work orders ({repairs.length})</h3>
                {repairs.length === 0 ? (
                  <p className="squircle-mid border border-dashed border-line-strong p-5 text-center text-xs text-ink-muted">
                    No repair work orders recorded.
                  </p>
                ) : (
                  <div className="space-y-2.5">
                    {repairs.map((wo) => (
                      <div
                        key={wo.id}
                        className="squircle-mid border border-line-subtle bg-surface-raised p-3.5 text-xs"
                      >
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div className="flex items-center gap-2">
                            <span className="font-mono font-semibold text-accent-text">
                              {wo.work_order_number}
                            </span>
                            <StatusBadge status={wo.status} />
                            <span className="font-semibold text-ink-primary">{wo.summary}</span>
                          </div>
                          <span className="font-mono text-[11px] text-ink-muted">
                            {formatDateTime(wo.created_at)}
                          </span>
                        </div>
                        <p className="mt-1.5 text-ink-secondary">{wo.detailed_notes}</p>
                        <div className="mt-2 flex flex-wrap gap-3 text-[11.5px] text-ink-muted">
                          <span>Armorer: {wo.armorer_name}</span>
                          {wo.function_check_passed !== null && (
                            <span
                              className={
                                wo.function_check_passed
                                  ? "font-semibold text-signal-ok-text"
                                  : "font-semibold text-signal-danger-text"
                              }
                            >
                              Function check: {wo.function_check_passed ? "Passed" : "Failed"}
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
                <h3 className="kicker mb-2.5">Component swap timeline ({partHistory.length})</h3>
                {partHistory.length === 0 ? (
                  <p className="squircle-mid border border-dashed border-line-strong p-5 text-center text-xs text-ink-muted">
                    No part-level history yet.
                  </p>
                ) : (
                  <div className="squircle-mid divide-y divide-line-subtle overflow-hidden border border-line-subtle bg-surface-raised">
                    {partHistory.map((h) => (
                      <div key={h.id} className="p-3 text-xs">
                        <div className="flex justify-between gap-2">
                          <div>
                            <span className="mr-2 rounded border border-line-subtle bg-surface-sunken px-1.5 py-0.5 font-mono text-[11px] font-semibold text-ink-secondary">
                              {h.action}
                            </span>
                            <strong className="text-ink-primary">{h.component_name}</strong>{" "}
                            <span className="text-ink-muted">({h.part_code})</span>
                          </div>
                          <span className="font-mono text-[11px] text-ink-muted">
                            {formatDateTime(h.occurred_at)}
                          </span>
                        </div>
                        {h.old_part_summary && (
                          <div className="mt-1 text-signal-danger-text">
                            Removed: {h.old_part_summary}
                          </div>
                        )}
                        {h.new_part_summary && (
                          <div className="mt-0.5 text-signal-ok-text">
                            Installed: {h.new_part_summary}
                          </div>
                        )}
                        {h.notes && <div className="mt-1 text-ink-secondary">{h.notes}</div>}
                      </div>
                    ))}
                  </div>
                )}
              </div>
            </div>
          )}

          {asset && tab === "photos" && (
            <div className="space-y-5">
              <div className="squircle-mid border border-line-subtle bg-surface-raised p-4">
                <div className="mb-3">
                  <h3 className="text-sm font-semibold text-ink-primary">
                    Upload or snap asset photo
                  </h3>
                  <p className="text-xs text-ink-secondary">
                    Photos are compressed, hashed with SHA-256, and synced across desktops and paired tablets.
                  </p>
                </div>
                <div className="grid grid-cols-1 gap-3 md:grid-cols-12">
                  <div className="md:col-span-4">
                    <label className="field-label">Photo type</label>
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
                    <label className="field-label">Caption (Optional)</label>
                    <input
                      type="text"
                      className="input-field py-1.5 text-xs"
                      placeholder="e.g. Receiver serial close-up…"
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
                          addToast("success", "Photo added", "Saved and hashed to asset gallery.");
                          bumpDataRevision();
                          await loadPhotos(asset.id);
                        } catch (err) {
                          addToast("error", "Photo upload failed", extractErrorMessage(err));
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
                      {uploadingPhoto ? "Uploading…" : "Upload photo"}
                    </button>
                  </div>
                </div>
              </div>

              {loadingPhotos ? (
                <div className="flex items-center justify-center py-12 text-ink-muted">
                  <Loader2 className="h-6 w-6 animate-spin" />
                </div>
              ) : photos.length === 0 ? (
                <div className="squircle-mid border border-dashed border-line-strong p-10 text-center">
                  <ImageIcon className="mx-auto h-9 w-9 text-ink-muted opacity-60" />
                  <div className="mt-2 text-sm font-semibold text-ink-primary">
                    No photos attached
                  </div>
                  <p className="mt-1 text-xs text-ink-secondary">
                    Upload a photo above or snap one from a paired phone or tablet.
                  </p>
                </div>
              ) : (
                <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
                  {photos.map((p) => {
                    const src = photoDataUrls[p.id];
                    return (
                      <div key={p.id} className="card flex flex-col overflow-hidden">
                        <button
                          type="button"
                          onClick={() => setLightboxPhoto(p)}
                          className="relative aspect-[4/3] w-full overflow-hidden bg-surface-sunken"
                        >
                          {src ? (
                            <img
                              src={src}
                              alt={p.caption || p.file_name}
                              className="h-full w-full object-cover transition-transform duration-200 ease-out-expo hover:scale-105"
                            />
                          ) : (
                            <div className="flex h-full items-center justify-center text-xs text-ink-muted">
                              Preview unavailable
                            </div>
                          )}
                          <span className="absolute left-2 top-2 rounded-full bg-surface-sidebar/90 px-2 py-0.5 text-[11px] font-semibold text-ink-sidebar-active">
                            {formatPhotoType(p.photo_type)}
                          </span>
                          <span className="absolute right-2 top-2 inline-flex items-center gap-1 rounded-full bg-black/70 px-2 py-0.5 text-[11px] font-semibold text-white">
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
                            <div className="font-semibold text-ink-primary">
                              {p.caption || p.file_name}
                            </div>
                            <div className="mt-1 text-ink-secondary">
                              {p.captured_by_name} · {formatDateTime(p.captured_at)}
                            </div>
                            <div className="mt-0.5 font-mono text-[11px] text-ink-muted">
                              {formatBytes(p.byte_size)} · SHA {shortHash(p.sha256)}
                            </div>
                          </div>
                          <div className="mt-2.5 flex justify-end border-t border-line-subtle pt-2">
                            <button
                              type="button"
                              onClick={async () => {
                                if (!window.confirm("Archive this photo? It remains recorded in the audit ledger."))
                                  return;
                                try {
                                  await api.archiveAssetPhoto(newClientOpId(), p.id);
                                  addToast("info", "Photo archived", "Removed from active gallery.");
                                  await loadPhotos(asset.id);
                                } catch (err) {
                                  addToast("error", "Archive failed", extractErrorMessage(err));
                                }
                              }}
                              className="inline-flex items-center gap-1 text-xs font-semibold text-signal-danger-text hover:underline"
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

              <Modal
                open={Boolean(lightboxPhoto)}
                onClose={() => setLightboxPhoto(null)}
                title={
                  lightboxPhoto
                    ? `${formatPhotoType(lightboxPhoto.photo_type)} — ${asset.asset_tag}`
                    : ""
                }
                subtitle={
                  lightboxPhoto
                    ? `${lightboxPhoto.caption || lightboxPhoto.file_name} · Captured by ${lightboxPhoto.captured_by_name} (${lightboxPhoto.source_device}) on ${formatDateTime(lightboxPhoto.captured_at)}`
                    : undefined
                }
                size="xl"
              >
                {lightboxPhoto && photoDataUrls[lightboxPhoto.id] && (
                  <div className="text-center">
                    <img
                      src={photoDataUrls[lightboxPhoto.id]}
                      alt={lightboxPhoto.caption || lightboxPhoto.file_name}
                      className="squircle-mid mx-auto max-h-[70vh] border border-line-subtle object-contain"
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
                  <h3 className="text-sm font-semibold text-ink-primary">
                    Printable QR &amp; Code-128 label
                  </h3>
                  <p className="text-xs text-ink-secondary">
                    Attach to stock, case, or vault shelf hook for rapid USB or mobile scanning.
                  </p>
                </div>
                <button
                  type="button"
                  disabled={!barcodeSvg}
                  onClick={() => window.print()}
                  className="btn-primary btn-sm"
                >
                  <Printer className="h-4 w-4" />
                  Print label
                </button>
              </div>
              {barcodeSvg ? (
                <div
                  id="printable-barcode-area"
                  className="squircle-mid overflow-auto border border-line-subtle bg-white p-6 text-center"
                  dangerouslySetInnerHTML={{ __html: barcodeSvg }}
                />
              ) : (
                <div className="py-12 text-center text-xs text-ink-muted">Generating label…</div>
              )}
            </div>
          )}

          {asset && tab === "audit" && (
            <div className="squircle-mid divide-y divide-line-subtle overflow-hidden border border-line-subtle bg-surface-raised">
              {auditEntries.length === 0 ? (
                <p className="py-8 text-center text-xs text-ink-muted">No audit entries found.</p>
              ) : (
                auditEntries.map((ae) => (
                  <div key={ae.seq_id} className="p-3.5 text-xs">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="font-mono text-[11px] font-semibold text-ink-muted">
                          #{ae.seq_id}
                        </span>
                        <span className="squircle-inner border border-accent-soft-border bg-accent-soft px-2 py-0.5 font-mono text-[11px] font-semibold text-accent-text">
                          {ae.action_type}
                        </span>
                        <span className="font-semibold text-ink-primary">{ae.summary}</span>
                      </div>
                      <span className="font-mono text-[11px] text-ink-muted">
                        {formatDateTime(ae.occurred_at)}
                      </span>
                    </div>
                    <div className="mt-1.5 flex flex-wrap items-center justify-between text-[11px] text-ink-muted">
                      <span>Actor: {ae.actor_name}</span>
                      <span className="font-mono">SHA-256: {shortHash(ae.entry_hash)}</span>
                    </div>
                  </div>
                ))
              )}
            </div>
          )}
        </div>
      </DraggableDrawer>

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
            title={`Retire asset ${asset.asset_tag}?`}
            description="Retiring removes this asset from active vault rotation. Its full custody and repair history remains locked in the audit ledger."
            confirmLabel="Retire asset"
            danger
            requireReason
            reasonLabel="Decommission / retirement reason"
            busy={retiring}
            onConfirm={handleRetire}
          />
        </>
      )}
    </>
  );
};
