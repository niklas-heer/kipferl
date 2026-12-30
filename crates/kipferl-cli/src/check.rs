//! `kipferl check`: list everything in a program that Kipferl does not support.
//!
//! The answer comes from reading the source. Nothing of the program runs.
mod advice;
mod analysis;
mod classes;
mod compiler;
mod conditions;
mod ignored;
mod names;
pub mod needs;
mod support;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;
use serde::Serialize;

use crate::bundle::{self, Problem, Resolver};
use crate::{arguments, project_config, run_command};
use analysis::{Finding, Kind, Origin, Verdict};
pub use ignored::CLEAN_UP;
use needs::Need;
pub use support::Support;

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";

/// The version of the JSON output. Change it only when a field changes its
/// meaning or goes away; new fields keep the number.
const JSON_VERSION: u32 = 1;
const MAX_FILES: usize = 2000;
const MAX_FILE_BYTES: u64 = 1024 * 1024;
const FAILED: u8 = 1;
/// How many findings follow a build.
const NOTED: usize = 5;
/// The check itself could not run.
const NOT_CHECKED: u8 = 2;

static STATUS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/conformance-status.json.gz"));
const JSON_SCHEMA: &str = include_str!("../schemas/check-v1.schema.json");

#[derive(Debug, Serialize)]
struct Report {
    schema_version: u32,
    kipferl: &'static str,
    /// The `CPython` version that the support data was measured against.
    python: Option<String>,
    files: Vec<String>,
    summary: Summary,
    findings: Vec<Located>,
    untested: BTreeSet<String>,
}

#[derive(Debug, Default, Serialize)]
struct Summary {
    invalid: usize,
    unsupported: usize,
    different: usize,
    unknown: usize,
    guarded: usize,
    untested: usize,
}

#[derive(Debug, Serialize)]
struct Located {
    file: String,
    line: usize,
    column: usize,
    end_line: usize,
    end_column: usize,
    status: Verdict,
    kind: Kind,
    name: String,
    reason: String,
    suggestion: Option<String>,
    guarded: bool,
    #[serde(skip)]
    from_example: bool,
    /// `build` has already said this in its own words.
    #[serde(skip)]
    told_by_build: bool,
}

#[derive(Default)]
struct Options {
    path: Option<String>,
    status: Option<String>,
    json: bool,
    strict: bool,
}

pub fn execute(
    arguments: &[String],
    current_directory: &Path,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> io::Result<u8> {
    let mut options = Options::default();
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "-h" | "--help" => {
                write!(stdout, "{}", help())?;
                return Ok(0);
            }
            "--schema" => {
                write!(stdout, "{JSON_SCHEMA}")?;
                return Ok(0);
            }
            "--json" => options.json = true,
            "--strict" => options.strict = true,
            "--status" => match arguments::value(argument, "a file", &mut rest) {
                Ok(path) => options.status = Some(path),
                Err(message) => return failure(stderr, &message),
            },
            option if option.starts_with('-') => {
                return failure(stderr, &format!("unknown option '{option}'"));
            }
            path if options.path.is_none() => options.path = Some(path.to_owned()),
            extra => {
                return failure(
                    stderr,
                    &format!("unexpected argument '{extra}'; name one file or directory"),
                );
            }
        }
    }
    let report = match check(&options, current_directory) {
        Ok(report) => report,
        Err(error) => return failure(stderr, &error.to_string()),
    };
    if options.json {
        serde_json::to_writer_pretty(&mut *stdout, &report)?;
        writeln!(stdout)?;
    } else {
        write_text(&report, stdout)?;
    }
    let summary = &report.summary;
    let mut problems = summary.invalid.saturating_add(summary.unsupported);
    if options.strict {
        problems = problems
            .saturating_add(summary.different)
            .saturating_add(summary.unknown);
    }
    Ok(if problems == 0 { 0 } else { FAILED })
}

