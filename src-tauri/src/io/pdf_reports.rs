use std::fs::File;
use std::io::BufWriter;

use chrono::Utc;
use printpdf::path::{PaintMode, WindingOrder};
use printpdf::{
    BuiltinFont, Color, IndirectFontRef, Line, Mm, PdfDocument, PdfLayerReference, Point, Polygon,
    Rgb,
};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{AppError, AppResult};
use crate::io::excel_export::{fetch_custom_report_dataset, ReportDataset};
use crate::models::{AssetDto, CustomReportConfig};

fn map_pdf_err(e: printpdf::Error) -> AppError {
    AppError::ImportExport(format!("PDF generation error: {}", e))
}

/// Built-in PDF Helvetica/Courier uses WinAnsi encoding; normalize common Unicode punctuation
/// so printed manifests & receipts are always razor-sharp with zero missing-glyph boxes.
fn pdf_safe(s: &str) -> String {
    s.replace('—', "-")
        .replace('–', "-")
        .replace(['“', '”'], "\"")
        .replace(['‘', '’'], "'")
        .replace('•', "*")
        .replace('·', "|")
        .chars()
        .map(|c| if c.is_ascii() { c } else { ' ' })
        .collect()
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let safe = pdf_safe(s);
    if safe.len() <= max_chars {
        safe
    } else if max_chars > 3 {
        format!("{}...", &safe[..max_chars - 3])
    } else {
        safe[..max_chars].to_string()
    }
}

fn draw_filled_rect(
    layer: &PdfLayerReference,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rgb: (f32, f32, f32),
) {
    layer.set_fill_color(Color::Rgb(Rgb::new(rgb.0, rgb.1, rgb.2, None)));
    let ring = vec![
        (Point::new(Mm(x), Mm(y)), false),
        (Point::new(Mm(x + w), Mm(y)), false),
        (Point::new(Mm(x + w), Mm(y + h)), false),
        (Point::new(Mm(x), Mm(y + h)), false),
    ];
    layer.add_polygon(Polygon {
        rings: vec![ring],
        mode: PaintMode::Fill,
        winding_order: WindingOrder::NonZero,
    });
}

fn draw_stroked_rect(
    layer: &PdfLayerReference,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rgb: (f32, f32, f32),
    thickness: f32,
) {
    layer.set_outline_color(Color::Rgb(Rgb::new(rgb.0, rgb.1, rgb.2, None)));
    layer.set_outline_thickness(thickness);
    let points = vec![
        (Point::new(Mm(x), Mm(y)), false),
        (Point::new(Mm(x + w), Mm(y)), false),
        (Point::new(Mm(x + w), Mm(y + h)), false),
        (Point::new(Mm(x), Mm(y + h)), false),
    ];
    layer.add_line(Line {
        points,
        is_closed: true,
    });
}

fn draw_hline(
    layer: &PdfLayerReference,
    x1: f32,
    x2: f32,
    y: f32,
    rgb: (f32, f32, f32),
    thickness: f32,
) {
    layer.set_outline_color(Color::Rgb(Rgb::new(rgb.0, rgb.1, rgb.2, None)));
    layer.set_outline_thickness(thickness);
    layer.add_line(Line {
        points: vec![
            (Point::new(Mm(x1), Mm(y)), false),
            (Point::new(Mm(x2), Mm(y)), false),
        ],
        is_closed: false,
    });
}

const MO_NAVY: (f32, f32, f32) = (0.059, 0.161, 0.290); // #0F294A
const MO_GOLD: (f32, f32, f32) = (0.776, 0.635, 0.298); // #C6A24C
const ROW_ALT: (f32, f32, f32) = (0.960, 0.972, 0.985);
const BORDER_GRAY: (f32, f32, f32) = (0.80, 0.84, 0.88);
const TEXT_DARK: (f32, f32, f32) = (0.09, 0.12, 0.16);
const TEXT_MUTED: (f32, f32, f32) = (0.35, 0.40, 0.47);

