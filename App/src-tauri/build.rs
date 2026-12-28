fn main() {
    let logos: serde_json::Value = serde_json::from_str(include_str!("../src/Logos.json")).unwrap();
    let mut windows = tauri_build::WindowsAttributes::new();
    for (name, logo) in logos.as_object().unwrap() {
        let file = std::env::current_dir()
            .unwrap()
            .join(format!("icons/variants/{name}.ico"));
        println!("cargo:rerun-if-changed={}", file.display());
        windows = windows.append_rc_content(format!(
            "{} ICON \"{}\"",
            logo["resource"],
            file.display().to_string().replace('\\', "/")
        ));
    }
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).unwrap();
}
