//! A class has one base. Naming more, or a metaclass, must never pass silently.
//!
//! `pocketpy/kipferl/README.md` lists the bases that are allowed anyway.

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

fn assert_refused(source: &str, message: &str) {
    let output = run(source);
    assert!(!output.status.success(), "{source}\n{output:?}");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains(message), "{source}\n{errors}");
}

/// `bytearray` was accepted, but `B(b"x")` was a plain bytearray without the
/// methods of `B`.
#[test]
fn built_in_values_have_no_subclasses() {
    for base in [
        "bytearray",
        "bytes",
        "str",
        "int",
        "float",
        "complex",
        "tuple",
        "list",
        "bool",
        "range",
        "slice",
    ] {
        assert_refused(
            &format!("class B({base}): pass"),
            &format!("TypeError: type '{base}' is not an acceptable base type"),
        );
    }
}

#[test]
fn several_bases_are_refused() {
    let several = "TypeError: Kipferl does not support classes with several bases yet";
    for (source, names) in [
        (
            "class A: pass\nclass B: pass\nclass C(A, B): pass",
            "('C' has 'A' and 'B')",
        ),
        (
            "from abc import ABC\nclass A: pass\nclass C(A, ABC): pass",
            "('C' has 'A' and 'ABC')",
        ),
        (
            "from enum import Enum\nclass A: pass\nclass C(A, Enum): RED = 1",
            "('C' has 'A' and 'Enum')",
        ),
        (
            "class C(KeyError, AttributeError): pass",
            "('C' has 'KeyError' and 'AttributeError')",
        ),
        (
            "from typing import TypedDict\nclass A(TypedDict): x: int\nclass B: pass\nclass C(A, B): pass",
            "('C' has 'A' and 'B')",
        ),
    ] {
        assert_refused(source, &format!("{several} {names}"));
    }
}

#[test]
fn the_class_body_does_not_run_before_the_error() {
    let output = run("class A: pass\nclass B: pass\nclass C(A, B): print('body')");
    assert!(output.stdout.is_empty(), "{output:?}");
}

#[test]
fn metaclasses_are_refused() {
    let metaclass = "TypeError: Kipferl does not support metaclasses yet";
    for (source, names) in [
        (
            "class M: pass\nclass C(metaclass=M): pass",
            "('C' uses 'M')",
        ),
        (
            "class C(metaclass=lambda *arguments: 1): pass",
            "('C' uses a 'function' object)",
        ),
    ] {
        assert_refused(source, &format!("{metaclass} {names}"));
    }
}

#[test]
fn bases_that_add_nothing_are_allowed() {
    for source in [
        "class A: pass\nclass B(A): pass\nclass C(B, A, object): pass",
        "from abc import ABC\nclass A(ABC): pass\nclass C(A, ABC): pass",
        "from abc import ABC\nfrom typing import Generic, TypeVar\nclass C(ABC, Generic[TypeVar('T')]): pass",
        "from collections.abc import Sized\nfrom typing import Protocol\nclass C(Sized, Protocol): pass",
        "from typing import Generic, NamedTuple, TypeVar\nclass C(NamedTuple, Generic[TypeVar('T')]): x: int\nC(1)",
        "from typing import TypedDict\nclass A(TypedDict): x: int\nclass B(TypedDict): y: int\nclass C(A, B): pass",
        "class C(metaclass=type): pass",
    ] {
        let output = run(source);
        assert!(output.status.success(), "{source}\n{output:?}");
    }
}
