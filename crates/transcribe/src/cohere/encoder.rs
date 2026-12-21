//! The Cohere Transcribe 2 audio encoder on candle: the checkpoint mel
//! frontend (`crate::mel::log_mel_cohere`, 512-point FFTs of 400-sample
//! windows every 160 samples, 128 mel bins in the published models),
//! 3x stride-2 depthwise-separable subsampling, the FastConformer stack
//! (RMSNorm, RoPE self-attention with q/k norm, the conformer convolution
//! module with batch norm, SwiGLU feed-forward blocks), the final RMSNorm,
//! and the modality projector (`encoder_bridge`) into decoder-hidden
//! states of shape `[1, T_enc, d_dec]`.
//!
//! Tensor names follow the published Nano/Full checkpoints verified in
//! the t0 spike (`docs/testing/m101-t0-transcription-findings.md`):
//! `encoder.pre_encode.conv.{0,2,3,5,6}.*`, `encoder.layers.{i}.*` with
//! `self_attn.linear_{q,k,v,out}`, `self_attn.{q,k}_norm`,
//! `conv.{pointwise_conv1,depthwise_conv,batch_norm,pointwise_conv2}` and
//! `feed_forward{1,2}.{gate,up,down}_proj`, `encoder.final_norm.weight`,
//! and `transf_decoder._decoder.encoder_bridge.weight`. The per-block
//! RMSNorm names are probed under the spellings the checkpoints use.
//!
//! Loading is safe (no mmap): weights come from
//! [`crate::safetensors_safe::load_registered_weights_with_options`] inside a
//! `catch_unwind`, in the compute dtype for the device (F32 on the
//! CPU and for Full, BF16 for Nano on Metal), and every failure becomes
//! [`TranscribeError::Model`].

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{DType, Device, Tensor};
use candle_nn::{Conv1d, Conv1dConfig, Conv2d, Conv2dConfig, Linear, Module, VarBuilder};

use crate::TranscribeError;
use crate::device::{MetalLayout, strict_device};
use crate::fast_ops::{FastDepthwiseConv1d, FastDepthwiseConv2dS2K3, fold_batch_norm};
use crate::qlinear::{QLinear, QuantizedWeights};
use crate::safetensors_safe::{
    load_registered_weights_with_options, options_for_model, read_model_json,
};

use super::config::{CohereTranscribeConfig, MAX_CONFIG_BYTES};

/// Batch-norm epsilon of the conformer convolution module.
const BATCH_NORM_EPS: f64 = 1e-5;

fn model_err(msg: String) -> TranscribeError {
    TranscribeError::Model(msg)
}

fn weight_err(e: impl std::fmt::Display) -> TranscribeError {
    model_err(format!("The Cohere weights do not match the config: {e}"))
}

fn run_err(e: impl std::fmt::Display) -> TranscribeError {
    TranscribeError::Run(format!("The Cohere audio encoder failed: {e}"))
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), TranscribeError> {
    if cancel.load(Ordering::Relaxed) {
        Err(TranscribeError::Cancelled)
    } else {
        Ok(())
    }
}

/// Full needs F32 even on Metal to keep sample A's p95 onset error in budget.
pub(crate) fn cohere_compute_dtype(id: crate::ModelId, is_metal: bool) -> DType {
    if is_metal && id == crate::ModelId::CohereTranscribe2Nano {
        DType::BF16
    } else {
        DType::F32
    }
}

/// RMSNorm over the last dimension's axis `dim`: `x * w / sqrt(mean(x^2) + eps)`
/// with a weight-only gain, as in the published checkpoints. The
/// variance is computed in F32 when `x` is BF16, so `eps` (2^-32 in the
/// checkpoints) never underflows and squares never overflow.
pub(crate) fn rms_norm(
    x: &Tensor,
    weight: &Tensor,
    eps: f64,
    dim: usize,
) -> Result<Tensor, TranscribeError> {
    if x.dtype() == DType::F32 {
        let mean_sq = x
            .sqr()
            .map_err(run_err)?
            .mean_keepdim(dim)
            .map_err(run_err)?;
        let denom = (mean_sq + eps).map_err(run_err)?.sqrt().map_err(run_err)?;
        x.broadcast_div(&denom)
            .map_err(run_err)?
            .broadcast_mul(weight)
            .map_err(run_err)
    } else {
        let orig_dtype = x.dtype();
        let xf = x.to_dtype(DType::F32).map_err(run_err)?;
        let mean_sq = xf
            .sqr()
            .map_err(run_err)?
            .mean_keepdim(dim)
            .map_err(run_err)?;
        let denom = (mean_sq + eps).map_err(run_err)?.sqrt().map_err(run_err)?;
        let normed = xf
            .broadcast_div(&denom)
            .map_err(run_err)?
            .to_dtype(orig_dtype)
            .map_err(run_err)?;
        normed.broadcast_mul(weight).map_err(run_err)
    }
}

pub(crate) fn linear_with_optional_bias(
    vb: &VarBuilder,
    quantized: &QuantizedWeights,
    in_dim: usize,
    out_dim: usize,
    biased: bool,
) -> Result<QLinear, TranscribeError> {
    QLinear::load(vb, quantized, in_dim, out_dim, biased).map_err(weight_err)
}

