import React, { useEffect, useMemo, useState } from "react";
import {
  Camera,
  CheckCircle2,
  ClipboardCheck,
  RotateCcw,
  ShieldCheck,
  Wrench,
} from "lucide-react";
import { ConditionBadge, StatusBadge } from "../../components/common/StatusBadge";
import { formatCategory, formatNumber } from "../../lib/format";
import { formatPhotoType } from "../../lib/imageUtils";
import type {
  AssetDto,
  AssetPhotoDto,
  JsonValue,
  MobileBootstrapResponse,
  MobileMutationKind,
} from "../../types/models";
import { BarcodeCameraScanner } from "../BarcodeCameraScanner";
import { mobileApi, type MobileSessionContext } from "../mobileApi";
import { newMobileOpId } from "../offlineDb";
import { PhotoCaptureControl } from "../PhotoCaptureControl";

function SessionPhoto({ ctx, photo }: { ctx: MobileSessionContext; photo: AssetPhotoDto }) {
  const [url, setUrl] = useState<string>();
  useEffect(() => {
    let disposed = false;
    let objectUrl: string | undefined;
    void mobileApi.photo(ctx, photo.id).then(blob => {
      if (!disposed) {
        objectUrl = URL.createObjectURL(blob);
        setUrl(objectUrl);
      }
    }).catch(() => setUrl(undefined));
    return () => {
      disposed = true;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [ctx, photo.id]);
  return <img src={url} alt={photo.caption || photo.file_name} className="h-20 w-full object-cover" />;
}

interface MobileScanTabProps {
  sessionCtx: MobileSessionContext;
  online: boolean;
  cache: MobileBootstrapResponse | null;
  onQueueAction: (params: {
    kind: MobileMutationKind;
    label: string;
    payload: JsonValue;
    clientOpId?: string;
  }) => Promise<void>;
  onJumpToCustody: (asset: AssetDto, mode: "checkout" | "checkin") => void;
  onNotify: (msg: string) => void;
}

export const MobileScanTab: React.FC<MobileScanTabProps> = ({
  sessionCtx,
  online,
  cache,
  onQueueAction,
  onJumpToCustody,
  onNotify,
}) => {
  const [selectedAsset, setSelectedAsset] = useState<AssetDto | null>(null);
  const [photos, setPhotos] = useState<AssetPhotoDto[]>([]);
  const [notFoundMsg, setNotFoundMsg] = useState<string | null>(null);
  const [searchListQuery, setSearchListQuery] = useState("");
  const [showPhotoBox, setShowPhotoBox] = useState(false);
  const [showRepairBox, setShowRepairBox] = useState(false);
  const [repairAction, setRepairAction] = useState("inspect");
  const [repairNotes, setRepairNotes] = useState("");
  const [functionPassed, setFunctionPassed] = useState(true);

  const cachedAssets = useMemo(() => cache?.assets ?? [], [cache]);

  const handleLookup = async (code: string) => {
    const clean = code.trim().toLowerCase();
    setNotFoundMsg(null);
    setShowPhotoBox(false);
    setShowRepairBox(false);

    // 1. Check local cache immediately for instant vault response
    const localHit = cachedAssets.find(
      (a) =>
        a.asset_tag.toLowerCase() === clean ||
        a.barcode_value.toLowerCase() === clean ||
        a.serial_number.toLowerCase() === clean
    );

    if (localHit) {
      setSelectedAsset(localHit);
      return;
    }

    // 2. If online, query desktop server in case it was just registered
    if (online) {
      try {
        const remote = await mobileApi.lookupAsset(sessionCtx, code.trim());
        if (remote) {
          setSelectedAsset(remote);
          return;
        }
      } catch {
        // fall through to not found
      }
    }

    setSelectedAsset(null);
    setNotFoundMsg(`No asset found for "${code.trim()}".`);
  };

  useEffect(() => {
    if (!selectedAsset || !online) {
      setPhotos([]);
      return;
    }
    let active = true;
    mobileApi
      .listAssetPhotos(sessionCtx, selectedAsset.id)
      .then((list) => {
        if (active) setPhotos(list);
      })
      .catch(() => {
        if (active) setPhotos([]);
      });
    return () => {
      active = false;
    };
  }, [selectedAsset, online, sessionCtx]);

  const quickFilteredAssets = useMemo(() => {
    const q = searchListQuery.trim().toLowerCase();
    if (!q) return cachedAssets.slice(0, 20);
    return cachedAssets
      .filter((a) =>
        `${a.asset_tag} ${a.serial_number} ${a.manufacturer_name} ${a.model} ${a.assigned_user_name ?? ""}`
          .toLowerCase()
          .includes(q)
      )
      .slice(0, 25);
  }, [cachedAssets, searchListQuery]);

  const handleSpotCheck = async (asset: AssetDto) => {
    await onQueueAction({
      kind: "spot_check",
      label: `Spot-Check ${asset.asset_tag} (${asset.serial_number})`,
      payload: {
        asset_id: asset.id,
        site_id: asset.site_id,
        location_id: asset.location_id,
        status_observed: asset.status,
        condition_observed: asset.condition,
        scanned_code: asset.barcode_value,
        notes: "Verified via Mobile Companion Scan tab",
      },
    });
    onNotify(`Spot-check verified for ${asset.asset_tag}.`);
  };

  const handleLogRepair = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedAsset || !repairNotes.trim()) return;
    const opId = newMobileOpId();
    await onQueueAction({
      clientOpId: opId,
      kind: "component_action",
      label: `Armorer ${repairAction}: ${selectedAsset.asset_tag}`,
      payload: {
        client_op_id: opId,
        asset_id: selectedAsset.id,
        component_id: null,
        action: repairAction,
        new_part_code: null,
        new_subsystem: null,
        new_display_name: null,
        new_manufacturer: null,
        new_part_number: null,
        new_component_serial: null,
        is_aftermarket: null,
        new_condition: "serviceable",
        old_part_disposition: null,
        gauge_readings_json: null,
        function_check_passed: functionPassed,
        test_fire_rounds: null,
        labor_minutes: null,
        parts_cost: null,
        notes: repairNotes.trim(),
        signer_pin: null,
      },
    });
    setRepairNotes("");
    setShowRepairBox(false);
    onNotify(`Logged armorer note for ${selectedAsset.asset_tag}.`);
  };

  return (
    <div className="space-y-4">
      <div className="card p-4">
        <h2 className="mb-2 text-sm font-extrabold text-accent-text">
          Scan Barcode / QR or Enter Serial #
        </h2>
        <BarcodeCameraScanner
          onDetect={handleLookup}
          placeholder="Scan Tag #, Barcode, or Serial #..."
        />
      </div>

      {notFoundMsg && (
        <div className="rounded-xl border border-amber-300 bg-amber-50 p-4 text-center text-sm font-bold text-amber-900">
          {notFoundMsg}
        </div>
      )}

      {/* Selected Asset Detail Card */}
      {selectedAsset && (
        <div className="card space-y-4 p-4">
          <div className="flex flex-wrap items-start justify-between gap-2">
            <div>
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="squircle-inner border border-accent-soft-border bg-accent-soft px-2 py-0.5 font-mono text-xs font-semibold text-accent-text">
                  {selectedAsset.asset_tag}
                </span>
                <StatusBadge status={selectedAsset.status} size="md" />
                <ConditionBadge condition={selectedAsset.condition} />
              </div>
              <h3 className="mt-1.5 text-lg font-extrabold text-slate-900">
                {selectedAsset.manufacturer_name} {selectedAsset.model}
              </h3>
              <div className="text-xs text-slate-600">
                {formatCategory(selectedAsset.category)} •{" "}
                <strong>{selectedAsset.caliber_name || "N/A"}</strong> • S/N:{" "}
                <span className="font-mono font-bold">{selectedAsset.serial_number}</span>
              </div>
            </div>
          </div>

          <div className="grid grid-cols-3 gap-2 text-xs">
            <div className="rounded-lg bg-slate-50 p-2.5">
              <div className="text-[10px] font-bold uppercase text-slate-400">Site</div>
              <div className="font-bold text-slate-900">{selectedAsset.site_name}</div>
            </div>
            <div className="rounded-lg bg-slate-50 p-2.5">
              <div className="text-[10px] font-bold uppercase text-slate-400">Custody</div>
              <div className="font-bold text-slate-900">
                {selectedAsset.assigned_user_name || "In Vault"}
              </div>
            </div>
            <div className="rounded-lg bg-slate-50 p-2.5">
              <div className="text-[10px] font-bold uppercase text-slate-400">Rounds</div>
              <div className="font-mono font-bold text-slate-900">
                {formatNumber(selectedAsset.round_count)}
              </div>
            </div>
          </div>

          {/* Big Thumb Action Buttons */}
          <div className="grid grid-cols-2 gap-2.5">
            {selectedAsset.status === "in_vault" && (
              <button
                type="button"
                onClick={() => onJumpToCustody(selectedAsset, "checkout")}
                className="btn-primary py-3.5 text-sm"
              >
                <ClipboardCheck className="h-4 w-4" />
                Check Out
              </button>
            )}
            {selectedAsset.status === "checked_out" && (
              <button
                type="button"
                onClick={() => onJumpToCustody(selectedAsset, "checkin")}
                className="btn-primary py-3.5 text-sm"
              >
                <RotateCcw className="h-4 w-4" />
                Check In
              </button>
            )}
            <button
              type="button"
              onClick={() => {
                setShowPhotoBox((v) => !v);
                setShowRepairBox(false);
              }}
              className="btn-gold py-3.5 text-sm"
            >
              <Camera className="h-4 w-4" />
              Snap Photo
            </button>
            <button
              type="button"
              onClick={() => handleSpotCheck(selectedAsset)}
              className="btn-secondary py-3.5 text-sm"
            >
              <ShieldCheck className="h-4 w-4 text-emerald-700" />
              Spot-Check Verify
            </button>
            <button
              type="button"
              onClick={() => {
                setShowRepairBox((v) => !v);
                setShowPhotoBox(false);
              }}
              className="btn-secondary py-3.5 text-sm"
            >
              <Wrench className="h-4 w-4 text-amber-700" />
              Log Repair / Note
            </button>
          </div>

          {/* Inline Photo Capture */}
          {showPhotoBox && (
            <PhotoCaptureControl
              defaultPhotoType="general"
              submitLabel={online ? "Upload Photo Now" : "Queue Photo Offline"}
              onCaptured={async (pic) => {
                const opId = newMobileOpId();
                await onQueueAction({
                  clientOpId: opId,
                  kind: "photo_upload",
                  label: `Photo (${formatPhotoType(pic.photoType)}): ${selectedAsset.asset_tag}`,
                  payload: {
                    client_op_id: opId,
                    asset_id: selectedAsset.id,
                    file_name: pic.fileName,
                    mime_type: pic.mimeType,
                    data_base64: pic.dataBase64,
                    caption: pic.caption || null,
                    photo_type: pic.photoType,
                    source_device: "mobile",
                  },
                });
                setShowPhotoBox(false);
                onNotify(`Photo saved for ${selectedAsset.asset_tag}.`);
              }}
            />
          )}

          {/* Inline Armorer Repair / Note Form */}
          {showRepairBox && (
            <form
              onSubmit={handleLogRepair}
              className="space-y-3 rounded-xl border border-amber-200 bg-amber-50/60 p-3.5"
            >
              <div>
                <label className="field-label">Armorer Action</label>
                <select
                  className="input-field py-2.5"
                  value={repairAction}
                  onChange={(e) => setRepairAction(e.target.value)}
                >
                  <option value="inspect">Inspect / Log Note</option>
                  <option value="clean">Clean &amp; Lubricate</option>
                  <option value="repair">Repair / Rework</option>
                </select>
              </div>
              <div>
                <label className="field-label">Armorer Notes *</label>
                <textarea
                  required
                  className="input-field min-h-[76px]"
                  placeholder="Describe inspection findings, wear, or bench notes..."
                  value={repairNotes}
                  onChange={(e) => setRepairNotes(e.target.value)}
                />
              </div>
              <label className="flex items-center gap-2 text-xs font-bold">
                <input
                  type="checkbox"
                  checked={functionPassed}
                  onChange={(e) => setFunctionPassed(e.target.checked)}
                  className="h-4 w-4 rounded"
                />
                Safety Function Check Passed
              </label>
              <button type="submit" className="btn-primary w-full py-3">
                <CheckCircle2 className="h-4 w-4" />
                Save Repair / Note
              </button>
            </form>
          )}

          {/* Existing Photos Strip */}
          {photos.length > 0 && (
            <div>
              <div className="mb-2 text-xs font-bold uppercase text-slate-500">
                Existing Photos ({photos.length})
              </div>
              <div className="flex gap-2 overflow-x-auto pb-1">
                {photos.map((p) => (
                  <div
                    key={p.id}
                    className="w-28 shrink-0 overflow-hidden rounded-lg border border-slate-200 bg-white"
                  >
                    <SessionPhoto ctx={sessionCtx} photo={p} />
                    <div className="truncate px-1.5 py-1 text-[10px] font-bold text-slate-600">
                      {formatPhotoType(p.photo_type)}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      )}

      {/* Cached Vault Browse List */}
      <div className="card p-4">
        <div className="mb-2 flex items-center justify-between">
          <h3 className="text-xs font-extrabold uppercase tracking-wide text-slate-500">
            Browse Offline Vault Cache ({cachedAssets.length} Assets)
          </h3>
        </div>
        <input
          type="text"
          className="input-field mb-3 py-2.5 text-sm"
          placeholder="Search tag, serial, make, model, officer..."
          value={searchListQuery}
          onChange={(e) => setSearchListQuery(e.target.value)}
        />
        <div className="divide-y divide-slate-100">
          {quickFilteredAssets.map((a) => (
            <button
              key={a.id}
              type="button"
              onClick={() => {
                setSelectedAsset(a);
                setNotFoundMsg(null);
              }}
              className="flex w-full items-center justify-between gap-2 py-2.5 text-left active:bg-slate-100"
            >
              <div className="min-w-0">
                <div className="flex items-center gap-2">
                  <span className="font-mono text-xs font-extrabold text-accent-text">
                    {a.asset_tag}
                  </span>
                  <span className="truncate text-sm font-bold text-slate-900">
                    {a.manufacturer_name} {a.model}
                  </span>
                </div>
                <div className="truncate text-[11px] text-slate-500">
                  S/N: {a.serial_number} • {a.site_name}
                </div>
              </div>
              <StatusBadge status={a.status} />
            </button>
          ))}
        </div>
      </div>
    </div>
  );
};
