// Native callbacks must report failures through Python or structured Rust
// errors; implicit unwraps and process exits bypass that boundary.
#![deny(clippy::unwrap_used, clippy::exit, clippy::panic_in_result_fn)]

pub mod args_core;
pub mod input_core;
mod modules;
mod native;
pub mod precompiled;
mod traceback;

use std::collections::BTreeMap;
use std::error::Error;
use std::ffi::{CStr, CString, NulError, c_char, c_int, c_void};
use std::fmt;
use std::io::{self, Write};
use std::marker::PhantomData;
use std::ptr;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

use kipferl_format::V2Module;
use kipferl_pocketpy_sys as ffi;

#[repr(C)]
struct PyCallbacks {
    importfile: Option<unsafe extern "C" fn(*const c_char, *mut c_int) -> *mut c_char>,
    lazyimport: Option<unsafe extern "C" fn(*const c_char) -> ffi::py_GlobalRef>,
    print: Option<unsafe extern "C" fn(*const c_char)>,
    flush: Option<unsafe extern "C" fn()>,
    getchr: Option<unsafe extern "C" fn() -> c_int>,
    gc_mark: Option<
        unsafe extern "C" fn(Option<unsafe extern "C" fn(ffi::py_Ref, *mut c_void)>, *mut c_void),
    >,
    displayhook: Option<unsafe extern "C" fn(ffi::py_Ref) -> bool>,
}

unsafe extern "C" {
    #[allow(
        clashing_extern_declarations,
        reason = "Matches PocketPy's full py_Callbacks C struct while modules::py_api declares only the prefix fields it writes"
    )]
    fn py_callbacks() -> *mut PyCallbacks;
    fn py_malloc(size: usize) -> *mut c_void;
}

#[cfg(all(target_env = "musl", not(kipferl_sanitizer)))]
unsafe extern "C" {
    fn py_set_allocator(
        malloc_fn: unsafe extern "C" fn(usize) -> *mut c_void,
        realloc_fn: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
        free_fn: unsafe extern "C" fn(*mut c_void),
    );
}

/// Whether this runtime build uses `mimalloc` instead of the system allocator.
///
/// Always `false` on non-musl targets and whenever sanitizers are enabled.
#[doc(hidden)]
pub const USING_CUSTOM_ALLOCATOR: bool = cfg!(all(target_env = "musl", not(kipferl_sanitizer)));

#[cfg(all(target_env = "musl", not(kipferl_sanitizer)))]
fn install_musl_allocator() {
    // SAFETY: Called once before `py_initialize()` so every PocketPy allocation
    // uses Microsoft mimalloc (`libmimalloc-sys`) on non-sanitizer static musl
    // builds. Sanitizer builds disable this hook in both Rust and C.
    unsafe {
        py_set_allocator(
            libmimalloc_sys::mi_malloc,
            libmimalloc_sys::mi_realloc,
            libmimalloc_sys::mi_free,
        );
    }
}

#[cfg(not(all(target_env = "musl", not(kipferl_sanitizer))))]
const fn install_musl_allocator() {}

struct BundledModulesState {
    files: BTreeMap<String, String>,
    previous_importfile: Option<unsafe extern "C" fn(*const c_char, *mut c_int) -> *mut c_char>,
}

static BUNDLED_MODULES: Mutex<Option<BundledModulesState>> = Mutex::new(None);

const VM_NEVER_INITIALIZED: u8 = 0;
const VM_ACTIVE: u8 = 1;
const VM_FINALIZED: u8 = 2;

static VM_STATE: AtomicU8 = AtomicU8::new(VM_NEVER_INITIALIZED);

/// The process-wide `PocketPy` virtual machine.
///
/// `PocketPy` exposes global VM state and cannot be initialized again after
/// finalization. This owner is therefore deliberately neither `Send` nor
/// `Sync`, and only one instance can exist during the process lifetime.
pub struct Vm {
    _not_send_or_sync: PhantomData<Rc<()>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitializeError {
    AlreadyActive,
    AlreadyFinalized,
}

impl fmt::Display for InitializeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyActive => formatter.write_str("PocketPy is already initialized"),
            Self::AlreadyFinalized => {
                formatter.write_str("PocketPy cannot be initialized after finalization")
            }
        }
    }
}

