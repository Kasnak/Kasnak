//! The person-segmentation model of the Portrait style (feature `portrait-model`): Google
//! MediaPipe "Selfie Multiclass" 256 × 256 (Apache-2.0, `models/NOTICE`), converted to tract's
//! NNEF format with f16 weights by `tools/portrait-model` and run with tract (pure Rust).
//!
//! The archive is embedded in the binary (no file next to the app: the updater replaces only
//! the executables). It is parsed and optimised once per process (about 0.2 s), then each run
//! takes about 0.2 s on one core.

use kasnak_core::{Error, Result};
use std::sync::{Arc, OnceLock};
use tract_nnef::internal::*;
use tract_nnef::resource::resource_path_to_id;

/// Model input side (pixels).
pub(crate) const SIDE: usize = 256;
/// Classes per pixel: background, hair, body skin, face skin, clothes, others.
pub(crate) const CLASSES: usize = 6;

static ARCHIVE: &[u8] = include_bytes!("../models/selfie_multiclass.nnef.tar");

type Plan = Arc<TypedRunnableModel>;

fn plan() -> Result<&'static Plan> {
    static PLAN: OnceLock<std::result::Result<Plan, String>> = OnceLock::new();
    PLAN.get_or_init(|| load().map_err(|e| format!("{e:#}")))
        .as_ref()
        .map_err(|e| Error::Invalid(format!("the portrait model could not be loaded: {e}")))
}

fn load() -> TractResult<Plan> {
    let mut nnef = tract_nnef::nnef();
    nnef.resource_loaders.insert(0, Box::new(F16Weights));
    nnef.model_for_read(&mut &ARCHIVE[..])?.into_optimized()?.into_runnable()
}

/// Class probabilities (softmax) per pixel of a `SIDE × SIDE` sRGB image (row-major, 0..1).
pub(crate) fn run(rgb: &[[f32; 3]]) -> Result<Vec<[f32; CLASSES]>> {
    if rgb.len() != SIDE * SIDE {
        return Err(Error::Invalid("portrait model input must be 256 × 256".into()));
    }
    let err = |e: TractError| Error::Invalid(format!("portrait model failed: {e:#}"));
    // MediaPipe's normalisation (model metadata): (c - 127.5) / 127.5.
    let input: Vec<f32> = rgb.iter().flat_map(|c| c.map(|v| v * 2.0 - 1.0)).collect();
    let input = tract_ndarray::Array4::from_shape_vec((1, SIDE, SIDE, 3), input)
        .map_err(|e| Error::Invalid(e.to_string()))?
        .into_tensor();
    let out = plan()?.run(tvec!(input.into())).map_err(err)?;
    let logits = out[0].to_plain_array_view::<f32>().map_err(err)?;
    let logits = logits.as_slice().ok_or_else(|| Error::Invalid("portrait model output layout".into()))?;
    Ok(logits
        .as_chunks::<CLASSES>()
        .0
        .iter()
        .map(|l| {
            let m = l.iter().copied().fold(f32::MIN, f32::max);
            let mut p = [0f32; CLASSES];
            for (p, &v) in p.iter_mut().zip(l) {
                *p = (v - m).exp();
            }
            let s: f32 = p.iter().sum();
            p.map(|v| v / s)
        })
        .collect())
}

/// The archive's weight files (`.dat`) are f16: loaded as f32, so the graph computes in f32.
struct F16Weights;

impl ResourceLoader for F16Weights {
    fn name(&self) -> StaticName {
        "F16Weights".into()
    }

    fn try_load(
        &self,
        path: &std::path::Path,
        reader: &mut dyn std::io::Read,
        _: &Nnef,
    ) -> TractResult<Option<(String, Arc<dyn Resource>)>> {
        if !path.extension().is_some_and(|e| e == "dat") {
            return Ok(None);
        }
        let t = tract_nnef::tensors::read_tensor(reader)?;
        let t = if t.datum_type() == f16::datum_type() { t.cast_to::<f32>()?.into_owned() } else { t };
        Ok(Some((resource_path_to_id(path)?, Arc::new(t))))
    }
}
