//! What a program's exit status says about output that never arrived.

#[cfg(target_os = "linux")]
use std::fs::OpenOptions;
use std::process::{Command, Output, Stdio};

#[expect(
    clippy::expect_used,
    reason = "The test must fail when the runtime cannot be started."
)]
fn run(source: &str, stdout: Stdio) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", source])
        .stdout(stdout)
        .output()
        .expect("run the runtime")
}

/// Point standard output at a pipe without a reader.
const CLOSED_PIPE: &str = r"
import os, sys
reader, writer = os.pipe()
os.close(reader)
os.dup2(writer, sys.stdout.fileno())
";

#[test]
fn a_closed_pipe_that_nobody_noticed_gives_status_120() {
    let output = run(&format!("{CLOSED_PIPE}print('lost')"), Stdio::piped());
    assert_eq!(output.status.code(), Some(120), "{output:?}");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.starts_with("Exception ignored in: "), "{errors}");
    assert!(errors.contains("Broken pipe"), "{errors}");
}

#[test]
fn a_program_can_silence_a_closed_pipe() {
    let source = format!(
        "{CLOSED_PIPE}
try:
    print('lost', flush=True)
except BrokenPipeError:
    os.dup2(os.open(os.devnull, os.O_WRONLY), sys.stdout.fileno())
    sys.exit(3)
"
    );
    let output = run(&source, Stdio::piped());
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[test]
fn a_failed_write_that_the_program_handled_is_not_reported_twice() {
    let source = format!(
        "{CLOSED_PIPE}
try:
    for number in range(100000):
        print(number)
except BrokenPipeError as error:
    print(error, file=sys.stderr)
"
    );
    let output = run(&source, Stdio::piped());
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(output.stderr, b"[Errno 32] Broken pipe\n");
}

#[cfg(target_os = "linux")]
#[test]
#[expect(
    clippy::expect_used,
    reason = "The test needs the device that is always full."
)]
fn a_full_disk_gives_status_120() {
    let full = OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("open /dev/full");
    let output = run("print('lost')", full.into());
    assert_eq!(output.status.code(), Some(120), "{output:?}");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains("No space left on device"), "{errors}");
}
