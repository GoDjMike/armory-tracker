pub mod audit;
pub mod auth;
pub mod commands;
pub mod db;
pub mod domain;
pub mod error;
pub mod io;
pub mod models;
pub mod sync;

use std::path::PathBuf;
use std::sync::Arc;

use parking_lot::RwLock;
use rusqlite::Connection;
use tauri::Manager;

use crate::db::{default_db_path, get_config, init_pool, DbPool};
use crate::error::{AppError, AppResult};
use crate::models::{SystemStatus, UserDto};
use crate::sync::engine::ensure_node_id;
use crate::sync::lan_hub::{LanHubManager, DEFAULT_LAN_PORT};
use crate::sync::mobile_session::MobileSessionManager;

pub struct AppState {
    pub pool: DbPool,
    pub current_user: RwLock<Option<UserDto>>,
    pub workstation_id: String,
    pub node_id: String,
    pub photos_dir: PathBuf,
    pub lan_hub: LanHubManager,
    pub mobile_session: Arc<MobileSessionManager>,
}

impl AppState {
    pub fn new(
        pool: DbPool,
        workstation_id: String,
        node_id: String,
        photos_dir: PathBuf,
    ) -> Self {
        Self {
            pool,
            current_user: RwLock::new(None),
            workstation_id,
            node_id,
            photos_dir,
            lan_hub: LanHubManager::new(),
            mobile_session: Arc::new(MobileSessionManager::new()),
        }
    }

    pub fn require_user(&self) -> AppResult<UserDto> {
        self.current_user
            .read()
            .clone()
            .ok_or(AppError::Unauthorized)
    }

    pub fn set_user(&self, user: Option<UserDto>) {
        *self.current_user.write() = user;
    }

    pub fn build_system_status(&self, conn: &Connection) -> AppResult<SystemStatus> {
        let initialized = get_config(conn, "initialized")?.as_deref() == Some("true");
        let auth_mode = get_config(conn, "auth_mode")?.unwrap_or_else(|| "local".to_string());
        let agency_name = get_config(conn, "agency_name")?
            .unwrap_or_else(|| "Armory Tracker".to_string());
        let lan_hub_mode =
            get_config(conn, "lan_hub_mode")?.unwrap_or_else(|| "standalone".to_string());
        let lan_hub_port = self
            .lan_hub
            .running_port()
            .or_else(|| {
                get_config(conn, "lan_hub_port")
                    .ok()
                    .flatten()
                    .and_then(|s| s.parse::<u16>().ok())
            })
            .unwrap_or(DEFAULT_LAN_PORT);
        let lan_hub_url = get_config(conn, "lan_hub_url")?.filter(|s| !s.trim().is_empty());

        let total_assets: i64 = conn.query_row(
            "SELECT COUNT(*) FROM assets WHERE status != 'retired'",
            [],
            |r| r.get(0),
        )?;
        let total_sites: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sites WHERE active = 1",
            [],
            |r| r.get(0),
        )?;
        let audit_entries: i64 =
            conn.query_row("SELECT COUNT(*) FROM audit_ledger", [], |r| r.get(0))?;

        Ok(SystemStatus {
            initialized,
            auth_mode,
            agency_name,
            workstation_id: self.workstation_id.clone(),
            lan_hub_mode,
            lan_hub_url,
            lan_hub_port,
            total_assets,
            total_sites,
            audit_entries,
            current_user: self.current_user.read().clone(),
        })
    }
}

