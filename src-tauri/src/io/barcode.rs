use qrcode::{Color as QrColor, QrCode};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};

/// ISO/IEC 15417 Code 128 bar/space module widths (indices 0..=105 are 11 modules; 106 is STOP = 13 modules).
const CODE128_PATTERNS: [&[u8]; 107] = [
    &[2, 1, 2, 2, 2, 2], // 0: ' '
    &[2, 2, 2, 1, 2, 2], // 1: '!'
    &[2, 2, 2, 2, 2, 1], // 2: '"'
    &[1, 2, 1, 2, 2, 3], // 3: '#'
    &[1, 2, 1, 3, 2, 2], // 4: '$'
    &[1, 3, 1, 2, 2, 2], // 5: '%'
    &[1, 2, 2, 2, 1, 3], // 6: '&'
    &[1, 2, 2, 3, 1, 2], // 7: '\''
    &[1, 3, 2, 2, 1, 2], // 8: '('
    &[2, 2, 1, 2, 1, 3], // 9: ')'
    &[2, 2, 1, 3, 1, 2], // 10: '*'
    &[2, 3, 1, 2, 1, 2], // 11: '+'
    &[1, 1, 2, 2, 3, 2], // 12: ','
    &[1, 2, 2, 1, 3, 2], // 13: '-'
    &[1, 2, 2, 2, 3, 1], // 14: '.'
    &[1, 1, 3, 2, 2, 2], // 15: '/'
    &[1, 2, 3, 1, 2, 2], // 16: '0'
    &[1, 2, 3, 2, 2, 1], // 17: '1'
    &[2, 2, 3, 2, 1, 1], // 18: '2'
    &[2, 2, 1, 1, 3, 2], // 19: '3'
    &[2, 2, 1, 2, 3, 1], // 20: '4'
    &[2, 1, 3, 2, 1, 2], // 21: '5'
    &[2, 2, 3, 1, 1, 2], // 22: '6'
    &[3, 1, 2, 1, 3, 1], // 23: '7'
    &[3, 1, 1, 2, 2, 2], // 24: '8'
    &[3, 2, 1, 1, 2, 2], // 25: '9'
    &[3, 2, 1, 2, 2, 1], // 26: ':'
    &[3, 1, 2, 2, 1, 2], // 27: ';'
    &[3, 2, 2, 1, 1, 2], // 28: '<'
    &[3, 2, 2, 2, 1, 1], // 29: '='
    &[2, 1, 2, 1, 2, 3], // 30: '>'
    &[2, 1, 2, 3, 2, 1], // 31: '?'
    &[2, 3, 2, 1, 2, 1], // 32: '@'
    &[1, 1, 1, 3, 2, 3], // 33: 'A'
    &[1, 3, 1, 1, 2, 3], // 34: 'B'
    &[1, 3, 1, 3, 2, 1], // 35: 'C'
    &[1, 1, 2, 3, 1, 3], // 36: 'D'
    &[1, 3, 2, 1, 1, 3], // 37: 'E'
    &[1, 3, 2, 3, 1, 1], // 38: 'F'
    &[2, 1, 1, 3, 1, 3], // 39: 'G'
    &[2, 3, 1, 1, 1, 3], // 40: 'H'
    &[2, 3, 1, 3, 1, 1], // 41: 'I'
    &[1, 1, 2, 1, 3, 3], // 42: 'J'
    &[1, 1, 2, 3, 3, 1], // 43: 'K'
    &[1, 3, 2, 1, 3, 1], // 44: 'L'
    &[1, 1, 3, 1, 2, 3], // 45: 'M'
    &[1, 1, 3, 3, 2, 1], // 46: 'N'
    &[1, 3, 3, 1, 2, 1], // 47: 'O'
    &[3, 1, 3, 1, 2, 1], // 48: 'P'
    &[2, 1, 1, 3, 3, 1], // 49: 'Q'
    &[2, 3, 1, 1, 3, 1], // 50: 'R'
    &[2, 1, 3, 1, 1, 3], // 51: 'S'
    &[2, 1, 3, 3, 1, 1], // 52: 'T'
    &[2, 1, 3, 1, 3, 1], // 53: 'U'
    &[3, 1, 1, 1, 2, 3], // 54: 'V'
    &[3, 1, 1, 3, 2, 1], // 55: 'W'
    &[3, 3, 1, 1, 2, 1], // 56: 'X'
    &[3, 1, 2, 1, 1, 3], // 57: 'Y'
    &[3, 1, 2, 3, 1, 1], // 58: 'Z'
    &[3, 3, 2, 1, 1, 1], // 59: '['
    &[3, 1, 4, 1, 1, 1], // 60: '\\'
    &[2, 2, 1, 4, 1, 1], // 61: ']'
    &[4, 3, 1, 1, 1, 1], // 62: '^'
    &[1, 1, 1, 2, 2, 4], // 63: '_'
    &[1, 1, 1, 4, 2, 2], // 64: '`'
    &[1, 2, 1, 1, 2, 4], // 65: 'a'
    &[1, 2, 1, 4, 2, 1], // 66: 'b'
    &[1, 4, 1, 1, 2, 2], // 67: 'c'
    &[1, 4, 1, 2, 2, 1], // 68: 'd'
    &[1, 1, 2, 2, 1, 4], // 69: 'e'
    &[1, 1, 2, 4, 1, 2], // 70: 'f'
    &[1, 2, 2, 1, 1, 4], // 71: 'g'
    &[1, 2, 2, 4, 1, 1], // 72: 'h'
    &[1, 4, 2, 1, 1, 2], // 73: 'i'
    &[1, 4, 2, 2, 1, 1], // 74: 'j'
    &[2, 4, 1, 2, 1, 1], // 75: 'k'
    &[2, 2, 1, 1, 1, 4], // 76: 'l'
    &[4, 1, 3, 1, 1, 1], // 77: 'm'
    &[2, 4, 1, 1, 1, 2], // 78: 'n'
    &[1, 3, 4, 1, 1, 1], // 79: 'o'
    &[1, 1, 1, 2, 4, 2], // 80: 'p'
    &[1, 2, 1, 1, 4, 2], // 81: 'q'
    &[1, 2, 1, 2, 4, 1], // 82: 'r'
    &[1, 1, 4, 2, 1, 2], // 83: 's'
    &[1, 2, 4, 1, 1, 2], // 84: 't'
    &[1, 2, 4, 2, 1, 1], // 85: 'u'
    &[4, 1, 1, 2, 1, 2], // 86: 'v'
    &[4, 2, 1, 1, 1, 2], // 87: 'w'
    &[4, 2, 1, 2, 1, 1], // 88: 'x'
    &[2, 1, 2, 1, 4, 1], // 89: 'y'
    &[2, 1, 4, 1, 2, 1], // 90: 'z'
    &[4, 1, 2, 1, 2, 1], // 91: '{'
    &[1, 1, 1, 1, 4, 3], // 92: '|'
    &[1, 1, 1, 3, 4, 1], // 93: '}'
    &[1, 3, 1, 1, 4, 1], // 94: '~'
    &[1, 1, 4, 1, 1, 3], // 95: DEL
    &[1, 1, 4, 3, 1, 1], // 96: FNC3
    &[4, 1, 1, 1, 1, 3], // 97: FNC2
    &[4, 1, 1, 3, 1, 1], // 98: SHIFT
    &[1, 1, 3, 1, 4, 1], // 99: CODE C
    &[1, 1, 4, 1, 3, 1], // 100: FNC4
    &[3, 1, 1, 1, 4, 1], // 101: CODE A
    &[4, 1, 1, 1, 3, 1], // 102: FNC1
    &[2, 1, 1, 4, 1, 2], // 103: START A
    &[2, 1, 1, 2, 1, 4], // 104: START B
    &[2, 1, 1, 2, 3, 2], // 105: START C
    &[2, 3, 3, 1, 1, 1, 2], // 106: STOP
];

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn encode_code128b_bars(value: &str) -> Vec<u8> {
    let mut symbols: Vec<usize> = Vec::with_capacity(value.len() + 3);
    symbols.push(104); // START B

    let mut checksum: usize = 104;
    for (idx, b) in value.bytes().enumerate() {
        let code = if (32..=126).contains(&b) {
            (b - 32) as usize
        } else {
            0 // space fallback for non-printable
        };
        symbols.push(code);
        checksum += (idx + 1) * code;
    }
    symbols.push(checksum % 103);
    symbols.push(106); // STOP

    let mut widths = Vec::with_capacity(symbols.len() * 6 + 1);
    for sym in symbols {
        widths.extend_from_slice(CODE128_PATTERNS[sym]);
    }
    widths
}

