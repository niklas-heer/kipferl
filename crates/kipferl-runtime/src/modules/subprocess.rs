//! `subprocess`: `CPython`'s interface over native spawning, waiting and
//! pipe transfer.
//!
//! One thread serves all pipes of a child with `poll`, so neither side can
//! block the other however much each of them writes. Captured output grows in
//! memory and is never cut off.
use std::ffi::{CString, c_int, c_short, c_uint};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::codec;
use super::file_types::{parse_encoding, parse_errors};
use super::filesystem_core::{PathArgument, c_integer, path_argument};
use super::os::{environment_block, new_pipe, settle_all};
use super::os_error::{raise_decode, raise_encode, raise_errno};
use super::py_api::{
    Args, Error, Obj, Py, PyResult, bind, callback, drop_state, import, module, new_object,
    new_type, object_type, raise, run_source, type_error, value_error,
};
use super::signal;
use super::stream::last_error;
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"subprocess",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_: Value) {
    if let Some(module) = module(c"subprocess") {
        new_type(module, c"_Child", object_type(), Some(drop_state::<Child>));
        new_type(
            module,
            c"_Transfer",
            object_type(),
            Some(drop_state::<Mutex<Transfer>>),
        );
        bind(
            module,
            c"_spawn(args, executable, cwd, env, streams, close_fds, pass_fds, restore_signals, start_new_session, process_group, umask, preexec_fn)",
            spawn,
        );
        bind(module, c"_process_id(child)", process_id);
        bind(module, c"_wait(child, timeout)", wait);
        bind(module, c"_transfer(stdin, input, outputs)", transfer);
        bind(module, c"_advance(transfer, timeout)", advance);
        bind(module, c"_outputs(transfer)", outputs);
        bind(module, c"_encode(text, encoding, errors)", encode);
        bind(module, c"_decode(data, encoding, errors)", decode);
        run_source(
            module,
            c"subprocess.py",
            include_str!("python/subprocess.py"),
        );
    }
}

// ---------------------------------------------------------------------------
// Starting a process
// ---------------------------------------------------------------------------

/// Everything the child does before the new program runs, prepared in advance:
/// a forked child must not allocate.
struct Plan {
    arguments: Vec<CString>,
    /// Where the program may be, in search order.
    candidates: Vec<CString>,
    directory: Option<CString>,
    environment: Option<Vec<CString>>,
    /// Sources for descriptors 0, 1 and 2. All of them are above 2.
    streams: [Option<OwnedFd>; 3],
    close_others: bool,
    passed: Vec<c_int>,
    restore_signals: bool,
    new_session: bool,
    process_group: Option<libc::pid_t>,
    umask: Option<libc::mode_t>,
    before_exec: Option<Obj>,
}

/// What went wrong in the child.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Directory = 1,
    Callback = 2,
    Program = 3,
}

/// Fails with the current `errno` when a system call returned an error.
const fn succeeded(stage: Stage, result: c_int) -> Result<(), Stage> {
    if result == -1 { Err(stage) } else { Ok(()) }
}

impl Plan {
    /// Turn the forked child into the new program. Returns only on failure.
    ///
    /// # Safety
    /// Only for a freshly forked child: this changes the whole process.
    unsafe fn run(
        &self,
        words: &[*const libc::c_char],
        variables: Option<&[*const libc::c_char]>,
    ) -> Stage {
        // SAFETY: upheld by the caller.
        if let Err(stage) = unsafe { self.prepare() } {
            return stage;
        }
        let mut failure = 0;
        for candidate in &self.candidates {
            // SAFETY: both tables end with a null pointer, and their strings
            // live in the plan.
            unsafe {
                if let Some(variables) = variables {
                    libc::execve(candidate.as_ptr(), words.as_ptr(), variables.as_ptr());
                } else {
                    libc::execv(candidate.as_ptr(), words.as_ptr());
                }
            }
            let errno = last_error();
            // A program that exists but cannot run says more than the
            // directories without one.
            if failure == 0 && errno != libc::ENOENT && errno != libc::ENOTDIR {
                failure = errno;
            }
        }
        if failure != 0 {
            set_error(failure);
        }
        Stage::Program
    }

