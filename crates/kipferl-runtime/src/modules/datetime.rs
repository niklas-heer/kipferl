//! Native helpers for `datetime` and `zoneinfo`. The classes are written in
//! Python; wide arithmetic, parsing, formatting and zone data live here.

use std::cell::RefCell;
use std::env;
use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

use super::calendar_core::{
    MAX_ORDINAL, days_before_month, days_in_month, from_iso_calendar, from_ordinal, iso_calendar,
    to_ordinal, to_unix, weekday,
};
use super::duration_core::{self as duration, MICROS_PER_DAY, MICROS_PER_SECOND, Number, Problem};
use super::iso_time::{self, Clock, Offset};
use super::py_api::{
    self, Args, Error, Obj, Py, PyResult, Raised, bind, callback, raise, type_error, value_error,
};
use super::regex_core::python_repr;
use super::time_format::{self, Moment, ParseError};
use super::zone_core::{Period, Zone};
use crate::native::{NativeModule, NativeModuleKind, Value};

pub(super) const NATIVE: NativeModule = NativeModule {
    name: c"_datetime",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

/// 1 January 1970, in days since the start of the calendar.
const EPOCH_ORDINAL: i64 = 719_163;
const SECONDS_PER_DAY: i64 = 86_400;

thread_local! {
    static ZONES: RefCell<Vec<Zone>> = const { RefCell::new(Vec::new()) };
    /// The zone of this process and the `TZ` it was made from.
    static LOCAL: RefCell<Option<(Option<String>, Zone)>> = const { RefCell::new(None) };
}

fn initialize(_: Value) {
    let Some(module) = py_api::module(c"_datetime") else {
        return;
    };
    bind(module, c"check_date(year, month, day)", check_date);
    bind(
        module,
        c"check_time(hour, minute, second, microsecond, fold)",
        check_time,
    );
    bind(module, c"civil(ordinal)", civil);
    bind(module, c"iso_week(year, ordinal)", iso_week);
    bind(module, c"from_iso_week(year, week, day)", from_iso_week);
    bind(module, c"day_of_year(year, month, day)", day_of_year);
    bind(module, c"total(parts)", total);
    bind(module, c"multiply(a, factor)", multiply);
    bind(module, c"divide(a, divisor)", divide);
    bind(module, c"floor(a, divisor)", floor);
    bind(module, c"ratio(a, b)", ratio);
    bind(module, c"shift(stamp, delta)", shift);
    bind(module, c"parse_date(text)", parse_date);
    bind(module, c"parse_time(text)", parse_time);
    bind(module, c"parse_datetime(text)", parse_datetime);
    bind(module, c"format_date(year, month, day)", format_date);
    bind(
        module,
        c"format_time(hour, minute, second, microsecond, timespec)",
        format_time,
    );
    bind(module, c"format_offset(offset, separator)", format_offset);
    bind(
        module,
        c"strftime(format, date, time, offset, name)",
        strftime,
    );
    bind(module, c"strptime(text, format)", strptime);
    bind(module, c"from_seconds(value, is_utc)", from_seconds);
    bind(module, c"now()", now);
    bind(module, c"at_local(zone, stamp, fold)", at_local);
    bind(module, c"at_utc(zone, stamp)", at_utc);
    bind(module, c"load_zone(data)", load_zone);
}

fn problem(problem: Problem) -> Raised {
    match problem {
        Problem::TooLarge => raise(Error::Overflow, "Python int too large to convert to C int"),
        Problem::Days(days) => raise(
            Error::Overflow,
            &format!("days={days}; must have magnitude <= 999999999"),
        ),
        Problem::Infinite => raise(Error::Overflow, "cannot convert float infinity to integer"),
        Problem::NotANumber => value_error("cannot convert float NaN to integer"),
        Problem::DivisionByZero => py_api::raise_named(
            c"ZeroDivisionError",
            &["integer division or modulo by zero".into()],
        ),
    }
}

/// Integer arguments from `first` on; `...` stands for a missing one.
fn integers<const N: usize>(args: &Args, names: [&str; N]) -> PyResult<[i64; N]> {
    let mut found = [0; N];
    for (index, (slot, name)) in found.iter_mut().zip(names).enumerate() {
        let value = args.get(index)?;
        if value.type_name() == "ellipsis" {
            let position = index.saturating_add(1);
            return Err(type_error(&format!(
                "function missing required argument '{name}' (pos {position})"
            )));
        }
        *slot = value.index()?;
    }
    Ok(found)
}

fn ints<const N: usize>(value: &Obj) -> PyResult<[i64; N]> {
    let items = value
        .sequence()
        .ok_or_else(|| type_error("a tuple of integers is required"))?;
    let mut found = [0; N];
    for (slot, item) in found.iter_mut().zip(items) {
        *slot = item.index()?;
    }
    Ok(found)
}

fn tuple<const N: usize>(values: [i64; N]) -> Py {
    Py::Tuple(values.into_iter().map(Py::Int).collect())
}

fn text(value: &Obj) -> PyResult<String> {
    value
        .str_bytes()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .ok_or_else(|| type_error("a string is required"))
}

fn verify_date(year: i64, month: i64, day: i64) -> PyResult<()> {
    let message = if !(1..=9999).contains(&year) {
        &format!("year {year} is out of range")
    } else if !(1..=12).contains(&month) {
        "month must be in 1..12"
    } else if !(1..=days_in_month(year, month)).contains(&day) {
        "day is out of range for month"
    } else {
        return Ok(());
    };
    Err(value_error(message))
}

callback!(
    /// The arguments as plain integers, and the ordinal of the day.
    check_date,
    |args| {
        let [year, month, day] = integers(args, ["year", "month", "day"])?;
        verify_date(year, month, day)?;
        Ok(tuple([year, month, day, to_ordinal(year, month, day)]))
    }
);

callback!(
    /// The arguments as plain integers, and the microsecond of the day.
    check_time,
    |args| {
        let [hour, minute, second, micro, fold] =
            integers(args, ["hour", "minute", "second", "microsecond", "fold"])?;
        let message = if !(0..24).contains(&hour) {
            "hour must be in 0..23"
        } else if !(0..60).contains(&minute) {
            "minute must be in 0..59"
        } else if !(0..60).contains(&second) {
            "second must be in 0..59"
        } else if !(0..1_000_000).contains(&micro) {
            "microsecond must be in 0..999999"
        } else if !(0..2).contains(&fold) {
            "fold must be either 0 or 1"
        } else {
            let clock = Clock {
                hour,
                minute,
                second,
                micro,
            };
            let micros = micros_of(&clock);
            return Ok(tuple([hour, minute, second, micro, fold, micros]));
        };
        Err(value_error(message))
    }
);

const fn micros_of(clock: &Clock) -> i64 {
    clock
        .hour
        .wrapping_mul(60)
        .wrapping_add(clock.minute)
        .wrapping_mul(60)
        .wrapping_add(clock.second)
        .wrapping_mul(1_000_000)
        .wrapping_add(clock.micro)
}

callback!(civil, |args| {
    let ordinal = args.get(0)?.index()?;
    if ordinal < 1 {
        return Err(value_error("ordinal must be >= 1"));
    }
    let date = from_ordinal(ordinal.min(1 << 40));
    if ordinal > MAX_ORDINAL {
        return Err(value_error(&format!("year {} is out of range", date.0)));
    }
    Ok(tuple(date.into()))
});

callback!(iso_week, |args| {
    let week = iso_calendar(args.get(0)?.index()?, args.get(1)?.index()?);
    Ok(tuple(week.into()))
});

callback!(from_iso_week, |args| {
    let [year, week, day] = integers(args, ["year", "week", "day"])?;
    let ordinal = from_iso_calendar(year, week, day).map_err(|message| value_error(&message))?;
    Ok(tuple(from_ordinal(ordinal).into()))
});

callback!(day_of_year, |args| {
    let [year, month, day] = integers(args, ["year", "month", "day"])?;
    Ok(Py::Int(days_before_month(year, month).wrapping_add(day)))
});

/// The parts of `timedelta()` in the order in which `CPython` adds them.
const PARTS: [(&str, i64); 7] = [
    ("microseconds", 1),
    ("milliseconds", 1_000),
    ("seconds", 1_000_000),
    ("minutes", 60_000_000),
    ("hours", 3_600_000_000),
    ("days", 86_400_000_000),
    ("weeks", 604_800_000_000),
];

fn number(value: &Obj) -> Option<Number> {
    let raw = value.value();
    raw.integer()
        .or_else(|| raw.boolean().map(i64::from))
        .map(Number::Int)
        .or_else(|| {
            value
                .is(kipferl_pocketpy_sys::py_PredefinedType_tp_float)
                .then(|| value.float().ok().map(Number::Float))
                .flatten()
        })
}

fn delta(micros: i128) -> PyResult<Py> {
    Ok(tuple(duration::split(micros).map_err(problem)?.into()))
}

callback!(total, |args| {
    let values = args.get(0)?.sequence().unwrap_or_default();
    let mut sum = duration::Sum::default();
    for (value, (name, factor)) in values.iter().zip(PARTS) {
        let Some(value) = number(value) else {
            return Err(type_error(&format!(
                "unsupported type for timedelta {name} component: {}",
                full_type_name(value)
            )));
        };
        sum.add(value, factor).map_err(problem)?;
    }
    delta(sum.finish())
});

/// The class name with its module, as `tp_name` of a `CPython` type.
fn full_type_name(value: &Obj) -> String {
    let name = value.type_name();
    match name.as_str() {
        "timedelta" | "date" | "datetime" | "time" | "timezone" => format!("datetime.{name}"),
        _ => name,
    }
}

/// The microseconds of a `(days, seconds, microseconds)` tuple.
fn micros(value: &Obj) -> PyResult<i128> {
    let [days, seconds, micros] = ints::<3>(value)?.map(i128::from);
    Ok(days
        .wrapping_mul(MICROS_PER_DAY)
        .wrapping_add(seconds.wrapping_mul(MICROS_PER_SECOND))
        .wrapping_add(micros))
}

fn operand(value: &Obj) -> PyResult<Number> {
    number(value).ok_or_else(|| type_error("a number is required"))
}

/// A finite number; the error names the conversion that `CPython` tries.
fn factor(value: &Obj) -> PyResult<Number> {
    match operand(value)? {
        Number::Float(value) if value.is_nan() => {
            Err(value_error("cannot convert NaN to integer ratio"))
        }
        Number::Float(value) if value.is_infinite() => Err(raise(
            Error::Overflow,
            "cannot convert Infinity to integer ratio",
        )),
        number => Ok(number),
    }
}

callback!(multiply, |args| {
    let factor = factor(&args.get(1)?)?;
    delta(duration::multiply(micros(&args.get(0)?)?, factor).map_err(problem)?)
});

callback!(divide, |args| {
    let divisor = factor(&args.get(1)?)?;
    delta(duration::divide(micros(&args.get(0)?)?, divisor).map_err(problem)?)
});

callback!(
    /// Floor division: the quotient for a delta, or the delta for a number,
    /// and the remainder as a delta.
    floor,
    |args| {
        let dividend = micros(&args.get(0)?)?;
        let divisor = args.get(1)?;
        if let Some(Number::Int(divisor)) = number(&divisor) {
            let (quotient, _) =
                duration::divide_floor(dividend, i128::from(divisor)).map_err(problem)?;
            return delta(quotient);
        }
        let (quotient, rest) =
            duration::divide_floor(dividend, micros(&divisor)?).map_err(problem)?;
        let quotient = i64::try_from(quotient)
            .map_err(|_| raise(Error::Overflow, "the quotient does not fit in 64 bits"))?;
        Ok(Py::Tuple(vec![Py::Int(quotient), delta(rest)?]))
    }
);

callback!(ratio, |args| {
    let divisor = args.get(1)?;
    let divisor = match number(&divisor) {
        Some(Number::Int(divisor)) => i128::from(divisor),
        _ => micros(&divisor)?,
    };
    duration::ratio(micros(&args.get(0)?)?, divisor)
        .map(Py::Float)
        .map_err(|_| py_api::raise_named(c"ZeroDivisionError", &["division by zero".into()]))
});

/// A stamp counts microseconds since the start of year 1.
fn fields(stamp: i64) -> [i64; 7] {
    let micros = i64::try_from(MICROS_PER_DAY).unwrap_or(i64::MAX);
    let days = stamp.div_euclid(micros);
    let rest = stamp.rem_euclid(micros);
    let (year, month, day) = from_ordinal(days.wrapping_add(1));
    let seconds = rest.div_euclid(1_000_000);
    [
        year,
        month,
        day,
        seconds.div_euclid(3600),
        seconds.div_euclid(60).rem_euclid(60),
        seconds.rem_euclid(60),
        rest.rem_euclid(1_000_000),
    ]
}

callback!(
    /// The fields of a date and time after adding a delta.
    shift,
    |args| {
        let stamp = i128::from(args.get(0)?.index()?);
        let stamp = stamp.wrapping_add(micros(&args.get(1)?)?);
        let days = stamp.div_euclid(MICROS_PER_DAY);
        match i64::try_from(stamp) {
            Ok(stamp) if (0..i128::from(MAX_ORDINAL)).contains(&days) => Ok(tuple(fields(stamp))),
            _ => Err(raise(Error::Overflow, "date value out of range")),
        }
    }
);

fn offset_object(offset: Option<Offset>) -> Py {
    offset.map_or(Py::None, |offset| tuple(offset.into()))
}

fn clock_items(clock: &Clock) -> [Py; 4] {
    [clock.hour, clock.minute, clock.second, clock.micro].map(Py::Int)
}

callback!(parse_date, |args| {
    let found = iso_time::date(&text(&args.get(0)?)?);
    Ok(found.map_or(Py::None, |date| tuple(date.into())))
});

callback!(parse_time, |args| {
    let found = iso_time::time(&text(&args.get(0)?)?);
    Ok(found.map_or(Py::None, |(clock, offset)| {
        let mut items = Vec::from(clock_items(&clock));
        items.push(offset_object(offset));
        Py::Tuple(items)
    }))
});

callback!(parse_datetime, |args| {
    let found = iso_time::datetime(&text(&args.get(0)?)?);
    Ok(found.map_or(Py::None, |(date, clock, offset)| {
        let date: [i64; 3] = date.into();
        let mut items = Vec::from(date.map(Py::Int));
        items.extend(clock_items(&clock));
        items.push(offset_object(offset));
        Py::Tuple(items)
    }))
});

callback!(format_date, |args| {
    let [year, month, day] = integers(args, ["year", "month", "day"])?;
    Ok(format!("{year:04}-{month:02}-{day:02}").into())
});

callback!(format_time, |args| {
    let [hour, minute, second, micro] =
        integers(args, ["hour", "minute", "second", "microsecond"])?;
    let timespec = args.get(4)?.string();
    let (hours, minutes) = (format!("{hour:02}"), format!("{hour:02}:{minute:02}"));
    let seconds = format!("{minutes}:{second:02}");
    Ok(match timespec.as_deref() {
        Some("auto") if micro == 0 => seconds,
        Some("auto" | "microseconds") => format!("{seconds}.{micro:06}"),
        Some("milliseconds") => format!("{seconds}.{:03}", micro.div_euclid(1000)),
        Some("seconds") => seconds,
        Some("minutes") => minutes,
        Some("hours") => hours,
        _ => return Err(value_error("Unknown timespec value")),
    }
    .into())
});

/// `+HH:MM[:SS[.ffffff]]`
fn offset_text(micros: i128, separator: &str) -> String {
    let sign = if micros < 0 { '-' } else { '+' };
    let size = micros.unsigned_abs();
    let (seconds, micros) = (size.div_euclid(1_000_000), size.rem_euclid(1_000_000));
    let (minutes, second) = (seconds.div_euclid(60), seconds.rem_euclid(60));
    let (hour, minute) = (minutes.div_euclid(60), minutes.rem_euclid(60));
    let mut out = format!("{sign}{hour:02}{separator}{minute:02}");
    if second != 0 || micros != 0 {
        out = format!("{out}{separator}{second:02}");
    }
    if micros != 0 {
        out = format!("{out}.{micros:06}");
    }
    out
}

callback!(format_offset, |args| {
    let separator = text(&args.get(1)?)?;
    Ok(offset_text(micros(&args.get(0)?)?, &separator).into())
});

callback!(strftime, |args| {
    let format = text(&args.get(0)?)?;
    let [year, month, day] = ints(&args.get(1)?)?;
    let [hour, minute, second, micro] = ints(&args.get(2)?)?;
    let offset = args.some(3).map(|value| micros(&value)).transpose()?;
    let name = args.some(4).map(|value| text(&value)).transpose()?;
    let ordinal = to_ordinal(year, month, day);
    let moment = Moment {
        year,
        month,
        day,
        hour,
        minute,
        second,
        weekday: weekday(ordinal),
        day_of_year: days_before_month(year, month).wrapping_add(day),
        zone: String::new(),
        offset: with_local(|zone| {
            let seconds = to_unix(ordinal, hour.wrapping_mul(3600));
            zone.at_local(year, seconds, false).offset
        }),
    };
    let offset = |separator: &str| {
        offset
            .map(|offset| offset_text(offset, separator))
            .unwrap_or_default()
    };
    let mut ready = String::with_capacity(format.len());
    let mut rest = format.as_str();
    while let Some((before, after)) = rest.split_once('%') {
        ready.push_str(before);
        let skipped = if after.starts_with('f') {
            let _ = write!(ready, "{micro:06}");
            1
        } else if after.starts_with('z') {
            ready.push_str(&offset(""));
            1
        } else if after.starts_with(":z") {
            ready.push_str(&offset(":"));
            2
        } else if after.starts_with('Z') {
            ready.push_str(&name.as_deref().unwrap_or_default().replace('%', "%%"));
            1
        } else {
            ready.push('%');
            let width = after.chars().next().map_or(0, char::len_utf8);
            ready.push_str(after.get(..width).unwrap_or_default());
            width
        };
        rest = after.get(skipped..).unwrap_or_default();
    }
    ready.push_str(rest);
    Ok(time_format::strftime(&ready, &moment).into())
});

fn with_local<T>(read: impl FnOnce(&Zone) -> T) -> T {
    let name = env::var("TZ").ok();
    LOCAL.with_borrow_mut(|local| {
        let known = local.take().filter(|(known, _)| *known == name);
        let (_, zone) = local.insert(known.unwrap_or_else(|| (name, Zone::local())));
        read(zone)
    })
}

/// The names of standard and daylight time this year, as `time.tzname`.
fn local_names() -> [String; 2] {
    const YEAR: i64 = 31_557_600;
    let start = seconds_now().div_euclid(YEAR).wrapping_mul(YEAR);
    let year = 1970_i64.wrapping_add(start.div_euclid(YEAR));
    with_local(|zone| {
        let [winter, summer] =
            [start, start.wrapping_add(YEAR.div_euclid(2))].map(|time| zone.at_utc(year, time).0);
        if winter.offset <= summer.offset {
            [winter.name, summer.name]
        } else {
            [summer.name, winter.name]
        }
    })
}

fn micros_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_micros()).ok())
        .unwrap_or(0)
}

