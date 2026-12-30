//! Character classification and case rules as `CPython` applies them.

use super::parser::{Category, FLAG_ASCII, FLAG_UNICODE};
use super::tables::{DECIMAL, EXTRA_CASES, SPACE, WORD};

fn contains(table: &[(u32, u32)], code: u32) -> bool {
    table
        .binary_search_by(|&(low, high)| {
            if high < code {
                std::cmp::Ordering::Less
            } else if low > code {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

fn ascii(code: u32) -> Option<char> {
    char::from_u32(code).filter(char::is_ascii)
}

pub fn is_word(code: u32, unicode: bool) -> bool {
    ascii(code).map_or_else(
        || unicode && contains(WORD, code),
        |character| character.is_ascii_alphanumeric() || character == '_',
    )
}

fn is_space(code: u32, unicode: bool) -> bool {
    match code {
        9..=13 | 32 => true,
        _ => unicode && contains(SPACE, code),
    }
}

fn is_digit(code: u32, unicode: bool) -> bool {
    ascii(code).map_or_else(
        || unicode && contains(DECIMAL, code),
        |character| character.is_ascii_digit(),
    )
}

pub fn in_category(category: Category, code: u32, unicode: bool) -> bool {
    match category {
        Category::Digit => is_digit(code, unicode),
        Category::NotDigit => !is_digit(code, unicode),
        Category::Space => is_space(code, unicode),
        Category::NotSpace => !is_space(code, unicode),
        Category::Word => is_word(code, unicode),
        Category::NotWord => !is_word(code, unicode),
    }
}

/// `CPython`'s simple, one-to-one lowercase mapping.
pub fn lower(code: u32, unicode: bool) -> u32 {
    if let Some(character) = ascii(code) {
        return u32::from(character.to_ascii_lowercase());
    }
    if !unicode {
        return code;
    }
    char::from_u32(code)
        .and_then(|character| character.to_lowercase().next())
        .map_or(code, u32::from)
}

/// The simple uppercase mapping; characters that expand keep their value.
pub fn upper(code: u32, unicode: bool) -> u32 {
    if let Some(character) = ascii(code) {
        return u32::from(character.to_ascii_uppercase());
    }
    if !unicode {
        return code;
    }
    char::from_u32(code).map_or(code, |character| {
        let mut mapped = character.to_uppercase();
        match (mapped.next(), mapped.next()) {
            (Some(single), None) => u32::from(single),
            _ => code,
        }
    })
}

/// Other lowercase characters that `re.IGNORECASE` treats as equal.
pub fn extra_cases(lowered: u32, unicode: bool) -> impl Iterator<Item = u32> {
    let start = if unicode {
        EXTRA_CASES.partition_point(|&(code, _)| code < lowered)
    } else {
        EXTRA_CASES.len()
    };
    EXTRA_CASES
        .iter()
        .skip(start)
        .take_while(move |&&(code, _)| code == lowered)
        .map(|&(_, other)| other)
}

/// A representative shared by every character that differs only in case.
pub fn fold(code: u32, unicode: bool) -> u32 {
    let lowered = lower(code, unicode);
    extra_cases(lowered, unicode).fold(lowered, u32::min)
}

/// Case folding is Unicode-aware unless `re.ASCII` or a bytes pattern is used.
pub const fn unicode_case(flags: u32) -> bool {
    flags & FLAG_UNICODE != 0 && flags & FLAG_ASCII == 0
}

pub fn is_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    let starts = |character: char| {
        character == '_'
            || if character.is_ascii() {
                character.is_ascii_alphabetic()
            } else {
                character.is_alphabetic()
            }
    };
    characters.next().is_some_and(starts)
        && characters.all(|character| {
            starts(character) || is_word(u32::from(character), !character.is_ascii())
        })
}

/// `repr()` of a group name inside an error message.
pub fn python_repr(text: &str, ascii_only: bool) -> String {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut output = String::from(quote);
    for character in text.chars() {
        match character {
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\\' => output.push_str("\\\\"),
            _ if character == quote => {
                output.push('\\');
                output.push(character);
            }
            _ if character.is_control() || (ascii_only && !character.is_ascii()) => {
                output.push_str(&escaped(character));
            }
            _ => output.push(character),
        }
    }
    output.push(quote);
    output
}

fn escaped(character: char) -> String {
    let code = u32::from(character);
    if code <= 0xff {
        format!("\\x{code:02x}")
    } else if code <= 0xffff {
        format!("\\u{code:04x}")
    } else {
        format!("\\U{code:08x}")
    }
}

/// Append a code point to text. The engine stores a lone surrogate like any
/// other character of three bytes.
pub fn encode(code: u32, output: &mut Vec<u8>) {
    if let Some(character) = char::from_u32(code) {
        output.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
        return;
    }
    for byte in [0xed, code >> 6 & 0x3f | 0x80, code & 0x3f | 0x80] {
        output.extend(u8::try_from(byte));
    }
}

/// The number of bytes `encode` writes.
pub const fn encoded_length(code: u32) -> usize {
    match code {
        0..0x80 => 1,
        0x80..0x800 => 2,
        0x800..0x1_0000 => 3,
        _ => 4,
    }
}

/// The code points of text, including lone surrogates.
pub fn decode(text: &[u8]) -> Vec<u32> {
    if let Ok(text) = std::str::from_utf8(text) {
        return text.chars().map(u32::from).collect();
    }
    let mut codes = Vec::with_capacity(text.len());
    for &byte in text {
        match (byte, codes.last_mut()) {
            (0x80..0xc0, Some(code)) => *code = *code << 6 | u32::from(byte & 0x3f),
            (0xf0.., _) => codes.push(u32::from(byte & 0x07)),
            (0xe0.., _) => codes.push(u32::from(byte & 0x0f)),
            (0xc0.., _) => codes.push(u32::from(byte & 0x1f)),
            _ => codes.push(u32::from(byte)),
        }
    }
    codes
}

/// The value of a decimal digit of any script, as `int()` reads it.
pub fn digit_value(character: char) -> Option<i64> {
    let code = u32::from(character);
    let index = DECIMAL.partition_point(|(_, last)| *last < code);
    let (first, _) = DECIMAL.get(index).filter(|(first, _)| *first <= code)?;
    // Every range starts at a zero and holds whole sets of ten digits.
    Some(i64::from(code.wrapping_sub(*first).rem_euclid(10)))
}
