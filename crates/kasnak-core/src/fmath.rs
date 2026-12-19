//! Portable maths (PLAN.md D-120): the same stitches on Windows, macOS, Linux and the web.
//!
//! `f64::sin`, `cos`, `atan2`, `hypot` and friends call the system's maths library, and the
//! libraries round the last bit differently: the same design sewed a few stitches differently
//! on each system (measured 2026-12-18: up to 31 % of inputs differ between Windows and the web
//! edition). The [`KMath`] methods of the generation crates use the pure-Rust `libm` instead,
//! which gives the same bits everywhere, but only for designs whose `defaults_version` is
//! [`PORTABLE_MATH_VERSION`] or later. Older designs keep the system's maths, so they sew
//! exactly as before on the system that opens them (D-31).
//!
//! The choice is per thread: [`Scope`] sets it for the work of one design (generation,
//! planning, export). Without a scope the system's maths is used, as before. Work handed to
//! other threads must take the caller's [`portable`] value with it, and caches whose entries
//! depend on these functions must key on it.

use std::cell::Cell;

/// First generation-defaults version whose designs use the portable maths (D-120).
pub const PORTABLE_MATH_VERSION: u32 = 10;

thread_local! {
    static PORTABLE: Cell<bool> = const { Cell::new(false) };
}

/// Does this thread use the portable maths right now?
#[inline]
pub fn portable() -> bool {
    PORTABLE.with(Cell::get)
}

/// Does a design of this `defaults_version` use the portable maths?
#[inline]
pub fn portable_for(defaults_version: u32) -> bool {
    defaults_version >= PORTABLE_MATH_VERSION
}

/// Sets this thread's maths until dropped, then restores the previous choice.
#[must_use = "the choice only lasts while the scope is alive"]
pub struct Scope(bool);

impl Scope {
    /// Portable maths on (`true`) or the system's (`false`).
    pub fn set(portable: bool) -> Scope {
        Scope(PORTABLE.with(|p| p.replace(portable)))
    }

    /// The maths of a design with this `defaults_version`.
    pub fn for_version(defaults_version: u32) -> Scope {
        Scope::set(portable_for(defaults_version))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        PORTABLE.with(|p| p.set(self.0));
    }
}

/// The maths functions whose results differ between systems, chosen by [`portable`].
/// Generation code calls these instead of the `f64` methods (`x.k_sin()` for `x.sin()`).
pub trait KMath: Copy {
    fn k_sin(self) -> Self;
    fn k_cos(self) -> Self;
    fn k_tan(self) -> Self;
    fn k_acos(self) -> Self;
    fn k_atan(self) -> Self;
    fn k_atan2(self, x: Self) -> Self;
    fn k_sin_cos(self) -> (Self, Self);
    fn k_hypot(self, other: Self) -> Self;
    fn k_exp(self) -> Self;
}

impl KMath for f64 {
    #[inline]
    fn k_sin(self) -> f64 {
        if portable() { libm::sin(self) } else { self.sin() }
    }
    #[inline]
    fn k_cos(self) -> f64 {
        if portable() { libm::cos(self) } else { self.cos() }
    }
    #[inline]
    fn k_tan(self) -> f64 {
        if portable() { libm::tan(self) } else { self.tan() }
    }
    #[inline]
    fn k_acos(self) -> f64 {
        if portable() { libm::acos(self) } else { self.acos() }
    }
    #[inline]
    fn k_atan(self) -> f64 {
        if portable() { libm::atan(self) } else { self.atan() }
    }
    #[inline]
    fn k_atan2(self, x: f64) -> f64 {
        if portable() { libm::atan2(self, x) } else { self.atan2(x) }
    }
    #[inline]
    fn k_sin_cos(self) -> (f64, f64) {
        if portable() { (libm::sin(self), libm::cos(self)) } else { self.sin_cos() }
    }
    #[inline]
    fn k_hypot(self, other: f64) -> f64 {
        if portable() { libm::hypot(self, other) } else { self.hypot(other) }
    }
    #[inline]
    fn k_exp(self) -> f64 {
        if portable() { libm::exp(self) } else { self.exp() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_sets_and_restores() {
        assert!(!portable());
        {
            let _outer = Scope::for_version(PORTABLE_MATH_VERSION);
            assert!(portable());
            {
                let _inner = Scope::for_version(PORTABLE_MATH_VERSION - 1);
                assert!(!portable());
            }
            assert!(portable());
        }
        assert!(!portable());
    }

    #[test]
    fn system_maths_without_a_scope() {
        let x = 0.123_456_789_f64;
        assert_eq!(x.k_sin().to_bits(), x.sin().to_bits());
        assert_eq!(x.k_atan2(2.5).to_bits(), x.atan2(2.5).to_bits());
        assert_eq!(x.k_hypot(3.0).to_bits(), x.hypot(3.0).to_bits());
    }

    /// Pinned bits of the portable functions: the same on every system and in the web
    /// edition. A change here means new designs would sew differently (D-31).
    #[test]
    fn portable_bits_are_pinned() {
        let _s = Scope::set(true);
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |v: f64| h = (h ^ v.to_bits()).wrapping_mul(0x100_0000_01b3);
        for i in 0..2000 {
            let a = (i as f64 - 1000.0) * 0.012_345_678_9;
            let u = (i as f64 - 1000.0) / 1000.5;
            mix(a.k_sin());
            mix(a.k_cos());
            mix(a.k_tan());
            mix(u.k_acos());
            mix(a.k_atan());
            mix(a.k_atan2(u * 7.0 - 1.0));
            let (s, c) = a.k_sin_cos();
            mix(s);
            mix(c);
            mix(a.k_hypot(u * 300.0));
            mix((a * 0.5).k_exp());
        }
        assert_eq!(h, PINNED, "portable maths bits changed: {h:#x}");
    }

    const PINNED: u64 = 0x8850_3e7a_9ff9_10fb;
}
