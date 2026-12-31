//! Buffered byte streams over file descriptors: the core of `open()`.
//!
//! One `ByteStream` backs a binary file, the text file around it, and its
//! `buffer` and `raw` views, so all of them share one position. Operations are
//! restartable: when a signal interrupts a system call they return
//! `Fail::Interrupted` with every byte accounted for, and the caller may run
//! Python signal handlers before it tries again.
use std::ffi::{c_int, c_void};
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use super::filesystem_core::file_identity;

/// Matches `io.DEFAULT_BUFFER_SIZE`.
pub const BUFFER_SIZE: usize = 8192;

pub type Shared = Arc<Mutex<ByteStream>>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fail {
    Os(c_int),
    Interrupted,
    /// A stream over a Python object needs its next chunk.
    NeedMore,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    /// Read and write the descriptor itself.
    Descriptor,
    /// Write through C stdio, which the rest of the runtime uses for
    /// standard output as well.
    StandardOutput,
    /// Bytes come from and go to a Python object.
    Object,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Access {
    pub read: bool,
    pub write: bool,
    pub append: bool,
}

pub struct ByteStream {
    pub fd: c_int,
    pub target: Target,
    pub access: Access,
    pub close_fd: bool,
    pub closed: bool,
    /// Zero for an unbuffered stream.
    pub capacity: usize,
    buffer: Vec<u8>,
    position: usize,
    pending: Vec<u8>,
    end_of_object: bool,
    identity: Option<(u64, u64)>,
}

/// Streams that may hold written data, for `flush_all` and `is_unwritten`.
static WRITERS: Mutex<Vec<Weak<Mutex<ByteStream>>>> = Mutex::new(Vec::new());

pub fn lock(stream: &Shared) -> MutexGuard<'_, ByteStream> {
    stream.lock().unwrap_or_else(PoisonError::into_inner)
}

fn writers() -> MutexGuard<'static, Vec<Weak<Mutex<ByteStream>>>> {
    WRITERS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn last_error() -> c_int {
    io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or(libc::EIO)
}

fn failure() -> Fail {
    match last_error() {
        libc::EINTR => Fail::Interrupted,
        errno => Fail::Os(errno),
    }
}

fn count(result: isize) -> Result<usize, Fail> {
    usize::try_from(result).map_err(|_| failure())
}

/// For calls that only tell an error through `errno`.
pub fn set_error(errno: c_int) {
    #[cfg(target_os = "linux")]
    // SAFETY: the C library returns this thread's own `errno`.
    unsafe {
        *libc::__errno_location() = errno;
    }
    #[cfg(not(target_os = "linux"))]
    // SAFETY: the C library returns this thread's own `errno`.
    unsafe {
        *libc::__error() = errno;
    }
}

/// One `read` system call into a new vector.
pub fn read_descriptor(fd: c_int, size: usize) -> Result<Vec<u8>, Fail> {
    let mut data = Vec::<u8>::new();
    if data.try_reserve_exact(size).is_err() {
        return Err(Fail::Os(libc::ENOMEM));
    }
    // SAFETY: the vector owns `size` writable bytes behind its pointer.
    let received = count(unsafe { libc::read(fd, data.as_mut_ptr().cast(), size) })?;
    // SAFETY: the kernel initialized the first `received` bytes.
    unsafe { data.set_len(received) };
    Ok(data)
}

/// One `write` system call.
pub fn write_descriptor(fd: c_int, data: &[u8]) -> Result<usize, Fail> {
    // SAFETY: `data` is readable for its whole length.
    count(unsafe { libc::write(fd, data.as_ptr().cast(), data.len()) })
}

pub fn identity(fd: c_int) -> Option<(u64, u64)> {
    file_identity(&file_status(fd)?)
}

pub fn file_status(fd: c_int) -> Option<libc::stat> {
    let mut status = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: `status` is writable; success initializes all of it.
    unsafe { (libc::fstat(fd, status.as_mut_ptr()) == 0).then(|| status.assume_init()) }
}

