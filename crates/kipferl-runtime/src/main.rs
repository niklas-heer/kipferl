// Native callbacks must report failures through Python or structured Rust
// errors; implicit unwraps and process exits bypass that boundary.
#![deny(clippy::unwrap_used, clippy::exit, clippy::panic_in_result_fn)]

#[cfg(any(
    all(target_arch = "x86_64", target_env = "musl", not(kipferl_sanitizer)),
    all(test, target_arch = "x86_64", target_os = "linux")
))]
mod fast_mem;

#[cfg(all(target_env = "musl", not(kipferl_sanitizer)))]
mod mimalloc_allocator {
    use std::alloc::{GlobalAlloc, Layout};

    struct MiMalloc;

    // SAFETY: Each method delegates directly to Microsoft mimalloc's aligned
    // allocation functions (`libmimalloc-sys`), which honor arbitrary power-of-two
    // alignments and return null on OOM without unwinding across FFI.
    unsafe impl GlobalAlloc for MiMalloc {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: `layout` guarantees a valid non-zero alignment.
            unsafe { libmimalloc_sys::mi_malloc_aligned(layout.size(), layout.align()) }.cast()
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            // SAFETY: `layout` guarantees a valid non-zero alignment.
            unsafe { libmimalloc_sys::mi_zalloc_aligned(layout.size(), layout.align()) }.cast()
        }

        unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
            // SAFETY: `ptr` was allocated by `MiMalloc` above.
            unsafe { libmimalloc_sys::mi_free(ptr.cast()) };
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            // SAFETY: `ptr` was allocated by `MiMalloc` with `layout.align()`.
            unsafe { libmimalloc_sys::mi_realloc_aligned(ptr.cast(), new_size, layout.align()) }
                .cast()
        }
    }

    #[global_allocator]
    static GLOBAL: MiMalloc = MiMalloc;
}

use std::env;
use std::ffi::CString;
use std::fmt::Write as _;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

use kipferl_format::{
    V2_PAYLOAD_MAGIC, V2_TRAILER_SIZE, V2Payload, V2Trailer, V2TrailerError, elf64_image_end,
};
use kipferl_runtime::{
    CompileError, ExceptionOutcome, ExecuteError, Vm, error_text, flush_output_streams,
};

const MAX_SYNTAX_FILES: usize = 1024;
const MAX_SYNTAX_BYTES: u64 = 128 * 1024 * 1024;
const ELF_PREFIX_PROBE_BYTES: usize = 4096;
const MAX_EMBEDDED_PAYLOAD_BYTES: u64 = 256 * 1024 * 1024;
const RUN_PAYLOAD_FLAG: &str = "--run-payload";
const TEMP_DIR_PREFIX: &str = "kipferl-app-";
const TEMP_LOCK_NAME: &str = ".lock";
const TEMP_LOCK_MAGIC: &[u8; 10] = b"KPFRLTMP1\n";
const MAX_STALE_SCAN_ENTRIES: usize = 512;
#[used]
static RUN_PAYLOAD_CAPABILITY: &[u8; 22] = b"KIPFERL_RUN_PAYLOAD_V3";
static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

#[repr(C)]
struct SealedAppMarker {
    prefix: [u8; 16],
    mode: AtomicU8,
    suffix: [u8; 7],
}

/// Loaded `.data` marker patched from `0` to `1` by `kipferl build` (before
/// Mach-O signing) so a packaged app never falls back to open interpreter mode
/// if its payload is unreadable, stripped, truncated, or `/proc` is absent.
#[used]
static APP_MODE_MARKER: SealedAppMarker = SealedAppMarker {
    prefix: kipferl_format::V2_APP_MARKER_PREFIX,
    mode: AtomicU8::new(kipferl_format::V2_APP_MODE_INTERPRETER),
    suffix: kipferl_format::V2_APP_MARKER_SUFFIX,
};

fn is_sealed_app() -> bool {
    let marker = std::hint::black_box(&APP_MODE_MARKER);
    marker.mode.load(Ordering::Relaxed) != kipferl_format::V2_APP_MODE_INTERPRETER
}

#[cfg(target_os = "macos")]
#[used]
#[unsafe(link_section = "__KIPFERL,__payload")]
static MACHO_PAYLOAD_PLACEHOLDER: [u8; 8] = kipferl_format::V2_MACHO_PLACEHOLDER;

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn _dyld_get_image_header(image_index: u32) -> *const core::ffi::c_void;
    fn getsectiondata(
        mhp: *const core::ffi::c_void,
        segname: *const core::ffi::c_char,
        sectname: *const core::ffi::c_char,
        size: *mut usize,
    ) -> *const u8;
}

enum EmbeddedApp {
    None,
    Found(V2Payload),
}

enum ProcessOutcome {
    Exit(ExitCode),
    TerminateSigint,
}

struct TempAssetDir {
    container: PathBuf,
    root: PathBuf,
    /// Only the owning process removes the extracted directory on exit; a
    /// forked child must never delete its parent's assets.
    owner_pid: u32,
    /// Exclusive advisory `flock` held on `container/.lock` with `O_CLOEXEC`.
    /// Released automatically by the kernel on signals, `os._exit`, or `execv`
    /// so later launches can safely reap stale directories without relying on
    /// PID checks (which are unsafe under PID reuse or shared `/tmp` across
    /// containers).
    _lock: Option<File>,
}

impl TempAssetDir {
    fn extract(payload: &V2Payload) -> Result<Self, String> {
        let base = resolve_temp_base()?;
        reap_stale_asset_dirs(&base);
        let (container, lock_file) = create_private_temp_dir(&base).map_err(|error| {
            format!(
                "cannot create temporary asset directory: {}",
                error_text(&error)
            )
        })?;
        let container = fs::canonicalize(&container).unwrap_or(container);
        let root = container.join("root");
        let mut dir_builder = DirBuilder::new();
        dir_builder.mode(0o700);
        if let Err(error) = dir_builder.create(&root) {
            remove_tree_unlocking(&container);
            return Err(format!(
                "cannot create temporary asset root: {}",
                error_text(&error)
            ));
        }
        let guard = Self {
            container,
            root,
            owner_pid: std::process::id(),
            _lock: lock_file,
        };
        if let Some(entry_parent) = Path::new(&payload.entry_filename).parent()
            && !entry_parent.as_os_str().is_empty()
        {
            validate_relative_path(entry_parent)?;
            fs::create_dir_all(guard.root.join(entry_parent)).map_err(|error| {
                format!(
                    "cannot prepare entry asset directory: {}",
                    error_text(&error)
                )
            })?;
        }
        for directory in &payload.asset_directories {
            let relative = Path::new(directory);
            validate_relative_path(relative)?;
            fs::create_dir_all(guard.root.join(relative)).map_err(|error| {
                format!(
                    "cannot create asset directory '{directory}': {}",
                    error_text(&error)
                )
            })?;
        }
        for asset in &payload.asset_files {
            let relative = Path::new(&asset.path);
            validate_relative_path(relative)?;
            let destination = guard.root.join(relative);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|error| {
                    format!("cannot create asset parent: {}", error_text(&error))
                })?;
            }
            let mode = if asset.executable { 0o700 } else { 0o600 };
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(mode)
                .open(&destination)
                .map_err(|error| {
                    format!(
                        "cannot write asset '{}': {}",
                        asset.path,
                        error_text(&error)
                    )
                })?;
            file.write_all(&asset.data).map_err(|error| {
                format!(
                    "cannot write asset '{}': {}",
                    asset.path,
                    error_text(&error)
                )
            })?;
            if asset.executable {
                file.set_permissions(fs::Permissions::from_mode(0o700))
                    .map_err(|error| {
                        format!(
                            "cannot mark asset '{}' executable: {}",
                            asset.path,
                            error_text(&error)
                        )
                    })?;
            }
        }
        Ok(guard)
    }

    fn root_str(&self) -> Result<&str, String> {
        self.root
            .to_str()
            .ok_or_else(|| "temporary asset directory path is not UTF-8".to_owned())
    }
}

