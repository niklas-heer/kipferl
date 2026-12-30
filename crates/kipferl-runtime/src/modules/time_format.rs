//! `strftime` as glibc writes the C locale, and `strptime` as `CPython` reads it.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::rc::Rc;

use super::calendar_core::{
    days_before_month, from_iso_calendar, from_ordinal, is_leap, iso_calendar, to_ordinal, to_unix,
    weekday,
};
use super::regex_core::{self as regex, Mode};

const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// One civil time, ready to be written.
#[derive(Debug, Clone, Default)]
pub struct Moment {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    /// Monday is 0.
    pub weekday: i64,
    /// 1 to 366.
    pub day_of_year: i64,
    pub zone: String,
    /// Seconds east of UTC, for `%z`.
    pub offset: i64,
}

impl Moment {
    const fn ordinal(&self) -> i64 {
        to_ordinal(self.year, 1, 1).wrapping_add(self.day_of_year.wrapping_sub(1))
    }
}

pub fn abbreviation(name: &str) -> &str {
    name.get(..3).unwrap_or(name)
}

pub fn day_name(weekday: i64) -> &'static str {
    named(&DAYS, weekday)
}

pub fn month_name(month: i64) -> &'static str {
    named(&MONTHS, month.wrapping_sub(1))
}

fn named(names: &[&'static str], index: i64) -> &'static str {
    usize::try_from(index)
        .ok()
        .and_then(|index| names.get(index).copied())
        .unwrap_or("?")
}

/// The flags and width between `%` and the letter.
#[derive(Clone, Copy, Default)]
struct Style {
    pad: Option<char>,
    upper: bool,
    swap: bool,
    width: usize,
}

impl Style {
    fn number(self, out: &mut String, value: i64, width: usize, pad: char) {
        let pad = self.pad.unwrap_or(pad);
        let width = if self.width > 0 {
            self.width
        } else if pad == '-' {
            0
        } else {
            width
        };
        let digits = value.unsigned_abs().to_string();
        let sign = if value < 0 { "-" } else { "" };
        let missing = width.saturating_sub(digits.len().saturating_add(sign.len()));
        if pad == '_' {
            out.extend(std::iter::repeat_n(' ', missing));
            out.push_str(sign);
        } else {
            out.push_str(sign);
            if pad != '-' {
                out.extend(std::iter::repeat_n('0', missing));
            }
        }
        out.push_str(&digits);
    }

    fn text(self, out: &mut String, text: &str, swapped_is_lower: bool) {
        let missing = self.width.saturating_sub(text.chars().count());
        let fill = if self.pad == Some('0') { '0' } else { ' ' };
        out.extend(std::iter::repeat_n(fill, missing));
        if self.swap && swapped_is_lower {
            out.push_str(&text.to_lowercase());
        } else if self.upper || self.swap {
            out.push_str(&text.to_uppercase());
        } else {
            out.push_str(text);
        }
    }
}

pub fn strftime(format: &str, moment: &Moment) -> String {
    let mut out = String::with_capacity(format.len().saturating_mul(2));
    let mut rest = format;
    while let Some(start) = rest.find('%') {
        let (before, directive) = rest.split_at(start);
        out.push_str(before);
        let mut style = Style::default();
        let mut characters = directive.char_indices().skip(1).peekable();
        while let Some((_, flag)) = characters.next_if(|(_, flag)| "_-0^#".contains(*flag)) {
            match flag {
                '^' => style.upper = true,
                '#' => style.swap = true,
                _ => style.pad = Some(flag),
            }
        }
        while let Some((_, digit)) = characters.next_if(|(_, digit)| digit.is_ascii_digit()) {
            let digit = usize::try_from(digit.to_digit(10).unwrap_or(0)).unwrap_or(0);
            style.width = style
                .width
                .saturating_mul(10)
                .saturating_add(digit)
                .min(1024);
        }
        characters.next_if(|(_, modifier)| matches!(modifier, 'E' | 'O'));
        let Some((index, letter)) = characters.next() else {
            out.push_str(directive);
            return out;
        };
        let end = index.saturating_add(letter.len_utf8());
        let (whole, tail) = directive.split_at(end);
        rest = tail;
        if !write_directive(&mut out, letter, style, moment) {
            out.push_str(whole);
        }
    }
    out.push_str(rest);
    out
}

fn write_directive(out: &mut String, letter: char, style: Style, moment: &Moment) -> bool {
    let twelve = moment.hour.wrapping_add(11).rem_euclid(12).wrapping_add(1);
    let composite = |out: &mut String, format: &str| {
        style.text(out, &strftime(format, moment), false);
        true
    };
    match letter {
        'a' => style.text(out, abbreviation(day_name(moment.weekday)), false),
        'A' => style.text(out, day_name(moment.weekday), false),
        'b' | 'h' => style.text(out, abbreviation(month_name(moment.month)), false),
        'B' => style.text(out, month_name(moment.month), false),
        'c' => return composite(out, "%a %b %e %H:%M:%S %Y"),
        'C' => style.number(out, moment.year.div_euclid(100), 1, '0'),
        'd' => style.number(out, moment.day, 2, '0'),
        'D' | 'x' => return composite(out, "%m/%d/%y"),
        'e' => style.number(out, moment.day, 2, '_'),
        'F' => return composite(out, "%Y-%m-%d"),
        'g' | 'G' | 'V' => {
            let (year, week, _) = iso_calendar(moment.year, moment.ordinal());
            match letter {
                'g' => style.number(out, year.rem_euclid(100), 2, '0'),
                'G' => style.number(out, year, 1, '0'),
                _ => style.number(out, week, 2, '0'),
            }
        }
        'H' => style.number(out, moment.hour, 2, '0'),
        'I' => style.number(out, twelve, 2, '0'),
        'j' => style.number(out, moment.day_of_year, 3, '0'),
        'k' => style.number(out, moment.hour, 2, '_'),
        'l' => style.number(out, twelve, 2, '_'),
        'm' => style.number(out, moment.month, 2, '0'),
        'M' => style.number(out, moment.minute, 2, '0'),
        'n' => out.push('\n'),
        'p' => style.text(out, if moment.hour < 12 { "AM" } else { "PM" }, true),
        'P' => style.text(out, if moment.hour < 12 { "am" } else { "pm" }, false),
        'r' => return composite(out, "%I:%M:%S %p"),
        'R' => return composite(out, "%H:%M"),
        's' => {
            let seconds = moment
                .hour
                .wrapping_mul(3600)
                .wrapping_add(moment.minute.wrapping_mul(60))
                .wrapping_add(moment.second);
            let unix = to_unix(moment.ordinal(), seconds).wrapping_sub(moment.offset);
            style.number(out, unix, 1, '0');
        }
        'S' => style.number(out, moment.second, 2, '0'),
        't' => out.push('\t'),
        'T' | 'X' => return composite(out, "%H:%M:%S"),
        'u' => style.number(out, moment.weekday.wrapping_add(1), 1, '0'),
        'U' | 'W' => {
            let since = if letter == 'U' {
                moment.weekday.wrapping_add(1).rem_euclid(7)
            } else {
                moment.weekday
            };
            let week = moment
                .day_of_year
                .wrapping_add(6)
                .wrapping_sub(since)
                .div_euclid(7);
            style.number(out, week, 2, '0');
        }
        'w' => style.number(out, moment.weekday.wrapping_add(1).rem_euclid(7), 1, '0'),
        'y' => style.number(out, moment.year.rem_euclid(100), 2, '0'),
        'Y' => style.number(out, moment.year, 1, '0'),
        'z' => {
            let sign = if moment.offset < 0 { '-' } else { '+' };
            let minutes = moment.offset.unsigned_abs().div_euclid(60);
            let (hours, minutes) = (minutes.div_euclid(60), minutes.rem_euclid(60));
            let _ = write!(out, "{sign}{hours:02}{minutes:02}");
        }
        'Z' => style.text(out, &moment.zone, true),
        '%' => out.push('%'),
        _ => return false,
    }
    true
}

/// What `strptime` found.
#[derive(Debug, Default)]
pub struct Parsed {
    pub moment: Moment,
    pub microsecond: i64,
    /// The offset of `%z` in microseconds.
    pub offset: Option<i64>,
    pub zone: Option<String>,
    /// `tm_isdst`: -1 if unknown.
    pub is_daylight: i64,
}

pub enum ParseError {
    Value(String),
    /// The error and the regular expression made from the format.
    Regex(regex::Error, String),
}

fn group(directive: char, zones: &[String; 2]) -> Option<String> {
    let names = |directive: char, names: &mut dyn Iterator<Item = String>| {
        let mut names: Vec<String> = names.map(|name| regex_escape(&name)).collect();
        names.sort_by_key(|name| std::cmp::Reverse(name.chars().count()));
        format!("(?P<{directive}>{})", names.join("|"))
    };
    let pattern = match directive {
        'd' => r"(?P<d>3[0-1]|[1-2]\d|0[1-9]|[1-9]| [1-9])",
        'f' => r"(?P<f>[0-9]{1,6})",
        'H' => r"(?P<H>2[0-3]|[0-1]\d|\d)",
        'I' => r"(?P<I>1[0-2]|0[1-9]|[1-9]| [1-9])",
        'G' => r"(?P<G>\d\d\d\d)",
        'j' => r"(?P<j>36[0-6]|3[0-5]\d|[1-2]\d\d|0[1-9]\d|00[1-9]|[1-9]\d|0[1-9]|[1-9])",
        'm' => r"(?P<m>1[0-2]|0[1-9]|[1-9])",
        'M' => r"(?P<M>[0-5]\d|\d)",
        'S' => r"(?P<S>6[0-1]|[0-5]\d|\d)",
        'U' => r"(?P<U>5[0-3]|[0-4]\d|\d)",
        'W' => r"(?P<W>5[0-3]|[0-4]\d|\d)",
        'w' => "(?P<w>[0-6])",
        'u' => "(?P<u>[1-7])",
        'V' => r"(?P<V>5[0-3]|0[1-9]|[1-4]\d|\d)",
        'y' => r"(?P<y>\d\d)",
        'Y' => r"(?P<Y>\d\d\d\d)",
        'z' => r"(?P<z>[+-]\d\d:?[0-5]\d(:?[0-5]\d(\.\d{1,6})?)?|(?-i:Z))",
        '%' => "%",
        'A' => return Some(names('A', &mut DAYS.iter().map(ToString::to_string))),
        'a' => {
            let short = &mut DAYS.iter().map(|name| abbreviation(name).to_owned());
            return Some(names('a', short));
        }
        'B' => return Some(names('B', &mut MONTHS.iter().map(ToString::to_string))),
        'b' => {
            let short = &mut MONTHS.iter().map(|name| abbreviation(name).to_owned());
            return Some(names('b', short));
        }
        'p' => "(?P<p>am|pm)",
        'Z' => {
            let mut known = vec!["utc".to_owned(), "gmt".to_owned()];
            for zone in zones {
                let zone = zone.to_lowercase();
                if !known.contains(&zone) {
                    known.push(zone);
                }
            }
            return Some(names('Z', &mut known.into_iter()));
        }
        'X' => return pattern_of("%H:%M:%S", zones).ok(),
        'x' => return pattern_of("%m/%d/%y", zones).ok(),
        'c' => return pattern_of("%a %b %d %H:%M:%S %Y", zones).ok(),
        _ => return None,
    };
    Some(pattern.to_owned())
}

fn regex_escape(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars() {
        if !character.is_alphanumeric() && character != '_' {
            out.push('\\');
        }
        out.push(character);
    }
    out
}

/// The regular expression of a format, or the directive that is not known.
fn pattern_of(format: &str, zones: &[String; 2]) -> Result<String, String> {
    let mut out = String::new();
    let mut characters = format.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '%' => {
                match characters.next() {
                    None => out.push('%'),
                    Some('O') => match characters.next() {
                        Some(digit @ ('d' | 'm' | 'y' | 'H' | 'I' | 'M' | 'S')) => {
                            let _ = write!(out, r"(?P<{digit}>\d\d|\d| \d)");
                        }
                        Some('w') => out.push_str(r"(?P<w>\d)"),
                        Some(other) => return Err(format!("O{other}")),
                        None => return Err("O".to_owned()),
                    },
                    Some(directive) => match group(directive, zones) {
                        Some(pattern) => out.push_str(&pattern),
                        // CPython escapes these before it looks at directives.
                        None if is_special(directive) || is_space(directive) => {
                            return Err("%".to_owned());
                        }
                        None => return Err(directive.to_string()),
                    },
                }
            }
            '\'' => out.push_str("['\u{2bc}]"),
            special if is_special(special) => {
                out.push('\\');
                out.push(special);
            }
            space if is_space(space) => {
                while characters.next_if(|next| is_space(*next)).is_some() {}
                out.push_str(r"\s+");
            }
            other => out.push(other),
        }
    }
    Ok(out)
}

