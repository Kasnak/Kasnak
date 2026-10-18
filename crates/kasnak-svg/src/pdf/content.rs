//! Content stream interpretation (ISO 32000-1 §8): graphics state, path construction and
//! painting, colours, Form XObjects, shadings and optional content. Painted paths become
//! [`RawShape`]s in design millimetres for the shared classification pipeline.

use super::color::{ColorSpace, parse_cs, shading_rgb};
use super::doc::Doc;
use super::parse::{Dict, Lexer, Obj, Parser, Tok, is_white};
use crate::convert::{MAX_NODES, MAX_SHAPES, PaintKind, RawShape, classify_nodes, close, push_cubic};
use kasnak_core::{Affine, Error, Path, PathNode, Point, Rect, Result, Rgb, SubPath};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Most content operators executed in one import (Form XObjects included).
pub(crate) const MAX_OPERATORS: usize = 20_000_000;
/// Deepest Form XObject / tiling pattern nesting.
const MAX_FORM_DEPTH: usize = 32;
/// Deepest `q` nesting.
const MAX_GSTATE_DEPTH: usize = 4096;
/// Most operands kept for one operator (garbage protection).
const MAX_OPERANDS: usize = 256;
/// Width given to "thinnest possible" strokes (line width 0), mm.
pub(crate) const HAIRLINE_MM: f64 = 0.1;
/// A shape reaching this far (mm) outside its clip region gets "(clip ignored)".
const CLIP_TOLERANCE_MM: f64 = 0.5;

/// Colour state for fills or strokes.
#[derive(Debug, Clone)]
struct ColorState {
    space: Rc<ColorSpace>,
    /// `None` = paints nothing.
    rgb: Option<Rgb>,
}

impl ColorState {
    fn black() -> Self {
        ColorState { space: Rc::new(ColorSpace::Gray), rgb: Some(Rgb::new(0, 0, 0)) }
    }
}

#[derive(Debug, Clone)]
struct GState {
    ctm: Affine,
    fill: ColorState,
    stroke: ColorState,
    line_width: f64,
    fill_alpha: f64,
    stroke_alpha: f64,
    /// Bounding box of the clip region (design mm); `None` = unclipped.
    clip: Option<Rect>,
    /// The last clip path (for `sh`), with its even-odd flag.
    clip_path: Option<Rc<(Path, bool)>>,
}

/// Import counters (for messages).
#[derive(Debug, Default)]
pub(crate) struct Stats {
    pub text: usize,
    pub images: usize,
    pub nodes: usize,
    pub ops: usize,
}

/// Path under construction (design mm).
#[derive(Default)]
struct Builder {
    done: Vec<SubPath>,
    cur: Option<SubPath>,
    start: Option<Point>,
    last: Option<Point>,
}

impl Builder {
    fn finish(&mut self) {
        if let Some(sp) = self.cur.take()
            && sp.nodes.len() >= 2
        {
            self.done.push(sp);
        }
    }

    fn ensure(&mut self, fallback: Point) -> &mut SubPath {
        if self.cur.is_none() {
            let p = self.last.unwrap_or(fallback);
            self.cur = Some(SubPath { nodes: vec![PathNode::corner(p)], closed: false });
            self.start = Some(p);
        }
        self.cur.as_mut().expect("just set")
    }

    fn move_to(&mut self, p: Point) {
        self.finish();
        self.cur = Some(SubPath { nodes: vec![PathNode::corner(p)], closed: false });
        self.start = Some(p);
        self.last = Some(p);
    }

    fn line_to(&mut self, p: Point) {
        let sp = self.ensure(p);
        if !sp.nodes.last().is_some_and(|l| l.p.dist(p) < 1e-9 && l.h_out.is_none()) {
            sp.nodes.push(PathNode::corner(p));
        }
        self.last = Some(p);
    }

    fn curve_to(&mut self, c1: Point, c2: Point, p: Point) {
        let sp = self.ensure(c1);
        push_cubic(sp, c1, c2, p);
        self.last = Some(p);
    }

    fn close(&mut self) {
        if let Some(mut sp) = self.cur.take() {
            close(&mut sp);
            if sp.nodes.len() >= 2 {
                self.done.push(sp);
            }
        }
        self.last = self.start;
    }

