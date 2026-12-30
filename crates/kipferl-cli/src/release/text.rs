//! The files a release generates around its archives.
use std::fmt::Write as _;

use super::metadata::{License, Metadata};
use super::{Package, Platform};

pub const NOTARISATION: &str = "The macOS binaries are not notarised by Apple. macOS blocks them after a download with a browser. The install script and Homebrew are not affected.";

/// The install script. `None` when there is no address to download from.
pub fn installer(metadata: &Metadata, packages: &[Package]) -> Option<String> {
    let url = metadata.download_url.as_deref()?;
    let checksums = packages
        .iter()
        .map(|package| format!("{} {}", package.platform.name, package.sha256))
        .collect::<Vec<_>>()
        .join("\n");
    Some(
        include_str!("../../templates/install.sh")
            .replace("@@NAME@@", &metadata.name)
            .replace("@@VERSION@@", &metadata.version)
            .replace("@@URL@@", url)
            .replace("@@CHECKSUMS@@", &checksums),
    )
}

/// The Homebrew formula. `None` when there is no address to download from.
pub fn formula(metadata: &Metadata, packages: &[Package]) -> Option<String> {
    let url = metadata.download_url.as_deref()?;
    let mut text = format!("class {} < Formula\n", class_name(&metadata.name));
    let mut line = |indent: usize, value: &str| {
        if !value.is_empty() {
            text.push_str(&"  ".repeat(indent));
            text.push_str(value);
        }
        text.push('\n');
    };
    if let Some(description) = &metadata.description {
        line(1, &format!("desc {}", ruby_string(description)));
    }
    if let Some(homepage) = &metadata.homepage {
        line(1, &format!("homepage {}", ruby_string(homepage)));
    }
    line(1, &format!("version {}", ruby_string(&metadata.version)));
    if let Some(license) = &metadata.license {
        let list = |values: &[String]| {
            values
                .iter()
                .map(|value| ruby_string(value))
                .collect::<Vec<_>>()
                .join(", ")
        };
        line(
            1,
            &match license {
                License::One(value) => format!("license {}", ruby_string(value)),
                License::Any(values) => format!("license any_of: [{}]", list(values)),
                License::All(values) => format!("license all_of: [{}]", list(values)),
            },
        );
    }
    let on = |os: &'static str| {
        packages
            .iter()
            .filter(move |package| package.platform.os == os)
    };
    for (os, block, other) in [
        ("macos", "on_macos", "linux"),
        ("linux", "on_linux", "macos"),
    ] {
        if on(os).next().is_none() {
            line(0, "");
            line(1, &format!("depends_on :{other}"));
            continue;
        }
        line(0, "");
        line(1, &format!("{block} do"));
        if let [only] = on(os).collect::<Vec<_>>().as_slice() {
            line(
                2,
                &format!("depends_on arch: :{}", only.platform.brew_arch()),
            );
            line(0, "");
        }
        for (index, package) in on(os).enumerate() {
            if index > 0 {
                line(0, "");
            }
            line(2, &format!("{} do", package.platform.brew_block()));
            line(
                3,
                &format!("url {}", ruby_string(&format!("{url}/{}", package.archive))),
            );
            line(3, &format!("sha256 {}", ruby_string(&package.sha256)));
            line(2, "end");
        }
        line(1, "end");
    }
    let name = ruby_string(&metadata.name);
    line(0, "");
    line(1, "def install");
    line(2, &format!("bin.install {name}"));
    line(1, "end");
    if on("macos").next().is_some() {
        line(0, "");
        line(1, "def caveats");
        line(2, "\"This program is not notarised by Apple.\" if OS.mac?");
        line(1, "end");
    }
    line(0, "");
    line(1, "test do");
    line(2, &format!("assert_predicate bin/{name}, :executable?"));
    line(1, "end");
    line(0, "end");
    Some(text)
}

/// The text of the release page, also useful as a message to users.
pub fn notes(metadata: &Metadata, packages: &[Package]) -> String {
    let mut text = format!("# {} {}\n", metadata.name, metadata.version);
    if let Some(description) = &metadata.description {
        let _ = write!(text, "\n{description}\n");
    }
    if let Some(url) = &metadata.download_url {
        let _ = write!(
            text,
            "\n## Install\n\n```sh\ncurl -fsSL {url}/install.sh | sh\n```\n\nThe script installs `{}` into `~/.local/bin`. It checks the SHA-256 checksum of the download and never needs root.\nTo choose another directory, end the command with `| sh -s -- --dir DIRECTORY`.\n",
            metadata.name
        );
    }
    text.push_str("\n## Downloads\n\n| Platform | File | SHA-256 |\n| --- | --- | --- |\n");
    for package in packages {
        let _ = writeln!(
            text,
            "| {} | `{}` | `{}` |",
            package.platform.display, package.archive, package.sha256
        );
    }
    if packages
        .iter()
        .any(|package| package.platform.os == "macos")
    {
        let _ = write!(
            text,
            "\n## macOS\n\n{NOTARISATION}\nAfter a browser download, unpack the archive and run `xattr -d com.apple.quarantine {}` if you trust it.\n",
            metadata.name
        );
    }
    text
}

impl Platform {
    fn brew_arch(self) -> &'static str {
        if self.arch == "aarch64" {
            "arm64"
        } else {
            "x86_64"
        }
    }

    fn brew_block(self) -> &'static str {
        if self.arch == "aarch64" {
            "on_arm"
        } else {
            "on_intel"
        }
    }
}

/// Homebrew's rule: `my-app` and `my_app` both live in the class `MyApp`.
fn class_name(name: &str) -> String {
    name.split(['-', '_'])
        .map(|part| {
            let mut characters = part.chars();
            characters.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(characters).collect()
            })
        })
        .collect()
}

fn ruby_string(value: &str) -> String {
    let mut text = String::from("\"");
    for character in value.chars() {
        if matches!(character, '"' | '\\' | '#') {
            text.push('\\');
        }
        text.push(character);
    }
    text.push('"');
    text
}

#[cfg(test)]
mod tests {
    use super::{class_name, ruby_string};

    #[test]
    fn formula_names_and_strings_follow_ruby_rules() {
        assert_eq!(class_name("hello"), "Hello");
        assert_eq!(class_name("my-little_app2"), "MyLittleApp2");
        assert_eq!(
            ruby_string(r##"say "#{`id`}" \ now"##),
            r#""say \"\#{`id`}\" \\ now""#
        );
    }
}
