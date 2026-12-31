use std::fs::File;
use std::io::Read;
use std::os::fd::FromRawFd;
use std::process::{Command, Output, Stdio};
use std::ptr;

#[test]
fn exposes_constants_styles_and_visible_width() {
    let output = run("import tui\n\
print([tui.BORDER_ROUNDED, tui.BORDER_SQUARE, tui.BORDER_DOUBLE, tui.BORDER_HEAVY, tui.BORDER_NONE, tui.ALIGN_LEFT, tui.ALIGN_RIGHT, tui.ALIGN_CENTER])\n\
print(repr(tui.style('Hi', fg='red', bg='#abc', bold=True, underline=True)))\n\
print(repr(tui.style('x', 'bright_red', None, 1)))\n\
print(repr(tui.style('x', fg='')))\n\
print(tui.visible_len('\\x1b[31mé界🙂✓\\x1b[0m'), tui.visible_len(100))");

    assert_eq!(
        stdout(&output),
        "[0, 1, 2, 3, 4, 0, 1, 2]\n\
'\\x1b[1;4;31;48;2;170;187;204mHi\\x1b[0m'\n\
'\\x1b[1;91mx\\x1b[0m'\n\
'x'\n\
6 3\n"
    );
}

#[test]
fn renders_status_messages_and_rules_byte_for_byte() {
    let output = run("import tui\n\
tui.success('ok')\n\
tui.error(ValueError('bad'))\n\
tui.warning(3)\n\
tui.info('note')\n\
tui.rule()\n\
tui.rule('Title', width=12)\n\
tui.rule('T', char='=', color='red', width=8)\n\
tui.rule('é界', '=-', None, 11)");

    assert_eq!(
        stdout(&output),
        format!(
            "\x1b[1;32m✓ \x1b[0mok\n\
\x1b[1;31m✗ \x1b[0mbad\n\
\x1b[1;33m⚠ \x1b[0m3\n\
\x1b[1;34mℹ \x1b[0mnote\n\
{}\n\
── Title ───\n\
\x1b[31m==\x1b[0m T \x1b[31m===\x1b[0m\n\
=-= é界 =-=\n",
            "─".repeat(80)
        )
    );
}

// `border`, `border_color` and `padding` had each other's meaning.
#[test]
fn a_box_takes_its_arguments_by_name_and_by_place() {
    let expected = "\x1b[31m╔═\x1b[0m\x1b[1m T \x1b[0m\x1b[31m═══╗\x1b[0m\n\
\x1b[31m║\x1b[0m  Hi   \x1b[31m║\x1b[0m\n\
\x1b[31m╚═══════╝\x1b[0m\n";
    for call in [
        "tui.box('Hi', title='T', border='double', border_color='red', padding=2)",
        "tui.box('Hi', 'T', 'double', 'red', 2)",
        "tui.box('Hi', 'T', tui.BORDER_DOUBLE, 'red', 2)",
    ] {
        assert_eq!(stdout(&run(&format!("import tui; {call}"))), expected);
    }
    assert_eq!(
        stdout(&run("import tui; tui.box('Hi', title='T')")),
        "╭─\x1b[1m T \x1b[0m─╮\n│ Hi  │\n╰─────╯\n"
    );
}

#[test]
fn boxes_stay_straight_with_any_text() {
    let output = plain(
        "import tui\n\
tui.box('Grüße ✓ — 界\\n\\tb', title='Übersicht 🙂')\n\
tui.box('', padding=0)\n\
tui.box('x', title='Title', padding=0)\n\
tui.box('two\\nlines', title='a\\nb')",
    );
    assert_eq!(
        stdout(&output),
        "╭─ Übersicht 🙂 ─╮\n\
│ Grüße ✓ — 界   │\n\
│         b      │\n\
╰────────────────╯\n\
╭╮\n\
││\n\
╰╯\n\
╭─ Title ─╮\n\
│x        │\n\
╰─────────╯\n\
╭─ a b ─╮\n\
│ two   │\n\
│ lines │\n\
╰───────╯\n"
    );
}

#[test]
fn a_color_over_several_lines_stays_inside_the_border() {
    let output = run("import tui; tui.box(tui.style('a\\nb', fg='red'))");
    assert_eq!(
        stdout(&output),
        "╭───╮\n\
│ \x1b[31ma\x1b[0m │\n\
│ \x1b[31mb\x1b[0m │\n\
╰───╯\n"
    );
}

