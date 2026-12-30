//! `build` shows what the compiler warns about, because the finished program
//! no longer compiles its source.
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
            "kipferl-syntax-warnings-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let fixture = Self(root.canonicalize().unwrap());
        for (name, content) in files {
            let path = fixture.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        fixture
    }

    fn start(&self, program: impl AsRef<Path>, arguments: &[&str]) -> Output {
        Command::new(program.as_ref())
            .args(arguments)
            .current_dir(&self.0)
            .env("KIPFERL_CACHE_DIR", self.0.join("cache"))
            .output()
            .unwrap()
    }

    fn cli(&self, arguments: &[&str]) -> Output {
        self.start(env!("CARGO_BIN_EXE_kipferl"), arguments)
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
fn build_shows_each_warning_once_and_the_program_none() {
    let fixture = Fixture::new(&[
        (
            "app.py",
            "import pk.words\nprint('\\d', '\\d', '\\w')\ntry: import nope; x = '\\q'\nexcept ImportError: pass\nprint(pk.words.WORD)\n",
        ),
        ("pk/__init__.py", ""),
        ("pk/words.py", "\nif True:\n    WORD = '\\s'\n"),
    ]);
    let output = fixture.cli(&["build", "app.py", "-o", "app"]);
    let shown = text(&output.stderr);
    assert!(output.status.success(), "{shown}");
    assert_eq!(
        shown,
        "app.py:2: SyntaxWarning: invalid escape sequence '\\d'\n  print('\\d', '\\d', '\\w')\n\
         app.py:2: SyntaxWarning: invalid escape sequence '\\w'\n  print('\\d', '\\d', '\\w')\n\
         app.py:3: SyntaxWarning: invalid escape sequence '\\q'\n  try: import nope; x = '\\q'\n\
         pk/words.py:3: SyntaxWarning: invalid escape sequence '\\s'\n  WORD = '\\s'\n"
    );
    let output = fixture.start(fixture.0.join("app"), &[]);
    assert_eq!(text(&output.stdout), "\\d \\d \\w\n\\s\n");
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn a_syntax_error_is_shown_without_the_warnings() {
    let fixture = Fixture::new(&[("app.py", "x = '\\d'\nif :\n")]);
    let output = fixture.cli(&["build", "app.py", "-o", "app"]);
    let shown = text(&output.stderr);
    assert!(!output.status.success(), "{shown}");
    assert!(shown.contains("SyntaxError"), "{shown}");
    assert!(!shown.contains("SyntaxWarning"), "{shown}");
}

#[test]
fn check_does_not_count_a_warning_as_a_difference() {
    let fixture = Fixture::new(&[("app.py", "print('\\d')\n")]);
    let output = fixture.cli(&["check", "app.py"]);
    let shown = text(&output.stdout) + &text(&output.stderr);
    assert!(output.status.success(), "{shown}");
    assert!(!shown.contains("SyntaxWarning"), "{shown}");
}
