//! Loading a Whisper model from its install folder (config, safetensors
//! weights, tokenizer) with [`crate::safetensors_safe`] and building the
//! candle-transformers Whisper. All file/panic failures become
//! [`TranscribeError::Model`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use candle_core::{DType, Device, Tensor};
use candle_transformers::models::whisper::model::Whisper;
use tokenizers::Tokenizer;

use crate::device::select_device;
use crate::safetensors_safe::load_safetensors_files;
use crate::{TranscribeError, Transcriber};

use super::config::{MAX_CONFIG_BYTES, WhisperConfig, alignment_heads_from_generation};
use super::decode::{DecodeParams, SpecialTokens, decode_chunk, prompt_tokens};
use super::timestamps::extract_words;

fn model_err(msg: String) -> TranscribeError {
    TranscribeError::Model(msg)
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

/// Resolves the special-token ids every Whisper tokenizer must carry.
fn special_tokens(
    tokenizer: &Tokenizer,
    multilingual: bool,
) -> Result<SpecialTokens, TranscribeError> {
    let need = |name: &str| -> Result<u32, TranscribeError> {
        tokenizer
            .token_to_id(name)
            .ok_or_else(|| model_err(format!("The tokenizer is missing the {name} token.")))
    };
    let en = tokenizer.token_to_id("<|en|>");
    if multilingual && en.is_none() {
        return Err(model_err(
            "The tokenizer is missing the <|en|> token.".to_owned(),
        ));
    }
    Ok(SpecialTokens {
        sot: need("<|startoftranscript|>")?,
        eot: need("<|endoftext|>")?,
        transcribe: need("<|transcribe|>")?,
        translate: tokenizer.token_to_id("<|translate|>"),
        no_timestamps: tokenizer.token_to_id("<|notimestamps|>"),
        en,
        nospeech: tokenizer.token_to_id("<|nospeech|>"),
        nocaptions: tokenizer.token_to_id("<|nocaptions|>"),
    })
}

/// Maps every timestamp-token id the tokenizer carries (`<|0.00|>` …
/// `<|30.00|>` in 20 ms steps) to milliseconds.
fn timestamp_map(tokenizer: &Tokenizer) -> HashMap<u32, u64> {
    let mut map = HashMap::new();
    let mut hundredths = 0u64;
    while hundredths <= 3000 {
        let name = format!("<|{}.{:02}|>", hundredths / 100, hundredths % 100);
        if let Some(id) = tokenizer.token_to_id(&name) {
            map.insert(id, hundredths * 10);
        }
        hundredths += 2;
    }
    map
}

/// A loaded Whisper model. The inner candle model is behind a mutex because
/// its forward passes mutate KV caches while [`Transcriber`] takes `&self`.
pub struct WhisperTranscriber {
    id: crate::ModelId,
    config: WhisperConfig,
    model: Mutex<Whisper>,
    tokenizer: Tokenizer,
    device: Device,
    specials: SpecialTokens,
    timestamps: HashMap<u32, u64>,
    multilingual: bool,
}

impl WhisperTranscriber {
    /// Loads `id` from `model_dir` (holding `config.json`,
    /// `model.safetensors` and `tokenizer.json`).
    pub fn load(
        id: crate::ModelId,
        model_dir: &Path,
        use_metal: bool,
    ) -> Result<Self, TranscribeError> {
        let multilingual = id == crate::ModelId::WhisperLargeV3Turbo;
        let dir = model_dir.to_path_buf();
        // Any panic inside candle/tokenizers while reading untrusted files
        // becomes a plain model error, never a crash.
        let loaded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            load_inner(id, &dir, use_metal, multilingual)
        }));
        match loaded {
            Ok(result) => result,
            Err(_) => Err(model_err(
                "The Whisper model files could not be read.".to_owned(),
            )),
        }
    }

    #[must_use]
    pub fn config(&self) -> &WhisperConfig {
        &self.config
    }
}

