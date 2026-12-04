// Secrets at rest (API keys, connector tokens): encrypted with Windows' DPAPI for this Windows user, stored as hex.
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
use windows::core::w;

fn run(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if protect {
            CryptProtectData(&input, w!("Pebble Native"), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        ok.ok()?;
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(bytes)
    }
}

pub fn protect(secret: &str) -> Option<String> {
    run(secret.as_bytes(), true).map(|b| b.iter().map(|x| format!("{x:02x}")).collect())
}

/// None when it isn't ours (another Windows user's, or damaged).
pub fn unprotect(stored: &str) -> Option<String> {
    if !stored.len().is_multiple_of(2) { return None }
    let bytes: Option<Vec<u8>> = (0..stored.len()).step_by(2).map(|i| u8::from_str_radix(stored.get(i..i + 2)?, 16).ok()).collect();
    String::from_utf8(run(&bytes?, false)?).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip() {
        let s = super::protect("sk-test-123").unwrap();
        assert!(!s.contains("sk-test"));
        assert_eq!(super::unprotect(&s).as_deref(), Some("sk-test-123"));
        assert_eq!(super::unprotect("zz"), None);
        assert_eq!(super::unprotect("abcd"), None);
    }
}
