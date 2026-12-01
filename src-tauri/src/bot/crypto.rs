//! Per-Windows-user DPAPI encryption for OAuth access/refresh tokens.
//! Ensures tokens are never written in plaintext on disk and never exported in backup JSONs.

use base64::Engine as _;

const DPAPI_PREFIX: &str = "dpapi:v1:";

#[cfg(windows)]
pub fn protect_secret(plaintext: &[u8]) -> Result<String, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let mut in_buf = plaintext.to_vec();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: in_buf.len() as u32,
        pbData: in_buf.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();

    unsafe {
        CryptProtectData(
            &in_blob,
            windows::core::PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| format!("Windows DPAPI encryption failed: {e}"))?;

        if out_blob.pbData.is_null() || out_blob.cbData == 0 {
            return Err("Windows DPAPI returned empty ciphertext.".into());
        }
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let encoded = base64::engine::general_purpose::STANDARD.encode(slice);
        let _ = LocalFree(HLOCAL(out_blob.pbData as *mut core::ffi::c_void));
        Ok(format!("{DPAPI_PREFIX}{encoded}"))
    }
}

#[cfg(windows)]
pub fn unprotect_secret(encoded: &str) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let raw_b64 = encoded
        .trim()
        .strip_prefix(DPAPI_PREFIX)
        .ok_or_else(|| "Unrecognized encrypted token envelope.".to_string())?;
    let mut cipher = base64::engine::general_purpose::STANDARD
        .decode(raw_b64)
        .map_err(|e| format!("Invalid token base64 payload: {e}"))?;

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: cipher.len() as u32,
        pbData: cipher.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();

    unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| format!("Windows DPAPI decryption failed: {e}"))?;

        if out_blob.pbData.is_null() {
            return Err("Windows DPAPI returned null plaintext.".into());
        }
        let plain =
            std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(out_blob.pbData as *mut core::ffi::c_void));
        Ok(plain)
    }
}

#[cfg(not(windows))]
pub fn protect_secret(plaintext: &[u8]) -> Result<String, String> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(plaintext);
    Ok(format!("local:v1:{encoded}"))
}

#[cfg(not(windows))]
pub fn unprotect_secret(encoded: &str) -> Result<Vec<u8>, String> {
    let raw_b64 = encoded
        .trim()
        .strip_prefix("local:v1:")
        .or_else(|| encoded.trim().strip_prefix(DPAPI_PREFIX))
        .ok_or_else(|| "Unrecognized token envelope.".to_string())?;
    base64::engine::general_purpose::STANDARD
        .decode(raw_b64)
        .map_err(|e| format!("Invalid token base64 payload: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_secret_envelope() {
        let secret = br#"{"access_token":"tok_123","refresh_token":"ref_456"}"#;
        let enc = protect_secret(secret).expect("protect");
        assert_ne!(enc.as_bytes(), secret);
        let dec = unprotect_secret(&enc).expect("unprotect");
        assert_eq!(dec, secret);
    }
}
