//! Platform-independent part of the bindings: everything here is plain Rust (no JS types), so it
//! is unit-tested natively. [`crate::WasmEngine`] is a thin wasm-bindgen wrapper around
//! [`EngineCore`].

use kasnak_core::{Command, Design, ObjectId, Point, Rect, StitchPattern};
use kasnak_engine::{
    Engine, Format, RenderOptions, Severity, SvgImportOptions, Warning, apply_command, encode_commands,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// An error crossing the JS boundary: `name` becomes the JS `Error.name`, `message` its message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebError {
    /// One of [`WebError::LIMIT`], `"ParseError"`, `"InvalidInputError"`, `"UnsupportedError"`,
    /// `"NotImplementedError"`, `"IoError"`, `"EngineError"`.
    pub name: &'static str,
    pub message: String,
}

impl WebError {
    /// Name of the error raised when a change would exceed the web lite limits.
    pub const LIMIT: &'static str = "LimitError";

    pub fn new(name: &'static str, message: impl Into<String>) -> Self {
        WebError { name, message: message.into() }
    }

    pub(crate) fn parse(what: &str, e: impl std::fmt::Display) -> Self {
        WebError::new("ParseError", format!("invalid {what}: {e}"))
    }
}

impl std::fmt::Display for WebError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.name, self.message)
    }
}

impl From<kasnak_core::Error> for WebError {
    fn from(e: kasnak_core::Error) -> Self {
        use kasnak_core::Error as E;
        let name = match &e {
            E::NotImplemented(_) => "NotImplementedError",
            E::Invalid(_) => "InvalidInputError",
            E::Unsupported(_) => "UnsupportedError",
            E::Parse(_) => "ParseError",
            E::Io(_) => "IoError",
            E::Other(_) => "EngineError",
        };
        WebError::new(name, e.to_string())
    }
}

/// Result type of [`EngineCore`].
pub type WebResult<T> = Result<T, WebError>;

/// Undo/redo state after a document operation (JSON shape of the TS `DocState`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocState {
    pub revision: u64,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
}

/// Web lite limits (PLAN.md §10). `None` = unlimited.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub max_stitches: Option<usize>,
    pub max_objects: Option<usize>,
}

// ----- pattern framing ---------------------------------------------------------------------

/// `"KPAT"` read as a little-endian u32.
pub const PATTERN_MAGIC: u32 = u32::from_le_bytes(*b"KPAT");
/// Version of the frame layout below.
pub const PATTERN_FRAME_VERSION: u32 = 1;
/// Size of the frame header in bytes.
pub const PATTERN_HEADER_LEN: usize = 24;

/// Frame a planned pattern for the JS side in one buffer (all integers little-endian):
///
/// ```text
/// 0   u32  magic "KPAT"
/// 4   u32  frame version (1)
/// 8   u32  revision, low 32 bits
/// 12  u32  revision, high 32 bits
/// 16  u32  command count N
/// 20  u32  byte length T of the threads JSON
/// 24  N*12 stitch buffer (docs/contracts.md: [f32 x, f32 y, u32 kind | block << 8])
/// ..  T    UTF-8 JSON array of `Thread` (one per color block)
/// ```
///
/// The stitch buffer starts at a 4-byte aligned offset so JS can view it as `Float32Array`
/// / `Uint32Array` directly.
pub fn frame_pattern(revision: u64, pattern: &StitchPattern) -> WebResult<Vec<u8>> {
    let commands = encode_commands(&pattern.commands);
    let threads = to_json(&pattern.threads)?;
    let count = u32::try_from(pattern.commands.len())
        .map_err(|_| WebError::new("EngineError", "pattern too large to transfer"))?;
    let threads_len = u32::try_from(threads.len())
        .map_err(|_| WebError::new("EngineError", "thread list too large to transfer"))?;
    let mut out = Vec::with_capacity(PATTERN_HEADER_LEN + commands.len() + threads.len());
    out.extend_from_slice(&PATTERN_MAGIC.to_le_bytes());
    out.extend_from_slice(&PATTERN_FRAME_VERSION.to_le_bytes());
    out.extend_from_slice(&(revision as u32).to_le_bytes());
    out.extend_from_slice(&((revision >> 32) as u32).to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&threads_len.to_le_bytes());
    out.extend_from_slice(&commands);
    out.extend_from_slice(threads.as_bytes());
    Ok(out)
}

