//! Shell-style patterns with the exact rules of `CPython`'s `fnmatch`.

enum Token {
    /// `*`
    Many,
    /// `?`
    One,
    Literal(u32),
    Class {
        negated: bool,
        ranges: Vec<(u32, u32)>,
    },
}

/// A compiled pattern over code points, or over bytes for `bytes` patterns.
pub struct Pattern(Vec<Token>);

const fn point(character: char) -> u32 {
    // A `char` is a code point by definition.
    #[expect(
        clippy::as_conversions,
        reason = "u32::from is not const, and char to u32 loses nothing."
    )]
    let value = character as u32;
    value
}

const HYPHEN: u32 = point('-');
const BANG: u32 = point('!');
const CLOSE: u32 = point(']');

/// Parse the class after `[`. Returns `None` when it never closes.
fn class(rest: &[u32]) -> Option<(Token, usize)> {
    let negated = rest.first() == Some(&BANG);
    let start = usize::from(negated);
    // A bracket right at the start is a member, not the end.
    let searched = start.saturating_add(usize::from(rest.get(start) == Some(&CLOSE)));
    let end = rest
        .iter()
        .skip(searched)
        .position(|value| *value == CLOSE)?
        .saturating_add(searched);
    let members = rest.get(start..end)?;
    let mut ranges = Vec::new();
    let mut index = 0;
    while let Some(first) = members.get(index).copied() {
        let hyphen = members.get(index.saturating_add(1)) == Some(&HYPHEN);
        if let Some(last) = members
            .get(index.saturating_add(2))
            .copied()
            .filter(|_| hyphen)
        {
            // Reversed ranges are empty.
            if first <= last {
                ranges.push((first, last));
            }
            index = index.saturating_add(3);
        } else {
            ranges.push((first, first));
            index = index.saturating_add(1);
        }
    }
    Some((Token::Class { negated, ranges }, end.saturating_add(1)))
}

impl Pattern {
    pub fn new(pattern: &[u32]) -> Self {
        let mut tokens = Vec::with_capacity(pattern.len());
        let mut rest = pattern;
        while let Some((value, after)) = rest.split_first() {
            rest = after;
            tokens.push(match char::from_u32(*value) {
                Some('*') => Token::Many,
                Some('?') => Token::One,
                Some('[') => {
                    if let Some((token, length)) = class(after) {
                        rest = after.get(length..).unwrap_or_default();
                        token
                    } else {
                        Token::Literal(*value)
                    }
                }
                _ => Token::Literal(*value),
            });
        }
        Self(tokens)
    }

    pub fn matches(&self, text: &[u32]) -> bool {
        let (mut token, mut position) = (0_usize, 0_usize);
        // Where to continue when the last `*` has to swallow one more.
        let mut retry: Option<(usize, usize)> = None;
        while let Some(value) = text.get(position) {
            let fits = match self.0.get(token) {
                Some(Token::Many) => {
                    token = token.saturating_add(1);
                    retry = Some((token, position));
                    continue;
                }
                Some(Token::One) => true,
                Some(Token::Literal(literal)) => literal == value,
                Some(Token::Class { negated, ranges }) => {
                    ranges
                        .iter()
                        .any(|(first, last)| (first..=last).contains(&value))
                        != *negated
                }
                None => false,
            };
            if fits {
                token = token.saturating_add(1);
                position = position.saturating_add(1);
            } else if let Some((after, start)) = retry {
                token = after;
                position = start.saturating_add(1);
                retry = Some((after, position));
            } else {
                return false;
            }
        }
        self.0
            .iter()
            .skip(token)
            .all(|token| matches!(token, Token::Many))
    }
}

#[cfg(test)]
mod tests {
    use super::Pattern;

    fn matches(pattern: &str, text: &str) -> bool {
        let points = |text: &str| text.chars().map(u32::from).collect::<Vec<_>>();
        Pattern::new(&points(pattern)).matches(&points(text))
    }

    #[test]
    fn follows_cpython() {
        for (pattern, text, expected) in [
            ("foo", "foo", true),
            ("f*o", "foo", true),
            ("foo*bar", "foobazbar", true),
            ("a?c", "aäc", true),
            ("[a-z]", "m", true),
            ("[a-z]", "M", false),
            ("[!a-z]", "M", true),
            ("[^a]", "^", true),
            ("[^a]", "b", false),
            ("[]a]", "]", true),
            ("[!]a]", "]", false),
            ("[a-]", "-", true),
            ("[z-a]", "m", false),
            ("[!z-a]", "m", true),
            ("[a-c-e]", "-", true),
            ("[", "[", true),
            ("[a", "[a", true),
            ("[!", "[!", true),
            ("", "", true),
            ("", "a", false),
            ("*", "a\nb", true),
            ("*a*a*b", "aaaaaaaaaaaaaaaaaaaaaaac", false),
            ("**", "", true),
        ] {
            assert_eq!(matches(pattern, text), expected, "{text:?} vs {pattern:?}");
        }
    }
}
