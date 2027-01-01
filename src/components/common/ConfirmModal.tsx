import React, { useState } from "react";
import { AlertTriangle, CheckCircle2, KeyRound } from "lucide-react";
import { Modal } from "./Modal";

interface ConfirmModalProps {
  open: boolean;
  onClose: () => void;
  title: string;
  description: string;
  confirmLabel?: string;
  danger?: boolean;
  requireReason?: boolean;
  reasonLabel?: string;
  askPin?: boolean;
  busy?: boolean;
  onConfirm: (opts: { reason: string; pin: string }) => void;
}

export const ConfirmModal: React.FC<ConfirmModalProps> = ({
  open,
  onClose,
  title,
  description,
  confirmLabel = "Confirm Action",
  danger = false,
  requireReason = false,
  reasonLabel = "Official Reason / Logbook Note",
  askPin = false,
  busy = false,
  onConfirm,
}) => {
  const [reason, setReason] = useState("");
  const [pin, setPin] = useState("");

  const canSubmit = !busy && (!requireReason || reason.trim().length >= 3);

  return (
    <Modal
      open={open}
      onClose={onClose}
      title={title}
      size="sm"
      footer={
        <>
          <button type="button" className="btn-secondary" onClick={onClose} disabled={busy}>
            Cancel
          </button>
          <button
            type="button"
            className={danger ? "btn-danger" : "btn-primary"}
            disabled={!canSubmit}
            onClick={() => onConfirm({ reason: reason.trim(), pin: pin.trim() })}
          >
            {danger ? <AlertTriangle className="h-4 w-4" /> : <CheckCircle2 className="h-4 w-4" />}
            {busy ? "Recording..." : confirmLabel}
          </button>
        </>
      }
    >
      <div className="space-y-4">
        <p className="text-sm leading-relaxed text-slate-700 dark:text-slate-300">{description}</p>
        {requireReason && (
          <div>
            <label className="field-label">{reasonLabel} *</label>
            <textarea
              className="input-field min-h-[80px]"
              placeholder="Enter clear reason for the permanent audit ledger..."
              value={reason}
              onChange={(e) => setReason(e.target.value)}
            />
          </div>
        )}
        {askPin && (
          <div>
            <label className="field-label flex items-center gap-1.5">
              <KeyRound className="h-3.5 w-3.5" />
              Quick PIN signature (Optional)
            </label>
            <input
              type="password"
              inputMode="numeric"
              maxLength={8}
              className="input-field font-mono tracking-widest"
              placeholder="••••••"
              value={pin}
              onChange={(e) => setPin(e.target.value)}
            />
          </div>
        )}
      </div>
    </Modal>
  );
};
