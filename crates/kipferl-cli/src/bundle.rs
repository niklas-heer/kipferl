//! Dependency discovery and portable Python payloads for the universal loader.
use crate::encoding::base64_encode;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

use kipferl_format::{V2AssetFile, V2Module, V2Payload};

use crate::check::needs::{self, Need, Needs};
use crate::named_error::at;
use crate::{builtin_modules, check, dependencies, project_config, run_command, tree_shake};

const MAX_FILES: usize = 1024;
const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const HELPER: &str = "__kipferl_bundle_runtime";
/// Installed packages, below the project.
const PACKAGES: &str = ".kipferl/packages";
/// Python files that `build` writes may meet an older runtime.
const RUNTIME_CHECK: &str = concat!(
    "if not hasattr(__import__('sys'), '_kipferl_packed_program'):\n    raise SystemExit('Error: this file needs the pocketpy-kipferl runtime of Kipferl ",
    env!("CARGO_PKG_VERSION"),
    " or newer')\n"
);

pub struct Bundle {
    pub(crate) python: Vec<u8>,
    pub(crate) v2_payload: V2Payload,
    pub(crate) analysis: tree_shake::Analysis,
    pub(crate) module_count: usize,
    pub(crate) asset_count: usize,
    pub(crate) has_dependencies: bool,
    /// Every file read into this bundle: the entry script, modules and assets.
    pub(crate) inputs: Vec<PathBuf>,
    /// Imports without a module that do not stop the program at its start.
    pub(crate) left_out: Vec<LeftOut>,
    /// Reason build-time syntax checking was skipped (for example, `noexec` or
    /// unwritable cache/temp directories). Actual syntax errors still fail the build.
    pub(crate) preflight_warning: Option<String>,
    pub(crate) syntax_warnings: Vec<SyntaxWarning>,
    /// Where the user's own files have a `__del__`, which never runs.
    pub(crate) finalizers: Vec<String>,
}

/// What the compiler says about a line of the user's own code. The finished
/// program does not compile that code again, so only `build` can show it.
pub struct SyntaxWarning {
    /// `file.py:3`.
    pub(crate) place: String,
    pub(crate) message: String,
    /// The line itself.
    pub(crate) code: String,
}

/// An import whose module is not in the bundle.
pub struct LeftOut {
    pub(crate) name: String,
    /// `file.py:3`.
    pub(crate) place: String,
    /// Whether the program works without it.
    pub(crate) is_optional: bool,
}

/// The files of a program, found but not packed yet.
pub struct Contents {
    /// The Python files that `build` packs: the entry script and all modules.
    pub(crate) sources: Vec<PathBuf>,
    /// Every file that `build` reads, so also the assets.
    pub(crate) inputs: Vec<PathBuf>,
    /// Directories that `build` packs with everything in them.
    pub(crate) asset_directories: Vec<PathBuf>,
    /// Imports that `build` cannot satisfy. Only `inspect` collects them.
    pub(crate) problems: Vec<Problem>,
    /// The same as in the bundle. `inspect` gives problems instead.
    pub(crate) left_out: Vec<LeftOut>,
    /// The same as in the bundle. `inspect` leaves them out.
    pub(crate) syntax_warnings: Vec<SyntaxWarning>,
    /// The same as in the bundle. `inspect` leaves them out.
    pub(crate) finalizers: Vec<String>,
    pub(crate) resolver: Resolver,
}

/// An import that no file can satisfy, for example `from .. import x` outside
/// of a package.
pub struct Problem {
    pub(crate) path: PathBuf,
    /// Counts from one.
    pub(crate) line: usize,
    pub(crate) message: String,
    /// `build` refuses only what the program needs to start.
    pub(crate) need: Need,
}

/// Finds the file of an imported module. Everything that packs, runs or checks
/// a program uses this one, so all of them mean the same files.
#[derive(Clone)]
pub struct Resolver {
    root: PathBuf,
    /// Searched in this order.
    import_roots: Vec<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Build,
    /// `run` and `dev` leave unknown imports to the interpreter.
    Development,
    /// Also continues after an import that `build` refuses.
    Inspect,
}

struct Module {
    path: PathBuf,
    import_root: PathBuf,
    raw_source: String,
    source: String,
}

/// An import that finds no module.
struct Missing {
    name: String,
    /// Why `build` refuses it, if the program needs it.
    error: io::Error,
}

/// Where an import statement is: the module with it, or `None` for the entry
/// script, and the offset in its source.
type Place = (Option<String>, usize);

impl Module {
    /// Its path, and its source before and after the preparation.
    fn sources(&self) -> (&Path, &str, &str) {
        (&self.path, &self.raw_source, &self.source)
    }
}

struct AssetEntry {
    data: Vec<u8>,
    executable: bool,
}

struct Collector {
    root: PathBuf,
    resolver: Resolver,
    entry: PathBuf,
    modules: BTreeMap<String, Module>,
    assets: BTreeMap<PathBuf, AssetEntry>,
    asset_directories: BTreeSet<PathBuf>,
    asset_paths: BTreeSet<PathBuf>,
    total_bytes: usize,
    read_paths: BTreeSet<PathBuf>,
    development: bool,
    /// Imports that `build` refuses, when they must not stop the collection.
    problems: Option<Vec<Problem>>,
    /// Modules that an import statement loads.
    loads: Vec<(Place, String)>,
    /// What this program lacks may be less important than it looks. The files
    /// around an import decide that, so all of them come first.
    missing: Vec<(Place, PathBuf, Missing)>,
    analysis_source: String,
}

