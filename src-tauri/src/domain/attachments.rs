use std::path::Path;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::audit::ledger::{
    append_audit_entry, check_idempotency, record_idempotency, AuditWriteParams,
};
use crate::auth::local::full_name;
use crate::auth::rbac::{require_permission, Permission};
use crate::db::begin_immediate;
use crate::error::{AppError, AppResult};
use crate::models::{AssetPhotoDto, UploadAssetPhotoRequest, UserDto};
use crate::sync::engine::record_local_sync_op_tx;

pub const MAX_PHOTO_BYTES: usize = 12 * 1024 * 1024; // 12 MiB hard cap

/// Strips APP1 (EXIF/GPS/XMP) and COM segments from a JPEG stream in pure Rust
/// so GPS coordinates and camera metadata are never persisted.
pub fn strip_jpeg_exif(data: &[u8]) -> Vec<u8> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return data.to_vec();
    }
    let mut out = Vec::with_capacity(data.len());
    out.extend_from_slice(&data[0..2]); // SOI
    let mut i = 2usize;

    while i + 1 < data.len() {
        if data[i] != 0xFF {
            // Unexpected non-marker byte; copy remainder safely
            out.extend_from_slice(&data[i..]);
            return out;
        }
        // Skip fill 0xFF bytes
        while i < data.len() && data[i] == 0xFF {
            i += 1;
        }
        if i >= data.len() {
            break;
        }
        let marker = data[i];
        i += 1;

        // SOS (0xDA) or EOI (0xD9): copy marker + rest of compressed image stream verbatim
        if marker == 0xDA || marker == 0xD9 {
            out.push(0xFF);
            out.push(marker);
            out.extend_from_slice(&data[i..]);
            return out;
        }

        // Standalone markers without length (RST0..RST7, TEM, SOI)
        if matches!(marker, 0x01 | 0xD0..=0xD8) {
            out.push(0xFF);
            out.push(marker);
            continue;
        }

        if i + 2 > data.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > data.len() {
            // Malformed segment; abort stripping and copy remainder untouched
            out.push(0xFF);
            out.push(marker);
            out.extend_from_slice(&data[i..]);
            return out;
        }

        // Drop APP1 (0xE1: EXIF/GPS/XMP) and COM (0xFE: comments)
        if marker != 0xE1 && marker != 0xFE {
            out.push(0xFF);
            out.push(marker);
            out.extend_from_slice(&data[i..i + seg_len]);
        }
        i += seg_len;
    }

    out
}

fn extension_for_mime(mime: &str) -> &'static str {
    match mime.trim().to_lowercase().as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        _ => "jpg",
    }
}

fn map_photo_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AssetPhotoDto> {
    Ok(AssetPhotoDto {
        id: r.get(0)?,
        asset_id: r.get(1)?,
        file_name: r.get(2)?,
        mime_type: r.get(3)?,
        byte_size: r.get(4)?,
        sha256: r.get(5)?,
        caption: r.get(6)?,
        photo_type: r.get(7)?,
        captured_by_user_id: r.get(8)?,
        captured_by_name: r.get(9)?,
        source_device: r.get(10)?,
        captured_at: r.get(11)?,
    })
}