/// Loads the RMSNorm weight `[dim]` stored under the first candidate `name`
/// that exists in `vb`.
fn rms_weight_from(
    vb: &VarBuilder,
    candidates: &[&str],
    dim: usize,
) -> Result<Tensor, TranscribeError> {
    for name in candidates {
        if vb.pp(name).contains_tensor("weight") {
            return vb.pp(name).get(dim, "weight").map_err(weight_err);
        }
    }
    Err(model_err(
        "The Cohere weights do not match the config: an encoder normalization is missing."
            .to_owned(),
    ))
}

/// A SwiGLU feed-forward block: `down(silu(gate(x)) * up(x))`.
#[derive(Debug)]
struct SwiGlu {
    gate: QLinear,
    up: QLinear,
    down: QLinear,
}

impl SwiGlu {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        in_dim: usize,
        intermediate: usize,
    ) -> Result<Self, TranscribeError> {
        Ok(Self {
            gate: linear_with_optional_bias(
                &vb.pp("gate_proj"),
                &quantized.pp("gate_proj"),
                in_dim,
                intermediate,
                true,
            )?,
            up: linear_with_optional_bias(
                &vb.pp("up_proj"),
                &quantized.pp("up_proj"),
                in_dim,
                intermediate,
                true,
            )?,
            down: linear_with_optional_bias(
                &vb.pp("down_proj"),
                &quantized.pp("down_proj"),
                intermediate,
                in_dim,
                true,
            )?,
        })
    }

    fn forward(&self, x: &Tensor) -> Result<Tensor, TranscribeError> {
        let gate = self.gate.forward(x).map_err(run_err)?;
        let activated = gate.silu().map_err(run_err)?;
        let up = self.up.forward(x).map_err(run_err)?;
        let joined = activated.broadcast_mul(&up).map_err(run_err)?;
        self.down.forward(&joined).map_err(run_err)
    }
}

/// Multi-head self-attention with q/k RMSNorm and rotary positions.
#[derive(Debug)]
struct RotaryAttention {
    q_proj: QLinear,
    k_proj: QLinear,
    v_proj: QLinear,
    out_proj: QLinear,
    q_norm: Tensor,
    k_norm: Tensor,
    heads: usize,
    head_dim: usize,
    inv_scale: f64,
    eps: f64,
}

