//! Read-only preview and metadata of EMB embroidery files (PLAN.md decision D-34).
//!
//! An EMB file is an OLE2 compound file (public spec [MS-CFB]). Kasnak reads only:
//! - the standard `\u{5}SummaryInformation` property set (public spec [MS-OLEPS]): title,
//!   subject, author, comments, creation and last-save dates;
//! - the `TRUEVIEW_ICON` stream: a 4-byte length prefix followed by a zlib stream holding a
//!   JPEG preview of the design (falls back to `DESIGN_ICON` if that holds a JPEG).
//!
//! The design data stream (`DesignDocument`) is encrypted by its vendor. Kasnak never reads,
//! decrypts or interprets it; its presence is only used to recognise the file type. The
//! stitches of an EMB design must be exported to an open machine format (DST, VP3, PES…)
//! with the original software or the vendor's viewer.
//!
//! The format facts above were learned only by inspecting a user's own file with public
//! format specifications; no third-party code or reverse-engineering notes were used.

use crate::cfb::{Cfb, SIGNATURE};
use crate::propset::{self, Prop};
use kasnak_core::{Error, Result};
use std::io::Read;

/// Largest EMB file accepted.
pub const MAX_EMB_BYTES: usize = 128 * 1024 * 1024;
/// Largest preview stream / decompressed preview accepted.
const MAX_PREVIEW_BYTES: u64 = 16 * 1024 * 1024;
/// Largest SummaryInformation stream accepted.
const MAX_SUMMARY_BYTES: u64 = 1024 * 1024;

const SUMMARY_STREAM: &str = "\u{5}SummaryInformation";
const PREVIEW_STREAM: &str = "TRUEVIEW_ICON";
const ICON_STREAM: &str = "DESIGN_ICON";
/// Streams that identify an EMB file (only their names are looked at).
const EMB_STREAMS: [&str; 3] = ["DesignDocument", PREVIEW_STREAM, ICON_STREAM];

/// What Kasnak can show of an EMB file: document properties and the embedded preview.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EmbInfo {
    /// Title (SummaryInformation).
    pub title: Option<String>,
    /// Author (SummaryInformation).
    pub author: Option<String>,
    /// Subject (SummaryInformation).
    pub subject: Option<String>,
    /// Comments (SummaryInformation).
    pub comments: Option<String>,
    /// Creation time, RFC 3339 UTC (SummaryInformation).
    pub created: Option<String>,
    /// Last save time, RFC 3339 UTC (SummaryInformation).
    pub modified: Option<String>,
    /// The embedded design preview, a JPEG image (typically 256 × 256).
    pub preview_jpeg: Option<Vec<u8>>,
}

/// True if `bytes` look like an EMB file: an OLE2 compound file with EMB streams.
pub fn is_emb(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_EMB_BYTES
        && bytes.starts_with(&SIGNATURE)
        && Cfb::parse(bytes).is_ok_and(|c| EMB_STREAMS.iter().any(|n| c.find(n).is_some()))
}

/// Read the document properties and the preview of an EMB file.
///
/// Missing or damaged properties / preview are `None`; only a file that is not an EMB
/// compound file at all is an error. The encrypted design stream is never read.
pub fn read_emb(bytes: &[u8]) -> Result<EmbInfo> {
    if bytes.len() > MAX_EMB_BYTES {
        return Err(Error::Invalid(format!(
            "the EMB file is too large ({} MB; the limit is {} MB)",
            bytes.len().div_ceil(1024 * 1024),
            MAX_EMB_BYTES / (1024 * 1024)
        )));
    }
    let mut cfb =
        Cfb::parse(bytes).map_err(|_| Error::Parse("not an EMB file (no OLE2 compound file)".into()))?;
    if !EMB_STREAMS.iter().any(|n| cfb.find(n).is_some()) {
        return Err(Error::Unsupported(
            "not an EMB embroidery file (compound file without EMB streams)".into(),
        ));
    }

    let mut info = EmbInfo::default();
    if let Some(i) = cfb.find(SUMMARY_STREAM)
        && let Ok(stream) = cfb.read_stream(i, MAX_SUMMARY_BYTES)
    {
        for (id, value) in propset::parse(&stream) {
            let slot = match id {
                propset::PID_TITLE => &mut info.title,
                propset::PID_SUBJECT => &mut info.subject,
                propset::PID_AUTHOR => &mut info.author,
                propset::PID_COMMENTS => &mut info.comments,
                propset::PID_CREATE_DTM => &mut info.created,
                propset::PID_LASTSAVE_DTM => &mut info.modified,
                _ => continue,
            };
            match value {
                Prop::Str(s) | Prop::Time(s) if !s.is_empty() => *slot = Some(s),
                _ => {}
            }
        }
    }

    for name in [PREVIEW_STREAM, ICON_STREAM] {
        if let Some(i) = cfb.find(name)
            && let Ok(stream) = cfb.read_stream(i, MAX_PREVIEW_BYTES)
            && let Some(jpeg) = decode_preview(&stream)
        {
            info.preview_jpeg = Some(jpeg);
            break;
        }
    }
    Ok(info)
}