fn render_code128_svg(value: &str, x: f64, y: f64, max_w: f64, height: f64) -> String {
    let widths = encode_code128b_bars(value);
    let total_modules: usize = widths.iter().map(|&w| w as usize).sum();
    let quiet_modules: usize = 10;
    let full_modules = (total_modules + quiet_modules * 2) as f64;
    let module_w = (max_w / full_modules).min(1.65);
    let actual_w = module_w * full_modules;
    let start_x = x + ((max_w - actual_w).max(0.0) / 2.0);

    let mut svg = String::new();
    let mut cursor_x = start_x + (quiet_modules as f64) * module_w;

    for (idx, &w) in widths.iter().enumerate() {
        let bar_w = (w as f64) * module_w;
        if idx % 2 == 0 {
            svg.push_str(&format!(
                r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="#0B1320"/>"##,
                cursor_x, y, bar_w, height
            ));
        }
        cursor_x += bar_w;
    }
    svg
}

fn render_qr_svg(payload: &str, x: f64, y: f64, size: f64) -> AppResult<String> {
    let code = QrCode::new(payload.as_bytes())
        .map_err(|e| AppError::ImportExport(format!("QR code generation failed: {}", e)))?;
    let dim = code.width();
    let colors = code.to_colors();
    let quiet = 4usize;
    let total_cells = dim + quiet * 2;
    let cell = size / (total_cells as f64);

    let mut svg = format!(
        r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="#FFFFFF" stroke="#CBD5E1" stroke-width="0.75" rx="3"/>"##,
        x, y, size, size
    );
    for row in 0..dim {
        for col in 0..dim {
            if colors[row * dim + col] == QrColor::Dark {
                let rx = x + ((col + quiet) as f64) * cell;
                let ry = y + ((row + quiet) as f64) * cell;
                svg.push_str(&format!(
                    r##"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="#0B1320"/>"##,
                    rx,
                    ry,
                    cell + 0.08,
                    cell + 0.08
                ));
            }
        }
    }
    Ok(svg)
}

