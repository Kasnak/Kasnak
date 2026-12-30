//! Matching digitized colors to a thread chart (wave K1, AD-05).
//!
//! With `AutoDigitizeOptions::thread_chart` set, every color cluster is matched to its
//! nearest thread of that chart (`kasnak-threads`: CIEDE2000 for brand / Kasnak charts, the
//! hue-keeping palette metric for the fixed machine palettes PEC and JEF, as the file writers
//! do). Clusters that land on the same thread are merged *before* segmentation, so they become
//! one region instead of two touching regions of the same thread. The color heuristics keep
//! working on the image colors; only the returned threads (color, name, brand, code) come from
//! the chart.

use crate::color::{Lab, lab_to_rgb};
use crate::quantize::{BG, Quantized};
use kasnak_core::{Error, Result, Thread};
use kasnak_threads::ThreadChart;

/// A thread chart ready for matching.
#[derive(Clone)]
pub(crate) struct ChartMatcher {
    pub threads: Vec<Thread>,
    /// Entries that may be matched (PEC: the first 61; the rest are special entries).
    candidates: usize,
    /// Use the palette metric (fixed machine palettes) instead of plain CIEDE2000.
    palette_metric: bool,
}

impl ChartMatcher {
    /// The chart for `thread_chart` (`None` or an empty id = no matching). Unknown ids are an
    /// error that lists the known charts.
    pub fn from_id(id: Option<&str>) -> Result<Option<ChartMatcher>> {
        let Some(id) = id.map(str::trim).filter(|s| !s.is_empty()) else { return Ok(None) };
        let Some(chart) = kasnak_threads::chart_by_id(id) else {
            let known: Vec<String> = kasnak_threads::builtin_charts().into_iter().map(|c| c.id).collect();
            return Err(Error::Invalid(format!(
                "unknown thread chart \"{id}\" (known: {})",
                known.join(", ")
            )));
        };
        ChartMatcher::from_chart(&chart).map(Some)
    }

    /// A resolved chart (built-in or the user's own): CIEDE2000, or the palette metric for
    /// the fixed machine palettes (ids `brother-pec`, `janome-jef`). A chart without threads
    /// is an error.
    pub fn from_chart(chart: &ThreadChart) -> Result<ChartMatcher> {
        if chart.threads.is_empty() {
            return Err(Error::Invalid(format!("thread chart \"{}\" has no threads", chart.id)));
        }
        let (candidates, palette_metric) = match chart.id.as_str() {
            kasnak_threads::CHART_PEC => (kasnak_threads::PEC_MATCHABLE.min(chart.threads.len()), true),
            kasnak_threads::CHART_JEF => (chart.threads.len(), true),
            _ => (chart.threads.len(), false),
        };
        Ok(ChartMatcher { threads: chart.threads.clone(), candidates, palette_metric })
    }

    /// The chart to match: `chart` when given (the options' id is then ignored), else the
    /// built-in chart named by `thread_chart`.
    pub fn resolve(id: Option<&str>, chart: Option<&ThreadChart>) -> Result<Option<ChartMatcher>> {
        match chart {
            Some(c) => ChartMatcher::from_chart(c).map(Some),
            None => ChartMatcher::from_id(id),
        }
    }

    /// Index of the chart thread nearest to `c`.
    pub fn nearest(&self, c: Lab) -> usize {
        let rgb = lab_to_rgb(c);
        let pool = &self.threads[..self.candidates];
        let i = if self.palette_metric {
            kasnak_threads::nearest_palette_thread(rgb, pool)
        } else {
            kasnak_threads::nearest_thread(rgb, pool)
        };
        i.unwrap_or(0)
    }

    /// Index of the chart thread nearest to `c` among those at least `min_de00` from `other`.
    #[cfg(any(feature = "portrait-model", test))]
    pub fn nearest_apart(&self, c: Lab, other: Lab, min_de00: f64) -> Option<usize> {
        use crate::color::ciede2000;
        let lab = |i: usize| crate::color::rgb8_to_lab(self.threads[i].color);
        let far = (0..self.candidates).filter(|&i| ciede2000(lab(i), other) >= min_de00);
        far.min_by(|&a, &b| ciede2000(lab(a), c).total_cmp(&ciede2000(lab(b), c)))
    }

