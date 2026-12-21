//! Whisper on `candle-core`/`candle-nn` with an incremental decoder.
//!
//! The decoder feeds the prompt once and then one token per step. Self-
//! attention keeps its past keys and values, cross-attention keeps its
//! keys and values projected and reshaped once per chunk, and the
//! vocabulary head runs on the last hidden row only. Weights are F32 on
//! the CPU and F16 on Metal; the compute dtype follows the weights.
//! The registry may pick Q8_0 on the CPU instead (step s6: base.en
//! and small.en only, never tiny.en), streamed in while loading;
//! see [`WhisperPrecision::Q8`].

use candle_core::{DType, Device, IndexOp, Result, Tensor};
use candle_nn::{Conv1d, Conv1dConfig, Embedding, LayerNorm, Module, VarBuilder};

use crate::device::MetalLayout;
use crate::qlinear::{QLinear, QuantizedWeights};

use super::config::WhisperConfig;

/// Which dtype the weights are stored and computed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhisperPrecision {
    /// Full precision, used on the CPU.
    F32,
    /// Half precision, used on Metal where it is much faster.
    F16,
    /// Q8_0 linear weights on the CPU (F32 compute), for the models
    /// the registry allows; embeddings and convolutions stay dense.
    Q8,
}

impl WhisperPrecision {
    /// The precision for a compute device: F16 on Metal, F32 elsewhere.
    #[must_use]
    pub fn for_device(device: &Device) -> Self {
        if device.is_metal() {
            Self::F16
        } else {
            Self::F32
        }
    }

    /// The candle dtype the dense tensors (and the compute) use.
    #[must_use]
    pub const fn compute_dtype(self) -> DType {
        match self {
            Self::F32 | Self::Q8 => DType::F32,
            Self::F16 => DType::F16,
        }
    }
}

fn linear(
    in_dim: usize,
    out_dim: usize,
    bias: bool,
    vb: &VarBuilder,
    quantized: &QuantizedWeights,
) -> Result<QLinear> {
    QLinear::load(vb, quantized, in_dim, out_dim, bias)
}

fn conv1d(
    in_channels: usize,
    out_channels: usize,
    kernel_size: usize,
    config: Conv1dConfig,
    vb: VarBuilder,
) -> Result<Conv1d> {
    let weight = vb.get((out_channels, in_channels, kernel_size), "weight")?;
    let bias = vb.get(out_channels, "bias")?;
    Ok(Conv1d::new(weight, Some(bias), config))
}

fn layer_norm(size: usize, vb: VarBuilder) -> Result<LayerNorm> {
    let weight = vb.get(size, "weight")?;
    let bias = vb.get(size, "bias")?;
    Ok(LayerNorm::new(weight, bias, 1e-5))
}

/// Multi-head attention with the two caches the decoder needs. One cache
/// slot serves either purpose, never both: encoder blocks never cache,
/// decoder self-attention grows its cache by the new tokens, and decoder
/// cross-attention fills its cache from the encoder output once.
struct MultiHeadAttention {
    query: QLinear,
    key: QLinear,
    value: QLinear,
    out: QLinear,
    n_head: usize,
    head_dim: usize,
    /// `head_dim^-0.25`, applied to both queries and keys like upstream.
    scale: f64,
    /// Self-attention: `(keys, values)` shaped `[B, H, T_so_far, D]`.
    /// Cross-attention: `(keys transposed to [B, H, D, T_enc], values)`.
    kv_cache: Option<(Tensor, Tensor)>,
}

impl MultiHeadAttention {
    fn load(
        n_state: usize,
        n_head: usize,
        vb: VarBuilder,
        quantized: &QuantizedWeights,
    ) -> Result<Self> {
        let head_dim = n_state / n_head;
        Ok(Self {
            query: linear(
                n_state,
                n_state,
                true,
                &vb.pp("q_proj"),
                &quantized.pp("q_proj"),
            )?,
            value: linear(
                n_state,
                n_state,
                true,
                &vb.pp("v_proj"),
                &quantized.pp("v_proj"),
            )?,
            key: linear(
                n_state,
                n_state,
                false,
                &vb.pp("k_proj"),
                &quantized.pp("k_proj"),
            )?,
            out: linear(
                n_state,
                n_state,
                true,
                &vb.pp("out_proj"),
                &quantized.pp("out_proj"),
            )?,
            n_head,
            head_dim,
            scale: (head_dim as f64).powf(-0.25),
            kv_cache: None,
        })
    }