impl Drop for TempAssetDir {
    fn drop(&mut self) {
        if std::process::id() == self.owner_pid {
            remove_tree_unlocking(&self.container);
        }
    }
}

fn resolve_temp_base() -> Result<PathBuf, String> {
    let base = env::temp_dir();
    let absolute = if base.is_absolute() {
        base
    } else {
        env::current_dir()
            .map_err(|error| {
                format!(
                    "cannot determine current directory for temporary assets: {}",
                    error_text(&error)
                )
            })?
            .join(base)
    };
    Ok(fs::canonicalize(&absolute).unwrap_or(absolute))
}

fn random_asset_dir_name() -> String {
    let mut bytes = [0_u8; 16];
    let got_random = File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .is_ok();
    if !got_random {
        let pid = u64::from(std::process::id());
        let seq = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let addr = u64::try_from((&raw const TEMP_DIR_COUNTER).addr()).unwrap_or(0);
        let lo = pid.rotate_left(17) ^ seq.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let hi = addr ^ seq.rotate_left(29);
        bytes[..8].copy_from_slice(&lo.to_le_bytes());
        bytes[8..].copy_from_slice(&hi.to_le_bytes());
    }
    let mut name = String::with_capacity(TEMP_DIR_PREFIX.len().saturating_add(32));
    name.push_str(TEMP_DIR_PREFIX);
    for byte in bytes {
        let _ = write!(&mut name, "{byte:02x}");
    }
    name
}

fn create_and_lock_marker(container: &Path) -> io::Result<Option<File>> {
    let lock_path = container.join(TEMP_LOCK_NAME);
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(&lock_path)?;
    // Acquire LOCK_EX *before* writing TEMP_LOCK_MAGIC so a concurrent sweeper
    // can never observe a marked file without the creator's lock already held.
    // SAFETY: `file` is a valid open file descriptor owned by this process.
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 };
    if !locked {
        // If the filesystem does not support `flock`, leave the lock file empty
        // (unmarked) so no sweeper will ever delete this live directory.
        return Ok(None);
    }
    file.write_all(TEMP_LOCK_MAGIC)?;
    file.flush()?;
    Ok(Some(file))
}

fn create_private_temp_dir(parent: &Path) -> io::Result<(PathBuf, Option<File>)> {
    for _ in 0..64 {
        let candidate = parent.join(random_asset_dir_name());
        let mut builder = DirBuilder::new();
        builder.mode(0o700);
        match builder.create(&candidate) {
            Ok(()) => {
                let lock_file = match create_and_lock_marker(&candidate) {
                    Ok(lock_file) => lock_file,
                    Err(error) => {
                        let _ = fs::remove_dir_all(&candidate);
                        return Err(error);
                    }
                };
                return Ok((candidate, lock_file));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "unable to allocate unique temporary asset directory",
    ))
}

/// Remove stale temporary asset directories left behind by abrupt exits
/// (`SIGTERM`, `SIGHUP`, `os._exit`, `os.execv`).
///
/// Safety guarantees:
/// - Only inspects directories directly under `parent` starting with `kipferl-app-`.
/// - Never follows symlinks (`symlink_metadata` + `O_NOFOLLOW`).
/// - Requires exact owner UID match and private `0o700` directory mode.
/// - Requires a regular `.lock` file carrying `TEMP_LOCK_MAGIC` (`KPFRLTMP1\n`)
///   and an uncontended `flock(LOCK_EX | LOCK_NB)`. Because `flock` tracks open
///   file descriptions in the kernel rather than PIDs, neither PID reuse nor
///   another container sharing `/tmp` can cause a live app's directory to be
///   removed.
fn reap_stale_asset_dirs(parent: &Path) {
    // SAFETY: `geteuid` has no preconditions and cannot fail.
    let current_uid = unsafe { libc::geteuid() };
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.take(MAX_STALE_SCAN_ENTRIES).flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with(TEMP_DIR_PREFIX) {
            continue;
        }
        let path = entry.path();
        let Ok(dir_meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !dir_meta.file_type().is_dir()
            || dir_meta.uid() != current_uid
            || (dir_meta.mode() & 0o777) != 0o700
        {
            continue;
        }
        let lock_path = path.join(TEMP_LOCK_NAME);
        let Ok(mut lock_file) = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&lock_path)
        else {
            continue;
        };
        let Ok(lock_meta) = lock_file.metadata() else {
            continue;
        };
        if !lock_meta.file_type().is_file()
            || lock_meta.uid() != current_uid
            || usize::try_from(lock_meta.len()).ok() != Some(TEMP_LOCK_MAGIC.len())
        {
            continue;
        }
        let mut magic = [0_u8; 10];
        if lock_file.read_exact(&mut magic).is_err() || &magic != TEMP_LOCK_MAGIC {
            continue;
        }
        // SAFETY: `lock_file` is a valid open descriptor owned by this function.
        let acquired =
            unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 };
        if !acquired {
            continue;
        }
        // Confirm the lock file still names the exact inode we locked before removing.
        let Ok(path_meta) = fs::symlink_metadata(&lock_path) else {
            continue;
        };
        if path_meta.dev() != lock_meta.dev() || path_meta.ino() != lock_meta.ino() {
            continue;
        }
        remove_tree_unlocking(&path);
        drop(lock_file);
    }
}

fn remove_tree_unlocking(path: &Path) {
    if fs::remove_dir_all(path).is_ok() {
        return;
    }
    unlock_directories(path);
    let _ = fs::remove_dir_all(path);
}

fn unlock_directories(directory: &Path) {
    let _ = fs::set_permissions(directory, fs::Permissions::from_mode(0o700));
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            unlock_directories(&entry.path());
        }
    }
}

fn validate_relative_path(path: &Path) -> Result<(), String> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(format!(
            "embedded asset path '{}' must be relative without '.' or '..'",
            path.display()
        ));
    }
    Ok(())
}

fn main() -> ExitCode {
    let outcome = match run() {
        Ok(outcome) => outcome,
        Err(message) => {
            eprintln!("error: {message}");
            ProcessOutcome::Exit(ExitCode::FAILURE)
        }
    };
    flush_output_streams();
    match outcome {
        ProcessOutcome::Exit(code) => code,
        ProcessOutcome::TerminateSigint => terminate_with_sigint(),
    }
}

fn terminate_with_sigint() -> ExitCode {
    // SAFETY: Reset `SIGINT` to its default termination action, unblock it in
    // case the caller masked it, and re-raise `SIGINT` so the parent observes
    // signal death matching CPython's uncaught `KeyboardInterrupt` exit.
    unsafe {
        let mut action = std::mem::zeroed::<libc::sigaction>();
        action.sa_sigaction = libc::SIG_DFL;
        libc::sigemptyset(&raw mut action.sa_mask);
        let _ = libc::sigaction(libc::SIGINT, &raw const action, std::ptr::null_mut());

        let mut mask = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
        if libc::sigemptyset(mask.as_mut_ptr()) == 0
            && libc::sigaddset(mask.as_mut_ptr(), libc::SIGINT) == 0
        {
            let _ = libc::sigprocmask(libc::SIG_UNBLOCK, mask.as_ptr(), std::ptr::null_mut());
        }
        let _ = libc::raise(libc::SIGINT);
    }
    ExitCode::from(130)
}

fn run() -> Result<ProcessOutcome, String> {
    let arguments: Vec<String> = env::args_os()
        .map(|argument| {
            argument
                .into_string()
                .map_err(|_| "arguments must use UTF-8".to_owned())
        })
        .collect::<Result<_, _>>()?;

    // Check for an embedded v2 application BEFORE parsing any runtime flag,
    // so an app's own `--version`, `-c`, or `--check-syntax` flags pass through.
    if let EmbeddedApp::Found(payload) = detect_embedded_app(arguments.first().map(String::as_str))?
    {
        // Extracted files have a private folder of their own.
        let folder = if payload.has_assets() {
            None
        } else {
            Some(executable_folder()?)
        };
        return run_embedded_app(&payload, folder, &arguments);
    }

    run_interpreter(&arguments)
}

