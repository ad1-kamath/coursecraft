//! CourseCraft's optional offline voice: Kokoro-82M on candle.
//!
//! Desktop only. The model files are not part of CourseCraft; the app
//! downloads them when the author asks and hands this crate the folder. The
//! crate turns text into 24 kHz mono samples: it cleans and splits the text,
//! phonemizes it with `loqui-g2p` (GPL-free), packs sentences into chunks the
//! model handles well, runs the network and joins the chunks with short
//! pauses. Everything it is given is hostile: empty or huge text, odd
//! characters, unknown words, a damaged voice file, a speed of NaN.
//!
//! The network code is vendored from `voice-kokoro` (MIT); see
//! `LICENSE-voice-kokoro`, the `vendor` module and `ATTRIBUTION.md`.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use loqui_g2p::{Dialect, G2p, OovFallback};

pub mod text;
pub mod voices;
// Upstream style: allow the lints our own code is held to differently.
#[allow(
    clippy::all,
    clippy::pedantic,
    clippy::cognitive_complexity,
    clippy::too_many_arguments,
    dead_code,
    unused
)]
mod vendor;
pub mod wav;

pub use text::ChunkPlan;
pub use voices::{VoiceInfo, VoicePack, OFFERED};
pub use wav::encode_wav;

/// The model's sample rate.
pub const SAMPLE_RATE: u32 = 24_000;

/// Longest text accepted, in characters.
pub const MAX_TEXT_CHARS: usize = 20_000;

/// Slowest and fastest speed accepted.
pub const MIN_SPEED: f32 = 0.5;
/// See [`MIN_SPEED`].
pub const MAX_SPEED: f32 = 2.0;

/// Most audio one call may make (30 minutes), so a hostile input cannot
/// exhaust memory.
pub const MAX_SAMPLES: usize = SAMPLE_RATE as usize * 60 * 30;

/// Silence between two chunks, in milliseconds.
pub const PAUSE_MS: usize = 220;

/// The file names the model folder holds.
pub const CONFIG_FILE: &str = "config.json";
/// See [`CONFIG_FILE`].
pub const WEIGHTS_FILE: &str = "kokoro-v1_0.safetensors";
/// The folder inside the model folder that holds the voice packs.
pub const VOICES_DIR: &str = "voices";

/// Largest `config.json` read.
const MAX_CONFIG_BYTES: u64 = 256 * 1024;

/// One display word with its exact place in the synthesized audio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordTiming {
    /// The word as written, punctuation attached.
    pub text: String,
    /// Start in milliseconds from the start of the whole audio.
    pub start_ms: u64,
    /// End in milliseconds from the start of the whole audio.
    pub end_ms: u64,
}

/// One finished piece of a streamed synthesis.
///
/// `samples` is this chunk's own audio, preceded by the same pause
/// silence that sits between chunks in the full output (no pause before
/// the first chunk), so playing or saving the chunks in index order
/// reproduces the non-streamed audio exactly. `words` carry absolute
/// timings from the start of the whole text.
#[derive(Debug, Clone)]
pub struct ChunkAudio {
    /// Which chunk this is, from 0.
    pub index: usize,
    /// How many chunks the whole text makes.
    pub total: usize,
    /// 24 kHz mono samples: the inter-chunk pause (if any) then this
    /// chunk's speech.
    pub samples: Vec<f32>,
    /// Word timings for this chunk, in milliseconds from the start.
    pub words: Vec<WordTiming>,
}

/// Synthesized speech with the word timings the model predicted.
#[derive(Debug, Clone)]
pub struct SynthesisOutput {
    /// 24 kHz mono samples.
    pub samples: Vec<f32>,
    /// Word timings covering the whole audio, in speaking order.
    pub words: Vec<WordTiming>,
}

/// Turn one chunk's predicted token durations into word timings.
///
/// `word_spans` are `(text, tok_start, tok_end)` with a half-open token
/// range inside the chunk's `input_ids`. `pred_dur_with_bos_eos` is the
/// normalized vector from `forward_with_durations` (BOS, then one entry per
/// token, then EOS), so token `t` uses index `t + 1`. Frame counts are
/// scaled proportionally onto the chunk's real sample duration
/// (`chunk_samples_len` at `sample_rate`) and shifted by `chunk_offset_ms`;
/// callers advance the offset by the chunk duration plus `PAUSE_MS`
/// between chunks. Results are clamped so
/// `start_ms <= end_ms <= chunk_offset_ms + chunk_dur_ms` and never move
/// backwards. Negative, zero or huge durations, out-of-range spans and a
/// zero sample rate are handled without panicking.
#[must_use]
pub fn token_durations_to_word_timings(
    word_spans: &[(String, usize, usize)],
    pred_dur_with_bos_eos: &[i64],
    chunk_samples_len: usize,
    sample_rate: u32,
    chunk_offset_ms: u64,
) -> Vec<WordTiming> {
    let chunk_dur_ms =
        (chunk_samples_len as u64).saturating_mul(1000) / u64::from(sample_rate.max(1));
    let chunk_end_ms = chunk_offset_ms.saturating_add(chunk_dur_ms);
    // Prefix sums: prefix[k] is the total frames of the first k entries.
    let mut prefix: Vec<u64> = Vec::with_capacity(pred_dur_with_bos_eos.len() + 1);
    let mut running: u64 = 0;
    prefix.push(0);
    for &d in pred_dur_with_bos_eos {
        running = running.saturating_add(d.max(0) as u64);
        prefix.push(running);
    }
    let total_frames = running;
    let frames_before = |tok_start: usize| -> u64 {
        // BOS plus every token before tok_start: entries 0..=tok_start.
        let upto = tok_start
            .saturating_add(1)
            .min(prefix.len().saturating_sub(1));
        prefix.get(upto).copied().unwrap_or(total_frames)
    };
    let frames_through = |tok_start: usize, tok_end: usize| -> u64 {
        if tok_end <= tok_start {
            return frames_before(tok_start);
        }
        // Through the last token of the word: entries 0..=tok_end.
        let upto = tok_end
            .saturating_add(1)
            .min(prefix.len().saturating_sub(1));
        prefix.get(upto).copied().unwrap_or(total_frames)
    };
    let scale = |frames: u64| -> u64 {
        if total_frames == 0 || chunk_dur_ms == 0 {
            return 0;
        }
        let scaled = u128::from(frames) * u128::from(chunk_dur_ms) / u128::from(total_frames);
        scaled.min(u128::from(u64::MAX)) as u64
    };
    let mut out: Vec<WordTiming> = Vec::new();
    let mut previous_end = chunk_offset_ms;
    for (word_text, tok_start, tok_end) in word_spans {
        if word_text.trim().is_empty() {
            continue;
        }
        let end_tok = (*tok_end).max(*tok_start);
        let mut start_ms = chunk_offset_ms.saturating_add(scale(frames_before(*tok_start)));
        let mut end_ms = chunk_offset_ms.saturating_add(scale(frames_through(*tok_start, end_tok)));
        start_ms = start_ms.max(previous_end).min(chunk_end_ms);
        end_ms = end_ms.max(start_ms).min(chunk_end_ms);
        start_ms = start_ms.min(end_ms);
        previous_end = end_ms;
        out.push(WordTiming {
            text: word_text.clone(),
            start_ms,
            end_ms,
        });
    }
    out
}

/// What can go wrong. Every message is a plain sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KokoroError {
    /// The model files are missing or damaged.
    Model(String),
    /// The voice is unknown, not downloaded or damaged.
    Voice(String),
    /// The text cannot be spoken (empty, too long, nothing readable).
    Text(String),
    /// The speed is not a number.
    Speed,
    /// Cancelled by the author.
    Cancelled,
    /// The model failed while running.
    Run(String),
}

impl std::fmt::Display for KokoroError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Model(m) | Self::Voice(m) | Self::Text(m) | Self::Run(m) => f.write_str(m),
            Self::Speed => f.write_str("The speed is not a number."),
            Self::Cancelled => f.write_str("Cancelled."),
        }
    }
}

impl std::error::Error for KokoroError {}

/// Whether loading or running on Metal already failed this session. Once
/// set, every later Kokoro load goes straight to the CPU (the same policy
/// as `coursecraft-transcribe`'s device module, kept local so this crate
/// stays independent).
static METAL_DISABLED: AtomicBool = AtomicBool::new(false);

