//! CourseCraft offline transcription (desktop only, never built for wasm).
//!
//! This crate prepares 16 kHz mono audio, chunks it at quiet points, runs
//! candle models behind the [`Transcriber`] and [`ForcedAligner`] traits,
//! merges overlap words, and carries the pinned model registry plus a
//! transport-agnostic resumable downloader. Whisper, Cohere Transcribe 2
//! and the wav2vec2 word-timing helper are implemented behind the traits.
//! There is no HTTP client here: the desktop app supplies one to the
//! downloader.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]
#![forbid(unsafe_code)]

pub mod aligner;
pub mod audio;
pub mod chunk;
pub(crate) mod cohere;
pub mod device;
pub mod download;
pub(crate) mod fast_ops;
pub mod mel;
pub(crate) mod parakeet;
pub(crate) mod qlinear;
pub mod registry;
pub mod safetensors_safe;
pub mod whisper;

#[cfg(test)]
mod m115_player_tests;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use coursecraft_course::{TRANSCRIPT_SCHEMA_VERSION, Transcript, TranscriptWord};

pub use cohere::{
    CohereAudioEncoder, CohereEncoding, CohereTranscribeConfig, CohereTranscriber, full_config,
    nano_config,
};
pub use parakeet::decoder::{EmittedToken, JointNet, PredictionNet};
pub use parakeet::tokenizer::ParakeetVocab;
pub use parakeet::{FastConformerEncoder, ParakeetConfig, ParakeetTranscriber};
pub use registry::{ModelFamily, ModelId, ModelRole, ModelSpec};

/// The sample rate every model here consumes.
pub const SAMPLE_RATE: u32 = 16_000;
/// The longest recording transcription will decode, in seconds (two hours).
pub const MAX_AUDIO_SECS: u64 = 2 * 3600;
/// The most 16 kHz samples transcription will hold at once.
pub const MAX_SAMPLES: usize = (MAX_AUDIO_SECS * 16_000) as usize;

/// Why transcription failed, as a plain sentence.
#[derive(Debug, thiserror::Error)]
pub enum TranscribeError {
    /// The model files could not be read or used.
    #[error("Model error: {0}")]
    Model(String),
    /// The audio could not be decoded.
    #[error("Audio error: {0}")]
    Audio(String),
    /// The caller cancelled.
    #[error("Transcription cancelled.")]
    Cancelled,
    /// The model run itself failed.
    #[error("Transcription failed: {0}")]
    Run(String),
    /// The model or path is not available yet.
    #[error("Not supported: {0}")]
    Unsupported(String),
}

/// Options for one transcription run.
#[derive(Debug, Clone, PartialEq)]
pub struct TranscribeOptions {
    /// Spoken language tag (default `"en"`).
    pub language: Option<String>,
    /// An exact script to align word by word, when the author supplied one.
    pub script_hint: Option<String>,
    /// Chunk length in seconds (30 by default in the pipeline).
    pub chunk_secs: u32,
    /// Overlap between chunks in seconds. Zero means the model's
    /// registry overlap (see [`ModelId::chunk_overlap_secs`]).
    pub overlap_secs: u32,
    /// Prefer the GPU (Metal on macOS) when available.
    pub use_metal: bool,
}

impl Default for TranscribeOptions {
    fn default() -> Self {
        Self {
            language: None,
            script_hint: None,
            chunk_secs: 30,
            // Zero: use each model's measured registry overlap (step b2).
            // Most models measured 2 s in step s12; the ones whose word
            // onsets moved past the 5 ms tolerance at 2 s use more.
            overlap_secs: 0,
            // Automatic: Metal on macOS when it works, CPU otherwise (the
            // loaders and their session fallback enforce this).
            use_metal: true,
        }
    }
}

impl TranscribeOptions {
    /// Default options with this model's measured registry overlap
    /// (step b2) filled in explicitly.
    #[must_use]
    pub fn for_model(model: ModelId) -> Self {
        Self {
            overlap_secs: model.chunk_overlap_secs(),
            ..Self::default()
        }
    }
}

