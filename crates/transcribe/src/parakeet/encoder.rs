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
//! [`crate::safetensors_safe::load_registered_weights_with_options`] inside a
//! `catch_unwind`, converted to the compute dtype (F16 on Metal, F32
//! on the CPU; step s8), and every failure becomes
//! [`TranscribeError::Model`].

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{DType, Device, Tensor};
use candle_nn::{
    Conv1d, Conv1dConfig, Conv2d, Conv2dConfig, LayerNorm, Linear, Module, VarBuilder,
};

use crate::TranscribeError;
use crate::device::{MetalLayout, strict_device};
use crate::fast_ops::{FastDepthwiseConv1d, FastDepthwiseConv2dS2K3, fold_batch_norm};
use crate::qlinear::{QLinear, QuantizedWeights};
use crate::safetensors_safe::{
    load_registered_weights_with_options, options_for_model, read_model_json,
};

use super::config::{MAX_CONFIG_BYTES, ParakeetConfig};

/// LayerNorm epsilon of the FastConformer stack (NeMo default).
const LAYER_NORM_EPS: f64 = 1e-5;
/// Batch-norm epsilon of the conformer convolution module.
const BATCH_NORM_EPS: f64 = 1e-5;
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

/// A bias-free linear stored as `{vb}.weight`, dense or Q8_0.
fn linear_from(
    vb: &VarBuilder,
    quantized: &QuantizedWeights,
    in_dim: usize,
    out_dim: usize,
) -> Result<QLinear, TranscribeError> {
    QLinear::load(vb, quantized, in_dim, out_dim, false).map_err(weight_err)
}

/// A macaron feed-forward block: `linear2(silu(linear1(x)))`, bias-free.
#[derive(Debug)]
struct FeedForward {
    linear1: QLinear,
    linear2: QLinear,
}

