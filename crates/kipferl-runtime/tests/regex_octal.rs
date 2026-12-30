//! Differential checks for the supported Python octal regex escape forms.
mod support;

use std::io;
use std::process::{Command, Output};
use support::cpython;

#[test]
fn octal_escapes_match_cpython_across_regex_operations() -> io::Result<()> {
    let source = include_str!("fixtures/re_octal.py");
    let runtime = run_runtime(source)?;
    let cpython = Command::new(cpython())
        .args(["-I", "-S", "-c", source])
        .output()?;
    check(
        runtime.status.success() && runtime.stderr.is_empty(),
        &diagnostic(&runtime),
    )?;
    check(cpython.status.success(), &diagnostic(&cpython))?;
    check(
        runtime.stdout == cpython.stdout,
        &format!(
            "runtime and CPython differ:\n{}\n{}",
            diagnostic(&runtime),
            diagnostic(&cpython)
        ),
    )?;
    Ok(())
}

#[test]
fn backreferences_match_and_impossible_escapes_are_rejected() -> io::Result<()> {
    let output = run_runtime(
        r"import re
assert re.fullmatch(r'(a|b)\1', 'aa') is not None
assert re.fullmatch(r'(a|b)\1', 'ab') is None
assert re.search(r'\\1', r'\1') is not None
for pattern in [r'(a)\11', r'\1', r'[\8]', r'\400']:
    try:
        re.compile(pattern)
    except re.error:
        continue
    raise AssertionError(pattern)
",
    )?;
    check(
        output.status.success() && output.stderr.is_empty(),
        &diagnostic(&output),
    )
}

fn check(condition: bool, detail: &str) -> io::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(io::Error::other(detail))
    }
}

fn run_runtime(source: &str) -> io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", source])
        .output()
}

fn diagnostic(output: &Output) -> String {
    format!(
        "status: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}
