//! The `metadata` section of `manifest.json`: a summary of the design that file browsers and
//! library views can read without parsing `design.json` or regenerating stitches.

use kasnak_core::{CmdKind, Design, Rect, StitchPattern, Thread};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

/// Design summary stored in `manifest.json` under `"metadata"`.
///
/// Every member is optional: older files have no metadata at all, and readers must treat
/// missing values as unknown. The summary is informational — `design.json` is always the
/// source of truth — so a malformed member is ignored instead of failing the load.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KasMetadata {
    /// Design title (`DesignMeta::name`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Author (`DesignMeta::author`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Machine profile id (`DesignSettings::machine`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// Hoop id (`DesignSettings::hoop`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hoop: Option<String>,
    /// Fabric profile id (`DesignSettings::fabric`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fabric: Option<String>,
    /// Width of the stitched area (mm).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<f64>,
    /// Height of the stitched area (mm).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f64>,
    /// Number of needle penetrations.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stitch_count: Option<u64>,
    /// Number of color blocks (thread changes + 1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_count: Option<u32>,
    /// Number of trims.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trim_count: Option<u64>,
    /// Threads in sewing order, one per color block (color, name, brand, code).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub threads: Option<Vec<Thread>>,
    /// Version of the Kasnak that wrote the file, e.g. `"0.1.0"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
    /// Generation of stitch defaults the design was made with (see [`DEFAULTS_VERSION`](crate::DEFAULTS_VERSION)).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub defaults_version: Option<u32>,
    /// Members this version does not know (read only; not written back because a summary
    /// from a newer version would be stale after editing).
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl KasMetadata {
    /// The numbers only a planned stitch pattern can give: size, counts and thread list.
    /// (The engine passes this to [`save_kas_with_metadata`](crate::save_kas_with_metadata).)
    ///
    /// `width_mm` / `height_mm` are the needle-drop bounds (the same rule as
    /// `kasnak_render::needle_bounds`): valid `Stitch` commands up to the first `End`; jumps,
    /// including the moves to a design start or end point (SQ-11), never count.
    pub fn from_pattern(pattern: &StitchPattern) -> KasMetadata {
        let bounds = needle_bounds(pattern);
        let stitches = pattern.stitch_count() as u64;
        let blocks = if stitches == 0 { 0 } else { pattern.color_change_count() as u32 + 1 };
        KasMetadata {
            width_mm: Some(round3(bounds.width())),
            height_mm: Some(round3(bounds.height())),
            stitch_count: Some(stitches),
            color_count: Some(blocks),
            trim_count: Some(pattern.trim_count() as u64),
            threads: Some(pattern.threads.iter().take(blocks as usize).cloned().collect()),
            ..KasMetadata::default()
        }
    }

    /// Fill the members that come from the design itself and from this build: title,
    /// author, machine, hoop, fabric, `defaults_version` and app version (always
    /// overwritten so they cannot disagree with `design.json`).
    pub(crate) fn complete(mut self, design: &Design) -> KasMetadata {
        let non_empty = |s: &str| (!s.trim().is_empty()).then(|| s.to_string());
        self.title = non_empty(&design.meta.name);
        self.author = non_empty(&design.meta.author);
        self.machine = non_empty(&design.settings.machine);
        self.hoop = design.settings.hoop.clone();
        self.fabric = non_empty(&design.settings.fabric);
        self.app_version = Some(env!("CARGO_PKG_VERSION").to_string());
        self.defaults_version = Some(design.settings.defaults_version);
        // Unknown members of an older summary would be stale: not written back.
        self.extra.clear();
        self.width_mm = self.width_mm.filter(|v| v.is_finite());
        self.height_mm = self.height_mm.filter(|v| v.is_finite());
        self
    }

    /// Lenient conversion: members with a wrong type are dropped, unknown ones go to `extra`.
    pub(crate) fn from_value(v: &Value) -> KasMetadata {
        let Some(obj) = v.as_object() else { return KasMetadata::default() };
        let string = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string);
        let number = |k: &str| obj.get(k).and_then(Value::as_f64).filter(|n| n.is_finite());
        let count = |k: &str| obj.get(k).and_then(Value::as_u64);
        let threads = obj
            .get("threads")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|t| Thread::deserialize(t).ok()).collect());
        const KNOWN: [&str; 13] = [
            "title",
            "author",
            "machine",
            "hoop",
            "fabric",
            "width_mm",
            "height_mm",
            "stitch_count",
            "color_count",
            "trim_count",
            "threads",
            "app_version",
            "defaults_version",
        ];
        KasMetadata {
            title: string("title"),
            author: string("author"),
            machine: string("machine"),
            hoop: string("hoop"),
            fabric: string("fabric"),
            width_mm: number("width_mm"),
            height_mm: number("height_mm"),
            stitch_count: count("stitch_count"),
            color_count: count("color_count").and_then(|c| u32::try_from(c).ok()),
            trim_count: count("trim_count"),
            threads,
            app_version: string("app_version"),
            defaults_version: count("defaults_version").and_then(|c| u32::try_from(c).ok()),
            extra: obj
                .iter()
                .filter(|(k, _)| !KNOWN.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        }
    }
}

