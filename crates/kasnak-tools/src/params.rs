//! Parameter specifications, coercion and clamping shared by the editing tools.
//!
//! Every stitch parameter has a kind and a safe range (PLAN.md §6; wave K2 ranges follow the
//! properties panel, `packages/ui/src/components/panels/paramDefs.ts`). Values from the model
//! are coerced (numbers given as strings are accepted, percentages for fractions), clamped to the
//! range and the clamping is reported back as a note, so the model learns the limits.
//!
//! Besides the stitch parameters of the object's type, [`apply_params`] takes:
//! - run styles as flat keys (`style`, `stem_width`, `tooth_length`, `tooth_spacing`, `flip`,
//!   `every`, `randomness`), so schemas stay in the subset every provider accepts;
//! - object keys (`name`, `visible`, `locked`, `connector`, `remove_overlaps`, `skip_hidden_edge_run`,
//!   `angle_lines`);
//! - lock-stitch keys (`tie_in`, `tie_off`, `lock_style`, `lock_length`, `lock_count`,
//!   `tie_off_style`, `tie_off_length`, `tie_off_count`, or a nested `locks` object);
//! - text keys on text objects and `underlay`.

use crate::summary::{fmt_num, round1, round2, shape_kind, truncate};
use kasnak_core::{
    AppliqueParams, Connector, ContourParams, CrossParams, FillParams, GlyphStitch, MotifFillParams,
    MotifRunParams, Object, OpenFillParams, OpenPattern, Point, RippleParams, RoughEdge, RunParams, RunStyle,
    SatinParams, Shape, StippleParams, StitchKind, TartanParams, TextSpec, Underlay,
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
    /// Float clamped to a range, or `null` / "auto" (automatic, unset).
    OptF(f64, f64),
    /// Integer clamped to a range, or `null` (unset).
    OptI(i64, i64),
    /// One of the values, or `null` (unset).
    OptEnum(&'static [&'static str]),
    /// Fraction clamped to a range; numbers above 1 (up to 100) and "30%" are percentages.
    Frac(f64, f64),
    /// Per-side values `[a, b]` clamped to a range; one number = both sides; `null` = linked.
    Sides(f64, f64),
    /// Rough edge: `null` = off, `{}` / true = on with defaults, `{amount, randomness, sides}`.
    Rough,
    /// Gradient density: `null` = even, `[[at, factor], …]` or a preset name.
    Profile,
    /// Tartan sett: `[{width, thread}, …]` or `[[width, thread], …]` (FS-20).
    Sett,
    /// Multicolour satin lanes: `[{thread, fraction}, …]`, `[[thread, fraction], …]` or `[thread, …]`
    /// (equal lanes); `null` / `[]` = one colour (OS-15).
    Lanes,
}

type PSpec = (&'static str, PKind);

const RUN_SPEC: &[PSpec] = &[
    ("length", PKind::F(1.0, 6.0)),
    ("repeats", PKind::Odd(1, 9)),
    ("passes", PKind::I(1, 9)),
    ("style", PKind::Enum(RUN_STYLES)),
];
const SATIN_SPEC: &[PSpec] = &[
    // Above 1 mm the column becomes an open zigzag (OS-07, as typed in the properties panel).
    ("spacing", PKind::F(0.25, 5.0)),
    ("auto_spacing", PKind::Bool),
    ("pull_comp", PKind::F(0.0, 1.0)),
    ("pull_comp_percent", PKind::F(0.0, 0.5)),
    ("pull_comp_sides", PKind::Sides(0.0, 1.0)),
    ("push_comp", PKind::OptF(0.0, 1.0)),
    ("short_stitches", PKind::Bool),
    ("split_width", PKind::F(5.0, 12.0)),
    ("width", PKind::F(0.8, 12.0)),
    ("centre_line", PKind::Bool),
    ("angle_deg", PKind::OptAngle180),
    ("corner", PKind::Enum(&["fan", "mitre", "cap", "overlap"])),
    ("layers", PKind::I(1, 5)),
    ("along", PKind::Bool),
    ("keep_long", PKind::Bool),
    ("rough_edge", PKind::Rough),
    ("density_profile", PKind::Profile),
    ("lanes", PKind::Lanes),
];
const FILL_SPEC: &[PSpec] = &[
    ("angle_deg", PKind::Angle),
    ("spacing", PKind::F(0.25, 1.0)),
    ("stitch_length", PKind::F(2.0, 7.0)),
    ("stagger", PKind::I(2, 5)),
    ("pull_comp", PKind::F(0.0, 1.0)),
    ("min_segment", PKind::F(0.2, 2.0)),
    ("travel_inset", PKind::F(0.0, 2.0)),
    ("random_offset", PKind::Frac(0.0, 1.0)),
    ("rough_edge", PKind::Rough),
    ("density_profile", PKind::Profile),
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
    ("cover", PKind::Enum(&["satin", "blanket", "triple_run", "none"])),
    ("cut_line", PKind::Bool),
];
const STIPPLE_SPEC: &[PSpec] =
    &[("spacing", PKind::F(1.0, 15.0)), ("stitch_length", PKind::F(1.0, 5.0)), ("repeats", PKind::Odd(1, 3))];
// Ripple (MA-12): rows a few mm apart, single or triple run.
const RIPPLE_SPEC: &[PSpec] = &[
    ("spacing", PKind::F(1.0, 15.0)),
    ("stitch_length", PKind::F(1.0, 6.0)),
    ("spiral", PKind::Bool),
    ("repeats", PKind::Odd(1, 3)),
];
const CROSS_SPEC: &[PSpec] = &[
    ("cell", PKind::F(1.0, 15.0)),
    ("repeats", PKind::I(1, 2)),
    ("coverage", PKind::Frac(0.1, 1.0)),
    ("design_grid", PKind::Bool),
];
const OPEN_FILL_SPEC: &[PSpec] = &[
    ("pattern", PKind::Enum(OPEN_PATTERNS)),
    ("angle_deg", PKind::Angle),
    ("spacing", PKind::F(0.8, 15.0)),
    ("stitch_length", PKind::F(1.0, 12.0)),
    ("trapunto", PKind::Bool),
];
// Wave K5 motif kinds (D-60); ranges follow the motif panel (typed limits).
const MOTIF_RUN_SPEC: &[PSpec] = &[
    ("motif", PKind::Str(100)),
    ("size", PKind::F(1.0, 100.0)),
    ("spacing", PKind::F(0.0, 50.0)),
    ("flip", PKind::Bool),
    ("alternate", PKind::Bool),
    ("repeats", PKind::Odd(1, 3)),
];
const MOTIF_FILL_SPEC: &[PSpec] = &[
    ("motif", PKind::Str(100)),
    ("size", PKind::F(1.0, 100.0)),
    ("spacing_x", PKind::F(0.5, 200.0)),
    ("spacing_y", PKind::F(0.5, 200.0)),
    ("row_offset", PKind::Frac(0.0, 1.0)),
    ("angle_deg", PKind::Angle),
    ("repeats", PKind::Odd(1, 3)),
];
// Tartan (FS-20): each layer is an open tatami, so spacing goes wider than a fill's.
const TARTAN_SPEC: &[PSpec] = &[
    ("sett", PKind::Sett),
    ("mirror", PKind::Bool),
    ("angle_deg", PKind::Angle),
    ("spacing", PKind::F(0.4, 3.0)),
    ("stitch_length", PKind::F(1.5, 7.0)),
];
const TEXT_SPEC: &[PSpec] = &[
    ("text", PKind::Str(500)),
    ("height_mm", PKind::F(2.0, 300.0)),
    ("letter_spacing", PKind::F(-5.0, 20.0)),
    ("line_spacing", PKind::F(0.5, 3.0)),
    ("weight", PKind::F(0.5, 3.0)),
    ("align", PKind::Enum(&["left", "center", "right"])),
    ("glyph_stitch", PKind::Enum(&["auto", "satin", "fill", "run", "outline"])),
    ("angle_deg", PKind::OptAngle180),
];
const UNDERLAY_VALUES: &[&str] = &["auto", "none"];

/// Run styles (D-45, `RunStyle`).
pub(crate) const RUN_STYLES: &[&str] = &["plain", "back", "stem", "blanket", "alternating", "handmade"];
/// Open-fill patterns (`OpenPattern`).
pub(crate) const OPEN_PATTERNS: &[&str] =
    &["zigzag", "comb", "parallel", "grid", "coil", "concentric", "string", "lattice"];
/// Lock-stitch shapes (`LockStyle`).
pub(crate) const LOCK_STYLES: &[&str] = &["run_back", "back_and_forth", "triangle", "none"];
/// Connections after an object (`Connector`).
pub(crate) const CONNECTORS: &[&str] = &["auto", "trim", "travel", "stop"];

/// Run-style parameters as flat keys: (key, style, field in `RunStyle`, kind).
const STYLE_SUB: &[(&str, &str, &str, PKind)] = &[
    ("stem_width", "stem", "width", PKind::F(0.5, 4.0)),
    ("tooth_length", "blanket", "tooth_length", PKind::F(0.5, 12.0)),
    ("tooth_spacing", "blanket", "spacing", PKind::F(0.5, 12.0)),
    ("flip", "blanket", "flip", PKind::Bool),
    ("every", "alternating", "every", PKind::I(2, 6)),
    ("randomness", "handmade", "randomness", PKind::Frac(0.0, 1.0)),
];

/// Lock-stitch keys: (key, field in `LockSettings`, kind).
const LOCK_SPEC: &[(&str, &str, PKind)] = &[
    ("tie_in", "tie_in", PKind::Bool),
    ("tie_off", "tie_off", PKind::Bool),
    ("lock_style", "style", PKind::Enum(LOCK_STYLES)),
    ("lock_length", "length", PKind::F(0.3, 2.0)),
    ("lock_count", "count", PKind::I(1, 8)),
    ("tie_off_style", "tie_off_style", PKind::OptEnum(LOCK_STYLES)),
    ("tie_off_length", "tie_off_length", PKind::OptF(0.3, 2.0)),
    ("tie_off_count", "tie_off_count", PKind::OptI(1, 8)),
];

/// Object keys valid for every object.
const OBJECT_KEYS: &[&str] =
    &["name", "visible", "locked", "connector", "remove_overlaps", "skip_hidden_edge_run", "angle_lines"];

/// Most angle lines per object.
const MAX_ANGLE_LINES: usize = 32;

fn stitch_spec(k: &StitchKind) -> &'static [PSpec] {
    match k {
        StitchKind::Run(_) => RUN_SPEC,
        StitchKind::Satin(_) => SATIN_SPEC,
        StitchKind::Fill(_) => FILL_SPEC,
        StitchKind::Contour(_) => CONTOUR_SPEC,
        StitchKind::Applique(_) => APPLIQUE_SPEC,
        StitchKind::Stipple(_) => STIPPLE_SPEC,
        StitchKind::Cross(_) => CROSS_SPEC,
        StitchKind::OpenFill(_) => OPEN_FILL_SPEC,
        StitchKind::MotifRun(_) => MOTIF_RUN_SPEC,
        StitchKind::MotifFill(_) => MOTIF_FILL_SPEC,
        StitchKind::Tartan(_) => TARTAN_SPEC,
        StitchKind::Ripple(_) => RIPPLE_SPEC,
        StitchKind::Manual | StitchKind::Imported => &[],
    }
}

