use std::cmp::Ordering;

/// One sample. An integer stays an integer, as in Python's results.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Number {
    Integer(i64),
    Float(f64),
}

impl Number {
    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        reason = "Python rounds a large integer to the nearest float in the same way."
    )]
    pub(super) const fn value(self) -> f64 {
        match self {
            Self::Integer(value) => value as f64,
            Self::Float(value) => value,
        }
    }

    fn compare(self, other: Self) -> Ordering {
        match (self, other) {
            (Self::Integer(left), Self::Integer(right)) => left.cmp(&right),
            _ => self
                .value()
                .partial_cmp(&other.value())
                .unwrap_or(Ordering::Equal),
        }
    }
}

/// A number with twice the precision of a float: the unrounded sum of both.
#[derive(Clone, Copy)]
struct Double {
    high: f64,
    low: f64,
}

impl Double {
    /// The exact sum of two floats.
    fn sum(left: f64, right: f64) -> Self {
        let high = left + right;
        let part = high - left;
        Self {
            high,
            low: (left - (high - part)) + (right - part),
        }
    }

    /// The exact product of two floats.
    fn product(left: f64, right: f64) -> Self {
        let high = left * right;
        Self {
            high,
            low: left.mul_add(right, -high),
        }
    }

    #[expect(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::arithmetic_side_effects,
        reason = "The first float is within 2^74 of the integer, so the rest fits and is exact enough."
    )]
    fn integer(value: i128) -> Self {
        let high = value as f64;
        if high >= 1.7e38 {
            return Self { high, low: 0.0 };
        }
        Self {
            high,
            low: (value - high as i128) as f64,
        }
    }

    fn divide(self, divisor: f64) -> Self {
        let high = self.high / divisor;
        let product = Self::product(high, divisor);
        let rest = (self.high - product.high) - product.low + self.low;
        Self::sum(high, rest / divisor)
    }

    fn square_root(self) -> f64 {
        let root = self.high.sqrt();
        if root == 0.0 || !root.is_finite() {
            return root;
        }
        let square = Self::product(root, root);
        let rest = (self.high - square.high) - square.low + self.low;
        root + rest / (2.0 * root)
    }
}

/// Add floats without rounding, as `math.fsum()` does.
fn exact_sum(values: impl Iterator<Item = f64>) -> Double {
    let mut parts: Vec<f64> = Vec::new();
    for mut value in values {
        let mut kept = Vec::with_capacity(parts.len().saturating_add(1));
        for part in parts {
            let (large, small) = if value.abs() < part.abs() {
                (part, value)
            } else {
                (value, part)
            };
            let sum = Double::sum(large, small);
            if sum.low != 0.0 {
                kept.push(sum.low);
            }
            value = sum.high;
        }
        kept.push(value);
        parts = kept;
    }
    let mut total = Double {
        high: 0.0,
        low: 0.0,
    };
    for part in parts.into_iter().rev() {
        let sum = Double::sum(total.high, part);
        total = Double::sum(sum.high, sum.low + total.low);
    }
    total
}

#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "Floating statistics use IEEE-754 rounded sample counts; integer lengths above 2^53 round as in Python."
)]
const fn sample_count(length: usize) -> f64 {
    length as f64
}

fn integers(values: &[Number]) -> Option<Vec<i128>> {
    values
        .iter()
        .map(|value| match value {
            Number::Integer(value) => Some(i128::from(*value)),
            Number::Float(_) => None,
        })
        .collect()
}

/// `numerator / denominator` as an integer when that is exact.
fn ratio(numerator: i128, denominator: i128) -> Option<Result<i64, Double>> {
    if numerator.checked_rem(denominator)? == 0 {
        return i64::try_from(numerator.checked_div(denominator)?)
            .ok()
            .map(Ok);
    }
    let divisor = Double::integer(denominator);
    Some(Err(Double::integer(numerator).divide(divisor.high)))
}

/// The largest scale that keeps a sum of many huge floats finite.
const SCALE: f64 = 1.0 / 18_446_744_073_709_551_616.0;

fn float_mean(values: &[f64]) -> Double {
    let count = sample_count(values.len());
    let mean = exact_sum(values.iter().copied()).divide(count);
    if mean.high.is_finite() {
        return mean;
    }
    if values.iter().all(|value| value.is_finite()) {
        let scaled = exact_sum(values.iter().map(|value| value * SCALE)).divide(count);
        return Double {
            high: scaled.high / SCALE,
            low: scaled.low / SCALE,
        };
    }
    Double {
        high: values.iter().sum::<f64>() / count,
        low: 0.0,
    }
}

pub(super) fn mean(values: &[Number]) -> Number {
    if let Some(integers) = integers(values)
        && let Some(sum) = integers
            .iter()
            .try_fold(0_i128, |sum, value| sum.checked_add(*value))
        && let Ok(count) = i128::try_from(integers.len())
        && let Some(result) = ratio(sum, count)
    {
        return match result {
            Ok(value) => Number::Integer(value),
            Err(value) => Number::Float(value.high),
        };
    }
    let values: Vec<f64> = values.iter().map(|value| value.value()).collect();
    Number::Float(float_mean(&values).high)
}

