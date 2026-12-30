//! Text encodings and error handlers for files and standard streams.
//!
//! Decoded text is UTF-8, except that a lone surrogate keeps its three-byte
//! form (WTF-8). The `surrogateescape` handler relies on that to carry
//! undecodable bytes through file names, `os.environ` and text streams.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Utf8,
    Utf8Sig,
    Ascii,
    Latin1,
    Cp1252,
    Utf16(Order),
    Utf32(Order),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    /// Read the byte order mark; write one in native (little-endian) order.
    Marked,
    Little,
    Big,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Errors {
    Strict,
    Ignore,
    Replace,
    SurrogateEscape,
    SurrogatePass,
    BackslashReplace,
    XmlCharRefReplace,
}

/// Why text could not be converted; mirrors the fields of `UnicodeError`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CodecError {
    pub encoding: &'static str,
    pub start: usize,
    pub end: usize,
    pub reason: &'static str,
}

const CP1252: [u16; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039,
    0x0152, 0, 0x017D, 0, 0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC,
    0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

impl Encoding {
    pub fn parse(name: &str) -> Option<Self> {
        let normalized: String = name
            .chars()
            .map(|character| match character {
                '-' | ' ' => '_',
                other => other.to_ascii_lowercase(),
            })
            .collect();
        Some(match normalized.as_str() {
            "utf_8" | "utf8" | "u8" | "utf" | "cp65001" => Self::Utf8,
            "utf_8_sig" | "utf8_sig" => Self::Utf8Sig,
            "ascii" | "us_ascii" | "646" | "ansi_x3.4_1968" => Self::Ascii,
            "latin_1" | "latin1" | "latin" | "iso_8859_1" | "iso8859_1" | "8859" | "l1"
            | "cp819" | "iso_8859_1_1987" => Self::Latin1,
            "cp1252" | "windows_1252" | "1252" => Self::Cp1252,
            "utf_16" | "utf16" | "u16" => Self::Utf16(Order::Marked),
            "utf_16_le" | "utf_16le" | "utf16_le" => Self::Utf16(Order::Little),
            "utf_16_be" | "utf_16be" | "utf16_be" => Self::Utf16(Order::Big),
            "utf_32" | "utf32" | "u32" => Self::Utf32(Order::Marked),
            "utf_32_le" | "utf_32le" | "utf32_le" => Self::Utf32(Order::Little),
            "utf_32_be" | "utf_32be" | "utf32_be" => Self::Utf32(Order::Big),
            _ => return None,
        })
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf8Sig => "utf-8-sig",
            Self::Ascii => "ascii",
            Self::Latin1 => "latin-1",
            Self::Cp1252 => "charmap",
            Self::Utf16(Order::Marked) => "utf-16",
            Self::Utf16(Order::Little) => "utf-16-le",
            Self::Utf16(Order::Big) => "utf-16-be",
            Self::Utf32(Order::Marked) => "utf-32",
            Self::Utf32(Order::Little) => "utf-32-le",
            Self::Utf32(Order::Big) => "utf-32-be",
        }
    }

    /// Line ends are single ASCII bytes, so lines can be found before decoding.
    pub const fn is_ascii_compatible(self) -> bool {
        !matches!(self, Self::Utf16(_) | Self::Utf32(_))
    }

    /// Every byte is one character.
    pub const fn is_single_byte(self) -> bool {
        matches!(self, Self::Ascii | Self::Latin1 | Self::Cp1252)
    }
}

impl Errors {
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "strict" => Self::Strict,
            "ignore" => Self::Ignore,
            "replace" => Self::Replace,
            "surrogateescape" => Self::SurrogateEscape,
            "surrogatepass" => Self::SurrogatePass,
            "backslashreplace" => Self::BackslashReplace,
            "xmlcharrefreplace" => Self::XmlCharRefReplace,
            _ => return None,
        })
    }
}

