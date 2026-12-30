//! Loading a Whisper model from its install folder (config, safetensors
//! weights, tokenizer) with [`crate::safetensors_safe`] and building the
//! incremental decoder of [`super::fast_model`]. Weights load in F16 on
//! Metal and F32 on the CPU. All file/panic failures become
//! [`TranscribeError::Model`].

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use candle_core::{Device, Tensor};
use tokenizers::Tokenizer;

use crate::device::strict_device;
use crate::qlinear::QuantizedWeights;
use crate::safetensors_safe::{
    load_registered_weights_with_options, options_for_model, read_model_json,
};
use crate::{TranscribeError, Transcriber};

use super::config::{MAX_CONFIG_BYTES, WhisperConfig, alignment_heads_from_generation};
use super::decode::{DecodeParams, SpecialTokens, decode_chunk, prompt_tokens};
use super::fast_model::{FastWhisper, WhisperPrecision};
use super::timestamps::extract_words_with_decoder;

/// Fixed 30-second window at 16 kHz that Whisper encodes per chunk.
pub(crate) const WHISPER_CHUNK_SAMPLES: usize = 30 * crate::SAMPLE_RATE as usize;
/// Fixed mel frame count for a 30-second Whisper window (10 ms hop).
pub(crate) const WHISPER_MEL_FRAMES: usize = 3000;

fn model_err(msg: String) -> TranscribeError {
    TranscribeError::Model(msg)
}

