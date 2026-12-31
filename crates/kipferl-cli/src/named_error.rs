//! Errors of the operating system that say which file they are about.
use std::io;
use std::path::Path;

/// Put `path` before the text of an error: "No such file or directory" alone
/// does not tell anybody what to fix.
pub fn at(path: &Path) -> impl FnOnce(io::Error) -> io::Error {
    move |error| io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}
