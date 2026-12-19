//! The Parakeet TDT 0.6B v2 FastConformer encoder on candle: the
//! depthwise-separable stride-2 mel subsampling (`DwStridingSubsampling`,
//! 8x), Shaw/Transformer-XL relative sinusoidal positional embeddings,
//! and the 24-layer FastConformer stack (macaron feed-forward,
//! relative multi-head self-attention, conformer convolution module
//! with batch norm, final layer norm).
//!
//! Tensor names and shapes follow the mlx-community safetensors
//! conversion verified in the t0 spike
//! (`docs/testing/m101-t0-transcription-findings.md`): `encoder.*`
//! prefixes, MLX channels-last convolution weights (Conv2d OHWI,
//! Conv1d OKI) permuted to candle's OIHW/OIK layout on load, no biases
//! on the subsampling pointwise stages' companions (feed-forward and
//! self-attention linears are bias-free), and batch norm (not layer
//! norm) inside the convolution module.
//!
//! Loading is safe (no mmap): weights come from
//! [`crate::safetensors_safe::load_sharded_or_single`] inside a
//! `catch_unwind`, converted to F32 compute tensors, and every failure
//! becomes [`TranscribeError::Model`].

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{DType, Device, Tensor};
use candle_nn::{
    Conv1d, Conv1dConfig, Conv2d, Conv2dConfig, LayerNorm, Linear, Module, VarBuilder,
};

use crate::TranscribeError;
use crate::device::select_device;
use crate::safetensors_safe::{load_sharded_or_single, read_model_json};

use super::config::{MAX_CONFIG_BYTES, ParakeetConfig};

/// LayerNorm epsilon of the FastConformer stack (NeMo default).
const LAYER_NORM_EPS: f64 = 1e-5;
/// Batch-norm epsilon of the conformer convolution module.
const BATCH_NORM_EPS: f64 = 1e-5;
/// Shortest mel input (frames) run through subsampling; shorter inputs
/// are zero-padded so every stride-2 stage sees at least one frame.
const MIN_MEL_FRAMES: usize = 8;

fn model_err(msg: String) -> TranscribeError {
    TranscribeError::Model(msg)
}

fn weight_err(e: impl std::fmt::Display) -> TranscribeError {
    model_err(format!("The Parakeet weights do not match the config: {e}"))
}

fn run_err(e: impl std::fmt::Display) -> TranscribeError {
    TranscribeError::Run(format!("The Parakeet encoder failed: {e}"))
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), TranscribeError> {
    if cancel.load(Ordering::Relaxed) {
        Err(TranscribeError::Cancelled)
    } else {
        Ok(())
    }
}

fn layer_norm_from(vb: &VarBuilder, dim: usize) -> Result<LayerNorm, TranscribeError> {
    let weight = vb.get(dim, "weight").map_err(weight_err)?;
    let bias = vb.get(dim, "bias").map_err(weight_err)?;
    Ok(LayerNorm::new(weight, bias, LAYER_NORM_EPS))
}

/// A bias-free linear stored as `{vb}.weight`.
fn linear_from(vb: &VarBuilder, in_dim: usize, out_dim: usize) -> Result<Linear, TranscribeError> {
    let weight = vb.get((out_dim, in_dim), "weight").map_err(weight_err)?;
    Ok(Linear::new(weight, None))
}

/// A macaron feed-forward block: `linear2(silu(linear1(x)))`, bias-free.
#[derive(Debug)]
struct FeedForward {
    linear1: Linear,
    linear2: Linear,
}

impl FeedForward {
    fn load(vb: &VarBuilder, config: &ParakeetConfig) -> Result<Self, TranscribeError> {
        Ok(Self {
            linear1: linear_from(&vb.pp("linear1"), config.d_model, config.ff_dim())?,
            linear2: linear_from(&vb.pp("linear2"), config.ff_dim(), config.d_model)?,
        })
    }

    fn forward(&self, x: &Tensor) -> Result<Tensor, TranscribeError> {
        let hidden = self.linear1.forward(x).map_err(run_err)?;
        let activated = hidden.silu().map_err(run_err)?;
        self.linear2.forward(&activated).map_err(run_err)
    }
}

/// Builds the relative positional embedding table for `frames` encoder
/// positions: `[1, 2 * frames - 1, d_model]`, where row `k` is the
/// sinusoidal embedding of the signed relative distance
/// `frames - 1 - k` (so row `frames - 1` is distance 0).
fn rel_pos_emb(frames: usize, d_model: usize, device: &Device) -> Result<Tensor, TranscribeError> {
    if frames == 0 || d_model == 0 {
        return Err(run_err("no encoder frames for the positional table"));
    }
    let rows = 2 * frames - 1;
    let mut values = Vec::with_capacity(rows.saturating_mul(d_model));
    for k in 0..rows {
        let distance = (frames - 1) as f64 - k as f64;
        for dim in 0..d_model {
            let pair = dim / 2;
            let exponent = -2.0 * pair as f64 * (10_000f64.ln() / d_model as f64);
            let angle = distance * exponent.exp();
            let value = if dim.is_multiple_of(2) {
                angle.sin()
            } else {
                angle.cos()
            };
            values.push(value as f32);
        }
    }
    Tensor::from_vec(values, (1, rows, d_model), device).map_err(run_err)
}

