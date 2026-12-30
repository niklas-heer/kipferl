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
        self.start_in("start", program, arguments)
    }

    fn start_in(&self, folder: &str, program: impl AsRef<Path>, arguments: &[&str]) -> Output {
        let bin = self.0.join("bin");
        let search = std::env::join_paths(
            std::iter::once(bin.clone())
                .chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())),
        )
        .unwrap();
        Command::new(program.as_ref())
            .args(arguments)
            .current_dir(self.0.join(folder))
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
fn packed_modules_win_over_the_current_folder_and_later_folders() {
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
    # the file of the package follows, and every form has another one
    print(type(error).__name__, str(error).partition(' (')[0])
sys.path.append(os.path.abspath('added'))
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

#[test]
fn files_of_a_built_app_are_next_to_the_executable() {
    let fixture = Fixture::new();
    let program = format!(
        "{ATTEMPT}
import pack.inner
print(__file__)
print(pack.__file__, pack.__path__)
print(pack.inner.__file__)
print(sys.path)
if len(sys.argv) > 1:
    os.chdir(sys.argv[1])
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.dirname(os.path.abspath(pack.__file__)))
sys.path.insert(0, '')
attempt('stray')
attempt('pack')
pack.inner.fail()
"
    );
    fixture.write("project/src/app.py", &program);
    fixture.write("project/kipferl.json", "{\"name\": \"demo\"}\n");
    fixture.write("project/src/pack/__init__.py", "WHERE = 'packed'\n");
    fixture.write(
        "project/src/pack/inner.py",
        "def fail():\n    raise ValueError('expected')\n",
    );
    for folder in ["start", "links", "out"] {
        // `''` is the current folder, which this program adds itself.
        fixture.write(&format!("{folder}/stray.py"), "WHERE = 'here'\n");
        fixture.write(&format!("{folder}/pack/__init__.py"), STRAY);
    }
    let kipferl = env!("CARGO_BIN_EXE_kipferl");
    let script = "project/src/app.py";
    success(&fixture.start_in(".", kipferl, &["build", script, "-o", "out/app"]));

    let bytes = fs::read(fixture.0.join("out/app")).unwrap();
    let root = fixture.0.to_str().unwrap();
    assert!(
        !bytes
            .windows(root.len())
            .any(|window| window == root.as_bytes()),
        "the app contains a path of the build machine"
    );

    std::os::unix::fs::symlink("../out/app", fixture.0.join("links/tool")).unwrap();
    std::os::unix::fs::symlink("../links/tool", fixture.0.join("bin/tool")).unwrap();
    let expected = format!(
        "\
{root}/out/src/app.py
{root}/out/src/pack/__init__.py ['{root}/out/src/pack']
{root}/out/src/pack/inner.py
['{root}/out/src']
stray here
pack packed
"
    );
    for (folder, program, arguments) in [
        ("start", "../out/app", &[][..]),
        ("out", "./app", &[]),
        ("start", "../links/tool", &[]),
        ("links", "./tool", &["../start"]),
        ("start", "tool", &[]),
        ("links", "tool", &["../start"]),
    ] {
        let output = fixture.start_in(folder, program, arguments);
        let place = format!("{program} {arguments:?} in {folder}");
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            expected,
            "{place}: {errors}"
        );
        assert!(
            errors.contains("File \"src/app.py\"") && errors.contains("File \"src/pack/inner.py\""),
            "{place}: {errors}"
        );
        assert!(!errors.contains(root), "{place}: {errors}");
    }
}

#[test]
fn a_single_file_names_its_folder_and_the_runtime_that_it_needs() {
    let fixture = Fixture::new();
    fixture.write(
        "project/app.py",
        "import os, sys\nprint(__file__, sys.path)\nsys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))\ntry:\n    __import__('stray')\nexcept ImportError as error:\n    print(error)\n",
    );
    fixture.write("start/stray.py", STRAY);
    let kipferl = env!("CARGO_BIN_EXE_kipferl");
    let script = "../project/app.py";
    let root = fixture.0.display();
    for (name, assets) in [("plain", &[][..]), ("assets", &["--asset", "text.txt"])] {
        fixture.write("project/text.txt", "asset");
        let output = format!("../out/{name}");
        let mut arguments = vec!["build", script, "-o", &output, "--mode", "single"];
        arguments.extend(assets);
        success(&fixture.start(kipferl, &arguments));
        let text = success(&fixture.start(fixture.0.join("out").join(name), &[]));
        assert!(text.ends_with("\nNo module named 'stray'\n"), "{text}");
        if name == "plain" {
            assert!(
                text.starts_with(&format!("{root}/out/app.py ['{root}/out']\n")),
                "{text}"
            );
        }

        let old = fixture.start(
            fixture.0.join("bin/pocketpy-kipferl"),
            &[
                "-c",
                "import sys\ndel sys._kipferl_packed_program\nexec(open(sys.argv[1]).read())",
                &output,
            ],
        );
        assert_eq!(old.status.code(), Some(1));
        assert_eq!(String::from_utf8_lossy(&old.stdout), "");
        assert_eq!(
            String::from_utf8_lossy(&old.stderr),
            format!(
                "Error: this file needs the pocketpy-kipferl runtime of Kipferl {} or newer\n",
                env!("CARGO_PKG_VERSION")
            )
        );
    }
}

