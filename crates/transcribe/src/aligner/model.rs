//! `facebook/wav2vec2-base-960h` on candle: CNN feature extractor, feature
//! projection, convolutional positional embedding, Transformer encoder and
//! the CTC `lm_head`, producing per-frame log-probabilities.
//!
//! Loading is safe (no mmap): weights come from
//! [`crate::safetensors_safe::load_registered_weights_with_options`] inside a
//! `catch_unwind`, and every failure becomes [`TranscribeError::Model`].

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{DType, Device, Tensor};
use candle_nn::{Conv1d, Conv1dConfig, GroupNorm, LayerNorm, Module, VarBuilder};
use coursecraft_course::TranscriptWord;

use crate::device::{MetalLayout, strict_device};
use crate::qlinear::{QLinear, QuantizedWeights};
use crate::safetensors_safe::{
    load_registered_weights_with_options, options_for_model, read_model_json,
};
use crate::{ForcedAligner, TranscribeError};

use super::config::{CtcVocab, MAX_CONFIG_BYTES, Wav2Vec2Config};
use super::ctc;

/// Audio at or below this length is aligned in one model pass.
const DIRECT_MAX_SECS: usize = 60;
/// Window length for chunked emission runs on longer audio.
const WINDOW_SECS: usize = 30;
/// Direct-pass length on low-memory machines (8 GiB or less, step s9):
/// one pass over more audio needs more memory, so the 20-second window
/// replaces the 60 s direct pass there.
const LOW_MEMORY_DIRECT_MAX_SECS: usize = 20;
/// Window length on low-memory machines (step s9).
const LOW_MEMORY_WINDOW_SECS: usize = 20;
/// Overlap trimmed between consecutive chunked windows.
const OVERLAP_SECS: usize = 5;

/// How long audio may be before chunked windows take over, and how long each
/// window is. Low-memory machines (8 GiB or less) use 20 s windows so the
/// peak memory stays about a third lower; elsewhere the 60 s direct pass
/// and 30 s windows stay (step s9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WindowPlan {
    direct_max_secs: usize,
    window_secs: usize,
}

/// The [`WindowPlan`] for a machine with `total` bytes of memory. An
/// unreadable total counts as more than 8 GiB, so it keeps the current
/// window (step s9).
fn window_plan_for_total_memory(total: Option<u64>) -> WindowPlan {
    if crate::device::is_low_memory(total) {
        WindowPlan {
            direct_max_secs: LOW_MEMORY_DIRECT_MAX_SECS,
            window_secs: LOW_MEMORY_WINDOW_SECS,
        }
    } else {
        WindowPlan {
            direct_max_secs: DIRECT_MAX_SECS,
            window_secs: WINDOW_SECS,
        }
    }
}

/// Compute dtype for the aligner (step s9): BF16 on Metal, F32 on the CPU,
/// where the Q8_0 linears also compute in F32. Never F16: measured on
/// samples A–C it underflowed in the GroupNorm and Transformer and made
/// word onsets 5–10 times worse, while BF16 matches the F32 onsets.
pub(crate) fn aligner_compute_dtype(is_metal: bool) -> DType {
    if is_metal { DType::BF16 } else { DType::F32 }
}
/// Beyond this length, alignment is windowed word-by-word instead of one
/// global CTC pass, keeping memory bounded on multi-hour clips.
const WINDOWED_AFTER_SECS: usize = 15 * 60;