/// Map common synonyms to the canonical key of the stitch type.
pub(crate) fn canonical_key(key: &str, kind: &StitchKind) -> String {
    let k = key.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    let k = match k.as_str() {
        "density" | "row_spacing" => "spacing",
        "angle" | "stitch_angle" | "fill_angle" | "satin_angle" | "glyph_angle" | "row_angle" => "angle_deg",
        "center_line" => "centre_line",
        "pull_compensation" | "pullcomp" => "pull_comp",
        "height" | "size" | "text_height" => "height_mm",
        "font_weight" | "boldness" => "weight",
        "string" | "content" => "text",
        "auto_density" | "automatic_density" | "automatic_spacing" => "auto_spacing",
        "pull_comp_per_side" | "pull_comp_side" | "side_pull_comp" => "pull_comp_sides",
        "push_compensation" | "pushcomp" => "push_comp",
        "corners" | "corner_style" => "corner",
        "raised" | "raised_layers" | "layer_count" => "layers",
        "rows_along" | "along_column" => "along",
        "keep_long_stitches" | "machine_split" => "keep_long",
        "rough" | "rough_edges" | "fluffy_edge" | "fluffy_edges" => "rough_edge",
        "gradient" | "gradient_density" | "density_curve" | "density_gradient" => "density_profile",
        "random" | "randomize" | "randomise" | "random_needle_points" | "random_offsets" => "random_offset",
        "cover_stitch" | "cover_style" | "finish" => "cover",
        "cutting_line" | "cut" => "cut_line",
        "run_style" | "line_style" | "look" => "style",
        "pass_count" | "repeat_passes" => "passes",
        "cell_size" | "cross_size" | "grid_size" => "cell",
        "fill_pattern" | "open_pattern" => "pattern",
        "after" | "after_object" | "connection" | "connect" => "connector",
        "remove_overlap" | "cut_away" | "remove_hidden_stitching" | "overlap_removal" => "remove_overlaps",
        "hidden_edge_run" | "skip_edge_run" | "skip_hidden_edge_runs" => "skip_hidden_edge_run",
        "angle_line" | "direction_lines" | "stitch_direction_lines" => "angle_lines",
        "show" => "visible",
        "lock" => "locked",
        "teeth_length" => "tooth_length",
        "teeth_spacing" => "tooth_spacing",
        "triple_every" => "every",
        "irregularity" => "randomness",
        // Waves K4 / K5.
        "is_guide" | "guide_object" => "guide",
        "warp" | "envelope_preset" => "envelope",
        "function_pins" | "pin" | "machine_functions" => "pins",
        "vertical_text" | "stacked" => "vertical",
        "sewing_order_letters" | "letter_sequence" | "letters_order" => "letter_order",
        "roster_column" | "name_placeholder" | "variable" => "placeholder",
        "alternate_colors" | "alternate_colours" | "alternating_threads" | "alternating_colors" => {
            "alternate_threads"
        }
        "text_border" | "outline_border" => "border",
        "drop_shadow" | "text_shadow" => "shadow",
        "letter_overrides" | "per_letter" | "glyph_override" | "letter_adjustments" => "glyph_overrides",
        "radial_center" | "radial" | "radial_fill" | "centre" | "center" => "radial_centre",
        "guide_curve" | "guides" | "curves" | "guided_curves" => "guide_curves",
        "fill_texture" | "textured" | "texture_pattern" => "texture",
        "stamp" | "emboss" | "embossed" => "stamps",
        "split_line" | "needle_lines" => "split_lines",
        "applique_fabric" | "appliqué_fabric" => "fabric",
        "motif_id" => "motif",
        "motif_size" => "size",
        "row_shift" => "row_offset",
        // Tartan and multicolour satin (FS-20, OS-15).
        "stripes" | "tartan_sett" | "sett_stripes" => "sett",
        "mirrored" | "symmetric" | "mirror_sett" => "mirror",
        "colour_lanes" | "color_lanes" | "multicolour" | "multicolor" | "multi_colour" | "multi_color" => {
            "lanes"
        }
        other => other,
    }
    .to_string();
    match (k.as_str(), kind) {
        ("stitch_length", StitchKind::Run(_)) => "length".into(),
        (
            "length",
            StitchKind::Fill(_)
            | StitchKind::Contour(_)
            | StitchKind::Stipple(_)
            | StitchKind::OpenFill(_)
            | StitchKind::Tartan(_)
            | StitchKind::Ripple(_),
        ) => "stitch_length".into(),
        // Ripple: single / triple run (MA-12 calls it passes).
        ("passes", StitchKind::Ripple(_)) => "repeats".into(),
        ("column_width", _) => "width".into(),
        // Run style parameters given with their RunStyle field names.
        ("width" | "band_width", StitchKind::Run(_)) => "stem_width".into(),
        ("spacing", StitchKind::Run(_)) => "tooth_spacing".into(),
        ("random_offset", StitchKind::Run(_)) => "randomness".into(),
        ("spacing", StitchKind::Cross(_)) => "cell".into(),
        ("height_mm" | "width", StitchKind::MotifRun(_) | StitchKind::MotifFill(_)) => "size".into(),
        ("offset", StitchKind::MotifFill(_)) => "row_offset".into(),
        ("pattern", StitchKind::Fill(_)) => "texture".into(),
        _ => k,
    }
}

