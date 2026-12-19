//! 16 kHz mono audio preparation for transcription.

use super::{MAX_AUDIO_SECS, SAMPLE_RATE, TranscribeError};

/// Decodes any supported audio or video container to sanitized 16 kHz mono samples.
pub fn decode_to_16k_mono(
    bytes: &[u8],
    ext_hint: Option<&str>,
) -> Result<Vec<f32>, TranscribeError> {
    let samples =
        coursecraft_codecs::decode_mono_resampled(bytes, ext_hint, SAMPLE_RATE, MAX_AUDIO_SECS)
            .map_err(|e| TranscribeError::Audio(e.to_string()))?;
    Ok(sanitize_samples(&samples))
}

/// Replaces non-finite samples with 0 and clamps the rest to -1..=1.
#[must_use]
pub fn sanitize_samples(samples: &[f32]) -> Vec<f32> {
    samples
        .iter()
        .map(|&s| {
            if s.is_finite() {
                s.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        })
        .collect()
}

/// Root-mean-square level; non-finite samples count as silence.
#[must_use]
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples
        .iter()
        .map(|&s| {
            let v = if s.is_finite() { f64::from(s) } else { 0.0 };
            v * v
        })
        .sum();
    (sum / samples.len() as f64).sqrt() as f32
}

/// Whether the audio is effectively silent (RMS below 1e-5).
#[must_use]
pub fn is_silence(samples: &[f32]) -> bool {
    rms(samples) < 1e-5
}
