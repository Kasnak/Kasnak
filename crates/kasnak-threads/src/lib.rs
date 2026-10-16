//! # kasnak-threads
//!
//! Thread charts and color science (owned by the **formats team**): sRGB ↔ CIELAB,
//! CIEDE2000 distance, nearest-thread matching, built-in charts (including the fixed
//! palettes some machine formats require).
//!
//! Clean-room rule: thread data comes only from manufacturers' public color cards or
//! community contributions — never from other software installations.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`ThreadChart`], [`builtin_charts`], [`ciede2000`], [`nearest_thread`]

use kasnak_core::{Rgb, Thread};
use serde::{Deserialize, Serialize};

/// A named collection of threads (a brand's color card or a machine palette).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThreadChart {
    pub id: String,
    pub name: String,
    pub threads: Vec<Thread>,
}

/// Charts shipped with Kasnak.
pub fn builtin_charts() -> Vec<ThreadChart> {
    vec![ThreadChart {
        id: "kasnak-basic".into(),
        name: "Kasnak basic".into(),
        threads: kasnak_core::defaults::default_palette(),
    }]
}

/// Perceptual color difference (CIEDE2000, ΔE00). 0 = identical.
pub fn ciede2000(a: Rgb, b: Rgb) -> f64 {
    // PLACEHOLDER: Euclidean RGB distance scaled roughly to ΔE. The formats team implements
    // real CIEDE2000.
    let d = |x: u8, y: u8| (x as f64 - y as f64).powi(2);
    (d(a.r, b.r) + d(a.g, b.g) + d(a.b, b.b)).sqrt() / 2.55
}

/// Index of the closest thread in `chart` to `color`, or `None` if the chart is empty.
pub fn nearest_thread(color: Rgb, chart: &[Thread]) -> Option<usize> {
    chart
        .iter()
        .enumerate()
        .min_by(|(_, x), (_, y)| ciede2000(color, x.color).total_cmp(&ciede2000(color, y.color)))
        .map(|(i, _)| i)
}
