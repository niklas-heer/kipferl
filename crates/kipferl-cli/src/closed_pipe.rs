//! A quiet end when the reader of our output goes away, as in
//! `kipferl deps catalog | head`.
//!
//! The signal `SIGPIPE` would end the process at once. That is not good here:
//! `kipferl add` has to remove its lock, and a build its unfinished files. So
//! the write fails, the command stops with that error and cleans up, and only
//! the message about it is left out.

use std::cell::Cell;
use std::io::{self, Write};

/// The exit status that a shell reports for a program that `SIGPIPE` ended.
pub const EXIT_STATUS: u8 = 141;

/// A writer that remembers in `closed` that nobody reads any more. Standard
/// output and standard error share `closed`, so no message follows.
pub struct Watched<'a, W: Write> {
    inner: W,
    closed: &'a Cell<bool>,
}

impl<'a, W: Write> Watched<'a, W> {
    pub const fn new(inner: W, closed: &'a Cell<bool>) -> Self {
        Self { inner, closed }
    }

    fn attempt<T>(&mut self, write: impl FnOnce(&mut W) -> io::Result<T>) -> io::Result<T> {
        if self.closed.get() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let result = write(&mut self.inner);
        if let Err(error) = &result
            && error.kind() == io::ErrorKind::BrokenPipe
        {
            self.closed.set(true);
        }
        result
    }
}

impl<W: Write> Write for Watched<'_, W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.attempt(|inner| inner.write(buffer))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.attempt(Write::flush)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io::{self, Write};

    use super::Watched;

    struct Failing(io::ErrorKind);

    impl Write for Failing {
        fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
            Err(self.0.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn no_message_follows_after_the_reader_went_away() {
        let closed = Cell::new(false);
        let mut output = Watched::new(Failing(io::ErrorKind::BrokenPipe), &closed);
        let mut messages = Vec::new();
        assert!(output.write_all(b"row").is_err());
        assert!(closed.get());
        assert!(
            Watched::new(&mut messages, &closed)
                .write_all(b"error")
                .is_err()
        );
        assert!(messages.is_empty());
    }

    #[test]
    fn other_errors_still_get_their_message() {
        let closed = Cell::new(false);
        let mut output = Watched::new(Failing(io::ErrorKind::StorageFull), &closed);
        assert!(output.write_all(b"row").is_err());
        assert!(!closed.get());
    }
}
