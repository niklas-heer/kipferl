//! Reads the values of command-line options.

/// The value that follows `option` on the command line.
///
/// Another option is never a value. Otherwise `--description --dry-run` would
/// use up the option that stops the real work.
pub fn value<'a>(
    option: &str,
    what: &str,
    following: &mut impl Iterator<Item = &'a String>,
) -> Result<String, String> {
    match following.next() {
        None => Err(format!("{option} requires {what}")),
        Some(next) if next.is_empty() => {
            Err(format!("{option} requires {what}, but got an empty text"))
        }
        Some(next) if next.starts_with('-') => Err(format!(
            "{option} requires {what}, but '{next}' follows, which looks like an option"
        )),
        Some(next) => Ok(next.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::value;

    #[test]
    fn an_option_or_an_empty_text_is_not_a_value() {
        let read = |following: &[&str]| {
            let following: Vec<_> = following.iter().map(ToString::to_string).collect();
            value("--output", "a file", &mut following.iter())
        };
        assert_eq!(read(&["app"]), Ok("app".to_owned()));
        assert_eq!(read(&[]), Err("--output requires a file".to_owned()));
        for (next, expected) in [("--dry-run", "'--dry-run'"), ("-o", "'-o'"), ("", "empty")] {
            let message = read(&[next, "app"]).expect_err("not a value");
            assert!(message.starts_with("--output requires a file, but"));
            assert!(message.contains(expected), "{message}");
        }
    }
}