/// Append one code point, including lone surrogates, in UTF-8 form.
pub fn push_code_point(output: &mut Vec<u8>, value: u32) {
    if let Some(character) = char::from_u32(value) {
        output.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
        return;
    }
    let part = |shift: u32, mask: u32, tag: u32| {
        u8::try_from((value.wrapping_shr(shift) & mask) | tag).unwrap_or(b'?')
    };
    output.extend_from_slice(&[
        part(12, 0x0F, 0xE0),
        part(6, 0x3F, 0x80),
        part(0, 0x3F, 0x80),
    ]);
}

/// Decode the first code point of text in the engine's representation.
///
/// Malformed input, which the engine should never produce, reads as one byte.
pub fn next_code_point(text: &[u8]) -> Option<(u32, usize)> {
    let first = u32::from(*text.first()?);
    let tail = |index: usize| {
        text.get(index)
            .filter(|byte| **byte & 0xC0 == 0x80)
            .map(|byte| u32::from(*byte & 0x3F))
    };
    let decoded = match first {
        0x00..=0x7F => Some((first, 1)),
        0xC0..=0xDF => tail(1).map(|one| (((first & 0x1F) << 6) | one, 2)),
        0xE0..=0xEF => tail(1)
            .zip(tail(2))
            .map(|(one, two)| (((first & 0x0F) << 12) | (one << 6) | two, 3)),
        0xF0..=0xF7 => tail(1)
            .zip(tail(2))
            .zip(tail(3))
            .map(|((one, two), three)| {
                (((first & 0x07) << 18) | (one << 12) | (two << 6) | three, 4)
            }),
        _ => None,
    };
    Some(decoded.unwrap_or((first, 1)))
}

pub struct CodePoints<'a>(&'a [u8]);

impl Iterator for CodePoints<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        let (value, width) = next_code_point(self.0)?;
        self.0 = self.0.get(width..).unwrap_or(&[]);
        Some(value)
    }
}

pub const fn code_points(text: &[u8]) -> CodePoints<'_> {
    CodePoints(text)
}

/// Number of characters in text of the engine's representation.
pub fn character_count(text: &[u8]) -> usize {
    text.iter().filter(|byte| **byte & 0xC0 != 0x80).count()
}

const fn is_surrogate(value: u32) -> bool {
    value >= 0xD800 && value <= 0xDFFF
}

fn has_surrogate(text: &[u8]) -> bool {
    text.windows(2)
        .any(|pair| matches!(pair, [0xED, second] if *second >= 0xA0))
}

/// Length and reason of the malformed sequence at the start of `bytes`.
fn malformed_utf8(bytes: &[u8]) -> (usize, &'static str) {
    let Some(first) = bytes.first() else {
        return (0, "unexpected end of data");
    };
    let (needed, second) = match first {
        0xC2..=0xDF => (1, 0x80..=0xBF),
        0xE0 => (2, 0xA0..=0xBF),
        0xED => (2, 0x80..=0x9F),
        0xE1..=0xEF => (2, 0x80..=0xBF),
        0xF0 => (3, 0x90..=0xBF),
        0xF1..=0xF3 => (3, 0x80..=0xBF),
        0xF4 => (3, 0x80..=0x8F),
        _ => return (1, "invalid start byte"),
    };
    let mut width = 1_usize;
    for index in 1..=needed {
        match bytes.get(index) {
            None => return (width, "unexpected end of data"),
            Some(byte) if (index == 1 && !second.contains(byte)) || byte & 0xC0 != 0x80 => {
                return (width, "invalid continuation byte");
            }
            Some(_) => width = width.saturating_add(1),
        }
    }
    (width, "invalid continuation byte")
}

/// How many bytes at the end of `bytes` may be the start of a longer UTF-8
/// sequence that has not been read completely.
pub fn incomplete_tail(bytes: &[u8]) -> usize {
    for back in 1..=3_usize {
        let Some(start) = bytes.len().checked_sub(back) else {
            return 0;
        };
        let Some(tail) = bytes.get(start..) else {
            return 0;
        };
        match tail.first() {
            Some(byte) if byte & 0xC0 == 0x80 => {}
            Some(byte) if *byte >= 0xC2 => {
                let (width, reason) = malformed_utf8(tail);
                return if width == back && reason == "unexpected end of data" {
                    back
                } else {
                    0
                };
            }
            _ => return 0,
        }
    }
    0
}

