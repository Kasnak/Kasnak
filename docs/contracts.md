# Kasnak contracts (frozen APIs)

These signatures are frozen. Implementations may change freely; signatures may not change
without the PM. Additions are allowed.

## kasnak-core (PM)
The whole crate is the shared model. Key types: `Design`, `DesignSettings`, `DesignMeta`,
`Object`, `ObjectId` (UUID), `Shape` (`path` | `column` | `points` | `text` | `stitches`),
`StitchKind` (`run` | `satin` | `fill` | `contour` | `applique` | `manual` | `imported`),
`Underlay`, `LockSettings`, `Path`/`SubPath`/`PathNode`/`Polyline`, `Point`, `Rect`, `Affine`,
`Thread`, `Rgb`, `StitchCmd`, `CmdKind`, `ObjectStitches`, `StitchPattern`, `MachineProfile`,
`FabricProfile`, `Hoop`, `Command`, `Error`, `Result`, `defaults::*`.

Coordinates: mm, Y down. JSON: `serde_json` of these types is the wire format between the Rust
engine and the TypeScript front ends (enums are internally tagged with `"type"`, snake_case).

## kasnak-geom (stitch team)
Free-form; document in `docs/engine/geometry.md`.

## kasnak-stitch (stitch team)
```rust
pub struct GenContext<'a> { pub fabric: &'a FabricProfile, pub machine: &'a MachineProfile }
pub fn generate(object: &Object, ctx: &GenContext) -> Result<ObjectStitches>;
```

## kasnak-plan (engine team)
```rust
pub struct PlanContext<'a> { pub machine: &'a MachineProfile, pub fabric: &'a FabricProfile }
pub fn plan(design: &Design, objects: &[&ObjectStitches], ctx: &PlanContext) -> Result<StitchPattern>;
pub fn auto_sequence(design: &Design, objects: &[&ObjectStitches]) -> Vec<ObjectId>;
```

## kasnak-formats (formats team)
```rust
pub enum Format { Dst, Vp3, Pes, Jef, Exp }   // + extension(), display_name(), from_extension(), ALL
pub fn detect(bytes: &[u8], file_name: Option<&str>) -> Option<Format>;
pub fn read(format: Format, bytes: &[u8]) -> Result<StitchPattern>;
pub fn write(format: Format, pattern: &StitchPattern, machine: &MachineProfile) -> Result<Vec<u8>>;
```

## kasnak-threads (formats team)
```rust
pub struct ThreadChart { pub id: String, pub name: String, pub threads: Vec<Thread> }
pub fn builtin_charts() -> Vec<ThreadChart>;
pub fn ciede2000(a: Rgb, b: Rgb) -> f64;
pub fn nearest_thread(color: Rgb, chart: &[Thread]) -> Option<usize>;
```

## kasnak-file (io team)
```rust
pub fn save_kas(design: &Design, preview_png: Option<&[u8]>) -> Result<Vec<u8>>;
pub fn load_kas(bytes: &[u8]) -> Result<Design>;
```

## kasnak-svg (io team)
```rust
pub struct SvgImportOptions { pub target_width_mm: Option<f64>, pub center: bool }
pub fn import_svg(svg: &str, options: &SvgImportOptions) -> Result<(Vec<Object>, Vec<Thread>)>;
```

## kasnak-render (io team)
```rust
pub struct RenderOptions { width_px, height_px, background: Option<Rgb>, realistic, show_jumps, padding_px }
pub fn render_png(pattern: &StitchPattern, options: &RenderOptions) -> Result<Vec<u8>>;
```

## kasnak-text (text team)
```rust
pub fn expand_text(object: &Object) -> Result<Vec<Object>>;
pub fn system_font_families() -> Vec<String>;
```

## kasnak-image (image team)
```rust
pub struct AutoDigitizeOptions { width_mm, max_colors, remove_background, detail, min_region_mm2, outlines }
pub fn auto_digitize(image_bytes: &[u8], options: &AutoDigitizeOptions) -> Result<(Vec<Object>, Vec<Thread>)>;
```

