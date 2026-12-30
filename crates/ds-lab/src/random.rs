//! Random numbers that are the same on every system for the same seed.

/// A small generator (SplitMix64). It is only for test data, never for keys.
#[derive(Clone, Debug)]
pub struct Random {
    state: u64,
}

impl Random {
    /// Creates a generator for one case: the same seed and name always give the same numbers.
    #[must_use]
    pub fn new(seed: u64, name: &str) -> Self {
        // FNV-1a, so that each case has its own sequence.
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        for byte in name.bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        Self { state: seed ^ hash }
    }

    /// Returns the next 64 bits.
    pub fn bits(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ (value >> 31)
    }

    /// Returns a whole number from `low` to `high`, both included.
    ///
    /// # Panics
    ///
    /// Panics when `low` is larger than `high`.
    pub fn between(&mut self, low: i64, high: i64) -> i64 {
        assert!(low <= high, "the range is empty");
        let size = high.abs_diff(low) + 1;
        low + i64::try_from(self.bits() % size).unwrap_or(0)
    }

    /// Returns an index below `size`.
    ///
    /// # Panics
    ///
    /// Panics when `size` is 0.
    pub fn index(&mut self, size: usize) -> usize {
        assert!(size > 0, "there is nothing to choose");
        usize::try_from(self.bits() % size as u64).unwrap_or(0)
    }

    /// Returns one of the items.
    pub fn pick<'a, T: ?Sized>(&mut self, items: &[&'a T]) -> &'a T {
        items[self.index(items.len())]
    }

    /// Returns true in about `percent` of 100 calls.
    pub fn chance(&mut self, percent: u64) -> bool {
        self.bits() % 100 < percent
    }

    /// Puts the items in a random order.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            items.swap(last, self.index(last + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Random;

    #[test]
    fn the_same_seed_and_name_give_the_same_numbers() {
        let mut first = Random::new(7, "sales");
        let mut again = Random::new(7, "sales");
        let mut other = Random::new(7, "people");
        let numbers: Vec<u64> = (0..5).map(|_| first.bits()).collect();
        assert_eq!(numbers, (0..5).map(|_| again.bits()).collect::<Vec<_>>());
        assert_ne!(numbers, (0..5).map(|_| other.bits()).collect::<Vec<_>>());
    }

    #[test]
    fn a_range_has_both_ends() {
        let mut random = Random::new(1, "range");
        let mut seen = [false; 4];
        for _ in 0..200 {
            let value = random.between(-1, 2);
            seen[usize::try_from(value + 1).unwrap()] = true;
        }
        assert_eq!(seen, [true; 4]);
    }
}
