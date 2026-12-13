//! Compact descriptions of a design for the model: short object ids, geometric bounds,
//! object labels and the design context put into the system prompt.
//!
//! Object ids are shown as the shortest unique prefix (at least 8 hex digits) of the UUID's
//! simple form; tools accept that prefix, the full UUID or an exact object name.

use kasnak_core::{
    Affine, AppliqueCover, Baseline, Connector, CornerStyle, Design, DesignSettings, FabricProfile, Group,
    GroupId, GuideOrientation, Hoop, HoopShape, Object, ObjectId, Point, Rect, RunStyle, Shape, StitchKind,
    TextAlign, TextSpec,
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
/// Maximum groups listed in the system prompt.
const MAX_CONTEXT_GROUPS: usize = 40;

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

/// Key parameters of the stitch type as JSON (compact; wave K2 values only when not the
/// default, so the context stays small).
pub fn key_params(o: &Object) -> Value {
    match &o.stitch {
        StitchKind::Run(p) => {
            let mut v = json!({"length": round2(p.length), "repeats": p.repeats});
            if p.style != RunStyle::Plain {
                v["style"] = json!(run_style_name(&p.style));
            }
            if p.passes > 1 {
                v["passes"] = json!(p.passes);
            }
            v
        }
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
                if p.corner != CornerStyle::Fan {
                    v["corner"] = json!(p.corner);
                }
            }
            if p.centre_line {
                v["centre_line"] = json!(true);
            }
            if p.auto_spacing {
                v["auto_spacing"] = json!(true);
            }
            if p.layers > 1 {
                v["layers"] = json!(p.layers);
            }
            if p.along {
                v["along"] = json!(true);
            }
            if p.lanes.len() >= 2 {
                v["lanes"] = json!(
                    p.lanes
                        .iter()
                        .map(|l| json!({"thread": l.thread, "fraction": round2(l.fraction)}))
                        .collect::<Vec<_>>()
                );
            }
            effects(&mut v, p.rough_edge.is_some(), p.density_profile.is_some());
            v
        }
        StitchKind::Fill(p) => {
            let mut v = json!({
                "angle_deg": round1(p.angle_deg), "spacing": round2(p.spacing), "stitch_length": round2(p.stitch_length)
            });
            if p.random_offset > 0.0 {
                v["random_offset"] = json!(round2(p.random_offset));
            }
            effects(&mut v, p.rough_edge.is_some(), p.density_profile.is_some());
            v
        }
        StitchKind::Contour(p) => {
            json!({"spacing": round2(p.spacing), "stitch_length": round2(p.stitch_length), "spiral": p.spiral})
        }
        StitchKind::Applique(p) => {
            let mut v =
                json!({"cover_width": round2(p.cover_width), "tack_down_width": round2(p.tack_down_width)});
            if p.cover != AppliqueCover::Satin {
                v["cover"] = json!(p.cover);
            }
            if p.cut_line {
                v["cut_line"] = json!(true);
            }
            v
        }
        StitchKind::Stipple(p) => {
            let mut v = json!({"spacing": round2(p.spacing), "stitch_length": round2(p.stitch_length)});
            if p.repeats > 1 {
                v["repeats"] = json!(p.repeats);
            }
            v
        }
        StitchKind::Ripple(p) => json!({
            "spacing": round2(p.spacing), "stitch_length": round2(p.stitch_length), "spiral": p.spiral, "repeats": p.repeats
        }),
        StitchKind::Cross(p) => {
            let mut v = json!({"cell": round2(p.cell)});
            if p.repeats > 1 {
                v["repeats"] = json!(p.repeats);
            }
            v
        }
        StitchKind::OpenFill(p) => {
            let mut v =
                json!({"pattern": p.pattern, "angle_deg": round1(p.angle_deg), "spacing": round2(p.spacing)});
            if p.trapunto {
                v["trapunto"] = json!(true);
            }
            v
        }
        StitchKind::MotifRun(p) => json!({"motif": p.motif, "size": round2(p.size)}),
        StitchKind::MotifFill(p) => json!({"motif": p.motif, "size": round2(p.size)}),
        StitchKind::Tartan(p) => json!({
            "angle_deg": round1(p.angle_deg), "spacing": round2(p.spacing), "mirror": p.mirror,
            "sett": p.sett.iter().map(|s| json!({"width": round2(s.width), "thread": s.thread})).collect::<Vec<_>>()
        }),
        StitchKind::Manual | StitchKind::Imported => json!({}),
    }
}

