// ============================================================================
// Armory Tracker — Canonical TypeScript DTOs
// Mirrors src-tauri/src/models.rs 1:1
// ============================================================================

export type JsonValue =
  | string
  | number
  | boolean
  | null
  | JsonValue[]
  | { [key: string]: JsonValue };

// ============================================================================
// SYSTEM & AUTHENTICATION
// ============================================================================

export interface SystemStatus {
  initialized: boolean;
  auth_mode: "local" | "entra" | "hybrid" | string;
  agency_name: string;
  workstation_id: string;
  lan_hub_mode: "standalone" | "server" | "client" | string;
  lan_hub_url: string | null;
  lan_hub_port: number;
  total_assets: number;
  total_sites: number;
  audit_entries: number;
  current_user: UserDto | null;
}

export interface UserDto {
  id: string;
  username: string;
  first_name: string;
  last_name: string;
  email: string | null;
  badge_number: string | null;
  role:
    | "system_admin"
    | "site_admin"
    | "armorer"
    | "quartermaster"
    | "auditor"
    | "standard_user"
    | string;
  auth_source: "local" | "entra" | string;
  entra_oid: string | null;
  default_site_id: string | null;
  active: boolean;
  has_pin: boolean;
  created_at: string;
}

export interface EntraConfigDto {
  tenant_id: string;
  client_id: string;
  redirect_port: number;
  role_group_mappings_json: Record<string, string> | JsonValue;
  enabled: boolean;
}

export interface OnboardingSetupRequest {
  client_op_id: string;
  agency_name: string;
  auth_mode: "local" | "entra" | "hybrid" | string;
  admin_first_name: string;
  admin_last_name: string;
  admin_email: string | null;
  admin_username: string;
  admin_password: string;
  admin_pin: string | null;
  first_site_name: string;
  first_site_code: string;
  first_site_address: string | null;
  entra_config: EntraConfigDto | null;
  load_sample_data: boolean;
}

export interface CreateUserRequest {
  client_op_id: string;
  username: string;
  first_name: string;
  last_name: string;
  email: string | null;
  badge_number: string | null;
  role: string;
  password: string | null;
  pin: string | null;
  default_site_id: string | null;
  auth_source: string | null;
  entra_oid: string | null;
}

export interface UpdateUserRequest {
  client_op_id: string;
  user_id: string;
  first_name: string | null;
  last_name: string | null;
  email: string | null;
  badge_number: string | null;
  role: string | null;
  default_site_id: string | null;
  active: boolean | null;
  new_password: string | null;
  new_pin: string | null;
}

// ============================================================================
// SITES, LOCATIONS & GROUPS
// ============================================================================

export interface SiteCustomFieldDef {
  key: string;
  label: string;
  type: "text" | "number" | "date" | "boolean";
  required?: boolean;
}

export interface SiteDto {
  id: string;
  code: string;
  name: string;
  agency_division: string | null;
  address: string | null;
  tag_prefix: string;
  custom_asset_types_json: string[] | JsonValue;
  custom_fields_schema_json: SiteCustomFieldDef[] | JsonValue;
  active: boolean;
  asset_count: number;
  row_version: number;
  created_at: string;
}

export interface CreateSiteRequest {
  client_op_id: string;
  code: string;
  name: string;
  agency_division: string | null;
  address: string | null;
  tag_prefix: string | null;
  custom_asset_types_json: JsonValue | null;
  custom_fields_schema_json: JsonValue | null;
}

export interface UpdateSiteRequest {
  client_op_id: string;
  id: string;
  row_version: number;
  name: string | null;
  agency_division: string | null;
  address: string | null;
  tag_prefix: string | null;
  custom_asset_types_json: JsonValue | null;
  custom_fields_schema_json: JsonValue | null;
  active: boolean | null;
}

export interface SiteLocationDto {
  id: string;
  site_id: string;
  parent_id: string | null;
  location_type: "vault" | "safe" | "cage" | "rack" | "bin" | string;
  name: string;
  code: string;
  capacity: number | null;
}

export interface AssetGroupDto {
  id: string;
  site_id: string | null;
  name: string;
  description: string | null;
  group_type: "static" | "smart" | string;
  filter_rule_json: FilterRuleGroup | null;
  member_count: number;
  created_at: string;
}

