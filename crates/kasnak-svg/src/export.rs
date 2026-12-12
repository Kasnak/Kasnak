//! Vector export (OU-11, AP-05): object outlines, stitch lines or appliqué cut pieces as SVG
//! or DXF. See `docs/formats/vector.md`.
//!
//! Everything is first collected as [`Group`]s of styled paths in design millimetres (Y down);
//! the SVG and DXF writers only serialise that list.

use crate::dxf;
use kasnak_core::{
    Affine, CmdKind, Design, Error, Object, ObjectId, Path, PathNode, Point, Polyline, Rect, Result, Rgb,
    Shape, StitchCmd, StitchKind, StitchPattern, SubPath, Thread,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write as _;

/// Output file format of [`export_vector`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VectorFormat {
    /// SVG 1.1, true size (width / height and `viewBox` in mm).
    #[default]
    Svg,
    /// DXF R12 (AC1009) ASCII, millimetres, Y up.
    Dxf,
}

/// What [`export_vector`] writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VectorContent {
    /// Object outlines (one group per object, coloured with its thread).
    #[default]
    Outlines,
    /// The planned stitch path as polylines, one group per colour block.
    Stitches,
    /// Cut lines of the appliqué fabric pieces (one piece per appliqué object).
    AppliquePieces,
}

/// Options for [`export_vector`] (JSON shape of `VectorExportOptions` in `@kasnak/engine-api`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VectorExportOptions {
    /// `"svg"` or `"dxf"`.
    pub format: VectorFormat,
    /// `"outlines"`, `"stitches"` or `"applique_pieces"`.
    pub content: VectorContent,
    /// Mirror horizontally (for cutting from the back of the fabric).
    pub mirror: bool,
    /// Colorway `n` for the outline / piece colours (D-49); `None` = main palette.
    pub colorway: Option<usize>,
}

/// SVG stroke width of a single running stitch line (mm). Below the SVG import's bean
/// threshold, so a re-import gives a run again.
pub const RUN_LINE_WIDTH_MM: f64 = 0.35;
/// SVG stroke width of a bean (triple) run (mm); re-imports as bean stitch.
pub const BEAN_LINE_WIDTH_MM: f64 = 0.8;
/// SVG stroke width of stitch lines (mm), about a 40 wt thread.
pub const STITCH_LINE_WIDTH_MM: f64 = 0.3;
/// SVG stroke width of appliqué cut lines (mm): a hairline, as cutters expect.
pub const CUT_LINE_WIDTH_MM: f64 = 0.1;
/// Curve flattening tolerance for DXF (mm).
pub const DXF_FLATTEN_TOLERANCE_MM: f64 = 0.01;
/// Largest number of path nodes / stitch points written.
const MAX_POINTS: usize = 20_000_000;

/// How a path is painted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Paint {
    /// Filled area (even-odd rule).
    Fill,
    /// Stroked line of this width (mm).
    Stroke(f64),
}

/// One styled path.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub path: Path,
    pub paint: Paint,
}

/// Everything written for one object, colour block or appliqué piece.
#[derive(Debug, Clone)]
pub(crate) struct Group {
    /// Prefix that makes ids unique (`o3`, `c1`, `p2`).
    pub key: String,
    /// Human-readable name.
    pub name: String,
    pub color: Rgb,
    /// Thread description for `<desc>` (name, brand, code).
    pub thread: String,
    pub items: Vec<Item>,
}

