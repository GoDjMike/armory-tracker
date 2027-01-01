import React, { useEffect, useState } from "react";
import {
  Bookmark,
  Download,
  FileBarChart2,
  Loader2,
  Save,
  SlidersHorizontal,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage, pickExportSavePath } from "../../lib/api";
import type { CustomReportConfig, FilterRuleGroup } from "../../types/models";
import { createEmptyRuleGroup, RuleBuilder } from "../assets/RuleBuilder";

const DOMAIN_COLUMNS: Record<string, { key: string; label: string }[]> = {
  assets: [
    { key: "asset_tag", label: "Asset Tag #" },
    { key: "serial_number", label: "Serial Number" },
    { key: "category", label: "Category" },
    { key: "manufacturer_name", label: "Manufacturer" },
    { key: "model", label: "Model" },
    { key: "caliber_name", label: "Caliber / Gauge" },
    { key: "barrel_length_in", label: "Barrel Length (in)" },
    { key: "site_name", label: "Storage Site" },
    { key: "status", label: "Status" },
    { key: "condition", label: "Condition" },
    { key: "round_count", label: "Round Count" },
    { key: "assigned_user_name", label: "Assigned Officer" },
    { key: "nfa_tax_stamp", label: "NFA Tax Stamp" },
    { key: "acquisition_cost", label: "Acquisition Cost" },
  ],
  repairs: [
    { key: "work_order_number", label: "Work Order #" },
    { key: "asset_tag", label: "Asset Tag" },
    { key: "serial_number", label: "Serial #" },
    { key: "work_type", label: "Work Type" },
    { key: "status", label: "Status" },
    { key: "summary", label: "Summary" },
    { key: "armorer_name", label: "Armorer" },
    { key: "function_check_passed", label: "Function Check" },
    { key: "parts_cost", label: "Parts Cost" },
    { key: "created_at", label: "Date" },
  ],
  custody: [
    { key: "occurred_at", label: "Date & Time" },
    { key: "action", label: "Action" },
    { key: "asset_tag", label: "Asset Tag" },
    { key: "serial_number", label: "Serial #" },
    { key: "recipient_name", label: "Officer Name" },
    { key: "recipient_badge", label: "Badge #" },
    { key: "purpose", label: "Purpose" },
    { key: "rounds_fired", label: "Rounds Fired" },
    { key: "actor_name", label: "Vault Clerk" },
  ],
  transfers: [
    { key: "transfer_number", label: "Transfer #" },
    { key: "transfer_type", label: "Type" },
    { key: "origin_site_name", label: "Origin Site" },
    { key: "dest_site_name", label: "Destination Site" },
    { key: "status", label: "Status" },
    { key: "expires_at", label: "Return Due" },
    { key: "initiator_name", label: "Initiator" },
    { key: "origin_approver_name", label: "Supervisor" },
    { key: "receiver_name", label: "Receiver" },
  ],
  maintenance: [
    { key: "schedule_name", label: "Schedule Name" },
    { key: "asset_tag", label: "Asset Tag" },
    { key: "serial_number", label: "Serial #" },
    { key: "site_name", label: "Site" },
    { key: "assigned_user_name", label: "Assigned To" },
    { key: "due_at", label: "Due Date" },
    { key: "status", label: "Status" },
    { key: "completed_at", label: "Completed Date" },
  ],
  audit: [
    { key: "seq_id", label: "Seq #" },
    { key: "occurred_at", label: "Timestamp" },
    { key: "actor_name", label: "User" },
    { key: "action_type", label: "Action" },
    { key: "entity_type", label: "Record Type" },
    { key: "summary", label: "Summary" },
    { key: "workstation_id", label: "Workstation" },
    { key: "entry_hash", label: "SHA-256 Hash" },
  ],
  ammo: [
    { key: "site_name", label: "Storage Site" },
    { key: "caliber_name", label: "Caliber" },
    { key: "manufacturer_name", label: "Manufacturer" },
    { key: "product_name", label: "Product" },
    { key: "grain_weight", label: "Grain" },
    { key: "bullet_type", label: "Bullet Type" },
    { key: "lot_number", label: "Lot #" },
    { key: "qty_rounds", label: "Rounds On Hand" },
    { key: "low_stock_threshold", label: "Low Threshold" },
  ],
  bom: [
    { key: "asset_tag", label: "Asset Tag" },
    { key: "part_code", label: "Part Code" },
    { key: "subsystem", label: "Subsystem" },
    { key: "display_name", label: "Component Name" },
    { key: "manufacturer_name", label: "Part Maker" },
    { key: "is_aftermarket", label: "Aftermarket" },
    { key: "condition", label: "Condition" },
    { key: "round_count", label: "Part Rounds" },
    { key: "service_interval_rounds", label: "Service Interval" },
  ],
};

