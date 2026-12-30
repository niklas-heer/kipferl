//! `kipferl release`: everything needed to hand an application to others.
mod archive;
mod github;
mod metadata;
mod text;

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::project_config::{self, ReleaseSettings};
use crate::{build_command, run_command};
use metadata::Metadata;

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const CYAN: &str = "\x1b[36m";
const HEADER_LINE: &str = "\x1b[2m─────────────────────────────────────────\x1b[0m";

const INSTALLER: &str = "install.sh";
const CHECKSUMS: &str = "SHA256SUMS";
const NOTES: &str = "RELEASE_NOTES.md";
const LICENSE_FILES: [&str; 6] = [
    "LICENSE",
    "LICENSE.txt",
    "LICENSE.md",
    "LICENCE",
    "LICENCE.txt",
    "COPYING",
];

/// One target of `kipferl build --target`.
#[derive(Debug, Clone, Copy)]
struct Platform {
    name: &'static str,
    display: &'static str,
    os: &'static str,
    arch: &'static str,
}

const PLATFORMS: [Platform; 4] = [
    Platform {
        name: "macos-aarch64",
        display: "macOS (Apple Silicon)",
        os: "macos",
        arch: "aarch64",
    },
    Platform {
        name: "macos-x86_64",
        display: "macOS (Intel)",
        os: "macos",
        arch: "x86_64",
    },
    Platform {
        name: "linux-aarch64",
        display: "Linux (ARM64)",
        os: "linux",
        arch: "aarch64",
    },
    Platform {
        name: "linux-x86_64",
        display: "Linux (x86_64)",
        os: "linux",
        arch: "x86_64",
    },
];

/// A finished archive.
struct Package {
    platform: Platform,
    archive: String,
    sha256: String,
}

#[derive(Default)]
struct Options {
    script: Option<String>,
    settings: ReleaseSettings,
    download_url: Option<String>,
    output: Option<String>,
    targets: Vec<Platform>,
    /// Options passed on to `kipferl build`.
    build: Vec<String>,
    dry_run: bool,
    github: bool,
}

struct Plan {
    metadata: Metadata,
    script: PathBuf,
    root: PathBuf,
    output: PathBuf,
    /// The output as the user would write it, for messages.
    output_display: String,
    options: Options,
}

pub fn execute(
    arguments: &[String],
    current_directory: &Path,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<u8> {
    if arguments
        .iter()
        .any(|argument| matches!(argument.as_str(), "-h" | "--help"))
    {
        write!(stdout, "{}", help())?;
        return Ok(0);
    }
    let plan = parse(arguments).and_then(|options| plan(options, current_directory));
    let result = match plan {
        Ok(plan) => run(&plan, stdout, stderr).map_err(|error| error.to_string()),
        Err(message) => Err(message),
    };
    match result {
        Ok(()) => Ok(0),
        Err(message) => {
            writeln!(stderr, "{RED}Error:{RESET} {message}")?;
            Ok(1)
        }
    }
}

fn parse(arguments: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .cloned()
                .ok_or_else(|| format!("{argument} requires a value"))
        };
        match argument.as_str() {
            "--name" => options.settings.name = Some(value()?),
            "--version" => options.settings.version = Some(value()?),
            "--description" => options.settings.description = Some(value()?),
            "--homepage" => options.settings.homepage = Some(value()?),
            "--license" => options.settings.license = Some(value()?),
            "--repository" => options.settings.repository = Some(value()?),
            "--download-url" => options.download_url = Some(value()?),
            "-o" | "--output" => options.output = Some(value()?),
            "--asset" => {
                let asset = value()?;
                options.build.extend([argument.clone(), asset]);
            }
            "-t" | "--target" => {
                let name = value()?;
                let platform = PLATFORMS
                    .iter()
                    .find(|platform| platform.name == name)
                    .ok_or_else(|| {
                        let names = PLATFORMS.map(|platform| platform.name).join(", ");
                        format!("unknown target '{name}'; use {names}")
                    })?;
                if !options.targets.iter().any(|chosen| chosen.name == name) {
                    options.targets.push(*platform);
                }
            }
            "--full-runtime" | "-y" | "--yes" => options.build.push(argument.clone()),
            "--dry-run" => options.dry_run = true,
            "--github" => options.github = true,
            option if option.starts_with('-') => return Err(format!("unknown option '{option}'")),
            script if options.script.is_none() => options.script = Some(script.to_owned()),
            extra => {
                return Err(format!(
                    "unexpected argument '{extra}'; name one script, or none inside a project"
                ));
            }
        }
    }
    if options.targets.is_empty() {
        options.targets = PLATFORMS.to_vec();
    }
    // The order of --target must not change the generated files.
    options.targets.sort_by_key(|platform| {
        PLATFORMS
            .iter()
            .position(|known| known.name == platform.name)
    });
    Ok(options)
}

