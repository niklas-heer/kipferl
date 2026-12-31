use crate::encoding::base64_encode;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::env;
use std::fs::{self, DirBuilder};
use std::io::{self, BufRead, IsTerminal, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use kipferl_format::{V2Bytecode, V2Payload, V2Trailer, find_runtime_bytecode_fingerprint, macho};
use sha2::{Digest, Sha256};

use crate::named_error::at;
use crate::tree_shake::{self, RuntimeProfile};
use crate::{arguments, bundle, embedded_runtime, run_command};

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const CYAN: &str = "\x1b[36m";
const HEADER_LINE: &str = "\x1b[2m─────────────────────────────────────────\x1b[0m";

// Components lying in a source checkout carry no checksum, so only development
// builds of the CLI may package them.
const SOURCE_TREE_COMPONENTS: bool = cfg!(debug_assertions);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Single,
    Executable,
    Universal,
}

impl Mode {
    const fn name(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Executable => "executable",
            Self::Universal => "universal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    MacosAarch64,
    MacosX86_64,
    LinuxX86_64,
    LinuxAarch64,
}

impl Target {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "macos-aarch64" | "macos-arm64" => Some(Self::MacosAarch64),
            "macos-x86_64" | "macos-amd64" => Some(Self::MacosX86_64),
            "linux-x86_64" | "linux-amd64" => Some(Self::LinuxX86_64),
            "linux-aarch64" | "linux-arm64" => Some(Self::LinuxAarch64),
            _ => None,
        }
    }

    fn host() -> io::Result<Self> {
        Self::parse(run_command::embedded_runtime_target())
            .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "unsupported Kipferl host"))
    }

    const fn name(self) -> &'static str {
        match self {
            Self::MacosAarch64 => "macos-aarch64",
            Self::MacosX86_64 => "macos-x86_64",
            Self::LinuxX86_64 => "linux-x86_64",
            Self::LinuxAarch64 => "linux-aarch64",
        }
    }

    const fn display_name(self) -> &'static str {
        match self {
            Self::MacosAarch64 => "macOS (Apple Silicon)",
            Self::MacosX86_64 => "macOS (Intel)",
            Self::LinuxX86_64 => "Linux (x86_64)",
            Self::LinuxAarch64 => "Linux (ARM64)",
        }
    }

    const fn runtime_filename(self, profile: RuntimeProfile) -> &'static str {
        match (self, profile) {
            (Self::MacosAarch64, RuntimeProfile::Core) => "pocketpy-kipferl-core-macos-aarch64",
            (Self::MacosX86_64, RuntimeProfile::Core) => "pocketpy-kipferl-core-macos-x86_64",
            (Self::LinuxX86_64, RuntimeProfile::Core) => "pocketpy-kipferl-core-linux-x86_64",
            (Self::LinuxAarch64, RuntimeProfile::Core) => "pocketpy-kipferl-core-linux-aarch64",
            (Self::MacosAarch64, RuntimeProfile::Full) => "pocketpy-kipferl-macos-aarch64",
            (Self::MacosX86_64, RuntimeProfile::Full) => "pocketpy-kipferl-macos-x86_64",
            (Self::LinuxX86_64, RuntimeProfile::Full) => "pocketpy-kipferl-linux-x86_64",
            (Self::LinuxAarch64, RuntimeProfile::Full) => "pocketpy-kipferl-linux-aarch64",
        }
    }

    const fn is_macos(self) -> bool {
        matches!(self, Self::MacosAarch64 | Self::MacosX86_64)
    }
}

pub fn execute(
    arguments: &[String],
    current_directory: &Path,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<u8> {
    build(arguments, current_directory, true, stdout, stderr)
}

/// Build without `reports_source` when the caller has already said what is
/// wrong with the source, as `kipferl release` does once for all platforms.
pub fn build(
    arguments: &[String],
    current_directory: &Path,
    reports_source: bool,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<u8> {
    let mut script = None;
    let mut assets = Vec::new();
    let mut output = None;
    let mut mode = Mode::Universal;
    let mut target = None;
    let mut full_runtime = false;
    let mut assume_yes = false;
    let mut arguments = arguments.iter();

    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "-o" | "--output" => {
                let value = match arguments::value(argument, "a file name", &mut arguments) {
                    Ok(value) => value,
                    Err(message) => return error(stderr, &format!(" {message}")),
                };
                output = Some(value);
            }
            "--asset" => {
                let value = match arguments::value(
                    argument,
                    "a project-relative file or directory",
                    &mut arguments,
                ) {
                    Ok(value) => value,
                    Err(message) => return error(stderr, &format!(" {message}")),
                };
                assets.push(PathBuf::from(value));
            }
            "-m" | "--mode" => {
                let value = match arguments::value(argument, "a mode", &mut arguments) {
                    Ok(value) => value,
                    Err(message) => return error(stderr, &format!(" {message}")),
                };
                mode = match value.as_str() {
                    "single" => Mode::Single,
                    "executable" => Mode::Executable,
                    "universal" => Mode::Universal,
                    unknown => {
                        return error(
                            stderr,
                            &format!(
                                " Unknown mode '{unknown}'. Use: single, executable, universal"
                            ),
                        );
                    }
                };
            }
            "-t" | "--target" => {
                let value = match arguments::value(argument, "a target", &mut arguments) {
                    Ok(value) => value,
                    Err(message) => return error(stderr, &format!(" {message}")),
                };
                let Some(parsed) = Target::parse(&value) else {
                    writeln!(stderr, "{RED}Error:{RESET}  Unknown target '{value}'")?;
                    write!(stderr, "\n{}", targets_text())?;
                    return Ok(1);
                };
                target = Some(parsed);
            }
            "--targets" => {
                write!(stdout, "{}", targets_text())?;
                return Ok(0);
            }
            "--full-runtime" => full_runtime = true,
            "-y" | "--yes" => assume_yes = true,
            "-h" | "--help" => {
                write!(stdout, "{}", help())?;
                return Ok(0);
            }
            option if option.starts_with('-') => {
                return error(stderr, &format!(" Unknown option '{option}'"));
            }
            value if script.is_none() => script = Some(value.to_owned()),
            value => {
                return error(
                    stderr,
                    &format!(" Unexpected argument '{value}'; specify one input script"),
                );
            }
        }
    }

    finish_build(
        BuildOptions {
            script,
            assets,
            output,
            mode,
            target,
            full_runtime,
            assume_yes,
            reports_source,
        },
        current_directory,
        stdout,
        stderr,
    )
}

struct BuildOptions {
    script: Option<String>,
    assets: Vec<PathBuf>,
    output: Option<String>,
    mode: Mode,
    target: Option<Target>,
    full_runtime: bool,
    assume_yes: bool,
    reports_source: bool,
}

