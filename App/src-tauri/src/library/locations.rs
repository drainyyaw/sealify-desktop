use serde::{Deserialize, Serialize};
use std::{
    fs,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::null,
};
use tauri::{Manager, WebviewWindow, webview::PlatformWebview};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_13;
use windows_core::{Interface, PWSTR};
use windows_sys::{
    Win32::{
        Foundation::LocalFree,
        Security::{
            Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SECURITY_ATTRIBUTES,
        },
        Storage::FileSystem::CreateDirectoryW,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::w,
};

const READ_ERROR: &str = "Не удалось определить пути к папкам.";
const OPEN_ERROR: &str = "Не удалось открыть папку в Проводнике.";
const CACHE: &str = r"EBWebView\Default\Cache";

fn create_private_data(path: &Path) -> bool {
    let mut descriptor = std::ptr::null_mut();
    let directory: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: both input strings are terminated. The descriptor belongs to
    // this call, remains valid through CreateDirectoryW and is freed once.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"),
            1,
            &mut descriptor,
            std::ptr::null_mut(),
        ) == 0
        {
            return false;
        }
        let security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let created = CreateDirectoryW(directory.as_ptr(), &security) != 0;
        LocalFree(descriptor);
        created
    }
}

fn missing(path: &Path) -> bool {
    path.symlink_metadata()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

pub fn prepare(profile: &Path, directory: &Path) {
    let folders = [("Offline", "Offline"), (CACHE, "WebCache")];
    if !folders.iter().any(|(name, _)| missing(&profile.join(name))) {
        return;
    }
    let data = directory.join("SealifyData");
    let marker = data.join(".sealify-v1");
    if create_private_data(&data) {
        if fs::File::create_new(&marker).is_err() {
            return;
        }
    } else if !ordinary_dir(&data)
        || !marker
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == 0)
    {
        return;
    }
    for (name, subdir) in folders {
        let link = profile.join(name);
        let target = data.join(subdir);
        if !missing(&link) || (fs::create_dir(&target).is_err() && !ordinary_dir(&target)) {
            continue;
        }
        if fs::create_dir_all(link.parent().unwrap()).is_ok() {
            let _ = junction::create(target, link);
        }
    }
}

fn ordinary_dir(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    path.symlink_metadata()
        .is_ok_and(|m| m.is_dir() && m.file_attributes() & 0x400 == 0)
}

#[derive(Serialize)]
pub struct StoragePaths {
    downloads: PathBuf,
    cache: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Folder {
    Downloads,
    Cache,
}

fn webview_cache(view: PlatformWebview) -> Option<PathBuf> {
    let mut path = PWSTR::null();
    // SAFETY: called on the owning WebView2 thread. ProfilePath allocates the
    // returned string with CoTaskMemAlloc; take_pwstr copies and frees it.
    unsafe {
        let core = view.controller().CoreWebView2().ok()?;
        let profile = core.cast::<ICoreWebView2_13>().ok()?.Profile().ok()?;
        profile.ProfilePath(&mut path).ok()?;
    }
    let cache = PathBuf::from(webview2_com::take_pwstr(path)).join("Cache");
    if !cache.is_absolute() || !cache.is_dir() {
        return None;
    }
    dunce::canonicalize(cache).ok()
}

fn open_folder(window: &WebviewWindow, path: &Path) -> Result<(), &'static str> {
    if !path.is_absolute() || !path.is_dir() {
        return Err(OPEN_ERROR);
    }
    let owner = window.hwnd().map_err(|_| OPEN_ERROR)?;
    let directory: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the directory is resolved natively and NUL-terminated. The
    // renderer can only select a Folder variant, never supply a shell target.
    let result = unsafe {
        ShellExecuteW(
            owner.0,
            w!("explore"),
            directory.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(OPEN_ERROR)
    }
}

#[tauri::command]
pub async fn storage_paths(
    window: WebviewWindow,
    open: Option<Folder>,
) -> Result<StoragePaths, &'static str> {
    if window.label() != "main" {
        return Err(READ_ERROR);
    }
    let downloads = super::root(window.app_handle()).map_err(|_| READ_ERROR)?;
    if matches!(open, Some(Folder::Downloads)) {
        fs::create_dir_all(&downloads).map_err(|_| OPEN_ERROR)?;
    }
    let downloads = dunce::canonicalize(&downloads).unwrap_or(downloads);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let owner = window.clone();
    window
        .with_webview(move |view| {
            let cache = webview_cache(view);
            let result = match open {
                None => Ok(()),
                Some(Folder::Downloads) => open_folder(&owner, &downloads),
                Some(Folder::Cache) => cache
                    .as_deref()
                    .ok_or(OPEN_ERROR)
                    .and_then(|dir| open_folder(&owner, dir)),
            };
            let _ = tx.send(result.map(|()| StoragePaths { downloads, cache }));
        })
        .map_err(|_| READ_ERROR)?;
    rx.await.map_err(|_| READ_ERROR)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_library_and_custom_cache_survive_another_install() {
        let sandbox = crate::imports::tests::samples();
        let profile = sandbox.0.join("profile");
        let offline = profile.join("Offline");
        fs::create_dir_all(&offline).unwrap();
        fs::write(offline.join("track"), b"saved").unwrap();
        let custom = sandbox.0.join("custom");
        fs::create_dir(&custom).unwrap();
        let cache = profile.join(CACHE);
        fs::create_dir_all(cache.parent().unwrap()).unwrap();
        junction::create(&custom, &cache).unwrap();
        prepare(&profile, &sandbox.0);
        assert_eq!(fs::read(offline.join("track")).unwrap(), b"saved");
        assert_eq!(
            dunce::canonicalize(cache).unwrap(),
            dunce::canonicalize(custom).unwrap()
        );
        assert!(!sandbox.0.join("SealifyData").exists());
    }

    #[test]
    fn unmarked_folder_is_left_alone_and_new_library_uses_its_original_location() {
        let sandbox = crate::imports::tests::samples();
        let profile = sandbox.0.join("profile");
        let data = sandbox.0.join("SealifyData");
        fs::create_dir(&data).unwrap();
        prepare(&profile, &sandbox.0);
        assert!(!profile.join("Offline").exists());
        assert!(data.read_dir().unwrap().next().is_none());
        fs::remove_dir(&data).unwrap();
        prepare(&profile, &sandbox.0);
        let track = profile.join(r"Offline\test\audio.mp3");
        crate::storage::write(&track, b"music").unwrap();
        assert_eq!(
            fs::read(data.join(r"Offline\test\audio.mp3")).unwrap(),
            b"music"
        );
        let other = sandbox.0.join("other");
        fs::create_dir(&other).unwrap();
        prepare(&profile, &other);
        assert!(!other.join("SealifyData").exists());
        assert_eq!(fs::read(track).unwrap(), b"music");
    }
}
