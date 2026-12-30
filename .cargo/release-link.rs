/// Configure release-only binary linking shared by `kipferl-runtime`,
/// `kipferl-loader`, and `kipferl-cli`.
///
/// Release binaries use `panic = "abort"` and `PocketPy` tracks Python tracebacks
/// itself, so Linux release binaries omit DWARF unwind sections via
/// `.cargo/no-eh-frame.ld`. Debug, test, and sanitizer builds keep full unwind
/// tables.
pub fn configure_release_binary_linking() {
    println!("cargo:rerun-if-env-changed=PROFILE");
    println!("cargo:rerun-if-env-changed=CFLAGS");
    println!("cargo:rerun-if-env-changed=RUSTFLAGS");
    println!("cargo:rerun-if-env-changed=CARGO_ENCODED_RUSTFLAGS");

    if std::env::var("PROFILE").as_deref() != Ok("release") {
        return;
    }
    let sanitizer = ["CFLAGS", "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .any(|value| value.contains("sanitize"));
    if sanitizer {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }
    let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") else {
        return;
    };
    let script = std::path::Path::new(&manifest_dir).join("../../.cargo/no-eh-frame.ld");
    let resolved = script.canonicalize().unwrap_or(script);
    println!("cargo:rerun-if-changed={}", resolved.display());
    println!("cargo:rustc-link-arg-bins=-Wl,--no-eh-frame-hdr");
    println!("cargo:rustc-link-arg-bins=-Wl,-T,{}", resolved.display());
}
