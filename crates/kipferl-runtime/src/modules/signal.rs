//! Python signal handlers on top of `sigaction`.
//!
//! The C handler only records the signal and asks the interpreter for a trace
//! event. The interpreter then runs the Python handler before the next line,
//! or right away when a blocking system call returns `EINTR`. Programs that
//! receive no signals pay nothing for this.
use std::ffi::{CStr, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};

use kipferl_pocketpy_sys as ffi;

use super::filesystem_core::c_integer;
use super::os_error::{raise_errno, strerror};
use super::py_api::{
    Args, Kept, Obj, Py, PyResult, Raised, bind, callback, module, new_module, raise_named,
    raise_object, run_python_asset, set_trace, type_error, value_error,
};
use super::stream::last_error;
use crate::native::{NativeModule, NativeModuleKind, Value};

const SIGNALS: &[(&CStr, c_int)] = &[
    (c"SIGHUP", libc::SIGHUP),
    (c"SIGINT", libc::SIGINT),
    (c"SIGQUIT", libc::SIGQUIT),
    (c"SIGILL", libc::SIGILL),
    (c"SIGTRAP", libc::SIGTRAP),
    (c"SIGABRT", libc::SIGABRT),
    (c"SIGBUS", libc::SIGBUS),
    (c"SIGFPE", libc::SIGFPE),
    (c"SIGKILL", libc::SIGKILL),
    (c"SIGUSR1", libc::SIGUSR1),
    (c"SIGSEGV", libc::SIGSEGV),
    (c"SIGUSR2", libc::SIGUSR2),
    (c"SIGPIPE", libc::SIGPIPE),
    (c"SIGALRM", libc::SIGALRM),
    (c"SIGTERM", libc::SIGTERM),
    (c"SIGCHLD", libc::SIGCHLD),
    (c"SIGCONT", libc::SIGCONT),
    (c"SIGSTOP", libc::SIGSTOP),
    (c"SIGTSTP", libc::SIGTSTP),
    (c"SIGTTIN", libc::SIGTTIN),
    (c"SIGTTOU", libc::SIGTTOU),
    (c"SIGURG", libc::SIGURG),
    (c"SIGXCPU", libc::SIGXCPU),
    (c"SIGXFSZ", libc::SIGXFSZ),
    (c"SIGVTALRM", libc::SIGVTALRM),
    (c"SIGPROF", libc::SIGPROF),
    (c"SIGWINCH", libc::SIGWINCH),
    (c"SIGIO", libc::SIGIO),
    (c"SIGSYS", libc::SIGSYS),
];

#[cfg(target_os = "linux")]
const COUNT: usize = 65;
#[cfg(not(target_os = "linux"))]
const COUNT: usize = 32;

static PENDING: [AtomicBool; COUNT] = [const { AtomicBool::new(false) }; COUNT];
static ANY_PENDING: AtomicBool = AtomicBool::new(false);

