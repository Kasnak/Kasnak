//! Walk the `usvg` tree and collect drawable shapes in millimetres.

use crate::prescan::Names;
use kasnak_core::{Affine, Error, NodeKind, Path, PathNode, Point, Result, Rgb, SubPath};
use usvg::tiny_skia_path::{self, PathSegment};
use usvg::{Group, Node, Paint, PaintOrder};

/// Millimetres per CSS pixel (96 dpi).
pub const MM_PER_PX: f64 = 25.4 / 96.0;

/// Maximum number of shapes (fill or stroke parts) in one import.
pub(crate) const MAX_SHAPES: usize = 20_000;
/// Maximum number of path nodes in one import.
pub(crate) const MAX_NODES: usize = 2_000_000;

/// How a shape is painted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PaintKind {
    /// Filled area.
    Fill { even_odd: bool },
    /// Stroked outline with this width (mm, before the user scale).
    Stroke { width_mm: f64 },
}

/// One drawable part of an SVG element (a fill or a stroke), in document order.
#[derive(Debug, Clone)]
pub(crate) struct RawShape {
    /// Name from the element's label/id (or the `<use>` that instantiated it), if any.
    pub name: Option<String>,
    /// Geometry in mm (SVG user space mapped through all transforms and the viewBox).
    pub path: Path,
    pub kind: PaintKind,
    pub color: Rgb,
    /// The element is inside a clip path or mask that was ignored.
    pub clipped: bool,
    /// Index of the SVG element (a fill and a stroke of one element share it).
    pub element: usize,
}

/// Counters for limits and notes.
#[derive(Debug, Default)]
pub(crate) struct Stats {
    pub nodes: usize,
    pub elements: usize,
    pub skipped_images: usize,
}

/// Inherited state while walking groups.
#[derive(Debug, Clone)]
struct Context {
    clipped: bool,
    opacity: f32,
    /// Name of the enclosing `<use>`, for content instantiated from `<defs>`.
    use_name: Option<String>,
}

/// Collect shapes from the whole tree (document order = sewing order).
pub(crate) fn collect(tree: &usvg::Tree, names: &Names) -> Result<(Vec<RawShape>, Stats)> {
    let mut out = Vec::new();
    let mut stats = Stats::default();
    let ctx = Context { clipped: false, opacity: 1.0, use_name: None };
    walk(tree.root(), names, &ctx, &mut out, &mut stats)?;
    Ok((out, stats))
}

fn walk(
    group: &Group,
    names: &Names,
    ctx: &Context,
    out: &mut Vec<RawShape>,
    stats: &mut Stats,
) -> Result<()> {
    for node in group.children() {
        match node {
            Node::Group(g) => {
                let opacity = ctx.opacity * g.opacity().get();
                if opacity <= 0.0 {
                    continue;
                }
                let use_name = if names.is_use(g.id()) {
                    names.get(g.id()).map(str::to_string).or_else(|| ctx.use_name.clone())
                } else {
                    ctx.use_name.clone()
                };
                let inner = Context {
                    clipped: ctx.clipped || g.clip_path().is_some() || g.mask().is_some(),
                    opacity,
                    use_name,
                };
                walk(g, names, &inner, out, stats)?;
            }
            Node::Path(p) => {
                if !p.is_visible() {
                    continue;
                }
                add_path(p, names, ctx, out, stats)?;
            }
            Node::Image(_) => stats.skipped_images += 1,
            // Text needs fonts; it is not imported (convert text to paths first).
            Node::Text(_) => {}
        }
    }
    Ok(())
}

fn add_path(
    p: &usvg::Path,
    names: &Names,
    ctx: &Context,
    out: &mut Vec<RawShape>,
    stats: &mut Stats,
) -> Result<()> {
    let ts = p.abs_transform();
    let to_mm = Affine([
        f64::from(ts.sx) * MM_PER_PX,
        f64::from(ts.ky) * MM_PER_PX,
        f64::from(ts.kx) * MM_PER_PX,
        f64::from(ts.sy) * MM_PER_PX,
        f64::from(ts.tx) * MM_PER_PX,
        f64::from(ts.ty) * MM_PER_PX,
    ]);
    let path = convert_path(p.data(), &to_mm);
    if path.subpaths.is_empty() {
        return Ok(());
    }
    let node_count: usize = path.subpaths.iter().map(|s| s.nodes.len()).sum();
    stats.nodes += node_count;
    if stats.nodes > MAX_NODES {
        return Err(Error::Invalid(format!("SVG is too complex (more than {MAX_NODES} path nodes)")));
    }
    stats.elements += 1;
    let element = stats.elements;

    let name = names.get(p.id()).map(str::to_string).or_else(|| ctx.use_name.clone());
    let fill = p
        .fill()
        .filter(|f| f.opacity().get() > 0.0)
        .map(|f| (PaintKind::Fill { even_odd: f.rule() == usvg::FillRule::EvenOdd }, paint_color(f.paint())));
    // Stroke width scales with the square root of the area scale (exact for uniform scales).
    let det = f64::from(ts.sx) * f64::from(ts.sy) - f64::from(ts.kx) * f64::from(ts.ky);
    let stroke_scale = det.abs().sqrt();
    let stroke = p.stroke().filter(|s| s.opacity().get() > 0.0).and_then(|s| {
        let w = f64::from(s.width().get()) * stroke_scale * MM_PER_PX;
        (w.is_finite() && w > 0.0).then_some((PaintKind::Stroke { width_mm: w }, paint_color(s.paint())))
    });

    let mut parts = Vec::with_capacity(2);
    parts.extend(fill);
    if let Some(s) = stroke {
        if p.paint_order() == PaintOrder::StrokeAndFill {
            parts.insert(0, s);
        } else {
            parts.push(s);
        }
    }
    for (kind, color) in parts {
        if out.len() >= MAX_SHAPES {
            return Err(Error::Invalid(format!("SVG has too many shapes (more than {MAX_SHAPES})")));
        }
        out.push(RawShape {
            name: name.clone(),
            path: path.clone(),
            kind,
            color,
            clipped: ctx.clipped,
            element,
        });
    }
    Ok(())
}