#[cfg(test)]
thread_local! {
    pub(crate) static CANCEL_BEFORE_ENCODER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    pub(crate) static ENTERED_ENCODER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn model_err(msg: String) -> TranscribeError {
    TranscribeError::Model(msg)
}

fn cancelled() -> TranscribeError {
    TranscribeError::Cancelled
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), TranscribeError> {
    if cancel.load(Ordering::Relaxed) {
        Err(cancelled())
    } else {
        Ok(())
    }
}

/// Reads a small JSON file with a size cap (hostile files included).
fn read_capped(dir: &Path, name: &str) -> Result<String, TranscribeError> {
    String::from_utf8(read_model_json(dir, name, MAX_CONFIG_BYTES)?)
        .map_err(|_| model_err(format!("The file {name} is not valid UTF-8 text.")))
}

/// Number of output frames a chain of valid convolutions yields.
fn conv_frames(mut frames: usize, config: &Wav2Vec2Config) -> usize {
    for (&kernel, &stride) in config.conv_kernel.iter().zip(config.conv_stride.iter()) {
        if frames < kernel {
            return 0;
        }
        frames = (frames - kernel) / stride + 1;
    }
    frames
}

/// Zero-mean / unit-variance normalization over the waveform. Near-silent
/// input (variance below 1e-7) becomes all zeros instead of amplifying noise.
fn normalize_waveform(samples: &[f32]) -> Vec<f32> {
    if samples.is_empty() {
        return Vec::new();
    }
    let n = samples.len() as f64;
    let mean: f64 = samples.iter().map(|&s| f64::from(s)).sum::<f64>() / n;
    let var: f64 = samples
        .iter()
        .map(|&s| {
            let d = f64::from(s) - mean;
            d * d
        })
        .sum::<f64>()
        / n;
    if !var.is_finite() || var < 1e-7 {
        return vec![0.0; samples.len()];
    }
    let std = var.sqrt();
    samples
        .iter()
        .map(|&s| ((f64::from(s) - mean) / std) as f32)
        .collect()
}

fn linear_from(
    vb: &VarBuilder,
    quantized: &QuantizedWeights,
    in_dim: usize,
    out_dim: usize,
) -> Result<QLinear, TranscribeError> {
    QLinear::load(vb, quantized, in_dim, out_dim, true)
        .map_err(|e| model_err(format!("The wav2vec2 weights do not match the config: {e}")))
}

fn layer_norm_from(vb: &VarBuilder, dim: usize, eps: f64) -> Result<LayerNorm, TranscribeError> {
    let weight = vb
        .get(dim, "weight")
        .map_err(|e| model_err(format!("The wav2vec2 weights do not match the config: {e}")))?;
    let bias = vb
        .get(dim, "bias")
        .map_err(|e| model_err(format!("The wav2vec2 weights do not match the config: {e}")))?;
    Ok(LayerNorm::new(weight, bias, eps))
}

#[derive(Debug)]
struct EncoderLayer {
    q_proj: QLinear,
    k_proj: QLinear,
    v_proj: QLinear,
    out_proj: QLinear,
    layer_norm: LayerNorm,
    intermediate: QLinear,
    output_dense: QLinear,
    final_layer_norm: LayerNorm,
}

/// One loaded wav2vec2 CTC model.
#[derive(Debug)]
struct Wav2Vec2Net {
    config: Wav2Vec2Config,
    convs: Vec<Conv1d>,
    first_norm: Option<FirstNorm>,
    proj_norm: LayerNorm,
    projection: QLinear,
    pos_conv: Conv1d,
    encoder_norm: LayerNorm,
    layers: Vec<EncoderLayer>,
    lm_head: QLinear,
    device: Device,
    compute_dtype: DType,
    windows: WindowPlan,
}

#[derive(Debug)]
enum FirstNorm {
    Group(GroupNorm),
    Layer(LayerNorm),
}

impl Wav2Vec2Net {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &Wav2Vec2Config,
        device: &Device,
    ) -> Result<Self, TranscribeError> {
        let eps = config.layer_norm_eps;
        let hidden = config.hidden_size;

        // Feature extractor: 7 bias-free Conv1d layers for the real model.
        let feat = vb.pp("wav2vec2.feature_extractor");
        let mut convs: Vec<Conv1d> = Vec::with_capacity(config.conv_dim.len());
        let mut in_ch = 1usize;
        for (i, &out_ch) in config.conv_dim.iter().enumerate() {
            let layer = feat.pp(format!("conv_layers.{i}"));
            let weight = layer
                .pp("conv")
                .get((out_ch, in_ch, config.conv_kernel[i]), "weight")
                .map_err(|e| {
                    model_err(format!("The wav2vec2 weights do not match the config: {e}"))
                })?;
            // `conv_bias: false` in the published weights.
            let bias = if layer.pp("conv").contains_tensor("bias") {
                Some(layer.pp("conv").get(out_ch, "bias").map_err(|e| {
                    model_err(format!("The wav2vec2 weights do not match the config: {e}"))
                })?)
            } else {
                None
            };
            convs.push(Conv1d::new(
                weight,
                bias,
                Conv1dConfig {
                    padding: 0,
                    stride: config.conv_stride[i],
                    dilation: 1,
                    groups: 1,
                    cudnn_fwd_algo: None,
                },
            ));
            in_ch = out_ch;
        }
        let first_norm = match config.feat_extract_norm.to_ascii_lowercase().as_str() {
            "group" => {
                let layer = feat.pp("conv_layers.0.layer_norm");
                let channels = config.conv_dim[0];
                let weight = layer.get(channels, "weight").map_err(|e| {
                    model_err(format!("The wav2vec2 weights do not match the config: {e}"))
                })?;
                let bias = layer.get(channels, "bias").map_err(|e| {
                    model_err(format!("The wav2vec2 weights do not match the config: {e}"))
                })?;
                Some(FirstNorm::Group(
                    GroupNorm::new(weight, bias, channels, channels, eps).map_err(|e| {
                        model_err(format!("The wav2vec2 weights do not match the config: {e}"))
                    })?,
                ))
            }
            "layer" => {
                let layer = feat.pp("conv_layers.0.layer_norm");
                let channels = config.conv_dim[0];
                Some(FirstNorm::Layer(layer_norm_from(&layer, channels, eps)?))
            }
            _ => None,
        };

        // Feature projection.
        let proj = vb.pp("wav2vec2.feature_projection");
        let qproj = quantized.pp("wav2vec2.feature_projection");
        let proj_norm = layer_norm_from(&proj.pp("layer_norm"), in_ch, eps)?;
        let projection = linear_from(
            &proj.pp("projection"),
            &qproj.pp("projection"),
            in_ch,
            hidden,
        )?;

        // Convolutional positional embedding (weight-normalized in the
        // published weights: `weight_g` / `weight_v`, possibly pre-fused).
        let pos = vb.pp("wav2vec2.encoder.pos_conv_embed.conv");
        let groups = config.num_conv_pos_embedding_groups;
        let kernel = config.num_conv_pos_embeddings;
        let in_per_group = hidden / groups;
        let pos_weight = fused_pos_weight(&pos, hidden, in_per_group, kernel)?;
        let pos_bias = pos
            .get(hidden, "bias")
            .map_err(|e| model_err(format!("The wav2vec2 weights do not match the config: {e}")))?;
        let pos_conv = Conv1d::new(
            pos_weight,
            Some(pos_bias),
            Conv1dConfig {
                padding: kernel / 2,
                stride: 1,
                dilation: 1,
                groups,
                cudnn_fwd_algo: None,
            },
        );

        let encoder_norm = layer_norm_from(&vb.pp("wav2vec2.encoder.layer_norm"), hidden, eps)?;

        let mut layers: Vec<EncoderLayer> = Vec::with_capacity(config.num_hidden_layers);
        for i in 0..config.num_hidden_layers {
            let layer = vb.pp(format!("wav2vec2.encoder.layers.{i}"));
            let qlayer = quantized.pp(format!("wav2vec2.encoder.layers.{i}"));
            let attn = layer.pp("attention");
            let qattn = qlayer.pp("attention");
            let ff = layer.pp("feed_forward");
            let qff = qlayer.pp("feed_forward");
            layers.push(EncoderLayer {
                q_proj: linear_from(&attn.pp("q_proj"), &qattn.pp("q_proj"), hidden, hidden)?,
                k_proj: linear_from(&attn.pp("k_proj"), &qattn.pp("k_proj"), hidden, hidden)?,
                v_proj: linear_from(&attn.pp("v_proj"), &qattn.pp("v_proj"), hidden, hidden)?,
                out_proj: linear_from(&attn.pp("out_proj"), &qattn.pp("out_proj"), hidden, hidden)?,
                layer_norm: layer_norm_from(&layer.pp("layer_norm"), hidden, eps)?,
                intermediate: linear_from(
                    &ff.pp("intermediate_dense"),
                    &qff.pp("intermediate_dense"),
                    hidden,
                    config.intermediate_size,
                )?,
                output_dense: linear_from(
                    &ff.pp("output_dense"),
                    &qff.pp("output_dense"),
                    config.intermediate_size,
                    hidden,
                )?,
                final_layer_norm: layer_norm_from(&layer.pp("final_layer_norm"), hidden, eps)?,
            });
        }

        let lm_head = linear_from(
            &vb.pp("lm_head"),
            &quantized.pp("lm_head"),
            hidden,
            config.vocab_size,
        )?;

        Ok(Self {
            config: config.clone(),
            convs,
            first_norm,
            proj_norm,
            projection,
            pos_conv,
            encoder_norm,
            layers,
            lm_head,
            device: device.clone(),
            compute_dtype: aligner_compute_dtype(device.is_metal()),
            windows: window_plan_for_total_memory(crate::device::total_memory_bytes()),
        })
    }

    fn run_err(e: impl std::fmt::Display) -> TranscribeError {
        TranscribeError::Run(format!("The word-timing helper failed: {e}"))
    }

    /// Runs the full encoder and returns log-softmax emissions `[T, V]`.
    fn emissions(
        &self,
        samples: &[f32],
        cancel: &AtomicBool,
    ) -> Result<Vec<Vec<f32>>, TranscribeError> {
        check_cancel(cancel)?;
        self.config.check_window(samples.len())?;
        if conv_frames(samples.len(), &self.config) == 0 {
            return Ok(Vec::new());
        }
        let normalized = normalize_waveform(samples);
        // The waveform enters in the compute dtype (BF16 on Metal, F32 on
        // the CPU); the convolutions and linears expect that dtype.
        let mut x = Tensor::from_vec(normalized, (1, 1, samples.len()), &self.device)
            .map_err(Self::run_err)?
            .to_dtype(self.compute_dtype)
            .map_err(Self::run_err)?;
        for (i, conv) in self.convs.iter().enumerate() {
            x = conv.forward(&x).map_err(Self::run_err)?;
            if i == 0 {
                match &self.first_norm {
                    Some(FirstNorm::Group(gn)) => {
                        x = gn.forward(&x).map_err(Self::run_err)?;
                    }
                    Some(FirstNorm::Layer(ln)) => {
                        x = x
                            .transpose(1, 2)
                            .map_err(Self::run_err)?
                            .contiguous_on_metal()
                            .map_err(Self::run_err)?;
                        x = ln.forward(&x).map_err(Self::run_err)?;
                        x = x
                            .transpose(1, 2)
                            .map_err(Self::run_err)?
                            .contiguous_on_metal()
                            .map_err(Self::run_err)?;
                    }
                    None => {}
                }
            }
            x = x.gelu_erf().map_err(Self::run_err)?;
            check_cancel(cancel)?;
        }
        // (1, T, C) -> LayerNorm -> Linear (1, T, H)
        x = x
            .transpose(1, 2)
            .map_err(Self::run_err)?
            .contiguous_on_metal()
            .map_err(Self::run_err)?;
        x = self.proj_norm.forward(&x).map_err(Self::run_err)?;
        x = self.projection.forward(&x).map_err(Self::run_err)?;
        let frames = x.dims().get(1).copied().unwrap_or(0);
        if frames == 0 {
            return Ok(Vec::new());
        }

        // Convolutional positional embedding with residual add.
        let pos_in = x
            .transpose(1, 2)
            .map_err(Self::run_err)?
            .contiguous_on_metal()
            .map_err(Self::run_err)?;
        let mut pos = self.pos_conv.forward(&pos_in).map_err(Self::run_err)?;
        if pos.dims().get(2).copied().unwrap_or(0) > frames {
            pos = pos.narrow(2, 0, frames).map_err(Self::run_err)?;
        }
        pos = pos.gelu_erf().map_err(Self::run_err)?;
        pos = pos
            .transpose(1, 2)
            .map_err(Self::run_err)?
            .contiguous_on_metal()
            .map_err(Self::run_err)?;
        x = x.broadcast_add(&pos).map_err(Self::run_err)?;

        let stable = self.config.do_stable_layer_norm;
        if !stable {
            x = self.encoder_norm.forward(&x).map_err(Self::run_err)?;
        }
        let heads = self.config.num_attention_heads;
        let head_dim = self.config.hidden_size / heads;
        #[cfg(test)]
        if CANCEL_BEFORE_ENCODER.replace(false) {
            cancel.store(true, Ordering::Relaxed);
        }
        for layer in &self.layers {
            check_cancel(cancel)?;
            #[cfg(test)]
            ENTERED_ENCODER.set(true);
            x = self.encoder_layer(layer, &x, heads, head_dim, stable, cancel)?;
        }
        if stable {
            x = self.encoder_norm.forward(&x).map_err(Self::run_err)?;
        }
        check_cancel(cancel)?;

        let logits = self.lm_head.forward(&x).map_err(Self::run_err)?;
        // Log-softmax in F32 (step s9): in BF16 it loses the small
        // probabilities the CTC alignment reads.
        let logits = logits.to_dtype(DType::F32).map_err(Self::run_err)?;
        let log_probs = candle_nn::ops::log_softmax(&logits, 2).map_err(Self::run_err)?;
        let flat = log_probs
            .reshape((frames, self.config.vocab_size))
            .map_err(Self::run_err)?;
        flat.to_vec2::<f32>().map_err(Self::run_err)
    }

    #[allow(clippy::too_many_arguments)]
    fn encoder_layer(
        &self,
        layer: &EncoderLayer,
        x: &Tensor,
        heads: usize,
        head_dim: usize,
        stable: bool,
        cancel: &AtomicBool,
    ) -> Result<Tensor, TranscribeError> {
        let run_err = Self::run_err;
        let hidden = self.config.hidden_size;

        let attn_in = if stable {
            layer.layer_norm.forward(x).map_err(run_err)?
        } else {
            x.clone()
        };
        let attn_out = self.attention(layer, &attn_in, heads, head_dim)?;
        let mut h = x.broadcast_add(&attn_out).map_err(run_err)?;
        if !stable {
            h = layer.layer_norm.forward(&h).map_err(run_err)?;
        }
        check_cancel(cancel)?;

        let ff_in = if stable {
            layer.final_layer_norm.forward(&h).map_err(run_err)?
        } else {
            h.clone()
        };
        let ff = layer.intermediate.forward(&ff_in).map_err(run_err)?;
        let ff = ff.gelu_erf().map_err(run_err)?;
        let ff = layer.output_dense.forward(&ff).map_err(run_err)?;
        let mut out = h.broadcast_add(&ff).map_err(run_err)?;
        if !stable {
            out = layer.final_layer_norm.forward(&out).map_err(run_err)?;
        }
        let _ = hidden;
        Ok(out)
    }

    fn attention(
        &self,
        layer: &EncoderLayer,
        x: &Tensor,
        heads: usize,
        head_dim: usize,
    ) -> Result<Tensor, TranscribeError> {
        let run_err = Self::run_err;
        let dims = x.dims();
        let (batch, frames) = (dims[0], dims[1]);
        let split_heads = |t: &Tensor| -> Result<Tensor, TranscribeError> {
            t.reshape((batch, frames, heads, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?
                .contiguous_on_metal()
                .map_err(run_err)
        };
        let q = split_heads(&layer.q_proj.forward(x).map_err(run_err)?)?;
        let k = split_heads(&layer.k_proj.forward(x).map_err(run_err)?)?;
        let v = split_heads(&layer.v_proj.forward(x).map_err(run_err)?)?;
        let k_t = k
            .transpose(2, 3)
            .map_err(run_err)?
            .contiguous_on_metal()
            .map_err(run_err)?;
        let scores = q.matmul(&k_t).map_err(run_err)?;
        let scale = (head_dim as f64).sqrt();
        let scores = (scores / scale).map_err(run_err)?;
        let weights = candle_nn::ops::softmax_last_dim(&scores).map_err(run_err)?;
        let context = weights.matmul(&v).map_err(run_err)?;
        let merged = context
            .transpose(1, 2)
            .map_err(run_err)?
            .contiguous_on_metal()
            .map_err(run_err)?
            .reshape((batch, frames, heads * head_dim))
            .map_err(run_err)?;
        layer.out_proj.forward(&merged).map_err(run_err)
    }
}

/// Reconstructs the positional-conv weight from either a pre-fused `weight`
/// or the weight-normalized `weight_g` / `weight_v` pair. The published
/// checkpoint normalizes along dim 2 (per kernel position); a per-output
/// channel `weight_g` is handled too.
fn fused_pos_weight(
    vb: &VarBuilder,
    hidden: usize,
    in_per_group: usize,
    kernel: usize,
) -> Result<Tensor, TranscribeError> {
    if vb.contains_tensor("weight") {
        return vb
            .get((hidden, in_per_group, kernel), "weight")
            .map_err(|e| model_err(format!("The wav2vec2 weights do not match the config: {e}")));
    }
    if !vb.contains_tensor("weight_g") || !vb.contains_tensor("weight_v") {
        return Err(model_err(
            "The wav2vec2 weights do not match the config: positional convolution weights are missing."
                .to_owned(),
        ));
    }
    let v = vb
        .get((hidden, in_per_group, kernel), "weight_v")
        .map_err(|e| model_err(format!("The wav2vec2 weights do not match the config: {e}")))?;
    let g = vb
        .get_unchecked("weight_g")
        .map_err(|e| model_err(format!("The wav2vec2 weights do not match the config: {e}")))?;
    let v_dims = v.dims().to_vec();
    let g_dims = g.dims().to_vec();
    let err = |e: candle_core::Error| {
        model_err(format!("The wav2vec2 weights do not match the config: {e}"))
    };
    // The magnitude is computed in F32 (step s9), then cast back to the
    // model dtype, so BF16 weights never lose the normalisation to
    // rounding or overflow in the squares.
    let orig_dtype = v.dtype();
    let v_f32 = v.to_dtype(DType::F32).map_err(err)?;
    let g_f32 = g.to_dtype(DType::F32).map_err(err)?;
    // Per-output-channel magnitude: g shaped [hidden, 1, 1] or [hidden].
    if g_dims == [hidden, 1, 1] || g_dims == [hidden] {
        let norm = v_f32
            .sqr()
            .map_err(err)?
            .sum_keepdim(1)
            .map_err(err)?
            .sum_keepdim(2)
            .map_err(err)?
            .sqrt()
            .map_err(err)?;
        let g3 = g_f32.reshape((hidden, 1, 1)).map_err(err)?;
        let scaled = v_f32.broadcast_div(&norm).map_err(err)?;
        return scaled
            .broadcast_mul(&g3)
            .map_err(err)?
            .to_dtype(orig_dtype)
            .map_err(err);
    }
    // Per-kernel-position magnitude (the published checkpoint): g [1, 1, K],
    // or a single scalar broadcast.
    if g_dims == [1, 1, kernel] || g_dims == [1] || g_dims.is_empty() {
        let _ = v_dims;
        let transposed = v_f32
            .permute((2, 0, 1))
            .map_err(err)?
            .contiguous_on_metal()
            .map_err(err)?;
        let flat = transposed
            .reshape((kernel, hidden * in_per_group))
            .map_err(err)?;
        let norm = flat
            .sqr()
            .map_err(err)?
            .sum_keepdim(1)
            .map_err(err)?
            .sqrt()
            .map_err(err)?
            .reshape((1, 1, kernel))
            .map_err(err)?;
        let scaled = v_f32.broadcast_div(&norm).map_err(err)?;
        let g3 = if g_dims == [1, 1, kernel] {
            g_f32
        } else {
            g_f32.reshape((1, 1, 1)).map_err(err)?
        };
        return scaled
            .broadcast_mul(&g3)
            .map_err(err)?
            .to_dtype(orig_dtype)
            .map_err(err);
    }
    Err(model_err(
        "The wav2vec2 weights do not match the config: unexpected weight_g shape.".to_owned(),
    ))
}

/// The wav2vec2 word-timing helper. Implements [`ForcedAligner`] by running
/// the CTC model and aligning the known words with log-space Viterbi.
pub struct Wav2Vec2Aligner {
    net: Wav2Vec2Net,
    vocab: CtcVocab,
}

impl std::fmt::Debug for Wav2Vec2Aligner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Wav2Vec2Aligner")
            .field("vocab_size", &self.vocab.len())
            .field("total_stride", &self.net.config.total_stride())
            .finish_non_exhaustive()
    }
}