    /// `[B, T, n_head * head_dim]` to `[B, n_head, T, head_dim]`.
    fn reshape_heads(&self, x: &Tensor) -> Result<Tensor> {
        let (b, t, _) = x.dims3()?;
        x.reshape((b, t, self.n_head, self.head_dim))?
            .transpose(1, 2)?
            .contiguous_on_metal()
    }

    /// Shared tail of every attention flavour: softmax over
    /// `q_scaled @ k_t_scaled`, mix the values, merge the heads and run
    /// the output projection. Keys arrive transposed to `[B, H, D, T_kv]`.
    fn attention_output(
        &self,
        q_scaled: &Tensor,
        k_t_scaled: &Tensor,
        v: &Tensor,
    ) -> Result<Tensor> {
        let (b, _, t, _) = q_scaled.dims4()?;
        let qk = q_scaled.matmul(k_t_scaled)?;
        let w = candle_nn::ops::softmax_last_dim(&qk)?;
        let merged = w.matmul(v)?.transpose(1, 2)?.contiguous()?.reshape((
            b,
            t,
            self.n_head * self.head_dim,
        ))?;
        self.out.forward(&merged)
    }

    /// Encoder self-attention over the full sequence (no cache). Queries
    /// and keys are scaled before the matmul, as upstream does.
    fn forward_encoder(&self, x: &Tensor) -> Result<Tensor> {
        let q = (self.reshape_heads(&self.query.forward(x)?)? * self.scale)?;
        let k = self.reshape_heads(&self.key.forward(x)?)?;
        let v = self.reshape_heads(&self.value.forward(x)?)?;
        let k_t = (k.transpose(2, 3)?.contiguous_on_metal()? * self.scale)?;
        self.attention_output(&q, &k_t, &v)
    }

    /// Decoder self-attention: appends this step's keys/values to the
    /// cache. `x` holds `t_new` fresh rows (the prompt on the first call,
    /// one token afterwards); `flush_cache` starts a new chunk.
    fn forward_decoder_self(
        &mut self,
        x: &Tensor,
        mask: Option<&Tensor>,
        flush_cache: bool,
    ) -> Result<Tensor> {
        if flush_cache {
            self.kv_cache = None;
        }
        let (b, t_new, _) = x.dims3()?;
        let q = self.reshape_heads(&self.query.forward(x)?)?;
        let k_new = self.reshape_heads(&self.key.forward(x)?)?;
        let v_new = self.reshape_heads(&self.value.forward(x)?)?;
        let (k, v) = match self.kv_cache.take() {
            Some((prev_k, prev_v)) => (
                Tensor::cat(&[&prev_k, &k_new], 2)?,
                Tensor::cat(&[&prev_v, &v_new], 2)?,
            ),
            None => (k_new, v_new),
        };
        // Scaling the scores by `scale * scale` equals scaling both
        // queries and keys, without touching the cached keys each step.
        let mut qk =
            (q.matmul(&k.transpose(2, 3)?.contiguous_on_metal()?)? * (self.scale * self.scale))?;
        if t_new > 1
            && let Some(mask) = mask
        {
            // The mask only applies to the prompt pass, where queries and
            // keys line up with its top-left corner.
            let mask = mask.i((0..t_new, 0..t_new))?;
            qk = qk.broadcast_add(&mask)?;
        }
        let w = candle_nn::ops::softmax_last_dim(&qk)?;
        let merged = w.matmul(&v)?.transpose(1, 2)?.contiguous()?.reshape((
            b,
            t_new,
            self.n_head * self.head_dim,
        ))?;
        self.kv_cache = Some((k, v));
        self.out.forward(&merged)
    }

