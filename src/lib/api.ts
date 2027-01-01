import { invoke } from "@tauri-apps/api/core";
import { formatSteError } from "./ste";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import type {
  AdjustAmmoRequest,
  AmmoLotDto,
  AssetComponentDto,
  AssetDto,
  AssetGroupDto,
  AssetPatternDto,
  AssetPhotoDto,
  AssetQueryRequest,
  AssetQueryResponse,
  AuditEntryDto,
  AuditVerificationReport,
  BomBlueprintDto,
  BomBlueprintNodeDto,
  BulkRepairUpgradeRequest,
  CaliberDto,
  CheckInRequest,
  CheckOutRequest,
  ComponentActionRequest,
  ComponentHistoryDto,
  CreateAmmoLotRequest,
  CreateAssetRequest,
  CreateMaintenanceScheduleRequest,
  CreateSiteRequest,
  CreateTransferRequest,
  CreateUserRequest,
  CustodyTransactionDto,
  CustomReportConfig,
  DashboardAnalyticsDto,
  EntraConfigDto,
  ExecuteImportRequest,
  ImportResultDto,
  JsonValue,
  LanServerInfoDto,
  MaintenanceScheduleDto,
  MaintenanceTaskDto,
  ManufacturerDto,
  MobileSessionStatusDto,
  NotificationDto,
  OnboardingSetupRequest,
  RepairWorkOrderDto,
  SignTransferRequest,
  SiteDto,
  SiteLocationDto,
  SiteTransferDto,
  SpreadsheetPreview,
  StartMobileSessionRequest,
  SyncConflictDto,
  SyncPeerDto,
  SyncRunSummaryDto,
  SystemStatus,
  UpdateAssetRequest,
  UpdateSiteRequest,
  UpdateUserRequest,
  UploadAssetPhotoRequest,
  UserDto,
} from "../types/models";

/**
 * Generates a unique idempotency key (UUIDv4) for every write operation
 * so double-clicks or retries never duplicate database mutations.
 */
export function newClientOpId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
    const r = (Math.random() * 16) | 0;
    const v = c === "x" ? r : (r & 0x3) | 0x8;
    return v.toString(16);
  });
}