/// Converts a `[batch, heads, queries, 2 * queries - 1]` positional
/// score matrix into `[batch, heads, queries, queries]`, where entry
/// `(i, j)` is the score for relative distance `i - j` (NeMo /
/// Transformer-XL `rel_shift` indexing).
fn rel_shift(x: &Tensor) -> Result<Tensor, TranscribeError> {
    let dims = x.dims();
    if dims.len() != 4 {
        return Err(run_err("relative scores must have four dimensions"));
    }
    let (batch, heads, queries, wide) = (dims[0], dims[1], dims[2], dims[3]);
    if queries == 0 || wide != 2 * queries - 1 {
        return Err(run_err("relative scores have an unexpected width"));
    }
    let zero = Tensor::zeros((batch, heads, queries, 1), x.dtype(), x.device()).map_err(run_err)?;
    let padded = Tensor::cat(&[&zero, x], 3).map_err(run_err)?;
    let reshaped = padded
        .reshape((batch, heads, 2 * queries, queries))
        .map_err(run_err)?;
    let sliced = reshaped.narrow(2, 1, 2 * queries - 1).map_err(run_err)?;
    let restored = sliced
        .reshape((batch, heads, queries, wide))
        .map_err(run_err)?;
    restored.narrow(3, 0, queries).map_err(run_err)
}

/// Relative multi-head self-attention (Transformer-XL style, untied
/// `pos_bias_u` / `pos_bias_v`): scores are
/// `(q / scale + u) . k^T + rel_shift((q / scale + v) . p^T)`.
#[derive(Debug)]
struct RelAttention {
    linear_q: Linear,
    linear_k: Linear,
    linear_v: Linear,
    linear_pos: Linear,
    linear_out: Linear,
    pos_bias_u: Tensor,
    pos_bias_v: Tensor,
    heads: usize,
    head_dim: usize,
    scale: f64,
}

impl RelAttention {
    fn load(vb: &VarBuilder, config: &ParakeetConfig) -> Result<Self, TranscribeError> {
        let d = config.d_model;
        let attn = vb.pp("self_attn");
        let scale_base = if config.xscaling {
            config.d_model
        } else {
            config.head_dim()
        };
        Ok(Self {
            linear_q: linear_from(&attn.pp("linear_q"), d, d)?,
            linear_k: linear_from(&attn.pp("linear_k"), d, d)?,
            linear_v: linear_from(&attn.pp("linear_v"), d, d)?,
            linear_pos: linear_from(&attn.pp("linear_pos"), d, d)?,
            linear_out: linear_from(&attn.pp("linear_out"), d, d)?,
            pos_bias_u: attn
                .get((config.n_heads, config.head_dim()), "pos_bias_u")
                .map_err(weight_err)?,
            pos_bias_v: attn
                .get((config.n_heads, config.head_dim()), "pos_bias_v")
                .map_err(weight_err)?,
            heads: config.n_heads,
            head_dim: config.head_dim(),
            scale: (scale_base as f64).sqrt().max(1.0),
        })
    }

    fn forward(&self, x: &Tensor, pos_emb: &Tensor) -> Result<Tensor, TranscribeError> {
        let dims = x.dims();
        let (batch, frames) = (dims[0], dims[1]);
        let split_heads = |t: &Tensor| -> Result<Tensor, TranscribeError> {
            let reshaped = t
                .reshape((batch, frames, self.heads, self.head_dim))
                .map_err(run_err)?;
            reshaped.transpose(1, 2).map_err(run_err)
        };
        let q = split_heads(&self.linear_q.forward(x).map_err(run_err)?)?;
        let k = split_heads(&self.linear_k.forward(x).map_err(run_err)?)?;
        let v = split_heads(&self.linear_v.forward(x).map_err(run_err)?)?;
        let pos = self.linear_pos.forward(pos_emb).map_err(run_err)?;
        let pos_dims = pos.dims();
        let pos = pos
            .reshape((1, pos_dims[1], self.heads, self.head_dim))
            .map_err(run_err)?
            .transpose(1, 2)
            .map_err(run_err)?;
        let scaled = (q / self.scale).map_err(run_err)?;
        let bias_shape = (1, self.heads, 1, self.head_dim);
        let bias_u = self.pos_bias_u.reshape(bias_shape).map_err(run_err)?;
        let bias_v = self.pos_bias_v.reshape(bias_shape).map_err(run_err)?;
        let with_u = scaled.broadcast_add(&bias_u).map_err(run_err)?;
        let with_v = scaled.broadcast_add(&bias_v).map_err(run_err)?;
        let content = with_u
            .broadcast_matmul(&k.transpose(2, 3).map_err(run_err)?)
            .map_err(run_err)?;
        let positional = with_v
            .broadcast_matmul(&pos.transpose(2, 3).map_err(run_err)?)
            .map_err(run_err)?;
        let positional = rel_shift(&positional)?;
        let scores = content.broadcast_add(&positional).map_err(run_err)?;
        let weights = candle_nn::ops::softmax(&scores, 3).map_err(run_err)?;
        let context = weights.broadcast_matmul(&v).map_err(run_err)?;
        let merged = context
            .transpose(1, 2)
            .map_err(run_err)?
            .reshape((batch, frames, self.heads * self.head_dim))
            .map_err(run_err)?;
        self.linear_out.forward(&merged).map_err(run_err)
    }
}

/// The conformer convolution module: pointwise expansion, GLU,
/// depthwise convolution, batch norm (inference statistics), SiLU and
/// the output pointwise convolution. All convolutions are bias-free.
#[derive(Debug)]
struct ConvModule {
    pointwise1: Conv1d,
    depthwise: Conv1d,
    pointwise2: Conv1d,
    bn_weight: Tensor,
    bn_bias: Tensor,
    bn_mean: Tensor,
    bn_var: Tensor,
    hidden: usize,
}

