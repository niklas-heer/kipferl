//! End-to-end tests for v2 bytecode precompilation in `kipferl build` and `kipferl release`.
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::read::GzDecoder;
use kipferl_format::{
    BYTECODE_FINGERPRINT_MAGIC, V2_MACHO_SECTION, V2_MACHO_SEGMENT, V2_TRAILER_SIZE, V2Payload,
    V2Trailer, crc32_ieee, find_runtime_bytecode_fingerprint, macho as format_macho,
};
use sha2::{Digest, Sha256};

#[path = "support/macho.rs"]
mod macho;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

#[expect(
    clippy::expect_used,
    reason = "Fixture setup must fail the test immediately with context"
)]
impl Fixture {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "kipferl-precompile-it-{}-{id}-{label}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create fixture root");
        Self {
            root: root.canonicalize().expect("canonicalize fixture root"),
        }
    }

    fn write(&self, relative: &str, content: impl AsRef<[u8]>) -> PathBuf {
        let path = self.root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(&path, content).expect("write fixture file");
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fn make_writable(path: &Path) {
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
            if let Ok(entries) = fs::read_dir(path) {
                for entry in entries.flatten() {
                    let entry_path = entry.path();
                    if entry_path.is_dir() {
                        make_writable(&entry_path);
                    } else {
                        let _ = fs::set_permissions(entry_path, fs::Permissions::from_mode(0o600));
                    }
                }
            }
        }
        make_writable(&self.root);
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn host_target_name() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("linux", "aarch64") => Some("linux-aarch64"),
        ("macos", "aarch64") => Some("macos-aarch64"),
        ("macos", "x86_64") => Some("macos-x86_64"),
        _ => None,
    }
}

fn embedded_runtime_has_fingerprint() -> bool {
    let Some(target) = host_target_name() else {
        return false;
    };
    let asset = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(format!("pocketpy-kipferl-{target}"));
    fs::read(asset)
        .ok()
        .and_then(|bytes| find_runtime_bytecode_fingerprint(&bytes))
        .is_some()
}

#[expect(
    clippy::expect_used,
    reason = "Integration test requires the built pocketpy-kipferl binary next to kipferl"
)]
fn built_host_runtime_bytes() -> Vec<u8> {
    let kipferl_bin = PathBuf::from(env!("CARGO_BIN_EXE_kipferl"));
    let runtime_bin = kipferl_bin
        .parent()
        .expect("kipferl parent dir")
        .join("pocketpy-kipferl");
    assert!(
        runtime_bin.is_file(),
        "expected built pocketpy-kipferl at {}",
        runtime_bin.display()
    );
    fs::read(&runtime_bin).expect("read built pocketpy-kipferl")
}

#[expect(
    clippy::expect_used,
    reason = "Decoding a freshly built v2 payload must succeed in tests"
)]
fn decode_app_payload(binary: &[u8]) -> V2Payload {
    if binary.get(..4) == Some(b"\xcf\xfa\xed\xfe".as_slice()) {
        let section = format_macho::read_section(binary, V2_MACHO_SEGMENT, V2_MACHO_SECTION)
            .expect("read Mach-O section")
            .expect("Mach-O payload section present");
        return V2Payload::decode(section).expect("decode Mach-O v2 payload");
    }
    let trailer = V2Trailer::decode_from_end(binary).expect("decode ELF v2 trailer");
    let total = u64::try_from(binary.len()).expect("binary length fits u64");
    trailer.validate_layout(total).expect("valid v2 trailer");
    let start = usize::try_from(trailer.payload_offset).expect("offset fits usize");
    let end = binary.len().saturating_sub(V2_TRAILER_SIZE);
    let slice = binary.get(start..end).expect("payload slice in bounds");
    V2Payload::decode(slice).expect("decode ELF v2 payload")
}

