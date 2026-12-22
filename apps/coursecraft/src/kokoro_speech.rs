//! Narration with the downloaded Kokoro voice (desktop only).
//!
//! Runs on a worker thread started by [`crate::ai::AiClient::begin_kokoro_speech`].
//! The loaded model is kept warm in memory and evicted after 5 minutes of idle
//! time (or immediately when the model files are removed). On machines with
//! 8 GB or less of memory the model is not kept warm at all (step s12).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{Duration, Instant};

use coursecraft_kokoro::{ChunkAudio, Kokoro, SAMPLE_RATE, encode_wav};

/// The text limit, the same one the other narration sources use.
const MAX_TEXT_CHARS: usize = coursecraft_ai::MAX_SPEECH_CHARS;

/// How long an idle Kokoro model stays warm in memory before eviction.
const IDLE_TTL: Duration = Duration::from_secs(300);

/// How long a loaded Kokoro model stays warm: zero on machines with 8 GB or
/// less of memory, so its model is unloaded as soon as its job ends (step
/// s12); the five-minute idle rule everywhere else.
fn idle_ttl(low_memory: bool) -> Duration {
    if low_memory { Duration::ZERO } else { IDLE_TTL }
}

struct WarmEntry<T> {
    dir: PathBuf,
    value: Arc<T>,
    last_used: Instant,
}

struct WarmCache<T>(Option<WarmEntry<T>>);

impl<T> WarmCache<T> {
    const fn new() -> Self {
        Self(None)
    }

    fn get(&mut self, dir: &Path, now: Instant) -> Option<Arc<T>> {
        let entry = self.0.as_mut()?;
        if entry.dir == dir {
            entry.last_used = now;
            Some(Arc::clone(&entry.value))
        } else {
            None
        }
    }

    fn put(&mut self, dir: PathBuf, value: Arc<T>, now: Instant) {
        self.0 = Some(WarmEntry {
            dir,
            value,
            last_used: now,
        });
    }

    fn evict_if_idle_with(
        &mut self,
        now: Instant,
        ttl: impl FnOnce() -> Duration,
    ) -> Option<Duration> {
        let entry = self.0.as_ref()?;
        let ttl = ttl();
        let elapsed = now.saturating_duration_since(entry.last_used);
        if elapsed >= ttl {
            self.0 = None;
            None
        } else {
            Some(ttl.saturating_sub(elapsed))
        }
    }

    #[cfg(test)]
    fn evict_if_idle(&mut self, now: Instant, ttl: Duration) -> Option<Duration> {
        self.evict_if_idle_with(now, || ttl)
    }

    fn evict(&mut self) {
        self.0 = None;
    }
}

static KOKORO_CACHE: Mutex<WarmCache<Kokoro>> = Mutex::new(WarmCache::new());

/// Evict the cached Kokoro model if it has been idle for [`IDLE_TTL`].
///
/// Uses `try_lock` so the UI thread never blocks while a worker is updating
/// the cache. Returns `Some(remaining)` if a model is still warm so the caller
/// can schedule a delayed wake.
pub fn evict_if_idle(now: Instant) -> Option<Duration> {
    // UI thread: only a reading already taken may decide, never a new
    // (blocking) one; unknown counts as a normal machine.
    let ttl = || idle_ttl(coursecraft_transcribe::device::is_low_memory_machine_if_known());
    match KOKORO_CACHE.try_lock() {
        Ok(mut cache) => cache.evict_if_idle_with(now, ttl),
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner().evict_if_idle_with(now, ttl),
        Err(TryLockError::WouldBlock) => None,
    }
}

/// Drop any cached Kokoro model immediately.
pub fn evict_cached_model() {
    let mut cache = KOKORO_CACHE.lock().unwrap_or_else(|p| p.into_inner());
    cache.evict();
}

/// A WAV file plus the transcript sidecar for its exact word timings.
pub struct TimedWav {
    /// The WAV bytes (16-bit, 24 kHz, mono).
    pub wav: Vec<u8>,
    /// The `<audio>.transcript.json` contents for `wav`.
    pub transcript_json: Vec<u8>,
}