impl Wav2Vec2Aligner {
    /// Loads the helper from its install folder (`config.json`, `vocab.json`,
    /// `model.safetensors`).
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when any file is missing, damaged, or does
    /// not match the config.
    pub fn load(model_dir: &Path, use_metal: bool) -> Result<Self, TranscribeError> {
        let dir = model_dir.to_path_buf();
        let loaded =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| load_inner(&dir, use_metal)));
        match loaded {
            Ok(result) => result,
            Err(_) => Err(model_err(
                "The word-timing helper files could not be read.".to_owned(),
            )),
        }
    }

    #[must_use]
    pub fn vocab(&self) -> &CtcVocab {
        &self.vocab
    }

    #[must_use]
    pub fn config(&self) -> &Wav2Vec2Config {
        &self.net.config
    }
}

fn load_inner(dir: &Path, use_metal: bool) -> Result<Wav2Vec2Aligner, TranscribeError> {
    let config_text = read_capped(dir, "config.json")?;
    let config = Wav2Vec2Config::parse(&config_text)?;
    let vocab_text = read_capped(dir, "vocab.json")?;
    let vocab = CtcVocab::parse(&vocab_text, Some(config.vocab_size))?;
    if ["|", "'", "<unk>"]
        .iter()
        .any(|s| vocab.token_to_id(s).is_none())
        || ('A'..='Z').any(|c| vocab.token_to_id(&c.to_string()).is_none())
    {
        return Err(model_err(
            "The word-timing vocabulary is missing English symbols.".to_owned(),
        ));
    }
    let device = strict_device(use_metal)?;
    // BF16 on Metal (never F16, step s9); on the CPU the registry's Q8_0
    // linears load as before and everything else stays F32.
    let dtype = aligner_compute_dtype(device.is_metal());
    let options = options_for_model(crate::ModelId::Wav2vec2Base960h, dtype, &device);
    let (vb, quantized_map) = load_registered_weights_with_options(
        crate::ModelId::Wav2vec2Base960h,
        dir,
        options,
        &device,
    )?
    .into_parts(dtype, &device)?;
    let net = Wav2Vec2Net::load(&vb, &QuantizedWeights::new(quantized_map), &config, &device)?;
    Ok(Wav2Vec2Aligner { net, vocab })
}

