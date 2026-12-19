//! Test swatches (wave Z, D-66): copies of an object in a grid with one setting stepped,
//! each labelled. Pure: returns commands; see `EngineApi.makeSwatches` in packages/engine-api.

use crate::Engine;
use crate::generation::{GenEnv, generate};
use crate::geometry::{object_outlines_with, polylines_bounds};
use crate::profiles::machine_of;
use kasnak_core::{
    Affine, Command, Error, GlyphStitch, Object, ObjectId, Point, Rect, Result, RunParams, Shape, StitchKind,
    TextAlign, TextSpec,
};
use serde::{Deserialize, Serialize};

/// The setting stepped across the swatches (TS `SwatchOptions.param`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwatchParam {
    /// Satin, fill, contour, stipple and open-fill spacing (mm).
    Spacing,
    /// Run, fill, contour, stipple and open-fill stitch length (mm).
    StitchLength,
    /// Satin and fill pull compensation (mm; a satin's per-side values are replaced).
    PullComp,
    /// Width of a satin line (open path or `centre_line`), mm.
    Width,
    /// Stitch angle of satin (fixed angle), fill and open fill, degrees.
    Angle,
    /// Satin lean (degrees); not with a fixed satin angle.
    Lean,
}

/// Options of [`Engine::make_swatches`] (TS `SwatchOptions`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SwatchOptions {
    pub param: SwatchParam,
    pub from: f64,
    pub to: f64,
    /// Number of swatches (2–25).
    pub steps: u32,
    /// Swatches per row; `None` = as square as possible.
    #[serde(default)]
    pub columns: Option<u32>,
    /// Gap between swatches (mm); `None` = 5.
    #[serde(default)]
    pub gap_mm: Option<f64>,
    /// Label each swatch with its value; `None` = true.
    #[serde(default)]
    pub labels: Option<bool>,
}

/// Cap height of the value labels (mm).
const LABEL_MM: f64 = 3.0;
/// Space between a swatch and its label (mm).
const LABEL_GAP: f64 = 1.5;

