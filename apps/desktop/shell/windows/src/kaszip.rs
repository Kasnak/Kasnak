//! Minimal, defensive zip reader for `.kas` thumbnails (platform independent, unit-tested).
//!
//! Reads only what a thumbnail needs: the end-of-central-directory record, the central
//! directory, one local file header and one entry's data. The entry is `thumbnail.jpg`
//! (PLAN.md D-35) or, for older files, `preview.png`. Entries may be stored or deflated.
//!
//! Hostile input is expected (files come from the internet and Explorer parses them without
//! asking): every offset and size is bounds-checked, sizes are capped by [`Limits`], zip64
//! and encrypted entries are refused, and nothing here panics on bad data.

use std::fmt;

/// Entry written by current Kasnak versions (512×512 JPEG, stored).
pub const THUMBNAIL_ENTRY: &str = "thumbnail.jpg";
/// Entry written by older Kasnak versions (256×256 PNG with alpha).
pub const PREVIEW_ENTRY: &str = "preview.png";

const EOCD_SIG: u32 = 0x0605_4b50;
const CDH_SIG: u32 = 0x0201_4b50;
const LFH_SIG: u32 = 0x0403_4b50;
const EOCD_LEN: u64 = 22;
const CDH_LEN: usize = 46;
const LFH_LEN: u64 = 30;

/// Size limits for untrusted files.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Largest central directory read (bytes).
    pub max_central_directory: u32,
    /// Largest image entry, compressed or uncompressed (bytes).
    pub max_image: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { max_central_directory: 4 << 20, max_image: 32 << 20 }
    }
}

/// Why no thumbnail could be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZipError {
    /// Reading from the underlying stream failed.
    Io(String),
    /// Not a zip archive, or a structurally broken one.
    Malformed(&'static str),
    /// Zip64, multi-disk, encrypted or an unknown compression method.
    Unsupported(&'static str),
    /// An entry or directory exceeds [`Limits`].
    TooLarge,
    /// The archive has neither `thumbnail.jpg` nor `preview.png`.
    NotFound,
}

impl fmt::Display for ZipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ZipError::Io(e) => write!(f, "read error: {e}"),
            ZipError::Malformed(w) => write!(f, "malformed zip: {w}"),
            ZipError::Unsupported(w) => write!(f, "unsupported zip: {w}"),
            ZipError::TooLarge => f.write_str("entry too large"),
            ZipError::NotFound => f.write_str("no thumbnail in file"),
        }
    }
}

impl std::error::Error for ZipError {}

/// Random-access source (a byte slice in tests, an `IStream` in the shell extension).
pub trait ReadAt {
    /// Total size in bytes.
    fn size(&self) -> Result<u64, ZipError>;
    /// Fill `buf` from `offset`; short reads are errors.
    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), ZipError>;
}

impl ReadAt for [u8] {
    fn size(&self) -> Result<u64, ZipError> {
        Ok(self.len() as u64)
    }

    fn read_exact_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), ZipError> {
        let start = usize::try_from(offset).map_err(|_| ZipError::Malformed("offset"))?;
        let end = start.checked_add(buf.len()).ok_or(ZipError::Malformed("offset"))?;
        let src = self.get(start..end).ok_or(ZipError::Malformed("truncated"))?;
        buf.copy_from_slice(src);
        Ok(())
    }
}

/// Image format of a thumbnail (detected from its bytes, not its name).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Jpeg,
    Png,
}

/// An extracted thumbnail image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    pub kind: ImageKind,
    /// Entry name it came from.
    pub entry: &'static str,
    pub bytes: Vec<u8>,
}

fn u16_at(b: &[u8], i: usize) -> Result<u16, ZipError> {
    b.get(i..i + 2).map(|s| u16::from_le_bytes([s[0], s[1]])).ok_or(ZipError::Malformed("truncated record"))
}