fn effects(v: &mut Value, rough: bool, gradient: bool) {
    if rough {
        v["rough_edge"] = json!(true);
    }
    if gradient {
        v["density_profile"] = json!(true);
    }
}

/// `plain`, `back`, `stem`, … (the serde tag of a run style).
pub fn run_style_name(s: &RunStyle) -> &'static str {
    match s {
        RunStyle::Plain => "plain",
        RunStyle::Back => "back",
        RunStyle::Stem { .. } => "stem",
        RunStyle::Blanket { .. } => "blanket",
        RunStyle::Alternating { .. } => "alternating",
        RunStyle::Handmade { .. } => "handmade",
    }
}

// ----- hoops, fabrics, groups -------------------------------------------------------------

/// The hoop selected in `settings`: the design's custom hoop when it is the selected id
/// (D-44), else the machine's hoop with that id.
pub fn current_hoop(settings: &DesignSettings) -> Option<Hoop> {
    let id = settings.hoop.as_ref()?;
    if let Some(c) = settings.custom_hoop.as_ref().filter(|c| &c.id == id) {
        return Some(c.clone());
    }
    current_machine(settings)?.hoops.into_iter().find(|h| &h.id == id)
}

/// The selected machine profile: the design's own copy of a user machine when it is the selected
/// id (OU-03, D-44), else the built-in profile with that id.
pub fn current_machine(settings: &DesignSettings) -> Option<kasnak_core::MachineProfile> {
    if let Some(m) = settings.custom_machine.as_ref().filter(|m| m.id == settings.machine) {
        return Some(m.clone());
    }
    kasnak_core::defaults::machine_by_id(&settings.machine)
}

/// The design's custom fabric when it is the selected fabric.
pub fn current_custom_fabric(settings: &DesignSettings) -> Option<&FabricProfile> {
    settings.custom_fabric.as_ref().filter(|f| f.id == settings.fabric)
}

/// "Name (130 × 180 mm, oval)".
pub fn hoop_text(h: &Hoop) -> String {
    format!(
        "{} ({} × {} mm{})",
        h.name,
        fmt_num(h.width),
        fmt_num(h.height),
        if h.shape == HoopShape::Oval { ", oval" } else { "" }
    )
}

/// Short id of a group (8 hex digits of its UUID).
pub fn group_short_id(id: GroupId) -> String {
    id.simple().to_string()[..8].to_string()
}

/// Label of a group: `'Petals'` or `group 1a2b3c4d`.
pub fn group_label(g: &Group) -> String {
    if g.name.trim().is_empty() {
        format!("group {}", group_short_id(g.id))
    } else {
        format!("'{}'", g.name.trim())
    }
}

/// Resolve a group reference: full UUID, unique id prefix (≥ 4 hex digits) or exact name.
pub fn resolve_group(design: &Design, reference: &str) -> Result<GroupId, String> {
    let t = reference.trim();
    if t.is_empty() {
        return Err("empty group id".into());
    }
    if design.groups.is_empty() {
        return Err("the design has no groups".into());
    }
    if let Ok(id) = GroupId::parse_str(t) {
        return design
            .groups
            .iter()
            .find(|g| g.id == id)
            .map(|g| g.id)
            .ok_or_else(|| format!("no group {t}"));
    }
    let hex: String = t.chars().filter(|c| *c != '-').collect::<String>().to_ascii_lowercase();
    if hex.len() >= 4 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        let found: Vec<GroupId> = design
            .groups
            .iter()
            .filter(|g| g.id.simple().to_string().starts_with(&hex))
            .map(|g| g.id)
            .collect();
        match found.len() {
            1 => return Ok(found[0]),
            n if n > 1 => return Err(format!("group id '{t}' is ambiguous ({n} groups match)")),
            _ => {}
        }
    }
    let found: Vec<GroupId> =
        design.groups.iter().filter(|g| g.name.trim().eq_ignore_ascii_case(t)).map(|g| g.id).collect();
    match found.len() {
        1 => Ok(found[0]),
        0 => {
            let names: Vec<String> = design.groups.iter().take(20).map(group_label).collect();
            Err(format!("unknown group '{t}'. Groups: {}", names.join(", ")))
        }
        n => Err(format!("{n} groups are named '{t}'; use the group id instead")),
    }
}

