//! Reproducible pseudo-random numbers for stitch effects (D-45: random effects are seeded from
//! the object id, so the same object always sews the same way).
//!
//! Stable crate-internal API (also used by other generators):
//! - [`seed_of`]: 64-bit seed from an object id;
//! - [`Rng`]: small, fast generator (SplitMix64 sequence) with `f64` / range helpers.
//!
//! Use a distinct `salt` per effect (`Rng::new(seed_of(id), SALT)`) so two effects on the same
//! object do not share a sequence.

use kasnak_core::ObjectId;

/// 64-bit seed of an object id (FNV-1a over its 16 bytes).
pub(crate) fn seed_of(id: ObjectId) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in id.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Deterministic pseudo-random generator (SplitMix64 increments and output mix).
#[derive(Debug, Clone)]
pub(crate) struct Rng {
    state: u64,
}

impl Rng {
    /// Generator for `seed` (usually [`seed_of`]) and an effect-specific `salt`.
    pub fn new(seed: u64, salt: u64) -> Rng {
        let mut r = Rng { state: seed ^ salt.wrapping_mul(0xd6e8_feb8_6659_fd93) };
        // Warm up so nearby seeds diverge immediately.
        r.next_u64();
        r
    }

    /// Next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`.
    pub fn f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// Uniform in `[-1, 1)`.
    pub fn signed(&mut self) -> f64 {
        self.f64() * 2.0 - 1.0
    }

    /// Uniform in `[lo, hi)` (returns `lo` when the range is empty or not finite).
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        if hi.is_nan() || lo.is_nan() || hi <= lo || !(hi - lo).is_finite() {
            return lo;
        }
        lo + (hi - lo) * self.f64()
    }

    /// Uniform integer in `0..n` (0 when `n == 0`).
    pub fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        ((self.next_u64() >> 11) % n as u64) as usize
    }

    /// Shuffle a slice in place (Fisher–Yates).
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        for i in (1..v.len()).rev() {
            let j = self.below(i + 1);
            v.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reproducible_and_salted() {
        let id = ObjectId::from_u128(0x1234_5678_9abc_def0_1122_3344_5566_7788);
        let mut a = Rng::new(seed_of(id), 1);
        let mut b = Rng::new(seed_of(id), 1);
        let mut c = Rng::new(seed_of(id), 2);
        let va: Vec<u64> = (0..8).map(|_| a.next_u64()).collect();
        let vb: Vec<u64> = (0..8).map(|_| b.next_u64()).collect();
        let vc: Vec<u64> = (0..8).map(|_| c.next_u64()).collect();
        assert_eq!(va, vb);
        assert_ne!(va, vc);
        let mut r = Rng::new(7, 0);
        for _ in 0..1000 {
            let x = r.f64();
            assert!((0.0..1.0).contains(&x));
            assert!(r.below(5) < 5);
            let y = r.range(2.0, 3.0);
            assert!((2.0..3.0).contains(&y));
        }
        assert_eq!(r.range(1.0, f64::NAN), 1.0);
        assert_eq!(r.below(0), 0);
    }
}
