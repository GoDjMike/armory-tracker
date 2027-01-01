import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  ArrowRightLeft,
  ClipboardCheck,
  Download,
  FileSpreadsheet,
  Filter,
  FolderPlus,
  Loader2,
  Plus,
  Printer,
  RotateCcw,
  Search,
  SlidersHorizontal,
  Wrench,
  X,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage, pickExportSavePath } from "../../lib/api";
import {
  ASSET_CATEGORIES,
  ASSET_STATUSES,
  formatCategory,
  formatNumber,
} from "../../lib/format";
import type { AssetDto, AssetQueryRequest, FilterRuleGroup } from "../../types/models";
import { BarcodePrintModal } from "../common/BarcodePrintModal";
import { Modal } from "../common/Modal";
import { SpreadsheetImportModal } from "../common/SpreadsheetImportModal";
import { ConditionBadge, StatusBadge } from "../common/StatusBadge";
import { AssetRegistrationModal } from "./AssetRegistrationModal";
import { createEmptyRuleGroup, RuleBuilder } from "./RuleBuilder";

export const InventoryView: React.FC = () => {
  const {
    sites,
    calibers,
    manufacturers,
    assetGroups,
    inventoryFilterPreset,
    clearInventoryFilterPreset,
    openAssetDrawer,
    stageAssetsForView,
    dataRevision,
    bumpDataRevision,
    refreshReferenceData,
    addToast,
  } = useApp();

  // Filter controls
  const [search, setSearch] = useState("");
  const [siteId, setSiteId] = useState("");
  const [status, setStatus] = useState("");
  const [category, setCategory] = useState("");
  const [caliberId, setCaliberId] = useState("");
  const [manufacturerId, setManufacturerId] = useState("");
  const [groupId, setGroupId] = useState("");
  const [sortBy, setSortBy] = useState("asset_tag");
  const [sortDir, setSortDir] = useState<"asc" | "desc">("asc");

  // Multi-property Rule Builder
  const [showFilters, setShowFilters] = useState(false);
  const [fileTools, setFileTools] = useState(false);
  const [ruleBuilderOpen, setRuleBuilderOpen] = useState(false);
  const [ruleAst, setRuleAst] = useState<FilterRuleGroup>(createEmptyRuleGroup());
  const [ruleActive, setRuleActive] = useState(false);
  const extraCount = [caliberId, manufacturerId, groupId, ruleActive, sortBy !== "asset_tag" || sortDir !== "asc"].filter(Boolean).length;

  // Table state
  const [assets, setAssets] = useState<AssetDto[]>([]);
  const [totalCount, setTotalCount] = useState(0);
  const [loading, setLoading] = useState(true);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());

  // Modals
  const [registerOpen, setRegisterOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [printOpen, setPrintOpen] = useState(false);
  const [groupModalOpen, setGroupModalOpen] = useState(false);
  const [newGroupName, setNewGroupName] = useState("");
  const [newGroupDesc, setNewGroupDesc] = useState("");
  const [savingGroup, setSavingGroup] = useState(false);
  const [exporting, setExporting] = useState(false);

  // Apply drill-down preset from Dashboard if present
  useEffect(() => {
    if (!inventoryFilterPreset) return;
    if (inventoryFilterPreset.siteId !== undefined) setSiteId(inventoryFilterPreset.siteId ?? "");
    if (inventoryFilterPreset.status !== undefined) setStatus(inventoryFilterPreset.status ?? "");
    if (inventoryFilterPreset.category !== undefined) setCategory(inventoryFilterPreset.category ?? "");
    if (inventoryFilterPreset.search !== undefined) setSearch(inventoryFilterPreset.search ?? "");
    clearInventoryFilterPreset();
  }, [inventoryFilterPreset, clearInventoryFilterPreset]);

  const buildQueryReq = useCallback(
    (): AssetQueryRequest => ({
      search: search.trim() || null,
      site_id: siteId || null,
      status: status || null,
      category: category || null,
      caliber_id: caliberId || null,
      manufacturer_id: manufacturerId || null,
      group_id: groupId || null,
      filter_ast: ruleActive && ruleAst.rules.length > 0 ? ruleAst : null,
      sort_by: sortBy,
      sort_dir: sortDir,
      limit: 2000,
      offset: 0,
    }),
    [
      search,
      siteId,
      status,
      category,
      caliberId,
      manufacturerId,
      groupId,
      ruleActive,
      ruleAst,
      sortBy,
      sortDir,
    ]
  );

  const fetchAssets = useCallback(async () => {
    setLoading(true);
    try {
      const resp = await api.queryAssets(buildQueryReq());
      setAssets(resp.items);
      setTotalCount(resp.total_count);
    } catch (err) {
      addToast("error", "Could not load inventory", extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [buildQueryReq, addToast]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void fetchAssets();
    }, 150);
    return () => window.clearTimeout(timer);
  }, [fetchAssets, dataRevision]);

  // Virtualizer for huge asset tables (zero lag & zero memory leaks)
  const parentRef = useRef<HTMLDivElement>(null);
  const rowVirtualizer = useVirtualizer({
    count: assets.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 62,
    overscan: 12,
  });

  const selectedArray = useMemo(() => Array.from(selectedIds), [selectedIds]);
  const allVisibleSelected = assets.length > 0 && selectedIds.size === assets.length;

  const toggleSelectAll = () => {
    if (allVisibleSelected) {
      setSelectedIds(new Set());
    } else {
      setSelectedIds(new Set(assets.map((a) => a.id)));
    }
  };

  const toggleSelectOne = (id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const clearAllFilters = () => {
    setSearch("");
    setSiteId("");
    setStatus("");
    setCategory("");
    setCaliberId("");
    setManufacturerId("");
    setGroupId("");
    setSortBy("asset_tag");
    setSortDir("asc");
    setRuleActive(false);
    setRuleBuilderOpen(false);
  };

  const handleExportFiltered = async (format: "xlsx" | "csv" | "pdf") => {
    setExporting(true);
    try {
      const path = await pickExportSavePath(`Armory-Tracker-Inventory`, format);
      if (!path) return;
      await api.exportFilteredAssets(buildQueryReq(), format, path);
      addToast("success", "Export Saved", `Exported ${totalCount} filtered assets to ${path}`);
    } catch (err) {
      addToast("error", "Export Failed", extractErrorMessage(err));
    } finally {
      setExporting(false);
    }
  };

  const handleCreateStaticGroup = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newGroupName.trim() || selectedArray.length === 0) return;
    setSavingGroup(true);
    try {
      await api.createAssetGroup({
        name: newGroupName.trim(),
        description: newGroupDesc.trim() || null,
        siteId: siteId || null,
        groupType: "static",
        filterRuleJson: null,
        assetIds: selectedArray,
      });
      await refreshReferenceData();
      setGroupModalOpen(false);
      setNewGroupName("");
      setNewGroupDesc("");
      addToast(
        "success",
        "Asset Group Created",
        `Added ${selectedArray.length} selected assets to "${newGroupName.trim()}".`
      );
    } catch (err) {
      addToast("error", "Could not create group", extractErrorMessage(err));
    } finally {
      setSavingGroup(false);
    }
  };

  return (
    <div className="flex h-full flex-col gap-4">
      {/* Page Title & Primary Actions */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
            Inventory
          </h1>
          <p className="text-sm text-slate-600 dark:text-slate-400">
            Showing <strong>{formatNumber(assets.length)}</strong> of{" "}
            <strong>{formatNumber(totalCount)}</strong> assets
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button type="button" className="btn-secondary" aria-expanded={fileTools}
            onClick={() => setFileTools(open => !open)}>
            <FileSpreadsheet className="h-4 w-4" /> Import / export
          </button>
          <button
            type="button"
            onClick={() => setRegisterOpen(true)}
            className="btn-primary"
          >
            <Plus className="h-4 w-4" />
            Register asset
          </button>
        </div>
      </div>

      {fileTools && (
        <div className="card flex flex-wrap items-center gap-2 p-3">
          <button type="button" className="btn-secondary btn-sm" onClick={() => setImportOpen(true)}>Import Excel or CSV</button>
          <span className="ml-auto text-sm">Export results</span>
          {(["xlsx", "csv", "pdf"] as const).map(fmt => (
            <button key={fmt} type="button" disabled={exporting} className="btn-secondary btn-sm"
              onClick={() => handleExportFiltered(fmt)}>
              <Download className="h-4 w-4" />{fmt.toUpperCase()}
            </button>
          ))}
        </div>
      )}

      {/* Filter Bar */}
      <div className="card space-y-3 p-4">
        <div className="grid grid-cols-1 gap-2.5 md:grid-cols-12">
          <div className="relative md:col-span-4">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
            <input
              type="text"
              className="input-field pl-9"
              placeholder="Search tag, serial #, make, model, officer..."
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
          </div>

          <select
            className="input-field md:col-span-2"
            value={siteId}
            onChange={(e) => setSiteId(e.target.value)}
          >
            <option value="">All Sites</option>
            {sites.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name} ({s.code})
              </option>
            ))}
          </select>

          <select
            className="input-field md:col-span-2"
            value={status}
            onChange={(e) => setStatus(e.target.value)}
          >
            <option value="">All Statuses</option>
            {ASSET_STATUSES.map((s) => (
              <option key={s.value} value={s.value}>
                {s.label}
              </option>
            ))}
          </select>

          <select
            className="input-field md:col-span-2"
            value={category}
            onChange={(e) => setCategory(e.target.value)}
          >
            <option value="">All Categories</option>
            {ASSET_CATEGORIES.map((c) => (
              <option key={c.value} value={c.value}>
                {c.label}
              </option>
            ))}
          </select>

          <button type="button" className="btn-secondary px-2 md:col-span-2"
            aria-expanded={showFilters} onClick={() => setShowFilters(o => !o)}>
            <SlidersHorizontal className="h-4 w-4" /> Filters{extraCount > 0 && ` (${extraCount})`}
          </button>
        </div>

        {showFilters && <>
        <div className="flex flex-wrap items-center gap-2.5">
          <button type="button" className="btn-secondary btn-sm" aria-expanded={ruleBuilderOpen}
            onClick={() => setRuleBuilderOpen(o => !o)}>{ruleActive ? "Rules active" : "Rule builder"}</button>
          <select
            className="input-field w-44 py-1.5 text-xs"
            value={caliberId}
            onChange={(e) => setCaliberId(e.target.value)}
          >
            <option value="">All Calibers</option>
            {calibers.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>

          <select
            className="input-field w-44 py-1.5 text-xs"
            value={manufacturerId}
            onChange={(e) => setManufacturerId(e.target.value)}
          >
            <option value="">All Manufacturers</option>
            {manufacturers.map((m) => (
              <option key={m.id} value={m.id}>
                {m.name}
              </option>
            ))}
          </select>

          <select
            className="input-field w-44 py-1.5 text-xs"
            value={groupId}
            onChange={(e) => setGroupId(e.target.value)}
          >
            <option value="">All Groups</option>
            {assetGroups.map((g) => (
              <option key={g.id} value={g.id}>
                {g.name} ({g.member_count})
              </option>
            ))}
          </select>

          <select
            className="input-field w-44 py-1.5 text-xs"
            value={`${sortBy}:${sortDir}`}
            onChange={(e) => {
              const [sb, sd] = e.target.value.split(":");
              setSortBy(sb);
              setSortDir(sd as "asc" | "desc");
            }}
          >
            <option value="asset_tag:asc">Sort: Asset Tag (A→Z)</option>
            <option value="asset_tag:desc">Sort: Asset Tag (Z→A)</option>
            <option value="serial_number:asc">Sort: Serial # (A→Z)</option>
            <option value="round_count:desc">Sort: Highest Round Count</option>
            <option value="updated_at:desc">Sort: Recently Updated</option>
          </select>

          {(search || siteId || status || category || caliberId || manufacturerId || groupId || extraCount > 0) && (
            <button
              type="button"
              onClick={clearAllFilters}
              className="inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-xs font-semibold text-red-700 hover:bg-red-50 dark:text-red-400 dark:hover:bg-red-950/50"
            >
              <X className="h-3.5 w-3.5" />
              Clear Filters
            </button>
          )}
        </div>

        {/* Expandable Multi-Property Visual Rule Builder */}
        {ruleBuilderOpen && (
          <div className="space-y-3 border-t border-slate-200 pt-3 dark:border-slate-800">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-xs font-semibold text-mo-navy dark:text-teal-300">
                <Filter className="h-4 w-4" />
                Filter rules
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => {
                    setRuleActive(false);
                    setRuleBuilderOpen(false);
                  }}
                  className="btn-secondary btn-sm"
                >
                  Disable Rules
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setRuleActive(true);
                    void fetchAssets();
                  }}
                  className="btn-primary btn-sm"
                >
                  Apply Rule Filter
                </button>
              </div>
            </div>
            <RuleBuilder
              value={ruleAst}
              onChange={(next) => {
                setRuleAst(next);
                setRuleActive(true);
              }}
              sites={sites}
              calibers={calibers}
              manufacturers={manufacturers}
              compact
            />
          </div>
        )}
        </>}
      </div>

      {/* Bulk Action Bar (appears when 1+ rows checked) */}
      {selectedIds.size > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border-2 border-mo-gold bg-mo-gold-pale px-4 py-3 shadow-sm dark:border-amber-700 dark:bg-amber-950/40">
          <div className="flex items-center gap-2 text-sm font-semibold text-slate-900 dark:text-amber-100">
            <span>{selectedIds.size} Asset{selectedIds.size === 1 ? "" : "s"} Selected</span>
            <button
              type="button"
              onClick={() => setSelectedIds(new Set())}
              className="text-xs font-semibold underline opacity-80 hover:opacity-100"
            >
              Clear Selection
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => stageAssetsForView("custody", selectedArray, "checkout")}
              className="btn-primary btn-sm"
            >
              <ClipboardCheck className="h-3.5 w-3.5" />
              Bulk Check-Out
            </button>
            <button
              type="button"
              onClick={() => stageAssetsForView("custody", selectedArray, "checkin")}
              className="btn-secondary btn-sm"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              Bulk Check-In
            </button>
            <button
              type="button"
              onClick={() => stageAssetsForView("armorer", selectedArray, "bulk_repair")}
              className="btn-secondary btn-sm"
            >
              <Wrench className="h-3.5 w-3.5" />
              Bulk Repair / Upgrade
            </button>
            <button
              type="button"
              onClick={() => stageAssetsForView("transfers", selectedArray, "transfer")}
              className="btn-secondary btn-sm"
            >
              <ArrowRightLeft className="h-3.5 w-3.5" />
              Batch Site Transfer
            </button>
            <button
              type="button"
              onClick={() => setGroupModalOpen(true)}
              className="btn-secondary btn-sm"
            >
              <FolderPlus className="h-3.5 w-3.5" />
              Assign to Group
            </button>
            <button
              type="button"
              onClick={() => setPrintOpen(true)}
              className="btn-secondary btn-sm"
            >
              <Printer className="h-3.5 w-3.5" />
              Print Labels
            </button>
          </div>
        </div>
      )}

      {/* Virtualized Table */}
      <div className="card flex min-h-[240px] flex-1 flex-col overflow-hidden">
        {/* Sticky Header */}
        <div className="grid grid-cols-12 items-center gap-2 border-b border-slate-200 bg-slate-50 px-4 py-2.5 text-xs font-semibold text-slate-600 dark:border-slate-800 dark:bg-slate-800/70 dark:text-slate-300">
          <div className="col-span-2 flex items-center gap-2.5">
            <input
              type="checkbox"
              checked={allVisibleSelected}
              onChange={toggleSelectAll}
              className="h-4 w-4 rounded border-slate-300"
              aria-label="Select all visible assets"
            />
            <span>Tag / Serial #</span>
          </div>
          <div className="col-span-3">Asset</div>
          <div className="col-span-2">Caliber / Barrel</div>
          <div className="col-span-2">Site &amp; Officer</div>
          <div className="col-span-2">Status</div>
          <div className="col-span-1 text-right">Rounds</div>
        </div>

        {/* Virtualized Body */}
        <div ref={parentRef} className="flex-1 overflow-y-auto">
          {loading && assets.length === 0 ? (
            <div className="flex items-center justify-center gap-2 py-16 text-sm text-slate-500">
              <Loader2 className="h-5 w-5 animate-spin" />
              Loading inventory...
            </div>
          ) : assets.length === 0 ? (
            <div className="py-16 text-center">
              <p className="text-sm font-semibold text-slate-700 dark:text-slate-300">
                No assets match your current filters.
              </p>
              <p className="mt-1 text-xs text-slate-500">
                Try clearing a filter, registering a new asset, or importing your Excel spreadsheet.
              </p>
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
                const a = assets[vRow.index];
                const checked = selectedIds.has(a.id);
                return (
                  <div
                    key={a.id}
                    style={{
                      position: "absolute",
                      top: 0,
                      left: 0,
                      width: "100%",
                      height: `${vRow.size}px`,
                      transform: `translateY(${vRow.start}px)`,
                    }}
                    onClick={() => openAssetDrawer(a.id, "overview")}
                    className={`grid cursor-pointer grid-cols-12 items-center gap-2 border-b border-slate-100 px-4 text-xs transition hover:bg-slate-50 dark:border-slate-800/80 dark:hover:bg-slate-800/50 ${
                      checked ? "bg-teal-50 dark:bg-teal-950/25" : ""
                    }`}
                  >
                    <div
                      className="col-span-2 flex items-center gap-2.5 truncate"
                      onClick={(e) => e.stopPropagation()}
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() => toggleSelectOne(a.id)}
                        className="h-4 w-4 rounded border-slate-300"
                        aria-label={`Select ${a.asset_tag}`}
                      />
                      <div className="min-w-0">
                        <div className="truncate font-mono font-semibold text-mo-navy dark:text-teal-300">
                          {a.asset_tag}
                        </div>
                        <div className="truncate font-mono text-xs text-slate-500">
                          {a.serial_number}
                        </div>
                      </div>
                    </div>

                    <div className="col-span-3 min-w-0">
                      <div className="truncate text-sm font-semibold text-slate-900 dark:text-white">
                        {a.manufacturer_name} {a.model}
                      </div>
                      <div className="truncate text-xs text-slate-500">
                        {formatCategory(a.category)}
                        {a.nfa_regulated ? " • NFA" : ""}
                      </div>
                    </div>

                    <div className="col-span-2 min-w-0">
                      <div className="truncate font-semibold text-slate-800 dark:text-slate-200">
                        {a.caliber_name || "—"}
                      </div>
                      <div className="truncate text-xs text-slate-500">
                        {a.barrel_length_in ? `${a.barrel_length_in}" bbl` : "—"}
                      </div>
                    </div>

                    <div className="col-span-2 min-w-0">
                      <div className="truncate font-semibold text-slate-800 dark:text-slate-200">
                        {a.site_name}
                      </div>
                      <div className="truncate text-xs text-slate-500">
                        {a.assigned_user_name || a.location_name || "Main Vault"}
                      </div>
                    </div>

                    <div className="col-span-2 flex flex-wrap items-center gap-1">
                      <StatusBadge status={a.status} />
                      <ConditionBadge condition={a.condition} />
                    </div>

                    <div className="col-span-1 text-right font-mono font-semibold text-slate-700 dark:text-slate-300">
                      {formatNumber(a.round_count)}
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      </div>

      {/* Modals */}
      <AssetRegistrationModal
        open={registerOpen}
        defaultSiteId={siteId}
        onClose={() => setRegisterOpen(false)}
      />

      <SpreadsheetImportModal
        open={importOpen}
        onClose={() => setImportOpen(false)}
        sites={sites}
        defaultSiteId={siteId || sites[0]?.id}
        onImportComplete={() => {
          bumpDataRevision();
          void fetchAssets();
        }}
      />

      <BarcodePrintModal
        open={printOpen}
        onClose={() => setPrintOpen(false)}
        assetIds={selectedArray}
      />

      <Modal
        open={groupModalOpen}
        onClose={() => setGroupModalOpen(false)}
        title={`Create Asset Group (${selectedArray.length} Selected)`}
        subtitle="Save selected equipment into a reusable static group (e.g. SWAT Entry Team, Range Loaners)."
        size="sm"
      >
        <form onSubmit={handleCreateStaticGroup} className="space-y-4">
          <div>
            <label className="field-label">Group Name *</label>
            <input
              type="text"
              required
              className="input-field"
              placeholder="e.g. Troop F Qualification Rifles"
              value={newGroupName}
              onChange={(e) => setNewGroupName(e.target.value)}
            />
          </div>
          <div>
            <label className="field-label">Description (Optional)</label>
            <textarea
              className="input-field"
              value={newGroupDesc}
              onChange={(e) => setNewGroupDesc(e.target.value)}
            />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              className="btn-secondary"
              onClick={() => setGroupModalOpen(false)}
            >
              Cancel
            </button>
            <button type="submit" disabled={savingGroup} className="btn-primary">
              {savingGroup ? "Saving..." : "Save Asset Group"}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
};