    /// Decoder cross-attention: projects and reshapes the encoder output
    /// into the cache on the first call of a chunk, then only the new
    /// query rows are projected.
    fn forward_decoder_cross(
        &mut self,
        x: &Tensor,
        xa: &Tensor,
        flush_cache: bool,
    ) -> Result<Tensor> {
        if flush_cache {
            self.kv_cache = None;
        }
        let (b, t_new, _) = x.dims3()?;
        let q = self.reshape_heads(&self.query.forward(x)?)?;
        if self.kv_cache.is_none() {
            let k_t = self
                .reshape_heads(&self.key.forward(xa)?)?
                .transpose(2, 3)?
                .contiguous_on_metal()?;
            let v = self.reshape_heads(&self.value.forward(xa)?)?;
            self.kv_cache = Some((k_t, v));
        }
        let (k_t, v) = self
            .kv_cache
            .as_ref()
            .ok_or_else(|| candle_core::Error::Msg("missing cross-attention cache".to_owned()))?;
        // Score scaling (see the self-attention path) leaves the cached
        // encoder keys untouched across steps.
        let qk = (q.matmul(k_t)? * (self.scale * self.scale))?;
        let w = candle_nn::ops::softmax_last_dim(&qk)?;
        let merged = w.matmul(v)?.transpose(1, 2)?.contiguous()?.reshape((
            b,
            t_new,
            self.n_head * self.head_dim,
        ))?;
        self.out.forward(&merged)
    }

    fn reset_kv_cache(&mut self) {
        self.kv_cache = None;
    }
}

struct ResidualAttentionBlock {
    attn: MultiHeadAttention,
    attn_ln: LayerNorm,
    cross_attn: Option<(MultiHeadAttention, LayerNorm)>,
    mlp_linear1: QLinear,
    mlp_linear2: QLinear,
    mlp_ln: LayerNorm,
}

impl ResidualAttentionBlock {
    fn load(
        n_state: usize,
        n_head: usize,
        ffn_dim: usize,
        cross: bool,
        vb: VarBuilder,
        quantized: &QuantizedWeights,
    ) -> Result<Self> {
        let cross_attn = if cross {
            Some((
                MultiHeadAttention::load(
                    n_state,
                    n_head,
                    vb.pp("encoder_attn"),
                    &quantized.pp("encoder_attn"),
                )?,
                layer_norm(n_state, vb.pp("encoder_attn_layer_norm"))?,
            ))
        } else {
            None
        };
        Ok(Self {
            attn: MultiHeadAttention::load(
                n_state,
                n_head,
                vb.pp("self_attn"),
                &quantized.pp("self_attn"),
            )?,
            attn_ln: layer_norm(n_state, vb.pp("self_attn_layer_norm"))?,
            cross_attn,
            mlp_linear1: linear(n_state, ffn_dim, true, &vb.pp("fc1"), &quantized.pp("fc1"))?,
            mlp_linear2: linear(ffn_dim, n_state, true, &vb.pp("fc2"), &quantized.pp("fc2"))?,
            mlp_ln: layer_norm(n_state, vb.pp("final_layer_norm"))?,
        })
    }

    fn forward_encoder(&self, x: &Tensor) -> Result<Tensor> {
        let x = (x + self.attn.forward_encoder(&self.attn_ln.forward(x)?)?)?;
        let mlp = self.mlp_linear2.forward(
            &self
                .mlp_linear1
                .forward(&self.mlp_ln.forward(&x)?)?
                .gelu()?,
        )?;
        &x + mlp
    }

    fn forward_decoder(
        &mut self,
        x: &Tensor,
        xa: &Tensor,
        mask: Option<&Tensor>,
        flush_kv_cache: bool,
    ) -> Result<Tensor> {
        let mut x = (x + self.attn.forward_decoder_self(
            &self.attn_ln.forward(x)?,
            mask,
            flush_kv_cache,
        )?)?;
        if let Some((cross, ln)) = &mut self.cross_attn {
            let xa_out = cross.forward_decoder_cross(&ln.forward(&x)?, xa, flush_kv_cache)?;
            x = (&x + xa_out)?;
        }
        let mlp = self.mlp_linear2.forward(
            &self
                .mlp_linear1
                .forward(&self.mlp_ln.forward(&x)?)?
                .gelu()?,
        )?;
        &x + mlp
    }

    fn reset_kv_cache(&mut self) {
        self.attn.reset_kv_cache();
        if let Some((cross, _)) = &mut self.cross_attn {
            cross.reset_kv_cache();
        }
    }
}

