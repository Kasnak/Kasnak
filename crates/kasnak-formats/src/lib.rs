//! # kasnak-formats
//!
//! Machine embroidery file formats (owned by the **formats team**): readers and writers for
//! DST, VP3, PES/PEC, JEF and EXP, format detection and machine-profile-aware output
//! (trim encoding, color-change mode, max move splitting, palette mapping). See `PLAN.md` §7
//! and `docs/formats/README.md`.
//!
//! ## Model and conventions
//! - [`StitchPattern`] holds **absolute** positions in millimetres with **Y down**; the design
//!   origin `(0, 0)` is the hoop centre. Formats convert at the boundary: 0.1 mm units (VP3
//!   positions in µm), Y up for DST, EXP, JEF and the VP3 position fields.
//! - Machines start at the origin. Writers keep coordinates relative to the origin (no
//!   re-centring); readers return positions relative to the file's start point (VP3: relative
//!   to its stored design centre plus offsets).
//! - Readers return `Stitch`, `Jump`, `Trim`, `ColorChange`, `Stop` and a final `End`, plus one
//!   thread per color (PEC/JEF palette lookup, or the PES v5/v6 thread list when present; stored
//!   threads for VP3; distinct defaults for DST/EXP). In formats that store colors, a color
//!   change to an identical thread is read back as `Stop` (that is how those formats express a
//!   pause).
//!
//! ## Writing pipeline (shared by all formats)
//! 1. Validate (finite coordinates within ±3 m) and convert to integer units, rounding every
//!    absolute position to the 0.1 mm grid (no cumulative rounding drift).
//! 2. Split into color slots at `ColorChange` (next thread) and `Stop` (same thread); drop slots
//!    without stitches and everything after the first `End`.
//! 3. Normalise travel: zero-length / consecutive jumps merge; a stitch that begins a new thread
//!    segment (start, after a color change or trim) away from the current position gets a jump
//!    first; trims before the first stitch of a slot are dropped.
//! 4. Trims per `MachineProfile::trim_mode`: `Command` → the format's trim (PEC trim flag, JEF
//!    zero jump, VP3 thread cut `80 03`; DST → 3 small cancelling jumps; EXP has no documented
//!    trim code → the following jump carries it); `Jumps { count }` → `count` small cancelling
//!    jumps; `None` → dropped.
//! 5. Jumps longer than `max_jump` (clamped to 1 mm .. format limit) or the per-record limit are
//!    split into equal jumps; stitches longer than the per-record limit into equal stitches.
//! 6. `ColorChange` and `Stop` are both written as the format's color change; formats that store
//!    colors repeat the same thread for a stop. Fixed-palette formats (PEC, JEF) map threads to
//!    the palette with `kasnak_threads::palette_distance` (CIEDE2000 with kL = 2 and without the
//!    rotation term, so far matches keep their hue).
//!
//! ## Limits
//! - Readers reject inputs over 64 MiB and stop after 4 million commands; they never panic on
//!   malformed data (fuzz-style tests feed truncated and mutated files).
//! - PES is written as version 1 with an empty PES object list (PE-Design opens a blank
//!   document; machines and other software read the PEC block). At most 255 colors.
//!
//! Clean-room rule: implementations are written from scratch from public descriptions of the
//! formats. Do not copy code from other projects.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`Format`], [`detect`], [`read`], [`write()`]

mod common;
mod dst;
mod exp;
mod jef;
mod pes;
mod vp3;

use kasnak_core::{MachineProfile, Result, StitchPattern, Thread};
use serde::{Deserialize, Serialize};

/// Supported machine formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// Tajima DST.
    Dst,
    /// Pfaff / Husqvarna Viking VP3.
    Vp3,
    /// Brother PES (with embedded PEC).
    Pes,
    /// Janome JEF.
    Jef,
    /// Melco EXP.
    Exp,
}

impl Format {
    pub const ALL: [Format; 5] = [Format::Dst, Format::Vp3, Format::Pes, Format::Jef, Format::Exp];

