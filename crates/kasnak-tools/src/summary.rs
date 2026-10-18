//! Compact descriptions of a design for the model: short object ids, geometric bounds,
//! object labels and the design context put into the system prompt.
//!
//! Object ids are shown as the shortest unique prefix (at least 8 hex digits) of the UUID's
//! simple form; tools accept that prefix, the full UUID or an exact object name.

use kasnak_core::{
    Affine, Baseline, Design, Object, ObjectId, Point, Rect, Shape, StitchKind, TextAlign, TextSpec,
};
use serde_json::{Value, json};

/// Truncate to `max_chars` characters, adding `…` when shortened.
pub fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max_chars).collect();
        t.push('…');
        t
    }
}

/// Maximum objects listed in the system prompt (the rest via `list_objects`).
pub const MAX_CONTEXT_OBJECTS: usize = 150;
/// Maximum palette entries listed in the system prompt.
const MAX_CONTEXT_THREADS: usize = 64;

/// Length of the displayed id prefix: the smallest `n ≥ 8` making all prefixes unique.
pub fn id_prefix_len(design: &Design) -> usize {
    let mut ids: Vec<String> = design.objects.iter().map(|o| o.id.simple().to_string()).collect();
    ids.sort_unstable();
    let mut n = 8;
    for w in ids.windows(2) {
        let common = w[0].bytes().zip(w[1].bytes()).take_while(|(a, b)| a == b).count();
        n = n.max(common + 1);
    }
    n.min(32)
}

pub fn short_id(id: ObjectId, len: usize) -> String {
    let s = id.simple().to_string();
    s[..len.min(s.len())].to_string()
}

/// Resolve an object reference given by the model: full UUID, unique id prefix (≥ 4 hex
/// digits) or exact (case-insensitive) object name.
pub fn resolve_object(design: &Design, reference: &str) -> Result<ObjectId, String> {
    let t = reference.trim();
    if t.is_empty() {
        return Err("empty object id".into());
    }
    if let Ok(id) = ObjectId::parse_str(t) {
        return design.object(id).map(|o| o.id).ok_or_else(|| format!("there is no object with id {t}"));
    }
    let hex: String = t.chars().filter(|c| *c != '-').collect::<String>().to_ascii_lowercase();
    if hex.len() >= 4 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        let found: Vec<ObjectId> = design
            .objects
            .iter()
            .filter(|o| o.id.simple().to_string().starts_with(&hex))
            .map(|o| o.id)
            .collect();
        match found.len() {
            1 => return Ok(found[0]),
            n if n > 1 => return Err(format!("object id '{t}' is ambiguous ({n} objects match)")),
            _ => {}
        }
    }
    let found: Vec<ObjectId> = design
        .objects
        .iter()
        .filter(|o| !o.name.trim().is_empty() && o.name.trim().eq_ignore_ascii_case(t))
        .map(|o| o.id)
        .collect();
    match found.len() {
        1 => Ok(found[0]),
        0 => Err(format!("unknown object '{t}'. Use an id from the design summary or list_objects.")),
        n => Err(format!("{n} objects are named '{t}'; use the object id instead")),
    }
}

/// Human label for change lines: `'Leaf 1'`, `text 'Hello'` or `object #3 (fill)`.
pub fn label(design: &Design, o: &Object) -> String {
    if !o.name.trim().is_empty() {
        return format!("'{}'", o.name.trim());
    }
    if let Shape::Text(t) = &o.shape {
        return format!("text '{}'", truncate(&t.text.replace('\n', " "), 24));
    }
    let n = design.object_index(o.id).map(|i| i + 1).unwrap_or(0);
    format!("object #{n} ({})", o.stitch.name())
}

