//! # kasnak-engine
//!
//! The facade every front end uses (owned by the **engine team**): the open document,
//! commands with undo/redo, per-object stitch caching and regeneration, planning, validation,
//! statistics, import/export and rendering. See `docs/engine/engine.md`.
//!
//! ## Frozen public API (do not change existing signatures without the PM; additions are fine)
//! See the `impl Engine` block below and `docs/contracts.md`.
//!
//! ## Design
//! - **Document:** an immutable `Arc<Design>` snapshot; every [`Command`] produces a new
//!   snapshot and pushes the old one on the undo stack (one undo step per command; a
//!   `Command::Batch` is one step).
//! - **Object cache:** generated stitches are cached per object. An entry is reused when the
//!   object is *equal* to the cached copy (same shape, transform, stitch settings, …) and the
//!   machine and fabric ids match — everything that affects generation. Comparing is cheaper
//!   than hashing a JSON serialisation and has no collisions. Cache misses are generated in
//!   parallel with `rayon` on native targets. Objects are generated with the design's
//!   `defaults_version` (D-48; part of the key), and objects with `remove_overlaps` also key on
//!   the later objects that cut them (EF-20, `overlaps.rs`).
//! - **Error policy:** an object whose generation fails (error or generator panic on native
//!   targets) is skipped; the rest of the design is still planned and the failure is reported
//!   by [`Engine::validate`] as a `Severity::Error` warning with code `object_failed`.
//! - **Pattern cache:** the planned pattern is cached per document revision.
//! - **Previews:** [`Engine::preview_pattern`] plans a scratch copy of the design. It reads the
//!   object cache, stores its own misses in a separate small preview cache (promoted to the
//!   main cache if the command is later applied) and never touches history or the pattern
//!   cache.

mod applique_batch;
mod applique_fabric;
mod assets;
mod colorway;
mod columns;
mod comments;
mod convert;
mod density;
mod ends;
mod envelope;
mod forward;
mod generation;
mod geometry;
mod hooping;
mod imaging;
mod layer_cap;
pub mod links;
mod motifs;
mod outline;
mod overlaps;
mod profiles;
mod roster;
mod sewing;
pub mod shaping;
mod simplify;
mod split;
mod stats;
mod swatches;
mod text_ops;
mod top;
mod usage;
mod validate;

use kasnak_core::defaults::{builtin_fabrics, builtin_machines, fabric_by_id};
use kasnak_core::{
    CmdKind, Command, Design, Error, FabricProfile, FontRef, LockSettings, LockStyle, MachineProfile, Object,
    ObjectId, ObjectStitches, Point, Polyline, Rect, Result, Shape, StitchCmd, StitchKind, StitchPattern,
    Thread,
};
use profiles::{machine_cache_key, machine_of};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub use applique_batch::APPLIQUE_OVERLAP_MM;
pub use assets::MAX_ASSET_BYTES;
pub use colorway::ExportOptions;
pub use columns::BREAK_INTO_COLUMNS_LABEL;
pub use convert::{CONVERT_STITCHES_LABEL, ConvertStitchesResult, convertible};
pub use density::{DENSITY_CELL_RANGE, DensityGrid, MAX_DENSITY_CELLS, THREAD_WIDTH, density_of};
pub use envelope::{FRAME_TOLERANCE, shape_frame};
pub use forward::{ImportReport, MachineImportOptions, VectorExportOptions, convert_file, convert_file_with};
pub use hooping::{FIELD_MARGIN, HoopingPlan, HoopingSummary, MARK_CLEARANCE, MIN_PART_MM};
pub use imaging::{ColorPreview, CropRect, RegionMode};
pub use kasnak_core as core;
pub use kasnak_file::EmbInfo;
pub use kasnak_formats::Format;
pub use kasnak_image::{AutoDigitizeOptions, DigitizeStyle};
pub use kasnak_recognise::Report as RecogniseReport;
pub use kasnak_render::RenderOptions;
pub use kasnak_report::{Language, PageSize, ReportKind, ReportRequest, Sections, Units};
pub use kasnak_svg::SvgImportOptions;
pub use kasnak_svg::{VectorContent, VectorFormat};
pub use kasnak_text::{ConvertedFont, FontInfo, FontKind};
pub use kasnak_threads::{ConversionRow, ImportedChart, ThreadChart};
pub use layer_cap::{MAX_LAYERS, ThreadStack};
pub use motifs::MOTIF_ID_PREFIX;
pub use overlaps::{MIN_PIECE_MM2, MIN_SCRAP_MM2, OVERLAP_MM};
pub use profiles::{find_chart, sanitize_machine};
pub use roster::{NamedFile, sanitize_file_stem};
pub use simplify::{SimplifyOptions, SimplifyResult, SimplifyTotals, Unite};
pub use stats::TimeModel;
pub use swatches::{SwatchOptions, SwatchParam};
pub use text_ops::{FONT_ASSET_PREFIX, GlyphPlacement, TEXT_TO_OBJECTS_LABEL};
pub use usage::{BlockUsage, ThreadUsage, UsageModel};
pub use validate::{DENSITY_LIMIT, LACE_CELL_MM, TINY_OBJECT_MM};

/// Summary numbers for the status bar and production sheet.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DesignStats {
    /// All objects of the design (visible or not).
    pub object_count: usize,
    /// Needle penetrations of the planned stream.
    pub stitch_count: usize,
    pub jump_count: usize,
    pub trim_count: usize,
    /// Thread changes (`ColorChange` commands) = `thread_count - 1` for a non-empty design.
    pub color_changes: usize,
    /// Pauses without thread change (applique).
    pub stops: usize,
    /// Number of **color blocks** in sewing order (`StitchPattern::threads.len()`): a thread
    /// sewn twice (red, blue, red) counts twice. See `distinct_threads` for spools.
    pub thread_count: usize,
    /// Number of **different threads** (spools) the design needs: red, blue, red = 2.
    #[serde(default)]
    pub distinct_threads: usize,
    pub width_mm: f64,
    pub height_mm: f64,
    /// Sewing time estimate in seconds (see [`TimeModel`]).
    pub estimated_seconds: f64,
    /// Thread used per palette slot (CO-13), slots in order of first use (see [`UsageModel`]).
    #[serde(default)]
    pub thread_usage: Vec<ThreadUsage>,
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
    /// Stitches at fault, as a half-open range of indices into the design's stitch pattern
    /// (`pattern().stitches`), for highlighting (wave Z, D-66). `None` = not stitch-specific.
    #[serde(default)]
    pub stitches: Option<[usize; 2]>,
    /// The user hid this issue (`Design::hidden_issues`); still listed, greyed (wave Z).
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Clone)]
struct HistoryEntry {
    design: Arc<Design>,
    label: String,
}

/// A generation error that can be cached and re-created.
#[derive(Debug, Clone)]
enum CachedError {
    NotImplemented(&'static str),
    Invalid(String),
    Unsupported(String),
    Other(String),
}

impl CachedError {
    fn from_error(e: &Error) -> Self {
        match e {
            Error::NotImplemented(s) => CachedError::NotImplemented(s),
            Error::Invalid(s) => CachedError::Invalid(s.clone()),
            Error::Unsupported(s) => CachedError::Unsupported(s.clone()),
            other => CachedError::Other(other.to_string()),
        }
    }

    fn to_error(&self) -> Error {
        match self {
            CachedError::NotImplemented(s) => Error::NotImplemented(s),
            CachedError::Invalid(s) => Error::Invalid(s.clone()),
            CachedError::Unsupported(s) => Error::Unsupported(s.clone()),
            CachedError::Other(s) => Error::Other(s.clone()),
        }
    }

