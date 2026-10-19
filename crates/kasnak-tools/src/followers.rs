//! Palette followers (D-49, CO-10, CO-14), a port of the app's `withPaletteFollowers`
//! (`packages/ui/src/production/palette.ts`): when a tool's commands change the palette's slot
//! structure (remove unused threads, a raw palette edit …) and the design has colorways or a
//! needle map, the matching `SetColorways` / needle map goes into the same batch, so every tool
//! call stays one consistent undo step — exactly as every command of the app does.

use kasnak_core::{Colorway, Command, Design, ObjectId, Thread};
use std::collections::{HashMap, HashSet};

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

/// Same thread: colour, name, brand and code (case and spaces around ignored), as the app.
pub(crate) fn same_thread(a: &Thread, b: &Thread) -> bool {
    a.color == b.color
        && norm(&a.name) == norm(&b.name)
        && norm(a.brand.as_deref().unwrap_or("")) == norm(b.brand.as_deref().unwrap_or(""))
        && norm(a.code.as_deref().unwrap_or("")) == norm(b.code.as_deref().unwrap_or(""))
}

/// Overrides trimmed to the palette and without trailing "same" entries; an override equal to
/// the palette thread becomes `None` (the app's `normalizeThreads`).
pub(crate) fn normalize_threads(threads: &[Option<Thread>], palette: &[Thread]) -> Vec<Option<Thread>> {
    let mut out: Vec<Option<Thread>> = palette
        .iter()
        .enumerate()
        .map(|(i, p)| match threads.get(i).cloned().flatten() {
            Some(t) if !same_thread(&t, p) => Some(t),
            _ => None,
        })
        .collect();
    while matches!(out.last(), Some(None)) {
        out.pop();
    }
    out
}

/// Needle map without trailing zeros.
pub(crate) fn trim_needles(mut n: Vec<u8>) -> Vec<u8> {
    while n.last() == Some(&0) {
        n.pop();
    }
    n
}

fn flatten(cmds: &[Command], out: &mut Vec<Command>) {
    for c in cmds {
        match c {
            Command::Batch { commands, .. } => flatten(commands, out),
            other => out.push(other.clone()),
        }
    }
}

/// Where each slot of the new palette came from (index into the old palette, `None` = a new
/// thread), or `None` when the commands do not set the palette. Same-thread slots are matched
/// in order; objects moved by the same commands break ties; a same-length palette with no
/// object changing its slot is a recolour and keeps its indices.
fn palette_sources(d: &Design, flat: &[Command]) -> Option<Vec<Option<usize>>> {
    let next = flat.iter().rev().find_map(|c| match c {
        Command::SetPalette { palette } => Some(palette.clone()),
        _ => None,
    })?;
    let old = &d.palette;
    let before: HashMap<ObjectId, usize> = d.objects.iter().map(|o| (o.id, o.thread)).collect();
    let mut votes: HashSet<(usize, usize)> = HashSet::new();
    let mut moves = false;
    for c in flat {
        if let Command::UpdateObject { object } = c
            && let Some(was) = before.get(&object.id)
        {
            if *was != object.thread {
                moves = true;
            }
            votes.insert((*was, object.thread));
        }
    }
    if next.len() == old.len() && !moves {
        return Some((0..next.len()).map(Some).collect());
    }
    let mut used: HashSet<usize> = HashSet::new();
    let mut sources: Vec<Option<usize>> = vec![None; next.len()];
    let mut last: Option<usize> = None;
    for (j, t) in next.iter().enumerate() {
        let candidates: Vec<usize> =
            (0..old.len()).filter(|i| !used.contains(i) && same_thread(&old[*i], t)).collect();
        if candidates.is_empty() {
            continue;
        }
        let voted: Vec<usize> = candidates.iter().copied().filter(|i| votes.contains(&(*i, j))).collect();
        let pick = if voted.len() == 1 {
            voted[0]
        } else {
            candidates.iter().copied().find(|i| last.is_none_or(|l| *i > l)).unwrap_or(candidates[0])
        };
        sources[j] = Some(pick);
        used.insert(pick);
        last = Some(pick);
    }
    if next.len() == old.len() {
        // Edited threads keep their place (a recolour is not a move).
        for (j, src) in sources.iter_mut().enumerate() {
            if src.is_none() && !used.contains(&j) {
                *src = Some(j);
                used.insert(j);
            }
        }
    }
    Some(sources)
}

