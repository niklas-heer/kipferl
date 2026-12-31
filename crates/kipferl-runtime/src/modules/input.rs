use std::collections::VecDeque;
use std::ffi::c_int;
use std::io::{self, IsTerminal};
use std::iter;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

use super::py_api::{Args, Obj, Py, PyResult, callback, type_error, value_error};
use super::selection_tui::{self, SelectionView};
use super::term::arrives;
use super::term_core::{
    DecodedKey, SEQUENCE_MILLISECONDS, character_length, decode_key, is_unfinished,
};
use super::terminal_output::{columns, flush, show, show_at_the_end};
use super::terminal_text::{one_line, plain, width};
use super::tui_core;
use crate::input_core::wrap_index;
use crate::native::{NativeModule, NativeSignature};

/// The longest text of `prompt` and `password`, in bytes.
const MAX_TEXT: usize = 64 * 1024;
const SELECT: &[u8] = "❯ ".as_bytes();
const CHECKBOX_ON: &[u8] = "◉ ".as_bytes();
const CHECKBOX_OFF: &[u8] = "○ ".as_bytes();
const HIDE_CURSOR: &[u8] = b"\x1b[?25l";
const SHOW_CURSOR: &[u8] = b"\x1b[?25h";
const CLEAR_LINE: &[u8] = b"\x1b[2K\r";
const CYAN: &[u8] = b"\x1b[36m";
const BOLD: &[u8] = b"\x1b[1m";
const RESET: &[u8] = b"\x1b[0m";
const DIM: &[u8] = b"\x1b[2m";

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"select(prompt, choices, default=0)",
        callback: select,
    },
    NativeSignature {
        signature: c"multiselect(prompt, choices, defaults=None)",
        callback: multiselect,
    },
    NativeSignature {
        signature: c"confirm(prompt, default=True)",
        callback: confirm,
    },
    NativeSignature {
        signature: c"prompt(message, default=None)",
        callback: prompt,
    },
    NativeSignature {
        signature: c"password(message)",
        callback: password,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"input",
    kind: crate::native::NativeModuleKind::Create,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: None,
};

struct InputState {
    tty_fd: c_int,
    original: Option<libc::termios>,
    raw_fd: Option<c_int>,
    test_keys: Option<Vec<u8>>,
    test_position: usize,
    test_initialized: bool,
    pending_keys: VecDeque<u8>,
    /// Bytes that were read and belong to no key yet.
    unread: Vec<u8>,
}

static INPUT_STATE: Mutex<InputState> = Mutex::new(InputState {
    tty_fd: -1,
    original: None,
    raw_fd: None,
    test_keys: None,
    test_position: 0,
    test_initialized: false,
    pending_keys: VecDeque::new(),
    unread: Vec::new(),
});

fn input_state() -> MutexGuard<'static, InputState> {
    INPUT_STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Write a style sequence this module adds itself, unless `NO_COLOR` is set.
fn write_style(bytes: &[u8]) -> PyResult<()> {
    if tui_core::no_color() {
        return Ok(());
    }
    show(bytes)
}

fn write_text(text: &str) -> PyResult<()> {
    show(text.as_bytes())
}

fn write_newline() -> PyResult<()> {
    show(b"\n")
}

/// Leave the question and its answer where the list was. `None` means that the
/// user cancelled.
fn write_answer(question: &str, answer: Option<&str>) -> PyResult<()> {
    let question = one_line(question, None);
    write_question(&question)?;
    show(b" ")?;
    write_style(answer.map_or(DIM, |_| CYAN))?;
    let used = width(&question).saturating_add(3);
    let room = columns().map(|columns| columns.saturating_sub(used).max(1));
    write_text(&one_line(answer.unwrap_or("cancelled"), room))?;
    write_style(RESET)?;
    write_newline()
}

/// Write the question behind everything that the program printed.
fn write_question(question: &str) -> PyResult<()> {
    flush()?;
    write_style(CYAN)?;
    write_style(BOLD)?;
    write_text("? ")?;
    write_style(RESET)?;
    write_text(question)
}

fn ensure_tty_fd(state: &mut InputState) -> c_int {
    if state.tty_fd < 0 {
        // SAFETY: the path is a static NUL-terminated string and the flags do
        // not require a variadic mode argument.
        let opened = unsafe { libc::open(c"/dev/tty".as_ptr(), libc::O_RDWR | libc::O_NOCTTY) };
        state.tty_fd = if opened >= 0 {
            opened
        } else {
            libc::STDIN_FILENO
        };
    }
    state.tty_fd
}

