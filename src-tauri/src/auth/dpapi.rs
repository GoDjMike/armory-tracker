use base64::{engine::general_purpose::STANDARD as B64, Engine};

use crate::error::{AppError, AppResult};

#[cfg(windows)]
pub fn protect_bytes(plain: &[u8]) -> AppResult<Vec<u8>> {
    use std::ptr;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    if plain.is_empty() {
        return Ok(Vec::new());
    }

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };

    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };

    if ok == 0 || out_blob.pbData.is_null() {
        return Err(AppError::Internal(
            "Windows DPAPI CryptProtectData failed".to_string(),
        ));
    }

    let result = unsafe {
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        LocalFree(out_blob.pbData as _);
        vec
    };

    Ok(result)
}

#[cfg(windows)]
pub fn unprotect_bytes(cipher: &[u8]) -> AppResult<Vec<u8>> {
    use std::ptr;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    if cipher.is_empty() {
        return Ok(Vec::new());
    }

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: cipher.len() as u32,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            ptr::null_mut(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };

    if ok == 0 || out_blob.pbData.is_null() {
        return Err(AppError::Internal(
            "Windows DPAPI CryptUnprotectData failed".to_string(),
        ));
    }

    let result = unsafe {
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        LocalFree(out_blob.pbData as _);
        vec
    };

    Ok(result)
}

#[cfg(not(windows))]
pub fn protect_bytes(plain: &[u8]) -> AppResult<Vec<u8>> {
    Ok(plain.to_vec())
}

#[cfg(not(windows))]
pub fn unprotect_bytes(cipher: &[u8]) -> AppResult<Vec<u8>> {
    Ok(cipher.to_vec())
}

pub fn protect_string(plain: &str) -> AppResult<String> {
    let protected = protect_bytes(plain.as_bytes())?;
    Ok(format!("dpapi:{}", B64.encode(protected)))
}

pub fn unprotect_string(encoded: &str) -> AppResult<String> {
    let raw = encoded.strip_prefix("dpapi:").unwrap_or(encoded);
    let cipher = B64
        .decode(raw)
        .map_err(|e| AppError::Internal(format!("Invalid protected payload encoding: {e}")))?;
    let plain = unprotect_bytes(&cipher)?;
    String::from_utf8(plain)
        .map_err(|e| AppError::Internal(format!("Invalid UTF-8 in protected payload: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dpapi_roundtrip() {
        let secret = r#"{"access_token":"eyJ-test-token","refresh_token":"rt-12345"}"#;
        let protected = protect_string(secret).unwrap();
        assert!(protected.starts_with("dpapi:"));
        assert_ne!(protected, secret);
        let recovered = unprotect_string(&protected).unwrap();
        assert_eq!(recovered, secret);
    }
}