/// A speech-to-text model. `transcribe_chunk` returns words with times
/// relative to the start of the chunk it was given.
pub trait Transcriber: Send + Sync {
    fn model_id(&self) -> ModelId;
    fn transcribe_chunk(
        &self,
        samples_16k: &[f32],
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError>;

    /// The same for speech in `language`, a primary language subtag such as `it`.
    /// A model that knows English only ignores it.
    ///
    /// # Errors
    /// The errors of [`Transcriber::transcribe_chunk`], or
    /// [`TranscribeError::Unsupported`] for a language the model does not know.
    fn transcribe_chunk_in(
        &self,
        samples_16k: &[f32],
        language: &str,
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        let _ = language;
        self.transcribe_chunk(samples_16k, cancel)
    }
}

/// The primary subtag a model is told, in lower case: `it` for `it-IT`.
fn spoken_language(options: &TranscribeOptions) -> String {
    let tag = options.language.as_deref().unwrap_or_default().trim();
    match tag
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "" => "en".to_owned(),
        // The models know Norwegian as one language.
        "nb" | "nn" => "no".to_owned(),
        other => other.to_owned(),
    }
}

pub(crate) fn unknown_language() -> TranscribeError {
    TranscribeError::Unsupported(
        "This model doesn't know the course's language. Choose another model.".to_owned(),
    )
}

/// A word-timing helper that aligns known words to audio. `align` returns
/// words with times relative to the start of the audio it was given; the
/// returned texts are the given words, in order.
pub trait ForcedAligner: Send + Sync {
    fn align(
        &self,
        samples_16k: &[f32],
        words: &[String],
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError>;
}

const ALIGNER_SLUG: &str = "wav2vec2-base-960h";

fn is_cancelled(cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::Relaxed)
}

/// Runs `f`, turning a model panic into a plain run error.
fn guarded<T>(f: impl FnOnce() -> Result<T, TranscribeError>) -> Result<T, TranscribeError> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(_) => Err(TranscribeError::Run(
            "The model stopped unexpectedly.".to_owned(),
        )),
    }
}

fn duration_ms(samples: &[f32]) -> u64 {
    (samples.len() as u64).saturating_mul(1000) / u64::from(SAMPLE_RATE)
}

/// Places words the timing helper could not find (replaced by the
/// transcriber's own rough times) between their neighbours in transcript
/// order. A run of such words is kept inside the span from the previous
/// kept word's end (or the chunk start) to the next kept word's start (or
/// the chunk end): their rough times are kept where they already sit
/// inside that span, clamped so the order holds, and squeezed
/// proportionally when they do not fit. Times never go backwards.
fn place_fallback_words(words: &mut [TranscriptWord], fallback: &[bool], chunk_end_ms: u64) {
    let mut run_start = 0usize;
    while run_start < words.len() {
        if !fallback.get(run_start).copied().unwrap_or(false) {
            run_start += 1;
            continue;
        }
        let mut run_end = run_start + 1;
        while run_end < words.len() && fallback.get(run_end).copied().unwrap_or(false) {
            run_end += 1;
        }
        let lower = if run_start > 0 {
            words
                .get(run_start - 1)
                .map_or(0, |previous| previous.end_ms)
        } else {
            0
        };
        let upper = if run_end < words.len() {
            words
                .get(run_end)
                .map_or(lower, |next| next.start_ms.max(lower))
        } else {
            chunk_end_ms.max(lower)
        };
        let span = upper.saturating_sub(lower);
        let durations: Vec<u64> = (run_start..run_end)
            .map(|index| {
                words
                    .get(index)
                    .map_or(0, |word| word.end_ms.saturating_sub(word.start_ms))
            })
            .collect();
        let total: u64 = durations
            .iter()
            .fold(0u64, |sum, duration| sum.saturating_add(*duration));
        if total > span {
            // Squeeze the run proportionally so it ends by `upper`.
            let mut cursor = lower;
            let mut assigned = 0u64;
            for (offset, duration) in durations.iter().enumerate() {
                let scaled = if offset + 1 == durations.len() {
                    span.saturating_sub(assigned)
                } else {
                    duration.saturating_mul(span) / total
                };
                let scaled = scaled.min(span.saturating_sub(assigned));
                assigned = assigned.saturating_add(scaled);
                cursor = cursor.saturating_add(scaled);
                if let Some(word) = words.get_mut(run_start + offset) {
                    word.start_ms = cursor.saturating_sub(scaled);
                    word.end_ms = cursor;
                }
            }
        } else {
            let mut cursor = lower;
            for (offset, duration) in durations.iter().enumerate() {
                let remaining: u64 = durations[offset..]
                    .iter()
                    .fold(0u64, |sum, value| sum.saturating_add(*value));
                let latest = upper.saturating_sub(remaining).max(cursor);
                if let Some(word) = words.get_mut(run_start + offset) {
                    let start = word.start_ms.clamp(cursor, latest);
                    word.start_ms = start;
                    word.end_ms = start.saturating_add(*duration);
                    cursor = word.end_ms;
                }
            }
        }
        run_start = run_end;
    }
}

