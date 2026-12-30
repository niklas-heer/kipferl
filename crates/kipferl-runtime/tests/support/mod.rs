//! The reference interpreter that tests compare Kipferl with.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test without its reference interpreter must stop with a message"
)]
use std::env;
use std::process::Command;
use std::sync::OnceLock;

/// Return the program of the Python version pinned in `mise.toml`, wherever it is installed.
///
/// Error messages change between Python versions, so another version would make
/// tests fail for no reason that is visible in their output.
///
/// # Panics
///
/// Panics if that version is not installed.
pub fn cpython() -> &'static str {
    static PROGRAM: OnceLock<String> = OnceLock::new();
    PROGRAM.get_or_init(|| {
        let wanted = include_str!("../../../../mise.toml")
            .lines()
            .find_map(|line| line.strip_prefix("python = \"")?.strip_suffix('"'))
            .expect("mise.toml pins python");
        let data = env::var("MISE_DATA_DIR").unwrap_or_else(|_| {
            format!("{}/.local/share/mise", env::var("HOME").unwrap_or_default())
        });
        let candidates = [
            "python3".to_owned(),
            format!("{data}/installs/python/{wanted}/bin/python3"),
            "python3.12".to_owned(),
        ];
        let mut found = Vec::new();
        for program in candidates {
            match version(&program) {
                Some(version) if version == wanted => return program,
                Some(version) => found.push(format!("{program} is {version}")),
                None => found.push(format!("{program} does not run")),
            }
        }
        panic!(
            "these tests compare Kipferl with CPython {wanted}, but {}. Run: mise install python",
            found.join(", ")
        );
    })
}

fn version(program: &str) -> Option<String> {
    let mut command = Command::new(program);
    // A sanitizer checks the runtime under test, not CPython.
    for variable in ["LD_PRELOAD", "DYLD_INSERT_LIBRARIES"] {
        command.env_remove(variable);
    }
    let output = command.arg("--version").output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.trim().strip_prefix("Python ")?.to_owned())
}
