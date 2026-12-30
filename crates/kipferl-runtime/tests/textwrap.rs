use std::process::{Command, Output};

#[test]
fn passes_the_zig_textwrap_compatibility_suite() {
    let output = run(include_str!("../../../tests/cpython/test_textwrap.py"));

    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(text(&output.stdout).contains("Results: 24 passed, 0 failed, 0 skipped"));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn follows_cpython_at_the_edges() {
    let output = run("import textwrap\n\
assert textwrap.wrap('a bb ccc dddd', 1) == ['a', 'b', 'b', 'c', 'c', 'c', 'd', 'd', 'd', 'd']\n\
assert textwrap.wrap('  a\\tb\\nc\\r\\v d\\f', 3) == ['  a', 'b c', 'd']\n\
assert textwrap.wrap('abcdef gh', 3) == ['abc', 'def', 'gh']\n\
assert textwrap.dedent('  a\\n\\tb\\n    c\\n') == '  a\\n\\tb\\n    c\\n'\n\
assert textwrap.indent('a\\n\\nb\\n', '>') == '>a\\n\\n>b\\n'\n\
assert textwrap.shorten('a bb ccc', 5) == '[...]'\n\
assert textwrap.shorten('a bb ccc ddd', 8) == 'a [...]'\n\
assert textwrap.shorten('  a\\tb\\n c ', 20) == 'a b c'\n\
many = textwrap.wrap('a ' * 3000, 1)\n\
assert len(many) == 3000\n\
assert all([line == 'a' for line in many])");

    assert!(output.status.success(), "{}", diagnostic(&output));
}

#[test]
fn rejects_wrong_textwrap_arguments_like_cpython() {
    for (source, expected) in [
        (
            "import textwrap; textwrap.wrap()",
            "TypeError: wrap() missing 1 required positional argument: 'text'",
        ),
        (
            "import textwrap; textwrap.wrap(1)",
            "AttributeError: 'int' object has no attribute 'expandtabs'",
        ),
        ("import textwrap; textwrap.wrap('a', 'x')", "TypeError:"),
        (
            "import textwrap; textwrap.wrap('a bb', 0)",
            "ValueError: invalid width 0 (must be > 0)",
        ),
        (
            "import textwrap; textwrap.shorten('a bb ccc', 4)",
            "ValueError: placeholder too large for max width",
        ),
        (
            "import textwrap; textwrap.dedent()",
            "TypeError: dedent() missing 1 required positional argument: 'text'",
        ),
        ("import textwrap; textwrap.indent('a', 1)", "TypeError:"),
        ("import textwrap; textwrap.shorten('a', 'x')", "TypeError:"),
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