/// Approximate bounds of an object in design coordinates (transform applied), computed from
/// its geometry (no stitch generation). Text bounds are an estimate from the text metrics.
pub fn object_bounds(o: &Object) -> Rect {
    let t = &o.transform;
    match &o.shape {
        Shape::Path { path } => path.transform(t).bounds(),
        Shape::Column { rail_a, rail_b, .. } => {
            rail_a.transform(t).bounds().union(&rail_b.transform(t).bounds())
        }
        Shape::Points { points } => Rect::from_points(points.iter().map(|p| t.apply(*p))),
        Shape::Stitches { stitches } => {
            Rect::from_points(stitches.iter().filter(|s| s.is_move()).map(|s| t.apply(s.pos())))
        }
        Shape::Text(spec) => text_bounds(spec, t),
    }
}

/// Rough text extent: 0.6 × height per character, baseline anchor at the origin.
fn text_bounds(spec: &TextSpec, t: &Affine) -> Rect {
    let h = if spec.height_mm.is_finite() && spec.height_mm > 0.0 { spec.height_mm } else { 10.0 };
    let lines: Vec<&str> = spec.text.split('\n').collect();
    let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
    let local = match &spec.baseline {
        Baseline::Circle { radius } | Baseline::Arc { radius, .. } if radius.is_finite() && *radius > 0.0 => {
            let r = radius + h;
            Rect::new(Point::new(-r, -r), Point::new(r, r))
        }
        _ => {
            let w = max_chars * h * 0.6 + (max_chars - 1.0).max(0.0) * spec.letter_spacing;
            let (x0, x1) = match spec.align {
                TextAlign::Left => (0.0, w),
                TextAlign::Center => (-w / 2.0, w / 2.0),
                TextAlign::Right => (-w, 0.0),
            };
            let extra_lines = (lines.len().max(1) - 1) as f64 * h * spec.line_spacing;
            Rect::new(Point::new(x0, -h), Point::new(x1, extra_lines + 0.25 * h))
        }
    };
    Rect::from_points([
        t.apply(local.min),
        t.apply(Point::new(local.max.x, local.min.y)),
        t.apply(local.max),
        t.apply(Point::new(local.min.x, local.max.y)),
    ])
}

pub fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

pub fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Number formatted with at most 2 decimals and no trailing zeros.
pub fn fmt_num(x: f64) -> String {
    let s = format!("{:.2}", round2(x));
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

pub fn bounds_json(r: &Rect) -> Value {
    if r.is_empty() {
        return Value::Null;
    }
    json!([round1(r.min.x), round1(r.min.y), round1(r.max.x), round1(r.max.y)])
}

/// Short description of the shape kind.
pub fn shape_kind(o: &Object) -> &'static str {
    match &o.shape {
        Shape::Path { path } if path.is_closed() => "closed shape",
        Shape::Path { .. } => "open line",
        Shape::Column { .. } => "satin column (two rails)",
        Shape::Points { .. } => "manual points",
        Shape::Stitches { .. } => "imported stitches",
        Shape::Text(_) => "text",
    }
}

/// Key parameters of the stitch type as JSON (compact).
pub fn key_params(o: &Object) -> Value {
    match &o.stitch {
        StitchKind::Run(p) => json!({"length": round2(p.length), "repeats": p.repeats}),
        StitchKind::Satin(p) => {
            let mut v = json!({"spacing": round2(p.spacing), "pull_comp": round2(p.pull_comp)});
            // Fixed stitch angle in degrees, or "auto" (stitches turn with the shape).
            v["angle_deg"] = match p.angle_deg {
                Some(a) => json!(round1(a)),
                None => json!("auto"),
            };
            let open = matches!(&o.shape, Shape::Path { path } if !path.is_closed());
            if open || p.centre_line {
                v["width"] = json!(round2(p.width));
            }
            if p.centre_line {
                v["centre_line"] = json!(true);
            }
            v
        }
        StitchKind::Fill(p) => json!({
            "angle_deg": round1(p.angle_deg), "spacing": round2(p.spacing), "stitch_length": round2(p.stitch_length)
        }),
        StitchKind::Contour(p) => {
            json!({"spacing": round2(p.spacing), "stitch_length": round2(p.stitch_length), "spiral": p.spiral})
        }
        StitchKind::Applique(p) => {
            json!({"cover_width": round2(p.cover_width), "tack_down_width": round2(p.tack_down_width)})
        }
        StitchKind::Stipple(p) => {
            json!({"spacing": round2(p.spacing), "stitch_length": round2(p.stitch_length)})
        }
        StitchKind::Cross(p) => json!({"cell": round2(p.cell)}),
        StitchKind::OpenFill(p) => {
            json!({"pattern": p.pattern, "angle_deg": round1(p.angle_deg), "spacing": round2(p.spacing)})
        }
        StitchKind::Manual | StitchKind::Imported => json!({}),
    }
}