    /// # Safety
    /// As for `run`.
    unsafe fn prepare(&self) -> Result<(), Stage> {
        // SAFETY: these calls take integers and prepared strings only.
        unsafe {
            for (target, source) in (0..).zip(&self.streams) {
                if let Some(source) = source {
                    succeeded(Stage::Program, libc::dup2(source.as_raw_fd(), target))?;
                }
            }
            if let Some(directory) = &self.directory {
                succeeded(Stage::Directory, libc::chdir(directory.as_ptr()))?;
            }
            if let Some(umask) = self.umask {
                libc::umask(umask);
            }
            if self.restore_signals {
                // The runtime ignores these two.
                libc::signal(libc::SIGPIPE, libc::SIG_DFL);
                libc::signal(libc::SIGXFSZ, libc::SIG_DFL);
            }
            if self.new_session {
                succeeded(Stage::Program, libc::setsid())?;
            }
            if let Some(group) = self.process_group {
                succeeded(Stage::Program, libc::setpgid(0, group))?;
            }
        }
        if let Some(function) = self.before_exec {
            function.call(&[]).map_err(|_| Stage::Callback)?;
        }
        if self.close_others {
            close_at_exec();
        }
        for descriptor in &self.passed {
            // SAFETY: `fcntl` with F_SETFD only takes integers.
            succeeded(Stage::Program, unsafe {
                libc::fcntl(*descriptor, libc::F_SETFD, 0)
            })?;
        }
        Ok(())
    }
}

/// Mark every descriptor above the standard streams to close at `exec`.
fn close_at_exec() {
    #[cfg(target_os = "linux")]
    {
        const CLOSE_RANGE_CLOEXEC: c_uint = 4;
        const LOWEST: c_uint = 3;
        // SAFETY: the call only takes integers and only changes flags.
        let result = unsafe {
            libc::syscall(
                libc::SYS_close_range,
                LOWEST,
                c_uint::MAX,
                CLOSE_RANGE_CLOEXEC,
            )
        };
        if result == 0 {
            return;
        }
    }
    // SAFETY: `sysconf` and `fcntl` with F_SETFD only take integers.
    unsafe {
        let limit = libc::sysconf(libc::_SC_OPEN_MAX).clamp(256, 65_536);
        for descriptor in 3..c_int::try_from(limit).unwrap_or(65_536) {
            libc::fcntl(descriptor, libc::F_SETFD, libc::FD_CLOEXEC);
        }
    }
}

fn set_error(errno: c_int) {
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

fn pointers(strings: &[CString]) -> Vec<*const libc::c_char> {
    strings
        .iter()
        .map(|text| text.as_ptr())
        .chain([std::ptr::null()])
        .collect()
}

/// The places to look for a program, searched in the child's own `PATH`.
fn candidates(program: &[u8], environment: Option<&[CString]>) -> PyResult<Vec<CString>> {
    let terminated =
        |path: Vec<u8>| CString::new(path).map_err(|_| value_error("embedded null byte"));
    if program.contains(&b'/') {
        return Ok(vec![terminated(program.to_vec())?]);
    }
    let search = environment.map_or_else(
        || std::env::var_os("PATH").map(std::os::unix::ffi::OsStringExt::into_vec),
        |variables| {
            variables
                .iter()
                .find_map(|entry| entry.as_bytes().strip_prefix(b"PATH="))
                .map(<[u8]>::to_vec)
        },
    );
    search
        .unwrap_or_else(|| b"/bin:/usr/bin".to_vec())
        .split(|byte| *byte == b':')
        .map(|directory| {
            let mut path = directory.to_vec();
            if !path.is_empty() && !path.ends_with(b"/") {
                path.push(b'/');
            }
            path.extend_from_slice(program);
            terminated(path)
        })
        .collect()
}

/// A private copy above the standard streams, so that no `dup2` in the child
/// overwrites the source of another one.
fn above_standard(descriptor: c_int) -> PyResult<OwnedFd> {
    // SAFETY: `fcntl` with F_DUPFD_CLOEXEC only takes integers.
    let copy = unsafe { libc::fcntl(descriptor, libc::F_DUPFD_CLOEXEC, 3) };
    if copy < 0 {
        return Err(raise_errno(last_error(), None, None));
    }
    // SAFETY: the call returned a new descriptor that nothing else owns.
    Ok(unsafe { OwnedFd::from_raw_fd(copy) })
}

/// A child that was started and possibly not waited for yet.
struct Child {
    process: libc::pid_t,
    finished: AtomicBool,
}

/// Children whose `Popen` object is gone. The next start reaps them, as in
/// `CPython`.
static ABANDONED: Mutex<Vec<libc::pid_t>> = Mutex::new(Vec::new());

fn abandoned() -> MutexGuard<'static, Vec<libc::pid_t>> {
    ABANDONED.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drop for Child {
    fn drop(&mut self) {
        if !self.finished.load(Ordering::Relaxed) {
            abandoned().push(self.process);
        }
    }
}

fn reap_abandoned() {
    abandoned().retain(|process| {
        // SAFETY: a null status is allowed.
        unsafe { libc::waitpid(*process, std::ptr::null_mut(), libc::WNOHANG) == 0 }
    });
}

fn class(name: &std::ffi::CStr) -> PyResult<kipferl_pocketpy_sys::py_Type> {
    import(c"subprocess")?
        .attribute(name)?
        .as_type()
        .ok_or_else(|| raise(Error::Runtime, "subprocess is not initialized"))
}

fn child(arguments: &Args) -> PyResult<&'static Child> {
    let object = arguments.get(0)?;
    if object.type_id() != class(c"_Child")? {
        return Err(type_error("expected a child process"));
    }
    // SAFETY: the check above establishes the type, and only `spawn` creates
    // instances of it.
    Ok(unsafe { object.state::<Child>() })
}