/// Canonical spelling of enum values (aliases models tend to use).
fn enum_alias(s: &str) -> String {
    let s = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    match s.as_str() {
        "centre" | "middle" => "center",
        "miter" | "mitred" | "mitered" | "sharp" => "mitre",
        "triple" | "bean" | "triple_stitch" | "triplerun" => "triple_run",
        "raw" | "raw_edge" | "no_cover" => "none",
        "runback" | "run_back_stitch" => "run_back",
        "backandforth" | "back_forth" => "back_and_forth",
        "normal" | "running" | "single" => "plain",
        "backstitch" | "back_stitch" => "back",
        "stem_stitch" | "rope" => "stem",
        "blanket_stitch" | "e_stitch" | "estitch" => "blanket",
        "alternating_run" | "single_triple" => "alternating",
        "hand_made" | "hand_stitched" | "handsewn" | "hand_sewn" => "handmade",
        "concentric_coil" => "concentric",
        "parallel_lines" | "lines" => "parallel",
        _ => return s,
    }
    .to_string()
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

/// `null`, or a string meaning "automatic / unset".
fn is_auto(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => matches!(
            s.trim().to_ascii_lowercase().as_str(),
            "auto" | "automatic" | "none" | "null" | "default" | "same" | "unset" | ""
        ),
        _ => false,
    }
}

/// A point `[x, y]` or `{x, y}` (mm).
pub(crate) fn point_arg(v: &Value) -> Option<Point> {
    let (x, y) = match v {
        Value::Array(a) if a.len() == 2 => (a.first().and_then(number), a.get(1).and_then(number)),
        Value::Object(o) => (o.get("x").and_then(number), o.get("y").and_then(number)),
        Value::String(s) => {
            let mut it = s.split([',', ';', ' ']).filter(|t| !t.trim().is_empty());
            let x = it.next().and_then(|t| t.trim().parse::<f64>().ok());
            let y = it.next().and_then(|t| t.trim().parse::<f64>().ok());
            if it.next().is_some() {
                return None;
            }
            (x, y)
        }
        _ => (None, None),
    };
    match (x, y) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Some(Point::new(x, y)),
        _ => None,
    }
}

/// A line `[x1, y1, x2, y2]`, `[[x1, y1], [x2, y2]]` or `{from, to}` (mm).
pub(crate) fn line_arg(v: &Value) -> Option<[Point; 2]> {
    match v {
        Value::Array(a) if a.len() == 4 => {
            let n: Vec<f64> = a.iter().filter_map(number).collect();
            (n.len() == 4).then(|| [Point::new(n[0], n[1]), Point::new(n[2], n[3])])
        }
        Value::Array(a) if a.len() == 2 => Some([point_arg(&a[0])?, point_arg(&a[1])?]),
        Value::Object(o) => Some([
            point_arg(o.get("from").or_else(|| o.get("a"))?)?,
            point_arg(o.get("to").or_else(|| o.get("b"))?)?,
        ]),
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
            let s = v.as_str().map(enum_alias).unwrap_or_default();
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
        PKind::OptF(lo, hi) => {
            if is_auto(v) {
                return Ok(Value::Null);
            }
            coerce(key, PKind::F(lo, hi), v, notes)
                .map_err(|_| format!("{key} must be a number, or null for automatic"))
        }
        PKind::OptI(lo, hi) => {
            if is_auto(v) {
                return Ok(Value::Null);
            }
            coerce(key, PKind::I(lo, hi), v, notes)
                .map_err(|_| format!("{key} must be a number, or null (same as the tie-in)"))
        }
        PKind::OptEnum(values) => {
            if v.is_null() || v.as_str().is_some_and(|s| matches!(s.trim(), "" | "same" | "null" | "default"))
            {
                return Ok(Value::Null);
            }
            coerce(key, PKind::Enum(values), v, notes)
                .map_err(|_| format!("{key} must be one of: {}, or null", values.join(", ")))
        }
        PKind::Frac(lo, hi) => {
            let (x, percent) = match v {
                Value::String(s) if s.trim().ends_with('%') => {
                    let n = s.trim().trim_end_matches('%').trim().parse::<f64>().ok();
                    (n.filter(|n| n.is_finite()).map(|n| n / 100.0), true)
                }
                other => match number(other) {
                    Some(n) if n > 1.0 && n <= 100.0 => (Some(n / 100.0), true),
                    n => (n, false),
                },
            };
            let x = x.ok_or_else(|| format!("{key} must be a number from {lo} to {hi} (or a percentage)"))?;
            if percent {
                notes.push(format!("{key} read as a percentage: {}", fmt_num(x)));
            }
            let c = x.clamp(lo, hi);
            if (c - x).abs() > 1e-9 {
                clamp_note(notes, x, lo, hi, c);
            }
            Ok(json!(round2(c)))
        }
        PKind::Sides(lo, hi) => {
            if is_auto(v)
                || matches!(v, Value::Bool(false))
                || v.as_str().is_some_and(|s| s.trim().eq_ignore_ascii_case("linked"))
            {
                return Ok(Value::Null);
            }
            let pair: Vec<Value> = match v {
                Value::Array(a) if a.len() == 2 => a.clone(),
                Value::Object(o) => vec![
                    o.get("a").cloned().unwrap_or(Value::Null),
                    o.get("b").cloned().unwrap_or(Value::Null),
                ],
                Value::Number(_) | Value::String(_) => vec![v.clone(), v.clone()],
                _ => Vec::new(),
            };
            if pair.len() != 2 || pair.iter().any(|x| number(x).is_none()) {
                return Err(format!("{key} must be [side A, side B] in mm, or null to link both sides"));
            }
            let a = coerce(key, PKind::F(lo, hi), &pair[0], notes)?;
            let b = coerce(key, PKind::F(lo, hi), &pair[1], notes)?;
            Ok(json!([a, b]))
        }
        PKind::Rough => coerce_rough(v, &Value::Null, notes),
        PKind::Profile => coerce_profile(v, notes),
        PKind::Sett => coerce_sett(v, notes),
        PKind::Lanes => coerce_lanes(v, notes),
    }
}