/// Groups around an object, innermost first (cycle-safe).
pub fn group_chain(design: &Design, id: ObjectId) -> Vec<&Group> {
    let mut out: Vec<&Group> = Vec::new();
    let mut g = design.group_of(id);
    while let Some(x) = g {
        if out.iter().any(|y| y.id == x.id) {
            break;
        }
        out.push(x);
        g = x.parent.and_then(|p| design.groups.iter().find(|y| y.id == p));
    }
    out
}

/// Every object in a group and its sub-groups, in sewing order.
pub fn group_objects(design: &Design, gid: GroupId) -> Vec<ObjectId> {
    let mut groups = vec![gid];
    let mut i = 0;
    while i < groups.len() {
        let cur = groups[i];
        for g in &design.groups {
            if g.parent == Some(cur) && !groups.contains(&g.id) {
                groups.push(g.id);
            }
        }
        i += 1;
    }
    design
        .objects
        .iter()
        .filter(|o| design.group_of(o.id).is_some_and(|g| groups.contains(&g.id)))
        .map(|o| o.id)
        .collect()
}

/// Compact description of the groups (for list_objects and the context).
pub fn groups_json(design: &Design, id_len: usize) -> Vec<Value> {
    design
        .groups
        .iter()
        .map(|g| {
            let objects = group_objects(design, g.id);
            let mut v = json!({
                "id": group_short_id(g.id),
                "name": g.name,
                "objects": objects.iter().map(|id| short_id(*id, id_len)).collect::<Vec<_>>(),
            });
            if let Some(p) = g.parent {
                v["parent"] = json!(group_short_id(p));
            }
            let members: Vec<&Object> = objects.iter().filter_map(|id| design.object(*id)).collect();
            if !members.is_empty() && members.iter().all(|o| !o.visible) {
                v["hidden"] = json!(true);
            }
            if !members.is_empty() && members.iter().all(|o| o.locked) {
                v["locked"] = json!(true);
            }
            v
        })
        .collect()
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
        kasnak_core::GlyphStitch::Outline => "outline",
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
    if let Some(g) = design.group_of(o.id) {
        v["group"] = json!(if g.name.trim().is_empty() { group_short_id(g.id) } else { g.name.clone() });
    }
    if o.connector != Connector::Auto {
        v["connector"] = json!(o.connector);
    }
    // Only values set on the object (unset = the design's default).
    if let Some(on) = o.remove_overlaps {
        v["remove_overlaps"] = json!(on);
    }
    if let Some(on) = o.skip_hidden_edge_run {
        v["skip_hidden_edge_run"] = json!(on);
    }
    if !o.angle_lines.is_empty() {
        v["angle_lines"] = json!(o.angle_lines.len());
    }
    k45_record(design, o, id_len, &mut v);
    v
}