## kasnak-engine (engine team)
```rust
impl Engine {
  pub fn new() -> Self; pub fn with_design(Design) -> Self;
  pub fn design(&self) -> &Design; pub fn design_arc(&self) -> Arc<Design>; pub fn revision(&self) -> u64;
  pub fn new_design(&mut self);
  pub fn apply(&mut self, cmd: Command) -> Result<()>;
  pub fn undo(&mut self) -> bool; pub fn redo(&mut self) -> bool;
  pub fn can_undo(&self) -> bool; pub fn can_redo(&self) -> bool;
  pub fn undo_label(&self) -> Option<&str>; pub fn redo_label(&self) -> Option<&str>;
  pub fn machines() -> Vec<MachineProfile>; pub fn fabrics() -> Vec<FabricProfile>; pub fn thread_charts() -> Vec<ThreadChart>;
  pub fn machine(&self) -> MachineProfile; pub fn fabric(&self) -> FabricProfile;
  pub fn object_stitches(&mut self, id: ObjectId) -> Result<Arc<ObjectStitches>>;
  pub fn stitch_pattern(&mut self) -> Result<Arc<StitchPattern>>;
  pub fn stats(&mut self) -> Result<DesignStats>;
  pub fn validate(&mut self) -> Result<Vec<Warning>>;
  pub fn load_kas(&mut self, bytes: &[u8]) -> Result<()>; pub fn save_kas(&mut self) -> Result<Vec<u8>>;
  pub fn import_file(&mut self, file_name: &str, bytes: &[u8]) -> Result<Vec<ObjectId>>;
  pub fn import_svg(&mut self, svg: &str, options: &SvgImportOptions) -> Result<Vec<ObjectId>>;
  pub fn import_machine_file(&mut self, file_name: &str, bytes: &[u8]) -> Result<Vec<ObjectId>>;
  pub fn auto_digitize(&mut self, image: &[u8], options: &AutoDigitizeOptions) -> Result<Vec<ObjectId>>;
  pub fn add_imported(&mut self, objects: Vec<Object>, threads: &[Thread], label: &str) -> Result<Vec<ObjectId>>;
  pub fn export(&mut self, format: Format) -> Result<Vec<u8>>;
  pub fn render_png(&mut self, options: &RenderOptions) -> Result<Vec<u8>>;
}
pub struct DesignStats { object_count, stitch_count, jump_count, trim_count, color_changes, stops, thread_count, width_mm, height_mm, estimated_seconds }
pub struct Warning { severity: Severity, code: String, message: String, object: Option<ObjectId>, position: Option<Point> }
pub fn apply_command(design: &mut Design, cmd: Command) -> Result<()>;
pub fn generate_object(object: &Object, machine: &MachineProfile, fabric: &FabricProfile) -> Result<ObjectStitches>;
pub fn pattern_to_objects(pattern: &StitchPattern, name: &str) -> (Vec<Object>, Vec<Thread>);
```
Re-exports: `core`, `Format`, `AutoDigitizeOptions`, `RenderOptions`, `SvgImportOptions`, `ThreadChart`.

## Front-end binary stitch buffer (engine, app, renderer, web teams)
`Engine::pattern_buffer()` / `Engine::object_buffer(id)` / `kasnak_engine::encode_commands`
return a flat little-endian buffer, **12 bytes per command**: `[f32 x_mm, f32 y_mm, u32 flags]`,
`flags = kind | (color_block << 8)`, kind: 0 stitch, 1 jump, 2 trim, 3 color change, 4 stop, 5 end.
`color_block` indexes `StitchPattern::threads` (color block 0 = first thread).

## @kasnak/renderer (renderer team → used by app and web)
```ts
export type RenderMode = 'flat' | 'realistic';
export interface ViewState { centerX: number; centerY: number; zoom: number } // world mm (Y down); zoom = CSS px per mm
export interface RenderOptions {
  mode: RenderMode;
  showJumps: boolean;
  progress?: number;          // draw only the first N commands (simulator); undefined = all
  background?: string;        // CSS hex; undefined = transparent
  dimmed?: boolean;           // draw the main pattern faded (e.g. while editing)
}
export interface StitchRenderer {
  setPattern(buffer: ArrayBuffer, threadColors: string[]): void;        // '#rrggbb' per color block
  setOverlay(buffer: ArrayBuffer | null, color: string): void;          // highlight (selected object)
  setView(view: ViewState): void;
  setOptions(options: Partial<RenderOptions>): void;
  resize(cssWidth: number, cssHeight: number, devicePixelRatio: number): void;
  render(): void;
  dispose(): void;
  readonly commandCount: number;
}
export function createStitchRenderer(canvas: HTMLCanvasElement): StitchRenderer;
export function decodeStitchBuffer(buffer: ArrayBuffer): { x: Float32Array; y: Float32Array; kind: Uint8Array; block: Uint32Array };
```
Screen mapping: `screenX = (x - centerX) * zoom + cssWidth / 2`, `screenY = (y - centerY) * zoom + cssHeight / 2`.

---

## Wave-1 additions (PM, 2026-10-17)

### kasnak-core
- `FontRef::Builtin { name }` (JSON `{"source":"builtin","name":"kasnak-sans"}`) — the **default**
  font (`DEFAULT_BUILTIN_FONT = "kasnak-sans"`), available on every platform incl. the web.
- `TextSpec::weight` (1.0 = normal; > 1 bolder).
- `SatinParams::width` (default 3.0): column width when a satin object's shape is an **open** path
  (the path is the centre line). Closed path = auto columns; `Shape::Column` = explicit rails.
- `DesignSettings::thread_chart: Option<String>`.
- **Origin:** design `(0,0)` is the hoop centre.
- **Thread changes:** the planner always emits `ColorChange` for a thread change (the next thread
  in `StitchPattern::threads`). `Stop` is only a pause without thread change (applique). Writers
  encode both per format and machine profile.