impl Engine {
    /// Test swatches of object `id` (wave Z, D-66): `steps` copies laid out in a grid to the
    /// right of the design — or below it when the grid would not fit in the hoop's width —
    /// the chosen setting stepped evenly from `from` to `to`, each copy labelled underneath
    /// with its value as running-stitch text in the built-in stroke font. Pure: returns the
    /// `AddObject` commands (copy, label, copy, …) to apply as one batch.
    ///
    /// Errors (`Error::Invalid`): unknown object; `steps` outside 2–25; non-finite values;
    /// a text object (it sews from its lettering settings); a setting that does not apply to
    /// the object's stitch type (e.g. `lean` on a fill, `width` on a closed satin shape).
    pub fn make_swatches(&self, id: ObjectId, opts: SwatchOptions) -> Result<Vec<Command>> {
        let _maths = self.maths();
        let design = self.design();
        let obj = design.object(id).ok_or_else(|| Error::Invalid(format!("no object {id}")))?;
        if !(2..=25).contains(&opts.steps) {
            return Err(Error::Invalid(format!("steps must be 2–25, got {}", opts.steps)));
        }
        if !opts.from.is_finite() || !opts.to.is_finite() {
            return Err(Error::Invalid("from and to must be numbers".into()));
        }
        if matches!(obj.shape, Shape::Text(_)) {
            return Err(Error::Invalid(
                "swatches need a stitched shape; text sews from its lettering settings".into(),
            ));
        }
        // Fails early, with the reason, when the setting does not apply.
        set_param(&mut obj.stitch.clone(), &obj.shape, opts.param, opts.from)?;
        let gap = opts.gap_mm.filter(|g| g.is_finite()).unwrap_or(5.0).clamp(0.0, 100.0);
        let labels = opts.labels.unwrap_or(true);
        let steps = opts.steps as usize;
        let cols = opts.columns.map_or((steps as f64).sqrt().ceil() as usize, |c| c as usize).clamp(1, steps);
        let (machine, fabric) = (machine_of(design), crate::fabric_of(design));
        let env = GenEnv {
            machine: &machine,
            fabric: &fabric,
            version: design.settings.defaults_version,
            assets: Some(&self.assets),
            motifs: &design.motifs,
            hidden: None,
        };

        let values: Vec<f64> =
            (0..steps).map(|i| opts.from + (opts.to - opts.from) * i as f64 / (steps - 1) as f64).collect();
        // Each stepped copy, unmoved, with its sewn bounds (width, pull and angle change them).
        let copies: Vec<(Object, Rect)> = values
            .iter()
            .map(|&v| {
                let mut o = obj.clone();
                set_param(&mut o.stitch, &obj.shape, opts.param, v)?;
                let b = self.sewn_bounds(&o, &env);
                if b.is_empty() {
                    return Err(Error::Invalid("the object has no geometry to copy".into()));
                }
                Ok((o, b))
            })
            .collect::<Result<_>>()?;
        // Labels at the origin, measured, so they can be centred under their swatch.
        let label_objs: Vec<Option<(Object, Rect)>> = values
            .iter()
            .map(|&v| {
                if !labels {
                    return None;
                }
                let spec = TextSpec {
                    text: format_value(v),
                    height_mm: LABEL_MM,
                    glyph_stitch: GlyphStitch::Run,
                    align: TextAlign::Center,
                    ..TextSpec::default()
                };
                let o = Object::new(Shape::Text(spec), StitchKind::Run(RunParams::default()), obj.thread)
                    .with_name(format!("Swatch label {}", format_value(v)));
                let b = self.sewn_bounds(&o, &env);
                (!b.is_empty()).then_some((o, b))
            })
            .collect();
        let max = |f: fn(&Rect) -> f64, v: &mut dyn Iterator<Item = &Rect>| v.map(f).fold(0.0, f64::max);
        let copy_h = max(Rect::height, &mut copies.iter().map(|c| &c.1));
        let label_h = max(Rect::height, &mut label_objs.iter().flatten().map(|l| &l.1));
        let cell_w = max(
            Rect::width,
            &mut copies.iter().map(|c| &c.1).chain(label_objs.iter().flatten().map(|l| &l.1)),
        );
        let cell_h = copy_h + if label_h > 0.0 { LABEL_GAP + label_h } else { 0.0 };
        let grid_w = cols as f64 * cell_w + (cols - 1) as f64 * gap;

        // Right of the design; below it when the hoop is too narrow for that.
        let db = design
            .objects
            .iter()
            .filter(|o| o.visible && !o.guide)
            .map(|o| self.sewn_bounds(o, &env))
            .filter(|b| !b.is_empty())
            .fold(copies[0].1, |a, b| a.union(&b));
        // The hoop is centred on the design origin.
        let fits = self.hoop().is_none_or(|h| db.max.x + gap + grid_w <= h.width / 2.0);
        let origin =
            if fits { Point::new(db.max.x + gap, db.min.y) } else { Point::new(db.min.x, db.max.y + gap) };

        let mut out = Vec::with_capacity(steps * 2);
        for (i, ((copy, cb), label)) in copies.into_iter().zip(label_objs).enumerate() {
            let (r, c) = (i / cols, i % cols);
            let x = origin.x + c as f64 * (cell_w + gap);
            let y = origin.y + r as f64 * (cell_h + gap);
            let (dx, dy) = (x + (cell_w - cb.width()) / 2.0 - cb.min.x, y - cb.min.y);
            out.push(Command::AddObject {
                object: moved_copy(copy, values[i], opts.param, dx, dy),
                index: None,
            });
            if let Some((mut l, lb)) = label {
                let (lx, ly) = (x + cell_w / 2.0 - lb.center().x, y + copy_h + LABEL_GAP - lb.min.y);
                l.transform = Affine::translate(lx, ly);
                out.push(Command::AddObject { object: l, index: None });
            }
        }
        Ok(out)
    }

    /// Bounds of an object's stitches as the engine sews it (cached result when current, else
    /// generated), or of its outline when it does not generate.
    fn sewn_bounds(&self, o: &Object, env: &GenEnv) -> Rect {
        let cached = self
            .cache
            .get(&o.id)
            .filter(|e| e.object == *o)
            .and_then(|e| e.result.as_ref().ok().map(|s| s.bounds()));
        let b =
            cached.or_else(|| generate(o, env).ok().map(|g| g.stitches.bounds())).filter(|b| !b.is_empty());
        b.unwrap_or_else(|| {
            object_outlines_with(o, Some(&self.assets)).map_or(Rect::EMPTY, |p| polylines_bounds(&p))
        })
    }
}

