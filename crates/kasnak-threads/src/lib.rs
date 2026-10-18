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
//! - User charts (CO-05, D-51, module `user`): CSV and `.kasthreads` import
//!   ([`parse_chart_file`], [`parse_chart_csv`], [`parse_kasthreads`]), `.kasthreads` export
//!   ([`write_kasthreads`]), chart lookup over user + built-in charts ([`find_chart`]) and
//!   chart-to-chart conversion tables ([`conversion_table`], CO-06).
//!
//! ## Limits
//! - No brand charts (Madeira, Isacord, …) are bundled (D-18, D-51): users import their own.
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
mod user;

use kasnak_core::{Rgb, Thread};
use serde::{Deserialize, Serialize};

pub use charts::{
    CHART_BASIC, CHART_EXTENDED, CHART_JEF, CHART_PEC, JEF_BRAND, PEC_BRAND, PEC_MATCHABLE, chart_by_id,
    default_threads, extended_palette, jef_palette, jef_thread, pec_palette, pec_thread,
};
pub use color::{
    Lab, PALETTE_KL, ciede2000_lab, ciede2000_lab_weighted, palette_distance_lab, rgb_to_lab, rgb_to_xyz,
    srgb_to_linear, xyz_to_lab,
};
pub use user::{
    ConversionRow, ImportedChart, KASTHREADS_FORMAT, KASTHREADS_VERSION, KasThread, KasThreadsFile,
    MAX_CHART_BYTES, MAX_CHART_THREADS, chart_to_kasthreads, conversion_table, decode_text, find_chart,
    nearest_thread_with_distance, parse_chart_csv, parse_chart_file, parse_kasthreads, user_chart_id,
    write_kasthreads,
};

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

/// Distance for mapping onto fixed format palettes (see [`palette_distance_lab`]).
pub fn palette_distance(a: Rgb, b: Rgb) -> f64 {
    if a == b {
        return 0.0;
    }
    palette_distance_lab(rgb_to_lab(a), rgb_to_lab(b))
}