fn initialize_test_mode(state: &mut InputState) {
    if state.test_initialized {
        return;
    }
    state.test_initialized = true;

    if let Some(keys) = std::env::var_os("KIPFERL_TEST_KEYS") {
        let bytes = keys.as_os_str().as_bytes();
        if !bytes.is_empty() {
            state.test_keys = Some(bytes.to_vec());
        }
    }
}

fn map_key_name(name: &[u8]) -> u8 {
    match name {
        b"up" | b"k" => b'u',
        b"down" | b"j" => b'd',
        b"enter" => b'e',
        b"space" => b's',
        b"escape" => b'q',
        b"backspace" => b'b',
        [byte] => *byte,
        _ => 0,
    }
}

fn map_raw_key_name(name: &[u8]) -> u8 {
    match name {
        b"enter" => b'\r',
        b"space" => b' ',
        b"escape" => 0x1b,
        b"backspace" => 0x7f,
        [byte] => *byte,
        _ => 0,
    }
}

fn read_test_token(state: &mut InputState, raw: bool) -> u8 {
    let Some(buffer) = state
        .test_keys
        .as_ref()
        .and_then(|keys| keys.get(state.test_position..))
        .filter(|remaining| !remaining.is_empty())
    else {
        return end_of_input_key(raw);
    };
    let remaining = buffer;
    let skipped = remaining
        .iter()
        .take_while(|byte| matches!(byte, b',' | b' ' | b'\t'))
        .count();
    let remaining = remaining.get(skipped..).unwrap_or_default();
    let end = remaining
        .iter()
        .position(|byte| *byte == b',')
        .unwrap_or(remaining.len());
    let token = remaining.get(..end).unwrap_or_default();
    let trimmed = token
        .iter()
        .rposition(|byte| !matches!(byte, b' ' | b'\t'))
        .map_or(0, |index| index.saturating_add(1));
    let token = token.get(..trimmed).unwrap_or_default();
    let consumed = buffer
        .len()
        .saturating_sub(remaining.len())
        .saturating_add(end)
        .saturating_add(usize::from(end < remaining.len()));
    state.test_position = state.test_position.saturating_add(consumed);
    if raw {
        map_raw_key_name(token)
    } else {
        map_key_name(token)
    }
}

/// Raw reads return ASCII end of transmission once input has ended, which is
/// also the byte Ctrl-D sends to a terminal in raw mode. Text prompts accept a
/// final line that lacks its newline and otherwise cancel, as Escape does.
const END_OF_INPUT: u8 = 0x04;

/// The key returned once input has ended, so that interactions finish instead
/// of polling a closed stream forever. Selections and confirmation cancel.
const fn end_of_input_key(raw: bool) -> u8 {
    if raw { END_OF_INPUT } else { b'q' }
}

/// Distinguishes a raw-mode read timeout from the end of input. A terminal in
/// raw mode returns no bytes every 100 ms while no key is pressed; a pipe or
/// file returns none only at its end, and a failed read other than an
/// interruption cannot produce more keys.
fn input_ended(fd: c_int, count: isize) -> bool {
    if count > 0 {
        return false;
    }
    if count < 0 {
        return !matches!(
            io::Error::last_os_error().kind(),
            io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
        );
    }
    // SAFETY: isatty only inspects the descriptor and accepts any value.
    let terminal = unsafe { libc::isatty(fd) };
    terminal != 1
}

#[expect(
    clippy::significant_drop_tightening,
    reason = "The mutex keeps the terminal descriptor open throughout the blocking read; shutdown closes it under the same lock."
)]
fn read_raw_character() -> u8 {
    let mut state = input_state();
    initialize_test_mode(&mut state);
    if state.test_keys.is_some() {
        return read_test_token(&mut state, true);
    }
    if !state.unread.is_empty() {
        return state.unread.remove(0);
    }
    let fd = ensure_tty_fd(&mut state);
    let mut byte = 0_u8;
    // SAFETY: `byte` is writable for one byte and `fd` is either /dev/tty or
    // stdin. Raw mode bounds the wait when the descriptor is a terminal.
    let count = unsafe { libc::read(fd, (&raw mut byte).cast(), 1) };
    if count == 1 {
        byte
    } else if input_ended(fd, count) {
        end_of_input_key(true)
    } else {
        0
    }
}

