//! # kasnak-engine
//!
//! The facade every front end uses (owned by the **engine team**): the open document,
//! commands with undo/redo, per-object stitch caching and regeneration, planning, validation,
//! statistics, import/export and rendering.
//!
//! ## Frozen public API (do not change existing signatures without the PM; additions are fine)
//! See the `impl Engine` block below and `docs/contracts.md`.

use kasnak_core::defaults::{builtin_fabrics, builtin_machines, fabric_by_id, machine_by_id};
use kasnak_core::{
    CmdKind, Command, Design, Error, FabricProfile, MachineProfile, Object, ObjectId, ObjectStitches, Point,
    Polyline, Rect, Result, Shape, StitchCmd, StitchPattern, Thread,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

pub use kasnak_core as core;
pub use kasnak_formats::Format;
pub use kasnak_image::AutoDigitizeOptions;
pub use kasnak_render::RenderOptions;
pub use kasnak_svg::SvgImportOptions;
pub use kasnak_threads::ThreadChart;

/// Summary numbers for the status bar and production sheet.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DesignStats {
    pub object_count: usize,
    pub stitch_count: usize,
    pub jump_count: usize,
    pub trim_count: usize,
    pub color_changes: usize,
    pub stops: usize,
    pub thread_count: usize,
    pub width_mm: f64,
    pub height_mm: f64,
    /// Rough sewing time estimate in seconds.
    pub estimated_seconds: f64,
}

/// Severity of a validation finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

/// A validation finding (PLAN.md §6.14).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub severity: Severity,
    /// Stable machine-readable code, e.g. `"hoop_too_small"`.
    pub code: String,
    /// Human-readable English message.
    pub message: String,
    #[serde(default)]
    pub object: Option<ObjectId>,
    #[serde(default)]
    pub position: Option<Point>,
}

#[derive(Clone)]
struct HistoryEntry {
    design: Arc<Design>,
    label: String,
}

/// The document engine.
pub struct Engine {
    design: Arc<Design>,
    undo: Vec<HistoryEntry>,
    redo: Vec<HistoryEntry>,
    cache: HashMap<ObjectId, (u64, Arc<ObjectStitches>)>,
    pattern: Option<(u64, Arc<StitchPattern>)>,
    revision: u64,
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new()
    }
}

/// Maximum number of undo steps kept.
const MAX_UNDO: usize = 200;

impl Engine {
    /// Engine with a new empty design.
    pub fn new() -> Self {
        Engine::with_design(Design::new())
    }

    pub fn with_design(design: Design) -> Self {
        Engine {
            design: Arc::new(design),
            undo: Vec::new(),
            redo: Vec::new(),
            cache: HashMap::new(),
            pattern: None,
            revision: 1,
        }
    }

    // ----- document -------------------------------------------------------------------

    pub fn design(&self) -> &Design {
        &self.design
    }

    pub fn design_arc(&self) -> Arc<Design> {
        self.design.clone()
    }

    /// Increments on every document change (including undo/redo/load). Front ends use it to
    /// know when to refresh.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Replace the document with a new empty design and clear history.
    pub fn new_design(&mut self) {
        self.replace_document(Design::new());
    }

    fn replace_document(&mut self, design: Design) {
        self.design = Arc::new(design);
        self.undo.clear();
        self.redo.clear();
        self.cache.clear();
        self.pattern = None;
        self.revision += 1;
    }

