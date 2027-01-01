use std::collections::{HashMap, HashSet};
use std::path::Path;

use calamine::{open_workbook_auto, Data, Reader};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use uuid::Uuid;

use crate::audit::ledger::{
    append_audit_entry, check_idempotency, record_idempotency, AuditWriteParams,
};
use crate::domain::bom::{auto_select_blueprint_code, instantiate_blueprint_for_asset_tx};
use crate::error::{AppError, AppResult};
use crate::models::{
    ExecuteImportRequest, ImportResultDto, ImportRowError, SpreadsheetPreview, UserDto,
};

const MAX_PREVIEW_ROWS: usize = 25;
const MAX_IMPORT_ROWS: usize = 50_000;

fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if f.fract().abs() < 1e-9 && f.abs() < 1e15 {
                format!("{}", *f as i64)
            } else {
                format!("{}", f)
            }
        }
        Data::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Data::DateTime(dt) => {
            let days = dt.as_f64().floor() as i64;
            if let Some(base) = chrono::NaiveDate::from_ymd_opt(1899, 12, 30) {
                if let Some(d) = base.checked_add_days(chrono::Days::new(days.max(0) as u64)) {
                    return d.format("%Y-%m-%d").to_string();
                }
            }
            dt.as_f64().to_string()
        }
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_string(),
        Data::Error(e) => format!("{:?}", e),
    }
}

fn is_csv_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| matches!(ext.to_ascii_lowercase().as_str(), "csv" | "tsv" | "txt"))
        .unwrap_or(false)
}

fn suggest_field_for_header(header: &str) -> Option<&'static str> {
    let norm = header
        .trim()
        .to_lowercase()
        .replace(['_', '-', '/', '.'], " ");
    let compact: String = norm.split_whitespace().collect::<Vec<_>>().join(" ");

    match compact.as_str() {
        "serial" | "serial #" | "serial no" | "serial number" | "serial num" | "s n" | "sn"
        | "ser no" | "ser #" | "ser" => Some("serial_number"),
        "asset tag" | "tag" | "tag #" | "tag no" | "property tag" | "inv tag" | "inventory #"
        | "inventory no" | "inventory number" | "asset id" | "item tag" | "armory tag" => {
            Some("asset_tag")
        }
        "barcode" | "bar code" | "barcode value" | "qr" | "qr code" | "scan code" => {
            Some("barcode_value")
        }
        "category" | "type" | "asset type" | "weapon type" | "firearm type" | "class" => {
            Some("category")
        }
        "subcategory" | "sub category" | "subtype" | "sub type" | "classification" => {
            Some("subcategory")
        }
        "make" | "mfr" | "mfg" | "manufacturer" | "manufacturer name" | "brand" | "maker" => {
            Some("manufacturer_name")
        }
        "model" | "model #" | "model no" | "model name" | "weapon model" | "item model"
        | "description" => Some("model"),
        "caliber" | "cal" | "caliber gauge" | "gauge" | "ga" | "chamber" | "chambering"
        | "cartridge" | "caliber name" => Some("caliber_name"),
        "action" | "action type" | "operating system" | "mechanism" => Some("action_type"),
        "barrel" | "barrel length" | "barrel len" | "barrel in" | "barrel (in)"
        | "barrel length (in)" | "bbl" | "bbl length" | "blade length" => {
            Some("barrel_length_in")
        }
        "oal" | "overall length" | "overall length (in)" | "total length" => {
            Some("overall_length_in")
        }
        "weight" | "wt" | "weight oz" | "weight (oz)" => Some("weight_oz"),
        "finish" | "color" | "coating" => Some("finish"),
        "location" | "rack" | "vault" | "safe" | "bin" | "shelf" | "locker" | "storage"
        | "storage location" | "location code" | "sublocation" => Some("location_code"),
        "status" | "availability" => Some("status"),
        "condition" | "cond" | "serviceability" => Some("condition"),
        "rounds" | "round count" | "rds" | "shots" | "total rounds" => Some("round_count"),
        "nfa" | "nfa regulated" | "nfa item" | "class 3" | "title ii" => Some("nfa_regulated"),
        "tax stamp" | "nfa tax stamp" | "form 10" | "form 5" | "form 4" | "atf stamp" => {
            Some("nfa_tax_stamp")
        }
        "acquisition date" | "acquired" | "date acquired" | "purchase date" | "received date" => {
            Some("acquisition_date")
        }
        "cost" | "price" | "value" | "unit cost" | "acquisition cost" | "purchase price" => {
            Some("acquisition_cost")
        }
        "notes" | "comments" | "remarks" | "memo" | "armorer notes" => Some("notes"),
        _ => {
            // Secondary substring fallback
            if compact.contains("serial") {
                Some("serial_number")
            } else if compact.contains("caliber") || compact.contains("gauge") {
                Some("caliber_name")
            } else if compact.contains("manufact") || compact.contains("make") {
                Some("manufacturer_name")
            } else if compact.contains("barrel") {
                Some("barrel_length_in")
            } else if compact.contains("model") {
                Some("model")
            } else if compact.contains("tag") {
                Some("asset_tag")
            } else if compact.contains("rack") || compact.contains("vault") || compact.contains("location") {
                Some("location_code")
            } else if compact.contains("note") || compact.contains("comment") {
                Some("notes")
            } else {
                None
            }
        }
    }
}

