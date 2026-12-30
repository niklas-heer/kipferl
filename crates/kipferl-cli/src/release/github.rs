//! Publishing through the user's own `gh`, which holds the login.
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Output};

use super::metadata::Metadata;

fn gh(directory: &Path, arguments: &[&str]) -> io::Result<Output> {
    Command::new("gh")
        .args(arguments)
        .current_dir(directory)
        .output()
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                io::Error::other(
                    "--github needs the GitHub CLI. Install it from https://cli.github.com and run 'gh auth login'",
                )
            } else {
                io::Error::new(error.kind(), format!("cannot start gh: {error}"))
            }
        })
}

/// Stop before the build when this version already has a release.
///
/// Only the answer "release not found" lets the release continue. A failed
/// login or a lost connection must not look like a free version.
pub fn ensure_absent(metadata: &Metadata, repository: &str, directory: &Path) -> io::Result<()> {
    let tag = metadata.tag();
    let output = gh(
        directory,
        &[
            "release", "view", &tag, "--repo", repository, "--json", "tagName",
        ],
    )?;
    if output.status.success() {
        return Err(io::Error::other(format!(
            "{repository} already has a release {tag}. Kipferl never replaces a release; choose a new version"
        )));
    }
    let message = String::from_utf8_lossy(&output.stderr);
    if message.contains("release not found") {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "gh could not check for a release {tag}: {}",
            message.trim()
        )))
    }
}

/// Create the release. `gh` refuses when the tag already has one, so a release
/// that appears during the build stays untouched.
pub fn publish(
    metadata: &Metadata,
    repository: &str,
    directory: &Path,
    files: &[String],
    stdout: &mut dyn Write,
) -> io::Result<()> {
    let tag = metadata.tag();
    let title = format!("{} {}", metadata.name, metadata.version);
    let mut arguments = vec!["release", "create", &tag];
    arguments.extend(files.iter().map(String::as_str));
    arguments.extend([
        "--repo",
        repository,
        "--title",
        &title,
        "--notes-file",
        super::NOTES,
        "--verify-tag",
    ]);
    if metadata.is_prerelease() {
        arguments.push("--prerelease");
    }
    let output = gh(directory, &arguments)?;
    if output.status.success() {
        stdout.write_all(&output.stdout)?;
        return Ok(());
    }
    let message = String::from_utf8_lossy(&output.stderr);
    let hint = if message.contains("tag") {
        format!("\nThe tag must exist on GitHub first: git tag {tag} && git push origin {tag}")
    } else {
        String::new()
    };
    Err(io::Error::other(format!(
        "gh could not create the release: {}{hint}",
        message.trim()
    )))
}