    fn message(&self) -> String {
        self.to_error().to_string()
    }
}

type Generated = std::result::Result<Arc<ObjectStitches>, CachedError>;
type Outlines = std::result::Result<Arc<Vec<Polyline>>, CachedError>;

/// One cached generation result with everything that was used to produce it.
struct CacheEntry {
    object: Object,
    machine: String,
    fabric: String,
    /// The design's `defaults_version` the stitches were generated with (D-31, D-48).
    version: u32,
    /// The later objects that cut this one (EF-20 `remove_overlaps`); `None` for other objects,
    /// so unrelated designs never compare more than the object itself.
    cover: Option<overlaps::CoverKey>,
    result: Generated,
    /// Thread runs of objects sewn in several threads (see `generation`); `None` otherwise.
    runs: Option<Arc<Vec<generation::ThreadRun>>>,
    /// The design motifs the object refers to (D-60); `None` for objects that use none.
    motifs: Option<Vec<kasnak_core::Motif>>,
    /// `fill_too_narrow` result for the limit with these bits (wave Z): an opening of the outline,
    /// too slow to redo on every validation.
    narrow: Option<(u64, validate::Narrow)>,
}

impl CacheEntry {
    fn matches(
        &self,
        object: &Object,
        machine: &str,
        fabric: &str,
        version: u32,
        cover: Option<&overlaps::CoverKey>,
    ) -> bool {
        self.machine == machine
            && self.fabric == fabric
            && self.version == version
            && self.object == *object
            && self.cover.as_ref() == cover
    }
}

/// Message for `.emb` files (PLAN D-34): their design data cannot be opened.
pub const EMB_UNSUPPORTED: &str = "EMB design data is encrypted by its vendor and can't be opened. In your \
    embroidery software, export the design as VP3, DST or PES and open that file here. Kasnak can show \
    the EMB preview.";

/// Maximum entries kept in the preview cache.
const MAX_PREVIEW_CACHE: usize = 256;

/// The document engine.
pub struct Engine {
    design: Arc<Design>,
    undo: Vec<HistoryEntry>,
    redo: Vec<HistoryEntry>,
    cache: HashMap<ObjectId, CacheEntry>,
    preview_cache: HashMap<ObjectId, CacheEntry>,
    /// Per object: the object and the maths mode (D-120) the outlines were made with.
    outline_cache: HashMap<ObjectId, (Object, bool, Outlines)>,
    pattern: Option<(u64, Arc<StitchPattern>)>,
    revision: u64,
    /// Unknown data of the loaded `.kas` file (newer versions), written back by `save_kas`.
    kas_extras: kasnak_file::KasExtras,
    /// Content-addressed assets (backdrop images), outside the design and its history.
    assets: HashMap<String, Arc<Vec<u8>>>,
    /// What the import options of the last machine-file import did (IO-07).
    import_report: Option<ImportReport>,
    /// The user's thread charts of this session (CO-05, D-51); not part of the document.
    user_charts: Vec<ThreadChart>,
    /// Palette slots of the colour blocks of the planned pattern, per revision.
    blocks: Option<(u64, Arc<colorway::BlockSlots>)>,
    /// Patterns planned for colorways (D-49) with their block slots, per revision.
    colorways: Option<(u64, HashMap<usize, colorway::Planned>)>,
    /// Decoded appliqué fabric photos by asset name (AP-07; `None` = unreadable).
    fabric_tiles: HashMap<String, Option<Arc<kasnak_render::FabricTile>>>,
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new()
    }
}

/// Maximum number of undo steps kept.
const MAX_UNDO: usize = 200;

/// Fabric profile selected in a design: the design's own copy of a user fabric
/// (`settings.custom_fabric`) when `settings.fabric` is its id (D-44, EF-18), else a built-in
/// profile (falls back to the default).
fn fabric_of(design: &Design) -> FabricProfile {
    let s = &design.settings;
    if let Some(f) = s.custom_fabric.as_ref().filter(|f| f.id == s.fabric) {
        return f.clone();
    }
    fabric_by_id(&s.fabric).unwrap_or_else(|| builtin_fabrics().remove(0))
}

/// Is the design's fabric id a built-in fabric or its custom fabric?
fn fabric_known(design: &Design) -> bool {
    let s = &design.settings;
    s.custom_fabric.as_ref().is_some_and(|f| f.id == s.fabric) || fabric_by_id(&s.fabric).is_some()
}

/// Object-cache key of a fabric: its id and every value that affects generation (a custom
/// fabric can be edited while keeping its id).
fn fabric_cache_key(f: &FabricProfile) -> String {
    format!("{}|{:?}|{:?}|{:?}", f.id, f.spacing_factor, f.pull_comp_add, f.underlay)
}