impl RotaryAttention {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &CohereTranscribeConfig,
    ) -> Result<Self, TranscribeError> {
        let hidden = config.encoder_hidden_size;
        let head_dim = config.encoder_head_dim();
        let attn = vb.pp("self_attn");
        let qattn = quantized.pp("self_attn");
        Ok(Self {
            q_proj: linear_with_optional_bias(
                &attn.pp("linear_q"),
                &qattn.pp("linear_q"),
                hidden,
                hidden,
                false,
            )?,
            k_proj: linear_with_optional_bias(
                &attn.pp("linear_k"),
                &qattn.pp("linear_k"),
                hidden,
                hidden,
                false,
            )?,
            v_proj: linear_with_optional_bias(
                &attn.pp("linear_v"),
                &qattn.pp("linear_v"),
                hidden,
                hidden,
                false,
            )?,
            out_proj: linear_with_optional_bias(
                &attn.pp("linear_out"),
                &qattn.pp("linear_out"),
                hidden,
                hidden,
                true,
            )?,
            q_norm: rms_weight_from(&attn, &["q_norm"], head_dim)?,
            k_norm: rms_weight_from(&attn, &["k_norm"], head_dim)?,
            heads: config.encoder_attention_heads,
            head_dim,
            inv_scale: 1.0 / (head_dim as f64).sqrt().max(1.0),
            eps: config.rms_norm_eps,
        })
    }

    fn forward(
        &self,
        x: &Tensor,
        rope_cos: &Tensor,
        rope_sin: &Tensor,
    ) -> Result<Tensor, TranscribeError> {
        let dims = x.dims();
        let (batch, frames) = (dims[0], dims[1]);
        let split = |t: &Tensor| -> Result<Tensor, TranscribeError> {
            t.reshape((batch, frames, self.heads, self.head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?
                .contiguous_on_metal()
                .map_err(run_err)
        };
        let q = split(&self.q_proj.forward(x).map_err(run_err)?)?;
        let q = rms_norm(&q, &self.q_norm, self.eps, 3)?;
        let k = split(&self.k_proj.forward(x).map_err(run_err)?)?;
        let k = rms_norm(&k, &self.k_norm, self.eps, 3)?;
        let v = split(&self.v_proj.forward(x).map_err(run_err)?)?;
        let (q, k) = apply_rope_cached(&q, &k, rope_cos, rope_sin)?;
        let k_t = k
            .transpose(2, 3)
            .map_err(run_err)?
            .contiguous_on_metal()
            .map_err(run_err)?;
        let scores = (q.matmul(&k_t).map_err(run_err)? * self.inv_scale).map_err(run_err)?;
        let weights = candle_nn::ops::softmax_last_dim(&scores).map_err(run_err)?;
        let context = weights.matmul(&v).map_err(run_err)?;
        let merged = context
            .transpose(1, 2)
            .map_err(run_err)?
            .contiguous_on_metal()
            .map_err(run_err)?
            .reshape((batch, frames, self.heads * self.head_dim))
            .map_err(run_err)?;
        self.out_proj.forward(&merged).map_err(run_err)
    }
}

/// Precomputes rotary `(cos, sin)` tables shaped
/// `[1, 1, frames, head_dim]` once, so every layer in a chunk (or every
/// decoder step, for the decoder's table) reuses them instead of
/// rebuilding angles per layer. An odd or zero `head_dim` (rejected by
/// the config validator anyway) yields zero tables that
/// [`apply_rope_cached`] never reads.
pub(crate) fn build_rope_cache(
    frames: usize,
    head_dim: usize,
    theta: f64,
    dtype: DType,
    device: &Device,
) -> Result<(Tensor, Tensor), TranscribeError> {
    if head_dim == 0 || !head_dim.is_multiple_of(2) {
        let zeros = Tensor::zeros((1, 1, frames, head_dim), dtype, device).map_err(run_err)?;
        return Ok((zeros.clone(), zeros));
    }
    let half = head_dim / 2;
    let inv_freq: Vec<f64> = (0..half)
        .map(|i| theta.powf(-2.0 * i as f64 / head_dim as f64))
        .collect();
    let mut cos_values: Vec<f32> = Vec::with_capacity(frames.saturating_mul(head_dim));
    let mut sin_values: Vec<f32> = Vec::with_capacity(frames.saturating_mul(head_dim));
    let mut half_cos = vec![0.0f32; half];
    let mut half_sin = vec![0.0f32; half];
    for pos in 0..frames {
        for (i, &freq) in inv_freq.iter().enumerate() {
            let angle = pos as f64 * freq;
            if let (Some(c), Some(s)) = (half_cos.get_mut(i), half_sin.get_mut(i)) {
                *c = angle.cos() as f32;
                *s = angle.sin() as f32;
            }
        }
        cos_values.extend_from_slice(&half_cos);
        cos_values.extend_from_slice(&half_cos);
        sin_values.extend_from_slice(&half_sin);
        sin_values.extend_from_slice(&half_sin);
    }
    let cos = Tensor::from_vec(cos_values, (1, 1, frames, head_dim), device)
        .map_err(run_err)?
        .to_dtype(dtype)
        .map_err(run_err)?;
    let sin = Tensor::from_vec(sin_values, (1, 1, frames, head_dim), device)
        .map_err(run_err)?
        .to_dtype(dtype)
        .map_err(run_err)?;
    Ok((cos, sin))
}

/// Applies precomputed rotary embeddings (rotate-half convention) to
/// `q` and `k`, both `[batch, heads, frames, head_dim]`, with `cos`/
/// `sin` from [`build_rope_cache`].
fn apply_rope_cached(
    q: &Tensor,
    k: &Tensor,
    cos: &Tensor,
    sin: &Tensor,
) -> Result<(Tensor, Tensor), TranscribeError> {
    let dims = q.dims();
    let (frames, head_dim) = (dims[2], dims[3]);
    if frames == 0 || head_dim == 0 || !head_dim.is_multiple_of(2) {
        return Ok((q.clone(), k.clone()));
    }
    let half = head_dim / 2;
    let rotate = |x: &Tensor| -> Result<Tensor, TranscribeError> {
        let first = x.narrow(3, 0, half).map_err(run_err)?;
        let second = x.narrow(3, half, half).map_err(run_err)?;
        let neg_second = second.neg().map_err(run_err)?;
        let rotated = Tensor::cat(&[&neg_second, &first], 3).map_err(run_err)?;
        let straight = x.broadcast_mul(cos).map_err(run_err)?;
        let spun = rotated.broadcast_mul(sin).map_err(run_err)?;
        straight.broadcast_add(&spun).map_err(run_err)
    };
    Ok((rotate(q)?, rotate(k)?))
}

/// The depthwise conv inside the conformer convolution module, with
/// batch norm already folded into its weights (step s7): the regular
/// grouped `Conv1d` on the CPU, the vectorized
/// [`FastDepthwiseConv1d`] on Metal, where the grouped conv would
/// launch one kernel per channel.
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

/// Loads a kernel-1 pointwise conv (`[out, in, 1]` weight) as a plain
/// `Linear`, which skips the conv's im2col buffer and transposes.
fn pointwise_linear(
    vb: &VarBuilder,
    out_channels: usize,
    in_channels: usize,
) -> Result<Linear, TranscribeError> {
    let weight = vb
        .get((out_channels, in_channels, 1), "weight")
        .map_err(weight_err)?
        .squeeze(2)
        .map_err(weight_err)?
        .contiguous_on_metal()
        .map_err(weight_err)?;
    let bias = vb.get(out_channels, "bias").map_err(weight_err)?;
    Ok(Linear::new(weight, Some(bias)))
}

/// The conformer convolution module: pointwise expansion with a GLU,
/// depthwise convolution with folded batch norm, SiLU and the output
/// pointwise linear.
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
    fn load(vb: &VarBuilder, config: &CohereTranscribeConfig) -> Result<Self, TranscribeError> {
        let hidden = config.encoder_hidden_size;
        let kernel = config.conv_kernel_size;
        let padding = kernel.saturating_sub(1) / 2;
        let conv = vb.pp("conv");
        let pointwise1 = pointwise_linear(&conv.pp("pointwise_conv1"), 2 * hidden, hidden)?;
        let dw_vb = conv.pp("depthwise_conv");
        let dw_weight = dw_vb
            .get((hidden, 1, kernel), "weight")
            .map_err(weight_err)?;
        let dw_bias = dw_vb.get(hidden, "bias").map_err(weight_err)?;
        let bn = conv.pp("batch_norm");
        // Batch norm folded into the conv weight/bias once, here;
        // both branches below run the same folded conv.
        let (folded_weight, folded_bias) = fold_batch_norm(
            &dw_weight,
            Some(&dw_bias),
            &bn.get(hidden, "weight").map_err(weight_err)?,
            &bn.get(hidden, "bias").map_err(weight_err)?,
            &bn.get(hidden, "running_mean").map_err(weight_err)?,
            &bn.get(hidden, "running_var").map_err(weight_err)?,
            BATCH_NORM_EPS,
        )
        .map_err(weight_err)?;
        let depthwise = if dw_weight.device().is_metal() {
            DepthwiseConv1d::Fast(
                FastDepthwiseConv1d::new(&folded_weight, Some(&folded_bias), padding)
                    .map_err(weight_err)?,
            )
        } else {
            // The regular grouped conv is faster than the shifted
            // taps on the CPU (measured in the research run).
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
        // already folded into its weights).
        let h = gated
            .transpose(1, 2)
            .map_err(run_err)?
            .contiguous_on_metal()
            .map_err(run_err)?;
        let h = self.depthwise.forward(&h)?;
        let h = h
            .silu()
            .map_err(run_err)?
            .transpose(1, 2)
            .map_err(run_err)?
            .contiguous_on_metal()
            .map_err(run_err)?;
        self.pointwise2.forward(&h).map_err(run_err)
    }
}

fn conv2d_from(
    vb: &VarBuilder,
    out_channels: usize,
    in_per_group: usize,
    kernel: usize,
    groups: usize,
) -> Result<Conv2d, TranscribeError> {
    let weight = vb
        .get((out_channels, in_per_group, kernel, kernel), "weight")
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

/// One FastConformer encoder layer (pre-norm residuals; the two SwiGLU
/// feed-forward blocks add their output scaled by
/// `feed_forward_residual_scale`).
#[derive(Debug)]
struct EncoderLayerNet {
    norm_ff1: Tensor,
    ff1: SwiGlu,
    norm_attn: Tensor,
    attn: RotaryAttention,
    norm_conv: Tensor,
    conv: ConvModule,
    norm_ff2: Tensor,
    ff2: SwiGlu,
}

impl EncoderLayerNet {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &CohereTranscribeConfig,
    ) -> Result<Self, TranscribeError> {
        let hidden = config.encoder_hidden_size;
        let intermediate = config.encoder_intermediate_size;
        Ok(Self {
            norm_ff1: rms_weight_from(
                vb,
                &["norm_feed_forward1", "feed_forward1_norm", "norm_ff1"],
                hidden,
            )?,
            ff1: SwiGlu::load(
                &vb.pp("feed_forward1"),
                &quantized.pp("feed_forward1"),
                hidden,
                intermediate,
            )?,
            norm_attn: rms_weight_from(
                vb,
                &[
                    "norm_self_att",
                    "norm_self_attn",
                    "norm_attn",
                    "self_attn_layer_norm",
                ],
                hidden,
            )?,
            attn: RotaryAttention::load(vb, quantized, config)?,
            norm_conv: rms_weight_from(vb, &["norm_conv", "conv_layer_norm"], hidden)?,
            conv: ConvModule::load(vb, config)?,
            norm_ff2: rms_weight_from(
                vb,
                &["norm_feed_forward2", "feed_forward2_norm", "norm_ff2"],
                hidden,
            )?,
            ff2: SwiGlu::load(
                &vb.pp("feed_forward2"),
                &quantized.pp("feed_forward2"),
                hidden,
                intermediate,
            )?,
        })
    }

    fn forward(
        &self,
        x: &Tensor,
        config: &CohereTranscribeConfig,
        rope_cos: &Tensor,
        rope_sin: &Tensor,
    ) -> Result<Tensor, TranscribeError> {
        let eps = config.rms_norm_eps;
        let scale = config.feed_forward_residual_scale;
        let normed = rms_norm(x, &self.norm_ff1, eps, 2)?;
        let ff = self.ff1.forward(&normed)?;
        let ff_scaled = (ff * scale).map_err(run_err)?;
        let mut h = x.broadcast_add(&ff_scaled).map_err(run_err)?;

        let normed = rms_norm(&h, &self.norm_attn, eps, 2)?;
        let attended = self.attn.forward(&normed, rope_cos, rope_sin)?;
        h = h.broadcast_add(&attended).map_err(run_err)?;

        let normed = rms_norm(&h, &self.norm_conv, eps, 2)?;
        let convolved = self.conv.forward(&normed)?;
        h = h.broadcast_add(&convolved).map_err(run_err)?;

        let normed = rms_norm(&h, &self.norm_ff2, eps, 2)?;
        let ff = self.ff2.forward(&normed)?;
        let ff_scaled = (ff * scale).map_err(run_err)?;
        h.broadcast_add(&ff_scaled).map_err(run_err)
    }
}

/// A stride-2 depthwise 3x3 stage of the subsampler: the regular
/// grouped `Conv2d` on the CPU, the vectorized
/// [`FastDepthwiseConv2dS2K3`] on Metal (step s7).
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

fn depthwise2d_from(vb: &VarBuilder, channels: usize) -> Result<DepthwiseConv2d, TranscribeError> {
    let weight = vb.get((channels, 1, 3, 3), "weight").map_err(weight_err)?;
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

/// The 3-stage depthwise-separable mel subsampler (stride 2 each, SiLU).
#[derive(Debug)]
struct PreEncode {
    conv0: Conv2d,
    conv2: DepthwiseConv2d,
    conv3: Conv2d,
    conv5: DepthwiseConv2d,
    conv6: Conv2d,
    out: QLinear,
    subsampling_channels: usize,
    freq_out: usize,
}

impl PreEncode {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &CohereTranscribeConfig,
    ) -> Result<Self, TranscribeError> {
        let sub = config.subsampling_channels;
        let pre = vb.pp("conv");
        let mut freq = config.n_mels;
        for _ in 0..3 {
            freq = freq.div_ceil(2);
        }
        Ok(Self {
            conv0: conv2d_from(&pre.pp("0"), sub, 1, 3, 1)?,
            conv2: depthwise2d_from(&pre.pp("2"), sub)?,
            conv3: conv2d_from(&pre.pp("3"), sub, sub, 1, 1)?,
            conv5: depthwise2d_from(&pre.pp("5"), sub)?,
            conv6: conv2d_from(&pre.pp("6"), sub, sub, 1, 1)?,
            out: linear_with_optional_bias(
                &vb.pp("out"),
                &quantized.pp("out"),
                config.pre_encode_in_features(),
                config.encoder_hidden_size,
                true,
            )?,
            subsampling_channels: sub,
            freq_out: freq,
        })
    }

    /// `[1, n_mels, T]` mel -> `[1, T_enc, encoder_hidden]`.
    fn forward(&self, mel: &Tensor) -> Result<Tensor, TranscribeError> {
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
            .silu()
            .map_err(run_err)?;
        let x = self.conv2.forward(&x)?;
        let x = self
            .conv3
            .forward(&x)
            .map_err(run_err)?
            .silu()
            .map_err(run_err)?;
        let x = self.conv5.forward(&x)?;
        let x = self
            .conv6
            .forward(&x)
            .map_err(run_err)?
            .silu()
            .map_err(run_err)?;
        // [1, C, T, F] -> [1, T, C * F]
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
                "The subsampled mel width does not match the Cohere config.".to_owned(),
            ));
        }
        let flat = x.reshape((batch, frames, width)).map_err(run_err)?;
        self.out.forward(&flat).map_err(run_err)
    }
}