fn draw_banner(
    layer: &PdfLayerReference,
    page_w: f32,
    page_h: f32,
    title: &str,
    subtitle: &str,
    font_bold: &IndirectFontRef,
    font_reg: &IndirectFontRef,
) {
    // Top Navy Header Banner
    draw_filled_rect(layer, 0.0, page_h - 22.0, page_w, 22.0, MO_NAVY);
    // Gold Accent Bar
    draw_filled_rect(layer, 0.0, page_h - 23.5, page_w, 1.5, MO_GOLD);

    layer.set_fill_color(Color::Rgb(Rgb::new(1.0, 1.0, 1.0, None)));
    layer.use_text(
        "ARMORY TRACKER",
        8.5,
        Mm(12.0),
        Mm(page_h - 8.5),
        font_bold,
    );
    layer.use_text(
        &truncate_chars(title, 92),
        13.0,
        Mm(12.0),
        Mm(page_h - 15.0),
        font_bold,
    );
    layer.set_fill_color(Color::Rgb(Rgb::new(0.86, 0.90, 0.95, None)));
    layer.use_text(
        &truncate_chars(subtitle, 120),
        7.5,
        Mm(12.0),
        Mm(page_h - 19.5),
        font_reg,
    );
}

fn draw_footer(
    layer: &PdfLayerReference,
    page_w: f32,
    page_num: usize,
    generated_at: &str,
    font_reg: &IndirectFontRef,
) {
    draw_hline(layer, 12.0, page_w - 12.0, 12.0, BORDER_GRAY, 0.4);
    layer.set_fill_color(Color::Rgb(Rgb::new(TEXT_MUTED.0, TEXT_MUTED.1, TEXT_MUTED.2, None)));
    layer.use_text(
        &format!(
            "ARMORY TRACKER RECORD | Generated: {} | Tamper-Evident Audit Chain Active",
            pdf_safe(generated_at)
        ),
        7.0,
        Mm(12.0),
        Mm(7.5),
        font_reg,
    );
    layer.use_text(
        &format!("Page {}", page_num),
        7.5,
        Mm(page_w - 25.0),
        Mm(7.5),
        font_reg,
    );
}