/// Whether Metal already failed for Kokoro this session.
#[must_use]
pub fn metal_disabled() -> bool {
    METAL_DISABLED.load(Ordering::Relaxed)
}

/// Remember that Metal failed for Kokoro this session.
fn remember_metal_failure() {
    METAL_DISABLED.store(true, Ordering::Relaxed);
}

/// A loaded Kokoro model.
pub struct Kokoro {
    model: Mutex<vendor::KModel>,
    config: vendor::ModelConfig,
    dir: PathBuf,
    device: Mutex<Device>,
    on_metal: AtomicBool,
    allow_fallback: bool,
    g2p: Mutex<HashMap<bool, Arc<G2p>>>,
    packs: Mutex<HashMap<String, Arc<VoicePack>>>,
}

impl Kokoro {
    /// Load the model from a folder holding `config.json`,
    /// `kokoro-v1_0.safetensors` and `voices/<id>.safetensors`.
    ///
    /// Always loads on the CPU for now: even after the step s10 vocoder
    /// work, the Metal output still differs from the CPU output beyond
    /// the M107 tolerance (measured max abs diff 0.083 against the CPU
    /// reference, tolerance 0.001; see `docs/testing/m107-bench-baseline.md`),
    /// so Kokoro stays on the CPU. Callers that explicitly want Metal (the
    /// bench) use [`Self::load_with_device`] or [`Self::load_strict`].
    ///
    /// # Errors
    /// Returns [`KokoroError::Model`] when a file is missing or damaged.
    pub fn load(model_dir: &Path) -> Result<Self, KokoroError> {
        Self::load_with_device(model_dir, false)
    }

    /// Load the model, preferring Metal on macOS when `use_metal` is set and
    /// falling back to the CPU when Metal cannot start, when loading on
    /// Metal fails, or when Metal already failed earlier this session.
    ///
    /// # Errors
    /// Returns [`KokoroError::Model`] when a file is missing or damaged.
    pub fn load_with_device(model_dir: &Path, use_metal: bool) -> Result<Self, KokoroError> {
        Self::load_selected(model_dir, use_metal, true)
    }

    /// Load and run exclusively on the requested benchmark device.
    ///
    /// # Errors
    /// Returns a model error if the device or weights are unavailable.
    pub fn load_strict(model_dir: &Path, use_metal: bool) -> Result<Self, KokoroError> {
        Self::load_selected(model_dir, use_metal, false)
    }

    fn load_selected(
        model_dir: &Path,
        use_metal: bool,
        allow_fallback: bool,
    ) -> Result<Self, KokoroError> {
        let bad = |what: &str| {
            KokoroError::Model(format!(
                "The Kokoro voice files are {what}. Remove and download them again."
            ))
        };
        let config_path = model_dir.join(CONFIG_FILE);
        let size = std::fs::metadata(&config_path)
            .map_err(|_| bad("missing"))?
            .len();
        if size > MAX_CONFIG_BYTES {
            return Err(bad("damaged"));
        }
        let config_text = std::fs::read_to_string(&config_path).map_err(|_| bad("damaged"))?;
        let config: vendor::ModelConfig =
            serde_json::from_str(&config_text).map_err(|_| bad("damaged"))?;
        let wanted = use_metal && (!allow_fallback || !metal_disabled());
        match Self::build_model(model_dir, &config, wanted) {
            Ok((model, device, on_metal)) => Ok(Self {
                model: Mutex::new(model),
                config,
                dir: model_dir.to_path_buf(),
                device: Mutex::new(device),
                allow_fallback,
                on_metal: AtomicBool::new(on_metal),
                g2p: Mutex::new(HashMap::new()),
                packs: Mutex::new(HashMap::new()),
            }),
            Err(_) if wanted && allow_fallback => {
                // Loading on Metal failed: load the same files on the CPU
                // instead, and remember the Metal failure only once that
                // succeeds (a CPU failure too means the files are at
                // fault, and a repaired model may retry Metal).
                let (model, device, on_metal) = Self::build_model(model_dir, &config, false)?;
                remember_metal_failure();
                Ok(Self {
                    model: Mutex::new(model),
                    config,
                    dir: model_dir.to_path_buf(),
                    device: Mutex::new(device),
                    allow_fallback,
                    on_metal: AtomicBool::new(on_metal),
                    g2p: Mutex::new(HashMap::new()),
                    packs: Mutex::new(HashMap::new()),
                })
            }
            Err(error) => Err(error),
        }
    }

    /// Build the network on the CPU, or on Metal when `use_metal` is set
    /// and Metal starts. The weights file is read on each call, so a Metal
    /// failure can be retried on the CPU without holding two copies.
    fn build_model(
        model_dir: &Path,
        config: &vendor::ModelConfig,
        use_metal: bool,
    ) -> Result<(vendor::KModel, Device, bool), KokoroError> {
        let bad = |what: &str| {
            KokoroError::Model(format!(
                "The Kokoro voice files are {what}. Remove and download them again."
            ))
        };
        let (device, on_metal) = select_kokoro_device(use_metal);
        if use_metal && !on_metal {
            return Err(KokoroError::Model("Metal unavailable".to_owned()));
        }
        let weights = std::fs::read(model_dir.join(WEIGHTS_FILE)).map_err(|_| bad("missing"))?;
        let vb = VarBuilder::from_buffered_safetensors(weights, DType::F32, &device)
            .map_err(|_| bad("damaged"))?;
        let model = catch_unwind(AssertUnwindSafe(|| vendor::KModel::load(config, vb)))
            .map_err(|_| bad("damaged"))?
            .map_err(|_| bad("damaged"))?;
        Ok((model, device, on_metal))
    }

    /// Whether this model is running on Metal (macOS) rather than the CPU.
    #[must_use]
    pub fn is_metal(&self) -> bool {
        self.on_metal.load(Ordering::Relaxed)
    }

    /// The voices that are on the offered list and have a pack file in the folder.
    #[must_use]
    pub fn voices(&self) -> Vec<VoiceInfo> {
        offered_voices_in(&self.dir)
    }

    /// Make speech. `speed` is clamped to [`MIN_SPEED`]..=[`MAX_SPEED`].
    /// Returns 24 kHz mono samples in `-1.0..=1.0`.
    ///
    /// # Errors
    /// See [`KokoroError`].
    pub fn synthesize(
        &self,
        text: &str,
        voice: &str,
        speed: f32,
        cancel: &AtomicBool,
    ) -> Result<Vec<f32>, KokoroError> {
        self.synthesize_with_progress(text, voice, speed, cancel, &mut |_, _| {})
    }

