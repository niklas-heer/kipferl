//! Values that the engine makes itself, in a program that never imported their module.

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

fn printed(source: &str) -> String {
    let output = run(source);
    assert!(output.status.success(), "{source}\n{output:?}");
    assert!(output.stderr.is_empty(), "{source}\n{output:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// `array2d` gives positions of the type `vmath.vec2i`. The type did not exist until a program
/// imported `vmath`, so the first look at a position crashed.
#[test]
fn a_grid_gives_positions_without_vmath() {
    assert_eq!(
        printed(
            "import array2d\n\
             grid = array2d.array2d(2, 1, 'ab')\n\
             print(list(grid), grid.shape)\n\
             print(array2d.array2d(1, 2, lambda place: place).tolist())\n\
             print(list(grid[0:1, 0:1]), grid[0:1, 0:1].origin)"
        ),
        "[(vec2i(0, 0), 'ab'), (vec2i(1, 0), 'ab')] vec2i(2, 1)\n\
         [[vec2i(0, 0)], [vec2i(0, 1)]]\n\
         [(vec2i(0, 0), 'ab')] vec2i(0, 0)\n"
    );
}

/// `!=` reported success although the comparison had failed, and gave the pending exception as its
/// result.
#[test]
fn a_failed_comparison_of_vectors_is_an_error() {
    assert_eq!(
        printed(
            "import vmath\n\
             for value in (vmath.vec2(1, 2), vmath.vec3(1, 2, 3), vmath.vec2i(1, 2), \
                           vmath.vec3i(1, 2, 3), vmath.vec4i(1, 2, 3, 4), vmath.mat3x3(*range(9))):\n\
             \x20   for arguments in ((), (1, 2)):\n\
             \x20       try: print(value.__ne__(*arguments))\n\
             \x20       except TypeError: print('E', end='')\n\
             print(vmath.vec2(1, 2) != vmath.vec2(1, 3), vmath.vec2(1, 2) != 5)"
        ),
        "EEEEEEEEEEEETrue True\n"
    );
}

/// A whole-number vector divided by zero stopped the process.
#[test]
fn a_vector_divided_by_zero_is_an_error() {
    assert_eq!(
        printed(
            "import vmath\n\
             for value in (vmath.vec2i(1, 2), vmath.vec3i(1, 2, 3), vmath.vec4i(1, 2, 3, 4)):\n\
             \x20   for divide in (lambda: value // 0, lambda: value % 0):\n\
             \x20       try: print(divide())\n\
             \x20       except ZeroDivisionError as error: print(error)"
        ),
        "division by zero\n".repeat(6)
    );
}

/// The same value gives the same pickle, whatever was in the memory before.
#[test]
fn pickles_hold_no_old_memory() {
    let source = |before: &str| {
        format!(
            "import array, collections, datetime, enum, pickle\n\
             {before}\n\
             import array2d, vmath\n\
             class Colour(enum.Enum):\n\
             \x20   RED = 1\n\
             class Point:\n\
             \x20   def __init__(self): self.x = 1j\n\
             values = [None, True, 1, 2**62, 1.5, 1j, complex(0, -0.0), 'text', 'a' * 40, b'raw',\n\
             \x20   bytearray(b'raw'), (1, 2.5), [1, [2]], {{'k': 1j}}, {{1}}, frozenset({{2}}), range(3),\n\
             \x20   slice(1, 2), ..., NotImplemented, len, dict, Colour.RED, Point(),\n\
             \x20   collections.OrderedDict(a=1), collections.deque([1]), array.array('d', [1.5]),\n\
             \x20   datetime.datetime(2026, 1, 2), datetime.timedelta(1), ValueError('x', 1),\n\
             \x20   array2d.array2d(2, 1, 1j), vmath.vec2(1, 2), vmath.vec3i(1, 2, 3)]\n\
             for value in values:\n\
             \x20   for protocol in (0, 2, 5):\n\
             \x20       try: data = pickle.dumps(value, protocol).hex()\n\
             \x20       except Exception as error: data = type(error).__name__\n\
             \x20       print(type(value).__name__, protocol, data)"
        )
    };
    let clean = printed(&source("pass"));
    let used = printed(&source(
        "def fill(depth, *values):\n\
         \x20   return fill(depth - 1, *values) if depth else len(values)\n\
         fill(50, *(['some old text', 0x5555555555555555, 1.25e300, b'x' * 30, 'short'] * 9))\n\
         old = ['%x' % (number * 7919) for number in range(20000)]; del old",
    ));
    assert!(clean.contains("complex 5 "), "{clean}");
    assert_eq!(clean, used);
}