/// The least audible signal worth sending to a model, in 16 kHz samples:
/// 100 ms. One non-zero sample, a click, or any clip with under 100 ms of
/// audible signal has no real speech in it, and models only invent words
/// for such clips (Cohere Nano produced five words for a one-sample click).
const MIN_SPEECH_SAMPLES: usize = (SAMPLE_RATE / 10) as usize;

/// Counts how many samples sit in audible 10 ms windows (window RMS at
/// least 1e-5, the same threshold the silence short-circuit below uses).
/// Stops early once [`MIN_SPEECH_SAMPLES`] is reached.
fn count_audible_samples(samples: &[f32], cancel: &AtomicBool) -> Result<usize, TranscribeError> {
    const WINDOW: usize = (SAMPLE_RATE / 100) as usize;
    let mut audible = 0usize;
    for (index, window) in samples.chunks(WINDOW).enumerate() {
        if index % 1024 == 0 && is_cancelled(cancel) {
            return Err(TranscribeError::Cancelled);
        }
        if window.is_empty() {
            continue;
        }
        let mean_square = window
            .iter()
            .map(|sample| f64::from(*sample).powi(2))
            .sum::<f64>()
            / window.len() as f64;
        if mean_square >= 1e-10 {
            audible += window.len();
            if audible >= MIN_SPEECH_SAMPLES {
                return Ok(audible);
            }
        }
    }
    Ok(audible)
}

fn empty_transcript(model: &str, options: &TranscribeOptions, samples: &[f32]) -> Transcript {
    Transcript {
        schema_version: TRANSCRIPT_SCHEMA_VERSION,
        model: model.to_owned(),
        aligner: None,
        language: options
            .language
            .clone()
            .filter(|l| !l.trim().is_empty())
            .unwrap_or_else(|| "en".to_owned()),
        duration_ms: duration_ms(samples),
        words: Vec::new(),
    }
}

