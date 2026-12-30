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

    fn divide(self, divisor: Self) -> Self {
        let high = self.high / divisor.high;
        let product = Self::product(high, divisor.high);
        let rest = high.mul_add(
            -divisor.low,
            (self.high - product.high) - product.low + self.low,
        );
        Self::sum(high, rest / divisor.high)
    }

    fn divide_by(self, divisor: f64) -> Self {
        self.divide(Self {
            high: divisor,
            low: 0.0,
        })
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
        let quotient = numerator.checked_div(denominator)?;
        return Some(i64::try_from(quotient).map_err(|_| Double::integer(quotient)));
    }
    Some(Err(
        Double::integer(numerator).divide(Double::integer(denominator))
    ))
}

/// The largest scale that keeps a sum of many huge floats finite.
const SCALE: f64 = 1.0 / 18_446_744_073_709_551_616.0;

fn float_mean(values: &[f64]) -> Double {
    let count = sample_count(values.len());
    let mean = exact_sum(values.iter().copied()).divide_by(count);
    if mean.high.is_finite() {
        return mean;
    }
    if values.iter().all(|value| value.is_finite()) {
        let scaled = exact_sum(values.iter().map(|value| value * SCALE)).divide_by(count);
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

fn integer_sum(values: &[Number]) -> Option<i128> {
    integers(values)?
        .iter()
        .try_fold(0_i128, |sum, value| sum.checked_add(*value))
}

fn floats(values: &[Number]) -> Vec<f64> {
    values.iter().map(|value| value.value()).collect()
}

fn precise_quotient(values: &[Number], divisors: &[Number]) -> Result<i64, Double> {
    if let (Some(sum), Some(divisor)) = (integer_sum(values), integer_sum(divisors))
        && let Some(result) = ratio(sum, divisor)
    {
        return result;
    }
    // The mean of large numbers is finite even when their sum is not.
    if let [Number::Integer(count)] = divisors
        && usize::try_from(*count) == Ok(values.len())
    {
        return Err(float_mean(&floats(values)));
    }
    let divisor = exact_sum(divisors.iter().map(|value| value.value()));
    Err(exact_sum(values.iter().map(|value| value.value())).divide(divisor))
}

/// The sum of `values` divided by the sum of `divisors`, rounded once.
pub(super) fn quotient(values: &[Number], divisors: &[Number]) -> Number {
    match precise_quotient(values, divisors) {
        Ok(value) => Number::Integer(value),
        Err(value) => Number::Float(value.high),
    }
}

/// The sum of floats, rounded once.
pub(super) fn sum(values: &[Number]) -> f64 {
    let total = exact_sum(values.iter().map(|value| value.value())).high;
    if total.is_nan() {
        return values.iter().map(|value| value.value()).sum();
    }
    total
}

fn integer_products(left: &[Number], right: &[Number]) -> Option<i128> {
    let (left, right) = (integers(left)?, integers(right)?);
    left.iter()
        .zip(right)
        .try_fold(0_i128, |sum, (left, right)| {
            sum.checked_add(left.checked_mul(right)?)
        })
}

const fn is_integer(value: Number) -> bool {
    matches!(value, Number::Integer(_))
}

/// `math.sumprod()`, but a sum of integers with more than 64 bits is a float.
///
/// `CPython` adds the leading pairs of integers exactly, then the pairs with a
/// float, and rounds after each pair from the next pair of integers on.
pub(super) fn sum_of_products(left: &[Number], right: &[Number]) -> Number {
    if let Some(sum) = integer_products(left, right) {
        return i64::try_from(sum).map_or_else(
            |_| Number::Float(Double::integer(sum).high),
            Number::Integer,
        );
    }
    let mut pairs = left.iter().copied().zip(right.iter().copied()).peekable();
    let mut total = 0.0;
    let mut leading = 0_i128;
    while let Some((Number::Integer(left), Number::Integer(right))) =
        pairs.next_if(|(left, right)| is_integer(*left) && is_integer(*right))
    {
        leading = leading.saturating_add(i128::from(left).saturating_mul(i128::from(right)));
    }
    total += Double::integer(leading).high;
    let mut products = Vec::new();
    while let Some((left, right)) =
        pairs.next_if(|(left, right)| !is_integer(*left) || !is_integer(*right))
    {
        products.push(Double::product(left.value(), right.value()));
    }
    let exact = exact_sum(
        products
            .iter()
            .flat_map(|product| [product.high, product.low]),
    );
    total += if exact.high.is_nan() {
        products.iter().map(|product| product.high).sum()
    } else {
        exact.high
    };
    for (left, right) in pairs {
        total += match (left, right) {
            (Number::Integer(left), Number::Integer(right)) => {
                Double::integer(i128::from(left).saturating_mul(i128::from(right))).high
            }
            _ => left.value() * right.value(),
        };
    }
    Number::Float(total)
}

fn precise_spread(differences: &[Number], divisor: i64) -> Result<i64, Double> {
    if let Some(sum) = integer_products(differences, differences)
        && let Some(result) = ratio(sum, i128::from(divisor))
    {
        return result;
    }
    let squares: Vec<_> = differences
        .iter()
        .map(|value| Number::Float(value.value() * value.value()))
        .collect();
    precise_quotient(&squares, &[Number::Integer(divisor)])
}

/// The variance of samples with these differences from a known center.
pub(super) fn spread(differences: &[Number], divisor: i64) -> Number {
    match precise_spread(differences, divisor) {
        Ok(value) => Number::Integer(value),
        Err(value) => Number::Float(value.high),
    }
}

/// The square root of `spread`.
pub(super) fn root_spread(differences: &[Number], divisor: i64) -> f64 {
    match precise_spread(differences, divisor) {
        Ok(value) => Double::integer(i128::from(value)).square_root(),
        Err(value) => value.square_root(),
    }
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
    Err(exact_sum(squares).divide_by(degrees))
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
    use super::{Number, deviation, quotient, spread, sum, sum_of_products, variance};

    fn mean(values: &[Number]) -> Number {
        let count = i64::try_from(values.len()).unwrap_or(0);
        quotient(values, &[Integer(count)])
    }

    #[test]
    fn integers_stay_exact() {
        let large = 9_007_199_254_740_993;
        assert_eq!(mean(&[Integer(large), Integer(large)]), Integer(large));
        assert_eq!(mean(&[Integer(1), Integer(2)]), Float(1.5));
        let numbers = [Integer(1), Integer(2), Integer(3)];
        assert_eq!(variance(&numbers, true), Integer(1));
        assert_eq!(variance(&numbers, false), Float(2.0 / 3.0));
        assert_eq!(deviation(&numbers, true).to_bits(), 1.0_f64.to_bits());
        assert_eq!(sum_of_products(&numbers, &numbers), Integer(14));
        assert_eq!(
            sum_of_products(&[Integer(i64::MAX)], &[Integer(2)]),
            Float(18_446_744_073_709_551_616.0)
        );
        assert_eq!(
            spread(&[Integer(1 << 40), Integer(0)], 1 << 40),
            Integer(1 << 40)
        );
    }

    #[test]
    fn floats_round_once() {
        assert_eq!(mean(&[Float(f64::MAX), Float(f64::MAX)]), Float(f64::MAX));
        assert_eq!(
            mean(&[Float(1e16), Integer(1), Float(-1e16)]),
            Float(1.0 / 3.0)
        );
        let samples = [Float(0.1), Float(0.2), Float(0.4)];
        assert_eq!(
            deviation(&samples, true).to_bits(),
            0.152_752_523_165_194_66_f64.to_bits()
        );
        assert_eq!(sum(&[Float(0.1); 10]).to_bits(), 1.0_f64.to_bits());
        assert_eq!(
            sum_of_products(&[Float(10.0), Float(0.1)], &[Float(0.1), Float(-10.0)]),
            Float(0.0)
        );
    }
}
