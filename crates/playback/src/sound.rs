//! Desktop sounds: decode to PCM through `coursecraft-codecs`, cache it per
//! file, and play it through rodio from any sample offset.
//!
//! A sound is decoded once, on its own thread, into interleaved `f32` PCM.
//! Playing, seeking and resuming then only build a rodio source that reads
//! that shared PCM from a frame offset: nothing is decoded again and nothing
//! is copied.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use coursecraft_codecs::Pcm;

/// Decoded PCM shared by every object that plays the same file.
pub(crate) type SoundPcm = Arc<Pcm>;

/// Most decoded sounds kept in the cache.
const CACHE_ENTRIES: usize = 8;
/// Most samples kept in the cache in total (256 MiB of `f32`). The sound
/// added last is always kept, whatever its size.
const CACHE_SAMPLES: usize = 64 * 1024 * 1024;
/// Bytes hashed from each end of a file to tell two files with the same
/// name apart without reading the whole file on the UI thread.
const KEY_SAMPLE_BYTES: usize = 64 * 1024;

/// Most samples (all channels counted) one sound may decode to: the whole
/// cache budget. A longer sound is refused before it is decoded, so a long or
/// hostile file cannot exhaust memory; the sound then reports ended.
pub(crate) const MAX_SOUND_SAMPLES: u64 = CACHE_SAMPLES as u64;

/// The lower-case extension of `src`, the decoder's format hint.
pub(crate) fn ext_hint(src: &str) -> Option<String> {
    std::path::Path::new(src)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
}

/// Decodes a sound file to PCM. `None` (with a warning) when the file cannot
/// be decoded, holds no samples or is over [`MAX_SOUND_SAMPLES`].
pub(crate) fn decode_sound(src: &str, bytes: &[u8]) -> Option<SoundPcm> {
    decode_sound_limited(src, bytes, MAX_SOUND_SAMPLES)
}

/// [`decode_sound`] with another sample budget. The header's rate, channels
/// and length are checked against it before anything is decoded.
pub(crate) fn decode_sound_limited(src: &str, bytes: &[u8], max_samples: u64) -> Option<SoundPcm> {
    let ext = ext_hint(src);
    match coursecraft_codecs::decode_pcm_limited(bytes, ext.as_deref(), max_samples) {
        Ok(mut pcm) if pcm.sample_rate > 0 && pcm.channels > 0 && !pcm.samples.is_empty() => {
            // Sound that starts late in its file (an MP4 empty edit, a first
            // Matroska timestamp past the codec delay) keeps its silence at
            // the front, as `VideoFile::decode_audio` presents it, so
            // playback, waveforms and durations agree. The silence stays
            // inside the sample budget; the delay itself is bounded by the
            // video crate.
            prepend_delayed_silence(
                &mut pcm,
                coursecraft_video::audio_start_delay_ms(bytes),
                max_samples,
            );
            Some(Arc::new(pcm))
        }
        Ok(_) => {
            log::warn!("audio {src} decoded to no samples");
            None
        }
        Err(error) => {
            log::warn!("failed to decode audio {src}: {error}");
            None
        }
    }
}

/// Put `delay_ms` of silence at the front of `pcm`, keeping the total sample count within
/// `max_samples`. A zero delay, an empty sound or a full budget changes nothing; hostile
/// delays are clamped by the budget, never trusted.
fn prepend_delayed_silence(pcm: &mut Pcm, delay_ms: u64, max_samples: u64) {
    if delay_ms == 0 || pcm.sample_rate == 0 || pcm.channels == 0 || pcm.samples.is_empty() {
        return;
    }
    let channels = usize::from(pcm.channels);
    let frames = u128::from(delay_ms) * u128::from(pcm.sample_rate) / 1000;
    let room = max_samples.saturating_sub(u64::try_from(pcm.samples.len()).unwrap_or(u64::MAX));
    let silence = frames
        .saturating_mul(u128::try_from(channels).unwrap_or(u128::MAX))
        .min(u128::from(room));
    let Ok(silence) = usize::try_from(silence) else {
        return;
    };
    if silence == 0 {
        return;
    }
    let mut samples = vec![0.0f32; silence];
    samples.extend_from_slice(&pcm.samples);
    pcm.samples = samples;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m109_b5v_prepend_delayed_silence_respects_the_budget() {
        let mut pcm = Pcm {
            sample_rate: 1000,
            channels: 2,
            samples: vec![0.5, -0.5, 0.25, -0.25],
        };
        // 10 ms at 1 kHz stereo is 20 silent samples ahead of the sound.
        prepend_delayed_silence(&mut pcm, 10, 1000);
        assert_eq!(pcm.samples.len(), 24);
        assert!(pcm.samples[..20].iter().all(|s| *s == 0.0));
        assert_eq!(pcm.samples[20..], [0.5, -0.5, 0.25, -0.25]);
        // A hostile delay clamps to the remaining budget.
        prepend_delayed_silence(&mut pcm, u64::MAX, 30);
        assert_eq!(pcm.samples.len(), 30);
        // No delay and an exhausted budget change nothing.
        let before = pcm.samples.clone();
        prepend_delayed_silence(&mut pcm, 0, 1000);
        prepend_delayed_silence(&mut pcm, 10, 30);
        prepend_delayed_silence(&mut pcm, 10, 0);
        assert_eq!(pcm.samples, before);
    }
}

