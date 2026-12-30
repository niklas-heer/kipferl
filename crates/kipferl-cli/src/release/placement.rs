//! Where a release is built and how it gets into the output directory.
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::Plan;
use super::record::{self, Record};
use crate::{bundle, run_command};

/// Refuse a release that would replace a file it is made from, or any other
/// file that no release created.
pub fn check(plan: &Plan, license: Option<&Path>) -> io::Result<()> {
    let contents = bundle::contents(&plan.script, &plan.options.assets)?;
    let output = resolved(&plan.output)?;
    for directory in &contents.asset_directories {
        if output.starts_with(directory) {
            return Err(refused(&format!(
                "the output {} is inside {}, which is part of the program. Choose another directory with --output",
                plan.output_display,
                shown(directory, plan)
            )));
        }
    }
    let project = plan.root.join("kipferl.json");
    let inputs = contents
        .inputs
        .iter()
        .map(PathBuf::as_path)
        .chain(license)
        .chain(std::iter::once(project.as_path()));
    // Compare files instead of names: links and file systems that ignore case
    // give one file several names.
    let inputs: Vec<_> = inputs
        .filter_map(|path| Some((identity(path).ok()?, path)))
        .collect();
    let names = plan.files().into_iter().map(|(name, _)| name);
    for name in names.chain(std::iter::once(record::NAME.to_owned())) {
        let target = output.join(&name);
        let existing = match identity(&target) {
            Ok(existing) => existing,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if let Some((_, input)) = inputs.iter().find(|(input, _)| *input == existing) {
            return Err(refused(&format!(
                "the release would replace {}, which is part of the program. Choose another directory with --output",
                shown(input, plan)
            )));
        }
        if target.is_dir() {
            return Err(refused(&format!(
                "{} is a directory, but the release needs a file with this name",
                target.display()
            )));
        }
    }
    record::verify(plan).map(|_| ())
}

fn refused(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn shown(path: &Path, plan: &Plan) -> String {
    let root = plan.root.canonicalize().unwrap_or_default();
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn identity(path: &Path) -> io::Result<(u64, u64)> {
    fs::metadata(path).map(|metadata| (metadata.dev(), metadata.ino()))
}

/// The closest directory above `path`, or `path` itself, that exists.
fn existing_ancestor(path: &Path) -> io::Result<(PathBuf, PathBuf)> {
    for ancestor in path.ancestors() {
        match ancestor.canonicalize() {
            Ok(existing) => {
                let missing = path
                    .strip_prefix(ancestor)
                    .unwrap_or_else(|_| Path::new(""));
                return Ok((existing, missing.to_owned()));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::from(io::ErrorKind::NotFound))
}

/// The path without links, also when its last parts do not exist yet.
fn resolved(path: &Path) -> io::Result<PathBuf> {
    let (existing, missing) = existing_ancestor(path)?;
    Ok(if missing.as_os_str().is_empty() {
        existing
    } else {
        existing.join(missing)
    })
}

/// Holds the release while it is built. Disappears with everything in it.
pub struct Staging {
    root: PathBuf,
    /// The finished files.
    files: PathBuf,
    /// Room for files that are not part of the release.
    pub workspace: PathBuf,
}

impl Staging {
    /// It lies on the file system of the output, so moving is only renaming.
    pub fn new(output: &Path) -> io::Result<Self> {
        let (existing, _) = existing_ancestor(output)?;
        let root = existing.join(format!(".kipferl-release.{}", std::process::id()));
        fs::create_dir(&root)?;
        let staging = Self {
            files: root.join("files"),
            workspace: root.join("workspace"),
            root,
        };
        fs::create_dir(&staging.files)?;
        fs::create_dir(&staging.workspace)?;
        Ok(staging)
    }

    pub fn write(&self, name: &str, content: &[u8], mode: u32) -> io::Result<()> {
        run_command::write_atomically(&self.files.join(name), &[content], mode)
    }

    /// Move the finished release into the output directory. `earlier` lists
    /// what may be replaced there.
    pub fn publish(self, output: &Path, earlier: &Record) -> io::Result<()> {
        let created = Record::of(&self.files)?;
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        if !output.try_exists()? {
            created.save(&self.files)?;
            return fs::rename(&self.files, output);
        }
        // An interruption from here on leaves old and new files. The next
        // release must recognise both.
        earlier.with(&created).save(output)?;
        for entry in fs::read_dir(&self.files)? {
            let entry = entry?;
            fs::rename(entry.path(), output.join(entry.file_name()))?;
        }
        earlier.replaced_by(&created).save(output)
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
