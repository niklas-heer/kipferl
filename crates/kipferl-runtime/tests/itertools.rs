use std::process::{Command, Output};

#[test]
fn passes_the_zig_itertools_compatibility_suite() {
    let output = run(include_str!("../../../tests/cpython/test_itertools.py"));

    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(text(&output.stdout).contains("Results: 33 passed, 0 failed"));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn preserves_iterator_state_and_identity() {
    let output = run(concat!(
        "import itertools\n",
        "counter = itertools.count(10, 2)\n",
        "assert iter(counter) is counter\n",
        "assert list(itertools.islice(counter, 1, 5, 2)) == [12, 16]\n",
        "assert next(counter) == 20\n",
        "first = []\n",
        "second = {}\n",
        "cycled = itertools.cycle([first, second])\n",
        "assert next(cycled) is first\n",
        "assert next(cycled) is second\n",
        "assert next(cycled) is first\n",
        "assert list(itertools.cycle([])) == []\n",
        "repeated = itertools.repeat(first, 2)\n",
        "assert iter(repeated) is repeated\n",
        "assert next(repeated) is first\n",
        "assert next(repeated) is first\n",
        "assert list(itertools.repeat(first, -2)) == []\n",
        "assert list(itertools.chain((1, 2), 'ab')) == [1, 2, 'a', 'b']\n",
        "chained = itertools.chain([1], [2])\n",
        "assert type(chained) is itertools.chain and iter(chained) is chained\n",
        "assert list(itertools.takewhile(lambda x: x < 3, [1, 2, 4, 1])) == [1, 2]\n",
        "assert list(itertools.dropwhile(lambda x: x < 3, [1, 2, 4, 1])) == [4, 1]\n",
        "def nested(value):\n",
        "    assert list(itertools.takewhile(lambda item: item < 2, [1, 3])) == [1]\n",
        "    return value < 3\n",
        "assert list(itertools.takewhile(nested, [1, 2, 4])) == [1, 2]\n",
        // An iterator that is changed while its source runs stays valid.
        "def restart():\n",
        "    yield 1\n",
        "    yield from itertools.islice(outer, 1)\n",
        "outer = itertools.chain(restart())\n",
        "assert next(outer) == 1\n",
        "try:\n",
        "    next(outer)\n",
        "    assert False\n",
        "except ValueError as error:\n",
        "    assert str(error) == 'generator already executing'\n",
    ));

    assert!(output.status.success(), "{}", diagnostic(&output));
}

#[test]
fn preserves_itertools_binding_restriction_and_predicate_errors() {
    for (source, expected) in [
        (
            "import itertools; itertools.count(1, 2, 3)",
            "TypeError: count() takes from 0 to 2 positional arguments but 3 were given",
        ),
        (
            "import itertools; itertools.cycle()",
            "TypeError: cycle expected 1 argument, got 0",
        ),
        (
            "import itertools; itertools.cycle(5)",
            "TypeError: 'int' object is not iterable",
        ),
        (
            "import itertools; itertools.repeat()",
            "TypeError: repeat() missing 1 required positional argument: 'object'",
        ),
        (
            "import itertools; list(itertools.chain([1], 2))",
            "TypeError: 'int' object is not iterable",
        ),
        (
            "import itertools; itertools.islice([1])",
            "TypeError: islice expected at least 2 arguments, got 1",
        ),
        (
            "import itertools; itertools.islice([1], 0, 1, 0)",
            "ValueError: Step for islice() must be a positive integer or None.",
        ),
        (
            "import itertools; itertools.takewhile(lambda x: x, 5)",
            "TypeError: 'int' object is not iterable",
        ),
        (
            "import itertools; itertools.dropwhile(lambda x: x)",
            "TypeError: dropwhile expected 2 arguments, got 1",
        ),
        (
            "import itertools; next(itertools.takewhile(lambda x: 1 / 0, [1]))",
            "ZeroDivisionError: float division by zero",
        ),
    ] {
        let output = run(source);
        assert_eq!(output.status.code(), Some(1), "{}", diagnostic(&output));
        assert!(
            text(&output.stderr).contains(expected),
            "{}",
            diagnostic(&output)
        );
        assert!(text(&output.stderr).contains("Python execution failed"));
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
