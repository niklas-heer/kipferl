//! `term`: control of the terminal itself. The signatures here are the ones in
//! `stubs/term.pyi`. A test compares them.

use std::ffi::c_int;
use std::io::{self, BufRead, IsTerminal, Read as _};
use std::mem::MaybeUninit;
use std::ptr;
use std::sync::{Mutex, MutexGuard};

use super::py_api::{Args, Error, Obj, Py, PyResult, callback, raise, type_error};
use super::term_core::{self, DecodedKey, SEQUENCE_MILLISECONDS};
use super::terminal_output::{flush, terminal_size, write_directly};
use crate::native::{NativeModule, NativeSignature};

const SIGNATURES: &[NativeSignature] = &[
    NativeSignature {
        signature: c"size()",
        callback: size,
    },
    NativeSignature {
        signature: c"raw_mode(enabled)",
        callback: raw_mode,
    },
    NativeSignature {
        signature: c"read_key()",
        callback: read_key,
    },
    NativeSignature {
        signature: c"cursor_pos(x, y)",
        callback: cursor_pos,
    },
    NativeSignature {
        signature: c"cursor_up(n=1)",
        callback: cursor_up,
    },
    NativeSignature {
        signature: c"cursor_down(n=1)",
        callback: cursor_down,
    },
    NativeSignature {
        signature: c"cursor_left(n=1)",
        callback: cursor_left,
    },
    NativeSignature {
        signature: c"cursor_right(n=1)",
        callback: cursor_right,
    },
    NativeSignature {
        signature: c"clear()",
        callback: clear,
    },
    NativeSignature {
        signature: c"clear_line()",
        callback: clear_line,
    },
    NativeSignature {
        signature: c"hide_cursor()",
        callback: hide_cursor,
    },
    NativeSignature {
        signature: c"show_cursor()",
        callback: show_cursor,
    },
    NativeSignature {
        signature: c"is_tty()",
        callback: is_tty,
    },
    NativeSignature {
        signature: c"write(text)",
        callback: write,
    },
];

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"term",
    kind: crate::native::NativeModuleKind::Create,
    functions: &[],
    signatures: SIGNATURES,
    int_constants: &[],
    type_aliases: &[],
    initializer: None,
};

#[derive(Default)]
struct RawModeState {
    original: Option<libc::termios>,
}

static RAW_MODE: Mutex<RawModeState> = Mutex::new(RawModeState { original: None });

enum RawModeError {
    Read,
    Enable,
}

fn raw_mode_state() -> MutexGuard<'static, RawModeState> {
    RAW_MODE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn enable_raw_mode() -> Result<(), RawModeError> {
    let mut state = raw_mode_state();
    if state.original.is_some() {
        return Ok(());
    }

    let mut original = MaybeUninit::<libc::termios>::uninit();
    // SAFETY: `original` points to writable storage and stdin is a valid file
    // descriptor. A zero return initializes the entire `termios` value.
    if unsafe { libc::tcgetattr(libc::STDIN_FILENO, original.as_mut_ptr()) } != 0 {
        return Err(RawModeError::Read);
    }
    // SAFETY: the successful `tcgetattr` call initialized `original`.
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

    // SAFETY: both the file descriptor and initialized settings are valid for
    // the duration of this call.
    if unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSAFLUSH, &raw const raw) } != 0 {
        return Err(RawModeError::Enable);
    }
    state.original = Some(original);
    drop(state);
    Ok(())
}

fn restore_raw_mode() {
    let mut state = raw_mode_state();
    let Some(original) = state.original else {
        return;
    };
    // SAFETY: stdin and the saved settings were valid when raw mode was
    // enabled. Retain the saved value if restoration fails so shutdown gets
    // another opportunity to restore it.
    if unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSAFLUSH, &raw const original) } == 0 {
        state.original = None;
    }
}

pub(super) fn shutdown() {
    restore_raw_mode();
}

callback!(size, |_| {
    // What most terminals start with stands in for one that is not there.
    let (columns, rows) = terminal_size().unwrap_or((80, 24));
    Ok(Py::Tuple(vec![
        Py::Int(i64::from(columns)),
        Py::Int(i64::from(rows)),
    ]))
});

callback!(raw_mode, |arguments| {
    let enabled = arguments
        .get(0)?
        .value()
        .boolean()
        .ok_or_else(|| type_error("expected bool"))?;
    if enabled {
        enable_raw_mode().map_err(|error| {
            let message = match error {
                RawModeError::Read => "failed to read terminal settings",
                RawModeError::Enable => "failed to enable raw mode",
            };
            raise(Error::Runtime, message)
        })?;
    } else {
        restore_raw_mode();
    }
    Ok(Py::None)
});