/// A decoded pattern frame (used by tests; the TS side has its own decoder).
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedFrame<'a> {
    pub revision: u64,
    pub commands: &'a [u8],
    pub threads_json: &'a str,
}

/// Decode a buffer made by [`frame_pattern`].
pub fn decode_frame(bytes: &[u8]) -> WebResult<DecodedFrame<'_>> {
    let bad = |m: &str| WebError::new("ParseError", format!("bad pattern frame: {m}"));
    if bytes.len() < PATTERN_HEADER_LEN {
        return Err(bad("too short"));
    }
    let u32_at = |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    if u32_at(0) != PATTERN_MAGIC {
        return Err(bad("magic"));
    }
    if u32_at(4) != PATTERN_FRAME_VERSION {
        return Err(bad("version"));
    }
    let revision = u64::from(u32_at(8)) | (u64::from(u32_at(12)) << 32);
    let n = u32_at(16) as usize;
    let t = u32_at(20) as usize;
    let cmd_end =
        n.checked_mul(12).and_then(|b| b.checked_add(PATTERN_HEADER_LEN)).ok_or_else(|| bad("size"))?;
    let end = cmd_end.checked_add(t).ok_or_else(|| bad("size"))?;
    if end != bytes.len() {
        return Err(bad("length mismatch"));
    }
    let threads_json = std::str::from_utf8(&bytes[cmd_end..end]).map_err(|_| bad("threads utf-8"))?;
    Ok(DecodedFrame { revision, commands: &bytes[PATTERN_HEADER_LEN..cmd_end], threads_json })
}

// ----- helpers -----------------------------------------------------------------------------

pub(crate) fn to_json<T: Serialize + ?Sized>(v: &T) -> WebResult<String> {
    serde_json::to_string(v).map_err(|e| WebError::new("EngineError", format!("JSON encoding failed: {e}")))
}

pub(crate) fn parse_id(id: &str) -> WebResult<ObjectId> {
    ObjectId::parse_str(id.trim()).map_err(|e| WebError::parse("object id", e))
}

fn parse_command(json: &str) -> WebResult<Command> {
    serde_json::from_str(json).map_err(|e| WebError::parse("command", e))
}

/// Parse optional options JSON; empty string / `null` = defaults. Options structs are
/// `#[serde(default)]`, so partial objects work.
fn parse_options<T: for<'de> Deserialize<'de> + Default>(json: &str, what: &str) -> WebResult<T> {
    let t = json.trim();
    if t.is_empty() || t == "null" {
        return Ok(T::default());
    }
    serde_json::from_str(t).map_err(|e| WebError::parse(what, e))
}

fn parse_format(format: &str) -> WebResult<Format> {
    Format::from_extension(format.trim())
        .ok_or_else(|| WebError::new("UnsupportedError", format!("unknown machine format: {format}")))
}

pub(crate) fn fmt_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Does the command (or any command in a batch) add objects?
fn adds_objects(cmd: &Command) -> bool {
    match cmd {
        Command::AddObject { .. } => true,
        Command::Batch { commands, .. } => commands.iter().any(adds_objects),
        _ => false,
    }
}

/// Can the command change the stitch count?
fn changes_stitches(cmd: &Command) -> bool {
    match cmd {
        Command::AddObject { .. } | Command::UpdateObject { .. } | Command::SetSettings { .. } => true,
        Command::Batch { commands, .. } => commands.iter().any(changes_stitches),
        _ => false,
    }
}

pub(crate) const DESKTOP_HINT: &str = "Get the free Kasnak desktop app for larger designs.";

// ----- engine core -------------------------------------------------------------------------

/// The engine as seen from JS, minus the JS types.
pub struct EngineCore {
    pub(crate) engine: Engine,
    pub(crate) limits: Limits,
    system_fonts: bool,
    /// Revision at which `redo` would bring back a change that was undone because it grew the
    /// design over the web limits (see `EngineCore::guarded`); `redo` refuses there.
    pub(crate) refused_redo: Option<u64>,
}

impl Default for EngineCore {
    fn default() -> Self {
        EngineCore::new()
    }
}

