//! `render_preview`: the design, one hooping or the machine file itself as a picture; the whole of it
//! or a part, sewn or as thread layers. Also what a written machine file holds ([`file_facts`]).

use crate::exec::{Ctx, Outcome, error_text};
use crate::params::number;
use crate::summary::{round1, short_id};
use kasnak_core::{Point, Rect, Rgb, StitchPattern, Thread};
use kasnak_engine::{DensityGrid, ExportOptions, Format, RenderOptions, density_of};
use kasnak_render::RgbaImage;
use serde_json::{Map, Value, json};
use std::sync::Arc;

/// Free space around the objects of `ids` (mm).
const IDS_MARGIN: f64 = 2.0;

/// The layer view's colours: those of the app's density view (`packages/ui/src/shell/density.ts`) as
/// they look on white. (fewest layers, key in the legend, colour's name, colour)
const LAYER_COLOURS: [(u8, &str, &str, Rgb); 6] = [
    (1, "1", "teal", Rgb { r: 0xa9, g: 0xde, b: 0xdb }),
    (2, "2", "green", Rgb { r: 0xb7, g: 0xe1, b: 0x76 }),
    (3, "3", "yellow", Rgb { r: 0xfc, g: 0xdc, b: 0x5f }),
    (4, "4", "orange", Rgb { r: 0xfa, g: 0x94, b: 0x4d }),
    (5, "5-6", "red", Rgb { r: 0xe2, g: 0x4c, b: 0x4c }),
    (7, "7+", "purple = too thick", Rgb { r: 0x8d, g: 0x3c, b: 0xd4 }),
];

/// Paint the layers of `grid` over the whole picture (white where nothing is sewn); answers with the
/// most layers in the picture and where.
fn paint_layers(image: &mut RgbaImage, grid: &DensityGrid) -> (u8, Point) {
    let mut most = (0, Point::ZERO);
    let (scale, (ox, oy)) = (image.px_per_mm, image.origin_px);
    let width = image.width as usize;
    for (i, px) in image.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let at = |i: usize, o: f64| (i as f64 + 0.5 - o) / scale;
        let p = Point::new(at(i % width, ox), at(i / width, oy));
        let layers = grid.at_point(p);
        if layers > most.0 {
            let centre = |v: f64, o: f64| o + (((v - o) / grid.cell).floor() + 0.5) * grid.cell;
            most = (layers, Point::new(centre(p.x, grid.origin.x), centre(p.y, grid.origin.y)));
        }
        let c = LAYER_COLOURS.iter().rev().find(|c| layers >= c.0).map_or(Rgb::new(255, 255, 255), |c| c.3);
        *px = [c.r, c.g, c.b, 255];
    }
    most
}

/// What the machine finds in a file, from the file's own stitches (`threads` = the design's, in sewing
/// order, for formats without colours).
pub(crate) fn file_facts(format: Format, file: &StitchPattern, threads: &[Thread]) -> Value {
    let size = kasnak_render::needle_bounds(file);
    let mut v = json!({
        "stitches": file.stitch_count(), "color_changes": file.color_change_count(), "trims": file.trim_count(),
        "size_mm": [round1(size.width()), round1(size.height())],
    });
    if !format.stores_colors() {
        v["colors"] = json!("not stored in this format: tell the user the order in thread_order");
        let name = |t: &Thread| match t.color.to_hex() {
            hex if t.name.is_empty() || t.name == hex => hex,
            hex => format!("{} {hex}", t.name),
        };
        v["thread_order"] = json!(threads.iter().map(name).collect::<Vec<_>>());
    } else {
        v["colors"] = json!(file.threads.iter().map(|t| t.color.to_hex()).collect::<Vec<_>>());
    }
    v
}

