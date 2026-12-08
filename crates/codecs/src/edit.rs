//! Pure destructive audio editing on decoded PCM buffers and encoded audio bytes.

use craft_audio::{AudioBuffer, EncodeFormat};

use crate::Encoded;
use crate::audio::{
    CodecError, MAX_CHANNELS, MAX_DECODE_SECS, MAX_SAMPLE_RATE, Pcm, decode_pcm, encode_file,
};

const MAX_EDIT_OPS: usize = 64;
const MAX_SILENCE_MS: u64 = 5 * 60 * 1000;
const MAX_GAIN: f32 = 4.0;
const EDIT_AAC_BITRATE_BPS: u32 = 160_000;

/// One destructive audio edit operation.
#[derive(Debug, Clone, PartialEq)]
pub enum AudioEditOp {
    /// Keep only `[start_ms, end_ms)` and drop everything outside.
    KeepRange { start_ms: u64, end_ms: u64 },
    /// Delete `[start_ms, end_ms)` and splice the remainder together.
    CutRange { start_ms: u64, end_ms: u64 },
    /// Insert `duration_ms` of silence at `at_ms`.
    InsertSilence { at_ms: u64, duration_ms: u64 },
    /// Linearly ramp gain from `0.0` to `1.0` over `[start_ms, end_ms)`.
    FadeIn { start_ms: u64, end_ms: u64 },
    /// Linearly ramp gain from `1.0` to `0.0` over `[start_ms, end_ms)`.
    FadeOut { start_ms: u64, end_ms: u64 },
    /// Multiply amplitude by linear `gain` (`0.0..=4.0`), either across the
    /// whole clip (`start_ms` and `end_ms` both `None`) or over `[start_ms, end_ms)`.
    Volume {
        start_ms: Option<u64>,
        end_ms: Option<u64>,
        gain: f32,
    },
}

/// Apply `ops` sequentially to `pcm`, returning the edited [`Pcm`].
pub fn apply_audio_edits(pcm: &Pcm, ops: &[AudioEditOp]) -> Result<Pcm, CodecError> {
    validate_pcm(pcm)?;
    if ops.is_empty() {
        return Err(CodecError::Unsupported("no edit operations".to_owned()));
    }
    if ops.len() > MAX_EDIT_OPS {
        return Err(CodecError::Unsupported(format!(
            "too many edit operations ({}, maximum {MAX_EDIT_OPS})",
            ops.len()
        )));
    }

    let channels = usize::from(pcm.channels);
    let max_frames = max_frames_for_rate(pcm.sample_rate)?;
    let input_frames = pcm.samples.len() / channels;
    if input_frames > max_frames {
        return Err(CodecError::Unsupported(format!(
            "audio exceeds maximum of {MAX_DECODE_SECS} seconds"
        )));
    }

    let mut samples = pcm.samples.clone();
    for op in ops {
        apply_one_op(&mut samples, pcm.sample_rate, channels, max_frames, op)?;
    }

    let out_frames = samples.len() / channels;
    if out_frames == 0 {
        return Err(CodecError::Empty("edited audio has no samples"));
    }
    if out_frames > max_frames {
        return Err(CodecError::Unsupported(format!(
            "edited audio exceeds maximum of {MAX_DECODE_SECS} seconds"
        )));
    }

    Ok(Pcm {
        sample_rate: pcm.sample_rate,
        channels: pcm.channels,
        samples,
    })
}

/// Decode `bytes`, apply `ops`, and re-encode the edited audio as AAC in M4A.
pub fn edit_audio_bytes(
    bytes: &[u8],
    ext_hint: Option<&str>,
    ops: &[AudioEditOp],
) -> Result<Encoded, CodecError> {
    let pcm = decode_pcm(bytes, ext_hint)?;
    let edited = apply_audio_edits(&pcm, ops)?;
    let buf = pcm_to_buffer(&edited);
    encode_file(
        &buf,
        EncodeFormat::Aac,
        edited.sample_rate,
        EDIT_AAC_BITRATE_BPS,
        8,
    )
}