#[expect(
    clippy::significant_drop_tightening,
    reason = "The mutex keeps the terminal descriptor open throughout the blocking read; shutdown closes it under the same lock."
)]
fn read_key() -> u8 {
    let mut state = input_state();
    initialize_test_mode(&mut state);
    if state.test_keys.is_some() {
        return read_test_token(&mut state, false);
    }
    if let Some(key) = state.pending_keys.pop_front() {
        return key;
    }

    let fd = ensure_tty_fd(&mut state);
    // SAFETY: isatty only inspects the descriptor and accepts any value.
    let is_terminal = unsafe { libc::isatty(fd) } == 1;
    loop {
        let unread = &mut state.unread;
        if let Some(key) = next_key(unread, false) {
            return key;
        }
        let is_waiting = !unread.is_empty();
        let mut received = &[][..];
        let mut buffer = [0_u8; 8];
        let mut ended = false;
        if !is_waiting || arrives(fd) {
            // What this question does not need stays in a pipe for the next
            // one. A terminal drops it, so take what was typed ahead.
            let size = if is_terminal { buffer.len() } else { 1 };
            // SAFETY: the buffer is writable for `size` bytes and the
            // descriptor is either /dev/tty or stdin.
            let count = unsafe { libc::read(fd, buffer.as_mut_ptr().cast(), size) };
            ended = input_ended(fd, count);
            received = usize::try_from(count)
                .ok()
                .and_then(|count| buffer.get(..count))
                .unwrap_or_default();
        }
        if !received.is_empty() {
            unread.extend(received);
        } else if is_waiting {
            return next_key(unread, true).unwrap_or(0);
        } else {
            return if ended { end_of_input_key(false) } else { 0 };
        }
    }
}

/// Take the first key that a question can use. The start of a sequence stays in
/// `unread` until its rest comes, or until `is_all` says that nothing follows.
fn next_key(unread: &mut Vec<u8>, is_all: bool) -> Option<u8> {
    while !unread.is_empty() && (is_all || !is_unfinished(unread)) {
        let (key, length) = decode_key(unread);
        let key = match key {
            DecodedKey::Named("up") | DecodedKey::Text(b"k") => Some(b'u'),
            DecodedKey::Named("down") | DecodedKey::Text(b"j") => Some(b'd'),
            DecodedKey::Named("enter") => Some(b'e'),
            DecodedKey::Named("escape" | "ctrl-c") | DecodedKey::Text(b"q") => Some(b'q'),
            DecodedKey::Named("backspace") => Some(b'b'),
            DecodedKey::Text(b" ") => Some(b's'),
            DecodedKey::Text(&[byte]) => Some(byte),
            // No question here uses the other keys.
            _ => None,
        };
        unread.drain(..length.clamp(1, unread.len()));
        if key.is_some() {
            return key;
        }
    }
    None
}

fn enable_raw_mode() {
    let mut state = input_state();
    if state.original.is_some() {
        return;
    }
    let stdin = libc::STDIN_FILENO;
    // SAFETY: stdin is a valid process descriptor.
    let fd = if unsafe { libc::isatty(stdin) } == 1 {
        stdin
    } else {
        let tty = ensure_tty_fd(&mut state);
        // SAFETY: process-group queries use the current process and selected
        // terminal descriptor. Failures are deliberately non-fatal for parity.
        unsafe {
            let process_group = libc::getpgrp();
            if libc::tcgetpgrp(tty) != process_group {
                libc::tcsetpgrp(tty, process_group);
            }
        }
        tty
    };

    let mut original = MaybeUninit::<libc::termios>::uninit();
    // SAFETY: `original` points to writable termios storage.
    if unsafe { libc::tcgetattr(fd, original.as_mut_ptr()) } != 0 {
        return;
    }
    // SAFETY: successful tcgetattr initialized the entire value.
    let original = unsafe { original.assume_init() };
    let mut raw = original;
    raw.c_lflag &= !(libc::ECHO | libc::ICANON | libc::ISIG | libc::IEXTEN);
    raw.c_iflag &= !(libc::IXON | libc::ICRNL | libc::BRKINT | libc::INPCK | libc::ISTRIP);
    raw.c_oflag &= !libc::OPOST;
    raw.c_cflag |= libc::CS8;
    if let Some(minimum) = raw.c_cc.get_mut(libc::VMIN) {
        *minimum = 0;
    }
    if let Some(timeout) = raw.c_cc.get_mut(libc::VTIME) {
        *timeout = 1;
    }
    // SAFETY: both the terminal descriptor and settings are valid.
    if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &raw const raw) } == 0 {
        state.original = Some(original);
        state.raw_fd = Some(fd);
    }
}