    /// Like [`Kokoro::synthesize`], calling `progress(done, total)` in chunks
    /// before the first chunk and after each one.
    ///
    /// # Errors
    /// See [`KokoroError`].
    pub fn synthesize_with_progress(
        &self,
        text: &str,
        voice: &str,
        speed: f32,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Vec<f32>, KokoroError> {
        Ok(self
            .synthesize_timed_with_progress(text, voice, speed, cancel, progress)?
            .samples)
    }

    /// Like [`Kokoro::synthesize_with_progress`], also returning the exact
    /// word timings the model predicted for this text.
    ///
    /// # Errors
    /// See [`KokoroError`].
    pub fn synthesize_timed_with_progress(
        &self,
        text: &str,
        voice: &str,
        speed: f32,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<SynthesisOutput, KokoroError> {
        self.synthesize_timed_inner(text, voice, speed, cancel, progress, false, &mut |_| {})
    }

    /// Like [`Kokoro::synthesize_timed_with_progress`], also handing each
    /// finished chunk to `on_chunk` as soon as it is made, so a preview
    /// can start playing the first chunk while later chunks are still
    /// being made. The returned output is the same audio and word
    /// timings as the non-streaming call; joining the chunks' samples in
    /// order gives the same samples too.
    ///
    /// # Errors
    /// See [`KokoroError`].
    pub fn synthesize_timed_streaming_with_progress(
        &self,
        text: &str,
        voice: &str,
        speed: f32,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(usize, usize),
        on_chunk: &mut dyn FnMut(&ChunkAudio),
    ) -> Result<SynthesisOutput, KokoroError> {
        self.synthesize_timed_inner(text, voice, speed, cancel, progress, false, on_chunk)
    }

    /// Make speech with the decoder's random sources switched off, so the
    /// same text always gives the same audio. Used for measurements.
    ///
    /// # Errors
    /// See [`KokoroError`].
    pub fn synthesize_deterministic_with_progress(
        &self,
        text: &str,
        voice: &str,
        speed: f32,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Vec<f32>, KokoroError> {
        Ok(self
            .synthesize_timed_inner(text, voice, speed, cancel, progress, true, &mut |_| {})?
            .samples)
    }

    /// Deterministic like [`Kokoro::synthesize_deterministic_with_progress`],
    /// also handing each finished chunk to `on_chunk` as it is made.
    ///
    /// # Errors
    /// See [`KokoroError`].
    pub fn synthesize_deterministic_streaming_with_progress(
        &self,
        text: &str,
        voice: &str,
        speed: f32,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(usize, usize),
        on_chunk: &mut dyn FnMut(&ChunkAudio),
    ) -> Result<Vec<f32>, KokoroError> {
        Ok(self
            .synthesize_timed_inner(text, voice, speed, cancel, progress, true, on_chunk)?
            .samples)
    }

    #[allow(clippy::too_many_arguments)]
    fn synthesize_timed_inner(
        &self,
        text: &str,
        voice: &str,
        speed: f32,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(usize, usize),
        deterministic: bool,
        on_chunk: &mut dyn FnMut(&ChunkAudio),
    ) -> Result<SynthesisOutput, KokoroError> {
        let speed = check_speed(speed)?;
        if cancel.load(Ordering::Relaxed) {
            return Err(KokoroError::Cancelled);
        }
        let cleaned = prepare_text(text)?;
        let chunks = self.plan_inner(&cleaned, voice, Some(cancel))?;
        let pack = self.pack(voice)?;
        let total = chunks.len();
        progress(0, total);
        let pause = vec![0.0_f32; SAMPLE_RATE as usize * PAUSE_MS / 1000];
        let mut audio: Vec<f32> = Vec::new();
        let mut words: Vec<WordTiming> = Vec::new();
        // Start of a word split across chunks, set by its first piece so
        // its one timing (carried by the last piece) spans every piece.
        let mut split_word_start: Option<u64> = None;
        for (index, chunk) in chunks.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(KokoroError::Cancelled);
            }
            let chunk_offset_ms = (audio.len() as u64).saturating_mul(1000)
                / u64::from(SAMPLE_RATE.max(1))
                + if index > 0 {
                    (pause.len() as u64).saturating_mul(1000) / u64::from(SAMPLE_RATE.max(1))
                } else {
                    0
                };
            let (samples, pred_dur) =
                self.run_chunk_timed_cancelled(&chunk.tokens, &pack, speed, deterministic, cancel)?;
            let mut chunk_samples: Vec<f32> = Vec::new();
            if index > 0 {
                chunk_samples.extend_from_slice(&pause);
            }
            let mut chunk_words = token_durations_to_word_timings(
                &chunk.word_spans,
                &pred_dur,
                samples.len(),
                SAMPLE_RATE,
                chunk_offset_ms,
            );
            if chunk.split_word_unfinished && split_word_start.is_none() {
                let synth = vec![("x".to_string(), 0_usize, chunk.tokens.len())];
                if let Some(first) = token_durations_to_word_timings(
                    &synth,
                    &pred_dur,
                    samples.len(),
                    SAMPLE_RATE,
                    chunk_offset_ms,
                )
                .into_iter()
                .next()
                {
                    split_word_start = Some(first.start_ms);
                }
            }
            if chunk.continues_split_word {
                if let (Some(start), Some(span_idx)) =
                    (split_word_start, chunk.split_word_span_index)
                {
                    // Output index of that span (empty spans are skipped).
                    let out_idx = chunk.word_spans[..span_idx.min(chunk.word_spans.len())]
                        .iter()
                        .filter(|(t, _, _)| !t.trim().is_empty())
                        .count();
                    if let Some(word) = chunk_words.get_mut(out_idx) {
                        if start < word.start_ms {
                            word.start_ms = start;
                        }
                    }
                }
            }
            if !chunk.split_word_unfinished {
                split_word_start = None;
            }
            chunk_samples.extend_from_slice(&samples);
            if audio.len().saturating_add(chunk_samples.len()) > MAX_SAMPLES {
                return Err(KokoroError::Text(
                    "That text makes too much audio. Try a shorter text.".to_string(),
                ));
            }
            let finished = ChunkAudio {
                index,
                total,
                samples: chunk_samples,
                words: chunk_words,
            };
            on_chunk(&finished);
            audio.extend_from_slice(&finished.samples);
            words.extend(finished.words);
            progress(index + 1, total);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(KokoroError::Cancelled);
        }
        Ok(SynthesisOutput {
            samples: audio,
            words,
        })
    }

    /// Text to per-word token chunks for a voice (test helper; the
    /// synthesis path uses `plan_inner` so it can be cancelled).
    #[cfg(test)]
    fn plan(&self, cleaned: &str, voice: &str) -> Result<Vec<text::ChunkPlan>, KokoroError> {
        self.plan_inner(cleaned, voice, None)
    }

    fn plan_inner(
        &self,
        cleaned: &str,
        voice: &str,
        cancel: Option<&AtomicBool>,
    ) -> Result<Vec<text::ChunkPlan>, KokoroError> {
        check_cancelled(cancel)?;
        let british = match Dialect::for_kokoro_voice(voice) {
            Some(Dialect::British) => true,
            Some(Dialect::American) => false,
            None => {
                return Err(KokoroError::Voice(
                    "This voice is not available.".to_string(),
                ));
            }
        };
        let g2p = self.g2p_for(british)?;
        let mut sentences: Vec<Vec<(String, Vec<i64>)>> = Vec::new();
        for sentence in text::split_sentences(cleaned) {
            check_cancelled(cancel)?;
            // Display words keep inline pronunciation markup together as
            // one word (see `text::display_words`).
            let display_storage = text::display_words(&sentence);
            let display: Vec<&str> = display_storage.iter().map(String::as_str).collect();
            // Phonemize the whole sentence at once, so context picks the
            // right reading of words like "read" (past tense after
            // "yesterday"); fall back to one word at a time only when
            // the sentence tokens do not line up with the display words.
            let phonemes = sentence_phonemes_inner(&g2p, &sentence, cancel)?;
            let mut words: Vec<(String, Vec<i64>)> = Vec::new();
            for (word, word_phonemes) in display.iter().zip(phonemes.iter()) {
                let ids: Vec<i64> = word_phonemes
                    .chars()
                    .filter_map(|c| self.config.vocab.get(&c.to_string()).copied())
                    .collect();
                words.push(((*word).to_string(), ids));
            }
            sentences.push(words);
        }
        let chunks = text::pack_word_chunks(&sentences, text::TARGET_CHUNK_TOKENS);
        if chunks.is_empty() {
            return Err(KokoroError::Text(
                "There is nothing readable in that text.".to_string(),
            ));
        }
        Ok(chunks)
    }

    fn g2p_for(&self, british: bool) -> Result<Arc<G2p>, KokoroError> {
        let mut map = self
            .g2p
            .lock()
            .map_err(|_| KokoroError::Run("The voice is busy.".to_string()))?;
        if let Some(found) = map.get(&british) {
            return Ok(Arc::clone(found));
        }
        let dialect = if british {
            Dialect::British
        } else {
            Dialect::American
        };
        let made = G2p::new(dialect, OovFallback::Neural).map_err(|_| {
            KokoroError::Model("The Kokoro pronunciation data is damaged.".to_string())
        })?;
        let made = Arc::new(made);
        map.insert(british, Arc::clone(&made));
        Ok(made)
    }

    fn pack(&self, voice: &str) -> Result<Arc<VoicePack>, KokoroError> {
        if !OFFERED.iter().any(|v| v.0 == voice) {
            return Err(KokoroError::Voice(
                "This voice is not available.".to_string(),
            ));
        }
        let mut map = self
            .packs
            .lock()
            .map_err(|_| KokoroError::Run("The voice is busy.".to_string()))?;
        if let Some(found) = map.get(voice) {
            return Ok(Arc::clone(found));
        }
        let path = self
            .dir
            .join(VOICES_DIR)
            .join(format!("{voice}.safetensors"));
        let bytes = std::fs::read(&path).map_err(|_| {
            KokoroError::Voice(
                "This voice isn't downloaded. Download the Kokoro voice again.".to_string(),
            )
        })?;
        let pack = VoicePack::parse(&bytes).map_err(|e| KokoroError::Voice(e.0))?;
        let pack = Arc::new(pack);
        map.insert(voice.to_string(), Arc::clone(&pack));
        Ok(pack)
    }

    #[cfg(test)]
    fn run_chunk_timed(
        &self,
        ids: &[i64],
        pack: &VoicePack,
        speed: f32,
        deterministic: bool,
    ) -> Result<(Vec<f32>, Vec<i64>), KokoroError> {
        self.run_chunk_timed_cancelled(ids, pack, speed, deterministic, &AtomicBool::new(false))
    }

    fn run_chunk_timed_cancelled(
        &self,
        ids: &[i64],
        pack: &VoicePack,
        speed: f32,
        deterministic: bool,
        cancel: &AtomicBool,
    ) -> Result<(Vec<f32>, Vec<i64>), KokoroError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(KokoroError::Cancelled);
        }
        let run_error = || {
            KokoroError::Run(
                "The Kokoro voice couldn't make this audio. Try other text.".to_string(),
            )
        };
        let mode = if deterministic {
            vendor::SynthesisMode::Deterministic
        } else {
            vendor::SynthesisMode::Stochastic
        };
        let style = pack.style_for(ids.len());
        let attempt = |model: &vendor::KModel, device: &Device| {
            catch_unwind(AssertUnwindSafe(
                || -> candle_core::Result<(Vec<f32>, Vec<i64>)> {
                    let ref_s = Tensor::from_vec(style.to_vec(), (1, voices::STYLE_DIM), device)?;
                    let (audio, pred_dur) = model.forward_with_durations_cancelled(
                        ids,
                        &ref_s,
                        speed,
                        device,
                        mode,
                        Some(cancel),
                    )?;
                    Ok((audio.to_dtype(DType::F32)?.to_vec1::<f32>()?, pred_dur))
                },
            ))
        };
        let sanitize = |(samples, pred_dur): (Vec<f32>, Vec<i64>)| {
            (
                samples
                    .into_iter()
                    .map(|s| {
                        if s.is_finite() {
                            s.clamp(-1.0, 1.0)
                        } else {
                            0.0
                        }
                    })
                    .collect(),
                pred_dur,
            )
        };
        let mut model = self
            .model
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut device = self
            .device
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match attempt(&model, &device) {
            Ok(Ok(done)) => Ok(sanitize(done)),
            _ if cancel.load(Ordering::Relaxed) => Err(KokoroError::Cancelled),
            _ if self.allow_fallback && self.is_metal() => {
                // The first Metal run failed: swap in a CPU copy of the
                // same model and retry once, remembering the failure only
                // once the CPU copy is loaded.
                match Self::build_model(&self.dir, &self.config, false) {
                    Ok((cpu_model, cpu_device, _)) => {
                        remember_metal_failure();
                        *model = cpu_model;
                        *device = cpu_device;
                        self.on_metal.store(false, Ordering::Relaxed);
                        match attempt(&model, &device) {
                            Ok(Ok(done)) => Ok(sanitize(done)),
                            _ if cancel.load(Ordering::Relaxed) => Err(KokoroError::Cancelled),
                            _ => Err(run_error()),
                        }
                    }
                    Err(_) => Err(run_error()),
                }
            }
            _ => Err(run_error()),
        }
    }
}

