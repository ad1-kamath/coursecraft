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
//! decoded words. When those heads or the alignment tokenizer are missing
//! or unusable, words fall back to monotonic proportional spans over the
//! chunk, so hostile audio can never hang or produce backwards times.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{DType, Device, Tensor};
use candle_nn::{Conv1d, Conv1dConfig, Linear, Module, VarBuilder};
use coursecraft_course::TranscriptWord;
use tokenizers::Tokenizer;

use crate::TranscribeError;
use crate::device::select_device;
use crate::safetensors_safe::{load_sharded_or_single, read_model_json};

use super::config::{CohereTranscribeConfig, MAX_CONFIG_BYTES};
use super::encoder::{CohereAudioEncoder, linear_with_optional_bias, rms_norm};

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
    in_dim: usize,
    out_dim: usize,
) -> Result<Linear, TranscribeError> {
    linear_with_optional_bias(vb, in_dim, out_dim, false)
}

/// One decoded token: its id, its text piece, and the softmax probability
/// the decoder assigned to it.
#[derive(Debug, Clone, PartialEq)]
pub struct CohereDecodedToken {
    pub id: u32,
    pub text: String,
    pub prob: f32,
}

/// One attention block (self or cross) with optional q/k RMSNorm.
#[derive(Debug)]
struct DecoderAttention {
    q_proj: Linear,
    k_proj: Linear,
    v_proj: Linear,
    o_proj: Linear,
    q_norm: Option<Tensor>,
    k_norm: Option<Tensor>,
    q_heads: usize,
    kv_heads: usize,
    head_dim: usize,
}

impl DecoderAttention {
    fn load(
        vb: &VarBuilder,
        config: &CohereTranscribeConfig,
        q_heads: usize,
        kv_heads: usize,
    ) -> Result<Self, TranscribeError> {
        let dec = config.decoder_hidden_size;
        let head_dim = config.decoder_head_dim();
        let kv_dim = kv_heads.saturating_mul(head_dim);
        let opt_norm = |prefix: &str| -> Option<Tensor> {
            if vb.pp(prefix).contains_tensor("weight") {
                vb.pp(prefix).get(head_dim, "weight").ok()
            } else {
                None
            }
        };
        Ok(Self {
            q_proj: bias_free_linear(&vb.pp("q_proj"), dec, dec)?,
            k_proj: bias_free_linear(&vb.pp("k_proj"), dec, kv_dim)?,
            v_proj: bias_free_linear(&vb.pp("v_proj"), dec, kv_dim)?,
            o_proj: bias_free_linear(&vb.pp("o_proj"), dec, dec)?,
            q_norm: opt_norm("q_norm"),
            k_norm: opt_norm("k_norm"),
            q_heads,
            kv_heads,
            head_dim,
        })
    }
}

/// Bias-free SwiGLU feed-forward block: `down(silu(gate(x)) * up(x))`.
#[derive(Debug)]
struct DecoderFfn {
    gate: Linear,
    up: Linear,
    down: Linear,
}