// ============================================================================
// CATALOGS
// ============================================================================

export interface CaliberDto {
  id: string;
  name: string;
  category: string;
  aliases_json: string[];
  metric_designation: string | null;
}

export interface ManufacturerDto {
  id: string;
  name: string;
  category: string;
  country: string | null;
}

// ============================================================================
// FILTER ENGINE AST
// ============================================================================

export interface FilterCondition {
  field: string;
  cmp:
    | "eq"
    | "neq"
    | "gt"
    | "gte"
    | "lt"
    | "lte"
    | "contains"
    | "in"
    | "not_in"
    | "is_null"
    | "not_null";
  value: JsonValue;
}

export interface FilterRuleGroup {
  op: "AND" | "OR";
  rules: FilterRuleNode[];
}

export type FilterRuleNode = FilterCondition | FilterRuleGroup;

export function isFilterGroup(node: FilterRuleNode): node is FilterRuleGroup {
  return "op" in node && "rules" in node;
}

// ============================================================================
// ASSETS & CUSTODY
// ============================================================================

export interface AssetDto {
  id: string;
  asset_tag: string;
  barcode_value: string;
  serial_number: string;
  category: string;
  subcategory: string | null;
  manufacturer_id: string | null;
  manufacturer_name: string;
  model: string;
  caliber_id: string | null;
  caliber_name: string | null;
  action_type: string | null;
  barrel_length_in: number | null;
  overall_length_in: number | null;
  weight_oz: number | null;
  finish: string | null;
  site_id: string;
  site_name: string;
  location_id: string | null;
  location_name: string | null;
  status: string;
  condition: string;
  round_count: number;
  assigned_user_id: string | null;
  assigned_user_name: string | null;
  blueprint_id: string | null;
  nfa_regulated: boolean;
  nfa_tax_stamp: string | null;
  acquisition_date: string | null;
  acquisition_cost: number | null;
  last_cleaned_at: string | null;
  last_inspected_at: string | null;
  custom_fields_json: Record<string, JsonValue> | JsonValue;
  notes: string | null;
  row_version: number;
  created_at: string;
  updated_at: string;
}

export interface AssetQueryRequest {
  search: string | null;
  site_id: string | null;
  status: string | null;
  category: string | null;
  caliber_id: string | null;
  manufacturer_id: string | null;
  group_id: string | null;
  filter_ast: FilterRuleGroup | null;
  sort_by: string | null;
  sort_dir: "asc" | "desc" | null;
  limit: number | null;
  offset: number | null;
}

export interface AssetQueryResponse {
  items: AssetDto[];
  total_count: number;
}

export interface CreateAssetRequest {
  client_op_id: string;
  asset_tag: string | null;
  barcode_value: string | null;
  serial_number: string;
  category: string;
  subcategory: string | null;
  manufacturer_id: string | null;
  manufacturer_name: string;
  model: string;
  caliber_id: string | null;
  caliber_name: string | null;
  action_type: string | null;
  barrel_length_in: number | null;
  overall_length_in: number | null;
  weight_oz: number | null;
  finish: string | null;
  site_id: string;
  location_id: string | null;
  condition: string | null;
  round_count: number | null;
  blueprint_id: string | null;
  nfa_regulated: boolean | null;
  nfa_tax_stamp: string | null;
  acquisition_date: string | null;
  acquisition_cost: number | null;
  custom_fields_json: JsonValue | null;
  notes: string | null;
}

export interface UpdateAssetRequest {
  client_op_id: string;
  id: string;
  row_version: number;
  asset_tag: string | null;
  barcode_value: string | null;
  subcategory: string | null;
  manufacturer_id: string | null;
  manufacturer_name: string | null;
  model: string | null;
  caliber_id: string | null;
  caliber_name: string | null;
  action_type: string | null;
  barrel_length_in: number | null;
  overall_length_in: number | null;
  weight_oz: number | null;
  finish: string | null;
  location_id: string | null;
  condition: string | null;
  round_count: number | null;
  nfa_regulated: boolean | null;
  nfa_tax_stamp: string | null;
  custom_fields_json: JsonValue | null;
  notes: string | null;
  reason_notes: string | null;
}