impl Engine {
    /// The maths of this design for the work of one call (D-120): portable from defaults v10,
    /// the system's before. Every public method takes it first, so v10 designs sew the same
    /// everywhere whichever command reaches the generation crates.
    pub(crate) fn maths(&self) -> kasnak_core::fmath::Scope {
        kasnak_core::fmath::Scope::for_version(self.design.settings.defaults_version)
    }
}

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
            preview_cache: HashMap::new(),
            outline_cache: HashMap::new(),
            pattern: None,
            revision: 1,
            kas_extras: kasnak_file::KasExtras::default(),
            assets: HashMap::new(),
            import_report: None,
            user_charts: Vec::new(),
            blocks: None,
            colorways: None,
            fabric_tiles: HashMap::new(),
        }
    }

    // ----- document -------------------------------------------------------------------

    pub fn design(&self) -> &Design {
        let _maths = self.maths();
        &self.design
    }

    pub fn design_arc(&self) -> Arc<Design> {
        let _maths = self.maths();
        self.design.clone()
    }

    /// Increments on every document change (including undo/redo/load). Front ends use it to
    /// know when to refresh.
    pub fn revision(&self) -> u64 {
        let _maths = self.maths();
        self.revision
    }

    /// Replace the document with a new empty design and clear history.
    pub fn new_design(&mut self) {
        let _maths = self.maths();
        self.replace_document(Design::new());
    }

    fn replace_document(&mut self, design: Design) {
        self.design = Arc::new(design);
        self.undo.clear();
        self.redo.clear();
        self.cache.clear();
        self.preview_cache.clear();
        self.outline_cache.clear();
        self.pattern = None;
        self.kas_extras = kasnak_file::KasExtras::default();
        self.assets.clear();
        self.import_report = None;
        self.revision += 1;
    }

    /// Apply a command as one undo step. On error the document is unchanged (commands in a
    /// batch are all-or-nothing).
    pub fn apply(&mut self, cmd: Command) -> Result<()> {
        let _maths = self.maths();
        let label = cmd.label();
        let keeps_pattern = only_colorways(&cmd);
        let mut next = (*self.design).clone();
        apply_command(&mut next, cmd)?;
        let prev = std::mem::replace(&mut self.design, Arc::new(next));
        self.undo.push(HistoryEntry { design: prev, label });
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        let old = self.revision;
        self.revision += 1;
        if keeps_pattern {
            // Colorways (D-49) and comments never change the main pattern or its colour blocks: keep them.
            if let Some((rev, _)) = &mut self.pattern
                && *rev == old
            {
                *rev = self.revision;
            }
            if let Some((rev, _)) = &mut self.blocks
                && *rev == old
            {
                *rev = self.revision;
            }
        }
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        let _maths = self.maths();
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        let _maths = self.maths();
        !self.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        let _maths = self.maths();
        self.undo.last().map(|e| e.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        let _maths = self.maths();
        self.redo.last().map(|e| e.label.as_str())
    }

    pub fn undo(&mut self) -> bool {
        let _maths = self.maths();
        let Some(entry) = self.undo.pop() else { return false };
        let current = std::mem::replace(&mut self.design, entry.design);
        self.redo.push(HistoryEntry { design: current, label: entry.label });
        self.revision += 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        let _maths = self.maths();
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
        let _maths = self.maths();
        machine_of(&self.design)
    }

    /// Fabric profile selected in the design settings: the design's custom fabric when it is
    /// selected (D-44), else a built-in profile (falls back to the default).
    pub fn fabric(&self) -> FabricProfile {
        let _maths = self.maths();
        fabric_of(&self.design)
    }

    // ----- stitches -------------------------------------------------------------------

    /// Generation results for `objects` of the current design, from the caches or freshly
    /// generated (in parallel). `preview` stores misses in the preview cache instead of the main
    /// cache.
    fn resolve(
        &mut self,
        objects: &[&Object],
        machine: &MachineProfile,
        fabric: &FabricProfile,
        preview: bool,
    ) -> Vec<Generated> {
        let design = self.design.clone();
        self.resolve_in(&design, objects, machine, fabric, preview)
    }

    /// [`Engine::resolve`] for `objects` of `design` (the design decides which later objects
    /// cut objects with `remove_overlaps`, EF-20).
    fn resolve_in(
        &mut self,
        design: &Design,
        objects: &[&Object],
        machine: &MachineProfile,
        fabric: &FabricProfile,
        preview: bool,
    ) -> Vec<Generated> {
        self.resolve_full(design, objects, machine, fabric, preview).into_iter().map(|r| r.0).collect()
    }

    /// [`Engine::resolve_in`] with the thread runs of multi-thread text (see `sewing`).
    fn resolve_full(
        &mut self,
        design: &Design,
        objects: &[&Object],
        machine: &MachineProfile,
        fabric: &FabricProfile,
        preview: bool,
    ) -> Vec<sewing::Resolved> {
        // Generation defaults of the design (D-31, D-48): version 1 = the behaviour before D-48.
        let version = design.settings.defaults_version;
        let _maths = kasnak_core::fmath::Scope::for_version(version);
        let covers = overlaps::cover_keys(design, objects);
        // User fabrics and machines (D-44, OU-03) can change values under the same id: key on
        // the values too.
        let fabric_key = fabric_cache_key(fabric);
        let machine_key = machine_cache_key(machine);
        let mut results: Vec<Option<sewing::Resolved>> = Vec::with_capacity(objects.len());
        // Design motifs each object refers to (D-60): part of the cache key.
        let motifs: Vec<Option<Vec<kasnak_core::Motif>>> =
            objects.iter().map(|o| generation::referenced_motifs(o, design)).collect();
        for ((o, cover), m) in objects.iter().zip(&covers).zip(&motifs) {
            let cover = cover.as_ref();
            if let Some(e) = self
                .cache
                .get(&o.id)
                .filter(|e| e.matches(o, &machine_key, &fabric_key, version, cover) && e.motifs == *m)
            {
                results.push(Some((e.result.clone(), e.runs.clone())));
                continue;
            }
            let hit = self
                .preview_cache
                .get(&o.id)
                .is_some_and(|e| e.matches(o, &machine_key, &fabric_key, version, cover) && e.motifs == *m);
            if hit {
                if preview {
                    results.push(self.preview_cache.get(&o.id).map(|e| (e.result.clone(), e.runs.clone())));
                } else if let Some(e) = self.preview_cache.remove(&o.id) {
                    results.push(Some((e.result.clone(), e.runs.clone())));
                    self.cache.insert(o.id, e);
                }
                continue;
            }
            results.push(None);
        }
        let misses: Vec<usize> = (0..objects.len()).filter(|&i| results[i].is_none()).collect();
        if !misses.is_empty() {
            let todo: Vec<(&Object, Option<&overlaps::CoverKey>)> =
                misses.iter().map(|&i| (objects[i], covers[i].as_ref())).collect();
            let env = generation::GenEnv {
                machine,
                fabric,
                version,
                assets: Some(&self.assets),
                motifs: &design.motifs,
                hidden: None,
            };
            let generated = generate_batch(&todo, &env);
            if preview && self.preview_cache.len() + misses.len() > MAX_PREVIEW_CACHE {
                self.preview_cache.clear();
            }
            for (&i, r) in misses.iter().zip(generated) {
                let (result, runs): sewing::Resolved = match r {
                    Ok(g) => (Ok(Arc::new(g.stitches)), g.runs.map(Arc::new)),
                    Err(e) => (Err(CachedError::from_error(&e)), None),
                };
                let entry = CacheEntry {
                    object: objects[i].clone(),
                    machine: machine_key.clone(),
                    fabric: fabric_key.clone(),
                    version,
                    cover: covers[i].clone(),
                    result: result.clone(),
                    runs: runs.clone(),
                    motifs: motifs[i].clone(),
                    narrow: None,
                };
                if preview {
                    self.preview_cache.insert(objects[i].id, entry);
                } else {
                    self.cache.insert(objects[i].id, entry);
                }
                results[i] = Some((result, runs));
            }
        }
        results
            .into_iter()
            .map(|r| r.unwrap_or_else(|| (Err(CachedError::Other("not generated".into())), None)))
            .collect()
    }

    /// Visible objects of the current design with their generation results.
    fn visible_results(&mut self) -> (Arc<Design>, Vec<Generated>) {
        let design = self.design.clone();
        let machine = machine_of(&design);
        let fabric = fabric_of(&design);
        let visible: Vec<&Object> = design.objects.iter().filter(|o| o.visible).collect();
        let results = self.resolve(&visible, &machine, &fabric, false);
        (design, results)
    }

    /// Generated stitches of one object (cached).
    pub fn object_stitches(&mut self, id: ObjectId) -> Result<Arc<ObjectStitches>> {
        let _maths = self.maths();
        let design = self.design.clone();
        let object = design.object(id).ok_or_else(|| Error::Invalid(format!("no object {id}")))?;
        let machine = self.machine();
        let fabric = self.fabric();
        let mut r = self.resolve(&[object], &machine, &fabric, false);
        r.pop().unwrap_or_else(|| Err(CachedError::Other("not generated".into()))).map_err(|e| e.to_error())
    }

    /// The complete planned stitch stream of the design (cached until the document changes).
    /// Objects that fail to generate are left out (see [`Engine::failed_objects`]).
    pub fn stitch_pattern(&mut self) -> Result<Arc<StitchPattern>> {
        let _maths = self.maths();
        if let Some((rev, p)) = &self.pattern
            && *rev == self.revision
        {
            return Ok(p.clone());
        }
        // Guides left out, multi-thread text in parts (`sewing`).
        let view = self.sewing_view();
        // Drop cache entries of deleted objects.
        let live: HashSet<ObjectId> = self.design.objects.iter().map(|o| o.id).collect();
        self.cache.retain(|id, _| live.contains(id));
        self.outline_cache.retain(|id, _| live.contains(id));
        let pattern = Arc::new(plan_design(&view.design, &view.stitches)?);
        self.pattern = Some((self.revision, pattern.clone()));
        Ok(pattern)
    }

    /// Visible objects whose stitch generation failed, with the error message.
    pub fn failed_objects(&mut self) -> Vec<(ObjectId, String)> {
        let _maths = self.maths();
        let (design, results) = self.visible_results();
        design
            .objects
            .iter()
            .filter(|o| o.visible)
            .zip(results)
            .filter_map(|(o, r)| r.err().map(|e| (o.id, e.message())))
            .collect()
    }

    /// Summary statistics.
    pub fn stats(&mut self) -> Result<DesignStats> {
        let _maths = self.maths();
        let p = self.stitch_pattern()?;
        // Size of the stitched area: needle drops only, so the moves to the design's start / end
        // points (SQ-11) do not count (planned jumps otherwise always end on a needle drop).
        let b = Rect::from_points(p.commands.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()));
        Ok(DesignStats {
            object_count: self.design.objects.len(),
            stitch_count: p.stitch_count(),
            jump_count: p.jump_count(),
            trim_count: p.trim_count(),
            color_changes: p.color_change_count(),
            stops: p.stop_count(),
            thread_count: p.threads.len(),
            distinct_threads: {
                let mut seen: Vec<&Thread> = Vec::new();
                for t in &p.threads {
                    if !seen.contains(&t) {
                        seen.push(t);
                    }
                }
                seen.len()
            },
            width_mm: b.width(),
            height_mm: b.height(),
            estimated_seconds: TimeModel::for_machine(&self.machine()).estimate(&p),
            thread_usage: self.thread_usage()?,
        })
    }

    /// Validation findings (PLAN.md §6.14), errors first. Codes are listed in
    /// `docs/engine/engine.md`.
    pub fn validate(&mut self) -> Result<Vec<Warning>> {
        let _maths = self.maths();
        let pattern = self.stitch_pattern()?;
        let design = self.design.clone();
        let machine = self.machine();
        let fabric = self.fabric();
        // Free-standing lace (SP-02, D-60): unsupported areas of the sewn objects.
        let lace = if design.settings.lace {
            let view = self.sewing_view();
            kasnak_stitch::lace_unsupported_areas(&view.refs(), validate::LACE_CELL_MM)
        } else {
            Vec::new()
        };
        let visible: Vec<&Object> = design.objects.iter().filter(|o| o.visible).collect();
        let full = self.resolve_full(&design, &visible, &machine, &fabric, false);

        // What would auto-sequence achieve? (Guides never sew: they keep their place.)
        let ok: Vec<&ObjectStitches> = visible
            .iter()
            .zip(&full)
            .filter(|(o, _)| !o.guide)
            .filter_map(|(_, r)| r.0.as_ref().ok().map(|a| a.as_ref()))
            .collect();
        let order = kasnak_plan::auto_sequence(&design, &ok);
        let current: Vec<ObjectId> = design.objects.iter().map(|o| o.id).collect();
        let resequenced = if order != current {
            // The planner finds objects by id: the stitches in the new order are enough.
            let index: HashMap<ObjectId, usize> =
                visible.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
            let picked: Vec<usize> = order.iter().filter_map(|id| index.get(id).copied()).collect();
            let objects: Vec<&Object> = picked.iter().map(|&i| visible[i]).collect();
            let results: Vec<sewing::Resolved> = picked.iter().map(|&i| full[i].clone()).collect();
            let view = sewing::view(&design, &objects, results);
            let ctx = kasnak_plan::PlanContext { machine: &machine, fabric: &fabric };
            kasnak_plan::plan(&view.design, &view.refs(), &ctx).ok()
        } else {
            None
        };

        // Guides are never stitched and never checked (OS-13); envelopes are checked on the
        // warped shapes.
        let checked: Vec<(&Object, std::borrow::Cow<'_, Object>, &sewing::Resolved)> = visible
            .iter()
            .zip(&full)
            .filter(|(o, _)| !o.guide)
            .map(|(o, r)| (*o, envelope::effective(o).unwrap_or(std::borrow::Cow::Borrowed(*o)), r))
            .collect();
        // Narrow parts of fills (`fill_too_narrow`), kept with the object's cached stitches.
        let limit = validate::Limits::of(&machine).narrowest_fill;
        let narrow: Vec<validate::Narrow> = checked
            .iter()
            .map(|(o, sewn, _)| {
                if !validate::is_fill(sewn) {
                    return None;
                }
                let entry = self.cache.get_mut(&o.id);
                match entry.as_ref().and_then(|e| e.narrow).filter(|(bits, _)| *bits == limit.to_bits()) {
                    Some((_, n)) => n,
                    None => {
                        let n = validate::narrow_parts(sewn, limit);
                        if let Some(e) = entry {
                            e.narrow = Some((limit.to_bits(), n));
                        }
                        n
                    }
                }
            })
            .collect();
        // Lettering the small-text font sews better (`text_below_font_range`).
        let small = FontRef::Builtin { name: kasnak_core::SMALL_TEXT_FONT.into() };
        let small_range = self.font_info(&small).ok().map(|i| (i.min_height_mm, i.max_height_mm));
        let font_mins: Vec<Option<f64>> = checked
            .iter()
            .map(|(_, sewn, _)| {
                let Shape::Text(spec) = &sewn.shape else { return None };
                let (lo, hi) = small_range?;
                let cap = spec.height_mm * geometry::transform_scale(sewn);
                let covered =
                    (lo - 1e-6..=hi + 1e-6).contains(&cap) && !kasnak_text::is_east_asian(&spec.text);
                if spec.font == small || !covered {
                    return None;
                }
                self.font_info(&spec.font).ok().map(|i| i.min_height_mm)
            })
            .collect();
        let input = validate::ValidateInput {
            design: &design,
            machine: &machine,
            machine_known: profiles::machine_known(&design),
            machine_adjusted: profiles::machine_adjustments(&design),
            fabric_known: fabric_known(&design),
            pattern: &pattern,
            objects: checked
                .iter()
                .zip(narrow)
                .zip(font_mins)
                .map(|(((_, sewn, r), narrow), font_min)| validate::ObjectResult {
                    object: sewn.as_ref(),
                    stitches: r.0.clone().map_err(|e| e.message()),
                    narrow,
                    font_min,
                })
                .collect(),
            resequenced,
            backdrop_missing: design
                .backdrop
                .as_ref()
                .filter(|b| !b.asset.is_empty() && !self.assets.contains_key(&b.asset))
                .map(|b| b.asset.clone()),
            lace,
        };
        Ok(validate::validate(&input))
    }

    // ----- files ----------------------------------------------------------------------

    /// Load a `.kas` file (clears history). Data this version does not understand (unknown
    /// `design.json` / manifest members, extra zip entries) is kept and written back by
    /// [`Engine::save_kas`] until another document is opened or created.
    pub fn load_kas(&mut self, bytes: &[u8]) -> Result<()> {
        let _maths = self.maths();
        let file = kasnak_file::load_kas_file(bytes)?;
        self.replace_document(file.design);
        self.kas_extras = file.extras;
        // Assets (`assets/<name>`) go to the asset store; other unknown entries stay extras.
        let entries = std::mem::take(&mut self.kas_extras.entries);
        for (path, bytes) in entries {
            match path.strip_prefix(assets::KAS_ASSET_PREFIX) {
                Some(name) if assets::is_safe_name(name) && bytes.len() <= MAX_ASSET_BYTES => {
                    self.assets.insert(name.to_string(), Arc::new(bytes));
                }
                _ => self.kas_extras.entries.push((path, bytes)),
            }
        }
        Ok(())
    }

    /// Save the design as `.kas` bytes, with a design summary (`KasMetadata`: size, counts,
    /// threads, defaults version), the assets the design uses, and — when rendering works — the
    /// preview image and the 512 × 512 OS thumbnail (`thumbnail.jpg`, PLAN D-35). Never fails
    /// because of rendering (or stitch generation) problems.
    pub fn save_kas(&mut self) -> Result<Vec<u8>> {
        let _maths = self.maths();
        let options = RenderOptions { width_px: 256, height_px: 256, ..Default::default() };
        let preview = guard(|| self.render_png(&options)).ok().filter(|p| !p.is_empty());
        // Design summary for file browsers (size, counts, threads) and the 512 × 512 OS thumbnail
        // (PLAN D-35); both are left out if planning or rendering fails.
        let pattern = guard(|| self.stitch_pattern()).ok();
        let mut metadata =
            pattern.as_ref().map(|p| kasnak_file::KasMetadata::from_pattern(p)).unwrap_or_default();
        // Appliqué fabric pieces under the stitches (AP-07); none for most designs.
        let fabrics = self.applique_fabrics();
        let thumbnail = pattern
            .as_ref()
            .and_then(|p| guard(|| kasnak_render::render_thumbnail_jpeg_with_fabrics(p, &fabrics)).ok());
        metadata.defaults_version = Some(self.design.settings.defaults_version);
        // Only assets the design uses are written; unused ones are dropped from the store too
        // (unless an undo step still refers to them).
        self.prune_assets();
        let mut extras = self.kas_extras.clone();
        extras.entries.retain(|(path, _)| !path.starts_with(assets::KAS_ASSET_PREFIX));
        for name in referenced_assets(&self.design) {
            if let Some(bytes) = self.assets.get(&name) {
                extras.entries.push((format!("{}{name}", assets::KAS_ASSET_PREFIX), bytes.to_vec()));
            }
        }
        kasnak_file::save_kas_with(
            &self.design,
            &kasnak_file::KasSave {
                preview_png: preview.as_deref(),
                thumbnail_jpeg: thumbnail.as_deref(),
                extras: Some(&extras),
                metadata: Some(&metadata),
            },
        )
    }

    /// Import any supported file by name: `.kas` is *opened* (replacing the document);
    /// `.svg`, `.pdf` / `.ai` (IO-02), `.dxf` (IO-03) and machine formats are added to the
    /// current design.
    /// `.emb` files (vendor encrypted, PLAN D-34) give `Error::Unsupported` with
    /// [`EMB_UNSUPPORTED`]. Machine files are read as they are; see
    /// [`Engine::import_file_with`] for import options (IO-07).
    pub fn import_file(&mut self, file_name: &str, bytes: &[u8]) -> Result<Vec<ObjectId>> {
        let _maths = self.maths();
        self.import_file_with(file_name, bytes, &MachineImportOptions::default())
    }

    /// Import an SVG drawing as objects (one undo step).
    pub fn import_svg(&mut self, svg: &str, options: &SvgImportOptions) -> Result<Vec<ObjectId>> {
        let _maths = self.maths();
        self.import_report = None;
        let (objects, threads) = kasnak_svg::import_svg(svg, options)?;
        self.add_imported(objects, &threads, "Import SVG")
    }

    /// Import a machine file as stitch-only objects, one per color block (one undo step). Into an
    /// empty design, the file's threads replace the palette and its label or file name becomes the
    /// title.
    pub fn import_machine_file(&mut self, file_name: &str, bytes: &[u8]) -> Result<Vec<ObjectId>> {
        let _maths = self.maths();
        self.import_machine_file_with(file_name, bytes, &MachineImportOptions::default())
    }

    /// Add a machine pattern read from `file_name` (see [`Engine::import_machine_file`]).
    fn add_machine_pattern(&mut self, file_name: &str, pattern: &StitchPattern) -> Result<Vec<ObjectId>> {
        let (mut objects, threads) = pattern_to_objects(pattern, file_stem(file_name));
        if objects.is_empty() {
            return Err(Error::Invalid(format!("{file_name} contains no stitches")));
        }
        // Map threads into the palette (identical colors reuse entries), but keep every color
        // change of the file: consecutive blocks that end up on the same palette thread get a
        // renamed copy of it, so the planner still emits the color change between them.
        // Opening a file into an empty design: the file's threads replace the starter palette and its
        // label (or file name) becomes the design title.
        let mut design = (*self.design).clone();
        let empty = design.objects.is_empty();
        if empty {
            design.palette.clear();
        }
        let mapping = design.merge_threads(&threads);
        let mut prev: Option<usize> = None;
        for (k, o) in objects.iter_mut().enumerate() {
            let mut t = mapping.get(o.thread).copied().unwrap_or(0);
            if prev == Some(t) {
                let mut copy = design.palette[t].clone();
                let base = if copy.name.is_empty() { copy.color.to_hex() } else { copy.name.clone() };
                copy.name = format!("{base} (block {})", k + 1);
                design.palette.push(copy);
                t = design.palette.len() - 1;
            }
            o.thread = t;
            prev = Some(t);
        }
        let ids = objects.iter().map(|o| o.id).collect();
        let mut commands = vec![Command::SetPalette { palette: design.palette }];
        if empty && (design.meta.name.trim().is_empty() || design.meta.name == Design::new().meta.name) {
            let mut meta = design.meta.clone();
            let label = pattern.name.trim();
            meta.name = if label.is_empty() { file_stem(file_name).to_string() } else { label.to_string() };
            commands.push(Command::SetMeta { meta });
        }
        commands.extend(objects.into_iter().map(|object| Command::AddObject { object, index: None }));
        self.apply(Command::Batch { commands, label: "Import machine file".into() })?;
        Ok(ids)
    }

    /// Auto-digitize an image into objects (one undo step).
    pub fn auto_digitize(
        &mut self,
        image_bytes: &[u8],
        options: &AutoDigitizeOptions,
    ) -> Result<Vec<ObjectId>> {
        let _maths = self.maths();
        // `thread_chart` may name a user chart of this session (D-51).
        let (mut objects, threads) =
            kasnak_image::auto_digitize_with_chart(image_bytes, options, self.digitize_chart(options))?;
        if options.outlines_only {
            return self.add_imported(objects, &threads, "Auto-digitize image");
        }
        // Defaults v6: neighbours of one thread meet where they come closest (short, hidden joins).
        if self.design.settings.defaults_version >= ends::VERSION {
            ends::pin_ends(&mut objects);
        }
        // Owner rule: no 1 mm cell over 6 thread layers, no purple in the density view (`layer_cap`, D-81).
        let mut scratch = self.cap_layers_of_new(&mut objects, &threads)?;
        let ids = self.add_imported(objects, &threads, "Auto-digitize image")?;
        // The scratch engine planned exactly this design: keep its stitches and pattern.
        if *scratch.design == *self.design {
            let pattern = scratch.stitch_pattern()?;
            self.cache.extend(scratch.cache.drain().filter(|(id, _)| ids.contains(id)));
            self.pattern = Some((self.revision, pattern));
        }
        Ok(ids)
    }

    /// Add objects whose `thread` indexes into `threads`, merging threads into the palette.
    pub fn add_imported(
        &mut self,
        mut objects: Vec<Object>,
        threads: &[Thread],
        label: &str,
    ) -> Result<Vec<ObjectId>> {
        let _maths = self.maths();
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
    /// The file carries the design name (formats with a label field) and, on native targets,
    /// the current time (formats with a timestamp).
    /// Main colorway; see [`Engine::export_with`] for colorways.
    pub fn export(&mut self, format: Format) -> Result<Vec<u8>> {
        let _maths = self.maths();
        self.export_with(format, &ExportOptions::default())
    }

    /// Render the planned design to PNG, in the threads of `options.colorway` (D-49; same
    /// stitches as the main colorway; an index the design does not have is an error).
    ///
    /// Appliqué objects with a fabric (AP-07) show their fabric piece under the stitches, so
    /// PNG exports and the product preview (which renders through this call) look sewn.
    pub fn render_png(&mut self, options: &RenderOptions) -> Result<Vec<u8>> {
        let _maths = self.maths();
        let pattern = self.colorway_pattern(options.colorway)?;
        let fabrics = self.applique_fabrics();
        if fabrics.is_empty() {
            kasnak_render::render_png(&pattern, options)
        } else {
            kasnak_render::render_png_with_fabrics(&pattern, options, &fabrics)
        }
    }

    /// The planned pattern in the front-end binary format (see [`encode_commands`]).
    pub fn pattern_buffer(&mut self) -> Result<Vec<u8>> {
        let _maths = self.maths();
        let pattern = self.stitch_pattern()?;
        Ok(encode_commands(&pattern.commands))
    }

    /// One object's generated stitches in the front-end binary format (thread block index 0).
    pub fn object_buffer(&mut self, id: ObjectId) -> Result<Vec<u8>> {
        let _maths = self.maths();
        let s = self.object_stitches(id)?;
        Ok(encode_commands(&s.stitches))
    }

    // ----- contract additions (wave 1) -------------------------------------------------

    /// Reorder the design with `kasnak_plan::auto_sequence` (one undo step labelled
    /// "Auto-sequence"; nothing happens when the order is already optimal).
    pub fn auto_sequence(&mut self) -> Result<()> {
        let _maths = self.maths();
        let (design, results) = self.visible_results();
        // Guides never sew (OS-13): they keep their place.
        let ok: Vec<&ObjectStitches> = design
            .objects
            .iter()
            .filter(|o| o.visible)
            .zip(&results)
            .filter(|(o, _)| !o.guide)
            .filter_map(|(_, r)| r.as_ref().ok().map(|a| a.as_ref()))
            .collect();
        let order = kasnak_plan::auto_sequence(&design, &ok);
        let current: Vec<ObjectId> = design.objects.iter().map(|o| o.id).collect();
        if order != current {
            self.apply(Command::Batch {
                commands: vec![Command::Reorder { ids: order }],
                label: "Auto-sequence".into(),
            })?;
        }
        Ok(())
    }

    /// "Update to current defaults" (D-31, D-48, D-53): applies
    /// `Design::defaults_upgrade_commands` — the current `defaults_version` plus the new
    /// defaults for values the user never changed (satin density / push compensation, lock
    /// stitches) — as one undo step labelled "Update to current defaults". Nothing happens (no
    /// undo step) when the design is already current. Every object regenerates (the version
    /// is part of the stitch cache key).
    pub fn upgrade_defaults(&mut self) -> Result<()> {
        let _maths = self.maths();
        for cmd in self.design.defaults_upgrade_commands() {
            self.apply(cmd)?;
        }
        Ok(())
    }

    /// Outlines of an object (cached; transform applied).
    fn outlines_of(&mut self, object: &Object) -> Outlines {
        let portable = kasnak_core::fmath::portable();
        if let Some((o, p, r)) = self.outline_cache.get(&object.id)
            && o == object
            && *p == portable
        {
            return r.clone();
        }
        let r = guard(|| geometry::object_outlines_with(object, Some(&self.assets)))
            .map(Arc::new)
            .map_err(|e| CachedError::from_error(&e));
        self.outline_cache.insert(object.id, (object.clone(), portable, r.clone()));
        r
    }

    /// Flattened outlines of an object in design coordinates (transform applied), for the
    /// editing overlay: paths as their flattened subpaths, columns as both rails, text as glyph
    /// outlines (via `kasnak_text::expand_text`), points/stitches as open polylines (split at
    /// jumps and trims).
    pub fn object_outlines(&mut self, id: ObjectId) -> Result<Vec<Polyline>> {
        let _maths = self.maths();
        let design = self.design.clone();
        let object = design.object(id).ok_or_else(|| Error::Invalid(format!("no object {id}")))?;
        self.outlines_of(object).map(|a| (*a).clone()).map_err(|e| e.to_error())
    }

    /// Bounds of an object: its generated stitches, or its outline when generation failed.
    fn bounds_of(&mut self, object: &Object, generated: &Generated) -> Rect {
        if let Ok(s) = generated {
            let b = s.bounds();
            if !b.is_empty() {
                return b;
            }
        }
        match self.outlines_of(object) {
            Ok(polys) => geometry::polylines_bounds(&polys),
            Err(_) => Rect::EMPTY,
        }
    }

    /// Bounds of every visible object's generated stitches (outline bounds for objects whose
    /// generation failed). Objects without any geometry are left out.
    pub fn object_bounds(&mut self) -> Result<Vec<(ObjectId, Rect)>> {
        let _maths = self.maths();
        let (design, results) = self.visible_results();
        let mut out = Vec::with_capacity(results.len());
        for (o, r) in design.objects.iter().filter(|o| o.visible).zip(&results) {
            let b = self.bounds_of(o, r);
            if !b.is_empty() {
                out.push((o.id, b));
            }
        }
        Ok(out)
    }

    /// Topmost (last sewn) visible, unlocked object under `p`: inside a closed area shape
    /// (even-odd test of the transformed geometry), or within `tolerance` mm of its outline or
    /// its stitches.
    pub fn hit_test(&mut self, p: Point, tolerance: f64) -> Result<Option<ObjectId>> {
        let _maths = self.maths();
        if !p.is_finite() {
            return Ok(None);
        }
        let tol = if tolerance.is_finite() { tolerance.max(0.0) } else { 0.0 };
        let (design, results) = self.visible_results();
        let visible: Vec<&Object> = design.objects.iter().filter(|o| o.visible).collect();
        for (o, r) in visible.iter().zip(&results).rev() {
            if o.locked {
                continue;
            }
            // Extra reach for open satin paths (the path is the centre line).
            let half_width = geometry::satin_half_width(o).unwrap_or(0.0);
            let outlines = self.outlines_of(o).ok();
            let mut b = self.bounds_of(o, r);
            if let Some(polys) = &outlines {
                b = b.union(&geometry::polylines_bounds(polys));
            }
            if b.is_empty() || !b.inflate(tol + half_width + 1e-9).contains(p) {
                continue;
            }
            if let Some(polys) = &outlines {
                // Guides are thin lines (OS-13): hit near their outline only. Envelopes: the
                // warped shape.
                if !o.guide && geometry::is_area(o) {
                    let inside = if matches!(o.shape, Shape::Column { .. }) {
                        let sewn = envelope::effective(o).unwrap_or(std::borrow::Cow::Borrowed(*o));
                        geometry::point_in_rings(p, &geometry::column_rings(&sewn))
                    } else {
                        geometry::point_in_rings(p, polys)
                    };
                    if inside {
                        return Ok(Some(o.id));
                    }
                }
                if !o.guide
                    && matches!(o.shape, Shape::Text(_))
                    && geometry::point_in_rings(p, &closed_only(polys))
                {
                    return Ok(Some(o.id));
                }
                if geometry::dist_to_polylines(p, polys) <= tol + half_width {
                    return Ok(Some(o.id));
                }
            }
            if let Ok(s) = r
                && geometry::dist_to_stitches(p, &s.stitches) <= tol
            {
                return Ok(Some(o.id));
            }
        }
        Ok(None)
    }

    /// Visible, unlocked objects whose bounds lie completely inside `rect` (marquee
    /// selection). `rect` may be given with its corners in any order.
    pub fn objects_in_rect(&mut self, rect: Rect) -> Result<Vec<ObjectId>> {
        let _maths = self.maths();
        let r = Rect::from_points([rect.min, rect.max]);
        let (design, results) = self.visible_results();
        let mut out = Vec::new();
        for (o, g) in design.objects.iter().filter(|o| o.visible).zip(&results) {
            if o.locked {
                continue;
            }
            let b = self.bounds_of(o, g);
            if !b.is_empty() && r.contains(b.min) && r.contains(b.max) {
                out.push(o.id);
            }
        }
        Ok(out)
    }

    /// The planned pattern as it would be after applying `cmd`, without changing the document
    /// or history (AI proposal previews, live drag previews). Reuses the object cache and does
    /// not disturb the cached pattern of the document.
    pub fn preview_pattern(&mut self, cmd: Command) -> Result<Arc<StitchPattern>> {
        let _maths = self.maths();
        let mut scratch = (*self.design).clone();
        apply_command(&mut scratch, cmd)?;
        let view = self.sewing_view_of(&Arc::new(scratch), true);
        Ok(Arc::new(plan_design(&view.design, &view.stitches)?))
    }

    /// Document properties and the embedded preview (JPEG) of an EMB file, for showing what it
    /// is. EMB design data is vendor-encrypted and cannot be opened (PLAN D-34; see
    /// [`EMB_UNSUPPORTED`]).
    pub fn read_emb(bytes: &[u8]) -> Result<EmbInfo> {
        kasnak_file::read_emb(bytes)
    }

    // ----- assets and tracing backdrop (PLAN D-36) -------------------------------------

    /// Store an image (PNG, JPEG, WebP, BMP or GIF, at most [`MAX_ASSET_BYTES`]) as an asset
    /// and return its content-addressed name (`backdrop-<hash>.<ext>`), for
    /// `Command::SetBackdrop`. Storing is not an undo step; assets survive undo / redo and are
    /// saved in `.kas` files while the design (or an undo step) uses them. `file_name` is only
    /// used for error messages.
    pub fn put_asset(&mut self, bytes: &[u8], file_name: &str) -> Result<String> {
        let _maths = self.maths();
        if bytes.len() > MAX_ASSET_BYTES {
            return Err(Error::Invalid(format!(
                "{file_name} is too large ({} MB; the limit is {} MB)",
                bytes.len().div_ceil(1024 * 1024),
                MAX_ASSET_BYTES / (1024 * 1024)
            )));
        }
        let probe = assets::probe_image(bytes).map_err(|e| Error::Invalid(format!("{file_name}: {e}")))?;
        let name = assets::content_name(bytes, probe.ext);
        self.assets.entry(name.clone()).or_insert_with(|| Arc::new(bytes.to_vec()));
        Ok(name)
    }

    /// Bytes of a stored asset.
    pub fn asset(&self, name: &str) -> Option<Arc<Vec<u8>>> {
        let _maths = self.maths();
        self.assets.get(name).cloned()
    }

    /// Names of all stored assets (sorted).
    pub fn asset_names(&self) -> Vec<String> {
        let _maths = self.maths();
        let mut v: Vec<String> = self.assets.keys().cloned().collect();
        v.sort();
        v
    }

    /// Drop assets used neither by the design nor by any undo / redo step.
    fn prune_assets(&mut self) {
        let mut used: HashSet<String> = referenced_assets(&self.design).into_iter().collect();
        for e in self.undo.iter().chain(&self.redo) {
            used.extend(referenced_assets(&e.design));
        }
        self.assets.retain(|name, _| used.contains(name));
    }

    /// Auto-digitize the region of the backdrop image under the design point `point` (click to
    /// digitize). The point is mapped to backdrop pixels through the backdrop placement
    /// (centre, size, rotation); the resulting objects are placed back in design coordinates
    /// and added as one undo step ("Digitize region"); the region's thread is merged into the
    /// palette. `tolerance` is the ΔE76 color tolerance of the flood selection (≤ 0 =
    /// `kasnak_image::DEFAULT_REGION_TOLERANCE`). Returns the new object ids.
    pub fn digitize_backdrop_region(
        &mut self,
        point: Point,
        options: &AutoDigitizeOptions,
        tolerance: f64,
    ) -> Result<Vec<ObjectId>> {
        let _maths = self.maths();
        let backdrop = self
            .design
            .backdrop
            .clone()
            .ok_or_else(|| Error::Invalid("the design has no backdrop image".into()))?;
        let bytes = self
            .asset(&backdrop.asset)
            .ok_or_else(|| Error::Invalid(format!("backdrop image \"{}\" is missing", backdrop.asset)))?;
        let probe = assets::probe_image(&bytes)?;
        let px = (probe.width, probe.height);
        let pixel = assets::design_to_pixel(&backdrop, px, point)
            .ok_or_else(|| Error::Invalid("the point is not on the backdrop image".into()))?;
        let to_design = assets::pixel_to_design(&backdrop, px)
            .ok_or_else(|| Error::Invalid("the backdrop has an invalid size".into()))?;
        // Region coordinates are image pixels × mm_per_px; the backdrop may be stretched, so use
        // the mean scale for the digitizing parameters and the exact mapping for placement.
        let mm_per_px = (backdrop.width * backdrop.height / (px.0 as f64 * px.1 as f64)).sqrt();
        let seed = (
            (pixel.x.floor() as u32).min(px.0.saturating_sub(1)),
            (pixel.y.floor() as u32).min(px.1.saturating_sub(1)),
        );
        let (mut objects, threads) = kasnak_image::digitize_region_with_chart(
            &bytes,
            seed,
            mm_per_px,
            options,
            tolerance,
            self.digitize_chart(options),
        )?;
        if objects.is_empty() {
            return Err(Error::Invalid("no region found under the point".into()));
        }
        let place = kasnak_core::Affine::scale(1.0 / mm_per_px, 1.0 / mm_per_px).then(&to_design);
        for o in &mut objects {
            o.transform = o.transform.then(&place);
        }
        self.add_imported(objects, &threads, "Digitize region")
    }

    /// Fonts usable in text objects.
    pub fn fonts() -> FontList {
        FontList { builtin: kasnak_text::builtin_font_names(), system: kasnak_text::system_font_families() }
    }
}

/// Does `cmd` change nothing but the colorways or the comments (a `SetColorways` /
/// `SetComments`, or a batch of them)?
fn only_colorways(cmd: &Command) -> bool {
    match cmd {
        Command::SetColorways { .. } | Command::SetComments { .. } => true,
        Command::Batch { commands, .. } => !commands.is_empty() && commands.iter().all(only_colorways),
        _ => false,
    }
}

/// Asset names a design refers to.
fn referenced_assets(design: &Design) -> Vec<String> {
    let mut v: Vec<String> =
        design.backdrop.iter().map(|b| b.asset.clone()).filter(|a| !a.is_empty()).collect();
    // Embedded fonts of text objects (D-55).
    for name in text_ops::font_assets(design) {
        if !v.iter().any(|a| a == name) {
            v.push(name.to_string());
        }
    }
    // Appliqué fabric photos (AP-07).
    let photos = design.objects.iter().filter_map(|o| match &o.stitch {
        kasnak_core::StitchKind::Applique(p) => p.fabric.as_ref().and_then(|f| f.image.as_deref()),
        _ => None,
    });
    for name in photos {
        if !name.is_empty() && !v.iter().any(|a| a == name) {
            v.push(name.to_string());
        }
    }
    v
}

fn closed_only(polys: &[Polyline]) -> Vec<Polyline> {
    polys.iter().filter(|p| p.closed).cloned().collect()
}

/// Plan `stitches` (in order) for `design`.
fn plan_design(design: &Design, stitches: &[Arc<ObjectStitches>]) -> Result<StitchPattern> {
    let _maths = kasnak_core::fmath::Scope::for_version(design.settings.defaults_version);
    let machine = machine_of(design);
    let fabric = fabric_of(design);
    let refs: Vec<&ObjectStitches> = stitches.iter().map(|a| a.as_ref()).collect();
    let ctx = kasnak_plan::PlanContext { machine: &machine, fabric: &fabric };
    kasnak_plan::plan(design, &refs, &ctx)
}

/// Current UTC time for writers that store one. `None` on wasm32 (no clock there:
/// `SystemTime::now` panics on `wasm32-unknown-unknown`).
pub fn current_timestamp() -> Option<kasnak_formats::Timestamp> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
        Some(timestamp_from_unix(secs))
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}