### kasnak-engine (engine team implements; signatures frozen)
```rust
impl Engine {
  pub fn auto_sequence(&mut self) -> Result<()>;                              // one undo step
  pub fn object_outlines(&mut self, id: ObjectId) -> Result<Vec<Polyline>>;   // design coords
  pub fn object_bounds(&mut self) -> Result<Vec<(ObjectId, Rect)>>;
  pub fn hit_test(&mut self, p: Point, tolerance: f64) -> Result<Option<ObjectId>>;
  pub fn objects_in_rect(&mut self, rect: Rect) -> Result<Vec<ObjectId>>;
  pub fn preview_pattern(&mut self, cmd: Command) -> Result<Arc<StitchPattern>>; // no commit
  pub fn fonts() -> FontList;                                                  // { builtin, system }
}
```
One object that fails to generate must **not** fail the whole pattern: it is skipped and reported
by `validate()` as a `Severity::Error` warning with the object id.

### kasnak-text
`pub fn builtin_font_names() -> Vec<String>` (default first).

### kasnak-ai (AI team implements; desktop only)
See the crate docs: `ProviderKind`, `ProviderConfig`, `ChatMessage`, `AssistantTurn`,
`default_providers`, `assistant_turn` (async; runs tools on a scratch copy and returns one
proposed `Command::Batch`), `list_models`, `test_connection`, `store_api_key`, `load_api_key`,
`delete_api_key`.

### Front ends
- `packages/engine-api` (PM): `types.ts` mirrors the serde JSON of the Rust types; `api.ts` defines
  `EngineApi`, `HostApi`, `AiApi`, `Features`, `DocState`, `PatternData`; `defaults.ts` mirrors
  Rust defaults. All engine calls are async.
- `@kasnak/ui` exports `KasnakApp(props: { engine: EngineApi })` and the stylesheet
  `@kasnak/ui/styles.css`. Styling: plain CSS with CSS custom properties (light/dark), Radix
  primitives for dialogs/menus, lucide icons, Zustand store, i18next (en, tr).
- Desktop adapter: `apps/desktop/src/engine/` (Tauri `invoke`; binary payloads via
  `tauri::ipc::Response` / raw request bodies).
- Web adapter: `@kasnak/engine-wasm` exports `createWasmEngine(): Promise<EngineApi>` (engine in a
  Web Worker). Web lite features: no AI, no auto-digitize, no system fonts, flat rendering only,
  no advanced stitches; limits 30,000 stitches / 50 objects (PLAN.md Q-08).

---

## Later additions (2026-10-17, after wave 1)

All additive and documented at their definition; decisions in PLAN.md §2.
- **core:** `SatinParams::{centre_line, angle_deg}`, `TextSpec::angle_deg` (D-28),
  `DesignSettings::defaults_version` (D-31), `Design::backdrop` + `Command::SetBackdrop` (D-36);
  density convention (D-33).
- **kasnak-tools** (D-32): `ToolDef`, `ToolOptions`, `ToolOutput`, `definitions`, `call`,
  `instructions`, `design_context` — one tool set for the assistant, MCP and WebMCP.
- **kasnak-mcp** (D-32): `EngineAccess`, `SharedEngine`, `start_http`, `serve_stdio`,
  `bridge_stdio_to_app`, connection file helpers, `client_snippets` (see `docs/mcp.md`).
- **kasnak-file:** `read_emb`/`EmbInfo` (D-34), `thumbnail.jpg` + `read_thumbnail_jpeg` (D-35),
  `KasSave`/`save_kas_with`, `read_metadata`.
- **kasnak-image:** `analyze_image`, `digitize_region`.
- **kasnak-engine:** `read_emb`, `put_asset`/`asset`, `digitize_backdrop_region`,
  `DesignStats::distinct_threads`.
- **@kasnak/engine-api:** optional `analyzeImage`, `readEmb`, `putAsset`, `getAsset`,
  `digitizeBackdropRegion`, `mcp`, `onDocumentChanged`, `documentId`, `createDocument`,
  `activate`, `closeDocument`, `listDocuments`, `setSelection`; HostApi `startupFile`,
  per-document `autosave`/`clearRecovery`, `takeRecoveries`, `onOpenFiles`.

### @kasnak/renderer — simulation additions (D-41)
Additive: fractional `progress` (partial last stitch), `setOptions({ simulation: { untrimmedJumps, needle,
recent, recentColor } | null })`, helpers `needleState(data, progress)`, `eventsBetween(data, from, to)`,
`blockRanges(data)`, and `createStitchRenderer(canvas, { preferBackend?, preserveDrawingBuffer? })`.
See `docs/renderer.md` §8.

---

## Waves K1 / K2 (2026-10-18, D-42…D-46)

The tool catalogue (`docs/tools-catalogue.md`) is delivered in waves. K1 = everyday editing,
arranging and image input; K2 = stitch quality and everyday stitch types. All additions are
additive; fields missing in older files load with the **old** behaviour (D-45).

### kasnak-core (done, PM)
- `Design::{groups: Vec<Group>, guides: Vec<Guide>}`, `Group { id, name, parent, members, collapsed }`,
  `Guide { orientation, position }`, `Command::{SetGroups, SetGuides}`, `Design::prune_groups()`,
  `Design::group_of(id)` (D-43). Engines prune after `RemoveObjects` and `SetGroups`.
