use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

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
            "kipferl-exit-lifecycle-{}-{id}-{label}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create temp test dir");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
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
    reason = "Test harness needs to stage the freshly built runtime binary"
)]
fn stage_current_runtime(dir: &Path) -> Option<PathBuf> {
    let target = host_target_name()?;
    let kipferl_bin = PathBuf::from(env!("CARGO_BIN_EXE_kipferl"));
    let runtime_bin = kipferl_bin.parent()?.join("pocketpy-kipferl");
    if !runtime_bin.is_file() {
        return None;
    }
    let bytes = fs::read(&runtime_bin).expect("read built pocketpy-kipferl runtime");
    let rt_dir = dir.join(".runtimes");
    fs::create_dir_all(&rt_dir).expect("create staged runtime dir");
    for prefix in ["pocketpy-kipferl", "pocketpy-kipferl-core"] {
        fs::write(rt_dir.join(format!("{prefix}-{target}")), &bytes)
            .expect("write staged runtime binary");
    }
    Some(rt_dir)
}

#[expect(
    clippy::expect_used,
    reason = "CLI invocation in test must succeed to spawn"
)]
fn run_cli(dir: &Path, runtime_dir: Option<&Path>, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kipferl"));
    cmd.args(args)
        .current_dir(dir)
        .env("KIPFERL_CACHE_DIR", dir.join(".cache"))
        .env_remove("PYTHONUNBUFFERED")
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("FORCE_COLOR");
    if let Some(rt_dir) = runtime_dir {
        cmd.env("KIPFERL_RUNTIME_DIR", rt_dir);
    }
    cmd.output().expect("spawn kipferl CLI")
}

#[expect(
    clippy::expect_used,
    reason = "Built app invocation in test must succeed to spawn"
)]
fn run_built(bin: &Path, cwd: &Path) -> Output {
    Command::new(bin)
        .current_dir(cwd)
        .env_remove("PYTHONUNBUFFERED")
        .output()
        .expect("spawn built app")
}

#[test]
fn exit_and_quit_raise_system_exit_and_run_cleanup_in_run_and_built_modes() {
    let temp = TempDir::new("exit-semantics");
    let rt_dir = stage_current_runtime(&temp.path);

    // 1. try/finally, with blocks, and except SystemExit for exit(), quit(), builtins.exit()
    let script = temp.path.join("semantics.py");
    fs::write(
        &script,
        r#"
import builtins, sys

events = []

class Guard:
    def __enter__(self):
        events.append("enter")
        return self
    def __exit__(self, exc_type, exc_val, tb):
        events.append(f"with-exit:{exc_type.__name__ if exc_type else None}:{exc_val.args if exc_val else None}")
        return False

for label, call in [
    ("exit", lambda: exit(5)),
    ("builtins.exit", lambda: builtins.exit(6)),
    ("quit", lambda: quit(7)),
    ("exit-none", lambda: exit()),
    ("exit-str", lambda: exit("stop-msg")),
]:
    try:
        try:
            with Guard():
                call()
        finally:
            events.append(f"finally:{label}")
    except SystemExit as exc:
        events.append(f"caught:{label}:{exc.args!r}")

for line in events:
    print(line)
"#,
    )
    .ok();

    let run_out = run_cli(&temp.path, rt_dir.as_deref(), &["run", "semantics.py"]);
    assert!(
        run_out.status.success(),
        "run failed: {}",
        String::from_utf8_lossy(&run_out.stderr)
    );
    let built_bin = temp.path.join("semantics-app");
    let build_out = run_cli(
        &temp.path,
        rt_dir.as_deref(),
        &["build", "semantics.py", "-o", "semantics-app"],
    );
    assert!(
        build_out.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&build_out.stderr)
    );
    let app_out = run_built(&built_bin, &temp.path);
    assert!(
        app_out.status.success(),
        "built failed: {}",
        String::from_utf8_lossy(&app_out.stderr)
    );
    assert_eq!(run_out.stdout, app_out.stdout);
    let text = String::from_utf8_lossy(&app_out.stdout);
    assert!(text.contains("with-exit:SystemExit:(5,)"), "{text}");
    assert!(text.contains("finally:exit"), "{text}");
    assert!(text.contains("caught:exit:(5,)"), "{text}");
    assert!(text.contains("caught:builtins.exit:(6,)"), "{text}");
    assert!(text.contains("caught:quit:(7,)"), "{text}");
    assert!(text.contains("caught:exit-none:(None,)"), "{text}");
    assert!(text.contains("caught:exit-str:('stop-msg',)"), "{text}");
}

