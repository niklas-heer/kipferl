//! Text as a terminal shows it: how many columns it takes, and how to cut and
//! wrap it. Escape sequences take no columns and are never split.

use std::mem;

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

const RESET: &str = "\x1b[0m";
const TAB: usize = 8;
const ZERO_WIDTH_JOINER: char = '\u{200d}';

#[derive(Clone, Copy)]
enum Piece<'a> {
    Escape(&'a str),
    /// One character as a reader sees it, with its accents and joined emoji,
    /// and the number of columns it takes.
    Visible(&'a str, usize),
}

impl Piece<'_> {
    const fn columns(&self) -> usize {
        match self {
            Self::Escape(_) => 0,
            Self::Visible(_, columns) => *columns,
        }
    }

    fn is_space(&self) -> bool {
        matches!(self, Self::Visible(" ", _))
    }
}

/// The length of the escape sequence that `text` starts with.
fn escape_length(text: &str) -> usize {
    let mut characters = text.char_indices().skip(1);
    let mut end = |is_final: fn(char) -> bool| {
        characters
            .find(|(_, character)| is_final(*character))
            .map_or(text.len(), |(index, character)| {
                index.saturating_add(character.len_utf8())
            })
    };
    match text.as_bytes().get(1) {
        // The bracket itself is in the range of final characters.
        Some(b'[') => {
            end(|character| character == '[');
            end(|character| ('\x40'..='\x7e').contains(&character))
        }
        // An operating system command, such as a link, ends with BEL or ESC \.
        Some(b']') => {
            let length = end(|character| matches!(character, '\x07' | '\x1b'));
            let closed_by_escape = text
                .get(..length)
                .is_some_and(|command| command.ends_with('\x1b'));
            if closed_by_escape && text.as_bytes().get(length) == Some(&b'\\') {
                length.saturating_add(1)
            } else {
                length
            }
        }
        _ => end(|_| true),
    }
}

/// The length of the visible character that `text` starts with.
fn cluster_length(text: &str) -> usize {
    let is_regional = |character| matches!(character, '\u{1f1e6}'..='\u{1f1ff}');
    let mut previous = None;
    for (index, character) in text.char_indices() {
        // Two regional letters are one flag, and the third starts the next one.
        let is_second_letter = previous.is_some_and(is_regional)
            && is_regional(character)
            && index == character.len_utf8();
        let joined = previous.is_none()
            || is_second_letter
            || previous == Some(ZERO_WIDTH_JOINER)
            || matches!(character, '\u{1f3fb}'..='\u{1f3ff}')
            || (!character.is_control() && character.width() == Some(0));
        if !joined {
            return index;
        }
        previous = Some(character);
    }
    text.len()
}

/// The pieces of one line. Tabs become spaces, and other control characters,
/// which take no columns, stay out.
fn pieces(line: &str) -> Vec<Piece<'_>> {
    let mut result = Vec::new();
    let mut columns = 0_usize;
    let mut rest = line;
    while let Some(first) = rest.chars().next() {
        let length = match first {
            '\x1b' => escape_length(rest),
            _ if first.is_control() => first.len_utf8(),
            _ => cluster_length(rest),
        };
        let (piece, after) = rest.split_at_checked(length).unwrap_or((rest, ""));
        rest = after;
        match first {
            '\x1b' => result.push(Piece::Escape(piece)),
            '\t' => {
                let count = TAB.saturating_sub(columns.checked_rem(TAB).unwrap_or(0));
                result.extend(std::iter::repeat_n(Piece::Visible(" ", 1), count));
                columns = columns.saturating_add(count);
            }
            _ if first.is_control() => {}
            _ => {
                let width = piece.width();
                columns = columns.saturating_add(width);
                result.push(Piece::Visible(piece, width));
            }
        }
    }
    result
}