fn finish_build(
    options: BuildOptions,
    current_directory: &Path,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<u8> {
    let BuildOptions {
        script,
        assets,
        output,
        mode,
        target,
        full_runtime,
        assume_yes,
        reports_source,
    } = options;
    let Some(script) = script else {
        writeln!(stderr, "{RED}Error:{RESET}  No input script specified")?;
        writeln!(
            stderr,
            "Usage: kipferl build <script.py> -o <output> [--mode <mode>] [--target <target>]"
        )?;
        return Ok(1);
    };
    let Some(output) = output else {
        return error(stderr, " No output path specified (-o)");
    };
    let build_target = match target {
        Some(target) => target,
        None => Target::host()?,
    };
    if full_runtime && mode != Mode::Universal {
        return error(stderr, " --full-runtime requires --mode universal");
    }
    let script_path = current_directory.join(&script);
    if !script_path.exists() {
        return error(stderr, &format!(" Script not found: {script}"));
    }
    let output_path = current_directory.join(&output);

    writeln!(stdout)?;
    writeln!(stdout, "{CYAN}{BOLD}Kipferl build{RESET}")?;
    writeln!(stdout, "{HEADER_LINE}")?;
    writeln!(stdout, "{DIM}  Input:  {RESET}{script}")?;
    writeln!(stdout, "{DIM}  Output: {RESET}{output}")?;
    writeln!(stdout, "{DIM}  Mode:   {RESET}{CYAN}{}{RESET}", mode.name())?;
    if mode == Mode::Universal {
        writeln!(
            stdout,
            "{DIM}  Target: {RESET}{CYAN}{}{RESET}{DIM} ({}){RESET}",
            build_target.name(),
            build_target.display_name()
        )?;
    }
    writeln!(stdout, "{HEADER_LINE}\n")?;

    let bundle = match bundle::build(&script_path, &assets) {
        Ok(bundle) => bundle,
        Err(build_error) => return error(stderr, &format!(" Build failed: {build_error}")),
    };
    if let Err(alias) = ensure_not_input(&output_path, &bundle.inputs) {
        return error(stderr, &format!(" Build failed: {alias}"));
    }
    writeln!(
        stdout,
        "{GREEN}✓{RESET} Bundled {} Python modules and {} assets",
        bundle.module_count, bundle.asset_count
    )?;
    if reports_source {
        report_left_out(&bundle.left_out, stdout, stderr)?;
        report_syntax_warnings(&bundle.syntax_warnings, stderr)?;
        report_finalizers(&bundle.finalizers, stderr)?;
    }
    if let Some(warning) = &bundle.preflight_warning {
        writeln!(
            stderr,
            "{YELLOW}Warning:{RESET} Could not run build-time syntax check ({warning}; check that the cache or temporary directory is writable and executable (not mounted noexec))."
        )?;
    }
    if bundle.has_dependencies && (mode != Mode::Universal || build_target != Target::host()?) {
        writeln!(
            stdout,
            "Dependency compatibility was checked with the embedded {} runtime. Test this artifact on its destination runtime before distributing it.",
            run_command::embedded_runtime_target()
        )?;
    }
    let result = match mode {
        Mode::Single => build_single(&bundle, &output_path, stdout),
        Mode::Executable => build_executable(&bundle, &output_path, &output, stdout),
        Mode::Universal => build_universal(
            &bundle,
            &output_path,
            &output,
            build_target,
            full_runtime,
            assume_yes,
            current_directory,
            stdout,
            stderr,
        ),
    };
    match result {
        Ok(()) => Ok(0),
        Err(build_error) => {
            writeln!(stderr, "{RED}Error:{RESET}  Build failed: {build_error}")?;
            Ok(1)
        }
    }
}

/// How many missing modules a build names.
const NAMED: usize = 5;

/// Say which imports find no module in the finished program.
pub fn report_left_out(
    left_out: &[bundle::LeftOut],
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<()> {
    let (optional, needed): (Vec<_>, Vec<_>) =
        left_out.iter().partition(|import| import.is_optional);
    let list = |imports: &[&bundle::LeftOut], separator: &str| {
        // A module is often imported in many places. The first one is enough.
        let mut names = BTreeSet::new();
        let mut list: Vec<_> = imports
            .iter()
            .filter(|import| names.insert(&import.name))
            .map(|import| format!("{} ({})", import.name, import.place))
            .collect();
        if list.len() > NAMED {
            let more = list.split_off(NAMED).len();
            list.push(format!("and {more} more"));
        }
        list.join(separator)
    };
    if !optional.is_empty() {
        writeln!(
            stdout,
            "Left out optional modules that are missing here: {}",
            list(&optional, ", ")
        )?;
    }
    if !needed.is_empty() {
        writeln!(
            stderr,
            "{YELLOW}Warning:{RESET} a module is missing. The app fails if it gets to this import:\n  {}\n  Use 'kipferl add <distribution>' for a PyPI package, or catch ImportError around the import.",
            list(&needed, "\n  ")
        )?;
    }
    Ok(())
}

/// Show the warnings of the compiler as Python shows them.
pub fn report_syntax_warnings(
    warnings: &[bundle::SyntaxWarning],
    stderr: &mut dyn Write,
) -> io::Result<()> {
    for warning in warnings {
        writeln!(
            stderr,
            "{}: SyntaxWarning: {}\n  {}",
            warning.place, warning.message, warning.code
        )?;
    }
    Ok(())
}

/// Name all of them: each one is something that the app leaves behind.
pub fn report_finalizers(places: &[String], stderr: &mut dyn Write) -> io::Result<()> {
    if places.is_empty() {
        return Ok(());
    }
    writeln!(
        stderr,
        "{YELLOW}Warning:{RESET} Kipferl never calls __del__, so this clean-up does not happen in the app:\n  {}\n  {}",
        places.join("\n  "),
        crate::check::CLEAN_UP
    )
}

fn error(stderr: &mut dyn Write, message: &str) -> io::Result<u8> {
    writeln!(stderr, "{RED}Error:{RESET} {message}")?;
    Ok(1)
}

fn targets_text() -> String {
    format!(
        "Available targets:\n  macos-aarch64  {DIM}(macOS Apple Silicon){RESET}\n  macos-x86_64   {DIM}(macOS Intel){RESET}\n  linux-x86_64   {DIM}(Linux x86_64){RESET}\n  linux-aarch64  {DIM}(Linux ARM64){RESET}\n"
    )
}

pub fn help() -> String {
    format!(
        "{BOLD}Kipferl build{RESET} - Build standalone binaries from Python scripts\n\n{DIM}USAGE:{RESET}\n    kipferl build <script.py> -o <output> [OPTIONS]\n\n{DIM}OPTIONS:{RESET}\n    -o, --output <path>    Output file path (required)\n    -m, --mode <mode>      Build mode: universal, executable, single\n                           (default: universal)\n    -t, --target <target>  Target platform for cross-compilation\n                           (default: current platform)\n    --full-runtime         Disable tree shaking for universal builds\n    -y, --yes              Download missing target components without asking\n    --asset <path>         Bundle a project-relative file/directory (repeatable)\n    --targets              List available targets\n    -h, --help             Show this help\n\n{DIM}TARGETS:{RESET}\n    macos-aarch64          macOS on Apple Silicon\n    macos-x86_64           macOS on Intel\n    linux-x86_64           Linux on x86_64\n    linux-aarch64          Linux on ARM64\n\n{DIM}MODES:{RESET}\n    universal              Tree-shaken standalone binary, no dependencies\n    executable             Shell wrapper (requires pocketpy-kipferl)\n    single                 Transformed .py file (requires pocketpy-kipferl)\n\n{DIM}EXAMPLES:{RESET}\n    kipferl build app.py -o app\n    kipferl build app.py -o app-linux --target linux-x86_64\n    kipferl build app.py -o app-full --full-runtime\n    kipferl build app.py -o dist/app.py --mode single\n"
    )
}

fn build_single(bundle: &bundle::Bundle, output: &Path, stdout: &mut dyn Write) -> io::Result<()> {
    let transformed = &bundle.python;
    write_executable(output, &[transformed], &bundle.inputs)?;
    writeln!(
        stdout,
        "{GREEN}✓{RESET} Transformed Python code {DIM}({} bytes){RESET}",
        transformed.len()
    )?;
    writeln!(
        stdout,
        "\n{DIM}Note: Requires pocketpy-kipferl with native modules{RESET}"
    )
}

fn build_executable(
    bundle: &bundle::Bundle,
    output_path: &Path,
    output_display: &str,
    stdout: &mut dyn Write,
) -> io::Result<()> {
    let encoded = base64_encode(&bundle.python);
    let wrapper = format!(
        "#!/bin/bash\n# Built with Kipferl - https://github.com/niklas-heer/kipferl\n# Requires pocketpy-kipferl with native modules\n\nPOCKETPY=\"pocketpy-kipferl\"\nif ! command -v \"$POCKETPY\" &> /dev/null; then\n    POCKETPY=\"pocketpy\"\n    if ! command -v \"$POCKETPY\" &> /dev/null; then\n        echo \"Error: pocketpy not found\" >&2\n        exit 1\n    fi\nfi\necho \"{encoded}\" | base64 -d | \"$POCKETPY\" /dev/stdin \"$@\"\n"
    );
    write_executable(output_path, &[wrapper.as_bytes()], &bundle.inputs)?;

    writeln!(
        stdout,
        "{GREEN}✓{RESET} Created shell wrapper {DIM}({} bytes){RESET}",
        wrapper.len()
    )?;
    writeln!(stdout, "\n{HEADER_LINE}")?;
    writeln!(stdout, "{GREEN}{BOLD}✓ Built successfully!{RESET}")?;
    write_run_hint(stdout, output_display, false)
}

#[expect(
    clippy::too_many_arguments,
    reason = "The final universal-build boundary receives the explicit target/profile, destinations, and separate diagnostic writers without hiding them in global state"
)]
fn build_universal(
    bundle: &bundle::Bundle,
    output_path: &Path,
    output_display: &str,
    target: Target,
    force_full_runtime: bool,
    assume_yes: bool,
    current_directory: &Path,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<()> {
    let forced_analysis;
    let analysis = if force_full_runtime {
        forced_analysis = tree_shake::Analysis::forced_full();
        &forced_analysis
    } else {
        &bundle.analysis
    };
    let runtime = runtime_for(
        target,
        analysis.profile,
        assume_yes,
        current_directory,
        stdout,
        stderr,
    )?;

    writeln!(
        stdout,
        "{GREEN}✓{RESET} Runtime profile {BOLD}{}{RESET}{DIM} ({}){RESET}",
        analysis.profile.name(),
        if analysis.profile == RuntimeProfile::Core {
            "tree-shaken"
        } else {
            "all built-in modules"
        }
    )?;
    for reason in &analysis.reasons {
        writeln!(stdout, "{DIM}  Full runtime: {reason}{RESET}")?;
    }
    writeln!(
        stdout,
        "{GREEN}✓{RESET} Using {BOLD}pocketpy-kipferl{RESET}{DIM} for {} ({} KB){RESET}",
        target.name(),
        runtime.len() / 1024
    )?;

    let payload = maybe_precompile_v2_payload(
        &bundle.v2_payload,
        runtime.as_ref(),
        analysis.profile,
        current_directory,
        stderr,
    )?;
    let encoded_payload = payload
        .encode()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

    let total_size = if target.is_macos() {
        write_v2_macos_executable(
            output_path,
            runtime.as_ref(),
            &encoded_payload,
            &bundle.inputs,
        )?
    } else {
        write_v2_elf_executable(
            output_path,
            runtime.as_ref(),
            &encoded_payload,
            &bundle.inputs,
        )?
    };

    let total_kb = total_size / 1024;
    writeln!(
        stdout,
        "{GREEN}✓{RESET} Wrote self-executing v2 binary {DIM}({total_kb} KB){RESET}"
    )?;
    writeln!(stdout, "\n{HEADER_LINE}")?;
    writeln!(stdout, "{GREEN}{BOLD}✓ Built successfully!{RESET}")?;
    writeln!(stdout, "{DIM}  Output:  {RESET}{output_display}")?;
    writeln!(stdout, "{DIM}  Target:  {RESET}{}", target.display_name())?;
    writeln!(
        stdout,
        "{DIM}  Size:    {RESET}{total_kb} KB {DIM}(standalone, no dependencies){RESET}"
    )?;
    write_run_hint(stdout, output_display, true)
}

fn seal_runtime_for_app(runtime: &[u8]) -> io::Result<Vec<u8>> {
    let mut sealed = runtime.to_vec();
    let patched = kipferl_format::seal_v2_app_marker(&mut sealed)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    if !patched && find_runtime_bytecode_fingerprint(runtime).is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "runtime binary is missing the Kipferl v2 app-mode marker",
        ));
    }
    Ok(sealed)
}