fn render_tabular_pdf(
    dataset: &ReportDataset,
    include_signature_block: bool,
    output_path: &str,
) -> AppResult<String> {
    // US Letter Landscape (279.4 x 215.9 mm) for crisp wide tables
    let page_w = 279.4_f32;
    let page_h = 215.9_f32;
    let margin = 12.0_f32;
    let usable_w = page_w - 2.0 * margin;

    let (doc, page1, layer1) = PdfDocument::new(
        &pdf_safe(&dataset.title),
        Mm(page_w),
        Mm(page_h),
        "Layer 1",
    );
    let font_reg = doc
        .add_builtin_font(BuiltinFont::Helvetica)
        .map_err(map_pdf_err)?;
    let font_bold = doc
        .add_builtin_font(BuiltinFont::HelveticaBold)
        .map_err(map_pdf_err)?;

    let col_count = dataset.headers.len().clamp(1, 10);
    let col_w = usable_w / (col_count as f32);
    let max_chars = ((col_w / 1.85) as usize).clamp(8, 36);

    let subtitle = format!(
        "Domain: {} | Total Records: {} | Generated: {}",
        dataset.domain.to_uppercase(),
        dataset.rows.len(),
        dataset.generated_at
    );

    let mut page_num = 1usize;
    let mut layer = doc.get_page(page1).get_layer(layer1);

    let draw_table_header = |lyr: &PdfLayerReference, y_top: f32| {
        draw_filled_rect(lyr, margin, y_top - 6.5, usable_w, 6.5, MO_NAVY);
        lyr.set_fill_color(Color::Rgb(Rgb::new(1.0, 1.0, 1.0, None)));
        for (c_idx, hdr) in dataset.headers.iter().take(col_count).enumerate() {
            let x = margin + (c_idx as f32) * col_w + 1.5;
            lyr.use_text(
                &truncate_chars(hdr, max_chars),
                7.5,
                Mm(x),
                Mm(y_top - 4.5),
                &font_bold,
            );
        }
    };

    draw_banner(&layer, page_w, page_h, &dataset.title, &subtitle, &font_bold, &font_reg);
    let mut y = page_h - 30.0;
    draw_table_header(&layer, y);
    y -= 6.5;

    let row_h = 5.6_f32;
    let bottom_limit = 20.0_f32;

    for (r_idx, row) in dataset.rows.iter().enumerate() {
        if y - row_h < bottom_limit {
            draw_footer(&layer, page_w, page_num, &dataset.generated_at, &font_reg);
            page_num += 1;
            let (new_page, new_layer) = doc.add_page(Mm(page_w), Mm(page_h), "Layer 1");
            layer = doc.get_page(new_page).get_layer(new_layer);
            draw_banner(&layer, page_w, page_h, &dataset.title, &subtitle, &font_bold, &font_reg);
            y = page_h - 30.0;
            draw_table_header(&layer, y);
            y -= 6.5;
        }

        if r_idx % 2 == 1 {
            draw_filled_rect(&layer, margin, y - row_h, usable_w, row_h, ROW_ALT);
        }
        draw_hline(&layer, margin, margin + usable_w, y - row_h, BORDER_GRAY, 0.25);

        layer.set_fill_color(Color::Rgb(Rgb::new(TEXT_DARK.0, TEXT_DARK.1, TEXT_DARK.2, None)));
        for (c_idx, val) in row.iter().take(col_count).enumerate() {
            let x = margin + (c_idx as f32) * col_w + 1.5;
            layer.use_text(
                &truncate_chars(val, max_chars),
                7.2,
                Mm(x),
                Mm(y - 4.0),
                &font_reg,
            );
        }
        y -= row_h;
    }

    if include_signature_block {
        if y < 48.0 {
            draw_footer(&layer, page_w, page_num, &dataset.generated_at, &font_reg);
            page_num += 1;
            let (new_page, new_layer) = doc.add_page(Mm(page_w), Mm(page_h), "Layer 1");
            layer = doc.get_page(new_page).get_layer(new_layer);
            draw_banner(&layer, page_w, page_h, &dataset.title, &subtitle, &font_bold, &font_reg);
            y = page_h - 36.0;
        }
        y -= 10.0;
        draw_stroked_rect(&layer, margin, y - 24.0, usable_w, 24.0, MO_NAVY, 0.6);
        layer.set_fill_color(Color::Rgb(Rgb::new(MO_NAVY.0, MO_NAVY.1, MO_NAVY.2, None)));
        layer.use_text(
            "CERTIFICATION AND VERIFICATION",
            8.5,
            Mm(margin + 4.0),
            Mm(y - 5.5),
            &font_bold,
        );
        layer.set_fill_color(Color::Rgb(Rgb::new(TEXT_DARK.0, TEXT_DARK.1, TEXT_DARK.2, None)));
        draw_hline(&layer, margin + 4.0, margin + 92.0, y - 16.0, TEXT_DARK, 0.5);
        layer.use_text(
            "Prepared / Certified By (Name, Badge & Signature)",
            7.0,
            Mm(margin + 4.0),
            Mm(y - 20.5),
            &font_reg,
        );

        draw_hline(&layer, margin + 102.0, margin + 188.0, y - 16.0, TEXT_DARK, 0.5);
        layer.use_text(
            "Reviewing Supervisor / Armorer Signature",
            7.0,
            Mm(margin + 102.0),
            Mm(y - 20.5),
            &font_reg,
        );

        draw_hline(&layer, margin + 198.0, margin + usable_w - 4.0, y - 16.0, TEXT_DARK, 0.5);
        layer.use_text(
            "Date / Time Verified",
            7.0,
            Mm(margin + 198.0),
            Mm(y - 20.5),
            &font_reg,
        );
    }

    draw_footer(&layer, page_w, page_num, &dataset.generated_at, &font_reg);

    let file = File::create(output_path)?;
    doc.save(&mut BufWriter::new(file)).map_err(map_pdf_err)?;
    Ok(output_path.to_string())
}

pub fn export_assets_pdf(
    assets: &[AssetDto],
    title: &str,
    output_path: &str,
) -> AppResult<String> {
    let headers = vec![
        "Asset Tag".to_string(),
        "Serial #".to_string(),
        "Category".to_string(),
        "Manufacturer".to_string(),
        "Model".to_string(),
        "Caliber".to_string(),
        "Barrel".to_string(),
        "Site".to_string(),
        "Status".to_string(),
        "Rounds".to_string(),
    ];
    let rows = assets
        .iter()
        .map(|a| {
            vec![
                a.asset_tag.clone(),
                a.serial_number.clone(),
                a.category.clone(),
                a.manufacturer_name.clone(),
                a.model.clone(),
                a.caliber_name.clone().unwrap_or_default(),
                a.barrel_length_in
                    .map(|b| format!("{:.1}\"", b))
                    .unwrap_or_default(),
                a.site_name.clone(),
                a.status.clone(),
                a.round_count.to_string(),
            ]
        })
        .collect();

    let ds = ReportDataset {
        title: title.to_string(),
        domain: "assets".to_string(),
        headers,
        rows,
        generated_at: Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string(),
    };
    render_tabular_pdf(&ds, true, output_path)
}

