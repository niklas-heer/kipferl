//! Publishing through the user's own `gh`, which holds the login.
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Output};

use super::metadata::Metadata;

/// Permission to create one release. Only `approve` gives it, and everything
/// that starts `gh` needs it, so no other combination of options publishes.
#[derive(Debug)]
pub struct Approval {
    /// Spelled so that `GH_HOST` cannot redirect it.
    repository: String,
    tag: String,
}

impl Approval {
    pub fn tag(&self) -> &str {
        &self.tag
    }
}

/// Publishing cannot be undone, so it takes two options that agree: `--github`
/// and `--confirm` with the tag. A forgotten `--dry-run` is not enough.
pub fn approve(
    metadata: &Metadata,
    github: bool,
    confirm: Option<&str>,
    dry_run: bool,
) -> Result<Option<Approval>, String> {
    let tag = metadata.tag();
    if !github {
        return match confirm {
            Some(_) => Err("--confirm belongs to --github, which is missing".to_owned()),
            None => Ok(None),
        };
    }
    let Some(repository) = &metadata.repository else {
        return Err(
            "--github needs a repository. Add \"repository\": \"owner/name\" to kipferl.json or pass --repository owner/name"
                .to_owned(),
        );
    };
    match (confirm, dry_run) {
        (Some(_), true) => {
            Err("--confirm publishes and --dry-run does not, so use only one of them".to_owned())
        }
        (None, true) => Ok(None),
        (None, false) => Err(format!(
            "--github creates the public release {tag} on {repository}. Nothing was built or published yet.\nTo see the plan first, add --dry-run. To publish, add --confirm {tag}"
        )),
        (Some(confirmed), false) if confirmed == tag => Ok(Some(Approval {
            repository: format!("github.com/{repository}"),
            tag,
        })),
        (Some(confirmed), false) => Err(format!(
            "--confirm names {confirmed}, but this release is {tag} on {repository}. Nothing was built or published"
        )),
    }
}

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
pub fn ensure_absent(approval: &Approval, directory: &Path) -> io::Result<()> {
    let Approval { repository, tag } = approval;
    let output = gh(
        directory,
        &[
            "release", "view", tag, "--repo", repository, "--json", "tagName",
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
    approval: &Approval,
    metadata: &Metadata,
    directory: &Path,
    files: &[String],
    stdout: &mut dyn Write,
) -> io::Result<()> {
    let Approval { repository, tag } = approval;
    let title = format!("{} {}", metadata.name, metadata.version);
    let mut arguments = vec!["release", "create", tag];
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