/// Sentences up to this many characters go to the phonemizer in one
/// call, exactly as before. Longer ones are fed in pieces (see
/// [`sentence_phonemes_inner`]), which bounds the phonemizer's
/// quadratic behaviour on long punctuation runs to a fixed piece size.
const MAX_DIRECT_G2P_CHARS: usize = 512;

/// Piece size for long sentences fed to the phonemizer a piece at a time.
const G2P_PIECE_CHARS: usize = 128;

fn check_cancelled(cancel: Option<&AtomicBool>) -> Result<(), KokoroError> {
    match cancel {
        Some(flag) if flag.load(Ordering::Relaxed) => Err(KokoroError::Cancelled),
        _ => Ok(()),
    }
}

fn g2p_run_error() -> KokoroError {
    KokoroError::Run("CourseCraft couldn't read that text aloud.".to_string())
}

/// Phonemes for one display word per entry, from the whole sentence.
///
/// The sentence tokens carry the context that picks readings like
/// "read"/`ɹˈɛd` after "yesterday"; [`text::assign_display_tokens`]
/// places each token's phonemes on its display word, keeping inline
/// pronunciation markup (`[hello world](/hɛloʊ wɜrld/)`) as one word
/// spoken with its given phonemes. When the tokens do not line up with
/// the display words, each word is phonemized on its own, which is what
/// the crate did before sentence-level G2P.
///
/// The display words are derived from the sentence with
/// [`text::display_words`]; the `display` argument is kept for callers
/// that split on white space themselves (which parts markup words
/// wrongly) and is used only when it already matches.
#[cfg(test)]
fn sentence_phonemes(
    g2p: &G2p,
    sentence: &str,
    _display: &[&str],
) -> Result<Vec<String>, KokoroError> {
    sentence_phonemes_inner(g2p, sentence, None)
}

fn sentence_phonemes_inner(
    g2p: &G2p,
    sentence: &str,
    cancel: Option<&AtomicBool>,
) -> Result<Vec<String>, KokoroError> {
    check_cancelled(cancel)?;
    let units = text::display_words(sentence);
    if sentence.chars().count() <= MAX_DIRECT_G2P_CHARS {
        let mut out = vec![String::new(); units.len()];
        phonemize_piece(g2p, sentence, &units, &[], cancel, &mut out)?;
        return Ok(out);
    }
    // Long sentence: feed the phonemizer bounded pieces so a run of
    // brackets or other punctuation stays linear overall (each piece
    // is at most `G2P_PIECE_CHARS`, so its quadratic cost is bounded),
    // checking for cancel between pieces. Pieces break only between
    // display words, except a single word longer than a piece, which
    // is cut into pieces whose phonemes join back onto that word.
    let mut out = vec![String::new(); units.len()];
    let mut piece_text = String::new();
    let mut piece_units: Vec<String> = Vec::new();
    let mut piece_slots: Vec<usize> = Vec::new();
    let mut piece_chars = 0_usize;
    for (index, unit) in units.iter().enumerate() {
        let unit_chars = unit.chars().count();
        if unit_chars > G2P_PIECE_CHARS {
            if !piece_units.is_empty() {
                phonemize_piece(
                    g2p,
                    &piece_text,
                    &piece_units,
                    &piece_slots,
                    cancel,
                    &mut out,
                )?;
                piece_text.clear();
                piece_units.clear();
                piece_slots.clear();
                piece_chars = 0;
            }
            for text in text::split_unit_for_g2p(unit, G2P_PIECE_CHARS) {
                phonemize_piece(
                    g2p,
                    &text,
                    std::slice::from_ref(&text),
                    &[index],
                    cancel,
                    &mut out,
                )?;
            }
            continue;
        }
        let joined = if piece_units.is_empty() {
            unit_chars
        } else {
            piece_chars + 1 + unit_chars
        };
        if !piece_units.is_empty() && joined > G2P_PIECE_CHARS {
            phonemize_piece(
                g2p,
                &piece_text,
                &piece_units,
                &piece_slots,
                cancel,
                &mut out,
            )?;
            piece_text.clear();
            piece_units.clear();
            piece_slots.clear();
            piece_chars = 0;
        }
        if !piece_units.is_empty() {
            piece_text.push(' ');
            piece_chars += 1;
        }
        piece_text.push_str(unit);
        piece_chars += unit_chars;
        piece_units.push(unit.clone());
        piece_slots.push(index);
    }
    if !piece_units.is_empty() {
        phonemize_piece(
            g2p,
            &piece_text,
            &piece_units,
            &piece_slots,
            cancel,
            &mut out,
        )?;
    }
    Ok(out)
}

