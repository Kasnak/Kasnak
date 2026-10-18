//! Shared helpers for the integration tests: deterministic RNG, test designs and the
//! canonical form used to compare a written-then-read pattern with the original.
#![allow(dead_code)]

use kasnak_core::{CmdKind, MachineProfile, Rgb, StitchCmd, StitchPattern, Thread, TrimMode};
use kasnak_formats::Format;

/// xorshift64* — deterministic, no dependencies.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    pub fn f(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn byte(&mut self) -> u8 {
        self.next() as u8
    }
}

/// Formats Kasnak writes (the round-trip tests run on these).
pub fn writable() -> impl Iterator<Item = Format> {
    Format::ALL.into_iter().filter(|f| f.can_write())
}

pub fn machine_for(format: Format) -> MachineProfile {
    let id = match format {
        Format::Dst => "generic-dst",
        Format::Vp3 => "pfaff-creative-1.5",
        Format::Pes => "generic-pes",
        Format::Jef => "generic-jef",
        Format::Exp => "generic-exp",
        Format::Tap | Format::U01 => "generic-dst",
        Format::Sew => "generic-jef",
    };
    kasnak_core::defaults::machine_by_id(id).expect("builtin machine")
}

pub fn with_trim(mut m: MachineProfile, t: TrimMode) -> MachineProfile {
    m.trim_mode = t;
    m
}

/// Colors that are exact entries of both fixed palettes would be ideal; instead each format
/// test compares against the palette's nearest color. These are distinct, saturated colors.
pub fn test_threads(n: usize) -> Vec<Thread> {
    let base = [
        ("Red", Rgb::new(236, 0, 0)),
        ("Blue", Rgb::new(15, 117, 255)),
        ("Black", Rgb::new(0, 0, 0)),
        ("Yellow", Rgb::new(255, 230, 0)),
        ("Teal Green", Rgb::new(0, 147, 76)),
        ("White", Rgb::new(240, 240, 240)),
        ("Magenta", Rgb::new(204, 72, 171)),
        ("Dark Brown", Rgb::new(105, 38, 13)),
    ];
    (0..n)
        .map(|i| {
            let (name, c) = base[i % base.len()];
            let mut t = Thread::new(c, name);
            if i % 2 == 0 {
                t.brand = Some("Test Brand".into());
                t.code = Some(format!("T{i:03}"));
            }
            t
        })
        .collect()
}

pub fn cmd(k: CmdKind, x: f64, y: f64) -> StitchCmd {
    StitchCmd::new(x, y, k)
}

