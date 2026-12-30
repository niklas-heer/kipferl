//! Garbage must not pile up until the memory is full.

#![cfg(target_os = "linux")]

use std::process::{Command, Output};

/// Run a script with at most this much address space.
const LIMIT_IN_KILOBYTES: u32 = 150_000;

#[expect(
    clippy::expect_used,
    reason = "The regression harness must fail if the child runtime cannot be launched."
)]
fn run_with_little_memory(source: &str) -> Output {
    Command::new("sh")
        .args(["-c", "ulimit -v \"$1\" && exec \"$2\" -c \"$3\"", "sh"])
        .arg(LIMIT_IN_KILOBYTES.to_string())
        .arg(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .arg(source)
        .output()
        .expect("run the runtime with a memory limit")
}

fn assert_finishes(source: &str) {
    let output = run_with_little_memory(source);
    assert!(output.status.success(), "{source}\n{output:?}");
}

/// Each script makes at least 200 MB of garbage in few objects.
#[test]
fn big_values_are_collected() {
    for source in [
        "text = ''\nfor i in range(20000): text += 'a'",
        "data = b'x' * 20000\nwhile data: data = data[1:]",
        "numbers = list(range(20000))\nfor i in range(800): copy = numbers[:]",
        "numbers = list(range(20000))\nfor i in range(800): copy = tuple(numbers)",
        "table = {i: i for i in range(5000)}\nfor i in range(1200): copy = dict(table)",
        "for i in range(25): copies = [bytes(1000000) for j in range(10)]",
        "for i in range(300): data = bytearray(1000000)",
    ] {
        assert_finishes(source);
    }
}

#[test]
fn a_loop_without_calls_is_collected() {
    let row = "(i, i, i, i, i, i, i, i, i, i, i, i, i, i, i, i)";
    for source in [
        format!("i = 0\nwhile i < 700000:\n    row = {row}\n    i += 1"),
        format!("for i in range(700000): row = {row}"),
        format!("count = len({{{row}[0] % 7 for i in range(700000)}})"),
        // rounds that a condition skips
        format!("rows = [i for i in range(700000) if {row}[0] < 0]"),
        format!("rows = list(i for i in range(700000) if {row}[0] < 0)"),
        format!("rows = {{i: j for i in range(700) for j in range(1000) if {row}[0] < 0}}"),
        format!("for i in range(700000):\n    if {row}: continue"),
    ] {
        assert_finishes(&source);
    }
}
