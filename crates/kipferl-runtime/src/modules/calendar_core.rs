//! Calendar arithmetic in the proleptic Gregorian calendar, as in `CPython`'s
//! `datetime`: day 1 is 1 January of year 1.

pub const MAX_ORDINAL: i64 = 3_652_059;

pub const fn is_leap(year: i64) -> bool {
    year.rem_euclid(4) == 0 && (year.rem_euclid(100) != 0 || year.rem_euclid(400) == 0)
}

pub const fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days before 1 January of `year`.
pub const fn days_before_year(year: i64) -> i64 {
    let past = year.wrapping_sub(1);
    past.wrapping_mul(365)
        .wrapping_add(past.div_euclid(4))
        .wrapping_sub(past.div_euclid(100))
        .wrapping_add(past.div_euclid(400))
}

/// Days of `year` before the first of `month`.
pub const fn days_before_month(year: i64, month: i64) -> i64 {
    let before: i64 = match month {
        1 => 0,
        2 => 31,
        3 => 59,
        4 => 90,
        5 => 120,
        6 => 151,
        7 => 181,
        8 => 212,
        9 => 243,
        10 => 273,
        11 => 304,
        _ => 334,
    };
    if month > 2 && is_leap(year) {
        before.wrapping_add(1)
    } else {
        before
    }
}

pub const fn to_ordinal(year: i64, month: i64, day: i64) -> i64 {
    days_before_year(year)
        .wrapping_add(days_before_month(year, month))
        .wrapping_add(day)
}

/// Year, month and day of an ordinal.
pub const fn from_ordinal(ordinal: i64) -> (i64, i64, i64) {
    let days = ordinal.wrapping_sub(1);
    // The mean year is 146097 / 400 days long, so this is at most one too high.
    let mut year = days.wrapping_mul(400).div_euclid(146_097).wrapping_add(1);
    if days_before_year(year.wrapping_add(1)) <= days {
        year = year.wrapping_add(1);
    }
    if days_before_year(year) > days {
        year = year.wrapping_sub(1);
    }
    let of_year = days.wrapping_sub(days_before_year(year));
    let mut month = 12;
    while days_before_month(year, month) > of_year {
        month = month.wrapping_sub(1);
    }
    let day = of_year
        .wrapping_sub(days_before_month(year, month))
        .wrapping_add(1);
    (year, month, day)
}

/// Monday is 0.
pub const fn weekday(ordinal: i64) -> i64 {
    ordinal.wrapping_add(6).rem_euclid(7)
}

/// Ordinal of the Monday that starts ISO week 1 of `year`.
pub const fn iso_week1_monday(year: i64) -> i64 {
    let first = to_ordinal(year, 1, 1);
    let weekday = weekday(first);
    let monday = first.wrapping_sub(weekday);
    if weekday > 3 {
        monday.wrapping_add(7)
    } else {
        monday
    }
}

/// ISO year, week and weekday, where Monday is 1.
pub const fn iso_calendar(year: i64, ordinal: i64) -> (i64, i64, i64) {
    let mut iso_year = year;
    let mut start = iso_week1_monday(year);
    if ordinal < start {
        iso_year = year.wrapping_sub(1);
        start = iso_week1_monday(iso_year);
    } else if ordinal >= iso_week1_monday(year.wrapping_add(1)) {
        iso_year = year.wrapping_add(1);
        start = iso_week1_monday(iso_year);
    }
    let days = ordinal.wrapping_sub(start);
    (
        iso_year,
        days.div_euclid(7).wrapping_add(1),
        days.rem_euclid(7).wrapping_add(1),
    )
}

/// The ordinal of an ISO date, or what is wrong with it.
pub fn from_iso_calendar(year: i64, week: i64, day: i64) -> Result<i64, String> {
    if !(1..=9999).contains(&year) {
        return Err(format!("Year is out of range: {year}"));
    }
    if !(1..=53).contains(&week)
        || (week == 53
            && iso_week1_monday(year.wrapping_add(1)) <= iso_week1_monday(year).wrapping_add(364))
    {
        return Err(format!("Invalid week: {week}"));
    }
    if !(1..=7).contains(&day) {
        return Err(format!("Invalid day: {day} (range is [1, 7])"));
    }
    Ok(iso_week1_monday(year)
        .wrapping_add(week.wrapping_sub(1).wrapping_mul(7))
        .wrapping_add(day.wrapping_sub(1)))
}

/// Seconds since 1970 of a civil time.
pub const fn to_unix(ordinal: i64, second_of_day: i64) -> i64 {
    ordinal
        .wrapping_sub(719_163)
        .wrapping_mul(86_400)
        .wrapping_add(second_of_day)
}

#[cfg(test)]
mod tests {
    use super::{MAX_ORDINAL, from_ordinal, iso_calendar, to_ordinal, weekday};

    #[test]
    fn converts_every_day_back_and_forth() {
        let mut expected = (1, 1, 1);
        for ordinal in 1..=MAX_ORDINAL {
            let date = from_ordinal(ordinal);
            assert_eq!(date, expected);
            assert_eq!(to_ordinal(date.0, date.1, date.2), ordinal);
            expected = if date.2 < super::days_in_month(date.0, date.1) {
                (date.0, date.1, date.2 + 1)
            } else if date.1 < 12 {
                (date.0, date.1 + 1, 1)
            } else {
                (date.0 + 1, 1, 1)
            };
        }
        assert_eq!(expected, (10_000, 1, 1));
    }

    #[test]
    fn numbers_weeks_like_iso_8601() {
        let friday = to_ordinal(2021, 1, 1);
        assert_eq!(weekday(friday), 4);
        assert_eq!(iso_calendar(2021, friday), (2020, 53, 5));
        assert_eq!(iso_calendar(2024, to_ordinal(2024, 12, 30)), (2025, 1, 1));
    }
}
