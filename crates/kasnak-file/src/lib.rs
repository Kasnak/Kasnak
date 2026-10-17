//! # kasnak-file
//!
//! Kasnak's native files (owned by the **io team**): `.kas` design files, versioning and
//! migrations. See `PLAN.md` §8 and `docs/formats/kas.md`.
//!
//! ## Container
//! A `.kas` file is a zip archive:
//!
//! ```text
//! manifest.json   {"format":"kasnak-design","version":1,"min_reader_version":1,"app":…,"created":…,"metadata":{…}}
//! thumbnail.jpg   512 × 512 JPEG for OS shell extensions (stored, second entry; D-35)
//! design.json     serde JSON of kasnak_core::Design (deflated)
//! preview.png     optional transparent preview (stored)
//! assets/…        reserved (images, embedded fonts); kept verbatim on load → save
//! cache/…         reserved for caches; never read, dropped on save
//! ```
//!
//! ## Versioning
//! `manifest.version` is an integer ([`KAS_VERSION`]). Older files are upgraded by migrations
//! on the raw JSON (`migrate` module, `v_n → v_n+1`). Newer files are refused with a clear
//! error unless their `min_reader_version` says this version can still read them.
//! The legacy development format (a bare `Design` JSON document, "version 0") is accepted by
//! [`load_kas`].
//!
//! ## Metadata
//! `manifest.json` may carry a design summary ([`KasMetadata`]: title, author, machine, hoop,
//! fabric, size, counts, threads, app version, `defaults_version`) so file browsers can show
//! it via [`read_metadata`] without touching `design.json`. The engine supplies the stitch
//! statistics with [`save_kas_with_metadata`]; all members are optional when reading.
//!
//! ## Forward compatibility
//! [`load_kas_file`] returns the design together with [`KasExtras`]: unknown `design.json`
//! members, unknown manifest members and unknown zip entries. Passing them to
//! [`save_kas_with_extras`] writes them back, so a newer file survives load → save in an older
//! Kasnak. The frozen pair [`load_kas`] / [`save_kas`] has nowhere to keep them and drops them.
//!
//! ## EMB (read-only preview and metadata, PLAN.md D-34)
//! [`read_emb`] / [`is_emb`] read the document properties and the embedded JPEG preview of an
//! EMB file with a small OLE2 compound-file reader (`cfb` module) and an OLE property-set
//! parser (`propset` module). The vendor-encrypted design stream is never read or decrypted.
//!
//! ## Untrusted input
//! Files come from the internet. Reading enforces [`Limits`] on the file size, the number of
//! entries and the *actually decompressed* size of every entry (zip-bomb protection); JSON
//! nesting is bounded by `serde_json`'s recursion limit. Bad input returns an error, never
//! panics.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`save_kas`], [`load_kas`]

#![warn(missing_docs)]

mod cfb;
mod container;
mod emb;
mod extras;
mod manifest;
mod metadata;
mod migrate;
mod propset;
mod timestamp;

pub use container::Limits;
pub use emb::{EmbInfo, MAX_EMB_BYTES, is_emb, read_emb};
pub use extras::KasExtras;
pub use kasnak_core::defaults::DEFAULTS_VERSION;
pub use manifest::Manifest;
pub use metadata::KasMetadata;

use container::{RawKas, Want};
use kasnak_core::{Design, Error, Result};
use serde::Deserialize;
use serde_json::Value;

/// Value of `manifest.format`.
pub const FORMAT_ID: &str = "kasnak-design";
/// Current `.kas` format version (= `kasnak_core::DESIGN_FORMAT_VERSION`).
pub const KAS_VERSION: u32 = 1;
/// Name of the manifest entry.
pub const MANIFEST_ENTRY: &str = "manifest.json";
/// Name of the design entry.
pub const DESIGN_ENTRY: &str = "design.json";
/// Name of the preview image entry.
pub const PREVIEW_ENTRY: &str = "preview.png";
/// Name of the OS thumbnail entry (JPEG, stored, right after the manifest; PLAN.md D-35).
pub const THUMBNAIL_ENTRY: &str = "thumbnail.jpg";
/// Folder for embedded assets (reserved).
pub const ASSETS_DIR: &str = "assets/";
/// Folder for caches (reserved; never read, never preserved).
pub const CACHE_DIR: &str = "cache/";

