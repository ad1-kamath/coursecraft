//! Audio: decode any supported file to PCM, and re-encode it for publish (downmix, resample,
//! AAC in M4A, MP3 or Ogg Opus).

use craft_audio::opus::encoder::Encoder as OpusEncoder;
use craft_audio::{
    AudioBuffer, AudioInfo, CodecId, Container, DecodeOptions, EncodeFormat, EncodeOptions,
};
use craft_media::ogg::{PageWriter, opus_tags};

use crate::Encoded;
use crate::settings::{AudioCodec, AudioSettings, Channels};
use crate::start_delay::{prepend_silence, start_delay_ms};

/// The longest audio [`decode_pcm`] decodes, in seconds: anything longer is refused.
pub const MAX_DECODE_SECS: u64 = 60 * 60;
/// The highest sample rate and channel count the decode limit is computed for, so a hostile
/// header cannot raise it.
const LIMIT_RATE: u64 = 192_000;
const LIMIT_CHANNELS: u64 = 8;
/// The highest sample rate a decoded buffer may have; anything above is refused as hostile.
pub const MAX_SAMPLE_RATE: u32 = 384_000;
/// The most channels a decoded buffer may have.
pub const MAX_CHANNELS: usize = 8;
/// Ogg serial number of the streams written here (any value is valid for a single stream).
const OGG_SERIAL: u32 = 0x4343_4F50;
/// Opus works at 48 kHz.
const OPUS_RATE: u32 = 48_000;