pub fn upload_asset_photo(
    conn: &mut Connection,
    photos_dir: &Path,
    actor: &UserDto,
    workstation_id: &str,
    req: UploadAssetPhotoRequest,
) -> AppResult<AssetPhotoDto> {
    require_permission(actor, Permission::ManageAssets)?;

    // Strip optional data URL prefix ("data:image/jpeg;base64,...")
    let b64_clean = match req.data_base64.find(',') {
        Some(idx) if req.data_base64[..idx].contains("base64") => &req.data_base64[idx + 1..],
        _ => req.data_base64.as_str(),
    };
    // Guard against absurdly large base64 payloads before decoding (~16 MiB base64 -> ~12 MiB binary)
    if b64_clean.len() > (MAX_PHOTO_BYTES * 4) / 3 + 1024 {
        return Err(AppError::Validation(
            "Photo exceeds maximum allowed size of 12 MB".to_string(),
        ));
    }

    let raw_bytes = B64
        .decode(b64_clean.trim())
        .map_err(|e| AppError::Validation(format!("Invalid base64 image payload: {e}")))?;
    if raw_bytes.is_empty() || raw_bytes.len() > MAX_PHOTO_BYTES {
        return Err(AppError::Validation(
            "Photo must be between 1 byte and 12 MB".to_string(),
        ));
    }

    let mime_type = if req.mime_type.trim().is_empty() {
        "image/jpeg".to_string()
    } else {
        req.mime_type.trim().to_lowercase()
    };
    let clean_bytes = if mime_type.contains("jpeg") || mime_type.contains("jpg") {
        strip_jpeg_exif(&raw_bytes)
    } else {
        raw_bytes
    };

    let mut hasher = Sha256::new();
    hasher.update(&clean_bytes);
    let sha256 = hex::encode(hasher.finalize());
    let ext = extension_for_mime(&mime_type);
    let rel_path = format!("{sha256}.{ext}");

    let tx = begin_immediate(conn)?;
    if let Some(cached) = check_idempotency(&tx, &req.client_op_id)? {
        return Ok(serde_json::from_str(&cached)?);
    }

    let asset_meta: Option<(String, String, String)> = tx
        .query_row(
            "SELECT site_id, asset_tag, serial_number FROM assets WHERE id = ?1",
            params![req.asset_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let (site_id, asset_tag, serial_number) =
        asset_meta.ok_or_else(|| AppError::NotFound(format!("Asset '{}' not found", req.asset_id)))?;

    // Deduplicate identical (asset_id, sha256)
    let existing: Option<AssetPhotoDto> = tx
        .query_row(
            "SELECT id, asset_id, file_name, mime_type, byte_size, sha256, caption,
                    photo_type, captured_by_user_id, captured_by_name, source_device, captured_at
             FROM asset_photos
             WHERE asset_id = ?1 AND sha256 = ?2 AND active = 1
             LIMIT 1",
            params![req.asset_id, sha256],
            map_photo_row,
        )
        .optional()?;
    if let Some(dup) = existing {
        record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&dup)?)?;
        tx.commit()?;
        return Ok(dup);
    }

    // Write image binary to local vault (content-addressed by sha256)
    std::fs::create_dir_all(photos_dir)?;
    let full_path = photos_dir.join(&rel_path);
    if !full_path.exists() {
        std::fs::write(&full_path, &clean_bytes)?;
    }

    let id = Uuid::now_v7().to_string();
    let now = Utc::now().to_rfc3339();
    let actor_name = full_name(actor);
    let photo_type = req
        .photo_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("general")
        .to_lowercase();
    let source_device = req
        .source_device
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("desktop")
        .to_lowercase();
    let file_name = if req.file_name.trim().is_empty() {
        format!("{asset_tag}-{}.{ext}", &id[id.len().saturating_sub(6)..])
    } else {
        req.file_name.trim().to_string()
    };
    let byte_size = clean_bytes.len() as i64;

    tx.execute(
        "INSERT INTO asset_photos (
            id, asset_id, file_name, mime_type, byte_size, sha256, storage_rel_path,
            caption, photo_type, captured_by_user_id, captured_by_name,
            source_device, captured_at, active
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 1)",
        params![
            id,
            req.asset_id,
            file_name,
            mime_type,
            byte_size,
            sha256,
            rel_path,
            req.caption.as_deref().map(str::trim),
            photo_type,
            actor.id,
            actor_name,
            source_device,
            now,
        ],
    )?;

    let dto = AssetPhotoDto {
        id: id.clone(),
        asset_id: req.asset_id.clone(),
        file_name: file_name.clone(),
        mime_type: mime_type.clone(),
        byte_size,
        sha256: sha256.clone(),
        caption: req.caption.clone(),
        photo_type: photo_type.clone(),
        captured_by_user_id: actor.id.clone(),
        captured_by_name: actor_name.clone(),
        source_device: source_device.clone(),
        captured_at: now.clone(),
    };

    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: Some(&site_id),
            action_type: "ASSET_PHOTO_UPLOAD",
            entity_type: "asset_photo",
            entity_id: &id,
            batch_id: None,
            summary: &format!(
                "Attached {} photo '{}' ({} bytes) to {} (S/N: {})",
                photo_type, file_name, byte_size, asset_tag, serial_number
            ),
            before_json: None,
            after_json: Some(serde_json::to_string(&dto)?),
            reason_notes: req.caption.as_deref(),
            workstation_id,
        },
    )?;

    let sync_payload = json!({
        "id": dto.id,
        "asset_id": dto.asset_id,
        "serial_number": serial_number,
        "file_name": dto.file_name,
        "mime_type": dto.mime_type,
        "byte_size": dto.byte_size,
        "sha256": dto.sha256,
        "storage_rel_path": rel_path,
        "caption": dto.caption,
        "photo_type": dto.photo_type,
        "source_device": dto.source_device,
        "captured_at": dto.captured_at,
    });
    record_local_sync_op_tx(
        &tx,
        "asset_photo",
        &id,
        Some(&serial_number),
        "photo_upload",
        &actor.id,
        &actor_name,
        &sync_payload,
    )?;

    record_idempotency(&tx, &req.client_op_id, &serde_json::to_string(&dto)?)?;
    tx.commit()?;
    Ok(dto)
}

