//! Parser for OLE property set streams (public spec [MS-OLEPS]), enough for the standard
//! `\u{5}SummaryInformation` stream: strings (VT_LPSTR in the set's code page, VT_LPWSTR)
//! and dates (VT_FILETIME). Bounds-checked; malformed properties are skipped.

use crate::timestamp::UtcTime;

const VT_I2: u16 = 0x0002;
const VT_LPSTR: u16 = 0x001E;
const VT_LPWSTR: u16 = 0x001F;
const VT_FILETIME: u16 = 0x0040;

/// Property ids of the SummaryInformation set.
pub(crate) const PID_CODEPAGE: u32 = 1;
pub(crate) const PID_TITLE: u32 = 2;
pub(crate) const PID_SUBJECT: u32 = 3;
pub(crate) const PID_AUTHOR: u32 = 4;
pub(crate) const PID_COMMENTS: u32 = 6;
pub(crate) const PID_CREATE_DTM: u32 = 12;
pub(crate) const PID_LASTSAVE_DTM: u32 = 13;

/// Longest string kept (characters).
const MAX_STRING: usize = 4096;
/// Most properties read from one set.
const MAX_PROPERTIES: usize = 1024;

/// A decoded property value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Prop {
    Str(String),
    /// RFC 3339 UTC.
    Time(String),
    Int(i32),
}

fn u16_at(b: &[u8], off: usize) -> Option<u16> {
    b.get(off..off.checked_add(2)?).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], off: usize) -> Option<u32> {
    b.get(off..off.checked_add(4)?).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Properties `(id, value)` of the first property set in the stream.
pub(crate) fn parse(stream: &[u8]) -> Vec<(u32, Prop)> {
    let mut out = Vec::new();
    if u16_at(stream, 0) != Some(0xFFFE) {
        return out;
    }
    let Some(set_off) = u32_at(stream, 44).map(|v| v as usize) else { return out };
    let Some(set) = stream.get(set_off..) else { return out };
    let count = u32_at(set, 4).unwrap_or(0) as usize;
    // First pass: the code page for VT_LPSTR.
    let entries: Vec<(u32, usize)> = (0..count.min(MAX_PROPERTIES))
        .map_while(|i| Some((u32_at(set, 8 + 8 * i)?, u32_at(set, 12 + 8 * i)? as usize)))
        .collect();
    let codepage = entries
        .iter()
        .find(|(id, _)| *id == PID_CODEPAGE)
        .and_then(|&(_, off)| (u16_at(set, off)? == VT_I2).then(|| u16_at(set, off.checked_add(4)?))?)
        .unwrap_or(1252);
    for &(id, off) in &entries {
        if id == PID_CODEPAGE || id == 0 {
            continue;
        }
        if let Some(v) = value(set, off, codepage) {
            out.push((id, v));
        }
    }
    out
}

fn value(set: &[u8], off: usize, codepage: u16) -> Option<Prop> {
    let ty = u16_at(set, off)?;
    let data = off.checked_add(4)?;
    match ty {
        VT_LPSTR => {
            let len = u32_at(set, data)? as usize;
            let start = data.checked_add(4)?;
            let bytes = set.get(start..start.checked_add(len)?)?;
            let bytes = bytes.split(|&b| b == 0).next().unwrap_or(&[]);
            Some(Prop::Str(clean(&decode_codepage(bytes, codepage))))
        }
        VT_LPWSTR => {
            let chars = u32_at(set, data)? as usize;
            let start = data.checked_add(4)?;
            let bytes = set.get(start..start.checked_add(chars.checked_mul(2)?)?)?;
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|&u| u != 0)
                .collect();
            Some(Prop::Str(clean(&String::from_utf16_lossy(&units))))
        }
        VT_FILETIME => {
            let lo = u64::from(u32_at(set, data)?);
            let hi = u64::from(u32_at(set, data.checked_add(4)?)?);
            filetime_to_rfc3339((hi << 32) | lo).map(Prop::Time)
        }
        VT_I2 => Some(Prop::Int(i32::from(u16_at(set, data)? as i16))),
        _ => None,
    }
}

/// Trim, drop control characters and cap the length.
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(MAX_STRING)
        .collect::<String>()
        .trim()
        .to_string()
}

/// FILETIME (100 ns since 1601-01-01 UTC) to RFC 3339; `None` for zero/absurd values.
pub(crate) fn filetime_to_rfc3339(ft: u64) -> Option<String> {
    const EPOCH_DIFF: i64 = 11_644_473_600; // seconds from 1601-01-01 to 1970-01-01
    if ft == 0 {
        return None;
    }
    let secs = (ft / 10_000_000) as i64 - EPOCH_DIFF;
    // Plausible range only (1980..2200).
    (315_532_800..7_258_118_400).contains(&secs).then(|| UtcTime::from_unix(secs).rfc3339())
}

/// Decode single-byte text in a Windows code page. UTF-8 (65001) and UTF-16 (1200) are
/// handled; Windows-1254 (Turkish) and Windows-1252 (Western, also the fallback) have
/// tables; other code pages fall back to 1252.
fn decode_codepage(bytes: &[u8], codepage: u16) -> String {
    match codepage {
        65001 => String::from_utf8_lossy(bytes).into_owned(),
        1200 => {
            let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
            String::from_utf16_lossy(&units)
        }
        1254 => bytes.iter().map(|&b| cp1254(b)).collect(),
        _ => bytes.iter().map(|&b| cp1252(b)).collect(),
    }
}

