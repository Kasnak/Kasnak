//! The zip container: reading with hard limits (zip-bomb protection) and writing.

use crate::{CACHE_DIR, DESIGN_ENTRY, MANIFEST_ENTRY, PREVIEW_ENTRY, THUMBNAIL_ENTRY};
use kasnak_core::{Error, Result};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MIB: u64 = 1024 * 1024;

/// Size limits applied when reading `.kas` files (they may come from the internet).
///
/// Sizes are checked against the bytes actually decompressed, not the sizes declared in the
/// zip headers (which can lie).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Maximum size of the `.kas` file itself.
    pub max_file_bytes: u64,
    /// Maximum number of zip entries.
    pub max_entries: usize,
    /// Maximum uncompressed size of `design.json`.
    pub max_design_bytes: u64,
    /// Maximum uncompressed size of `manifest.json`.
    pub max_manifest_bytes: u64,
    /// Maximum uncompressed size of `preview.png`.
    pub max_preview_bytes: u64,
    /// Maximum uncompressed size of any other entry (`assets/...`).
    pub max_entry_bytes: u64,
    /// Maximum total uncompressed size of everything read from one file.
    pub max_total_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_file_bytes: 256 * MIB,
            max_entries: 4096,
            max_design_bytes: 256 * MIB,
            max_manifest_bytes: MIB,
            max_preview_bytes: 16 * MIB,
            max_entry_bytes: 64 * MIB,
            max_total_bytes: 512 * MIB,
        }
    }
}

/// Which entries to extract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Want {
    /// Everything (manifest, design, preview and other entries).
    All,
    /// Manifest, design and preview only (other entries are skipped without decompressing).
    Design,
    /// Only the manifest.
    Manifest,
    /// Only the preview image.
    Preview,
}

/// Raw entries of a `.kas` container.
#[derive(Debug, Default)]
pub(crate) struct RawKas {
    pub manifest: Option<Vec<u8>>,
    pub design: Option<Vec<u8>>,
    pub preview: Option<Vec<u8>>,
    pub thumbnail: Option<Vec<u8>>,
    pub others: Vec<(String, Vec<u8>)>,
}

/// True if `bytes` start like a zip archive.
pub(crate) fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06")
}

fn zip_err(e: zip::result::ZipError) -> Error {
    Error::Parse(format!("corrupted .kas file: {e}"))
}

/// Entry names that must not be kept: absolute paths, parent references, backslashes.
fn is_safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains('\\')
        && !name.contains('\0')
        && !name.split('/').any(|c| c == "..")
}

/// Read at most `limit` bytes; more data is an error (truncated reads would hide zip bombs).
fn read_limited<R: Read>(reader: R, declared: u64, limit: u64, name: &str) -> Result<Vec<u8>> {
    if declared > limit {
        return Err(too_large(name, limit));
    }
    let mut buf = Vec::with_capacity(declared.min(limit).min(MIB) as usize);
    reader
        .take(limit + 1)
        .read_to_end(&mut buf)
        .map_err(|e| Error::Parse(format!("corrupted .kas file: cannot read {name}: {e}")))?;
    if buf.len() as u64 > limit {
        return Err(too_large(name, limit));
    }
    Ok(buf)
}

fn too_large(name: &str, limit: u64) -> Error {
    Error::Invalid(format!(
        "{name} in the .kas file is larger than the limit of {} MB (corrupted file or zip bomb)",
        limit.div_ceil(MIB)
    ))
}