- `DesignSettings::{custom_hoop, custom_fabric, start, end, travel_length}`, `Anchor { Auto, Centre,
  Point { at } }`, `Hoop::shape` / `HoopShape { Rect, Oval }` (D-44, SQ-07, SQ-11).
- `Object::{angle_lines: Vec<[Point; 2]>, remove_overlaps: Option<bool>, connector: Connector}` (`remove_overlaps` and `skip_hidden_edge_run` unset = the design default, `Object::removes_overlaps(defaults_version)`: off before defaults v6, on from v6 except shading),
  `Connector { Auto, Trim, Travel, Stop }`.
- `RunParams::{style: RunStyle, passes}`, `RunStyle { Plain, Back, Stem{width}, Blanket{tooth_length,
  spacing, flip}, Alternating{every}, Handmade{randomness} }`.
- `SatinParams::{auto_spacing, pull_comp_sides, push_comp, corner, layers, along, keep_long,
  rough_edge, density_profile}`, `CornerStyle`, `RoughEdge { amount, randomness, sides }`,
  `EdgeSides`, `DensityProfile { stops: Vec<DensityStop { at, factor }> }`.
- `FillParams::{random_offset, rough_edge, density_profile}`.
- `AppliqueParams::{cover: AppliqueCover, cut_line}`.
- New kinds `StitchKind::{Stipple(StippleParams), Cross(CrossParams), OpenFill(OpenFillParams)}`
  (`"stipple"`, `"cross"`, `"open_fill"`), `OpenPattern`, `defaults::knockdown_params()`.
- `DEFAULTS_VERSION = 2`.

### kasnak-engine (engine team)
```rust
pub mod shaping {                       // pure functions, design mm, corner nodes out
    pub enum BoolOp { Union, Subtract, Intersect, Xor }      // serde snake_case
    pub enum JoinStyle { Round, Miter, Bevel }               // serde snake_case
    pub fn boolean(op: BoolOp, a: &Path, b: &Path) -> Result<Path>;
    pub fn offset(path: &Path, distance: f64, join: JoinStyle) -> Result<Path>;
    pub fn simplify(path: &Path, tolerance: f64) -> Result<Path>;
    pub fn break_apart(path: &Path) -> Result<Vec<Path>>;
    pub fn divide(paths: &[Path], overlap: f64) -> Result<Vec<Path>>;
    pub fn knife(path: &Path, line: &[Point], overlap: f64) -> Result<Vec<Path>>;
}
impl Engine {
    pub fn outline_of(&mut self, ids: &[ObjectId]) -> Result<Path>;
    pub fn density_grid(&mut self, cell: f64) -> Result<DensityGrid>;
    pub fn thread_stacks(&mut self) -> Result<Vec<ThreadStack>>; // spots over MAX_LAYERS = 6
    pub fn reduce_thread_stacks(&mut self, ids: &[ObjectId]) -> Result<usize>; // one undo step
    pub fn thread_stack_fix(&self, ids: &[ObjectId]) -> Result<Vec<Command>>;
    pub fn preview_colors(image: &[u8], options: &AutoDigitizeOptions) -> Result<ColorPreview>;
}
pub struct DensityGrid { pub origin: Point, pub cell: f64, pub cols: u32, pub rows: u32, pub layers: Vec<u8> }
pub struct ThreadStack { pub area_mm2: f64, pub most: f32, pub at: Point }
```
Planning honours `connector`, `remove_overlaps`, `settings.{start, end, travel_length}`; hoop and
fabric lookups honour `custom_hoop` / `custom_fabric` (and oval hoops in validation).

### kasnak-image (image team)
`AutoDigitizeOptions::{crop: Option<CropRect { x, y, width, height }>, brightness, contrast,
sharpen, thread_chart: Option<String>, region_mode: RegionMode}` (all `#[serde(default)]`),
`RegionMode { Fill, Satin, CentreRun, OutlineRun }`,
`pub fn preview_colors(image: &[u8], options: &AutoDigitizeOptions) -> Result<ColorPreview>`,
`ColorPreview { png, width_px, height_px, palette: Vec<String>, thread_names: Vec<String> }`.

### kasnak-stitch (stitch team)
Implements every new parameter and the three new kinds (`generate` dispatch). Random effects are
seeded from the object id.

### @kasnak/engine-api (done, PM)
Types mirror all of the above (`Group`, `Guide`, `Anchor`, `Connector`, `RunStyle`, `CornerStyle`,
`RoughEdge`, `DensityProfile`, `AppliqueCover`, `StippleParams`, `CrossParams`, `OpenFillParams`,
`RegionMode`, `ColorPreview`, `BoolOp`, `JoinStyle`, `DensityGrid`); new commands `set_groups`,
`set_guides`. Optional EngineApi members: `previewColors(image, options)`, `geometry: GeometryApi`
(`outline`, `boolean`, `offset`, `simplify`, `breakApart`, `divide`, `knife`), `densityGrid(cell)`.
Defaults: `defaultStipple`, `defaultCross`, `defaultOpenFill`, `knockdownParams`,
`defaultRoughEdge`, `DEFAULTS_VERSION`.

