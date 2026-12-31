//! The modules that only Kipferl has: `tui`, `input`, `ansi`, `term` and the
//! others without a counterpart in `CPython`. Nothing else says what they do, so
//! their stubs, their documentation and the runtime have to agree.
mod support;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::ptr;
use std::thread;
use std::time::Duration;

use support::cpython;

const RUNTIME: &str = env!("CARGO_BIN_EXE_pocketpy-kipferl");

/// Modules that come with the engine. Kipferl does not offer them.
const ENGINE: &[&str] = &["array2d", "conio", "easing", "pkpy", "vmath"];

/// Prints every function and constant of a stub, one per line.
const READ_STUB: &str = r"
import ast, sys

KINDS = [('posonlyargs', 0), ('args', 1)]

def parameters(arguments):
    found = [(argument.arg, kind) for field, kind in KINDS for argument in getattr(arguments, field)]
    defaults = [None] * (len(found) - len(arguments.defaults)) + arguments.defaults
    if arguments.vararg:
        found.append((arguments.vararg.arg, 2))
        defaults.append(None)
    found += [(argument.arg, 3) for argument in arguments.kwonlyargs]
    defaults += arguments.kw_defaults
    if arguments.kwarg:
        found.append((arguments.kwarg.arg, 4))
        defaults.append(None)
    return [entry if default is None else entry + (ast.literal_eval(default),)
            for entry, default in zip(found, defaults)]

for name in sys.argv[1:]:
    for node in ast.parse(open(f'{name}.pyi', encoding='utf-8').read()).body:
        if isinstance(node, ast.FunctionDef):
            print(f'{name}.{node.name}', parameters(node.args))
        elif isinstance(node, ast.AnnAssign):
            print(f'{name}.{node.target.id}: {node.annotation.id}')
";

/// Prints the same from the runtime.
const READ_RUNTIME: &str = r"
import inspect, sys

for name in sys.argv[1:]:
    module = __import__(name)
    for attribute in dir(module):
        value = getattr(module, attribute)
        if attribute.startswith('_') or type(value) is type(sys):
            continue
        if callable(value):
            try:
                print(f'{name}.{attribute}', [entry for entry in inspect._signature_data(value)])
            except ValueError:
                print(f'{name}.{attribute} takes no argument by name')
        else:
            print(f'{name}.{attribute}: {type(value).__name__}')