/// Apply an error handler to undecodable `bytes`.
fn recover_decoding(output: &mut Vec<u8>, bytes: &[u8], errors: Errors) -> bool {
    match errors {
        Errors::Ignore => {}
        Errors::Replace => push_code_point(output, 0xFFFD),
        Errors::SurrogateEscape => {
            if bytes.iter().any(|byte| *byte < 0x80) {
                return false;
            }
            for byte in bytes {
                push_code_point(output, 0xDC00 | u32::from(*byte));
            }
        }
        Errors::BackslashReplace => {
            for byte in bytes {
                output.extend_from_slice(format!("\\x{byte:02x}").as_bytes());
            }
        }
        Errors::Strict | Errors::SurrogatePass | Errors::XmlCharRefReplace => return false,
    }
    true
}

pub fn decode(bytes: &[u8], encoding: Encoding, errors: Errors) -> Result<Vec<u8>, CodecError> {
    match encoding {
        Encoding::Utf8 => decode_utf8(bytes, errors),
        Encoding::Utf8Sig => {
            decode_utf8(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes), errors)
        }
        Encoding::Ascii | Encoding::Latin1 | Encoding::Cp1252 => {
            decode_single_bytes(bytes, encoding, errors)
        }
        Encoding::Utf16(order) => decode_utf16(bytes, order, errors),
        Encoding::Utf32(order) => decode_utf32(bytes, order, errors),
    }
}

fn decode_utf8(bytes: &[u8], errors: Errors) -> Result<Vec<u8>, CodecError> {
    let mut output = Vec::with_capacity(bytes.len());
    let mut offset = 0_usize;
    loop {
        let rest = bytes.get(offset..).unwrap_or(&[]);
        let valid = match std::str::from_utf8(rest) {
            Ok(_) => {
                output.extend_from_slice(rest);
                return Ok(output);
            }
            Err(error) => error.valid_up_to(),
        };
        output.extend_from_slice(rest.get(..valid).unwrap_or(&[]));
        let bad = rest.get(valid..).unwrap_or(&[]);
        let start = offset.saturating_add(valid);
        let (width, reason) = if errors == Errors::SurrogatePass
            && let Some((value, 3)) = next_code_point(bad)
            && is_surrogate(value)
        {
            push_code_point(&mut output, value);
            offset = start.saturating_add(3);
            continue;
        } else {
            malformed_utf8(bad)
        };
        let width = width.max(1);
        if !recover_decoding(&mut output, bad.get(..width).unwrap_or(bad), errors) {
            return Err(CodecError {
                encoding: "utf-8",
                start,
                end: start.saturating_add(width),
                reason,
            });
        }
        offset = start.saturating_add(width);
    }
}

fn decode_single_bytes(
    bytes: &[u8],
    encoding: Encoding,
    errors: Errors,
) -> Result<Vec<u8>, CodecError> {
    let mut output = Vec::with_capacity(bytes.len());
    for (index, byte) in bytes.iter().enumerate() {
        let mapped = match (encoding, byte) {
            (_, 0..=0x7F) | (Encoding::Latin1, _) | (Encoding::Cp1252, 0xA0..) => {
                Some(u32::from(*byte))
            }
            (Encoding::Cp1252, _) => CP1252
                .get(usize::from(*byte & 0x1F))
                .filter(|value| **value != 0)
                .map(|value| u32::from(*value)),
            _ => None,
        };
        if let Some(value) = mapped {
            push_code_point(&mut output, value);
        } else if !recover_decoding(&mut output, &[*byte], errors) {
            return Err(CodecError {
                encoding: encoding.name(),
                start: index,
                end: index.saturating_add(1),
                reason: if encoding == Encoding::Ascii {
                    "ordinal not in range(128)"
                } else {
                    "character maps to <undefined>"
                },
            });
        }
    }
    Ok(output)
}

