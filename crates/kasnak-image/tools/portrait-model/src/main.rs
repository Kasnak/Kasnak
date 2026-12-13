//! Dev-only converter: MediaPipe Selfie Multiclass 256×256 (`.tflite`, float32, Apache-2.0)
//! into the tract NNEF archive with f16 weights that `kasnak-image` embeds (feature
//! `portrait-model`, `crates/kasnak-image/models/`).
//!
//! tract-tflite 0.23 has no TRANSPOSE_CONV, so the model's last two operators (a 2×2 stride-2
//! transposed convolution and the 1×1 convolution to the 6 classes) are cut off in the
//! flatbuffer and rebuilt with tract-core ops; the rebuilt head is checked against a plain-Rust
//! evaluation of the TFLite definitions, and the f16 archive against the f32 graph.
//!
//! ```text
//! cargo run --release -- <selfie_multiclass_256x256.tflite> <out.nnef.tar> [photo.jpg ...]
//! ```

use tract_core::ops::cnn::{Conv, Deconv, KernelFormat, PaddingSpec, PoolSpec};
use tract_core::ops::nn::DataFormat;
use tract_nnef::internal::{Resource, ResourceLoader};
use tract_nnef::resource::resource_path_to_id;
use tract_tflite::internal::*;
use tract_tflite::tflite::{BuiltinOperator, root_as_model};

const SIDE: usize = 256;
const CLASSES: usize = 6;

struct Head {
    /// TRANSPOSE_CONV weights `[out, kh, kw, in]`, bias, and the 1×1 conv weights / bias.
    up_w: Tensor,
    up_b: Tensor,
    cls_w: Tensor,
    cls_b: Tensor,
}

fn main() -> TractResult<()> {
    let args: Vec<String> = std::env::args().collect();
    ensure!(args.len() >= 3, "usage: portrait-model <model.tflite> <out.nnef.tar> [photo.jpg ...]");
    let bytes = std::fs::read(&args[1])?;
    let (patched, head) = cut_head(&bytes)?;
    let mut model = tract_tflite::tflite().model_for_read(&mut &patched[..])?;
    let features = model.output_outlets()?[0];
    let logits = wire_head(&mut model, features, head.clone())?;
    model.select_output_outlets(&[features, logits])?;
    check_head(&model, &head)?;

    model.select_output_outlets(&[logits])?;
    let f32_model = model.into_decluttered()?;
    let tar = weights_to_f16(&tract_nnef::nnef().write_to_tar(&f32_model, Vec::new())?)?;
    std::fs::write(&args[2], &tar)?;
    println!("wrote {} ({} bytes)", args[2], tar.len());

    // The archive as kasnak-image loads it, against the f32 graph.
    let t = std::time::Instant::now();
    let mut nnef = tract_nnef::nnef();
    nnef.resource_loaders.insert(0, Box::new(F16Weights));
    let loaded = nnef.model_for_read(&mut &tar[..])?.into_optimized()?.into_runnable()?;
    println!("nnef load + optimise: {:?}", t.elapsed());
    let reference = f32_model.into_optimized()?.into_runnable()?;
    for path in &args[3..] {
        let input = photo_input(path)?;
        let t = std::time::Instant::now();
        let a = reference.run(tvec!(input.clone().into()))?.remove(0);
        let ta = t.elapsed();
        let t = std::time::Instant::now();
        let b = loaded.run(tvec!(input.into()))?.remove(0);
        let tb = t.elapsed();
        let (a, b) = (&f32s(&a)?, &f32s(&b)?);
        let (mut same, mut max_dp) = (0usize, 0f32);
        for (pa, pb) in a.chunks_exact(CLASSES).zip(b.chunks_exact(CLASSES)) {
            let (sa, sb) = (softmax(pa), softmax(pb));
            same += (argmax(&sa) == argmax(&sb)) as usize;
            max_dp = sa.iter().zip(&sb).map(|(x, y)| (x - y).abs()).fold(max_dp, f32::max);
        }
        let mut hist = [0usize; CLASSES];
        for pb in b.chunks_exact(CLASSES) {
            hist[argmax(pb)] += 1;
        }
        println!(
            "{path}: f32 {ta:?}, f16 {tb:?}, same class {:.4}%, max prob diff {max_dp:.4}, classes {hist:?}",
            100.0 * same as f64 / (SIDE * SIDE) as f64
        );
    }
    Ok(())
}

