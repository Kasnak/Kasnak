//! Embroidery formats Kasnak recognises but cannot read yet, with an explanation the app can
//! show instead of "unknown file type" (OU-02). Each entry says why (no public description of
//! the stitch data, an undocumented compression, a proprietary container) and what to do.

use serde::{Deserialize, Serialize};

/// A recognised embroidery file that Kasnak does not read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupportedFormat {
    /// Lower-case extension without the dot ("hus").
    pub extension: String,
    /// Human-readable format name ("Husqvarna Viking HUS").
    pub name: String,
    /// One or two sentences: why it is not supported and what to do instead.
    pub reason: String,
}

const EXPORT_HINT: &str =
    "Open the design in the program that made it and save it as VP3, DST, PES or JEF, then open that file.";

/// `(extension, name, why)`.
const KNOWN: &[(&str, &str, &str)] = &[
    (
        "hus",
        "Husqvarna Viking HUS",
        "Its stitch data is compressed with a scheme that has no public description.",
    ),
    (
        "vip",
        "Pfaff / Viking VIP",
        "Its stitch data is compressed with a scheme that has no public description.",
    ),
    ("shv", "Husqvarna Viking SHV", "The public description of this format is incomplete."),
    ("pcs", "Pfaff PCS", "There is no public description of this format."),
    ("pcd", "Pfaff PCD", "There is no public description of this format."),
    ("pcq", "Pfaff PCQ", "There is no public description of this format."),
    ("pcm", "Pfaff PCM", "There is no public description of this format."),
    ("ksm", "Pfaff KSM", "There is no public description of this format."),
    (
        "xxx",
        "Singer XXX",
        "The public description of this format is incomplete (its colour table is undocumented).",
    ),
    ("csd", "Singer / Poem CSD", "Its stitch data is scrambled with an undocumented scheme."),
    ("art", "Bernina ART", "It is a proprietary design format with undocumented, compressed content."),
    ("phc", "Brother PHC", "The public description of this format is incomplete."),
    ("phb", "Brother PHB", "The public description of this format is incomplete."),
    ("dsb", "Barudan DSB", "The public description of this format is incomplete."),
    ("dsz", "ZSK DSZ", "The public description of this format is incomplete."),
    ("emd", "Elna EMD", "The public description of this format is incomplete."),
    ("10o", "Toyota 10O", "The public description of this format is incomplete."),
    ("tbf", "Tajima TBF", "There is no public description of this format."),
    ("z00", "ZSK Z00", "There is no public description of this format."),
];

fn entry(ext: &str) -> Option<UnsupportedFormat> {
    KNOWN.iter().find(|k| k.0 == ext).map(|&(extension, name, why)| UnsupportedFormat {
        extension: extension.into(),
        name: name.into(),
        reason: format!("{name} files cannot be opened yet. {why} {EXPORT_HINT}"),
    })
}

/// The unsupported format of a file, recognised by its content (HUS / VIP and SHV signatures)
/// or its extension; `None` when the file is not one of them (it may be supported or not
/// embroidery at all — call [`crate::detect`] first).
pub fn unsupported_format(bytes: &[u8], file_name: Option<&str>) -> Option<UnsupportedFormat> {
    // HUS / VIP: a two-byte signature, then 200 (HUS) or 400 (VIP) as u16 little-endian.
    if bytes.len() >= 4 && matches!(bytes[0], 0x5B | 0x5D) && matches!(bytes[1], 0xAF | 0xFC | 0xFF) {
        match (bytes[2], bytes[3]) {
            (0xC8, 0x00) => return entry("hus"),
            (0x90, 0x01) => return entry("vip"),
            _ => {}
        }
    }
    if bytes.starts_with(b"Embroidery disk created using software licensed from Viking") {
        return entry("shv");
    }
    let ext = file_name?.rsplit_once('.')?.1.to_ascii_lowercase();
    entry(&ext)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_signatures_and_extensions() {
        let hus = [0x5B, 0xAF, 0xC8, 0x00, 1, 2, 3];
        assert_eq!(unsupported_format(&hus, None).unwrap().extension, "hus");
        let vip = [0x5D, 0xFC, 0x90, 0x01];
        assert_eq!(unsupported_format(&vip, Some("x.bin")).unwrap().name, "Pfaff / Viking VIP");
        let shv = b"Embroidery disk created using software licensed from Viking Sewing Machines AB, Sweden";
        assert_eq!(unsupported_format(shv, None).unwrap().extension, "shv");
        let pcs = unsupported_format(b"\x32\x02", Some("C:\\designs\\Rose.PCS")).unwrap();
        assert!(pcs.reason.contains("VP3"), "{}", pcs.reason);
        assert_eq!(unsupported_format(b"abc", Some("photo.png")), None);
        assert_eq!(unsupported_format(b"abc", None), None);
        // Supported formats are never listed.
        for f in crate::Format::ALL {
            assert!(entry(f.extension()).is_none(), "{f:?}");
        }
    }
}