/// Reads a small JSON file with a size cap (hostile files included).
fn read_capped(dir: &Path, name: &str) -> Result<String, TranscribeError> {
    String::from_utf8(read_model_json(dir, name, MAX_CONFIG_BYTES)?)
        .map_err(|_| model_err(format!("The file {name} is not valid UTF-8 text.")))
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

/// Collects every non-timestamp special token id that must never be emitted as
/// transcript text: all `special` added tokens from `tokenizer.json` plus the
/// explicit [`SpecialTokens`] fields (excluding `eot` and timestamps).
fn collect_special_ids(
    tokenizer: &Tokenizer,
    specials: &SpecialTokens,
    timestamps: &HashMap<u32, u64>,
) -> HashSet<u32> {
    let mut ids = HashSet::new();
    for (id, tok) in tokenizer.get_added_tokens_decoder() {
        if tok.special && id != specials.eot && !timestamps.contains_key(&id) {
            ids.insert(id);
        }
    }
    for id in [
        Some(specials.sot),
        Some(specials.transcribe),
        specials.translate,
        specials.no_timestamps,
        specials.en,
        specials.nospeech,
        specials.nocaptions,
    ]
    .into_iter()
    .flatten()
    {
        if id != specials.eot && !timestamps.contains_key(&id) {
            ids.insert(id);
        }
    }
    ids
}

/// Crops `samples_16k` to Whisper's 30 s window, records the cropped pre-pad
/// duration, zero-pads the PCM buffer to 30 s so trailing silence receives
/// Whisper's exact `(global_max - 8.0) / 4.0 + 1.0` floor, and returns the
/// flattened `(num_mel_bins * 3000)` feature buffer.
pub(crate) fn build_whisper_mel_window(
    samples_16k: &[f32],
    num_mel_bins: usize,
) -> Result<(Vec<f32>, u64), TranscribeError> {
    let cropped = &samples_16k[..samples_16k.len().min(WHISPER_CHUNK_SAMPLES)];
    let mut padded = crate::audio::sanitize_samples(cropped);
    let chunk_duration_ms = crate::duration_ms(&padded);
    padded.resize(WHISPER_CHUNK_SAMPLES, 0.0);
    let mel = crate::mel::log_mel_whisper(&padded, num_mel_bins);
    if mel.len() != num_mel_bins || mel.iter().any(|r| r.is_empty()) {
        return Err(TranscribeError::Run(
            "Couldn't build the Whisper audio features.".to_owned(),
        ));
    }
    let frames = WHISPER_MEL_FRAMES;
    let mut flat: Vec<f32> = Vec::with_capacity(num_mel_bins * frames);
    for row in &mel {
        flat.extend(row.iter().take(frames).copied());
        if row.len() < frames {
            let min_val = row
                .iter()
                .copied()
                .filter(|v| v.is_finite())
                .fold(f32::INFINITY, f32::min);
            let pad = if min_val.is_finite() { min_val } else { -1.5 };
            flat.resize(flat.len() + (frames - row.len()), pad);
        }
    }
    Ok((flat, chunk_duration_ms))
}

/// A loaded Whisper model. The inner candle model is behind a mutex because
/// its forward passes mutate KV caches while [`Transcriber`] takes `&self`.
pub struct WhisperTranscriber {
    id: crate::ModelId,
    config: WhisperConfig,
    model: Mutex<FastWhisper>,
    tokenizer: Tokenizer,
    device: Device,
    specials: SpecialTokens,
    special_ids: HashSet<u32>,
    suppress_tokens: Vec<u32>,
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
    let config_text = read_capped(dir, "config.json")?;
    let mut config = WhisperConfig::parse(&config_text)?;
    if config.alignment_heads.is_none() {
        let gen_path = dir.join("generation_config.json");
        if gen_path.exists()
            && let Ok(text) = read_capped(dir, "generation_config.json")
            && let Some(heads) = alignment_heads_from_generation(&text)
        {
            config.alignment_heads = Some(heads);
            config.validate()?;
        }
    }
    let tokenizer =
        Tokenizer::from_bytes(read_model_json(dir, "tokenizer.json", 32 * 1024 * 1024)?)
            .map_err(|e| model_err(format!("Couldn't read the tokenizer: {e}")))?;
    let specials = special_tokens(&tokenizer, multilingual)?;
    let timestamps = timestamp_map(&tokenizer);
    let special_ids = collect_special_ids(&tokenizer, &specials, &timestamps);
    let mut suppress_tokens = config.suppress_tokens.clone();
    suppress_tokens.extend(special_ids.iter().copied());
    suppress_tokens.sort_unstable();
    suppress_tokens.dedup();
    let device = strict_device(use_metal)?;
    // Step s6: the registry decides per model whether CPU runs stream
    // Q8_0 linears (base.en/small.en); tiny.en and Metal stay dense.
    let quantize = crate::registry::model_spec(id)
        .is_some_and(|spec| spec.quantizes_on_cpu(device.is_metal()));
    let precision = if quantize {
        WhisperPrecision::Q8
    } else {
        WhisperPrecision::for_device(&device)
    };
    let options = options_for_model(id, precision.compute_dtype(), &device);
    let loaded = load_registered_weights_with_options(id, dir, options, &device)?
        .into_parts(precision.compute_dtype(), &device)?;
    let (vb, quantized) = loaded;
    let model = FastWhisper::load_with_quantized(
        &vb,
        &QuantizedWeights::new(quantized),
        &config,
        precision,
    )
    .map_err(|e| model_err(format!("The Whisper weights do not match the config: {e}")))?;
    Ok(WhisperTranscriber {
        id,
        config,
        model: Mutex::new(model),
        tokenizer,
        device,
        specials,
        special_ids,
        suppress_tokens,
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
        self.transcribe_chunk_in(samples_16k, "en", cancel)
    }

    fn transcribe_chunk_in(
        &self,
        samples_16k: &[f32],
        language: &str,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<Vec<coursecraft_course::TranscriptWord>, TranscribeError> {
        use std::sync::atomic::Ordering;
        if cancel.load(Ordering::Relaxed) {
            return Err(TranscribeError::Cancelled);
        }
        // The prompt names the language; an English-only model takes none.
        let mut spoken = self.specials;
        if self.multilingual && language != "en" {
            let token = self.tokenizer.token_to_id(&format!("<|{language}|>"));
            spoken.en = Some(token.ok_or_else(crate::unknown_language)?);
        }
        let cropped = &samples_16k[..samples_16k.len().min(WHISPER_CHUNK_SAMPLES)];
        if cropped.is_empty() || crate::audio::is_silence(cropped) {
            return Ok(Vec::new());
        }
        let (flat, chunk_duration_ms) =
            build_whisper_mel_window(cropped, self.config.num_mel_bins)?;
        let mel_tensor = Tensor::from_vec(
            flat,
            (1, self.config.num_mel_bins, WHISPER_MEL_FRAMES),
            &self.device,
        )
        .map_err(|e| TranscribeError::Run(format!("Whisper feature build failed: {e}")))?;

        let mut guard = self.model.lock().map_err(|_| {
            TranscribeError::Run("The Whisper model is busy or stopped.".to_owned())
        })?;
        let mel_tensor = mel_tensor
            .to_dtype(guard.precision.compute_dtype())
            .map_err(|e| TranscribeError::Run(format!("Whisper feature build failed: {e}")))?;
        guard.reset_kv_cache();
        let encoder_out = guard
            .encoder
            .forward(&mel_tensor)
            .map_err(|e| TranscribeError::Run(format!("Whisper encoding failed: {e}")))?;
        let prompt = prompt_tokens(&spoken, self.multilingual);
        let tokenizer = &self.tokenizer;
        let resolve = |id: u32| -> String {
            // Special/non-text ids never reach the word grouper as text.
            if id == self.specials.eot || self.special_ids.contains(&id) {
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
                suppress: &self.suppress_tokens,
                device: &self.device,
                cancel,
                resolve_text: &resolve,
            },
        )?;
        let decode_ids = |ids: &[u32]| tokenizer.decode(ids, true).ok();
        // candle's Whisper exposes no cross-attention weights, so word
        // boundaries inside each timestamped segment are proportional (the
        // word-timing helper sharpens them later when installed).
        Ok(extract_words_with_decoder(
            &decoded,
            &self.timestamps,
            chunk_duration_ms.max(1),
            None,
            Some(&decode_ids),
        ))
    }
}
