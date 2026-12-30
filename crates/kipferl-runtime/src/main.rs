// Native callbacks must report failures through Python or structured Rust
// errors; implicit unwraps and process exits bypass that boundary.
#![deny(clippy::unwrap_used, clippy::exit, clippy::panic_in_result_fn)]

use std::env;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

use kipferl_format::{
    V2_PAYLOAD_MAGIC, V2_TRAILER_SIZE, V2Payload, V2Trailer, V2TrailerError, elf64_image_end,
};
use kipferl_runtime::{CompileError, ExceptionOutcome, ExecuteError, Vm, flush_output_streams};

const MAX_SYNTAX_FILES: usize = 1024;
const MAX_SYNTAX_BYTES: u64 = 128 * 1024 * 1024;
const ELF_PREFIX_PROBE_BYTES: usize = 4096;
const MAX_EMBEDDED_PAYLOAD_BYTES: u64 = 256 * 1024 * 1024;
static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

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

struct TempAssetDir {
    root: PathBuf,
}

impl TempAssetDir {
    fn extract(payload: &V2Payload) -> Result<Self, String> {
        let base = env::temp_dir();
        let root = create_private_temp_dir(&base)
            .map_err(|error| format!("cannot create temporary asset directory: {error}"))?;
        let guard = Self { root };
        if let Some(entry_parent) = Path::new(&payload.entry_filename).parent()
            && !entry_parent.as_os_str().is_empty()
        {
            validate_relative_path(entry_parent)?;
            fs::create_dir_all(guard.root.join(entry_parent))
                .map_err(|error| format!("cannot prepare entry asset directory: {error}"))?;
        }
        for directory in &payload.asset_directories {
            let relative = Path::new(directory);
            validate_relative_path(relative)?;
            fs::create_dir_all(guard.root.join(relative))
                .map_err(|error| format!("cannot create asset directory '{directory}': {error}"))?;
        }
        for asset in &payload.asset_files {
            let relative = Path::new(&asset.path);
            validate_relative_path(relative)?;
            let destination = guard.root.join(relative);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent)
                    .map_err(|error| format!("cannot create asset parent: {error}"))?;
            }
            fs::write(&destination, &asset.data)
                .map_err(|error| format!("cannot write asset '{}': {error}", asset.path))?;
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
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn create_private_temp_dir(parent: &Path) -> io::Result<PathBuf> {
    let pid = std::process::id();
    for _ in 0..256 {
        let counter = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!("kipferl-app-{pid}-{counter}"));
        match fs::create_dir(&candidate) {
            Ok(()) => {
                fs::set_permissions(&candidate, fs::Permissions::from_mode(0o700))?;
                return Ok(candidate);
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
    let code = match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    };
    flush_output_streams();
    code
}

fn run() -> Result<ExitCode, String> {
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
        return run_embedded_app(&payload, &arguments);
    }

    run_interpreter(&arguments)
}

fn run_embedded_app(payload: &V2Payload, arguments: &[String]) -> Result<ExitCode, String> {
    let temp_assets = if payload.has_assets() {
        Some(TempAssetDir::extract(payload)?)
    } else {
        None
    };

    let vm = Vm::initialize().map_err(|error| error.to_string())?;
    let asset_root = match &temp_assets {
        Some(assets) => Some(assets.root_str()?),
        None => None,
    };
    vm.set_bundled_modules(&payload.modules, asset_root);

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

    let main_file = match asset_root {
        Some(root) => format!("{root}/{}", payload.entry_filename),
        None => payload.entry_filename.clone(),
    };
    vm.set_file(&main_file).map_err(|error| error.to_string())?;

    let result = execute_and_classify(&vm, &payload.entry_source, &payload.entry_filename);
    drop(vm);
    drop(temp_assets);
    result
}

fn run_interpreter(arguments: &[String]) -> Result<ExitCode, String> {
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
        .map_err(|error| format!("cannot write runtime version: {error}"))?;
        return Ok(ExitCode::SUCCESS);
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
        check_syntax(&vm, paths)?;
        return Ok(ExitCode::SUCCESS);
    }

