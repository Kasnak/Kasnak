//! Kasnak assistant tools (PLAN.md §11.3): JSON-schema definitions and their execution on a
//! scratch [`Engine`].
//!
//! Every tool validates its arguments; problems are returned to the model as
//! `{"error": "..."}` results (never a panic). Successful edits go through
//! [`Engine::apply`] on the scratch copy and are recorded, so the whole turn can be replayed
//! on the user's document as one `Command::Batch`.

use crate::summary::{
    bounds_json, fmt_num, id_prefix_len, label, object_bounds, object_record, resolve_object, round1, round2,
    shape_kind, short_id, stitch_name,
};
use crate::wire::{ImageData, ToolCall, ToolOutput, ToolSpec};
use kasnak_core::{
    Affine, AppliqueParams, Baseline, Command, ContourParams, Design, FillParams, FontRef, GlyphStitch,
    Object, ObjectId, Path, Point, Rect, RunParams, SatinParams, Shape, StitchKind, TextAlign, TextSpec,
    Thread, Underlay,
};
use kasnak_engine::{Engine, RenderOptions};
use serde_json::{Map, Value, json};

/// Maximum tool calls executed per model round.
pub(crate) const MAX_CALLS_PER_ROUND: usize = 24;

// ----- parameter specifications ---------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum PKind {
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

fn number(v: &Value) -> Option<f64> {
    let x = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().trim_end_matches("mm").trim().parse::<f64>().ok(),
        _ => None,
    }?;
    x.is_finite().then_some(x)
}

fn boolean(v: &Value) -> Option<bool> {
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
fn coerce(key: &str, kind: PKind, v: &Value, notes: &mut Vec<String>) -> Result<Value, String> {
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
        Value::String(s) => format!("'{}'", crate::http::truncate(s, 30)),
        other => other.to_string(),
    }
}

