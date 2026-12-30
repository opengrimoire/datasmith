//! Exact numbers. A number is a fraction, so one third has no rounding until a person asks for decimals.

use super::run::Trouble;
use serde::Serialize;
use std::cmp::Ordering;

/// An exact number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Number {
    above: i128,
    /// Always more than zero.
    below: i128,
}

/// Decimals of a result that has no end, such as one third.
pub const DECIMALS: u8 = 6;

/// The largest scale that fits in the numbers here.
const MOST: u32 = 38;

const fn common(mut left: u128, mut right: u128) -> u128 {
    while right != 0 {
        (left, right) = (right, left % right);
    }
    left
}

/// Divides and rounds to the nearest number. A half goes away from zero, as in a spreadsheet.
const fn nearest(above: i128, below: i128) -> Option<i128> {
    let (Some(whole), Some(rest)) = (above.checked_div(below), above.checked_rem(below)) else {
        return None;
    };
    let rest = rest.unsigned_abs();
    if rest >= below.unsigned_abs() - rest {
        whole.checked_add(if above < 0 { -1 } else { 1 })
    } else {
        Some(whole)
    }
}

impl Number {
    /// Nothing.
    pub const ZERO: Self = Self::whole(0);

    /// A whole number.
    #[must_use]
    pub const fn whole(number: i128) -> Self {
        Self {
            above: number,
            below: 1,
        }
    }

    /// Reads digits with a point, such as `-12.50`. `None` when it is not a number or has too many digits.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('-').unwrap_or(text);
        let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
        let good = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        if whole.is_empty() || !good(whole) || !good(part) || digits.ends_with('.') {
            return None;
        }
        let below = 10_i128.checked_pow(part.len().try_into().ok()?)?;
        let above = format!("{whole}{part}").parse::<i128>().ok()?;
        let above = if text.starts_with('-') { -above } else { above };
        Some(Self { above, below })
    }

    /// The simplest form, with a positive number below.
    const fn simple(above: i128, below: i128) -> Result<Self, Trouble> {
        let divisor = common(above.unsigned_abs(), below.unsigned_abs());
        // Only the smallest number of all has no positive partner, and it is too large for a column anyway.
        if divisor == 0 || divisor > i128::MAX.unsigned_abs() {
            return Err(Trouble::TooLarge);
        }
        let divisor = divisor.cast_signed();
        let (above, below) = (above / divisor, below / divisor);
        if below > 0 {
            return Ok(Self { above, below });
        }
        match (above.checked_neg(), below.checked_neg()) {
            (Some(above), Some(below)) => Ok(Self { above, below }),
            _ => Err(Trouble::TooLarge),
        }
    }

    /// This number and another one together.
    pub(super) fn plus(self, other: Self) -> Result<Self, Trouble> {
        let sum = |left: Self, right: Self| {
            if left.below == right.below {
                let above = left.above.checked_add(right.above)?;
                return Some((above, left.below));
            }
            let divisor = common(left.below.unsigned_abs(), right.below.unsigned_abs());
            let divisor = i128::try_from(divisor).ok()?;
            let (times, other) = (right.below / divisor, left.below / divisor);
            let above = left
                .above
                .checked_mul(times)?
                .checked_add(right.above.checked_mul(other)?)?;
            Some((above, left.below.checked_mul(times)?))
        };
        if let Some((above, below)) = sum(self, other) {
            return Ok(Self { above, below });
        }
        let left = Self::simple(self.above, self.below)?;
        let right = Self::simple(other.above, other.below)?;
        let (above, below) = sum(left, right).ok_or(Trouble::TooLarge)?;
        Ok(Self { above, below })
    }

    /// This number many times.
    pub(super) fn times(self, other: Self) -> Result<Self, Trouble> {
        let product = |left: Self, right: Self| {
            Some(Self {
                above: left.above.checked_mul(right.above)?,
                below: left.below.checked_mul(right.below)?,
            })
        };
        if let Some(found) = product(self, other) {
            return Ok(found);
        }
        // The parts across have common divisors too.
        let left = Self::simple(self.above, other.below)?;
        let right = Self::simple(other.above, self.below)?;
        product(left, right).ok_or(Trouble::TooLarge)
    }

    /// This number divided by another one.
    ///
    /// # Errors
    ///
    /// When the other one is zero, or the result has too many digits.
    pub fn over(self, other: Self) -> Result<Self, Trouble> {
        if other.above == 0 {
            return Err(Trouble::DividedByZero);
        }
        let other = Self::simple(other.above, other.below)?;
        self.times(Self::simple(other.below, other.above)?)
    }

    /// The number with the other sign.
    pub(super) fn negative(self) -> Result<Self, Trouble> {
        let above = self.above.checked_neg().ok_or(Trouble::TooLarge)?;
        Ok(Self { above, ..self })
    }

    /// True below zero.
    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.above < 0
    }

    /// The number with some decimals. Less than zero decimals rounds to tens, hundreds and more.
    pub(super) fn rounded(self, decimals: i32) -> Result<Self, Trouble> {
        let size = 10_i128
            .checked_pow(decimals.unsigned_abs())
            .ok_or(Trouble::TooLarge)?;
        let unit = Self::whole(size);
        let (larger, back) = if decimals < 0 {
            (self.over(unit)?, unit)
        } else {
            (self.times(unit)?, Self::whole(1).over(unit)?)
        };
        let whole = nearest(larger.above, larger.below).ok_or(Trouble::TooLarge)?;
        Self::whole(whole).times(back)
    }

    /// The largest whole number that is not above this one.
    pub(super) const fn floor(self) -> Self {
        Self::whole(self.above.div_euclid(self.below))
    }

    /// The number when it is whole and not too large to count.
    #[must_use]
    pub fn count(self) -> Option<i64> {
        (self.above % self.below == 0)
            .then(|| self.above / self.below)
            .and_then(|whole| whole.try_into().ok())
    }

    /// Which one is larger.
    pub(super) fn compare(self, other: Self) -> Result<Ordering, Trouble> {
        if self.below == other.below {
            return Ok(self.above.cmp(&other.above));
        }
        let difference = self.plus(other.negative()?)?;
        Ok(difference.above.cmp(&0))
    }

    /// The digits with exactly this many decimals. `None` when there are too many digits.
    #[must_use]
    pub fn text(self, scale: u8) -> Option<String> {
        if u32::from(scale) > MOST {
            return None;
        }
        let rounded = self.rounded(i32::from(scale)).ok()?;
        let unit = 10_i128.checked_pow(u32::from(scale))?;
        let units = rounded.times(Self::whole(unit)).ok()?;
        let units = units.above / units.below;
        let sign = if units < 0 { "-" } else { "" };
        let digits = units.unsigned_abs();
        let unit = unit.unsigned_abs();
        if scale == 0 {
            return Some(format!("{sign}{digits}"));
        }
        let (whole, part) = (digits / unit, digits % unit);
        let width = usize::from(scale);
        Some(format!("{sign}{whole}.{part:0width$}"))
    }
}

