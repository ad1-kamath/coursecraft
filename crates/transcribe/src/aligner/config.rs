//! Parsing and validation of a Hugging Face wav2vec2 `config.json` and the
//! CTC character `vocab.json` shipped beside it.
//!
//! Everything is validated before any tensor is allocated: a hostile or
//! damaged config must produce a plain [`TranscribeError::Model`], never a
//! panic or a giant allocation.

use std::collections::HashMap;

use serde::Deserialize;

use crate::TranscribeError;

/// Upper bound on a `config.json` / `vocab.json` we will read.
pub const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

fn default_feat_extract_norm() -> String {
    "group".to_owned()
}

fn default_layer_norm_eps() -> f64 {
    1e-5
}

fn default_pos_groups() -> usize {
    16
}

/// The dimensions of one wav2vec2 CTC model, as stored in its `config.json`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Wav2Vec2Config {
    pub conv_dim: Vec<usize>,
    pub conv_kernel: Vec<usize>,
    pub conv_stride: Vec<usize>,
    pub hidden_size: usize,
    pub num_hidden_layers: usize,
    pub num_attention_heads: usize,
    pub intermediate_size: usize,
    #[serde(default = "default_pos_groups")]
    pub num_conv_pos_embedding_groups: usize,
    pub num_conv_pos_embeddings: usize,
    pub vocab_size: usize,
    #[serde(default = "default_feat_extract_norm")]
    pub feat_extract_norm: String,
    #[serde(default)]
    pub do_stable_layer_norm: bool,
    #[serde(default = "default_layer_norm_eps")]
    pub layer_norm_eps: f64,
}

fn model_err(msg: &str) -> TranscribeError {
    TranscribeError::Model(format!("Invalid wav2vec2 config: {msg}"))
}

impl Wav2Vec2Config {
    /// Total CNN downsampling factor (samples per encoder frame). Validation
    /// guarantees this product fits comfortably.
    #[must_use]
    pub fn total_stride(&self) -> usize {
        self.conv_stride
            .iter()
            .fold(1usize, |acc, &s| acc.saturating_mul(s))
    }

    /// Milliseconds per encoder frame at 16 kHz (20 ms for the standard
    /// 320-sample stride).
    #[must_use]
    pub fn frame_ms(&self) -> f64 {
        self.total_stride() as f64 * 1000.0 / 16_000.0
    }

    /// Checks every dimension for sanity before any allocation.
    pub fn validate(&self) -> Result<(), TranscribeError> {
        let n_conv = self.conv_dim.len();
        if n_conv == 0 || n_conv > 16 {
            return Err(model_err("conv_dim must have 1 to 16 entries"));
        }
        if self.conv_kernel.len() != n_conv || self.conv_stride.len() != n_conv {
            return Err(model_err(
                "conv_dim, conv_kernel and conv_stride must have the same length",
            ));
        }
        if self.conv_dim.iter().any(|&d| d == 0 || d > 8192) {
            return Err(model_err("a conv_dim entry is out of range"));
        }
        if self.conv_kernel.iter().any(|&k| k == 0 || k > 1024) {
            return Err(model_err("a conv_kernel entry is out of range"));
        }
        if self.conv_stride.iter().any(|&s| s == 0 || s > 1024) {
            return Err(model_err("a conv_stride entry is out of range"));
        }
        if self.total_stride() == 0 || self.total_stride() > 1_000_000 {
            return Err(model_err("the total convolution stride is out of range"));
        }
        if self.hidden_size == 0 || self.hidden_size > 16384 {
            return Err(model_err("hidden_size is out of range"));
        }
        if self.num_attention_heads == 0
            || self.num_attention_heads > 256
            || !self.hidden_size.is_multiple_of(self.num_attention_heads)
        {
            return Err(model_err("num_attention_heads does not divide hidden_size"));
        }
        if self.num_hidden_layers == 0 || self.num_hidden_layers > 128 {
            return Err(model_err("num_hidden_layers is out of range"));
        }
        if self.intermediate_size == 0 || self.intermediate_size > 65536 {
            return Err(model_err("intermediate_size is out of range"));
        }
        if self.num_conv_pos_embeddings == 0 || self.num_conv_pos_embeddings > 2048 {
            return Err(model_err("num_conv_pos_embeddings is out of range"));
        }
        if self.num_conv_pos_embedding_groups == 0
            || self.num_conv_pos_embedding_groups > self.hidden_size
            || !self
                .hidden_size
                .is_multiple_of(self.num_conv_pos_embedding_groups)
        {
            return Err(model_err(
                "num_conv_pos_embedding_groups does not divide hidden_size",
            ));
        }
        if self.vocab_size != 32 {
            return Err(model_err("vocab_size must be 32"));
        }
        match self.feat_extract_norm.to_ascii_lowercase().as_str() {
            "group" | "layer" | "none" => {}
            _ => return Err(model_err("feat_extract_norm is not supported")),
        }
        // `layer_norm_eps` may be 0 in a damaged file; negative, NaN,
        // infinite or huge values are never usable.
        if !self.layer_norm_eps.is_finite()
            || self.layer_norm_eps < 0.0
            || self.layer_norm_eps >= 1.0
        {
            return Err(model_err("layer_norm_eps is out of range"));
        }
        Ok(())
    }

