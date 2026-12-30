//! Deeply nested documents must end with a Python error, also on a small stack.

#![cfg(target_os = "linux")]

use std::process::Command;
#[cfg(feature = "formats")]
use std::process::Output;

#[cfg(feature = "formats")]
const STACK_IN_KILOBYTES: u32 = 1024;

#[cfg(feature = "formats")]
#[expect(
    clippy::expect_used,
    reason = "The regression harness must fail if the child runtime cannot be launched."
)]
fn run_with_small_stack(source: &str) -> Output {
    Command::new("sh")
        .args(["-c", "ulimit -s \"$1\" && exec \"$2\" -c \"$3\"", "sh"])
        .arg(STACK_IN_KILOBYTES.to_string())
        .arg(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .arg(source)
        .output()
        .expect("run the runtime with a small stack")
}

#[cfg(feature = "formats")]
#[track_caller]
fn assert_succeeds(source: &str) {
    let output = run_with_small_stack(source);
    assert!(
        output.status.success(),
        "{:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(feature = "formats")]
#[test]
fn nested_kdl_is_an_error() {
    assert_succeeds(
        r##"
import kdl

deep = "a {" * 100 + "}" * 100
depth = 0
nodes = kdl.loads(deep)
while nodes:
    nodes = nodes[0]["children"]
    depth += 1
assert depth == 100

assert kdl.loads("/*" + "*" * 5000 + "*/ a") == kdl.loads("a")
assert kdl.loads("/*" * 5000 + "*/" * 5000 + "a // {{{") == kdl.loads("a")
assert len(kdl.loads('a "{" /* } */ {\n b #"}"#; }\n' * 2000)) == 2000

for text in [
    "a {" + deep + "}", "a {" * 3000 + "}" * 3000, "a {" * 100000, "{" * 3000, "}" * 3000, "a\n}" * 3000,
    "/- a {" * 3000 + "}" * 3000, "a /- {" * 30 + "}" * 30, 'a { "\\q }\n' * 3000, "/*" * 3000, 'a ]"x } "\n' * 3000,
]:
    try:
        kdl.loads(text)
    except ValueError as error:
        assert str(error).startswith("invalid KDL: "), error
    else:
        raise AssertionError(text[:20])

data = []
for _ in range(3000):
    data = [kdl.node("a", children=data)]
try:
    kdl.dumps(data)
except (ValueError, RecursionError):
    pass
else:
    raise AssertionError("dumps")
"##,
    );
}

#[cfg(feature = "formats")]
#[test]
fn other_nested_documents_are_errors() {
    assert_succeeds(
        r#"
import json, toml, tomllib, yaml
import xml.etree.ElementTree as ElementTree

for loads, text in [
    (yaml.safe_load, "[" * 20000 + "]" * 20000), (yaml.safe_load, "{a: " * 20000 + "1" + "}" * 20000), (yaml.safe_load, "- " * 20000),
    (yaml.safe_load, "\n".join([" " * depth + "a:" for depth in range(400)])),
    (tomllib.loads, "a = " + "[" * 20000 + "]" * 20000), (tomllib.loads, "a = " + "{a = " * 20000 + "1" + "}" * 20000),
    (tomllib.loads, ".".join(["a"] * 20000) + " = 1"), (tomllib.loads, "[" + ".".join(["a"] * 20000) + "]"),
    (json.loads, "[" * 20000 + "]" * 20000), (json.loads, '{"a":' * 20000 + "1" + "}" * 20000),
]:
    try:
        loads(text)
    except (ValueError, RecursionError):
        pass
    else:
        raise AssertionError(text[:20])

nested = {}
for _ in range(20000):
    nested = {"a": nested}
root = ElementTree.fromstring("<a>" * 20000 + "</a>" * 20000)
for dumps, value in [(json.dumps, nested), (yaml.dump, nested), (toml.dumps, nested), (ElementTree.tostring, root)]:
    try:
        dumps(value)
    except RecursionError:
        pass
    else:
        raise AssertionError(dumps)
"#,
    );
}

/// A repeat without progress must not collect one entry for every round.
#[test]
fn empty_regex_rounds_need_no_memory() {
    let source = r#"
import re

for pattern, text, span in [
    ("(?:a?){4000000000}", "a", (0, 1)), ("(?:a?){4000000000}b", "a", None), ("(?:a??){4000000000}b", "c", None),
    ("(?:(a)|b?){4000000000}", "ab", (0, 2)), ("(?:(?:a?){4000000000}){4000000000}", "aa", (0, 2)), ("(?:ab|){4000000000}", "a", (0, 0)),
    ("(?:(?=(a))){4000000000}a", "a", (0, 1)), ("(?:a?){4000000000,}?b", "aab", (0, 3)), ("(?:a?){4000000000}+", "aaa", (0, 3)),
]:
    match = re.match(pattern, text)
    assert (match and match.span()) == span, (pattern, match)
assert re.match("(?:(a)|b?){4000000000}", "ab").groups() == ("a",)
"#;
    let output = Command::new("sh")
        .args(["-c", "ulimit -v 1000000 && exec \"$1\" -c \"$2\"", "sh"])
        .arg(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .arg(source)
        .output();
    let output = output.unwrap_or_else(|error| panic!("cannot run the runtime: {error}"));
    assert!(
        output.status.success(),
        "{:?}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}