/// The folder of the file that this process runs, with every link resolved.
/// It must not depend on how somebody started the app or from where, because
/// programs build import and data paths from it.
#[cfg(target_os = "macos")]
fn executable_folder() -> Result<String, String> {
    folder_of_executable(env::current_exe().and_then(fs::canonicalize))
}

#[cfg(not(target_os = "macos"))]
fn executable_folder() -> Result<String, String> {
    folder_of_executable(fs::read_link("/proc/self/exe").or_else(|error| {
        // Without `/proc`, the kernel still says which file it opened.
        auxval_execfn().map_or(Err(error), fs::canonicalize)
    }))
}

fn folder_of_executable(executable: io::Result<PathBuf>) -> Result<String, String> {
    let path = executable
        .map_err(|error| format!("cannot find this executable: {}", error_text(&error)))?;
    path.parent()
        .filter(|folder| folder.is_absolute())
        .and_then(Path::to_str)
        .map(str::to_owned)
        .ok_or_else(|| {
            format!(
                "cannot use the folder of this executable: '{}' is not an absolute UTF-8 path",
                path.display()
            )
        })
}

/// Run a packed program. `folder` is where its files count as being, if they
/// have relative names and are not extracted.
fn run_embedded_app(
    payload: &V2Payload,
    folder: Option<String>,
    arguments: &[String],
) -> Result<ProcessOutcome, String> {
    let temp_assets = if payload.has_assets() {
        Some(TempAssetDir::extract(payload)?)
    } else {
        None
    };

    let vm = Vm::initialize().map_err(|error| error.to_string())?;
    let root = match &temp_assets {
        Some(assets) => Some(assets.root_str()?.to_owned()),
        None => folder,
    };
    let root = root.as_deref().map(|root| root.trim_end_matches('/'));
    vm.set_bundled_modules(&payload.modules, root);

    let python_arguments: Vec<CString> = if arguments.is_empty() {
        vec![
            CString::new(payload.entry_filename.as_str())
                .map_err(|_| "entry filename contains a NUL byte".to_owned())?,
        ]
    } else {
        arguments
            .iter()
            .map(|argument| CString::new(argument.as_str()))
            .collect::<Result<_, _>>()
            .map_err(|_| "an argument contains a NUL byte".to_owned())?
    };
    vm.set_argv(&python_arguments)
        .map_err(|error| error.to_string())?;

    let main_file = root.map_or_else(
        || payload.entry_filename.clone(),
        |root| format!("{root}/{}", payload.entry_filename),
    );
    vm.set_file(&main_file).map_err(|error| error.to_string())?;
    let folder = Path::new(&main_file)
        .parent()
        .and_then(Path::to_str)
        .unwrap_or("");
    vm.set_packed_program(folder)
        .map_err(|error| error.to_string())?;

    let result = if let Some(bytecode) = &payload.bytecode {
        if let Err(error) = vm.set_bundled_bytecode(
            &bytecode.runtime_fingerprint,
            &payload.modules,
            &bytecode.modules,
        ) {
            vm.shutdown_for_exit();
            drop(temp_assets);
            return Err(error.to_string());
        }
        if bytecode.entry.is_empty() {
            execute_and_classify(&vm, &payload.entry_source, &payload.entry_filename)
        } else {
            execute_bytecode_and_classify(
                &vm,
                &bytecode.runtime_fingerprint,
                &bytecode.entry,
                &payload.entry_filename,
                &payload.entry_source,
            )
        }
    } else {
        execute_and_classify(&vm, &payload.entry_source, &payload.entry_filename)
    };
    vm.shutdown_for_exit();
    drop(temp_assets);
    result
}

fn execute_bytecode_and_classify(
    vm: &Vm,
    fingerprint: &[u8; 32],
    bytecode: &[u8],
    filename: &str,
    source: &str,
) -> Result<ProcessOutcome, String> {
    if let Err(error) = vm.execute_bytecode(fingerprint, bytecode, filename, Some(source)) {
        if error != "PocketPy execution failed" {
            return Err(error);
        }
        return Ok(report_exception(vm));
    }
    Ok(ProcessOutcome::Exit(ExitCode::SUCCESS))
}

/// The folder in which a script finds its modules: where the file is, not a
/// link to it, as in `CPython`.
fn script_folder(script: &str) -> Option<String> {
    let path = Path::new(script);
    // A pipe such as `/dev/stdin` has no path of its own.
    let path = fs::canonicalize(path)
        .or_else(|_| std::path::absolute(path))
        .ok()?;
    Some(path.parent()?.to_str()?.to_owned())
}

type InterpreterInvocation = (String, String, Vec<String>, Option<String>);

fn parse_interpreter_invocation(arguments: &[String]) -> Result<InterpreterInvocation, String> {
    match arguments {
        [program] => Err(format!(
            "usage: {program} [-c code | script.py] [args...] | --check-syntax [--] file.py [...] | --version"
        )),
        [_, flag, code, rest @ ..] if flag == "-c" => {
            let argv: Vec<String> = std::iter::once("-c")
                .chain(rest.iter().map(String::as_str))
                .map(str::to_owned)
                .collect();
            Ok((code.clone(), "<string>".to_owned(), argv, None))
        }
        [_, flag] if flag == "-c" => Err("-c requires an argument".to_owned()),
        [_, script, rest @ ..] => {
            let source = fs::read_to_string(script)
                .map_err(|error| format!("cannot read '{script}': {}", error_text(&error)))?;
            let argv = std::iter::once(script.clone())
                .chain(rest.iter().cloned())
                .collect();
            // like CPython, tracebacks and `__file__` have the whole path
            let file = std::env::current_dir().map_or_else(
                |_| script.clone(),
                |directory| directory.join(script).to_string_lossy().into_owned(),
            );
            Ok((source, file.clone(), argv, Some(file)))
        }
        [] => Err(
            "usage: pocketpy-kipferl [-c code | script.py] [args...] | --check-syntax [--] file.py [...] | --version"
                .to_owned(),
        ),
    }
}

