//! Waves K4 / K5 calls (D-54…D-61) for Kasnak Web: fonts (info, conversion, embedded fonts),
//! text to objects, letter layout, roster and hooping exports, multi-hooping, splitting objects,
//! appliqué batching and motifs. Plain Rust, unit-tested natively.
//!
//! - Byte results never travel as JSON: converted fonts and file lists are frames
//!   ([`frame_bytes`], [`frame_files`]); hooping patterns use the pattern frame.
//! - Web lite limits: changes that add objects or stitches (text to objects, split, appliqué
//!   batching) are undone and refused with `LimitError` when they grow the design over a limit,
//!   and `redo` will not bring them back ([`EngineCore::guarded`]).

use crate::core::{
    DESKTOP_HINT, EngineCore, WebError, WebResult, fmt_count, frame_pattern, parse_id, to_json,
};
use kasnak_core::{FontRef, Hooping, HoopingSettings, Motif, ObjectId, Point};
use kasnak_engine::{Engine, ExportOptions, Format, NamedFile};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Does `bytes` / `file_name` look like a font (`.kasfont`, TrueType, OpenType, collection)?
pub fn is_font(bytes: &[u8], file_name: &str) -> bool {
    let magic = bytes.starts_with(b"KASFONT")
        || bytes.starts_with(&[0, 1, 0, 0])
        || bytes.starts_with(b"OTTO")
        || bytes.starts_with(b"true")
        || bytes.starts_with(b"ttcf");
    let lower = file_name.to_ascii_lowercase();
    magic || [".kasfont", ".ttf", ".otf", ".ttc"].iter().any(|e| lower.ends_with(e))
}

/// `u32` LE length of a JSON header, the header, then `bytes`.
pub fn frame_bytes<H: Serialize>(header: &H, bytes: &[u8]) -> WebResult<Vec<u8>> {
    let json = to_json(header)?;
    let len =
        u32::try_from(json.len()).map_err(|_| WebError::new("EngineError", "frame header too large"))?;
    let mut out = Vec::with_capacity(4 + json.len() + bytes.len());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(json.as_bytes());
    out.extend_from_slice(bytes);
    Ok(out)
}

#[derive(Serialize)]
struct FileEntry<'a> {
    name: &'a str,
    length: usize,
}

#[derive(Serialize)]
struct FilesHeader<'a> {
    files: Vec<FileEntry<'a>>,
}

/// Several files in one buffer: [`frame_bytes`] with the header `{ files: [{ name, length }] }`
/// and the files' bytes one after the other.
pub fn frame_files(files: &[NamedFile]) -> WebResult<Vec<u8>> {
    let header = FilesHeader {
        files: files.iter().map(|f| FileEntry { name: &f.name, length: f.bytes.len() }).collect(),
    };
    let payload: Vec<u8> = files.iter().flat_map(|f| f.bytes.iter().copied()).collect();
    frame_bytes(&header, &payload)
}

#[derive(Serialize)]
struct ConvertedHeader<'a> {
    name: &'a str,
    notes: &'a [String],
}

/// Options of `exportRoster`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RosterOptions {
    combined: bool,
    colorway: Option<usize>,
}

/// `hoopingPlan(preview?)`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct HoopingPreview {
    hoopings: Option<Vec<Hooping>>,
    settings: Option<HoopingSettings>,
}

pub(crate) fn options<T: for<'de> Deserialize<'de> + Default>(json: &str, what: &str) -> WebResult<T> {
    let t = json.trim();
    if t.is_empty() || t == "null" || t == "undefined" {
        return Ok(T::default());
    }
    serde_json::from_str(t).map_err(|e| WebError::parse(what, e))
}

fn format_of(format: &str) -> WebResult<Format> {
    Format::from_extension(format.trim())
        .ok_or_else(|| WebError::new("UnsupportedError", format!("unknown machine format: {format}")))
}

impl EngineCore {
    /// Run a change that may add objects or stitches; when it grows the design over a web limit
    /// it is undone (and its redo refused) and `LimitError` is returned.
    pub(crate) fn guarded<T>(
        &mut self,
        op: impl FnOnce(&mut Engine) -> kasnak_core::Result<T>,
    ) -> WebResult<T> {
        let objects_before = self.engine.design().objects.len();
        let stitches_before = match self.limits.max_stitches {
            Some(_) => self.engine.stitch_pattern().map(|p| p.stitch_count()).unwrap_or(0),
            None => 0,
        };
        let revision_before = self.engine.revision();
        let out = op(&mut self.engine)?;
        let changed = self.engine.revision() != revision_before;
        let objects = self.engine.design().objects.len();
        let mut refused: Option<String> = None;
        if let Some(max) = self.limits.max_objects
            && objects > max
            && objects > objects_before
        {
            refused = Some(format!(
                "Kasnak Web designs can have up to {} objects (this change would make {}). {DESKTOP_HINT}",
                fmt_count(max),
                fmt_count(objects)
            ));
        }
        if refused.is_none()
            && let Some(max) = self.limits.max_stitches
        {
            let stitches = self.engine.stitch_pattern().map(|p| p.stitch_count()).unwrap_or(0);
            if stitches > max && stitches > stitches_before {
                refused = Some(format!(
                    "Kasnak Web designs can have up to {} stitches (this change would make {}). {DESKTOP_HINT}",
                    fmt_count(max),
                    fmt_count(stitches)
                ));
            }
        }
        match refused {
            Some(message) => {
                if changed {
                    self.engine.undo();
                    self.refused_redo = Some(self.engine.revision());
                }
                Err(WebError::new(WebError::LIMIT, message))
            }
            None => Ok(out),
        }
    }