";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[expect(
    clippy::expect_used,
    reason = "A program that cannot start must fail the test."
)]
fn lines(program: &str, source: &str, modules: &[&str]) -> BTreeSet<String> {
    let directory = std::env::temp_dir().join(format!("kipferl-stubs-{}", std::process::id()));
    fs::create_dir_all(&directory).expect("create directory");
    let script = directory.join(if source == READ_STUB {
        "stub.py"
    } else {
        "runtime.py"
    });
    fs::write(&script, source).expect("write script");
    let output = Command::new(program)
        .arg(&script)
        .args(modules)
        .current_dir(repository().join("stubs"))
        .output()
        .expect("run an interpreter");
    let _ = fs::remove_file(&script);
    let _ = fs::remove_dir(&directory);
    assert!(output.status.success(), "{}", text(&output.stderr));
    text(&output.stdout).lines().map(str::to_owned).collect()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The modules that a program can import and `CPython` does not have.
#[expect(
    clippy::expect_used,
    reason = "A missing module list must fail the test."
)]
fn own_modules() -> Vec<String> {
    let list = include_str!("../../kipferl-cli/src/generated_modules.rs");
    let names: Vec<&str> = list
        .lines()
        .filter_map(|line| line.trim().strip_prefix("(\"")?.split('"').next())
        .filter(|name| !ENGINE.contains(name))
        .collect();
    let output = Command::new(cpython())
        .args([
            "-c",
            "import sys; print(*(n for n in sys.argv[1:] if n.split('.')[0] not in sys.stdlib_module_names))",
        ])
        .args(names)
        .output()
        .expect("run CPython");
    text(&output.stdout)
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

#[test]
fn stubs_and_runtime_agree() {
    let modules = own_modules();
    let modules: Vec<&str> = modules.iter().map(String::as_str).collect();
    assert_eq!(
        modules,
        [
            "ansi", "args", "input", "kdl", "term", "toml", "tui", "yaml"
        ],
        "a new module of Kipferl needs a stub in stubs/ and a page in the documentation"
    );
    let stubs = lines(cpython(), READ_STUB, &modules);
    let runtime = lines(RUNTIME, READ_RUNTIME, &modules);
    let mut difference = String::new();
    for line in stubs.difference(&runtime) {
        let _ = writeln!(difference, "only in stubs/:      {line}");
    }
    for line in runtime.difference(&stubs) {
        let _ = writeln!(difference, "only in the runtime: {line}");
    }
    assert!(
        difference.is_empty(),
        "each entry is (name, kind, default), kind 1 is an ordinary parameter\n{difference}"
    );
    assert!(stubs.len() > 60, "{stubs:?}");
}

/// A code block of a page, with the marker in front of it: `{/* name: value */}`.
struct Block {
    line: usize,
    language: String,
    marker: Option<(String, String)>,
    code: String,
}

fn blocks(page: &str) -> Vec<Block> {
    let mut found = Vec::new();
    let mut open: Option<Block> = None;
    let mut marker = None;
    for (index, line) in page.lines().enumerate() {
        if let Some(language) = line.strip_prefix("```") {
            match open.take() {
                Some(block) => found.push(block),
                None => {
                    open = Some(Block {
                        line: index.saturating_add(1),
                        language: language.to_owned(),
                        marker: marker.take(),
                        code: String::new(),
                    });
                }
            }
        } else if let Some(block) = open.as_mut() {
            block.code.push_str(line);
            block.code.push('\n');
        } else if let Some(content) = line
            .strip_prefix("{/*")
            .and_then(|rest| rest.strip_suffix("*/}"))
        {
            marker = content
                .split_once(':')
                .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()));
        } else if !line.trim().is_empty() {
            marker = None;
        }
    }
    found
}

/// What the page can use and a test cannot wait for: a clock that only moves
/// when the program sleeps.
const PRELUDE: &str = r"
import time as _time
_clock = [1000.0]
def _sleep(seconds):
    _clock[0] += seconds
_time.sleep = _sleep
_time.time = lambda: _clock[0]
";

/// Separates the output of the blocks.
const SEPARATOR: &str = "\u{1e}";

/// Text without escape sequences. A line that is drawn again counts as a new
/// one, so that a page can show a progress bar in the middle of its way.
fn shown(output: &str) -> Vec<String> {
    let mut plain = String::new();
    let mut characters = output.chars();
    while let Some(character) = characters.next() {
        if character == '\x1b' {
            characters.find(char::is_ascii_alphabetic);
        } else {
            plain.push(character);
        }
    }
    plain
        .split(['\n', '\r'])
        .map(|line| line.trim_end().to_owned())
        .collect()
}

/// Run every Python example of a page as one program, in a terminal that types
/// `x` and Escape now and then.
#[expect(
    clippy::expect_used,
    clippy::panic,
    reason = "A page that cannot run must fail the test."
)]
fn run_page(name: &str, blocks: &[Block], directory: &Path) -> Output {
    let mut program = PRELUDE.to_owned();
    let mut keys = Vec::new();
    for block in blocks.iter().filter(|block| block.language == "python") {
        let _ = writeln!(program, "print('{SEPARATOR}', end='')\n{}", block.code);
        if let Some(("keys", value)) = marker(block) {
            keys.push(value);
        }
    }
    let script = directory.join(format!("{name}_page.py"));
    fs::write(&script, program).expect("write page");
    let (keyboard, terminal) = open_terminal();
    let mut command = Command::new(RUNTIME);
    command
        .arg(&script)
        .current_dir(directory)
        .env_remove("NO_COLOR")
        .stdin(Stdio::from(terminal))
        .stdout(File::create(directory.join("stdout")).expect("create output"))
        .stderr(File::create(directory.join("stderr")).expect("create output"));
    if !keys.is_empty() {
        command.env("KIPFERL_TEST_KEYS", keys.join(","));
    }
    let mut child = command.spawn().expect("start page");
    for turn in 0..3000_u32 {
        if let Some(status) = child.try_wait().expect("poll page") {
            return Output {
                status,
                stdout: fs::read(directory.join("stdout")).expect("read output"),
                stderr: fs::read(directory.join("stderr")).expect("read output"),
            };
        }
        let key = if turn.is_multiple_of(4) {
            b"\x1b"
        } else {
            b"x"
        };
        // SAFETY: the descriptor is open and the byte is readable.
        unsafe { libc::write(keyboard.as_raw_fd(), key.as_ptr().cast(), 1) };
        thread::sleep(Duration::from_millis(10));
    }
    child.kill().expect("stop page");
    panic!("the examples of {name}.mdx do not end");
}