impl EngineCore {
    /// Engine with an empty design, no limits and no system fonts.
    pub fn new() -> Self {
        EngineCore {
            engine: Engine::new(),
            limits: Limits::default(),
            system_fonts: false,
            refused_redo: None,
        }
    }

    /// The wrapped engine.
    pub fn engine(&mut self) -> &mut Engine {
        &mut self.engine
    }

    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Set the web lite limits (enforced by [`EngineCore::apply_json`], reported by
    /// [`EngineCore::validate_json`]).
    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
    }

    // ----- document --------------------------------------------------------------------

    pub fn state(&self) -> DocState {
        let e = &self.engine;
        DocState {
            revision: e.revision(),
            can_undo: e.can_undo(),
            can_redo: e.can_redo(),
            undo_label: e.undo_label().map(str::to_owned),
            redo_label: e.redo_label().map(str::to_owned),
        }
    }

    pub fn state_json(&self) -> WebResult<String> {
        to_json(&self.state())
    }

    pub fn design_json(&self) -> WebResult<String> {
        to_json(self.engine.design())
    }

    pub fn new_design(&mut self) -> WebResult<String> {
        self.engine.new_design();
        self.state_json()
    }

    /// Store image bytes as a design asset (tracing backdrop, D-36); returns its
    /// content-addressed name. At most `kasnak_engine::MAX_ASSET_BYTES` (25 MB).
    pub fn put_asset(&mut self, bytes: &[u8], file_name: &str) -> WebResult<String> {
        // Fonts (K4, D-55: .kasfont, TrueType, OpenType) become embedded fonts.
        if crate::k45::is_font(bytes, file_name) {
            return Ok(self.engine.put_font_asset(bytes, file_name)?);
        }
        Ok(self.engine.put_asset(bytes, file_name)?)
    }

    /// Bytes of a stored asset.
    pub fn get_asset(&self, name: &str) -> WebResult<Vec<u8>> {
        self.engine
            .asset(name)
            .map(|a| a.as_ref().clone())
            .ok_or_else(|| WebError::new("InvalidInputError", format!("no asset named {name}")))
    }

    /// EMB preview and metadata (D-34) as a frame: `u32` LE length of the metadata JSON
    /// (`title`, `author`, `subject`, `comments`, `created`, `modified`), the JSON, then the
    /// preview JPEG bytes (empty when the file has none).
    pub fn read_emb(bytes: &[u8]) -> WebResult<Vec<u8>> {
        let info = Engine::read_emb(bytes)?;
        let meta = serde_json::json!({
            "title": info.title,
            "author": info.author,
            "subject": info.subject,
            "comments": info.comments,
            "created": info.created,
            "modified": info.modified,
        });
        let json = to_json(&meta)?;
        let jpeg = info.preview_jpeg.unwrap_or_default();
        let len =
            u32::try_from(json.len()).map_err(|_| WebError::new("EngineError", "EMB metadata too large"))?;
        let mut out = Vec::with_capacity(4 + json.len() + jpeg.len());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(json.as_bytes());
        out.extend_from_slice(&jpeg);
        Ok(out)
    }

    /// Replace the document with `design` (`Design` JSON) and clear history. Used to restore
    /// the last displayed document after an engine crash; no limits apply (like opening a file).
    pub fn load_design_json(&mut self, design: &str) -> WebResult<String> {
        let design: Design = serde_json::from_str(design).map_err(|e| WebError::parse("design", e))?;
        self.engine = Engine::with_design(design);
        self.state_json()
    }

    /// Apply a command (JSON) as one undo step, refusing changes that grow the design beyond
    /// the limits. Designs already over a limit (e.g. an opened machine file) can still be
    /// edited as long as the change does not make them bigger.
    pub fn apply_json(&mut self, command: &str) -> WebResult<String> {
        let cmd = parse_command(command)?;
        self.check_limits(&cmd)?;
        self.engine.apply(cmd)?;
        self.state_json()
    }

    pub(crate) fn check_limits(&mut self, cmd: &Command) -> WebResult<()> {
        self.check_object_limit(cmd)?;
        self.check_stitch_limit(cmd)
    }