impl DecoderFfn {
    fn load(vb: &VarBuilder, config: &CohereTranscribeConfig) -> Result<Self, TranscribeError> {
        let dec = config.decoder_hidden_size;
        let inter = config.decoder_intermediate_size;
        Ok(Self {
            gate: bias_free_linear(&vb.pp("gate_proj"), dec, inter)?,
            up: bias_free_linear(&vb.pp("up_proj"), dec, inter)?,
            down: bias_free_linear(&vb.pp("down_proj"), inter, dec)?,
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

fn first_prefix_with(vb: &VarBuilder, candidates: &[&str], leaf: &str) -> Option<String> {
    for candidate in candidates {
        if vb.pp(candidate).contains_tensor(leaf) {
            return Some((*candidate).to_owned());
        }
    }
    None
}

impl DecoderLayerNet {
    fn load(vb: &VarBuilder, config: &CohereTranscribeConfig) -> Result<Self, TranscribeError> {
        let dec = config.decoder_hidden_size;
        let self_prefix = first_prefix_with(
            vb,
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
        let ffn_prefix = first_prefix_with(vb, &["ffn", "feed_forward", "mlp"], "gate_proj.weight")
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
                config,
                config.decoder_attention_heads,
                config.decoder_key_value_heads,
            )?,
            cross_norm: required_rms(
                vb,
                &[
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
                config,
                config.decoder_attention_heads,
                config.decoder_attention_heads,
            )?,
            ffn_norm: required_rms(
                vb,
                &[
                    "ffn_layer_norm",
                    "norm_ffn",
                    "feed_forward_layer_norm",
                    "post_attention_layernorm",
                ],
                dec,
                "decoder feed-forward",
            )?,
            ffn: DecoderFfn::load(&vb.pp(&ffn_prefix), config)?,
        })
    }
}

/// Rotary embeddings for a single position (incremental decoding), applied
/// to `[batch, heads, 1, head_dim]` tensors in rotate-half convention.
fn apply_rope_single(
    q: &Tensor,
    k: &Tensor,
    position: usize,
    theta: f64,
    device: &Device,
) -> Result<(Tensor, Tensor), TranscribeError> {
    let dims = q.dims();
    let head_dim = dims.get(3).copied().unwrap_or(0);
    if head_dim == 0 || !head_dim.is_multiple_of(2) {
        return Ok((q.clone(), k.clone()));
    }
    let half = head_dim / 2;
    let mut cos_values: Vec<f32> = Vec::with_capacity(head_dim);
    let mut sin_values: Vec<f32> = Vec::with_capacity(head_dim);
    let mut angles: Vec<f64> = Vec::with_capacity(half);
    for i in 0..half {
        let exponent = -2.0 * i as f64 / head_dim as f64;
        angles.push(position as f64 * theta.powf(exponent));
    }
    for &angle in &angles {
        cos_values.push(angle.cos() as f32);
    }
    for &angle in &angles {
        cos_values.push(angle.cos() as f32);
    }
    for &angle in &angles {
        sin_values.push(angle.sin() as f32);
    }
    for &angle in &angles {
        sin_values.push(angle.sin() as f32);
    }
    let cos = Tensor::from_vec(cos_values, (1, 1, 1, head_dim), device).map_err(run_err)?;
    let sin = Tensor::from_vec(sin_values, (1, 1, 1, head_dim), device).map_err(run_err)?;
    let rotate = |x: &Tensor| -> Result<Tensor, TranscribeError> {
        let first = x.narrow(3, 0, half).map_err(run_err)?;
        let second = x.narrow(3, half, half).map_err(run_err)?;
        let neg_second = (second * -1.0).map_err(run_err)?;
        let rotated = Tensor::cat(&[neg_second, first], 3).map_err(run_err)?;
        let straight = x.broadcast_mul(&cos).map_err(run_err)?;
        let spun = rotated.broadcast_mul(&sin).map_err(run_err)?;
        straight.broadcast_add(&spun).map_err(run_err)
    };
    Ok((rotate(q)?, rotate(k)?))
}

/// Attention for one new query position: `q` is `[batch, q_heads, 1, hd]`,
/// `k`/`v` are `[batch, kv_heads, T, hd]` (KV cache or precomputed cross
/// K/V). Returns merged heads `[batch, 1, q_heads * hd]`.
fn attention_step(q: &Tensor, k: &Tensor, v: &Tensor) -> Result<Tensor, TranscribeError> {
    let q_dims = q.dims();
    let (batch, heads, head_dim) = (q_dims[0], q_dims[1], q_dims.get(3).copied().unwrap_or(0));
    let kv_heads = k.dims().get(1).copied().unwrap_or(0);
    if kv_heads == 0 || heads == 0 || !heads.is_multiple_of(kv_heads) {
        return Err(run_err_msg("invalid attention head layout"));
    }
    let group = heads / kv_heads;
    let scale = (head_dim as f64).sqrt().max(1.0);
    let mut heads_out: Vec<Tensor> = Vec::with_capacity(heads);
    for head in 0..heads {
        let kv_head = head / group;
        let q_head = q.narrow(1, head, 1).map_err(run_err)?;
        let k_head = k.narrow(1, kv_head, 1).map_err(run_err)?;
        let v_head = v.narrow(1, kv_head, 1).map_err(run_err)?;
        let scores = q_head
            .matmul(&k_head.transpose(2, 3).map_err(run_err)?)
            .map_err(run_err)?;
        let scores = (scores / scale).map_err(run_err)?;
        let weights = candle_nn::ops::softmax(&scores, 3).map_err(run_err)?;
        heads_out.push(weights.matmul(&v_head).map_err(run_err)?);
    }
    let merged = Tensor::cat(&heads_out, 1).map_err(run_err)?;
    merged
        .transpose(1, 2)
        .map_err(run_err)?
        .reshape((batch, 1, heads.saturating_mul(head_dim)))
        .map_err(run_err)
}

fn run_err_msg(msg: &str) -> TranscribeError {
    TranscribeError::Run(format!("Cohere decoding failed: {msg}"))
}

/// Incremental decoding state for one chunk.
pub struct CohereDecodeState {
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
    embed_t: Tensor,
    final_norm: Tensor,
    layers: Vec<DecoderLayerNet>,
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
    pub fn new(
        vb: &VarBuilder,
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
        let mut root_found: Option<String> = None;
        'outer: for root in roots {
            for suffix in suffixes {
                let layer0 = join_prefix(root, &suffix.replace("{i}", "0"));
                if vb.pp(&layer0).contains_tensor("self_attn.q_proj.weight")
                    || vb
                        .pp(&layer0)
                        .contains_tensor("self_attention.q_proj.weight")
                {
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
        let embed_t = embed.transpose(0, 1).map_err(weight_err)?;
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
                if vb.pp(&layer0).contains_tensor("self_attn.q_proj.weight")
                    || vb
                        .pp(&layer0)
                        .contains_tensor("self_attention.q_proj.weight")
                {
                    chosen = suffix;
                    break;
                }
            }
            chosen
        };
        let mut layers: Vec<DecoderLayerNet> = Vec::with_capacity(config.decoder_layers);
        for i in 0..config.decoder_layers {
            let prefix = join_prefix(&root, &layer_suffix.replace("{i}", &i.to_string()));
            layers.push(DecoderLayerNet::load(&vb.pp(&prefix), config)?);
        }
        Ok(Self {
            config: config.clone(),
            embed,
            embed_t,
            final_norm,
            layers,
            device,
        })
    }

    /// Starts decoding over `encoder_out` (`[1, T_enc, decoder_hidden]`),
    /// precomputing every layer's cross-attention K/V once.
    pub fn new_state(&self, encoder_out: &Tensor) -> Result<CohereDecodeState, TranscribeError> {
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
        let head_dim = self.config.decoder_head_dim();
        let mut cross_k: Vec<Tensor> = Vec::with_capacity(self.layers.len());
        let mut cross_v: Vec<Tensor> = Vec::with_capacity(self.layers.len());
        for layer in &self.layers {
            let attn = &layer.cross_attn;
            let k = attn.k_proj.forward(encoder_out).map_err(run_err)?;
            let mut k = k
                .reshape((1, frames, attn.kv_heads, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?;
            if let Some(norm) = &attn.k_norm {
                k = rms_norm(&k, norm, self.config.rms_norm_eps, 3)?;
            }
            let v = attn.v_proj.forward(encoder_out).map_err(run_err)?;
            let v = v
                .reshape((1, frames, attn.kv_heads, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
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
    pub fn step(
        &self,
        state: &mut CohereDecodeState,
        token_id: u32,
    ) -> Result<Vec<f32>, TranscribeError> {
        let token = usize::try_from(token_id).unwrap_or(usize::MAX);
        if token >= self.config.vocab_size {
            return Err(run_err_msg("a generated token is outside the vocabulary"));
        }
        let position = state.position;
        let eps = self.config.rms_norm_eps;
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
            let mut q = layer
                .self_attn
                .q_proj
                .forward(&normed)
                .map_err(run_err)?
                .reshape((1, 1, self_heads, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?;
            if let Some(norm) = &layer.self_attn.q_norm {
                q = rms_norm(&q, norm, eps, 3)?;
            }
            let mut k_new = layer
                .self_attn
                .k_proj
                .forward(&normed)
                .map_err(run_err)?
                .reshape((1, 1, self_kv, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?;
            if let Some(norm) = &layer.self_attn.k_norm {
                k_new = rms_norm(&k_new, norm, eps, 3)?;
            }
            let (q, k_new) =
                apply_rope_single(&q, &k_new, position, self.config.rope_theta, &self.device)?;
            let v_new = layer
                .self_attn
                .v_proj
                .forward(&normed)
                .map_err(run_err)?
                .reshape((1, 1, self_kv, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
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
            let mut q = layer
                .cross_attn
                .q_proj
                .forward(&normed)
                .map_err(run_err)?
                .reshape((1, 1, cross_heads, head_dim))
                .map_err(run_err)?
                .transpose(1, 2)
                .map_err(run_err)?;
            if let Some(norm) = &layer.cross_attn.q_norm {
                q = rms_norm(&q, norm, eps, 3)?;
            }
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
        let logits = flat.matmul(&self.embed_t).map_err(run_err)?;
        logits
            .squeeze(0)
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
        suppress,
        cancel,
        resolve_text,
    } = params;
    if prompt.is_empty() {
        return Err(run_err_msg("empty decoder prompt"));
    }
    let budget = MAX_DECODE_TOKENS.min(
        decoder
            .config
            .max_position_embeddings
            .saturating_sub(prompt.len()),
    );
    let mut state = decoder.new_state(encoder_out)?;
    let mut last_logits: Vec<f32> = Vec::new();
    for &token in *prompt {
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        last_logits = decoder.step(&mut state, token)?;
    }
    let mut generated: Vec<(u32, f32)> = Vec::new();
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
        let prob = probs.get(next).copied().unwrap_or(0.0);
        generated.push((next_id, clamp_prob(prob)));
        let ids: Vec<u32> = generated.iter().map(|(id, _)| *id).collect();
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
    let mut out = Vec::with_capacity(generated.len());
    for (id, prob) in generated {
        out.push(CohereDecodedToken {
            id,
            text: resolve_text(id),
            prob,
        });
    }
    Ok(out)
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
            });
        } else if let Some(last) = groups.last_mut() {
            last.text.push_str(cleaned);
            last.probs.push(prob);
        }
        pending_break = ends_word(&piece.text);
    }
    groups
        .into_iter()
        .filter(|g| !g.text.trim().is_empty())
        .collect()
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

/// Turns decoded tokens plus native aligned spans into monotonic words.
///
/// When `spans` holds exactly one span per grouped word, those spans are
/// used (clamped into the chunk, forced monotonic, confidences clamped to
/// `0.0..=1.0` with non-finite values falling back to the mean token
/// probability). Otherwise — empty, mismatched or hostile spans — words
/// are spread proportionally over the chunk by character count. Empty or
/// separator-only token streams yield no words. This never panics.
#[must_use]
pub fn parse_cohere_word_timestamps(
    tokens: &[CohereDecodedToken],
    spans: &[CohereWordSpan],
    chunk_duration_ms: u64,
) -> Vec<TranscriptWord> {
    let groups = group_cohere_words(tokens);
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
            clamp_prob(span_confidence)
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
    let mut prev_start = 0u64;
    for w in &mut words {
        w.start_ms = w.start_ms.min(chunk_duration_ms).max(prev_start);
        w.end_ms = w.end_ms.min(chunk_duration_ms).max(w.start_ms);
        prev_start = w.start_ms;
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
const BOUNDARY_WINDOW_FRAMES: i64 = 48;
/// Per-frame distance penalty when snapping to a boundary (processor
/// config default, applied against boundary probabilities).
const BOUNDARY_PENALTY: f64 = 0.05;
/// Minimum word duration in 10 ms frames (processor config default).
const BOUNDARY_MIN_FRAMES: u64 = 6;
/// Caps for hostile alignment workspaces.
const MAX_ALIGNMENT_CELLS: usize = 16_000_000;
const MAX_VITERBI_CELLS: usize = 4_000_000;

#[derive(Debug)]
struct BoundaryBlock {
    conv: Conv1d,
    norm_weight: Tensor,
    norm_bias: Tensor,
    pw: Conv1d,
}

#[derive(Debug)]
struct BoundaryHead {
    enc_proj: Linear,
    mel_proj: Conv1d,
    sub: Vec<Vec<f32>>,
    blocks: Vec<BoundaryBlock>,
    out: Conv1d,
}

fn conv1d_opt(
    vb: &VarBuilder,
    shape: (usize, usize, usize),
    kernel: usize,
    dilation: usize,
) -> Option<Conv1d> {
    let weight = vb.get(shape, "weight").ok()?;
    let bias = vb.get(shape.0, "bias").ok()?;
    Some(Conv1d::new(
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
    /// Loads the dilated-conv boundary head when every published tensor is
    /// present with the expected shape; otherwise `None` (the caller then
    /// keeps the CTC-only times).
    fn load(vb: &VarBuilder, config: &CohereTranscribeConfig) -> Option<Self> {
        let head = vb.pp("aux_ctc.boundary_head");
        let enc_proj = linear_with_optional_bias(
            &head.pp("enc_proj"),
            config.encoder_hidden_size,
            BOUNDARY_HIDDEN,
            true,
        )
        .ok()?;
        let mel_proj = conv1d_opt(
            &head.pp("mel_proj"),
            (BOUNDARY_HIDDEN, config.n_mels, 5),
            5,
            1,
        )?;
        // The checkpoint stores the phase table as one bare tensor.
        let sub = vb
            .get((8, BOUNDARY_HIDDEN), "aux_ctc.boundary_head.sub")
            .ok()?;
        let sub = match sub.to_vec2::<f32>() {
            Ok(rows) if rows.len() == 8 && rows.iter().all(|r| r.len() == BOUNDARY_HIDDEN) => rows,
            _ => return None,
        };
        let mut blocks: Vec<BoundaryBlock> = Vec::with_capacity(BOUNDARY_DILATIONS.len());
        for (i, &dilation) in BOUNDARY_DILATIONS.iter().enumerate() {
            let block_vb = head.pp(format!("blocks.{i}"));
            blocks.push(BoundaryBlock {
                conv: conv1d_opt(
                    &block_vb.pp("conv"),
                    (BOUNDARY_HIDDEN, BOUNDARY_HIDDEN, 5),
                    5,
                    dilation,
                )?,
                norm_weight: block_vb.pp("norm").get(BOUNDARY_HIDDEN, "weight").ok()?,
                norm_bias: block_vb.pp("norm").get(BOUNDARY_HIDDEN, "bias").ok()?,
                pw: conv1d_opt(
                    &block_vb.pp("pw"),
                    (BOUNDARY_HIDDEN, BOUNDARY_HIDDEN, 1),
                    1,
                    1,
                )?,
            });
        }
        let out = conv1d_opt(&head.pp("out"), (2, BOUNDARY_HIDDEN, 1), 1, 1)?;
        Some(Self {
            enc_proj,
            mel_proj,
            sub,
            blocks,
            out,
        })
    }

    /// Boundary probability per 10 ms mel frame, or `None` when the shapes
    /// do not line up (the caller then keeps the CTC-only times).
    fn forward(&self, boundary_state: &Tensor, mel: &Tensor) -> Option<Vec<f32>> {
        let state_dims = boundary_state.dims();
        let mel_dims = mel.dims();
        if state_dims.len() != 3 || mel_dims.len() != 3 || state_dims[0] != 1 || mel_dims[0] != 1 {
            return None;
        }
        let (enc_frames, mel_frames) = (state_dims[1], mel_dims[2]);
        if enc_frames == 0 || mel_frames == 0 || mel_frames > 100_000 {
            return None;
        }
        let factor = mel_frames / enc_frames;
        if factor == 0 || factor > 64 {
            return None;
        }
        let enc = self.enc_proj.forward(boundary_state).ok()?;
        let enc_rows = enc.to_vec3::<f32>().ok()?;
        let enc_row = enc_rows.first()?;
        if enc_row.len() != enc_frames {
            return None;
        }
        // Upsample encoder frames to mel frames (nearest, clamped) and add
        // the per-phase sub-frame embedding, all in channel-last space.
        let mut upsampled: Vec<f32> = Vec::with_capacity(mel_frames * BOUNDARY_HIDDEN);
        for frame in 0..mel_frames {
            let source = enc_row.get((frame / factor).min(enc_frames - 1))?;
            let phase = frame % factor.max(1);
            let phase_row = self.sub.get(phase).or_else(|| self.sub.first())?;
            for (value, phase_value) in source.iter().zip(phase_row.iter()) {
                let v = value + phase_value;
                upsampled.push(if v.is_finite() { v } else { 0.0 });
            }
        }
        let device = mel.device();
        let up = Tensor::from_vec(upsampled, (mel_frames, BOUNDARY_HIDDEN), device)
            .ok()?
            .unsqueeze(0)
            .ok()?;
        let up_channels = up.transpose(1, 2).ok()?; // [1, hidden, T_mel]
        let mel_channels = self.mel_proj.forward(mel).ok()?;
        if mel_channels.dims() != up_channels.dims() {
            return None;
        }
        let mut h = up_channels.broadcast_add(&mel_channels).ok()?;
        for block in &self.blocks {
            let convolved = block.conv.forward(&h).ok()?;
            let normed = layer_norm_last(
                &convolved.transpose(1, 2).ok()?,
                &block.norm_weight,
                &block.norm_bias,
            )?;
            let projected = block.pw.forward(&normed.transpose(1, 2).ok()?).ok()?;
            h = h.broadcast_add(&projected).ok()?;
        }
        let logits = self.out.forward(&h).ok()?;
        let values = logits.to_vec3::<f32>().ok()?;
        let channels = values.first()?;
        let negative = channels.first()?;
        let boundary = channels.get(1)?;
        if boundary.len() != mel_frames || negative.len() != mel_frames {
            return None;
        }
        let mut probs: Vec<f32> = Vec::with_capacity(mel_frames);
        for (&l0, &l1) in negative.iter().zip(boundary.iter()) {
            if !l0.is_finite() || !l1.is_finite() {
                probs.push(0.0);
                continue;
            }
            let top = l0.max(l1);
            let e0 = (l0 - top).exp();
            let e1 = (l1 - top).exp();
            let total = e0 + e1;
            probs.push(if total > 0.0 { e1 / total } else { 0.0 });
        }
        Some(probs)
    }
}

fn layer_norm_last(x: &Tensor, weight: &Tensor, bias: &Tensor) -> Option<Tensor> {
    let dim = x.dims().last().copied()?;
    let mean = x.mean_keepdim(dim).ok()?;
    let centered = x.broadcast_sub(&mean).ok()?;
    let var = centered.sqr().ok()?.mean_keepdim(dim).ok()?;
    let denom = (var + 1e-5).ok()?.sqrt().ok()?;
    centered
        .broadcast_div(&denom)
        .ok()?
        .broadcast_mul(weight)
        .ok()?
        .broadcast_add(bias)
        .ok()
}

/// The `aux_ctc` alignment heads: the CTC word-timestamp head at layer 8
/// and the dilated-conv boundary head. Loaded best-effort: missing or
/// malformed heads simply disable native alignment (proportional spans
/// are used instead).
#[derive(Debug)]
pub struct CohereAlignmentHead {
    ctc: Conv1d,
    boundary: Option<BoundaryHead>,
}

impl CohereAlignmentHead {
    /// Loads the heads from `vb`, or returns `None` when the CTC head is
    /// absent/misshapen.
    pub fn load(vb: &VarBuilder, config: &CohereTranscribeConfig) -> Option<Self> {
        let layer = config.word_timestamp_layer;
        let mut ctc: Option<Conv1d> = None;
        for prefix in [
            format!("aux_ctc.heads.{layer}.net.1"),
            format!("aux_ctc.heads.{layer}.net"),
            "aux_ctc.head.net.1".to_owned(),
            "aux_ctc.net.1".to_owned(),
        ] {
            if vb.pp(&prefix).contains_tensor("weight") {
                ctc = conv1d_opt(
                    &vb.pp(&prefix),
                    (config.alignment_vocab_size, config.encoder_hidden_size, 1),
                    1,
                    1,
                );
                if ctc.is_some() {
                    break;
                }
            }
        }
        let ctc = ctc?;
        Some(Self {
            ctc,
            boundary: BoundaryHead::load(vb, config),
        })
    }

    /// Frame-major CTC log-probabilities `[T_enc][align_vocab]` for encoder
    /// states at the timestamp layer, sanitized (non-finite becomes
    /// `-inf`). Returns `None` on shape mismatch or oversized workspaces.
    fn ctc_log_probs(&self, state: &Tensor) -> Option<Vec<Vec<f32>>> {
        let dims = state.dims();
        if dims.len() != 3 || dims[0] != 1 || dims[1] == 0 {
            return None;
        }
        let frames = dims[1];
        let transposed = state.transpose(1, 2).ok()?; // [1, enc, T]
        let logits = self.ctc.forward(&transposed).ok()?;
        let log_probs = candle_nn::ops::log_softmax(&logits, 1).ok()?;
        let frame_major = log_probs.transpose(1, 2).ok()?; // [1, T, vocab]
        let vocab = frame_major.dims().get(2).copied()?;
        if frames
            .checked_mul(vocab)
            .is_none_or(|n| n > MAX_ALIGNMENT_CELLS)
        {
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

    /// Refines word starts by snapping each to the strongest nearby 10 ms
    /// boundary probability (processor-config window/penalty), keeping
    /// monotonicity and a minimum word duration.
    fn refine_with_boundary(
        &self,
        spans: &mut [CohereWordSpan],
        probs: &[f32],
        chunk_duration_ms: u64,
    ) {
        if probs.is_empty() || spans.is_empty() {
            return;
        }
        let last_frame = i64::try_from(probs.len().saturating_sub(1)).unwrap_or(0);
        let to_frame = |ms: u64| i64::try_from(ms / 10).unwrap_or(i64::MAX).min(last_frame);
        let mut prev_start_frame: i64 = 0;
        for (index, span) in spans.iter_mut().enumerate() {
            let target = to_frame(span.start_ms);
            let end_frame = to_frame(span.end_ms);
            let low = (target - BOUNDARY_WINDOW_FRAMES)
                .max(if index > 0 {
                    prev_start_frame + i64::try_from(BOUNDARY_MIN_FRAMES).unwrap_or(6)
                } else {
                    0
                })
                .max(0);
            let high = (target + BOUNDARY_WINDOW_FRAMES).min(end_frame);
            if high < low {
                prev_start_frame = target;
                continue;
            }
            let mut best_frame = target;
            let mut best_score = f64::NEG_INFINITY;
            let mut best_prob = 0.0f32;
            for frame in low..=high {
                let Ok(frame_usize) = usize::try_from(frame) else {
                    continue;
                };
                let Some(&prob) = probs.get(frame_usize) else {
                    continue;
                };
                if !prob.is_finite() {
                    continue;
                }
                let distance = (frame - target).abs() as f64;
                let score = f64::from(prob) - BOUNDARY_PENALTY * distance;
                if score > best_score {
                    best_score = score;
                    best_frame = frame;
                    best_prob = prob;
                }
            }
            if best_prob >= 0.5 {
                let start_ms = (best_frame.max(0) as u64).saturating_mul(10);
                if start_ms <= span.end_ms && start_ms <= chunk_duration_ms {
                    span.start_ms = start_ms;
                    prev_start_frame = best_frame;
                    continue;
                }
            }
            prev_start_frame = target;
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
    ) -> Option<Vec<CohereWordSpan>> {
        let log_probs = self.ctc_log_probs(state)?;
        align_ctc_words(&log_probs, word_tokens, blank, frame_ms)
    }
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
) -> Option<Vec<CohereWordSpan>> {
    let frames = log_probs.len();
    let vocab = log_probs.first().map_or(0, Vec::len);
    if frames == 0
        || vocab == 0
        || word_tokens.is_empty()
        || !frame_ms.is_finite()
        || frame_ms <= 0.0
    {
        return None;
    }
    if word_tokens
        .iter()
        .any(|t| t.is_empty() || t.iter().any(|&id| id as usize >= vocab))
    {
        return None;
    }
    // Extended target sequence: blank, tok, blank, tok, ..., blank.
    let total_tokens: usize = word_tokens.iter().map(Vec::len).sum();
    let mut sequence: Vec<u32> = Vec::with_capacity(total_tokens * 2 + 1);
    sequence.push(blank);
    for tokens in word_tokens {
        for &token in tokens {
            sequence.push(token);
            sequence.push(blank);
        }
    }
    let states = sequence.len();
    if frames.saturating_mul(states) > MAX_VITERBI_CELLS {
        return None;
    }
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
    let mut back: Vec<i32> = vec![-1; frames.saturating_mul(states)];
    if let Some(first) = prev.first_mut() {
        *first = lp(blank, 0);
    }
    if states > 1
        && let Some(second) = prev.get_mut(1)
    {
        *second = lp(sequence[1], 0);
    }
    for frame in 1..frames {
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
            // Frame 1 state 1 may legitimately trace to state 1 of frame 0
            // without a recorded predecessor only when unreachable; treat
            // a missing link as staying in the same state.
            continue;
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
    suppress: Vec<u32>,
}

/// Resolves the prompt template tokens (`[decoder_start, "▁",
/// <|startofcontext|>, <|startoftranscript|>, <|pnc|>, <|verbatim|>,
/// <|en|>]`, per the t0 processor config) and the never-generate set.
fn cohere_specials(
    tokenizer: &Tokenizer,
    config: &CohereTranscribeConfig,
) -> Result<CohereSpecials, TranscribeError> {
    let need = |name: &str| -> Result<u32, TranscribeError> {
        tokenizer
            .token_to_id(name)
            .ok_or_else(|| model_err(format!("The tokenizer is missing the {name} token.")))
    };
    let start_of_transcript = need("<|startoftranscript|>")?;
    let mode = tokenizer
        .token_to_id("<|verbatim|>")
        .or_else(|| tokenizer.token_to_id("<|clean|>"))
        .ok_or_else(|| {
            model_err("The tokenizer is missing the <|verbatim|> or <|clean|> token.".to_owned())
        })?;
    let mut prompt: Vec<u32> = Vec::new();
    let push_unique = |prompt: &mut Vec<u32>, id: u32| {
        if !prompt.contains(&id) {
            prompt.push(id);
        }
    };
    push_unique(
        &mut prompt,
        u32::try_from(config.decoder_start_token_id).unwrap_or(0),
    );
    for name in ["▁", "<|startofcontext|>"] {
        if let Some(id) = tokenizer.token_to_id(name) {
            push_unique(&mut prompt, id);
        }
    }
    push_unique(&mut prompt, start_of_transcript);
    if let Some(id) = tokenizer.token_to_id("<|pnc|>") {
        push_unique(&mut prompt, id);
    }
    push_unique(&mut prompt, mode);
    // English first (the milestone scope); other languages are omitted
    // rather than guessed.
    if let Some(id) = tokenizer.token_to_id("<|en|>") {
        push_unique(&mut prompt, id);
    }
    let eos = u32::try_from(config.eos_token_id).unwrap_or(u32::MAX);
    let mut suppress: HashSet<u32> = HashSet::new();
    for (id, tok) in tokenizer.get_added_tokens_decoder() {
        if tok.special && id != eos {
            suppress.insert(id);
        }
    }
    for id in [
        u32::try_from(config.pad_token_id).unwrap_or(u32::MAX),
        u32::try_from(config.bos_token_id).unwrap_or(u32::MAX),
        u32::try_from(config.decoder_start_token_id).unwrap_or(u32::MAX),
    ] {
        if id != eos {
            suppress.insert(id);
        }
    }
    for &id in &prompt {
        if id != eos {
            suppress.insert(id);
        }
    }
    let mut suppress: Vec<u32> = suppress.into_iter().collect();
    suppress.sort_unstable();
    suppress.dedup();
    Ok(CohereSpecials { prompt, suppress })
}

fn load_main_tokenizer(model_dir: &Path) -> Result<Tokenizer, TranscribeError> {
    let path = model_dir.join("tokenizer.json");
    let meta = std::fs::metadata(&path)
        .map_err(|e| model_err(format!("Couldn't read the tokenizer: {e}")))?;
    if meta.len() > MAX_TOKENIZER_BYTES {
        return Err(model_err(
            "The Cohere tokenizer is unexpectedly large.".to_owned(),
        ));
    }
    Tokenizer::from_file(&path).map_err(|e| model_err(format!("Couldn't read the tokenizer: {e}")))
}

fn load_alignment_tokenizer(model_dir: &Path) -> Option<Tokenizer> {
    let path = model_dir.join("alignment_tokenizer").join("tokenizer.json");
    let meta = std::fs::metadata(&path).ok()?;
    if meta.len() > MAX_TOKENIZER_BYTES {
        return None;
    }
    let loaded =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Tokenizer::from_file(&path)));
    match loaded {
        Ok(Ok(tokenizer)) => Some(tokenizer),
        _ => None,
    }
}

/// Encodes one word with the alignment tokenizer, dropping blank/unknown
/// ids. `None` when nothing usable remains (the caller then falls back to
/// proportional times).
fn encode_alignment_word(
    tokenizer: &Tokenizer,
    word: &str,
    blank: u32,
    unk: Option<u32>,
) -> Option<Vec<u32>> {
    if word.is_empty() || word.chars().count() > 128 {
        return None;
    }
    let encoding = tokenizer.encode(word, false).ok()?;
    let ids: Vec<u32> = encoding
        .get_ids()
        .iter()
        .copied()
        .filter(|&id| id != blank && Some(id) != unk)
        .collect();
    if ids.is_empty() || ids.len() > 128 {
        return None;
    }
    Some(ids)
}

/// A loaded Cohere Transcribe 2 model (Nano or Full): audio encoder,
/// autoregressive decoder, native alignment heads and tokenizers.
pub struct CohereTranscriber {
    id: crate::ModelId,
    encoder: CohereAudioEncoder,
    decoder: CohereDecoder,
    alignment: Option<CohereAlignmentHead>,
    tokenizer: Tokenizer,
    alignment_tokenizer: Option<Tokenizer>,
    specials: CohereSpecials,
}

impl CohereTranscriber {
    /// Loads `id` from `model_dir` (`config.json`, `model.safetensors` or
    /// a sharded set, `tokenizer.json`, and optionally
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
    ) -> Option<Vec<CohereWordSpan>> {
        let head = self.alignment.as_ref()?;
        let tokenizer = self.alignment_tokenizer.as_ref()?;
        let state = encoding.timestamp_state.as_ref()?;
        let blank = tokenizer
            .token_to_id("<pad>")
            .or_else(|| tokenizer.token_to_id("<blank>"))
            .or_else(|| tokenizer.token_to_id("<ctc_blank>"))
            .unwrap_or(0);
        let unk = tokenizer.token_to_id("<unk>");
        let mut word_tokens: Vec<Vec<u32>> = Vec::with_capacity(groups.len());
        for group in groups {
            word_tokens.push(encode_alignment_word(tokenizer, &group.text, blank, unk)?);
        }
        let frame_ms = self.encoder.config().encoder_frame_ms();
        let mut spans = head.align_words(state, &word_tokens, blank, frame_ms)?;
        if let (Some(boundary_state), Some(boundary_head)) =
            (encoding.boundary_state.as_ref(), head.boundary.as_ref())
            && let Some(probs) = boundary_head.forward(boundary_state, &encoding.mel)
        {
            head.refine_with_boundary(&mut spans, &probs, chunk_duration_ms);
        }
        Some(spans)
    }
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
    let tokenizer = load_main_tokenizer(model_dir)?;
    let specials = cohere_specials(&tokenizer, &config)?;
    let device = select_device(use_metal);
    // One streamed load shared by encoder, decoder and alignment heads
    // (the 4 GB Full checkpoint is never read twice).
    let vb = load_sharded_or_single(model_dir, DType::F32, &device)?;
    let encoder = CohereAudioEncoder::new(&vb, &config, device.clone())?;
    let decoder = CohereDecoder::new(&vb, &config, device)?;
    let alignment = CohereAlignmentHead::load(&vb, &config);
    let alignment_tokenizer = load_alignment_tokenizer(model_dir);
    Ok(CohereTranscriber {
        id,
        encoder,
        decoder,
        alignment,
        tokenizer,
        alignment_tokenizer,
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
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        if samples_16k.is_empty() || crate::audio::is_silence(samples_16k) {
            return Ok(Vec::new());
        }
        let chunk_duration_ms = crate::duration_ms(samples_16k).max(1);
        let encoding = self.encoder.encode_capturing(samples_16k, cancel)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        let tokenizer = &self.tokenizer;
        let eos = u32::try_from(self.encoder.config().eos_token_id).unwrap_or(u32::MAX);
        let resolve = |id: u32| -> String {
            if id == eos {
                return String::new();
            }
            tokenizer.id_to_token(id).unwrap_or_default()
        };
        let tokens = decode_chunk(
            &self.decoder,
            &CohereDecodeParams {
                encoder_out: &encoding.projected,
                prompt: &self.specials.prompt,
                eos_token_id: eos,
                suppress: &self.specials.suppress,
                cancel,
                resolve_text: &resolve,
            },
        )?;
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        let groups = group_cohere_words(&tokens);
        let spans = self
            .aligned_spans(&groups, &encoding, chunk_duration_ms)
            .unwrap_or_default();
        Ok(parse_cohere_word_timestamps(
            &tokens,
            &spans,
            chunk_duration_ms,
        ))
    }
}

#[cfg(test)]
#[test]
fn m101_t5b_cohere_timestamp_parser_monotonic_and_hostile_safe() {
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
    let words = parse_cohere_word_timestamps(&tokens, &spans, 1000);
    assert_eq!(words.len(), 2, "{words:?}");
    assert_eq!(words[0].text, "Helloing");
    assert_eq!((words[0].start_ms, words[0].end_ms), (100, 500));
    assert_eq!(words[0].confidence, Some(0.9));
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
    let fixed = parse_cohere_word_timestamps(&tokens, &hostile, 1000);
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
    let clamped = parse_cohere_word_timestamps(&tokens, &past_end, 1000);
    assert!(clamped.iter().all(|w| w.end_ms <= 1000), "{clamped:?}");
    assert_eq!(clamped[0].confidence, Some(0.0));

    // Empty and separator-only outputs produce no words.
    assert!(parse_cohere_word_timestamps(&[], &spans, 1000).is_empty());
    assert!(
        parse_cohere_word_timestamps(&[tok(1, "▁", 0.9), tok(2, " ", 0.9)], &[], 1000).is_empty()
    );

    // Missing/mismatched spans fall back to monotonic proportional times
    // covering the whole chunk.
    let proportional = parse_cohere_word_timestamps(&tokens, &[], 1000);
    assert_eq!(proportional.len(), 2, "{proportional:?}");
    assert_eq!(proportional.first().map(|w| w.start_ms), Some(0));
    assert_eq!(proportional.last().map(|w| w.end_ms), Some(1000));
    assert!(
        proportional
            .windows(2)
            .all(|p| p[1].start_ms >= p[0].start_ms)
    );
    let mismatched = parse_cohere_word_timestamps(&tokens, &spans[..1], 1000);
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
    let zero = parse_cohere_word_timestamps(&tokens, &spans, 0);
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
    for norm in [
        "self_attn_layer_norm",
        "cross_attn_layer_norm",
        "ffn_layer_norm",
    ] {
        tensors.insert(format!("{layer}.{norm}.weight"), ones(8));
    }
    for attn in ["self_attn", "cross_attn"] {
        let kv_dim = if attn == "self_attn" { 4 } else { 8 };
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
    let decoder = CohereDecoder::new(&vb, &config, device.clone()).expect("decoder loads");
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
            suppress: &[5],
            cancel: &AtomicBool::new(true),
            resolve_text: &resolve,
        },
    );
    assert!(
        matches!(cancelled, Err(TranscribeError::Cancelled)),
        "{cancelled:?}"
    );
}