    /// `FontInfo` JSON of a `FontRef` (JSON); embedded fonts of this design included.
    pub fn font_info_json(&self, font: &str) -> WebResult<String> {
        let font: FontRef = serde_json::from_str(font).map_err(|e| WebError::parse("font", e))?;
        to_json(&self.engine.font_info(&font)?)
    }

    /// Convert a TrueType / OpenType font: [`frame_bytes`] with `{ name, notes }` + `.kasfont`.
    pub fn convert_font(file_name: &str, bytes: &[u8]) -> WebResult<Vec<u8>> {
        let font = Engine::convert_font(file_name, bytes)?;
        frame_bytes(&ConvertedHeader { name: &font.name, notes: &font.notes }, &font.kasfont)
    }

    /// Text to objects (one undo step, limit-guarded); `DocState` JSON.
    pub fn text_to_objects(&mut self, id: &str) -> WebResult<String> {
        let id = parse_id(id)?;
        self.guarded(|e| e.text_to_objects(id))?;
        self.state_json()
    }

    /// Break a satin into its columns (MA-16; one undo step, limit-guarded); `DocState` JSON.
    pub fn break_into_columns(&mut self, id: &str) -> WebResult<String> {
        let id = parse_id(id)?;
        self.guarded(|e| e.break_into_columns(id))?;
        self.state_json()
    }

    /// `GlyphPlacement[]` JSON.
    pub fn glyph_layout_json(&self, id: &str) -> WebResult<String> {
        to_json(&self.engine.glyph_layout(parse_id(id)?)?)
    }

    /// Roster export (`{ combined, colorway }` JSON) as [`frame_files`].
    pub fn export_roster(&mut self, format: &str, roster: &str) -> WebResult<Vec<u8>> {
        let format = format_of(format)?;
        let o: RosterOptions = options(roster, "roster export options")?;
        frame_files(&self.engine.export_roster(format, o.combined, o.colorway)?)
    }

    /// One machine file per hooping (`ExportOptions` JSON) as [`frame_files`].
    pub fn export_hoopings(&mut self, format: &str, export: &str) -> WebResult<Vec<u8>> {
        let format = format_of(format)?;
        let o: ExportOptions = options(export, "export options")?;
        frame_files(&self.engine.export_hoopings(format, &o)?)
    }

    /// `HoopingPlan` JSON; `preview` = `{ hoopings?, settings? }` JSON (empty = the document's).
    pub fn hooping_plan_json(&mut self, preview: &str) -> WebResult<String> {
        let p: HoopingPreview = options(preview, "hooping preview")?;
        to_json(&self.engine.hooping_plan_with(p.hoopings.as_deref(), p.settings.as_ref())?)
    }

    /// The stitch stream of hooping `index` (hoop coordinates) as a pattern frame.
    pub fn hooping_pattern_frame(&mut self, index: u32) -> WebResult<Vec<u8>> {
        let pattern = self.engine.hooping_pattern(index as usize)?;
        frame_pattern(self.engine.revision(), &pattern)
    }

    /// Split an object at the stitch nearest (`x`, `y`): one undo step, limit-guarded.
    pub fn split_object_at(&mut self, id: &str, x: f64, y: f64) -> WebResult<String> {
        let id = parse_id(id)?;
        self.guarded(|e| e.split_object_at(id, Point::new(x, y)))?;
        self.state_json()
    }

    /// Batch appliqués (`ObjectId[]` JSON): one undo step, limit-guarded.
    pub fn batch_applique(&mut self, ids: &str) -> WebResult<String> {
        let ids: Vec<String> = serde_json::from_str(ids).map_err(|e| WebError::parse("object id list", e))?;
        let ids = ids.iter().map(|i| parse_id(i)).collect::<WebResult<Vec<ObjectId>>>()?;
        self.guarded(|e| e.batch_applique(&ids))?;
        self.state_json()
    }

    /// `MotifInfo[]` JSON of the built-in motifs and fill patterns (computed once).
    pub fn builtin_motifs_json() -> WebResult<String> {
        static JSON: OnceLock<String> = OnceLock::new();
        if let Some(j) = JSON.get() {
            return Ok(j.clone());
        }
        let motifs: Vec<Motif> = Engine::builtin_motifs();
        let j = to_json(&motifs)?;
        Ok(JSON.get_or_init(|| j).clone())
    }

    /// `Motif` JSON made from an object's drawing; not applied.
    pub fn motif_from_object_json(&self, id: &str) -> WebResult<String> {
        to_json(&self.engine.motif_from_object(parse_id(id)?)?)
    }
}
