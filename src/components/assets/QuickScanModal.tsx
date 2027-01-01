import React, { useEffect, useState } from "react";
import {
  ClipboardCheck,
  ExternalLink,
  Loader2,
  Printer,
  RotateCcw,
  ScanBarcode,
  Search,
  Wrench,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage } from "../../lib/api";
import { formatCategory, formatNumber } from "../../lib/format";
import type { AssetDto } from "../../types/models";
import { BarcodePrintModal } from "../common/BarcodePrintModal";
import { Modal } from "../common/Modal";
import { ConditionBadge, StatusBadge } from "../common/StatusBadge";

export const QuickScanModal: React.FC = () => {
  const {
    quickScanOpen,
    quickScanCode,
    closeQuickScan,
    openAssetDrawer,
    stageAssetsForView,
  } = useApp();

  const [codeInput, setCodeInput] = useState("");
  const [loading, setLoading] = useState(false);
  const [asset, setAsset] = useState<AssetDto | null>(null);
  const [notFound, setNotFound] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [printOpen, setPrintOpen] = useState(false);

  const performLookup = async (code: string) => {
    const trimmed = code.trim();
    if (!trimmed) return;
    setLoading(true);
    setError(null);
    setNotFound(false);
    setAsset(null);
    try {
      const found = await api.lookupAssetByBarcode(trimmed);
      if (found) {
        setAsset(found);
      } else {
        setNotFound(true);
      }
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!quickScanOpen) {
      setCodeInput("");
      setAsset(null);
      setNotFound(false);
      setError(null);
      return;
    }
    if (quickScanCode) {
      setCodeInput(quickScanCode);
      void performLookup(quickScanCode);
    }
  }, [quickScanOpen, quickScanCode]);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    void performLookup(codeInput);
  };

  return (
    <>
      <Modal
        open={quickScanOpen}
        onClose={closeQuickScan}
        title="Scan or enter code"
        subtitle="Scan with a USB barcode/QR reader or type an asset tag or serial number."
        size="md"
      >
        <div className="space-y-4">
          <form onSubmit={handleSubmit} className="flex gap-2">
            <div className="relative flex-1">
              <ScanBarcode className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-ink-muted" />
              <input
                type="text"
                autoFocus
                data-scanner-input="true"
                className="input-field pl-9 font-mono"
                placeholder="Scan or enter tag, barcode, or serial number…"
                value={codeInput}
                onChange={(e) => setCodeInput(e.target.value)}
              />
            </div>
            <button type="submit" disabled={loading || !codeInput.trim()} className="btn-primary">
              {loading ? <Loader2 className="h-4 w-4 animate-spin" /> : <Search className="h-4 w-4" />}
              Look up
            </button>
          </form>

          {error && (
            <div className="squircle-inner border border-signal-danger-border bg-signal-danger-bg p-3 text-sm text-signal-danger-text">
              {error}
            </div>
          )}

          {notFound && (
            <div className="squircle-mid border border-signal-warn-border bg-signal-warn-bg p-5 text-center">
              <div className="text-sm font-semibold text-signal-warn-text">
                No asset matched "{codeInput}"
              </div>
              <p className="mt-1 text-xs text-ink-secondary">
                Check the barcode or serial number, or register this item in Inventory.
              </p>
            </div>
          )}

          {asset && (
            <div className="squircle-mid space-y-4 border border-line-subtle bg-surface-sunken p-4">
              <div>
                <div className="flex flex-wrap items-center gap-2">
                  <span className="squircle-inner border border-accent-soft-border bg-accent-soft px-2 py-0.5 font-mono text-xs font-semibold text-accent-text">
                    {asset.asset_tag}
                  </span>
                  <StatusBadge status={asset.status} size="md" />
                  <ConditionBadge condition={asset.condition} />
                </div>
                <h3 className="mt-2 text-lg font-semibold tracking-tight text-ink-primary">
                  {asset.manufacturer_name} {asset.model}
                </h3>
                <div className="mt-0.5 text-xs text-ink-secondary">
                  {formatCategory(asset.category)} · Caliber{" "}
                  <strong className="text-ink-primary">{asset.caliber_name || "N/A"}</strong> · S/N{" "}
                  <span className="font-mono font-semibold text-ink-primary">
                    {asset.serial_number}
                  </span>
                </div>
              </div>

              <div className="grid grid-cols-3 gap-2.5 text-xs">
                <div className="squircle-inner border border-line-subtle bg-surface-raised p-2.5">
                  <div className="kicker">Site &amp; vault</div>
                  <div className="mt-0.5 font-semibold text-ink-primary">{asset.site_name}</div>
                  <div className="text-ink-muted">{asset.location_name || "Unassigned shelf"}</div>
                </div>
                <div className="squircle-inner border border-line-subtle bg-surface-raised p-2.5">
                  <div className="kicker">Custody</div>
                  <div className="mt-0.5 font-semibold text-ink-primary">
                    {asset.assigned_user_name || "In vault"}
                  </div>
                </div>
                <div className="squircle-inner border border-line-subtle bg-surface-raised p-2.5">
                  <div className="kicker">Rounds</div>
                  <div className="mt-0.5 font-mono font-semibold tabular-nums text-ink-primary">
                    {formatNumber(asset.round_count)}
                  </div>
                </div>
              </div>

              <div className="grid grid-cols-1 gap-2.5 pt-1 sm:grid-cols-2">
                {asset.status === "in_vault" && (
                  <button
                    type="button"
                    onClick={() => {
                      closeQuickScan();
                      stageAssetsForView("custody", [asset.id], "checkout");
                    }}
                    className="btn-primary py-2.5"
                  >
                    <ClipboardCheck className="h-4 w-4" />
                    Sign out to officer
                  </button>
                )}

                {asset.status === "checked_out" && (
                  <button
                    type="button"
                    onClick={() => {
                      closeQuickScan();
                      stageAssetsForView("custody", [asset.id], "checkin");
                    }}
                    className="btn-primary py-2.5"
                  >
                    <RotateCcw className="h-4 w-4" />
                    Return to vault
                  </button>
                )}

                <button
                  type="button"
                  onClick={() => {
                    closeQuickScan();
                    openAssetDrawer(asset.id, "bom");
                  }}
                  className="btn-secondary py-2.5"
                >
                  <Wrench className="h-4 w-4" />
                  Parts &amp; repairs
                </button>

                <button
                  type="button"
                  onClick={() => setPrintOpen(true)}
                  className="btn-secondary py-2.5"
                >
                  <Printer className="h-4 w-4" />
                  Print label
                </button>

                <button
                  type="button"
                  onClick={() => {
                    closeQuickScan();
                    openAssetDrawer(asset.id, "overview");
                  }}
                  className="btn-secondary py-2.5"
                >
                  <ExternalLink className="h-4 w-4" />
                  Open full record
                </button>
              </div>
            </div>
          )}
        </div>
      </Modal>

      {asset && (
        <BarcodePrintModal
          open={printOpen}
          onClose={() => setPrintOpen(false)}
          assetIds={[asset.id]}
          title={`Label for ${asset.asset_tag} (${asset.serial_number})`}
        />
      )}
    </>
  );
};
