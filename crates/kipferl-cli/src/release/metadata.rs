//! The facts a release publishes, checked before anything is built.
//!
//! Every value ends up in file names, a shell script or Ruby code, so each one
//! is limited to characters that are safe in all of them.
use crate::project_config::ReleaseSettings;

#[derive(Debug)]
pub struct Metadata {
    pub name: String,
    pub version: String,
    pub description: Option<String>,
    pub homepage: Option<String>,
    pub license: Option<License>,
    pub repository: Option<String>,
    /// Where the files of this version can be downloaded, without a final slash.
    pub download_url: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum License {
    One(String),
    Any(Vec<String>),
    All(Vec<String>),
}

impl Metadata {
    /// `flags` win over `settings`; `default_name` comes from the entry script.
    pub fn resolve(
        flags: ReleaseSettings,
        settings: ReleaseSettings,
        default_name: &str,
        download_url: Option<String>,
    ) -> Result<Self, String> {
        let name = check_name(
            flags
                .name
                .or(settings.name)
                .as_deref()
                .unwrap_or(default_name),
        )?;
        let version = flags.version.or(settings.version).ok_or(
            "no version. Add \"version\": \"1.0.0\" to kipferl.json or pass --version 1.0.0",
        )?;
        let version = check_version(&version)?;
        let repository = flags
            .repository
            .or(settings.repository)
            .map(|value| check_repository(&value))
            .transpose()?;
        let homepage = flags
            .homepage
            .or(settings.homepage)
            .map(|value| check_url(&value, "homepage"))
            .transpose()?
            .or_else(|| {
                repository
                    .as_ref()
                    .map(|repository| format!("https://github.com/{repository}"))
            });
        let download_url = download_url
            .map(|value| check_url(value.trim_end_matches('/'), "download URL"))
            .transpose()?
            .or_else(|| {
                repository.as_ref().map(|repository| {
                    format!("https://github.com/{repository}/releases/download/v{version}")
                })
            });
        Ok(Self {
            description: flags
                .description
                .or(settings.description)
                .map(|value| check_description(&value))
                .transpose()?,
            license: flags
                .license
                .or(settings.license)
                .map(|value| check_license(&value))
                .transpose()?,
            name,
            version,
            homepage,
            repository,
            download_url,
        })
    }

    pub fn tag(&self) -> String {
        format!("v{}", self.version)
    }

    pub fn is_prerelease(&self) -> bool {
        self.version.contains('-')
    }
}

/// The command users type. Homebrew needs the first letter and lower case.
fn check_name(value: &str) -> Result<String, String> {
    let valid = value.len() <= 40
        && value.starts_with(|first: char| first.is_ascii_lowercase())
        && value.ends_with(|last: char| last.is_ascii_lowercase() || last.is_ascii_digit())
        && value.chars().all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || matches!(character, '-' | '_')
        });
    if valid {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "'{value}' cannot be the command name. Use up to 40 lower-case letters, digits, '-' or '_', starting with a letter; set \"name\" in kipferl.json or pass --name"
        ))
    }
}

/// Numbers with dots, then an optional pre-release part: `1.4.0`, `2.0.0-rc.1`.
fn check_version(value: &str) -> Result<String, String> {
    let (numbers, suffix) = value
        .split_once('-')
        .map_or((value, None), |(numbers, suffix)| (numbers, Some(suffix)));
    let digits = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    let word = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric());
    let valid = value.len() <= 30
        && numbers.split('.').count() <= 4
        && numbers.split('.').all(digits)
        && suffix.is_none_or(|suffix| suffix.split('.').all(word));
    if valid {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "'{value}' is not a usable version. Use numbers such as 1.4.0 or 2.0.0-rc.1, without a leading 'v'"
        ))
    }
}

/// `owner/name`, also when given as a github.com address.
fn check_repository(value: &str) -> Result<String, String> {
    let short = value
        .strip_prefix("https://github.com/")
        .unwrap_or(value)
        .trim_end_matches('/');
    let short = short.strip_suffix(".git").unwrap_or(short);
    let part = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && !part.starts_with('-')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    match short.split_once('/') {
        Some((owner, name)) if part(owner) && part(name) && short.len() <= 140 => {
            Ok(short.to_owned())
        }
        _ => Err(format!(
            "'{value}' is not a GitHub repository. Use owner/name or https://github.com/owner/name"
        )),
    }
}