#[test]
fn renders_progress_spinners_and_tables_byte_for_byte() {
    let progress = run("import tui\n\
tui.progress(5, 10, 'Load', 10, 'cyan', 1.25)\n\
tui.progress_done()\n\
tui.progress(150, 10, width=5)\n\
tui.progress(-1, 10, width=5)\n\
tui.progress_done()\n\
tui.spinner(13, 'Wait', '#abc')\n\
tui.progress_done()\n\
print(repr(tui.spinner_frame(13)))");
    assert_eq!(
        stdout(&progress),
        "\rLoad \x1b[36m█████░░░░░\x1b[0m 50%  1.3s\x1b[K\n\
\r█████ 100%\x1b[K\r░░░░░ 0%\x1b[K\n\
\r\x1b[38;2;170;187;204m⠸\x1b[0m Wait\x1b[K\n\
'⠸'\n"
    );

    let table = run("import tui; tui.table([['Name','界'],['Ana','7']], True)");
    assert_eq!(
        stdout(&table),
        "┌──────┬────┐\n\
│ \x1b[1mName\x1b[0m │ \x1b[1m界\x1b[0m │\n\
├──────┼────┤\n\
│ Ana  │ 7  │\n\
└──────┴────┘\n"
    );
}

// Cells that are not text, longer rows and rows after the first tuple were lost.
#[test]
fn tables_show_every_cell() {
    let output = plain(
        "import tui\n\
tui.table([['a', 1], ('b', 2.5, 'more'), ['two\\nlines', None], []])",
    );
    assert_eq!(
        stdout(&output),
        "┌───────┬─────┬──────┐\n\
│ a     │ 1   │      │\n\
│ b     │ 2.5 │ more │\n\
│ two   │     │      │\n\
│ lines │     │      │\n\
│       │     │      │\n\
└───────┴─────┴──────┘\n"
    );
    let open = plain(
        "import tui; tui.table([['Name', 'Size'], ['app.py', '2 KB'], ['b', None]], headers=True, border='none')",
    );
    assert_eq!(stdout(&open), "Name    Size\napp.py  2 KB\nb\n");
    let wide = plain("import tui; tui.table([list(range(40))], border='none')");
    assert!(stdout(&wide).ends_with("38  39\n"), "{}", stdout(&wide));
}

#[test]
fn output_keeps_its_place_and_can_be_captured() {
    let output = plain(
        "import contextlib, io, tui\n\
print('1'); tui.success('2'); print('3')\n\
text = io.StringIO()\n\
with contextlib.redirect_stdout(text):\n\
\x20   print('4'); tui.table([['5']], border='none')\n\
print(repr(text.getvalue()))",
    );
    assert_eq!(stdout(&output), "1\n✓ 2\n3\n'4\\n5\\n'\n");
}

#[test]
fn nothing_is_wider_than_the_terminal() {
    let source = "import tui\n\
tui.box('a long text that has to wrap', title='A title that is too long')\n\
tui.table([['name', 'a long text that has to wrap']])\n\
tui.rule('T')\n\
tui.progress(1, 2, label='Downloading everything', elapsed=1)\n\
tui.progress_done()\n\
tui.spinner(0, 'Waiting for something')\n\
tui.progress_done()";
    assert_eq!(
        in_terminal(source, 20),
        "╭─ A title that … ─╮\n\
│ a long text that │\n\
│ has to wrap      │\n\
╰──────────────────╯\n\
┌──────┬───────────┐\n\
│ name │ a long    │\n\
│      │ text that │\n\
│      │ has to    │\n\
│      │ wrap      │\n\
└──────┴───────────┘\n\
──────── T ─────────\n\
\r████░░░░░ 50%  1.0s\n\
\r⠋ Waiting for some…\n"
    );
}

// Without these rules, the names came out 40 columns wide.
#[test]
fn a_table_in_a_narrow_terminal_cuts_its_cells_before_it_overflows() {
    let table = "import tui; tui.table([['Alexander', 'Christina', 'Sebastian'], ['Al', 1, None]])";
    assert_eq!(
        in_terminal(table, 22),
        "┌──────┬──────┬──────┐\n\
│ Alex │ Chri │ Seba │\n\
│ ande │ stin │ stia │\n\
│ r    │ a    │ n    │\n\
│ Al   │ 1    │      │\n\
└──────┴──────┴──────┘\n"
    );
    assert_eq!(
        in_terminal(table, 20),
        "┌──────┬─────┬─────┐\n\
│ Alex │ Ch… │ Se… │\n\
│ ande │     │     │\n\
│ r    │     │     │\n\
│ Al   │ 1   │     │\n\
└──────┴─────┴─────┘\n"
    );
    // Not even one letter for each cell fits, so nothing is cut.
    assert!(in_terminal(table, 15).contains("│ Alexander │ Christina │ Sebastian │"));
}

#[test]
fn a_narrow_box_keeps_flags_and_joined_emoji_whole() {
    let source = "import tui; tui.box('🇩🇪🇫🇷👍🏽👩\u{200d}💻❤\u{fe0f}', padding=0)";
    assert_eq!(
        in_terminal(source, 5),
        "╭──╮\n│🇩🇪│\n│🇫🇷│\n│👍🏽│\n│👩\u{200d}💻│\n│❤\u{fe0f}│\n╰──╯\n"
    );
}

