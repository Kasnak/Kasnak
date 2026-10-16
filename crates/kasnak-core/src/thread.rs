//! Thread colors.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// sRGB color, serialised as `"#rrggbb"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Rgb { r, g, b }
    }

    /// Parse `#rrggbb`, `rrggbb` or `#rgb`.
    pub fn from_hex(s: &str) -> Option<Rgb> {
        let h = s.trim().trim_start_matches('#');
        let parse = |i: usize, len: usize| u8::from_str_radix(&h[i..i + len], 16).ok();
        match h.len() {
            6 => Some(Rgb::new(parse(0, 2)?, parse(2, 2)?, parse(4, 2)?)),
            3 => {
                let (r, g, b) = (parse(0, 1)?, parse(1, 1)?, parse(2, 1)?);
                Some(Rgb::new(r * 17, g * 17, b * 17))
            }
            _ => None,
        }
    }

    pub fn to_hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgb::from_hex(&s).ok_or_else(|| serde::de::Error::custom(format!("invalid color {s:?}")))
    }
}

/// A thread used in a design.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Thread {
    pub color: Rgb,
    /// Human-readable name ("Royal Blue").
    #[serde(default)]
    pub name: String,
    /// Brand / chart name ("Madeira Polyneon 40").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    /// Brand catalogue code ("1842").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

impl Thread {
    pub fn new(color: Rgb, name: impl Into<String>) -> Self {
        Thread { color, name: name.into(), brand: None, code: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        let c = Rgb::from_hex("#1a2B3c").unwrap();
        assert_eq!(c, Rgb::new(0x1a, 0x2b, 0x3c));
        assert_eq!(c.to_hex(), "#1a2b3c");
        assert_eq!(Rgb::from_hex("fff"), Some(Rgb::new(255, 255, 255)));
        let json = serde_json::to_string(&Thread::new(c, "x")).unwrap();
        assert!(json.contains("\"#1a2b3c\""));
    }
}
