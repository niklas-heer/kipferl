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

#[path = "../../.cargo/release-link.rs"]
mod release_link;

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
        if(msg) py_free(msg);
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
    println!("cargo::rustc-check-cfg=cfg(kipferl_sanitizer)");
    println!("cargo::rustc-check-cfg=cfg(kipferl_precompiled_stdlib)");
    println!("cargo:rerun-if-env-changed=CFLAGS");
    println!("cargo:rerun-if-env-changed=RUSTFLAGS");
    println!("cargo:rerun-if-env-changed=CARGO_ENCODED_RUSTFLAGS");
    if sanitizer_enabled() {
        println!("cargo::rustc-cfg=kipferl_sanitizer");
    }
    println!("cargo:rerun-if-changed={}", pocketpy_h.display());
    println!("cargo:rerun-if-changed={}", pocketpy_c.display());

    // Reserve >= 256 bytes of Mach-O header padding on macOS in addition to the
    // `__KIPFERL,__payload` placeholder section so `kipferl build` always has
    // safe load-command headroom when rewriting and signing macOS binaries.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-headerpad,0x100");
    }
    release_link::configure_release_binary_linking();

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
    if can_precompile {
        println!("cargo::rustc-cfg=kipferl_precompiled_stdlib");
    }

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
    raw_len: usize,
    bytecode: Vec<u8>,
    asset_keys: Vec<String>,
}

struct FileJob {
    asset_key: String,
    source: Vec<u8>,
    bc_out: PathBuf,
}

fn sanitizer_enabled() -> bool {
    env::var("CFLAGS").is_ok_and(|value| value.contains("-fsanitize"))
        || env::var("RUSTFLAGS").is_ok_and(|value| value.contains("sanitize"))
        || env::var("CARGO_ENCODED_RUSTFLAGS").is_ok_and(|value| value.contains("sanitize"))
}

fn parse_module_feature_gates(mod_rs_text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut gates = BTreeMap::new();
    let mut pending_feature: Option<String> = None;
    for raw_line in mod_rs_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#[cfg(feature = \"") {
            let Some((feature, _)) = rest.split_once("\")]") else {
                return Err(format!(
                    "cannot parse #[cfg(feature = ...)] gate in src/modules/mod.rs: {line}"
                ));
            };
            pending_feature = Some(feature.to_owned());
            continue;
        }
        if let Some(rest) = line.strip_prefix("mod ")
            && let Some(stem) = rest.strip_suffix(';')
        {
            if let Some(feature) = pending_feature.take() {
                gates.insert(stem.trim().to_owned(), feature);
            }
            continue;
        }
        if line.starts_with("const MODULES:") {
            break;
        }
        pending_feature = None;
    }
    Ok(gates)
}

fn feature_env_enabled(feature: &str) -> bool {
    let mut env_name = String::from("CARGO_FEATURE_");
    for ch in feature.chars() {
        if ch == '-' {
            env_name.push('_');
        } else {
            for upper in ch.to_uppercase() {
                env_name.push(upper);
            }
        }
    }
    env::var_os(env_name).is_some()
}

fn stem_enabled(stem: &str, feature_gates: &BTreeMap<String, String>) -> bool {
    feature_gates
        .get(stem)
        .is_none_or(|feature| feature_env_enabled(feature))
}