/// Most stripes in a tartan sett.
const MAX_STRIPES: usize = 24;

/// A palette index (thread numbers are 0-based, as everywhere in the tools).
fn thread_index(key: &str, v: &Value) -> Result<usize, String> {
    match number(v) {
        Some(x) if x >= 0.0 && x.fract() == 0.0 && x < 1e6 => Ok(x as usize),
        _ => Err(format!("{key}: thread must be a palette index (0, 1, 2 …)")),
    }
}

/// Tartan sett (FS-20): 1–24 stripes `{width (mm, 0.5–100), thread}`; `[]` = one stripe in the
/// object's thread.
fn coerce_sett(v: &Value, notes: &mut Vec<String>) -> Result<Value, String> {
    let usage =
        "sett must be [{width, thread}, …] (width mm 0.5–100, thread = palette index) or [] for one stripe";
    let Value::Array(list) = v else { return Err(usage.into()) };
    if list.len() > MAX_STRIPES {
        return Err(format!("sett has {} stripes; at most {MAX_STRIPES}", list.len()));
    }
    let mut out = Vec::with_capacity(list.len());
    for s in list {
        let (w, t) = match s {
            Value::Array(p) if p.len() == 2 => (&p[0], &p[1]),
            Value::Object(o) => match (o.get("width").or_else(|| o.get("width_mm")), o.get("thread")) {
                (Some(w), Some(t)) => (w, t),
                _ => return Err(usage.into()),
            },
            _ => return Err(usage.into()),
        };
        let width = coerce("sett width", PKind::F(0.5, 100.0), w, notes)?;
        out.push(json!({"width": width, "thread": thread_index("sett", t)?}));
    }
    Ok(Value::Array(out))
}

/// Multicolour satin lanes (OS-15): 2–4 lanes `{thread, fraction}` (fractions normalised to sum
/// to 1; plain thread numbers = equal lanes); `null` / `[]` = one colour.
fn coerce_lanes(v: &Value, notes: &mut Vec<String>) -> Result<Value, String> {
    let usage = "lanes must be 2–4 lanes [{thread, fraction}, …] from side A to side B (or [thread, …] for equal lanes), or [] for one colour";
    let list = match v {
        Value::Null | Value::Bool(false) => return Ok(json!([])),
        Value::Array(a) => a,
        _ => return Err(usage.into()),
    };
    if list.is_empty() {
        return Ok(json!([]));
    }
    if !(2..=4).contains(&list.len()) {
        return Err(format!("{usage} (got {})", list.len()));
    }
    let mut lanes: Vec<(usize, f64)> = Vec::with_capacity(list.len());
    for l in list {
        let (t, f) = match l {
            Value::Array(p) if p.len() == 2 => (&p[0], Some(&p[1])),
            Value::Object(o) => (o.get("thread").ok_or_else(|| usage.to_string())?, o.get("fraction")),
            other => (other, None),
        };
        let f = match f {
            Some(f) => coerce("lane fraction", PKind::F(0.05, 1.0), f, notes)?.as_f64().unwrap_or(1.0),
            None => 1.0,
        };
        lanes.push((thread_index("lanes", t)?, f));
    }
    let total: f64 = lanes.iter().map(|l| l.1).sum();
    Ok(json!(
        lanes.iter().map(|(t, f)| json!({"thread": t, "fraction": round2(f / total)})).collect::<Vec<_>>()
    ))
}

/// Rough edge: merged onto `old` (or the default) so a partial object changes only its keys.
fn coerce_rough(v: &Value, old: &Value, notes: &mut Vec<String>) -> Result<Value, String> {
    let base = || {
        if old.is_object() {
            old.clone()
        } else {
            serde_json::to_value(RoughEdge::default()).unwrap_or(Value::Null)
        }
    };
    let off = |s: &str| matches!(s, "off" | "none" | "false" | "no" | "clean" | "null" | "");
    let mut out = match v {
        Value::Null | Value::Bool(false) => return Ok(Value::Null),
        Value::String(s) if off(&s.trim().to_ascii_lowercase()) => return Ok(Value::Null),
        Value::Bool(true) | Value::String(_) => base(),
        Value::Number(_) => {
            let mut b = base();
            b["amount"] = coerce("rough_edge.amount", PKind::F(0.2, 10.0), v, notes)?;
            b
        }
        Value::Object(m) => {
            let mut b = base();
            for (k, x) in m {
                match k.as_str() {
                    "amount" | "depth" => {
                        b["amount"] = coerce("rough_edge.amount", PKind::F(0.2, 10.0), x, notes)?
                    }
                    "randomness" | "random" => {
                        b["randomness"] = coerce("rough_edge.randomness", PKind::Frac(0.0, 1.0), x, notes)?
                    }
                    "sides" | "side" | "edges" => {
                        let s = x.as_str().map(|s| s.trim().to_ascii_lowercase().replace([' ', '-'], "_"));
                        b["sides"] = json!(match s.as_deref() {
                            Some("both" | "all") => "both",
                            Some("a" | "side_a" | "start" | "starts" | "row_starts" | "left") => "a",
                            Some("b" | "side_b" | "end" | "ends" | "row_ends" | "right") => "b",
                            _ =>
                                return Err(
                                    "rough_edge.sides must be both, a (satin side A / fill row starts) or b"
                                        .into()
                                ),
                        });
                    }
                    other => {
                        return Err(format!(
                            "unknown rough_edge key {other}; use amount (mm), randomness (0–1) and sides (both, a, b)"
                        ));
                    }
                }
            }
            b
        }
        _ => return Err("rough_edge must be null (off), {} (on) or {amount, randomness, sides}".into()),
    };
    if !out.is_object() {
        out = base();
    }
    Ok(out)
}