const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Everything read from a `.kas` file.
#[derive(Debug, Clone, PartialEq)]
pub struct KasFile {
    /// The design (migrated to the current version).
    pub design: Design,
    /// The manifest as stored in the file (a synthetic one for legacy JSON files).
    pub manifest: Manifest,
    /// `thumbnail.jpg` (OS thumbnail), if present. Not written back automatically: pass a
    /// fresh one when saving (an old one would be stale after editing).
    pub thumbnail_jpeg: Option<Vec<u8>>,
    /// `preview.png`, if present.
    pub preview_png: Option<Vec<u8>>,
    /// Data this version does not understand; pass to [`save_kas_with_extras`] to keep it.
    pub extras: KasExtras,
    /// True if the file was in the legacy bare-JSON format.
    pub legacy_json: bool,
}

impl KasFile {
    /// The design summary stored in the manifest (all members `None` for older files).
    pub fn metadata(&self) -> KasMetadata {
        self.manifest.metadata.clone().unwrap_or_default()
    }

    /// Generation of stitch defaults the design was made with
    /// (`design.settings.defaults_version`; files written before the field existed count as
    /// generation 1).
    pub fn defaults_version(&self) -> u32 {
        self.design.settings.defaults_version
    }
}

/// Serialise a design to `.kas` bytes. `preview_png` is stored as `preview.png` when given.
///
/// A preview that is not a PNG (or larger than [`Limits::max_preview_bytes`]) is silently left
/// out: a broken thumbnail must never prevent saving a design. A design containing NaN or
/// infinite numbers is refused (`Error::Invalid`): JSON cannot represent them, so the file
/// could not be opened again.
pub fn save_kas(design: &Design, preview_png: Option<&[u8]>) -> Result<Vec<u8>> {
    save_kas_with_extras(design, preview_png, &KasExtras::default())
}

/// Like [`save_kas`], and also writes back the unknown data of a previously loaded file.
///
/// The manifest metadata gets the members that come from the design (title, author,
/// machine, hoop, fabric), the app version and the defaults generation, but no stitch
/// statistics; use [`save_kas_with_metadata`] to add those.
pub fn save_kas_with_extras(
    design: &Design,
    preview_png: Option<&[u8]>,
    extras: &KasExtras,
) -> Result<Vec<u8>> {
    save_kas_with_metadata(design, preview_png, extras, &KasMetadata::default())
}

/// Like [`save_kas_with_extras`], with a design summary for `manifest.json`.
///
/// The caller supplies what only the planned stitch pattern knows — typically
/// [`KasMetadata::from_pattern`]: `width_mm`, `height_mm`, `stitch_count`, `color_count`,
/// `trim_count`, `threads`. Title, author, machine, hoop, fabric and `defaults_version`
/// are always taken from `design` (`design.settings.defaults_version` is the source of
/// truth) and `app_version` from this build.
pub fn save_kas_with_metadata(
    design: &Design,
    preview_png: Option<&[u8]>,
    extras: &KasExtras,
    metadata: &KasMetadata,
) -> Result<Vec<u8>> {
    save_kas_with(
        design,
        &KasSave { preview_png, extras: Some(extras), metadata: Some(metadata), ..KasSave::default() },
    )
}

/// Everything that can go into a `.kas` file besides the design (see [`save_kas_with`]).
#[derive(Debug, Clone, Copy, Default)]
pub struct KasSave<'a> {
    /// `preview.png`: transparent PNG preview (left out if not a PNG or > 16 MB).
    pub preview_png: Option<&'a [u8]>,
    /// `thumbnail.jpg`: the 512 × 512 OS thumbnail as JPEG bytes (PLAN.md D-35; e.g.
    /// `kasnak_render::render_thumbnail_jpeg`). Left out if not a JPEG or > 16 MB.
    pub thumbnail_jpeg: Option<&'a [u8]>,
    /// Unknown data of the loaded file to write back.
    pub extras: Option<&'a KasExtras>,
    /// Design summary for the manifest (stitch statistics; see [`save_kas_with_metadata`]).
    pub metadata: Option<&'a KasMetadata>,
}

