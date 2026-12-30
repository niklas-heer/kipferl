//! Build-time precompiler for `PocketPy` embedded Python modules.
//!
//! Computes a 32-byte SHA-256 fingerprint of the exact vendored `PocketPy`
//! sources (including `pocketpy/kipferl/*.c`) plus target ABI, compiles a
//! cached host `PocketPy` precompiler binary, compiles embedded stdlib modules
//! into serialized `CodeObject` bytecode, and emits a zero-copy lookup table
//! into `$OUT_DIR/precompiled_bytecode.rs`.

use std::collections::BTreeMap;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PK_PRECOMPILE_C: &str = r#"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "pocketpy.h"

extern const char* load_kPythonLib(const char* name);

static int write_all(const char* path, const void* data, size_t size) {
    FILE* fp = fopen(path, "wb");
    if(!fp) return 0;
    size_t written = size > 0 ? fwrite(data, 1, size, fp) : 0;
    fclose(fp);
    return written == size;
}

static char* read_all_nul(const char* path, size_t* out_size) {
    FILE* fp = fopen(path, "rb");
    if(!fp) return NULL;
    if(fseek(fp, 0, SEEK_END) != 0) { fclose(fp); return NULL; }
    long len = ftell(fp);
    if(len < 0) { fclose(fp); return NULL; }
    if(fseek(fp, 0, SEEK_SET) != 0) { fclose(fp); return NULL; }
    char* buf = (char*)malloc((size_t)len + 1);
    if(!buf) { fclose(fp); return NULL; }
    size_t nread = len > 0 ? fread(buf, 1, (size_t)len, fp) : 0;
    fclose(fp);
    if(nread != (size_t)len) { free(buf); return NULL; }
    buf[len] = '\0';
    *out_size = (size_t)len;
    return buf;
}

static int compile_and_write(const char* source, const char* filename, const char* out_bc) {
    void* data = NULL;
    int size = 0;
    if(!py_compile_to_bytecode(source, filename, EXEC_MODE, &data, &size)) {
        char* msg = py_formatexc();
        fprintf(stderr, "pk_precompile: failed to compile %s: %s\n", filename, msg ? msg : "unknown");
        if(msg) free(msg);
        py_clearexc(NULL);
        return 0;
    }
    int ok = write_all(out_bc, data, (size_t)size);
    py_free_bytecode(data);
    return ok;
}

int main(int argc, char** argv) {
    if(argc != 2) {
        fprintf(stderr, "usage: pk_precompile <manifest>\n");
        return 2;
    }
    FILE* mf = fopen(argv[1], "r");
    if(!mf) {
        perror("fopen manifest");
        return 2;
    }
    py_initialize();

    char line[4096];
    while(fgets(line, sizeof(line), mf) != NULL) {
        size_t len = strlen(line);
        while(len > 0 && (line[len - 1] == '\n' || line[len - 1] == '\r')) {
            line[--len] = '\0';
        }
        if(len == 0) continue;

        char* kind = line;
        char* tab1 = strchr(kind, '\t');
        if(!tab1) continue;
        *tab1 = '\0';
        char* name = tab1 + 1;
        char* tab2 = strchr(name, '\t');
        if(!tab2) continue;
        *tab2 = '\0';
        char* arg2 = tab2 + 1;
        char* tab3 = strchr(arg2, '\t');
        if(!tab3) continue;
        *tab3 = '\0';
        char* arg3 = tab3 + 1;

        if(strcmp(kind, "K") == 0) {
            const char* src = load_kPythonLib(name);
            if(!src) continue;
            if(!write_all(arg2, src, strlen(src))) continue;
            char fname[128];
            if(strcmp(name, "builtins") == 0) {
                snprintf(fname, sizeof(fname), "<builtins>");
            } else {
                snprintf(fname, sizeof(fname), "%s", name);
            }
            compile_and_write(src, fname, arg3);
        } else if(strcmp(kind, "F") == 0) {
            size_t src_len = 0;
            char* src = read_all_nul(arg2, &src_len);
            if(!src) continue;
            compile_and_write(src, name, arg3);
            free(src);
        }
    }

    fclose(mf);
    return 0;
}
"#;