fn detect_workstation_id() -> String {
    hostname::get()
        .ok()
        .and_then(|os| os.into_string().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ARMORY-WS".to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db_path = default_db_path();
    let photos_dir = db_path
        .parent()
        .map(|p| p.join("photos"))
        .unwrap_or_else(|| PathBuf::from("data/photos"));
    let _ = std::fs::create_dir_all(&photos_dir);

    let pool = init_pool(&db_path).expect("Failed to initialize SQLite WAL database pool");
    let node_id = {
        let conn = pool.get().expect("Failed acquiring initial DB connection");
        ensure_node_id(&conn).expect("Failed initializing persistent sync node_id")
    };
    let workstation_id = detect_workstation_id();
    let app_state = AppState::new(pool, workstation_id, node_id, photos_dir);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(app_state)
        .setup(|app| {
            // Listen only after the operator explicitly enabled desktop sync.
            let state = app.state::<AppState>();
            if let Ok(conn) = state.pool.get() {
                let mode = get_config(&conn, "lan_hub_mode")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "standalone".to_string());
                if matches!(mode.as_str(), "peer_mesh" | "server") {
                    let port = get_config(&conn, "lan_hub_port")
                        .ok()
                        .flatten()
                        .and_then(|s| s.parse::<u16>().ok())
                        .unwrap_or(DEFAULT_LAN_PORT);
                    let auto_sync = get_config(&conn, "auto_sync_enabled")
                        .ok()
                        .flatten()
                        .as_deref()
                        != Some("false");
                    let interval = get_config(&conn, "sync_interval_secs")
                        .ok()
                        .flatten()
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(60);

                    let pool = state.pool.clone();
                    let photos_dir = state.photos_dir.clone();
                    let node_id = state.node_id.clone();
                    let ws_id = state.workstation_id.clone();
                    let mob_session = state.mobile_session.clone();
                    let app_handle = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let st = app_handle.state::<AppState>();
                        let _ = st
                            .lan_hub
                            .start_server(
                                pool,
                                photos_dir,
                                node_id,
                                ws_id,
                                mob_session,
                                port,
                                mode,
                                auto_sync,
                                interval,
                            )
                            .await;
                    });
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // System & Auth
            commands::get_system_status,
            commands::complete_onboarding,
            commands::login_local,
            commands::login_pin,
            commands::logout,
            commands::get_entra_config,
            commands::save_entra_config,
            commands::start_entra_login,
            commands::list_users,
            commands::create_user,
            commands::update_user,
            // Sites, Locations & Groups
            commands::list_sites,
            commands::create_site,
            commands::update_site,
            commands::list_site_locations,
            commands::create_site_location,
            commands::list_asset_groups,
            commands::create_asset_group,
            // Catalogs & Patterns
            commands::list_calibers,
            commands::list_manufacturers,
            commands::add_custom_caliber,
            commands::add_custom_manufacturer,
            commands::list_asset_patterns,
            // Assets, Photos & Custody
            commands::query_assets,
            commands::get_asset,
            commands::lookup_asset_by_barcode,
            commands::create_asset,
            commands::update_asset,
            commands::retire_asset,
            commands::checkout_assets,
            commands::checkin_assets,
            commands::list_custody_history,
            commands::upload_asset_photo,
            commands::list_asset_photos,
            commands::get_asset_photo_data_url,
            commands::archive_asset_photo,
            // BOM & Repairs
            commands::list_bom_blueprints,
            commands::get_bom_blueprint_nodes,
            commands::get_asset_bom,
            commands::get_asset_bom_at_date,
            commands::assign_blueprint_to_asset,
            commands::perform_component_action,
            commands::get_component_history,
            commands::list_repair_work_orders,
            commands::execute_bulk_repair_upgrade,
            // Transfers
            commands::list_transfers,
            commands::create_transfer,
            commands::sign_transfer,
            // Maintenance & Notifications
            commands::list_maintenance_schedules,
            commands::create_maintenance_schedule,
            commands::evaluate_maintenance_schedules,
            commands::list_maintenance_tasks,
            commands::complete_maintenance_task,
            commands::list_notifications,
            commands::mark_notification_read,
            // Ammunition
            commands::list_ammo_lots,
            commands::create_ammo_lot,
            commands::adjust_ammo_lot,
            // Audit & Integrity
            commands::query_audit_ledger,
            commands::verify_audit_integrity,
            // Spreadsheet Import, Reports, Barcodes, Analytics & LAN Hub / Peer Sync
            commands::preview_spreadsheet,
            commands::execute_spreadsheet_import,
            commands::list_import_presets,
            commands::export_filtered_assets,
            commands::run_custom_report,
            commands::list_report_templates,
            commands::save_report_template,
            commands::export_transfer_manifest_pdf,
            commands::export_custody_receipt_pdf,
            commands::generate_barcode_labels_svg,
            commands::get_dashboard_analytics,
            commands::configure_lan_hub,
            commands::load_sample_data,
            // Phase 2: Embedded Mobile Companion & Multi-Desktop Peer Sync
            commands::get_lan_server_info,
            commands::start_lan_server,
            commands::stop_lan_server,
            commands::list_sync_peers,
            commands::add_sync_peer,
            commands::remove_sync_peer,
            commands::trigger_sync_now,
            commands::list_sync_conflicts,
            commands::resolve_sync_conflict,
            // Phase 3: Time-Boxed Zero-Trust Mobile Inventory Session & Reverse Proxy
            commands::get_mobile_session_status,
            commands::mobile_network_profiles,
            commands::answer_mobile_peer,
            commands::mobile_peer_request,
            commands::start_mobile_session,
            commands::regenerate_mobile_pairing_qr,
            commands::approve_mobile_pairing,
            commands::reject_mobile_pairing,
            commands::revoke_mobile_device,
            commands::end_mobile_session,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Armory Tracker");
}
