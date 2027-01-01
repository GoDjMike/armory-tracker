use std::collections::HashMap;
use std::fs::File;

use chrono::Utc;
use rusqlite::Connection;
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::models::{AssetDto, CustomReportConfig, FilterRuleGroup, FilterRuleNode};

pub(crate) struct ReportDataset {
    pub title: String,
    pub domain: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub generated_at: String,
}

fn map_xlsx_err(e: rust_xlsxwriter::XlsxError) -> AppError {
    AppError::ImportExport(format!("Excel export error: {}", e))
}

fn build_header_format() -> Format {
    Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x0F294A)) // Navy
        .set_border(FormatBorder::Thin)
        .set_align(FormatAlign::Left)
}

fn build_title_format() -> Format {
    Format::new()
        .set_bold()
        .set_font_size(14)
        .set_font_color(Color::RGB(0x0F294A))
}

fn build_subtitle_format() -> Format {
    Format::new()
        .set_italic()
        .set_font_size(10)
        .set_font_color(Color::RGB(0x475569))
}

fn build_even_row_format() -> Format {
    Format::new()
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0xE2E8F0))
}

fn build_odd_row_format() -> Format {
    Format::new()
        .set_background_color(Color::RGB(0xF8FAFC))
        .set_border(FormatBorder::Thin)
        .set_border_color(Color::RGB(0xE2E8F0))
}

fn write_dataset_to_xlsx(dataset: &ReportDataset, output_path: &str) -> AppResult<String> {
    let mut wb = Workbook::new();

    // Sheet 1: Data Table
    let ws = wb.add_worksheet();
    ws.set_name("Report Data").map_err(map_xlsx_err)?;

    let title_fmt = build_title_format();
    let subtitle_fmt = build_subtitle_format();
    let hdr_fmt = build_header_format();
    let even_fmt = build_even_row_format();
    let odd_fmt = build_odd_row_format();

    ws.write_string_with_format(0, 0, &dataset.title, &title_fmt)
        .map_err(map_xlsx_err)?;
    ws.write_string_with_format(
        1,
        0,
        &format!(
            "Armory Tracker | Domain: {} | Generated: {} | Total Rows: {}",
            dataset.domain.to_uppercase(),
            dataset.generated_at,
            dataset.rows.len()
        ),
        &subtitle_fmt,
    )
    .map_err(map_xlsx_err)?;

    let header_row: u32 = 3;
    let mut col_widths: Vec<usize> = dataset.headers.iter().map(|h| h.len() + 4).collect();

    for (c_idx, h) in dataset.headers.iter().enumerate() {
        ws.write_string_with_format(header_row, c_idx as u16, h, &hdr_fmt)
            .map_err(map_xlsx_err)?;
    }

    for (r_idx, row) in dataset.rows.iter().enumerate() {
        let excel_row = header_row + 1 + (r_idx as u32);
        let fmt = if r_idx % 2 == 0 { &even_fmt } else { &odd_fmt };
        for (c_idx, val) in row.iter().enumerate() {
            if c_idx < col_widths.len() {
                col_widths[c_idx] = col_widths[c_idx].max(val.len() + 3).min(48);
            }
            ws.write_string_with_format(excel_row, c_idx as u16, val, fmt)
                .map_err(map_xlsx_err)?;
        }
    }

    for (c_idx, w) in col_widths.iter().enumerate() {
        ws.set_column_width(c_idx as u16, (*w).max(10) as f64)
            .map_err(map_xlsx_err)?;
    }

    // Freeze header row and enable autofilter
    ws.set_freeze_panes(header_row + 1, 0)
        .map_err(map_xlsx_err)?;
    if !dataset.headers.is_empty() {
        let last_col = (dataset.headers.len() - 1) as u16;
        let last_row = header_row + (dataset.rows.len() as u32);
        ws.autofilter(header_row, 0, last_row, last_col)
            .map_err(map_xlsx_err)?;
    }

    // Sheet 2: Report Summary Metadata
    let meta_ws = wb.add_worksheet();
    meta_ws.set_name("Summary").map_err(map_xlsx_err)?;
    meta_ws
        .write_string_with_format(0, 0, "Armory Tracker Report Metadata", &title_fmt)
        .map_err(map_xlsx_err)?;

    let meta_pairs = [
        ("Report Title", dataset.title.clone()),
        ("Data Domain", dataset.domain.clone()),
        ("Generated UTC", dataset.generated_at.clone()),
        ("Record Count", dataset.rows.len().to_string()),
        ("Column Count", dataset.headers.len().to_string()),
        ("Columns Included", dataset.headers.join(", ")),
    ];
    for (idx, (k, v)) in meta_pairs.iter().enumerate() {
        let r = (idx + 2) as u32;
        meta_ws
            .write_string_with_format(r, 0, *k, &hdr_fmt)
            .map_err(map_xlsx_err)?;
        meta_ws
            .write_string_with_format(r, 1, v, &even_fmt)
            .map_err(map_xlsx_err)?;
    }
    meta_ws.set_column_width(0, 22.0).map_err(map_xlsx_err)?;
    meta_ws.set_column_width(1, 64.0).map_err(map_xlsx_err)?;

    wb.save(output_path).map_err(map_xlsx_err)?;
    Ok(output_path.to_string())
}