export const ReportsView: React.FC = () => {
  const { sites, calibers, manufacturers, systemStatus, addToast } = useApp();

  const [templates, setTemplates] = useState<CustomReportConfig[]>([]);
  const [domain, setDomain] = useState<string>("assets");
  const [reportName, setReportName] = useState("Quarterly Armory Tracker Inventory Report");
  const [headerTitle, setHeaderTitle] = useState(
    `${systemStatus?.agency_name || "Armory Tracker"} — Official Property Audit`
  );
  const [columns, setColumns] = useState<string[]>(
    DOMAIN_COLUMNS.assets.slice(0, 10).map((c) => c.key)
  );
  const [useRules, setUseRules] = useState(false);
  const [filterAst, setFilterAst] = useState<FilterRuleGroup>(createEmptyRuleGroup());
  const [groupBy, setGroupBy] = useState("");
  const [sortBy, setSortBy] = useState("asset_tag");
  const [sortDir, setSortDir] = useState<"asc" | "desc">("asc");
  const [includeSigBlock, setIncludeSigBlock] = useState(true);
  const [busy, setBusy] = useState(false);

  const loadTemplates = async () => {
    try {
      const list = await api.listReportTemplates();
      setTemplates(list);
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    void loadTemplates();
  }, []);

  const availableCols = DOMAIN_COLUMNS[domain] ?? DOMAIN_COLUMNS.assets;

  const handleDomainChange = (nextDomain: string) => {
    setDomain(nextDomain);
    const cols = DOMAIN_COLUMNS[nextDomain] ?? [];
    setColumns(cols.map((c) => c.key));
    setSortBy(cols[0]?.key ?? "");
    setGroupBy("");
  };

  const toggleColumn = (key: string) => {
    setColumns((prev) =>
      prev.includes(key) ? prev.filter((k) => k !== key) : [...prev, key]
    );
  };

  const buildConfig = (): CustomReportConfig => ({
    id: null,
    name: reportName.trim() || "Custom Report",
    domain,
    columns,
    filter_ast: useRules && domain === "assets" && filterAst.rules.length > 0 ? filterAst : null,
    group_by: groupBy || null,
    sort_by: sortBy || null,
    sort_dir: sortDir,
    header_title: headerTitle.trim() || null,
    include_signature_block: includeSigBlock,
  });

  const handleSaveTemplate = async () => {
    if (!reportName.trim()) {
      addToast("warning", "Template Name Required", "Give your report a clear name before saving.");
      return;
    }
    setBusy(true);
    try {
      await api.saveReportTemplate(buildConfig());
      await loadTemplates();
      addToast("success", "Report Template Saved", `"${reportName.trim()}" is saved for 1-click reuse.`);
    } catch (err) {
      addToast("error", "Could not save template", extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleExport = async (format: "xlsx" | "csv" | "pdf" | "json") => {
    if (columns.length === 0) {
      addToast("warning", "Choose Columns", "Select at least one column to include in the report.");
      return;
    }
    setBusy(true);
    try {
      const safeFile = reportName.trim().replace(/[^a-zA-Z0-9_-]+/g, "-") || "Armory-Report";
      const outputPath = await pickExportSavePath(safeFile, format);
      if (!outputPath) {
        setBusy(false);
        return;
      }
      await api.runCustomReport(buildConfig(), format, outputPath);
      addToast(
        "success",
        "Official Report Generated",
        `Saved ${format.toUpperCase()} report to ${outputPath}`
      );
    } catch (err) {
      addToast("error", "Report Export Failed", extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const applyTemplate = (tpl: CustomReportConfig) => {
    setReportName(tpl.name);
    setDomain(tpl.domain);
    setColumns(tpl.columns);
    setHeaderTitle(tpl.header_title ?? "");
    setGroupBy(tpl.group_by ?? "");
    setSortBy(tpl.sort_by ?? "");
    setSortDir(tpl.sort_dir ?? "asc");
    setIncludeSigBlock(tpl.include_signature_block);
    if (tpl.filter_ast) {
      setFilterAst(tpl.filter_ast);
      setUseRules(true);
    } else {
      setUseRules(false);
    }
    addToast("info", "Template Loaded", `Loaded "${tpl.name}".`);
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
            Custom Reporting Studio
          </h1>
          <p className="text-sm text-slate-600 dark:text-slate-400">
            Build state-audit-ready Excel, CSV, PDF, and JSON reports with custom columns, rule filters, and official signature blocks.
          </p>
        </div>

        <button
          type="button"
          disabled={busy}
          onClick={handleSaveTemplate}
          className="btn-secondary"
        >
          <Save className="h-4 w-4" />
          Save as Reusable Template
        </button>
      </div>

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        {/* Left: Saved Templates */}
        <div className="card p-4 lg:col-span-3">
          <h2 className="mb-3 flex items-center gap-2 text-sm font-semibold text-slate-900 dark:text-white">
            <Bookmark className="h-4 w-4 text-teal-700 dark:text-teal-300" />
            Saved Templates ({templates.length})
          </h2>
          {templates.length === 0 ? (
            <p className="text-xs text-slate-500">
              No saved templates yet. Configure a report on the right and click "Save as Reusable Template".
            </p>
          ) : (
            <div className="space-y-2">
              {templates.map((tpl, i) => (
                <button
                  key={tpl.id ?? i}
                  type="button"
                  onClick={() => applyTemplate(tpl)}
                  className="w-full rounded-lg border border-slate-200 bg-slate-50 p-3 text-left text-xs transition hover:border-mo-navy dark:border-slate-800 dark:bg-slate-800/50 dark:hover:border-mo-gold"
                >
                  <div className="font-semibold text-slate-900 dark:text-white">{tpl.name}</div>
                  <div className="mt-0.5 text-xs uppercase text-slate-500">
                    {tpl.domain} • {tpl.columns.length} columns
                  </div>
                </button>
              ))}
            </div>
          )}
        </div>

        {/* Right: Report Builder */}
        <div className="card space-y-5 p-6 lg:col-span-9">
          {/* Domain & Title */}
          <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
            <div>
              <label className="field-label">Report type</label>
              <select
                className="input-field"
                value={domain}
                onChange={(e) => handleDomainChange(e.target.value)}
              >
                <option value="assets">Asset Inventory</option>
                <option value="repairs">Armorer Repairs &amp; Work Orders</option>
                <option value="custody">Officer Check-Out / Check-In Log</option>
                <option value="transfers">Site-to-Site Transfers</option>
                <option value="maintenance">Maintenance Tasks</option>
                <option value="audit">Immutable Audit Ledger</option>
                <option value="ammo">Ammunition Vault Lots</option>
                <option value="bom">BOM Components &amp; Wear</option>
              </select>
            </div>
            <div>
              <label className="field-label">Report Template Name *</label>
              <input
                type="text"
                className="input-field"
                value={reportName}
                onChange={(e) => setReportName(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Printed Document Header Title</label>
              <input
                type="text"
                className="input-field"
                value={headerTitle}
                onChange={(e) => setHeaderTitle(e.target.value)}
              />
            </div>
          </div>

          <details className="disclosure border-y border-slate-200 dark:border-slate-700">
            <summary>Report columns <small>{columns.length} of {availableCols.length} selected</small></summary>
            <div className="mb-2 flex justify-end">
              <div className="flex gap-2 text-xs">
                <button
                  type="button"
                  onClick={() => setColumns(availableCols.map((c) => c.key))}
                  className="font-semibold text-mo-navy hover:underline dark:text-teal-300"
                >
                  Select All
                </button>
                <button
                  type="button"
                  onClick={() => setColumns([])}
                  className="font-semibold text-slate-500 hover:underline"
                >
                  Clear
                </button>
              </div>
            </div>
            <div className="grid grid-cols-2 gap-2 rounded-xl border border-slate-200 bg-slate-50 p-3 dark:border-slate-800 dark:bg-slate-800/40 sm:grid-cols-3 md:grid-cols-4">
              {availableCols.map((col) => {
                const checked = columns.includes(col.key);
                return (
                  <label
                    key={col.key}
                    className="flex cursor-pointer items-center gap-2 rounded px-2 py-1 text-xs font-semibold hover:bg-white dark:hover:bg-slate-800"
                  >
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={() => toggleColumn(col.key)}
                      className="h-4 w-4 rounded border-slate-300"
                    />
                    <span className="truncate">{col.label}</span>
                  </label>
                );
              })}
            </div>
          </details>

          {/* Optional Rule Filter for Assets */}
          {domain === "assets" && (
            <div className="space-y-3 rounded-xl border border-slate-200 p-4 dark:border-slate-800">
              <label className="flex cursor-pointer items-center gap-2 text-sm font-semibold text-slate-900 dark:text-white">
                <input
                  type="checkbox"
                  checked={useRules}
                  onChange={(e) => setUseRules(e.target.checked)}
                  className="h-4 w-4 rounded"
                />
                <SlidersHorizontal className="h-4 w-4 text-teal-700 dark:text-teal-300" />
                Filter assets by rule
              </label>
              {useRules && (
                <RuleBuilder
                  value={filterAst}
                  onChange={setFilterAst}
                  sites={sites}
                  calibers={calibers}
                  manufacturers={manufacturers}
                  compact
                />
              )}
            </div>
          )}

          <details className="disclosure">
            <summary>Grouping, sorting and PDF signatures
              <small>{[groupBy && "Grouped", sortBy && "Sorted", includeSigBlock && "Signature block"].filter(Boolean).join(" · ")}</small>
            </summary>
          <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
            <div>
              <label className="field-label">Group Rows By (Optional)</label>
              <select
                className="input-field"
                value={groupBy}
                onChange={(e) => setGroupBy(e.target.value)}
              >
                <option value="">No Grouping</option>
                {availableCols.map((c) => (
                  <option key={c.key} value={c.key}>
                    {c.label}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="field-label">Sort By Column</label>
              <select
                className="input-field"
                value={sortBy}
                onChange={(e) => setSortBy(e.target.value)}
              >
                {availableCols.map((c) => (
                  <option key={c.key} value={c.key}>
                    {c.label}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="field-label">Sort Direction</label>
              <select
                className="input-field"
                value={sortDir}
                onChange={(e) => setSortDir(e.target.value as "asc" | "desc")}
              >
                <option value="asc">Ascending (A → Z / Low → High)</option>
                <option value="desc">Descending (Z → A / High → Low)</option>
              </select>
            </div>
          </div>

          <label className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-slate-200 bg-slate-50 p-3 text-sm font-semibold dark:border-slate-800 dark:bg-slate-800/40">
            <input
              type="checkbox"
              checked={includeSigBlock}
              onChange={(e) => setIncludeSigBlock(e.target.checked)}
              className="h-4 w-4 rounded"
            />
            Include Custodian &amp; Auditor Signature Block on PDF Exports
          </label>

          </details>

          {/* Export Buttons */}
          <div className="flex flex-wrap items-center justify-between gap-3 border-t border-slate-200 pt-4 dark:border-slate-800">
            <div className="flex items-center gap-2 text-xs text-slate-500">
              <FileBarChart2 className="h-4 w-4" />
              Export runs locally and saves directly to your chosen folder.
            </div>
            <div className="flex flex-wrap gap-2">
              {(
                [
                  { fmt: "xlsx" as const, label: "Export Excel (.xlsx)", cls: "btn-primary" },
                  { fmt: "pdf" as const, label: "Export Official PDF", cls: "btn-gold" },
                  { fmt: "csv" as const, label: "Export CSV", cls: "btn-secondary" },
                  { fmt: "json" as const, label: "Export JSON", cls: "btn-secondary" },
                ] as const
              ).map((b) => (
                <button
                  key={b.fmt}
                  type="button"
                  disabled={busy}
                  onClick={() => handleExport(b.fmt)}
                  className={b.cls}
                >
                  {busy ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : (
                    <Download className="h-4 w-4" />
                  )}
                  {b.label}
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