#[expect(
    clippy::expect_used,
    reason = "Extracting the packaged binary from a kipferl release tar.gz must succeed"
)]
fn extract_binary_from_tar_gz(archive_path: &Path, entry_suffix: &str) -> Vec<u8> {
    let compressed = fs::read(archive_path).expect("read tar.gz archive");
    let mut decoder = GzDecoder::new(compressed.as_slice());
    let mut tar_bytes = Vec::new();
    decoder.read_to_end(&mut tar_bytes).expect("gunzip archive");

    let mut offset = 0_usize;
    let mut found = None;
    while let Some(header) = tar_bytes.get(offset..offset.saturating_add(512)) {
        if header.iter().all(|&byte| byte == 0) {
            break;
        }
        let name_end = header
            .get(..100)
            .and_then(|name| name.iter().position(|&b| b == 0))
            .unwrap_or(100);
        let name = std::str::from_utf8(header.get(..name_end).unwrap_or_default())
            .expect("utf8 tar entry name");
        let size_field = std::str::from_utf8(header.get(124..136).unwrap_or_default())
            .expect("utf8 tar size")
            .trim_matches(|ch: char| ch == '\0' || ch == ' ');
        let size = usize::from_str_radix(size_field, 8).unwrap_or(0);
        let data_start = offset.saturating_add(512);
        let data_end = data_start.saturating_add(size);
        if name.ends_with(entry_suffix) {
            found = Some(
                tar_bytes
                    .get(data_start..data_end)
                    .expect("tar entry payload")
                    .to_vec(),
            );
            break;
        }
        let padded = size.saturating_add(511) & !511;
        offset = data_start.saturating_add(padded);
    }
    found.expect("archive must contain packaged application binary")
}

#[expect(
    clippy::expect_used,
    reason = "Spawning kipferl CLI in integration tests must succeed"
)]
fn run_clean_cli(
    cwd: &Path,
    home: Option<&Path>,
    tmp: Option<&Path>,
    cache_dir: Option<&Path>,
    runtime_dir: Option<&Path>,
    args: &[&str],
) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kipferl"));
    cmd.args(args)
        .current_dir(cwd)
        .env_remove("HOME")
        .env_remove("XDG_CACHE_HOME")
        .env_remove("KIPFERL_CACHE_DIR")
        .env_remove("KIPFERL_RUNTIME_DIR")
        .env_remove("KIPFERL_RUNTIME_CACHE_DIR");
    if let Some(home) = home {
        cmd.env("HOME", home);
    }
    if let Some(tmp) = tmp {
        cmd.env("TMPDIR", tmp);
    }
    if let Some(cache_dir) = cache_dir {
        cmd.env("KIPFERL_CACHE_DIR", cache_dir);
    }
    if let Some(runtime_dir) = runtime_dir {
        cmd.env("KIPFERL_RUNTIME_DIR", runtime_dir);
    }
    cmd.output().expect("spawn kipferl")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn make_fingerprint_record(fp: [u8; 32]) -> Vec<u8> {
    let mut record = Vec::with_capacity(44);
    record.extend_from_slice(&BYTECODE_FINGERPRINT_MAGIC);
    record.extend_from_slice(&fp);
    let crc = crc32_ieee(&record);
    record.extend_from_slice(&crc.to_le_bytes());
    record
}

#[expect(
    clippy::expect_used,
    reason = "Test helper writes runtime files into an isolated fixture"
)]
fn populate_cached_runtimes(fixture: &Fixture, home_rel: &str, target: &str, rt_bytes: &[u8]) {
    for prefix in ["pocketpy-kipferl", "pocketpy-kipferl-core"] {
        let cached = fixture.write(
            &format!("{home_rel}/.kipferl/runtimes/{prefix}-{target}"),
            rt_bytes,
        );
        fs::set_permissions(&cached, fs::Permissions::from_mode(0o755))
            .expect("chmod cached runtime");
    }
    fs::set_permissions(
        fixture.root.join(format!("{home_rel}/.kipferl/runtimes")),
        fs::Permissions::from_mode(0o700),
    )
    .expect("chmod cache dir");
}