/// Save with every option ([`KasSave`]); the other `save_kas*` functions call this.
///
/// Zip entry order: `manifest.json` (stored), `thumbnail.jpg` (stored), `design.json`
/// (deflated), `preview.png` (stored), other entries.
pub fn save_kas_with(design: &Design, options: &KasSave) -> Result<Vec<u8>> {
    let no_extras = KasExtras::default();
    let extras = options.extras.unwrap_or(&no_extras);
    let no_metadata = KasMetadata::default();
    let metadata = options.metadata.unwrap_or(&no_metadata);
    let design_json = if extras.has_unknown_fields() {
        let mut value = serde_json::to_value(design)?;
        extras.apply_to_design(&mut value);
        serde_json::to_vec_pretty(&value)?
    } else {
        // Direct serialisation keeps the struct field order (nicer to read when unzipped).
        serde_json::to_vec_pretty(design)?
    };
    // serde_json writes NaN/infinity as `null`, which cannot be read back. Never write a file
    // that would fail to open: check that the JSON parses as a design again.
    if serde_json::from_slice::<Design>(&design_json).is_err() {
        return Err(Error::Invalid(
            "the design contains invalid numbers (NaN or infinity) and cannot be saved".into(),
        ));
    }

    let now = timestamp::now_utc();
    let created = now.map(|t| t.rfc3339()).or_else(|| design.meta.modified.clone());
    let mut manifest = Manifest::current(created);
    manifest.metadata = Some(metadata.clone().complete(design));
    for (k, v) in extras.manifest_extra() {
        manifest.extra.entry(k.clone()).or_insert_with(|| v.clone());
    }
    let manifest_json = serde_json::to_vec_pretty(&manifest)?;

    let limit = Limits::default().max_preview_bytes;
    let preview = options.preview_png.filter(|p| p.starts_with(PNG_SIGNATURE) && p.len() as u64 <= limit);
    let thumbnail = options.thumbnail_jpeg.filter(|j| is_jpeg(j) && j.len() as u64 <= limit);
    container::write_zip(
        &manifest_json,
        thumbnail,
        &design_json,
        preview,
        &extras.entries,
        now.and_then(|t| t.zip_datetime()),
    )
}

/// Load a design from `.kas` bytes (runs migrations for older versions).
///
/// Also accepts the legacy development format (a bare `Design` JSON document).
pub fn load_kas(bytes: &[u8]) -> Result<Design> {
    Ok(load(bytes, &Limits::default(), false)?.design)
}

/// Load a `.kas` file with its manifest, preview and unknown data.
pub fn load_kas_file(bytes: &[u8]) -> Result<KasFile> {
    load(bytes, &Limits::default(), true)
}

/// [`load_kas_file`] with custom size limits.
pub fn load_kas_file_with_limits(bytes: &[u8], limits: &Limits) -> Result<KasFile> {
    load(bytes, limits, true)
}

/// Read only the manifest of a `.kas` file (cheap: `design.json` is not decompressed).
pub fn read_manifest(bytes: &[u8]) -> Result<Manifest> {
    if !container::is_zip(bytes) {
        return Err(not_kas());
    }
    let raw = container::read_zip(bytes, &Limits::default(), Want::Manifest)?;
    let manifest = raw.manifest.ok_or_else(|| Error::Parse("the .kas file has no manifest.json".into()))?;
    Manifest::parse(&manifest)
}

/// Read only the design summary from `manifest.json` (cheap: nothing else is decompressed).
/// Files without a `metadata` section return an all-`None` summary.
pub fn read_metadata(bytes: &[u8]) -> Result<KasMetadata> {
    Ok(read_manifest(bytes)?.metadata.unwrap_or_default())
}

/// The stored `preview.png` bytes, if the file is a `.kas` container that has one.
pub fn read_preview(bytes: &[u8]) -> Option<Vec<u8>> {
    if !container::is_zip(bytes) {
        return None;
    }
    container::read_zip(bytes, &Limits::default(), Want::Preview).ok()?.preview
}

/// Thumbnail for file browsers / OS previews: the stored preview, only if it is a plausible
/// PNG (signature, `IHDR` with sane dimensions). Never parses `design.json`.
pub fn kas_thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    let png = read_preview(bytes)?;
    png_dimensions(&png).filter(|&(w, h)| w > 0 && h > 0 && w <= 16_384 && h <= 16_384)?;
    Some(png)
}

/// The stored `thumbnail.jpg` (512 × 512 JPEG for OS shell extensions, PLAN.md D-35), if
/// present and plausible. Fast: only the zip central directory and that (uncompressed)
/// entry are read; `design.json` is never touched.
pub fn read_thumbnail_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    if !container::is_zip(bytes) || bytes.len() as u64 > Limits::default().max_file_bytes {
        return None;
    }
    let jpeg = container::read_entry(bytes, THUMBNAIL_ENTRY, Limits::default().max_preview_bytes).ok()??;
    is_jpeg(&jpeg).then_some(jpeg)
}

fn is_jpeg(b: &[u8]) -> bool {
    b.len() > 4 && b.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// Width and height from a PNG's `IHDR` chunk.
fn png_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    if !png.starts_with(PNG_SIGNATURE) || png.len() < 24 || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    Some((w, h))
}