fn path_list(value: Obj, message: &str) -> PyResult<Vec<PathArgument>> {
    value
        .sequence()
        .ok_or_else(|| type_error(message))?
        .into_iter()
        .map(path_argument)
        .collect()
}

fn plan(arguments: &Args, program: &PathArgument) -> PyResult<Plan> {
    let environment = arguments.some(3).map(environment_block).transpose()?;
    let mut streams = [None, None, None];
    let given = arguments.get(4)?.sequence().unwrap_or_default();
    for (stream, source) in streams.iter_mut().zip(given) {
        let descriptor = c_integer(source)?;
        if descriptor >= 0 {
            *stream = Some(above_standard(descriptor)?);
        }
    }
    Ok(Plan {
        arguments: path_list(arguments.get(0)?, "args must be a sequence")?
            .iter()
            .map(PathArgument::c_string)
            .collect::<PyResult<_>>()?,
        candidates: candidates(&program.bytes, environment.as_deref())?,
        directory: arguments
            .some(2)
            .map(|path| path_argument(path)?.c_string())
            .transpose()?,
        environment,
        streams,
        close_others: arguments.get(5)?.truthy()?,
        passed: arguments
            .get(6)?
            .sequence()
            .unwrap_or_default()
            .into_iter()
            .map(c_integer)
            .collect::<PyResult<_>>()?,
        restore_signals: arguments.get(7)?.truthy()?,
        new_session: arguments.get(8)?.truthy()?,
        process_group: arguments.some(9).map(c_integer).transpose()?,
        umask: arguments
            .some(10)
            .map(c_integer)
            .transpose()?
            .and_then(|mask| libc::mode_t::try_from(mask).ok()),
        before_exec: arguments.some(11),
    })
}

