//! `kipferl check` as people and coding agents use it.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use serde_json::Value;

static NEXT: AtomicU64 = AtomicU64::new(0);
/// A small status file, so that these tests do not depend on real gaps.
const STATUS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/conformance-status.json"
);

struct Fixture(PathBuf);

#[expect(
    clippy::unwrap_used,
    reason = "Failure to create this isolated fixture or execute its child process must fail the test immediately"
)]
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "kipferl-check-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    fn write(&self, name: &str, source: &str) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, source).unwrap();
    }

    /// The check with the data of this version, as people run it.
    fn plain(&self, directory: &str, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kipferl"))
            .current_dir(self.0.join(directory))
            .env("KIPFERL_CACHE_DIR", self.0.join(".cache"))
            .env_remove("CLICOLOR_FORCE")
            .env_remove("FORCE_COLOR")
            .arg("check")
            .args(arguments)
            .output()
            .unwrap()
    }

    fn check_in(&self, directory: &str, arguments: &[&str]) -> Output {
        self.plain(directory, &[&["--status", STATUS], arguments].concat())
    }

    fn check(&self, arguments: &[&str]) -> Output {
        self.check_in("", arguments)
    }

    fn json(&self, arguments: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend(arguments);
        serde_json::from_slice(&self.check(&all).stdout).unwrap()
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

#[test]
fn text_lists_everything_at_once_with_places_and_replacements() {
    let fixture = Fixture::new();
    fixture.write(
        "app.py",
        "import subprocess\nimport requests\nimport asyncio\n\nsubprocess.run(['ls'], text=True)\nsubprocess.run(['ls'], text=True)\n\nimport os.path\nos.path.basename('a')\nos.path.basename('b')\n",
    );
    let output = fixture.check(&["app.py"]);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    assert_eq!(
        text(&output.stdout),
        "\
app.py:2:8 unsupported The module requests is not part of Kipferl and not a file of this program.
    Use http.client.
app.py:3:8 unsupported Kipferl does not support the module asyncio yet.
    Run the steps one after another, or start programs with subprocess.Popen.
app.py:5:24 unsupported Kipferl's subprocess.run does not accept the argument text.
    Also on line 6

Known differences from Python:
  app.py:9 os.path.basename: rejects a Path.
    Also on line 10

✗ 1 file: 4 unsupported
  1 known difference from Python listed above
"
    );
}

const RARE: &str = r#"{"schema": 1, "python": "3.12",
    "causes": {"cut": {"about": "a long text is cut", "when": "a text has over 99 letters", "names": {
        "os.getcwd": ["odd"], "os.getpid": ["odd"]}}},
    "symbols": {
        "os": {"kind": "module", "status": "verified"},
        "os.fork": {"kind": "function", "status": "missing"},
        "os.getcwd": {"kind": "function", "status": "different", "reasons": ["odd"]},
        "os.getpid": {"kind": "function", "status": "different", "reasons": ["odd"]},
        "os.a": {"kind": "function", "status": "untested"},
        "os.b": {"kind": "function", "status": "untested"},
        "os.c": {"kind": "function", "status": "untested"},
        "os.d": {"kind": "function", "status": "untested"}}}"#;