#[expect(
    clippy::expect_used,
    reason = "Test helper verifies release archive determinism"
)]
fn assert_release_precompiles_identically(
    fixture: &Fixture,
    target: &str,
    empty_home: &Path,
    filled_home: &Path,
    tmp: Option<&Path>,
    rt_dir: Option<&Path>,
    expected_binary: Option<&[u8]>,
) {
    let rel_empty = fixture.root.join("rel-empty");
    let rel_filled = fixture.root.join("rel-filled");
    for (home, out_dir) in [(empty_home, &rel_empty), (filled_home, &rel_filled)] {
        let output = run_clean_cli(
            &fixture.root,
            Some(home),
            tmp,
            None,
            rt_dir,
            &[
                "release",
                "app.py",
                "--name",
                "demo",
                "--version",
                "1.0.0",
                "--target",
                target,
                "-o",
                out_dir.to_str().expect("utf8"),
            ],
        );
        assert!(
            output.status.success(),
            "release stderr: {}",
            text(&output.stderr)
        );
    }
    let archive_name = format!("demo-1.0.0-{target}.tar.gz");
    let archive_empty =
        fs::read(rel_empty.join(&archive_name)).expect("read empty release archive");
    let archive_filled =
        fs::read(rel_filled.join(&archive_name)).expect("read filled release archive");
    assert_eq!(
        archive_empty, archive_filled,
        "kipferl release archives must be bit-for-bit identical across empty HOME and filled cache"
    );
    let bin_empty = extract_binary_from_tar_gz(&rel_empty.join(&archive_name), "/demo");
    let bin_filled = extract_binary_from_tar_gz(&rel_filled.join(&archive_name), "/demo");
    assert_eq!(bin_empty, bin_filled);
    if let Some(expected) = expected_binary {
        assert_eq!(bin_empty, expected);
    }
    let rel_payload = decode_app_payload(&bin_empty);
    assert!(
        rel_payload
            .bytecode
            .as_ref()
            .is_some_and(|bytecode| !bytecode.entry.is_empty()),
        "kipferl release binary must contain precompiled bytecode"
    );
}

