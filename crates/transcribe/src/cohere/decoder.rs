//! The Cohere Transcribe 2 autoregressive decoder on candle, its greedy
//! decoding loop, the native (`aux_ctc`) word-alignment heads, and the
//! [`CohereTranscriber`] that ties encoder, decoder and tokenizer together.
//!
//! Architecture and tensor names follow the published checkpoints verified
//! in the t0 spike (`docs/testing/m101-t0-transcription-findings.md`):
//! decoder hidden 1024 (8 heads, 4 grouped-query KV heads, `head_dim`
//! 128), cross-attention with 8 KV heads, bias-free SwiGLU feed-forward
//! blocks (intermediate 3072), RMSNorm `qk_norm`, rotary embeddings
//! (`rope_theta` 10000), tied embeddings
//! (`embedding.token_embedding.weight`, also the output projection), and
//! `final_norm`. Per-layer tensor counts in the published files (18 per
//! layer: 6 per attention including q/k norms, 3 feed-forward, 3 residual
//! norms) match this layout. Self-attention keeps an incremental KV cache
//! and cross-attention K/V are precomputed once per chunk.
//!
//! Word times come from Cohere's native alignment heads over the encoder
//! states (`aux_ctc.heads.<layer>` CTC logits plus the dilated-conv
//! `aux_ctc.boundary_head` at 10 ms resolution), forced-aligned to the
//! decoded words. When the runtime alignment is unusable, words fall back
//! to monotonic proportional spans over the
//! chunk, so hostile audio can never hang or produce backwards times.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{DType, Device, Tensor};
use candle_nn::{Conv1d, Conv1dConfig, GroupNorm, Module, VarBuilder};
use coursecraft_course::TranscriptWord;
use tokenizers::{NormalizedString, Tokenizer};

use crate::TranscribeError;
use crate::device::{MetalLayout, strict_device};
use crate::qlinear::{QLinear, QuantizedWeights};
use crate::safetensors_safe::{
    load_registered_weights_with_options, options_for_model, read_model_json,
};

use super::config::{CohereTranscribeConfig, MAX_CONFIG_BYTES};
use super::encoder::{
    CohereAudioEncoder, build_rope_cache, cohere_compute_dtype, linear_with_optional_bias, rms_norm,
};

/// Hard cap on generated tokens per chunk, whatever the model says.
pub const MAX_DECODE_TOKENS: usize = 1024;
/// Longest repeating n-gram the loop guard watches for.
pub const MAX_REPEAT_NGRAM: usize = 8;
/// How many consecutive repeats of an n-gram end the chunk.
pub const REPEAT_LIMIT: usize = 4;
/// Upper bound on a `tokenizer.json` we will read.
pub const MAX_TOKENIZER_BYTES: u64 = 16 * 1024 * 1024;

fn model_err(msg: String) -> TranscribeError {
    TranscribeError::Model(msg)
}

fn weight_err(e: impl std::fmt::Display) -> TranscribeError {
    model_err(format!("The Cohere weights do not match the config: {e}"))
}

fn run_err(e: impl std::fmt::Display) -> TranscribeError {
    TranscribeError::Run(format!("Cohere decoding failed: {e}"))
}

fn clamp_prob(p: f32) -> f32 {
    if p.is_finite() {
        p.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// If the tail of `tokens` is an n-gram (`1..=MAX_REPEAT_NGRAM`) repeated at
/// least `REPEAT_LIMIT` times consecutively, returns the length to truncate
/// back to (keeping one copy of the pattern).
#[must_use]
pub fn repetition_truncation(tokens: &[u32]) -> Option<usize> {
    for n in 1..=MAX_REPEAT_NGRAM {
        let block = n * REPEAT_LIMIT;
        if tokens.len() < block {
            continue;
        }
        let tail = &tokens[tokens.len() - block..];
        let pattern = &tail[..n];
        if (0..REPEAT_LIMIT).all(|r| &tail[r * n..(r + 1) * n] == pattern) {
            return Some(tokens.len() - block + n);
        }
    }
    None
}

/// Stable softmax probabilities for one logit row (hostile values included).
fn softmax(logits: &[f32]) -> Vec<f32> {
    if logits.is_empty() {
        return Vec::new();
    }
    let max = logits
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(f32::NEG_INFINITY, f32::max);
    if !max.is_finite() {
        return vec![0.0; logits.len()];
    }
    let mut out: Vec<f32> = logits
        .iter()
        .map(|&v| if v.is_finite() { (v - max).exp() } else { 0.0 })
        .collect();
    let sum: f32 = out.iter().sum();
    if sum > 0.0 && sum.is_finite() {
        for v in &mut out {
            *v /= sum;
        }
    }
    out
}

fn argmax(logits: &[f32]) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_val = f32::NEG_INFINITY;
    for (i, &v) in logits.iter().enumerate() {
        if v.is_finite() && (best.is_none() || v > best_val) {
            best = Some(i);
            best_val = v;
        }
    }
    best
}

/// Loads a required RMSNorm weight `[dim]` stored under the first candidate
/// prefix whose `weight` tensor exists.
fn required_rms(
    vb: &VarBuilder,
    candidates: &[&str],
    dim: usize,
    what: &str,
) -> Result<Tensor, TranscribeError> {
    for name in candidates {
        if vb.pp(name).contains_tensor("weight") {
            return vb.pp(name).get(dim, "weight").map_err(weight_err);
        }
    }
    Err(model_err(format!(
        "The Cohere weights do not match the config: the {what} normalization is missing."
    )))
}

fn bias_free_linear(
    vb: &VarBuilder,
    quantized: &QuantizedWeights,
    in_dim: usize,
    out_dim: usize,
) -> Result<QLinear, TranscribeError> {
    linear_with_optional_bias(vb, quantized, in_dim, out_dim, false)
}

/// One decoded token: its id, its text piece, and the softmax probability
/// the decoder assigned to it.
#[derive(Debug, Clone, PartialEq)]
pub struct CohereDecodedToken {
    pub id: u32,
    pub text: String,
    pub prob: f32,
}

/// One attention block (self or cross) with per-head q/k RMSNorm.
#[derive(Debug)]
struct DecoderAttention {
    q_proj: QLinear,
    k_proj: QLinear,
    v_proj: QLinear,
    o_proj: QLinear,
    q_norm: Tensor,
    k_norm: Tensor,
    q_heads: usize,
    kv_heads: usize,
    head_dim: usize,
}

impl DecoderAttention {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &CohereTranscribeConfig,
        q_heads: usize,
        kv_heads: usize,
    ) -> Result<Self, TranscribeError> {
        let dec = config.decoder_hidden_size;
        let head_dim = config.decoder_head_dim();
        let kv_dim = kv_heads.saturating_mul(head_dim);
        Ok(Self {
            q_proj: bias_free_linear(&vb.pp("q_proj"), &quantized.pp("q_proj"), dec, dec)?,
            k_proj: bias_free_linear(&vb.pp("k_proj"), &quantized.pp("k_proj"), dec, kv_dim)?,
            v_proj: bias_free_linear(&vb.pp("v_proj"), &quantized.pp("v_proj"), dec, kv_dim)?,
            o_proj: bias_free_linear(&vb.pp("o_proj"), &quantized.pp("o_proj"), dec, dec)?,
            q_norm: vb
                .pp("q_norm")
                .get(head_dim, "weight")
                .map_err(weight_err)?,
            k_norm: vb
                .pp("k_norm")
                .get(head_dim, "weight")
                .map_err(weight_err)?,
            q_heads,
            kv_heads,
            head_dim,
        })
    }
}

/// Bias-free SwiGLU feed-forward block: `down(silu(gate(x)) * up(x))`.
#[derive(Debug)]
struct DecoderFfn {
    gate: QLinear,
    up: QLinear,
    down: QLinear,
}