export interface CheckOutRequest {
  client_op_id: string;
  asset_ids: string[];
  recipient_user_id: string | null;
  recipient_name: string;
  recipient_badge: string | null;
  purpose: string;
  expected_return_at: string | null;
  ammo_lot_id: string | null;
  ammo_rounds_issued: number | null;
  condition_out: string;
  notes: string | null;
  signer_pin: string | null;
}

export interface CheckInRequest {
  client_op_id: string;
  asset_ids: string[];
  return_location_id: string | null;
  condition_in: string;
  rounds_fired: number | null;
  malfunctions_reported: string | null;
  cleaned_before_return: boolean;
  send_to_armorer: boolean;
  notes: string | null;
  signer_pin: string | null;
}

export interface CustodyTransactionDto {
  id: string;
  asset_id: string;
  asset_tag: string;
  serial_number: string;
  action: "checkout" | "checkin" | string;
  actor_user_id: string;
  actor_name: string;
  recipient_user_id: string | null;
  recipient_name: string;
  recipient_badge: string | null;
  purpose: string | null;
  expected_return_at: string | null;
  condition: string;
  rounds_fired: number;
  malfunctions_reported: string | null;
  notes: string | null;
  occurred_at: string;
}

// ============================================================================
// BOM BLUEPRINTS, COMPONENTS & REPAIRS
// ============================================================================

export interface BomBlueprintDto {
  id: string;
  code: string;
  name: string;
  platform_category: string;
  description: string | null;
  node_count: number;
  is_builtin: boolean;
}

export interface BomBlueprintNodeDto {
  id: string;
  blueprint_id: string;
  parent_node_id: string | null;
  part_code: string;
  subsystem: string;
  display_name: string;
  criticality: string;
  is_serialized: boolean;
  service_interval_rounds: number | null;
  service_interval_days: number | null;
  armorer_spec_notes: string | null;
  sort_order: number;
}

export interface AssetComponentDto {
  id: string;
  asset_id: string;
  blueprint_node_id: string | null;
  parent_component_id: string | null;
  part_code: string;
  subsystem: string;
  display_name: string;
  criticality: string;
  is_serialized: boolean;
  manufacturer_name: string | null;
  part_number: string | null;
  component_serial: string | null;
  is_aftermarket: boolean;
  condition: string;
  status: string;
  round_count: number;
  service_interval_rounds: number | null;
  service_interval_days: number | null;
  installed_at: string;
  removed_at: string | null;
  disposition: string | null;
  replaces_component_id: string | null;
  armorer_spec_notes: string | null;
  notes: string | null;
}

export interface ComponentHistoryDto {
  id: string;
  asset_id: string;
  component_id: string;
  part_code: string;
  component_name: string;
  work_order_id: string | null;
  action: string;
  performed_by_user_id: string;
  performed_by_name: string;
  old_part_summary: string | null;
  new_part_summary: string | null;
  gauge_readings_json: Record<string, JsonValue> | JsonValue | null;
  notes: string | null;
  occurred_at: string;
}

export interface ComponentActionRequest {
  client_op_id: string;
  asset_id: string;
  component_id: string | null;
  action: "inspect" | "clean" | "repair" | "replace" | "upgrade" | "remove" | "add" | string;
  new_part_code: string | null;
  new_subsystem: string | null;
  new_display_name: string | null;
  new_manufacturer: string | null;
  new_part_number: string | null;
  new_component_serial: string | null;
  is_aftermarket: boolean | null;
  new_condition: string | null;
  old_part_disposition: string | null;
  gauge_readings_json: JsonValue | null;
  function_check_passed: boolean;
  test_fire_rounds: number | null;
  labor_minutes: number | null;
  parts_cost: number | null;
  notes: string;
  signer_pin: string | null;
}

export interface RepairWorkOrderDto {
  id: string;
  work_order_number: string;
  asset_id: string;
  asset_tag: string;
  asset_model: string;
  serial_number: string;
  batch_id: string | null;
  work_type: string;
  status: string;
  priority: string;
  summary: string;
  armorer_user_id: string;
  armorer_name: string;
  gauge_readings_json: Record<string, JsonValue> | JsonValue | null;
  function_check_passed: boolean | null;
  labor_minutes: number | null;
  parts_cost: number | null;
  detailed_notes: string;
  created_at: string;
  completed_at: string | null;
}

