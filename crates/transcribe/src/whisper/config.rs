//! Parsing and validation of a Hugging Face Whisper `config.json`.
//!
//! Everything is validated before any tensor is allocated: a hostile or
//! damaged config must produce a plain [`TranscribeError::Model`], never a
//! panic or a giant allocation.

use serde::Deserialize;

use crate::TranscribeError;

/// Upper bound on a `config.json` / `generation_config.json` we will read.
pub const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

/// The dimensions of one Whisper model, as stored in its `config.json`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct WhisperConfig {
    pub num_mel_bins: usize,
    pub d_model: usize,
    pub encoder_layers: usize,
    pub encoder_attention_heads: usize,
    pub encoder_ffn_dim: usize,
    pub decoder_layers: usize,
    pub decoder_attention_heads: usize,
    pub decoder_ffn_dim: usize,
    pub vocab_size: usize,
    pub max_source_positions: usize,
    pub max_target_positions: usize,
    #[serde(default)]
    pub suppress_tokens: Vec<u32>,
    /// Optional `[layer, head]` pairs from `config.json` or
    /// `generation_config.json`; the loader fills this in when the field is
    /// absent from `config.json`.
    #[serde(default)]
    pub alignment_heads: Option<Vec<[usize; 2]>>,
}

fn model_err(msg: &str) -> TranscribeError {
    TranscribeError::Model(format!("Invalid Whisper config: {msg}"))
}

impl WhisperConfig {
    /// Checks every dimension for sanity. `d_model` must be even (the
    /// sinusoidal encoder positions need at least two channel pairs) and
    /// divisible by both head counts.
    pub fn validate(&self) -> Result<(), TranscribeError> {
        if self.num_mel_bins != 80 && self.num_mel_bins != 128 {
            return Err(model_err("num_mel_bins must be 80 or 128"));
        }
        if self.d_model == 0
            || self.d_model > 8192
            || !self.d_model.is_multiple_of(2)
            || self.d_model < 4
        {
            return Err(model_err("d_model is out of range"));
        }
        if self.encoder_attention_heads == 0
            || self.encoder_attention_heads > 128
            || !self.d_model.is_multiple_of(self.encoder_attention_heads)
        {
            return Err(model_err("encoder_attention_heads does not divide d_model"));
        }
        if self.decoder_attention_heads == 0
            || self.decoder_attention_heads > 128
            || !self.d_model.is_multiple_of(self.decoder_attention_heads)
        {
            return Err(model_err("decoder_attention_heads does not divide d_model"));
        }
        if self.encoder_layers == 0 || self.encoder_layers > 128 {
            return Err(model_err("encoder_layers is out of range"));
        }
        if self.decoder_layers == 0 || self.decoder_layers > 128 {
            return Err(model_err("decoder_layers is out of range"));
        }
        if self.encoder_ffn_dim == 0 || self.encoder_ffn_dim > 32768 {
            return Err(model_err("encoder_ffn_dim is out of range"));
        }
        if self.decoder_ffn_dim == 0 || self.decoder_ffn_dim > 32768 {
            return Err(model_err("decoder_ffn_dim is out of range"));
        }
        if self.vocab_size == 0 || self.vocab_size > 300_000 {
            return Err(model_err("vocab_size is out of range"));
        }
        if self.max_source_positions < 1500 || self.max_source_positions > 4096 {
            return Err(model_err("max_source_positions is out of range"));
        }
        if self.max_target_positions < 4 || self.max_target_positions > 448 {
            return Err(model_err("max_target_positions is out of range"));
        }
        if self.suppress_tokens.len() > 4096 {
            return Err(model_err("too many suppress_tokens"));
        }
        if self
            .suppress_tokens
            .iter()
            .any(|&t| usize::try_from(t).unwrap_or(usize::MAX) >= self.vocab_size)
        {
            return Err(model_err("a suppress_token is outside the vocabulary"));
        }
        if let Some(heads) = &self.alignment_heads {
            if heads.len() > 1024 {
                return Err(model_err("too many alignment_heads"));
            }
            if heads.iter().any(|&[layer, head]| {
                layer >= self.decoder_layers || head >= self.decoder_attention_heads
            }) {
                return Err(model_err("an alignment_head is outside the decoder"));
            }
        }
        Ok(())
    }

    /// Parses `text` (the contents of `config.json`) and validates it.
    pub fn parse(text: &str) -> Result<Self, TranscribeError> {
        let cfg: Self = serde_json::from_str(text)
            .map_err(|e| model_err(&format!("config.json is not valid JSON ({e})")))?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// The equivalent candle-transformers config. Its feed-forward blocks are
    /// fixed at `4 * d_model`, which every published Whisper config already
    /// uses, so the `*_ffn_dim` fields only take part in validation.
    #[must_use]
    pub fn to_candle_config(&self) -> candle_transformers::models::whisper::Config {
        candle_transformers::models::whisper::Config {
            num_mel_bins: self.num_mel_bins,
            max_source_positions: self.max_source_positions,
            d_model: self.d_model,
            encoder_attention_heads: self.encoder_attention_heads,
            encoder_layers: self.encoder_layers,
            vocab_size: self.vocab_size,
            max_target_positions: self.max_target_positions,
            decoder_attention_heads: self.decoder_attention_heads,
            decoder_layers: self.decoder_layers,
            suppress_tokens: self.suppress_tokens.clone(),
        }
    }
}

/// Extracts `alignment_heads` from a `generation_config.json` body, when one
/// is present and well formed. Anything else yields `None`.
#[must_use]
pub fn alignment_heads_from_generation(text: &str) -> Option<Vec<[usize; 2]>> {
    #[derive(Deserialize)]
    struct Generation {
        #[serde(default)]
        alignment_heads: Option<Vec<[usize; 2]>>,
    }
    let parsed: Generation = serde_json::from_str(text).ok()?;
    let heads = parsed.alignment_heads?;
    if heads.len() > 1024 {
        return None;
    }
    Some(heads)
}