fn disable_raw_mode() {
    let mut state = input_state();
    let (Some(original), Some(fd)) = (state.original, state.raw_fd) else {
        return;
    };
    // SAFETY: `fd` and `original` were captured by a successful raw-mode
    // transition. Keep them on failure so VM shutdown can retry restoration.
    if unsafe { libc::tcsetattr(fd, libc::TCSAFLUSH, &raw const original) } == 0 {
        state.original = None;
        state.raw_fd = None;
        // Keys that were typed ahead are for the next question. The terminal
        // dropped the rest of a key that is not complete.
        let InputState {
            unread,
            pending_keys,
            ..
        } = &mut *state;
        pending_keys.extend(iter::from_fn(|| next_key(unread, false)));
        unread.clear();
    }
    drop(state);
}

struct RawModeGuard;

impl RawModeGuard {
    fn enable() -> Self {
        enable_raw_mode();
        Self
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        disable_raw_mode();
    }
}

struct CursorGuard;

impl CursorGuard {
    fn hide() -> PyResult<Self> {
        let guard = Self;
        show(HIDE_CURSOR)?;
        Ok(guard)
    }
}

impl Drop for CursorGuard {
    fn drop(&mut self) {
        show_at_the_end(SHOW_CURSOR);
    }
}

pub(super) fn shutdown() {
    disable_raw_mode();
    let mut state = input_state();
    if state.tty_fd > libc::STDERR_FILENO {
        // SAFETY: Kipferl uniquely owns descriptors it opened for /dev/tty.
        unsafe { libc::close(state.tty_fd) };
    }
    state.tty_fd = -1;
    state.test_keys = None;
    state.test_position = 0;
    state.test_initialized = false;
    state.pending_keys.clear();
    state.unread.clear();
}

fn use_ratatui() -> bool {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return false;
    }
    let mut state = input_state();
    initialize_test_mode(&mut state);
    state.test_keys.is_none()
}

/// The text of a `str`. A lone surrogate cannot be shown and becomes "�".
fn characters(value: Obj) -> Option<String> {
    value
        .str_bytes()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn text(arguments: &Args, index: usize, name: &str) -> PyResult<String> {
    characters(arguments.get(index)?).ok_or_else(|| type_error(&format!("{name} must be a string")))
}

/// The text of any value, as `print()` shows it.
fn shown(value: Obj) -> PyResult<String> {
    if let Some(text) = characters(value) {
        return Ok(text);
    }
    Ok(characters(value.str()?).unwrap_or_default())
}

/// The choices as they are shown. A choice can be any value.
fn choice_texts(choices: Obj) -> PyResult<Vec<String>> {
    choices.map_items(shown).ok_or_else(|| {
        type_error(&format!(
            "choices must be a list or tuple, not {}",
            choices.type_name()
        ))
    })?
}

/// The place of the choice that a script names by its text or its index.
/// `None` means that `default` is neither.
fn default_choice(default: Obj, choices: &[String]) -> PyResult<Option<usize>> {
    if let Some(name) = characters(default) {
        return choices
            .iter()
            .position(|choice| *choice == name)
            .map(Some)
            .ok_or_else(|| value_error(&format!("default {name:?} is not one of the choices")));
    }
    let Some(index) = default.value().integer() else {
        return Ok(None);
    };
    usize::try_from(index)
        .ok()
        .filter(|index| *index < choices.len())
        .map(Some)
        .ok_or_else(|| value_error(&format!("default {index} is not the index of a choice")))
}

fn read_tui_key() -> io::Result<Option<u8>> {
    let Event::Key(key) = event::read()? else {
        return Ok(None);
    };
    if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
        return Ok(None);
    }
    let mapped = match key.code {
        KeyCode::Up | KeyCode::Char('k') => Some(b'u'),
        KeyCode::Down | KeyCode::Char('j') => Some(b'd'),
        KeyCode::Enter => Some(b'e'),
        KeyCode::Char(' ') => Some(b's'),
        KeyCode::Esc => return after_escape(),
        KeyCode::Char('q') => Some(b'q'),
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => Some(b'q'),
        _ => None,
    };
    Ok(mapped)
}