/// Gradient density: `null` (even), a preset name, `[[at, factor], …]`, `[{at, factor}, …]` or
/// `{stops: […]}`. Positions 0–1, factors 0.5–4 (as in the properties panel), 2–8 stops.
fn coerce_profile(v: &Value, notes: &mut Vec<String>) -> Result<Value, String> {
    let stops: Vec<Value> = match v {
        Value::Null | Value::Bool(false) => return Ok(Value::Null),
        Value::String(s) => {
            let p = s.trim().to_ascii_lowercase().replace([' ', '-'], "_");
            let pairs: &[(f64, f64)] = match p.as_str() {
                "none" | "off" | "even" | "null" | "" => return Ok(Value::Null),
                "fade_out" | "fadeout" => &[(0.0, 1.0), (1.0, 3.0)],
                "fade_in" | "fadein" => &[(0.0, 3.0), (1.0, 1.0)],
                "light_middle" | "light_centre" | "light_center" => &[(0.0, 1.0), (0.5, 2.5), (1.0, 1.0)],
                _ => {
                    return Err(
                        "density_profile presets: fade_out, fade_in, light_middle (or [[at, factor], …], null = even)"
                            .into(),
                    );
                }
            };
            pairs.iter().map(|(a, f)| json!([a, f])).collect()
        }
        Value::Array(a) => a.clone(),
        Value::Object(o) => match o.get("stops") {
            Some(Value::Array(a)) => a.clone(),
            _ => {
                return Err("density_profile must be [[at, factor], …] (at 0–1, factor 0.5–4) or null".into());
            }
        },
        _ => return Err("density_profile must be [[at, factor], …] (at 0–1, factor 0.5–4) or null".into()),
    };
    if !(2..=8).contains(&stops.len()) {
        return Err(format!("density_profile needs 2–8 stops (got {})", stops.len()));
    }
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(stops.len());
    for s in &stops {
        let (at, factor) = match s {
            Value::Array(p) if p.len() == 2 => (number(&p[0]), number(&p[1])),
            Value::Object(o) => (o.get("at").and_then(number), o.get("factor").and_then(number)),
            _ => (None, None),
        };
        let (Some(at), Some(factor)) = (at, factor) else {
            return Err("each density_profile stop must be [at, factor] (at 0–1 along the stitching, factor 1 = normal spacing, 3 = three times more open)".into());
        };
        let at =
            coerce("density_profile at", PKind::Frac(0.0, 1.0), &json!(at), notes)?.as_f64().unwrap_or(0.0);
        let factor = coerce("density_profile factor", PKind::F(0.5, 4.0), &json!(factor), notes)?
            .as_f64()
            .unwrap_or(1.0);
        out.push((at, factor));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(
        json!({"stops": out.iter().map(|(at, factor)| json!({"at": at, "factor": factor})).collect::<Vec<_>>()}),
    )
}

fn value_text(key: &str, v: &Value) -> String {
    let degrees = key.ends_with("angle_deg");
    match v {
        Value::Null if degrees => "automatic".into(),
        Value::Null => match key {
            "push_comp" => "automatic".into(),
            "pull_comp_sides" => "linked".into(),
            "rough_edge" => "off".into(),
            "density_profile" => "even".into(),
            k if k.starts_with("tie_off_") => "same as tie-in".into(),
            _ => "none".into(),
        },
        Value::Number(n) => {
            let s = n.as_f64().map(fmt_num).unwrap_or_else(|| n.to_string());
            if degrees { format!("{s}°") } else { s }
        }
        Value::String(s) => format!("'{}'", truncate(s, 30)),
        Value::Object(_) | Value::Array(_) => {
            let compact = match (key, v) {
                ("density_profile", Value::Object(o)) => o
                    .get("stops")
                    .and_then(Value::as_array)
                    .map(|s| {
                        let parts: Vec<String> = s
                            .iter()
                            .map(|x| {
                                format!(
                                    "{}→×{}",
                                    fmt_num(x["at"].as_f64().unwrap_or(0.0)),
                                    fmt_num(x["factor"].as_f64().unwrap_or(1.0))
                                )
                            })
                            .collect();
                        parts.join(" ")
                    })
                    .unwrap_or_default(),
                _ => v.to_string(),
            };
            truncate(&compact, 60)
        }
        other => other.to_string(),
    }
}

fn same_value(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-9,
        // A list field left out when empty (satin `lanes`) equals `[]`.
        _ if a.is_null() && b.is_array() => b.as_array().is_some_and(Vec::is_empty),
        _ => a == b,
    }
}

/// Whether `params` may change a locked object: they unlock it (`locked: false`), or they only
/// show / hide / lock it (as the app's "show all", "hide unselected", group eye and lock).
pub(crate) fn unlocks(params: &Map<String, Value>) -> bool {
    let key = |k: &str| canonical_key(k, &StitchKind::default());
    let unlock = params.iter().any(|(k, v)| key(k) == "locked" && boolean(v) == Some(false));
    let flags_only =
        !params.is_empty() && params.keys().all(|k| matches!(key(k).as_str(), "visible" | "locked"));
    unlock || flags_only
}

/// `params` with a nested `locks` / `lock_stitches` object flattened into lock keys.
fn expand_params(params: &Map<String, Value>) -> Vec<(String, Value)> {
    let mut out = Vec::with_capacity(params.len());
    for (k, v) in params {
        let key = k.trim().to_ascii_lowercase();
        if matches!(key.as_str(), "locks" | "lock_stitches" | "lock_settings")
            && let Value::Object(m) = v
        {
            for (lk, lv) in m {
                let name = match lk.trim().to_ascii_lowercase().as_str() {
                    "style" => "lock_style".to_string(),
                    "length" => "lock_length".to_string(),
                    "count" => "lock_count".to_string(),
                    other => other.to_string(),
                };
                out.push((name, lv.clone()));
            }
            continue;
        }
        out.push((k.clone(), v.clone()));
    }
    out
}

