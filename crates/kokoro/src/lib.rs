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

/// A loaded Kokoro model.
pub struct Kokoro {
    model: vendor::KModel,
    config: vendor::ModelConfig,
    dir: PathBuf,
    g2p: Mutex<HashMap<bool, Arc<G2p>>>,
    packs: Mutex<HashMap<String, Arc<VoicePack>>>,
}

impl Kokoro {
    /// Load the model from a folder holding `config.json`,
    /// `kokoro-v1_0.safetensors` and `voices/<id>.safetensors`.
    ///
    /// # Errors
    /// Returns [`KokoroError::Model`] when a file is missing or damaged.
    pub fn load(model_dir: &Path) -> Result<Self, KokoroError> {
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
        let weights = std::fs::read(model_dir.join(WEIGHTS_FILE)).map_err(|_| bad("missing"))?;
        let device = Device::Cpu;
        let vb = VarBuilder::from_buffered_safetensors(weights, DType::F32, &device)
            .map_err(|_| bad("damaged"))?;
        let model = catch_unwind(AssertUnwindSafe(|| vendor::KModel::load(&config, vb)))
            .map_err(|_| bad("damaged"))?
            .map_err(|_| bad("damaged"))?;
        Ok(Self {
            model,
            config,
            dir: model_dir.to_path_buf(),
            g2p: Mutex::new(HashMap::new()),
            packs: Mutex::new(HashMap::new()),
        })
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
        let speed = check_speed(speed)?;
        let cleaned = prepare_text(text)?;
        let chunks = self.plan(&cleaned, voice)?;
        let pack = self.pack(voice)?;
        let total = chunks.len();
        progress(0, total);
        let pause = vec![0.0_f32; SAMPLE_RATE as usize * PAUSE_MS / 1000];
        let mut audio: Vec<f32> = Vec::new();
        for (index, ids) in chunks.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(KokoroError::Cancelled);
            }
            let samples = self.run_chunk(ids, &pack, speed)?;
            if index > 0 {
                audio.extend_from_slice(&pause);
            }
            audio.extend_from_slice(&samples);
            if audio.len() > MAX_SAMPLES {
                return Err(KokoroError::Text(
                    "That text makes too much audio. Try a shorter text.".to_string(),
                ));
            }
            progress(index + 1, total);
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(KokoroError::Cancelled);
        }
        Ok(audio)
    }

    /// Text to token chunks for a voice.
    fn plan(&self, cleaned: &str, voice: &str) -> Result<Vec<Vec<i64>>, KokoroError> {
        let british = match Dialect::for_kokoro_voice(voice) {
            Some(Dialect::British) => true,
            Some(Dialect::American) => false,
            None => {
                return Err(KokoroError::Voice(
                    "This voice is not available.".to_string(),
                ))
            }
        };
        let g2p = self.g2p_for(british)?;
        let mut runs: Vec<Vec<i64>> = Vec::new();
        for sentence in text::split_sentences(cleaned) {
            let phonemes =
                catch_unwind(AssertUnwindSafe(|| g2p.phonemize(&sentence))).map_err(|_| {
                    KokoroError::Run("CourseCraft couldn't read that text aloud.".to_string())
                })?;
            let ids: Vec<i64> = phonemes
                .chars()
                .filter_map(|c| self.config.vocab.get(&c.to_string()).copied())
                .collect();
            runs.push(ids);
        }
        let chunks = text::pack_chunks(&runs, text::TARGET_CHUNK_TOKENS);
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

    fn run_chunk(
        &self,
        ids: &[i64],
        pack: &VoicePack,
        speed: f32,
    ) -> Result<Vec<f32>, KokoroError> {
        let run_error = || {
            KokoroError::Run(
                "The Kokoro voice couldn't make this audio. Try other text.".to_string(),
            )
        };
        let device = Device::Cpu;
        let style = pack.style_for(ids.len());
        let result = catch_unwind(AssertUnwindSafe(|| -> candle_core::Result<Vec<f32>> {
            let ref_s = Tensor::from_vec(style.to_vec(), (1, voices::STYLE_DIM), &device)?;
            let audio = self.model.forward_with_mode(
                ids,
                &ref_s,
                speed,
                &device,
                vendor::SynthesisMode::Stochastic,
            )?;
            audio.to_vec1::<f32>()
        }));
        match result {
            Ok(Ok(samples)) => Ok(samples
                .into_iter()
                .map(|s| {
                    if s.is_finite() {
                        s.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                })
                .collect()),
            _ => Err(run_error()),
        }
    }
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
        let Ok(dir) = std::env::var("COURSECRAFT_KOKORO_DIR") else {
            return;
        };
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

    #[test]
    fn m90_t3_kokoro_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Kokoro>();
    }
}
