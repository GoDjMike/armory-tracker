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
import { PopoverMenu } from "../ui/PopoverMenu";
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

  // Progressive disclosure trays
  const [showFilters, setShowFilters] = useState(false);
  const [ruleBuilderOpen, setRuleBuilderOpen] = useState(false);
  const [ruleAst, setRuleAst] = useState<FilterRuleGroup>(createEmptyRuleGroup());
  const [ruleActive, setRuleActive] = useState(false);
  const extraCount = [
    caliberId,
    manufacturerId,
    groupId,
    ruleActive,
    sortBy !== "asset_tag" || sortDir !== "asc",
  ].filter(Boolean).length;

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

  // Apply drill-down preset from Overview if present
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
      addToast("error", "Could not load inventory", extractErrorMessage(err), {
        label: "Retry",
        onClick: () => void fetchAssets(),
      });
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

  const parentRef = useRef<HTMLDivElement>(null);
  const rowVirtualizer = useVirtualizer({
    count: assets.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => 62,
    overscan: 12,
  });

  const selectedArray = useMemo(() => Array.from(selectedIds), [selectedIds]);
  const allVisibleSelected = assets.length > 0 && selectedIds.size === assets.length;
  const activeSiteName = useMemo(
    () => (siteId ? sites.find((s) => s.id === siteId)?.name ?? null : null),
    [siteId, sites]
  );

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

  // Postel's Law: Clearing filters preserves the prior filter snapshot for instant Undo
  const clearAllFilters = () => {
    const prev = {
      search,
      siteId,
      status,
      category,
      caliberId,
      manufacturerId,
      groupId,
      sortBy,
      sortDir,
      ruleActive,
    };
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
    addToast("info", "Filters cleared", "Showing all active inventory records.", {
      label: "Undo",
      onClick: () => {
        setSearch(prev.search);
        setSiteId(prev.siteId);
        setStatus(prev.status);
        setCategory(prev.category);
        setCaliberId(prev.caliberId);
        setManufacturerId(prev.manufacturerId);
        setGroupId(prev.groupId);
        setSortBy(prev.sortBy);
        setSortDir(prev.sortDir);
        setRuleActive(prev.ruleActive);
      },
    });
  };

  const handleExportFiltered = async (format: "xlsx" | "csv" | "pdf") => {
    setExporting(true);
    try {
      const path = await pickExportSavePath(`Armory-Tracker-Inventory`, format);
      if (!path) return;
      await api.exportFilteredAssets(buildQueryReq(), format, path);
      addToast("success", "Export saved", `Saved ${totalCount} filtered assets to ${path}.`);
    } catch (err) {
      addToast("error", "Export failed", extractErrorMessage(err));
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
        "Asset group created",
        `Added ${selectedArray.length} selected assets to "${newGroupName.trim()}".`
      );
    } catch (err) {
      addToast("error", "Could not create group", extractErrorMessage(err));
    } finally {
      setSavingGroup(false);
    }
  };

  const hasAnyFilter = Boolean(
    search || siteId || status || category || caliberId || manufacturerId || groupId || extraCount > 0
  );

  return (
    <div className="flex h-full flex-col gap-3.5">
      {/* Page Title & Primary Actions (Hick's Law + JTBD Progressive Disclosure) */}
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight text-ink-primary">Inventory</h1>
          <p className="mt-0.5 text-xs text-ink-secondary">
            Showing <strong className="tabular-nums text-ink-primary">{formatNumber(assets.length)}</strong> of{" "}
            <strong className="tabular-nums text-ink-primary">{formatNumber(totalCount)}</strong> assets
            {activeSiteName ? ` · ${activeSiteName}` : ""}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <PopoverMenu
            label="Import and export options"
            items={[
              {
                id: "import",
                label: "Import spreadsheet",
                description: "Load Excel (.xlsx) or CSV inventory",
                icon: <FileSpreadsheet className="h-4 w-4" />,
                onSelect: () => setImportOpen(true),
              },
              {
                id: "export-xlsx",
                label: "Export to Excel (.xlsx)",
                icon: <Download className="h-4 w-4" />,
                disabled: exporting,
                dividerBefore: true,
                onSelect: () => void handleExportFiltered("xlsx"),
              },
              {
                id: "export-csv",
                label: "Export to CSV",
                icon: <Download className="h-4 w-4" />,
                disabled: exporting,
                onSelect: () => void handleExportFiltered("csv"),
              },
              {
                id: "export-pdf",
                label: "Export printable PDF",
                icon: <Download className="h-4 w-4" />,
                disabled: exporting,
                onSelect: () => void handleExportFiltered("pdf"),
              },
            ]}
          />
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

      {/* Filter Bar */}
      <div className="card space-y-3 p-3">
        <div className="grid grid-cols-1 gap-2 md:grid-cols-12">
          <div className="relative md:col-span-4">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-ink-muted" />
            <input
              type="text"
              className="input-field pl-9"
              placeholder="Search tag, serial number, model, or officer…"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
          </div>

          <select
            className="input-field md:col-span-2"
            value={siteId}
            onChange={(e) => setSiteId(e.target.value)}
            aria-label="Filter by storage site"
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
            aria-label="Filter by status"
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
            aria-label="Filter by category"
          >
            <option value="">All Categories</option>
            {ASSET_CATEGORIES.map((c) => (
              <option key={c.value} value={c.value}>
                {c.label}
              </option>
            ))}
          </select>

          <button
            type="button"
            className={`btn-secondary px-2.5 md:col-span-2 ${
              showFilters || extraCount > 0 ? "border-accent-soft-border bg-accent-soft text-accent-text" : ""
            }`}
            aria-expanded={showFilters}
            onClick={() => setShowFilters((o) => !o)}
          >
            <SlidersHorizontal className="h-4 w-4" />
            <span>Filters{extraCount > 0 ? ` (${extraCount})` : ""}</span>
          </button>
        </div>

        {showFilters && (
          <>
            <div className="flex flex-wrap items-center gap-2 border-t border-line-subtle pt-3">
              <button
                type="button"
                className={`btn-secondary btn-sm ${
                  ruleActive ? "border-accent-soft-border bg-accent-soft text-accent-text" : ""
                }`}
                aria-expanded={ruleBuilderOpen}
                onClick={() => setRuleBuilderOpen((o) => !o)}
              >
                <Filter className="h-3.5 w-3.5" />
                {ruleActive ? "Rules active" : "Rule builder"}
              </button>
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
                className="input-field w-48 py-1.5 text-xs"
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

              {hasAnyFilter && (
                <button
                  type="button"
                  onClick={clearAllFilters}
                  className="squircle-inner inline-flex items-center gap-1 px-2.5 py-1.5 text-xs font-semibold text-signal-danger-text transition hover:bg-signal-danger-bg"
                >
                  <X className="h-3.5 w-3.5" />
                  Clear filters
                </button>
              )}
            </div>

            {ruleBuilderOpen && (
              <div className="space-y-3 border-t border-line-subtle pt-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-2 text-xs font-semibold text-accent-text">
                    <Filter className="h-3.5 w-3.5" />
                    Multi-property filter rules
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
                      Disable rules
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setRuleActive(true);
                        void fetchAssets();
                      }}
                      className="btn-primary btn-sm"
                    >
                      Apply rule filter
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
          </>
        )}
      </div>

      {/* Bulk Action Dock (Hick's Law: 3 primary actions + JTBD overflow menu) */}
      {selectedIds.size > 0 && (
        <div
          className="animate-popover-in squircle-mid flex flex-wrap items-center justify-between gap-3 border border-accent-soft-border bg-surface-elevated px-3.5 py-2.5"
          style={{ boxShadow: "var(--shadow-card)" }}
        >
          <div className="flex items-center gap-2.5 text-xs text-ink-secondary">
            <span className="squircle-inner inline-flex h-5 min-w-[20px] items-center justify-center border border-accent-soft-border bg-accent-soft px-1.5 font-mono text-[11px] font-bold tabular-nums text-accent-text">
              {selectedIds.size}
            </span>
            <span className="font-medium text-ink-primary">
              {selectedIds.size === 1 ? "Asset selected" : `${selectedIds.size} assets selected`}
            </span>
            <button
              type="button"
              onClick={() => setSelectedIds(new Set())}
              className="text-ink-muted underline hover:text-ink-primary"
            >
              Clear
            </button>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={() => stageAssetsForView("custody", selectedArray, "checkout")}
              className="btn-primary btn-sm"
            >
              <ClipboardCheck className="h-3.5 w-3.5" />
              Check out
            </button>
            <button
              type="button"
              onClick={() => stageAssetsForView("armorer", selectedArray, "bulk_repair")}
              className="btn-secondary btn-sm"
            >
              <Wrench className="h-3.5 w-3.5" />
              Log repair
            </button>
            <button
              type="button"
              onClick={() => stageAssetsForView("transfers", selectedArray, "transfer")}
              className="btn-secondary btn-sm"
            >
              <ArrowRightLeft className="h-3.5 w-3.5" />
              Transfer
            </button>
            <PopoverMenu
              label="More bulk actions"
              triggerClassName="btn-secondary btn-sm px-2"
              items={[
                {
                  id: "checkin",
                  label: "Bulk return to vault",
                  icon: <RotateCcw className="h-4 w-4" />,
                  onSelect: () => stageAssetsForView("custody", selectedArray, "checkin"),
                },
                {
                  id: "group",
                  label: "Assign to static group",
                  icon: <FolderPlus className="h-4 w-4" />,
                  onSelect: () => setGroupModalOpen(true),
                },
                {
                  id: "print",
                  label: "Print barcode labels",
                  icon: <Printer className="h-4 w-4" />,
                  onSelect: () => setPrintOpen(true),
                },
              ]}
            />
          </div>
        </div>
      )}

      {/* Virtualized Ledger Table */}
      <div className="card flex min-h-[240px] flex-1 flex-col overflow-hidden">
        <div className="grid grid-cols-12 items-center gap-2 border-b border-line-subtle bg-surface-sunken px-4 py-2.5">
          <div className="col-span-2 flex items-center gap-2.5">
            <input
              type="checkbox"
              checked={allVisibleSelected}
              onChange={toggleSelectAll}
              className="h-4 w-4 rounded border-line-strong"
              aria-label="Select all visible assets"
            />
            <span className="kicker">Tag / Serial</span>
          </div>
          <div className="kicker col-span-3">Asset</div>
          <div className="kicker col-span-2">Caliber / Barrel</div>
          <div className="kicker col-span-2">Site &amp; Custody</div>
          <div className="kicker col-span-2">Status</div>
          <div className="kicker col-span-1 text-right">Rounds</div>
        </div>

        <div ref={parentRef} className="flex-1 overflow-y-auto">
          {loading && assets.length === 0 ? (
            <div className="flex items-center justify-center gap-2 py-16 text-sm text-ink-muted">
              <Loader2 className="h-5 w-5 animate-spin" />
              Loading inventory…
            </div>
          ) : assets.length === 0 ? (
            <div className="py-16 text-center">
              <p className="text-sm font-semibold text-ink-primary">
                No assets match your current filters.
              </p>
              <p className="mt-1 text-xs text-ink-secondary">
                Clear a filter, register a new asset, or import a spreadsheet from the menu above.
              </p>
              {hasAnyFilter && (
                <button
                  type="button"
                  onClick={clearAllFilters}
                  className="btn-secondary btn-sm mt-4"
                >
                  Clear all filters
                </button>
              )}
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
                    className={`grid cursor-pointer grid-cols-12 items-center gap-2 border-b border-line-subtle px-4 text-xs transition-colors duration-100 hover:bg-surface-hover ${
                      checked ? "bg-surface-selected" : ""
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
                        className="h-4 w-4 rounded border-line-strong"
                        aria-label={`Select ${a.asset_tag}`}
                      />
                      <div className="min-w-0">
                        <div className="truncate font-mono text-xs font-semibold text-accent-text">
                          {a.asset_tag}
                        </div>
                        <div className="truncate font-mono text-[11px] text-ink-muted">
                          {a.serial_number}
                        </div>
                      </div>
                    </div>

                    <div className="col-span-3 min-w-0">
                      <div className="flex items-center gap-1.5">
                        <span className="truncate text-[13.5px] font-semibold text-ink-primary">
                          {a.manufacturer_name} {a.model}
                        </span>
                        {a.nfa_regulated && (
                          <span className="shrink-0 rounded border border-signal-danger-border bg-signal-danger-bg px-1 py-0.5 font-mono text-[9.5px] font-bold tracking-wider text-signal-danger-text">
                            NFA
                          </span>
                        )}
                      </div>
                      <div className="truncate text-[11.5px] text-ink-secondary">
                        {formatCategory(a.category)}
                      </div>
                    </div>

                    <div className="col-span-2 min-w-0">
                      <div className="truncate font-medium text-ink-primary">
                        {a.caliber_name || "—"}
                      </div>
                      <div className="truncate text-[11.5px] text-ink-secondary">
                        {a.barrel_length_in ? `${a.barrel_length_in}" bbl` : "—"}
                      </div>
                    </div>

                    <div className="col-span-2 min-w-0">
                      <div className="truncate font-medium text-ink-primary">{a.site_name}</div>
                      <div className="truncate text-[11.5px] text-ink-secondary">
                        {a.assigned_user_name || a.location_name || "Main Vault"}
                      </div>
                    </div>

                    <div className="col-span-2 flex flex-wrap items-center gap-1.5">
                      <StatusBadge status={a.status} />
                      <ConditionBadge condition={a.condition} />
                    </div>

                    <div className="col-span-1 text-right font-mono text-xs font-semibold tabular-nums text-ink-primary">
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
        title={`Create asset group (${selectedArray.length} selected)`}
        subtitle="Save selected equipment into a reusable static group (e.g. Range Loaners, Entry Team)."
        size="sm"
      >
        <form onSubmit={handleCreateStaticGroup} className="space-y-4">
          <div>
            <label className="field-label">Group name *</label>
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
              {savingGroup ? "Saving…" : "Save asset group"}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
};