/// Tell somebody who just built a program what will fail in it. The program may
/// never reach that code, so this does not stop a build.
pub fn note_after_build(
    script: &str,
    current_directory: &Path,
    stderr: &mut dyn Write,
) -> io::Result<()> {
    let options = Options {
        path: Some(script.to_owned()),
        ..Options::default()
    };
    let report = match check(&options, current_directory) {
        Ok(report) => report,
        Err(error) => {
            return writeln!(
                stderr,
                "{YELLOW}Note:{RESET} kipferl check could not run: {error}"
            );
        }
    };
    let mut names = BTreeMap::new();
    for finding in &report.findings {
        if finding.status == Verdict::Unsupported && !finding.guarded && !finding.told_by_build {
            names
                .entry((&finding.name, &finding.reason))
                .or_insert(finding);
        }
    }
    if names.is_empty() {
        return Ok(());
    }
    writeln!(
        stderr,
        "{YELLOW}Note:{RESET} this program uses something that Kipferl does not support:"
    )?;
    let mut findings: Vec<_> = names.into_values().collect();
    findings.sort_by_key(|finding| (&finding.file, finding.line, finding.column));
    for finding in findings.iter().take(NOTED) {
        writeln!(
            stderr,
            "  {}:{}:{} {}",
            finding.file, finding.line, finding.column, finding.reason
        )?;
    }
    if findings.len() > NOTED {
        writeln!(
            stderr,
            "  and {} more",
            findings.len().saturating_sub(NOTED)
        )?;
    }
    writeln!(stderr, "  Run {BOLD}kipferl check{RESET} for the details.")
}

fn failure(stderr: &mut dyn Write, message: &str) -> io::Result<u8> {
    writeln!(stderr, "{RED}Error:{RESET} {message}")?;
    Ok(NOT_CHECKED)
}

fn load_support(options: &Options, current_directory: &Path) -> io::Result<Support> {
    if let Some(path) = &options.status {
        let path = current_directory.join(path);
        let json = fs::read(&path).map_err(|error| named(&error, &path))?;
        return Support::parse(&json, Some(&embedded()?));
    }
    embedded()
}

/// Whether Python or Kipferl brings a module with this name.
pub fn has_module(name: &str) -> bool {
    embedded().is_ok_and(|support| support.is(name, "module"))
}

/// What the conformance suite measured, as this binary carries it.
pub fn embedded() -> io::Result<Support> {
    let mut json = Vec::new();
    GzDecoder::new(STATUS).read_to_end(&mut json)?;
    Support::parse(&json, None)
}

fn check(options: &Options, current_directory: &Path) -> io::Result<Report> {
    let support = load_support(options, current_directory)?;
    let program = Program::find(options.path.as_deref(), current_directory)?;
    let mut report = Report {
        schema_version: JSON_VERSION,
        kipferl: crate::version(),
        python: support.cpython.clone(),
        files: Vec::new(),
        summary: Summary::default(),
        findings: Vec::new(),
        untested: BTreeSet::new(),
    };
    let mut compiled = Vec::new();
    let mut finalizers = BTreeMap::new();
    for path in &program.files {
        let source = read_source(path)?;
        let file = program.shown(path);
        let resolver = program.resolver(path);
        let analysis = analysis::analyze(&source, &support, &|name| match resolver.find(name) {
            Some((_, true)) => Origin::Package,
            Some((file, false)) if program.files.contains(&file) => Origin::Local,
            Some((_, false)) => Origin::Unpacked,
            None => Origin::Elsewhere,
        });
        let lines = Lines::new(&source);
        let valid = !analysis
            .findings
            .iter()
            .any(|finding| finding.verdict == Verdict::Invalid);
        let package = package_of(path);
        for finding in analysis.findings {
            let finding = lines.locate(finding, &file);
            match &package {
                Some(package) if finding.name == ignored::FINALIZER && !finding.guarded => {
                    let (_, count) = finalizers
                        .entry(package.clone())
                        .or_insert_with(|| (finding, 0_usize));
                    *count = count.saturating_add(1);
                }
                // Only the authors of a package can mistype its attributes.
                Some(_) if finding.name == ignored::SLOTS => {}
                _ => report.findings.push(finding),
            }
        }
        report.untested.extend(analysis.untested);
        if valid {
            compiled.push((file.clone(), source));
        }
        report.files.push(file);
    }
    for (package, (first, count)) in finalizers {
        report
            .findings
            .push(finalizers_of_package(&package, first, count));
    }
    for problem in &program.problems {
        add_import_problem(problem, &program, &mut report.findings);
    }
    add_compiler_findings(&compiled, &mut report.findings)?;
    report.files.sort();
    report.findings.sort_by(|a, b| {
        (&a.file, a.line, a.column, a.status).cmp(&(&b.file, b.line, b.column, b.status))
    });
    report.summary = summarize(&report);
    Ok(report)
}

