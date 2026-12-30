//! `fromisoformat` for dates and times. The grammar and its order of checks
//! follow `Modules/_datetimemodule.c`, so the same odd inputs are accepted.

use super::calendar_core::{from_iso_calendar, from_ordinal};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Clock {
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub micro: i64,
}

/// Seconds and microseconds east of UTC.
pub type Offset = (i64, i64);

/// The text with a zero after its end, like a C string.
#[derive(Clone, Copy)]
struct Text<'a>(&'a [u8]);

impl Text<'_> {
    fn at(self, index: usize) -> u8 {
        self.0.get(index).copied().unwrap_or(0)
    }

    fn digits(self, start: usize, count: usize) -> Option<i64> {
        let mut total: i64 = 0;
        for index in start..start.saturating_add(count) {
            let digit = self.at(index);
            if !digit.is_ascii_digit() {
                return None;
            }
            total = total
                .wrapping_mul(10)
                .wrapping_add(i64::from(digit.wrapping_sub(b'0')));
        }
        Some(total)
    }
}

/// Parse the first `length` bytes as a date.
fn date_part(bytes: &[u8], length: usize) -> Option<(i64, i64, i64)> {
    let text = Text(bytes);
    let year = text.digits(0, 4)?;
    let separated = text.at(4) == b'-';
    let mut position = 4_usize.saturating_add(usize::from(separated));
    let skip_separator = |position: &mut usize| {
        if separated {
            let found = text.at(*position) == b'-';
            *position = position.saturating_add(1);
            return found;
        }
        true
    };
    if text.at(position) == b'W' {
        let week = text.digits(position.saturating_add(1), 2)?;
        position = position.saturating_add(3);
        let day = if position < length {
            if !skip_separator(&mut position) {
                return None;
            }
            text.digits(position, 1)?
        } else {
            1
        };
        return from_iso_calendar(year, week, day).ok().map(from_ordinal);
    }
    let month = text.digits(position, 2)?;
    position = position.saturating_add(2);
    if !skip_separator(&mut position) {
        return None;
    }
    Some((year, month, text.digits(position, 2)?))
}

pub fn date(text: &str) -> Option<(i64, i64, i64)> {
    matches!(text.len(), 7 | 8 | 10)
        .then(|| date_part(text.as_bytes(), text.len()))
        .flatten()
}

/// Parse up to `end`; the flag says whether something is left over.
fn clock(text: Text<'_>, start: usize, end: usize) -> Option<(Clock, bool)> {
    let mut found = Clock::default();
    let mut position = start;
    let mut separated = true;
    for index in 0..3 {
        let value = text.digits(position, 2)?;
        match index {
            0 => found.hour = value,
            1 => found.minute = value,
            _ => found.second = value,
        }
        let next = text.at(position.saturating_add(2));
        position = position.saturating_add(3);
        if index == 0 {
            separated = next == b':';
        }
        if position >= end {
            return Some((found, next != 0));
        }
        if separated && next == b':' {
            continue;
        }
        if next == b'.' || next == b',' {
            break;
        }
        if separated {
            return None;
        }
        position = position.saturating_sub(1);
    }
    let count = end.saturating_sub(position).min(6);
    found.micro = text.digits(position, count)?;
    for _ in count..6 {
        found.micro = found.micro.wrapping_mul(10);
    }
    position = position.saturating_add(count);
    while text.at(position).is_ascii_digit() {
        position = position.saturating_add(1);
    }
    Some((found, text.at(position) != 0))
}

fn time_part(bytes: &[u8]) -> Option<(Clock, Option<Offset>)> {
    let text = Text(bytes);
    let zone = bytes
        .iter()
        .position(|byte| matches!(byte, b'+' | b'-' | b'Z'))
        .unwrap_or(bytes.len());
    let (time, more) = clock(text, 0, zone)?;
    if zone == bytes.len() {
        return (!more).then_some((time, None));
    }
    let after = zone.saturating_add(1);
    if text.at(zone) == b'Z' {
        return (text.at(after) == 0).then_some((time, Some((0, 0))));
    }
    let (offset, more) = clock(text, after, bytes.len())?;
    if more {
        return None;
    }
    let sign = if text.at(zone) == b'-' { -1 } else { 1 };
    let seconds = offset
        .hour
        .wrapping_mul(3600)
        .wrapping_add(offset.minute.wrapping_mul(60))
        .wrapping_add(offset.second);
    let offset = (seconds.wrapping_mul(sign), offset.micro.wrapping_mul(sign));
    Some((time, Some(offset)))
}

pub fn time(text: &str) -> Option<(Clock, Option<Offset>)> {
    let bytes = text.as_bytes();
    time_part(bytes.strip_prefix(b"T").unwrap_or(bytes))
}

/// Where the date ends.
fn separator(text: Text<'_>, length: usize) -> Option<usize> {
    if length == 7 {
        return Some(7);
    }
    if text.at(4) == b'-' {
        if text.at(5) != b'W' {
            return Some(10);
        }
        if length > 8 && text.at(8) == b'-' {
            // YYYY-Www-D or YYYY-Www followed by a time.
            return match length {
                9 => None,
                _ if length > 10 && text.at(10).is_ascii_digit() => Some(8),
                _ => Some(10),
            };
        }
        return Some(8);
    }
    if text.at(4) != b'W' {
        return Some(8);
    }
    let mut end = 7;
    while end < length && text.at(end).is_ascii_digit() {
        end = end.saturating_add(1);
    }
    Some(match end {
        0..9 => end,
        _ if end.rem_euclid(2) == 0 => 7,
        _ => 8,
    })
}

pub type DateTime = ((i64, i64, i64), Clock, Option<Offset>);

pub fn datetime(text: &str) -> Option<DateTime> {
    let bytes = text.as_bytes();
    if text.chars().count() < 7 {
        return None;
    }
    let end = separator(Text(bytes), bytes.len())?;
    let date = date_part(bytes, end)?;
    if bytes.len() <= end {
        return Some((date, Clock::default(), None));
    }
    let width = text.get(end..)?.chars().next()?.len_utf8();
    let (time, offset) = time_part(bytes.get(end.saturating_add(width)..)?)?;
    Some((date, time, offset))
}
