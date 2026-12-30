use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

use kipferl_format::{
    V2_APP_MARKER_PREFIX, V2_APP_MARKER_SUFFIX, V2_APP_MODE_INTERPRETER, V2_APP_MODE_SEALED,
    macho as format_macho, read_v2_app_marker,
};
use sha2::{Digest, Sha256};

#[path = "support/macho.rs"]
mod macho;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    #[expect(
        clippy::expect_used,
        reason = "Test fixture directory setup must fail with context"
    )]
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "kipferl-safety-{}-{id}-{label}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Restore owner write/read permissions on any chmod 0111 test binaries before cleanup.
        if let Ok(entries) = fs::read_dir(&self.path) {
            for entry in entries.flatten() {
                let _ = fs::set_permissions(entry.path(), fs::Permissions::from_mode(0o700));
            }
        }
        let _ = fs::remove_dir_all(&self.path);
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

#[expect(
    clippy::expect_used,
    reason = "Test harness needs the freshly built pocketpy-kipferl runtime next to kipferl"
)]
fn stage_current_runtime(dir: &Path) -> (PathBuf, PathBuf) {
    let target = host_target_name().expect("supported host target");
    let kipferl_bin = PathBuf::from(env!("CARGO_BIN_EXE_kipferl"));
    let runtime_bin = kipferl_bin
        .parent()
        .expect("kipferl binary has parent dir")
        .join("pocketpy-kipferl");
    assert!(
        runtime_bin.is_file(),
        "expected pocketpy-kipferl next to kipferl at {}",
        runtime_bin.display()
    );
    let bytes = fs::read(&runtime_bin).expect("read built pocketpy-kipferl runtime");
    let rt_dir = dir.join(".runtimes");
    fs::create_dir_all(&rt_dir).expect("create staged runtime dir");
    for prefix in ["pocketpy-kipferl", "pocketpy-kipferl-core"] {
        fs::write(rt_dir.join(format!("{prefix}-{target}")), &bytes)
            .expect("write staged runtime binary");
    }
    (runtime_bin, rt_dir)
}

#[expect(
    clippy::expect_used,
    reason = "CLI invocation in test must succeed to spawn"
)]
fn run_cli(cwd: &Path, cache_dir: &Path, rt_dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kipferl"))
        .args(args)
        .current_dir(cwd)
        .env("KIPFERL_CACHE_DIR", cache_dir)
        .env("KIPFERL_RUNTIME_DIR", rt_dir)
        .env_remove("PYTHONUNBUFFERED")
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("FORCE_COLOR")
        .output()
        .expect("spawn kipferl CLI")
}