impl Error for InitializeError {}

#[derive(Debug)]
pub enum ExecuteError {
    InteriorNul(NulError),
    PythonException,
}

impl fmt::Display for ExecuteError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InteriorNul(_) => formatter.write_str("Python source contains a NUL byte"),
            Self::PythonException => formatter.write_str("PocketPy execution failed"),
        }
    }
}

impl Error for ExecuteError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InteriorNul(error) => Some(error),
            Self::PythonException => None,
        }
    }
}

impl From<NulError> for ExecuteError {
    fn from(error: NulError) -> Self {
        Self::InteriorNul(error)
    }
}

/// Failure to compile module source without executing it.
#[derive(Debug)]
pub enum CompileError {
    InteriorNul(NulError),
    PythonException,
}

impl fmt::Display for CompileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InteriorNul(_) => {
                formatter.write_str("Python source or filename contains a NUL byte")
            }
            Self::PythonException => formatter.write_str("PocketPy module compilation failed"),
        }
    }
}

impl Error for CompileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InteriorNul(error) => Some(error),
            Self::PythonException => None,
        }
    }
}

impl From<NulError> for CompileError {
    fn from(error: NulError) -> Self {
        Self::InteriorNul(error)
    }
}

/// Failure to install script metadata into the VM.
#[derive(Debug)]
pub enum ContextError {
    InteriorNul(NulError),
    TooLarge,
    MissingMainModule,
}

impl fmt::Display for ContextError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InteriorNul(_) => formatter.write_str("script path contains a NUL byte"),
            Self::TooLarge => formatter.write_str("script metadata exceeds PocketPy's C ABI limit"),
            Self::MissingMainModule => formatter.write_str("PocketPy main module is unavailable"),
        }
    }
}

impl Error for ContextError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InteriorNul(error) => Some(error),
            Self::TooLarge | Self::MissingMainModule => None,
        }
    }
}

/// Classification of an uncaught Python exception at program exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExceptionOutcome {
    /// Python raised `SystemExit` with the resolved POSIX exit status.
    SystemExit(u8),
    /// Python ended with an uncaught `KeyboardInterrupt` (terminate via `SIGINT`).
    KeyboardInterrupt,
    /// Any other uncaught Python exception (already printed to stderr).
    Unhandled,
}

fn context_length(length: usize) -> Result<i32, ContextError> {
    i32::try_from(length).map_err(|_| ContextError::TooLarge)
}

impl Vm {
    /// Create the process-wide VM.
    ///
    /// # Errors
    /// Returns an error if a VM is already active or was previously finalized.
    pub fn initialize() -> Result<Self, InitializeError> {
        match VM_STATE.compare_exchange(
            VM_NEVER_INITIALIZED,
            VM_ACTIVE,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => {
                install_musl_allocator();
                precompiled::install_hook();
                // SAFETY: the state transition above grants this value unique,
                // process-wide ownership of PocketPy initialization.
                unsafe { ffi::py_initialize() };
                let vm = Self {
                    _not_send_or_sync: PhantomData,
                };
                modules::register_all();
                Ok(vm)
            }
            Err(VM_ACTIVE) => Err(InitializeError::AlreadyActive),
            Err(_) => Err(InitializeError::AlreadyFinalized),
        }
    }

    /// Check module syntax without executing source or importing its dependencies.
    ///
    /// Uses the same non-dynamic statement compilation mode as module imports
    /// and [`Self::execute`], including module-level `global` declarations.
    /// The temporary code object is discarded; successful compilation does not
    /// establish that imports, runtime APIs, or application behavior work.
    ///
    /// # Errors
    /// Returns an error for invalid syntax; the VM retains the Python exception
    /// for [`Self::print_exception`].
    pub fn compile(&self, source: &CStr, filename: &CStr) -> Result<(), CompileError> {
        // SAFETY: `self` owns the active process-wide VM; both C strings remain
        // alive for this call. EXEC_MODE with is_dynamic=false matches py_exec
        // and module imports. py_compile constructs code but never executes it.
        let succeeded = unsafe {
            ffi::py_compile(
                source.as_ptr(),
                filename.as_ptr(),
                ffi::py_CompileMode_EXEC_MODE,
                false,
            )
        };
        if succeeded {
            // SAFETY: successful py_compile stores its temporary code object in
            // the active VM's return root. Replacing that root with None releases
            // it for collection without invoking or importing compiled code.
            unsafe { ffi::py_newnone(ffi::py_retval()) };
            Ok(())
        } else {
            Err(CompileError::PythonException)
        }
    }