fn seconds_now() -> i64 {
    micros_now().div_euclid(1_000_000)
}

callback!(strptime, |args| {
    let (subject, format) = (text(&args.get(0)?)?, text(&args.get(1)?)?);
    let quoted = |text: &str| python_repr(text, false);
    let parsed =
        time_format::strptime(&subject, &format, &local_names(), quoted).map_err(|error| {
            match error {
                ParseError::Value(message) => value_error(&message),
                ParseError::Regex(error, pattern) => match py_api::import(c"re")
                    .and_then(|_| super::py_containers::new_text(pattern.into_bytes()))
                {
                    Ok(pattern) => super::re::regex_error(error, Some(&pattern)),
                    Err(raised) => raised,
                },
            }
        })?;
    let moment = &parsed.moment;
    let mut items: Vec<Py> = [
        moment.year,
        moment.month,
        moment.day,
        moment.hour,
        moment.minute,
        moment.second,
        parsed.microsecond,
    ]
    .map(Py::Int)
    .into();
    items.push(parsed.offset.map_or(Py::None, Py::Int));
    items.push(parsed.zone.map_or(Py::None, Py::from));
    Ok(Py::Tuple(items))
});

/// Read a zone: a number from `load_zone`, or `None` for local time.
fn with_zone<T>(zone: Option<Obj>, read: impl FnOnce(&Zone) -> T) -> PyResult<T> {
    let Some(index) = zone else {
        return Ok(with_local(read));
    };
    let index = usize::try_from(index.index()?).unwrap_or(usize::MAX);
    ZONES
        .with_borrow(|zones| zones.get(index).map(read))
        .ok_or_else(|| value_error("unknown time zone"))
}