fn is_special(character: char) -> bool {
    r"\.^$*+?(){}[]|".contains(character)
}

fn is_space(character: char) -> bool {
    character.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&character)
}

struct Compiled {
    format: String,
    zones: [String; 2],
    program: Rc<regex::Program>,
}

thread_local! {
    /// Programs parse many lines with one format, so keep the last one.
    static LAST: RefCell<Option<Compiled>> = const { RefCell::new(None) };
}

fn program_of(format: &str, zones: &[String; 2]) -> Result<Rc<regex::Program>, ParseError> {
    let known = LAST.with_borrow(|last| {
        last.as_ref()
            .filter(|last| last.format == format && last.zones == *zones)
            .map(|last| Rc::clone(&last.program))
    });
    if let Some(program) = known {
        return Ok(program);
    }
    let pattern = pattern_of(format, zones).map_err(|directive| {
        ParseError::Value(format!(
            "'{directive}' is a bad directive in format '{format}'"
        ))
    })?;
    let letters = pattern.chars().map(u32::from).collect::<Vec<_>>();
    let program = regex::compile(&letters, true, regex::FLAG_IGNORECASE)
        .map(Rc::new)
        .map_err(|error| ParseError::Regex(error, pattern))?;
    LAST.set(Some(Compiled {
        format: format.to_owned(),
        zones: zones.clone(),
        program: Rc::clone(&program),
    }));
    Ok(program)
}