impl ByteStream {
    pub fn open(fd: c_int, target: Target, access: Access, capacity: usize) -> Shared {
        let stream = Arc::new(Mutex::new(Self {
            fd,
            target,
            access,
            close_fd: true,
            closed: false,
            capacity,
            buffer: Vec::new(),
            position: 0,
            pending: Vec::new(),
            end_of_object: false,
            identity: (access.write && target == Target::Descriptor)
                .then(|| identity(fd))
                .flatten(),
        }));
        if access.write {
            let mut writers = writers();
            writers.retain(|writer| writer.strong_count() > 0);
            writers.push(Arc::downgrade(&stream));
        }
        stream
    }

    /// Bytes that were read ahead and not consumed yet.
    pub fn unread(&self) -> &[u8] {
        self.buffer.get(self.position..).unwrap_or(&[])
    }

    pub fn consume(&mut self, size: usize) {
        self.position = self.position.saturating_add(size).min(self.buffer.len());
    }

    pub fn take(&mut self, size: usize) -> Vec<u8> {
        let unread = self.unread();
        let taken = unread.get(..size).unwrap_or(unread).to_vec();
        self.consume(taken.len());
        taken
    }

    /// Give a stream over a Python object its next chunk. An empty chunk is
    /// the end of the input.
    pub fn feed(&mut self, data: &[u8]) {
        self.compact();
        self.buffer.extend_from_slice(data);
        self.end_of_object = data.is_empty();
    }

    /// Replace everything that is left to read, after transcoding it.
    pub fn replace_unread(&mut self, data: Vec<u8>) {
        self.buffer = data;
        self.position = 0;
    }

    fn compact(&mut self) {
        if self.position > 0 {
            self.buffer.drain(..self.position);
            self.position = 0;
        }
    }

    /// Read more input behind the unread bytes. Zero means end of file.
    pub fn fill(&mut self) -> Result<usize, Fail> {
        self.fill_at_least(0)
    }

    pub fn fill_at_least(&mut self, wanted: usize) -> Result<usize, Fail> {
        self.compact();
        if self.target == Target::Object {
            return if std::mem::take(&mut self.end_of_object) {
                Ok(0)
            } else {
                Err(Fail::NeedMore)
            };
        }
        let data = read_descriptor(self.fd, wanted.clamp(BUFFER_SIZE, 1 << 20))?;
        self.buffer.extend_from_slice(&data);
        Ok(data.len())
    }

    /// Read until the end of the file.
    pub fn fill_all(&mut self) -> Result<(), Fail> {
        self.before_read()?;
        let mut wanted = file_status(self.fd)
            .and_then(|status| usize::try_from(status.st_size).ok())
            .map_or(0, |size| size.saturating_add(1));
        while self.fill_at_least(wanted)? > 0 {
            wanted = self.buffer.len().max(wanted);
        }
        Ok(())
    }

    /// Have `size` unread bytes, or fewer at the end of the file.
    pub fn fill_to(&mut self, size: usize) -> Result<(), Fail> {
        self.before_read()?;
        while self.unread().len() < size {
            let missing = size.saturating_sub(self.unread().len());
            if self.fill_at_least(missing)? == 0 {
                break;
            }
        }
        Ok(())
    }

    fn before_read(&mut self) -> Result<(), Fail> {
        if self.pending.is_empty() {
            Ok(())
        } else {
            self.flush()
        }
    }

    /// The next line, at most `limit` bytes long.
    pub fn read_line(&mut self, limit: Option<usize>) -> Result<Vec<u8>, Fail> {
        self.before_read()?;
        let mut searched = 0;
        loop {
            let unread = self.unread();
            let newline = unread
                .get(searched..)
                .and_then(|rest| rest.iter().position(|byte| *byte == b'\n'))
                .map(|index| searched.saturating_add(index).saturating_add(1));
            let limit = limit.filter(|limit| unread.len() >= *limit);
            if let Some(end) = newline.into_iter().chain(limit).min() {
                return Ok(self.take(end));
            }
            searched = unread.len();
            if self.fill()? == 0 {
                return Ok(self.take(usize::MAX));
            }
        }
    }

