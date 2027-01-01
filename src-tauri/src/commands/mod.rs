use chrono::Utc;
use rusqlite::params;
use serde_json::Value;
use tauri::State;
use uuid::Uuid;

use crate::audit::ledger::{
    self, append_audit_entry, check_idempotency, record_idempotency, AuditWriteParams,
};
use crate::audit::verifier;
use crate::auth::{
    entra,
    local::{self, full_name},
    rbac::{require_permission, Permission},
};
use crate::db::{begin_immediate, set_config};
use crate::domain::{
    ammo, analytics, assets, attachments, bom, maintenance, repairs, sites, transfers,
};
use crate::error::{AppError, AppResult};
use crate::io::{barcode, excel_export, pdf_reports, spreadsheet_import};
use crate::models::*;
use crate::sync::{engine as sync_engine, lan_hub};
use crate::AppState;

// ============================================================================
// SYSTEM & AUTHENTICATION
// ============================================================================

#[tauri::command]
pub fn get_system_status(state: State<'_, AppState>) -> AppResult<SystemStatus> {
    let conn = state.pool.get()?;
    state.build_system_status(&conn)
}

#[tauri::command]
pub fn complete_onboarding(
    state: State<'_, AppState>,
    req: OnboardingSetupRequest,
) -> AppResult<SystemStatus> {
    let mut conn = state.pool.get()?;
    let (admin_user, _site_id) =
        local::complete_onboarding(&mut conn, req, &state.workstation_id)?;
    state.set_user(Some(admin_user));
    state.build_system_status(&conn)
}

#[tauri::command]
pub fn login_local(
    state: State<'_, AppState>,
    username: String,
    password: String,
) -> AppResult<UserDto> {
    let mut conn = state.pool.get()?;
    let user = local::login_local(&mut conn, &username, &password, &state.workstation_id)?;
    state.set_user(Some(user.clone()));
    Ok(user)
}

#[tauri::command]
pub fn login_pin(
    state: State<'_, AppState>,
    username: String,
    pin: String,
) -> AppResult<UserDto> {
    let mut conn = state.pool.get()?;
    let user = local::login_pin(&mut conn, &username, &pin, &state.workstation_id)?;
    state.set_user(Some(user.clone()));
    Ok(user)
}

#[tauri::command]
pub fn logout(state: State<'_, AppState>) -> AppResult<()> {
    if let Some(actor) = state.current_user.read().clone() {
        if let Ok(mut conn) = state.pool.get() {
            if let Ok(tx) = begin_immediate(&mut conn) {
                let actor_name = full_name(&actor);
                let _ = append_audit_entry(
                    &tx,
                    AuditWriteParams {
                        actor_user_id: &actor.id,
                        actor_name: &actor_name,
                        actor_auth_mode: &actor.auth_source,
                        signature_hash: None,
                        site_id: actor.default_site_id.as_deref(),
                        action_type: "USER_LOGOUT",
                        entity_type: "user",
                        entity_id: &actor.id,
                        batch_id: None,
                        summary: &format!("User '{}' signed out", actor.username),
                        before_json: None,
                        after_json: None,
                        reason_notes: None,
                        workstation_id: &state.workstation_id,
                    },
                );
                let _ = tx.commit();
            }
        }
    }
    state.set_user(None);
    Ok(())
}

#[tauri::command]
pub fn get_entra_config(state: State<'_, AppState>) -> AppResult<EntraConfigDto> {
    let conn = state.pool.get()?;
    entra::get_entra_config(&conn)
}

#[tauri::command]
pub fn save_entra_config(
    state: State<'_, AppState>,
    cfg: EntraConfigDto,
) -> AppResult<EntraConfigDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    entra::save_entra_config(&mut conn, &actor, cfg, &state.workstation_id)
}

#[tauri::command]
pub async fn start_entra_login(state: State<'_, AppState>) -> AppResult<UserDto> {
    let user = entra::start_entra_login(&state.pool, &state.workstation_id).await?;
    state.set_user(Some(user.clone()));
    Ok(user)
}

#[tauri::command]
pub fn list_users(state: State<'_, AppState>) -> AppResult<Vec<UserDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    local::list_users(&conn)
}

#[tauri::command]
pub fn create_user(state: State<'_, AppState>, req: CreateUserRequest) -> AppResult<UserDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    local::create_user(&mut conn, &actor, req, &state.workstation_id)
}

#[tauri::command]
pub fn update_user(state: State<'_, AppState>, req: UpdateUserRequest) -> AppResult<UserDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    let updated = local::update_user(&mut conn, &actor, req, &state.workstation_id)?;
    if actor.id == updated.id {
        state.set_user(Some(updated.clone()));
    }
    Ok(updated)
}