    fn check_object_limit(&mut self, cmd: &Command) -> WebResult<()> {
        let Some(max) = self.limits.max_objects else { return Ok(()) };
        if !adds_objects(cmd) {
            return Ok(());
        }
        let before = self.engine.design().objects.len();
        let mut scratch = self.engine.design().clone();
        // A command that fails here fails in `Engine::apply` with the proper error.
        if apply_command(&mut scratch, cmd.clone()).is_err() {
            return Ok(());
        }
        let after = scratch.objects.len();
        if after <= max || after <= before {
            return Ok(());
        }
        Err(WebError::new(
            WebError::LIMIT,
            format!(
                "Kasnak Web designs can have up to {} objects (this change would make {}). {DESKTOP_HINT}",
                fmt_count(max),
                fmt_count(after)
            ),
        ))
    }

    fn check_stitch_limit(&mut self, cmd: &Command) -> WebResult<()> {
        let Some(max) = self.limits.max_stitches else { return Ok(()) };
        if !changes_stitches(cmd) {
            return Ok(());
        }
        // Generation problems are reported by validate(); only count what plans.
        let Ok(preview) = self.engine.preview_pattern(cmd.clone()) else { return Ok(()) };
        let after = preview.stitch_count();
        if after <= max {
            return Ok(());
        }
        let before = self.engine.stitch_pattern().map(|p| p.stitch_count()).unwrap_or(0);
        if after <= before {
            return Ok(());
        }
        Err(WebError::new(
            WebError::LIMIT,
            format!(
                "Kasnak Web designs can have up to {} stitches (this change would make {}). {DESKTOP_HINT}",
                fmt_count(max),
                fmt_count(after)
            ),
        ))
    }

    pub fn undo(&mut self) -> WebResult<String> {
        self.engine.undo();
        self.state_json()
    }

    pub fn redo(&mut self) -> WebResult<String> {
        if self.refused_redo == Some(self.engine.revision()) && self.engine.can_redo() {
            return Err(WebError::new(
                WebError::LIMIT,
                format!("This change would make the design bigger than Kasnak Web allows. {DESKTOP_HINT}"),
            ));
        }
        self.engine.redo();
        self.state_json()
    }

    pub fn auto_sequence(&mut self) -> WebResult<String> {
        self.engine.auto_sequence()?;
        self.state_json()
    }

    // ----- stitches & analysis ---------------------------------------------------------

    /// The planned pattern, framed with [`frame_pattern`].
    pub fn pattern_frame(&mut self) -> WebResult<Vec<u8>> {
        let pattern = self.engine.stitch_pattern()?;
        frame_pattern(self.engine.revision(), &pattern)
    }

    /// The pattern after `command` (JSON) without changing the document, framed with the
    /// current revision.
    pub fn preview_pattern_frame(&mut self, command: &str) -> WebResult<Vec<u8>> {
        let cmd = parse_command(command)?;
        let pattern = self.engine.preview_pattern(cmd)?;
        frame_pattern(self.engine.revision(), &pattern)
    }

    /// The stitching the finished piece shows (D-96: no underlay, travel or locks), framed;
    /// `command` (JSON, empty or `null` = none) is applied to a scratch copy first.
    pub fn top_pattern_frame(&mut self, command: &str) -> WebResult<Vec<u8>> {
        let cmd = match command.trim() {
            "" | "null" => None,
            json => Some(parse_command(json)?),
        };
        let pattern = self.engine.top_pattern(cmd)?;
        frame_pattern(self.engine.revision(), &pattern)
    }

    /// One object's stitches in the binary stitch format (color block 0).
    pub fn object_stitches(&mut self, id: &str) -> WebResult<Vec<u8>> {
        let id = parse_id(id)?;
        Ok(self.engine.object_buffer(id)?)
    }

    pub fn object_outlines_json(&mut self, id: &str) -> WebResult<String> {
        let id = parse_id(id)?;
        to_json(&self.engine.object_outlines(id)?)
    }

    /// `{ "<id>": Rect, ... }`.
    pub fn object_bounds_json(&mut self) -> WebResult<String> {
        let map: BTreeMap<String, Rect> =
            self.engine.object_bounds()?.into_iter().map(|(id, r)| (id.to_string(), r)).collect();
        to_json(&map)
    }

    /// `"<id>"` or `null`.
    pub fn hit_test_json(&mut self, x: f64, y: f64, tolerance: f64) -> WebResult<String> {
        to_json(&self.engine.hit_test(Point::new(x, y), tolerance)?)
    }