fn write_v2_macos_executable(
    output_path: &Path,
    runtime: &[u8],
    encoded_payload: &[u8],
    inputs: &[PathBuf],
) -> io::Result<usize> {
    let sealed_runtime = seal_runtime_for_app(runtime)?;
    let identifier = output_path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("kipferl-app");
    let signed = macho::inject_and_sign(&sealed_runtime, encoded_payload, identifier, |chunk| {
        Sha256::digest(chunk).into()
    })
    .map_err(|error| match error {
        macho::MachoError::InsufficientHeaderPadding { available, needed } => io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "macOS runtime binary lacks a __KIPFERL,__payload section and has only \
                 {available} bytes of Mach-O header padding (needs {needed}); rebuild \
                 the macOS runtime with Kipferl 0.10 (-Wl,-headerpad,0x100) before packaging"
            ),
        ),
        other => io::Error::new(io::ErrorKind::InvalidData, other),
    })?;
    write_executable(output_path, &[&signed], inputs)?;
    Ok(signed.len())
}

fn write_v2_elf_executable(
    output_path: &Path,
    runtime: &[u8],
    encoded_payload: &[u8],
    inputs: &[PathBuf],
) -> io::Result<usize> {
    let sealed_runtime = seal_runtime_for_app(runtime)?;
    let size = |length| {
        u64::try_from(length).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "component size exceeds the executable format limit",
            )
        })
    };
    let trailer = V2Trailer {
        payload_offset: size(sealed_runtime.len())?,
        payload_size: size(encoded_payload.len())?,
    }
    .encode();
    write_executable(
        output_path,
        &[&sealed_runtime, encoded_payload, &trailer],
        inputs,
    )?;
    [sealed_runtime.len(), encoded_payload.len(), trailer.len()]
        .into_iter()
        .try_fold(0_usize, |total, part| {
            total
                .checked_add(part)
                .ok_or_else(|| io::Error::other("executable size exceeds platform limits"))
        })
}

fn write_run_hint(stdout: &mut dyn Write, output: &str, leading_blank: bool) -> io::Result<()> {
    if leading_blank {
        writeln!(stdout)?;
    }
    if Path::new(output).is_absolute() {
        writeln!(stdout, "{DIM}  Run with: {RESET}{output}\n")
    } else {
        writeln!(stdout, "{DIM}  Run with: {RESET}./{output}\n")
    }
}

#[derive(Debug)]
enum PrecompileError {
    NoTargetFingerprint,
    NoMatchingHostRuntime,
    Io(io::Error),
    CompileFailed(String),
}

struct EmbeddedHostRuntime<'a> {
    bytes: &'a [u8],
    cache_dir_name: String,
    binary_name: &'static str,
}

struct EphemeralDirGuard {
    directory: Option<PathBuf>,
    ephemeral_parent: Option<PathBuf>,
}

impl Drop for EphemeralDirGuard {
    fn drop(&mut self) {
        if let Some(directory) = self.directory.take() {
            let _ = fs::remove_dir_all(directory);
        }
        if let Some(parent) = self.ephemeral_parent.take() {
            let _ = fs::remove_dir(parent);
        }
    }
}

/// Precompile `payload`'s entry script and bundled modules when a runnable host
/// runtime binary matches the exact `KPFRLBC1` bytecode fingerprint of
/// `target_runtime`. Warns and falls back cleanly to source-only execution when
/// compilation is unavailable.
fn maybe_precompile_v2_payload(
    payload: &V2Payload,
    target_runtime: &[u8],
    profile: RuntimeProfile,
    current_directory: &Path,
    stderr: &mut dyn Write,
) -> io::Result<V2Payload> {
    let Some(target_fp) = find_runtime_bytecode_fingerprint(target_runtime) else {
        return Ok(payload.clone());
    };
    let embedded = matching_embedded_host_runtimes(&target_fp);
    let cache_environment = kipferl_loader::CacheEnvironment::from_process();
    match precompile_v2_payload_with_embedded(
        payload,
        target_runtime,
        profile,
        current_directory,
        SOURCE_TREE_COMPONENTS,
        &cache_environment,
        &embedded,
    ) {
        Ok(compiled) => Ok(compiled),
        Err(error) => {
            warn_precompile_skipped(stderr, &error)?;
            Ok(payload.clone())
        }
    }
}

fn matching_embedded_host_runtimes(target_fp: &[u8; 32]) -> Vec<EmbeddedHostRuntime<'static>> {
    let mut runtimes = Vec::new();
    if let Ok(full) = run_command::embedded_runtime()
        && !full.is_empty()
        && find_runtime_bytecode_fingerprint(full) == Some(*target_fp)
    {
        runtimes.push(EmbeddedHostRuntime {
            bytes: full,
            cache_dir_name: format!("kipferl-run-{:016x}", embedded_runtime::full_key()),
            binary_name: "pocketpy-kipferl",
        });
        return runtimes;
    }
    if let Ok(core) = embedded_runtime::core()
        && !core.is_empty()
        && find_runtime_bytecode_fingerprint(core) == Some(*target_fp)
    {
        runtimes.push(EmbeddedHostRuntime {
            bytes: core,
            cache_dir_name: format!("kipferl-build-{:016x}", run_command::stable_hash(core)),
            binary_name: "pocketpy-kipferl-core",
        });
    }
    runtimes
}