fn run_interpreter(arguments: &[String]) -> Result<ProcessOutcome, String> {
    let _ = std::hint::black_box(RUN_PAYLOAD_CAPABILITY);
    if let [_, flag, rest @ ..] = arguments
        && flag == RUN_PAYLOAD_FLAG
    {
        // The arguments of the program start with its name as the user typed it,
        // as in `sys.argv` of `CPython`.
        let [payload_path, argv @ ..] = rest else {
            return Err("--run-payload requires a payload file path".to_owned());
        };
        if argv.is_empty() {
            return Err("--run-payload requires the name of the script".to_owned());
        }
        let bytes = fs::read(payload_path).map_err(|error| {
            format!(
                "cannot read payload '{payload_path}': {}",
                error_text(&error)
            )
        })?;
        let payload = V2Payload::decode(&bytes)
            .map_err(|error| format!("invalid Kipferl payload '{payload_path}': {error}"))?;
        return run_embedded_app(&payload, None, argv);
    }
    if let [_, flag, rest @ ..] = arguments
        && flag == "--version"
    {
        if !rest.is_empty() {
            return Err("--version does not accept arguments".to_owned());
        }
        writeln!(
            std::io::stdout().lock(),
            "Kipferl runtime {}",
            env!("CARGO_PKG_VERSION")
        )
        .map_err(|error| format!("cannot write runtime version: {}", error_text(&error)))?;
        return Ok(ProcessOutcome::Exit(ExitCode::SUCCESS));
    }
    let vm = Vm::initialize().map_err(|error| error.to_string())?;
    if let [_, flag, paths @ ..] = arguments
        && flag == "--check-syntax"
    {
        let paths = if let [separator, remaining @ ..] = paths
            && separator == "--"
        {
            remaining
        } else {
            paths
        };
        let result = check_syntax(&vm, paths).map(|()| ProcessOutcome::Exit(ExitCode::SUCCESS));
        vm.shutdown_for_exit();
        return result;
    }
    if let [_, flag, rest @ ..] = arguments
        && flag == "--emit-bytecode"
    {
        let [filename] = rest else {
            vm.shutdown_for_exit();
            return Err("--emit-bytecode expects exactly one filename argument".to_owned());
        };
        let result = emit_bytecode_from_stdin(&vm, filename)
            .map(|()| ProcessOutcome::Exit(ExitCode::SUCCESS));
        vm.shutdown_for_exit();
        return result;
    }

    let (source, filename, python_arguments, script_file) =
        match parse_interpreter_invocation(arguments) {
            Ok(invocation) => invocation,
            Err(error) => {
                vm.shutdown_for_exit();
                return Err(error);
            }
        };

    let Ok(python_arguments) = python_arguments
        .iter()
        .map(|argument| CString::new(argument.as_str()))
        .collect::<Result<Vec<_>, _>>()
    else {
        vm.shutdown_for_exit();
        return Err("an argument contains a NUL byte".to_owned());
    };
    if let Err(error) = vm.set_argv(&python_arguments) {
        vm.shutdown_for_exit();
        return Err(error.to_string());
    }
    // `-c` has no file, and searches the current folder as in `CPython`.
    let folder = script_file
        .as_deref()
        .map_or(Some(String::new()), script_folder);
    if let Some(script_file) = script_file
        && let Err(error) = vm.set_file(&script_file)
    {
        vm.shutdown_for_exit();
        return Err(error.to_string());
    }
    if let Some(folder) = folder
        && let Err(error) = vm.set_script_folder(&folder)
    {
        vm.shutdown_for_exit();
        return Err(error.to_string());
    }

    let result = execute_and_classify(&vm, &source, &filename);
    vm.shutdown_for_exit();
    result
}

fn execute_and_classify(vm: &Vm, source: &str, filename: &str) -> Result<ProcessOutcome, String> {
    match vm.execute_str(source, filename) {
        Ok(()) => Ok(ProcessOutcome::Exit(ExitCode::SUCCESS)),
        Err(ExecuteError::PythonException) => Ok(report_exception(vm)),
        Err(error) => Err(error.to_string()),
    }
}

/// Print the pending exception, as `CPython` does, and say how to end.
fn report_exception(vm: &Vm) -> ProcessOutcome {
    match vm.handle_exception() {
        ExceptionOutcome::SystemExit(code) => ProcessOutcome::Exit(ExitCode::from(code)),
        ExceptionOutcome::KeyboardInterrupt => ProcessOutcome::TerminateSigint,
        ExceptionOutcome::Unhandled => ProcessOutcome::Exit(ExitCode::FAILURE),
    }
}

#[cfg(target_os = "macos")]
fn detect_embedded_app(_argv0: Option<&str>) -> Result<EmbeddedApp, String> {
    let sealed = is_sealed_app();
    // SAFETY: `_dyld_get_image_header(0)` returns the main executable's
    // Mach-O header mapped by dyld, and `getsectiondata` returns a read-only
    // slice inside that image when `__KIPFERL,__payload` is present.
    let section = unsafe {
        let header = _dyld_get_image_header(0);
        if header.is_null() {
            None
        } else {
            let mut size = 0_usize;
            let ptr = getsectiondata(
                header,
                c"__KIPFERL".as_ptr(),
                c"__payload".as_ptr(),
                &raw mut size,
            );
            if ptr.is_null() || size == 0 {
                None
            } else {
                Some(std::slice::from_raw_parts(ptr, size))
            }
        }
    };
    let Some(section) = section else {
        if sealed {
            return Err("embedded Kipferl application payload section is missing \
                 (the binary may have been stripped or corrupted)"
                .to_owned());
        }
        return Ok(EmbeddedApp::None);
    };
    if section == kipferl_format::V2_MACHO_PLACEHOLDER {
        if sealed {
            return Err("embedded Kipferl application payload is missing \
                 (the binary still contains an unbuilt placeholder section)"
                .to_owned());
        }
        return Ok(EmbeddedApp::None);
    }
    V2Payload::decode(section)
        .map(EmbeddedApp::Found)
        .map_err(|error| format!("corrupted embedded Kipferl v2 payload: {error}"))
}

#[cfg(not(target_os = "macos"))]
fn detect_embedded_app(argv0: Option<&str>) -> Result<EmbeddedApp, String> {
    let sealed = is_sealed_app();
    let privileged = is_privileged_process();
    let Some(mut file) = open_self_executable(argv0, privileged)? else {
        if sealed {
            return Err(
                "cannot read embedded Kipferl application payload from this executable \
                 (check file read permissions or /proc availability)"
                    .to_owned(),
            );
        }
        if privileged {
            return Err(
                "refusing to run without a readable executable while running privileged".to_owned(),
            );
        }
        return Ok(EmbeddedApp::None);
    };
    read_embedded_elf_app(&mut file, sealed)
}

#[cfg(not(target_os = "macos"))]
fn open_self_executable(argv0: Option<&str>, privileged: bool) -> Result<Option<File>, String> {
    // Primary path: kernel-resolved executable inode (no TOCTOU, safe under sudo,
    // works across symlinks, PATH lookup, renames, and directory changes).
    if let Ok(file) = File::open("/proc/self/exe") {
        return Ok(Some(file));
    }

    // Fallback when `/proc` is unavailable (e.g., minimal containers/chroots).
    // Never trust a reopened untrusted path when running privileged.
    if let Some(execfn) = auxval_execfn()
        && let Some(file) = open_fallback_candidate(&execfn, privileged)?
    {
        return Ok(Some(file));
    }
    let Some(argv0) = argv0 else {
        return Ok(None);
    };
    resolve_argv0_executable(argv0, env::var_os("PATH").as_deref(), privileged)
}

#[cfg(not(target_os = "macos"))]
fn is_privileged_process() -> bool {
    // SAFETY: POSIX credential getters have no preconditions and cannot fail.
    unsafe {
        libc::geteuid() == 0
            || libc::getuid() != libc::geteuid()
            || libc::getgid() != libc::getegid()
    }
}

#[cfg(target_os = "linux")]
fn auxval_execfn() -> Option<PathBuf> {
    // SAFETY: `getauxval(AT_EXECFN)` returns either 0 or a kernel-provided
    // NUL-terminated string pointer on the initial process stack.
    let raw = unsafe { libc::getauxval(libc::AT_EXECFN) };
    let ptr = usize::try_from(raw).ok()?;
    if ptr == 0 {
        return None;
    }
    // SAFETY: `ptr` is non-null and guaranteed by the Linux kernel to point to
    // a NUL-terminated pathname string in the process's initial stack.
    let cstr = unsafe { std::ffi::CStr::from_ptr(std::ptr::with_exposed_provenance(ptr)) };
    let bytes = cstr.to_bytes();
    if bytes.is_empty() {
        return None;
    }
    Some(PathBuf::from(
        <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(bytes),
    ))
}

#[cfg(all(not(target_os = "linux"), not(target_os = "macos")))]
fn auxval_execfn() -> Option<PathBuf> {
    None
}

#[cfg(not(target_os = "macos"))]
fn resolve_argv0_executable(
    argv0: &str,
    path_env: Option<&std::ffi::OsStr>,
    privileged: bool,
) -> Result<Option<File>, String> {
    if argv0.is_empty() {
        return Ok(None);
    }
    if argv0.contains('/') {
        return open_fallback_candidate(Path::new(argv0), privileged);
    }
    if privileged {
        // Under sudo/setuid without `/proc/self/exe`, never trust a PATH search.
        return Ok(None);
    }
    let Some(path_env) = path_env else {
        return Ok(None);
    };
    for directory in env::split_paths(path_env) {
        let candidate = directory.join(argv0);
        if let Some(file) = open_fallback_candidate(&candidate, false)? {
            return Ok(Some(file));
        }
    }
    Ok(None)
}