    /// Check UTF-8 module source with its diagnostic filename, without execution.
    ///
    /// # Errors
    /// Returns an error for embedded NUL bytes or invalid Python syntax.
    pub fn compile_str(&self, source: &str, filename: &str) -> Result<(), CompileError> {
        let source = CString::new(source)?;
        let filename = CString::new(filename)?;
        self.compile(&source, &filename)
    }

    /// Execute source in the main module.
    ///
    /// # Errors
    /// Returns an error when Python raises an exception; the VM retains it for reporting.
    pub fn execute(&self, source: &CStr, filename: &CStr) -> Result<(), ExecuteError> {
        // SAFETY: `self` proves the process-wide VM is active. Both C strings
        // remain alive for the duration of the call, and a null module selects
        // PocketPy's main module as required by the C API.
        let succeeded = unsafe {
            ffi::py_exec(
                source.as_ptr(),
                filename.as_ptr(),
                ffi::py_CompileMode_EXEC_MODE,
                ptr::null_mut(),
            )
        };

        if succeeded {
            Ok(())
        } else {
            Err(ExecuteError::PythonException)
        }
    }

    /// Execute UTF-8 source with its diagnostic filename.
    ///
    /// # Errors
    /// Returns an error for embedded NUL bytes or a Python exception.
    pub fn execute_str(&self, source: &str, filename: &str) -> Result<(), ExecuteError> {
        let source = CString::new(source)?;
        let filename = CString::new(filename)?;
        self.execute(&source, &filename)
    }

    /// Compile UTF-8 source into serialized `PocketPy` bytecode tied to this
    /// exact runtime build.
    ///
    /// # Errors
    /// Returns [`CompileError`] for NUL bytes or Python syntax/compile errors.
    pub fn compile_to_bytecode(
        &self,
        source: &str,
        filename: &str,
    ) -> Result<Vec<u8>, CompileError> {
        let source = CString::new(source)?;
        let filename = CString::new(filename)?;
        precompiled::compile_to_bytecode(&source, &filename).ok_or(CompileError::PythonException)
    }

    /// Execute precompiled `PocketPy` bytecode in `__main__` after verifying
    /// that `fingerprint` matches this exact runtime build.
    ///
    /// Passing `Some(source)` attaches the source text so uncaught tracebacks
    /// preserve exact source lines alongside filenames and line numbers.
    ///
    /// # Errors
    /// Returns an error if `fingerprint` does not match this runtime build,
    /// inputs contain NUL bytes, or Python raises an exception.
    pub fn execute_bytecode(
        &self,
        fingerprint: &[u8; 32],
        bytecode: &[u8],
        filename: &str,
        source: Option<&str>,
    ) -> Result<(), String> {
        let filename =
            CString::new(filename).map_err(|_| "script filename contains a NUL byte".to_owned())?;
        let source = match source {
            Some(text) => Some(
                CString::new(text).map_err(|_| "script source contains a NUL byte".to_owned())?,
            ),
            None => None,
        };
        // SAFETY: `self` owns the active VM and a null module selects `__main__`.
        let succeeded = unsafe {
            precompiled::execute_verified_bytecode(
                fingerprint,
                bytecode,
                &filename,
                source.as_deref(),
                ptr::null_mut(),
            )
        }
        .map_err(|error| error.to_string())?;
        if succeeded {
            Ok(())
        } else {
            Err("PocketPy execution failed".to_owned())
        }
    }

