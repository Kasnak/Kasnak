//! Waves K4 / K5 parameters (D-54…D-61) for `set_params` / `set_stitch_type` / `add_shape`:
//! - text effects (LT-10 … LT-22): `vertical`, `letter_order`, `placeholder`,
//!   `alternate_threads`, `border`, `shadow`, `glyph_overrides`;
//! - object keys: `guide` (OS-13), `envelope` (LT-11, AR-21; presets as in the app's
//!   `lettering/envelope.ts`), `pins` (SM-03);
//! - fill options (FS-05 … FS-09): `radial_centre`, `guide_curves`, `texture`, `stamps`,
//!   `split_lines` — given in design mm, stored in shape coordinates like the app;
//! - appliqué `fabric` (AP-07).
//!
//! References that need the design (palette indices, motif and pattern ids) are checked after
//! the change by [`resolve_refs`].

use crate::params::{PKind, boolean, coerce, number, parse_hex_color, point_arg};
use crate::summary::truncate;
use kasnak_core::{Design, Envelope, Object, Path, Point, Shape, StitchKind};
use serde_json::{Map, Value, json};

/// Text keys of wave K4.
pub(crate) const TEXT_K4_KEYS: &[&str] =
    &["vertical", "letter_order", "placeholder", "alternate_threads", "border", "shadow", "glyph_overrides"];
/// Object keys of waves K4 / K5.
pub(crate) const OBJECT_K45_KEYS: &[&str] = &["guide", "envelope", "pins"];
/// Fill keys of wave K5.
pub(crate) const FILL_K5_KEYS: &[&str] =
    &["radial_centre", "guide_curves", "texture", "stamps", "split_lines"];
/// Letter orders (`LetterOrder`).
pub(crate) const LETTER_ORDERS: &[&str] = &["auto", "left_to_right", "centre_out"];
/// Machine functions of pins (`PinKind`).
pub(crate) const PIN_KINDS: &[&str] = &["trim", "stop", "tie_off"];

/// Most pins / guide curves / stamps / split lines / overrides accepted per object.
const MAX_ITEMS: usize = 200;

type Quad = [Point; 4];

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}
fn flat(y: f64) -> Quad {
    [p(0.0, y), p(1.0 / 3.0, y), p(2.0 / 3.0, y), p(1.0, y)]
}
fn line(x0: f64, y0: f64, x1: f64, y1: f64) -> Quad {
    [
        p(x0, y0),
        p(x0 + (x1 - x0) / 3.0, y0 + (y1 - y0) / 3.0),
        p(x0 + (x1 - x0) * 2.0 / 3.0, y0 + (y1 - y0) * 2.0 / 3.0),
        p(x1, y1),
    ]
}
fn bow(end: f64, mid: f64) -> Quad {
    let c = (8.0 * mid - 2.0 * end) / 6.0;
    [p(0.0, end), p(1.0 / 3.0, c), p(2.0 / 3.0, c), p(1.0, end)]
}

/// Envelope presets in the app's chooser order (`ENVELOPE_PRESETS`).
pub(crate) fn envelope_presets() -> Vec<(&'static str, Quad, Quad)> {
    vec![
        ("arch_up", bow(0.3, 0.0), bow(1.0, 0.7)),
        ("arch_down", bow(0.0, 0.3), bow(0.7, 1.0)),
        ("bridge", bow(0.35, 0.0), flat(1.0)),
        ("valley", bow(0.0, 0.4), flat(1.0)),
        ("double_arch", bow(0.25, 0.0), bow(0.75, 1.0)),
        ("pinch", bow(0.0, 0.25), bow(1.0, 0.75)),
        ("pennant", line(0.0, 0.0, 1.0, 0.3), line(0.0, 1.0, 1.0, 0.7)),
        ("pennant_left", line(0.0, 0.3, 1.0, 0.0), line(0.0, 0.7, 1.0, 1.0)),
        ("perspective", line(0.18, 0.0, 0.82, 0.0), flat(1.0)),
        ("perspective_down", flat(0.0), line(0.18, 1.0, 0.82, 1.0)),
        (
            "diamond",
            [p(0.0, 0.5), p(0.5, -0.17), p(0.5, -0.17), p(1.0, 0.5)],
            [p(0.0, 0.5), p(0.5, 1.17), p(0.5, 1.17), p(1.0, 0.5)],
        ),
        (
            "wave",
            [p(0.0, 0.15), p(1.0 / 3.0, -0.3), p(2.0 / 3.0, 0.6), p(1.0, 0.15)],
            [p(0.0, 0.85), p(1.0 / 3.0, 0.4), p(2.0 / 3.0, 1.3), p(1.0, 0.85)],
        ),
    ]
}