fn precompile_v2_payload_with_embedded(
    payload: &V2Payload,
    target_runtime: &[u8],
    profile: RuntimeProfile,
    current_directory: &Path,
    allow_source_tree: bool,
    cache_environment: &kipferl_loader::CacheEnvironment,
    embedded_runtimes: &[EmbeddedHostRuntime<'_>],
) -> Result<V2Payload, PrecompileError> {
    let Some(target_fp) = find_runtime_bytecode_fingerprint(target_runtime) else {
        return Err(PrecompileError::NoTargetFingerprint);
    };
    let mut last_error: Option<PrecompileError> = None;

    for (candidate, bytes) in
        override_host_runtime_candidates(&target_fp, profile, current_directory, allow_source_tree)
    {
        match compile_v2_payload_with_binary(&candidate, payload, &target_fp) {
            Ok(compiled) => return Ok(compiled),
            Err(error @ PrecompileError::CompileFailed(_)) => return Err(error),
            Err(PrecompileError::Io(error))
                if error.kind() == io::ErrorKind::PermissionDenied
                    && fs::metadata(&candidate)
                        .is_ok_and(|meta| (meta.permissions().mode() & 0o100) == 0) =>
            {
                let staged = EmbeddedHostRuntime {
                    bytes: &bytes,
                    cache_dir_name: format!(
                        "kipferl-build-{:016x}",
                        run_command::stable_hash(&bytes)
                    ),
                    binary_name: "pocketpy-kipferl",
                };
                match compile_with_staged_runtime(cache_environment, &staged, payload, &target_fp) {
                    Ok(compiled) => return Ok(compiled),
                    Err(error @ PrecompileError::CompileFailed(_)) => return Err(error),
                    Err(error) => last_error = Some(error),
                }
            }
            Err(error) => last_error = Some(error),
        }
    }

    let mut matched_embedded = false;
    for embedded in embedded_runtimes {
        if find_runtime_bytecode_fingerprint(embedded.bytes) != Some(target_fp) {
            continue;
        }
        matched_embedded = true;
        match compile_with_staged_runtime(cache_environment, embedded, payload, &target_fp) {
            Ok(compiled) => return Ok(compiled),
            Err(error @ PrecompileError::CompileFailed(_)) => return Err(error),
            Err(error) => last_error = Some(error),
        }
    }

    // Only consult cached runtimes under HOME when the embedded host runtime
    // itself did not match `target_fp`, so builds with the CLI's own runtimes
    // stay bit-for-bit independent of what is in `~/.kipferl/runtimes`.
    if !matched_embedded {
        for (candidate, _) in cached_host_runtime_candidates(&target_fp, profile) {
            match compile_v2_payload_with_binary(&candidate, payload, &target_fp) {
                Ok(compiled) => return Ok(compiled),
                Err(error @ PrecompileError::CompileFailed(_)) => return Err(error),
                Err(error) => last_error = Some(error),
            }
        }
    }

    Err(last_error.unwrap_or(PrecompileError::NoMatchingHostRuntime))
}

fn override_host_runtime_candidates(
    target_fp: &[u8; 32],
    profile: RuntimeProfile,
    current_directory: &Path,
    allow_source_tree: bool,
) -> Vec<(PathBuf, Vec<u8>)> {
    let Ok(host) = Target::host() else {
        return Vec::new();
    };
    let primary_name = host.runtime_filename(profile);
    let fallback_profile = match profile {
        RuntimeProfile::Core => RuntimeProfile::Full,
        RuntimeProfile::Full => RuntimeProfile::Core,
    };
    let fallback_name = host.runtime_filename(fallback_profile);

    let mut candidates = Vec::new();
    if let Some(directory) = env::var_os("KIPFERL_RUNTIME_DIR").filter(|dir| !dir.is_empty()) {
        let dir = PathBuf::from(directory);
        candidates.push(dir.join(primary_name));
        candidates.push(dir.join(fallback_name));
        candidates.push(dir.join("pocketpy-kipferl"));
    }
    for name in [primary_name, fallback_name] {
        if let Some(source_path) = source_tree_component(name, current_directory, allow_source_tree)
        {
            candidates.push(source_path);
        }
    }
    filter_matching_fingerprint_paths(candidates, target_fp)
}

fn cached_host_runtime_candidates(
    target_fp: &[u8; 32],
    profile: RuntimeProfile,
) -> Vec<(PathBuf, Vec<u8>)> {
    let Ok(host) = Target::host() else {
        return Vec::new();
    };
    let cache_dir = runtime_cache_directory();
    let expected_uid = kipferl_loader::cache_dir::effective_user();
    if validate_runtime_cache_directory(&cache_dir, expected_uid).is_err() {
        return Vec::new();
    }
    let primary_name = host.runtime_filename(profile);
    let fallback_profile = match profile {
        RuntimeProfile::Core => RuntimeProfile::Full,
        RuntimeProfile::Full => RuntimeProfile::Core,
    };
    let fallback_name = host.runtime_filename(fallback_profile);
    let candidates = [primary_name, fallback_name]
        .into_iter()
        .map(|name| cache_dir.join(name))
        .filter(|path| is_owned_regular_file(path, expected_uid).unwrap_or(false))
        .collect();
    filter_matching_fingerprint_paths(candidates, target_fp)
}

fn filter_matching_fingerprint_paths(
    candidates: Vec<PathBuf>,
    target_fp: &[u8; 32],
) -> Vec<(PathBuf, Vec<u8>)> {
    let mut matching = Vec::new();
    for candidate in candidates {
        if !candidate.is_file() {
            continue;
        }
        let Ok(bytes) = fs::read(&candidate) else {
            continue;
        };
        if find_runtime_bytecode_fingerprint(&bytes) == Some(*target_fp) {
            matching.push((candidate, bytes));
        }
    }
    matching
}

fn compile_with_staged_runtime(
    environment: &kipferl_loader::CacheEnvironment,
    runtime: &EmbeddedHostRuntime<'_>,
    payload: &V2Payload,
    target_fp: &[u8; 32],
) -> Result<V2Payload, PrecompileError> {
    let mut non_io_error: Option<PrecompileError> = None;
    let outcome = environment.with_parent(|parent| {
        let expected_dir = parent.join(&runtime.cache_dir_name);
        let directory = environment.private_directory(parent, &runtime.cache_dir_name)?;
        let ephemeral_parent = parent
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("kipferl-private-"));
        let _cleanup = EphemeralDirGuard {
            directory: (directory != expected_dir || ephemeral_parent).then(|| directory.clone()),
            ephemeral_parent: ephemeral_parent.then(|| parent.to_path_buf()),
        };
        let binary_path = directory.join(runtime.binary_name);
        run_command::prepare_cached_file(&binary_path, runtime.bytes, 0o755)?;
        match compile_v2_payload_with_binary(&binary_path, payload, target_fp) {
            Ok(compiled) => Ok(Some(compiled)),
            // Return I/O failures (such as EACCES on a noexec mount) to
            // `with_parent` so it can fall back to the next cache location.
            Err(PrecompileError::Io(error)) => Err(error),
            Err(other) => {
                non_io_error = Some(other);
                Ok(None)
            }
        }
    });
    match outcome {
        Ok(Some(compiled)) => Ok(compiled),
        Ok(None) => Err(non_io_error.unwrap_or(PrecompileError::NoMatchingHostRuntime)),
        Err(error) => Err(PrecompileError::Io(error)),
    }
}

fn compile_v2_payload_with_binary(
    compiler_bin: &Path,
    payload: &V2Payload,
    target_fp: &[u8; 32],
) -> Result<V2Payload, PrecompileError> {
    let entry_bc = emit_bytecode_with_runtime(
        compiler_bin,
        target_fp,
        &payload.entry_filename,
        &payload.entry_source,
    )?;
    // Preserve exact positional correspondence with `payload.modules`;
    // left-out optional modules share `__kipferl_bundle_runtime.py` as their
    // filename and are identified by module name at runtime.
    let mut module_bytecodes = Vec::with_capacity(payload.modules.len());
    for module in &payload.modules {
        let bc = match emit_bytecode_with_runtime(
            compiler_bin,
            target_fp,
            &module.filename,
            &module.source,
        ) {
            Ok(bytes) => bytes,
            Err(PrecompileError::Io(error)) => return Err(PrecompileError::Io(error)),
            Err(_) => Vec::new(),
        };
        module_bytecodes.push(bc);
    }
    let mut result = payload.clone();
    result.bytecode = Some(V2Bytecode {
        runtime_fingerprint: *target_fp,
        entry: entry_bc,
        modules: module_bytecodes,
    });
    Ok(result)
}

