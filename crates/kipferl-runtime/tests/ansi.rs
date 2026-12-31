use std::process::{Command, Output};

#[test]
fn exposes_the_native_ansi_module_to_python() {
    let output = run("import ansi\n\
print(repr(ansi.reset()))\n\
print(repr(ansi.fg('red')))\n\
print(repr(ansi.fg('bright_red')))\n\
print(repr(ansi.fg(196)))\n\
print(repr(ansi.bg('#f50')))\n\
print(repr(ansi.rgb(1, 2, 3)))\n\
print(repr(ansi.rgb(1, 2, 3, True)))\n\
print(repr(ansi.bg(color=236) + ansi.rgb(r=1, g=2, b=3, bg=True)))\n\
print(repr(ansi.strikethrough()))");

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        text(&output.stdout),
        "'\\x1b[0m'\n\
'\\x1b[31m'\n\
'\\x1b[91m'\n\
'\\x1b[38;5;196m'\n\
'\\x1b[48;2;255;85;0m'\n\
'\\x1b[38;2;1;2;3m'\n\
'\\x1b[48;2;1;2;3m'\n\
'\\x1b[48;5;236m\\x1b[48;2;1;2;3m'\n\
'\\x1b[9m'\n"
    );
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn preserves_ansi_argument_errors() {
    for (source, expected) in [
        (
            "import ansi; ansi.fg()",
            "TypeError: fg() missing 1 required positional argument: 'color'",
        ),
        (
            "import ansi; ansi.fg('purple')",
            "ValueError: unknown color \"purple\", use a name such as 'red' or 'bright_red', or a hex code such as '#ff5500'",
        ),
        (
            "import ansi; ansi.bg(256)",
            "ValueError: a color number must be from 0 to 255",
        ),
        (
            "import ansi; ansi.rgb(1, 256, 3)",
            "ValueError: g must be from 0 to 255",
        ),
        (
            "import ansi; ansi.fg([])",
            "TypeError: color must be a string or int",
        ),
        (
            "import ansi; ansi.rgb('1', 2, 3)",
            "TypeError: r must be int",
        ),
        (
            "import ansi; ansi.bold(1)",
            "TypeError: bold() takes 0 positional arguments but 1 was given",
        ),
    ] {
        let output = run(source);
        assert_eq!(output.status.code(), Some(1));
        assert!(text(&output.stderr).contains(expected));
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