/// Phonemize one piece of a sentence and place the results into `out`:
/// whole-sentence tokens when they line up with the piece's display
/// words, otherwise one word at a time. `slots` maps each piece word to
/// its index in `out`; empty means the piece words are `out` itself in
/// order (the single-call path).
fn phonemize_piece(
    g2p: &G2p,
    piece_text: &str,
    piece_units: &[String],
    slots: &[usize],
    cancel: Option<&AtomicBool>,
    out: &mut [String],
) -> Result<(), KokoroError> {
    check_cancelled(cancel)?;
    let tokens =
        catch_unwind(AssertUnwindSafe(|| g2p.tokens(piece_text))).map_err(|_| g2p_run_error())?;
    let owned: Vec<(String, String)> = tokens
        .iter()
        .map(|token| (token.text.clone(), token.phonemes.clone()))
        .collect();
    let slot_of = |i: usize| slots.get(i).copied().unwrap_or(i);
    if let Some(mapped) = text::assign_display_tokens(piece_units, &owned) {
        for (i, phonemes) in mapped.into_iter().enumerate() {
            if let Some(slot) = out.get_mut(slot_of(i)) {
                slot.push_str(&phonemes);
            }
        }
        return Ok(());
    }
    for (i, word) in piece_units.iter().enumerate() {
        check_cancelled(cancel)?;
        let phonemes =
            catch_unwind(AssertUnwindSafe(|| g2p.phonemize(word))).map_err(|_| g2p_run_error())?;
        if let Some(slot) = out.get_mut(slot_of(i)) {
            slot.push_str(&phonemes);
        }
    }
    Ok(())
}