    /// Accept data for writing. `write_out` moves it to the file.
    pub fn push(&mut self, data: &[u8]) -> Result<(), Fail> {
        self.before_write()?;
        self.pending.extend_from_slice(data);
        Ok(())
    }

    fn before_write(&mut self) -> Result<(), Fail> {
        let unread = self.unread().len();
        if unread > 0 && self.target == Target::Descriptor {
            // Reading moved the descriptor past the position the program sees.
            self.seek_descriptor(
                i64::try_from(unread).map_or(0, i64::wrapping_neg),
                libc::SEEK_CUR,
            )?;
        }
        self.buffer.clear();
        self.position = 0;
        Ok(())
    }

    /// Write out the pending data when it exceeds the buffer.
    pub fn write_out(&mut self) -> Result<(), Fail> {
        if self.pending.len() > self.capacity || self.target == Target::StandardOutput {
            self.drain()
        } else {
            Ok(())
        }
    }

    fn drain(&mut self) -> Result<(), Fail> {
        while !self.pending.is_empty() {
            let written = match self.target {
                Target::Descriptor => write_descriptor(self.fd, &self.pending)?,
                Target::StandardOutput => match console::write(&self.pending) {
                    Ok(written) => written,
                    Err(fail) => {
                        if fail != Fail::Interrupted {
                            self.pending.clear();
                        }
                        return Err(fail);
                    }
                },
                Target::Object => return Ok(()),
            };
            self.pending.drain(..written.min(self.pending.len()));
        }
        Ok(())
    }

    pub fn flush(&mut self) -> Result<(), Fail> {
        self.drain()?;
        if self.target == Target::StandardOutput {
            console::flush()?;
        }
        Ok(())
    }

    fn seek_descriptor(&self, offset: i64, whence: c_int) -> Result<i64, Fail> {
        // SAFETY: `lseek` only takes integers.
        let result = unsafe { libc::lseek(self.fd, offset, whence) };
        if result < 0 {
            Err(failure())
        } else {
            Ok(result)
        }
    }

    pub fn seek(&mut self, offset: i64, whence: c_int) -> Result<i64, Fail> {
        self.flush()?;
        let unread = i64::try_from(self.unread().len()).unwrap_or(0);
        let offset = if whence == libc::SEEK_CUR {
            offset.saturating_sub(unread)
        } else {
            offset
        };
        let position = self.seek_descriptor(offset, whence)?;
        self.buffer.clear();
        self.position = 0;
        Ok(position)
    }

    pub fn tell(&self) -> Result<i64, Fail> {
        let descriptor = self.seek_descriptor(0, libc::SEEK_CUR)?;
        let unread = i64::try_from(self.unread().len()).unwrap_or(0);
        let pending = i64::try_from(self.pending.len()).unwrap_or(0);
        Ok(descriptor.saturating_sub(unread).saturating_add(pending))
    }

    pub fn is_seekable(&self) -> bool {
        self.target != Target::Object && self.seek_descriptor(0, libc::SEEK_CUR).is_ok()
    }

    pub fn truncate(&mut self, size: Option<i64>) -> Result<i64, Fail> {
        self.flush()?;
        let size = match size {
            Some(size) => size,
            None => self.tell()?,
        };
        // SAFETY: `ftruncate` only takes integers.
        if unsafe { libc::ftruncate(self.fd, size) } == 0 {
            Ok(size)
        } else {
            Err(failure())
        }
    }

    /// Flush and release the descriptor. After an error other than an
    /// interruption the stream is closed as well, as in `CPython`.
    pub fn close(&mut self) -> Result<(), Fail> {
        if self.closed {
            return Ok(());
        }
        let flushed = self.flush();
        if flushed == Err(Fail::Interrupted) {
            return flushed;
        }
        self.closed = true;
        self.pending = Vec::new();
        self.buffer = Vec::new();
        self.position = 0;
        if self.close_fd && self.target == Target::Descriptor && self.fd >= 0 {
            // SAFETY: this stream owns the descriptor and closes it once.
            if unsafe { libc::close(self.fd) } != 0
                && let Fail::Os(errno) = failure()
            {
                return flushed.and(Err(Fail::Os(errno)));
            }
        }
        flushed
    }

