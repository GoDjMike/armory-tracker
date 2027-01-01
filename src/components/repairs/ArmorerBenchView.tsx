import React, { useEffect, useMemo, useState } from "react";
import {
  CheckCircle2,
  KeyRound,
  Layers,
  Loader2,
  RefreshCw,
  Search,
  Sparkles,
  Wrench,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage, newClientOpId } from "../../lib/api";
import { formatCurrency, formatDateTime, formatNumber } from "../../lib/format";
import type { AssetDto, RepairWorkOrderDto } from "../../types/models";
import { Modal } from "../common/Modal";
import { ConditionBadge, StatusBadge } from "../common/StatusBadge";

export const ArmorerBenchView: React.FC = () => {
  const {
    stagedAssetIds,
    stagedActionMode,
    clearStagedAssets,
    openAssetDrawer,
    dataRevision,
    bumpDataRevision,
    addToast,
  } = useApp();

  const [workOrders, setWorkOrders] = useState<RepairWorkOrderDto[]>([]);
  const [allAssets, setAllAssets] = useState<AssetDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [search, setSearch] = useState("");

  // Bulk Repair / Bulk Upgrade Wizard state
  const [bulkOpen, setBulkOpen] = useState(false);
  const [bulkAssetIds, setBulkAssetIds] = useState<string[]>([]);
  const [bulkAssetSearch, setBulkAssetSearch] = useState("");
  const [workType, setWorkType] = useState<"bulk_repair" | "bulk_upgrade" | "preventive_maintenance">(
    "bulk_upgrade"
  );
  const [componentAction, setComponentAction] = useState("replace");
  const [targetPartCode, setTargetPartCode] = useState("");
  const [newManufacturer, setNewManufacturer] = useState("");
  const [newPartNumber, setNewPartNumber] = useState("");
  const [isAftermarket, setIsAftermarket] = useState(false);
  const [oldDisposition, setOldDisposition] = useState("discarded");
  const [summary, setSummary] = useState("");
  const [detailedNotes, setDetailedNotes] = useState("");
  const [functionCheckPassed, setFunctionCheckPassed] = useState(true);
  const [signerPin, setSignerPin] = useState("");
  const [runningBulk, setRunningBulk] = useState(false);

  useEffect(() => {
    if (stagedAssetIds.length > 0 && stagedActionMode === "bulk_repair") {
      setBulkAssetIds(stagedAssetIds);
      setBulkOpen(true);
      clearStagedAssets();
    }
  }, [stagedAssetIds, stagedActionMode, clearStagedAssets]);

  const loadData = async () => {
    setLoading(true);
    try {
      const [wos, assetsResp] = await Promise.all([
        api.listRepairWorkOrders(null, 150),
        api.queryAssets({
          search: null,
          site_id: null,
          status: null,
          category: null,
          caliber_id: null,
          manufacturer_id: null,
          group_id: null,
          filter_ast: null,
          sort_by: "asset_tag",
          sort_dir: "asc",
          limit: 1000,
          offset: 0,
        }),
      ]);
      setWorkOrders(wos);
      setAllAssets(assetsResp.items);
    } catch (err) {
      addToast("error", "Could not load Armorer Bench", extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadData();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [dataRevision]);

  const benchAssets = useMemo(
    () =>
      allAssets.filter(
        (a) =>
          a.status === "in_repair" ||
          a.condition === "needs_repair" ||
          a.condition === "needs_inspection" ||
          a.condition === "unserviceable"
      ),
    [allAssets]
  );

  const filteredWorkOrders = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return workOrders;
    return workOrders.filter((w) =>
      `${w.work_order_number} ${w.asset_tag} ${w.serial_number} ${w.asset_model} ${w.summary} ${w.armorer_name}`
        .toLowerCase()
        .includes(q)
    );
  }, [workOrders, search]);

  const filteredBulkAssets = useMemo(() => {
    const q = bulkAssetSearch.trim().toLowerCase();
    if (!q) return allAssets.slice(0, 120);
    return allAssets
      .filter((a) =>
        `${a.asset_tag} ${a.serial_number} ${a.manufacturer_name} ${a.model}`
          .toLowerCase()
          .includes(q)
      )
      .slice(0, 120);
  }, [allAssets, bulkAssetSearch]);

  const handleRunBulk = async (e: React.FormEvent) => {
    e.preventDefault();
    if (bulkAssetIds.length === 0) {
      addToast("warning", "Select Assets", "Choose at least one firearm for the bulk operation.");
      return;
    }
    if (!summary.trim() || !detailedNotes.trim()) {
      addToast("warning", "Details Required", "Enter both a short summary and detailed armorer notes.");
      return;
    }

    setRunningBulk(true);
    try {
      const created = await api.executeBulkRepairUpgrade({
        client_op_id: newClientOpId(),
        asset_ids: bulkAssetIds,
        work_type: workType,
        target_part_code: targetPartCode.trim() || null,
        component_action: componentAction,
        new_manufacturer: newManufacturer.trim() || null,
        new_part_number: newPartNumber.trim() || null,
        is_aftermarket: isAftermarket,
        old_part_disposition: oldDisposition,
        summary: summary.trim(),
        detailed_notes: detailedNotes.trim(),
        function_check_passed: functionCheckPassed,
        signer_pin: signerPin.trim() || null,
      });
      addToast(
        "success",
        "Bulk Armorer Operation Complete",
        `Generated ${created.length} linked work order${created.length === 1 ? "" : "s"} and updated BOM parts.`
      );
      setBulkOpen(false);
      setBulkAssetIds([]);
      setSummary("");
      setDetailedNotes("");
      setSignerPin("");
      bumpDataRevision();
      await loadData();
    } catch (err) {
      addToast("error", "Bulk Operation Failed", extractErrorMessage(err));
    } finally {
      setRunningBulk(false);
    }
  };

  return (
    <div className="space-y-6">
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
            Armorer Repair Bench &amp; BOM Operations
          </h1>
          <p className="text-sm text-slate-600 dark:text-slate-400">
            Inspect subsystem Bills of Materials, swap worn wear-parts, or run fleet-wide bulk upgrades in one operation.
          </p>
        </div>

        <div className="flex items-center gap-2.5">
          <button type="button" onClick={loadData} className="btn-secondary">
            <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
            Refresh
          </button>
          <button
            type="button"
            onClick={() => setBulkOpen(true)}
            className="btn-primary"
          >
            <Sparkles className="h-4 w-4" />
            Bulk Repair / Upgrade Wizard
          </button>
        </div>
      </div>

      {/* Bench Attention Queue */}
      <div className="card p-5">
        <div className="mb-3 flex items-center justify-between">
          <div>
            <h2 className="text-base font-semibold text-slate-900 dark:text-white">
              Firearms Flagged for Armorer Bench ({benchAssets.length})
            </h2>
            <p className="text-xs text-slate-500">
              Click any item to open its live interactive BOM tree and log repairs or part swaps.
            </p>
          </div>
        </div>

        {benchAssets.length === 0 ? (
          <div className="rounded-lg border border-dashed border-slate-200 p-6 text-center text-xs text-slate-500 dark:border-slate-800">
            All firearms are currently serviceable. You can also open any asset from Inventory to inspect its BOM tree.
          </div>
        ) : (
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
            {benchAssets.map((a) => (
              <div
                key={a.id}
                className="flex flex-col justify-between gap-3 rounded-xl border border-amber-200 bg-amber-50/50 p-4 dark:border-amber-900/60 dark:bg-amber-950/20"
              >
                <div>
                  <div className="flex flex-wrap items-center gap-1.5">
                    <span className="font-mono text-xs font-semibold text-mo-navy dark:text-teal-300">
                      {a.asset_tag}
                    </span>
                    <StatusBadge status={a.status} />
                    <ConditionBadge condition={a.condition} />
                  </div>
                  <div className="mt-1.5 text-sm font-semibold text-slate-900 dark:text-white">
                    {a.manufacturer_name} {a.model}
                  </div>
                  <div className="text-xs text-slate-500">
                    S/N: <span className="font-mono">{a.serial_number}</span> •{" "}
                    {formatNumber(a.round_count)} rds
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => openAssetDrawer(a.id, "bom")}
                  className="btn-primary btn-sm w-full"
                >
                  <Layers className="h-3.5 w-3.5" />
                  Open Interactive BOM &amp; Repair
                </button>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Repair Work Orders History Table */}
      <div className="card overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-200 bg-slate-50 px-5 py-3.5 dark:border-slate-800 dark:bg-slate-900">
          <h3 className="text-sm font-semibold text-slate-900 dark:text-white">
            Completed &amp; Active Repair Work Orders ({filteredWorkOrders.length})
          </h3>
          <div className="relative w-72">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-400" />
            <input
              type="text"
              className="input-field py-1.5 pl-8 text-xs"
              placeholder="Search work order #, asset, armorer..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
          </div>
        </div>

        <div className="overflow-x-auto">
          <table className="min-w-full divide-y divide-slate-200 text-xs dark:divide-slate-800">
            <thead className="bg-slate-50 dark:bg-slate-800/50">
              <tr>
                <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">WO # / Date</th>
                <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Asset</th>
                <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Work Type &amp; Summary</th>
                <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Armorer &amp; Check</th>
                <th className="px-4 py-2.5 text-right font-semibold uppercase text-slate-500">BOM</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {loading ? (
                <tr>
                  <td colSpan={5} className="py-10 text-center text-slate-500">
                    <Loader2 className="mx-auto h-5 w-5 animate-spin" />
                  </td>
                </tr>
              ) : filteredWorkOrders.length === 0 ? (
                <tr>
                  <td colSpan={5} className="py-10 text-center text-slate-500">
                    No repair work orders recorded yet.
                  </td>
                </tr>
              ) : (
                filteredWorkOrders.map((wo) => (
                  <tr key={wo.id} className="hover:bg-slate-50 dark:hover:bg-slate-800/40">
                    <td className="whitespace-nowrap px-4 py-3">
                      <div className="font-mono font-semibold text-mo-navy dark:text-teal-300">
                        {wo.work_order_number}
                      </div>
                      <div className="text-xs text-slate-500">
                        {formatDateTime(wo.created_at)}
                      </div>
                    </td>
                    <td className="px-4 py-3">
                      <div className="font-mono font-semibold">{wo.asset_tag}</div>
                      <div className="text-xs text-slate-500">
                        {wo.asset_model} ({wo.serial_number})
                      </div>
                    </td>
                    <td className="max-w-md px-4 py-3">
                      <div className="flex items-center gap-1.5">
                        <StatusBadge status={wo.status} />
                        <span className="font-semibold text-slate-900 dark:text-white">
                          {wo.summary}
                        </span>
                      </div>
                      <div className="mt-0.5 line-clamp-2 text-xs text-slate-500">
                        {wo.detailed_notes}
                      </div>
                    </td>
                    <td className="px-4 py-3">
                      <div className="font-semibold text-slate-800 dark:text-slate-200">
                        {wo.armorer_name}
                      </div>
                      <div className="text-xs text-slate-500">
                        {wo.function_check_passed ? "Function Check: PASS" : "Check Pending"}
                        {wo.parts_cost ? ` • ${formatCurrency(wo.parts_cost)}` : ""}
                      </div>
                    </td>
                    <td className="px-4 py-3 text-right">
                      <button
                        type="button"
                        onClick={() => openAssetDrawer(wo.asset_id, "bom")}
                        className="btn-secondary btn-sm"
                      >
                        <Wrench className="h-3.5 w-3.5" />
                        BOM
                      </button>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Bulk Repair / Bulk Upgrade Wizard Modal */}
      <Modal
        open={bulkOpen}
        onClose={() => setBulkOpen(false)}
        title="Bulk Repair &amp; Fleet Upgrade Wizard"
        subtitle="Replace wear springs, upgrade triggers/charging handles, or run inspections across multiple firearms in one audited batch."
        size="xl"
      >
        <form onSubmit={handleRunBulk} className="space-y-5">
          {/* Step 1: Select Firearms */}
          <div className="rounded-xl border border-slate-200 p-4 dark:border-slate-800">
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
              <div className="text-sm font-semibold">
                1. Target Assets ({bulkAssetIds.length} Selected)
              </div>
              <input
                type="text"
                className="input-field w-64 py-1 text-xs"
                placeholder="Search firearms to include..."
                value={bulkAssetSearch}
                onChange={(e) => setBulkAssetSearch(e.target.value)}
              />
            </div>
            <div className="grid max-h-44 grid-cols-1 gap-1.5 overflow-y-auto sm:grid-cols-2 md:grid-cols-3">
              {filteredBulkAssets.map((a) => {
                const checked = bulkAssetIds.includes(a.id);
                return (
                  <label
                    key={a.id}
                    className={`flex cursor-pointer items-center gap-2 rounded-lg border px-2.5 py-2 text-xs ${
                      checked
                        ? "border-mo-navy bg-mo-navy/5 font-semibold dark:border-mo-gold dark:bg-mo-gold/10"
                        : "border-slate-200 dark:border-slate-800"
                    }`}
                  >
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={() =>
                        setBulkAssetIds((prev) =>
                          prev.includes(a.id) ? prev.filter((x) => x !== a.id) : [...prev, a.id]
                        )
                      }
                    />
                    <span className="truncate">
                      <strong className="font-mono">{a.asset_tag}</strong> — {a.model}
                    </span>
                  </label>
                );
              })}
            </div>
          </div>

          {bulkAssetIds.length > 0 && <>
          <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
            <div>
              <label className="field-label">Batch Work Type *</label>
              <select
                className="input-field"
                value={workType}
                onChange={(e) =>
                  setWorkType(
                    e.target.value as "bulk_repair" | "bulk_upgrade" | "preventive_maintenance"
                  )
                }
              >
                <option value="bulk_upgrade">Bulk Fleet Upgrade</option>
                <option value="bulk_repair">Bulk Component Repair / Recall</option>
                <option value="preventive_maintenance">Bulk Preventive Maintenance</option>
              </select>
            </div>
            <div>
              <label className="field-label">Component Action *</label>
              <select
                className="input-field"
                value={componentAction}
                onChange={(e) => setComponentAction(e.target.value)}
              >
                <option value="replace">Replace / Swap Part</option>
                <option value="upgrade">Upgrade Component</option>
                <option value="inspect">Inspect Component</option>
                <option value="clean">Clean / Lubricate</option>
                <option value="repair">Repair / Rework</option>
              </select>
            </div>
            <div>
              <label className="field-label">Target BOM Part Code (Optional)</label>
              <input
                type="text"
                className="input-field font-mono uppercase"
                placeholder="e.g. RSA-01, CHG-HDL, BCG-GASRINGS"
                value={targetPartCode}
                onChange={(e) => setTargetPartCode(e.target.value.toUpperCase())}
              />
            </div>
          </div>

          {["replace", "upgrade"].includes(componentAction) && (
            <div className="grid grid-cols-1 gap-3 rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-800/40 md:grid-cols-4">
              <div>
                <label className="field-label">New Part Manufacturer</label>
                <input
                  type="text"
                  className="input-field"
                  placeholder="e.g. Radian, Glock OEM"
                  value={newManufacturer}
                  onChange={(e) => setNewManufacturer(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">New Part Number</label>
                <input
                  type="text"
                  className="input-field font-mono"
                  placeholder="e.g. R0001"
                  value={newPartNumber}
                  onChange={(e) => setNewPartNumber(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">Old Part Disposition</label>
                <select
                  className="input-field"
                  value={oldDisposition}
                  onChange={(e) => setOldDisposition(e.target.value)}
                >
                  <option value="discarded">Discarded</option>
                  <option value="returned_to_stock">Returned to Stock</option>
                  <option value="salvaged">Salvaged</option>
                  <option value="warranty">Warranty Return</option>
                </select>
              </div>
              <div className="flex items-end pb-1">
                <label className="flex cursor-pointer items-center gap-2 text-xs font-semibold">
                  <input
                    type="checkbox"
                    checked={isAftermarket}
                    onChange={(e) => setIsAftermarket(e.target.checked)}
                    className="h-4 w-4 rounded"
                  />
                  Aftermarket Part
                </label>
              </div>
            </div>
          )}

          <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
            <div className="md:col-span-2">
              <label className="field-label">Work Order Summary *</label>
              <input
                type="text"
                required
                className="input-field"
                placeholder="e.g. 5,000-round Glock Recoil Spring Assembly Replacement"
                value={summary}
                onChange={(e) => setSummary(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label flex items-center gap-1">
                <KeyRound className="h-3 w-3" /> Armorer PIN Signature
              </label>
              <input
                type="password"
                inputMode="numeric"
                className="input-field font-mono"
                placeholder="Optional PIN"
                value={signerPin}
                onChange={(e) => setSignerPin(e.target.value)}
              />
            </div>
          </div>

          <div>
            <label className="field-label">Detailed Batch Armorer Notes *</label>
            <textarea
              required
              className="input-field min-h-[80px]"
              placeholder="Document exact procedure, torque/gauge verification, and lot number of replacement parts..."
              value={detailedNotes}
              onChange={(e) => setDetailedNotes(e.target.value)}
            />
          </div>

          <label className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-emerald-200 bg-emerald-50/70 p-3 text-sm font-semibold text-emerald-950 dark:border-emerald-900 dark:bg-emerald-950/30 dark:text-emerald-200">
            <input
              type="checkbox"
              checked={functionCheckPassed}
              onChange={(e) => setFunctionCheckPassed(e.target.checked)}
              className="h-4 w-4 rounded"
            />
            Function Check Verified Passed on All Selected Firearms
          </label>

          </>}
          <div className="flex justify-end gap-3 border-t border-slate-200 pt-4 dark:border-slate-800">
            <button type="button" className="btn-secondary" onClick={() => setBulkOpen(false)}>
              Cancel
            </button>
            <button
              type="submit"
              disabled={runningBulk || bulkAssetIds.length === 0}
              className="btn-primary"
            >
              {runningBulk ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <CheckCircle2 className="h-4 w-4" />
              )}
              {runningBulk
                ? "Executing Batch..."
                : `Execute Across ${bulkAssetIds.length} Firearm${bulkAssetIds.length === 1 ? "" : "s"}`}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
};