fn extract_referenced_python_files(rust_source: &str) -> Vec<String> {
    let mut refs = Vec::new();
    let needle = "\"python/";
    let mut cursor = 0_usize;
    while let Some(rest) = rust_source.get(cursor..) {
        let Some(found) = rest.find(needle) else {
            break;
        };
        let name_start = cursor.saturating_add(found).saturating_add(needle.len());
        let Some(tail) = rust_source.get(name_start..) else {
            break;
        };
        if let Some(end) = tail.find('"')
            && let Some(filename) = tail.get(..end)
            && Path::new(filename)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("py"))
        {
            refs.push(filename.to_owned());
        }
        cursor = name_start;
    }
    refs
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

    let mod_rs_path = manifest_dir.join("src/modules/mod.rs");
    println!("cargo:rerun-if-changed={}", mod_rs_path.display());
    let mod_rs_text = fs::read_to_string(&mod_rs_path)
        .map_err(|error| format!("failed to read {}: {error}", mod_rs_path.display()))?;
    let feature_gates = parse_module_feature_gates(&mod_rs_text)?;

    let mut manifest = String::new();
    let mut klib_jobs: Vec<(String, PathBuf, PathBuf)> = Vec::new();
    let mut file_jobs: Vec<FileJob> = Vec::new();
    let mut next_id = 0_usize;

    let python_dir = manifest_dir.join("src/modules/python");
    for &lib_name in KPYTHON_LIBS {
        // Skip dead upstream libs and kPythonLibs shadowed by Kipferl's own
        // `src/modules/python/<name>.py` overrides so we do not ship unused bytecode.
        if matches!(lib_name, "ntpath" | "long_v1")
            || python_dir.join(format!("{lib_name}.py")).is_file()
        {
            continue;
        }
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

    let (enabled_py_refs, disabled_py_refs) = collect_inline_rust_jobs(
        &manifest_dir.join("src/modules"),
        &feature_gates,
        &work_dir,
        &mut manifest,
        &mut file_jobs,
        &mut next_id,
    )?;

    collect_python_dir_jobs(
        &python_dir,
        &feature_gates,
        &enabled_py_refs,
        &disabled_py_refs,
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
        insert_entry(&mut by_key, &src, &bc, None);
    }
    for job in file_jobs {
        let bc = fs::read(&job.bc_out).map_err(|error| {
            format!(
                "precompiler failed to produce bytecode for {}: {error}",
                job.asset_key
            )
        })?;
        if bc.is_empty() {
            return Err(format!(
                "precompiler produced empty bytecode for {}",
                job.asset_key
            ));
        }
        insert_entry(&mut by_key, &job.source, &bc, Some(job.asset_key));
    }

    Ok(by_key.into_values().collect())
}

#[allow(
    clippy::too_many_arguments,
    reason = "Internal build-script job collector passing feature maps and mutable accumulators"
)]
fn collect_python_dir_jobs(
    python_dir: &Path,
    feature_gates: &BTreeMap<String, String>,
    enabled_py_refs: &std::collections::BTreeSet<String>,
    disabled_py_refs: &std::collections::BTreeSet<String>,
    work_dir: &Path,
    manifest: &mut String,
    file_jobs: &mut Vec<FileJob>,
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
        let filename = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("<module>")
            .to_owned();
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let enabled = if enabled_py_refs.contains(&filename) {
            true
        } else if disabled_py_refs.contains(&filename) {
            false
        } else {
            stem_enabled(stem, feature_gates)
        };
        if !enabled {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let bc_out = work_dir.join(format!("py_{}.bc", *next_id));
        let _ = fs::remove_file(&bc_out);
        let _ = writeln!(
            manifest,
            "F\t{filename}\t{}\t{}",
            path.display(),
            bc_out.display()
        );
        file_jobs.push(FileJob {
            asset_key: format!("python/{filename}"),
            source: bytes,
            bc_out,
        });
        *next_id = next_id.saturating_add(1);
    }
    Ok(())
}

fn collect_inline_rust_jobs(
    modules_dir: &Path,
    feature_gates: &BTreeMap<String, String>,
    work_dir: &Path,
    manifest: &mut String,
    file_jobs: &mut Vec<FileJob>,
    next_id: &mut usize,
) -> Result<
    (
        std::collections::BTreeSet<String>,
        std::collections::BTreeSet<String>,
    ),
    String,
> {
    let mut enabled_py_refs = std::collections::BTreeSet::new();
    let mut disabled_py_refs = std::collections::BTreeSet::new();
    if !modules_dir.is_dir() {
        return Ok((enabled_py_refs, disabled_py_refs));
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
        let enabled = stem_enabled(stem, feature_gates);
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let py_refs = extract_referenced_python_files(&text);
        if !py_refs.is_empty() {
            println!("cargo:rerun-if-changed={}", path.display());
            if enabled {
                enabled_py_refs.extend(py_refs);
            } else {
                disabled_py_refs.extend(py_refs);
            }
        }
        if !enabled {
            continue;
        }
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
        for (const_name, source) in extracted {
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
            file_jobs.push(FileJob {
                asset_key: format!("inline/{label}#{const_name}"),
                source: source.into_bytes(),
                bc_out,
            });
            *next_id = next_id.saturating_add(1);
        }
    }
    Ok((enabled_py_refs, disabled_py_refs))
}