#[cfg(not(target_os = "macos"))]
fn open_fallback_candidate(path: &Path, privileged: bool) -> Result<Option<File>, String> {
    if privileged && !path.is_absolute() {
        return Ok(None);
    }
    let Ok(file) = File::open(path) else {
        return Ok(None);
    };
    let Ok(metadata) = file.metadata() else {
        return Ok(None);
    };
    if !metadata.is_file() {
        return Ok(None);
    }
    if privileged {
        // Refuse world- or group-writable or non-root binaries when privileged.
        if metadata.uid() != 0 || (metadata.mode() & 0o022) != 0 {
            return Err("refusing untrusted fallback executable path while privileged".to_owned());
        }
    }
    Ok(Some(file))
}

#[cfg(not(target_os = "macos"))]
fn read_embedded_elf_app<R: Read + Seek>(
    reader: &mut R,
    sealed: bool,
) -> Result<EmbeddedApp, String> {
    let file_size = reader
        .seek(SeekFrom::End(0))
        .map_err(|error| format!("cannot inspect executable size: {}", error_text(&error)))?;
    let trailer_size = u64::try_from(V2_TRAILER_SIZE).unwrap_or(32);
    if file_size >= trailer_size {
        let trailer_offset = file_size.saturating_sub(trailer_size);
        reader
            .seek(SeekFrom::Start(trailer_offset))
            .map_err(|error| format!("cannot seek executable trailer: {}", error_text(&error)))?;
        let mut trailer_bytes = [0_u8; V2_TRAILER_SIZE];
        reader
            .read_exact(&mut trailer_bytes)
            .map_err(|error| format!("cannot read executable trailer: {}", error_text(&error)))?;

        match V2Trailer::decode(&trailer_bytes) {
            Ok(trailer) => {
                trailer
                    .validate_layout(file_size)
                    .map_err(|error| format!("corrupted Kipferl v2 executable trailer: {error}"))?;
                if trailer.payload_size > MAX_EMBEDDED_PAYLOAD_BYTES {
                    return Err("embedded Kipferl v2 payload exceeds 256 MiB limit".to_owned());
                }
                let payload_len = usize::try_from(trailer.payload_size)
                    .map_err(|_| "embedded Kipferl v2 payload size overflow".to_owned())?;
                reader
                    .seek(SeekFrom::Start(trailer.payload_offset))
                    .map_err(|error| {
                        format!("cannot seek embedded payload: {}", error_text(&error))
                    })?;
                let mut payload_bytes = vec![0_u8; payload_len];
                reader.read_exact(&mut payload_bytes).map_err(|error| {
                    format!("cannot read embedded payload: {}", error_text(&error))
                })?;
                let payload = V2Payload::decode(&payload_bytes)
                    .map_err(|error| format!("corrupted embedded Kipferl v2 payload: {error}"))?;
                return Ok(EmbeddedApp::Found(payload));
            }
            Err(V2TrailerError::InvalidLeadingMagic | V2TrailerError::InvalidTrailingMagic) => {}
            Err(error) => {
                return Err(format!("corrupted Kipferl v2 executable trailer: {error}"));
            }
        }
    }

    // No valid v2 trailer at EOF. Probe the ELF image end to catch binaries
    // that were truncated inside their appended v2 payload.
    if has_truncated_v2_payload(reader, file_size)? {
        return Err("embedded Kipferl v2 payload is truncated or corrupted".to_owned());
    }

    if sealed {
        return Err("embedded Kipferl application payload is missing \
             (the binary may have been stripped or truncated; \
             do not run `strip` on a packaged Kipferl app)"
            .to_owned());
    }

    Ok(EmbeddedApp::None)
}

#[cfg(not(target_os = "macos"))]
fn has_truncated_v2_payload<R: Read + Seek>(
    reader: &mut R,
    file_size: u64,
) -> Result<bool, String> {
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|error| format!("cannot seek executable header: {}", error_text(&error)))?;
    let probe_len =
        usize::try_from(file_size.min(u64::try_from(ELF_PREFIX_PROBE_BYTES).unwrap_or(4096)))
            .unwrap_or(0);
    let mut prefix = vec![0_u8; probe_len];
    reader
        .read_exact(&mut prefix)
        .map_err(|error| format!("cannot read executable header: {}", error_text(&error)))?;
    let Some(image_end) = elf64_image_end(&prefix) else {
        return Ok(false);
    };
    let magic_len = u64::try_from(V2_PAYLOAD_MAGIC.len()).unwrap_or(8);
    if file_size <= image_end || file_size.saturating_sub(image_end) < magic_len {
        return Ok(false);
    }
    reader.seek(SeekFrom::Start(image_end)).map_err(|error| {
        format!(
            "cannot seek appended payload header: {}",
            error_text(&error)
        )
    })?;
    let mut magic = [0_u8; 8];
    reader.read_exact(&mut magic).map_err(|error| {
        format!(
            "cannot read appended payload header: {}",
            error_text(&error)
        )
    })?;
    Ok(magic == V2_PAYLOAD_MAGIC)
}

/// Compile UTF-8 Python source from stdin into runtime-fingerprinted bytecode
/// (`32-byte RUNTIME_BYTECODE_FINGERPRINT || CodeObject bytes`) on stdout.
fn emit_bytecode_from_stdin(vm: &Vm, filename: &str) -> Result<(), String> {
    let mut source = String::new();
    io::stdin()
        .take(MAX_SYNTAX_BYTES.saturating_add(1))
        .read_to_string(&mut source)
        .map_err(|error| {
            format!(
                "cannot read UTF-8 source from stdin: {}",
                error_text(&error)
            )
        })?;
    if u64::try_from(source.len()).is_ok_and(|length| length > MAX_SYNTAX_BYTES) {
        return Err("source for --emit-bytecode exceeds 128 MiB".to_owned());
    }
    let bytecode = match vm.compile_to_bytecode(&source, filename) {
        Ok(bytes) => bytes,
        Err(CompileError::PythonException) => {
            vm.print_exception();
            return Err("syntax check failed".to_owned());
        }
        Err(error) => return Err(error.to_string()),
    };
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(&kipferl_runtime::precompiled::RUNTIME_BYTECODE_FINGERPRINT)
        .and_then(|()| stdout.write_all(&bytecode))
        .map_err(|error| format!("cannot write bytecode to stdout: {}", error_text(&error)))
}

/// Read bounded regular UTF-8 files and compile them as modules, without execution.
fn check_syntax(vm: &Vm, paths: &[String]) -> Result<(), String> {
    if paths.is_empty() || paths.len() > MAX_SYNTAX_FILES {
        return Err(
            "usage: pocketpy-kipferl --check-syntax [--] file.py [...] (1–1,024 files)".to_owned(),
        );
    }
    for path in paths {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)
            .map_err(|error| format!("cannot read '{path}': {}", error_text(&error)))?;
        let metadata = file
            .metadata()
            .map_err(|error| format!("cannot inspect '{path}': {}", error_text(&error)))?;
        if !metadata.is_file() || metadata.len() > MAX_SYNTAX_BYTES {
            return Err(format!(
                "'{path}': syntax checking requires a regular file of at most 128 MiB"
            ));
        }
        let mut source = String::new();
        file.take(MAX_SYNTAX_BYTES.saturating_add(1))
            .read_to_string(&mut source)
            .map_err(|error| {
                format!("cannot read UTF-8 source '{path}': {}", error_text(&error))
            })?;
        if u64::try_from(source.len()).map_or(true, |length| length > MAX_SYNTAX_BYTES) {
            return Err(format!("'{path}': syntax source exceeds 128 MiB"));
        }
        match vm.compile_str(&source, path) {
            Ok(()) => {}
            Err(CompileError::PythonException) => {
                vm.print_exception();
                return Err(format!(
                    "Python syntax check failed for '{path}' (no source was executed)"
                ));
            }
            Err(error) => return Err(format!("cannot compile '{path}': {error}")),
        }
    }
    Ok(())
}