    /// Give up the descriptor without closing it.
    pub const fn detach(&mut self) {
        self.closed = true;
        self.close_fd = false;
    }
}

impl Drop for ByteStream {
    fn drop(&mut self) {
        // An abandoned file is written and closed, as when CPython frees it.
        while self.close() == Err(Fail::Interrupted) {}
    }
}

/// Whether an open stream still holds unwritten data for this file.
///
/// `CPython` frees an abandoned file object at once, so `open(p, "w").write(x)`
/// is on disk when the next statement runs. This runtime frees it at the next
/// garbage collection. Callers collect garbage before they look at a file for
/// which this returns true, which gives the same result.
pub fn is_unwritten(file: (u64, u64)) -> bool {
    writers().iter().filter_map(Weak::upgrade).any(|stream| {
        stream
            .try_lock()
            .is_ok_and(|stream| stream.identity == Some(file) && !stream.pending.is_empty())
    })
}

/// Whether any open stream holds unwritten data.
pub fn has_unwritten() -> bool {
    writers().iter().filter_map(Weak::upgrade).any(|stream| {
        stream
            .try_lock()
            .is_ok_and(|stream| !stream.pending.is_empty())
    })
}

/// Write out every stream, when the process ends.
pub fn flush_all() {
    let streams: Vec<Shared> = writers().iter().filter_map(Weak::upgrade).collect();
    for stream in streams {
        if let Ok(mut stream) = stream.try_lock()
            && !stream.closed
        {
            while stream.flush() == Err(Fail::Interrupted) {}
        }
    }
}

/// Standard output through C stdio.
///
/// The engine, the terminal modules and error reports already meet in that
/// buffer, so sharing it keeps all output in order.
pub mod console {
    use std::ffi::c_int;
    use std::sync::Mutex;

    use super::{BUFFER_SIZE, Fail, c_void, failure, identity};

    unsafe extern "C" {
        #[cfg_attr(target_os = "macos", link_name = "__stdoutp")]
        static stdout: *mut libc::FILE;
        #[cfg_attr(target_os = "macos", link_name = "fpurge")]
        fn __fpurge(stream: *mut libc::FILE);
    }

    /// `_IOFBF`, which the libc crate does not declare; zero in glibc, musl
    /// and macOS.
    const FULLY_BUFFERED: c_int = 0;

    /// The `errno` of a failed flush and the file it wrote to.
    pub type LostOutput = (c_int, Option<(u64, u64)>);

    /// The last failed flush.
    static BROKEN: Mutex<Option<LostOutput>> = Mutex::new(None);

    fn handle() -> *mut libc::FILE {
        // SAFETY: C stdio sets this pointer before `main` and never changes it.
        unsafe { stdout }
    }

    /// Use `CPython`'s buffer size unless standard output is a terminal, which
    /// stays line-buffered. Must run before the first write.
    pub fn configure() {
        // SAFETY: `isatty` only takes an integer.
        if unsafe { libc::isatty(libc::STDOUT_FILENO) } == 0 {
            let buffer = Box::leak(vec![0_u8; BUFFER_SIZE].into_boxed_slice());
            // SAFETY: nothing was written yet, and the leaked buffer lives as
            // long as the process.
            unsafe {
                libc::setvbuf(
                    handle(),
                    buffer.as_mut_ptr().cast(),
                    FULLY_BUFFERED,
                    BUFFER_SIZE,
                )
            };
        }
    }

    pub fn write(data: &[u8]) -> Result<usize, Fail> {
        // SAFETY: `data` is readable for its length and the stream is open.
        let written =
            unsafe { libc::fwrite(data.as_ptr().cast::<c_void>(), 1, data.len(), handle()) };
        if written < data.len() {
            let fail = report();
            if fail != Fail::Interrupted {
                // Like CPython, drop what the program knows is lost, so that
                // the exit does not fail on it a second time.
                // SAFETY: the stream is open.
                unsafe { __fpurge(handle()) };
            }
            return Err(fail);
        }
        Ok(written)
    }