/// `quoted` formats a string like `repr()`.
pub fn strptime(
    text: &str,
    format: &str,
    zones: &[String; 2],
    quoted: impl Fn(&str) -> String,
) -> Result<Parsed, ParseError> {
    let program = program_of(format, zones)?;
    let characters: Vec<char> = text.chars().collect();
    let codes = text.chars().map(u32::from).collect::<Vec<_>>();
    let found = regex::find(&program, codes.as_slice(), 0, codes.len(), Mode::Match)
        .ok()
        .flatten()
        .ok_or_else(|| {
            ParseError::Value(format!(
                "time data {} does not match format {}",
                quoted(text),
                quoted(format)
            ))
        })?;
    let end = found.whole().1;
    if end != characters.len() {
        let rest: String = characters.iter().skip(end).collect();
        return Err(ParseError::Value(format!(
            "unconverted data remains: {rest}"
        )));
    }
    let mut fields = Fields::default();
    for (name, index) in &program.names {
        let span = found.spans.get(*index).copied().flatten();
        let Some((start, end)) = span else { continue };
        let value: String = characters
            .get(start..end)
            .unwrap_or_default()
            .iter()
            .collect();
        if let Some(directive) = name.chars().next() {
            fields.set(directive, value, zones)?;
        }
    }
    fields.finish()
}