/// UTC calendar time from seconds since 1970-01-01 (proleptic Gregorian calendar).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn timestamp_from_unix(secs: u64) -> kasnak_formats::Timestamp {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Shift the epoch to 0000-03-01 so leap days fall at the end of each 400-year era.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097); // day of era, 0..146096
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; // year of era
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // day of year (from March 1st)
    let mp = (5 * doy + 2) / 153; // month index from March
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    kasnak_formats::Timestamp {
        year: year.clamp(0, 9999) as u16,
        month: month as u8,
        day: day as u8,
        hour: (rem / 3600) as u8,
        minute: ((rem % 3600) / 60) as u8,
        second: (rem % 60) as u8,
    }
}

/// File name without directories and extension.
fn file_stem(file_name: &str) -> &str {
    let base = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    match base.rfind('.') {
        Some(i) if i > 0 => &base[..i],
        _ => base,
    }
}

/// Run `f`, turning a panic into an error on native targets (one broken object or renderer
/// must not take the application down). On wasm32 panics abort anyway.
fn guard<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
            Ok(r) => r,
            Err(payload) => {
                let msg = payload
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| payload.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "unknown panic".into());
                Err(Error::Other(format!("internal error: {msg}")))
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        f()
    }
}

/// Generate several objects (in parallel on native targets).
/// Objects with a cover key are cut by the later objects first (EF-20, see `overlaps`).
fn generate_batch(
    objects: &[(&Object, Option<&overlaps::CoverKey>)],
    env: &generation::GenEnv,
) -> Vec<Result<generation::Gen>> {
    let one = |(o, cover): &(&Object, Option<&overlaps::CoverKey>)| {
        // Per worker thread: the design's maths (D-120).
        let _maths = kasnak_core::fmath::Scope::for_version(env.version);
        guard(|| overlaps::generate_cut(o, *cover, env))
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        if objects.len() > 1 {
            use rayon::prelude::*;
            return objects.par_iter().map(one).collect();
        }
    }
    objects.iter().map(one).collect()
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

/// Apply a command to a design in place. On error the design may be partially modified;
/// [`Engine::apply`] works on a copy so the document stays unchanged.
pub fn apply_command(design: &mut Design, cmd: Command) -> Result<()> {
    // The design's maths (D-120): a command replayed outside the engine gives the same design.
    let _maths = kasnak_core::fmath::Scope::for_version(design.settings.defaults_version);
    apply_inner(design, cmd)?;
    comments::detach_missing(design);
    // D-59: linked copies follow their source after every command (same undo step).
    let attached = comments::attached_transforms(design);
    links::sync_links(design);
    comments::follow(design, &attached);
    Ok(())
}

fn apply_inner(design: &mut Design, cmd: Command) -> Result<()> {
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
            let old = std::mem::replace(slot, object);
            comments::follow(design, &HashMap::from([(old.id, old.transform)]));
        }
        Command::RemoveObjects { ids } => {
            let remove: HashSet<ObjectId> = ids.into_iter().collect();
            design.objects.retain(|o| !remove.contains(&o.id));
            design.prune_groups();
        }
        Command::Reorder { ids } => {
            if ids.len() != design.objects.len() {
                return Err(Error::Invalid("reorder must list every object exactly once".into()));
            }
            let mut by_id: HashMap<ObjectId, Object> = design.objects.drain(..).map(|o| (o.id, o)).collect();
            let mut next = Vec::with_capacity(ids.len());
            for id in &ids {
                match by_id.remove(id) {
                    Some(o) => next.push(o),
                    None => {
                        // Restore what we took (the caller works on a copy anyway).
                        next.extend(by_id.into_values());
                        design.objects = next;
                        return Err(Error::Invalid(format!(
                            "reorder must list every object exactly once (unknown or repeated id {id})"
                        )));
                    }
                }
            }
            design.objects = next;
        }
        Command::SetPalette { palette } => design.palette = palette,
        Command::SetSettings { settings } => design.settings = settings,
        Command::SetMeta { meta } => design.meta = meta,
        Command::SetBackdrop { backdrop } => design.backdrop = backdrop,
        Command::SetGroups { groups } => {
            design.groups = groups;
            design.prune_groups();
        }
        Command::SetGuides { guides } => design.guides = guides,
        Command::SetColorways { colorways } => design.colorways = colorways,
        Command::SetHoopings { hoopings } => design.hoopings = hoopings,
        Command::SetMotifs { motifs } => design.motifs = motifs,
        Command::SetRoster { roster } => design.roster = roster,
        // D-59: copies are synced by `apply_command` after the whole command (`links.rs`).
        Command::SetLinks { links } => design.links = links,
        Command::SetBranches { branches } => design.branches = branches,
        Command::SetStyles { styles } => design.styles = styles,
        Command::SetHiddenIssues { hidden } => design.hidden_issues = hidden,
        Command::SetComments { comments } => design.comments = comments,
        Command::Batch { commands, .. } => {
            for c in commands {
                apply_inner(design, c)?;
            }
        }
    }
    Ok(())
}