    /// Apply a command as one undo step.
    pub fn apply(&mut self, cmd: Command) -> Result<()> {
        let label = cmd.label();
        let mut next = (*self.design).clone();
        apply_command(&mut next, cmd)?;
        let prev = std::mem::replace(&mut self.design, Arc::new(next));
        self.undo.push(HistoryEntry { design: prev, label });
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.revision += 1;
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|e| e.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|e| e.label.as_str())
    }

    pub fn undo(&mut self) -> bool {
        let Some(entry) = self.undo.pop() else { return false };
        let current = std::mem::replace(&mut self.design, entry.design);
        self.redo.push(HistoryEntry { design: current, label: entry.label });
        self.revision += 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(entry) = self.redo.pop() else { return false };
        let current = std::mem::replace(&mut self.design, entry.design);
        self.undo.push(HistoryEntry { design: current, label: entry.label });
        self.revision += 1;
        true
    }

    // ----- profiles -------------------------------------------------------------------

    /// All built-in machine profiles.
    pub fn machines() -> Vec<MachineProfile> {
        builtin_machines()
    }

    /// All built-in fabric profiles.
    pub fn fabrics() -> Vec<FabricProfile> {
        builtin_fabrics()
    }

    /// All built-in thread charts.
    pub fn thread_charts() -> Vec<ThreadChart> {
        kasnak_threads::builtin_charts()
    }

    /// Machine profile selected in the design settings (falls back to the default).
    pub fn machine(&self) -> MachineProfile {
        machine_by_id(&self.design.settings.machine).unwrap_or_else(|| builtin_machines().remove(0))
    }

    /// Fabric profile selected in the design settings (falls back to the default).
    pub fn fabric(&self) -> FabricProfile {
        fabric_by_id(&self.design.settings.fabric).unwrap_or_else(|| builtin_fabrics().remove(0))
    }

    // ----- stitches -------------------------------------------------------------------

    fn object_key(&self, object: &Object) -> u64 {
        let mut h = DefaultHasher::new();
        serde_json::to_string(object).unwrap_or_default().hash(&mut h);
        self.design.settings.machine.hash(&mut h);
        self.design.settings.fabric.hash(&mut h);
        h.finish()
    }

    /// Generated stitches of one object (cached).
    pub fn object_stitches(&mut self, id: ObjectId) -> Result<Arc<ObjectStitches>> {
        let object =
            self.design.object(id).cloned().ok_or_else(|| Error::Invalid(format!("no object {id}")))?;
        let key = self.object_key(&object);
        if let Some((k, s)) = self.cache.get(&id) {
            if *k == key {
                return Ok(s.clone());
            }
        }
        let machine = self.machine();
        let fabric = self.fabric();
        let stitches = Arc::new(generate_object(&object, &machine, &fabric)?);
        self.cache.insert(id, (key, stitches.clone()));
        Ok(stitches)
    }

    /// The complete planned stitch stream of the design (cached until the document changes).
    pub fn stitch_pattern(&mut self) -> Result<Arc<StitchPattern>> {
        if let Some((rev, p)) = &self.pattern {
            if *rev == self.revision {
                return Ok(p.clone());
            }
        }
        let ids: Vec<ObjectId> = self.design.objects.iter().filter(|o| o.visible).map(|o| o.id).collect();
        let mut generated = Vec::with_capacity(ids.len());
        for id in &ids {
            match self.object_stitches(*id) {
                Ok(s) => generated.push(s),
                Err(Error::NotImplemented(_)) | Err(Error::Unsupported(_)) => {}
                Err(e) => return Err(e),
            }
        }
        // Drop cache entries of deleted objects.
        let live: std::collections::HashSet<ObjectId> = self.design.objects.iter().map(|o| o.id).collect();
        self.cache.retain(|id, _| live.contains(id));
        let refs: Vec<&ObjectStitches> = generated.iter().map(|a| a.as_ref()).collect();
        let machine = self.machine();
        let fabric = self.fabric();
        let ctx = kasnak_plan::PlanContext { machine: &machine, fabric: &fabric };
        let pattern = Arc::new(kasnak_plan::plan(&self.design, &refs, &ctx)?);
        self.pattern = Some((self.revision, pattern.clone()));
        Ok(pattern)
    }

    /// Summary statistics.
    pub fn stats(&mut self) -> Result<DesignStats> {
        let p = self.stitch_pattern()?;
        let b = p.bounds();
        let stitches = p.stitch_count();
        // ~600 stitches/min + 8 s per trim + 20 s per color change/stop (rough home-machine figures).
        let secs = stitches as f64 / 10.0
            + p.trim_count() as f64 * 8.0
            + (p.color_change_count() + p.stop_count()) as f64 * 20.0;
        Ok(DesignStats {
            object_count: self.design.objects.len(),
            stitch_count: stitches,
            jump_count: p.jump_count(),
            trim_count: p.trim_count(),
            color_changes: p.color_change_count(),
            stops: p.stop_count(),
            thread_count: p.threads.len(),
            width_mm: b.width(),
            height_mm: b.height(),
            estimated_seconds: secs,
        })
    }

    /// Validation findings (PLAN.md §6.14).
    pub fn validate(&mut self) -> Result<Vec<Warning>> {
        let mut out = Vec::new();
        let p = self.stitch_pattern()?;
        let b = p.bounds();
        let machine = self.machine();
        if let Some(hoop_id) = &self.design.settings.hoop {
            if let Some(h) = machine.hoops.iter().find(|h| &h.id == hoop_id) {
                if b.width() > h.width || b.height() > h.height {
                    out.push(Warning {
                        severity: Severity::Error,
                        code: "hoop_too_small".into(),
                        message: format!(
                            "Design is {:.1} × {:.1} mm but the {} hoop is {:.0} × {:.0} mm.",
                            b.width(),
                            b.height(),
                            h.name,
                            h.width,
                            h.height
                        ),
                        object: None,
                        position: None,
                    });
                }
            }
        }
        Ok(out)
    }

    // ----- files ----------------------------------------------------------------------

    /// Load a `.kas` file (clears history).
    pub fn load_kas(&mut self, bytes: &[u8]) -> Result<()> {
        let design = kasnak_file::load_kas(bytes)?;
        self.replace_document(design);
        Ok(())
    }

    /// Save the design as `.kas` bytes (with a preview image when rendering works).
    pub fn save_kas(&mut self) -> Result<Vec<u8>> {
        let preview =
            self.render_png(&RenderOptions { width_px: 256, height_px: 256, ..Default::default() }).ok();
        kasnak_file::save_kas(&self.design, preview.as_deref())
    }

    /// Import any supported file by name: `.kas` is *opened* (replacing the document);
    /// `.svg` and machine formats are added to the current design.
    pub fn import_file(&mut self, file_name: &str, bytes: &[u8]) -> Result<Vec<ObjectId>> {
        let lower = file_name.to_ascii_lowercase();
        if lower.ends_with(".kas") {
            self.load_kas(bytes)?;
            return Ok(self.design.objects.iter().map(|o| o.id).collect());
        }
        if lower.ends_with(".svg") {
            let text = std::str::from_utf8(bytes).map_err(|e| Error::Parse(e.to_string()))?;
            return self.import_svg(text, &SvgImportOptions::default());
        }
        if kasnak_formats::detect(bytes, Some(file_name)).is_some() {
            return self.import_machine_file(file_name, bytes);
        }
        Err(Error::Unsupported(format!("unknown file type: {file_name}")))
    }

    /// Import an SVG drawing as objects (one undo step).
    pub fn import_svg(&mut self, svg: &str, options: &SvgImportOptions) -> Result<Vec<ObjectId>> {
        let (objects, threads) = kasnak_svg::import_svg(svg, options)?;
        self.add_imported(objects, &threads, "Import SVG")
    }

    /// Import a machine file as a stitch-only object (one undo step).
    pub fn import_machine_file(&mut self, file_name: &str, bytes: &[u8]) -> Result<Vec<ObjectId>> {
        let format = kasnak_formats::detect(bytes, Some(file_name))
            .ok_or_else(|| Error::Unsupported(format!("unknown machine format: {file_name}")))?;
        let pattern = kasnak_formats::read(format, bytes)?;
        let (objects, threads) = pattern_to_objects(&pattern, file_name);
        self.add_imported(objects, &threads, "Import machine file")
    }

    /// Auto-digitize an image into objects (one undo step).
    pub fn auto_digitize(
        &mut self,
        image_bytes: &[u8],
        options: &AutoDigitizeOptions,
    ) -> Result<Vec<ObjectId>> {
        let (objects, threads) = kasnak_image::auto_digitize(image_bytes, options)?;
        self.add_imported(objects, &threads, "Auto-digitize image")
    }

    /// Add objects whose `thread` indexes into `threads`, merging threads into the palette.
    pub fn add_imported(
        &mut self,
        mut objects: Vec<Object>,
        threads: &[Thread],
        label: &str,
    ) -> Result<Vec<ObjectId>> {
        let mut palette_design = (*self.design).clone();
        let mapping = palette_design.merge_threads(threads);
        for o in &mut objects {
            o.thread = mapping.get(o.thread).copied().unwrap_or(0);
        }
        let ids = objects.iter().map(|o| o.id).collect();
        let mut commands = vec![Command::SetPalette { palette: palette_design.palette }];
        commands.extend(objects.into_iter().map(|object| Command::AddObject { object, index: None }));
        self.apply(Command::Batch { commands, label: label.into() })?;
        Ok(ids)
    }

    /// Export the design for the selected machine.
    pub fn export(&mut self, format: Format) -> Result<Vec<u8>> {
        let pattern = self.stitch_pattern()?;
        kasnak_formats::write(format, &pattern, &self.machine())
    }

    /// Render the planned design to PNG.
    pub fn render_png(&mut self, options: &RenderOptions) -> Result<Vec<u8>> {
        let pattern = self.stitch_pattern()?;
        kasnak_render::render_png(&pattern, options)
    }

    /// The planned pattern in the front-end binary format (see [`encode_commands`]).
    pub fn pattern_buffer(&mut self) -> Result<Vec<u8>> {
        let pattern = self.stitch_pattern()?;
        Ok(encode_commands(&pattern.commands))
    }

    /// One object's generated stitches in the front-end binary format (thread block index 0).
    pub fn object_buffer(&mut self, id: ObjectId) -> Result<Vec<u8>> {
        let s = self.object_stitches(id)?;
        Ok(encode_commands(&s.stitches))
    }

    // ----- contract additions (PM, wave 1) ---------------------------------------------
    // Signatures below are frozen; the engine team replaces the placeholder bodies.

    /// Reorder the design with `kasnak_plan::auto_sequence` (one undo step).
    pub fn auto_sequence(&mut self) -> Result<()> {
        let ids: Vec<ObjectId> = self.design.objects.iter().filter(|o| o.visible).map(|o| o.id).collect();
        let mut generated = Vec::new();
        for id in ids {
            if let Ok(s) = self.object_stitches(id) {
                generated.push(s);
            }
        }
        let refs: Vec<&ObjectStitches> = generated.iter().map(|a| a.as_ref()).collect();
        let order = kasnak_plan::auto_sequence(&self.design, &refs);
        let current: Vec<ObjectId> = self.design.objects.iter().map(|o| o.id).collect();
        if order != current {
            self.apply(Command::Reorder { ids: order })?;
        }
        Ok(())
    }

    /// Flattened outlines of an object in design coordinates (transform applied), for the
    /// editing overlay: paths/columns as their (flattened) geometry, text as glyph outlines,
    /// points/stitches as one open polyline.
    pub fn object_outlines(&mut self, id: ObjectId) -> Result<Vec<Polyline>> {
        let s = self.object_stitches(id)?;
        let points: Vec<Point> = s.stitches.iter().filter(|c| c.is_move()).map(|c| c.pos()).collect();
        Ok(vec![Polyline { points, closed: false }])
    }

    /// Bounds of every visible object's generated stitches.
    pub fn object_bounds(&mut self) -> Result<Vec<(ObjectId, Rect)>> {
        let ids: Vec<ObjectId> = self.design.objects.iter().filter(|o| o.visible).map(|o| o.id).collect();
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Ok(s) = self.object_stitches(id) {
                out.push((id, s.bounds()));
            }
        }
        Ok(out)
    }

    /// Topmost (last sewn) visible, unlocked object under `p`: inside a closed shape, or within
    /// `tolerance` mm of its stitches.
    pub fn hit_test(&mut self, p: Point, tolerance: f64) -> Result<Option<ObjectId>> {
        let bounds = self.object_bounds()?;
        Ok(bounds.iter().rev().find(|(_, r)| r.inflate(tolerance).contains(p)).map(|(id, _)| *id))
    }

    /// Visible objects whose bounds lie completely inside `rect` (marquee selection).
    pub fn objects_in_rect(&mut self, rect: Rect) -> Result<Vec<ObjectId>> {
        let bounds = self.object_bounds()?;
        Ok(bounds
            .into_iter()
            .filter(|(_, r)| !r.is_empty() && rect.contains(r.min) && rect.contains(r.max))
            .map(|(id, _)| id)
            .collect())
    }

    /// The planned pattern as it would be after applying `cmd`, without changing the document
    /// or history (AI proposal previews, live drag previews). Reuses the object cache.
    pub fn preview_pattern(&mut self, cmd: Command) -> Result<Arc<StitchPattern>> {
        let mut scratch = Engine::with_design((*self.design).clone());
        scratch.apply(cmd)?;
        scratch.stitch_pattern()
    }

    /// Fonts usable in text objects.
    pub fn fonts() -> FontList {
        FontList { builtin: kasnak_text::builtin_font_names(), system: kasnak_text::system_font_families() }
    }
}

