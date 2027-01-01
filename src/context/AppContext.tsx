import React, {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { api, extractErrorMessage, sendDesktopNotification } from "../lib/api";
import { reconcilePeers } from "../peer/desktop";
import type {
  AssetGroupDto,
  AssetPatternDto,
  BomBlueprintDto,
  CaliberDto,
  LanServerInfoDto,
  ManufacturerDto,
  MobileSessionStatusDto,
  NotificationDto,
  SiteDto,
  SystemStatus,
  UserDto,
} from "../types/models";

export type NavView =
  | "dashboard"
  | "inventory"
  | "custody"
  | "armorer"
  | "transfers"
  | "sites"
  | "maintenance"
  | "ammo"
  | "reports"
  | "audit"
  | "sync"
  | "admin";

export interface InventoryDrilldownFilter {
  siteId?: string | null;
  status?: string | null;
  category?: string | null;
  search?: string | null;
}

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface ToastMessage {
  id: string;
  type: "success" | "error" | "warning" | "info";
  title: string;
  message?: string;
  action?: ToastAction;
}

interface AppContextValue {
  loadingStatus: boolean;
  systemStatus: SystemStatus | null;
  currentUser: UserDto | null;
  sites: SiteDto[];
  users: UserDto[];
  calibers: CaliberDto[];
  manufacturers: ManufacturerDto[];
  blueprints: BomBlueprintDto[];
  assetGroups: AssetGroupDto[];
  assetPatterns: AssetPatternDto[];
  lanServerInfo: LanServerInfoDto | null;
  refreshLanServerInfo: () => Promise<LanServerInfoDto | null>;
  mobileSession: MobileSessionStatusDto | null;
  setMobileSession: React.Dispatch<React.SetStateAction<MobileSessionStatusDto | null>>;
  refreshMobileSession: () => Promise<MobileSessionStatusDto | null>;
  notifications: NotificationDto[];
  unreadNotificationCount: number;
  activeView: NavView;
  setActiveView: (view: NavView) => void;
  navigateToInventory: (filter?: InventoryDrilldownFilter) => void;
  inventoryFilterPreset: InventoryDrilldownFilter | null;
  clearInventoryFilterPreset: () => void;
  // Pre-selected asset IDs when jumping from Inventory Bulk Actions -> Custody / Transfers / Armorer
  stagedAssetIds: string[];
  stagedActionMode: "checkout" | "checkin" | "transfer" | "bulk_repair" | null;
  stageAssetsForView: (
    view: NavView,
    assetIds: string[],
    mode: "checkout" | "checkin" | "transfer" | "bulk_repair"
  ) => void;
  clearStagedAssets: () => void;
  // Drawer & quick scan
  drawerAssetId: string | null;
  drawerInitialTab: "overview" | "bom" | "repairs" | "photos" | "barcode" | "audit";
  openAssetDrawer: (
    assetId: string,
    tab?: "overview" | "bom" | "repairs" | "photos" | "barcode" | "audit"
  ) => void;
  closeAssetDrawer: () => void;
  quickScanOpen: boolean;
  quickScanCode: string | null;
  openQuickScan: (code?: string | null) => void;
  closeQuickScan: () => void;
  // Data refresh triggers
  dataRevision: number;
  bumpDataRevision: () => void;
  refreshSystemStatus: () => Promise<SystemStatus | null>;
  refreshReferenceData: () => Promise<void>;
  refreshNotifications: () => Promise<void>;
  markNotificationRead: (id: string) => Promise<void>;
  handleLoginSuccess: (user: UserDto) => Promise<void>;
  handleLogout: () => Promise<void>;
  // Theme & toasts
  theme: "light" | "dark";
  toggleTheme: () => void;
  toasts: ToastMessage[];
  addToast: (
    type: ToastMessage["type"],
    title: string,
    message?: string,
    action?: ToastAction
  ) => void;
  removeToast: (id: string) => void;
}

const AppContext = createContext<AppContextValue | null>(null);

export const AppProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [loadingStatus, setLoadingStatus] = useState(true);
  const [systemStatus, setSystemStatus] = useState<SystemStatus | null>(null);
  const [sites, setSites] = useState<SiteDto[]>([]);
  const [users, setUsers] = useState<UserDto[]>([]);
  const [calibers, setCalibers] = useState<CaliberDto[]>([]);
  const [manufacturers, setManufacturers] = useState<ManufacturerDto[]>([]);
  const [blueprints, setBlueprints] = useState<BomBlueprintDto[]>([]);
  const [assetGroups, setAssetGroups] = useState<AssetGroupDto[]>([]);
  const [assetPatterns, setAssetPatterns] = useState<AssetPatternDto[]>([]);
  const [lanServerInfo, setLanServerInfo] = useState<LanServerInfoDto | null>(null);
  const [mobileSession, setMobileSession] = useState<MobileSessionStatusDto | null>(null);
  const [notifications, setNotifications] = useState<NotificationDto[]>([]);
  const [activeView, setActiveView] = useState<NavView>("dashboard");
  const [inventoryFilterPreset, setInventoryFilterPreset] =
    useState<InventoryDrilldownFilter | null>(null);
  const [stagedAssetIds, setStagedAssetIds] = useState<string[]>([]);
  const [stagedActionMode, setStagedActionMode] = useState<
    "checkout" | "checkin" | "transfer" | "bulk_repair" | null
  >(null);
  const [drawerAssetId, setDrawerAssetId] = useState<string | null>(null);
  const [drawerInitialTab, setDrawerInitialTab] = useState<
    "overview" | "bom" | "repairs" | "photos" | "barcode" | "audit"
  >("overview");
  const [quickScanOpen, setQuickScanOpen] = useState(false);
  const [quickScanCode, setQuickScanCode] = useState<string | null>(null);
  const [dataRevision, setDataRevision] = useState(0);
  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const [theme, setTheme] = useState<"light" | "dark">(() => {
    try {
      const saved = localStorage.getItem("mo_armory_theme");
      return saved === "dark" ? "dark" : "light";
    } catch {
      return "light";
    }
  });

  const seenNotifIdsRef = useRef<Set<string>>(new Set());
  const toastTimersRef = useRef<Map<string, number>>(new Map());

  const addToast = useCallback(
    (
      type: ToastMessage["type"],
      title: string,
      message?: string,
      action?: ToastAction
    ) => {
      const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      setToasts((prev) => [...prev.slice(-4), { id, type, title, message, action }]);
      const duration = action ? 7500 : type === "error" ? 7000 : 4500;
      const timer = window.setTimeout(() => {
        setToasts((prev) => prev.filter((t) => t.id !== id));
        toastTimersRef.current.delete(id);
      }, duration);
      toastTimersRef.current.set(id, timer);
    },
    []
  );

  const removeToast = useCallback((id: string) => {
    const timer = toastTimersRef.current.get(id);
    if (timer !== undefined) {
      window.clearTimeout(timer);
      toastTimersRef.current.delete(id);
    }
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  // Clean up toast timers on unmount
  useEffect(() => {
    const map = toastTimersRef.current;
    return () => {
      map.forEach((timer) => window.clearTimeout(timer));
      map.clear();
    };
  }, []);

  // Sync dark mode class on <html>
  useEffect(() => {
    const root = document.documentElement;
    if (theme === "dark") {
      root.classList.add("dark");
    } else {
      root.classList.remove("dark");
    }
    try {
      localStorage.setItem("mo_armory_theme", theme);
    } catch {
      // ignore
    }
  }, [theme]);

  const toggleTheme = useCallback(() => {
    setTheme((prev) => (prev === "light" ? "dark" : "light"));
  }, []);

  const bumpDataRevision = useCallback(() => {
    setDataRevision((r) => r + 1);
  }, []);

  const refreshSystemStatus = useCallback(async () => {
    try {
      const status = await api.getSystemStatus();
      setSystemStatus(status);
      return status;
    } catch (err) {
      addToast("error", "Could not connect to local armory database", extractErrorMessage(err));
      return null;
    } finally {
      setLoadingStatus(false);
    }
  }, [addToast]);

  const refreshNotifications = useCallback(async () => {
    try {
      const list = await api.listNotifications(false);
      setNotifications(list);
      for (const n of list) {
        if (!n.read && !seenNotifIdsRef.current.has(n.id)) {
          seenNotifIdsRef.current.add(n.id);
          if (n.severity === "critical" || n.severity === "warning") {
            void sendDesktopNotification(`Armory Tracker Alert: ${n.title}`, n.message);
          }
        }
      }
    } catch {
      // Quietly ignore if logged out
    }
  }, []);

  const refreshLanServerInfo = useCallback(async () => {
    try {
      const info = await api.getLanServerInfo();
      setLanServerInfo(info);
      return info;
    } catch {
      return null;
    }
  }, []);

  const refreshMobileSession = useCallback(async () => {
    try {
      const st = await api.getMobileSessionStatus();
      setMobileSession(st);
      return st;
    } catch {
      return null;
    }
  }, []);

  const refreshReferenceData = useCallback(async () => {
    try {
      const [s, u, c, m, b, g, p, lan, mobSess] = await Promise.all([
        api.listSites(),
        api.listUsers().catch(() => [] as UserDto[]),
        api.listCalibers(),
        api.listManufacturers(),
        api.listBomBlueprints(),
        api.listAssetGroups(null).catch(() => [] as AssetGroupDto[]),
        api.listAssetPatterns(null, null).catch(() => [] as AssetPatternDto[]),
        api.getLanServerInfo().catch(() => null),
        api.getMobileSessionStatus().catch(() => null),
      ]);
      setSites(s);
      setUsers(u);
      setCalibers(c);
      setManufacturers(m);
      setBlueprints(b);
      setAssetGroups(g);
      setAssetPatterns(p);
      if (lan) setLanServerInfo(lan);
      if (mobSess) setMobileSession(mobSess);
    } catch (err) {
      addToast("error", "Failed to load armory catalogs", extractErrorMessage(err));
    }
  }, [addToast]);

  // Initial status fetch
  useEffect(() => {
    let active = true;
    (async () => {
      const st = await refreshSystemStatus();
      if (active && st?.initialized && st.current_user) {
        await Promise.all([refreshReferenceData(), refreshNotifications()]);
      }
    })();
    return () => {
      active = false;
    };
  }, [refreshSystemStatus, refreshReferenceData, refreshNotifications]);

  // Poll notifications every 60s while logged in (cleaned up on unmount / logout)
  const currentUser = systemStatus?.current_user ?? null;
  useEffect(() => {
    if (!currentUser) return;
    const id = window.setInterval(() => {
      void refreshNotifications();
    }, 60_000);
    return () => {
      window.clearInterval(id);
    };
  }, [currentUser, refreshNotifications]);

  // Poll mobile session status every 3s ONLY when a mobile session is active (strict cleanup!)
  const isMobileSessionActive = Boolean(currentUser && mobileSession?.active);
  useEffect(() => {
    reconcilePeers(isMobileSessionActive ? mobileSession?.paired_devices ?? [] : []);
  }, [isMobileSessionActive, mobileSession]);
  useEffect(() => () => reconcilePeers([]), []);
  useEffect(() => {
    if (!isMobileSessionActive) return;
    const id = window.setInterval(() => {
      void refreshMobileSession();
    }, 3000);
    return () => {
      window.clearInterval(id);
    };
  }, [isMobileSessionActive, refreshMobileSession]);

  const markNotificationRead = useCallback(async (id: string) => {
    try {
      await api.markNotificationRead(id);
      setNotifications((prev) =>
        prev.map((n) => (n.id === id ? { ...n, read: true } : n))
      );
    } catch {
      // ignore
    }
  }, []);

  const handleLoginSuccess = useCallback(
    async (user: UserDto) => {
      setSystemStatus((prev) => (prev ? { ...prev, current_user: user } : prev));
      await refreshSystemStatus();
      await Promise.all([refreshReferenceData(), refreshNotifications()]);
      setActiveView("dashboard");
      addToast("success", `Welcome back, ${user.first_name} ${user.last_name}`);
    },
    [refreshSystemStatus, refreshReferenceData, refreshNotifications, addToast]
  );

  const handleLogout = useCallback(async () => {
    try {
      await api.logout();
    } catch {
      // ignore
    }
    setDrawerAssetId(null);
    setQuickScanOpen(false);
    setNotifications([]);
    seenNotifIdsRef.current.clear();
    await refreshSystemStatus();
    addToast("info", "Signed Out", "Your armory session has been locked.");
  }, [refreshSystemStatus, addToast]);

  const navigateToInventory = useCallback((filter?: InventoryDrilldownFilter) => {
    setInventoryFilterPreset(filter ?? null);
    setActiveView("inventory");
  }, []);

  const clearInventoryFilterPreset = useCallback(() => {
    setInventoryFilterPreset(null);
  }, []);

  const stageAssetsForView = useCallback(
    (
      view: NavView,
      assetIds: string[],
      mode: "checkout" | "checkin" | "transfer" | "bulk_repair"
    ) => {
      setStagedAssetIds(assetIds);
      setStagedActionMode(mode);
      setActiveView(view);
    },
    []
  );

  const clearStagedAssets = useCallback(() => {
    setStagedAssetIds([]);
    setStagedActionMode(null);
  }, []);

  const openAssetDrawer = useCallback(
    (
      assetId: string,
      tab: "overview" | "bom" | "repairs" | "photos" | "barcode" | "audit" = "overview"
    ) => {
      setDrawerInitialTab(tab);
      setDrawerAssetId(assetId);
    },
    []
  );

  const closeAssetDrawer = useCallback(() => {
    setDrawerAssetId(null);
  }, []);

  const openQuickScan = useCallback((code: string | null = null) => {
    setQuickScanCode(code);
    setQuickScanOpen(true);
  }, []);

  const closeQuickScan = useCallback(() => {
    setQuickScanOpen(false);
    setQuickScanCode(null);
  }, []);

  const unreadNotificationCount = useMemo(
    () => notifications.filter((n) => !n.read).length,
    [notifications]
  );

  const value = useMemo<AppContextValue>(
    () => ({
      loadingStatus,
      systemStatus,
      currentUser,
      sites,
      users,
      calibers,
      manufacturers,
      blueprints,
      assetGroups,
      assetPatterns,
      lanServerInfo,
      refreshLanServerInfo,
      mobileSession,
      setMobileSession,
      refreshMobileSession,
      notifications,
      unreadNotificationCount,
      activeView,
      setActiveView,
      navigateToInventory,
      inventoryFilterPreset,
      clearInventoryFilterPreset,
      stagedAssetIds,
      stagedActionMode,
      stageAssetsForView,
      clearStagedAssets,
      drawerAssetId,
      drawerInitialTab,
      openAssetDrawer,
      closeAssetDrawer,
      quickScanOpen,
      quickScanCode,
      openQuickScan,
      closeQuickScan,
      dataRevision,
      bumpDataRevision,
      refreshSystemStatus,
      refreshReferenceData,
      refreshNotifications,
      markNotificationRead,
      handleLoginSuccess,
      handleLogout,
      theme,
      toggleTheme,
      toasts,
      addToast,
      removeToast,
    }),
    [
      loadingStatus,
      systemStatus,
      currentUser,
      sites,
      users,
      calibers,
      manufacturers,
      blueprints,
      assetGroups,
      assetPatterns,
      lanServerInfo,
      refreshLanServerInfo,
      mobileSession,
      setMobileSession,
      refreshMobileSession,
      notifications,
      unreadNotificationCount,
      activeView,
      navigateToInventory,
      inventoryFilterPreset,
      clearInventoryFilterPreset,
      stagedAssetIds,
      stagedActionMode,
      stageAssetsForView,
      clearStagedAssets,
      drawerAssetId,
      drawerInitialTab,
      openAssetDrawer,
      closeAssetDrawer,
      quickScanOpen,
      quickScanCode,
      openQuickScan,
      closeQuickScan,
      dataRevision,
      bumpDataRevision,
      refreshSystemStatus,
      refreshReferenceData,
      refreshNotifications,
      markNotificationRead,
      handleLoginSuccess,
      handleLogout,
      theme,
      toggleTheme,
      toasts,
      addToast,
      removeToast,
    ]
  );

  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
};

export function useApp(): AppContextValue {
  const ctx = useContext(AppContext);
  if (!ctx) throw new Error("useApp must be used inside AppProvider");
  return ctx;
}