impl Ctx<'_> {
    /// The machine file of the design, and the pattern read back from its bytes.
    pub(crate) fn machine_file(
        &mut self,
        format: Format,
        colorway: Option<usize>,
    ) -> Result<(Vec<u8>, StitchPattern), String> {
        if !format.can_write() {
            return Err(format!("{} files cannot be written", format.display_name()));
        }
        let bytes = self
            .engine
            .export_with(format, &ExportOptions { colorway })
            .map_err(|e| format!("could not export: {}", error_text(&e)))?;
        let read = kasnak_formats::read(format, &bytes).map_err(|e| {
            format!("the {} file could not be read back: {}", format.display_name(), error_text(&e))
        })?;
        Ok((bytes, read))
    }

    pub(crate) fn render_preview(&mut self, args: &Map<String, Value>) -> Outcome {
        let given = |k: &str| args.get(k).filter(|v| !v.is_null());
        let size = given("size_px").and_then(number).unwrap_or(768.0).clamp(256.0, 1024.0) as u32;
        let colorway = self.colorway_arg(given("colorway"), false)?;
        let layers = match given("view")
            .map(|v| v.as_str().unwrap_or_default().trim().to_ascii_lowercase())
            .as_deref()
        {
            None | Some("stitches") => false,
            Some("layers" | "density") => true,
            Some(_) => return Err("view must be stitches or layers".into()),
        };
        let mut info = json!({"image": "attached", "size_px": size});
        let mut fabrics = Vec::new();
        let pattern = match (given("hooping"), given("format")) {
            (Some(_), Some(_)) => return Err("give hooping or format, not both".into()),
            (Some(h), None) => {
                // HO-07: what one hooping sews, in hoop coordinates (its file, marks and basting).
                let n = self.design().hoopings.len();
                let k = number(h).filter(|k| *k >= 1.0 && k.fract() == 0.0 && (*k as usize) <= n).ok_or_else(
                    || match n {
                        0 => "the design has no hoopings".to_string(),
                        _ => format!("hooping must be 1–{n}"),
                    },
                )? as usize;
                let pattern = self.engine.hooping_pattern(k - 1).map_err(|e| error_text(&e))?;
                info["hooping"] = json!(k);
                info["stitches"] = json!(pattern.stitch_count());
                info["note"] = json!("hoop coordinates (origin = hoop centre)");
                pattern
            }
            (None, Some(f)) => {
                let name = f.as_str().unwrap_or_default().trim().trim_start_matches('.').to_ascii_lowercase();
                let format = Format::from_extension(&name)
                    .ok_or("format must be a machine format: dst, pes, jef, exp or vp3")?;
                let (_, mut file) = self.machine_file(format, colorway)?;
                let planned = self.engine.colorway_pattern(colorway).map_err(|e| error_text(&e))?;
                info["file"] = file_facts(format, &file, &planned.threads);
                info["note"] = json!(
                    "drawn from the stitches read back from the machine file, in the file's coordinates"
                );
                if !format.stores_colors() {
                    // (The reader makes up colours.)
                    file.threads = planned.threads.clone();
                }
                Arc::new(file)
            }
            (None, None) => {
                fabrics = self.engine.applique_fabrics();
                self.engine
                    .colorway_pattern(colorway)
                    .map_err(|e| format!("could not render the design: {}", error_text(&e)))?
            }
        };
        let region = match (given("region"), given("ids")) {
            (Some(_), Some(_)) => return Err("give region or ids, not both".into()),
            (Some(r), None) => {
                let v: Vec<f64> =
                    r.as_array().map(|a| a.iter().filter_map(number).collect()).unwrap_or_default();
                let [x0, y0, x1, y1] = v[..] else {
                    return Err("region must be [x0, y0, x1, y1] in mm".into());
                };
                Some(Rect::from_points([Point::new(x0, y0), Point::new(x1, y1)]))
            }
            (None, Some(ids)) => {
                if given("hooping").is_some() || given("format").is_some() {
                    return Err("ids zooms into the design; with hooping or format use region".into());
                }
                let ids = self.ids_from(Some(ids))?;
                let bounds = self.engine.object_bounds().map_err(|e| error_text(&e))?;
                let b = bounds
                    .iter()
                    .filter(|(id, _)| ids.contains(id))
                    .fold(Rect::EMPTY, |r, (_, b)| r.union(b));
                if b.is_empty() {
                    let len = self.id_len();
                    let list: Vec<String> = ids.iter().map(|id| short_id(*id, len)).collect();
                    return Err(format!("nothing to see: {} hidden or without stitches", list.join(", ")));
                }
                Some(b.inflate(IDS_MARGIN))
            }
            (None, None) => None,
        };
        let options = RenderOptions {
            width_px: size,
            height_px: size,
            background: Some(self.design().colorway_fabric(colorway).unwrap_or(Rgb::new(255, 255, 255))),
            colorway,
            ..Default::default()
        };
        let mut image = match region {
            Some(r) => kasnak_render::render_rgba_region(&pattern, &options, r, &fabrics),
            None => kasnak_render::render_rgba_with_fabrics(&pattern, &options, None, &fabrics),
        }
        .map_err(|e| format!("could not render the design: {}", error_text(&e)))?;
        if layers {
            let (most, at) = paint_layers(&mut image, &density_of(&pattern.commands, 1.0));
            let legend: Map<String, Value> =
                LAYER_COLOURS.iter().map(|(_, key, name, _)| (key.to_string(), json!(name))).collect();
            info["layers"] = json!({"legend": legend, "most": most, "most_at": [round1(at.x), round1(at.y)]});
        }
        let mm = |px: f64, o: f64| round1((px - o) / image.px_per_mm);
        let ((ox, oy), side) = (image.origin_px, f64::from(size));
        info["shown_mm"] = json!([mm(0.0, ox), mm(0.0, oy), mm(side, ox), mm(side, oy)]);
        info["px_per_mm"] = json!(round1(image.px_per_mm));
        let png = kasnak_render::encode_png(&image).map_err(|e| error_text(&e))?;
        Ok((info, Some(png)))
    }
}
