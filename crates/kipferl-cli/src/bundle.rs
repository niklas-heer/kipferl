//! Dependency discovery and portable Python payloads for the universal loader.
use crate::encoding::base64_encode;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

use kipferl_format::{V2AssetFile, V2Module, V2Payload};

use crate::{builtin_modules, dependencies, project_config, run_command, tree_shake};

const MAX_FILES: usize = 1024;
const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;
const HELPER: &str = "__kipferl_bundle_runtime";

pub struct Bundle {
    pub(crate) python: Vec<u8>,
    pub(crate) v2_payload: V2Payload,
    pub(crate) analysis: tree_shake::Analysis,
    pub(crate) module_count: usize,
    pub(crate) asset_count: usize,
    pub(crate) has_dependencies: bool,
    /// Every file read into this bundle: the entry script, modules and assets.
    pub(crate) inputs: Vec<PathBuf>,
}

/// The files of a program, found but not packed yet.
pub struct Contents {
    /// The Python files that `build` packs: the entry script and all modules.
    pub(crate) sources: Vec<PathBuf>,
    /// Every file that `build` reads, so also the assets.
    pub(crate) inputs: Vec<PathBuf>,
    /// Directories that `build` packs with everything in them.
    pub(crate) asset_directories: Vec<PathBuf>,
    /// Imports that `build` refuses. Only `inspect` collects them.
    pub(crate) problems: Vec<Problem>,
    pub(crate) resolver: Resolver,
}

/// An import that no file can satisfy, for example `from .. import x` outside
/// of a package.
pub struct Problem {
    pub(crate) path: PathBuf,
    /// Counts from one.
    pub(crate) line: usize,
    pub(crate) message: String,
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
    analysis_source: String,
}

/// What `build` needs besides the collected files.
struct Gathered {
    collector: Collector,
    raw_entry_source: String,
    entry_source: String,
    has_dependencies: bool,
}

pub fn build(script: &Path, assets: &[PathBuf]) -> io::Result<Bundle> {
    collect(script, assets, false)
}

/// The files that `build` would pack and read. Nothing is written.
pub fn contents(script: &Path, assets: &[PathBuf]) -> io::Result<Contents> {
    Ok(gather(script, assets, Purpose::Build)?.collector.contents())
}

/// The Python files that `build` would pack, also when it would refuse some of
/// their imports.
pub fn inspect(script: &Path) -> io::Result<Contents> {
    Ok(gather(script, &[], Purpose::Inspect)?.collector.contents())
}

