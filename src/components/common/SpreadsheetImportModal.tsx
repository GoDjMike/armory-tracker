import React, { useEffect, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  FileSpreadsheet,
  FolderOpen,
  Loader2,
  Sparkles,
  Upload,
} from "lucide-react";
import {
  api,
  extractErrorMessage,
  newClientOpId,
  pickSpreadsheetFile,
} from "../../lib/api";
import type { ImportResultDto, SiteDto, SpreadsheetPreview } from "../../types/models";
import { Modal } from "./Modal";

const SYSTEM_FIELDS: { value: string; label: string; required?: boolean }[] = [
  { value: "", label: "— Do Not Import (Skip Column) —" },
  { value: "serial_number", label: "Serial Number (Required)", required: true },
  { value: "asset_tag", label: "Agency Asset Tag #" },
  { value: "barcode_value", label: "Barcode / QR Value" },
  { value: "category", label: "Category (Rifle, Pistol, Shotgun...)" },
  { value: "subcategory", label: "Subcategory / Platform" },
  { value: "manufacturer_name", label: "Manufacturer / Make" },
  { value: "model", label: "Model Name" },
  { value: "caliber_name", label: "Caliber / Gauge" },
  { value: "action_type", label: "Action Type" },
  { value: "barrel_length_in", label: "Barrel Length (Inches)" },
  { value: "overall_length_in", label: "Overall Length (Inches)" },
  { value: "weight_oz", label: "Weight (oz)" },
  { value: "finish", label: "Finish / Color" },
  { value: "status", label: "Status (In Vault, Checked Out...)" },
  { value: "condition", label: "Condition (Serviceable, New...)" },
  { value: "round_count", label: "Round Count" },
  { value: "nfa_tax_stamp", label: "NFA Tax Stamp #" },
  { value: "acquisition_date", label: "Acquisition Date" },
  { value: "acquisition_cost", label: "Acquisition Cost ($)" },
  { value: "notes", label: "Notes / Logbook Remarks" },
];

interface SpreadsheetImportPanelProps {
  sites: SiteDto[];
  defaultSiteId?: string;
  onImportComplete?: (result: ImportResultDto) => void;
  compact?: boolean;
}

