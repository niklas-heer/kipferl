//! Imports of missing modules: `build`, `run` and `check` agree on which ones
//! stop a program, and the finished program raises the errors of `CPython`.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

#[expect(
    clippy::unwrap_used,
    reason = "Failure to create this isolated fixture or execute its child process must fail the test immediately"
)]
impl Fixture {
    fn new(files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "kipferl-optional-imports-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let fixture = Self(root.canonicalize().unwrap());
        for (name, content) in files {
            fixture.write(name, content);
        }
        fixture
    }

    fn write(&self, name: &str, content: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn start(&self, program: impl AsRef<Path>, arguments: &[&str], directory: &str) -> Output {
        Command::new(program.as_ref())
            .args(arguments)
            .current_dir(self.0.join(directory))
            .env("KIPFERL_CACHE_DIR", self.0.join("cache"))
            .output()
            .unwrap()
    }

    fn cli(&self, arguments: &[&str]) -> Output {
        self.start(env!("CARGO_BIN_EXE_kipferl"), arguments, ".")
    }

    fn build(&self) -> Output {
        self.cli(&["build", "app.py", "-o", "app"])
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[track_caller]
fn success(output: &Output) -> String {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        text(&output.stdout),
        text(&output.stderr)
    );
    text(&output.stdout)
}

#[track_caller]
fn failure(output: &Output) -> String {
    assert!(!output.status.success(), "{}", text(&output.stdout));
    text(&output.stderr)
}

const SHOW: &str =
    "def show(error):\n    print(type(error).__name__, error.name, error.args, sep='|')\n";

/// Import statements of modules that do not exist, and what `CPython` 3.12
/// says about them.
const FORMS: [(&str, &str, &str); 9] = [
    (
        "import nope",
        "ImportError",
        "nope|(\"No module named 'nope'\",)",
    ),
    (
        "import json, nope as n",
        "ModuleNotFoundError",
        "nope|(\"No module named 'nope'\",)",
    ),
    (
        "import nope.inner",
        "Exception",
        "nope|(\"No module named 'nope'\",)",
    ),
    (
        "from nope import x",
        "(OSError, ImportError)",
        "nope|(\"No module named 'nope'\",)",
    ),
    (
        "from nope.inner import x",
        "BaseException",
        "nope|(\"No module named 'nope'\",)",
    ),
    (
        "import pk.extra",
        "ImportError",
        "pk.extra|(\"No module named 'pk.extra'\",)",
    ),
    (
        "from pk.extra import x",
        "ImportError",
        "pk.extra|(\"No module named 'pk.extra'\",)",
    ),
    (
        "import plain.sub",
        "ImportError",
        "plain.sub|(\"No module named 'plain.sub'; 'plain' is not a package\",)",
    ),
    (
        "import urllib.nope",
        "ImportError",
        "urllib.nope|(\"No module named 'urllib.nope'\",)",
    ),
];

#[test]
fn guarded_imports_raise_what_cpython_raises() {
    let mut source = SHOW.to_owned();
    let mut expected = String::new();
    for (import, handler, error) in FORMS {
        for part in [
            "try:\n    ",
            import,
            "\nexcept ",
            handler,
            " as error:\n    show(error)\n",
        ] {
            source.push_str(part);
        }
        // The package runs before Python notices what is missing in it.
        if import == "import pk.extra" {
            expected.push_str("pk\n");
        }
        for part in ["ModuleNotFoundError|", error, "\n"] {
            expected.push_str(part);
        }
    }
    source.push_str(
        "try:\n    import nope\nexcept:\n    print('bare')\nfrom contextlib import suppress\nwith suppress(ImportError):\n    import nope\n    print('not reached')\ntry:\n    from . import x\nexcept ImportError as error:\n    print(error)\n",
    );
    expected.push_str("bare\nattempted relative import with no known parent package\n");
    let fixture = Fixture::new(&[
        ("app.py", &source),
        ("pk/__init__.py", "print('pk')\n"),
        ("plain.py", ""),
        // Not part of the program, only near the place where it starts.
        ("elsewhere/nope.py", "print('stray file')\n"),
        ("elsewhere/pk/extra.py", "print('stray file')\n"),
        ("elsewhere/urllib/nope.py", "print('stray file')\n"),
    ]);
    assert_eq!(success(&fixture.cli(&["run", "app.py"])), expected);
    let build = fixture.build();
    let report = success(&build);
    let lines: Vec<_> = report
        .lines()
        .filter(|line| line.starts_with("Left out"))
        .collect();
    assert_eq!(
        lines,
        [
            "Left out optional modules that are missing here: nope (app.py:4), nope.inner (app.py:12), pk.extra (app.py:24), plain.sub (app.py:32), urllib.nope (app.py:36), and 1 more"
        ]
    );
    assert_eq!(text(&build.stderr), "");
    success(&fixture.cli(&["check", "app.py"]));
    let app = fixture.start(fixture.0.join("app"), &[], "elsewhere");
    assert_eq!(success(&app), expected);
}

#[test]
fn an_optional_module_that_exists_is_packed() {
    let fixture = Fixture::new(&[
        (
            "app.py",
            "try:\n    import extra\n    from pk import part\nexcept ImportError:\n    extra = None\nprint(extra.VALUE, part.VALUE)\n",
        ),
        ("extra.py", "VALUE = 7\n"),
        ("pk/__init__.py", ""),
        ("pk/part.py", "VALUE = 8\n"),
    ]);
    let report = success(&fixture.build());
    assert!(report.contains("Bundled 3 Python modules"), "{report}");
    assert!(!report.contains("Left out"), "{report}");
    fs::remove_file(fixture.0.join("extra.py")).unwrap();
    fs::remove_dir_all(fixture.0.join("pk")).unwrap();
    let app = fixture.start(fixture.0.join("app"), &[], ".");
    assert_eq!(success(&app), "7 8\n");
}

#[test]
fn imports_for_type_checkers_are_left_out() {
    let fixture = Fixture::new(&[(
        "app.py",
        "from __future__ import annotations\nfrom typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    import pandas\n    from numpy.typing import ArrayLike\ndef mean(values: ArrayLike) -> pandas.Series:\n    return sum(values)\nprint(mean([1, 2]))\n",
    )]);
    assert_eq!(success(&fixture.cli(&["run", "app.py"])), "3\n");
    let build = fixture.build();
    let report = success(&build);
    assert!(
        report.contains(": pandas (app.py:4), numpy.typing (app.py:5)\n"),
        "{report}"
    );
    assert_eq!(text(&build.stderr), "");
    let check = success(&fixture.cli(&["check", "app.py"]));
    assert!(!check.contains("pandas"), "{check}");
    let app = fixture.start(fixture.0.join("app"), &[], ".");
    assert_eq!(success(&app), "3\n");
}

#[test]
fn an_import_that_may_never_run_is_a_warning() {
    let fixture = Fixture::new(&[(
        "app.py",
        "import sys\ntry:\n    import json\nexcept ImportError:\n    import simplejson as json\ndef plot():\n    import matplotlib\nprint(json.dumps([1]))\nif sys.argv[1:]:\n    plot()\n",
    )]);
    let build = fixture.build();
    let report = success(&build);
    assert!(!report.contains("Left out"), "{report}");
    let warning = text(&build.stderr);
    assert!(
        warning.contains(
            "fails if it gets to this import:\n  simplejson (app.py:5)\n  matplotlib (app.py:7)\n"
        ),
        "{warning}"
    );
    // The note after a build does not repeat the warning.
    assert_eq!(warning.matches("matplotlib").count(), 1, "{warning}");
    let check = fixture.cli(&["check", "app.py"]);
    assert!(!check.status.success());
    assert!(text(&check.stdout).contains("app.py:7:12"));
    for (program, start) in [
        (
            Path::new(env!("CARGO_BIN_EXE_kipferl")),
            &["run", "app.py"][..],
        ),
        (&fixture.0.join("app"), &[]),
    ] {
        assert_eq!(success(&fixture.start(program, start, ".")), "[1]\n");
        let arguments = [start, &["plot"]].concat();
        let failed = fixture.start(program, &arguments, ".");
        let trace = failure(&failed);
        assert!(
            trace.ends_with("in plot\n    import matplotlib\nModuleNotFoundError: No module named 'matplotlib'\n"),
            "{trace}"
        );
        assert_eq!(trace.matches("  File ").count(), 2, "{trace}");
    }
}

#[test]
fn a_module_that_the_program_needs_still_stops_the_build() {
    for (source, line, module) in [
        ("import nope\n", 1, "nope"),
        ("from nope import x\n", 1, "nope"),
        ("import json, nope.inner\n", 1, "nope.inner"),
        ("if len('a'):\n    import nope\n", 2, "nope"),
        ("class A:\n    import nope\n", 2, "nope"),
        (
            "try:\n    import nope\nexcept OSError:\n    pass\n",
            2,
            "nope",
        ),
        ("try:\n    import nope\nfinally:\n    pass\n", 2, "nope"),
        (
            "try:\n    import json\nexcept ImportError:\n    pass\nelse:\n    import nope\n",
            6,
            "nope",
        ),
        // The first import is optional, the second one is not.
        (
            "try:\n    import nope\nexcept ImportError:\n    pass\nimport nope\n",
            5,
            "nope",
        ),
    ] {
        let fixture = Fixture::new(&[("app.py", source)]);
        let message = failure(&fixture.build());
        assert!(
            message.contains(&format!("app.py:{line}: unsupported import '{module}'")),
            "{source}{message}"
        );
        assert!(!fixture.0.join("app").exists());
        assert!(
            !fixture.cli(&["check", "app.py"]).status.success(),
            "{source}"
        );
        let trace = failure(&fixture.cli(&["run", "app.py"]));
        assert!(trace.contains("No module named 'nope'"), "{source}{trace}");
    }
}

#[test]
fn a_file_is_needed_as_much_as_its_strongest_import() {
    let optional = "try:\n    import feature\nexcept ImportError as error:\n    print(error)\n";
    let fixture = Fixture::new(&[
        ("app.py", optional),
        ("feature.py", "import helper\n"),
        // These import each other.
        ("helper.py", "import feature\nimport nope\n"),
    ]);
    let expected = "No module named 'nope'\n";
    assert_eq!(success(&fixture.cli(&["run", "app.py"])), expected);
    let report = success(&fixture.build());
    assert!(report.contains(": nope (helper.py:2)\n"), "{report}");
    assert_eq!(
        success(&fixture.start(fixture.0.join("app"), &[], ".")),
        expected
    );
    success(&fixture.cli(&["check", "app.py"]));

    // One import without a handler is enough to need the file.
    fixture.write("app.py", &format!("{optional}import helper\n"));
    let message = failure(&fixture.build());
    assert!(
        message.contains("helper.py:2: unsupported import 'nope'"),
        "{message}"
    );
    assert!(!fixture.cli(&["check", "app.py"]).status.success());
    failure(&fixture.cli(&["run", "app.py"]));
}
