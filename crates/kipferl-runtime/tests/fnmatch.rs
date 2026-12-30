use std::process::{Command, Output};

#[test]
fn passes_the_zig_fnmatch_compatibility_suite() {
    let output = run(include_str!("../../../tests/cpython/test_fnmatch.py"));

    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(text(&output.stdout).contains("Results: 55 passed, 0 failed"));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn preserves_filter_identity_and_order() {
    let output = run("import fnmatch\n\
names = ['alpha', 'alpine', 'beta']\n\
matched = fnmatch.filter(names, 'al*')\n\
assert matched == ['alpha', 'alpine']\n\
all_strings = fnmatch.filter(names, '*')\n\
assert all_strings == names and all_strings is not names\n\
assert all_strings[0] is names[0]\n\
assert fnmatch.filter((name for name in names), 'b*') == ['beta']\n\
assert fnmatch.filter([b'ab', b'c'], b'a*') == [b'ab']");

    assert!(output.status.success(), "{}", diagnostic(&output));
}

#[test]
fn preserves_fnmatch_argument_errors() {
    for (source, expected) in [
        (
            "import fnmatch; fnmatch.fnmatch('name')",
            "TypeError: fnmatch() missing 1 required positional argument: 'pat'",
        ),
        (
            "import fnmatch; fnmatch.fnmatch(1, '*')",
            "TypeError: expected str, bytes or os.PathLike object, not int",
        ),
        (
            "import fnmatch; fnmatch.fnmatch('name', 1)",
            "TypeError: expected str, bytes or os.PathLike object, not int",
        ),
        (
            "import fnmatch; fnmatch.filter(1, '*')",
            "TypeError: 'int' object is not iterable",
        ),
        (
            "import fnmatch; fnmatch.translate(1)",
            "TypeError: object of type 'int' has no len()",
        ),
        (
            "import fnmatch; fnmatch.fnmatchcase('name', 1)",
            "TypeError: object of type 'int' has no len()",
        ),
        (
            "import fnmatch; fnmatch.filter(['alpha', ['value']], 'al*')",
            "TypeError: expected string or bytes-like object, got 'list'",
        ),
        (
            "import fnmatch; fnmatch.filter(['alpha', 42], '*')",
            "TypeError: expected string or bytes-like object, got 'int'",
        ),
        (
            "import fnmatch; fnmatch.filter([b'alpha'], '*')",
            "TypeError: cannot use a string pattern on a bytes-like object",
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
