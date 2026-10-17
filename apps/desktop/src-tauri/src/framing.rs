//! Binary IPC framing and small wire helpers (pure, unit-tested).
//!
//! Commands that return bytes *plus* metadata (the planned pattern with its threads, `.kas`
//! bytes with their revision, the crash-recovery snapshot) use one compact frame:
//!
//! ```text
//! offset 0   4 bytes   magic "KSF1"
//! offset 4   u32 LE    N = header length in bytes (always a multiple of 4)
//! offset 8   N bytes   UTF-8 JSON header, right-padded with spaces
//! offset 8+N ...       payload (for patterns: 12-byte stitch records, 4-byte aligned)
//! ```
//!
//! The JSON header is padded so the payload starts on a 4-byte boundary; the front end can
//! then view stitch records as `Float32Array`/`Uint32Array` without realigning.
//! Request headers carrying file names use percent-encoding (`encodeURIComponent` on the JS
//! side) because HTTP header values must be ASCII.

use serde::Serialize;

/// Frame magic ("Kasnak frame, version 1").
pub const FRAME_MAGIC: &[u8; 4] = b"KSF1";

/// Bytes per stitch record in the front-end buffer (`[f32 x, f32 y, u32 flags]`).
pub const STITCH_RECORD_BYTES: usize = 12;

/// Build a frame from a JSON header and a payload.
pub fn frame<H: Serialize + ?Sized>(header: &H, payload: &[u8]) -> Result<Vec<u8>, String> {
    let mut json = serde_json::to_vec(header).map_err(|e| format!("cannot encode frame header: {e}"))?;
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    let len = u32::try_from(json.len()).map_err(|_| "frame header too large".to_string())?;
    let mut out = Vec::with_capacity(8 + json.len() + payload.len());
    out.extend_from_slice(FRAME_MAGIC);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&json);
    out.extend_from_slice(payload);
    Ok(out)
}

/// Split a frame into its JSON header text and payload (used by tests; the app decodes
/// frames in TypeScript).
pub fn split_frame(bytes: &[u8]) -> Option<(&str, &[u8])> {
    if bytes.len() < 8 || &bytes[..4] != FRAME_MAGIC {
        return None;
    }
    let len = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    let end = 8usize.checked_add(len)?;
    if end > bytes.len() {
        return None;
    }
    let header = std::str::from_utf8(&bytes[8..end]).ok()?;
    Some((header, &bytes[end..]))
}

/// Decode a percent-encoded header value (`encodeURIComponent` output) to UTF-8.
pub fn percent_decode(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = bytes.get(i + 1..i + 3).ok_or_else(|| "truncated percent escape".to_string())?;
                let hex = std::str::from_utf8(hex).map_err(|_| "bad percent escape".to_string())?;
                let b = u8::from_str_radix(hex, 16).map_err(|_| format!("bad percent escape %{hex}"))?;
                out.push(b);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| "header value is not UTF-8".to_string())
}

/// Format a Unix time (seconds) as an RFC 3339 UTC timestamp (`2026-10-17T06:00:00Z`).
pub fn rfc3339_utc(unix_secs: u64) -> String {
    let days = unix_secs / 86_400;
    let rem = unix_secs % 86_400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Civil-from-days (proleptic Gregorian), valid for all dates after 1970.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}Z")
}

/// Current time as RFC 3339 UTC.
pub fn now_rfc3339() -> String {
    let secs =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    rfc3339_utc(secs)
}

/// File name (last path component) of a path given with `/` or `\` separators.
pub fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_layout_is_aligned_and_round_trips() {
        let records = [1u8; 24];
        for name in ["", "a", "ab", "abc", "abcd", "ağaç"] {
            let bytes = frame(&serde_json::json!({ "revision": 7, "name": name }), &records).unwrap();
            assert_eq!(&bytes[..4], b"KSF1");
            let len = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
            assert_eq!(len % 4, 0, "header must keep the payload 4-byte aligned");
            let (header, payload) = split_frame(&bytes).unwrap();
            let v: serde_json::Value = serde_json::from_str(header).unwrap();
            assert_eq!(v["revision"], 7);
            assert_eq!(v["name"], name);
            assert_eq!(payload, &records);
            assert_eq!((8 + len) % 4, 0);
        }
    }

    #[test]
    fn empty_payload_frame() {
        let bytes = frame(&serde_json::json!({}), &[]).unwrap();
        let (_, payload) = split_frame(&bytes).unwrap();
        assert!(payload.is_empty());
    }

    #[test]
    fn split_frame_rejects_garbage() {
        assert!(split_frame(b"").is_none());
        assert!(split_frame(b"KSF0\0\0\0\0").is_none());
        assert!(split_frame(b"KSF1\xff\0\0\0{}").is_none());
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("plain.kas").unwrap(), "plain.kas");
        assert_eq!(percent_decode("a%20b%2Fc").unwrap(), "a b/c");
        // "çiçek.kas" as produced by encodeURIComponent
        assert_eq!(percent_decode("%C3%A7i%C3%A7ek.kas").unwrap(), "çiçek.kas");
        assert!(percent_decode("bad%2").is_err());
        assert!(percent_decode("bad%zz").is_err());
        assert!(percent_decode("%FF").is_err());
    }

    #[test]
    fn rfc3339_known_values() {
        assert_eq!(rfc3339_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339_utc(1_792_216_800), "2026-10-17T06:00:00Z");
    }

    #[test]
    fn base_names() {
        assert_eq!(base_name("C:\\Users\\me\\rose.kas"), "rose.kas");
        assert_eq!(base_name("/home/me/rose.dst"), "rose.dst");
        assert_eq!(base_name("rose.pes"), "rose.pes");
    }
}
