//! Errors name the file they are about, and a closed pipe is no error.
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Directory(PathBuf);

impl Directory {
    #[expect(
        clippy::unwrap_used,
        reason = "Failure to create this isolated fixture or execute its child process must fail the test immediately"
    )]
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "kipferl-clear-errors-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        // macOS reaches its temporary directory through a symbolic link.
        let directory = Self(path.canonicalize().unwrap());
        fs::write(directory.0.join("app.py"), "print('ran')\n").unwrap();
        directory
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kipferl"));
        command
            .args(arguments)
            .current_dir(&self.0)
            .env("KIPFERL_CACHE_DIR", self.0.join("cache"));
        command
    }

    /// The error text of a command that has to fail.
    #[expect(
        clippy::unwrap_used,
        reason = "Failure to create this isolated fixture or execute its child process must fail the test immediately"
    )]
    fn failure(&self, arguments: &[&str]) -> String {
        let output: Output = self.command(arguments).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{arguments:?}: {output:?}");
        String::from_utf8(output.stderr).unwrap()
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_missing_asset_is_named_with_the_setting_to_correct() {
    let work = Directory::new();
    let place = work.0.join("assets").display().to_string();
    let arguments = ["build", "app.py", "-o", "out", "--asset", "assets"];
    let text = work.failure(&arguments);
    assert!(text.contains("asset 'assets' not found"), "{text}");
    assert!(text.contains(&place), "{text}");
    assert!(text.contains("correct --asset"), "{text}");

    fs::write(work.0.join("kipferl.json"), r#"{"assets": ["data/x"]}"#).unwrap();
    let text = work.failure(&["build", "app.py", "-o", "out"]);
    assert!(text.contains("asset 'data/x' not found"), "{text}");
    assert!(
        text.contains("correct \"assets\" in kipferl.json"),
        "{text}"
    );
    assert!(!work.0.join("out").exists());
}

#[test]
fn an_output_that_cannot_be_written_is_named() {
    let work = Directory::new();
    // A file in the place of a folder fails for every user, also for root.
    fs::write(work.0.join("dist"), "a file").unwrap();
    let text = work.failure(&["build", "app.py", "-o", "dist/app", "-m", "single"]);
    let place = work.0.join("dist").display().to_string();
    assert!(text.contains(&place), "{text}");

    fs::create_dir(work.0.join("folder")).unwrap();
    let text = work.failure(&["build", "app.py", "-o", "folder", "-m", "single"]);
    let place = work.0.join("folder").display().to_string();
    assert!(text.contains(&place), "{text}");
    assert!(!text.contains(".kipferl-output"), "{text}");

    fs::write(work.0.join(".kipferl"), "a file").unwrap();
    let text = work.failure(&["init", "--stubs"]);
    assert!(text.contains(".kipferl/stubs: "), "{text}");
}

#[test]
fn files_that_cannot_be_read_are_named() {
    let work = Directory::new();
    fs::write(work.0.join("kipferl.json"), "{}").unwrap();
    for (name, arguments) in [
        ("kipferl.json", &["sync"][..]),
        ("kipferl.json", &["run", "app.py"]),
        ("app.py", &["build", "app.py", "-o", "out"]),
    ] {
        let path = work.0.join(name);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(&path).is_ok() {
            // Root reads everything.
            return;
        }
        let text = work.failure(arguments);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(
            text.contains(&format!("{name}: Permission denied")),
            "{arguments:?}: {text}"
        );
    }
}

#[test]
fn commands_end_quietly_when_nobody_reads() {
    let work = Directory::new();
    for arguments in [
        &["--help"][..],
        &["deps", "catalog"],
        &["deps", "catalog", "--json"],
        &["deps", "audit"],
        &["completions", "bash"],
        &["build", "--help"],
        &["build", "app.py", "-o", "out", "-m", "single"],
        &["check", "app.py"],
        &["new", "tool"],
        &["init"],
    ] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let output = work
            .command(arguments)
            .stdout(writer)
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        let text = String::from_utf8(output.stderr).unwrap();
        assert_eq!(text, "", "{arguments:?}");
        assert_eq!(output.status.code(), Some(141), "{arguments:?}");
    }
}

#[test]
fn both_streams_in_one_closed_pipe_are_no_crash() {
    let work = Directory::new();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = work
        .command(&["deps", "catalog"])
        .stdout(writer.try_clone().unwrap())
        .stderr(writer)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(141));
}

#[test]
fn an_error_without_a_closed_pipe_still_has_its_message() {
    let work = Directory::new();
    let mut child = work
        .command(&["build", "missing.py", "-o", "out"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut text = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(1));
    assert!(text.contains("Script not found: missing.py"), "{text}");
}