#[derive(Default)]
struct Fields {
    parsed: Parsed,
    year: Option<i64>,
    iso_year: Option<i64>,
    month: Option<i64>,
    day: Option<i64>,
    twelve: Option<i64>,
    afternoon: Option<bool>,
    weekday: Option<i64>,
    day_of_year: Option<i64>,
    /// The week number and whether weeks start on Monday.
    week: Option<(i64, bool)>,
    iso_week: Option<i64>,
}

fn position(names: &[&str], value: &str, short: bool) -> Option<i64> {
    let index = names.iter().position(|name| {
        let name = if short { abbreviation(name) } else { name };
        name.eq_ignore_ascii_case(value)
    })?;
    i64::try_from(index).ok()
}

impl Fields {
    fn set(
        &mut self,
        directive: char,
        value: String,
        zones: &[String; 2],
    ) -> Result<(), ParseError> {
        let number = || {
            value.trim_start().chars().fold(0_i64, |total, digit| {
                let digit = regex::digit_value(digit).unwrap_or(0);
                total.wrapping_mul(10).wrapping_add(digit)
            })
        };
        let moment = &mut self.parsed.moment;
        match directive {
            'y' => {
                let year = number();
                self.year = Some(year.wrapping_add(if year <= 68 { 2000 } else { 1900 }));
            }
            'Y' => self.year = Some(number()),
            'G' => self.iso_year = Some(number()),
            'm' => self.month = Some(number()),
            'B' => self.month = position(&MONTHS, &value, false).map(|month| month.wrapping_add(1)),
            'b' => self.month = position(&MONTHS, &value, true).map(|month| month.wrapping_add(1)),
            'd' => self.day = Some(number()),
            'H' => {
                moment.hour = number();
                self.twelve = None;
            }
            'I' => self.twelve = Some(number()),
            'p' => self.afternoon = Some(value.eq_ignore_ascii_case("pm")),
            'M' => moment.minute = number(),
            'S' => moment.second = number(),
            'f' => self.parsed.microsecond = fraction(&value),
            'A' => self.weekday = position(&DAYS, &value, false),
            'a' => self.weekday = position(&DAYS, &value, true),
            'w' => self.weekday = Some(number().wrapping_add(6).rem_euclid(7)),
            'u' => self.weekday = Some(number().wrapping_sub(1)),
            'j' => self.day_of_year = Some(number()),
            'U' => self.week = Some((number(), false)),
            'W' => self.week = Some((number(), true)),
            'V' => self.iso_week = Some(number()),
            'z' => self.parsed.offset = Some(offset(&value)?),
            'Z' => {
                let lower = value.to_lowercase();
                let is_daylight = !["utc", "gmt"].contains(&lower.as_str());
                let [standard, daylight] = zones.each_ref().map(|zone| zone.to_lowercase());
                self.parsed.is_daylight = if !is_daylight || lower == standard {
                    0
                } else if lower == daylight {
                    1
                } else {
                    -1
                };
                self.parsed.zone = Some(value);
            }
            _ => {}
        }
        Ok(())
    }

