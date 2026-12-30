//! Limits that a program can reach raise an error or do not exist, instead of ending the process.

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

// Classes have 16-bit numbers and are never freed. The error leaves room for native modules.
#[test]
fn too_many_classes_are_an_error() {
    // The small runtime has no sqlite3.
    let native = if cfg!(feature = "sqlite") {
        "import sqlite3"
    } else {
        "import json"
    };
    let output = run(&format!(
        "{}{native}\n{}",
        r"
from collections import namedtuple
from enum import Enum
from typing import NamedTuple, TypedDict
kept = []
def fill(make):
    try:
        for number in range(70_000):
            make()
        print('no limit')
    except RuntimeError as error:
        print(str(error).startswith('too many classes: a program can create about '))
def statement():
    class Point:
        pass
    kept.append(Point)
fill(statement)
for make in (lambda: namedtuple('Pair', 'a b'), lambda: Enum('Color', 'RED'),
             lambda: exec('class A(TypedDict): x: int'), lambda: exec('class B(NamedTuple): x: int')):
    fill(make)
print(len(kept) > 50_000, kept[-1]() is not None)
",
        r"
import random, itertools, io, re
print(next(itertools.count(5)), re.sub('a', 'b', 'aa'), random.Random(1).random() < 1)
"
    ));
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "True\nTrue\nTrue\nTrue\nTrue\nTrue True\n5 bb True\n"
    );
    assert!(output.stderr.is_empty(), "{output:?}");
}

// Every different keyword name is kept until the end, also names from untrusted JSON.
#[test]
fn hundreds_of_thousands_of_keyword_names_work() {
    let output = run(r"
import json
def count(**names):
    return len(names)
print(sum(count(**json.loads('{%s}' % ', '.join(f'\x22k{start + i}\x22: 1' for i in range(1000)))) for start in range(0, 300_000, 1000)))
print(count(**{f'n{i}': i for i in range(100_000)}))
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"300000\n100000\n");
    assert!(output.stderr.is_empty(), "{output:?}");
}

// The call resolves callables in a loop, so this must not run forever or use up the C stack.
#[test]
fn callables_that_lead_to_each_other_end_with_a_recursion_error() {
    let output = run(r"
class Loop:
    def __call__(self):
        pass
loop = Loop()
Loop.__call__ = loop
for items in ([], range(1000)):
    try:
        loop(*items)
    except RecursionError as error:
        print(error)
");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        output.stdout,
        b"maximum recursion depth exceeded while calling a Python object\n\
maximum recursion depth exceeded while calling a Python object\n"
    );
    assert!(output.stderr.is_empty(), "{output:?}");
}
