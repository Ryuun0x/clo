use std::{fmt, io, ptr, slice};

use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};
use zeroize::Zeroizing;

use super::{Error, Result};

pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

pub fn protect(plain: &str) -> Result<Vec<u8>> {
    crypt(plain.as_bytes(), true, &[])
}

#[cfg(test)]
pub fn protect_with(plain: &str, entropy: &[u8]) -> Result<Vec<u8>> {
    crypt(plain.as_bytes(), true, entropy)
}

pub fn unprotect(blob: &[u8]) -> Result<Secret> {
    unprotect_with(blob, &[])
}

pub fn unprotect_with(blob: &[u8], entropy: &[u8]) -> Result<Secret> {
    let bytes = Zeroizing::new(crypt(blob, false, entropy)?);
    let text = std::str::from_utf8(&bytes).map_err(|_| Error::NotUtf8)?;
    Ok(Secret(Zeroizing::new(text.to_owned())))
}

fn crypt(data: &[u8], encrypt: bool, entropy: &[u8]) -> Result<Vec<u8>> {
    let len = u32::try_from(data.len())
        .map_err(|_| Error::Dpapi(io::Error::other("data too large for DPAPI")))?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: len,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let extra = CRYPT_INTEGER_BLOB {
        cbData: entropy.len() as u32,
        pbData: entropy.as_ptr().cast_mut(),
    };
    let extra = if entropy.is_empty() {
        ptr::null()
    } else {
        &raw const extra
    };

    let ok = unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                ptr::null(),
                extra,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                extra,
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
    };
    if ok == 0 {
        return Err(Error::Dpapi(io::Error::last_os_error()));
    }

    let size = output.cbData as usize;
    let result = unsafe { slice::from_raw_parts(output.pbData, size) }.to_vec();
    unsafe {
        ptr::write_bytes(output.pbData, 0, size);
        LocalFree(output.pbData.cast());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COOKIE: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--test-cookie-value";

    #[test]
    fn round_trip() {
        let blob = protect(COOKIE).unwrap();
        assert_eq!(unprotect(&blob).unwrap().expose(), COOKIE);
    }

    #[test]
    fn blob_does_not_contain_the_plain_text() {
        let blob = protect(COOKIE).unwrap();
        assert!(!blob.windows(COOKIE.len()).any(|w| w == COOKIE.as_bytes()));
    }

    #[test]
    fn debug_hides_the_value() {
        let secret = unprotect(&protect(COOKIE).unwrap()).unwrap();
        assert_eq!(format!("{secret:?}"), "Secret(***)");
    }

    #[test]
    fn garbage_is_rejected() {
        assert!(matches!(
            unprotect(b"not a dpapi blob"),
            Err(Error::Dpapi(_))
        ));
    }
}