/// Stitch type name as shown to the model ("bean" for a triple run).
pub fn stitch_name(o: &Object) -> String {
    match (&o.shape, &o.stitch) {
        (Shape::Text(t), _) => format!("text ({})", glyph_name(t)),
        (_, StitchKind::Run(p)) if p.repeats >= 3 => "bean".into(),
        (_, k) => k.name().into(),
    }
}

fn glyph_name(t: &TextSpec) -> &'static str {
    match t.glyph_stitch {
        kasnak_core::GlyphStitch::Auto => "auto",
        kasnak_core::GlyphStitch::Satin => "satin",
        kasnak_core::GlyphStitch::Fill => "fill",
        kasnak_core::GlyphStitch::Run => "run",
    }
}

/// One object as a compact JSON record (list_objects / context).
pub fn object_record(design: &Design, o: &Object, index: usize, id_len: usize) -> Value {
    let thread = design.thread_of(o);
    let b = object_bounds(o);
    let mut v = json!({
        "n": index + 1,
        "id": short_id(o.id, id_len),
        "name": o.name,
        "stitch": stitch_name(o),
        "params": key_params(o),
        "thread": o.thread,
        "color": thread.color.to_hex(),
        "thread_name": thread.name,
        "shape": shape_kind(o),
        "bounds": bounds_json(&b),
    });
    if !b.is_empty() {
        v["size"] = json!([round1(b.width()), round1(b.height())]);
    }
    if let Shape::Text(t) = &o.shape {
        v["text"] = json!(truncate(&t.text, 60));
        v["height_mm"] = json!(round2(t.height_mm));
        v["weight"] = json!(round2(t.weight));
        if let Some(a) = t.angle_deg {
            v["glyph_angle_deg"] = json!(round1(a));
        }
    }
    if !o.visible {
        v["hidden"] = json!(true);
    }
    if o.locked {
        v["locked"] = json!(true);
    }
    v
}