/// A loaded Cohere Transcribe 2 audio encoder plus modality projector.
/// The decoder and alignment heads follow in the next step.
#[derive(Debug)]
pub struct CohereAudioEncoder {
    config: CohereTranscribeConfig,
    window: Vec<f32>,
    filters: Vec<Vec<f32>>,
    pre_encode: PreEncode,
    layers: Vec<EncoderLayerNet>,
    final_norm: Tensor,
    projector: QLinear,
    device: Device,
}

/// The output of [`CohereAudioEncoder::encode_capturing`]: the projected
/// decoder states plus the intermediate states and mel spectrogram the
/// native word-alignment heads consume (`None` for a layer index the
/// encoder does not reach, which the config validator already rejects).
#[derive(Debug)]
pub struct CohereEncoding {
    /// `[1, T_enc, decoder_hidden_size]` states for cross-attention.
    pub projected: Tensor,
    /// Raw encoder states after `word_timestamp_layer`, if captured.
    pub timestamp_state: Option<Tensor>,
    /// Raw encoder states after `word_boundary_layer`, if captured.
    pub boundary_state: Option<Tensor>,
    /// `[1, n_mels, T_mel]` log-mel spectrogram (10 ms frames).
    pub mel: Tensor,
}

impl CohereAudioEncoder {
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
                "The Cohere model files could not be read.".to_owned(),
            )),
        }
    }

    /// Builds the encoder from already-loaded tensors.
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the config is invalid or the tensors
    /// are missing or do not match it.
    pub fn new(
        vb: &VarBuilder,
        config: &CohereTranscribeConfig,
        device: Device,
    ) -> Result<Self, TranscribeError> {
        Self::new_with_quantized(vb, &QuantizedWeights::default(), config, device)
    }

    /// [`Self::new`] with Q8_0 linears from a streamed CPU load.
    pub(crate) fn new_with_quantized(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &CohereTranscribeConfig,
        device: Device,
    ) -> Result<Self, TranscribeError> {
        config.validate()?;
        let frontend = vb.pp("preprocessor.featurizer");
        let window = frontend
            .get(config.win_length, "window")
            .map_err(weight_err)?
            .to_dtype(DType::F32)
            .map_err(weight_err)?
            .to_vec1::<f32>()
            .map_err(weight_err)?;
        let bins = config.n_fft / 2 + 1;
        let filters = frontend
            .get((1, config.n_mels, bins), "fb")
            .map_err(weight_err)?
            .squeeze(0)
            .map_err(weight_err)?
            .to_dtype(DType::F32)
            .map_err(weight_err)?
            .to_vec2::<f32>()
            .map_err(weight_err)?;
        if window
            .iter()
            .chain(filters.iter().flatten())
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        {
            return Err(model_err(
                "The Cohere audio feature buffers are invalid.".to_owned(),
            ));
        }
        let encoder = vb.pp("encoder");
        let qencoder = quantized.pp("encoder");
        let mut layers: Vec<EncoderLayerNet> = Vec::with_capacity(config.encoder_layers);
        for i in 0..config.encoder_layers {
            layers.push(EncoderLayerNet::load(
                &encoder.pp(format!("layers.{i}")),
                &qencoder.pp(format!("layers.{i}")),
                config,
            )?);
        }
        let projector = projector_from(vb, quantized, config)?;
        Ok(Self {
            config: config.clone(),
            window,
            filters,
            pre_encode: PreEncode::load(
                &encoder.pp("pre_encode"),
                &qencoder.pp("pre_encode"),
                config,
            )?,
            layers,
            final_norm: encoder
                .pp("final_norm")
                .get(config.encoder_hidden_size, "weight")
                .map_err(weight_err)?,
            projector,
            device,
        })
    }

    /// The config this encoder was built from.
    #[must_use]
    pub fn config(&self) -> &CohereTranscribeConfig {
        &self.config
    }

    /// The device the encoder tensors live on.
    #[must_use]
    pub fn device(&self) -> &Device {
        &self.device
    }

    /// Encodes 16 kHz mono samples into decoder-hidden states
    /// `[1, T_enc, decoder_hidden_size]` (80 ms encoder frames). Short
    /// and silent inputs encode to finite states; `cancel` is checked on
    /// entry and between encoder layers.
    ///
    /// # Errors
    /// [`TranscribeError::Cancelled`] when `cancel` is set;
    /// [`TranscribeError::Run`] when the chunk is too long for one pass
    /// or the encode itself fails.
    pub fn encode(
        &self,
        samples_16k: &[f32],
        cancel: &AtomicBool,
    ) -> Result<Tensor, TranscribeError> {
        Ok(self.encode_capturing(samples_16k, cancel)?.projected)
    }

    /// Like [`Self::encode`], but also captures the mel spectrogram
    /// (`[1, n_mels, T_mel]`) and the raw (pre-final-norm) encoder states
    /// after the configured word-timestamp and word-boundary layers, for
    /// the native `aux_ctc` alignment heads.
    ///
    /// # Errors
    /// Same as [`Self::encode`].
    pub fn encode_capturing(
        &self,
        samples_16k: &[f32],
        cancel: &AtomicBool,
    ) -> Result<CohereEncoding, TranscribeError> {
        check_cancel(cancel)?;
        self.config.check_window(samples_16k.len())?;
        let mel = crate::mel::log_mel_cohere(
            samples_16k,
            &self.window,
            &self.filters,
            self.config.pre_emphasis,
            1e-5,
        );
        if mel.len() != self.config.n_mels || mel.iter().any(|row| row.is_empty()) {
            return Err(TranscribeError::Run(
                "Couldn't build the Cohere audio features.".to_owned(),
            ));
        }
        let frames = mel.first().map_or(0, Vec::len);
        let mut flat: Vec<f32> = Vec::with_capacity(self.config.n_mels.saturating_mul(frames));
        for row in &mel {
            flat.extend(row.iter().take(frames).copied());
        }
        let compute_dtype = self.final_norm.dtype();
        let mel_tensor = Tensor::from_vec(flat, (1, self.config.n_mels, frames), &self.device)
            .map_err(run_err)?
            .to_dtype(compute_dtype)
            .map_err(run_err)?;
        check_cancel(cancel)?;
        let mut x = self.pre_encode.forward(&mel_tensor)?;
        let frames_enc = x.dims().get(1).copied().unwrap_or(0);
        if frames_enc == 0 {
            return Err(TranscribeError::Run(
                "The Cohere audio encoder produced no frames.".to_owned(),
            ));
        }
        // One rotary table for the whole chunk, shared by every layer
        // (was rebuilt per layer).
        let (rope_cos, rope_sin) = build_rope_cache(
            frames_enc,
            self.config.encoder_head_dim(),
            self.config.rope_theta,
            compute_dtype,
            &self.device,
        )?;
        let mut timestamp_state: Option<Tensor> = None;
        let mut boundary_state: Option<Tensor> = None;
        for (index, layer) in self.layers.iter().enumerate() {
            check_cancel(cancel)?;
            x = layer.forward(&x, &self.config, &rope_cos, &rope_sin)?;
            if index == self.config.word_timestamp_layer {
                timestamp_state = Some(x.clone());
            }
            if index == self.config.word_boundary_layer {
                boundary_state = Some(x.clone());
            }
        }
        check_cancel(cancel)?;
        let mel_capture = mel_tensor.clone();
        x = rms_norm(&x, &self.final_norm, self.config.rms_norm_eps, 2)?;
        let projected = self.projector.forward(&x).map_err(run_err)?;
        check_cancel(cancel)?;
        let projected = sanitize_output(projected, frames_enc, self.config.decoder_hidden_size)?;
        Ok(CohereEncoding {
            projected,
            timestamp_state,
            boundary_state,
            mel: mel_capture,
        })
    }

    /// Alias for [`Self::encode`].
    ///
    /// # Errors
    /// Same as [`Self::encode`].
    pub fn forward(
        &self,
        samples_16k: &[f32],
        cancel: &AtomicBool,
    ) -> Result<Tensor, TranscribeError> {
        self.encode(samples_16k, cancel)
    }
}