/// Export the design as SVG or DXF (UTF-8 bytes).
///
/// - `pattern`: the planned stitches, needed for [`VectorContent::Stitches`] only. Its
///   threads are used as they are, so pass the pattern planned for the requested colorway.
/// - `prepared`: outlines the caller computed for objects whose geometry this crate cannot
///   build itself — **text** (glyph shapes, from `kasnak-text`). Design mm, object transform
///   applied. An object with an entry is exported with these polylines (closed ones filled,
///   open ones stroked) instead of its own shape; other objects use their shape (Bézier
///   curves kept in SVG). Text objects without an entry are left out.
///
/// Only visible objects are exported. Errors: an unknown colorway, stitches without a
/// pattern, no appliqué objects for `applique_pieces`, or nothing to export.
pub fn export_vector(
    design: &Design,
    pattern: Option<&StitchPattern>,
    prepared: &[(ObjectId, Vec<Polyline>)],
    options: &VectorExportOptions,
) -> Result<Vec<u8>> {
    if let Some(i) = options.colorway
        && i >= design.colorways.len()
    {
        return Err(Error::Invalid(format!(
            "colorway {i} does not exist (the design has {} colorways)",
            design.colorways.len()
        )));
    }
    let palette = design.colorway_palette(options.colorway);
    let mut groups = match options.content {
        VectorContent::Outlines => outline_groups(design, &palette, prepared),
        VectorContent::Stitches => {
            let pattern = pattern.ok_or_else(|| {
                Error::Invalid("stitch lines need the planned stitches (no pattern given)".into())
            })?;
            stitch_groups(pattern)
        }
        VectorContent::AppliquePieces => {
            let g = piece_groups(design, &palette);
            if g.is_empty() {
                return Err(Error::Invalid("the design has no appliqué objects to cut".into()));
            }
            g
        }
    };
    // Drop non-finite geometry and empty groups; enforce the size limit.
    let mut points = 0usize;
    for g in &mut groups {
        for item in &mut g.items {
            item.path.subpaths.retain(|s| {
                s.nodes.len() >= 2
                    && s.nodes.iter().all(|n| {
                        n.p.is_finite()
                            && n.h_in.is_none_or(|h| h.is_finite())
                            && n.h_out.is_none_or(|h| h.is_finite())
                    })
            });
            points += item.path.subpaths.iter().map(|s| s.nodes.len()).sum::<usize>();
        }
        g.items.retain(|i| !i.path.subpaths.is_empty());
    }
    if points > MAX_POINTS {
        return Err(Error::Invalid(format!("too much geometry to export (more than {MAX_POINTS} points)")));
    }
    groups.retain(|g| !g.items.is_empty());
    let mut bounds = bounds_of(&groups);
    if groups.is_empty() || bounds.is_empty() {
        return Err(Error::Invalid("there is nothing to export".into()));
    }
    if options.mirror {
        let m = Affine([-1.0, 0.0, 0.0, 1.0, bounds.min.x + bounds.max.x, 0.0]);
        for g in &mut groups {
            for item in &mut g.items {
                item.path = item.path.transform(&m);
            }
        }
        bounds = bounds_of(&groups);
    }
    let title = title_of(design, options.content);
    Ok(match options.format {
        VectorFormat::Svg => write_svg(&groups, bounds, &title).into_bytes(),
        VectorFormat::Dxf => dxf::write(&groups, bounds).into_bytes(),
    })
}

fn title_of(design: &Design, content: VectorContent) -> String {
    let what = match content {
        VectorContent::Outlines => "outlines",
        VectorContent::Stitches => "stitches",
        VectorContent::AppliquePieces => "appliqué pieces",
    };
    let name = design.meta.name.trim();
    if name.is_empty() { what.to_string() } else { format!("{name} – {what}") }
}

/// Bounds of all groups, strokes included.
fn bounds_of(groups: &[Group]) -> Rect {
    let mut r = Rect::EMPTY;
    for g in groups {
        for item in &g.items {
            let b = item.path.bounds();
            if b.is_empty() {
                continue;
            }
            r = r.union(&match item.paint {
                Paint::Fill => b,
                Paint::Stroke(w) => b.inflate(w / 2.0),
            });
        }
    }
    r
}

/// Uniform scale factor of an affine map (square root of the area scale).
fn scale_of(t: &Affine) -> f64 {
    let s = t.determinant().abs().sqrt();
    if s.is_finite() { s } else { 1.0 }
}