#[test]
fn build_and_release_precompile_deterministically_with_optional_modules() {
    let Some(target) = host_target_name() else {
        return;
    };
    let fixture = Fixture::new("determinism");
    let script = concat!(
        "import helper\n",
        "try:\n",
        "    import nope\n",
        "except ModuleNotFoundError as first:\n",
        "    m1 = first.name\n",
        "try:\n",
        "    import nope_two\n",
        "except ModuleNotFoundError as second:\n",
        "    m2 = second.name\n",
        "print(helper.VALUE, m1, m2)\n",
    );
    fixture.write("app.py", script);
    fixture.write("helper.py", "VALUE = 'ok'\n");

    let rt_bytes = built_host_runtime_bytes();
    let rt_fp = find_runtime_bytecode_fingerprint(&rt_bytes).expect("built runtime has KPFRLBC1");
    let rt_dir = fixture.root.join("runtimes");
    for prefix in ["pocketpy-kipferl", "pocketpy-kipferl-core"] {
        fixture.write(&format!("runtimes/{prefix}-{target}"), &rt_bytes);
    }

    let empty_home = fixture.root.join("empty-home");
    let filled_home = fixture.root.join("filled-home");
    fs::create_dir_all(&empty_home).expect("create empty home");
    populate_cached_runtimes(&fixture, "filled-home", target, &rt_bytes);

    let empty_out = fixture.root.join("app-empty");
    let filled_out = fixture.root.join("app-filled");
    for (home, out) in [(&empty_home, &empty_out), (&filled_home, &filled_out)] {
        let built = run_clean_cli(
            &fixture.root,
            Some(home),
            None,
            None,
            Some(&rt_dir),
            &["build", "app.py", "-o", out.to_str().expect("utf8")],
        );
        assert!(built.status.success(), "stderr: {}", text(&built.stderr));
        assert_eq!(text(&built.stderr), "");
    }

    let bytes_empty = fs::read(&empty_out).expect("read empty-home app");
    let bytes_filled = fs::read(&filled_out).expect("read filled-home app");
    assert_eq!(
        bytes_empty, bytes_filled,
        "empty HOME and filled cache must produce identical binaries"
    );

    let payload = decode_app_payload(&bytes_empty);
    let bc = payload
        .bytecode
        .as_ref()
        .expect("built app must embed precompiled bytecode");
    assert_eq!(bc.runtime_fingerprint, rt_fp);
    assert!(!bc.entry.is_empty());
    assert_eq!(bc.modules.len(), payload.modules.len());
    assert!(
        bc.modules.iter().all(|module_bc| !module_bc.is_empty()),
        "entry, local module, and optional stub modules should all precompile"
    );

    let run_app = Command::new(&empty_out).output().expect("run built app");
    assert!(
        run_app.status.success(),
        "stderr: {}",
        text(&run_app.stderr)
    );
    assert_eq!(text(&run_app.stdout), "ok nope nope_two\n");

    // Test `kipferl release` determinism and precompilation using a compact
    // cross-target runtime sharing `rt_fp` so debug gzip finishes in milliseconds
    // while still running the real host bytecode compiler.
    let mut marker_and_fp = Vec::new();
    marker_and_fp.extend_from_slice(&kipferl_format::V2_APP_MARKER_PREFIX);
    marker_and_fp.push(kipferl_format::V2_APP_MODE_INTERPRETER);
    marker_and_fp.extend_from_slice(&kipferl_format::V2_APP_MARKER_SUFFIX);
    marker_and_fp.extend_from_slice(&make_fingerprint_record(rt_fp));
    fixture.write(
        "runtimes/pocketpy-kipferl-core-macos-aarch64",
        macho::runtime(macho::ARM64, macho::Room::Section, &marker_and_fp),
    );
    assert_release_precompiles_identically(
        &fixture,
        "macos-aarch64",
        &empty_home,
        &filled_home,
        None,
        Some(&rt_dir),
        None,
    );
}