/// Replaces any non-finite output value with 0 so hostile audio can never
/// emit NaNs downstream. On Metal that check would need a GPU-to-CPU
/// round trip on every chunk, so the tensor goes through as-is there
/// (step s7); the CPU path still scans and cleans.
fn sanitize_output(tensor: Tensor, frames: usize, width: usize) -> Result<Tensor, TranscribeError> {
    let dims = tensor.dims();
    if dims != [1, frames, width] {
        return Err(model_err(
            "The Cohere encoder output does not match the config.".to_owned(),
        ));
    }
    if tensor.device().is_metal() {
        return Ok(tensor);
    }
    let orig_dtype = tensor.dtype();
    let f32_tensor = if orig_dtype == DType::F32 {
        tensor.clone()
    } else {
        tensor.to_dtype(DType::F32).map_err(run_err)?
    };
    let mut values = f32_tensor
        .reshape((frames.saturating_mul(width),))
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
    Tensor::from_vec(values, (1, frames, width), tensor.device())
        .map_err(run_err)?
        .to_dtype(orig_dtype)
        .map_err(run_err)
}

/// The modality projector (`encoder_bridge`): encoder-hidden ->
/// decoder-hidden, bias-free in the published checkpoints.
fn projector_from(
    vb: &VarBuilder,
    quantized: &QuantizedWeights,
    config: &CohereTranscribeConfig,
) -> Result<QLinear, TranscribeError> {
    for name in [
        "transf_decoder._decoder.encoder_bridge",
        "transf_decoder.encoder_bridge",
        "encoder_bridge",
        "modality_projector",
        "projector",
    ] {
        // Under Q8 the weight may live only in the quantized map.
        if vb.pp(name).contains_tensor("weight") || quantized.pp(name).get("weight").is_some() {
            return linear_with_optional_bias(
                &vb.pp(name),
                &quantized.pp(name),
                config.encoder_hidden_size,
                config.decoder_hidden_size,
                false,
            );
        }
    }
    Err(model_err(
        "The Cohere weights do not match the config: the encoder projector is missing.".to_owned(),
    ))
}