    fn take(&mut self) -> Path {
        self.finish();
        self.start = None;
        let mut subpaths: Vec<SubPath> = std::mem::take(&mut self.done)
            .into_iter()
            .filter(|s| {
                s.nodes.iter().all(|n| {
                    n.p.is_finite()
                        && n.h_in.is_none_or(|h| h.is_finite())
                        && n.h_out.is_none_or(|h| h.is_finite())
                })
            })
            .collect();
        for sp in &mut subpaths {
            classify_nodes(sp);
        }
        Path { subpaths }
    }
}

fn intersect(a: Option<Rect>, b: Rect) -> Rect {
    match a {
        None => b,
        Some(a) => Rect {
            min: Point::new(a.min.x.max(b.min.x), a.min.y.max(b.min.y)),
            max: Point::new(a.max.x.min(b.max.x), a.max.y.min(b.max.y)),
        },
    }
}

fn num(o: &Obj) -> f64 {
    o.as_f64().unwrap_or(0.0)
}

fn matrix(o: Option<&Obj>) -> Affine {
    let v: Vec<f64> = o.and_then(|o| o.as_array()).map(|a| a.iter().map(num).collect()).unwrap_or_default();
    if v.len() == 6 && v.iter().all(|x| x.is_finite()) {
        Affine([v[0], v[1], v[2], v[3], v[4], v[5]])
    } else {
        Affine::IDENTITY
    }
}

/// The interpreter for one import.
pub(crate) struct Interp<'d, 'a> {
    pub doc: &'d mut Doc<'a>,
    pub shapes: Vec<RawShape>,
    pub stats: Stats,
    hidden: HashSet<u32>,
    element: usize,
    cs_cache: HashMap<u32, Rc<ColorSpace>>,
    pattern_cache: HashMap<u32, Option<Rgb>>,
    /// Decoded Form XObject content by object number (symbols are often reused).
    form_cache: HashMap<u32, Rc<Vec<u8>>>,
    active: Vec<u32>,
}

impl<'d, 'a> Interp<'d, 'a> {
    pub fn new(doc: &'d mut Doc<'a>, hidden: HashSet<u32>) -> Self {
        Interp {
            doc,
            shapes: Vec::new(),
            stats: Stats::default(),
            hidden,
            element: 0,
            cs_cache: HashMap::new(),
            pattern_cache: HashMap::new(),
            form_cache: HashMap::new(),
            active: Vec::new(),
        }
    }

    /// Run a page's content with `page_ctm` mapping default user space to design mm.
    pub fn run_page(&mut self, content: &[u8], resources: &Dict, page_ctm: Affine) -> Result<()> {
        let gs = GState {
            ctm: page_ctm,
            fill: ColorState::black(),
            stroke: ColorState::black(),
            line_width: 1.0,
            fill_alpha: 1.0,
            stroke_alpha: 1.0,
            clip: None,
            clip_path: None,
        };
        self.run(content, resources, gs, 0)
    }