    fn check(&self) -> Result<(), ParseError> {
        let message = if self.iso_year.is_some() {
            if self.day_of_year.is_some() {
                "Day of the year directive '%j' is not compatible with ISO year directive '%G'. \
                 Use '%Y' instead."
            } else if self.iso_week.is_none() || self.weekday.is_none() {
                "ISO year directive '%G' must be used with the ISO week directive '%V' and a \
                 weekday directive ('%A', '%a', '%w', or '%u')."
            } else {
                return Ok(());
            }
        } else if self.iso_week.is_none() {
            return Ok(());
        } else if self.year.is_none() || self.weekday.is_none() {
            "ISO week directive '%V' must be used with the ISO year directive '%G' and a weekday \
             directive ('%A', '%a', '%w', or '%u')."
        } else {
            "ISO week directive '%V' is incompatible with the year directive '%Y'. Use the ISO \
             year '%G' instead."
        };
        Err(ParseError::Value(message.to_owned()))
    }

    fn finish(mut self) -> Result<Parsed, ParseError> {
        self.check()?;
        if self.parsed.zone.is_none() {
            self.parsed.is_daylight = -1;
        }
        if let Some(hour) = self.twelve {
            self.parsed.moment.hour = match (hour, self.afternoon.unwrap_or(false)) {
                (12, false) => 0,
                (12, true) => 12,
                (hour, true) => hour.wrapping_add(12),
                (hour, false) => hour,
            };
        }
        let mut month = self.month.unwrap_or(1);
        let mut day = self.day.unwrap_or(1);
        // 29 February exists only in a leap year; 1900 is reported anyway.
        let leap_day = self.year.is_none() && month == 2 && day == 29;
        let mut year = self.year.unwrap_or(if leap_day { 1904 } else { 1900 });
        let mut day_of_year = self.day_of_year;
        if let (None, Some(weekday_wanted)) = (day_of_year, self.weekday) {
            if let Some((week, monday_first)) = self.week {
                let first = weekday(to_ordinal(year, 1, 1));
                let (first, wanted) = if monday_first {
                    (first, weekday_wanted)
                } else {
                    (
                        first.wrapping_add(1).rem_euclid(7),
                        weekday_wanted.wrapping_add(1).rem_euclid(7),
                    )
                };
                let found = if week == 0 {
                    1_i64.wrapping_add(wanted).wrapping_sub(first)
                } else {
                    let before = 7_i64.wrapping_sub(first).rem_euclid(7);
                    before
                        .wrapping_add(week.wrapping_sub(1).wrapping_mul(7))
                        .wrapping_add(wanted)
                        .wrapping_add(1)
                };
                day_of_year = Some(found);
            } else if let (Some(iso_year), Some(iso_week)) = (self.iso_year, self.iso_week) {
                let ordinal = from_iso_calendar(iso_year, iso_week, weekday_wanted.wrapping_add(1))
                    .map_err(ParseError::Value)?;
                (year, month, day) = from_ordinal(ordinal);
            }
            if let Some(found) = day_of_year
                && found <= 0
            {
                year = year.wrapping_sub(1);
                let days = if is_leap(year) { 366 } else { 365 };
                day_of_year = Some(found.wrapping_add(days));
            }
        }
        if let Some(day_of_year) = day_of_year {
            let ordinal = to_ordinal(year, 1, 1).wrapping_add(day_of_year.wrapping_sub(1));
            (year, month, day) = from_ordinal(ordinal);
        }
        if !(1..=9999).contains(&year) {
            return Err(ParseError::Value(format!("year {year} is out of range")));
        }
        if day > super::calendar_core::days_in_month(year, month) {
            return Err(ParseError::Value(
                "day is out of range for month".to_owned(),
            ));
        }
        let moment = &mut self.parsed.moment;
        moment.weekday = self
            .weekday
            .unwrap_or_else(|| weekday(to_ordinal(year, month, day)));
        moment.day_of_year = days_before_month(year, month).wrapping_add(day);
        moment.year = if leap_day { 1900 } else { year };
        moment.month = month;
        moment.day = day;
        Ok(self.parsed)
    }
}