/// Design context for the system prompt.
pub fn design_context(design: &Design, selection: &[ObjectId]) -> String {
    let id_len = id_prefix_len(design);
    let mut s = String::new();
    let name = if design.meta.name.trim().is_empty() { "Untitled" } else { design.meta.name.trim() };
    s.push_str(&format!(
        "Design \"{}\": machine profile {}, fabric {}{}.\n",
        truncate(name, 60),
        design.settings.machine,
        design.settings.fabric,
        match &design.settings.hoop {
            Some(h) => format!(", hoop {h}"),
            None => String::new(),
        }
    ));
    let all = design.objects.iter().fold(Rect::EMPTY, |r, o| r.union(&object_bounds(o)));
    if !all.is_empty() {
        s.push_str(&format!(
            "Overall size ≈ {} × {} mm (x {}…{}, y {}…{}).\n",
            fmt_num(all.width()),
            fmt_num(all.height()),
            fmt_num(all.min.x),
            fmt_num(all.max.x),
            fmt_num(all.min.y),
            fmt_num(all.max.y)
        ));
    }
    s.push_str("Palette (thread index: name #rrggbb): ");
    let threads: Vec<String> = design
        .palette
        .iter()
        .take(MAX_CONTEXT_THREADS)
        .enumerate()
        .map(|(i, t)| format!("{i}: {} {}", t.name, t.color.to_hex()))
        .collect();
    s.push_str(&threads.join("; "));
    if design.palette.len() > MAX_CONTEXT_THREADS {
        s.push_str(&format!("; … {} more", design.palette.len() - MAX_CONTEXT_THREADS));
    }
    s.push('\n');
    if design.objects.is_empty() {
        s.push_str("Objects: none (the design is empty).\n");
    } else {
        s.push_str(&format!(
            "Objects in sewing order ({}). Fields: n = sewing position, bounds = [x0, y0, x1, y1] mm, size = [w, h] mm:\n",
            design.objects.len()
        ));
        for (i, o) in design.objects.iter().take(MAX_CONTEXT_OBJECTS).enumerate() {
            s.push_str(&object_record(design, o, i, id_len).to_string());
            s.push('\n');
        }
        if design.objects.len() > MAX_CONTEXT_OBJECTS {
            s.push_str(&format!(
                "… {} more objects (use list_objects with offset {}).\n",
                design.objects.len() - MAX_CONTEXT_OBJECTS,
                MAX_CONTEXT_OBJECTS
            ));
        }
    }
    let selected: Vec<String> = selection
        .iter()
        .filter_map(|id| design.object(*id))
        .map(|o| format!("{} {}", short_id(o.id, id_len), label(design, o)))
        .collect();
    if selected.is_empty() {
        s.push_str("Selection: nothing is selected.\n");
    } else {
        s.push_str(&format!("Selection (\"this\", \"selected\"): {}\n", selected.join(", ")));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{FillParams, Path};

    fn obj(name: &str) -> Object {
        Object::new(
            Shape::Path { path: Path::rect(-5.0, -5.0, 10.0, 10.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        )
        .with_name(name)
    }

    #[test]
    fn ids_resolve_by_prefix_uuid_and_name() {
        let mut d = Design::new();
        d.objects.push(obj("Leaf"));
        d.objects.push(obj("Stem"));
        let id = d.objects[0].id;
        let len = id_prefix_len(&d);
        assert!(len >= 8);
        assert_eq!(resolve_object(&d, &short_id(id, len)), Ok(id));
        assert_eq!(resolve_object(&d, &id.to_string()), Ok(id));
        assert_eq!(resolve_object(&d, "leaf"), Ok(id));
        assert!(resolve_object(&d, "Nope").is_err());
        assert!(resolve_object(&d, &ObjectId::new_v4().to_string()).is_err());
        assert!(resolve_object(&d, "").is_err());
    }

    #[test]
    fn bounds_and_context() {
        let mut d = Design::new();
        let mut o = obj("Leaf");
        o.transform = Affine::translate(10.0, 0.0);
        d.objects.push(o.clone());
        let b = object_bounds(&o);
        assert!((b.min.x - 5.0).abs() < 1e-9 && (b.max.x - 15.0).abs() < 1e-9);
        let ctx = design_context(&d, &[o.id]);
        assert!(ctx.contains("\"stitch\":\"fill\""), "{ctx}");
        assert!(ctx.contains("Selection"), "{ctx}");
        assert_eq!(fmt_num(0.4), "0.4");
        assert_eq!(fmt_num(3.0), "3");
        assert_eq!(fmt_num(-0.001), "0");
    }

    #[test]
    fn text_bounds_are_estimated() {
        let spec = TextSpec { text: "ABCD".into(), height_mm: 10.0, ..Default::default() };
        let o = Object::new(Shape::Text(spec), StitchKind::default(), 0);
        let b = object_bounds(&o);
        assert!((b.width() - 24.0).abs() < 1e-9, "{b:?}");
        assert!(b.min.y < 0.0);
    }
}