fn quad_arg(v: &Value, what: &str) -> Result<Quad, String> {
    let list = v
        .as_array()
        .filter(|a| a.len() == 4)
        .ok_or_else(|| format!("envelope {what} must be 4 points [[x, y], …] (0–1 of the box)"))?;
    let mut out = [Point::ZERO; 4];
    for (k, item) in list.iter().enumerate() {
        let q = point_arg(item).ok_or_else(|| format!("envelope {what} point {k} must be [x, y]"))?;
        if q.x.abs() > 10.0 || q.y.abs() > 10.0 {
            return Err(format!("envelope {what} points are box fractions (about −1…2)"));
        }
        out[k] = q;
    }
    Ok(out)
}

/// Envelope from a preset name, `{preset}`, `{top, bottom}` or null / "none".
fn envelope_arg(v: &Value) -> Result<Option<Envelope>, String> {
    let names = || envelope_presets().iter().map(|e| e.0).collect::<Vec<_>>().join(", ");
    let preset = |name: &str| -> Result<Option<Envelope>, String> {
        let n = name.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        if matches!(n.as_str(), "" | "none" | "off" | "flat" | "remove") {
            return Ok(None);
        }
        envelope_presets()
            .into_iter()
            .find(|e| e.0 == n)
            .map(|(id, top, bottom)| Some(Envelope { top, bottom, preset: id.to_string() }))
            .ok_or_else(|| format!("unknown envelope preset '{name}'. Presets: {}", names()))
    };
    match v {
        Value::Null | Value::Bool(false) => Ok(None),
        Value::String(s) => preset(s),
        Value::Object(o) => {
            if let Some(name) = o.get("preset").and_then(Value::as_str)
                && o.get("top").is_none()
            {
                return preset(name);
            }
            let top = quad_arg(
                o.get("top").ok_or("envelope needs top and bottom (4 points each), or a preset")?,
                "top",
            )?;
            let bottom =
                quad_arg(o.get("bottom").ok_or("envelope needs top and bottom (4 points each)")?, "bottom")?;
            Ok(Some(Envelope { top, bottom, preset: "custom".into() }))
        }
        _ => Err(format!("envelope must be a preset ({}), {{top, bottom}} or null", names())),
    }
}

/// A point given in design mm, in the object's shape coordinates.
fn to_shape(o: &Object, at: Point) -> Result<Point, String> {
    let inv = o.transform.inverse().ok_or("the object's transform cannot be inverted")?;
    Ok(inv.apply(at))
}

fn pt_json(q: Point) -> Value {
    json!([((q.x * 1000.0).round() / 1000.0), ((q.y * 1000.0).round() / 1000.0)])
}

/// Polylines `[[[x, y], …], …]` (design mm) as shape-coordinate paths.
fn paths_arg(o: &Object, v: &Value, key: &str, closed: bool, max: usize) -> Result<Vec<Path>, String> {
    let list = match v {
        Value::Null => return Ok(Vec::new()),
        Value::Array(a) => a,
        _ => {
            return Err(format!(
                "{key} must be a list of point lists [[[x, y], …], …] in design mm, or [] to clear"
            ));
        }
    };
    // One polyline given flat ([[x, y], …]) is accepted too.
    let lines: Vec<&Value> = if !list.is_empty() && list.iter().all(|x| point_arg(x).is_some()) {
        vec![v]
    } else {
        list.iter().collect()
    };
    if lines.len() > max {
        return Err(format!("at most {max} {key}"));
    }
    let inv = o.transform.inverse().ok_or("the object's transform cannot be inverted")?;
    let mut out = Vec::new();
    for l in lines {
        let pts: Vec<Point> = l
            .as_array()
            .ok_or_else(|| format!("each of {key} must be a list of [x, y] points"))?
            .iter()
            .map(|q| point_arg(q).map(|q| inv.apply(q)))
            .collect::<Option<_>>()
            .ok_or_else(|| format!("each point of {key} must be [x, y] in mm"))?;
        if pts.len() < if closed { 3 } else { 2 } {
            return Err(format!("each of {key} needs at least {} points", if closed { 3 } else { 2 }));
        }
        out.push(Path::polyline(&pts, closed));
    }
    Ok(out)
}

