//! Exact arithmetic on microseconds for `timedelta`. The full range does not
//! fit in 64 bits, so totals are 128 bits wide.

pub const MICROS_PER_SECOND: i128 = 1_000_000;
pub const MICROS_PER_DAY: i128 = 86_400_000_000;
const MAX_DAYS: i128 = 999_999_999;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Number {
    Int(i64),
    Float(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    TooLarge,
    Days(i128),
    Infinite,
    NotANumber,
    DivisionByZero,
}

/// The nearest `f64`.
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "Rounding to the nearest float is what this function is for."
)]
pub const fn to_float(value: i128) -> f64 {
    value as f64
}

/// The integer part of a finite float; huge values saturate.
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "Dropping the fraction is what this function is for."
)]
const fn truncate(value: f64) -> i128 {
    value as i128
}

/// A finite float as `mantissa * 2 ** exponent`.
fn parts(value: f64) -> Result<(i128, i32), Problem> {
    if value.is_nan() {
        return Err(Problem::NotANumber);
    }
    if value.is_infinite() {
        return Err(Problem::Infinite);
    }
    let bits = value.to_bits();
    let fraction = i128::from(bits & ((1 << 52) - 1));
    let raw = i32::try_from((bits >> 52) & 0x7ff).unwrap_or(0);
    let (mantissa, exponent) = if raw == 0 {
        (fraction, -1074)
    } else {
        (fraction | (1 << 52), raw.wrapping_sub(1075))
    };
    let mantissa = if value.is_sign_negative() {
        mantissa.wrapping_neg()
    } else {
        mantissa
    };
    let zeros = mantissa.trailing_zeros().min(52);
    Ok((
        mantissa.wrapping_shr(zeros),
        exponent.wrapping_add(zeros.cast_signed()),
    ))
}

/// Adds the arguments of `timedelta()` like `CPython`: integers exactly, and
/// fractions of floats in one rounding at the end.
#[derive(Debug, Default)]
pub struct Sum {
    micros: i128,
    leftover: f64,
}

impl Sum {
    pub fn add(&mut self, value: Number, factor: i64) -> Result<(), Problem> {
        let mut add = |value: i128, factor: i64| {
            let product = value.checked_mul(i128::from(factor));
            self.micros = product
                .and_then(|product| self.micros.checked_add(product))
                .ok_or(Problem::TooLarge)?;
            Ok(())
        };
        match value {
            Number::Int(value) => add(i128::from(value), factor),
            Number::Float(value) => {
                parts(value)?;
                add(truncate(value), factor)?;
                let fraction = value.fract();
                if fraction == 0.0 {
                    return Ok(());
                }
                let scaled = to_float(i128::from(factor)) * fraction;
                add(truncate(scaled), 1)?;
                self.leftover += scaled.fract();
                Ok(())
            }
        }
    }

    pub fn finish(self) -> i128 {
        if self.leftover == 0.0 {
            return self.micros;
        }
        let mut whole = self.leftover.round();
        // Both are exact, so a tie is exactly one half. It goes to the even
        // total.
        if (whole - self.leftover).abs().total_cmp(&0.5).is_eq() {
            let odd = if self.micros.rem_euclid(2) == 1 {
                1.0
            } else {
                0.0
            };
            whole = 2.0f64.mul_add(((self.leftover + odd) * 0.5).round(), -odd);
        }
        self.micros.saturating_add(truncate(whole))
    }
}

/// Days, seconds and microseconds of a total.
pub fn split(micros: i128) -> Result<(i64, i64, i64), Problem> {
    let days = micros.div_euclid(MICROS_PER_DAY);
    if i32::try_from(days).is_err() {
        return Err(Problem::TooLarge);
    }
    if days.abs() > MAX_DAYS {
        return Err(Problem::Days(days));
    }
    let rest = micros.rem_euclid(MICROS_PER_DAY);
    let part = |value: i128| i64::try_from(value).map_err(|_| Problem::TooLarge);
    Ok((
        part(days)?,
        part(rest.div_euclid(MICROS_PER_SECOND))?,
        part(rest.rem_euclid(MICROS_PER_SECOND))?,
    ))
}

/// Divide and round half to even.
const fn divide_rounded(dividend: i128, divisor: i128) -> Option<i128> {
    let (Some(quotient), Some(rest)) = (
        dividend.checked_div_euclid(divisor),
        dividend.checked_rem_euclid(divisor),
    ) else {
        return None;
    };
    // `rest` is not negative, so rounding up moves away from the divisor's sign.
    let divisor_size = divisor.unsigned_abs();
    let twice = rest.unsigned_abs().saturating_mul(2);
    if twice > divisor_size || twice == divisor_size && quotient.rem_euclid(2) == 1 {
        Some(quotient.wrapping_add(divisor.signum()))
    } else {
        Some(quotient)
    }
}

/// `value * 2 ** power`, or nothing if it does not fit.
fn shift(value: i128, power: u32) -> Option<i128> {
    1_i128
        .checked_shl(power)
        .filter(|factor| *factor > 0)
        .and_then(|factor| value.checked_mul(factor))
}

pub fn multiply(micros: i128, factor: Number) -> Result<i128, Problem> {
    let (mantissa, exponent) = match factor {
        Number::Int(factor) => (i128::from(factor), 0),
        Number::Float(factor) => parts(factor)?,
    };
    let product = micros.checked_mul(mantissa).ok_or(Problem::TooLarge)?;
    if exponent >= 0 {
        if product == 0 {
            return Ok(0);
        }
        return shift(product, exponent.unsigned_abs()).ok_or(Problem::TooLarge);
    }
    // The product has at most 120 bits, so a larger divisor leaves nothing.
    Ok(shift(1, exponent.unsigned_abs())
        .and_then(|divisor| divide_rounded(product, divisor))
        .unwrap_or(0))
}