fn period_object(period: Period, extra: Vec<Py>) -> Py {
    let mut items = vec![
        Py::Int(period.offset),
        Py::Int(period.saving),
        period.name.into(),
    ];
    items.extend(extra);
    Py::Tuple(items)
}

/// The civil fields and `fold` of a UTC time in microseconds since 1970.
fn civil_time(is_utc: bool, seconds: i64, micros: i64) -> PyResult<Py> {
    // The year can be off by one near New Year, which no rule changes at.
    let days = seconds.div_euclid(SECONDS_PER_DAY);
    let (year, _, _) = from_ordinal(days.saturating_add(EPOCH_ORDINAL));
    if !(0..=10_000).contains(&year) {
        return Err(value_error(&format!("year {year} is out of range")));
    }
    let (offset, fold) = if is_utc {
        (0, false)
    } else {
        let (period, fold) = with_local(|zone| zone.at_utc(year, seconds));
        (period.offset, fold)
    };
    let local = seconds.wrapping_add(offset);
    let stamp = local
        .wrapping_add(EPOCH_ORDINAL.wrapping_sub(1).wrapping_mul(SECONDS_PER_DAY))
        .wrapping_mul(1_000_000)
        .wrapping_add(micros);
    let fields = fields(stamp);
    let year = from_ordinal(stamp.div_euclid(86_400_000_000).wrapping_add(1)).0;
    if !(1..=9999).contains(&year) {
        return Err(value_error(&format!("year {year} is out of range")));
    }
    let mut items: Vec<Py> = fields.map(Py::Int).into();
    items.push(Py::Int(i64::from(fold)));
    Ok(Py::Tuple(items))
}