const KPYTHON_LIBS: &[&str] = &[
    "builtins",
    "bisect",
    "cmath",
    "collections",
    "colorsys",
    "copy",
    "csv",
    "dataclasses",
    "datetime",
    "functools",
    "heapq",
    "inspect",
    "itertools",
    "linecache",
    "long_v1",
    "ntpath",
    "operator",
    "pickle",
    "posixpath",
    "pprint",
    "queue",
    "shutil",
    "string",
    "textwrap",
    "traceback",
    "typing",
    "warnings",
];

fn main() -> Result<(), String> {
    run()
}

fn run() -> Result<(), String> {
    let manifest_dir = PathBuf::from(
        env::var("CARGO_MANIFEST_DIR").map_err(|_| "CARGO_MANIFEST_DIR is not set".to_owned())?,
    );
    let out_dir = PathBuf::from(env::var("OUT_DIR").map_err(|_| "OUT_DIR is not set".to_owned())?);
    let pocketpy_dir = manifest_dir.join("../../pocketpy");
    let vendor_dir = pocketpy_dir.join("vendor");
    let kipferl_c_dir = pocketpy_dir.join("kipferl");
    let pocketpy_h = vendor_dir.join("pocketpy.h");
    let pocketpy_c = vendor_dir.join("pocketpy.c");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", pocketpy_h.display());
    println!("cargo:rerun-if-changed={}", pocketpy_c.display());

    // Reserve >= 256 bytes of Mach-O header padding on macOS in addition to the
    // `__KIPFERL,__payload` placeholder section so `kipferl build` always has
    // safe load-command headroom when rewriting and signing macOS binaries.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-headerpad,0x100");
    }

    let mut extra_sources = Vec::new();
    if kipferl_c_dir.is_dir() {
        println!("cargo:rerun-if-changed={}", kipferl_c_dir.display());
        for entry in fs::read_dir(&kipferl_c_dir)
            .map_err(|error| format!("failed to read {}: {error}", kipferl_c_dir.display()))?
        {
            let entry = entry.map_err(|error| format!("read_dir entry error: {error}"))?;
            let path = entry.path();
            if path.is_file() {
                println!("cargo:rerun-if-changed={}", path.display());
                extra_sources.push(path);
            }
        }
        extra_sources.sort();
    }

    let target_endian = env::var("CARGO_CFG_TARGET_ENDIAN").unwrap_or_else(|_| "little".to_owned());
    let target_width =
        env::var("CARGO_CFG_TARGET_POINTER_WIDTH").unwrap_or_else(|_| "64".to_owned());

    let header_bytes = fs::read(&pocketpy_h)
        .map_err(|error| format!("failed to read {}: {error}", pocketpy_h.display()))?;
    let source_bytes = fs::read(&pocketpy_c)
        .map_err(|error| format!("failed to read {}: {error}", pocketpy_c.display()))?;

    let fingerprint = compute_runtime_fingerprint(
        &header_bytes,
        &source_bytes,
        &extra_sources,
        &target_endian,
        &target_width,
    )?;

    let can_precompile =
        target_endian == "little" && target_width == "64" && cfg!(target_endian = "little");

    let entries = if can_precompile {
        precompile_all(&manifest_dir, &vendor_dir, &out_dir, &fingerprint)?
    } else {
        Vec::new()
    };

    emit_generated_files(&out_dir, &fingerprint, &entries)
}

struct GeneratedEntry {
    source_len: usize,
    hash_lo: u64,
    hash_hi: u64,
    bytecode: Vec<u8>,
}

fn feature_enabled_for_module(stem: &str) -> bool {
    let required = match stem {
        "gzip" | "tarfile" | "zipfile" => Some("CARGO_FEATURE_ARCHIVES"),
        "hashlib" | "hmac" => Some("CARGO_FEATURE_CRYPTO"),
        "kdl" | "toml" | "tomllib" | "yaml" => Some("CARGO_FEATURE_FORMATS"),
        "http_client" => Some("CARGO_FEATURE_HTTP"),
        "input" => Some("CARGO_FEATURE_INTERACTIVE"),
        "sqlite3" => Some("CARGO_FEATURE_SQLITE"),
        "time" => Some("CARGO_FEATURE_TIMEZONE"),
        _ => None,
    };
    required.is_none_or(|var| env::var_os(var).is_some())
}

