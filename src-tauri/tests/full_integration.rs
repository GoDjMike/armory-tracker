use armory_tracker_lib::audit::verifier;
use armory_tracker_lib::auth::local;
use armory_tracker_lib::db;
use armory_tracker_lib::domain::{assets, bom, maintenance, repairs, sites, transfers};
use armory_tracker_lib::io::{barcode, excel_export, pdf_reports, spreadsheet_import};
use armory_tracker_lib::models::*;
use serde_json::json;
use std::collections::HashMap;
use tempfile::TempDir;

#[test]
fn test_bom_evolution_time_travel_bulk_repairs_excel_pdf_barcode_and_rules() {
    let tmp = TempDir::new().unwrap();
    let db_path = tmp.path().join("mo_armory_e2e.db");
    let pool = db::init_pool(&db_path).unwrap();
    let mut conn = pool.get().unwrap();

    // 1. Verify exhaustive pre-seeded reference catalogs
    let calibers = sites::list_calibers(&conn).unwrap();
    let manufacturers = sites::list_manufacturers(&conn).unwrap();
    let blueprints = bom::list_blueprints(&conn).unwrap();
    let patterns = sites::list_asset_patterns(&conn, None, None).unwrap();
    assert!(calibers.len() >= 150, "Expected 150+ calibers, got {}", calibers.len());
    assert!(manufacturers.len() >= 160, "Expected 160+ manufacturers, got {}", manufacturers.len());
    assert!(blueprints.len() >= 60, "Expected 60+ BOM blueprints, got {}", blueprints.len());
    assert!(patterns.len() >= 140, "Expected 140+ pre-populated asset patterns, got {}", patterns.len());

    // 2. Onboarding with Sample Dataset
    let (admin, _default_site_id) = local::complete_onboarding(
        &mut conn,
        OnboardingSetupRequest {
            client_op_id: "e2e-onboard-1".to_string(),
            agency_name: "Example Training Unit".to_string(),
            auth_mode: "local".to_string(),
            admin_first_name: "Sarah".to_string(),
            admin_last_name: "Connor".to_string(),
            admin_email: Some("admin@example.org".to_string()),
            admin_username: "sconnor".to_string(),
            admin_password: "StrongPassword!2026".to_string(),
            admin_pin: Some("246810".to_string()),
            first_site_name: "Training Armory".to_string(),
            first_site_code: "JEF".to_string(),
            first_site_address: Some("Training campus, building 1".to_string()),
            entra_config: None,
            load_sample_data: true,
        },
        "WS-MO-E2E",
    )
    .unwrap();
    let all_sites = sites::list_sites(&conn).unwrap();
    assert!(all_sites.len() >= 6, "Expected 6 sample sites seeded, got {}", all_sites.len());
    let all_assets_count = assets::query_assets(
        &conn,
        AssetQueryRequest {
            search: None,
            site_id: None,
            status: None,
            category: None,
            caliber_id: None,
            manufacturer_id: None,
            group_id: None,
            filter_ast: None,
            sort_by: None,
            sort_dir: None,
            limit: Some(1),
            offset: Some(0),
        },
    )
    .unwrap()
    .total_count;
    assert!(all_assets_count >= 80, "Expected 80+ sample assets seeded, got {}", all_assets_count);

    // 3. Verify sample assets loaded + BOM populated
    let queried = assets::query_assets(
        &conn,
        AssetQueryRequest {
            search: None,
            site_id: None,
            status: None,
            category: Some("rifle".to_string()),
            caliber_id: None,
            manufacturer_id: None,
            group_id: None,
            filter_ast: None,
            sort_by: None,
            sort_dir: None,
            limit: Some(100),
            offset: Some(0),
        },
    )
    .unwrap();
    assert!(queried.total_count >= 3, "Expected multiple sample rifles");
    let target_rifle = &queried.items[0];
    let before_swap_ts = chrono::Utc::now().to_rfc3339();
    std::thread::sleep(std::time::Duration::from_millis(20));

    // 4. BOM Part Swap + Time-Travel Verification
    let live_bom = bom::get_asset_bom(&conn, &target_rifle.id, false).unwrap();
    let trigger_part = live_bom
        .iter()
        .find(|c| c.part_code.contains("FCG") || c.display_name.to_lowercase().contains("trigger"))
        .expect("Rifle BOM must have a trigger component");

    let wo = bom::perform_component_action(
        &mut conn,
        &admin,
        "WS-MO-E2E",
        ComponentActionRequest {
            client_op_id: "e2e-swap-trigger-1".to_string(),
            asset_id: target_rifle.id.clone(),
            component_id: Some(trigger_part.id.clone()),
            action: "replace".to_string(),
            new_part_code: None,
            new_subsystem: None,
            new_display_name: None,
            new_manufacturer: Some("Geissele Automatics".to_string()),
            new_part_number: Some("05-160-SSA-E".to_string()),
            new_component_serial: None,
            is_aftermarket: Some(true),
            new_condition: Some("new".to_string()),
            old_part_disposition: Some("returned_to_stock".to_string()),
            gauge_readings_json: Some(json!({"trigger_pull_lbs": 3.5, "headspace": "GO PASS"})),
            function_check_passed: true,
            test_fire_rounds: Some(25),
            labor_minutes: Some(30),
            parts_cost: Some(240.0),
            notes: "Upgraded to Geissele SSA-E two-stage trigger; verified crisp reset and SAFE engagement.".to_string(),
            signer_pin: Some("246810".to_string()),
        },
    )
    .unwrap();
    assert_eq!(wo.status, "completed");

    // Verify new BOM has Geissele installed, while time-travel to before_swap_ts shows original OEM trigger!
    let updated_bom = bom::get_asset_bom(&conn, &target_rifle.id, false).unwrap();
    assert!(updated_bom.iter().any(|c| {
        c.manufacturer_name.as_deref() == Some("Geissele Automatics")
            && c.part_number.as_deref() == Some("05-160-SSA-E")
            && c.is_aftermarket
    }));
    let historical_bom = bom::get_asset_bom_at_date(&conn, &target_rifle.id, &before_swap_ts).unwrap();
    assert!(
        historical_bom.iter().any(|c| c.id == trigger_part.id),
        "Historical BOM at prior timestamp must still contain original trigger"
    );
    assert!(
        !historical_bom
            .iter()
            .any(|c| c.part_number.as_deref() == Some("05-160-SSA-E")),
        "Historical BOM at prior timestamp must NOT contain future Geissele trigger"
    );

    // 5. Bulk Repair / Upgrade across multiple rifles
    let rifle_ids: Vec<String> = queried.items.iter().take(2).map(|a| a.id.clone()).collect();
    let bulk_wos = repairs::execute_bulk_repair_upgrade(
        &mut conn,
        &admin,
        "WS-MO-E2E",
        BulkRepairUpgradeRequest {
            client_op_id: "e2e-bulk-upgrade-1".to_string(),
            asset_ids: rifle_ids.clone(),
            work_type: "bulk_upgrade".to_string(),
            target_part_code: Some("AR15-UPR-CHG-004".to_string()),
            component_action: "upgrade".to_string(),
            new_manufacturer: Some("Radian Weapons".to_string()),
            new_part_number: Some("R0001-RAPTOR".to_string()),
            is_aftermarket: Some(true),
            old_part_disposition: Some("returned_to_stock".to_string()),
            summary: "Fleet-wide ambidextrous charging handle upgrade".to_string(),
            detailed_notes: "Replaced standard mil-spec handles with Radian Raptor ambidextrous handles.".to_string(),
            function_check_passed: true,
            signer_pin: Some("246810".to_string()),
        },
    )
    .unwrap();
    assert_eq!(bulk_wos.len(), rifle_ids.len());

    // 6. Multi-property Maintenance Schedule: "Clean barrel across all rifles > 9in across two sites"
    let site_ids: Vec<serde_json::Value> = all_sites.iter().take(2).map(|s| json!(s.id)).collect();
    let sched = maintenance::create_maintenance_schedule(
        &mut conn,
        &admin,
        CreateMaintenanceScheduleRequest {
            client_op_id: "e2e-maint-sched-1".to_string(),
            name: "Rifle Barrel Cleaning (>9in, Sites 1 & 2)".to_string(),
            description: Some("Quarterly bore scrub and crown inspection".to_string()),
            task_instructions: "Run brass brush + solvent patches, inspect crown, oil bore lightly.".to_string(),
            filter_rule_json: FilterRuleGroup {
                op: "AND".to_string(),
                rules: vec![
                    FilterRuleNode::Condition(FilterCondition {
                        field: "category".to_string(),
                        cmp: "eq".to_string(),
                        value: json!("rifle"),
                    }),
                    FilterRuleNode::Condition(FilterCondition {
                        field: "barrel_length_in".to_string(),
                        cmp: "gt".to_string(),
                        value: json!(9.0),
                    }),
                    FilterRuleNode::Condition(FilterCondition {
                        field: "site_id".to_string(),
                        cmp: "in".to_string(),
                        value: json!(site_ids),
                    }),
                ],
            },
            trigger_type: "calendar".to_string(),
            interval_days: Some(90),
            interval_rounds: None,
            assigned_user_id: admin.id.clone(),
            due_date: None,
        },
        "WS-MO-E2E",
    )
    .unwrap();
    assert!(sched.matching_asset_count >= 1);
    let tasks = maintenance::list_maintenance_tasks(&conn, Some(admin.id.clone()), None).unwrap();
    assert!(!tasks.is_empty());

    // 7. Excel (.xlsx) Export -> Spreadsheet Preview -> Field-Mapped Re-Import with Deduplication
    let xlsx_path = tmp.path().join("export_assets.xlsx");
    let csv_path = tmp.path().join("export_assets.csv");
    let pdf_path = tmp.path().join("export_assets.pdf");
    let report_pdf_path = tmp.path().join("custom_report.pdf");
    let custody_pdf_path = tmp.path().join("custody_receipt.pdf");

    excel_export::export_assets_xlsx(&queried.items, xlsx_path.to_str().unwrap()).unwrap();
    excel_export::export_assets_csv(&queried.items, csv_path.to_str().unwrap()).unwrap();
    pdf_reports::export_assets_pdf(&queried.items, "MO Rifles Export", pdf_path.to_str().unwrap()).unwrap();
    pdf_reports::export_custody_receipt_pdf(&conn, &target_rifle.id, custody_pdf_path.to_str().unwrap()).unwrap();
    pdf_reports::export_custom_report_pdf(
        &conn,
        &CustomReportConfig {
            id: None,
            name: "Armory Readiness Report".to_string(),
            domain: "assets".to_string(),
            columns: vec![
                "asset_tag".into(),
                "serial_number".into(),
                "manufacturer_name".into(),
                "model".into(),
                "caliber_name".into(),
                "status".into(),
            ],
            filter_ast: None,
            group_by: None,
            sort_by: Some("asset_tag".into()),
            sort_dir: Some("asc".into()),
            header_title: Some("Training Inventory Report".into()),
            include_signature_block: true,
        },
        report_pdf_path.to_str().unwrap(),
    )
    .unwrap();

    assert!(std::fs::metadata(&xlsx_path).unwrap().len() > 1000);
    assert!(std::fs::metadata(&csv_path).unwrap().len() > 100);
    assert!(std::fs::metadata(&pdf_path).unwrap().len() > 1000);
    assert!(std::fs::metadata(&report_pdf_path).unwrap().len() > 1000);
    assert!(std::fs::metadata(&custody_pdf_path).unwrap().len() > 1000);

    // Preview exported .xlsx (header row is 3 after title/subtitle/spacer) and re-import with deduplication
    let preview = spreadsheet_import::preview_spreadsheet(
        xlsx_path.to_str().unwrap(),
        None,
        Some(3),
    )
    .unwrap();
    assert!(!preview.headers.is_empty());
    assert!(preview.total_rows >= 3);

    let import_dedup = spreadsheet_import::execute_spreadsheet_import(
        &mut conn,
        &admin,
        "WS-MO-E2E",
        ExecuteImportRequest {
            client_op_id: "e2e-reimport-dedup".to_string(),
            file_path: xlsx_path.to_str().unwrap().to_string(),
            sheet_name: Some(preview.selected_sheet.clone()),
            header_row_index: 3,
            target_site_id: all_sites[0].id.clone(),
            field_mapping: preview.suggested_mapping.clone(),
            deduplicate_by_serial: true,
            auto_assign_blueprint: true,
            save_preset_name: Some("MO Standard Excel".to_string()),
        },
    )
    .unwrap();
    assert_eq!(import_dedup.imported_count, 0);
    assert!(import_dedup.skipped_duplicates >= 3);

    // Now test importing fresh rows from a CSV with fuzzy caliber aliases ("9mm", ".223", "12 ga")
    let fresh_csv = tmp.path().join("fresh_import.csv");
    std::fs::write(
        &fresh_csv,
        "Serial #,Make,Model,Category,Caliber,Barrel,Notes\n\
         IMP-SN-9001,Glock,G19 Gen5,pistol,9mm,4.02,New patrol issue\n\
         IMP-SN-9002,Ravin,R29X,crossbow,20\" Crossbow Bolt,,CONSV archery unit\n\
         IMP-SN-9003,Benchmade,Adamas Fixed,knife,,,Field duty blade\n",
    )
    .unwrap();

    let csv_preview = spreadsheet_import::preview_spreadsheet(
        fresh_csv.to_str().unwrap(),
        None,
        None,
    )
    .unwrap();
    let mut mapping: HashMap<String, String> = csv_preview.suggested_mapping.clone();
    mapping.insert("Barrel".to_string(), "barrel_length_in".to_string());

    let import_fresh = spreadsheet_import::execute_spreadsheet_import(
        &mut conn,
        &admin,
        "WS-MO-E2E",
        ExecuteImportRequest {
            client_op_id: "e2e-fresh-csv-import".to_string(),
            file_path: fresh_csv.to_str().unwrap().to_string(),
            sheet_name: None,
            header_row_index: 0,
            target_site_id: all_sites[0].id.clone(),
            field_mapping: mapping,
            deduplicate_by_serial: true,
            auto_assign_blueprint: true,
            save_preset_name: None,
        },
    )
    .unwrap();
    assert_eq!(import_fresh.imported_count, 3, "Errors: {:?}", import_fresh.error_rows);

    // Verify imported crossbow and knife received auto-assigned BOM blueprints!
    let imported_xbow = assets::lookup_asset_by_barcode(&conn, "IMP-SN-9002")
        .unwrap()
        .expect("Crossbow should be findable by serial");
    let xbow_bom = bom::get_asset_bom(&conn, &imported_xbow.id, false).unwrap();
    assert!(xbow_bom.len() >= 10, "Crossbow should have full auto-instantiated BOM");

    // 8. Barcode & QR Label Sheet SVG generation
    let svg = barcode::generate_barcode_labels_svg(&conn, &rifle_ids).unwrap();
    assert!(svg.starts_with("<?xml"));
    assert!(svg.contains("ARMORY TRACKER"));
    assert!(svg.contains(&target_rifle.serial_number));

    // 9. Transfer Manifest PDF on sample transfer
    let all_transfers = transfers::list_transfers(&conn, None, None).unwrap();
    if let Some(xf) = all_transfers.first() {
        let xf_pdf = tmp.path().join("transfer_manifest.pdf");
        pdf_reports::export_transfer_manifest_pdf(&conn, &xf.id, xf_pdf.to_str().unwrap()).unwrap();
        assert!(std::fs::metadata(&xf_pdf).unwrap().len() > 1000);
    }

    // 10. Verify entire SHA-256 Immutable Audit Hash Chain across ALL operations!
    let integrity = verifier::verify_audit_integrity(&conn).unwrap();
    assert!(integrity.valid, "Audit chain MUST verify valid: {}", integrity.message);
    assert!(
        integrity.total_entries_checked >= 5,
        "Expected multiple immutable audit entries, got {}",
        integrity.total_entries_checked
    );
}
