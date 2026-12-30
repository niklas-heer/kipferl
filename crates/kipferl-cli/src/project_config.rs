//! Small, explicit project defaults shared by commands and the packager.
use std::fs::OpenOptions;
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value};

const MAX_CONFIG_SIZE: u64 = 64 * 1024;
const SETTINGS: [&str; 11] = [
    "entry",
    "output",
    "assets",
    "tests",
    "dependencies",
    "name",
    "version",
    "description",
    "homepage",
    "license",
    "repository",
];

/// What `kipferl release` publishes about the application. The release command
/// checks each value, so other commands keep working while one is unfinished.
#[derive(Debug, Default, Clone)]
pub struct ReleaseSettings {
    pub name: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub homepage: Option<String>,
    pub license: Option<String>,
    pub repository: Option<String>,
}

#[derive(Debug)]
pub struct ProjectConfig {
    pub root: PathBuf,
    pub entry: PathBuf,
    pub output: PathBuf,
    pub assets: Vec<PathBuf>,
    pub tests: Vec<PathBuf>,
    pub release: ReleaseSettings,
}

pub fn discover(start: &Path) -> io::Result<Option<ProjectConfig>> {
    let start = start.canonicalize()?;
    for root in start.ancestors() {
        let path = root.join("kipferl.json");
        match std::fs::metadata(&path) {
            Ok(metadata) if !metadata.is_file() => {
                return Err(invalid(&format!(
                    "{}: configuration must be a regular file",
                    path.display()
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(io::Error::new(
                    error.kind(),
                    format!("{}: {error}", path.display()),
                ));
            }
        }
        // A nonblocking open also protects against a file becoming a FIFO
        // between the metadata check and open. Check the opened handle again.
        let file = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&path)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let result = (|| {
            if !file.metadata()?.is_file() {
                return Err(invalid("configuration must be a regular file"));
            }
            let mut bytes = Vec::new();
            file.take(MAX_CONFIG_SIZE + 1).read_to_end(&mut bytes)?;
            if bytes.len() > 64 * 1024 {
                return Err(invalid("configuration exceeds 64 KiB"));
            }
            let value: Value =
                serde_json::from_slice(&bytes).map_err(|e| invalid(&e.to_string()))?;
            let object = value
                .as_object()
                .ok_or_else(|| invalid("expected a JSON object"))?;
            for key in object.keys() {
                if !SETTINGS.contains(&key.as_str()) {
                    return Err(invalid(&format!(
                        "unknown setting '{key}'; use {}",
                        SETTINGS.join(", ")
                    )));
                }
            }
            if let Some(dependencies) = object.get("dependencies") {
                let valid = dependencies.as_array().is_some_and(|values| {
                    values.iter().all(|value| {
                        value.as_str().is_some_and(|requirement| {
                            !requirement.trim().is_empty()
                                && !requirement.chars().any(char::is_control)
                        })
                    })
                });
                if !valid {
                    return Err(invalid(
                        "'dependencies' must be an array of nonempty requirement strings; use kipferl add <package>",
                    ));
                }
            }
            Ok(ProjectConfig {
                root: root.to_owned(),
                entry: object.get("entry").map_or_else(
                    || Ok(PathBuf::from("app.py")),
                    |value| path_value(value, "entry"),
                )?,
                output: object.get("output").map_or_else(
                    || Ok(PathBuf::from("dist/app")),
                    |value| path_value(value, "output"),
                )?,
                assets: path_list(object, "assets", &[])?,
                tests: path_list(object, "tests", &["tests"])?,
                release: ReleaseSettings {
                    name: text(object, "name")?,
                    version: text(object, "version")?,
                    description: text(object, "description")?,
                    homepage: text(object, "homepage")?,
                    license: text(object, "license")?,
                    repository: text(object, "repository")?,
                },
            })
        })();
        return result
            .map(Some)
            .map_err(|e: io::Error| invalid(&format!("{}: {e}", path.display())));
    }
    Ok(None)
}

fn text(object: &Map<String, Value>, key: &str) -> io::Result<Option<String>> {
    object
        .get(key)
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| invalid(&format!("'{key}' must be a string")))
        })
        .transpose()
}

fn path_value(value: &Value, key: &str) -> io::Result<PathBuf> {
    let text = value
        .as_str()
        .ok_or_else(|| invalid(&format!("'{key}' must contain a path string")))?;
    let path = PathBuf::from(text);
    if text.is_empty()
        || text.contains('\\')
        || text.chars().any(char::is_control)
        || path.is_absolute()
        || path
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        || !path.components().any(|c| matches!(c, Component::Normal(_)))
    {
        return Err(invalid(&format!(
            "'{key}' must be a nonempty project-relative path without '..'"
        )));
    }
    Ok(path)
}

fn path_list(
    object: &Map<String, Value>,
    key: &str,
    defaults: &[&str],
) -> io::Result<Vec<PathBuf>> {
    match object.get(key) {
        None => Ok(defaults.iter().map(PathBuf::from).collect()),
        Some(Value::Array(values)) => values.iter().map(|value| path_value(value, key)).collect(),
        Some(_) => Err(invalid(&format!(
            "'{key}' must be an array of path strings"
        ))),
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.to_owned())
}