// ============================================================================
// SITES, LOCATIONS & GROUPS
// ============================================================================

#[tauri::command]
pub fn list_sites(state: State<'_, AppState>) -> AppResult<Vec<SiteDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    sites::list_sites(&conn)
}

#[tauri::command]
pub fn create_site(state: State<'_, AppState>, req: CreateSiteRequest) -> AppResult<SiteDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    sites::create_site(&mut conn, &actor, req, &state.workstation_id)
}

#[tauri::command]
pub fn update_site(state: State<'_, AppState>, req: UpdateSiteRequest) -> AppResult<SiteDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    sites::update_site(&mut conn, &actor, req, &state.workstation_id)
}

#[tauri::command]
pub fn list_site_locations(
    state: State<'_, AppState>,
    site_id: String,
) -> AppResult<Vec<SiteLocationDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    sites::list_site_locations(&conn, &site_id)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn create_site_location(
    state: State<'_, AppState>,
    site_id: String,
    parent_id: Option<String>,
    location_type: String,
    name: String,
    code: String,
    capacity: Option<i64>,
) -> AppResult<SiteLocationDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    sites::create_site_location(
        &mut conn,
        &actor,
        site_id,
        parent_id,
        location_type,
        name,
        code,
        capacity,
        &state.workstation_id,
    )
}

#[tauri::command]
pub fn list_asset_groups(
    state: State<'_, AppState>,
    site_id: Option<String>,
) -> AppResult<Vec<AssetGroupDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    sites::list_asset_groups(&conn, site_id)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn create_asset_group(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
    site_id: Option<String>,
    group_type: String,
    filter_rule_json: Option<Value>,
    asset_ids: Vec<String>,
) -> AppResult<AssetGroupDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    sites::create_asset_group(
        &mut conn,
        &actor,
        name,
        description,
        site_id,
        group_type,
        filter_rule_json,
        asset_ids,
        &state.workstation_id,
    )
}

// ============================================================================
// CATALOGS
// ============================================================================

#[tauri::command]
pub fn list_calibers(state: State<'_, AppState>) -> AppResult<Vec<CaliberDto>> {
    let conn = state.pool.get()?;
    sites::list_calibers(&conn)
}

#[tauri::command]
pub fn list_manufacturers(state: State<'_, AppState>) -> AppResult<Vec<ManufacturerDto>> {
    let conn = state.pool.get()?;
    sites::list_manufacturers(&conn)
}

#[tauri::command]
pub fn add_custom_caliber(
    state: State<'_, AppState>,
    name: String,
    category: String,
    aliases: Vec<String>,
) -> AppResult<CaliberDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    sites::add_custom_caliber(&mut conn, &actor, name, category, aliases, &state.workstation_id)
}

#[tauri::command]
pub fn add_custom_manufacturer(
    state: State<'_, AppState>,
    name: String,
    category: String,
    country: Option<String>,
) -> AppResult<ManufacturerDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    sites::add_custom_manufacturer(
        &mut conn,
        &actor,
        name,
        category,
        country,
        &state.workstation_id,
    )
}

// ============================================================================
// ASSETS & CUSTODY
// ============================================================================

#[tauri::command]
pub fn query_assets(
    state: State<'_, AppState>,
    req: AssetQueryRequest,
) -> AppResult<AssetQueryResponse> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    assets::query_assets(&conn, req)
}

#[tauri::command]
pub fn get_asset(state: State<'_, AppState>, id: String) -> AppResult<AssetDto> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    assets::get_asset(&conn, &id)
}

#[tauri::command]
pub fn lookup_asset_by_barcode(
    state: State<'_, AppState>,
    code: String,
) -> AppResult<Option<AssetDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    assets::lookup_asset_by_barcode(&conn, &code)
}

#[tauri::command]
pub fn create_asset(state: State<'_, AppState>, req: CreateAssetRequest) -> AppResult<AssetDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    assets::create_asset(&mut conn, &actor, req, &state.workstation_id)
}

#[tauri::command]
pub fn update_asset(state: State<'_, AppState>, req: UpdateAssetRequest) -> AppResult<AssetDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    assets::update_asset(&mut conn, &actor, req, &state.workstation_id)
}

#[tauri::command]
pub fn retire_asset(
    state: State<'_, AppState>,
    client_op_id: String,
    id: String,
    row_version: i64,
    reason: String,
) -> AppResult<AssetDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    assets::retire_asset(
        &mut conn,
        &actor,
        client_op_id,
        id,
        row_version,
        reason,
        &state.workstation_id,
    )
}

