use std::ptr::null_mut;
use windows_sys::{
    Win32::{
        Foundation::{ERROR_NOT_FOUND, GetLastError},
        Security::Credentials::{
            CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
            CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
        },
    },
    core::{PCWSTR, w},
};
use zeroize::{Zeroize, Zeroizing};

const YANDEX_CLIENT: PCWSTR = w!("Sealify.Yandex.Client");
const YANDEX_SESSION: PCWSTR = w!("Sealify.Yandex.Session");
const YANDEX_ID: PCWSTR = w!("Sealify.Yandex.ID");
const SPOTIFY_TOKEN: PCWSTR = w!("Sealify.Spotify.Token");
const ERROR: &str = "Не удалось обратиться к диспетчеру учётных данных Windows.";

pub(super) struct Credential {
    pub id: String,
    pub secret: Zeroizing<String>,
}

fn read(target: PCWSTR) -> Result<Option<Credential>, &'static str> {
    let mut ptr = null_mut();
    // SAFETY: both targets are fixed, nul-terminated wide strings. CredReadW
    // returns a single allocation, freed after copying the two fields.
    unsafe {
        if CredReadW(target, CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
            return if GetLastError() == ERROR_NOT_FOUND {
                Ok(None)
            } else {
                Err(ERROR)
            };
        }
        let row = &*ptr;
        let len = row.CredentialBlobSize as usize;
        let value = if row.UserName.is_null()
            || row.CredentialBlob.is_null()
            || len == 0
            || !len.is_multiple_of(2)
        {
            None
        } else {
            let user = windows_core::PCWSTR(row.UserName).to_string().ok();
            let bytes = std::slice::from_raw_parts_mut(row.CredentialBlob, len);
            let words = Zeroizing::new(
                bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| u16::from_le_bytes(*b))
                    .collect::<Vec<_>>(),
            );
            bytes.zeroize();
            user.zip(String::from_utf16(&words).ok())
                .map(|(id, secret)| Credential {
                    id,
                    secret: Zeroizing::new(secret),
                })
        };
        CredFree(ptr.cast());
        value.map(Some).ok_or(ERROR)
    }
}

pub(super) fn yandex_session() -> Result<Option<Credential>, &'static str> {
    if cfg!(test) {
        return Ok(None);
    }
    read(YANDEX_SESSION)
}

pub(super) fn yandex_session_save(id: &str, token: &str) -> Result<(), &'static str> {
    save_to(YANDEX_SESSION, id, token)
}

pub(super) fn yandex_id() -> Result<Option<Credential>, &'static str> {
    if cfg!(test) {
        return Ok(None);
    }
    read(YANDEX_ID)
}

pub(super) fn yandex_client() -> Result<Option<String>, &'static str> {
    if cfg!(test) {
        return Ok(None);
    }
    Ok(read(YANDEX_CLIENT)?.map(|c| c.id).or_else(|| {
        option_env!("SEALIFY_YANDEX_CLIENT_ID")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    }))
}

pub(super) fn yandex_save_client(id: &str) -> Result<(), &'static str> {
    save_to(YANDEX_CLIENT, id, id)
}

fn save_to(target: PCWSTR, id: &str, value: &str) -> Result<(), &'static str> {
    if cfg!(test) {
        return Err(ERROR);
    }
    write_credential(target, id, value)
}

fn write_credential(target: PCWSTR, id: &str, value: &str) -> Result<(), &'static str> {
    let mut user: Vec<_> = id.encode_utf16().chain([0]).collect();
    let mut secret = Zeroizing::new(value.encode_utf16().collect::<Vec<_>>());
    let size = secret.len() * 2;
    if size == 0 || size > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
        return Err(ERROR);
    }
    let row = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: target.cast_mut(),
        UserName: user.as_mut_ptr(),
        CredentialBlob: secret.as_mut_ptr().cast(),
        CredentialBlobSize: size as u32,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: CredWriteW copies the fields synchronously while all buffers live.
    if unsafe { CredWriteW(&row, 0) } == 0 {
        return Err(ERROR);
    }
    Ok(())
}

pub(super) fn yandex_clear() -> Result<(), &'static str> {
    clear_target(YANDEX_ID)?;
    clear_target(YANDEX_SESSION)
}

pub(super) fn spotify_token() -> Result<Option<Credential>, &'static str> {
    if cfg!(test) {
        return Ok(None);
    }
    read(SPOTIFY_TOKEN)
}

pub(super) fn spotify_save_token(token: &str) -> Result<(), &'static str> {
    save_to(SPOTIFY_TOKEN, "spotify", token)
}

pub(super) fn spotify_clear_token() -> Result<(), &'static str> {
    clear_target(SPOTIFY_TOKEN)
}

fn clear_target(target: PCWSTR) -> Result<(), &'static str> {
    if cfg!(test) {
        return Ok(());
    }
    delete_credential(target)
}

fn delete_credential(target: PCWSTR) -> Result<(), &'static str> {
    // SAFETY: target points to a live nul-terminated UTF-16 string.
    if unsafe {
        CredDeleteW(target, CRED_TYPE_GENERIC, 0) == 0 && GetLastError() != ERROR_NOT_FOUND
    } {
        return Err(ERROR);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "uses a temporary Windows credential with synthetic data"]
    fn local_windows_roundtrip() {
        struct TestTarget(Vec<u16>);
        impl Drop for TestTarget {
            fn drop(&mut self) {
                let _ = delete_credential(self.0.as_ptr());
            }
        }
        let name = format!("Sealify.Test.{:016x}", getrandom::u64().unwrap());
        let target = TestTarget(name.encode_utf16().chain([0]).collect());
        let ptr = target.0.as_ptr();
        for value in ["test-refresh", "test-access"] {
            write_credential(ptr, "test-client", value).unwrap();
            let record = read(ptr).unwrap().unwrap();
            assert_eq!(record.id, "test-client");
            assert_eq!(record.secret.as_str(), value);
        }
        delete_credential(ptr).unwrap();
        assert!(read(ptr).unwrap().is_none());
    }
}
