//! What the reports print, derived from the design, the planned pattern and the engine's
//! numbers: colour blocks, machine stops with reasons, spools and resolved profiles.

use crate::i18n::{Labels, fill};
use crate::types::{ReportStats, ThreadUsage};
use kasnak_core::defaults::{fabric_by_id, machine_by_id};
use kasnak_core::{
    AppliqueCover, CmdKind, Connector, Design, FabricProfile, Hoop, MachineProfile, StitchKind,
    StitchPattern, Thread,
};

/// One colour block in sewing order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Block {
    /// Palette slot, if known.
    pub(crate) slot: Option<usize>,
    pub(crate) thread: Thread,
    /// Needle number (CO-14), if assigned.
    pub(crate) needle: Option<u8>,
    pub(crate) stitches: usize,
}

/// Kind of a machine stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StopKind {
    /// Thread change (listed as a stop on single-needle machines).
    ColorChange,
    /// `Stop` command.
    Stop,
}

/// One machine stop.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StopRow {
    pub(crate) kind: StopKind,
    /// Needle penetrations sewn before the stop.
    pub(crate) after_stitch: usize,
    /// Block that follows (for colour changes).
    pub(crate) next_block: usize,
    pub(crate) reason: String,
}

/// One spool: thread usage of a palette slot.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Spool {
    pub(crate) slot: Option<usize>,
    pub(crate) thread: Thread,
    pub(crate) needle: Option<u8>,
    pub(crate) stitches: usize,
    /// Top / bobbin metres (`None` when the engine gave no usage).
    pub(crate) top_m: Option<f64>,
    pub(crate) bobbin_m: Option<f64>,
}

/// Needle of a palette slot (1-based; 0 = not assigned).
pub(crate) fn needle(design: &Design, slot: Option<usize>) -> Option<u8> {
    slot.and_then(|s| design.settings.needles.get(s).copied()).filter(|n| *n > 0)
}

/// The palette to show (the engine's, else the design's colorway palette).
pub(crate) fn palette(design: &Design, stats: &ReportStats, colorway: Option<usize>) -> Vec<Thread> {
    if stats.palette.is_empty() { design.colorway_palette(colorway) } else { stats.palette.clone() }
}

/// Palette slot of every colour block, by matching block threads to `palette` (then to the
/// main palette). Unmatched blocks (e.g. imported stitches) get `None`.
pub(crate) fn match_block_slots(
    design: &Design,
    pattern: &StitchPattern,
    palette: &[Thread],
) -> Vec<Option<usize>> {
    let n = pattern.color_change_count() + 1;
    (0..n)
        .map(|i| {
            let t = pattern.threads.get(i)?;
            palette.iter().position(|p| p == t).or_else(|| design.palette.iter().position(|p| p == t))
        })
        .collect()
}

/// Colour blocks of the pattern with their threads (from `palette` by slot when known).
pub(crate) fn blocks(
    design: &Design,
    pattern: &StitchPattern,
    stats: &ReportStats,
    palette: &[Thread],
) -> Vec<Block> {
    let slots = if stats.block_slots.is_empty() {
        match_block_slots(design, pattern, palette)
    } else {
        stats.block_slots.clone()
    };
    // Stitches per block; block `i` follows the `i`-th colour change (empty blocks included so
    // indices match the colour changes).
    let mut counts = vec![0usize; pattern.color_change_count() + 1];
    let mut bi = 0;
    for c in &pattern.commands {
        match c.kind {
            CmdKind::Stitch => counts[bi] += 1,
            CmdKind::ColorChange => bi += 1,
            CmdKind::End => break,
            _ => {}
        }
    }
    // A trailing block without stitches is not a colour to sew.
    while counts.last() == Some(&0) {
        counts.pop();
    }
    counts
        .into_iter()
        .enumerate()
        .map(|(i, stitches)| {
            let slot = slots.get(i).copied().flatten();
            let thread = slot
                .and_then(|s| palette.get(s).cloned())
                .or_else(|| pattern.threads.get(i).cloned())
                .unwrap_or_default();
            Block { slot, needle: needle(design, slot), thread, stitches }
        })
        .collect()
}