/// Fonts usable in text objects (see [`Engine::fonts`]).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FontList {
    /// Built-in Kasnak fonts (`FontRef::Builtin { name }`), available everywhere.
    pub builtin: Vec<String>,
    /// System font families (`FontRef::System { family, .. }`); empty on the web.
    pub system: Vec<String>,
}

/// Encode commands for the front ends: 12 bytes per command, little-endian
/// `[f32 x_mm, f32 y_mm, u32 flags]` with `flags = kind | (color_block << 8)` where kind is
/// 0 stitch, 1 jump, 2 trim, 3 color change, 4 stop, 5 end. The color block index starts at 0
/// and increments after each color change (the color change command itself belongs to the
/// block it ends).
pub fn encode_commands(cmds: &[StitchCmd]) -> Vec<u8> {
    let mut out = Vec::with_capacity(cmds.len() * 12);
    let mut block: u32 = 0;
    for c in cmds {
        let kind: u32 = match c.kind {
            CmdKind::Stitch => 0,
            CmdKind::Jump => 1,
            CmdKind::Trim => 2,
            CmdKind::ColorChange => 3,
            CmdKind::Stop => 4,
            CmdKind::End => 5,
        };
        out.extend_from_slice(&(c.x as f32).to_le_bytes());
        out.extend_from_slice(&(c.y as f32).to_le_bytes());
        out.extend_from_slice(&(kind | (block << 8)).to_le_bytes());
        if c.kind == CmdKind::ColorChange {
            block += 1;
        }
    }
    out
}

