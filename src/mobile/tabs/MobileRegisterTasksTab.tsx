import React, { useMemo, useState } from "react";
import {
  CalendarClock,
  CheckCircle2,
  Plus,
  Search,
  Sparkles,
} from "lucide-react";
import { StatusBadge } from "../../components/common/StatusBadge";
import { ASSET_CATEGORIES, formatDate } from "../../lib/format";
import type {
  AssetPatternDto,
  JsonValue,
  MaintenanceTaskDto,
  MobileBootstrapResponse,
  MobileMutationKind,
} from "../../types/models";
import { BarcodeCameraScanner } from "../BarcodeCameraScanner";
import { newMobileOpId } from "../offlineDb";
import { PhotoCaptureControl } from "../PhotoCaptureControl";

interface MobileRegisterTasksTabProps {
  cache: MobileBootstrapResponse | null;
  onQueueAction: (params: {
    kind: MobileMutationKind;
    label: string;
    payload: JsonValue;
    clientOpId?: string;
  }) => Promise<void>;
  onNotify: (msg: string) => void;
}

const MOBILE_PATTERN_PILLS = [
  { id: "", label: "All" },
  { id: "rifle", label: "Rifles" },
  { id: "pistol", label: "Pistols" },
  { id: "shotgun", label: "Shotguns" },
  { id: "revolver", label: "Revolvers" },
  { id: "crossbow", label: "Crossbows" },
  { id: "knife", label: "Knives" },
  { id: "optic", label: "Optics" },
  { id: "suppressor", label: "Suppressors" },
  { id: "launcher", label: "Less-Lethal" },
];

