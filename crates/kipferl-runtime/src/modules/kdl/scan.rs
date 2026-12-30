//! A first look at KDL text before the recursive parser of the `kdl` crate.
//!
//! That parser recurses for every block, for every star and slash of a
//! comment, and for every stray brace. This pass limits the nesting, removes
//! the comments, and says how much stack the rest can need.

/// Deeper documents are refused, like in the YAML reader.
const MAX_NESTING: usize = 100;
/// The parser doubles its work with each block of this kind inside another.
const MAX_IGNORED_NESTING: usize = 6;
/// More stack than one step of the parser was measured to use.
const STEP: usize = if cfg!(debug_assertions) {
    64 * 1024
} else {
    16 * 1024
};
const MAX_STACK: usize = 1024 * 1024 * 1024;
const NEWLINES: [char; 7] = [
    '\n', '\r', '\u{85}', '\u{b}', '\u{c}', '\u{2028}', '\u{2029}',
];

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Prepared {
    /// The document without comments.
    pub text: String,
    /// Bytes of stack that the parser cannot exceed, also on wrong input.
    pub stack: usize,
}

struct Scanner<'a> {
    rest: &'a str,
    output: String,
    /// The open blocks, and whether a slashdash ignores them.
    blocks: Vec<bool>,
    after_slashdash: bool,
}

pub(super) fn prepare(text: &str) -> Result<Prepared, &'static str> {
    let mut scanner = Scanner {
        rest: text,
        output: String::with_capacity(text.len()),
        blocks: Vec::new(),
        after_slashdash: false,
    };
    while let Some(character) = scanner.rest.chars().next() {
        scanner.step(character)?;
    }
    if !scanner.blocks.is_empty() {
        return Err("no closing '}' for a child block");
    }
    let text = scanner.output;
    // Wrong input can make the parser take text for blocks and comments, so
    // every candidate counts, not only the nesting found here.
    let comments = text.contains("/*");
    let steps = text
        .bytes()
        .filter(|byte| matches!(byte, b'{' | b'}') || comments && matches!(byte, b'*' | b'/'))
        .count();
    let stack = steps.saturating_add(32).saturating_mul(STEP);
    if stack > MAX_STACK {
        return Err("too many child blocks");
    }
    Ok(Prepared { text, stack })
}

impl Scanner<'_> {
    fn step(&mut self, character: char) -> Result<(), &'static str> {
        match character {
            '/' if self.rest.starts_with("//") => {
                let end = self.rest.find(NEWLINES).unwrap_or(self.rest.len());
                self.skip(end);
            }
            '/' if self.rest.starts_with("/*") => {
                let length = comment_length(self.rest).ok_or("no end of a comment")?;
                self.skip(length);
                self.output.push(' ');
            }
            '/' if self.rest.starts_with("/-") => {
                self.copy(2);
                self.after_slashdash = true;
            }
            '"' | '#' => {
                let length = string_length(self.rest).ok_or("no end of a string")?;
                self.copy(length);
                self.after_slashdash = false;
            }
            '{' => {
                self.blocks.push(self.after_slashdash);
                let ignored = self.blocks.iter().filter(|&&ignored| ignored).count();
                if self.blocks.len() > MAX_NESTING || ignored > MAX_IGNORED_NESTING {
                    return Err("the document is nested too deeply");
                }
                self.copy(1);
                self.after_slashdash = false;
            }
            '}' => {
                self.blocks.pop().ok_or("unexpected '}'")?;
                self.copy(1);
                self.after_slashdash = false;
            }
            _ => {
                self.copy(character.len_utf8());
                self.after_slashdash &= character.is_whitespace() || character == '\\';
            }
        }
        Ok(())
    }

    fn skip(&mut self, length: usize) {
        self.rest = self.rest.get(length..).unwrap_or_default();
    }

    fn copy(&mut self, length: usize) {
        self.output
            .push_str(self.rest.get(..length).unwrap_or(self.rest));
        self.skip(length);
    }
}

/// The length of the comment at the start of `text`. Comments can be nested.
fn comment_length(text: &str) -> Option<usize> {
    let mut depth: usize = 0;
    let mut position: usize = 0;
    loop {
        let rest = text.get(position..)?;
        if rest.starts_with("/*") {
            depth = depth.saturating_add(1);
            position = position.saturating_add(2);
        } else if rest.starts_with("*/") {
            depth = depth.saturating_sub(1);
            position = position.saturating_add(2);
            if depth == 0 {
                return Some(position);
            }
        } else {
            position = position.saturating_add(rest.chars().next()?.len_utf8());
        }
    }
}

/// The length of the string at the start of `text`, or of the number signs
/// when they belong to a keyword such as `#true`.
fn string_length(text: &str) -> Option<usize> {
    let quoted = text.trim_start_matches('#');
    let marks = text.get(..text.len().saturating_sub(quoted.len()))?;
    if !quoted.starts_with('"') {
        return Some(marks.len());
    }
    let several_lines = quoted
        .strip_prefix("\"\"\"")
        .is_some_and(|body| body.starts_with(NEWLINES));
    let quote = if several_lines { "\"\"\"" } else { "\"" };
    let end = format!("{quote}{marks}");
    let mut position = quote.len();
    loop {
        let rest = quoted.get(position..)?;
        if rest.starts_with(&end) {
            return marks.len().checked_add(position)?.checked_add(end.len());
        }
        let character = rest.chars().next()?;
        if character == '\\' && marks.is_empty() {
            let after = rest.get(1..)?;
            // A backslash also joins lines, with all the space around.
            let joined = after.len().saturating_sub(after.trim_start().len());
            let escaped = after.chars().next()?.len_utf8();
            position = position.checked_add(1)?.checked_add(joined.max(escaped))?;
        } else if !several_lines && NEWLINES.contains(&character) {
            return None;
        } else {
            position = position.checked_add(character.len_utf8())?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_NESTING, prepare};

    fn text(source: &str) -> Result<String, &'static str> {
        prepare(source).map(|prepared| prepared.text)
    }

    #[test]
    fn keeps_strings_and_drops_comments() {
        assert_eq!(
            text("a \"// {\" /* } /* \" */ */ #\"}\"\\\"# // {\nb #true").as_deref(),
            Ok("a \"// {\"   #\"}\"\\\"# \nb #true")
        );
        assert_eq!(
            text("a \"\"\"\n  { \"x\" /*\n  \"\"\"\nb \"\\\"{\"").as_deref(),
            Ok("a \"\"\"\n  { \"x\" /*\n  \"\"\"\nb \"\\\"{\"")
        );
    }

    #[test]
    fn refuses_deep_and_unfinished_text() {
        let nested = |depth| "a {".repeat(depth) + &"}".repeat(depth);
        assert!(text(&nested(MAX_NESTING)).is_ok());
        for wrong in [
            nested(MAX_NESTING.saturating_add(1)),
            "a /- {".repeat(20) + &"}".repeat(20),
            "}".to_owned(),
            "a {".to_owned(),
            "a \"b\nc\"".to_owned(),
            "a #\"b\"".to_owned(),
            "a /* /* */".to_owned(),
        ] {
            assert!(text(&wrong).is_err(), "{wrong}");
        }
    }
}