fn load_inner(
    id: crate::ModelId,
    dir: &Path,
    use_metal: bool,
    multilingual: bool,
) -> Result<WhisperTranscriber, TranscribeError> {
    let config_text = read_capped(&dir.join("config.json"))?;
    let mut config = WhisperConfig::parse(&config_text)?;
    if config.alignment_heads.is_none() {
        let gen_path = dir.join("generation_config.json");
        if gen_path.exists()
            && let Ok(text) = read_capped(&gen_path)
            && let Some(heads) = alignment_heads_from_generation(&text)
        {
            config.alignment_heads = Some(heads);
            config.validate()?;
        }
    }
    let tokenizer = Tokenizer::from_file(dir.join("tokenizer.json"))
        .map_err(|e| model_err(format!("Couldn't read the tokenizer: {e}")))?;
    let specials = special_tokens(&tokenizer, multilingual)?;
    let timestamps = timestamp_map(&tokenizer);
    let device = select_device(use_metal);
    let weights: Vec<PathBuf> = vec![dir.join("model.safetensors")];
    let vb = load_safetensors_files(&weights, DType::F32, &device)?;
    let model = Whisper::load(&vb, config.to_candle_config())
        .map_err(|e| model_err(format!("The Whisper weights do not match the config: {e}")))?;
    Ok(WhisperTranscriber {
        id,
        config,
        model: Mutex::new(model),
        tokenizer,
        device,
        specials,
        timestamps,
        multilingual,
    })
}

impl Transcriber for WhisperTranscriber {
    fn model_id(&self) -> crate::ModelId {
        self.id
    }

    fn transcribe_chunk(
        &self,
        samples_16k: &[f32],
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<Vec<coursecraft_course::TranscriptWord>, TranscribeError> {
        use std::sync::atomic::Ordering;
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        if samples_16k.is_empty() || crate::audio::is_silence(samples_16k) {
            return Ok(Vec::new());
        }
        let sanitized = crate::audio::sanitize_samples(samples_16k);
        let chunk_duration_ms = crate::duration_ms(&sanitized);
        // 30-second mel window: pad short chunks, crop long ones to 3000
        // frames (10 ms hop).
        let mel = crate::mel::log_mel_whisper(&sanitized, self.config.num_mel_bins);
        if mel.len() != self.config.num_mel_bins || mel.iter().any(|r| r.is_empty()) {
            return Err(TranscribeError::Run(
                "Couldn't build the Whisper audio features.".to_owned(),
            ));
        }
        let frames = 3000usize;
        let mut flat: Vec<f32> = Vec::with_capacity(self.config.num_mel_bins * frames);
        for row in &mel {
            flat.extend(row.iter().take(frames).copied());
            if row.len() < frames {
                flat.resize(flat.len() + (frames - row.len()), 0.0);
            }
        }
        let mel_tensor =
            Tensor::from_vec(flat, (1, self.config.num_mel_bins, frames), &self.device)
                .map_err(|e| TranscribeError::Run(format!("Whisper feature build failed: {e}")))?;

        let mut guard = self.model.lock().map_err(|_| {
            TranscribeError::Run("The Whisper model is busy or stopped.".to_owned())
        })?;
        guard.reset_kv_cache();
        let encoder_out = guard
            .encoder
            .forward(&mel_tensor, true)
            .map_err(|e| TranscribeError::Run(format!("Whisper encoding failed: {e}")))?;
        let prompt = prompt_tokens(&self.specials, self.multilingual);
        let tokenizer = &self.tokenizer;
        let resolve = |id: u32| -> String {
            // Special/timestamp ids never reach the word grouper as text.
            if id == self.specials.eot || id == self.specials.sot || id == self.specials.transcribe
            {
                return String::new();
            }
            tokenizer.id_to_token(id).unwrap_or_default()
        };
        let decoded = decode_chunk(
            &mut guard,
            &DecodeParams {
                encoder_out: &encoder_out,
                prompt: &prompt,
                timestamp_ms: &self.timestamps,
                specials: &self.specials,
                suppress: &self.config.suppress_tokens,
                device: &self.device,
                cancel,
                resolve_text: &resolve,
            },
        )?;
        // candle's Whisper exposes no cross-attention weights, so word
        // boundaries inside each timestamped segment are proportional (the
        // word-timing helper sharpens them later when installed).
        Ok(extract_words(
            &decoded,
            &self.timestamps,
            chunk_duration_ms.max(1),
            None,
        ))
    }
}