/// Average color of a paint: solid colors as-is, gradients averaged over their stops
/// (weighted by the offset range each stop covers), patterns by their first solid color.
pub(crate) fn paint_color(paint: &Paint) -> Rgb {
    match paint {
        Paint::Color(c) => Rgb::new(c.red, c.green, c.blue),
        Paint::LinearGradient(g) => average_stops(g.stops()),
        Paint::RadialGradient(g) => average_stops(g.stops()),
        Paint::Pattern(p) => first_color(p.root()).unwrap_or(Rgb::new(128, 128, 128)),
    }
}

fn first_color(group: &Group) -> Option<Rgb> {
    group.children().iter().find_map(|n| match n {
        Node::Group(g) => first_color(g),
        Node::Path(p) => p.fill().map(|f| f.paint()).or_else(|| p.stroke().map(|s| s.paint())).and_then(
            |paint| match paint {
                Paint::Pattern(_) => None,
                other => Some(paint_color(other)),
            },
        ),
        _ => None,
    })
}

fn average_stops(stops: &[usvg::Stop]) -> Rgb {
    let col = |s: &usvg::Stop| {
        let c = s.color();
        [f64::from(c.red), f64::from(c.green), f64::from(c.blue)]
    };
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return Rgb::new(0, 0, 0);
    };
    let mut sum = [0.0f64; 3];
    let mut add = |c: [f64; 3], w: f64| {
        for i in 0..3 {
            sum[i] += c[i] * w;
        }
    };
    // Constant color before the first and after the last stop, linear in between.
    let o0 = f64::from(first.offset().get()).clamp(0.0, 1.0);
    let o1 = f64::from(last.offset().get()).clamp(0.0, 1.0);
    add(col(first), o0);
    add(col(last), 1.0 - o1);
    for w in stops.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let span = (f64::from(b.offset().get()) - f64::from(a.offset().get())).max(0.0);
        let (ca, cb) = (col(a), col(b));
        add([(ca[0] + cb[0]) / 2.0, (ca[1] + cb[1]) / 2.0, (ca[2] + cb[2]) / 2.0], span);
    }
    let total = o0
        + (1.0 - o1)
        + stops.windows(2).map(|w| (w[1].offset().get() - w[0].offset().get()).max(0.0) as f64).sum::<f64>();
    if total <= 0.0 {
        let c = col(first);
        return Rgb::new(c[0] as u8, c[1] as u8, c[2] as u8);
    }
    let ch = |v: f64| (v / total).round().clamp(0.0, 255.0) as u8;
    Rgb::new(ch(sum[0]), ch(sum[1]), ch(sum[2]))
}