pub fn development_source(script: &Path) -> io::Result<String> {
    String::from_utf8(collect(script, &[], true)?.python)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

pub fn development_payload(script: &Path) -> io::Result<V2Payload> {
    Ok(collect(script, &[], true)?.v2_payload)
}

fn gather(script: &Path, explicit_assets: &[PathBuf], purpose: Purpose) -> io::Result<Gathered> {
    if fs::symlink_metadata(script)?.file_type().is_symlink() {
        return Err(invalid("input scripts must not be symbolic links"));
    }
    let absolute = script.canonicalize()?;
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
        for asset in configured.iter().chain(explicit_assets) {
            validate_relative(asset)?;
            collector.add_asset(asset, 0)?;
        }
    }
    Ok(Gathered {
        collector,
        raw_entry_source,
        entry_source,
        has_dependencies: installed.is_some(),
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
    let python = collector.bootstrap(&entry_source)?;
    let v2_payload = collector.build_v2_payload(&raw_entry_source)?;
    if !development {
        collector.preflight(&entry_source, &python)?;
    }
    Ok(Bundle {
        inputs: collector.inputs(),
        python: python.into_bytes(),
        v2_payload,
        analysis,
        module_count: collector.modules.len(),
        has_dependencies,
        asset_count: collector
            .assets
            .len()
            .saturating_add(collector.asset_directories.len()),
    })
}

fn packages_directory(root: &Path) -> PathBuf {
    root.join(".kipferl/packages")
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
            if fs::symlink_metadata(&path)?.file_type().is_symlink() {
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
                format!("{}.py", name.replace('.', "/")),
                format!("{}/__init__.py", name.replace('.', "/")),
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
                    Err(error) if error.kind() == io::ErrorKind::NotFound => {}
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

    fn contents(self) -> Contents {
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
            resolver: self.resolver,
        }
    }

    fn read_file(&mut self, relative: &Path, limit: usize) -> io::Result<Vec<u8>> {
        let path = self.resolver.checked_path(relative)?;
        if !fs::symlink_metadata(&path)?.is_file() {
            return Err(invalid(&format!(
                "{}: expected a regular file",
                relative.display()
            )));
        }
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)?;
        if !file.metadata()?.is_file() {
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
        .read_to_end(&mut data)?;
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
        let name = resolve_relative(imported, module, path)?;
        if builtin_modules::contains(&name) {
            if builtin_modules::is_namespace(&name) {
                for member in &statement.members {
                    let child = format!("{name}.{member}");
                    if !builtin_modules::contains(&child) {
                        return Err(invalid(&format!(
                            "{}: unsupported import '{child}'; use a supported Kipferl submodule",
                            path.display()
                        )));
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
            if self.development {
                // Let the interpreter report runtime-only/dynamic availability in run/dev.
                return Ok(());
            }
            let prefix = source
                .get(..statement.start)
                .ok_or_else(|| invalid("invalid import source span"))?;
            return Err(unsupported_import(path, prefix, &name));
        }
        loads.push((name.clone(), false));
        for member in &statement.members {
            let child = format!("{name}.{member}");
            if self.add_module(&child)? {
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
                let Some(problems) = &mut self.problems else {
                    return Err(error);
                };
                let message = error.to_string();
                problems.push(Problem {
                    path: self.root.join(path),
                    line: line_after(source.get(..statement.start).unwrap_or("")),
                    message: message
                        .strip_prefix(&format!("{}: ", path.display()))
                        .unwrap_or(&message)
                        .to_owned(),
                });
            }
            if !statement.is_from && statement.modules.iter().any(|name| name.contains('.')) {
                let mut replacement = String::new();
                for (name, alias) in statement.modules.iter().zip(&statement.aliases) {
                    let root = name.split('.').next().unwrap_or(name);
                    let load =
                        |module: &str| module_load(module, self.modules.contains_key(module));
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
            let mut entries = fs::read_dir(&path)?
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
            let executable = (fs::symlink_metadata(&path)?.permissions().mode() & 0o111) != 0;
            let data = self.read_file(relative, MAX_FILE_BYTES)?;
            self.assets
                .insert(relative.to_owned(), AssetEntry { data, executable });
        }
        Ok(())
    }

    fn preflight(&self, entry_source: &str, bootstrap: &str) -> io::Result<()> {
        crate::syntax_check::check_sources(
            std::iter::once((self.entry.as_path(), entry_source))
                .chain(
                    self.modules
                        .values()
                        .map(|module| (module.path.as_path(), module.source.as_str())),
                )
                .chain(std::iter::once((
                    Path::new("<kipferl bootstrap>"),
                    bootstrap,
                ))),
        )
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
        let mut mappings = String::from("{\n");
        for (name, module) in &self.modules {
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
                "import os as __kipferl_os\n__kipferl_os.chdir(__import__('{HELPER}').caller_directory)\n__file__ = {file_expr}\n__kipferl_source = {}\n__kipferl_code = __import__('sys')._kipferl_compile_module(__kipferl_source, {})\ndel __kipferl_source\nexec(__kipferl_code)\n",
                run_command::python_string(&module.source),
                run_command::python_string(&original)
            );
            files.insert(module.path.clone(), (wrapper.into_bytes(), false));
            writeln!(
                mappings,
                "{}: {},",
                run_command::python_string(name),
                run_command::python_string(&path_text(&module.import_root)?)
            )
            .map_err(io::Error::other)?;
        }
        mappings.push('}');
        let helper = format!(
            "import os\nroot = os.getcwd()\ncaller_directory = root\npaths = {mappings}\nclass Scope:\n    def __init__(self, directory):\n        self.directory = directory\n    def __enter__(self):\n        self.previous = os.getcwd()\n        os.chdir(self.directory)\n    def __exit__(self, *args):\n        os.chdir(self.previous)\n        return False\ndef load(name):\n    global caller_directory\n    parts = name.split('.')\n    if len(parts) > 1:\n        load('.'.join(parts[:-1]))\n    caller_directory = os.getcwd()\n    with Scope(root + '/' + paths.get(name, '')):\n        module = __import__(name, None, None, ['__name__'])\n    return module\ndef load_member(name):\n    parts = name.split('.')\n    parent = load('.'.join(parts[:-1]))\n    if not hasattr(parent, parts[-1]):\n        load(name)\n"
        );
        files.insert(
            PathBuf::from(format!("{HELPER}.py")),
            (helper.into_bytes(), false),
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

    fn bootstrap(&self, entry_source: &str) -> io::Result<String> {
        let original = if self.development {
            path_text(&self.root.join(&self.entry))?
        } else {
            path_text(&self.entry)?
        };
        if self.modules.is_empty() && self.assets.is_empty() && self.asset_directories.is_empty() {
            let argv = if self.development {
                format!(
                    "import sys\nsys.argv[0] = {}\n",
                    run_command::python_string(&original)
                )
            } else {
                String::new()
            };
            return Ok(format!(
                "#!/usr/bin/env pocketpy-kipferl\n{argv}__file__ = {}\n__kipferl_source = {}\n__kipferl_code = __import__('sys')._kipferl_compile_module(__kipferl_source, {})\ndel __kipferl_source\nexec(__kipferl_code)\n",
                run_command::python_string(&original),
                run_command::python_string(entry_source),
                run_command::python_string(&original),
            ));
        }
        let data = self.bootstrap_files(entry_source)?;
        let directories = self
            .asset_directories
            .iter()
            .map(|path| path_text(path).map(|path| run_command::python_string(&path)))
            .collect::<io::Result<Vec<_>>>()?
            .join(", ");
        let argv = if self.development {
            "    _kipferl_sys.argv[0] = __file__\n"
        } else {
            ""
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
            "#!/usr/bin/env pocketpy-kipferl\n# Built with Kipferl: bundled local modules and application assets.\nimport os as _kipferl_os, tempfile as _kipferl_tempfile, shutil as _kipferl_shutil, base64 as _kipferl_base64, sys as _kipferl_sys\n_kipferl_cwd = _kipferl_os.getcwd()\n_kipferl_root = _kipferl_os.path.abspath(_kipferl_tempfile.mkdtemp())\nclass _KipferlResources:\n    def __init__(self):\n        self.deferred = False\n    def cleanup(self):\n        if _kipferl_os.path.exists(_kipferl_root):\n            _kipferl_shutil.rmtree(_kipferl_root)\n    def __enter__(self):\n        try:\n            import atexit as _kipferl_atexit\n            _kipferl_atexit.register(self.cleanup)\n            self.deferred = True\n        except Exception:\n            self.deferred = False\n        return self\n    def __exit__(self, *args):\n        if not self.deferred:\n            self.cleanup()\n        return False\nwith _KipferlResources():\n    for _kipferl_directory in [{directories}]:\n        _kipferl_os.makedirs(_kipferl_root + '/' + _kipferl_directory, exist_ok=True)\n    for _kipferl_name, _kipferl_data, _kipferl_exec in {data}:\n        _kipferl_destination = _kipferl_root + '/' + _kipferl_name\n        _kipferl_parent = _kipferl_os.path.dirname(_kipferl_destination)\n        _kipferl_os.makedirs(_kipferl_parent, exist_ok=True)\n        with open(_kipferl_destination, 'wb') as _kipferl_file:\n            _kipferl_file.write(_kipferl_base64.b64decode(_kipferl_data))\n        if _kipferl_exec:\n            _kipferl_os.chmod(_kipferl_destination, 0o700)\n    _kipferl_os.chdir(_kipferl_root)\n    import {HELPER}\n    _kipferl_os.chdir(_kipferl_cwd)\n    __file__ = {file_expr}\n{argv}\n    __kipferl_source = {}\n    __kipferl_code = __import__('sys')._kipferl_compile_module(__kipferl_source, {})\n    del __kipferl_source\n    exec(__kipferl_code)\n",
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

fn module_load(module: &str, bundled: bool) -> String {
    let name = run_command::python_string(module);
    if bundled {
        format!("__import__('{HELPER}').load({name})")
    } else {
        format!("__import__({name}, None, None, ['__name__'])")
    }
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
