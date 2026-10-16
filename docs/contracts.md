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