    /// Merge the clusters of `q` that match the same thread (pixel-weighted mean color, first
    /// cluster's position); labels are renumbered.
    pub fn merge_clusters(&self, q: &mut Quantized) {
        let n = q.centers.len();
        let thread: Vec<usize> = q.centers.iter().map(|&c| self.nearest(c)).collect();
        let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
        let mut new_of = vec![0u16; n];
        for i in 0..n {
            let g = match groups.iter().position(|(t, _)| *t == thread[i]) {
                Some(g) => g,
                None => {
                    groups.push((thread[i], Vec::new()));
                    groups.len() - 1
                }
            };
            groups[g].1.push(i);
            new_of[i] = g as u16;
        }
        if groups.len() == n {
            return;
        }
        let mut counts = vec![0f64; n];
        for &l in &q.labels {
            if l != BG {
                counts[l as usize] += 1.0;
            }
        }
        q.centers = groups
            .iter()
            .map(|(_, members)| {
                let total: f64 = members.iter().map(|&i| counts[i]).sum();
                if total <= 0.0 {
                    return q.centers[members[0]];
                }
                let (mut l, mut a, mut b) = (0f64, 0f64, 0f64);
                for &i in members {
                    let (c, w) = (q.centers[i], counts[i] / total);
                    l += c.l as f64 * w;
                    a += c.a as f64 * w;
                    b += c.b as f64 * w;
                }
                Lab::new(l as f32, a as f32, b as f32)
            })
            .collect();
        for l in &mut q.labels {
            if *l != BG {
                *l = new_of[*l as usize];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::rgb8_to_lab;
    use kasnak_core::Rgb;

    #[test]
    fn unknown_and_empty_chart_ids() {
        assert!(ChartMatcher::from_id(None).unwrap().is_none());
        assert!(ChartMatcher::from_id(Some("  ")).unwrap().is_none());
        let e = ChartMatcher::from_id(Some("madeira-classic")).err().unwrap().to_string();
        assert!(e.contains("madeira-classic") && e.contains("kasnak-basic"), "{e}");
        let m = ChartMatcher::from_id(Some("brother-pec")).unwrap().unwrap();
        assert_eq!(m.candidates, kasnak_threads::PEC_MATCHABLE);
    }

    #[test]
    fn user_charts_are_used_as_given() {
        let user = ThreadChart {
            id: "my-cones".into(),
            name: "My cones".into(),
            threads: vec![
                Thread::new(Rgb::new(200, 0, 0), "Cone red"),
                Thread::new(Rgb::new(0, 0, 200), "Cone blue"),
            ],
        };
        let m = ChartMatcher::resolve(Some("nope"), Some(&user)).unwrap().unwrap();
        assert_eq!(m.threads, user.threads, "the id in the options is ignored");
        assert_eq!(m.nearest(rgb8_to_lab(Rgb::new(220, 30, 30))), 0);
        let empty = ThreadChart { id: "x".into(), name: "x".into(), threads: vec![] };
        assert!(ChartMatcher::resolve(None, Some(&empty)).is_err());
        assert!(ChartMatcher::resolve(Some("nope"), None).is_err());
        assert!(ChartMatcher::resolve(None, None).unwrap().is_none());
    }

    #[test]
    fn clusters_on_one_thread_merge() {
        let m = ChartMatcher::from_id(Some("kasnak-basic")).unwrap().unwrap();
        // Two reds and a blue; the reds both match the basic red.
        let mut q = Quantized {
            labels: vec![0, 0, 0, 1, 2, BG, 2],
            centers: vec![
                rgb8_to_lab(Rgb::new(230, 20, 20)),
                rgb8_to_lab(Rgb::new(30, 60, 200)),
                rgb8_to_lab(Rgb::new(200, 30, 40)),
            ],
        };
        let red = m.nearest(q.centers[0]);
        assert_eq!(m.nearest(q.centers[2]), red);
        m.merge_clusters(&mut q);
        assert_eq!(q.centers.len(), 2);
        assert_eq!(q.labels, vec![0, 0, 0, 1, 0, BG, 0]);
        assert_eq!(m.nearest(q.centers[0]), red);
    }
}