export interface BulkRepairUpgradeRequest {
  client_op_id: string;
  asset_ids: string[];
  work_type: "bulk_repair" | "bulk_upgrade" | "preventive_maintenance" | string;
  target_part_code: string | null;
  component_action: "inspect" | "clean" | "repair" | "replace" | "upgrade" | string;
  new_manufacturer: string | null;
  new_part_number: string | null;
  is_aftermarket: boolean | null;
  old_part_disposition: string | null;
  summary: string;
  detailed_notes: string;
  function_check_passed: boolean;
  signer_pin: string | null;
}

// ============================================================================
// SITE-TO-SITE TRANSFERS
// ============================================================================

export interface SiteTransferItemDto {
  id: string;
  transfer_id: string;
  asset_id: string;
  asset_tag: string;
  serial_number: string;
  model: string;
  dispatched_verified: boolean;
  received_verified: boolean;
  returned_verified: boolean;
  discrepancy_notes: string | null;
}

export interface SiteTransferDto {
  id: string;
  transfer_number: string;
  transfer_type: "temporary" | "permanent" | string;
  origin_site_id: string;
  origin_site_name: string;
  dest_site_id: string;
  dest_site_name: string;
  status: string;
  expires_at: string | null;
  reminder_days: number[];
  is_expiring_soon: boolean;
  is_overdue: boolean;
  initiator_user_id: string;
  initiator_name: string;
  initiator_signed_at: string;
  origin_approver_user_id: string | null;
  origin_approver_name: string | null;
  origin_approved_at: string | null;
  receiver_user_id: string | null;
  receiver_name: string | null;
  received_at: string | null;
  returned_at: string | null;
  notes: string | null;
  items: SiteTransferItemDto[];
  row_version: number;
  created_at: string;
}

export interface CreateTransferRequest {
  client_op_id: string;
  transfer_type: "temporary" | "permanent" | string;
  origin_site_id: string;
  dest_site_id: string;
  asset_ids: string[];
  expires_at: string | null;
  reminder_days: number[] | null;
  notes: string | null;
  signer_pin: string | null;
}

export interface SignTransferRequest {
  client_op_id: string;
  transfer_id: string;
  row_version: number;
  stage: "origin_approve" | "receive" | "return_temp" | "cancel" | string;
  verified_asset_ids: string[];
  dest_location_id: string | null;
  discrepancy_notes: string | null;
  notes: string | null;
  signer_pin: string | null;
}

// ============================================================================
// MAINTENANCE SCHEDULES & NOTIFICATIONS
// ============================================================================

export interface MaintenanceScheduleDto {
  id: string;
  name: string;
  description: string | null;
  task_instructions: string;
  filter_rule_json: FilterRuleGroup;
  trigger_type: "calendar" | "round_count" | "checkout_return" | "one_time" | string;
  interval_days: number | null;
  interval_rounds: number | null;
  assigned_user_id: string;
  assigned_user_name: string;
  active: boolean;
  matching_asset_count: number;
  pending_task_count: number;
  last_evaluated_at: string | null;
  created_at: string;
}

export interface CreateMaintenanceScheduleRequest {
  client_op_id: string;
  name: string;
  description: string | null;
  task_instructions: string;
  filter_rule_json: FilterRuleGroup;
  trigger_type: string;
  interval_days: number | null;
  interval_rounds: number | null;
  assigned_user_id: string;
  due_date: string | null;
}

export interface MaintenanceTaskDto {
  id: string;
  schedule_id: string;
  schedule_name: string;
  asset_id: string;
  asset_tag: string;
  asset_model: string;
  serial_number: string;
  site_name: string;
  assigned_user_id: string;
  assigned_user_name: string;
  task_instructions: string;
  due_at: string;
  status: string;
  completed_at: string | null;
  completed_by_name: string | null;
  completion_notes: string | null;
}