fn assert_exit_case(
    temp: &TempDir,
    rt_dir: Option<&Path>,
    name: &str,
    source: &str,
    expected_code: i32,
    expected_stdout: &str,
    expected_stderr: &str,
) {
    let script_name = format!("{name}.py");
    let bin_name = format!("{name}-bin");
    let _ = fs::write(temp.path.join(&script_name), source);

    let run_out = run_cli(&temp.path, rt_dir, &["run", &script_name]);
    assert_eq!(
        run_out.status.code(),
        Some(expected_code),
        "run {name}: stderr={}",
        String::from_utf8_lossy(&run_out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run_out.stdout),
        expected_stdout,
        "run {name} stdout"
    );
    assert_eq!(
        String::from_utf8_lossy(&run_out.stderr),
        expected_stderr,
        "run {name} stderr"
    );

    let build_out = run_cli(
        &temp.path,
        rt_dir,
        &["build", &script_name, "-o", &bin_name],
    );
    assert!(
        build_out.status.success(),
        "build {name} failed: {}",
        String::from_utf8_lossy(&build_out.stderr)
    );
    let app_out = run_built(&temp.path.join(&bin_name), &temp.path);
    assert_eq!(
        app_out.status.code(),
        Some(expected_code),
        "built {name}: stderr={}",
        String::from_utf8_lossy(&app_out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&app_out.stdout),
        expected_stdout,
        "built {name} stdout"
    );
    assert_eq!(
        String::from_utf8_lossy(&app_out.stderr),
        expected_stderr,
        "built {name} stderr"
    );
}

#[test]
fn uncaught_exit_runs_atexit_flushes_buffers_and_prints_text_in_run_and_built_modes() {
    let temp = TempDir::new("atexit-and-flush");
    let rt_dir = stage_current_runtime(&temp.path);

    let cases: &[(&str, &str, i32, &str, &str)] = &[
        (
            "exit_int",
            "import atexit, sys\n\
             atexit.register(lambda: sys.stdout.write('atexit-1\\n'))\n\
             atexit.register(lambda: sys.stdout.write('atexit-2\\n'))\n\
             sys.stdout.write('buffered-before-exit\\n')\n\
             exit(5)\n",
            5,
            "buffered-before-exit\natexit-2\natexit-1\n",
            "",
        ),
        (
            "builtins_exit_int",
            "import atexit, builtins, sys\n\
             atexit.register(lambda: sys.stdout.write('atexit-ok\\n'))\n\
             sys.stdout.write('buffered-builtins\\n')\n\
             builtins.exit(7)\n",
            7,
            "buffered-builtins\natexit-ok\n",
            "",
        ),
        (
            "quit_int",
            "import atexit, sys\n\
             atexit.register(lambda: sys.stdout.write('atexit-quit\\n'))\n\
             quit(9)\n",
            9,
            "atexit-quit\n",
            "",
        ),
        (
            "sys_exit_int",
            "import atexit, sys\n\
             atexit.register(lambda: sys.stdout.write('atexit-sys\\n'))\n\
             sys.exit(5)\n",
            5,
            "atexit-sys\n",
            "",
        ),
        (
            "exit_text",
            "import atexit, sys\n\
             atexit.register(lambda: sys.stdout.write('atexit-text\\n'))\n\
             sys.stdout.write('buffered-text')\n\
             exit('text')\n",
            1,
            "buffered-textatexit-text\n",
            "text\n",
        ),
    ];

    for &(name, source, expected_code, expected_stdout, expected_stderr) in cases {
        assert_exit_case(
            &temp,
            rt_dir.as_deref(),
            name,
            source,
            expected_code,
            expected_stdout,
            expected_stderr,
        );
    }
}

fn assert_dir_empty(dir: &Path, label: &str) {
    let leftover: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    assert!(
        leftover.is_empty(),
        "{label} left temporary directories behind on exit(5): {leftover:?}"
    );
}