/// Waves K4 / K5 fields of an object record (only what is set).
pub(crate) fn k45_record(design: &Design, o: &Object, id_len: usize, v: &mut Value) {
    if o.guide {
        v["guide"] = json!(true);
    }
    if let Some(e) = &o.envelope {
        v["envelope"] = json!(if e.preset.is_empty() { "custom" } else { e.preset.as_str() });
    }
    if !o.pins.is_empty() {
        v["pins"] = json!(
            o.pins
                .iter()
                .map(|p| json!({"at": [round2(p.at.x), round2(p.at.y)], "kind": p.kind}))
                .collect::<Vec<_>>()
        );
    }
    if let Shape::Text(t) = &o.shape {
        let mut fx = Vec::new();
        if t.vertical {
            fx.push("vertical".to_string());
        }
        if !t.letter_order.is_auto() {
            fx.push(format!(
                "letter order {}",
                serde_json::to_value(t.letter_order)
                    .ok()
                    .and_then(|x| x.as_str().map(String::from))
                    .unwrap_or_default()
            ));
        }
        if let Some(b) = &t.border {
            fx.push(format!(
                "border {}",
                serde_json::to_value(b.stitch)
                    .ok()
                    .and_then(|x| x.as_str().map(String::from))
                    .unwrap_or_default()
            ));
        }
        if t.shadow.is_some() {
            fx.push("shadow".into());
        }
        if !t.alternate_threads.is_empty() {
            fx.push(format!("alternating threads {:?}", t.alternate_threads));
        }
        if !t.glyph_overrides.is_empty() {
            fx.push(format!("{} letter override(s)", t.glyph_overrides.len()));
        }
        if !fx.is_empty() {
            v["text_effects"] = json!(fx);
        }
        if let Some(p) = &t.placeholder {
            v["placeholder"] = json!(p);
        }
    }
    if let kasnak_core::StitchKind::Fill(p) = &o.stitch {
        let mut fx = Vec::new();
        if p.radial_centre.is_some() {
            fx.push("radial".to_string());
        }
        if !p.guide_curves.is_empty() {
            fx.push(format!("{} guide curve(s)", p.guide_curves.len()));
        }
        if let Some(t) = &p.texture {
            fx.push(format!("texture {}", t.pattern));
        }
        if !p.stamps.is_empty() {
            fx.push(format!("{} stamp(s)", p.stamps.len()));
        }
        if !p.split_lines.is_empty() {
            fx.push(format!("{} split line(s)", p.split_lines.len()));
        }
        if !fx.is_empty() {
            v["fill_effects"] = json!(fx);
        }
    }
    for l in &design.links {
        if l.source == o.id {
            v["link"] = json!(format!(
                "source of {} ({} copies)",
                link_kind_text(&l.kind),
                l.copies.iter().filter(|c| !c.is_nil()).count()
            ));
        } else if let Some(k) = l.copies.iter().position(|c| *c == o.id) {
            v["link"] = json!(format!(
                "copy {} of {} ({})",
                k + 1,
                short_id(l.source, id_len),
                link_kind_text(&l.kind)
            ));
        }
    }
    if let Some((i, u)) = design.branches.iter().enumerate().find(|(_, u)| u.members.contains(&o.id)) {
        v["branch"] = json!(format!("{} {}", if u.redwork { "redwork" } else { "branch" }, i + 1));
    }
}

/// "mirror horizontal at (0, 0)", "wreath 6", "array 2 × 3".
pub fn link_kind_text(k: &kasnak_core::LinkKind) -> String {
    match k {
        kasnak_core::LinkKind::Mirror { axis, centre } => format!(
            "mirror {} at ({}, {})",
            serde_json::to_value(axis).ok().and_then(|x| x.as_str().map(String::from)).unwrap_or_default(),
            fmt_num(centre.x),
            fmt_num(centre.y)
        ),
        kasnak_core::LinkKind::Wreath { count, centre, kaleidoscope } => format!(
            "{} {count} around ({}, {})",
            if *kaleidoscope { "kaleidoscope" } else { "wreath" },
            fmt_num(centre.x),
            fmt_num(centre.y)
        ),
        kasnak_core::LinkKind::Array { rows, cols, dx, dy } => {
            format!("array {rows} × {cols} (step {} × {} mm)", fmt_num(*dx), fmt_num(*dy))
        }
    }
}