/// Palette index list.
fn index_list(v: &Value, key: &str) -> Result<Vec<usize>, String> {
    match v {
        Value::Null => Ok(Vec::new()),
        Value::Array(a) => a
            .iter()
            .map(|x| number(x).filter(|n| *n >= 0.0 && n.fract() == 0.0).map(|n| n as usize))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| format!("{key} must be palette indices (0, 1, …)")),
        _ => Err(format!("{key} must be a list of palette indices, or [] to clear")),
    }
}

fn opt_thread(o: &Map<String, Value>, key: &str) -> Result<Option<Value>, String> {
    match o.get("thread").or_else(|| o.get("palette_index")) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(Value::Null)),
        Some(v) => number(v)
            .filter(|n| *n >= 0.0 && n.fract() == 0.0)
            .map(|n| Some(json!(n as usize)))
            .ok_or_else(|| format!("{key} thread must be a palette index or null (the object's thread)")),
    }
}

/// Merge a partial `{…}` onto `old` (or the default) with the given per-key coercion.
fn merged(old: &Value, default: Value, v: &Value) -> Value {
    let mut base = if old.is_object() { old.clone() } else { default };
    if let (Value::Object(b), Value::Object(m)) = (&mut base, v) {
        for (k, x) in m {
            b.insert(k.clone(), x.clone());
        }
    }
    base
}

fn border_arg(old: &Value, v: &Value, notes: &mut Vec<String>) -> Result<Value, String> {
    match v {
        Value::Null | Value::Bool(false) => return Ok(Value::Null),
        Value::String(s) if matches!(s.trim(), "none" | "off" | "") => return Ok(Value::Null),
        _ => {}
    }
    let default = serde_json::to_value(kasnak_core::TextBorder::default()).unwrap_or(Value::Null);
    let input =
        match v {
            Value::Bool(true) => json!({}),
            Value::String(s) => json!({"stitch": s}),
            Value::Object(_) => v.clone(),
            _ => return Err(
                "border must be null (none), {} (default satin border) or {stitch, width, offset, thread}"
                    .into(),
            ),
        };
    let m = input.as_object().cloned().unwrap_or_default();
    let mut out = merged(old, default, &json!({}));
    for (k, x) in &m {
        match k.as_str() {
            "stitch" => {
                let name = x
                    .as_str()
                    .map(|s| s.trim().to_ascii_lowercase().replace([' ', '-'], "_"))
                    .unwrap_or_default();
                out["stitch"] = json!(match name.as_str() {
                    "run" | "running" | "single" => "run",
                    "bean" | "triple" | "triple_run" => "bean",
                    "satin" | "column" => "satin",
                    _ => return Err("border.stitch must be run, bean or satin".into()),
                });
            }
            "width" => out["width"] = coerce("border.width", PKind::F(0.5, 10.0), x, notes)?,
            "offset" | "distance" => out["offset"] = coerce("border.offset", PKind::F(0.0, 20.0), x, notes)?,
            "thread" | "palette_index" => {}
            other => {
                return Err(format!(
                    "unknown border key {other}; use stitch (run, bean, satin), width, offset, thread"
                ));
            }
        }
    }
    if let Some(t) = opt_thread(&m, "border")? {
        out["thread"] = t;
    }
    Ok(out)
}

fn shadow_arg(old: &Value, v: &Value, notes: &mut Vec<String>) -> Result<Value, String> {
    match v {
        Value::Null | Value::Bool(false) => return Ok(Value::Null),
        Value::String(s) if matches!(s.trim(), "none" | "off" | "") => return Ok(Value::Null),
        _ => {}
    }
    let default = serde_json::to_value(kasnak_core::TextShadow::default()).unwrap_or(Value::Null);
    let input = match v {
        Value::Bool(true) => json!({}),
        Value::Object(_) => v.clone(),
        _ => {
            return Err(
                "shadow must be null (none), {} (default) or {offset: [dx, dy], stitch, thread}".into()
            );
        }
    };
    let m = input.as_object().cloned().unwrap_or_default();
    let mut out = merged(old, default, &json!({}));
    for (k, x) in &m {
        match k.as_str() {
            "offset" => {
                let q = point_arg(x).ok_or("shadow.offset must be [dx, dy] in mm")?;
                let clamp = |c: f64| c.clamp(-20.0, 20.0);
                out["offset"] = json!({"x": clamp(q.x), "y": clamp(q.y)});
            }
            "stitch" => out["stitch"] = coerce("shadow.stitch", PKind::Enum(&["fill", "run"]), x, notes)?,
            "thread" | "palette_index" => {}
            other => {
                return Err(format!(
                    "unknown shadow key {other}; use offset [dx, dy], stitch (fill, run), thread"
                ));
            }
        }
    }
    if let Some(t) = opt_thread(&m, "shadow")? {
        out["thread"] = t;
    }
    Ok(out)
}