/// Expected reasons of `Stop` commands, from the design's objects in sewing order.
fn expected_stop_reasons(design: &Design, l: &Labels) -> Vec<String> {
    let objects: Vec<_> = design.objects.iter().filter(|o| o.visible).collect();
    let mut out = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        if let StitchKind::Applique(p) = &o.stitch {
            if p.cut_line {
                out.push(l.stop_cut_out.to_string());
            }
            out.push(l.stop_place.to_string());
            if p.stops && p.cover != AppliqueCover::None {
                out.push(l.stop_trim_fabric.to_string());
            }
        }
        // A stop connector pauses after the object unless it is the last one or a thread change
        // follows (the colour change stops the machine anyway).
        if o.connector == Connector::Stop
            && let Some(next) = objects.get(i + 1)
        {
            let same = design.palette.get(o.thread) == design.palette.get(next.thread);
            if same {
                out.push(l.stop_pause.to_string());
            }
        }
    }
    out
}

/// Machine stops in sewing order. Colour changes are included when `with_changes` (single-
/// needle machines stop for every thread change).
pub(crate) fn stops(
    design: &Design,
    pattern: &StitchPattern,
    blocks: &[Block],
    l: &Labels,
    with_changes: bool,
) -> Vec<StopRow> {
    let n_stops = pattern.stop_count();
    let expected = expected_stop_reasons(design, l);
    let reasons_known = expected.len() == n_stops;
    let mut out = Vec::new();
    let (mut stitches, mut block, mut stop_i) = (0usize, 0usize, 0usize);
    for c in &pattern.commands {
        match c.kind {
            CmdKind::Stitch => stitches += 1,
            CmdKind::ColorChange => {
                block += 1;
                if with_changes {
                    let t = blocks.get(block).map(|b| thread_label(&b.thread, b.slot, l)).unwrap_or_default();
                    out.push(StopRow {
                        kind: StopKind::ColorChange,
                        after_stitch: stitches,
                        next_block: block,
                        reason: fill(l.stop_change, &[("t", &t)]),
                    });
                }
            }
            CmdKind::Stop => {
                let reason =
                    if reasons_known { expected[stop_i].clone() } else { l.stop_generic.to_string() };
                stop_i += 1;
                out.push(StopRow { kind: StopKind::Stop, after_stitch: stitches, next_block: block, reason });
            }
            CmdKind::End => break,
            _ => {}
        }
    }
    out
}

/// "Royal Blue (Madeira 1842)" style label of a thread.
pub(crate) fn thread_label(t: &Thread, slot: Option<usize>, l: &Labels) -> String {
    let name = if t.name.trim().is_empty() {
        fill(l.unknown_thread, &[("n", &slot.map_or("?".to_string(), |s| (s + 1).to_string()))])
    } else {
        t.name.trim().to_string()
    };
    match code_label(t) {
        Some(code) => format!("{name} ({code})"),
        None => name,
    }
}