callback!(spawn, |arguments| {
    let program = path_argument(arguments.get(1)?)?;
    let plan = plan(arguments, &program)?;
    let words = pointers(&plan.arguments);
    let variables = plan.environment.as_deref().map(pointers);
    settle_all();
    reap_abandoned();
    let (reader, writer) = report_pipe()?;
    // SAFETY: the interpreter runs on one thread, so the child is complete. It
    // only runs `Plan::run` and leaves without unwinding.
    let process = unsafe { libc::fork() };
    if process < 0 {
        return Err(raise_errno(last_error(), None, None));
    }
    if process == 0 {
        // SAFETY: this is the forked child.
        unsafe {
            let stage = plan.run(&words, variables.as_deref());
            let [a, b, c, d] = last_error().to_ne_bytes();
            let report = [stage.code(), a, b, c, d];
            libc::write(writer.as_raw_fd(), report.as_ptr().cast(), report.len());
            libc::_exit(255)
        }
    }
    drop(writer);
    let report = read_report(&reader)?;
    let Some((stage, errno)) = report else {
        let child = Child {
            process,
            finished: AtomicBool::new(false),
        };
        return Ok(new_object(class(c"_Child")?, child).to_py());
    };
    // SAFETY: a null status is allowed; the child has already failed.
    while unsafe { libc::waitpid(process, std::ptr::null_mut(), 0) } < 0
        && last_error() == libc::EINTR
    {}
    Err(if stage == Stage::Callback.code() {
        let error = import(c"subprocess")?
            .attribute(c"SubprocessError")?
            .call(&[Py::from("Exception occurred in preexec_fn.")])?;
        super::py_api::raise_object(error)
    } else if stage == Stage::Directory.code() {
        raise_errno(errno, Some(arguments.get(2)?.to_py()), None)
    } else {
        raise_errno(errno, Some(program.shown.to_py()), None)
    })
});

impl Stage {
    const fn code(self) -> u8 {
        match self {
            Self::Directory => 1,
            Self::Callback => 2,
            Self::Program => 3,
        }
    }
}

/// A pipe for the child's error report. Its writing end is above the standard
/// streams, where no `dup2` in the child replaces it.
fn report_pipe() -> PyResult<(OwnedFd, OwnedFd)> {
    let [reader, writer] = new_pipe().map_err(|errno| raise_errno(errno, None, None))?;
    // SAFETY: the pipe is new, so nothing else owns its ends.
    let (reader, writer) = unsafe { (OwnedFd::from_raw_fd(reader), OwnedFd::from_raw_fd(writer)) };
    let writer = above_standard(writer.as_raw_fd())?;
    Ok((reader, writer))
}

/// What the child reports; nothing when the new program runs, because `exec`
/// closed the pipe.
fn read_report(reader: &OwnedFd) -> PyResult<Option<(u8, c_int)>> {
    let mut report = [0_u8; 5];
    loop {
        // SAFETY: the buffer is writable for its length. The child writes the
        // report in one piece.
        let size =
            unsafe { libc::read(reader.as_raw_fd(), report.as_mut_ptr().cast(), report.len()) };
        if size > 0 {
            let [stage, a, b, c, d] = report;
            return Ok(Some((stage, c_int::from_ne_bytes([a, b, c, d]))));
        }
        if size == 0 {
            return Ok(None);
        }
        // Handlers wait until the child is known, or it would be lost.
        if last_error() != libc::EINTR {
            return Err(raise_errno(last_error(), None, None));
        }
    }
}

callback!(process_id, |arguments| Ok(Py::Int(i64::from(
    child(arguments)?.process
))));

// ---------------------------------------------------------------------------
// Waiting
// ---------------------------------------------------------------------------

/// A moment to give up at. `None` waits forever.
fn deadline(value: Option<Obj>) -> PyResult<Option<Instant>> {
    let Some(value) = value else {
        return Ok(None);
    };
    let seconds = value.float()?.max(0.0);
    Ok(Duration::try_from_secs_f64(seconds)
        .ok()
        .and_then(|duration| Instant::now().checked_add(duration)))
}

// The wait status of a child, or `None` when the time is over.
callback!(wait, |arguments| {
    let child = child(arguments)?;
    let timed = arguments.some(1).is_some();
    let deadline = deadline(arguments.some(1))?;
    let mut pause = Duration::from_micros(250);
    loop {
        let mut status = 0;
        let options = if timed { libc::WNOHANG } else { 0 };
        // SAFETY: `status` is writable.
        let result = unsafe { libc::waitpid(child.process, &raw mut status, options) };
        if result == child.process {
            child.finished.store(true, Ordering::Relaxed);
            return Ok(Py::Int(i64::from(status)));
        }
        if result < 0 {
            match last_error() {
                libc::EINTR => signal::run_pending()?,
                // Somebody else reaped the child. `CPython` calls that success.
                libc::ECHILD => {
                    child.finished.store(true, Ordering::Relaxed);
                    return Ok(Py::Int(0));
                }
                errno => return Err(raise_errno(errno, None, None)),
            }
            continue;
        }
        let left = deadline.map_or(Duration::MAX, |deadline| {
            deadline.saturating_duration_since(Instant::now())
        });
        if left.is_zero() {
            return Ok(Py::None);
        }
        pause = pause.saturating_mul(2).min(Duration::from_millis(50));
        rest(pause.min(left));
        signal::run_pending()?;
    }
});

