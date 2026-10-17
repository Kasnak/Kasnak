//! # kasnak-threads
//!
//! Thread charts and color science (owned by the **formats team**): sRGB ↔ CIELAB,
//! CIEDE2000 distance, nearest-thread matching, built-in charts (including the fixed
//! palettes some machine formats require).
//!
//! ## Design
//! - Colors are converted sRGB → linear RGB → CIE XYZ (D65) → CIELAB ([`rgb_to_lab`]) and
//!   compared with CIEDE2000 ([`ciede2000`], [`ciede2000_lab`]), verified against the test
//!   pairs published by Sharma, Wu & Dalal (2005).
//! - [`nearest_thread`] converts the query color once and returns the first thread with the
//!   smallest ΔE00 (ties resolve to the lowest index).
//! - Built-in charts ([`builtin_charts`]): `kasnak-basic` (always first), `kasnak-extended`
//!   (an original ≈60-color selection), and the fixed machine palettes `brother-pec` (64
//!   entries) and `janome-jef` (78 entries). Palette entries carry their 1-based file index in
//!   `Thread::code` and [`PEC_BRAND`] / [`JEF_BRAND`] in `Thread::brand`.
//!
//! ## Limits
//! - No brand charts (Madeira, Isacord, …) yet: they will come from public color cards or
//!   community contributions, never from other software installations.
//!
//! Clean-room rule: thread data comes only from manufacturers' public color cards or
//! community contributions — never from other software installations. The fixed format
//! palettes are interoperability facts taken from public format descriptions (see the
//! source comments in `charts.rs`).
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`ThreadChart`], [`builtin_charts`], [`ciede2000`], [`nearest_thread`]

mod charts;
mod color;

use kasnak_core::{Rgb, Thread};
use serde::{Deserialize, Serialize};

pub use charts::{
    CHART_BASIC, CHART_EXTENDED, CHART_JEF, CHART_PEC, JEF_BRAND, PEC_BRAND, PEC_MATCHABLE, chart_by_id,
    default_threads, extended_palette, jef_palette, jef_thread, pec_palette, pec_thread,
};
pub use color::{Lab, ciede2000_lab, rgb_to_lab, rgb_to_xyz, srgb_to_linear, xyz_to_lab};

/// A named collection of threads (a brand's color card or a machine palette).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreadChart {
    pub id: String,
    pub name: String,
    pub threads: Vec<Thread>,
}

/// Charts shipped with Kasnak (`kasnak-basic` first).
pub fn builtin_charts() -> Vec<ThreadChart> {
    charts::builtin_charts()
}

/// Perceptual color difference (CIEDE2000, ΔE00). 0 = identical.
pub fn ciede2000(a: Rgb, b: Rgb) -> f64 {
    if a == b {
        return 0.0;
    }
    ciede2000_lab(rgb_to_lab(a), rgb_to_lab(b))
}

/// Index of the closest thread in `chart` to `color`, or `None` if the chart is empty.
pub fn nearest_thread(color: Rgb, chart: &[Thread]) -> Option<usize> {
    nearest_color(color, chart.iter().map(|t| t.color))
}

/// Index of the closest color (CIEDE2000) among `colors`, or `None` if there are none.
/// Ties resolve to the lowest index.
pub fn nearest_color(color: Rgb, colors: impl IntoIterator<Item = Rgb>) -> Option<usize> {
    let lab = rgb_to_lab(color);
    let mut best: Option<(usize, f64)> = None;
    for (i, c) in colors.into_iter().enumerate() {
        let d = if c == color { 0.0 } else { ciede2000_lab(lab, rgb_to_lab(c)) };
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    best.map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_chart_is_first_and_all_ids_unique() {
        let charts = builtin_charts();
        assert_eq!(charts[0].id, CHART_BASIC);
        assert_eq!(charts[0].threads, kasnak_core::defaults::default_palette());
        let mut ids: Vec<_> = charts.iter().map(|c| c.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), charts.len());
        for id in [CHART_BASIC, CHART_EXTENDED, CHART_PEC, CHART_JEF] {
            assert!(chart_by_id(id).is_some(), "{id}");
        }
        assert!(chart_by_id("nope").is_none());
    }

    #[test]
    fn fixed_palettes_have_documented_sizes_and_codes() {
        let pec = pec_palette();
        assert_eq!(pec.len(), 64);
        assert_eq!(pec[0].name, "Prussian Blue");
        assert_eq!(pec[0].color, Rgb::new(0x1a, 0x0a, 0x94));
        assert_eq!(pec[19].name, "Black");
        assert_eq!(pec[19].code.as_deref(), Some("20"));
        assert_eq!(pec_thread(20).unwrap().color, Rgb::new(0, 0, 0));
        assert!(pec_thread(0).is_none() && pec_thread(65).is_none());
        let jef = jef_palette();
        assert_eq!(jef.len(), 78);
        assert_eq!(jef[0].name, "Black");
        assert_eq!(jef[1].color, Rgb::new(255, 255, 255));
        assert_eq!(jef_thread(10).unwrap().color, Rgb::new(255, 0, 0));
        assert!(jef_thread(0).is_none() && jef_thread(79).is_none());
    }

    #[test]
    fn extended_palette_is_well_spread_and_named() {
        let ext = extended_palette();
        assert!((55..=70).contains(&ext.len()), "{}", ext.len());
        for (i, a) in ext.iter().enumerate() {
            assert!(!a.name.is_empty());
            for b in &ext[i + 1..] {
                assert_ne!(a.name, b.name);
                let d = ciede2000(a.color, b.color);
                assert!(d >= 5.0, "{} vs {}: ΔE00 = {d:.2}", a.name, b.name);
            }
        }
    }

    #[test]
    fn nearest_thread_picks_exact_and_close_colors() {
        let pec = pec_palette();
        for (i, t) in pec.iter().enumerate().take(PEC_MATCHABLE) {
            // Exact colors map to themselves (the first entry with that color).
            let n = nearest_thread(t.color, &pec).unwrap();
            assert_eq!(pec[n].color, t.color, "entry {i}");
        }
        let n = nearest_thread(Rgb::new(250, 5, 5), &pec).unwrap();
        assert_eq!(pec[n].name, "Red");
        let n = nearest_thread(Rgb::new(10, 10, 10), &pec).unwrap();
        assert_eq!(pec[n].name, "Black");
        assert_eq!(nearest_thread(Rgb::new(1, 2, 3), &[]), None);
    }

    #[test]
    fn ciede2000_on_rgb_is_symmetric_and_zero_for_equal() {
        let a = Rgb::new(200, 30, 60);
        let b = Rgb::new(30, 200, 60);
        assert_eq!(ciede2000(a, a), 0.0);
        assert!((ciede2000(a, b) - ciede2000(b, a)).abs() < 1e-9);
        assert!(ciede2000(a, b) > 50.0);
    }

    #[test]
    fn default_threads_are_distinct_neighbours() {
        let t = default_threads(80);
        assert_eq!(t.len(), 80);
        assert_eq!(t[0].name, "Royal Blue");
        assert!(t[..9].iter().all(|t| t.name != "White"));
        for w in t.windows(2) {
            assert_ne!(w[0].color, w[1].color);
        }
        assert!(default_threads(0).is_empty());
    }
}
