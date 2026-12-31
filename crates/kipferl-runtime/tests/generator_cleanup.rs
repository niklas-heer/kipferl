//! Generators that stay suspended run their `finally` and `with` blocks at the end of a program.
//!
//! The expected text and exit status are those of `CPython` 3.12.

use std::process::{Command, Output};

#[expect(
    clippy::expect_used,
    reason = "The regression harness must fail if the child runtime cannot be launched."
)]
fn run(source: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", source])
        .output()
        .expect("run the runtime")
}

const GENERATORS: &str = "
import os, sys
def cleaning(name):
    try:
        yield name
    finally:
        print('finally', name)
def failing(error):
    try:
        yield
    finally:
        raise error
def stubborn():
    while True:
        try:
            yield
        finally:
            continue
";

/// Start generators, run `end`, and compare the exit status and the output.
fn check(generators: &str, end: &str, status: i32, stdout: &str) -> String {
    let source = format!(
        "{GENERATORS}\nkept = [{generators}]\nfor item in kept: next(item)\nprint('end')\n{end}\n"
    );
    let output = run(&source);
    assert_eq!(output.status.code(), Some(status), "{source}\n{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), stdout, "{source}");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn an_error_while_closing_is_reported_and_ignored() {
    let errors = check(
        "failing(ValueError('broken')), cleaning('a'), failing(SystemExit(9))",
        "",
        0,
        "end\nfinally a\n",
    );
    assert!(
        errors.starts_with("Exception ignored in: <generator object failing at 0x"),
        "{errors}"
    );
    assert_eq!(
        errors.matches("Exception ignored in").count(),
        2,
        "{errors}"
    );
    assert!(errors.contains("\nValueError: broken\n"), "{errors}");
    assert!(errors.contains("\nSystemExit: 9\n"), "{errors}");
    assert!(!errors.contains("GeneratorExit"), "{errors}");
}

#[test]
fn a_generator_that_yields_while_closing_is_left() {
    let errors = check("stubborn(), cleaning('a')", "", 0, "end\nfinally a\n");
    assert!(
        errors.contains("\nRuntimeError: generator ignored GeneratorExit\n"),
        "{errors}"
    );
    assert_eq!(
        errors.matches("Exception ignored in").count(),
        1,
        "{errors}"
    );
}

#[test]
fn the_exit_status_stays() {
    for (end, status, error) in [
        ("sys.exit(3)", 3, ""),
        ("raise ValueError('last')", 1, "ValueError: last"),
        ("sys.exit('message')", 1, "message"),
    ] {
        let errors = check("cleaning('a')", end, status, "end\nfinally a\n");
        assert!(errors.contains(error), "{end}: {errors}");
        assert!(!errors.contains("ignored"), "{end}: {errors}");
    }
}

#[test]
fn an_immediate_exit_runs_no_blocks() {
    check(
        "cleaning('a')",
        "sys.stdout.flush(); os._exit(4)",
        4,
        "end\n",
    );
}

#[cfg(unix)]
#[test]
fn a_forked_child_that_exits_immediately_runs_no_blocks() {
    check(
        "cleaning('a')",
        "sys.stdout.flush()\nchild = os.fork()\nif child == 0: os._exit(5)\nprint(os.waitstatus_to_exitcode(os.waitpid(child, 0)[1]))",
        0,
        "end\n5\nfinally a\n",
    );
}

#[test]
fn blocks_that_leave_new_generators_end() {
    let source = format!(
        "{GENERATORS}
count = 0
def again():
    global kept, count
    try:
        yield
    finally:
        count += 1
        if count < 50:
            kept = again()
            next(kept)
        else:
            print('last', count)
kept = again()
next(kept)
"
    );
    let output = run(&source);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"last 50\n");
}

#[test]
fn a_collection_closes_generators_in_a_loop_without_calls_to_collect() {
    let source = format!(
        "{GENERATORS}
closed = 0
def counting():
    global closed
    try:
        yield
    finally:
        closed += 1
for i in range(50000):
    for item in counting(): break
print(closed > 10000)
"
    );
    let output = run(&source);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"True\n");
}

/// `CPython` closes each generator as soon as the loop ends, so this has its own expectation.
#[test]
fn gc_collect_closes_unreachable_generators_only() {
    let source = format!(
        "{GENERATORS}
import gc
class Resource:
    def __enter__(self): pass
    def __exit__(self, kind, value, traceback): print('close', kind.__name__)
def managed():
    with Resource(): yield
def delegating():
    try:
        yield from cleaning('inner')
    finally:
        print('finally outer')
def without_blocks():
    yield
    print('never')
def use(generator):
    for value in generator: break
kept = cleaning('kept')
use(kept)
for make in (lambda: cleaning('first'), managed, delegating, without_blocks):
    use(make())
    gc.collect()
    print('collected')
use(cleaning('finished'))
unstarted = cleaning('unstarted')
del unstarted
gc.collect()
print('end')
"
    );
    let output = run(&source);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "finally first\ncollected\nclose GeneratorExit\ncollected\nfinally inner\nfinally outer\n\
         collected\ncollected\nfinally finished\nend\nfinally kept\n"
    );
}

/// A generator keeps only names of its function, not the closure.
#[test]
fn a_finished_generator_releases_its_closure() {
    let source = format!(
        "{GENERATORS}
import gc
def rows_of(name):
    reader = cleaning(name)
    def rows():
        yield next(reader)
    return rows()
closed, finished = rows_of('closed'), rows_of('finished')
next(closed)
closed.close()
gc.collect()
print('after close')
list(finished)
gc.collect()
print('after the last value')
print(closed.__name__, finished.__qualname__)
"
    );
    let output = run(&source);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "finally closed\nafter close\nfinally finished\nafter the last value\n\
         rows rows_of.<locals>.rows\n"
    );
}