/// Picks the compute device: Metal on macOS when asked, not already
/// disabled for the session, and it starts; otherwise the CPU.
fn select_kokoro_device(use_metal: bool) -> (Device, bool) {
    #[cfg(target_os = "macos")]
    {
        if use_metal && !metal_disabled() {
            if let Ok(Ok(device)) = std::panic::catch_unwind(|| Device::new_metal(0)) {
                return (device, true);
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = use_metal;
    }
    (Device::Cpu, false)
}

/// The offered voices that have a pack file in `model_dir/voices`.
#[must_use]
pub fn offered_voices_in(model_dir: &Path) -> Vec<VoiceInfo> {
    OFFERED
        .iter()
        .filter(|(id, _, _)| {
            model_dir
                .join(VOICES_DIR)
                .join(format!("{id}.safetensors"))
                .is_file()
        })
        .map(|(id, label, grade)| VoiceInfo {
            id: (*id).to_string(),
            label: (*label).to_string(),
            grade: (*grade).to_string(),
        })
        .collect()
}

/// Validate a speed: not NaN or infinite, then clamp.
///
/// # Errors
/// [`KokoroError::Speed`] for NaN or infinity.
pub fn check_speed(speed: f32) -> Result<f32, KokoroError> {
    if speed.is_finite() {
        Ok(speed.clamp(MIN_SPEED, MAX_SPEED))
    } else {
        Err(KokoroError::Speed)
    }
}

/// Clean text and apply the length rules.
///
/// # Errors
/// [`KokoroError::Text`] when the text is empty or longer than [`MAX_TEXT_CHARS`].
pub fn prepare_text(text: &str) -> Result<String, KokoroError> {
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(KokoroError::Text(
            "That text is too long. Try a shorter text.".to_string(),
        ));
    }
    let cleaned = text::clean_text(text);
    if cleaned.is_empty() {
        return Err(KokoroError::Text("Type the words to speak.".to_string()));
    }
    Ok(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_is_clamped_and_nan_rejected() {
        assert_eq!(check_speed(0.0), Ok(MIN_SPEED));
        assert_eq!(check_speed(99.0), Ok(MAX_SPEED));
        assert_eq!(check_speed(1.0), Ok(1.0));
        assert_eq!(check_speed(f32::NAN), Err(KokoroError::Speed));
        assert_eq!(check_speed(f32::INFINITY), Err(KokoroError::Speed));
    }

    #[test]
    fn text_rules() {
        assert!(prepare_text("").is_err());
        assert!(prepare_text(" \n\t\u{0} ").is_err());
        assert!(prepare_text(&"a".repeat(MAX_TEXT_CHARS + 1)).is_err());
        assert_eq!(prepare_text("Hi  there").as_deref(), Ok("Hi there"));
        assert!(prepare_text("😀🎉✨ 日本").is_ok());
    }

    #[test]
    fn loading_a_missing_or_broken_folder_is_an_error_not_a_panic() {
        let dir = std::env::temp_dir().join(format!("cc-kokoro-missing-{}", std::process::id()));
        assert!(matches!(Kokoro::load(&dir), Err(KokoroError::Model(_))));
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join(CONFIG_FILE), "{ nope").expect("write");
        assert!(matches!(Kokoro::load(&dir), Err(KokoroError::Model(_))));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn only_offered_packs_in_the_folder_are_listed() {
        let dir = std::env::temp_dir().join(format!("cc-kokoro-voices-{}", std::process::id()));
        let voices = dir.join(VOICES_DIR);
        std::fs::create_dir_all(&voices).expect("dir");
        std::fs::write(voices.join("af_heart.safetensors"), b"x").expect("write");
        std::fs::write(voices.join("zz_other.safetensors"), b"x").expect("write");
        let listed = offered_voices_in(&dir);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, "af_heart");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Runs the real model. Set `COURSECRAFT_KOKORO_DIR` to a folder with the
    /// downloaded files and run `cargo test --release -p coursecraft-kokoro --
    /// --ignored --nocapture`.
    #[test]
    #[ignore = "needs the downloaded Kokoro files"]
    fn real_model_speaks() {
        let dir = std::env::var("COURSECRAFT_KOKORO_DIR")
            .expect("Set COURSECRAFT_KOKORO_DIR to downloaded Kokoro weights");
        let started = std::time::Instant::now();
        let kokoro = Kokoro::load(Path::new(&dir)).expect("load");
        println!("load: {:?}", started.elapsed());
        let sample = "Welcome to this course. In this lesson, you will learn how to complete the safety checklist before every shift.";
        for voice in ["af_heart", "bm_george"] {
            let cancel = AtomicBool::new(false);
            let started = std::time::Instant::now();
            let audio = kokoro
                .synthesize(sample, voice, 1.0, &cancel)
                .expect("speak");
            let secs = audio.len() as f64 / f64::from(SAMPLE_RATE);
            let took = started.elapsed().as_secs_f64();
            let peak = audio.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
            println!(
                "{voice}: {secs:.2}s of audio in {took:.2}s, RTF {:.2}, peak {peak:.2}",
                took / secs
            );
            assert!(secs > 3.0 && secs < 15.0 && peak > 0.05);
            if let Ok(out) = std::env::var("COURSECRAFT_KOKORO_OUT") {
                std::fs::write(
                    format!("{out}/{voice}.wav"),
                    encode_wav(&audio, SAMPLE_RATE),
                )
                .expect("write wav");
            }
        }
        // Hostile input must come back as errors or audio, never a panic.
        let cancel = AtomicBool::new(false);
        assert!(kokoro.synthesize("😀🎉", "af_heart", 1.0, &cancel).is_err());
        assert!(kokoro.synthesize("", "af_heart", 1.0, &cancel).is_err());
        assert!(kokoro
            .synthesize("Hello", "af_heart", f32::NAN, &cancel)
            .is_err());
        assert!(kokoro
            .synthesize("Hello", "../../etc/passwd", 1.0, &cancel)
            .is_err());
        assert!(kokoro
            .synthesize(
                "Okonkwo xAPI Kubernetes 85% zxqvbn",
                "af_heart",
                0.0,
                &cancel
            )
            .is_ok());
        let long_word = "a".repeat(3000);
        let _ = kokoro.synthesize(&long_word, "af_heart", 2.0, &cancel);
        let cancelled = AtomicBool::new(true);
        assert_eq!(
            kokoro.synthesize("Hello there.", "af_heart", 1.0, &cancelled),
            Err(KokoroError::Cancelled)
        );
    }

    /// Runs the real model deterministically twice and compares every sample.
    #[test]
    #[ignore = "needs the downloaded Kokoro files"]
    fn m107_s1_kokoro_deterministic_output_repeats_identically() {
        let dir = std::env::var("COURSECRAFT_KOKORO_DIR")
            .expect("Set COURSECRAFT_KOKORO_DIR to downloaded Kokoro weights");
        let kokoro = Kokoro::load(Path::new(&dir)).expect("load");
        let cancel = AtomicBool::new(false);
        let sample = "Welcome to CourseCraft. Let's sync this slide to your narration.";
        let first = kokoro
            .synthesize_deterministic_with_progress(
                sample,
                "af_heart",
                1.0,
                &cancel,
                &mut |_, _| {},
            )
            .expect("first deterministic run");
        let second = kokoro
            .synthesize_deterministic_with_progress(
                sample,
                "af_heart",
                1.0,
                &cancel,
                &mut |_, _| {},
            )
            .expect("second deterministic run");
        assert!(!first.is_empty());
        assert_eq!(first, second);
    }

    fn assert_monotonic(words: &[WordTiming]) {
        for word in words {
            assert!(word.start_ms <= word.end_ms);
        }
        for window in words.windows(2) {
            assert!(window[0].end_ms <= window[1].start_ms);
        }
    }

    fn assert_all_at(words: &[WordTiming], ms: u64) {
        assert_eq!(words.len(), 2);
        for word in words {
            assert_eq!((word.start_ms, word.end_ms), (ms, ms));
        }
    }

    #[test]
    fn m101_t10_kokoro_duration_math_multi_word_chunks_and_pauses() {
        // Chunk 1: BOS=10, "Hello" tokens 0-1, space token 2, "world."
        // tokens 3-4, EOS=40. Total frames = 140. 16800 samples at 24 kHz
        // is 700 ms, so each frame scales to 5 ms.
        let spans = vec![
            ("Hello".to_string(), 0_usize, 2_usize),
            ("world.".to_string(), 3_usize, 5_usize),
        ];
        let pred = vec![10_i64, 10, 20, 10, 20, 30, 40];
        let words = token_durations_to_word_timings(&spans, &pred, 16_800, SAMPLE_RATE, 0);
        assert_eq!(words.len(), 2);
        // Hello starts after BOS (10 frames) and ends after its 2 tokens.
        assert_eq!((words[0].start_ms, words[0].end_ms), (50, 200));
        // world. starts after BOS + Hello + the space token, ends before EOS.
        assert_eq!((words[1].start_ms, words[1].end_ms), (250, 500));
        assert_eq!(words[1].text, "world.", "display punctuation is kept");

        // Chunk 2 begins after chunk 1 plus the inter-chunk pause.
        let offset2 = 700 + PAUSE_MS as u64;
        let spans2 = vec![("Again".to_string(), 0_usize, 1_usize)];
        let pred2 = vec![0_i64, 10, 0]; // BOS 0, one token 10 frames, EOS 0.
        let words2 = token_durations_to_word_timings(&spans2, &pred2, 2_400, SAMPLE_RATE, offset2);
        assert_eq!(words2.len(), 1);
        assert_eq!(words2[0].start_ms, offset2);
        assert_eq!(words2[0].end_ms, offset2 + 100);
        assert!(words2[0].start_ms >= 700 + PAUSE_MS as u64);

        // A zero-token punctuation word gets a single instant, monotonic
        // with its neighbours.
        let spans3 = vec![
            ("Hello".to_string(), 0_usize, 1_usize),
            ("\u{2014}".to_string(), 2_usize, 2_usize),
            ("again".to_string(), 2_usize, 3_usize),
        ];
        let pred3 = vec![10_i64, 20, 10, 20, 10];
        let words3 = token_durations_to_word_timings(&spans3, &pred3, 1_680, SAMPLE_RATE, 0);
        assert_eq!(words3.len(), 3);
        assert_monotonic(&words3);
        assert_eq!(words3[1].start_ms, words3[1].end_ms);

        // Zero frames, negative frames, a zero sample rate and an
        // out-of-range span never panic or divide by zero.
        let hostile = vec![i64::MIN, -5, 0, i64::MAX];
        assert_all_at(
            &token_durations_to_word_timings(&spans, &hostile, 0, 0, 123),
            123,
        );
        // Exercise the total_frames == 0 path with non-zero chunk duration.
        let all_zero = vec![0_i64; 7];
        assert_all_at(
            &token_durations_to_word_timings(&spans, &all_zero, 2_400, SAMPLE_RATE, 90),
            90,
        );
        let all_negative = vec![i64::MIN, -5, -1];
        assert_all_at(
            &token_durations_to_word_timings(&spans, &all_negative, 2_400, SAMPLE_RATE, 77),
            77,
        );
        let odd = vec![("far".to_string(), 10_000_usize, 20_000_usize)];
        let words5 = token_durations_to_word_timings(&odd, &pred, 2_400, SAMPLE_RATE, 50);
        assert_eq!(words5.len(), 1);
        assert!(words5[0].start_ms <= words5[0].end_ms);
        assert!(words5[0].end_ms <= 150);
        assert!(token_durations_to_word_timings(&[], &[], 100, SAMPLE_RATE, 0).is_empty());
    }

    #[test]
    #[ignore = "needs downloaded Kokoro files in COURSECRAFT_KOKORO_DIR"]
    fn m101_t10_real_kokoro_produces_word_timings() {
        let dir = std::env::var("COURSECRAFT_KOKORO_DIR")
            .expect("Set COURSECRAFT_KOKORO_DIR to downloaded Kokoro weights");
        let kokoro = Kokoro::load(Path::new(&dir)).expect("load");
        let sample = "Welcome to this course. You will learn the safety checklist. ".repeat(8);
        let sample = sample.trim();
        let expected_words = sample.split_whitespace().count();
        let cancel = AtomicBool::new(false);
        let out = kokoro
            .synthesize_timed_with_progress(sample, "af_heart", 1.0, &cancel, &mut |_, _| {})
            .expect("speak timed");
        assert_eq!(out.words.len(), expected_words, "one timing per word");
        assert_eq!(
            out.words
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>(),
            sample.split_whitespace().collect::<Vec<_>>()
        );
        let chunks = kokoro
            .plan(&prepare_text(sample).unwrap(), "af_heart")
            .unwrap();
        assert!(
            chunks.len() >= 2,
            "the sample must cross a synthesis chunk boundary"
        );
        let pack = kokoro.pack("af_heart").unwrap();
        let mut offset_samples = 0usize;
        let mut word_idx = 0usize;
        for (index, chunk) in chunks.iter().enumerate() {
            if index > 0 {
                let pause = SAMPLE_RATE as usize * PAUSE_MS / 1000;
                assert!(out.samples[offset_samples..offset_samples + pause]
                    .iter()
                    .all(|s| *s == 0.0));
                offset_samples += pause;
            }
            let (samples, durations) = kokoro
                .run_chunk_timed(&chunk.tokens, &pack, 1.0, false)
                .unwrap();
            assert_eq!(durations.len(), chunk.tokens.len() + 2);
            let frames: u64 = durations.iter().map(|d| (*d).max(0) as u64).sum();
            assert!(frames > 0);
            let chunk_ms = samples.len() as u64 * 1000 / u64::from(SAMPLE_RATE);
            let offset = offset_samples as u64 * 1000 / u64::from(SAMPLE_RATE);
            for (text, start, end) in &chunk.word_spans {
                let boundary = |token: usize| {
                    let before: u64 = durations[..=token].iter().map(|d| (*d).max(0) as u64).sum();
                    offset + before * chunk_ms / frames
                };
                let word = &out.words[word_idx];
                assert_eq!(&word.text, text);
                assert_eq!(word.start_ms, boundary(*start));
                assert_eq!(word.end_ms, boundary(*end));
                word_idx += 1;
            }
            offset_samples += samples.len();
        }
        assert_eq!(offset_samples, out.samples.len());
        assert_eq!(word_idx, out.words.len());
        let wav_ms = (out.samples.len() as u64 * 1000) / u64::from(SAMPLE_RATE);
        let last_end = out.words.last().map_or(0, |w| w.end_ms);
        assert!(
            last_end.abs_diff(wav_ms) <= 250,
            "final word ends at {last_end} ms, WAV is {wav_ms} ms"
        );
        assert_monotonic(&out.words);
    }

    #[test]
    fn portable_dependencies_are_unconditional() {
        let manifest = include_str!("../Cargo.toml");
        let common = manifest.split("[target.").next().unwrap();
        for name in [
            "loqui-g2p",
            "safetensors",
            "serde.workspace",
            "serde_json.workspace",
        ] {
            assert!(common.contains(name));
        }
    }

    #[test]
    fn m107_s4_kokoro_cpu_load_stays_cpu_when_metal_disabled() {
        // The CPU load never consults Metal, so the session flag (whatever
        // earlier tests left it as) cannot change its outcome: a missing
        // folder is still a plain model error, never a panic.
        let dir = std::env::temp_dir().join(format!("cc-kokoro-m107-s4-{}", std::process::id()));
        assert!(matches!(
            Kokoro::load_with_device(&dir, false),
            Err(KokoroError::Model(_))
        ));
    }

    #[test]
    fn rel0190_f7_failed_kokoro_load_does_not_disable_metal() {
        // A folder with a readable config but no weights fails on the CPU
        // too, so it must not remember a Metal failure for the session.
        // (Run on a slug this flag has not already consumed: skip when a
        // previous test already disabled Metal.)
        if metal_disabled() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("cc-kokoro-rel0190-f7-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        // A valid config with no weights file: the load gets past reading
        // the config and fails for the missing weights on either device.
        let config_text = r#"{"istftnet":{"upsample_kernel_sizes":[4],"upsample_rates":[2],"gen_istft_hop_size":1,"gen_istft_n_fft":4,"resblock_dilation_sizes":[[1]],"resblock_kernel_sizes":[3],"upsample_initial_channel":8},"hidden_dim":8,"n_layer":1,"n_token":10,"style_dim":8,"plbert":{"hidden_size":8,"num_attention_heads":1,"num_hidden_layers":1,"intermediate_size":8,"max_position_embeddings":8,"dropout":0.0}}"#;
        let parsed: Result<vendor::ModelConfig, _> = serde_json::from_str(config_text);
        assert!(parsed.is_ok(), "test config must parse: {:?}", parsed.err());
        std::fs::write(dir.join(CONFIG_FILE), config_text).expect("write config");
        match Kokoro::load_with_device(&dir, true) {
            Err(KokoroError::Model(message)) => {
                assert!(message.contains("missing"), "unexpected error: {message}");
            }
            Err(other) => panic!("unexpected error: {other}"),
            Ok(_) => panic!("load must fail for missing weights"),
        }
        assert!(
            !metal_disabled(),
            "a load that also fails on the CPU must not disable Metal"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn m107_s11_sentence_g2p_reads_context_and_keeps_word_slots() {
        // The embedded G2P data is part of the crate, so this needs no
        // downloaded model files.
        let g2p = G2p::new(Dialect::American, OovFallback::Neural).expect("g2p");
        let sentence = "You read yesterday.";
        let display: Vec<&str> = sentence.split_whitespace().collect();
        let phonemes = sentence_phonemes(&g2p, sentence, &display).expect("sentence phonemes");
        assert_eq!(display.len(), phonemes.len(), "one slot per display word");
        // Context reads "read" as the past tense, not the present.
        assert_eq!(phonemes[1], "ɹˈɛd");
        assert_eq!(phonemes[2], "jˈɛstəɹdˌA.");
        // The old per-word reading of the bare word was the present tense.
        assert_eq!(g2p.phonemize("read"), "ɹˈid");

        // Split punctuation and silent tokens land on their display word.
        let sentence = "It costs $5.50 today.";
        let display: Vec<&str> = sentence.split_whitespace().collect();
        let phonemes = sentence_phonemes(&g2p, sentence, &display).expect("money phonemes");
        assert_eq!(display.len(), phonemes.len());
        assert!(
            phonemes[2].contains("fˈIv"),
            "$5.50 reads as money: {:?}",
            phonemes[2]
        );
        assert!(
            phonemes[3].ends_with('.'),
            "full stop stays: {:?}",
            phonemes[3]
        );

        // Words that cannot be phonemized keep an empty slot; the
        // readable words around them are unaffected.
        let sentence = "Say 日本語 now.";
        let display: Vec<&str> = sentence.split_whitespace().collect();
        let phonemes = sentence_phonemes(&g2p, sentence, &display).expect("mixed phonemes");
        assert_eq!(display.len(), phonemes.len());
        assert_eq!(phonemes[1], "");
        assert!(!phonemes[0].is_empty() && !phonemes[2].is_empty());
    }

    /// Runs the real model: streamed chunks join back into exactly the
    /// non-streamed audio, a one-chunk text keeps the s10 output, and
    /// the first chunk is handed over well before the last one is made.
    #[test]
    #[ignore = "needs the downloaded Kokoro files"]
    fn m107_s11_streaming_chunks_rejoin_and_first_chunk_is_early() {
        let dir = std::env::var("COURSECRAFT_KOKORO_DIR")
            .expect("Set COURSECRAFT_KOKORO_DIR to downloaded Kokoro weights");
        let kokoro = Kokoro::load(Path::new(&dir)).expect("load");
        let cancel = AtomicBool::new(false);
        let sample = "Welcome to this course. In this lesson, you will learn how to complete the safety checklist before every shift. ".repeat(6);
        let sample = sample.trim();
        let started = std::time::Instant::now();
        let mut first_chunk_ms: Option<f64> = None;
        let mut joined: Vec<f32> = Vec::new();
        let mut streamed_words: Vec<WordTiming> = Vec::new();
        let mut seen: Vec<(usize, usize)> = Vec::new();
        let out = kokoro
            .synthesize_timed_streaming_with_progress(
                sample,
                "af_heart",
                1.0,
                &cancel,
                &mut |_, _| {},
                &mut |chunk: &ChunkAudio| {
                    if first_chunk_ms.is_none() {
                        first_chunk_ms = Some(started.elapsed().as_secs_f64() * 1000.0);
                    }
                    seen.push((chunk.index, chunk.total));
                    joined.extend_from_slice(&chunk.samples);
                    streamed_words.extend(chunk.words.iter().cloned());
                },
            )
            .expect("stream");
        let total_ms = started.elapsed().as_secs_f64() * 1000.0;
        let first_ms = first_chunk_ms.expect("at least one chunk");
        println!("STREAM chunks={seen:?} first_chunk_ms={first_ms:.0} total_ms={total_ms:.0}");
        assert!(seen.len() >= 3, "the sample must cross chunk boundaries");
        for (position, (index, total)) in seen.iter().enumerate() {
            assert_eq!(*index, position);
            assert_eq!(*total, seen.len());
        }
        assert_eq!(joined, out.samples, "chunks rejoin to the full audio");
        assert_eq!(
            streamed_words, out.words,
            "chunk word timings are the full timings"
        );
        assert!(
            first_ms < total_ms / 2.0,
            "first chunk at {first_ms} ms of {total_ms} ms total"
        );

        // One chunk, context-free words: byte-identical to the s10
        // output recorded before sentence-level G2P (FNV-1a over the
        // sample bits, recorded in the s11 commit notes).
        let hello = kokoro
            .synthesize_deterministic_with_progress(
                "Hello world.",
                "af_heart",
                1.0,
                &cancel,
                &mut |_, _| {},
            )
            .expect("hello");
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for sample in &hello {
            for byte in sample.to_bits().to_le_bytes() {
                hash ^= u64::from(byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        println!("HELLO len={} hash={hash:#x}", hello.len());
        assert_eq!(hello.len(), 36_600);
        assert_eq!(
            hash, 0x6c18_8e48_441e_132b,
            "single-chunk output unchanged from s10"
        );
    }

    #[test]
    fn m90_t3_kokoro_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Kokoro>();
    }

    #[test]
    fn hunt0190s_b_inline_markup_keeps_sentence_pronunciation() {
        let g2p = G2p::new(Dialect::American, OovFallback::Neural).expect("g2p");
        let sentence = "I read [read](/ɹɛd/) yesterday.";
        let display: Vec<&str> = sentence.split_whitespace().collect();
        let phonemes = sentence_phonemes(&g2p, sentence, &display).expect("phonemes");
        assert_eq!(display.len(), phonemes.len());
        assert_eq!(
            phonemes[1], "ɹˈɛd",
            "inline markup dropped the sentence context for read: {phonemes:?}"
        );
    }

    #[test]
    fn hunt0190s_b_multiword_inline_markup_keeps_words_spoken() {
        let g2p = G2p::new(Dialect::American, OovFallback::Neural).expect("g2p");
        let sentence = "I read [hello world](/hɛloʊ wɜrld/) today.";
        let display: Vec<&str> = sentence.split_whitespace().collect();
        let phonemes = sentence_phonemes(&g2p, sentence, &display).expect("phonemes");
        let joined = phonemes.concat();
        assert!(
            joined.contains("hɛloʊ") && joined.contains("wɜrld"),
            "multi-word markup lost its pronunciation: {display:?} -> {phonemes:?}"
        );
    }

    #[test]
    fn hunt0190s_b_cancel_stops_synthesis_before_the_chunk_finishes() {
        use std::sync::mpsc;
        use std::time::Duration;

        let dir = std::env::var("COURSECRAFT_KOKORO_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/Users/aditya/Models/coursecraft/kokoro-82m"));
        if !dir.join(WEIGHTS_FILE).is_file() {
            return;
        }
        let kokoro = Kokoro::load(&dir).expect("load");
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = kokoro.synthesize_timed_with_progress(
                "Welcome to the course. In this lesson you will learn how to complete the \
                 safety checklist before every shift and keep your team safe.",
                "af_heart",
                1.0,
                &worker_cancel,
                &mut |_, _| {},
            );
            let _ = tx.send(result.is_err());
        });
        std::thread::sleep(Duration::from_millis(1200));
        cancel.store(true, Ordering::Relaxed);
        // Cancel takes up to 0.6 s in a debug build, by where in the chunk it
        // lands; finishing the chunk takes about 20 s.
        let stopped = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("cancelled synthesis did not return within 5 s of Cancel");
        assert!(stopped, "cancelled synthesis returned audio");
    }

    #[test]
    fn hunt0190s_b_abbreviation_does_not_split_a_long_sentence() {
        let g2p = G2p::new(Dialect::American, OovFallback::Neural).expect("g2p");
        let text = format!("Dr. {}end.", "word ".repeat(60));
        let cleaned = prepare_text(&text).expect("cleaned");
        let sentences: Vec<Vec<(String, Vec<i64>)>> = text::split_sentences(&cleaned)
            .iter()
            .map(|sentence| {
                let display: Vec<&str> = sentence.split_whitespace().collect();
                let phonemes = sentence_phonemes(&g2p, sentence, &display).expect("phonemes");
                display
                    .iter()
                    .zip(phonemes.iter())
                    .map(|(word, phonemes)| {
                        (
                            (*word).to_string(),
                            phonemes.chars().map(|_| 5_i64).collect(),
                        )
                    })
                    .collect()
            })
            .collect();
        let chunks = text::pack_word_chunks(&sentences, text::TARGET_CHUNK_TOKENS);
        assert_eq!(
            chunks.len(),
            1,
            "Dr. split the sentence into {} chunks (a pause after the title)",
            chunks.len()
        );
    }

    #[test]
    fn m107_b3_g2p_bracket_runs_are_fast_and_cancellable() {
        let g2p = G2p::new(Dialect::American, OovFallback::Neural).expect("g2p");
        // A run of brackets (with or without inline markup) used to take
        // seconds in one phonemizer call; long sentences now go in bounded
        // pieces and markup scanning stays linear.
        let cases = [
            "(".repeat(4_000),
            "[]()".repeat(1_000),
            format!("{}[a](/a/)", "(".repeat(3_990)),
            "[a]()".repeat(800),
            format!("[{}](/a/)", "(".repeat(3_990)),
            "[".repeat(4_000),
            "[](".repeat(1_333),
            format!("{} read it yesterday.", "word ".repeat(300)),
        ];
        for sentence in &cases {
            let display: Vec<&str> = sentence.split_whitespace().collect();
            let started = std::time::Instant::now();
            let phonemes = sentence_phonemes(&g2p, sentence, &display).expect("phonemes");
            let elapsed = started.elapsed();
            assert!(
                phonemes.len() == text::display_words(sentence).len(),
                "one slot per display word for {} chars",
                sentence.chars().count()
            );
            // Hang guard only: these cases ran in well under a second here
            // in a debug build; the growth check below pins the scaling.
            assert!(
                elapsed < std::time::Duration::from_secs(10),
                "G2P on {} chars took {elapsed:?}",
                sentence.chars().count()
            );
            // Cancel is honoured on every long case.
            let cancelled = AtomicBool::new(true);
            assert_eq!(
                sentence_phonemes_inner(&g2p, sentence, Some(&cancelled)),
                Err(KokoroError::Cancelled)
            );
        }

        // Growth, not a wall-clock limit: four times the bracket run must
        // not take more than about eight times as long (best of 3). The
        // smaller size takes tens of ms here, so a few ms of noise on a slow
        // machine cannot move the ratio near eight; the smaller time is
        // floored at 25 ms for faster machines still. A rescanning markup
        // scan grows sixteen-fold here and exceeds the floored bound.
        let measure = |brackets: usize| {
            let sentence = "(".repeat(brackets);
            let display: Vec<&str> = sentence.split_whitespace().collect();
            (0..3)
                .map(|_| {
                    let started = std::time::Instant::now();
                    let _ = sentence_phonemes(&g2p, &sentence, &display).expect("phonemes");
                    started.elapsed()
                })
                .min()
                .unwrap_or_default()
        };
        let small = measure(2_000).max(std::time::Duration::from_millis(25));
        let large = measure(8_000).max(std::time::Duration::from_millis(25));
        assert!(
            large <= small * 8,
            "G2P grew faster than the run: 2000 brackets took {small:?}, 8000 took {large:?}"
        );
    }

    /// Runs the real model: a word longer than one chunk gets one
    /// timing that starts with its first piece and ends with its last.
    #[test]
    #[ignore = "needs the downloaded Kokoro files"]
    fn m107_b3_real_long_word_timing_spans_all_pieces() {
        let dir = std::env::var("COURSECRAFT_KOKORO_DIR")
            .expect("Set COURSECRAFT_KOKORO_DIR to downloaded Kokoro weights");
        let kokoro = Kokoro::load(Path::new(&dir)).expect("load");
        let cancel = AtomicBool::new(false);
        let long_word = "a".repeat(1_500);
        let out = kokoro
            .synthesize_timed_with_progress(&long_word, "af_heart", 1.0, &cancel, &mut |_, _| {})
            .expect("speak long word");
        assert_eq!(out.words.len(), 1, "one timing for the split word");
        let total_ms =
            (out.samples.len() as u64).saturating_mul(1000) / u64::from(SAMPLE_RATE.max(1));
        assert!(
            out.words[0].start_ms < 1_000,
            "word starts at {} ms",
            out.words[0].start_ms
        );
        assert!(
            out.words[0].end_ms >= total_ms.saturating_sub(500),
            "word ends at {} ms of {} ms",
            out.words[0].end_ms,
            total_ms
        );
    }

    #[test]
    fn hunt0190s_b_long_word_split_across_chunks_keeps_end_timing() {
        let sentences = vec![vec![("longword".to_string(), vec![7_i64; 1_200])]];
        let chunks = text::pack_word_chunks(&sentences, text::TARGET_CHUNK_TOKENS);
        assert_eq!(chunks.len(), 3);
        let samples_per_token = SAMPLE_RATE as usize / 50; // 20 ms per token
        let mut words = Vec::new();
        let mut offset_ms = 0u64;
        let mut total_ms = 0u64;
        for (i, chunk) in chunks.iter().enumerate() {
            if i > 0 {
                offset_ms += PAUSE_MS as u64;
                total_ms += PAUSE_MS as u64;
            }
            let samples_len = chunk.tokens.len() * samples_per_token;
            let chunk_ms = samples_len as u64 * 1000 / u64::from(SAMPLE_RATE);
            let mut pred = vec![1_i64; chunk.tokens.len() + 2];
            pred[chunk.tokens.len() + 1] = 0;
            words.extend(token_durations_to_word_timings(
                &chunk.word_spans,
                &pred,
                samples_len,
                SAMPLE_RATE,
                offset_ms,
            ));
            offset_ms += chunk_ms;
            total_ms += chunk_ms;
        }
        assert_eq!(words.len(), 1);
        assert!(
            words[0].end_ms >= total_ms.saturating_sub(50),
            "the only word ends at {} ms of {} ms of audio",
            words[0].end_ms,
            total_ms
        );
    }
}