/// Index of the first interleaved sample to play when a sound of `len`
/// samples starts at `ms`. Always on a frame boundary and at most the end of
/// the last whole frame, so a seek past the end plays nothing and ends.
pub(crate) fn pcm_offset_for_ms(sample_rate: u32, channels: u16, len: usize, ms: u64) -> usize {
    let channels = usize::from(channels.max(1));
    let end = len - len % channels;
    let frames = u128::from(ms) * u128::from(sample_rate) / 1000;
    let offset = frames.saturating_mul(channels as u128);
    usize::try_from(offset).unwrap_or(usize::MAX).min(end)
}

/// Fade envelope parameters for a [`PcmSource`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct FadeConfig {
    pub(crate) trim_start_ms: u64,
    pub(crate) trim_end_ms: Option<u64>,
    pub(crate) fade_in_ms: u64,
    pub(crate) fade_out_ms: u64,
}

/// Linear fade-in / fade-out gain multiplier in `0.0..=1.0` at `frame_ms`.
pub(crate) fn fade_gain_at_frame_ms(
    frame_ms: f64,
    trim_start_ms: u64,
    clip_end_ms: Option<u64>,
    fade_in_ms: u64,
    fade_out_ms: u64,
) -> f32 {
    if fade_in_ms == 0 && fade_out_ms == 0 {
        return 1.0;
    }
    let t = (frame_ms - trim_start_ms as f64).max(0.0);
    let Some(end) = clip_end_ms else {
        if fade_in_ms > 0 && t < fade_in_ms as f64 {
            return (t / fade_in_ms as f64).clamp(0.0, 1.0) as f32;
        }
        return 1.0;
    };
    let kept = end.saturating_sub(trim_start_ms);
    if kept == 0 {
        return 0.0;
    }
    let fi = fade_in_ms.min(kept);
    let fo = fade_out_ms.min(kept);
    let (fi_f, fo_f) = if u128::from(fi) + u128::from(fo) > u128::from(kept) {
        let scale = kept as f64 / (fi as f64 + fo as f64);
        (fi as f64 * scale, fo as f64 * scale)
    } else {
        (fi as f64, fo as f64)
    };
    let in_gain = if fi_f > 0.0 && t < fi_f {
        (t / fi_f).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let rem = (kept as f64 - t).max(0.0);
    let out_gain = if fo_f > 0.0 && rem < fo_f {
        (rem / fo_f).clamp(0.0, 1.0)
    } else {
        1.0
    };
    (in_gain.min(out_gain) as f32).clamp(0.0, 1.0)
}

/// A rodio source reading shared PCM from a sample offset.
pub(crate) struct PcmSource {
    pcm: SoundPcm,
    pos: usize,
    fade: FadeConfig,
    clip_end_ms: Option<u64>,
}

impl PcmSource {
    /// A source that starts `ms` into `pcm`.
    #[cfg(test)]
    pub(crate) fn starting_at(pcm: SoundPcm, ms: u64) -> Self {
        Self::starting_at_with_fade(pcm, ms, FadeConfig::default())
    }

    /// A source that starts `ms` into `pcm` with a linear fade envelope.
    pub(crate) fn starting_at_with_fade(pcm: SoundPcm, ms: u64, fade: FadeConfig) -> Self {
        let pos = pcm_offset_for_ms(pcm.sample_rate, pcm.channels, pcm.samples.len(), ms);
        let clip_end_ms = fade.trim_end_ms.or_else(|| crate::pcm_duration_ms(&pcm));
        Self {
            pcm,
            pos,
            fade,
            clip_end_ms,
        }
    }

    /// The interleaved sample index the next call to `next` returns.
    #[cfg(test)]
    pub(crate) fn position(&self) -> usize {
        self.pos
    }
}

impl Iterator for PcmSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.pcm.samples.get(self.pos).copied()?;
        let gain = if self.fade.fade_in_ms > 0 || self.fade.fade_out_ms > 0 {
            let channels = usize::from(self.pcm.channels.max(1));
            let frame_idx = self.pos / channels;
            let frame_ms = frame_idx as f64 * 1000.0 / f64::from(self.pcm.sample_rate.max(1));
            fade_gain_at_frame_ms(
                frame_ms,
                self.fade.trim_start_ms,
                self.clip_end_ms,
                self.fade.fade_in_ms,
                self.fade.fade_out_ms,
            )
        } else {
            1.0
        };
        self.pos += 1;
        let clean = if sample.is_finite() { sample } else { 0.0 };
        Some(clean * gain)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.pcm.samples.len().saturating_sub(self.pos);
        (left, Some(left))
    }
}