### Versioned generation (D-48)
- `kasnak_stitch::generate_with(object, ctx, defaults_version) -> Result<ObjectStitches>`;
  `generate` = version 1 (exact pre-K2 behaviour). Version ≥ 2 = defaults v2 (split satin, short
  stitches, underlay and travel tuned to `docs/quality/reference-metrics.md`).
- `kasnak_text::expand_text_with(object, defaults_version)`; `expand_text` = version 1 (glyph
  satins with fixed spacing and no push compensation).
- `kasnak_engine::generate_object_with(object, machine, fabric, defaults_version)`; the engine
  passes `design.settings.defaults_version` and keys its stitch cache on it.
- `LockStyle::RunBack`, `LockSettings::{tie_off_style, tie_off_length, tie_off_count}` and
  `LockSettings::tie_off_settings()`.

---

## Wave K3 (2026-10-18, D-49…D-52): production, threads and output

### kasnak-core (done, PM)
- `Design::colorways: Vec<Colorway>`, `Colorway { name, threads: Vec<Option<Thread>>, fabric_color }`,
  `Command::SetColorways`, `Design::colorway_palette(index)`, `Design::colorway_fabric(index)` (D-49).
- `DesignSettings::{fabric_color, needles, custom_machine}` (CO-08, CO-14, OU-03).

### @kasnak/engine-api (done, PM)
Types: `Colorway`, `ThreadUsage` (+ optional `DesignStats.thread_usage`), `ExportOptions`,
`MachineImportOptions`, `VectorExportOptions`, `ReportKind`, `ReportRequest`, `RenderOptions.colorway`,
`LibraryEntry`, `ConvertResult`, `LibraryApi`; command `set_colorways`.
EngineApi: `openFile(fileName, bytes, options?)`, `exportMachine(format, options?)`, optional
`report`, `exportVector`, `importVector`, `setUserCharts`. HostApi: optional `library`,
`removableDrives`, `writeFile`, `revealPath`. AiApi: optional `suggestRegions` (AD-10).
Binary fields (`ReportRequest.logo`, `mockup_png`, results) travel as binary in both adapters, never
as JSON number arrays.

### Rust owners (to implement; serde JSON must match the TypeScript above)
- **formats** (`kasnak-formats`, `kasnak-threads`): `MachineImportOptions` and reading with options;
  more readers (OU-02, read first, write only when verified); a `Point` start anchor kept in written
  files (SQ-11); needles where a format stores them; user charts: CSV / `.kasthreads` parse + write,
  chart-to-chart conversion table.
- **io** (`kasnak-report` new, `kasnak-svg`, `kasnak-render`, `kasnak-file`): PDF reports and contact
  sheets (D-50); SVG / DXF export of outlines, stitches and appliqué pieces; PDF / AI vector import;
  renders, thumbnails and `.kas` metadata use needle-drop bounds (not anchor moves).
- **engine** (`kasnak-engine`): thread usage in stats; colorway in render / export / report;
  `custom_machine` lookup; `set_user_charts`; forwarding `report`, `export_vector`, `import_vector`,
  machine import with options; a pure `convert_file` helper for batch conversion.

---

## Waves K4 / K5 (2026-10-19, D-54…D-61): lettering, personalisation, large layouts, decorative patterns

### kasnak-core (done, PM)
- `TextSpec::{glyph_overrides, border, shadow, alternate_threads, vertical, letter_order, placeholder}`
  with `GlyphOverride`, `TextBorder` / `BorderStitch`, `TextShadow` / `ShadowStitch`, `LetterOrder`.
- `Object::{guide, envelope, pins}` with `Envelope { top, bottom, preset }` (normalised cubic Bezier
  edges) and `FunctionPin { at, kind: PinKind }`.
- `FillParams::{radial_centre, guide_curves, texture, stamps, split_lines}`, `FillTexture`;
  `StitchKind::{MotifRun(MotifRunParams), MotifFill(MotifFillParams)}` ("motif_run", "motif_fill");
  `AppliqueParams::fabric` (`AppliqueFabric`); `OpenPattern::Lattice`.
- `DesignSettings::{basting, basting_margin, hooping, lace}` with `Basting`, `HoopingSettings`.
- `Design::{hoopings, motifs, roster, links, branches, styles}` with `Hooping`, `Motif` / `MotifKind`,
  `Roster`, `Link` / `LinkKind` / `MirrorAxis`, `BranchUnit`, `NamedStyle`; commands `SetHoopings`,
  `SetMotifs`, `SetRoster`, `SetLinks`, `SetBranches`, `SetStyles`.
All defaults mean "no effect"; older files load and sew unchanged.

### @kasnak/engine-api (done, PM)
Types mirror the above plus `FontInfo`, `NamedFile`, `MotifInfo`, `HoopingPlan`. Optional EngineApi:
`fontInfo`, `textToObjects`, `convertFont`, `exportRoster`, `hoopingPlan`, `exportHoopings`,
`splitObjectAt`, `batchApplique`, `builtinMotifs`, `motifFromObject`.

### Rust owners (to implement)
- **text** (`kasnak-text`): glyph overrides, borders / shadows / alternating threads, vertical layout,
  letter order, envelopes for text, font info (size ranges), more built-in fonts (D-55), `.kasfont`
  conversion and embedded fonts, satin columns for outline fonts (LT-24), text to objects.
