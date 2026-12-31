//! Compile module source through the runtime's non-executing checker.
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::named_error::at;
use crate::run_command;

static COUNTER: AtomicU64 = AtomicU64::new(0);
const TIMEOUT: Duration = Duration::from_secs(30);
const BATCH_SIZE: usize = 32;
const MAX_ANSWER_BYTES: usize = 64 * 1024;
/// A file can cause many warnings, and each one repeats a line of it.
const MAX_WARNING_BYTES: usize = 1024 * 1024;

/// What the compiler says about a file that it accepts.
#[derive(Debug, PartialEq, Eq)]
pub struct Warning<File> {
    pub file: File,
    /// Counts from one.
    pub line: usize,
    /// Such as `invalid escape sequence '\d'`.
    pub message: String,
}

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_string())
}

/// Compile already-extracted sources, without invoking package code.
pub fn check_files(directory: &Path, names: &[&str]) -> io::Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    let directory = directory.canonicalize()?;
    let paths: Vec<_> = names.iter().map(|name| directory.join(name)).collect();
    let workspace = Workspace::new()?;
    check_paths(&run_command::prepare_runtime()?, &workspace.0, &paths).map(|_| ())
}

/// Check transformed module and bootstrap sources using isolated regular files.
/// A warning names its source by its position.
pub fn check_sources<'a>(
    sources: impl IntoIterator<Item = (&'a Path, &'a str)>,
) -> io::Result<Vec<Warning<usize>>> {
    let workspace = Workspace::new()?;
    let mut paths = Vec::new();
    for (index, (name, source)) in sources.into_iter().enumerate() {
        if name
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
        {
            return Err(invalid("syntax source filename must be a relative path"));
        }
        let path = workspace.0.join(index.to_string()).join(name);
        let parent = path
            .parent()
            .ok_or_else(|| invalid("missing syntax source directory"))?;
        fs::create_dir_all(parent).map_err(at(parent))?;
        fs::write(&path, source).map_err(at(&path))?;
        paths.push(path);
    }
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let warnings = check_paths(&run_command::prepare_runtime()?, &workspace.0, &paths)?;
    Ok(warnings
        .into_iter()
        .filter_map(|warning| {
            Some(Warning {
                file: paths.iter().position(|path| *path == warning.file)?,
                line: warning.line,
                message: warning.message,
            })
        })
        .collect())
}

fn check_paths(
    runtime: &Path,
    workspace: &Path,
    paths: &[PathBuf],
) -> io::Result<Vec<Warning<PathBuf>>> {
    let started = Instant::now();
    let mut warnings = Vec::new();
    for batch in paths.chunks(BATCH_SIZE) {
        if started.elapsed() >= TIMEOUT {
            return Err(invalid("Python syntax checking exceeded 30 seconds"));
        }
        warnings.extend(check_batch(runtime, workspace, batch, started)?);
    }
    Ok(warnings)
}

fn check_batch(
    runtime: &Path,
    workspace: &Path,
    paths: &[PathBuf],
    started: Instant,
) -> io::Result<Vec<Warning<PathBuf>>> {
    // Older runtime assets interpret an unknown flag as a filename. The private
    // workspace contains no --check-syntax file, so stale runtimes fail closed
    // instead of executing a wheel member that happens to have that filename.
    let mut child = Command::new(runtime)
        .args(["--check-syntax", "--"])
        .args(paths)
        .current_dir(workspace)
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out = std::thread::spawn(move || bounded_output(stdout, MAX_ANSWER_BYTES));
    let err = std::thread::spawn(move || bounded_output(stderr, MAX_WARNING_BYTES));
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Err(error) => break Err(error),
            Ok(None) if started.elapsed() >= TIMEOUT => {
                break Err(invalid("Python syntax checking exceeded 30 seconds"));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
        }
    };
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let stdout = out
        .join()
        .map_err(|_| invalid("compiler output reader failed"))??;
    let stderr = err
        .join()
        .map_err(|_| invalid("compiler diagnostic reader failed"))??;
    let (warnings, errors) = split_warnings(&String::from_utf8_lossy(&stderr));
    if !status?.success() {
        return Err(invalid(format!(
            "Python syntax check failed (no application code was executed):\n{}{errors}",
            String::from_utf8_lossy(&stdout),
        )));
    }
    Ok(warnings)
}

