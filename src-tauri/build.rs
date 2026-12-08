fn main() {
    tauri_build::build();

    // The lib unit-test harness does not receive tauri-build's application
    // manifest. Without Common-Controls v6, comctl32!TaskDialogIndirect
    // (imported by Tauri) fails at load with STATUS_ENTRYPOINT_NOT_FOUND.
    //
    // Only opt in for `cargo test --lib`: the bin test already gets a manifest
    // from tauri-build, and adding a second one causes CVT1100 (duplicate
    // MANIFEST resource). `cargo:rustc-link-arg` is scoped to this package,
    // unlike RUSTFLAGS which would also hit dependencies and build scripts.
    if std::env::var_os("LUNARDESK_TEST_MANIFEST").is_some() {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("app.manifest");
        println!("cargo:rerun-if-changed=app.manifest");
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    }
}