/// What an Escape means. On a slow connection, the rest of an arrow key can
/// come as keys of its own.
fn after_escape() -> io::Result<Option<u8>> {
    let next = || {
        if !event::poll(Duration::from_millis(u64::from(SEQUENCE_MILLISECONDS)))? {
            return Ok(None);
        }
        Ok::<_, io::Error>(match event::read()? {
            Event::Key(key) => key.code.as_char(),
            _ => None,
        })
    };
    if !matches!(next()?, Some('[' | 'O')) {
        return Ok(Some(b'q'));
    }
    loop {
        match next()? {
            Some('A') => return Ok(Some(b'u')),
            Some('B') => return Ok(Some(b'd')),
            None | Some('@'..='~') => return Ok(None),
            Some(_) => {}
        }
    }
}

fn run_ratatui_select(
    prompt: &str,
    choices: &[String],
    initial: usize,
) -> io::Result<Option<usize>> {
    // Raw mode comes first: opening the terminal asks for the cursor position and
    // would otherwise leave a gap in which the terminal turns Enter into Ctrl-J.
    let _raw = RawModeGuard::enable();
    let mut terminal = selection_tui::open_selection_terminal(choices.len())?;
    terminal.hide_cursor()?;
    let mut cursor = initial;
    let no_color = tui_core::no_color();
    let result = loop {
        selection_tui::draw_selection(
            &mut terminal,
            &SelectionView {
                prompt,
                choices,
                cursor,
                selected: None,
                no_color,
            },
        )?;
        match read_tui_key()? {
            Some(b'd') => {
                cursor = cursor
                    .saturating_add(1)
                    .checked_rem(choices.len())
                    .unwrap_or(0);
            }
            Some(b'u') => {
                cursor = cursor
                    .checked_sub(1)
                    .unwrap_or_else(|| choices.len().saturating_sub(1));
            }
            Some(b'e' | b's') => break Some(cursor),
            Some(b'q') => break None,
            _ => {}
        }
    };
    selection_tui::close_selection(&mut terminal)?;
    Ok(result)
}

fn run_ratatui_multiselect(
    prompt: &str,
    choices: &[String],
    selected: &mut [bool],
) -> io::Result<bool> {
    // Raw mode comes first: opening the terminal asks for the cursor position and
    // would otherwise leave a gap in which the terminal turns Enter into Ctrl-J.
    let _raw = RawModeGuard::enable();
    let mut terminal = selection_tui::open_selection_terminal(choices.len())?;
    terminal.hide_cursor()?;
    let mut cursor = 0;
    let no_color = tui_core::no_color();
    let result = loop {
        selection_tui::draw_selection(
            &mut terminal,
            &SelectionView {
                prompt,
                choices,
                cursor,
                selected: Some(selected),
                no_color,
            },
        )?;
        match read_tui_key()? {
            Some(b'd') => {
                cursor = cursor
                    .saturating_add(1)
                    .checked_rem(choices.len())
                    .unwrap_or(0);
            }
            Some(b'u') => {
                cursor = cursor
                    .checked_sub(1)
                    .unwrap_or_else(|| choices.len().saturating_sub(1));
            }
            Some(b's') => {
                if let Some(value) = selected.get_mut(cursor) {
                    *value = !*value;
                }
            }
            Some(b'e') => break true,
            Some(b'q') => break false,
            _ => {}
        }
    };
    selection_tui::close_selection(&mut terminal)?;
    Ok(result)
}

fn render_select(choices: &[String], selected: usize, clear: bool) -> PyResult<()> {
    for (index, choice) in choices.iter().enumerate() {
        if clear {
            show(CLEAR_LINE)?;
        }
        if index == selected {
            write_style(CYAN)?;
            show(b"  ")?;
            show(SELECT)?;
            write_text(choice)?;
            write_style(RESET)?;
        } else {
            show(b"    ")?;
            write_text(choice)?;
        }
        write_newline()?;
    }
    Ok(())
}

/// The place above or below `current`, from one end of the list to the other.
fn moved(current: usize, step: i32, count: usize) -> usize {
    let place = |value: usize| i32::try_from(value).unwrap_or(i32::MAX);
    let next = wrap_index(place(current).saturating_add(step), place(count));
    usize::try_from(next).unwrap_or(0)
}