fn decode_utf16(bytes: &[u8], order: Order, errors: Errors) -> Result<Vec<u8>, CodecError> {
    let (big, skip) = match (order, bytes) {
        (Order::Big, _) => (true, 0),
        (Order::Marked, [0xFE, 0xFF, ..]) => (true, 2),
        (Order::Marked, [0xFF, 0xFE, ..]) => (false, 2),
        _ => (false, 0),
    };
    let encoding = if order == Order::Marked {
        if big { "utf-16-be" } else { "utf-16-le" }
    } else {
        Encoding::Utf16(order).name()
    };
    let unit = |index: usize| match bytes.get(index..)? {
        [one, two, ..] if big => Some(u32::from(u16::from_be_bytes([*one, *two]))),
        [one, two, ..] => Some(u32::from(u16::from_le_bytes([*one, *two]))),
        _ => None,
    };
    let mut output = Vec::with_capacity(bytes.len());
    let mut index: usize = skip;
    while index < bytes.len() {
        let next = index.saturating_add(2);
        let (value, end, reason) = match (unit(index), unit(next)) {
            (None, _) => (None, bytes.len(), "truncated data"),
            (Some(high @ 0xD800..=0xDBFF), Some(low @ 0xDC00..=0xDFFF)) => (
                Some((((high & 0x3FF) << 10) | (low & 0x3FF)).wrapping_add(0x1_0000)),
                next.saturating_add(2),
                "",
            ),
            (Some(0xD800..=0xDBFF), None) => (None, bytes.len(), "unexpected end of data"),
            (Some(0xD800..=0xDBFF), _) => (None, next, "illegal UTF-16 surrogate"),
            (Some(0xDC00..=0xDFFF), _) => (None, next, "illegal encoding"),
            (Some(value), _) => (Some(value), next, ""),
        };
        if let Some(value) = value {
            push_code_point(&mut output, value);
        } else if errors == Errors::SurrogatePass
            && let Some(value) = unit(index)
        {
            push_code_point(&mut output, value);
        } else if !recover_decoding(&mut output, bytes.get(index..end).unwrap_or(&[]), errors) {
            return Err(CodecError {
                encoding,
                start: index,
                end,
                reason,
            });
        }
        index = end;
    }
    Ok(output)
}

fn decode_utf32(bytes: &[u8], order: Order, errors: Errors) -> Result<Vec<u8>, CodecError> {
    let (big, skip) = match (order, bytes) {
        (Order::Big, _) => (true, 0),
        (Order::Marked, [0, 0, 0xFE, 0xFF, ..]) => (true, 4),
        (Order::Marked, [0xFF, 0xFE, 0, 0, ..]) => (false, 4),
        _ => (false, 0),
    };
    let mut output = Vec::with_capacity(bytes.len());
    let mut index: usize = skip;
    for unit in bytes.get(skip..).unwrap_or(&[]).chunks(4) {
        let end = index.saturating_add(unit.len());
        let value = <[u8; 4]>::try_from(unit).ok().map(|unit| {
            if big {
                u32::from_be_bytes(unit)
            } else {
                u32::from_le_bytes(unit)
            }
        });
        match value {
            Some(value) if char::from_u32(value).is_some() => push_code_point(&mut output, value),
            Some(value) if is_surrogate(value) && errors == Errors::SurrogatePass => {
                push_code_point(&mut output, value);
            }
            _ if recover_decoding(&mut output, unit, errors) => {}
            _ => {
                return Err(CodecError {
                    encoding: Encoding::Utf32(order).name(),
                    start: index,
                    end,
                    reason: match value {
                        None => "truncated data",
                        Some(value) if is_surrogate(value) => {
                            "code point in surrogate code point range(0xd800, 0xe000)"
                        }
                        Some(_) => "code point not in range(0x110000)",
                    },
                });
            }
        }
        index = end;
    }
    Ok(output)
}