/// `obj` (already stepped) with a new id, moved by `(dx, dy)` in design coordinates.
fn moved_copy(mut o: Object, v: f64, param: SwatchParam, dx: f64, dy: f64) -> Object {
    let shift = |p: Point| Point::new(p.x + dx, p.y + dy);
    o.id = ObjectId::new_v4();
    let base = if o.name.is_empty() { "Swatch".to_string() } else { o.name.clone() };
    o.name = format!("{base} ({} {})", param_name(param), format_value(v));
    o.transform = o.transform.then(&Affine::translate(dx, dy));
    o.entry = o.entry.map(shift);
    o.exit = o.exit.map(shift);
    for pin in &mut o.pins {
        pin.at = shift(pin.at);
    }
    o.visible = true;
    o.locked = false;
    o
}

/// The value as a label: up to two decimals, no trailing zeros.
fn format_value(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Set `param` to `v` in `stitch`, or say why it does not apply.
fn set_param(stitch: &mut StitchKind, shape: &Shape, param: SwatchParam, v: f64) -> Result<()> {
    use StitchKind as K;
    use SwatchParam as P;
    let satin_line = match shape {
        Shape::Path { path } => !path.is_closed(),
        Shape::Points { .. } | Shape::Stitches { .. } => true,
        _ => false,
    };
    match (param, stitch) {
        (P::Spacing, K::Satin(s)) => s.spacing = v,
        (P::Spacing, K::Fill(f)) => f.spacing = v,
        (P::Spacing, K::Contour(c)) => c.spacing = v,
        (P::Spacing, K::Stipple(s)) => s.spacing = v,
        (P::Spacing, K::OpenFill(f)) => f.spacing = v,
        (P::StitchLength, K::Run(r)) => r.length = v,
        (P::StitchLength, K::Fill(f)) => f.stitch_length = v,
        (P::StitchLength, K::Contour(c)) => c.stitch_length = v,
        (P::StitchLength, K::Stipple(s)) => s.stitch_length = v,
        (P::StitchLength, K::OpenFill(f)) => f.stitch_length = v,
        (P::PullComp, K::Satin(s)) => {
            s.pull_comp = v;
            s.pull_comp_sides = None;
        }
        (P::PullComp, K::Fill(f)) => f.pull_comp = v,
        (P::Width, K::Satin(s)) if satin_line || (s.centre_line && matches!(shape, Shape::Path { .. })) => {
            s.width = v
        }
        (P::Width, K::Satin(_)) => {
            return Err(Error::Invalid(
                "width applies only to satin lines (open paths or centre-line borders); this satin takes its width from its shape".into(),
            ));
        }
        (P::Angle, K::Satin(s)) => s.angle_deg = Some(v),
        (P::Angle, K::Fill(f)) => f.angle_deg = v,
        (P::Angle, K::OpenFill(f)) => f.angle_deg = v,
        (P::Lean, K::Satin(s)) if s.angle_deg.is_none() => s.lean_deg = v,
        (P::Lean, K::Satin(_)) => {
            return Err(Error::Invalid("lean is ignored while the satin has a fixed stitch angle".into()));
        }
        (param, stitch) => {
            return Err(Error::Invalid(format!(
                "the {} setting does not apply to {} objects",
                param_name(param),
                kind_name(stitch)
            )));
        }
    }
    Ok(())
}

fn param_name(p: SwatchParam) -> &'static str {
    match p {
        SwatchParam::Spacing => "spacing",
        SwatchParam::StitchLength => "stitch length",
        SwatchParam::PullComp => "pull compensation",
        SwatchParam::Width => "width",
        SwatchParam::Angle => "angle",
        SwatchParam::Lean => "lean",
    }
}

fn kind_name(k: &StitchKind) -> &'static str {
    match k {
        StitchKind::Run(_) => "running stitch",
        StitchKind::Satin(_) => "satin",
        StitchKind::Fill(_) => "fill",
        StitchKind::Contour(_) => "contour fill",
        StitchKind::Applique(_) => "appliqué",
        StitchKind::Stipple(_) => "stipple",
        StitchKind::Cross(_) => "cross-stitch",
        StitchKind::OpenFill(_) => "open fill",
        StitchKind::MotifRun(_) => "motif run",
        StitchKind::MotifFill(_) => "motif fill",
        StitchKind::Tartan(_) => "tartan",
        StitchKind::Ripple(_) => "ripple fill",
        StitchKind::Manual => "manual",
        StitchKind::Imported => "imported",
    }
}