/// Encode `pcm` into an in-memory 16-bit little-endian RIFF/WAVE buffer.
pub fn encode_pcm_wav(pcm: &Pcm) -> Result<Vec<u8>, CodecError> {
    validate_pcm(pcm)?;
    let sample_count = pcm.samples.len();
    let data_bytes = sample_count
        .checked_mul(2)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| CodecError::Unsupported("WAV output exceeds 4 GiB".to_owned()))?;
    let riff_len = 36_u32
        .checked_add(data_bytes)
        .ok_or_else(|| CodecError::Unsupported("WAV output exceeds 4 GiB".to_owned()))?;
    let byte_rate = pcm
        .sample_rate
        .checked_mul(u32::from(pcm.channels))
        .and_then(|v| v.checked_mul(2))
        .ok_or_else(|| CodecError::Unsupported("WAV byte rate overflow".to_owned()))?;
    let block_align = u16::try_from(u32::from(pcm.channels).saturating_mul(2))
        .map_err(|_| CodecError::Unsupported("WAV block align overflow".to_owned()))?;

    let mut out = Vec::with_capacity(44_usize.saturating_add(data_bytes as usize));
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVE");

    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&pcm.channels.to_le_bytes());
    out.extend_from_slice(&pcm.sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());

    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &sample in &pcm.samples {
        let clamped = if sample.is_finite() {
            sample.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let pcm16 = (clamped * 32767.0).round() as i16;
        out.extend_from_slice(&pcm16.to_le_bytes());
    }
    Ok(out)
}

fn validate_pcm(pcm: &Pcm) -> Result<(), CodecError> {
    if !(1..=MAX_SAMPLE_RATE).contains(&pcm.sample_rate) {
        return Err(CodecError::Unsupported(format!(
            "sample rate {} Hz",
            pcm.sample_rate
        )));
    }
    let max_ch = u16::try_from(MAX_CHANNELS).unwrap_or(8);
    if pcm.channels == 0 || pcm.channels > max_ch {
        return Err(CodecError::Unsupported(format!(
            "{} channels",
            pcm.channels
        )));
    }
    if pcm.samples.is_empty() {
        return Err(CodecError::Empty("no samples"));
    }
    if !pcm.samples.len().is_multiple_of(usize::from(pcm.channels)) {
        return Err(CodecError::Unsupported(
            "samples are not aligned to channel count".to_owned(),
        ));
    }
    Ok(())
}

fn max_frames_for_rate(sample_rate: u32) -> Result<usize, CodecError> {
    let total = u128::from(MAX_DECODE_SECS)
        .checked_mul(u128::from(sample_rate))
        .ok_or_else(|| CodecError::Unsupported("frame limit overflow".to_owned()))?;
    usize::try_from(total).map_err(|_| CodecError::Unsupported("frame limit overflow".to_owned()))
}

fn ms_to_frame(ms: u64, sample_rate: u32) -> Result<usize, CodecError> {
    let frames = u128::from(ms)
        .checked_mul(u128::from(sample_rate))
        .map(|v| v / 1000)
        .ok_or_else(|| CodecError::Unsupported("timestamp overflow".to_owned()))?;
    usize::try_from(frames).map_err(|_| CodecError::Unsupported("timestamp overflow".to_owned()))
}

fn frame_range(
    start_ms: u64,
    end_ms: u64,
    sample_rate: u32,
    total_frames: usize,
) -> Result<(usize, usize), CodecError> {
    if start_ms >= end_ms {
        return Err(CodecError::Unsupported(format!(
            "invalid range {start_ms}..{end_ms} ms"
        )));
    }
    let start = ms_to_frame(start_ms, sample_rate)?;
    let end = ms_to_frame(end_ms, sample_rate)?;
    if end > total_frames {
        return Err(CodecError::Unsupported(format!(
            "range {start_ms}..{end_ms} ms exceeds audio length"
        )));
    }
    if start >= end {
        return Err(CodecError::Empty("edit range contains no frames"));
    }
    Ok((start, end))
}

fn apply_one_op(
    samples: &mut Vec<f32>,
    sample_rate: u32,
    channels: usize,
    max_frames: usize,
    op: &AudioEditOp,
) -> Result<(), CodecError> {
    let total_frames = samples.len() / channels;
    match *op {
        AudioEditOp::KeepRange { start_ms, end_ms } => {
            let (start, end) = frame_range(start_ms, end_ms, sample_rate, total_frames)?;
            *samples = samples[start * channels..end * channels].to_vec();
        }
        AudioEditOp::CutRange { start_ms, end_ms } => {
            let (start, end) = frame_range(start_ms, end_ms, sample_rate, total_frames)?;
            if end - start >= total_frames {
                return Err(CodecError::Empty("cut removes entire audio"));
            }
            samples.drain(start * channels..end * channels);
        }
        AudioEditOp::InsertSilence { at_ms, duration_ms } => {
            apply_insert_silence(
                samples,
                sample_rate,
                channels,
                max_frames,
                at_ms,
                duration_ms,
            )?;
        }
        AudioEditOp::FadeIn { start_ms, end_ms } => {
            let (start, end) = frame_range(start_ms, end_ms, sample_rate, total_frames)?;
            apply_fade(samples, channels, start, end, true);
        }
        AudioEditOp::FadeOut { start_ms, end_ms } => {
            let (start, end) = frame_range(start_ms, end_ms, sample_rate, total_frames)?;
            apply_fade(samples, channels, start, end, false);
        }
        AudioEditOp::Volume {
            start_ms,
            end_ms,
            gain,
        } => {
            if !gain.is_finite() || !(0.0..=MAX_GAIN).contains(&gain) {
                return Err(CodecError::Unsupported(format!(
                    "gain {gain} outside 0.0..={MAX_GAIN}"
                )));
            }
            let (start, end) = match (start_ms, end_ms) {
                (None, None) => (0, total_frames),
                (Some(s), Some(e)) => frame_range(s, e, sample_rate, total_frames)?,
                _ => {
                    return Err(CodecError::Unsupported(
                        "volume range requires both start_ms and end_ms".to_owned(),
                    ));
                }
            };
            for sample in &mut samples[start * channels..end * channels] {
                let s = if sample.is_finite() { *sample } else { 0.0 };
                *sample = (s * gain).clamp(-1.0, 1.0);
            }
        }
    }
    Ok(())
}

