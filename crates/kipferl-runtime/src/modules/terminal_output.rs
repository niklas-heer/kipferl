//! Where `tui`, `input` and `term` write. Their output keeps its place between
//! the output of `print()`, also in a pipe or a file.

use std::mem::MaybeUninit;

use kipferl_pocketpy_sys as ffi;

use super::py_api::{self, Kept, Obj, Py, PyResult, attempt};
use super::stream::console;
use crate::native::predefined_type;

/// Do something with a stream. An output that nobody reads any more is not the
/// fault of a table or a prompt: the program goes on, and its end reports what
/// was lost.
fn ignore_lost_output<T>(operation: impl FnOnce() -> PyResult<T>) -> PyResult<()> {
    attempt(
        predefined_type(ffi::py_PredefinedType_tp_OSError),
        operation,
    )?;
    Ok(())
}

fn stream(name: &std::ffi::CStr) -> Option<Obj> {
    py_api::module(c"sys")?
        .dict_attribute(name)
        .filter(|stream| !stream.is_none())
}

/// The `sys.stdout` that the program set itself, for example with
/// `contextlib.redirect_stdout()`.
fn replaced() -> Option<Obj> {
    stream(c"stdout").filter(|output| {
        !stream(c"__stdout__").is_some_and(|original| original.value().is_identical(output.value()))
    })
}

/// Write to `sys.stdout`, as `print()` does, and show it at once.
pub(super) fn write(text: &str) -> PyResult<()> {
    let Some(output) = stream(c"stdout") else {
        return Ok(());
    };
    let output = Kept::new(output);
    ignore_lost_output(|| {
        output.get().call_method(c"write", &[Py::from(text)])?;
        if let Some(flush) = output.get().lookup(c"flush")? {
            flush.call(&[])?;
        }
        Ok(())
    })
}

/// Write to the terminal itself, behind everything that the program printed.
pub(super) fn write_directly(bytes: &[u8]) -> PyResult<()> {
    flush()?;
    show(bytes);
    Ok(())
}

/// The same for a function that has called `flush` before.
pub(super) fn show(bytes: &[u8]) {
    if !bytes.is_empty() {
        let _ = console::write(bytes).and_then(|_| console::flush());
    }
}

/// Write out what the program printed.
pub(super) fn flush() -> PyResult<()> {
    stream(c"__stdout__").map_or(Ok(()), |output| {
        let output = Kept::new(output);
        ignore_lost_output(|| output.get().call_method(c"flush", &[]))
    })
}

/// The columns and rows of the terminal behind the standard output.
pub(super) fn terminal_size() -> Option<(u16, u16)> {
    let mut window = MaybeUninit::<libc::winsize>::uninit();
    // SAFETY: `window` points to writable storage and stdout is a valid file
    // descriptor. A successful ioctl initializes the structure.
    let window = unsafe {
        if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, window.as_mut_ptr()) == -1 {
            return None;
        }
        window.assume_init()
    };
    (window.ws_col > 0).then_some((window.ws_col, window.ws_row))
}

/// The columns that `write` can use, or `None` if no terminal shows the text.
pub(super) fn columns() -> Option<usize> {
    if replaced().is_some() {
        return None;
    }
    terminal_size().map(|(columns, _)| usize::from(columns))
}
