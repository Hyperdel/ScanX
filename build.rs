//! Build script: embeds the ScanX icon and version information into the
//! Windows executable, so `ScanX.exe` shows the right icon in Explorer, in
//! shortcuts and in the taskbar, and a proper "Details" tab in file
//! properties.
//!
//! Only runs for Windows targets. `winresource` needs `rc.exe` (MSVC) or
//! `windres` (GNU toolchain); when neither is available the build still
//! succeeds and only a warning is printed — the window icon is loaded at
//! runtime either way from `assets/brand/scanx-icon.png`.

use std::env;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/brand/scanx.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/brand/scanx.ico");
    resource.set("ProductName", "ScanX");
    resource.set("ProductVersion", &version);
    resource.set(
        "FileDescription",
        "ScanX — universal comic, manga and webtoon downloader & reader",
    );
    resource.set("FileVersion", &version);
    resource.set("InternalName", "ScanX");
    resource.set("OriginalFilename", "ScanX.exe");
    resource.set("CompanyName", "hyperdel");
    resource.set("LegalCopyright", "Copyright (c) hyperdel — MIT License");
    resource.set("Comments", "https://github.com/hyperdel/ScanX");

    if let Err(error) = resource.compile() {
        println!("cargo:warning=could not embed the Windows icon/version resource ({error}); ScanX.exe keeps its default file icon");
    }
}