/// Colorways for the new palette.
pub(crate) fn remap_colorways(
    list: &[Colorway],
    sources: &[Option<usize>],
    next: &[Thread],
) -> Vec<Colorway> {
    list.iter()
        .map(|cw| {
            let threads: Vec<Option<Thread>> =
                sources.iter().map(|s| s.and_then(|s| cw.threads.get(s).cloned().flatten())).collect();
            Colorway { threads: normalize_threads(&threads, next), ..cw.clone() }
        })
        .collect()
}

/// Needle map for the new palette (0 = unassigned).
pub(crate) fn remap_needles(needles: &[u8], sources: &[Option<usize>]) -> Vec<u8> {
    trim_needles(sources.iter().map(|s| s.and_then(|s| needles.get(s).copied()).unwrap_or(0)).collect())
}

/// `cmds` plus the colorway / needle updates a palette structure change needs (appended to the
/// same list). Unchanged when the commands already set them, do not touch the palette, or the
/// design has neither colorways nor a needle map.
pub(crate) fn with_palette_followers(d: &Design, mut cmds: Vec<Command>) -> Vec<Command> {
    let has_cw = !d.colorways.is_empty();
    let has_needles = !d.settings.needles.is_empty();
    if !has_cw && !has_needles {
        return cmds;
    }
    let mut flat = Vec::new();
    flatten(&cmds, &mut flat);
    if !flat.iter().any(|c| matches!(c, Command::SetPalette { .. })) {
        return cmds;
    }
    let Some(sources) = palette_sources(d, &flat) else { return cmds };
    let identity = sources.len() == d.palette.len() && sources.iter().enumerate().all(|(j, s)| *s == Some(j));
    if identity {
        return cmds;
    }
    let next = flat
        .iter()
        .rev()
        .find_map(|c| match c {
            Command::SetPalette { palette } => Some(palette.clone()),
            _ => None,
        })
        .unwrap_or_default();
    if has_cw && !flat.iter().any(|c| matches!(c, Command::SetColorways { .. })) {
        let colorways = remap_colorways(&d.colorways, &sources, &next);
        if colorways != d.colorways {
            cmds.push(Command::SetColorways { colorways });
        }
    }
    if has_needles {
        let base = flat
            .iter()
            .rev()
            .find_map(|c| match c {
                Command::SetSettings { settings } => Some(settings.clone()),
                _ => None,
            })
            .unwrap_or_else(|| d.settings.clone());
        // A command that sets its own needle map wins.
        let needles = remap_needles(&d.settings.needles, &sources);
        if base.needles == d.settings.needles && needles != d.settings.needles {
            let mut settings = base;
            settings.needles = needles;
            cmds.push(Command::SetSettings { settings });
        }
    }
    cmds
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{FillParams, Object, Path, Rgb, Shape, StitchKind};

    fn t(hex: &str, name: &str) -> Thread {
        Thread::new(Rgb::from_hex(hex).unwrap(), name)
    }

    #[test]
    fn removing_a_slot_moves_colorways_and_needles() {
        let mut d = Design::new();
        d.palette = vec![t("#ff0000", "Red"), t("#00ff00", "Green"), t("#0000ff", "Blue")];
        let o = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 5.0, 5.0) },
            StitchKind::Fill(FillParams::default()),
            2,
        );
        d.objects.push(o.clone());
        d.colorways.push(Colorway {
            name: "Navy".into(),
            threads: vec![None, Some(t("#111111", "Dark")), Some(t("#000080", "Navy"))],
            fabric_color: None,
        });
        d.settings.needles = vec![1, 2, 3];
        // Remove "Green" (slot 1): the object moves 2 → 1.
        let mut moved = o.clone();
        moved.thread = 1;
        let cmds = vec![
            Command::UpdateObject { object: moved },
            Command::SetPalette { palette: vec![t("#ff0000", "Red"), t("#0000ff", "Blue")] },
        ];
        let out = with_palette_followers(&d, cmds);
        let cw = out.iter().find_map(|c| match c {
            Command::SetColorways { colorways } => Some(colorways.clone()),
            _ => None,
        });
        assert_eq!(cw.unwrap()[0].threads, vec![None, Some(t("#000080", "Navy"))]);
        let needles = out.iter().find_map(|c| match c {
            Command::SetSettings { settings } => Some(settings.needles.clone()),
            _ => None,
        });
        assert_eq!(needles.unwrap(), vec![1, 3]);
        // A recolour (same length, no moves) changes nothing.
        let recolour = vec![Command::SetPalette {
            palette: vec![t("#ff0000", "Red"), t("#00ff00", "Lime"), t("#0000ff", "Blue")],
        }];
        assert_eq!(with_palette_followers(&d, recolour.clone()), recolour);
    }
}
