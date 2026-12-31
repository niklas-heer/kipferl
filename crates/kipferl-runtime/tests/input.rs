use std::fs::File;
use std::io::Write;
use std::mem::MaybeUninit;
use std::os::fd::FromRawFd;
use std::process::{Command, Output, Stdio};
use std::ptr;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

static PTY_TEST_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn selection_byte_streams_match_the_zig_runtime() {
    let output = run(
        "import input; print(repr(input.select('Pick:', ['A', 'B'], default=1)))",
        "enter",
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        output.stdout,
        "\x1b[36m\x1b[1m? \x1b[0mPick:\n\x1b[?25l    A\n\x1b[36m  ❯ B\x1b[0m\n\x1b[?25h'B'\n"
            .as_bytes()
    );
    assert!(output.stderr.is_empty());

    let output = run(
        "import input; print(repr(input.select('Pick:', ['A', 'B'])))",
        "down,enter",
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        output.stdout,
        "\x1b[36m\x1b[1m? \x1b[0mPick:\n\x1b[?25l\x1b[36m  ❯ A\x1b[0m\n    B\n\x1b[2A\x1b[2K\r    A\n\x1b[2K\r\x1b[36m  ❯ B\x1b[0m\n\x1b[?25h'B'\n".as_bytes()
    );

    let output = run(
        "import input; print(repr(input.select('Pick:', ['A', 'B'])))",
        "escape",
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(output.stdout.ends_with(b"\x1b[?25hNone\n"));
}

#[test]
fn builtin_input_raises_eof_error_instead_of_looping_on_closed_input() {
    let code = "while True:\n    if input() == 'quit':\n        break";
    let output = read_lines(code, b"hello\n");
    assert_eq!(output.status.code(), Some(1), "{}", diagnostic(&output));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("\nEOFError: EOF when reading a line\n"),
        "{}",
        diagnostic(&output)
    );
}

#[test]
fn builtin_input_ends_a_line_at_a_line_feed_only_and_keeps_the_last_line() {
    let code = "lines = []\ntry:\n    while True:\n        lines.append(input())\nexcept EOFError as error:\n    print(lines, error)\n    print(isinstance(error, Exception))";
    for (stdin, expected) in [
        // CPython translates the line ends of standard input on Windows only.
        (&b"a\r\nb\r\n\r\nc\r\n"[..], r"['a\r', 'b\r', '\r', 'c\r']"),
        (b"a\n\nunterminated", "['a', '', 'unterminated']"),
        (b"a\rb\r\rc\r", r"['a\rb\r\rc\r']"),
        (b"", "[]"),
    ] {
        let output = read_lines(code, stdin);
        assert!(output.status.success(), "{}", diagnostic(&output));
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            format!("{expected} EOF when reading a line\nTrue\n")
        );
    }
}

#[expect(
    clippy::expect_used,
    clippy::panic,
    reason = "A runtime that cannot be driven, or never finishes, must fail the test"
)]
fn read_lines(code: &str, stdin: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", code])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start runtime");
    child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(stdin)
        .expect("write input");
    // A regression loops forever, so give the process a bounded time to end.
    for _ in 0..1000 {
        if child.try_wait().expect("poll runtime").is_some() {
            return child.wait_with_output().expect("collect output");
        }
        thread::sleep(Duration::from_millis(10));
    }
    child.kill().expect("stop runtime");
    panic!("input() did not finish after its input ended");
}

#[test]
fn accepts_the_input_test_key_variable() {
    let output = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .env_remove("NO_COLOR")
        .args([
            "-c",
            "import input; print(repr(input.confirm('Continue?')))",
        ])
        .env("KIPFERL_TEST_KEYS", "y")
        .output()
        .expect("run with test-key variable");

    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(output.stdout.ends_with(b"True\n"));
}

// Each interaction receives input that ends before it completes, with nothing
// typed into a text prompt.
const ENDED_INPUT_CASES: [(&str, &str, &str); 5] = [
    (
        "import input; print(repr(input.prompt('Name:', 'anon')))",
        "backspace",
        "'anon'\n",
    ),
    (
        "import input; print(repr(input.password('Secret:')))",
        "backspace",
        "''\n",
    ),
    (
        "import input; print(repr(input.select('Pick:', ['A', 'B'])))",
        "down",
        "None\n",
    ),
    (
        "import input; print(repr(input.multiselect('Pick:', ['A', 'B'])))",
        "space",
        "[]\n",
    ),
    (
        "import input; print(repr(input.confirm('Continue?')))",
        "x",
        "False\n",
    ),
];