fn insert_entry(
    by_key: &mut BTreeMap<(usize, u64, u64), GeneratedEntry>,
    src: &[u8],
    bytecode: &[u8],
    asset_key: Option<String>,
) {
    if bytecode.is_empty() {
        return;
    }
    let (hash_lo, hash_hi) = hash_source_128(src);
    let raw_len = bytecode.len();
    let key = (src.len(), hash_lo, hash_hi);
    let entry = by_key.entry(key).or_insert_with(|| GeneratedEntry {
        source_len: src.len(),
        hash_lo,
        hash_hi,
        raw_len,
        bytecode: compress_lz4_hc(bytecode),
        asset_keys: Vec::new(),
    });
    if let Some(asset_key) = asset_key
        && !entry.asset_keys.contains(&asset_key)
    {
        entry.asset_keys.push(asset_key);
    }
}

fn lz4_hash4(src: &[u8], pos: usize) -> Option<usize> {
    let slice = src.get(pos..pos.saturating_add(4))?;
    let bytes = <[u8; 4]>::try_from(slice).ok()?;
    let value = u32::from_le_bytes(bytes);
    let shifted = value.wrapping_mul(2_654_435_761_u32) >> (32_u32 - 15_u32);
    usize::try_from(shifted).ok()
}

fn lz4_insert(src: &[u8], pos: usize, head: &mut [u32], prev: &mut [u32]) {
    let Some(bucket) = lz4_hash4(src, pos) else {
        return;
    };
    let Ok(pos_u32) = u32::try_from(pos) else {
        return;
    };
    if let Some(head_slot) = head.get_mut(bucket)
        && let Some(prev_slot) = prev.get_mut(pos)
    {
        *prev_slot = *head_slot;
        *head_slot = pos_u32;
    }
}

fn lz4_find_best(
    src: &[u8],
    pos: usize,
    matchlimit: usize,
    head: &[u32],
    prev: &[u32],
) -> (usize, usize) {
    let Some(bucket) = lz4_hash4(src, pos) else {
        return (0, 0);
    };
    let Some(key) = src.get(pos..pos.saturating_add(4)) else {
        return (0, 0);
    };
    let mut ref_idx = head.get(bucket).copied().unwrap_or(u32::MAX);
    let mut best_len = 3_usize;
    let mut best_ref = 0_usize;
    let mut steps = 0_usize;
    while ref_idx != u32::MAX && steps < 64 {
        let Ok(candidate) = usize::try_from(ref_idx) else {
            break;
        };
        let dist = pos.saturating_sub(candidate);
        if dist == 0 || dist >= 65_536 {
            break;
        }
        if src.get(candidate..candidate.saturating_add(4)) == Some(key) {
            let mut match_len = 4_usize;
            while pos.saturating_add(match_len) < matchlimit
                && src.get(candidate.saturating_add(match_len))
                    == src.get(pos.saturating_add(match_len))
            {
                match_len = match_len.saturating_add(1);
            }
            if match_len > best_len {
                best_len = match_len;
                best_ref = candidate;
                if match_len >= 128 {
                    break;
                }
            }
        }
        ref_idx = prev.get(candidate).copied().unwrap_or(u32::MAX);
        steps = steps.saturating_add(1);
    }
    (best_len, best_ref)
}

fn push_lz4_extra_len(out: &mut Vec<u8>, extra: usize) {
    if extra < 15 {
        return;
    }
    let mut rem = extra.saturating_sub(15);
    while rem >= 255 {
        out.push(255);
        rem = rem.saturating_sub(255);
    }
    if let Ok(tail) = u8::try_from(rem) {
        out.push(tail);
    }
}

fn write_lz4_literals(out: &mut Vec<u8>, literals: &[u8]) {
    let lit_len = literals.len();
    let high = u8::try_from(lit_len.min(15)).unwrap_or(15);
    out.push(high << 4);
    push_lz4_extra_len(out, lit_len);
    out.extend_from_slice(literals);
}