#[test]
fn sealed_app_never_falls_back_to_interpreter_on_unreadable_stripped_truncated_or_no_proc() {
    let temp = TempDir::new("sealed-app");
    let (runtime_bin, rt_dir) = stage_current_runtime(&temp.path);
    let cache_dir = temp.path.join(".cache");
    let runtime_len = fs::metadata(&runtime_bin)
        .map(|m| m.len())
        .unwrap_or_default();

    let script = temp.path.join("app.py");
    let _ = fs::write(&script, "print('APP_OK')\n");
    let decoy = temp.path.join("hello");
    let _ = fs::write(&decoy, "print('HIJACKED_SCRIPT')\n");

    let app_path = temp.path.join("app");
    let built = run_cli(
        &temp.path,
        &cache_dir,
        &rt_dir,
        &["build", "app.py", "-o", "app"],
    );
    assert!(
        built.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&built.stderr)
    );

    // Sanity: normal app executes its embedded payload and ignores `-c`.
    let normal = Command::new(&app_path)
        .args(["-c", "print(6*7)"])
        .current_dir(&temp.path)
        .output()
        .expect("run normal app");
    assert!(normal.status.success());
    assert_eq!(String::from_utf8_lossy(&normal.stdout), "APP_OK\n");

    // Sanity: plain unbuilt runtime still works as a Python interpreter.
    let plain = Command::new(&runtime_bin)
        .args(["-c", "print(6*7)"])
        .current_dir(&temp.path)
        .output()
        .expect("run plain runtime");
    assert!(plain.status.success());
    assert_eq!(String::from_utf8_lossy(&plain.stdout), "42\n");

    // Row 1: chmod 0111 app; ./app -c 'print(6*7)' and ./app hello
    let exec_only = temp.path.join("app-0111");
    let _ = fs::copy(&app_path, &exec_only);
    let _ = fs::set_permissions(&exec_only, fs::Permissions::from_mode(0o111));
    for args in [&["-c", "print(6*7)"][..], &["hello"][..]] {
        let out = Command::new(&exec_only)
            .args(args)
            .current_dir(&temp.path)
            .output()
            .expect("run chmod 0111 app");
        assert!(
            !out.status.success(),
            "chmod 0111 app with {args:?} unexpectedly succeeded: stdout={}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    }
    let _ = fs::set_permissions(&exec_only, fs::Permissions::from_mode(0o700));

    // Row 2: setgid 2111 app (runs if the current user has a supplementary group)
    if let Ok(id_out) = Command::new("id").arg("-G").output()
        && id_out.status.success()
    {
        let groups: Vec<String> = String::from_utf8_lossy(&id_out.stdout)
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        if let Some(extra_group) = groups.get(1) {
            let gapp = temp.path.join("gapp");
            let _ = fs::copy(&app_path, &gapp);
            if Command::new("chgrp")
                .args([extra_group.as_str(), gapp.to_string_lossy().as_ref()])
                .status()
                .is_ok_and(|s| s.success())
            {
                let _ = fs::set_permissions(&gapp, fs::Permissions::from_mode(0o2111));
                let out = Command::new(&gapp)
                    .args([
                        "-c",
                        "import os; print(os.getegid(), os.getgid())",
                    ])
                    .current_dir(&temp.path)
                    .output()
                    .expect("run setgid 2111 app");
                let _ = fs::set_permissions(&gapp, fs::Permissions::from_mode(0o700));
                assert!(
                    !out.status.success(),
                    "setgid 2111 app unexpectedly acted as interpreter: stdout={}",
                    String::from_utf8_lossy(&out.stdout)
                );
                assert_eq!(String::from_utf8_lossy(&out.stdout), "");
            }
        }
    }

    // Row 3: strip app; ./app and ./app -c 'print(6*7)'
    if Command::new("strip")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        let stripped = temp.path.join("app-stripped");
        let _ = fs::copy(&app_path, &stripped);
        let strip_status = Command::new("strip").arg(&stripped).status();
        assert!(strip_status.is_ok_and(|s| s.success()), "strip failed");
        for args in [&[][..], &["-c", "print(6*7)"][..]] {
            let out = Command::new(&stripped)
                .args(args)
                .current_dir(&temp.path)
                .output()
                .expect("run stripped app");
            assert!(
                !out.status.success(),
                "stripped app with {args:?} unexpectedly succeeded"
            );
            assert_eq!(String::from_utf8_lossy(&out.stdout), "");
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(
                stderr.to_ascii_lowercase().contains("stripped"),
                "stripped app error should explain that it was stripped: {stderr}"
            );
            assert!(
                !stderr.contains("usage:"),
                "stripped app must not print interpreter usage: {stderr}"
            );
        }
    }

    // Row 4: cut 0..=7 bytes after the runtime image
    for extra in [0_u64, 1, 4, 7] {
        let cut = temp.path.join(format!("app-cut-{extra}"));
        let _ = fs::copy(&app_path, &cut);
        let file = fs::OpenOptions::new()
            .write(true)
            .open(&cut)
            .expect("open truncated app");
        file.set_len(runtime_len + extra).expect("truncate app");
        drop(file);

        let out = Command::new(&cut)
            .args(["-c", "print(6*7)"])
            .current_dir(&temp.path)
            .output()
            .expect("run truncated app");
        assert!(
            !out.status.success(),
            "app truncated at +{extra} bytes unexpectedly succeeded: stdout={}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    }

    // Row 5: unshare --map-root-user --mount without /proc (app AND plain privileged runtime)
    let can_unshare = Command::new("unshare")
        .args(["--map-root-user", "--mount", "true"])
        .status()
        .is_ok_and(|s| s.success());
    if can_unshare {
        let out = Command::new("unshare")
            .args([
                "--map-root-user",
                "--mount",
                "sh",
                "-c",
                "mount -t tmpfs none /proc && ./app hello",
            ])
            .current_dir(&temp.path)
            .output()
            .expect("run app without /proc");
        assert!(
            !out.status.success(),
            "app without /proc unexpectedly succeeded: stdout={}",
            String::from_utf8_lossy(&out.stdout)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), "");

        // Plain runtime while privileged (euid==0 in userns) with relative path and no /proc must also stop.
        let rt_copy = temp.path.join("plain-rt");
        let _ = fs::copy(&runtime_bin, &rt_copy);
        let _ = fs::set_permissions(&rt_copy, fs::Permissions::from_mode(0o755));
        let priv_plain = Command::new("unshare")
            .args([
                "--map-root-user",
                "--mount",
                "sh",
                "-c",
                "mount -t tmpfs none /proc && ./plain-rt -c 'print(6*7)'",
            ])
            .current_dir(&temp.path)
            .output()
            .expect("run privileged plain runtime without /proc");
        assert!(
            !priv_plain.status.success(),
            "privileged plain runtime without readable self executable must stop: stdout={}",
            String::from_utf8_lossy(&priv_plain.stdout)
        );
        assert_eq!(String::from_utf8_lossy(&priv_plain.stdout), "");
    }
}

#[test]
fn macos_build_seals_app_marker_before_signing() {
    let temp = TempDir::new("macos-seal");
    let cache_dir = temp.path.join(".cache");
    let rt_dir = temp.path.join(".runtimes");
    let _ = fs::create_dir_all(&rt_dir);

    let mut code = b"macos-code-before".to_vec();
    code.extend_from_slice(&V2_APP_MARKER_PREFIX);
    code.push(V2_APP_MODE_INTERPRETER);
    code.extend_from_slice(&V2_APP_MARKER_SUFFIX);
    code.extend_from_slice(b"macos-code-after");

    for (target, cpu, room) in [
        ("macos-aarch64", macho::ARM64, macho::Room::Section),
        ("macos-x86_64", macho::X86_64, macho::Room::Padding(256)),
    ] {
        let rt = macho::runtime(cpu, room, &code);
        assert_eq!(
            read_v2_app_marker(&rt).expect("read unbuilt marker"),
            Some(V2_APP_MODE_INTERPRETER)
        );
        for prefix in ["pocketpy-kipferl", "pocketpy-kipferl-core"] {
            let _ = fs::write(rt_dir.join(format!("{prefix}-{target}")), &rt);
        }
    }

    let _ = fs::write(temp.path.join("app.py"), "print('hi')\n");
    for target in ["macos-aarch64", "macos-x86_64"] {
        let out_name = format!("app-{target}");
        let built = run_cli(
            &temp.path,
            &cache_dir,
            &rt_dir,
            &["build", "app.py", "-o", &out_name, "--target", target],
        );
        assert!(
            built.status.success(),
            "build {target} failed: {}",
            String::from_utf8_lossy(&built.stderr)
        );
        let artifact = fs::read(temp.path.join(&out_name)).expect("read macOS artifact");
        assert_eq!(
            read_v2_app_marker(&artifact).expect("read sealed marker"),
            Some(V2_APP_MODE_SEALED),
            "{target} artifact must have sealed app marker"
        );
        format_macho::verify_ad_hoc_signature(&artifact, |chunk| Sha256::digest(chunk).into())
            .expect("Mach-O signature must cover the sealed marker");
    }
}