/// Letters of a text (characters without `\n`), for override indices.
fn letter_count(o: &Object) -> usize {
    match &o.shape {
        Shape::Text(t) => t.text.chars().filter(|c| *c != '\n').count(),
        _ => 0,
    }
}

fn overrides_arg(o: &Object, old: &Value, v: &Value, notes: &mut Vec<String>) -> Result<Value, String> {
    let list = match v {
        Value::Null => return Ok(json!([])),
        Value::Array(a) => a,
        _ => return Err(
            "glyph_overrides must be [{index, offset: [dx, dy], rotation_deg, scale, thread}] or [] to reset"
                .into(),
        ),
    };
    if list.len() > MAX_ITEMS {
        return Err(format!("at most {MAX_ITEMS} glyph_overrides"));
    }
    let letters = letter_count(o);
    // Entries are merged by index into the existing overrides; `reset: true` removes one.
    let mut out: Vec<Value> = old.as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        return Ok(json!([]));
    }
    for item in list {
        let m = item.as_object().ok_or("each glyph override must be an object with index")?;
        let index = m
            .get("index")
            .and_then(number)
            .filter(|n| *n >= 0.0 && n.fract() == 0.0 && (*n as usize) < letters.max(1))
            .ok_or_else(|| {
                format!(
                    "glyph override index must be 0–{} (letters without line breaks)",
                    letters.saturating_sub(1)
                )
            })? as usize;
        let pos = out.iter().position(|x| x["index"].as_u64() == Some(index as u64));
        if m.get("reset").and_then(boolean) == Some(true) {
            if let Some(i) = pos {
                out.remove(i);
            }
            continue;
        }
        let mut cur = match pos {
            Some(i) => out[i].clone(),
            None => serde_json::to_value(kasnak_core::GlyphOverride { index, ..Default::default() })
                .unwrap_or(Value::Null),
        };
        for (k, x) in m {
            match k.as_str() {
                "index" | "reset" => {}
                "offset" => {
                    let q = point_arg(x).ok_or("glyph override offset must be [dx, dy] in mm")?;
                    cur["offset"] = json!({"x": q.x.clamp(-100.0, 100.0), "y": q.y.clamp(-100.0, 100.0)});
                }
                "rotation_deg" | "rotate_deg" | "angle" => {
                    cur["rotation_deg"] = coerce("rotation_deg", PKind::F(-360.0, 360.0), x, notes)?;
                }
                "scale" => cur["scale"] = coerce("scale", PKind::F(0.2, 5.0), x, notes)?,
                "thread" | "palette_index" => {}
                other => {
                    return Err(format!(
                        "unknown glyph override key {other}; use index, offset, rotation_deg, scale, thread"
                    ));
                }
            }
        }
        if let Some(t) = opt_thread(m, "glyph override")? {
            cur["thread"] = t;
        }
        match pos {
            Some(i) => out[i] = cur,
            None => out.push(cur),
        }
    }
    out.sort_by_key(|x| x["index"].as_u64().unwrap_or(0));
    Ok(Value::Array(out))
}

fn pins_arg(v: &Value) -> Result<Vec<kasnak_core::FunctionPin>, String> {
    let list = match v {
        Value::Null => return Ok(Vec::new()),
        Value::Array(a) => a,
        _ => return Err("pins must be [{at: [x, y], kind: trim | stop | tie_off}] or [] to clear".into()),
    };
    if list.len() > MAX_ITEMS {
        return Err(format!("at most {MAX_ITEMS} pins"));
    }
    list.iter()
        .map(|item| {
            let at = item
                .get("at")
                .and_then(point_arg)
                .ok_or("each pin needs at: [x, y] (design mm, near the object's stitching)")?;
            let kind = match item
                .get("kind")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref()
            {
                Some("trim") => kasnak_core::PinKind::Trim,
                Some("stop") => kasnak_core::PinKind::Stop,
                Some("tie_off" | "tieoff" | "lock") => kasnak_core::PinKind::TieOff,
                _ => return Err("pin kind must be trim, stop or tie_off".to_string()),
            };
            Ok(kasnak_core::FunctionPin { at, kind })
        })
        .collect()
}