/// Transcribes already-decoded 16 kHz mono samples.
///
/// Rules: silence (RMS below 1e-5), or under 100 ms of audible signal,
/// short-circuits to no words for every model; a non-empty
/// `script_hint` aligns that exact text with the helper directly; a Whisper
/// model's rough times are sharpened with the helper when one is available,
/// while Parakeet and Cohere keep their native times. `progress` is called
/// with (chunks done, chunks total). Model panics are caught and reported.
pub fn transcribe_samples(
    samples_16k: &[f32],
    transcriber: Option<&dyn Transcriber>,
    aligner: Option<&dyn ForcedAligner>,
    options: &TranscribeOptions,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Transcript, TranscribeError> {
    if is_cancelled(cancel) {
        return Err(TranscribeError::Cancelled);
    }
    if samples_16k.len() > MAX_SAMPLES {
        return Err(TranscribeError::Audio(
            "The recording exceeds the audio preparation budget.".to_owned(),
        ));
    }
    // Decoder output is already sanitized. Only copy externally supplied samples if needed.
    let mut needs_sanitizing = false;
    for block in samples_16k.chunks(16_384) {
        if is_cancelled(cancel) {
            return Err(TranscribeError::Cancelled);
        }
        needs_sanitizing |= block
            .iter()
            .any(|s| !s.is_finite() || !(-1.0..=1.0).contains(s));
    }
    let owned;
    let samples = if needs_sanitizing {
        let mut sanitized = Vec::new();
        for block in samples_16k.chunks(16_384) {
            if is_cancelled(cancel) {
                return Err(TranscribeError::Cancelled);
            }
            sanitized.extend(audio::sanitize_samples(block));
        }
        owned = sanitized;
        owned.as_slice()
    } else {
        samples_16k
    };

    let script = options
        .script_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if options.script_hint.is_some() && script.is_none() {
        return Err(TranscribeError::Unsupported(
            "The script is empty.".to_owned(),
        ));
    }
    let model_name = match (script, transcriber) {
        (Some(_), _) => ALIGNER_SLUG.to_owned(),
        (None, Some(t)) => t.model_id().as_str().to_owned(),
        (None, None) => String::new(),
    };

    let mut energy = 0.0f64;
    for block in samples.chunks(16_384) {
        if is_cancelled(cancel) {
            return Err(TranscribeError::Cancelled);
        }
        energy += block.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>();
    }
    let too_quiet = energy < samples.len().max(1) as f64 * 1e-10;
    let audible = if too_quiet {
        0
    } else {
        count_audible_samples(samples, cancel)?
    };
    if too_quiet || audible < MIN_SPEECH_SAMPLES {
        progress(1, 1);
        let mut t = empty_transcript(&model_name, options, samples);
        if script.is_some() {
            t.aligner = Some(ALIGNER_SLUG.to_owned());
        }
        return Ok(t);
    }

    if let Some(script_text) = script {
        let Some(aligner) = aligner else {
            return Err(TranscribeError::Unsupported(
                "Aligning a script needs the word-timing helper, which is not installed."
                    .to_owned(),
            ));
        };
        use coursecraft_course::{MAX_TRANSCRIPT_BYTES, MAX_TRANSCRIPT_WORDS, MAX_WORD_CHARS};
        if script_text.len() > MAX_TRANSCRIPT_BYTES
            || script_text
                .split_whitespace()
                .enumerate()
                .any(|(i, word)| i >= MAX_TRANSCRIPT_WORDS || word.chars().count() > MAX_WORD_CHARS)
        {
            return Err(TranscribeError::Run(
                "The script exceeds the transcript limits.".to_owned(),
            ));
        }
        let words: Vec<String> = script_text.split_whitespace().map(str::to_owned).collect();
        if words.is_empty() {
            return Ok(empty_transcript(&model_name, options, samples));
        }
        let aligned = guarded(|| aligner.align(samples, &words, cancel))?;
        if is_cancelled(cancel) {
            return Err(TranscribeError::Cancelled);
        }
        progress(1, 1);
        let mut transcript = empty_transcript(&model_name, options, samples);
        transcript.aligner = Some(ALIGNER_SLUG.to_owned());
        transcript.words = chunk::merge_chunk_words(&[(0, aligned)], 1);
        return Ok(transcript);
    }

    let Some(transcriber) = transcriber else {
        return Err(TranscribeError::Unsupported(
            "No transcription model was chosen.".to_owned(),
        ));
    };
    let language = spoken_language(options);
    // The helper knows the letters and sounds of English only.
    let sharpen = transcriber.model_id().is_whisper() && aligner.is_some() && language == "en";
    // Zero overlap means this model's measured registry overlap (step b2).
    let requested_overlap = if options.overlap_secs == 0 {
        transcriber.model_id().chunk_overlap_secs()
    } else {
        options.overlap_secs
    };
    let (chunk_secs, overlap_secs) =
        chunk::clamp_chunk_params(options.chunk_secs, requested_overlap);
    let chunks = chunk::split_chunks_cancellable(samples, chunk_secs, overlap_secs, || {
        is_cancelled(cancel)
    })?;
    let total = chunks.len().max(1);
    let overlap_ms = u64::from(overlap_secs).saturating_mul(1000);
    let mut collected: Vec<TranscriptWord> = Vec::new();
    let mut used_aligner = false;
    progress(0, total);
    for (index, audio_chunk) in chunks.iter().enumerate() {
        if is_cancelled(cancel) {
            return Err(TranscribeError::Cancelled);
        }
        let mut words =
            guarded(|| transcriber.transcribe_chunk_in(audio_chunk.samples, &language, cancel))?;
        if is_cancelled(cancel) {
            return Err(TranscribeError::Cancelled);
        }
        if sharpen
            && !words.is_empty()
            && let Some(aligner_impl) = aligner
        {
            let texts: Vec<String> = words.iter().map(|w| w.text.clone()).collect();
            match guarded(|| aligner_impl.align(audio_chunk.samples, &texts, cancel)) {
                Ok(mut aligned)
                    if aligned.len() == words.len()
                        && !aligned.is_empty()
                        && aligned.iter().any(|w| w.confidence != Some(0.0)) =>
                {
                    let mut fallback = vec![false; aligned.len()];
                    for (index, (slot, raw)) in aligned.iter_mut().zip(words.iter()).enumerate() {
                        if slot.confidence == Some(0.0) {
                            if let Some(flag) = fallback.get_mut(index) {
                                *flag = true;
                            }
                            *slot = raw.clone();
                        } else if slot.confidence.is_none() {
                            slot.confidence = raw.confidence;
                        }
                    }
                    // The transcriber's rough times can sit before the
                    // previous aligned word; place each fallback word
                    // between its neighbours so transcript order holds.
                    place_fallback_words(&mut aligned, &fallback, duration_ms(audio_chunk.samples));
                    words = aligned;
                    used_aligner = true;
                }
                Ok(_) => {}
                Err(TranscribeError::Cancelled) => {
                    return Err(TranscribeError::Cancelled);
                }
                Err(_) => {
                    // Sharpening is best-effort: keep the model's own times.
                }
            }
            if is_cancelled(cancel) {
                return Err(TranscribeError::Cancelled);
            }
        }
        chunk::merge_one_chunk(&mut collected, audio_chunk.start_ms(), &words, overlap_ms);
        progress(index + 1, total);
    }
    let mut transcript = empty_transcript(&model_name, options, samples);
    if used_aligner {
        transcript.aligner = Some(ALIGNER_SLUG.to_owned());
    }
    // Keep transcript order (chunk order, then word order within a chunk);
    // clamp any time that would go backwards instead of re-sorting words
    // into a different order.
    chunk::clamp_monotonic_times(&mut collected);
    transcript.words = collected;
    Ok(transcript)
}

/// Decodes `bytes` to 16 kHz mono and transcribes the result.
pub fn transcribe_audio_bytes(
    bytes: &[u8],
    ext_hint: Option<&str>,
    transcriber: Option<&dyn Transcriber>,
    aligner: Option<&dyn ForcedAligner>,
    options: &TranscribeOptions,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Transcript, TranscribeError> {
    let samples = audio::decode_cancellable(bytes, ext_hint, || is_cancelled(cancel))?;
    transcribe_samples(&samples, transcriber, aligner, options, cancel, progress)
}

/// Load without any device fallback, for benchmarking.
///
/// # Errors
/// Returns an error if the requested device or model cannot be loaded.
pub fn load_transcriber_strict(
    id: ModelId,
    model_dir: &Path,
    use_metal: bool,
) -> Result<Box<dyn Transcriber>, TranscribeError> {
    match id {
        ModelId::WhisperTinyEn
        | ModelId::WhisperBaseEn
        | ModelId::WhisperSmallEn
        | ModelId::WhisperMediumEn
        | ModelId::WhisperLargeV3Turbo => Ok(Box::new(whisper::WhisperTranscriber::load(
            id, model_dir, use_metal,
        )?)),
        ModelId::CohereTranscribe2Nano | ModelId::CohereTranscribe2 => Ok(Box::new(
            cohere::CohereTranscriber::load(id, model_dir, use_metal)?,
        )),
        ModelId::ParakeetTdt06bV2 => Ok(Box::new(parakeet::ParakeetTranscriber::load(
            model_dir, use_metal,
        )?)),
        _ => Err(TranscribeError::Unsupported(format!(
            "The {} model is not supported in this build yet.",
            id.as_str()
        ))),
    }
}

/// Loads a transcriber model from its install folder.
///
/// With `use_metal` on macOS the model loads on Metal when it starts; if
/// loading on Metal fails, the model is loaded again on the CPU and the
/// failure is remembered for the session, so the next load of the same
/// model goes straight to the CPU. A model that loads on Metal but fails
/// its first run is replaced by a CPU copy on that run and retried once
/// (see `MetalFallbackTranscriber`).
///
/// # Errors
/// [`TranscribeError::Model`] when the model files are missing or damaged;
/// [`TranscribeError::Unsupported`] for model families not yet implemented.
pub fn load_transcriber(
    id: ModelId,
    model_dir: &Path,
    use_metal: bool,
) -> Result<Box<dyn Transcriber>, TranscribeError> {
    let key = id.as_str();
    let wanted = cfg!(target_os = "macos") && use_metal && !device::metal_disabled_for(key);
    match load_transcriber_strict(id, model_dir, wanted) {
        Ok(model) => Ok(Box::new(MetalFallbackTranscriber {
            inner: std::sync::Mutex::new(Loaded {
                model,
                on_metal: wanted,
            }),
            id,
            dir: model_dir.to_path_buf(),
        })),
        Err(_) if wanted => {
            // Remember the Metal failure only once the CPU load succeeds:
            // a load that also fails on the CPU says nothing about Metal
            // (the files may be missing or damaged), and a repaired model
            // must be free to try Metal again in this session.
            match load_transcriber_strict(id, model_dir, false) {
                Ok(model) => {
                    device::remember_metal_failure(key);
                    Ok(model)
                }
                Err(error) => Err(error),
            }
        }
        Err(error) => Err(error),
    }
}

/// Whether a guarded model call failed in a way a CPU retry could fix:
/// anything except the author cancelling.
fn metal_retryable(error: &TranscribeError) -> bool {
    !matches!(error, TranscribeError::Cancelled)
}

/// Runs one chunk, turning a model panic into a plain run error.
fn run_chunk_guarded(
    model: &dyn Transcriber,
    samples: &[f32],
    language: &str,
    cancel: &AtomicBool,
) -> Result<Vec<TranscriptWord>, TranscribeError> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        model.transcribe_chunk_in(samples, language, cancel)
    })) {
        Ok(result) => result,
        Err(_) => Err(TranscribeError::Run(
            "The model stopped unexpectedly.".to_owned(),
        )),
    }
}

