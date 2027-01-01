import React from "react";
import {
  AlertOctagon,
  AlertTriangle,
  Archive,
  ArrowRightLeft,
  CheckCircle2,
  Clock,
  ShieldAlert,
  Truck,
  UserCheck,
  Wrench,
  XCircle,
} from "lucide-react";
import { formatCondition, formatStatus } from "../../lib/format";

interface StatusBadgeProps {
  status: string;
  size?: "sm" | "md";
}

/**
 * Colorblind-safe status badge tuned for Carbon & Field Olive:
 * ALWAYS combines distinct icon/indicator + border + restrained signal tint + readable text.
 */
export const StatusBadge: React.FC<StatusBadgeProps> = ({ status, size = "sm" }) => {
  const pad = size === "md" ? "px-2.5 py-1 text-xs" : "px-2 py-0.5 text-[11.5px]";
  const iconSize = size === "md" ? "h-3.5 w-3.5" : "h-3 w-3";

  const neutralCls =
    "border-[var(--badge-neutral-border)] bg-[var(--badge-neutral-bg)] text-[var(--badge-neutral-text)]";
  const accentCls = "border-accent-soft-border bg-accent-soft text-accent-text";
  const warnCls = "border-signal-warn-border bg-signal-warn-bg text-signal-warn-text";
  const dangerCls = "border-signal-danger-border bg-signal-danger-bg text-signal-danger-text";

  const styles: Record<string, { cls: string; icon: React.ReactNode }> = {
    in_vault: {
      cls: neutralCls,
      icon: <span className="h-1.5 w-1.5 rounded-full bg-signal-ok-dot" aria-hidden="true" />,
    },
    checked_out: {
      cls: accentCls,
      icon: <UserCheck className={iconSize} />,
    },
    in_repair: {
      cls: warnCls,
      icon: <Wrench className={iconSize} />,
    },
    in_transit: {
      cls: neutralCls,
      icon: <Truck className={iconSize} />,
    },
    temp_transferred: {
      cls: neutralCls,
      icon: <ArrowRightLeft className={iconSize} />,
    },
    active_temp: {
      cls: neutralCls,
      icon: <ArrowRightLeft className={iconSize} />,
    },
    quarantined: {
      cls: dangerCls,
      icon: <ShieldAlert className={iconSize} />,
    },
    retired: {
      cls: neutralCls,
      icon: <Archive className={iconSize} />,
    },
    pending_origin_approval: {
      cls: warnCls,
      icon: <Clock className={iconSize} />,
    },
    pending: {
      cls: warnCls,
      icon: <Clock className={iconSize} />,
    },
    in_progress: {
      cls: accentCls,
      icon: <Wrench className={iconSize} />,
    },
    completed: {
      cls: neutralCls,
      icon: <CheckCircle2 className={`${iconSize} text-signal-ok-text`} />,
    },
    returned: {
      cls: neutralCls,
      icon: <CheckCircle2 className={`${iconSize} text-signal-ok-text`} />,
    },
    overdue: {
      cls: dangerCls,
      icon: <AlertOctagon className={iconSize} />,
    },
    discrepancy: {
      cls: dangerCls,
      icon: <AlertTriangle className={iconSize} />,
    },
    cancelled: {
      cls: neutralCls,
      icon: <XCircle className={iconSize} />,
    },
  };

  const cfg = styles[status] ?? {
    cls: neutralCls,
    icon: <Clock className={iconSize} />,
  };

  return (
    <span
      className={`inline-flex items-center gap-1.5 whitespace-nowrap rounded-full border font-semibold ${pad} ${cfg.cls}`}
    >
      {cfg.icon}
      <span>{formatStatus(status)}</span>
    </span>
  );
};

export const ConditionBadge: React.FC<{ condition: string }> = ({ condition }) => {
  if (condition === "serviceable") {
    return (
      <span className="whitespace-nowrap text-[11.5px] font-medium text-ink-muted">
        {formatCondition(condition)}
      </span>
    );
  }

  const styles: Record<string, string> = {
    new: "border-line-subtle bg-[var(--badge-neutral-bg)] text-ink-secondary",
    needs_inspection: "border-signal-warn-border bg-signal-warn-bg text-signal-warn-text",
    monitor: "border-signal-warn-border bg-signal-warn-bg text-signal-warn-text",
    needs_repair: "border-signal-warn-border bg-signal-warn-bg text-signal-warn-text",
    replace: "border-signal-warn-border bg-signal-warn-bg text-signal-warn-text",
    unserviceable: "border-signal-danger-border bg-signal-danger-bg text-signal-danger-text",
    failed: "border-signal-danger-border bg-signal-danger-bg text-signal-danger-text",
  };
  return (
    <span
      className={`inline-flex items-center whitespace-nowrap rounded border px-1.5 py-0.5 text-[11px] font-semibold ${
        styles[condition] ?? "border-line-subtle bg-[var(--badge-neutral-bg)] text-ink-secondary"
      }`}
    >
      {formatCondition(condition)}
    </span>
  );
};

export const CriticalityBadge: React.FC<{ criticality: string }> = ({ criticality }) => {
  const map: Record<string, { label: string; cls: string }> = {
    SAFETY_CRITICAL: {
      label: "Safety Critical",
      cls: "border-signal-danger-border bg-signal-danger-bg text-signal-danger-text",
    },
    SERIALIZED_MAJOR: {
      label: "Serialized Major",
      cls: "border-signal-warn-border bg-signal-warn-bg text-signal-warn-text",
    },
    WEAR_ITEM: {
      label: "Wear Item",
      cls: "border-line-subtle bg-[var(--badge-neutral-bg)] text-ink-secondary",
    },
    OPTIC_ACCESSORY: {
      label: "Optic / Accessory",
      cls: "border-accent-soft-border bg-accent-soft text-accent-text",
    },
    STRUCTURAL: {
      label: "Structural",
      cls: "border-line-subtle bg-[var(--badge-neutral-bg)] text-ink-secondary",
    },
  };
  const cfg = map[criticality] ?? {
    label: criticality,
    cls: "border-line-subtle bg-[var(--badge-neutral-bg)] text-ink-secondary",
  };
  return (
    <span className={`inline-flex items-center rounded border px-1.5 py-0.5 text-[11px] font-semibold ${cfg.cls}`}>
      {cfg.label}
    </span>
  );
};