fn load_inner(model_dir: &Path, use_metal: bool) -> Result<CohereAudioEncoder, TranscribeError> {
    let config_text =
        String::from_utf8(read_model_json(model_dir, "config.json", MAX_CONFIG_BYTES)?)
            .map_err(weight_err)?;
    let config = CohereTranscribeConfig::parse(&config_text)?;
    let device = strict_device(use_metal)?;
    // This entry point has no selected model id, so the published Full
    // dimensions (hidden 1280 across 48 layers, against Nano's 768 across
    // 24) pick that checkpoint's registered resident bound; anything else
    // is bounded as Nano.
    let id = if config.encoder_hidden_size >= 1280 && config.encoder_layers >= 48 {
        crate::ModelId::CohereTranscribe2
    } else {
        crate::ModelId::CohereTranscribe2Nano
    };
    let dtype = cohere_compute_dtype(id, device.is_metal());
    let options = options_for_model(id, dtype, &device);
    let (vb, quantized) = load_registered_weights_with_options(id, model_dir, options, &device)?
        .into_parts(dtype, &device)?;
    CohereAudioEncoder::new_with_quantized(&vb, &QuantizedWeights::new(quantized), &config, device)
}

#[cfg(test)]
#[test]
fn m101_t5a_zero_sublayers_preserve_residual() {
    let config = CohereTranscribeConfig {
        encoder_hidden_size: 4,
        encoder_attention_heads: 1,
        encoder_intermediate_size: 8,
        ..super::config::nano_config()
    };
    let vb = VarBuilder::zeros(DType::F32, &Device::Cpu);
    let layer = EncoderLayerNet::load(&vb, &QuantizedWeights::default(), &config).unwrap();
    let input = Tensor::new(&[[[1f32, -2., 3., 4.], [2., 0., -1., 6.]]], &Device::Cpu).unwrap();
    let (rope_cos, rope_sin) = build_rope_cache(
        2,
        config.encoder_head_dim(),
        config.rope_theta,
        DType::F32,
        &Device::Cpu,
    )
    .unwrap();
    let residual = layer
        .forward(&input, &config, &rope_cos, &rope_sin)
        .unwrap();
    assert_eq!(
        residual.to_vec3::<f32>().unwrap(),
        input.to_vec3::<f32>().unwrap()
    );
    let gain = Tensor::ones(4, DType::F32, &Device::Cpu).unwrap();
    let normalized = rms_norm(&residual, &gain, config.rms_norm_eps, 2).unwrap();
    let values = normalized.to_vec3::<f32>().unwrap();
    assert!((values[0][0][0] - 1.0 / 7.5f32.sqrt()).abs() < 1e-6);
}