fn u32_at(b: &[u8], i: usize) -> Result<u32, ZipError> {
    b.get(i..i + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or(ZipError::Malformed("truncated record"))
}

fn read_vec<R: ReadAt + ?Sized>(r: &R, offset: u64, len: usize) -> Result<Vec<u8>, ZipError> {
    let mut buf = vec![0u8; len];
    r.read_exact_at(offset, &mut buf)?;
    Ok(buf)
}

/// Central directory facts about one entry.
#[derive(Debug, Clone, Copy)]
struct Entry {
    method: u16,
    compressed: u32,
    uncompressed: u32,
    local_offset: u32,
}

/// Locate the end-of-central-directory record; returns (offset, entries, cd size, cd offset).
fn find_eocd<R: ReadAt + ?Sized>(r: &R, size: u64) -> Result<(u64, u16, u32, u32), ZipError> {
    if size < EOCD_LEN {
        return Err(ZipError::Malformed("too small"));
    }
    if size > u64::from(u32::MAX) {
        return Err(ZipError::Unsupported("zip64"));
    }
    let tail_len = size.min(EOCD_LEN + 0xFFFF);
    let tail_start = size - tail_len;
    let tail = read_vec(r, tail_start, tail_len as usize)?;
    // Scan backwards; the comment length must reach exactly to the end of the file.
    let mut i = tail.len() - EOCD_LEN as usize;
    loop {
        if u32_at(&tail, i)? == EOCD_SIG {
            let comment = u16_at(&tail, i + 20)? as usize;
            if i + EOCD_LEN as usize + comment == tail.len() {
                let disk = u16_at(&tail, i + 4)?;
                let cd_disk = u16_at(&tail, i + 6)?;
                let on_disk = u16_at(&tail, i + 8)?;
                let total = u16_at(&tail, i + 10)?;
                let cd_size = u32_at(&tail, i + 12)?;
                let cd_offset = u32_at(&tail, i + 16)?;
                if total == 0xFFFF || cd_size == u32::MAX || cd_offset == u32::MAX {
                    return Err(ZipError::Unsupported("zip64"));
                }
                if disk != 0 || cd_disk != 0 || on_disk != total {
                    return Err(ZipError::Unsupported("multi-disk"));
                }
                return Ok((tail_start + i as u64, total, cd_size, cd_offset));
            }
        }
        if i == 0 {
            return Err(ZipError::Malformed("no end of central directory"));
        }
        i -= 1;
    }
}

/// Extract the thumbnail (`thumbnail.jpg`, else `preview.png`) from a `.kas` zip.
pub fn find_thumbnail<R: ReadAt + ?Sized>(r: &R, limits: &Limits) -> Result<Thumbnail, ZipError> {
    let size = r.size()?;
    let (eocd_offset, total, cd_size, cd_offset) = find_eocd(r, size)?;
    if cd_size > limits.max_central_directory {
        return Err(ZipError::TooLarge);
    }
    if u64::from(cd_offset) + u64::from(cd_size) > eocd_offset {
        return Err(ZipError::Malformed("central directory out of range"));
    }
    let cd = read_vec(r, u64::from(cd_offset), cd_size as usize)?;

    let mut thumbnail = None;
    let mut preview = None;
    let mut pos = 0usize;
    for _ in 0..total {
        if u32_at(&cd, pos)? != CDH_SIG {
            return Err(ZipError::Malformed("bad central directory entry"));
        }
        let flags = u16_at(&cd, pos + 8)?;
        let method = u16_at(&cd, pos + 10)?;
        let compressed = u32_at(&cd, pos + 20)?;
        let uncompressed = u32_at(&cd, pos + 24)?;
        let name_len = u16_at(&cd, pos + 28)? as usize;
        let extra_len = u16_at(&cd, pos + 30)? as usize;
        let comment_len = u16_at(&cd, pos + 32)? as usize;
        let local_offset = u32_at(&cd, pos + 42)?;
        let name_start = pos + CDH_LEN;
        let name = cd.get(name_start..name_start + name_len).ok_or(ZipError::Malformed("entry name"))?;
        let entry = Entry { method, compressed, uncompressed, local_offset };
        let encrypted = flags & 1 != 0;
        if name == THUMBNAIL_ENTRY.as_bytes() && !encrypted {
            thumbnail = Some(entry);
        } else if name == PREVIEW_ENTRY.as_bytes() && !encrypted {
            preview = Some(entry);
        }
        pos = name_start + name_len + extra_len + comment_len;
    }

    let candidates = [(THUMBNAIL_ENTRY, thumbnail), (PREVIEW_ENTRY, preview)];
    let mut last_err = ZipError::NotFound;
    for (name, entry) in candidates {
        let Some(entry) = entry else { continue };
        match read_entry(r, &entry, u64::from(cd_offset), limits) {
            Ok(bytes) => match sniff(&bytes) {
                Some(kind) => return Ok(Thumbnail { kind, entry: name, bytes }),
                None => last_err = ZipError::Malformed("entry is not a JPEG or PNG image"),
            },
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

fn read_entry<R: ReadAt + ?Sized>(
    r: &R,
    e: &Entry,
    data_end: u64,
    limits: &Limits,
) -> Result<Vec<u8>, ZipError> {
    if e.compressed > limits.max_image || e.uncompressed > limits.max_image {
        return Err(ZipError::TooLarge);
    }
    let lfh_offset = u64::from(e.local_offset);
    if lfh_offset + LFH_LEN > data_end {
        return Err(ZipError::Malformed("local header out of range"));
    }
    let lfh = read_vec(r, lfh_offset, LFH_LEN as usize)?;
    if u32_at(&lfh, 0)? != LFH_SIG {
        return Err(ZipError::Malformed("bad local header"));
    }
    let name_len = u64::from(u16_at(&lfh, 26)?);
    let extra_len = u64::from(u16_at(&lfh, 28)?);
    let data_offset = lfh_offset + LFH_LEN + name_len + extra_len;
    if data_offset + u64::from(e.compressed) > data_end {
        return Err(ZipError::Malformed("entry data out of range"));
    }
    let data = read_vec(r, data_offset, e.compressed as usize)?;
    match e.method {
        0 => {
            if e.compressed != e.uncompressed {
                return Err(ZipError::Malformed("stored entry size mismatch"));
            }
            Ok(data)
        }
        8 => {
            let out = miniz_oxide::inflate::decompress_to_vec_with_limit(&data, e.uncompressed as usize)
                .map_err(|_| ZipError::Malformed("bad deflate data"))?;
            if out.len() != e.uncompressed as usize {
                return Err(ZipError::Malformed("deflated size mismatch"));
            }
            Ok(out)
        }
        _ => Err(ZipError::Unsupported("compression method")),
    }
}

/// JPEG or PNG by signature.
pub fn sniff(bytes: &[u8]) -> Option<ImageKind> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageKind::Jpeg)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageKind::Png)
    } else {
        None
    }
}