/// Encode text. `first` says whether a byte order mark belongs in front.
pub fn encode(
    text: &[u8],
    encoding: Encoding,
    errors: Errors,
    first: bool,
) -> Result<Vec<u8>, CodecError> {
    let mut output = Vec::with_capacity(text.len());
    if first {
        push_mark(&mut output, encoding);
    }
    let direct = match encoding {
        Encoding::Utf8 | Encoding::Utf8Sig => !has_surrogate(text),
        Encoding::Ascii | Encoding::Latin1 | Encoding::Cp1252 => text.is_ascii(),
        Encoding::Utf16(_) | Encoding::Utf32(_) => false,
    };
    if direct {
        output.extend_from_slice(text);
        return Ok(output);
    }
    let points: Vec<u32> = code_points(text).collect();
    let mut index = 0_usize;
    while let Some(value) = points.get(index) {
        if push_encoded(&mut output, *value, encoding) {
            index = index.saturating_add(1);
            continue;
        }
        let length = points
            .get(index..)
            .unwrap_or(&[])
            .iter()
            .take_while(|value| !push_encoded(&mut Vec::new(), **value, encoding))
            .count()
            .max(1);
        let end = index.saturating_add(length);
        for value in points.iter().take(end).skip(index) {
            if !recover_encoding(&mut output, *value, encoding, errors) {
                return Err(CodecError {
                    encoding: match encoding {
                        Encoding::Utf8Sig => "utf-8",
                        other => other.name(),
                    },
                    start: index,
                    end,
                    reason: match encoding {
                        Encoding::Ascii => "ordinal not in range(128)",
                        Encoding::Latin1 => "ordinal not in range(256)",
                        Encoding::Cp1252 => "character maps to <undefined>",
                        _ => "surrogates not allowed",
                    },
                });
            }
        }
        index = end;
    }
    Ok(output)
}

fn push_mark(output: &mut Vec<u8>, encoding: Encoding) {
    match encoding {
        Encoding::Utf8Sig => output.extend_from_slice(b"\xEF\xBB\xBF"),
        Encoding::Utf16(Order::Marked) => output.extend_from_slice(b"\xFF\xFE"),
        Encoding::Utf32(Order::Marked) => output.extend_from_slice(b"\xFF\xFE\0\0"),
        _ => {}
    }
}

/// Append `value`, or report that the encoding cannot represent it.
fn push_encoded(output: &mut Vec<u8>, value: u32, encoding: Encoding) -> bool {
    let single = match encoding {
        Encoding::Ascii => u8::try_from(value).ok().filter(u8::is_ascii),
        Encoding::Latin1 => u8::try_from(value).ok(),
        Encoding::Cp1252 => match u8::try_from(value) {
            Ok(byte) if !(0x80..0xA0).contains(&byte) => Some(byte),
            _ => CP1252
                .iter()
                .position(|mapped| *mapped != 0 && u32::from(*mapped) == value)
                .and_then(|index| u8::try_from(index).ok())
                .map(|index| index | 0x80),
        },
        _ => {
            let Some(character) = char::from_u32(value) else {
                return false;
            };
            match encoding {
                Encoding::Utf16(order) => {
                    for unit in character.encode_utf16(&mut [0; 2]) {
                        output.extend_from_slice(&if order == Order::Big {
                            unit.to_be_bytes()
                        } else {
                            unit.to_le_bytes()
                        });
                    }
                }
                Encoding::Utf32(order) => output.extend_from_slice(&if order == Order::Big {
                    value.to_be_bytes()
                } else {
                    value.to_le_bytes()
                }),
                _ => push_code_point(output, value),
            }
            return true;
        }
    };
    single.is_some_and(|byte| {
        output.push(byte);
        true
    })
}

