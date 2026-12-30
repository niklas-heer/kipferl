use std::process::{Command, Output};

#[test]
fn passes_the_zig_errno_compatibility_suite() {
    let output = run(include_str!("../../../tests/cpython/test_errno.py"));

    assert!(output.status.success(), "{}", diagnostic(&output));
    assert!(text(&output.stdout).contains("Results: 38 passed, 0 failed, 0 skipped"));
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn exposes_platform_constants_reverse_mapping_and_ascii_isupper() {
    let output = run(&format!(
        concat!(
            "import errno\n",
            "expected = {{\n",
            "    'EPERM': {}, 'ENOENT': {}, 'ESRCH': {}, 'EINTR': {},\n",
            "    'EIO': {}, 'EBADF': {}, 'ECHILD': {}, 'EAGAIN': {},\n",
            "    'ENOMEM': {}, 'EACCES': {}, 'EEXIST': {}, 'ENOTDIR': {},\n",
            "    'EISDIR': {}, 'EINVAL': {}, 'ENOSPC': {}, 'EPIPE': {},\n",
            "}}\n",
            "for name, value in expected.items():\n",
            "    assert getattr(errno, name) == value\n",
            "    assert errno.errorcode[value] == name\n",
            "names = [name for name in dir(errno) if name.startswith('E')]\n",
            "assert len(names) > 70\n",
            "assert {{getattr(errno, name) for name in names}} == set(errno.errorcode)\n",
            "for value, name in errno.errorcode.items():\n",
            "    assert getattr(errno, name) == value\n",
            "assert 'ABC'.isupper() is True\n",
            "assert 'A1'.isupper() is True\n",
            "assert 'Ab'.isupper() is False\n",
            "assert ''.isupper() is False\n",
            "assert '123'.isupper() is False",
        ),
        libc::EPERM,
        libc::ENOENT,
        libc::ESRCH,
        libc::EINTR,
        libc::EIO,
        libc::EBADF,
        libc::ECHILD,
        libc::EAGAIN,
        libc::ENOMEM,
        libc::EACCES,
        libc::EEXIST,
        libc::ENOTDIR,
        libc::EISDIR,
        libc::EINVAL,
        libc::ENOSPC,
        libc::EPIPE,
    ));

    assert!(output.status.success(), "{}", diagnostic(&output));
}

#[test]
fn builds_oserror_from_any_number_of_arguments() {
    let output = run(concat!(
        "import errno\n",
        "assert OSError().args == ()\n",
        "assert OSError(5).args == (5,)\n",
        "assert OSError(5).errno is None and str(OSError(5)) == '5'\n",
        "error = OSError(errno.ENOENT, 'message')\n",
        "assert type(error) is FileNotFoundError\n",
        "assert error.args == (errno.ENOENT, 'message')\n",
        "assert str(error) == '[Errno 2] message'\n",
        "error = OSError(1, 2, 3)\n",
        "assert type(error) is PermissionError and error.args == (1, 2)\n",
        "assert (error.errno, error.strerror, error.filename) == (1, 2, 3)\n",
        "error = OSError(errno.EXDEV, 'message', 'from', None, 'to')\n",
        "assert (error.filename, error.filename2) == ('from', 'to')\n",
        "assert str(error) == \"[Errno 18] message: 'from' -> 'to'\"\n",
        "error = OSError(1, 2, 3, 4, 5, 6)\n",
        "assert error.args == (1, 2, 3, 4, 5, 6) and error.errno is None\n",
        "class Named(OSError):\n",
        "    def __init__(self, *, name):\n",
        "        self.name = name\n",
        "assert Named(name='kept').name == 'kept'\n",
    ));
    assert!(output.status.success(), "{}", diagnostic(&output));

    for (source, expected) in [
        (
            "import errno; OSError(1, message='x')",
            "TypeError: OSError() takes no keyword arguments",
        ),
        (
            "FileNotFoundError(message='x')",
            "TypeError: FileNotFoundError() takes no keyword arguments",
        ),
    ] {
        let output = run(source);
        assert_eq!(output.status.code(), Some(1), "{}", diagnostic(&output));
        assert!(
            text(&output.stderr).contains(expected),
            "{}",
            diagnostic(&output)
        );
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

fn diagnostic(output: &Output) -> String {
    format!(
        "status: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        text(&output.stdout),
        text(&output.stderr)
    )
}