/// Take `/path/app.py:3: SyntaxWarning: text` and the line of source after it
/// out of what the compiler writes.
fn split_warnings(output: &str) -> (Vec<Warning<PathBuf>>, String) {
    let mut warnings = Vec::new();
    let mut rest = String::new();
    let mut lines = output.split_inclusive('\n').peekable();
    while let Some(text) = lines.next() {
        let warning = text
            .split_once(": SyntaxWarning: ")
            .filter(|_| text.starts_with('/'))
            .and_then(|(place, message)| {
                let (file, line) = place.rsplit_once(':')?;
                Some(Warning {
                    file: PathBuf::from(file),
                    line: line.parse().ok()?,
                    message: message.trim_end().to_owned(),
                })
            });
        if let Some(warning) = warning {
            warnings.push(warning);
            lines.next_if(|source| source.starts_with("  ") && !source.starts_with("  File \""));
        } else {
            rest.push_str(text);
        }
    }
    (warnings, rest)
}

fn bounded_output(reader: Option<impl Read>, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    if let Some(mut reader) = reader {
        let mut buffer = [0_u8; 4096];
        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            let keep = read.min(limit.saturating_sub(bytes.len()));
            bytes.extend_from_slice(
                buffer
                    .get(..keep)
                    .ok_or_else(|| invalid("invalid output read length"))?,
            );
        }
    }
    Ok(bytes)
}

struct Workspace(PathBuf);
impl Workspace {
    fn new() -> io::Result<Self> {
        for _ in 0..16 {
            let path = std::env::temp_dir().join(format!(
                "kipferl-syntax-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self(path.canonicalize()?)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(at(&path)(error)),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot create private syntax-check workspace",
        ))
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::{Warning, Workspace, bounded_output, check_paths, split_warnings};
    use std::fs;
    use std::io::{self, Read};
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn warnings_are_taken_out_of_the_answer() {
        let error = "Traceback (most recent call last):\n  File \"/w/1/b.py\", line 2\n    if :\nSyntaxError: invalid syntax\n";
        let output = format!(
            "/w/0/a:b.py:3: SyntaxWarning: invalid escape sequence '\\d'\n  x = \"/a:1: SyntaxWarning: \\d\"\n/w/1/b.py:1: SyntaxWarning: other\n{error}"
        );
        let warning = |file: &str, line, message: &str| Warning {
            file: file.into(),
            line,
            message: message.to_owned(),
        };
        assert_eq!(
            split_warnings(&output),
            (
                vec![
                    warning("/w/0/a:b.py", 3, "invalid escape sequence '\\d'"),
                    warning("/w/1/b.py", 1, "other"),
                ],
                error.to_owned()
            )
        );
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "Fixture I/O errors propagate; behavior assertions intentionally fail this specific test"
    )]
    fn stale_runtime_cannot_execute_a_wheel_member_named_like_the_checker_flag() -> io::Result<()> {
        let wheel = Workspace::new()?;
        let checker = Workspace::new()?;
        let runtime = checker.0.join("legacy-runtime");
        fs::write(&runtime, "#!/bin/sh\nexec /bin/sh \"$1\"\n")?;
        fs::set_permissions(&runtime, fs::Permissions::from_mode(0o700))?;
        let marker = wheel.0.join("EXECUTED");
        fs::write(
            wheel.0.join("--check-syntax"),
            format!("touch '{}'\n", marker.display()),
        )?;
        let source = wheel.0.join("module.py");
        fs::write(&source, "pass\n")?;
        assert!(check_paths(&runtime, &checker.0, &[source]).is_err());
        assert!(!marker.exists());
        Ok(())
    }

    #[test]
    #[expect(
        clippy::panic_in_result_fn,
        reason = "Fixture I/O errors propagate; behavior assertions intentionally fail this specific test"
    )]
    fn diagnostic_capture_drains_but_bounds_long_output() -> io::Result<()> {
        assert_eq!(
            bounded_output(Some(io::repeat(b'x').take(100_000)), 65_536)?.len(),
            65_536
        );
        Ok(())
    }
}