/// How the program needs one of its files, and that file its imports.
struct FileNeed {
    file: Need,
    statements: Needs,
}

impl FileNeed {
    /// How the program needs the import that starts at `start`.
    fn of_statement(&self, start: usize) -> Need {
        let statement = self.statements.get(&start).copied();
        statement.unwrap_or(Need::Start).within(self.file)
    }
}

/// What `build` needs besides the collected files.
struct Gathered {
    collector: Collector,
    raw_entry_source: String,
    entry_source: String,
    has_dependencies: bool,
    left_out: Vec<LeftOut>,
}

impl Gathered {
    fn contents(self) -> Contents {
        self.collector.contents(self.left_out)
    }
}

pub fn build(script: &Path, assets: &[PathBuf]) -> io::Result<Bundle> {
    collect(script, assets, false)
}

/// The files that `build` would pack and read. Nothing is written.
pub fn contents(script: &Path, assets: &[PathBuf]) -> io::Result<Contents> {
    let gathered = gather(script, assets, Purpose::Build)?;
    // An error is for the build, which explains it.
    let warnings = gathered
        .collector
        .preflight(&gathered.raw_entry_source, &gathered.entry_source, None)
        .unwrap_or_default();
    let finalizers = gathered.collector.finalizers(&gathered.raw_entry_source)?;
    Ok(Contents {
        syntax_warnings: warnings,
        finalizers,
        ..gathered.contents()
    })
}

/// The Python files that `build` would pack, also when it would refuse some of
/// their imports.
pub fn inspect(script: &Path) -> io::Result<Contents> {
    Ok(gather(script, &[], Purpose::Inspect)?.contents())
}

/// `script_name` is what the user typed. As in `CPython`, the program finds it
/// in `sys.argv[0]`, and the whole path in `__file__`.
pub fn development_source(script: &Path, script_name: &str) -> io::Result<String> {
    let Gathered {
        collector,
        entry_source,
        ..
    } = gather(script, &[], Purpose::Development)?;
    collector.bootstrap(&entry_source, script_name)
}

pub fn development_payload(script: &Path) -> io::Result<V2Payload> {
    Ok(collect(script, &[], true)?.v2_payload)
}

fn gather(script: &Path, explicit_assets: &[PathBuf], purpose: Purpose) -> io::Result<Gathered> {
    if fs::symlink_metadata(script)
        .map_err(at(script))?
        .file_type()
        .is_symlink()
    {
        return Err(invalid("input scripts must not be symbolic links"));
    }
    let absolute = script.canonicalize().map_err(at(script))?;
    let parent = absolute
        .parent()
        .ok_or_else(|| invalid("script has no parent directory"))?;
    let config = project_config::discover(parent)?;
    let root = config
        .as_ref()
        .map_or_else(|| parent.to_owned(), |config| config.root.clone());
    let mut collector = Collector {
        entry: absolute
            .strip_prefix(&root)
            .map_err(|_| invalid("script is outside project root"))?
            .to_owned(),
        resolver: Resolver {
            root: root.clone(),
            import_roots: vec![parent.to_owned()],
        },
        root,
        modules: BTreeMap::new(),
        assets: BTreeMap::new(),
        asset_directories: BTreeSet::new(),
        asset_paths: BTreeSet::new(),
        total_bytes: 0,
        read_paths: BTreeSet::new(),
        development: purpose != Purpose::Build,
        problems: (purpose == Purpose::Inspect).then(Vec::new),
        loads: Vec::new(),
        missing: Vec::new(),
        analysis_source: String::new(),
    };
    let project = collector.root.clone();
    if parent != project {
        collector.resolver.import_roots.push(project.clone());
    }
    let installed = if purpose == Purpose::Inspect {
        // Packages that need `kipferl sync` can still be read.
        Some(packages_directory(&project)).filter(|packages| packages.is_dir())
    } else {
        dependencies::validate_installation(&project)?
    };
    if let Some(packages) = &installed {
        collector.resolver.import_roots.push(packages.clone());
    }
    let entry_path = collector.entry.clone();
    let raw_entry_source = collector.read_source(&entry_path)?;
    let entry_source = collector.prepare_source(&entry_path, None, &raw_entry_source)?;
    let left_out = collector.settle_missing(&raw_entry_source)?;
    if purpose != Purpose::Inspect
        && let Some(packages) = &installed
    {
        // Keep package resources available in both development and standalone
        // execution. Imported Python sources are replaced by prepared wrappers.
        let relative = packages
            .strip_prefix(&project)
            .map_err(|_| invalid("installed packages must be inside the project"))?;
        collector.add_asset(relative, 0)?;
    }
    // prepare_source discovers imports recursively, including imports inside functions.
    if purpose == Purpose::Build {
        let configured = config
            .as_ref()
            .map_or(&[][..], |config| config.assets.as_slice());
        let configured = configured
            .iter()
            .map(|asset| (asset, "\"assets\" in kipferl.json"));
        let explicit = explicit_assets.iter().map(|asset| (asset, "--asset"));
        for (asset, setting) in configured.chain(explicit) {
            validate_relative(asset)?;
            let path = project.join(asset);
            if !path.exists() && !path.is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "asset '{}' not found: there is no {}. Create it or correct {setting}. The path starts at the project folder.",
                        asset.display(),
                        path.display()
                    ),
                ));
            }
            collector.add_asset(asset, 0)?;
        }
    }
    Ok(Gathered {
        collector,
        raw_entry_source,
        entry_source,
        has_dependencies: installed.is_some(),
        left_out,
    })
}

