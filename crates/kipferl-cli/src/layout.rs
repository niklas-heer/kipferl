//! Breaks the CLI's own sentences between words in a narrow terminal.
//!
//! A terminal breaks a long line anywhere, also inside a word. Output that goes
//! to a file or another program keeps its lines, and so do commands to copy.
use std::io::{self, IsTerminal as _, Write};
use std::sync::OnceLock;

/// Narrower terminals get lines of this length anyway.
const MIN_WIDTH: usize = 20;

static WIDTH: OnceLock<usize> = OnceLock::new();

/// Break lines from now on if standard output is a terminal. Only `main` calls
/// this, so tests see whole lines.
pub fn follow_terminal() {
    if let Some(width) = terminal_width() {
        let _ = WIDTH.set(width.max(MIN_WIDTH));
    }
}

fn terminal_width() -> Option<usize> {
    if !io::stdout().is_terminal() {
        return None;
    }
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: `size` lives longer than the call, and TIOCGWINSZ writes one
    // `winsize` to it.
    let status = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &raw mut size) };
    (status == 0 && size.ws_col > 0).then(|| usize::from(size.ws_col))
}

/// Write `text` as one line, or as several that fit. The first line starts with
/// `first`, and the others with as many spaces as `indent` says.
pub(crate) fn line(
    output: &mut dyn Write,
    first: &str,
    indent: usize,
    text: &str,
) -> io::Result<()> {
    writeln!(
        output,
        "{}",
        wrap(first, indent, text, WIDTH.get().copied())
    )
}

fn wrap(first: &str, indent: usize, text: &str, width: Option<usize>) -> String {
    let Some(width) = width else {
        return format!("{first}{text}");
    };
    let mut result = first.to_owned();
    let mut used = visible_length(first);
    let mut is_start = true;
    for word in text.split(' ') {
        let length = visible_length(word);
        if !is_start && used.saturating_add(length).saturating_add(1) > width {
            result.push('\n');
            result.extend(std::iter::repeat_n(' ', indent));
            used = indent;
            is_start = true;
        }
        if !is_start {
            result.push(' ');
            used = used.saturating_add(1);
        }
        result.push_str(word);
        used = used.saturating_add(length);
        is_start = false;
    }
    result
}

/// The number of characters without colour sequences.
fn visible_length(text: &str) -> usize {
    let mut length = 0_usize;
    let mut in_sequence = false;
    for character in text.chars() {
        if in_sequence {
            in_sequence = character != 'm';
        } else if character == '\x1b' {
            in_sequence = true;
        } else {
            length = length.saturating_add(1);
        }
    }
    length
}

#[cfg(test)]
mod tests {
    use super::{visible_length, wrap};

    #[test]
    fn lines_break_between_words_and_keep_their_indent() {
        let text = "one two three four five";
        assert_eq!(wrap("- ", 2, text, None), "- one two three four five");
        assert_eq!(wrap("- ", 2, text, Some(25)), "- one two three four five");
        assert_eq!(
            wrap("- ", 2, text, Some(24)),
            "- one two three four\n  five"
        );
        assert_eq!(
            wrap("- ", 2, text, Some(10)),
            "- one two\n  three\n  four\n  five"
        );
    }

    #[test]
    fn a_long_word_stays_whole_and_colours_take_no_room() {
        assert_eq!(
            wrap("", 4, "see https://example.com/a/long/path now", Some(20)),
            "see\n    https://example.com/a/long/path\n    now"
        );
        let styled = "\x1b[31mred\x1b[0m word";
        assert_eq!(visible_length(styled), 8);
        assert_eq!(wrap("", 0, styled, Some(8)), styled);
    }
}