/// Size `(w, h)` that fits `max × max` keeping the aspect ratio; never upscales, never 0.
pub fn fit_within(width: u32, height: u32, max: u32) -> (u32, u32) {
    let max = max.max(1);
    if width == 0 || height == 0 {
        return (1, 1);
    }
    if width <= max && height <= max {
        return (width, height);
    }
    let scale = f64::from(max) / f64::from(width.max(height));
    let w = ((f64::from(width) * scale).round() as u32).clamp(1, max);
    let h = ((f64::from(height) * scale).round() as u32).clamp(1, max);
    (w, h)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// One zip entry for [`build_zip`]: name, payload, deflate it?
    pub(crate) struct TestEntry<'a>(pub &'a str, pub &'a [u8], pub bool);

    /// Build a zip archive (stored or deflated entries, optional archive comment).
    pub(crate) fn build_zip(entries: &[TestEntry<'_>], comment: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for TestEntry(name, data, deflate) in entries {
            let payload =
                if *deflate { miniz_oxide::deflate::compress_to_vec(data, 6) } else { data.to_vec() };
            let method: u16 = if *deflate { 8 } else { 0 };
            let offset = out.len() as u32;
            let extra = b"\x99\x99\x02\x00ab"; // local extra field differs from the central one
            out.extend_from_slice(&LFH_SIG.to_le_bytes());
            out.extend_from_slice(&[20, 0, 0, 0]);
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&[0; 8]); // time, date, crc (unused by the reader)
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&(extra.len() as u16).to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(extra);
            out.extend_from_slice(&payload);

            central.extend_from_slice(&CDH_SIG.to_le_bytes());
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0]);
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&[0; 8]);
            central.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 12]); // extra, comment, disk, int attr, ext attr
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_offset = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&EOCD_SIG.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&(comment.len() as u16).to_le_bytes());
        out.extend_from_slice(comment);
        out
    }

    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3, 0xFF, 0xD9];
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-rest-of-png";

    fn find(bytes: &[u8]) -> Result<Thumbnail, ZipError> {
        find_thumbnail(bytes, &Limits::default())
    }

    #[test]
    fn prefers_thumbnail_jpg() {
        let zip = build_zip(
            &[
                TestEntry("manifest.json", b"{}", false),
                TestEntry("preview.png", PNG, false),
                TestEntry("thumbnail.jpg", JPEG, false),
                TestEntry("design.json", b"{\"objects\":[]}", true),
            ],
            b"",
        );
        let t = find(&zip).unwrap();
        assert_eq!(t.kind, ImageKind::Jpeg);
        assert_eq!(t.entry, THUMBNAIL_ENTRY);
        assert_eq!(t.bytes, JPEG);
    }

    #[test]
    fn falls_back_to_preview_png_and_handles_comments_and_deflate() {
        let zip = build_zip(
            &[TestEntry("design.json", b"{}", true), TestEntry("preview.png", PNG, true)],
            b"archive comment",
        );
        let t = find(&zip).unwrap();
        assert_eq!((t.kind, t.entry), (ImageKind::Png, PREVIEW_ENTRY));
        assert_eq!(t.bytes, PNG);
    }

    #[test]
    fn broken_thumbnail_falls_back_to_preview() {
        let zip = build_zip(
            &[TestEntry("thumbnail.jpg", b"not an image", false), TestEntry("preview.png", PNG, false)],
            b"",
        );
        assert_eq!(find(&zip).unwrap().entry, PREVIEW_ENTRY);
    }

    #[test]
    fn missing_images_and_garbage() {
        let zip = build_zip(&[TestEntry("design.json", b"{}", false)], b"");
        assert_eq!(find(&zip), Err(ZipError::NotFound));
        assert!(matches!(find(b""), Err(ZipError::Malformed(_))));
        assert!(matches!(find(&[0u8; 100]), Err(ZipError::Malformed(_))));
        assert!(matches!(find(b"{\"legacy\": \"json design\"}"), Err(ZipError::Malformed(_))));
    }

    #[test]
    fn every_truncation_fails_cleanly() {
        let zip =
            build_zip(&[TestEntry("preview.png", PNG, false), TestEntry("thumbnail.jpg", JPEG, true)], b"");
        for len in 0..zip.len() {
            let _ = find(&zip[..len]); // must not panic
        }
        // Flip every byte once: still no panic.
        for i in 0..zip.len() {
            let mut z = zip.clone();
            z[i] ^= 0xA5;
            let _ = find(&z);
        }
    }

    #[test]
    fn limits_are_enforced() {
        let big = vec![0xFFu8; 4096];
        let zip = build_zip(&[TestEntry("thumbnail.jpg", &big, false)], b"");
        let tight = Limits { max_central_directory: 1 << 20, max_image: 1024 };
        assert_eq!(find_thumbnail(zip.as_slice(), &tight), Err(ZipError::TooLarge));
        let tiny_cd = Limits { max_central_directory: 10, max_image: 1 << 20 };
        assert_eq!(find_thumbnail(zip.as_slice(), &tiny_cd), Err(ZipError::TooLarge));
    }

    #[test]
    fn zip64_and_bad_offsets_are_refused() {
        let mut zip = build_zip(&[TestEntry("thumbnail.jpg", JPEG, false)], b"");
        let eocd = zip.len() - 22;
        let mut z64 = zip.clone();
        z64[eocd + 16..eocd + 20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(find(&z64), Err(ZipError::Unsupported("zip64")));
        // Local header offset pointing past the data.
        let cd_offset = u32::from_le_bytes(zip[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
        zip[cd_offset + 42..cd_offset + 46].copy_from_slice(&1_000_000u32.to_le_bytes());
        assert!(matches!(find(&zip), Err(ZipError::Malformed(_))));
    }

    #[test]
    fn fitting() {
        assert_eq!(fit_within(512, 512, 256), (256, 256));
        assert_eq!(fit_within(512, 256, 96), (96, 48));
        assert_eq!(fit_within(100, 400, 256), (64, 256));
        assert_eq!(fit_within(64, 32, 256), (64, 32), "never upscale");
        assert_eq!(fit_within(10_000, 1, 32), (32, 1));
        assert_eq!(fit_within(0, 5, 32), (1, 1));
        assert_eq!(fit_within(5, 5, 0), (1, 1));
    }
}