#[tauri::command]
pub fn checkout_assets(
    state: State<'_, AppState>,
    req: CheckOutRequest,
) -> AppResult<Vec<CustodyTransactionDto>> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    assets::checkout_assets(&mut conn, &actor, req, &state.workstation_id)
}

#[tauri::command]
pub fn checkin_assets(
    state: State<'_, AppState>,
    req: CheckInRequest,
) -> AppResult<Vec<CustodyTransactionDto>> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    assets::checkin_assets(&mut conn, &actor, req, &state.workstation_id)
}

#[tauri::command]
pub fn list_custody_history(
    state: State<'_, AppState>,
    asset_id: Option<String>,
    limit: Option<i64>,
) -> AppResult<Vec<CustodyTransactionDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    assets::list_custody_history(&conn, asset_id, limit)
}

// ============================================================================
// BOM & REPAIRS
// ============================================================================

#[tauri::command]
pub fn list_bom_blueprints(state: State<'_, AppState>) -> AppResult<Vec<BomBlueprintDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    bom::list_blueprints(&conn)
}

#[tauri::command]
pub fn get_bom_blueprint_nodes(
    state: State<'_, AppState>,
    blueprint_id: String,
) -> AppResult<Vec<BomBlueprintNodeDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    bom::get_blueprint_nodes(&conn, &blueprint_id)
}

#[tauri::command]
pub fn get_asset_bom(
    state: State<'_, AppState>,
    asset_id: String,
    include_historical: bool,
) -> AppResult<Vec<AssetComponentDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    bom::get_asset_bom(&conn, &asset_id, include_historical)
}

#[tauri::command]
pub fn get_asset_bom_at_date(
    state: State<'_, AppState>,
    asset_id: String,
    as_of_iso: String,
) -> AppResult<Vec<AssetComponentDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    bom::get_asset_bom_at_date(&conn, &asset_id, &as_of_iso)
}

#[tauri::command]
pub fn assign_blueprint_to_asset(
    state: State<'_, AppState>,
    client_op_id: String,
    asset_id: String,
    blueprint_id: String,
) -> AppResult<Vec<AssetComponentDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::BomAndRepairs)?;
    let mut conn = state.pool.get()?;
    bom::assign_blueprint_to_asset(
        &mut conn,
        &actor,
        &state.workstation_id,
        &client_op_id,
        &asset_id,
        &blueprint_id,
    )
}

#[tauri::command]
pub fn perform_component_action(
    state: State<'_, AppState>,
    req: ComponentActionRequest,
) -> AppResult<RepairWorkOrderDto> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::BomAndRepairs)?;
    let mut conn = state.pool.get()?;
    bom::perform_component_action(&mut conn, &actor, &state.workstation_id, req)
}

#[tauri::command]
pub fn get_component_history(
    state: State<'_, AppState>,
    asset_id: String,
) -> AppResult<Vec<ComponentHistoryDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    bom::get_component_history(&conn, &asset_id)
}

#[tauri::command]
pub fn list_repair_work_orders(
    state: State<'_, AppState>,
    asset_id: Option<String>,
    limit: Option<i64>,
) -> AppResult<Vec<RepairWorkOrderDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    repairs::list_repair_work_orders(&conn, asset_id.as_deref(), limit.unwrap_or(200))
}

#[tauri::command]
pub fn execute_bulk_repair_upgrade(
    state: State<'_, AppState>,
    req: BulkRepairUpgradeRequest,
) -> AppResult<Vec<RepairWorkOrderDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::BomAndRepairs)?;
    let mut conn = state.pool.get()?;
    repairs::execute_bulk_repair_upgrade(&mut conn, &actor, &state.workstation_id, req)
}

// ============================================================================
// SITE-TO-SITE TRANSFERS
// ============================================================================

#[tauri::command]
pub fn list_transfers(
    state: State<'_, AppState>,
    site_id: Option<String>,
    status: Option<String>,
) -> AppResult<Vec<SiteTransferDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    transfers::list_transfers(&conn, site_id, status)
}

#[tauri::command]
pub fn create_transfer(
    state: State<'_, AppState>,
    req: CreateTransferRequest,
) -> AppResult<SiteTransferDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    transfers::create_transfer(&mut conn, &actor, req, &state.workstation_id)
}

#[tauri::command]
pub fn sign_transfer(
    state: State<'_, AppState>,
    req: SignTransferRequest,
) -> AppResult<SiteTransferDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    transfers::sign_transfer(&mut conn, &actor, req, &state.workstation_id)
}

// ============================================================================
// MAINTENANCE & NOTIFICATIONS
// ============================================================================