    fn run(&mut self, content: &[u8], res: &Dict, mut gs: GState, depth: usize) -> Result<()> {
        let mut lex = Lexer::new(content, 0);
        let mut ops: Vec<Obj> = Vec::new();
        let mut stack: Vec<GState> = Vec::new();
        let mut path = Builder::default();
        let mut pending_clip: Option<bool> = None;
        // Marked content: depth, and the depth at which hidden content started.
        let mut mc_depth = 0usize;
        let mut hidden_from: Option<usize> = None;
        loop {
            let tok = match lex.next() {
                Ok(Some(t)) => t,
                Ok(None) => break,
                Err(_) => break, // garbage at the end of a stream: keep what we have
            };
            let op = match tok {
                Tok::Keyword(op) => op,
                Tok::Int(i) => {
                    ops.push(Obj::Int(i));
                    continue;
                }
                Tok::Real(r) => {
                    ops.push(Obj::Real(r));
                    continue;
                }
                Tok::Name(n) => {
                    ops.push(Obj::Name(n));
                    continue;
                }
                Tok::Str(s) => {
                    ops.push(Obj::Str(s));
                    continue;
                }
                t @ (Tok::ArrayOpen | Tok::DictOpen) => {
                    let mut p = Parser { lex: lex.clone(), refs: false };
                    let o = p.object_from(t, 0)?;
                    lex.pos = p.lex.pos;
                    ops.push(o);
                    if ops.len() > MAX_OPERANDS {
                        ops.remove(0);
                    }
                    continue;
                }
                Tok::ArrayClose | Tok::DictClose => continue,
            };
            if ops.len() > MAX_OPERANDS {
                let extra = ops.len() - MAX_OPERANDS;
                ops.drain(..extra);
            }
            self.stats.ops += 1;
            if self.stats.ops > MAX_OPERATORS {
                return Err(Error::Invalid(format!(
                    "the PDF is too complex (more than {MAX_OPERATORS} drawing operations)"
                )));
            }
            let visible = hidden_from.is_none();
            let n = |i: usize| ops.get(i).map_or(0.0, num);
            let pt = |gs: &GState, x: f64, y: f64| gs.ctm.apply(Point::new(x, y));
            match op {
                // --- graphics state
                b"q" => {
                    if stack.len() >= MAX_GSTATE_DEPTH {
                        return Err(Error::Invalid("PDF graphics states are nested too deeply".into()));
                    }
                    stack.push(gs.clone());
                }
                b"Q" => {
                    if let Some(s) = stack.pop() {
                        gs = s;
                    }
                }
                b"cm" if ops.len() >= 6 => {
                    let m = Affine([
                        n(ops.len() - 6),
                        n(ops.len() - 5),
                        n(ops.len() - 4),
                        n(ops.len() - 3),
                        n(ops.len() - 2),
                        n(ops.len() - 1),
                    ]);
                    if m.0.iter().all(|v| v.is_finite()) {
                        gs.ctm = m.then(&gs.ctm);
                    }
                }
                b"w" if !ops.is_empty() => gs.line_width = n(ops.len() - 1).abs(),
                b"gs" => {
                    if let Some(Obj::Name(name)) = ops.last() {
                        let ext = self.doc.get_dict(res, b"ExtGState")?;
                        let g = self.doc.get_dict(&ext, name)?;
                        if let Some(w) = g.get(b"LW").and_then(Obj::as_f64) {
                            gs.line_width = w.abs();
                        }
                        if let Some(a) = g.get(b"CA").and_then(Obj::as_f64) {
                            gs.stroke_alpha = a;
                        }
                        if let Some(a) = g.get(b"ca").and_then(Obj::as_f64) {
                            gs.fill_alpha = a;
                        }
                    }
                }
                // --- path construction
                b"m" if ops.len() >= 2 => path.move_to(pt(&gs, n(ops.len() - 2), n(ops.len() - 1))),
                b"l" if ops.len() >= 2 => path.line_to(pt(&gs, n(ops.len() - 2), n(ops.len() - 1))),
                b"c" if ops.len() >= 6 => {
                    let k = ops.len() - 6;
                    path.curve_to(
                        pt(&gs, n(k), n(k + 1)),
                        pt(&gs, n(k + 2), n(k + 3)),
                        pt(&gs, n(k + 4), n(k + 5)),
                    );
                }
                b"v" if ops.len() >= 4 => {
                    let k = ops.len() - 4;
                    let c2 = pt(&gs, n(k), n(k + 1));
                    let p = pt(&gs, n(k + 2), n(k + 3));
                    let c1 = path.last.unwrap_or(c2);
                    path.curve_to(c1, c2, p);
                }
                b"y" if ops.len() >= 4 => {
                    let k = ops.len() - 4;
                    let c1 = pt(&gs, n(k), n(k + 1));
                    let p = pt(&gs, n(k + 2), n(k + 3));
                    path.curve_to(c1, p, p);
                }
                b"h" => path.close(),
                b"re" if ops.len() >= 4 => {
                    let k = ops.len() - 4;
                    let (x, y, w, h) = (n(k), n(k + 1), n(k + 2), n(k + 3));
                    path.move_to(pt(&gs, x, y));
                    path.line_to(pt(&gs, x + w, y));
                    path.line_to(pt(&gs, x + w, y + h));
                    path.line_to(pt(&gs, x, y + h));
                    path.close();
                }
                // --- painting
                b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"n" => {
                    if matches!(op, b"s" | b"b" | b"b*") {
                        path.close();
                    }
                    let p = path.take();
                    let fill = match op {
                        b"f" | b"F" | b"B" | b"b" => Some(false),
                        b"f*" | b"B*" | b"b*" => Some(true),
                        _ => None,
                    };
                    let stroke = matches!(op, b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*");
                    if visible {
                        self.paint(&gs, &p, fill, stroke)?;
                    }
                    if let Some(eo) = pending_clip.take() {
                        let b = p.bounds();
                        gs.clip = Some(if b.is_empty() {
                            Rect::from_xywh(0.0, 0.0, 0.0, 0.0)
                        } else {
                            intersect(gs.clip, b)
                        });
                        gs.clip_path = Some(Rc::new((p, eo)));
                    }
                }
                b"W" => pending_clip = Some(false),
                b"W*" => pending_clip = Some(true),
                // --- colour
                b"g" | b"G" | b"rg" | b"RG" | b"k" | b"K" => {
                    let (space, count) = match op {
                        b"g" | b"G" => (ColorSpace::Gray, 1),
                        b"rg" | b"RG" => (ColorSpace::Rgb, 3),
                        _ => (ColorSpace::Cmyk, 4),
                    };
                    if ops.len() >= count {
                        let comps: Vec<f64> = ops[ops.len() - count..].iter().map(num).collect();
                        let state = ColorState { rgb: space.to_rgb(&comps), space: Rc::new(space) };
                        if op[0].is_ascii_lowercase() {
                            gs.fill = state;
                        } else {
                            gs.stroke = state;
                        }
                    }
                }
                b"cs" | b"CS" => {
                    if let Some(Obj::Name(name)) = ops.last() {
                        let space = self.color_space(res, name)?;
                        let state = ColorState { rgb: space.to_rgb(&space.initial()), space };
                        if op == b"cs" {
                            gs.fill = state;
                        } else {
                            gs.stroke = state;
                        }
                    }
                }
                b"sc" | b"scn" | b"SC" | b"SCN" => {
                    let fill = op[0] == b's';
                    let space = if fill { gs.fill.space.clone() } else { gs.stroke.space.clone() };
                    let rgb = if let ColorSpace::Pattern { base } = space.as_ref() {
                        match ops.last() {
                            Some(Obj::Name(name)) => {
                                let comps: Vec<f64> = ops.iter().filter_map(Obj::as_f64).collect();
                                self.pattern_color(res, name, base.as_deref(), &comps, depth)?
                            }
                            _ => None,
                        }
                    } else {
                        let k = space.components();
                        let comps: Vec<f64> = ops.iter().filter_map(Obj::as_f64).collect();
                        let comps = &comps[comps.len().saturating_sub(k)..];
                        space.to_rgb(comps)
                    };
                    let state = ColorState { space, rgb };
                    if fill {
                        gs.fill = state;
                    } else {
                        gs.stroke = state;
                    }
                }
                // --- shadings, XObjects
                b"sh" => {
                    if let (true, Some(Obj::Name(name)), Some(clip)) =
                        (visible, ops.last(), gs.clip_path.clone())
                    {
                        let shadings = self.doc.get_dict(res, b"Shading")?;
                        if let Some(s) = shadings.get(name).cloned()
                            && let Some(rgb) = shading_rgb(self.doc, &s).unwrap_or(None)
                        {
                            let mut g = gs.clone();
                            g.fill = ColorState { space: Rc::new(ColorSpace::Rgb), rgb: Some(rgb) };
                            // The clip path itself is the painted area; only outer clips count.
                            self.paint(&g, &clip.0, Some(clip.1), false)?;
                        }
                    }
                }
                b"Do" => {
                    if let (true, Some(Obj::Name(name))) = (visible, ops.last()) {
                        let name = name.clone();
                        self.do_xobject(res, &name, &gs, depth)?;
                    }
                }
                // --- text (not imported) and inline images
                b"Tj" | b"TJ" | b"'" | b"\"" => self.stats.text += 1,
                b"BI" => {
                    skip_inline_image(&mut lex);
                    self.stats.images += 1;
                }
                // --- marked content / optional content
                b"BMC" => mc_depth += 1,
                b"BDC" => {
                    mc_depth += 1;
                    if hidden_from.is_none()
                        && ops.len() >= 2
                        && matches!(ops[ops.len() - 2].as_name(), Some(b"OC" | b"Layer"))
                        && self.is_hidden(res, &ops[ops.len() - 1])?
                    {
                        hidden_from = Some(mc_depth);
                    }
                }
                b"EMC" => {
                    if hidden_from == Some(mc_depth) {
                        hidden_from = None;
                    }
                    mc_depth = mc_depth.saturating_sub(1);
                }
                _ => {}
            }
            ops.clear();
        }
        Ok(())
    }

    /// Add the fill and / or stroke of `path` as shapes.
    fn paint(&mut self, gs: &GState, path: &Path, fill: Option<bool>, stroke: bool) -> Result<()> {
        if path.subpaths.is_empty() {
            return Ok(());
        }
        let fill = fill.filter(|_| gs.fill_alpha > 0.0).zip(gs.fill.rgb);
        let stroke = stroke.then_some(()).filter(|_| gs.stroke_alpha > 0.0).and(gs.stroke.rgb);
        if fill.is_none() && stroke.is_none() {
            return Ok(());
        }
        let nodes: usize = path.subpaths.iter().map(|s| s.nodes.len()).sum();
        self.stats.nodes += nodes;
        if self.stats.nodes > MAX_NODES {
            return Err(Error::Invalid(format!("PDF is too complex (more than {MAX_NODES} path nodes)")));
        }
        self.element += 1;
        let bounds = path.bounds();
        let clipped = gs.clip.is_some_and(|c| {
            let c = c.inflate(CLIP_TOLERANCE_MM);
            c.is_empty()
                || bounds.min.x < c.min.x
                || bounds.min.y < c.min.y
                || bounds.max.x > c.max.x
                || bounds.max.y > c.max.y
        });
        let push = |kind: PaintKind, color: Rgb, shapes: &mut Vec<RawShape>| -> Result<()> {
            if shapes.len() >= MAX_SHAPES {
                return Err(Error::Invalid(format!("PDF has too many shapes (more than {MAX_SHAPES})")));
            }
            shapes.push(RawShape {
                name: None,
                path: path.clone(),
                kind,
                color,
                clipped,
                element: self.element,
            });
            Ok(())
        };
        if let Some((even_odd, c)) = fill {
            push(PaintKind::Fill { even_odd }, c, &mut self.shapes)?;
        }
        if let Some(c) = stroke {
            let scale = gs.ctm.determinant().abs().sqrt();
            let w = gs.line_width * scale;
            let width_mm = if w.is_finite() && w > 1e-6 { w } else { HAIRLINE_MM };
            push(PaintKind::Stroke { width_mm }, c, &mut self.shapes)?;
        }
        Ok(())
    }

    fn color_space(&mut self, res: &Dict, name: &[u8]) -> Result<Rc<ColorSpace>> {
        let builtin = match name {
            b"DeviceGray" | b"G" => Some(ColorSpace::Gray),
            b"DeviceRGB" | b"RGB" => Some(ColorSpace::Rgb),
            b"DeviceCMYK" | b"CMYK" => Some(ColorSpace::Cmyk),
            b"Pattern" => Some(ColorSpace::Pattern { base: None }),
            _ => None,
        };
        if let Some(b) = builtin {
            return Ok(Rc::new(b));
        }
        let spaces = self.doc.get_dict(res, b"ColorSpace")?;
        let Some(obj) = spaces.get(name).cloned() else { return Ok(Rc::new(ColorSpace::Gray)) };
        if let Obj::Ref(num, _) = obj
            && let Some(cs) = self.cs_cache.get(&num)
        {
            return Ok(cs.clone());
        }
        let cs = Rc::new(parse_cs(self.doc, &obj, 0).unwrap_or(ColorSpace::Gray));
        if let Obj::Ref(num, _) = obj {
            self.cs_cache.insert(num, cs.clone());
        }
        Ok(cs)
    }

    /// Colour of a pattern: shading average, the first colour a coloured tiling pattern
    /// paints, or the given components for an uncoloured one.
    fn pattern_color(
        &mut self,
        res: &Dict,
        name: &[u8],
        base: Option<&ColorSpace>,
        comps: &[f64],
        depth: usize,
    ) -> Result<Option<Rgb>> {
        let patterns = self.doc.get_dict(res, b"Pattern")?;
        let Some(pobj) = patterns.get(name).cloned() else { return Ok(None) };
        let key = if let Obj::Ref(n, _) = pobj { Some(n) } else { None };
        if let Some(k) = key
            && let Some(c) = self.pattern_cache.get(&k)
        {
            return Ok(*c);
        }
        let pat = self.doc.resolve(&pobj)?;
        let Some(d) = pat.as_dict().cloned() else { return Ok(None) };
        let rgb = match d.get(b"PatternType").and_then(Obj::as_i64) {
            Some(2) => match d.get(b"Shading") {
                Some(s) => shading_rgb(self.doc, s).unwrap_or(None),
                None => None,
            },
            _ if d.get(b"PaintType").and_then(Obj::as_i64) == Some(2) => {
                // Uncoloured: the colour comes with `scn` in the underlying space.
                return Ok(base.and_then(|b| b.to_rgb(&comps[comps.len().saturating_sub(b.components())..])));
            }
            _ => {
                // Coloured tiling pattern: run its content and take the first colour painted.
                if depth >= MAX_FORM_DEPTH || key.is_some_and(|k| self.active.contains(&k)) {
                    None
                } else {
                    let data = self.doc.stream_data(&pat)?;
                    let pres = match self.doc.get_key(&d, b"Resources")? {
                        Obj::Dict(r) => r,
                        _ => res.clone(),
                    };
                    let saved = self.shapes.len();
                    let saved_nodes = self.stats.nodes;
                    let gs = GState {
                        ctm: Affine::IDENTITY,
                        fill: ColorState::black(),
                        stroke: ColorState::black(),
                        line_width: 1.0,
                        fill_alpha: 1.0,
                        stroke_alpha: 1.0,
                        clip: None,
                        clip_path: None,
                    };
                    self.active.extend(key);
                    let r = self.run(&data, &pres, gs, depth + 1);
                    if key.is_some() {
                        self.active.pop();
                    }
                    let first = self.shapes.get(saved).map(|s| s.color);
                    self.shapes.truncate(saved);
                    self.stats.nodes = saved_nodes;
                    r?;
                    first
                }
            }
        };
        if let Some(k) = key {
            self.pattern_cache.insert(k, rgb);
        }
        Ok(rgb)
    }

    /// True if an `/OC` property list (OCG or membership dictionary) is off.
    fn is_hidden(&mut self, res: &Dict, prop: &Obj) -> Result<bool> {
        let r = match prop {
            Obj::Name(n) => {
                let props = self.doc.get_dict(res, b"Properties")?;
                props.get(n).cloned().unwrap_or(Obj::Null)
            }
            other => other.clone(),
        };
        self.ocg_hidden(&r)
    }

    fn ocg_hidden(&mut self, r: &Obj) -> Result<bool> {
        let Obj::Ref(num, _) = r else { return Ok(false) };
        if self.hidden.contains(num) {
            return Ok(true);
        }
        // Membership dictionary: hidden if all its groups are hidden (/AnyOn, the default).
        let d = self.doc.resolve(r)?;
        if let Some(d) = d.as_dict()
            && d.get(b"Type").and_then(Obj::as_name) == Some(b"OCMD")
        {
            let groups: Vec<u32> = match d.get(b"OCGs") {
                Some(Obj::Ref(n, _)) => vec![*n],
                Some(Obj::Array(a)) => {
                    a.iter().filter_map(|o| if let Obj::Ref(n, _) = o { Some(*n) } else { None }).collect()
                }
                _ => Vec::new(),
            };
            let policy = d.get(b"P").and_then(Obj::as_name).unwrap_or(b"AnyOn");
            let hidden = |g: &u32| self.hidden.contains(g);
            return Ok(!groups.is_empty()
                && match policy {
                    // Visible if all on / any off / all off / any on (the default).
                    b"AllOn" => groups.iter().any(hidden),
                    b"AnyOff" => groups.iter().all(|g| !hidden(g)),
                    b"AllOff" => groups.iter().any(|g| !hidden(g)),
                    _ => groups.iter().all(hidden),
                });
        }
        Ok(false)
    }

    fn do_xobject(&mut self, res: &Dict, name: &[u8], gs: &GState, depth: usize) -> Result<()> {
        let xobjects = self.doc.get_dict(res, b"XObject")?;
        let Some(xref) = xobjects.get(name).cloned() else { return Ok(()) };
        let key = if let Obj::Ref(n, _) = xref { Some(n) } else { None };
        if depth >= MAX_FORM_DEPTH || key.is_some_and(|k| self.active.contains(&k)) {
            return Ok(());
        }
        let obj = self.doc.resolve(&xref)?;
        let Some(d) = obj.as_dict().cloned() else { return Ok(()) };
        match d.get(b"Subtype").and_then(Obj::as_name) {
            Some(b"Form") => {
                if let Some(oc) = d.get(b"OC")
                    && self.ocg_hidden(oc)?
                {
                    return Ok(());
                }
                let m = matrix(d.get(b"Matrix"));
                let mut g = gs.clone();
                g.ctm = m.then(&gs.ctm);
                if let Some(bb) = d.get(b"BBox").and_then(Obj::as_array)
                    && bb.len() >= 4
                {
                    let (x0, y0, x1, y1) = (num(&bb[0]), num(&bb[1]), num(&bb[2]), num(&bb[3]));
                    let r = Rect::from_points(
                        [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].map(|(x, y)| g.ctm.apply(Point::new(x, y))),
                    );
                    if !r.is_empty() && r.min.is_finite() && r.max.is_finite() {
                        g.clip = Some(intersect(g.clip, r));
                    }
                }
                let fres = match self.doc.get_key(&d, b"Resources")? {
                    Obj::Dict(r) => r,
                    _ => res.clone(),
                };
                let data = match key.and_then(|k| self.form_cache.get(&k)) {
                    Some(d) => d.clone(),
                    None => {
                        let d = Rc::new(self.doc.stream_data(&obj)?);
                        if let Some(k) = key {
                            self.form_cache.insert(k, d.clone());
                        }
                        d
                    }
                };
                self.active.extend(key);
                let r = self.run(&data, &fres, g, depth + 1);
                if key.is_some() {
                    self.active.pop();
                }
                r
            }
            Some(b"Image") => {
                self.stats.images += 1;
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

/// Skip an inline image (`BI … ID <data> EI`); the lexer is just after `BI`.
fn skip_inline_image(lex: &mut Lexer) {
    // Dictionary up to ID.
    let mut len: Option<usize> = None;
    let mut last_key: Option<Vec<u8>> = None;
    loop {
        match lex.next() {
            Ok(Some(Tok::Keyword(b"ID"))) => break,
            Ok(Some(Tok::Name(k))) => last_key = Some(k),
            Ok(Some(Tok::Int(v))) => {
                if matches!(last_key.as_deref(), Some(b"L" | b"Length")) {
                    len = usize::try_from(v).ok();
                }
                last_key = None;
            }
            Ok(Some(_)) => last_key = None,
            _ => return,
        }
    }
    // One white-space byte after ID, then the data.
    let start = (lex.pos + 1).min(lex.data.len());
    if let Some(l) = len {
        lex.pos = start.saturating_add(l).min(lex.data.len());
        // Expect EI shortly after.
        let rest = &lex.data[lex.pos..];
        if let Some(p) = super::doc::find(&rest[..rest.len().min(64)], b"EI") {
            lex.pos += p + 2;
            return;
        }
    }
    // Search for white space + EI + (white space or end).
    let data = lex.data;
    let mut i = start;
    while i + 2 <= data.len() {
        if data[i] == b'E'
            && data.get(i + 1) == Some(&b'I')
            && i > start
            && is_white(data[i - 1])
            && data.get(i + 2).is_none_or(|&c| is_white(c))
        {
            lex.pos = i + 2;
            return;
        }
        i += 1;
    }
    lex.pos = data.len();
}