export function isTauriEnv(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

/**
 * Extracts a human-readable plain-English error message from Tauri AppError payloads,
 * normalized to ASD-100 Simplified Technical English (Postel's Law).
 */
export function extractErrorMessage(err: unknown): string {
  if (!err) return formatSteError("");
  if (typeof err === "string") {
    try {
      const parsed = JSON.parse(err);
      if (parsed && typeof parsed.message === "string") return formatSteError(parsed.message);
    } catch {
      return formatSteError(err);
    }
    return formatSteError(err);
  }
  if (typeof err === "object") {
    const obj = err as Record<string, unknown>;
    if (typeof obj.message === "string") return formatSteError(obj.message);
    if (typeof obj.error === "string") return formatSteError(obj.error);
  }
  return formatSteError(String(err));
}

/**
 * File dialog helpers (Windows native open/save dialogs via @tauri-apps/plugin-dialog)
 */
export async function pickSpreadsheetFile(): Promise<string | null> {
  const selected = await open({
    multiple: false,
    title: "Select Existing Inventory Spreadsheet",
    filters: [
      {
        name: "Spreadsheets (.xlsx, .xls, .xlsm, .csv)",
        extensions: ["xlsx", "xls", "xlsm", "csv"],
      },
    ],
  });
  if (Array.isArray(selected)) return selected[0] ?? null;
  return selected;
}

export async function pickExportSavePath(
  defaultName: string,
  format: "xlsx" | "csv" | "pdf" | "json"
): Promise<string | null> {
  const extLabels: Record<string, string> = {
    xlsx: "Excel Workbook (*.xlsx)",
    csv: "Comma-Separated Values (*.csv)",
    pdf: "Official PDF Document (*.pdf)",
    json: "JSON Data File (*.json)",
  };
  return await save({
    title: "Choose Export File Location",
    defaultPath: defaultName.endsWith(`.${format}`) ? defaultName : `${defaultName}.${format}`,
    filters: [{ name: extLabels[format] ?? format.toUpperCase(), extensions: [format] }],
  });
}

/**
 * Sends a Windows 11 native desktop notification via @tauri-apps/plugin-notification
 */
export async function sendDesktopNotification(title: string, body: string): Promise<void> {
  if (!isTauriEnv()) return;
  try {
    let granted = await isPermissionGranted();
    if (!granted) {
      const perm = await requestPermission();
      granted = perm === "granted";
    }
    if (granted) {
      sendNotification({ title, body });
    }
  } catch {
    // Non-fatal if OS notifications are suppressed
  }
}

// ============================================================================
// TYPED TAURI IPC CLIENT
// ============================================================================

export const api = {
  // --- System & Auth ---
  getSystemStatus: () => invoke<SystemStatus>("get_system_status"),
  completeOnboarding: (req: OnboardingSetupRequest) =>
    invoke<SystemStatus>("complete_onboarding", { req }),
  loginLocal: (username: string, password: string) =>
    invoke<UserDto>("login_local", { username, password }),
  loginPin: (username: string, pin: string) =>
    invoke<UserDto>("login_pin", { username, pin }),
  logout: () => invoke<void>("logout"),
  getEntraConfig: () => invoke<EntraConfigDto>("get_entra_config"),
  saveEntraConfig: (cfg: EntraConfigDto) =>
    invoke<EntraConfigDto>("save_entra_config", { cfg }),
  startEntraLogin: () => invoke<UserDto>("start_entra_login"),
  listUsers: () => invoke<UserDto[]>("list_users"),
  createUser: (req: CreateUserRequest) => invoke<UserDto>("create_user", { req }),
  updateUser: (req: UpdateUserRequest) => invoke<UserDto>("update_user", { req }),

  // --- Sites, Locations & Groups ---
  listSites: () => invoke<SiteDto[]>("list_sites"),
  createSite: (req: CreateSiteRequest) => invoke<SiteDto>("create_site", { req }),
  updateSite: (req: UpdateSiteRequest) => invoke<SiteDto>("update_site", { req }),
  listSiteLocations: (siteId: string) =>
    invoke<SiteLocationDto[]>("list_site_locations", { siteId }),
  createSiteLocation: (params: {
    siteId: string;
    parentId: string | null;
    locationType: string;
    name: string;
    code: string;
    capacity: number | null;
  }) => invoke<SiteLocationDto>("create_site_location", params),
  listAssetGroups: (siteId: string | null = null) =>
    invoke<AssetGroupDto[]>("list_asset_groups", { siteId }),
  createAssetGroup: (params: {
    name: string;
    description: string | null;
    siteId: string | null;
    groupType: string;
    filterRuleJson: JsonValue | null;
    assetIds: string[];
  }) => invoke<AssetGroupDto>("create_asset_group", params),

  // --- Catalogs ---
  listCalibers: () => invoke<CaliberDto[]>("list_calibers"),
  listManufacturers: () => invoke<ManufacturerDto[]>("list_manufacturers"),
  addCustomCaliber: (name: string, category: string, aliases: string[] = []) =>
    invoke<CaliberDto>("add_custom_caliber", { name, category, aliases }),
  addCustomManufacturer: (name: string, category: string, country: string | null = "USA") =>
    invoke<ManufacturerDto>("add_custom_manufacturer", { name, category, country }),

  // --- Assets & Custody ---
  queryAssets: (req: AssetQueryRequest) =>
    invoke<AssetQueryResponse>("query_assets", { req }),
  getAsset: (id: string) => invoke<AssetDto>("get_asset", { id }),
  lookupAssetByBarcode: (code: string) =>
    invoke<AssetDto | null>("lookup_asset_by_barcode", { code }),
  createAsset: (req: CreateAssetRequest) => invoke<AssetDto>("create_asset", { req }),
  updateAsset: (req: UpdateAssetRequest) => invoke<AssetDto>("update_asset", { req }),
  retireAsset: (clientOpId: string, id: string, rowVersion: number, reason: string) =>
    invoke<AssetDto>("retire_asset", { clientOpId, id, rowVersion, reason }),
  checkoutAssets: (req: CheckOutRequest) =>
    invoke<CustodyTransactionDto[]>("checkout_assets", { req }),
  checkinAssets: (req: CheckInRequest) =>
    invoke<CustodyTransactionDto[]>("checkin_assets", { req }),
  listCustodyHistory: (assetId: string | null = null, limit: number | null = 100) =>
    invoke<CustodyTransactionDto[]>("list_custody_history", { assetId, limit }),

  // --- BOM & Repairs ---
  listBomBlueprints: () => invoke<BomBlueprintDto[]>("list_bom_blueprints"),
  getBomBlueprintNodes: (blueprintId: string) =>
    invoke<BomBlueprintNodeDto[]>("get_bom_blueprint_nodes", { blueprintId }),
  getAssetBom: (assetId: string, includeHistorical = false) =>
    invoke<AssetComponentDto[]>("get_asset_bom", { assetId, includeHistorical }),
  getAssetBomAtDate: (assetId: string, asOfIso: string) =>
    invoke<AssetComponentDto[]>("get_asset_bom_at_date", { assetId, asOfIso }),
  assignBlueprintToAsset: (clientOpId: string, assetId: string, blueprintId: string) =>
    invoke<AssetComponentDto[]>("assign_blueprint_to_asset", {
      clientOpId,
      assetId,
      blueprintId,
    }),
  performComponentAction: (req: ComponentActionRequest) =>
    invoke<RepairWorkOrderDto>("perform_component_action", { req }),
  getComponentHistory: (assetId: string) =>
    invoke<ComponentHistoryDto[]>("get_component_history", { assetId }),
  listRepairWorkOrders: (assetId: string | null = null, limit: number | null = 100) =>
    invoke<RepairWorkOrderDto[]>("list_repair_work_orders", { assetId, limit }),
  executeBulkRepairUpgrade: (req: BulkRepairUpgradeRequest) =>
    invoke<RepairWorkOrderDto[]>("execute_bulk_repair_upgrade", { req }),

  // --- Transfers ---
  listTransfers: (siteId: string | null = null, status: string | null = null) =>
    invoke<SiteTransferDto[]>("list_transfers", { siteId, status }),
  createTransfer: (req: CreateTransferRequest) =>
    invoke<SiteTransferDto>("create_transfer", { req }),
  signTransfer: (req: SignTransferRequest) =>
    invoke<SiteTransferDto>("sign_transfer", { req }),

  // --- Maintenance & Notifications ---
  listMaintenanceSchedules: () =>
    invoke<MaintenanceScheduleDto[]>("list_maintenance_schedules"),
  createMaintenanceSchedule: (req: CreateMaintenanceScheduleRequest) =>
    invoke<MaintenanceScheduleDto>("create_maintenance_schedule", { req }),
  evaluateMaintenanceSchedules: () => invoke<number>("evaluate_maintenance_schedules"),
  listMaintenanceTasks: (
    assignedUserId: string | null = null,
    status: string | null = null
  ) => invoke<MaintenanceTaskDto[]>("list_maintenance_tasks", { assignedUserId, status }),
  completeMaintenanceTask: (clientOpId: string, taskId: string, notes: string) =>
    invoke<MaintenanceTaskDto>("complete_maintenance_task", {
      clientOpId,
      taskId,
      notes,
    }),
  listNotifications: (unreadOnly = false) =>
    invoke<NotificationDto[]>("list_notifications", { unreadOnly }),
  markNotificationRead: (notificationId: string) =>
    invoke<void>("mark_notification_read", { notificationId }),

  // --- Ammunition ---
  listAmmoLots: (siteId: string | null = null) =>
    invoke<AmmoLotDto[]>("list_ammo_lots", { siteId }),
  createAmmoLot: (req: CreateAmmoLotRequest) =>
    invoke<AmmoLotDto>("create_ammo_lot", { req }),
  adjustAmmoLot: (req: AdjustAmmoRequest) =>
    invoke<AmmoLotDto>("adjust_ammo_lot", { req }),

  // --- Audit & Integrity ---
  queryAuditLedger: (params: {
    entityType: string | null;
    entityId: string | null;
    actionType: string | null;
    limit: number | null;
    offset: number | null;
  }) => invoke<AuditEntryDto[]>("query_audit_ledger", params),
  verifyAuditIntegrity: () => invoke<AuditVerificationReport>("verify_audit_integrity"),

  // --- Spreadsheet Import, Exports, Barcodes, Analytics & LAN Hub ---
  previewSpreadsheet: (
    filePath: string,
    sheetName: string | null = null,
    headerRowIndex: number | null = 0
  ) =>
    invoke<SpreadsheetPreview>("preview_spreadsheet", {
      filePath,
      sheetName,
      headerRowIndex,
    }),
  executeSpreadsheetImport: (req: ExecuteImportRequest) =>
    invoke<ImportResultDto>("execute_spreadsheet_import", { req }),
  listImportPresets: () => invoke<[string, JsonValue][]>("list_import_presets"),
  exportFilteredAssets: (req: AssetQueryRequest, format: string, outputPath: string) =>
    invoke<string>("export_filtered_assets", { req, format, outputPath }),
  runCustomReport: (config: CustomReportConfig, format: string, outputPath: string) =>
    invoke<string>("run_custom_report", { config, format, outputPath }),
  listReportTemplates: () => invoke<CustomReportConfig[]>("list_report_templates"),
  saveReportTemplate: (config: CustomReportConfig) =>
    invoke<CustomReportConfig>("save_report_template", { config }),
  exportTransferManifestPdf: (transferId: string, outputPath: string) =>
    invoke<string>("export_transfer_manifest_pdf", { transferId, outputPath }),
  exportCustodyReceiptPdf: (assetId: string, outputPath: string) =>
    invoke<string>("export_custody_receipt_pdf", { assetId, outputPath }),
  generateBarcodeLabelsSvg: (assetIds: string[]) =>
    invoke<string>("generate_barcode_labels_svg", { assetIds }),
  getDashboardAnalytics: (siteId: string | null = null) =>
    invoke<DashboardAnalyticsDto>("get_dashboard_analytics", { siteId }),
  configureLanHub: (mode: string, port: number, remoteUrl: string | null) =>
    invoke<SystemStatus>("configure_lan_hub", { mode, port, remoteUrl }),
  loadSampleData: (clientOpId: string) =>
    invoke<SystemStatus>("load_sample_data", { clientOpId }),

  // --- Phase 2: Pre-Populated Patterns, Asset Photos & Multi-Desktop/Mobile Sync ---
  listAssetPatterns: (
    category: string | null = null,
    search: string | null = null
  ) => invoke<AssetPatternDto[]>("list_asset_patterns", { category, search }),
  uploadAssetPhoto: (req: UploadAssetPhotoRequest) =>
    invoke<AssetPhotoDto>("upload_asset_photo", { req }),
  listAssetPhotos: (assetId: string) =>
    invoke<AssetPhotoDto[]>("list_asset_photos", { assetId }),
  getAssetPhotoDataUrl: (photoId: string) =>
    invoke<string>("get_asset_photo_data_url", { photoId }),
  archiveAssetPhoto: (clientOpId: string, photoId: string) =>
    invoke<void>("archive_asset_photo", { clientOpId, photoId }),
  getLanServerInfo: () => invoke<LanServerInfoDto>("get_lan_server_info"),
  startLanServer: (
    port: number,
    mode: string,
    autoSync: boolean,
    syncIntervalSecs: number
  ) =>
    invoke<LanServerInfoDto>("start_lan_server", {
      port,
      mode,
      autoSync,
      syncIntervalSecs,
    }),
  stopLanServer: () => invoke<LanServerInfoDto>("stop_lan_server"),
  listSyncPeers: () => invoke<SyncPeerDto[]>("list_sync_peers"),
  addSyncPeer: (name: string, url: string) =>
    invoke<SyncPeerDto>("add_sync_peer", { name, url }),
  removeSyncPeer: (nodeId: string) =>
    invoke<void>("remove_sync_peer", { nodeId }),
  triggerSyncNow: (peerNodeId: string | null = null) =>
    invoke<SyncRunSummaryDto>("trigger_sync_now", { peerNodeId }),
  listSyncConflicts: (unresolvedOnly = false) =>
    invoke<SyncConflictDto[]>("list_sync_conflicts", { unresolvedOnly }),
  resolveSyncConflict: (conflictId: string) =>
    invoke<void>("resolve_sync_conflict", { conflictId }),

  // --- Phase 3: Time-Boxed Zero-Trust Mobile Sessions & Reverse Proxy ---
  getMobileSessionStatus: () =>
    invoke<MobileSessionStatusDto>("get_mobile_session_status"),
  mobileNetworkProfiles: () =>
    invoke<{ ip: string; adapter: string; profile: string; blocked: boolean }[]>("mobile_network_profiles"),
  startMobileSession: (req: StartMobileSessionRequest) =>
    invoke<MobileSessionStatusDto>("start_mobile_session", { req }),
  regenerateMobilePairingQr: () =>
    invoke<MobileSessionStatusDto>("regenerate_mobile_pairing_qr"),
  approveMobilePairing: (pendingId: string) =>
    invoke<MobileSessionStatusDto>("approve_mobile_pairing", { pendingId }),
  rejectMobilePairing: (pendingId: string) =>
    invoke<MobileSessionStatusDto>("reject_mobile_pairing", { pendingId }),
  revokeMobileDevice: (deviceId: string) =>
    invoke<MobileSessionStatusDto>("revoke_mobile_device", { deviceId }),
  endMobileSession: (reason: string | null = null) =>
    invoke<MobileSessionStatusDto>("end_mobile_session", { reason }),
};