#[tauri::command]
pub fn list_maintenance_schedules(
    state: State<'_, AppState>,
) -> AppResult<Vec<MaintenanceScheduleDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    maintenance::list_maintenance_schedules(&conn)
}

#[tauri::command]
pub fn create_maintenance_schedule(
    state: State<'_, AppState>,
    req: CreateMaintenanceScheduleRequest,
) -> AppResult<MaintenanceScheduleDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    maintenance::create_maintenance_schedule(&mut conn, &actor, req, &state.workstation_id)
}

#[tauri::command]
pub fn evaluate_maintenance_schedules(state: State<'_, AppState>) -> AppResult<i64> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let mut conn = state.pool.get()?;
    maintenance::evaluate_maintenance_schedules(&mut conn)
}

#[tauri::command]
pub fn list_maintenance_tasks(
    state: State<'_, AppState>,
    assigned_user_id: Option<String>,
    status: Option<String>,
) -> AppResult<Vec<MaintenanceTaskDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    maintenance::list_maintenance_tasks(&conn, assigned_user_id, status)
}

#[tauri::command]
pub fn complete_maintenance_task(
    state: State<'_, AppState>,
    client_op_id: String,
    task_id: String,
    notes: String,
) -> AppResult<MaintenanceTaskDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    maintenance::complete_maintenance_task(
        &mut conn,
        &actor,
        client_op_id,
        task_id,
        notes,
        &state.workstation_id,
    )
}

#[tauri::command]
pub fn list_notifications(
    state: State<'_, AppState>,
    unread_only: bool,
) -> AppResult<Vec<NotificationDto>> {
    let actor = state.require_user()?;
    let conn = state.pool.get()?;
    maintenance::list_notifications(&conn, Some(&actor.id), unread_only)
}

#[tauri::command]
pub fn mark_notification_read(
    state: State<'_, AppState>,
    notification_id: String,
) -> AppResult<()> {
    let _actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    maintenance::mark_notification_read(&mut conn, &notification_id)
}

// ============================================================================
// AMMUNITION
// ============================================================================

#[tauri::command]
pub fn list_ammo_lots(
    state: State<'_, AppState>,
    site_id: Option<String>,
) -> AppResult<Vec<AmmoLotDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    ammo::list_ammo_lots(&conn, site_id)
}

#[tauri::command]
pub fn create_ammo_lot(
    state: State<'_, AppState>,
    req: CreateAmmoLotRequest,
) -> AppResult<AmmoLotDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    ammo::create_ammo_lot(&mut conn, &actor, req, &state.workstation_id)
}

#[tauri::command]
pub fn adjust_ammo_lot(
    state: State<'_, AppState>,
    req: AdjustAmmoRequest,
) -> AppResult<AmmoLotDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    ammo::adjust_ammo_lot(&mut conn, &actor, req, &state.workstation_id)
}

// ============================================================================
// AUDIT & INTEGRITY
// ============================================================================

#[tauri::command]
pub fn query_audit_ledger(
    state: State<'_, AppState>,
    entity_type: Option<String>,
    entity_id: Option<String>,
    action_type: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> AppResult<Vec<AuditEntryDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ViewAudit)?;
    let conn = state.pool.get()?;
    ledger::query_audit_ledger(&conn, entity_type, entity_id, action_type, limit, offset)
}

#[tauri::command]
pub fn verify_audit_integrity(state: State<'_, AppState>) -> AppResult<AuditVerificationReport> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ViewAudit)?;
    let conn = state.pool.get()?;
    verifier::verify_audit_integrity(&conn)
}

// ============================================================================
// SPREADSHEET IMPORT, REPORTS, BARCODES, ANALYTICS & LAN HUB
// ============================================================================

#[tauri::command]
pub fn preview_spreadsheet(
    state: State<'_, AppState>,
    file_path: String,
    sheet_name: Option<String>,
    header_row_index: Option<usize>,
) -> AppResult<SpreadsheetPreview> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ManageAssets)?;
    spreadsheet_import::preview_spreadsheet(&file_path, sheet_name.as_deref(), header_row_index)
}

#[tauri::command]
pub fn execute_spreadsheet_import(
    state: State<'_, AppState>,
    req: ExecuteImportRequest,
) -> AppResult<ImportResultDto> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ManageAssets)?;
    let mut conn = state.pool.get()?;
    spreadsheet_import::execute_spreadsheet_import(&mut conn, &actor, &state.workstation_id, req)
}

#[tauri::command]
pub fn list_import_presets(state: State<'_, AppState>) -> AppResult<Vec<(String, Value)>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    spreadsheet_import::list_import_presets(&conn)
}