fn truncate_label(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max_len.saturating_sub(1)).collect();
        format!("{}…", cut)
    }
}

/// Generates a clean, printable multi-label SVG sheet containing QR code, Code 128B barcode,
/// Asset Tag, Serial Number, Make/Model, Caliber, and Site code for every requested asset.
pub fn generate_barcode_labels_svg(
    conn: &Connection,
    asset_ids: &[String],
) -> AppResult<String> {
    if asset_ids.is_empty() {
        return Err(AppError::Validation(
            "Select at least one asset to generate barcode labels".to_string(),
        ));
    }

    struct LabelAsset {
        asset_tag: String,
        barcode_value: String,
        serial_number: String,
        manufacturer_name: String,
        model: String,
        caliber_name: String,
        site_code: String,
        nfa_regulated: bool,
    }

    let mut labels = Vec::with_capacity(asset_ids.len());
    for aid in asset_ids {
        let rec: Option<LabelAsset> = conn
            .query_row(
                "SELECT a.asset_tag, a.barcode_value, a.serial_number, a.manufacturer_name,
                        a.model, COALESCE(a.caliber_name, 'N/A'), s.code, a.nfa_regulated
                 FROM assets a
                 JOIN sites s ON s.id = a.site_id
                 WHERE a.id = ?1",
                params![aid],
                |r| {
                    Ok(LabelAsset {
                        asset_tag: r.get(0)?,
                        barcode_value: r.get(1)?,
                        serial_number: r.get(2)?,
                        manufacturer_name: r.get(3)?,
                        model: r.get(4)?,
                        caliber_name: r.get(5)?,
                        site_code: r.get(6)?,
                        nfa_regulated: r.get::<_, i64>(7)? != 0,
                    })
                },
            )
            .optional()?;
        if let Some(item) = rec {
            labels.push(item);
        }
    }

    if labels.is_empty() {
        return Err(AppError::NotFound(
            "None of the requested asset IDs were found".to_string(),
        ));
    }

    let cols = 2usize;
    let rows = (labels.len() + cols - 1) / cols;
    let label_w = 340.0_f64;
    let label_h = 168.0_f64;
    let gap_x = 18.0_f64;
    let gap_y = 16.0_f64;
    let pad = 16.0_f64;

    let sheet_w = pad * 2.0 + (cols as f64) * label_w + ((cols - 1) as f64) * gap_x;
    let sheet_h = pad * 2.0 + (rows as f64) * label_h + ((rows - 1) as f64) * gap_y;

    let mut svg = format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0}" height="{h:.0}" viewBox="0 0 {w:.0} {h:.0}">