/// Sinusoidal positions matching upstream Whisper, computed in F32 and
/// then cast to the compute dtype.
fn sinusoids(length: usize, channels: usize, dtype: DType, device: &Device) -> Result<Tensor> {
    let max_timescale = 10_000f32;
    let log_timescale_increment = max_timescale.ln() / (channels / 2 - 1) as f32;
    let inv_timescales: Vec<f32> = (0..channels / 2)
        .map(|i| (i as f32 * (-log_timescale_increment)).exp())
        .collect();
    let inv_timescales = Tensor::new(inv_timescales.as_slice(), device)?.unsqueeze(0)?;
    let arange = Tensor::arange(0, length as u32, device)?
        .to_dtype(DType::F32)?
        .unsqueeze(1)?;
    let shape = (length, channels / 2);
    let scaled_time = (arange.broadcast_as(shape)? * inv_timescales.broadcast_as(shape)?)?;
    Tensor::cat(&[scaled_time.sin()?, scaled_time.cos()?], 1)?.to_dtype(dtype)
}

/// The Whisper audio encoder: two convolutions, sinusoidal positions,
/// then the transformer blocks.
pub struct AudioEncoder {
    conv1: Conv1d,
    conv2: Conv1d,
    positional_embedding: Tensor,
    blocks: Vec<ResidualAttentionBlock>,
    ln_post: LayerNorm,
}

impl AudioEncoder {
    fn load(
        vb: VarBuilder,
        quantized: &QuantizedWeights,
        cfg: &WhisperConfig,
        precision: WhisperPrecision,
    ) -> Result<Self> {
        let conv1_cfg = Conv1dConfig {
            padding: 1,
            stride: 1,
            groups: 1,
            dilation: 1,
            cudnn_fwd_algo: None,
        };
        let conv2_cfg = Conv1dConfig {
            padding: 1,
            stride: 2,
            groups: 1,
            dilation: 1,
            cudnn_fwd_algo: None,
        };
        let blocks = (0..cfg.encoder_layers)
            .map(|i| {
                ResidualAttentionBlock::load(
                    cfg.d_model,
                    cfg.encoder_attention_heads,
                    cfg.encoder_ffn_dim,
                    false,
                    vb.pp(format!("layers.{i}")),
                    &quantized.pp(format!("layers.{i}")),
                )
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            conv1: conv1d(cfg.num_mel_bins, cfg.d_model, 3, conv1_cfg, vb.pp("conv1"))?,
            conv2: conv1d(cfg.d_model, cfg.d_model, 3, conv2_cfg, vb.pp("conv2"))?,
            positional_embedding: sinusoids(
                cfg.max_source_positions,
                cfg.d_model,
                precision.compute_dtype(),
                vb.device(),
            )?,
            blocks,
            ln_post: layer_norm(cfg.d_model, vb.pp("layer_norm"))?,
        })
    }

    /// Runs the encoder over one mel window `[B, num_mel_bins, frames]`.
    pub fn forward(&self, x: &Tensor) -> Result<Tensor> {
        let x = self.conv1.forward(x)?.gelu()?;
        let x = self.conv2.forward(&x)?.gelu()?;
        let x = x.transpose(1, 2)?.contiguous_on_metal()?;
        let (_, seq_len, _) = x.dims3()?;
        let positional = self.positional_embedding.narrow(0, 0, seq_len)?;
        let mut x = x.broadcast_add(&positional)?;
        for block in &self.blocks {
            x = block.forward_encoder(&x)?;
        }
        self.ln_post.forward(&x)
    }
}

/// The Whisper text decoder with incremental decoding. Feed the prompt
/// with `past_len == 0`, then one token at a time; each call returns the
/// hidden rows for the tokens it was given.
pub struct TextDecoder {
    token_embedding: Embedding,
    /// Token embeddings transposed to `[d_model, vocab]` for the output
    /// projection (tied weights), packed on Metal where matmul needs it.
    /// Stays dense even under Q8 (step s6): quantizing this head moved
    /// small.en's sample C word onsets out of tolerance, while the
    /// transformer linears alone kept its tokens and onsets exact.
    embed_t: Tensor,
    positional_embedding: Tensor,
    blocks: Vec<ResidualAttentionBlock>,
    ln: LayerNorm,
    mask: Tensor,
}

