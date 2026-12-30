//! `time`, over the clocks and the time zone rules of the C library.
use std::ffi::{CStr, c_int};
use std::mem::MaybeUninit;

use super::os::struct_sequence;
use super::os_error::raise_errno;
use super::py_api::{
    Args, Error, Kept, Obj, Py, PyResult, Raised, bind, callback, import, module, raise,
    run_python_asset, type_error, value_error,
};
use super::py_containers::new_text;
use super::regex_core::python_repr;
use super::signal;
use super::stream::last_error;
use super::time_format::{self, Moment, ParseError};
use crate::native::{Callback, NativeModule, NativeModuleKind, Value};

/// Not `Extend`: the engine's own `time.sleep` spins and ignores signals.
pub(super) const MODULE: NativeModule = NativeModule {
    name: c"time",
    kind: NativeModuleKind::Create,
    functions: &[],
    signatures: &[],
    int_constants: &[],
    type_aliases: &[],
    initializer: Some(initialize),
};

const NANOSECONDS: i64 = 1_000_000_000;

const FUNCTIONS: &[(&CStr, Callback)] = &[
    (c"sleep(seconds)", sleep),
    (c"localtime(seconds=None)", local_time),
    (c"gmtime(seconds=None)", utc_time),
    (c"mktime(t)", make_time),
    (c"_strftime(format, fields, zone, offset)", format_time),
    (
        c"strptime(string, format='%a %b %d %H:%M:%S %Y')",
        parse_time,
    ),
    (c"_checked(t)", checked),
    (c"_zones()", zones),
    (c"tzset()", reload_zone),
    (c"clock_gettime(clk_id)", clock_seconds),
    (c"clock_gettime_ns(clk_id)", clock_nanoseconds),
    (c"clock_getres(clk_id)", clock_resolution),
];

fn initialize(_: Value) {
    let Some(module) = module(c"time") else {
        return;
    };
    for (signature, function) in FUNCTIONS {
        bind(module, signature, *function);
    }
    let clocks: [(&CStr, Callback); 10] = [
        (c"time()", wall_seconds),
        (c"time_ns()", wall_nanoseconds),
        (c"monotonic()", steady_seconds),
        (c"monotonic_ns()", steady_nanoseconds),
        (c"perf_counter()", steady_seconds),
        (c"perf_counter_ns()", steady_nanoseconds),
        (c"process_time()", process_seconds),
        (c"process_time_ns()", process_nanoseconds),
        (c"thread_time()", thread_seconds),
        (c"thread_time_ns()", thread_nanoseconds),
    ];
    for (signature, function) in clocks {
        bind(module, signature, function);
    }
    for (name, clock) in [
        (c"CLOCK_REALTIME", libc::CLOCK_REALTIME),
        (c"CLOCK_MONOTONIC", libc::CLOCK_MONOTONIC),
        (c"CLOCK_MONOTONIC_RAW", libc::CLOCK_MONOTONIC_RAW),
        (c"CLOCK_PROCESS_CPUTIME_ID", libc::CLOCK_PROCESS_CPUTIME_ID),
        (c"CLOCK_THREAD_CPUTIME_ID", libc::CLOCK_THREAD_CPUTIME_ID),
    ] {
        // Storing a number in a module cannot fail.
        let _ = module.set_dict(name, &Py::Int(i64::from(clock)));
    }
    run_python_asset!(module, c"time.py", "python/time.py");
}

// ---------------------------------------------------------------------------
// Clocks
// ---------------------------------------------------------------------------

const fn total(time: &libc::timespec) -> i64 {
    time.tv_sec
        .saturating_mul(NANOSECONDS)
        .saturating_add(time.tv_nsec)
}

fn read_clock(clock: libc::clockid_t) -> PyResult<i64> {
    let mut time = MaybeUninit::<libc::timespec>::uninit();
    // SAFETY: success initializes `time`.
    unsafe {
        if libc::clock_gettime(clock, time.as_mut_ptr()) != 0 {
            return Err(raise_errno(last_error(), None, None));
        }
        Ok(total(&time.assume_init()))
    }
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "CPython rounds nanoseconds to the nearest float the same way."
)]
fn in_seconds(nanoseconds: i64) -> Py {
    Py::Float(nanoseconds as f64 / NANOSECONDS as f64)
}

macro_rules! clock {
    ($seconds:ident, $nanoseconds:ident, $clock:expr) => {
        callback!($seconds, |_| read_clock($clock).map(in_seconds));
        callback!($nanoseconds, |_| read_clock($clock).map(Py::Int));
    };
}