impl ConvModule {
    fn load(vb: &VarBuilder, config: &ParakeetConfig) -> Result<Self, TranscribeError> {
        let hidden = config.d_model;
        let kernel = config.conv_kernel_size;
        let conv = vb.pp("conv");
        // MLX stores Conv1d weights channels-last ([out, k, in]); permute
        // to candle's [out, in, k] layout (t0) and materialize.
        let pw1 = conv
            .pp("pointwise_conv1")
            .get((2 * hidden, 1, hidden), "weight")
            .map_err(weight_err)?
            .permute((0, 2, 1))
            .map_err(weight_err)?
            .contiguous()
            .map_err(weight_err)?;
        let depthwise_weight = conv
            .pp("depthwise_conv")
            .get((hidden, kernel, 1), "weight")
            .map_err(weight_err)?
            .permute((0, 2, 1))
            .map_err(weight_err)?
            .contiguous()
            .map_err(weight_err)?;
        let pw2 = conv
            .pp("pointwise_conv2")
            .get((hidden, 1, hidden), "weight")
            .map_err(weight_err)?
            .permute((0, 2, 1))
            .map_err(weight_err)?
            .contiguous()
            .map_err(weight_err)?;
        let bn = conv.pp("batch_norm");
        Ok(Self {
            pointwise1: Conv1d::new(
                pw1,
                None,
                Conv1dConfig {
                    padding: 0,
                    stride: 1,
                    dilation: 1,
                    groups: 1,
                    cudnn_fwd_algo: None,
                },
            ),
            depthwise: Conv1d::new(
                depthwise_weight,
                None,
                Conv1dConfig {
                    padding: (kernel - 1) / 2,
                    stride: 1,
                    dilation: 1,
                    groups: hidden,
                    cudnn_fwd_algo: None,
                },
            ),
            pointwise2: Conv1d::new(
                pw2,
                None,
                Conv1dConfig {
                    padding: 0,
                    stride: 1,
                    dilation: 1,
                    groups: 1,
                    cudnn_fwd_algo: None,
                },
            ),
            bn_weight: bn.get(hidden, "weight").map_err(weight_err)?,
            bn_bias: bn.get(hidden, "bias").map_err(weight_err)?,
            bn_mean: bn.get(hidden, "running_mean").map_err(weight_err)?,
            bn_var: bn.get(hidden, "running_var").map_err(weight_err)?,
            hidden,
        })
    }

    fn forward(&self, x: &Tensor) -> Result<Tensor, TranscribeError> {
        // [B, T, D] -> [B, D, T]
        let mut h = x.transpose(1, 2).map_err(run_err)?;
        h = self.pointwise1.forward(&h).map_err(run_err)?;
        // GLU over the channel axis: first half gated by sigmoid of the second.
        let first = h.narrow(1, 0, self.hidden).map_err(run_err)?;
        let second = h.narrow(1, self.hidden, self.hidden).map_err(run_err)?;
        let gate = candle_nn::ops::sigmoid(&second).map_err(run_err)?;
        h = first.broadcast_mul(&gate).map_err(run_err)?;
        h = self.depthwise.forward(&h).map_err(run_err)?;
        // Batch norm over [B, D, T] with broadcast [1, D, 1] statistics.
        let shape3 = (1, self.hidden, 1);
        let mean = self.bn_mean.reshape(shape3).map_err(run_err)?;
        let var = self.bn_var.reshape(shape3).map_err(run_err)?;
        let denom = (var + BATCH_NORM_EPS)
            .map_err(run_err)?
            .sqrt()
            .map_err(run_err)?;
        let weight = self.bn_weight.reshape(shape3).map_err(run_err)?;
        let bias = self.bn_bias.reshape(shape3).map_err(run_err)?;
        h = h
            .broadcast_sub(&mean)
            .map_err(run_err)?
            .broadcast_div(&denom)
            .map_err(run_err)?
            .broadcast_mul(&weight)
            .map_err(run_err)?
            .broadcast_add(&bias)
            .map_err(run_err)?;
        h = h.silu().map_err(run_err)?;
        h = self.pointwise2.forward(&h).map_err(run_err)?;
        h.transpose(1, 2).map_err(run_err)
    }
}

/// One FastConformer encoder layer: half-step macaron feed-forward,
/// relative self-attention, convolution module, half-step macaron
/// feed-forward, and the final layer norm (pre-norm residuals).
#[derive(Debug)]
struct FastConformerBlock {
    norm_ff1: LayerNorm,
    ff1: FeedForward,
    norm_attn: LayerNorm,
    attn: RelAttention,
    norm_conv: LayerNorm,
    conv: ConvModule,
    norm_ff2: LayerNorm,
    ff2: FeedForward,
    norm_out: LayerNorm,
}

impl FastConformerBlock {
    fn load(vb: &VarBuilder, config: &ParakeetConfig) -> Result<Self, TranscribeError> {
        let d = config.d_model;
        Ok(Self {
            norm_ff1: layer_norm_from(&vb.pp("norm_feed_forward1"), d)?,
            ff1: FeedForward::load(&vb.pp("feed_forward1"), config)?,
            norm_attn: layer_norm_from(&vb.pp("norm_self_att"), d)?,
            attn: RelAttention::load(vb, config)?,
            norm_conv: layer_norm_from(&vb.pp("norm_conv"), d)?,
            conv: ConvModule::load(vb, config)?,
            norm_ff2: layer_norm_from(&vb.pp("norm_feed_forward2"), d)?,
            ff2: FeedForward::load(&vb.pp("feed_forward2"), config)?,
            norm_out: layer_norm_from(&vb.pp("norm_out"), d)?,
        })
    }