pub fn preview_spreadsheet(
    file_path: &str,
    sheet_name: Option<&str>,
    header_row_index: Option<usize>,
) -> AppResult<SpreadsheetPreview> {
    let path = Path::new(file_path);
    if !path.exists() {
        return Err(AppError::NotFound(format!(
            "Spreadsheet file not found: {}",
            file_path
        )));
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("spreadsheet")
        .to_string();
    let hdr_idx = header_row_index.unwrap_or(0);

    let (sheets, selected_sheet, headers, sample_rows, total_rows) = if is_csv_path(path) {
        let delimiter = if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.eq_ignore_ascii_case("tsv"))
            .unwrap_or(false)
        {
            b'\t'
        } else {
            b','
        };
        let mut rdr = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .delimiter(delimiter)
            .from_path(path)
            .map_err(|e| AppError::ImportExport(format!("Failed to open CSV: {}", e)))?;

        let mut headers = Vec::new();
        let mut samples = Vec::new();
        let mut total_data_rows = 0usize;

        for (idx, rec_res) in rdr.records().enumerate() {
            let rec = rec_res
                .map_err(|e| AppError::ImportExport(format!("CSV read error at row {}: {}", idx + 1, e)))?;
            let row_vals: Vec<String> = rec.iter().map(|s| s.trim().to_string()).collect();
            if idx < hdr_idx {
                continue;
            }
            if idx == hdr_idx {
                headers = row_vals;
                continue;
            }
            if row_vals.iter().all(|c| c.is_empty()) {
                continue;
            }
            total_data_rows += 1;
            if samples.len() < MAX_PREVIEW_ROWS {
                samples.push(row_vals);
            }
        }

        (
            vec!["CSV".to_string()],
            "CSV".to_string(),
            headers,
            samples,
            total_data_rows,
        )
    } else {
        let mut wb = open_workbook_auto(path)
            .map_err(|e| AppError::ImportExport(format!("Failed to open workbook: {}", e)))?;
        let sheets = wb.sheet_names().to_vec();
        if sheets.is_empty() {
            return Err(AppError::ImportExport(
                "Workbook contains no worksheets".to_string(),
            ));
        }
        let selected = sheet_name
            .and_then(|req_s| sheets.iter().find(|s| s.as_str() == req_s).cloned())
            .unwrap_or_else(|| sheets[0].clone());

        let range = wb
            .worksheet_range(&selected)
            .map_err(|e| AppError::ImportExport(format!("Failed reading sheet '{}': {}", selected, e)))?;

        let mut headers = Vec::new();
        let mut samples = Vec::new();
        let mut total_data_rows = 0usize;

        for (idx, row) in range.rows().enumerate() {
            if idx < hdr_idx {
                continue;
            }
            let row_vals: Vec<String> = row.iter().map(cell_to_string).collect();
            if idx == hdr_idx {
                headers = row_vals;
                continue;
            }
            if row_vals.iter().all(|c| c.is_empty()) {
                continue;
            }
            total_data_rows += 1;
            if samples.len() < MAX_PREVIEW_ROWS {
                samples.push(row_vals);
            }
        }

        (sheets, selected, headers, samples, total_data_rows)
    };

    let mut suggested_mapping = HashMap::new();
    let mut used_targets = HashSet::new();
    for h in &headers {
        if h.is_empty() {
            continue;
        }
        if let Some(target) = suggest_field_for_header(h) {
            if !used_targets.contains(target) {
                suggested_mapping.insert(h.clone(), target.to_string());
                used_targets.insert(target);
            }
        }
    }

    Ok(SpreadsheetPreview {
        file_path: file_path.to_string(),
        file_name,
        sheets,
        selected_sheet,
        headers,
        sample_rows,
        total_rows,
        suggested_mapping,
    })
}

