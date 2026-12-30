//! Where programs look for their modules. A built program has its packed
//! modules and the folders that it adds to `sys.path`. It never runs a file
//! from the folder in which somebody starts it.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// `project` has the program, `start` is the current folder, `out` gets the
/// built files, and `bin` is the runtime that single files and wrappers need.
struct Fixture(PathBuf);

#[expect(
    clippy::unwrap_used,
    reason = "Failure to create this isolated fixture or execute its child process must fail the test immediately"
)]
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "kipferl-import-path-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let fixture = Self(root.canonicalize().unwrap());
        for folder in ["project", "start", "out", "bin", "temporary"] {
            fs::create_dir(fixture.0.join(folder)).unwrap();
        }
        let runtime = Path::new(env!("CARGO_BIN_EXE_kipferl")).with_file_name("pocketpy-kipferl");
        assert!(runtime.is_file(), "build kipferl-runtime first");
        let target = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        for name in [
            "pocketpy-kipferl".to_owned(),
            format!("pocketpy-kipferl-{target}"),
            format!("pocketpy-kipferl-core-{target}"),
        ] {
            fs::copy(&runtime, fixture.0.join("bin").join(name)).unwrap();
        }
        fixture
    }

    fn write(&self, name: &str, content: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn start(&self, program: impl AsRef<Path>, arguments: &[&str]) -> Output {
        let bin = self.0.join("bin");
        let search = std::env::join_paths(
            std::iter::once(bin.clone())
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        Command::new(program.as_ref())
            .args(arguments)
            .current_dir(self.0.join("start"))
            .env("PATH", search)
            .env("TMPDIR", self.0.join("temporary"))
            .env("KIPFERL_CACHE_DIR", self.0.join("cache"))
            .env("KIPFERL_RUNTIME_DIR", bin)
            .output()
            .unwrap()
    }

    /// The output of the program in every form that Kipferl offers.
    fn every_form(&self, build_options: &[&str]) -> Vec<(&'static str, String)> {
        let kipferl = env!("CARGO_BIN_EXE_kipferl");
        let script = "../project/app.py";
        let mut results = vec![("run", success(&self.start(kipferl, &["run", script])))];
        for mode in ["universal", "single", "executable"] {
            let output = format!("../out/{mode}");
            let mut arguments = vec!["build", script, "-o", &output, "--mode", mode];
            arguments.extend(build_options);
            success(&self.start(kipferl, &arguments));
            results.push((
                mode,
                success(&self.start(self.0.join("out").join(mode), &[])),
            ));
        }
        results
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[track_caller]
fn success(output: &Output) -> String {
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "stdout:\n{text}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    text
}

const STRAY: &str = "print('a stray file ran:', __file__)\n";

const ATTEMPT: &str = "
import os
import sys

def attempt(name):
    try:
        module = __import__(name, None, None, ['WHERE'])
        print(name, module.WHERE)
    except ImportError as error:
        print(type(error).__name__, error)
";

#[test]
fn a_program_without_modules_never_runs_a_file_from_the_current_folder() {
    let fixture = Fixture::new();
    let program = format!(
        "{ATTEMPT}
try:
    import optional
except ImportError as error:
    print(type(error).__name__, error)
for name in ('stray', 'folder', 'folder.inner', 'json.stray', 'folder/inner'):
    attempt(name)
print(len(sys.path))
"
    );
    fixture.write("project/app.py", &program);
    // Next to the script, too: `build` cannot see names chosen at run time, so
    // `run` does not find them either.
    for folder in ["start", "out", "project"] {
        for name in [
            "stray.py",
            "folder/__init__.py",
            "folder/inner.py",
            "json/stray.py",
        ] {
            fixture.write(&format!("{folder}/{name}"), STRAY);
        }
    }
    fixture.write("start/optional.py", STRAY);
    fixture.write("out/optional.py", STRAY);
    let expected = "\
ModuleNotFoundError No module named 'optional'
ModuleNotFoundError No module named 'stray'
ModuleNotFoundError No module named 'folder'
ModuleNotFoundError No module named 'folder'
ModuleNotFoundError No module named 'json.stray'; 'json' is not a package
ModuleNotFoundError No module named 'folder/inner'
1
";
    for (form, output) in fixture.every_form(&[]) {
        assert_eq!(output, expected, "{form}");
    }
}

#[test]
fn packed_modules_win_and_added_folders_work() {
    let fixture = Fixture::new();
    let program = format!(
        "{ATTEMPT}
import pack.inner
import source.deep
from pack import inner
print(pack.WHERE, inner.WHERE, source.deep.WHERE)
for name in ('stray', 'pack.stray', 'source.stray', 'extra'):
    attempt(name)
try:
    from pack import absent
except ImportError as error:
    print(type(error).__name__, error)
sys.path.insert(0, os.path.abspath('added'))
sys.path.append('./relative')
for name in ('extra', 'extra.more', 'last', 'late', 'pack.stray', 'pack.late', 'stray'):
    attempt(name)
print(sorted(os.listdir('.')))
"
    );
    fixture.write("project/app.py", &program);
    fixture.write("project/pack/__init__.py", "WHERE = 'packed'\n");
    fixture.write(
        "project/pack/inner.py",
        "WHERE = 'packed inner'\ndef later():\n    import late\n",
    );
    fixture.write("project/pack.py", STRAY);
    fixture.write("project/late.py", "WHERE = 'packed late'\n");
    fixture.write("project/source/__init__.py", "from . import deep\n");
    fixture.write("project/source/deep.py", "WHERE = 'packed deep'\n");
    for name in [
        "pack/__init__.py",
        "pack/inner.py",
        "pack/stray.py",
        "source/stray.py",
        "stray.py",
        "late.py",
        "extra.py",
        "__kipferl_bundle_runtime.py",
    ] {
        fixture.write(&format!("start/{name}"), STRAY);
        fixture.write(&format!("out/{name}"), STRAY);
    }
    for name in [
        "pack/__init__.py",
        "pack/stray.py",
        "pack/late.py",
        "late.py",
    ] {
        fixture.write(&format!("start/added/{name}"), STRAY);
    }
    fixture.write("start/added/extra/__init__.py", "WHERE = 'added'\n");
    fixture.write("start/added/extra/more.py", "WHERE = 'added more'\n");
    fixture.write("start/relative/extra.py", STRAY);
    fixture.write("start/relative/last.py", "WHERE = 'relative'\n");
    let expected = "\
packed packed inner packed deep
ModuleNotFoundError No module named 'stray'
ModuleNotFoundError No module named 'pack.stray'
ModuleNotFoundError No module named 'source.stray'
ModuleNotFoundError No module named 'extra'
ImportError cannot import name 'absent' from 'pack'
extra added
extra.more added more
last relative
late packed late
ModuleNotFoundError No module named 'pack.stray'
ModuleNotFoundError No module named 'pack.late'
ModuleNotFoundError No module named 'stray'
['__kipferl_bundle_runtime.py', 'added', 'extra.py', 'late.py', 'pack', 'relative', 'source', 'stray.py']
";
    for (form, output) in fixture.every_form(&[]) {
        assert_eq!(output, expected, "{form}");
    }
}

#[test]
fn a_program_with_assets_never_runs_a_file_from_the_current_folder() {
    let fixture = Fixture::new();
    let program = format!(
        "{ATTEMPT}
folder = os.path.dirname(os.path.abspath(__file__))
print(sys.path[0] == folder, open(os.path.join(folder, 'data', 'text.txt')).read())
attempt('stray')
attempt('plugin')
sys.path.append(os.path.join(folder, 'data'))
attempt('plugin')
"
    );
    fixture.write("project/app.py", &program);
    fixture.write("project/data/text.txt", "asset");
    fixture.write("project/data/plugin.py", "WHERE = 'asset'\n");
    fixture.write("start/stray.py", STRAY);
    fixture.write("start/plugin.py", STRAY);
    let expected = "\
True asset
ModuleNotFoundError No module named 'stray'
ModuleNotFoundError No module named 'plugin'
plugin asset
";
    for (form, output) in fixture.every_form(&["--asset", "data"]) {
        assert_eq!(output, expected, "{form}");
    }
}