/// Coordinates beyond this (mm) are treated as corrupt (as in `kasnak-render`).
const MAX_COORD_MM: f64 = 10_000.0;

/// Bounds of the needle penetrations: valid `Stitch` commands up to the first `End`.
fn needle_bounds(pattern: &StitchPattern) -> Rect {
    let valid = |v: f64| v.is_finite() && v.abs() <= MAX_COORD_MM;
    let mut r = Rect::EMPTY;
    for c in &pattern.commands {
        match c.kind {
            CmdKind::Stitch if valid(c.x) && valid(c.y) => r.include(c.pos()),
            CmdKind::End => break,
            _ => {}
        }
    }
    r
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// `deserialize_with` for `Manifest::metadata`: never fails on a malformed section.
pub(crate) fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<Option<KasMetadata>, D::Error> {
    let v = Option::<Value>::deserialize(d)?;
    Ok(v.filter(|v| !v.is_null()).map(|v| KasMetadata::from_value(&v)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{Rgb, StitchCmd};
    use serde_json::json;

    #[test]
    fn from_pattern_counts() {
        let p = StitchPattern {
            commands: vec![
                StitchCmd::new(-50.0, -50.0, CmdKind::Jump),
                StitchCmd::new(0.0, 0.0, CmdKind::Stitch),
                StitchCmd::new(10.0, 5.0, CmdKind::Stitch),
                StitchCmd::new(10.0, 5.0, CmdKind::Trim),
                StitchCmd::new(10.0, 5.0, CmdKind::ColorChange),
                StitchCmd::new(2.0, 8.0, CmdKind::Stitch),
                StitchCmd::new(2.0, 8.0, CmdKind::End),
            ],
            threads: vec![Thread::new(Rgb::new(1, 2, 3), "a"), Thread::new(Rgb::new(4, 5, 6), "b")],
            name: String::new(),
        };
        let m = KasMetadata::from_pattern(&p);
        assert_eq!((m.width_mm, m.height_mm), (Some(10.0), Some(8.0)), "jumps are not part of the size");
        assert_eq!((m.stitch_count, m.color_count, m.trim_count), (Some(3), Some(2), Some(1)));
        assert_eq!(m.threads.as_ref().map(Vec::len), Some(2));
        let empty = KasMetadata::from_pattern(&StitchPattern::default());
        assert_eq!((empty.stitch_count, empty.color_count, empty.width_mm), (Some(0), Some(0), Some(0.0)));
    }

    #[test]
    fn complete_uses_the_design() {
        let mut d = Design::new();
        d.meta.name = "Rose".into();
        d.settings.hoop = Some("100x100".into());
        d.settings.defaults_version = 7;
        let stale =
            KasMetadata { title: Some("stale".into()), defaults_version: Some(1), ..Default::default() };
        let m = stale.complete(&d);
        assert_eq!(m.title.as_deref(), Some("Rose"));
        assert_eq!(m.author, None, "empty author is unknown");
        assert_eq!(m.machine.as_deref(), Some("generic-vp3"));
        assert_eq!(m.hoop.as_deref(), Some("100x100"));
        assert_eq!(m.defaults_version, Some(7), "the design's generation is the source of truth");
    }

    #[test]
    fn lenient_parsing() {
        let v = json!({
            "title": "T", "author": 5, "stitch_count": "many", "color_count": 3, "width_mm": 12.5,
            "threads": [{"color": "#ff0000", "name": "Red"}, {"color": "nope"}, 7],
            "defaults_version": 2, "future": {"x": 1}
        });
        let m = KasMetadata::from_value(&v);
        assert_eq!(m.title.as_deref(), Some("T"));
        assert_eq!(m.author, None);
        assert_eq!(m.stitch_count, None);
        assert_eq!(m.color_count, Some(3));
        assert_eq!(m.width_mm, Some(12.5));
        assert_eq!(m.threads.as_ref().map(Vec::len), Some(1));
        assert_eq!(m.defaults_version, Some(2));
        assert_eq!(m.extra.get("future"), Some(&json!({"x": 1})));
        assert_eq!(KasMetadata::from_value(&json!([1, 2])), KasMetadata::default());
    }
}