/// One finding for a whole package, because its users cannot change it.
fn finalizers_of_package(package: &str, first: Located, count: usize) -> Located {
    let classes = if count == 1 {
        "a class".to_owned()
    } else {
        format!("{count} classes")
    };
    Located {
        status: Verdict::Different,
        reason: format!(
            "Kipferl never calls __del__, so there is no such clean-up for {classes} of the package {package}."
        ),
        suggestion: None,
        ..first
    }
}

/// The installed package that a file belongs to.
fn package_of(path: &Path) -> Option<String> {
    let mut parts = path.components().map(Component::as_os_str);
    while let Some(part) = parts.next() {
        if part == ".kipferl" && parts.next()? == "packages" {
            let name = parts.next()?.to_string_lossy();
            return Some(name.trim_end_matches(".py").to_owned());
        }
    }
    None
}

/// Where the user's own files have a `__del__` that Kipferl never calls, as
/// `file.py:3`. `build` and `release` name them before the app ships.
pub fn finalizers<'a>(
    sources: impl IntoIterator<Item = (&'a Path, &'a str)>,
) -> io::Result<Vec<String>> {
    let mut support = None;
    let mut places = Vec::new();
    for (path, source) in sources {
        if !source.contains("__del__") {
            continue;
        }
        let support = match &support {
            Some(support) => support,
            None => support.insert(embedded()?),
        };
        let lines = Lines::new(source);
        let findings = analysis::analyze(source, support, &|_| Origin::Elsewhere).findings;
        places.extend(
            findings
                .iter()
                .filter(|finding| finding.name == ignored::FINALIZER && !finding.guarded)
                .map(|finding| {
                    let (line, _) = lines.position(finding.range.start().to_usize());
                    format!("{}:{line}", path.display())
                }),
        );
    }
    Ok(places)
}

fn summarize(report: &Report) -> Summary {
    let count = |verdict| {
        report
            .findings
            .iter()
            .filter(|finding| finding.status == verdict && !finding.guarded)
            .count()
    };
    Summary {
        invalid: count(Verdict::Invalid),
        unsupported: count(Verdict::Unsupported),
        different: count(Verdict::Different),
        unknown: count(Verdict::Unknown),
        guarded: report.findings.iter().filter(|f| f.guarded).count(),
        untested: report.untested.len(),
    }
}

fn read_source(path: &Path) -> io::Result<String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|error| named(&error, path))?;
    if u64::try_from(bytes.len()).map_or(true, |length| length > MAX_FILE_BYTES) {
        return Err(io::Error::other(format!(
            "{}: Kipferl reads Python files of at most 1 MiB",
            path.display()
        )));
    }
    let source = String::from_utf8(bytes).map_err(|_| {
        io::Error::other(format!("{}: Python source must be UTF-8", path.display()))
    })?;
    // Programs may still use `from kipferl import ...`, which Kipferl rewrites
    // in place. Lines keep their numbers.
    Ok(run_command::transform_source(&source).unwrap_or(source))
}

fn named(error: &io::Error, path: &Path) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// Ask Kipferl's own compiler as well. It decides about syntax: the conformance
/// data has one example for each element of the language, and a program may use
/// less of the element, or more.
fn add_compiler_findings(
    files: &[(String, String)],
    findings: &mut Vec<Located>,
) -> io::Result<()> {
    let sources: Vec<_> = files.iter().map(|(_, source)| source.as_str()).collect();
    let mut rejected: BTreeMap<&str, Vec<compiler::Rejected>> = compiler::check(&sources)?
        .into_iter()
        .filter_map(|(index, rejected)| Some((files.get(index)?.0.as_str(), rejected)))
        .collect();
    let covers = |rejected: &compiler::Rejected, finding: &Located| {
        finding.kind == Kind::Syntax && rejected.lines.contains(&finding.line)
    };
    findings.retain(|finding| {
        !finding.from_example
            || rejected
                .get(finding.file.as_str())
                .is_some_and(|all| all.iter().any(|rejected| covers(rejected, finding)))
    });
    for (name, source) in files {
        for rejected in rejected.remove(name.as_str()).unwrap_or_default() {
            let explained = findings.iter().any(|finding| {
                finding.file == *name
                    && (covers(&rejected, finding)
                        || rejected.is_async && finding.name == "syntax.AsyncFunctionDef")
            });
            if explained {
                continue;
            }
            let line = rejected.line;
            let text = source.lines().nth(line.saturating_sub(1)).unwrap_or("");
            let indent = text.chars().take_while(|c| c.is_whitespace()).count();
            let (status, reason) = if rejected.is_invalid {
                (Verdict::Invalid, rejected.reason)
            } else {
                (
                    Verdict::Unsupported,
                    format!(
                        "Kipferl's compiler does not accept this: {}.",
                        rejected.reason
                    ),
                )
            };
            findings.push(Located {
                file: name.clone(),
                line,
                column: indent.saturating_add(1),
                end_line: line,
                end_column: text.trim_end().chars().count().saturating_add(1),
                status,
                kind: Kind::Syntax,
                name: "syntax".to_owned(),
                reason,
                suggestion: None,
                guarded: false,
                from_example: false,
                told_by_build: false,
            });
        }
    }
    Ok(())
}