fn normalize_key(s: &str) -> String {
    s.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '.')
        .collect()
}

struct CatalogMatcher {
    caliber_map: HashMap<String, (String, String)>, // norm -> (id, canonical_name)
    mfr_map: HashMap<String, (String, String)>,     // norm -> (id, canonical_name)
    location_map: HashMap<String, String>,          // norm code/name -> location_id
}

impl CatalogMatcher {
    fn load(conn: &Connection, site_id: &str) -> AppResult<Self> {
        let mut caliber_map = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT id, name, aliases_json, metric_designation FROM catalog_calibers",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            })?;
            for r in rows {
                let (id, name, aliases_str, metric) = r?;
                caliber_map.insert(normalize_key(&name), (id.clone(), name.clone()));
                if let Some(m) = metric {
                    caliber_map
                        .entry(normalize_key(&m))
                        .or_insert((id.clone(), name.clone()));
                }
                if let Ok(aliases) = serde_json::from_str::<Vec<String>>(&aliases_str) {
                    for al in aliases {
                        caliber_map
                            .entry(normalize_key(&al))
                            .or_insert((id.clone(), name.clone()));
                    }
                }
            }
        }

        let mut mfr_map = HashMap::new();
        let mut mfr_by_id: HashMap<String, String> = HashMap::new();
        {
            let mut stmt = conn.prepare("SELECT id, name FROM catalog_manufacturers")?;
            let rows = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            for r in rows {
                let (id, name) = r?;
                mfr_by_id.insert(id.clone(), name.clone());
                mfr_map.insert(normalize_key(&name), (id.clone(), name.clone()));
            }
        }

        // Common LE/armory manufacturer abbreviations
        let abbrs = [
            ("sw", "mfr-sw"),
            ("sandw", "mfr-sw"),
            ("smithwesson", "mfr-sw"),
            ("hk", "mfr-hk"),
            ("handk", "mfr-hk"),
            ("hecklerkoch", "mfr-hk"),
            ("dd", "mfr-dd"),
            ("sig", "mfr-sig"),
            ("sigsauer", "mfr-sig"),
            ("rem", "mfr-remington"),
            ("fn", "mfr-fn"),
            ("fnh", "mfr-fn"),
            ("fnamerica", "mfr-fn"),
            ("cz", "mfr-cz"),
            ("czusa", "mfr-cz"),
            ("lmt", "mfr-lmt"),
            ("bcm", "mfr-bcm"),
            ("bravocompany", "mfr-bcm"),
            ("psa", "mfr-psa"),
            ("kac", "mfr-kac"),
            ("solgw", "mfr-solgw"),
            ("lwrc", "mfr-lwrc"),
            ("pws", "mfr-pws"),
            ("bt", "mfr-bt"),
            ("springfield", "mfr-springfield"),
            ("geissele", "mfr-geissele"),
            ("deftech", "mfr-deftech"),
            ("defensetechnology", "mfr-deftech"),
            ("ravin", "mfr-ravin"),
            ("tenpoint", "mfr-tenpoint"),
            ("vortex", "mfr-vortex"),
        ];
        for (abbr, target_id) in abbrs {
            if let Some(canon) = mfr_by_id.get(target_id) {
                mfr_map
                    .entry(abbr.to_string())
                    .or_insert((target_id.to_string(), canon.clone()));
            }
        }

