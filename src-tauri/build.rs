fn main() {
    // Re-run when the manifest changes so Windows embeds the requested execution level.
    println!("cargo:rerun-if-changed=windows-app-manifest.xml");
    // sing-box creates the Wintun adapter for TUN mode, which requires an elevated token.
    let windows = tauri_build::WindowsAttributes::new()
        .app_manifest(include_str!("windows-app-manifest.xml"));
    let attrs = tauri_build::Attributes::new().windows_attributes(windows);
    tauri_build::try_build(attrs).expect("failed to run tauri build script");
}