fn emit_bytecode_with_runtime(
    runtime_binary: &Path,
    expected_fp: &[u8; 32],
    filename: &str,
    source: &str,
) -> Result<Vec<u8>, PrecompileError> {
    let mut child = Command::new(runtime_binary)
        .args(["--emit-bytecode", filename])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(PrecompileError::Io)?;
    if let Some(mut stdin) = child.stdin.take()
        && let Err(error) = stdin.write_all(source.as_bytes())
        && error.kind() != io::ErrorKind::BrokenPipe
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(PrecompileError::Io(error));
    }
    let output = child.wait_with_output().map_err(PrecompileError::Io)?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let message = if detail.is_empty() {
            format!("compiler exited with {}", output.status)
        } else {
            detail
        };
        return Err(PrecompileError::CompileFailed(message));
    }
    let Some((fp, bytecode)) = output.stdout.split_at_checked(32) else {
        return Err(PrecompileError::CompileFailed(
            "compiler returned truncated bytecode".to_owned(),
        ));
    };
    if fp != expected_fp {
        return Err(PrecompileError::NoMatchingHostRuntime);
    }
    if bytecode.is_empty() {
        return Err(PrecompileError::CompileFailed(
            "compiler returned empty bytecode".to_owned(),
        ));
    }
    Ok(bytecode.to_vec())
}

fn warn_precompile_skipped(stderr: &mut dyn Write, error: &PrecompileError) -> io::Result<()> {
    match error {
        PrecompileError::NoTargetFingerprint => Ok(()),
        PrecompileError::NoMatchingHostRuntime => writeln!(
            stderr,
            "{YELLOW}Warning:{RESET} Could not precompile bytecode: no host runtime matches the target runtime's bytecode fingerprint; the binary will compile Python source at startup."
        ),
        PrecompileError::Io(io_error) => {
            let hint = if io_error.kind() == io::ErrorKind::PermissionDenied {
                "; check that the cache or temporary directory is writable and executable (not mounted noexec)"
            } else {
                ""
            };
            writeln!(
                stderr,
                "{YELLOW}Warning:{RESET} Could not precompile bytecode ({io_error}{hint}); the binary will compile Python source at startup."
            )
        }
        PrecompileError::CompileFailed(detail) => writeln!(
            stderr,
            "{YELLOW}Warning:{RESET} Could not precompile bytecode ({detail}); the binary will compile Python source at startup."
        ),
    }
}

fn runtime_for(
    target: Target,
    profile: RuntimeProfile,
    assume_yes: bool,
    current_directory: &Path,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<Cow<'static, [u8]>> {
    component_for(
        target,
        target.runtime_filename(profile),
        match profile {
            RuntimeProfile::Core => embedded_runtime::core()?,
            RuntimeProfile::Full => run_command::embedded_runtime()?,
        },
        match profile {
            RuntimeProfile::Core => "tree-shaken PocketPy runtime",
            RuntimeProfile::Full => "full PocketPy runtime",
        },
        match profile {
            RuntimeProfile::Core => "~1-2MB",
            RuntimeProfile::Full => "~5MB",
        },
        assume_yes,
        current_directory,
        stdout,
        stderr,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "Component selection receives immutable build context and separate output writers; keeping these explicit avoids mutable shared download state"
)]
fn component_for(
    target: Target,
    filename: &'static str,
    embedded: &'static [u8],
    description: &str,
    download_size: &str,
    assume_yes: bool,
    current_directory: &Path,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<Cow<'static, [u8]>> {
    if let Some(directory) = env::var_os("KIPFERL_RUNTIME_DIR") {
        let component = PathBuf::from(directory).join(filename);
        if component.is_file() {
            return fs::read(&component).map(Cow::Owned).map_err(at(&component));
        }
    }

    if target == Target::host()? {
        if embedded.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("no embedded {description} for this target"),
            ));
        }
        return Ok(Cow::Borrowed(embedded));
    }

    if let Some(source_path) =
        source_tree_component(filename, current_directory, SOURCE_TREE_COMPONENTS)
    {
        return fs::read(&source_path)
            .map(Cow::Owned)
            .map_err(at(&source_path));
    }

    let cache_directory = runtime_cache_directory();
    let expected_uid = kipferl_loader::cache_dir::effective_user();
    let component_path = cache_directory.join(filename);
    let version_path = cache_directory.join(format!("{filename}.version"));
    if cache_directory.exists() {
        validate_runtime_cache_directory(&cache_directory, expected_uid)?;
    }
    if is_owned_regular_file(&component_path, expected_uid)?
        && is_owned_regular_file(&version_path, expected_uid)?
        && fs::read_to_string(&version_path).is_ok_and(|cached| cached.trim() == crate::version())
    {
        return fs::read(&component_path)
            .map(Cow::Owned)
            .map_err(at(&component_path));
    }

    download_component(
        target,
        filename,
        description,
        download_size,
        assume_yes,
        &cache_directory,
        &component_path,
        &version_path,
        stdout,
        stderr,
    )
    .map(Cow::Owned)
}

fn source_tree_component(
    filename: &str,
    current_directory: &Path,
    allowed: bool,
) -> Option<PathBuf> {
    if !allowed {
        return None;
    }
    [
        current_directory.join("crates/kipferl-cli/assets"),
        Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"),
    ]
    .into_iter()
    .map(|directory| directory.join(filename))
    .find(|path| path.is_file())
}

fn runtime_cache_directory() -> PathBuf {
    if let Some(directory) = env::var_os("KIPFERL_RUNTIME_CACHE_DIR") {
        return PathBuf::from(directory);
    }
    env::var_os("HOME").map_or_else(
        || {
            env::temp_dir().join(format!(
                "kipferl-runtimes-{}",
                kipferl_loader::cache_dir::effective_user()
            ))
        },
        |home_directory| PathBuf::from(home_directory).join(".kipferl/runtimes"),
    )
}

fn validate_runtime_cache_directory(directory: &Path, expected_uid: u32) -> io::Result<()> {
    let metadata = fs::symlink_metadata(directory).map_err(at(directory))?;
    if !metadata.file_type().is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "refusing runtime cache '{}': path is not a real directory",
                directory.display()
            ),
        ));
    }
    if metadata.uid() != expected_uid {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "refusing runtime cache '{}': directory is owned by uid {}, expected {expected_uid}",
                directory.display(),
                metadata.uid()
            ),
        ));
    }
    if (metadata.mode() & 0o022) != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "refusing runtime cache '{}': directory is writable by group or others",
                directory.display()
            ),
        ));
    }
    Ok(())
}

fn is_owned_regular_file(path: &Path, expected_uid: u32) -> io::Result<bool> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if !metadata.file_type().is_file()
        || metadata.uid() != expected_uid
        || (metadata.mode() & 0o022) != 0
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "refusing untrusted cached runtime file '{}'",
                path.display()
            ),
        ));
    }
    Ok(true)
}

