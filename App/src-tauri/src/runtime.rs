use std::path::PathBuf;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, SHGetKnownFolderPath,
};

fn version(name: &str) -> Option<[u32; 4]> {
    let mut parts = name.split('.');
    let mut numbers = [0; 4];
    for n in &mut numbers {
        let text = parts.next()?;
        if !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *n = text.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

fn installed() -> Option<PathBuf> {
    let mut choices = Vec::new();
    for folder in [FOLDERID_ProgramFilesX86, FOLDERID_ProgramFiles] {
        let mut path = std::ptr::null_mut();
        // SAFETY: the output is a CoTaskMem-allocated, nul-terminated string
        // on success. take_pwstr copies it and releases that allocation once.
        if unsafe { SHGetKnownFolderPath(&folder, 0, std::ptr::null_mut(), &mut path) } != 0 {
            continue;
        }
        let root = PathBuf::from(webview2_com::take_pwstr(windows_core::PWSTR(path)))
            .join(r"Microsoft\EdgeWebView\Application");
        let Ok(dirs) = root.read_dir() else { continue };
        for dir in dirs.flatten() {
            let Some(number) = dir.file_name().to_str().and_then(version) else {
                continue;
            };
            let path = dir.path();
            if dir.file_type().is_ok_and(|t| t.is_dir())
                && path.join("msedgewebview2.exe").is_file()
                && path
                    .join("EBWebView/x64/EmbeddedBrowserWebView.dll")
                    .is_file()
            {
                choices.push((number, path));
            }
        }
    }
    choices
        .into_iter()
        .max_by_key(|(number, _)| *number)
        .map(|(_, path)| path)
}

pub fn locate() {
    const ARGS: &str = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";
    if std::env::var_os(ARGS).is_none() {
        // SAFETY: Windows only, before creating the app or its WebView2 environment.
        unsafe { std::env::set_var(ARGS, "--disable-gpu-rasterization") };
    }
    const FOLDER: &str = "WEBVIEW2_BROWSER_EXECUTABLE_FOLDER";
    if std::env::var_os(FOLDER).is_none()
        && tauri::webview_version().is_err()
        && let Some(path) = installed()
    {
        // SAFETY: called only on Windows, at process startup before Tauri.
        unsafe { std::env::set_var(FOLDER, path) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numeric_runtime_folders_only() {
        assert!(version("159.0.1.10") > version("159.0.1.9"));
        for name in ["123", "SetupMetrics", "123.4.5.6.bak", "1.2.3.+4", "1.2..3"] {
            assert!(version(name).is_none());
        }
    }
}