export interface NotificationDto {
  id: string;
  user_id: string | null;
  severity: "info" | "warning" | "critical" | string;
  category: string;
  title: string;
  message: string;
  entity_type: string | null;
  entity_id: string | null;
  read: boolean;
  created_at: string;
}

// ============================================================================
// AMMUNITION MODULE
// ============================================================================

export interface AmmoLotDto {
  id: string;
  site_id: string;
  site_name: string;
  location_id: string | null;
  caliber_id: string | null;
  caliber_name: string;
  manufacturer_name: string;
  product_name: string;
  grain_weight: number | null;
  bullet_type: string;
  lot_number: string;
  qty_rounds: number;
  rounds_per_box: number;
  low_stock_threshold: number;
  is_low_stock: boolean;
  cost_per_round: number | null;
  expiration_date: string | null;
  notes: string | null;
  row_version: number;
}

export interface CreateAmmoLotRequest {
  client_op_id: string;
  site_id: string;
  location_id: string | null;
  caliber_id: string | null;
  caliber_name: string;
  manufacturer_name: string;
  product_name: string;
  grain_weight: number | null;
  bullet_type: string;
  lot_number: string;
  qty_rounds: number;
  rounds_per_box: number | null;
  low_stock_threshold: number | null;
  cost_per_round: number | null;
  expiration_date: string | null;
  notes: string | null;
}

export interface AdjustAmmoRequest {
  client_op_id: string;
  ammo_lot_id: string;
  row_version: number;
  action: "receive" | "issue" | "range_consume" | "adjust" | string;
  delta_rounds: number;
  recipient_name: string | null;
  linked_asset_id: string | null;
  increment_asset_rounds: boolean;
  notes: string | null;
}

// ============================================================================
// AUDIT LEDGER & INTEGRITY
// ============================================================================

export interface AuditEntryDto {
  seq_id: number;
  event_uuid: string;
  occurred_at: string;
  actor_user_id: string;
  actor_name: string;
  actor_auth_mode: string;
  site_id: string | null;
  action_type: string;
  entity_type: string;
  entity_id: string;
  batch_id: string | null;
  summary: string;
  before_json: string | null;
  after_json: string | null;
  reason_notes: string | null;
  workstation_id: string;
  prev_hash: string;
  entry_hash: string;
}

export interface AuditVerificationReport {
  valid: boolean;
  total_entries_checked: number;
  first_seq_id: number | null;
  last_seq_id: number | null;
  head_hash: string | null;
  broken_seq_ids: number[];
  verified_at: string;
  message: string;
}

// ============================================================================
// IMPORT / EXPORT / REPORTS / ANALYTICS
// ============================================================================

export interface SpreadsheetPreview {
  file_path: string;
  file_name: string;
  sheets: string[];
  selected_sheet: string;
  headers: string[];
  sample_rows: string[][];
  total_rows: number;
  suggested_mapping: Record<string, string>;
}

export interface ExecuteImportRequest {
  client_op_id: string;
  file_path: string;
  sheet_name: string | null;
  header_row_index: number;
  target_site_id: string;
  field_mapping: Record<string, string>;
  deduplicate_by_serial: boolean;
  auto_assign_blueprint: boolean;
  save_preset_name: string | null;
}

export interface ImportRowError {
  row_number: number;
  reason: string;
}

export interface ImportResultDto {
  batch_id: string;
  rows_processed: number;
  imported_count: number;
  skipped_duplicates: number;
  error_rows: ImportRowError[];
}

export interface CustomReportConfig {
  id: string | null;
  name: string;
  domain:
    | "assets"
    | "repairs"
    | "custody"
    | "transfers"
    | "maintenance"
    | "audit"
    | "ammo"
    | "bom"
    | string;
  columns: string[];
  filter_ast: FilterRuleGroup | null;
  group_by: string | null;
  sort_by: string | null;
  sort_dir: "asc" | "desc" | null;
  header_title: string | null;
  include_signature_block: boolean;
}

export interface NamedCount {
  label: string;
  id: string | null;
  count: number;
  secondary_count: number | null;
}

export interface RelationalFlowEdge {
  source_type: string;
  source_label: string;
  target_type: string;
  target_label: string;
  status: string;
  count: number;
}

