use std::path::PathBuf;

fn main() {
    let vendor = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../pocketpy/vendor");
    let source = vendor.join("pocketpy.c");
    let header = vendor.join("pocketpy.h");

    println!("cargo:rerun-if-changed={}", source.display());
    println!("cargo:rerun-if-changed={}", header.display());
    println!("cargo:rerun-if-env-changed=CFLAGS");
    println!("cargo:rerun-if-env-changed=RUSTFLAGS");
    println!("cargo:rerun-if-env-changed=CARGO_ENCODED_RUSTFLAGS");
    // pocketpy.c includes Kipferl's own compiler from this directory.
    println!(
        "cargo:rerun-if-changed={}",
        vendor.join("../kipferl").display()
    );

    let mut build = cc::Build::new();
    build
        .file(source)
        .include(vendor)
        .define("NDEBUG", None)
        // Local variables per function; generated code and large modules pass 256.
        .define("PK_MAX_CO_VARNAMES", "4096")
        .flag_if_supported("-std=c11")
        .flag_if_supported("-fno-strict-aliasing")
        // Python ints are 64-bit in PocketPy; hashing and slicing rely on
        // two's-complement wrapping, which C leaves undefined. Arithmetic that
        // overflows raises OverflowError (patch 0019) instead.
        .flag_if_supported("-fwrapv")
        .warnings(false);

    let sanitizer_enabled = std::env::var("CFLAGS").is_ok_and(|value| value.contains("-fsanitize"))
        || std::env::var("RUSTFLAGS").is_ok_and(|value| value.contains("sanitize"))
        || std::env::var("CARGO_ENCODED_RUSTFLAGS").is_ok_and(|value| value.contains("sanitize"));
    if std::env::var("PROFILE").as_deref() == Ok("release") && !sanitizer_enabled {
        // Release binaries use panic = "abort" and PocketPy tracks Python
        // frames itself, so C unwind tables only bloat `.eh_frame`.
        build
            .flag_if_supported("-fno-unwind-tables")
            .flag_if_supported("-fno-asynchronous-unwind-tables");
    }

    if std::env::var("PROFILE").as_deref() != Ok("release") {
        // A C function that reads more arguments than it got ends the process.
        build.define("K_CHECK_ARGUMENTS", None);
    }

    build.compile("pocketpy");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo:rustc-link-lib=dl");
        println!("cargo:rustc-link-lib=m");
        println!("cargo:rustc-link-lib=pthread");
    }
}