/// Compress serialized bytecode into a standard raw LZ4 block using a small
/// hash-chain greedy matcher with 1-byte lazy lookahead.
fn compress_lz4_hc(src: &[u8]) -> Vec<u8> {
    let len = src.len();
    let mut out = Vec::with_capacity((len / 2).saturating_add(16));
    if len < 13 {
        write_lz4_literals(&mut out, src);
        return out;
    }
    let mut head = vec![u32::MAX; 1_usize << 15];
    let mut prev = vec![u32::MAX; len];
    let mflimit = len.saturating_sub(12);
    let matchlimit = len.saturating_sub(5);

    let mut anchor = 0_usize;
    let mut ip = 0_usize;
    while ip < mflimit {
        let (match_len, match_ref) = lz4_find_best(src, ip, matchlimit, &head, &prev);
        lz4_insert(src, ip, &mut head, &mut prev);
        if match_len >= 4 {
            let next_ip = ip.saturating_add(1);
            if next_ip < mflimit {
                let (next_len, _) = lz4_find_best(src, next_ip, matchlimit, &head, &prev);
                if next_len > match_len.saturating_add(1) {
                    ip = next_ip;
                    continue;
                }
            }
            let lit_len = ip.saturating_sub(anchor);
            let match_extra = match_len.saturating_sub(4);
            let hi = u8::try_from(lit_len.min(15)).unwrap_or(15);
            let lo = u8::try_from(match_extra.min(15)).unwrap_or(15);
            out.push((hi << 4) | lo);
            push_lz4_extra_len(&mut out, lit_len);
            if let Some(literals) = src.get(anchor..ip) {
                out.extend_from_slice(literals);
            }
            let offset = u16::try_from(ip.saturating_sub(match_ref)).unwrap_or(1);
            out.extend_from_slice(&offset.to_le_bytes());
            push_lz4_extra_len(&mut out, match_extra);

            let end = ip.saturating_add(match_len).min(mflimit);
            for pos in next_ip..end {
                lz4_insert(src, pos, &mut head, &mut prev);
            }
            ip = ip.saturating_add(match_len);
            anchor = ip;
        } else {
            ip = ip.saturating_add(1);
        }
    }
    if let Some(tail) = src.get(anchor..) {
        write_lz4_literals(&mut out, tail);
    }
    out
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

fn extract_inline_python_consts(rust_source: &str) -> Vec<(&'static str, String)> {
    let mut results = Vec::new();
    for (const_name, needle) in [
        ("SOURCE", "const SOURCE: &str ="),
        ("COMPATIBILITY_SOURCE", "const COMPATIBILITY_SOURCE: &str ="),
    ] {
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
                        results.push((const_name, content.to_owned()));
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
         \x20   pub raw_len: usize,\n\
         }\n\n",
    );
    code.push_str(
        "pub struct PrecompiledAsset {\n\
         \x20   pub key: &'static str,\n\
         \x20   pub blob_offset: usize,\n\
         \x20   pub blob_len: usize,\n\
         \x20   pub raw_len: usize,\n\
         }\n\n",
    );
    code.push_str(
        "pub static PRECOMPILED_BLOB: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/precompiled_bytecode.bin\"));\n\n",
    );
    let mut assets: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    code.push_str("pub const PRECOMPILED_ENTRIES: &[PrecompiledEntry] = &[\n");
    for entry in entries {
        let offset = blob.len();
        blob.extend_from_slice(&entry.bytecode);
        for asset_key in &entry.asset_keys {
            assets.insert(
                asset_key.clone(),
                (offset, entry.bytecode.len(), entry.raw_len),
            );
        }
        let _ = writeln!(
            code,
            "    PrecompiledEntry {{ source_len: {}, hash_lo: {}, hash_hi: {}, blob_offset: {}, blob_len: {}, raw_len: {} }},",
            format_dec_usize(entry.source_len),
            format_hex_u64(entry.hash_lo),
            format_hex_u64(entry.hash_hi),
            format_dec_usize(offset),
            format_dec_usize(entry.bytecode.len()),
            format_dec_usize(entry.raw_len),
        );
    }
    code.push_str("];\n\n");
    code.push_str("pub const PRECOMPILED_ASSETS: &[PrecompiledAsset] = &[\n");
    for (key, (offset, blob_len, raw_len)) in assets {
        let _ = writeln!(
            code,
            "    PrecompiledAsset {{ key: {key:?}, blob_offset: {}, blob_len: {}, raw_len: {} }},",
            format_dec_usize(offset),
            format_dec_usize(blob_len),
            format_dec_usize(raw_len),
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

fn format_hex_u64(value: u64) -> String {
    format!(
        "0x{:04x}_{:04x}_{:04x}_{:04x}_u64",
        (value >> 48) & 0xffff,
        (value >> 32) & 0xffff,
        (value >> 16) & 0xffff,
        value & 0xffff,
    )
}

fn format_dec_usize(value: usize) -> String {
    let raw = value.to_string();
    if raw.len() <= 4 {
        return raw;
    }
    let len = raw.len();
    let mut formatted = String::with_capacity(len.saturating_add(len / 3));
    for (index, ch) in raw.chars().enumerate() {
        if index > 0 && len.saturating_sub(index).is_multiple_of(3) {
            formatted.push('_');
        }
        formatted.push(ch);
    }
    formatted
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
