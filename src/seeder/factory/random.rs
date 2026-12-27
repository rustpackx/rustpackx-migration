use std::hash::{BuildHasher, RandomState};

/// Random numbers: xoshiro256++ of David Blackman and Sebastiano Vigna, from
/// <https://prng.di.unimi.it>. It is not a crate, because the numbers of a seed have to stay the
/// same, also after an update. It is not for secrets.
#[derive(Debug, Clone)]
pub(super) struct Random([u64; 4]);

impl Random {
    /// The same numbers for the same seed.
    pub(super) fn new(seed: u64) -> Self {
        // SplitMix64, which the authors of xoshiro recommend for this.
        let mut state = seed;
        Self([(); 4].map(|()| {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut mixed = state;
            mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            mixed ^ (mixed >> 31)
        }))
    }

    /// Different numbers every time. The keys of a `RandomState` have 128 random bits, enough for
    /// UUIDs that do not repeat.
    pub(super) fn from_system() -> Self {
        let keys = RandomState::new();
        Self([0, 1, 2, 3].map(|part: u8| keys.hash_one(part)))
    }

    pub(super) fn next_u64(&mut self) -> u64 {
        let s = &mut self.0;
        let result = s[0].wrapping_add(s[3]).rotate_left(23).wrapping_add(s[0]);
        let shifted = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= shifted;
        s[3] = s[3].rotate_left(45);
        result
    }

    /// A number from 0 to `max`, and both can come out.
    pub(super) fn up_to(&mut self, max: u64) -> u64 {
        let Some(count) = max.checked_add(1) else {
            return self.next_u64();
        };
        // The numbers above the last multiple of `count` would make the first ones more likely.
        let too_many = (u64::MAX % count + 1) % count;
        loop {
            let number = self.next_u64();
            if number <= u64::MAX - too_many {
                return number % count;
            }
        }
    }

    /// A number from 0 to 1, without 1.
    pub(super) fn fraction(&mut self) -> f64 {
        // An `f64` has 53 bits for its digits.
        const PARTS: f64 = (1_u64 << 53) as f64;
        (self.next_u64() >> 11) as f64 / PARTS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers of the original code in C.
    #[test]
    fn is_xoshiro() {
        let mut random = Random([1, 2, 3, 4]);
        let numbers = [(); 5].map(|()| random.next_u64());
        let expected = [
            41_943_041,
            58_720_359,
            3_588_806_011_781_223,
            3_591_011_842_654_386,
            9_228_616_714_210_784_205,
        ];
        assert_eq!(numbers, expected);
        assert_eq!(Random::new(0).0[0], 0xe220_a839_7b1d_cdaf);
    }

    #[test]
    fn covers_the_whole_range() {
        let mut random = Random::new(1);
        let mut seen = [0; 3];
        for _ in 0..3000 {
            seen[usize::try_from(random.up_to(2)).expect("0 to 2")] += 1;
        }
        assert!(seen.iter().all(|count| *count > 900), "{seen:?}");
        assert_eq!(random.up_to(0), 0);
        // Three quarters of all numbers. A plain `%` gives the first third of them twice as often.
        let max = u64::MAX / 4 * 3;
        let low = (0..3000).filter(|_| random.up_to(max) < max / 3).count();
        assert!((900..1100).contains(&low), "{low}");
        assert!((0..100).any(|_| random.up_to(u64::MAX) > u64::MAX / 2));
        let fractions: Vec<_> = (0..1000).map(|_| random.fraction()).collect();
        assert!(fractions.iter().all(|f| (0.0..1.0).contains(f)));
        assert!(fractions.iter().any(|f| *f < 0.1) && fractions.iter().any(|f| *f > 0.9));
    }
}
