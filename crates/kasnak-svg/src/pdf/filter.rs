//! Stream filters (ISO 32000-1 §7.4): Flate (with PNG / TIFF predictors), LZW, ASCIIHex,
//! ASCII85 and RunLength. Image-only filters (DCT, JPX, CCITT, JBIG2) are not needed for
//! vector content and are reported as unsupported. Every decoder has an output limit.

use super::parse::Dict;
use kasnak_core::{Error, Result};

/// One filter of a stream's filter chain, with its parameters.
#[derive(Debug, Clone)]
pub(crate) struct Filter {
    pub name: Vec<u8>,
    pub params: Option<Dict>,
}

fn too_large() -> Error {
    Error::Invalid("a PDF stream is too large when decompressed".into())
}

/// Apply the filter chain to `data`; the result is at most `limit` bytes.
pub(crate) fn decode(mut data: Vec<u8>, filters: &[Filter], limit: usize) -> Result<Vec<u8>> {
    for f in filters {
        data = match f.name.as_slice() {
            b"FlateDecode" | b"Fl" => predict(flate(&data, limit)?, f.params.as_ref())?,
            b"LZWDecode" | b"LZW" => {
                let early = f
                    .params
                    .as_ref()
                    .and_then(|p| p.get(b"EarlyChange"))
                    .and_then(|o| o.as_i64())
                    .unwrap_or(1);
                predict(lzw(&data, early != 0, limit)?, f.params.as_ref())?
            }
            b"ASCIIHexDecode" | b"AHx" => ascii_hex(&data),
            b"ASCII85Decode" | b"A85" => ascii85(&data)?,
            b"RunLengthDecode" | b"RL" => run_length(&data, limit)?,
            b"Crypt" => data, // identity crypt filter; real encryption is refused earlier
            other => {
                return Err(Error::Unsupported(format!(
                    "PDF stream filter {} is not supported",
                    String::from_utf8_lossy(other)
                )));
            }
        };
        if data.len() > limit {
            return Err(too_large());
        }
    }
    Ok(data)
}

/// zlib-wrapped deflate; falls back to raw deflate, and keeps the data decoded before an
/// error (truncated streams are common in damaged files).
fn flate(data: &[u8], limit: usize) -> Result<Vec<u8>> {
    use miniz_oxide::inflate::{
        TINFLStatus, decompress_to_vec_with_limit, decompress_to_vec_zlib_with_limit,
    };
    // A valid zlib header: deflate method and a header checksum; otherwise raw deflate.
    let zlib =
        data.len() >= 2 && data[0] & 0x0f == 8 && (u16::from(data[0]) * 256 + u16::from(data[1])) % 31 == 0;
    let r = if zlib {
        decompress_to_vec_zlib_with_limit(data, limit)
    } else {
        decompress_to_vec_with_limit(data, limit)
    };
    match r {
        Ok(v) => Ok(v),
        Err(e) if e.status == TINFLStatus::HasMoreOutput => Err(too_large()),
        Err(e) if !e.output.is_empty() => Ok(e.output),
        Err(_) => Err(Error::Parse("a PDF stream has invalid Flate data".into())),
    }
}

fn lzw(data: &[u8], early_change: bool, limit: usize) -> Result<Vec<u8>> {
    use weezl::{BitOrder, LzwStatus, decode::Decoder};
    let mut dec = if early_change {
        Decoder::with_tiff_size_switch(BitOrder::Msb, 8)
    } else {
        Decoder::new(BitOrder::Msb, 8)
    };
    let mut out = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut input = data;
    loop {
        let r = dec.decode_bytes(input, &mut buf);
        out.extend_from_slice(&buf[..r.consumed_out]);
        input = &input[r.consumed_in.min(input.len())..];
        if out.len() > limit {
            return Err(too_large());
        }
        match r.status {
            Ok(LzwStatus::Done) => break,
            Ok(LzwStatus::NoProgress) => break,
            Ok(LzwStatus::Ok) => {
                if input.is_empty() && r.consumed_out == 0 {
                    break;
                }
            }
            // Keep what was decoded before the bad code.
            Err(_) => break,
        }
    }
    Ok(out)
}

fn ascii_hex(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2);
    let mut hi: Option<u8> = None;
    for &c in data {
        let v = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            b'>' => break,
            _ => continue,
        };
        match hi.take() {
            Some(h) => out.push(h * 16 + v),
            None => hi = Some(v),
        }
    }
    if let Some(h) = hi {
        out.push(h * 16);
    }
    out
}

fn ascii85(data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len() * 4 / 5);
    let mut group = [0u8; 5];
    let mut n = 0usize;
    let mut i = 0usize;
    // Optional "<~" prefix.
    if data.starts_with(b"<~") {
        i = 2;
    }
    while i < data.len() {
        let c = data[i];
        i += 1;
        match c {
            b'~' => break,
            b'z' if n == 0 => out.extend_from_slice(&[0; 4]),
            b'!'..=b'u' => {
                group[n] = c - b'!';
                n += 1;
                if n == 5 {
                    let v = group.iter().fold(0u64, |acc, &d| acc * 85 + u64::from(d));
                    if v > u64::from(u32::MAX) {
                        return Err(Error::Parse("invalid ASCII85 data in a PDF stream".into()));
                    }
                    out.extend_from_slice(&(v as u32).to_be_bytes());
                    n = 0;
                }
            }
            _ => {} // white space and junk
        }
    }
    if n > 1 {
        for d in group.iter_mut().skip(n) {
            *d = 84;
        }
        let v = group.iter().fold(0u64, |acc, &d| acc * 85 + u64::from(d));
        let bytes = (v.min(u64::from(u32::MAX)) as u32).to_be_bytes();
        out.extend_from_slice(&bytes[..n - 1]);
    }
    Ok(out)
}