fn cursor_up(count: usize) -> PyResult<()> {
    write_text(&format!("\x1b[{count}A"))
}

callback!(select, |arguments| {
    let question = text(arguments, 0, "prompt")?;
    let choices = arguments.get(1)?;
    let texts = choice_texts(choices)?;
    // Without choices there is no question, and so no place to start at.
    if texts.is_empty() {
        return Ok(Py::None);
    }
    let initial = arguments
        .some(2)
        .map(|default| {
            default_choice(default, &texts)?
                .ok_or_else(|| type_error("default must be the index or text of a choice"))
        })
        .transpose()?
        .unwrap_or(0);
    let chosen = choose(&question, &texts, initial)?;
    Ok(chosen
        .and_then(|index| choices.item(index))
        .map_or(Py::None, Py::Obj))
});

fn choose(question: &str, choices: &[String], initial: usize) -> PyResult<Option<usize>> {
    if use_ratatui() {
        flush()?;
        let shown: Vec<String> = choices.iter().map(|choice| plain(choice)).collect();
        if let Ok(result) = run_ratatui_select(&plain(question), &shown, initial) {
            let answer = result.and_then(|index| shown.get(index));
            write_answer(question, answer.map(String::as_str))?;
            return Ok(result);
        }
    }

    let choices: Vec<String> = choices
        .iter()
        .map(|choice| one_line(choice, None))
        .collect();
    write_question(question)?;
    write_newline()?;
    let cursor = CursorGuard::hide()?;
    let mut selected = initial;
    render_select(&choices, selected, false)?;
    let raw = RawModeGuard::enable();
    let result = loop {
        match read_key() {
            b'd' => selected = moved(selected, 1, choices.len()),
            b'u' => selected = moved(selected, -1, choices.len()),
            b'e' | b's' => break Some(selected),
            b'q' => break None,
            _ => continue,
        }
        cursor_up(choices.len())?;
        render_select(&choices, selected, true)?;
    };
    drop(raw);
    drop(cursor);
    Ok(result)
}

fn render_multiselect(
    choices: &[String],
    cursor: usize,
    selected: &[bool],
    clear: bool,
) -> PyResult<()> {
    for (index, (choice, is_selected)) in choices.iter().zip(selected).enumerate() {
        if clear {
            show(CLEAR_LINE)?;
        }
        if index == cursor {
            write_style(CYAN)?;
        }
        show(b"  ")?;
        show(if *is_selected {
            CHECKBOX_ON
        } else {
            CHECKBOX_OFF
        })?;
        write_text(choice)?;
        if index == cursor {
            write_style(RESET)?;
        }
        write_newline()?;
    }
    Ok(())
}

/// Mark the choices that `defaults` names by text or by index.
fn preselect(defaults: Obj, choices: &[String], selected: &mut [bool]) -> PyResult<()> {
    let defaults = defaults.sequence().ok_or_else(|| {
        type_error(&format!(
            "defaults must be a list or tuple, not {}",
            defaults.type_name()
        ))
    })?;
    for default in defaults {
        let index = default_choice(default, choices)?
            .ok_or_else(|| type_error("defaults must hold texts or indexes of choices"))?;
        if let Some(slot) = selected.get_mut(index) {
            *slot = true;
        }
    }
    Ok(())
}

callback!(multiselect, |arguments| {
    let question = text(arguments, 0, "prompt")?;
    let choices = arguments.get(1)?;
    let texts = choice_texts(choices)?;
    if texts.is_empty() {
        return Ok(Py::List(Vec::new()));
    }
    let mut selected = vec![false; texts.len()];
    if let Some(defaults) = arguments.some(2) {
        preselect(defaults, &texts, &mut selected)?;
    }
    if !choose_many(&question, &texts, &mut selected)? {
        return Ok(Py::List(Vec::new()));
    }
    Ok(Py::List(
        selected
            .iter()
            .enumerate()
            .filter(|(_, selected)| **selected)
            .filter_map(|(index, _)| choices.item(index).map(Py::Obj))
            .collect(),
    ))
});