/// Report an import that `build` cannot satisfy, unless the analysis explained
/// it. Only `build` knows how the program needs the file with the import.
fn add_import_problem(problem: &Problem, program: &Program, findings: &mut Vec<Located>) {
    let file = program.shown(&problem.path);
    let mut explained = false;
    for finding in findings.iter_mut().filter(|finding| {
        finding.file == file
            && finding.line == problem.line
            && matches!(finding.kind, Kind::Module | Kind::Name)
            && finding.status == Verdict::Unsupported
    }) {
        explained = true;
        if finding.kind == Kind::Module {
            finding.guarded |= problem.need.is_optional();
            finding.told_by_build = problem.need == Need::Later;
        }
    }
    // Code that never runs needs no explanation.
    if explained || problem.need == Need::Never {
        return;
    }
    findings.push(Located {
        file,
        line: problem.line,
        column: 1,
        end_line: problem.line,
        end_column: 1,
        status: Verdict::Unsupported,
        kind: Kind::Module,
        name: "import".to_owned(),
        reason: format!("This import cannot be built: {}.", problem.message),
        suggestion: None,
        guarded: problem.need.is_optional(),
        from_example: false,
        told_by_build: problem.need == Need::Later,
    });
}

/// The files to check and where their imports are found.
struct Program {
    files: Vec<PathBuf>,
    problems: Vec<Problem>,
    search: Search,
    shown_from: PathBuf,
}

enum Search {
    /// One program, so every file sees the same modules.
    Script(Resolver),
    /// Any file may be a script of its own.
    Directory {
        root: PathBuf,
        /// Directories of scripts that may import the files.
        scripts: Vec<PathBuf>,
    },
}

impl Program {
    fn find(path: Option<&str>, current_directory: &Path) -> io::Result<Self> {
        let current_directory = current_directory.canonicalize()?;
        let start = path.map_or_else(
            || current_directory.clone(),
            |path| current_directory.join(path),
        );
        let start = start
            .canonicalize()
            .map_err(|error| named(&error, &start))?;
        if !start.is_dir() {
            let contents = bundle::inspect(&start)?;
            return Ok(Self {
                files: contents.sources,
                problems: contents.problems,
                search: Search::Script(contents.resolver),
                shown_from: current_directory,
            });
        }
        let config = project_config::discover(&start)?;
        // Without a name, the project around the current directory counts.
        let directory = match (&config, path) {
            (Some(config), None) => config.root.clone(),
            _ => start.clone(),
        };
        let mut files = BTreeSet::new();
        collect_files(&directory, &mut files)?;
        let mut problems = Vec::new();
        let mut scripts = vec![start.clone()];
        if let Some(config) = &config {
            let entry = config.root.join(&config.entry);
            scripts.extend(entry.parent().map(Path::to_owned));
            // The program may use files that the search above leaves out.
            if path.is_none() && entry.is_file() {
                let contents = bundle::inspect(&entry)?;
                files.extend(contents.sources);
                problems = contents.problems;
            }
        }
        if files.is_empty() {
            return Err(io::Error::other(format!(
                "no Python files in {}",
                directory.display()
            )));
        }
        if files.len() > MAX_FILES {
            return Err(io::Error::other(format!(
                "more than {MAX_FILES} Python files; name a smaller directory"
            )));
        }
        Ok(Self {
            files: files.into_iter().collect(),
            problems,
            search: Search::Directory {
                root: config.map_or(start, |config| config.root),
                scripts,
            },
            shown_from: current_directory,
        })
    }