/// A preview stream: 4-byte length prefix + zlib data holding a JPEG (also accepts zlib
/// without the prefix and a plain JPEG).
fn decode_preview(stream: &[u8]) -> Option<Vec<u8>> {
    for skip in [4usize, 0] {
        let Some(data) = stream.get(skip..) else { continue };
        if is_jpeg(data) {
            return Some(data.to_vec());
        }
        if let Some(out) = inflate(data, MAX_PREVIEW_BYTES)
            && is_jpeg(&out)
        {
            return Some(out);
        }
    }
    None
}

fn is_jpeg(b: &[u8]) -> bool {
    b.len() > 4 && b.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// zlib-decompress at most `limit` bytes (`None` on error or if larger: zip-bomb guard).
fn inflate(data: &[u8], limit: u64) -> Option<Vec<u8>> {
    if data.len() < 2 || data[0] & 0x0F != 8 || (u16::from(data[0]) << 8 | u16::from(data[1])) % 31 != 0 {
        return None; // not a zlib header
    }
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(data).take(limit + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= limit).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfb::build::compound_file;
    use crate::propset::build::*;
    use std::io::Write;

    /// A tiny but structurally valid JPEG (SOI … EOI).
    const JPEG: &[u8] = &[
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 0xFF, 0xD9,
    ];

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(data).unwrap();
        e.finish().unwrap()
    }

    fn preview_stream(jpeg: &[u8]) -> Vec<u8> {
        let mut s = (jpeg.len() as u32).to_le_bytes().to_vec();
        s.extend(zlib(jpeg));
        s
    }

    fn summary() -> Vec<u8> {
        summary_information(&[
            (propset::PID_CODEPAGE, 0x0002, i2(1254)),
            (propset::PID_TITLE, 0x001E, lpstr(b"Ke\xe7i")),
            (propset::PID_AUTHOR, 0x001F, lpwstr("Ayşe")),
            (propset::PID_SUBJECT, 0x001E, lpstr(b"Animals")),
            (propset::PID_COMMENTS, 0x001E, lpstr(b"")),
            (propset::PID_CREATE_DTM, 0x0040, filetime(1_700_000_000)),
            (propset::PID_LASTSAVE_DTM, 0x0040, filetime(1_792_195_200)),
        ])
    }

    #[test]
    fn reads_properties_and_preview() {
        let big_jpeg: Vec<u8> =
            JPEG.iter().copied().chain((0..20_000u32).map(|i| (i * 7 % 256) as u8)).collect();
        let encrypted = vec![0x5Au8; 6000];
        let file = compound_file(&[
            ("\u{5}SummaryInformation", &summary()),
            ("TRUEVIEW_ICON", &preview_stream(&big_jpeg)),
            ("DESIGN_ICON", &preview_stream(JPEG)),
            ("DesignDocument", &encrypted),
        ]);
        assert!(is_emb(&file));
        let info = read_emb(&file).unwrap();
        assert_eq!(info.title.as_deref(), Some("Keçi"));
        assert_eq!(info.author.as_deref(), Some("Ayşe"));
        assert_eq!(info.subject.as_deref(), Some("Animals"));
        assert_eq!(info.comments, None, "empty strings are unknown");
        assert_eq!(info.created.as_deref(), Some("2023-11-14T22:13:20Z"));
        assert_eq!(info.modified.as_deref(), Some("2026-10-17T00:00:00Z"));
        assert_eq!(info.preview_jpeg.as_deref(), Some(big_jpeg.as_slice()));
    }

    #[test]
    fn missing_parts_are_none() {
        // Only the small icon (mini stream) and no properties.
        let file = compound_file(&[("DESIGN_ICON", &preview_stream(JPEG)), ("DesignDocument", b"x")]);
        let info = read_emb(&file).unwrap();
        assert_eq!(info.preview_jpeg.as_deref(), Some(JPEG));
        assert_eq!(info.title, None);
        // Preview that is not a JPEG / not zlib.
        let file =
            compound_file(&[("TRUEVIEW_ICON", &preview_stream(b"not a jpeg at all")), ("Junk", b"\x00\x01")]);
        assert_eq!(read_emb(&file).unwrap().preview_jpeg, None);
        let file = compound_file(&[("TRUEVIEW_ICON", b"\x10\x00\x00\x00garbage-garbage")]);
        assert_eq!(read_emb(&file).unwrap(), EmbInfo::default());
    }

    #[test]
    fn non_emb_inputs() {
        let other = compound_file(&[("WordDocument", b"hello")]);
        assert!(!is_emb(&other));
        assert!(matches!(read_emb(&other), Err(Error::Unsupported(_))));
        for junk in [&b""[..], b"garbage", &SIGNATURE, b"PK\x03\x04"] {
            assert!(!is_emb(junk));
            assert!(read_emb(junk).is_err());
        }
    }

    #[test]
    fn zlib_bomb_preview_is_rejected() {
        let zeros = vec![0u8; 20 * 1024 * 1024];
        let mut bomb = JPEG[..4].to_vec();
        bomb.extend_from_slice(&zeros);
        let file = compound_file(&[("TRUEVIEW_ICON", &preview_stream(&bomb)), ("DesignDocument", b"x")]);
        assert!(file.len() < 200_000, "{}", file.len());
        assert_eq!(read_emb(&file).unwrap().preview_jpeg, None);
    }

    #[test]
    fn corrupted_files_never_panic() {
        let file = compound_file(&[
            ("\u{5}SummaryInformation", &summary()),
            ("TRUEVIEW_ICON", &preview_stream(&[JPEG, &[0u8; 5000][..]].concat())),
            ("DesignDocument", &[1u8; 700][..]),
        ]);
        for len in (0..file.len()).step_by(29) {
            let _ = read_emb(&file[..len]);
            let _ = is_emb(&file[..len]);
        }
        let mut state: u64 = 0x2545_F491_4F6C_DD1D;
        for _ in 0..3000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let mut copy = file.clone();
            let pos = (state % copy.len() as u64) as usize;
            copy[pos] = (state >> 40) as u8;
            let _ = read_emb(&copy);
        }
    }

    /// Manual check against a real file: `KASNAK_EMB_SAMPLE=<path> cargo test -p kasnak-file
    /// emb_sample -- --nocapture` (never commit EMB files to the repository).
    #[test]
    fn emb_sample() {
        let Ok(path) = std::env::var("KASNAK_EMB_SAMPLE") else { return };
        let bytes = std::fs::read(&path).unwrap();
        let c = Cfb::parse(&bytes).unwrap();
        eprintln!("streams: {:?}", c.stream_names());
        let mut c = c;
        if let Some(i) = c.find(SUMMARY_STREAM) {
            let s = c.read_stream(i, MAX_SUMMARY_BYTES).unwrap();
            eprintln!("summary: {} bytes, head {:02x?}", s.len(), &s[..s.len().min(64)]);
            eprintln!("properties: {:?}", propset::parse(&s));
        }
        assert!(is_emb(&bytes));
        let info = read_emb(&bytes).unwrap();
        eprintln!(
            "title {:?} author {:?} subject {:?} comments {:?} created {:?} modified {:?} preview {:?} bytes",
            info.title,
            info.author,
            info.subject,
            info.comments,
            info.created,
            info.modified,
            info.preview_jpeg.as_ref().map(Vec::len)
        );
        if let (Ok(out), Some(jpeg)) = (std::env::var("KASNAK_EMB_OUT"), &info.preview_jpeg) {
            std::fs::write(out, jpeg).unwrap();
        }
    }
}