/// Let the user change `selected`. False means that they cancelled.
fn choose_many(question: &str, choices: &[String], selected: &mut [bool]) -> PyResult<bool> {
    if use_ratatui() {
        flush()?;
        let shown: Vec<String> = choices.iter().map(|choice| plain(choice)).collect();
        if let Ok(confirmed) = run_ratatui_multiselect(&plain(question), &shown, selected) {
            let chosen: Vec<&str> = shown
                .iter()
                .zip(&*selected)
                .filter(|(_, selected)| **selected)
                .map(|(choice, _)| choice.as_str())
                .collect();
            let answer = if chosen.is_empty() {
                "none".to_owned()
            } else {
                chosen.join(", ")
            };
            write_answer(question, confirmed.then_some(answer.as_str()))?;
            return Ok(confirmed);
        }
    }

    let choices: Vec<String> = choices
        .iter()
        .map(|choice| one_line(choice, None))
        .collect();
    write_question(question)?;
    write_style(DIM)?;
    show(b" (space to toggle, enter to confirm)")?;
    write_style(RESET)?;
    write_newline()?;

    let cursor_guard = CursorGuard::hide()?;
    let mut cursor = 0;
    render_multiselect(&choices, cursor, selected, false)?;
    let raw = RawModeGuard::enable();
    let confirmed = loop {
        match read_key() {
            b'd' => cursor = moved(cursor, 1, choices.len()),
            b'u' => cursor = moved(cursor, -1, choices.len()),
            b's' => {
                if let Some(value) = selected.get_mut(cursor) {
                    *value = !*value;
                }
            }
            b'e' => break true,
            b'q' => break false,
            _ => continue,
        }
        cursor_up(choices.len())?;
        render_multiselect(&choices, cursor, selected, true)?;
    };
    drop(raw);
    drop(cursor_guard);
    Ok(confirmed)
}

callback!(confirm, |arguments| {
    let question = text(arguments, 0, "prompt")?;
    let default = arguments.get(1)?.truthy()?;
    write_question(&question)?;
    show(b" ")?;
    write_style(DIM)?;
    show(if default { b"(Y/n)" } else { b"(y/N)" })?;
    write_style(RESET)?;
    show(b" ")?;

    let raw = RawModeGuard::enable();
    let result = loop {
        match read_key() {
            b'y' | b'Y' => break true,
            b'n' | b'N' | b'q' => break false,
            b'e' => break default,
            _ => {}
        }
    };
    drop(raw);

    write_style(CYAN)?;
    show(if result { b"Yes" } else { b"No" })?;
    write_style(RESET)?;
    write_newline()?;
    Ok(Py::Bool(result))
});

/// Whether the Escape byte that was just read began the sequence of another
/// key, such as an arrow. This reads the rest of that sequence.
fn escape_begins_a_sequence() -> bool {
    let mut state = input_state();
    if state.test_keys.is_some() {
        return false;
    }
    let fd = ensure_tty_fd(&mut state);
    drop(state);
    let mut sequence = vec![0x1b];
    while is_unfinished(&sequence) && arrives(fd) {
        match read_raw_character() {
            0 | END_OF_INPUT => break,
            byte => sequence.push(byte),
        }
    }
    if let [0x1b, rest @ ..] = &*sequence
        && !matches!(rest, [b'[' | b'O', ..])
    {
        // In a pipe, what follows an Escape is for the next question. A
        // terminal drops it, together with everything else that was typed.
        let mut state = input_state();
        if state.raw_fd.is_none() {
            state.unread.extend(rest);
        }
        drop(state);
        return false;
    }
    true
}

/// The character that starts with `first`, or `None` if it is not UTF-8.
fn read_character(first: u8) -> Option<char> {
    let mut bytes = vec![first];
    while bytes.len() < character_length(first) {
        match read_raw_character() {
            byte @ 0x80..=0xbf => bytes.push(byte),
            _ => return None,
        }
    }
    std::str::from_utf8(&bytes).ok()?.chars().next()
}