    pub fn objects_in_rect_json(
        &mut self,
        min_x: f64,
        min_y: f64,
        max_x: f64,
        max_y: f64,
    ) -> WebResult<String> {
        let rect = Rect::new(Point::new(min_x, min_y), Point::new(max_x, max_y));
        to_json(&self.engine.objects_in_rect(rect)?)
    }

    pub fn stats_json(&mut self) -> WebResult<String> {
        to_json(&self.engine.stats()?)
    }

    /// Engine warnings plus `web_object_limit` / `web_stitch_limit` warnings when the design is
    /// over the web lite limits.
    pub fn validate_json(&mut self) -> WebResult<String> {
        let mut warnings = self.engine.validate()?;
        warnings.extend(self.limit_warnings());
        to_json(&warnings)
    }

    fn limit_warnings(&mut self) -> Vec<Warning> {
        let warning = |code: &str, message: String| Warning {
            severity: Severity::Warning,
            code: code.into(),
            message,
            object: None,
            position: None,
            stitches: None,
            hidden: false,
        };
        let mut out = Vec::new();
        let objects = self.engine.design().objects.len();
        let max_objects = self.limits.max_objects.unwrap_or(usize::MAX);
        if objects > max_objects {
            out.push(warning(
                "web_object_limit",
                format!(
                    "This design has {} objects; Kasnak Web edits designs with up to {}. You can view and export it, but changes that add objects are refused. {DESKTOP_HINT}",
                    fmt_count(objects),
                    fmt_count(max_objects)
                ),
            ));
        }
        let max_stitches = self.limits.max_stitches.unwrap_or(usize::MAX);
        let stitches = match self.limits.max_stitches {
            Some(_) => self.engine.stitch_pattern().map(|p| p.stitch_count()).unwrap_or(0),
            None => 0,
        };
        if stitches > max_stitches {
            out.push(warning(
                "web_stitch_limit",
                format!(
                    "This design has {} stitches; Kasnak Web edits designs with up to {}. You can view and export it, but changes that add stitches are refused. {DESKTOP_HINT}",
                    fmt_count(stitches),
                    fmt_count(max_stitches)
                ),
            ));
        }
        out
    }

    // ----- catalogs --------------------------------------------------------------------

    pub fn machines_json() -> WebResult<String> {
        to_json(&Engine::machines())
    }

    pub fn fabrics_json() -> WebResult<String> {
        to_json(&Engine::fabrics())
    }

    pub fn thread_charts_json() -> WebResult<String> {
        to_json(&Engine::thread_charts())
    }

    /// Fonts; system fonts are dropped unless enabled (the web edition has none).
    pub fn fonts_json(&self) -> WebResult<String> {
        let mut fonts = Engine::fonts();
        if !self.system_fonts {
            fonts.system.clear();
        }
        to_json(&fonts)
    }

    // ----- files -----------------------------------------------------------------------

    /// `.kas` replaces the document; `.svg` and machine files are added. Returns the new
    /// object ids as JSON. Files always open, even over the web limits (viewing/converting).
    pub fn open_file(&mut self, file_name: &str, bytes: &[u8]) -> WebResult<String> {
        to_json(&self.engine.import_file(file_name, bytes)?)
    }

    pub fn save_kas(&mut self) -> WebResult<Vec<u8>> {
        Ok(self.engine.save_kas()?)
    }

    /// `format`: extension such as `"dst"` (case-insensitive).
    pub fn export_machine(&mut self, format: &str) -> WebResult<Vec<u8>> {
        let format = parse_format(format)?;
        Ok(self.engine.export(format)?)
    }

    /// `options`: (partial) `RenderOptions` JSON.
    pub fn render_png(&mut self, options: &str) -> WebResult<Vec<u8>> {
        let options: RenderOptions = parse_options(options, "render options")?;
        Ok(self.engine.render_png(&options)?)
    }

    /// `options`: (partial) `SvgImportOptions` JSON. Returns the new object ids as JSON.
    pub fn import_svg(&mut self, svg: &str, options: &str) -> WebResult<String> {
        let options: SvgImportOptions = parse_options(options, "SVG import options")?;
        to_json(&self.engine.import_svg(svg, &options)?)
    }
}
