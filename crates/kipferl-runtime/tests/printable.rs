//! Which characters `repr()` escapes, for every character that exists.
mod support;

use std::process::{Command, Output};
use support::cpython;

#[expect(
    clippy::expect_used,
    reason = "The test must fail if an interpreter cannot be started."
)]
fn run(program: &str, source: &str) -> Output {
    Command::new(program)
        .args(["-c", source])
        .output()
        .expect("run an interpreter")
}

#[test]
fn repr_and_isprintable_agree_with_cpython_for_every_character() {
    let source = r"
for start in range(0, 0x110000, 0x100):
    text = ''.join(map(chr, range(start, start + 0x100)))
    print(hex(start), repr(text).encode('ascii', 'backslashreplace'), sum(map(str.isprintable, text)))
";
    let output = run(env!("CARGO_BIN_EXE_pocketpy-kipferl"), source);
    assert!(output.status.success(), "{:?}", output.stderr);
    assert_eq!(output.stdout, run(cpython(), source).stdout);
}
