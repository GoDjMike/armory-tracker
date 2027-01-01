import React, { useEffect, useMemo, useState } from "react";
import { ChevronDown, Layers, Loader2, RotateCcw } from "lucide-react";
import { useApp } from "../../context/AppContext";
import { useDraftStorage } from "../../hooks/useDraftStorage";
import { api, extractErrorMessage, newClientOpId } from "../../lib/api";
import { ASSET_CATEGORIES, ASSET_CONDITIONS } from "../../lib/format";
import type {
  AssetDto,
  AssetPatternDto,
  JsonValue,
  SiteCustomFieldDef,
  SiteLocationDto,
} from "../../types/models";
import { Modal } from "../common/Modal";
import { SearchableSelect } from "../common/SearchableSelect";

const PATTERN_CATEGORY_PILLS: { id: string; label: string }[] = [
  { id: "", label: "All Patterns" },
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

interface AssetRegistrationModalProps {
  open: boolean;
  onClose: () => void;
  defaultSiteId?: string;
  editingAsset?: AssetDto | null;
  onSaved?: (asset: AssetDto) => void;
}

export const AssetRegistrationModal: React.FC<AssetRegistrationModalProps> = ({
  open,
  onClose,
  defaultSiteId,
  editingAsset = null,
  onSaved,
}) => {
  const {
    currentUser,
    sites,
    calibers,
    manufacturers,
    blueprints,
    assetPatterns,
    refreshReferenceData,
    bumpDataRevision,
    addToast,
  } = useApp();

  const isEdit = Boolean(editingAsset);
  const formId = React.useId();
  const serialRef = React.useRef<HTMLInputElement>(null);
  const initialSite = sites.find(s => s.id === defaultSiteId)?.id
    ?? sites.find(s => s.id === currentUser?.default_site_id)?.id ?? sites[0]?.id ?? "";

  // Quick-Fill Pattern Picker state
  const [patternCategory, setPatternCategory] = useState("");
  const [patternSearch, setPatternSearch] = useState("");
  const [appliedPattern, setAppliedPattern] = useState<AssetPatternDto | null>(null);
  const [patternPickerOpen, setPatternPickerOpen] = useState(false);

  const [assetTag, setAssetTag] = useState("");
  const [barcodeValue, setBarcodeValue] = useState("");
  const [serialNumber, setSerialNumber] = useState("");
  const [category, setCategory] = useState("rifle");
  const [subcategory, setSubcategory] = useState("");
  const [manufacturerId, setManufacturerId] = useState<string | null>(null);
  const [manufacturerName, setManufacturerName] = useState("");
  const [model, setModel] = useState("");
  const [caliberId, setCaliberId] = useState<string | null>(null);
  const [caliberName, setCaliberName] = useState("");
  const [actionType, setActionType] = useState("");
  const [barrelLength, setBarrelLength] = useState("");
  const [overallLength, setOverallLength] = useState("");
  const [weightOz, setWeightOz] = useState("");
  const [finish, setFinish] = useState("");
  const [siteId, setSiteId] = useState(sites[0]?.id ?? "");
  const [locationId, setLocationId] = useState("");
  const [locations, setLocations] = useState<SiteLocationDto[]>([]);
  const [condition, setCondition] = useState("serviceable");
  const [roundCount, setRoundCount] = useState("0");
  const [blueprintId, setBlueprintId] = useState("");
  const [nfaRegulated, setNfaRegulated] = useState(false);
  const [nfaTaxStamp, setNfaTaxStamp] = useState("");
  const [acquisitionDate, setAcquisitionDate] = useState("");
  const [acquisitionCost, setAcquisitionCost] = useState("");
  const [notes, setNotes] = useState("");
  const [reasonNotes, setReasonNotes] = useState("");
  const [customFields, setCustomFields] = useState<Record<string, string>>({});
  const [busy, setBusy] = useState(false);

  const draft = useDraftStorage<{
    serialNumber: string;
    category: string;
    manufacturerId: string | null;
    manufacturerName: string;
    model: string;
    siteId: string;
    condition: string;
    nfaRegulated: boolean;
    nfaTaxStamp: string;
    notes: string;
  }>("at_draft_register_asset", open && !isEdit);

  // Auto-save non-empty drafts locally (Postel's Law)
  useEffect(() => {
    if (!open || isEdit) return;
    if (!serialNumber && !model && !manufacturerName && !notes) return;
    const t = window.setTimeout(() => {
      draft.saveDraft({
        serialNumber,
        category,
        manufacturerId,
        manufacturerName,
        model,
        siteId,
        condition,
        nfaRegulated,
        nfaTaxStamp,
        notes,
      });
    }, 300);
    return () => window.clearTimeout(t);
  }, [
    open,
    isEdit,
    serialNumber,
    category,
    manufacturerId,
    manufacturerName,
    model,
    siteId,
    condition,
    nfaRegulated,
    nfaTaxStamp,
    notes,
    draft.saveDraft,
  ]);

  // Hydrate form when opened
  useEffect(() => {
    if (!open) return;
    setPatternPickerOpen(false);
    if (editingAsset) {
      setAssetTag(editingAsset.asset_tag);
      setBarcodeValue(editingAsset.barcode_value);
      setSerialNumber(editingAsset.serial_number);
      setCategory(editingAsset.category);
      setSubcategory(editingAsset.subcategory ?? "");
      setManufacturerId(editingAsset.manufacturer_id);
      setManufacturerName(editingAsset.manufacturer_name);
      setModel(editingAsset.model);
      setCaliberId(editingAsset.caliber_id);
      setCaliberName(editingAsset.caliber_name ?? "");
      setActionType(editingAsset.action_type ?? "");
      setBarrelLength(editingAsset.barrel_length_in?.toString() ?? "");
      setOverallLength(editingAsset.overall_length_in?.toString() ?? "");
      setWeightOz(editingAsset.weight_oz?.toString() ?? "");
      setFinish(editingAsset.finish ?? "");
      setSiteId(editingAsset.site_id);
      setLocationId(editingAsset.location_id ?? "");
      setCondition(editingAsset.condition);
      setRoundCount(editingAsset.round_count.toString());
      setBlueprintId(editingAsset.blueprint_id ?? "");
      setNfaRegulated(editingAsset.nfa_regulated);
      setNfaTaxStamp(editingAsset.nfa_tax_stamp ?? "");
      setAcquisitionDate(editingAsset.acquisition_date ?? "");
      setAcquisitionCost(editingAsset.acquisition_cost?.toString() ?? "");
      setNotes(editingAsset.notes ?? "");
      setReasonNotes("");
      const cfObj: Record<string, string> = {};
      if (editingAsset.custom_fields_json && typeof editingAsset.custom_fields_json === "object" && !Array.isArray(editingAsset.custom_fields_json)) {
        for (const [k, v] of Object.entries(editingAsset.custom_fields_json)) {
          cfObj[k] = v === null || v === undefined ? "" : String(v);
        }
      }
      setCustomFields(cfObj);
    } else {
      setAssetTag("");
      setBarcodeValue("");
      setSerialNumber("");
      setCategory("rifle");
      setSubcategory("");
      setManufacturerId(null);
      setManufacturerName("");
      setModel("");
      setCaliberId(null);
      setCaliberName("");
      setActionType("");
      setBarrelLength("");
      setOverallLength("");
      setWeightOz("");
      setFinish("");
      setSiteId(initialSite);
      setLocationId("");
      setCondition("serviceable");
      setRoundCount("0");
      setBlueprintId("");
      setNfaRegulated(false);
      setNfaTaxStamp("");
      setAcquisitionDate("");
      setAcquisitionCost("");
      setNotes("");
      setReasonNotes("");
      setCustomFields({});
      setAppliedPattern(null);
      setPatternCategory("");
      setPatternSearch("");

    }
  }, [open, editingAsset, initialSite]);

  const filteredPatterns = useMemo(() => {
    const q = patternSearch.trim().toLowerCase();
    return assetPatterns
      .filter((p) => (!patternCategory ? true : p.category === patternCategory))
      .filter((p) => {
        if (!q) return true;
        const hay = `${p.name} ${p.code} ${p.manufacturer_name} ${p.model} ${p.caliber_name ?? ""} ${p.tags?.join(" ") ?? ""}`.toLowerCase();
        return hay.includes(q);
      })
      .slice(0, 60);
  }, [assetPatterns, patternCategory, patternSearch]);

  const handleApplyPattern = (pat: AssetPatternDto) => {
    setAppliedPattern(pat);
    setCategory(pat.category);
    setSubcategory(pat.subcategory ?? "");
    setManufacturerName(pat.manufacturer_name);
    const matchedMaker = manufacturers.find(
      (m) => m.name.toLowerCase() === pat.manufacturer_name.toLowerCase()
    );
    setManufacturerId(matchedMaker?.id ?? null);
    setModel(pat.model);
    setCaliberName(pat.caliber_name ?? "");
    const matchedCal = pat.caliber_name
      ? calibers.find((c) => c.name.toLowerCase() === pat.caliber_name!.toLowerCase())
      : undefined;
    setCaliberId(matchedCal?.id ?? null);
    setActionType(pat.action_type ?? "");
    setBarrelLength(pat.barrel_length_in !== null ? String(pat.barrel_length_in) : "");
    setOverallLength(pat.overall_length_in !== null ? String(pat.overall_length_in) : "");
    setWeightOz(pat.weight_oz !== null ? String(pat.weight_oz) : "");
    setFinish(pat.finish ?? "");
    setNfaRegulated(pat.nfa_regulated);
    setBlueprintId(pat.blueprint_id ?? "");
    if (!pat.nfa_regulated) setNfaTaxStamp("");
    if (!notes.trim() || notes === appliedPattern?.notes) setNotes(pat.notes ?? "");
    setPatternPickerOpen(false);
    serialRef.current?.focus();
  };

  // Load locations for selected site
  useEffect(() => {
    if (!open || !siteId) {
      setLocations([]);
      return;
    }
    let active = true;
    api
      .listSiteLocations(siteId)
      .then((list) => {
        if (active) setLocations(list);
      })
      .catch(() => {
        if (active) setLocations([]);
      });
    return () => {
      active = false;
    };
  }, [open, siteId]);

  const selectedSite = useMemo(
    () => sites.find((s) => s.id === siteId) ?? null,
    [sites, siteId]
  );

  const siteCustomFieldSchema: SiteCustomFieldDef[] = useMemo(() => {
    if (!selectedSite || !Array.isArray(selectedSite.custom_fields_schema_json)) return [];
    return selectedSite.custom_fields_schema_json as SiteCustomFieldDef[];
  }, [selectedSite]);

  const siteCustomAssetTypes: string[] = useMemo(() => {
    if (!selectedSite || !Array.isArray(selectedSite.custom_asset_types_json)) return [];
    return (selectedSite.custom_asset_types_json as unknown[]).filter(
      (x): x is string => typeof x === "string"
    );
  }, [selectedSite]);

  const caliberOptions = useMemo(
    () =>
      calibers.map((c) => ({
        value: c.id,
        label: c.name,
        sublabel: `${c.category}${c.metric_designation ? ` • ${c.metric_designation}` : ""}`,
        searchExtra: c.aliases_json?.join(" ") ?? "",
      })),
    [calibers]
  );

  const manufacturerOptions = useMemo(
    () =>
      manufacturers.map((m) => ({
        value: m.id,
        label: m.name,
        sublabel: `${m.category}${m.country ? ` • ${m.country}` : ""}`,
      })),
    [manufacturers]
  );

  const handleAddCustomCaliber = async (typed: string) => {
    const name = typed || window.prompt("Enter new caliber or gauge name (e.g. .300 PRC):");
    if (!name || !name.trim()) return;
    try {
      const created = await api.addCustomCaliber(name.trim(), "rifle", []);
      await refreshReferenceData();
      setCaliberId(created.id);
      setCaliberName(created.name);
      addToast("success", "Caliber Added", `"${created.name}" added to reference catalog.`);
    } catch (err) {
      addToast("error", "Could not add caliber", extractErrorMessage(err));
    }
  };

  const handleAddCustomManufacturer = async (typed: string) => {
    const name = typed || window.prompt("Enter new manufacturer name:");
    if (!name || !name.trim()) return;
    try {
      const created = await api.addCustomManufacturer(name.trim(), "firearms", "USA");
      await refreshReferenceData();
      setManufacturerId(created.id);
      setManufacturerName(created.name);
      addToast("success", "Manufacturer Added", `"${created.name}" added to reference catalog.`);
    } catch (err) {
      addToast("error", "Could not add manufacturer", extractErrorMessage(err));
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy) return;
    if (!siteId || !category || !serialNumber.trim() || !model.trim() || (!manufacturerName.trim() && !manufacturerId)) {
      addToast(
        "warning",
        "Missing Required Fields",
        "Check the serial number, manufacturer, model, category and site."
      );
      return;
    }

    setBusy(true);
    try {
      const cfPayload: Record<string, JsonValue> = {};
      if (siteCustomFieldSchema.some(field => field.required && !customFields[field.key]?.trim())) {
        addToast("warning", "Missing site information", "Complete the required fields for this site.");
        return;
      }
      for (const [k, v] of Object.entries(customFields)) {
        if (v !== "") cfPayload[k] = v;
      }

      let saved: AssetDto;
      if (isEdit && editingAsset) {
        saved = await api.updateAsset({
          client_op_id: newClientOpId(),
          id: editingAsset.id,
          row_version: editingAsset.row_version,
          asset_tag: assetTag.trim() || null,
          barcode_value: barcodeValue.trim() || null,
          subcategory: subcategory.trim() || null,
          manufacturer_id: manufacturerId,
          manufacturer_name: manufacturerName.trim() || null,
          model: model.trim(),
          caliber_id: caliberId,
          caliber_name: caliberName.trim() || null,
          action_type: actionType.trim() || null,
          barrel_length_in: barrelLength ? Number(barrelLength) : null,
          overall_length_in: overallLength ? Number(overallLength) : null,
          weight_oz: weightOz ? Number(weightOz) : null,
          finish: finish.trim() || null,
          location_id: locationId || null,
          condition,
          round_count: roundCount ? Number(roundCount) : null,
          nfa_regulated: nfaRegulated,
          nfa_tax_stamp: nfaRegulated ? nfaTaxStamp.trim() || null : null,
          custom_fields_json: Object.keys(cfPayload).length > 0 ? cfPayload : null,
          notes: notes.trim() || null,
          reason_notes: reasonNotes.trim() || "Updated asset details",
        });
        addToast("success", "Asset Updated", `${saved.asset_tag} changes saved to audit ledger.`);
      } else {
        saved = await api.createAsset({
          client_op_id: newClientOpId(),
          asset_tag: assetTag.trim() || null,
          barcode_value: barcodeValue.trim() || null,
          serial_number: serialNumber.trim(),
          category,
          subcategory: subcategory.trim() || null,
          manufacturer_id: manufacturerId,
          manufacturer_name: manufacturerName.trim(),
          model: model.trim(),
          caliber_id: caliberId,
          caliber_name: caliberName.trim() || null,
          action_type: actionType.trim() || null,
          barrel_length_in: barrelLength ? Number(barrelLength) : null,
          overall_length_in: overallLength ? Number(overallLength) : null,
          weight_oz: weightOz ? Number(weightOz) : null,
          finish: finish.trim() || null,
          site_id: siteId,
          location_id: locationId || null,
          condition,
          round_count: roundCount ? Number(roundCount) : 0,
          blueprint_id: blueprintId || null,
          nfa_regulated: nfaRegulated,
          nfa_tax_stamp: nfaRegulated ? nfaTaxStamp.trim() || null : null,
          acquisition_date: acquisitionDate || null,
          acquisition_cost: acquisitionCost ? Number(acquisitionCost) : null,
          custom_fields_json: Object.keys(cfPayload).length > 0 ? cfPayload : null,
          notes: notes.trim() || null,
        });
        addToast(
          "success",
          "Asset registered",
          `${saved.asset_tag} (${saved.serial_number}) added to vault.`
        );
        draft.clearDraft();
      }

      bumpDataRevision();
      onSaved?.(saved);
      onClose();
    } catch (err) {
      addToast("error", "Could not save asset", extractErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const renderCustomFields = (required: boolean) =>
    siteCustomFieldSchema.filter(fd => Boolean(fd.required) === required).map(fd => (
      <label className="block" key={fd.key}>
        <span className="field-label">{fd.label}</span>
        <input
          required={required}
          type={fd.type === "number" ? "number" : fd.type === "date" ? "date" : "text"}
          className="input-field"
          value={customFields[fd.key] ?? ""}
          onChange={e => setCustomFields(prev => ({ ...prev, [fd.key]: e.target.value }))}
        />
      </label>
    ));

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={isEdit ? `Edit ${editingAsset?.asset_tag}` : "Register asset"}
      subtitle={
        isEdit
          ? "Changes are recorded with a reason in the permanent audit ledger."
          : "Enter essential identity first. Optional details stay tucked away until needed."
      }
      size="lg"
      footer={
        <div className="flex w-full flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2 text-xs text-ink-muted">
            {!isEdit && draft.hasDraft ? (
              <>
                <span className="font-mono">
                  Draft saved{draft.savedAt ? ` · ${draft.savedAt}` : " locally"}
                </span>
                {!serialNumber && !model && (
                  <button
                    type="button"
                    onClick={() => {
                      const saved = draft.readDraft();
                      if (!saved) return;
                      setSerialNumber(saved.serialNumber);
                      setCategory(saved.category);
                      setManufacturerId(saved.manufacturerId);
                      setManufacturerName(saved.manufacturerName);
                      setModel(saved.model);
                      if (saved.siteId) setSiteId(saved.siteId);
                      setCondition(saved.condition);
                      setNfaRegulated(saved.nfaRegulated);
                      setNfaTaxStamp(saved.nfaTaxStamp);
                      setNotes(saved.notes);
                    }}
                    className="inline-flex items-center gap-1 font-semibold text-accent-text hover:underline"
                  >
                    <RotateCcw className="h-3 w-3" />
                    Restore draft
                  </button>
                )}
              </>
            ) : (
              <span className="font-mono">Auto-saved locally</span>
            )}
          </div>
          <div className="flex items-center gap-2.5">
            <button type="button" className="btn-secondary" onClick={onClose}>
              Cancel
            </button>
            <button type="submit" form={formId} disabled={busy} className="btn-primary">
              {busy && <Loader2 className="h-4 w-4 animate-spin" />}
              {busy ? "Saving…" : isEdit ? "Save changes" : "Register asset"}
            </button>
          </div>
        </div>
      }
    >
      <form id={formId} onSubmit={handleSubmit} className="space-y-4"
        onInvalid={e => {
          const section = (e.target as HTMLElement).closest("details");
          if (section) section.open = true;
        }}>
        {!isEdit && assetPatterns.length > 0 && (
          <div>
            <button
              type="button"
              aria-expanded={patternPickerOpen}
              onClick={() => setPatternPickerOpen((v) => !v)}
              className="squircle-inner flex w-full items-center justify-between gap-2 border border-accent-soft-border bg-accent-soft px-3.5 py-2.5 text-sm font-semibold text-accent-text transition hover:brightness-105 active:scale-[0.99]"
            >
              <span className="inline-flex items-center gap-2">
                <Layers className="h-4 w-4" />
                {appliedPattern ? `Pattern applied · ${appliedPattern.name}` : "Quick fill from armory pattern"}
              </span>
              <span className="inline-flex items-center gap-1 text-xs">
                {patternPickerOpen ? "Hide" : "Choose pattern"}
                <ChevronDown
                  className={`h-4 w-4 transition-transform duration-150 ${
                    patternPickerOpen ? "rotate-180" : ""
                  }`}
                />
              </span>
            </button>
            {patternPickerOpen && (
              <div className="animate-popover-in squircle-mid mt-2.5 space-y-2 border border-line-subtle bg-surface-sunken p-3">
                <div className="flex gap-2">
                  <input
                    autoFocus
                    className="input-field"
                    aria-label="Search templates"
                    placeholder="Search by make or model"
                    data-scanner-input="true"
                    onKeyDown={(e) => {
                      if (e.key === "Enter") e.preventDefault();
                    }}
                    value={patternSearch}
                    onChange={(e) => setPatternSearch(e.target.value)}
                  />
                  <select
                    className="input-field w-40"
                    aria-label="Template category"
                    value={patternCategory}
                    onChange={(e) => setPatternCategory(e.target.value)}
                  >
                    {PATTERN_CATEGORY_PILLS.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.label}
                      </option>
                    ))}
                  </select>
                </div>
                <div className="max-h-40 overflow-y-auto">
                  {!filteredPatterns.length && (
                    <p className="p-2 text-xs text-ink-muted">No matching patterns.</p>
                  )}
                  {filteredPatterns.map((p) => (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() => handleApplyPattern(p)}
                      className="squircle-inner flex w-full justify-between gap-2 px-2.5 py-2 text-left text-sm text-ink-primary transition-colors hover:bg-surface-hover"
                    >
                      <span>
                        {p.name}
                        {p.nfa_regulated && " · NFA"}
                      </span>
                      <span className="text-xs text-ink-secondary">
                        {p.caliber_name || p.category}
                      </span>
                    </button>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}
        <div className="grid grid-cols-2 gap-x-5 gap-y-4">
          <label>
            <span className="field-label">Serial number</span>
            <input ref={serialRef} autoFocus={!isEdit} required disabled={isEdit}
              data-scanner-input="true" className="input-field font-mono"
              onKeyDown={e => { if (e.key === "Enter") e.preventDefault(); }}
              value={serialNumber} onChange={e => setSerialNumber(e.target.value)} />
          </label>
          <label>
            <span className="field-label">Category</span>
            <select required disabled={isEdit} className="input-field" value={category}
              onChange={e => setCategory(e.target.value)}>
              {ASSET_CATEGORIES.map(c => <option key={c.value} value={c.value}>{c.label}</option>)}
              {siteCustomAssetTypes.map(c => <option key={c} value={c}>{c}</option>)}
              {category && !ASSET_CATEGORIES.some(c => c.value === category) && !siteCustomAssetTypes.includes(category) &&
                <option value={category}>{category}</option>}
            </select>
          </label>
          <div>
            <label htmlFor={formId + "-make"} className="field-label">Manufacturer</label>
            <SearchableSelect id={formId + "-make"} options={manufacturerOptions} value={manufacturerId}
              placeholder={manufacturerName || "Select or add"} onChange={(id, opt) => {
                setManufacturerId(id);
                setManufacturerName(opt?.label ?? "");
              }} onAddCustom={handleAddCustomManufacturer} addCustomLabel="Add manufacturer" />
          </div>
          <label>
            <span className="field-label">Model</span>
            <input required className="input-field" value={model} onChange={e => setModel(e.target.value)} />
          </label>
          <label>
            <span className="field-label">Storage site</span>
            <select required disabled={isEdit} className="input-field" value={siteId} onChange={e => {
              setSiteId(e.target.value);
              setLocationId("");
              setLocations([]);
              setCustomFields({});
              if (siteCustomAssetTypes.includes(category)) setCategory("");
            }}>
              <option value="" disabled>Select site</option>
              {sites.map(s => <option key={s.id} value={s.id}>{s.name} ({s.code})</option>)}
            </select>
          </label>
          <label>
            <span className="field-label">Condition</span>
            <select className="input-field" value={condition} onChange={e => setCondition(e.target.value)}>
              {ASSET_CONDITIONS.map(c => <option key={c.value} value={c.value}>{c.label}</option>)}
            </select>
          </label>
          {renderCustomFields(true)}
          <label className="flex items-center gap-2 text-sm">
            <input type="checkbox" checked={nfaRegulated} onChange={e => setNfaRegulated(e.target.checked)} />
            NFA regulated
          </label>
          {nfaRegulated && (
            <label>
              <span className="field-label">Form 5 or tax stamp control number</span>
              <input className="input-field" value={nfaTaxStamp} onChange={e => setNfaTaxStamp(e.target.value)} />
            </label>
          )}
        </div>
        <div className="divide-y divide-line-subtle border-y border-line-subtle">
          <details className="disclosure">
            <summary>Tag, barcode and location
              {!isEdit && !assetTag && !barcodeValue && <small>Automatic tag and barcode</small>}
            </summary>
            <div className="grid grid-cols-2 gap-4 pb-4">
            <label>
              <span className="field-label">Asset tag</span>
              <input data-scanner-input="true" className="input-field" value={assetTag} onChange={e => setAssetTag(e.target.value)} />
            </label>
            <label>
              <span className="field-label">Barcode or QR value</span>
              <input data-scanner-input="true" className="input-field" value={barcodeValue} onChange={e => setBarcodeValue(e.target.value)} />
            </label>
              <label>
                <span className="field-label">Location</span>
                <select className="input-field" value={locationId} onChange={e => setLocationId(e.target.value)}>
                  <option value="">General storage</option>
                  {locations.map(l => <option key={l.id} value={l.id}>{l.name} ({l.code})</option>)}
                </select>
              </label>
              {renderCustomFields(false)}
            </div>
          </details>
          <details className="disclosure">
            <summary>Specifications and parts <small>{[caliberName, blueprintId && "Blueprint selected"].filter(Boolean).join(" · ")}</small></summary>
            <div className="grid grid-cols-2 gap-4 pb-4">
              <div>
                <label className="field-label" htmlFor={formId + "-caliber"}>Caliber or gauge</label>
                <SearchableSelect id={formId + "-caliber"} options={caliberOptions} value={caliberId}
                  placeholder={caliberName || "Select or add"} onChange={(id, opt) => {
                    setCaliberId(id);
                    setCaliberName(opt?.label ?? "");
                  }} onAddCustom={handleAddCustomCaliber} addCustomLabel="Add caliber" />
              </div>
            <label>
              <span className="field-label">Round count</span>
              <input type="number" min={0} className="input-field" value={roundCount} onChange={e => setRoundCount(e.target.value)} />
            </label>
            <label>
              <span className="field-label">Subcategory or platform</span>
              <input className="input-field" value={subcategory} onChange={e => setSubcategory(e.target.value)} />
            </label>
            <label>
              <span className="field-label">Action type</span>
              <input className="input-field" value={actionType} onChange={e => setActionType(e.target.value)} />
            </label>
            <label>
              <span className="field-label">Barrel length (in)</span>
              <input type="number" min={0} step="any" className="input-field" value={barrelLength} onChange={e => setBarrelLength(e.target.value)} />
            </label>
            <label>
              <span className="field-label">Overall length (in)</span>
              <input type="number" min={0} step="any" className="input-field" value={overallLength} onChange={e => setOverallLength(e.target.value)} />
            </label>
            <label>
              <span className="field-label">Finish</span>
              <input className="input-field" value={finish} onChange={e => setFinish(e.target.value)} />
            </label>
            <label>
              <span className="field-label">Weight (oz)</span>
              <input type="number" min={0} step="any" className="input-field" value={weightOz} onChange={e => setWeightOz(e.target.value)} />
            </label>
              {!isEdit && (
                <label className="col-span-2">
                  <span className="field-label">Parts blueprint</span>
                  <select className="input-field" value={blueprintId} onChange={e => setBlueprintId(e.target.value)}>
                    <option value="">None</option>
                    {blueprints.map(bp => <option key={bp.id} value={bp.id}>{bp.name} ({bp.node_count} parts)</option>)}
                  </select>
                </label>
              )}
            </div>
          </details>
          <details className="disclosure">
            <summary>{isEdit ? "Notes" : "Acquisition and notes"}{notes && <small>Notes added</small>}</summary>
            {!isEdit && (
              <div className="mb-4 grid grid-cols-2 gap-4">
            <label>
              <span className="field-label">Acquisition date</span>
              <input type="date" className="input-field" value={acquisitionDate} onChange={e => setAcquisitionDate(e.target.value)} />
            </label>
            <label>
              <span className="field-label">Acquisition cost ($)</span>
              <input type="number" min={0} step="0.01" className="input-field" value={acquisitionCost} onChange={e => setAcquisitionCost(e.target.value)} />
            </label>
              </div>
            )}
            <label className="block pb-4">
              <span className="field-label">Notes and markings</span>
              <textarea className="input-field" value={notes} onChange={e => setNotes(e.target.value)} />
            </label>
          </details>
        </div>
        {isEdit && (
          <label className="block">
            <span className="field-label">Reason for change (audit log)</span>
            <textarea className="input-field" value={reasonNotes} onChange={e => setReasonNotes(e.target.value)} />
          </label>
        )}
      </form>
    </Modal>
  );
};
