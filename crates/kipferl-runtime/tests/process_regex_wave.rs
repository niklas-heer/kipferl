mod support;

use std::process::{Command, Output};
use support::cpython;

#[test]
fn passes_all_process_regex_wave_compatibility_fixtures() {
    for (module, source, summary) in [
        (
            "re",
            include_str!("../../../tests/cpython/test_re.py"),
            "Results: 79 passed, 0 failed, 0 skipped",
        ),
        (
            "logging",
            include_str!("../../../tests/cpython/test_logging.py"),
            "Results: 39 passed, 0 failed, 0 skipped",
        ),
        (
            "signal",
            include_str!("../../../tests/cpython/test_signal.py"),
            "Results: 15 passed, 0 failed, 0 skipped",
        ),
        (
            "subprocess",
            include_str!("../../../tests/cpython/test_subprocess.py"),
            "Results: 28 passed, 0 failed, 0 skipped",
        ),
    ] {
        let output = run_runtime(source);
        assert!(
            output.status.success(),
            "{module} fixture failed:\n{}",
            diagnostic(&output)
        );
        assert!(
            text(&output.stdout).contains(summary),
            "{module} summary missing:\n{}",
            diagnostic(&output)
        );
        assert_eq!(text(&output.stderr), "", "{module}");
    }
}

#[test]
fn matches_cpython_for_deterministic_regex_and_process_operations() {
    let source = concat!(
        "import re, subprocess\n",
        "print(re.findall(r'(\\w)(\\d+)', 'a1 b22 c333'))\n",
        "found = re.search(r'(\\w+)=(\\d+)', 'prefix value=42 suffix')\n",
        "print(found.group(0), found.groups(), found.span(2))\n",
        "print(re.sub(r'(\\w+)', r'[\\1]', 'alpha beta', 1))\n",
        "print(re.split(r'\\s+', 'alpha beta gamma', 1))\n",
        "result = subprocess.run(['sh', '-c', 'printf result'], capture_output=True)\n",
        "print(result.returncode, result.stdout.decode(), result.stderr, result.args)\n",
    );
    let rust = run_runtime(source);
    assert!(rust.status.success(), "{}", diagnostic(&rust));
    let cpython = Command::new(cpython())
        .args(["-c", source])
        .output()
        .expect("run CPython differential oracle");
    assert!(cpython.status.success(), "{}", diagnostic(&cpython));
    assert_eq!(rust.stdout, cpython.stdout);
    assert_eq!(text(&rust.stderr), "");
}