#[test]
fn cross_target_macho_precompiles_on_matching_fingerprint_and_warns_on_mismatch() {
    let Some(host_target) = host_target_name() else {
        return;
    };
    let fixture = Fixture::new("cross-macho");
    fixture.write("app.py", "print('cross')\n");

    let host_rt = built_host_runtime_bytes();
    let host_fp = find_runtime_bytecode_fingerprint(&host_rt).expect("host runtime fingerprint");
    let rt_dir = fixture.root.join("runtimes");
    for prefix in ["pocketpy-kipferl", "pocketpy-kipferl-core"] {
        fixture.write(&format!("runtimes/{prefix}-{host_target}"), &host_rt);
    }

    let make_macho_with_fp = |cpu: u32, room: macho::Room, fp: [u8; 32]| {
        let mut marker_and_fp = Vec::new();
        marker_and_fp.extend_from_slice(&kipferl_format::V2_APP_MARKER_PREFIX);
        marker_and_fp.push(kipferl_format::V2_APP_MODE_INTERPRETER);
        marker_and_fp.extend_from_slice(&kipferl_format::V2_APP_MARKER_SUFFIX);
        marker_and_fp.extend_from_slice(&make_fingerprint_record(fp));
        macho::runtime(cpu, room, &marker_and_fp)
    };

    let empty_home = fixture.root.join("empty-home");
    fs::create_dir_all(&empty_home).expect("create empty home");

    // Matching fingerprints for both macOS ARM64 and x86_64 precompile and verify cleanly.
    for (target, cpu, room) in [
        ("macos-aarch64", macho::ARM64, macho::Room::Section),
        ("macos-x86_64", macho::X86_64, macho::Room::Padding(256)),
    ] {
        fixture.write(
            &format!("runtimes/pocketpy-kipferl-core-{target}"),
            make_macho_with_fp(cpu, room, host_fp),
        );
        let out_match = fixture.root.join(format!("app-{target}-match"));
        let res_match = run_clean_cli(
            &fixture.root,
            Some(&empty_home),
            None,
            None,
            Some(&rt_dir),
            &[
                "build",
                "app.py",
                "--target",
                target,
                "-o",
                out_match.to_str().expect("utf8"),
            ],
        );
        assert!(
            res_match.status.success(),
            "{target} stderr: {}",
            text(&res_match.stderr)
        );
        assert_eq!(text(&res_match.stderr), "");
        let signed = fs::read(&out_match).expect("read matching macOS binary");
        format_macho::verify_ad_hoc_signature(&signed, |chunk| Sha256::digest(chunk).into())
            .expect("matching Mach-O signature must verify");
        let payload = decode_app_payload(&signed);
        assert_eq!(
            payload.bytecode.as_ref().map(|bc| bc.runtime_fingerprint),
            Some(host_fp)
        );
    }

    // Mismatched fingerprint warns clearly, skips bytecode, and still produces a signed Mach-O.
    let mut wrong_fp = host_fp;
    wrong_fp[0] ^= 0xff;
    fixture.write(
        "runtimes/pocketpy-kipferl-core-macos-aarch64",
        make_macho_with_fp(macho::ARM64, macho::Room::Section, wrong_fp),
    );
    let out_mismatch = fixture.root.join("app-macos-mismatch");
    let res_mismatch = run_clean_cli(
        &fixture.root,
        Some(&empty_home),
        None,
        None,
        Some(&rt_dir),
        &[
            "build",
            "app.py",
            "--target",
            "macos-aarch64",
            "-o",
            out_mismatch.to_str().expect("utf8"),
        ],
    );
    assert!(
        res_mismatch.status.success(),
        "stderr: {}",
        text(&res_mismatch.stderr)
    );
    assert!(
        text(&res_mismatch.stderr).contains("bytecode fingerprint"),
        "expected fingerprint mismatch warning, got: {}",
        text(&res_mismatch.stderr)
    );
    let signed_mismatch = fs::read(&out_mismatch).expect("read mismatched macOS binary");
    format_macho::verify_ad_hoc_signature(&signed_mismatch, |chunk| Sha256::digest(chunk).into())
        .expect("mismatched Mach-O signature must still verify");
    assert!(decode_app_payload(&signed_mismatch).bytecode.is_none());
}

#[expect(
    clippy::expect_used,
    reason = "Test helper verifies unwritable cache fallback builds a working app"
)]
fn assert_unwritable_cache_warns_and_falls_back(
    fixture: &Fixture,
    empty_home: &Path,
    tmp_dir: &Path,
    unwritable_cache: &Path,
) {
    let out_fallback = fixture.root.join("app-fallback");
    let build_fallback = run_clean_cli(
        &fixture.root,
        Some(empty_home),
        Some(tmp_dir),
        Some(unwritable_cache),
        None,
        &[
            "build",
            "app.py",
            "-o",
            out_fallback.to_str().expect("utf8"),
        ],
    );
    assert!(
        build_fallback.status.success(),
        "fallback build must succeed; stderr: {}",
        text(&build_fallback.stderr)
    );
    assert!(
        text(&build_fallback.stderr).contains("Could not precompile bytecode"),
        "expected warning on stderr, got: {}",
        text(&build_fallback.stderr)
    );
    assert!(
        decode_app_payload(&fs::read(&out_fallback).expect("read fallback"))
            .bytecode
            .is_none()
    );
    let run_fallback = Command::new(&out_fallback).output().expect("run fallback");
    assert!(run_fallback.status.success());
    assert_eq!(text(&run_fallback.stdout), "{\"ok\": true}\n");
}