        let mut location_map = HashMap::new();
        {
            let mut stmt =
                conn.prepare("SELECT id, code, name FROM site_locations WHERE site_id = ?1")?;
            let rows = stmt.query_map(params![site_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for r in rows {
                let (id, code, name) = r?;
                location_map.insert(normalize_key(&code), id.clone());
                location_map.insert(normalize_key(&name), id);
            }
        }

        Ok(Self {
            caliber_map,
            mfr_map,
            location_map,
        })
    }

    fn match_caliber(&self, raw: &str) -> (Option<String>, Option<String>) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return (None, None);
        }
        let key = normalize_key(trimmed);
        if let Some((id, canon)) = self.caliber_map.get(&key) {
            return (Some(id.clone()), Some(canon.clone()));
        }
        // Try without leading dot (e.g. ".308" vs "308")
        let nodot = key.trim_start_matches('.');
        if let Some((id, canon)) = self.caliber_map.get(nodot) {
            return (Some(id.clone()), Some(canon.clone()));
        }
        (None, Some(trimmed.to_string()))
    }

    fn match_manufacturer(&self, raw: &str) -> (Option<String>, String) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return (None, "Unknown".to_string());
        }
        let key = normalize_key(trimmed);
        if let Some((id, canon)) = self.mfr_map.get(&key) {
            return (Some(id.clone()), canon.clone());
        }
        // Fallback prefix match for e.g. "Colt Defense" -> "Colt"
        for (k, (id, canon)) in &self.mfr_map {
            if k.len() >= 4 && (key.starts_with(k) || k.starts_with(&key)) && key.len() >= 4 {
                return (Some(id.clone()), canon.clone());
            }
        }
        (None, trimmed.to_string())
    }

    fn match_location(&self, raw: &str) -> Option<String> {
        let key = normalize_key(raw);
        if key.is_empty() {
            return None;
        }
        self.location_map.get(&key).cloned()
    }
}

fn normalize_category(raw: &str, model: &str, caliber: Option<&str>) -> String {
    let s = raw.trim().to_lowercase();
    let m = model.to_lowercase();
    let c = caliber.unwrap_or("").to_lowercase();

    if s.contains("rifle") || s.contains("carbine") || s.contains("sbr") || s.contains("dmr") || s.contains("ar-15") || s.contains("ar15") || s.contains("long gun") {
        return "rifle".to_string();
    }
    if s.contains("revolver") {
        return "revolver".to_string();
    }
    if s.contains("pistol") || s.contains("handgun") || s.contains("sidearm") {
        return "pistol".to_string();
    }
    if s.contains("shotgun") || s.contains("gauge") {
        return "shotgun".to_string();
    }
    if s.contains("smg") || s.contains("pcc") || s.contains("submachine") {
        return "smg_pcc".to_string();
    }
    if s.contains("launcher") || s.contains("less-lethal") || s.contains("less lethal") || s.contains("40mm") || s.contains("37mm") {
        return "launcher".to_string();
    }
    if s.contains("crossbow") || s.contains("bow") || s.contains("archery") {
        return "crossbow".to_string();
    }
    if s.contains("knife") || s.contains("blade") || s.contains("dagger") {
        return "knife".to_string();
    }
    if s.contains("optic") || s.contains("scope") || s.contains("sight") || s.contains("red dot") || s.contains("thermal") || s.contains("light") || s.contains("nvg") {
        return "optic".to_string();
    }
    if s.contains("suppressor") || s.contains("silencer") || s.contains("can") {
        return "suppressor".to_string();
    }
    if s.contains("accessory") || s.contains("gear") {
        return "accessory".to_string();
    }

    // Infer from model or caliber if category column was blank
    if c.contains("gauge") || c.contains(".410") || m.contains("870") || m.contains("590") || m.contains("500") {
        "shotgun".to_string()
    } else if c.contains("5.56") || c.contains(".223") || c.contains(".308") || c.contains("6.5") || m.contains("ar-15") || m.contains("m4") || m.contains("10/22") {
        "rifle".to_string()
    } else if c.contains("9x19") || c.contains("9mm") || c.contains(".40") || c.contains(".45") || m.contains("glock") || m.contains("p320") || m.contains("1911") {
        "pistol".to_string()
    } else if c.contains("crossbow") || m.contains("ravin") || m.contains("tenpoint") {
        "crossbow".to_string()
    } else if c.contains("40mm") || c.contains("37mm") {
        "launcher".to_string()
    } else {
        "other".to_string()
    }
}