impl ForcedAligner for Wav2Vec2Aligner {
    fn align(
        &self,
        samples_16k: &[f32],
        words: &[String],
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        let guarded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.align_inner(samples_16k, words, cancel)
        }));
        match guarded {
            Ok(result) => result,
            Err(_) => Err(TranscribeError::Run(
                "The word-timing helper stopped unexpectedly.".to_owned(),
            )),
        }
    }
}

impl Wav2Vec2Aligner {
    fn align_inner(
        &self,
        samples_16k: &[f32],
        words: &[String],
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        check_cancel(cancel)?;
        if words.is_empty() || samples_16k.is_empty() {
            return Ok(Vec::new());
        }
        let samples = &samples_16k[..samples_16k.len().min(crate::MAX_SAMPLES)];
        let config = &self.net.config;
        let stride = config.total_stride();
        let duration = crate::duration_ms(samples);
        let windowed = samples.len() > WINDOWED_AFTER_SECS * crate::SAMPLE_RATE as usize;
        let no_frames = conv_frames(samples.len(), config) == 0;
        if no_frames {
            let mut counts = Vec::new();
            for word in words {
                check_cancel(cancel)?;
                counts.push(ctc::normalize_word_to_tokens(word, &self.vocab).len());
            }
            return Ok(ctc::proportional_align(words, &counts, duration));
        }
        if windowed {
            return self.align_windowed_long(samples, words, cancel);
        }
        let mut all = Vec::new();
        visit_windows(
            samples.len(),
            config,
            self.net.windows,
            |range| {
                check_cancel(cancel)?;
                self.net
                    .emissions(&crate::audio::sanitize_samples(&samples[range]), cancel)
            },
            |_start, _end, rows| {
                all.extend(rows);
                Ok(())
            },
        )?;
        let out = ctc::align_checked(&all, words, &self.vocab, stride as u32, duration, cancel);
        check_cancel(cancel)?;
        Ok(out)
    }

    /// Alignment for audio longer than fifteen minutes (step b2).
    ///
    /// Words are placed by the audio, not by their share of the script's
    /// tokens: a coarse greedy decode of every window finds where each
    /// script word was actually spoken, words the decode cannot place are
    /// interpolated between their placed neighbours, and only then is
    /// each window forced-aligned with just the words placed in it. A
    /// short script spoken at the start of a long clip therefore lands
    /// at the start, however long the clip is. The windows run twice:
    /// once for the coarse decode, once for the exact alignment.
    fn align_windowed_long(
        &self,
        samples: &[f32],
        words: &[String],
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        let config = &self.net.config;
        let stride = config.total_stride();
        let duration = crate::duration_ms(samples);
        let mut word_tokens: Vec<Vec<usize>> = Vec::with_capacity(words.len());
        for word in words {
            check_cancel(cancel)?;
            word_tokens.push(ctc::normalize_word_to_tokens(word, &self.vocab));
        }
        if word_tokens.iter().all(Vec::is_empty) {
            let counts: Vec<usize> = word_tokens.iter().map(Vec::len).collect();
            return Ok(ctc::proportional_align(words, &counts, duration));
        }
        // Coarse pass: greedy-decode each retained window segment. The
        // decoded stream keeps one entry per token change, with the
        // sample the token started at.
        let blank = self.vocab.blank_id();
        let mut decoded: Vec<(usize, usize)> = Vec::new();
        let mut previous: Option<usize> = None;
        visit_windows(
            samples.len(),
            config,
            self.net.windows,
            |range| {
                check_cancel(cancel)?;
                self.net
                    .emissions(&crate::audio::sanitize_samples(&samples[range]), cancel)
            },
            |start, end, rows| {
                for (offset, row) in rows.iter().enumerate() {
                    if offset % 256 == 0 {
                        check_cancel(cancel)?;
                    }
                    let token = argmax_token(row, blank);
                    if token == blank {
                        previous = Some(token);
                        continue;
                    }
                    if previous == Some(token) {
                        continue;
                    }
                    previous = Some(token);
                    let at = start
                        .saturating_add(offset.saturating_mul(stride))
                        .min(end.saturating_sub(1).max(start));
                    decoded.push((at, token));
                }
                Ok(())
            },
        )?;
        // Place each word in the decoded stream, in script order.
        let anchors = anchor_words_in_decoded(&decoded, &word_tokens, cancel)?;
        let approx = approximate_word_samples(&word_tokens, &anchors, samples.len());
        // Exact pass: force-align each window with its own words only,
        // skipping neural-network inference on windows with no words.
        let mut out: Vec<TranscriptWord> = Vec::with_capacity(words.len());
        visit_windows_if(
            samples.len(),
            config,
            self.net.windows,
            |start, end| {
                let first = approx.partition_point(|&at| at < start);
                let last_word = approx.partition_point(|&at| at < end);
                first < last_word
            },
            |range| {
                check_cancel(cancel)?;
                self.net
                    .emissions(&crate::audio::sanitize_samples(&samples[range]), cancel)
            },
            |start, end, rows| {
                let first = approx.partition_point(|&at| at < start);
                let last_word = approx.partition_point(|&at| at < end);
                if first == last_word {
                    return Ok(());
                }
                let offset = crate::duration_ms(&samples[..start]);
                let limit = crate::duration_ms(&samples[..end]);
                let mut aligned = ctc::align_checked(
                    &rows,
                    &words[first..last_word],
                    &self.vocab,
                    stride as u32,
                    limit.saturating_sub(offset),
                    cancel,
                );
                check_cancel(cancel)?;
                for word in &mut aligned {
                    word.start_ms = offset
                        .saturating_add(word.start_ms)
                        .clamp(offset, limit.max(offset));
                    word.end_ms = offset
                        .saturating_add(word.end_ms)
                        .clamp(offset, limit.max(offset));
                }
                out.extend(aligned);
                Ok(())
            },
        )?;
        // The placement above always assigns every word by the last
        // segment; this only guards against a programming error above.
        while out.len() < words.len() {
            let text = words.get(out.len()).cloned().unwrap_or_default();
            out.push(TranscriptWord {
                text,
                start_ms: duration,
                end_ms: duration,
                confidence: Some(0.0),
            });
        }
        check_cancel(cancel)?;
        Ok(out)
    }
}