/// Windows-1252 (public code page table): Latin-1 except 0x80–0x9F.
fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
        '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => HIGH[(b - 0x80) as usize],
        _ => b as char,
    }
}

/// Windows-1254 (public code page table): Windows-1252 with Turkish letters in six places
/// and a few unassigned positions in 0x80–0x9F.
fn cp1254(b: u8) -> char {
    match b {
        0x8E | 0x9E => '\u{FFFD}',
        0xD0 => 'Ğ',
        0xDD => 'İ',
        0xDE => 'Ş',
        0xF0 => 'ğ',
        0xFD => 'ı',
        0xFE => 'ş',
        _ => cp1252(b),
    }
}

/// Builds property set streams for tests.
#[cfg(test)]
pub(crate) mod build {
    /// A SummaryInformation stream with the given `(id, type, raw value bytes)` properties.
    pub fn summary_information(props: &[(u32, u16, Vec<u8>)]) -> Vec<u8> {
        let mut s = Vec::new();
        s.extend_from_slice(&0xFFFEu16.to_le_bytes());
        s.extend_from_slice(&0u16.to_le_bytes());
        s.extend_from_slice(&0x0002_0006u32.to_le_bytes());
        s.extend_from_slice(&[0u8; 16]);
        s.extend_from_slice(&1u32.to_le_bytes());
        // FMTID of SummaryInformation: F29F85E0-4FF9-1068-AB91-08002B27B3D9.
        s.extend_from_slice(&[
            0xE0, 0x85, 0x9F, 0xF2, 0xF9, 0x4F, 0x68, 0x10, 0xAB, 0x91, 0x08, 0x00, 0x2B, 0x27, 0xB3, 0xD9,
        ]);
        s.extend_from_slice(&48u32.to_le_bytes());
        // Property set.
        let header_len = 8 + 8 * props.len();
        let mut body = Vec::new();
        let mut index = Vec::new();
        for (id, ty, raw) in props {
            index.push((*id, header_len + body.len()));
            body.extend_from_slice(&ty.to_le_bytes());
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(raw);
            while body.len() % 4 != 0 {
                body.push(0);
            }
        }
        let size = header_len + body.len();
        s.extend_from_slice(&(size as u32).to_le_bytes());
        s.extend_from_slice(&(props.len() as u32).to_le_bytes());
        for (id, off) in index {
            s.extend_from_slice(&id.to_le_bytes());
            s.extend_from_slice(&(off as u32).to_le_bytes());
        }
        s.extend(body);
        s
    }

    pub fn lpstr(bytes: &[u8]) -> Vec<u8> {
        let mut v = ((bytes.len() + 1) as u32).to_le_bytes().to_vec();
        v.extend_from_slice(bytes);
        v.push(0);
        v
    }

    pub fn lpwstr(s: &str) -> Vec<u8> {
        let units: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
        let mut v = (units.len() as u32).to_le_bytes().to_vec();
        v.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        v
    }

    pub fn i2(v: u16) -> Vec<u8> {
        let mut out = v.to_le_bytes().to_vec();
        out.extend_from_slice(&[0, 0]);
        out
    }

    pub fn filetime(unix_secs: u64) -> Vec<u8> {
        ((unix_secs + 11_644_473_600) * 10_000_000).to_le_bytes().to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::build::*;
    use super::*;

    #[test]
    fn summary_information_strings_and_dates() {
        let s = summary_information(&[
            (PID_CODEPAGE, VT_I2, i2(1254)),
            (PID_TITLE, VT_LPSTR, lpstr(b"Ke\xe7i")),
            (PID_AUTHOR, VT_LPSTR, lpstr(b"\xdeule \xfd\xf0")),
            (PID_SUBJECT, VT_LPWSTR, lpwstr("Goat ✓")),
            (PID_CREATE_DTM, VT_FILETIME, filetime(1_792_195_200)),
            (99, 0x0003, vec![1, 0, 0, 0]),
        ]);
        let p = parse(&s);
        let get = |id| p.iter().find(|(i, _)| *i == id).map(|(_, v)| v.clone());
        assert_eq!(get(PID_TITLE), Some(Prop::Str("Keçi".into())));
        assert_eq!(get(PID_AUTHOR), Some(Prop::Str("Şule ığ".into())));
        assert_eq!(get(PID_SUBJECT), Some(Prop::Str("Goat ✓".into())));
        assert_eq!(get(PID_CREATE_DTM), Some(Prop::Time("2026-10-17T00:00:00Z".into())));
        assert_eq!(get(99), None, "unsupported types are skipped");
        // Default code page 1252.
        let s = summary_information(&[(PID_TITLE, VT_LPSTR, lpstr(b"caf\xe9 \x80"))]);
        assert_eq!(parse(&s), vec![(PID_TITLE, Prop::Str("café €".into()))]);
    }

    #[test]
    fn malformed_sets_do_not_panic() {
        let good =
            summary_information(&[(PID_TITLE, VT_LPSTR, lpstr(b"x")), (PID_SUBJECT, VT_LPWSTR, lpwstr("y"))]);
        for len in 0..good.len() {
            let _ = parse(&good[..len]);
        }
        let mut huge = good.clone();
        let off = 48 + 8 + 8 * 2 + 4; // length of the first string
        huge[off..off + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        let _ = parse(&huge);
        let mut count = good.clone();
        count[52..56].copy_from_slice(&u32::MAX.to_le_bytes());
        let _ = parse(&count);
        assert!(parse(b"garbage").is_empty());
        assert_eq!(filetime_to_rfc3339(0), None);
        assert_eq!(filetime_to_rfc3339(u64::MAX), None);
    }
}
