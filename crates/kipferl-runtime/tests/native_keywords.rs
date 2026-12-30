//! Keyword arguments of the functions that the engine implements in C. The conformance cases cannot
//! use `compile` and `__import__`.
mod support;

use std::process::{Command, Output};
use support::cpython;

#[expect(
    clippy::expect_used,
    reason = "The test must fail if an interpreter cannot be started."
)]
fn run(program: &str, source: &str) -> Output {
    Command::new(program)
        .args(["-c", source])
        .output()
        .expect("run an interpreter")
}

#[test]
fn compile_and_import_take_their_arguments_by_name() {
    let source = r"
print(eval(compile(source='1 + 1', filename='x', mode='eval')))
print(eval(compile('2 + 2', 'x', mode='eval', dont_inherit=True)), eval(compile('3', 'x', 'eval', 0, True, optimize=1)))
print(__import__(name='os').name, __import__('os.path', fromlist=['join']).join('a', 'b'), __import__('os.path', level=0).name)
options = {'fromlist': ['join'], 'name': 'os.path'}
print(__import__(**options).join('c', 'd'))
for call in (
    lambda: compile('1', mode='eval'),
    lambda: compile('1', 'x', 'eval', foo=1),
    lambda: compile('1', 'x', 'eval', mode='exec'),
    lambda: __import__(level=0),
    lambda: __import__('os', foo=1),
):
    try:
        print(call())
    except TypeError as error:
        print(error)
";
    let output = run(env!("CARGO_BIN_EXE_pocketpy-kipferl"), source);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    assert_eq!(output.stdout, run(cpython(), source).stdout);
}