export const MobileRegisterTasksTab: React.FC<MobileRegisterTasksTabProps> = ({
  cache,
  onQueueAction,
  onNotify,
}) => {
  const [subTab, setSubTab] = useState<"register" | "tasks">("register");

  // Quick Register state
  const patterns = useMemo(() => cache?.patterns ?? [], [cache]);
  const sites = useMemo(() => cache?.sites ?? [], [cache]);
  const [patCat, setPatCat] = useState("");
  const [patSearch, setPatSearch] = useState("");
  const [appliedPat, setAppliedPat] = useState<AssetPatternDto | null>(null);
  const [serialNumber, setSerialNumber] = useState("");
  const [assetTag, setAssetTag] = useState("");
  const [category, setCategory] = useState("rifle");
  const [manufacturerName, setManufacturerName] = useState("");
  const [model, setModel] = useState("");
  const [caliberName, setCaliberName] = useState("");
  const [barrelLength, setBarrelLength] = useState("");
  const [siteId, setSiteId] = useState(sites[0]?.id ?? "");
  const [blueprintId, setBlueprintId] = useState<string | null>(null);
  const [nfaRegulated, setNfaRegulated] = useState(false);
  const [notes, setNotes] = useState("");
  const [stagedPhoto, setStagedPhoto] = useState<{
    fileName: string;
    mimeType: string;
    dataBase64: string;
    photoType: string;
    caption: string;
  } | null>(null);

  // Maintenance tasks state
  const tasks = useMemo(
    () => (cache?.maintenance_tasks ?? []).filter((t) => t.status !== "completed"),
    [cache]
  );
  const [activeTask, setActiveTask] = useState<MaintenanceTaskDto | null>(null);
  const [taskNotes, setTaskNotes] = useState("");
  const [completedLocalIds, setCompletedLocalIds] = useState<Set<string>>(new Set());

  const filteredPatterns = useMemo(() => {
    const q = patSearch.trim().toLowerCase();
    return patterns
      .filter((p) => (!patCat ? true : p.category === patCat))
      .filter((p) =>
        !q
          ? true
          : `${p.name} ${p.manufacturer_name} ${p.model} ${p.caliber_name ?? ""}`
              .toLowerCase()
              .includes(q)
      )
      .slice(0, 30);
  }, [patterns, patCat, patSearch]);

  const applyPattern = (p: AssetPatternDto) => {
    setAppliedPat(p);
    setCategory(p.category);
    setManufacturerName(p.manufacturer_name);
    setModel(p.model);
    setCaliberName(p.caliber_name ?? "");
    setBarrelLength(p.barrel_length_in !== null ? String(p.barrel_length_in) : "");
    setBlueprintId(p.blueprint_id);
    setNfaRegulated(p.nfa_regulated);
    onNotify(`Loaded pattern: ${p.name}`);
  };

  const handleRegisterSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const effectiveSite = siteId || sites[0]?.id;
    if (!serialNumber.trim() || !manufacturerName.trim() || !model.trim() || !effectiveSite) {
      onNotify("Please fill Serial Number, Manufacturer, Model, and Site.");
      return;
    }

    const opId = newMobileOpId();
    await onQueueAction({
      clientOpId: opId,
      kind: "quick_register",
      label: `Register ${manufacturerName.trim()} ${model.trim()} (S/N ${serialNumber.trim()})`,
      payload: {
        client_op_id: opId,
        asset_tag: assetTag.trim() || null,
        barcode_value: assetTag.trim() || null,
        serial_number: serialNumber.trim(),
        category,
        subcategory: appliedPat?.subcategory ?? null,
        manufacturer_id: null,
        manufacturer_name: manufacturerName.trim(),
        model: model.trim(),
        caliber_id: null,
        caliber_name: caliberName.trim() || null,
        action_type: appliedPat?.action_type ?? null,
        barrel_length_in: barrelLength ? Number(barrelLength) : null,
        overall_length_in: appliedPat?.overall_length_in ?? null,
        weight_oz: appliedPat?.weight_oz ?? null,
        finish: appliedPat?.finish ?? null,
        site_id: effectiveSite,
        location_id: null,
        condition: "serviceable",
        round_count: 0,
        blueprint_id: blueprintId,
        nfa_regulated: nfaRegulated,
        nfa_tax_stamp: null,
        acquisition_date: new Date().toISOString().slice(0, 10),
        acquisition_cost: null,
        custom_fields_json: null,
        notes: notes.trim() || null,
        // Include optional photo payload right alongside registration for backend convenience
        initial_photo: stagedPhoto
          ? {
              file_name: stagedPhoto.fileName,
              mime_type: stagedPhoto.mimeType,
              data_base64: stagedPhoto.dataBase64,
              photo_type: stagedPhoto.photoType,
              caption: stagedPhoto.caption || null,
              source_device: "mobile",
            }
          : null,
      },
    });

    setSerialNumber("");
    setAssetTag("");
    setNotes("");
    setStagedPhoto(null);
    onNotify(`Registered ${model.trim()} (S/N ${serialNumber.trim()}) — queued for sync.`);
  };

  const handleCompleteTask = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeTask || !taskNotes.trim()) return;
    const opId = newMobileOpId();
    await onQueueAction({
      clientOpId: opId,
      kind: "maintenance_complete",
      label: `Complete Task: ${activeTask.asset_tag} (${activeTask.schedule_name})`,
      payload: {
        client_op_id: opId,
        task_id: activeTask.id,
        notes: taskNotes.trim(),
      },
    });
    setCompletedLocalIds((prev) => new Set(prev).add(activeTask.id));
    setActiveTask(null);
    setTaskNotes("");
    onNotify(`Marked maintenance task complete for ${activeTask.asset_tag}.`);
  };

  return (
    <div className="space-y-4">
      {/* Sub-Tab Toggle */}
      <div className="grid grid-cols-2 gap-2 rounded-xl bg-slate-200 p-1">
        <button
          type="button"
          onClick={() => setSubTab("register")}
          className={`flex items-center justify-center gap-2 rounded-lg py-3 text-sm font-extrabold transition ${
            subTab === "register" ? "bg-surface-sidebar text-white shadow" : "text-slate-700"
          }`}
        >
          <Plus className="h-4 w-4" />
          Quick Register
        </button>
        <button
          type="button"
          onClick={() => setSubTab("tasks")}
          className={`flex items-center justify-center gap-2 rounded-lg py-3 text-sm font-extrabold transition ${
            subTab === "tasks" ? "bg-surface-sidebar text-white shadow" : "text-slate-700"
          }`}
        >
          <CalendarClock className="h-4 w-4" />
          Tasks ({tasks.filter((t) => !completedLocalIds.has(t.id)).length})
        </button>
      </div>

      {subTab === "register" ? (
        <div className="space-y-4">
          {/* 120+ Pattern Quick-Picker */}
          <div className="card space-y-2.5 border-accent-soft-border bg-accent-soft p-4">
            <div className="flex items-center gap-2 text-xs font-extrabold text-accent-text">
              <Sparkles className="h-4 w-4 text-accent-text" />
              1. Pick from {patterns.length}+ Pre-Populated Patterns
            </div>

            <div className="flex gap-1.5 overflow-x-auto pb-1">
              {MOBILE_PATTERN_PILLS.map((p) => (
                <button
                  key={p.id || "all"}
                  type="button"
                  onClick={() => setPatCat(p.id)}
                  className={`shrink-0 rounded-full px-3 py-1 text-xs font-bold ${
                    patCat === p.id
                      ? "bg-surface-sidebar text-white"
                      : "bg-white text-slate-700"
                  }`}
                >
                  {p.label}
                </button>
              ))}
            </div>

            <div className="relative">
              <Search className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
              <input
                type="text"
                className="input-field py-2 pl-9 text-xs"
                placeholder='Search pattern (e.g. "Glock 47", "M4A1", "870", "Ravin")...'
                value={patSearch}
                onChange={(e) => setPatSearch(e.target.value)}
              />
            </div>

            <div className="flex max-h-40 flex-col gap-1.5 overflow-y-auto">
              {filteredPatterns.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => applyPattern(p)}
                  className={`rounded-lg border p-2.5 text-left text-xs ${
                    appliedPat?.id === p.id
                      ? "border-accent-bar bg-surface-sidebar text-white"
                      : "border-slate-200 bg-white text-slate-900"
                  }`}
                >
                  <div className="font-extrabold">{p.name}</div>
                  <div className="text-[11px] opacity-80">
                    {p.manufacturer_name} • {p.caliber_name || p.category}
                    {p.barrel_length_in ? ` • ${p.barrel_length_in}"` : ""}
                  </div>
                </button>
              ))}
            </div>
          </div>

          {/* Scan Serial + Save Form */}
          <form onSubmit={handleRegisterSubmit} className="card space-y-3.5 p-4">
            <div className="text-xs font-extrabold uppercase tracking-wide text-accent-text">
              2. Scan Serial Number &amp; Confirm Details
            </div>

            <BarcodeCameraScanner
              onDetect={(code) => {
                setSerialNumber(code);
                onNotify(`Serial captured: ${code}`);
              }}
              placeholder="Scan barcode on box/receiver for Serial #..."
              buttonLabel="Set S/N"
            />

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <label className="field-label">Serial Number *</label>
                <input
                  type="text"
                  required
                  className="input-field py-2.5 font-mono uppercase"
                  value={serialNumber}
                  onChange={(e) => setSerialNumber(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">Asset Tag # (Auto if blank)</label>
                <input
                  type="text"
                  className="input-field py-2.5 font-mono uppercase"
                  placeholder="Auto-generated"
                  value={assetTag}
                  onChange={(e) => setAssetTag(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">Manufacturer *</label>
                <input
                  type="text"
                  required
                  className="input-field py-2.5"
                  value={manufacturerName}
                  onChange={(e) => setManufacturerName(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">Model *</label>
                <input
                  type="text"
                  required
                  className="input-field py-2.5"
                  value={model}
                  onChange={(e) => setModel(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">Category</label>
                <select
                  className="input-field py-2.5"
                  value={category}
                  onChange={(e) => setCategory(e.target.value)}
                >
                  {ASSET_CATEGORIES.map((c) => (
                    <option key={c.value} value={c.value}>
                      {c.label}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label className="field-label">Caliber / Gauge</label>
                <input
                  type="text"
                  className="input-field py-2.5"
                  value={caliberName}
                  onChange={(e) => setCaliberName(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">Storage Site *</label>
                <select
                  className="input-field py-2.5"
                  value={siteId || sites[0]?.id || ""}
                  onChange={(e) => setSiteId(e.target.value)}
                >
                  {sites.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.name} ({s.code})
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <label className="field-label">Barrel Length (in)</label>
                <input
                  type="number"
                  step="0.1"
                  className="input-field py-2.5"
                  value={barrelLength}
                  onChange={(e) => setBarrelLength(e.target.value)}
                />
              </div>
            </div>

            <div>
              <label className="field-label">Optional Serial / Overview Photo</label>
              {stagedPhoto ? (
                <div className="flex items-center justify-between rounded-lg border border-emerald-300 bg-emerald-50 px-3 py-2 text-xs font-bold text-emerald-900">
                  <span>Photo attached: {stagedPhoto.fileName}</span>
                  <button
                    type="button"
                    onClick={() => setStagedPhoto(null)}
                    className="underline"
                  >
                    Remove
                  </button>
                </div>
              ) : (
                <PhotoCaptureControl
                  compact
                  defaultPhotoType="serial_number"
                  submitLabel="Attach Photo to Registration"
                  onCaptured={(pic) => setStagedPhoto(pic)}
                />
              )}
            </div>

            <div>
              <label className="field-label">Notes</label>
              <input
                type="text"
                className="input-field py-2.5"
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
              />
            </div>

            <button type="submit" className="btn-primary w-full py-3.5 text-base">
              <CheckCircle2 className="h-5 w-5" />
              Register Asset to Armory
            </button>
          </form>
        </div>
      ) : (
        /* Assigned Maintenance Tasks Sub-Tab */
        <div className="space-y-3">
          {tasks.filter((t) => !completedLocalIds.has(t.id)).length === 0 ? (
            <div className="card p-8 text-center text-sm font-bold text-emerald-700">
              All assigned maintenance tasks are complete!
            </div>
          ) : (
            tasks
              .filter((t) => !completedLocalIds.has(t.id))
              .map((tk) => {
                const isOpen = activeTask?.id === tk.id;
                return (
                  <div key={tk.id} className="card space-y-3 p-4">
                    <div className="flex items-start justify-between gap-2">
                      <div>
                        <div className="flex items-center gap-2">
                          <span className="font-mono text-xs font-extrabold text-accent-text">
                            {tk.asset_tag}
                          </span>
                          <StatusBadge status={tk.status} />
                        </div>
                        <div className="mt-1 text-sm font-extrabold text-slate-900">
                          {tk.schedule_name}
                        </div>
                        <div className="text-xs text-slate-500">
                          {tk.asset_model} • Due {formatDate(tk.due_at)}
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={() => {
                          setActiveTask(isOpen ? null : tk);
                          setTaskNotes("");
                        }}
                        className="btn-primary btn-sm"
                      >
                        {isOpen ? "Close" : "Complete"}
                      </button>
                    </div>
                    <p className="rounded-lg bg-slate-50 p-2.5 text-xs text-slate-700">
                      {tk.task_instructions}
                    </p>

                    {isOpen && (
                      <form onSubmit={handleCompleteTask} className="space-y-3 border-t border-slate-200 pt-3">
                        <div>
                          <label className="field-label">Completion Notes *</label>
                          <textarea
                            required
                            className="input-field min-h-[72px]"
                            placeholder="Cleaned bore, checked headspace, lubricated..."
                            value={taskNotes}
                            onChange={(e) => setTaskNotes(e.target.value)}
                          />
                        </div>
                        <PhotoCaptureControl
                          compact
                          defaultPhotoType="repair"
                          submitLabel="Attach Proof Photo"
                          onCaptured={async (pic) => {
                            const opId = newMobileOpId();
                            await onQueueAction({
                              clientOpId: opId,
                              kind: "photo_upload",
                              label: `Task Proof Photo: ${tk.asset_tag}`,
                              payload: {
                                client_op_id: opId,
                                asset_id: tk.asset_id,
                                file_name: pic.fileName,
                                mime_type: pic.mimeType,
                                data_base64: pic.dataBase64,
                                caption: pic.caption || `Proof for ${tk.schedule_name}`,
                                photo_type: pic.photoType,
                                source_device: "mobile",
                              },
                            });
                            onNotify(`Attached proof photo for ${tk.asset_tag}.`);
                          }}
                        />
                        <button type="submit" className="btn-primary w-full py-3">
                          <CheckCircle2 className="h-4 w-4" />
                          Mark Task Complete
                        </button>
                      </form>
                    )}
                  </div>
                );
              })
          )}
        </div>
      )}
    </div>
  );
};