#[test]
fn progress_shows_a_time_that_the_program_wrote_itself() {
    let output = plain("import tui; tui.progress(2, 5, width=5, elapsed='2 min')");
    assert_eq!(stdout(&output), "\r██░░░ 40%  2 min\x1b[K");
}

#[test]
fn a_rule_puts_its_title_where_align_says() {
    let output = plain(
        "import tui\n\
for align in (tui.ALIGN_LEFT, tui.ALIGN_CENTER, tui.ALIGN_RIGHT): tui.rule('ok', align=align, width=12)\n\
tui.rule('ok', width=-1)\n\
tui.rule(2026, width=12)\n\
tui.table([['a'], None, ['b']], border='')",
    );
    assert_eq!(
        stdout(&output),
        "ok ─────────\n──── ok ────\n───────── ok\n ok \n─── 2026 ───\n\
┌───┐\n│ a │\n│ b │\n└───┘\n"
    );
}

#[test]
fn a_failed_write_reaches_the_program_unless_the_pipe_is_closed() {
    let output = plain(
        r"import tui, sys
class Writer:
    def __init__(self, write, flush): self.errors = (write, flush)
    def write(self, text):
        if self.errors[0]: raise self.errors[0]
    def flush(self):
        if self.errors[1]: raise self.errors[1]
full = OSError('no space left')
closed = BrokenPipeError(32, 'closed')
results = []
real = sys.stdout
for errors in ((full, None), (None, full), (closed, None), (None, closed), (None, None)):
    for call in (lambda: tui.box('detail'), lambda: tui.progress(1, 2), lambda: tui.info('x')):
        sys.stdout = Writer(*errors)
        try:
            call()
            results.append('ok')
        except OSError as error:
            results.append(str(error))
        sys.stdout = real
print(results[::3], results[1::3] == results[::3] == results[2::3])",
    );
    assert_eq!(
        stdout(&output),
        "['no space left', 'no space left', 'ok', 'ok', 'ok'] True\n"
    );
}

// The end of the program reported the lost output, with status 120.
#[test]
fn a_closed_pipe_stays_quiet_but_not_for_print() {
    let lost = "BrokenPipeError: [Errno 32] Broken pipe\n";
    for (source, expected) in [
        ("import tui; tui.info('x')", ""),
        ("import tui; tui.info('x' * 100000); tui.progress(1, 2)", ""),
        ("import tui, sys; tui.info('x'); sys.stdout.flush()", ""),
        ("import term; term.write('x'); term.clear()", ""),
        ("import input; input.prompt('x')", ""),
        ("import input; input.select('x', ['a', 'b'])", ""),
        ("import input; input.multiselect('x', ['a', 'b'])", ""),
        ("import input; input.confirm('x')", ""),
        ("print('a')", lost),
        ("import tui; print('a'); tui.info('x')", lost),
        ("import tui; tui.info('x'); print('a')", lost),
        (
            "import term; print('a'); term.write('x'); term.write('x')",
            lost,
        ),
    ] {
        if source.starts_with("import input") && !cfg!(feature = "interactive") {
            continue;
        }
        let (reader, writer) = std::io::pipe().expect("open a pipe");
        drop(reader);
        let output = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
            .args(["-c", source])
            .env("KIPFERL_TEST_KEYS", "enter")
            .stdout(writer)
            .output()
            .expect("start runtime");
        let error = text(&output.stderr);
        let status = if expected.is_empty() { 0 } else { 120 };
        assert_eq!(output.status.code(), Some(status), "{source}: {error}");
        assert_eq!(error.is_empty(), expected.is_empty(), "{source}: {error}");
        assert!(error.ends_with(expected), "{source}: {error}");
    }
}

/// `/dev/full` takes no data, as a full disk.
#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_is_an_error_for_every_module_that_writes() {
    for call in [
        "tui.info('x')",
        "term.write('x')",
        "term.clear()",
        "input.confirm('x')",
        "input.select('x', ['a'])",
        "input.multiselect('x', ['a'])",
        "input.prompt('x')",
        "input.password('x')",
    ] {
        let module = call.split('.').next().unwrap_or_default();
        if module == "input" && !cfg!(feature = "interactive") {
            continue;
        }
        let full = File::options()
            .write(true)
            .open("/dev/full")
            .expect("open /dev/full");
        let source = format!(
            "import {module}, sys\n\
try: {call}\n\
except OSError as error: print(error.errno, file=sys.stderr, flush=True)"
        );
        let output = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
            .args(["-c", &source])
            .env("KIPFERL_TEST_KEYS", "enter")
            .stdout(Stdio::from(full))
            .output()
            .expect("start runtime");
        assert!(
            text(&output.stderr).starts_with("28\n"),
            "{call}: {}",
            text(&output.stderr)
        );
    }
}