/// Apply a command to a design in place.
pub fn apply_command(design: &mut Design, cmd: Command) -> Result<()> {
    match cmd {
        Command::AddObject { object, index } => {
            if design.object(object.id).is_some() {
                return Err(Error::Invalid(format!("object {} already exists", object.id)));
            }
            let i = index.unwrap_or(design.objects.len()).min(design.objects.len());
            design.objects.insert(i, object);
        }
        Command::UpdateObject { object } => {
            let slot = design
                .object_mut(object.id)
                .ok_or_else(|| Error::Invalid(format!("no object {}", object.id)))?;
            *slot = object;
        }
        Command::RemoveObjects { ids } => {
            design.objects.retain(|o| !ids.contains(&o.id));
        }
        Command::Reorder { ids } => {
            if ids.len() != design.objects.len() {
                return Err(Error::Invalid("reorder must list every object exactly once".into()));
            }
            let mut next = Vec::with_capacity(ids.len());
            for id in &ids {
                let o = design.object(*id).ok_or_else(|| Error::Invalid(format!("no object {id}")))?;
                next.push(o.clone());
            }
            design.objects = next;
        }
        Command::SetPalette { palette } => design.palette = palette,
        Command::SetSettings { settings } => design.settings = settings,
        Command::SetMeta { meta } => design.meta = meta,
        Command::Batch { commands, .. } => {
            for c in commands {
                apply_command(design, c)?;
            }
        }
    }
    Ok(())
}

