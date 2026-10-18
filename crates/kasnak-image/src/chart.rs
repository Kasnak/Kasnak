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
        if chart.threads.is_empty() {
            return Err(Error::Invalid(format!("thread chart \"{id}\" has no threads")));
        }
        let (candidates, palette_metric) = match id {
            kasnak_threads::CHART_PEC => (kasnak_threads::PEC_MATCHABLE.min(chart.threads.len()), true),
            kasnak_threads::CHART_JEF => (chart.threads.len(), true),
            _ => (chart.threads.len(), false),
        };
        Ok(Some(ChartMatcher { threads: chart.threads, candidates, palette_metric }))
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