/// Read a line that the user types, or `None` if they cancel. `echo` shows it.
fn read_text(echo: bool) -> PyResult<Option<String>> {
    let _raw = RawModeGuard::enable();
    let mut input = String::new();
    let mut is_full = false;
    loop {
        match read_raw_character() {
            b'\r' | b'\n' => return Ok(Some(input)),
            END_OF_INPUT if !input.is_empty() => return Ok(Some(input)),
            0x03 | END_OF_INPUT => return Ok(None),
            0x1b => {
                if !escape_begins_a_sequence() {
                    return Ok(None);
                }
            }
            0x7f | 0x08 => {
                is_full = false;
                if let Some(removed) = input.pop()
                    && echo
                {
                    let columns = width(removed.encode_utf8(&mut [0; 4]));
                    write_text(&"\x08 \x08".repeat(columns))?;
                }
            }
            byte @ (b' '..=b'~' | 0x80..) => {
                // What does not fit is lost, and never answers the next question.
                let Some(character) = read_character(byte) else {
                    continue;
                };
                is_full |= input.len().saturating_add(character.len_utf8()) > MAX_TEXT;
                if !is_full {
                    input.push(character);
                    if echo {
                        write_text(character.encode_utf8(&mut [0; 4]))?;
                    }
                }
            }
            _ => {}
        }
    }
}

callback!(prompt, |arguments| {
    let question = text(arguments, 0, "message")?;
    let default = arguments.some(1).map(shown).transpose()?;
    write_question(&question)?;
    if let Some(default) = default.as_deref() {
        write_style(DIM)?;
        write_text(&format!(" ({})", one_line(default, None)))?;
        write_style(RESET)?;
    }
    show(b" ")?;
    let answer = read_text(true)?.filter(|answer| !answer.is_empty());
    write_newline()?;
    Ok(answer.or(default).unwrap_or_default().into())
});

callback!(password, |arguments| {
    let question = text(arguments, 0, "message")?;
    write_question(&question)?;
    show(b" ")?;
    let answer = read_text(false)?;
    write_newline()?;
    Ok(answer.unwrap_or_default().into())
});

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::iter;

    use super::{map_key_name, map_raw_key_name, next_key};

    #[test]
    fn injected_tokens_trim_separators_and_stop_at_exhaustion() {
        let mut state = super::InputState {
            tty_fd: -1,
            original: None,
            raw_fd: None,
            test_keys: Some(b" , \tup  , ,enter, backspace\t,".to_vec()),
            test_position: 0,
            test_initialized: true,
            pending_keys: VecDeque::new(),
            unread: Vec::new(),
        };
        assert_eq!(super::read_test_token(&mut state, false), b'u');
        assert_eq!(super::read_test_token(&mut state, true), b'\r');
        assert_eq!(super::read_test_token(&mut state, true), 0x7f);
        // Exhausted keys end the input: selections cancel, text prompts end.
        assert_eq!(super::read_test_token(&mut state, false), b'q');
        assert_eq!(super::read_test_token(&mut state, true), 0x04);
        state.test_position = usize::MAX;
        assert_eq!(super::read_test_token(&mut state, false), b'q');
    }

    #[test]
    fn maps_navigation_test_tokens() {
        assert_eq!(map_key_name(b"up"), b'u');
        assert_eq!(map_key_name(b"down"), b'd');
        assert_eq!(map_key_name(b"enter"), b'e');
        assert_eq!(map_key_name(b"space"), b's');
        assert_eq!(map_key_name(b"escape"), b'q');
        assert_eq!(map_key_name(b"backspace"), b'b');
        assert_eq!(map_key_name(b"j"), b'd');
        assert_eq!(map_key_name(b"k"), b'u');
        assert_eq!(map_key_name(b"yes"), 0);
    }

    #[test]
    fn queues_batched_terminal_keys_and_arrow_sequences() {
        let typed = b"j\r\x1b[A \x1bx\x1b";
        for split in 0..=typed.len() {
            let (first, second) = typed.split_at(split);
            let mut unread = first.to_vec();
            let mut keys: Vec<u8> = iter::from_fn(|| next_key(&mut unread, false)).collect();
            unread.extend(second);
            keys.extend(iter::from_fn(|| next_key(&mut unread, false)));
            assert_eq!(unread, b"\x1b", "{split}");
            keys.extend(iter::from_fn(|| next_key(&mut unread, true)));
            assert_eq!(keys, b"deusqxq", "{split}");
        }
    }

    #[test]
    fn maps_raw_test_tokens() {
        assert_eq!(map_raw_key_name(b"enter"), b'\r');
        assert_eq!(map_raw_key_name(b"space"), b' ');
        assert_eq!(map_raw_key_name(b"escape"), 0x1b);
        assert_eq!(map_raw_key_name(b"backspace"), 0x7f);
        assert_eq!(map_raw_key_name(b"x"), b'x');
        assert_eq!(map_raw_key_name(b"text"), 0);
    }
}