#[cfg(test)]
#[cfg(not(target_os = "macos"))]
mod tests {
    use std::io::{self, Cursor};
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, PoisonError};

    use kipferl_format::{V2Payload, V2Trailer};

    use super::{
        EmbeddedApp, folder_of_executable, read_embedded_elf_app, resolve_argv0_executable,
    };

    fn minimal_elf(size: usize) -> Vec<u8> {
        let mut elf = vec![0_u8; size];
        elf[0..4].copy_from_slice(b"\x7fELF");
        elf[4] = 2;
        elf[5] = 1;
        let sections = size.checked_sub(64).expect("room for a section header");
        let shoff = u64::try_from(sections).expect("shoff fits");
        elf[40..48].copy_from_slice(&shoff.to_le_bytes());
        elf[58..60].copy_from_slice(&64_u16.to_le_bytes());
        elf[60..62].copy_from_slice(&1_u16.to_le_bytes());
        elf
    }

    #[test]
    fn the_folder_of_the_executable_is_absolute_or_an_error() {
        let folder = |path: &str| folder_of_executable(Ok(PathBuf::from(path)));
        assert_eq!(folder("/opt/tools/app"), Ok("/opt/tools".to_owned()));
        assert_eq!(folder("/opt/app (deleted)"), Ok("/opt".to_owned()));
        assert_eq!(folder("/app"), Ok("/".to_owned()));
        for path in ["app", "./app", "(unreachable)/app", "/", ""] {
            let message = folder(path).expect_err(path);
            assert!(message.contains("folder of this executable"), "{message}");
        }
        let missing = folder_of_executable(Err(io::Error::from_raw_os_error(libc::ENOENT)));
        let message = missing.expect_err("no executable");
        assert!(message.contains("No such file or directory"), "{message}");
    }

    #[test]
    fn reads_appended_v2_payload_and_ignores_bare_elf() {
        let bare = minimal_elf(256);
        let mut cursor = Cursor::new(&bare);
        assert!(matches!(
            read_embedded_elf_app(&mut cursor, false).expect("bare elf"),
            EmbeddedApp::None
        ));
        let mut cursor = Cursor::new(&bare);
        let sealed_err = read_embedded_elf_app(&mut cursor, true)
            .err()
            .expect("sealed bare elf must fail");
        assert!(sealed_err.contains("stripped"), "{sealed_err}");

        let payload = V2Payload {
            entry_filename: "app.py".to_owned(),
            entry_source: "print('KPFRL002 KPFRLP02 MCHARM01')\n".to_owned(),
            modules: Vec::new(),
            asset_directories: Vec::new(),
            asset_files: Vec::new(),
            bytecode: None,
        };
        let encoded = payload.encode().expect("encode");
        let trailer = V2Trailer {
            payload_offset: u64::try_from(bare.len()).expect("len"),
            payload_size: u64::try_from(encoded.len()).expect("len"),
        }
        .encode();
        let mut app = bare;
        app.extend_from_slice(&encoded);
        app.extend_from_slice(&trailer);

        let mut cursor = Cursor::new(&app);
        match read_embedded_elf_app(&mut cursor, true).expect("valid v2") {
            EmbeddedApp::Found(decoded) => assert_eq!(decoded, payload),
            EmbeddedApp::None => panic!("expected embedded payload"),
        }
    }

    #[test]
    fn detects_truncated_and_corrupted_v2_elf_payloads() {
        let bare = minimal_elf(256);
        let payload = V2Payload {
            entry_filename: "app.py".to_owned(),
            entry_source: "print('hello world')\n".to_owned(),
            modules: Vec::new(),
            asset_directories: Vec::new(),
            asset_files: Vec::new(),
            bytecode: None,
        };
        let encoded = payload.encode().expect("encode");
        let trailer = V2Trailer {
            payload_offset: u64::try_from(bare.len()).expect("len"),
            payload_size: u64::try_from(encoded.len()).expect("len"),
        }
        .encode();
        let mut app = bare;
        app.extend_from_slice(&encoded);
        app.extend_from_slice(&trailer);

        // Truncated inside the payload (trailer completely gone).
        let truncated = &app[..256 + encoded.len() - 5];
        let mut cursor = Cursor::new(truncated);
        let err = read_embedded_elf_app(&mut cursor, true)
            .err()
            .expect("truncated must fail");
        assert!(err.contains("truncated"), "{err}");

        // Corrupted byte inside payload (trailer intact).
        let mut corrupted = app.clone();
        corrupted[256 + encoded.len() - 1] ^= 0xff;
        let mut cursor = Cursor::new(&corrupted);
        let err = read_embedded_elf_app(&mut cursor, true)
            .err()
            .expect("corrupted must fail");
        assert!(err.contains("checksum"), "{err}");

        // Corrupted trailer offset while magic stays intact.
        let mut bad_trailer = app;
        let offset_pos = bad_trailer.len() - 24;
        bad_trailer[offset_pos] ^= 1;
        let mut cursor = Cursor::new(&bad_trailer);
        let err = read_embedded_elf_app(&mut cursor, true)
            .err()
            .expect("bad trailer must fail");
        assert!(err.contains("trailer"), "{err}");
    }

    #[test]
    fn fallback_argv0_resolution_refuses_privileged_path_search() {
        assert!(
            resolve_argv0_executable("nonexistent-app", Some(std::ffi::OsStr::new("/bin")), true)
                .expect("privileged path lookup")
                .is_none()
        );
    }

    fn locate_runtime_binary() -> Option<std::path::PathBuf> {
        let exe = std::env::current_exe().ok()?;
        let deps = exe.parent()?;
        let target_dir = deps.parent()?;
        let candidate = target_dir.join("pocketpy-kipferl");
        candidate.is_file().then_some(candidate)
    }

    fn build_v2_binary(runtime: &[u8], payload: &V2Payload, destination: &std::path::Path) {
        use std::os::unix::fs::PermissionsExt;
        let mut sealed = runtime.to_vec();
        assert!(
            kipferl_format::seal_v2_app_marker(&mut sealed).expect("seal v2 app marker"),
            "runtime binary must contain the v2 app-mode marker"
        );
        let encoded = payload.encode().expect("encode v2 payload");
        let trailer = V2Trailer {
            payload_offset: u64::try_from(sealed.len()).expect("runtime size fits u64"),
            payload_size: u64::try_from(encoded.len()).expect("payload size fits u64"),
        }
        .encode();
        let bytes = [sealed.as_slice(), &encoded, &trailer].concat();
        std::fs::write(destination, bytes).expect("write v2 binary");
        std::fs::set_permissions(destination, std::fs::Permissions::from_mode(0o755))
            .expect("chmod +x");
    }

    /// An app with runtime marker bytes in its script, a large payload and a
    /// bundled module.
    fn marker_payload() -> V2Payload {
        let big_padding = "# KPFRL002 KPFRLP02 MCHARM01\n".repeat(20_000);
        V2Payload {
            entry_filename: "orig/my_tool.py".to_owned(),
            entry_source: format!(
                "{big_padding}import sys, helper\nprint('ARGS:' + '|'.join(sys.argv[1:]))\nprint('MOD:' + helper.TAG)\nprint('FILE:' + __file__)\n"
            ),
            modules: vec![kipferl_format::V2Module {
                name: "helper".to_owned(),
                filename: "orig/helper.py".to_owned(),
                is_package: false,
                source: "TAG = 'KPFRL002-in-module'\n".to_owned(),
            }],
            asset_directories: Vec::new(),
            asset_files: Vec::new(),
            bytecode: None,
        }
    }

    fn emit_bytecode(
        runtime: &std::path::Path,
        filename: &str,
        source: &str,
    ) -> ([u8; 32], Vec<u8>) {
        use std::io::Write as _;
        use std::process::{Command, Stdio};

        let mut child = Command::new(runtime)
            .args(["--emit-bytecode", filename])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn --emit-bytecode");
        child
            .stdin
            .as_mut()
            .expect("stdin")
            .write_all(source.as_bytes())
            .expect("write source");
        let out = child.wait_with_output().expect("wait --emit-bytecode");
        assert!(
            out.status.success(),
            "emit-bytecode failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let fp: [u8; 32] = out.stdout[..32].try_into().expect("32-byte fingerprint");
        (fp, out.stdout[32..].to_vec())
    }

    /// The tests that build apps run one at a time. A process that another test
    /// starts meanwhile would inherit the app while it is open for writing, and
    /// Linux refuses to run such a file ("Text file busy").
    static BUILDS: Mutex<()> = Mutex::new(());

    /// Run `test` with the runtime's path, its bytes and an empty folder. Without
    /// a built runtime there is nothing to test.
    fn with_runtime(label: &str, test: impl FnOnce(&Path, &[u8], &Path)) {
        let Some(runtime_path) = locate_runtime_binary() else {
            return;
        };
        let runtime = std::fs::read(&runtime_path).expect("read runtime binary");
        let turn = BUILDS.lock().unwrap_or_else(PoisonError::into_inner);
        let work = TempDirGuard::new(label);
        test(&runtime_path, &runtime, &work.0);
        drop(work);
        drop(turn);
    }

    struct TempDirGuard(std::path::PathBuf);
    impl TempDirGuard {
        fn new(label: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "kipferl-v2-e2e-{}-{}-{}",
                std::process::id(),
                super::TEMP_DIR_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                label
            ));
            std::fs::create_dir_all(&dir).expect("create temp test dir");
            Self(dir)
        }
    }
    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o700));
            let ro = self.0.join("ro-home");
            if ro.exists() {
                let _ = std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o700));
            }
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn v2_apps_run_with_runtime_flags_a_read_only_home_a_symlink_and_another_name() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        use std::process::Command;

        with_runtime("matrix", |_, runtime, work| {
            let payload = marker_payload();
            let app_bin = work.join("my_tool");
            build_v2_binary(runtime, &payload, &app_bin);

            let ro_home = work.join("ro-home");
            std::fs::create_dir(&ro_home).expect("create ro-home");
            std::fs::set_permissions(&ro_home, std::fs::Permissions::from_mode(0o500))
                .expect("make home read-only");
            let other_cwd = work.join("other-cwd");
            std::fs::create_dir(&other_cwd).expect("create other-cwd");

            // Runtime-looking flags + read-only HOME + different cwd.
            let out = Command::new(&app_bin)
                .current_dir(&other_cwd)
                .env("HOME", &ro_home)
                .env("KIPFERL_CACHE_DIR", ro_home.join("no-cache"))
                .args(["--version", "-c", "print(999)", "--check-syntax"])
                .output()
                .expect("run v2 app with runtime-like flags");
            assert!(
                out.status.success(),
                "stderr: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let stdout = String::from_utf8_lossy(&out.stdout);
            assert!(
                stdout.contains("ARGS:--version|-c|print(999)|--check-syntax\n"),
                "{stdout}"
            );
            assert!(stdout.contains("MOD:KPFRL002-in-module\n"), "{stdout}");
            let folder = std::fs::canonicalize(work).expect("resolve work folder");
            let file = format!("FILE:{}/orig/my_tool.py\n", folder.display());
            assert!(stdout.contains(&file), "{stdout}");

            // Symlink execution.
            let link_path = work.join("linked_tool");
            symlink(&app_bin, &link_path).expect("create symlink");
            let out = Command::new(&link_path)
                .current_dir(&other_cwd)
                .args(["--version"])
                .output()
                .expect("run via symlink");
            assert!(out.status.success());
            assert!(String::from_utf8_lossy(&out.stdout).contains("ARGS:--version\n"));

            // Renamed binary + PATH lookup.
            let bin_dir = work.join("bin");
            std::fs::create_dir(&bin_dir).expect("create bin dir");
            let renamed = bin_dir.join("renamed-cli");
            std::fs::rename(&app_bin, &renamed).expect("rename binary");
            let out = Command::new("renamed-cli")
                .current_dir(&other_cwd)
                .env("PATH", &bin_dir)
                .args(["-c", "hello"])
                .output()
                .expect("run renamed binary via PATH");
            assert!(out.status.success());
            assert!(String::from_utf8_lossy(&out.stdout).contains("ARGS:-c|hello\n"));
        });
    }

    #[test]
    fn v2_apps_reject_a_truncated_or_corrupted_payload() {
        use std::os::unix::fs::PermissionsExt;
        use std::process::Command;

        with_runtime("damaged", |_, runtime, work| {
            let app_bin = work.join("my_tool");
            build_v2_binary(runtime, &marker_payload(), &app_bin);

            // Truncated payload (cut off trailer and tail of payload).
            let full_bytes = std::fs::read(&app_bin).expect("read app binary");
            let truncated_path = work.join("truncated-cli");
            std::fs::write(&truncated_path, &full_bytes[..full_bytes.len() - 40])
                .expect("write truncated");
            std::fs::set_permissions(&truncated_path, std::fs::Permissions::from_mode(0o755))
                .expect("chmod truncated");
            let out = Command::new(&truncated_path)
                .output()
                .expect("run truncated");
            assert!(!out.status.success(), "truncated v2 binary must fail");
            assert!(
                String::from_utf8_lossy(&out.stderr).contains("truncated"),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );

            // Corrupted payload byte with intact trailer.
            let mut corrupted_bytes = full_bytes;
            let flip_pos = corrupted_bytes.len() - 40;
            corrupted_bytes[flip_pos] ^= 0xff;
            let corrupted_path = work.join("corrupted-cli");
            std::fs::write(&corrupted_path, corrupted_bytes).expect("write corrupted");
            std::fs::set_permissions(&corrupted_path, std::fs::Permissions::from_mode(0o755))
                .expect("chmod corrupted");
            let out = Command::new(&corrupted_path)
                .output()
                .expect("run corrupted");
            assert!(!out.status.success(), "corrupted v2 binary must fail");
            assert!(
                String::from_utf8_lossy(&out.stderr).contains("checksum"),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
        });
    }

    #[test]
    fn v2_tracebacks_show_original_filenames_and_lines() {
        use std::process::Command;

        with_runtime("traceback", |_, runtime, work| {
            let trace_payload = V2Payload {
                entry_filename: "sub/entry.py".to_owned(),
                entry_source: "import boom\n\nboom.fail()\n".to_owned(),
                modules: vec![kipferl_format::V2Module {
                    name: "boom".to_owned(),
                    filename: "sub/boom.py".to_owned(),
                    is_package: false,
                    source: "def fail():\n    raise ValueError('exact line')\n".to_owned(),
                }],
                asset_directories: Vec::new(),
                asset_files: Vec::new(),
                bytecode: None,
            };
            let trace_bin = work.join("trace-cli");
            build_v2_binary(runtime, &trace_payload, &trace_bin);
            let out = Command::new(&trace_bin).output().expect("run trace-cli");
            assert!(!out.status.success());
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(stderr.contains("File \"sub/entry.py\", line 3"), "{stderr}");
            assert!(stderr.contains("File \"sub/boom.py\", line 2"), "{stderr}");
        });
    }

    #[test]
    fn v2_apps_extract_assets_and_remove_them_after_system_exit() {
        use std::process::Command;

        with_runtime("assets", |_, runtime, work| {
            let asset_payload = V2Payload {
            entry_filename: "app.py".to_owned(),
            entry_source: "import os, sys\ndir_path = os.path.dirname(__file__)\nwith open(os.path.join(dir_path, 'data.txt'), 'r') as f:\n    print(dir_path)\n    print(f.read())\nsys.exit(7)\n".to_owned(),
            modules: Vec::new(),
            asset_directories: Vec::new(),
            asset_files: vec![kipferl_format::V2AssetFile {
                path: "data.txt".to_owned(),
                data: b"asset-ok".to_vec(),
                executable: false,
            }],
            bytecode: None,
        };
            let asset_bin = work.join("asset-cli");
            build_v2_binary(runtime, &asset_payload, &asset_bin);
            let out = Command::new(&asset_bin).output().expect("run asset-cli");
            assert_eq!(
                out.status.code(),
                Some(7),
                "stderr: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let stdout = String::from_utf8_lossy(&out.stdout);
            let mut lines = stdout.lines();
            let extracted_dir = lines.next().expect("printed temp dir");
            assert_eq!(lines.next(), Some("asset-ok"));
            assert!(
                !std::path::Path::new(extracted_dir).exists(),
                "temp asset dir {extracted_dir} must be cleaned up after SystemExit"
            );
        });
    }

    /// Fast exit keeps `SystemExit` codes and messages, prints stdout before the
    /// traceback of an uncaught error, and flushes unclosed files.
    #[test]
    fn v2_apps_keep_exit_codes_messages_and_buffered_output() {
        use std::process::Command;

        with_runtime("exit", |_, runtime, work| {
            let flushed_file = work.join("atexit_flushed.txt");
            let exit_payload = V2Payload {
                entry_filename: "exit_check.py".to_owned(),
                entry_source: format!(
                    "import sys\nf = open({:?}, 'w')\nf.write('flushed-on-exit')\nmode = sys.argv[1]\nif mode == 'ok':\n    print('stdout-ok')\nelif mode == 'code':\n    sys.exit(42)\nelif mode == 'msg':\n    print('before-msg')\n    sys.exit('goodbye')\nelif mode == 'none':\n    sys.exit(None)\nelse:\n    print('before-boom')\n    raise RuntimeError('kaboom')\n",
                    flushed_file.to_string_lossy()
                ),
                modules: Vec::new(),
                asset_directories: Vec::new(),
                asset_files: Vec::new(),
                bytecode: None,
            };
            let exit_bin = work.join("exit-cli");
            build_v2_binary(runtime, &exit_payload, &exit_bin);

            let out = Command::new(&exit_bin).arg("ok").output().expect("ok");
            assert_eq!(out.status.code(), Some(0));
            assert_eq!(String::from_utf8_lossy(&out.stdout), "stdout-ok\n");
            assert_eq!(
                std::fs::read_to_string(&flushed_file).expect("atexit flushed file"),
                "flushed-on-exit"
            );

            let out = Command::new(&exit_bin).arg("code").output().expect("code");
            assert_eq!(out.status.code(), Some(42));

            let out = Command::new(&exit_bin).arg("none").output().expect("none");
            assert_eq!(out.status.code(), Some(0));

            let out = Command::new(&exit_bin).arg("msg").output().expect("msg");
            assert_eq!(out.status.code(), Some(1));
            assert_eq!(String::from_utf8_lossy(&out.stdout), "before-msg\n");
            assert_eq!(String::from_utf8_lossy(&out.stderr), "goodbye\n");

            let out = Command::new(&exit_bin).arg("boom").output().expect("boom");
            assert_eq!(out.status.code(), Some(1));
            assert_eq!(String::from_utf8_lossy(&out.stdout), "before-boom\n");
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(stderr.ends_with("RuntimeError: kaboom\n"), "{stderr}");
        });
    }

    /// The program `src/main_bc.py` with the module `src/mod_a.py`, if any.
    fn bytecode_payload(
        entry_source: &str,
        module_source: Option<&str>,
        bytecode: Option<kipferl_format::V2Bytecode>,
    ) -> V2Payload {
        let module = module_source.map(|source| kipferl_format::V2Module {
            name: "mod_a".to_owned(),
            filename: "src/mod_a.py".to_owned(),
            is_package: false,
            source: source.to_owned(),
        });
        V2Payload {
            entry_filename: "src/main_bc.py".to_owned(),
            entry_source: entry_source.to_owned(),
            modules: module.into_iter().collect(),
            asset_directories: Vec::new(),
            asset_files: Vec::new(),
            bytecode,
        }
    }

    #[test]
    fn v2_precompiled_bytecode_keeps_tracebacks_and_rejects_mismatched_builds() {
        use std::process::Command;

        with_runtime("precompiled", |runtime_path, runtime, work| {
            let found_fp = kipferl_format::find_runtime_bytecode_fingerprint(runtime)
                .expect("runtime binary must embed KPFRLBC1 fingerprint");
            assert_eq!(
                found_fp,
                kipferl_runtime::precompiled::RUNTIME_BYTECODE_FINGERPRINT
            );

            let entry_source = "import mod_a\n\ndef run():\n    return mod_a.boom()\n\nrun()\n";
            let mod_source = "def boom():\n    data = b'bytes-const'\n    raise ValueError('from-' + data.decode())\n";
            let (fp, entry_bc) = emit_bytecode(runtime_path, "src/main_bc.py", entry_source);
            let (mod_fp, mod_bc) = emit_bytecode(runtime_path, "src/mod_a.py", mod_source);
            assert_eq!(fp, found_fp);
            assert_eq!(mod_fp, found_fp);

            // Matching fingerprint: runs precompiled bytecode and preserves filenames,
            // line numbers, AND source lines in tracebacks.
            let payload = bytecode_payload(
                entry_source,
                Some(mod_source),
                Some(kipferl_format::V2Bytecode {
                    runtime_fingerprint: fp,
                    entry: entry_bc.clone(),
                    modules: vec![mod_bc],
                }),
            );
            let ok_bin = work.join("bc-trace");
            build_v2_binary(runtime, &payload, &ok_bin);
            let out = Command::new(&ok_bin).output().expect("run precompiled app");
            assert!(!out.status.success());
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(
                stderr.contains("File \"src/main_bc.py\", line 6"),
                "{stderr}"
            );
            assert!(
                stderr.contains("File \"src/main_bc.py\", line 4, in run"),
                "{stderr}"
            );
            assert!(stderr.contains("return mod_a.boom()"), "{stderr}");
            assert!(
                stderr.contains("File \"src/mod_a.py\", line 3, in boom"),
                "{stderr}"
            );
            assert!(stderr.contains("ValueError: from-bytes-const"), "{stderr}");

            // Same subfolder module WITHOUT precompiled bytecode via `--run-payload`
            // (verifies cross-compiled / `kipferl run` path preserves `src/mod_a.py`).
            let source_only_payload = bytecode_payload(
                "import mod_a\nprint('MOD_FILE', mod_a.__file__)\nmod_a.boom()\n",
                Some(mod_source),
                None,
            );
            let payload_file = work.join("source-only.kpf");
            std::fs::write(
                &payload_file,
                source_only_payload.encode().expect("encode source payload"),
            )
            .expect("write source payload");
            let out = Command::new(runtime_path)
                .arg("--run-payload")
                .arg(&payload_file)
                .arg("app.py")
                .output()
                .expect("run --run-payload source-only");
            assert!(!out.status.success());
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(stdout.contains("MOD_FILE src/mod_a.py\n"), "{stdout}");
            assert!(
                stderr.contains("File \"src/mod_a.py\", line 3, in boom"),
                "{stderr}"
            );
            assert!(stderr.contains("ValueError: from-bytes-const"), "{stderr}");

            // Mismatched fingerprint: explicitly rejected before CodeObject__loads.
            let mut wrong_fp = fp;
            wrong_fp[0] ^= 0x55;
            let bad_payload = bytecode_payload(
                "print('should not run')\n",
                None,
                Some(kipferl_format::V2Bytecode {
                    runtime_fingerprint: wrong_fp,
                    entry: entry_bc,
                    modules: Vec::new(),
                }),
            );
            let bad_bin = work.join("bc-mismatch");
            build_v2_binary(runtime, &bad_payload, &bad_bin);
            let out = Command::new(&bad_bin).output().expect("run mismatched app");
            assert!(
                !out.status.success(),
                "mismatched bytecode must be rejected"
            );
            assert!(
                String::from_utf8_lossy(&out.stdout).is_empty(),
                "mismatched bytecode must not execute"
            );
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(stderr.contains("does not match"), "{stderr}");
        });
    }
}