fn check_url(value: &str, what: &str) -> Result<String, String> {
    // Users pipe a script from this address into a shell, so nobody on the way
    // may be able to change it.
    let rest = value.strip_prefix("https://");
    let valid = rest.is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
        && value.len() <= 500
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    ':' | '/' | '.' | '-' | '_' | '~' | '%' | '?' | '=' | '&' | '+' | '@'
                )
        });
    if valid {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "'{value}' is not a usable {what}. Use a full address that starts with https://"
        ))
    }
}

fn check_description(value: &str) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() || value.len() > 200 || value.chars().any(char::is_control) {
        return Err("the description must be one line of at most 200 bytes".to_owned());
    }
    Ok(value.to_owned())
}

/// SPDX identifiers, joined by either OR or AND.
fn check_license(value: &str) -> Result<License, String> {
    let identifier = |text: &str| {
        !text.is_empty()
            && !matches!(text, "OR" | "AND" | "WITH")
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '+'))
    };
    let list = |separator: &str| -> Option<Vec<String>> {
        value
            .split(separator)
            .map(|part| identifier(part).then(|| part.to_owned()))
            .collect()
    };
    if identifier(value) {
        Ok(License::One(value.to_owned()))
    } else if let Some(any) = list(" OR ") {
        Ok(License::Any(any))
    } else if let Some(all) = list(" AND ") {
        Ok(License::All(all))
    } else {
        Err(format!(
            "'{value}' is not a usable licence. Use an SPDX identifier such as MIT, or several joined by OR or AND"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        License, Metadata, check_description, check_license, check_name, check_repository,
        check_url, check_version,
    };
    use crate::project_config::ReleaseSettings;

    #[test]
    fn values_that_could_break_out_of_generated_code_are_refused() {
        for name in ["", "Hello", "1app", "a b", "a'b", "a$b", "../a", "a-", "-a"] {
            assert!(check_name(name).is_err(), "{name}");
        }
        for version in ["", "v1.0.0", "1..0", "1.0-", "1.0+x", "1.0;id", "1.0-a b"] {
            assert!(check_version(version).is_err(), "{version}");
        }
        for repository in [
            "me",
            "me/",
            "a/b/c",
            "../b",
            "https://gitlab.com/a/b",
            "a/b;id",
        ] {
            assert!(check_repository(repository).is_err(), "{repository}");
        }
        for url in [
            "example.com",
            "https://",
            "https://a/'b",
            "https://a/$b",
            "file:///a",
        ] {
            assert!(check_url(url, "homepage").is_err(), "{url}");
        }
        for license in ["", "MIT\"", "MIT OR", "A OR B AND C", "MIT OR OR"] {
            assert!(check_license(license).is_err(), "{license}");
        }
        assert!(check_description("two\nlines").is_err());
    }

    #[test]
    fn repository_supplies_the_homepage_and_download_address() {
        let settings = ReleaseSettings {
            version: Some("1.2.0".to_owned()),
            repository: Some("https://github.com/ada/hello.git".to_owned()),
            license: Some("MIT OR Apache-2.0".to_owned()),
            ..ReleaseSettings::default()
        };
        let flags = ReleaseSettings {
            version: Some("1.3.0-rc.1".to_owned()),
            ..ReleaseSettings::default()
        };
        let metadata = Metadata::resolve(flags, settings, "hello", None).expect("metadata");
        assert_eq!(
            metadata.homepage.as_deref(),
            Some("https://github.com/ada/hello")
        );
        assert_eq!(
            metadata.download_url.as_deref(),
            Some("https://github.com/ada/hello/releases/download/v1.3.0-rc.1")
        );
        assert_eq!(
            metadata.license,
            Some(License::Any(vec![
                "MIT".to_owned(),
                "Apache-2.0".to_owned()
            ]))
        );
        assert!(metadata.is_prerelease());
    }

    #[test]
    fn a_version_is_required() {
        let error = Metadata::resolve(
            ReleaseSettings::default(),
            ReleaseSettings::default(),
            "hello",
            None,
        )
        .expect_err("no version");
        assert!(error.contains("--version"), "{error}");
    }
}