/// Convert Kokoro word timings to transcript JSON bytes.
///
/// Pure, so it can be checked without the model. Words with blank text are
/// dropped by the transcript reader; confidence is `Some(1.0)` because
/// these timings are the model's own predicted durations, not estimates.
///
/// # Errors
/// A plain sentence when the transcript cannot be serialized.
pub fn transcript_json_for_words(
    words: &[coursecraft_kokoro::WordTiming],
    duration_ms: u64,
) -> Result<Vec<u8>, String> {
    let transcript = coursecraft_course::Transcript {
        schema_version: 1,
        model: "kokoro-82m".to_string(),
        aligner: None,
        language: "en".to_string(),
        duration_ms,
        words: words
            .iter()
            .map(|word| coursecraft_course::TranscriptWord {
                text: word.text.clone(),
                start_ms: word.start_ms,
                end_ms: word.end_ms,
                confidence: Some(1.0),
            })
            .collect(),
    };
    coursecraft_course::to_transcript_json(&transcript).map_err(|error| error.to_string())
}

/// Make a WAV file (16-bit, 24 kHz, mono) from text, with word timings.
///
/// `progress(done, total)` is called before the first part and after each one.
///
/// # Errors
/// A plain sentence. A cancelled run says "Cancelled.".
pub fn synthesize_wav_timed(
    model_dir: &Path,
    text: &str,
    voice: &str,
    speed: f32,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<TimedWav, String> {
    if text.trim().is_empty() {
        return Err("Type the words to speak.".to_string());
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err("Shorten the text to fit the character limit".to_string());
    }
    let mut no_chunks = |_: &ChunkAudio| {};
    synthesize_wav_timed_inner(
        model_dir,
        text,
        voice,
        speed,
        cancel,
        progress,
        &mut no_chunks,
    )
}

/// Like [`synthesize_wav_timed`], also handing every finished chunk to
/// `on_chunk` while the rest is still being made, so a preview can start
/// with the first chunk. The returned WAV is the same one file as
/// before, with the same word timings.
///
/// # Errors
/// A plain sentence. A cancelled run says "Cancelled.".
pub fn synthesize_wav_timed_streaming(
    model_dir: &Path,
    text: &str,
    voice: &str,
    speed: f32,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
    on_chunk: &mut dyn FnMut(&ChunkAudio),
) -> Result<TimedWav, String> {
    if text.trim().is_empty() {
        return Err("Type the words to speak.".to_string());
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err("Shorten the text to fit the character limit".to_string());
    }
    synthesize_wav_timed_inner(model_dir, text, voice, speed, cancel, progress, on_chunk)
}

fn synthesize_wav_timed_inner(
    model_dir: &Path,
    text: &str,
    voice: &str,
    speed: f32,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
    on_chunk: &mut dyn FnMut(&ChunkAudio),
) -> Result<TimedWav, String> {
    let run = || -> Result<TimedWav, String> {
        // Worker thread: start the one total-memory reading in the
        // background so the UI thread never has to wait for it.
        coursecraft_transcribe::device::warm_total_memory();
        let cached = {
            let mut cache = KOKORO_CACHE.lock().unwrap_or_else(|p| p.into_inner());
            cache.get(model_dir, Instant::now())
        };
        let kokoro = match cached {
            Some(model) => model,
            // CPU load on purpose: Kokoro's Metal output is outside the
            // measured tolerance until the vocoder step (see
            // `Kokoro::load`), so the app does not use Metal for this
            // model yet. The force-CPU setting evicts this cache.
            None => Arc::new(Kokoro::load(model_dir).map_err(|error| error.to_string())?),
        };
        let out = kokoro
            .synthesize_timed_streaming_with_progress(
                text, voice, speed, cancel, progress, on_chunk,
            )
            .map_err(|error| error.to_string())?;
        // On low-memory machines the job is over, so unload right away
        // instead of keeping the model warm (step s12): skip the cache and
        // drop this worker's copy before the WAV is encoded.
        let low_memory = coursecraft_transcribe::device::is_low_memory_machine();
        if low_memory {
            drop(kokoro);
        } else {
            let mut cache = KOKORO_CACHE.lock().unwrap_or_else(|p| p.into_inner());
            cache.put(model_dir.to_path_buf(), kokoro, Instant::now());
        }
        let duration_ms =
            (out.samples.len() as u64).saturating_mul(1000) / u64::from(SAMPLE_RATE.max(1));
        let transcript_json = transcript_json_for_words(&out.words, duration_ms)?;
        Ok(TimedWav {
            wav: encode_wav(&out.samples, SAMPLE_RATE),
            transcript_json,
        })
    };
    // The engine already turns panics into errors; this is the second net, so a
    // surprise can never take the editor down.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
        .unwrap_or_else(|_| Err("The Kokoro voice stopped unexpectedly. Try again.".to_string()))
}

/// Make a WAV file (16-bit, 24 kHz, mono) from text.
///
/// # Errors
/// A plain sentence. A cancelled run says "Cancelled.".
pub fn synthesize_wav(
    model_dir: &Path,
    text: &str,
    voice: &str,
    speed: f32,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Vec<u8>, String> {
    Ok(synthesize_wav_timed(model_dir, text, voice, speed, cancel, progress)?.wav)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_input_is_a_sentence_before_any_model_is_loaded() {
        let never = AtomicBool::new(false);
        let dir = Path::new("/definitely/not/here");
        let mut ignore = |_: usize, _: usize| {};
        assert!(synthesize_wav(dir, "  ", "af_heart", 1.0, &never, &mut ignore).is_err());
        let long = "a".repeat(MAX_TEXT_CHARS + 1);
        assert!(synthesize_wav(dir, &long, "af_heart", 1.0, &never, &mut ignore).is_err());
        let err = synthesize_wav(dir, "Hello", "af_heart", 1.0, &never, &mut ignore).unwrap_err();
        assert!(err.contains("voice files"), "{err}");
    }

    #[test]
    fn m90_t3_kokoro_cache_reuses_and_evicts_on_idle_dir_change_and_remove() {
        let mut cache: WarmCache<u32> = WarmCache::new();
        let t0 = Instant::now();
        let dir_a = PathBuf::from("/models/a");
        let dir_b = PathBuf::from("/models/b");
        let ttl = Duration::from_secs(300);

        let val_a = Arc::new(1_u32);
        cache.put(dir_a.clone(), Arc::clone(&val_a), t0);

        // Same-dir hit reuses the Arc and refreshes last_used.
        let t1 = t0 + Duration::from_secs(100);
        let hit = cache.get(&dir_a, t1).expect("same dir hits");
        assert!(Arc::ptr_eq(&hit, &val_a));

        // Not expired before TTL relative to t1.
        let t2 = t1 + Duration::from_secs(250);
        assert_eq!(cache.evict_if_idle(t2, ttl), Some(Duration::from_secs(50)));
        assert!(cache.get(&dir_a, t2).is_some());

        // Different-dir miss, then replacement.
        assert!(cache.get(&dir_b, t2).is_none());
        let val_b = Arc::new(2_u32);
        cache.put(dir_b.clone(), Arc::clone(&val_b), t2);
        assert!(cache.get(&dir_a, t2).is_none());
        assert!(Arc::ptr_eq(&cache.get(&dir_b, t2).unwrap(), &val_b));

        // Idle TTL expiry drops the entry.
        let t3 = t2 + Duration::from_secs(300);
        assert_eq!(cache.evict_if_idle(t3, ttl), None);
        assert!(cache.get(&dir_b, t3).is_none());

        // Explicit evict drops immediately.
        cache.put(dir_a.clone(), val_a, t3);
        assert!(cache.get(&dir_a, t3).is_some());
        cache.evict();
        assert!(cache.get(&dir_a, t3).is_none());
        assert_eq!(cache.evict_if_idle(t3, ttl), None);
    }

    #[test]
    fn m107_s12_kokoro_idle_ttl_is_zero_on_low_memory_machines() {
        assert_eq!(idle_ttl(true), Duration::ZERO);
        assert_eq!(idle_ttl(false), Duration::from_secs(300));

        // With the low-memory TTL even a just-used entry evicts at once.
        let mut cache: WarmCache<u32> = WarmCache::new();
        let now = Instant::now();
        cache.put(PathBuf::from("/models/a"), Arc::new(1_u32), now);
        assert_eq!(cache.evict_if_idle(now, idle_ttl(true)), None);
        assert!(cache.get(Path::new("/models/a"), now).is_none());

        // And with the normal TTL the same entry stays warm.
        cache.put(PathBuf::from("/models/a"), Arc::new(1_u32), now);
        assert!(cache.evict_if_idle(now, idle_ttl(false)).is_some());
    }

    #[test]
    fn m107_s12_empty_kokoro_cache_skips_ttl_lookup() {
        let mut cache: WarmCache<u32> = WarmCache::new();
        let now = Instant::now();
        let mut calls = 0_usize;
        assert_eq!(
            cache.evict_if_idle_with(now, || {
                calls += 1;
                IDLE_TTL
            }),
            None
        );
        assert_eq!(calls, 0, "empty cache must not invoke TTL/memory lookup");

        cache.put(PathBuf::from("/models/a"), Arc::new(1_u32), now);
        assert_eq!(
            cache.evict_if_idle_with(now, || {
                calls += 1;
                IDLE_TTL
            }),
            Some(IDLE_TTL)
        );
        assert_eq!(calls, 1, "non-empty cache must invoke TTL lookup");
    }
}
