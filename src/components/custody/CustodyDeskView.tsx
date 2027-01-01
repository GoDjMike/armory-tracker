import React, { useEffect, useMemo, useState } from "react";
import {
  CheckCircle2,
  ClipboardCheck,
  FileText,
  KeyRound,
  Loader2,
  RotateCcw,
  ScanBarcode,
  Search,
  Target,
  Wrench,
  X,
} from "lucide-react";
import { useApp } from "../../context/AppContext";
import {
  api,
  extractErrorMessage,
  newClientOpId,
  pickExportSavePath,
} from "../../lib/api";
import {
  ASSET_CONDITIONS,
  CUSTODY_PURPOSES,
  formatDateTime,
  formatNumber,
} from "../../lib/format";
import type {
  AmmoLotDto,
  AssetDto,
  CustodyTransactionDto,
  SiteLocationDto,
} from "../../types/models";
import { StatusBadge } from "../common/StatusBadge";

export const CustodyDeskView: React.FC = () => {
  const {
    users,
    stagedAssetIds,
    stagedActionMode,
    clearStagedAssets,
    openAssetDrawer,
    bumpDataRevision,
    dataRevision,
    addToast,
  } = useApp();

  const [mode, setMode] = useState<"checkout" | "checkin">("checkout");
  const [poolAssets, setPoolAssets] = useState<AssetDto[]>([]);
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [assetSearch, setAssetSearch] = useState("");
  const [scanInput, setScanInput] = useState("");
  const [ammoLots, setAmmoLots] = useState<AmmoLotDto[]>([]);
  const [locations, setLocations] = useState<SiteLocationDto[]>([]);
  const [history, setHistory] = useState<CustodyTransactionDto[]>([]);
  const [loading, setLoading] = useState(true);
  const [submitting, setSubmitting] = useState(false);
  const [lastReceiptAssetId, setLastReceiptAssetId] = useState<string | null>(null);

  // Check-Out form fields
  const [recipientUserId, setRecipientUserId] = useState("");
  const [recipientName, setRecipientName] = useState("");
  const [recipientBadge, setRecipientBadge] = useState("");
  const [purpose, setPurpose] = useState("duty");
  const [expectedReturnAt, setExpectedReturnAt] = useState("");
  const [conditionOut, setConditionOut] = useState("serviceable");
  const [issueAmmo, setIssueAmmo] = useState(false);
  const [ammoLotId, setAmmoLotId] = useState("");
  const [ammoRounds, setAmmoRounds] = useState("50");
  const [notesOut, setNotesOut] = useState("");
  const [pinOut, setPinOut] = useState("");

  // Check-In form fields
  const [returnLocationId, setReturnLocationId] = useState("");
  const [conditionIn, setConditionIn] = useState("serviceable");
  const [roundsFired, setRoundsFired] = useState("0");
  const [malfunctions, setMalfunctions] = useState("");
  const [cleanedBeforeReturn, setCleanedBeforeReturn] = useState(true);
  const [sendToArmorer, setSendToArmorer] = useState(false);
  const [notesIn, setNotesIn] = useState("");
  const [pinIn, setPinIn] = useState("");

  // Consume staged assets from Inventory or QuickScan
  useEffect(() => {
    if (stagedAssetIds.length > 0 && (stagedActionMode === "checkout" || stagedActionMode === "checkin")) {
      setMode(stagedActionMode);
      setSelectedIds(stagedAssetIds);
      clearStagedAssets();
    }
  }, [stagedAssetIds, stagedActionMode, clearStagedAssets]);

  const loadDeskData = async () => {
    setLoading(true);
    try {
      const [assetsResp, lots, hist] = await Promise.all([
        api.queryAssets({
          search: null,
          site_id: null,
          status: mode === "checkout" ? "in_vault" : "checked_out",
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
        api.listAmmoLots(null),
        api.listCustodyHistory(null, 50),
      ]);
      setPoolAssets(assetsResp.items);
      setAmmoLots(lots);
      setHistory(hist);
    } catch (err) {
      addToast("error", "Could not load custody desk", extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadDeskData();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, dataRevision]);

  const selectedAssets = useMemo(
    () => poolAssets.filter((a) => selectedIds.includes(a.id)),
    [poolAssets, selectedIds]
  );

  // Load return locations for the first selected asset's site
  useEffect(() => {
    const siteId = selectedAssets[0]?.site_id;
    if (!siteId || mode !== "checkin") {
      setLocations([]);
      return;
    }
    api
      .listSiteLocations(siteId)
      .then(setLocations)
      .catch(() => setLocations([]));
  }, [selectedAssets, mode]);

  const filteredPool = useMemo(() => {
    const q = assetSearch.trim().toLowerCase();
    if (!q) return poolAssets;
    return poolAssets.filter((a) =>
      `${a.asset_tag} ${a.serial_number} ${a.manufacturer_name} ${a.model} ${a.assigned_user_name ?? ""}`
        .toLowerCase()
        .includes(q)
    );
  }, [poolAssets, assetSearch]);

  const togglePick = (id: string) => {
    setSelectedIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  const handleScanAdd = async (e: React.FormEvent) => {
    e.preventDefault();
    const code = scanInput.trim();
    if (!code) return;
    try {
      const found = await api.lookupAssetByBarcode(code);
      if (!found) {
        addToast("warning", "Not Found", `No asset matches "${code}".`);
        return;
      }
      if (mode === "checkout" && found.status !== "in_vault") {
        addToast("warning", "Not In Vault", `${found.asset_tag} is currently ${found.status}.`);
        return;
      }
      if (mode === "checkin" && found.status !== "checked_out") {
        addToast("warning", "Not Checked Out", `${found.asset_tag} is currently ${found.status}.`);
        return;
      }
      setSelectedIds((prev) => (prev.includes(found.id) ? prev : [...prev, found.id]));
      setScanInput("");
      addToast("success", "Added to Custody Card", `${found.asset_tag} — ${found.model}`);
    } catch (err) {
      addToast("error", "Scan Lookup Error", extractErrorMessage(err));
    }
  };

  const handleCheckOutSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (selectedIds.length === 0) {
      addToast("warning", "No Assets Selected", "Select or scan at least one asset to sign out.");
      return;
    }
    if (!recipientName.trim()) {
      addToast("warning", "Recipient Required", "Choose an officer or enter their full name.");
      return;
    }
    setSubmitting(true);
    try {
      await api.checkoutAssets({
        client_op_id: newClientOpId(),
        asset_ids: selectedIds,
        recipient_user_id: recipientUserId || null,
        recipient_name: recipientName.trim(),
        recipient_badge: recipientBadge.trim() || null,
        purpose,
        expected_return_at: expectedReturnAt ? `${expectedReturnAt}T17:00:00Z` : null,
        ammo_lot_id: issueAmmo && ammoLotId ? ammoLotId : null,
        ammo_rounds_issued: issueAmmo && ammoLotId ? Number(ammoRounds) || null : null,
        condition_out: conditionOut,
        notes: notesOut.trim() || null,
        signer_pin: pinOut.trim() || null,
      });
      setLastReceiptAssetId(selectedIds[0]);
      addToast(
        "success",
        "Signed Out to Officer",
        `Checked out ${selectedIds.length} item${selectedIds.length === 1 ? "" : "s"} to ${recipientName.trim()}.`
      );
      setSelectedIds([]);
      setNotesOut("");
      setPinOut("");
      bumpDataRevision();
      await loadDeskData();
    } catch (err) {
      addToast("error", "Check-Out Failed", extractErrorMessage(err));
    } finally {
      setSubmitting(false);
    }
  };

  const handleCheckInSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (selectedIds.length === 0) {
      addToast("warning", "No Assets Selected", "Select or scan at least one checked-out asset to return.");
      return;
    }
    setSubmitting(true);
    try {
      await api.checkinAssets({
        client_op_id: newClientOpId(),
        asset_ids: selectedIds,
        return_location_id: returnLocationId || null,
        condition_in: conditionIn,
        rounds_fired: roundsFired ? Number(roundsFired) : 0,
        malfunctions_reported: malfunctions.trim() || null,
        cleaned_before_return: cleanedBeforeReturn,
        send_to_armorer: sendToArmorer,
        notes: notesIn.trim() || null,
        signer_pin: pinIn.trim() || null,
      });
      addToast(
        "success",
        sendToArmorer ? "Sent Directly to Armorer Bench" : "Returned to Vault",
        `Processed ${selectedIds.length} item${selectedIds.length === 1 ? "" : "s"} and updated round counts.`
      );
      setSelectedIds([]);
      setRoundsFired("0");
      setMalfunctions("");
      setSendToArmorer(false);
      setNotesIn("");
      setPinIn("");
      bumpDataRevision();
      await loadDeskData();
    } catch (err) {
      addToast("error", "Check-In Failed", extractErrorMessage(err));
    } finally {
      setSubmitting(false);
    }
  };

  const handleExportReceipt = async (assetId: string) => {
    try {
      const path = await pickExportSavePath(`Custody-Receipt-${assetId.slice(0, 8)}`, "pdf");
      if (!path) return;
      await api.exportCustodyReceiptPdf(assetId, path);
      addToast("success", "Custody Receipt Saved", `Official PDF saved to ${path}`);
    } catch (err) {
      addToast("error", "PDF Export Failed", extractErrorMessage(err));
    }
  };

  return (
    <div className="space-y-6">
      {/* Header + Mode Switch */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold text-mo-navy dark:text-white">
            Check-Out &amp; Return Desk
          </h1>
          <p className="text-sm text-slate-600 dark:text-slate-400">
            Digital custody logbook card — sign firearms out with optional ammo issuance, or return to vault with round counts.
          </p>
        </div>

        <div className="inline-flex overflow-hidden rounded-xl border-2 border-mo-navy bg-white p-1 shadow-sm dark:border-mo-gold dark:bg-slate-900">
          <button
            type="button"
            onClick={() => {
              setMode("checkout");
              setSelectedIds([]);
            }}
            className={`inline-flex items-center gap-2 rounded-lg px-5 py-2.5 text-sm font-semibold transition ${
              mode === "checkout"
                ? "bg-mo-navy text-white dark:bg-mo-gold dark:text-slate-950"
                : "text-slate-700 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
            }`}
          >
            <ClipboardCheck className="h-4 w-4" />
            Sign Out to Officer
          </button>
          <button
            type="button"
            onClick={() => {
              setMode("checkin");
              setSelectedIds([]);
            }}
            className={`inline-flex items-center gap-2 rounded-lg px-5 py-2.5 text-sm font-semibold transition ${
              mode === "checkin"
                ? "bg-mo-navy text-white dark:bg-mo-gold dark:text-slate-950"
                : "text-slate-700 hover:bg-slate-100 dark:text-slate-300 dark:hover:bg-slate-800"
            }`}
          >
            <RotateCcw className="h-4 w-4" />
            Return to Vault
          </button>
        </div>
      </div>

      {/* Receipt ready banner */}
      {lastReceiptAssetId && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-emerald-300 bg-emerald-50 px-4 py-3 dark:border-emerald-800 dark:bg-emerald-950/40">
          <div className="flex items-center gap-2 text-sm font-semibold text-emerald-900 dark:text-emerald-200">
            <CheckCircle2 className="h-5 w-5" />
            Custody transaction recorded! Would you like to save/print the official PDF Custody Receipt?
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => handleExportReceipt(lastReceiptAssetId)}
              className="btn-primary btn-sm"
            >
              <FileText className="h-4 w-4" />
              Save PDF Custody Receipt
            </button>
            <button
              type="button"
              onClick={() => setLastReceiptAssetId(null)}
              className="rounded p-1 text-emerald-700 hover:bg-emerald-200"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>
      )}

      {/* Split Desk Layout: Left = Pick/Scan Assets, Right = Pen-and-Paper Custody Card */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        {/* Left: Available Assets Picker */}
        <div className="card flex flex-col lg:col-span-5">
          <div className="border-b border-slate-200 p-4 dark:border-slate-800">
            <h2 className="text-sm font-semibold text-slate-900 dark:text-white">
              1. {mode === "checkout" ? "Select In-Vault Equipment" : "Select Checked-Out Equipment"}
            </h2>
            <form onSubmit={handleScanAdd} className="mt-2.5 flex gap-2">
              <div className="relative flex-1">
                <ScanBarcode className="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
                <input
                  type="text"
                  data-scanner-input="true"
                  className="input-field pl-9 font-mono text-xs"
                  placeholder="Scan barcode/QR to add..."
                  value={scanInput}
                  onChange={(e) => setScanInput(e.target.value)}
                />
              </div>
              <button type="submit" className="btn-gold btn-sm">
                Add
              </button>
            </form>
            <div className="relative mt-2">
              <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-slate-400" />
              <input
                type="text"
                className="input-field py-1.5 pl-8 text-xs"
                placeholder="Filter list by tag, serial, model, or officer..."
                value={assetSearch}
                onChange={(e) => setAssetSearch(e.target.value)}
              />
            </div>
          </div>

          <div className="max-h-[460px] flex-1 divide-y divide-slate-100 overflow-y-auto dark:divide-slate-800">
            {loading ? (
              <div className="flex items-center justify-center py-12 text-slate-500">
                <Loader2 className="h-5 w-5 animate-spin" />
              </div>
            ) : filteredPool.length === 0 ? (
              <div className="p-8 text-center text-xs text-slate-500">
                {mode === "checkout"
                  ? "No in-vault assets match your search."
                  : "No checked-out assets waiting to return."}
              </div>
            ) : (
              filteredPool.map((a) => {
                const picked = selectedIds.includes(a.id);
                return (
                  <label
                    key={a.id}
                    className={`flex cursor-pointer items-center gap-3 px-4 py-3 transition hover:bg-slate-50 dark:hover:bg-slate-800/50 ${
                      picked ? "bg-amber-50/70 dark:bg-amber-950/25" : ""
                    }`}
                  >
                    <input
                      type="checkbox"
                      checked={picked}
                      onChange={() => togglePick(a.id)}
                      className="h-4 w-4 rounded border-slate-300"
                    />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <span className="font-mono text-xs font-semibold text-mo-navy dark:text-teal-300">
                          {a.asset_tag}
                        </span>
                        <span className="truncate text-xs font-semibold text-slate-900 dark:text-white">
                          {a.manufacturer_name} {a.model}
                        </span>
                      </div>
                      <div className="truncate text-xs text-slate-500">
                        S/N: <span className="font-mono">{a.serial_number}</span> •{" "}
                        {a.caliber_name || "N/A"} •{" "}
                        {mode === "checkin" && a.assigned_user_name
                          ? `Held by: ${a.assigned_user_name}`
                          : a.site_name}
                      </div>
                    </div>
                  </label>
                );
              })
            )}
          </div>
        </div>

        {/* Right: Pen-and-Paper Custody Card Form */}
        <div className="card p-6 lg:col-span-7">
          <div className="mb-4 flex items-center justify-between border-b border-slate-200 pb-3 dark:border-slate-800">
            <div>
              <h2 className="text-base font-semibold text-slate-900 dark:text-white">
                2.{" "}
                {mode === "checkout"
                  ? "Checkout details"
                  : "Return details"}
              </h2>
              <p className="text-xs text-slate-500">
                {selectedIds.length} asset{selectedIds.length === 1 ? "" : "s"} staged on this card
              </p>
            </div>
            {selectedIds.length > 0 && (
              <button
                type="button"
                onClick={() => setSelectedIds([])}
                className="text-xs font-semibold text-red-700 hover:underline dark:text-red-400"
              >
                Clear Card
              </button>
            )}
          </div>

          {/* Staged Chips */}
          {selectedAssets.length > 0 && (
            <div className="mb-4 flex flex-wrap gap-1.5">
              {selectedAssets.map((a) => (
                <span
                  key={a.id}
                  className="inline-flex items-center gap-1.5 rounded-full bg-mo-navy px-3 py-1 text-xs font-semibold text-white dark:bg-mo-gold dark:text-slate-950"
                >
                  <span className="font-mono">{a.asset_tag}</span>
                  <span>{a.model}</span>
                  <button
                    type="button"
                    onClick={() => togglePick(a.id)}
                    className="rounded-full hover:bg-black/20"
                  >
                    <X className="h-3 w-3" />
                  </button>
                </span>
              ))}
            </div>
          )}

          {selectedIds.length === 0 ? (
            <p className="rounded-lg bg-slate-50 p-5 text-sm text-slate-600 dark:bg-slate-800 dark:text-slate-300">
              Scan a tag or select an asset to see {mode === "checkout" ? "recipient and checkout" : "condition and return"} details.
            </p>
          ) : mode === "checkout" ? (
            <form onSubmit={handleCheckOutSubmit} className="space-y-4">
              <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
                <div>
                  <label className="field-label">Pick Registered Officer / Staff</label>
                  <select
                    className="input-field"
                    value={recipientUserId}
                    onChange={(e) => {
                      const uid = e.target.value;
                      setRecipientUserId(uid);
                      const u = users.find((x) => x.id === uid);
                      if (u) {
                        setRecipientName(`${u.first_name} ${u.last_name}`);
                        setRecipientBadge(u.badge_number ?? "");
                      }
                    }}
                  >
                    <option value="">— Manual Entry Below —</option>
                    {users.map((u) => (
                      <option key={u.id} value={u.id}>
                        {u.first_name} {u.last_name}
                        {u.badge_number ? ` (#${u.badge_number})` : ""}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label className="field-label">Officer / Recipient Full Name *</label>
                  <input
                    type="text"
                    required
                    className="input-field"
                    placeholder="e.g. Tpr. Marcus Vance"
                    value={recipientName}
                    onChange={(e) => setRecipientName(e.target.value)}
                  />
                </div>
                <div>
                  <label className="field-label">Badge / DSN Number</label>
                  <input
                    type="text"
                    className="input-field font-mono"
                    placeholder="e.g. DSN-1482"
                    value={recipientBadge}
                    onChange={(e) => setRecipientBadge(e.target.value)}
                  />
                </div>
              </div>

              <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
                <div>
                  <label className="field-label">Purpose of Issue *</label>
                  <select
                    className="input-field"
                    value={purpose}
                    onChange={(e) => setPurpose(e.target.value)}
                  >
                    {CUSTODY_PURPOSES.map((p) => (
                      <option key={p.value} value={p.value}>
                        {p.label}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label className="field-label">Expected Return Date</label>
                  <input
                    type="date"
                    className="input-field"
                    value={expectedReturnAt}
                    onChange={(e) => setExpectedReturnAt(e.target.value)}
                  />
                </div>
                <div>
                  <label className="field-label">Condition Leaving Vault</label>
                  <select
                    className="input-field"
                    value={conditionOut}
                    onChange={(e) => setConditionOut(e.target.value)}
                  >
                    {ASSET_CONDITIONS.map((c) => (
                      <option key={c.value} value={c.value}>
                        {c.label}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              {/* Optional Ammunition Issuance */}
              <div className="rounded-xl border border-slate-200 bg-slate-50 p-4 dark:border-slate-800 dark:bg-slate-800/40">
                <label className="flex cursor-pointer items-center gap-2 text-sm font-semibold text-slate-900 dark:text-white">
                  <input
                    type="checkbox"
                    checked={issueAmmo}
                    onChange={(e) => setIssueAmmo(e.target.checked)}
                    className="h-4 w-4 rounded border-slate-300"
                  />
                  <Target className="h-4 w-4 text-teal-700 dark:text-teal-300" />
                  Issue ammunition and deduct it from stock
                </label>

                {issueAmmo && (
                  <div className="mt-3 grid grid-cols-1 gap-3 md:grid-cols-3">
                    <div className="md:col-span-2">
                      <label className="field-label">Ammunition Lot</label>
                      <select
                        className="input-field"
                        value={ammoLotId}
                        onChange={(e) => setAmmoLotId(e.target.value)}
                      >
                        <option value="">Select ammo lot...</option>
                        {ammoLots.map((lot) => (
                          <option key={lot.id} value={lot.id}>
                            {lot.caliber_name} — {lot.manufacturer_name} {lot.product_name} (Lot{" "}
                            {lot.lot_number} • {formatNumber(lot.qty_rounds)} rds left)
                          </option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <label className="field-label">Rounds Issued</label>
                      <input
                        type="number"
                        min={1}
                        className="input-field"
                        value={ammoRounds}
                        onChange={(e) => setAmmoRounds(e.target.value)}
                      />
                    </div>
                  </div>
                )}
              </div>

              <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
                <div className="md:col-span-2">
                  <label className="field-label">Custody Notes / Accessories Included</label>
                  <input
                    type="text"
                    className="input-field"
                    placeholder="e.g. Issued with 3 magazines, sling, hard case"
                    value={notesOut}
                    onChange={(e) => setNotesOut(e.target.value)}
                  />
                </div>
                <div>
                  <label className="field-label flex items-center gap-1">
                    <KeyRound className="h-3 w-3" /> Clerk PIN Sign-Off
                  </label>
                  <input
                    type="password"
                    inputMode="numeric"
                    className="input-field font-mono"
                    placeholder="Optional PIN"
                    value={pinOut}
                    onChange={(e) => setPinOut(e.target.value)}
                  />
                </div>
              </div>

              <div className="flex justify-end pt-2">
                <button
                  type="submit"
                  disabled={submitting || selectedIds.length === 0}
                  className="btn-primary px-6 py-3"
                >
                  {submitting ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : (
                    <ClipboardCheck className="h-4 w-4" />
                  )}
                  {submitting
                    ? "Recording Sign-Out..."
                    : `Sign Out ${selectedIds.length || ""} Asset${selectedIds.length === 1 ? "" : "s"} to Officer`}
                </button>
              </div>
            </form>
          ) : (
            <form onSubmit={handleCheckInSubmit} className="space-y-4">
              <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
                <div>
                  <label className="field-label">Return Vault / Rack Location</label>
                  <select
                    className="input-field"
                    value={returnLocationId}
                    onChange={(e) => setReturnLocationId(e.target.value)}
                  >
                    <option value="">Keep Previous Location</option>
                    {locations.map((loc) => (
                      <option key={loc.id} value={loc.id}>
                        [{loc.location_type.toUpperCase()}] {loc.name}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label className="field-label">Condition Upon Return *</label>
                  <select
                    className="input-field"
                    value={conditionIn}
                    onChange={(e) => setConditionIn(e.target.value)}
                  >
                    {ASSET_CONDITIONS.map((c) => (
                      <option key={c.value} value={c.value}>
                        {c.label}
                      </option>
                    ))}
                  </select>
                </div>
                <div>
                  <label className="field-label">Rounds Fired (Updates BOM Wear!)</label>
                  <input
                    type="number"
                    min={0}
                    className="input-field font-mono"
                    value={roundsFired}
                    onChange={(e) => setRoundsFired(e.target.value)}
                  />
                </div>
              </div>

              <div>
                <label className="field-label">Malfunctions or Stoppages Reported (Optional)</label>
                <input
                  type="text"
                  className="input-field"
                  placeholder="e.g. None, or 1 failure-to-extract on magazine #2"
                  value={malfunctions}
                  onChange={(e) => setMalfunctions(e.target.value)}
                />
              </div>

              <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
                <label className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-slate-200 bg-slate-50 p-3 text-sm font-semibold dark:border-slate-800 dark:bg-slate-800/40">
                  <input
                    type="checkbox"
                    checked={cleanedBeforeReturn}
                    onChange={(e) => setCleanedBeforeReturn(e.target.checked)}
                    className="h-4 w-4 rounded border-slate-300"
                  />
                  Cleaned &amp; Inspected Before Vault Return
                </label>

                <label className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-amber-300 bg-amber-50 p-3 text-sm font-semibold text-amber-950 dark:border-amber-800 dark:bg-amber-950/30 dark:text-amber-200">
                  <input
                    type="checkbox"
                    checked={sendToArmorer}
                    onChange={(e) => setSendToArmorer(e.target.checked)}
                    className="h-4 w-4 rounded border-amber-400"
                  />
                  <Wrench className="h-4 w-4" />
                  Send Directly to Armorer Bench
                </label>
              </div>

              <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
                <div className="md:col-span-2">
                  <label className="field-label">Return Notes</label>
                  <input
                    type="text"
                    className="input-field"
                    placeholder="All magazines accounted for, chamber verified clear..."
                    value={notesIn}
                    onChange={(e) => setNotesIn(e.target.value)}
                  />
                </div>
                <div>
                  <label className="field-label flex items-center gap-1">
                    <KeyRound className="h-3 w-3" /> Clerk PIN Sign-Off
                  </label>
                  <input
                    type="password"
                    inputMode="numeric"
                    className="input-field font-mono"
                    placeholder="Optional PIN"
                    value={pinIn}
                    onChange={(e) => setPinIn(e.target.value)}
                  />
                </div>
              </div>

              <div className="flex justify-end pt-2">
                <button
                  type="submit"
                  disabled={submitting || selectedIds.length === 0}
                  className={sendToArmorer ? "btn-gold px-6 py-3" : "btn-primary px-6 py-3"}
                >
                  {submitting ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : sendToArmorer ? (
                    <Wrench className="h-4 w-4" />
                  ) : (
                    <RotateCcw className="h-4 w-4" />
                  )}
                  {submitting
                    ? "Processing Return..."
                    : sendToArmorer
                    ? `Route ${selectedIds.length} Asset${selectedIds.length === 1 ? "" : "s"} to Armorer Bench`
                    : `Return ${selectedIds.length || ""} Asset${selectedIds.length === 1 ? "" : "s"} to Vault`}
                </button>
              </div>
            </form>
          )}
        </div>
      </div>

      {/* Recent Custody Logbook */}
      <div className="card overflow-hidden">
        <div className="border-b border-slate-200 bg-slate-50 px-5 py-3.5 dark:border-slate-800 dark:bg-slate-900">
          <h3 className="text-sm font-semibold text-slate-900 dark:text-white">
            Recent Custody Sign-Out / Return Logbook
          </h3>
        </div>
        <div className="overflow-x-auto">
          <table className="min-w-full divide-y divide-slate-200 text-xs dark:divide-slate-800">
            <thead className="bg-slate-50 dark:bg-slate-800/50">
              <tr>
                <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Time</th>
                <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Action</th>
                <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Asset</th>
                <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Officer / Recipient</th>
                <th className="px-4 py-2.5 text-left font-semibold uppercase text-slate-500">Purpose / Rounds</th>
                <th className="px-4 py-2.5 text-right font-semibold uppercase text-slate-500">Receipt</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-100 dark:divide-slate-800">
              {history.length === 0 ? (
                <tr>
                  <td colSpan={6} className="px-4 py-8 text-center text-slate-500">
                    No custody transactions recorded yet.
                  </td>
                </tr>
              ) : (
                history.map((tx) => (
                  <tr
                    key={tx.id}
                    className="hover:bg-slate-50 dark:hover:bg-slate-800/40"
                  >
                    <td className="whitespace-nowrap px-4 py-2.5 text-slate-500">
                      {formatDateTime(tx.occurred_at)}
                    </td>
                    <td className="px-4 py-2.5">
                      <StatusBadge
                        status={tx.action === "checkout" ? "checked_out" : "in_vault"}
                      />
                    </td>
                    <td className="px-4 py-2.5">
                      <button
                        type="button"
                        onClick={() => openAssetDrawer(tx.asset_id, "overview")}
                        className="font-mono font-semibold text-mo-navy hover:underline dark:text-teal-300"
                      >
                        {tx.asset_tag}
                      </button>
                      <div className="font-mono text-xs text-slate-500">{tx.serial_number}</div>
                    </td>
                    <td className="px-4 py-2.5">
                      <div className="font-semibold text-slate-900 dark:text-white">
                        {tx.recipient_name}
                      </div>
                      {tx.recipient_badge && (
                        <div className="text-xs text-slate-500">Badge #{tx.recipient_badge}</div>
                      )}
                    </td>
                    <td className="px-4 py-2.5 text-slate-600 dark:text-slate-300">
                      {tx.purpose || "—"}
                      {tx.rounds_fired > 0 ? ` • ${tx.rounds_fired} rds fired` : ""}
                      {tx.malfunctions_reported ? (
                        <div className="text-red-600">Malfunction: {tx.malfunctions_reported}</div>
                      ) : null}
                    </td>
                    <td className="px-4 py-2.5 text-right">
                      <button
                        type="button"
                        onClick={() => handleExportReceipt(tx.asset_id)}
                        className="btn-secondary btn-sm"
                      >
                        <FileText className="h-3.5 w-3.5" />
                        PDF
                      </button>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
};