#[expect(
    clippy::too_many_arguments,
    reason = "The download boundary receives the exact component/version/cache destinations and diagnostic writers so each filesystem write remains reviewable"
)]
fn download_component(
    target: Target,
    filename: &str,
    description: &str,
    download_size: &str,
    assume_yes: bool,
    cache_directory: &Path,
    component_path: &Path,
    version_path: &Path,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<Vec<u8>> {
    let url = format!(
        "https://github.com/niklas-heer/kipferl/releases/download/v{}/{filename}",
        crate::version()
    );
    let checksum_url = format!("{url}.sha256");

    writeln!(
        stdout,
        "{YELLOW}?{RESET} {description} for {BOLD}{}{RESET} not found locally.",
        target.name()
    )?;
    let terminal = io::stdin().is_terminal();
    let consent = confirm_download(
        assume_yes,
        terminal.then(|| io::stdin().lock()),
        download_size,
        stdout,
    )?;
    if consent != Consent::Granted {
        writeln!(stdout, "\n{DIM}To download manually:{RESET}")?;
        writeln!(stdout, "  mkdir -p {}", cache_directory.display())?;
        writeln!(stdout, "  curl -L {url} -o {}", component_path.display())?;
        writeln!(
            stdout,
            "  echo '{}' > {}\n",
            crate::version(),
            version_path.display()
        )?;
        let reason = if consent == Consent::Declined {
            "download declined"
        } else {
            "needs a download, which cannot be confirmed without a terminal; re-run with --yes to allow it"
        };
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("{description} {reason}"),
        ));
    }

    ensure_private_directory(cache_directory)?;
    let checksum_output = Command::new("curl")
        .args(["-fsSL", &checksum_url])
        .output()
        .map_err(|failure| {
            io::Error::new(failure.kind(), format!("failed to run curl: {failure}"))
        })?;
    if !checksum_output.status.success() {
        writeln!(
            stderr,
            "{RED}Error:{RESET}  Failed to fetch {description} checksum"
        )?;
        return Err(io::Error::other("checksum download failed"));
    }
    let expected = parse_sha256(&checksum_output.stdout)?;
    let temporary_path = component_path.with_extension(format!("download.{}", std::process::id()));
    let status = Command::new("curl")
        .args(["-fSL", "--progress-bar", "-o"])
        .arg(&temporary_path)
        .arg(&url)
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()?;
    if !status.success() {
        let _ = fs::remove_file(&temporary_path);
        return Err(io::Error::other(format!("{description} download failed")));
    }

    let downloaded = fs::read(&temporary_path).map_err(at(&temporary_path))?;
    let actual: [u8; 32] = Sha256::digest(&downloaded).into();
    if actual != expected {
        let _ = fs::remove_file(&temporary_path);
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("checksum mismatch for {filename}"),
        ));
    }
    fs::set_permissions(&temporary_path, fs::Permissions::from_mode(0o755))
        .map_err(at(&temporary_path))?;
    fs::rename(&temporary_path, component_path).map_err(at(component_path))?;
    fs::write(version_path, format!("{}\n", crate::version())).map_err(at(version_path))?;
    Ok(downloaded)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Consent {
    Granted,
    Declined,
    Unavailable,
}

// Downloading executable components needs `--yes` or an answer typed at a
// terminal. `terminal` is absent when standard input is not one. An answer that
// never arrives, because input ended, is a refusal.
fn confirm_download(
    assume_yes: bool,
    terminal: Option<impl BufRead>,
    download_size: &str,
    stdout: &mut dyn Write,
) -> io::Result<Consent> {
    let version = crate::version();
    if assume_yes {
        writeln!(
            stdout,
            "  Downloading version {BOLD}{version}{RESET} from GitHub {DIM}({download_size}){RESET}"
        )?;
        return Ok(Consent::Granted);
    }
    let Some(mut terminal) = terminal else {
        return Ok(Consent::Unavailable);
    };
    write!(
        stdout,
        "  Download version {BOLD}{version}{RESET} from GitHub? {DIM}({download_size}){RESET} [Y/n] "
    )?;
    stdout.flush()?;
    let mut answer = String::new();
    if terminal.read_line(&mut answer)? == 0
        || matches!(answer.trim().chars().next(), Some('n' | 'N'))
    {
        return Ok(Consent::Declined);
    }
    Ok(Consent::Granted)
}

fn parse_sha256(output: &[u8]) -> io::Result<[u8; 32]> {
    let output = std::str::from_utf8(output)
        .map_err(|invalid| io::Error::new(io::ErrorKind::InvalidData, invalid))?;
    let token = output
        .split_whitespace()
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "empty checksum response"))?;
    if token.len() != 64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid SHA-256 length",
        ));
    }
    let mut digest = [0_u8; 32];
    for (byte, pair) in digest.iter_mut().zip(token.as_bytes().chunks_exact(2)) {
        let [high, low] = pair else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid SHA-256 length",
            ));
        };
        let decode = |digit: u8| match digit {
            b'0'..=b'9' => Ok(digit.saturating_sub(b'0')),
            b'a'..=b'f' => Ok(digit.saturating_sub(b'a').saturating_add(10)),
            b'A'..=b'F' => Ok(digit.saturating_sub(b'A').saturating_add(10)),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SHA-256 must contain only ASCII hexadecimal digits",
            )),
        };
        *byte = (decode(*high)? << 4) | decode(*low)?;
    }
    Ok(digest)
}

fn ensure_private_directory(directory: &Path) -> io::Result<()> {
    let expected_uid = kipferl_loader::cache_dir::effective_user();
    if let Some(parent) = directory.parent() {
        fs::create_dir_all(parent).map_err(at(parent))?;
    }
    let mut builder = DirBuilder::new();
    builder.mode(0o700);
    match builder.create(directory) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(at(directory)(error)),
    }
    validate_runtime_cache_directory(directory, expected_uid)?;
    fs::set_permissions(directory, fs::Permissions::from_mode(0o700)).map_err(at(directory))
}

// The artifact is staged beside `path` and renamed over it, so an interrupted
// build leaves any previous artifact intact.
fn write_executable(path: &Path, pieces: &[&[u8]], inputs: &[PathBuf]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(at(parent))?;
    }
    // Check again: creating the parent can make a path containing `..` resolve.
    ensure_not_input(path, inputs)?;
    run_command::write_atomically(path, pieces, 0o755)
}