struct Loaded<M> {
    model: M,
    on_metal: bool,
}

impl<M> Loaded<M> {
    fn run<T>(
        &mut self,
        key: &str,
        run: impl Fn(&M) -> Result<T, TranscribeError>,
        cpu: impl FnOnce() -> Result<M, TranscribeError>,
    ) -> Result<T, TranscribeError> {
        match run(&self.model) {
            Err(error) if self.on_metal && metal_retryable(&error) => {
                self.model = cpu().map_err(|_| error)?;
                device::remember_metal_failure(key);
                self.on_metal = false;
                run(&self.model)
            }
            result => result,
        }
    }
}

#[test]
fn rel0190_f7_failed_loads_do_not_disable_metal_for_the_session() {
    // A missing/corrupt model fails on the CPU too, so it proves nothing
    // about Metal: Metal must stay available for a repaired model.
    let dir = std::env::temp_dir().join(format!("coursecraft-rel0190-f7-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(load_transcriber(ModelId::WhisperTinyEn, &dir, true).is_err());
    assert!(
        !device::metal_disabled_for(ModelId::WhisperTinyEn.as_str()),
        "a failed CPU load must not remember a Metal failure"
    );
    assert!(load_aligner(&dir, true).is_err());
    assert!(
        !device::metal_disabled_for(ALIGNER_SLUG),
        "a failed CPU aligner load must not remember a Metal failure"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cpu_error_after_retry_does_not_reload() {
    let mut loaded = Loaded {
        model: true,
        on_metal: true,
    };
    let mut loads = 0;
    let mut cpu = || {
        loads += 1;
        Ok(false)
    };
    let fail = || TranscribeError::Run("failed".to_owned());
    let key = "m107-retry-test";
    loaded
        .run(
            key,
            |metal| if *metal { Err(fail()) } else { Ok(()) },
            &mut cpu,
        )
        .unwrap();
    assert!(loaded.run::<()>(key, |_| Err(fail()), cpu).is_err());
    assert_eq!(loads, 1);
}

/// A transcriber that, when its first Metal run fails, remembers the
/// failure for the session, swaps in a CPU copy of the same model and
/// retries that chunk once. CPU models and later chunks never pay for the
/// check beyond the lock they already need.
struct MetalFallbackTranscriber {
    inner: std::sync::Mutex<Loaded<Box<dyn Transcriber>>>,
    id: ModelId,
    dir: std::path::PathBuf,
}

impl Transcriber for MetalFallbackTranscriber {
    fn model_id(&self) -> ModelId {
        self.id
    }

    fn transcribe_chunk(
        &self,
        samples: &[f32],
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        self.transcribe_chunk_in(samples, "en", cancel)
    }

    fn transcribe_chunk_in(
        &self,
        samples: &[f32],
        language: &str,
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.run(
            self.id.as_str(),
            |model| run_chunk_guarded(model.as_ref(), samples, language, cancel),
            || load_transcriber_strict(self.id, &self.dir, false),
        )
    }
}

/// Load the aligner without device fallback.
///
/// # Errors
/// Returns an error if the device or weights are unavailable.
pub fn load_aligner_strict(
    model_dir: &Path,
    use_metal: bool,
) -> Result<Box<dyn ForcedAligner>, TranscribeError> {
    Ok(Box::new(aligner::Wav2Vec2Aligner::load(
        model_dir, use_metal,
    )?))
}

/// Loads the wav2vec2 word-timing helper from its install folder.
///
/// The Metal policy is the same as [`load_transcriber`]'s: load on Metal
/// when asked and it starts, fall back to the CPU (and remember it for the
/// session) when loading or the first run on Metal fails.
///
/// # Errors
/// [`TranscribeError::Model`] when the model files are missing or damaged.
pub fn load_aligner(
    model_dir: &Path,
    use_metal: bool,
) -> Result<Box<dyn ForcedAligner>, TranscribeError> {
    let wanted =
        cfg!(target_os = "macos") && use_metal && !device::metal_disabled_for(ALIGNER_SLUG);
    match aligner::Wav2Vec2Aligner::load(model_dir, wanted) {
        Ok(model) => Ok(Box::new(MetalFallbackAligner {
            inner: std::sync::Mutex::new(Loaded {
                model,
                on_metal: wanted,
            }),
            dir: model_dir.to_path_buf(),
        })),
        Err(_) if wanted => match aligner::Wav2Vec2Aligner::load(model_dir, false) {
            // Only a CPU load that succeeds proves the failure was Metal's.
            Ok(model) => {
                device::remember_metal_failure(ALIGNER_SLUG);
                Ok(Box::new(model) as Box<dyn ForcedAligner>)
            }
            Err(error) => Err(error),
        },
        Err(error) => Err(error),
    }
}

/// The aligner twin of [`MetalFallbackTranscriber`].
struct MetalFallbackAligner {
    inner: std::sync::Mutex<Loaded<aligner::Wav2Vec2Aligner>>,
    dir: std::path::PathBuf,
}

impl ForcedAligner for MetalFallbackAligner {
    fn align(
        &self,
        samples: &[f32],
        words: &[String],
        cancel: &AtomicBool,
    ) -> Result<Vec<TranscriptWord>, TranscribeError> {
        let run = |model: &aligner::Wav2Vec2Aligner| match std::panic::catch_unwind(
            std::panic::AssertUnwindSafe(|| model.align(samples, words, cancel)),
        ) {
            Ok(result) => result,
            Err(_) => Err(TranscribeError::Run(
                "The model stopped unexpectedly.".to_owned(),
            )),
        };
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.run(ALIGNER_SLUG, run, || {
            aligner::Wav2Vec2Aligner::load(&self.dir, false)
        })
    }
}