fn total(pieces: &[Piece<'_>]) -> usize {
    pieces
        .iter()
        .fold(0, |sum, piece| sum.saturating_add(piece.columns()))
}

/// Whether each byte of `text` is a character of one column. Most text is.
fn is_simple(text: &str) -> bool {
    text.bytes().all(|byte| matches!(byte, b' '..=b'~'))
}

/// The columns that `text` takes on one line.
pub(super) fn width(text: &str) -> usize {
    if is_simple(text) {
        return text.len();
    }
    total(&pieces(text))
}

/// Break a line into lines of at most `limit` columns, at spaces if it has any.
fn wrap<'a>(line: Vec<Piece<'a>>, limit: usize) -> Vec<Vec<Piece<'a>>> {
    let mut lines = Vec::new();
    let mut current: Vec<Piece<'a>> = Vec::new();
    let mut columns = 0_usize;
    // Where the last space after a word is.
    let mut space = None;
    let mut continued = false;
    for piece in line {
        if columns > 0 && columns.saturating_add(piece.columns()) > limit {
            let rest = if piece.is_space() {
                Vec::new()
            } else {
                space.map_or_else(Vec::new, |index: usize| {
                    current.split_off(index.saturating_add(1).min(current.len()))
                })
            };
            while current.last().is_some_and(Piece::is_space) {
                current.pop();
            }
            lines.push(mem::replace(&mut current, rest));
            columns = total(&current);
            space = None;
            continued = true;
        }
        if piece.is_space() {
            if continued && columns == 0 {
                continue;
            }
            if current
                .iter()
                .any(|piece| !piece.is_space() && piece.columns() > 0)
            {
                space = Some(current.len());
            }
        }
        columns = columns.saturating_add(piece.columns());
        current.push(piece);
    }
    lines.push(current);
    lines
}

/// Write lines so that each one stands alone: colours that are still on at the
/// end of a line stop there and start again on the next one.
fn write_lines(lines: Vec<Vec<Piece<'_>>>) -> Vec<String> {
    let mut active = String::new();
    lines
        .into_iter()
        .map(|line| {
            let mut output = active.clone();
            for piece in line {
                match piece {
                    Piece::Escape(sequence) => {
                        output.push_str(sequence);
                        if sequence.starts_with("\x1b[") && sequence.ends_with('m') {
                            if matches!(sequence, "\x1b[m" | RESET) {
                                active.clear();
                            } else {
                                active.push_str(sequence);
                            }
                        }
                    }
                    Piece::Visible(text, _) => output.push_str(text),
                }
            }
            if !active.is_empty() {
                output.push_str(RESET);
            }
            output
        })
        .collect()
}

/// The lines of `text`, none wider than `limit`. There is always one.
pub(super) fn lines(text: &str, limit: Option<usize>) -> Vec<String> {
    if is_simple(text) && limit.is_none_or(|limit| text.len() <= limit) {
        return vec![text.to_owned()];
    }
    let mut result = Vec::new();
    for line in text.split('\n') {
        let line = pieces(line);
        match limit {
            Some(limit) => result.extend(wrap(line, limit.max(1))),
            None => result.push(line),
        }
    }
    write_lines(result)
}

/// `text` on one line of at most `limit` columns. A cut text ends with "…".
pub(super) fn one_line(text: &str, limit: Option<usize>) -> String {
    let text = text.replace("\r\n", " ").replace('\n', " ");
    let line = pieces(&text);
    let limit = limit.unwrap_or(usize::MAX);
    if total(&line) <= limit {
        return write_lines(vec![line]).concat();
    }
    let mut columns = 0_usize;
    let mut kept = Vec::new();
    for piece in line {
        columns = columns.saturating_add(piece.columns());
        if columns >= limit {
            break;
        }
        kept.push(piece);
    }
    if limit > 0 {
        kept.push(Piece::Visible("…", 1));
    }
    write_lines(vec![kept]).concat()
}

/// `text` on one line without its escape sequences, for a widget that styles
/// whole lines.
#[cfg(feature = "interactive")]
pub(super) fn plain(text: &str) -> String {
    let text = one_line(text, None);
    pieces(&text)
        .into_iter()
        .filter_map(|piece| match piece {
            Piece::Visible(text, _) => Some(text),
            Piece::Escape(_) => None,
        })
        .collect()
}

/// `text` with spaces behind it up to `columns`.
pub(super) fn pad(text: &str, columns: usize) -> String {
    let missing = columns.saturating_sub(width(text));
    format!("{text}{}", " ".repeat(missing))
}

