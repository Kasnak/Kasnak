//! Wave K3 calls (D-49…D-53) for Kasnak Web: machine-file import options and colorway export,
//! printable reports, vector export and import, user thread charts, chart files and conversion
//! tables, the import report of the last machine file and "Update to current defaults".
//! Plain Rust, unit-tested natively.
//!
//! - Structured data is JSON (serde of the Rust types = `@kasnak/engine-api`); report images and
//!   results are bytes (`Uint8Array`), never JSON number arrays.
//! - Web lite limits: vector imports and opened files are never limited (like SVG import);
//!   "Update to current defaults" is refused with `LimitError` when it would grow a design over
//!   the stitch limit (it regenerates every object).

use crate::core::{EngineCore, WebError, WebResult, parse_id, to_json};
use kasnak_core::ObjectId;
use kasnak_engine::{
    Engine, ExportOptions, MachineImportOptions, ReportRequest, SvgImportOptions, ThreadChart,
    VectorExportOptions,
};
use serde::de::DeserializeOwned;

/// Optional options JSON; empty / `null` = defaults (the K3 option types are `#[serde(default)]`).
fn options<T: DeserializeOwned + Default>(json: &str, what: &str) -> WebResult<T> {
    let t = json.trim();
    if t.is_empty() || t == "null" || t == "undefined" {
        return Ok(T::default());
    }
    serde_json::from_str(t).map_err(|e| WebError::parse(what, e))
}

impl EngineCore {
    /// Open / import a file with machine-file import options (IO-07; `MachineImportOptions`
    /// JSON, empty = defaults). `ObjectId[]` JSON. Files always open, even over the web limits.
    pub fn open_file_with(&mut self, file_name: &str, bytes: &[u8], import: &str) -> WebResult<String> {
        let import: MachineImportOptions = options(import, "import options")?;
        to_json(&self.engine.import_file_with(file_name, bytes, &import)?)
    }

    /// Machine file of the design; `options` = `ExportOptions` JSON (`{ colorway }`, D-49).
    pub fn export_machine_with(&mut self, format: &str, export: &str) -> WebResult<Vec<u8>> {
        let format = kasnak_engine::Format::from_extension(format.trim())
            .ok_or_else(|| WebError::new("UnsupportedError", format!("unknown machine format: {format}")))?;
        let export: ExportOptions = options(export, "export options")?;
        Ok(self.engine.export_with(format, &export)?)
    }

    /// A printable PDF (OU-04…OU-07): `request` = `ReportRequest` JSON (its `logo` /
    /// `mockup_png` members are ignored), `logo` / `mockup` = PNG / JPEG bytes (empty = none).
    pub fn report(&mut self, request: &str, logo: &[u8], mockup: &[u8]) -> WebResult<Vec<u8>> {
        let request: ReportRequest = options(request, "report request")?;
        fn some(b: &[u8]) -> Option<&[u8]> {
            (!b.is_empty()).then_some(b)
        }
        Ok(self.engine.report(&request, some(logo), some(mockup))?)
    }

    /// SVG / DXF bytes (`VectorExportOptions` JSON).
    pub fn export_vector(&mut self, export: &str) -> WebResult<Vec<u8>> {
        let export: VectorExportOptions = options(export, "vector export options")?;
        Ok(self.engine.export_vector(&export)?)
    }

    /// Import PDF / AI / DXF / SVG artwork (`SvgImportOptions` JSON); `ObjectId[]` JSON. One undo
    /// step; not limited (like opening a file).
    pub fn import_vector(&mut self, file_name: &str, bytes: &[u8], import: &str) -> WebResult<String> {
        let import: SvgImportOptions = options(import, "vector import options")?;
        to_json(&self.engine.import_vector(file_name, bytes, &import)?)
    }

    /// The user's thread charts (`ThreadChart[]` JSON) for this engine.
    pub fn set_user_charts(&mut self, charts: &str) -> WebResult<()> {
        let charts: Vec<ThreadChart> =
            serde_json::from_str(charts).map_err(|e| WebError::parse("thread charts", e))?;
        self.engine.set_user_charts(charts);
        Ok(())
    }

    /// `ImportReport | null` JSON of the last machine file opened in this document.
    pub fn last_import_report_json(&self) -> WebResult<String> {
        to_json(&self.engine.last_import_report())
    }

    /// `ImportedChart` JSON of a CSV / `.kasthreads` file. Pure.
    pub fn parse_thread_chart(file_name: &str, bytes: &[u8]) -> WebResult<String> {
        to_json(&Engine::parse_thread_chart(file_name, bytes)?)
    }

    /// `ConversionRow[]` JSON (built-in charts first, then this engine's user charts).
    pub fn conversion_table_json(&self, from_id: &str, to_id: &str) -> WebResult<String> {
        to_json(&self.engine.conversion_table(from_id, to_id)?)
    }

    /// "Update to current defaults" (D-53): one undo step; `DocState` JSON. Refused with
    /// `LimitError` when the regenerated design would grow over the web stitch limit.
    pub fn upgrade_defaults(&mut self) -> WebResult<String> {
        for cmd in self.engine.design().defaults_upgrade_commands() {
            self.check_limits(&cmd)?;
        }
        self.engine.upgrade_defaults()?;
        self.state_json()
    }

    /// "Reduce thread stacks" on `ids` (`ObjectId[]` JSON; empty = the whole design): one undo step
    /// (none when nothing changes), limit-guarded; `DocState` JSON.
    pub fn reduce_thread_stacks(&mut self, ids: &str) -> WebResult<String> {
        let ids: Vec<String> = serde_json::from_str(ids).map_err(|e| WebError::parse("object id list", e))?;
        let ids = ids.iter().map(|i| parse_id(i)).collect::<WebResult<Vec<ObjectId>>>()?;
        self.guarded(|e| e.reduce_thread_stacks(&ids).map(|_| ()))?;
        self.state_json()
    }
}