/// Waves K4 / K5 lines of the design context (only what the design uses).
fn k45_context(design: &Design, id_len: usize, s: &mut String) {
    let st = &design.settings;
    let mut extra = Vec::new();
    if !st.basting.is_off() {
        extra.push(format!(
            "basting {} ({} mm around)",
            serde_json::to_value(st.basting)
                .ok()
                .and_then(|x| x.as_str().map(String::from))
                .unwrap_or_default(),
            fmt_num(st.basting_margin)
        ));
    }
    if st.lace {
        extra.push("free-standing lace mode (every area must hold together; use the lattice stitch)".into());
    }
    if !extra.is_empty() {
        s.push_str(&format!("Production: {}.\n", extra.join(", ")));
    }
    if !design.hoopings.is_empty() {
        let list: Vec<String> = design
            .hoopings
            .iter()
            .enumerate()
            .take(12)
            .map(|(i, h)| {
                format!(
                    "{} {} at ({}, {}){}",
                    i + 1,
                    hoop_text(&h.hoop),
                    fmt_num(h.center.x),
                    fmt_num(h.center.y),
                    if h.rotation_deg.abs() > 1e-9 {
                        format!(" turned {}°", fmt_num(h.rotation_deg))
                    } else {
                        String::new()
                    }
                )
            })
            .collect();
        s.push_str(&format!(
            "Hoopings ({}; sewn in this order, overlap {} mm): {}\n",
            design.hoopings.len(),
            fmt_num(st.hooping.overlap),
            list.join("; ")
        ));
    }
    if let Some(r) = &design.roster {
        s.push_str(&format!(
            "Roster (names list): columns {}; {} row{}.\n",
            r.columns.join(", "),
            r.rows.len(),
            if r.rows.len() == 1 { "" } else { "s" }
        ));
    }
    if !design.links.is_empty() {
        let list: Vec<String> = design
            .links
            .iter()
            .take(12)
            .map(|l| {
                format!(
                    "{} {} of {}",
                    group_short_id(l.id),
                    link_kind_text(&l.kind),
                    short_id(l.source, id_len)
                )
            })
            .collect();
        s.push_str(&format!("Linked copies (copies follow their source): {}\n", list.join("; ")));
    }
    if !design.branches.is_empty() {
        let list: Vec<String> = design
            .branches
            .iter()
            .enumerate()
            .take(12)
            .map(|(i, u)| {
                format!(
                    "{} {} ({} objects)",
                    if u.redwork { "redwork" } else { "branch" },
                    i + 1,
                    u.members.len()
                )
            })
            .collect();
        s.push_str(&format!("Sewing units: {}\n", list.join("; ")));
    }
    if !design.styles.is_empty() {
        let list: Vec<String> =
            design.styles.iter().take(20).map(|x| format!("{} ({})", x.name, x.stitch.name())).collect();
        s.push_str(&format!("Styles in the design: {}\n", list.join(", ")));
    }
    if !design.motifs.is_empty() {
        let list: Vec<String> =
            design.motifs.iter().take(20).map(|m| format!("{} {}", m.id, m.name)).collect();
        s.push_str(&format!("Motifs in the design: {}\n", list.join(", ")));
    }
}