fn write_dataset_to_csv(dataset: &ReportDataset, output_path: &str) -> AppResult<String> {
    let file = File::create(output_path)?;
    let mut wtr = csv::Writer::from_writer(file);
    wtr.write_record(&dataset.headers)
        .map_err(|e| AppError::ImportExport(format!("CSV header write error: {}", e)))?;
    for row in &dataset.rows {
        wtr.write_record(row)
            .map_err(|e| AppError::ImportExport(format!("CSV row write error: {}", e)))?;
    }
    wtr.flush()?;
    Ok(output_path.to_string())
}

fn assets_to_dataset(assets: &[AssetDto], title: &str) -> ReportDataset {
    let headers = vec![
        "Asset Tag".to_string(),
        "Serial Number".to_string(),
        "Barcode".to_string(),
        "Category".to_string(),
        "Subcategory".to_string(),
        "Manufacturer".to_string(),
        "Model".to_string(),
        "Caliber / Gauge".to_string(),
        "Barrel (in)".to_string(),
        "Site".to_string(),
        "Location".to_string(),
        "Status".to_string(),
        "Condition".to_string(),
        "Round Count".to_string(),
        "Assigned To".to_string(),
        "NFA".to_string(),
        "NFA Tax Stamp".to_string(),
        "Acquisition Date".to_string(),
        "Acquisition Cost".to_string(),
        "Notes".to_string(),
    ];

    let rows = assets
        .iter()
        .map(|a| {
            vec![
                a.asset_tag.clone(),
                a.serial_number.clone(),
                a.barcode_value.clone(),
                a.category.clone(),
                a.subcategory.clone().unwrap_or_default(),
                a.manufacturer_name.clone(),
                a.model.clone(),
                a.caliber_name.clone().unwrap_or_default(),
                a.barrel_length_in
                    .map(|v| format!("{:.2}", v))
                    .unwrap_or_default(),
                a.site_name.clone(),
                a.location_name.clone().unwrap_or_default(),
                a.status.clone(),
                a.condition.clone(),
                a.round_count.to_string(),
                a.assigned_user_name.clone().unwrap_or_default(),
                if a.nfa_regulated { "YES" } else { "NO" }.to_string(),
                a.nfa_tax_stamp.clone().unwrap_or_default(),
                a.acquisition_date.clone().unwrap_or_default(),
                a.acquisition_cost
                    .map(|v| format!("{:.2}", v))
                    .unwrap_or_default(),
                a.notes.clone().unwrap_or_default(),
            ]
        })
        .collect();

    ReportDataset {
        title: title.to_string(),
        domain: "assets".to_string(),
        headers,
        rows,
        generated_at: Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string(),
    }
}

pub fn export_assets_xlsx(assets: &[AssetDto], output_path: &str) -> AppResult<String> {
    let ds = assets_to_dataset(assets, "Armory Tracker — Asset Inventory Export");
    write_dataset_to_xlsx(&ds, output_path)
}

pub fn export_assets_csv(assets: &[AssetDto], output_path: &str) -> AppResult<String> {
    let ds = assets_to_dataset(assets, "Armory Tracker — Asset Inventory Export");
    write_dataset_to_csv(&ds, output_path)
}

