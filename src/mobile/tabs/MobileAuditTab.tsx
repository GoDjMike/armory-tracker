import React, { useMemo, useState } from "react";
import { AlertTriangle, CheckCircle2, ClipboardList, RotateCcw } from "lucide-react";
import { StatusBadge } from "../../components/common/StatusBadge";
import type {
  AssetDto,
  JsonValue,
  MobileBootstrapResponse,
  MobileMutationKind,
} from "../../types/models";
import { BarcodeCameraScanner } from "../BarcodeCameraScanner";

interface MobileAuditTabProps {
  cache: MobileBootstrapResponse | null;
  onQueueAction: (params: {
    kind: MobileMutationKind;
    label: string;
    payload: JsonValue;
    clientOpId?: string;
  }) => Promise<void>;
  onNotify: (msg: string) => void;
}

export const MobileAuditTab: React.FC<MobileAuditTabProps> = ({
  cache,
  onQueueAction,
  onNotify,
}) => {
  const sites = useMemo(() => cache?.sites ?? [], [cache]);
  const allAssets = useMemo(() => cache?.assets ?? [], [cache]);

  const [siteId, setSiteId] = useState<string>(sites[0]?.id ?? "");
  const [verifiedIds, setVerifiedIds] = useState<Set<string>>(new Set());
  const [outOfPlaceItems, setOutOfPlaceItems] = useState<AssetDto[]>([]);
  const [lastFeedback, setLastFeedback] = useState<{
    kind: "ok" | "warn" | "err";
    text: string;
  } | null>(null);

  const effectiveSiteId = siteId || sites[0]?.id || "";

  const expectedAtSite = useMemo(
    () =>
      allAssets.filter(
        (a) => a.site_id === effectiveSiteId && a.status === "in_vault"
      ),
    [allAssets, effectiveSiteId]
  );

  const remaining = useMemo(
    () => expectedAtSite.filter((a) => !verifiedIds.has(a.id)),
    [expectedAtSite, verifiedIds]
  );

  const progressPct =
    expectedAtSite.length > 0
      ? Math.round((verifiedIds.size / expectedAtSite.length) * 100)
      : 0;

  const handleAuditScan = async (code: string) => {
    const clean = code.trim().toLowerCase();
    const hit = allAssets.find(
      (a) =>
        a.asset_tag.toLowerCase() === clean ||
        a.barcode_value.toLowerCase() === clean ||
        a.serial_number.toLowerCase() === clean
    );

    if (!hit) {
      setLastFeedback({
        kind: "err",
        text: `Unknown barcode/serial "${code.trim()}" — not in armory database.`,
      });
      return;
    }

    const expectedHere = hit.site_id === effectiveSiteId && hit.status === "in_vault";

    // Queue immutable spot_check immediately (works 100% offline inside the vault!)
    await onQueueAction({
      kind: "spot_check",
      label: `Vault Audit ${expectedHere ? "OK" : "OUT-OF-PLACE"}: ${hit.asset_tag}`,
      payload: {
        asset_id: hit.id,
        site_id: effectiveSiteId,
        location_id: hit.location_id,
        status_observed: expectedHere ? "in_vault" : `found_at_${effectiveSiteId}`,
        condition_observed: hit.condition,
        scanned_code: code.trim(),
        notes: expectedHere
          ? "Verified on rack during mobile vault audit"
          : `Found physically at different site/status (expected ${hit.site_name} / ${hit.status})`,
      },
    });

    if (expectedHere) {
      setVerifiedIds((prev) => new Set(prev).add(hit.id));
      setLastFeedback({
        kind: "ok",
        text: `VERIFIED: ${hit.asset_tag} — ${hit.manufacturer_name} ${hit.model}`,
      });
    } else {
      setOutOfPlaceItems((prev) =>
        prev.some((x) => x.id === hit.id) ? prev : [hit, ...prev]
      );
      setLastFeedback({
        kind: "warn",
        text: `OUT OF PLACE: ${hit.asset_tag} is listed as "${hit.status}" at ${hit.site_name}! Logged for audit.`,
      });
    }
    onNotify(`Audit scan logged: ${hit.asset_tag}`);
  };

  return (
    <div className="space-y-4">
      <div className="card space-y-3 p-4">
        <div className="flex items-center justify-between gap-2">
          <h2 className="flex items-center gap-2 text-sm font-extrabold text-accent-text">
            <ClipboardList className="h-4 w-4 text-accent-text" />
            Vault Rack Spot-Check Audit
          </h2>
          {verifiedIds.size > 0 && (
            <button
              type="button"
              onClick={() => {
                setVerifiedIds(new Set());
                setOutOfPlaceItems([]);
                setLastFeedback(null);
              }}
              className="inline-flex items-center gap-1 text-xs font-bold text-slate-500"
            >
              <RotateCcw className="h-3.5 w-3.5" /> Reset Session
            </button>
          )}
        </div>

        <div>
          <label className="field-label">Select Storage Vault to Audit</label>
          <select
            className="input-field py-2.5"
            value={effectiveSiteId}
            onChange={(e) => {
              setSiteId(e.target.value);
              setVerifiedIds(new Set());
              setOutOfPlaceItems([]);
              setLastFeedback(null);
            }}
          >
            {sites.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name} ({s.code})
              </option>
            ))}
          </select>
        </div>

        {/* Live Progress Bar */}
        <div className="squircle-mid space-y-1.5 border border-line-subtle bg-surface-sunken p-3">
          <div className="flex items-center justify-between text-xs font-semibold">
            <span>
              Verified: <strong className="font-mono text-accent-text">{verifiedIds.size}</strong> /{" "}
              <span className="font-mono">{expectedAtSite.length}</span>
            </span>
            <span className="font-mono tabular-nums">{progressPct}% Complete</span>
          </div>
          <div className="h-2.5 w-full overflow-hidden rounded-full bg-line-subtle">
            <div
              className="h-full rounded-full bg-accent-bar transition-all duration-200 ease-out-expo"
              style={{ width: `${progressPct}%` }}
            />
          </div>
          <div className="flex justify-between text-[11px] font-medium text-ink-secondary">
            <span>Remaining on Rack: {remaining.length}</span>
            <span className={outOfPlaceItems.length > 0 ? "text-signal-warn-text" : ""}>
              Out-of-Place: {outOfPlaceItems.length}
            </span>
          </div>
        </div>

        <BarcodeCameraScanner
          onDetect={handleAuditScan}
          placeholder="Scan each firearm on rack one by one..."
          buttonLabel="Verify"
          autoCloseOnDetect={false}
        />

        {lastFeedback && (
          <div
            className={`rounded-xl border p-3 text-xs font-bold ${
              lastFeedback.kind === "ok"
                ? "border-emerald-300 bg-emerald-50 text-emerald-900"
                : lastFeedback.kind === "warn"
                ? "border-amber-300 bg-amber-50 text-amber-900"
                : "border-red-300 bg-red-50 text-red-900"
            }`}
          >
            {lastFeedback.text}
          </div>
        )}
      </div>

      {/* Out-of-Place Alerts */}
      {outOfPlaceItems.length > 0 && (
        <div className="card border-amber-300 bg-amber-50/40 p-4">
          <h3 className="mb-2 flex items-center gap-1.5 text-xs font-extrabold uppercase text-amber-900">
            <AlertTriangle className="h-4 w-4" />
            Out-of-Place Equipment Scanned ({outOfPlaceItems.length})
          </h3>
          <div className="space-y-1.5">
            {outOfPlaceItems.map((a) => (
              <div
                key={a.id}
                className="flex items-center justify-between rounded-lg bg-white p-2.5 text-xs shadow-sm"
              >
                <div>
                  <strong className="font-mono">{a.asset_tag}</strong> — {a.model}
                  <div className="text-[11px] text-slate-500">Expected at {a.site_name}</div>
                </div>
                <StatusBadge status={a.status} />
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Remaining Unscanned List */}
      <div className="card p-4">
        <h3 className="mb-2 text-xs font-extrabold uppercase text-slate-500">
          Remaining In-Vault Items ({remaining.length})
        </h3>
        {remaining.length === 0 ? (
          <div className="flex items-center justify-center gap-2 py-6 text-sm font-bold text-emerald-700">
            <CheckCircle2 className="h-5 w-5" />
            All expected in-vault items accounted for!
          </div>
        ) : (
          <div className="max-h-72 divide-y divide-slate-100 overflow-y-auto">
            {remaining.map((a) => (
              <div
                key={a.id}
                className="flex items-center justify-between gap-2 py-2.5 text-xs"
              >
                <div className="min-w-0">
                  <div className="font-mono font-extrabold text-accent-text">{a.asset_tag}</div>
                  <div className="truncate font-semibold text-slate-800">
                    {a.manufacturer_name} {a.model}
                  </div>
                  <div className="font-mono text-[10px] text-slate-500">
                    S/N: {a.serial_number} {a.location_name ? `• ${a.location_name}` : ""}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => handleAuditScan(a.asset_tag)}
                  className="btn-secondary btn-sm shrink-0"
                >
                  Tap Verify
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
