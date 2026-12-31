//! Random numbers that a seed always gives again. Changing this recipe would
//! give every seed another planet.

/// SplitMix64. Every value has numbers of its own, by name, so that locking one
/// or adding a new one leaves the others as they were.
#[derive(Clone, Debug)]
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// The numbers of one value, by whose it is and what it is.
    pub fn of(&self, whose: &str, what: &str) -> Self {
        // FNV-1a. The byte between keeps "a", "bc" from being "ab", "c".
        let bytes = whose.bytes().chain([0xFF]).chain(what.bytes());
        let hash = bytes.fold(0xCBF2_9CE4_8422_2325, |hash: u64, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3)
        });
        // Mixed, or two seeds that are close would give close numbers.
        Self(Self(self.0).next() ^ hash)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// From 0 up to 1.
    pub fn unit(&mut self) -> f64 {
        // The top 53 bits: as many as such a number can hold.
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn between(&mut self, [low, high]: [f64; 2]) -> f64 {
        low + (high - low) * self.unit()
    }

    /// From -1 to 1, more often near 0.
    pub fn swing(&mut self) -> f64 {
        self.unit() - self.unit()
    }

    /// Whether something that happens this often happens now.
    pub fn is(&mut self, often: f64) -> bool {
        self.unit() < often
    }

    pub fn pick<'a, T>(&mut self, all: &'a [T]) -> Option<&'a T> {
        all.get((self.unit() * all.len() as f64) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::Chance;

    #[test]
    fn a_seed_gives_the_published_numbers() {
        // The first outputs of SplitMix64 for seed 0, as its authors list them.
        let mut chance = Chance::new(0);
        assert_eq!(chance.next(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(chance.next(), 0x6E78_9E6A_A1B9_65F4);
    }

    #[test]
    fn each_value_has_numbers_of_its_own() {
        let chance = Chance::new(7);
        let first = |whose, what| chance.of(whose, what).next();
        assert_eq!(first("a", "bc"), first("a", "bc"));
        assert_ne!(first("a", "bc"), first("ab", "c"));
        assert_ne!(first("", "bc"), Chance::new(8).of("", "bc").next());
        let mut all = chance.of("", "swing");
        assert!((0..10_000).all(|_| (-1.0..1.0).contains(&all.swing())));
    }
}