fn texture_arg(old: &Value, v: &Value, notes: &mut Vec<String>) -> Result<Value, String> {
    match v {
        Value::Null | Value::Bool(false) => return Ok(Value::Null),
        Value::String(s) if matches!(s.trim(), "none" | "off" | "") => return Ok(Value::Null),
        _ => {}
    }
    // The app's default texture: diamond, 8 mm.
    let default = json!({"pattern": "builtin:diamond", "scale": 8.0, "angle_deg": 0.0});
    let input = match v {
        Value::Bool(true) => json!({}),
        Value::String(s) => json!({"pattern": s}),
        Value::Object(_) => v.clone(),
        _ => return Err("texture must be null, a pattern id or {pattern, scale, angle_deg}".into()),
    };
    let mut out = merged(old, default, &json!({}));
    for (k, x) in input.as_object().cloned().unwrap_or_default() {
        match k.as_str() {
            "pattern" => {
                let s = x
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("texture.pattern must be a pattern id")?;
                // Built-in names get their id here; design motif names in [`resolve_refs`].
                out["pattern"] = json!(builtin_ref(&truncate(s, 100)));
            }
            "scale" | "size" => out["scale"] = coerce("texture.scale", PKind::F(1.0, 100.0), &x, notes)?,
            "angle_deg" | "angle" => out["angle_deg"] = coerce("texture.angle_deg", PKind::Angle, &x, notes)?,
            other => return Err(format!("unknown texture key {other}; use pattern, scale, angle_deg")),
        }
    }
    Ok(out)
}

fn fabric_arg(old: &Value, v: &Value) -> Result<Value, String> {
    match v {
        Value::Null | Value::Bool(false) => return Ok(Value::Null),
        _ => {}
    }
    let input = match v {
        Value::String(s) => match parse_hex_color(s) {
            Some(c) => json!({"color": c.to_hex()}),
            None => json!({"name": s}),
        },
        Value::Object(_) => v.clone(),
        _ => return Err("fabric must be null, #rrggbb or {color, name}".into()),
    };
    let mut out = merged(old, json!({"color": null, "image": null, "name": ""}), &json!({}));
    for (k, x) in input.as_object().cloned().unwrap_or_default() {
        match k.as_str() {
            "color" => {
                out["color"] = match &x {
                    Value::Null => Value::Null,
                    _ => json!(
                        x.as_str().and_then(parse_hex_color).ok_or("fabric.color must be #rrggbb")?.to_hex()
                    ),
                }
            }
            "name" => out["name"] = json!(truncate(x.as_str().unwrap_or("").trim(), 60)),
            other => return Err(format!("unknown fabric key {other}; use color, name")),
        }
    }
    Ok(out)
}

fn text_of(v: &Value) -> String {
    match v {
        Value::Null => "none".into(),
        Value::Array(a) => format!("{} item{}", a.len(), if a.len() == 1 { "" } else { "s" }),
        Value::Object(o) if o.contains_key("preset") => o["preset"].as_str().unwrap_or("custom").to_string(),
        Value::Object(_) => truncate(&v.to_string(), 60),
        Value::String(s) => truncate(s, 40),
        other => truncate(&other.to_string(), 40),
    }
}