export const SpreadsheetImportPanel: React.FC<SpreadsheetImportPanelProps> = ({
  sites,
  defaultSiteId,
  onImportComplete,
}) => {
  const [filePath, setFilePath] = useState<string>("");
  const [preview, setPreview] = useState<SpreadsheetPreview | null>(null);
  const [selectedSheet, setSelectedSheet] = useState<string>("");
  const [headerRowIndex, setHeaderRowIndex] = useState<number>(0);
  const [targetSiteId, setTargetSiteId] = useState<string>(
    defaultSiteId ?? sites[0]?.id ?? ""
  );
  const [mapping, setMapping] = useState<Record<string, string>>({});
  const [deduplicateBySerial, setDeduplicateBySerial] = useState(true);
  const [autoAssignBlueprint, setAutoAssignBlueprint] = useState(true);
  const [savePresetName, setSavePresetName] = useState("");
  const [presets, setPresets] = useState<[string, Record<string, string>][]>([]);
  const [loadingPreview, setLoadingPreview] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<ImportResultDto | null>(null);

  useEffect(() => {
    if (!targetSiteId && sites.length > 0) {
      setTargetSiteId(defaultSiteId ?? sites[0].id);
    }
  }, [sites, defaultSiteId, targetSiteId]);

  useEffect(() => {
    api
      .listImportPresets()
      .then((list) => {
        setPresets(
          list.map(([name, val]) => [name, (val as Record<string, string>) ?? {}])
        );
      })
      .catch(() => {
        // Ignore during onboarding before login
      });
  }, []);

  const loadPreview = async (
    path: string,
    sheet: string | null,
    headerIdx: number
  ) => {
    setLoadingPreview(true);
    setError(null);
    setResult(null);
    try {
      const p = await api.previewSpreadsheet(path, sheet, headerIdx);
      setPreview(p);
      setSelectedSheet(p.selected_sheet);
      setMapping(p.suggested_mapping ?? {});
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setLoadingPreview(false);
    }
  };

  const handleBrowse = async () => {
    try {
      const chosen = await pickSpreadsheetFile();
      if (!chosen) return;
      setFilePath(chosen);
      setHeaderRowIndex(0);
      await loadPreview(chosen, null, 0);
    } catch (err) {
      setError(extractErrorMessage(err));
    }
  };

  const handleSheetChange = async (sheet: string) => {
    setSelectedSheet(sheet);
    if (filePath) {
      await loadPreview(filePath, sheet, headerRowIndex);
    }
  };

  const handleHeaderRowChange = async (idx: number) => {
    const safeIdx = Math.max(0, idx);
    setHeaderRowIndex(safeIdx);
    if (filePath) {
      await loadPreview(filePath, selectedSheet || null, safeIdx);
    }
  };

  const hasSerialMapped = Object.values(mapping).includes("serial_number");

  const handleRunImport = async () => {
    if (!preview || !targetSiteId) return;
    setImporting(true);
    setError(null);
    try {
      const cleanedMapping: Record<string, string> = {};
      for (const [k, v] of Object.entries(mapping)) {
        if (v) cleanedMapping[k] = v;
      }
      const res = await api.executeSpreadsheetImport({
        client_op_id: newClientOpId(),
        file_path: preview.file_path,
        sheet_name: selectedSheet || null,
        header_row_index: headerRowIndex,
        target_site_id: targetSiteId,
        field_mapping: cleanedMapping,
        deduplicate_by_serial: deduplicateBySerial,
        auto_assign_blueprint: autoAssignBlueprint,
        save_preset_name: savePresetName.trim() || null,
      });
      setResult(res);
      onImportComplete?.(res);
    } catch (err) {
      setError(extractErrorMessage(err));
    } finally {
      setImporting(false);
    }
  };

  return (
    <div className="space-y-5">
      {/* File Picker Banner */}
      <div className="flex flex-wrap items-center justify-between gap-4 rounded-xl border-2 border-dashed border-slate-300 bg-slate-50 p-5 dark:border-slate-700 dark:bg-slate-800/50">
        <div className="flex items-center gap-3.5">
          <div className="flex h-12 w-12 items-center justify-center rounded-xl bg-mo-navy/10 text-mo-navy dark:bg-mo-gold/20 dark:text-teal-300">
            <FileSpreadsheet className="h-6 w-6" />
          </div>
          <div>
            <div className="text-sm font-semibold text-slate-900 dark:text-slate-100">
              {preview ? preview.file_name : "Choose Your Existing Excel or CSV File"}
            </div>
            <p className="text-xs text-slate-600 dark:text-slate-400">
              Supports Excel (.xlsx, .xls, .xlsm) and CSV (.csv). Columns are automatically matched.
            </p>
          </div>
        </div>
        <button type="button" onClick={handleBrowse} className="btn-primary">
          <FolderOpen className="h-4 w-4" />
          {preview ? "Pick Different File" : "Browse Spreadsheet File"}
        </button>
      </div>

      {loadingPreview && (
        <div className="flex items-center justify-center gap-3 py-8 text-slate-600 dark:text-slate-300">
          <Loader2 className="h-5 w-5 animate-spin" />
          <span className="text-sm font-medium">Reading spreadsheet sheets and column headers...</span>
        </div>
      )}

      {error && (
        <div className="flex items-start gap-2.5 rounded-lg border border-red-300 bg-red-50 p-3.5 text-sm text-red-800 dark:border-red-800 dark:bg-red-950/60 dark:text-red-200">
          <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
          <span>{error}</span>
        </div>
      )}

      {preview && !loadingPreview && (
        <>
          {/* Sheet, Header Row, Target Site, Preset Controls */}
          <div className="grid grid-cols-1 gap-4 rounded-xl border border-slate-200 bg-white p-4 dark:border-slate-700 dark:bg-slate-900 md:grid-cols-4">
            <div>
              <label className="field-label">Worksheet Tab</label>
              <select
                className="input-field"
                value={selectedSheet}
                onChange={(e) => handleSheetChange(e.target.value)}
              >
                {preview.sheets.map((s) => (
                  <option key={s} value={s}>
                    {s}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="field-label">Header Row # (0 = First Row)</label>
              <input
                type="number"
                min={0}
                max={20}
                className="input-field"
                value={headerRowIndex}
                onChange={(e) => handleHeaderRowChange(Number(e.target.value))}
              />
            </div>
            <div>
              <label className="field-label">Destination Storage Site *</label>
              <select
                className="input-field"
                value={targetSiteId}
                onChange={(e) => setTargetSiteId(e.target.value)}
              >
                {sites.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name} ({s.code})
                  </option>
                ))}
              </select>
            </div>
            {presets.length > 0 && (
              <div>
                <label className="field-label">Load Saved Mapping Preset</label>
                <select
                  className="input-field"
                  defaultValue=""
                  onChange={(e) => {
                    const found = presets.find(([name]) => name === e.target.value);
                    if (found) setMapping({ ...found[1] });
                  }}
                >
                  <option value="">Select preset...</option>
                  {presets.map(([name]) => (
                    <option key={name} value={name}>
                      {name}
                    </option>
                  ))}
                </select>
              </div>
            )}
          </div>

          {/* Side-by-Side Field Mapping */}
          <div className="rounded-xl border border-slate-200 bg-white dark:border-slate-700 dark:bg-slate-900">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-200 px-4 py-3 dark:border-slate-800">
              <div>
                <h4 className="text-sm font-semibold text-slate-900 dark:text-slate-100">
                  Match Your Spreadsheet Columns ({preview.total_rows} rows detected)
                </h4>
                <p className="text-xs text-slate-500">
                  Verify how each spreadsheet column maps into the Armory Tracker database.
                </p>
              </div>
              {!hasSerialMapped && (
                <span className="inline-flex items-center gap-1 rounded-full bg-amber-100 px-3 py-1 text-xs font-semibold text-amber-900">
                  <AlertTriangle className="h-3.5 w-3.5" />
                  Map at least "Serial Number" to import
                </span>
              )}
            </div>
            <div className="max-h-72 divide-y divide-slate-100 overflow-y-auto dark:divide-slate-800">
              {preview.headers.map((header, colIdx) => {
                const mappedVal = mapping[header] ?? "";
                const sampleVal = preview.sample_rows[0]?.[colIdx] ?? "";
                return (
                  <div
                    key={`${header}-${colIdx}`}
                    className="grid grid-cols-1 items-center gap-3 px-4 py-2.5 md:grid-cols-12"
                  >
                    <div className="md:col-span-4">
                      <div className="text-sm font-semibold text-slate-900 dark:text-slate-100">
                        {header || `(Column ${colIdx + 1})`}
                      </div>
                      <div className="truncate text-xs text-slate-500">
                        Sample: <span className="font-mono">{sampleVal || "—"}</span>
                      </div>
                    </div>
                    <div className="text-center text-xs font-semibold text-slate-400 md:col-span-1">
                      →
                    </div>
                    <div className="md:col-span-7">
                      <select
                        className={`input-field ${
                          mappedVal
                            ? "border-emerald-400 bg-emerald-50/40 dark:border-emerald-700 dark:bg-emerald-950/20"
                            : ""
                        }`}
                        value={mappedVal}
                        onChange={(e) =>
                          setMapping((prev) => ({ ...prev, [header]: e.target.value }))
                        }
                      >
                        {SYSTEM_FIELDS.map((sf) => (
                          <option key={sf.value} value={sf.value}>
                            {sf.label}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Live Sample Data Preview */}
          {preview.sample_rows.length > 0 && (
            <div className="rounded-xl border border-slate-200 dark:border-slate-700">
              <div className="border-b border-slate-200 bg-slate-50 px-4 py-2 text-xs font-semibold text-slate-600 dark:border-slate-800 dark:bg-slate-800/60 dark:text-slate-300">
                Live Preview (First {preview.sample_rows.length} Rows)
              </div>
              <div className="overflow-x-auto">
                <table className="min-w-full divide-y divide-slate-200 text-xs dark:divide-slate-800">
                  <thead className="bg-slate-50 dark:bg-slate-900">
                    <tr>
                      {preview.headers.map((h, i) => (
                        <th key={i} className="whitespace-nowrap px-3 py-2 text-left font-semibold text-slate-700 dark:text-slate-300">
                          {h}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
                    {preview.sample_rows.slice(0, 5).map((row, rIdx) => (
                      <tr key={rIdx}>
                        {preview.headers.map((_, cIdx) => (
                          <td key={cIdx} className="whitespace-nowrap px-3 py-1.5 text-slate-600 dark:text-slate-300">
                            {row[cIdx] ?? ""}
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {/* Options + Run */}
          <div className="grid grid-cols-1 gap-4 rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-700 dark:bg-slate-800/50 md:grid-cols-3">
            <label className="flex cursor-pointer items-start gap-2.5 text-sm">
              <input
                type="checkbox"
                checked={deduplicateBySerial}
                onChange={(e) => setDeduplicateBySerial(e.target.checked)}
                className="mt-1 h-4 w-4 rounded border-slate-300 text-mo-navy"
              />
              <span>
                <strong className="block text-slate-900 dark:text-slate-100">Skip Duplicate Serials</strong>
                <span className="text-xs text-slate-500">Prevent importing any firearm already in the database</span>
              </span>
            </label>
            <label className="flex cursor-pointer items-start gap-2.5 text-sm">
              <input
                type="checkbox"
                checked={autoAssignBlueprint}
                onChange={(e) => setAutoAssignBlueprint(e.target.checked)}
                className="mt-1 h-4 w-4 rounded border-slate-300 text-mo-navy"
              />
              <span>
                <strong className="flex items-center gap-1 text-slate-900 dark:text-slate-100">
                  <Sparkles className="h-3.5 w-3.5 text-teal-700 dark:text-teal-300" />
                  Auto-Assign BOM Blueprints
                </strong>
                <span className="text-xs text-slate-500">Automatically build component parts trees (AR-15, Glock, 870, etc.)</span>
              </span>
            </label>
            <div>
              <label className="field-label">Save Mapping Preset As (Optional)</label>
              <input
                type="text"
                className="input-field"
                placeholder="e.g. Troop F Excel Logbook"
                value={savePresetName}
                onChange={(e) => setSavePresetName(e.target.value)}
              />
            </div>
          </div>

          <div className="flex justify-end">
            <button
              type="button"
              disabled={importing || !hasSerialMapped || !targetSiteId}
              onClick={handleRunImport}
              className="btn-primary px-6 py-3"
            >
              {importing ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <Upload className="h-4 w-4" />
              )}
              {importing
                ? "Importing Assets..."
                : `Import ${preview.total_rows} Rows into Armory`}
            </button>
          </div>
        </>
      )}

      {/* Import Result Summary */}
      {result && (
        <div className="rounded-xl border border-emerald-300 bg-emerald-50 p-4 dark:border-emerald-800 dark:bg-emerald-950/50">
          <div className="flex items-center gap-2 text-emerald-900 dark:text-emerald-200">
            <CheckCircle2 className="h-5 w-5" />
            <h4 className="font-semibold">Spreadsheet Import Complete</h4>
          </div>
          <div className="mt-3 grid grid-cols-3 gap-3 text-center">
            <div className="rounded-lg bg-white p-2.5 shadow-sm dark:bg-slate-900">
              <div className="text-xl font-semibold text-emerald-700 dark:text-emerald-400">
                {result.imported_count}
              </div>
              <div className="text-xs text-slate-600 dark:text-slate-400">Imported Assets</div>
            </div>
            <div className="rounded-lg bg-white p-2.5 shadow-sm dark:bg-slate-900">
              <div className="text-xl font-semibold text-amber-700 dark:text-amber-400">
                {result.skipped_duplicates}
              </div>
              <div className="text-xs text-slate-600 dark:text-slate-400">Duplicates Skipped</div>
            </div>
            <div className="rounded-lg bg-white p-2.5 shadow-sm dark:bg-slate-900">
              <div className="text-xl font-semibold text-red-700 dark:text-red-400">
                {result.error_rows.length}
              </div>
              <div className="text-xs text-slate-600 dark:text-slate-400">Row Errors</div>
            </div>
          </div>
          {result.error_rows.length > 0 && (
            <div className="mt-3 max-h-32 overflow-y-auto rounded border border-red-200 bg-white p-2 text-xs text-red-700 dark:border-red-900 dark:bg-slate-950 dark:text-red-300">
              {result.error_rows.map((er, i) => (
                <div key={i}>
                  Row {er.row_number}: {er.reason}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
};

interface SpreadsheetImportModalProps {
  open: boolean;
  onClose: () => void;
  sites: SiteDto[];
  defaultSiteId?: string;
  onImportComplete?: (result: ImportResultDto) => void;
}

export const SpreadsheetImportModal: React.FC<SpreadsheetImportModalProps> = ({
  open,
  onClose,
  sites,
  defaultSiteId,
  onImportComplete,
}) => {
  return (
    <Modal
      open={open}
      onClose={onClose}
      title="Import Inventory from Excel or CSV"
      subtitle="Bring existing pen-and-paper or spreadsheet armory logs directly into the Armory Tracker database."
      size="xl"
    >
      <SpreadsheetImportPanel
        sites={sites}
        defaultSiteId={defaultSiteId}
        onImportComplete={onImportComplete}
      />
    </Modal>
  );
};