    fn forward(&self, x: &Tensor, pos_emb: &Tensor) -> Result<Tensor, TranscribeError> {
        let normed = self.norm_ff1.forward(x).map_err(run_err)?;
        let ff = self.ff1.forward(&normed)?;
        let halved = (ff * 0.5).map_err(run_err)?;
        let mut h = x.broadcast_add(&halved).map_err(run_err)?;

        let normed = self.norm_attn.forward(&h).map_err(run_err)?;
        let attended = self.attn.forward(&normed, pos_emb)?;
        h = h.broadcast_add(&attended).map_err(run_err)?;

        let normed = self.norm_conv.forward(&h).map_err(run_err)?;
        let convolved = self.conv.forward(&normed)?;
        h = h.broadcast_add(&convolved).map_err(run_err)?;

        let normed = self.norm_ff2.forward(&h).map_err(run_err)?;
        let ff = self.ff2.forward(&normed)?;
        let halved = (ff * 0.5).map_err(run_err)?;
        h = h.broadcast_add(&halved).map_err(run_err)?;

        self.norm_out.forward(&h).map_err(run_err)
    }
}

/// Builds a subsampling `Conv2d` from an MLX channels-last weight
/// `[out, kH, kW, in]` permuted to candle's `[out, in, kH, kW]`.
fn subsampling_conv(
    vb: &VarBuilder,
    out_channels: usize,
    in_per_group: usize,
    kernel: usize,
    groups: usize,
) -> Result<Conv2d, TranscribeError> {
    let weight = vb
        .get((out_channels, kernel, kernel, in_per_group), "weight")
        .map_err(weight_err)?
        .permute((0, 3, 1, 2))
        .map_err(weight_err)?
        .contiguous()
        .map_err(weight_err)?;
    let bias = Some(vb.get(out_channels, "bias").map_err(weight_err)?);
    Ok(Conv2d::new(
        weight,
        bias,
        Conv2dConfig {
            padding: kernel / 2,
            // The 3x3 stages stride by 2; the 1x1 pointwise stages keep size.
            stride: if kernel == 1 { 1 } else { 2 },
            dilation: 1,
            groups,
            cudnn_fwd_algo: None,
        },
    ))
}

/// The 3-stage depthwise-separable mel subsampler (stride 2 each,
/// ReLU activations, as published): `conv.0`, then depthwise
/// `conv.2` + pointwise `conv.3`, then depthwise `conv.5` +
/// pointwise `conv.6`, then the linear projection to `d_model`.
#[derive(Debug)]
struct DwStridingSubsampling {
    conv0: Conv2d,
    conv2: Conv2d,
    conv3: Conv2d,
    conv5: Conv2d,
    conv6: Conv2d,
    out: Linear,
    subsampling_channels: usize,
    freq_out: usize,
}

impl DwStridingSubsampling {
    fn load(vb: &VarBuilder, config: &ParakeetConfig) -> Result<Self, TranscribeError> {
        let sub = config.subsampling_conv_channels;
        let pre = vb.pp("conv");
        Ok(Self {
            conv0: subsampling_conv(&pre.pp("0"), sub, 1, 3, 1)?,
            conv2: subsampling_conv(&pre.pp("2"), sub, 1, 3, sub)?,
            conv3: subsampling_conv(&pre.pp("3"), sub, sub, 1, 1)?,
            conv5: subsampling_conv(&pre.pp("5"), sub, 1, 3, sub)?,
            conv6: subsampling_conv(&pre.pp("6"), sub, sub, 1, 1)?,
            out: Linear::new(
                vb.pp("out")
                    .get((config.d_model, config.pre_encode_in_features()), "weight")
                    .map_err(weight_err)?,
                Some(
                    vb.pp("out")
                        .get(config.d_model, "bias")
                        .map_err(weight_err)?,
                ),
            ),
            subsampling_channels: sub,
            freq_out: config.subsampled_freq(),
        })
    }

    /// `[B, n_mels, T]` mel -> `[B, T_enc, d_model]` with `T_enc` the
    /// input time length after three `ceil(len / 2)` stages.
    fn forward(&self, mel: &Tensor) -> Result<Tensor, TranscribeError> {
        // Treat time as the first spatial axis, as NeMo subsampling does:
        // [B, F, T] -> [B, 1, T, F].
        let x = mel
            .transpose(1, 2)
            .map_err(run_err)?
            .unsqueeze(1)
            .map_err(run_err)?;
        let x = self
            .conv0
            .forward(&x)
            .map_err(run_err)?
            .relu()
            .map_err(run_err)?;
        let x = self.conv2.forward(&x).map_err(run_err)?;
        let x = self
            .conv3
            .forward(&x)
            .map_err(run_err)?
            .relu()
            .map_err(run_err)?;
        let x = self.conv5.forward(&x).map_err(run_err)?;
        let x = self
            .conv6
            .forward(&x)
            .map_err(run_err)?
            .relu()
            .map_err(run_err)?;
        // [B, C, T, F] -> [B, T, C * F] (channel-major frequency).
        let x = x.permute((0, 2, 1, 3)).map_err(run_err)?;
        let dims = x.dims();
        let (batch, frames) = (dims[0], dims[1]);
        let width = self.subsampling_channels.saturating_mul(self.freq_out);
        if dims[2].saturating_mul(dims[3]) != width {
            return Err(model_err(
                "The subsampled mel width does not match the Parakeet config.".to_owned(),
            ));
        }
        let flat = x.reshape((batch, frames, width)).map_err(run_err)?;
        self.out.forward(&flat).map_err(run_err)
    }
}

/// A loaded Parakeet FastConformer encoder. The TDT decoder follows in
/// the next step; this type maps `[1, n_mels, T_mel]` mel frames to
/// `[1, T_enc, d_model]` encoder states (80 ms frames for the
/// published model, by default).
#[derive(Debug)]
pub struct FastConformerEncoder {
    config: ParakeetConfig,
    pre_encode: DwStridingSubsampling,
    layers: Vec<FastConformerBlock>,
    device: Device,
}