// A text prompt whose input ends after some characters accepts them as its
// final line, as a missing trailing newline would suggest.
const FINAL_LINE_CASES: [(&str, &str, &str); 2] = [
    (
        "import input; print(repr(input.prompt('Name:', 'anon')))",
        "alice",
        "'alice'\n",
    ),
    (
        "import input; print(repr(input.password('Secret:')))",
        "s3cret",
        "'s3cret'\n",
    ),
];

fn injected_keys(text: &str) -> String {
    text.chars().map(String::from).collect::<Vec<_>>().join(",")
}

// Interactions end once their input ends instead of polling it forever.
#[test]
fn interactions_end_when_injected_keys_run_out() {
    let final_lines = FINAL_LINE_CASES
        .iter()
        .map(|(source, text, expected)| (*source, injected_keys(text), *expected));
    let cases = ENDED_INPUT_CASES
        .iter()
        .map(|(source, keys, expected)| (*source, (*keys).to_owned(), *expected))
        .chain(final_lines);
    for (source, keys, expected) in cases {
        let output = run(source, &keys);
        assert!(output.status.success(), "{}", diagnostic(&output));
        assert!(
            output.stdout.ends_with(expected.as_bytes()),
            "{}",
            diagnostic(&output)
        );
    }
}

// Without a controlling terminal (CI, cron, `ssh` without `-t`), the runtime
// reads stdin; at end of file it must finish rather than spin at full CPU.
#[test]
fn interactions_end_at_end_of_stdin_without_a_terminal() {
    let ended = ENDED_INPUT_CASES
        .iter()
        .map(|(source, _, expected)| (*source, "", *expected));
    let final_lines = FINAL_LINE_CASES.iter().copied();
    for (source, stdin, expected) in ended.chain(final_lines) {
        let (finished, output) = run_without_terminal(source, stdin.as_bytes());
        assert!(finished, "{source} kept waiting at end of input");
        assert!(output.status.success(), "{}", diagnostic(&output));
        assert!(
            output.stdout.ends_with(expected.as_bytes()),
            "{}",
            diagnostic(&output)
        );
    }
}