clock!(wall_seconds, wall_nanoseconds, libc::CLOCK_REALTIME);
clock!(steady_seconds, steady_nanoseconds, libc::CLOCK_MONOTONIC);
clock!(
    process_seconds,
    process_nanoseconds,
    libc::CLOCK_PROCESS_CPUTIME_ID
);
clock!(
    thread_seconds,
    thread_nanoseconds,
    libc::CLOCK_THREAD_CPUTIME_ID
);

fn clock_argument(arguments: &Args) -> PyResult<libc::clockid_t> {
    libc::clockid_t::try_from(arguments.get(0)?.index()?)
        .map_err(|_| raise_errno(libc::EINVAL, None, None))
}

callback!(clock_seconds, |arguments| read_clock(clock_argument(
    arguments
)?)
.map(in_seconds));

callback!(clock_nanoseconds, |arguments| read_clock(clock_argument(
    arguments
)?)
.map(Py::Int));

callback!(clock_resolution, |arguments| {
    let clock = clock_argument(arguments)?;
    let mut time = MaybeUninit::<libc::timespec>::uninit();
    // SAFETY: success initializes `time`.
    unsafe {
        if libc::clock_getres(clock, time.as_mut_ptr()) != 0 {
            return Err(raise_errno(last_error(), None, None));
        }
        Ok(in_seconds(total(&time.assume_init())))
    }
});

/// A number of seconds.
fn number(value: Obj) -> PyResult<f64> {
    if value.is_str() || value.is_bytes() || value.is_none() {
        return Err(type_error(&format!(
            "'{}' object cannot be interpreted as an integer",
            value.type_name()
        )));
    }
    value.float()
}

/// A length of time in nanoseconds. Rounds up, so that a sleep is never short.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "The range check comes first."
)]
fn length(value: Obj) -> PyResult<i64> {
    let seconds = number(value)?;
    if seconds.is_nan() {
        return Err(value_error("Invalid value NaN (not a number)"));
    }
    let nanoseconds = (seconds * 1e9).ceil();
    if nanoseconds >= 9.2e18 {
        return Err(raise(
            Error::Overflow,
            "timestamp too large to convert to C PyTime_t",
        ));
    }
    if nanoseconds < 0.0 {
        return Err(value_error("sleep length must be non-negative"));
    }
    Ok(nanoseconds as i64)
}

// A signal handler runs at once; the sleep then goes on for the time that is
// left, unless the handler raised.
callback!(sleep, |arguments| {
    let end = read_clock(libc::CLOCK_MONOTONIC)?.saturating_add(length(arguments.get(0)?)?);
    loop {
        let left = end
            .saturating_sub(read_clock(libc::CLOCK_MONOTONIC)?)
            .max(0);
        let request = libc::timespec {
            tv_sec: left.div_euclid(NANOSECONDS),
            tv_nsec: left.rem_euclid(NANOSECONDS),
        };
        // SAFETY: `request` is initialized, and the remainder is not wanted.
        let result = unsafe { libc::nanosleep(&raw const request, std::ptr::null_mut()) };
        signal::run_pending()?;
        if result == 0 {
            return Ok(Py::None);
        }
    }
});

// ---------------------------------------------------------------------------
// Calendar time
// ---------------------------------------------------------------------------

unsafe extern "C" {
    fn tzset();
}

callback!(reload_zone, |_| {
    // SAFETY: the interpreter is the only thread that reads the environment.
    unsafe { tzset() };
    import(c"time")?.attribute(c"_read_zones")?.call(&[])?;
    Ok(Py::None)
});

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "The range check comes first, so nothing is cut off."
)]
fn timestamp(value: Option<Obj>) -> PyResult<i64> {
    let Some(value) = value else {
        return Ok(read_clock(libc::CLOCK_REALTIME)?.div_euclid(NANOSECONDS));
    };
    if let Some(value) = value.value().integer() {
        return Ok(value);
    }
    let seconds = number(value)?.floor();
    if seconds.is_nan() {
        return Err(value_error("Invalid value NaN (not a number)"));
    }
    if !(-9.2e18..9.2e18).contains(&seconds) {
        return Err(raise(
            Error::Overflow,
            "timestamp out of range for platform time_t",
        ));
    }
    Ok(seconds as i64)
}

/// `time_t` has 64 bits on every supported platform. The `libc` name for it is
/// deprecated on musl.
type Convert = unsafe extern "C" fn(*const i64, *mut libc::tm) -> *mut libc::tm;

