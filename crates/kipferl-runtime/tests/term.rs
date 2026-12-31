use std::fs::File;
use std::io::{BufRead as _, BufReader, Write as _};
use std::mem::MaybeUninit;
use std::os::fd::FromRawFd;
use std::process::{Command, Output, Stdio};
use std::ptr;
use std::thread;
use std::time::Duration;

#[test]
fn exposes_terminal_size_tty_and_output_controls() {
    let output = run(
        "import term\n\
assert term.size() == (80, 24)\n\
assert term.is_tty() is False\n\
assert term.cursor_pos(2, 3) is None\n\
assert term.cursor_up() is None\n\
assert term.cursor_down(2) is None\n\
assert term.cursor_left(n=1) is None\n\
assert term.cursor_right(-4) is None\n\
assert term.clear() is None\n\
assert term.clear_line() is None\n\
assert term.hide_cursor() is None\n\
assert term.show_cursor() is None\n\
assert term.write('done') is None",
        b"",
    );

    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        output.stdout,
        b"\x1b[4;3H\x1b[1A\x1b[2B\x1b[1D\x1b[2J\x1b[H\x1b[2K\r\x1b[?25l\x1b[?25hdone"
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn output_keeps_its_place_between_prints() {
    let output = run(
        "import term; print('1'); term.write('2\\n'); print('3')",
        b"",
    );
    assert_eq!(text(&output.stdout), "1\n2\n3\n");
}

#[test]
fn decodes_terminal_keys() {
    for (input, expected) in [
        (&b"\x1b[A"[..], "'up'\n"),
        (&b"\x1b[B"[..], "'down'\n"),
        (&b"\x1b[C"[..], "'right'\n"),
        (&b"\x1b[D"[..], "'left'\n"),
        (&b"\x1b[H"[..], "'home'\n"),
        (&b"\x1b[F"[..], "'end'\n"),
        (&b"\x1b[3~"[..], "'delete'\n"),
        (&b"\x1b[5~"[..], "'pageup'\n"),
        (&b"\x1b[6~"[..], "'pagedown'\n"),
        (&b"\r"[..], "'enter'\n"),
        (&b"\x1b"[..], "'escape'\n"),
        (&b"\x7f"[..], "'backspace'\n"),
        (&b"\t"[..], "'tab'\n"),
        (&b"\x03"[..], "'ctrl-c'\n"),
        (&b"abc"[..], "'a'\n"),
        ("é".as_bytes(), "'é'\n"),
        (&b"\x1b[Z"[..], "'\\x1b[Z'\n"),
    ] {
        let output = run("import term; print(repr(term.read_key()))", input);
        assert!(output.status.success(), "{}", diagnostic(&output));
        assert_eq!(text(&output.stdout), expected, "input: {input:?}");
        assert!(output.stderr.is_empty());
    }

    let output = run(
        "import term\nwhile key := term.read_key(): print(repr(key))",
        "\x1b[A\x1bOBaé界".as_bytes(),
    );
    assert_eq!(text(&output.stdout), "'up'\n'down'\n'a'\n'é'\n'界'\n");

    let output = run("import term; print(repr(term.read_key()))", b"");
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(text(&output.stdout), "None\n");
}

#[test]
fn preserves_terminal_argument_and_formatting_errors() {
    for (source, expected) in [
        (
            "import term; term.size(1)",
            "TypeError: size() takes 0 positional arguments but 1 was given",
        ),
        (
            "import term; term.raw_mode()",
            "TypeError: raw_mode() missing 1 required positional argument: 'enabled'",
        ),
        ("import term; term.raw_mode(1)", "TypeError: expected bool"),
        (
            "import term; term.cursor_pos('x', 0)",
            "TypeError: x must be int",
        ),
        (
            "import term; term.cursor_pos(0, 'y')",
            "TypeError: y must be int",
        ),
        (
            "import term; term.write(1)",
            "TypeError: text must be a string",
        ),
        (
            "import term; term.cursor_pos(9223372036854775807, 9223372036854775807)",
            "RuntimeError: failed to format cursor position",
        ),
        (
            "import term; term.cursor_up('x')",
            "TypeError: n must be int",
        ),
        (
            "import term; term.raw_mode(True)",
            "RuntimeError: failed to read terminal settings",
        ),
    ] {
        let output = run(source, b"");
        assert_eq!(output.status.code(), Some(1), "{}", diagnostic(&output));
        assert!(
            text(&output.stderr).contains(expected),
            "{}",
            diagnostic(&output)
        );
        assert!(text(&output.stderr).starts_with("Traceback (most recent call last):\n"));
    }

    let output = run("import term; assert term.raw_mode(False) is None", b"");
    assert!(output.status.success(), "{}", diagnostic(&output));
}

// A slow connection delivers an arrow key in parts.
#[test]
fn the_parts_of_a_key_belong_together() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args([
            "-c",
            "import term\nwhile key := term.read_key(): print(repr(key), flush=True)",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start runtime");
    let mut keys = child.stdin.take().expect("piped stdin");
    let mut names = BufReader::new(child.stdout.take().expect("piped stdout")).lines();
    for (parts, expected) in [
        (&[&b"\x1b"[..], b"[A"][..], "'up'"),
        (&[b"\x1b[", b"5", b"~"], "'pageup'"),
        // Nothing follows, and the key does not wait for the next one.
        (&[b"\x1b"], "'escape'"),
        (&[b"x"], "'x'"),
        (&[b"\x1bO", b"B"], "'down'"),
    ] {
        for part in parts {
            thread::sleep(Duration::from_millis(15));
            keys.write_all(part).expect("send a part of a key");
        }
        let name = names.next().expect("a key").expect("read a key");
        assert_eq!(name, expected, "{parts:?}");
    }
    drop(keys);
    assert!(child.wait().expect("wait for runtime").success());
}

// The buffer of standard input has 8 KiB, and a key can cross its end.
#[test]
fn a_key_can_start_anywhere_in_what_arrives() {
    let source = "import term\nkeys = []\nwhile key := term.read_key(): keys.append(key)\nprint(len(keys), keys[-3:])";
    for before in (0..10_usize).chain(8_188..8_194) {
        let output = run(
            source,
            format!("{}\x1b[Bé\r", "j".repeat(before)).as_bytes(),
        );
        assert_eq!(
            text(&output.stdout),
            format!("{} ['down', 'é', 'enter']\n", before.saturating_add(3))
        );
    }
}

#[test]
fn a_cursor_moves_by_one_without_a_number() {
    let output = run("import term; term.cursor_up(None); term.cursor_up()", b"");
    assert_eq!(text(&output.stdout), "\x1b[1A\x1b[1A");
}

#[test]
fn restores_terminal_settings_when_the_vm_exits() {
    let (master, slave) = open_pty();
    let original = terminal_settings(slave.0);
    // SAFETY: duplicating a valid descriptor creates an independently owned
    // descriptor, which `File` closes after the child has inherited it.
    let child_stdin = unsafe { libc::dup(slave.0) };
    assert!(child_stdin >= 0, "duplicate PTY slave");
    // SAFETY: `child_stdin` is a newly duplicated, owned descriptor.
    let child_stdin = unsafe { File::from_raw_fd(child_stdin) };

    let child = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args([
            "-c",
            "import term; term.raw_mode(True)\nwhile term.read_key() is None:\n    pass",
        ])
        .stdin(Stdio::from(child_stdin))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start runtime on a PTY");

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

    // SAFETY: `master` is a valid PTY descriptor and the single-byte buffer is
    // alive for the duration of the write.
    assert_eq!(unsafe { libc::write(master.0, b"x".as_ptr().cast(), 1) }, 1);
    let output = child.wait_with_output().expect("wait for PTY runtime");
    assert!(output.status.success(), "{}", diagnostic(&output));

    let restored = terminal_settings(slave.0);
    assert_eq!(restored.c_iflag, original.c_iflag);
    assert_eq!(restored.c_oflag, original.c_oflag);
    assert_eq!(restored.c_cflag, original.c_cflag);
    assert_eq!(restored.c_lflag, original.c_lflag);
    assert_eq!(restored.c_cc, original.c_cc);
}
#[expect(
    clippy::expect_used,
    reason = "This test-only helper fails the test immediately when its explicitly described process or fixture setup fails."
)]
fn run(source: &str, input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", source])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start Rust PocketPy runtime");
    child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(input)
        .expect("write test input");
    child.wait_with_output().expect("run Rust PocketPy runtime")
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