fn thread_label(t: Option<&Thread>) -> String {
    let Some(t) = t else { return String::new() };
    let mut s = t.name.trim().to_string();
    let extra: Vec<&str> = [t.brand.as_deref(), t.code.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if !extra.is_empty() {
        if !s.is_empty() {
            s.push(' ');
        }
        let _ = write!(s, "({})", extra.join(" "));
    }
    if s.is_empty() { t.color.to_hex() } else { s }
}

fn object_name(o: &Object, index: usize) -> String {
    let n = o.name.trim();
    if n.is_empty() { format!("{} {}", o.stitch.name(), index + 1) } else { n.to_string() }
}

// ----- outlines -------------------------------------------------------------------------------

fn outline_groups(design: &Design, palette: &[Thread], prepared: &[(ObjectId, Vec<Polyline>)]) -> Vec<Group> {
    let prepared: HashMap<ObjectId, &Vec<Polyline>> = prepared.iter().map(|(id, p)| (*id, p)).collect();
    design
        .objects
        .iter()
        .enumerate()
        .filter(|(_, o)| o.visible)
        .map(|(i, o)| {
            let thread = palette.get(o.thread);
            Group {
                key: format!("o{}", i + 1),
                name: object_name(o, i),
                color: thread.map_or(Rgb::new(128, 128, 128), |t| t.color),
                thread: thread_label(thread),
                items: match prepared.get(&o.id) {
                    Some(polys) => polyline_items(polys),
                    None => object_items(o),
                },
            }
        })
        .collect()
}

/// Closed polylines as one filled path, open ones as one run-width stroke.
fn polyline_items(polys: &[Polyline]) -> Vec<Item> {
    let mut closed = Path::new();
    let mut open = Path::new();
    for p in polys {
        if p.closed && p.points.len() >= 3 {
            closed.subpaths.extend(Path::polyline(&p.points, true).subpaths);
        } else if p.points.len() >= 2 {
            open.subpaths.extend(Path::polyline(&p.points, false).subpaths);
        }
    }
    let mut out = Vec::new();
    if !closed.subpaths.is_empty() {
        out.push(Item { path: closed, paint: Paint::Fill });
    }
    if !open.subpaths.is_empty() {
        out.push(Item { path: open, paint: Paint::Stroke(RUN_LINE_WIDTH_MM) });
    }
    out
}

/// Split a path into its closed and open subpaths.
fn split_closed(path: Path) -> (Path, Path) {
    let (closed, open): (Vec<SubPath>, Vec<SubPath>) = path.subpaths.into_iter().partition(|s| s.closed);
    (Path { subpaths: closed }, Path { subpaths: open })
}

fn push_nonempty(out: &mut Vec<Item>, path: Path, paint: Paint) {
    if !path.subpaths.is_empty() {
        out.push(Item { path, paint });
    }
}

/// Outline items of one object from its own shape (design mm).
fn object_items(o: &Object) -> Vec<Item> {
    let t = &o.transform;
    let scale = scale_of(t);
    let mut out = Vec::new();
    match &o.shape {
        Shape::Path { path } => {
            let path = path.transform(t);
            match &o.stitch {
                StitchKind::Run(r) => {
                    let w = if r.repeats >= 3 { BEAN_LINE_WIDTH_MM } else { RUN_LINE_WIDTH_MM };
                    push_nonempty(&mut out, path, Paint::Stroke(w));
                }
                StitchKind::Satin(s) if s.centre_line || !path.subpaths.iter().any(|sp| sp.closed) => {
                    let w = if s.width.is_finite() && s.width > 0.0 {
                        s.width * scale
                    } else {
                        RUN_LINE_WIDTH_MM
                    };
                    push_nonempty(&mut out, path, Paint::Stroke(w));
                }
                StitchKind::Manual | StitchKind::Imported => {
                    push_nonempty(&mut out, path, Paint::Stroke(RUN_LINE_WIDTH_MM));
                }
                _ => {
                    // Area kinds: closed subpaths are the filled shape (even-odd holes).
                    let (closed, open) = split_closed(path);
                    push_nonempty(&mut out, closed, Paint::Fill);
                    push_nonempty(&mut out, open, Paint::Stroke(RUN_LINE_WIDTH_MM));
                }
            }
        }
        Shape::Column { rail_a, rail_b, .. } => {
            match column_outline(&rail_a.transform(t), &rail_b.transform(t)) {
                Some(area) => out.push(Item { path: area, paint: Paint::Fill }),
                None => {
                    let mut both = rail_a.transform(t);
                    both.subpaths.extend(rail_b.transform(t).subpaths);
                    push_nonempty(&mut out, both, Paint::Stroke(RUN_LINE_WIDTH_MM));
                }
            }
        }
        Shape::Points { points } => {
            let pts: Vec<Point> = points.iter().map(|p| t.apply(*p)).collect();
            if pts.len() >= 2 {
                out.push(Item { path: Path::polyline(&pts, false), paint: Paint::Stroke(RUN_LINE_WIDTH_MM) });
            }
        }
        Shape::Stitches { stitches } => {
            let cmds = stitches.iter().map(|c| {
                let p = t.apply(c.pos());
                StitchCmd::new(p.x, p.y, c.kind)
            });
            let lines = stitch_lines(cmds, &mut None);
            if !lines.subpaths.is_empty() {
                out.push(Item { path: lines, paint: Paint::Stroke(STITCH_LINE_WIDTH_MM) });
            }
        }
        // Glyphs need `kasnak-text`: the caller passes them in `prepared`.
        Shape::Text(_) => {}
    }
    out
}

/// Reverse a subpath (handles swap sides).
fn reversed(sp: &SubPath) -> SubPath {
    SubPath {
        nodes: sp
            .nodes
            .iter()
            .rev()
            .map(|n| PathNode { p: n.p, h_in: n.h_out, h_out: n.h_in, kind: n.kind })
            .collect(),
        closed: sp.closed,
    }
}

/// Area of a satin column: rail A, then rail B backwards, closed (open rails); both rails as
/// an even-odd ring (closed rails). `None` for other rail combinations.
fn column_outline(a: &Path, b: &Path) -> Option<Path> {
    let ([ra], [rb]) = (a.subpaths.as_slice(), b.subpaths.as_slice()) else { return None };
    if ra.nodes.len() < 2 || rb.nodes.len() < 2 {
        return None;
    }
    match (ra.closed, rb.closed) {
        (true, true) => Some(Path { subpaths: vec![ra.clone(), rb.clone()] }),
        (false, false) => {
            let mut nodes = ra.nodes.clone();
            let mut back = reversed(rb).nodes;
            // Straight joins at both ends of the column.
            if let Some(n) = nodes.first_mut() {
                n.h_in = None;
            }
            if let Some(n) = nodes.last_mut() {
                n.h_out = None;
            }
            if let Some(n) = back.first_mut() {
                n.h_in = None;
            }
            if let Some(n) = back.last_mut() {
                n.h_out = None;
            }
            nodes.extend(back);
            Some(Path { subpaths: vec![SubPath { nodes, closed: true }] })
        }
        _ => None,
    }
}

// ----- stitches -------------------------------------------------------------------------------

/// Stitch lines as open subpaths: a line runs from the needle position through consecutive
/// stitches; jumps and trims break it. `cur` carries the needle position across calls.
fn stitch_lines(cmds: impl Iterator<Item = StitchCmd>, cur: &mut Option<Point>) -> Path {
    let mut out = Path::new();
    let mut line: Vec<Point> = Vec::new();
    let flush = |line: &mut Vec<Point>, out: &mut Path| {
        if line.len() >= 2 {
            out.subpaths
                .push(SubPath { nodes: line.iter().copied().map(PathNode::corner).collect(), closed: false });
        }
        line.clear();
    };
    for c in cmds {
        let p = c.pos();
        match c.kind {
            CmdKind::Stitch => {
                if !p.is_finite() {
                    continue;
                }
                if line.is_empty()
                    && let Some(q) = *cur
                {
                    line.push(q);
                }
                line.push(p);
                *cur = Some(p);
            }
            CmdKind::Jump => {
                flush(&mut line, &mut out);
                if p.is_finite() {
                    *cur = Some(p);
                }
            }
            CmdKind::Trim | CmdKind::End | CmdKind::ColorChange => flush(&mut line, &mut out),
            CmdKind::Stop => {}
        }
    }
    flush(&mut line, &mut out);
    out
}

fn stitch_groups(pattern: &StitchPattern) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut cur = None;
    let mut block = 0usize;
    let mut start = 0usize;
    let cmds = &pattern.commands;
    for i in 0..=cmds.len() {
        let end = i == cmds.len();
        if !end && cmds[i].kind != CmdKind::ColorChange {
            continue;
        }
        let lines = stitch_lines(cmds[start..i].iter().copied(), &mut cur);
        if !lines.subpaths.is_empty() {
            let thread = pattern.threads.get(block);
            let label = thread_label(thread);
            groups.push(Group {
                key: format!("c{}", block + 1),
                name: if label.is_empty() {
                    format!("Colour {}", block + 1)
                } else {
                    format!("{}. {label}", block + 1)
                },
                color: thread.map_or(Rgb::new(0, 0, 0), |t| t.color),
                thread: label,
                items: vec![Item { path: lines, paint: Paint::Stroke(STITCH_LINE_WIDTH_MM) }],
            });
        }
        block += 1;
        start = i + 1;
    }
    groups
}

