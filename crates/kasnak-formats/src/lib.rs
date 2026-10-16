//! # kasnak-formats
//!
//! Machine embroidery file formats (owned by the **formats team**): readers and writers for
//! DST, VP3, PES/PEC, JEF and EXP, format detection and machine-profile-aware output
//! (trim encoding, color-change mode, max move splitting, palette mapping). See `PLAN.md` §7.
//!
//! Clean-room rule: implementations are written from scratch from public descriptions of the
//! formats. Do not copy code from other projects.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`Format`], [`detect`], [`read`], [`write`]

use kasnak_core::{Error, MachineProfile, Result, StitchPattern};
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
}

/// Detect the format from content (magic bytes) and, as a fallback, the file name.
pub fn detect(bytes: &[u8], file_name: Option<&str>) -> Option<Format> {
    // PLACEHOLDER: extension only. The formats team adds magic-byte detection.
    let _ = bytes;
    file_name.and_then(Format::from_extension)
}

/// Read a machine file into an absolute-coordinate stitch pattern (mm, Y down).
pub fn read(format: Format, bytes: &[u8]) -> Result<StitchPattern> {
    let _ = (format, bytes);
    Err(Error::NotImplemented("kasnak-formats::read"))
}

/// Write a stitch pattern for a machine.
pub fn write(format: Format, pattern: &StitchPattern, machine: &MachineProfile) -> Result<Vec<u8>> {
    let _ = (format, pattern, machine);
    Err(Error::NotImplemented("kasnak-formats::write"))
}