    /// Lower-case file extension without the dot.
    pub fn extension(&self) -> &'static str {
        match self {
            Format::Dst => "dst",
            Format::Vp3 => "vp3",
            Format::Pes => "pes",
            Format::Jef => "jef",
            Format::Exp => "exp",
        }
    }

    /// Human-readable name.
    pub fn display_name(&self) -> &'static str {
        match self {
            Format::Dst => "Tajima DST",
            Format::Vp3 => "Pfaff / Husqvarna VP3",
            Format::Pes => "Brother PES",
            Format::Jef => "Janome JEF",
            Format::Exp => "Melco EXP",
        }
    }

    /// Parse an extension (with or without dot, any case) or a file name.
    pub fn from_extension(ext_or_name: &str) -> Option<Format> {
        let ext = ext_or_name.rsplit('.').next().unwrap_or(ext_or_name).to_ascii_lowercase();
        Format::ALL.into_iter().find(|f| f.extension() == ext)
    }

    pub fn can_read(&self) -> bool {
        true
    }

    pub fn can_write(&self) -> bool {
        true
    }

    /// Whether the format stores thread colors (DST and EXP do not).
    pub fn stores_colors(&self) -> bool {
        matches!(self, Format::Vp3 | Format::Pes | Format::Jef)
    }
}

/// Detect the format from content (magic bytes) and, as a fallback, the file name.
///
/// Order: `#PES`/`#PEC0001` → PES, `%vsm%` → VP3, `LA:` + 512-byte header → DST, a consistent
/// JEF header → JEF; then the file extension; finally a structural EXP check (EXP has no magic),
/// which is skipped when the file name has a known non-embroidery extension (images, SVG,
/// `.kas`, documents) so such files are never mistaken for EXP.
/// Standalone `.pec` files are reported as [`Format::Pes`] (the PES reader accepts them).
pub fn detect(bytes: &[u8], file_name: Option<&str>) -> Option<Format> {
    if pes::sniff(bytes) {
        return Some(Format::Pes);
    }
    if vp3::sniff(bytes) {
        return Some(Format::Vp3);
    }
    if dst::sniff(bytes) {
        return Some(Format::Dst);
    }
    if jef::sniff(bytes) {
        return Some(Format::Jef);
    }
    if let Some(name) = file_name {
        if let Some(f) = Format::from_extension(name) {
            return Some(f);
        }
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".pec") {
            return Some(Format::Pes);
        }
        const OTHER: [&str; 16] = [
            "png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "svg", "kas", "pdf", "txt", "json",
            "zip", "ttf", "otf",
        ];
        if let Some((_, ext)) = lower.rsplit_once('.')
            && OTHER.contains(&ext)
        {
            return None;
        }
    }
    if exp::sniff(bytes) {
        return Some(Format::Exp);
    }
    None
}

/// Read a machine file into an absolute-coordinate stitch pattern (mm, Y down).
pub fn read(format: Format, bytes: &[u8]) -> Result<StitchPattern> {
    match format {
        Format::Dst => dst::read(bytes),
        Format::Vp3 => vp3::read(bytes),
        Format::Pes => pes::read(bytes),
        Format::Jef => jef::read(bytes),
        Format::Exp => exp::read(bytes),
    }
}

/// Detect the format (see [`detect`]) and read the file.
pub fn read_any(bytes: &[u8], file_name: Option<&str>) -> Result<(Format, StitchPattern)> {
    let format = detect(bytes, file_name)
        .ok_or_else(|| kasnak_core::Error::Unsupported("unrecognised embroidery file format".into()))?;
    Ok((format, read(format, bytes)?))
}

/// Write a stitch pattern for a machine.
pub fn write(format: Format, pattern: &StitchPattern, machine: &MachineProfile) -> Result<Vec<u8>> {
    write_with_options(format, pattern, machine, &WriteOptions::default())
}

/// A calendar timestamp for formats that store one (JEF). Library code has no clock (it must
/// run in WebAssembly), so callers pass the current time if they want it recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timestamp {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Timestamp {
    /// Used when no timestamp is given: 2026-01-01 00:00:00.
    pub const DEFAULT: Timestamp = Timestamp { year: 2026, month: 1, day: 1, hour: 0, minute: 0, second: 0 };

    /// `YYYYMMDDHHMMSS` (fields clamped to valid ranges).
    pub fn compact(&self) -> String {
        format!(
            "{:04}{:02}{:02}{:02}{:02}{:02}",
            self.year.min(9999),
            self.month.clamp(1, 12),
            self.day.clamp(1, 31),
            self.hour.min(23),
            self.minute.min(59),
            self.second.min(59)
        )
    }
}