/// Apply one K4 / K5 key. `Ok(None)` = not such a key for this object; `Ok(Some(diff))` =
/// handled (`diff` = the change line, if the value changed).
pub(crate) fn apply_key(
    o: &mut Object,
    key: &str,
    v: &Value,
    stitch_json: &mut Value,
    text_json: &mut Option<Value>,
    notes: &mut Vec<String>,
) -> Result<Option<Option<String>>, String> {
    let diff = |key: &str, old: &Value, new: &Value| {
        (old != new).then(|| format!("{key} {} → {}", text_of(old), text_of(new)))
    };
    // Object keys.
    match key {
        "guide" => {
            let new = boolean(v).ok_or("guide must be true or false")?;
            let d = (o.guide != new).then(|| format!("guide {} → {new}", o.guide));
            o.guide = new;
            return Ok(Some(d));
        }
        "envelope" => {
            let new = envelope_arg(v)?;
            if matches!(o.shape, Shape::Stitches { .. }) && new.is_some() {
                return Err("imported stitches cannot be warped".into());
            }
            let old = serde_json::to_value(&o.envelope).unwrap_or(Value::Null);
            let newv = serde_json::to_value(&new).unwrap_or(Value::Null);
            o.envelope = new;
            return Ok(Some(diff("envelope", &old, &newv)));
        }
        "pins" => {
            let new = pins_arg(v)?;
            let d = (new != o.pins).then(|| format!("pins {} → {}", o.pins.len(), new.len()));
            o.pins = new;
            return Ok(Some(d));
        }
        _ => {}
    }
    // Text keys.
    if let Some(tj) = text_json.as_mut()
        && TEXT_K4_KEYS.contains(&key)
    {
        let old = match tj.get(key).cloned().unwrap_or(Value::Null) {
            // Fields left out when default.
            Value::Null if key == "letter_order" => json!("auto"),
            Value::Null if key == "vertical" => json!(false),
            other => other,
        };
        let new = match key {
            "vertical" => json!(boolean(v).ok_or("vertical must be true or false")?),
            "letter_order" => {
                let s = v
                    .as_str()
                    .map(|s| s.trim().to_ascii_lowercase().replace([' ', '-'], "_"))
                    .unwrap_or_default();
                let s = match s.as_str() {
                    "center_out" | "middle_out" | "from_centre" | "from_center" => "centre_out".to_string(),
                    "ltr" | "left_right" | "sequential" => "left_to_right".to_string(),
                    _ => s,
                };
                coerce("letter_order", PKind::Enum(LETTER_ORDERS), &json!(s), notes)?
            }
            "placeholder" => match v {
                Value::Null => Value::Null,
                Value::String(s) if s.trim().is_empty() => Value::Null,
                Value::String(s) => json!(truncate(s.trim(), 60)),
                _ => return Err("placeholder must be a roster column name, or null".into()),
            },
            "alternate_threads" => json!(index_list(v, "alternate_threads")?),
            "border" => border_arg(&old, v, notes)?,
            "shadow" => shadow_arg(&old, v, notes)?,
            _ => overrides_arg(o, &old, v, notes)?,
        };
        let changed =
            !(old == new || (old.is_null() && new == json!([])) || (old == json!([]) && new.is_null()));
        let d = changed.then(|| format!("{key} {} → {}", text_of(&old), text_of(&new)));
        tj[key] = new;
        return Ok(Some(d));
    }
    // Fill keys (shape coordinates).
    if matches!(o.stitch, StitchKind::Fill(_)) && FILL_K5_KEYS.contains(&key) {
        if !matches!(&o.shape, Shape::Path { path } if path.is_closed()) {
            return Err(format!("{key} works on closed fill shapes"));
        }
        let old = stitch_json.get(key).cloned().unwrap_or(Value::Null);
        let new = match key {
            "radial_centre" => match v {
                Value::Null | Value::Bool(false) => Value::Null,
                Value::Bool(true) => {
                    // The shape's centre (the app's default).
                    let b = match &o.shape {
                        Shape::Path { path } => path.bounds(),
                        _ => kasnak_core::Rect::EMPTY,
                    };
                    pt_json(b.center())
                }
                _ => {
                    let at = point_arg(v).ok_or(
                        "radial_centre must be [x, y] (design mm), true (the shape's centre) or null",
                    )?;
                    pt_json(to_shape(o, at)?)
                }
            },
            "guide_curves" => json!(paths_arg(o, v, key, false, 2)?),
            "stamps" => json!(paths_arg(o, v, key, true, MAX_ITEMS)?),
            "split_lines" => json!(paths_arg(o, v, key, false, MAX_ITEMS)?),
            _ => texture_arg(&old, v, notes)?,
        };
        let new =
            if key == "radial_centre" && !new.is_null() { json!({"x": new[0], "y": new[1]}) } else { new };
        let changed =
            old != new && !(old.is_null() && new == json!([])) && !(old == json!([]) && new.is_null());
        let d = changed.then(|| format!("{key} {} → {}", text_of(&old), text_of(&new)));
        stitch_json[key] = new;
        return Ok(Some(d));
    }
    if matches!(o.stitch, StitchKind::Applique(_)) && key == "fabric" {
        let old = stitch_json.get("fabric").cloned().unwrap_or(Value::Null);
        let new = fabric_arg(&old, v)?;
        let d = diff("fabric", &old, &new);
        stitch_json["fabric"] = new;
        return Ok(Some(d));
    }
    Ok(None)
}