fn civil(convert: Convert, time: i64) -> PyResult<libc::tm> {
    let mut fields = MaybeUninit::<libc::tm>::uninit();
    // SAFETY: both pointers are valid, and success initializes `fields`.
    unsafe {
        if convert(&raw const time, fields.as_mut_ptr()).is_null() {
            return Err(raise_errno(last_error(), None, None));
        }
        Ok(fields.assume_init())
    }
}

fn zone_name(fields: &libc::tm) -> String {
    if fields.tm_zone.is_null() {
        return String::new();
    }
    // SAFETY: the C library points to a NUL-terminated name that it keeps.
    unsafe { CStr::from_ptr(fields.tm_zone) }
        .to_string_lossy()
        .into_owned()
}

fn result(values: [i64; 9], zone: Py, offset: Py) -> PyResult<Py> {
    const NAMES: [&CStr; 9] = [
        c"tm_year",
        c"tm_mon",
        c"tm_mday",
        c"tm_hour",
        c"tm_min",
        c"tm_sec",
        c"tm_wday",
        c"tm_yday",
        c"tm_isdst",
    ];
    let mut fields: Vec<_> = NAMES
        .into_iter()
        .zip(values)
        .map(|(name, value)| (name, Py::Int(value)))
        .collect();
    fields.push((c"tm_zone", zone));
    fields.push((c"tm_gmtoff", offset));
    let values = values.into_iter().map(Py::Int).collect();
    struct_sequence(c"time", c"struct_time", values, &fields)
}

fn civil_result(fields: &libc::tm) -> PyResult<Py> {
    let values = [
        i64::from(fields.tm_year).saturating_add(1900),
        i64::from(fields.tm_mon).saturating_add(1),
        fields.tm_mday.into(),
        fields.tm_hour.into(),
        fields.tm_min.into(),
        fields.tm_sec.into(),
        i64::from(fields.tm_wday).saturating_add(6).rem_euclid(7),
        i64::from(fields.tm_yday).saturating_add(1),
        fields.tm_isdst.into(),
    ];
    result(values, zone_name(fields).into(), Py::Int(fields.tm_gmtoff))
}

callback!(local_time, |arguments| {
    let time = timestamp(arguments.some(0))?;
    civil_result(&civil(libc::localtime_r, time)?)
});

callback!(utc_time, |arguments| {
    let time = timestamp(arguments.some(0))?;
    let mut fields = civil(libc::gmtime_r, time)?;
    // The name that `CPython` reports here, whichever C library is linked.
    let name = if cfg!(target_os = "linux") {
        c"GMT"
    } else {
        c"UTC"
    };
    fields.tm_zone = name.as_ptr().cast_mut();
    civil_result(&fields)
});

/// The nine numbers of a time tuple.
fn time_tuple(value: Obj, function: &str) -> PyResult<[i64; 9]> {
    let source = if value.sequence().is_some() {
        value
    } else {
        value.lookup(c"_kipferl_native")?.unwrap_or(value)
    };
    let source = Kept::new(source);
    let numbers = source
        .get()
        .map_items(|item| item.index())
        .ok_or_else(|| type_error("Tuple or struct_time argument required"))??;
    <[i64; 9]>::try_from(numbers)
        .map_err(|_| type_error(&format!("{function}(): illegal time tuple argument")))
}

callback!(make_time, |arguments| {
    let [year, month, day, hour, minute, second, _, _, is_daylight] =
        time_tuple(arguments.get(0)?, "mktime")?;
    let narrow = |value: i64| {
        c_int::try_from(value)
            .map_err(|_| raise(Error::Overflow, "Python int too large to convert to C int"))
    };
    // SAFETY: an all-zero `tm` is valid.
    let mut fields = unsafe { std::mem::zeroed::<libc::tm>() };
    fields.tm_year = narrow(year.saturating_sub(1900))?;
    fields.tm_mon = narrow(month.saturating_sub(1))?;
    fields.tm_mday = narrow(day)?;
    fields.tm_hour = narrow(hour)?;
    fields.tm_min = narrow(minute)?;
    fields.tm_sec = narrow(second)?;
    fields.tm_isdst = narrow(is_daylight)?;
    // -1 is also a valid time. Success always sets the day of the week.
    fields.tm_wday = -1;
    // SAFETY: `fields` is initialized and writable.
    let time = unsafe { libc::mktime(&raw mut fields) };
    if time == -1 && fields.tm_wday == -1 {
        return Err(raise(Error::Overflow, "mktime argument out of range"));
    }
    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "CPython returns the time as a float too."
    )]
    let time = time as f64;
    Ok(Py::Float(time))
});