fn marker(block: &Block) -> Option<(&str, &str)> {
    block
        .marker
        .as_ref()
        .map(|(name, value)| (name.as_str(), value.as_str()))
}

fn open_terminal() -> (OwnedFd, OwnedFd) {
    let mut keyboard = -1;
    let mut terminal = -1;
    // SAFETY: both descriptor pointers are writable, and null stands for the
    // default name, settings and size.
    let status = unsafe {
        libc::openpty(
            &raw mut keyboard,
            &raw mut terminal,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    assert_eq!(status, 0, "open a terminal");
    // SAFETY: openpty returned two new descriptors that nothing else owns.
    unsafe {
        (
            OwnedFd::from_raw_fd(keyboard),
            OwnedFd::from_raw_fd(terminal),
        )
    }
}

/// Run the examples of a page and compare the outputs that it shows. Returns
/// how many outputs there are.
#[expect(
    clippy::expect_used,
    reason = "A page that cannot be read must fail the test."
)]
fn check_page(name: &str, files: &[(&str, &str)]) -> usize {
    let path = repository().join(format!("website/content/docs/modules/{name}.mdx"));
    let page = fs::read_to_string(path).expect("read page");
    let blocks = blocks(&page);
    let directory = std::env::temp_dir().join(format!("kipferl-{name}-{}", std::process::id()));
    fs::create_dir_all(&directory).expect("create directory");
    for (file, content) in files {
        fs::write(directory.join(file), content).expect("write file");
    }
    let output = run_page(name, &blocks, &directory);
    fs::remove_dir_all(&directory).expect("remove directory");
    let stdout = text(&output.stdout);
    assert!(
        output.status.success(),
        "an example of {name}.mdx fails:\n{}\n{}",
        shown(&stdout).join("\n"),
        text(&output.stderr)
    );

    let mut outputs = stdout.split(SEPARATOR).skip(1);
    let mut latest = "";
    let mut compared = 0_usize;
    for block in &blocks {
        if block.language == "python" {
            latest = outputs.next().unwrap_or_default();
        } else if block.language.is_empty() && !matches!(marker(block), Some(("screen", _))) {
            let expected = shown(block.code.trim_end());
            let actual = shown(latest);
            let found = if latest.contains('\r') {
                actual
                    .windows(expected.len())
                    .any(|lines| lines == expected)
            } else {
                shown(latest.trim_end()) == expected
            };
            assert!(
                found,
                "{name}.mdx:{} shows\n{}\nbut the example prints\n{}",
                block.line,
                expected.join("\n"),
                actual
                    .get(actual.len().saturating_sub(20)..)
                    .unwrap_or_default()
                    .join("\n")
            );
            compared = compared.saturating_add(1);
        }
    }
    compared
}

#[test]
fn examples_of_the_tui_page_work() {
    assert!(check_page("tui", &[]) > 0);
}

#[test]
fn examples_of_the_input_page_work() {
    assert!(check_page("input", &[]) > 0);
}

#[test]
fn examples_of_the_ansi_page_work() {
    assert!(check_page("ansi", &[]) > 0);
}

#[test]
fn examples_of_the_term_page_work() {
    check_page("term", &[]);
}

#[test]
fn examples_of_the_data_format_page_work() {
    let files = [
        ("settings.yaml", "name: demo\n"),
        ("pyproject.toml", "[project]\nname = \"demo\"\n"),
        ("settings.ini", "[server]\nport = 8080\n"),
        ("items.csv", "name,price\nTea,3\n"),
        ("settings.xml", "<settings><port>8080</port></settings>\n"),
    ];
    check_page("data-formats", &files);
}
