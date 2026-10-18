//! Parameter specifications, coercion and clamping shared by the editing tools.
//!
//! Every stitch parameter has a kind and a safe range (PLAN.md §6). Values from the model are
//! coerced (numbers given as strings are accepted), clamped to the range and the clamping is
//! reported back as a note, so the model learns the limits.

use crate::summary::{fmt_num, round1, round2, shape_kind};
use kasnak_core::{
    AppliqueParams, ContourParams, FillParams, GlyphStitch, Object, RunParams, SatinParams, Shape,
    StitchKind, TextSpec, Underlay,
};
use serde_json::{Map, Value, json};

// ----- parameter specifications ---------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub(crate) enum PKind {
    /// Float clamped to a range.
    F(f64, f64),
    /// Integer clamped to a range.
    I(i64, i64),
    /// Odd integer clamped to a range.
    Odd(i64, i64),
    Bool,
    /// Angle in degrees, normalized to [0, 360).
    Angle,
    /// Optional line angle in degrees, normalized to [0, 180); `null` / "auto" = automatic.
    OptAngle180,
    Enum(&'static [&'static str]),
    /// Non-empty string with a maximum number of characters.
    Str(usize),
}

type PSpec = (&'static str, PKind);

const RUN_SPEC: &[PSpec] = &[("length", PKind::F(1.0, 6.0)), ("repeats", PKind::Odd(1, 9))];
const SATIN_SPEC: &[PSpec] = &[
    ("spacing", PKind::F(0.25, 0.8)),
    ("pull_comp", PKind::F(0.0, 1.0)),
    ("pull_comp_percent", PKind::F(0.0, 0.5)),
    ("short_stitches", PKind::Bool),
    ("split_width", PKind::F(5.0, 12.0)),
    ("width", PKind::F(0.8, 12.0)),
    ("centre_line", PKind::Bool),
    ("angle_deg", PKind::OptAngle180),
];
const FILL_SPEC: &[PSpec] = &[
    ("angle_deg", PKind::Angle),
    ("spacing", PKind::F(0.25, 1.0)),
    ("stitch_length", PKind::F(2.0, 7.0)),
    ("stagger", PKind::I(2, 5)),
    ("pull_comp", PKind::F(0.0, 1.0)),
    ("min_segment", PKind::F(0.2, 2.0)),
    ("travel_inset", PKind::F(0.0, 2.0)),
];
const CONTOUR_SPEC: &[PSpec] = &[
    ("spacing", PKind::F(0.25, 1.0)),
    ("stitch_length", PKind::F(1.0, 6.0)),
    ("spiral", PKind::Bool),
    ("inward", PKind::Bool),
];
const APPLIQUE_SPEC: &[PSpec] = &[
    ("tack_down_width", PKind::F(0.5, 4.0)),
    ("cover_width", PKind::F(1.0, 10.0)),
    ("cover_spacing", PKind::F(0.25, 0.8)),
    ("stops", PKind::Bool),
];
const TEXT_SPEC: &[PSpec] = &[
    ("text", PKind::Str(500)),
    ("height_mm", PKind::F(2.0, 300.0)),
    ("letter_spacing", PKind::F(-5.0, 20.0)),
    ("line_spacing", PKind::F(0.5, 3.0)),
    ("weight", PKind::F(0.5, 3.0)),
    ("align", PKind::Enum(&["left", "center", "right"])),
    ("glyph_stitch", PKind::Enum(&["auto", "satin", "fill", "run"])),
    ("angle_deg", PKind::OptAngle180),
];
const UNDERLAY_VALUES: &[&str] = &["auto", "none"];

fn stitch_spec(k: &StitchKind) -> &'static [PSpec] {
    match k {
        StitchKind::Run(_) => RUN_SPEC,
        StitchKind::Satin(_) => SATIN_SPEC,
        StitchKind::Fill(_) => FILL_SPEC,
        StitchKind::Contour(_) => CONTOUR_SPEC,
        StitchKind::Applique(_) => APPLIQUE_SPEC,
        // Wave K2 kinds: parameters editable by the assistant once the ai team adds specs.
        StitchKind::Stipple(_) | StitchKind::Cross(_) | StitchKind::OpenFill(_) => &[],
        StitchKind::Manual | StitchKind::Imported => &[],
    }
}

