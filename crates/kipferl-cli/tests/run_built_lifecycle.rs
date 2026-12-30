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
            "kipferl-astra-review-{}-{id}-{label}",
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
        "expected pocketpy-kipferl next to kipferl at {}; build kipferl-runtime first",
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
fn run_cli(
    cwd: &Path,
    cache_dir: &Path,
    rt_dir: &Path,
    tmpdir: Option<&Path>,
    args: &[&str],
) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kipferl"));
    cmd.args(args)
        .current_dir(cwd)
        .env("KIPFERL_CACHE_DIR", cache_dir)
        .env("KIPFERL_RUNTIME_DIR", rt_dir)
        .env_remove("PYTHONUNBUFFERED")
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("FORCE_COLOR");
    if let Some(tmp) = tmpdir {
        cmd.env("TMPDIR", tmp);
    }
    cmd.output().expect("spawn kipferl CLI")
}

#[expect(
    clippy::expect_used,
    reason = "Binary invocation in test must succeed to spawn"
)]
fn run_bin(bin: &Path, cwd: &Path, tmpdir: Option<&Path>, args: &[&str]) -> Output {
    let mut cmd = Command::new(bin);
    cmd.args(args)
        .current_dir(cwd)
        .env_remove("PYTHONUNBUFFERED");
    if let Some(tmp) = tmpdir {
        cmd.env("TMPDIR", tmp);
    }
    cmd.output().expect("spawn binary")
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
        "{label} left temporary directories behind: {leftover:?}"
    );
}