// The fields of `t`, with an error for those that no calendar has.
callback!(checked, |arguments| {
    let [
        year,
        mut month,
        mut day,
        hour,
        minute,
        second,
        weekday,
        mut day_of_year,
        is_daylight,
    ] = time_tuple(arguments.get(0)?, "strftime")?;
    // Zero stands for "not known" in these.
    for field in [&mut month, &mut day, &mut day_of_year] {
        *field = if *field == 0 { 1 } else { *field };
    }
    for (value, range, name) in [
        (month, 1..=12, "month"),
        (day, 1..=31, "day of month"),
        (hour, 0..=23, "hour"),
        (minute, 0..=59, "minute"),
        (second, 0..=61, "seconds"),
        (weekday, -1..=i64::MAX, "day of week"),
        (day_of_year, 1..=366, "day of year"),
    ] {
        if !range.contains(&value) {
            return Err(value_error(&format!("{name} out of range")));
        }
    }
    let weekday = weekday.rem_euclid(7);
    Ok(Py::Tuple(
        [
            year,
            month,
            day,
            hour,
            minute,
            second,
            weekday,
            day_of_year,
            is_daylight,
        ]
        .map(Py::Int)
        .into(),
    ))
});

fn text(value: Obj, function: &str) -> PyResult<String> {
    value.string().ok_or_else(|| {
        type_error(&format!(
            "{function} must be str, not {}",
            value.type_name()
        ))
    })
}

callback!(format_time, |arguments| {
    let format = text(arguments.get(0)?, "strftime() argument 1")?;
    let [
        year,
        month,
        day,
        hour,
        minute,
        second,
        weekday,
        day_of_year,
        _,
    ] = time_tuple(arguments.get(1)?, "strftime")?;
    let moment = Moment {
        year,
        month,
        day,
        hour,
        minute,
        second,
        weekday,
        day_of_year,
        zone: arguments
            .some(2)
            .and_then(|zone| zone.string())
            .unwrap_or_default(),
        offset: arguments
            .some(3)
            .map(|offset| offset.index())
            .transpose()?
            .unwrap_or(0),
    };
    Ok(time_format::strftime(&format, &moment).into())
});

/// Offsets west of UTC and names of standard and daylight time this year.
fn zone_pair() -> PyResult<[(i64, String); 2]> {
    const YEAR: i64 = 31_557_600;
    let start = timestamp(None)?.div_euclid(YEAR).saturating_mul(YEAR);
    let read = |time| {
        civil(libc::localtime_r, time)
            .map(|fields| (fields.tm_gmtoff.saturating_neg(), zone_name(&fields)))
    };
    let (winter, summer) = (
        read(start)?,
        read(start.saturating_add(YEAR.div_euclid(2)))?,
    );
    // South of the equator, January has daylight time.
    Ok(if winter.0 < summer.0 {
        [summer, winter]
    } else {
        [winter, summer]
    })
}

callback!(zones, |_| {
    let [standard, daylight] = zone_pair()?;
    Ok(Py::Tuple(vec![
        Py::Int(standard.0),
        Py::Int(daylight.0),
        Py::Tuple(vec![standard.1.into(), daylight.1.into()]),
    ]))
});

fn parse_error(error: ParseError) -> Raised {
    match error {
        ParseError::Value(message) => value_error(&message),
        ParseError::Regex(error, pattern) => {
            match import(c"re").and_then(|_| new_text(pattern.into_bytes())) {
                Ok(pattern) => super::re::regex_error(error, Some(&pattern)),
                Err(raised) => raised,
            }
        }
    }
}

callback!(parse_time, |arguments| {
    let subject = text(arguments.get(0)?, "strptime() argument 0")?;
    let format = text(arguments.get(1)?, "strptime() argument 1")?;
    let names = zone_pair()?.map(|(_, name)| name);
    let parsed = time_format::strptime(&subject, &format, &names, |text| python_repr(text, false))
        .map_err(parse_error)?;
    let moment = &parsed.moment;
    result(
        [
            moment.year,
            moment.month,
            moment.day,
            moment.hour,
            moment.minute,
            moment.second,
            moment.weekday,
            moment.day_of_year,
            parsed.is_daylight,
        ],
        parsed.zone.map_or(Py::None, Py::from),
        parsed
            .offset
            .map_or(Py::None, |offset| Py::Int(offset.div_euclid(1_000_000))),
    )
});