/// Generate one object's stitches, expanding text objects into glyphs first. Glyphs are joined
/// with jumps; the planner adds trims and lock stitches for long jumps.
///
/// Uses the generation defaults of version 1 (the behaviour before D-48); the engine itself
/// generates with the design's `defaults_version` ([`generate_object_with`]).
pub fn generate_object(
    object: &Object,
    machine: &MachineProfile,
    fabric: &FabricProfile,
) -> Result<ObjectStitches> {
    generate_object_with(object, machine, fabric, 1)
}

/// [`generate_object`] with the generation defaults of `defaults_version` (the design's
/// `settings.defaults_version`, D-31 / D-48; see `kasnak_stitch::generate_with`).
///
/// Guides (OS-13) give no stitches; envelopes (D-54) warp the shape first; text in several
/// threads comes back as one stream (the engine plans its colour changes, see `sewing`).
/// Embedded fonts need the engine's assets: use the engine for them.
pub fn generate_object_with(
    object: &Object,
    machine: &MachineProfile,
    fabric: &FabricProfile,
    defaults_version: u32,
) -> Result<ObjectStitches> {
    let _maths = kasnak_core::fmath::Scope::for_version(defaults_version);
    let env = generation::GenEnv {
        machine,
        fabric,
        version: defaults_version,
        assets: None,
        motifs: &[],
        hidden: None,
    };
    generation::generate(object, &env).map(|g| g.stitches)
}