impl FastConformerEncoder {
    /// Loads `model_dir` (`config.json` plus `model.safetensors`, or a
    /// sharded `model.safetensors.index.json` set) with safe loading.
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the files are missing, damaged, or
    /// do not match the config.
    pub fn load(model_dir: &Path, use_metal: bool) -> Result<Self, TranscribeError> {
        let dir = model_dir.to_path_buf();
        let loaded =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| load_inner(&dir, use_metal)));
        match loaded {
            Ok(result) => result,
            Err(_) => Err(model_err(
                "The Parakeet model files could not be read.".to_owned(),
            )),
        }
    }

    /// Builds the encoder from already-loaded tensors (the root
    /// `VarBuilder` of the safetensors file; the `encoder.` prefix is
    /// applied here).
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the config is invalid or the tensors
    /// are missing or do not match it.
    pub fn new(
        vb: &VarBuilder,
        config: &ParakeetConfig,
        device: Device,
    ) -> Result<Self, TranscribeError> {
        config.validate()?;
        let encoder = vb.pp("encoder");
        let mut layers: Vec<FastConformerBlock> = Vec::with_capacity(config.n_layers);
        for i in 0..config.n_layers {
            layers.push(FastConformerBlock::load(
                &encoder.pp(format!("layers.{i}")),
                config,
            )?);
        }
        Ok(Self {
            config: config.clone(),
            pre_encode: DwStridingSubsampling::load(&encoder.pp("pre_encode"), config)?,
            layers,
            device,
        })
    }

    /// The config this encoder was built from.
    #[must_use]
    pub fn config(&self) -> &ParakeetConfig {
        &self.config
    }

    /// The device the encoder tensors live on.
    #[must_use]
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// Encodes `[batch, n_mels, T_mel]` mel frames to
    /// `[batch, T_enc, d_model]` encoder states, where `T_enc` is
    /// `T_mel` after three `ceil(len / 2)` subsampling stages (80 ms
    /// frames for the published model). Inputs shorter than 8 mel
    /// frames are zero-padded so subsampling always has a frame to
    /// carry. `cancel` is checked on entry and before every
    /// FastConformer block.
    ///
    /// # Errors
    /// [`TranscribeError::Cancelled`] when `cancel` is set;
    /// [`TranscribeError::Run`] when the mel shape is wrong, the chunk
    /// is too long for one pass, or the encode itself fails.
    pub fn forward(&self, mel: &Tensor, cancel: &AtomicBool) -> Result<Tensor, TranscribeError> {
        check_cancel(cancel)?;
        let dims = mel.dims();
        if dims.len() != 3 || dims[0] == 0 || dims[1] != self.config.n_mels {
            return Err(TranscribeError::Run(
                "The Parakeet encoder needs mel frames shaped [batch, n_mels, frames].".to_owned(),
            ));
        }
        let (batch, frames_in) = (dims[0], dims[2]);
        self.check_mel_size(frames_in)?;
        let mel = if mel.dtype() == DType::F32 && mel.device().same_device(&self.device) {
            mel.clone()
        } else {
            mel.to_dtype(DType::F32)
                .map_err(run_err)?
                .to_device(&self.device)
                .map_err(run_err)?
        };
        let mel = if frames_in < MIN_MEL_FRAMES {
            let pad = Tensor::zeros(
                (batch, self.config.n_mels, MIN_MEL_FRAMES - frames_in),
                DType::F32,
                &self.device,
            )
            .map_err(run_err)?;
            Tensor::cat(&[&mel, &pad], 2).map_err(run_err)?
        } else {
            mel
        };
        check_cancel(cancel)?;
        let mut x = self.pre_encode.forward(&mel)?;
        let frames_enc = x.dims().get(1).copied().unwrap_or(0);
        if frames_enc == 0 {
            return Err(TranscribeError::Run(
                "The Parakeet encoder produced no frames.".to_owned(),
            ));
        }
        let pos_emb = rel_pos_emb(frames_enc, self.config.d_model, &self.device)?;
        for layer in &self.layers {
            check_cancel(cancel)?;
            x = layer.forward(&x, &pos_emb)?;
        }
        check_cancel(cancel)?;
        sanitize_output(x, batch, frames_enc, self.config.d_model)
    }

    /// Encodes 16 kHz mono samples: builds the NeMo-style 128-mel
    /// spectrogram with [`crate::mel::log_mel_nemo`] (10 ms frames),
    /// then runs [`Self::forward`]. The pipeline chunks audio before
    /// encoding; oversized inputs are rejected by the size check in
    /// `forward` instead of allocating without bound.
    ///
    /// # Errors
    /// Same as [`Self::forward`].
    pub fn encode(
        &self,
        samples_16k: &[f32],
        cancel: &AtomicBool,
    ) -> Result<Tensor, TranscribeError> {
        check_cancel(cancel)?;
        let mel = crate::mel::log_mel_nemo(samples_16k, self.config.n_mels);
        if mel.len() != self.config.n_mels || mel.iter().any(|row| row.is_empty()) {
            return Err(TranscribeError::Run(
                "Couldn't build the Parakeet audio features.".to_owned(),
            ));
        }
        let frames = mel.first().map_or(0, Vec::len);
        let mut flat: Vec<f32> = Vec::with_capacity(self.config.n_mels.saturating_mul(frames));
        for row in &mel {
            flat.extend(row.iter().take(frames).copied());
        }
        let mel_tensor = Tensor::from_vec(flat, (1, self.config.n_mels, frames), &self.device)
            .map_err(run_err)?;
        self.forward(&mel_tensor, cancel)
    }

    /// Bounds the encoder workspaces for `frames` mel frames before
    /// running, so hostile tensor sizes cannot allocate without bound.
    fn check_mel_size(&self, frames: usize) -> Result<(), TranscribeError> {
        let too_long = || {
            TranscribeError::Run("The audio chunk is too long to encode in one pass.".to_owned())
        };
        let mut enc_frames = frames.max(MIN_MEL_FRAMES);
        let mut freq = self.config.n_mels;
        for _ in 0..3 {
            freq = freq.div_ceil(2);
            enc_frames = enc_frames.div_ceil(2);
            // Bound both the stage output and the unfolded 3x3 convolution
            // input. Later pointwise convolutions have the output's size.
            if frames.saturating_mul(self.config.n_mels).saturating_mul(9) > 96_000_000
                || enc_frames
                    .saturating_mul(self.config.subsampling_conv_channels)
                    .saturating_mul(freq)
                    > 64_000_000
            {
                return Err(too_long());
            }
        }
        if enc_frames
            .saturating_mul(enc_frames)
            .saturating_mul(self.config.n_heads)
            > 120_000_000
            || enc_frames.saturating_mul(self.config.d_model) > 32_000_000
            || enc_frames.saturating_mul(self.config.ff_dim()) > 64_000_000
        {
            return Err(too_long());
        }
        Ok(())
    }
}

