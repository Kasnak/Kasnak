//! `digitize_image`: a picture becomes embroidery, with the app's own auto-digitizer
//! ([`kasnak_engine::Engine::auto_digitize`]) and the defaults of its panel.
//!
//! The picture comes from a file (only where file tools are on), from the call itself (base64) or
//! from the open design (its tracing image): a server without file tools reads no file.

use crate::defs::files_enabled;
use crate::diff::diff_commands;
use crate::exec::{Ctx, Outcome, error_text, read_file};
use crate::params::{PKind, boolean, coerce, number};
use crate::summary::{round1, short_id};
use kasnak_core::{Command, Rect};
use kasnak_engine::{AutoDigitizeOptions, CropRect};
use serde_json::{Map, Value, json};
use std::sync::Arc;

/// Styles of the auto-digitizer.
pub(crate) const PICTURE_STYLES: [&str; 5] = ["auto", "logo", "illustration", "photo", "portrait"];

/// Is `name` a picture file by its ending?
pub(crate) fn is_picture(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif")
}

fn given<'a>(args: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    args.get(key).filter(|v| !v.is_null())
}

impl Ctx<'_> {
    /// The picture's bytes: `path`, `image_base64`, or the design's tracing image.
    fn picture_bytes(&self, args: &Map<String, Value>) -> Result<Arc<Vec<u8>>, String> {
        let text = |k: &str| given(args, k).map(|v| v.as_str().map(str::trim).unwrap_or_default());
        match (text("path"), text("image_base64")) {
            (Some(_), Some(_)) => Err("give path or image_base64, not both".into()),
            (Some(path), None) if files_enabled(&self.options) => Ok(Arc::new(read_file(path)?)),
            (None, Some(data)) => {
                use base64::Engine as _;
                // A data URL (`data:image/png;base64,…`) and line breaks are fine.
                let data = if data.starts_with("data:") {
                    data.split_once(',').map_or("", |(_, d)| d)
                } else {
                    data
                };
                let data: String = data.split_ascii_whitespace().collect();
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(data)
                    .map_err(|e| format!("image_base64 is not valid base64: {e}"))?;
                Ok(Arc::new(bytes))
            }
            // (`check_args` refuses `path` where files are off.)
            _ => {
                let Some(backdrop) = &self.design().backdrop else {
                    let how = if files_enabled(&self.options) { "give path or" } else { "give" };
                    return Err(format!(
                        "no picture: {how} image_base64, or ask the user to add the picture to the design as the \
                         tracing image and call digitize_image again"
                    ));
                };
                self.engine.asset(&backdrop.asset).ok_or_else(|| {
                    "the design's tracing image is missing; ask the user to add it again".to_string()
                })
            }
        }
    }

    fn picture_options(
        &self,
        args: &Map<String, Value>,
        notes: &mut Vec<String>,
    ) -> Result<AutoDigitizeOptions, String> {
        // The app's defaults: automatic colours, 80 % of the hoop but at most 100 mm wide.
        let mut o = AutoDigitizeOptions {
            width_mm: (self.engine.hoop().map_or(100.0, |h| h.width) * 0.8).min(100.0).round(),
            max_colors: 0,
            ..Default::default()
        };
        let mut num = |key: &str, kind: PKind| -> Result<Option<f64>, String> {
            given(args, key).map_or(Ok(None), |v| Ok(coerce(key, kind, v, notes)?.as_f64()))
        };
        if let Some(w) = num("width_mm", PKind::F(5.0, 2000.0))? {
            o.width_mm = w;
        }
        o.height_mm = num("height_mm", PKind::F(5.0, 2000.0))?;
        if let Some(n) = num("max_colors", PKind::I(1, 32))? {
            o.max_colors = n as usize;
        }
        if let Some(d) = num("detail", PKind::Frac(0.0, 1.0))? {
            o.detail = d;
        }
        if let Some(a) = num("min_region_mm2", PKind::F(0.0, 1000.0))? {
            o.min_region_mm2 = a;
        }
        o.portrait_detail = num("portrait_detail", PKind::I(1, 5))?.map(|d| d as u8);
        if let Some(v) = given(args, "style") {
            let style = coerce("style", PKind::Enum(&PICTURE_STYLES), v, notes)?;
            o.style = serde_json::from_value(style).map_err(|e| e.to_string())?;
        }
        for (key, slot) in [("remove_background", &mut o.remove_background), ("outlines", &mut o.outlines)] {
            if let Some(v) = given(args, key) {
                *slot = boolean(v).ok_or_else(|| format!("{key} must be true or false"))?;
            }
        }
        if let Some(v) = given(args, "thread_chart") {
            let id = v.as_str().map(str::trim).unwrap_or_default();
            o.thread_chart = Some(self.engine.thread_chart(id).ok_or_else(|| self.unknown_chart(id))?.id);
        }
        if let Some(v) = given(args, "crop") {
            let side: Vec<f64> =
                v.as_array().map(|a| a.iter().filter_map(number).collect()).unwrap_or_default();
            let [x, y, width, height] = side[..] else {
                return Err("crop must be [x, y, width, height] in pixels of the picture".into());
            };
            o.crop = Some(CropRect { x, y, width, height });
        }
        Ok(o)
    }

    pub(crate) fn digitize_image(&mut self, args: &Map<String, Value>) -> Outcome {
        let mut notes = Vec::new();
        let options = self.picture_options(args, &mut notes)?;
        let picture = self.picture_bytes(args)?;
        let before = self.design().clone();
        let ids = self
            .engine
            .auto_digitize(&picture, &options)
            .map_err(|e| format!("could not digitize the picture: {}", error_text(&e)))?;
        let commands = diff_commands(&before, self.design());
        self.applied = Some(Command::Batch { commands, label: "Auto-digitize image".into() });

        let d = self.design();
        let new: Vec<_> = ids.iter().filter_map(|id| d.object(*id)).collect();
        let mut threads: Vec<usize> = new.iter().map(|o| o.thread).collect();
        threads.sort_unstable();
        threads.dedup();
        let threads: Vec<Value> = threads
            .iter()
            .filter_map(|i| {
                d.palette
                    .get(*i)
                    .map(|t| json!({"palette_index": i, "color": t.color.to_hex(), "name": t.name}))
            })
            .collect();
        self.changes.push(format!(
            "Digitized a picture: {} object{} in {} thread{}",
            new.len(),
            if new.len() == 1 { "" } else { "s" },
            threads.len(),
            if threads.len() == 1 { "" } else { "s" }
        ));
        let len = self.id_len();
        let added: Vec<String> = ids.iter().map(|id| short_id(*id, len)).collect();
        let bounds = self.engine.object_bounds().map_err(|e| error_text(&e))?;
        let size = bounds.iter().filter(|(id, _)| ids.contains(id)).fold(Rect::EMPTY, |r, (_, b)| r.union(b));
        let over = self.engine.thread_stacks().map_err(|e| error_text(&e))?.len();
        Ok((
            json!({"ok": true, "added": added, "threads": threads,
                "size_mm": [round1(size.width()), round1(size.height())],
                "spots_over_6_thread_layers": over, "notes": notes}),
            None,
        ))
    }
}