/// Convert a machine pattern into stitch-only objects: one per color block, and blocks are
/// also split at `Stop`s (the object model cannot hold a stop inside imported stitches).
///
/// Imported objects get lock stitches disabled (the file already contains its own locks), and
/// every color block gets a thread: missing threads are filled from the default palette so
/// that consecutive blocks never share a thread (which would merge them on export). Objects
/// split at a stop share the block's thread; [`Engine::import_machine_file`] then gives them
/// distinct palette entries so the pause survives as a color change.
pub fn pattern_to_objects(pattern: &StitchPattern, name: &str) -> (Vec<Object>, Vec<Thread>) {
    // Split into (thread index, stitches) pieces at color changes and stops.
    let mut pieces: Vec<(usize, Vec<StitchCmd>)> = vec![(0, Vec::new())];
    let mut thread = 0usize;
    for c in &pattern.commands {
        match c.kind {
            CmdKind::ColorChange => {
                thread += 1;
                pieces.push((thread, Vec::new()));
            }
            CmdKind::Stop => pieces.push((thread, Vec::new())),
            CmdKind::Stitch | CmdKind::Jump | CmdKind::Trim if c.x.is_finite() && c.y.is_finite() => {
                if let Some(last) = pieces.last_mut() {
                    // The needle drop right after a cut is reached by a move, not by thread (VP3
                    // stores the move and that first stitch as one record): keep the move.
                    if c.kind == CmdKind::Stitch && last.1.last().is_some_and(|p| p.kind == CmdKind::Trim) {
                        last.1.push(StitchCmd::new(c.x, c.y, CmdKind::Jump));
                    }
                    last.1.push(*c);
                }
            }
            _ => {}
        }
    }
    pieces.retain(|(_, s)| s.iter().any(|c| c.kind == CmdKind::Stitch));

    let mut threads = pattern.threads.clone();
    let needed = pieces.iter().map(|(t, _)| t + 1).max().unwrap_or(0);
    let defaults = kasnak_core::defaults::default_palette();
    while threads.len() < needed {
        let prev = threads.last().map(|t| t.color);
        let pick = defaults
            .iter()
            .cycle()
            .skip(threads.len() % defaults.len())
            .take(defaults.len())
            .find(|t| Some(t.color) != prev)
            .cloned()
            .unwrap_or_else(|| defaults[0].clone());
        threads.push(pick);
    }
    let objects = pieces
        .into_iter()
        .enumerate()
        .map(|(i, (thread, stitches))| {
            let mut o = Object::new(Shape::Stitches { stitches }, StitchKind::Imported, thread)
                .with_name(format!("{name} #{}", i + 1));
            o.locks = LockSettings {
                tie_in: false,
                tie_off: false,
                style: LockStyle::None,
                ..LockSettings::default()
            };
            o
        })
        .collect();
    (objects, threads)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_k3;
#[cfg(test)]
mod tests_k4;
#[cfg(test)]
mod tests_k4b;
#[cfg(test)]
mod tests_k5;
#[cfg(test)]
mod tests_multi;
#[cfg(test)]
mod tests_plan;
#[cfg(test)]
mod tests_recognise;
#[cfg(test)]
mod tests_shaping;
#[cfg(test)]
mod tests_top;
#[cfg(test)]
mod tests_z_checks;
#[cfg(test)]
mod tests_z_swatches;