    fn shown(&self, path: &Path) -> String {
        path.strip_prefix(&self.shown_from)
            .unwrap_or(path)
            .to_string_lossy()
            .into_owned()
    }

    fn resolver(&self, path: &Path) -> Cow<'_, Resolver> {
        match &self.search {
            Search::Script(resolver) => Cow::Borrowed(resolver),
            Search::Directory { root, scripts } => Cow::Owned(Resolver::for_file(
                path.parent().unwrap_or(root),
                scripts,
                root,
            )),
        }
    }
}

/// Every Python file below `directory`, without generated and hidden ones.
fn collect_files(directory: &Path, files: &mut BTreeSet<PathBuf>) -> io::Result<()> {
    let mut entries = fs::read_dir(directory)
        .map_err(|error| named(&error, directory))?
        .collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // file_type does not follow symbolic links, so there are no cycles.
        let kind = entry.file_type()?;
        let skipped = name.starts_with('.')
            || matches!(
                name.as_ref(),
                "__pycache__" | "node_modules" | "dist" | "build" | "venv"
            );
        if kind.is_dir() && !skipped {
            collect_files(&entry.path(), files)?;
        } else if kind.is_file() && name.ends_with(".py") {
            files.insert(entry.path());
        }
        if files.len() > MAX_FILES {
            break;
        }
    }
    Ok(())
}

/// Turns byte offsets into lines and columns, both counted from one.
struct Lines<'a> {
    source: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(source: &'a str) -> Self {
        let after_newline = source
            .match_indices('\n')
            .map(|(offset, _)| offset.saturating_add(1));
        Self {
            source,
            starts: std::iter::once(0).chain(after_newline).collect(),
        }
    }

    fn position(&self, offset: usize) -> (usize, usize) {
        let line = self.starts.partition_point(|start| *start <= offset);
        let start = self
            .starts
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(0);
        let column = self
            .source
            .get(start..offset)
            .map_or(0, |text| text.chars().count());
        (line, column.saturating_add(1))
    }

    fn locate(&self, finding: Finding, file: &str) -> Located {
        let start = finding.range.start().to_usize();
        let end = finding.range.end().to_usize();
        // Point at the first line of a statement, not at its whole body.
        let end = self
            .source
            .get(start..end)
            .and_then(|text| text.find('\n'))
            .map_or(end, |length| start.saturating_add(length));
        let (line, column) = self.position(start);
        let (end_line, end_column) = self.position(end);
        Located {
            file: file.to_owned(),
            line,
            column,
            end_line,
            end_column,
            status: finding.verdict,
            kind: finding.kind,
            reason: finding.reason,
            suggestion: finding.suggestion,
            guarded: finding.guarded,
            from_example: finding.from_example,
            told_by_build: finding.name == ignored::FINALIZER,
            name: finding.name,
        }
    }
}

fn write_text(report: &Report, stdout: &mut dyn Write) -> io::Result<()> {
    // The same gap often occurs many times, so show it once with all lines.
    let mut groups: Vec<(&Located, Vec<usize>)> = Vec::new();
    let mut index = BTreeMap::new();
    let shown = |finding: &&Located| !finding.guarded;
    let (differences, problems): (Vec<_>, Vec<_>) = report
        .findings
        .iter()
        .filter(shown)
        .partition(|finding| finding.status == Verdict::Different);
    let any = !problems.is_empty();
    for finding in problems {
        let key = (
            &finding.file,
            finding.status,
            &finding.name,
            &finding.reason,
        );
        let position = *index.entry(key).or_insert(groups.len());
        match groups.get_mut(position) {
            Some((_, lines)) => lines.push(finding.line),
            None => groups.push((finding, Vec::new())),
        }
    }
    for (finding, more) in groups {
        let (color, label) = match finding.status {
            Verdict::Invalid => (RED, "invalid"),
            Verdict::Unsupported => (RED, "unsupported"),
            Verdict::Different => (YELLOW, "different"),
            Verdict::Unknown => (YELLOW, "unknown"),
        };
        writeln!(
            stdout,
            "{BOLD}{}:{}:{}{RESET} {color}{label}{RESET} {}",
            finding.file, finding.line, finding.column, finding.reason
        )?;
        if let Some(suggestion) = &finding.suggestion {
            writeln!(stdout, "    {suggestion}")?;
        }
        if !more.is_empty() {
            let shown: Vec<_> = more.iter().take(10).map(ToString::to_string).collect();
            let rest = if more.len() > shown.len() {
                " and more"
            } else {
                ""
            };
            writeln!(
                stdout,
                "    {DIM}Also on line {}{rest}{RESET}",
                shown.join(", ")
            )?;
        }
    }
    if any {
        writeln!(stdout)?;
    }
    write_differences(&differences, stdout)?;
    write_summary(report, stdout)
}