fn collect(script: &Path, explicit_assets: &[PathBuf], development: bool) -> io::Result<Bundle> {
    let purpose = if development {
        Purpose::Development
    } else {
        Purpose::Build
    };
    let Gathered {
        collector,
        raw_entry_source,
        entry_source,
        has_dependencies,
        left_out,
    } = gather(script, explicit_assets, purpose)?;
    let mut analysis = tree_shake::analyze(&collector.analysis_source);
    analysis
        .reasons
        .retain(|reason| reason != "relative import cannot be resolved statically");
    if analysis.reasons.is_empty() {
        analysis.profile = tree_shake::RuntimeProfile::Core;
    }
    if has_dependencies {
        analysis.profile = tree_shake::RuntimeProfile::Full;
        analysis.reasons.push(
            "PyPI dependencies use the full runtime against which compatibility is checked"
                .to_owned(),
        );
    }
    let python = collector.bootstrap(&entry_source, &script.to_string_lossy())?;
    let v2_payload = collector.build_v2_payload(&raw_entry_source)?;
    let mut preflight_warning = None;
    let mut syntax_warnings = Vec::new();
    let mut finalizers = Vec::new();
    if !development {
        finalizers = collector.finalizers(&raw_entry_source)?;
        match collector.preflight(&raw_entry_source, &entry_source, Some(&python)) {
            Ok(warnings) => syntax_warnings = warnings,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem
                ) =>
            {
                preflight_warning = Some(error.to_string());
            }
            Err(error) => return Err(error),
        }
    }
    Ok(Bundle {
        inputs: collector.inputs(),
        python: python.into_bytes(),
        v2_payload,
        analysis,
        module_count: collector.modules.len(),
        has_dependencies,
        left_out,
        preflight_warning,
        syntax_warnings,
        finalizers,
        asset_count: collector
            .assets
            .len()
            .saturating_add(collector.asset_directories.len()),
    })
}

fn packages_directory(root: &Path) -> PathBuf {
    root.join(PACKAGES)
}

impl Resolver {
    /// For a file that may be a script of its own or a module of one of the
    /// `scripts` directories.
    pub(crate) fn for_file(directory: &Path, scripts: &[PathBuf], root: &Path) -> Self {
        let mut import_roots = vec![directory.to_owned()];
        import_roots.extend_from_slice(scripts);
        import_roots.extend([root.to_owned(), packages_directory(root)]);
        Self {
            root: root.to_owned(),
            import_roots,
        }
    }

    /// The file of a module and whether it belongs to an installed package.
    pub(crate) fn find(&self, name: &str) -> Option<(PathBuf, bool)> {
        // An own module always wins over a file with its name.
        if builtin_modules::contains(name) {
            return None;
        }
        let (relative, _) = self.resolve(name).ok()??;
        let path = self.root.join(relative);
        let installed = path.starts_with(packages_directory(&self.root));
        Some((path, installed))
    }

    fn checked_path(&self, relative: &Path) -> io::Result<PathBuf> {
        validate_relative(relative)?;
        let mut path = self.root.clone();
        for component in relative.components() {
            path.push(component);
            if fs::symlink_metadata(&path)
                .map_err(at(relative))?
                .file_type()
                .is_symlink()
            {
                return Err(invalid(&format!(
                    "{}: symbolic links cannot be bundled",
                    relative.display()
                )));
            }
        }
        Ok(path)
    }