/// Index of the closest thread of a small **fixed** palette (PEC, JEF) to `color`, using
/// [`palette_distance`] (CIEDE2000 with kL = 2 and no rotation term, which keeps hue when no
/// entry is close).
/// Ties resolve to the lowest index; `None` for an empty chart.
pub fn nearest_palette_thread(color: Rgb, chart: &[Thread]) -> Option<usize> {
    let lab = rgb_to_lab(color);
    let mut best: Option<(usize, f64)> = None;
    for (i, t) in chart.iter().enumerate() {
        let d = if t.color == color { 0.0 } else { palette_distance_lab(lab, rgb_to_lab(t.color)) };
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

    /// HSV of an sRGB color: hue in degrees, saturation and value in 0..=1.
    fn hsv(c: Rgb) -> (f64, f64, f64) {
        let (r, g, b) = (c.r as f64 / 255.0, c.g as f64 / 255.0, c.b as f64 / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d == 0.0 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / d + 2.0)
        } else {
            60.0 * ((r - g) / d + 4.0)
        };
        (h, if max == 0.0 { 0.0 } else { d / max }, max)
    }

    /// Whether a basic color word is plausible for `c` (`None` = word not checked).
    fn word_fits(word: &str, c: Rgb) -> Option<bool> {
        let (h, s, v) = hsv(c);
        let hue = |lo: f64, hi: f64| if lo <= hi { (lo..=hi).contains(&h) } else { h >= lo || h <= hi };
        Some(match word {
            "blue" => s >= 0.1 && hue(170.0, 275.0),
            "yellow" => s >= 0.3 && hue(40.0, 75.0),
            "green" => s >= 0.1 && hue(60.0, 185.0),
            "red" => s >= 0.4 && hue(330.0, 30.0),
            "pink" | "rose" => hue(290.0, 30.0),
            "purple" | "violet" | "lilac" | "lavender" | "magenta" | "fuchsia" => hue(250.0, 340.0),
            "brown" => hue(345.0, 60.0),
            "orange" => s >= 0.5 && hue(5.0, 50.0),
            "gold" => hue(30.0, 60.0),
            "grey" | "gray" | "silver" | "pewter" => s <= 0.25,
            "white" | "ivory" => v >= 0.85 && s <= 0.2,
            "black" => v <= 0.2,
            _ => return None,
        })
    }

    #[test]
    fn chart_names_match_their_colors() {
        // The last basic color word of a name (its head: "Yellow Green" is a green, "Violet Blue"
        // a blue) must describe the RGB value. Catches swapped or shifted names.
        for chart in builtin_charts() {
            for (i, t) in chart.threads.iter().enumerate() {
                let lower = t.name.to_lowercase();
                let words: Vec<&str> = lower.split(|c: char| !c.is_alphabetic()).collect();
                if let Some(ok) = words.iter().rev().find_map(|w| word_fits(w, t.color)) {
                    assert!(
                        ok,
                        "{} entry {} \"{}\" has color {} (hsv {:?})",
                        chart.id,
                        i + 1,
                        t.name,
                        t.color,
                        hsv(t.color)
                    );
                }
            }
        }
        // The checker itself rejects the published (wrong) JEF names 73 and 76.
        assert_eq!(word_fits("blue", Rgb::new(255, 229, 5)), Some(false));
        assert_eq!(word_fits("yellow", Rgb::new(56, 108, 174)), Some(false));
        assert_eq!(word_fits("purple", Rgb::new(107, 224, 0)), Some(false));
    }

    fn pec_name(c: Rgb) -> String {
        let pec = pec_palette();
        pec[nearest_palette_thread(c, &pec[..PEC_MATCHABLE]).unwrap()].name.clone()
    }

    fn jef_name(c: Rgb) -> String {
        let jef = jef_palette();
        jef[nearest_palette_thread(c, &jef).unwrap()].name.clone()
    }

    #[test]
    fn palette_metric_keeps_hue_for_far_matches() {
        // QA case: plain ΔE00 maps royal blue to the dull teal "Peacock Blue".
        let royal = Rgb::new(0x00, 0x47, 0xab);
        assert_eq!(pec_palette()[nearest_thread(royal, &pec_palette()).unwrap()].name, "Peacock Blue");
        assert_eq!(pec_name(royal), "Blue");
        assert_eq!(jef_name(royal), "Navy Blue");
        // Other hue-keeping cases that plain ΔE00 gets wrong.
        assert_eq!(pec_name(Rgb::new(0x6d, 0x20, 0x77)), "Purple");
        assert_eq!(jef_name(Rgb::new(0x6d, 0x20, 0x77)), "Royal Purple");
        assert_eq!(pec_name(Rgb::new(0x1d, 0x3b, 0x26)), "Deep Green"); // not Black
        assert_eq!(pec_name(Rgb::new(0x6a, 0x8a, 0xd8)), "Corn Flower Blue");
        // QA case: red #c8102e → Janome "Dark Brown" is genuine: that entry's RGB (165, 42, 42)
        // is a deep red of almost the same hue (every metric agrees); only the name is surprising.
        let red = Rgb::new(0xc8, 0x10, 0x2e);
        assert_eq!(jef_name(red), "Dark Brown");
        assert!((hsv(red).0 - 360.0).abs().min(hsv(red).0) < 15.0 && hsv(Rgb::new(165, 42, 42)).0 < 1.0);
        assert_eq!(pec_name(red), "Red");
        // Exact palette colors still map to themselves, and close colors keep ΔE00's choice.
        for t in &pec_palette()[..PEC_MATCHABLE] {
            assert_eq!(
                pec_palette()[nearest_palette_thread(t.color, &pec_palette()).unwrap()].color,
                t.color
            );
        }
        for t in jef_palette() {
            assert_eq!(
                jef_palette()[nearest_palette_thread(t.color, &jef_palette()).unwrap()].color,
                t.color
            );
        }
        assert_eq!(pec_name(Rgb::new(250, 5, 5)), "Red");
        assert_eq!(pec_name(Rgb::new(10, 10, 10)), "Black");
        assert_eq!(palette_distance(red, red), 0.0);
    }
}