// Refuse an output that names a file the bundle was built from, whether by the
// same path, a symbolic link or a hard link.
fn ensure_not_input(output: &Path, inputs: &[PathBuf]) -> io::Result<()> {
    let existing = match fs::metadata(output) {
        Ok(existing) => existing,
        Err(failure) if failure.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(failure) => return Err(at(output)(failure)),
    };
    let canonical = output.canonicalize().map_err(at(output))?;
    for input in inputs {
        let metadata = fs::metadata(input).map_err(at(input))?;
        if (metadata.dev(), metadata.ino()) == (existing.dev(), existing.ino())
            || input.canonicalize().map_err(at(input))? == canonical
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "output '{}' would overwrite the build input '{}'; choose a different -o path",
                    output.display(),
                    input.display()
                ),
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{
        Consent, Target, base64_encode, confirm_download, parse_sha256, source_tree_component,
    };

    #[test]
    fn downloads_only_with_a_flag_or_an_answer_from_a_terminal() {
        let ask = |assume_yes, terminal: Option<&[u8]>| {
            let mut output = Vec::new();
            let consent = confirm_download(assume_yes, terminal, "~1MB", &mut output)
                .expect("decide on a download");
            (consent, String::from_utf8(output).expect("UTF-8 prompt"))
        };
        for answer in [&b"\n"[..], b"y\n", b"Y\n"] {
            assert_eq!(ask(false, Some(answer)).0, Consent::Granted);
        }
        // Closed input and Ctrl-D at the prompt are refusals.
        for answer in [&b""[..], b"n\n", b"No\n"] {
            assert_eq!(ask(false, Some(answer)).0, Consent::Declined);
        }
        let (consent, prompt) = ask(false, None);
        assert_eq!(consent, Consent::Unavailable);
        assert!(prompt.is_empty());
        let (consent, notice) = ask(true, None);
        assert_eq!(consent, Consent::Granted);
        assert!(!notice.contains("[Y/n]"));
    }

    #[test]
    fn release_builds_ignore_components_in_the_source_tree() {
        let checkout =
            std::env::temp_dir().join(format!("kipferl-planted-components-{}", std::process::id()));
        let assets = checkout.join("crates/kipferl-cli/assets");
        fs::create_dir_all(&assets).expect("create planted asset directory");
        let name = "kipferl-loader-planted";
        fs::write(assets.join(name), b"unverified").expect("plant component");

        let development = source_tree_component(name, &checkout, true);
        let release = source_tree_component(name, &checkout, false);
        // Neither the working directory nor the compile-time checkout may
        // supply a real component either.
        let shipped = source_tree_component("kipferl-loader-linux-x86_64", &checkout, false);
        fs::remove_dir_all(&checkout).expect("remove planted checkout");

        assert_eq!(development, Some(assets.join(name)));
        assert_eq!(release, None);
        assert_eq!(shipped, None);
    }

    #[test]
    fn target_aliases_are_stable() {
        assert_eq!(Target::parse("macos-arm64"), Some(Target::MacosAarch64));
        assert_eq!(Target::parse("linux-amd64"), Some(Target::LinuxX86_64));
        assert_eq!(Target::parse("windows-x86_64"), None);
    }

    #[test]
    fn base64_vectors_match_the_standard_encoding() {
        for (input, expected) in [
            (b"".as_slice(), ""),
            (b"f".as_slice(), "Zg=="),
            (b"fo".as_slice(), "Zm8="),
            (b"foo".as_slice(), "Zm9v"),
            (b"kipferl".as_slice(), "a2lwZmVybA=="),
            (b"\xff\xff\xff".as_slice(), "////"),
            (b"\x00\xff\x10".as_slice(), "AP8Q"),
            (b"\xff\xff".as_slice(), "//8="),
            (b"\xff".as_slice(), "/w=="),
        ] {
            assert_eq!(base64_encode(input), expected);
        }
    }

    #[test]
    fn rejects_non_ascii_checksums_without_panicking() {
        for token in [
            format!("aé{}", "0".repeat(61)),
            "💥".repeat(16),
            "g".repeat(64),
        ] {
            assert_eq!(token.len(), 64);
            assert_eq!(
                parse_sha256(token.as_bytes())
                    .expect_err("invalid digest")
                    .kind(),
                std::io::ErrorKind::InvalidData
            );
        }
    }

    #[test]
    fn parses_release_checksum_assets() {
        let digest = parse_sha256(
            b"ea817b8b2879159f7ced0d4b590f0e2eb8938d9fb24539aa7293e2aedf77f6dc  runtime\n",
        )
        .expect("parse checksum");
        assert_eq!(digest[0..4], [0xea, 0x81, 0x7b, 0x8b]);
        assert!(parse_sha256(b"invalid\n").is_err());
    }

    #[test]
    fn real_macos_runtimes_take_a_payload_or_report_missing_room() {
        use kipferl_format::{V2_MACHO_SECTION, V2_MACHO_SEGMENT, macho};
        use sha2::{Digest, Sha256};

        // This holds for the tracked runtimes before and after a refresh. What
        // the CLI says about an old one is tested in `tests/cli.rs`.
        let sha256 = |chunk: &[u8]| Sha256::digest(chunk).into();
        for name in [
            "pocketpy-kipferl-macos-aarch64",
            "pocketpy-kipferl-core-macos-aarch64",
            "pocketpy-kipferl-macos-x86_64",
            "pocketpy-kipferl-core-macos-x86_64",
        ] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .join(name);
            let binary = fs::read(path).expect("read macOS runtime");
            let layout = macho::inspect(&binary).expect("inspect macOS runtime");
            if name.ends_with("aarch64") {
                macho::verify_ad_hoc_signature(&binary, sha256)
                    .expect("real Apple linker signature must verify");
            }
            let needed = if layout.has_kipferl_segment { 0 } else { 152 }
                + if layout.has_code_signature { 0 } else { 16 };
            let result = macho::inject_and_sign(&binary, b"payload", "app", sha256);
            if layout.free_header_space < needed {
                assert_eq!(
                    result,
                    Err(macho::MachoError::InsufficientHeaderPadding {
                        available: layout.free_header_space,
                        needed,
                    }),
                    "{name}"
                );
            } else {
                let app = result.expect(name);
                macho::verify_ad_hoc_signature(&app, sha256).expect(name);
                let payload = macho::read_section(&app, V2_MACHO_SEGMENT, V2_MACHO_SECTION);
                assert_eq!(payload, Ok(Some(&b"payload"[..])), "{name}");
            }
        }
    }

    #[test]
    fn bundled_assets_bootstrap_avoids_class_name_mangling() {
        let dir =
            std::env::temp_dir().join(format!("kipferl-assets-bundle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("data")).expect("create data dir");
        fs::write(
            dir.join("kipferl.json"),
            "{\"name\": \"demo\", \"entry\": \"app.py\", \"assets\": [\"data/greeting.txt\"]}\n",
        )
        .expect("write kipferl.json");
        fs::write(dir.join("data/greeting.txt"), "hello asset\n").expect("write asset");
        fs::write(
            dir.join("app.py"),
            "import os\nwith open(os.path.join(os.path.dirname(__file__), 'data', 'greeting.txt')) as f:\n    print(f.read().strip())\n",
        )
        .expect("write app.py");

        let single_out = dir.join("app.single.py");
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let status = super::execute(
            &[
                "app.py".to_owned(),
                "--mode".to_owned(),
                "single".to_owned(),
                "-o".to_owned(),
                single_out.to_string_lossy().into_owned(),
            ],
            &dir,
            &mut stdout,
            &mut stderr,
        )
        .expect("build single with assets");
        assert_eq!(status, 0, "stderr: {}", String::from_utf8_lossy(&stderr));
        let generated = fs::read_to_string(&single_out).expect("read generated bundle");
        assert!(
            generated.contains("class _KipferlResources:"),
            "{generated}"
        );
        assert!(
            !generated.contains("class __KipferlResources"),
            "double-underscore class name triggers CPython name mangling"
        );
        assert!(
            !generated.contains("__kipferl_os")
                && !generated.contains("__kipferl_cwd")
                && !generated.contains("__kipferl_root")
                && !generated.contains("__kipferl_shutil"),
            "class methods must not reference double-underscore globals"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_cache_validation_rejects_foreign_symlink_and_writable_directories() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let dir = std::env::temp_dir().join(format!(
            "kipferl-rt-cache-validation-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let private = dir.join("private");
        let writable = dir.join("writable");
        let link = dir.join("link");
        fs::create_dir_all(&private).expect("create private dir");
        fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).expect("chmod 0700");
        fs::create_dir_all(&writable).expect("create writable dir");
        fs::set_permissions(&writable, fs::Permissions::from_mode(0o777)).expect("chmod 0777");
        symlink(&private, &link).expect("create symlink");

        let me = kipferl_loader::cache_dir::effective_user();
        assert!(super::validate_runtime_cache_directory(&private, me).is_ok());

        let foreign_err = super::validate_runtime_cache_directory(&private, me.wrapping_add(1))
            .expect_err("foreign owner must be rejected");
        assert_eq!(foreign_err.kind(), std::io::ErrorKind::PermissionDenied);

        let writable_err = super::validate_runtime_cache_directory(&writable, me)
            .expect_err("world-writable cache dir must be rejected");
        assert_eq!(writable_err.kind(), std::io::ErrorKind::PermissionDenied);

        let link_err = super::validate_runtime_cache_directory(&link, me)
            .expect_err("symlink cache dir must be rejected");
        assert_eq!(link_err.kind(), std::io::ErrorKind::PermissionDenied);

        let _ = fs::remove_dir_all(&dir);
    }

    fn make_fingerprint_record(fp: [u8; 32]) -> Vec<u8> {
        let mut record = Vec::with_capacity(kipferl_format::BYTECODE_FINGERPRINT_RECORD_SIZE);
        record.extend_from_slice(&kipferl_format::BYTECODE_FINGERPRINT_MAGIC);
        record.extend_from_slice(&fp);
        let crc = kipferl_format::crc32_ieee(&record);
        record.extend_from_slice(&crc.to_le_bytes());
        record
    }

    fn make_stub_compiler_runtime(fp: [u8; 32]) -> Vec<u8> {
        // Portable POSIX sh script that emits the 32-byte fingerprint followed
        // by deterministic synthetic bytecode keyed by filename and stdin, and
        // embeds a valid KPFRLBC1 fingerprint record in a trailing comment.
        let mut octals = String::new();
        for byte in fp {
            use std::fmt::Write as _;
            let _ = write!(&mut octals, "\\{byte:03o}");
        }
        let mut bytes = format!(
            "#!/bin/sh\nif [ \"$1\" != \"--emit-bytecode\" ]; then exit 2; fi\nprintf '{octals}'\nprintf 'BC:%s:' \"$2\"\ncat\nexit 0\n# "
        )
        .into_bytes();
        bytes.extend_from_slice(&make_fingerprint_record(fp));
        bytes.push(b'\n');
        bytes
    }

    fn sample_payload_with_shared_filenames() -> super::V2Payload {
        super::V2Payload {
            entry_filename: "app.py".to_owned(),
            entry_source: "print('hello')\n".to_owned(),
            modules: vec![
                kipferl_format::V2Module {
                    name: "nope".to_owned(),
                    filename: "__kipferl_bundle_runtime.py".to_owned(),
                    is_package: false,
                    source: "raise ModuleNotFoundError(\"No module named 'nope'\", name='nope')\n"
                        .to_owned(),
                },
                kipferl_format::V2Module {
                    name: "nope.inner".to_owned(),
                    filename: "__kipferl_bundle_runtime.py".to_owned(),
                    is_package: false,
                    source: "raise ModuleNotFoundError(\"No module named 'nope.inner'\", name='nope.inner')\n"
                        .to_owned(),
                },
                kipferl_format::V2Module {
                    name: "helpers".to_owned(),
                    filename: "pkg/helpers.py".to_owned(),
                    is_package: false,
                    source: "VALUE = 42\n".to_owned(),
                },
            ],
            asset_directories: Vec::new(),
            asset_files: Vec::new(),
            bytecode: None,
        }
    }

    #[test]
    fn embedded_precompilation_is_deterministic_across_home_and_cache_states() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!(
            "kipferl-precompile-embedded-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let empty_home = root.join("empty-home");
        let readonly_home = root.join("readonly-home");
        let tmp_dir = root.join("tmp");
        fs::create_dir_all(&empty_home).expect("create empty home");
        fs::create_dir_all(&readonly_home).expect("create readonly home");
        fs::create_dir_all(&tmp_dir).expect("create tmp dir");
        fs::set_permissions(&readonly_home, fs::Permissions::from_mode(0o500))
            .expect("chmod readonly home");

        let fp = [0x42_u8; 32];
        let stub = make_stub_compiler_runtime(fp);
        let payload = sample_payload_with_shared_filenames();
        let embedded = [super::EmbeddedHostRuntime {
            bytes: &stub,
            cache_dir_name: "kipferl-test-embedded".to_owned(),
            binary_name: "pocketpy-kipferl",
        }];
        let me = kipferl_loader::cache_dir::effective_user();

        let compile_with = |home: Option<std::path::PathBuf>, target: &[u8]| {
            let env = kipferl_loader::CacheEnvironment {
                override_parent: None,
                xdg_cache_home: None,
                home,
                temp_directory: tmp_dir.clone(),
                effective_user: me,
            };
            super::precompile_v2_payload_with_embedded(
                &payload,
                target,
                super::RuntimeProfile::Core,
                &root,
                false,
                &env,
                &embedded,
            )
        };

        let compiled_empty = compile_with(Some(empty_home.clone()), &stub)
            .expect("empty HOME must precompile using embedded host runtime");
        let bc = compiled_empty.bytecode.as_ref().expect("bytecode present");
        assert_eq!(bc.runtime_fingerprint, fp);
        assert_eq!(bc.modules.len(), payload.modules.len());
        assert_ne!(bc.modules.first(), bc.modules.get(1));

        // Second run with the now-populated cache gives identical encoded bytes.
        let compiled_warm =
            compile_with(Some(empty_home), &stub).expect("warm cache must precompile identically");
        assert_eq!(
            compiled_empty.encode().expect("encode empty"),
            compiled_warm.encode().expect("encode warm")
        );

        // Read-only HOME and missing HOME fall back to temp_directory and give identical bytes.
        let compiled_ro = compile_with(Some(readonly_home.clone()), &stub)
            .expect("read-only HOME must fall back to temp_directory");
        let compiled_none =
            compile_with(None, &stub).expect("missing HOME must fall back to temp_directory");
        assert_eq!(
            compiled_empty.encode().expect("encode empty"),
            compiled_ro.encode().expect("encode ro")
        );
        assert_eq!(
            compiled_empty.encode().expect("encode empty"),
            compiled_none.encode().expect("encode none")
        );

        // Cross-target binary sharing the same KPFRLBC1 fingerprint precompiles identically.
        let mut cross_target = b"\xcf\xfa\xed\xfeCROSS_TARGET".to_vec();
        cross_target.extend_from_slice(&make_fingerprint_record(fp));
        let compiled_cross = compile_with(None, &cross_target)
            .expect("cross target with matching fingerprint must precompile");
        assert_eq!(
            compiled_empty.encode().expect("encode empty"),
            compiled_cross.encode().expect("encode cross")
        );

        let _ = fs::set_permissions(&readonly_home, fs::Permissions::from_mode(0o700));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn embedded_precompilation_warns_clearly_on_mismatch_or_unexecutable_cache() {
        use std::os::unix::fs::PermissionsExt;

        let root =
            std::env::temp_dir().join(format!("kipferl-precompile-errors-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let unwritable = root.join("unwritable");
        fs::create_dir_all(&unwritable).expect("create unwritable dir");
        fs::set_permissions(&unwritable, fs::Permissions::from_mode(0o500)).expect("chmod 0o500");

        let fp = [0x55_u8; 32];
        let other_fp = [0x77_u8; 32];
        let stub = make_stub_compiler_runtime(fp);
        let payload = sample_payload_with_shared_filenames();
        let embedded = [super::EmbeddedHostRuntime {
            bytes: &stub,
            cache_dir_name: "kipferl-test-err".to_owned(),
            binary_name: "pocketpy-kipferl",
        }];
        let me = kipferl_loader::cache_dir::effective_user();

        // 1. Cross-target with mismatched fingerprint refuses to use embedded compiler.
        let mut mismatched_target = b"OTHER_TARGET".to_vec();
        mismatched_target.extend_from_slice(&make_fingerprint_record(other_fp));
        let env_mismatch = kipferl_loader::CacheEnvironment {
            override_parent: None,
            xdg_cache_home: None,
            home: None,
            temp_directory: root.clone(),
            effective_user: me,
        };
        let err = super::precompile_v2_payload_with_embedded(
            &payload,
            &mismatched_target,
            super::RuntimeProfile::Core,
            &root,
            false,
            &env_mismatch,
            &embedded,
        )
        .expect_err("mismatched fingerprint must not compile");
        let mut stderr = Vec::new();
        super::warn_precompile_skipped(&mut stderr, &err).expect("write mismatch warning");
        let warning = String::from_utf8(stderr).expect("utf8 warning");
        assert!(warning.contains("bytecode fingerprint"), "{warning}");

        // 2. Unwritable cache/temp environment (mode 0500) returns an IO error and warns cleanly.
        let env_ro = kipferl_loader::CacheEnvironment {
            override_parent: Some(unwritable.clone()),
            xdg_cache_home: None,
            home: None,
            temp_directory: unwritable.clone(),
            effective_user: me,
        };
        let io_err = super::precompile_v2_payload_with_embedded(
            &payload,
            &stub,
            super::RuntimeProfile::Core,
            &root,
            false,
            &env_ro,
            &embedded,
        )
        .expect_err("unwritable cache must fail precompilation cleanly");
        let mut stderr = Vec::new();
        super::warn_precompile_skipped(&mut stderr, &io_err).expect("write io warning");
        let warning = String::from_utf8(stderr).expect("utf8 warning");
        assert!(
            warning.contains("Could not precompile bytecode"),
            "{warning}"
        );
        assert!(warning.contains("noexec"), "{warning}");

        // 3. Direct non-executable binary (same EACCES as a noexec mount) fails with IO PermissionDenied.
        let nonexec = root.join("nonexec-runtime");
        fs::write(&nonexec, &stub).expect("write nonexec runtime");
        fs::set_permissions(&nonexec, fs::Permissions::from_mode(0o600)).expect("chmod 0o600");
        let noexec_err = super::compile_v2_payload_with_binary(&nonexec, &payload, &fp)
            .expect_err("non-executable binary must return PermissionDenied");
        let mut stderr = Vec::new();
        super::warn_precompile_skipped(&mut stderr, &noexec_err).expect("write noexec warning");
        let warning = String::from_utf8(stderr).expect("utf8 warning");
        assert!(warning.contains("noexec"), "{warning}");

        let _ = fs::set_permissions(&unwritable, fs::Permissions::from_mode(0o700));
        let _ = fs::remove_dir_all(&root);
    }
}