export interface DashboardAnalyticsDto {
  total_assets: number;
  in_vault: number;
  checked_out: number;
  in_repair: number;
  in_transit_or_temp: number;
  retired: number;
  overdue_checkouts: number;
  expiring_transfers: number;
  overdue_maintenance: number;
  low_stock_ammo_lots: number;
  by_site: NamedCount[];
  by_category: NamedCount[];
  by_caliber: NamedCount[];
  by_manufacturer: NamedCount[];
  relational_flows: RelationalFlowEdge[];
  active_temp_transfers: SiteTransferDto[];
}

// ============================================================================
// PHASE 2: PRE-POPULATED ASSET PATTERNS, PHOTOS & ATTACHMENTS
// ============================================================================

export interface AssetPatternDto {
  id: string;
  code: string;
  name: string;
  category: string;
  subcategory: string | null;
  manufacturer_name: string;
  model: string;
  caliber_name: string | null;
  action_type: string | null;
  barrel_length_in: number | null;
  overall_length_in: number | null;
  weight_oz: number | null;
  finish: string | null;
  blueprint_id: string | null;
  nfa_regulated: boolean;
  notes: string | null;
  tags: string[];
}

export type AssetPhotoType =
  | "general"
  | "serial_number"
  | "damage"
  | "repair"
  | "custody"
  | "audit";

export interface AssetPhotoDto {
  id: string;
  asset_id: string;
  file_name: string;
  mime_type: string;
  byte_size: number;
  sha256: string;
  caption: string | null;
  photo_type: AssetPhotoType | string;
  captured_by_user_id: string;
  captured_by_name: string;
  source_device: "desktop" | "mobile" | string;
  captured_at: string;
}

export interface UploadAssetPhotoRequest {
  client_op_id: string;
  asset_id: string;
  file_name: string;
  mime_type: string;
  data_base64: string;
  caption: string | null;
  photo_type: string | null;
  source_device: string | null;
}

// ============================================================================
// PHASE 2: LAN MOBILE COMPANION SERVER & MULTI-DESKTOP SYNC ENGINE
// ============================================================================

export interface LanServerInfoDto {
  has_deployment_relay: boolean;
  tailscale_installed: boolean;
  running: boolean;
  mode: "standalone" | "server" | "client" | "peer_mesh" | string;
  node_id: string;
  workstation_id: string;
  port: number;
  discovery_port: number;
  local_ips: string[];
  primary_url: string | null;
  mobile_url: string | null;
  pairing_qr_svg: string | null;
  auto_sync_enabled: boolean;
  sync_interval_secs: number;
}

export interface SyncPeerDto {
  node_id: string;
  name: string;
  url: string;
  discovery_source: "lan_auto" | "manual" | string;
  status: "online" | "offline" | "syncing" | "error" | string;
  last_seen_at: string | null;
  last_sync_at: string | null;
  last_pulled_seq: number;
  last_pushed_seq: number;
  remote_asset_count: number | null;
  last_error: string | null;
  enabled: boolean;
}

export interface SyncOperationDto {
  seq_id: number;
  op_id: string;
  origin_node_id: string;
  hlc_ts: string;
  entity_type: string;
  entity_id: string;
  natural_key: string | null;
  op_type: string;
  actor_user_id: string;
  actor_name: string;
  payload_json: JsonValue;
  payload_sha256: string;
  created_at: string;
}

export interface SyncConflictDto {
  id: string;
  op_id: string;
  peer_node_id: string;
  entity_type: string;
  entity_id: string;
  natural_key: string | null;
  resolution: "dedup_merged" | "hlc_remote_won" | "hlc_local_won" | "manual_review" | string;
  summary: string;
  local_snapshot_json: JsonValue | null;
  remote_snapshot_json: JsonValue | null;
  resolved: boolean;
  occurred_at: string;
}

export interface SyncRunSummaryDto {
  peers_contacted: number;
  peers_succeeded: number;
  ops_pushed: number;
  ops_pulled: number;
  ops_applied: number;
  ops_deduplicated: number;
  conflicts_logged: number;
  photos_synced: number;
  errors: string[];
  completed_at: string;
}