/// Convert a `tiny-skia` path to a Kasnak path through `t` (quadratic curves become cubic).
pub(crate) fn convert_path(data: &tiny_skia_path::Path, t: &Affine) -> Path {
    let tp = |p: tiny_skia_path::Point| t.apply(Point::new(f64::from(p.x), f64::from(p.y)));
    let mut subpaths: Vec<SubPath> = Vec::new();
    let mut cur: Option<SubPath> = None;
    let finish = |sp: Option<SubPath>, out: &mut Vec<SubPath>| {
        if let Some(sp) = sp
            && sp.nodes.len() >= 2
            && sp.nodes.iter().all(|n| n.p.is_finite())
        {
            out.push(sp);
        }
    };
    for seg in data.segments() {
        match seg {
            PathSegment::MoveTo(p) => {
                finish(cur.take(), &mut subpaths);
                cur = Some(SubPath { nodes: vec![PathNode::corner(tp(p))], closed: false });
            }
            PathSegment::LineTo(p) => {
                let sp = cur.get_or_insert_with(SubPath::default);
                let q = tp(p);
                if sp.nodes.last().is_some_and(|l| l.p.dist(q) < 1e-9 && l.h_out.is_none()) {
                    continue;
                }
                sp.nodes.push(PathNode::corner(q));
            }
            PathSegment::QuadTo(c, p) => {
                let sp = cur.get_or_insert_with(SubPath::default);
                let (c, q) = (tp(c), tp(p));
                let p0 = sp.nodes.last().map_or(c, |n| n.p);
                push_cubic(sp, p0.lerp(c, 2.0 / 3.0), q.lerp(c, 2.0 / 3.0), q);
            }
            PathSegment::CubicTo(c1, c2, p) => {
                let sp = cur.get_or_insert_with(SubPath::default);
                push_cubic(sp, tp(c1), tp(c2), tp(p));
            }
            PathSegment::Close => {
                if let Some(mut sp) = cur.take() {
                    close(&mut sp);
                    finish(Some(sp), &mut subpaths);
                }
            }
        }
    }
    finish(cur.take(), &mut subpaths);
    for sp in &mut subpaths {
        classify_nodes(sp);
    }
    Path { subpaths }
}

fn handle(h: Point, p: Point) -> Option<Point> {
    (h.dist(p) > 1e-9).then_some(h)
}

pub(crate) fn push_cubic(sp: &mut SubPath, c1: Point, c2: Point, p: Point) {
    if let Some(last) = sp.nodes.last_mut() {
        last.h_out = handle(c1, last.p);
    } else {
        sp.nodes.push(PathNode::corner(c1));
    }
    sp.nodes.push(PathNode { p, h_in: handle(c2, p), h_out: None, kind: NodeKind::Corner });
}

/// Mark closed; merge a final node that repeats the first one.
pub(crate) fn close(sp: &mut SubPath) {
    sp.closed = true;
    if sp.nodes.len() >= 3 {
        let first = sp.nodes[0].p;
        let last = sp.nodes[sp.nodes.len() - 1];
        if last.p.dist(first) < 1e-9 {
            sp.nodes[0].h_in = last.h_in;
            sp.nodes.pop();
        }
    }
}

/// Smooth / symmetric node kinds where both handles are collinear.
pub(crate) fn classify_nodes(sp: &mut SubPath) {
    for n in &mut sp.nodes {
        if let (Some(a), Some(b)) = (n.h_in, n.h_out) {
            let (va, vb) = (a - n.p, b - n.p);
            let (la, lb) = (va.length(), vb.length());
            if la > 0.0 && lb > 0.0 && va.cross(vb).abs() <= 1e-6 * la * lb && va.dot(vb) < 0.0 {
                n.kind =
                    if (la - lb).abs() <= 1e-6 * la.max(lb) { NodeKind::Symmetric } else { NodeKind::Smooth };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(svg: &str) -> usvg::Tree {
        usvg::Tree::from_str(svg, &usvg::Options::default()).unwrap()
    }

    #[test]
    fn rect_in_mm() {
        let t = tree(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96"><rect x="0" y="0" width="96" height="48" fill="red"/></svg>"#,
        );
        let (shapes, _) = collect(&t, &Names::default()).unwrap();
        assert_eq!(shapes.len(), 1);
        let b = shapes[0].path.bounds();
        assert!((b.width() - 25.4).abs() < 1e-4, "{b:?}");
        assert!((b.height() - 12.7).abs() < 1e-4);
        assert!(shapes[0].path.is_closed());
        assert_eq!(shapes[0].path.subpaths[0].nodes.len(), 4);
        assert_eq!(shapes[0].color, Rgb::new(255, 0, 0));
    }

    #[test]
    fn gradient_average() {
        let t = tree(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
              <linearGradient id="g"><stop offset="0" stop-color="#000000"/><stop offset="1" stop-color="#ffffff"/></linearGradient>
              <linearGradient id="h"><stop offset="0.5" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient>
              <rect width="10" height="5" fill="url(#g)"/><rect y="5" width="10" height="5" fill="url(#h)"/></svg>"##,
        );
        let (shapes, _) = collect(&t, &Names::default()).unwrap();
        assert_eq!(shapes[0].color, Rgb::new(128, 128, 128));
        // Red on [0, 0.5], red→blue on [0.5, 1]: 0.75 red, 0.25 blue.
        assert_eq!(shapes[1].color, Rgb::new(191, 0, 64));
    }

    #[test]
    fn circle_has_smooth_nodes() {
        let t = tree(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><circle cx="5" cy="5" r="4"/></svg>"#,
        );
        let (shapes, _) = collect(&t, &Names::default()).unwrap();
        let sp = &shapes[0].path.subpaths[0];
        assert!(sp.closed);
        assert_eq!(sp.nodes.len(), 4, "{sp:?}");
        assert!(sp.nodes.iter().all(|n| n.kind != NodeKind::Corner));
    }
}