    /// Register precompiled bytecode for bundled v2 modules after verifying
    /// `fingerprint` matches this exact runtime build.
    ///
    /// # Errors
    /// Returns [`precompiled::BytecodeError`] if `fingerprint` does not match.
    pub fn set_bundled_bytecode(
        &self,
        fingerprint: &[u8; 32],
        modules: &[V2Module],
        module_bytecodes: &[Vec<u8>],
    ) -> Result<(), precompiled::BytecodeError> {
        let pairs: Vec<(String, Vec<u8>)> = modules
            .iter()
            .zip(module_bytecodes.iter())
            .filter(|(_, bc)| !bc.is_empty())
            .map(|(module, bc)| (module.source.clone(), bc.clone()))
            .collect();
        precompiled::set_bundled_module_bytecode(fingerprint, &pairs)
    }

    /// Set Python's argument vector, copying every argument into the VM.
    ///
    /// # Errors
    ///
    /// Returns an error if the argument count exceeds `PocketPy`'s C ABI limit.
    #[deny(
        clippy::as_conversions,
        clippy::expect_used,
        clippy::panic_in_result_fn
    )]
    pub fn set_argv(&self, arguments: &[CString]) -> Result<(), ContextError> {
        // PocketPy 2.2 treats argv[0] as the host program and leaves it out of
        // `sys.argv`, so pass a placeholder before the Python arguments.
        let mut pointers: Vec<*mut c_char> = std::iter::once(c"".as_ptr().cast_mut())
            .chain(
                arguments
                    .iter()
                    .map(|argument| argument.as_ptr().cast_mut()),
            )
            .collect();
        let count = context_length(pointers.len())?;

        // SAFETY: every pointer is NUL-terminated and remains valid throughout
        // the call; `count` was checked against the C ABI's signed length.
        // PocketPy converts the arguments into VM-owned strings.
        unsafe { ffi::py_sys_setargv(count, pointers.as_mut_ptr()) };
        Ok(())
    }

    /// Set `__main__.__file__` to the script's original filename.
    ///
    /// # Errors
    ///
    /// Returns an error for embedded NUL bytes, filenames exceeding `PocketPy`'s
    /// C ABI string limit, or an unavailable main module.
    #[deny(clippy::expect_used, clippy::panic_in_result_fn)]
    pub fn set_file(&self, filename: &str) -> Result<(), ContextError> {
        let length = context_length(filename.len())?;
        let filename = CString::new(filename).map_err(ContextError::InteriorNul)?;
        let bytes = filename.as_bytes();
        // SAFETY: the VM is active, `__main__` is a process-global module, and
        // register zero is a stable VM root used synchronously for assignment.
        unsafe {
            let main = ffi::py_getmodule(c"__main__".as_ptr());
            if main.is_null() {
                return Err(ContextError::MissingMainModule);
            }
            let value = ffi::py_getreg(0);
            let destination = ffi::py_newstrn(value, length);
            ptr::copy_nonoverlapping(bytes.as_ptr(), destination.cast::<u8>(), bytes.len());
            ffi::py_setdict(main, ffi::py_name(c"__file__".as_ptr()), value);
        }
        Ok(())
    }

    /// Register bundled Python modules to be served directly from memory on
    /// import, without extracting Python source files to disk.
    ///
    /// When `asset_root` is provided (for apps carrying non-Python assets),
    /// each module's `__file__` points inside `asset_root` while tracebacks
    /// keep its original relative filename.
    pub fn set_bundled_modules(&self, modules: &[V2Module], asset_root: Option<&str>) {
        if modules.is_empty() {
            return;
        }
        let mut files = BTreeMap::new();
        for module in modules {
            let slashed = module.name.replace('.', "/");
            let key = if module.is_package {
                format!("{slashed}/__init__.py")
            } else {
                format!("{slashed}.py")
            };
            let source = asset_root.map_or_else(
                || module.source.clone(),
                |root| {
                    format!(
                        "__file__ = {}\n__kipferl_source = {}\n__kipferl_code = __import__('sys')._kipferl_compile_module(__kipferl_source, {})\ndel __kipferl_source\nexec(__kipferl_code)\n",
                        python_string_literal(&format!("{root}/{}", module.filename)),
                        python_string_literal(&module.source),
                        python_string_literal(&module.filename),
                    )
                },
            );
            files.insert(key, source);
        }
        // SAFETY: `self` proves the uniquely owned VM is active and `py_callbacks`
        // returns a valid pointer to the VM's `py_Callbacks` struct whose prefix
        // layout matches `PyCallbacks`.
        unsafe {
            let callbacks = py_callbacks();
            let previous = (*callbacks).importfile;
            if let Ok(mut guard) = BUNDLED_MODULES.lock() {
                *guard = Some(BundledModulesState {
                    files,
                    previous_importfile: previous,
                });
            }
            (*callbacks).importfile = Some(bundled_importfile);
        }
    }

    /// Inspect a pending uncaught Python exception.
    ///
    /// `SystemExit` is converted into its POSIX exit status (printing non-int
    /// messages to stderr, matching `CPython`). `KeyboardInterrupt` is printed
    /// to stderr and classified as [`ExceptionOutcome::KeyboardInterrupt`] so
    /// the standalone binary can terminate itself with `SIGINT`, matching
    /// `CPython`. Every other exception is printed to stderr through
    /// [`Self::print_exception`]. In all cases the pending exception is cleared
    /// so exit callbacks (such as `atexit` handlers) run in a clean VM state.
    #[must_use]
    pub fn handle_exception(&self) -> ExceptionOutcome {
        let system_exit_type = native::predefined_type(ffi::py_PredefinedType_tp_SystemExit);
        // SAFETY: `self` proves the VM is active and an exception is pending.
        let is_system_exit = unsafe { ffi::py_matchexc(system_exit_type) };
        if is_system_exit {
            let code = Self::extract_system_exit_code();
            // SAFETY: the matched `SystemExit` is now fully handled.
            unsafe { ffi::py_clearexc(ptr::null_mut()) };
            return ExceptionOutcome::SystemExit(code);
        }

        let keyboard_interrupt_type =
            native::predefined_type(ffi::py_PredefinedType_tp_KeyboardInterrupt);
        // SAFETY: `self` proves the VM is active and an exception is pending.
        let is_keyboard_interrupt = unsafe { ffi::py_matchexc(keyboard_interrupt_type) };
        self.print_exception();
        // SAFETY: clear the handled exception so `atexit` callbacks execute in
        // a clean VM state.
        unsafe { ffi::py_clearexc(ptr::null_mut()) };
        if is_keyboard_interrupt {
            ExceptionOutcome::KeyboardInterrupt
        } else {
            ExceptionOutcome::Unhandled
        }
    }

    fn extract_system_exit_code() -> u8 {
        let mut roots = native::RootFrame::new();
        let exception = roots.copy_returned();
        let Ok(Some(args)) = native::optional_attribute(&mut roots, exception, c"args") else {
            return 0;
        };
        let Some(first) = args.tuple_item(0) else {
            return 0;
        };
        if first.is_none() {
            return 0;
        }
        if let Some(flag) = first.boolean() {
            return u8::from(flag);
        }
        if let Some(number) = first.integer() {
            return u8::try_from(number.rem_euclid(256)).unwrap_or(1);
        }
        let message = first.string().unwrap_or_else(|| {
            if native::call_type(
                native::predefined_type(ffi::py_PredefinedType_tp_str),
                &[first],
            ) {
                roots.copy_returned().string().unwrap_or_default()
            } else {
                native::clear_exception();
                String::new()
            }
        });
        flush_output_streams();
        let mut stderr = io::stderr().lock();
        let _ = writeln!(stderr, "{message}");
        let _ = stderr.flush();
        1
    }

    /// Report the pending Python exception on stderr, as `CPython` reports an
    /// uncaught exception, so stdout keeps only what the program printed.
    ///
    /// Frames of Kipferl's generated bootstraps are omitted; the user's own
    /// frames keep their original file names and line numbers. Program output
    /// already written is flushed first, keeping the order intact when both
    /// streams reach the same terminal.
    pub fn print_exception(&self) {
        // SAFETY: `self` proves the VM is active. py_formatexc returns null
        // when no exception is pending, or a NUL-terminated string allocated
        // with PocketPy's allocator that the caller owns.
        let message = unsafe { ffi::py_formatexc() };
        if message.is_null() {
            return;
        }
        // SAFETY: `message` is non-null and NUL-terminated (see above); the
        // bytes are copied before the allocation is released.
        let traceback = unsafe { CStr::from_ptr(message) }.to_bytes();
        let traceback = std::str::from_utf8(traceback).map_or_else(
            |_| traceback.to_vec(),
            |text| traceback::hide_bootstrap_frames(text).into_bytes(),
        );
        // SAFETY: `message` came from PocketPy's allocator and is freed once.
        unsafe { ffi::py_free(message.cast()) };

        flush_output_streams();
        let mut stderr = io::stderr().lock();
        let _ = stderr.write_all(&traceback);
        let _ = stderr.write_all(b"\n");
        let _ = stderr.flush();
    }

    /// Prepare a standalone process for exit without running `PocketPy`'s full
    /// garbage-collected heap teardown (`py_finalize`).
    ///
    /// Restores terminal state, clears bundled module callbacks, flushes Rust
    /// and C stdio streams, and marks the VM finalized. Returning normally
    /// from `main` afterwards still executes registered `atexit` handlers and
    /// caller-owned destructors (such as temporary asset cleanup).
    pub fn shutdown_for_exit(self) {
        if let Ok(mut guard) = BUNDLED_MODULES.lock() {
            *guard = None;
        }
        modules::shutdown_all();
        flush_output_streams();
        VM_STATE.store(VM_FINALIZED, Ordering::Release);
        std::mem::forget(self);
    }
}