fn apply_insert_silence(
    samples: &mut Vec<f32>,
    sample_rate: u32,
    channels: usize,
    max_frames: usize,
    at_ms: u64,
    duration_ms: u64,
) -> Result<(), CodecError> {
    if duration_ms == 0 || duration_ms > MAX_SILENCE_MS {
        return Err(CodecError::Unsupported(format!(
            "silence duration {duration_ms} ms outside 1..={MAX_SILENCE_MS}"
        )));
    }
    let total_frames = samples.len() / channels;
    let at = ms_to_frame(at_ms, sample_rate)?;
    if at > total_frames {
        return Err(CodecError::Unsupported(format!(
            "insert_silence at {at_ms} ms exceeds audio length"
        )));
    }
    let dur = ms_to_frame(duration_ms, sample_rate)?;
    if dur == 0 {
        return Err(CodecError::Empty("silence duration contains no frames"));
    }
    let next_frames = total_frames
        .checked_add(dur)
        .ok_or_else(|| CodecError::Unsupported("audio frame count overflow".to_owned()))?;
    if next_frames > max_frames {
        return Err(CodecError::Unsupported(format!(
            "audio would exceed maximum of {MAX_DECODE_SECS} seconds"
        )));
    }
    check_sample_buffer_bytes(next_frames, channels, isize::MAX as usize)?;
    let silence_samples = dur
        .checked_mul(channels)
        .ok_or_else(|| CodecError::Unsupported("silence sample count overflow".to_owned()))?;
    samples.try_reserve(silence_samples).map_err(|_| {
        CodecError::Unsupported("audio exceeds available buffer capacity".to_owned())
    })?;
    let at_idx = at * channels;
    samples.splice(
        at_idx..at_idx,
        std::iter::repeat_n(0.0_f32, silence_samples),
    );
    Ok(())
}

pub(crate) fn check_sample_buffer_bytes(
    frames: usize,
    channels: usize,
    max_bytes: usize,
) -> Result<usize, CodecError> {
    let total_samples = frames
        .checked_mul(channels)
        .ok_or_else(|| CodecError::Unsupported("audio sample count overflow".to_owned()))?;
    let total_bytes = total_samples
        .checked_mul(std::mem::size_of::<f32>())
        .ok_or_else(|| CodecError::Unsupported("audio buffer size overflow".to_owned()))?;
    if total_bytes > max_bytes {
        return Err(CodecError::Unsupported(
            "audio exceeds maximum buffer size".to_owned(),
        ));
    }
    Ok(total_samples)
}

fn apply_fade(samples: &mut [f32], channels: usize, start: usize, end: usize, fade_in: bool) {
    let len = end.saturating_sub(start);
    let denom = len.saturating_sub(1);
    for offset in 0..len {
        let t = if denom == 0 {
            0.0
        } else {
            offset as f32 / denom as f32
        };
        let gain = if fade_in { t } else { 1.0 - t };
        let base = (start + offset) * channels;
        for sample in &mut samples[base..base + channels] {
            let s = if sample.is_finite() { *sample } else { 0.0 };
            *sample = (s * gain).clamp(-1.0, 1.0);
        }
    }
}

fn pcm_to_buffer(pcm: &Pcm) -> AudioBuffer {
    let channels_count = usize::from(pcm.channels);
    let frames = pcm.samples.len() / channels_count;
    let mut channels = vec![Vec::with_capacity(frames); channels_count];
    for frame in pcm.samples.chunks_exact(channels_count) {
        for (ch, &sample) in channels.iter_mut().zip(frame) {
            let clean = if sample.is_finite() {
                sample.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            ch.push(clean);
        }
    }
    AudioBuffer {
        sample_rate: pcm.sample_rate,
        channels,
    }
}