fn run_length(data: &[u8], limit: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < data.len() {
        let len = data[i];
        i += 1;
        match len {
            0..=127 => {
                let n = usize::from(len) + 1;
                let end = (i + n).min(data.len());
                out.extend_from_slice(&data[i..end]);
                i = end;
            }
            128 => break,
            _ => {
                let Some(&b) = data.get(i) else { break };
                i += 1;
                out.extend(std::iter::repeat_n(b, 257 - usize::from(len)));
            }
        }
        if out.len() > limit {
            return Err(too_large());
        }
    }
    Ok(out)
}

/// Undo a PNG (≥ 10) or TIFF (2) predictor.
fn predict(data: Vec<u8>, params: Option<&Dict>) -> Result<Vec<u8>> {
    let Some(p) = params else { return Ok(data) };
    let int = |k: &[u8], d: i64| p.get(k).and_then(|o| o.as_i64()).unwrap_or(d);
    let predictor = int(b"Predictor", 1);
    if predictor < 2 {
        return Ok(data);
    }
    let colors = int(b"Colors", 1).clamp(1, 32) as usize;
    let bpc = int(b"BitsPerComponent", 8).clamp(1, 16) as usize;
    let columns = int(b"Columns", 1).clamp(1, 1 << 24) as usize;
    let bpp = (colors * bpc).div_ceil(8).max(1);
    let row_len = (colors * bpc * columns).div_ceil(8);
    if predictor == 2 {
        if bpc != 8 {
            return Ok(data);
        }
        let mut data = data;
        for row in data.chunks_mut(row_len) {
            for i in bpp..row.len() {
                row[i] = row[i].wrapping_add(row[i - bpp]);
            }
        }
        return Ok(data);
    }
    let mut out = Vec::with_capacity(data.len());
    let mut prev = vec![0u8; row_len];
    for chunk in data.chunks(row_len + 1) {
        let (kind, src) = (chunk[0], &chunk[1..]);
        let mut row = vec![0u8; row_len];
        row[..src.len()].copy_from_slice(src);
        for i in 0..row_len {
            let left = if i >= bpp { row[i - bpp] } else { 0 };
            let up = prev[i];
            let up_left = if i >= bpp { prev[i - bpp] } else { 0 };
            row[i] = match kind {
                1 => row[i].wrapping_add(left),
                2 => row[i].wrapping_add(up),
                3 => row[i].wrapping_add(((u16::from(left) + u16::from(up)) / 2) as u8),
                4 => row[i].wrapping_add(paeth(left, up, up_left)),
                _ => row[i],
            };
        }
        out.extend_from_slice(&row[..src.len()]);
        prev = row;
    }
    Ok(out)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let (pa, pb, pc) = ((p - i16::from(a)).abs(), (p - i16::from(b)).abs(), (p - i16::from(c)).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse::Obj;
    use super::*;

    fn f(name: &str) -> Filter {
        Filter { name: name.as_bytes().to_vec(), params: None }
    }

    #[test]
    fn simple_filters() {
        assert_eq!(decode(b"48656C6C6F>".to_vec(), &[f("AHx")], 100).unwrap(), b"Hello");
        assert_eq!(
            decode(b"87cURD]i,\"Ebo80~>".to_vec(), &[f("ASCII85Decode")], 100).unwrap(),
            b"Hello World!"
        );
        assert_eq!(decode(b"z~>".to_vec(), &[f("A85")], 100).unwrap(), [0, 0, 0, 0]);
        assert_eq!(decode(vec![1, b'a', b'b', 254, b'c', 128], &[f("RL")], 100).unwrap(), b"abccc");
        assert!(decode(vec![129, 0, 129, 0, 129, 0], &[f("RL")], 100).is_err(), "limit");
        assert!(decode(vec![1, 2, 3], &[f("DCTDecode")], 100).is_err());
    }

    #[test]
    fn flate_and_predictor() {
        let text = b"0 0 m 10 10 l S\n".repeat(50);
        let z = miniz_oxide::deflate::compress_to_vec_zlib(&text, 6);
        assert_eq!(decode(z.clone(), &[f("FlateDecode")], 1 << 20).unwrap(), text);
        assert!(decode(z, &[f("FlateDecode")], 100).is_err(), "limit");
        let raw = miniz_oxide::deflate::compress_to_vec(&text, 6);
        assert_eq!(decode(raw, &[f("Fl")], 1 << 20).unwrap(), text, "raw deflate fallback");
        let bad = decode(vec![0xff, 0xff, 0xff], &[f("Fl")], 1 << 20);
        assert!(bad.is_ok_and(|v| v.len() < 100), "garbage gives an error or a short partial result");

        // PNG "Up" predictor, 3 columns.
        let rows = [0u8, 1, 2, 3, 2, 1, 1, 1, 2, 1, 1, 1];
        let params = Dict(vec![(b"Predictor".to_vec(), Obj::Int(12)), (b"Columns".to_vec(), Obj::Int(3))]);
        let z = miniz_oxide::deflate::compress_to_vec_zlib(&rows, 6);
        let out = decode(z, &[Filter { name: b"FlateDecode".to_vec(), params: Some(params) }], 100).unwrap();
        assert_eq!(out, [1, 2, 3, 2, 3, 4, 3, 4, 5]);
    }

    #[test]
    fn lzw_example() {
        // The example from ISO 32000-1 §7.4.4.2: "-----A---B" with early change.
        let data = [0x80, 0x0B, 0x60, 0x50, 0x22, 0x0C, 0x0C, 0x85, 0x01];
        assert_eq!(decode(data.to_vec(), &[f("LZWDecode")], 100).unwrap(), b"-----A---B");
    }
}