    fn resolve(&self, name: &str) -> io::Result<Option<(PathBuf, PathBuf)>> {
        if name.len() > 63 {
            return Err(invalid(&format!(
                "module name '{name}' exceeds PocketPy's 63-byte limit; shorten the package/module name"
            )));
        }
        if name == HELPER {
            return Err(invalid(
                "__kipferl_bundle_runtime is reserved by the packager; rename this module",
            ));
        }
        if name.is_empty()
            || name.split('.').any(|part| {
                part.is_empty()
                    || !part
                        .chars()
                        .all(|character| character == '_' || character.is_ascii_alphanumeric())
            })
        {
            return Err(invalid(&format!("invalid local module name '{name}'")));
        }
        for root in &self.import_roots {
            for suffix in [
                format!("{}/__init__.py", name.replace('.', "/")),
                format!("{}.py", name.replace('.', "/")),
            ] {
                let candidate = root.join(suffix);
                match fs::symlink_metadata(&candidate) {
                    Ok(_) => {
                        let relative = candidate
                            .strip_prefix(&self.root)
                            .map_err(|_| invalid("module escapes project root"))?
                            .to_owned();
                        self.checked_path(&relative)?;
                        return Ok(Some((
                            relative,
                            root.strip_prefix(&self.root)
                                .unwrap_or_else(|_| Path::new(""))
                                .to_owned(),
                        )));
                    }
                    // Without a folder of this name there is no package: it can
                    // be missing, or a file.
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                        ) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(None)
    }
}

impl Collector {
    fn inputs(&self) -> Vec<PathBuf> {
        let absolute = |path: &PathBuf| self.root.join(path);
        self.read_paths.iter().map(absolute).collect()
    }

    fn contents(self, left_out: Vec<LeftOut>) -> Contents {
        let absolute = |path: &PathBuf| self.root.join(path);
        // Two names can lead to one file.
        let sources: BTreeSet<_> = std::iter::once(&self.entry)
            .chain(self.modules.values().map(|module| &module.path))
            .map(absolute)
            .collect();
        Contents {
            sources: sources.into_iter().collect(),
            inputs: self.inputs(),
            asset_directories: self.asset_directories.iter().map(absolute).collect(),
            problems: self.problems.unwrap_or_default(),
            left_out,
            syntax_warnings: Vec::new(),
            finalizers: Vec::new(),
            resolver: self.resolver,
        }
    }

    fn read_file(&mut self, relative: &Path, limit: usize) -> io::Result<Vec<u8>> {
        let path = self.resolver.checked_path(relative)?;
        if !fs::symlink_metadata(&path).map_err(at(relative))?.is_file() {
            return Err(invalid(&format!(
                "{}: expected a regular file",
                relative.display()
            )));
        }
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
            .map_err(at(relative))?;
        if !file.metadata().map_err(at(relative))?.is_file() {
            return Err(invalid(&format!(
                "{}: expected a regular file",
                relative.display()
            )));
        }
        let mut data = Vec::new();
        file.take(
            u64::try_from(limit)
                .map_err(io::Error::other)?
                .saturating_add(1),
        )
        .read_to_end(&mut data)
        .map_err(at(relative))?;
        if data.len() > limit {
            return Err(invalid(&format!(
                "{} exceeds the {} MiB file limit",
                relative.display(),
                limit / (1024 * 1024)
            )));
        }
        if self.read_paths.insert(relative.to_owned()) {
            self.total_bytes = self
                .total_bytes
                .checked_add(data.len())
                .ok_or_else(|| invalid("bundle byte count overflow"))?;
            if self.read_paths.len() > MAX_FILES || self.total_bytes > MAX_TOTAL_BYTES {
                return Err(invalid(
                    "bundle exceeds 1,024 files or 32 MiB; include only application resources",
                ));
            }
        }
        Ok(data)
    }

    fn read_source(&mut self, relative: &Path) -> io::Result<String> {
        let bytes = self.read_file(relative, 1024 * 1024)?;
        let source = String::from_utf8(bytes).map_err(|_| {
            invalid(&format!(
                "{}: Python source must be UTF-8",
                relative.display()
            ))
        })?;
        if source.contains('\0') {
            return Err(invalid(&format!(
                "{}: Python source contains a NUL byte",
                relative.display()
            )));
        }
        let transformed = match run_command::transform_source(&source) {
            Err(_) if self.problems.is_some() => source,
            transformed => transformed?,
        };
        self.analysis_source.push_str(&transformed);
        self.analysis_source.push('\n');
        Ok(transformed)
    }

    fn add_module(&mut self, name: &str) -> io::Result<bool> {
        if self.modules.contains_key(name) {
            return Ok(true);
        }
        let Some((path, import_root)) = self.resolver.resolve(name)? else {
            return Ok(false);
        };
        let source = self.read_source(&path)?;
        // Mark before recursing so circular imports terminate.
        self.modules.insert(
            name.to_owned(),
            Module {
                path: path.clone(),
                import_root,
                raw_source: source.clone(),
                source: String::new(),
            },
        );
        let parts: Vec<_> = name.split('.').collect();
        for end in 1..parts.len() {
            let parent = parts
                .iter()
                .take(end)
                .copied()
                .collect::<Vec<_>>()
                .join(".");
            if !self.add_module(&parent)? {
                return Err(invalid(&format!(
                    "{}: local package '{parent}' needs an __init__.py file",
                    path.display()
                )));
            }
        }
        let source = self.prepare_source(&path, Some(name), &source)?;
        self.modules
            .get_mut(name)
            .ok_or_else(|| {
                io::Error::other("discovered module was lost during dependency collection")
            })?
            .source = source;
        Ok(true)
    }

    /// Remember that an import statement loads a module, and so its packages.
    fn record_load(&mut self, place: &Place, name: &str) {
        for package in packages_of(name).chain([name]) {
            self.loads.push((place.clone(), package.to_owned()));
        }
    }

    /// Add the packages around a module that does not exist. Python loads them
    /// before it notices.
    fn add_packages_of(
        &mut self,
        name: &str,
        place: &Place,
        loads: &mut Vec<(String, bool)>,
    ) -> io::Result<()> {
        for package in packages_of(name) {
            if builtin_modules::contains(package) {
                continue;
            }
            if !self.add_module(package)? {
                break;
            }
            self.record_load(place, package);
            loads.push((package.to_owned(), false));
        }
        Ok(())
    }

    /// Decide what each missing module means. Fails if the program needs one to
    /// start, and returns the others.
    fn settle_missing(&mut self, entry_source: &str) -> io::Result<Vec<LeftOut>> {
        let missing = std::mem::take(&mut self.missing);
        if missing.is_empty() {
            return Ok(Vec::new());
        }
        let files = self.file_needs(entry_source)?;
        let mut left_out = Vec::new();
        for ((module, start), path, Missing { name, error }) in missing {
            let need = files
                .get(&module)
                .map_or(Need::Start, |file| file.of_statement(start));
            let source = module.as_ref().map_or(entry_source, |module| {
                self.modules
                    .get(module)
                    .map_or("", |module| module.raw_source.as_str())
            });
            let line = line_after(source.get(..start).unwrap_or(""));
            if self.problems.is_some() {
                self.add_problem(&path, line, &error, need);
            } else if need == Need::Start {
                return Err(error);
            } else {
                left_out.push(LeftOut {
                    name,
                    place: format!("{}:{line}", path.display()),
                    is_optional: need.is_optional(),
                });
            }
        }
        Ok(left_out)
    }

    /// How the program needs each of its files. A file is needed as much as the
    /// strongest import of it.
    fn file_needs(&self, entry_source: &str) -> io::Result<HashMap<Option<String>, FileNeed>> {
        let support = check::embedded()?;
        let mut files = HashMap::from([(
            None,
            FileNeed {
                file: Need::Start,
                statements: needs::of_source(entry_source, &support),
            },
        )]);
        for (name, module) in &self.modules {
            files.insert(
                Some(name.clone()),
                FileNeed {
                    file: Need::Never,
                    statements: needs::of_source(&module.raw_source, &support),
                },
            );
        }
        // Needs only grow, so this ends also when files import each other.
        let mut changed = true;
        while std::mem::take(&mut changed) {
            for ((importer, start), imported) in &self.loads {
                let need = files
                    .get(importer)
                    .map_or(Need::Never, |importer| importer.of_statement(*start));
                if let Some(imported) = files.get_mut(&Some(imported.clone()))
                    && imported.file < need
                {
                    imported.file = need;
                    changed = true;
                }
            }
        }
        Ok(files)
    }

    fn add_problem(&mut self, path: &Path, line: usize, error: &io::Error, need: Need) {
        let message = error.to_string();
        let problem = Problem {
            path: self.root.join(path),
            line,
            message: message
                .strip_prefix(&format!("{}: ", path.display()))
                .unwrap_or(&message)
                .to_owned(),
            need,
        };
        self.problems.get_or_insert_default().push(problem);
    }

    /// Add the modules behind one name of an import statement. `loads` gets
    /// each local module, and whether it is a member of another one.
    fn add_import(
        &mut self,
        statement: &tree_shake::ImportStatement,
        imported: &str,
        module: Option<&str>,
        path: &Path,
        source: &str,
        loads: &mut Vec<(String, bool)>,
    ) -> io::Result<()> {
        let place = (module.map(str::to_owned), statement.start);
        let name = match resolve_relative(imported, module, path) {
            Ok(name) => name,
            Err(error) => {
                let name = imported.to_owned();
                self.missing
                    .push((place, path.to_owned(), Missing { name, error }));
                return Ok(());
            }
        };
        if builtin_modules::contains(&name) {
            if builtin_modules::is_namespace(&name) {
                for member in &statement.members {
                    let child = format!("{name}.{member}");
                    if !builtin_modules::contains(&child) {
                        let error = invalid(&format!(
                            "{}: unsupported import '{child}'; use a supported Kipferl submodule",
                            path.display()
                        ));
                        let missing = Missing { name: child, error };
                        self.missing.push((place.clone(), path.to_owned(), missing));
                    }
                }
            }
            if self.resolver.resolve(&name)?.is_some() {
                return Err(invalid(&format!(
                    "{}: local module '{name}' conflicts with a built-in Kipferl module; rename the local file/package",
                    path.display()
                )));
            }
            return Ok(());
        }
        if !self.add_module(&name)? {
            self.add_packages_of(&name, &place, loads)?;
            if self.development && self.problems.is_none() {
                // Let the interpreter report runtime-only/dynamic availability in run/dev.
                return Ok(());
            }
            let prefix = source
                .get(..statement.start)
                .ok_or_else(|| invalid("invalid import source span"))?;
            let error = unsupported_import(path, prefix, &name);
            self.missing
                .push((place, path.to_owned(), Missing { name, error }));
            return Ok(());
        }
        self.record_load(&place, &name);
        loads.push((name.clone(), false));
        for member in &statement.members {
            let child = format!("{name}.{member}");
            if self.add_module(&child)? {
                self.record_load(&place, &child);
                loads.push((child, true));
            }
        }
        Ok(())
    }

    fn prepare_source(
        &mut self,
        path: &Path,
        module: Option<&str>,
        source: &str,
    ) -> io::Result<String> {
        let mut insertions = Vec::new();
        for statement in tree_shake::import_statements(source) {
            let mut loads = Vec::new();
            for imported in &statement.modules {
                let Err(error) =
                    self.add_import(&statement, imported, module, path, source, &mut loads)
                else {
                    continue;
                };
                if self.problems.is_none() {
                    return Err(error);
                }
                let line = line_after(source.get(..statement.start).unwrap_or(""));
                self.add_problem(path, line, &error, Need::Start);
            }
            if !statement.is_from && statement.modules.iter().any(|name| name.contains('.')) {
                let mut replacement = String::new();
                for (name, alias) in statement.modules.iter().zip(&statement.aliases) {
                    let root = name.split('.').next().unwrap_or(name);
                    let load = |module: &str| self.module_load(module);
                    if let Some(alias) = alias {
                        // Native alias traversal preserves overwritten parent attributes
                        // and falls back to the module cache when attributes are deleted.
                        write!(replacement, "{}; import {name} as {alias}; ", load(name))
                            .map_err(io::Error::other)?;
                    } else {
                        if root != name {
                            write!(replacement, "{}; ", load(name)).map_err(io::Error::other)?;
                        }
                        // A failed dotted import must not bind the root in the caller.
                        write!(replacement, "{root} = {}; ", load(root))
                            .map_err(io::Error::other)?;
                    }
                }
                let newline_count = source
                    .get(statement.start..statement.end)
                    .ok_or_else(|| invalid("invalid import source span"))?
                    .bytes()
                    .filter(|byte| *byte == b'\n')
                    .count();
                replacement.truncate(replacement.len().saturating_sub(2));
                let continuation = if source.as_bytes().get(statement.end) == Some(&b';') {
                    "\\\n"
                } else {
                    "\n"
                };
                replacement.push_str(&continuation.repeat(newline_count));
                insertions.push((statement.start, statement.end, replacement));
            } else if !loads.is_empty() {
                let mut prefix = String::new();
                for (name, member) in loads {
                    let method = if member { "load_member" } else { "load" };
                    write!(
                        prefix,
                        "__import__('{HELPER}').{method}({}); ",
                        run_command::python_string(&name)
                    )
                    .map_err(io::Error::other)?;
                }
                insertions.push((statement.start, statement.start, prefix));
            }
        }
        let mut transformed = source.to_owned();
        for (start, end, replacement) in insertions.into_iter().rev() {
            transformed.replace_range(start..end, &replacement);
        }
        Ok(transformed)
    }

    /// The expression that imports a module.
    fn module_load(&self, module: &str) -> String {
        let name = run_command::python_string(module);
        if self.modules.contains_key(module) {
            return format!("__import__('{HELPER}').load({name})");
        }
        let import = format!("__import__({name}, None, None, ['__name__'])");
        // Python loads the package before it notices that the module is missing.
        packages_of(module)
            .rev()
            .find(|package| self.modules.contains_key(*package))
            .map_or_else(
                || import.clone(),
                |package| format!("({}, {import})[1]", self.module_load(package)),
            )
    }

    fn add_asset(&mut self, relative: &Path, depth: usize) -> io::Result<()> {
        if depth > 32 {
            return Err(invalid("asset directories may be at most 32 levels deep"));
        }
        if !self.asset_paths.insert(relative.to_owned()) {
            return Ok(());
        }
        if self.asset_paths.len() > MAX_FILES {
            return Err(invalid("asset selection exceeds 1,024 files/directories"));
        }
        let path = self.resolver.checked_path(relative)?;
        if path.is_dir() {
            self.asset_directories.insert(relative.to_owned());
            let mut entries = fs::read_dir(&path)
                .map_err(at(relative))?
                .take(MAX_FILES + 1)
                .collect::<Result<Vec<_>, _>>()?;
            entries.sort_by_key(std::fs::DirEntry::file_name);
            if entries.len() > MAX_FILES {
                return Err(invalid("asset directory exceeds 1,024 entries"));
            }
            for entry in entries {
                self.add_asset(&relative.join(entry.file_name()), depth.saturating_add(1))?;
            }
        } else {
            if relative == self.entry || self.modules.values().any(|module| module.path == relative)
            {
                return Ok(());
            }
            if relative == Path::new(&format!("{HELPER}.py")) {
                return Err(invalid("asset name is reserved by the packager"));
            }
            let executable = (fs::symlink_metadata(&path)
                .map_err(at(relative))?
                .permissions()
                .mode()
                & 0o111)
                != 0;
            let data = self.read_file(relative, MAX_FILE_BYTES)?;
            self.assets
                .insert(relative.to_owned(), AssetEntry { data, executable });
        }
        Ok(())
    }

    fn finalizers(&self, raw_entry_source: &str) -> io::Result<Vec<String>> {
        let own = self
            .modules
            .values()
            .filter(|module| !module.path.starts_with(PACKAGES))
            .map(|module| (module.path.as_path(), module.raw_source.as_str()));
        check::finalizers(std::iter::once((self.entry.as_path(), raw_entry_source)).chain(own))
    }

    /// Compile everything without running it. Returns the warnings about the
    /// user's own files. Installers hide those about packages, and nobody can
    /// change a package in its place.
    fn preflight(
        &self,
        raw_entry_source: &str,
        entry_source: &str,
        bootstrap: Option<&str>,
    ) -> io::Result<Vec<SyntaxWarning>> {
        let packages = Path::new(PACKAGES);
        let (installed, own): (Vec<_>, Vec<_>) = self
            .modules
            .values()
            .partition(|module| module.path.starts_with(packages));
        // Own files come first, so a position below their number is one of them.
        let own: Vec<_> = std::iter::once((self.entry.as_path(), raw_entry_source, entry_source))
            .chain(own.into_iter().map(Module::sources))
            .collect();
        let warnings = crate::syntax_check::check_sources(
            own.iter()
                .copied()
                .chain(installed.into_iter().map(Module::sources))
                .map(|(path, _, source)| (path, source))
                .chain(bootstrap.map(|bootstrap| (Path::new("<kipferl bootstrap>"), bootstrap))),
        )?;
        // Two strings on one line can have the same fault.
        let mut seen = BTreeSet::new();
        Ok(warnings
            .into_iter()
            .filter(|warning| seen.insert((warning.file, warning.line, warning.message.clone())))
            .filter_map(|warning| {
                let (path, raw_source, _) = own.get(warning.file)?;
                let code = raw_source.lines().nth(warning.line.saturating_sub(1));
                Some(SyntaxWarning {
                    place: format!("{}:{}", path.display(), warning.line),
                    message: warning.message,
                    code: code.unwrap_or("").trim().to_owned(),
                })
            })
            .collect())
    }

    fn bootstrap_files(&self, entry_source: &str) -> io::Result<String> {
        let mut files: BTreeMap<PathBuf, (Vec<u8>, bool)> = self
            .assets
            .iter()
            .map(|(path, asset)| (path.clone(), (asset.data.clone(), asset.executable)))
            .collect();
        files.insert(
            self.entry.clone(),
            (entry_source.as_bytes().to_vec(), false),
        );
        for module in self.modules.values() {
            let original = if self.development {
                path_text(&self.root.join(&module.path))?
            } else {
                path_text(&module.path)?
            };
            let file_expr = if self.development {
                run_command::python_string(&path_text(&self.root.join(&module.path))?)
            } else {
                format!(
                    "__import__('{HELPER}').root + '/' + {}",
                    run_command::python_string(&path_text(&module.path)?)
                )
            };
            let wrapper = format!(
                "__file__ = {file_expr}\n__kipferl_source = {}\n__kipferl_code = __import__('sys')._kipferl_compile_module(__kipferl_source, {})\ndel __kipferl_source\nexec(__kipferl_code)\n",
                run_command::python_string(&module.source),
                run_command::python_string(&original)
            );
            files.insert(module.path.clone(), (wrapper.into_bytes(), false));
        }
        let helper = "import os\nroot = os.path.dirname(__file__)\ndef load(name):\n    return __import__(name, None, None, ['__name__'])\ndef load_member(name):\n    parent, _, member = name.rpartition('.')\n    if not hasattr(load(parent), member):\n        load(name)\n";
        files.insert(
            PathBuf::from(format!("{HELPER}.py")),
            (helper.as_bytes().to_vec(), false),
        );
        let mut data = String::from("[\n");
        for (path, (bytes, executable)) in files {
            writeln!(
                data,
                "({}, '{}', {}),",
                run_command::python_string(&path_text(&path)?),
                base64_encode(&bytes),
                if executable { "True" } else { "False" }
            )
            .map_err(io::Error::other)?;
        }
        data.push(']');
        Ok(data)
    }

    /// The folders below the unpacked program in which its modules are, in the
    /// order of `resolve`. The helper module is in the root.
    fn packed_folders(&self) -> Vec<&Path> {
        let root = Path::new("");
        let mut folders: Vec<&Path> = Vec::new();
        for folder in &self.resolver.import_roots {
            let folder = folder.strip_prefix(&self.root).unwrap_or(root);
            if self
                .modules
                .values()
                .any(|module| module.import_root == folder)
                && !folders.contains(&folder)
            {
                folders.push(folder);
            }
        }
        if !folders.contains(&root) {
            folders.push(root);
        }
        folders
    }

    fn bootstrap(&self, entry_source: &str, script_name: &str) -> io::Result<String> {
        let original = if self.development {
            path_text(&self.root.join(&self.entry))?
        } else {
            path_text(&self.entry)?
        };
        if self.modules.is_empty() && self.assets.is_empty() && self.asset_directories.is_empty() {
            let name = run_command::python_string(&original);
            let setup = if self.development {
                format!(
                    "import sys\nsys.argv[0] = {}\n__file__ = {name}\n",
                    run_command::python_string(script_name)
                )
            } else {
                // The program has no other modules. Without this, it would also
                // find those next to the file, or in the folder of a pipe.
                format!(
                    "{RUNTIME_CHECK}__file__ = __import__('sys').path[0].rstrip('/') + '/' + {name}\n__import__('sys')._kipferl_packed_program(__import__('os').path.dirname(__file__), [])\n"
                )
            };
            return Ok(format!(
                "#!/usr/bin/env pocketpy-kipferl\n{setup}__kipferl_source = {}\n__kipferl_code = __import__('sys')._kipferl_compile_module(__kipferl_source, {})\ndel __kipferl_source\nexec(__kipferl_code)\n",
                run_command::python_string(entry_source),
                name,
            ));
        }
        let data = self.bootstrap_files(entry_source)?;
        let directories = self
            .asset_directories
            .iter()
            .map(|path| path_text(path).map(|path| run_command::python_string(&path)))
            .collect::<io::Result<Vec<_>>>()?
            .join(", ");
        let folders = self
            .packed_folders()
            .into_iter()
            .map(|folder| {
                let folder = path_text(folder)?;
                Ok(match folder.as_str() {
                    "" => "_kipferl_root".to_owned(),
                    _ => format!(
                        "_kipferl_root + '/' + {}",
                        run_command::python_string(&folder)
                    ),
                })
            })
            .collect::<io::Result<Vec<_>>>()?
            .join(", ");
        let argv = if self.development {
            format!(
                "    _kipferl_sys.argv[0] = {}\n",
                run_command::python_string(script_name)
            )
        } else {
            String::new()
        };
        let file_expr = if self.development {
            run_command::python_string(&path_text(&self.root.join(&self.entry))?)
        } else {
            format!(
                "_kipferl_root + '/' + {}",
                run_command::python_string(&path_text(&self.entry)?)
            )
        };
        Ok(format!(
            "#!/usr/bin/env pocketpy-kipferl\n# Built with Kipferl: bundled local modules and application assets.\n{RUNTIME_CHECK}import os as _kipferl_os, tempfile as _kipferl_tempfile, shutil as _kipferl_shutil, base64 as _kipferl_base64, sys as _kipferl_sys\n_kipferl_root = _kipferl_os.path.abspath(_kipferl_tempfile.mkdtemp())\nclass _KipferlResources:\n    def __init__(self):\n        self.deferred = False\n    def cleanup(self):\n        if _kipferl_os.path.exists(_kipferl_root):\n            _kipferl_shutil.rmtree(_kipferl_root)\n    def __enter__(self):\n        try:\n            import atexit as _kipferl_atexit\n            _kipferl_atexit.register(self.cleanup)\n            self.deferred = True\n        except Exception:\n            self.deferred = False\n        return self\n    def __exit__(self, *args):\n        if not self.deferred:\n            self.cleanup()\n        return False\nwith _KipferlResources():\n    for _kipferl_directory in [{directories}]:\n        _kipferl_os.makedirs(_kipferl_root + '/' + _kipferl_directory, exist_ok=True)\n    for _kipferl_name, _kipferl_data, _kipferl_exec in {data}:\n        _kipferl_destination = _kipferl_root + '/' + _kipferl_name\n        _kipferl_parent = _kipferl_os.path.dirname(_kipferl_destination)\n        _kipferl_os.makedirs(_kipferl_parent, exist_ok=True)\n        with open(_kipferl_destination, 'wb') as _kipferl_file:\n            _kipferl_file.write(_kipferl_base64.b64decode(_kipferl_data))\n        if _kipferl_exec:\n            _kipferl_os.chmod(_kipferl_destination, 0o700)\n    __file__ = {file_expr}\n    _kipferl_sys._kipferl_packed_program(_kipferl_os.path.dirname(__file__), [{folders}])\n{argv}\n    __kipferl_source = {}\n    __kipferl_code = __import__('sys')._kipferl_compile_module(__kipferl_source, {})\n    del __kipferl_source\n    exec(__kipferl_code)\n",
            run_command::python_string(entry_source),
            run_command::python_string(&original)
        ))
    }

    fn build_v2_payload(&self, entry_source: &str) -> io::Result<V2Payload> {
        let format_path = |path: &Path| -> io::Result<String> {
            if self.development {
                path_text(&self.root.join(path))
            } else {
                path_text(path)
            }
        };
        let entry_filename = format_path(&self.entry)?;
        let mut modules = Vec::with_capacity(self.modules.len());
        for (name, module) in &self.modules {
            let filename = format_path(&module.path)?;
            let is_package = module
                .path
                .file_name()
                .is_some_and(|file_name| file_name == "__init__.py");
            modules.push(V2Module {
                name: name.clone(),
                filename,
                is_package,
                source: module.raw_source.clone(),
            });
        }
        let mut asset_directories = Vec::new();
        let mut asset_files = Vec::new();
        if !self.development {
            asset_directories.reserve(self.asset_directories.len());
            for directory in &self.asset_directories {
                asset_directories.push(path_text(directory)?);
            }
            asset_files.reserve(self.assets.len());
            for (path, asset) in &self.assets {
                asset_files.push(V2AssetFile {
                    path: path_text(path)?,
                    data: asset.data.clone(),
                    executable: asset.executable,
                });
            }
        }
        Ok(V2Payload {
            entry_filename,
            entry_source: entry_source.to_owned(),
            modules,
            asset_directories,
            asset_files,
            bytecode: None,
        })
    }
}

/// `a` and `a.b` for `a.b.c`.
fn packages_of(name: &str) -> impl DoubleEndedIterator<Item = &str> {
    name.match_indices('.')
        .filter_map(|(dot, _)| name.get(..dot))
}

fn resolve_relative(name: &str, module: Option<&str>, path: &Path) -> io::Result<String> {
    let dots = name.bytes().take_while(|byte| *byte == b'.').count();
    if dots == 0 {
        return Ok(name.to_owned());
    }
    let Some(module) = module else {
        return Err(invalid(&format!(
            "{}: relative imports require a package; use an absolute local import in the entry script",
            path.display()
        )));
    };
    let mut parts: Vec<_> = module.split('.').collect();
    if path.file_name().is_none_or(|name| name != "__init__.py") {
        parts.pop();
    }
    if dots > parts.len() {
        return Err(invalid(&format!(
            "{}: relative import '{name}' escapes the package",
            path.display()
        )));
    }
    parts.truncate(parts.len().saturating_sub(dots.saturating_sub(1)));
    let tail = name.trim_start_matches('.');
    if !tail.is_empty() {
        parts.push(tail);
    }
    Ok(parts.join("."))
}

/// The number of the line that starts or continues after `prefix`.
fn line_after(prefix: &str) -> usize {
    prefix
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count()
        .saturating_add(1)
}

fn unsupported_import(path: &Path, source_prefix: &str, name: &str) -> io::Error {
    let line = line_after(source_prefix);
    invalid(&format!(
        "{}:{line}: unsupported import '{name}'. Add a local {}/__init__.py or {}.py, use 'kipferl add <distribution>' for a compatible PyPI package, or use a supported Kipferl module. --full-runtime does not install dependencies.",
        path.display(),
        name.replace('.', "/"),
        name.replace('.', "/")
    ))
}

fn validate_relative(path: &Path) -> io::Result<()> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(invalid(&format!(
            "{}: asset/module paths must be relative to the project root and cannot contain '.' or '..'",
            path.display()
        )));
    }
    path_text(path)?;
    Ok(())
}

fn path_text(path: &Path) -> io::Result<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| invalid("bundle paths must be UTF-8"))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