    pub fn flush() -> Result<(), Fail> {
        // SAFETY: the stream is open for the life of the process.
        if unsafe { libc::fflush(handle()) } == 0 {
            return Ok(());
        }
        let fail = report();
        if let Fail::Os(errno) = fail
            && let Ok(mut broken) = BROKEN.lock()
        {
            *broken = Some((errno, identity(libc::STDOUT_FILENO)));
        }
        Err(fail)
    }

    /// The last failed flush so far, for `forget_closed_pipe`.
    pub fn remembered() -> Option<LostOutput> {
        BROKEN.lock().ok().and_then(|broken| *broken)
    }

    /// Forget a closed pipe that was found after `before`, and drop what it did
    /// not take. For output that may get lost without a word.
    pub fn forget_closed_pipe(before: Option<LostOutput>) {
        let found = remembered();
        if found != before && matches!(found, Some((libc::EPIPE, _))) {
            // SAFETY: the stream is open.
            unsafe { __fpurge(handle()) };
            if let Ok(mut broken) = BROKEN.lock() {
                *broken = before;
            }
        }
    }

    fn report() -> Fail {
        let fail = failure();
        // SAFETY: the stream is open; clearing its error flag lets the
        // program write again after it redirected the descriptor.
        unsafe { libc::clearerr(handle()) };
        fail
    }

    /// The error that lost output for good, or zero when its cause is unknown.
    ///
    /// A failed `write` does not count, because the program saw its exception.
    /// Neither does a failed flush after which the program pointed standard
    /// output at another file, which is how programs silence a closed pipe.
    pub fn lost_output() -> Option<c_int> {
        // SAFETY: the stream is open. Its flag is only set when code outside
        // this module flushed it, because `report` clears the flag.
        if unsafe { libc::ferror(handle()) } != 0 {
            return Some(0);
        }
        let (errno, file) = (*BROKEN.lock().ok()?)?;
        (file == identity(libc::STDOUT_FILENO)).then_some(errno)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::fd::IntoRawFd;

    use super::{Access, ByteStream, Shared, Target, flush_all, identity, is_unwritten, lock};

    fn open(name: &str, content: &[u8]) -> (std::path::PathBuf, Shared) {
        let path =
            std::env::temp_dir().join(format!("kipferl-stream-{}-{name}", std::process::id()));
        fs::write(&path, content).expect("write fixture");
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .expect("open fixture");
        let access = Access {
            read: true,
            write: true,
            append: false,
        };
        let stream = ByteStream::open(file.into_raw_fd(), Target::Descriptor, access, 16);
        (path, stream)
    }

    #[test]
    fn reads_lines_and_writes_at_the_position_the_reader_sees() {
        let (path, stream) = open("update", b"one\ntwo\nthree");
        let mut reader = lock(&stream);
        assert_eq!(reader.read_line(None), Ok(b"one\n".to_vec()));
        assert_eq!(reader.tell(), Ok(4));
        assert_eq!(reader.read_line(Some(2)), Ok(b"tw".to_vec()));
        reader.push(b"O").expect("push");
        assert_eq!(reader.tell(), Ok(7));
        assert_eq!(reader.read_line(None), Ok(b"\n".to_vec()));
        assert_eq!(reader.read_line(None), Ok(b"three".to_vec()));
        assert_eq!(reader.read_line(None), Ok(Vec::new()));
        drop(reader);
        drop(stream);
        assert_eq!(fs::read(&path).expect("read"), b"one\ntwO\nthree");
        fs::remove_file(path).expect("remove fixture");
    }

    #[test]
    fn knows_which_files_have_unwritten_data() {
        let (path, stream) = open("unwritten", b"");
        let file = identity(lock(&stream).fd).expect("identity");
        assert!(!is_unwritten(file));
        lock(&stream).push(b"text").expect("push");
        lock(&stream)
            .write_out()
            .expect("small writes stay buffered");
        assert!(is_unwritten(file));
        flush_all();
        assert!(!is_unwritten(file));
        assert_eq!(fs::read(&path).expect("read"), b"text");
        fs::remove_file(path).expect("remove fixture");
    }
}