#[expect(
    clippy::too_many_lines,
    reason = "Integration test exercises run, built without assets, and built with assets side by side"
)]
#[test]
fn finding_4_atexit_keeps_bundled_modules_assets_and_cwd_in_run_and_built() {
    let temp = TempDir::new("finding4");
    let (_, rt_dir) = stage_current_runtime(&temp.path);
    let cache_dir = temp.path.join(".cache");
    let proj = temp.path.join("proj");
    let other = temp.path.join("other");
    let moved = temp.path.join("moved");
    let _ = fs::create_dir_all(&proj);
    let _ = fs::create_dir_all(&other);
    let _ = fs::create_dir_all(&moved);

    let _ = fs::write(proj.join("late.py"), "VALUE = 'from-late'\n");
    let _ = fs::write(proj.join("data.txt"), "asset-body\n");
    let _ = fs::write(
        proj.join("app.py"),
        r#"
import atexit, os, sys
from pathlib import Path

expect_asset = "--with-asset" in sys.argv
target_dir = sys.argv[1]

def bye():
    import late
    print("ATEXIT_CWD", os.path.realpath(os.getcwd()))
    print("ATEXIT_LATE", late.VALUE)
    if expect_asset:
        print("ATEXIT_ASSET", Path(__file__).with_name("data.txt").read_text().strip())

atexit.register(bye)
print("MAIN_CWD", os.path.realpath(os.getcwd()))
os.chdir(target_dir)
if "--exit-code" in sys.argv:
    sys.exit(5)
"#,
    );

    let other_real = fs::canonicalize(&other).unwrap_or_else(|_| other.clone());
    let moved_real = fs::canonicalize(&moved).unwrap_or_else(|_| moved.clone());
    let moved_str = moved_real.to_string_lossy().into_owned();
    let app_script = proj.join("app.py");
    let app_script_str = app_script.to_string_lossy().into_owned();

    // Build without assets and with assets
    let no_asset_bin = temp.path.join("app-no-asset");
    let build_no_asset = run_cli(
        &proj,
        &cache_dir,
        &rt_dir,
        None,
        &["build", "app.py", "-o", &no_asset_bin.to_string_lossy()],
    );
    assert!(
        build_no_asset.status.success(),
        "build without assets failed: {}",
        String::from_utf8_lossy(&build_no_asset.stderr)
    );

    let with_asset_bin = temp.path.join("app-with-asset");
    let build_with_asset = run_cli(
        &proj,
        &cache_dir,
        &rt_dir,
        None,
        &[
            "build",
            "app.py",
            "--asset",
            "data.txt",
            "-o",
            &with_asset_bin.to_string_lossy(),
        ],
    );
    assert!(
        build_with_asset.status.success(),
        "build with assets failed: {}",
        String::from_utf8_lossy(&build_with_asset.stderr)
    );

    let expected_no_asset = format!(
        "MAIN_CWD {}\nATEXIT_CWD {}\nATEXIT_LATE from-late\n",
        other_real.display(),
        moved_real.display()
    );
    let expected_with_asset = format!(
        "MAIN_CWD {}\nATEXIT_CWD {}\nATEXIT_LATE from-late\nATEXIT_ASSET asset-body\n",
        other_real.display(),
        moved_real.display()
    );

    // 1. kipferl run from another directory (normal exit and sys.exit(5), with and without asset read)
    for (extra, expected_rc, expected_out) in [
        (vec![moved_str.as_str()], 0, &expected_no_asset),
        (
            vec![moved_str.as_str(), "--with-asset"],
            0,
            &expected_with_asset,
        ),
        (
            vec![moved_str.as_str(), "--with-asset", "--exit-code"],
            5,
            &expected_with_asset,
        ),
    ] {
        let mut args = vec!["run", app_script_str.as_str()];
        args.extend(extra);
        let out = run_cli(&other, &cache_dir, &rt_dir, None, &args);
        assert_eq!(
            out.status.code(),
            Some(expected_rc),
            "kipferl run {:?} stderr: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            *expected_out,
            "kipferl run {:?} stdout (stderr={})",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    }

    // 2. Built app WITHOUT assets, run from another directory
    for (args, expected_rc) in [
        (vec![moved_str.as_str()], 0),
        (vec![moved_str.as_str(), "--exit-code"], 5),
    ] {
        let out = run_bin(&no_asset_bin, &other, None, &args);
        assert_eq!(
            out.status.code(),
            Some(expected_rc),
            "built no-asset {:?} stderr: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), expected_no_asset);
        assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    }

    // 3. Built app WITH assets, run from another directory (temp dir must stay alive for atexit and vanish after)
    let built_tmp = temp.path.join("built-tmp");
    let _ = fs::create_dir_all(&built_tmp);
    for (args, expected_rc) in [
        (vec![moved_str.as_str(), "--with-asset"], 0),
        (vec![moved_str.as_str(), "--with-asset", "--exit-code"], 5),
    ] {
        let out = run_bin(&with_asset_bin, &other, Some(&built_tmp), &args);
        assert_eq!(
            out.status.code(),
            Some(expected_rc),
            "built with-asset {:?} stderr: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), expected_with_asset);
        assert_eq!(String::from_utf8_lossy(&out.stderr), "");
        assert_dir_empty(&built_tmp, "built app with assets");
    }
}

#[test]
fn finding_5_system_exit_uses_code_attribute_in_raw_run_and_built() {
    let temp = TempDir::new("finding5");
    let (runtime_bin, rt_dir) = stage_current_runtime(&temp.path);
    let cache_dir = temp.path.join(".cache");

    let cases: &[(&str, &str, i32, &str)] = &[
        (
            "tuple_zero_msg",
            "raise SystemExit(0, 'failed')\n",
            1,
            "(0, 'failed')\n",
        ),
        ("tuple_two_ints", "raise SystemExit(1, 2)\n", 1, "(1, 2)\n"),
        ("empty_tuple", "raise SystemExit(())\n", 1, "()\n"),
        ("none_arg", "raise SystemExit(None)\n", 0, ""),
        ("no_args", "raise SystemExit()\n", 0, ""),
        ("bool_true", "raise SystemExit(True)\n", 1, ""),
        ("bool_false", "raise SystemExit(False)\n", 0, ""),
        (
            "subclass_int_code",
            "class E(SystemExit):\n    code = 7\nraise E(0)\n",
            7,
            "",
        ),
        (
            "subclass_str_code",
            "class E(SystemExit):\n    code = 'sub'\nraise E(0)\n",
            1,
            "sub\n",
        ),
    ];

    for &(name, source, expected_rc, expected_stderr) in cases {
        let script_name = format!("{name}.py");
        let bin_name = format!("{name}-bin");
        let script_path = temp.path.join(&script_name);
        let _ = fs::write(&script_path, source);

        let raw_out = run_bin(&runtime_bin, &temp.path, None, &[&script_name]);
        assert_eq!(
            raw_out.status.code(),
            Some(expected_rc),
            "raw {name}: stderr={}",
            String::from_utf8_lossy(&raw_out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&raw_out.stderr),
            expected_stderr,
            "raw {name} stderr"
        );

        let run_out = run_cli(
            &temp.path,
            &cache_dir,
            &rt_dir,
            None,
            &["run", &script_name],
        );
        assert_eq!(
            run_out.status.code(),
            Some(expected_rc),
            "run {name}: stderr={}",
            String::from_utf8_lossy(&run_out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run_out.stderr),
            expected_stderr,
            "run {name} stderr"
        );

        let build_out = run_cli(
            &temp.path,
            &cache_dir,
            &rt_dir,
            None,
            &["build", &script_name, "-o", &bin_name],
        );
        assert!(
            build_out.status.success(),
            "build {name} failed: {}",
            String::from_utf8_lossy(&build_out.stderr)
        );
        let app_out = run_bin(&temp.path.join(&bin_name), &temp.path, None, &[]);
        assert_eq!(
            app_out.status.code(),
            Some(expected_rc),
            "built {name}: stderr={}",
            String::from_utf8_lossy(&app_out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&app_out.stderr),
            expected_stderr,
            "built {name} stderr"
        );
    }
}

#[test]
fn finding_10_relative_tmpdir_with_chdir_preserves_assets_and_cleans_up() {
    let temp = TempDir::new("finding10");
    let (_, rt_dir) = stage_current_runtime(&temp.path);
    let cache_dir = temp.path.join(".cache");
    let proj = temp.path.join("proj");
    let out_dir = temp.path.join("out");
    let rel_tmp = out_dir.join("temp");
    let _ = fs::create_dir_all(&proj);
    let _ = fs::create_dir_all(&rel_tmp);

    let _ = fs::write(proj.join("data.txt"), "secret\n");
    let _ = fs::write(
        proj.join("app.py"),
        r#"
import atexit, os, sys
from pathlib import Path

def bye():
    print("ATEXIT", Path(__file__).with_name("data.txt").read_text().strip())

atexit.register(bye)
os.chdir("..")
print("MAIN", Path(__file__).with_name("data.txt").read_text().strip())
if "--exit" in sys.argv:
    sys.exit(3)
"#,
    );

    let built_bin = out_dir.join("app-bin");
    let build = run_cli(
        &proj,
        &cache_dir,
        &rt_dir,
        None,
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

    for (args, expected_rc) in [(&[][..], 0), (&["--exit"][..], 3)] {
        let out = run_bin(&built_bin, &out_dir, Some(Path::new("temp")), args);
        assert_eq!(
            out.status.code(),
            Some(expected_rc),
            "built relative TMPDIR stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "MAIN secret\nATEXIT secret\n"
        );
        assert_eq!(String::from_utf8_lossy(&out.stderr), "");
        assert_dir_empty(&rel_tmp, "built app with relative TMPDIR");
    }

    // Also test kipferl run with relative TMPDIR + chdir
    let run_out = run_cli(
        &out_dir,
        &cache_dir,
        &rt_dir,
        Some(Path::new("temp")),
        &["run", &proj.join("app.py").to_string_lossy()],
    );
    assert!(
        run_out.status.success(),
        "run relative TMPDIR stderr: {}",
        String::from_utf8_lossy(&run_out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run_out.stdout),
        "MAIN secret\nATEXIT secret\n"
    );
    assert_dir_empty(&rel_tmp, "kipferl run with relative TMPDIR");
}

#[expect(
    clippy::too_many_lines,
    reason = "Integration test verifies __file__, __path__, and tracebacks across run, built without assets, and built with assets"
)]
#[test]
fn finding_13_subfolder_bundled_module_keeps_folder_in_file_and_traceback() {
    let temp = TempDir::new("finding13");
    let (_, rt_dir) = stage_current_runtime(&temp.path);
    let cache_dir = temp.path.join(".cache");
    let proj = temp.path.join("proj");
    let src = proj.join("src");
    let pkg = src.join("pkg");
    let other = temp.path.join("other");
    let _ = fs::create_dir_all(&pkg);
    let _ = fs::create_dir_all(&other);

    let _ = fs::write(
        proj.join("kipferl.json"),
        "{\"name\":\"demo\",\"entry\":\"src/app.py\"}\n",
    );
    let _ = fs::write(proj.join("data.txt"), "hello\n");
    let _ = fs::write(
        src.join("app.py"),
        "import one\nimport pkg.sub\nprint('PKG_FILE', pkg.__file__)\nprint('PKG_PATH', pkg.__path__[0])\nprint('SUB_FILE', pkg.sub.__file__)\none.boom()\n",
    );
    let _ = fs::write(
        src.join("one.py"),
        "print('FILE', __file__)\ndef boom():\n    raise ValueError('oops')\n",
    );
    let _ = fs::write(pkg.join("__init__.py"), "KIND = 'pkg'\n");
    let _ = fs::write(pkg.join("sub.py"), "VAL = 42\n");

    let no_asset_bin = temp.path.join("app-no-asset");
    let with_asset_bin = temp.path.join("app-with-asset");

    let b1 = run_cli(
        &proj,
        &cache_dir,
        &rt_dir,
        None,
        &["build", "src/app.py", "-o", &no_asset_bin.to_string_lossy()],
    );
    assert!(
        b1.status.success(),
        "build without assets failed: {}",
        String::from_utf8_lossy(&b1.stderr)
    );

    let b2 = run_cli(
        &proj,
        &cache_dir,
        &rt_dir,
        None,
        &[
            "build",
            "src/app.py",
            "--asset",
            "data.txt",
            "-o",
            &with_asset_bin.to_string_lossy(),
        ],
    );
    assert!(
        b2.status.success(),
        "build with assets failed: {}",
        String::from_utf8_lossy(&b2.stderr)
    );

    // 1. Built without assets (from another directory)
    let out_no_asset = run_bin(&no_asset_bin, &other, None, &[]);
    assert_eq!(out_no_asset.status.code(), Some(1));
    let stdout_no_asset = String::from_utf8_lossy(&out_no_asset.stdout);
    let stderr_no_asset = String::from_utf8_lossy(&out_no_asset.stderr);
    let folder = fs::canonicalize(no_asset_bin.parent().expect("folder of the app"))
        .expect("resolve the folder of the app");
    let folder = folder.display();
    assert!(
        stdout_no_asset.contains(&format!("FILE {folder}/src/one.py\n")),
        "built without assets lost subfolder in __file__: {stdout_no_asset}"
    );
    assert!(
        stdout_no_asset.contains(&format!("PKG_FILE {folder}/src/pkg/__init__.py\n")),
        "built without assets lost subfolder in pkg.__file__: {stdout_no_asset}"
    );
    assert!(
        stdout_no_asset.contains(&format!("PKG_PATH {folder}/src/pkg\n")),
        "built without assets lost subfolder in pkg.__path__: {stdout_no_asset}"
    );
    assert!(
        stdout_no_asset.contains(&format!("SUB_FILE {folder}/src/pkg/sub.py\n")),
        "built without assets lost subfolder in pkg.sub.__file__: {stdout_no_asset}"
    );
    assert!(
        stderr_no_asset.contains("File \"src/one.py\", line 3, in boom"),
        "built without assets lost subfolder in traceback: {stderr_no_asset}"
    );
    assert!(
        stderr_no_asset.contains("raise ValueError('oops')"),
        "built without assets lost source line in traceback: {stderr_no_asset}"
    );

    // 2. Built with assets (from another directory)
    let out_with_asset = run_bin(&with_asset_bin, &other, None, &[]);
    assert_eq!(out_with_asset.status.code(), Some(1));
    let stdout_with_asset = String::from_utf8_lossy(&out_with_asset.stdout);
    let stderr_with_asset = String::from_utf8_lossy(&out_with_asset.stderr);
    assert!(
        stdout_with_asset
            .lines()
            .any(|line| line.starts_with("FILE ") && line.ends_with("/src/one.py")),
        "built with assets wrong __file__: {stdout_with_asset}"
    );
    assert!(
        stdout_with_asset
            .lines()
            .any(|line| line.starts_with("PKG_FILE ") && line.ends_with("/src/pkg/__init__.py")),
        "built with assets wrong pkg.__file__: {stdout_with_asset}"
    );
    assert!(
        stderr_with_asset.contains("File \"src/one.py\", line 3, in boom"),
        "built with assets lost subfolder in traceback: {stderr_with_asset}"
    );
    assert!(
        stderr_with_asset.contains("raise ValueError('oops')"),
        "built with assets lost source line in traceback: {stderr_with_asset}"
    );

    // 3. kipferl run (from another directory)
    let out_run = run_cli(
        &other,
        &cache_dir,
        &rt_dir,
        None,
        &["run", &src.join("app.py").to_string_lossy()],
    );
    assert_eq!(out_run.status.code(), Some(1));
    let stdout_run = String::from_utf8_lossy(&out_run.stdout);
    let stderr_run = String::from_utf8_lossy(&out_run.stderr);
    let src_real = fs::canonicalize(&src).unwrap_or_else(|_| src.clone());
    let expected_one = src_real.join("one.py");
    let expected_pkg = src_real.join("pkg/__init__.py");
    assert!(
        stdout_run.contains(&format!("FILE {}\n", expected_one.display())),
        "kipferl run wrong __file__: {stdout_run}"
    );
    assert!(
        stdout_run.contains(&format!("PKG_FILE {}\n", expected_pkg.display())),
        "kipferl run wrong pkg.__file__: {stdout_run}"
    );
    assert!(
        stderr_run.contains(&format!(
            "File \"{}\", line 3, in boom",
            expected_one.display()
        )),
        "kipferl run wrong traceback: {stderr_run}"
    );
    assert!(
        stderr_run.contains("raise ValueError('oops')"),
        "kipferl run lost source line in traceback: {stderr_run}"
    );
}