#[cfg(test)]
#[test]
fn m101_t5a_subsampling_uses_time_first_and_channel_major_frequency() {
    let device = &Device::Cpu;
    let conv = |weights: &[f32], shape: (usize, usize, usize, usize), stride, padding, groups| {
        Conv2d::new(
            Tensor::from_slice(weights, shape, device).unwrap(),
            None,
            Conv2dConfig {
                stride,
                padding,
                groups,
                ..Default::default()
            },
        )
    };
    // Channel 0 selects the next time frame; channel 1 the next frequency
    // bin. The later stages select the center and preserve the channels.
    let mut asymmetric = [0f32; 18];
    asymmetric[7] = 1.0;
    asymmetric[9 + 5] = 1.0;
    let mut depthwise = [0f32; 18];
    depthwise[4] = 1.0;
    depthwise[13] = 1.0;
    let identity = [1f32, 0., 0., 1.];
    let pre = PreEncode {
        conv0: conv(&asymmetric, (2, 1, 3, 3), 2, 1, 1),
        conv2: DepthwiseConv2d::Candle(conv(&depthwise, (2, 1, 3, 3), 2, 1, 2)),
        conv3: conv(&identity, (2, 2, 1, 1), 1, 0, 1),
        conv5: DepthwiseConv2d::Candle(conv(&depthwise, (2, 1, 3, 3), 2, 1, 2)),
        conv6: conv(&identity, (2, 2, 1, 1), 1, 0, 1),
        out: QLinear::dense(Tensor::eye(4, DType::F32, device).unwrap(), None),
        subsampling_channels: 2,
        freq_out: 2,
    };
    let mel: Vec<f32> = (0..16)
        .flat_map(|f| (0..16).map(move |t| (16 * t + f + 1) as f32 / 100.0))
        .collect();
    let mel = Tensor::from_vec(mel, (1, 16, 16), device).unwrap();
    let actual = pre.forward(&mel).unwrap().to_vec3::<f32>().unwrap();
    let silu = |x: f32| x / (1.0 + (-x).exp());
    // At t=0, the four projected entries select (t,f) =
    // (1,0), (1,8), (0,1), (0,9); at t=8 add eight time frames.
    for (row, expected) in actual[0]
        .iter()
        .zip([[0.17, 0.25, 0.02, 0.10], [1.45, 1.53, 1.30, 1.38]])
    {
        for (&value, input) in row.iter().zip(expected) {
            assert!(
                (value - silu(silu(silu(input)))).abs() < 1e-6,
                "{value}, {input}"
            );
        }
    }
    assert_eq!(actual[0].len(), 2);
}