#[test]
fn what_matters_rarely_is_counted_and_listed_on_request() {
    let fixture = Fixture::new();
    fixture.write("rare.json", RARE);
    fixture.write(
        "app.py",
        "import os\ntry:\n    import rich\nexcept ImportError:\n    rich = None\nos.getcwd(), os.getcwd(), os.getpid()\nos.a(), os.b(), os.c(), os.d()\n",
    );
    let output = fixture.check(&["app.py", "--strict", "--status", "rare.json"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(
        text(&output.stdout),
        "\
✓ 1 file: nothing unsupported found
  rich is not available, but the program handles that itself
  1 known difference from Python depends on what the source does not show (list with --all)
  No test compares os.a, os.b, os.c and 1 more with Python yet (list with --all)
"
    );
    let output = fixture.check(&["app.py", "--all", "--status", "rare.json"]);
    assert_eq!(
        text(&output.stdout),
        "\
Differences that depend on what the source does not show:
  app.py:6 os.getcwd and os.getpid: a long text is cut. This matters only when a text has over 99 letters.

Handled by the program itself:
  app.py:3 The module rich is not part of Kipferl and not a file of this program.

No test compares these with Python yet:
  os.a, os.b, os.c and os.d

✓ 1 file: nothing unsupported found
"
    );
    let report = fixture.json(&["app.py", "--status", "rare.json"]);
    assert_eq!(report["summary"]["different"], 3);
    assert_eq!(report["summary"]["rare"], 3);
    assert_eq!(
        report["findings"][1]["condition"],
        "a text has over 99 letters"
    );
    assert_eq!(report["findings"][1]["rare"], true);
}

#[test]
fn a_question_about_common_code_stands_in_the_short_report() {
    let fixture = Fixture::new();
    fixture.write("app.py", "import json\nprint(json.loads(input()))\n");
    let output = fixture.plain("", &["app.py", "--strict"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(
        text(&output.stdout),
        "\
✓ 1 file: nothing unsupported found
  json.loads differs from Python if a whole number goes beyond ±9,223,372,036,854,775,807, which the source does not show
"
    );
}

#[test]
fn strict_fails_on_a_difference_that_the_source_shows() {
    let fixture = Fixture::new();
    fixture.write("flag.py", "import re\nprint(re.IGNORECASE.name)\n");
    fixture.write("text.py", "import re\nprint(re.IGNORECASE)\n");
    for (file, arguments, code) in [
        ("flag.py", &["--strict"][..], 1),
        ("text.py", &[], 0),
        ("text.py", &["--strict"], 1),
    ] {
        let output = fixture.plain("", &[&[file], arguments].concat());
        assert_eq!(
            output.status.code(),
            Some(code),
            "{file} {arguments:?}: {}",
            text(&output.stdout)
        );
    }
}

/// Short calls with the verdict of the check and what `CPython` 3.12 prints.
/// Kipferl runs each one, so a wrong verdict fails here:
///
/// - `fails`: the check says unsupported, and Kipferl stops with an error.
/// - `differs`: the check shows a difference, and Kipferl prints something else.
/// - `silent`: the check says nothing, and Kipferl prints the same.
/// - `open`: the check asks or counts, and claims nothing.
#[test]
fn the_verdict_on_a_call_is_what_the_engine_does() {
    let calls: Vec<(String, String, String)> =
        serde_json::from_str(include_str!("fixtures/check-verdicts.json")).expect("calls");
    let fixture = Fixture::new();
    for (index, (_, source, _)) in calls.iter().enumerate() {
        fixture.write(&format!("app/{index}.py"), source);
    }
    let checked = fixture.plain("app", &[".", "--json"]);
    let report: Value = serde_json::from_slice(&checked.stdout).expect("JSON");
    let findings = report["findings"].as_array().expect("findings");
    let problem = |index: usize| {
        let (verdict, source, expected) = calls.get(index)?;
        let file = format!("{index}.py");
        let mut said = findings.iter().filter(|finding| finding["file"] == file);
        let is_open = said.clone().all(|finding| finding["rare"] == true);
        let ran = Command::new(env!("CARGO_BIN_EXE_kipferl"))
            .args(["run", &file])
            .current_dir(fixture.0.join("app"))
            .env("KIPFERL_CACHE_DIR", fixture.0.join(".cache"))
            .output()
            .expect("kipferl run");
        let is_same = ran.status.success() && text(&ran.stdout) == *expected;
        let is_right = match verdict.as_str() {
            "fails" => {
                !ran.status.success() && said.any(|finding| finding["status"] == "unsupported")
            }
            "differs" => {
                ran.status.success()
                    && !is_same
                    && !is_open
                    && said.all(|finding| finding["status"] == "different")
            }
            "silent" => is_same && said.next().is_none(),
            "open" => is_open && said.next().is_some(),
            _ => false,
        };
        (!is_right).then(|| {
            let said: Vec<_> = findings
                .iter()
                .filter(|finding| finding["file"] == file)
                .map(|finding| (&finding["status"], &finding["name"], &finding["rare"]))
                .collect();
            format!(
                "{verdict}: {source}\n  the check: {said:?}\n  Kipferl: {}{}",
                text(&ran.stdout),
                text(&ran.stderr).lines().last().unwrap_or_default()
            )
        })
    };
    let next = AtomicUsize::new(0);
    let problems: Vec<_> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    std::iter::repeat_with(|| next.fetch_add(1, Ordering::Relaxed))
                        .take_while(|index| *index < calls.len())
                        .filter_map(problem)
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("worker"))
            .collect()
    });
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_file_with_the_same_difference_is_named() {
    let fixture = Fixture::new();
    fixture.write(
        "a.py",
        "import re\nprint(re.I)\nprint(re.I)\nint(input())\n",
    );
    fixture.write("b.py", "import re\nprint(re.I)\nint(input())\n");
    let output = fixture.plain("", &[".", "--all"]);
    let shown = text(&output.stdout);
    for expected in [
        "  a.py:2 re.I: ",
        "    Also in a.py:3, b.py:2\n",
        "  a.py:4 int: ",
        "    Also in b.py:3\n",
    ] {
        assert!(shown.contains(expected), "{expected}: {shown}");
    }
}

#[test]
fn a_syntax_error_shows_its_line_and_what_follows_from_it() {
    let fixture = Fixture::new();
    fixture.write("app.py", "import asyncio\nif True:\n    print 'hello'\n");
    let output = fixture.check(&["app.py"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        text(&output.stdout),
        "\
app.py:3:11 invalid Simple statements must be separated by newlines or semicolons.
        print 'hello'
              ^
    print needs parentheses: print(\"text\").
    Python stops here, so the rest of the file was not checked.

✗ 1 file: 1 not valid Python 3.12
"
    );
}

#[test]
fn json_has_stable_fields_and_matches_its_schema() {
    let fixture = Fixture::new();
    fixture.write(
        "app.py",
        "import os\ntry:\n    import asyncio\nexcept ImportError:\n    asyncio = None\nos.fork(); os.walk('.')\nexec('1')\n",
    );
    let report = fixture.json(&["app.py"]);
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["python"], "3.12.14");
    assert_eq!(report["files"], serde_json::json!(["app.py"]));
    assert_eq!(report["untested"], serde_json::json!(["os.walk"]));
    assert_eq!(
        report["summary"],
        serde_json::json!({"invalid": 0, "unsupported": 1, "different": 0, "unknown": 1, "guarded": 1, "rare": 0, "untested": 1})
    );
    assert_eq!(
        report["findings"][1],
        serde_json::json!({
            "file": "app.py", "line": 6, "column": 4, "end_line": 6, "end_column": 8,
            "status": "unsupported", "kind": "name", "name": "os.fork",
            "reason": "Kipferl does not support os.fork yet.", "suggestion": null, "guarded": false,
            "condition": null, "rare": false
        })
    );

    let schema: Value =
        serde_json::from_slice(&fixture.check(&["--schema"]).stdout).expect("schema is JSON");
    let same_fields = |schema: &Value, value: &Value| {
        let mut required: Vec<_> = schema["required"]
            .as_array()
            .expect("required")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let mut fields: Vec<_> = value
            .as_object()
            .expect("object")
            .keys()
            .map(String::as_str)
            .collect();
        required.sort_unstable();
        fields.sort_unstable();
        assert_eq!(required, fields);
    };
    same_fields(&schema, &report);
    same_fields(&schema["properties"]["summary"], &report["summary"]);
    let finding = &schema["properties"]["findings"]["items"];
    for value in report["findings"].as_array().expect("findings") {
        same_fields(finding, value);
        for field in ["status", "kind"] {
            assert!(
                finding["properties"][field]["enum"]
                    .as_array()
                    .expect("enum")
                    .contains(&value[field])
            );
        }
    }
}

#[test]
fn the_exit_status_separates_gaps_from_a_failed_check() {
    let fixture = Fixture::new();
    fixture.write("good.py", "import os\nprint(os.getcwd())\n");
    fixture.write("unsure.py", "exec('1')\n");
    fixture.write("broken.py", "def f(:\n");
    for (arguments, code) in [
        (&["good.py"][..], 0),
        (&["unsure.py"], 0),
        (&["unsure.py", "--strict"], 1),
        (&["broken.py"], 1),
        (&["missing.py"], 2),
        (&["--wrong"], 2),
        (&["good.py", "unsure.py"], 2),
    ] {
        let output = fixture.check(arguments);
        assert_eq!(output.status.code(), Some(code), "{arguments:?}");
        assert_eq!(output.stderr.is_empty(), code != 2, "{arguments:?}");
    }
    assert!(text(&fixture.check(&["good.py"]).stdout).contains("nothing unsupported found"));
}

#[test]
fn a_script_brings_its_local_modules_and_a_project_all_its_files() {
    let fixture = Fixture::new();
    fixture.write("kipferl.json", r#"{"entry": "src/app.py"}"#);
    fixture.write("src/app.py", "import tools.files\nfrom helper import x\n");
    fixture.write("src/helper.py", "import asyncio\n");
    fixture.write("src/tools/__init__.py", "");
    fixture.write(
        "src/tools/files.py",
        "from . import deep\nfrom .deep import y\n",
    );
    fixture.write("src/tools/deep.py", "import threading\n");
    fixture.write("src/unused.py", "import decimal\n");
    fixture.write("tests/test_app.py", "import helper\n");
    fixture.write("dist/copy.py", "import asyncio\n");
    fixture.write(".kipferl/packages/thing/__init__.py", "import asyncio\n");
    fixture.write("src/uses.py", "import thing\n");

    let names = |report: &Value| -> Vec<String> {
        report["findings"]
            .as_array()
            .expect("findings")
            .iter()
            .map(|finding| {
                format!(
                    "{} {}",
                    finding["file"].as_str().unwrap_or_default(),
                    finding["name"].as_str().unwrap_or_default()
                )
            })
            .collect()
    };
    let script = fixture.json(&["src/app.py"]);
    assert_eq!(
        names(&script),
        ["src/helper.py asyncio", "src/tools/deep.py threading"]
    );
    let project = fixture.json(&[]);
    assert_eq!(
        names(&project),
        [
            "src/helper.py asyncio",
            "src/tools/deep.py threading",
            "src/unused.py decimal"
        ]
    );
    assert_eq!(project["files"].as_array().map(Vec::len), Some(8));
    // Any directory of the project will do.
    let nested = fixture.check_in("src/tools", &["--json"]);
    let nested: Value = serde_json::from_slice(&nested.stdout).expect("JSON");
    assert_eq!(nested["files"].as_array().map(Vec::len), Some(8));
}

#[test]
fn the_check_never_runs_the_program() {
    let fixture = Fixture::new();
    fixture.write(
        "app.py",
        "import os\nopen('RAN', 'w').close()\nimport helper\n",
    );
    fixture.write("helper.py", "open('RAN', 'w').close()\n");
    fixture.check(&["app.py"]);
    assert!(!fixture.0.join("RAN").exists());
    assert!(Path::new(STATUS).is_file());
}

#[test]
fn a_build_names_what_will_fail_and_still_succeeds() {
    let fixture = Fixture::new();
    // The compiler and the names of Kipferl's own modules need no status file.
    fixture.write(
        "app.py",
        "import tui\nif tui.visible_len(''):\n    tui.no_such_name()\nprint('hi')\n",
    );
    fixture.write("good.py", "print('hi')\n");
    let build = |script: &str| {
        Command::new(env!("CARGO_BIN_EXE_kipferl"))
            .args(["build", "-o", "out", "--mode", "single", script])
            .current_dir(&fixture.0)
            .output()
            .expect("run kipferl build")
    };
    let output = build("app.py");
    assert!(output.status.success());
    let note = text(&output.stderr);
    assert!(
        note.contains("app.py:3:9 Kipferl's module tui has no name no_such_name."),
        "{note}"
    );
    assert!(note.contains("kipferl check"), "{note}");
    assert!(build("good.py").stderr.is_empty());
}

#[test]
fn package_initializers_are_part_of_the_program() {
    let fixture = Fixture::new();
    fixture.write("app.py", "import pkg.mod\nprint(pkg.mod.x)\n");
    fixture.write("pkg/__init__.py", "import asyncio\n");
    fixture.write("pkg/mod.py", "x = 42\n");
    let output = fixture.check(&["--json", "app.py"]);
    assert_eq!(output.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&output.stdout).expect("JSON");
    assert_eq!(
        report["files"],
        serde_json::json!(["app.py", "pkg/__init__.py", "pkg/mod.py"])
    );
    assert_eq!(report["findings"][0]["file"], "pkg/__init__.py");
}

#[test]
fn imports_that_a_build_refuses_are_found() {
    let fixture = Fixture::new();
    fixture.write("app.py", "import plain.mod\nx = 1\nfrom . import y\n");
    fixture.write("plain/mod.py", "");
    let output = fixture.check(&["app.py"]);
    assert_eq!(output.status.code(), Some(1));
    let output = text(&output.stdout);
    for expected in [
        "app.py:1:1 unsupported",
        "needs an __init__.py file",
        "app.py:3:1 unsupported",
        "relative imports require a package",
    ] {
        let plain = output.replace("\u{1b}[0m", "").replace("\u{1b}[31m", "");
        assert!(plain.contains(expected), "missing {expected}:\n{output}");
    }
}

#[test]
fn a_file_that_only_a_text_names_is_not_called_checked() {
    let fixture = Fixture::new();
    fixture.write(
        "app.py",
        "import importlib\nimportlib.import_module('plugin')\n",
    );
    fixture.write("plugin.py", "import asyncio\n");
    let report = fixture.json(&["app.py"]);
    assert_eq!(report["files"], serde_json::json!(["app.py"]));
    let findings = report["findings"].as_array().expect("findings");
    assert!(
        findings.iter().any(|finding| finding["status"] == "unknown"
            && finding["reason"]
                .as_str()
                .is_some_and(|reason| reason.contains("packs plugin only"))),
        "{findings:?}"
    );
}

#[test]
fn what_python_refuses_as_well_is_invalid() {
    let fixture = Fixture::new();
    fixture.write("app.py", "print(1)\nreturn 42\n");
    let report = fixture.json(&["app.py"]);
    assert_eq!(report["summary"]["invalid"], 1);
    assert_eq!(report["summary"]["unsupported"], 0);
    assert_eq!(report["findings"][0]["line"], 2);
    assert_eq!(report["findings"][0]["status"], "invalid");
    assert_eq!(report["findings"][0]["reason"], "'return' outside function");
    let output = fixture.check(&["app.py"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!text(&output.stdout).contains("valid Python:"));
}

/// `ignored.rs` states facts about the engine. This fails when one is fixed.
#[test]
fn the_engine_ignores_what_check_says_it_ignores() {
    let fixture = Fixture::new();
    fixture.write(
        "app.py",
        "\
class A:
    __slots__ = ('x',)
    def __del__(self): print('removed')
    def __str__(self): return 'A'
def work():
    a = A()
    a.other = 1
    print(a)
work()
",
    );
    let output = Command::new(env!("CARGO_BIN_EXE_kipferl"))
        .args(["run", "app.py"])
        .current_dir(&fixture.0)
        .env("KIPFERL_CACHE_DIR", fixture.0.join("cache"))
        .output()
        .expect("kipferl");
    // Python gives "A" and "removed", and refuses `a.other`.
    assert_eq!(text(&output.stdout), "A\n", "{}", text(&output.stderr));
}

#[test]
fn a_build_names_every_del_method_and_the_app_says_nothing() {
    let fixture = Fixture::new();
    fixture.write(
        "app.py",
        "import part\nclass A:\n    def __del__(self): print('a')\nclass B:\n    __slots__ = ()\n    def __del__(self): print('b')\nA(); B(); part.C()\n",
    );
    fixture.write("part.py", "class C:\n    def __del__(self): print('c')\n");
    let output = Command::new(env!("CARGO_BIN_EXE_kipferl"))
        .args(["build", "-o", "app", "app.py"])
        .current_dir(&fixture.0)
        .env("KIPFERL_CACHE_DIR", fixture.0.join("cache"))
        .output()
        .expect("kipferl");
    let warning = text(&output.stderr);
    assert!(output.status.success(), "{warning}");
    assert!(
        warning.contains(":\n  app.py:3\n  app.py:6\n  part.py:2\n  Clean up with a with statement, contextlib.closing or atexit.\n"),
        "{warning}"
    );
    assert_eq!(warning.matches("__del__").count(), 1, "{warning}");
    assert!(!warning.contains("__slots__"), "{warning}");
    let app = Command::new(fixture.0.join("app")).output().expect("app");
    assert_eq!((text(&app.stdout), text(&app.stderr)), Default::default());
    let checked = fixture.check(&["app.py"]);
    assert_eq!(checked.status.code(), Some(1));
    let checked = text(&checked.stdout);
    for expected in [
        "app.py:3:9",
        "Also on line 6",
        "part.py:2:9",
        "    Clean up with",
        "Kipferl ignores __slots__",
        "app.py:5 Kipferl ignores",
    ] {
        assert!(checked.contains(expected), "{expected}: {checked}");
    }
}

#[test]
fn a_package_with_del_methods_gives_one_line() {
    let fixture = Fixture::new();
    fixture.write("app.py", "import thing\nimport single\n");
    let class = "class A:\n    __slots__ = ()\n    def __del__(self): print('a')\n";
    fixture.write(
        ".kipferl/packages/thing/__init__.py",
        &format!("from . import more\n{class}"),
    );
    fixture.write(".kipferl/packages/thing/more.py", class);
    fixture.write(".kipferl/packages/single.py", class);
    let output = fixture.check(&["app.py"]);
    let report = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{report}");
    for expected in [
        "no such clean-up for a class of the package single",
        "no such clean-up for 2 classes of the package thing",
    ] {
        assert!(report.contains(expected), "{report}");
    }
    assert_eq!(report.matches("__del__").count(), 2, "{report}");
    assert!(!report.contains("__slots__"), "{report}");
}

#[test]
fn check_and_the_engine_agree_about_builtin_base_classes() {
    let fixture = Fixture::new();
    // `bool`, `range`, `slice` and `memoryview` are closed in Python as well.
    let names = [
        "BaseException",
        "Exception",
        "KeyError",
        "OSError",
        "bytearray",
        "bytes",
        "classmethod",
        "complex",
        "dict",
        "enumerate",
        "filter",
        "float",
        "frozenset",
        "int",
        "list",
        "map",
        "object",
        "property",
        "reversed",
        "set",
        "staticmethod",
        "str",
        "super",
        "tuple",
        "type",
        "zip",
    ];
    let mut program = String::new();
    let mut classes = String::new();
    for name in names {
        use std::fmt::Write as _;
        writeln!(
            program,
            "try:\n    class X({name}): pass\nexcept TypeError:\n    print('{name}')"
        )
        .expect("text");
        writeln!(classes, "class X_{name}({name}): pass").expect("text");
    }
    fixture.write("run.py", &program);
    fixture.write("app.py", &classes);
    // The real data knows all these names.
    let kipferl = |arguments: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_kipferl"))
            .args(arguments)
            .current_dir(&fixture.0)
            .env("KIPFERL_CACHE_DIR", fixture.0.join("cache"))
            .output()
            .expect("kipferl")
    };
    let ran = kipferl(&["run", "run.py"]);
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    let checked = kipferl(&["check", "--json", "app.py"]);
    let report: Value = serde_json::from_slice(&checked.stdout).expect("JSON");
    let reported: Vec<_> = report["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .filter(|finding| finding["name"] == "syntax.ClassDef.builtin-base")
        .filter_map(|finding| names.get(usize::try_from(finding["line"].as_u64()?).ok()? - 1))
        .map(ToString::to_string)
        .collect();
    let refused: Vec<_> = text(&ran.stdout).lines().map(str::to_owned).collect();
    assert_eq!(reported, refused);
}