/// Extract the entries selected by `want` from a zip archive.
pub(crate) fn read_zip(bytes: &[u8], limits: &Limits, want: Want) -> Result<RawKas> {
    if bytes.len() as u64 > limits.max_file_bytes {
        return Err(Error::Invalid(format!(
            "the .kas file is too large ({} MB; the limit is {} MB)",
            (bytes.len() as u64).div_ceil(MIB),
            limits.max_file_bytes / MIB
        )));
    }
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(zip_err)?;
    if zip.len() > limits.max_entries {
        return Err(Error::Invalid(format!(
            "the .kas file has too many entries ({}; the limit is {})",
            zip.len(),
            limits.max_entries
        )));
    }
    let mut raw = RawKas::default();
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let file = zip.by_index(i).map_err(zip_err)?;
        if file.is_dir() {
            continue;
        }
        let name = file.name().map_err(zip_err)?.into_owned();
        let (slot_limit, wanted) = match name.as_str() {
            MANIFEST_ENTRY => (limits.max_manifest_bytes, raw.manifest.is_none() && want != Want::Preview),
            DESIGN_ENTRY => {
                (limits.max_design_bytes, raw.design.is_none() && matches!(want, Want::All | Want::Design))
            }
            PREVIEW_ENTRY => (
                limits.max_preview_bytes,
                raw.preview.is_none() && matches!(want, Want::All | Want::Design | Want::Preview),
            ),
            THUMBNAIL_ENTRY => (
                limits.max_preview_bytes,
                raw.thumbnail.is_none() && matches!(want, Want::All | Want::Design),
            ),
            n if n.starts_with(CACHE_DIR) => (0, false),
            n => (
                limits.max_entry_bytes,
                want == Want::All && is_safe_name(n) && !raw.others.iter().any(|(o, _)| o == n),
            ),
        };
        if !wanted {
            continue;
        }
        if file.encrypted() {
            return Err(Error::Unsupported(format!("encrypted entry {name} in .kas file")));
        }
        let declared = file.size();
        let data = read_limited(file, declared, slot_limit, &name)?;
        total += data.len() as u64;
        if total > limits.max_total_bytes {
            return Err(too_large("the content", limits.max_total_bytes));
        }
        match name.as_str() {
            MANIFEST_ENTRY => raw.manifest = Some(data),
            DESIGN_ENTRY => raw.design = Some(data),
            PREVIEW_ENTRY => raw.preview = Some(data),
            THUMBNAIL_ENTRY => raw.thumbnail = Some(data),
            _ => raw.others.push((name, data)),
        }
    }
    Ok(raw)
}

/// Read one entry by name, touching only the central directory and that entry (no other
/// entry is decompressed). `Ok(None)` if the entry does not exist.
pub(crate) fn read_entry(bytes: &[u8], name: &str, limit: u64) -> Result<Option<Vec<u8>>> {
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(zip_err)?;
    let Some(i) = zip.index_for_name(name) else { return Ok(None) };
    let file = zip.by_index(i).map_err(zip_err)?;
    if file.encrypted() {
        return Err(Error::Unsupported(format!("encrypted entry {name} in .kas file")));
    }
    let declared = file.size();
    read_limited(file, declared, limit, name).map(Some)
}