#[test]
fn choices_can_be_any_value_and_defaults_are_texts_or_indexes() {
    let output = run(
        "import input\n\
print(repr(input.select('Pick:', [1, 'two', None], default='two')))\n\
print(repr(input.select('Pick:', [1, 'two', None])))\n\
print(repr(input.multiselect('Pick:', (1, 'two', None), defaults=['1', 2])))\n\
print(len(input.multiselect('Pick:', list(range(300)), defaults=[299])))",
        "enter,enter,enter,enter",
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
    let shown = text(&output.stdout);
    for expected in ["h'two'\n", "h1\n", "h[1, None]\n", "◉ 299"] {
        assert!(shown.contains(expected), "{expected}: {shown}");
    }
}

// Letters outside ASCII were ignored, and an arrow key cancelled the question.
#[test]
fn text_prompts_take_every_letter_and_skip_other_keys() {
    for (typed, expected) in [
        ("Müller 界🙂\n", "'Müller 界🙂'\n"),
        ("ab\x1b[D\x1b[1;5Cc\x1bOA\n", "'abc'\n"),
        ("Zoë\x7f\x7fe\n", "'Ze'\n"),
    ] {
        for function in ["prompt", "password"] {
            let source = format!("import input; print(repr(input.{function}('Name:')))");
            let (finished, output) = run_without_terminal(&source, typed.as_bytes());
            assert!(
                finished && output.status.success(),
                "{}",
                diagnostic(&output)
            );
            assert!(
                output.stdout.ends_with(expected.as_bytes()),
                "{}",
                diagnostic(&output)
            );
        }
    }
}

// The rest of a long pasted text answered the next question.
#[test]
fn a_long_text_never_answers_the_next_question() {
    let typed = format!("{}\nn\n", "y".repeat(70_000));
    let (finished, output) = run_without_terminal(
        "import input; print(len(input.password('Key:')), input.confirm('Sure?'))",
        typed.as_bytes(),
    );
    assert!(
        finished && output.status.success(),
        "{}",
        diagnostic(&output)
    );
    assert!(
        output.stdout.ends_with(b"65536 False\n"),
        "{}",
        diagnostic(&output)
    );
}

// A character of several bytes went over the limit.
/// Sends `keys` at once to a question that reads a terminal but writes to a
/// pipe, so that it does not draw the list with Ratatui.
#[expect(
    clippy::expect_used,
    reason = "This test-only helper fails the test immediately when its explicitly described process or fixture setup fails."
)]
fn run_with_terminal_input(source: &str, keys: &[u8]) -> Output {
    let (master, slave) = open_pty();
    let child = without_terminal(source)
        .stdin(Stdio::from(duplicate_file(slave.0)))
        .spawn()
        .expect("start runtime");
    for _ in 0..1_000 {
        if terminal_settings(slave.0).c_lflag & libc::ICANON == 0 {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    write_descriptor(master.0, keys);
    child.wait_with_output().expect("collect runtime")
}

// The read of eight bytes ended with an Escape, which cancelled the question.
#[test]
fn a_key_can_start_anywhere_in_what_arrives() {
    let _pty_guard = PTY_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for before in 0..10_usize {
        let choice = ["A", "B", "C"][before.saturating_add(1) % 3];
        for (question, filler, end, expected) in [
            (
                "select('?', ['A', 'B', 'C'])",
                "j",
                "\r",
                format!("'{choice}'\n"),
            ),
            (
                "multiselect('?', ['A', 'B', 'C'])",
                "j",
                " \r",
                format!("['{choice}']\n"),
            ),
            ("confirm('?')", "z", "y", "True\n".to_owned()),
        ] {
            let source = format!("import input; print(repr(input.{question}))");
            let keys = format!("{}\x1b[B{end}", filler.repeat(before));
            let (_, piped) = run_without_terminal(&source, keys.as_bytes());
            for output in [piped, run_with_terminal_input(&source, keys.as_bytes())] {
                assert!(
                    text(&output.stdout).ends_with(&expected),
                    "{before} {question}: {}",
                    diagnostic(&output)
                );
            }
        }
    }
}

#[test]
fn a_question_leaves_the_rest_of_a_pipe_to_the_next_one() {
    for (source, keys, expected) in [
        (
            "input.select('?', ['A', 'B']), input.prompt('?')",
            "\x1b[B\rname\n",
            "('B', 'name')\n",
        ),
        (
            "input.prompt('?', 'd'), input.confirm('?')",
            "\x1by",
            "('d', True)\n",
        ),
        (
            "input.confirm('?'), input.prompt('?')",
            "\x1bname\n",
            "(False, 'name')\n",
        ),
    ] {
        let (_, output) =
            run_without_terminal(&format!("import input; print(({source}))"), keys.as_bytes());
        assert!(
            text(&output.stdout).ends_with(expected),
            "{}",
            diagnostic(&output)
        );
    }
}

// The question waited for the byte after the Escape.
#[test]
fn an_escape_ends_a_question_while_the_pipe_stays_open() {
    for question in [
        "select('?', ['A'])",
        "confirm('?')",
        "prompt('?')",
        "password('?')",
    ] {
        let mut child = without_terminal(&format!("import input; input.{question}"))
            .stdout(Stdio::null())
            .spawn()
            .expect("start runtime");
        let mut keys = child.stdin.take().expect("piped stdin");
        std::io::Write::write_all(&mut keys, b"\x1b").expect("send Escape");
        let finished = (0..1_000).any(|_| {
            thread::sleep(Duration::from_millis(5));
            child.try_wait().expect("poll runtime").is_some()
        });
        drop(keys);
        assert!(finished, "{question}");
    }
}

#[test]
fn a_question_without_choices_ignores_its_default() {
    let output = run(
        "import input\n\
print(input.select('?', [], default=99), input.select('?', [], default='x'))\n\
print(input.multiselect('?', [], defaults=[99]))",
        "",
    );
    assert_eq!(text(&output.stdout), "None None\n[]\n");
}

#[test]
fn a_default_of_a_prompt_can_be_any_value() {
    let output = run(
        "import input; print(repr(input.prompt('Port:', default=8080)))",
        "enter",
    );
    assert!(
        text(&output.stdout).contains("(8080)"),
        "{}",
        diagnostic(&output)
    );
    assert!(
        text(&output.stdout).ends_with("'8080'\n"),
        "{}",
        diagnostic(&output)
    );
}

#[test]
fn a_text_never_gets_longer_than_its_limit() {
    for (typed, expected) in [
        (format!("{}🙂b", "y".repeat(65_535)), "65535 y"),
        (format!("{}🙂b", "y".repeat(65_532)), "65536 🙂"),
        (format!("{}🙂\x7fb", "y".repeat(65_535)), "65535 b"),
    ] {
        let (_, output) = run_without_terminal(
            "import input; key = input.password('Key:'); print(len(key.encode()), key[-1])",
            format!("{typed}\n").as_bytes(),
        );
        assert!(
            text(&output.stdout).ends_with(&format!("{expected}\n")),
            "{expected}: {}",
            text(&output.stderr)
        );
    }
}

#[test]
fn questions_come_after_what_the_program_printed() {
    let output = run("import input; print('first'); input.confirm('Sure?')", "y");
    assert!(
        text(&output.stdout).starts_with("first\n"),
        "{}",
        diagnostic(&output)
    );
}

// make, git hooks and CI runners pass open descriptors to their children. What
// they hold must never answer a question.
#[test]
fn an_inherited_descriptor_never_answers_a_question() {
    use std::os::unix::process::CommandExt;

    let mut command = Command::new("sh");
    command
        .args([
            "-c",
            "exec 3<&0 0</dev/null; \"$0\" -c \"$1\"; cat <&3",
            env!("CARGO_BIN_EXE_pocketpy-kipferl"),
            "import input; print(input.confirm('Deploy?', default=False))",
        ])
        .env_remove("KIPFERL_TEST_KEYS")
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // SAFETY: setsid is async-signal-safe; without a controlling terminal the
    // question cannot wait for the person who runs the tests.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command
        .spawn()
        .expect("start input runtime with an open descriptor 3");
    let mut other = child.stdin.take().expect("descriptor 3 of the child");
    other.write_all(b"y\n").expect("write to descriptor 3");
    drop(other);
    let output = child.wait_with_output().expect("collect input runtime");
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(
        text(&output.stdout).ends_with("False\ny\n"),
        "the runtime read descriptor 3: {}",
        diagnostic(&output)
    );
}

/// A runtime that has only its standard input to read keys from.
fn without_terminal(source: &str) -> Command {
    use std::os::unix::process::CommandExt;

    let mut command = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"));
    command
        .args(["-c", source])
        .env_remove("KIPFERL_TEST_KEYS")
        .env_remove("NO_COLOR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // SAFETY: setsid is async-signal-safe; it detaches the child from the
    // controlling terminal so /dev/tty cannot be opened.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command
}

/// Run detached from the controlling terminal with `stdin` as the whole input,
/// killing the runtime if it is still waiting after ten seconds.
#[expect(
    clippy::expect_used,
    reason = "This test-only helper fails the test immediately when the detached runtime cannot be started, fed or collected."
)]
fn run_without_terminal(source: &str, stdin: &[u8]) -> (bool, Output) {
    use std::io::Write;

    let mut child = without_terminal(source)
        .spawn()
        .expect("start detached input runtime");
    // The input fits the pipe buffer; closing it marks the end of input.
    let mut input = child.stdin.take().expect("detached child stdin");
    input.write_all(stdin).expect("write detached child stdin");
    drop(input);
    let mut finished = false;
    for _ in 0..1_000 {
        if child.try_wait().expect("poll detached child").is_some() {
            finished = true;
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    if !finished {
        let _ = child.kill();
    }
    let output = child.wait_with_output().expect("collect detached child");
    (finished, output)
}

#[test]
fn multiselect_byte_stream_and_defaults_match_the_zig_runtime() {
    let output = run(
        "import input; print(repr(input.multiselect('Pick:', ['A', 'B'], defaults=['B'])))",
        "space,down,space,enter",
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        output.stdout,
        "\x1b[36m\x1b[1m? \x1b[0mPick:\x1b[2m (space to toggle, enter to confirm)\x1b[0m\n\x1b[?25l\x1b[36m  ○ A\x1b[0m\n  ◉ B\n\x1b[2A\x1b[2K\r\x1b[36m  ◉ A\x1b[0m\n\x1b[2K\r  ◉ B\n\x1b[2A\x1b[2K\r  ◉ A\n\x1b[2K\r\x1b[36m  ◉ B\x1b[0m\n\x1b[2A\x1b[2K\r  ◉ A\n\x1b[2K\r\x1b[36m  ○ B\x1b[0m\n\x1b[?25h['A']\n".as_bytes()
    );
    assert!(output.stderr.is_empty());

    let output = run(
        "import input; print(repr(input.multiselect('Pick:', ['A', 'B'])))",
        "space,escape",
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(output.stdout.ends_with(b"\x1b[?25h[]\n"));
}

#[test]
fn confirm_prompt_and_password_match_the_zig_runtime() {
    let output = run(
        "import input; print(repr(input.confirm('Sure?', default=False)))",
        "enter",
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        output.stdout,
        b"\x1b[36m\x1b[1m? \x1b[0mSure? \x1b[2m(y/N)\x1b[0m \x1b[36mNo\x1b[0m\nFalse\n"
    );

    let output = run(
        "import input; print(repr(input.prompt('Name:', default='X')))",
        "h,e,l,l,o,backspace,!,enter",
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        output.stdout,
        b"\x1b[36m\x1b[1m? \x1b[0mName:\x1b[2m (X)\x1b[0m hello\x08 \x08!\n'hell!'\n"
    );

    let output = run(
        "import input; print(repr(input.prompt('Name:', default='X')))",
        "escape",
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        output.stdout,
        b"\x1b[36m\x1b[1m? \x1b[0mName:\x1b[2m (X)\x1b[0m \n'X'\n"
    );

    let output = run(
        "import input; print(repr(input.password('Pass:')))",
        "s,e,c,r,e,t,backspace,!,enter",
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(output.stdout, b"\x1b[36m\x1b[1m? \x1b[0mPass: \n'secre!'\n");
}

#[test]
fn supports_empty_sequences_tuples_and_keyword_defaults() {
    let output = run(
        "import input\n\
assert input.select('Pick:', []) is None\n\
assert input.multiselect('Pick:', ()) == []\n\
print(repr(input.select('Pick:', ('A', 'B'), default=1)))",
        "enter",
    );
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(output.stdout.ends_with(b"'B'\n"));
    assert!(output.stderr.is_empty());
}

#[test]
fn preserves_binding_and_argument_errors() {
    for (source, expected) in [
        (
            "import input; input.select('x')",
            "TypeError: select() missing 1 required positional argument: 'choices'",
        ),
        (
            "import input; input.select(1, [])",
            "TypeError: prompt must be a string",
        ),
        (
            "import input; input.select('x', [], 0, 1)",
            "TypeError: select() takes from 2 to 3 positional arguments but 4 were given",
        ),
        (
            "import input; input.select('x', [], nope=1)",
            "TypeError: 'nope' is an invalid keyword argument for select()",
        ),
        (
            "import input; input.select('x', 'AB')",
            "TypeError: choices must be a list or tuple, not str",
        ),
        (
            "import input; input.select('x', ['A'], default='B')",
            "ValueError: default \"B\" is not one of the choices",
        ),
        (
            "import input; input.select('x', ['A', 'B'], default=2)",
            "ValueError: default 2 is not the index of a choice",
        ),
        (
            "import input; input.select('x', ['A', 'B'], default=-1)",
            "ValueError: default -1 is not the index of a choice",
        ),
        (
            "import input; input.multiselect('x', ['A'], [-1])",
            "ValueError: default -1 is not the index of a choice",
        ),
        (
            "import input; input.multiselect('x', ['A'], ['B'])",
            "ValueError: default \"B\" is not one of the choices",
        ),
        (
            "import input; input.multiselect('x', ['A'], [1])",
            "ValueError: default 1 is not the index of a choice",
        ),
        (
            "import input; input.multiselect('x', ['A'], 'A')",
            "TypeError: defaults must be a list or tuple, not str",
        ),
        (
            "import input; input.multiselect(1, [])",
            "TypeError: prompt must be a string",
        ),
        (
            "import input; input.confirm(1)",
            "TypeError: prompt must be a string",
        ),
        (
            "import input; input.prompt(1)",
            "TypeError: message must be a string",
        ),
        (
            "import input; input.password(1)",
            "TypeError: message must be a string",
        ),
        (
            "import input; input.password()",
            "TypeError: password() missing 1 required positional argument: 'message'",
        ),
        (
            "import input; input.password('x', 1)",
            "TypeError: password() takes 1 positional argument but 2 were given",
        ),
    ] {
        let output = run(source, "enter");
        assert_eq!(output.status.code(), Some(1), "{}", diagnostic(&output));
        assert!(
            text(&output.stderr).contains(expected),
            "{}",
            diagnostic(&output)
        );
        assert!(text(&output.stderr).starts_with("Traceback (most recent call last):\n"));
    }
}

#[test]
fn restores_real_terminal_settings_after_interaction() {
    let _pty_guard = PTY_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (master, slave) = open_pty();
    let original = terminal_settings(slave.0);
    // SAFETY: duplicating a valid descriptor creates an independently owned
    // descriptor, which `File` closes after the child has inherited it.
    let child_stdin = unsafe { libc::dup(slave.0) };
    assert!(child_stdin >= 0, "duplicate PTY slave");
    // SAFETY: `child_stdin` is a newly duplicated, owned descriptor.
    let child_stdin = unsafe { File::from_raw_fd(child_stdin) };

    let child = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .env_remove("NO_COLOR")
        .args([
            "-c",
            "import input; print(repr(input.confirm('Continue?')))",
        ])
        .env_remove("KIPFERL_TEST_KEYS")
        .stdin(Stdio::from(child_stdin))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start input runtime on a PTY");

    let mut raw_was_observed = false;
    for _ in 0..100 {
        let current = terminal_settings(slave.0);
        if current.c_lflag & (libc::ECHO | libc::ICANON | libc::ISIG | libc::IEXTEN) == 0 {
            raw_was_observed = true;
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert!(raw_was_observed, "child never enabled raw mode");

    // SAFETY: `master` is a valid PTY descriptor and the byte remains alive
    // for the duration of the write.
    assert_eq!(unsafe { libc::write(master.0, b"y".as_ptr().cast(), 1) }, 1);
    let output = child.wait_with_output().expect("wait for input runtime");
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(output.stdout.ends_with(b"True\n"));

    let restored = terminal_settings(slave.0);
    assert_eq!(restored.c_iflag, original.c_iflag);
    assert_eq!(restored.c_oflag, original.c_oflag);
    assert_eq!(restored.c_cflag, original.c_cflag);
    assert_eq!(restored.c_lflag, original.c_lflag);
    assert_eq!(restored.c_cc, original.c_cc);
}

#[test]
fn ratatui_select_renders_in_a_real_terminal_and_restores_it() {
    let output = run_ratatui_in_pty(
        "import input; print(repr(input.select('Choose:', ['Build', 'Test', 'Deploy'])))",
        "[Enter] select",
        &[b"j\r"],
    );
    assert!(output.contains('╭') && output.contains('╯'), "{output:?}");
    assert!(output.contains("[Enter] select"), "{output:?}");
    assert!(output.contains("'Test'"), "{output:?}");
    // The list goes away, and the next output starts where it stood.
    assert!(
        output.contains("\x1b[1;1H\x1b[J"),
        "the list stays: {output:?}"
    );
    assert!(
        output.contains("Choose: \x1b[36mTest\x1b[0m\r\n'Test'"),
        "{output:?}"
    );
}

// The Escape at the start of a slow arrow key cancelled the list.
#[test]
fn a_list_takes_an_arrow_key_that_arrives_in_parts() {
    let output = run_ratatui_in_pty(
        "import input; print(repr(input.select('Choose:', ['Build', 'Test', 'Deploy'])))",
        "[Enter] select",
        &[b"\x1b", b"[B", b"\x1b", b"[", b"B", b"\x1bO", b"A", b"\r"],
    );
    assert!(output.contains("'Test'"), "{output:?}");
    let output = run_ratatui_in_pty(
        "import input; print(repr(input.select('Choose:', ['Build', 'Test'])))",
        "[Enter] select",
        &[b"\x1b"],
    );
    assert!(output.contains("cancelled"), "{output:?}");
}

#[test]
fn ratatui_multiselect_handles_batched_keys_in_a_real_terminal() {
    let output = run_ratatui_in_pty(
        "import input; print(repr(input.multiselect('Features:', ['Logging', 'HTTP', 'Config'])))",
        "[Space] toggle",
        &[b" j \r"],
    );
    assert!(output.contains("[Space] toggle"), "{output:?}");
    assert!(output.contains("['Logging', 'HTTP']"), "{output:?}");
    assert!(
        output.contains("Features: \x1b[36mLogging, HTTP\x1b[0m"),
        "{output:?}"
    );
}
#[expect(
    clippy::expect_used,
    reason = "This test-only helper fails the test immediately when its explicitly described process or fixture setup fails."
)]
fn run_ratatui_in_pty(source: &str, ready: &str, keys: &[&[u8]]) -> String {
    let _pty_guard = PTY_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (master, slave) = open_pty();
    let original = terminal_settings(slave.0);
    set_terminal_size(master.0, 80, 24);
    set_nonblocking(master.0);

    let child_stdin = duplicate_file(slave.0);
    let child_stdout = duplicate_file(slave.0);
    let mut child = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .env_remove("NO_COLOR")
        .args(["-c", source])
        .env_remove("KIPFERL_TEST_KEYS")
        .stdin(Stdio::from(child_stdin))
        .stdout(Stdio::from(child_stdout))
        .stderr(Stdio::piped())
        .spawn()
        .expect("start Ratatui input runtime on a PTY");

    let mut output = Vec::new();
    let mut answered_cursor_query = false;
    let mut sent_selection = false;
    let mut completed = false;
    // Allow enough time for the cursor-position handshake on loaded CI hosts;
    // the loop still exits as soon as the child completes.
    for _ in 0..1_000 {
        read_available(master.0, &mut output);
        if output.windows(4).any(|window| window == b"\x1b[6n") && !answered_cursor_query {
            write_descriptor(master.0, b"\x1b[1;1R");
            answered_cursor_query = true;
        }
        // Terminal codes such as ESC[?25l come earlier, so wait for the help line
        // of the drawn list. Keys sent before that can get lost.
        let drawn = output
            .windows(ready.len())
            .any(|window| window == ready.as_bytes());
        if drawn && answered_cursor_query && !sent_selection {
            for part in keys {
                write_descriptor(master.0, part);
                thread::sleep(Duration::from_millis(15));
            }
            sent_selection = true;
        }
        if child.try_wait().expect("poll Ratatui child").is_some() {
            completed = true;
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    if !completed {
        child.kill().expect("stop Ratatui child");
    }
    assert!(
        completed,
        "Ratatui interaction timed out, cursor query answered: {answered_cursor_query}, \
         keys sent: {sent_selection}, output: {:?}",
        text(&output)
    );
    // The kernel hands terminal output over later, so the end can still be on its way.
    for _ in 0..400 {
        read_available(master.0, &mut output);
        if output.windows(6).any(|window| window == b"\x1b[?25h") {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let child_output = child.wait_with_output().expect("collect Ratatui child");
    assert!(
        child_output.status.success(),
        "{}",
        text(&child_output.stderr)
    );

    let output = text(&output);
    assert!(output.contains("\x1b[?25h"), "cursor was not restored");

    let restored = terminal_settings(slave.0);
    assert_eq!(restored.c_iflag, original.c_iflag);
    assert_eq!(restored.c_oflag, original.c_oflag);
    assert_eq!(restored.c_cflag, original.c_cflag);
    assert_eq!(restored.c_lflag, original.c_lflag);
    assert_eq!(restored.c_cc, original.c_cc);
    output
}
#[expect(
    clippy::expect_used,
    reason = "This test-only helper fails the test immediately when its explicitly described process or fixture setup fails."
)]
fn run(source: &str, keys: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .env_remove("NO_COLOR")
        .args(["-c", source])
        .env("KIPFERL_TEST_KEYS", keys)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("run Rust PocketPy input module")
}

fn text(output: &impl AsRef<[u8]>) -> String {
    String::from_utf8_lossy(output.as_ref()).into_owned()
}

fn diagnostic(output: &Output) -> String {
    format!(
        "status: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        text(&output.stdout),
        text(&output.stderr)
    )
}

struct FileDescriptor(libc::c_int);

impl Drop for FileDescriptor {
    fn drop(&mut self) {
        // SAFETY: this wrapper uniquely owns the descriptor.
        unsafe { libc::close(self.0) };
    }
}

fn open_pty() -> (FileDescriptor, FileDescriptor) {
    let mut master = -1;
    let mut slave = -1;
    // SAFETY: both descriptor pointers are writable and the optional name,
    // settings, and window-size pointers are intentionally null.
    let status = unsafe {
        libc::openpty(
            &raw mut master,
            &raw mut slave,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
        )
    };
    assert_eq!(status, 0, "open PTY");
    (FileDescriptor(master), FileDescriptor(slave))
}

fn terminal_settings(descriptor: libc::c_int) -> libc::termios {
    let mut settings = MaybeUninit::<libc::termios>::uninit();
    // SAFETY: `settings` is writable and `descriptor` is a valid PTY.
    let status = unsafe { libc::tcgetattr(descriptor, settings.as_mut_ptr()) };
    assert_eq!(status, 0, "read PTY terminal settings");
    // SAFETY: successful `tcgetattr` initialized the structure.
    unsafe { settings.assume_init() }
}

fn duplicate_file(descriptor: libc::c_int) -> File {
    // SAFETY: duplicating a valid descriptor creates a new owned descriptor.
    let duplicate = unsafe { libc::dup(descriptor) };
    assert!(duplicate >= 0, "duplicate PTY descriptor");
    // SAFETY: `duplicate` is a newly created, independently owned descriptor.
    unsafe { File::from_raw_fd(duplicate) }
}

fn set_terminal_size(descriptor: libc::c_int, columns: u16, rows: u16) {
    let size = libc::winsize {
        ws_row: rows,
        ws_col: columns,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: `descriptor` is a PTY and `size` points to initialized storage.
    let status = unsafe { libc::ioctl(descriptor, libc::TIOCSWINSZ, &size) };
    assert_eq!(status, 0, "set PTY size");
}

fn set_nonblocking(descriptor: libc::c_int) {
    // SAFETY: fcntl receives a valid PTY descriptor.
    let flags = unsafe { libc::fcntl(descriptor, libc::F_GETFL) };
    assert!(flags >= 0, "read PTY flags");
    // SAFETY: preserve the existing flags and add nonblocking reads.
    let status = unsafe { libc::fcntl(descriptor, libc::F_SETFL, flags | libc::O_NONBLOCK) };
    assert_eq!(status, 0, "set PTY nonblocking");
}

fn read_available(descriptor: libc::c_int, output: &mut Vec<u8>) {
    let mut buffer = [0_u8; 4096];
    loop {
        // SAFETY: `buffer` is writable and the descriptor is a nonblocking PTY.
        let count = unsafe { libc::read(descriptor, buffer.as_mut_ptr().cast(), buffer.len()) };
        let Ok(count) = usize::try_from(count) else {
            break;
        };
        if count == 0 {
            break;
        }
        output.extend(buffer.iter().copied().take(count));
    }
}
#[expect(
    clippy::expect_used,
    reason = "This test-only helper fails the test immediately when its explicitly described process or fixture setup fails."
)]
fn write_descriptor(descriptor: libc::c_int, bytes: &[u8]) {
    // SAFETY: `bytes` remains live for the synchronous write and the descriptor
    // is the PTY master.
    let count = unsafe { libc::write(descriptor, bytes.as_ptr().cast(), bytes.len()) };
    assert_eq!(
        count,
        isize::try_from(bytes.len()).expect("PTY input length fits ssize_t"),
        "write PTY input"
    );
}