/// Why audio could not be decoded or encoded.
#[derive(Debug, thiserror::Error)]
pub enum CodecError {
    /// The codec library refused the input or the settings.
    #[error(transparent)]
    Audio(#[from] craft_audio::AudioError),
    /// The Opus encoder refused the input or the settings.
    #[error("opus encode failed: {0}")]
    Opus(String),
    /// The input decoded to nothing usable.
    #[error("no audio: {0}")]
    Empty(&'static str),
    /// Audio preparation was cancelled.
    #[error("audio preparation cancelled")]
    Cancelled,
    /// A sample rate, channel count or rate conversion outside the limits.
    #[error("unsupported audio: {0}")]
    Unsupported(String),
}

/// Decoded audio.
#[derive(Debug, Clone, PartialEq)]
pub struct Pcm {
    /// Sample rate in Hz (never 0).
    pub sample_rate: u32,
    /// Channel count (never 0).
    pub channels: u16,
    /// Interleaved samples, frame-major (`L0 R0 L1 R1 …`).
    pub samples: Vec<f32>,
}

/// Decodes `bytes` (any format craft-audio reads; `ext_hint` is the file extension, if known)
/// to interleaved PCM. Audio longer than [`MAX_DECODE_SECS`] is refused. A sound that starts
/// late in its file keeps the silence before it, so sample 0 is file time 0.
pub fn decode_pcm(bytes: &[u8], ext_hint: Option<&str>) -> Result<Pcm, CodecError> {
    decode_pcm_limited(bytes, ext_hint, u64::MAX)
}

/// [`decode_pcm`] that also refuses audio of more than `max_samples` samples (all channels
/// counted). A file whose header declares more is refused before anything is decoded; a file
/// that does not declare its length is refused as soon as it decodes past the limit.
pub fn decode_pcm_limited(
    bytes: &[u8],
    ext_hint: Option<&str>,
    max_samples: u64,
) -> Result<Pcm, CodecError> {
    let (_, buf) = decode_buffer_limited(bytes, ext_hint, max_samples)?;
    Ok(Pcm {
        sample_rate: buf.sample_rate,
        channels: buf.num_channels(),
        samples: buf.interleaved(),
    })
}

/// The length of the audio in milliseconds as its headers declare it, without decoding it.
/// Silence before a sound that starts late in its file counts, as it does when decoding.
/// `Ok(None)` when the container does not say (an MP3 without a Xing frame, for example).
pub fn header_duration_ms(bytes: &[u8], ext_hint: Option<&str>) -> Result<Option<u64>, CodecError> {
    let decoder = craft_audio::Decoder::from_bytes(bytes, ext_hint, &DecodeOptions::default())?;
    if !decoder.length_known() {
        return Ok(None);
    }
    let info = decoder.info();
    if info.sample_rate == 0 {
        return Ok(None);
    }
    let ms = u128::from(info.frames) * 1000 / u128::from(info.sample_rate);
    let ms = ms.saturating_add(u128::from(start_delay_ms(bytes)));
    Ok(u64::try_from(ms).ok())
}

fn decode_buffer(
    bytes: &[u8],
    ext_hint: Option<&str>,
) -> Result<(AudioInfo, AudioBuffer), CodecError> {
    decode_buffer_limited(bytes, ext_hint, u64::MAX)
}

fn decode_buffer_limited(
    bytes: &[u8],
    ext_hint: Option<&str>,
    max_samples: u64,
) -> Result<(AudioInfo, AudioBuffer), CodecError> {
    let info = craft_audio::Decoder::from_bytes(bytes, ext_hint, &DecodeOptions::default())?
        .info()
        .clone();
    let rate = u64::from(info.sample_rate).clamp(1, LIMIT_RATE);
    let channels = u64::from(info.channels).clamp(1, LIMIT_CHANNELS);
    let limit = MAX_DECODE_SECS
        .saturating_mul(rate)
        .saturating_mul(channels)
        .min(max_samples);
    let (info, mut buf) = craft_audio::decode_with(
        bytes,
        ext_hint,
        &DecodeOptions::default().with_max_samples(limit),
    )?;
    check_shape(&buf)?;
    prepend_silence(&mut buf, start_delay_ms(bytes), limit);
    Ok((info, buf))
}

/// Refuses a buffer whose sample rate or channel count no real sound has.
fn check_shape(buf: &AudioBuffer) -> Result<(), CodecError> {
    if !(1..=MAX_SAMPLE_RATE).contains(&buf.sample_rate) {
        return Err(CodecError::Unsupported(format!(
            "sample rate {} Hz",
            buf.sample_rate
        )));
    }
    if buf.channels.is_empty() || buf.channels.len() > MAX_CHANNELS {
        return Err(CodecError::Unsupported(format!(
            "{} channels",
            buf.channels.len()
        )));
    }
    if buf.frames() == 0 {
        return Err(CodecError::Empty("no samples"));
    }
    Ok(())
}

/// The longest audio [`decode_mono_resampled`] decodes, in seconds (two hours).
pub const MAX_MONO_RESAMPLE_SECS: u64 = 2 * 3600;

/// Decodes `bytes` (any audio or video container the codec library reads) to mono `f32`
/// samples at `target_rate` Hz. `max_secs` is clamped to two hours; a longer input is
/// refused by [`CodecError::Unsupported`] before it is decoded when its header declares
/// its length, and as soon as it decodes past the limit when it does not. The output is
/// capped at `max_secs` seconds of `target_rate` samples and 128 Mi samples
/// (512 MiB of PCM). Non-finite samples become 0 and every sample is clamped to -1..=1.
pub fn decode_mono_resampled(
    bytes: &[u8],
    ext_hint: Option<&str>,
    target_rate: u32,
    max_secs: u64,
) -> Result<Vec<f32>, CodecError> {
    decode_mono_resampled_cancellable(bytes, ext_hint, target_rate, max_secs, || false)
}

/// The same streaming decoder with cancellation between decoded blocks and
/// resampling batches. The output budget is independent of the source format.
pub fn decode_mono_resampled_cancellable(
    bytes: &[u8],
    ext_hint: Option<&str>,
    target_rate: u32,
    max_secs: u64,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<f32>, CodecError> {
    // At 16 kHz this permits two hours (about 440 MiB), including on wasm.
    decode_mono_with_budget(
        bytes,
        ext_hint,
        target_rate,
        max_secs,
        128 * 1024 * 1024,
        cancelled,
    )
}

fn decode_mono_with_budget(
    bytes: &[u8],
    ext_hint: Option<&str>,
    target_rate: u32,
    max_secs: u64,
    sample_budget: u64,
    cancelled: impl Fn() -> bool,
) -> Result<Vec<f32>, CodecError> {
    if cancelled() {
        return Err(CodecError::Cancelled);
    }
    if !(1..=MAX_SAMPLE_RATE).contains(&target_rate) {
        return Err(CodecError::Unsupported(format!(
            "target sample rate {target_rate} Hz"
        )));
    }
    let mut decoder = craft_audio::Decoder::from_bytes(bytes, ext_hint, &DecodeOptions::default())?;
    let info = decoder.info().clone();
    let rate = info.sample_rate;
    if !(1..=MAX_SAMPLE_RATE).contains(&rate)
        || info.channels == 0
        || usize::from(info.channels) > MAX_CHANNELS
    {
        return Err(CodecError::Unsupported("invalid audio shape".to_owned()));
    }
    let secs = max_secs.min(MAX_MONO_RESAMPLE_SECS);
    let cap = (secs * u64::from(target_rate)).min(sample_budget);
    let max_frames = (secs * u64::from(rate)).min(cap * u64::from(rate) / u64::from(target_rate));
    let too_long = || CodecError::Unsupported("audio exceeds the preparation budget".to_owned());
    if max_frames == 0 || (decoder.length_known() && info.frames > max_frames) {
        return Err(too_long());
    }
    // Limit per-batch expansion as well as the size of the final output.
    if u64::from(target_rate) > u64::from(rate) * 256 {
        return Err(CodecError::Unsupported(
            "sample rate conversion is too large".to_owned(),
        ));
    }
    let mut stages = Vec::new();
    let mut from = rate;
    while from != target_rate {
        let next = if u64::from(from) > u64::from(target_rate) * MAX_RATE_RATIO {
            from / 2
        } else if u64::from(target_rate) > u64::from(from) * MAX_RATE_RATIO {
            from * 2
        } else {
            target_rate
        };
        stages.push(StreamingFilter::new(from, next)?);
        from = next;
    }
    let mut frames = 0u64;
    let mut out = Vec::new();
    // A sound that starts late keeps its silence, so times match the file's.
    let silence = start_delay_ms(bytes).saturating_mul(u64::from(target_rate)) / 1000;
    if silence >= cap {
        return Err(too_long());
    }
    append_mono(
        &mut out,
        vec![0.0; usize::try_from(silence).unwrap_or(0)],
        cap,
    )?;
    loop {
        if cancelled() {
            return Err(CodecError::Cancelled);
        }
        let Some(block) = decoder.next_block()? else {
            break;
        };
        if block.frames() == 0 {
            continue;
        }
        check_shape(&block)?;
        if block.sample_rate != rate {
            return Err(CodecError::Unsupported(
                "sample rate changed while decoding".to_owned(),
            ));
        }
        frames = frames
            .checked_add(block.frames() as u64)
            .filter(|n| *n <= max_frames)
            .ok_or_else(too_long)?;
        for start in (0..block.frames()).step_by(4096) {
            if cancelled() {
                return Err(CodecError::Cancelled);
            }
            let end = start.saturating_add(4096).min(block.frames());
            let mut mono: Vec<f32> = (start..end)
                .map(|i| {
                    block
                        .channels
                        .iter()
                        .map(|c| c.get(i).copied().unwrap_or(0.0))
                        .sum::<f32>()
                        / block.channels.len() as f32
                })
                .collect();
            for stage in &mut stages {
                mono = stage.push(&mono, false, &cancelled)?;
            }
            append_mono(&mut out, mono, cap)?;
        }
    }
    let mut tail = Vec::new();
    for stage in &mut stages {
        tail = stage.push(&tail, true, &cancelled)?;
    }
    // Stepwise rounding can add one final sample beyond the duration cap.
    tail.truncate(usize::try_from(cap.saturating_sub(out.len() as u64)).unwrap_or(0));
    append_mono(&mut out, tail, cap)?;
    if cancelled() {
        return Err(CodecError::Cancelled);
    }
    if frames == 0 || out.is_empty() {
        return Err(CodecError::Empty("no samples"));
    }
    Ok(out)
}

fn append_mono(out: &mut Vec<f32>, samples: Vec<f32>, cap: u64) -> Result<(), CodecError> {
    if (out.len() as u64).saturating_add(samples.len() as u64) > cap {
        return Err(CodecError::Unsupported(
            "audio exceeds the preparation budget".to_owned(),
        ));
    }
    let needed = out.len().saturating_add(samples.len());
    if needed > out.capacity() {
        let capacity = (out.capacity().saturating_mul(2).max(needed) as u64).min(cap);
        out.try_reserve_exact((capacity as usize).saturating_sub(out.len()))
            .map_err(|_| CodecError::Unsupported("not enough memory for audio".to_owned()))?;
    }
    out.extend(samples.into_iter().map(sanitize_sample));
    Ok(())
}

fn sanitize_sample(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Re-encodes a sound for publish. `None` means "ship the original": the settings keep it as it
/// is, it cannot be decoded or encoded, or the result is not smaller.
pub fn reencode_audio(bytes: &[u8], ext_hint: Option<&str>, s: &AudioSettings) -> Option<Encoded> {
    let changes_signal = s.channels != Channels::Keep || s.sample_rate.is_some();
    if s.codec == AudioCodec::Original && !changes_signal {
        return None;
    }
    let (info, buf) = decode_buffer(bytes, ext_hint).ok()?;
    let codec = match s.codec {
        AudioCodec::Original => same_codec(&info)?,
        c => c,
    };
    let buf = match s.channels {
        Channels::Keep => buf,
        Channels::Mono => downmix(&buf),
        Channels::MonoWhenVoice if channels_identical(&buf) => downmix(&buf),
        Channels::MonoWhenVoice => buf,
    };
    let encoded = encode(&buf, codec, s).ok()?;
    (encoded.bytes.len() < bytes.len()).then_some(encoded)
}

/// The channel layout `s` asks for, applied to a decoded buffer.
fn shape_channels(buf: AudioBuffer, s: &AudioSettings) -> AudioBuffer {
    match s.channels {
        Channels::Keep => buf,
        Channels::Mono => downmix(&buf),
        Channels::MonoWhenVoice if channels_identical(&buf) => downmix(&buf),
        Channels::MonoWhenVoice => buf,
    }
}

/// Join kept ranges of planar channels, with a ramp of about 5 ms on
/// each side of every join so the splice does not click. `segments` are
/// the output frame ranges that were joined.
fn ramp_joins(channels: &mut [Vec<f32>], segments: &[(usize, usize)], rate: u32) {
    let ramp = ((u64::from(rate) * 5) / 1000).max(1) as usize;
    for pair in segments.windows(2) {
        let Some(&(prev_from, join)) = pair.first() else {
            continue;
        };
        let Some(&(next_from, next_to)) = pair.get(1) else {
            continue;
        };
        for channel in channels.iter_mut() {
            for pos in join.saturating_sub(ramp).max(prev_from)..join {
                let gain = (((join - pos) as f64) / ramp as f64).clamp(0.0, 1.0) as f32;
                if let Some(s) = channel.get_mut(pos) {
                    *s *= gain;
                }
            }
            let head_end = next_from.saturating_add(ramp).min(next_to);
            for pos in next_from..head_end {
                let gain = (((pos - next_from) as f64) / ramp as f64).clamp(0.0, 1.0) as f32;
                if let Some(s) = channel.get_mut(pos) {
                    *s *= gain;
                }
            }
        }
    }
}

/// Resolve caller-supplied kept parts against an audio stream of
/// `total_frames` frames at `rate` Hz: clamp ends that reach or pass
/// the stream end to `None`, drop empty or out-of-range parts, sort and
/// merge touching or overlapping parts.
fn merge_audio_parts(
    raw: &[(u64, Option<u64>)],
    total_frames: u64,
    rate: u64,
) -> Vec<(u64, Option<u64>)> {
    if total_frames == 0 {
        return Vec::new();
    }
    if raw.is_empty() {
        return vec![(0, None)];
    }
    let frame_of = |ms: u64| -> u128 { u128::from(ms) * u128::from(rate) / 1000 };
    let limit = u128::from(total_frames);
    let mut parts: Vec<(u64, Option<u64>)> = raw
        .iter()
        .filter_map(|&(start_ms, end_ms)| {
            if frame_of(start_ms) >= limit {
                return None;
            }
            let end = match end_ms {
                Some(end_ms) if end_ms <= start_ms => return None,
                Some(end_ms) if frame_of(end_ms) >= limit => None,
                Some(end_ms) => Some(end_ms),
                None => None,
            };
            Some((start_ms, end))
        })
        .collect();
    parts.sort_unstable_by_key(|&(start_ms, _)| start_ms);
    let mut merged: Vec<(u64, Option<u64>)> = Vec::with_capacity(parts.len());
    for (start_ms, end_ms) in parts {
        match merged.last_mut() {
            Some(last) if last.1.is_none_or(|prev_end| start_ms <= prev_end) => {
                last.1 = match (last.1, end_ms) {
                    (None, _) | (_, None) => None,
                    (Some(a), Some(b)) => Some(a.max(b)),
                };
            }
            _ => merged.push((start_ms, end_ms)),
        }
    }
    merged
}

/// Cut planar `buf` to `kept_parts` (half-open file-time ranges
/// `[start_ms, end_ms)`), computing each part's output sample count
/// from cumulative clip time so total drift stays under one sample over
/// any number of joins, and ramping 5 ms on each side of every join.
pub(crate) fn cut_audio_buffer(
    buf: &AudioBuffer,
    kept_parts: &[(u64, Option<u64>)],
    cancel: &dyn Fn() -> bool,
) -> Result<AudioBuffer, CodecError> {
    let rate = buf.sample_rate.max(1);
    let total_frames = buf.frames() as u64;
    let merged = merge_audio_parts(kept_parts, total_frames, u64::from(rate));
    if merged.is_empty() {
        return Err(CodecError::Empty(
            "the removed parts leave nothing of the clip to keep",
        ));
    }
    let mut channels: Vec<Vec<f32>> = vec![Vec::new(); buf.channels.len()];
    let mut segments: Vec<(usize, usize)> = Vec::new();
    let mut clip_end_ms: u64 = 0;
    let mut out_frames: u64 = 0;
    for (start_ms, end_ms) in merged {
        if cancel() {
            return Err(CodecError::Cancelled);
        }
        let from =
            (u128::from(start_ms) * u128::from(rate) / 1000).min(u128::from(total_frames)) as u64;
        let avail = total_frames.saturating_sub(from);
        let count = match end_ms {
            Some(end_ms) => {
                clip_end_ms = clip_end_ms.saturating_add(end_ms.saturating_sub(start_ms));
                let target = u64::try_from(u128::from(clip_end_ms) * u128::from(rate) / 1000)
                    .unwrap_or(u64::MAX);
                target.saturating_sub(out_frames).min(avail)
            }
            None => avail,
        };
        if count == 0 {
            continue;
        }
        out_frames = out_frames.saturating_add(count);
        let from_usize = from as usize;
        let count_usize = count as usize;
        let to_usize = from_usize.saturating_add(count_usize);
        let out_from = channels.first().map_or(0, Vec::len);
        for (out, source) in channels.iter_mut().zip(buf.channels.iter()) {
            let lo = from_usize.min(source.len());
            let hi = to_usize.min(source.len());
            if lo < hi
                && let Some(chunk) = source.get(lo..hi)
            {
                out.extend_from_slice(chunk);
            }
            // A channel shorter than the others keeps the join aligned
            // with silence rather than shifting later parts.
            while out.len() < out_from.saturating_add(count_usize) {
                out.push(0.0);
            }
        }
        segments.push((out_from, out_from.saturating_add(count_usize)));
    }
    if channels.iter().all(|c| c.is_empty()) {
        return Err(CodecError::Empty(
            "the removed parts leave nothing of the clip to keep",
        ));
    }
    ramp_joins(&mut channels, &segments, rate);
    Ok(AudioBuffer {
        sample_rate: buf.sample_rate,
        channels,
    })
}

/// Re-encode a sound keeping only `kept_parts` (half-open file-time
/// ranges `[start_ms, end_ms)`; `end_ms` may be `None` for the file end).
/// Unlike [`reencode_audio`], the result is returned even when it is not
/// smaller than the input, and a decode or encode failure is an error:
/// a clip with removed parts must never ship as the original file.
/// Target output sample counts come from cumulative clip time, so many
/// joins cannot drift.
pub fn reencode_audio_with_cuts(
    bytes: &[u8],
    ext_hint: Option<&str>,
    s: &AudioSettings,
    kept_parts: &[(u64, Option<u64>)],
    cancel: &dyn Fn() -> bool,
) -> Result<Encoded, CodecError> {
    if cancel() {
        return Err(CodecError::Cancelled);
    }
    let (info, buf) = decode_buffer(bytes, ext_hint)?;
    let buf = cut_audio_buffer(&buf, kept_parts, cancel)?;
    let buf = shape_channels(buf, s);
    if cancel() {
        return Err(CodecError::Cancelled);
    }
    // `Original` keeps the input's own codec when this crate writes it,
    // and otherwise falls back to AAC: something must be encoded.
    let codec = match s.codec {
        AudioCodec::Original => same_codec(&info).unwrap_or(AudioCodec::Aac),
        c => c,
    };
    encode(&buf, codec, s)
}

/// The codec to write when the settings keep the codec but change the signal: the input's own,
/// when it is one written here.
fn same_codec(info: &AudioInfo) -> Option<AudioCodec> {
    match (info.container, info.codec) {
        (Container::Mp4, CodecId::Aac) => Some(AudioCodec::Aac),
        (_, CodecId::Mp3) => Some(AudioCodec::Mp3),
        (Container::Ogg, CodecId::Opus) => Some(AudioCodec::Opus),
        _ => None,
    }
}

fn encode(buf: &AudioBuffer, codec: AudioCodec, s: &AudioSettings) -> Result<Encoded, CodecError> {
    let bps = s.bitrate_kbps.clamp(6, 512).saturating_mul(1000);
    let wanted = s.sample_rate.unwrap_or(buf.sample_rate);
    match codec {
        AudioCodec::Aac | AudioCodec::Original => {
            encode_file(buf, EncodeFormat::Aac, wanted, bps, 8)
        }
        AudioCodec::Mp3 => encode_file(buf, EncodeFormat::Mp3, wanted, bps, 2),
        AudioCodec::Opus => {
            let buf = keep_channels(buf, 2);
            let buf = resample(&buf, OPUS_RATE)?;
            Ok(Encoded {
                bytes: encode_ogg_opus(&buf, bps)?,
                ext: "opus",
            })
        }
    }
}

pub(crate) fn encode_file(
    buf: &AudioBuffer,
    format: EncodeFormat,
    wanted: u32,
    bps: u32,
    max_channels: usize,
) -> Result<Encoded, CodecError> {
    let buf = keep_channels(buf, max_channels);
    let rate = supported_rate(format, wanted);
    let buf = resample(&buf, rate)?;
    let bytes = craft_audio::encode(&buf, &EncodeOptions::new(format).with_bitrate(bps))?;
    Ok(Encoded {
        bytes,
        ext: format.extension(),
    })
}

/// `wanted` when the format takes it, else the lowest rate above it the format takes (or its
/// highest).
fn supported_rate(format: EncodeFormat, wanted: u32) -> u32 {
    match format.sample_rates() {
        Some(rates) if !rates.contains(&wanted) => rates
            .iter()
            .copied()
            .find(|&r| r >= wanted)
            .or_else(|| rates.last().copied())
            .unwrap_or(wanted),
        _ => wanted,
    }
}

/// The first `max` channels (front left and right in WAV order) of a buffer with more.
fn keep_channels(buf: &AudioBuffer, max: usize) -> AudioBuffer {
    if buf.channels.len() <= max {
        return buf.clone();
    }
    AudioBuffer {
        sample_rate: buf.sample_rate,
        channels: buf.channels.iter().take(max).cloned().collect(),
    }
}

/// The average of every channel.
fn downmix(buf: &AudioBuffer) -> AudioBuffer {
    if buf.channels.len() <= 1 {
        return buf.clone();
    }
    let n = buf.channels.len() as f32;
    let mono = (0..buf.frames()).map(|f| {
        buf.channels
            .iter()
            .map(|c| c.get(f).copied().unwrap_or(0.0))
            .sum::<f32>()
            / n
    });
    AudioBuffer {
        sample_rate: buf.sample_rate,
        channels: vec![mono.collect()],
    }
}

/// Whether every channel carries the same signal as the first: the largest difference is below
/// 1/1000 of the peak, or the correlation is above 0.999.
fn channels_identical(buf: &AudioBuffer) -> bool {
    let Some(first) = buf.channels.first() else {
        return false;
    };
    let peak = buf.peak();
    buf.channels.iter().skip(1).all(|other| {
        let max_diff = first
            .iter()
            .zip(other)
            .fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        max_diff <= 1e-3 * peak || correlation(first, other) > 0.999
    })
}

fn correlation(a: &[f32], b: &[f32]) -> f64 {
    let (mut ab, mut aa, mut bb) = (0.0f64, 0.0f64, 0.0f64);
    for (&x, &y) in a.iter().zip(b) {
        let (x, y) = (f64::from(x), f64::from(y));
        ab += x * y;
        aa += x * x;
        bb += y * y;
    }
    if aa <= 0.0 || bb <= 0.0 {
        return 0.0;
    }
    ab / (aa * bb).sqrt()
}

/// Encodes `buf` (48 kHz, mono or stereo) as an Ogg Opus file (RFC 7845) at `bitrate_bps`.
pub fn encode_ogg_opus(buf: &AudioBuffer, bitrate_bps: u32) -> Result<Vec<u8>, CodecError> {
    if buf.sample_rate != OPUS_RATE {
        return Err(CodecError::Opus(format!(
            "needs 48 kHz input, got {} Hz",
            buf.sample_rate
        )));
    }
    let channels = u8::try_from(buf.channels.len())
        .map_err(|_| CodecError::Opus("too many channels".into()))?;
    let mut enc =
        OpusEncoder::new(channels, bitrate_bps).map_err(|e| CodecError::Opus(e.to_string()))?;
    let pre_skip = u64::from(enc.pre_skip());
    let frames = buf.frames() as u64;
    let mut pcm = buf.interleaved();
    // The encoder's delay comes out as the pre-skip, so it is fed that much silence more, padded
    // to whole 20 ms packets.
    let frame = OpusEncoder::FRAME_SIZE;
    let needed = usize::try_from(frames.saturating_add(pre_skip))
        .map_err(|_| CodecError::Empty("too long"))?;
    let padded = needed.div_ceil(frame).saturating_mul(frame);
    pcm.resize(padded.saturating_mul(usize::from(channels)), 0.0);

    let mut writer = PageWriter::new(OGG_SERIAL);
    let mut out = writer.header(&enc.opus_head());
    out.extend(writer.header(&opus_tags(
        concat!("CourseCraft ", env!("CARGO_PKG_VERSION")),
        &[],
    )));
    let mut granule = 0i64;
    for chunk in pcm.chunks_exact(frame * usize::from(channels)) {
        let packet = enc
            .encode_float(chunk)
            .map_err(|e| CodecError::Opus(e.to_string()))?;
        granule = granule.saturating_add(frame as i64);
        out.extend(writer.packet(&packet, granule));
    }
    let end = i64::try_from(frames.saturating_add(pre_skip)).unwrap_or(i64::MAX);
    out.extend(writer.finish(Some(end)));
    Ok(out)
}

/// Half the length of the resampling filter, in input samples at the output's band limit.
const SINC_ZERO_CROSSINGS: f64 = 16.0;
/// Filter phases kept in the table; finer phases are rounded to the nearest of these.
const MAX_PHASES: u64 = 1024;
/// The largest rate change either way: 16 covers 8 kHz to 96 kHz, 384 kHz to 24 kHz.
pub const MAX_RATE_RATIO: u64 = 16;
/// The most coefficients a filter table holds (1024 phases of 2 × 16 × 16 taps).
const MAX_TABLE_LEN: usize = 1 << 19;

/// Resamples `buf` to `rate` with a linear-phase windowed-sinc (Blackman) low-pass filter. A
/// rate of 0, or a change of more than [`MAX_RATE_RATIO`] either way, is refused.
pub fn resample(buf: &AudioBuffer, rate: u32) -> Result<AudioBuffer, CodecError> {
    let from = buf.sample_rate;
    if from == rate {
        return Ok(buf.clone());
    }
    if from == 0 || rate == 0 {
        return Err(CodecError::Unsupported(format!(
            "resample {from} Hz to {rate} Hz"
        )));
    }
    let g = gcd(u64::from(from), u64::from(rate));
    let (up, down) = (u64::from(rate) / g, u64::from(from) / g);
    let filter = Filter::new(up, down)?;
    let channels = buf
        .channels
        .iter()
        .map(|c| filter.run(c, up, down))
        .collect();
    Ok(AudioBuffer {
        sample_rate: rate,
        channels,
    })
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.max(1)
}

/// A polyphase table: `phases` rows of `taps` coefficients, each row summing to 1.
struct Filter {
    phases: u64,
    half: usize,
    table: Vec<f32>,
}

impl Filter {
    fn new(up: u64, down: u64) -> Result<Self, CodecError> {
        if up == 0
            || down == 0
            || up > down.saturating_mul(MAX_RATE_RATIO)
            || down > up.saturating_mul(MAX_RATE_RATIO)
        {
            return Err(CodecError::Unsupported(format!("rate change {up}/{down}")));
        }
        // At least 1/MAX_RATE_RATIO, from the check above.
        let cutoff = (up as f64 / down as f64).min(1.0);
        let half_width = SINC_ZERO_CROSSINGS / cutoff;
        let half = half_width.ceil() as usize;
        let phases = up.min(MAX_PHASES);
        let len = (phases as usize).saturating_mul(2).saturating_mul(half);
        if len > MAX_TABLE_LEN {
            return Err(CodecError::Unsupported(format!(
                "filter of {len} coefficients"
            )));
        }
        let mut table = Vec::with_capacity(len);
        for p in 0..phases {
            let frac = p as f64 / phases as f64;
            let row: Vec<f64> = (0..2 * half)
                .map(|j| {
                    // Distance from the output instant to input sample `center + j - half + 1`.
                    let d = frac - (j as f64 - half as f64 + 1.0);
                    cutoff * sinc(cutoff * d) * blackman(d / half_width)
                })
                .collect();
            let sum: f64 = row.iter().sum();
            let norm = if sum.abs() > 1e-12 { sum } else { 1.0 };
            table.extend(row.iter().map(|c| (c / norm) as f32));
        }
        Ok(Self {
            phases,
            half,
            table,
        })
    }

    fn sample(&self, input: &[f32], base: u64, n: u64, up: u64, down: u64) -> f32 {
        let pos = n.saturating_mul(down);
        let center = (pos / up) as i64;
        let taps = 2 * self.half;
        let phase = (pos % up).saturating_mul(self.phases) / up;
        let start = phase as usize * taps;
        let row = self.table.get(start..start + taps).unwrap_or(&[]);
        let first = center - self.half as i64 + 1 - base as i64;
        // Interior fast path: one bounds check for the whole tap range, so
        // the contiguous slice dot product can vectorise. The accumulation
        // order is the same as the per-tap loop below, so the result is
        // bit-identical; out-of-range taps at the edges keep the old loop.
        if let Ok(lo) = usize::try_from(first)
            && let Some(hi) = lo.checked_add(row.len())
            && let Some(window) = input.get(lo..hi)
        {
            return window
                .iter()
                .zip(row.iter())
                .fold(0.0f32, |acc, (&x, &c)| acc + x * c);
        }
        let mut acc = 0.0f32;
        for (j, c) in row.iter().enumerate() {
            let k = first + j as i64;
            if let Some(x) = usize::try_from(k).ok().and_then(|k| input.get(k)) {
                acc += x * c;
            }
        }
        acc
    }

    fn run(&self, input: &[f32], up: u64, down: u64) -> Vec<f32> {
        let out_len = (input.len() as u64).saturating_mul(up).div_ceil(down);
        (0..out_len)
            .map(|n| self.sample(input, 0, n, up, down))
            .collect()
    }
}

/// Carries the filter history, lookahead and exact phase across decoder blocks.
struct StreamingFilter {
    filter: Filter,
    up: u64,
    down: u64,
    base: u64,
    next: u64,
    input: Vec<f32>,
}

impl StreamingFilter {
    fn new(from: u32, to: u32) -> Result<Self, CodecError> {
        let g = gcd(u64::from(from), u64::from(to));
        let (up, down) = (u64::from(to) / g, u64::from(from) / g);
        Ok(Self {
            filter: Filter::new(up, down)?,
            up,
            down,
            base: 0,
            next: 0,
            input: Vec::new(),
        })
    }

    fn push(
        &mut self,
        input: &[f32],
        finish: bool,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Vec<f32>, CodecError> {
        self.input.extend_from_slice(input);
        let end = self.base + self.input.len() as u64;
        let ready = if finish {
            end
        } else {
            end.saturating_sub(self.filter.half as u64)
        };
        let count = ready.saturating_mul(self.up).div_ceil(self.down);
        let mut out = Vec::new();
        while self.next < count {
            if self.next.is_multiple_of(4096) && cancelled() {
                return Err(CodecError::Cancelled);
            }
            out.push(
                self.filter
                    .sample(&self.input, self.base, self.next, self.up, self.down),
            );
            self.next += 1;
        }
        let keep_from = (self.next * self.down / self.up).saturating_sub(self.filter.half as u64);
        let discard = keep_from
            .saturating_sub(self.base)
            .min(self.input.len() as u64);
        self.input.drain(..discard as usize);
        self.base += discard;
        Ok(out)
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let px = std::f64::consts::PI * x;
        px.sin() / px
    }
}

/// The Blackman window over `x` in [-1, 1], 0 outside.
fn blackman(x: f64) -> f64 {
    if x.abs() >= 1.0 {
        return 0.0;
    }
    let t = std::f64::consts::PI * (x + 1.0);
    0.42 - 0.5 * t.cos() + 0.08 * (2.0 * t).cos()
}

#[cfg(test)]
#[test]
fn m101_final_streaming_filter_matches_whole_buffer_and_checks_budget() {
    use std::cell::Cell;
    for (rate, channels) in [(16_000, 1), (48_000, 2), (384_000, 8)] {
        let frames = rate as usize / 5 + 17;
        let pcm = Pcm {
            sample_rate: rate,
            channels,
            samples: (0..frames)
                .flat_map(|n| {
                    let value = (n as f32 * 0.031).sin() * 0.5;
                    (0..channels).map(move |ch| value / f32::from(ch + 1))
                })
                .collect(),
        };
        let wav = crate::encode_pcm_wav(&pcm).unwrap();
        let (_, decoded) =
            craft_audio::decode_with(&wav, Some("wav"), &DecodeOptions::default()).unwrap();
        let mut expected = downmix(&decoded);
        if rate == 384_000 {
            expected = resample(&expected, 192_000).unwrap();
        }
        expected = resample(&expected, 16_000).unwrap();
        let result =
            decode_mono_with_budget(&wav, Some("wav"), 16_000, 5, 16_000, || false).unwrap();
        let reference: Vec<_> = expected.channels[0]
            .iter()
            .copied()
            .map(sanitize_sample)
            .collect();
        assert_eq!(result, reference, "filter continuity at {rate} Hz");
        let calls = Cell::new(0);
        let result = decode_mono_with_budget(&wav, Some("wav"), 16_000, 5, 1000, || {
            calls.set(calls.get() + 1);
            false
        });
        assert!(matches!(result, Err(CodecError::Unsupported(_))));
        assert_eq!(calls.get(), 1, "oversized header rejected before decode");
        let cancelled = decode_mono_with_budget(&wav, Some("wav"), 16_000, 5, 16_000, || {
            calls.set(calls.get() + 1);
            calls.get() > 3
        });
        assert!(matches!(cancelled, Err(CodecError::Cancelled)));
    }
}

#[cfg(test)]
#[test]
fn m101_final_compressed_audio_budget_refuses_before_full_pcm() {
    let buf = AudioBuffer {
        sample_rate: 48_000,
        channels: vec![vec![0.0; 48_000]; 2],
    };
    let opus = encode_ogg_opus(&buf, 24_000).unwrap();
    assert!(opus.len() < 10_000);
    assert!(matches!(
        decode_mono_with_budget(&opus, Some("opus"), 16_000, 5, 100, || false),
        Err(CodecError::Unsupported(_))
    ));
    let result = decode_mono_with_budget(&opus, Some("opus"), 16_000, 5, 16_001, || false).unwrap();
    assert!(result.len().abs_diff(16_000) <= 1);
}

#[test]
fn m107_s2_resample_matches_reference_bit_exact() {
    // The pre-m107 per-tap loop, kept as the reference: bounds-checked one
    // tap at a time, in tap order.
    fn sample_old(filter: &Filter, input: &[f32], base: u64, n: u64, up: u64, down: u64) -> f32 {
        let pos = n.saturating_mul(down);
        let centre = (pos / up) as i64;
        let taps = 2 * filter.half;
        let phase = (pos % up).saturating_mul(filter.phases) / up;
        let start = phase as usize * taps;
        let row = filter.table.get(start..start + taps).unwrap_or(&[]);
        let first = centre - filter.half as i64 + 1;
        let mut acc = 0.0f32;
        for (j, c) in row.iter().enumerate() {
            let k = first + j as i64 - base as i64;
            if let Some(x) = usize::try_from(k).ok().and_then(|k| input.get(k)) {
                acc += x * c;
            }
        }
        acc
    }

    let mut state = 0x2545_F491u32;
    let mut next_sample = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as f32 / 16_777_216.0 * 2.0 - 1.0
    };
    let inputs: Vec<Vec<f32>> = [0usize, 1, 2, 17, 100, 1000, 20_003]
        .iter()
        .map(|&len| (0..len).map(|_| next_sample()).collect())
        .collect();

    // Downsampling, upsampling and same-rate-ish ratios, at base 0 and at a
    // nonzero base (the streaming filter drains consumed input, so later
    // blocks run with base > 0 and taps hanging off the left edge).
    for (up, down) in [(1u64, 3u64), (3, 1), (1, 1), (160, 441), (441, 160), (2, 3)] {
        let filter = Filter::new(up, down).unwrap();
        for input in &inputs {
            let out_len = (input.len() as u64).saturating_mul(up).div_ceil(down);
            for base in [0u64, 5, 999] {
                for n in 0..out_len {
                    assert_eq!(
                        filter.sample(input, base, n, up, down),
                        sample_old(&filter, input, base, n, up, down),
                        "up {up} down {down} len {} base {base} n {n}",
                        input.len()
                    );
                }
            }
        }
    }

    // End to end through the public resampler, edges included.
    let make_buf = |rate: u32, channels: usize, frames: usize, seed: &mut u32| {
        let mut channels_data = Vec::new();
        for _ in 0..channels {
            let mut row = Vec::with_capacity(frames);
            for _ in 0..frames {
                *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                row.push((*seed >> 8) as f32 / 16_777_216.0 * 2.0 - 1.0);
            }
            channels_data.push(row);
        }
        AudioBuffer {
            sample_rate: rate,
            channels: channels_data,
        }
    };
    let mut seed = 0x9e37_79b9u32;
    for (from, to) in [(48_000u32, 16_000u32), (16_000, 48_000), (44_100, 16_000)] {
        let buf = make_buf(from, 2, 5000, &mut seed);
        let got = resample(&buf, to).unwrap();
        let g = gcd(u64::from(from), u64::from(to));
        let (up, down) = (u64::from(to) / g, u64::from(from) / g);
        let filter = Filter::new(up, down).unwrap();
        for (got_ch, want_ch) in got.channels.iter().zip(buf.channels.iter()) {
            let want: Vec<f32> = filter
                .run(want_ch, up, down)
                .into_iter()
                .enumerate()
                .map(|(n, v)| {
                    let reference = sample_old(&filter, want_ch, 0, n as u64, up, down);
                    assert_eq!(v, reference, "run vs old loop");
                    reference
                })
                .collect();
            assert_eq!(got_ch.as_slice(), want.as_slice(), "{from}->{to}");
        }
    }
}
