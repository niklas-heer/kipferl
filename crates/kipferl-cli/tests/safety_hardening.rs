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

#[expect(
    clippy::too_many_lines,
    reason = "Integration test exercises every row of the sealed-app safety matrix in one fixture"
)]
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

#[test]
fn forked_child_does_not_delete_parent_asset_directory() {
    let temp = TempDir::new("fork-assets");
    let (_, rt_dir) = stage_current_runtime(&temp.path);
    let cache_dir = temp.path.join(".cache");
    let proj = temp.path.join("proj");
    let assets_dir = proj.join("assets");
    let run_tmp = temp.path.join("tmp");
    let _ = fs::create_dir_all(&assets_dir);
    let _ = fs::create_dir_all(&run_tmp);

    let _ = fs::write(assets_dir.join("f.txt"), "still-here\n");
    let _ = fs::write(
        proj.join("app.py"),
        r#"
import os, sys
from pathlib import Path
asset_file = Path(__file__).parent / "assets" / "f.txt"
pid = os.fork()
if pid == 0:
    sys.exit(0)
os.waitpid(pid, 0)
print("PARENT_OK", asset_file.exists(), asset_file.read_text().strip() if asset_file.exists() else "GONE")
"#,
    );

    let built_bin = temp.path.join("fork-app");
    let build = run_cli(
        &proj,
        &cache_dir,
        &rt_dir,
        &[
            "build",
            "app.py",
            "--asset",
            "assets",
            "-o",
            &built_bin.to_string_lossy(),
        ],
    );
    assert!(
        build.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let out = Command::new(&built_bin)
        .current_dir(&temp.path)
        .env("TMPDIR", &run_tmp)
        .env_remove("PYTHONUNBUFFERED")
        .output()
        .expect("run fork-app");
    assert!(
        out.status.success(),
        "fork-app failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "PARENT_OK True still-here\n"
    );

    // After the parent exits, the asset folder must be cleaned up.
    let leftover: Vec<_> = fs::read_dir(&run_tmp)
        .expect("read tmp")
        .filter_map(Result::ok)
        .collect();
    assert!(
        leftover.is_empty(),
        "parent exit left temp dirs behind: {leftover:?}"
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "Integration test exercises os._exit, os.execv, SIGTERM, SIGHUP, live-lock protection, and foreign directory preservation together"
)]
#[test]
fn stale_asset_dirs_after_signals_and_exit_are_reaped_without_touching_live_or_foreign_dirs() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    let temp = TempDir::new("stale-reap");
    let (_, rt_dir) = stage_current_runtime(&temp.path);
    let cache_dir = temp.path.join(".cache");
    let proj = temp.path.join("proj");
    let run_tmp = temp.path.join("tmp");
    let _ = fs::create_dir_all(&proj);
    let _ = fs::create_dir_all(&run_tmp);

    let _ = fs::write(proj.join("data.txt"), "payload-data\n");
    let _ = fs::write(
        proj.join("app.py"),
        r#"
import os, signal, sys, time
from pathlib import Path

mode = sys.argv[1] if len(sys.argv) > 1 else "ok"
data_path = Path(__file__).with_name("data.txt")
if mode == "os_exit":
    os._exit(0)
elif mode == "execv":
    os.execv("/bin/true", ["true"])
elif mode == "sleep":
    signal.signal(signal.SIGTERM, signal.SIG_DFL)
    signal.signal(signal.SIGHUP, signal.SIG_DFL)
    print("READY", flush=True)
    time.sleep(30)
elif mode == "live":
    print("READY", flush=True)
    sys.stdin.readline()
    print("LIVE_DATA", data_path.read_text().strip(), flush=True)
else:
    print("OK", data_path.read_text().strip())
"#,
    );

    let built_bin = temp.path.join("reap-app");
    let build = run_cli(
        &proj,
        &cache_dir,
        &rt_dir,
        &[
            "build",
            "app.py",
            "--asset",
            "data.txt",
            "-o",
            &built_bin.to_string_lossy(),
        ],
    );
    assert!(
        build.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    // Foreign unmarked directory with matching prefix must NEVER be deleted.
    let foreign = run_tmp.join("kipferl-app-foreign-keep");
    let _ = fs::create_dir_all(&foreign);
    let _ = fs::write(foreign.join("sentinel.txt"), "do-not-delete");

    // 1. Leave stale directories via os._exit, os.execv, SIGTERM, and SIGHUP.
    for mode in ["os_exit", "execv"] {
        let status = Command::new(&built_bin)
            .arg(mode)
            .env("TMPDIR", &run_tmp)
            .status()
            .expect("run stale creator");
        assert!(status.success(), "mode {mode} failed");
    }

    for sig in [libc::SIGTERM, libc::SIGHUP] {
        let mut child = Command::new(&built_bin)
            .arg("sleep")
            .env("TMPDIR", &run_tmp)
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn sleeping app");
        let stdout = child.stdout.take().expect("stdout");
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let _ = reader.read_line(&mut line);
        assert_eq!(line.trim(), "READY");
        let pid = i32::try_from(child.id()).expect("pid fits i32");
        // SAFETY: `pid` is our own live child process.
        unsafe { libc::kill(pid, sig) };
        let status = child.wait().expect("wait signaled child");
        assert!(
            !status.success(),
            "child should have been terminated by signal {sig}"
        );
    }

    // 2. Start a LIVE asset-bearing app that stays open while another app runs and reaps.
    let mut live_child = Command::new(&built_bin)
        .arg("live")
        .env("TMPDIR", &run_tmp)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn live app");
    let live_stdout = live_child.stdout.take().expect("live stdout");
    let mut live_reader = BufReader::new(live_stdout);
    let mut ready = String::new();
    let _ = live_reader.read_line(&mut ready);
    assert_eq!(ready.trim(), "READY");

    // 3. Run a normal app — this must reap all 4 stale dirs, leave the live app's dir AND foreign dir intact.
    let cleaner = Command::new(&built_bin)
        .arg("ok")
        .env("TMPDIR", &run_tmp)
        .output()
        .expect("run cleaner app");
    assert!(cleaner.status.success());
    assert_eq!(String::from_utf8_lossy(&cleaner.stdout), "OK payload-data\n");

    // Live child must still read its asset file after the cleaner ran!
    drop(live_child.stdin.take());
    let mut live_line = String::new();
    let _ = live_reader.read_line(&mut live_line);
    let live_status = live_child.wait().expect("wait live child");
    assert!(live_status.success());
    assert_eq!(live_line.trim(), "LIVE_DATA payload-data");

    // Now ONLY `foreign` should remain in `run_tmp`!
    let remaining: Vec<String> = fs::read_dir(&run_tmp)
        .expect("read tmp")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        remaining,
        vec!["kipferl-app-foreign-keep".to_owned()],
        "stale dirs were not reaped cleanly: {remaining:?}"
    );
    assert_eq!(
        fs::read_to_string(foreign.join("sentinel.txt")).expect("foreign intact"),
        "do-not-delete"
    );
}

