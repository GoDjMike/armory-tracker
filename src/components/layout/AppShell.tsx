import React, { useEffect, useRef, useState } from "react";
import {
  ArrowRightLeft,
  Bell,
  Building2,
  CalendarClock,
  CheckCheck,
  CheckCircle2,
  ClipboardCheck,
  FileBarChart2,
  LayoutDashboard,
  Loader2,
  LogOut,
  Moon,
  Package,
  QrCode,
  Settings,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Smartphone,
  Sun,
  Target,
  Wrench,
  XCircle,
} from "lucide-react";
import { useApp, type NavView } from "../../context/AppContext";
import { api, extractErrorMessage } from "../../lib/api";
import { formatDateTime, formatRole } from "../../lib/format";
import { Tooltip } from "../ui/Tooltip";

interface NavItem {
  id: NavView;
  label: string;
  subtitle: string;
  icon: React.ComponentType<{ className?: string }>;
}

const NAV_GROUPS: { title: string; items: NavItem[] }[] = [
  {
    title: "Daily work",
    items: [
      { id: "dashboard", label: "Overview", subtitle: "Overview & live alerts", icon: LayoutDashboard },
      { id: "inventory", label: "Inventory", subtitle: "Search, filter & bulk tools", icon: Package },
      { id: "custody", label: "Check out / return", subtitle: "Sign out & return desk", icon: ClipboardCheck },
      { id: "armorer", label: "Repairs", subtitle: "BOM parts & bulk upgrades", icon: Wrench },
    ],
  },
  {
    title: "Logistics",
    items: [
      { id: "transfers", label: "Transfers", subtitle: "Temp & signed manifests", icon: ArrowRightLeft },
      { id: "maintenance", label: "Maintenance", subtitle: "Rules, tasks & alerts", icon: CalendarClock },
      { id: "ammo", label: "Ammunition", subtitle: "Lots, rounds & issuance", icon: Target },
    ],
  },
  {
    title: "Management",
    items: [
      { id: "reports", label: "Reports", subtitle: "Custom Excel, CSV & PDF", icon: FileBarChart2 },
      { id: "audit", label: "Audit log", subtitle: "Immutable SHA-256 trail", icon: ShieldCheck },
      { id: "sites", label: "Sites & locations", subtitle: "Vaults, racks & groups", icon: Building2 },
      { id: "sync", label: "Mobile & sync", subtitle: "Tablet QR & PC mesh sync", icon: Smartphone },
      { id: "admin", label: "Settings", subtitle: "Users, Entra ID & data", icon: Settings },
    ],
  },
];

