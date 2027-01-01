import React, { useEffect, useMemo, useState } from "react";
import {
  Calendar,
  CheckCircle2,
  History,
  KeyRound,
  Layers,
  Loader2,
  Plus,
  RefreshCw,
  ShieldAlert,
  Sparkles,
  Wrench,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage, newClientOpId } from "../../lib/api";
import { formatDate, formatNumber } from "../../lib/format";
import type { AssetComponentDto, AssetDto, JsonValue } from "../../types/models";
import { Modal } from "../common/Modal";
import { ConditionBadge, CriticalityBadge } from "../common/StatusBadge";

interface AssetBomPanelProps {
  asset: AssetDto;
  onAssetUpdated?: () => void;
}

export const AssetBomPanel: React.FC<AssetBomPanelProps> = ({
  asset,
  onAssetUpdated,
}) => {
  const { blueprints, addToast, bumpDataRevision } = useApp();

  const [components, setComponents] = useState<AssetComponentDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [includeHistorical, setIncludeHistorical] = useState(false);
  const [timeTravelDate, setTimeTravelDate] = useState<string>("");
  const [selectedBlueprintId, setSelectedBlueprintId] = useState<string>(
    asset.blueprint_id ?? blueprints[0]?.id ?? ""
  );
  const [assigningBp, setAssigningBp] = useState(false);

  // Part Action Modal state
  const [actionModalOpen, setActionModalOpen] = useState(false);
  const [activeComponent, setActiveComponent] = useState<AssetComponentDto | null>(null);
  const [actionType, setActionType] = useState<string>("inspect");
  const [newPartCode, setNewPartCode] = useState("");
  const [newSubsystem, setNewSubsystem] = useState("Optics & Accessories");
  const [newDisplayName, setNewDisplayName] = useState("");
  const [newManufacturer, setNewManufacturer] = useState("");
  const [newPartNumber, setNewPartNumber] = useState("");
  const [newComponentSerial, setNewComponentSerial] = useState("");
  const [isAftermarket, setIsAftermarket] = useState(false);
  const [newCondition, setNewCondition] = useState("serviceable");
  const [oldDisposition, setOldDisposition] = useState("discarded");
  const [gaugeHeadspace, setGaugeHeadspace] = useState("");
  const [gaugeTriggerLbs, setGaugeTriggerLbs] = useState("");
  const [gaugeTorque, setGaugeTorque] = useState("");
  const [functionCheckPassed, setFunctionCheckPassed] = useState(true);
  const [testFireRounds, setTestFireRounds] = useState<string>("");
  const [laborMinutes, setLaborMinutes] = useState<string>("20");
  const [partsCost, setPartsCost] = useState<string>("");
  const [notes, setNotes] = useState("");
  const [signerPin, setSignerPin] = useState("");
  const [submittingAction, setSubmittingAction] = useState(false);

  const loadBom = async () => {
    setLoading(true);
    try {
      const list = timeTravelDate
        ? await api.getAssetBomAtDate(asset.id, `${timeTravelDate}T23:59:59Z`)
        : await api.getAssetBom(asset.id, includeHistorical);
      setComponents(list);
    } catch (err) {
      addToast("error", "Could not load BOM components", extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadBom();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [asset.id, includeHistorical, timeTravelDate]);

  const groupedBySubsystem = useMemo(() => {
    const map = new Map<string, AssetComponentDto[]>();
    for (const c of components) {
      const key = c.subsystem || "General Components";
      const arr = map.get(key) ?? [];
      arr.push(c);
      map.set(key, arr);
    }
    return Array.from(map.entries());
  }, [components]);

  const openComponentAction = (comp: AssetComponentDto | null, initialAction: string) => {
    setActiveComponent(comp);
    setActionType(initialAction);
    setNewPartCode(comp ? comp.part_code : "");
    setNewSubsystem(comp ? comp.subsystem : "Optics & Accessories");
    setNewDisplayName(comp ? comp.display_name : "");
    setNewManufacturer(comp?.manufacturer_name ?? "");
    setNewPartNumber(comp?.part_number ?? "");
    setNewComponentSerial(comp?.component_serial ?? "");
    setIsAftermarket(comp?.is_aftermarket ?? false);
    setNewCondition("serviceable");
    setOldDisposition("discarded");
    setGaugeHeadspace("");
    setGaugeTriggerLbs("");
    setGaugeTorque("");
    setFunctionCheckPassed(true);
    setTestFireRounds("");
    setLaborMinutes("20");
    setPartsCost("");
    setNotes("");
    setSignerPin("");
    setActionModalOpen(true);
  };

  const handleAssignBlueprint = async () => {
    if (!selectedBlueprintId) return;
    setAssigningBp(true);
    try {
      await api.assignBlueprintToAsset(newClientOpId(), asset.id, selectedBlueprintId);
      addToast("success", "BOM Blueprint Assigned", "Subsystem components have been instantiated.");
      bumpDataRevision();
      onAssetUpdated?.();
      await loadBom();
    } catch (err) {
      addToast("error", "Blueprint Assignment Failed", extractErrorMessage(err));
    } finally {
      setAssigningBp(false);
    }
  };

  const handleSubmitAction = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!notes.trim()) {
      addToast("warning", "Armorer Notes Required", "Please document the inspection or work performed.");
      return;
    }
    setSubmittingAction(true);
    try {
      const gauges: Record<string, JsonValue> = {};
      if (gaugeHeadspace.trim()) gauges.headspace = gaugeHeadspace.trim();
      if (gaugeTriggerLbs.trim()) gauges.trigger_pull_lbs = Number(gaugeTriggerLbs) || gaugeTriggerLbs.trim();
      if (gaugeTorque.trim()) gauges.torque_spec = gaugeTorque.trim();

      await api.performComponentAction({
        client_op_id: newClientOpId(),
        asset_id: asset.id,
        component_id: actionType === "add" ? null : activeComponent?.id ?? null,
        action: actionType,
        new_part_code: actionType === "add" ? newPartCode.trim() || "CUSTOM-PART" : null,
        new_subsystem: actionType === "add" ? newSubsystem.trim() : null,
        new_display_name: actionType === "add" ? newDisplayName.trim() : null,
        new_manufacturer:
          ["replace", "upgrade", "add"].includes(actionType)
            ? newManufacturer.trim() || null
            : null,
        new_part_number:
          ["replace", "upgrade", "add"].includes(actionType)
            ? newPartNumber.trim() || null
            : null,
        new_component_serial:
          ["replace", "upgrade", "add"].includes(actionType)
            ? newComponentSerial.trim() || null
            : null,
        is_aftermarket: ["replace", "upgrade", "add"].includes(actionType)
          ? isAftermarket
          : null,
        new_condition: newCondition,
        old_part_disposition: ["replace", "upgrade", "remove"].includes(actionType)
          ? oldDisposition
          : null,
        gauge_readings_json: Object.keys(gauges).length > 0 ? gauges : null,
        function_check_passed: functionCheckPassed,
        test_fire_rounds: testFireRounds ? Number(testFireRounds) : null,
        labor_minutes: laborMinutes ? Number(laborMinutes) : null,
        parts_cost: partsCost ? Number(partsCost) : null,
        notes: notes.trim(),
        signer_pin: signerPin.trim() || null,
      });

      addToast("success", "Armorer Work Logged", "BOM component and immutable audit trail updated.");
      setActionModalOpen(false);
      bumpDataRevision();
      onAssetUpdated?.();
      await loadBom();
    } catch (err) {
      addToast("error", "Could not record armorer action", extractErrorMessage(err));
    } finally {
      setSubmittingAction(false);
    }
  };

  return (
    <div className="space-y-4">
      {/* Toolbar: Time-Travel + Add Component + Historical toggle */}
      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-800/40">
        <div className="flex flex-wrap items-center gap-3">
          <div className="flex items-center gap-2">
            <Calendar className="h-4 w-4 text-mo-navy dark:text-teal-300" />
            <label className="text-xs font-semibold text-slate-700 dark:text-slate-300">
              BOM Time-Travel Date:
            </label>
            <input
              type="date"
              className="input-field w-40 py-1 text-xs"
              value={timeTravelDate}
              onChange={(e) => setTimeTravelDate(e.target.value)}
            />
            {timeTravelDate && (
              <button
                type="button"
                onClick={() => setTimeTravelDate("")}
                className="text-xs font-semibold text-mo-navy underline dark:text-teal-300"
              >
                Return to Live
              </button>
            )}
          </div>

          {!timeTravelDate && (
            <label className="flex cursor-pointer items-center gap-1.5 text-xs font-semibold text-slate-600 dark:text-slate-300">
              <input
                type="checkbox"
                checked={includeHistorical}
                onChange={(e) => setIncludeHistorical(e.target.checked)}
                className="rounded border-slate-300"
              />
              Show Replaced / Removed Parts
            </label>
          )}
        </div>

        <div className="flex items-center gap-2">
          <button type="button" onClick={loadBom} className="btn-secondary btn-sm">
            <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
          </button>
          {!timeTravelDate && (
            <button
              type="button"
              onClick={() => openComponentAction(null, "add")}
              className="btn-primary btn-sm"
            >
              <Plus className="h-3.5 w-3.5" />
              Add Component / Optic
            </button>
          )}
        </div>
      </div>

      {timeTravelDate && (
        <div className="flex items-center gap-2 rounded-lg border border-slate-300 bg-slate-50 px-3.5 py-2 text-xs font-semibold text-slate-900 dark:border-slate-800 dark:bg-slate-950/50 dark:text-slate-200">
          <History className="h-4 w-4" />
          Viewing historical Bill of Materials configuration as of{" "}
          <strong>{formatDate(timeTravelDate)}</strong>. Switch back to Live to perform repairs.
        </div>
      )}

      {loading ? (
        <div className="flex items-center justify-center py-12 text-slate-500">
          <Loader2 className="h-6 w-6 animate-spin" />
        </div>
      ) : components.length === 0 ? (
        <div className="rounded-xl border border-dashed border-slate-300 bg-white p-6 text-center dark:border-slate-700 dark:bg-slate-900">
          <Layers className="mx-auto h-8 w-8 text-slate-400" />
          <h4 className="mt-2 text-sm font-semibold text-slate-900 dark:text-white">
            No BOM Components Attached Yet
          </h4>
          <p className="mx-auto mt-1 max-w-md text-xs text-slate-500">
            Assign an industry-standard armorer blueprint (AR-15, Glock, SIG P320, Remington 870, etc.) to automatically populate every subsystem and wear interval.
          </p>
          <div className="mx-auto mt-4 flex max-w-md flex-wrap items-center justify-center gap-2">
            <select
              className="input-field max-w-xs"
              value={selectedBlueprintId}
              onChange={(e) => setSelectedBlueprintId(e.target.value)}
            >
              <option value="">Choose BOM Blueprint...</option>
              {blueprints.map((bp) => (
                <option key={bp.id} value={bp.id}>
                  {bp.name} ({bp.node_count} parts)
                </option>
              ))}
            </select>
            <button
              type="button"
              disabled={!selectedBlueprintId || assigningBp}
              onClick={handleAssignBlueprint}
              className="btn-primary"
            >
              {assigningBp ? <Loader2 className="h-4 w-4 animate-spin" /> : <Sparkles className="h-4 w-4" />}
              Assign Blueprint
            </button>
          </div>
        </div>
      ) : (
        <div className="space-y-4">
          {groupedBySubsystem.map(([subsystem, items]) => (
            <div key={subsystem} className="card overflow-hidden">
              <div className="flex items-center justify-between border-b border-slate-200 bg-slate-50 px-4 py-2.5 dark:border-slate-800 dark:bg-slate-800/60">
                <h4 className="text-xs font-semibold text-mo-navy dark:text-teal-300">
                  {subsystem}
                </h4>
                <span className="text-xs font-semibold text-slate-500">
                  {items.length} part{items.length === 1 ? "" : "s"}
                </span>
              </div>

              <div className="divide-y divide-slate-100 dark:divide-slate-800">
                {items.map((comp) => {
                  const pct =
                    comp.service_interval_rounds && comp.service_interval_rounds > 0
                      ? Math.min(100, Math.round((comp.round_count / comp.service_interval_rounds) * 100))
                      : null;
                  const barColor =
                    pct === null
                      ? "bg-slate-300"
                      : pct >= 90
                      ? "bg-red-600"
                      : pct >= 70
                      ? "bg-amber-500"
                      : "bg-emerald-500";
                  const isRemoved = comp.status === "replaced" || comp.status === "removed";

                  return (
                    <div
                      key={comp.id}
                      className={`flex flex-wrap items-center justify-between gap-3 px-4 py-3 transition hover:bg-slate-50 dark:hover:bg-slate-800/40 ${
                        isRemoved ? "opacity-60" : ""
                      }`}
                    >
                      <div className="min-w-0 flex-1 space-y-1">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="font-mono text-xs font-semibold text-slate-500">
                            {comp.part_code}
                          </span>
                          <span className="text-sm font-semibold text-slate-900 dark:text-white">
                            {comp.display_name}
                          </span>
                          <CriticalityBadge criticality={comp.criticality} />
                          <ConditionBadge condition={comp.condition} />
                          <span
                            className={`rounded px-1.5 py-0.5 text-xs font-semibold ${
                              comp.is_aftermarket
                                ? "bg-slate-100 text-slate-800 dark:bg-slate-950 dark:text-slate-200"
                                : "bg-slate-100 text-slate-600 dark:bg-slate-800 dark:text-slate-300"
                            }`}
                          >
                            {comp.is_aftermarket ? "Aftermarket" : "OEM"}
                          </span>
                          {isRemoved && (
                            <span className="rounded bg-red-100 px-1.5 py-0.5 text-xs font-semibold text-red-800">
                              {comp.status} ({comp.disposition || "archived"})
                            </span>
                          )}
                        </div>

                        <div className="flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-slate-600 dark:text-slate-400">
                          {comp.manufacturer_name && (
                            <span>
                              Maker: <strong>{comp.manufacturer_name}</strong>
                            </span>
                          )}
                          {comp.part_number && (
                            <span>
                              P/N: <span className="font-mono">{comp.part_number}</span>
                            </span>
                          )}
                          {comp.component_serial && (
                            <span>
                              S/N: <span className="font-mono font-semibold">{comp.component_serial}</span>
                            </span>
                          )}
                          <span>Installed: {formatDate(comp.installed_at)}</span>
                        </div>

                        {comp.armorer_spec_notes && (
                          <div className="text-xs italic text-slate-500 dark:text-slate-400">
                            Spec: {comp.armorer_spec_notes}
                          </div>
                        )}

                        {pct !== null && (
                          <div className="flex items-center gap-2 pt-0.5">
                            <div className="h-2 w-40 overflow-hidden rounded-full bg-slate-200 dark:bg-slate-700">
                              <div className={`h-full ${barColor}`} style={{ width: `${pct}%` }} />
                            </div>
                            <span className="font-mono text-xs font-semibold text-slate-600 dark:text-slate-300">
                              {formatNumber(comp.round_count)} /{" "}
                              {formatNumber(comp.service_interval_rounds)} rds ({pct}%)
                            </span>
                            {pct >= 90 && (
                              <ShieldAlert className="h-3.5 w-3.5 text-red-600" />
                            )}
                          </div>
                        )}
                      </div>

                      {!timeTravelDate && !isRemoved && (
                        <div className="flex shrink-0 items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() => openComponentAction(comp, "inspect")}
                            className="btn-secondary btn-sm"
                          >
                            <Wrench className="h-3.5 w-3.5" />
                            Work / Swap Part
                          </button>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            </div>
          ))}
        </div>
      )}

      {/* Part Action Modal */}
      <Modal
        open={actionModalOpen}
        onClose={() => setActionModalOpen(false)}
        title={
          actionType === "add"
            ? "Add New Component / Optic / Accessory"
            : `Armorer Bench Action: ${activeComponent?.display_name ?? ""}`
        }
        subtitle={`Asset ${asset.asset_tag} — ${asset.manufacturer_name} ${asset.model} (S/N: ${asset.serial_number})`}
        size="lg"
      >
        <form onSubmit={handleSubmitAction} className="space-y-4">
          {actionType !== "add" && (
            <div>
              <label className="field-label">Select Action Performed *</label>
              <div className="grid grid-cols-3 gap-2 sm:grid-cols-6">
                {[
                  { id: "inspect", label: "Inspect" },
                  { id: "clean", label: "Clean / Lube" },
                  { id: "repair", label: "Repair / Rework" },
                  { id: "replace", label: "Replace / Swap" },
                  { id: "upgrade", label: "Upgrade Part" },
                  { id: "remove", label: "Remove Part" },
                ].map((act) => (
                  <button
                    key={act.id}
                    type="button"
                    onClick={() => setActionType(act.id)}
                    className={`rounded-lg border px-2.5 py-2 text-xs font-semibold transition ${
                      actionType === act.id
                        ? "border-mo-navy bg-mo-navy text-white dark:border-mo-gold dark:bg-mo-gold dark:text-slate-950"
                        : "border-slate-200 bg-white text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200"
                    }`}
                  >
                    {act.label}
                  </button>
                ))}
              </div>
            </div>
          )}

          {actionType === "add" && (
            <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
              <div>
                <label className="field-label">Subsystem *</label>
                <input
                  type="text"
                  required
                  className="input-field"
                  value={newSubsystem}
                  onChange={(e) => setNewSubsystem(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">Part Code *</label>
                <input
                  type="text"
                  required
                  className="input-field font-mono uppercase"
                  placeholder="OPT-RDS-01"
                  value={newPartCode}
                  onChange={(e) => setNewPartCode(e.target.value.toUpperCase())}
                />
              </div>
              <div>
                <label className="field-label">Component Name *</label>
                <input
                  type="text"
                  required
                  className="input-field"
                  placeholder="Aimpoint ACRO P-2 Red Dot"
                  value={newDisplayName}
                  onChange={(e) => setNewDisplayName(e.target.value)}
                />
              </div>
            </div>
          )}

          {["replace", "upgrade", "add"].includes(actionType) && (
            <div className="grid grid-cols-1 gap-3 rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-800/40 md:grid-cols-2">
              <div>
                <label className="field-label">New Part Manufacturer</label>
                <input
                  type="text"
                  className="input-field"
                  placeholder="e.g. Geissele, Glock OEM, Aimpoint"
                  value={newManufacturer}
                  onChange={(e) => setNewManufacturer(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">New Part Number (P/N)</label>
                <input
                  type="text"
                  className="input-field font-mono"
                  placeholder="e.g. SP05456"
                  value={newPartNumber}
                  onChange={(e) => setNewPartNumber(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">New Component Serial # (if serialized)</label>
                <input
                  type="text"
                  className="input-field font-mono"
                  value={newComponentSerial}
                  onChange={(e) => setNewComponentSerial(e.target.value)}
                />
              </div>
              <div className="flex items-end pb-1">
                <label className="flex cursor-pointer items-center gap-2 text-sm font-semibold">
                  <input
                    type="checkbox"
                    checked={isAftermarket}
                    onChange={(e) => setIsAftermarket(e.target.checked)}
                    className="h-4 w-4 rounded border-slate-300"
                  />
                  Aftermarket / Non-OEM Component
                </label>
              </div>
            </div>
          )}

          {["replace", "upgrade", "remove"].includes(actionType) && (
            <div>
              <label className="field-label">Old Part Disposition *</label>
              <select
                className="input-field"
                value={oldDisposition}
                onChange={(e) => setOldDisposition(e.target.value)}
              >
                <option value="discarded">Discarded / Destroyed (Worn Out)</option>
                <option value="returned_to_stock">Returned to Armory Parts Stock</option>
                <option value="salvaged">Salvaged for Training / Spares</option>
                <option value="warranty">Sent to Manufacturer for Warranty</option>
                <option value="evidence">Held for Evidence / Safety Review</option>
              </select>
            </div>
          )}

          {/* Condition & Gauge Readings */}
          <div className="grid grid-cols-1 gap-3 md:grid-cols-4">
            <div>
              <label className="field-label">Resulting Part Condition</label>
              <select
                className="input-field"
                value={newCondition}
                onChange={(e) => setNewCondition(e.target.value)}
              >
                <option value="new">New</option>
                <option value="serviceable">Serviceable</option>
                <option value="monitor">Monitor Wear</option>
                <option value="replace">Replace Soon</option>
                <option value="failed">Failed</option>
              </select>
            </div>
            <div>
              <label className="field-label">Headspace Gauge</label>
              <input
                type="text"
                className="input-field"
                placeholder="GO / NO-GO Pass"
                value={gaugeHeadspace}
                onChange={(e) => setGaugeHeadspace(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Trigger Pull (lbs)</label>
              <input
                type="text"
                className="input-field"
                placeholder="e.g. 5.5"
                value={gaugeTriggerLbs}
                onChange={(e) => setGaugeTriggerLbs(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Torque Spec</label>
              <input
                type="text"
                className="input-field"
                placeholder="e.g. 40 ft-lbs"
                value={gaugeTorque}
                onChange={(e) => setGaugeTorque(e.target.value)}
              />
            </div>
          </div>

          {/* Test fire, labor, cost, PIN */}
          <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
            <div>
              <label className="field-label">Test-Fire Rounds</label>
              <input
                type="number"
                min={0}
                className="input-field"
                placeholder="0"
                value={testFireRounds}
                onChange={(e) => setTestFireRounds(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Labor Minutes</label>
              <input
                type="number"
                min={0}
                className="input-field"
                value={laborMinutes}
                onChange={(e) => setLaborMinutes(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Parts Cost ($)</label>
              <input
                type="number"
                step="0.01"
                min={0}
                className="input-field"
                placeholder="0.00"
                value={partsCost}
                onChange={(e) => setPartsCost(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label flex items-center gap-1">
                <KeyRound className="h-3 w-3" /> Armorer PIN
              </label>
              <input
                type="password"
                inputMode="numeric"
                className="input-field font-mono"
                placeholder="Optional"
                value={signerPin}
                onChange={(e) => setSignerPin(e.target.value)}
              />
            </div>
          </div>

          <label className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-emerald-200 bg-emerald-50/70 p-3 text-sm font-semibold text-emerald-950 dark:border-emerald-900 dark:bg-emerald-950/30 dark:text-emerald-200">
            <input
              type="checkbox"
              checked={functionCheckPassed}
              onChange={(e) => setFunctionCheckPassed(e.target.checked)}
              className="h-4 w-4 rounded border-emerald-400 text-emerald-700"
            />
            Safety &amp; Dry-Fire Function Check Passed (Safety, Reset, Extraction, Lockback Verified)
          </label>

          <div>
            <label className="field-label">Detailed Armorer Notes *</label>
            <textarea
              required
              className="input-field min-h-[84px]"
              placeholder="Document findings, exact measurements, spring replacement reason, or upgrade notes..."
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
            />
          </div>

          <div className="flex justify-end gap-3 border-t border-slate-200 pt-4 dark:border-slate-800">
            <button
              type="button"
              className="btn-secondary"
              onClick={() => setActionModalOpen(false)}
            >
              Cancel
            </button>
            <button type="submit" disabled={submittingAction} className="btn-primary">
              {submittingAction ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <CheckCircle2 className="h-4 w-4" />
              )}
              {submittingAction ? "Saving Work Order..." : "Record Armorer Action"}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
};
