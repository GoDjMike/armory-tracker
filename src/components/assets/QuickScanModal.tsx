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
        title="Quick Scan — Barcode, QR, Asset Tag, or Serial #"
        subtitle="Scan with any USB barcode/QR scanner or type a tag/serial number below for instant 1-click vault actions."
        size="md"
      >
        <div className="space-y-5">
          <form onSubmit={handleSubmit} className="flex gap-2">
            <div className="relative flex-1">
              <ScanBarcode className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
              <input
                type="text"
                autoFocus
                data-scanner-input="true"
                className="input-field pl-9 font-mono"
                placeholder="Scan or enter Tag #, Barcode, or Serial #..."
                value={codeInput}
                onChange={(e) => setCodeInput(e.target.value)}
              />
            </div>
            <button type="submit" disabled={loading || !codeInput.trim()} className="btn-primary">
              {loading ? <Loader2 className="h-4 w-4 animate-spin" /> : <Search className="h-4 w-4" />}
              Look Up
            </button>
          </form>

          {error && (
            <div className="rounded-lg border border-red-300 bg-red-50 p-3 text-sm text-red-800 dark:border-red-800 dark:bg-red-950/60 dark:text-red-200">
              {error}
            </div>
          )}

          {notFound && (
            <div className="rounded-xl border border-amber-300 bg-amber-50 p-5 text-center dark:border-amber-800 dark:bg-amber-950/40">
              <div className="text-sm font-semibold text-amber-900 dark:text-amber-200">
                No Asset Matched "{codeInput}"
              </div>
              <p className="mt-1 text-xs text-amber-800/90 dark:text-amber-300">
                Check the barcode or serial number, or register this item in Asset Inventory.
              </p>
            </div>
          )}

          {asset && (
            <div className="space-y-4 rounded-xl border border-slate-200 bg-slate-50 p-5 dark:border-slate-700 dark:bg-slate-800/50">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                  <div className="flex items-center gap-2">
                    <span className="font-mono text-sm font-semibold text-mo-navy dark:text-teal-300">
                      {asset.asset_tag}
                    </span>
                    <StatusBadge status={asset.status} size="md" />
                    <ConditionBadge condition={asset.condition} />
                  </div>
                  <h3 className="mt-1.5 text-lg font-semibold text-slate-900 dark:text-white">
                    {asset.manufacturer_name} {asset.model}
                  </h3>
                  <div className="mt-0.5 text-xs text-slate-600 dark:text-slate-300">
                    {formatCategory(asset.category)} • Caliber:{" "}
                    <strong>{asset.caliber_name || "N/A"}</strong> • Serial:{" "}
                    <span className="font-mono font-semibold">{asset.serial_number}</span>
                  </div>
                </div>
              </div>

              <div className="grid grid-cols-3 gap-2.5 text-xs">
                <div className="rounded-lg bg-white p-2.5 shadow-sm dark:bg-slate-900">
                  <div className="text-xs font-semibold text-slate-400">Site &amp; Vault</div>
                  <div className="mt-0.5 font-semibold text-slate-900 dark:text-white">
                    {asset.site_name}
                  </div>
                  <div className="text-xs text-slate-500">{asset.location_name || "Unassigned Shelf"}</div>
                </div>
                <div className="rounded-lg bg-white p-2.5 shadow-sm dark:bg-slate-900">
                  <div className="text-xs font-semibold text-slate-400">Assigned Officer</div>
                  <div className="mt-0.5 font-semibold text-slate-900 dark:text-white">
                    {asset.assigned_user_name || "In Vault"}
                  </div>
                </div>
                <div className="rounded-lg bg-white p-2.5 shadow-sm dark:bg-slate-900">
                  <div className="text-xs font-semibold text-slate-400">Round Count</div>
                  <div className="mt-0.5 font-mono font-semibold text-slate-900 dark:text-white">
                    {formatNumber(asset.round_count)} rds
                  </div>
                </div>
              </div>

              {/* 1-Click Smart Actions */}
              <div className="grid grid-cols-1 gap-2.5 pt-2 sm:grid-cols-2">
                {asset.status === "in_vault" && (
                  <button
                    type="button"
                    onClick={() => {
                      closeQuickScan();
                      stageAssetsForView("custody", [asset.id], "checkout");
                    }}
                    className="btn-primary py-3"
                  >
                    <ClipboardCheck className="h-4 w-4" />
                    Sign Out to Officer
                  </button>
                )}

                {asset.status === "checked_out" && (
                  <button
                    type="button"
                    onClick={() => {
                      closeQuickScan();
                      stageAssetsForView("custody", [asset.id], "checkin");
                    }}
                    className="btn-primary py-3"
                  >
                    <RotateCcw className="h-4 w-4" />
                    Return to Vault
                  </button>
                )}

                <button
                  type="button"
                  onClick={() => {
                    closeQuickScan();
                    openAssetDrawer(asset.id, "bom");
                  }}
                  className="btn-secondary py-3"
                >
                  <Wrench className="h-4 w-4" />
                  Open BOM &amp; Repairs
                </button>

                <button
                  type="button"
                  onClick={() => setPrintOpen(true)}
                  className="btn-secondary py-3"
                >
                  <Printer className="h-4 w-4" />
                  Print QR/Barcode Label
                </button>

                <button
                  type="button"
                  onClick={() => {
                    closeQuickScan();
                    openAssetDrawer(asset.id, "overview");
                  }}
                  className="btn-secondary py-3"
                >
                  <ExternalLink className="h-4 w-4" />
                  Open Full Asset Record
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
