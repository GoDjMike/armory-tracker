import React, { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  ArrowDownUp,
  Loader2,
  Plus,
  RefreshCw,
  Target,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import { api, extractErrorMessage, newClientOpId } from "../../lib/api";
import { formatCurrency, formatDate, formatNumber } from "../../lib/format";
import type { AmmoLotDto, AssetDto } from "../../types/models";
import { Modal } from "../common/Modal";
import { SearchableSelect } from "../common/SearchableSelect";

export const AmmoVaultView: React.FC = () => {
  const { sites, calibers, dataRevision, bumpDataRevision, addToast } = useApp();

  const [siteFilter, setSiteFilter] = useState("");
  const [lots, setLots] = useState<AmmoLotDto[]>([]);
  const [assets, setAssets] = useState<AssetDto[]>([]);
  const [loading, setLoading] = useState(true);

  // Add Lot Modal
  const [createOpen, setCreateOpen] = useState(false);
  const [siteId, setSiteId] = useState(sites[0]?.id ?? "");
  const [caliberId, setCaliberId] = useState<string | null>(null);
  const [caliberName, setCaliberName] = useState("");
  const [manufacturerName, setManufacturerName] = useState("");
  const [productName, setProductName] = useState("");
  const [grainWeight, setGrainWeight] = useState("124");
  const [bulletType, setBulletType] = useState("JHP");
  const [lotNumber, setLotNumber] = useState("");
  const [qtyRounds, setQtyRounds] = useState("1000");
  const [roundsPerBox, setRoundsPerBox] = useState("50");
  const [lowThreshold, setLowThreshold] = useState("500");
  const [costPerRound, setCostPerRound] = useState("0.42");
  const [expirationDate, setExpirationDate] = useState("");
  const [notes, setNotes] = useState("");
  const [savingLot, setSavingLot] = useState(false);

  // Adjust / Receive / Issue / Range Consume Modal
  const [adjustLot, setAdjustLot] = useState<AmmoLotDto | null>(null);
  const [adjustAction, setAdjustAction] = useState<"receive" | "issue" | "range_consume" | "adjust">(
    "issue"
  );
  const [deltaRounds, setDeltaRounds] = useState("100");
  const [recipientName, setRecipientName] = useState("");
  const [linkedAssetId, setLinkedAssetId] = useState("");
  const [incrementAssetRounds, setIncrementAssetRounds] = useState(true);
  const [adjustNotes, setAdjustNotes] = useState("");
  const [adjusting, setAdjusting] = useState(false);

  const loadLots = async () => {
    setLoading(true);
    try {
      const [list, assetsResp] = await Promise.all([
        api.listAmmoLots(siteFilter || null),
        api.queryAssets({
          search: null,
          site_id: siteFilter || null,
          status: null,
          category: null,
          caliber_id: null,
          manufacturer_id: null,
          group_id: null,
          filter_ast: null,
          sort_by: "asset_tag",
          sort_dir: "asc",
          limit: 500,
          offset: 0,
        }),
      ]);
      setLots(list);
      setAssets(assetsResp.items);
    } catch (err) {
      addToast("error", "Could not load ammunition vault", extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadLots();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [siteFilter, dataRevision]);

  const caliberOptions = useMemo(
    () =>
      calibers.map((c) => ({
        value: c.id,
        label: c.name,
        sublabel: c.category,
        searchExtra: c.aliases_json?.join(" ") ?? "",
      })),
    [calibers]
  );

  const totalRounds = useMemo(() => lots.reduce((sum, l) => sum + l.qty_rounds, 0), [lots]);
  const lowCount = useMemo(() => lots.filter((l) => l.is_low_stock).length, [lots]);

  const handleCreateLot = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!siteId || !caliberName.trim() || !manufacturerName.trim() || !lotNumber.trim()) {
      addToast("warning", "Missing Required Fields", "Fill in site, caliber, manufacturer, and lot #.");
      return;
    }
    setSavingLot(true);
    try {
      await api.createAmmoLot({
        client_op_id: newClientOpId(),
        site_id: siteId,
        location_id: null,
        caliber_id: caliberId,
        caliber_name: caliberName.trim(),
        manufacturer_name: manufacturerName.trim(),
        product_name: productName.trim() || `${bulletType} Duty/Training`,
        grain_weight: grainWeight ? Number(grainWeight) : null,
        bullet_type: bulletType.trim(),
        lot_number: lotNumber.trim().toUpperCase(),
        qty_rounds: Number(qtyRounds) || 0,
        rounds_per_box: Number(roundsPerBox) || 50,
        low_stock_threshold: Number(lowThreshold) || 200,
        cost_per_round: costPerRound ? Number(costPerRound) : null,
        expiration_date: expirationDate || null,
        notes: notes.trim() || null,
      });
      addToast("success", "Ammunition Lot Recorded", `Lot ${lotNumber.toUpperCase()} added to vault.`);
      setCreateOpen(false);
      setLotNumber("");
      setProductName("");
      setNotes("");
      bumpDataRevision();
      await loadLots();
    } catch (err) {
      addToast("error", "Could not save ammo lot", extractErrorMessage(err));
    } finally {
      setSavingLot(false);
    }
  };

  const handleAdjustSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!adjustLot) return;
    const rawQty = Math.abs(Number(deltaRounds) || 0);
    if (rawQty === 0) return;

    const signedDelta =
      adjustAction === "receive"
        ? rawQty
        : adjustAction === "adjust"
        ? Number(deltaRounds)
        : -rawQty;

    setAdjusting(true);
    try {
      await api.adjustAmmoLot({
        client_op_id: newClientOpId(),
        ammo_lot_id: adjustLot.id,
        row_version: adjustLot.row_version,
        action: adjustAction,
        delta_rounds: signedDelta,
        recipient_name: recipientName.trim() || null,
        linked_asset_id: linkedAssetId || null,
        increment_asset_rounds:
          Boolean(linkedAssetId) && adjustAction === "range_consume" && incrementAssetRounds,
        notes: adjustNotes.trim() || null,
      });
      addToast("success", "Ammo Inventory Updated", `Lot ${adjustLot.lot_number} balance updated.`);
      setAdjustLot(null);
      bumpDataRevision();
      await loadLots();
    } catch (err) {
      addToast("error", "Adjustment Failed", extractErrorMessage(err));
    } finally {
      setAdjusting(false);
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
            Ammunition Inventory Vault
          </h1>
          <p className="text-sm text-slate-600 dark:text-slate-400">
            Track lots by caliber, grain weight, bullet type, lot #, low-stock alerts, and range consumption linked to firearm round counts.
          </p>
        </div>

        <div className="flex items-center gap-2.5">
          <select
            className="input-field w-48"
            value={siteFilter}
            onChange={(e) => setSiteFilter(e.target.value)}
          >
            <option value="">All Storage Sites</option>
            {sites.map((s) => (
              <option key={s.id} value={s.id}>
                {s.name} ({s.code})
              </option>
            ))}
          </select>
          <button type="button" onClick={loadLots} className="btn-secondary">
            <RefreshCw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} />
          </button>
          <button
            type="button"
            onClick={() => {
              setSiteId(siteFilter || sites[0]?.id || "");
              setCreateOpen(true);
            }}
            className="btn-primary"
          >
            <Plus className="h-4 w-4" />
            Receive New Ammo Lot
          </button>
        </div>
      </div>

      {/* Summary Strip */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
        <div className="card p-4">
          <div className="text-xs font-semibold text-slate-500">Total Rounds On Hand</div>
          <div className="mt-1 font-mono text-2xl font-semibold text-mo-navy dark:text-white">
            {formatNumber(totalRounds)} rds
          </div>
        </div>
        <div className="card p-4">
          <div className="text-xs font-semibold text-slate-500">Tracked Ammunition Lots</div>
          <div className="mt-1 text-2xl font-semibold text-mo-navy dark:text-white">
            {lots.length}
          </div>
        </div>
        <div
          className={`card p-4 ${
            lowCount > 0 ? "border-red-300 bg-red-50/70 dark:border-red-900 dark:bg-red-950/30" : ""
          }`}
        >
          <div className="text-xs font-semibold text-slate-500">Low-Stock Reserve Alerts</div>
          <div
            className={`mt-1 text-2xl font-semibold ${
              lowCount > 0 ? "text-red-700 dark:text-red-400" : "text-emerald-700 dark:text-emerald-400"
            }`}
          >
            {lowCount}
          </div>
        </div>
      </div>

      {/* Lots Table */}
      <div className="card overflow-hidden">
        <div className="overflow-x-auto">
          <table className="min-w-full divide-y divide-slate-200 text-xs dark:divide-slate-800">
            <thead className="bg-slate-50 dark:bg-slate-800/50">
              <tr>
                <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Caliber &amp; Load</th>
                <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Lot # &amp; Site</th>
                <th className="px-4 py-2.5 text-right font-semibold uppercase text-slate-500">Rounds / Boxes</th>
                <th className="px-4 py-2.5 text-right font-semibold uppercase text-slate-500">Threshold &amp; Cost</th>
                <th className="px-4 py-2.5 text-right font-semibold uppercase text-slate-500">Action</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {loading ? (
                <tr>
                  <td colSpan={5} className="py-10 text-center text-slate-500">
                    <Loader2 className="mx-auto h-5 w-5 animate-spin" />
                  </td>
                </tr>
              ) : lots.length === 0 ? (
                <tr>
                  <td colSpan={5} className="py-10 text-center text-slate-500">
                    No ammunition lots logged yet. Click "Receive New Ammo Lot" to start tracking stock.
                  </td>
                </tr>
              ) : (
                lots.map((lot) => {
                  const boxes =
                    lot.rounds_per_box > 0
                      ? (lot.qty_rounds / lot.rounds_per_box).toFixed(1)
                      : "—";
                  return (
                    <tr
                      key={lot.id}
                      className={`hover:bg-slate-50 dark:hover:bg-slate-800/40 ${
                        lot.is_low_stock ? "bg-red-50/40 dark:bg-red-950/20" : ""
                      }`}
                    >
                      <td className="px-4 py-3">
                        <div className="flex items-center gap-2">
                          <Target className="h-3.5 w-3.5 text-teal-700 dark:text-teal-300" />
                          <span className="text-sm font-semibold text-slate-900 dark:text-white">
                            {lot.caliber_name}
                          </span>
                          {lot.grain_weight && (
                            <span className="rounded bg-slate-100 px-1.5 py-0.5 font-mono text-xs font-semibold dark:bg-slate-800">
                              {lot.grain_weight}gr {lot.bullet_type}
                            </span>
                          )}
                          {lot.is_low_stock && (
                            <span className="inline-flex items-center gap-1 rounded-full bg-red-100 px-2 py-0.5 text-xs font-semibold text-red-800">
                              <AlertTriangle className="h-3 w-3" />
                              LOW STOCK
                            </span>
                          )}
                        </div>
                        <div className="mt-0.5 text-xs text-slate-500">
                          {lot.manufacturer_name} — {lot.product_name}
                        </div>
                      </td>
                      <td className="px-4 py-3">
                        <div className="font-mono font-semibold text-mo-navy dark:text-teal-300">
                          {lot.lot_number}
                        </div>
                        <div className="text-xs text-slate-500">
                          {lot.site_name}
                          {lot.expiration_date ? ` • Exp: ${formatDate(lot.expiration_date)}` : ""}
                        </div>
                      </td>
                      <td className="px-4 py-3 text-right">
                        <div className="font-mono text-sm font-semibold text-slate-900 dark:text-white">
                          {formatNumber(lot.qty_rounds)} rds
                        </div>
                        <div className="text-xs text-slate-500">
                          {boxes} boxes ({lot.rounds_per_box}/box)
                        </div>
                      </td>
                      <td className="px-4 py-3 text-right">
                        <div className="text-slate-600 dark:text-slate-300">
                          Alert &lt; {formatNumber(lot.low_stock_threshold)}
                        </div>
                        <div className="text-xs text-slate-500">
                          {lot.cost_per_round ? `${formatCurrency(lot.cost_per_round)}/rd` : "—"}
                        </div>
                      </td>
                      <td className="px-4 py-3 text-right">
                        <button
                          type="button"
                          onClick={() => {
                            setAdjustLot(lot);
                            setAdjustAction("issue");
                            setDeltaRounds("50");
                            setRecipientName("");
                            setLinkedAssetId("");
                            setIncrementAssetRounds(true);
                            setAdjustNotes("");
                          }}
                          className="btn-secondary btn-sm"
                        >
                          <ArrowDownUp className="h-3.5 w-3.5" />
                          Receive / Issue / Fire
                        </button>
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      </div>

      {/* Create Ammo Lot Modal */}
      <Modal
        open={createOpen}
        onClose={() => setCreateOpen(false)}
        title="Receive New Ammunition Lot"
        size="lg"
      >
        <form onSubmit={handleCreateLot} className="space-y-4">
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div>
              <label className="field-label">Storage Site *</label>
              <select
                className="input-field"
                value={siteId}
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
              <label className="field-label">Caliber / Gauge *</label>
              <SearchableSelect
                options={caliberOptions}
                value={caliberId}
                placeholder={caliberName || "Search caliber..."}
                onChange={(id, opt) => {
                  setCaliberId(id);
                  setCaliberName(opt?.label ?? "");
                }}
              />
            </div>
            <div>
              <label className="field-label">Manufacturer *</label>
              <input
                type="text"
                required
                className="input-field"
                placeholder="e.g. Speer, Federal, Winchester, Hornady"
                value={manufacturerName}
                onChange={(e) => setManufacturerName(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Product Line / Load Name *</label>
              <input
                type="text"
                required
                className="input-field"
                placeholder="e.g. Gold Dot Duty +P, American Eagle Training"
                value={productName}
                onChange={(e) => setProductName(e.target.value)}
              />
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
            <div>
              <label className="field-label">Grain Weight</label>
              <input
                type="number"
                step="0.5"
                className="input-field"
                value={grainWeight}
                onChange={(e) => setGrainWeight(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Bullet Type *</label>
              <input
                type="text"
                required
                className="input-field"
                placeholder="FMJ, JHP, BTHP, 00 Buck"
                value={bulletType}
                onChange={(e) => setBulletType(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Factory Lot Number *</label>
              <input
                type="text"
                required
                className="input-field font-mono uppercase"
                placeholder="e.g. F24G882A"
                value={lotNumber}
                onChange={(e) => setLotNumber(e.target.value.toUpperCase())}
              />
            </div>
            <div>
              <label className="field-label">Expiration / Rotate Date</label>
              <input
                type="date"
                className="input-field"
                value={expirationDate}
                onChange={(e) => setExpirationDate(e.target.value)}
              />
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
            <div>
              <label className="field-label">Initial Quantity (Rounds) *</label>
              <input
                type="number"
                required
                min={0}
                className="input-field font-mono"
                value={qtyRounds}
                onChange={(e) => setQtyRounds(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Rounds Per Box</label>
              <input
                type="number"
                min={1}
                className="input-field"
                value={roundsPerBox}
                onChange={(e) => setRoundsPerBox(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Low-Stock Alert Threshold</label>
              <input
                type="number"
                min={0}
                className="input-field"
                value={lowThreshold}
                onChange={(e) => setLowThreshold(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Cost Per Round ($)</label>
              <input
                type="number"
                step="0.001"
                min={0}
                className="input-field"
                value={costPerRound}
                onChange={(e) => setCostPerRound(e.target.value)}
              />
            </div>
          </div>

          <div>
            <label className="field-label">Notes</label>
            <input
              type="text"
              className="input-field"
              placeholder="Contract PO #, storage pallet location..."
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
            />
          </div>

          <div className="flex justify-end gap-2 pt-2">
            <button type="button" className="btn-secondary" onClick={() => setCreateOpen(false)}>
              Cancel
            </button>
            <button type="submit" disabled={savingLot} className="btn-primary">
              {savingLot ? "Saving..." : "Add Ammunition Lot"}
            </button>
          </div>
        </form>
      </Modal>

      {/* Adjust / Issue / Range Consume Modal */}
      <Modal
        open={Boolean(adjustLot)}
        onClose={() => setAdjustLot(null)}
        title={`Ammo Transaction — Lot ${adjustLot?.lot_number ?? ""}`}
        subtitle={
          adjustLot
            ? `${adjustLot.caliber_name} ${adjustLot.manufacturer_name} (${formatNumber(
                adjustLot.qty_rounds
              )} rounds currently on hand)`
            : undefined
        }
        size="md"
      >
        <form onSubmit={handleAdjustSubmit} className="space-y-4">
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
            {[
              { id: "receive" as const, label: "Receive Stock (+)" },
              { id: "issue" as const, label: "Issue to Officer (-)" },
              { id: "range_consume" as const, label: "Range Fired (-)" },
              { id: "adjust" as const, label: "Audit Adjust (+/-)" },
            ].map((act) => (
              <button
                key={act.id}
                type="button"
                onClick={() => setAdjustAction(act.id)}
                className={`rounded-lg border px-2.5 py-2 text-xs font-semibold transition ${
                  adjustAction === act.id
                    ? "border-mo-navy bg-mo-navy text-white dark:border-mo-gold dark:bg-mo-gold dark:text-slate-950"
                    : "border-slate-200 dark:border-slate-700"
                }`}
              >
                {act.label}
              </button>
            ))}
          </div>

          <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
            <div>
              <label className="field-label">
                {adjustAction === "adjust" ? "Signed Delta (+/- Rounds) *" : "Number of Rounds *"}
              </label>
              <input
                type="number"
                required
                className="input-field font-mono"
                value={deltaRounds}
                onChange={(e) => setDeltaRounds(e.target.value)}
              />
            </div>
            <div>
              <label className="field-label">Officer / Range Master Name</label>
              <input
                type="text"
                className="input-field"
                placeholder="Optional recipient"
                value={recipientName}
                onChange={(e) => setRecipientName(e.target.value)}
              />
            </div>
          </div>

          {adjustAction === "range_consume" && (
            <div className="space-y-2.5 rounded-xl border border-slate-200 bg-slate-50 p-3.5 dark:border-slate-800 dark:bg-slate-800/40">
              <div>
                <label className="field-label">Link to Specific Firearm (Optional)</label>
                <select
                  className="input-field"
                  value={linkedAssetId}
                  onChange={(e) => setLinkedAssetId(e.target.value)}
                >
                  <option value="">General Range Training (No single firearm)</option>
                  {assets.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.asset_tag} — {a.manufacturer_name} {a.model} ({a.serial_number})
                    </option>
                  ))}
                </select>
              </div>
              {linkedAssetId && (
                <label className="flex cursor-pointer items-center gap-2 text-xs font-semibold">
                  <input
                    type="checkbox"
                    checked={incrementAssetRounds}
                    onChange={(e) => setIncrementAssetRounds(e.target.checked)}
                    className="h-4 w-4 rounded"
                  />
                  Also add these rounds to the linked firearm's &amp; BOM parts' round count
                </label>
              )}
            </div>
          )}

          <div>
            <label className="field-label">Notes / Range Sheet Reference</label>
            <input
              type="text"
              className="input-field"
              placeholder="e.g. Spring Qualification Day 2"
              value={adjustNotes}
              onChange={(e) => setAdjustNotes(e.target.value)}
            />
          </div>

          <div className="flex justify-end gap-2 pt-2">
            <button type="button" className="btn-secondary" onClick={() => setAdjustLot(null)}>
              Cancel
            </button>
            <button type="submit" disabled={adjusting} className="btn-primary">
              {adjusting ? "Recording..." : "Record Ammo Transaction"}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
};