export type MobileMutationKind =
  | "checkout"
  | "checkin"
  | "quick_register"
  | "photo_upload"
  | "component_action"
  | "spot_check"
  | "maintenance_complete"
  | "ammo_adjust";

export interface MobileSyncMutation {
  client_op_id: string;
  queued_at: string;
  device_name: string;
  kind: MobileMutationKind | string;
  payload: JsonValue;
}

export interface MobileSyncBatchRequest {
  device_id: string;
  device_name: string;
  mutations: MobileSyncMutation[];
}

export interface MobileSyncItemResult {
  client_op_id: string;
  ok: boolean;
  deduplicated: boolean;
  message: string;
  entity_id: string | null;
}

export interface MobileSyncBatchResponse {
  processed_at: string;
  results: MobileSyncItemResult[];
}

export interface MobilePingResponse {
  ok: boolean;
  node_id?: string;
  workstation_id: string;
  agency_name: string;
  server_time?: string;
  total_assets: number;
  idle_seconds_remaining?: number;
  wipe_cache_on_end?: boolean;
  e2e_supported?: boolean;
}

export interface MobileBootstrapResponse {
  user: UserDto;
  sites: SiteDto[];
  locations: SiteLocationDto[];
  patterns: AssetPatternDto[];
  blueprints: BomBlueprintDto[];
  calibers: CaliberDto[];
  manufacturers: ManufacturerDto[];
  users: UserDto[];
  ammo_lots: AmmoLotDto[];
  maintenance_tasks: MaintenanceTaskDto[];
  assets: AssetDto[];
}

// ============================================================================
// PHASE 3: TIME-BOXED EPHEMERAL MOBILE SESSIONS & ZERO-KNOWLEDGE REVERSE PROXY
// ============================================================================

export type MobileProxyMode =
  | "tailscale"
  | "direct_lan"
  | "relay_ws"
  | "cloudflared"
  | "custom_proxy_url";

export interface StartMobileSessionRequest {
  idle_timeout_minutes: number;
  require_pin: boolean;
  wipe_cache_on_end: boolean;
  proxy_mode: MobileProxyMode | string;
  proxy_url: string | null;
  relay_secret: string | null;
  allow_multiple_devices: boolean;
}

export interface PendingPairingDeviceDto {
  pending_id: string;
  device_id: string;
  device_name: string;
  remote_ip: string;
  user_agent: string;
  verification_code: string; // e.g. "482-917"
  requested_at: string;
}

export interface PairedMobileDeviceDto {
  device_id: string;
  device_name: string;
  remote_ip: string;
  approved_at: string;
  approved_by: string;
  pin_unlocked: boolean;
  last_seen_at: string;
  synced_ops_count: number;
  e2e_encrypted: boolean;
  peer_id: string | null;
  peer_offer: string | null;
}

export interface MobileSessionStatusDto {
  active: boolean;
  session_id: string | null;
  ephemeral_slug: string | null;
  host_user_name: string | null;
  proxy_mode: MobileProxyMode | string;
  proxy_connected: boolean;
  proxy_public_url: string | null;
  proxy_error: string | null;
  allow_multiple_devices: boolean;
  pairing_open: boolean;
  pairing_page_requested: boolean;
  pairing_url: string | null;
  pairing_qr_svg: string | null;
  pairing_expires_at: string | null;
  require_pin: boolean;
  wipe_cache_on_end: boolean;
  idle_timeout_minutes: number;
  idle_seconds_remaining: number;
  started_at: string | null;
  last_activity_at: string | null;
  pending_devices: PendingPairingDeviceDto[];
  paired_devices: PairedMobileDeviceDto[];
  failed_pin_attempts: number;
}

export interface MobilePairRequestResponse {
  pending_id: string;
  verification_code: string;
  status: string;
}

export interface MobilePairStatusResponse {
  status: "pending_approval" | "approved" | "rejected" | "expired" | string;
  device_token?: string;
  require_pin?: boolean;
  host_user_name?: string;
  wipe_cache_on_end?: boolean;
}

export interface MobilePinUnlockResponse {
  unlocked: boolean;
  user: UserDto;
  session_expires_in_secs?: number;
}

export interface MobileE2eEnvelope {
  iv_b64: string;
  ciphertext_b64: string;
}