/// Write a `.kas` zip container.
///
/// `manifest.json` is the first entry and stored uncompressed so file-type sniffers can find
/// `"format": "kasnak-design"` near the start of the file. `thumbnail.jpg` follows, stored so
/// OS shell extensions can copy it out without inflating; `preview.png` is stored (PNG data is
/// already compressed); everything else is deflated.
pub(crate) fn write_zip(
    manifest_json: &[u8],
    thumbnail_jpeg: Option<&[u8]>,
    design_json: &[u8],
    preview_png: Option<&[u8]>,
    others: &[(String, Vec<u8>)],
    mtime: Option<zip::DateTime>,
) -> Result<Vec<u8>> {
    let io = |e: std::io::Error| Error::Io(format!("cannot write .kas: {e}"));
    let zerr = |e: zip::result::ZipError| Error::Io(format!("cannot write .kas: {e}"));
    let mut base = SimpleFileOptions::default();
    if let Some(t) = mtime {
        base = base.last_modified_time(t);
    }
    let stored = base.compression_method(CompressionMethod::Stored);
    let deflated = base.compression_method(CompressionMethod::Deflated).compression_level(Some(6));

    let mut zw = ZipWriter::new(Cursor::new(Vec::new()));
    zw.start_file(MANIFEST_ENTRY, stored).map_err(zerr)?;
    zw.write_all(manifest_json).map_err(io)?;
    if let Some(jpeg) = thumbnail_jpeg {
        // Stored, right after the manifest: OS shell extensions read it without inflating.
        zw.start_file(THUMBNAIL_ENTRY, stored).map_err(zerr)?;
        zw.write_all(jpeg).map_err(io)?;
    }
    zw.start_file(DESIGN_ENTRY, deflated).map_err(zerr)?;
    zw.write_all(design_json).map_err(io)?;
    if let Some(png) = preview_png {
        zw.start_file(PREVIEW_ENTRY, stored).map_err(zerr)?;
        zw.write_all(png).map_err(io)?;
    }
    for (name, data) in others {
        if matches!(name.as_str(), MANIFEST_ENTRY | DESIGN_ENTRY | PREVIEW_ENTRY | THUMBNAIL_ENTRY)
            || name.starts_with(CACHE_DIR)
            || !is_safe_name(name)
            || name.ends_with('/')
        {
            continue;
        }
        zw.start_file(name.as_str(), deflated).map_err(zerr)?;
        zw.write_all(data).map_err(io)?;
    }
    Ok(zw.finish().map_err(zerr)?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_names() {
        assert!(is_safe_name("assets/a.png"));
        assert!(!is_safe_name("../evil"));
        assert!(!is_safe_name("assets/../../evil"));
        assert!(!is_safe_name("/etc/passwd"));
        assert!(!is_safe_name("a\\b"));
        assert!(!is_safe_name(""));
    }

    #[test]
    fn write_then_read() {
        let others =
            vec![("assets/x.bin".to_string(), vec![7u8; 100]), ("cache/stitches.bin".into(), vec![1])];
        let z = write_zip(b"{}", Some(b"\xFF\xD8\xFF"), b"{\"objects\":[]}", Some(b"\x89PNG"), &others, None)
            .unwrap();
        assert!(is_zip(&z));
        let raw = read_zip(&z, &Limits::default(), Want::All).unwrap();
        assert_eq!(raw.manifest.as_deref(), Some(&b"{}"[..]));
        assert_eq!(raw.thumbnail.as_deref(), Some(&b"\xFF\xD8\xFF"[..]));
        assert_eq!(read_entry(&z, "thumbnail.jpg", 100).unwrap().as_deref(), Some(&b"\xFF\xD8\xFF"[..]));
        assert_eq!(read_entry(&z, "missing", 100).unwrap(), None);
        assert_eq!(raw.design.as_deref(), Some(&b"{\"objects\":[]}"[..]));
        assert_eq!(raw.preview.as_deref(), Some(&b"\x89PNG"[..]));
        assert_eq!(raw.others, vec![("assets/x.bin".to_string(), vec![7u8; 100])]);

        let only = read_zip(&z, &Limits::default(), Want::Preview).unwrap();
        assert!(only.manifest.is_none() && only.design.is_none() && only.others.is_empty());
        assert!(only.preview.is_some());
    }

    #[test]
    fn limits_apply_to_real_sizes() {
        let z = write_zip(b"{}", None, &vec![b' '; 10_000], None, &[], None).unwrap();
        let tight = Limits { max_design_bytes: 1000, ..Limits::default() };
        let err = read_zip(&z, &tight, Want::All).unwrap_err();
        assert!(err.to_string().contains("limit"), "{err}");
        let total = Limits { max_total_bytes: 5000, ..Limits::default() };
        assert!(read_zip(&z, &total, Want::All).is_err());
        let file = Limits { max_file_bytes: 10, ..Limits::default() };
        assert!(read_zip(&z, &file, Want::All).is_err());
    }
}