/// Digits after the decimal point, in microseconds.
fn fraction(digits: &str) -> i64 {
    digits
        .chars()
        .chain(std::iter::repeat('0'))
        .take(6)
        .fold(0, |total: i64, digit| {
            let digit = i64::from(digit.to_digit(10).unwrap_or(0));
            total.wrapping_mul(10).wrapping_add(digit)
        })
}

/// The value of `%z` in microseconds.
fn offset(text: &str) -> Result<i64, ParseError> {
    if text == "Z" {
        return Ok(0);
    }
    let (sign, digits) = text.split_at_checked(1).unwrap_or(("+", ""));
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    // "+01:0203" and "+0102:03" match the pattern and fail later in CPython.
    if whole.get(2..3) == Some(":") {
        if whole.len() > 5 && whole.get(5..6) != Some(":") {
            return Err(ParseError::Value(format!(
                "Inconsistent use of : in {text}"
            )));
        }
    } else if let Some(seconds) = whole.get(4..6)
        && seconds.starts_with(':')
    {
        return Err(ParseError::Value(format!(
            "invalid literal for int() with base 10: '{seconds}'"
        )));
    }
    let mut total: i64 = 0;
    let plain: String = whole.chars().filter(char::is_ascii_digit).collect();
    for (start, scale) in [(0_usize, 3600), (2, 60), (4, 1)] {
        let end = start.saturating_add(2);
        let number: i64 = plain
            .get(start..end)
            .and_then(|digits| digits.parse().ok())
            .unwrap_or(0);
        total = total.wrapping_add(number.wrapping_mul(scale));
    }
    let total = total.wrapping_mul(1_000_000).wrapping_add(fraction(part));
    Ok(if sign == "-" {
        total.wrapping_neg()
    } else {
        total
    })
}