<rect width="100%" height="100%" fill="#FFFFFF"/>
<style>
  .mo-hdr {{ font-family: 'Segoe UI', Arial, sans-serif; font-size: 9px; font-weight: 700; fill: #FFFFFF; letter-spacing: 0.6px; }}
  .mo-site {{ font-family: 'Consolas', 'Courier New', monospace; font-size: 9px; font-weight: 700; fill: #FDE68A; }}
  .mo-tag {{ font-family: 'Consolas', 'Courier New', monospace; font-size: 14px; font-weight: 700; fill: #0F294A; }}
  .mo-sn {{ font-family: 'Consolas', 'Courier New', monospace; font-size: 10px; font-weight: 600; fill: #1E293B; }}
  .mo-meta {{ font-family: 'Segoe UI', Arial, sans-serif; font-size: 9.5px; fill: #334155; }}
  .mo-bc-txt {{ font-family: 'Consolas', 'Courier New', monospace; font-size: 8.5px; fill: #0F172A; letter-spacing: 1.2px; }}
  .mo-nfa {{ font-family: 'Segoe UI', Arial, sans-serif; font-size: 8px; font-weight: 700; fill: #FFFFFF; }}
</style>
"##,
        w = sheet_w,
        h = sheet_h
    );

    for (idx, item) in labels.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let x = pad + (col as f64) * (label_w + gap_x);
        let y = pad + (row as f64) * (label_h + gap_y);

        // Card container
        svg.push_str(&format!(
            r##"<g transform="translate({x:.1},{y:.1})">
<rect x="0" y="0" width="{w:.1}" height="{h:.1}" rx="6" fill="#FFFFFF" stroke="#0F294A" stroke-width="1.2"/>
<path d="M 0 6 Q 0 0 6 0 L {wr:.1} 0 Q {w:.1} 0 {w:.1} 6 L {w:.1} 22 L 0 22 Z" fill="#0F294A"/>
<rect x="0" y="22" width="{w:.1}" height="2.2" fill="#C6A24C"/>
<text x="10" y="14.5" class="mo-hdr">ARMORY TRACKER</text>
<text x="{sx:.1}" y="14.5" text-anchor="end" class="mo-site">{site}</text>
"##,
            x = x,
            y = y,
            w = label_w,
            h = label_h,
            wr = label_w - 6.0,
            sx = label_w - 10.0,
            site = xml_escape(&item.site_code),
        ));

        // QR Code on right side encoding structured lookup payload
        let qr_payload = format!(
            "MOARMORY|TAG:{}|SN:{}|BC:{}|SITE:{}",
            item.asset_tag, item.serial_number, item.barcode_value, item.site_code
        );
        let qr_svg = render_qr_svg(&qr_payload, label_w - 90.0, 30.0, 80.0)?;
        svg.push_str(&qr_svg);

        // Asset metadata on left side
        svg.push_str(&format!(
            r##"<text x="10" y="42" class="mo-tag">{tag}</text>
<text x="10" y="57" class="mo-sn">S/N: {sn}</text>
<text x="10" y="72" class="mo-meta">{mk}</text>
<text x="10" y="86" class="mo-meta">Caliber: {cal}</text>
"##,
            tag = xml_escape(&truncate_label(&item.asset_tag, 20)),
            sn = xml_escape(&truncate_label(&item.serial_number, 24)),
            mk = xml_escape(&truncate_label(
                &format!("{} {}", item.manufacturer_name, item.model),
                32
            )),
            cal = xml_escape(&truncate_label(&item.caliber_name, 26)),
        ));

        if item.nfa_regulated {
            svg.push_str(
                r##"<rect x="10" y="93" width="66" height="14" rx="3" fill="#B91C1C"/>
<text x="43" y="103" text-anchor="middle" class="mo-nfa">NFA ITEM</text>
"##,
            );
        }

        // Code 128B Barcode across bottom
        let bc_svg = render_code128_svg(&item.barcode_value, 10.0, 115.0, label_w - 20.0, 34.0);
        svg.push_str(&bc_svg);

        svg.push_str(&format!(
            r##"<text x="{cx:.1}" y="160" text-anchor="middle" class="mo-bc-txt">{bc}</text>
</g>
"##,
            cx = label_w / 2.0,
            bc = xml_escape(&item.barcode_value),
        ));
    }

    svg.push_str("</svg>");
    Ok(svg)
}

/// Renders a standalone 220x220px SVG QR code for pairing iPads/phones with the desktop
/// LAN Mobile Companion Server URL.
pub fn generate_pairing_qr_svg(payload: &str) -> AppResult<String> {
    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "Pairing QR payload cannot be empty".to_string(),
        ));
    }

    let qr_inner = render_qr_svg(trimmed, 8.0, 8.0, 204.0)?;
    let svg = format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="220" height="220" viewBox="0 0 220 220">
<rect x="0" y="0" width="220" height="220" rx="10" fill="#FFFFFF" stroke="#0F294A" stroke-width="2"/>
{qr}
</svg>"##,
        qr = qr_inner
    );
    Ok(svg)
}

#[cfg(test)]
#[test]
#[ignore = "Requires Node, frontend dependencies and Chrome"]
fn browser_reads_printed_labels() {
    let temp = tempfile::tempdir().unwrap();
    let fixture = temp.path().join("labels.json");
    let code = "MO-TEST-123456";
    let bars = render_code128_svg(code, 0.0, 10.0, 450.0, 80.0);
    let label = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1350" height="300" viewBox="0 0 450 100"><rect width="450" height="100" fill="white"/>{bars}</svg>"#);
    let link = format!("http://192.0.2.1:8443/s/{}/mobile?pair={}.1234567890.{}#k={}",
        "a".repeat(32), "b".repeat(32), "c".repeat(64), "d".repeat(43));
    let qr = generate_pairing_qr_svg(&link).unwrap();
    std::fs::write(&fixture, serde_json::json!({ "code": code, "label": label, "link": link, "qr": qr }).to_string()).unwrap();
    let status = std::process::Command::new("node")
        .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())
        .args(["tests/peer-browser.mjs", "--labels"]).arg(&fixture).status().unwrap();
    assert!(status.success());
}