/// The most likely token in one emission row. Ties keep the earliest
/// token, so an all-equal row reads as the blank token’s neighbour only
/// when it strictly wins; an empty or all-`-inf` row is the blank.
fn argmax_token(row: &[f32], blank: usize) -> usize {
    let mut best = blank;
    let mut best_value = f32::NEG_INFINITY;
    for (index, &value) in row.iter().enumerate() {
        if value.is_finite() && value > best_value {
            best = index;
            best_value = value;
        }
    }
    best
}

/// Finds one word's tokens as a compact subsequence of the decoded
/// stream starting at or after `start`. Searches forward across earlier
/// speech or digressions, while requiring all tokens of the word to sit
/// within a bounded index and time span so a stray earlier letter cannot
/// pull a word spoken much later back into earlier audio. Returns the
/// sample the word's first token started at and the decoded index just
/// past the word.
fn match_word_in_decoded(
    decoded: &[(usize, usize)],
    start: usize,
    tokens: &[usize],
) -> Option<(usize, usize)> {
    let first_token = *tokens.first()?;
    if start >= decoded.len() {
        return None;
    }
    let rate = crate::SAMPLE_RATE as usize;
    let max_index_span = tokens.len().saturating_mul(3).saturating_add(8);
    let max_sample_span = tokens
        .len()
        .saturating_mul(rate)
        .saturating_add(rate.saturating_mul(2));
    for cand in start..decoded.len() {
        let Some(&(first_sample, token)) = decoded.get(cand) else {
            break;
        };
        if token != first_token {
            continue;
        }
        if tokens.len() == 1 {
            return Some((first_sample, cand + 1));
        }
        let end_limit = decoded.len().min(cand.saturating_add(max_index_span));
        let mut matched = 1usize;
        let mut index = cand + 1;
        while index < end_limit && matched < tokens.len() {
            let Some(&(sample, cur)) = decoded.get(index) else {
                break;
            };
            if sample.saturating_sub(first_sample) > max_sample_span {
                break;
            }
            if tokens.get(matched).copied() == Some(cur) {
                matched += 1;
            }
            index += 1;
        }
        if matched == tokens.len() {
            return Some((first_sample, index));
        }
    }
    None
}

/// Anchors each script word in `decoded` in order. A local match is
/// accepted directly; a far jump across earlier speech or a digression
/// is rejected only when the next non-empty script word matches earlier
/// (meaning the current word was misheard locally rather than spoken
/// later).
fn anchor_words_in_decoded(
    decoded: &[(usize, usize)],
    word_tokens: &[Vec<usize>],
    cancel: &AtomicBool,
) -> Result<Vec<Option<usize>>, TranscribeError> {
    let mut anchors: Vec<Option<usize>> = vec![None; word_tokens.len()];
    let mut at = 0usize;
    for (index, tokens) in word_tokens.iter().enumerate() {
        check_cancel(cancel)?;
        if tokens.is_empty() {
            continue;
        }
        let Some((sample, next)) = match_word_in_decoded(decoded, at, tokens) else {
            continue;
        };
        let local_limit = at
            .saturating_add(tokens.len().saturating_mul(4))
            .saturating_add(128);
        if next > local_limit
            && let Some(next_tokens) = word_tokens[index + 1..]
                .iter()
                .find(|candidate| !candidate.is_empty())
            && match_word_in_decoded(&decoded[..next], at, next_tokens).is_some()
        {
            continue;
        }
        anchors[index] = Some(sample);
        at = next;
    }
    Ok(anchors)
}

/// The approximate speaking sample of every word: its coarse-decode
/// anchor when one was found, otherwise interpolated between the
/// neighbouring anchors by token share, extrapolated locally before the
/// first anchor and after the last anchor at a bounded speaking rate
/// (so an unanchored edge word stays near its anchor rather than
/// stretching across minutes of silence), and distributed across the
/// clip proportionally when nothing was placed at all. The result is
/// non-decreasing and stays inside the clip.
fn approximate_word_samples(
    word_tokens: &[Vec<usize>],
    anchors: &[Option<usize>],
    total_samples: usize,
) -> Vec<usize> {
    // Default 100 ms/token at 16 kHz, clamped to 50..=250 ms/token when
    // estimated from two or more anchors.
    const DEFAULT_SAMPLES_PER_TOKEN: u128 = 1_600;
    const MIN_SAMPLES_PER_TOKEN: u128 = 800;
    const MAX_SAMPLES_PER_TOKEN: u128 = 4_000;

    let count = word_tokens.len();
    let mut cumulative: Vec<u128> = Vec::with_capacity(count + 1);
    let mut running: u128 = 0;
    for tokens in word_tokens {
        cumulative.push(running);
        running = running.saturating_add(tokens.len() as u128);
    }
    cumulative.push(running);
    let total_tokens = running;
    let total = total_samples.max(1) as u128;
    // Estimate a bounded per-token rate for local head/tail extrapolation.
    let first_anchor = anchors.iter().position(Option::is_some);
    let last_anchor = anchors.iter().rposition(Option::is_some);
    let edge_rate = match (first_anchor, last_anchor) {
        (Some(first), Some(last)) if first < last => {
            let from = anchors.get(first).copied().flatten().unwrap_or(0);
            let to = anchors.get(last).copied().flatten().unwrap_or(0);
            let dt = to.saturating_sub(from) as u128;
            let dk = cumulative
                .get(last)
                .copied()
                .unwrap_or(0)
                .saturating_sub(cumulative.get(first).copied().unwrap_or(0));
            if dt > 0 && dk > 0 {
                (dt / dk).clamp(MIN_SAMPLES_PER_TOKEN, MAX_SAMPLES_PER_TOKEN)
            } else {
                DEFAULT_SAMPLES_PER_TOKEN
            }
        }
        _ => DEFAULT_SAMPLES_PER_TOKEN,
    };
    // Previous and next anchored word for each position.
    let mut previous_anchor: Vec<Option<usize>> = vec![None; count];
    let mut last: Option<usize> = None;
    let mut seen = 0usize;
    for slot in &mut previous_anchor {
        *slot = last;
        if anchors.get(seen).copied().flatten().is_some() {
            last = Some(seen);
        }
        seen = seen.saturating_add(1);
    }
    let mut next_anchor: Vec<Option<usize>> = vec![None; count];
    let mut upcoming: Option<usize> = None;
    let mut seen = count;
    for slot in next_anchor.iter_mut().rev() {
        seen = seen.saturating_sub(1);
        *slot = upcoming;
        if anchors.get(seen).copied().flatten().is_some() {
            upcoming = Some(seen);
        }
    }
    let ceil = total_samples.saturating_sub(1);
    let mut out: Vec<usize> = Vec::with_capacity(count);
    let mut floor = 0usize;
    for index in 0..count {
        let cum = cumulative.get(index).copied().unwrap_or(0);
        let anchor = anchors.get(index).copied().flatten();
        let sample = if let Some(at) = anchor {
            at.min(ceil)
        } else {
            match (previous_anchor[index], next_anchor[index]) {
                (Some(prev), Some(next)) => {
                    let from = anchors.get(prev).copied().flatten().unwrap_or(0).min(ceil);
                    let to = anchors.get(next).copied().flatten().unwrap_or(0).min(ceil);
                    let cum_from = cumulative.get(prev).copied().unwrap_or(0);
                    let span = cumulative
                        .get(next)
                        .copied()
                        .unwrap_or(0)
                        .saturating_sub(cum_from);
                    if span == 0 || to <= from {
                        from
                    } else {
                        let part = cum.saturating_sub(cum_from).min(span);
                        (from as u128 + (to - from) as u128 * part / span) as usize
                    }
                }
                (None, Some(next)) => {
                    let to = anchors.get(next).copied().flatten().unwrap_or(0).min(ceil);
                    let cum_next = cumulative.get(next).copied().unwrap_or(0);
                    let dist = cum_next.saturating_sub(cum);
                    let back = dist.saturating_mul(edge_rate).min(to as u128) as usize;
                    to.saturating_sub(back)
                }
                (Some(prev), None) => {
                    let from = anchors.get(prev).copied().flatten().unwrap_or(0).min(ceil);
                    let cum_from = cumulative.get(prev).copied().unwrap_or(0);
                    let part = cum.saturating_sub(cum_from);
                    let extra = part
                        .saturating_mul(edge_rate)
                        .min(ceil.saturating_sub(from) as u128)
                        as usize;
                    from.saturating_add(extra)
                }
                (None, None) => total
                    .saturating_mul(cum)
                    .checked_div(total_tokens)
                    .map_or(0, |value| value as usize),
            }
            .min(ceil)
        };
        let sample = sample.max(floor);
        floor = sample;
        out.push(sample);
    }
    out
}