/// Sleep until the time is over or a signal arrives.
fn rest(duration: Duration) {
    let request = libc::timespec {
        tv_sec: duration.as_secs().try_into().unwrap_or(libc::time_t::MAX),
        tv_nsec: duration.subsec_nanos().into(),
    };
    // SAFETY: `request` is initialized, and the remainder is not wanted.
    unsafe { libc::nanosleep(&raw const request, std::ptr::null_mut()) };
}

// ---------------------------------------------------------------------------
// Moving data through the pipes
// ---------------------------------------------------------------------------

/// How much one `read` or `write` moves. Linux pipes hold this much.
const CHUNK: usize = 64 * 1024;

struct Output {
    descriptor: c_int,
    data: Vec<u8>,
    open: bool,
}

/// The data that one `communicate` call moves. It survives a timeout, so that
/// the next call continues where this one stopped.
struct Transfer {
    stdin: Option<c_int>,
    input: Vec<u8>,
    written: usize,
    outputs: Vec<Output>,
}

enum Progress {
    Finished,
    /// All input is written, so the program must close its end of the pipe.
    InputDone,
    TimedOut,
    Interrupted,
    TooLarge,
    Failed(c_int),
}

impl Transfer {
    fn step(&mut self, timeout: c_int) -> Progress {
        if self.stdin.is_some() && self.written == self.input.len() {
            self.stdin = None;
            return Progress::InputDone;
        }
        let watch = |fd: c_int, events: c_short| libc::pollfd {
            fd,
            events,
            revents: 0,
        };
        let mut watched: Vec<libc::pollfd> = self
            .outputs
            .iter()
            .filter(|output| output.open)
            .map(|output| watch(output.descriptor, libc::POLLIN))
            .collect();
        if let Some(stdin) = self.stdin {
            watched.push(watch(stdin, libc::POLLOUT));
        }
        if watched.is_empty() {
            return Progress::Finished;
        }
        let count = libc::nfds_t::try_from(watched.len()).unwrap_or(0);
        // SAFETY: `watched` holds `count` initialized entries.
        let ready = unsafe { libc::poll(watched.as_mut_ptr(), count, timeout) };
        match ready {
            0 => return Progress::TimedOut,
            1.. => {}
            _ if last_error() == libc::EINTR => return Progress::Interrupted,
            _ => return Progress::Failed(last_error()),
        }
        for entry in watched.iter().filter(|entry| entry.revents != 0) {
            let moved = if entry.events == libc::POLLOUT {
                self.write(entry.fd)
            } else {
                self.read(entry.fd)
            };
            if let Err(stop) = moved {
                return stop;
            }
        }
        Progress::Interrupted
    }

    fn write(&mut self, stdin: c_int) -> Result<(), Progress> {
        let rest = self.input.get(self.written..).unwrap_or_default();
        let size = rest.len().min(CHUNK);
        // SAFETY: `rest` is readable for `size` bytes. The pipe does not block.
        let written = unsafe { libc::write(stdin, rest.as_ptr().cast(), size) };
        if let Ok(written) = usize::try_from(written) {
            self.written = self.written.saturating_add(written);
            return Ok(());
        }
        match last_error() {
            libc::EAGAIN | libc::EINTR => Ok(()),
            // The child does not want more input. That is not an error.
            libc::EPIPE => {
                self.written = self.input.len();
                Ok(())
            }
            errno => Err(Progress::Failed(errno)),
        }
    }

