use std::process::{Command, Output};

#[test]
fn passes_the_zig_statistics_compatibility_suite() {
    let output = run(include_str!("../../../tests/cpython/test_statistics.py"));

    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(text(&output.stdout).contains("Results: 28 passed, 0 failed, 0 skipped"));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn preserves_tuples_integer_results_and_mode_identity() {
    let output = run("import statistics\n\
assert statistics.mean((1, 2, 3)) == 2.0\n\
assert type(statistics.mean((1, 2, 3))) is int\n\
assert statistics.median((3, 1, 2)) == 2.0\n\
assert statistics.median([i for i in range(1001)]) == 500\n\
assert statistics.mode([1, 2, 1, 2]) == 1\n\
assert statistics.mode(['a', 'b', 'a']) == 'a'\n\
marker = (1, 2)\n\
assert statistics.mode([marker, marker]) is marker");

    assert!(output.status.success(), "{}", diagnostic(&output));
}

#[test]
fn reports_statistics_errors_like_cpython() {
    for (source, expected) in [
        (
            "import statistics as s; s.mean()",
            "TypeError: mean() missing 1 required positional argument: 'data'",
        ),
        (
            "import statistics as s; s.mean([])",
            "StatisticsError: mean requires at least one data point",
        ),
        (
            "import statistics as s; s.mean([1, 'x'])",
            "TypeError: can't convert type 'str' to numerator/denominator",
        ),
        (
            "import statistics as s; s.median([1, 'x'])",
            "TypeError: '<' not supported between instances of 'str' and 'int'",
        ),
        (
            "import statistics as s; s.median_low([])",
            "StatisticsError: no median for empty data",
        ),
        (
            "import statistics as s; s.variance([1])",
            "StatisticsError: variance requires at least two data points",
        ),
        (
            "import statistics as s; s.mode([])",
            "StatisticsError: no mode for empty data",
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
