//! Where `tui`, `input` and `term` write. Their output keeps its place between
//! the output of `print()`, also in a pipe or a file.

use std::mem::MaybeUninit;

use super::file_types::raw_call;
use super::py_api::{self, Kept, Obj, Py, PyResult, attempt, builtin};
use super::stream::console;

/// Do something with a stream. When nobody reads a pipe any more, the program
/// goes on. It gets every other error, for example that the disk is full.
fn ignore_closed_pipe<T>(operation: impl FnOnce() -> PyResult<T>) -> PyResult<()> {
    match builtin(c"BrokenPipeError").and_then(|class| class.as_type()) {
        Some(class) => attempt(class, operation).map(drop),
        None => operation().map(drop),
    }
}

/// The same for the output of these modules, which nobody misses when the pipe
/// is closed. What `print()` left in the buffer has to be written before: the
/// end of the program still reports that this was lost.
fn write_own<T>(operation: impl FnOnce() -> PyResult<T>) -> PyResult<()> {
    let before = console::remembered();
    let result = ignore_closed_pipe(operation);
    console::forget_closed_pipe(before);
    result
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
    flush()?;
    write_own(|| {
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
    show(bytes)
}

/// The same for a function that has called `flush` before.
pub(super) fn show(bytes: &[u8]) -> PyResult<()> {
    if bytes.is_empty() {
        return Ok(());
    }
    write_own(|| {
        raw_call(|| console::write(bytes))?;
        raw_call(console::flush)
    })
}

/// The same for a clean-up, which can run while an exception is on its way.
#[cfg(feature = "interactive")]
pub(super) fn show_at_the_end(bytes: &[u8]) {
    let before = console::remembered();
    let _ = console::write(bytes).and_then(|_| console::flush());
    console::forget_closed_pipe(before);
}

/// Write out what the program printed.
pub(super) fn flush() -> PyResult<()> {
    stream(c"__stdout__").map_or(Ok(()), |output| {
        let output = Kept::new(output);
        ignore_closed_pipe(|| output.get().call_method(c"flush", &[]))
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