/// Keep windows on the global CNN grid. Split the actual shared rows in
/// half, preserving context on both sides of each join. Offsets are samples.
fn visit_windows(
    samples: usize,
    config: &Wav2Vec2Config,
    plan: WindowPlan,
    infer: impl FnMut(std::ops::Range<usize>) -> Result<Vec<Vec<f32>>, TranscribeError>,
    consume: impl FnMut(usize, usize, Vec<Vec<f32>>) -> Result<(), TranscribeError>,
) -> Result<(), TranscribeError> {
    visit_windows_if(samples, config, plan, |_, _| true, infer, consume)
}

/// Like [`visit_windows`], but calls `infer` and `consume` only for window
/// segments where `should_run(seg_start, seg_end)` returns `true`.
fn visit_windows_if(
    samples: usize,
    config: &Wav2Vec2Config,
    plan: WindowPlan,
    mut should_run: impl FnMut(usize, usize) -> bool,
    mut infer: impl FnMut(std::ops::Range<usize>) -> Result<Vec<Vec<f32>>, TranscribeError>,
    mut consume: impl FnMut(usize, usize, Vec<Vec<f32>>) -> Result<(), TranscribeError>,
) -> Result<(), TranscribeError> {
    let rate = crate::SAMPLE_RATE as usize;
    let stride = config.total_stride();
    let direct = samples <= plan.direct_max_secs * rate;
    let window = if direct {
        samples
    } else {
        plan.window_secs * rate
    };
    let step_secs = plan.window_secs.saturating_sub(OVERLAP_SECS).max(1);
    let step = step_secs * rate / stride;
    let mut base = 0;
    let mut next = 0;
    loop {
        let start = base * stride;
        let end = samples.min(start + window);
        let last = end == samples;
        let frames = conv_frames(end - start, config);
        if !last && (step == 0 || frames <= step) {
            return Err(model_err(
                "The convolution settings prevent overlapping windows.".to_owned(),
            ));
        }
        let until = base
            + if last {
                frames
            } else {
                step + (frames - step) / 2
            };
        if until < next {
            return Err(model_err("Unexpected word-timing frame count.".to_owned()));
        }
        let seg_start = next * stride;
        let seg_end = if last { samples } else { until * stride };
        if should_run(seg_start, seg_end) {
            let mut rows = infer(start..end)?;
            if rows.len() != frames {
                return Err(model_err("Unexpected word-timing frame count.".to_owned()));
            }
            rows.truncate(until - base);
            rows.drain(..next - base);
            consume(seg_start, seg_end, rows)?;
        }
        if last {
            return Ok(());
        }
        next = until;
        base += step;
    }
}