#[cfg(test)]
mod tests {
    use super::Number;
    use crate::formula::run::Trouble;
    use std::cmp::Ordering;

    fn number(text: &str) -> Number {
        Number::read(text).unwrap()
    }

    fn text(number: Result<Number, Trouble>, scale: u8) -> String {
        number.unwrap().text(scale).unwrap()
    }

    #[test]
    fn decimals_are_exact() {
        assert_eq!(text(number("0.1").plus(number("0.2")), 2), "0.30");
        assert_eq!(text(number("1.005").rounded(2), 3), "1.010");
        assert_eq!(text(number("-2.5").rounded(0), 0), "-3");
        assert_eq!(text(number("-0.004").rounded(2), 2), "0.00");
        assert_eq!(text(number("1250").rounded(-2), 0), "1300");
        assert_eq!(text(number("1249.99").rounded(-2), 0), "1200");
    }

    #[test]
    fn a_fraction_has_no_rounding_before_the_end() {
        let third = number("1").over(number("3")).unwrap();
        assert_eq!(text(third.times(number("3")), 6), "1.000000");
        assert_eq!(third.text(6).unwrap(), "0.333333");
        // Two roundings, one after the other, would give 0.01.
        let small = number("0.0049999999").over(number("1")).unwrap();
        assert_eq!(text(small.rounded(2), 2), "0.00");
    }

    #[test]
    fn too_many_digits_are_an_error_and_never_a_rounding() {
        let large = number("99999999999999999999999999999999999999");
        assert_eq!(large.text(0).unwrap().len(), 38);
        assert_eq!(large.times(large).unwrap_err(), Trouble::TooLarge);
        assert_eq!(large.times(number("10")).unwrap_err(), Trouble::TooLarge);
        assert!(Number::read(&"9".repeat(40)).is_none());
        // The parts have common divisors, so the result fits.
        let small = number("0.00000000000000000001");
        assert_eq!(text(large.times(small).unwrap().over(small), 0).len(), 38);
        let zero = number("1").over(Number::ZERO);
        assert_eq!(zero.unwrap_err(), Trouble::DividedByZero);
    }

    #[test]
    fn only_digits_are_a_number() {
        for bad in [
            "", "-", ".5", "5.", "1,5", "1e3", "--1", "+1", " 1", "1.2.3",
        ] {
            assert!(Number::read(bad).is_none(), "{bad}");
        }
        assert_eq!(number("-12.50").text(2).unwrap(), "-12.50");
        assert_eq!(number("007").text(0).unwrap(), "7");
    }

    #[test]
    fn numbers_are_compared_by_their_value() {
        let compare = |left: &str, right: &str| number(left).compare(number(right)).unwrap();
        assert_eq!(compare("1.50", "1.5"), Ordering::Equal);
        assert_eq!(compare("-2", "1.999"), Ordering::Less);
        assert_eq!(number("-7.5").floor().count(), Some(-8));
        assert_eq!(number("7.5").count(), None);
        assert_eq!(number("7.0").count(), Some(7));
    }
}