/// Design context for the system prompt.
pub fn design_context(design: &Design, selection: &[ObjectId]) -> String {
    let id_len = id_prefix_len(design);
    let mut s = String::new();
    let name = if design.meta.name.trim().is_empty() { "Untitled" } else { design.meta.name.trim() };
    let settings = &design.settings;
    let fabric = match current_custom_fabric(settings) {
        Some(f) => format!("{} (custom fabric \"{}\")", f.id, truncate(&f.name, 40)),
        None => settings.fabric.clone(),
    };
    let hoop = match (&settings.hoop, current_hoop(settings)) {
        (Some(id), Some(h)) => {
            let custom = settings.custom_hoop.as_ref().is_some_and(|c| &c.id == id);
            format!(", hoop {id}{}: {}", if custom { " (custom)" } else { "" }, hoop_text(&h))
        }
        (Some(id), None) => format!(", hoop {id} (unknown on this machine)"),
        (None, _) => String::new(),
    };
    let machine = match settings.custom_machine.as_ref().filter(|m| m.id == settings.machine) {
        Some(m) => format!(
            "{} (custom \"{} {}\", {} needle{})",
            m.id,
            truncate(&m.brand, 30),
            truncate(&m.model, 30),
            m.needles,
            if m.needles == 1 { "" } else { "s" }
        ),
        None => settings.machine.clone(),
    };
    let fabric_color =
        settings.fabric_color.map(|c| format!(", fabric colour {}", c.to_hex())).unwrap_or_default();
    s.push_str(&format!(
        "Design \"{}\": machine profile {machine}, fabric {fabric}{fabric_color}{hoop}.\n",
        truncate(name, 60),
    ));
    if !design.colorways.is_empty() {
        let list: Vec<String> = design
            .colorways
            .iter()
            .enumerate()
            .take(20)
            .map(|(i, c)| {
                let n = c.threads.iter().filter(|t| t.is_some()).count();
                let fabric = c.fabric_color.map(|f| format!(", fabric {}", f.to_hex())).unwrap_or_default();
                format!(
                    "{i} '{}' ({n} thread{} changed{fabric})",
                    truncate(&c.name, 40),
                    if n == 1 { "" } else { "s" }
                )
            })
            .collect();
        s.push_str(&format!(
            "Colorways (same stitches, other threads; the palette is the main colours): {}\n",
            list.join("; ")
        ));
    }
    if settings.needles.iter().any(|n| *n > 0) {
        let list: Vec<String> = settings
            .needles
            .iter()
            .enumerate()
            .filter(|(_, n)| **n > 0)
            .take(16)
            .map(|(slot, n)| format!("{slot}→{n}"))
            .collect();
        s.push_str(&format!("Needle map (palette index→needle): {}\n", list.join(", ")));
    }
    if settings.defaults_version < kasnak_core::defaults::DEFAULTS_VERSION {
        s.push_str(&format!(
            "Made with older stitch defaults (v{}); set_design_settings update_defaults: true switches to v{} (changes how it sews; only when asked).\n",
            settings.defaults_version,
            kasnak_core::defaults::DEFAULTS_VERSION
        ));
    }
    let anchor = |a: &kasnak_core::Anchor| match a {
        kasnak_core::Anchor::Auto => None,
        kasnak_core::Anchor::Centre => Some("hoop centre".to_string()),
        kasnak_core::Anchor::Point { at } => Some(format!("({}, {})", fmt_num(at.x), fmt_num(at.y))),
    };
    let mut extra = Vec::new();
    if let Some(a) = anchor(&settings.start) {
        extra.push(format!("starts at {a}"));
    }
    if let Some(a) = anchor(&settings.end) {
        extra.push(format!("ends at {a}"));
    }
    if (settings.travel_length - 2.5).abs() > 1e-9 {
        extra.push(format!("travel stitch length {} mm", fmt_num(settings.travel_length)));
    }
    if !extra.is_empty() {
        s.push_str(&format!("Sewing {}.\n", extra.join(", ")));
    }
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
    if !design.groups.is_empty() {
        let list: Vec<String> = design
            .groups
            .iter()
            .take(MAX_CONTEXT_GROUPS)
            .map(|g| {
                let n = group_objects(design, g.id).len();
                let parent = g
                    .parent
                    .and_then(|p| design.groups.iter().find(|x| x.id == p))
                    .map(|p| format!(" in {}", group_label(p)))
                    .unwrap_or_default();
                format!(
                    "{} {} ({n} object{}){parent}",
                    group_short_id(g.id),
                    group_label(g),
                    if n == 1 { "" } else { "s" }
                )
            })
            .collect();
        let more = design.groups.len().saturating_sub(MAX_CONTEXT_GROUPS);
        s.push_str(&format!(
            "Groups (editing aid; never change the sewing order): {}{}\n",
            list.join("; "),
            if more > 0 { format!("; … {more} more") } else { String::new() }
        ));
    }
    if !design.guides.is_empty() {
        let list: Vec<String> = design
            .guides
            .iter()
            .take(20)
            .map(|g| match g.orientation {
                GuideOrientation::Horizontal => format!("horizontal y={}", fmt_num(g.position)),
                GuideOrientation::Vertical => format!("vertical x={}", fmt_num(g.position)),
            })
            .collect();
        s.push_str(&format!("Guides: {}\n", list.join(", ")));
    }
    k45_context(design, id_len, &mut s);
    crate::comments::comments_context(design, id_len, &mut s);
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