fn not_kas() -> Error {
    Error::Parse("not a Kasnak design (.kas) file".into())
}

/// Bytes that start like a JSON object (after an optional UTF-8 BOM and whitespace).
fn looks_like_json(bytes: &[u8]) -> bool {
    let b = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    b.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'{')
}

fn load(bytes: &[u8], limits: &Limits, want_extras: bool) -> Result<KasFile> {
    if container::is_zip(bytes) {
        let want = if want_extras { Want::All } else { Want::Design };
        let raw = container::read_zip(bytes, limits, want)?;
        load_container(raw, want_extras)
    } else if looks_like_json(bytes) {
        if bytes.len() as u64 > limits.max_design_bytes {
            return Err(Error::Invalid("the design file is too large".into()));
        }
        let b = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
        let mut value: Value = parse_json(b)?;
        migrate::migrate(&mut value, 0)?;
        let (mut design, unknown) = design_from_value(&value, want_extras)?;
        if !value.get("settings").is_some_and(|s| s.get("defaults_version").is_some()) {
            design.settings.defaults_version = 1;
        }
        let manifest =
            Manifest { version: 0, min_reader_version: None, app: String::new(), ..Manifest::current(None) };
        let extras = KasExtras { unknown_design: unknown, ..KasExtras::default() };
        Ok(KasFile { design, manifest, thumbnail_jpeg: None, preview_png: None, extras, legacy_json: true })
    } else {
        Err(not_kas())
    }
}

fn load_container(raw: RawKas, want_extras: bool) -> Result<KasFile> {
    let RawKas { manifest, design, preview, thumbnail, others } = raw;
    let manifest = match manifest {
        Some(m) => Manifest::parse(&m)?,
        // Lenient: a re-zipped file without manifest is read as the current version.
        None => Manifest::current(None),
    };
    let from = manifest.readable_version()?;
    let design_bytes = design.ok_or_else(|| Error::Parse("the .kas file has no design.json".into()))?;

    let (mut design, unknown, has_generation) = if from == KAS_VERSION && !want_extras {
        // Fast path: no migration and nothing to preserve.
        let has = contains(&design_bytes, b"\"defaults_version\"");
        (parse_json::<Design>(&design_bytes)?, None, has)
    } else {
        let mut value: Value = parse_json(&design_bytes)?;
        migrate::migrate(&mut value, from)?;
        let has = value.get("settings").is_some_and(|s| s.get("defaults_version").is_some());
        let (d, u) = design_from_value(&value, want_extras)?;
        (d, u, has)
    };
    if !has_generation {
        // Written before `DesignSettings::defaults_version` existed: take the manifest
        // summary's value, else generation 1 (serde would otherwise give the *current* one).
        design.settings.defaults_version =
            manifest.metadata.as_ref().and_then(|m| m.defaults_version).unwrap_or(1);
    }

    let extras =
        KasExtras { unknown_design: unknown, manifest_extra: manifest.extra.clone(), entries: others };
    let thumbnail_jpeg = thumbnail.filter(|j| is_jpeg(j));
    Ok(KasFile { design, manifest, thumbnail_jpeg, preview_png: preview, extras, legacy_json: false })
}

/// True if `needle` occurs in `haystack`.
fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn parse_json<T: for<'de> Deserialize<'de>>(bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|e| Error::Parse(format!("invalid design.json: {e}")))
}

/// Deserialise a (migrated) design and, if asked, find the members it does not know.
fn design_from_value(value: &Value, want_extras: bool) -> Result<(Design, Option<extras::UnknownTree>)> {
    let design = Design::deserialize(value).map_err(|e| Error::Parse(format!("invalid design.json: {e}")))?;
    let unknown = if want_extras { extras::diff(value, &serde_json::to_value(&design)?) } else { None };
    Ok((design, unknown))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_dims() {
        let mut png = PNG_SIGNATURE.to_vec();
        png.extend_from_slice(&[0, 0, 0, 13]);
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&256u32.to_be_bytes());
        png.extend_from_slice(&128u32.to_be_bytes());
        assert_eq!(png_dimensions(&png), Some((256, 128)));
        assert_eq!(png_dimensions(b"nope"), None);
    }

    #[test]
    fn json_sniffing() {
        assert!(looks_like_json(b"  \n{\"a\":1}"));
        assert!(looks_like_json(b"\xEF\xBB\xBF{}"));
        assert!(!looks_like_json(b"[1]"));
        assert!(!looks_like_json(b""));
    }
}