impl FeedForward {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &ParakeetConfig,
    ) -> Result<Self, TranscribeError> {
        Ok(Self {
            linear1: linear_from(
                &vb.pp("linear1"),
                &quantized.pp("linear1"),
                config.d_model,
                config.ff_dim(),
            )?,
            linear2: linear_from(
                &vb.pp("linear2"),
                &quantized.pp("linear2"),
                config.ff_dim(),
                config.d_model,
            )?,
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
///
/// The per-pair frequencies are computed once (step s8) instead of
/// re-evaluating the exponential for every row and dimension; the
/// values are identical. The table is cast to the encoder compute
/// `dtype` so it matches the activations on Metal.
fn rel_pos_emb(
    frames: usize,
    d_model: usize,
    dtype: DType,
    device: &Device,
) -> Result<Tensor, TranscribeError> {
    if frames == 0 || d_model == 0 {
        return Err(run_err("no encoder frames for the positional table"));
    }
    let rows = 2 * frames - 1;
    let half = d_model.div_ceil(2);
    let inv_freq: Vec<f64> = (0..half)
        .map(|pair| (-2.0 * pair as f64 * (10_000f64.ln() / d_model as f64)).exp())
        .collect();
    let mut values = Vec::with_capacity(rows.saturating_mul(d_model));
    for k in 0..rows {
        let distance = (frames - 1) as f64 - k as f64;
        for (pair, &freq) in inv_freq.iter().enumerate() {
            let angle = distance * freq;
            values.push(angle.sin() as f32);
            if 2 * pair + 1 < d_model {
                values.push(angle.cos() as f32);
            }
        }
    }
    Tensor::from_vec(values, (1, rows, d_model), device)
        .map_err(run_err)?
        .to_dtype(dtype)
        .map_err(run_err)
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
        .contiguous_on_metal()
        .map_err(run_err)?
        .reshape((batch, heads, queries, wide))
        .map_err(run_err)?;
    restored.narrow(3, 0, queries).map_err(run_err)
}

/// Relative multi-head self-attention (Transformer-XL style, untied
/// `pos_bias_u` / `pos_bias_v`): scores are
/// `((q + u) . k^T + rel_shift((q + v) . p^T)) / sqrt(head_dim)`.
#[derive(Debug)]
struct RelAttention {
    linear_q: QLinear,
    linear_k: QLinear,
    linear_v: QLinear,
    linear_pos: QLinear,
    linear_out: QLinear,
    pos_bias_u: Tensor,
    pos_bias_v: Tensor,
    heads: usize,
    head_dim: usize,
    scale: f64,
}

impl RelAttention {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &ParakeetConfig,
    ) -> Result<Self, TranscribeError> {
        let d = config.d_model;
        let attn = vb.pp("self_attn");
        let qattn = quantized.pp("self_attn");
        Ok(Self {
            linear_q: linear_from(&attn.pp("linear_q"), &qattn.pp("linear_q"), d, d)?,
            linear_k: linear_from(&attn.pp("linear_k"), &qattn.pp("linear_k"), d, d)?,
            linear_v: linear_from(&attn.pp("linear_v"), &qattn.pp("linear_v"), d, d)?,
            linear_pos: linear_from(&attn.pp("linear_pos"), &qattn.pp("linear_pos"), d, d)?,
            linear_out: linear_from(&attn.pp("linear_out"), &qattn.pp("linear_out"), d, d)?,
            pos_bias_u: attn
                .get((config.n_heads, config.head_dim()), "pos_bias_u")
                .map_err(weight_err)?,
            pos_bias_v: attn
                .get((config.n_heads, config.head_dim()), "pos_bias_v")
                .map_err(weight_err)?,
            heads: config.n_heads,
            head_dim: config.head_dim(),
            scale: (config.head_dim() as f64).sqrt(),
        })
    }

    fn forward(&self, x: &Tensor, pos_emb: &Tensor) -> Result<Tensor, TranscribeError> {
        let dims = x.dims();
        let (batch, frames) = (dims[0], dims[1]);
        let split_heads = |t: &Tensor| -> Result<Tensor, TranscribeError> {
            t.reshape((batch, frames, self.heads, self.head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?
                .contiguous_on_metal()
                .map_err(run_err)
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
            .map_err(run_err)?
            .contiguous_on_metal()
            .map_err(run_err)?;
        let bias_shape = (1, self.heads, 1, self.head_dim);
        let bias_u = self.pos_bias_u.reshape(bias_shape).map_err(run_err)?;
        let bias_v = self.pos_bias_v.reshape(bias_shape).map_err(run_err)?;
        let with_u = q.broadcast_add(&bias_u).map_err(run_err)?;
        let with_v = q.broadcast_add(&bias_v).map_err(run_err)?;
        let k_t = k
            .transpose(2, 3)
            .map_err(run_err)?
            .contiguous_on_metal()
            .map_err(run_err)?;
        let pos_t = pos
            .transpose(2, 3)
            .map_err(run_err)?
            .contiguous_on_metal()
            .map_err(run_err)?;
        let content = with_u.broadcast_matmul(&k_t).map_err(run_err)?;
        let positional = with_v.broadcast_matmul(&pos_t).map_err(run_err)?;
        let positional = rel_shift(&positional)?;
        let scores =
            (content.broadcast_add(&positional).map_err(run_err)? / self.scale).map_err(run_err)?;
        let weights = candle_nn::ops::softmax(&scores, 3).map_err(run_err)?;
        let context = weights.broadcast_matmul(&v).map_err(run_err)?;
        let merged = context
            .transpose(1, 2)
            .map_err(run_err)?
            .contiguous_on_metal()
            .map_err(run_err)?
            .reshape((batch, frames, self.heads * self.head_dim))
            .map_err(run_err)?;
        self.linear_out.forward(&merged).map_err(run_err)
    }
}

/// The depthwise convolution inside the conformer convolution
/// module, with batch norm already folded into its weights (step
/// s8): the regular grouped `Conv1d` on the CPU, the vectorized
/// [`FastDepthwiseConv1d`] on Metal, where the grouped conv would
/// launch one kernel per channel. The vectorized form measured
/// slower on the CPU, so it stays Metal-only.
#[derive(Debug)]
enum DepthwiseConv1d {
    Candle(Conv1d),
    Fast(FastDepthwiseConv1d),
}

impl DepthwiseConv1d {
    fn forward(&self, x: &Tensor) -> Result<Tensor, TranscribeError> {
        match self {
            Self::Candle(conv) => conv.forward(x).map_err(run_err),
            Self::Fast(conv) => conv.forward(x).map_err(run_err),
        }
    }
}

/// Loads a bias-free kernel-1 pointwise conv (`[out, 1, in]` MLX
/// channels-last weight) as a plain `Linear` (step s8), which skips
/// the conv's im2col buffer and transposes.
fn pointwise_linear(
    vb: &VarBuilder,
    out_channels: usize,
    in_channels: usize,
) -> Result<Linear, TranscribeError> {
    let weight = vb
        .get((out_channels, 1, in_channels), "weight")
        .map_err(weight_err)?
        .squeeze(1)
        .map_err(weight_err)?
        .contiguous_on_metal()
        .map_err(weight_err)?;
    Ok(Linear::new(weight, None))
}

/// The conformer convolution module: pointwise expansion with a GLU,
/// depthwise convolution with folded batch norm, SiLU and the output
/// pointwise linear (step s8). The published convolutions are
/// bias-free; batch norm (inference statistics) is folded into the
/// depthwise conv at load time.
///
/// The pointwise stages run as `Linear` on the time-major tensor
/// (no initial transpose, no im2col); only the depthwise stage works
/// channel-major, as before.
#[derive(Debug)]
struct ConvModule {
    pointwise1: Linear,
    depthwise: DepthwiseConv1d,
    pointwise2: Linear,
    hidden: usize,
}

impl ConvModule {
    fn load(vb: &VarBuilder, config: &ParakeetConfig) -> Result<Self, TranscribeError> {
        let hidden = config.d_model;
        let kernel = config.conv_kernel_size;
        let padding = kernel.saturating_sub(1) / 2;
        let conv = vb.pp("conv");
        let pointwise1 = pointwise_linear(&conv.pp("pointwise_conv1"), 2 * hidden, hidden)?;
        // MLX stores Conv1d weights channels-last ([out, k, in]); permute
        // to candle's [out, in, k] layout (t0) and materialize.
        let depthwise_weight = conv
            .pp("depthwise_conv")
            .get((hidden, kernel, 1), "weight")
            .map_err(weight_err)?
            .permute((0, 2, 1))
            .map_err(weight_err)?
            .contiguous()
            .map_err(weight_err)?;
        let bn = conv.pp("batch_norm");
        // Batch norm folded into the conv weight/bias once, here;
        // both branches below run the same folded conv. The published
        // depthwise conv has no bias of its own.
        let (folded_weight, folded_bias) = fold_batch_norm(
            &depthwise_weight,
            None,
            &bn.get(hidden, "weight").map_err(weight_err)?,
            &bn.get(hidden, "bias").map_err(weight_err)?,
            &bn.get(hidden, "running_mean").map_err(weight_err)?,
            &bn.get(hidden, "running_var").map_err(weight_err)?,
            BATCH_NORM_EPS,
        )
        .map_err(weight_err)?;
        let depthwise = if depthwise_weight.device().is_metal() {
            DepthwiseConv1d::Fast(
                FastDepthwiseConv1d::new(&folded_weight, Some(&folded_bias), padding)
                    .map_err(weight_err)?,
            )
        } else {
            DepthwiseConv1d::Candle(Conv1d::new(
                folded_weight,
                Some(folded_bias),
                Conv1dConfig {
                    padding,
                    stride: 1,
                    dilation: 1,
                    groups: hidden,
                    cudnn_fwd_algo: None,
                },
            ))
        };
        let pointwise2 = pointwise_linear(&conv.pp("pointwise_conv2"), hidden, hidden)?;
        Ok(Self {
            pointwise1,
            depthwise,
            pointwise2,
            hidden,
        })
    }

    fn forward(&self, x: &Tensor) -> Result<Tensor, TranscribeError> {
        // [B, T, D] -> [B, T, 2D] via Linear (no im2col, no transpose).
        let h = self.pointwise1.forward(x).map_err(run_err)?;
        // GLU over the channel axis: first half gated by sigmoid of the second.
        let first = h.narrow(2, 0, self.hidden).map_err(run_err)?;
        let second = h.narrow(2, self.hidden, self.hidden).map_err(run_err)?;
        let gate = candle_nn::ops::sigmoid(&second).map_err(run_err)?;
        let gated = first.broadcast_mul(&gate).map_err(run_err)?;
        // [B, T, D] -> [B, D, T] for the depthwise conv (batch norm is
        // already folded into its weights). Materialized contiguous
        // on both devices: the grouped CPU conv previously received
        // the contiguous broadcast-mul result, and the Metal fast
        // conv taps narrow strides.
        let h = gated
            .transpose(1, 2)
            .map_err(run_err)?
            .contiguous()
            .map_err(run_err)?;
        let h = self.depthwise.forward(&h)?;
        let h = h
            .silu()
            .map_err(run_err)?
            .transpose(1, 2)
            .map_err(run_err)?
            .contiguous()
            .map_err(run_err)?;
        self.pointwise2.forward(&h).map_err(run_err)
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
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &ParakeetConfig,
    ) -> Result<Self, TranscribeError> {
        let d = config.d_model;
        Ok(Self {
            norm_ff1: layer_norm_from(&vb.pp("norm_feed_forward1"), d)?,
            ff1: FeedForward::load(
                &vb.pp("feed_forward1"),
                &quantized.pp("feed_forward1"),
                config,
            )?,
            norm_attn: layer_norm_from(&vb.pp("norm_self_att"), d)?,
            attn: RelAttention::load(vb, quantized, config)?,
            norm_conv: layer_norm_from(&vb.pp("norm_conv"), d)?,
            conv: ConvModule::load(vb, config)?,
            norm_ff2: layer_norm_from(&vb.pp("norm_feed_forward2"), d)?,
            ff2: FeedForward::load(
                &vb.pp("feed_forward2"),
                &quantized.pp("feed_forward2"),
                config,
            )?,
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

/// A stride-2 depthwise 3x3 stage of the subsampler: the regular
/// grouped `Conv2d` on the CPU, the vectorized
/// [`FastDepthwiseConv2dS2K3`] on Metal (step s8; the vectorized form
/// measured slower on the CPU).
#[derive(Debug)]
enum DepthwiseConv2d {
    Candle(Conv2d),
    Fast(FastDepthwiseConv2dS2K3),
}

impl DepthwiseConv2d {
    fn forward(&self, x: &Tensor) -> Result<Tensor, TranscribeError> {
        match self {
            Self::Candle(conv) => conv.forward(x).map_err(run_err),
            Self::Fast(conv) => conv.forward(x).map_err(run_err),
        }
    }
}

/// Loads one depthwise subsampling stage (MLX OHWI `[out, kH, kW, 1]`
/// weight, permuted to candle's `[out, in, kH, kW]`) on the branch
/// for its device.
fn depthwise2d_from(vb: &VarBuilder, channels: usize) -> Result<DepthwiseConv2d, TranscribeError> {
    let weight = vb
        .get((channels, 3, 3, 1), "weight")
        .map_err(weight_err)?
        .permute((0, 3, 1, 2))
        .map_err(weight_err)?
        .contiguous()
        .map_err(weight_err)?;
    let bias = vb.get(channels, "bias").map_err(weight_err)?;
    if weight.device().is_metal() {
        Ok(DepthwiseConv2d::Fast(
            FastDepthwiseConv2dS2K3::new(&weight, Some(&bias)).map_err(weight_err)?,
        ))
    } else {
        Ok(DepthwiseConv2d::Candle(Conv2d::new(
            weight,
            Some(bias),
            Conv2dConfig {
                padding: 1,
                stride: 2,
                dilation: 1,
                groups: channels,
                cudnn_fwd_algo: None,
            },
        )))
    }
}

/// The 3-stage depthwise-separable mel subsampler (stride 2 each,
/// ReLU activations, as published): `conv.0`, then depthwise
/// `conv.2` + pointwise `conv.3`, then depthwise `conv.5` +
/// pointwise `conv.6`, then the linear projection to `d_model`.
#[derive(Debug)]
struct DwStridingSubsampling {
    conv0: Conv2d,
    conv2: DepthwiseConv2d,
    conv3: Conv2d,
    conv5: DepthwiseConv2d,
    conv6: Conv2d,
    out: QLinear,
    subsampling_channels: usize,
    freq_out: usize,
}

impl DwStridingSubsampling {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &ParakeetConfig,
    ) -> Result<Self, TranscribeError> {
        let sub = config.subsampling_conv_channels;
        let pre = vb.pp("conv");
        Ok(Self {
            conv0: subsampling_conv(&pre.pp("0"), sub, 1, 3, 1)?,
            conv2: depthwise2d_from(&pre.pp("2"), sub)?,
            conv3: subsampling_conv(&pre.pp("3"), sub, sub, 1, 1)?,
            conv5: depthwise2d_from(&pre.pp("5"), sub)?,
            conv6: subsampling_conv(&pre.pp("6"), sub, sub, 1, 1)?,
            out: QLinear::load(
                &vb.pp("out"),
                &quantized.pp("out"),
                config.pre_encode_in_features(),
                config.d_model,
                true,
            )
            .map_err(weight_err)?,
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
            .contiguous_on_metal()
            .map_err(run_err)?
            .unsqueeze(1)
            .map_err(run_err)?;
        let x = self
            .conv0
            .forward(&x)
            .map_err(run_err)?
            .relu()
            .map_err(run_err)?;
        let x = self.conv2.forward(&x)?;
        let x = self
            .conv3
            .forward(&x)
            .map_err(run_err)?
            .relu()
            .map_err(run_err)?;
        let x = self.conv5.forward(&x)?;
        let x = self
            .conv6
            .forward(&x)
            .map_err(run_err)?
            .relu()
            .map_err(run_err)?;
        // [B, C, T, F] -> [B, T, C * F] (channel-major frequency).
        let x = x
            .permute((0, 2, 1, 3))
            .map_err(run_err)?
            .contiguous_on_metal()
            .map_err(run_err)?;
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
        Self::new_with_quantized(vb, &QuantizedWeights::default(), config, device)
    }

    /// [`Self::new`] with Q8_0 linears from a streamed CPU load.
    pub(crate) fn new_with_quantized(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &ParakeetConfig,
        device: Device,
    ) -> Result<Self, TranscribeError> {
        config.validate()?;
        let encoder = vb.pp("encoder");
        let qencoder = quantized.pp("encoder");
        let mut layers: Vec<FastConformerBlock> = Vec::with_capacity(config.n_layers);
        for i in 0..config.n_layers {
            layers.push(FastConformerBlock::load(
                &encoder.pp(format!("layers.{i}")),
                &qencoder.pp(format!("layers.{i}")),
                config,
            )?);
        }
        Ok(Self {
            config: config.clone(),
            pre_encode: DwStridingSubsampling::load(
                &encoder.pp("pre_encode"),
                &qencoder.pp("pre_encode"),
                config,
            )?,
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

    /// Encodes `[1, n_mels, T_mel]` mel frames to
    /// `[1, T_enc, d_model]` encoder states, where `T_enc` is
    /// `T_mel` after three `ceil(len / 2)` subsampling stages (80 ms
    /// frames for the published model). Empty input receives one zero
    /// frame. Each padded convolution can process a single valid frame.
    /// `cancel` is checked on entry and before every
    /// FastConformer block.
    ///
    /// # Errors
    /// [`TranscribeError::Cancelled`] when `cancel` is set;
    /// [`TranscribeError::Run`] when the mel shape is wrong, the chunk
    /// is too long for one pass, or the encode itself fails.
    pub fn forward(&self, mel: &Tensor, cancel: &AtomicBool) -> Result<Tensor, TranscribeError> {
        self.forward_with_layer_hook(mel, cancel, |_, _| {})
    }

    fn forward_with_layer_hook(
        &self,
        mel: &Tensor,
        cancel: &AtomicBool,
        mut after_layer: impl FnMut(usize, &Tensor),
    ) -> Result<Tensor, TranscribeError> {
        check_cancel(cancel)?;
        let dims = mel.dims();
        if dims.len() != 3 || dims[0] != 1 || dims[1] != self.config.n_mels {
            return Err(TranscribeError::Run(
                "The Parakeet encoder needs mel frames shaped [1, n_mels, frames].".to_owned(),
            ));
        }
        check_mel_size(&self.config, dims[2])?;
        let mut x = self.pre_encode_mel(mel, cancel)?;
        check_cancel(cancel)?;
        let frames_enc = x.dims().get(1).copied().unwrap_or(0);
        if frames_enc == 0 {
            return Err(TranscribeError::Run(
                "The Parakeet encoder produced no frames.".to_owned(),
            ));
        }
        let pos_emb = rel_pos_emb(frames_enc, self.config.d_model, x.dtype(), &self.device)?;
        for (index, layer) in self.layers.iter().enumerate() {
            check_cancel(cancel)?;
            x = layer.forward(&x, &pos_emb)?;
            after_layer(index, &x);
        }
        check_cancel(cancel)?;
        sanitize_output(x, 1, frames_enc, self.config.d_model)
    }

    /// Prepare the already shape- and size-checked mel tensor for the stack.
    fn pre_encode_mel(&self, mel: &Tensor, cancel: &AtomicBool) -> Result<Tensor, TranscribeError> {
        // The compute dtype is the subsampler's weight dtype: F32 on
        // the CPU, F16 on Metal (step s8).
        let dtype = self.pre_encode.conv0.weight().dtype();
        let mel = if mel.dims()[2] == 0 {
            Tensor::zeros((1, self.config.n_mels, 1), dtype, &self.device).map_err(run_err)?
        } else if mel.dtype() == dtype && mel.device().same_device(&self.device) {
            mel.clone()
        } else {
            mel.to_dtype(dtype)
                .map_err(run_err)?
                .to_device(&self.device)
                .map_err(run_err)?
        };
        check_cancel(cancel)?;
        let x = self.pre_encode.forward(&mel)?;
        if self.config.xscaling {
            (x * (self.config.d_model as f64).sqrt()).map_err(run_err)
        } else {
            Ok(x)
        }
    }

    /// Encodes 16 kHz mono samples: builds the NeMo-style 128-mel
    /// spectrogram with [`crate::mel::log_mel_parakeet`] (10 ms frames),
    /// then runs [`Self::forward`]. The pipeline chunks audio before
    /// encoding; oversized inputs are rejected before feature extraction.
    ///
    /// # Errors
    /// Same as [`Self::forward`].
    pub fn encode(
        &self,
        samples_16k: &[f32],
        cancel: &AtomicBool,
    ) -> Result<Tensor, TranscribeError> {
        check_cancel(cancel)?;
        let frames = check_audio_size(&self.config, samples_16k.len())?;
        let mel = crate::mel::log_mel_parakeet(samples_16k, self.config.n_mels);
        check_cancel(cancel)?;
        if mel.len() != self.config.n_mels || mel.iter().any(|row| row.len() != frames) {
            return Err(TranscribeError::Run(
                "Couldn't build the Parakeet audio features.".to_owned(),
            ));
        }
        let flat: Vec<f32> = mel.into_iter().flatten().collect();
        let mel_tensor = Tensor::from_vec(flat, (1, self.config.n_mels, frames), &self.device)
            .map_err(run_err)?;
        self.forward(&mel_tensor, cancel)
    }
}

fn check_elements(dims: &[usize], limit: usize) -> Result<(), TranscribeError> {
    if dims
        .iter()
        .try_fold(1usize, |n, &dim| n.checked_mul(dim))
        .is_none_or(|n| n > limit)
    {
        return Err(TranscribeError::Run(
            "The audio chunk is too long to encode in one pass.".to_owned(),
        ));
    }
    Ok(())
}

/// Bound frontend allocations and encoder work before touching the samples.
fn check_audio_size(config: &ParakeetConfig, samples: usize) -> Result<usize, TranscribeError> {
    let frames = crate::mel::parakeet_mel_frames(samples);
    check_elements(&[frames, config.n_fft], 8_000_000)?;
    check_mel_size(config, frames)?;
    Ok(frames)
}

/// Bounds workspaces for the validated single-batch encoder, including the
/// minimum frame, grouped convolution intermediates and full relative scores.
fn check_mel_size(config: &ParakeetConfig, frames: usize) -> Result<(), TranscribeError> {
    let mut enc_frames = frames.max(1);
    let mut freq = config.n_mels;
    check_elements(&[enc_frames, freq], 8_000_000)?;
    let mut channels = 1;
    for _ in 0..3 {
        freq = freq.div_ceil(2);
        enc_frames = enc_frames.div_ceil(2);
        check_elements(&[enc_frames, freq, channels, 9], 96_000_000)?;
        check_elements(
            &[enc_frames, freq, config.subsampling_conv_channels],
            64_000_000,
        )?;
        channels = config.subsampling_conv_channels;
    }
    // The padded relative shift has 2*T columns for each of T queries.
    check_elements(&[2, enc_frames, enc_frames, config.n_heads], 120_000_000)?;
    check_elements(&[2, enc_frames, config.d_model], 32_000_000)?;
    check_elements(
        &[enc_frames, config.d_model, config.conv_kernel_size],
        64_000_000,
    )?;
    check_elements(&[enc_frames, config.ff_dim()], 64_000_000)
}

/// Replaces any non-finite output value with 0 so hostile audio can
/// never emit NaNs downstream. On Metal that check would need a
/// GPU-to-CPU round trip on every chunk, so the tensor goes through
/// as-is there (step s8); the TDT decoder's final logits are still
/// validated for finiteness on the CPU, and the CPU path here still
/// scans and cleans.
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
    if !tensor.device().is_cpu() {
        return Ok(tensor);
    }
    let orig_dtype = tensor.dtype();
    let f32_tensor = if orig_dtype == DType::F32 {
        tensor.clone()
    } else {
        tensor.to_dtype(DType::F32).map_err(run_err)?
    };
    let count = batch.saturating_mul(frames).saturating_mul(width);
    let mut values = f32_tensor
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
    Tensor::from_vec(values, (batch, frames, width), tensor.device())
        .map_err(run_err)?
        .to_dtype(orig_dtype)
        .map_err(run_err)
}

/// The dtype Parakeet weights load in and compute in: F16 on Metal
/// (step s8; the research run measured it identical in words and
/// word timings to F32 and faster), F32 on the CPU, where the large
/// linears instead stream in as Q8_0 (step s6). Gated on the device
/// only, with no environment override.
pub(crate) fn parakeet_compute_dtype(device: &Device) -> DType {
    if device.is_metal() {
        DType::F16
    } else {
        DType::F32
    }
}

fn load_inner(model_dir: &Path, use_metal: bool) -> Result<FastConformerEncoder, TranscribeError> {
    let config_text =
        String::from_utf8(read_model_json(model_dir, "config.json", MAX_CONFIG_BYTES)?)
            .map_err(weight_err)?;
    let config = ParakeetConfig::parse(&config_text)?;
    let device = strict_device(use_metal)?;
    let dtype = parakeet_compute_dtype(&device);
    let options = options_for_model(crate::ModelId::ParakeetTdt06bV2, dtype, &device);
    let (vb, quantized) = load_registered_weights_with_options(
        crate::ModelId::ParakeetTdt06bV2,
        model_dir,
        options,
        &device,
    )?
    .into_parts(dtype, &device)?;
    FastConformerEncoder::new_with_quantized(
        &vb,
        &QuantizedWeights::new(quantized),
        &config,
        device,
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};

    use candle_core::{DType, Device, Tensor};
    use candle_nn::{Conv2d, Conv2dConfig, VarBuilder};
    use safetensors::tensor::{Dtype, TensorView};

    use super::{
        ConvModule, DepthwiseConv2d, DwStridingSubsampling, FastConformerEncoder, RelAttention,
        check_audio_size, check_mel_size, parakeet_compute_dtype, rel_pos_emb, rel_shift,
    };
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
            let unit = ((self.0 >> 32) as u32) as f32 / u32::MAX as f32;
            (unit * 2.0 - 1.0) * scale
        }

        fn vec(&mut self, n: usize, scale: f32) -> Vec<f32> {
            (0..n).map(|_| self.next_f32(scale)).collect()
        }
    }

    fn tiny_config_json() -> serde_json::Value {
        serde_json::json!({
            "sample_rate": 16000,
            "preprocessor": {
                "sample_rate": 16000, "features": N_MELS, "n_fft": 512,
                "window_size": 0.025, "window_stride": 0.01,
            },
            "encoder": {
                "feat_in": N_MELS, "d_model": D, "n_layers": LAYERS, "n_heads": HEADS,
                "ff_expansion_factor": 4, "conv_kernel_size": KERNEL,
                "subsampling_factor": 8, "subsampling_conv_channels": SUB, "xscaling": false,
            },
            "decoder": {"prednet": {"pred_hidden": 32, "pred_rnn_layers": 2}, "vocab_size": 64},
            "joint": {
                "jointnet": {"joint_hidden": 32, "encoder_hidden": D, "pred_hidden": 32},
                "num_classes": 64, "num_extra_outputs": 5,
            },
            "model_defaults": {
                "enc_hidden": D, "pred_hidden": 32, "joint_hidden": 32,
                "tdt_durations": [0, 1, 2, 3, 4], "num_tdt_durations": 5,
            },
            "decoding": {"durations": [0, 1, 2, 3, 4]},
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

        // Two heads, zero queries and nonzero relative biases. Compute
        // both dot products, distance indexing and softmax independently.
        let x_values = [[1.0f32, -1.0, 0.5, 2.0], [-0.5, 2.0, 1.0, -1.0]];
        let pos_values = [
            [0.8f32, 0.1, -0.2, 0.6],
            [0.1, 1.0, 0.2, -0.3],
            [-0.7, 0.1, 0.5, 0.9],
        ];
        let u = [[0.75f32, -0.25], [0.5, 1.0]];
        let v = [[-0.6f32, 1.2], [0.3, -0.4]];
        let device = &Device::Cpu;
        let x = Tensor::new(&x_values, device)
            .expect("x")
            .unsqueeze(0)
            .expect("batch");
        let pos = Tensor::new(&pos_values, device)
            .expect("positions")
            .unsqueeze(0)
            .expect("batch");
        let identity = Tensor::eye(4, DType::F32, device).expect("identity");
        let zero = Tensor::zeros((4, 4), DType::F32, device).expect("zero Q");
        for xscaling in [false, true] {
            let config = ParakeetConfig {
                d_model: 4,
                n_heads: 2,
                xscaling,
                ..ParakeetConfig::standard()
            };
            let tensors = [
                ("self_attn.linear_q.weight", zero.clone()),
                ("self_attn.linear_k.weight", identity.clone()),
                ("self_attn.linear_v.weight", identity.clone()),
                ("self_attn.linear_pos.weight", identity.clone()),
                ("self_attn.linear_out.weight", identity.clone()),
                ("self_attn.pos_bias_u", Tensor::new(&u, device).expect("u")),
                ("self_attn.pos_bias_v", Tensor::new(&v, device).expect("v")),
            ]
            .into_iter()
            .map(|(name, tensor)| (name.to_owned(), tensor))
            .collect();
            let builder = VarBuilder::from_tensors(tensors, DType::F32, device);
            let attention = RelAttention::load(
                &builder,
                &crate::qlinear::QuantizedWeights::default(),
                &config,
            )
            .expect("attention");
            let actual = attention
                .forward(&x, &pos)
                .expect("context")
                .to_vec3::<f32>()
                .expect("values");
            for (query, row) in actual[0].iter().enumerate() {
                for head in 0..2 {
                    let scores = [0, 1].map(|key| {
                        let relative = 1 + key - query;
                        let dot: f32 = (0..2)
                            .map(|dim| {
                                let channel = head * 2 + dim;
                                u[head][dim] * x_values[key][channel]
                                    + v[head][dim] * pos_values[relative][channel]
                            })
                            .sum();
                        (dot / 2f32.sqrt()).exp()
                    });
                    for dim in 0..2 {
                        let channel = head * 2 + dim;
                        let expected = (scores[0] * x_values[0][channel]
                            + scores[1] * x_values[1][channel])
                            / (scores[0] + scores[1]);
                        assert!((row[channel] - expected).abs() < 1e-5);
                    }
                }
            }
        }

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

        // Cancel deterministically after block one. Removing the loop's
        // cancellation check would let block two run before the final check.
        let cancel = AtomicBool::new(false);
        let mut completed = Vec::new();
        let cancelled = encoder.forward_with_layer_hook(&mel, &cancel, |index, states| {
            completed.push(index);
            assert!(
                states
                    .to_vec3::<f32>()
                    .expect("raw states")
                    .iter()
                    .flatten()
                    .flatten()
                    .all(|v| v.is_finite())
            );
            cancel.store(true, Ordering::Relaxed);
        });
        assert!(matches!(cancelled, Err(TranscribeError::Cancelled)));
        assert_eq!(completed, vec![0]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m101_t4a_parakeet_short_input_projection_and_scaling() {
        let (dir, mut encoder) = load_tiny("short-projection");
        let no_cancel = AtomicBool::new(false);
        // A single-channel subsampler with unit weights and positive
        // biases exposes extra activations if time is padded to eight.
        let device = &Device::Cpu;
        let conv = |kernel: usize, stride| {
            Conv2d::new(
                Tensor::ones((1, 1, kernel, kernel), DType::F32, device).expect("weight"),
                Some(Tensor::ones(1, DType::F32, device).expect("bias")),
                Conv2dConfig {
                    padding: kernel / 2,
                    stride,
                    ..Default::default()
                },
            )
        };
        let weights: Vec<f32> = (0..D).flat_map(|i| [i as f32 + 1.0, 1.0]).collect();
        encoder.pre_encode = DwStridingSubsampling {
            conv0: conv(3, 2),
            conv2: DepthwiseConv2d::Candle(conv(3, 2)),
            conv3: conv(1, 1),
            conv5: DepthwiseConv2d::Candle(conv(3, 2)),
            conv6: conv(1, 1),
            out: crate::qlinear::QLinear::dense(
                Tensor::from_vec(weights, (D, 2), device).expect("projection"),
                Some(Tensor::ones(D, DType::F32, device).expect("projection bias")),
            ),
            subsampling_channels: 1,
            freq_out: 2,
        };
        // With just one zero frame, the first stage produces eight ones.
        // Across frequency the next pair yields [4,5,5,5]; the final pair
        // gives [11,17]. Time neighbors are outside the valid input.
        let expected: Vec<f32> = (0..D).map(|i| 11.0 * (i as f32 + 1.0) + 18.0).collect();
        for frames in [0, 1] {
            let mel = mel_tensor(frames, true);
            for xscaling in [false, true] {
                encoder.config.xscaling = xscaling;
                let states = encoder
                    .pre_encode_mel(&mel, &no_cancel)
                    .expect("one-frame projection");
                let scale = if xscaling { (D as f32).sqrt() } else { 1.0 };
                let scaled: Vec<f32> = expected.iter().map(|v| v * scale).collect();
                assert_eq!(states.to_vec3::<f32>().expect("values"), vec![vec![scaled]]);
                let out = encoder.forward(&mel, &no_cancel).expect("short encode");
                assert_eq!(out.dims(), [1, 1, D]);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m101_t4a_parakeet_workspace_limits() {
        let tiny = ParakeetConfig::parse(&tiny_config_json().to_string()).expect("config");
        let config = &tiny;
        let standard = ParakeetConfig::standard();
        assert_eq!(
            check_audio_size(&standard, 30 * 16_000).expect("normal chunk"),
            3001
        );
        assert_eq!(
            check_audio_size(&standard, 40 * 16_000).expect("40 seconds"),
            4001
        );
        assert_eq!(check_audio_size(config, 1280).expect("exact hop"), 9);
        assert_eq!(check_audio_size(config, 1281).expect("partial hop"), 9);
        for samples in [2 * 3600 * 16_000, usize::MAX] {
            assert!(matches!(
                check_audio_size(config, samples),
                Err(TranscribeError::Run(_))
            ));
        }
        assert!(matches!(
            check_mel_size(&standard, 6001),
            Err(TranscribeError::Run(_))
        ));
        assert!(matches!(
            check_mel_size(config, usize::MAX),
            Err(TranscribeError::Run(_))
        ));
        // With two heads the full padded relative scores are 4*T*T.
        // Test both sides of the 120M-element boundary without allocating.
        assert!(check_mel_size(config, 5477 * 8).is_ok());
        assert!(matches!(
            check_mel_size(config, 5477 * 8 + 1),
            Err(TranscribeError::Run(_))
        ));
    }

    #[test]
    fn m101_t4a_parakeet_batch_shape_and_audio_lengths() {
        let (dir, encoder) = load_tiny("workspace");
        let no_cancel = AtomicBool::new(false);
        let device = &Device::Cpu;
        let empty_batch =
            Tensor::zeros((1_000_000, N_MELS, 0), DType::F32, device).expect("empty batch");
        let multiple = mel_tensor(1, true)
            .broadcast_as((2, N_MELS, 1))
            .expect("broadcast batch");
        for mel in [empty_batch, multiple] {
            assert!(matches!(
                encoder.forward(&mel, &no_cancel),
                Err(TranscribeError::Run(_))
            ));
        }
        let empty = encoder
            .forward(&mel_tensor(0, true), &no_cancel)
            .expect("empty input");
        let single = encoder
            .forward(&mel_tensor(1, true), &no_cancel)
            .expect("one frame");
        assert_eq!(empty.dims(), [1, 1, D]);
        assert_eq!(
            empty.to_vec3::<f32>().expect("empty values"),
            single.to_vec3::<f32>().expect("single values")
        );
        assert!(matches!(
            encoder.forward(&mel_tensor(0, true), &AtomicBool::new(true)),
            Err(TranscribeError::Cancelled)
        ));
        assert!(matches!(
            encoder.encode(&[], &AtomicBool::new(true)),
            Err(TranscribeError::Cancelled)
        ));
        for (samples, frames) in [(0, 1), (1, 1), (159, 1), (160, 1), (1280, 2), (1281, 2)] {
            let encoded = encoder
                .encode(&vec![0.0; samples], &no_cancel)
                .expect("encoded silence");
            assert_eq!(encoded.dims(), [1, frames, D]);
        }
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

    #[test]
    fn m107_s8_parakeet_compute_dtype_is_f16_only_on_metal() {
        use candle_core::{DType, Device};
        assert_eq!(parakeet_compute_dtype(&Device::Cpu), DType::F32);
        let metal = crate::device::select_device(true);
        if metal.is_metal() {
            assert_eq!(parakeet_compute_dtype(&metal), DType::F16);
        }
    }

    #[test]
    fn m107_s8_rel_pos_emb_precomputed_freqs_match_direct_formula() {
        // Both even and odd widths: the precomputed-frequency table
        // (step s8) must reproduce the direct per-element formula.
        for d_model in [6usize, 7] {
            let frames = 4usize;
            let rows = 2 * frames - 1;
            let mut expected = Vec::with_capacity(rows * d_model);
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
                    expected.push(value as f32);
                }
            }
            let table = rel_pos_emb(frames, d_model, DType::F32, &Device::Cpu)
                .expect("positional table")
                .reshape((rows * d_model,))
                .expect("flat table")
                .to_vec1::<f32>()
                .expect("table values");
            assert_eq!(table.len(), expected.len());
            for (actual, want) in table.iter().zip(expected.iter()) {
                assert!((actual - want).abs() < 1e-6, "{actual} vs {want}");
            }
            // Distance zero (row `frames - 1`) is sin 0 / cos 0 pairs.
            let zero_row = &table[(frames - 1) * d_model..frames * d_model];
            for (dim, value) in zero_row.iter().enumerate() {
                let want = if dim.is_multiple_of(2) { 0.0 } else { 1.0 };
                assert!((value - want).abs() < 1e-6);
            }
        }
        assert!(rel_pos_emb(0, 6, DType::F32, &Device::Cpu).is_err());
    }

    #[test]
    fn m107_s8_conv_module_linear_pointwise_and_folded_bn_match_reference() {
        use std::collections::HashMap;

        use candle_core::{DType, Device, Tensor};
        use candle_nn::{Conv1d, Conv1dConfig, Linear, Module};

        let device = &Device::Cpu;
        let hidden = 4usize;
        let kernel = 3usize;
        let frames = 7usize;
        let value = |i: usize| ((i * 7) % 11) as f32 * 0.1 - 0.5;
        let flat = |n: usize| (0..n).map(value).collect::<Vec<f32>>();

        // MLX channels-last layouts, as published: pointwise weights
        // [out, 1, in], depthwise weight [out, k, 1].
        let pw1_flat = flat(2 * hidden * hidden);
        let dw_flat = flat(hidden * kernel);
        let pw2_flat = flat(hidden * hidden);
        let bn_weight: Vec<f32> = (0..hidden).map(|i| 0.8 + i as f32 * 0.15).collect();
        let bn_bias = flat(hidden);
        let bn_mean = flat(hidden);
        let bn_var: Vec<f32> = (0..hidden).map(|i| 0.5 + (i % 3) as f32 * 0.4).collect();
        let tensors: HashMap<String, Tensor> = HashMap::from([
            (
                "conv.pointwise_conv1.weight".to_owned(),
                Tensor::from_vec(pw1_flat.clone(), (2 * hidden, 1, hidden), device).unwrap(),
            ),
            (
                "conv.depthwise_conv.weight".to_owned(),
                Tensor::from_vec(dw_flat.clone(), (hidden, kernel, 1), device).unwrap(),
            ),
            (
                "conv.pointwise_conv2.weight".to_owned(),
                Tensor::from_vec(pw2_flat.clone(), (hidden, 1, hidden), device).unwrap(),
            ),
            (
                "conv.batch_norm.weight".to_owned(),
                Tensor::from_vec(bn_weight.clone(), hidden, device).unwrap(),
            ),
            (
                "conv.batch_norm.bias".to_owned(),
                Tensor::from_vec(bn_bias.clone(), hidden, device).unwrap(),
            ),
            (
                "conv.batch_norm.running_mean".to_owned(),
                Tensor::from_vec(bn_mean.clone(), hidden, device).unwrap(),
            ),
            (
                "conv.batch_norm.running_var".to_owned(),
                Tensor::from_vec(bn_var.clone(), hidden, device).unwrap(),
            ),
        ]);
        let vb = VarBuilder::from_tensors(tensors, DType::F32, device);
        let config = ParakeetConfig {
            d_model: hidden,
            conv_kernel_size: kernel,
            ..ParakeetConfig::standard()
        };
        let module = ConvModule::load(&vb, &config).expect("conv module");

        let x = Tensor::from_vec(flat(frames * hidden), (1, frames, hidden), device).unwrap();
        let actual = module.forward(&x).expect("conv module forward");

        // Reference: the pre-s8 pipeline (pointwise Conv1d, GLU,
        // depthwise Conv1d, explicit batch norm, SiLU, pointwise
        // Conv1d) over the same published layouts.
        let pw1 = Linear::new(
            Tensor::from_vec(pw1_flat, (2 * hidden, hidden), device).unwrap(),
            None,
        );
        let h = pw1.forward(&x).unwrap();
        let first = h.narrow(2, 0, hidden).unwrap();
        let second = h.narrow(2, hidden, hidden).unwrap();
        let gated = first
            .broadcast_mul(&candle_nn::ops::sigmoid(&second).unwrap())
            .unwrap()
            .transpose(1, 2)
            .unwrap()
            .contiguous()
            .unwrap();
        let dw = Conv1d::new(
            Tensor::from_vec(dw_flat, (hidden, 1, kernel), device).unwrap(),
            None,
            Conv1dConfig {
                padding: (kernel - 1) / 2,
                stride: 1,
                dilation: 1,
                groups: hidden,
                cudnn_fwd_algo: None,
            },
        );
        let shape3 = (1, hidden, 1);
        let bn = |v: &[f32]| Tensor::from_vec(v.to_vec(), shape3, device).unwrap();
        let expected = dw
            .forward(&gated)
            .unwrap()
            .broadcast_sub(&bn(&bn_mean))
            .unwrap()
            .broadcast_div(&(bn(&bn_var) + 1e-5).unwrap().sqrt().unwrap())
            .unwrap()
            .broadcast_mul(&bn(&bn_weight))
            .unwrap()
            .broadcast_add(&bn(&bn_bias))
            .unwrap()
            .silu()
            .unwrap()
            .transpose(1, 2)
            .unwrap();
        let pw2 = Linear::new(
            Tensor::from_vec(pw2_flat, (hidden, hidden), device).unwrap(),
            None,
        );
        let expected = pw2.forward(&expected).unwrap();

        assert_eq!(actual.dims(), expected.dims());
        let max_diff: f32 = (&actual - &expected)
            .unwrap()
            .abs()
            .unwrap()
            .flatten_all()
            .unwrap()
            .max(0)
            .unwrap()
            .to_scalar()
            .unwrap();
        assert!(max_diff < 1e-5, "max_diff={max_diff}");
    }
}