/// K4 / K5 keys valid for this object (for the "allowed keys" error).
pub(crate) fn keys_for(o: &Object) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    if matches!(o.shape, Shape::Text(_)) {
        out.extend(TEXT_K4_KEYS);
    }
    if matches!(o.stitch, StitchKind::Fill(_)) && matches!(&o.shape, Shape::Path { path } if path.is_closed())
    {
        out.extend(FILL_K5_KEYS);
    }
    if matches!(o.stitch, StitchKind::Applique(_)) {
        out.push("fabric");
    }
    out
}

/// Ids of the built-in motifs and fill patterns.
pub(crate) fn builtin_motif_ids() -> Vec<String> {
    kasnak_engine::Engine::builtin_motifs().into_iter().map(|m| m.id).collect()
}

/// Resolve motif / pattern names to ids and check the references the design must have: palette
/// indices of text effects and motif / pattern ids.
pub(crate) fn resolve_refs(o: &mut Object, d: &Design) -> Result<(), String> {
    match &mut o.stitch {
        StitchKind::MotifRun(p) => p.motif = motif_ref(d, &p.motif),
        StitchKind::MotifFill(p) => p.motif = motif_ref(d, &p.motif),
        StitchKind::Fill(p) => {
            if let Some(t) = &mut p.texture {
                t.pattern = motif_ref(d, &t.pattern);
            }
        }
        _ => {}
    }
    let n = d.palette.len();
    let bad = |i: usize, what: &str| {
        format!("{what}: thread {i} does not exist (palette 0–{})", n.saturating_sub(1))
    };
    // Tartan stripes and satin lanes (FS-20, OS-15).
    if let Some(i) = o.stitch.extra_threads().into_iter().find(|i| *i >= n) {
        return Err(bad(i, if o.stitch.name() == "tartan" { "sett" } else { "lanes" }));
    }
    if let Shape::Text(t) = &o.shape {
        for &i in &t.alternate_threads {
            if i >= n {
                return Err(bad(i, "alternate_threads"));
            }
        }
        for (what, th) in [
            ("border", t.border.as_ref().and_then(|b| b.thread)),
            ("shadow", t.shadow.as_ref().and_then(|s| s.thread)),
        ] {
            if let Some(i) = th.filter(|i| *i >= n) {
                return Err(bad(i, what));
            }
        }
        for g in &t.glyph_overrides {
            if let Some(i) = g.thread.filter(|i| *i >= n) {
                return Err(bad(i, "glyph override"));
            }
        }
    }
    let known = |id: &str| {
        (id.starts_with("builtin:") && builtin_motif_ids().iter().any(|b| b == id))
            || d.motifs.iter().any(|m| m.id == id)
    };
    let list = || {
        let mut ids = builtin_motif_ids();
        ids.extend(d.motifs.iter().map(|m| m.id.clone()));
        ids.join(", ")
    };
    let motif = match &o.stitch {
        StitchKind::MotifRun(p) => Some(p.motif.clone()),
        StitchKind::MotifFill(p) => Some(p.motif.clone()),
        StitchKind::Fill(p) => p.texture.as_ref().map(|t| t.pattern.clone()),
        _ => None,
    };
    if let Some(id) = motif
        && !known(&id)
    {
        return Err(format!("unknown motif / pattern '{id}'. Available: {} (list_catalog motifs)", list()));
    }
    Ok(())
}

/// `builtin:<name>` when `name` is a built-in motif / pattern name, else `name` unchanged.
pub(crate) fn builtin_ref(name: &str) -> String {
    let t = name.trim();
    if !t.contains(':')
        && builtin_motif_ids().iter().any(|b| b.trim_start_matches("builtin:").eq_ignore_ascii_case(t))
    {
        return format!("builtin:{}", t.to_ascii_lowercase());
    }
    t.to_string()
}

