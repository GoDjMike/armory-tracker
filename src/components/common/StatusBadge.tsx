import React from "react";
import {
  AlertOctagon,
  AlertTriangle,
  Archive,
  ArrowRightLeft,
  CheckCircle2,
  Clock,
  ShieldAlert,
  ShieldCheck,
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
 * Colorblind-safe status badge: ALWAYS combines distinct icon + border + tint + readable text.
 */
export const StatusBadge: React.FC<StatusBadgeProps> = ({ status, size = "sm" }) => {
  const pad = size === "md" ? "px-2.5 py-1 text-xs" : "px-2 py-0.5 text-xs";
  const iconSize = size === "md" ? "h-3.5 w-3.5" : "h-3 w-3";

  const styles: Record<string, { cls: string; icon: React.ReactNode }> = {
    in_vault: {
      cls: "bg-slate-100 text-slate-700 border-transparent dark:bg-slate-800 dark:text-slate-200 dark:border-transparent",
      icon: <ShieldCheck className={iconSize} />,
    },
    checked_out: {
      cls: "bg-slate-100 text-slate-700 border-transparent dark:bg-slate-800 dark:text-slate-200 dark:border-transparent",
      icon: <UserCheck className={iconSize} />,
    },
    in_repair: {
      cls: "bg-amber-50 text-amber-900 border-amber-300 dark:bg-amber-950/60 dark:text-amber-200 dark:border-amber-700",
      icon: <Wrench className={iconSize} />,
    },
    in_transit: {
      cls: "bg-slate-100 text-slate-700 border-transparent dark:bg-slate-800 dark:text-slate-200 dark:border-transparent",
      icon: <Truck className={iconSize} />,
    },
    temp_transferred: {
      cls: "bg-slate-100 text-slate-700 border-transparent dark:bg-slate-800 dark:text-slate-200 dark:border-transparent",
      icon: <ArrowRightLeft className={iconSize} />,
    },
    active_temp: {
      cls: "bg-slate-100 text-slate-700 border-transparent dark:bg-slate-800 dark:text-slate-200 dark:border-transparent",
      icon: <ArrowRightLeft className={iconSize} />,
    },
    quarantined: {
      cls: "bg-red-50 text-red-800 border-red-300 dark:bg-red-950/60 dark:text-red-200 dark:border-red-700",
      icon: <ShieldAlert className={iconSize} />,
    },
    retired: {
      cls: "bg-slate-100 text-slate-700 border-slate-300 dark:bg-slate-800 dark:text-slate-300 dark:border-slate-600",
      icon: <Archive className={iconSize} />,
    },
    pending_origin_approval: {
      cls: "bg-amber-50 text-amber-900 border-amber-300 dark:bg-amber-950/60 dark:text-amber-200 dark:border-amber-700",
      icon: <Clock className={iconSize} />,
    },
    pending: {
      cls: "bg-amber-50 text-amber-900 border-amber-300 dark:bg-amber-950/60 dark:text-amber-200 dark:border-amber-700",
      icon: <Clock className={iconSize} />,
    },
    in_progress: {
      cls: "bg-slate-100 text-slate-700 border-transparent dark:bg-slate-800 dark:text-slate-200 dark:border-transparent",
      icon: <Wrench className={iconSize} />,
    },
    completed: {
      cls: "bg-slate-100 text-slate-700 border-transparent dark:bg-slate-800 dark:text-slate-200 dark:border-transparent",
      icon: <CheckCircle2 className={iconSize} />,
    },
    returned: {
      cls: "bg-slate-100 text-slate-700 border-transparent dark:bg-slate-800 dark:text-slate-200 dark:border-transparent",
      icon: <CheckCircle2 className={iconSize} />,
    },
    overdue: {
      cls: "bg-red-50 text-red-800 border-red-300 dark:bg-red-950/60 dark:text-red-200 dark:border-red-700",
      icon: <AlertOctagon className={iconSize} />,
    },
    discrepancy: {
      cls: "bg-red-50 text-red-800 border-red-300 dark:bg-red-950/60 dark:text-red-200 dark:border-red-700",
      icon: <AlertTriangle className={iconSize} />,
    },
    cancelled: {
      cls: "bg-slate-100 text-slate-600 border-slate-300 dark:bg-slate-800 dark:text-slate-400 dark:border-slate-700",
      icon: <XCircle className={iconSize} />,
    },
  };

  const cfg = styles[status] ?? {
    cls: "bg-slate-100 text-slate-700 border-slate-300 dark:bg-slate-800 dark:text-slate-300 dark:border-slate-700",
    icon: <Clock className={iconSize} />,
  };

  return (
    <span
      className={`inline-flex items-center gap-1 rounded-full border font-semibold whitespace-nowrap ${pad} ${cfg.cls}`}
    >
      {cfg.icon}
      <span>{formatStatus(status)}</span>
    </span>
  );
};

export const ConditionBadge: React.FC<{ condition: string }> = ({ condition }) => {
  const styles: Record<string, string> = {
    new: "bg-slate-50 text-slate-800 border-slate-300 dark:bg-slate-950/50 dark:text-slate-200 dark:border-slate-700",
    serviceable:
      "text-slate-600 dark:text-slate-400 border-transparent",
    needs_inspection:
      "bg-amber-50 text-amber-900 border-amber-300 dark:bg-amber-950/50 dark:text-amber-200 dark:border-amber-700",
    monitor:
      "bg-amber-50 text-amber-900 border-amber-300 dark:bg-amber-950/50 dark:text-amber-200 dark:border-amber-700",
    needs_repair:
      "bg-orange-50 text-orange-900 border-orange-300 dark:bg-orange-950/50 dark:text-orange-200 dark:border-orange-700",
    replace:
      "bg-orange-50 text-orange-900 border-orange-300 dark:bg-orange-950/50 dark:text-orange-200 dark:border-orange-700",
    unserviceable:
      "bg-red-50 text-red-800 border-red-300 dark:bg-red-950/50 dark:text-red-200 dark:border-red-700",
    failed:
      "bg-red-50 text-red-800 border-red-300 dark:bg-red-950/50 dark:text-red-200 dark:border-red-700",
  };
  return (
    <span
      className={`inline-flex items-center rounded border px-2 py-0.5 text-xs font-semibold whitespace-nowrap ${
        styles[condition] ??
        "bg-slate-100 text-slate-700 border-slate-300 dark:bg-slate-800 dark:text-slate-300"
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
      cls: "bg-red-100 text-red-800 border-red-300 dark:bg-red-950/70 dark:text-red-200 dark:border-red-700",
    },
    SERIALIZED_MAJOR: {
      label: "Serialized Major",
      cls: "bg-mo-gold-pale text-amber-900 border-amber-300 dark:bg-amber-950/70 dark:text-amber-200 dark:border-amber-700",
    },
    WEAR_ITEM: {
      label: "Wear Item",
      cls: "bg-slate-50 text-slate-800 border-slate-300 dark:bg-slate-950/60 dark:text-slate-200 dark:border-slate-700",
    },
    OPTIC_ACCESSORY: {
      label: "Optic / Accessory",
      cls: "bg-slate-100 text-slate-700 border-transparent dark:bg-slate-800 dark:text-slate-200 dark:border-transparent",
    },
    STRUCTURAL: {
      label: "Structural",
      cls: "bg-slate-100 text-slate-700 border-slate-300 dark:bg-slate-800 dark:text-slate-300 dark:border-slate-600",
    },
  };
  const cfg = map[criticality] ?? {
    label: criticality,
    cls: "bg-slate-100 text-slate-700 border-slate-300",
  };
  return (
    <span className={`inline-flex items-center rounded border px-1.5 py-0.5 text-xs font-semibold ${cfg.cls}`}>
      {cfg.label}
    </span>
  );
};