- **engine** (`kasnak-engine`, `kasnak-plan`): guides never stitched, envelopes for any object (warp in
  kasnak-geom), pins, roster export, hooping split / plan / export with registration marks and basting,
  link syncing, branch units / redwork routing, split at point, appliqué batching.
- **stitch** (`kasnak-stitch`): motif run / fill / column with a built-in original library, radial,
  guided, textured and stamped fills, split lines, lattice, appliqué fabric data for renderers.
- **image** (`kasnak-image`): "outlines only" option producing guide objects (AD-06).

## K4 / K5 completion (2026-10-25, D-63, D-64)

- **kasnak-core:** `DEFAULTS_VERSION = 4` (D-64: run-lettering joins, one-piece outline-font Run);
  `GlyphStitch::Outline` (hollow letters: both stroke edges, two passes in the same holes).
- **@kasnak/engine-api:**
  - `GlyphStitch` gains `'outline'`; `DEFAULTS_VERSION = 4`.
  - `putAsset` also takes fonts (`.kasfont`, TrueType / OpenType) and returns `font-<16 hex>.<ext>` for
    `{ source: 'embedded', asset }`.
  - `HoopingPlan.hoopings[i].marks_in? / marks_out?`: registration-mark centres (design mm), sewn first /
    sewn last.
  - `HostApi.openPersonalise?(kas, name)` (web): open the personalisation mode with the given design.
- **kasnak-text:** feature `external-fonts` (on for wasm32 only, via kasnak-wasm): built-in fonts are
  registered at run time (`register_builtin_font`, `builtin_font_files`, `missing_builtin_fonts`);
  native builds keep them compiled in (D-63).

## Wave Z (D-66): simplify, swatches, checks, agent tools

### Engine calls (desktop and web adapters)
- `simplifyDesign(options)` → `SimplifyResult` and `makeSwatches(id, options)` → `Command[]`: pure; the
  UI applies the commands as one `batch`. Desktop: Tauri commands `simplify_design { doc, options }`,
  `make_swatches { doc, id, options }` (`engine_z.rs`). Web: wasm `simplifyDesign(optionsJson)`,
  `makeSwatches(id, optionsJson)` (`z.rs`), worker methods of the same names; offered by presence.
  The JSON is the serde JSON of `kasnak_engine::{SimplifyOptions, SimplifyResult, SwatchOptions}`.
- `measure()` → `StitchMetrics` and `cuts()` → `CutInfo[]`: kasnak-measure on the planned pattern with
  the document's design and machine (shape-aware and machine numbers filled). Desktop: Tauri commands
  `measure { doc }`, `cuts { doc }`; web: wasm / worker `measure()`, `cuts()`. The JSON is the crate's
  serde output **as is**; it differs from the TS types in api.ts: `colour_changes` (TS
  `color_changes`), `sewing_time_s` (TS `time_s`), and more fields (`trims_at_block_end`,
  `connectors`, `locks`, `stitch_length`, `zero_length_stitches`, `machine_max_stitch_mm`,
  `over_machine_max`, `density`, `satin_pile`, `satin_spacing`, `fill`,
  `sewing_time_locked_moves_cut_s`, `bounds`, `width_mm`, `height_mm`, `shape`). `CutInfo` adds
  `gap_mm` and `locked`; `reason` is one of `colour_change`, `end`, `forced_by_object`,
  `between_letters`, `gap`, `short_gap` (TS comment says `color_change`).

### Agent tools (kasnak-tools; assistant, MCP and WebMCP alike)
- **Strict arguments:** a call with an argument the tool does not take fails with
  "`<tool>` does not take `x`; it takes: a, b, …". Accepted aliases: `id` / `object_ids` for `ids`,
  `operation` for `op`, and a few per tool (`defs.rs` `ALIASES`). `set_params` keeps taking its
  parameters flat when `params` is omitted (it checks those keys itself). `ToolDef.read_only` says
  which tools only read.
- **`terse: true`** on every tool that changes the design (not `export_design` / `save_design`):
  the answer is `{ok, changed, added: [short ids], added_names, new_issues: [{severity, code,
  message, object?, position?}]}`; new = not reported before the call (code, object, position at
  0.1 mm), hidden issues left out. MCP / WebMCP then omit the "Changes:" lines.
- **`batch {steps: [{tool, args}]}`**: the steps run on a private copy of the document (design,
  user thread charts, assets); only if every step succeeds is the difference applied as one exact
  command (one undo step, label "Batch (n changes)" or the single change line). A failure applies
  nothing and reads "step N (tool) failed, nothing was applied: …". Not inside a batch: `batch`,
  `undo`, `redo`, `open_file`, `save_design` (the assistant also refuses its hidden tools there).
  The answer is `{ok, steps: [each step's result]}`; every step that changed the design has
  `added` (short ids, possibly empty).