impl TextDecoder {
    fn load(
        vb: VarBuilder,
        quantized: &QuantizedWeights,
        cfg: &WhisperConfig,
        precision: WhisperPrecision,
    ) -> Result<Self> {
        let token_embedding =
            candle_nn::embedding(cfg.vocab_size, cfg.d_model, vb.pp("embed_tokens"))?;
        // The transposed table is packed on Metal, where matmul
        // needs contiguous strides; on the CPU it stays a view.
        let embed_t = token_embedding
            .embeddings()
            .transpose(0, 1)?
            .contiguous_on_metal()?;
        let blocks = (0..cfg.decoder_layers)
            .map(|i| {
                ResidualAttentionBlock::load(
                    cfg.d_model,
                    cfg.decoder_attention_heads,
                    cfg.decoder_ffn_dim,
                    true,
                    vb.pp(format!("layers.{i}")),
                    &quantized.pp(format!("layers.{i}")),
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let n_ctx = cfg.max_target_positions;
        let mask: Vec<f32> = (0..n_ctx)
            .flat_map(|i| (0..n_ctx).map(move |j| if j > i { f32::NEG_INFINITY } else { 0.0 }))
            .collect();
        let mask = Tensor::from_vec(mask, (n_ctx, n_ctx), vb.device())?
            .to_dtype(precision.compute_dtype())?;
        Ok(Self {
            token_embedding,
            embed_t,
            positional_embedding: vb.get((n_ctx, cfg.d_model), "embed_positions.weight")?,
            blocks,
            ln: layer_norm(cfg.d_model, vb.pp("layer_norm"))?,
            mask,
        })
    }

    /// One decoding step over `x` (`[1, t_new]` token ids) starting at
    /// sequence offset `past_len`. The first call of a chunk passes
    /// `flush_kv_cache == true` with `past_len == 0`.
    pub fn forward_step(
        &mut self,
        x: &Tensor,
        xa: &Tensor,
        past_len: usize,
        flush_kv_cache: bool,
    ) -> Result<Tensor> {
        let t_new = x.dim(1)?;
        let token_emb = self.token_embedding.forward(x)?;
        let pos_emb = self.positional_embedding.narrow(0, past_len, t_new)?;
        let mut h = token_emb.broadcast_add(&pos_emb)?;
        let mask = if t_new > 1 { Some(&self.mask) } else { None };
        for block in &mut self.blocks {
            h = block.forward_decoder(&h, xa, mask, flush_kv_cache)?;
        }
        self.ln.forward(&h)
    }

    /// Projects one hidden row `[1, 1, d_model]` to vocabulary logits as
    /// a host vector in F32.
    pub fn project_single(&self, hidden_row: &Tensor) -> Result<Vec<f32>> {
        let flat = hidden_row.squeeze(1)?;
        flat.matmul(&self.embed_t)?
            .squeeze(0)?
            .to_dtype(DType::F32)?
            .to_vec1::<f32>()
    }

    /// Drops every cached key/value, including cross-attention.
    pub fn reset_kv_cache(&mut self) {
        for block in &mut self.blocks {
            block.reset_kv_cache();
        }
    }
}

/// A loaded Whisper model: encoder plus incremental decoder.
pub struct FastWhisper {
    /// The audio encoder.
    pub encoder: AudioEncoder,
    /// The incremental text decoder.
    pub decoder: TextDecoder,
    /// Longest target sequence the decoder positions support.
    pub max_target_positions: usize,
    /// The precision the weights were loaded in.
    pub precision: WhisperPrecision,
}

impl FastWhisper {
    /// Loads under the `model` prefix of `vb`, all dense.
    pub fn load(vb: &VarBuilder, cfg: &WhisperConfig, precision: WhisperPrecision) -> Result<Self> {
        Self::load_with_quantized(vb, &QuantizedWeights::default(), cfg, precision)
    }

    /// Loads under the `model` prefix of `vb`, taking any Q8_0
    /// linears the streaming loader produced in `quantized`
    /// (keyed by full tensor name, so it is walked from the root).
    pub(crate) fn load_with_quantized(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        cfg: &WhisperConfig,
        precision: WhisperPrecision,
    ) -> Result<Self> {
        let vb = vb.pp("model");
        let quantized = quantized.pp("model");
        Ok(Self {
            encoder: AudioEncoder::load(
                vb.pp("encoder"),
                &quantized.pp("encoder"),
                cfg,
                precision,
            )?,
            decoder: TextDecoder::load(vb.pp("decoder"), &quantized.pp("decoder"), cfg, precision)?,
            max_target_positions: cfg.max_target_positions,
            precision,
        })
    }

    /// Drops every decoder cache so the next chunk starts clean.
    pub fn reset_kv_cache(&mut self) {
        self.decoder.reset_kv_cache();
    }
}