/// `pattern` again and again until it fills exactly `columns`.
pub(super) fn fill(pattern: &str, columns: usize) -> String {
    let pattern = pieces(pattern);
    let mut output = String::new();
    let mut left = columns;
    if total(&pattern) == 0 {
        return output;
    }
    for piece in pattern.iter().cycle() {
        if left == 0 {
            break;
        }
        let Some(after) = left.checked_sub(piece.columns()) else {
            // Half of a wide character does not exist.
            output.push_str(&" ".repeat(left));
            break;
        };
        left = after;
        let (Piece::Visible(text, _) | Piece::Escape(text)) = piece;
        output.push_str(text);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::{fill, lines, one_line, pad, width};

    #[test]
    fn width_is_what_a_terminal_shows() {
        for (text, expected) in [
            ("", 0),
            ("hello", 5),
            ("Müller", 6),
            ("e\u{301}", 1),
            ("✓ — │ • … ─", 11),
            ("界", 2),
            ("🙂", 2),
            ("👍🏽", 2),
            ("👨\u{200d}👩\u{200d}👧", 2),
            ("a\tb", 9),
            ("a\0b", 2),
        ] {
            assert_eq!(width(text), expected, "{text:?}");
        }
    }

    #[test]
    fn escape_sequences_take_no_columns() {
        for (text, expected) in [
            ("\x1b[1;31mhi\x1b[0m", 2),
            ("\x1b[2Ahi", 2),
            ("\x1b[?25lhi", 2),
            ("\x1b]8;;https://example.com\x1b\\link\x1b]8;;\x1b\\", 4),
            ("\x1b]0;title\x07hi", 2),
            ("\x1b7hi", 2),
            ("hi\x1b", 2),
            ("hi\x1b[", 2),
            ("hi\x1b[12", 2),
        ] {
            assert_eq!(width(text), expected, "{text:?}");
        }
    }

    #[test]
    fn a_colour_stops_at_the_end_of_a_line_and_starts_again() {
        assert_eq!(
            lines("\x1b[31ma\nb\x1b[0m\r\nc", None),
            ["\x1b[31ma\x1b[0m", "\x1b[31mb\x1b[0m", "c"]
        );
    }

    #[test]
    fn long_lines_break_at_spaces_and_inside_long_words() {
        assert_eq!(lines("one two  three", Some(7)), ["one two", "three"]);
        assert_eq!(lines("  indented text", Some(11)), ["  indented", "text"]);
        assert_eq!(lines("abcdefgh", Some(3)), ["abc", "def", "gh"]);
        assert_eq!(lines("世界世界", Some(5)), ["世界", "世界"]);
        assert_eq!(lines("世", Some(1)), ["世"]);
        assert_eq!(lines("a\n\nb", Some(3)), ["a", "", "b"]);
        assert_eq!(
            lines("\x1b[1mone two\x1b[0m", Some(4)),
            ["\x1b[1mone\x1b[0m", "\x1b[1mtwo\x1b[0m"]
        );
    }

    #[test]
    fn one_line_joins_and_cuts() {
        assert_eq!(one_line("a\nb", None), "a b");
        assert_eq!(one_line("abcdef", Some(4)), "abc…");
        assert_eq!(one_line("abcd", Some(4)), "abcd");
        assert_eq!(one_line("世界", Some(3)), "世…");
        assert_eq!(
            one_line("\x1b[1mabcdef\x1b[0m", Some(3)),
            "\x1b[1mab…\x1b[0m"
        );
        assert_eq!(one_line("abc", Some(0)), "");
    }

    #[test]
    fn padding_and_filling_reach_the_width() {
        assert_eq!(pad("界", 3), "界 ");
        assert_eq!(pad("abc", 2), "abc");
        assert_eq!(fill("─", 3), "───");
        assert_eq!(fill("=-", 5), "=-=-=");
        assert_eq!(fill("界", 3), "界 ");
        assert_eq!(fill("", 3), "");
    }

    #[cfg(feature = "interactive")]
    #[test]
    fn plain_text_has_one_line_and_no_escape_sequences() {
        assert_eq!(super::plain("\x1b[1ma\nb\x1b[0m\x1b[A"), "a b");
    }
}
