//! Exact numbers. Money never goes through a binary fraction.

/// Decimals that the engine can keep.
const MOST_DECIMALS: usize = 18;

/// A decimal number as a whole number of its smallest unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exact {
    /// The number without its mark.
    pub units: i128,
    /// How many of its digits are decimals.
    pub scale: u32,
}

impl Exact {
    /// Reads a number as the engine writes it: a sign, digits and a point.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let (whole, decimals) = text.split_once('.').unwrap_or((text, ""));
        let digits = whole.strip_prefix('-').unwrap_or(whole);
        let is_plain = !digits.is_empty()
            && digits.len() <= 38
            && decimals.len() <= MOST_DECIMALS
            && digits
                .bytes()
                .chain(decimals.bytes())
                .all(|byte| byte.is_ascii_digit());
        if !is_plain {
            return None;
        }
        Some(Self {
            units: format!("{whole}{decimals}").parse().ok()?,
            scale: u32::try_from(decimals.len()).ok()?,
        })
    }

    /// The same number with more decimals.
    #[must_use]
    pub fn with_scale(self, scale: u32) -> Option<Self> {
        let more = 10_i128.checked_pow(scale.checked_sub(self.scale)?)?;
        Some(Self {
            units: self.units.checked_mul(more)?,
            scale,
        })
    }

    /// The number with at most these decimals. A half goes away from zero, as people round.
    #[must_use]
    pub fn rounded(self, scale: u32) -> Option<Self> {
        if scale >= self.scale {
            return self.with_scale(scale);
        }
        let part = 10_i128.checked_pow(self.scale - scale)?;
        Some(Self {
            units: divided(self.units, part)?,
            scale,
        })
    }

    /// Both numbers with the same decimals.
    fn aligned(self, other: Self) -> Option<(Self, Self)> {
        let scale = self.scale.max(other.scale);
        Some((self.with_scale(scale)?, other.with_scale(scale)?))
    }

    /// The sum.
    #[must_use]
    pub fn plus(self, other: Self) -> Option<Self> {
        let (one, two) = self.aligned(other)?;
        Some(Self {
            units: one.units.checked_add(two.units)?,
            scale: one.scale,
        })
    }

    /// The product, with all its decimals.
    #[must_use]
    pub fn times(self, other: Self) -> Option<Self> {
        Some(Self {
            units: self.units.checked_mul(other.units)?,
            scale: self.scale.checked_add(other.scale)?,
        })
    }

    /// True when both are the same number.
    #[must_use]
    pub fn is(self, other: Self) -> bool {
        self.aligned(other).is_some_and(|(one, two)| one == two)
    }

    /// True when this number is smaller.
    #[must_use]
    pub fn is_less(self, other: Self) -> bool {
        self.aligned(other)
            .is_some_and(|(one, two)| one.units < two.units)
    }

    /// The start of the group of this size that has the number, also below zero.
    #[must_use]
    pub fn start_of_group(self, size: Self) -> Option<Self> {
        let (number, size) = self.aligned(size)?;
        if size.units <= 0 {
            return None;
        }
        let units = number
            .units
            .div_euclid(size.units)
            .checked_mul(size.units)?;
        Some(Self {
            units,
            scale: number.scale,
        })
    }

    /// The text as the engine writes it, without zeros at the end.
    #[must_use]
    pub fn text(self) -> String {
        let scale = usize::try_from(self.scale).unwrap_or(0);
        let digits = format!("{:0>width$}", self.units.unsigned_abs(), width = scale + 1);
        let (whole, decimals) = digits.split_at(digits.len() - scale);
        let decimals = decimals.trim_end_matches('0');
        let sign = if self.units < 0 { "-" } else { "" };
        if decimals.is_empty() {
            format!("{sign}{whole}")
        } else {
            format!("{sign}{whole}.{decimals}")
        }
    }
}

/// A division that rounds a half away from zero.
fn divided(number: i128, by: i128) -> Option<i128> {
    let half = by / 2;
    let moved = if number < 0 {
        number.checked_sub(half)?
    } else {
        number.checked_add(half)?
    };
    moved.checked_div(by)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exact(text: &str) -> Exact {
        Exact::read(text).unwrap()
    }

    #[test]
    fn a_number_goes_in_and_out_without_a_change() {
        for text in [
            "0",
            "12",
            "-12",
            "0.05",
            "-0.5",
            "1234567890123456789012.345678",
        ] {
            assert_eq!(exact(text).text(), text);
        }
        assert_eq!(exact("12.500").text(), "12.5");
        for text in ["", "-", "1e5", "1,5", ".5", "+1", "--1", "1.-5"] {
            assert_eq!(Exact::read(text), None, "{text}");
        }
    }

    #[test]
    fn a_half_goes_away_from_zero() {
        for (text, scale, expected) in [
            ("2.345", 2, "2.35"),
            ("-2.345", 2, "-2.35"),
            ("2.5", 0, "3"),
            ("2.4", 0, "2"),
        ] {
            assert_eq!(exact(text).rounded(scale).unwrap().text(), expected);
        }
    }

    #[test]
    fn a_group_starts_below_its_numbers_also_under_zero() {
        for (text, size, expected) in [
            ("37", "10", "30"),
            ("40", "10", "40"),
            ("-3", "10", "-10"),
            ("1.7", "0.5", "1.5"),
        ] {
            let start = exact(text).start_of_group(exact(size)).unwrap();
            assert_eq!(start.text(), expected);
        }
        assert_eq!(exact("5").start_of_group(exact("0")), None);
    }

    #[test]
    fn a_number_that_is_too_large_gives_nothing() {
        let large = exact(&"9".repeat(38));
        assert_eq!(large.times(large), None);
        assert_eq!(
            large
                .plus(large)
                .and_then(|sum| sum.plus(large))
                .and_then(|sum| sum.with_scale(9)),
            None
        );
    }

    #[test]
    fn sums_and_products_are_exact() {
        assert_eq!(exact("0.1").plus(exact("0.2")).unwrap().text(), "0.3");
        assert_eq!(exact("19.99").times(exact("3")).unwrap().text(), "59.97");
        assert!(exact("1.50").is(exact("1.5")) && exact("-1").is_less(exact("0.5")));
    }
}
