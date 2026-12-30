use std::process::{Command, Output};

#[test]
fn passes_the_zig_base64_compatibility_suite() {
    let output = run(include_str!("../../../tests/cpython/test_base64.py"));

    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(text(&output.stdout).contains("Results: 18 passed, 0 failed, 0 skipped"));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn extends_pocketpy_base64_without_a_size_limit() {
    let output = run("import base64\n\
assert base64.b64encode(b'Hello') == b'SGVsbG8='\n\
assert base64.b64decode('SGVsbG8=') == b'Hello'\n\
assert base64.urlsafe_b64decode('-_w=') == b'\\xfb\\xfc'\n\
assert base64.urlsafe_b64decode('+/w=') == b'\\xfb\\xfc'\n\
assert len(base64.urlsafe_b64encode(bytes([0] * 3072))) == 4096\n\
assert len(base64.urlsafe_b64decode(bytes([65] * 4096))) == 3072\n\
assert len(base64.urlsafe_b64encode(bytes([0] * 30000))) == 40000\n\
assert len(base64.urlsafe_b64decode(bytes([65] * 40000))) == 30000\n\
assert base64.urlsafe_b64decode(b'YR==') == base64.b64decode(b'YR==\\n') == b'a'");

    assert!(output.status.success(), "{}", diagnostic(&output));
}

#[test]
fn reports_base64_errors() {
    for (source, expected) in [
        (
            "import base64; base64.urlsafe_b64encode('x')",
            "TypeError: a bytes-like object is required, not 'str'",
        ),
        (
            "import base64; base64.urlsafe_b64decode(1)",
            "TypeError: argument should be a bytes-like object or ASCII string",
        ),
        (
            "import base64; base64.urlsafe_b64decode(b'YWJ')",
            "binascii.Error: Incorrect padding",
        ),
        (
            "import base64; base64.b64decode(b'YWJjY')",
            "binascii.Error: Invalid base64-encoded string: number of data characters (5)",
        ),
    ] {
        let output = run(source);
        assert_eq!(output.status.code(), Some(1), "{}", diagnostic(&output));
        assert!(
            text(&output.stderr).contains(expected),
            "{}",
            diagnostic(&output)
        );
        assert!(text(&output.stderr).starts_with("Traceback (most recent call last):\n"));
    }
}
#[expect(
    clippy::expect_used,
    reason = "This test-only helper fails the test immediately when its explicitly described process or fixture setup fails."
)]
fn run(source: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", source])
        .output()
        .expect("run Rust PocketPy runtime")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn diagnostic(output: &Output) -> String {
    format!(
        "status: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        text(&output.stdout),
        text(&output.stderr)
    )
}