fn sort(values: &mut [Number]) {
    if values.iter().any(|value| value.value().is_nan()) {
        // NaN has no order, which `sort_by` does not accept. Adjacent swaps do.
        for limit in (1..values.len()).rev() {
            for index in 0..limit {
                if let Some([left, right]) = values.get_mut(index..=index.saturating_add(1))
                    && left.compare(*right) == Ordering::Greater
                {
                    std::mem::swap(left, right);
                }
            }
        }
    } else {
        values.sort_by(|left, right| left.compare(*right));
    }
}

fn sorted_item(values: &[Number], index: usize) -> Number {
    values
        .get(index)
        .copied()
        .unwrap_or(Number::Float(f64::NAN))
}

pub(super) fn median(values: &mut [Number]) -> Number {
    sort(values);
    let high = sorted_item(values, values.len() / 2);
    if values.len() % 2 == 1 {
        return high;
    }
    let low = sorted_item(values, (values.len() / 2).saturating_sub(1));
    if let (Number::Integer(low), Number::Integer(high)) = (low, high) {
        let sum = i128::from(low).saturating_add(i128::from(high));
        return Number::Float(Double::integer(sum).divide(2.0).high);
    }
    Number::Float(low.value().midpoint(high.value()))
}

pub(super) fn median_low(values: &mut [Number]) -> Number {
    sort(values);
    sorted_item(values, values.len().saturating_sub(1) / 2)
}

pub(super) fn median_high(values: &mut [Number]) -> Number {
    sort(values);
    sorted_item(values, values.len() / 2)
}

fn integer_variance(values: &[Number], sample: bool) -> Option<Result<i64, Double>> {
    let integers = integers(values)?;
    let count = i128::try_from(integers.len()).ok()?;
    let mut sum = 0_i128;
    let mut squares = 0_i128;
    for value in integers {
        sum = sum.checked_add(value)?;
        squares = squares.checked_add(value.checked_mul(value)?)?;
    }
    let numerator = count
        .checked_mul(squares)?
        .checked_sub(sum.checked_mul(sum)?)?;
    let degrees = count.checked_sub(i128::from(sample))?;
    ratio(numerator, count.checked_mul(degrees)?)
}

fn precise_variance(values: &[Number], sample: bool) -> Result<i64, Double> {
    if let Some(variance) = integer_variance(values, sample) {
        return variance;
    }
    let values: Vec<f64> = values.iter().map(|value| value.value()).collect();
    let mean = float_mean(&values);
    let squares = values.iter().flat_map(|value| {
        let difference = Double::sum(*value, -mean.high);
        let low = difference.low - mean.low;
        let square = Double::product(difference.high, difference.high);
        [
            square.high,
            (2.0 * difference.high).mul_add(low, square.low),
        ]
    });
    let degrees = sample_count(values.len()) - f64::from(u8::from(sample));
    Err(exact_sum(squares).divide(degrees))
}

pub(super) fn variance(values: &[Number], sample: bool) -> Number {
    match precise_variance(values, sample) {
        Ok(value) => Number::Integer(value),
        Err(value) => Number::Float(value.high),
    }
}

pub(super) fn deviation(values: &[Number], sample: bool) -> f64 {
    match precise_variance(values, sample) {
        Ok(value) => Double::integer(i128::from(value)).square_root(),
        Err(value) => value.square_root(),
    }
}

#[cfg(test)]
mod tests {
    use super::Number::{Float, Integer};
    use super::{deviation, mean, median, median_high, median_low, variance};

    #[test]
    fn median_avoids_overflow_and_empty_inputs_do_not_panic() {
        let largest = Float(f64::MAX);
        assert_eq!(median(&mut [largest, largest]), largest);
        assert_eq!(median(&mut [Float(-f64::MAX), largest]), Float(0.0));
        assert_eq!(mean(&[largest, largest]), largest);
        assert!(median(&mut []).value().is_nan());
        assert!(median_low(&mut []).value().is_nan());
        assert!(median_high(&mut []).value().is_nan());
    }

    #[test]
    fn integers_stay_exact() {
        let large = 9_007_199_254_740_993;
        assert_eq!(mean(&[Integer(large), Integer(large)]), Integer(large));
        assert_eq!(mean(&[Integer(1), Integer(2)]), Float(1.5));
        assert_eq!(
            median(&mut [Integer(3), Integer(large), Integer(1)]),
            Integer(3)
        );
        assert_eq!(median(&mut [Integer(1), Integer(3)]), Float(2.0));
        assert_eq!(median_low(&mut [Integer(2), Integer(1)]), Integer(1));
        assert_eq!(median_high(&mut [Integer(2), Integer(1)]), Integer(2));
        let numbers = [Integer(1), Integer(2), Integer(3)];
        assert_eq!(variance(&numbers, true), Integer(1));
        assert_eq!(variance(&numbers, false), Float(2.0 / 3.0));
        assert_eq!(deviation(&numbers, true).to_bits(), 1.0_f64.to_bits());
    }

    #[test]
    fn floats_round_once() {
        assert_eq!(
            mean(&[Float(1e16), Integer(1), Float(-1e16)]),
            Float(1.0 / 3.0)
        );
        let samples = [Float(0.1), Float(0.2), Float(0.4)];
        assert_eq!(
            deviation(&samples, true).to_bits(),
            0.152_752_523_165_194_66_f64.to_bits()
        );
    }
}