#[tauri::command]
pub fn export_filtered_assets(
    state: State<'_, AppState>,
    mut req: AssetQueryRequest,
    format: String,
    output_path: String,
) -> AppResult<String> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ExportReports)?;
    let conn = state.pool.get()?;
    req.limit = Some(5000);
    req.offset = Some(0);
    let query_res = assets::query_assets(&conn, req)?;
    match format.trim().to_lowercase().as_str() {
        "xlsx" | "excel" => excel_export::export_assets_xlsx(&query_res.items, &output_path),
        "csv" => excel_export::export_assets_csv(&query_res.items, &output_path),
        "json" => excel_export::export_assets_json(&query_res.items, &output_path),
        "pdf" => pdf_reports::export_assets_pdf(
            &query_res.items,
            "Armory Tracker — Asset Inventory Report",
            &output_path,
        ),
        other => Err(AppError::Validation(format!(
            "Unsupported export format '{other}'; expected xlsx, csv, json, or pdf"
        ))),
    }
}

#[tauri::command]
pub fn run_custom_report(
    state: State<'_, AppState>,
    config: CustomReportConfig,
    format: String,
    output_path: String,
) -> AppResult<String> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ExportReports)?;
    let conn = state.pool.get()?;
    match format.trim().to_lowercase().as_str() {
        "xlsx" | "excel" => excel_export::export_custom_report_xlsx(&conn, &config, &output_path),
        "csv" => excel_export::export_custom_report_csv(&conn, &config, &output_path),
        "json" => excel_export::export_custom_report_json(&conn, &config, &output_path),
        "pdf" => pdf_reports::export_custom_report_pdf(&conn, &config, &output_path),
        other => Err(AppError::Validation(format!(
            "Unsupported report format '{other}'; expected xlsx, csv, json, or pdf"
        ))),
    }
}

#[tauri::command]
pub fn list_report_templates(state: State<'_, AppState>) -> AppResult<Vec<CustomReportConfig>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    let mut stmt = conn.prepare(
        "SELECT id, name, config_json FROM report_templates ORDER BY name ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, name, raw) = row?;
        if let Ok(mut cfg) = serde_json::from_str::<CustomReportConfig>(&raw) {
            cfg.id = Some(id);
            cfg.name = name;
            out.push(cfg);
        }
    }
    Ok(out)
}

#[tauri::command]
pub fn save_report_template(
    state: State<'_, AppState>,
    mut config: CustomReportConfig,
) -> AppResult<CustomReportConfig> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ExportReports)?;
    let clean_name = config.name.trim().to_string();
    if clean_name.is_empty() {
        return Err(AppError::Validation(
            "Report template name is required".to_string(),
        ));
    }
    config.name = clean_name.clone();

    let mut conn = state.pool.get()?;
    let tx = begin_immediate(&mut conn)?;
    let id = config
        .id
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| Uuid::now_v7().to_string());
    config.id = Some(id.clone());
    let cfg_json = serde_json::to_string(&config)?;
    let now = Utc::now().to_rfc3339();

    tx.execute(
        "INSERT INTO report_templates (id, name, config_json, created_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(name) DO UPDATE SET config_json = excluded.config_json",
        params![id, clean_name, cfg_json, now],
    )?;

    let actor_name = full_name(&actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: actor.default_site_id.as_deref(),
            action_type: "REPORT_TEMPLATE_SAVE",
            entity_type: "report_template",
            entity_id: &id,
            batch_id: None,
            summary: &format!("Saved report template '{}'", clean_name),
            before_json: None,
            after_json: Some(cfg_json),
            reason_notes: None,
            workstation_id: &state.workstation_id,
        },
    )?;
    tx.commit()?;
    Ok(config)
}

#[tauri::command]
pub fn export_transfer_manifest_pdf(
    state: State<'_, AppState>,
    transfer_id: String,
    output_path: String,
) -> AppResult<String> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ExportReports)?;
    let conn = state.pool.get()?;
    pdf_reports::export_transfer_manifest_pdf(&conn, &transfer_id, &output_path)
}

#[tauri::command]
pub fn export_custody_receipt_pdf(
    state: State<'_, AppState>,
    asset_id: String,
    output_path: String,
) -> AppResult<String> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ExportReports)?;
    let conn = state.pool.get()?;
    pdf_reports::export_custody_receipt_pdf(&conn, &asset_id, &output_path)
}

#[tauri::command]
pub fn generate_barcode_labels_svg(
    state: State<'_, AppState>,
    asset_ids: Vec<String>,
) -> AppResult<String> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    barcode::generate_barcode_labels_svg(&conn, &asset_ids)
}