fn parse_clean_f64(raw: &str) -> Option<f64> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    if cleaned.is_empty() {
        None
    } else {
        cleaned.parse::<f64>().ok()
    }
}

fn parse_clean_i64(raw: &str) -> Option<i64> {
    parse_clean_f64(raw).map(|f| f.round() as i64)
}

fn parse_clean_bool(raw: &str) -> bool {
    matches!(
        raw.trim().to_lowercase().as_str(),
        "true" | "yes" | "y" | "1" | "nfa" | "regulated"
    )
}

fn normalize_condition(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "new" | "mint" | "unissued" => "new".to_string(),
        "serviceable" | "good" | "excellent" | "ok" | "active" | "ready" => {
            "serviceable".to_string()
        }
        "needs_inspection" | "inspect" | "needs inspection" | "fair" => {
            "needs_inspection".to_string()
        }
        "needs_repair" | "repair" | "needs repair" | "poor" | "damaged" => {
            "needs_repair".to_string()
        }
        "unserviceable" | "broken" | "deadlined" | "condemned" => "unserviceable".to_string(),
        _ => "serviceable".to_string(),
    }
}

fn normalize_status(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "in_vault" | "in vault" | "vault" | "available" | "in stock" | "armory" => {
            "in_vault".to_string()
        }
        "checked_out" | "checked out" | "issued" | "assigned" => "checked_out".to_string(),
        "in_repair" | "in repair" | "armorer" | "maintenance" => "in_repair".to_string(),
        "quarantined" | "evidence" | "hold" => "quarantined".to_string(),
        "retired" | "disposed" | "surplus" => "retired".to_string(),
        _ => "in_vault".to_string(),
    }
}

