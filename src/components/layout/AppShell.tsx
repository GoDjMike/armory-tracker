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
      { id: "sync", label: "Mobile & sync", subtitle: "iPad QR & PC mesh sync", icon: Smartphone },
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

  const handleGlobalApprove = async (pendingId: string, deviceName: string) => {
    setApprovingId(pendingId);
    try {
      const updated = await api.approveMobilePairing(pendingId);
      setMobileSession(updated);
      addToast("success", "Mobile Device Approved", `${deviceName} has been approved for this session.`);
    } catch (err) {
      addToast("error", "Approval Failed", extractErrorMessage(err));
    } finally {
      setApprovingId(null);
    }
  };

  const handleGlobalReject = async (pendingId: string, deviceName: string) => {
    setApprovingId(pendingId);
    try {
      const updated = await api.rejectMobilePairing(pendingId);
      setMobileSession(updated);
      addToast("warning", "Pairing Rejected", `Blocked pairing attempt from ${deviceName}.`);
    } catch (err) {
      addToast("error", "Rejection Failed", extractErrorMessage(err));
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
    document.addEventListener("mousedown", onDocClick);
    return () => document.removeEventListener("mousedown", onDocClick);
  }, [notifOpen]);

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
      {/* Left Navigation Sidebar */}
      <aside className="flex w-56 shrink-0 flex-col border-r border-slate-200 bg-mo-navy text-white dark:border-slate-800 dark:bg-slate-950">
        {/* Agency Brand */}
        <div className="flex items-center gap-3 border-b border-white/10 px-4 py-4">
          <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-white/10 text-teal-200">
            <Shield className="h-6 w-6" />
          </div>
          <div className="min-w-0">
            <div className="text-xs font-medium text-slate-300">
              Armory Tracker
            </div>
            <div className="truncate text-sm font-semibold leading-tight text-white">
              {systemStatus?.agency_name || "Asset Tracker"}
            </div>
          </div>
        </div>

        {/* Navigation Sections */}
        <nav className="flex-1 space-y-3 overflow-y-auto px-3 py-3">
          {NAV_GROUPS.map((grp) => (
            <div key={grp.title}>
              <div className="mb-1 px-3 text-xs font-medium text-slate-400">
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
                      className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left transition ${
                        active
                          ? "bg-white/15 text-white font-semibold"
                          : "text-slate-200 hover:bg-white/10 hover:text-white"
                      }`}
                    >
                      <Icon className="h-4 w-4 shrink-0" />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5 truncate text-sm leading-tight">
                          <span className="truncate">{item.label}</span>
                          {item.id === "sync" && (mobileSession?.active || lanServerInfo?.running) && (
                            <span
                              className="inline-flex h-2 w-2 shrink-0 rounded-full bg-emerald-400 ring-2 ring-emerald-400/40"
                              title={
                                mobileSession?.active
                                  ? "Mobile Inventory Session Active"
                                  : "LAN Sync Server Running"
                              }
                            />
                          )}
                        </div>
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>
          ))}
        </nav>

        {/* Bottom User Card */}
        <div className="border-t border-white/10 bg-black/10 p-3 dark:bg-slate-900/80">
          <div className="flex items-center justify-between gap-2">
            <div className="min-w-0">
              <div className="truncate text-sm font-semibold text-white">
                {currentUser ? `${currentUser.first_name} ${currentUser.last_name}` : "Signed Out"}
              </div>
              <div className="truncate text-xs text-mo-gold-light">
                {formatRole(currentUser?.role)}
              </div>
            </div>
            <button
              type="button"
              onClick={handleLogout}
              className="inline-flex items-center gap-1 rounded-lg border border-white/15 px-2.5 py-1.5 text-xs font-semibold text-slate-200 transition hover:bg-white/10 hover:text-white"
              title="Lock workstation and sign out"
            >
              <LogOut className="h-3.5 w-3.5" />
              Lock
            </button>
          </div>
        </div>
      </aside>

      {/* Main Content Area */}
      <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
        {/* Top Utility Bar */}
        <header className="flex h-16 shrink-0 items-center justify-between gap-4 border-b border-slate-200 bg-white px-6 shadow-sm dark:border-slate-800 dark:bg-slate-900">
          <div className="flex items-center gap-3">
            <button
              type="button"
              onClick={() => openQuickScan(null)}
              className="btn-secondary btn-sm py-2"
            >
              <QrCode className="h-4 w-4" />
              Scan or enter code
            </button>

            {mobileSession?.active && (
              <button
                type="button"
                onClick={() => setActiveView("sync")}
                className={`inline-flex items-center gap-2 rounded-full border px-3 py-1.5 text-xs font-semibold transition ${
                  mobileMinutesLeft <= 10
                    ? "border-amber-400 bg-amber-50 text-amber-900 hover:bg-amber-100 dark:border-amber-700 dark:bg-amber-950/60 dark:text-amber-200"
                    : "border-emerald-400 bg-emerald-50 text-emerald-900 hover:bg-emerald-100 dark:border-emerald-700 dark:bg-emerald-950/60 dark:text-emerald-200"
                }`}
                title="Click to manage active mobile session or revoke devices"
              >
                <Smartphone className="h-3.5 w-3.5" />
                Mobile · {mobileMinutesLeft} min
              </button>
            )}
          </div>

          <div className="flex items-center gap-2.5">
            {/* Notification Bell */}
            <div ref={notifRef} className="relative">
              <button
                type="button"
                onClick={() => setNotifOpen((o) => !o)}
                className="btn-secondary relative px-3 py-2"
                aria-label="Open notifications"
              >
                <Bell className="h-4 w-4" />
                <span className="hidden text-xs sm:inline">Alerts</span>
                {unreadNotificationCount > 0 && (
                  <span className="flex h-5 min-w-[20px] items-center justify-center rounded-full bg-red-600 px-1 text-xs font-semibold text-white">
                    {unreadNotificationCount}
                  </span>
                )}
              </button>

              {notifOpen && (
                <div className="absolute right-0 z-50 mt-2 w-96 overflow-hidden rounded-xl border border-slate-200 bg-white shadow-2xl dark:border-slate-700 dark:bg-slate-900">
                  <div className="flex items-center justify-between border-b border-slate-200 bg-slate-50 px-4 py-3 dark:border-slate-800 dark:bg-slate-900">
                    <span className="text-sm font-semibold">Armory Alerts &amp; Reminders</span>
                    <button
                      type="button"
                      onClick={() => {
                        setNotifOpen(false);
                        setActiveView("maintenance");
                      }}
                      className="text-xs font-semibold text-mo-navy hover:underline dark:text-teal-300"
                    >
                      Open Inbox
                    </button>
                  </div>
                  <div className="max-h-96 divide-y divide-slate-100 overflow-y-auto dark:divide-slate-800">
                    {notifications.length === 0 ? (
                      <div className="p-6 text-center text-xs text-slate-500">
                        All clear — no active armory alerts.
                      </div>
                    ) : (
                      notifications.slice(0, 15).map((n) => (
                        <div
                          key={n.id}
                          className={`flex items-start justify-between gap-2 p-3.5 ${
                            n.read ? "opacity-65" : "bg-amber-50/40 dark:bg-amber-950/15"
                          }`}
                        >
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-1.5">
                              <span
                                className={`h-2 w-2 rounded-full ${
                                  n.severity === "critical"
                                    ? "bg-red-600"
                                    : n.severity === "warning"
                                    ? "bg-amber-500"
                                    : "bg-slate-500"
                                }`}
                              />
                              <span className="truncate text-xs font-semibold text-slate-900 dark:text-white">
                                {n.title}
                              </span>
                            </div>
                            <p className="mt-0.5 text-xs text-slate-600 dark:text-slate-300">
                              {n.message}
                            </p>
                            <div className="mt-1 text-xs text-slate-400">
                              {formatDateTime(n.created_at)}
                            </div>
                          </div>
                          {!n.read && (
                            <button
                              type="button"
                              onClick={() => markNotificationRead(n.id)}
                              className="rounded p-1 text-slate-400 hover:bg-slate-200 hover:text-slate-700 dark:hover:bg-slate-800"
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
            <button
              type="button"
              onClick={toggleTheme}
              className="btn-secondary px-3 py-2"
              title="Switch light or dark theme"
            >
              {theme === "light" ? <Moon className="h-4 w-4" /> : <Sun className="h-4 w-4" />}
              <span className="hidden text-xs md:inline">
                {theme === "light" ? "Dark" : "Light"}
              </span>
            </button>
          </div>
        </header>

        {/* Scrollable View Canvas */}
        <main key={activeView} className="flex-1 overflow-y-auto p-5 xl:p-6">{children}</main>
      </div>

      {/* Global Visual Pairing Approval Modal (Appears on top of ANY view!) */}
      {firstPendingDevice && (
        <div
          className="fixed inset-0 z-[70] flex items-center justify-center bg-slate-950/70 p-4 backdrop-blur-sm"
          role="dialog"
          aria-modal="true"
          aria-label="Approve Mobile Device Pairing"
        >
          <div className="w-full max-w-lg overflow-hidden rounded-2xl border-2 border-mo-gold bg-white shadow-2xl dark:bg-slate-900">
            <div className="flex items-center gap-3 bg-mo-navy px-6 py-4 text-white">
              <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-mo-gold text-mo-navy-dark">
                <ShieldAlert className="h-6 w-6" />
              </div>
              <div>
                <div className="text-xs font-semibold text-mo-gold-light">
                  Mobile pairing
                </div>
                <h2 className="text-lg font-semibold">Connect this device?</h2>
              </div>
            </div>

            <div className="space-y-5 p-6">
              <p className="text-sm font-medium text-slate-700 dark:text-slate-300">
                Confirm this <strong>6-digit verification code</strong> matches what is shown on your iPad or phone screen before approving:
              </p>

              {/* Giant High-Contrast 6-Digit SAS Verification Code */}
              <div className="rounded-2xl border-2 border-mo-navy bg-mo-gold-pale py-5 text-center dark:border-mo-gold dark:bg-slate-950">
                <div className="text-xs font-semibold text-slate-500">
                  6-Digit Verification Code
                </div>
                <div className="mt-1 font-mono text-5xl font-semibold tracking-[0.2em] text-mo-navy dark:text-teal-300">
                  {firstPendingDevice.verification_code}
                </div>
              </div>

              <div className="grid grid-cols-2 gap-3 rounded-xl border border-slate-200 bg-slate-50 p-3.5 text-xs dark:border-slate-800 dark:bg-slate-800/40">
                <div>
                  <div className="text-xs font-semibold text-slate-400">Device Name</div>
                  <div className="mt-0.5 font-semibold text-slate-900 dark:text-white">
                    {firstPendingDevice.device_name}
                  </div>
                </div>
                <div>
                  <div className="text-xs font-semibold text-slate-400">Remote IP</div>
                  <div className="mt-0.5 font-mono font-semibold text-slate-900 dark:text-white">
                    {firstPendingDevice.remote_ip}
                  </div>
                </div>
                <div className="col-span-2">
                  <div className="text-xs font-semibold text-slate-400">Browser / User Agent</div>
                  <div className="mt-0.5 truncate font-mono text-xs text-slate-600 dark:text-slate-300">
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
                  className="btn-danger py-3 text-sm"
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
                  className="inline-flex items-center justify-center gap-2 rounded-lg bg-emerald-700 px-4 py-3 text-sm font-semibold text-white shadow-sm transition hover:bg-emerald-800 disabled:opacity-50"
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