/// Apply partial parameters to an object (stitch params, run style, object keys, lock
/// stitches, text params, underlay). Returns human-readable "key old → new" diffs.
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
    let mut locks_json = serde_json::to_value(&o.locks).map_err(|e| e.to_string())?;
    let entries = expand_params(params);
    let is_run = matches!(o.stitch, StitchKind::Run(_));
    let mut diffs = Vec::new();
    let mut unknown = Vec::new();

    // Run style first, so its parameters (any order) apply to the new style.
    if is_run && let Some((_, v)) = entries.iter().find(|(k, _)| canonical_key(k, &o.stitch) == "style") {
        let name = coerce("style", PKind::Enum(RUN_STYLES), v, notes)?;
        let name = name.as_str().unwrap_or("plain");
        let old = stitch_json["style"]["type"].as_str().unwrap_or("plain").to_string();
        if name != old {
            let style: RunStyle = serde_json::from_value(json!({"type": name})).map_err(|e| e.to_string())?;
            stitch_json["style"] = serde_json::to_value(style).map_err(|e| e.to_string())?;
            diffs.push(format!("style {old} → {name}"));
        }
    }

    for (raw_key, v) in &entries {
        let key = canonical_key(raw_key, &o.stitch);
        if key == "type" || key == "stitch" || key == "stitch_type" {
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
        if OBJECT_KEYS.contains(&key.as_str()) {
            if let Some(d) = apply_object_key(o, &key, v, notes)? {
                diffs.push(d);
            }
            continue;
        }
        if let Some((_, field, kind)) = LOCK_SPEC.iter().find(|(k, _, _)| *k == key) {
            let new = coerce(&key, *kind, v, notes)?;
            let old = locks_json.get(*field).cloned().unwrap_or(Value::Null);
            if !same_value(&old, &new) {
                diffs.push(format!("{key} {} → {}", value_text(&key, &old), value_text(&key, &new)));
                locks_json[*field] = new;
            }
            continue;
        }
        if let Some(tj) = text_json.as_mut().filter(|_| key == "font") {
            let name = v.as_str().ok_or("font must be a font name (see list_catalog fonts)")?;
            let new =
                serde_json::to_value(crate::lettering::font_by_name(name)?).map_err(|e| e.to_string())?;
            if tj.get("font") != Some(&new) {
                diffs.push(format!("font → {}", name.trim()));
                tj["font"] = new;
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
        if is_run && key == "style" {
            continue; // handled above
        }
        if is_run && let Some((_, style, field, kind)) = STYLE_SUB.iter().find(|s| s.0 == key) {
            let current = stitch_json["style"]["type"].as_str().unwrap_or("plain").to_string();
            if current != *style {
                return Err(format!(
                    "{key} belongs to the {style} style; this line is {current} (also give style: \"{style}\")"
                ));
            }
            let new = coerce(&key, *kind, v, notes)?;
            let old = stitch_json["style"].get(*field).cloned().unwrap_or(Value::Null);
            if !same_value(&old, &new) {
                diffs.push(format!("{key} {} → {}", value_text(&key, &old), value_text(&key, &new)));
                stitch_json["style"][*field] = new;
            }
            continue;
        }
        // Motif fills: one spacing sets both directions.
        if key == "spacing" && matches!(o.stitch, StitchKind::MotifFill(_)) {
            for k in ["spacing_x", "spacing_y"] {
                let new = coerce(k, PKind::F(0.5, 200.0), v, notes)?;
                let old = stitch_json.get(k).cloned().unwrap_or(Value::Null);
                if !same_value(&old, &new) {
                    diffs.push(format!("{k} {} → {}", value_text(k, &old), value_text(k, &new)));
                    stitch_json[k] = new;
                }
            }
            continue;
        }
        if let Some((_, kind)) = spec.iter().find(|(k, _)| *k == key) {
            let old = stitch_json.get(&key).cloned().unwrap_or(Value::Null);
            let new = match kind {
                PKind::Rough => coerce_rough(v, &old, notes)?,
                // Built-in motif names get their id (design motifs: `params_k45::resolve_refs`).
                _ if key == "motif" => json!(crate::params_k45::builtin_ref(
                    coerce(&key, *kind, v, notes)?.as_str().unwrap_or_default()
                )),
                _ => coerce(&key, *kind, v, notes)?,
            };
            if !same_value(&old, &new) {
                diffs.push(format!("{key} {} → {}", value_text(&key, &old), value_text(&key, &new)));
                stitch_json[&key] = new;
            }
            continue;
        }
        if let Some(d) = crate::params_k45::apply_key(o, &key, v, &mut stitch_json, &mut text_json, notes)? {
            diffs.extend(d);
            continue;
        }
        unknown.push(raw_key.clone());
    }
    if !unknown.is_empty() {
        let mut allowed: Vec<&str> = spec.iter().map(|(k, _)| *k).collect();
        if is_run {
            allowed.extend(STYLE_SUB.iter().map(|s| s.0));
        }
        if text_json.is_some() {
            for (k, _) in TEXT_SPEC {
                if !allowed.contains(k) {
                    allowed.push(k);
                }
            }
            allowed.push("font");
        }
        allowed.extend(crate::params_k45::keys_for(o));
        allowed.push("underlay");
        let mut object_keys = OBJECT_KEYS.to_vec();
        object_keys.extend(crate::params_k45::OBJECT_K45_KEYS);
        return Err(format!(
            "unknown parameter(s) {} for {} {}. Allowed: {}; object keys: {}; lock stitches: {}",
            unknown.join(", "),
            o.stitch.name(),
            shape_kind(o),
            allowed.join(", "),
            object_keys.join(", "),
            LOCK_SPEC.iter().map(|l| l.0).collect::<Vec<_>>().join(", ")
        ));
    }
    o.stitch = serde_json::from_value(stitch_json).map_err(|e| e.to_string())?;
    o.locks = serde_json::from_value(locks_json).map_err(|e| e.to_string())?;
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
            GlyphStitch::Run | GlyphStitch::Outline if !matches!(o.stitch, StitchKind::Run(_)) => {
                o.stitch = StitchKind::Run(RunParams::default())
            }
            _ => {}
        }
        o.shape = Shape::Text(spec);
    }
    Ok(diffs)
}

/// Object keys valid for every stitch type. Returns the diff line, if the value changed.
fn apply_object_key(
    o: &mut Object,
    key: &str,
    v: &Value,
    notes: &mut Vec<String>,
) -> Result<Option<String>, String> {
    let flag = |name: &str, old: bool, new: bool| (old != new).then(|| format!("{name} {old} → {new}"));
    // Unset = the design's default (defaults v6): setting it is a change even to the same value.
    let set_flag = |name: &str, old: Option<bool>, new: bool| {
        (old != Some(new)).then(|| old.map_or(format!("{name} {new}"), |old| format!("{name} {old} → {new}")))
    };
    Ok(match key {
        "name" => {
            let s = match v {
                Value::Null => String::new(),
                Value::String(s) => truncate(s.trim(), 60),
                _ => return Err("name must be a string".into()),
            };
            if s == o.name {
                None
            } else {
                let line = format!("name '{}' → '{s}'", o.name);
                o.name = s;
                Some(line)
            }
        }
        "visible" => {
            let new = coerce(key, PKind::Bool, v, notes)?.as_bool().unwrap_or(true);
            let d = flag("visible", o.visible, new);
            o.visible = new;
            d
        }
        "locked" => {
            let new = coerce(key, PKind::Bool, v, notes)?.as_bool().unwrap_or(false);
            let d = flag("locked", o.locked, new);
            o.locked = new;
            d
        }
        "remove_overlaps" => {
            let new = coerce(key, PKind::Bool, v, notes)?.as_bool().unwrap_or(false);
            let d = set_flag("remove_overlaps", o.remove_overlaps, new);
            o.remove_overlaps = Some(new);
            d
        }
        "skip_hidden_edge_run" => {
            let new = coerce(key, PKind::Bool, v, notes)?.as_bool().unwrap_or(false);
            let d = set_flag("skip_hidden_edge_run", o.skip_hidden_edge_run, new);
            o.skip_hidden_edge_run = Some(new);
            d
        }
        "connector" => {
            let s = coerce(key, PKind::Enum(CONNECTORS), v, notes)?;
            let new = match s.as_str() {
                Some("trim") => Connector::Trim,
                Some("travel") => Connector::Travel,
                Some("stop") => Connector::Stop,
                _ => Connector::Auto,
            };
            let old = connector_name(o.connector);
            o.connector = new;
            (old != connector_name(new)).then(|| format!("connector {old} → {}", connector_name(new)))
        }
        "angle_lines" => {
            let lines = angle_lines_arg(o, v)?;
            let old = o.angle_lines.len();
            if lines == o.angle_lines {
                None
            } else {
                o.angle_lines = lines;
                Some(match o.angle_lines.len() {
                    0 => format!("angle lines cleared ({old} removed)"),
                    n => format!("angle lines {old} → {n}"),
                })
            }
        }
        _ => None,
    })
}

pub(crate) fn connector_name(c: Connector) -> &'static str {
    match c {
        Connector::Auto => "auto",
        Connector::Trim => "trim",
        Connector::Travel => "travel",
        Connector::Stop => "stop",
    }
}