#[test]
fn m107_s7_only_nano_on_metal_uses_bf16() {
    use crate::ModelId::{CohereTranscribe2 as Full, CohereTranscribe2Nano as Nano};

    assert_eq!(cohere_compute_dtype(Full, true), DType::F32);
    assert_eq!(cohere_compute_dtype(Full, false), DType::F32);
    assert_eq!(cohere_compute_dtype(Nano, true), DType::BF16);
    assert_eq!(cohere_compute_dtype(Nano, false), DType::F32);
}

#[test]
fn m107_s7_rms_norm_bf16_matches_f32_reference() {
    // With BF16 activations the variance must be computed in F32
    // (eps = 2^-32 underflows in BF16); the result, read back in F32,
    // matches the pure-F32 computation to BF16 rounding.
    let device = Device::Cpu;
    let values = [1f32, -2., 3., 4., 0.5, -0.25, 8., -8.];
    let x_f32 = Tensor::from_slice(&values, (1, 2, 4), &device).unwrap();
    let x_bf16 = x_f32.to_dtype(DType::BF16).unwrap();
    let gain = Tensor::ones(4, DType::F32, &device).unwrap();
    let gain_bf16 = gain.to_dtype(DType::BF16).unwrap();
    let eps = 2f64.powi(-32);
    let expected = rms_norm(&x_f32, &gain, eps, 2).unwrap();
    let actual = rms_norm(&x_bf16, &gain_bf16, eps, 2)
        .unwrap()
        .to_dtype(DType::F32)
        .unwrap();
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
    assert!(max_diff < 0.02, "max_diff={max_diff}");
}