#[tauri::command]
pub fn get_dashboard_analytics(
    state: State<'_, AppState>,
    site_id: Option<String>,
) -> AppResult<DashboardAnalyticsDto> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    analytics::get_dashboard_analytics(&conn, site_id)
}

#[tauri::command]
pub async fn configure_lan_hub(
    state: State<'_, AppState>,
    mode: String,
    port: u16,
    remote_url: Option<String>,
) -> AppResult<SystemStatus> {
    let actor = state.require_user()?;
    lan_hub::configure_lan_hub(
        &state.pool,
        &state.photos_dir,
        &state.node_id,
        &state.lan_hub,
        state.mobile_session.clone(),
        &actor,
        mode,
        port,
        remote_url,
        true,
        60,
        &state.workstation_id,
    )
    .await?;
    let conn = state.pool.get()?;
    state.build_system_status(&conn)
}

#[tauri::command]
pub fn load_sample_data(
    state: State<'_, AppState>,
    client_op_id: String,
) -> AppResult<SystemStatus> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ManageSystem)?;
    let mut conn = state.pool.get()?;

    let already_done = {
        let tx = begin_immediate(&mut conn)?;
        check_idempotency(&tx, &client_op_id)?.is_some()
    };

    if !already_done {
        let default_site_id: String = conn.query_row(
            "SELECT id FROM sites WHERE active = 1 ORDER BY created_at ASC LIMIT 1",
            [],
            |r| r.get(0),
        )?;
        let actor_name = full_name(&actor);
        crate::db::seed::seed_sample_data(
            &mut conn,
            &actor.id,
            &actor_name,
            &default_site_id,
            &state.workstation_id,
        )?;
        let tx = begin_immediate(&mut conn)?;
        record_idempotency(&tx, &client_op_id, r#"{"loaded":true}"#)?;
        tx.commit()?;
    }

    state.build_system_status(&conn)
}

// ============================================================================
// PHASE 2: PATTERNS, PHOTO ATTACHMENTS, MOBILE COMPANION & MULTI-DESKTOP SYNC
// ============================================================================

#[tauri::command]
pub fn list_asset_patterns(
    state: State<'_, AppState>,
    category: Option<String>,
    search: Option<String>,
) -> AppResult<Vec<AssetPatternDto>> {
    let conn = state.pool.get()?;
    sites::list_asset_patterns(&conn, category.as_deref(), search.as_deref())
}

#[tauri::command]
pub fn upload_asset_photo(
    state: State<'_, AppState>,
    req: UploadAssetPhotoRequest,
) -> AppResult<AssetPhotoDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    attachments::upload_asset_photo(&mut conn, &state.photos_dir, &actor, &state.workstation_id, req)
}

#[tauri::command]
pub fn list_asset_photos(
    state: State<'_, AppState>,
    asset_id: String,
) -> AppResult<Vec<AssetPhotoDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    attachments::list_asset_photos(&conn, &asset_id)
}

#[tauri::command]
pub fn get_asset_photo_data_url(
    state: State<'_, AppState>,
    photo_id: String,
) -> AppResult<String> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    attachments::get_asset_photo_data_url(&conn, &state.photos_dir, &photo_id)
}

#[tauri::command]
pub fn archive_asset_photo(
    state: State<'_, AppState>,
    client_op_id: String,
    photo_id: String,
) -> AppResult<()> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    attachments::archive_asset_photo(&mut conn, &actor, &state.workstation_id, &client_op_id, &photo_id)
}

#[tauri::command]
pub fn get_lan_server_info(state: State<'_, AppState>) -> AppResult<LanServerInfoDto> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    state
        .lan_hub
        .get_server_info(&conn, &state.node_id, &state.workstation_id)
}

#[tauri::command]
pub async fn start_lan_server(
    state: State<'_, AppState>,
    port: u16,
    mode: String,
    auto_sync: bool,
    sync_interval_secs: u64,
) -> AppResult<LanServerInfoDto> {
    let actor = state.require_user()?;
    lan_hub::configure_lan_hub(
        &state.pool,
        &state.photos_dir,
        &state.node_id,
        &state.lan_hub,
        state.mobile_session.clone(),
        &actor,
        mode,
        port,
        None,
        auto_sync,
        sync_interval_secs,
        &state.workstation_id,
    )
    .await?;
    let conn = state.pool.get()?;
    state
        .lan_hub
        .get_server_info(&conn, &state.node_id, &state.workstation_id)
}

#[tauri::command]
pub fn stop_lan_server(state: State<'_, AppState>) -> AppResult<LanServerInfoDto> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ManageSystem)?;
    state.lan_hub.stop();
    let mut conn = state.pool.get()?;
    let tx = begin_immediate(&mut conn)?;
    set_config(&tx, "lan_hub_mode", "standalone")?;
    tx.commit()?;
    state
        .lan_hub
        .get_server_info(&conn, &state.node_id, &state.workstation_id)
}