/// The flatbuffer with the operator list ending before the TRANSPOSE_CONV and the subgraph
/// output moved to its input (two in-place integer edits), plus the head's weights.
fn cut_head(bytes: &[u8]) -> TractResult<(Vec<u8>, Head)> {
    let root = root_as_model(bytes)?;
    let codes = root.operator_codes().context("operator codes")?;
    let sg = root.subgraphs().context("subgraphs")?.get(0);
    let ops = sg.operators().context("operators")?;
    let tensors = sg.tensors().context("tensors")?;
    let buffers = root.buffers().context("buffers")?;
    let n = ops.len();
    let code = |i: usize| codes.get(ops.get(i).opcode_index() as usize).builtin_code();
    ensure!(
        code(n - 2) == BuiltinOperator::TRANSPOSE_CONV && code(n - 1) == BuiltinOperator::CONV_2D,
        "unexpected model: the last operators are not TRANSPOSE_CONV, CONV_2D"
    );
    let (up, cls) = (ops.get(n - 2), ops.get(n - 1));
    let (up_in, cls_in) = (up.inputs().context("inputs")?, cls.inputs().context("inputs")?);
    let opts = up.builtin_options_as_transpose_conv_options().context("transpose conv options")?;
    ensure!(opts.stride_h() == 2 && opts.stride_w() == 2, "unexpected transpose conv stride");
    let tensor = |t: i32| -> TractResult<Tensor> {
        let tt = tensors.get(t as usize);
        let shape: Vec<usize> = tt.shape().context("shape")?.iter().map(|d| d as usize).collect();
        let data = buffers.get(tt.buffer() as usize).data().context("weights")?.bytes();
        let v: Vec<f32> =
            data.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        Ok(tract_ndarray::ArrayD::from_shape_vec(shape, v)?.into_tensor())
    };
    let head = Head {
        up_w: tensor(up_in.get(1))?,
        up_b: tensor(up_in.get(3))?,
        cls_w: tensor(cls_in.get(1))?,
        cls_b: tensor(cls_in.get(2))?,
    };
    ensure!(head.up_w.shape()[1..3] == [2, 2] && head.cls_w.shape()[0] == CLASSES, "unexpected head shapes");
    let base = bytes.as_ptr() as usize;
    let ops_len_at = ops.bytes().as_ptr() as usize - base - 4;
    let outputs = sg.outputs().context("outputs")?;
    ensure!(outputs.len() == 1, "one output expected");
    let out_at = outputs.bytes().as_ptr() as usize - base;
    let features = up_in.get(2);
    let mut patched = bytes.to_vec();
    patched[ops_len_at..ops_len_at + 4].copy_from_slice(&((n - 2) as u32).to_le_bytes());
    patched[out_at..out_at + 4].copy_from_slice(&features.to_le_bytes());
    Ok((patched, head))
}

impl Clone for Head {
    fn clone(&self) -> Self {
        Head {
            up_w: self.up_w.clone(),
            up_b: self.up_b.clone(),
            cls_w: self.cls_w.clone(),
            cls_b: self.cls_b.clone(),
        }
    }
}

/// The 2×2 stride-2 transposed convolution (kernel = stride: no overlap, so TFLite's SAME
/// padding is zero) and the 1×1 class convolution, NHWC, kernels OHWI as in the flatbuffer.
fn wire_head(model: &mut TypedModel, x: OutletId, h: Head) -> TractResult<OutletId> {
    let (c_mid, c_in) = (h.up_w.shape()[0], h.up_w.shape()[3]);
    let up_w = model.add_const("head.up.kernel", h.up_w)?;
    let up_b = model.add_const("head.up.bias", h.up_b)?;
    let spec = |k: usize, s: usize, i: usize, o: usize| PoolSpec {
        data_format: DataFormat::NHWC,
        kernel_shape: tvec!(k, k),
        padding: PaddingSpec::Valid,
        dilations: None,
        strides: Some(tvec!(s, s)),
        input_channels: i,
        output_channels: o,
    };
    let deconv = Deconv::new(spec(2, 2, c_in, c_mid), KernelFormat::OHWI, tvec!(0, 0), 1);
    let up = model.wire_node("head.up", deconv, &[x, up_w, up_b])?[0];
    let cls_w = model.add_const("head.classes.kernel", h.cls_w)?;
    let cls_b = model.add_const("head.classes.bias", h.cls_b)?;
    let conv = Conv {
        pool_spec: spec(1, 1, c_mid, CLASSES),
        kernel_fmt: KernelFormat::OHWI,
        group: 1,
        q_params: None,
    };
    Ok(model.wire_node("head.classes", conv, &[up, cls_w, cls_b])?[0])
}