fn plan(mut options: Options, current_directory: &Path) -> Result<Plan, String> {
    let script = options
        .script
        .as_ref()
        .map(|script| current_directory.join(script));
    if let Some(script) = &script
        && !script.is_file()
    {
        return Err(format!("script not found: {}", script.display()));
    }
    let start = script
        .as_deref()
        .and_then(Path::parent)
        .unwrap_or(current_directory)
        .to_owned();
    let config = project_config::discover(&start).map_err(|error| error.to_string())?;
    let (script, root, settings, default_name) = match (script, config) {
        (None, None) => {
            return Err(
                "no script given and no kipferl.json found. Try: kipferl release app.py --version 1.0.0"
                    .to_owned(),
            );
        }
        (None, Some(config)) => {
            let name = stem(&config.output);
            (
                config.root.join(&config.entry),
                config.root,
                config.release,
                name,
            )
        }
        (Some(script), config) => {
            let name = stem(&script);
            let (root, mut settings, is_entry) = match config {
                Some(config) => {
                    let entry = config.root.join(&config.entry).canonicalize().ok();
                    let is_entry = entry.is_some() && entry == script.canonicalize().ok();
                    (config.root, config.release, is_entry)
                }
                None => (start, ReleaseSettings::default(), true),
            };
            // Another script of the project is another command.
            if !is_entry {
                settings.name = None;
            }
            (script, root, settings, name)
        }
    };
    if !script.is_file() {
        return Err(format!("script not found: {}", script.display()));
    }
    let metadata = Metadata::resolve(
        std::mem::take(&mut options.settings),
        settings,
        &default_name,
        options.download_url.take(),
    )?;
    if options.github && metadata.repository.is_none() {
        return Err(
            "--github needs a repository. Add \"repository\": \"owner/name\" to kipferl.json or pass --repository owner/name"
                .to_owned(),
        );
    }
    let output = options.output.as_ref().map_or_else(
        || root.join("dist/release").join(&metadata.version),
        |output| current_directory.join(output),
    );
    let output_display = options.output.clone().unwrap_or_else(|| {
        output
            .strip_prefix(current_directory)
            .unwrap_or(&output)
            .display()
            .to_string()
    });
    Ok(Plan {
        metadata,
        script,
        root,
        output,
        output_display,
        options,
    })
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Plan {
    fn package_name(&self, platform: Platform) -> String {
        format!(
            "{}-{}-{}",
            self.metadata.name, self.metadata.version, platform.name
        )
    }

    fn formula_name(&self) -> String {
        format!("{}.rb", self.metadata.name)
    }

    /// The generated files besides the archives, in the order they are shown.
    fn extras(&self) -> Vec<(String, &'static str)> {
        let mut files = Vec::new();
        if self.metadata.download_url.is_some() {
            files.push((INSTALLER.to_owned(), "install script for macOS and Linux"));
            files.push((self.formula_name(), "Homebrew formula"));
        }
        files.push((NOTES.to_owned(), "text for the release page"));
        files.push((CHECKSUMS.to_owned(), "SHA-256 checksums of the files"));
        files
    }

    fn has_macos(&self) -> bool {
        self.options
            .targets
            .iter()
            .any(|platform| platform.os == "macos")
    }
}

fn run(plan: &Plan, stdout: &mut dyn Write, stderr: &mut dyn Write) -> io::Result<()> {
    write_plan(plan, stdout)?;
    if plan.options.dry_run {
        if let Some(repository) = published_repository(plan) {
            writeln!(
                stdout,
                "Then gh would create the release {BOLD}{}{RESET} on {repository}.",
                plan.metadata.tag()
            )?;
        }
        writeln!(
            stdout,
            "{DIM}This was a dry run. Nothing was built, written or uploaded.{RESET}"
        )?;
        return Ok(());
    }
    fs::create_dir_all(&plan.output)?;
    if let Some(repository) = published_repository(plan) {
        github::ensure_absent(&plan.metadata, &repository, &plan.output)?;
    }

    let license = license_file(&plan.root)?;
    let mut packages = Vec::new();
    for platform in &plan.options.targets {
        let package = build_package(plan, *platform, license.as_ref(), stdout, stderr)?;
        writeln!(stdout, "{GREEN}✓{RESET} {}", package.archive)?;
        packages.push(package);
    }
    let files = write_extras(plan, &packages, stdout)?;

    writeln!(stdout, "\n{HEADER_LINE}")?;
    writeln!(
        stdout,
        "{GREEN}{BOLD}✓ {} {} is ready in {}{RESET}",
        plan.metadata.name, plan.metadata.version, plan.output_display
    )?;
    if plan.has_macos() {
        writeln!(stdout, "\n{YELLOW}Note:{RESET} {}", text::NOTARISATION)?;
    }
    if let Some(repository) = published_repository(plan) {
        writeln!(
            stdout,
            "\nCreating the GitHub release {}",
            plan.metadata.tag()
        )?;
        github::publish(&plan.metadata, &repository, &plan.output, &files, stdout)?;
    }
    write_next_steps(plan, stdout)
}

/// The repository to publish to, spelled so that `GH_HOST` cannot redirect it.
fn published_repository(plan: &Plan) -> Option<String> {
    plan.options
        .github
        .then_some(plan.metadata.repository.as_ref())
        .flatten()
        .map(|repository| format!("github.com/{repository}"))
}

fn write_plan(plan: &Plan, stdout: &mut dyn Write) -> io::Result<()> {
    let metadata = &plan.metadata;
    writeln!(stdout)?;
    writeln!(stdout, "{CYAN}{BOLD}Kipferl release{RESET}")?;
    writeln!(stdout, "{HEADER_LINE}")?;
    writeln!(
        stdout,
        "{DIM}  App:      {RESET}{} {}",
        metadata.name, metadata.version
    )?;
    let script = plan.script.strip_prefix(&plan.root).unwrap_or(&plan.script);
    writeln!(stdout, "{DIM}  Script:   {RESET}{}", script.display())?;
    writeln!(stdout, "{DIM}  Output:   {RESET}{}", plan.output_display)?;
    writeln!(
        stdout,
        "{DIM}  Download: {RESET}{}",
        metadata
            .download_url
            .as_deref()
            .unwrap_or("not set, so no install script and no Homebrew formula")
    )?;
    writeln!(stdout, "{HEADER_LINE}\n")?;
    let archives = plan.options.targets.iter().map(|platform| {
        (
            format!("{}.tar.gz", plan.package_name(*platform)),
            platform.display,
        )
    });
    let files: Vec<_> = archives.chain(plan.extras()).collect();
    let width = files.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    for (name, description) in files {
        writeln!(stdout, "  {name:<width$}  {DIM}{description}{RESET}")?;
    }
    if metadata.download_url.is_none() {
        writeln!(
            stdout,
            "\n{DIM}Set \"repository\" in kipferl.json, or pass --repository or --download-url, to get both.{RESET}"
        )?;
    }
    writeln!(stdout)
}

fn license_file(root: &Path) -> io::Result<Option<(String, Vec<u8>)>> {
    for name in LICENSE_FILES {
        let path = root.join(name);
        if path.is_file() {
            return Ok(Some((name.to_owned(), fs::read(path)?)));
        }
    }
    Ok(None)
}

fn build_package(
    plan: &Plan,
    platform: Platform,
    license: Option<&(String, Vec<u8>)>,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<Package> {
    let staging = Staging::new(&plan.output)?;
    let binary = staging.0.join(&plan.metadata.name);
    let mut arguments = vec![
        plan.script.to_string_lossy().into_owned(),
        "--output".to_owned(),
        binary.to_string_lossy().into_owned(),
        "--target".to_owned(),
        platform.name.to_owned(),
    ];
    arguments.extend_from_slice(&plan.options.build);
    let mut output = Quiet {
        pending: Vec::new(),
        visible: stdout,
    };
    let code = build_command::execute(&arguments, &plan.root, &mut output, stderr)?;
    if code != 0 {
        return Err(io::Error::other(format!(
            "the build for {} failed, so there is no release",
            platform.name
        )));
    }
    let content = fs::read(&binary)?;
    let mut entries = vec![archive::Entry {
        path: plan.metadata.name.clone(),
        content: &content,
        mode: 0o755,
    }];
    if let Some((name, content)) = license {
        entries.push(archive::Entry {
            path: name.clone(),
            content,
            mode: 0o644,
        });
    }
    let directory = plan.package_name(platform);
    let packed = archive::pack(&directory, &entries)?;
    let archive = format!("{directory}.tar.gz");
    run_command::write_atomically(&plan.output.join(&archive), &[&packed], 0o644)?;
    Ok(Package {
        platform,
        archive,
        sha256: sha256(&packed),
    })
}

/// Write everything besides the archives. Returns the names of all files to
/// upload; the release notes are the text of the page instead.
fn write_extras(
    plan: &Plan,
    packages: &[Package],
    stdout: &mut dyn Write,
) -> io::Result<Vec<String>> {
    let mut uploads: Vec<String> = Vec::new();
    // The format of `sha256sum --check`.
    let mut checksums = String::new();
    let mut record = |digest: &str, name: &str| {
        for part in [digest, "  ", name, "\n"] {
            checksums.push_str(part);
        }
    };
    for package in packages {
        record(&package.sha256, &package.archive);
        uploads.push(package.archive.clone());
    }
    let generated = [
        (
            INSTALLER.to_owned(),
            text::installer(&plan.metadata, packages),
            0o755,
        ),
        (
            plan.formula_name(),
            text::formula(&plan.metadata, packages),
            0o644,
        ),
    ];
    for (name, content, mode) in generated {
        let Some(content) = content else { continue };
        run_command::write_atomically(&plan.output.join(&name), &[content.as_bytes()], mode)?;
        record(&sha256(content.as_bytes()), &name);
        writeln!(stdout, "{GREEN}✓{RESET} {name}")?;
        uploads.push(name);
    }
    let notes = text::notes(&plan.metadata, packages);
    run_command::write_atomically(&plan.output.join(NOTES), &[notes.as_bytes()], 0o644)?;
    writeln!(stdout, "{GREEN}✓{RESET} {NOTES}")?;
    run_command::write_atomically(&plan.output.join(CHECKSUMS), &[checksums.as_bytes()], 0o644)?;
    writeln!(stdout, "{GREEN}✓{RESET} {CHECKSUMS}")?;
    uploads.push(CHECKSUMS.to_owned());
    Ok(uploads)
}

fn write_next_steps(plan: &Plan, stdout: &mut dyn Write) -> io::Result<()> {
    let Some(url) = &plan.metadata.download_url else {
        return Ok(());
    };
    if !plan.options.github {
        writeln!(stdout, "\n{BOLD}Next:{RESET} upload the files to {url}")?;
        if let Some(repository) = &plan.metadata.repository
            && url.starts_with("https://github.com/")
        {
            writeln!(
                stdout,
                "{DIM}      Add --github to create the release on {repository} with your gh login.{RESET}"
            )?;
        }
    }
    writeln!(
        stdout,
        "\n{BOLD}Users can then install it with:{RESET}\n  curl -fsSL {url}/{INSTALLER} | sh"
    )?;
    writeln!(
        stdout,
        "\n{BOLD}Homebrew:{RESET} copy {} into the Formula directory of your tap.\n",
        plan.formula_name()
    )
}

fn sha256(content: &[u8]) -> String {
    let mut text = String::with_capacity(64);
    for byte in Sha256::digest(content) {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// Hides the report of each build. The build command flushes only when it asks
/// a question, and then the text must be visible.
struct Quiet<'a> {
    pending: Vec<u8>,
    visible: &'a mut dyn Write,
}

impl Write for Quiet<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.visible.write_all(&self.pending)?;
        self.pending.clear();
        self.visible.flush()
    }
}

struct Staging(PathBuf);

impl Staging {
    fn new(parent: &Path) -> io::Result<Self> {
        let path = parent.join(format!(".kipferl-release.{}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn help() -> String {
    format!(
        "{BOLD}Kipferl release{RESET} - Build everything needed to share an app\n\n{DIM}USAGE:{RESET}\n    kipferl release [script.py] [OPTIONS]\n\n{DIM}DESCRIPTION:{RESET}\n    Builds the app for every platform and writes an archive for each one,\n    SHA-256 checksums, an install script and a Homebrew formula.\n    The same input always gives the same files.\n    Without a script, it releases the project in kipferl.json.\n\n{DIM}OPTIONS:{RESET}\n    -o, --output <dir>     Output directory (default: dist/release/<version>)\n    -t, --target <target>  Build only this platform (repeatable)\n    --asset <path>         Bundle a project-relative file/directory (repeatable)\n    --full-runtime         Disable tree shaking\n    -y, --yes              Download missing target components without asking\n    --dry-run              Show the plan and stop\n    --github               Create a GitHub release with your gh login.\n                           It never replaces an existing release\n    -h, --help             Show this help\n\n{DIM}ABOUT THE APP (kipferl.json has the same names):{RESET}\n    --name <name>          Command name (default: name of the output or script)\n    --version <version>    Version, such as 1.4.0 (required)\n    --description <text>   One line for Homebrew and the release page\n    --homepage <url>       Website (default: the GitHub repository)\n    --license <id>         SPDX identifier, such as MIT\n    --repository <repo>    GitHub repository, as owner/name\n    --download-url <url>   Where the files will be, if not on GitHub (flag only)\n\n{DIM}EXAMPLES:{RESET}\n    kipferl release --dry-run\n    kipferl release hello.py --version 1.0.0 --repository ada/hello\n    kipferl release --github\n\n{DIM}MACOS:{RESET}\n    The macOS binaries are not notarised by Apple. macOS blocks them after\n    a download with a browser. The install script and Homebrew still work.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::{PLATFORMS, parse};

    #[test]
    fn target_order_and_repeats_do_not_change_the_plan() {
        let arguments = [
            "-t",
            "linux-x86_64",
            "-t",
            "macos-aarch64",
            "-t",
            "linux-x86_64",
        ]
        .map(str::to_owned);
        let options = parse(&arguments).expect("options");
        let names: Vec<_> = options.targets.iter().map(|target| target.name).collect();
        assert_eq!(names, ["macos-aarch64", "linux-x86_64"]);
        assert_eq!(parse(&[]).expect("options").targets.len(), PLATFORMS.len());
    }
}
