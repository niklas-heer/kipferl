use super::{Error, Mode, compile, find};

fn spans(pattern: &str, text: &str, flags: u32) -> Option<Vec<Option<(usize, usize)>>> {
    let characters = pattern.chars().collect::<Vec<_>>();
    let program = compile(&characters, true, flags).expect("valid pattern");
    let text = text.chars().collect::<Vec<_>>();
    find(&program, text.as_slice(), 0, text.len(), Mode::Search).map(|found| found.spans)
}

fn error(pattern: &str) -> (String, Option<usize>) {
    let characters = pattern.chars().collect::<Vec<_>>();
    match compile(&characters, true, 0) {
        Err(Error::Pattern { message, position }) => (message, position),
        other => panic!("expected a pattern error, got {other:?}"),
    }
}

// Expected values below were read from CPython 3.12.14.
#[test]
fn matches_lookaround_references_and_conditionals() {
    assert_eq!(
        spans(r"(?<=\$)\d+(?!\d|%)", "5% $42 $7%", 0),
        Some(vec![Some((4, 6))])
    );
    assert_eq!(
        spans(r"(\w)\1", "hello", 0),
        Some(vec![Some((2, 4)), Some((2, 3))])
    );
    assert_eq!(
        spans(r"^(<)?\w+(?(1)>|$)", "<tag>", 0),
        Some(vec![Some((0, 5)), Some((0, 1))])
    );
    assert_eq!(spans(r"^(<)?\w+(?(1)>|$)", "<tag", 0), None);
    assert_eq!(spans(r"(?>a+)ab", "aaab", 0), None);
    assert_eq!(spans(r"a++b", "aaab", 0), Some(vec![Some((0, 4))]));
    assert_eq!(
        spans(r"(?:(a)|b)*", "ab", 0),
        Some(vec![Some((0, 2)), Some((0, 1))])
    );
}

#[test]
fn folds_case_like_cpython() {
    assert_eq!(spans("(?i)straße", "STRAßE", 0), Some(vec![Some((0, 6))]));
    assert_eq!(spans("(?i)[a-z]", "\u{212a}", 0), Some(vec![Some((0, 1))]));
    assert_eq!(spans("(?ai)[a-z]", "\u{212a}", 0), None);
    assert_eq!(spans("(?i)ſ", "S", 0), Some(vec![Some((0, 1))]));
}

#[test]
fn reports_the_position_of_an_error() {
    assert_eq!(
        error("a(b"),
        ("missing ), unterminated subpattern".to_owned(), Some(1))
    );
    assert_eq!(error("*a"), ("nothing to repeat".to_owned(), Some(0)));
    assert_eq!(error("a**"), ("multiple repeat".to_owned(), Some(2)));
    assert_eq!(
        error("[z-a]"),
        ("bad character range z-a".to_owned(), Some(1))
    );
    assert_eq!(
        error("(?<=a*)b"),
        ("look-behind requires fixed-width pattern".to_owned(), None)
    );
    assert_eq!(
        error("(?P<1a>b)"),
        ("bad character in group name '1a'".to_owned(), Some(4))
    );
}

/// These take exponential time in a plain backtracking matcher.
#[test]
fn stays_fast_on_catastrophic_patterns() {
    let letters = "a".repeat(2_000);
    let started = std::time::Instant::now();
    assert_eq!(spans(r"^(a+)+$", &format!("{letters}b"), 0), None);
    assert_eq!(spans(r"^(a|a)*$", &format!("{letters}b"), 0), None);
    assert_eq!(spans(r"^(a|aa)+$", &format!("{letters}b"), 0), None);
    assert_eq!(spans(r"^(\w+\s?)*$", &format!("{letters}!"), 0), None);
    assert!(
        started.elapsed().as_secs() < 30,
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn rejects_deep_nesting_instead_of_overflowing_the_stack() {
    let characters = "(".repeat(100_000).chars().collect::<Vec<_>>();
    assert!(matches!(
        compile(&characters, true, 0),
        Err(Error::Recursion)
    ));
}
