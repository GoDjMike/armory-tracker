use serde::{Deserialize, Serialize};
use serde_json::Value;

// ============================================================================
// SYSTEM & AUTHENTICATION
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemStatus {
    pub initialized: bool,
    pub auth_mode: String, // "local" | "entra" | "hybrid"
    pub agency_name: String,
    pub workstation_id: String,
    pub lan_hub_mode: String, // "standalone" | "server" | "client"
    pub lan_hub_url: Option<String>,
    pub lan_hub_port: u16,
    pub total_assets: i64,
    pub total_sites: i64,
    pub audit_entries: i64,
    pub current_user: Option<UserDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserDto {
    pub id: String,
    pub username: String,
    pub first_name: String,
    pub last_name: String,
    pub email: Option<String>,
    pub badge_number: Option<String>,
    pub role: String, // "system_admin" | "site_admin" | "armorer" | "quartermaster" | "auditor" | "standard_user"
    pub auth_source: String, // "local" | "entra"
    pub entra_oid: Option<String>,
    pub default_site_id: Option<String>,
    pub active: bool,
    pub has_pin: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntraConfigDto {
    pub tenant_id: String,
    pub client_id: String,
    pub redirect_port: u16,
    pub role_group_mappings_json: Value,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnboardingSetupRequest {
    pub client_op_id: String,
    pub agency_name: String,
    pub auth_mode: String, // "local" | "entra" | "hybrid"
    pub admin_first_name: String,
    pub admin_last_name: String,
    pub admin_email: Option<String>,
    pub admin_username: String,
    pub admin_password: String,
    pub admin_pin: Option<String>,
    pub first_site_name: String,
    pub first_site_code: String,
    pub first_site_address: Option<String>,
    pub entra_config: Option<EntraConfigDto>,
    pub load_sample_data: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateUserRequest {
    pub client_op_id: String,
    pub username: String,
    pub first_name: String,
    pub last_name: String,
    pub email: Option<String>,
    pub badge_number: Option<String>,
    pub role: String,
    pub password: Option<String>,
    pub pin: Option<String>,
    pub default_site_id: Option<String>,
    pub auth_source: Option<String>,
    pub entra_oid: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateUserRequest {
    pub client_op_id: String,
    pub user_id: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: Option<String>,
    pub badge_number: Option<String>,
    pub role: Option<String>,
    pub default_site_id: Option<String>,
    pub active: Option<bool>,
    pub new_password: Option<String>,
    pub new_pin: Option<String>,
}

// ============================================================================
// SITES, LOCATIONS & GROUPS
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteDto {
    pub id: String,
    pub code: String,
    pub name: String,
    pub agency_division: Option<String>,
    pub address: Option<String>,
    pub tag_prefix: String,
    pub custom_asset_types_json: Value,
    pub custom_fields_schema_json: Value,
    pub active: bool,
    pub asset_count: i64,
    pub row_version: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSiteRequest {
    pub client_op_id: String,
    pub code: String,
    pub name: String,
    pub agency_division: Option<String>,
    pub address: Option<String>,
    pub tag_prefix: Option<String>,
    pub custom_asset_types_json: Option<Value>,
    pub custom_fields_schema_json: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateSiteRequest {
    pub client_op_id: String,
    pub id: String,
    pub row_version: i64,
    pub name: Option<String>,
    pub agency_division: Option<String>,
    pub address: Option<String>,
    pub tag_prefix: Option<String>,
    pub custom_asset_types_json: Option<Value>,
    pub custom_fields_schema_json: Option<Value>,
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteLocationDto {
    pub id: String,
    pub site_id: String,
    pub parent_id: Option<String>,
    pub location_type: String, // "vault" | "safe" | "cage" | "rack" | "bin"
    pub name: String,
    pub code: String,
    pub capacity: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetGroupDto {
    pub id: String,
    pub site_id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub group_type: String, // "static" | "smart"
    pub filter_rule_json: Option<Value>,
    pub member_count: i64,
    pub created_at: String,
}

// ============================================================================
// CATALOGS
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaliberDto {
    pub id: String,
    pub name: String,
    pub category: String, // "rimfire" | "handgun" | "rifle" | "shotgun" | "muzzleloader" | "airgun" | "less_lethal" | "crossbow"
    pub aliases_json: Vec<String>,
    pub metric_designation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManufacturerDto {
    pub id: String,
    pub name: String,
    pub category: String, // "firearms" | "optics" | "suppressors" | "parts" | "crossbows" | "knives" | "ammunition" | "less_lethal"
    pub country: Option<String>,
}

// ============================================================================
// FILTER ENGINE AST
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterRuleGroup {
    pub op: String, // "AND" | "OR"
    pub rules: Vec<FilterRuleNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FilterRuleNode {
    Condition(FilterCondition),
    Group(FilterRuleGroup),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterCondition {
    pub field: String,
    pub cmp: String, // "eq" | "neq" | "gt" | "gte" | "lt" | "lte" | "contains" | "in" | "not_in" | "is_null" | "not_null"
    pub value: Value,
}

// ============================================================================
// ASSETS & CUSTODY (CHECK-IN / CHECK-OUT)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetDto {
    pub id: String,
    pub asset_tag: String,
    pub barcode_value: String,
    pub serial_number: String,
    pub category: String, // "rifle" | "pistol" | "revolver" | "shotgun" | "smg_pcc" | "launcher" | "crossbow" | "knife" | "optic" | "suppressor" | "accessory" | "other"
    pub subcategory: Option<String>,
    pub manufacturer_id: Option<String>,
    pub manufacturer_name: String,
    pub model: String,
    pub caliber_id: Option<String>,
    pub caliber_name: Option<String>,
    pub action_type: Option<String>,
    pub barrel_length_in: Option<f64>,
    pub overall_length_in: Option<f64>,
    pub weight_oz: Option<f64>,
    pub finish: Option<String>,
    pub site_id: String,
    pub site_name: String,
    pub location_id: Option<String>,
    pub location_name: Option<String>,
    pub status: String, // "in_vault" | "checked_out" | "in_repair" | "in_transit" | "temp_transferred" | "quarantined" | "retired"
    pub condition: String, // "new" | "serviceable" | "needs_inspection" | "needs_repair" | "unserviceable"
    pub round_count: i64,
    pub assigned_user_id: Option<String>,
    pub assigned_user_name: Option<String>,
    pub blueprint_id: Option<String>,
    pub nfa_regulated: bool,
    pub nfa_tax_stamp: Option<String>,
    pub acquisition_date: Option<String>,
    pub acquisition_cost: Option<f64>,
    pub last_cleaned_at: Option<String>,
    pub last_inspected_at: Option<String>,
    pub custom_fields_json: Value,
    pub notes: Option<String>,
    pub row_version: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetQueryRequest {
    pub search: Option<String>,
    pub site_id: Option<String>,
    pub status: Option<String>,
    pub category: Option<String>,
    pub caliber_id: Option<String>,
    pub manufacturer_id: Option<String>,
    pub group_id: Option<String>,
    pub filter_ast: Option<FilterRuleGroup>,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>, // "asc" | "desc"
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetQueryResponse {
    pub items: Vec<AssetDto>,
    pub total_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateAssetRequest {
    pub client_op_id: String,
    pub asset_tag: Option<String>,
    pub barcode_value: Option<String>,
    pub serial_number: String,
    pub category: String,
    pub subcategory: Option<String>,
    pub manufacturer_id: Option<String>,
    pub manufacturer_name: String,
    pub model: String,
    pub caliber_id: Option<String>,
    pub caliber_name: Option<String>,
    pub action_type: Option<String>,
    pub barrel_length_in: Option<f64>,
    pub overall_length_in: Option<f64>,
    pub weight_oz: Option<f64>,
    pub finish: Option<String>,
    pub site_id: String,
    pub location_id: Option<String>,
    pub condition: Option<String>,
    pub round_count: Option<i64>,
    pub blueprint_id: Option<String>,
    pub nfa_regulated: Option<bool>,
    pub nfa_tax_stamp: Option<String>,
    pub acquisition_date: Option<String>,
    pub acquisition_cost: Option<f64>,
    pub custom_fields_json: Option<Value>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateAssetRequest {
    pub client_op_id: String,
    pub id: String,
    pub row_version: i64,
    pub asset_tag: Option<String>,
    pub barcode_value: Option<String>,
    pub subcategory: Option<String>,
    pub manufacturer_id: Option<String>,
    pub manufacturer_name: Option<String>,
    pub model: Option<String>,
    pub caliber_id: Option<String>,
    pub caliber_name: Option<String>,
    pub action_type: Option<String>,
    pub barrel_length_in: Option<f64>,
    pub overall_length_in: Option<f64>,
    pub weight_oz: Option<f64>,
    pub finish: Option<String>,
    pub location_id: Option<String>,
    pub condition: Option<String>,
    pub round_count: Option<i64>,
    pub nfa_regulated: Option<bool>,
    pub nfa_tax_stamp: Option<String>,
    pub custom_fields_json: Option<Value>,
    pub notes: Option<String>,
    pub reason_notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckOutRequest {
    pub client_op_id: String,
    pub asset_ids: Vec<String>,
    pub recipient_user_id: Option<String>,
    pub recipient_name: String,
    pub recipient_badge: Option<String>,
    pub purpose: String, // "duty" | "range_training" | "qualification" | "field_op" | "armorer_bench" | "other"
    pub expected_return_at: Option<String>,
    pub ammo_lot_id: Option<String>,
    pub ammo_rounds_issued: Option<i64>,
    pub condition_out: String,
    pub notes: Option<String>,
    pub signer_pin: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckInRequest {
    pub client_op_id: String,
    pub asset_ids: Vec<String>,
    pub return_location_id: Option<String>,
    pub condition_in: String,
    pub rounds_fired: Option<i64>,
    pub malfunctions_reported: Option<String>,
    pub cleaned_before_return: bool,
    pub send_to_armorer: bool,
    pub notes: Option<String>,
    pub signer_pin: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustodyTransactionDto {
    pub id: String,
    pub asset_id: String,
    pub asset_tag: String,
    pub serial_number: String,
    pub action: String, // "checkout" | "checkin"
    pub actor_user_id: String,
    pub actor_name: String,
    pub recipient_user_id: Option<String>,
    pub recipient_name: String,
    pub recipient_badge: Option<String>,
    pub purpose: Option<String>,
    pub expected_return_at: Option<String>,
    pub condition: String,
    pub rounds_fired: i64,
    pub malfunctions_reported: Option<String>,
    pub notes: Option<String>,
    pub occurred_at: String,
}

// ============================================================================
// BOM BLUEPRINTS, COMPONENTS & REPAIRS
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BomBlueprintDto {
    pub id: String,
    pub code: String,
    pub name: String,
    pub platform_category: String,
    pub description: Option<String>,
    pub node_count: i64,
    pub is_builtin: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BomBlueprintNodeDto {
    pub id: String,
    pub blueprint_id: String,
    pub parent_node_id: Option<String>,
    pub part_code: String,
    pub subsystem: String,
    pub display_name: String,
    pub criticality: String, // "SAFETY_CRITICAL" | "SERIALIZED_MAJOR" | "WEAR_ITEM" | "OPTIC_ACCESSORY" | "STRUCTURAL"
    pub is_serialized: bool,
    pub service_interval_rounds: Option<i64>,
    pub service_interval_days: Option<i64>,
    pub armorer_spec_notes: Option<String>,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetComponentDto {
    pub id: String,
    pub asset_id: String,
    pub blueprint_node_id: Option<String>,
    pub parent_component_id: Option<String>,
    pub part_code: String,
    pub subsystem: String,
    pub display_name: String,
    pub criticality: String,
    pub is_serialized: bool,
    pub manufacturer_name: Option<String>,
    pub part_number: Option<String>,
    pub component_serial: Option<String>,
    pub is_aftermarket: bool,
    pub condition: String, // "new" | "serviceable" | "monitor" | "replace" | "failed"
    pub status: String, // "installed" | "repaired" | "replaced" | "removed"
    pub round_count: i64,
    pub service_interval_rounds: Option<i64>,
    pub service_interval_days: Option<i64>,
    pub installed_at: String,
    pub removed_at: Option<String>,
    pub disposition: Option<String>,
    pub replaces_component_id: Option<String>,
    pub armorer_spec_notes: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentHistoryDto {
    pub id: String,
    pub asset_id: String,
    pub component_id: String,
    pub part_code: String,
    pub component_name: String,
    pub work_order_id: Option<String>,
    pub action: String, // "installed" | "inspected" | "cleaned" | "repaired" | "replaced" | "upgraded" | "removed"
    pub performed_by_user_id: String,
    pub performed_by_name: String,
    pub old_part_summary: Option<String>,
    pub new_part_summary: Option<String>,
    pub gauge_readings_json: Option<Value>,
    pub notes: Option<String>,
    pub occurred_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentActionRequest {
    pub client_op_id: String,
    pub asset_id: String,
    pub component_id: Option<String>, // None when adding a brand new add-on component
    pub action: String, // "inspect" | "clean" | "repair" | "replace" | "upgrade" | "remove" | "add"
    pub new_part_code: Option<String>,
    pub new_subsystem: Option<String>,
    pub new_display_name: Option<String>,
    pub new_manufacturer: Option<String>,
    pub new_part_number: Option<String>,
    pub new_component_serial: Option<String>,
    pub is_aftermarket: Option<bool>,
    pub new_condition: Option<String>,
    pub old_part_disposition: Option<String>, // "discarded" | "returned_to_stock" | "salvaged" | "warranty" | "evidence"
    pub gauge_readings_json: Option<Value>,
    pub function_check_passed: bool,
    pub test_fire_rounds: Option<i64>,
    pub labor_minutes: Option<i64>,
    pub parts_cost: Option<f64>,
    pub notes: String,
    pub signer_pin: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepairWorkOrderDto {
    pub id: String,
    pub work_order_number: String,
    pub asset_id: String,
    pub asset_tag: String,
    pub asset_model: String,
    pub serial_number: String,
    pub batch_id: Option<String>,
    pub work_type: String, // "repair" | "upgrade" | "preventive_maintenance" | "inspection" | "part_swap" | "bulk_repair" | "bulk_upgrade"
    pub status: String, // "open" | "in_progress" | "completed" | "cancelled"
    pub priority: String, // "low" | "normal" | "high" | "safety_critical"
    pub summary: String,
    pub armorer_user_id: String,
    pub armorer_name: String,
    pub gauge_readings_json: Option<Value>,
    pub function_check_passed: Option<bool>,
    pub labor_minutes: Option<i64>,
    pub parts_cost: Option<f64>,
    pub detailed_notes: String,
    pub created_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulkRepairUpgradeRequest {
    pub client_op_id: String,
    pub asset_ids: Vec<String>,
    pub work_type: String, // "bulk_repair" | "bulk_upgrade" | "preventive_maintenance"
    pub target_part_code: Option<String>, // Matches component by part_code across selected assets
    pub component_action: String, // "inspect" | "clean" | "repair" | "replace" | "upgrade"
    pub new_manufacturer: Option<String>,
    pub new_part_number: Option<String>,
    pub is_aftermarket: Option<bool>,
    pub old_part_disposition: Option<String>,
    pub summary: String,
    pub detailed_notes: String,
    pub function_check_passed: bool,
    pub signer_pin: Option<String>,
}

// ============================================================================
// SITE-TO-SITE TRANSFERS
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteTransferDto {
    pub id: String,
    pub transfer_number: String,
    pub transfer_type: String, // "temporary" | "permanent"
    pub origin_site_id: String,
    pub origin_site_name: String,
    pub dest_site_id: String,
    pub dest_site_name: String,
    pub status: String, // "pending_origin_approval" | "in_transit" | "active_temp" | "completed" | "returned" | "discrepancy" | "cancelled"
    pub expires_at: Option<String>,
    pub reminder_days: Vec<i64>,
    pub is_expiring_soon: bool,
    pub is_overdue: bool,
    pub initiator_user_id: String,
    pub initiator_name: String,
    pub initiator_signed_at: String,
    pub origin_approver_user_id: Option<String>,
    pub origin_approver_name: Option<String>,
    pub origin_approved_at: Option<String>,
    pub receiver_user_id: Option<String>,
    pub receiver_name: Option<String>,
    pub received_at: Option<String>,
    pub returned_at: Option<String>,
    pub notes: Option<String>,
    pub items: Vec<SiteTransferItemDto>,
    pub row_version: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteTransferItemDto {
    pub id: String,
    pub transfer_id: String,
    pub asset_id: String,
    pub asset_tag: String,
    pub serial_number: String,
    pub model: String,
    pub dispatched_verified: bool,
    pub received_verified: bool,
    pub returned_verified: bool,
    pub discrepancy_notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTransferRequest {
    pub client_op_id: String,
    pub transfer_type: String, // "temporary" | "permanent"
    pub origin_site_id: String,
    pub dest_site_id: String,
    pub asset_ids: Vec<String>,
    pub expires_at: Option<String>,
    pub reminder_days: Option<Vec<i64>>,
    pub notes: Option<String>,
    pub signer_pin: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignTransferRequest {
    pub client_op_id: String,
    pub transfer_id: String,
    pub row_version: i64,
    pub stage: String, // "origin_approve" | "receive" | "return_temp" | "cancel"
    pub verified_asset_ids: Vec<String>,
    pub dest_location_id: Option<String>,
    pub discrepancy_notes: Option<String>,
    pub notes: Option<String>,
    pub signer_pin: Option<String>,
}

// ============================================================================
// MAINTENANCE SCHEDULES & NOTIFICATIONS
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaintenanceScheduleDto {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub task_instructions: String,
    pub filter_rule_json: FilterRuleGroup,
    pub trigger_type: String, // "calendar" | "round_count" | "checkout_return" | "one_time"
    pub interval_days: Option<i64>,
    pub interval_rounds: Option<i64>,
    pub assigned_user_id: String,
    pub assigned_user_name: String,
    pub active: bool,
    pub matching_asset_count: i64,
    pub pending_task_count: i64,
    pub last_evaluated_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateMaintenanceScheduleRequest {
    pub client_op_id: String,
    pub name: String,
    pub description: Option<String>,
    pub task_instructions: String,
    pub filter_rule_json: FilterRuleGroup,
    pub trigger_type: String,
    pub interval_days: Option<i64>,
    pub interval_rounds: Option<i64>,
    pub assigned_user_id: String,
    pub due_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaintenanceTaskDto {
    pub id: String,
    pub schedule_id: String,
    pub schedule_name: String,
    pub asset_id: String,
    pub asset_tag: String,
    pub asset_model: String,
    pub serial_number: String,
    pub site_name: String,
    pub assigned_user_id: String,
    pub assigned_user_name: String,
    pub task_instructions: String,
    pub due_at: String,
    pub status: String, // "pending" | "in_progress" | "completed" | "overdue" | "waived"
    pub completed_at: Option<String>,
    pub completed_by_name: Option<String>,
    pub completion_notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationDto {
    pub id: String,
    pub user_id: Option<String>,
    pub severity: String, // "info" | "warning" | "critical"
    pub category: String, // "maintenance" | "transfer_expiry" | "overdue_checkout" | "ammo_low" | "audit"
    pub title: String,
    pub message: String,
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    pub read: bool,
    pub created_at: String,
}

// ============================================================================
// AMMUNITION MODULE
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AmmoLotDto {
    pub id: String,
    pub site_id: String,
    pub site_name: String,
    pub location_id: Option<String>,
    pub caliber_id: Option<String>,
    pub caliber_name: String,
    pub manufacturer_name: String,
    pub product_name: String,
    pub grain_weight: Option<f64>,
    pub bullet_type: String,
    pub lot_number: String,
    pub qty_rounds: i64,
    pub rounds_per_box: i64,
    pub low_stock_threshold: i64,
    pub is_low_stock: bool,
    pub cost_per_round: Option<f64>,
    pub expiration_date: Option<String>,
    pub notes: Option<String>,
    pub row_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateAmmoLotRequest {
    pub client_op_id: String,
    pub site_id: String,
    pub location_id: Option<String>,
    pub caliber_id: Option<String>,
    pub caliber_name: String,
    pub manufacturer_name: String,
    pub product_name: String,
    pub grain_weight: Option<f64>,
    pub bullet_type: String,
    pub lot_number: String,
    pub qty_rounds: i64,
    pub rounds_per_box: Option<i64>,
    pub low_stock_threshold: Option<i64>,
    pub cost_per_round: Option<f64>,
    pub expiration_date: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdjustAmmoRequest {
    pub client_op_id: String,
    pub ammo_lot_id: String,
    pub row_version: i64,
    pub action: String, // "receive" | "issue" | "range_consume" | "adjust"
    pub delta_rounds: i64,
    pub recipient_name: Option<String>,
    pub linked_asset_id: Option<String>,
    pub increment_asset_rounds: bool,
    pub notes: Option<String>,
}

// ============================================================================
// AUDIT LEDGER & INTEGRITY
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntryDto {
    pub seq_id: i64,
    pub event_uuid: String,
    pub occurred_at: String,
    pub actor_user_id: String,
    pub actor_name: String,
    pub actor_auth_mode: String,
    pub site_id: Option<String>,
    pub action_type: String,
    pub entity_type: String,
    pub entity_id: String,
    pub batch_id: Option<String>,
    pub summary: String,
    pub before_json: Option<String>,
    pub after_json: Option<String>,
    pub reason_notes: Option<String>,
    pub workstation_id: String,
    pub prev_hash: String,
    pub entry_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditVerificationReport {
    pub valid: bool,
    pub total_entries_checked: i64,
    pub first_seq_id: Option<i64>,
    pub last_seq_id: Option<i64>,
    pub head_hash: Option<String>,
    pub broken_seq_ids: Vec<i64>,
    pub verified_at: String,
    pub message: String,
}

// ============================================================================
// IMPORT / EXPORT / REPORTS / BARCODES / VISUALIZATIONS
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpreadsheetPreview {
    pub file_path: String,
    pub file_name: String,
    pub sheets: Vec<String>,
    pub selected_sheet: String,
    pub headers: Vec<String>,
    pub sample_rows: Vec<Vec<String>>,
    pub total_rows: usize,
    pub suggested_mapping: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteImportRequest {
    pub client_op_id: String,
    pub file_path: String,
    pub sheet_name: Option<String>,
    pub header_row_index: usize,
    pub target_site_id: String,
    pub field_mapping: std::collections::HashMap<String, String>, // source_header -> system_field
    pub deduplicate_by_serial: bool,
    pub auto_assign_blueprint: bool,
    pub save_preset_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResultDto {
    pub batch_id: String,
    pub rows_processed: usize,
    pub imported_count: usize,
    pub skipped_duplicates: usize,
    pub error_rows: Vec<ImportRowError>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportRowError {
    pub row_number: usize,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomReportConfig {
    pub id: Option<String>,
    pub name: String,
    pub domain: String, // "assets" | "repairs" | "custody" | "transfers" | "maintenance" | "audit" | "ammo" | "bom"
    pub columns: Vec<String>,
    pub filter_ast: Option<FilterRuleGroup>,
    pub group_by: Option<String>,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>,
    pub header_title: Option<String>,
    pub include_signature_block: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardAnalyticsDto {
    pub total_assets: i64,
    pub in_vault: i64,
    pub checked_out: i64,
    pub in_repair: i64,
    pub in_transit_or_temp: i64,
    pub retired: i64,
    pub overdue_checkouts: i64,
    pub expiring_transfers: i64,
    pub overdue_maintenance: i64,
    pub low_stock_ammo_lots: i64,
    pub by_site: Vec<NamedCount>,
    pub by_category: Vec<NamedCount>,
    pub by_caliber: Vec<NamedCount>,
    pub by_manufacturer: Vec<NamedCount>,
    pub relational_flows: Vec<RelationalFlowEdge>,
    pub active_temp_transfers: Vec<SiteTransferDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NamedCount {
    pub label: String,
    pub id: Option<String>,
    pub count: i64,
    pub secondary_count: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelationalFlowEdge {
    pub source_type: String,
    pub source_label: String,
    pub target_type: String,
    pub target_label: String,
    pub status: String,
    pub count: i64,
}

// ============================================================================
// PRE-POPULATED ASSET PATTERNS, PHOTOS & ATTACHMENTS
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetPatternDto {
    pub id: String,
    pub code: String,
    pub name: String,
    pub category: String,
    pub subcategory: Option<String>,
    pub manufacturer_name: String,
    pub model: String,
    pub caliber_name: Option<String>,
    pub action_type: Option<String>,
    pub barrel_length_in: Option<f64>,
    pub overall_length_in: Option<f64>,
    pub weight_oz: Option<f64>,
    pub finish: Option<String>,
    pub blueprint_id: Option<String>,
    pub nfa_regulated: bool,
    pub notes: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetPhotoDto {
    pub id: String,
    pub asset_id: String,
    pub file_name: String,
    pub mime_type: String,
    pub byte_size: i64,
    pub sha256: String,
    pub caption: Option<String>,
    pub photo_type: String, // "general" | "serial_number" | "damage" | "repair" | "custody" | "audit"
    pub captured_by_user_id: String,
    pub captured_by_name: String,
    pub source_device: String, // "desktop" | "mobile"
    pub captured_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadAssetPhotoRequest {
    pub client_op_id: String,
    pub asset_id: String,
    pub file_name: String,
    pub mime_type: String,
    pub data_base64: String,
    pub caption: Option<String>,
    pub photo_type: Option<String>,
    pub source_device: Option<String>,
}

// ============================================================================
// LAN MOBILE COMPANION SERVER & MULTI-DESKTOP SYNC ENGINE
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanServerInfoDto {
    pub has_deployment_relay: bool,
    pub tailscale_installed: bool,
    pub running: bool,
    pub mode: String, // "standalone" | "server" | "client" | "peer_mesh"
    pub node_id: String,
    pub workstation_id: String,
    pub port: u16,
    pub discovery_port: u16,
    pub local_ips: Vec<String>,
    pub primary_url: Option<String>,
    pub mobile_url: Option<String>,
    pub pairing_qr_svg: Option<String>,
    pub auto_sync_enabled: bool,
    pub sync_interval_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncPeerDto {
    pub node_id: String,
    pub name: String,
    pub url: String,
    pub discovery_source: String, // "lan_auto" | "manual"
    pub status: String, // "online" | "offline" | "syncing" | "error"
    pub last_seen_at: Option<String>,
    pub last_sync_at: Option<String>,
    pub last_pulled_seq: i64,
    pub last_pushed_seq: i64,
    pub remote_asset_count: Option<i64>,
    pub last_error: Option<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncOperationDto {
    pub seq_id: i64,
    pub op_id: String,
    pub origin_node_id: String,
    pub hlc_ts: String,
    pub entity_type: String,
    pub entity_id: String,
    pub natural_key: Option<String>,
    pub op_type: String, // "upsert_asset" | "custody_checkout" | "custody_checkin" | "upsert_site" | "upsert_user" | "bom_action" | "transfer_upsert" | "ammo_upsert" | "photo_upload" | "spot_check"
    pub actor_user_id: String,
    pub actor_name: String,
    pub payload_json: Value,
    pub payload_sha256: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConflictDto {
    pub id: String,
    pub op_id: String,
    pub peer_node_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub natural_key: Option<String>,
    pub resolution: String, // "dedup_merged" | "hlc_remote_won" | "hlc_local_won" | "manual_review"
    pub summary: String,
    pub local_snapshot_json: Option<Value>,
    pub remote_snapshot_json: Option<Value>,
    pub resolved: bool,
    pub occurred_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncRunSummaryDto {
    pub peers_contacted: usize,
    pub peers_succeeded: usize,
    pub ops_pushed: usize,
    pub ops_pulled: usize,
    pub ops_applied: usize,
    pub ops_deduplicated: usize,
    pub conflicts_logged: usize,
    pub photos_synced: usize,
    pub errors: Vec<String>,
    pub completed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileSyncMutation {
    pub client_op_id: String,
    pub queued_at: String,
    pub device_name: String,
    pub kind: String, // "checkout" | "checkin" | "quick_register" | "photo_upload" | "component_action" | "spot_check" | "maintenance_complete" | "ammo_adjust"
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileSyncBatchRequest {
    pub device_id: String,
    pub device_name: String,
    pub mutations: Vec<MobileSyncMutation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileSyncItemResult {
    pub client_op_id: String,
    pub ok: bool,
    pub deduplicated: bool,
    pub message: String,
    pub entity_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileSyncBatchResponse {
    pub processed_at: String,
    pub results: Vec<MobileSyncItemResult>,
}

// ============================================================================
// TIME-BOXED EPHEMERAL MOBILE INVENTORY SESSION & REVERSE PROXY
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartMobileSessionRequest {
    pub idle_timeout_minutes: u64, // Default 60, range 5..=480
    pub require_pin: bool,
    pub wipe_cache_on_end: bool,
    pub proxy_mode: String, // "direct_lan" | "relay_ws" | "cloudflared" | "custom_proxy_url"
    pub proxy_url: Option<String>, // Relay base URL (e.g. https://relay.example.org) or custom proxy base URL
    pub relay_secret: Option<String>,
    pub allow_multiple_devices: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingPairingDeviceDto {
    pub pending_id: String,
    pub device_id: String,
    pub device_name: String,
    pub remote_ip: String,
    pub user_agent: String,
    pub verification_code: String, // 6-digit SAS code e.g. "482-917"
    pub requested_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedMobileDeviceDto {
    pub device_id: String,
    pub device_name: String,
    pub remote_ip: String,
    pub approved_at: String,
    pub approved_by: String,
    pub pin_unlocked: bool,
    pub last_seen_at: String,
    pub synced_ops_count: u64,
    pub e2e_encrypted: bool,
    pub peer_id: Option<String>,
    pub peer_offer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MobileSessionStatusDto {
    pub active: bool,
    pub session_id: Option<String>,
    pub ephemeral_slug: Option<String>,
    pub host_user_name: Option<String>,
    pub proxy_mode: String,
    pub proxy_connected: bool,
    pub proxy_public_url: Option<String>,
    pub proxy_error: Option<String>,
    pub allow_multiple_devices: bool,
    pub pairing_open: bool,
    pub pairing_page_requested: bool,
    pub pairing_url: Option<String>,
    pub pairing_qr_svg: Option<String>,
    pub pairing_expires_at: Option<String>,
    pub require_pin: bool,
    pub wipe_cache_on_end: bool,
    pub idle_timeout_minutes: u64,
    pub idle_seconds_remaining: u64,
    pub started_at: Option<String>,
    pub last_activity_at: Option<String>,
    pub pending_devices: Vec<PendingPairingDeviceDto>,
    pub paired_devices: Vec<PairedMobileDeviceDto>,
    pub failed_pin_attempts: u32,
}