/// A motif id given by the model: "builtin:leaf", "leaf" (a built-in name wins, as in
/// [`builtin_ref`]; a design motif with such a name is referenced by its id), a design motif id /
/// name, or a built-in display name ("Basket weave").
pub(crate) fn motif_ref(d: &Design, s: &str) -> String {
    let t = s.trim();
    if t.contains(':') {
        return t.to_string();
    }
    let b = builtin_ref(t);
    if b != t {
        return b;
    }
    if let Some(m) = d.motifs.iter().find(|m| m.id == t || m.name.eq_ignore_ascii_case(t)) {
        return m.id.clone();
    }
    if let Some(b) = kasnak_engine::Engine::builtin_motifs().into_iter().find(|m| {
        m.id.trim_start_matches("builtin:").eq_ignore_ascii_case(t) || m.name.eq_ignore_ascii_case(t)
    }) {
        return b.id;
    }
    format!("builtin:{t}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{FillParams, TextSpec};

    #[test]
    fn presets_match_the_app() {
        let arch = envelope_arg(&json!("arch_up")).unwrap().unwrap();
        assert_eq!(arch.top[0], p(0.0, 0.3));
        assert!((arch.top[1].y + 0.1).abs() < 1e-12, "bow control point (8·0 − 2·0.3) / 6");
        assert_eq!(envelope_arg(&json!(null)).unwrap(), None);
        assert!(envelope_arg(&json!("spiral")).unwrap_err().contains("arch_up"));
        assert_eq!(envelope_presets().len(), 12);
    }

    #[test]
    fn fill_options_go_to_shape_coordinates() {
        let mut o = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 10.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        );
        o.transform = kasnak_core::Affine::translate(100.0, 0.0);
        let mut sj = serde_json::to_value(&o.stitch).unwrap();
        let mut tj = None;
        let mut notes = Vec::new();
        apply_key(&mut o, "radial_centre", &json!([110, 5]), &mut sj, &mut tj, &mut notes).unwrap();
        assert_eq!(sj["radial_centre"], json!({"x": 10.0, "y": 5.0}));
        apply_key(&mut o, "guide_curves", &json!([[[100, 0], [120, 10]]]), &mut sj, &mut tj, &mut notes)
            .unwrap();
        let p: FillParams = serde_json::from_value(sj["guide_curves"].clone())
            .map(|g| FillParams { guide_curves: g, ..Default::default() })
            .unwrap();
        assert_eq!(p.guide_curves[0].subpaths[0].nodes[0].p, Point::new(0.0, 0.0));
        apply_key(
            &mut o,
            "texture",
            &json!({"pattern": "diamond", "scale": 500}),
            &mut sj,
            &mut tj,
            &mut notes,
        )
        .unwrap();
        assert_eq!(sj["texture"]["scale"], 100.0);
        o.stitch = serde_json::from_value(sj).unwrap();
        resolve_refs(&mut o, &Design::new()).unwrap();
        let StitchKind::Fill(p) = &o.stitch else { unreachable!() };
        assert_eq!(p.texture.as_ref().unwrap().pattern, "builtin:diamond");
    }

    #[test]
    fn text_effects_merge() {
        let mut o = Object::new(
            Shape::Text(TextSpec { text: "Ada\nLi".into(), ..Default::default() }),
            StitchKind::default(),
            0,
        );
        let mut sj = serde_json::to_value(&o.stitch).unwrap();
        let mut tj = Some(
            serde_json::to_value(match &o.shape {
                Shape::Text(t) => t.clone(),
                _ => unreachable!(),
            })
            .unwrap(),
        );
        let mut notes = Vec::new();
        apply_key(&mut o, "border", &json!({"stitch": "bean", "thread": 2}), &mut sj, &mut tj, &mut notes)
            .unwrap();
        let t = tj.as_ref().unwrap();
        assert_eq!((t["border"]["stitch"].as_str(), t["border"]["thread"].as_u64()), (Some("bean"), Some(2)));
        apply_key(
            &mut o,
            "glyph_overrides",
            &json!([{"index": 4, "rotation_deg": 15}]),
            &mut sj,
            &mut tj,
            &mut notes,
        )
        .unwrap();
        assert_eq!(tj.as_ref().unwrap()["glyph_overrides"][0]["index"], 4);
        assert!(
            apply_key(&mut o, "glyph_overrides", &json!([{"index": 5}]), &mut sj, &mut tj, &mut notes)
                .is_err(),
            "5 letters: 0–4"
        );
        apply_key(
            &mut o,
            "glyph_overrides",
            &json!([{"index": 4, "reset": true}]),
            &mut sj,
            &mut tj,
            &mut notes,
        )
        .unwrap();
        assert_eq!(tj.as_ref().unwrap()["glyph_overrides"], json!([]));
    }
}