/// Generate one object's stitches, expanding text objects into glyphs first.
pub fn generate_object(
    object: &Object,
    machine: &MachineProfile,
    fabric: &FabricProfile,
) -> Result<ObjectStitches> {
    let ctx = kasnak_stitch::GenContext { fabric, machine };
    if let Shape::Text(_) = &object.shape {
        let glyphs = kasnak_text::expand_text(object)?;
        let mut all: Vec<StitchCmd> = Vec::new();
        for g in &glyphs {
            let s = kasnak_stitch::generate(g, &ctx)?;
            if let (Some(last), Some(entry)) = (all.iter().rev().find(|c| c.is_move()).copied(), s.entry()) {
                if last.pos().dist(entry) > machine.trim_threshold {
                    all.push(StitchCmd::new(last.x, last.y, CmdKind::Trim));
                }
                all.push(StitchCmd::jump(entry));
            }
            all.extend(s.stitches);
        }
        return Ok(ObjectStitches::new(object.id, all));
    }
    kasnak_stitch::generate(object, &ctx)
}

/// Convert a machine pattern into stitch-only objects, one per color block.
pub fn pattern_to_objects(pattern: &StitchPattern, name: &str) -> (Vec<Object>, Vec<Thread>) {
    let mut objects = Vec::new();
    for (i, (thread, cmds)) in pattern.color_blocks().into_iter().enumerate() {
        let stitches: Vec<StitchCmd> = cmds
            .iter()
            .filter(|c| matches!(c.kind, CmdKind::Stitch | CmdKind::Jump | CmdKind::Trim))
            .copied()
            .collect();
        if stitches.is_empty() {
            continue;
        }
        objects.push(
            Object::new(Shape::Stitches { stitches }, kasnak_core::StitchKind::Imported, thread)
                .with_name(format!("{name} #{}", i + 1)),
        );
    }
    (objects, pattern.threads.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{FillParams, Path, StitchKind};

    #[test]
    fn apply_undo_redo() {
        let mut e = Engine::new();
        let o = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 10.0, 10.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        );
        e.apply(Command::AddObject { object: o, index: None }).unwrap();
        assert_eq!(e.design().objects.len(), 1);
        assert!(e.undo());
        assert_eq!(e.design().objects.len(), 0);
        assert!(e.redo());
        assert_eq!(e.design().objects.len(), 1);
        let p = e.stitch_pattern().unwrap();
        assert!(p.stitch_count() > 0);
    }
}