#[test]
fn embedded_cli_precompiles_without_runtime_dir_across_home_and_release() {
    let Some(target) = host_target_name() else {
        return;
    };
    if !embedded_runtime_has_fingerprint() {
        // Tracked checkout assets are pre-0.10 until refreshed; release/CI
        // builds refresh assets before running tests, and unit tests in
        // build_command.rs always cover the embedded-runtime code path.
        return;
    }

    let fixture = Fixture::new("embedded-no-rt-dir");
    fixture.write("app.py", "import json\nprint(json.dumps({'ok': True}))\n");

    let empty_home = fixture.root.join("empty-home");
    let readonly_home = fixture.root.join("readonly-home");
    let filled_home = fixture.root.join("filled-home");
    let tmp_dir = fixture.root.join("tmp");
    let unwritable_cache = fixture.root.join("unwritable-cache");
    for dir in [
        &empty_home,
        &readonly_home,
        &filled_home,
        &tmp_dir,
        &unwritable_cache,
    ] {
        fs::create_dir_all(dir).expect("create test directory");
    }
    fs::set_permissions(&readonly_home, fs::Permissions::from_mode(0o500))
        .expect("chmod readonly home");
    fs::set_permissions(&unwritable_cache, fs::Permissions::from_mode(0o500))
        .expect("chmod unwritable cache");

    let asset_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let full_asset = fs::read(asset_dir.join(format!("pocketpy-kipferl-{target}")))
        .expect("read embedded asset");
    populate_cached_runtimes(&fixture, "filled-home", target, &full_asset);

    let out_empty = fixture.root.join("app-empty");
    let build_empty = run_clean_cli(
        &fixture.root,
        Some(&empty_home),
        Some(&tmp_dir),
        None,
        None,
        &["build", "app.py", "-o", out_empty.to_str().expect("utf8")],
    );
    assert!(
        build_empty.status.success(),
        "stderr: {}",
        text(&build_empty.stderr)
    );
    assert_eq!(text(&build_empty.stderr), "");
    let bytes_empty = fs::read(&out_empty).expect("read empty-home app");
    assert!(
        decode_app_payload(&bytes_empty)
            .bytecode
            .as_ref()
            .is_some_and(|bc| !bc.entry.is_empty()),
        "empty HOME without KIPFERL_RUNTIME_DIR must embed bytecode"
    );
    let run_empty = Command::new(&out_empty).output().expect("run app");
    assert!(run_empty.status.success());
    assert_eq!(text(&run_empty.stdout), "{\"ok\": true}\n");

    for (label, home) in [
        ("filled", Some(filled_home.as_path())),
        ("readonly", Some(readonly_home.as_path())),
        ("no-home", None),
    ] {
        let out = fixture.root.join(format!("app-{label}"));
        let built = run_clean_cli(
            &fixture.root,
            home,
            Some(&tmp_dir),
            None,
            None,
            &["build", "app.py", "-o", out.to_str().expect("utf8")],
        );
        assert!(
            built.status.success(),
            "{label} stderr: {}",
            text(&built.stderr)
        );
        assert_eq!(text(&built.stderr), "", "{label} unexpected stderr");
        assert_eq!(
            fs::read(&out).expect("read built app"),
            bytes_empty,
            "{label} build must be bit-for-bit identical to empty HOME build"
        );
    }

    if !cfg!(debug_assertions) {
        assert_unwritable_cache_warns_and_falls_back(
            &fixture,
            &empty_home,
            &tmp_dir,
            &unwritable_cache,
        );
    }

    assert_release_precompiles_identically(
        &fixture,
        target,
        &empty_home,
        &filled_home,
        Some(&tmp_dir),
        None,
        Some(&bytes_empty),
    );
}