#[test]
fn keeps_complete_output_state_and_errors_under_stress() {
    let output = run_runtime(concat!(
        "import logging, os, re, signal, subprocess\n",
        "pattern = re.compile(r'(item)-(\\d+)')\n",
        "assert re.sub('x', 'y', 'xx', -1) == 'xx'\n",
        "assert re.split('x', 'axb', -1) == ['axb']\n",
        "for i in range(300):\n",
        "    text = 'prefix item-' + str(i) + ' suffix'\n",
        "    found = pattern.search(text)\n",
        "    assert found.group(1) == 'item' and found.group(2) == str(i)\n",
        "    assert pattern.sub(r'entry-\\2', text) == 'prefix entry-' + str(i) + ' suffix'\n",
        "logger = logging.getLogger('wave.child')\n",
        "assert logger is logging.getLogger('wave.child')\n",
        "parent = logging.getLogger('wave')\n",
        "assert logger.parent is parent\n",
        "handler = logging.StreamHandler(); handler.setLevel(logging.ERROR)\n",
        "logger.addHandler(handler); assert logger.handlers[0] is handler\n",
        "received = []\n",
        "marker = lambda signum, frame: received.append(signum)\n",
        "signal.signal(signal.SIGUSR1, marker)\n",
        "assert signal.getsignal(signal.SIGUSR1) is marker\n",
        "for i in range(50):\n",
        "    signal.raise_signal(signal.SIGUSR1)\n",
        "assert received == [signal.SIGUSR1] * 50\n",
        "command = '(yes o | head -c 5000000) & (yes e | head -c 5000000 >&2) & wait'\n",
        "result = subprocess.run(command, capture_output=True, shell=True)\n",
        "assert result.returncode == 0\n",
        "assert result.stdout == b'o\\n' * 2500000 and result.stderr == b'e\\n' * 2500000\n",
        "echoed = subprocess.run(['cat'], input=result.stdout, capture_output=True)\n",
        "assert echoed.stdout == result.stdout and echoed.stderr == b''\n",
        "missing = 'kipferl-command-that-does-not-exist'\n",
        "failures = (\n",
        "    (re.error, lambda: re.compile('[')),\n",
        "    (IndexError, lambda: subprocess.run([], capture_output=True)),\n",
        "    (FileNotFoundError, lambda: subprocess.run([missing], capture_output=True)),\n",
        "    (FileNotFoundError, lambda: subprocess.run(['true'], cwd='/' + missing, capture_output=True)),\n",
        "    (TypeError, lambda: subprocess.run(['true', 1], capture_output=True)),\n",
        "    (ValueError, lambda: subprocess.run(['true'], capture_output=True, stdout=subprocess.PIPE)),\n",
        "    (subprocess.CalledProcessError, lambda: subprocess.run(['false'], capture_output=True, check=True)),\n",
        "    (subprocess.TimeoutExpired, lambda: subprocess.run(['sleep', '9'], capture_output=True, timeout=0.01)),\n",
        ")\n",
        "def fail_everywhere():\n",
        "    for expected, operation in failures:\n",
        "        caught = False\n",
        "        try:\n",
        "            operation()\n",
        "        except expected:\n",
        "            caught = True\n",
        "        assert caught, expected\n",
        "fail_everywhere()\n",
        "descriptors = len(os.listdir('/dev/fd'))\n",
        "for i in range(20):\n",
        "    fail_everywhere()\n",
        "    assert subprocess.run(['cat'], input=b'x', capture_output=True).stdout == b'x'\n",
        "assert len(os.listdir('/dev/fd')) == descriptors\n",
        "try:\n",
        "    os.waitpid(-1, os.WNOHANG)\n",
        "    raise AssertionError('a child is left over')\n",
        "except ChildProcessError:\n",
        "    pass\n",
    ));
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(text(&output.stderr), "");
}

/// The dictionary that `run` returned before 0.10 still answers, with a warning.
#[test]
fn completed_processes_still_answer_like_the_old_dictionary() {
    let output = run_runtime(concat!(
        "import subprocess\n",
        "result = subprocess.run(['printf', 'kept'], capture_output=True)\n",
        "assert result['stdout'] == result.stdout == b'kept'\n",
        "assert not isinstance(result, dict)\n",
    ));
    assert!(output.status.success(), "{}", diagnostic(&output));
    let warnings = text(&output.stderr);
    assert!(warnings.contains("DeprecationWarning"), "{warnings}");
}

#[test]
fn logs_like_cpython_with_and_without_a_configured_root() {
    let output = run_runtime(concat!(
        "import logging\n",
        "logger = logging.getLogger('output')\n",
        "logger.setLevel(logging.ERROR)\n",
        "logger.info('hidden')\n",
        "logger.error('visible')\n",
        "logging.warning('root')\n",
        "logger.error('attempt %d of %s', 2, 'three')\n",
    ));
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(text(&output.stdout), "");
    assert_eq!(
        text(&output.stderr),
        "visible\nWARNING:root:root\nERROR:output:attempt 2 of three\n"
    );
}
#[expect(
    clippy::expect_used,
    reason = "This test-only helper fails the test immediately when its explicitly described process or fixture setup fails."
)]
fn run_runtime(source: &str) -> Output {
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