pub(super) const MODULE: NativeModule = NativeModule {
    name: c"signal",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

fn initialize(_: Value) {
    if let (Some(module), Some(core)) = (module(c"signal"), module(c"_signal")) {
        for (name, value) in SIGNALS {
            let _ = module.set_dict(name, &Py::Int(i64::from(*value)));
        }
        let names = SIGNALS
            .iter()
            .map(|(name, value)| {
                Py::Tuple(vec![
                    Py::from(name.to_string_lossy().into_owned()),
                    Py::Int(i64::from(*value)),
                ])
            })
            .collect();
        let _ = core.set_dict(c"names", &Py::List(names));
        run_python_asset!(module, c"signal.py", "python/signal.py");
    }
}

/// Create `_signal` and turn Ctrl-C into `KeyboardInterrupt`.
pub fn register() {
    let core = new_module(c"_signal");
    let handlers = (0..COUNT).map(|_| Py::None).collect();
    let _ = core.set_dict(c"handlers", &Py::List(handlers));
    let _ = core.set_dict(c"NSIG", &Py::Int(i64::try_from(COUNT).unwrap_or(i64::MAX)));
    let functions: &[(&CStr, crate::native::Callback)] = &[
        (c"signal(signalnum, handler)", set_handler),
        (c"getsignal(signalnum)", get_handler),
        (c"raise_signal(signalnum)", raise_signal),
        (c"default_int_handler(signalnum, frame)", interrupt),
        (c"alarm(seconds)", alarm),
        (c"setitimer(which, seconds, interval=0.0)", set_timer),
        (c"getitimer(which)", get_timer),
        (c"pause()", pause),
        (c"strsignal(signalnum)", describe),
    ];
    for (signature, function) in functions {
        bind(core, signature, *function);
    }
    if disposition(libc::SIGINT) == Some(libc::SIG_DFL)
        && let Some(handler) = core.dict_attribute(c"default_int_handler")
    {
        store_handler(libc::SIGINT, &handler);
        let _ = install(libc::SIGINT, record_address());
    }
}

/// Record a signal. Only async-signal-safe operations are allowed here.
extern "C" fn record(signal: c_int) {
    if let Some(flag) = usize::try_from(signal)
        .ok()
        .and_then(|index| PENDING.get(index))
    {
        flag.store(true, Ordering::Release);
        ANY_PENDING.store(true, Ordering::Release);
        // This stores one pointer in the interpreter's state.
        set_trace(Some(trace), false);
    }
}

#[expect(
    clippy::as_conversions,
    reason = "Only a cast turns a function pointer into the integer that sigaction stores."
)]
fn record_address() -> libc::sighandler_t {
    let handler: extern "C" fn(c_int) = record;
    // A function item has an address by definition; libc wants it as integer.
    (handler as *const c_void).expose_provenance()
}

unsafe extern "C" fn trace(_frame: *mut c_void, event: c_int) {
    // 0 is the event for a new line, the only place where a handler may raise.
    if event != 0 {
        return;
    }
    set_trace(None, true);
    // The interpreter may still need its return register after the handler.
    // SAFETY: the VM is active; the register always holds a valid value.
    let result = Kept::new(unsafe { Obj::read(ffi::py_retval()) });
    if run_pending().is_ok() {
        // SAFETY: the register is writable storage for one value.
        unsafe { result.get().write(ffi::py_retval()) };
    }
}

/// Run the Python handlers of all recorded signals.
pub fn run_pending() -> PyResult<()> {
    while ANY_PENDING.swap(false, Ordering::AcqRel) {
        for (signal, flag) in PENDING.iter().enumerate() {
            if !flag.swap(false, Ordering::AcqRel) {
                continue;
            }
            let Ok(number) = c_int::try_from(signal) else {
                continue;
            };
            if let Some(handler) = stored_handler(number).filter(|handler| !handler.is_none()) {
                handler.call(&[Py::Int(i64::from(number)), Py::None])?;
            }
        }
    }
    Ok(())
}

fn handlers() -> Option<Obj> {
    module(c"_signal")?.dict_attribute(c"handlers")
}

fn stored_handler(signal: c_int) -> Option<Obj> {
    let index = usize::try_from(signal).ok()?;
    handlers()?.sequence()?.get(index).copied()
}

fn store_handler(signal: c_int, handler: &Obj) {
    if let (Some(handlers), Ok(index)) = (handlers(), usize::try_from(signal)) {
        handlers.value().list_set(index, handler.value());
    }
}

fn disposition(signal: c_int) -> Option<libc::sighandler_t> {
    let mut action = std::mem::MaybeUninit::<libc::sigaction>::uninit();
    // SAFETY: a null new action only queries; success initializes `action`.
    unsafe {
        (libc::sigaction(signal, std::ptr::null(), action.as_mut_ptr()) == 0)
            .then(|| action.assume_init().sa_sigaction)
    }
}

/// Install a disposition without `SA_RESTART`, so that blocking calls return
/// and Python handlers run at once.
fn install(signal: c_int, handler: libc::sighandler_t) -> bool {
    // SAFETY: an all-zero `sigaction` is valid, the mask is initialized by
    // `sigemptyset`, and `handler` is a disposition or an `extern "C"` handler.
    unsafe {
        let mut action = std::mem::zeroed::<libc::sigaction>();
        action.sa_sigaction = handler;
        libc::sigemptyset(&raw mut action.sa_mask);
        libc::sigaction(signal, &raw const action, std::ptr::null_mut()) == 0
    }
}