    let (source, filename, python_arguments, script_file) = match arguments {
        [program] => {
            return Err(format!(
                "usage: {program} [-c code | script.py] [args...] | --check-syntax [--] file.py [...] | --version"
            ));
        }
        [_, flag, code, rest @ ..] if flag == "-c" => {
            let argv: Vec<String> = std::iter::once("-c")
                .chain(rest.iter().map(String::as_str))
                .map(str::to_owned)
                .collect();
            (code.clone(), "<string>".to_owned(), argv, None)
        }
        [_, flag] if flag == "-c" => return Err("-c requires an argument".to_owned()),
        [_, script, rest @ ..] => {
            let source = fs::read_to_string(script)
                .map_err(|error| format!("cannot read '{script}': {error}"))?;
            let argv = std::iter::once(script.clone())
                .chain(rest.iter().cloned())
                .collect();
            (source, script.clone(), argv, Some(script.clone()))
        }
        [] => {
            return Err(
                "usage: pocketpy-kipferl [-c code | script.py] [args...] | --check-syntax [--] file.py [...] | --version"
                    .to_owned(),
            );
        }
    };

    let python_arguments: Vec<CString> = python_arguments
        .iter()
        .map(|argument| CString::new(argument.as_str()))
        .collect::<Result<_, _>>()
        .map_err(|_| "an argument contains a NUL byte".to_owned())?;
    vm.set_argv(&python_arguments)
        .map_err(|error| error.to_string())?;
    if let Some(script_file) = script_file {
        vm.set_file(&script_file)
            .map_err(|error| error.to_string())?;
    }

    execute_and_classify(&vm, &source, &filename)
}