#[tauri::command]
pub fn list_sync_peers(state: State<'_, AppState>) -> AppResult<Vec<SyncPeerDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ReadInventory)?;
    let conn = state.pool.get()?;
    sync_engine::list_sync_peers(&conn)
}

#[tauri::command]
pub async fn add_sync_peer(
    state: State<'_, AppState>,
    name: String,
    url: String,
) -> AppResult<SyncPeerDto> {
    let actor = state.require_user()?;
    sync_engine::add_sync_peer(&state.pool, &actor, name, url, &state.workstation_id).await
}

#[tauri::command]
pub fn remove_sync_peer(state: State<'_, AppState>, node_id: String) -> AppResult<()> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    sync_engine::remove_sync_peer(&mut conn, &actor, &node_id, &state.workstation_id)
}

#[tauri::command]
pub async fn trigger_sync_now(
    state: State<'_, AppState>,
    peer_node_id: Option<String>,
) -> AppResult<SyncRunSummaryDto> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ManageAssets)?;
    sync_engine::trigger_sync_all(
        &state.pool,
        &state.photos_dir,
        &state.node_id,
        &state.workstation_id,
        peer_node_id.as_deref(),
    )
    .await
}

#[tauri::command]
pub fn list_sync_conflicts(
    state: State<'_, AppState>,
    unresolved_only: bool,
) -> AppResult<Vec<SyncConflictDto>> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::ViewAudit)?;
    let conn = state.pool.get()?;
    sync_engine::list_sync_conflicts(&conn, unresolved_only)
}

#[tauri::command]
pub fn resolve_sync_conflict(
    state: State<'_, AppState>,
    conflict_id: String,
) -> AppResult<()> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    sync_engine::resolve_sync_conflict(&mut conn, &actor, &conflict_id, &state.workstation_id)
}

// ============================================================================
// PHASE 3: TIME-BOXED ZERO-TRUST MOBILE INVENTORY SESSION & REVERSE PROXY
// ============================================================================

#[tauri::command]
pub async fn mobile_network_profiles(state: State<'_, AppState>) -> AppResult<Value> {
    state.require_user()?;
    #[cfg(windows)]
    {
        let port = if let Some(port) = state.lan_hub.running_port() {
            port
        } else {
            let conn = state.pool.get()?;
            crate::db::get_config(&conn, "lan_hub_port")?
                .and_then(|p| p.parse::<u16>().ok()).unwrap_or(lan_hub::DEFAULT_LAN_PORT)
        };
        // Best effort only. Locked-down workstations can deny policy reads.
        // Never request elevation, run user-provided scripts or change policy.
        if let Some(root) = std::env::var_os("SystemRoot") {
            let shell = std::path::PathBuf::from(root)
                .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
            let mut cmd = tokio::process::Command::new(shell);
            cmd.creation_flags(0x08000000).kill_on_drop(true)
                .args(["-NoProfile", "-NoLogo", "-NonInteractive", "-Command",
                    include_str!("../sync/lan_profiles.ps1")])
                .env("ARMORY_CHECK_EXE", std::env::current_exe()?)
                .env("ARMORY_CHECK_PORT", port.to_string());
            if let Ok(Ok(output)) = tokio::time::timeout(
                std::time::Duration::from_secs(10), cmd.output()
            ).await {
                if output.status.success() {
                    if let Ok(rows) = serde_json::from_slice::<Vec<Value>>(&output.stdout) {
                        return Ok(Value::Array(rows));
                    }
                }
            }
        }
    }
    Ok(Value::Array(Vec::new()))
}

#[tauri::command]
pub fn get_mobile_session_status(state: State<'_, AppState>) -> AppResult<MobileSessionStatusDto> {
    let _actor = state.require_user()?;
    Ok(state.mobile_session.get_status())
}

#[tauri::command]
pub fn answer_mobile_peer(state: State<'_, AppState>, peer_id: String, sdp: String) -> AppResult<()> {
    require_permission(&state.require_user()?, Permission::CustodyOperations)?;
    state.mobile_session.answer_peer(&peer_id, sdp)
}

#[tauri::command]
pub async fn mobile_peer_request(
    state: State<'_, AppState>, peer_id: String, request: lan_hub::PeerRequest,
) -> AppResult<Value> {
    require_permission(&state.require_user()?, Permission::CustodyOperations)?;
    lan_hub::dispatch_peer_request(&state, &peer_id, request).await
}