/// Map common synonyms to the canonical key of the stitch type.
fn canonical_key(key: &str, kind: &StitchKind) -> String {
    let k = key.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    let k = match k.as_str() {
        "density" | "row_spacing" => "spacing",
        "angle" | "stitch_angle" | "fill_angle" | "satin_angle" | "glyph_angle" => "angle_deg",
        "center_line" => "centre_line",
        "pull_compensation" | "pullcomp" => "pull_comp",
        "height" | "size" | "text_height" => "height_mm",
        "font_weight" | "boldness" => "weight",
        "string" | "content" => "text",
        other => other,
    }
    .to_string();
    match (k.as_str(), kind) {
        ("stitch_length", StitchKind::Run(_)) => "length".into(),
        ("length", StitchKind::Fill(_) | StitchKind::Contour(_)) => "stitch_length".into(),
        ("column_width", _) => "width".into(),
        _ => k,
    }
}

pub(crate) fn number(v: &Value) -> Option<f64> {
    let x = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().trim_end_matches("mm").trim().parse::<f64>().ok(),
        _ => None,
    }?;
    x.is_finite().then_some(x)
}

pub(crate) fn boolean(v: &Value) -> Option<bool> {
    match v {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => n.as_f64().map(|x| x != 0.0),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" | "on" | "1" => Some(true),
            "false" | "no" | "off" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// Coerce and clamp a value; clamping is reported in `notes`.
pub(crate) fn coerce(key: &str, kind: PKind, v: &Value, notes: &mut Vec<String>) -> Result<Value, String> {
    let clamp_note = |notes: &mut Vec<String>, x: f64, lo: f64, hi: f64, used: f64| {
        notes.push(format!(
            "{key} {} is outside the safe range {}–{}; used {}",
            fmt_num(x),
            fmt_num(lo),
            fmt_num(hi),
            fmt_num(used)
        ));
    };
    match kind {
        PKind::F(lo, hi) => {
            let x = number(v).ok_or_else(|| format!("{key} must be a number"))?;
            let c = x.clamp(lo, hi);
            if (c - x).abs() > 1e-9 {
                clamp_note(notes, x, lo, hi, c);
            }
            Ok(json!(round2(c)))
        }
        PKind::I(lo, hi) | PKind::Odd(lo, hi) => {
            let x = number(v).ok_or_else(|| format!("{key} must be a number"))?;
            let mut i = x.round().clamp(lo as f64, hi as f64) as i64;
            if matches!(kind, PKind::Odd(..)) && i % 2 == 0 {
                i = if i < hi { i + 1 } else { i - 1 };
            }
            if (i as f64 - x).abs() > 1e-9 {
                clamp_note(notes, x, lo as f64, hi as f64, i as f64);
            }
            Ok(json!(i))
        }
        PKind::Bool => boolean(v).map(Value::Bool).ok_or_else(|| format!("{key} must be true or false")),
        PKind::Angle => {
            let x = number(v).ok_or_else(|| format!("{key} must be a number of degrees"))?;
            Ok(json!(round1(x.rem_euclid(360.0))))
        }
        PKind::OptAngle180 => {
            let automatic = match v {
                Value::Null => true,
                Value::String(s) => {
                    matches!(
                        s.trim().to_ascii_lowercase().as_str(),
                        "auto" | "automatic" | "none" | "null" | "turning"
                    )
                }
                _ => false,
            };
            if automatic {
                return Ok(Value::Null);
            }
            let x = number(v)
                .ok_or_else(|| format!("{key} must be a number of degrees, or null for automatic"))?;
            let a = round1(x.rem_euclid(180.0));
            Ok(json!(if a >= 180.0 { 0.0 } else { a }))
        }
        PKind::Enum(values) => {
            let s = v.as_str().map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
            let s = if s == "centre" { "center".to_string() } else { s };
            if values.contains(&s.as_str()) {
                Ok(json!(s))
            } else {
                Err(format!("{key} must be one of: {}", values.join(", ")))
            }
        }
        PKind::Str(max) => {
            let s = v.as_str().ok_or_else(|| format!("{key} must be a string"))?;
            if s.trim().is_empty() {
                return Err(format!("{key} must not be empty"));
            }
            if s.chars().count() > max {
                return Err(format!("{key} is too long (max {max} characters)"));
            }
            Ok(json!(s))
        }
    }
}

fn value_text(key: &str, v: &Value) -> String {
    let degrees = key.ends_with("angle_deg");
    match v {
        Value::Null if degrees => "automatic".into(),
        Value::Number(n) => {
            let s = n.as_f64().map(fmt_num).unwrap_or_else(|| n.to_string());
            if degrees { format!("{s}°") } else { s }
        }
        Value::String(s) => format!("'{}'", crate::summary::truncate(s, 30)),
        other => other.to_string(),
    }
}

/// Apply partial parameters to an object (stitch params, text params, underlay).
/// Returns human-readable "key old → new" diffs.
pub(crate) fn apply_params(
    o: &mut Object,
    params: &Map<String, Value>,
    notes: &mut Vec<String>,
) -> Result<Vec<String>, String> {
    let spec = stitch_spec(&o.stitch);
    let mut stitch_json = serde_json::to_value(&o.stitch).map_err(|e| e.to_string())?;
    let mut text_json = match &o.shape {
        Shape::Text(t) => Some(serde_json::to_value(t).map_err(|e| e.to_string())?),
        _ => None,
    };
    let mut diffs = Vec::new();
    let mut unknown = Vec::new();
    for (raw_key, v) in params {
        let key = canonical_key(raw_key, &o.stitch);
        if key == "type" || key == "stitch" {
            let wanted = v.as_str().unwrap_or_default().to_ascii_lowercase();
            if wanted == o.stitch.name() || wanted.is_empty() {
                continue;
            }
            return Err("to change the stitch type use set_stitch_type".into());
        }
        if key == "underlay" {
            let s = coerce("underlay", PKind::Enum(UNDERLAY_VALUES), v, notes)?;
            let new = if s == "none" { Underlay::None } else { Underlay::Auto };
            if o.underlay != new {
                diffs.push(format!("underlay → {}", s.as_str().unwrap_or("auto")));
                o.underlay = new;
            }
            continue;
        }
        // Text objects: text properties first (`angle_deg` is the glyph angle of the text).
        if let (Some(tj), Some((_, kind))) = (text_json.as_mut(), TEXT_SPEC.iter().find(|(k, _)| *k == key)) {
            let new = coerce(&key, *kind, v, notes)?;
            let old = tj.get(&key).cloned().unwrap_or(Value::Null);
            if !same_value(&old, &new) {
                diffs.push(format!("{key} {} → {}", value_text(&key, &old), value_text(&key, &new)));
                tj[&key] = new;
            }
            continue;
        }
        if let Some((_, kind)) = spec.iter().find(|(k, _)| *k == key) {
            let new = coerce(&key, *kind, v, notes)?;
            let old = stitch_json.get(&key).cloned().unwrap_or(Value::Null);
            if !same_value(&old, &new) {
                diffs.push(format!("{key} {} → {}", value_text(&key, &old), value_text(&key, &new)));
                stitch_json[&key] = new;
            }
            continue;
        }
        unknown.push(raw_key.clone());
    }
    if !unknown.is_empty() {
        let mut allowed: Vec<&str> = spec.iter().map(|(k, _)| *k).collect();
        if text_json.is_some() {
            for (k, _) in TEXT_SPEC {
                if !allowed.contains(k) {
                    allowed.push(k);
                }
            }
        }
        allowed.push("underlay");
        return Err(format!(
            "unknown parameter(s) {} for {} {}. Allowed: {}",
            unknown.join(", "),
            o.stitch.name(),
            shape_kind(o),
            allowed.join(", ")
        ));
    }
    o.stitch = serde_json::from_value(stitch_json).map_err(|e| e.to_string())?;
    if let Some(tj) = text_json {
        let spec: TextSpec = serde_json::from_value(tj).map_err(|e| e.to_string())?;
        // Keep the object's stitch kind consistent with the glyph stitch.
        match spec.glyph_stitch {
            GlyphStitch::Satin if !matches!(o.stitch, StitchKind::Satin(_)) => {
                o.stitch = StitchKind::Satin(SatinParams::default())
            }
            GlyphStitch::Fill if !matches!(o.stitch, StitchKind::Fill(_)) => {
                o.stitch = StitchKind::Fill(FillParams::default())
            }
            GlyphStitch::Run if !matches!(o.stitch, StitchKind::Run(_)) => {
                o.stitch = StitchKind::Run(RunParams::default())
            }
            _ => {}
        }
        o.shape = Shape::Text(spec);
    }
    Ok(diffs)
}

fn same_value(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-9,
        _ => a == b,
    }
}

/// Stitch kind for a requested type name, checked against the object's shape.
pub(crate) fn new_stitch_kind(type_name: &str, shape: &Shape) -> Result<StitchKind, String> {
    let t = type_name.trim().to_ascii_lowercase();
    let kind = match t.as_str() {
        "run" | "running" | "running_stitch" => StitchKind::Run(RunParams::default()),
        "bean" | "triple" | "triple_run" => StitchKind::Run(RunParams { repeats: 3, ..Default::default() }),
        "satin" | "column" => StitchKind::Satin(SatinParams::default()),
        "fill" | "tatami" => StitchKind::Fill(FillParams::default()),
        "contour" | "spiral" => {
            StitchKind::Contour(ContourParams { spiral: t == "spiral", ..Default::default() })
        }
        "applique" | "appliqué" => StitchKind::Applique(AppliqueParams::default()),
        _ => {
            return Err(format!(
                "unknown stitch type '{type_name}'. Use run, bean, satin, fill, contour or applique"
            ));
        }
    };
    match shape {
        Shape::Path { path } if path.is_closed() => Ok(kind),
        Shape::Path { .. } => match kind {
            StitchKind::Run(_) | StitchKind::Satin(_) => Ok(kind),
            _ => Err(format!(
                "{} needs a closed shape; this object is an open line (use run, bean or satin)",
                kind.name()
            )),
        },
        Shape::Column { .. } => match kind {
            StitchKind::Satin(_) => Ok(kind),
            _ => Err("this object is a satin column defined by two rails; it can only be satin".into()),
        },
        Shape::Text(_) => match kind {
            StitchKind::Run(_) | StitchKind::Satin(_) | StitchKind::Fill(_) => Ok(kind),
            _ => Err("text can be stitched as run, satin or fill".into()),
        },
        Shape::Points { .. } | Shape::Stitches { .. } => {
            Err("manual and imported stitches keep their stitches; their stitch type cannot be changed"
                .into())
        }
    }
}

/// Strict `#rrggbb` / `#rgb` parsing (ASCII only).
pub(crate) fn parse_hex_color(s: &str) -> Option<kasnak_core::Rgb> {
    let h = s.trim().trim_start_matches('#');
    if (h.len() == 6 || h.len() == 3) && h.chars().all(|c| c.is_ascii_hexdigit()) {
        kasnak_core::Rgb::from_hex(h)
    } else {
        None
    }
}