    /// Bound individual F32 activations and convolution workspaces before
    /// running a window. The base model needs 108M attention scores at 60 s.
    pub(crate) fn check_window(&self, samples: usize) -> Result<(), TranscribeError> {
        let check = |dims: &[usize], limit| {
            if dims
                .iter()
                .try_fold(1usize, |n, &d| n.checked_mul(d))
                .is_none_or(|n| n > limit)
            {
                return Err(model_err("the inference window requires too much memory"));
            }
            Ok(())
        };
        let mut frames = samples;
        let mut channels = 1;
        for i in 0..self.conv_dim.len() {
            let kernel = self.conv_kernel[i];
            if frames < kernel {
                return Ok(());
            }
            frames = (frames - kernel) / self.conv_stride[i] + 1;
            check(&[frames, channels, kernel], 160_000_000)?;
            channels = self.conv_dim[i];
            check(&[frames, channels], 100_000_000)?;
        }
        check(&[frames, frames, self.num_attention_heads], 110_000_000)?;
        check(&[frames, self.hidden_size], 16_000_000)?;
        check(&[frames, self.intermediate_size], 32_000_000)?;
        check(
            &[
                frames,
                self.hidden_size / self.num_conv_pos_embedding_groups,
                self.num_conv_pos_embeddings,
            ],
            100_000_000,
        )
    }

    /// Parses `text` (the contents of `config.json`) and validates it.
    pub fn parse(text: &str) -> Result<Self, TranscribeError> {
        let cfg: Self = serde_json::from_str(text).map_err(|e| {
            TranscribeError::Model(format!(
                "Invalid wav2vec2 config: config.json is not valid JSON ({e})"
            ))
        })?;
        cfg.validate()?;
        Ok(cfg)
    }
}

/// The CTC character vocabulary (`vocab.json`): token 0 is the `<pad>` blank,
/// `"|"` is the word delimiter, and the remaining entries are the letters the
/// model can emit.
#[derive(Debug, Clone, PartialEq)]
pub struct CtcVocab {
    tokens: Vec<String>,
    map: HashMap<String, usize>,
    blank_id: usize,
    delimiter_id: Option<usize>,
    unk_id: Option<usize>,
}

fn vocab_err(msg: &str) -> TranscribeError {
    TranscribeError::Model(format!("Invalid wav2vec2 vocab: {msg}"))
}

impl CtcVocab {
    /// Builds a vocabulary from an ordered token list, where the list index
    /// is the token id. Token 0 must be `<pad>` (the CTC blank).
    pub fn from_tokens(tokens: Vec<String>) -> Result<Self, TranscribeError> {
        if tokens.is_empty() || tokens.len() > 100_000 {
            return Err(vocab_err("the vocabulary must be non-empty and bounded"));
        }
        if tokens.first().map(String::as_str) != Some("<pad>") {
            return Err(vocab_err("token 0 must be <pad>"));
        }
        let mut map: HashMap<String, usize> = HashMap::with_capacity(tokens.len());
        for (id, tok) in tokens.iter().enumerate() {
            if tok.is_empty() {
                return Err(vocab_err("a token is empty"));
            }
            if map.insert(tok.clone(), id).is_some() {
                return Err(vocab_err("a token appears twice"));
            }
        }
        let delimiter_id = map.get("|").copied();
        let unk_id = map.get("<unk>").copied();
        Ok(Self {
            tokens,
            map,
            blank_id: 0,
            delimiter_id,
            unk_id,
        })
    }

    /// Parses `text` (the contents of `vocab.json`, a token-to-id map) and
    /// validates it. When `expected_size` is given it must match the number
    /// of tokens exactly.
    pub fn parse(text: &str, expected_size: Option<usize>) -> Result<Self, TranscribeError> {
        let raw: HashMap<String, usize> = serde_json::from_str(text).map_err(|e| {
            TranscribeError::Model(format!(
                "Invalid wav2vec2 vocab: vocab.json is not valid JSON ({e})"
            ))
        })?;
        if raw.is_empty() || raw.len() > 100_000 {
            return Err(vocab_err("vocab.json must be non-empty and bounded"));
        }
        if let Some(expected) = expected_size
            && raw.len() != expected
        {
            return Err(vocab_err(
                "vocab.json size does not match the config vocab_size",
            ));
        }
        let count = raw.len();
        let mut tokens: Vec<String> = Vec::with_capacity(count);
        tokens.resize(count, String::new());
        let mut seen: Vec<bool> = vec![false; count];
        for (tok, id) in raw {
            if id >= count || seen[id] {
                return Err(vocab_err("token ids must be contiguous from 0"));
            }
            seen[id] = true;
            tokens[id] = tok;
        }
        Self::from_tokens(tokens)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.tokens.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tokens.is_empty()
    }

    #[must_use]
    pub fn tokens(&self) -> &[String] {
        &self.tokens
    }

    #[must_use]
    pub fn token_to_id(&self, token: &str) -> Option<usize> {
        self.map.get(token).copied()
    }

    #[must_use]
    pub fn id_to_token(&self, id: usize) -> Option<&str> {
        self.tokens.get(id).map(String::as_str)
    }

    /// The CTC blank id (always 0).
    #[must_use]
    pub const fn blank_id(&self) -> usize {
        self.blank_id
    }

    /// The `"|"` word-delimiter id, when the vocabulary carries one.
    #[must_use]
    pub const fn delimiter_id(&self) -> Option<usize> {
        self.delimiter_id
    }

    /// The `<unk>` id, when the vocabulary carries one.
    #[must_use]
    pub const fn unk_id(&self) -> Option<usize> {
        self.unk_id
    }
}
