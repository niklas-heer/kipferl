//! The methods of numbers and exceptions against the reference Python.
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

fn matches_cpython(source: &str) {
    let output = run(env!("CARGO_BIN_EXE_pocketpy-kipferl"), source);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    assert_eq!(output.stdout, run(cpython(), source).stdout);
}

#[test]
fn numbers_have_the_methods_of_cpython() {
    matches_cpython(
        r"
for number in (5, -5, 0, 2 ** 62, True, False, 2.5, -0.0, 1e15):
    print(number.real, number.imag, number.conjugate(), number.as_integer_ratio(), number.is_integer())
    print(number.__int__() if abs(number) < 1e9 else '', number.__bool__(), number.__neg__(), number.__abs__())
for number in (5, -300, True):
    print(number.bit_length(), number.bit_count(), number.to_bytes(4, 'little', signed=True))
print(int.from_bytes(bytearray(b'\xff\x01'), 'little'), int.from_bytes(b'\xff', signed=True), bool.from_bytes(b'\x02'))
",
    );
}

#[test]
fn hexadecimal_floats_round_as_in_cpython() {
    matches_cpython(
        r"
for text in ('0x1.00000000000008p0', '0x1.00000000000018p0', '0x1p-1075', '0x1.8p-1075', '0x1.fffffffffffff8p1023', '0x', '-inf', ' 1.8 '):
    try:
        value = float.fromhex(text)
        print(repr(value), value.hex())
    except (ValueError, OverflowError) as error:
        print(type(error).__name__, error)
",
    );
}

#[test]
fn exceptions_take_notes_and_import_errors_take_names() {
    matches_cpython(
        r"
error = ValueError('a')
error.add_note('one')
error.add_note('two')
print(error.__notes__, error.with_traceback(None) is error)
error = ImportError('a', name='b', path='c')
print(error.name, error.path, error.msg, error.args, error)
",
    );
}

#[test]
fn a_class_named_bytearray_holds_no_bytes() {
    matches_cpython(
        r"
class bytearray:
    def __bytes__(self):
        return 5
    def __add__(self, other):
        return 'own +'
    def __mul__(self, other):
        return 'own *'
class Right:
    def __radd__(self, other):
        return 'right +'
    __rmul__ = __radd__
print(bytearray() + Right(), bytearray() * Right())
for convert in (int, float):
    try:
        print(convert(bytearray()))
    except TypeError as error:
        print(error)
",
    );
}