/// The names in the module registry, in its order.
///
/// `tests/builtin_modules.rs` compares them with the list that `kipferl build`
/// and `kipferl check` use. Programs have no need for this.
#[doc(hidden)]
#[must_use]
pub fn registered_modules() -> Vec<&'static CStr> {
    modules::names().collect()
}

/// The text of an operating system error, for messages outside Python.
///
/// Rust asks the C library, and musl describes most errors differently from
/// glibc. This uses the texts that Python programs see.
#[must_use]
pub fn error_text(error: &io::Error) -> String {
    error.raw_os_error().map_or_else(
        || error.to_string(),
        |code| format!("{} (os error {code})", modules::strerror(code)),
    )
}

/// Flush Rust stdout/stderr and C stdio streams so buffered output is never
/// lost before exiting or writing diagnostics.
pub fn flush_output_streams() {
    let _ = io::stdout().flush();
    let _ = io::stderr().flush();
    modules::flush_console();
    // SAFETY: fflush(NULL) flushes every remaining open C output stream;
    // PocketPy writes program output through C stdio.
    unsafe { libc::fflush(ptr::null_mut()) };
}

fn python_string_literal(value: &str) -> String {
    let mut output = String::from("\"");
    for character in value.chars() {
        match character {
            '\\' => output.push_str("\\\\"),
            '\"' => output.push_str("\\\""),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            character if character.is_control() => {
                output.push_str("\\x");
                output.push(char::from_digit(u32::from(character) >> 4, 16).unwrap_or('0'));
                output.push(char::from_digit(u32::from(character) & 15, 16).unwrap_or('0'));
            }
            character => output.push(character),
        }
    }
    output.push('\"');
    output
}

