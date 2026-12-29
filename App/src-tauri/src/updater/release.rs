use super::{ERROR_CHECK, ERROR_VERIFY, Result, VERSION};
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{Client, StatusCode, redirect::Policy};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{ptr::null_mut, time::Duration};
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALG_HANDLE, BCryptDestroyKey, BCryptImportKeyPair,
    BCryptVerifySignature,
};

const KEY: &str = include_str!("../../../../Installer/UpdateKey.pub");
const LATEST: &str = "https://api.github.com/repos/drainyyaw/sealify-desktop/releases/latest";
pub const TAGS: &str = "https://raw.githubusercontent.com/drainyyaw/sealify-desktop/refs/tags";
pub const RELEASES: &str = "https://github.com/drainyyaw/sealify-desktop/releases";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

pub fn version(value: &str) -> Option<[u16; 3]> {
    let mut parts = value.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        *number = part.parse().ok()?;
        if part != number.to_string() {
            return None;
        }
    }
    parts.next().is_none().then_some(numbers)
}

fn newer(release: Release, current: &str) -> Result<Option<String>> {
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let tag = release.tag_name.strip_prefix('v').ok_or(ERROR_CHECK)?;
    Ok(
        (version(tag).ok_or(ERROR_CHECK)? > version(current).ok_or(ERROR_CHECK)?)
            .then(|| tag.to_owned()),
    )
}

pub fn client() -> Result<Client> {
    Client::builder()
        .user_agent(format!("Sealify/{VERSION}"))
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() < 5
                && matches!(
                    attempt.url().host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|_| ERROR_CHECK)
}