/// Angle lines from the model (design mm) in the object's shape coordinates. `null` / `[]` /
/// "none" clears them. Only closed fill / satin / contour shapes and satin columns take them.
fn angle_lines_arg(o: &Object, v: &Value) -> Result<Vec<[Point; 2]>, String> {
    let list: Vec<Value> = match v {
        Value::Null => return Ok(Vec::new()),
        Value::String(s)
            if matches!(s.trim().to_ascii_lowercase().as_str(), "" | "none" | "clear" | "off") =>
        {
            return Ok(Vec::new());
        }
        Value::Array(a) => a.clone(),
        _ => {
            return Err(
                "angle_lines must be a list of lines [x1, y1, x2, y2] in mm, or [] to clear them".into()
            );
        }
    };
    if list.is_empty() {
        return Ok(Vec::new());
    }
    let shape_ok = match &o.shape {
        Shape::Path { path } => path.is_closed(),
        Shape::Column { .. } => true,
        _ => false,
    };
    let stitch_ok = matches!(o.stitch, StitchKind::Fill(_) | StitchKind::Satin(_) | StitchKind::Contour(_));
    if !shape_ok || !stitch_ok {
        return Err(format!(
            "angle lines work on closed fill, satin or contour shapes and satin columns (this is a {} {})",
            o.stitch.name(),
            shape_kind(o)
        ));
    }
    // A single flat line [x1, y1, x2, y2] is accepted too.
    let lines: Vec<Value> =
        if list.len() == 4 && list.iter().all(|x| x.is_number()) { vec![v.clone()] } else { list };
    if lines.len() > MAX_ANGLE_LINES {
        return Err(format!("at most {MAX_ANGLE_LINES} angle lines"));
    }
    let inverse = o.transform.inverse().ok_or("the object's transform cannot be inverted")?;
    let mut out = Vec::with_capacity(lines.len());
    for l in &lines {
        let [a, b] = line_arg(l).ok_or(
            "each angle line must be [x1, y1, x2, y2] (design mm, from one side of the shape to the other)",
        )?;
        if a.dist(b) < 0.1
            || a.x.abs() > 2000.0
            || a.y.abs() > 2000.0
            || b.x.abs() > 2000.0
            || b.y.abs() > 2000.0
        {
            return Err("an angle line must be longer than 0.1 mm and within ±2000 mm".into());
        }
        out.push([inverse.apply(a), inverse.apply(b)]);
    }
    Ok(out)
}

/// Stitch kind for a requested type name, checked against the object's shape, plus preset
/// parameters the name implies (e.g. `blanket` = run with the blanket style) for objects that
/// already have that stitch kind.
pub(crate) fn stitch_kind_for(
    type_name: &str,
    shape: &Shape,
) -> Result<(StitchKind, Map<String, Value>), String> {
    let t = type_name.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    let mut preset = Map::new();
    let run_style = |name: &str| -> StitchKind {
        let style: RunStyle = serde_json::from_value(json!({"type": name})).unwrap_or_default();
        StitchKind::Run(RunParams { style, ..Default::default() })
    };
    let kind = match t.as_str() {
        "run" | "running" | "running_stitch" => StitchKind::Run(RunParams::default()),
        "bean" | "triple" | "triple_run" => StitchKind::Run(RunParams { repeats: 3, ..Default::default() }),
        "backstitch" | "back_stitch" | "back" => {
            preset.insert("style".into(), json!("back"));
            run_style("back")
        }
        "stem" | "stem_stitch" => {
            preset.insert("style".into(), json!("stem"));
            run_style("stem")
        }
        "blanket" | "blanket_stitch" | "e_stitch" => {
            preset.insert("style".into(), json!("blanket"));
            run_style("blanket")
        }
        "alternating" | "alternating_run" => {
            preset.insert("style".into(), json!("alternating"));
            run_style("alternating")
        }
        "handmade" | "hand_made" | "hand_stitched" => {
            preset.insert("style".into(), json!("handmade"));
            run_style("handmade")
        }
        "satin" | "column" => StitchKind::Satin(SatinParams::default()),
        "open_zigzag" | "zigzag" => {
            // OS-07: a satin line with wide, fixed spacing (as "New lines ▸ Open zigzag").
            preset.insert("spacing".into(), json!(2.0));
            preset.insert("auto_spacing".into(), json!(false));
            StitchKind::Satin(SatinParams { spacing: 2.0, auto_spacing: false, ..Default::default() })
        }
        "fill" | "tatami" => StitchKind::Fill(FillParams::default()),
        "contour" | "spiral" => {
            StitchKind::Contour(ContourParams { spiral: t == "spiral", ..Default::default() })
        }
        "applique" | "appliqué" => StitchKind::Applique(AppliqueParams::default()),
        "stipple" | "meander" => StitchKind::Stipple(StippleParams::default()),
        "cross" | "cross_stitch" => StitchKind::Cross(CrossParams::default()),
        "open_fill" | "open" => StitchKind::OpenFill(OpenFillParams::default()),
        "lattice" | "lace" | "lace_lattice" => {
            // SP-02: the lace lattice (as the app's lace mode "New fills").
            preset.insert("pattern".into(), json!("lattice"));
            preset.insert("spacing".into(), json!(2.0));
            StitchKind::OpenFill(OpenFillParams {
                pattern: OpenPattern::Lattice,
                spacing: 2.0,
                ..Default::default()
            })
        }
        "motif_run" | "motif" | "motif_line" | "motifs" => StitchKind::MotifRun(MotifRunParams::default()),
        "motif_fill" | "motif_pattern" | "tiled_motifs" => StitchKind::MotifFill(MotifFillParams::default()),
        "tartan" | "plaid" => StitchKind::Tartan(TartanParams::default()),
        "ripple" | "ripple_fill" | "echo" | "echo_quilting" => StitchKind::Ripple(RippleParams::default()),
        "ripple_spiral" => {
            preset.insert("spiral".into(), json!(true));
            StitchKind::Ripple(RippleParams { spiral: true, ..Default::default() })
        }
        "knockdown" => {
            let k = kasnak_core::defaults::knockdown_params();
            if let Ok(Value::Object(m)) = serde_json::to_value(&k) {
                preset.extend(m);
            }
            StitchKind::OpenFill(k)
        }
        _ => {
            return Err(format!(
                "unknown stitch type '{type_name}'. Use run, bean, backstitch, stem, blanket, alternating, handmade, \
                 satin, open_zigzag, fill, contour, applique, stipple, cross, open_fill, knockdown, lattice, motif_run, \
                 motif_fill, tartan or ripple"
            ));
        }
    };
    check_shape(&kind, shape)?;
    Ok((kind, preset))
}

/// Stitch kind for a requested type name (presets baked in), checked against the shape.
pub(crate) fn new_stitch_kind(type_name: &str, shape: &Shape) -> Result<StitchKind, String> {
    stitch_kind_for(type_name, shape).map(|(k, _)| k)
}

