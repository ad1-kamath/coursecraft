//! How long a sound file stays silent before its first presented sample.
//!
//! The codec library decodes samples only, so a sound that starts late in its file (an MP4
//! empty edit, a first Matroska timestamp past the codec delay) would come out too early.
//! Every decoder in this crate puts that silence back, so sample 0 is file time 0, as a
//! browser plays the untouched file. `coursecraft-video` holds the same rule for the sound of
//! a video; both crates are standalone, so neither can use the other's.

use craft_audio::AudioBuffer;
use craft_media::{isobmff, matroska};

use crate::audio::MAX_DECODE_SECS;

/// The longest delay taken from a file: the delay is hostile input too.
const MAX_DELAY_MS: u64 = MAX_DECODE_SECS * 1000;

/// Milliseconds of silence before the first presented sample. Zero for ordinary files
/// (including AAC and Opus files that only record the encoder delay) and for containers
/// without start times.
pub(crate) fn start_delay_ms(bytes: &[u8]) -> u64 {
    if bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return matroska_delay_ms(bytes);
    }
    match bytes.get(4..8) {
        Some(b"ftyp" | b"moov" | b"mdat" | b"free" | b"wide" | b"skip") => mp4_delay_ms(bytes),
        _ => 0,
    }
}

fn mp4_delay_ms(bytes: &[u8]) -> u64 {
    let Ok(file) = isobmff::open(bytes) else {
        return 0;
    };
    let Some(track) = file
        .tracks
        .iter()
        .find(|t| t.kind == isobmff::TrackKind::Audio && !t.samples.is_empty())
    else {
        return 0;
    };
    // Only empty edits ahead of a media edit delay the sound; a lone media edit starting past
    // the first sample records the encoder delay, which is not presented.
    let mut empty: u128 = 0;
    for edit in &track.edits {
        if edit.media_time >= 0 {
            let ms = empty.saturating_mul(1000) / u128::from(file.timescale.max(1));
            return u64::try_from(ms).unwrap_or(u64::MAX).min(MAX_DELAY_MS);
        }
        empty = empty.saturating_add(u128::from(edit.segment_duration));
    }
    0
}

fn matroska_delay_ms(bytes: &[u8]) -> u64 {
    let Ok(file) = matroska::open(bytes) else {
        return 0;
    };
    let Some(track) = file
        .tracks
        .iter()
        .find(|t| t.kind == matroska::TrackKind::Audio && !t.samples.is_empty())
    else {
        return 0;
    };
    let first = track.samples.iter().map(|s| s.pts).min().unwrap_or(0);
    let num = u128::from(track.timebase.0.max(1));
    let den = u128::from(track.timebase.1.max(1));
    // Truncated: rounding could invent a millisecond of silence in an ordinary file whose
    // codec delay cancels its first timestamp.
    let codec_ticks =
        u128::from(track.codec_delay_ns).saturating_mul(den) / num.saturating_mul(1_000_000_000);
    let start = i128::from(first).saturating_add(i128::try_from(codec_ticks).unwrap_or(i128::MAX));
    let Ok(start) = u128::try_from(start) else {
        return 0;
    };
    let ms = start.saturating_mul(num).saturating_mul(1000) / den;
    u64::try_from(ms).unwrap_or(u64::MAX).min(MAX_DELAY_MS)
}

/// Puts `delay_ms` of silence at the front of `buf`, with at most `max_samples` samples (all
/// channels counted) in the result.
pub(crate) fn prepend_silence(buf: &mut AudioBuffer, delay_ms: u64, max_samples: u64) {
    if delay_ms == 0 || buf.channels.is_empty() {
        return;
    }
    let frames = u64::try_from(buf.frames()).unwrap_or(u64::MAX);
    let room = (max_samples / u64::try_from(buf.channels.len()).unwrap_or(u64::MAX))
        .saturating_sub(frames);
    let silence = (delay_ms.saturating_mul(u64::from(buf.sample_rate)) / 1000).min(room);
    let Ok(silence) = usize::try_from(silence) else {
        return;
    };
    for channel in &mut buf.channels {
        channel.splice(0..0, std::iter::repeat_n(0.0, silence));
    }
}