#[test]
fn m101_t3_window_joins_preserve_absolute_frames() {
    let config = Wav2Vec2Config::parse(
        r#"{
        "conv_dim":[512,512,512,512,512,512,512], "conv_kernel":[10,3,3,3,3,2,2],
        "conv_stride":[5,2,2,2,2,2,2], "hidden_size":768, "num_hidden_layers":12,
        "num_attention_heads":12, "intermediate_size":3072, "num_conv_pos_embeddings":128,
        "vocab_size":32
    }"#,
    )
    .unwrap();
    config.check_window(960_000).unwrap();
    for samples in [80 * 16000, 80 * 16000 + 401, 901 * 16000] {
        let mut index = 0;
        visit_windows(
            samples,
            &config,
            WindowPlan {
                direct_max_secs: DIRECT_MAX_SECS,
                window_secs: WINDOW_SECS,
            },
            |range| {
                let base = range.start / 320;
                Ok((0..conv_frames(range.len(), &config))
                    .map(|i| vec![(base + i) as f32])
                    .collect())
            },
            |start, end, rows| {
                assert_eq!(start / 16, index * 20);
                if start == 0 {
                    assert_eq!(end / 16, 1374 * 20);
                }
                for row in rows {
                    assert_eq!(row[0] as usize, index);
                    index += 1;
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(index, (samples - 400) / 320 + 1);
    }
}

#[test]
fn hunt0190s_b_long_audio_short_script_is_not_confined_to_last_window() {
    use candle_nn::VarBuilder;
    use std::collections::HashMap;

    let device = Device::Cpu;
    let config = Wav2Vec2Config {
        conv_dim: vec![1; 7],
        conv_kernel: vec![10, 3, 3, 3, 3, 2, 2],
        conv_stride: vec![50, 2, 2, 2, 2, 2, 2],
        hidden_size: 4,
        num_hidden_layers: 1,
        num_attention_heads: 1,
        intermediate_size: 4,
        num_conv_pos_embedding_groups: 1,
        num_conv_pos_embeddings: 4,
        vocab_size: 32,
        feat_extract_norm: "none".to_owned(),
        do_stable_layer_norm: false,
        layer_norm_eps: 1e-5,
    };
    let zeros = |shape: &[usize]| Tensor::zeros(shape, DType::F32, &device).expect("zeros");
    let ones = |shape: &[usize]| Tensor::ones(shape, DType::F32, &device).expect("ones");
    let mut tensors: HashMap<String, Tensor> = HashMap::new();
    let mut in_ch = 1usize;
    for (i, &out_ch) in config.conv_dim.iter().enumerate() {
        tensors.insert(
            format!("wav2vec2.feature_extractor.conv_layers.{i}.conv.weight"),
            zeros(&[out_ch, in_ch, config.conv_kernel[i]]),
        );
        in_ch = out_ch;
    }
    tensors.insert(
        "wav2vec2.feature_projection.layer_norm.weight".into(),
        ones(&[in_ch]),
    );
    tensors.insert(
        "wav2vec2.feature_projection.layer_norm.bias".into(),
        zeros(&[in_ch]),
    );
    tensors.insert(
        "wav2vec2.feature_projection.projection.weight".into(),
        zeros(&[config.hidden_size, in_ch]),
    );
    tensors.insert(
        "wav2vec2.feature_projection.projection.bias".into(),
        zeros(&[config.hidden_size]),
    );
    tensors.insert(
        "wav2vec2.encoder.pos_conv_embed.conv.weight".into(),
        zeros(&[
            config.hidden_size,
            config.hidden_size / config.num_conv_pos_embedding_groups,
            config.num_conv_pos_embeddings,
        ]),
    );
    tensors.insert(
        "wav2vec2.encoder.pos_conv_embed.conv.bias".into(),
        zeros(&[config.hidden_size]),
    );
    tensors.insert(
        "wav2vec2.encoder.layer_norm.weight".into(),
        ones(&[config.hidden_size]),
    );
    tensors.insert(
        "wav2vec2.encoder.layer_norm.bias".into(),
        zeros(&[config.hidden_size]),
    );
    for name in ["q_proj", "k_proj", "v_proj", "out_proj"] {
        tensors.insert(
            format!("wav2vec2.encoder.layers.0.attention.{name}.weight"),
            zeros(&[config.hidden_size, config.hidden_size]),
        );
        tensors.insert(
            format!("wav2vec2.encoder.layers.0.attention.{name}.bias"),
            zeros(&[config.hidden_size]),
        );
    }
    tensors.insert(
        "wav2vec2.encoder.layers.0.layer_norm.weight".into(),
        ones(&[config.hidden_size]),
    );
    tensors.insert(
        "wav2vec2.encoder.layers.0.layer_norm.bias".into(),
        zeros(&[config.hidden_size]),
    );
    tensors.insert(
        "wav2vec2.encoder.layers.0.feed_forward.intermediate_dense.weight".into(),
        zeros(&[config.intermediate_size, config.hidden_size]),
    );
    tensors.insert(
        "wav2vec2.encoder.layers.0.feed_forward.intermediate_dense.bias".into(),
        zeros(&[config.intermediate_size]),
    );
    tensors.insert(
        "wav2vec2.encoder.layers.0.feed_forward.output_dense.weight".into(),
        zeros(&[config.hidden_size, config.intermediate_size]),
    );
    tensors.insert(
        "wav2vec2.encoder.layers.0.feed_forward.output_dense.bias".into(),
        zeros(&[config.hidden_size]),
    );
    tensors.insert(
        "wav2vec2.encoder.layers.0.final_layer_norm.weight".into(),
        ones(&[config.hidden_size]),
    );
    tensors.insert(
        "wav2vec2.encoder.layers.0.final_layer_norm.bias".into(),
        zeros(&[config.hidden_size]),
    );
    tensors.insert(
        "lm_head.weight".into(),
        zeros(&[config.vocab_size, config.hidden_size]),
    );
    tensors.insert("lm_head.bias".into(), zeros(&[config.vocab_size]));
    let vb = VarBuilder::from_tensors(tensors, DType::F32, &device);
    let net = Wav2Vec2Net::load(
        &vb,
        &QuantizedWeights::new(HashMap::new()),
        &config,
        &device,
    )
    .expect("tiny net");
    let mut tokens = vec!["<pad>".to_string(), "|".to_string(), "<unk>".to_string()];
    for c in 'A'..='Z' {
        tokens.push(c.to_string());
    }
    tokens.extend(["0".to_string(), "1".to_string(), "2".to_string()]);
    let vocab = CtcVocab::from_tokens(tokens).expect("vocab");
    let aligner = Wav2Vec2Aligner { net, vocab };
    let cancel = AtomicBool::new(false);
    let words = vec!["HELLO".to_string()];
    let short = aligner
        .align(&vec![0.0_f32; 900 * 16_000], &words, &cancel)
        .expect("align 900 s");
    let long = aligner
        .align(&vec![0.0_f32; 901 * 16_000], &words, &cancel)
        .expect("align 901 s");
    assert_eq!(short.len(), 1);
    assert_eq!(long.len(), 1);
    println!(
        "900s -> {}..{}  901s -> {}..{}",
        short[0].start_ms, short[0].end_ms, long[0].start_ms, long[0].end_ms
    );
    assert!(
        long[0].start_ms < 10_000,
        "extending 900 s to 901 s moved the only word to {} ms of a 901000 ms clip",
        long[0].start_ms
    );
}

#[test]
fn m107_b2_long_audio_words_are_placed_where_the_audio_says() {
    // Decoded tokens for "HELLO WORLD" spoken in the first seconds of a
    // 901 s clip; the sample positions are the token start samples.
    let decoded: Vec<(usize, usize)> = [
        (16_000, 8),   // H
        (32_000, 5),   // E
        (48_000, 12),  // L
        (64_000, 12),  // L
        (80_000, 15),  // O
        (112_000, 23), // W
        (128_000, 15), // O
        (144_000, 18), // R
        (160_000, 12), // L
        (176_000, 4),  // D
    ]
    .into_iter()
    .map(|(sample, letter)| (sample, letter - 1))
    .collect();
    // Token ids in this scratch vocab are the alphabet positions used
    // above (A=0), so HELLO = [7,4,11,11,14] and WORLD = [22,14,17,11,3].
    let hello = [7usize, 4, 11, 11, 14];
    let world = [22usize, 14, 17, 11, 3];
    let (hello_sample, after_hello) =
        match_word_in_decoded(&decoded, 0, &hello).expect("HELLO is placed");
    assert_eq!(hello_sample, 16_000);
    let (world_sample, _after_world) =
        match_word_in_decoded(&decoded, after_hello, &world).expect("WORLD is placed");
    assert_eq!(world_sample, 112_000);

    let word_tokens = vec![hello.to_vec(), world.to_vec()];
    let anchors = vec![Some(hello_sample), Some(world_sample)];
    let approx = approximate_word_samples(&word_tokens, &anchors, 901 * 16_000);
    assert_eq!(approx, vec![16_000, 112_000]);
}

#[test]
fn m107_b2_unplaced_long_audio_words_interpolate_between_anchors() {
    // Three five-token words; only the first and last were placed by the
    // coarse decode, a minute apart. The middle word sits halfway by
    // token share, not at its share of the whole script.
    let word_tokens = vec![vec![1usize; 5], vec![2usize; 5], vec![3usize; 5]];
    let anchors = vec![Some(160_000), None, Some(160_000 + 60 * 16_000)];
    let approx = approximate_word_samples(&word_tokens, &anchors, 901 * 16_000);
    assert_eq!(approx[0], 160_000);
    assert_eq!(approx[1], 160_000 + 30 * 16_000);
    assert_eq!(approx[2], 160_000 + 60 * 16_000);

    // Nothing placed at all: proportional from the clip start, so a
    // one-word script starts the clip instead of its last window.
    let approx = approximate_word_samples(&[vec![7usize; 5]], &[None], 901 * 16_000);
    assert_eq!(approx, vec![0]);

    // A word the decode misheard consumes nothing.
    let decoded = vec![(0, 1usize), (100, 2), (200, 3)];
    assert!(match_word_in_decoded(&decoded, 0, &[9, 9]).is_none());

    // Equal emission rows tie-break to the blank token.
    assert_eq!(argmax_token(&[0.0, 0.0, 0.0], 0), 0);
    assert_eq!(argmax_token(&[], 0), 0);
}

#[test]
fn m107_b2_unanchored_edge_words_stay_near_anchor_and_partial_scripts_anchor_past_intro() {
    let rate = 16_000usize;
    let clip_samples = 901 * rate;

    // 1. Unanchored trailing word in a short script at 0..8 s of a 901 s clip
    // stays in the first window near 5 s instead of stretching to ~450 s.
    let word_tokens = vec![vec![1usize; 5], vec![2usize; 5]];
    let approx = approximate_word_samples(&word_tokens, &[Some(5 * rate), None], clip_samples);
    assert_eq!(approx[0], 5 * rate);
    assert!(
        approx[1] >= 5 * rate && approx[1] < 10 * rate,
        "trailing unanchored word drifted to {} s",
        approx[1] / rate
    );

    // 2. Unanchored leading word in a short script at 890..892 s of a 901 s
    // clip stays near 890 s instead of falling back to sample 0.
    let approx = approximate_word_samples(&word_tokens, &[None, Some(891 * rate)], clip_samples);
    assert_eq!(approx[1], 891 * rate);
    assert!(
        approx[0] >= 885 * rate && approx[0] <= 891 * rate,
        "leading unanchored word drifted to {} s",
        approx[0] / rate
    );

    // 3. Partial script spoken at 600 s after 200 decoded tokens of earlier
    // speech (including a stray first letter 'H' at 10 s) anchors at 600 s,
    // and the stray 'H' at 10 s does not pull "HELLO" back to 10 s.
    let hello = [7usize, 4, 11, 11, 14];
    let world = [22usize, 14, 17, 11, 3];
    let mut decoded: Vec<(usize, usize)> = Vec::new();
    // 200 tokens of unrelated earlier speech at 1..200 s, with a stray 'H' at 10 s.
    for i in 0..200usize {
        let sample = (i + 1) * rate;
        let tok = if i == 9 { 7 } else { 25 }; // stray H at 10 s, else Z
        decoded.push((sample, tok));
    }
    // Spoken "HELLO WORLD" at 600 s.
    for (offset, &tok) in hello.iter().chain(world.iter()).enumerate() {
        decoded.push((600 * rate + offset * 1_600, tok));
    }
    let cancel = AtomicBool::new(false);
    let anchors = anchor_words_in_decoded(&decoded, &[hello.to_vec(), world.to_vec()], &cancel)
        .expect("anchor");
    assert_eq!(anchors[0], Some(600 * rate));
    assert_eq!(anchors[1], Some(600 * rate + 5 * 1_600));

    // A stray 'H' at 10 s plus only "ELLO" at 600 s must not match at 10 s.
    let mut stray_only: Vec<(usize, usize)> = vec![(10 * rate, 7)];
    for (offset, &tok) in hello[1..].iter().enumerate() {
        stray_only.push((600 * rate + offset * 1_600, tok));
    }
    assert_eq!(match_word_in_decoded(&stray_only, 0, &hello), None);

    // 4. Filtered window visits skip inference on windows with no words.
    let config = Wav2Vec2Config::parse(
        r#"{
        "conv_dim":[512,512,512,512,512,512,512], "conv_kernel":[10,3,3,3,3,2,2],
        "conv_stride":[5,2,2,2,2,2,2], "hidden_size":768, "num_hidden_layers":12,
        "num_attention_heads":12, "intermediate_size":3072, "num_conv_pos_embeddings":128,
        "vocab_size":32
    }"#,
    )
    .unwrap();
    let plan = WindowPlan {
        direct_max_secs: DIRECT_MAX_SECS,
        window_secs: WINDOW_SECS,
    };
    let word_samples = [5 * rate, 6 * rate];
    let mut infer_calls = 0usize;
    visit_windows_if(
        clip_samples,
        &config,
        plan,
        |start, end| {
            word_samples.partition_point(|&at| at < start)
                < word_samples.partition_point(|&at| at < end)
        },
        |range| {
            infer_calls += 1;
            Ok(vec![vec![0.0f32]; conv_frames(range.len(), &config)])
        },
        |_start, _end, _rows| Ok(()),
    )
    .expect("filtered visit");
    assert_eq!(infer_calls, 1, "empty windows must not run inference");
}

#[test]
fn m107_s9_aligner_compute_dtype_is_bf16_on_metal_and_never_f16() {
    assert_eq!(aligner_compute_dtype(true), DType::BF16);
    assert_eq!(aligner_compute_dtype(false), DType::F32);
    assert_ne!(aligner_compute_dtype(true), DType::F16);
    assert_ne!(aligner_compute_dtype(false), DType::F16);
}

#[test]
fn m107_s9_window_plan_uses_twenty_seconds_at_eight_gib_or_less() {
    let gib = 1024 * 1024 * 1024u64;
    let low = window_plan_for_total_memory(Some(8 * gib));
    assert_eq!(low.direct_max_secs, 20);
    assert_eq!(low.window_secs, 20);
    let smaller = window_plan_for_total_memory(Some(4 * gib));
    assert_eq!(smaller, low);
    // More memory, and an unreadable total, keep the current window.
    for total in [Some(8 * gib + 1), Some(24 * gib), None] {
        let plan = window_plan_for_total_memory(total);
        assert_eq!(plan.direct_max_secs, DIRECT_MAX_SECS, "{total:?}");
        assert_eq!(plan.window_secs, WINDOW_SECS, "{total:?}");
    }
}

#[test]
fn m107_s9_low_memory_windows_cover_every_frame() {
    let config = Wav2Vec2Config::parse(
        r#"{
        "conv_dim":[512,512,512,512,512,512,512], "conv_kernel":[10,3,3,3,3,2,2],
        "conv_stride":[5,2,2,2,2,2,2], "hidden_size":768, "num_hidden_layers":12,
        "num_attention_heads":12, "intermediate_size":3072, "num_conv_pos_embeddings":128,
        "vocab_size":32
    }"#,
    )
    .unwrap();
    let plan = WindowPlan {
        direct_max_secs: LOW_MEMORY_DIRECT_MAX_SECS,
        window_secs: LOW_MEMORY_WINDOW_SECS,
    };
    for samples in [36 * 16000, 80 * 16000 + 401] {
        let mut index = 0;
        let mut longest = 0usize;
        visit_windows(
            samples,
            &config,
            plan,
            |range| {
                longest = longest.max(range.len());
                let base = range.start / 320;
                Ok((0..conv_frames(range.len(), &config))
                    .map(|i| vec![(base + i) as f32])
                    .collect())
            },
            |_start, _end, rows| {
                for row in rows {
                    assert_eq!(row[0] as usize, index);
                    index += 1;
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(index, (samples - 400) / 320 + 1, "{samples}");
        assert!(longest <= LOW_MEMORY_WINDOW_SECS * 16000, "{longest}");
        assert_eq!(longest, LOW_MEMORY_WINDOW_SECS * 16000, "{samples}");
    }
}

#[test]
fn m107_s9_fused_pos_weight_computes_in_f32_and_casts_back() {
    use std::collections::HashMap;

    // hidden 4, in_per_group 2, kernel 3, with a per-kernel-position g.
    let device = Device::Cpu;
    let v_values: Vec<f32> = (0..24).map(|i| (i as f32 - 11.5) * 0.35).collect();
    let g_values = [0.5f32, 1.0, 0.8];
    let v = Tensor::from_vec(v_values.clone(), (4, 2, 3), &device)
        .unwrap()
        .to_dtype(DType::BF16)
        .unwrap();
    let g = Tensor::from_vec(g_values.to_vec(), (1, 1, 3), &device)
        .unwrap()
        .to_dtype(DType::BF16)
        .unwrap();
    let tensors = HashMap::from([("weight_v".to_owned(), v), ("weight_g".to_owned(), g)]);
    let vb = VarBuilder::from_tensors(tensors, DType::BF16, &device);
    let fused = fused_pos_weight(&vb, 4, 2, 3).unwrap();
    assert_eq!(fused.dtype(), DType::BF16);
    assert_eq!(fused.dims(), &[4, 2, 3]);

    // Each kernel position ends up with magnitude |g| (the F32 reference
    // computation, read back through BF16 rounding).
    let flat = fused
        .to_dtype(DType::F32)
        .unwrap()
        .permute((2, 0, 1))
        .unwrap()
        .reshape((3, 8))
        .unwrap()
        .to_vec2::<f32>()
        .unwrap();
    for (row, want) in flat.iter().zip(g_values) {
        let norm: f32 = row.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!((norm - want).abs() < 0.02, "norm {norm} vs {want}");
    }
}