- **References:** a string argument (anywhere in a step's args, also inside lists) that is exactly
  `$N` or `$N.path` is replaced by step N's result or a part of it: N counts from 0 and must be an
  earlier step; `path` = object keys and list positions joined by dots (`[A-Za-z0-9_]+`), e.g.
  `"$0.added.0"`, `"$0.id"`, `"$2"`. `"$$…"` is the literal text `"$…"`; other strings are untouched.
- **Measurement tools (read-only):** `measure_stitching` (`{metrics}`; with `before` = an earlier
  result or its `metrics`, also `changed: {path: {before, after, better}}` over fifteen
  lower-is-better metrics and `verdict` same / better / worse / mixed) and `get_cuts` (`count`,
  `by_reason`, up to 200 cuts `{at, x, y, reason, gap_mm, locked}`).
- **New tools:** `review_design` (read-only: issues by severity, hidden ones counted as
  `hidden_issues`, stats, the stitch `metrics`, up to three `time_savers` from `simplify_design` dry runs), `simplify_design`
  (`threads`, `min_detail_mm`, `connect_mm`, `group_threads`, `unite`, `dry_run`; answers
  `before` / `after` totals and `saves_s`), `make_swatches`, `hide_issue` / `unhide_issue` (`code`,
  `object`; `SetHiddenIssues`; hiding needs a current issue), `set_check_limits` (the ten
  `CheckLimits` fields, null = built-in). Check limits live on the machine profile: on the design's
  custom machine it is updated in place; a built-in machine is first copied into the design as
  "<model> (custom)" (a design holds one custom machine, so an unused one is replaced).
  `run_validation` marks hidden issues `hidden: true` and counts them.
- `diff_commands` (open / new / batch) now carries `hidden_issues` (`SetHiddenIssues`).

## Canvas comments

- **kasnak-core:** `Design::comments: Vec<Comment { id, at, text, object, resolved, author, created }>`
  (`CommentAuthor::{User, Assistant}`, `CommentId`), omitted from the JSON when empty (old files and
  goldens unchanged); `Command::SetComments { comments }` ("Change comments").
- **kasnak-engine:** a comment attached to an object follows the object's transform changes
  (`UpdateObject`, also linked copies); comments of deleted objects are detached and keep their place;
  comment-only commands keep the planned pattern (no replanning). Comments never reach generation,
  planning, machine files, renders, reports or statistics.
- **kasnak-tools:** `list_comments` (read only), `add_comment`, `resolve_comment`; open comments in
  `design_context`; `diff_commands` carries `comments` (`SetComments`, last).
- **@kasnak/engine-api:** `Design.comments?: DesignComment[]`, `{ type: 'set_comments', comments }`.

## In-app updates (D-68)

- **@kasnak/engine-api:** `HostApi.updates?: UpdatesApi` (desktop): `check()` → `UpdateInfo | null`
  (`version`, `notes?`, `date?`; rejects when the feed can't be reached) and
  `install(onProgress?)` (download, signature check, passive installer; Kasnak closes). The web
  edition has none.
- **kasnak-desktop:** commands `update_check` and `update_install` (progress through a channel of
  `{ done, total }`), `src-tauri/src/updates.rs`.

## Kasnak's own title bar (D-71)

- **@kasnak/engine-api:** `HostApi.window?: WindowApi` (desktop on Windows): `minimize`,
  `toggleMaximize`, `close` (a normal close request: the unsaved-changes question still comes),
  `startDragging` (from a mousedown), `isMaximized`, `onMaximizedChange(listener)` → unsubscribe.
  Where it is present the UI draws the title bar with the tabs; elsewhere the system one stays.

## Tartan and multicolour satin (FS-20, OS-15)

Objects sewn in several threads, one colour block per thread. Additive (D-45): designs without
the new kind or field load, save and sew byte-identically; `DEFAULTS_VERSION` is unchanged.

- **kasnak-core:**
  - `StitchKind::Tartan(TartanParams)` (`"tartan"`), `TartanParams { sett: Vec<TartanStripe>,
    mirror, angle_deg, spacing, stitch_length }` (struct-level `serde(default)`), `TartanStripe {
    width, thread }`. Defaults: sett 6 mm slot 0, 1.5 mm slot 1, 3 mm slot 2; mirror on; angle 0;
    spacing 0.8 (each layer, measured like `FillParams::spacing`); stitch length 3 mm. Empty sett =
    one stripe in the object's thread. Mirror: A B C → A B C B A ….
  - `SatinParams::lanes: Vec<SatinLane>` (`serde(default, skip_serializing_if = "Vec::is_empty")`),
    `SatinLane { thread, fraction }`: lanes from side A (rail A; a centre line's right side) to
    side B, shares normalised; fewer than 2 = one colour (old behaviour), more than 4 ignored.
  - `StitchKind::extra_threads()`: palette slots of stripes / lanes (validation, tools, simplify).
- **kasnak-stitch:** `generate_blocks(object, ctx, version, extras) -> Result<(ObjectStitches,
  ThreadBlocks)>`, `ThreadBlocks = Vec<(first command index, palette slot)>` (empty for objects sewn
  in their own thread). `generate_full` returns the same stitches (blocks joined by jumps). Tartan:
  per thread in sett order its warp stripes (rows at `angle_deg`) then its weft stripes (rows at
  +90°), each an open tatami; underlay under the whole shape at the start of the first block.
  Multicolour satin: underlay of the whole column in the first block, then each lane as satin
  between interpolated rails.
- **kasnak-engine:** non-text objects get their thread runs from `generate_blocks`, so the sewing
  view splits them into parts like text in several threads (colour changes, locks, colourways,
  thread usage). `thread_out_of_range` also checks stripe and lane threads; Simplify's thread
  merging remaps them.
- **@kasnak/engine-api:** `TartanParams`, `TartanStripe`, `SatinLane`, `SatinParams.lanes?`,
  `StitchKind` `'tartan'`, `defaultTartan()`, `defaultStitch('tartan')`.
- **kasnak-tools:** `set_stitch_type` / `add_shape` type `tartan` (alias `plaid`); `set_params`
  keys `sett` (`[{width, thread}]` or `[[width, thread]]`, 1–24 stripes, width 0.5–100), `mirror`,
  tartan `spacing` 0.4–3 / `stitch_length` 1.5–7 / `angle_deg`, and satin `lanes` (2–4 lanes
  `[{thread, fraction}]`, `[[thread, fraction]]` or `[thread, …]` for equal lanes; `[]` / null =
  one colour). Threads are checked against the palette.

## Ripple fill and break into columns (MA-12, MA-16)

Additive (D-45): no older file has the new kind; designs without it load, save and sew
byte-identically; `DEFAULTS_VERSION` is unchanged.

- **kasnak-core:** `StitchKind::Ripple(RippleParams)` (`"ripple"`), `RippleParams { spacing,
  stitch_length, spiral, repeats }` (struct-level `serde(default)`). Defaults: rows 3 mm apart,
  stitch length 2.5 mm, rings (`spiral: false`), `repeats` 1 (3 = triple run, each stitch forward,
  back, forward; the MA-12 brief called it passes, but `passes` already means sewing the whole line
  again in `RunParams`).
- **kasnak-stitch:** ripple = the contour levels (ring 0 on the outline, then one `spacing` in per
  ring): one spiral when every level is a single region without holes, else rings, each started at
  its point nearest the needle; the next ring is the nearest one not sewn yet, reached by one
  short stitch onto it, other gaps by a travel run inside the shape (a jump only without a route).
  `Underlay::Auto` = none. `break_into_columns(object, ctx, version) -> Result<Vec<Object>>`: the
  objects a satin path is sewn as, in sewing order and direction (see the doc comment).
- **kasnak-engine:** `Engine::break_into_columns(id) -> Result<Vec<ObjectId>>`, one undo step
  `BREAK_INTO_COLUMNS_LABEL` ("Break into columns"); text objects: the letters as objects, the
  satin path letters broken into columns. New objects replace the object in place, grouped.
- **@kasnak/engine-api:** `RippleParams`, `StitchKind` `'ripple'`, `defaultRipple()`,
  `defaultStitch('ripple')`; `EngineApi.breakIntoColumns?(id): Promise<DocState>` (wasm
  `breakIntoColumns`, desktop command `break_into_columns { doc, id }`).
- **kasnak-tools:** `set_stitch_type` / `add_shape` type `ripple` (aliases `ripple_fill`, `echo`,
  `echo_quilting`; `ripple_spiral` = spiral on); `set_params` ripple `spacing` 1–15,
  `stitch_length` 1–6, `spiral`, `repeats` 1 / 3 (alias `passes`); `shape_objects` op
  `break_into_columns` (one object per call).

## Final look: the finished piece (D-96)

Drawing only: machine files, the planned pattern and every count are unchanged (engine test
`tests_top::top_pattern_leaves_the_sewn_pattern_and_machine_files_byte_identical`).

- **kasnak-engine:** `Engine::top_pattern(cmd: Option<Command>) -> Result<StitchPattern>`: every
  visible object generated as sewn but without underlay (text without its lettering underlay), in
  sewing order (the sewing view: guides left out, multi-thread text in parts), joined by jumps; a
  colour change where the next object's thread differs; ends with `End`. No travel, locks, trims,
  basting or marks. `cmd` is applied to a scratch copy first (the active colourway's palette). The
  generated objects go through the preview cache; the document, its cache and planned pattern are
  untouched (`src/top.rs`).
- **@kasnak/engine-api:** `EngineApi.topPattern?(command?: Command | null): Promise<PatternData>`
  (desktop command `top_pattern { doc, command }`, wasm `topPattern(commandJson | "")`, both a
  pattern frame like `pattern`).
- **@kasnak/renderer:** `ExtendedRenderOptions.spread?: boolean` (default false): fill and satin
  threads at least the thread width and 1.08 × their spacing, lit evenly across, over a matte band
  1.15 × two spacings wide, later runs on top; running stitches unchanged (docs/renderer.md §11). Helpers `spreadOf`, `coreWidth`,
  `bandWidth`, `SPREAD_FACTOR`, `CORE_FACTOR`, `SPREAD_OPEN_MM`.
- **UI:** Final look draws `topPattern` with `spread` in every scene and in its PNG export; the
  "Show all stitches" switch (`finalLook.allStitches`) draws the canvas pattern as before. Engines
  without `topPattern` get the full pattern with `spread`.
