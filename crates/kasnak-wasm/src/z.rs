//! Wave Z (D-66) calls for Kasnak Web: "Simplify design", test swatches (both pure: they
//! return commands the UI applies as one `batch`, which passes the web limit check like any batch),
//! stitch measurement and cuts (kasnak-measure).

use crate::core::{EngineCore, WebError, WebResult, parse_id, to_json};
use crate::k45::options;
use kasnak_engine::{SimplifyOptions, SwatchOptions};

impl EngineCore {
    /// `SimplifyResult` JSON for `SimplifyOptions` JSON (empty = nothing to simplify).
    pub fn simplify_design_json(&mut self, simplify: &str) -> WebResult<String> {
        let o: SimplifyOptions = options(simplify, "simplify options")?;
        to_json(&self.engine.simplify_design(&o)?)
    }

    /// `Command[]` JSON of the test swatches of object `id` (`SwatchOptions` JSON).
    pub fn make_swatches_json(&self, id: &str, swatches: &str) -> WebResult<String> {
        let o: SwatchOptions =
            serde_json::from_str(swatches).map_err(|e| WebError::parse("swatch options", e))?;
        to_json(&self.engine.make_swatches(parse_id(id)?, o)?)
    }
}

impl EngineCore {
    /// `ConvertStitchesResult` JSON (D-118) for the imported objects `ids` (`ObjectId[]` JSON, empty = all);
    /// nothing is applied.
    pub fn convert_stitches_json(&mut self, ids: &str) -> WebResult<String> {
        let ids: Vec<String> = serde_json::from_str(ids).map_err(|e| WebError::parse("object id list", e))?;
        let ids = ids.iter().map(|i| parse_id(i)).collect::<WebResult<Vec<_>>>()?;
        to_json(&self.engine.convert_stitches(&ids)?)
    }
}

impl EngineCore {
    /// `StitchMetrics` JSON of the planned stitches, measured with the design and machine.
    pub fn measure_json(&mut self) -> WebResult<String> {
        let p = self.engine.stitch_pattern()?;
        to_json(&kasnak_measure::measure(&p, Some(self.engine.design()), Some(&self.engine.machine())))
    }

    /// `CutInfo[]` JSON: every trim of the planned stitches with where and why.
    pub fn cuts_json(&mut self) -> WebResult<String> {
        let p = self.engine.stitch_pattern()?;
        to_json(&kasnak_measure::cuts(&p, Some(self.engine.design()), Some(&self.engine.machine())))
    }
}