/// Replaces any non-finite output value with 0 so hostile audio can
/// never emit NaNs downstream.
fn sanitize_output(
    tensor: Tensor,
    batch: usize,
    frames: usize,
    width: usize,
) -> Result<Tensor, TranscribeError> {
    let dims = tensor.dims();
    if dims != [batch, frames, width] {
        return Err(model_err(
            "The Parakeet encoder output does not match the config.".to_owned(),
        ));
    }
    if tensor.dtype() != DType::F32 {
        let converted = tensor.to_dtype(DType::F32).map_err(run_err)?;
        return sanitize_output(converted, batch, frames, width);
    }
    let count = batch.saturating_mul(frames).saturating_mul(width);
    let mut values = tensor
        .reshape((count,))
        .map_err(run_err)?
        .to_vec1::<f32>()
        .map_err(run_err)?;
    let mut dirty = false;
    for value in &mut values {
        if !value.is_finite() {
            *value = 0.0;
            dirty = true;
        }
    }
    if !dirty {
        return Ok(tensor);
    }
    Tensor::from_vec(values, (batch, frames, width), tensor.device()).map_err(run_err)
}

fn load_inner(model_dir: &Path, use_metal: bool) -> Result<FastConformerEncoder, TranscribeError> {
    let config_text =
        String::from_utf8(read_model_json(model_dir, "config.json", MAX_CONFIG_BYTES)?)
            .map_err(weight_err)?;
    let config = ParakeetConfig::parse(&config_text)?;
    let device = select_device(use_metal);
    let vb = load_sharded_or_single(model_dir, DType::F32, &device)?;
    FastConformerEncoder::new(&vb, &config, device)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;

    use candle_core::{Device, Tensor};
    use safetensors::tensor::{Dtype, TensorView};

    use super::{FastConformerEncoder, rel_shift};
    use crate::TranscribeError;
    use crate::parakeet::config::ParakeetConfig;

    /// Tiny synthetic dimensions: `n_mels = 16`, `sub_ch = 8`,
    /// `d_model = 16`, 2 layers, 2 heads, depthwise kernel 5.
    const N_MELS: usize = 16;
    const SUB: usize = 8;
    const D: usize = 16;
    const HEADS: usize = 2;
    const KERNEL: usize = 5;
    const LAYERS: usize = 2;
    const FF: usize = 64;

    struct Lcg(u64);

    impl Lcg {
        fn next_f32(&mut self, scale: f32) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695000888963407);
            let unit = ((self.0 >> 33) as u32) as f32 / u32::MAX as f32;
            (unit * 2.0 - 1.0) * scale
        }

        fn vec(&mut self, n: usize, scale: f32) -> Vec<f32> {
            (0..n).map(|_| self.next_f32(scale)).collect()
        }
    }

    fn tiny_config_json() -> serde_json::Value {
        serde_json::json!({
            "sample_rate": 16000,
            "n_mels": N_MELS,
            "n_fft": 512,
            "win_length": 400,
            "hop_length": 160,
            "preemph": 0.97,
            "d_model": D,
            "n_layers": LAYERS,
            "n_heads": HEADS,
            "ff_expansion_factor": 4,
            "conv_kernel_size": KERNEL,
            "subsampling_factor": 8,
            "subsampling_conv_channels": SUB,
            "xscaling": false,
            "pred_hidden": 32,
            "pred_layers": 2,
            "joint_hidden": 32,
            "vocab_size": 64,
            "durations": [0, 1, 2, 3, 4],
        })
    }

    fn parakeet_temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cc-parakeet-t4a-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    /// Writes tiny synthetic FastConformer safetensors in the exact MLX
    /// tensor naming/layout verified in t0 (channels-last convolution
    /// weights), plus the tiny config. `omit` skips one tensor name.
    fn write_synthetic_parakeet(dir: &std::path::Path, omit: Option<&str>) {
        std::fs::create_dir_all(dir).expect("dir");
        std::fs::write(
            dir.join("config.json"),
            serde_json::to_string(&tiny_config_json()).expect("config json"),
        )
        .expect("write config");

        let mut rng = Lcg(0x2545_F491_4F6C_DD1D);
        let mut tensors: Vec<(String, Vec<usize>, Vec<u8>)> = Vec::new();
        let put = |tensors: &mut Vec<(String, Vec<usize>, Vec<u8>)>,
                   name: &str,
                   shape: Vec<usize>,
                   data: Vec<f32>| {
            if omit != Some(name) {
                let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
                tensors.push((name.to_owned(), shape, bytes));
            }
        };
        let rand = |rng: &mut Lcg, shape: Vec<usize>| {
            let n: usize = shape.iter().product();
            let values = rng.vec(n, 0.08);
            (shape, values)
        };

        // Subsampling (MLX OHWI layout: [out, kH, kW, in]).
        for (suffix, shape) in [
            ("0", vec![SUB, 3, 3, 1]),
            ("2", vec![SUB, 3, 3, 1]),
            ("3", vec![SUB, 1, 1, SUB]),
            ("5", vec![SUB, 3, 3, 1]),
            ("6", vec![SUB, 1, 1, SUB]),
        ] {
            let (s, v) = rand(&mut rng, shape);
            put(
                &mut tensors,
                &format!("encoder.pre_encode.conv.{suffix}.weight"),
                s,
                v,
            );
            put(
                &mut tensors,
                &format!("encoder.pre_encode.conv.{suffix}.bias"),
                vec![SUB],
                rng.vec(SUB, 0.01),
            );
        }
        let freq_out = 2usize; // 16 -> 8 -> 4 -> 2
        let (s, v) = rand(&mut rng, vec![D, SUB * freq_out]);
        put(&mut tensors, "encoder.pre_encode.out.weight", s, v);
        put(
            &mut tensors,
            "encoder.pre_encode.out.bias",
            vec![D],
            rng.vec(D, 0.01),
        );

        for i in 0..LAYERS {
            let base = format!("encoder.layers.{i}");
            for norm in [
                "norm_feed_forward1",
                "norm_self_att",
                "norm_conv",
                "norm_feed_forward2",
                "norm_out",
            ] {
                put(
                    &mut tensors,
                    &format!("{base}.{norm}.weight"),
                    vec![D],
                    vec![1.0f32; D],
                );
                put(
                    &mut tensors,
                    &format!("{base}.{norm}.bias"),
                    vec![D],
                    vec![0.0f32; D],
                );
            }
            for ff in ["feed_forward1", "feed_forward2"] {
                let (s, v) = rand(&mut rng, vec![FF, D]);
                put(&mut tensors, &format!("{base}.{ff}.linear1.weight"), s, v);
                let (s, v) = rand(&mut rng, vec![D, FF]);
                put(&mut tensors, &format!("{base}.{ff}.linear2.weight"), s, v);
            }
            for proj in [
                "linear_q",
                "linear_k",
                "linear_v",
                "linear_pos",
                "linear_out",
            ] {
                let (s, v) = rand(&mut rng, vec![D, D]);
                put(
                    &mut tensors,
                    &format!("{base}.self_attn.{proj}.weight"),
                    s,
                    v,
                );
            }
            for bias in ["pos_bias_u", "pos_bias_v"] {
                let (s, v) = rand(&mut rng, vec![HEADS, D / HEADS]);
                put(&mut tensors, &format!("{base}.self_attn.{bias}"), s, v);
            }
            // Conformer convolution (MLX OKI layout: [out, k, in]).
            let (s, v) = rand(&mut rng, vec![2 * D, 1, D]);
            put(
                &mut tensors,
                &format!("{base}.conv.pointwise_conv1.weight"),
                s,
                v,
            );
            let (s, v) = rand(&mut rng, vec![D, KERNEL, 1]);
            put(
                &mut tensors,
                &format!("{base}.conv.depthwise_conv.weight"),
                s,
                v,
            );
            let (s, v) = rand(&mut rng, vec![D, 1, D]);
            put(
                &mut tensors,
                &format!("{base}.conv.pointwise_conv2.weight"),
                s,
                v,
            );
            put(
                &mut tensors,
                &format!("{base}.conv.batch_norm.weight"),
                vec![D],
                vec![1.0f32; D],
            );
            put(
                &mut tensors,
                &format!("{base}.conv.batch_norm.bias"),
                vec![D],
                vec![0.0f32; D],
            );
            put(
                &mut tensors,
                &format!("{base}.conv.batch_norm.running_mean"),
                vec![D],
                vec![0.0f32; D],
            );
            put(
                &mut tensors,
                &format!("{base}.conv.batch_norm.running_var"),
                vec![D],
                vec![1.0f32; D],
            );
        }

        let views: Vec<(String, TensorView<'_>)> = tensors
            .iter()
            .map(|(name, shape, bytes)| {
                (
                    name.clone(),
                    TensorView::new(Dtype::F32, shape.clone(), bytes).expect("tensor view"),
                )
            })
            .collect();
        let encoded = safetensors::serialize(views, None).expect("serialize safetensors");
        std::fs::write(dir.join("model.safetensors"), encoded).expect("write weights");
    }

    fn mel_tensor(frames: usize, silent: bool) -> Tensor {
        let mut values = Vec::with_capacity(N_MELS * frames);
        for f in 0..N_MELS {
            for t in 0..frames {
                values.push(if silent {
                    0.0
                } else {
                    ((f * 31 + t * 7) % 13) as f32 * 0.05 - 0.3 + (t as f32 * 0.1).sin() * 0.2
                });
            }
        }
        Tensor::from_vec(values, (1, N_MELS, frames), &Device::Cpu).expect("mel tensor")
    }

    fn load_tiny(name: &str) -> (PathBuf, FastConformerEncoder) {
        let dir = parakeet_temp_dir(name);
        write_synthetic_parakeet(&dir, None);
        let encoder = FastConformerEncoder::load(&dir, false)
            .unwrap_or_else(|e| panic!("{name} should load: {e}"));
        assert_eq!(
            encoder.config(),
            &ParakeetConfig::parse(&tiny_config_json().to_string()).expect("config")
        );
        (dir, encoder)
    }

    #[test]
    fn m101_t4a_fastconformer_encoder_shape_and_finiteness() {
        let (dir, encoder) = load_tiny("shape");
        let no_cancel = AtomicBool::new(false);

        // 80 mel frames (800 ms) -> 10 encoder frames: exact 8x reduction.
        let out = encoder
            .forward(&mel_tensor(80, false), &no_cancel)
            .expect("80 frames");
        assert_eq!(out.dims(), [1, 10, D]);
        let values = out
            .reshape((10 * D,))
            .expect("flat")
            .to_vec1::<f32>()
            .expect("values");
        assert!(
            values.iter().all(|v| v.is_finite()),
            "outputs must be finite"
        );
        assert!(
            values.iter().any(|v| v.abs() > 1e-6),
            "outputs must not be vacuous"
        );

        // Very short input: 10 mel frames -> 2 encoder frames.
        let short = encoder
            .forward(&mel_tensor(10, false), &no_cancel)
            .expect("10 frames");
        assert_eq!(short.dims(), [1, 2, D]);
        let short_values = short
            .reshape((2 * D,))
            .expect("flat")
            .to_vec1::<f32>()
            .expect("values");
        assert!(short_values.iter().all(|v| v.is_finite()));

        // Single frame and all-zero silence stay finite.
        let one = encoder
            .forward(&mel_tensor(1, false), &no_cancel)
            .expect("1 frame");
        assert_eq!(one.dims(), [1, 1, D]);
        let silence = encoder
            .forward(&mel_tensor(80, true), &no_cancel)
            .expect("silence");
        assert_eq!(silence.dims(), [1, 10, D]);
        let silence_values = silence
            .reshape((10 * D,))
            .expect("flat")
            .to_vec1::<f32>()
            .expect("values");
        assert!(silence_values.iter().all(|v| v.is_finite()));

        // The samples path agrees in shape (handler exists for t4b).
        let samples: Vec<f32> = (0..16_000).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        let encoded = encoder
            .encode(&samples, &no_cancel)
            .expect("encode samples");
        assert_eq!(encoded.dims()[0], 1);
        assert_eq!(encoded.dims()[2], D);
        assert!(encoded.dims()[1] >= 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m101_t4a_fastconformer_rel_shift_and_cancel() {
        // rel_shift maps entry (i, j) to the score at distance i - j:
        // A[i][k] = i * 10 + k, so Y[i][j] = A[i][2 - i + j].
        let a: Vec<f32> = (0..3)
            .flat_map(|i| (0..5).map(move |k| (i * 10 + k) as f32))
            .collect();
        let a = Tensor::from_vec(a, (1, 1, 3, 5), &Device::Cpu).expect("scores");
        let shifted = rel_shift(&a).expect("rel_shift");
        assert_eq!(shifted.dims(), [1, 1, 3, 3]);
        assert_eq!(
            shifted
                .reshape((9,))
                .expect("flat")
                .to_vec1::<f32>()
                .expect("shifted values"),
            vec![2.0, 3.0, 4.0, 11.0, 12.0, 13.0, 20.0, 21.0, 22.0]
        );

        let (dir, encoder) = load_tiny("relshift-cancel");
        let mel = mel_tensor(40, false);
        let first = encoder
            .forward(&mel, &AtomicBool::new(false))
            .expect("first run");
        let second = encoder
            .forward(&mel, &AtomicBool::new(false))
            .expect("second run");
        assert_eq!(
            first.to_vec3::<f32>().expect("first values"),
            second.to_vec3::<f32>().expect("second values"),
            "relative attention must be deterministic"
        );

        // Cancel set on entry aborts before any block completes.
        let cancelled = encoder.forward(&mel, &AtomicBool::new(true));
        assert!(matches!(cancelled, Err(TranscribeError::Cancelled)));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m101_t4a_parakeet_encoder_damaged_weights_return_model_error() {
        // Missing weight file.
        let missing_dir = parakeet_temp_dir("missing-weights");
        std::fs::write(
            missing_dir.join("config.json"),
            serde_json::to_string(&tiny_config_json()).expect("config"),
        )
        .expect("write config");
        assert!(matches!(
            FastConformerEncoder::load(&missing_dir, false),
            Err(TranscribeError::Model(_))
        ));
        let _ = std::fs::remove_dir_all(&missing_dir);

        // Truncated weight file.
        let trunc_dir = parakeet_temp_dir("truncated");
        write_synthetic_parakeet(&trunc_dir, None);
        let weights_path = trunc_dir.join("model.safetensors");
        let bytes = std::fs::read(&weights_path).expect("read weights");
        std::fs::write(&weights_path, &bytes[..bytes.len() / 2]).expect("truncate weights");
        assert!(matches!(
            FastConformerEncoder::load(&trunc_dir, false),
            Err(TranscribeError::Model(_))
        ));
        let _ = std::fs::remove_dir_all(&trunc_dir);

        // One tensor missing from an otherwise intact file.
        let omit_dir = parakeet_temp_dir("missing-tensor");
        write_synthetic_parakeet(
            &omit_dir,
            Some("encoder.layers.1.conv.depthwise_conv.weight"),
        );
        assert!(matches!(
            FastConformerEncoder::load(&omit_dir, false),
            Err(TranscribeError::Model(_))
        ));
        let _ = std::fs::remove_dir_all(&omit_dir);

        // Missing config entirely.
        let no_config_dir = parakeet_temp_dir("no-config");
        assert!(matches!(
            FastConformerEncoder::load(&no_config_dir, false),
            Err(TranscribeError::Model(_))
        ));
        let _ = std::fs::remove_dir_all(&no_config_dir);
    }
}