export const AppShell: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const {
    systemStatus,
    currentUser,
    lanServerInfo,
    mobileSession,
    setMobileSession,
    activeView,
    setActiveView,
    openQuickScan,
    notifications,
    unreadNotificationCount,
    markNotificationRead,
    handleLogout,
    theme,
    toggleTheme,
    addToast,
  } = useApp();

  const [notifOpen, setNotifOpen] = useState(false);
  const [approvingId, setApprovingId] = useState<string | null>(null);
  const notifRef = useRef<HTMLDivElement>(null);

  const firstPendingDevice =
    mobileSession?.active && mobileSession.pending_devices.length > 0
      ? mobileSession.pending_devices[0]
      : null;

  const mobileMinutesLeft = mobileSession?.active
    ? Math.max(1, Math.ceil((mobileSession.idle_seconds_remaining || 0) / 60))
    : 0;

  // Global Ctrl+K / Cmd+K shortcut for Quick Scan (Jakob's Law + Fitts' Law)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        openQuickScan(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [openQuickScan]);

  const handleGlobalApprove = async (pendingId: string, deviceName: string) => {
    setApprovingId(pendingId);
    try {
      const updated = await api.approveMobilePairing(pendingId);
      setMobileSession(updated);
      addToast("success", "Mobile device approved", `${deviceName} can now sync with this session.`);
    } catch (err) {
      addToast("error", "Approval failed", extractErrorMessage(err));
    } finally {
      setApprovingId(null);
    }
  };

  const handleGlobalReject = async (pendingId: string, deviceName: string) => {
    setApprovingId(pendingId);
    try {
      const updated = await api.rejectMobilePairing(pendingId);
      setMobileSession(updated);
      addToast("warning", "Pairing rejected", `Blocked pairing attempt from ${deviceName}.`);
    } catch (err) {
      addToast("error", "Rejection failed", extractErrorMessage(err));
    } finally {
      setApprovingId(null);
    }
  };

  useEffect(() => {
    if (!notifOpen) return;
    const onDocClick = (e: MouseEvent) => {
      if (notifRef.current && !notifRef.current.contains(e.target as Node)) {
        setNotifOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setNotifOpen(false);
    };
    document.addEventListener("mousedown", onDocClick);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onDocClick);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [notifOpen]);

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-surface-canvas text-ink-primary">
      {/* Left Command Rail */}
      <aside className="flex w-[232px] shrink-0 flex-col border-r border-line-sidebar bg-surface-sidebar text-ink-sidebar">
        {/* Agency Brand */}
        <div className="flex items-center gap-3 border-b border-line-sidebar px-4 py-4">
          <div
            className="squircle-mid flex h-9 w-9 shrink-0 items-center justify-center border border-line-sidebar"
            style={{
              backgroundColor: "var(--sidebar-active-bg)",
              color: "var(--sidebar-active-bar)",
            }}
          >
            <Shield className="h-[18px] w-[18px]" />
          </div>
          <div className="min-w-0">
            <div className="text-[10px] font-semibold uppercase tracking-[0.1em] text-ink-sidebar-muted">
              Armory Tracker
            </div>
            <div className="truncate text-sm font-semibold leading-tight tracking-tight text-ink-sidebar-active">
              {systemStatus?.agency_name || "Armory Tracker"}
            </div>
          </div>
        </div>

        {/* Navigation Sections (Miller's Law: 3 clear functional groups) */}
        <nav className="flex-1 space-y-4 overflow-y-auto px-2.5 py-3.5" aria-label="Primary navigation">
          {NAV_GROUPS.map((grp) => (
            <div key={grp.title}>
              <div className="mb-1.5 px-2.5 text-[10px] font-semibold uppercase tracking-[0.09em] text-ink-sidebar-muted">
                {grp.title}
              </div>
              <div className="space-y-0.5">
                {grp.items.map((item) => {
                  const Icon = item.icon;
                  const active = activeView === item.id;
                  return (
                    <button
                      key={item.id}
                      aria-current={active ? "page" : undefined}
                      title={item.subtitle}
                      type="button"
                      onClick={() => setActiveView(item.id)}
                      style={
                        active
                          ? {
                              backgroundColor: "var(--sidebar-active-bg)",
                              boxShadow: "var(--bevel-top)",
                            }
                          : undefined
                      }
                      className={`squircle-inner relative flex w-full items-center gap-2.5 px-2.5 py-2 text-left text-[13px] transition-all duration-150 ease-out-expo active:scale-[0.98] ${
                        active
                          ? "font-semibold text-ink-sidebar-active"
                          : "font-medium text-ink-sidebar hover:bg-white/[0.06] hover:text-ink-sidebar-active"
                      }`}
                    >
                      {active && (
                        <span
                          aria-hidden="true"
                          className="absolute bottom-1.5 left-0 top-1.5 w-[2.5px] rounded-full"
                          style={{ backgroundColor: "var(--sidebar-active-bar)" }}
                        />
                      )}
                      <Icon className="h-4 w-4 shrink-0 opacity-85" />
                      <span className="min-w-0 flex-1 truncate">{item.label}</span>
                      {item.id === "sync" && (mobileSession?.active || lanServerInfo?.running) && (
                        <span
                          className="inline-flex h-2 w-2 shrink-0 rounded-full bg-signal-ok-dot ring-2 ring-signal-ok-dot/30"
                          title={
                            mobileSession?.active
                              ? "Mobile Inventory Session Active"
                              : "LAN Sync Server Running"
                          }
                        />
                      )}
                    </button>
                  );
                })}
              </div>
            </div>
          ))}
        </nav>

        {/* Bottom Operator Card */}
        <div className="border-t border-line-sidebar bg-black/15 px-3.5 py-3">
          <div className="flex items-center justify-between gap-2">
            <div className="min-w-0">
              <div className="truncate text-[13px] font-semibold text-ink-sidebar-active">
                {currentUser ? `${currentUser.first_name} ${currentUser.last_name}` : "Signed Out"}
              </div>
              <div className="truncate text-[11px] text-ink-sidebar-muted">
                {formatRole(currentUser?.role)}
              </div>
            </div>
            <button
              type="button"
              onClick={handleLogout}
              className="squircle-inner inline-flex items-center gap-1.5 border border-line-sidebar px-2.5 py-1.5 text-xs font-semibold text-ink-sidebar transition-all duration-150 ease-out-expo hover:bg-white/[0.08] hover:text-ink-sidebar-active active:scale-[0.97]"
              title="Lock workstation and sign out"
            >
              <LogOut className="h-3.5 w-3.5" />
              Lock
            </button>
          </div>
        </div>
      </aside>

      {/* Main Workspace Column */}
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {/* Top Utility Bar */}
        <header className="flex h-[58px] shrink-0 items-center justify-between gap-4 border-b border-line-subtle bg-surface-topbar px-6">
          <div className="flex items-center gap-2.5">
            <Tooltip label="Scan barcode, QR, or enter serial" shortcut="Ctrl K">
              <button
                type="button"
                onClick={() => openQuickScan(null)}
                className="btn-secondary btn-sm py-1.5"
              >
                <QrCode className="h-4 w-4 text-ink-secondary" />
                <span>Scan or enter code</span>
                <kbd className="ml-1 hidden rounded border border-line-subtle bg-surface-sunken px-1.5 py-0.5 font-mono text-[10px] font-medium text-ink-muted sm:inline">
                  Ctrl K
                </kbd>
              </button>
            </Tooltip>

            {mobileSession?.active && (
              <button
                type="button"
                onClick={() => setActiveView("sync")}
                className={`inline-flex items-center gap-2 rounded-full border px-3 py-1 text-xs font-semibold tabular-nums transition-all duration-150 active:scale-[0.97] ${
                  mobileMinutesLeft <= 10
                    ? "border-signal-warn-border bg-signal-warn-bg text-signal-warn-text"
                    : "border-accent-soft-border bg-accent-soft text-accent-text"
                }`}
                title="Manage active mobile session or revoke devices"
              >
                <span
                  className={`h-1.5 w-1.5 rounded-full ${
                    mobileMinutesLeft <= 10 ? "bg-signal-warn-text" : "bg-signal-ok-dot"
                  }`}
                />
                <Smartphone className="h-3.5 w-3.5" />
                Mobile · {mobileMinutesLeft} min
              </button>
            )}
          </div>

          <div className="flex items-center gap-2">
            {/* Notification Bell (Origin-aware Popover) */}
            <div ref={notifRef} className="relative">
              <Tooltip label="Armory alerts & reminders">
                <button
                  type="button"
                  onClick={() => setNotifOpen((o) => !o)}
                  className="btn-secondary btn-sm relative py-1.5"
                  aria-label="Open notifications"
                  aria-expanded={notifOpen}
                >
                  <Bell className="h-4 w-4 text-ink-secondary" />
                  <span className="hidden text-xs font-medium sm:inline">Alerts</span>
                  {unreadNotificationCount > 0 && (
                    <span className="flex h-[19px] min-w-[19px] items-center justify-center rounded-full border border-signal-danger-border bg-signal-danger-bg px-1 font-mono text-[11px] font-bold tabular-nums text-signal-danger-text">
                      {unreadNotificationCount}
                    </span>
                  )}
                </button>
              </Tooltip>

              {notifOpen && (
                <div
                  className="animate-popover-in squircle-outer absolute right-0 z-50 mt-2 w-96 origin-top-right overflow-hidden border border-line-strong bg-surface-elevated"
                  style={{ boxShadow: "var(--shadow-popover)" }}
                >
                  <div className="flex items-center justify-between border-b border-line-subtle bg-surface-sunken px-4 py-3">
                    <span className="text-sm font-semibold text-ink-primary">
                      Armory alerts
                    </span>
                    <button
                      type="button"
                      onClick={() => {
                        setNotifOpen(false);
                        setActiveView("maintenance");
                      }}
                      className="text-xs font-semibold text-accent-text hover:underline"
                    >
                      Open inbox
                    </button>
                  </div>
                  <div className="max-h-96 divide-y divide-line-subtle overflow-y-auto">
                    {notifications.length === 0 ? (
                      <div className="p-6 text-center text-xs text-ink-muted">
                        All clear — no active armory alerts.
                      </div>
                    ) : (
                      notifications.slice(0, 15).map((n) => (
                        <div
                          key={n.id}
                          className={`flex items-start justify-between gap-2.5 p-3.5 transition-colors ${
                            n.read ? "opacity-65" : "bg-signal-warn-bg/50"
                          }`}
                        >
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-2">
                              <span
                                className={`h-2 w-2 shrink-0 rounded-full ${
                                  n.severity === "critical"
                                    ? "bg-signal-danger-text"
                                    : n.severity === "warning"
                                    ? "bg-signal-warn-text"
                                    : "bg-ink-muted"
                                }`}
                              />
                              <span className="truncate text-xs font-semibold text-ink-primary">
                                {n.title}
                              </span>
                            </div>
                            <p className="mt-0.5 text-xs leading-relaxed text-ink-secondary">
                              {n.message}
                            </p>
                            <div className="mt-1 font-mono text-[11px] text-ink-muted">
                              {formatDateTime(n.created_at)}
                            </div>
                          </div>
                          {!n.read && (
                            <button
                              type="button"
                              onClick={() => markNotificationRead(n.id)}
                              className="btn-ghost p-1.5"
                              title="Mark read"
                            >
                              <CheckCheck className="h-4 w-4" />
                            </button>
                          )}
                        </div>
                      ))
                    )}
                  </div>
                </div>
              )}
            </div>

            {/* Light/Dark Theme Toggle */}
            <Tooltip label={`Switch to ${theme === "light" ? "dark" : "light"} mode`}>
              <button
                type="button"
                onClick={toggleTheme}
                className="btn-secondary btn-sm py-1.5"
                aria-label="Switch light or dark theme"
              >
                {theme === "light" ? (
                  <Moon className="h-4 w-4 text-ink-secondary" />
                ) : (
                  <Sun className="h-4 w-4 text-ink-secondary" />
                )}
                <span className="hidden text-xs font-medium md:inline">
                  {theme === "light" ? "Dark" : "Light"}
                </span>
              </button>
            </Tooltip>
          </div>
        </header>

        {/* Scrollable View Canvas */}
        <main key={activeView} className="animate-view-in flex-1 overflow-y-auto p-5 xl:p-6">
          {children}
        </main>
      </div>

      {/* Global Visual Pairing Approval Modal */}
      {firstPendingDevice && (
        <div
          className="animate-scrim-in fixed inset-0 z-[70] flex items-center justify-center p-4 backdrop-blur-[1px]"
          style={{ backgroundColor: "var(--surface-scrim)" }}
          role="dialog"
          aria-modal="true"
          aria-label="Approve Mobile Device Pairing"
        >
          <div
            className="animate-modal-in squircle-outer w-full max-w-lg overflow-hidden border border-line-strong bg-surface-elevated"
            style={{ boxShadow: "var(--shadow-modal)" }}
          >
            <div className="flex items-center gap-3 border-b border-line-sidebar bg-surface-sidebar px-6 py-4 text-ink-sidebar-active">
              <div
                className="squircle-mid flex h-10 w-10 shrink-0 items-center justify-center border border-accent-soft-border bg-accent-soft text-accent-text"
              >
                <ShieldAlert className="h-5 w-5" />
              </div>
              <div>
                <div className="text-[10px] font-semibold uppercase tracking-[0.1em] text-ink-sidebar-muted">
                  Mobile pairing request
                </div>
                <h2 className="text-lg font-semibold">Connect this device?</h2>
              </div>
            </div>

            <div className="space-y-5 p-6">
              <p className="text-sm leading-relaxed text-ink-secondary">
                Confirm this <strong className="text-ink-primary">6-digit code</strong> matches the code on your phone or tablet before approving:
              </p>

              {/* High-Contrast 6-Digit SAS Verification Code */}
              <div className="squircle-mid border border-accent-soft-border bg-accent-soft py-5 text-center">
                <div className="kicker">6-digit verification code</div>
                <div className="mt-1.5 font-mono text-5xl font-semibold tracking-[0.22em] tabular-nums text-accent-text">
                  {firstPendingDevice.verification_code}
                </div>
              </div>

              <div className="squircle-mid grid grid-cols-2 gap-3 border border-line-subtle bg-surface-sunken p-3.5 text-xs">
                <div>
                  <div className="kicker">Device</div>
                  <div className="mt-0.5 font-semibold text-ink-primary">
                    {firstPendingDevice.device_name}
                  </div>
                </div>
                <div>
                  <div className="kicker">Remote IP</div>
                  <div className="mt-0.5 font-mono font-semibold text-ink-primary">
                    {firstPendingDevice.remote_ip}
                  </div>
                </div>
                <div className="col-span-2">
                  <div className="kicker">Browser</div>
                  <div className="mt-0.5 truncate font-mono text-xs text-ink-secondary">
                    {firstPendingDevice.user_agent}
                  </div>
                </div>
              </div>

              <div className="grid grid-cols-2 gap-3 pt-1">
                <button
                  type="button"
                  disabled={approvingId === firstPendingDevice.pending_id}
                  onClick={() =>
                    handleGlobalReject(
                      firstPendingDevice.pending_id,
                      firstPendingDevice.device_name
                    )
                  }
                  className="btn-danger py-2.5 text-sm"
                >
                  <XCircle className="h-4 w-4" />
                  Reject
                </button>
                <button
                  type="button"
                  disabled={approvingId === firstPendingDevice.pending_id}
                  onClick={() =>
                    handleGlobalApprove(
                      firstPendingDevice.pending_id,
                      firstPendingDevice.device_name
                    )
                  }
                  className="btn-primary py-2.5 text-sm"
                >
                  {approvingId === firstPendingDevice.pending_id ? (
                    <Loader2 className="h-4 w-4 animate-spin" />
                  ) : (
                    <CheckCircle2 className="h-4 w-4" />
                  )}
                  Approve device
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
