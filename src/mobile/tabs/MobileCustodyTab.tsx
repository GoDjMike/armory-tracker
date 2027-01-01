import React, { useEffect, useState } from "react";
import {
  CheckCircle2,
  ClipboardCheck,
  KeyRound,
  RotateCcw,
  Target,
  Wrench,
  X,
} from "lucide-react";
import { ASSET_CONDITIONS, CUSTODY_PURPOSES, formatNumber } from "../../lib/format";
import type {
  AssetDto,
  JsonValue,
  MobileBootstrapResponse,
  MobileMutationKind,
} from "../../types/models";
import { BarcodeCameraScanner } from "../BarcodeCameraScanner";
import { newMobileOpId } from "../offlineDb";

interface MobileCustodyTabProps {
  cache: MobileBootstrapResponse | null;
  stagedAsset: { asset: AssetDto; mode: "checkout" | "checkin" } | null;
  clearStagedAsset: () => void;
  onQueueAction: (params: {
    kind: MobileMutationKind;
    label: string;
    payload: JsonValue;
    clientOpId?: string;
  }) => Promise<void>;
  onNotify: (msg: string) => void;
}

export const MobileCustodyTab: React.FC<MobileCustodyTabProps> = ({
  cache,
  stagedAsset,
  clearStagedAsset,
  onQueueAction,
  onNotify,
}) => {
  const [mode, setMode] = useState<"checkout" | "checkin">("checkout");
  const [cart, setCart] = useState<AssetDto[]>([]);

  // Check-Out fields
  const [recipientUserId, setRecipientUserId] = useState("");
  const [recipientName, setRecipientName] = useState("");
  const [recipientBadge, setRecipientBadge] = useState("");
  const [purpose, setPurpose] = useState("duty");
  const [expectedReturnAt, setExpectedReturnAt] = useState("");
  const [conditionOut, setConditionOut] = useState("serviceable");
  const [issueAmmo, setIssueAmmo] = useState(false);
  const [ammoLotId, setAmmoLotId] = useState("");
  const [ammoRounds, setAmmoRounds] = useState("50");

  // Check-In fields
  const [conditionIn, setConditionIn] = useState("serviceable");
  const [roundsFired, setRoundsFired] = useState("0");
  const [malfunctions, setMalfunctions] = useState("");
  const [cleanedBeforeReturn, setCleanedBeforeReturn] = useState(true);
  const [sendToArmorer, setSendToArmorer] = useState(false);

  // Common
  const [notes, setNotes] = useState("");
  const [signerPin, setSignerPin] = useState("");
  const [scanMsg, setScanMsg] = useState<string | null>(null);

  useEffect(() => {
    if (!stagedAsset) return;
    setMode(stagedAsset.mode);
    setCart([stagedAsset.asset]);
    clearStagedAsset();
  }, [stagedAsset, clearStagedAsset]);

  const handleAddScan = (code: string) => {
    const clean = code.trim().toLowerCase();
    const assets = cache?.assets ?? [];
    const hit = assets.find(
      (a) =>
        a.asset_tag.toLowerCase() === clean ||
        a.barcode_value.toLowerCase() === clean ||
        a.serial_number.toLowerCase() === clean
    );
    if (!hit) {
      setScanMsg(`"${code.trim()}" was not found in local vault cache.`);
      return;
    }
    if (cart.some((c) => c.id === hit.id)) {
      setScanMsg(`${hit.asset_tag} is already in the cart.`);
      return;
    }
    setCart((prev) => [...prev, hit]);
    setScanMsg(null);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (cart.length === 0) {
      setScanMsg("Scan or add at least one item to your cart.");
      return;
    }

    const opId = newMobileOpId();
    const assetIds = cart.map((a) => a.id);
    const tagSummary = cart.map((a) => a.asset_tag).join(", ");

    if (mode === "checkout") {
      if (!recipientName.trim()) {
        setScanMsg("Enter or pick the officer receiving this equipment.");
        return;
      }
      await onQueueAction({
        clientOpId: opId,
        kind: "checkout",
        label: `Sign Out (${cart.length}): ${tagSummary} → ${recipientName.trim()}`,
        payload: {
          client_op_id: opId,
          asset_ids: assetIds,
          recipient_user_id: recipientUserId || null,
          recipient_name: recipientName.trim(),
          recipient_badge: recipientBadge.trim() || null,
          purpose,
          expected_return_at: expectedReturnAt ? `${expectedReturnAt}T17:00:00Z` : null,
          ammo_lot_id: issueAmmo && ammoLotId ? ammoLotId : null,
          ammo_rounds_issued: issueAmmo && ammoLotId ? Number(ammoRounds) || null : null,
          condition_out: conditionOut,
          notes: notes.trim() || null,
          signer_pin: signerPin.trim() || null,
        },
      });
      onNotify(`Signed out ${cart.length} item(s) to ${recipientName.trim()}.`);
    } else {
      await onQueueAction({
        clientOpId: opId,
        kind: "checkin",
        label: `Return (${cart.length}): ${tagSummary}${sendToArmorer ? " → Armorer" : ""}`,
        payload: {
          client_op_id: opId,
          asset_ids: assetIds,
          return_location_id: null,
          condition_in: conditionIn,
          rounds_fired: Number(roundsFired) || 0,
          malfunctions_reported: malfunctions.trim() || null,
          cleaned_before_return: cleanedBeforeReturn,
          send_to_armorer: sendToArmorer,
          notes: notes.trim() || null,
          signer_pin: signerPin.trim() || null,
        },
      });
      onNotify(`Returned ${cart.length} item(s) to vault.`);
    }

    setCart([]);
    setNotes("");
    setSignerPin("");
    setRoundsFired("0");
    setMalfunctions("");
    setSendToArmorer(false);
  };

  return (
    <div className="space-y-4">
      {/* Mode Switch */}
      <div className="grid grid-cols-2 gap-2 rounded-xl bg-slate-200 p-1">
        <button
          type="button"
          onClick={() => {
            setMode("checkout");
            setCart([]);
          }}
          className={`flex items-center justify-center gap-2 rounded-lg py-3 text-sm font-extrabold transition ${
            mode === "checkout" ? "bg-surface-sidebar text-white shadow" : "text-slate-700"
          }`}
        >
          <ClipboardCheck className="h-4 w-4" />
          Sign Out
        </button>
        <button
          type="button"
          onClick={() => {
            setMode("checkin");
            setCart([]);
          }}
          className={`flex items-center justify-center gap-2 rounded-lg py-3 text-sm font-extrabold transition ${
            mode === "checkin" ? "bg-surface-sidebar text-white shadow" : "text-slate-700"
          }`}
        >
          <RotateCcw className="h-4 w-4" />
          Return to Vault
        </button>
      </div>

      {/* Multi-Item Scan Cart */}
      <div className="card space-y-3 p-4">
        <div className="text-xs font-extrabold uppercase tracking-wide text-accent-text">
          1. Scan Items Into Cart ({cart.length})
        </div>
        <BarcodeCameraScanner
          onDetect={handleAddScan}
          placeholder="Scan barcode/serial to add to cart..."
          buttonLabel="Add"
          autoCloseOnDetect={false}
        />
        {scanMsg && (
          <div className="rounded-lg bg-amber-50 px-3 py-2 text-xs font-semibold text-amber-900">
            {scanMsg}
          </div>
        )}
        {cart.length > 0 && (
          <div className="space-y-1.5">
            {cart.map((item) => (
              <div
                key={item.id}
                className="flex items-center justify-between rounded-lg border border-accent-soft-border bg-accent-soft px-3 py-2 text-xs"
              >
                <div className="min-w-0">
                  <strong className="font-mono text-accent-text">{item.asset_tag}</strong>{" "}
                  <span className="font-bold text-slate-900">
                    {item.manufacturer_name} {item.model}
                  </span>
                  <div className="font-mono text-[10px] text-slate-500">{item.serial_number}</div>
                </div>
                <button
                  type="button"
                  onClick={() => setCart((prev) => prev.filter((x) => x.id !== item.id))}
                  className="rounded-full p-1 text-slate-500 hover:bg-slate-200"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Custody Details Form */}
      <form onSubmit={handleSubmit} className="card space-y-4 p-4">
        <div className="text-xs font-extrabold uppercase tracking-wide text-accent-text">
          2. {mode === "checkout" ? "Officer & Issue Details" : "Return & Round Count"}
        </div>

        {mode === "checkout" ? (
          <>
            <div>
              <label className="field-label">Pick Staff / Officer</label>
              <select
                className="input-field py-2.5"
                value={recipientUserId}
                onChange={(e) => {
                  const uid = e.target.value;
                  setRecipientUserId(uid);
                  const found = cache?.users.find((u) => u.id === uid);
                  if (found) {
                    setRecipientName(`${found.first_name} ${found.last_name}`);
                    setRecipientBadge(found.badge_number ?? "");
                  }
                }}
              >
                <option value="">— Or Type Officer Name Below —</option>
                {(cache?.users ?? []).map((u) => (
                  <option key={u.id} value={u.id}>
                    {u.first_name} {u.last_name}
                    {u.badge_number ? ` (#${u.badge_number})` : ""}
                  </option>
                ))}
              </select>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div>
                <label className="field-label">Officer Name *</label>
                <input
                  type="text"
                  required
                  className="input-field py-2.5"
                  placeholder="Full Name"
                  value={recipientName}
                  onChange={(e) => setRecipientName(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">Badge / DSN #</label>
                <input
                  type="text"
                  className="input-field py-2.5 font-mono"
                  placeholder="Badge #"
                  value={recipientBadge}
                  onChange={(e) => setRecipientBadge(e.target.value)}
                />
              </div>
              <div>
                <label className="field-label">Purpose</label>
                <select
                  className="input-field py-2.5"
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
                <label className="field-label">Expected Return</label>
                <input
                  type="date"
                  className="input-field py-2.5"
                  value={expectedReturnAt}
                  onChange={(e) => setExpectedReturnAt(e.target.value)}
                />
              </div>
            </div>

            <div>
              <label className="field-label">Condition Leaving Vault</label>
              <select
                className="input-field py-2.5"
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

            <div className="rounded-xl border border-slate-200 bg-slate-50 p-3">
              <label className="flex items-center gap-2 text-xs font-extrabold">
                <input
                  type="checkbox"
                  checked={issueAmmo}
                  onChange={(e) => setIssueAmmo(e.target.checked)}
                  className="h-4 w-4 rounded"
                />
                <Target className="h-4 w-4 text-accent-text" />
                Issue Ammunition with Check-Out
              </label>
              {issueAmmo && (
                <div className="mt-2.5 grid grid-cols-1 gap-2 sm:grid-cols-3">
                  <select
                    className="input-field py-2 text-xs sm:col-span-2"
                    value={ammoLotId}
                    onChange={(e) => setAmmoLotId(e.target.value)}
                  >
                    <option value="">Select ammo lot...</option>
                    {(cache?.ammo_lots ?? []).map((lot) => (
                      <option key={lot.id} value={lot.id}>
                        {lot.caliber_name} {lot.manufacturer_name} (Lot {lot.lot_number} •{" "}
                        {formatNumber(lot.qty_rounds)} rds)
                      </option>
                    ))}
                  </select>
                  <input
                    type="number"
                    min={1}
                    className="input-field py-2 text-xs"
                    placeholder="Rounds"
                    value={ammoRounds}
                    onChange={(e) => setAmmoRounds(e.target.value)}
                  />
                </div>
              )}
            </div>
          </>
        ) : (
          <>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <label className="field-label">Condition Returned</label>
                <select
                  className="input-field py-2.5"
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
                <label className="field-label">Rounds Fired</label>
                <input
                  type="number"
                  min={0}
                  className="input-field py-2.5 font-mono"
                  value={roundsFired}
                  onChange={(e) => setRoundsFired(e.target.value)}
                />
              </div>
            </div>

            <div>
              <label className="field-label">Malfunctions Reported</label>
              <input
                type="text"
                className="input-field py-2.5"
                placeholder="None or describe stoppage..."
                value={malfunctions}
                onChange={(e) => setMalfunctions(e.target.value)}
              />
            </div>

            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              <label className="flex items-center gap-2 rounded-lg border border-slate-200 bg-slate-50 p-3 text-xs font-bold">
                <input
                  type="checkbox"
                  checked={cleanedBeforeReturn}
                  onChange={(e) => setCleanedBeforeReturn(e.target.checked)}
                  className="h-4 w-4 rounded"
                />
                Cleaned Before Vault Return
              </label>
              <label className="flex items-center gap-2 rounded-lg border border-amber-300 bg-amber-50 p-3 text-xs font-extrabold text-amber-950">
                <input
                  type="checkbox"
                  checked={sendToArmorer}
                  onChange={(e) => setSendToArmorer(e.target.checked)}
                  className="h-4 w-4 rounded"
                />
                <Wrench className="h-4 w-4" />
                Send to Armorer Bench
              </label>
            </div>
          </>
        )}

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <div className="sm:col-span-2">
            <label className="field-label">Logbook Notes</label>
            <input
              type="text"
              className="input-field py-2.5"
              placeholder="Optional custody remarks..."
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
            />
          </div>
          <div>
            <label className="field-label flex items-center gap-1">
              <KeyRound className="h-3 w-3" /> PIN Sign-Off
            </label>
            <input
              type="password"
              inputMode="numeric"
              className="input-field py-2.5 font-mono"
              placeholder="Optional"
              value={signerPin}
              onChange={(e) => setSignerPin(e.target.value)}
            />
          </div>
        </div>

        <button
          type="submit"
          disabled={cart.length === 0}
          className="btn-primary w-full py-3.5 text-base"
        >
          <CheckCircle2 className="h-5 w-5" />
          {mode === "checkout"
            ? `Record Sign-Out (${cart.length} Item${cart.length === 1 ? "" : "s"})`
            : `Record Vault Return (${cart.length} Item${cart.length === 1 ? "" : "s"})`}
        </button>
      </form>
    </div>
  );
};
