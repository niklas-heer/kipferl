//! Time zone rules from `TZif` files and `TZ` strings.

use std::env;
use std::fs;
use std::path::Path;

use super::calendar_core::{
    days_before_month, days_before_year, days_in_month, is_leap, to_ordinal, weekday,
};

/// What a zone says about one moment. Offsets are in seconds east of UTC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Period {
    pub offset: i64,
    pub saving: i64,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct Zone {
    /// UTC times at which a new period starts.
    transitions: Vec<i64>,
    /// The index into `periods` for every transition.
    indexes: Vec<usize>,
    periods: Vec<Period>,
    /// The period before the first transition.
    first: usize,
    tail: Option<Rule>,
}

/// The rule of a `TZ` string such as `CET-1CEST,M3.5.0,M10.5.0/3`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    standard: Period,
    daylight: Option<(Period, Change, Change)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Change {
    day: Day,
    /// Seconds after midnight, local time; may lie outside of the day.
    time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Day {
    /// Month, week (5 is the last) and weekday (0 is Sunday).
    Week(i64, i64, i64),
    /// 1 to 365; 29 February is never counted.
    Julian(i64),
    /// 0 to 365, counting 29 February.
    Zero(i64),
}

impl Change {
    /// Seconds since 1970 in local time.
    fn local(self, year: i64) -> i64 {
        let day_of_year = match self.day {
            Day::Zero(day) => day,
            Day::Julian(day) => {
                let shift = i64::from(is_leap(year) && day >= 60);
                day.wrapping_sub(1).wrapping_add(shift)
            }
            Day::Week(month, week, wanted) => {
                let first = weekday(to_ordinal(year, month, 1)).wrapping_add(1);
                let mut day = wanted
                    .wrapping_sub(first)
                    .rem_euclid(7)
                    .wrapping_add(week.wrapping_sub(1).wrapping_mul(7));
                while day >= days_in_month(year, month) {
                    day = day.wrapping_sub(7);
                }
                days_before_month(year, month).wrapping_add(day)
            }
        };
        days_before_year(year)
            .wrapping_sub(719_162)
            .wrapping_add(day_of_year)
            .wrapping_mul(86_400)
            .wrapping_add(self.time)
    }
}

impl Rule {
    /// The period for a local time; `fold` picks the later of two readings.
    fn local(&self, year: i64, local: i64, fold: bool) -> &Period {
        let Some((daylight, start, end)) = &self.daylight else {
            return &self.standard;
        };
        let (start, end) = (start.local(year), end.local(year));
        let difference = daylight.offset.wrapping_sub(self.standard.offset);
        // With fold=0 a skipped time still belongs to the old period, and a
        // repeated time too; with fold=1 both belong to the new one.
        let (start, end) = if fold == (difference >= 0) {
            (start, end.wrapping_sub(difference))
        } else {
            (start.wrapping_add(difference), end)
        };
        let is_daylight = if start < end {
            (start..end).contains(&local)
        } else {
            !(end..start).contains(&local)
        };
        if is_daylight {
            daylight
        } else {
            &self.standard
        }
    }

    /// The period for a UTC time, and whether it is the second reading of an
    /// ambiguous local time.
    fn utc(&self, year: i64, seconds: i64) -> (&Period, bool) {
        let Some((daylight, start, end)) = &self.daylight else {
            return (&self.standard, false);
        };
        let start = start.local(year).wrapping_sub(self.standard.offset);
        let end = end.local(year).wrapping_sub(daylight.offset);
        let is_daylight = if start < end {
            (start..end).contains(&seconds)
        } else {
            !(end..start).contains(&seconds)
        };
        let difference = daylight.offset.wrapping_sub(self.standard.offset);
        let ambiguous = if difference > 0 { end } else { start };
        let since = seconds.wrapping_sub(ambiguous);
        let fold = (0..difference.wrapping_abs()).contains(&since);
        (
            if is_daylight {
                daylight
            } else {
                &self.standard
            },
            fold,
        )
    }
}

impl Zone {
    pub fn fixed(offset: i64, name: &str) -> Self {
        Self {
            periods: vec![Period {
                offset,
                saving: 0,
                name: name.to_owned(),
            }],
            ..Self::default()
        }
    }

    /// The zone of this process: `TZ`, then `/etc/localtime`, then UTC.
    pub fn local() -> Self {
        let named = env::var("TZ").ok();
        let zone = match named.as_deref() {
            Some("") => None,
            Some(name) => {
                let path = name.strip_prefix(':').unwrap_or(name);
                let path = Path::new("/usr/share/zoneinfo").join(path);
                fs::read(path)
                    .ok()
                    .and_then(|data| Self::parse(&data))
                    .or_else(|| Self::from_rule(name))
            }
            None => fs::read("/etc/localtime")
                .ok()
                .and_then(|data| Self::parse(&data)),
        };
        zone.unwrap_or_else(|| Self::fixed(0, "UTC"))
    }

    fn from_rule(text: &str) -> Option<Self> {
        Some(Self {
            tail: Some(Rule::parse(text)?),
            ..Self::default()
        })
    }

    pub fn is_fixed(&self) -> bool {
        self.transitions.is_empty()
            && self
                .tail
                .as_ref()
                .is_none_or(|rule| rule.daylight.is_none())
    }

    fn period(&self, transition: usize) -> Option<&Period> {
        let index = match transition.checked_sub(1) {
            None => self.first,
            Some(index) => *self.indexes.get(index)?,
        };
        self.periods.get(index)
    }

    /// The period for a UTC time, and the `fold` of the resulting local time.
    pub fn at_utc(&self, year: i64, seconds: i64) -> (Period, bool) {
        let after = self.transitions.partition_point(|start| *start <= seconds);
        if self.transitions.last().is_none_or(|last| *last < seconds)
            && let Some(rule) = &self.tail
        {
            let (period, mut fold) = rule.utc(year, seconds);
            // The last transition of the table can repeat times as well.
            if rule.daylight.is_none() {
                fold = self.repeats(after, seconds, period.offset);
            }
            return (period.clone(), fold);
        }
        let Some(period) = self.period(after) else {
            return (self.default_period(), false);
        };
        (period.clone(), self.repeats(after, seconds, period.offset))
    }

    fn repeats(&self, after: usize, seconds: i64, offset: i64) -> bool {
        let Some(index) = after.checked_sub(1) else {
            return false;
        };
        let (Some(start), Some(before)) = (self.transitions.get(index), self.period(index)) else {
            return false;
        };
        before.offset.wrapping_sub(offset) > seconds.wrapping_sub(*start)
    }

    /// The period for a local time, given as seconds since 1970.
    pub fn at_local(&self, year: i64, local: i64, fold: bool) -> Period {
        // A transition is reached in local time at its later reading for
        // fold=0 and at its earlier reading for fold=1.
        let reached = |index: usize, start: i64| {
            let before = self.period(index).map_or(0, |period| period.offset);
            let after = self
                .period(index.saturating_add(1))
                .map_or(0, |period| period.offset);
            let offset = if fold {
                before.min(after)
            } else {
                before.max(after)
            };
            start.wrapping_add(offset) <= local
        };
        let mut after = 0;
        let mut end = self.transitions.len();
        while after < end {
            let middle = after.midpoint(end);
            if self
                .transitions
                .get(middle)
                .is_some_and(|start| reached(middle, *start))
            {
                after = middle.saturating_add(1);
            } else {
                end = middle;
            }
        }
        if after == self.transitions.len()
            && let Some(rule) = &self.tail
        {
            return rule.local(year, local, fold).clone();
        }
        self.period(after)
            .cloned()
            .unwrap_or_else(|| self.default_period())
    }

    fn default_period(&self) -> Period {
        self.periods.first().cloned().unwrap_or_else(|| Period {
            offset: 0,
            saving: 0,
            name: "UTC".to_owned(),
        })
    }

    /// Parse a `TZif` file.
    pub fn parse(data: &[u8]) -> Option<Self> {
        let mut reader = Reader(data);
        let (version, counts) = reader.header()?;
        if version == 0 {
            return reader.body(&counts, false);
        }
        reader.take(counts.size(4)?)?;
        let (_, counts) = reader.header()?;
        let mut zone = reader.body(&counts, true)?;
        if reader.take(1)? == b"\n" {
            let rest = reader.0;
            let end = rest.iter().position(|&byte| byte == b'\n')?;
            let text = str::from_utf8(rest.get(..end)?).ok()?;
            if !text.is_empty() {
                zone.tail = Some(Rule::parse(text)?);
            }
        }
        Some(zone)
    }
}

struct Counts {
    utc: usize,
    standard: usize,
    leaps: usize,
    transitions: usize,
    types: usize,
    characters: usize,
}

impl Counts {
    fn size(&self, width: usize) -> Option<usize> {
        self.transitions
            .checked_mul(width.checked_add(1)?)?
            .checked_add(self.types.checked_mul(6)?)?
            .checked_add(self.characters)?
            .checked_add(self.leaps.checked_mul(width.checked_add(4)?)?)?
            .checked_add(self.standard)?
            .checked_add(self.utc)
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn number(&mut self, wide: bool) -> Option<i64> {
        if wide {
            Some(i64::from_be_bytes(self.take(8)?.try_into().ok()?))
        } else {
            Some(i64::from(i32::from_be_bytes(
                self.take(4)?.try_into().ok()?,
            )))
        }
    }

    fn header(&mut self) -> Option<(u8, Counts)> {
        if self.take(4)? != b"TZif" {
            return None;
        }
        let version = *self.take(16)?.first()?;
        let mut count = || usize::try_from(self.number(false)?).ok();
        let counts = Counts {
            utc: count()?,
            standard: count()?,
            leaps: count()?,
            transitions: count()?,
            types: count()?,
            characters: count()?,
        };
        Some((version, counts))
    }

    fn body(&mut self, counts: &Counts, wide: bool) -> Option<Zone> {
        let width = if wide { 8 } else { 4 };
        if counts.size(width)? > self.0.len() {
            return None;
        }
        let mut transitions = Vec::with_capacity(counts.transitions);
        for _ in 0..counts.transitions {
            transitions.push(self.number(wide)?);
        }
        let indexes: Vec<usize> = self
            .take(counts.transitions)?
            .iter()
            .map(|index| usize::from(*index))
            .collect();
        let mut types = Vec::with_capacity(counts.types);
        for _ in 0..counts.types {
            let offset = self.number(false)?;
            let [is_daylight, name] = *self.take(2)? else {
                return None;
            };
            types.push((offset, is_daylight != 0, usize::from(name)));
        }
        let names = self.take(counts.characters)?;
        self.take(counts.leaps.checked_mul(width.checked_add(4)?)?)?;
        self.take(counts.standard.checked_add(counts.utc)?)?;
        let savings = daylight_savings(&indexes, &types);
        let periods = types
            .iter()
            .zip(savings)
            .map(|(&(offset, _, name), saving)| {
                let text = names.get(name..)?;
                let end = text.iter().position(|&byte| byte == 0)?;
                Some(Period {
                    offset,
                    saving,
                    name: String::from_utf8_lossy(text.get(..end)?).into_owned(),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let first = types
            .iter()
            .position(|(_, is_daylight, _)| !is_daylight)
            .unwrap_or(0);
        Some(Zone {
            transitions,
            indexes,
            periods,
            first,
            tail: None,
        })
    }
}

/// How far each daylight period is ahead of standard time. The file does not
/// say, so compare with the neighbouring standard periods, like `CPython`.
fn daylight_savings(indexes: &[usize], types: &[(i64, bool, usize)]) -> Vec<i64> {
    let mut savings = vec![0; types.len()];
    let mut missing = types
        .iter()
        .filter(|(_, is_daylight, _)| *is_daylight)
        .count();
    let is_daylight = |index: usize| types.get(index).is_some_and(|period| period.1);
    let offset = |index: usize| types.get(index).map_or(0, |period| period.0);
    let known =
        |savings: &[i64], index: usize| savings.get(index).is_some_and(|saving| *saving != 0);
    for (position, pair) in indexes.windows(2).enumerate() {
        if missing == 0 {
            break;
        }
        let [before, index] = *pair else { continue };
        if !is_daylight(index) || known(&savings, index) {
            continue;
        }
        let mut saving = if is_daylight(before) {
            0
        } else {
            offset(index).wrapping_sub(offset(before))
        };
        if saving == 0
            && index < types.len().saturating_sub(1)
            && let Some(&after) = indexes.get(position.saturating_add(2))
        {
            if is_daylight(after) {
                continue;
            }
            saving = offset(index).wrapping_sub(offset(after));
        }
        if saving != 0
            && let Some(slot) = savings.get_mut(index)
        {
            *slot = saving;
            missing = missing.saturating_sub(1);
        }
    }
    if missing > 0 {
        for (saving, period) in savings.iter_mut().zip(types) {
            if period.1 && *saving == 0 {
                *saving = 3600;
            }
        }
    }
    savings
}

impl Rule {
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split(',');
        let mut zone = parts.next()?;
        let name = zone_name(&mut zone)?;
        let standard = Period {
            offset: signed_time(&mut zone, 24)?.wrapping_neg(),
            saving: 0,
            name,
        };
        if zone.is_empty() {
            return parts.next().is_none().then_some(Self {
                standard,
                daylight: None,
            });
        }
        let name = zone_name(&mut zone)?;
        let offset = if zone.is_empty() {
            standard.offset.wrapping_add(3600)
        } else {
            signed_time(&mut zone, 24)?.wrapping_neg()
        };
        let start = parts.next().unwrap_or("M3.2.0");
        let end = parts.next().unwrap_or("M11.1.0");
        if !zone.is_empty() || parts.next().is_some() {
            return None;
        }
        let daylight = Period {
            offset,
            saving: offset.wrapping_sub(standard.offset),
            name,
        };
        let daylight = Some((daylight, Change::parse(start)?, Change::parse(end)?));
        Some(Self { standard, daylight })
    }
}

impl Change {
    fn parse(text: &str) -> Option<Self> {
        let (day, mut time) = text.split_once('/').unwrap_or((text, "2"));
        let day = if let Some(rest) = day.strip_prefix('M') {
            let mut numbers = rest.split('.').map(|number| number.parse::<i64>().ok());
            let (month, week, weekday) = (numbers.next()??, numbers.next()??, numbers.next()??);
            if numbers.next().is_some()
                || !(1..=12).contains(&month)
                || !(1..=5).contains(&week)
                || !(0..=6).contains(&weekday)
            {
                return None;
            }
            Day::Week(month, week, weekday)
        } else if let Some(rest) = day.strip_prefix('J') {
            Day::Julian(rest.parse().ok().filter(|day| (1..=365).contains(day))?)
        } else {
            Day::Zero(day.parse().ok().filter(|day| (0..=365).contains(day))?)
        };
        let time_of_day = signed_time(&mut time, 167)?;
        time.is_empty().then_some(Self {
            day,
            time: time_of_day,
        })
    }
}

/// Read a name such as `CET` or `<+03>`.
fn zone_name(text: &mut &str) -> Option<String> {
    if let Some(rest) = text.strip_prefix('<') {
        let (name, rest) = rest.split_once('>')?;
        *text = rest;
        return Some(name.to_owned());
    }
    let end = text
        .find(|character: char| !character.is_ascii_alphabetic())
        .unwrap_or(text.len());
    let (name, rest) = text.split_at_checked(end)?;
    *text = rest;
    (name.len() >= 3).then(|| name.to_owned())
}

/// Read `[+-]hh[:mm[:ss]]` in seconds.
fn signed_time(text: &mut &str, most_hours: i64) -> Option<i64> {
    let (sign, rest) = match text.as_bytes().first()? {
        b'-' => (-1, text.get(1..)?),
        b'+' => (1, text.get(1..)?),
        _ => (1, *text),
    };
    *text = rest;
    let mut total: i64 = 0;
    for (index, scale) in [3600, 60, 1].into_iter().enumerate() {
        if index > 0 {
            let Some(rest) = text.strip_prefix(':') else {
                break;
            };
            *text = rest;
        }
        let end = text
            .find(|character: char| !character.is_ascii_digit())
            .unwrap_or(text.len());
        let (digits, rest) = text.split_at_checked(end)?;
        let number: i64 = digits.parse().ok()?;
        if number > if index == 0 { most_hours } else { 59 } {
            return None;
        }
        *text = rest;
        total = total.checked_add(number.checked_mul(scale)?)?;
    }
    Some(total.wrapping_mul(sign))
}
