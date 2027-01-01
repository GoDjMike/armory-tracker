export const ASSET_CATEGORIES: { value: string; label: string }[] = [
  { value: "rifle", label: "Rifle / Carbine" },
  { value: "pistol", label: "Semi-Auto Pistol" },
  { value: "revolver", label: "Revolver" },
  { value: "shotgun", label: "Shotgun" },
  { value: "smg_pcc", label: "Submachine Gun / PCC" },
  { value: "launcher", label: "Less-Lethal / 40mm Launcher" },
  { value: "crossbow", label: "Crossbow / Archery" },
  { value: "knife", label: "Duty Knife / Edged Tool" },
  { value: "optic", label: "Optic / Red Dot / Scope" },
  { value: "suppressor", label: "Suppressor / NFA Device" },
  { value: "accessory", label: "Tactical Light / Laser / Accessory" },
  { value: "other", label: "Other Armory Equipment" },
];

export const ASSET_STATUSES: { value: string; label: string }[] = [
  { value: "in_vault", label: "In Vault (Ready)" },
  { value: "checked_out", label: "Checked Out to Officer" },
  { value: "in_repair", label: "At Armorer Bench" },
  { value: "in_transit", label: "In Site Transit" },
  { value: "temp_transferred", label: "Temp Transferred" },
  { value: "quarantined", label: "Quarantined / Hold" },
  { value: "retired", label: "Retired / Decommissioned" },
];

export const ASSET_CONDITIONS: { value: string; label: string }[] = [
  { value: "new", label: "New / Unissued" },
  { value: "serviceable", label: "Serviceable (Ready for Duty)" },
  { value: "needs_inspection", label: "Needs Armorer Inspection" },
  { value: "needs_repair", label: "Needs Repair" },
  { value: "unserviceable", label: "Unserviceable (Do Not Issue)" },
];

export const USER_ROLES: { value: string; label: string; description: string }[] = [
  {
    value: "system_admin",
    label: "System Administrator",
    description: "Full access to all sites, users, Entra ID, LAN Hub, and audit verification",
  },
  {
    value: "site_admin",
    label: "Site Supervisor / Captain",
    description: "Approves site transfers, manages local site vaults, locations, and schedules",
  },
  {
    value: "armorer",
    label: "Certified Armorer",
    description: "Performs BOM repairs, part swaps, inspections, bulk upgrades, and maintenance",
  },
  {
    value: "quartermaster",
    label: "Quartermaster / Vault Clerk",
    description: "Issues & returns firearms, manages ammunition lots, and initiates transfers",
  },
  {
    value: "auditor",
    label: "State Auditor (Read-Only)",
    description: "Views all records, exports reports, and verifies cryptographic audit ledger",
  },
  {
    value: "standard_user",
    label: "Officer / Staff Member",
    description: "Views assigned equipment and completes assigned tasks",
  },
];

export const CUSTODY_PURPOSES: { value: string; label: string }[] = [
  { value: "duty", label: "Active Duty / Patrol Shift" },
  { value: "range_training", label: "Range Training" },
  { value: "qualification", label: "Annual Firearms Qualification" },
  { value: "field_op", label: "Field / Special Operation" },
  { value: "armorer_bench", label: "Armorer Bench / Maintenance" },
  { value: "other", label: "Other Official Purpose" },
];

export function formatCategory(cat: string | null | undefined): string {
  if (!cat) return "—";
  const found = ASSET_CATEGORIES.find((c) => c.value === cat);
  return found ? found.label : cat.replace(/_/g, " ").replace(/\b\w/g, (l) => l.toUpperCase());
}

export function formatStatus(status: string | null | undefined): string {
  if (!status) return "—";
  const map: Record<string, string> = {
    in_vault: "In Vault",
    checked_out: "Checked Out",
    in_repair: "At Armorer Bench",
    in_transit: "In Transit",
    temp_transferred: "Temp Transferred",
    quarantined: "Quarantined",
    retired: "Retired",
    pending_origin_approval: "Awaiting Supervisor Sign-Off",
    active_temp: "Active Temp Transfer",
    completed: "Completed",
    returned: "Returned",
    discrepancy: "Discrepancy Flagged",
    cancelled: "Cancelled",
    pending: "Pending",
    in_progress: "In Progress",
    overdue: "Overdue",
    waived: "Waived",
    open: "Open",
  };
  return map[status] ?? status.replace(/_/g, " ").replace(/\b\w/g, (l) => l.toUpperCase());
}

export function formatCondition(cond: string | null | undefined): string {
  if (!cond) return "—";
  const map: Record<string, string> = {
    new: "New",
    serviceable: "Serviceable",
    needs_inspection: "Needs Inspection",
    needs_repair: "Needs Repair",
    unserviceable: "Unserviceable",
    monitor: "Monitor Wear",
    replace: "Replace Soon",
    failed: "Failed",
  };
  return map[cond] ?? cond.replace(/_/g, " ").replace(/\b\w/g, (l) => l.toUpperCase());
}

export function formatRole(role: string | null | undefined): string {
  if (!role) return "—";
  const found = USER_ROLES.find((r) => r.value === role);
  return found ? found.label : role.replace(/_/g, " ").replace(/\b\w/g, (l) => l.toUpperCase());
}

export function formatDateTime(iso: string | null | undefined): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString("en-US", {
    year: "numeric",
    month: "short",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function formatDate(iso: string | null | undefined): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleDateString("en-US", {
    year: "numeric",
    month: "short",
    day: "2-digit",
  });
}

export function formatNumber(n: number | null | undefined): string {
  if (n === null || n === undefined) return "0";
  return n.toLocaleString("en-US");
}

export function formatCurrency(n: number | null | undefined): string {
  if (n === null || n === undefined) return "—";
  return n.toLocaleString("en-US", { style: "currency", currency: "USD" });
}

export function daysUntil(iso: string | null | undefined): number | null {
  if (!iso) return null;
  const target = new Date(iso).getTime();
  if (Number.isNaN(target)) return null;
  return Math.ceil((target - Date.now()) / (1000 * 60 * 60 * 24));
}

export function shortHash(hash: string | null | undefined): string {
  if (!hash) return "—";
  if (hash.length <= 14) return hash;
  return `${hash.slice(0, 8)}…${hash.slice(-6)}`;
}
