//! Work on deeply nested containers must end with an error, not use up the memory.

#![cfg(target_os = "linux")]

use std::process::{Command, Output};

/// Run a script with at most this much address space.
const LIMIT_IN_KILOBYTES: u32 = 300_000;

#[expect(
    clippy::expect_used,
    reason = "The regression harness must fail if the child runtime cannot be launched."
)]
fn run_with_little_memory(source: &str) -> Output {
    Command::new("sh")
        .args(["-c", "ulimit -v \"$1\" && exec \"$2\" -c \"$3\"", "sh"])
        .arg(LIMIT_IN_KILOBYTES.to_string())
        .arg(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .arg(source)
        .output()
        .expect("run the runtime with a memory limit")
}

#[test]
fn nested_containers_need_little_memory() {
    let output = run_with_little_memory(
        r#"
import copy, pickle

def nested(wrap, depth):
    value = wrap(1)
    for _ in range(depth):
        value = wrap(value)
    return value

WRAPS = [
    lambda value: [value],
    lambda value: (value,),
    lambda value: {1: value},
    lambda value: slice(value),
    lambda value: ValueError(value),
    lambda value: frozenset([value]),
]
ACTIONS = [repr, str, lambda value: f"{value}", lambda value: "%s" % (value,)]

for wrap in WRAPS:
    assert len(repr(nested(wrap, 4000))) > 8000
    deep = nested(wrap, 60000)
    for action in ACTIONS:
        try:
            action(deep)
        except RecursionError as error:
            assert str(error).startswith("maximum recursion depth exceeded"), error
        else:
            raise AssertionError("no error")

for wrap in WRAPS[:3]:
    left = nested(wrap, 60000)
    right = nested(wrap, 60000)
    for action in [lambda: left == right, lambda: copy.deepcopy(left), lambda: pickle.dumps(left)]:
        try:
            action()
        except RecursionError:
            pass
        else:
            raise AssertionError("no error")

endless = []
endless.append(endless)
again = pickle.loads(pickle.dumps(endless))
assert again[0] is again
print("done")
"#,
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "done\n",
        "{output:?}"
    );
    assert!(output.status.success(), "{output:?}");
}

#[test]
fn a_recursion_error_leaves_no_mark_behind() {
    let output = run_with_little_memory(
        r#"
from collections import OrderedDict

def nested(depth):
    value = OrderedDict()
    for _ in range(depth):
        value = OrderedDict(a=value)
    return value

# `repr` marks what it prints at the moment. A mark that stays makes the next text too short.
finished = 0
for depth in list(range(480, 520)) * 5:
    try:
        text = repr(nested(depth))
    except RecursionError:
        continue
    finished += 1
    assert text == "OrderedDict({'a': " * depth + "OrderedDict()" + "})" * depth, depth
print(0 < finished < 200)
"#,
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "True\n",
        "{output:?}"
    );
}

#[test]
fn a_long_chain_of_powers_is_a_syntax_error() {
    let output = run_with_little_memory(
        r#"
try:
    eval("1 ** " * 200000 + "1")
except SyntaxError as error:
    print(error)
"#,
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "too many nested expressions (<string>, line 1)\n",
        "{output:?}"
    );
}
