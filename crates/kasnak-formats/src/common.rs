//! Shared reader/writer infrastructure: a bounds-checked byte cursor, a pattern builder for
//! readers, and the writer-side preparation step that turns a [`StitchPattern`] into
//! integer-unit, limit-respecting color slots.

use kasnak_core::{CmdKind, Error, MachineProfile, Result, StitchCmd, StitchPattern, Thread, TrimMode};

/// Largest input a reader accepts (64 MiB). Real machine files are far smaller.
pub(crate) const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;
/// Largest number of commands a reader produces before giving up.
pub(crate) const MAX_COMMANDS: usize = 4_000_000;
/// Largest absolute coordinate a writer accepts, in 0.1 mm units (±3 m).
pub(crate) const MAX_COORD_UNITS: i64 = 30_000;
/// Number of consecutive jump records the DST reader treats as a trim.
pub(crate) const DST_TRIM_JUMP_RUN: usize = 3;

pub(crate) fn parse_err(msg: impl Into<String>) -> Error {
    Error::Parse(msg.into())
}

pub(crate) fn check_input_size(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(parse_err(format!("file too large ({} bytes, limit {MAX_INPUT_BYTES})", bytes.len())));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Reader context (IO-07 lenient reading)
// ---------------------------------------------------------------------------------------------

/// Reader settings and findings. `lenient` readers recover from damaged data (truncated files,
/// inconsistent header fields) where a strict read would fail; every recovery and every oddity
/// that was skipped is recorded in `warnings`. A strict read (`ReadCtx::strict()`) behaves
/// exactly like the plain readers always did; it may still record warnings (they are only
/// surfaced through `read_with_options`).
#[derive(Debug, Default)]
pub(crate) struct ReadCtx {
    pub lenient: bool,
    pub warnings: Vec<String>,
}

/// Most warnings kept per read (later ones are counted in a final note).
const MAX_WARNINGS: usize = 50;

impl ReadCtx {
    pub fn strict() -> Self {
        ReadCtx { lenient: false, warnings: Vec::new() }
    }

    pub fn lenient() -> Self {
        ReadCtx { lenient: true, warnings: Vec::new() }
    }

    pub fn warn(&mut self, msg: impl Into<String>) {
        if self.warnings.len() < MAX_WARNINGS {
            self.warnings.push(msg.into());
        } else if self.warnings.len() == MAX_WARNINGS {
            self.warnings.push("further problems were not listed".into());
        }
    }

    /// Strict: pass the error on. Lenient: record it as a warning (`what` says what was given up)
    /// and return `Ok(None)` so the caller stops and keeps what it has read.
    pub fn recover<T>(&mut self, r: Result<T>, what: &str) -> Result<Option<T>> {
        match r {
            Ok(v) => Ok(Some(v)),
            Err(e) if self.lenient => {
                self.warn(format!("{what}: {}", error_text(&e)));
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Record the final `End`. Lenient reads ignore a full builder (`finish_pattern` adds the
    /// `End` anyway).
    pub fn push_end(&mut self, b: &mut Builder) -> Result<()> {
        match b.push(CmdKind::End) {
            Err(_) if self.lenient => Ok(()),
            r => r,
        }
    }

    /// Lenient fallback for nested length-prefixed packets: `tag` exactly at `at` with a
    /// positive length, which may run past `end` (the caller clamps it). Strict reads never
    /// use this.
    pub fn tag_at(&self, bytes: &[u8], at: usize, tag: [u8; 3]) -> Option<usize> {
        if !self.lenient {
            return None;
        }
        let h = bytes.get(at..at.checked_add(7)?)?;
        let len = u32::from_be_bytes([h[3], h[4], h[5], h[6]]);
        (h[..3] == tag && len > 0).then_some(at)
    }
}

/// The message of an error without its category prefix.
pub(crate) fn error_text(e: &Error) -> String {
    match e {
        Error::Parse(s) | Error::Invalid(s) | Error::Unsupported(s) | Error::Io(s) | Error::Other(s) => {
            s.clone()
        }
        Error::NotImplemented(s) => (*s).to_string(),
    }
}

// ---------------------------------------------------------------------------------------------
// Byte cursor
// ---------------------------------------------------------------------------------------------

/// A forward-only, bounds-checked reader over a byte slice. Every read returns `Err` instead of
/// panicking when the data ends.
pub(crate) struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Cursor { data, pos: 0 }
    }

    pub fn at(data: &'a [u8], pos: usize) -> Result<Self> {
        if pos > data.len() {
            return Err(parse_err(format!("offset {pos} is past the end of the file ({})", data.len())));
        }
        Ok(Cursor { data, pos })
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    pub fn seek(&mut self, pos: usize) -> Result<()> {
        if pos > self.data.len() {
            return Err(parse_err(format!("offset {pos} is past the end of the file ({})", self.data.len())));
        }
        self.pos = pos;
        Ok(())
    }

    pub fn bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.remaining() {
            return Err(parse_err(format!(
                "unexpected end of data at offset {} (need {n} bytes, {} left)",
                self.pos,
                self.remaining()
            )));
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    pub fn skip(&mut self, n: usize) -> Result<()> {
        self.bytes(n).map(|_| ())
    }

    pub fn peek(&self, n: usize) -> Option<&'a [u8]> {
        self.data.get(self.pos..self.pos.checked_add(n)?)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let s = self.bytes(N)?;
        let mut a = [0u8; N];
        a.copy_from_slice(s);
        Ok(a)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    pub fn i8(&mut self) -> Result<i8> {
        Ok(self.u8()? as i8)
    }

    pub fn u16_le(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub fn u16_be(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    pub fn i16_be(&mut self) -> Result<i16> {
        Ok(i16::from_be_bytes(self.array()?))
    }

    pub fn u24_le(&mut self) -> Result<u32> {
        let [a, b, c] = self.array::<3>()?;
        Ok(u32::from_le_bytes([a, b, c, 0]))
    }

    pub fn u32_le(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn u32_be(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    pub fn i32_be(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.array()?))
    }
}

// ---------------------------------------------------------------------------------------------
// Reader side: pattern builder
// ---------------------------------------------------------------------------------------------

/// Builds absolute-coordinate commands from relative/absolute file units.
///
/// Positions are tracked as `i64` file units (no overflow on hostile data); `unit_mm` converts
/// them to millimetres and `y_up` flips the Y axis into Kasnak's Y-down convention.
pub(crate) struct Builder {
    cmds: Vec<StitchCmd>,
    x: i64,
    y: i64,
    unit_mm: f64,
    y_up: bool,
}

impl Builder {
    pub fn new(unit_mm: f64, y_up: bool) -> Self {
        Builder { cmds: Vec::new(), x: 0, y: 0, unit_mm, y_up }
    }

    fn pos_mm(&self) -> (f64, f64) {
        let y = self.y as f64 * self.unit_mm;
        (self.x as f64 * self.unit_mm, if self.y_up { -y } else { y })
    }

    pub fn position(&self) -> (i64, i64) {
        (self.x, self.y)
    }

    pub fn push(&mut self, kind: CmdKind) -> Result<()> {
        if self.cmds.len() >= MAX_COMMANDS {
            return Err(parse_err(format!("too many commands (limit {MAX_COMMANDS})")));
        }
        let (x, y) = self.pos_mm();
        self.cmds.push(StitchCmd::new(x, y, kind));
        Ok(())
    }

    /// Move by a relative offset (file units) and record a `Stitch` or `Jump`.
    pub fn move_rel(&mut self, dx: i64, dy: i64, kind: CmdKind) -> Result<()> {
        self.x = self.x.saturating_add(dx);
        self.y = self.y.saturating_add(dy);
        self.push(kind)
    }

    /// Move to an absolute position (file units) and record a `Stitch` or `Jump`.
    pub fn move_abs(&mut self, x: i64, y: i64, kind: CmdKind) -> Result<()> {
        self.x = x;
        self.y = y;
        self.push(kind)
    }

    pub fn into_commands(self) -> Vec<StitchCmd> {
        self.cmds
    }
}

/// Finish a read pattern.
///
/// `cmds` contains `ColorChange` markers at every slot boundary of the file. `slot_threads`
/// holds the thread stored in the file for each slot (`None` for formats without colors).
/// A slot whose thread equals the previous slot's thread is a pause, so its marker becomes
/// `Stop`; otherwise it stays `ColorChange` and the thread is appended. A final `End` is
/// guaranteed.
pub(crate) fn finish_pattern(
    mut cmds: Vec<StitchCmd>,
    slot_threads: Option<Vec<Thread>>,
    name: String,
) -> StitchPattern {
    // Drop anything after the first End and make sure there is exactly one End at the end.
    if let Some(i) = cmds.iter().position(|c| c.kind == CmdKind::End) {
        cmds.truncate(i + 1);
    } else {
        let (x, y) = cmds.last().map(|c| (c.x, c.y)).unwrap_or((0.0, 0.0));
        cmds.push(StitchCmd::new(x, y, CmdKind::End));
    }
    let has_moves = cmds.iter().any(|c| c.is_move());
    let slots = cmds.iter().filter(|c| c.kind == CmdKind::ColorChange).count() + 1;
    let mut threads = Vec::new();
    match slot_threads {
        None => {
            if has_moves {
                threads = kasnak_threads::default_threads(slots);
            }
        }
        Some(mut file_threads) => {
            // Pad missing entries with defaults that differ from their neighbour.
            if file_threads.len() < slots {
                let defaults = kasnak_threads::default_threads(slots + 1);
                let mut k = 0;
                while file_threads.len() < slots {
                    let prev = file_threads.last().map(|t| t.color);
                    let cand = defaults[k % defaults.len()].clone();
                    k += 1;
                    if Some(cand.color) != prev {
                        file_threads.push(cand);
                    }
                }
            }
            let mut slot = 0;
            if has_moves {
                threads.push(file_threads[0].clone());
            }
            for c in cmds.iter_mut() {
                if c.kind == CmdKind::ColorChange {
                    slot += 1;
                    if file_threads[slot] == file_threads[slot - 1] {
                        c.kind = CmdKind::Stop;
                    } else {
                        threads.push(file_threads[slot].clone());
                    }
                }
            }
            if !has_moves {
                threads.clear();
            }
        }
    }
    StitchPattern { commands: cmds, threads, name }
}

/// Decode a fixed-width ASCII field: stop at NUL/CR, trim spaces, drop non-printable bytes.
pub(crate) fn ascii_field(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0 || b == b'\r' || b == b'\n').unwrap_or(bytes.len());
    bytes[..end]
        .iter()
        .filter(|b| (0x20..0x7f).contains(*b))
        .map(|&b| b as char)
        .collect::<String>()
        .trim()
        .to_string()
}

// ---------------------------------------------------------------------------------------------
// Writer side: preparation
// ---------------------------------------------------------------------------------------------

/// Static properties of a format used by [`prepare`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct FormatSpec {
    /// Largest per-axis offset of one stitch record (0.1 mm units).
    pub max_stitch_axis: i64,
    /// Largest per-axis offset of one jump record (0.1 mm units).
    pub max_jump_axis: i64,
    /// The file's Y axis points up.
    pub y_up: bool,
    /// The format has a trim encoding of its own (`Op::Trim` is passed to the encoder).
    pub native_trim: bool,
    /// For `TrimMode::Command` on formats without a native trim: number of jump records that
    /// express a trim (0 = drop trims).
    pub fallback_trim_jumps: u8,
}

/// One machine operation at an absolute position in file units (0.1 mm, file Y orientation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Stitch(i64, i64),
    Jump(i64, i64),
    Trim,
}

/// A run of operations sewn with one thread. Consecutive slots are separated by a color
/// change (or by a stop, when both slots use the same thread).
#[derive(Debug, Clone)]
pub(crate) struct Slot {
    pub thread: Thread,
    pub ops: Vec<Op>,
}

/// A pattern ready for encoding.
#[derive(Debug, Clone)]
pub(crate) struct Prepared {
    pub slots: Vec<Slot>,
    /// Number of ops at the start of the first slot that move the frame to the design's start
    /// point (SQ-11); 0 = no separate start point (the first move goes to the first stitch).
    pub lead_in: usize,
}

/// Bounding box in file units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bounds {
    pub min_x: i64,
    pub min_y: i64,
    pub max_x: i64,
    pub max_y: i64,
}

impl Bounds {
    pub fn width(&self) -> i64 {
        self.max_x - self.min_x
    }

    pub fn height(&self) -> i64 {
        self.max_y - self.min_y
    }
}

impl Prepared {
    pub fn positions(&self) -> impl Iterator<Item = (i64, i64)> + '_ {
        self.slots.iter().flat_map(|s| s.ops.iter()).filter_map(|op| match *op {
            Op::Stitch(x, y) | Op::Jump(x, y) => Some((x, y)),
            Op::Trim => None,
        })
    }

    /// Bounds of all stitch/jump positions, optionally including the origin (start point).
    pub fn bounds(&self, include_origin: bool) -> Option<Bounds> {
        let mut it: Box<dyn Iterator<Item = (i64, i64)>> = Box::new(self.positions());
        if include_origin {
            it = Box::new(std::iter::once((0, 0)).chain(self.positions()));
        }
        let mut b: Option<Bounds> = None;
        for (x, y) in it {
            b = Some(match b {
                None => Bounds { min_x: x, min_y: y, max_x: x, max_y: y },
                Some(b) => Bounds {
                    min_x: b.min_x.min(x),
                    min_y: b.min_y.min(y),
                    max_x: b.max_x.max(x),
                    max_y: b.max_y.max(y),
                },
            });
        }
        b
    }

    pub fn stitch_count(&self) -> usize {
        self.slots.iter().flat_map(|s| &s.ops).filter(|o| matches!(o, Op::Stitch(..))).count()
    }

    /// Position of the last stitch/jump, or the origin.
    pub fn end_position(&self) -> (i64, i64) {
        self.positions().last().unwrap_or((0, 0))
    }
}

/// Convert millimetres to 0.1 mm file units (rounded to the nearest unit).
pub(crate) fn mm_to_units(v: f64) -> i64 {
    (v * 10.0).round() as i64
}

/// Prepare a pattern for a format and machine:
///
/// 1. validate coordinates and convert them to 0.1 mm units in the file's Y orientation;
/// 2. split the stream into color slots at `ColorChange` (next thread) and `Stop` (same
///    thread); commands after the first `End` are ignored; slots without stitches are dropped;
/// 3. normalise: zero-length and consecutive jumps are merged; a stitch that starts a new
///    thread segment (pattern start, after a color change or a trim) away from the current
///    position is preceded by a jump; trims before the first stitch of a slot or repeated
///    trims are dropped;
/// 4. encode trims per `machine.trim_mode` (native trim, a number of small jumps that cancel
///    out, or dropped);
/// 5. split moves: jumps longer than the profile's `max_jump` (clamped to 1 mm .. format limit)
///    or the format's per-record limit become several jumps; stitches longer than the
///    format's per-record limit become several stitches.
pub(crate) fn prepare(
    pattern: &StitchPattern,
    machine: &MachineProfile,
    spec: &FormatSpec,
) -> Result<Prepared> {
    // --- 1 + 2: units and raw slots -----------------------------------------------------------
    struct RawSlot {
        thread: usize,
        cmds: Vec<(CmdKind, i64, i64)>,
    }
    let ysign = if spec.y_up { -1 } else { 1 };
    let mut raw: Vec<RawSlot> = vec![RawSlot { thread: 0, cmds: Vec::new() }];
    let mut thread = 0usize;
    for (i, c) in pattern.commands.iter().enumerate() {
        if !c.x.is_finite() || !c.y.is_finite() {
            return Err(Error::Invalid(format!("command {i} has a non-finite coordinate")));
        }
        let (ux, uy) = (mm_to_units(c.x), mm_to_units(c.y) * ysign);
        if c.is_move() && (ux.abs() > MAX_COORD_UNITS || uy.abs() > MAX_COORD_UNITS) {
            return Err(Error::Invalid(format!(
                "command {i} at ({:.1}, {:.1}) mm is outside the ±{} mm range machine formats support",
                c.x,
                c.y,
                MAX_COORD_UNITS / 10
            )));
        }
        match c.kind {
            CmdKind::Stitch | CmdKind::Jump | CmdKind::Trim => {
                raw.last_mut().expect("non-empty").cmds.push((c.kind, ux, uy))
            }
            CmdKind::ColorChange => {
                thread += 1;
                raw.push(RawSlot { thread, cmds: Vec::new() });
            }
            CmdKind::Stop => raw.push(RawSlot { thread, cmds: Vec::new() }),
            CmdKind::End => break,
        }
    }
    raw.retain(|s| s.cmds.iter().any(|c| c.0 == CmdKind::Stitch));

    // Thread lookup with a fallback for patterns that list too few threads.
    let fallback = if raw.iter().any(|s| s.thread >= pattern.threads.len()) {
        kasnak_threads::default_threads(raw.iter().map(|s| s.thread + 1).max().unwrap_or(0))
    } else {
        Vec::new()
    };
    let thread_of = |i: usize| pattern.threads.get(i).cloned().unwrap_or_else(|| fallback[i].clone());

    // --- limits -------------------------------------------------------------------------------
    let fmt_jump = spec.max_jump_axis.max(1);
    let max_jump_len = if machine.max_jump.is_finite() && machine.max_jump > 0.0 {
        // Clamp to [1 mm, longest diagonal the format allows].
        let units = (machine.max_jump * 10.0).floor() as i64;
        units.clamp(10, fmt_jump.saturating_mul(2))
    } else {
        fmt_jump.saturating_mul(2)
    };
    let trim_jumps: Option<u8> = match machine.trim_mode {
        TrimMode::Command if spec.native_trim => None,
        TrimMode::Command => Some(spec.fallback_trim_jumps),
        TrimMode::Jumps { count } => Some(count),
        TrimMode::None => Some(0),
    };

    // --- 3 + 4 + 5 ----------------------------------------------------------------------------
    let mut cur = (0i64, 0i64);
    let mut slots = Vec::with_capacity(raw.len());
    let mut lead_in = 0usize;
    // SQ-11: before the first stitch of the design, the first of several moves goes to the
    // design's start point. It is kept as its own move (instead of merging with the move to
    // the first stitch) so the frame really passes there. A design without a start point has a
    // single leading move, which is unaffected.
    let mut start_point_open = true;
    for (slot_index, rs) in raw.into_iter().enumerate() {
        let mut out: Vec<Op> = Vec::new();
        let mut broken = true; // new thread segment: start of slot
        let mut stitched = false;
        let mut pending_jump: Option<(i64, i64)> = None;
        let mut pending_trim = false;

        // Emit a pending (merged) travel as split jump records.
        fn flush_jump(out: &mut Vec<Op>, cur: &mut (i64, i64), target: (i64, i64), axis: i64, max_len: i64) {
            if target != *cur {
                split_move(out, *cur, target, axis, max_len, false);
                *cur = target;
            }
        }

        for (kind, x, y) in rs.cmds {
            match kind {
                CmdKind::Jump => {
                    if slot_index == 0
                        && !stitched
                        && start_point_open
                        && let Some(start) = pending_jump.filter(|&p| p != (x, y))
                    {
                        flush_jump(&mut out, &mut cur, start, fmt_jump, max_jump_len);
                        lead_in = out.len();
                        start_point_open = false;
                    }
                    pending_jump = Some((x, y));
                }
                CmdKind::Trim => {
                    if stitched {
                        pending_trim = true;
                    }
                }
                CmdKind::Stitch => {
                    if pending_trim {
                        emit_trim(&mut out, cur, trim_jumps);
                        pending_trim = false;
                        broken = true;
                    }
                    let target = (x, y);
                    if let Some(j) = pending_jump.take() {
                        flush_jump(&mut out, &mut cur, j, fmt_jump, max_jump_len);
                    }
                    if broken && target != cur {
                        flush_jump(&mut out, &mut cur, target, fmt_jump, max_jump_len);
                    }
                    split_move(&mut out, cur, target, spec.max_stitch_axis.max(1), i64::MAX, true);
                    cur = target;
                    broken = false;
                    stitched = true;
                }
                _ => {}
            }
        }
        // Trailing trim / travel of the slot.
        if pending_trim {
            emit_trim(&mut out, cur, trim_jumps);
        }
        if let Some(j) = pending_jump.take() {
            flush_jump(&mut out, &mut cur, j, fmt_jump, max_jump_len);
        }
        slots.push(Slot { thread: thread_of(rs.thread), ops: out });
    }
    Ok(Prepared { slots, lead_in })
}

/// Emit a trim at `at`: either the native `Op::Trim` or `count` jump records that wiggle by
/// 0.2 mm and return to `at` (the classic "several consecutive jumps" trim of DST machines).
fn emit_trim(out: &mut Vec<Op>, at: (i64, i64), trim_jumps: Option<u8>) {
    match trim_jumps {
        None => out.push(Op::Trim),
        Some(0) => {}
        Some(count) => {
            const D: i64 = 2;
            for i in 0..count as i64 {
                let off = if i == count as i64 - 1 {
                    0
                } else if i % 2 == 0 {
                    D
                } else {
                    -D
                };
                out.push(Op::Jump(at.0 + off, at.1 + off));
            }
        }
    }
}

/// Append records moving from `from` to `to`, split into equal pieces so that every piece is at
/// most `axis` units per axis and at most `max_len` units long.
fn split_move(out: &mut Vec<Op>, from: (i64, i64), to: (i64, i64), axis: i64, max_len: i64, stitch: bool) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let make = |x, y| if stitch { Op::Stitch(x, y) } else { Op::Jump(x, y) };
    if dx == 0 && dy == 0 {
        if stitch {
            out.push(make(to.0, to.1));
        }
        return;
    }
    let len = ((dx as f64).powi(2) + (dy as f64).powi(2)).sqrt();
    let mut n = (dx.abs() + axis - 1) / axis;
    n = n.max((dy.abs() + axis - 1) / axis);
    if max_len < i64::MAX {
        n = n.max((len / max_len as f64).ceil() as i64);
    }
    n = n.max(1);
    // Rounding can make a piece one unit longer than the limit: grow n until all pieces fit.
    loop {
        let fits = (1..=n).all(|i| {
            let (ax, ay) = piece(from, dx, dy, n, i - 1);
            let (bx, by) = piece(from, dx, dy, n, i);
            let (px, py) = (bx - ax, by - ay);
            px.abs() <= axis
                && py.abs() <= axis
                && (max_len == i64::MAX || px * px + py * py <= max_len * max_len)
        });
        if fits {
            break;
        }
        n += 1;
    }
    for i in 1..=n {
        let (x, y) = piece(from, dx, dy, n, i);
        out.push(make(x, y));
    }
}

/// Point `i` of `n` equal pieces from `from` along `(dx, dy)`, rounded to whole units.
fn piece(from: (i64, i64), dx: i64, dy: i64, n: i64, i: i64) -> (i64, i64) {
    let r = |d: i64| ((d as f64) * (i as f64) / (n as f64)).round() as i64;
    (from.0 + r(dx), from.1 + r(dy))
}

/// Sanitize a design name for fixed-width ASCII header fields: transliterate common accented
/// letters, replace other non-printable characters with `_`, and truncate to `max` chars.
pub(crate) fn ascii_name(name: &str, max: usize) -> String {
    let mut s = String::new();
    for ch in name.chars() {
        if s.len() >= max {
            break;
        }
        let mapped = transliterate(ch);
        for m in mapped.chars() {
            if s.len() < max {
                s.push(if (' '..='~').contains(&m) { m } else { '_' });
            }
        }
    }
    s.trim_end().to_string()
}

/// Map common non-ASCII Latin letters (incl. Turkish) to ASCII.
pub(crate) fn transliterate(ch: char) -> String {
    let s = match ch {
        'ç' => "c",
        'Ç' => "C",
        'ğ' => "g",
        'Ğ' => "G",
        'ı' => "i",
        'İ' => "I",
        'ö' | 'ò' | 'ó' | 'ô' | 'õ' | 'ø' => "o",
        'Ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ø' => "O",
        'ş' | 'ș' => "s",
        'Ş' | 'Ș' => "S",
        'ü' | 'ù' | 'ú' | 'û' => "u",
        'Ü' | 'Ù' | 'Ú' | 'Û' => "U",
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => "a",
        'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' => "A",
        'é' | 'è' | 'ê' | 'ë' => "e",
        'É' | 'È' | 'Ê' | 'Ë' => "E",
        'í' | 'ì' | 'î' | 'ï' => "i",
        'Í' | 'Ì' | 'Î' | 'Ï' => "I",
        'ñ' => "n",
        'Ñ' => "N",
        'ß' => "ss",
        'æ' => "ae",
        'Æ' => "AE",
        _ => return ch.to_string(),
    };
    s.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{Rgb, StitchCmd};

    fn machine(trim: TrimMode, max_jump: f64) -> MachineProfile {
        let mut m = kasnak_core::defaults::machine_by_id("generic-dst").unwrap();
        m.trim_mode = trim;
        m.max_jump = max_jump;
        m
    }

    const SPEC: FormatSpec = FormatSpec {
        max_stitch_axis: 121,
        max_jump_axis: 121,
        y_up: true,
        native_trim: false,
        fallback_trim_jumps: 3,
    };

    fn pat(cmds: &[(CmdKind, f64, f64)]) -> StitchPattern {
        StitchPattern {
            commands: cmds.iter().map(|&(k, x, y)| StitchCmd::new(x, y, k)).collect(),
            threads: vec![Thread::new(Rgb::new(1, 2, 3), "a"), Thread::new(Rgb::new(4, 5, 6), "b")],
            name: String::new(),
        }
    }

    #[test]
    fn long_jump_is_split_within_limits() {
        use CmdKind::*;
        let p = pat(&[(Jump, 50.0, 0.0), (Stitch, 50.0, 0.0), (Stitch, 51.0, 0.0)]);
        let prep = prepare(&p, &machine(TrimMode::None, 12.1), &SPEC).unwrap();
        let ops = &prep.slots[0].ops;
        let jumps: Vec<_> = ops.iter().filter(|o| matches!(o, Op::Jump(..))).collect();
        assert_eq!(jumps.len(), 5); // 500 units / 121 → 5 pieces
        let mut cur = (0, 0);
        for op in ops {
            if let Op::Jump(x, y) | Op::Stitch(x, y) = *op {
                assert!((x - cur.0).abs() <= 121 && (y - cur.1).abs() <= 121);
                cur = (x, y);
            }
        }
        assert_eq!(cur, (510, 0));
    }

    #[test]
    fn trims_become_cancelling_jumps() {
        use CmdKind::*;
        let p = pat(&[
            (Stitch, 0.0, 0.0),
            (Stitch, 1.0, 0.0),
            (Trim, 1.0, 0.0),
            (Jump, 5.0, 0.0),
            (Stitch, 5.0, 0.0),
        ]);
        let prep = prepare(&p, &machine(TrimMode::Jumps { count: 3 }, 12.1), &SPEC).unwrap();
        let ops = &prep.slots[0].ops;
        assert_eq!(
            ops[..5],
            [Op::Stitch(0, 0), Op::Stitch(10, 0), Op::Jump(12, 2), Op::Jump(8, -2), Op::Jump(10, 0)]
        );
        assert_eq!(ops[5..], [Op::Jump(50, 0), Op::Stitch(50, 0)]);
        let none = prepare(&p, &machine(TrimMode::None, 12.1), &SPEC).unwrap();
        assert_eq!(none.slots[0].ops.len(), 4);
    }

    #[test]
    fn empty_slots_are_dropped_and_stops_keep_the_thread() {
        use CmdKind::*;
        let p = pat(&[
            (ColorChange, 0.0, 0.0),
            (Stitch, 0.0, 0.0),
            (Stop, 0.0, 0.0),
            (Stitch, 1.0, 0.0),
            (ColorChange, 1.0, 0.0),
            (End, 1.0, 0.0),
        ]);
        let prep = prepare(&p, &machine(TrimMode::None, 12.1), &SPEC).unwrap();
        assert_eq!(prep.slots.len(), 2);
        assert_eq!(prep.slots[0].thread.name, "b");
        assert_eq!(prep.slots[1].thread.name, "b");
    }

    #[test]
    fn rejects_non_finite_and_huge_coordinates() {
        use CmdKind::*;
        let m = machine(TrimMode::None, 12.1);
        assert!(prepare(&pat(&[(Stitch, f64::NAN, 0.0)]), &m, &SPEC).is_err());
        assert!(prepare(&pat(&[(Stitch, 1e9, 0.0)]), &m, &SPEC).is_err());
    }

    #[test]
    fn ascii_names() {
        assert_eq!(ascii_name("Kırmızı Çiçek", 16), "Kirmizi Cicek");
        assert_eq!(ascii_name("abcdefghij", 8), "abcdefgh");
        assert_eq!(ascii_name("日本", 8), "__");
    }
}