pub fn divide(micros: i128, divisor: Number) -> Result<i128, Problem> {
    let (mantissa, exponent) = match divisor {
        Number::Int(divisor) => (i128::from(divisor), 0),
        Number::Float(divisor) => parts(divisor)?,
    };
    if mantissa == 0 {
        return Err(Problem::DivisionByZero);
    }
    if micros == 0 {
        return Ok(0);
    }
    if exponent > 0 {
        // A divisor that does not fit is far larger than any total.
        return Ok(shift(mantissa, exponent.unsigned_abs())
            .and_then(|divisor| divide_rounded(micros, divisor))
            .unwrap_or(0));
    }
    shift(micros, exponent.unsigned_abs())
        .and_then(|dividend| divide_rounded(dividend, mantissa))
        .ok_or(Problem::TooLarge)
}

/// Floor division, as `//` and `%`.
pub const fn divide_floor(dividend: i128, divisor: i128) -> Result<(i128, i128), Problem> {
    let (Some(quotient), Some(rest)) = (
        dividend.checked_div_euclid(divisor),
        dividend.checked_rem_euclid(divisor),
    ) else {
        return Err(Problem::DivisionByZero);
    };
    if rest > 0 && divisor < 0 {
        Ok((quotient.wrapping_sub(1), rest.wrapping_add(divisor)))
    } else {
        Ok((quotient, rest))
    }
}

/// The quotient as the nearest float.
pub fn ratio(dividend: i128, divisor: i128) -> Result<f64, Problem> {
    const EXACT: u128 = 1 << 53;
    if divisor == 0 {
        return Err(Problem::DivisionByZero);
    }
    let (above, below) = (dividend.unsigned_abs(), divisor.unsigned_abs());
    if above <= EXACT && below <= EXACT {
        return Ok(to_float(dividend) / to_float(divisor));
    }
    // Keep far more bits than a float has and mark a remainder in the last
    // one, so that the conversion below is the only rounding.
    let power = above.leading_zeros().saturating_sub(1);
    let scaled = above.wrapping_shl(power);
    let rest = scaled.checked_rem(below).unwrap_or(0);
    let quotient = scaled.checked_div(below).unwrap_or(0) | u128::from(rest != 0);
    let size = to_float(i128::try_from(quotient).unwrap_or(i128::MAX));
    let size = size * 2.0f64.powi(power.cast_signed().wrapping_neg());
    Ok(if (dividend < 0) == (divisor < 0) {
        size
    } else {
        -size
    })
}

/// Seconds and microseconds of a time stamp, rounded half to even.
pub fn split_seconds(value: f64) -> Result<(i64, i64), Problem> {
    parts(value)?;
    let mut seconds = truncate(value);
    let mut micros = truncate((value.fract() * 1e6).round_ties_even());
    if micros >= MICROS_PER_SECOND {
        micros = micros.wrapping_sub(MICROS_PER_SECOND);
        seconds = seconds.saturating_add(1);
    } else if micros < 0 {
        micros = micros.wrapping_add(MICROS_PER_SECOND);
        seconds = seconds.saturating_sub(1);
    }
    let seconds = i64::try_from(seconds).map_err(|_| Problem::TooLarge)?;
    let micros = i64::try_from(micros).map_err(|_| Problem::TooLarge)?;
    Ok((seconds, micros))
}

#[cfg(test)]
mod tests {
    use super::{Number, Problem, Sum, divide, divide_floor, multiply, ratio, split_seconds};

    #[test]
    fn rounds_to_even() {
        assert_eq!(divide(5, Number::Int(2)), Ok(2));
        assert_eq!(divide(7, Number::Int(2)), Ok(4));
        assert_eq!(divide(-5, Number::Int(2)), Ok(-2));
        assert_eq!(divide(5, Number::Int(-2)), Ok(-2));
        assert_eq!(divide(7, Number::Int(-2)), Ok(-4));
        assert_eq!(divide(1, Number::Int(0)), Err(Problem::DivisionByZero));
        assert_eq!(multiply(3, Number::Float(0.5)), Ok(2));
        assert_eq!(multiply(1, Number::Float(1e-300)), Ok(0));
        assert_eq!(multiply(1, Number::Float(1e300)), Err(Problem::TooLarge));
        assert_eq!(split_seconds(-0.000_000_5), Ok((0, 0)));
        assert_eq!(split_seconds(-1.25), Ok((-2, 750_000)));
    }

    #[test]
    fn floors_like_python() {
        assert_eq!(divide_floor(7, -2), Ok((-4, -1)));
        assert_eq!(divide_floor(-7, 2), Ok((-4, 1)));
        assert_eq!(divide_floor(-7, -2), Ok((3, -1)));
        assert_eq!(divide_floor(8, -2), Ok((-4, 0)));
    }

    #[test]
    fn divides_wide_totals_exactly() {
        assert_eq!(ratio(1, 3), Ok(1.0 / 3.0));
        assert_eq!(ratio(1_i128 << 66, -(1_i128 << 60)), Ok(-64.0));
        assert_eq!(
            ratio((1_i128 << 60) + 1, 1),
            Ok(1_152_921_504_606_846_976.0)
        );
    }

    #[test]
    fn sums_fractions_once() {
        let mut sum = Sum::default();
        sum.add(Number::Float(0.5), 1).expect("microseconds");
        sum.add(Number::Float(0.000_000_5), 1_000_000)
            .expect("seconds");
        assert_eq!(sum.finish(), 1);
    }
}