#[tauri::command]
pub async fn start_mobile_session(
    state: State<'_, AppState>,
    mut req: StartMobileSessionRequest,
) -> AppResult<MobileSessionStatusDto> {
    let actor = state.require_user()?;
    require_permission(&actor, Permission::CustodyOperations)?;

    // A deployment may supply a shared entry point for otherwise isolated
    // networks. Never attach its secret to a URL supplied by the renderer.
    if req.proxy_mode == "automatic" {
        if let Some(origin) = std::env::var_os("ARMORY_RELAY_URL") {
            req.proxy_mode = "relay_ws".into();
            req.proxy_url = Some(origin.to_string_lossy().into_owned());
            req.relay_secret = std::env::var("ARMORY_RELAY_SECRET").ok();
        } else {
            req.proxy_mode = "direct_lan".into();
            req.proxy_url = None;
            req.relay_secret = None;
        }
    }
    let mode = req.proxy_mode.trim().to_lowercase();
    if mode == "relay_ws" && req.relay_secret.as_deref().unwrap_or("").trim().is_empty() {
        return Err(AppError::Validation(
            "The relay requires a shared secret. Configure ARMORY_RELAY_SECRET for Automatic or enter it in Connection settings for a manual relay.".into(),
        ));
    }
    let tunnel = matches!(mode.as_str(), "cloudflared" | "relay_ws" | "tailscale");
    let mut ips = lan_hub::enumerate_local_ipv4_addresses();
    if mode == "direct_lan" {
        if let Some(selected) = req.proxy_url.as_deref().filter(|s| !s.is_empty()) {
            let index = ips.iter().position(|ip| ip == selected).ok_or_else(|| {
                AppError::Validation("Network adapter unavailable. Refresh and try again.".into())
            })?;
            ips.swap(0, index);
        }
    }
    // Reuse a configured LAN listener only for LAN or a manually scoped proxy.
    let existing = if tunnel { None } else { state.lan_hub.running_port() };
    let mut listener = None;
    let port = if let Some(port) = existing {
        port
    } else {
        let addr = if tunnel {
            ([127, 0, 0, 1], 0)
        } else {
            let conn = state.pool.get()?;
            let port = crate::db::get_config(&conn, "lan_hub_port")?
                .and_then(|s| s.parse::<u16>().ok()).unwrap_or(lan_hub::DEFAULT_LAN_PORT);
            ([0, 0, 0, 0], port)
        };
        let socket = tokio::net::TcpListener::bind(std::net::SocketAddr::from(addr)).await
            .map_err(|e| AppError::Internal(format!("Cannot listen on mobile port {}: {e}", addr.1)))?;
        let port = socket.local_addr()?.port();
        listener = Some(socket);
        port
    };
    let status = state.mobile_session.start_session(
        state.pool.clone(), &actor, &state.workstation_id, port, &ips, req,
    ).await?;
    if let Some(socket) = listener {
        let shutdown = state.mobile_session.shutdown_receiver(status.session_id.as_deref())?;
        lan_hub::serve_mobile_only(socket, &state, shutdown);
    }
    if mode == "direct_lan" {
        return state.mobile_session.check_direct_listener(status.session_id.as_deref());
    }
    Ok(status)
}

#[tauri::command]
pub fn regenerate_mobile_pairing_qr(
    state: State<'_, AppState>,
) -> AppResult<MobileSessionStatusDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    state
        .mobile_session
        .regenerate_pairing_qr(&mut conn, &actor, &state.workstation_id)
}

#[tauri::command]
pub fn approve_mobile_pairing(
    state: State<'_, AppState>,
    pending_id: String,
) -> AppResult<MobileSessionStatusDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    state
        .mobile_session
        .approve_pairing(&mut conn, &actor, &state.workstation_id, &pending_id)
}

#[tauri::command]
pub fn reject_mobile_pairing(
    state: State<'_, AppState>,
    pending_id: String,
) -> AppResult<MobileSessionStatusDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    state
        .mobile_session
        .reject_pairing(&mut conn, &actor, &state.workstation_id, &pending_id)
}

#[tauri::command]
pub fn revoke_mobile_device(
    state: State<'_, AppState>,
    device_id: String,
) -> AppResult<MobileSessionStatusDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    state
        .mobile_session
        .revoke_device(&mut conn, &actor, &state.workstation_id, &device_id)
}

#[tauri::command]
pub fn end_mobile_session(
    state: State<'_, AppState>,
    reason: Option<String>,
) -> AppResult<MobileSessionStatusDto> {
    let actor = state.require_user()?;
    let mut conn = state.pool.get()?;
    state
        .mobile_session
        .end_session(&mut conn, Some(&actor), &state.workstation_id, reason.as_deref())
}