#[test]
fn a_module_that_the_build_left_out_loads_from_an_added_folder() {
    let fixture = Fixture::new();
    let program = "
import sys
try:
    import optional_thing
except ImportError as error:
    print(type(error).__name__, error, error.name)
sys.path.insert(0, 'plugins')
try:
    import optional_thing
    print(optional_thing.WHERE)
except ImportError as error:
    print(type(error).__name__, error, error.name)
";
    fixture.write("project/app.py", program);
    fixture.write("start/optional_thing.py", STRAY);
    fixture.write("start/plugins/optional_thing.py", "WHERE = 'plugins'\n");
    let expected = "\
ModuleNotFoundError No module named 'optional_thing' optional_thing
plugins
";
    for (form, output) in fixture.every_form(&[]) {
        assert_eq!(output, expected, "{form}");
    }
}

#[test]
fn packed_modules_have_the_place_of_the_program_in_the_path() {
    let fixture = Fixture::new();
    let program = format!(
        "{ATTEMPT}
def names():
    import both, before, after, alone, current, damaged, later, pack.inner, pack.part, other.packed

own = sys.path[0]
sys.path[:] = ['plugins', own]
for name in ('both', 'later', 'other', 'other.packed', 'other.inner'):
    attempt(name)
sys.path[:] = [own, 'plugins']
attempt('after')
sys.path[:] = [own, 'plugins', own]
attempt('before')
sys.path[:] = ['plugins']
attempt('alone')
attempt('pack')
sys.path[:] = ['', own]
attempt('current')
sys.path[:] = ['plugins\\0', 5, None, own]
attempt('damaged')
sys.modules['pack'].__path__.insert(0, os.path.abspath('parts'))
for name in ('pack.part', 'pack.inner', 'pack.only'):
    attempt(name)
"
    );
    fixture.write("project/app.py", &program);
    for name in [
        "both",
        "before",
        "after",
        "alone",
        "current",
        "damaged",
        "later",
        "pack/__init__",
        "pack/inner",
        "pack/part",
        "other/__init__",
        "other/packed",
    ] {
        fixture.write(
            &format!("project/{name}.py"),
            &format!("WHERE = 'packed {name}'\n"),
        );
    }
    // This `other` hides the whole package of the program.
    for name in [
        "current",
        "parts/only",
        "parts/part",
        "plugins/after",
        "plugins/alone",
        "plugins/before",
        "plugins/both",
        "plugins/damaged",
        "plugins/other/__init__",
        "plugins/other/inner",
    ] {
        fixture.write(
            &format!("start/{name}.py"),
            &format!("WHERE = 'added {name}'\n"),
        );
    }
    fixture.write("start/pack/__init__.py", STRAY);
    fixture.write("start/both.py", STRAY);
    let expected = "\
both added plugins/both
later packed later
other added plugins/other/__init__
ModuleNotFoundError No module named 'other.packed'
other.inner added plugins/other/inner
after packed after
before packed before
alone added plugins/alone
pack packed pack/__init__
current added current
damaged packed damaged
pack.part added parts/part
pack.inner packed pack/inner
pack.only added parts/only
";
    for (form, output) in fixture.every_form(&[]) {
        assert_eq!(output, expected, "{form}");
    }
}

#[test]
fn sys_modules_decides_about_packed_modules() {
    let fixture = Fixture::new();
    fixture.write("project/helper.py", "print('helper loads')\nVALUE = 1\n");
    fixture.write("project/tools/__init__.py", "");
    fixture.write("project/tools/part.py", "print('part loads')\nVALUE = 2\n");
    fixture.write(
        "project/app.py",
        "import sys
import helper
import tools.part

first = helper
del sys.modules['helper']
import helper
print(helper is first, helper.VALUE)

sys.modules['helper'] = None
try:
    import helper
except ModuleNotFoundError as error:
    print(error)

class Fake:
    VALUE = 'fake'

sys.modules['helper'] = Fake
import helper
print(helper is Fake)
sys.modules['tools.part'] = Fake
from tools.part import VALUE
print(VALUE)
del sys.modules['tools.part']
from tools.part import VALUE
print(VALUE)
",
    );
    let expected = "helper loads\npart loads\nhelper loads\nFalse 1\n\
                    import of helper halted; None in sys.modules\n\
                    True\nfake\npart loads\n2\n";
    for (form, output) in fixture.every_form(&[]) {
        assert_eq!(output, expected, "{form}");
    }
}