fn signal_number(arguments: &Args) -> PyResult<c_int> {
    let number = c_integer(arguments.get(0)?)?;
    if usize::try_from(number).is_ok_and(|number| (1..COUNT).contains(&number)) {
        Ok(number)
    } else {
        Err(value_error("signal number out of range"))
    }
}

/// The handler as Python sees it: a callable, `SIG_DFL`, `SIG_IGN` or `None`.
fn current_handler(signal: c_int) -> Py {
    match disposition(signal) {
        Some(libc::SIG_DFL) => Py::Int(0),
        Some(libc::SIG_IGN) => Py::Int(1),
        _ => stored_handler(signal).map_or(Py::None, Obj::to_py),
    }
}

callback!(get_handler, |arguments| {
    Ok(current_handler(signal_number(arguments)?))
});

callback!(set_handler, |arguments| {
    let signal = signal_number(arguments)?;
    let handler = arguments.get(1)?;
    let previous = Kept::build(&current_handler(signal))?;
    let action = match handler.value().integer() {
        Some(0) => libc::SIG_DFL,
        Some(1) => libc::SIG_IGN,
        None if handler.lookup(c"__call__")?.is_some() || is_function(handler) => record_address(),
        _ => {
            return Err(type_error(
                "signal handler must be signal.SIG_IGN, signal.SIG_DFL, or a callable object",
            ));
        }
    };
    run_pending()?;
    if !install(signal, action) {
        return Err(raise_errno(last_error(), None, None));
    }
    store_handler(signal, &handler);
    Ok(previous.get().to_py())
});

fn is_function(value: Obj) -> bool {
    value.is(ffi::py_PredefinedType_tp_function)
        || value.is(ffi::py_PredefinedType_tp_nativefunc)
        || value.is(ffi::py_PredefinedType_tp_boundmethod)
        || value.is(ffi::py_PredefinedType_tp_type)
}

callback!(raise_signal, |arguments| {
    let signal = c_integer(arguments.get(0)?)?;
    // SAFETY: `raise` validates the number itself.
    if unsafe { libc::raise(signal) } != 0 {
        return Err(raise_errno(last_error(), None, None));
    }
    run_pending()?;
    Ok(Py::None)
});

callback!(interrupt, |_| Err(raise_named(c"KeyboardInterrupt", &[])));

callback!(alarm, |arguments| {
    let seconds = c_integer(arguments.get(0)?)?;
    // SAFETY: `alarm` only takes an integer.
    let left = unsafe { libc::alarm(seconds.unsigned_abs()) };
    Ok(Py::Int(i64::from(left)))
});

callback!(pause, |_| {
    if !ANY_PENDING.load(Ordering::Acquire) {
        // SAFETY: `pause` takes no arguments and returns after a handler ran.
        unsafe { libc::pause() };
    }
    run_pending()?;
    Ok(Py::None)
});

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "The caller bounds the value to one year, so both parts fit every platform's integer types."
)]
fn time_value(seconds: f64) -> libc::timeval {
    let whole = seconds.trunc();
    let mut micros = ((seconds - whole) * 1e6).ceil() as i64;
    let mut whole = whole as i64;
    if micros >= 1_000_000 {
        whole = whole.saturating_add(1);
        micros = 0;
    }
    libc::timeval {
        tv_sec: whole,
        // 32 bits on macOS, 64 on Linux. The `libc` name for it is deprecated
        // on musl.
        tv_usec: micros as _,
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "Timer values stay far below 2^53."
)]
#[cfg_attr(
    target_os = "macos",
    expect(clippy::cast_lossless, reason = "The field is 64 bits wide on Linux.")
)]
fn timer_result(timer: &libc::itimerval) -> Py {
    let seconds = |value: libc::timeval| (value.tv_usec as f64).mul_add(1e-6, value.tv_sec as f64);
    Py::Tuple(vec![
        Py::Float(seconds(timer.it_value)),
        Py::Float(seconds(timer.it_interval)),
    ])
}

/// Raise `signal.ItimerError`.
fn timer_error(errno: c_int) -> Raised {
    let class = module(c"signal").and_then(|signal| signal.dict_attribute(c"ItimerError"));
    let fields = [Py::Int(i64::from(errno)), Py::from(strerror(errno))];
    match class.map(|class| class.call(&fields)) {
        Some(Ok(exception)) => raise_object(exception),
        Some(Err(raised)) => raised,
        None => raise_errno(errno, None, None),
    }
}