unsafe extern "C" fn bundled_importfile(path: *const c_char, data_size: *mut c_int) -> *mut c_char {
    if path.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: PocketPy passes a NUL-terminated path string to `importfile`.
    let Ok(requested) = unsafe { CStr::from_ptr(path) }.to_str() else {
        return ptr::null_mut();
    };
    let (found, fallback) = BUNDLED_MODULES.lock().map_or((None, None), |guard| {
        guard.as_ref().map_or((None, None), |state| {
            (
                state.files.get(requested).cloned(),
                state.previous_importfile,
            )
        })
    });
    if let Some(source) = found {
        let bytes = source.as_bytes();
        let Some(alloc_len) = bytes.len().checked_add(1) else {
            return ptr::null_mut();
        };
        // SAFETY: `py_malloc` allocates using PocketPy's allocator, which
        // PocketPy frees with `PK_FREE` after compiling the imported module.
        let buffer = unsafe { py_malloc(alloc_len) }.cast::<u8>();
        if buffer.is_null() {
            return ptr::null_mut();
        }
        // SAFETY: `buffer` has `bytes.len() + 1` writable bytes and does not
        // overlap `bytes`.
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, bytes.len());
            ptr::write(buffer.add(bytes.len()), 0);
            if !data_size.is_null()
                && let Ok(length) = c_int::try_from(bytes.len())
            {
                ptr::write(data_size, length);
            }
        }
        return buffer.cast::<c_char>();
    }
    if let Some(previous) = fallback {
        // SAFETY: `previous` is PocketPy's default importfile callback.
        return unsafe { previous(path, data_size) };
    }
    ptr::null_mut()
}