fn execute_and_classify(vm: &Vm, source: &str, filename: &str) -> Result<ExitCode, String> {
    match vm.execute_str(source, filename) {
        Ok(()) => Ok(ExitCode::SUCCESS),
        Err(ExecuteError::PythonException) => match vm.handle_exception() {
            ExceptionOutcome::SystemExit(code) => Ok(ExitCode::from(code)),
            ExceptionOutcome::Unhandled => Err("Python execution failed".to_owned()),
        },
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(target_os = "macos")]
fn detect_embedded_app(_argv0: Option<&str>) -> Result<EmbeddedApp, String> {
    // SAFETY: `_dyld_get_image_header(0)` returns the main executable's
    // Mach-O header mapped by dyld, and `getsectiondata` returns a read-only
    // slice inside that image when `__KIPFERL,__payload` is present.
    let section = unsafe {
        let header = _dyld_get_image_header(0);
        if header.is_null() {
            return Ok(EmbeddedApp::None);
        }
        let mut size = 0_usize;
        let ptr = getsectiondata(
            header,
            c"__KIPFERL".as_ptr(),
            c"__payload".as_ptr(),
            &raw mut size,
        );
        if ptr.is_null() || size == 0 {
            return Ok(EmbeddedApp::None);
        }
        std::slice::from_raw_parts(ptr, size)
    };
    if section == kipferl_format::V2_MACHO_PLACEHOLDER {
        return Ok(EmbeddedApp::None);
    }
    V2Payload::decode(section)
        .map(EmbeddedApp::Found)
        .map_err(|error| format!("corrupted embedded Kipferl v2 payload: {error}"))
}

#[cfg(not(target_os = "macos"))]
fn detect_embedded_app(argv0: Option<&str>) -> Result<EmbeddedApp, String> {
    let Some(mut file) = open_self_executable(argv0)? else {
        return Ok(EmbeddedApp::None);
    };
    read_embedded_elf_app(&mut file)
}

#[cfg(not(target_os = "macos"))]
fn open_self_executable(argv0: Option<&str>) -> Result<Option<File>, String> {
    // Primary path: kernel-resolved executable inode (no TOCTOU, safe under sudo,
    // works across symlinks, PATH lookup, renames, and directory changes).
    if let Ok(file) = File::open("/proc/self/exe") {
        return Ok(Some(file));
    }

    // Fallback when `/proc` is unavailable (e.g., minimal containers/chroots).
    // Never trust a reopened untrusted path when running privileged.
    let privileged = is_privileged_process();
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
    let cstr = unsafe { std::ffi::CStr::from_ptr(ptr as *const libc::c_char) };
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
fn read_embedded_elf_app<R: Read + Seek>(reader: &mut R) -> Result<EmbeddedApp, String> {
    let file_size = reader
        .seek(SeekFrom::End(0))
        .map_err(|error| format!("cannot inspect executable size: {error}"))?;
    let trailer_size = u64::try_from(V2_TRAILER_SIZE).unwrap_or(32);
    if file_size >= trailer_size {
        let trailer_offset = file_size.saturating_sub(trailer_size);
        reader
            .seek(SeekFrom::Start(trailer_offset))
            .map_err(|error| format!("cannot seek executable trailer: {error}"))?;
        let mut trailer_bytes = [0_u8; V2_TRAILER_SIZE];
        reader
            .read_exact(&mut trailer_bytes)
            .map_err(|error| format!("cannot read executable trailer: {error}"))?;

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
                    .map_err(|error| format!("cannot seek embedded payload: {error}"))?;
                let mut payload_bytes = vec![0_u8; payload_len];
                reader
                    .read_exact(&mut payload_bytes)
                    .map_err(|error| format!("cannot read embedded payload: {error}"))?;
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

    Ok(EmbeddedApp::None)
}

#[cfg(not(target_os = "macos"))]
fn has_truncated_v2_payload<R: Read + Seek>(
    reader: &mut R,
    file_size: u64,
) -> Result<bool, String> {
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|error| format!("cannot seek executable header: {error}"))?;
    let probe_len =
        usize::try_from(file_size.min(u64::try_from(ELF_PREFIX_PROBE_BYTES).unwrap_or(4096)))
            .unwrap_or(0);
    let mut prefix = vec![0_u8; probe_len];
    reader
        .read_exact(&mut prefix)
        .map_err(|error| format!("cannot read executable header: {error}"))?;
    let Some(image_end) = elf64_image_end(&prefix) else {
        return Ok(false);
    };
    let magic_len = u64::try_from(V2_PAYLOAD_MAGIC.len()).unwrap_or(8);
    if file_size <= image_end || file_size.saturating_sub(image_end) < magic_len {
        return Ok(false);
    }
    reader
        .seek(SeekFrom::Start(image_end))
        .map_err(|error| format!("cannot seek appended payload header: {error}"))?;
    let mut magic = [0_u8; 8];
    reader
        .read_exact(&mut magic)
        .map_err(|error| format!("cannot read appended payload header: {error}"))?;
    Ok(magic == V2_PAYLOAD_MAGIC)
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
            .map_err(|error| format!("cannot read '{path}': {error}"))?;
        let metadata = file
            .metadata()
            .map_err(|error| format!("cannot inspect '{path}': {error}"))?;
        if !metadata.is_file() || metadata.len() > MAX_SYNTAX_BYTES {
            return Err(format!(
                "'{path}': syntax checking requires a regular file of at most 128 MiB"
            ));
        }
        let mut source = String::new();
        file.take(MAX_SYNTAX_BYTES.saturating_add(1))
            .read_to_string(&mut source)
            .map_err(|error| format!("cannot read UTF-8 source '{path}': {error}"))?;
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

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use std::io::Cursor;

    use kipferl_format::{V2Payload, V2Trailer};

    use super::{EmbeddedApp, read_embedded_elf_app, resolve_argv0_executable};

    fn minimal_elf(size: usize) -> Vec<u8> {
        let mut elf = vec![0_u8; size];
        elf[0..4].copy_from_slice(b"\x7fELF");
        elf[4] = 2;
        elf[5] = 1;
        let shoff = u64::try_from(size - 64).expect("shoff fits");
        elf[40..48].copy_from_slice(&shoff.to_le_bytes());
        elf[58..60].copy_from_slice(&64_u16.to_le_bytes());
        elf[60..62].copy_from_slice(&1_u16.to_le_bytes());
        elf
    }

    #[test]
    fn reads_appended_v2_payload_and_ignores_bare_elf() {
        let bare = minimal_elf(256);
        let mut cursor = Cursor::new(&bare);
        assert!(matches!(
            read_embedded_elf_app(&mut cursor).expect("bare elf"),
            EmbeddedApp::None
        ));

        let payload = V2Payload {
            entry_filename: "app.py".to_owned(),
            entry_source: "print('KPFRL002 KPFRLP02 MCHARM01')\n".to_owned(),
            modules: Vec::new(),
            asset_directories: Vec::new(),
            asset_files: Vec::new(),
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
        match read_embedded_elf_app(&mut cursor).expect("valid v2") {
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
        let err = read_embedded_elf_app(&mut cursor)
            .err()
            .expect("truncated must fail");
        assert!(err.contains("truncated"), "{err}");

        // Corrupted byte inside payload (trailer intact).
        let mut corrupted = app.clone();
        corrupted[256 + encoded.len() - 1] ^= 0xff;
        let mut cursor = Cursor::new(&corrupted);
        let err = read_embedded_elf_app(&mut cursor)
            .err()
            .expect("corrupted must fail");
        assert!(err.contains("checksum"), "{err}");

        // Corrupted trailer offset while magic stays intact.
        let mut bad_trailer = app;
        let offset_pos = bad_trailer.len() - 24;
        bad_trailer[offset_pos] ^= 1;
        let mut cursor = Cursor::new(&bad_trailer);
        let err = read_embedded_elf_app(&mut cursor)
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
        let encoded = payload.encode().expect("encode v2 payload");
        let trailer = V2Trailer {
            payload_offset: u64::try_from(runtime.len()).expect("runtime size fits u64"),
            payload_size: u64::try_from(encoded.len()).expect("payload size fits u64"),
        }
        .encode();
        let mut bytes = Vec::with_capacity(runtime.len() + encoded.len() + trailer.len());
        bytes.extend_from_slice(runtime);
        bytes.extend_from_slice(&encoded);
        bytes.extend_from_slice(&trailer);
        std::fs::write(destination, bytes).expect("write v2 binary");
        std::fs::set_permissions(destination, std::fs::Permissions::from_mode(0o755))
            .expect("chmod +x");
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
    fn v2_end_to_end_flags_markers_symlinks_path_rename_cwd_readonly_home_and_corruption() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        use std::process::Command;

        let Some(runtime_path) = locate_runtime_binary() else {
            return;
        };
        let runtime = std::fs::read(&runtime_path).expect("read runtime binary");
        let work = TempDirGuard::new("matrix");

        // 1. Arguments resembling runtime flags, marker bytes inside script,
        //    large payload, bundled modules (no temp dir), and read-only HOME.
        let big_padding = "# KPFRL002 KPFRLP02 MCHARM01\n".repeat(20_000);
        let payload = V2Payload {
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
        };
        let app_bin = work.0.join("my_tool");
        build_v2_binary(&runtime, &payload, &app_bin);

        let ro_home = work.0.join("ro-home");
        std::fs::create_dir(&ro_home).expect("create ro-home");
        std::fs::set_permissions(&ro_home, std::fs::Permissions::from_mode(0o500))
            .expect("make home read-only");
        let other_cwd = work.0.join("other-cwd");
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
        assert!(stdout.contains("FILE:orig/my_tool.py\n"), "{stdout}");

        // Symlink execution.
        let link_path = work.0.join("linked_tool");
        symlink(&app_bin, &link_path).expect("create symlink");
        let out = Command::new(&link_path)
            .current_dir(&other_cwd)
            .args(["--version"])
            .output()
            .expect("run via symlink");
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("ARGS:--version\n"));

        // Renamed binary + PATH lookup.
        let bin_dir = work.0.join("bin");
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

        // Truncated payload (cut off trailer and tail of payload).
        let full_bytes = std::fs::read(&renamed).expect("read renamed binary");
        let truncated_path = work.0.join("truncated-cli");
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
        let corrupted_path = work.0.join("corrupted-cli");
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

        // Original filename and line numbers in tracebacks.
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
        };
        let trace_bin = work.0.join("trace-cli");
        build_v2_binary(&runtime, &trace_payload, &trace_bin);
        let out = Command::new(&trace_bin).output().expect("run trace-cli");
        assert!(!out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("File \"sub/entry.py\", line 3"), "{stderr}");
        assert!(stderr.contains("File \"boom.py\", line 2"), "{stderr}");

        // Bundled assets extracted & cleaned up on SystemExit(7).
        let asset_payload = V2Payload {
            entry_filename: "app.py".to_owned(),
            entry_source: "import os, sys\ndir_path = os.path.dirname(__file__)\nwith open(os.path.join(dir_path, 'data.txt'), 'r') as f:\n    print(dir_path)\n    print(f.read())\nsys.exit(7)\n".to_owned(),
            modules: Vec::new(),
            asset_directories: Vec::new(),
            asset_files: vec![kipferl_format::V2AssetFile {
                path: "data.txt".to_owned(),
                data: b"asset-ok".to_vec(),
            }],
        };
        let asset_bin = work.0.join("asset-cli");
        build_v2_binary(&runtime, &asset_payload, &asset_bin);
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
    }
}