/// "Madeira Polyneon 1842" (brand + code), if any.
pub(crate) fn code_label(t: &Thread) -> Option<String> {
    let parts: Vec<&str> = [t.brand.as_deref(), t.code.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// Spools in order of first use: from the engine's thread usage, else aggregated from blocks.
pub(crate) fn spools(
    design: &Design,
    blocks: &[Block],
    usage: &[ThreadUsage],
    palette: &[Thread],
) -> Vec<Spool> {
    if !usage.is_empty() {
        return usage
            .iter()
            .map(|u| Spool {
                slot: Some(u.thread),
                thread: palette.get(u.thread).cloned().unwrap_or_default(),
                needle: needle(design, Some(u.thread)),
                stitches: u.stitches,
                top_m: Some(u.top_m),
                bobbin_m: Some(u.bobbin_m),
            })
            .collect();
    }
    let mut out: Vec<Spool> = Vec::new();
    for b in blocks {
        let same = |s: &&mut Spool| match (s.slot, b.slot) {
            (Some(a), Some(c)) => a == c,
            _ => s.thread == b.thread,
        };
        if let Some(s) = out.iter_mut().find(|s| same(s)) {
            s.stitches += b.stitches;
        } else {
            out.push(Spool {
                slot: b.slot,
                thread: b.thread.clone(),
                needle: b.needle,
                stitches: b.stitches,
                top_m: None,
                bobbin_m: None,
            });
        }
    }
    out
}

/// The design's machine: its `custom_machine` when selected, else the built-in profile.
pub(crate) fn resolve_machine(design: &Design) -> Option<MachineProfile> {
    let s = &design.settings;
    s.custom_machine.clone().filter(|m| m.id == s.machine).or_else(|| machine_by_id(&s.machine))
}

/// The chosen hoop: the design's `custom_hoop` when selected, else one of the machine's hoops.
pub(crate) fn resolve_hoop(design: &Design, machine: Option<&MachineProfile>) -> Option<Hoop> {
    let id = design.settings.hoop.as_ref()?;
    design
        .settings
        .custom_hoop
        .clone()
        .filter(|h| &h.id == id)
        .or_else(|| machine.and_then(|m| m.hoops.iter().find(|h| &h.id == id).cloned()))
}

/// The design's fabric: its `custom_fabric` when selected, else the built-in profile.
pub(crate) fn resolve_fabric(design: &Design) -> Option<FabricProfile> {
    let s = &design.settings;
    s.custom_fabric.clone().filter(|f| f.id == s.fabric).or_else(|| fabric_by_id(&s.fabric))
}

impl ReportStats {
    /// Everything derivable from the design and the planned pattern: needle-drop size, counts,
    /// the colorway palette, block slots (matched by thread), and the machine, hoop and fabric
    /// resolved with the D-44 rules. `estimated_seconds` stays 0 and `thread_usage` empty: the
    /// engine fills them with its own models.
    pub fn from_pattern(design: &Design, pattern: &StitchPattern, colorway: Option<usize>) -> ReportStats {
        let b = kasnak_render::needle_bounds(pattern);
        let (width_mm, height_mm) = if b.is_empty() { (0.0, 0.0) } else { (b.width(), b.height()) };
        let palette = design.colorway_palette(colorway);
        let block_slots = match_block_slots(design, pattern, &palette);
        let machine = resolve_machine(design);
        let hoop = resolve_hoop(design, machine.as_ref());
        ReportStats {
            width_mm,
            height_mm,
            stitch_count: pattern.stitch_count(),
            jump_count: pattern.jump_count(),
            trim_count: pattern.trim_count(),
            color_changes: pattern.color_change_count(),
            stops: pattern.stop_count(),
            estimated_seconds: 0.0,
            palette,
            block_slots,
            thread_usage: Vec::new(),
            hoop,
            machine,
            fabric: resolve_fabric(design),
            guides: Vec::new(),
            roster: None,
            hoopings: Vec::new(),
            fabrics: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::labels;
    use crate::types::Language;
    use kasnak_core::{AppliqueParams, Colorway, Object, Path, Rgb, Shape, StitchCmd};

    fn t(r: u8, name: &str) -> Thread {
        Thread::new(Rgb::new(r, 0, 0), name)
    }

    fn pattern(blocks: &[(usize, usize)], threads: Vec<Thread>, stops_in: usize) -> StitchPattern {
        let mut commands = Vec::new();
        for (bi, &(_, n)) in blocks.iter().enumerate() {
            if bi > 0 {
                commands.push(StitchCmd::new(0.0, 0.0, CmdKind::ColorChange));
            }
            for k in 0..n {
                commands.push(StitchCmd::new(k as f64, bi as f64, CmdKind::Stitch));
                if bi == stops_in && k == n / 2 {
                    commands.push(StitchCmd::new(k as f64, bi as f64, CmdKind::Stop));
                }
            }
        }
        commands.push(StitchCmd::new(0.0, 0.0, CmdKind::End));
        StitchPattern { commands, threads, name: String::new() }
    }

    #[test]
    fn blocks_slots_and_colorways() {
        let mut d = Design::new();
        d.palette = vec![t(1, "Red"), t(2, "Blue"), t(3, "Green")];
        d.settings.needles = vec![3, 0, 5];
        d.colorways = vec![Colorway {
            name: "Alt".into(),
            threads: vec![None, Some(t(9, "Navy"))],
            fabric_color: None,
        }];
        let p = pattern(&[(0, 4), (1, 6), (0, 2)], vec![t(1, "Red"), t(2, "Blue"), t(1, "Red")], 99);
        let stats = ReportStats::from_pattern(&d, &p, None);
        assert_eq!(stats.block_slots, vec![Some(0), Some(1), Some(0)]);
        assert_eq!((stats.stitch_count, stats.color_changes, stats.width_mm), (12, 2, 5.0));
        let bl = blocks(&d, &p, &stats, &stats.palette);
        assert_eq!(bl.len(), 3);
        assert_eq!((bl[0].needle, bl[1].needle, bl[1].stitches), (Some(3), None, 6));
        // The colorway palette replaces slot 1 even though the pattern has the main threads.
        let alt = ReportStats::from_pattern(&d, &p, Some(0));
        let bl = blocks(&d, &p, &alt, &alt.palette);
        assert_eq!(bl[1].thread.name, "Navy");
        let sp = spools(&d, &bl, &[], &alt.palette);
        assert_eq!(sp.len(), 2);
        assert_eq!((sp[0].stitches, sp[0].top_m), (6, None));
        let usage = [ThreadUsage { thread: 1, stitches: 6, top_m: 2.5, bobbin_m: 0.8 }];
        let sp = spools(&d, &bl, &usage, &alt.palette);
        assert_eq!((sp[0].thread.name.as_str(), sp[0].top_m), ("Navy", Some(2.5)));
    }

    #[test]
    fn stops_get_reasons_from_appliques() {
        let l = labels(Language::En);
        let mut d = Design::new();
        d.palette = vec![t(1, "Red"), t(2, "Blue")];
        let mut app = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 10.0, 10.0) },
            StitchKind::Applique(AppliqueParams::default()),
            0,
        );
        app.connector = Connector::Auto;
        d.objects = vec![app];
        let mut p = pattern(&[(0, 10), (1, 10)], vec![t(1, "Red"), t(2, "Blue")], 0);
        // Second stop in the same block.
        p.commands.insert(8, StitchCmd::new(0.0, 0.0, CmdKind::Stop));
        let stats = ReportStats::from_pattern(&d, &p, None);
        let bl = blocks(&d, &p, &stats, &stats.palette);
        let rows = stops(&d, &p, &bl, l, true);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].reason, l.stop_place);
        assert_eq!(rows[1].reason, l.stop_trim_fabric);
        assert_eq!(rows[2].kind, StopKind::ColorChange);
        assert!(rows[2].reason.contains("Blue"));
        assert_eq!(rows[2].after_stitch, 10);
        // Without colour changes (multi-needle) only the stops remain.
        assert_eq!(stops(&d, &p, &bl, l, false).len(), 2);
        // Unknown origin: a generic reason.
        d.objects.clear();
        assert_eq!(stops(&d, &p, &bl, l, false)[0].reason, l.stop_generic);
    }

    #[test]
    fn profiles_resolve() {
        let mut d = Design::new();
        let stats = ReportStats::from_pattern(&d, &StitchPattern::default(), None);
        assert_eq!(stats.machine.as_ref().map(|m| m.id.as_str()), Some("generic-vp3"));
        assert_eq!(stats.fabric.as_ref().map(|f| f.id.as_str()), Some("woven-cotton"));
        assert!(stats.hoop.is_none());
        assert_eq!((stats.width_mm, stats.height_mm), (0.0, 0.0));
        let m = stats.machine.unwrap();
        d.settings.hoop = Some(m.hoops[0].id.clone());
        assert_eq!(
            ReportStats::from_pattern(&d, &StitchPattern::default(), None).hoop,
            Some(m.hoops[0].clone())
        );
        d.settings.custom_hoop = Some(Hoop::new("mine", "Mine", 50.0, 60.0));
        d.settings.hoop = Some("mine".into());
        assert_eq!(resolve_hoop(&d, None).map(|h| h.width), Some(50.0));
    }
}