/// Apply partial parameters to an object (stitch params, text params, underlay).
/// Returns human-readable "key old → new" diffs.
fn apply_params(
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
fn new_stitch_kind(type_name: &str, shape: &Shape) -> Result<StitchKind, String> {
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
fn parse_hex_color(s: &str) -> Option<kasnak_core::Rgb> {
    let h = s.trim().trim_start_matches('#');
    if (h.len() == 6 || h.len() == 3) && h.chars().all(|c| c.is_ascii_hexdigit()) {
        kasnak_core::Rgb::from_hex(h)
    } else {
        None
    }
}

// ----- tool definitions -----------------------------------------------------------------

fn ids_schema() -> Value {
    json!({"type": "array", "items": {"type": "string"},
        "description": "Object ids from the design summary or list_objects. Omit to use the current selection."})
}

fn params_schema() -> Value {
    let num = |d: &str| json!({"type": "number", "description": d});
    json!({
        "type": "object",
        "description": "Partial stitch parameters for the object's stitch type (values are clamped to safe ranges). \
            run: length, repeats. satin: spacing, pull_comp, pull_comp_percent, short_stitches, split_width, width, centre_line, angle_deg. \
            fill: angle_deg, spacing, stitch_length, stagger, pull_comp, min_segment, travel_inset. \
            contour: spacing, stitch_length, spiral, inward. applique: tack_down_width, cover_width, cover_spacing, stops. \
            text objects also: text, height_mm, letter_spacing, line_spacing, weight, align, glyph_stitch, angle_deg (glyph angle). All: underlay.",
        "properties": {
            "length": num("run stitch length mm (1.0–6.0, default 2.5)"),
            "repeats": {"type": "integer", "description": "run passes: 1 = single, 3 = bean/triple run"},
            "spacing": num("density: distance between satin stitches / fill or contour rows, mm (satin 0.25–0.8, default 0.4; fill/contour 0.25–1.0, default 0.4). Smaller = denser"),
            "pull_comp": num("pull compensation mm (0–1.0, default 0.2)"),
            "pull_comp_percent": num("satin extra pull compensation as a fraction of width (0–0.5)"),
            "short_stitches": {"type": "boolean", "description": "satin: shorten inner stitches on tight curves"},
            "split_width": num("satin wider than this (mm, 5–12, default 7) becomes split satin"),
            "width": num("satin column width for open lines and centre-line loops, mm (0.8–12, default 3)"),
            "centre_line": {"type": "boolean", "description": "satin on a closed shape: true = sew the outline as a satin border loop of `width`; false (default) = fill the shape with satin columns"},
            "angle_deg": {"type": "number", "nullable": true, "description": "degrees, 0 = horizontal, positive = clockwise. fill: row angle (default 45). satin: null = automatic (default; stitches turn with the shape), a number = fixed angle, all stitches parallel (0 = horizontal, 90 = vertical; 0–180). text: glyph stitch angle (null = automatic)"},
            "stitch_length": num("fill stitch length mm (2.0–7.0, default 3.5) / contour (1.0–6.0, default 2.5)"),
            "stagger": {"type": "integer", "description": "fill stagger pattern rows (2–5, default 4)"},
            "min_segment": num("fill: drop row segments shorter than this, mm (0.2–2.0)"),
            "travel_inset": num("fill: travel run inset from the outline, mm (0–2.0)"),
            "spiral": {"type": "boolean", "description": "contour: connect rings into one spiral"},
            "inward": {"type": "boolean", "description": "contour: sew from the outline inward"},
            "tack_down_width": num("applique tack-down width mm (0.5–4.0)"),
            "cover_width": num("applique cover satin width mm (1.0–10.0)"),
            "cover_spacing": num("applique cover satin spacing mm (0.25–0.8)"),
            "stops": {"type": "boolean", "description": "applique: machine stops for placing/trimming fabric"},
            "text": {"type": "string", "description": "text objects: the text (\\n = new line)"},
            "height_mm": num("text: capital letter height mm (2–300; below ~5 mm sews poorly)"),
            "letter_spacing": num("text: extra space between letters mm (-5–20)"),
            "line_spacing": num("text: line distance as a factor of the height (0.5–3)"),
            "weight": num("text: stroke weight, 1.0 = normal, >1 bolder (0.5–3.0)"),
            "align": {"type": "string", "enum": ["left", "center", "right"]},
            "glyph_stitch": {"type": "string", "enum": ["auto", "satin", "fill", "run"], "description": "text: how letters are stitched"},
            "underlay": {"type": "string", "enum": ["auto", "none"], "description": "underlay: auto (recommended) or none"}
        }
    })
}

fn thread_props(props: &mut Map<String, Value>) {
    props.insert(
        "palette_index".into(),
        json!({"type": "integer", "description": "Thread: index into the design palette"}),
    );
    props.insert(
        "color".into(),
        json!({"type": "string", "description": "Thread: color as #rrggbb (an existing palette entry with this color is reused, otherwise one is added)"}),
    );
}

fn obj(properties: Value, required: &[&str]) -> Value {
    let mut v = json!({"type": "object", "properties": properties});
    if !required.is_empty() {
        v["required"] = json!(required);
    }
    v
}

/// Tool definitions offered to the model. `render_preview` only when `vision` is true.
pub(crate) fn tool_specs(vision: bool) -> Vec<ToolSpec> {
    let mut tools = vec![
        ToolSpec {
            name: "list_objects",
            description: "List the design's objects in sewing order: id, name, stitch type with key parameters, thread, shape kind and bounds in mm.",
            parameters: obj(
                json!({
                    "offset": {"type": "integer", "description": "first object (0-based), default 0"},
                    "limit": {"type": "integer", "description": "maximum objects, default 100"}
                }),
                &[],
            ),
        },
        ToolSpec {
            name: "get_object",
            description: "Full details of one object: shape, all stitch parameters, underlay, thread, transform and bounds.",
            parameters: obj(json!({"id": {"type": "string", "description": "object id"}}), &["id"]),
        },
        ToolSpec {
            name: "set_stitch_type",
            description: "Change the stitch type of objects. Parameters reset to the new type's defaults unless given in params. Closed shapes: fill, satin, contour, applique, run, bean. Open lines: run, bean, satin (width param). Text: run, satin, fill.",
            parameters: obj(
                json!({
                    "ids": ids_schema(),
                    "type": {"type": "string", "enum": ["run", "bean", "satin", "fill", "contour", "applique"]},
                    "params": params_schema()
                }),
                &["type"],
            ),
        },
        ToolSpec {
            name: "set_params",
            description: "Change some parameters of objects' current stitch type (and text properties of text objects). Only the given keys change; values are clamped to safe ranges.",
            parameters: obj(json!({"ids": ids_schema(), "params": params_schema()}), &["params"]),
        },
        ToolSpec {
            name: "set_thread",
            description: "Set the thread (color) of objects: give palette_index, or color as #rrggbb (reuses a palette entry with that color or adds one, named by `name`).",
            parameters: {
                let mut p = Map::new();
                p.insert("ids".into(), ids_schema());
                thread_props(&mut p);
                p.insert("name".into(), json!({"type": "string", "description": "thread name for a new palette entry, e.g. 'Sky Blue'"}));
                obj(Value::Object(p), &[])
            },
        },
        ToolSpec {
            name: "reorder",
            description: "Change the sewing order: either `order` with ALL object ids in the new order, or `id` + `position` (1 = sewn first) to move one object.",
            parameters: obj(
                json!({
                    "order": {"type": "array", "items": {"type": "string"}, "description": "all object ids in the new sewing order"},
                    "id": {"type": "string", "description": "object to move"},
                    "position": {"type": "integer", "description": "new sewing position of `id` (1 = first)"}
                }),
                &[],
            ),
        },
        ToolSpec {
            name: "add_text",
            description: "Add a text object (lettering). Position x/y is the baseline anchor in mm (0,0 = hoop centre).",
            parameters: {
                let mut p = json!({
                    "text": {"type": "string", "description": "the text; \\n starts a new line"},
                    "height_mm": {"type": "number", "description": "capital letter height mm (default 10; at least ~5 for clean letters)"},
                    "x": {"type": "number", "description": "anchor x mm (default 0)"},
                    "y": {"type": "number", "description": "baseline y mm (default 0)"},
                    "font": {"type": "string", "description": "built-in font name (default kasnak-sans) or an installed font family"},
                    "weight": {"type": "number", "description": "1.0 = normal, >1 bolder (0.5–3.0)"},
                    "letter_spacing": {"type": "number", "description": "extra letter spacing mm"},
                    "glyph_stitch": {"type": "string", "enum": ["auto", "satin", "fill", "run"]},
                    "angle_deg": {"type": "number", "nullable": true, "description": "stitch angle of the letters in degrees (0–180, 0 = horizontal, in each letter's frame); omit or null = automatic"},
                    "align": {"type": "string", "enum": ["left", "center", "right"]},
                    "baseline": {"type": "string", "enum": ["straight", "arc", "circle"]},
                    "radius": {"type": "number", "description": "arc/circle baseline radius mm"},
                    "name": {"type": "string"}
                });
                if let Value::Object(m) = &mut p {
                    thread_props(m);
                }
                obj(p, &["text"])
            },
        },
        ToolSpec {
            name: "add_shape",
            description: "Add a shape object: rect, ellipse, polygon (regular with `sides`, or custom `points`), star, or line (open; custom `points` for a polyline). Centred at x/y (mm, 0,0 = hoop centre). Default stitch: fill for closed shapes, run for lines.",
            parameters: {
                let mut p = json!({
                    "shape": {"type": "string", "enum": ["rect", "ellipse", "polygon", "star", "line"]},
                    "width": {"type": "number", "description": "width mm (default 30)"},
                    "height": {"type": "number", "description": "height mm (default = width)"},
                    "x": {"type": "number", "description": "centre x mm (default 0)"},
                    "y": {"type": "number", "description": "centre y mm (default 0)"},
                    "rotation_deg": {"type": "number", "description": "rotation, positive = clockwise"},
                    "sides": {"type": "integer", "description": "polygon sides (3–64, default 6)"},
                    "star_points": {"type": "integer", "description": "star points (3–50, default 5)"},
                    "inner_ratio": {"type": "number", "description": "star inner/outer radius ratio (0.1–0.95, default 0.5)"},
                    "points": {"type": "array", "items": {"type": "array", "items": {"type": "number"}},
                        "description": "custom vertices [[x, y], ...] in mm (polygon: closed, line: open polyline)"},
                    "stitch": {"type": "string", "enum": ["fill", "satin", "run", "bean", "contour", "applique"]},
                    "params": params_schema(),
                    "name": {"type": "string"}
                });
                if let Value::Object(m) = &mut p {
                    thread_props(m);
                }
                obj(p, &["shape"])
            },
        },
        ToolSpec {
            name: "transform",
            description: "Move, scale, rotate or mirror objects. Scaling/rotation/mirroring is about each object's centre (pivot 'each', default) or the centre of all given objects (pivot 'group'). Rotation positive = clockwise.",
            parameters: obj(
                json!({
                    "ids": ids_schema(),
                    "dx": {"type": "number", "description": "move right mm"},
                    "dy": {"type": "number", "description": "move down mm"},
                    "scale": {"type": "number", "description": "uniform scale factor (1.2 = 20% bigger)"},
                    "scale_x": {"type": "number"},
                    "scale_y": {"type": "number"},
                    "rotate_deg": {"type": "number"},
                    "mirror": {"type": "string", "enum": ["horizontal", "vertical"]},
                    "pivot": {"type": "string", "enum": ["each", "group"]}
                }),
                &[],
            ),
        },
        ToolSpec {
            name: "delete_objects",
            description: "Delete objects. Only when the user clearly asks for it.",
            parameters: obj(json!({"ids": ids_schema()}), &[]),
        },
        ToolSpec {
            name: "auto_sequence",
            description: "Optimise the sewing order (group same colors, fewer jumps and trims, respect layering).",
            parameters: obj(json!({}), &[]),
        },
        ToolSpec {
            name: "run_validation",
            description: "Check the design for problems (hoop size, density, too small objects, too many trims...).",
            parameters: obj(json!({}), &[]),
        },
        ToolSpec {
            name: "get_stats",
            description: "Design statistics: stitch count, colors, trims, jumps, size and estimated sewing time.",
            parameters: obj(json!({}), &[]),
        },
    ];
    if vision {
        tools.push(ToolSpec {
            name: "render_preview",
            description: "Render the current design (with your changes so far) as an image to look at.",
            parameters: obj(
                json!({"size_px": {"type": "integer", "description": "image size in pixels (256–1024, default 768)"}}),
                &[],
            ),
        });
    }
    tools
}

// ----- execution ------------------------------------------------------------------------

/// Thread chosen by `palette_index` / `color`: index, optional `SetPalette`, change line.
type ThreadChoice = (usize, Option<Command>, Option<String>);

/// Successful tool result: JSON plus an optional image.
type Outcome = Result<(Value, Option<ImageData>), String>;

/// Executes tool calls on a scratch copy of the design and records the applied commands.
pub(crate) struct ToolSession {
    engine: Engine,
    commands: Vec<Command>,
    changes: Vec<String>,
    selection: Vec<ObjectId>,
    vision: bool,
}

impl ToolSession {
    pub fn new(design: &Design, selection: &[ObjectId], vision: bool) -> Self {
        let selection = selection.iter().copied().filter(|id| design.object(*id).is_some()).collect();
        ToolSession {
            engine: Engine::with_design(design.clone()),
            commands: Vec::new(),
            changes: Vec::new(),
            selection,
            vision,
        }
    }

    pub fn design(&self) -> &Design {
        self.engine.design()
    }

    #[cfg(test)]
    pub fn changes(&self) -> &[String] {
        &self.changes
    }

    /// Recorded commands and change lines.
    pub fn into_parts(self) -> (Vec<Command>, Vec<String>, Design) {
        let design = self.engine.design().clone();
        (self.commands, self.changes, design)
    }

    /// Execute one tool call; never panics (engine panics are caught and reported).
    pub fn execute(&mut self, call: &ToolCall) -> ToolOutput {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.dispatch(call)));
        let outcome = match outcome {
            Ok(o) => o,
            Err(_) => {
                // Rebuild the engine: its caches may be inconsistent after a panic.
                self.engine = Engine::with_design(self.engine.design().clone());
                Err(format!("internal error while running {}; try something else", call.name))
            }
        };
        match outcome {
            Ok((content, image)) => ToolOutput {
                call_id: call.id.clone(),
                name: call.name.clone(),
                content,
                is_error: false,
                image,
            },
            Err(e) => ToolOutput {
                call_id: call.id.clone(),
                name: call.name.clone(),
                content: json!({"error": e}),
                is_error: true,
                image: None,
            },
        }
    }

    fn dispatch(&mut self, call: &ToolCall) -> Outcome {
        let empty = Map::new();
        let args = match &call.arguments {
            Value::Object(m) => m,
            Value::Null => &empty,
            Value::String(s) => {
                return Err(format!(
                    "arguments must be a JSON object; could not parse: {}",
                    crate::http::truncate(s, 120)
                ));
            }
            _ => return Err("arguments must be a JSON object".into()),
        };
        match call.name.as_str() {
            "list_objects" => self.list_objects(args),
            "get_object" => self.get_object(args),
            "set_stitch_type" => self.set_stitch_type(args),
            "set_params" => self.set_params(args),
            "set_thread" => self.set_thread(args),
            "reorder" => self.reorder(args),
            "add_text" => self.add_text(args),
            "add_shape" => self.add_shape(args),
            "transform" => self.transform(args),
            "delete_objects" => self.delete_objects(args),
            "auto_sequence" => self.auto_sequence(),
            "run_validation" => self.run_validation(),
            "get_stats" => self.get_stats(),
            "render_preview" if self.vision => self.render_preview(args),
            other => {
                let names: Vec<&str> = tool_specs(self.vision).iter().map(|t| t.name).collect();
                Err(format!("unknown tool '{other}'. Available tools: {}", names.join(", ")))
            }
        }
    }

    // ----- helpers ----------------------------------------------------------------------

    fn id_len(&self) -> usize {
        id_prefix_len(self.design())
    }

    fn sid(&self, id: ObjectId) -> String {
        short_id(id, self.id_len())
    }

    /// Object ids from `ids` (array or single value) or `id`; default = selection.
    /// Strings are ids / id prefixes / names; numbers are sewing positions (`n`, 1 = first).
    fn ids_arg(&self, args: &Map<String, Value>) -> Result<Vec<ObjectId>, String> {
        let raw = args.get("ids").or_else(|| args.get("id")).or_else(|| args.get("object_ids"));
        let items: Vec<Value> = match raw {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) => a.clone(),
            Some(v @ (Value::String(_) | Value::Number(_))) => vec![v.clone()],
            Some(_) => return Err("ids must be a list of object ids".into()),
        };
        let objects = &self.design().objects;
        let refs: Vec<String> = items
            .iter()
            .map(|v| match v {
                Value::String(s) => Ok(s.clone()),
                Value::Number(n) => match n.as_u64().map(|n| n as usize) {
                    Some(n) if (1..=objects.len()).contains(&n) => Ok(objects[n - 1].id.to_string()),
                    _ => Err(format!("there is no object at sewing position {n}")),
                },
                _ => Err("ids must be object id strings".to_string()),
            })
            .collect::<Result<_, _>>()?;
        let use_selection = refs.is_empty()
            || refs
                .iter()
                .all(|r| matches!(r.trim().to_ascii_lowercase().as_str(), "selection" | "selected"));
        if use_selection {
            if self.selection.is_empty() {
                return Err("no object ids given and nothing is selected; pass ids from list_objects".into());
            }
            return Ok(self
                .selection
                .iter()
                .copied()
                .filter(|id| self.design().object(*id).is_some())
                .collect());
        }
        let mut out = Vec::new();
        for r in refs {
            let id = resolve_object(self.design(), &r)?;
            if !out.contains(&id) {
                out.push(id);
            }
        }
        Ok(out)
    }

    fn object(&self, id: ObjectId) -> Result<Object, String> {
        self.design().object(id).cloned().ok_or_else(|| format!("no object {}", self.sid(id)))
    }

    fn editable(&self, id: ObjectId) -> Result<Object, String> {
        let o = self.object(id)?;
        if o.locked {
            return Err(format!("{} is locked; ask the user to unlock it first", label(self.design(), &o)));
        }
        Ok(o)
    }

    /// Apply commands on the scratch engine as one step and record them.
    fn commit(&mut self, cmds: Vec<Command>, changes: Vec<String>) -> Result<(), String> {
        if cmds.is_empty() {
            return Ok(());
        }
        let step = if cmds.len() == 1 {
            cmds[0].clone()
        } else {
            Command::Batch { commands: cmds.clone(), label: String::new() }
        };
        self.engine.apply(step).map_err(|e| e.to_string())?;
        for c in cmds {
            self.record(c);
        }
        self.changes.extend(changes);
        Ok(())
    }

    fn record(&mut self, c: Command) {
        // Consecutive edits of the same object collapse into one update.
        let same_object = matches!(
            (&c, self.commands.last()),
            (Command::UpdateObject { object }, Some(Command::UpdateObject { object: prev })) if prev.id == object.id
        );
        match self.commands.last_mut() {
            Some(last) if same_object => *last = c,
            _ => self.commands.push(c),
        }
    }

    /// Thread index from `palette_index` / `color` (+ `name`); may append a palette entry
    /// (returned as a `SetPalette` command, already reflected in the returned index).
    fn thread_arg(&self, args: &Map<String, Value>) -> Result<Option<ThreadChoice>, String> {
        let palette = &self.design().palette;
        if let Some(v) = args.get("palette_index").filter(|v| !v.is_null()) {
            let i = number(v).ok_or("palette_index must be an integer")?;
            if i < 0.0 || i.fract() != 0.0 || i as usize >= palette.len() {
                return Err(format!("palette_index must be 0–{}", palette.len().saturating_sub(1)));
            }
            return Ok(Some((i as usize, None, None)));
        }
        let Some(color) = args.get("color").filter(|v| !v.is_null()) else { return Ok(None) };
        let s = color.as_str().ok_or("color must be a string like #ff0000")?;
        let rgb = match parse_hex_color(s) {
            Some(c) => c,
            None => {
                // Allow a palette thread name ("Red").
                if let Some(i) = palette.iter().position(|t| t.name.eq_ignore_ascii_case(s.trim())) {
                    return Ok(Some((i, None, None)));
                }
                return Err(format!("color must be #rrggbb (got '{}')", crate::http::truncate(s, 20)));
            }
        };
        if let Some(i) = palette.iter().position(|t| t.color == rgb) {
            return Ok(Some((i, None, None)));
        }
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .map(|n| crate::http::truncate(n.trim(), 40))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| rgb.to_hex());
        let mut new_palette = palette.clone();
        new_palette.push(Thread::new(rgb, name.clone()));
        let index = new_palette.len() - 1;
        let change = format!("Added thread {name} ({}) to the palette", rgb.to_hex());
        Ok(Some((index, Some(Command::SetPalette { palette: new_palette }), Some(change))))
    }

    fn thread_text(&self, design: &Design, index: usize) -> String {
        let t = design.palette.get(index).cloned().unwrap_or_default();
        format!("{} ({})", t.name, t.color.to_hex())
    }

    // ----- read-only tools --------------------------------------------------------------

    fn list_objects(&mut self, args: &Map<String, Value>) -> Outcome {
        let d = self.design();
        let offset = args.get("offset").and_then(number).unwrap_or(0.0).max(0.0) as usize;
        let limit = args.get("limit").and_then(number).unwrap_or(100.0).clamp(1.0, 300.0) as usize;
        let len = self.id_len();
        let objects: Vec<Value> = d
            .objects
            .iter()
            .enumerate()
            .skip(offset)
            .take(limit)
            .map(|(i, o)| object_record(d, o, i, len))
            .collect();
        let selection: Vec<String> = self.selection.iter().map(|id| short_id(*id, len)).collect();
        Ok((
            json!({"total": d.objects.len(), "offset": offset, "objects": objects, "selection": selection}),
            None,
        ))
    }

    fn get_object(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let id = *ids.first().ok_or("give an object id")?;
        let d = self.design();
        let o = self.object(id)?;
        let thread = d.thread_of(&o);
        let b = object_bounds(&o);
        let shape = match &o.shape {
            Shape::Path { path } => json!({
                "type": "path", "closed": path.is_closed(), "subpaths": path.subpaths.len(),
                "nodes": path.subpaths.iter().map(|s| s.nodes.len()).sum::<usize>(),
            }),
            Shape::Column { rungs, .. } => json!({"type": "column", "rungs": rungs.len()}),
            Shape::Points { points } => json!({"type": "points", "count": points.len()}),
            Shape::Stitches { stitches } => json!({"type": "stitches", "count": stitches.len()}),
            Shape::Text(t) => json!({"type": "text", "spec": t}),
        };
        let underlay = match &o.underlay {
            Underlay::Auto => json!("auto"),
            Underlay::None => json!("none"),
            Underlay::Manual { layers } => json!(format!("manual ({} layers)", layers.len())),
        };
        let mut v = json!({
            "id": self.sid(id),
            "name": o.name,
            "n": d.object_index(id).map(|i| i + 1),
            "stitch_type": stitch_name(&o),
            "stitch": o.stitch,
            "underlay": underlay,
            "thread": {"index": o.thread, "name": thread.name, "color": thread.color.to_hex()},
            "shape": shape,
            "bounds": bounds_json(&b),
            "visible": o.visible,
            "locked": o.locked,
        });
        if !b.is_empty() {
            v["size"] = json!([round1(b.width()), round1(b.height())]);
        }
        if !o.transform.is_identity() {
            v["transform"] = json!(o.transform.0.map(|x| (x * 1000.0).round() / 1000.0));
        }
        Ok((v, None))
    }

    fn auto_sequence(&mut self) -> Outcome {
        let before: Vec<ObjectId> = self.design().objects.iter().map(|o| o.id).collect();
        self.engine.auto_sequence().map_err(|e| format!("auto-sequence failed: {e}"))?;
        let after: Vec<ObjectId> = self.design().objects.iter().map(|o| o.id).collect();
        if before == after {
            return Ok((json!({"changed": false, "message": "the sewing order is already good"}), None));
        }
        self.record(Command::Reorder { ids: after.clone() });
        self.changes.push("Optimised the sewing order (auto-sequence)".into());
        let len = self.id_len();
        let order: Vec<String> = after.iter().map(|id| short_id(*id, len)).collect();
        Ok((json!({"changed": true, "order": order}), None))
    }

    fn run_validation(&mut self) -> Outcome {
        let warnings = self.engine.validate().map_err(|e| format!("validation failed: {e}"))?;
        let len = self.id_len();
        let list: Vec<Value> = warnings
            .iter()
            .take(50)
            .map(|w| {
                let mut v = json!({"severity": w.severity, "code": w.code, "message": w.message});
                if let Some(id) = w.object {
                    v["object"] = json!(short_id(id, len));
                }
                v
            })
            .collect();
        Ok((json!({"count": warnings.len(), "warnings": list}), None))
    }

    fn get_stats(&mut self) -> Outcome {
        let s = self.engine.stats().map_err(|e| format!("could not compute statistics: {e}"))?;
        Ok((
            json!({
                "objects": s.object_count,
                "stitches": s.stitch_count,
                "jumps": s.jump_count,
                "trims": s.trim_count,
                "color_changes": s.color_changes,
                "stops": s.stops,
                "threads": s.thread_count,
                "width_mm": round1(s.width_mm),
                "height_mm": round1(s.height_mm),
                "estimated_minutes": round1(s.estimated_seconds / 60.0),
            }),
            None,
        ))
    }

    fn render_preview(&mut self, args: &Map<String, Value>) -> Outcome {
        let size = args.get("size_px").and_then(number).unwrap_or(768.0).clamp(256.0, 1024.0) as u32;
        let options = RenderOptions { width_px: size, height_px: size, ..Default::default() };
        let png =
            self.engine.render_png(&options).map_err(|e| format!("could not render the design: {e}"))?;
        Ok((json!({"image": "attached", "size_px": size}), Some(ImageData::png(&png))))
    }

    // ----- editing tools ----------------------------------------------------------------

    fn set_stitch_type(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let type_name = args
            .get("type")
            .or_else(|| args.get("stitch"))
            .or_else(|| args.get("stitch_type"))
            .and_then(Value::as_str)
            .ok_or("type is required (run, bean, satin, fill, contour or applique)")?;
        let params = match args.get("params") {
            Some(Value::Object(m)) => Some(m.clone()),
            None | Some(Value::Null) => None,
            Some(_) => return Err("params must be an object".into()),
        };
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let mut notes = Vec::new();
        let mut unchanged = Vec::new();
        for id in &ids {
            let mut o = self.editable(*id)?;
            let lbl = label(self.design(), &o);
            let old_name = stitch_name(&o);
            let kind = new_stitch_kind(type_name, &o.shape).map_err(|e| format!("{lbl}: {e}"))?;
            let same = kind.name() == o.stitch.name()
                && match (&kind, &o.stitch) {
                    (StitchKind::Run(a), StitchKind::Run(b)) => (a.repeats >= 3) == (b.repeats >= 3),
                    _ => true,
                };
            if !same {
                if let Shape::Text(t) = &mut o.shape {
                    t.glyph_stitch = match kind {
                        StitchKind::Satin(_) => GlyphStitch::Satin,
                        StitchKind::Fill(_) => GlyphStitch::Fill,
                        _ => GlyphStitch::Run,
                    };
                }
                o.stitch = kind;
            }
            let mut diffs = Vec::new();
            if let Some(p) = &params {
                diffs = apply_params(&mut o, p, &mut notes).map_err(|e| format!("{lbl}: {e}"))?;
            }
            let new_name = stitch_name(&o);
            if same && diffs.is_empty() {
                unchanged.push(lbl);
                continue;
            }
            let mut line = if same { format!("{lbl}:") } else { format!("{lbl}: {old_name} → {new_name}") };
            if !diffs.is_empty() {
                line.push_str(&format!(" ({})", diffs.join(", ")));
            }
            changes.push(line);
            cmds.push(Command::UpdateObject { object: o });
        }
        let changed = changes.clone();
        self.commit(cmds, changes)?;
        Ok((json!({"ok": true, "changed": changed, "already": unchanged, "notes": notes}), None))
    }

    fn set_params(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        // Accept params either nested in `params` or flat next to `ids`.
        let params: Map<String, Value> = match args.get("params") {
            Some(Value::Object(m)) => m.clone(),
            Some(Value::String(s)) => match serde_json::from_str::<Value>(s) {
                Ok(Value::Object(m)) => m,
                _ => return Err("params must be an object".into()),
            },
            Some(Value::Null) | None => args
                .iter()
                .filter(|(k, _)| !matches!(k.as_str(), "ids" | "id" | "object_ids" | "params"))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            Some(_) => return Err("params must be an object".into()),
        };
        if params.is_empty() {
            return Err("give at least one parameter in params".into());
        }
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let mut notes = Vec::new();
        for id in &ids {
            let mut o = self.editable(*id)?;
            let lbl = label(self.design(), &o);
            let diffs = apply_params(&mut o, &params, &mut notes).map_err(|e| format!("{lbl}: {e}"))?;
            if diffs.is_empty() {
                continue;
            }
            changes.push(format!("{lbl}: {} {}", stitch_name(&o), diffs.join(", ")));
            cmds.push(Command::UpdateObject { object: o });
        }
        let changed = changes.clone();
        self.commit(cmds, changes)?;
        if changed.is_empty() {
            return Ok((
                json!({"ok": true, "changed": [], "message": "values were already set", "notes": notes}),
                None,
            ));
        }
        Ok((json!({"ok": true, "changed": changed, "notes": notes}), None))
    }

    fn set_thread(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let (index, palette_cmd, palette_change) =
            self.thread_arg(args)?.ok_or("give palette_index or color (#rrggbb)")?;
        let mut preview = self.design().clone();
        if let Some(Command::SetPalette { palette }) = &palette_cmd {
            preview.palette = palette.clone();
        }
        let mut cmds: Vec<Command> = palette_cmd.into_iter().collect();
        let mut changes: Vec<String> = palette_change.into_iter().collect();
        let mut changed_objects = 0;
        for id in &ids {
            let mut o = self.editable(*id)?;
            if o.thread == index {
                continue;
            }
            let lbl = label(self.design(), &o);
            let old = self.thread_text(&preview, o.thread);
            o.thread = index;
            changes.push(format!("{lbl}: thread {old} → {}", self.thread_text(&preview, index)));
            cmds.push(Command::UpdateObject { object: o });
            changed_objects += 1;
        }
        if changed_objects == 0 {
            return Ok((json!({"ok": true, "message": "the objects already use this thread"}), None));
        }
        let changed = changes.clone();
        self.commit(cmds, changes)?;
        Ok((json!({"ok": true, "palette_index": index, "changed": changed}), None))
    }

    fn reorder(&mut self, args: &Map<String, Value>) -> Outcome {
        let d = self.design();
        let current: Vec<ObjectId> = d.objects.iter().map(|o| o.id).collect();
        let new_order: Vec<ObjectId> = if let Some(order) = args.get("order").filter(|v| !v.is_null()) {
            let list = order.as_array().ok_or("order must be a list of object ids")?;
            let mut ids = Vec::new();
            for v in list {
                let s = v.as_str().ok_or("order must contain object ids")?;
                let id = resolve_object(d, s)?;
                if ids.contains(&id) {
                    return Err(format!("{s} appears twice in order"));
                }
                ids.push(id);
            }
            if ids.len() != current.len() {
                return Err(format!(
                    "order must list all {} objects (got {}); to move one object use id + position",
                    current.len(),
                    ids.len()
                ));
            }
            ids
        } else {
            let s = args.get("id").and_then(Value::as_str).ok_or("give order, or id + position")?;
            let id = resolve_object(d, s)?;
            let pos = args.get("position").and_then(number).ok_or("position is required (1 = sewn first)")?;
            let mut ids = current.clone();
            ids.retain(|x| *x != id);
            let index = (pos.round() as i64 - 1).clamp(0, ids.len() as i64) as usize;
            ids.insert(index, id);
            ids
        };
        if new_order == current {
            return Ok((json!({"ok": true, "message": "the order did not change"}), None));
        }
        let len = self.id_len();
        let moved: Vec<String> = new_order
            .iter()
            .enumerate()
            .filter(|(i, id)| current.get(*i) != Some(*id))
            .filter_map(|(i, id)| d.object(*id).map(|o| format!("{} → {}", label(d, o), i + 1)))
            .take(6)
            .collect();
        let change = format!("Sewing order changed: {}", moved.join(", "));
        let order: Vec<String> = new_order.iter().map(|id| short_id(*id, len)).collect();
        self.commit(vec![Command::Reorder { ids: new_order }], vec![change])?;
        Ok((json!({"ok": true, "order": order}), None))
    }

    fn delete_objects(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let mut changes = Vec::new();
        for id in &ids {
            let o = self.editable(*id)?;
            changes.push(format!("Deleted {}", label(self.design(), &o)));
        }
        self.selection.retain(|s| !ids.contains(s));
        let count = ids.len();
        self.commit(vec![Command::RemoveObjects { ids }], changes)?;
        Ok((json!({"ok": true, "deleted": count}), None))
    }

    fn transform(&mut self, args: &Map<String, Value>) -> Outcome {
        let ids = self.ids_arg(args)?;
        let get = |k: &str| -> Result<Option<f64>, String> {
            match args.get(k) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => number(v).map(Some).ok_or_else(|| format!("{k} must be a number")),
            }
        };
        let dx = get("dx")?.unwrap_or(0.0);
        let dy = get("dy")?.unwrap_or(0.0);
        let s = get("scale")?;
        let mut sx = get("scale_x")?.or(s).unwrap_or(1.0);
        let mut sy = get("scale_y")?.or(s).unwrap_or(1.0);
        let rot = get("rotate_deg")?.unwrap_or(0.0);
        for (name, v) in [("scale_x", sx), ("scale_y", sy)] {
            if !(0.05..=20.0).contains(&v) {
                return Err(format!("{name} must be between 0.05 and 20"));
            }
        }
        if dx.abs() > 2000.0 || dy.abs() > 2000.0 {
            return Err("moves are limited to ±2000 mm".into());
        }
        let mut mirror_text = None;
        match args.get("mirror").and_then(Value::as_str).map(|m| m.trim().to_ascii_lowercase()) {
            None => {}
            Some(m) if m == "horizontal" || m == "x" => {
                sx = -sx;
                mirror_text = Some("mirrored horizontally");
            }
            Some(m) if m == "vertical" || m == "y" => {
                sy = -sy;
                mirror_text = Some("mirrored vertically");
            }
            Some(m) => return Err(format!("mirror must be horizontal or vertical (got {m})")),
        }
        let group = matches!(args.get("pivot").and_then(Value::as_str), Some("group" | "selection"));
        let is_noop = dx == 0.0 && dy == 0.0 && sx == 1.0 && sy == 1.0 && rot.rem_euclid(360.0) == 0.0;
        if is_noop {
            return Err("nothing to do: give dx/dy, scale, rotate_deg or mirror".into());
        }
        let objects: Vec<Object> = ids.iter().map(|id| self.editable(*id)).collect::<Result<_, _>>()?;
        let group_center = objects.iter().fold(Rect::EMPTY, |r, o| r.union(&object_bounds(o))).center();
        let mut what = Vec::new();
        if dx != 0.0 || dy != 0.0 {
            what.push(format!("moved by ({}, {}) mm", fmt_num(dx), fmt_num(dy)));
        }
        if sx.abs() != 1.0 || sy.abs() != 1.0 {
            if (sx.abs() - sy.abs()).abs() < 1e-9 {
                what.push(format!("scaled to {}%", fmt_num(sx.abs() * 100.0)));
            } else {
                what.push(format!(
                    "scaled to {}% × {}%",
                    fmt_num(sx.abs() * 100.0),
                    fmt_num(sy.abs() * 100.0)
                ));
            }
        }
        if rot.rem_euclid(360.0) != 0.0 {
            what.push(format!("rotated {}°", fmt_num(rot)));
        }
        if let Some(m) = mirror_text {
            what.push(m.to_string());
        }
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        for mut o in objects {
            let b = object_bounds(&o);
            if b.is_empty() && !group {
                return Err(format!("{} has no geometry to transform", label(self.design(), &o)));
            }
            let c = if group { group_center } else { b.center() };
            let t = Affine::translate(-c.x, -c.y)
                .then(&Affine::scale(sx, sy))
                .then(&Affine::rotate(rot.to_radians()))
                .then(&Affine::translate(c.x + dx, c.y + dy));
            o.transform = o.transform.then(&t);
            if o.transform.0.iter().any(|x| !x.is_finite()) || o.transform.determinant().abs() < 1e-9 {
                return Err("the transform would make the object degenerate".into());
            }
            if let Some(p) = o.entry.as_mut() {
                *p = t.apply(*p);
            }
            if let Some(p) = o.exit.as_mut() {
                *p = t.apply(*p);
            }
            changes.push(format!("{}: {}", label(self.design(), &o), what.join(", ")));
            cmds.push(Command::UpdateObject { object: o });
        }
        let changed = changes.clone();
        self.commit(cmds, changes)?;
        Ok((json!({"ok": true, "changed": changed}), None))
    }

    fn add_text(&mut self, args: &Map<String, Value>) -> Outcome {
        let mut notes = Vec::new();
        let text = args.get("text").ok_or("text is required")?;
        let text =
            coerce("text", PKind::Str(500), text, &mut notes)?.as_str().unwrap_or_default().to_string();
        let f = |k: &str, kind: PKind, default: f64, notes: &mut Vec<String>| -> Result<f64, String> {
            match args.get(k) {
                None | Some(Value::Null) => Ok(default),
                Some(v) => Ok(coerce(k, kind, v, notes)?.as_f64().unwrap_or(default)),
            }
        };
        let height = f("height_mm", PKind::F(2.0, 300.0), 10.0, &mut notes)?;
        let weight = f("weight", PKind::F(0.5, 3.0), 1.0, &mut notes)?;
        let letter_spacing = f("letter_spacing", PKind::F(-5.0, 20.0), 0.0, &mut notes)?;
        let x = f("x", PKind::F(-2000.0, 2000.0), 0.0, &mut notes)?;
        let y = f("y", PKind::F(-2000.0, 2000.0), 0.0, &mut notes)?;
        let glyph = match args.get("glyph_stitch").or_else(|| args.get("stitch")).filter(|v| !v.is_null()) {
            None => GlyphStitch::Auto,
            Some(v) => {
                match coerce("glyph_stitch", PKind::Enum(&["auto", "satin", "fill", "run"]), v, &mut notes)?
                    .as_str()
                {
                    Some("satin") => GlyphStitch::Satin,
                    Some("fill") => GlyphStitch::Fill,
                    Some("run") => GlyphStitch::Run,
                    _ => GlyphStitch::Auto,
                }
            }
        };
        let align = match args.get("align").and_then(Value::as_str).map(|s| s.to_ascii_lowercase()) {
            Some(a) if a == "left" => TextAlign::Left,
            Some(a) if a == "right" => TextAlign::Right,
            _ => TextAlign::Center,
        };
        let radius = f("radius", PKind::F(5.0, 1000.0), (height * 4.0).max(30.0), &mut notes)?;
        let baseline = match args.get("baseline").and_then(Value::as_str).map(|s| s.to_ascii_lowercase()) {
            Some(b) if b == "arc" => Baseline::Arc { radius, clockwise: true },
            Some(b) if b == "circle" => Baseline::Circle { radius },
            _ => Baseline::Straight,
        };
        let font = match args.get("font").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            None => FontRef::default(),
            Some(name) => {
                let fonts = Engine::fonts();
                if let Some(b) = fonts.builtin.iter().find(|b| b.eq_ignore_ascii_case(name)) {
                    FontRef::Builtin { name: b.clone() }
                } else if let Some(s) = fonts.system.iter().find(|s| s.eq_ignore_ascii_case(name)) {
                    FontRef::System { family: s.clone(), bold: false, italic: false }
                } else {
                    return Err(format!(
                        "unknown font '{name}'. Built-in fonts: {}",
                        fonts.builtin.join(", ")
                    ));
                }
            }
        };
        let angle_deg = match args.get("angle_deg").or_else(|| args.get("angle")) {
            None => None,
            Some(v) => coerce("angle_deg", PKind::OptAngle180, v, &mut notes)?.as_f64(),
        };
        let thread = self.thread_arg(args)?;
        let spec = TextSpec {
            text: text.clone(),
            font,
            height_mm: height,
            letter_spacing,
            baseline,
            align,
            glyph_stitch: glyph,
            weight,
            angle_deg,
            ..Default::default()
        };
        let stitch = match glyph {
            GlyphStitch::Fill => StitchKind::Fill(FillParams::default()),
            GlyphStitch::Run => StitchKind::Run(RunParams::default()),
            _ => StitchKind::Satin(SatinParams::default()),
        };
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let thread_index = match thread {
            Some((i, cmd, change)) => {
                cmds.extend(cmd);
                changes.extend(change);
                i
            }
            None => {
                self.selection.first().and_then(|id| self.design().object(*id)).map(|o| o.thread).unwrap_or(0)
            }
        };
        let mut o = Object::new(Shape::Text(spec), stitch, thread_index);
        o.transform = Affine::translate(x, y);
        o.name = args
            .get("name")
            .and_then(Value::as_str)
            .map(|n| crate::http::truncate(n.trim(), 60))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("Text {}", crate::http::truncate(&text.replace('\n', " "), 24)));
        let id = o.id;
        changes.push(format!(
            "Added text '{}' ({} mm high{}) at ({}, {})",
            crate::http::truncate(&text.replace('\n', " "), 40),
            fmt_num(height),
            angle_deg.map(|a| format!(", stitch angle {}°", fmt_num(a))).unwrap_or_default(),
            fmt_num(x),
            fmt_num(y)
        ));
        cmds.push(Command::AddObject { object: o, index: None });
        self.commit(cmds, changes)?;
        Ok((json!({"ok": true, "id": self.sid(id), "notes": notes}), None))
    }

    fn add_shape(&mut self, args: &Map<String, Value>) -> Outcome {
        let mut notes = Vec::new();
        let shape_name = args
            .get("shape")
            .or_else(|| args.get("type"))
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .ok_or("shape is required: rect, ellipse, polygon, star or line")?;
        let f = |k: &str, kind: PKind, default: f64, notes: &mut Vec<String>| -> Result<f64, String> {
            match args.get(k) {
                None | Some(Value::Null) => Ok(default),
                Some(v) => Ok(coerce(k, kind, v, notes)?.as_f64().unwrap_or(default)),
            }
        };
        let w = f("width", PKind::F(0.5, 1000.0), 30.0, &mut notes)?;
        let h = f("height", PKind::F(0.5, 1000.0), w, &mut notes)?;
        let cx = f("x", PKind::F(-2000.0, 2000.0), 0.0, &mut notes)?;
        let cy = f("y", PKind::F(-2000.0, 2000.0), 0.0, &mut notes)?;
        let rot = f("rotation_deg", PKind::F(-3600.0, 3600.0), 0.0, &mut notes)?;
        let custom: Option<Vec<Point>> = match args.get("points").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => {
                let list = v.as_array().ok_or("points must be a list of [x, y] pairs")?;
                let mut pts = Vec::with_capacity(list.len());
                for p in list.iter().take(2000) {
                    let (x, y) = match p {
                        Value::Array(a) if a.len() == 2 => {
                            (a.first().and_then(number), a.get(1).and_then(number))
                        }
                        Value::Object(o) => (o.get("x").and_then(number), o.get("y").and_then(number)),
                        _ => (None, None),
                    };
                    match (x, y) {
                        (Some(x), Some(y)) if x.abs() <= 2000.0 && y.abs() <= 2000.0 => {
                            pts.push(Point::new(x, y))
                        }
                        _ => return Err("each point must be [x, y] in mm (within ±2000)".into()),
                    }
                }
                Some(pts)
            }
        };
        let regular = |n: usize, start: f64| -> Vec<Point> {
            (0..n)
                .map(|i| {
                    let a = start + i as f64 * std::f64::consts::TAU / n as f64;
                    Point::new(cx + w / 2.0 * a.cos(), cy + h / 2.0 * a.sin())
                })
                .collect()
        };
        let top = -std::f64::consts::FRAC_PI_2;
        let (path, closed, default_name) = match shape_name.as_str() {
            "rect" | "rectangle" | "square" => {
                (Path::rect(cx - w / 2.0, cy - h / 2.0, w, h), true, "Rectangle")
            }
            "ellipse" | "circle" | "oval" => (Path::ellipse(cx, cy, w / 2.0, h / 2.0), true, "Ellipse"),
            "polygon" => match custom {
                Some(pts) if pts.len() >= 3 => (Path::polyline(&pts, true), true, "Polygon"),
                Some(_) => return Err("a polygon needs at least 3 points".into()),
                None => {
                    let n = f("sides", PKind::I(3, 64), 6.0, &mut notes)? as usize;
                    (Path::polyline(&regular(n, top), true), true, "Polygon")
                }
            },
            "star" => {
                let n = f("star_points", PKind::I(3, 50), 5.0, &mut notes)? as usize;
                let ratio = f("inner_ratio", PKind::F(0.1, 0.95), 0.5, &mut notes)?;
                let pts: Vec<Point> = (0..2 * n)
                    .map(|i| {
                        let a = top + i as f64 * std::f64::consts::PI / n as f64;
                        let r = if i % 2 == 0 { 1.0 } else { ratio };
                        Point::new(cx + w / 2.0 * r * a.cos(), cy + h / 2.0 * r * a.sin())
                    })
                    .collect();
                (Path::polyline(&pts, true), true, "Star")
            }
            "line" | "polyline" => match custom {
                Some(pts) if pts.len() >= 2 => (Path::polyline(&pts, false), false, "Line"),
                Some(_) => return Err("a line needs at least 2 points".into()),
                None => (
                    Path::polyline(&[Point::new(cx - w / 2.0, cy), Point::new(cx + w / 2.0, cy)], false),
                    false,
                    "Line",
                ),
            },
            other => {
                return Err(format!("unknown shape '{other}'. Use rect, ellipse, polygon, star or line"));
            }
        };
        let path = if rot != 0.0 {
            path.transform(&Affine::rotate_about(rot.to_radians(), Point::new(cx, cy)))
        } else {
            path
        };
        let shape = Shape::Path { path };
        let stitch_name_arg =
            args.get("stitch").and_then(Value::as_str).unwrap_or(if closed { "fill" } else { "run" });
        let stitch = new_stitch_kind(stitch_name_arg, &shape)?;
        let thread = self.thread_arg(args)?;
        let mut cmds = Vec::new();
        let mut changes = Vec::new();
        let thread_index = match thread {
            Some((i, cmd, change)) => {
                cmds.extend(cmd);
                changes.extend(change);
                i
            }
            None => 0,
        };
        let mut o = Object::new(shape, stitch, thread_index);
        if let Some(p) = args.get("params") {
            let p = p.as_object().ok_or("params must be an object")?;
            apply_params(&mut o, p, &mut notes)?;
        }
        o.name = args
            .get("name")
            .and_then(Value::as_str)
            .map(|n| crate::http::truncate(n.trim(), 60))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| default_name.to_string());
        let id = o.id;
        let b = object_bounds(&o);
        changes.push(format!(
            "Added {} '{}' ({} × {} mm, {}) at ({}, {})",
            default_name.to_ascii_lowercase(),
            o.name,
            fmt_num(b.width()),
            fmt_num(b.height()),
            stitch_name(&o),
            fmt_num(cx),
            fmt_num(cy)
        ));
        cmds.push(Command::AddObject { object: o, index: None });
        self.commit(cmds, changes)?;
        Ok((json!({"ok": true, "id": self.sid(id), "notes": notes}), None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::FillParams;

    fn design() -> (Design, ObjectId, ObjectId) {
        let mut d = Design::new();
        let leaf = Object::new(
            Shape::Path { path: Path::rect(-10.0, -5.0, 20.0, 10.0) },
            StitchKind::Fill(FillParams::default()),
            4,
        )
        .with_name("Leaf 1");
        let line = Object::new(
            Shape::Path { path: Path::polyline(&[Point::new(0.0, 0.0), Point::new(20.0, 0.0)], false) },
            StitchKind::Run(RunParams::default()),
            0,
        )
        .with_name("Stem");
        let (a, b) = (leaf.id, line.id);
        d.objects.push(leaf);
        d.objects.push(line);
        (d, a, b)
    }

    fn call(name: &str, args: Value) -> ToolCall {
        ToolCall { id: Some("c".into()), name: name.into(), arguments: args }
    }

    #[test]
    fn set_stitch_type_on_selection() {
        let (d, leaf, _) = design();
        let mut s = ToolSession::new(&d, &[leaf], false);
        let out = s.execute(&call("set_stitch_type", json!({"type": "satin"})));
        assert!(!out.is_error, "{:?}", out.content);
        assert!(matches!(s.design().object(leaf).unwrap().stitch, StitchKind::Satin(_)));
        assert_eq!(s.changes(), ["'Leaf 1': fill → satin"]);
    }

    #[test]
    fn invalid_calls_return_errors() {
        let (d, leaf, stem) = design();
        let mut s = ToolSession::new(&d, &[], false);
        let cases = [
            call("set_stitch_type", json!({"type": "satin"})),
            call("set_stitch_type", json!({"ids": [stem.to_string()], "type": "fill"})),
            call("set_stitch_type", json!({"ids": ["nope"], "type": "satin"})),
            call("set_params", json!({"ids": [leaf.to_string()], "params": {"bogus": 1}})),
            call("set_params", json!({"ids": [leaf.to_string()], "params": {"spacing": "dense"}})),
            call("set_thread", json!({"ids": [leaf.to_string()], "palette_index": 99})),
            call("set_thread", json!({"ids": [leaf.to_string()], "color": "rød"})),
            call("reorder", json!({"order": [leaf.to_string()]})),
            call("transform", json!({"ids": [leaf.to_string()], "scale": 0})),
            call("add_shape", json!({"shape": "blob"})),
            call("add_shape", json!({"shape": "line", "stitch": "fill"})),
            call("add_text", json!({"text": ""})),
            call("render_preview", json!({})),
            call("no_such_tool", json!({})),
            ToolCall { id: None, name: "set_params".into(), arguments: Value::String("{oops".into()) },
        ];
        for c in &cases {
            let out = s.execute(c);
            assert!(out.is_error, "{} {:?} should fail", c.name, c.arguments);
            assert!(out.content["error"].as_str().is_some_and(|e| !e.is_empty()));
        }
        assert_eq!(s.design(), &d, "failed calls must not change the design");
        assert!(s.changes().is_empty());
    }

    #[test]
    fn engine_backed_tools_answer_without_panicking() {
        let (d, leaf, _) = design();
        let mut s = ToolSession::new(&d, &[leaf], true);
        for name in ["get_stats", "run_validation", "auto_sequence", "render_preview"] {
            let out = s.execute(&call(name, json!({})));
            assert!(out.content.is_object(), "{name}: {:?}", out.content);
            if out.is_error {
                assert!(out.content["error"].is_string(), "{name}");
            } else if name == "render_preview" {
                assert!(out.image.as_ref().is_some_and(|i| !i.base64.is_empty()));
            }
        }
        let (commands, _, final_design) = s.into_parts();
        let mut replay = d.clone();
        kasnak_engine::apply_command(&mut replay, Command::Batch { commands, label: String::new() }).unwrap();
        assert_eq!(replay, final_design);
    }

    #[test]
    fn satin_angle_fixed_and_automatic() {
        let mut d = Design::new();
        let border = Object::new(
            Shape::Path { path: Path::rect(-20.0, -3.0, 40.0, 6.0) },
            StitchKind::Satin(SatinParams::default()),
            0,
        )
        .with_name("Border");
        let id = border.id;
        d.objects.push(border);
        let mut s = ToolSession::new(&d, &[id], false);
        let angle = |s: &ToolSession| match &s.design().object(id).unwrap().stitch {
            StitchKind::Satin(p) => p.angle_deg,
            other => panic!("{other:?}"),
        };
        let out = s.execute(&call("set_params", json!({"params": {"angle_deg": 210}})));
        assert!(!out.is_error, "{:?}", out.content);
        assert_eq!(angle(&s), Some(30.0), "normalised to [0, 180)");
        assert_eq!(s.changes(), ["'Border': satin angle_deg automatic → 30°"]);
        s.execute(&call("set_params", json!({"params": {"satin_angle": 179.97}})));
        assert_eq!(angle(&s), Some(0.0));
        let out = s.execute(&call("set_params", json!({"params": {"angle_deg": null}})));
        assert!(!out.is_error, "{:?}", out.content);
        assert_eq!(angle(&s), None);
        assert_eq!(s.changes().last().unwrap(), "'Border': satin angle_deg 0° → automatic");
        let out = s.execute(&call("set_params", json!({"params": {"angle": "auto"}})));
        assert_eq!(out.content["changed"], json!([]), "already automatic");
        let out = s.execute(&call("set_params", json!({"params": {"angle_deg": "steep"}})));
        assert!(out.is_error);
        let out = s.execute(&call("set_params", json!({"params": {"centre_line": true, "width": 2.5}})));
        assert!(!out.is_error, "{:?}", out.content);
        let StitchKind::Satin(p) = &s.design().object(id).unwrap().stitch else { panic!() };
        assert!(p.centre_line && p.width == 2.5);
        // Fill angles keep the full circle; satin via set_stitch_type takes a fixed angle too.
        let (d2, leaf, _) = design();
        let mut s2 = ToolSession::new(&d2, &[leaf], false);
        let out = s2.execute(&call("set_stitch_type", json!({"type": "satin", "params": {"angle_deg": 90}})));
        assert!(!out.is_error, "{:?}", out.content);
        let StitchKind::Satin(p) = &s2.design().object(leaf).unwrap().stitch else { panic!() };
        assert_eq!(p.angle_deg, Some(90.0));
        assert!(s2.changes()[0].contains("fill → satin (angle_deg automatic → 90°)"), "{:?}", s2.changes());
    }

    #[test]
    fn text_glyph_angle() {
        let d = Design::new();
        let mut s = ToolSession::new(&d, &[], false);
        let out =
            s.execute(&call("add_text", json!({"text": "Ali", "angle_deg": 100, "glyph_stitch": "satin"})));
        assert!(!out.is_error, "{:?}", out.content);
        assert!(s.changes()[0].contains("stitch angle 100°"), "{:?}", s.changes());
        let id = out.content["id"].as_str().unwrap().to_string();
        let text_angle = |s: &ToolSession| {
            let o = s.design().object(resolve_object(s.design(), &id).unwrap()).unwrap();
            let Shape::Text(t) = &o.shape else { panic!() };
            let StitchKind::Satin(p) = &o.stitch else { panic!() };
            assert_eq!(p.angle_deg, None, "text angle lives in the TextSpec");
            t.angle_deg
        };
        assert_eq!(text_angle(&s), Some(100.0));
        let out = s.execute(&call("set_params", json!({"ids": [id.clone()], "params": {"angle_deg": null}})));
        assert!(!out.is_error, "{:?}", out.content);
        assert_eq!(text_angle(&s), None);
        assert!(s.changes().last().unwrap().contains("angle_deg 100° → automatic"));
    }

    #[test]
    fn sewing_positions_and_flat_params() {
        let (d, leaf, _) = design();
        let mut s = ToolSession::new(&d, &[], false);
        let out = s.execute(&call("set_params", json!({"ids": [1], "spacing": 0.5, "params": null})));
        assert!(!out.is_error, "{:?}", out.content);
        let StitchKind::Fill(p) = &s.design().object(leaf).unwrap().stitch else { panic!() };
        assert_eq!(p.spacing, 0.5);
        let out = s.execute(&call("set_params", json!({"ids": [9], "params": {"spacing": 0.5}})));
        assert!(out.is_error);
    }

    #[test]
    fn params_are_clamped_and_aliased() {
        let (d, leaf, _) = design();
        let mut s = ToolSession::new(&d, &[leaf], false);
        let out =
            s.execute(&call("set_params", json!({"params": {"density": 0.1, "angle": -30, "length": "4"}})));
        assert!(!out.is_error, "{:?}", out.content);
        let StitchKind::Fill(p) = &s.design().object(leaf).unwrap().stitch else { panic!() };
        assert_eq!(p.spacing, 0.25);
        assert_eq!(p.angle_deg, 330.0);
        assert_eq!(p.stitch_length, 4.0);
        assert!(out.content["notes"][0].as_str().unwrap().contains("spacing"));
    }

    #[test]
    fn thread_reuse_and_add() {
        let (d, leaf, stem) = design();
        let mut s = ToolSession::new(&d, &[], false);
        let red = d.palette[2].color.to_hex();
        let out = s.execute(&call("set_thread", json!({"ids": [leaf.to_string()], "color": red})));
        assert!(!out.is_error);
        assert_eq!(s.design().object(leaf).unwrap().thread, 2);
        assert_eq!(s.design().palette.len(), d.palette.len());
        let out = s.execute(&call(
            "set_thread",
            json!({"ids": [stem.to_string()], "color": "#123456", "name": "Navy"}),
        ));
        assert!(!out.is_error);
        assert_eq!(s.design().palette.len(), d.palette.len() + 1);
        assert_eq!(s.design().palette.last().unwrap().name, "Navy");
        assert_eq!(s.design().object(stem).unwrap().thread, d.palette.len());
    }

    #[test]
    fn shapes_text_transform_reorder_delete_and_replay() {
        let (d, leaf, stem) = design();
        let mut s = ToolSession::new(&d, &[], false);
        let ok = |s: &mut ToolSession, c: ToolCall| {
            let out = s.execute(&c);
            assert!(!out.is_error, "{} {:?}", c.name, out.content);
            out
        };
        for shape in ["rect", "ellipse", "polygon", "star", "line"] {
            ok(&mut s, call("add_shape", json!({"shape": shape, "width": 20, "x": 5, "y": -5})));
        }
        ok(
            &mut s,
            call(
                "add_shape",
                json!({"shape": "line", "points": [[0,0],[10,5],[20,0]], "stitch": "satin", "params": {"width": 2}}),
            ),
        );
        ok(
            &mut s,
            call("add_text", json!({"text": "Hi", "height_mm": 12, "color": "#00ff00", "baseline": "arc"})),
        );
        ok(&mut s, call("transform", json!({"ids": [leaf.to_string()], "dx": 5, "rotate_deg": 90})));
        let b = object_bounds(s.design().object(leaf).unwrap());
        assert!((b.width() - 10.0).abs() < 1e-6 && (b.height() - 20.0).abs() < 1e-6, "{b:?}");
        assert!((b.center().x - 5.0).abs() < 1e-6);
        ok(&mut s, call("reorder", json!({"id": stem.to_string(), "position": 1})));
        assert_eq!(s.design().objects[0].id, stem);
        ok(&mut s, call("delete_objects", json!({"ids": ["Leaf 1"]})));
        assert!(s.design().object(leaf).is_none());
        ok(&mut s, call("list_objects", json!({})));
        ok(&mut s, call("get_object", json!({"id": "Stem"})));

        let (commands, changes, final_design) = s.into_parts();
        assert!(changes.len() >= 9, "{changes:?}");
        let mut replay = d.clone();
        kasnak_engine::apply_command(&mut replay, Command::Batch { commands, label: "x".into() }).unwrap();
        assert_eq!(replay, final_design);
    }

    #[test]
    fn text_objects_and_locked_objects() {
        let (mut d, leaf, _) = design();
        d.objects[0].locked = true;
        let mut s = ToolSession::new(&d, &[leaf], false);
        let out = s.execute(&call("set_stitch_type", json!({"type": "satin"})));
        assert!(out.is_error && out.content["error"].as_str().unwrap().contains("locked"));
        let out = s.execute(&call("add_text", json!({"text": "Ali", "weight": 1.0})));
        let id = out.content["id"].as_str().unwrap().to_string();
        let out = s.execute(&call(
            "set_params",
            json!({"ids": [id.clone()], "params": {"weight": 1.6, "glyph_stitch": "fill"}}),
        ));
        assert!(!out.is_error, "{:?}", out.content);
        let obj = s.design().object(resolve_object(s.design(), &id).unwrap()).unwrap().clone();
        let Shape::Text(t) = &obj.shape else { panic!() };
        assert_eq!(t.weight, 1.6);
        assert_eq!(t.glyph_stitch, GlyphStitch::Fill);
        assert!(matches!(obj.stitch, StitchKind::Fill(_)));
    }

    #[test]
    fn tool_specs_are_valid_schemas() {
        let tools = tool_specs(true);
        assert!(tools.iter().any(|t| t.name == "render_preview"));
        assert!(!tool_specs(false).iter().any(|t| t.name == "render_preview"));
        for t in &tools {
            assert_eq!(t.parameters["type"], "object", "{}", t.name);
            assert!(t.parameters["properties"].is_object(), "{}", t.name);
            if let Some(req) = t.parameters.get("required") {
                for r in req.as_array().unwrap() {
                    assert!(t.parameters["properties"].get(r.as_str().unwrap()).is_some(), "{}", t.name);
                }
            }
        }
    }
}