async fn metadata(client: &Client, url: &str, limit: usize) -> Result<Vec<u8>> {
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| ERROR_CHECK)?;
    if response.status() != StatusCode::OK {
        return Err(ERROR_CHECK);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| ERROR_CHECK)? {
        if bytes.len() + chunk.len() > limit {
            return Err(ERROR_CHECK);
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub async fn latest() -> Result<Option<String>> {
    let bytes = metadata(&client()?, LATEST, 512 * 1024).await?;
    newer(
        serde_json::from_slice(&bytes).map_err(|_| ERROR_CHECK)?,
        VERSION,
    )
}

fn signed(bytes: &[u8], signature: &[u8]) -> bool {
    let Ok(public) = STANDARD.decode(KEY.trim()) else {
        return false;
    };
    if signature.len() != 64 || public.len() != 72 {
        return false;
    }
    let digest = Sha256::digest(bytes);
    let mut key = null_mut();
    unsafe {
        if BCryptImportKeyPair(
            BCRYPT_ECDSA_P256_ALG_HANDLE,
            null_mut(),
            BCRYPT_ECCPUBLIC_BLOB,
            &mut key,
            public.as_ptr(),
            public.len() as u32,
            0,
        ) != 0
        {
            return false;
        }
        let result = BCryptVerifySignature(
            key,
            null_mut(),
            digest.as_ptr(),
            digest.len() as u32,
            signature.as_ptr(),
            signature.len() as u32,
            0,
        );
        BCryptDestroyKey(key);
        result == 0
    }
}

#[derive(Deserialize)]
pub struct Asset {
    pub size: u64,
    pub sha256: String,
}

#[derive(Deserialize)]
pub struct Manifest {
    version: String,
    pub lyrics: String,
    pub player: Asset,
    pub setup: Asset,
}

fn hash(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn verify(bytes: &[u8], signature: &[u8], expected: &str) -> Result<Manifest> {
    if !signed(bytes, signature) {
        return Err(ERROR_VERIFY);
    }
    let manifest: Manifest = serde_json::from_slice(bytes).map_err(|_| ERROR_VERIFY)?;
    if manifest.version != expected
        || !hash(&manifest.lyrics)
        || !hash(&manifest.player.sha256)
        || !hash(&manifest.setup.sha256)
        || !(1..=128 * 1024 * 1024).contains(&manifest.player.size)
        || !(1..=1024 * 1024 * 1024).contains(&manifest.setup.size)
    {
        return Err(ERROR_VERIFY);
    }
    Ok(manifest)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignedUpdate {
    manifest: String,
    signature: String,
}

fn unpack(bytes: &[u8], expected: &str) -> Result<Manifest> {
    let update: SignedUpdate = serde_json::from_slice(bytes).map_err(|_| ERROR_VERIFY)?;
    let signature = STANDARD
        .decode(update.signature)
        .map_err(|_| ERROR_VERIFY)?;
    verify(update.manifest.as_bytes(), &signature, expected)
}

pub async fn manifest(client: &Client, tags: &str, expected: &str) -> Result<Manifest> {
    version(expected).ok_or(ERROR_VERIFY)?;
    let url = format!("{tags}/v{expected}/Installer/Update.json");
    let bytes = metadata(client, &url, 8192).await?;
    unpack(&bytes, expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_strictly_newer_stable_version_tags() {
        let release = |tag: &str| Release {
            tag_name: tag.into(),
            draft: false,
            prerelease: false,
        };
        for tag in ["v0.12.10", "v0.13.0", "v0.9.99"] {
            assert_eq!(newer(release(tag), "0.13.0"), Ok(None));
        }
        for tag in ["v0.14.0", "v0.13.10", "v1.0.0"] {
            assert_eq!(
                newer(release(tag), "0.13.9").unwrap().as_deref(),
                Some(&tag[1..])
            );
        }
        for tag in [
            "v0.14.0-beta",
            "v1.0",
            "v1.0.01",
            "1.2.3",
            "v1.2.3/../4",
            "v1.2.+3",
        ] {
            assert!(newer(release(tag), "0.13.0").is_err());
        }
        for draft in [true, false] {
            assert_eq!(
                newer(
                    Release {
                        draft,
                        prerelease: !draft,
                        ..release("v2.0.0")
                    },
                    "1.0.0"
                ),
                Ok(None)
            );
        }
        assert!(!signed(b"{}", &[0; 64]));
    }

    #[test]
    fn signed_manifest_matches_tag_and_rejects_changes() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Installer/Update.json");
        let bytes = std::fs::read(path).unwrap();
        assert!(bytes.len() <= 8192);
        assert!(unpack(&bytes, VERSION).is_ok());
        assert!(unpack(&bytes, "99.99.99").is_err());
        let mut update: SignedUpdate = serde_json::from_slice(&bytes).unwrap();
        let mut signature = STANDARD.decode(&update.signature).unwrap();
        signature[0] ^= 1;
        assert!(verify(update.manifest.as_bytes(), &signature, VERSION).is_err());
        update.manifest.push(' ');
        let changed =
            serde_json::json!({"manifest": update.manifest, "signature": update.signature});
        assert!(unpack(changed.to_string().as_bytes(), VERSION).is_err());
        assert!(unpack(br#"{"manifest":"{}","signature":"!"}"#, VERSION).is_err());
    }

    #[test]
    #[ignore = "requires a locally signed release"]
    fn verify_built_release() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/release");
        let bytes = std::fs::read(root.join("Update.json")).unwrap();
        let assets = unpack(&bytes, VERSION).unwrap();
        if VERSION == "0.13.1" {
            let update: SignedUpdate = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(
                std::fs::read(root.join("latest.json")).unwrap(),
                update.manifest.as_bytes()
            );
            assert_eq!(
                std::fs::read(root.join("latest.json.sig")).unwrap(),
                STANDARD.decode(update.signature).unwrap()
            );
        }
        for (name, asset) in [
            ("SealifyUpdate.exe", assets.player),
            ("SealifySetup.exe", assets.setup),
        ] {
            super::super::open_verified(&root.join(name), &asset).unwrap();
        }
    }
}
