//! The list of files that earlier releases left in the output directory.
//! Only these may be replaced, and only while nobody has changed them.
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

use super::{Plan, sha256};
use crate::run_command;

pub const NAME: &str = ".kipferl-release";
const HEADER: &str =
    "# Written by kipferl release: the files it created here, which it may replace.\n";

/// File names with the SHA-256 of what a release wrote. A name has two of them
/// when a release was interrupted while it moved its files into place.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Record(BTreeSet<(String, String)>);

impl Record {
    /// The files directly inside a directory.
    pub fn of(directory: &Path) -> io::Result<Self> {
        let mut record = Self::default();
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            record.0.insert((name, sha256(&fs::read(entry.path())?)));
        }
        Ok(record)
    }

    /// Everything that is in one of the two.
    pub fn with(&self, other: &Self) -> Self {
        Self(self.0.union(&other.0).cloned().collect())
    }

    /// The state after the files of `newer` have replaced those of the same name.
    pub fn replaced_by(&self, newer: &Self) -> Self {
        let kept = self.0.iter().filter(|(name, _)| !newer.lists(name));
        Self(kept.chain(&newer.0).cloned().collect())
    }

    fn lists(&self, name: &str) -> bool {
        self.0.iter().any(|(listed, _)| listed == name)
    }

    /// The format of `sha256sum --check`, so people can use it as well.
    fn text(&self) -> String {
        let mut text = HEADER.to_owned();
        for (name, digest) in &self.0 {
            for part in [digest, "  ", name, "\n"] {
                text.push_str(part);
            }
        }
        text
    }

    /// Accepts only what `text` gives, so an edited list is not taken for ours.
    fn parse(text: &str) -> Option<Self> {
        let entries = text.strip_prefix(HEADER)?.lines().map(|line| {
            let (digest, name) = line.split_once("  ")?;
            let is_digest = digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit());
            is_digest.then(|| (name.to_owned(), digest.to_owned()))
        });
        let record = Self(entries.collect::<Option<_>>()?);
        (record.text() == text).then_some(record)
    }

    pub fn save(&self, directory: &Path) -> io::Result<()> {
        run_command::write_atomically(&directory.join(NAME), &[self.text().as_bytes()], 0o644)
    }
}

/// What lies under a name in the output directory.
enum Existing {
    Nothing,
    File(Vec<u8>),
    /// A link or a device. A release creates neither.
    Other,
}

fn existing(path: &Path) -> io::Result<Existing> {
    let content = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => fs::read(path),
        Ok(_) => return Ok(Existing::Other),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Existing::Nothing),
        Err(error) => Err(error),
    };
    content.map(Existing::File).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("could not read {}: {error}", path.display()),
        )
    })
}

/// Read the list of earlier releases. Fails when this release would replace a
/// file that is not on it, or that is no longer what the release wrote.
pub fn verify(plan: &Plan) -> io::Result<Record> {
    let mut in_the_way = Vec::new();
    let mut object = |name: &str, reason: &str| {
        let path = Path::new(&plan.output_display).join(name);
        in_the_way.push(format!("\n  {} ({reason})", path.display()));
    };
    let record = match existing(&plan.output.join(NAME))? {
        Existing::Nothing => Record::default(),
        Existing::File(content) => std::str::from_utf8(&content)
            .ok()
            .and_then(Record::parse)
            .unwrap_or_else(|| {
                object(NAME, "changed by hand, or not from a release");
                Record::default()
            }),
        Existing::Other => {
            object(NAME, "not from a release");
            Record::default()
        }
    };
    for (name, _) in plan.files() {
        let is_ours = match existing(&plan.output.join(&name))? {
            Existing::Nothing => true,
            Existing::File(content) => record.0.contains(&(name.clone(), sha256(&content))),
            Existing::Other => false,
        };
        if !is_ours {
            object(
                &name,
                if record.lists(&name) {
                    "changed since the last release"
                } else {
                    "not from a release"
                },
            );
        }
    }
    if in_the_way.is_empty() {
        return Ok(record);
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!(
            "a release replaces only files that it created itself. These are in the way:{}\nNothing was changed. Rename or delete them, or choose another directory with --output",
            in_the_way.concat()
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::{HEADER, Record};

    fn record(entries: &[(&str, char)]) -> Record {
        let digest = |character: &char| character.to_string().repeat(64);
        Record(
            entries
                .iter()
                .map(|(name, character)| ((*name).to_owned(), digest(character)))
                .collect(),
        )
    }

    #[test]
    fn only_an_untouched_list_is_accepted() {
        let list = record(&[("a b.tar.gz", '1'), ("install.sh", '2')]);
        let text = list.text();
        assert_eq!(Record::parse(&text), Some(list));
        assert_eq!(Record::parse(HEADER), Some(Record::default()));
        for changed in [
            String::new(),
            "my own notes\n".to_owned(),
            text.replace(HEADER, ""),
            format!("{text}# remember this\n"),
            format!("{text}\n"),
            text.trim_end().to_owned(),
            text.replace('1', "x"),
        ] {
            assert_eq!(Record::parse(&changed), None, "{changed}");
        }
    }

    #[test]
    fn an_interrupted_release_owns_the_old_and_the_new_files() {
        let old = record(&[("hello-1.tar.gz", '1'), ("install.sh", '2')]);
        let new = record(&[("hello-2.tar.gz", '3'), ("install.sh", '4')]);
        let moving = old.with(&new);
        assert_eq!(moving.0.len(), 4);
        assert_eq!(Record::parse(&moving.text()), Some(moving.clone()));
        let finished = record(&[
            ("hello-1.tar.gz", '1'),
            ("hello-2.tar.gz", '3'),
            ("install.sh", '4'),
        ]);
        assert_eq!(old.replaced_by(&new), finished);
        assert_eq!(moving.replaced_by(&new), finished);
    }
}
