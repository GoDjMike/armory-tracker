import React from "react";
import { Loader2, Shield } from "lucide-react";
import { AppProvider, useApp } from "./context/AppContext";
import { useBarcodeScanner } from "./hooks/useBarcodeScanner";
import { AdminSettingsView } from "./components/admin/AdminSettingsView";
import { SitesManagerView } from "./components/admin/SitesManagerView";
import { SyncNetworkView } from "./components/admin/SyncNetworkView";
import { AmmoVaultView } from "./components/ammo/AmmoVaultView";
import { AssetDetailDrawer } from "./components/assets/AssetDetailDrawer";
import { InventoryView } from "./components/assets/InventoryView";
import { QuickScanModal } from "./components/assets/QuickScanModal";
import { AuditLedgerView } from "./components/audit/AuditLedgerView";
import { LoginScreen } from "./components/auth/LoginScreen";
import { ToastContainer } from "./components/common/ToastContainer";
import { CustodyDeskView } from "./components/custody/CustodyDeskView";
import { DashboardView } from "./components/dashboard/DashboardView";
import { AppShell } from "./components/layout/AppShell";
import { MaintenanceView } from "./components/maintenance/MaintenanceView";
import { OnboardingWizard } from "./components/onboarding/OnboardingWizard";
import { ArmorerBenchView } from "./components/repairs/ArmorerBenchView";
import { ReportsView } from "./components/reports/ReportsView";
import { TransfersView } from "./components/transfers/TransfersView";
import { TooltipProvider } from "./components/ui/Tooltip";

const MainRouter: React.FC = () => {
  const {
    loadingStatus,
    systemStatus,
    currentUser,
    activeView,
    openQuickScan,
  } = useApp();

  // Global USB HID barcode / QR scanner active whenever signed in
  useBarcodeScanner({
    enabled: Boolean(systemStatus?.initialized && currentUser),
    onScan: (code) => {
      openQuickScan(code);
    },
  });

  if (loadingStatus) {
    return (
      <div className="flex min-h-screen flex-col items-center justify-center bg-surface-canvas text-ink-primary">
        <div className="squircle-outer flex h-14 w-14 items-center justify-center border border-line-sidebar bg-surface-sidebar text-[#97B89A] shadow-sm">
          <Shield className="h-7 w-7" />
        </div>
        <div className="mt-4 flex items-center gap-2 text-sm font-semibold text-ink-secondary">
          <Loader2 className="h-4 w-4 animate-spin text-accent-text" />
          Opening Armory Tracker vault…
        </div>
      </div>
    );
  }

  if (!systemStatus || !systemStatus.initialized) {
    return <OnboardingWizard />;
  }

  if (!currentUser) {
    return <LoginScreen />;
  }

  const renderView = () => {
    switch (activeView) {
      case "dashboard":
        return <DashboardView />;
      case "inventory":
        return <InventoryView />;
      case "custody":
        return <CustodyDeskView />;
      case "armorer":
        return <ArmorerBenchView />;
      case "transfers":
        return <TransfersView />;
      case "sites":
        return <SitesManagerView />;
      case "maintenance":
        return <MaintenanceView />;
      case "ammo":
        return <AmmoVaultView />;
      case "reports":
        return <ReportsView />;
      case "audit":
        return <AuditLedgerView />;
      case "sync":
        return <SyncNetworkView />;
      case "admin":
        return <AdminSettingsView />;
      default:
        return <DashboardView />;
    }
  };

  return (
    <AppShell>
      {renderView()}
      <QuickScanModal />
      <AssetDetailDrawer />
    </AppShell>
  );
};

export const App: React.FC = () => {
  return (
    <AppProvider>
      <TooltipProvider>
        <MainRouter />
        <ToastContainer />
      </TooltipProvider>
    </AppProvider>
  );
};

export default App;