fn precompile_all(
    manifest_dir: &Path,
    vendor_dir: &Path,
    out_dir: &Path,
    fingerprint: &[u8; 32],
) -> Result<Vec<GeneratedEntry>, String> {
    let tool = ensure_host_precompiler(vendor_dir, out_dir, fingerprint)?;
    let work_dir = out_dir.join("precompile_work");
    fs::create_dir_all(&work_dir)
        .map_err(|error| format!("failed to create {}: {error}", work_dir.display()))?;

    let mut manifest = String::new();
    let mut klib_jobs: Vec<(String, PathBuf, PathBuf)> = Vec::new();
    let mut file_jobs: Vec<(String, Vec<u8>, PathBuf)> = Vec::new();
    let mut next_id = 0_usize;

    for &lib_name in KPYTHON_LIBS {
        let src_out = work_dir.join(format!("klib_{next_id}.src"));
        let bc_out = work_dir.join(format!("klib_{next_id}.bc"));
        let _ = fs::remove_file(&src_out);
        let _ = fs::remove_file(&bc_out);
        let _ = writeln!(
            manifest,
            "K\t{lib_name}\t{}\t{}",
            src_out.display(),
            bc_out.display()
        );
        klib_jobs.push((lib_name.to_owned(), src_out, bc_out));
        next_id = next_id.saturating_add(1);
    }

    collect_python_dir_jobs(
        &manifest_dir.join("src/modules/python"),
        &work_dir,
        &mut manifest,
        &mut file_jobs,
        &mut next_id,
    )?;

    collect_inline_rust_jobs(
        &manifest_dir.join("src/modules"),
        &work_dir,
        &mut manifest,
        &mut file_jobs,
        &mut next_id,
    )?;

    let manifest_path = work_dir.join("manifest.tsv");
    fs::write(&manifest_path, manifest.as_bytes())
        .map_err(|error| format!("failed to write {}: {error}", manifest_path.display()))?;

    let output = Command::new(&tool)
        .arg(&manifest_path)
        .output()
        .map_err(|error| format!("failed to execute {}: {error}", tool.display()))?;
    if !output.status.success() {
        return Err(format!(
            "pk_precompile exited with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let stderr_text = String::from_utf8_lossy(&output.stderr);
    for line in stderr_text.lines() {
        if !line.trim().is_empty() {
            println!("cargo:warning={line}");
        }
    }

    let mut by_key: BTreeMap<(usize, u64, u64), GeneratedEntry> = BTreeMap::new();
    for (_name, src_path, bc_path) in klib_jobs {
        let (Ok(src), Ok(bc)) = (fs::read(&src_path), fs::read(&bc_path)) else {
            continue;
        };
        insert_entry(&mut by_key, &src, bc);
    }
    for (label, src, bc_path) in file_jobs {
        let Ok(bc) = fs::read(&bc_path) else {
            println!("cargo:warning=skipping precompiled bytecode for {label}");
            continue;
        };
        insert_entry(&mut by_key, &src, bc);
    }

    Ok(by_key.into_values().collect())
}

fn collect_python_dir_jobs(
    python_dir: &Path,
    work_dir: &Path,
    manifest: &mut String,
    file_jobs: &mut Vec<(String, Vec<u8>, PathBuf)>,
    next_id: &mut usize,
) -> Result<(), String> {
    println!("cargo:rerun-if-changed={}", python_dir.display());
    if !python_dir.is_dir() {
        return Ok(());
    }
    let mut py_files = Vec::new();
    for entry in fs::read_dir(python_dir)
        .map_err(|error| format!("failed to read {}: {error}", python_dir.display()))?
    {
        let entry = entry.map_err(|error| format!("read_dir entry error: {error}"))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("py") {
            py_files.push(path);
        }
    }
    py_files.sort();
    for path in py_files {
        println!("cargo:rerun-if-changed={}", path.display());
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if !feature_enabled_for_module(stem) {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("<module>")
            .to_owned();
        let bc_out = work_dir.join(format!("py_{}.bc", *next_id));
        let _ = fs::remove_file(&bc_out);
        let _ = writeln!(
            manifest,
            "F\t{filename}\t{}\t{}",
            path.display(),
            bc_out.display()
        );
        file_jobs.push((filename, bytes, bc_out));
        *next_id = next_id.saturating_add(1);
    }
    Ok(())
}

fn collect_inline_rust_jobs(
    modules_dir: &Path,
    work_dir: &Path,
    manifest: &mut String,
    file_jobs: &mut Vec<(String, Vec<u8>, PathBuf)>,
    next_id: &mut usize,
) -> Result<(), String> {
    if !modules_dir.is_dir() {
        return Ok(());
    }
    let mut rs_files = Vec::new();
    for entry in fs::read_dir(modules_dir)
        .map_err(|error| format!("failed to read {}: {error}", modules_dir.display()))?
    {
        let entry = entry.map_err(|error| format!("read_dir entry error: {error}"))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            rs_files.push(path);
        }
    }
    rs_files.sort();
    for path in rs_files {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if !feature_enabled_for_module(stem) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let extracted = extract_inline_python_consts(&text);
        if extracted.is_empty() {
            continue;
        }
        println!("cargo:rerun-if-changed={}", path.display());
        let label = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("module")
            .to_owned();
        for source in extracted {
            if source.as_bytes().contains(&0) {
                continue;
            }
            let src_path = work_dir.join(format!("inline_{}.py", *next_id));
            let bc_out = work_dir.join(format!("inline_{}.bc", *next_id));
            let _ = fs::remove_file(&bc_out);
            fs::write(&src_path, source.as_bytes())
                .map_err(|error| format!("failed to write {}: {error}", src_path.display()))?;
            let _ = writeln!(
                manifest,
                "F\t<rust-module>\t{}\t{}",
                src_path.display(),
                bc_out.display()
            );
            file_jobs.push((label.clone(), source.into_bytes(), bc_out));
            *next_id = next_id.saturating_add(1);
        }
    }
    Ok(())
}

fn insert_entry(
    by_key: &mut BTreeMap<(usize, u64, u64), GeneratedEntry>,
    src: &[u8],
    bytecode: Vec<u8>,
) {
    if bytecode.is_empty() {
        return;
    }
    let (hash_lo, hash_hi) = hash_source_128(src);
    let key = (src.len(), hash_lo, hash_hi);
    by_key.entry(key).or_insert(GeneratedEntry {
        source_len: src.len(),
        hash_lo,
        hash_hi,
        bytecode,
    });
}

fn ensure_host_precompiler(
    vendor_dir: &Path,
    out_dir: &Path,
    fingerprint: &[u8; 32],
) -> Result<PathBuf, String> {
    let mut tag = String::with_capacity(16);
    for &byte in fingerprint.get(..8).unwrap_or(&[]) {
        let _ = write!(tag, "{byte:02x}");
    }
    let tool_path = out_dir.join(format!("pk_precompile_{tag}"));
    if tool_path.is_file() {
        return Ok(tool_path);
    }

    let driver_path = out_dir.join("pk_precompile_driver.c");
    fs::write(&driver_path, PK_PRECOMPILE_C.as_bytes())
        .map_err(|error| format!("failed to write {}: {error}", driver_path.display()))?;

    let cc = find_host_cc()?;
    let tmp_path = out_dir.join(format!("pk_precompile_{tag}.tmp"));
    let mut cmd = Command::new(&cc);
    cmd.arg("-std=c11")
        .arg("-DNDEBUG")
        .arg("-fno-strict-aliasing")
        .arg("-fwrapv")
        .arg("-O2")
        .arg("-w")
        .arg(format!("-I{}", vendor_dir.display()))
        .arg(&driver_path)
        .arg(vendor_dir.join("pocketpy.c"))
        .arg("-o")
        .arg(&tmp_path)
        .arg("-lm");
    if cfg!(target_os = "linux") {
        cmd.arg("-ldl").arg("-lpthread");
    }

    let output = cmd
        .output()
        .map_err(|error| format!("failed to invoke host C compiler {cc}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "host C compiler {cc} failed compiling pk_precompile:\n{}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    fs::rename(&tmp_path, &tool_path).map_err(|error| {
        format!(
            "failed to move {} to {}: {error}",
            tmp_path.display(),
            tool_path.display()
        )
    })?;
    Ok(tool_path)
}

fn find_host_cc() -> Result<String, String> {
    let candidates = [
        env::var("HOST_CC").ok(),
        Some("cc".to_owned()),
        Some("clang".to_owned()),
        Some("gcc".to_owned()),
    ];
    for candidate in candidates.into_iter().flatten() {
        if Command::new(&candidate)
            .arg("--version")
            .output()
            .is_ok_and(|out| out.status.success())
        {
            return Ok(candidate);
        }
    }
    Err("no working host C compiler found (tried HOST_CC, cc, clang, gcc)".to_owned())
}

fn extract_inline_python_consts(rust_source: &str) -> Vec<String> {
    let mut results = Vec::new();
    for needle in ["const SOURCE: &str =", "const COMPATIBILITY_SOURCE: &str ="] {
        let mut cursor = 0_usize;
        while let Some(rest) = rust_source.get(cursor..) {
            let Some(found) = rest.find(needle) else {
                break;
            };
            let after_eq = cursor.saturating_add(found).saturating_add(needle.len());
            let Some(tail) = rust_source.get(after_eq..) else {
                break;
            };
            let trimmed = tail.trim_start();
            if let Some(after_r) = trimmed.strip_prefix('r') {
                let hashes = after_r.bytes().take_while(|&b| b == b'#').count();
                if let Some(after_open) = after_r.get(hashes..).and_then(|s| s.strip_prefix('"')) {
                    let mut closing = String::with_capacity(hashes.saturating_add(1));
                    closing.push('"');
                    for _ in 0..hashes {
                        closing.push('#');
                    }
                    if let Some(end_idx) = after_open.find(&closing)
                        && let Some(content) = after_open.get(..end_idx)
                    {
                        results.push(content.to_owned());
                    }
                }
            }
            cursor = after_eq;
        }
    }
    results
}

fn emit_generated_files(
    out_dir: &Path,
    fingerprint: &[u8; 32],
    entries: &[GeneratedEntry],
) -> Result<(), String> {
    let mut blob = Vec::new();
    let mut code = String::new();

    code.push_str("// @generated by crates/kipferl-runtime/build.rs\n\n");
    let _ = writeln!(
        code,
        "pub const RUNTIME_BYTECODE_FINGERPRINT: [u8; 32] = {fingerprint:?};"
    );

    let mut record = [0_u8; 44];
    if let Some(head) = record.get_mut(..8) {
        head.copy_from_slice(b"KPFRLBC1");
    }
    if let Some(mid) = record.get_mut(8..40) {
        mid.copy_from_slice(fingerprint);
    }
    let crc = crc32_ieee(record.get(..40).unwrap_or(&[]));
    if let Some(tail) = record.get_mut(40..44) {
        tail.copy_from_slice(&crc.to_le_bytes());
    }
    let _ = writeln!(
        code,
        "#[used]\npub static BYTECODE_FINGERPRINT_RECORD: [u8; 44] = {record:?};\n"
    );
    code.push_str(
        "pub struct PrecompiledEntry {\n\
         \x20   pub source_len: usize,\n\
         \x20   pub hash_lo: u64,\n\
         \x20   pub hash_hi: u64,\n\
         \x20   pub blob_offset: usize,\n\
         \x20   pub blob_len: usize,\n\
         }\n\n",
    );
    code.push_str(
        "pub static PRECOMPILED_BLOB: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/precompiled_bytecode.bin\"));\n\n",
    );
    code.push_str("pub const PRECOMPILED_ENTRIES: &[PrecompiledEntry] = &[\n");
    for entry in entries {
        let offset = blob.len();
        blob.extend_from_slice(&entry.bytecode);
        let _ = writeln!(
            code,
            "    PrecompiledEntry {{ source_len: {}, hash_lo: {:#018x}_u64, hash_hi: {:#018x}_u64, blob_offset: {}, blob_len: {} }},",
            entry.source_len,
            entry.hash_lo,
            entry.hash_hi,
            offset,
            entry.bytecode.len(),
        );
    }
    code.push_str("];\n");

    let blob_path = out_dir.join("precompiled_bytecode.bin");
    fs::write(&blob_path, &blob)
        .map_err(|error| format!("failed to write {}: {error}", blob_path.display()))?;
    let rs_path = out_dir.join("precompiled_bytecode.rs");
    fs::write(&rs_path, code.as_bytes())
        .map_err(|error| format!("failed to write {}: {error}", rs_path.display()))?;
    Ok(())
}

/// Fast 128-bit word-at-a-time source hash for zero-copy static table lookup.
fn hash_source_128(data: &[u8]) -> (u64, u64) {
    let mut h1 = 0xcbf2_9ce4_8422_2325_u64 ^ u64::try_from(data.len()).unwrap_or(0);
    let mut h2 = 0x9e37_79b9_7f4a_7c15_u64 ^ u64::try_from(data.len()).unwrap_or(0);
    let mut chunks = data.chunks_exact(8);
    for chunk in &mut chunks {
        if let Ok(bytes) = <[u8; 8]>::try_from(chunk) {
            let word = u64::from_le_bytes(bytes);
            h1 = (h1 ^ word).wrapping_mul(0x0000_0100_0000_01b3);
            h2 = h2
                .rotate_left(27)
                .wrapping_add(word)
                .wrapping_mul(0xbf58_476d_1ce4_e5b9);
        }
    }
    let rem = chunks.remainder();
    if !rem.is_empty() {
        let mut tail = [0_u8; 8];
        if let Some(dst) = tail.get_mut(..rem.len()) {
            dst.copy_from_slice(rem);
        }
        let word = u64::from_le_bytes(tail);
        h1 = (h1 ^ word).wrapping_mul(0x0000_0100_0000_01b3);
        h2 = h2
            .rotate_left(27)
            .wrapping_add(word)
            .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    h1 ^= h1 >> 33;
    h2 ^= h2 >> 31;
    (h1, h2)
}

fn compute_runtime_fingerprint(
    header: &[u8],
    source: &[u8],
    extra_sources: &[PathBuf],
    target_endian: &str,
    target_width: &str,
) -> Result<[u8; 32], String> {
    let mut hasher = Sha256::new();
    hasher.update(b"kipferl-bytecode-v2\0");
    hasher.update(target_endian.as_bytes());
    hasher.update(b"-");
    hasher.update(target_width.as_bytes());
    hasher.update(b"\0");
    hasher.update(&u64::try_from(header.len()).unwrap_or(0).to_le_bytes());
    hasher.update(header);
    hasher.update(&u64::try_from(source.len()).unwrap_or(0).to_le_bytes());
    hasher.update(source);
    for path in extra_sources {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let bytes = fs::read(path)
            .map_err(|error| format!("failed to read {}: {error}", path.display()))?;
        hasher.update(name.as_bytes());
        hasher.update(b"\0");
        hasher.update(&u64::try_from(bytes.len()).unwrap_or(0).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(hasher.finalize())
}

// ---------------------------------------------------------------------------
// Compact, zero-dependency FIPS 180-4 SHA-256 and IEEE CRC-32
// ---------------------------------------------------------------------------

struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffer_len: usize,
    total_len: u64,
}

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

impl Sha256 {
    const fn new() -> Self {
        Self {
            state: [
                0x6a09_e667,
                0xbb67_ae85,
                0x3c6e_f372,
                0xa54f_f53a,
                0x510e_527f,
                0x9b05_688c,
                0x1f83_d9ab,
                0x5be0_cd19,
            ],
            buffer: [0; 64],
            buffer_len: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self
            .total_len
            .wrapping_add(u64::try_from(data.len()).unwrap_or(0));
        if self.buffer_len > 0 {
            let need = 64_usize.saturating_sub(self.buffer_len);
            let take = data.len().min(need);
            if let (Some(dst), Some(src)) = (
                self.buffer
                    .get_mut(self.buffer_len..self.buffer_len.saturating_add(take)),
                data.get(..take),
            ) {
                dst.copy_from_slice(src);
            }
            self.buffer_len = self.buffer_len.saturating_add(take);
            data = data.get(take..).unwrap_or(&[]);
            if self.buffer_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffer_len = 0;
            }
        }
        let mut chunks = data.chunks_exact(64);
        for chunk in &mut chunks {
            if let Ok(block) = <[u8; 64]>::try_from(chunk) {
                self.compress(&block);
            }
        }
        let rem = chunks.remainder();
        if !rem.is_empty() {
            if let Some(dst) = self.buffer.get_mut(..rem.len()) {
                dst.copy_from_slice(rem);
            }
            self.buffer_len = rem.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.update(&[0x80]);
        let zeros = [0_u8; 64];
        if self.buffer_len > 56 {
            let pad = 64_usize.saturating_sub(self.buffer_len);
            if let Some(z) = zeros.get(..pad) {
                self.update(z);
            }
        }
        let pad = 56_usize.saturating_sub(self.buffer_len);
        if let Some(z) = zeros.get(..pad) {
            self.update(z);
        }
        self.update(&bit_len.to_be_bytes());
        let mut out = [0_u8; 32];
        for (dst, word) in out.chunks_exact_mut(4).zip(self.state) {
            dst.copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut schedule = [0_u32; 64];
        for (slot, chunk) in schedule.iter_mut().take(16).zip(block.chunks_exact(4)) {
            if let Ok(bytes) = <[u8; 4]>::try_from(chunk) {
                *slot = u32::from_be_bytes(bytes);
            }
        }
        for i in 16_usize..64 {
            let w15 = schedule.get(i.saturating_sub(15)).copied().unwrap_or(0);
            let w2 = schedule.get(i.saturating_sub(2)).copied().unwrap_or(0);
            let w16 = schedule.get(i.saturating_sub(16)).copied().unwrap_or(0);
            let w7 = schedule.get(i.saturating_sub(7)).copied().unwrap_or(0);
            let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
            let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
            if let Some(slot) = schedule.get_mut(i) {
                *slot = w16.wrapping_add(s0).wrapping_add(w7).wrapping_add(s1);
            }
        }
        let [
            mut s0,
            mut s1,
            mut s2,
            mut s3,
            mut s4,
            mut s5,
            mut s6,
            mut s7,
        ] = self.state;
        for (&wi, &ki) in schedule.iter().zip(&SHA256_K) {
            let sigma1 = s4.rotate_right(6) ^ s4.rotate_right(11) ^ s4.rotate_right(25);
            let choose = (s4 & s5) ^ ((!s4) & s6);
            let temp1 = s7
                .wrapping_add(sigma1)
                .wrapping_add(choose)
                .wrapping_add(ki)
                .wrapping_add(wi);
            let sigma0 = s0.rotate_right(2) ^ s0.rotate_right(13) ^ s0.rotate_right(22);
            let majority = (s0 & s1) ^ (s0 & s2) ^ (s1 & s2);
            let temp2 = sigma0.wrapping_add(majority);

            s7 = s6;
            s6 = s5;
            s5 = s4;
            s4 = s3.wrapping_add(temp1);
            s3 = s2;
            s2 = s1;
            s1 = s0;
            s0 = temp1.wrapping_add(temp2);
        }
        let adds = [s0, s1, s2, s3, s4, s5, s6, s7];
        for (dst, add) in self.state.iter_mut().zip(adds) {
            *dst = dst.wrapping_add(add);
        }
    }
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffff_u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xedb8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}