/// Whether something to read comes within the time that the parts of one key
/// need. `select` also knows terminals on macOS, which `poll` does not.
pub(super) fn arrives(descriptor: c_int) -> bool {
    if !usize::try_from(descriptor).is_ok_and(|descriptor| descriptor < libc::FD_SETSIZE) {
        return false;
    }
    let mut descriptors = MaybeUninit::<libc::fd_set>::uninit();
    let mut wait = libc::timeval {
        tv_sec: 0,
        tv_usec: libc::suseconds_t::from(SEQUENCE_MILLISECONDS).saturating_mul(1000),
    };
    // SAFETY: `FD_ZERO` initializes the set, the descriptor is in its range,
    // and all pointers stay valid during the call.
    unsafe {
        libc::FD_ZERO(descriptors.as_mut_ptr());
        libc::FD_SET(descriptor, descriptors.as_mut_ptr());
        libc::select(
            descriptor.saturating_add(1),
            descriptors.as_mut_ptr(),
            ptr::null_mut(),
            ptr::null_mut(),
            &raw mut wait,
        ) > 0
    }
}

/// Take one key from what arrived. Other keys wait for the next calls.
/// `arrives` tells whether more of an unfinished sequence comes soon.
fn take_key(input: &mut impl BufRead, arrives: impl Fn() -> bool) -> io::Result<Py> {
    let mut bytes = input.fill_buf()?.to_vec();
    let mut taken = 0;
    while term_core::is_unfinished(&bytes) && arrives() {
        input.consume(bytes.len().saturating_sub(taken));
        taken = bytes.len();
        let more = input.fill_buf()?;
        if more.is_empty() {
            break;
        }
        bytes.extend_from_slice(more);
    }
    let (key, length) = term_core::decode_key(&bytes);
    input.consume(length.saturating_sub(taken));
    let mut text = match key {
        DecodedKey::None => return Ok(Py::None),
        DecodedKey::Named(name) => return Ok(Py::from(name)),
        DecodedKey::Text(text) => text.to_vec(),
    };
    let missing = term_core::missing_bytes(&text);
    input.take(missing).read_to_end(&mut text)?;
    Ok(Py::from(String::from_utf8_lossy(&text).into_owned()))
}

callback!(read_key, |_| {
    flush()?;
    Ok(take_key(&mut io::stdin().lock(), || arrives(libc::STDIN_FILENO)).unwrap_or(Py::None))
});

fn number(value: Obj, name: &str) -> PyResult<i64> {
    value
        .value()
        .integer()
        .ok_or_else(|| type_error(&format!("{name} must be int")))
}

fn send(bytes: &[u8]) -> PyResult<Py> {
    write_directly(bytes)?;
    Ok(Py::None)
}

callback!(cursor_pos, |arguments| {
    let x = number(arguments.get(0)?, "x")?;
    let y = number(arguments.get(1)?, "y")?;
    let sequence = term_core::cursor_position(x, y)
        .ok_or_else(|| raise(Error::Runtime, "failed to format cursor position"))?;
    send(sequence.as_bytes())
});

fn move_cursor(arguments: &Args, direction: char) -> PyResult<Py> {
    let count = arguments
        .some(0)
        .map_or(Ok(1), |count| number(count, "n"))?;
    send(term_core::cursor_move(count, direction).as_bytes())
}

callback!(cursor_up, |arguments| move_cursor(arguments, 'A'));
callback!(cursor_down, |arguments| move_cursor(arguments, 'B'));
callback!(cursor_left, |arguments| move_cursor(arguments, 'D'));
callback!(cursor_right, |arguments| move_cursor(arguments, 'C'));
callback!(clear, |_| send(b"\x1b[2J\x1b[H"));
callback!(clear_line, |_| send(b"\x1b[2K\r"));
callback!(hide_cursor, |_| send(b"\x1b[?25l"));
callback!(show_cursor, |_| send(b"\x1b[?25h"));
callback!(is_tty, |_| Ok(Py::Bool(io::stdout().is_terminal())));

callback!(write, |arguments| {
    let text = arguments
        .get(0)?
        .str_bytes()
        .ok_or_else(|| type_error("text must be a string"))?;
    send(&text)
});