pub fn execute_spreadsheet_import(
    conn: &mut Connection,
    user: &UserDto,
    workstation_id: &str,
    req: ExecuteImportRequest,
) -> AppResult<ImportResultDto> {
    let path = Path::new(&req.file_path);
    if !path.exists() {
        return Err(AppError::NotFound(format!(
            "Import file not found: {}",
            req.file_path
        )));
    }

    let tx = crate::db::begin_immediate(conn)?;

    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        let parsed: ImportResultDto = serde_json::from_str(&cached)?;
        return Ok(parsed);
    }

    let site_tag_prefix: String = tx
        .query_row(
            "SELECT tag_prefix FROM sites WHERE id = ?1",
            params![&req.target_site_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| {
            AppError::NotFound(format!("Target site not found: {}", req.target_site_id))
        })?;

    let matcher = CatalogMatcher::load(&tx, &req.target_site_id)?;

    // Track existing serial numbers & tags in memory for fast O(1) duplicate checks
    let mut existing_serials: HashSet<String> = HashSet::new();
    let mut existing_tags: HashSet<String> = HashSet::new();
    {
        let mut stmt = tx.prepare("SELECT UPPER(serial_number), UPPER(asset_tag) FROM assets")?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for r in rows {
            let (sn, tag) = r?;
            existing_serials.insert(sn);
            existing_tags.insert(tag);
        }
    }

    // Load rows bounded to MAX_IMPORT_ROWS
    let (headers, data_rows): (Vec<String>, Vec<(usize, Vec<String>)>) = if is_csv_path(path) {
        let delimiter = if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.eq_ignore_ascii_case("tsv"))
            .unwrap_or(false)
        {
            b'\t'
        } else {
            b','
        };
        let mut rdr = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .delimiter(delimiter)
            .from_path(path)
            .map_err(|e| AppError::ImportExport(format!("Failed to read CSV: {}", e)))?;

        let mut hdrs = Vec::new();
        let mut rows = Vec::new();
        for (idx, rec_res) in rdr.records().enumerate() {
            let rec = rec_res
                .map_err(|e| AppError::ImportExport(format!("CSV parse error row {}: {}", idx + 1, e)))?;
            let vals: Vec<String> = rec.iter().map(|s| s.trim().to_string()).collect();
            if idx < req.header_row_index {
                continue;
            }
            if idx == req.header_row_index {
                hdrs = vals;
                continue;
            }
            if vals.iter().all(|c| c.is_empty()) {
                continue;
            }
            rows.push((idx + 1, vals));
            if rows.len() >= MAX_IMPORT_ROWS {
                break;
            }
        }
        (hdrs, rows)
    } else {
        let mut wb = open_workbook_auto(path)
            .map_err(|e| AppError::ImportExport(format!("Failed to open workbook: {}", e)))?;
        let sheets = wb.sheet_names().to_vec();
        let selected = req
            .sheet_name
            .as_deref()
            .and_then(|req_s| sheets.iter().find(|s| s.as_str() == req_s).cloned())
            .or_else(|| sheets.first().cloned())
            .ok_or_else(|| AppError::ImportExport("Workbook has no sheets".to_string()))?;

        let range = wb
            .worksheet_range(&selected)
            .map_err(|e| AppError::ImportExport(format!("Failed reading sheet '{}': {}", selected, e)))?;

        let mut hdrs = Vec::new();
        let mut rows = Vec::new();
        for (idx, row) in range.rows().enumerate() {
            if idx < req.header_row_index {
                continue;
            }
            let vals: Vec<String> = row.iter().map(cell_to_string).collect();
            if idx == req.header_row_index {
                hdrs = vals;
                continue;
            }
            if vals.iter().all(|c| c.is_empty()) {
                continue;
            }
            rows.push((idx + 1, vals));
            if rows.len() >= MAX_IMPORT_ROWS {
                break;
            }
        }
        (hdrs, rows)
    };

    // Map system_field -> column index
    let mut field_col: HashMap<String, usize> = HashMap::new();
    for (col_idx, header) in headers.iter().enumerate() {
        if let Some(sys_field) = req.field_mapping.get(header) {
            let trimmed = sys_field.trim();
            if !trimmed.is_empty() && trimmed != "ignore" {
                field_col.insert(trimmed.to_string(), col_idx);
            }
        }
    }

    let get_cell = |row: &[String], field: &str| -> String {
        field_col
            .get(field)
            .and_then(|&idx| row.get(idx))
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };

    let now_dt = Utc::now();
    let now = now_dt.to_rfc3339();
    let batch_id = format!(
        "IMP-{}-{}",
        now_dt.format("%Y%m%d"),
        &Uuid::new_v4().to_string()[..6].to_uppercase()
    );

    let mut rows_processed = 0usize;
    let mut imported_count = 0usize;
    let mut skipped_duplicates = 0usize;
    let mut error_rows: Vec<ImportRowError> = Vec::new();
    let mut seq_counter: i64 = tx.query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0))?;

    for (row_num, row_vals) in data_rows {
        rows_processed += 1;

        let serial_raw = get_cell(&row_vals, "serial_number");
        let model_raw = get_cell(&row_vals, "model");
        let mfr_raw = get_cell(&row_vals, "manufacturer_name");

        if serial_raw.is_empty() {
            error_rows.push(ImportRowError {
                row_number: row_num,
                reason: "Missing required Serial Number".to_string(),
            });
            continue;
        }

        let serial_upper = serial_raw.to_uppercase();
        if existing_serials.contains(&serial_upper) {
            if req.deduplicate_by_serial {
                skipped_duplicates += 1;
                continue;
            } else {
                error_rows.push(ImportRowError {
                    row_number: row_num,
                    reason: format!("Duplicate Serial Number '{}'", serial_raw),
                });
                continue;
            }
        }

        let (mfr_id, mfr_name) = matcher.match_manufacturer(&mfr_raw);
        let model = if model_raw.is_empty() {
            "Unspecified Model".to_string()
        } else {
            model_raw
        };

        let cal_raw = get_cell(&row_vals, "caliber_name");
        let (cal_id, cal_name) = matcher.match_caliber(&cal_raw);

        let cat_raw = get_cell(&row_vals, "category");
        let category = normalize_category(&cat_raw, &model, cal_name.as_deref());
        let subcategory = {
            let s = get_cell(&row_vals, "subcategory");
            if s.is_empty() { None } else { Some(s) }
        };

        let action_type = {
            let s = get_cell(&row_vals, "action_type");
            if s.is_empty() { None } else { Some(s) }
        };

        let mut asset_tag = get_cell(&row_vals, "asset_tag");
        if asset_tag.is_empty() || existing_tags.contains(&asset_tag.to_uppercase()) {
            loop {
                seq_counter += 1;
                let candidate = format!("{}-{:05}", site_tag_prefix, seq_counter);
                if !existing_tags.contains(&candidate.to_uppercase()) {
                    asset_tag = candidate;
                    break;
                }
            }
        }

        let barcode_value = {
            let b = get_cell(&row_vals, "barcode_value");
            if b.is_empty() {
                asset_tag.clone()
            } else {
                b
            }
        };

        let barrel_len = parse_clean_f64(&get_cell(&row_vals, "barrel_length_in"));
        let oal = parse_clean_f64(&get_cell(&row_vals, "overall_length_in"));
        let weight = parse_clean_f64(&get_cell(&row_vals, "weight_oz"));
        let finish = {
            let s = get_cell(&row_vals, "finish");
            if s.is_empty() { None } else { Some(s) }
        };
        let location_id = matcher.match_location(&get_cell(&row_vals, "location_code"));
        let status = normalize_status(&get_cell(&row_vals, "status"));
        let condition = normalize_condition(&get_cell(&row_vals, "condition"));
        let round_count = parse_clean_i64(&get_cell(&row_vals, "round_count")).unwrap_or(0).max(0);
        let nfa_regulated = parse_clean_bool(&get_cell(&row_vals, "nfa_regulated"))
            || category == "suppressor";
        let nfa_tax_stamp = {
            let s = get_cell(&row_vals, "nfa_tax_stamp");
            if s.is_empty() { None } else { Some(s) }
        };
        let acq_date = {
            let s = get_cell(&row_vals, "acquisition_date");
            if s.is_empty() { None } else { Some(s) }
        };
        let acq_cost = parse_clean_f64(&get_cell(&row_vals, "acquisition_cost"));
        let notes = {
            let s = get_cell(&row_vals, "notes");
            if s.is_empty() { None } else { Some(s) }
        };

        let blueprint_id = if req.auto_assign_blueprint {
            auto_select_blueprint_code(&category, &mfr_name, &model, action_type.as_deref())
                .map(|s| s.to_string())
        } else {
            None
        };

        let asset_id = Uuid::new_v4().to_string();
        let ins_res = tx.execute(
            "INSERT INTO assets
             (id, asset_tag, barcode_value, serial_number, category, subcategory,
              manufacturer_id, manufacturer_name, model, caliber_id, caliber_name,
              action_type, barrel_length_in, overall_length_in, weight_oz, finish,
              site_id, location_id, status, condition, round_count,
              assigned_user_id, assigned_user_name, blueprint_id,
              nfa_regulated, nfa_tax_stamp, acquisition_date, acquisition_cost,
              last_cleaned_at, last_inspected_at, custom_fields_json, notes,
              row_version, created_at, updated_at)
             VALUES
             (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
              ?17, ?18, ?19, ?20, ?21, NULL, NULL, ?22, ?23, ?24, ?25, ?26,
              NULL, NULL, '{}', ?27, 1, ?28, ?28)",
            params![
                &asset_id,
                &asset_tag,
                &barcode_value,
                &serial_raw,
                &category,
                &subcategory,
                &mfr_id,
                &mfr_name,
                &model,
                &cal_id,
                &cal_name,
                &action_type,
                barrel_len,
                oal,
                weight,
                &finish,
                &req.target_site_id,
                &location_id,
                &status,
                &condition,
                round_count,
                &blueprint_id,
                if nfa_regulated { 1 } else { 0 },
                &nfa_tax_stamp,
                &acq_date,
                acq_cost,
                &notes,
                &now
            ],
        );

        match ins_res {
            Ok(_) => {
                existing_serials.insert(serial_upper);
                existing_tags.insert(asset_tag.to_uppercase());
                if let Some(ref bp_id) = blueprint_id {
                    let _ = instantiate_blueprint_for_asset_tx(&tx, &asset_id, bp_id, Some(&mfr_name))?;
                    if round_count > 0 {
                        tx.execute(
                            "UPDATE asset_components SET round_count = ?1 WHERE asset_id = ?2",
                            params![round_count, &asset_id],
                        )?;
                    }
                }
                imported_count += 1;
            }
            Err(e) => {
                error_rows.push(ImportRowError {
                    row_number: row_num,
                    reason: format!("Insert failed: {}", e),
                });
            }
        }
    }

    // Save optional column mapping preset
    if let Some(preset_name) = req
        .save_preset_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let mapping_json = serde_json::to_string(&req.field_mapping)?;
        tx.execute(
            "INSERT INTO import_mapping_presets (id, name, mapping_json, created_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(name) DO UPDATE SET mapping_json = excluded.mapping_json",
            params![Uuid::new_v4().to_string(), preset_name, mapping_json, &now],
        )?;
    }

    let actor_name = format!("{} {}", user.first_name, user.last_name);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("spreadsheet");

    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &user.id,
            actor_name: &actor_name,
            actor_auth_mode: &user.auth_source,
            signature_hash: None,
            site_id: Some(&req.target_site_id),
            action_type: "SPREADSHEET_IMPORT",
            entity_type: "import_batch",
            entity_id: &batch_id,
            batch_id: Some(&batch_id),
            summary: &format!(
                "Imported {} assets from '{}' ({} processed, {} duplicates skipped, {} errors)",
                imported_count,
                file_name,
                rows_processed,
                skipped_duplicates,
                error_rows.len()
            ),
            before_json: None,
            after_json: Some(
                serde_json::json!({
                    "file_name": file_name,
                    "target_site_id": req.target_site_id,
                    "rows_processed": rows_processed,
                    "imported_count": imported_count,
                    "skipped_duplicates": skipped_duplicates,
                    "error_count": error_rows.len(),
                    "auto_assign_blueprint": req.auto_assign_blueprint
                })
                .to_string(),
            ),
            reason_notes: None,
            workstation_id,
        },
    )?;

    let result = ImportResultDto {
        batch_id,
        rows_processed,
        imported_count,
        skipped_duplicates,
        error_rows,
    };

    let res_json = serde_json::to_string(&result)?;
    record_idempotency(&tx, &req.client_op_id, &res_json)?;

    tx.commit()?;
    Ok(result)
}

pub fn list_import_presets(conn: &Connection) -> AppResult<Vec<(String, Value)>> {
    let mut stmt = conn.prepare(
        "SELECT name, mapping_json FROM import_mapping_presets ORDER BY name ASC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    let mut out = Vec::new();
    for r in rows {
        let (name, json_str) = r?;
        let val: Value = serde_json::from_str(&json_str).unwrap_or(Value::Null);
        out.push((name, val));
    }
    Ok(out)
}