impl Drop for Vm {
    fn drop(&mut self) {
        if let Ok(mut guard) = BUNDLED_MODULES.lock() {
            *guard = None;
        }
        modules::shutdown_all();
        // SAFETY: `Vm` is the unique process-wide owner and finalization occurs
        // exactly once. PocketPy documents finalization as irreversible.
        unsafe { ffi::py_finalize() };
        VM_STATE.store(VM_FINALIZED, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::CString;
    use std::io;

    use super::{ContextError, InitializeError, Vm, context_length, precompiled};

    #[test]
    fn error_texts_do_not_depend_on_the_c_library() {
        let system = io::Error::from_raw_os_error(libc::EIO);
        assert_eq!(
            super::error_text(&system),
            "Input/output error (os error 5)"
        );
        assert_eq!(super::error_text(&io::Error::other("own text")), "own text");
    }

    #[test]
    fn rejects_metadata_lengths_outside_the_c_abi_without_allocating() {
        assert_eq!(context_length(0).expect("zero fits"), 0);
        assert_eq!(
            context_length(2_147_483_647).expect("maximum fits"),
            i32::MAX
        );
        assert!(matches!(
            context_length(2_147_483_648),
            Err(ContextError::TooLarge)
        ));
        assert!(matches!(
            context_length(usize::MAX),
            Err(ContextError::TooLarge)
        ));
    }

    const LAZY_IMPORT_SEMANTICS_TEST: &str = r"
import sys

# Unimported modules must not be present in sys.modules at startup.
for name in ('argparse', 'json', 'os', 'os.path', 'xml', 'xml.etree', 'xml.etree.ElementTree',
             'urllib', 'urllib.parse', 'collections', 'dataclasses', 'datetime', 'functools',
             'operator', 'typing', 'math', 'random', 'base64', 'inspect', 'array2d', 'vmath', 'gc'):
    assert name not in sys.modules, f'expected {name} to stay lazy'

# import os must immediately expose os.path and populate sys.modules['os.path'].
import os
assert 'os' in sys.modules
assert 'os.path' in sys.modules
assert hasattr(os, 'path')
assert os.path.join('a', 'b') == 'a/b'
import os.path
assert os.path is sys.modules['os.path']
from os.path import basename
assert basename('/tmp/demo.py') == 'demo.py'

# Dotted stdlib packages need real package parents (is_package=True).
import xml.etree.ElementTree as ET
assert 'xml' in sys.modules and 'xml.etree' in sys.modules and 'xml.etree.ElementTree' in sys.modules
assert hasattr(sys.modules['xml'], '__path__')
assert hasattr(sys.modules['xml.etree'], '__path__')
assert ET.Element('root').tag == 'root'
from urllib import parse as url_parse
assert 'urllib' in sys.modules and 'urllib.parse' in sys.modules
assert url_parse.quote('a b') == 'a%20b'

# kPythonLibs modules (ImportAndExtend) must not recurse through lazyimport.
import collections, dataclasses, datetime, functools, operator, typing
assert collections.Counter('aba')['a'] == 2
assert functools.reduce(operator.add, [1, 2, 3]) == 6
assert hasattr(dataclasses, 'dataclass')
assert hasattr(datetime, 'date')
assert hasattr(typing, 'Optional')

# PocketPy C modules extended by Rust must run both C and Rust setup.
import json, math, random, base64, io
assert json.loads('[1, 2]') == [1, 2]
assert math.isfinite(1.0)
assert base64.urlsafe_b64encode(b'hi') == b'aGk='
assert hasattr(random, 'choice')
assert hasattr(io, 'StringIO')

# Deferred PocketPy optional C modules (array2d, vmath, inspect, gc).
import inspect, array2d, vmath, gc
assert str(inspect.signature(lambda x: x)) == '(x)'
assert array2d.array2d(2, 2).width == 2
assert vmath.vec2(1, 2).x == 1.0
assert hasattr(gc, 'collect')

# Retryable import errors from a failing bundled/runtime module must leave
# sys.modules clean so a second import attempt also fails cleanly.
for _ in range(2):
    try:
        import xml.does_not_exist
        raise AssertionError('missing submodule must fail')
    except ImportError:
        pass
    assert 'xml.does_not_exist' not in sys.modules
for _ in range(2):
    try:
        import totally_missing_module_xyz
        raise AssertionError('missing module must fail')
    except ImportError:
        pass
    assert 'totally_missing_module_xyz' not in sys.modules
";

    #[test]
    fn enforces_the_process_lifecycle_and_executes_python() {
        let vm = Vm::initialize().expect("initialize PocketPy");
        assert!(matches!(
            Vm::initialize(),
            Err(InitializeError::AlreadyActive)
        ));
        let arguments = [CString::new("-c").expect("valid C string")];
        vm.set_argv(&arguments).expect("set Python arguments");
        assert!(vm.set_file("invalid\0path").is_err());
        vm.set_file("original.py")
            .expect("set original script path");
        vm.execute_str(
            "import ansi, sys\n\
assert sys.argv == ['-c']\n\
assert __file__ == 'original.py'\n\
assert ansi.fg('red') == '\\x1b[31m'\n\
assert ansi.bg('#f50') == '\\x1b[48;2;255;85;0m'\n\
assert ansi.rgb(1, 2, 3, True) == '\\x1b[48;2;1;2;3m'\n\
assert ansi.strikethrough() == '\\x1b[9m'",
            "<rust-test>",
        )
        .expect("execute Python");

        vm.compile_str("global syntax_only_marker\nsyntax_only_marker = 1\nraise RuntimeError('must not execute')", "module.py")
            .expect("module syntax checks allow globals without execution");
        assert!(vm.compile_str("x = 1\0", "nul.py").is_err());
        vm.execute_str(
            "assert 'syntax_only_marker' not in globals()",
            "<after-compile>",
        )
        .expect("syntax checks leave main globals unchanged");

        // Lazy module loading and CPython import semantics (A1 / S3 traps).
        vm.execute_str(LAZY_IMPORT_SEMANTICS_TEST, "<lazy-import-semantics>")
            .unwrap_or_else(|error| {
                vm.print_exception();
                panic!("lazy import semantics failed: {error}");
            });

        // Verify build-time precompiled bytecode served stdlib modules AND that
        // mismatched runtime fingerprints are rejected before deserialization.
        let hits_before = precompiled::hit_count();
        assert!(
            hits_before >= 4,
            "expected precompiled bytecode hits for builtins/sys/os/json, got {hits_before}"
        );
        vm.execute_str("import argparse, pathlib", "<precompiled-check>")
            .expect("import precompiled argparse and pathlib");
        assert!(
            precompiled::hit_count() > hits_before,
            "expected argparse/pathlib to execute from precompiled bytecode"
        );
        let sample_bc = vm
            .compile_to_bytecode(
                "precompiled_val = b'ok'\nassert precompiled_val == b'ok'\n",
                "sample.py",
            )
            .expect("compile bytes literal to bytecode");
        vm.execute_bytecode(
            &precompiled::RUNTIME_BYTECODE_FINGERPRINT,
            &sample_bc,
            "sample.py",
            Some("precompiled_val = b'ok'\nassert precompiled_val == b'ok'\n"),
        )
        .expect("execute verified bytecode");
        let mut wrong_fp = precompiled::RUNTIME_BYTECODE_FINGERPRINT;
        wrong_fp[0] ^= 0x01;
        let mismatch = vm
            .execute_bytecode(&wrong_fp, &sample_bc, "sample.py", None)
            .expect_err("mismatched fingerprint must be rejected");
        assert!(mismatch.contains("does not match"), "{mismatch}");

        drop(vm);
        assert!(matches!(
            Vm::initialize(),
            Err(InitializeError::AlreadyFinalized)
        ));
    }
}