#[test]
fn preserves_empty_results_and_argument_errors() {
    let empty = run("import tui; print(tui.table([])); print(tui.table([[]]))");
    assert_eq!(stdout(&empty), "None\nNone\n");

    for (call, expected) in [
        ("visible_len('x' * 4096)", "ValueError: text too long"),
        ("style(1)", "TypeError: text must be a string"),
        (
            "style('x', fg='purple')",
            "ValueError: unknown color \"purple\", use a name such as 'red' or 'bright_red', or a hex code such as '#ff5500'",
        ),
        (
            "style('x', bg=1)",
            "TypeError: bg must be a string or None, not int",
        ),
        (
            "box('x', border='dobule')",
            "ValueError: unknown border 'dobule', use 'rounded', 'square', 'double', 'heavy' or 'none'",
        ),
        ("box('x', border=5)", "ValueError: unknown border 5, use"),
        (
            "table([['x']], border=[])",
            "TypeError: border must be a string, not list",
        ),
        (
            "rule('x', align=3)",
            "ValueError: unknown align 3, use tui.ALIGN_LEFT, tui.ALIGN_CENTER or tui.ALIGN_RIGHT",
        ),
        (
            "rule('x', align='red')",
            "TypeError: align must be int, not str",
        ),
        (
            "progress('1', 2)",
            "TypeError: current must be int, not str",
        ),
        (
            "progress(1, 2, elapsed=[])",
            "TypeError: elapsed must be a number, a string or None, not list",
        ),
        (
            "spinner_frame('1')",
            "TypeError: index must be int, not str",
        ),
        (
            "box('x', None, None, None, -1)",
            "ValueError: padding must be non-negative",
        ),
        (
            "box('x', None, None, None, 4294967296)",
            "RuntimeError: padding is too large",
        ),
        (
            "progress(1, 2, width=-1)",
            "ValueError: width must be non-negative",
        ),
        (
            "rule(width=9223372036854775807)",
            "RuntimeError: width is too large",
        ),
        (
            "table([['x' * 1000000]] * 101)",
            "RuntimeError: table is too large",
        ),
        (
            "table(1)",
            "TypeError: rows must be a list or tuple, not int",
        ),
        (
            "table([[1], 1])",
            "TypeError: each row must be a list or tuple, not int",
        ),
    ] {
        let output = run(&format!("import tui; tui.{call}"));
        assert_eq!(output.status.code(), Some(1), "{call}");
        assert_eq!(text(&output.stdout), "", "{call}");
        assert!(
            text(&output.stderr).contains(expected),
            "{call}: {}",
            text(&output.stderr)
        );
        assert!(text(&output.stderr).starts_with("Traceback (most recent call last):\n"));
    }
}

#[expect(
    clippy::expect_used,
    reason = "This test-only helper fails the test immediately when its explicitly described process or fixture setup fails."
)]
fn run_with(source: &str, no_color: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", source])
        // An empty value asks for the default styling.
        .env("NO_COLOR", no_color)
        .output()
        .expect("run Rust PocketPy runtime")
}

fn run(source: &str) -> Output {
    run_with(source, "")
}

fn plain(source: &str) -> Output {
    run_with(source, "1")
}

fn stdout(output: &Output) -> String {
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stderr), "");
    text(&output.stdout)
}

/// What a program writes to a terminal of this width, without colors.
#[expect(
    clippy::expect_used,
    reason = "This test-only helper fails the test immediately when its explicitly described process or fixture setup fails."
)]
fn in_terminal(source: &str, columns: u16) -> String {
    let size = libc::winsize {
        ws_row: 24,
        ws_col: columns,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let mut screen = -1;
    let mut terminal = -1;
    // SAFETY: both descriptor pointers are writable, the size is initialized,
    // and null stands for the default name and settings.
    let status = unsafe {
        libc::openpty(
            &raw mut screen,
            &raw mut terminal,
            ptr::null_mut(),
            ptr::null_mut(),
            (&raw const size).cast_mut(),
        )
    };
    assert_eq!(status, 0, "open a terminal");
    // SAFETY: openpty returned two new descriptors that nothing else owns.
    let (mut screen, terminal) =
        unsafe { (File::from_raw_fd(screen), File::from_raw_fd(terminal)) };
    let mut child = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", source])
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::from(terminal))
        .spawn()
        .expect("start runtime");
    // Linux ends the output with an error once the terminal is closed.
    let mut output = Vec::new();
    let _ = screen.read_to_end(&mut output);
    assert!(child.wait().expect("wait for runtime").success());
    text(&output).replace("\r\n", "\n").replace("\x1b[K", "")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