impl rodio::Source for PcmSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.pcm.channels.max(1)
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.pcm.sample_rate.max(1)
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// Identifies a sound file: its name, length and a hash of both ends, so a
/// file replaced under the same name is decoded again.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct SoundKey {
    src: String,
    len: usize,
    hash: u64,
}

impl SoundKey {
    pub(crate) fn new(src: &str, bytes: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        let head = bytes.get(..KEY_SAMPLE_BYTES).unwrap_or(bytes);
        let tail = bytes
            .get(bytes.len().saturating_sub(KEY_SAMPLE_BYTES)..)
            .unwrap_or(bytes);
        head.hash(&mut hasher);
        tail.hash(&mut hasher);
        Self {
            src: src.to_owned(),
            len: bytes.len(),
            hash: hasher.finish(),
        }
    }
}

/// Decoded sounds, least recently used first, bounded by count and samples.
#[derive(Default)]
pub(crate) struct SoundCache {
    entries: Vec<(SoundKey, SoundPcm)>,
}

impl SoundCache {
    /// The decoded sound for `key`, marking it most recently used.
    pub(crate) fn get(&mut self, key: &SoundKey) -> Option<SoundPcm> {
        let index = self.entries.iter().position(|(k, _)| k == key)?;
        let entry = self.entries.remove(index);
        let pcm = Arc::clone(&entry.1);
        self.entries.push(entry);
        Some(pcm)
    }

    /// Adds a decoded sound, dropping the least recently used ones over the bounds.
    pub(crate) fn insert(&mut self, key: SoundKey, pcm: SoundPcm) {
        self.entries.retain(|(k, _)| *k != key);
        self.entries.push((key, pcm));
        while self.entries.len() > 1
            && (self.entries.len() > CACHE_ENTRIES || self.total_samples() > CACHE_SAMPLES)
        {
            self.entries.remove(0);
        }
    }

    fn total_samples(&self) -> usize {
        self.entries
            .iter()
            .map(|(_, pcm)| pcm.samples.len())
            .fold(0, usize::saturating_add)
    }

    /// Number of cached sounds.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

/// State of a sound being decoded on its own thread.
#[derive(Clone)]
pub(crate) enum DecodeSlot {
    Busy,
    Done(SoundPcm),
    Failed,
}

/// A decode shared between the decode thread and the backend.
pub(crate) type SharedDecode = Arc<Mutex<DecodeSlot>>;

/// Starts decoding `bytes` on a new thread. A decoder that panics, or a
/// thread that cannot start, reports `Failed` so the sound still ends.
pub(crate) fn spawn_decode(src: &str, bytes: Arc<[u8]>) -> SharedDecode {
    let slot = Arc::new(Mutex::new(DecodeSlot::Busy));
    let out = Arc::clone(&slot);
    let src = src.to_owned();
    let spawned = std::thread::Builder::new()
        .name("coursecraft-sound-decode".to_owned())
        .spawn(move || {
            let decoded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                decode_sound(&src, &bytes)
            }))
            .ok()
            .flatten();
            let result = decoded.map_or(DecodeSlot::Failed, DecodeSlot::Done);
            if let Ok(mut state) = out.lock() {
                *state = result;
            }
        });
    if spawned.is_err()
        && let Ok(mut state) = slot.lock()
    {
        *state = DecodeSlot::Failed;
    }
    slot
}

/// The decode result, or `None` while it is still running. A poisoned lock
/// counts as a failed decode.
pub(crate) fn decode_result(slot: &SharedDecode) -> Option<DecodeSlot> {
    match slot.lock() {
        Ok(state) => match &*state {
            DecodeSlot::Busy => None,
            done => Some(done.clone()),
        },
        Err(_) => Some(DecodeSlot::Failed),
    }
}