pub fn export_custom_report_xlsx(
    conn: &Connection,
    config: &CustomReportConfig,
    output_path: &str,
) -> AppResult<String> {
    let ds = fetch_custom_report_dataset(conn, config)?;
    write_dataset_to_xlsx(&ds, output_path)
}

pub fn export_custom_report_csv(
    conn: &Connection,
    config: &CustomReportConfig,
    output_path: &str,
) -> AppResult<String> {
    let ds = fetch_custom_report_dataset(conn, config)?;
    write_dataset_to_csv(&ds, output_path)
}

pub fn export_custom_report_json(
    conn: &Connection,
    config: &CustomReportConfig,
    output_path: &str,
) -> AppResult<String> {
    let ds = fetch_custom_report_dataset(conn, config)?;
    let records: Vec<serde_json::Map<String, serde_json::Value>> = ds
        .rows
        .iter()
        .map(|row| {
            let mut obj = serde_json::Map::new();
            for (idx, h) in ds.headers.iter().enumerate() {
                let val = row.get(idx).cloned().unwrap_or_default();
                obj.insert(h.clone(), serde_json::Value::String(val));
            }
            obj
        })
        .collect();
    let payload = serde_json::json!({
        "title": ds.title,
        "domain": ds.domain,
        "generated_at": ds.generated_at,
        "record_count": records.len(),
        "records": records,
    });
    std::fs::write(output_path, serde_json::to_string_pretty(&payload)?)?;
    Ok(output_path.to_string())
}

pub fn export_assets_json(assets: &[AssetDto], output_path: &str) -> AppResult<String> {
    let payload = serde_json::json!({
        "title": "Armory Tracker — Asset Inventory Export",
        "generated_at": Utc::now().to_rfc3339(),
        "record_count": assets.len(),
        "assets": assets,
    });
    std::fs::write(output_path, serde_json::to_string_pretty(&payload)?)?;
    Ok(output_path.to_string())
}

// ============================================================================
// CUSTOM REPORT QUERY ENGINE (ALL 8 DOMAINS)
// ============================================================================

fn filter_row_by_ast(row: &HashMap<String, String>, ast: &FilterRuleGroup) -> bool {
    if ast.rules.is_empty() {
        return true;
    }
    let is_or = ast.op.eq_ignore_ascii_case("OR");
    for node in &ast.rules {
        let matched = match node {
            FilterRuleNode::Group(g) => filter_row_by_ast(row, g),
            FilterRuleNode::Condition(c) => {
                let raw = row.get(&c.field).map(|s| s.as_str()).unwrap_or("");
                eval_condition(raw, &c.cmp, &c.value)
            }
        };
        if is_or && matched {
            return true;
        }
        if !is_or && !matched {
            return false;
        }
    }
    !is_or
}

fn eval_condition(raw: &str, cmp: &str, val: &Value) -> bool {
    let val_str = match val {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        _ => String::new(),
    };
    match cmp {
        "eq" => raw.eq_ignore_ascii_case(&val_str),
        "neq" => !raw.eq_ignore_ascii_case(&val_str),
        "contains" => raw.to_lowercase().contains(&val_str.to_lowercase()),
        "is_null" => raw.trim().is_empty(),
        "not_null" => !raw.trim().is_empty(),
        "gt" | "gte" | "lt" | "lte" => {
            if let (Ok(a), Ok(b)) = (raw.parse::<f64>(), val_str.parse::<f64>()) {
                match cmp {
                    "gt" => a > b,
                    "gte" => a >= b,
                    "lt" => a < b,
                    "lte" => a <= b,
                    _ => false,
                }
            } else {
                match cmp {
                    "gt" => raw > val_str.as_str(),
                    "gte" => raw >= val_str.as_str(),
                    "lt" => raw < val_str.as_str(),
                    "lte" => raw <= val_str.as_str(),
                    _ => false,
                }
            }
        }
        "in" => {
            if let Some(arr) = val.as_array() {
                arr.iter().any(|item| {
                    let s = item
                        .as_str()
                        .map(|x| x.to_string())
                        .unwrap_or_else(|| item.to_string());
                    raw.eq_ignore_ascii_case(&s)
                })
            } else {
                false
            }
        }
        "not_in" => {
            if let Some(arr) = val.as_array() {
                !arr.iter().any(|item| {
                    let s = item
                        .as_str()
                        .map(|x| x.to_string())
                        .unwrap_or_else(|| item.to_string());
                    raw.eq_ignore_ascii_case(&s)
                })
            } else {
                true
            }
        }
        _ => true,
    }
}