    fn read(&mut self, descriptor: c_int) -> Result<(), Progress> {
        let Some(output) = self
            .outputs
            .iter_mut()
            .find(|output| output.open && output.descriptor == descriptor)
        else {
            return Ok(());
        };
        // One Python object holds at most 2 GiB. Stop before data gets lost.
        let limit = usize::try_from(c_int::MAX).unwrap_or(usize::MAX);
        if output.data.len().saturating_add(CHUNK) > limit
            || output.data.try_reserve(CHUNK).is_err()
        {
            return Err(Progress::TooLarge);
        }
        let space = output.data.spare_capacity_mut();
        let size = space.len().min(CHUNK);
        // SAFETY: the spare capacity is writable for `size` bytes.
        let size = unsafe { libc::read(descriptor, space.as_mut_ptr().cast(), size) };
        match usize::try_from(size) {
            Ok(0) => output.open = false,
            Ok(size) => {
                let length = output.data.len().saturating_add(size);
                // SAFETY: `read` initialized `size` bytes after the old length.
                unsafe { output.data.set_len(length) };
            }
            Err(_) => match last_error() {
                libc::EAGAIN | libc::EINTR => {}
                errno => return Err(Progress::Failed(errno)),
            },
        }
        Ok(())
    }
}

callback!(transfer, |arguments| {
    let stdin = arguments.some(0).map(c_integer).transpose()?;
    let input = arguments
        .some(1)
        .map(|input| input.bytes_like())
        .transpose()?
        .unwrap_or_default();
    if let Some(stdin) = stdin {
        // SAFETY: `fcntl` only takes integers here. This end of the pipe
        // belongs to this process alone, so the child does not notice.
        unsafe {
            let flags = libc::fcntl(stdin, libc::F_GETFL);
            libc::fcntl(stdin, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
    let outputs = arguments
        .get(2)?
        .sequence()
        .unwrap_or_default()
        .into_iter()
        .map(|descriptor| {
            Ok(Output {
                descriptor: c_integer(descriptor)?,
                data: Vec::new(),
                open: true,
            })
        })
        .collect::<PyResult<Vec<_>>>()?;
    let state = Transfer {
        stdin,
        input,
        written: 0,
        outputs,
    };
    Ok(new_object(class(c"_Transfer")?, Mutex::new(state)).to_py())
});

fn state(arguments: &Args) -> PyResult<MutexGuard<'static, Transfer>> {
    let object = arguments.get(0)?;
    if object.type_id() != class(c"_Transfer")? {
        return Err(type_error("expected a transfer"));
    }
    // SAFETY: the check above establishes the type, and only `transfer`
    // creates instances of it.
    let state = unsafe { object.state::<Mutex<Transfer>>() };
    Ok(state.lock().unwrap_or_else(PoisonError::into_inner))
}

// Move data until everything is done ("finished"), the input is written
// ("input"), or the time is over ("timeout").
callback!(advance, |arguments| {
    let deadline = deadline(arguments.some(1))?;
    let timed = arguments.some(1).is_some();
    loop {
        let left = deadline.map(|deadline| deadline.saturating_duration_since(Instant::now()));
        // Rounded up, so that the last moment does not spin.
        let timeout = left.map_or(-1, |left| {
            c_int::try_from(left.as_micros().div_ceil(1000)).unwrap_or(c_int::MAX)
        });
        // The guard must end before Python code runs.
        let progress = state(arguments)?.step(timeout);
        match progress {
            Progress::Finished => return Ok(Py::from("finished")),
            Progress::InputDone => return Ok(Py::from("input")),
            Progress::TimedOut if timed && left.is_none_or(|left| left.is_zero()) => {
                return Ok(Py::from("timeout"));
            }
            Progress::TimedOut => {}
            Progress::Interrupted => {
                signal::run_pending()?;
                if left.is_some_and(|left| left.is_zero()) {
                    return Ok(Py::from("timeout"));
                }
            }
            Progress::TooLarge => {
                return Err(raise(
                    Error::Memory,
                    "captured output is larger than 2 GiB; write it to a file or read the pipe in parts",
                ));
            }
            Progress::Failed(errno) => return Err(raise_errno(errno, None, None)),
        }
    }
});

callback!(outputs, |arguments| {
    let state = state(arguments)?;
    Ok(Py::List(
        state
            .outputs
            .iter()
            .map(|output| Py::Bytes(output.data.clone()))
            .collect(),
    ))
});

callback!(encode, |arguments| {
    let value = arguments.get(0)?;
    let text = value.str_bytes().ok_or_else(|| {
        type_error(&format!(
            "write() argument must be str, not {}",
            value.type_name()
        ))
    })?;
    let encoding = parse_encoding(&arguments.get(1)?.string().unwrap_or_default())?;
    let errors = parse_errors(&arguments.get(2)?.string().unwrap_or_default())?;
    codec::encode(&text, encoding, errors, false)
        .map(Py::Bytes)
        .map_err(|error| raise_encode(&error, &text))
});

// Decoded text with every line end turned into `\n`.
callback!(decode, |arguments| {
    let data = arguments.get(0)?.bytes_like()?;
    let encoding = parse_encoding(&arguments.get(1)?.string().unwrap_or_default())?;
    let errors = parse_errors(&arguments.get(2)?.string().unwrap_or_default())?;
    let text =
        codec::decode(&data, encoding, errors).map_err(|error| raise_decode(&error, data))?;
    Ok(Py::Str(universal_newlines(text)))
});

fn universal_newlines(text: Vec<u8>) -> Vec<u8> {
    if !text.contains(&b'\r') {
        return text;
    }
    let mut result = Vec::with_capacity(text.len());
    let mut after_return = false;
    for byte in text {
        if !(after_return && byte == b'\n') {
            result.push(if byte == b'\r' { b'\n' } else { byte });
        }
        after_return = byte == b'\r';
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_ends_become_line_feeds() {
        assert_eq!(
            universal_newlines(b"a\r\nb\rc\n\r\n\r".to_vec()),
            b"a\nb\nc\n\n\n"
        );
    }

    #[test]
    fn looks_in_the_path_of_the_child() {
        let environment = [c"A=1".to_owned(), c"PATH=/x::/y/".to_owned()];
        let found = candidates(b"tool", Some(&environment))
            .ok()
            .expect("candidates");
        assert_eq!(
            found,
            [
                c"/x/tool".to_owned(),
                c"tool".to_owned(),
                c"/y/tool".to_owned()
            ]
        );
        let found = candidates(b"./tool", Some(&environment))
            .ok()
            .expect("candidates");
        assert_eq!(found, [c"./tool".to_owned()]);
    }

    /// A child that fills both pipes while its input is still being written.
    #[test]
    fn moves_all_data_without_blocking() {
        use std::io::pipe;
        use std::os::fd::IntoRawFd;
        use std::process::{Command, Stdio};
        const SIZE: usize = 3_000_000;
        let (stdin_reader, stdin) = pipe().expect("stdin");
        let (stdout, stdout_writer) = pipe().expect("stdout");
        let (stderr, stderr_writer) = pipe().expect("stderr");
        let mut child = Command::new("sh")
            .args(["-c", "head -c 3000000 /dev/zero >&2; cat"])
            .stdin(Stdio::from(stdin_reader))
            .stdout(Stdio::from(stdout_writer))
            .stderr(Stdio::from(stderr_writer))
            .spawn()
            .expect("spawn");
        let stdin = stdin.into_raw_fd();
        // SAFETY: the descriptor is open and only takes flags here.
        unsafe { libc::fcntl(stdin, libc::F_SETFL, libc::O_NONBLOCK) };
        let output = |descriptor| Output {
            descriptor,
            data: Vec::new(),
            open: true,
        };
        let mut transfer = Transfer {
            stdin: Some(stdin),
            input: vec![b'x'; SIZE],
            written: 0,
            outputs: vec![output(stdout.as_raw_fd()), output(stderr.as_raw_fd())],
        };
        loop {
            match transfer.step(10_000) {
                Progress::Finished => break,
                Progress::InputDone => {
                    // SAFETY: the test owns this descriptor.
                    unsafe { libc::close(stdin) };
                }
                Progress::Interrupted => {}
                _ => panic!("the transfer stopped"),
            }
        }
        assert!(child.wait().expect("wait").success());
        let sizes: Vec<_> = transfer
            .outputs
            .iter()
            .map(|output| output.data.len())
            .collect();
        assert_eq!(sizes, [SIZE, SIZE]);
    }
}