/// Can `shape` be stitched with `kind`?
pub(crate) fn check_shape(kind: &StitchKind, shape: &Shape) -> Result<(), String> {
    let line_kind = matches!(kind, StitchKind::Run(_) | StitchKind::Satin(_) | StitchKind::MotifRun(_));
    match shape {
        Shape::Path { path } if path.is_closed() => {
            if matches!(kind, StitchKind::Manual | StitchKind::Imported) {
                Err("manual and imported stitches come from points / machine files".into())
            } else {
                Ok(())
            }
        }
        Shape::Path { .. } if line_kind => Ok(()),
        Shape::Path { .. } => Err(format!(
            "{} needs a closed shape; this object is an open line (use run, bean, a run style or satin; \
             shape_objects close_path closes it)",
            kind.name()
        )),
        Shape::Column { .. } if matches!(kind, StitchKind::Satin(_) | StitchKind::MotifFill(_)) => Ok(()),
        Shape::Column { .. } => Err(
            "this object is a satin column defined by two rails; it can only be satin (or motif_fill scaled to it)"
                .into(),
        ),
        Shape::Text(_) if matches!(kind, StitchKind::Run(_) | StitchKind::Satin(_) | StitchKind::Fill(_)) => {
            Ok(())
        }
        Shape::Text(_) => Err("text can be stitched as run, satin or fill".into()),
        Shape::Points { .. } | Shape::Stitches { .. } => {
            Err("manual and imported stitches keep their stitches; their stitch type cannot be changed (imported ones \
                 can become fills, satins and lines first: shape_objects op stitches_to_objects)"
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

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{Affine, Path};

    fn closed(stitch: StitchKind) -> Object {
        Object::new(Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 10.0) }, stitch, 0)
    }

    fn params(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn run_style_and_its_parameters_in_any_order() {
        let mut o = closed(StitchKind::Run(RunParams::default()));
        let mut notes = Vec::new();
        // "tooth_length" sorts before "style": the style still applies first.
        let d = apply_params(
            &mut o,
            &params(json!({"tooth_length": 3, "style": "blanket_stitch", "flip": true})),
            &mut notes,
        )
        .unwrap();
        let StitchKind::Run(r) = &o.stitch else { panic!() };
        assert_eq!(r.style, RunStyle::Blanket { tooth_length: 3.0, spacing: 2.5, flip: true });
        assert!(d[0].starts_with("style plain → blanket"), "{d:?}");
        let err = apply_params(&mut o, &params(json!({"stem_width": 2})), &mut notes).unwrap_err();
        assert!(err.contains("style: \"stem\""), "{err}");
        apply_params(&mut o, &params(json!({"style": "stem", "width": 9})), &mut notes).unwrap();
        let StitchKind::Run(r) = &o.stitch else { panic!() };
        assert_eq!(r.style, RunStyle::Stem { width: 4.0 });
        assert!(notes.iter().any(|n| n.contains("stem_width")), "{notes:?}");
    }

    #[test]
    fn satin_k2_parameters() {
        let mut o = closed(StitchKind::Satin(SatinParams::default()));
        let mut notes = Vec::new();
        apply_params(
            &mut o,
            &params(json!({
                "pull_comp_sides": [0.1, 0.4], "push_comp": 0.3, "corner": "miter", "layers": 2,
                "along": true, "keep_long": "yes", "rough_edge": {"amount": 2, "sides": "a"},
                "density_profile": "fade_out", "auto_spacing": false, "spacing": 2
            })),
            &mut notes,
        )
        .unwrap();
        let StitchKind::Satin(p) = &o.stitch else { panic!() };
        assert_eq!(p.pull_comp_sides, Some([0.1, 0.4]));
        assert_eq!(p.push_comp, Some(0.3));
        assert_eq!(p.corner, kasnak_core::CornerStyle::Mitre);
        assert_eq!((p.layers, p.along, p.keep_long, p.auto_spacing, p.spacing), (2, true, true, false, 2.0));
        let re = p.rough_edge.as_ref().unwrap();
        assert_eq!((re.amount, re.randomness, re.sides), (2.0, 0.7, kasnak_core::EdgeSides::A));
        assert_eq!(p.density_profile.as_ref().unwrap().stops.len(), 2);
        let d = apply_params(
            &mut o,
            &params(json!({"push_comp": "auto", "pull_comp_sides": null, "rough_edge": null})),
            &mut notes,
        )
        .unwrap();
        let StitchKind::Satin(p) = &o.stitch else { panic!() };
        assert_eq!((p.push_comp, p.pull_comp_sides, p.rough_edge.is_none()), (None, None, true));
        assert!(d.contains(&"push_comp 0.3 → automatic".to_string()), "{d:?}");
    }

    #[test]
    fn fractions_accept_percentages_and_objects_take_object_keys() {
        let mut o = closed(StitchKind::Fill(FillParams::default()));
        let mut notes = Vec::new();
        apply_params(
            &mut o,
            &params(json!({"random_offset": 30, "connector": "stop", "remove_overlaps": true, "skip_hidden_edge_run": true})),
            &mut notes,
        )
        .unwrap();
        let StitchKind::Fill(p) = &o.stitch else { panic!() };
        assert_eq!(p.random_offset, 0.3);
        assert_eq!(o.connector, Connector::Stop);
        assert_eq!(o.remove_overlaps, Some(true));
        assert_eq!(o.skip_hidden_edge_run, Some(true));
        // Angle lines are given in design mm and stored in shape coordinates.
        o.transform = Affine::translate(100.0, 0.0);
        apply_params(&mut o, &params(json!({"angle_lines": [[100, 0, 120, 10]]})), &mut notes).unwrap();
        assert_eq!(o.angle_lines, vec![[Point::new(0.0, 0.0), Point::new(20.0, 10.0)]]);
        let d = apply_params(&mut o, &params(json!({"angle_lines": []})), &mut notes).unwrap();
        assert!(o.angle_lines.is_empty() && d[0].contains("cleared"));
    }

    #[test]
    fn lock_keys_flat_and_nested() {
        let mut o = closed(StitchKind::Fill(FillParams::default()));
        let mut notes = Vec::new();
        apply_params(
            &mut o,
            &params(json!({"locks": {"style": "triangle", "count": 3}, "tie_off_style": null})),
            &mut notes,
        )
        .unwrap();
        assert_eq!(o.locks.style, kasnak_core::LockStyle::Triangle);
        assert_eq!(o.locks.count, 3);
        assert_eq!(o.locks.tie_off_style, None);
        apply_params(&mut o, &params(json!({"lock_style": "run back", "tie_off_length": 0.1})), &mut notes)
            .unwrap();
        assert_eq!(o.locks.style, kasnak_core::LockStyle::RunBack);
        assert_eq!(o.locks.tie_off_length, Some(0.3));
    }

    #[test]
    fn new_kinds_and_presets() {
        let shape = Shape::Path { path: Path::rect(0.0, 0.0, 10.0, 10.0) };
        for t in ["stipple", "cross", "open_fill", "knockdown", "blanket", "open_zigzag"] {
            assert!(stitch_kind_for(t, &shape).is_ok(), "{t}");
        }
        let (k, preset) = stitch_kind_for("knockdown", &shape).unwrap();
        assert!(matches!(k, StitchKind::OpenFill(p) if p.pattern == kasnak_core::OpenPattern::Grid));
        assert_eq!(preset["pattern"], "grid");
        let line = Shape::Path { path: Path::polyline(&[Point::new(0.0, 0.0), Point::new(5.0, 0.0)], false) };
        assert!(stitch_kind_for("stipple", &line).unwrap_err().contains("closed shape"));
        assert!(stitch_kind_for("stem", &line).is_ok());
        let mut o = closed(StitchKind::Cross(CrossParams::default()));
        let mut notes = Vec::new();
        apply_params(&mut o, &params(json!({"spacing": 3, "coverage": "60%"})), &mut notes).unwrap();
        let StitchKind::Cross(p) = &o.stitch else { panic!() };
        assert_eq!((p.cell, p.coverage), (3.0, 0.6));
        let mut o = closed(StitchKind::OpenFill(OpenFillParams::default()));
        apply_params(&mut o, &params(json!({"pattern": "concentric coil", "trapunto": true})), &mut notes)
            .unwrap();
        let StitchKind::OpenFill(p) = &o.stitch else { panic!() };
        assert_eq!(p.pattern, kasnak_core::OpenPattern::Concentric);
        assert!(p.trapunto);
    }
}