#[expect(
    clippy::expect_used,
    reason = "Test harness must fail with context if spawning child processes fails"
)]
fn run_cli_with_tmpdir(dir: &Path, rt_dir: Option<&Path>, tmpdir: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kipferl"));
    cmd.args(args)
        .current_dir(dir)
        .env("TMPDIR", tmpdir)
        .env("KIPFERL_CACHE_DIR", dir.join(".cache"))
        .env_remove("PYTHONUNBUFFERED")
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("FORCE_COLOR");
    if let Some(rt) = rt_dir {
        cmd.env("KIPFERL_RUNTIME_DIR", rt);
    }
    cmd.output().expect("spawn kipferl CLI")
}

#[test]
fn exit_still_removes_temp_asset_directory_in_run_and_built_modes() {
    let temp = TempDir::new("asset-cleanup");
    let rt_dir = stage_current_runtime(&temp.path);

    let data_dir = temp.path.join("data");
    let _ = fs::create_dir_all(&data_dir);
    let _ = fs::write(data_dir.join("hello.txt"), "asset-payload\n");
    let _ = fs::write(temp.path.join("helper.py"), "VALUE = 'from-helper'\n");

    let script = temp.path.join("asset_exit.py");
    let _ = fs::write(
        &script,
        r#"
import atexit, os, sys
import helper

asset_root = os.path.dirname(os.path.abspath(__file__))
print("ROOT:" + asset_root)
print("HELPER:" + helper.VALUE)
data_file = os.path.join(asset_root, "data", "hello.txt")
if os.path.exists(data_file):
    print("ASSET:" + open(data_file).read().strip())
atexit.register(lambda: sys.stdout.write("ATEXIT_DONE\n"))
exit(5)
"#,
    );

    // Mode 1: kipferl run (uses `_KipferlResources` temp dir for bundled helper.py)
    let run_tmp = temp.path.join("run-tmp");
    let _ = fs::create_dir_all(&run_tmp);
    let run_out = run_cli_with_tmpdir(
        &temp.path,
        rt_dir.as_deref(),
        &run_tmp,
        &["run", "asset_exit.py"],
    );
    assert_eq!(
        run_out.status.code(),
        Some(5),
        "run stderr: {}",
        String::from_utf8_lossy(&run_out.stderr)
    );
    let run_stdout = String::from_utf8_lossy(&run_out.stdout);
    assert!(run_stdout.contains("HELPER:from-helper"), "{run_stdout}");
    assert!(run_stdout.contains("ATEXIT_DONE"), "{run_stdout}");
    assert_dir_empty(&run_tmp, "kipferl run");

    // Mode 2: built v2 binary with `--asset data` (extracts `TempAssetDir` on launch)
    let build_out = run_cli(
        &temp.path,
        rt_dir.as_deref(),
        &[
            "build",
            "asset_exit.py",
            "--asset",
            "data",
            "-o",
            "asset-exit-app",
        ],
    );
    assert!(
        build_out.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&build_out.stderr)
    );
    let built_tmp = temp.path.join("built-tmp");
    let _ = fs::create_dir_all(&built_tmp);
    let app_out = Command::new(temp.path.join("asset-exit-app"))
        .current_dir(&temp.path)
        .env("TMPDIR", &built_tmp)
        .env_remove("PYTHONUNBUFFERED")
        .output();
    assert!(app_out.is_ok(), "spawn built app failed: {app_out:?}");
    let Ok(app_out) = app_out else {
        return;
    };
    assert_eq!(
        app_out.status.code(),
        Some(5),
        "built stderr: {}",
        String::from_utf8_lossy(&app_out.stderr)
    );
    let app_stdout = String::from_utf8_lossy(&app_out.stdout);
    assert!(app_stdout.contains("HELPER:from-helper"), "{app_stdout}");
    assert!(app_stdout.contains("ASSET:asset-payload"), "{app_stdout}");
    assert!(app_stdout.contains("ATEXIT_DONE"), "{app_stdout}");

    let extracted_root = app_stdout
        .lines()
        .find_map(|line| line.strip_prefix("ROOT:"))
        .map(PathBuf::from);
    assert!(
        extracted_root.is_some(),
        "expected ROOT: line in built app stdout: {app_stdout}"
    );
    if let Some(root) = extracted_root {
        assert!(
            !root.exists(),
            "temporary asset directory {} was not removed on exit(5)",
            root.display()
        );
    }
    assert_dir_empty(&built_tmp, "built app");
}
