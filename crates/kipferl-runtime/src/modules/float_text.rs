//! The text of a float as `CPython` writes it.

/// `repr(value)`: the shortest digits that read back as the same number.
pub fn repr(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_owned();
    }
    let scientific = nearest(value);
    let Some((number, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if !(-4..16).contains(&exponent) {
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{number}e{sign}{:02}", exponent.unsigned_abs());
    }
    let sign = if number.starts_with('-') { "-" } else { "" };
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    let places = usize::try_from(exponent.unsigned_abs()).unwrap_or(0);
    if exponent < 0 {
        let width = places.saturating_add(digits.len()).saturating_sub(1);
        return format!("{sign}0.{digits:0>width$}");
    }
    let whole = places.saturating_add(1);
    match digits.split_at_checked(whole) {
        Some((whole, "")) => format!("{sign}{whole}.0"),
        Some((whole, fraction)) => format!("{sign}{whole}.{fraction}"),
        None => format!("{sign}{digits:0<whole$}.0"),
    }
}

/// The shortest digits with an exponent. `format!` rounds up when two texts of
/// this length are equally near; `CPython` takes the one with an even digit,
/// as `format!` does for a given number of digits. Only texts with 16 or more
/// digits can be equally near.
fn nearest(value: f64) -> String {
    const SIXTEEN_DIGITS: usize = 17;
    let shortest = format!("{value:e}");
    let length = shortest.trim_start_matches('-').find('e').unwrap_or(0);
    if length < SIXTEEN_DIGITS {
        return shortest;
    }
    let even = format!("{value:.*e}", length.saturating_sub(2));
    if even.parse() == Ok(value) {
        even
    } else {
        shortest
    }
}

#[cfg(test)]
mod tests {
    use super::repr;

    #[test]
    fn switches_to_an_exponent_where_cpython_does() {
        for (value, text) in [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.0, "1.0"),
            (0.1, "0.1"),
            (0.0001, "0.0001"),
            (0.000_01, "1e-05"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (1.5e300, "1.5e+300"),
            (5e-324, "5e-324"),
            (123_456_789_012_345_680.0, "1.2345678901234568e+17"),
            (f64::NEG_INFINITY, "-inf"),
            (-0.001_25, "-0.00125"),
            (1200.0, "1200.0"),
            (-1234.5, "-1234.5"),
            // Two texts are equally near.
            (0.5_f64.powi(25), "2.9802322387695312e-08"),
            (-5e-324, "-5e-324"),
        ] {
            assert_eq!(repr(value), text);
        }
        assert_eq!(repr(f64::NAN), "nan");
    }
}