pub fn export_custom_report_pdf(
    conn: &Connection,
    config: &CustomReportConfig,
    output_path: &str,
) -> AppResult<String> {
    let ds = fetch_custom_report_dataset(conn, config)?;
    render_tabular_pdf(&ds, config.include_signature_block, output_path)
}

/// Generates an official US Letter Portrait Site-to-Site Transfer Manifest PDF
/// with serialized item check-off boxes and 3-stage custody signature blocks.
pub fn export_transfer_manifest_pdf(
    conn: &Connection,
    transfer_id: &str,
    output_path: &str,
) -> AppResult<String> {
    let row: (
        String,
        String,
        String,
        String,
        String,
        Option<String>,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
    ) = conn
        .query_row(
            "SELECT t.transfer_number, t.transfer_type, so.name, sd.name, t.status,
                    t.expires_at, t.initiator_name, t.initiator_signed_at,
                    t.origin_approver_name, t.origin_approved_at,
                    t.receiver_name, t.received_at, t.notes, t.created_at
             FROM site_transfers t
             JOIN sites so ON so.id = t.origin_site_id
             JOIN sites sd ON sd.id = t.dest_site_id
             WHERE t.id = ?1",
            params![transfer_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                    r.get(12)?,
                    r.get(13)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Site transfer not found: {}", transfer_id)))?;

    let (
        xfer_num,
        xfer_type,
        origin_name,
        dest_name,
        status,
        expires_at,
        initiator_name,
        initiator_signed,
        approver_name,
        approved_at,
        receiver_name,
        received_at,
        notes,
        created_at,
    ) = row;

    let mut item_stmt = conn.prepare(
        "SELECT a.asset_tag, a.serial_number, a.manufacturer_name, a.model,
                COALESCE(a.caliber_name, '-'), a.condition,
                ti.dispatched_verified, ti.received_verified
         FROM site_transfer_items ti
         JOIN assets a ON a.id = ti.asset_id
         WHERE ti.transfer_id = ?1
         ORDER BY a.asset_tag ASC",
    )?;
    let items: Vec<(String, String, String, String, String, String, bool, bool)> = item_stmt
        .query_map(params![transfer_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get::<_, i64>(6)? != 0,
                r.get::<_, i64>(7)? != 0,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let page_w = 215.9_f32;
    let page_h = 279.4_f32;
    let margin = 14.0_f32;
    let usable_w = page_w - 2.0 * margin;
    let generated_at = Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string();

    let (doc, page1, layer1) = PdfDocument::new(
        &format!("Transfer Manifest {}", xfer_num),
        Mm(page_w),
        Mm(page_h),
        "Layer 1",
    );
    let font_reg = doc
        .add_builtin_font(BuiltinFont::Helvetica)
        .map_err(map_pdf_err)?;
    let font_bold = doc
        .add_builtin_font(BuiltinFont::HelveticaBold)
        .map_err(map_pdf_err)?;
    let font_mono = doc
        .add_builtin_font(BuiltinFont::Courier)
        .map_err(map_pdf_err)?;

    let layer = doc.get_page(page1).get_layer(layer1);
    draw_banner(
        &layer,
        page_w,
        page_h,
        &format!("OFFICIAL SITE TRANSFER MANIFEST - {}", xfer_num),
        &format!(
            "Transfer Type: {} | Status: {} | Created: {}",
            xfer_type.to_uppercase(),
            status.to_uppercase(),
            created_at
        ),
        &font_bold,
        &font_reg,
    );

    let mut y = page_h - 32.0;

    // Metadata box
    draw_filled_rect(&layer, margin, y - 28.0, usable_w, 28.0, ROW_ALT);
    draw_stroked_rect(&layer, margin, y - 28.0, usable_w, 28.0, BORDER_GRAY, 0.5);

    layer.set_fill_color(Color::Rgb(Rgb::new(MO_NAVY.0, MO_NAVY.1, MO_NAVY.2, None)));
    layer.use_text("ORIGIN FACILITY:", 8.0, Mm(margin + 3.0), Mm(y - 6.0), &font_bold);
    layer.use_text("DESTINATION FACILITY:", 8.0, Mm(margin + 96.0), Mm(y - 6.0), &font_bold);
    layer.use_text("TRANSFER NUMBER:", 8.0, Mm(margin + 3.0), Mm(y - 16.0), &font_bold);
    layer.use_text("TEMP EXPIRATION:", 8.0, Mm(margin + 96.0), Mm(y - 16.0), &font_bold);

    layer.set_fill_color(Color::Rgb(Rgb::new(TEXT_DARK.0, TEXT_DARK.1, TEXT_DARK.2, None)));
    layer.use_text(&truncate_chars(&origin_name, 42), 9.0, Mm(margin + 3.0), Mm(y - 10.5), &font_reg);
    layer.use_text(&truncate_chars(&dest_name, 42), 9.0, Mm(margin + 96.0), Mm(y - 10.5), &font_reg);
    layer.use_text(&pdf_safe(&xfer_num), 9.0, Mm(margin + 3.0), Mm(y - 20.5), &font_mono);
    layer.use_text(
        &pdf_safe(expires_at.as_deref().unwrap_or("N/A (Permanent Transfer)")),
        9.0,
        Mm(margin + 96.0),
        Mm(y - 20.5),
        &font_reg,
    );

    if let Some(ref n) = notes {
        layer.use_text(
            &format!("Notes: {}", truncate_chars(n, 95)),
            7.5,
            Mm(margin + 3.0),
            Mm(y - 25.5),
            &font_reg,
        );
    }

    y -= 35.0;

    // Itemized Serialized Assets Table
    draw_filled_rect(&layer, margin, y - 7.0, usable_w, 7.0, MO_NAVY);
    layer.set_fill_color(Color::Rgb(Rgb::new(1.0, 1.0, 1.0, None)));
    let col_x = [
        margin + 2.0,
        margin + 12.0,
        margin + 42.0,
        margin + 78.0,
        margin + 126.0,
        margin + 154.0,
        margin + 172.0,
    ];
    let col_hdrs = ["CHK", "Asset Tag", "Serial Number", "Make / Model", "Caliber", "Out", "In"];
    for (x, h) in col_x.iter().zip(col_hdrs.iter()) {
        layer.use_text(*h, 7.8, Mm(*x), Mm(y - 4.8), &font_bold);
    }
    y -= 7.0;

    let row_h = 7.0_f32;
    for (idx, (tag, sn, mfr, mdl, cal, _cond, out_ok, in_ok)) in items.iter().enumerate() {
        if y < 95.0 {
            break;
        }
        if idx % 2 == 1 {
            draw_filled_rect(&layer, margin, y - row_h, usable_w, row_h, ROW_ALT);
        }
        draw_hline(&layer, margin, margin + usable_w, y - row_h, BORDER_GRAY, 0.3);

        // Draw physical verification check-off box
        draw_stroked_rect(&layer, margin + 3.0, y - 5.2, 3.5, 3.5, TEXT_DARK, 0.5);

        layer.set_fill_color(Color::Rgb(Rgb::new(TEXT_DARK.0, TEXT_DARK.1, TEXT_DARK.2, None)));
        layer.use_text(&truncate_chars(tag, 16), 8.0, Mm(col_x[1]), Mm(y - 4.8), &font_mono);
        layer.use_text(&truncate_chars(sn, 18), 8.0, Mm(col_x[2]), Mm(y - 4.8), &font_mono);
        layer.use_text(
            &truncate_chars(&format!("{} {}", mfr, mdl), 28),
            8.0,
            Mm(col_x[3]),
            Mm(y - 4.8),
            &font_reg,
        );
        layer.use_text(&truncate_chars(cal, 16), 7.8, Mm(col_x[4]), Mm(y - 4.8), &font_reg);
        layer.use_text(if *out_ok { "[X]" } else { "[ ]" }, 8.0, Mm(col_x[5]), Mm(y - 4.8), &font_mono);
        layer.use_text(if *in_ok { "[X]" } else { "[ ]" }, 8.0, Mm(col_x[6]), Mm(y - 4.8), &font_mono);

        y -= row_h;
    }

    // 3-Stage Chain of Custody Signature Block (pinned near bottom)
    let sig_top = 82.0_f32;
    draw_stroked_rect(&layer, margin, 18.0, usable_w, sig_top - 18.0, MO_NAVY, 0.7);
    draw_filled_rect(&layer, margin, sig_top - 7.0, usable_w, 7.0, MO_NAVY);
    layer.set_fill_color(Color::Rgb(Rgb::new(1.0, 1.0, 1.0, None)));
    layer.use_text(
        "THREE-STAGE CHAIN OF CUSTODY SIGNATURES (ORIGIN RELEASE & RECEIVING VERIFICATION)",
        8.0,
        Mm(margin + 3.0),
        Mm(sig_top - 4.8),
        &font_bold,
    );

    let stages = [
        (
            "1. TRANSFER INITIATOR:",
            initiator_name.as_str(),
            initiator_signed.as_str(),
            sig_top - 15.0,
        ),
        (
            "2. ORIGIN SITE APPROVER:",
            approver_name.as_deref().unwrap_or("______________________________"),
            approved_at.as_deref().unwrap_or("Pending"),
            sig_top - 34.0,
        ),
        (
            "3. RECEIVING CUSTODIAN:",
            receiver_name.as_deref().unwrap_or("______________________________"),
            received_at.as_deref().unwrap_or("Pending"),
            sig_top - 53.0,
        ),
    ];

    for (label, name, dt, sy) in stages {
        layer.set_fill_color(Color::Rgb(Rgb::new(MO_NAVY.0, MO_NAVY.1, MO_NAVY.2, None)));
        layer.use_text(label, 7.8, Mm(margin + 3.0), Mm(sy), &font_bold);
        layer.set_fill_color(Color::Rgb(Rgb::new(TEXT_DARK.0, TEXT_DARK.1, TEXT_DARK.2, None)));
        layer.use_text(&truncate_chars(name, 34), 8.2, Mm(margin + 48.0), Mm(sy), &font_reg);
        layer.use_text(
            &format!("Timestamp: {}", truncate_chars(dt, 24)),
            7.5,
            Mm(margin + 122.0),
            Mm(sy),
            &font_reg,
        );
        draw_hline(&layer, margin + 3.0, margin + 112.0, sy - 7.5, TEXT_DARK, 0.45);
        layer.set_fill_color(Color::Rgb(Rgb::new(TEXT_MUTED.0, TEXT_MUTED.1, TEXT_MUTED.2, None)));
        layer.use_text("Physical Signature / Badge #", 6.8, Mm(margin + 3.0), Mm(sy - 10.5), &font_reg);
    }

    draw_footer(&layer, page_w, 1, &generated_at, &font_reg);

    let file = File::create(output_path)?;
    doc.save(&mut BufWriter::new(file)).map_err(map_pdf_err)?;
    Ok(output_path.to_string())
}

/// Generates an official US Letter Portrait Asset Custody Receipt PDF
/// showing asset details, live BOM summary, latest custody transaction, and acknowledgment signature.
pub fn export_custody_receipt_pdf(
    conn: &Connection,
    asset_id: &str,
    output_path: &str,
) -> AppResult<String> {
    let asset: (
        String,
        String,
        String,
        String,
        String,
        String,
        Option<String>,
        Option<f64>,
        String,
        String,
        String,
        i64,
        Option<String>,
        Option<String>,
    ) = conn
        .query_row(
            "SELECT a.asset_tag, a.serial_number, a.barcode_value, a.category,
                    a.manufacturer_name, a.model, a.caliber_name, a.barrel_length_in,
                    s.name, a.status, a.condition, a.round_count,
                    a.assigned_user_name, a.nfa_tax_stamp
             FROM assets a
             JOIN sites s ON s.id = a.site_id
             WHERE a.id = ?1",
            params![asset_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                    r.get(12)?,
                    r.get(13)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Asset not found: {}", asset_id)))?;

    let latest_custody: Option<(
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        String,
        String,
        Option<String>,
    )> = conn
        .query_row(
            "SELECT action, recipient_name, recipient_badge, purpose, expected_return_at,
                    condition, actor_name, occurred_at, notes
             FROM custody_transactions
             WHERE asset_id = ?1
             ORDER BY occurred_at DESC
             LIMIT 1",
            params![asset_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                ))
            },
        )
        .optional()?;

    let comp_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM asset_components WHERE asset_id = ?1 AND removed_at IS NULL",
        params![asset_id],
        |r| r.get(0),
    )?;

    let page_w = 215.9_f32;
    let page_h = 279.4_f32;
    let margin = 14.0_f32;
    let usable_w = page_w - 2.0 * margin;
    let generated_at = Utc::now().format("%Y-%m-%d %H:%M:%S UTC").to_string();

    let (doc, page1, layer1) = PdfDocument::new(
        &format!("Custody Receipt {}", asset.0),
        Mm(page_w),
        Mm(page_h),
        "Layer 1",
    );
    let font_reg = doc
        .add_builtin_font(BuiltinFont::Helvetica)
        .map_err(map_pdf_err)?;
    let font_bold = doc
        .add_builtin_font(BuiltinFont::HelveticaBold)
        .map_err(map_pdf_err)?;
    let font_mono = doc
        .add_builtin_font(BuiltinFont::Courier)
        .map_err(map_pdf_err)?;

    let layer = doc.get_page(page1).get_layer(layer1);
    draw_banner(
        &layer,
        page_w,
        page_h,
        &format!("OFFICIAL ASSET CUSTODY RECEIPT - {}", asset.0),
        &format!("Home Site: {} | Serial Number: {}", asset.8, asset.1),
        &font_bold,
        &font_reg,
    );

    let mut y = page_h - 34.0;

    // Section 1: Asset Specification Card
    draw_filled_rect(&layer, margin, y - 7.0, usable_w, 7.0, MO_NAVY);
    layer.set_fill_color(Color::Rgb(Rgb::new(1.0, 1.0, 1.0, None)));
    layer.use_text("1. SERIALIZED ASSET IDENTIFICATION", 8.5, Mm(margin + 3.0), Mm(y - 4.8), &font_bold);
    y -= 7.0;

    draw_stroked_rect(&layer, margin, y - 54.0, usable_w, 54.0, BORDER_GRAY, 0.5);
    let pairs = [
        ("Asset Tag:", asset.0.as_str(), "Serial Number:", asset.1.as_str()),
        ("Barcode:", asset.2.as_str(), "Category:", asset.3.as_str()),
        ("Manufacturer:", asset.4.as_str(), "Model:", asset.5.as_str()),
        (
            "Caliber / Gauge:",
            asset.6.as_deref().unwrap_or("N/A"),
            "Barrel Length:",
            &asset
                .7
                .map(|b| format!("{:.2} in", b))
                .unwrap_or_else(|| "N/A".to_string()),
        ),
        ("Status:", asset.9.as_str(), "Condition:", asset.10.as_str()),
        (
            "Lifetime Rounds:",
            &asset.11.to_string(),
            "Tracked BOM Parts:",
            &format!("{} active components", comp_count),
        ),
        (
            "Assigned Custodian:",
            asset.12.as_deref().unwrap_or("Unassigned (In Vault)"),
            "NFA Tax Stamp:",
            asset.13.as_deref().unwrap_or("Non-NFA"),
        ),
    ];

    let mut py = y - 7.0;
    for (k1, v1, k2, v2) in pairs {
        layer.set_fill_color(Color::Rgb(Rgb::new(MO_NAVY.0, MO_NAVY.1, MO_NAVY.2, None)));
        layer.use_text(k1, 8.0, Mm(margin + 3.0), Mm(py), &font_bold);
        layer.use_text(k2, 8.0, Mm(margin + 96.0), Mm(py), &font_bold);
        layer.set_fill_color(Color::Rgb(Rgb::new(TEXT_DARK.0, TEXT_DARK.1, TEXT_DARK.2, None)));
        layer.use_text(&truncate_chars(v1, 30), 8.2, Mm(margin + 34.0), Mm(py), &font_mono);
        layer.use_text(&truncate_chars(v2, 30), 8.2, Mm(margin + 128.0), Mm(py), &font_mono);
        py -= 7.2;
    }

    y -= 62.0;

    // Section 2: Latest Custody Transaction Details
    draw_filled_rect(&layer, margin, y - 7.0, usable_w, 7.0, MO_NAVY);
    layer.set_fill_color(Color::Rgb(Rgb::new(1.0, 1.0, 1.0, None)));
    layer.use_text("2. CUSTODY TRANSACTION RECORD", 8.5, Mm(margin + 3.0), Mm(y - 4.8), &font_bold);
    y -= 7.0;

    draw_filled_rect(&layer, margin, y - 48.0, usable_w, 48.0, ROW_ALT);
    draw_stroked_rect(&layer, margin, y - 48.0, usable_w, 48.0, BORDER_GRAY, 0.5);
    layer.set_fill_color(Color::Rgb(Rgb::new(TEXT_DARK.0, TEXT_DARK.1, TEXT_DARK.2, None)));

    if let Some((act, recip, badge, purpose, exp_ret, cond, actor, ts, notes)) = latest_custody {
        let lines = [
            format!("Transaction Action : {}", act.to_uppercase()),
            format!("Recipient          : {} (Badge: {})", recip, badge.as_deref().unwrap_or("N/A")),
            format!("Purpose            : {}", purpose.as_deref().unwrap_or("Standard Duty / Operational")),
            format!("Issued / Returned  : {} by {}", ts, actor),
            format!("Expected Return    : {}", exp_ret.as_deref().unwrap_or("Open / Permanent Duty Issue")),
            format!("Recorded Condition : {}", cond.to_uppercase()),
            format!("Armorer Notes      : {}", notes.as_deref().unwrap_or("None")),
        ];
        let mut cy = y - 7.5;
        for line in lines {
            layer.use_text(&truncate_chars(&line, 96), 8.4, Mm(margin + 4.0), Mm(cy), &font_reg);
            cy -= 6.2;
        }
    } else {
        layer.use_text(
            "No prior check-out / check-in transactions recorded for this asset. Currently held in armory inventory.",
            8.5,
            Mm(margin + 4.0),
            Mm(y - 12.0),
            &font_reg,
        );
    }

    y -= 58.0;

    // Section 3: Custody Acknowledgment & Signatures
    draw_stroked_rect(&layer, margin, y - 58.0, usable_w, 58.0, MO_NAVY, 0.7);
    layer.set_fill_color(Color::Rgb(Rgb::new(MO_NAVY.0, MO_NAVY.1, MO_NAVY.2, None)));
    layer.use_text(
        "3. PROPERTY ACCOUNTABILITY ACKNOWLEDGMENT",
        8.5,
        Mm(margin + 4.0),
        Mm(y - 7.0),
        &font_bold,
    );
    layer.set_fill_color(Color::Rgb(Rgb::new(TEXT_DARK.0, TEXT_DARK.1, TEXT_DARK.2, None)));
    layer.use_text(
        "I acknowledge receipt of the serialized equipment listed above in the stated condition.",
        8.0,
        Mm(margin + 4.0),
        Mm(y - 14.0),
        &font_reg,
    );
    layer.use_text(
        "I accept full custodial responsibility for safe storage, lawful use, malfunction reporting, and timely return.",
        8.0,
        Mm(margin + 4.0),
        Mm(y - 19.5),
        &font_reg,
    );

    draw_hline(&layer, margin + 4.0, margin + 106.0, y - 34.0, TEXT_DARK, 0.5);
    layer.use_text("Recipient Signature & Badge Number", 7.2, Mm(margin + 4.0), Mm(y - 38.0), &font_reg);
    draw_hline(&layer, margin + 116.0, margin + usable_w - 4.0, y - 34.0, TEXT_DARK, 0.5);
    layer.use_text("Date / Time", 7.2, Mm(margin + 116.0), Mm(y - 38.0), &font_reg);

    draw_hline(&layer, margin + 4.0, margin + 106.0, y - 50.0, TEXT_DARK, 0.5);
    layer.use_text("Issuing / Receiving Armorer Signature", 7.2, Mm(margin + 4.0), Mm(y - 54.0), &font_reg);
    draw_hline(&layer, margin + 116.0, margin + usable_w - 4.0, y - 50.0, TEXT_DARK, 0.5);
    layer.use_text("Date / Time", 7.2, Mm(margin + 116.0), Mm(y - 54.0), &font_reg);

    draw_footer(&layer, page_w, 1, &generated_at, &font_reg);

    let file = File::create(output_path)?;
    doc.save(&mut BufWriter::new(file)).map_err(map_pdf_err)?;
    Ok(output_path.to_string())
}
