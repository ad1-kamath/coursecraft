//! 16 kHz mono audio preparation for transcription.

use super::{MAX_AUDIO_SECS, SAMPLE_RATE, TranscribeError};

/// Decodes any supported audio or video container to sanitized 16 kHz mono samples.
pub fn decode_to_16k_mono(
    bytes: &[u8],
    ext_hint: Option<&str>,
) -> Result<Vec<f32>, TranscribeError> {
    decode_cancellable(bytes, ext_hint, || false)
}

pub(crate) fn decode_cancellable(
    bytes: &[u8],
    ext_hint: Option<&str>,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<f32>, TranscribeError> {
    coursecraft_codecs::audio::decode_mono_resampled_cancellable(
        bytes,
        ext_hint,
        SAMPLE_RATE,
        MAX_AUDIO_SECS,
        cancelled,
    )
    .map_err(|e| match e {
        coursecraft_codecs::CodecError::Cancelled => TranscribeError::Cancelled,
        _ => TranscribeError::Audio(e.to_string()),
    })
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