callback!(
    /// The civil time of a time stamp in UTC or in local time.
    from_seconds,
    |args| {
        let value = args.get(0)?;
        let (seconds, micros) = match number(&value) {
            Some(Number::Int(seconds)) => (seconds, 0),
            Some(Number::Float(value)) => {
                duration::split_seconds(value).map_err(|error| match error {
                    Problem::NotANumber => value_error("Invalid value NaN (not a number)"),
                    _ => raise(
                        Error::Overflow,
                        "timestamp out of range for platform time_t",
                    ),
                })?
            }
            None => (value.index()?, 0),
        };
        civil_time(args.get(1)?.truthy()?, seconds, micros)
    }
);

callback!(
    /// Seconds and microseconds since 1970.
    now,
    |_| {
        let micros = micros_now();
        Ok(tuple([
            micros.div_euclid(1_000_000),
            micros.rem_euclid(1_000_000),
        ]))
    }
);

/// Seconds since 1970 of a stamp, and its year.
fn unix_of(stamp: &Obj) -> PyResult<(i64, i64)> {
    let seconds = stamp.index()?.div_euclid(1_000_000);
    let days = seconds.div_euclid(SECONDS_PER_DAY);
    let (year, _, _) = from_ordinal(days.wrapping_add(1));
    let epoch = EPOCH_ORDINAL.wrapping_sub(1).wrapping_mul(SECONDS_PER_DAY);
    Ok((seconds.wrapping_sub(epoch), year))
}

