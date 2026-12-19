//! `facebook/wav2vec2-base-960h` on candle: CNN feature extractor, feature
//! projection, convolutional positional embedding, Transformer encoder and
//! the CTC `lm_head`, producing per-frame log-probabilities.
//!
//! Loading is safe (no mmap): weights come from
//! [`crate::safetensors_safe::load_safetensors_files`] inside a
//! `catch_unwind`, and every failure becomes [`TranscribeError::Model`].

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{DType, Device, Tensor};
use candle_nn::{Conv1d, Conv1dConfig, GroupNorm, LayerNorm, Linear, Module, VarBuilder};
use coursecraft_course::TranscriptWord;

use crate::device::select_device;
use crate::safetensors_safe::load_safetensors_files;
use crate::{ForcedAligner, TranscribeError};

use super::config::{CtcVocab, MAX_CONFIG_BYTES, Wav2Vec2Config};
use super::ctc;

/// Audio at or below this length is aligned in one model pass.
const DIRECT_MAX_SECS: usize = 60;
/// Window length for chunked emission runs on longer audio.
const WINDOW_SECS: usize = 30;
/// Overlap trimmed between consecutive chunked windows.
const OVERLAP_SECS: usize = 5;
/// Step between chunked windows.
const STEP_SECS: usize = WINDOW_SECS - OVERLAP_SECS;
/// Beyond this length, alignment is windowed word-by-word instead of one
/// global CTC pass, keeping memory bounded on multi-hour clips.
const WINDOWED_AFTER_SECS: usize = 15 * 60;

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
fn read_capped(path: &Path) -> Result<String, TranscribeError> {
    let meta = std::fs::metadata(path)
        .map_err(|e| model_err(format!("Couldn't read {}: {e}", path.display())))?;
    if meta.len() > MAX_CONFIG_BYTES {
        return Err(model_err(format!(
            "The file {} is unexpectedly large.",
            path.display()
        )));
    }
    let bytes = std::fs::read(path)
        .map_err(|e| model_err(format!("Couldn't read {}: {e}", path.display())))?;
    if bytes.len() as u64 > MAX_CONFIG_BYTES {
        return Err(model_err(format!(
            "The file {} is unexpectedly large.",
            path.display()
        )));
    }
    String::from_utf8(bytes).map_err(|_| {
        model_err(format!(
            "The file {} is not valid UTF-8 text.",
            path.display()
        ))
    })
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

fn linear_from(vb: &VarBuilder, in_dim: usize, out_dim: usize) -> Result<Linear, TranscribeError> {
    let weight = vb
        .get((out_dim, in_dim), "weight")
        .map_err(|e| model_err(format!("The wav2vec2 weights do not match the config: {e}")))?;
    let bias = vb
        .get(out_dim, "bias")
        .map_err(|e| model_err(format!("The wav2vec2 weights do not match the config: {e}")))?;
    Ok(Linear::new(weight, Some(bias)))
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
    q_proj: Linear,
    k_proj: Linear,
    v_proj: Linear,
    out_proj: Linear,
    layer_norm: LayerNorm,
    intermediate: Linear,
    output_dense: Linear,
    final_layer_norm: LayerNorm,
}

/// One loaded wav2vec2 CTC model.
#[derive(Debug)]
struct Wav2Vec2Net {
    config: Wav2Vec2Config,
    convs: Vec<Conv1d>,
    first_norm: Option<FirstNorm>,
    proj_norm: LayerNorm,
    projection: Linear,
    pos_conv: Conv1d,
    encoder_norm: LayerNorm,
    layers: Vec<EncoderLayer>,
    lm_head: Linear,
    device: Device,
}

#[derive(Debug)]
enum FirstNorm {
    Group(GroupNorm),
    Layer(LayerNorm),
}

impl Wav2Vec2Net {
    fn load(
        vb: &VarBuilder,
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
        let proj_norm = layer_norm_from(&proj.pp("layer_norm"), in_ch, eps)?;
        let projection = linear_from(&proj.pp("projection"), in_ch, hidden)?;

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
            let attn = layer.pp("attention");
            let ff = layer.pp("feed_forward");
            layers.push(EncoderLayer {
                q_proj: linear_from(&attn.pp("q_proj"), hidden, hidden)?,
                k_proj: linear_from(&attn.pp("k_proj"), hidden, hidden)?,
                v_proj: linear_from(&attn.pp("v_proj"), hidden, hidden)?,
                out_proj: linear_from(&attn.pp("out_proj"), hidden, hidden)?,
                layer_norm: layer_norm_from(&layer.pp("layer_norm"), hidden, eps)?,
                intermediate: linear_from(
                    &ff.pp("intermediate_dense"),
                    hidden,
                    config.intermediate_size,
                )?,
                output_dense: linear_from(
                    &ff.pp("output_dense"),
                    config.intermediate_size,
                    hidden,
                )?,
                final_layer_norm: layer_norm_from(&layer.pp("final_layer_norm"), hidden, eps)?,
            });
        }

        let lm_head = linear_from(&vb.pp("lm_head"), hidden, config.vocab_size)?;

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
        if conv_frames(samples.len(), &self.config) == 0 {
            return Ok(Vec::new());
        }
        let normalized = normalize_waveform(samples);
        let mut x = Tensor::from_vec(normalized, (1, 1, samples.len()), &self.device)
            .map_err(Self::run_err)?;
        for (i, conv) in self.convs.iter().enumerate() {
            x = conv.forward(&x).map_err(Self::run_err)?;
            if i == 0 {
                match &self.first_norm {
                    Some(FirstNorm::Group(gn)) => {
                        x = gn.forward(&x).map_err(Self::run_err)?;
                    }
                    Some(FirstNorm::Layer(ln)) => {
                        x = x.transpose(1, 2).map_err(Self::run_err)?;
                        x = ln.forward(&x).map_err(Self::run_err)?;
                        x = x.transpose(1, 2).map_err(Self::run_err)?;
                    }
                    None => {}
                }
            }
            x = x.gelu_erf().map_err(Self::run_err)?;
            check_cancel(cancel)?;
        }
        // (1, T, C) -> LayerNorm -> Linear (1, T, H)
        x = x.transpose(1, 2).map_err(Self::run_err)?;
        x = self.proj_norm.forward(&x).map_err(Self::run_err)?;
        x = self.projection.forward(&x).map_err(Self::run_err)?;
        let frames = x.dims().get(1).copied().unwrap_or(0);
        if frames == 0 {
            return Ok(Vec::new());
        }

        // Convolutional positional embedding with residual add.
        let pos_in = x.transpose(1, 2).map_err(Self::run_err)?;
        let mut pos = self.pos_conv.forward(&pos_in).map_err(Self::run_err)?;
        if pos.dims().get(2).copied().unwrap_or(0) > frames {
            pos = pos.narrow(2, 0, frames).map_err(Self::run_err)?;
        }
        pos = pos.gelu_erf().map_err(Self::run_err)?;
        pos = pos.transpose(1, 2).map_err(Self::run_err)?;
        x = x.broadcast_add(&pos).map_err(Self::run_err)?;

        let stable = self.config.do_stable_layer_norm;
        if !stable {
            x = self.encoder_norm.forward(&x).map_err(Self::run_err)?;
        }
        let heads = self.config.num_attention_heads;
        let head_dim = self.config.hidden_size / heads;
        for layer in &self.layers {
            check_cancel(cancel)?;
            x = self.encoder_layer(layer, &x, heads, head_dim, stable, cancel)?;
        }
        if stable {
            x = self.encoder_norm.forward(&x).map_err(Self::run_err)?;
        }
        check_cancel(cancel)?;

        let logits = self.lm_head.forward(&x).map_err(Self::run_err)?;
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
            let r = t
                .reshape((batch, frames, heads, head_dim))
                .map_err(run_err)?;
            r.transpose(1, 2).map_err(run_err)
        };
        let q = split_heads(&layer.q_proj.forward(x).map_err(run_err)?)?;
        let k = split_heads(&layer.k_proj.forward(x).map_err(run_err)?)?;
        let v = split_heads(&layer.v_proj.forward(x).map_err(run_err)?)?;
        let scores = q
            .matmul(&k.transpose(2, 3).map_err(run_err)?)
            .map_err(run_err)?;
        let scale = (head_dim as f64).sqrt();
        let scores = (scores / scale).map_err(run_err)?;
        let weights = candle_nn::ops::softmax(&scores, 3).map_err(run_err)?;
        let context = weights.matmul(&v).map_err(run_err)?;
        let merged = context
            .transpose(1, 2)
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
    // Per-output-channel magnitude: g shaped [hidden, 1, 1] or [hidden].
    if g_dims == [hidden, 1, 1] || g_dims == [hidden] {
        let norm = v
            .sqr()
            .map_err(err)?
            .sum_keepdim(1)
            .map_err(err)?
            .sum_keepdim(2)
            .map_err(err)?
            .sqrt()
            .map_err(err)?;
        let g3 = g.reshape((hidden, 1, 1)).map_err(err)?;
        let scaled = v.broadcast_div(&norm).map_err(err)?;
        return scaled.broadcast_mul(&g3).map_err(err);
    }
    // Per-kernel-position magnitude (the published checkpoint): g [1, 1, K],
    // or a single scalar broadcast.
    if g_dims == [1, 1, kernel] || g_dims == [1] || g_dims.is_empty() {
        let _ = v_dims;
        let transposed = v.permute((2, 0, 1)).map_err(err)?;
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
        let scaled = v.broadcast_div(&norm).map_err(err)?;
        let g3 = if g_dims == [1, 1, kernel] {
            g
        } else {
            g.reshape((1, 1, 1)).map_err(err)?
        };
        return scaled.broadcast_mul(&g3).map_err(err);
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
    let config_text = read_capped(&dir.join("config.json"))?;
    let config = Wav2Vec2Config::parse(&config_text)?;
    let vocab_text = read_capped(&dir.join("vocab.json"))?;
    let vocab = CtcVocab::parse(&vocab_text, Some(config.vocab_size))?;
    let device = select_device(use_metal);
    let weights: Vec<PathBuf> = vec![dir.join("model.safetensors")];
    let vb = load_safetensors_files(&weights, DType::F32, &device)?;
    let net = Wav2Vec2Net::load(&vb, &config, &device)?;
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
        let mut owned = crate::audio::sanitize_samples(samples_16k);
        owned.truncate(crate::MAX_SAMPLES);
        let stride = u32::try_from(self.net.config.total_stride()).unwrap_or(u32::MAX);
        let duration_ms = crate::duration_ms(&owned);
        let word_tokens: Vec<Vec<usize>> = words
            .iter()
            .map(|w| ctc::normalize_word_to_tokens(w, &self.vocab))
            .collect();
        let token_counts: Vec<usize> = word_tokens.iter().map(Vec::len).collect();

        if owned.len() <= DIRECT_MAX_SECS * crate::SAMPLE_RATE as usize {
            let emissions = self.net.emissions(&owned, cancel)?;
            if emissions.is_empty() {
                return Ok(ctc::proportional_align(words, &token_counts, duration_ms));
            }
            return Ok(ctc::align_emissions(
                &emissions,
                words,
                &self.vocab,
                stride,
                duration_ms,
            ));
        }

        if owned.len() > WINDOWED_AFTER_SECS * crate::SAMPLE_RATE as usize {
            return self.align_windowed(&owned, words, &token_counts, stride, duration_ms, cancel);
        }

        // 60 s < audio <= 15 min: overlapping 30 s windows, trimmed
        // emissions concatenated, then one global CTC alignment.
        let window = WINDOW_SECS * crate::SAMPLE_RATE as usize;
        let step = STEP_SECS * crate::SAMPLE_RATE as usize;
        let overlap_frames =
            (OVERLAP_SECS * crate::SAMPLE_RATE as usize) / self.net.config.total_stride().max(1);
        let mut all: Vec<Vec<f32>> = Vec::new();
        let mut start = 0usize;
        let mut first = true;
        loop {
            check_cancel(cancel)?;
            let end = (start + window).min(owned.len());
            let emissions = self.net.emissions(&owned[start..end], cancel)?;
            if first {
                all.extend(emissions);
                first = false;
            } else if emissions.len() > overlap_frames {
                all.extend(emissions.into_iter().skip(overlap_frames));
            }
            if end >= owned.len() {
                break;
            }
            start += step;
        }
        if all.is_empty() {
            return Ok(ctc::proportional_align(words, &token_counts, duration_ms));
        }
        Ok(ctc::align_emissions(
            &all,
            words,
            &self.vocab,
            stride,
            duration_ms,
        ))
    }

    /// Windowed alignment for very long clips: each 30 s window aligns the
    /// slice of words whose proportional token budget falls inside it, with
    /// times offset by the window start. Peak memory stays bounded.
    fn align_windowed(
        &self,
        samples: &[f32],
        words: &[String],
        token_counts: &[usize],
        stride: u32,
        duration_ms: u64,
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        let window = WINDOW_SECS * crate::SAMPLE_RATE as usize;
        let total_weight: u64 = token_counts.iter().map(|&c| c as u64).sum();
        let total_samples = samples.len() as u64;
        let mut out: Vec<TranscriptWord> = Vec::with_capacity(words.len());
        let mut word_start = 0usize;
        let mut cumulative: u64 = 0;
        let mut start = 0usize;
        loop {
            check_cancel(cancel)?;
            let end = (start + window).min(samples.len());
            let is_last = end >= samples.len();
            // Words whose token budget ends at or before this window's end.
            let target_end = if is_last || total_weight == 0 {
                words.len()
            } else {
                let budget = total_weight.saturating_mul(end as u64) / total_samples.max(1);
                let mut idx = word_start;
                let mut acc = cumulative;
                while idx < words.len() && acc + token_counts[idx] as u64 <= budget {
                    acc += token_counts[idx] as u64;
                    idx += 1;
                }
                idx
            };
            let window_duration_ms = crate::duration_ms(&samples[start..end]);
            let window_words: Vec<String> = words[word_start..target_end].to_vec();
            if !window_words.is_empty() {
                let emissions = self.net.emissions(&samples[start..end], cancel)?;
                let offset = crate::duration_ms(&samples[..start]);
                let aligned = if emissions.is_empty() {
                    ctc::proportional_align(
                        &window_words,
                        &token_counts[word_start..target_end],
                        window_duration_ms,
                    )
                } else {
                    ctc::align_emissions(
                        &emissions,
                        &window_words,
                        &self.vocab,
                        stride,
                        window_duration_ms,
                    )
                };
                for mut w in aligned {
                    w.start_ms = w
                        .start_ms
                        .saturating_add(offset)
                        .min(duration_ms.max(offset));
                    w.end_ms = w
                        .end_ms
                        .saturating_add(offset)
                        .min(duration_ms.max(w.start_ms));
                    if w.end_ms < w.start_ms {
                        w.end_ms = w.start_ms;
                    }
                    out.push(w);
                }
                cumulative += token_counts[word_start..target_end]
                    .iter()
                    .map(|&c| c as u64)
                    .sum::<u64>();
                word_start = target_end;
            }
            if is_last {
                break;
            }
            start += window;
        }
        // Any words the budget never assigned (zero-weight tail) inherit the
        // final boundary cleanly.
        while out.len() < words.len() {
            let idx = out.len();
            let boundary = out.last().map_or(duration_ms, |w| w.end_ms);
            out.push(TranscriptWord {
                text: words[idx].clone(),
                start_ms: boundary,
                end_ms: boundary,
                confidence: Some(0.0),
            });
        }
        Ok(out)
    }
}