fn recover_encoding(output: &mut Vec<u8>, value: u32, encoding: Encoding, errors: Errors) -> bool {
    let mut ascii = |text: &str| {
        for byte in text.bytes() {
            push_encoded(output, u32::from(byte), encoding);
        }
    };
    match errors {
        Errors::Ignore => {}
        Errors::Replace => ascii("?"),
        Errors::BackslashReplace => ascii(&match value {
            0..=0xFF => format!("\\x{value:02x}"),
            0x100..=0xFFFF => format!("\\u{value:04x}"),
            _ => format!("\\U{value:08x}"),
        }),
        Errors::XmlCharRefReplace => ascii(&format!("&#{value};")),
        Errors::SurrogateEscape if (0xDC80..=0xDCFF).contains(&value) => {
            let [_, _, _, byte] = value.to_be_bytes();
            output.push(byte);
        }
        Errors::SurrogatePass if is_surrogate(value) => match encoding {
            Encoding::Utf8 | Encoding::Utf8Sig => push_code_point(output, value),
            Encoding::Utf16(order) => {
                let unit = u16::try_from(value).unwrap_or(0xFFFD);
                output.extend_from_slice(&if order == Order::Big {
                    unit.to_be_bytes()
                } else {
                    unit.to_le_bytes()
                });
            }
            Encoding::Utf32(order) => output.extend_from_slice(&if order == Order::Big {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            }),
            _ => return false,
        },
        Errors::Strict | Errors::SurrogateEscape | Errors::SurrogatePass => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{CodecError, Encoding, Errors, Order, decode, encode, incomplete_tail};

    fn error(encoding: &'static str, start: usize, end: usize, reason: &'static str) -> CodecError {
        CodecError {
            encoding,
            start,
            end,
            reason,
        }
    }

    // Expected values come from CPython 3.12.
    #[test]
    fn reports_malformed_utf8_like_cpython() {
        for (bytes, start, end, reason) in [
            (&b"ab\xff"[..], 2, 3, "invalid start byte"),
            (b"\xe2\x82", 0, 2, "unexpected end of data"),
            (b"\xe2\x82A", 0, 2, "invalid continuation byte"),
            (b"\xed\xa0\x80", 0, 1, "invalid continuation byte"),
            (b"\xc0\x80", 0, 1, "invalid start byte"),
            (b"\xf0\x9f\x98", 0, 3, "unexpected end of data"),
        ] {
            assert_eq!(
                decode(bytes, Encoding::Utf8, Errors::Strict),
                Err(error("utf-8", start, end, reason))
            );
        }
        assert_eq!(
            decode(b"a\xe2\x82A\xff", Encoding::Utf8, Errors::Replace),
            Ok("a\u{fffd}A\u{fffd}".as_bytes().to_vec())
        );
    }

    #[test]
    fn surrogateescape_round_trips_every_byte() {
        let bytes: Vec<u8> = (0..=255).collect();
        let text = decode(&bytes, Encoding::Utf8, Errors::SurrogateEscape).expect("escape");
        assert_eq!(
            encode(&text, Encoding::Utf8, Errors::SurrogateEscape, false),
            Ok(bytes)
        );
        assert_eq!(
            encode(&text, Encoding::Utf8, Errors::Strict, false),
            Err(error("utf-8", 128, 256, "surrogates not allowed"))
        );
    }

    #[test]
    fn single_byte_and_wide_encodings_match_cpython() {
        assert_eq!(
            encode("é€".as_bytes(), Encoding::Cp1252, Errors::Strict, true),
            Ok(b"\xe9\x80".to_vec())
        );
        assert_eq!(
            encode("a€".as_bytes(), Encoding::Latin1, Errors::Strict, true),
            Err(error("latin-1", 1, 2, "ordinal not in range(256)"))
        );
        assert_eq!(
            encode(
                "a€".as_bytes(),
                Encoding::Ascii,
                Errors::BackslashReplace,
                true
            ),
            Ok(b"a\\u20ac".to_vec())
        );
        let marked = Encoding::Utf16(Order::Marked);
        assert_eq!(
            encode("a😀".as_bytes(), marked, Errors::Strict, true),
            Ok(b"\xff\xfea\0=\xd8\0\xde".to_vec())
        );
        assert_eq!(
            decode(b"\xfe\xff\0a\xd8=\xde\0", marked, Errors::Strict),
            Ok("a😀".as_bytes().to_vec())
        );
    }

    #[test]
    fn finds_incomplete_sequences_only_at_the_end() {
        for (bytes, tail) in [
            (&b"abc"[..], 0),
            (b"a\xe2", 1),
            (b"a\xe2\x82", 2),
            (b"\xe2\x82\xac", 0),
            (b"\xf0\x9f\x98", 3),
            (b"a\xff", 0),
            (b"\x80\x80", 0),
        ] {
            assert_eq!(incomplete_tail(bytes), tail, "{bytes:?}");
        }
    }
}