callback!(
    /// Offset, daylight saving and name for a local time.
    at_local,
    |args| {
        let (seconds, year) = unix_of(&args.get(1)?)?;
        let fold = args.get(2)?.truthy()?;
        let period = with_zone(args.some(0), |zone| zone.at_local(year, seconds, fold))?;
        Ok(period_object(period, Vec::new()))
    }
);

callback!(
    /// Offset, daylight saving, name and `fold` for a UTC time.
    at_utc,
    |args| {
        let (seconds, year) = unix_of(&args.get(1)?)?;
        let (period, fold) = with_zone(args.some(0), |zone| zone.at_utc(year, seconds))?;
        Ok(period_object(period, vec![Py::Bool(fold)]))
    }
);

callback!(
    /// Read a `TZif` file and return its number and whether its offset can
    /// ever change.
    load_zone,
    |args| {
        let data = args.get(0)?.bytes_like()?;
        let Some(zone) = Zone::parse(&data) else {
            let message = if data.starts_with(b"TZif") {
                "Invalid TZif file"
            } else {
                "Invalid TZif file: magic not found"
            };
            return Err(value_error(message));
        };
        let fixed = zone.is_fixed();
        let index = ZONES.with_borrow_mut(|zones| {
            zones.push(zone);
            zones.len().saturating_sub(1)
        });
        let index = i64::try_from(index).map_err(|_| value_error("too many time zones"))?;
        Ok(Py::Tuple(vec![Py::Int(index), Py::Bool(fixed)]))
    }
);