/// A random but well-formed design: several objects of short stitches, travels between them
/// (optionally trimmed), color changes and stops. `max_travel` bounds the distance between
/// objects (DST reads ≥ 3 consecutive jump records as a trim, so DST tests keep travel short).
pub fn random_design(seed: u64, max_travel: f64, with_trims: bool) -> StitchPattern {
    let mut r = Rng::new(seed);
    let mut cmds = Vec::new();
    let colors = 1 + r.below(4) as usize;
    let mut pos = (r.f(-20.0, 20.0), r.f(-20.0, 20.0));
    cmds.push(cmd(CmdKind::Jump, pos.0, pos.1));
    for c in 0..colors {
        if c > 0 {
            cmds.push(cmd(CmdKind::ColorChange, pos.0, pos.1));
        }
        let objects = 1 + r.below(3);
        for o in 0..objects {
            if o > 0 || c > 0 {
                // Travel to the next object.
                if with_trims && r.below(2) == 0 {
                    cmds.push(cmd(CmdKind::Trim, pos.0, pos.1));
                }
                let ang = r.f(0.0, std::f64::consts::TAU);
                let d = r.f(1.0, max_travel);
                pos =
                    ((pos.0 + d * ang.cos()).clamp(-45.0, 45.0), (pos.1 + d * ang.sin()).clamp(-45.0, 45.0));
                cmds.push(cmd(CmdKind::Jump, pos.0, pos.1));
                if r.below(5) == 0 {
                    cmds.push(cmd(CmdKind::Stop, pos.0, pos.1));
                }
            }
            let stitches = 1 + r.below(40);
            cmds.push(cmd(CmdKind::Stitch, pos.0, pos.1));
            for _ in 0..stitches {
                let ang = r.f(0.0, std::f64::consts::TAU);
                let d = r.f(0.0, 6.0);
                pos =
                    ((pos.0 + d * ang.cos()).clamp(-48.0, 48.0), (pos.1 + d * ang.sin()).clamp(-48.0, 48.0));
                cmds.push(cmd(CmdKind::Stitch, pos.0, pos.1));
            }
        }
    }
    if with_trims {
        cmds.push(cmd(CmdKind::Trim, pos.0, pos.1));
    }
    cmds.push(cmd(CmdKind::End, pos.0, pos.1));
    StitchPattern { commands: cmds, threads: test_threads(colors), name: format!("T{seed}") }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum COp {
    Stitch(i64, i64),
    Jump(i64, i64),
    Trim,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CSlot {
    pub thread: Thread,
    pub ops: Vec<COp>,
}

fn units(v: f64) -> i64 {
    (v * 10.0).round() as i64
}

/// Canonical form of a pattern, mirroring the writers' documented normalisation:
/// color slots (split at ColorChange / Stop, slots without stitches dropped), merged jumps,
/// an explicit jump before a stitch that starts a new thread segment away from the current
/// position, trims only after the first stitch of a slot (and only if `trims`).
pub fn canonical(p: &StitchPattern, trims: bool) -> Vec<CSlot> {
    let mut raw: Vec<(usize, Vec<StitchCmd>)> = vec![(0, Vec::new())];
    let mut t = 0usize;
    for c in &p.commands {
        match c.kind {
            CmdKind::ColorChange => {
                t += 1;
                raw.push((t, Vec::new()));
            }
            CmdKind::Stop => raw.push((t, Vec::new())),
            CmdKind::End => break,
            _ => raw.last_mut().unwrap().1.push(*c),
        }
    }
    raw.retain(|(_, cmds)| cmds.iter().any(|c| c.kind == CmdKind::Stitch));
    let mut cur = (0i64, 0i64);
    let mut out = Vec::new();
    for (ti, cmds) in raw {
        let mut ops: Vec<COp> = Vec::new();
        let mut broken = true;
        let mut stitched = false;
        let mut pending_jump: Option<(i64, i64)> = None;
        let mut pending_trim = false;
        let push_jump = |ops: &mut Vec<COp>, cur: &mut (i64, i64), to: (i64, i64)| {
            if to != *cur {
                if let Some(COp::Jump(..)) = ops.last() {
                    ops.pop();
                }
                ops.push(COp::Jump(to.0, to.1));
                *cur = to;
            }
        };
        for c in cmds {
            let p = (units(c.x), units(c.y));
            match c.kind {
                CmdKind::Jump => pending_jump = Some(p),
                CmdKind::Trim => {
                    if stitched {
                        pending_trim = true;
                    }
                }
                CmdKind::Stitch => {
                    if pending_trim {
                        if trims {
                            ops.push(COp::Trim);
                        }
                        pending_trim = false;
                        broken = true;
                    }
                    if let Some(j) = pending_jump.take() {
                        push_jump(&mut ops, &mut cur, j);
                    }
                    if broken {
                        push_jump(&mut ops, &mut cur, p);
                    }
                    ops.push(COp::Stitch(p.0, p.1));
                    cur = p;
                    broken = false;
                    stitched = true;
                }
                _ => {}
            }
        }
        if pending_trim && trims {
            ops.push(COp::Trim);
        }
        if let Some(j) = pending_jump.take() {
            push_jump(&mut ops, &mut cur, j);
        }
        let thread = p.threads.get(ti).cloned().unwrap_or_default();
        out.push(CSlot { thread, ops });
    }
    out
}

/// How a format stores thread colors.
pub fn color_expectation(format: Format, original: &Thread) -> Option<Thread> {
    match format {
        Format::Dst | Format::Exp | Format::Tap | Format::U01 => None,
        Format::Vp3 => Some(original.clone()),
        Format::Pes => {
            let pal = kasnak_threads::pec_palette();
            let i =
                kasnak_threads::nearest_palette_thread(original.color, &pal[..kasnak_threads::PEC_MATCHABLE])
                    .unwrap();
            Some(pal[i].clone())
        }
        Format::Jef | Format::Sew => {
            let pal = kasnak_threads::jef_palette();
            let i = kasnak_threads::nearest_palette_thread(original.color, &pal).unwrap();
            Some(pal[i].clone())
        }
    }
}

/// Whether a format round-trips trims (with the given profile).
pub fn keeps_trims(format: Format, m: &MachineProfile) -> bool {
    match (format, m.trim_mode) {
        (_, TrimMode::None) => false,
        (Format::Dst | Format::Tap, TrimMode::Command) => true,
        (Format::Dst | Format::Tap, TrimMode::Jumps { count }) => count as usize >= 3,
        (Format::Pes | Format::Jef | Format::Vp3 | Format::Sew | Format::U01, TrimMode::Command) => true,
        _ => false,
    }
}

/// Assert that `read` is the canonical equivalent of `original` for `format`.
pub fn assert_equivalent(format: Format, m: &MachineProfile, original: &StitchPattern, read: &StitchPattern) {
    let mut trims = keeps_trims(format, m);
    // A VP3 file without any thread cut makes the reader infer trims from long jumps (fallback
    // heuristic), so a design without trims is compared without them.
    if format == Format::Vp3 && !canonical(original, true).iter().any(|s| s.ops.contains(&COp::Trim)) {
        trims = false;
    }
    let a = canonical(original, trims);
    let b = canonical(read, trims);
    assert_eq!(a.len(), b.len(), "{format:?}: slot count differs\noriginal {a:#?}\nread {b:#?}");
    for (i, (sa, sb)) in a.iter().zip(&b).enumerate() {
        if sa.ops != sb.ops {
            let k = sa
                .ops
                .iter()
                .zip(&sb.ops)
                .position(|(x, y)| x != y)
                .unwrap_or(sa.ops.len().min(sb.ops.len()));
            let lo = k.saturating_sub(3);
            panic!(
                "{format:?}: ops of slot {i} differ at op {k} (lengths {} vs {})\noriginal: {:?}\nread:     {:?}",
                sa.ops.len(),
                sb.ops.len(),
                &sa.ops[lo..(k + 4).min(sa.ops.len())],
                &sb.ops[lo..(k + 4).min(sb.ops.len())]
            );
        }
        if let Some(expected) = color_expectation(format, &sa.thread) {
            if format == Format::Vp3 {
                assert_eq!(sb.thread, expected, "{format:?}: thread of slot {i}");
            } else {
                assert_eq!(sb.thread.color, expected.color, "{format:?}: color of slot {i}");
            }
        }
    }
    // Every read pattern ends with exactly one End.
    assert_eq!(read.commands.last().map(|c| c.kind), Some(CmdKind::End));
    assert_eq!(read.commands.iter().filter(|c| c.kind == CmdKind::End).count(), 1);
    // Thread bookkeeping invariant.
    if read.commands.iter().any(|c| c.is_move()) {
        assert_eq!(read.threads.len(), read.color_change_count() + 1, "{format:?}: thread count");
    }
}

// ---------------------------------------------------------------------------------------------
// Test files for the read-only formats (SEW, U01), built from their public descriptions so the
// readers can be round-trip and fuzz tested. Kasnak itself does not write these formats.
// ---------------------------------------------------------------------------------------------

/// A file of `format` for `p`: the writer for writable formats, the test builders otherwise.
pub fn test_file(format: Format, p: &StitchPattern) -> Vec<u8> {
    match format {
        Format::Sew => sew_file(p),
        Format::U01 => u01_file(p),
        f => kasnak_formats::write(f, p, &machine_for(f)).unwrap(),
    }
}

fn le32(b: &[u8], o: usize) -> usize {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize
}

/// A SEW file: the header (colour count, Janome codes) and the stitch data of the JEF file
/// Kasnak writes for `p` (SEW uses the JEF stitch encoding) at offset 0x1D78.
pub fn sew_file(p: &StitchPattern) -> Vec<u8> {
    let jef = kasnak_formats::write(Format::Jef, p, &machine_for(Format::Jef)).unwrap();
    let offset = le32(&jef, 0);
    let colors = le32(&jef, 0x18).min(12);
    let mut out = Vec::new();
    out.extend_from_slice(&(colors as u16).to_le_bytes());
    for k in 0..colors {
        out.extend_from_slice(&(le32(&jef, 0x74 + 4 * k) as u16).to_le_bytes());
    }
    out.resize(0x1D78, 0);
    out.extend_from_slice(&jef[offset..]);
    out
}

/// A U01 file: 128 `0` characters, zero header up to 0x100, then 3-byte records (control,
/// |dy|, |dx|; bit 6 = Y negative, bit 5 = X negative; Y up; 0.1 mm). Colour block `k` uses
/// needle `k % 9 + 1`, a stop is function 8, a trim function 7, the end function 18.
pub fn u01_file(p: &StitchPattern) -> Vec<u8> {
    let mut out = vec![b'0'; 0x80];
    out.resize(0x100, 0);
    let rec = |out: &mut Vec<u8>, f: u8, dx: i64, dy: i64| {
        let mut c = 0x80 | f;
        if dy < 0 {
            c |= 0x40;
        }
        if dx < 0 {
            c |= 0x20;
        }
        out.extend_from_slice(&[c, dy.unsigned_abs() as u8, dx.unsigned_abs() as u8]);
    };
    let mut block = 0usize;
    rec(&mut out, 9, 0, 0); // needle 1 for the first block
    let mut cur = (0i64, 0i64);
    for c in &p.commands {
        let to = ((c.x * 10.0).round() as i64, -(c.y * 10.0).round() as i64);
        match c.kind {
            CmdKind::Stitch | CmdKind::Jump => {
                let f = if c.kind == CmdKind::Stitch { 0 } else { 1 };
                let (dx, dy) = (to.0 - cur.0, to.1 - cur.1);
                let n = ((dx.abs().max(dy.abs()) + 254) / 255).max(1);
                // Long moves: equal pieces of at most 255 units per axis.
                let mut prev = cur;
                for i in 1..=n {
                    let p = (cur.0 + dx * i / n, cur.1 + dy * i / n);
                    let piece_f = if i < n { 1 } else { f };
                    rec(&mut out, piece_f, p.0 - prev.0, p.1 - prev.1);
                    prev = p;
                }
                cur = to;
            }
            CmdKind::Trim => rec(&mut out, 7, 0, 0),
            CmdKind::Stop => rec(&mut out, 8, 0, 0),
            CmdKind::ColorChange => {
                block += 1;
                rec(&mut out, 9 + (block % 9) as u8, 0, 0);
            }
            CmdKind::End => break,
        }
    }
    rec(&mut out, 18, 0, 0);
    out
}