/// The rebuilt head against the TFLite definitions evaluated by hand, on a pseudo-random input.
fn check_head(model: &TypedModel, h: &Head) -> TractResult<()> {
    let plan = model.clone().into_optimized()?.into_runnable()?;
    let mut seed = 0x2545_f491_u32;
    let input: Vec<f32> = (0..SIDE * SIDE * 3)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed % 2001) as f32 / 1000.0 - 1.0
        })
        .collect();
    let input = tract_ndarray::Array4::from_shape_vec((1, SIDE, SIDE, 3), input)?.into_tensor();
    let out = plan.run(tvec!(input.into()))?;
    let (feat, logits) = (&f32s(&out[0])?, &f32s(&out[1])?);
    let (w, b, cw, cb) = (&f32s(&h.up_w)?, &f32s(&h.up_b)?, &f32s(&h.cls_w)?, &f32s(&h.cls_b)?);
    let (c_mid, c_in) = (h.up_w.shape()[0], h.up_w.shape()[3]);
    let half = SIDE / 2;
    let mut max_err = 0f32;
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (iy, ix, ky, kx) = (y / 2, x / 2, y % 2, x % 2);
            let f = &feat[(iy * half + ix) * c_in..][..c_in];
            let up: Vec<f32> = (0..c_mid)
                .map(|o| b[o] + (0..c_in).map(|i| w[((o * 2 + ky) * 2 + kx) * c_in + i] * f[i]).sum::<f32>())
                .collect();
            for c in 0..CLASSES {
                let v = cb[c] + (0..c_mid).map(|o| cw[c * c_mid + o] * up[o]).sum::<f32>();
                max_err = max_err.max((v - logits[(y * SIDE + x) * CLASSES + c]).abs());
            }
        }
    }
    println!("head check: max |tract - reference| = {max_err:e}");
    ensure!(max_err < 1e-3, "rebuilt head does not match the TFLite definition");
    Ok(())
}

/// The archive with every float weight file (`.dat`) stored as f16: half the size; the
/// loader casts them back to f32, so the graph and the computation stay f32.
fn weights_to_f16(tar: &[u8]) -> TractResult<Vec<u8>> {
    let mut out = tar::Builder::new(Vec::new());
    for entry in tar::Archive::new(tar).entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut data)?;
        if path.extension().is_some_and(|e| e == "dat") {
            let t = tract_nnef::tensors::read_tensor(&data[..])?;
            if t.datum_type() == f32::datum_type() {
                data.clear();
                tract_nnef::tensors::write_tensor(&mut data, &t.cast_to::<f16>()?.into_owned())?;
            }
        }
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        out.append_data(&mut header, &path, &data[..])?;
    }
    Ok(out.into_inner()?)
}

/// Same as kasnak-image's loader: `.dat` weights, f16 ones cast to f32.
struct F16Weights;

impl ResourceLoader for F16Weights {
    fn name(&self) -> StaticName {
        "F16Weights".into()
    }

    fn try_load(
        &self,
        path: &std::path::Path,
        reader: &mut dyn std::io::Read,
        _: &tract_nnef::internal::Nnef,
    ) -> TractResult<Option<(String, Arc<dyn Resource>)>> {
        if !path.extension().is_some_and(|e| e == "dat") {
            return Ok(None);
        }
        let t = tract_nnef::tensors::read_tensor(reader)?;
        let t = if t.datum_type() == f16::datum_type() { t.cast_to::<f32>()?.into_owned() } else { t };
        Ok(Some((resource_path_to_id(path)?, Arc::new(t))))
    }
}

/// A photo stretched to 256×256 (bilinear, as MediaPipe's image-to-tensor) in [-1, 1].
fn photo_input(path: &str) -> TractResult<Tensor> {
    let img = image::open(path)?.to_rgb8();
    let img = image::imageops::resize(&img, SIDE as u32, SIDE as u32, image::imageops::FilterType::Triangle);
    let v: Vec<f32> = img.as_raw().iter().map(|&c| (c as f32 - 127.5) / 127.5).collect();
    Ok(tract_ndarray::Array4::from_shape_vec((1, SIDE, SIDE, 3), v)?.into_tensor())
}

fn softmax(v: &[f32]) -> Vec<f32> {
    let m = v.iter().copied().fold(f32::MIN, f32::max);
    let e: Vec<f32> = v.iter().map(|x| (x - m).exp()).collect();
    let s: f32 = e.iter().sum();
    e.iter().map(|x| x / s).collect()
}

fn argmax(v: &[f32]) -> usize {
    (0..v.len()).max_by(|&a, &b| v[a].total_cmp(&v[b])).unwrap_or(0)
}

fn f32s(t: &Tensor) -> TractResult<Vec<f32>> {
    Ok(t.to_plain_array_view::<f32>()?.iter().copied().collect())
}