/// Optional metadata for writers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WriteOptions {
    /// Design name for formats with a label field (DST `LA:`, PEC label); defaults to
    /// `StitchPattern::name`. Written as ASCII, at most 8 characters.
    pub name: Option<String>,
    /// Creation time for formats that store one (JEF); defaults to [`Timestamp::DEFAULT`].
    pub timestamp: Option<Timestamp>,
}

/// [`write()`] with explicit metadata.
pub fn write_with_options(
    format: Format,
    pattern: &StitchPattern,
    machine: &MachineProfile,
    options: &WriteOptions,
) -> Result<Vec<u8>> {
    match format {
        Format::Dst => dst::write(pattern, machine, options),
        Format::Vp3 => vp3::write(pattern, machine, options),
        Format::Pes => pes::write(pattern, machine, options),
        Format::Jef => jef::write(pattern, machine, options),
        Format::Exp => exp::write(pattern, machine, options),
    }
}

/// Write a standalone Brother PEC file (`#PEC0001` + PEC block), same encoding as the PEC
/// block inside [`Format::Pes`].
pub fn write_pec(
    pattern: &StitchPattern,
    machine: &MachineProfile,
    options: &WriteOptions,
) -> Result<Vec<u8>> {
    pes::write_pec(pattern, machine, options)
}

/// Decode the 48×38 machine thumbnails stored in a PES or PEC file: the whole design first,
/// then one image per color. Each image is `38` rows of `48` pixels (`true` = set).
pub fn pec_thumbnails(bytes: &[u8]) -> Result<Vec<Vec<Vec<bool>>>> {
    pes::read_thumbnails(bytes)
}

/// Index (1-based) of `thread` in a fixed format palette: the thread's own code when it is a
/// palette entry of `brand`, otherwise the nearest of the first `matchable` entries by
/// [`kasnak_threads::palette_distance`] (CIEDE2000, kL = 2, no rotation term).
pub(crate) fn palette_index(thread: &Thread, palette: &[Thread], brand: &str, matchable: usize) -> usize {
    if thread.brand.as_deref() == Some(brand)
        && let Some(code) = thread.code.as_deref().and_then(|c| c.trim().parse::<usize>().ok())
        && (1..=palette.len()).contains(&code)
    {
        return code;
    }
    let candidates = &palette[..matchable.min(palette.len())];
    kasnak_threads::nearest_palette_thread(thread.color, candidates).map(|i| i + 1).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_lookup() {
        assert_eq!(Format::from_extension("design.VP3"), Some(Format::Vp3));
        assert_eq!(Format::from_extension(".dst"), Some(Format::Dst));
        assert_eq!(Format::from_extension("pes"), Some(Format::Pes));
        assert_eq!(Format::from_extension("x.svg"), None);
        for f in Format::ALL {
            assert!(f.can_read() && f.can_write());
            assert_eq!(Format::from_extension(f.extension()), Some(f));
        }
    }

    #[test]
    fn timestamp_compact() {
        let t = Timestamp { year: 2026, month: 10, day: 17, hour: 9, minute: 5, second: 3 };
        assert_eq!(t.compact(), "20261017090503");
        assert_eq!(Timestamp::DEFAULT.compact().len(), 14);
    }

    #[test]
    fn palette_index_prefers_own_code() {
        let pal = kasnak_threads::pec_palette();
        // Entry 64 ("Applique") is never chosen by color, but is kept when named explicitly.
        assert_eq!(
            palette_index(&pal[63], &pal, kasnak_threads::PEC_BRAND, kasnak_threads::PEC_MATCHABLE),
            64
        );
        let t = Thread::new(pal[63].color, "pinkish");
        let i = palette_index(&t, &pal, kasnak_threads::PEC_BRAND, kasnak_threads::PEC_MATCHABLE);
        assert!(i <= kasnak_threads::PEC_MATCHABLE);
    }
}