// ----- appliqué pieces ------------------------------------------------------------------------

fn piece_groups(design: &Design, palette: &[Thread]) -> Vec<Group> {
    let mut out = Vec::new();
    for (i, o) in design.objects.iter().enumerate() {
        if !o.visible || !matches!(o.stitch, StitchKind::Applique(_)) {
            continue;
        }
        let rings = match &o.shape {
            Shape::Path { path } => split_closed(path.transform(&o.transform)).0,
            Shape::Column { rail_a, rail_b, .. } => {
                column_outline(&rail_a.transform(&o.transform), &rail_b.transform(&o.transform))
                    .unwrap_or_default()
            }
            _ => Path::new(),
        };
        if rings.subpaths.is_empty() {
            continue;
        }
        let thread = palette.get(o.thread);
        out.push(Group {
            key: format!("p{}", out.len() + 1),
            name: object_name(o, i),
            color: thread.map_or(Rgb::new(0, 0, 0), |t| t.color),
            thread: thread_label(thread),
            items: vec![Item { path: rings, paint: Paint::Stroke(CUT_LINE_WIDTH_MM) }],
        });
    }
    out
}

// ----- SVG ------------------------------------------------------------------------------------

/// Format a number for SVG / DXF: at most 4 decimals, no trailing zeros, no `-0`.
pub(crate) fn num(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let mut s = format!("{v:.4}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" { "0".into() } else { s }
}

/// Escape text for XML content and attribute values; drops characters XML 1.0 forbids.
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(' '),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

/// A valid, readable XML id: `key-name` with only ASCII letters, digits, `-` and `_`.
fn xml_id(key: &str, name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() { key.to_string() } else { format!("{key}-{slug}") }
}

/// SVG path data of a path (absolute commands, cubic Béziers kept).
pub(crate) fn path_data(path: &Path) -> String {
    let mut d = String::new();
    for sp in &path.subpaths {
        let n = sp.nodes.len();
        if n == 0 {
            continue;
        }
        if !d.is_empty() {
            d.push(' ');
        }
        let _ = write!(d, "M{} {}", num(sp.nodes[0].p.x), num(sp.nodes[0].p.y));
        let count = if sp.closed && n > 1 { n } else { n - 1 };
        let mut last_cmd = 'M';
        for i in 0..count {
            let a = &sp.nodes[i];
            let b = &sp.nodes[(i + 1) % n];
            if a.h_out.is_none() && b.h_in.is_none() {
                // Closing straight segment: `Z` draws it.
                if sp.closed && i + 1 == n {
                    break;
                }
                if last_cmd != 'L' {
                    d.push_str(" L");
                    last_cmd = 'L';
                } else {
                    d.push(' ');
                }
                let _ = write!(d, "{} {}", num(b.p.x), num(b.p.y));
            } else {
                let c1 = a.h_out.unwrap_or(a.p);
                let c2 = b.h_in.unwrap_or(b.p);
                if last_cmd != 'C' {
                    d.push_str(" C");
                    last_cmd = 'C';
                } else {
                    d.push(' ');
                }
                let _ = write!(
                    d,
                    "{} {} {} {} {} {}",
                    num(c1.x),
                    num(c1.y),
                    num(c2.x),
                    num(c2.y),
                    num(b.p.x),
                    num(b.p.y)
                );
            }
        }
        if sp.closed {
            d.push_str(" Z");
        }
    }
    d
}

fn write_svg(groups: &[Group], bounds: Rect, title: &str) -> String {
    let (w, h) = (bounds.width(), bounds.height());
    let mut s = String::new();
    s.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n");
    s.push_str("<!-- Created with Kasnak (AGPL-3.0-or-later embroidery software). Units: mm. -->\n");
    let _ = writeln!(
        s,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:inkscape=\"http://www.inkscape.org/namespaces/inkscape\" \
         version=\"1.1\" width=\"{}mm\" height=\"{}mm\" viewBox=\"{} {} {} {}\">",
        num(w),
        num(h),
        num(bounds.min.x),
        num(bounds.min.y),
        num(w),
        num(h)
    );
    let _ = writeln!(s, "  <title>{}</title>", xml_escape(title));
    let mut used: HashMap<String, usize> = HashMap::new();
    for g in groups {
        let mut id = xml_id(&g.key, &g.name);
        let n = used.entry(id.clone()).or_insert(0);
        *n += 1;
        if *n > 1 {
            let _ = write!(id, "-{n}");
        }
        let name = xml_escape(&g.name);
        let color = g.color.to_hex();
        let _ = writeln!(s, "  <g id=\"{id}\" data-name=\"{name}\" inkscape:label=\"{name}\">");
        let _ = writeln!(s, "    <title>{name}</title>");
        if !g.thread.is_empty() {
            let _ = writeln!(s, "    <desc>Thread: {}</desc>", xml_escape(&g.thread));
        }
        for (k, item) in g.items.iter().enumerate() {
            let style = match item.paint {
                Paint::Fill => format!("fill=\"{color}\" fill-rule=\"evenodd\" stroke=\"none\""),
                Paint::Stroke(width) => format!(
                    "fill=\"none\" stroke=\"{color}\" stroke-width=\"{}\" stroke-linejoin=\"round\" stroke-linecap=\"round\"",
                    num(width)
                ),
            };
            let _ = writeln!(
                s,
                "    <path id=\"{id}-{}\" inkscape:label=\"{name}\" {style} d=\"{}\"/>",
                k + 1,
                path_data(&item.path)
            );
        }
        s.push_str("  </g>\n");
    }
    s.push_str("</svg>\n");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(-0.00001), "0");
        assert_eq!(num(2.5), "2.5");
        assert_eq!(num(1.23456), "1.2346");
        assert_eq!(num(f64::NAN), "0");
        assert_eq!(num(-12.5), "-12.5");
    }

    #[test]
    fn ids() {
        assert_eq!(xml_id("o1", "Leaf  left!"), "o1-leaf-left");
        assert_eq!(xml_id("o2", "  "), "o2");
        assert_eq!(xml_id("o3", "Çiçek 2"), "o3-i-ek-2");
        assert_eq!(xml_escape("a<b & \"c\"\u{1}"), "a&lt;b &amp; &quot;c&quot;");
    }

    #[test]
    fn path_data_keeps_curves() {
        let d = path_data(&Path::rect(0.0, 0.0, 10.0, 5.0));
        assert_eq!(d, "M0 0 L10 0 10 5 0 5 Z");
        let d = path_data(&Path::ellipse(0.0, 0.0, 5.0, 5.0));
        assert!(d.starts_with("M5 0 C") && d.ends_with(" Z"), "{d}");
        assert_eq!(d.matches(' ').count(), 1 + 4 * 6 + 1, "{d}");
    }

    #[test]
    fn stitch_lines_break_at_jumps() {
        let cmds = [
            StitchCmd::new(0.0, 0.0, CmdKind::Jump),
            StitchCmd::new(1.0, 0.0, CmdKind::Stitch),
            StitchCmd::new(2.0, 0.0, CmdKind::Stitch),
            StitchCmd::new(2.0, 0.0, CmdKind::Trim),
            StitchCmd::new(5.0, 5.0, CmdKind::Jump),
            StitchCmd::new(6.0, 5.0, CmdKind::Stitch),
        ];
        let p = stitch_lines(cmds.into_iter(), &mut None);
        assert_eq!(p.subpaths.len(), 2);
        assert_eq!(p.subpaths[0].nodes.len(), 3, "starts at the jump target");
        assert_eq!(p.subpaths[1].nodes[0].p, Point::new(5.0, 5.0));
    }

    #[test]
    fn column_area() {
        let a = Path::polyline(&[Point::new(0.0, 0.0), Point::new(10.0, 0.0)], false);
        let b = Path::polyline(&[Point::new(0.0, 3.0), Point::new(10.0, 3.0)], false);
        let o = column_outline(&a, &b).unwrap();
        assert_eq!(o.subpaths.len(), 1);
        let pts: Vec<Point> = o.subpaths[0].nodes.iter().map(|n| n.p).collect();
        assert_eq!(
            pts,
            [Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(10.0, 3.0), Point::new(0.0, 3.0)]
        );
    }
}