callback!(set_timer, |arguments| {
    let which = c_integer(arguments.get(0)?)?;
    let bounded = |index| -> PyResult<f64> {
        let value = arguments.get(index)?.float()?;
        if (0.0..31_536_000.0).contains(&value) {
            Ok(value)
        } else {
            Err(timer_error(libc::EINVAL))
        }
    };
    let timer = libc::itimerval {
        it_value: time_value(bounded(1)?),
        it_interval: time_value(bounded(2)?),
    };
    let mut previous = timer;
    // SAFETY: both pointers refer to valid timers.
    if unsafe { libc::setitimer(which, &raw const timer, &raw mut previous) } != 0 {
        return Err(timer_error(last_error()));
    }
    Ok(timer_result(&previous))
});

callback!(get_timer, |arguments| {
    let which = c_integer(arguments.get(0)?)?;
    let mut timer = libc::itimerval {
        it_value: time_value(0.0),
        it_interval: time_value(0.0),
    };
    // SAFETY: the pointer refers to a valid timer.
    if unsafe { libc::getitimer(which, &raw mut timer) } != 0 {
        return Err(timer_error(last_error()));
    }
    Ok(timer_result(&timer))
});

/// The text of glibc for each signal of Linux, which `CPython` shows. Release
/// builds link musl, whose texts differ. The numbers are those of
/// `asm-generic/signal.h`, which x86-64 and ARM64 use.
#[cfg(target_os = "linux")]
const LINUX_SIGNALS: [&str; 31] = [
    "Hangup",
    "Interrupt",
    "Quit",
    "Illegal instruction",
    "Trace/breakpoint trap",
    "Aborted",
    "Bus error",
    "Floating point exception",
    "Killed",
    "User defined signal 1",
    "Segmentation fault",
    "User defined signal 2",
    "Broken pipe",
    "Alarm clock",
    "Terminated",
    "Stack fault",
    "Child exited",
    "Continued",
    "Stopped (signal)",
    "Stopped",
    "Stopped (tty input)",
    "Stopped (tty output)",
    "Urgent I/O condition",
    "CPU time limit exceeded",
    "File size limit exceeded",
    "Virtual timer expired",
    "Profiling timer expired",
    "Window changed",
    "I/O possible",
    "Power failure",
    "Bad system call",
];

/// The system's description of a signal. The C library keeps 32 and 33 for
/// itself, so they have none.
#[cfg(target_os = "linux")]
fn signal_text(signal: c_int) -> Option<String> {
    /// The first real-time signal of glibc. musl keeps this one for itself too.
    const FIRST_REAL_TIME: c_int = 34;
    if let Some(number) = signal.checked_sub(FIRST_REAL_TIME)
        && (0..=30).contains(&number)
    {
        return Some(format!("Real-time signal {number}"));
    }
    let index = usize::try_from(signal).ok()?.checked_sub(1)?;
    LINUX_SIGNALS.get(index).map(|text| (*text).to_owned())
}

/// The system's description of a signal.
#[cfg(any(
    not(target_os = "linux"),
    all(test, target_os = "linux", target_env = "gnu")
))]
fn system_signal_text(signal: c_int) -> Option<String> {
    // SAFETY: the C library returns a NUL-terminated string or null for any
    // number, and the text is copied before the next call.
    let text = unsafe {
        let text = libc::strsignal(signal);
        if text.is_null() {
            return None;
        }
        CStr::from_ptr(text).to_string_lossy().into_owned()
    };
    (!text.contains("Unknown signal")).then_some(text)
}

#[cfg(not(target_os = "linux"))]
use system_signal_text as signal_text;

callback!(describe, |arguments| {
    let signal = signal_number(arguments)?;
    Ok(signal_text(signal).map_or(Py::None, Py::from))
});

#[cfg(all(test, target_os = "linux", target_env = "gnu"))]
mod tests {
    use super::{COUNT, signal_text, system_signal_text};

    #[test]
    fn texts_are_those_of_glibc() {
        for signal in (0..=COUNT).filter_map(|signal| i32::try_from(signal).ok()) {
            assert_eq!(
                signal_text(signal),
                system_signal_text(signal),
                "signal {signal}"
            );
        }
    }
}