#[test]
fn asset_dir_is_private_unpredictable_and_preserves_asset_executable_bit() {
    let temp = TempDir::new("asset-perms");
    let (_, rt_dir) = stage_current_runtime(&temp.path);
    let cache_dir = temp.path.join(".cache");
    let proj = temp.path.join("proj");
    let run_tmp = temp.path.join("tmp");
    let _ = fs::create_dir_all(&proj);
    let _ = fs::create_dir_all(&run_tmp);

    let tool = proj.join("tool.sh");
    let _ = fs::write(&tool, "#!/bin/sh\necho EXEC_ASSET_OK\n");
    let _ = fs::set_permissions(&tool, fs::Permissions::from_mode(0o755));
    let _ = fs::write(proj.join("plain.txt"), "plain-data\n");
    let _ = fs::set_permissions(proj.join("plain.txt"), fs::Permissions::from_mode(0o644));

    let _ = fs::write(
        proj.join("app.py"),
        r#"
import os, subprocess
from pathlib import Path

root = Path(__file__).parent
tool = root / "tool.sh"
plain = root / "plain.txt"
# Container dir is either `root` or `root.parent` if nested under `kipferl-app-*`
container = root.parent if root.name == "root" else root
print("CONTAINER_NAME", container.name)
print("CONTAINER_MODE", os.stat(container).st_mode & 0o777)
print("TOOL_EXEC", bool(os.stat(tool).st_mode & 0o100))
print("PLAIN_EXEC", bool(os.stat(plain).st_mode & 0o111))
out = subprocess.check_output([str(tool)]).decode().strip()
print("TOOL_OUT", out)
"#,
    );

    let built_bin = temp.path.join("perms-app");
    let build = run_cli(
        &proj,
        &cache_dir,
        &rt_dir,
        &[
            "build",
            "app.py",
            "--asset",
            "tool.sh",
            "--asset",
            "plain.txt",
            "-o",
            &built_bin.to_string_lossy(),
        ],
    );
    assert!(
        build.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let mut names = Vec::new();
    for _ in 0..2 {
        let out = Command::new(&built_bin)
            .env("TMPDIR", &run_tmp)
            .env_remove("PYTHONUNBUFFERED")
            .output()
            .expect("run perms-app");
        assert!(
            out.status.success(),
            "perms-app failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let text = String::from_utf8_lossy(&out.stdout);
        let name = text
            .lines()
            .find_map(|line| line.strip_prefix("CONTAINER_NAME "))
            .expect("CONTAINER_NAME line")
            .to_owned();
        assert!(
            name.starts_with("kipferl-app-"),
            "unexpected container name: {name}"
        );
        let suffix = name.strip_prefix("kipferl-app-").unwrap_or("");
        assert!(
            suffix.len() >= 32 && suffix.bytes().all(|b| b.is_ascii_hexdigit()),
            "asset dir name must use unpredictable hex randomness, got {name}"
        );
        assert!(
            text.contains(&format!("CONTAINER_MODE {}\n", 0o700)),
            "container mode must be 0700: {text}"
        );
        assert!(
            text.contains("TOOL_EXEC True\n"),
            "executable asset lost +x bit: {text}"
        );
        assert!(
            text.contains("PLAIN_EXEC False\n"),
            "non-executable asset became executable: {text}"
        );
        assert!(
            text.contains("TOOL_OUT EXEC_ASSET_OK\n"),
            "executable asset failed to run: {text}"
        );
        names.push(name);
    }
    assert_ne!(names[0], names[1], "two runs reused the same temp dir name");
}
