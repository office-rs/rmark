//! Embed the Windows application manifest into the xilem host executable.
//!
//! The manifest declares the `Microsoft.Windows.Common-Controls` v6
//! side-by-side dependency: rfd's `common-controls-v6` feature (the
//! three-custom-label TaskDialog, Plan F task 8) statically imports
//! `TaskDialogIndirect`, which exists only in comctl32 v6. Windows picks
//! v6 only for executables carrying this manifest — without it the loader
//! binds comctl32 5.82 and the process exits at load with
//! STATUS_ENTRYPOINT_NOT_FOUND (0xC0000139), before `main` runs. It also
//! carries the supportedOS GUIDs and per-monitor DPI awareness (same
//! precedent as the gpui host's embedded manifest).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = tauri_winres::WindowsResource::new();
        res.set_manifest_file("assets/app.manifest");
        res.compile()
            .expect("failed to embed the Windows application manifest");
    }
}