fn pretty_col_label(key: &str) -> String {
    key.split('_')
        .map(|part| {
            let mut ch = part.chars();
            match ch.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + ch.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn fetch_custom_report_dataset(
    conn: &Connection,
    config: &CustomReportConfig,
) -> AppResult<ReportDataset> {
    let domain = config.domain.trim().to_lowercase();
    let (default_cols, mut records): (Vec<&str>, Vec<HashMap<String, String>>) = match domain
        .as_str()
    {
        "assets" => {
            let mut stmt = conn.prepare(
                "SELECT a.asset_tag, a.serial_number, a.barcode_value, a.category,
                        COALESCE(a.subcategory, ''), a.manufacturer_name, a.model,
                        COALESCE(a.caliber_name, ''), COALESCE(CAST(a.barrel_length_in AS TEXT), ''),
                        a.site_id, s.name, COALESCE(l.name, ''), a.status, a.condition,
                        CAST(a.round_count AS TEXT), COALESCE(a.assigned_user_name, ''),
                        CASE WHEN a.nfa_regulated = 1 THEN 'YES' ELSE 'NO' END,
                        COALESCE(a.nfa_tax_stamp, ''), COALESCE(a.acquisition_date, ''),
                        COALESCE(CAST(a.acquisition_cost AS TEXT), ''), COALESCE(a.notes, '')
                 FROM assets a
                 JOIN sites s ON s.id = a.site_id
                 LEFT JOIN site_locations l ON l.id = a.location_id
                 ORDER BY a.asset_tag ASC",
            )?;
            let cols = [
                "asset_tag", "serial_number", "barcode_value", "category", "subcategory",
                "manufacturer_name", "model", "caliber_name", "barrel_length_in", "site_id",
                "site_name", "location_name", "status", "condition", "round_count",
                "assigned_user_name", "nfa_regulated", "nfa_tax_stamp", "acquisition_date",
                "acquisition_cost", "notes",
            ];
            let rows = collect_maps(&mut stmt, &cols)?;
            (
                vec![
                    "asset_tag", "serial_number", "category", "manufacturer_name", "model",
                    "caliber_name", "barrel_length_in", "site_name", "status", "condition",
                    "round_count",
                ],
                rows,
            )
        }
        "repairs" => {
            let mut stmt = conn.prepare(
                "SELECT r.work_order_number, a.asset_tag, a.serial_number, a.model,
                        r.work_type, r.status, r.priority, r.summary, r.armorer_name,
                        CASE WHEN r.function_check_passed = 1 THEN 'PASS' ELSE 'FAIL/NA' END,
                        COALESCE(CAST(r.labor_minutes AS TEXT), ''),
                        COALESCE(CAST(r.parts_cost AS TEXT), ''),
                        r.detailed_notes, r.created_at, COALESCE(r.completed_at, '')
                 FROM repair_work_orders r
                 JOIN assets a ON a.id = r.asset_id
                 ORDER BY r.created_at DESC",
            )?;
            let cols = [
                "work_order_number", "asset_tag", "serial_number", "model", "work_type",
                "status", "priority", "summary", "armorer_name", "function_check_passed",
                "labor_minutes", "parts_cost", "detailed_notes", "created_at", "completed_at",
            ];
            let rows = collect_maps(&mut stmt, &cols)?;
            (
                vec![
                    "work_order_number", "asset_tag", "model", "work_type", "priority",
                    "summary", "armorer_name", "function_check_passed", "created_at",
                ],
                rows,
            )
        }
        "custody" => {
            let mut stmt = conn.prepare(
                "SELECT c.occurred_at, c.action, a.asset_tag, a.serial_number, a.model,
                        c.recipient_name, COALESCE(c.recipient_badge, ''), COALESCE(c.purpose, ''),
                        c.condition, CAST(c.rounds_fired AS TEXT), c.actor_name,
                        COALESCE(c.expected_return_at, ''), COALESCE(c.notes, '')
                 FROM custody_transactions c
                 JOIN assets a ON a.id = c.asset_id
                 ORDER BY c.occurred_at DESC",
            )?;
            let cols = [
                "occurred_at", "action", "asset_tag", "serial_number", "model",
                "recipient_name", "recipient_badge", "purpose", "condition", "rounds_fired",
                "actor_name", "expected_return_at", "notes",
            ];
            let rows = collect_maps(&mut stmt, &cols)?;
            (
                vec![
                    "occurred_at", "action", "asset_tag", "serial_number", "recipient_name",
                    "purpose", "condition", "rounds_fired", "actor_name",
                ],
                rows,
            )
        }
        "transfers" => {
            let mut stmt = conn.prepare(
                "SELECT t.transfer_number, t.transfer_type, so.name, sd.name, t.status,
                        COALESCE(t.expires_at, ''), t.initiator_name,
                        COALESCE(t.origin_approver_name, ''), COALESCE(t.receiver_name, ''),
                        t.created_at, COALESCE(t.notes, '')
                 FROM site_transfers t
                 JOIN sites so ON so.id = t.origin_site_id
                 JOIN sites sd ON sd.id = t.dest_site_id
                 ORDER BY t.created_at DESC",
            )?;
            let cols = [
                "transfer_number", "transfer_type", "origin_site_name", "dest_site_name",
                "status", "expires_at", "initiator_name", "origin_approver_name",
                "receiver_name", "created_at", "notes",
            ];
            let rows = collect_maps(&mut stmt, &cols)?;
            (
                vec![
                    "transfer_number", "transfer_type", "origin_site_name", "dest_site_name",
                    "status", "expires_at", "initiator_name", "created_at",
                ],
                rows,
            )
        }
        "maintenance" => {
            let mut stmt = conn.prepare(
                "SELECT ms.name, a.asset_tag, a.serial_number, a.model, s.name,
                        mt.assigned_user_name, mt.due_at, mt.status,
                        COALESCE(mt.completed_at, ''), COALESCE(mt.completed_by_name, ''),
                        COALESCE(mt.completion_notes, '')
                 FROM maintenance_tasks mt
                 JOIN maintenance_schedules ms ON ms.id = mt.schedule_id
                 JOIN assets a ON a.id = mt.asset_id
                 JOIN sites s ON s.id = a.site_id
                 ORDER BY mt.due_at ASC",
            )?;
            let cols = [
                "schedule_name", "asset_tag", "serial_number", "model", "site_name",
                "assigned_user_name", "due_at", "status", "completed_at",
                "completed_by_name", "completion_notes",
            ];
            let rows = collect_maps(&mut stmt, &cols)?;
            (
                vec![
                    "schedule_name", "asset_tag", "model", "site_name", "assigned_user_name",
                    "due_at", "status", "completed_at",
                ],
                rows,
            )
        }
        "audit" => {
            let mut stmt = conn.prepare(
                "SELECT CAST(seq_id AS TEXT), occurred_at, actor_name, actor_auth_mode,
                        action_type, entity_type, entity_id, COALESCE(batch_id, ''),
                        summary, workstation_id, substr(entry_hash, 1, 16)
                 FROM audit_ledger
                 ORDER BY seq_id DESC
                 LIMIT 5000",
            )?;
            let cols = [
                "seq_id", "occurred_at", "actor_name", "actor_auth_mode", "action_type",
                "entity_type", "entity_id", "batch_id", "summary", "workstation_id",
                "entry_hash_prefix",
            ];
            let rows = collect_maps(&mut stmt, &cols)?;
            (
                vec![
                    "seq_id", "occurred_at", "actor_name", "action_type", "entity_type",
                    "summary", "workstation_id", "entry_hash_prefix",
                ],
                rows,
            )
        }
        "ammo" => {
            let mut stmt = conn.prepare(
                "SELECT s.name, al.caliber_name, al.manufacturer_name, al.product_name,
                        COALESCE(CAST(al.grain_weight AS TEXT), ''), al.bullet_type,
                        al.lot_number, CAST(al.qty_rounds AS TEXT),
                        CAST(al.low_stock_threshold AS TEXT),
                        CASE WHEN al.qty_rounds <= al.low_stock_threshold THEN 'LOW STOCK' ELSE 'OK' END,
                        COALESCE(CAST(al.cost_per_round AS TEXT), ''), COALESCE(al.notes, '')
                 FROM ammo_lots al
                 JOIN sites s ON s.id = al.site_id
                 ORDER BY s.name ASC, al.caliber_name ASC",
            )?;
            let cols = [
                "site_name", "caliber_name", "manufacturer_name", "product_name",
                "grain_weight", "bullet_type", "lot_number", "qty_rounds",
                "low_stock_threshold", "stock_status", "cost_per_round", "notes",
            ];
            let rows = collect_maps(&mut stmt, &cols)?;
            (
                vec![
                    "site_name", "caliber_name", "manufacturer_name", "product_name",
                    "bullet_type", "lot_number", "qty_rounds", "stock_status",
                ],
                rows,
            )
        }
        "bom" => {
            let mut stmt = conn.prepare(
                "SELECT a.asset_tag, a.serial_number, a.model, ac.part_code, ac.subsystem,
                        ac.display_name, ac.criticality, COALESCE(ac.manufacturer_name, ''),
                        COALESCE(ac.part_number, ''), COALESCE(ac.component_serial, ''),
                        ac.condition, ac.status, CAST(ac.round_count AS TEXT),
                        COALESCE(CAST(ac.service_interval_rounds AS TEXT), ''),
                        ac.installed_at, COALESCE(ac.removed_at, ''), COALESCE(ac.disposition, '')
                 FROM asset_components ac
                 JOIN assets a ON a.id = ac.asset_id
                 ORDER BY a.asset_tag ASC, ac.subsystem ASC, ac.part_code ASC",
            )?;
            let cols = [
                "asset_tag", "serial_number", "model", "part_code", "subsystem",
                "display_name", "criticality", "manufacturer_name", "part_number",
                "component_serial", "condition", "status", "round_count",
                "service_interval_rounds", "installed_at", "removed_at", "disposition",
            ];
            let rows = collect_maps(&mut stmt, &cols)?;
            (
                vec![
                    "asset_tag", "model", "part_code", "subsystem", "display_name",
                    "criticality", "manufacturer_name", "status", "condition", "round_count",
                ],
                rows,
            )
        }
        other => {
            return Err(AppError::Validation(format!(
                "Unsupported report domain '{}'",
                other
            )));
        }
    };

    // Apply optional filter AST
    if let Some(ref ast) = config.filter_ast {
        records.retain(|rec| filter_row_by_ast(rec, ast));
    }

    // Apply optional group_by / sort_by
    let sort_key = config.sort_by.as_deref().or(config.group_by.as_deref());
    if let Some(sk) = sort_key.filter(|s| !s.trim().is_empty()) {
        let desc = config
            .sort_dir
            .as_deref()
            .map(|d| d.eq_ignore_ascii_case("desc"))
            .unwrap_or(false);
        records.sort_by(|a, b| {
            let va = a.get(sk).map(|s| s.as_str()).unwrap_or("");
            let vb = b.get(sk).map(|s| s.as_str()).unwrap_or("");
            let ord = if let (Ok(na), Ok(nb)) = (va.parse::<f64>(), vb.parse::<f64>()) {
                na.partial_cmp(&nb).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                va.cmp(vb)
            };
            if desc { ord.reverse() } else { ord }
        });
    }

    let selected_keys: Vec<String> = if config.columns.is_empty() {
        default_cols.into_iter().map(|s| s.to_string()).collect()
    } else {
        config.columns.clone()
    };

    let headers: Vec<String> = selected_keys.iter().map(|k| pretty_col_label(k)).collect();
    let rows: Vec<Vec<String>> = records
        .iter()
        .map(|rec| {
            selected_keys
                .iter()
                .map(|k| rec.get(k).cloned().unwrap_or_default())
                .collect()
        })
        .collect();

    let title = config
        .header_title
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("Armory Tracker — {}", config.name));

    Ok(ReportDataset {
        title,
        domain,
        headers,
        rows,
        generated_at: Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string(),
    })
}

fn collect_maps(
    stmt: &mut rusqlite::Statement<'_>,
    col_names: &[&str],
) -> AppResult<Vec<HashMap<String, String>>> {
    let rows = stmt.query_map([], |row| {
        let mut map = HashMap::with_capacity(col_names.len());
        for (idx, name) in col_names.iter().enumerate() {
            let val: String = row.get(idx).unwrap_or_default();
            map.insert((*name).to_string(), val);
        }
        Ok(map)
    })?;

    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}