impl DecoderFfn {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &CohereTranscribeConfig,
    ) -> Result<Self, TranscribeError> {
        let dec = config.decoder_hidden_size;
        let inter = config.decoder_intermediate_size;
        Ok(Self {
            gate: bias_free_linear(&vb.pp("gate_proj"), &quantized.pp("gate_proj"), dec, inter)?,
            up: bias_free_linear(&vb.pp("up_proj"), &quantized.pp("up_proj"), dec, inter)?,
            down: bias_free_linear(&vb.pp("down_proj"), &quantized.pp("down_proj"), inter, dec)?,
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

#[derive(Debug)]
struct DecoderLayerNet {
    self_norm: Tensor,
    self_attn: DecoderAttention,
    cross_norm: Tensor,
    cross_attn: DecoderAttention,
    ffn_norm: Tensor,
    ffn: DecoderFfn,
}

fn first_prefix_with(
    vb: &VarBuilder,
    quantized: &QuantizedWeights,
    candidates: &[&str],
    leaf: &str,
) -> Option<String> {
    for candidate in candidates {
        // A streamed Q8 weight has no dense tensor, so probe the
        // quantized map as well as the VarBuilder.
        if vb.pp(candidate).contains_tensor(leaf) || quantized.pp(candidate).get(leaf).is_some() {
            return Some((*candidate).to_owned());
        }
    }
    None
}

impl DecoderLayerNet {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &CohereTranscribeConfig,
    ) -> Result<Self, TranscribeError> {
        let dec = config.decoder_hidden_size;
        let self_prefix = first_prefix_with(
            vb,
            quantized,
            &["self_attn", "self_attention", "attention"],
            "q_proj.weight",
        )
        .ok_or_else(|| {
            model_err(
                "The Cohere weights do not match the config: a decoder self-attention is missing."
                    .to_owned(),
            )
        })?;
        let cross_prefix = first_prefix_with(
            vb,
            quantized,
            &[
                "cross_attn",
                "encoder_attn",
                "cross_attention",
                "encoder_attention",
            ],
            "q_proj.weight",
        )
        .ok_or_else(|| {
            model_err(
                "The Cohere weights do not match the config: a decoder cross-attention is missing."
                    .to_owned(),
            )
        })?;
        let ffn_prefix = first_prefix_with(
            vb,
            quantized,
            &["ffn", "feed_forward", "mlp"],
            "gate_proj.weight",
        )
        .ok_or_else(|| {
            model_err(
                "The Cohere weights do not match the config: a decoder feed-forward block is missing."
                    .to_owned(),
            )
        })?;
        Ok(Self {
            self_norm: required_rms(
                vb,
                &[
                    "self_norm",
                    "self_attn_layer_norm",
                    "norm_self_attn",
                    "self_attention_layer_norm",
                    "input_layernorm",
                ],
                dec,
                "decoder self-attention",
            )?,
            self_attn: DecoderAttention::load(
                &vb.pp(&self_prefix),
                &quantized.pp(&self_prefix),
                config,
                config.decoder_attention_heads,
                config.decoder_key_value_heads,
            )?,
            cross_norm: required_rms(
                vb,
                &[
                    "cross_norm",
                    "cross_attn_layer_norm",
                    "norm_cross_attn",
                    "encoder_attn_layer_norm",
                    "cross_attention_layer_norm",
                    "norm2",
                ],
                dec,
                "decoder cross-attention",
            )?,
            cross_attn: DecoderAttention::load(
                &vb.pp(&cross_prefix),
                &quantized.pp(&cross_prefix),
                config,
                config.decoder_attention_heads,
                config.decoder_attention_heads,
            )?,
            ffn_norm: required_rms(
                vb,
                &[
                    "ffn_norm",
                    "ffn_layer_norm",
                    "norm_ffn",
                    "feed_forward_layer_norm",
                    "post_attention_layernorm",
                ],
                dec,
                "decoder feed-forward",
            )?,
            ffn: DecoderFfn::load(&vb.pp(&ffn_prefix), &quantized.pp(&ffn_prefix), config)?,
        })
    }
}

/// Rotary embeddings for a single position (incremental decoding) from
/// precomputed `[1, 1, 1, head_dim]` `(cos, sin)` slices of the
/// decoder's rope table, applied to `[batch, heads, 1, head_dim]`
/// tensors in rotate-half convention.
fn apply_rope_single_cached(
    q: &Tensor,
    k: &Tensor,
    cos: &Tensor,
    sin: &Tensor,
) -> Result<(Tensor, Tensor), TranscribeError> {
    let dims = q.dims();
    let head_dim = dims.get(3).copied().unwrap_or(0);
    if head_dim == 0 || !head_dim.is_multiple_of(2) {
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

/// Batched attention for one new query position across all heads at
/// once: `q` is `[batch, q_heads, 1, hd]`, `k`/`v` are
/// `[batch, kv_heads, T, hd]` (KV cache or precomputed cross K/V).
/// Under grouped-query attention (`q_heads > kv_heads`) each KV head
/// is repeated to its group of query heads in one vectorized op.
/// Returns merged heads `[batch, 1, q_heads * hd]`.
fn attention_step(q: &Tensor, k: &Tensor, v: &Tensor) -> Result<Tensor, TranscribeError> {
    let q_dims = q.dims();
    let (batch, heads, head_dim) = (q_dims[0], q_dims[1], q_dims.get(3).copied().unwrap_or(0));
    let k_dims = k.dims();
    let (kv_heads, t_len) = (
        k_dims.get(1).copied().unwrap_or(0),
        k_dims.get(2).copied().unwrap_or(0),
    );
    if kv_heads == 0 || heads == 0 || !heads.is_multiple_of(kv_heads) {
        return Err(run_err_msg("invalid attention head layout"));
    }
    let group = heads / kv_heads;
    let inv_scale = 1.0 / (head_dim as f64).sqrt().max(1.0);
    let (k_eff, v_eff) = if group == 1 {
        (k.clone(), v.clone())
    } else {
        // [batch, kv, T, hd] -> [batch, kv, group, T, hd] -> [batch, heads, T, hd]
        let repeat = |t: &Tensor| -> Result<Tensor, TranscribeError> {
            t.unsqueeze(2)
                .map_err(run_err)?
                .expand((batch, kv_heads, group, t_len, head_dim))
                .map_err(run_err)?
                .contiguous()
                .map_err(run_err)?
                .reshape((batch, heads, t_len, head_dim))
                .map_err(run_err)
        };
        (repeat(k)?, repeat(v)?)
    };
    let k_t = k_eff
        .transpose(2, 3)
        .map_err(run_err)?
        .contiguous_on_metal()
        .map_err(run_err)?;
    let scores = (q.matmul(&k_t).map_err(run_err)? * inv_scale).map_err(run_err)?;
    let weights = candle_nn::ops::softmax_last_dim(&scores).map_err(run_err)?;
    let context = weights.matmul(&v_eff).map_err(run_err)?;
    context
        .transpose(1, 2)
        .map_err(run_err)?
        .contiguous_on_metal()
        .map_err(run_err)?
        .reshape((batch, 1, heads.saturating_mul(head_dim)))
        .map_err(run_err)
}

fn run_err_msg(msg: &str) -> TranscribeError {
    TranscribeError::Run(format!("Cohere decoding failed: {msg}"))
}

/// Incremental decoding state for one chunk.
struct CohereDecodeState {
    self_k: Vec<Option<Tensor>>,
    self_v: Vec<Option<Tensor>>,
    cross_k: Vec<Tensor>,
    cross_v: Vec<Tensor>,
    position: usize,
}

/// The loaded Cohere Transcribe 2 decoder (tied embeddings, RMSNorm,
/// rotary self-attention with KV cache, cross-attention, SwiGLU).
#[derive(Debug)]
pub struct CohereDecoder {
    config: CohereTranscribeConfig,
    embed: Tensor,
    /// Q8_0 tied output head (a streamed CPU load); the dense
    /// transposed table sits in `embed_t` instead. One is set.
    lm_head: Option<QLinear>,
    embed_t: Option<Tensor>,
    final_norm: Tensor,
    layers: Vec<DecoderLayerNet>,
    /// Rotary `(cos, sin)` tables built once at load, shaped
    /// `[1, 1, positions, head_dim]`; [`Self::step`] slices its row.
    rope_cos: Tensor,
    rope_sin: Tensor,
    device: Device,
}

fn join_prefix(root: &str, suffix: &str) -> String {
    if root.is_empty() {
        suffix.to_owned()
    } else {
        format!("{root}.{suffix}")
    }
}

impl CohereDecoder {
    /// Builds the decoder from already-loaded tensors.
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the config is invalid or the tensors
    /// are missing or do not match it.
    /// Builds the decoder, taking Q8_0 linears from a streamed CPU
    /// load when the registry asked for them (empty map = dense).
    pub(crate) fn new_with_quantized(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &CohereTranscribeConfig,
        device: Device,
    ) -> Result<Self, TranscribeError> {
        config.validate()?;
        let roots = [
            "transf_decoder._decoder",
            "transf_decoder",
            "decoder",
            "model.decoder",
            "",
        ];
        let suffixes = ["layers.{i}", "decoder.layers.{i}", "transformer.layers.{i}"];
        // A streamed Q8 weight has no dense tensor, so each probe
        // checks the quantized map under the same full prefix.
        let has_q_proj = |layer0: &str| {
            vb.pp(layer0).contains_tensor("self_attn.q_proj.weight")
                || vb
                    .pp(layer0)
                    .contains_tensor("self_attention.q_proj.weight")
                || quantized
                    .pp(layer0)
                    .get("self_attn.q_proj.weight")
                    .is_some()
                || quantized
                    .pp(layer0)
                    .get("self_attention.q_proj.weight")
                    .is_some()
        };
        let mut root_found: Option<String> = None;
        'outer: for root in roots {
            for suffix in suffixes {
                let layer0 = join_prefix(root, &suffix.replace("{i}", "0"));
                if has_q_proj(&layer0) {
                    root_found = Some(root.to_owned());
                    break 'outer;
                }
            }
        }
        let root = root_found.ok_or_else(|| {
            model_err(
                "The Cohere weights do not match the config: the decoder layers are missing."
                    .to_owned(),
            )
        })?;
        let root_vb = if root.is_empty() {
            vb.clone()
        } else {
            vb.pp(&root)
        };
        let embed = {
            let mut found: Option<Tensor> = None;
            for name in [
                "embedding.token_embedding",
                "embed_tokens",
                "token_embedding",
            ] {
                if root_vb.pp(name).contains_tensor("weight") {
                    found = Some(
                        root_vb
                            .pp(name)
                            .get((config.vocab_size, config.decoder_hidden_size), "weight")
                            .map_err(weight_err)?,
                    );
                    break;
                }
            }
            // `embedding` alone (weight directly under it) as a last resort.
            if found.is_none()
                && root_vb
                    .pp("embedding")
                    .contains_tensor("token_embedding.weight")
            {
                found = Some(
                    root_vb
                        .pp("embedding")
                        .get(
                            (config.vocab_size, config.decoder_hidden_size),
                            "token_embedding",
                        )
                        .map_err(weight_err)?,
                );
            }
            found.ok_or_else(|| {
                model_err(
                    "The Cohere weights do not match the config: the decoder embeddings are missing."
                        .to_owned(),
                )
            })?
        };
        // A streamed Q8 load (non-empty map) quantizes the tied
        // output head from the dense embedding table, which stays
        // for row lookup; every other load keeps the dense
        // transposed table exactly as before.
        let (lm_head, embed_t) = if quantized.is_empty() {
            let embed_t = embed
                .transpose(0, 1)
                .map_err(weight_err)?
                .contiguous_on_metal()
                .map_err(weight_err)?;
            (None, Some(embed_t))
        } else {
            (
                Some(QLinear::quantized_from_weight(&embed, None).map_err(weight_err)?),
                None,
            )
        };
        let final_norm = required_rms(
            &root_vb,
            &["final_norm", "decoder_final_norm", "norm", "layer_norm"],
            config.decoder_hidden_size,
            "decoder final",
        )?;
        let layer_suffix = {
            // Re-probe which suffix matched under the chosen root.
            let mut chosen = "layers.{i}";
            for suffix in suffixes {
                let layer0 = join_prefix(&root, &suffix.replace("{i}", "0"));
                if has_q_proj(&layer0) {
                    chosen = suffix;
                    break;
                }
            }
            chosen
        };
        let mut layers: Vec<DecoderLayerNet> = Vec::with_capacity(config.decoder_layers);
        for i in 0..config.decoder_layers {
            let prefix = join_prefix(&root, &layer_suffix.replace("{i}", &i.to_string()));
            layers.push(DecoderLayerNet::load(
                &vb.pp(&prefix),
                &quantized.pp(&prefix),
                config,
            )?);
        }
        // One rotary table for every decode step (was rebuilt with
        // trig on the CPU and re-uploaded per layer per token).
        let max_rope_pos = config
            .max_position_embeddings
            .min(MAX_DECODE_TOKENS.saturating_add(64));
        let (rope_cos, rope_sin) = build_rope_cache(
            max_rope_pos,
            config.decoder_head_dim(),
            config.rope_theta,
            embed.dtype(),
            &device,
        )?;
        Ok(Self {
            config: config.clone(),
            embed,
            lm_head,
            embed_t,
            final_norm,
            layers,
            rope_cos,
            rope_sin,
            device,
        })
    }

    /// Starts decoding over `encoder_out` (`[1, T_enc, decoder_hidden]`),
    /// precomputing every layer's cross-attention K/V once.
    fn new_state(
        &self,
        encoder_out: &Tensor,
        cancel: &AtomicBool,
        positions: usize,
    ) -> Result<CohereDecodeState, TranscribeError> {
        check_cancel(cancel)?;
        let dims = encoder_out.dims();
        if dims.len() != 3
            || dims[0] != 1
            || dims[1] == 0
            || dims[2] != self.config.decoder_hidden_size
        {
            return Err(run_err_msg(
                "the encoder states do not match the decoder config",
            ));
        }
        let frames = dims[1];
        // Bound both cross caches and the maximum incremental self cache.
        let cache_cells = frames
            .checked_add(positions)
            .and_then(|n| n.checked_mul(self.config.decoder_hidden_size))
            .and_then(|n| n.checked_mul(self.layers.len()))
            .and_then(|n| n.checked_mul(2));
        if frames > 4096 || cache_cells.is_none_or(|n| n > 64_000_000) {
            return Err(run_err_msg("the decoder cache would be too large"));
        }
        let head_dim = self.config.decoder_head_dim();
        let mut cross_k: Vec<Tensor> = Vec::with_capacity(self.layers.len());
        let mut cross_v: Vec<Tensor> = Vec::with_capacity(self.layers.len());
        for layer in &self.layers {
            check_cancel(cancel)?;
            let attn = &layer.cross_attn;
            let k = attn.k_proj.forward(encoder_out).map_err(run_err)?;
            let k = k
                .reshape((1, frames, attn.kv_heads, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?
                .contiguous_on_metal()
                .map_err(run_err)?;
            let k = rms_norm(&k, &attn.k_norm, self.config.rms_norm_eps, 3)?;
            let v = attn.v_proj.forward(encoder_out).map_err(run_err)?;
            let v = v
                .reshape((1, frames, attn.kv_heads, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?
                .contiguous_on_metal()
                .map_err(run_err)?;
            cross_k.push(k);
            cross_v.push(v);
        }
        Ok(CohereDecodeState {
            self_k: vec![None; self.layers.len()],
            self_v: vec![None; self.layers.len()],
            cross_k,
            cross_v,
            position: 0,
        })
    }

    /// Feeds one token at the current position and returns its next-token
    /// logits row (`[vocab]`, finite-clamped by the caller via masking).
    fn step(
        &self,
        state: &mut CohereDecodeState,
        token_id: u32,
    ) -> Result<Vec<f32>, TranscribeError> {
        let token = usize::try_from(token_id).unwrap_or(usize::MAX);
        if token >= self.config.vocab_size {
            return Err(run_err_msg("a generated token is outside the vocabulary"));
        }
        let position = state.position;
        if position >= self.config.max_position_embeddings {
            return Err(run_err_msg("the decoder position limit was reached"));
        }
        let eps = self.config.rms_norm_eps;
        // This position's rotary slice from the load-time table; a
        // prompt longer than the table (positions only advance by
        // decode steps, and the table covers the decode budget)
        // rebuilds a table that reaches it.
        let rope_len = self.rope_cos.dims().get(2).copied().unwrap_or(0);
        let (cos_pos, sin_pos) = if position < rope_len {
            (
                self.rope_cos.narrow(2, position, 1).map_err(run_err)?,
                self.rope_sin.narrow(2, position, 1).map_err(run_err)?,
            )
        } else {
            let (c, s) = build_rope_cache(
                position.saturating_add(1),
                self.config.decoder_head_dim(),
                self.config.rope_theta,
                self.embed.dtype(),
                &self.device,
            )?;
            (
                c.narrow(2, position, 1).map_err(run_err)?,
                s.narrow(2, position, 1).map_err(run_err)?,
            )
        };
        let mut h = self
            .embed
            .narrow(0, token, 1)
            .map_err(run_err)?
            .unsqueeze(0)
            .map_err(run_err)?;
        for (index, layer) in self.layers.iter().enumerate() {
            // Self-attention (causal through the KV cache).
            let normed = rms_norm(&h, &layer.self_norm, eps, 2)?;
            let self_heads = layer.self_attn.q_heads;
            let self_kv = layer.self_attn.kv_heads;
            let head_dim = layer.self_attn.head_dim;
            let q = layer
                .self_attn
                .q_proj
                .forward(&normed)
                .map_err(run_err)?
                .reshape((1, 1, self_heads, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?
                .contiguous_on_metal()
                .map_err(run_err)?;
            let q = rms_norm(&q, &layer.self_attn.q_norm, eps, 3)?;
            let k_new = layer
                .self_attn
                .k_proj
                .forward(&normed)
                .map_err(run_err)?
                .reshape((1, 1, self_kv, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?
                .contiguous_on_metal()
                .map_err(run_err)?;
            let k_new = rms_norm(&k_new, &layer.self_attn.k_norm, eps, 3)?;
            let (q, k_new) = apply_rope_single_cached(&q, &k_new, &cos_pos, &sin_pos)?;
            let v_new = layer
                .self_attn
                .v_proj
                .forward(&normed)
                .map_err(run_err)?
                .reshape((1, 1, self_kv, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?
                .contiguous_on_metal()
                .map_err(run_err)?;
            let cached_k = match state.self_k.get_mut(index) {
                Some(slot) => {
                    *slot = Some(match slot.take() {
                        Some(old) => {
                            let old_ref = &old;
                            let new_ref = &k_new;
                            Tensor::cat(&[old_ref, new_ref], 2).map_err(run_err)?
                        }
                        None => k_new.clone(),
                    });
                    match slot {
                        Some(t) => t.clone(),
                        None => return Err(run_err_msg("the attention cache is unavailable")),
                    }
                }
                None => return Err(run_err_msg("the attention cache is unavailable")),
            };
            let cached_v = match state.self_v.get_mut(index) {
                Some(slot) => {
                    *slot = Some(match slot.take() {
                        Some(old) => {
                            let old_ref = &old;
                            let new_ref = &v_new;
                            Tensor::cat(&[old_ref, new_ref], 2).map_err(run_err)?
                        }
                        None => v_new.clone(),
                    });
                    match slot {
                        Some(t) => t.clone(),
                        None => return Err(run_err_msg("the attention cache is unavailable")),
                    }
                }
                None => return Err(run_err_msg("the attention cache is unavailable")),
            };
            let context = attention_step(&q, &cached_k, &cached_v)?;
            let attended = layer.self_attn.o_proj.forward(&context).map_err(run_err)?;
            h = h.broadcast_add(&attended).map_err(run_err)?;

            // Cross-attention over the cached encoder K/V.
            let normed = rms_norm(&h, &layer.cross_norm, eps, 2)?;
            let cross_heads = layer.cross_attn.q_heads;
            let q = layer
                .cross_attn
                .q_proj
                .forward(&normed)
                .map_err(run_err)?
                .reshape((1, 1, cross_heads, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?
                .contiguous_on_metal()
                .map_err(run_err)?;
            let q = rms_norm(&q, &layer.cross_attn.q_norm, eps, 3)?;
            let context = attention_step(&q, &state.cross_k[index], &state.cross_v[index])?;
            let attended = layer.cross_attn.o_proj.forward(&context).map_err(run_err)?;
            h = h.broadcast_add(&attended).map_err(run_err)?;

            // Feed-forward.
            let normed = rms_norm(&h, &layer.ffn_norm, eps, 2)?;
            let fed = layer.ffn.forward(&normed)?;
            h = h.broadcast_add(&fed).map_err(run_err)?;
        }
        state.position = position.saturating_add(1);
        let normed = rms_norm(&h, &self.final_norm, eps, 2)?;
        let flat = normed.squeeze(1).map_err(run_err)?;
        let logits = match (&self.lm_head, &self.embed_t) {
            (Some(head), _) => head.forward(&flat).map_err(run_err)?,
            (None, Some(embed_t)) => flat.matmul(embed_t).map_err(run_err)?,
            (None, None) => return Err(run_err_msg("the vocabulary projection is missing")),
        };
        logits
            .squeeze(0)
            .map_err(run_err)?
            .to_dtype(DType::F32)
            .map_err(run_err)?
            .to_vec1::<f32>()
            .map_err(run_err)
    }
}

/// Everything [`decode_chunk`] needs besides the decoder itself.
pub struct CohereDecodeParams<'a> {
    pub encoder_out: &'a Tensor,
    pub prompt: &'a [u32],
    pub eos_token_id: u32,
    pub no_speech_token_id: Option<u32>,
    pub suppress: &'a [u32],
    pub cancel: &'a AtomicBool,
    /// Maps a token id to its text piece (empty for special ids).
    pub resolve_text: &'a dyn Fn(u32) -> String,
}

/// Greedy decoding for one chunk. Cancellation is checked before every
/// prompt token and before every decoded token. Generation stops at EOS,
/// at the hard [`MAX_DECODE_TOKENS`] cap (also bounded by the model's
/// maximum positions), or cleanly when an n-gram repeats at least
/// [`REPEAT_LIMIT`] times (keeping one copy of the pattern). Returns the
/// generated tokens with their softmax probabilities, excluding the
/// prompt and EOS.
pub fn decode_chunk(
    decoder: &CohereDecoder,
    params: &CohereDecodeParams<'_>,
) -> Result<Vec<CohereDecodedToken>, TranscribeError> {
    let CohereDecodeParams {
        encoder_out,
        prompt,
        eos_token_id,
        no_speech_token_id,
        suppress,
        cancel,
        resolve_text,
    } = params;
    check_cancel(cancel)?;
    if prompt.is_empty() || prompt.len() > decoder.config.max_position_embeddings {
        return Err(run_err_msg("invalid decoder prompt length"));
    }
    let budget = MAX_DECODE_TOKENS.min(
        decoder
            .config
            .max_position_embeddings
            .saturating_sub(prompt.len()),
    );
    let mut state = decoder.new_state(encoder_out, cancel, prompt.len() + budget)?;
    let mut last_logits: Vec<f32> = Vec::new();
    for &token in *prompt {
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        last_logits = decoder.step(&mut state, token)?;
    }
    let mut generated: Vec<CohereDecodedToken> = Vec::new();
    for _ in 0..budget {
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        let mut row = last_logits.clone();
        if row.is_empty() {
            break;
        }
        for &id in *suppress {
            if let Some(slot) = row.get_mut(id as usize) {
                *slot = f32::NEG_INFINITY;
            }
        }
        let probs = softmax(&row);
        let Some(next) = argmax(&row) else {
            break;
        };
        let next_id = u32::try_from(next).unwrap_or(u32::MAX);
        if next_id == *eos_token_id {
            break;
        }
        if Some(next_id) == *no_speech_token_id {
            generated.clear();
            break;
        }
        let prob = probs.get(next).copied().unwrap_or(0.0);
        generated.push(CohereDecodedToken {
            id: next_id,
            text: resolve_text(next_id),
            prob: clamp_prob(prob),
        });
        let ids: Vec<u32> = generated.iter().map(|token| token.id).collect();
        if let Some(keep) = repetition_truncation(&ids) {
            generated.truncate(keep);
            break;
        }
        if generated.len() >= budget {
            break;
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        last_logits = decoder.step(&mut state, next_id)?;
    }
    check_cancel(cancel)?;
    Ok(generated)
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), TranscribeError> {
    if cancel.load(Ordering::Relaxed) {
        Err(TranscribeError::Cancelled)
    } else {
        Ok(())
    }
}

/// One word span produced by the native alignment heads (or any other
/// structured source): milliseconds plus a confidence that may be hostile
/// (non-finite or out of range) and is clamped by the parser.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CohereWordSpan {
    pub start_ms: u64,
    pub end_ms: u64,
    pub confidence: f32,
}

const WORD_SEPARATORS: [char; 6] = ['▁', 'Ġ', ' ', '\n', '\r', '\t'];

fn clean_piece(text: &str) -> &str {
    text.trim_matches(|c: char| c.is_whitespace() || WORD_SEPARATORS.contains(&c))
}

fn starts_word(text: &str) -> bool {
    text.starts_with(|c: char| c.is_whitespace() || WORD_SEPARATORS.contains(&c))
}

fn ends_word(text: &str) -> bool {
    text.ends_with(|c: char| c.is_whitespace() || WORD_SEPARATORS.contains(&c))
}

struct CohereWordGroup {
    text: String,
    probs: Vec<f32>,
    ids: Vec<u32>,
}

/// Groups decoded pieces into words: a piece carrying a word separator
/// (`▁` in Cohere tokenizers) starts a new word; any other piece continues
/// the current word. Pure-separator pieces force a break before the next
/// piece.
fn group_cohere_words(tokens: &[CohereDecodedToken]) -> Vec<CohereWordGroup> {
    let mut groups: Vec<CohereWordGroup> = Vec::new();
    let mut pending_break = false;
    for piece in tokens {
        if piece.text.is_empty() {
            continue;
        }
        let cleaned = clean_piece(&piece.text);
        if cleaned.is_empty() {
            pending_break = true;
            continue;
        }
        let prob = clamp_prob(piece.prob);
        if pending_break || starts_word(&piece.text) || groups.is_empty() {
            groups.push(CohereWordGroup {
                text: cleaned.to_owned(),
                probs: vec![prob],
                ids: vec![piece.id],
            });
        } else if let Some(last) = groups.last_mut() {
            last.text.push_str(cleaned);
            last.probs.push(prob);
            last.ids.push(piece.id);
        }
        pending_break = ends_word(&piece.text);
    }
    groups
        .into_iter()
        .filter(|g| !g.text.trim().is_empty())
        .collect()
}

fn decoded_word_groups(
    tokenizer: &Tokenizer,
    tokens: &[CohereDecodedToken],
) -> Vec<CohereWordGroup> {
    let mut groups = group_cohere_words(tokens);
    for group in &mut groups {
        group.text = tokenizer
            .decode(&group.ids, true)
            .map(|text| text.trim().to_owned())
            .unwrap_or_default();
    }
    groups.retain(|group| !group.text.is_empty());
    groups
}

fn group_confidence(group: &CohereWordGroup) -> f32 {
    if group.probs.is_empty() {
        return 0.0;
    }
    let mean = group.probs.iter().sum::<f32>() / group.probs.len() as f32;
    clamp_prob(mean)
}

/// Character-weighted proportional boundaries inside `[start_ms, end_ms]`.
fn proportional_boundaries(weights: &[f64], start_ms: u64, end_ms: u64) -> Vec<(u64, u64)> {
    let total: f64 = weights.iter().sum();
    let span = end_ms.saturating_sub(start_ms) as f64;
    let mut out = Vec::with_capacity(weights.len());
    let mut done = 0.0f64;
    for &w in weights {
        let frac0 = if total > 0.0 { done / total } else { 0.0 };
        done += w.max(0.0);
        let frac1 = if total > 0.0 { done / total } else { 1.0 };
        let s = start_ms.saturating_add((span * frac0).round() as u64);
        let e = start_ms.saturating_add((span * frac1).round() as u64);
        out.push((s, e.max(s)));
    }
    out
}

/// Turns decoded word groups plus native aligned spans into monotonic words.
///
/// When `spans` holds exactly one span per grouped word, those spans are
/// used (clamped into the chunk and made nonoverlapping). Confidence
/// averages the clamped CTC confidence and mean decoder token probability,
/// or uses decoder confidence alone for nonfinite alignment confidence.
/// Otherwise, for empty or mismatched spans, words
/// are spread proportionally over the chunk by character count. Empty or
/// separator-only token streams yield no words. This never panics.
fn parse_cohere_word_timestamps(
    groups: Vec<CohereWordGroup>,
    spans: &[CohereWordSpan],
    chunk_duration_ms: u64,
) -> Vec<TranscriptWord> {
    if groups.is_empty() {
        return Vec::new();
    }
    let use_spans = spans.len() == groups.len();
    let weights: Vec<f64> = groups
        .iter()
        .map(|g| g.text.chars().count().max(1) as f64)
        .collect();
    let bounds = if use_spans {
        spans
            .iter()
            .map(|s| {
                let start = s.start_ms.min(chunk_duration_ms);
                let end = s.end_ms.min(chunk_duration_ms).max(start);
                (start, end)
            })
            .collect::<Vec<_>>()
    } else {
        proportional_boundaries(&weights, 0, chunk_duration_ms)
    };
    let mut words: Vec<TranscriptWord> = Vec::with_capacity(groups.len());
    for (index, (group, bounds)) in groups.into_iter().zip(bounds.iter()).enumerate() {
        let span_confidence = if use_spans {
            spans.get(index).map_or(f32::NAN, |s| s.confidence)
        } else {
            f32::NAN
        };
        let confidence = if span_confidence.is_finite() {
            (clamp_prob(span_confidence) + group_confidence(&group)) * 0.5
        } else {
            group_confidence(&group)
        };
        let text: String = group.text.chars().take(128).collect();
        if text.trim().is_empty() {
            continue;
        }
        words.push(TranscriptWord {
            text,
            start_ms: bounds.0,
            end_ms: bounds.1,
            confidence: Some(confidence),
        });
    }
    // Final monotonic pass: starts never go backwards, ends never precede
    // starts, everything stays inside the chunk, confidences stay finite.
    let mut prev_end = 0u64;
    for w in &mut words {
        w.start_ms = w.start_ms.min(chunk_duration_ms).max(prev_end);
        w.end_ms = w.end_ms.min(chunk_duration_ms).max(w.start_ms);
        prev_end = w.end_ms;
        if let Some(c) = w.confidence {
            w.confidence = Some(clamp_prob(c));
        }
    }
    words
}

// ---------------------------------------------------------------------------
// Native alignment heads (`aux_ctc.*`)
// ---------------------------------------------------------------------------

/// Hidden size of the published boundary head.
const BOUNDARY_HIDDEN: usize = 256;
/// Dilations of the published boundary-head convolution blocks.
const BOUNDARY_DILATIONS: [usize; 4] = [1, 2, 4, 8];
/// Boundary search window in 10 ms frames (processor config default).
const BOUNDARY_WINDOW_FRAMES: usize = 48;
/// Per-frame distance penalty when snapping to a boundary (processor
/// config default, applied against boundary probabilities).
const BOUNDARY_PENALTY: f64 = 0.05;
/// Minimum word duration in 10 ms frames (processor config default).
const BOUNDARY_MIN_FRAMES: usize = 6;
/// Caps for hostile alignment workspaces.
const MAX_ALIGNMENT_CELLS: usize = 16_000_000;
const MAX_VITERBI_CELLS: usize = 4_000_000;

#[derive(Debug)]
struct BoundaryBlock {
    conv: Conv1d,
    norm: GroupNorm,
    pw: Conv1d,
}

impl BoundaryBlock {
    fn forward(&self, h: &Tensor) -> candle_core::Result<Tensor> {
        let normed = self.norm.forward(h)?;
        let convolved = self.conv.forward(&normed)?.gelu_erf()?;
        h.broadcast_add(&self.pw.forward(&convolved)?)
    }
}

#[derive(Debug)]
struct BoundaryHead {
    enc_proj: QLinear,
    mel_proj: Conv1d,
    sub: Vec<Vec<f32>>,
    blocks: Vec<BoundaryBlock>,
    out: Conv1d,
}

fn alignment_conv(
    vb: &VarBuilder,
    shape: (usize, usize, usize),
    kernel: usize,
    dilation: usize,
) -> Result<Conv1d, TranscribeError> {
    let weight = vb.get(shape, "weight").map_err(weight_err)?;
    let bias = vb.get(shape.0, "bias").map_err(weight_err)?;
    Ok(Conv1d::new(
        weight,
        Some(bias),
        Conv1dConfig {
            padding: dilation * kernel.saturating_sub(1) / 2,
            stride: 1,
            dilation,
            groups: 1,
            cudnn_fwd_algo: None,
        },
    ))
}

impl BoundaryHead {
    fn load(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &CohereTranscribeConfig,
    ) -> Result<Self, TranscribeError> {
        let head = vb.pp("aux_ctc.boundary_head");
        let enc_proj = linear_with_optional_bias(
            &head.pp("enc_proj"),
            &quantized.pp("aux_ctc.boundary_head.enc_proj"),
            config.encoder_hidden_size,
            BOUNDARY_HIDDEN,
            true,
        )?;
        let mel_proj = alignment_conv(
            &head.pp("mel_proj"),
            (BOUNDARY_HIDDEN, config.n_mels, 5),
            5,
            1,
        )?;
        // The checkpoint stores the phase table as one bare tensor.
        let sub = vb
            .get((8, BOUNDARY_HIDDEN), "aux_ctc.boundary_head.sub")
            .map_err(weight_err)?
            .to_dtype(DType::F32)
            .map_err(weight_err)?
            .to_vec2::<f32>()
            .map_err(weight_err)?;
        let mut blocks: Vec<BoundaryBlock> = Vec::with_capacity(BOUNDARY_DILATIONS.len());
        for (i, &dilation) in BOUNDARY_DILATIONS.iter().enumerate() {
            let block_vb = head.pp(format!("blocks.{i}"));
            blocks.push(BoundaryBlock {
                conv: alignment_conv(
                    &block_vb.pp("conv"),
                    (BOUNDARY_HIDDEN, BOUNDARY_HIDDEN, 5),
                    5,
                    dilation,
                )?,
                norm: candle_nn::group_norm(1, BOUNDARY_HIDDEN, 1e-5, block_vb.pp("norm"))
                    .map_err(weight_err)?,
                pw: alignment_conv(
                    &block_vb.pp("pw"),
                    (BOUNDARY_HIDDEN, BOUNDARY_HIDDEN, 1),
                    1,
                    1,
                )?,
            });
        }
        let out = alignment_conv(&head.pp("out"), (2, BOUNDARY_HIDDEN, 1), 1, 1)?;
        Ok(Self {
            enc_proj,
            mel_proj,
            sub,
            blocks,
            out,
        })
    }

    /// Independent start and end log probabilities per 10 ms mel frame, or `None` when the shapes
    /// do not line up (the caller then keeps the CTC-only times).
    fn forward(
        &self,
        boundary_state: &Tensor,
        mel: &Tensor,
        cancel: &AtomicBool,
    ) -> Option<[Vec<f32>; 2]> {
        let state_dims = boundary_state.dims();
        let mel_dims = mel.dims();
        if state_dims.len() != 3 || mel_dims.len() != 3 || state_dims[0] != 1 || mel_dims[0] != 1 {
            return None;
        }
        let (enc_frames, mel_frames) = (state_dims[1], mel_dims[2]);
        if enc_frames == 0
            || mel_frames == 0
            || mel_frames > 3500
            || enc_frames != mel_frames.div_ceil(8)
            || cancel.load(Ordering::Relaxed)
        {
            return None;
        }
        let enc = self.enc_proj.forward(boundary_state).ok()?;
        let enc_rows = enc.to_dtype(DType::F32).ok()?.to_vec3::<f32>().ok()?;
        let enc_row = enc_rows.first()?;
        if enc_row.len() != enc_frames {
            return None;
        }
        let upsampled = upsample_boundary(enc_row, &self.sub, mel_frames)?;
        let device = mel.device();
        let up = Tensor::from_vec(upsampled, (mel_frames, BOUNDARY_HIDDEN), device)
            .ok()?
            .to_dtype(mel.dtype())
            .ok()?
            .unsqueeze(0)
            .ok()?;
        let up_channels = up.transpose(1, 2).ok()?.contiguous_on_metal().ok()?; // [1, hidden, T_mel]
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let mel_channels = self.mel_proj.forward(mel).ok()?;
        if mel_channels.dims() != up_channels.dims() {
            return None;
        }
        let mut h = up_channels.broadcast_add(&mel_channels).ok()?;
        for block in &self.blocks {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            h = block.forward(&h).ok()?;
        }
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let logits = self.out.forward(&h).ok()?;
        let values = logits.to_dtype(DType::F32).ok()?.to_vec3::<f32>().ok()?;
        let channels = values.first()?;
        let scores = |channel: &[f32]| -> Option<Vec<f32>> {
            if channel.len() != mel_frames || channel.iter().any(|x| !x.is_finite()) {
                return None;
            }
            // The last frame's score also covers the endpoint immediately
            // after the final mel frame.
            Some(
                channel
                    .iter()
                    .chain(channel.last())
                    .map(|&x| x.min(0.0) - (-x.abs()).exp().ln_1p())
                    .collect(),
            )
        };
        Some([scores(channels.first()?)?, scores(channels.get(1)?)?])
    }
}

fn upsample_boundary(enc: &[Vec<f32>], sub: &[Vec<f32>], mel_frames: usize) -> Option<Vec<f32>> {
    let mut upsampled = Vec::with_capacity(mel_frames.checked_mul(BOUNDARY_HIDDEN)?);
    for frame in 0..mel_frames {
        let source = enc.get(frame / 8)?;
        let phase = sub.get(frame % 8)?;
        upsampled.extend(
            source
                .iter()
                .zip(phase)
                .map(|(value, offset)| value + offset),
        );
    }
    Some(upsampled)
}

/// The `aux_ctc` alignment heads: the CTC word-timestamp head at layer 8
/// and the dilated-conv boundary head.
#[derive(Debug)]
pub struct CohereAlignmentHead {
    ctc: Conv1d,
    boundary: BoundaryHead,
}

impl CohereAlignmentHead {
    /// Loads the required native alignment heads.
    /// Loads the alignment heads, taking Q8_0 linears from a
    /// streamed CPU load when present (only the boundary head's
    /// projection is a linear weight; empty map = dense).
    pub(crate) fn load_with_quantized(
        vb: &VarBuilder,
        quantized: &QuantizedWeights,
        config: &CohereTranscribeConfig,
    ) -> Result<Self, TranscribeError> {
        let layer = config.word_timestamp_layer;
        Ok(Self {
            ctc: alignment_conv(
                &vb.pp(format!("aux_ctc.heads.{layer}.net.1")),
                (config.alignment_vocab_size, config.encoder_hidden_size, 1),
                1,
                1,
            )?,
            boundary: BoundaryHead::load(vb, quantized, config)?,
        })
    }

    /// Frame-major CTC log-probabilities `[T_enc][align_vocab]` for encoder
    /// states at the timestamp layer, sanitized (non-finite becomes
    /// `-inf`). Returns `None` on shape mismatch or oversized workspaces.
    fn ctc_log_probs(&self, state: &Tensor, cancel: &AtomicBool) -> Option<Vec<Vec<f32>>> {
        let dims = state.dims();
        if dims.len() != 3 || dims[0] != 1 || dims[1] == 0 {
            return None;
        }
        let frames = dims[1];
        let vocab = self.ctc.weight().dims()[0];
        if !alignment_cells_ok(frames, vocab) || cancel.load(Ordering::Relaxed) {
            return None;
        }
        let transposed = state.transpose(1, 2).ok()?.contiguous_on_metal().ok()?; // [1, enc, T]
        let logits = self.ctc.forward(&transposed).ok()?;
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        // Log-softmax in F32: in BF16 it loses the small probabilities
        // the alignment depends on.
        let logits_f32 = logits.to_dtype(DType::F32).ok()?;
        let log_probs = candle_nn::ops::log_softmax(&logits_f32, 1).ok()?;
        let frame_major = log_probs.transpose(1, 2).ok()?.contiguous_on_metal().ok()?; // [1, T, vocab]
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let flat = frame_major
            .reshape((frames.saturating_mul(vocab),))
            .ok()?
            .to_vec1::<f32>()
            .ok()?;
        let mut rows: Vec<Vec<f32>> = Vec::with_capacity(frames);
        for chunk in flat.chunks_exact(vocab.max(1)) {
            rows.push(
                chunk
                    .iter()
                    .map(|&v| if v.is_finite() { v } else { f32::NEG_INFINITY })
                    .collect(),
            );
        }
        if rows.len() == frames {
            Some(rows)
        } else {
            None
        }
    }

    /// Forced-aligns `word_tokens` (alignment-tokenizer ids per word)
    /// against encoder `state`, returning one span per word — or `None`
    /// when alignment is impossible (the caller falls back).
    fn align_words(
        &self,
        state: &Tensor,
        word_tokens: &[Vec<u32>],
        blank: u32,
        frame_ms: f64,
        cancel: &AtomicBool,
    ) -> Option<Vec<CohereWordSpan>> {
        let log_probs = self.ctc_log_probs(state, cancel)?;
        align_ctc_words(&log_probs, word_tokens, blank, frame_ms, || {
            cancel.load(Ordering::Relaxed)
        })
    }
}

fn alignment_cells_ok(frames: usize, vocab: usize) -> bool {
    frames
        .checked_mul(vocab)
        .is_some_and(|n| n > 0 && n <= MAX_ALIGNMENT_CELLS)
}

/// Jointly place ordered start/end boundaries. Each DP row contains only
/// the candidates within one endpoint's movement window.
fn refine_with_boundary(
    spans: &mut [CohereWordSpan],
    scores: &[Vec<f32>; 2],
    chunk_duration_ms: u64,
    cancel: &AtomicBool,
) -> Option<()> {
    let last = scores[0]
        .len()
        .checked_sub(1)?
        .min(usize::try_from(chunk_duration_ms / 10).ok()?);
    if scores[0].len() != scores[1].len() || spans.len().checked_mul(BOUNDARY_MIN_FRAMES)? > last {
        return None;
    }
    // (frame, cumulative score, predecessor index)
    let mut rows: Vec<Vec<(usize, f64, usize)>> = Vec::new();
    for span in spans.iter() {
        for (channel, ms) in [span.start_ms, span.end_ms].into_iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let target = usize::try_from(ms / 10).ok()?;
            let low = target.saturating_sub(BOUNDARY_WINDOW_FRAMES);
            let high = target.saturating_add(BOUNDARY_WINDOW_FRAMES).min(last);
            let mut row = Vec::new();
            let mut best = None;
            let mut next = 0;
            let separation = if channel == 1 { BOUNDARY_MIN_FRAMES } else { 0 };
            for (frame, &boundary_score) in
                scores[channel].iter().enumerate().take(high + 1).skip(low)
            {
                let mut previous_score = 0.0;
                let mut predecessor = 0;
                if let Some(previous) = rows.last() {
                    while let Some(&(prior_frame, prior_score, _)) = previous.get(next) {
                        if prior_frame.saturating_add(separation) > frame {
                            break;
                        }
                        if best.is_none_or(|(_, score)| prior_score >= score) {
                            best = Some((next, prior_score));
                        }
                        next += 1;
                    }
                    let Some((index, score)) = best else { continue };
                    predecessor = index;
                    previous_score = score;
                }
                let score = f64::from(boundary_score)
                    - BOUNDARY_PENALTY * frame.abs_diff(target) as f64
                    + previous_score;
                if score.is_finite() {
                    row.push((frame, score, predecessor));
                }
            }
            if row.is_empty() {
                return None;
            }
            rows.push(row);
        }
    }
    let (mut index, _) = rows
        .last()?
        .iter()
        .enumerate()
        .max_by(|(i, a), (j, b)| a.1.total_cmp(&b.1).then_with(|| j.cmp(i)))?;
    // Only commit the refined spans after finding a complete feasible path.
    for (endpoint, row) in rows.iter().enumerate().rev() {
        let &(frame, _, predecessor) = row.get(index)?;
        let ms = frame as u64 * 10;
        if endpoint % 2 == 0 {
            spans[endpoint / 2].start_ms = ms;
        } else {
            spans[endpoint / 2].end_ms = ms;
        }
        index = predecessor;
    }
    Some(())
}

/// Checks the state table size and minimum feasible frame count before
/// allocating the extended CTC sequence.
fn alignment_sequence(
    word_tokens: &[Vec<u32>],
    blank: u32,
    frames: usize,
    vocab: usize,
) -> Option<Vec<u32>> {
    if word_tokens
        .iter()
        .any(|t| t.is_empty() || t.iter().any(|&id| id == blank || id as usize >= vocab))
    {
        return None;
    }
    // Extended target sequence: blank, tok, blank, tok, ..., blank.
    let total_tokens = word_tokens
        .iter()
        .try_fold(0usize, |n, t| n.checked_add(t.len()))?;
    let states = total_tokens.checked_mul(2)?.checked_add(1)?;
    let cells = frames.checked_mul(states)?;
    if total_tokens > frames || cells > MAX_VITERBI_CELLS {
        return None;
    }
    let repeats = word_tokens
        .iter()
        .flatten()
        .zip(word_tokens.iter().flatten().skip(1))
        .filter(|(a, b)| a == b)
        .count();
    if total_tokens.checked_add(repeats)? > frames {
        return None;
    }
    let mut sequence: Vec<u32> = Vec::with_capacity(states);
    sequence.push(blank);
    for tokens in word_tokens {
        for &token in tokens {
            sequence.push(token);
            sequence.push(blank);
        }
    }
    Some(sequence)
}

/// Log-space CTC Viterbi forced alignment of known word token ids against
/// frame-major log-probabilities. Word onset/end frames become spans at
/// `frame_ms` resolution (80 ms encoder frames for the CTC head);
/// confidence is the mean emission probability over a word's token frames.
fn align_ctc_words(
    log_probs: &[Vec<f32>],
    word_tokens: &[Vec<u32>],
    blank: u32,
    frame_ms: f64,
    cancelled: impl Fn() -> bool,
) -> Option<Vec<CohereWordSpan>> {
    let frames = log_probs.len();
    let vocab = log_probs.first().map_or(0, Vec::len);
    if frames == 0
        || word_tokens.is_empty()
        || !frame_ms.is_finite()
        || frame_ms <= 0.0
        || blank as usize >= vocab
        || cancelled()
    {
        return None;
    }
    let sequence = alignment_sequence(word_tokens, blank, frames, vocab)?;
    let states = sequence.len();
    let neg_inf = f32::NEG_INFINITY;
    let lp = |token: u32, frame: usize| -> f32 {
        log_probs
            .get(frame)
            .and_then(|row| row.get(token as usize))
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(neg_inf)
    };
    let mut prev: Vec<f32> = vec![neg_inf; states];
    let mut back: Vec<i32> = vec![-1; frames.checked_mul(states)?];
    if let Some(first) = prev.first_mut() {
        *first = lp(blank, 0);
    }
    if states > 1
        && let Some(second) = prev.get_mut(1)
    {
        *second = lp(sequence[1], 0);
    }
    for frame in 1..frames {
        if cancelled() {
            return None;
        }
        let mut cur: Vec<f32> = vec![neg_inf; states];
        for state in 0..states {
            let emit = lp(sequence[state], frame);
            if !emit.is_finite() {
                continue;
            }
            let mut best = neg_inf;
            let mut best_from: i32 = -1;
            for from in [state, state.saturating_sub(1), state.saturating_sub(2)] {
                let skip_ok = state >= 2
                    && sequence[state] != blank
                    && sequence[state] != sequence[state - 2];
                let allowed = from == state
                    || (state > 0 && from == state - 1)
                    || (skip_ok && from == state - 2);
                if !allowed {
                    continue;
                }
                let from_state = from;
                let value = prev[from_state];
                if value.is_finite() && value > best {
                    best = value;
                    best_from = i32::try_from(from_state).unwrap_or(-1);
                }
            }
            if best.is_finite() {
                cur[state] = best + emit;
                let slot = frame.saturating_mul(states).saturating_add(state);
                if let Some(target) = back.get_mut(slot) {
                    *target = best_from;
                }
            }
        }
        prev = cur;
    }
    // Best end state: last token or trailing blank.
    let last = states.saturating_sub(1);
    let (mut end_state, mut end_value) = (last, prev.get(last).copied().unwrap_or(neg_inf));
    if states >= 2 {
        let before_last = prev.get(states - 2).copied().unwrap_or(neg_inf);
        if before_last > end_value {
            end_state = states - 2;
            end_value = before_last;
        }
    }
    if !end_value.is_finite() {
        return None;
    }
    // Backtrack the winning state path.
    let mut path: Vec<usize> = vec![0; frames];
    let mut state = end_state;
    for frame in (0..frames).rev() {
        path[frame] = state;
        if frame == 0 {
            break;
        }
        let slot = frame.saturating_mul(states).saturating_add(state);
        let from = back.get(slot).copied().unwrap_or(-1);
        if from < 0 {
            return None;
        }
        state = usize::try_from(from).unwrap_or(0);
    }
    let frame_to_ms = |frame: usize| -> u64 {
        let value = frame as f64 * frame_ms;
        if value.is_finite() && value > 0.0 {
            value.round() as u64
        } else {
            0
        }
    };
    let mut spans: Vec<CohereWordSpan> = Vec::with_capacity(word_tokens.len());
    let mut token_offset = 0usize;
    for tokens in word_tokens {
        if cancelled() {
            return None;
        }
        let first_state = 1 + token_offset * 2;
        let last_state = first_state + (tokens.len() - 1) * 2;
        let onset = (0..frames).find(|&frame| path[frame] == first_state);
        let end = (0..frames)
            .rev()
            .find(|&frame| path[frame] >= first_state && path[frame] <= last_state);
        let (Some(onset), Some(end)) = (onset, end) else {
            return None;
        };
        let mut prob_sum = 0.0f32;
        let mut prob_count = 0usize;
        let window = path.get(onset..=end).unwrap_or(&[]);
        for (offset, &state_at) in window.iter().enumerate() {
            let frame = onset + offset;
            if state_at >= first_state
                && state_at <= last_state
                && (state_at - first_state).is_multiple_of(2)
                && let Some(token) = sequence.get(state_at)
            {
                let value = lp(*token, frame);
                if value.is_finite() {
                    prob_sum += value.exp().clamp(0.0, 1.0);
                    prob_count += 1;
                }
            }
        }
        let confidence = if prob_count > 0 {
            clamp_prob(prob_sum / prob_count as f32)
        } else {
            0.0
        };
        spans.push(CohereWordSpan {
            start_ms: frame_to_ms(onset),
            end_ms: frame_to_ms(end + 1).max(frame_to_ms(onset)),
            confidence,
        });
        token_offset += tokens.len();
    }
    Some(spans)
}

// ---------------------------------------------------------------------------
// Transcriber
// ---------------------------------------------------------------------------

struct CohereSpecials {
    prompt: Vec<u32>,
    no_speech: u32,
}

/// Resolves the published English prompt from the tokenizer vocabulary.
fn cohere_specials(
    tokenizer: &Tokenizer,
    config: &CohereTranscribeConfig,
) -> Result<CohereSpecials, TranscribeError> {
    validate_tokenizer_vocab(tokenizer, config.vocab_size)?;
    if tokenizer.get_decoder().is_none()
        || (0..config.vocab_size).any(|id| tokenizer.id_to_token(id as u32).is_none())
    {
        return Err(model_err(
            "The Cohere decoder vocabulary is incomplete.".to_owned(),
        ));
    }
    let need = |name: &str| -> Result<u32, TranscribeError> {
        tokenizer
            .token_to_id(name)
            .filter(|&id| {
                (id as usize) < config.vocab_size
                    && tokenizer.id_to_token(id).as_deref() == Some(name)
            })
            .ok_or_else(|| model_err(format!("The tokenizer is missing the {name} token.")))
    };
    let prompt = vec![
        need("▁")?,
        need("<|startofcontext|>")?,
        need("<|startoftranscript|>")?,
        need("<|pnc|>")?,
        need("<|verbatim|>")?,
        need("<|en|>")?,
    ];
    let no_speech = need("<|nospeech|>")?;
    let eos = need("<|endoftext|>")?;
    let pad = need("<pad>")?;
    let added = tokenizer.get_added_tokens_decoder();
    let is_special = |id| added.get(&id).is_some_and(|token| token.special);
    if prompt[0] as usize != config.decoder_start_token_id
        || prompt[2] as usize != config.bos_token_id
        || eos as usize != config.eos_token_id
        || pad as usize != config.pad_token_id
        || is_special(prompt[0])
        || prompt[1..]
            .iter()
            .copied()
            .chain([eos, pad, no_speech])
            .any(|id| !is_special(id))
    {
        return Err(model_err(
            "The Cohere tokenizer does not match the decoder token ids.".to_owned(),
        ));
    }
    Ok(CohereSpecials { prompt, no_speech })
}

fn validate_tokenizer_vocab(
    tokenizer: &Tokenizer,
    vocab_size: usize,
) -> Result<(), TranscribeError> {
    let vocab = tokenizer.get_vocab(true);
    if vocab.values().any(|&id| id as usize >= vocab_size)
        || vocab.values().copied().max().map(|id| id as usize + 1) != Some(vocab_size)
    {
        return Err(model_err(
            "The Cohere tokenizer vocabulary does not match the model.".to_owned(),
        ));
    }
    Ok(())
}

fn load_tokenizer(model_dir: &Path, name: &str) -> Result<Tokenizer, TranscribeError> {
    let bytes = read_model_json(model_dir, name, MAX_TOKENIZER_BYTES)?;
    Tokenizer::from_bytes(bytes).map_err(|e| model_err(format!("Couldn't read the tokenizer: {e}")))
}

fn alignment_blank(tokenizer: &Tokenizer, vocab_size: usize) -> Result<u32, TranscribeError> {
    validate_tokenizer_vocab(tokenizer, vocab_size)?;
    if tokenizer.token_to_id("<unk>") != Some(0) {
        return Err(model_err(
            "The Cohere alignment tokenizer has an invalid unknown token.".to_owned(),
        ));
    }
    tokenizer
        .token_to_id("▁")
        .filter(|&id| {
            Some(id as usize) == vocab_size.checked_sub(1)
                && tokenizer.id_to_token(id).as_deref() == Some("▁")
        })
        .ok_or_else(|| {
            model_err("The Cohere alignment tokenizer has an invalid blank token.".to_owned())
        })
}

/// Encodes one word with the alignment tokenizer, removing blank and
/// rejecting unknown labels. Unalignable words get interpolated times.
fn encode_alignment_word(
    tokenizer: &Tokenizer,
    word: &str,
    blank: u32,
    unk: Option<u32>,
    vocab_size: usize,
) -> Option<Vec<u32>> {
    if !word.chars().any(char::is_alphanumeric) || word.chars().count() > 128 {
        return None;
    }
    let mut normalized = NormalizedString::from(word);
    normalized.nfkc();
    // Full case folding after NFKC. Uppercase expansion followed by
    // per-character lowercase handles ligatures and sigma without
    // contextual final-sigma rules. Dotless i, capital sharp s and the
    // Cherokee scripts have distinct default case-fold mappings.
    let mut folded = String::new();
    for c in normalized.get().chars() {
        match c {
            'ı' => folded.push(c),
            'ẞ' => folded.push_str("ss"),
            '\u{13a0}'..='\u{13fd}' | '\u{ab70}'..='\u{abbf}' => folded.extend(c.to_uppercase()),
            _ => folded.extend(c.to_uppercase().flat_map(char::to_lowercase)),
        }
    }
    let encoding = tokenizer.encode(folded, false).ok()?;
    if encoding
        .get_ids()
        .iter()
        .any(|&id| id as usize >= vocab_size || Some(id) == unk)
    {
        return None;
    }
    let ids: Vec<u32> = encoding
        .get_ids()
        .iter()
        .copied()
        .filter(|&id| id != blank)
        .collect();
    if ids.is_empty() || ids.len() > 128 {
        return None;
    }
    Some(ids)
}

fn alignment_targets(
    groups: &[CohereWordGroup],
    tokenizer: &Tokenizer,
    blank: u32,
    vocab_size: usize,
    cancel: &AtomicBool,
) -> Option<(Vec<usize>, Vec<Vec<u32>>)> {
    let unk = tokenizer.token_to_id("<unk>");
    let mut word_tokens = Vec::new();
    let mut indices = Vec::new();
    for (index, group) in groups.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if let Some(ids) = encode_alignment_word(tokenizer, &group.text, blank, unk, vocab_size) {
            word_tokens.push(ids);
            indices.push(index);
        }
    }
    Some((indices, word_tokens))
}

/// A loaded Cohere Transcribe 2 model (Nano or Full): audio encoder,
/// autoregressive decoder, native alignment heads and tokenizers.
pub struct CohereTranscriber {
    id: crate::ModelId,
    encoder: CohereAudioEncoder,
    decoder: CohereDecoder,
    alignment: CohereAlignmentHead,
    tokenizer: Tokenizer,
    alignment_tokenizer: Tokenizer,
    alignment_blank: u32,
    specials: CohereSpecials,
}

impl CohereTranscriber {
    /// Loads `id` from `model_dir` (`config.json`, `model.safetensors` or
    /// a sharded set, `tokenizer.json`, and
    /// `alignment_tokenizer/tokenizer.json`) with safe loading.
    ///
    /// # Errors
    /// [`TranscribeError::Model`] when the files are missing, damaged, or
    /// do not match the config.
    pub fn load(
        id: crate::ModelId,
        model_dir: &Path,
        use_metal: bool,
    ) -> Result<Self, TranscribeError> {
        let dir = model_dir.to_path_buf();
        let loaded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            load_inner(id, &dir, use_metal)
        }));
        match loaded {
            Ok(result) => result,
            Err(_) => Err(model_err(
                "The Cohere model files could not be read.".to_owned(),
            )),
        }
    }

    /// The config this model was built from.
    #[must_use]
    pub fn config(&self) -> &CohereTranscribeConfig {
        self.encoder.config()
    }

    fn aligned_spans(
        &self,
        groups: &[CohereWordGroup],
        encoding: &super::encoder::CohereEncoding,
        chunk_duration_ms: u64,
        cancel: &AtomicBool,
    ) -> Option<Vec<CohereWordSpan>> {
        let head = &self.alignment;
        let tokenizer = &self.alignment_tokenizer;
        let state = encoding.timestamp_state.as_ref()?;
        let blank = self.alignment_blank;
        let (indices, word_tokens) = alignment_targets(
            groups,
            tokenizer,
            blank,
            self.config().alignment_vocab_size,
            cancel,
        )?;
        if word_tokens.is_empty() {
            return None;
        }
        let frame_ms = self.encoder.config().encoder_frame_ms();
        let mut spans = head.align_words(state, &word_tokens, blank, frame_ms, cancel)?;
        if let Some(boundary_state) = encoding.boundary_state.as_ref()
            && let Some(scores) = head.boundary.forward(boundary_state, &encoding.mel, cancel)
        {
            refine_with_boundary(&mut spans, &scores, chunk_duration_ms, cancel);
        }
        Some(fill_unaligned_spans(
            groups,
            &indices,
            &spans,
            chunk_duration_ms,
        ))
    }
}

fn fill_unaligned_spans(
    groups: &[CohereWordGroup],
    indices: &[usize],
    spans: &[CohereWordSpan],
    duration: u64,
) -> Vec<CohereWordSpan> {
    let mut result = Vec::with_capacity(groups.len());
    let mut previous_end = 0;
    for (index, span) in indices
        .iter()
        .copied()
        .zip(spans.iter().copied())
        .chain(std::iter::once((
            groups.len(),
            CohereWordSpan {
                start_ms: duration,
                end_ms: duration,
                confidence: f32::NAN,
            },
        )))
    {
        let weights: Vec<f64> = groups[result.len()..index]
            .iter()
            .map(|g| g.text.chars().count().max(1) as f64)
            .collect();
        for (start_ms, end_ms) in
            proportional_boundaries(&weights, previous_end.min(span.start_ms), span.start_ms)
        {
            result.push(CohereWordSpan {
                start_ms,
                end_ms,
                confidence: f32::NAN,
            });
        }
        if index < groups.len() {
            result.push(span);
        }
        previous_end = span.end_ms;
    }
    result
}

fn load_inner(
    id: crate::ModelId,
    model_dir: &Path,
    use_metal: bool,
) -> Result<CohereTranscriber, TranscribeError> {
    let config_text =
        String::from_utf8(read_model_json(model_dir, "config.json", MAX_CONFIG_BYTES)?)
            .map_err(weight_err)?;
    let config = CohereTranscribeConfig::parse(&config_text)?;
    let tokenizer = load_tokenizer(model_dir, "tokenizer.json")?;
    let specials = cohere_specials(&tokenizer, &config)?;
    let alignment_tokenizer = load_tokenizer(model_dir, "alignment_tokenizer/tokenizer.json")?;
    let alignment_blank = alignment_blank(&alignment_tokenizer, config.alignment_vocab_size)?;
    let device = strict_device(use_metal)?;
    // One streamed load shared by encoder, decoder and alignment heads
    // (the 4 GB Full checkpoint is never read twice), bounded by the
    // selected model's own registered resident size.
    let dtype = cohere_compute_dtype(id, device.is_metal());
    let options = options_for_model(id, dtype, &device);
    let (vb, quantized_map) =
        load_registered_weights_with_options(id, model_dir, options, &device)?
            .into_parts(dtype, &device)?;
    let quantized = QuantizedWeights::new(quantized_map);
    let encoder = CohereAudioEncoder::new_with_quantized(&vb, &quantized, &config, device.clone())?;
    let decoder = CohereDecoder::new_with_quantized(&vb, &quantized, &config, device)?;
    let alignment = CohereAlignmentHead::load_with_quantized(&vb, &quantized, &config)?;
    Ok(CohereTranscriber {
        id,
        encoder,
        decoder,
        alignment,
        tokenizer,
        alignment_tokenizer,
        alignment_blank,
        specials,
    })
}

impl crate::Transcriber for CohereTranscriber {
    fn model_id(&self) -> crate::ModelId {
        self.id
    }

    fn transcribe_chunk(
        &self,
        samples_16k: &[f32],
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        self.transcribe_chunk_in(samples_16k, "en", cancel)
    }

    fn transcribe_chunk_in(
        &self,
        samples_16k: &[f32],
        language: &str,
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        // The last token of the prompt names the language.
        let mut prompt = self.specials.prompt.clone();
        if language != "en" {
            let token = self.tokenizer.token_to_id(&format!("<|{language}|>"));
            let token = token.ok_or_else(crate::unknown_language)?;
            if let Some(last) = prompt.last_mut() {
                *last = token;
            }
        }
        self.config().check_window(samples_16k.len())?;
        if samples_16k.is_empty() || crate::audio::is_silence(samples_16k) {
            check_cancel(cancel)?;
            return Ok(Vec::new());
        }
        let chunk_duration_ms = crate::duration_ms(samples_16k).max(1);
        let encoding = self.encoder.encode_capturing(samples_16k, cancel)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        let tokenizer = &self.tokenizer;
        let eos = u32::try_from(self.encoder.config().eos_token_id).unwrap_or(u32::MAX);
        let added = tokenizer.get_added_tokens_decoder();
        let resolve = |id: u32| -> String {
            if id == eos || added.get(&id).is_some_and(|tok| tok.special) {
                return String::new();
            }
            tokenizer.id_to_token(id).unwrap_or_default()
        };
        let tokens = decode_chunk(
            &self.decoder,
            &CohereDecodeParams {
                encoder_out: &encoding.projected,
                prompt: &prompt,
                eos_token_id: eos,
                no_speech_token_id: Some(self.specials.no_speech),
                suppress: &[],
                cancel,
                resolve_text: &resolve,
            },
        )?;
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        let groups = decoded_word_groups(tokenizer, &tokens);
        let spans = self
            .aligned_spans(&groups, &encoding, chunk_duration_ms, cancel)
            .unwrap_or_default();
        check_cancel(cancel)?;
        let words = parse_cohere_word_timestamps(groups, &spans, chunk_duration_ms);
        check_cancel(cancel)?;
        Ok(words)
    }
}

#[cfg(test)]
#[test]
fn m101_t5b_cohere_timestamp_parser_monotonic_and_hostile_safe() {
    let parse = |tokens: &[CohereDecodedToken], spans: &[CohereWordSpan], duration| {
        parse_cohere_word_timestamps(group_cohere_words(tokens), spans, duration)
    };
    let tok = |id: u32, text: &str, prob: f32| CohereDecodedToken {
        id,
        text: text.to_owned(),
        prob,
    };
    let tokens = vec![
        tok(20, "▁Hello", 0.8),
        tok(21, "ing", 0.6),
        tok(22, "▁world", 1.5),
    ];
    let spans = vec![
        CohereWordSpan {
            start_ms: 100,
            end_ms: 500,
            confidence: 0.9,
        },
        CohereWordSpan {
            start_ms: 500,
            end_ms: 900,
            confidence: 1.4,
        },
    ];
    let words = parse(&tokens, &spans, 1000);
    assert_eq!(words.len(), 2, "{words:?}");
    assert_eq!(words[0].text, "Helloing");
    assert_eq!((words[0].start_ms, words[0].end_ms), (100, 500));
    assert!((words[0].confidence.unwrap() - 0.8).abs() < 1e-6);
    assert_eq!(words[1].text, "world");
    assert_eq!(words[1].confidence, Some(1.0), "confidence clamps to 1");

    // Out-of-order, inverted, past-the-end and NaN-confidence spans are
    // clamped into a monotonic, in-chunk result.
    let hostile = vec![
        CohereWordSpan {
            start_ms: 800,
            end_ms: 300,
            confidence: f32::NAN,
        },
        CohereWordSpan {
            start_ms: 100,
            end_ms: 50,
            confidence: f32::INFINITY,
        },
    ];
    let fixed = parse(&tokens, &hostile, 1000);
    assert_eq!(fixed.len(), 2, "{fixed:?}");
    for w in &fixed {
        assert!(w.start_ms <= w.end_ms && w.end_ms <= 1000, "{w:?}");
        let c = w.confidence.expect("confidence");
        assert!(c.is_finite() && (0.0..=1.0).contains(&c), "{w:?}");
    }
    assert!(fixed[1].start_ms >= fixed[0].start_ms);
    // NaN span confidence falls back to the mean token probability (0.7).
    assert!((fixed[0].confidence.expect("c0") - 0.7).abs() < 1e-6);
    assert_eq!(fixed[1].confidence, Some(1.0));

    // Past-the-end spans clamp to the chunk duration.
    let past_end = vec![
        CohereWordSpan {
            start_ms: 900,
            end_ms: 99_999,
            confidence: -2.0,
        },
        CohereWordSpan {
            start_ms: 950,
            end_ms: 99_999,
            confidence: 0.25,
        },
    ];
    let clamped = parse(&tokens, &past_end, 1000);
    assert!(clamped.iter().all(|w| w.end_ms <= 1000), "{clamped:?}");
    assert!((clamped[0].confidence.unwrap() - 0.35).abs() < 1e-6);

    // Empty and separator-only outputs produce no words.
    assert!(parse(&[], &spans, 1000).is_empty());
    assert!(parse(&[tok(1, "▁", 0.9), tok(2, " ", 0.9)], &[], 1000).is_empty());

    // Missing/mismatched spans fall back to monotonic proportional times
    // covering the whole chunk.
    let proportional = parse(&tokens, &[], 1000);
    assert_eq!(proportional.len(), 2, "{proportional:?}");
    assert_eq!(proportional.first().map(|w| w.start_ms), Some(0));
    assert_eq!(proportional.last().map(|w| w.end_ms), Some(1000));
    assert!(
        proportional
            .windows(2)
            .all(|p| p[1].start_ms >= p[0].start_ms)
    );
    let mismatched = parse(&tokens, &spans[..1], 1000);
    assert_eq!(
        mismatched
            .iter()
            .map(|w| (w.start_ms, w.end_ms))
            .collect::<Vec<_>>(),
        proportional
            .iter()
            .map(|w| (w.start_ms, w.end_ms))
            .collect::<Vec<_>>()
    );
    // A zero-duration chunk never divides by zero or goes backwards.
    let zero = parse(&tokens, &spans, 0);
    assert!(
        zero.iter().all(|w| w.start_ms == 0 && w.end_ms == 0),
        "{zero:?}"
    );
}

#[cfg(test)]
#[test]
fn m101_t5b_cohere_repetition_guard_and_cancel() {
    use std::collections::HashMap;

    // One-layer decoder with zeroed blocks: the hidden state is just the
    // previous token's embedding, so token 5 (prompt) always predicts
    // token 6 — an endless repetition the guard must cut off.
    let mut config = crate::nano_config();
    config.decoder_hidden_size = 8;
    config.decoder_attention_heads = 2;
    config.decoder_key_value_heads = 1;
    config.decoder_layers = 1;
    config.decoder_intermediate_size = 16;
    config.vocab_size = 16;
    config.decoder_start_token_id = 10;
    config.max_position_embeddings = 64;
    config.validate().expect("test config");

    let device = Device::Cpu;
    let zero = |shape: Vec<usize>| Tensor::zeros(shape, DType::F32, &device).unwrap();
    let ones = |n: usize| Tensor::ones(n, DType::F32, &device).unwrap();
    let mut embed_values = vec![0.0f32; 16 * 8];
    // Token 5 (prompt) and token 6 (the repeating winner) share a strong
    // first coordinate so each predicts the other / itself maximally.
    embed_values[5 * 8] = 10.0;
    embed_values[6 * 8] = 10.0;
    embed_values[6 * 8 + 1] = 10.0;
    embed_values[5 * 8 + 1] = 10.0;
    let mut tensors: HashMap<String, Tensor> = HashMap::new();
    let root = "transf_decoder._decoder";
    tensors.insert(
        format!("{root}.embedding.token_embedding.weight"),
        Tensor::from_vec(embed_values, (16, 8), &device).unwrap(),
    );
    tensors.insert(format!("{root}.final_norm.weight"), ones(8));
    let layer = format!("{root}.layers.0");
    for norm in ["self_norm", "cross_norm", "ffn_norm"] {
        tensors.insert(format!("{layer}.{norm}.weight"), ones(8));
    }
    for attn in ["self_attention", "cross_attention"] {
        let kv_dim = if attn == "self_attention" { 4 } else { 8 };
        for (part, shape) in [
            ("q_proj.weight", vec![8, 8]),
            ("k_proj.weight", vec![kv_dim, 8]),
            ("v_proj.weight", vec![kv_dim, 8]),
            ("o_proj.weight", vec![8, 8]),
        ] {
            tensors.insert(format!("{layer}.{attn}.{part}"), zero(shape));
        }
        tensors.insert(format!("{layer}.{attn}.q_norm.weight"), ones(4));
        tensors.insert(format!("{layer}.{attn}.k_norm.weight"), ones(4));
    }
    tensors.insert(format!("{layer}.ffn.gate_proj.weight"), zero(vec![16, 8]));
    tensors.insert(format!("{layer}.ffn.up_proj.weight"), zero(vec![16, 8]));
    tensors.insert(format!("{layer}.ffn.down_proj.weight"), zero(vec![8, 16]));
    let vb = VarBuilder::from_tensors(tensors, DType::F32, &device);
    let decoder = CohereDecoder::new_with_quantized(
        &vb,
        &QuantizedWeights::default(),
        &config,
        device.clone(),
    )
    .expect("decoder loads");
    let encoder_out = Tensor::zeros((1, 3, 8), DType::F32, &device).unwrap();
    let resolve = |id: u32| -> String {
        match id {
            6 => "▁again".to_owned(),
            5 => "▁start".to_owned(),
            _ => String::new(),
        }
    };

    // Repetition: token 6 repeats; the guard truncates to one copy and
    // finishes instead of running to the token cap.
    assert_eq!(repetition_truncation(&[6, 6, 6]), None);
    assert_eq!(repetition_truncation(&[6, 6, 6, 6]), Some(1));
    assert_eq!(repetition_truncation(&[1, 2, 1, 2, 1, 2, 1, 2]), Some(2));
    let decoded = decode_chunk(
        &decoder,
        &CohereDecodeParams {
            encoder_out: &encoder_out,
            prompt: &[5],
            eos_token_id: 3,
            no_speech_token_id: None,
            suppress: &[5],
            cancel: &AtomicBool::new(false),
            resolve_text: &resolve,
        },
    )
    .expect("repeating decode finishes cleanly");
    assert_eq!(decoded.len(), 1, "one copy kept: {decoded:?}");
    assert_eq!(decoded[0].id, 6);
    assert!(decoded[0].prob.is_finite() && (0.0..=1.0).contains(&decoded[0].prob));

    // Cancellation before the first token stops decoding immediately.
    let cancelled = decode_chunk(
        &decoder,
        &CohereDecodeParams {
            encoder_out: &encoder_out,
            prompt: &[5],
            eos_token_id: 3,
            no_speech_token_id: None,
            suppress: &[5],
            cancel: &AtomicBool::new(true),
            resolve_text: &resolve,
        },
    );
    assert!(
        matches!(cancelled, Err(TranscribeError::Cancelled)),
        "{cancelled:?}"
    );
    let cancel = AtomicBool::new(false);
    let cancelling_resolver = |id| {
        cancel.store(true, Ordering::Relaxed);
        resolve(id)
    };
    let mut params = CohereDecodeParams {
        encoder_out: &encoder_out,
        prompt: &[5],
        eos_token_id: 3,
        no_speech_token_id: None,
        suppress: &[5],
        cancel: &cancel,
        resolve_text: &cancelling_resolver,
    };
    assert!(matches!(
        decode_chunk(&decoder, &params),
        Err(TranscribeError::Cancelled)
    ));
    cancel.store(false, Ordering::Relaxed);
    params.resolve_text = &resolve;
    params.no_speech_token_id = Some(6);
    assert!(decode_chunk(&decoder, &params).unwrap().is_empty());
    params.no_speech_token_id = None;
    params.eos_token_id = 6;
    assert!(decode_chunk(&decoder, &params).unwrap().is_empty());
    let long_prompt = vec![5; config.max_position_embeddings + 1];
    params.prompt = &long_prompt;
    assert!(matches!(
        decode_chunk(&decoder, &params),
        Err(TranscribeError::Run(_))
    ));
    let too_many_frames = Tensor::zeros((1, 4097, 8), DType::F32, &device).unwrap();
    assert!(decoder.new_state(&too_many_frames, &cancel, 64).is_err());
    let mut state = decoder.new_state(&encoder_out, &cancel, 64).unwrap();
    state.position = config.max_position_embeddings;
    assert!(matches!(
        decoder.step(&mut state, 5),
        Err(TranscribeError::Run(_))
    ));
}

#[cfg(test)]
fn m101_t5b_test_tokenizer(vocab: serde_json::Value, decoder: serde_json::Value) -> Tokenizer {
    let added: Vec<_> = vocab
        .as_object()
        .unwrap()
        .iter()
        .filter(|(name, _)| name.starts_with("<|") || *name == "<pad>" || *name == "<unk>")
        .map(|(name, id)| {
            serde_json::json!({
                "id": id, "content": name, "single_word": false, "lstrip": false,
                "rstrip": false, "normalized": false, "special": true,
            })
        })
        .collect();
    Tokenizer::from_bytes(
        serde_json::to_vec(&serde_json::json!({
            "version": "1.0", "truncation": null, "padding": null, "added_tokens": added,
            "normalizer": null, "pre_tokenizer": {"type": "Whitespace"},
            "post_processor": null, "decoder": decoder,
            "model": {"type": "WordLevel", "unk_token": "<unk>", "vocab": vocab}
        }))
        .unwrap(),
    )
    .unwrap()
}

#[cfg(test)]
#[test]
fn m101_t5b_ctc_labels_and_partial_native_alignment() {
    let mut tokenizer = m101_t5b_test_tokenizer(
        serde_json::json!({"<unk>":0,"hello":1,"world":2,"strasse":3,"▁":4}),
        serde_json::Value::Null,
    );
    tokenizer
        .with_normalizer(Some(tokenizers::normalizers::Prepend::new("▁".to_owned())))
        .unwrap();
    assert_eq!(tokenizer.encode("hello", false).unwrap().get_ids(), &[4, 1]);
    let blank = alignment_blank(&tokenizer, 5).unwrap();
    assert_eq!(blank, 4);
    let encode = |word| encode_alignment_word(&tokenizer, word, blank, Some(0), 5);
    assert_eq!(encode("Hello"), Some(vec![1]));
    assert_eq!(encode("ＨＥＬＬＯ"), encode("hello"));
    assert_eq!(encode("WORLD"), Some(vec![2]));
    assert_eq!(encode("Straẞe"), Some(vec![3]));
    assert_eq!(encode("!"), None);
    let tokens = vec![encode("Hello").unwrap(), encode("WORLD").unwrap()];
    // Leading silence, two labels separated by blank, then trailing silence.
    let log_probs: Vec<Vec<f32>> = [4, 4, 1, 4, 2, 2, 4]
        .iter()
        .map(|&id| {
            let mut row = vec![-80.0; 5];
            row[id] = -0.1;
            row
        })
        .collect();
    let cancel = AtomicBool::new(false);
    let cancelled = || cancel.load(Ordering::Relaxed);
    let spans = align_ctc_words(&log_probs, &tokens, blank, 80.0, cancelled).unwrap();
    assert_eq!((spans[0].start_ms, spans[0].end_ms), (160, 240));
    assert_eq!((spans[1].start_ms, spans[1].end_ms), (320, 480));
    let groups = group_cohere_words(&[
        CohereDecodedToken {
            id: 1,
            text: "▁Hello".to_owned(),
            prob: 0.3,
        },
        CohereDecodedToken {
            id: 2,
            text: "▁!".to_owned(),
            prob: 0.4,
        },
        CohereDecodedToken {
            id: 3,
            text: "▁WORLD".to_owned(),
            prob: 0.5,
        },
    ]);
    let (indices, targets) = alignment_targets(&groups, &tokenizer, blank, 5, &cancel).unwrap();
    assert_eq!(indices, [0, 2]);
    assert_eq!(targets, tokens);
    let spans = fill_unaligned_spans(&groups, &indices, &spans, 560);
    let words = parse_cohere_word_timestamps(groups, &spans, 560);
    assert_eq!(
        words
            .iter()
            .map(|w| (w.text.as_str(), w.start_ms, w.end_ms))
            .collect::<Vec<_>>(),
        vec![("Hello", 160, 240), ("!", 240, 320), ("WORLD", 320, 480)]
    );
    assert!((words[0].confidence.unwrap() - (0.3 + (-0.1f32).exp()) / 2.0).abs() < 1e-6);
    assert_eq!(words[1].confidence, Some(0.4));
    assert!(align_ctc_words(&log_probs, &tokens, 5, 80.0, cancelled).is_none());
    assert!(align_ctc_words(&log_probs, &[vec![blank]], blank, 80.0, cancelled).is_none());
    assert!(align_ctc_words(&log_probs, &[vec![1; 8]], blank, 80.0, cancelled).is_none());
    assert!(!alignment_cells_ok(438, 1_000_000));
    assert!(alignment_cells_ok(438, 14965));
    let checks = std::cell::Cell::new(0);
    assert!(
        align_ctc_words(&log_probs, &tokens, blank, 80.0, || {
            checks.set(checks.get() + 1);
            if checks.get() == 3 {
                cancel.store(true, Ordering::Relaxed);
            }
            cancelled()
        })
        .is_none()
    );
    assert_eq!(checks.get(), 3, "alignment stops during Viterbi");
}

#[cfg(test)]
#[test]
fn m101_t5b_prompt_and_tokenizer_byte_fallback() {
    let tokenizer = m101_t5b_test_tokenizer(
        serde_json::json!({
            "<unk>":0,"<|nospeech|>":1,"<pad>":2,"<|endoftext|>":3,
            "<|startoftranscript|>":4,"▁":5,"<|startofcontext|>":6,
            "<|pnc|>":7,"<|verbatim|>":8,"<|en|>":9,"▁A":10,
            "<0xC9>":11,"<0xB8>":12,"▁word":13
        }),
        serde_json::json!({"type":"Sequence","decoders":[
            {"type":"Replace","pattern":{"String":"▁"},"content":" "},
            {"type":"ByteFallback"},{"type":"Fuse"},{"type":"Strip","content":" ","start":1,"stop":0}
        ]}),
    );
    let mut config = crate::nano_config();
    config.vocab_size = 14;
    config.decoder_start_token_id = 5;
    let specials = cohere_specials(&tokenizer, &config).unwrap();
    assert_eq!(specials.prompt, [5, 6, 4, 7, 8, 9]);
    assert_eq!(specials.no_speech, 1);
    let tokens: Vec<_> = [10, 5, 11, 12, 13]
        .into_iter()
        .map(|id| CohereDecodedToken {
            id,
            text: tokenizer.id_to_token(id).unwrap(),
            prob: 0.8,
        })
        .collect();
    let groups = decoded_word_groups(&tokenizer, &tokens);
    assert_eq!(
        groups.iter().map(|g| g.text.as_str()).collect::<Vec<_>>(),
        ["A", "ɸ", "word"]
    );
    assert_eq!(groups[1].probs, [0.8, 0.8]);
    config.decoder_start_token_id = 6;
    assert!(cohere_specials(&tokenizer, &config).is_err());
}

#[cfg(test)]
#[test]
fn m101_t5b_boundary_equations_and_ordered_refinement() {
    let enc = vec![vec![10.0; BOUNDARY_HIDDEN], vec![20.0; BOUNDARY_HIDDEN]];
    let phases: Vec<_> = (0..8).map(|i| vec![i as f32; BOUNDARY_HIDDEN]).collect();
    let up = upsample_boundary(&enc, &phases, 9).unwrap();
    assert_eq!(up[7 * BOUNDARY_HIDDEN], 17.0);
    assert_eq!(up[8 * BOUNDARY_HIDDEN], 20.0);
    let device = Device::Cpu;
    let tensor =
        |values: &[f32], shape: Vec<usize>| Tensor::from_slice(values, shape, &device).unwrap();
    let norm = GroupNorm::new(
        tensor(&[1., 1.], vec![2]),
        tensor(&[0., 0.], vec![2]),
        2,
        1,
        1e-5,
    )
    .unwrap();
    // Different channel means, and a nonidentity convolution. Mean=3,
    // variance=5 over the four input samples.
    let block = BoundaryBlock {
        norm,
        conv: Conv1d::new(
            tensor(&[2., 0., 0., -1.], vec![2, 2, 1]),
            None,
            Conv1dConfig::default(),
        ),
        pw: Conv1d::new(
            tensor(&[1., 0., 0., 1.], vec![2, 2, 1]),
            None,
            Conv1dConfig::default(),
        ),
    };
    let h = tensor(&[0., 2., 4., 6.], vec![1, 2, 2]);
    let output = block
        .forward(&h)
        .unwrap()
        .flatten_all()
        .unwrap()
        .to_vec1::<f32>()
        .unwrap();
    // Hand-evaluated GELU on [-6,-2,-1,-3]/sqrt(5+eps), plus the residual.
    let expected = [-0.0098, 1.834, 3.8536, 5.8793];
    for (actual, expected) in output.iter().zip(expected) {
        assert!((actual - expected).abs() < 0.003, "{output:?}");
    }
    let mut spans = [
        CohereWordSpan {
            start_ms: 160,
            end_ms: 240,
            confidence: 0.8,
        },
        CohereWordSpan {
            start_ms: 320,
            end_ms: 480,
            confidence: 0.9,
        },
    ];
    let mut scores = [vec![-30.0; 61], vec![-30.0; 61]];
    for i in [12, 34] {
        scores[0][i] = 0.0;
    }
    for i in [23, 45] {
        scores[1][i] = 0.0;
    }
    let cancel = AtomicBool::new(false);
    refine_with_boundary(&mut spans, &scores, 600, &cancel).unwrap();
    assert_eq!((spans[0].start_ms, spans[0].end_ms), (120, 230));
    assert_eq!((spans[1].start_ms, spans[1].end_ms), (340, 450));
    let original = spans;
    assert!(refine_with_boundary(&mut spans, &scores, 100, &cancel).is_none());
    assert_eq!(spans, original);
    cancel.store(true, Ordering::Relaxed);
    assert!(refine_with_boundary(&mut spans, &scores, 600, &cancel).is_none());
    assert_eq!(spans, original);
}

#[cfg(test)]
#[test]
fn m101_t5b_incremental_grouped_attention_logits() {
    let device = Device::Cpu;
    let linear = |values: &[f32], out: usize, input: usize| {
        QLinear::dense(
            Tensor::from_slice(values, (out, input), &device).unwrap(),
            None,
        )
    };
    let norm = |dim| Tensor::ones(dim, DType::F32, &device).unwrap();
    let identity = [
        1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
    ];
    let attention = |kv_heads| {
        let kv_dim = kv_heads * 2;
        DecoderAttention {
            q_proj: linear(&identity, 4, 4),
            k_proj: linear(&identity[..kv_dim * 4], kv_dim, 4),
            v_proj: linear(&identity[..kv_dim * 4], kv_dim, 4),
            o_proj: linear(&identity, 4, 4),
            q_norm: norm(2),
            k_norm: norm(2),
            q_heads: 2,
            kv_heads,
            head_dim: 2,
        }
    };
    let embeddings = [
        [1., 0., 0., 1.],
        [0., 1., 1., 0.],
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [0., 0., 0., 1.],
    ];
    let embed = Tensor::from_vec(embeddings.concat(), (6, 4), &device).unwrap();
    let mut config = crate::nano_config();
    config.decoder_hidden_size = 4;
    config.decoder_attention_heads = 2;
    config.decoder_key_value_heads = 1;
    config.decoder_layers = 1;
    config.vocab_size = 6;
    let (rope_cos, rope_sin) = build_rope_cache(
        64,
        config.decoder_head_dim(),
        config.rope_theta,
        DType::F32,
        &device,
    )
    .unwrap();
    let decoder = CohereDecoder {
        config,
        lm_head: None,
        embed_t: Some(embed.transpose(0, 1).unwrap()),
        embed,
        final_norm: norm(4),
        rope_cos,
        rope_sin,
        device: device.clone(),
        layers: vec![DecoderLayerNet {
            self_norm: norm(4),
            self_attn: attention(1),
            cross_norm: norm(4),
            cross_attn: attention(2),
            ffn_norm: norm(4),
            ffn: DecoderFfn {
                gate: linear(&[0.; 16], 4, 4),
                up: linear(&[0.; 16], 4, 4),
                down: linear(&[0.; 16], 4, 4),
            },
        }],
    };
    let encoder = [[1., 2., 3., 4.], [2., -1., 0.5, 1.]];
    let encoder_tensor = Tensor::from_vec(encoder.concat(), (1, 2, 4), &device).unwrap();
    let mut state = decoder
        .new_state(&encoder_tensor, &AtomicBool::new(false), 2)
        .unwrap();

    // Scalar reference to causal attention with two Q heads sharing one
    // self KV head. Cross K/V remain separate for both heads.
    let rms = |x: &[f32]| -> Vec<f32> {
        let d = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32
            + decoder.config.rms_norm_eps as f32)
            .sqrt();
        x.iter().map(|v| v / d).collect()
    };
    let rotate = |x: &[f32], pos: usize| -> [f32; 2] {
        let (s, c) = (pos as f32).sin_cos();
        [x[0] * c - x[1] * s, x[0] * s + x[1] * c]
    };
    let context = |q: &[f32], keys: &[[f32; 2]], values: &[[f32; 2]]| -> [f32; 2] {
        let mass: Vec<_> = keys
            .iter()
            .map(|k| ((q[0] * k[0] + q[1] * k[1]) / 2.0f32.sqrt()).exp())
            .collect();
        let total = mass.iter().sum::<f32>();
        let mut output = [0.; 2];
        for (m, v) in mass.iter().zip(values) {
            output[0] += m * v[0] / total;
            output[1] += m * v[1] / total;
        }
        output
    };
    let mut keys = Vec::new();
    let mut values = Vec::new();
    for pos in 0..2 {
        let mut h = embeddings[pos];
        let n = rms(&h);
        keys.push(rotate(&rms(&n[..2]), pos));
        values.push([n[0], n[1]]);
        for head in 0..2 {
            let offset = head * 2;
            let q = rotate(&rms(&n[offset..offset + 2]), pos);
            let c = context(&q, &keys, &values);
            h[offset] += c[0];
            h[offset + 1] += c[1];
        }
        let n = rms(&h);
        for head in 0..2 {
            let offset = head * 2;
            let cross_keys: Vec<_> = encoder
                .iter()
                .map(|row| {
                    let k = rms(&row[offset..offset + 2]);
                    [k[0], k[1]]
                })
                .collect();
            let cross_values: Vec<_> = encoder
                .iter()
                .map(|row| [row[offset], row[offset + 1]])
                .collect();
            let c = context(&rms(&n[offset..offset + 2]), &cross_keys, &cross_values);
            h[offset] += c[0];
            h[offset + 1] += c[1];
        }
        let n = rms(&h);
        let expected: Vec<f32> = embeddings
            .iter()
            .map(|e| e.iter().zip(&n).map(|(a, b)| a * b).sum())
            .collect();
        let logits = decoder.step(&mut state, pos as u32).unwrap();
        for (actual, expected) in logits.iter().zip(expected) {
            assert!(
                (actual - expected).abs() < 1e-5,
                "position {pos}: {logits:?}, expected {expected}"
            );
        }
    }
}

#[cfg(test)]
#[test]
fn m101_t5b_nonrepeating_generation_hits_hard_budget() {
    let device = Device::Cpu;
    let dim = 12;
    let zero = |out, input| {
        QLinear::dense(
            Tensor::zeros((out, input), DType::F32, &device).unwrap(),
            None,
        )
    };
    let norm = |dim| Tensor::ones(dim, DType::F32, &device).unwrap();
    let embed = Tensor::eye(dim, DType::F32, &device).unwrap();
    let attention = || DecoderAttention {
        q_proj: zero(dim, dim),
        k_proj: zero(dim, dim),
        v_proj: zero(dim, dim),
        o_proj: zero(dim, dim),
        q_norm: norm(6),
        k_norm: norm(6),
        q_heads: 2,
        kv_heads: 2,
        head_dim: 6,
    };
    // A nine-token cycle has no consecutive repeats of spans 1..=8.
    let mut next = vec![0.0f32; dim * dim];
    for id in 0..9 {
        next[((id + 1) % 9) * dim + id] = 4.0;
    }
    let mut config = crate::nano_config();
    config.decoder_hidden_size = dim;
    config.decoder_attention_heads = 2;
    config.decoder_key_value_heads = 2;
    config.decoder_layers = 1;
    config.vocab_size = dim;
    let (rope_cos, rope_sin) = build_rope_cache(
        64,
        config.decoder_head_dim(),
        config.rope_theta,
        DType::F32,
        &device,
    )
    .unwrap();
    let mut decoder = CohereDecoder {
        config,
        lm_head: None,
        embed_t: Some(embed.clone()),
        embed: embed.clone(),
        final_norm: norm(dim),
        rope_cos,
        rope_sin,
        device: device.clone(),
        layers: vec![DecoderLayerNet {
            self_norm: norm(dim),
            self_attn: attention(),
            cross_norm: norm(dim),
            cross_attn: attention(),
            ffn_norm: norm(dim),
            ffn: DecoderFfn {
                gate: QLinear::dense(embed.clone(), None),
                up: QLinear::dense(embed, None),
                down: QLinear::dense(Tensor::from_vec(next, (dim, dim), &device).unwrap(), None),
            },
        }],
    };
    let encoder_out = Tensor::zeros((1, 1, dim), DType::F32, &device).unwrap();
    let params = CohereDecodeParams {
        encoder_out: &encoder_out,
        prompt: &[0],
        eos_token_id: 11,
        no_speech_token_id: None,
        suppress: &[],
        cancel: &AtomicBool::new(false),
        resolve_text: &|id| id.to_string(),
    };
    decoder.config.max_position_embeddings = 16;
    let short = decode_chunk(&decoder, &params).unwrap();
    assert_eq!(short.len(), 15);
    decoder.config.max_position_embeddings = 4096;
    let full = decode_chunk(&decoder, &params).unwrap();
    assert_eq!(full.len(), MAX_DECODE_TOKENS);
    assert!(
        full.iter()
            .enumerate()
            .all(|(i, t)| t.id as usize == (i + 1) % 9)
    );
}

#[test]
fn m107_s7_batched_attention_matches_per_head_loop() {
    // Reference: the old one-head-at-a-time attention, computed with a
    // narrow + matmul per head over the shared KV head.
    let device = Device::Cpu;
    let q = Tensor::randn(0f32, 1.0, (1, 4, 1, 8), &device).unwrap();
    let k = Tensor::randn(0f32, 1.0, (1, 2, 5, 8), &device).unwrap();
    let v = Tensor::randn(0f32, 1.0, (1, 2, 5, 8), &device).unwrap();
    let actual = attention_step(&q, &k, &v).unwrap();
    let scale = 8f64.sqrt();
    let mut heads_out = Vec::new();
    for head in 0..4 {
        let kv_head = head / 2;
        let q_head = q.narrow(1, head, 1).unwrap();
        let k_head = k.narrow(1, kv_head, 1).unwrap();
        let v_head = v.narrow(1, kv_head, 1).unwrap();
        let scores = q_head
            .matmul(&k_head.transpose(2, 3).unwrap().contiguous().unwrap())
            .unwrap();
        let weights = candle_nn::ops::softmax(&(&scores / scale).unwrap(), 3).unwrap();
        heads_out.push(weights.matmul(&v_head).unwrap());
    }
    let expected = Tensor::cat(&heads_out, 1)
        .unwrap()
        .transpose(1, 2)
        .unwrap()
        .reshape((1, 1, 32))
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
    assert!(max_diff < 1e-6, "max_diff={max_diff}");
}

#[test]
fn m107_s7_cached_rope_matches_scalar_rotation() {
    // The cached tables must reproduce the rotate-half rotation the
    // per-position trig used to compute, including position 0 (angles
    // all zero, so q/k pass through unchanged).
    let device = Device::Cpu;
    let (cos, sin) = build_rope_cache(4, 4, 10_000.0, DType::F32, &device).unwrap();
    let x = Tensor::new(&[[[[1f32, 2., 3., 4.], [5., 6., 7., 8.]]]], &device).unwrap();
    let (q, _k) = apply_rope_single_cached(
        &x,
        &x,
        &cos.narrow(2, 0, 1).unwrap(),
        &sin.narrow(2, 0, 1).unwrap(),
    )
    .unwrap();
    let flat = |t: &Tensor| t.flatten_all().unwrap().to_vec1::<f32>().unwrap();
    assert_eq!(flat(&q), flat(&x));
    // Position 1, head_dim 4: angles are [1, 0.01], so the rotation is
    // [x0*c0 - x2*s0, x1*c1 - x3*s1, x2*c0 + x0*s0, x3*c1 + x1*s1].
    let (q1, _k1) = apply_rope_single_cached(
        &x,
        &x,
        &cos.narrow(2, 1, 1).unwrap(),
        &sin.narrow(2, 1, 1).unwrap(),
    )
    .unwrap();
    let all = flat(&q1);
    let row = &all[4..8];
    let (s0, c0) = 1f32.sin_cos();
    let (s1, c1) = 0.01f32.sin_cos();
    let expected = [
        5. * c0 - 7. * s0,
        6. * c1 - 8. * s1,
        7. * c0 + 5. * s0,
        8. * c1 + 6. * s1,
    ];
    for (actual, want) in row.iter().zip(expected) {
        assert!((actual - want).abs() < 1e-6, "{row:?} vs {expected:?}");
    }
}