pub fn list_asset_photos(conn: &Connection, asset_id: &str) -> AppResult<Vec<AssetPhotoDto>> {
    let mut stmt = conn.prepare(
        "SELECT id, asset_id, file_name, mime_type, byte_size, sha256, caption,
                photo_type, captured_by_user_id, captured_by_name, source_device, captured_at
         FROM asset_photos
         WHERE asset_id = ?1 AND active = 1
         ORDER BY captured_at DESC",
    )?;
    let rows = stmt
        .query_map(params![asset_id], map_photo_row)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn get_asset_photo_bytes(
    conn: &Connection,
    photos_dir: &Path,
    photo_id: &str,
) -> AppResult<(String, Vec<u8>)> {
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT mime_type, storage_rel_path FROM asset_photos WHERE id = ?1",
            params![photo_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (mime_type, rel_path) =
        row.ok_or_else(|| AppError::NotFound(format!("Photo '{photo_id}' not found")))?;
    // Prevent path traversal
    if rel_path.contains("..") || rel_path.contains('/') || rel_path.contains('\\') {
        return Err(AppError::Validation("Invalid photo storage path".to_string()));
    }
    let full_path = photos_dir.join(&rel_path);
    let bytes = std::fs::read(&full_path).map_err(|_| {
        AppError::NotFound(format!(
            "Photo binary '{}' is missing from local storage vault",
            rel_path
        ))
    })?;
    Ok((mime_type, bytes))
}

pub fn get_asset_photo_data_url(
    conn: &Connection,
    photos_dir: &Path,
    photo_id: &str,
) -> AppResult<String> {
    let (mime_type, bytes) = get_asset_photo_bytes(conn, photos_dir, photo_id)?;
    Ok(format!("data:{};base64,{}", mime_type, B64.encode(&bytes)))
}

pub fn archive_asset_photo(
    conn: &mut Connection,
    actor: &UserDto,
    workstation_id: &str,
    client_op_id: &str,
    photo_id: &str,
) -> AppResult<()> {
    require_permission(actor, Permission::ManageAssets)?;

    let tx = begin_immediate(conn)?;
    if check_idempotency(&tx, client_op_id)?.is_some() {
        return Ok(());
    }

    let meta: Option<(String, String)> = tx
        .query_row(
            "SELECT p.asset_id, a.site_id
             FROM asset_photos p
             JOIN assets a ON a.id = p.asset_id
             WHERE p.id = ?1",
            params![photo_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (_asset_id, site_id) =
        meta.ok_or_else(|| AppError::NotFound(format!("Photo '{photo_id}' not found")))?;

    tx.execute(
        "UPDATE asset_photos SET active = 0 WHERE id = ?1",
        params![photo_id],
    )?;

    let actor_name = full_name(actor);
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: &actor.id,
            actor_name: &actor_name,
            actor_auth_mode: &actor.auth_source,
            signature_hash: None,
            site_id: Some(&site_id),
            action_type: "ASSET_PHOTO_ARCHIVE",
            entity_type: "asset_photo",
            entity_id: photo_id,
            batch_id: None,
            summary: &format!("Archived asset photo '{}'", photo_id),
            before_json: None,
            after_json: Some(json!({"active": false}).to_string()),
            reason_notes: None,
            workstation_id,
        },
    )?;

    record_idempotency(&tx, client_op_id, r#"{"archived":true}"#)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_jpeg_exif_stripping_removes_app1_gps_segment() {
        // Minimal synthetic JPEG: SOI + APP1 ("Exif\0\0GPS_SECRET") + SOS + image bytes + EOI
        let mut fake_jpeg = vec![0xFF, 0xD8];
        // APP1 segment: marker FF E1, len 18 (0x00, 0x12), payload 16 bytes
        fake_jpeg.extend_from_slice(&[0xFF, 0xE1, 0x00, 0x12]);
        fake_jpeg.extend_from_slice(b"Exif\0\0GPS_SECRET");
        // SOS + payload + EOI
        fake_jpeg.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 1, 2, 3, 4, 5, 6, 0xFF, 0xD9]);

        let cleaned = strip_jpeg_exif(&fake_jpeg);
        assert_eq!(&cleaned[0..2], &[0xFF, 0xD8]);
        assert!(!cleaned.windows(10).any(|w| w == b"GPS_SECRET"));
        assert!(cleaned.windows(2).any(|w| w == [0xFF, 0xDA]));
    }
}