/// A difference concerns some uses of a name, and rarely this one. One line for
/// each keeps the list of real problems readable.
fn write_differences(findings: &[&Located], stdout: &mut dyn Write) -> io::Result<()> {
    let mut seen = BTreeSet::new();
    if !findings.is_empty() {
        writeln!(
            stdout,
            "{BOLD}Known differences from Python in what this program uses:{RESET}"
        )?;
    }
    for finding in findings {
        if seen.insert(&finding.reason) {
            let reason = finding.reason.replacen(" differs from Python:", ":", 1);
            writeln!(
                stdout,
                "  {} {DIM}({}:{}){RESET}",
                reason.trim_end_matches('.'),
                finding.file,
                finding.line
            )?;
        }
    }
    if !findings.is_empty() {
        writeln!(stdout)?;
    }
    Ok(())
}

fn write_summary(report: &Report, stdout: &mut dyn Write) -> io::Result<()> {
    let summary = &report.summary;
    let plural = |count: usize, one: &str, many: &str| {
        format!("{count} {}", if count == 1 { one } else { many })
    };
    let files = plural(report.files.len(), "file", "files");
    if summary.invalid > 0 || summary.unsupported > 0 {
        let mut parts = Vec::new();
        if summary.invalid > 0 {
            parts.push(format!("{} not valid Python 3.12", summary.invalid));
        }
        if summary.unsupported > 0 {
            parts.push(format!("{} unsupported", summary.unsupported));
        }
        writeln!(stdout, "{RED}✗{RESET} {files}: {}", parts.join(", "))?;
    } else {
        writeln!(stdout, "{GREEN}✓{RESET} {files}: nothing unsupported found")?;
    }
    if summary.different > 0 {
        writeln!(
            stdout,
            "  {} from Python",
            plural(summary.different, "use differs", "uses differ")
        )?;
    }
    if summary.unknown > 0 {
        writeln!(
            stdout,
            "  {} not be decided from the source",
            plural(summary.unknown, "use could", "uses could")
        )?;
    }
    if summary.guarded > 0 {
        writeln!(
            stdout,
            "  {DIM}{} that the program handles itself (see --json){RESET}",
            plural(summary.guarded, "finding", "findings")
        )?;
    }
    if summary.untested > 0 {
        writeln!(
            stdout,
            "  {DIM}{} here without a test against CPython yet (see --json){RESET}",
            plural(summary.untested, "name is used", "names are used")
        )?;
    }
    if report.python.is_none() {
        writeln!(
            stdout,
            "  {YELLOW}This build has no conformance data, so only syntax and Kipferl's own modules were checked.{RESET}"
        )?;
    }
    Ok(())
}

pub fn help() -> String {
    format!(
        "{BOLD}Kipferl check{RESET} - Find what Kipferl does not support, without running the app\n\n{DIM}USAGE:{RESET}\n    kipferl check [file.py | directory] [OPTIONS]\n\n{DIM}ARGUMENTS:{RESET}\n    [file.py]        Check a script and the local files it imports\n    [directory]      Check every Python file in it\n                     (default: the project around the current directory)\n\n{DIM}OPTIONS:{RESET}\n    --json           Print the result as JSON, for tools and coding agents\n    --schema         Print the JSON Schema of that output\n    --strict         Fail on differences and unknowns too\n    --status <file>  Use another conformance status file (Kipferl development)\n    -h, --help       Show this help\n\n{DIM}RESULTS:{RESET}\n    unsupported      Fails in Kipferl\n    different        Works, with a known difference from Python\n    unknown          Cannot be decided by reading the source\n    invalid          Not valid Python 3.12\n\n{DIM}EXIT STATUS:{RESET}\n    0  nothing unsupported found\n    1  something is unsupported or invalid\n    2  the check could not run\n\n{DIM}EXAMPLES:{RESET}\n    kipferl check\n    kipferl check app.py\n    kipferl check --json\n"
    )
}

#[cfg(test)]
mod tests;
