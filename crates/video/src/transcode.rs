//! Re-encoding a video file for publishing: decode frame by frame, scale down, encode with
//! craft-video's H.264, VP9 or AV1 encoder, and mux to MP4 (H.264 or AV1 with AAC audio) or WebM
//! (VP9 with Opus audio), all in memory.
//!
//! Frames stream from the decoder to the encoder one at a time; only the compressed output and
//! the decoded audio track are held. The audio is encoded first and its packets are interleaved
//! with the video packets by time as the video is written.

use std::collections::VecDeque;
use std::io::Cursor;
use std::path::Path;

use craft_audio::aac;
use craft_audio::opus::encoder::Encoder as OpusEncoder;
use craft_media::isobmff::{
    Av1Config, AvcConfig, Brand, Mp4Writer as Mp4Mux, SampleEntry, TrackConfig, WriteSample,
    WriterOptions,
};
use craft_media::matroska::{MkvWriter, MuxOptions, TrackKind, TrackSpec};
use craft_video::{av1, h264, vp9};

use crate::yuv::{downscale, rgba_to_i420};
use crate::{MAX_DIMENSION, Pcm, VideoError, VideoFile};

/// The video codec and container a transcode writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoTarget {
    /// H.264 video and AAC audio in an MP4.
    H264Mp4,
    /// VP9 video and Opus audio in a WebM.
    Vp9Webm,
    /// AV1 video and AAC audio in an MP4.
    Av1Mp4,
}

/// How many bits the video gets: Low ~0.9 Mbit/s at 540p, Medium ~2 Mbit/s at 720p, High
/// ~5 Mbit/s at 1080p (H.264; VP9 and AV1 70 % of that), scaled by pixel count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranscodeQuality {
    /// Smallest files.
    Low,
    /// Balanced.
    Medium,
    /// Best looking.
    High,
}

/// What a transcode writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscodeOptions {
    /// Codec and container.
    pub target: VideoTarget,
    /// Video bit rate class.
    pub quality: TranscodeQuality,
    /// Scale down (aspect kept) to at most this height; never scaled up.
    pub max_height: Option<u32>,
    /// Audio bit rate in bits per second (AAC or Opus).
    pub audio_bitrate_bps: u32,
    /// Mix the audio down to one channel.
    pub audio_mono: bool,
    /// The parts of the file to keep, as half-open file-time ranges
    /// `[start_ms, end_ms)`; `end_ms` is `None` for "to the end of the
    /// file". Empty keeps the whole file (no removed parts). When parts
    /// are given, only they are written, joined without gaps, and the
    /// result is returned even when it is not smaller than the input.
    pub kept_parts: Vec<(u64, Option<u64>)>,
}

/// A transcoded file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transcoded {
    /// The whole file.
    pub bytes: Vec<u8>,
    /// Its extension: `"mp4"` or `"webm"`.
    pub ext: &'static str,
}

/// Largest output side: the encoders' and the MP4 sample entry's limit.
const MAX_OUTPUT_SIDE: u32 = 4096;
/// Smallest output side.
const MIN_OUTPUT_SIDE: u32 = 16;
/// Opus always runs at 48 kHz.
const OPUS_RATE: u32 = 48_000;
/// Samples per channel in one Opus packet (20 ms).
const OPUS_FRAME: usize = OpusEncoder::FRAME_SIZE;
/// Output frames of audio converted per encoder call, bounding the temporary buffers; a whole
/// number of Opus packets, so only the last packet of a stream is padded.
const AUDIO_CHUNK: usize = OPUS_FRAME * 32;
/// Media timescale of the MP4 video track: milliseconds, the unit decoded frames carry.
const VIDEO_TIMESCALE: u32 = 1000;

fn err(e: impl std::fmt::Display) -> VideoError {
    VideoError(e.to_string())
}

/// One kept part resolved against the file's length, with the clip-time
/// position at which it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KeptPart {
    start_ms: u64,
    end_ms: u64,
    clip_start_ms: u64,
}

/// Resolve caller-supplied kept parts against a file of `file_ms`
/// milliseconds: clamp to the file, drop empty or reversed parts, and
/// merge parts that overlap or touch. An empty request keeps the whole
/// file. An error when nothing at all is kept.
fn resolve_kept_parts(
    raw: &[(u64, Option<u64>)],
    file_ms: u64,
) -> Result<(Vec<KeptPart>, bool), VideoError> {
    if file_ms == 0 {
        return Err(VideoError("the media file has no length".to_string()));
    }
    let has_cuts = !raw.is_empty();
    let ranges: Vec<(u64, u64)> = if raw.is_empty() {
        vec![(0, file_ms)]
    } else {
        let mut parts: Vec<(u64, u64)> = raw
            .iter()
            .filter_map(|&(start_ms, end_ms)| {
                let start_ms = start_ms.min(file_ms);
                let end_ms = end_ms.unwrap_or(file_ms).min(file_ms);
                (start_ms < end_ms).then_some((start_ms, end_ms))
            })
            .collect();
        parts.sort_unstable();
        let mut merged: Vec<(u64, u64)> = Vec::with_capacity(parts.len());
        for part in parts {
            match merged.last_mut() {
                Some(last) if part.0 <= last.1 => {
                    if part.1 > last.1 {
                        last.1 = part.1;
                    }
                }
                _ => merged.push(part),
            }
        }
        merged
    };
    if ranges.is_empty() {
        return Err(VideoError(
            "the removed parts leave nothing of the clip to keep".to_string(),
        ));
    }
    let mut clip_start_ms = 0u64;
    let mut kept = Vec::with_capacity(ranges.len());
    for (start_ms, end_ms) in ranges {
        kept.push(KeptPart {
            start_ms,
            end_ms,
            clip_start_ms,
        });
        clip_start_ms = clip_start_ms.saturating_add(end_ms.saturating_sub(start_ms));
    }
    Ok((kept, has_cuts))
}

/// The clip-time position of a file-time position: inside a kept part it
/// maps into that part; inside a removed part it snaps forward to the
/// next join (or the clip end). Used only for progress reporting.
fn clip_position(parts: &[KeptPart], file_ms: u64, clip_length_ms: u64) -> u64 {
    for part in parts {
        if file_ms < part.start_ms {
            return part.clip_start_ms;
        }
        if file_ms < part.end_ms {
            return part
                .clip_start_ms
                .saturating_add(file_ms.saturating_sub(part.start_ms));
        }
    }
    clip_length_ms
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

/// Cut decoded PCM to the kept parts and gain a short ramp on each side
/// of every join, so the splice does not click. Target output sample
/// counts come from cumulative clip time, so sound cannot drift from
/// picture over many joins.
fn cut_pcm(pcm: &Pcm, kept_parts: &[(u64, Option<u64>)]) -> Pcm {
    let channels = usize::from(pcm.channels.max(1));
    let rate = u64::from(pcm.sample_rate.max(1));
    let total_frames = (pcm.samples.len() / channels) as u64;
    let mut samples: Vec<i16> = Vec::new();
    let mut segments: Vec<(usize, usize)> = Vec::new();
    let mut clip_end_ms: u64 = 0;
    let mut out_frames: u64 = 0;
    for (start_ms, end_ms) in merge_audio_parts(kept_parts, total_frames, rate) {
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
        let out_from = samples.len() / channels;
        let from_usize = from as usize;
        let to_usize = from_usize.saturating_add(count as usize);
        let (lo, hi) = (
            from_usize.saturating_mul(channels),
            to_usize.saturating_mul(channels).min(pcm.samples.len()),
        );
        if let Some(chunk) = pcm.samples.get(lo..hi) {
            samples.extend_from_slice(chunk);
        }
        segments.push((out_from, samples.len() / channels));
    }
    // A ramp of about 5 ms on each side of each join.
    let ramp = ((rate * 5) / 1000).max(1) as usize;
    for pair in segments.windows(2) {
        let Some((_, prev_end)) = pair.first() else {
            continue;
        };
        let Some(&(prev_from, _)) = pair.first() else {
            continue;
        };
        let Some(&(next_from, next_to)) = pair.get(1) else {
            continue;
        };
        let join = *prev_end;
        for pos in join.saturating_sub(ramp).max(prev_from)..join {
            let dist = (join - pos) as f64;
            let gain = (dist / ramp as f64).clamp(0.0, 1.0) as f32;
            for ch in 0..channels {
                if let Some(s) = samples.get_mut(pos * channels + ch) {
                    *s = (*s as f32 * gain).round() as i16;
                }
            }
        }
        let head_end = next_from.saturating_add(ramp).min(next_to);
        for pos in next_from..head_end {
            let dist = (pos - next_from) as f64;
            let gain = (dist / ramp as f64).clamp(0.0, 1.0) as f32;
            for ch in 0..channels {
                if let Some(s) = samples.get_mut(pos * channels + ch) {
                    *s = (*s as f32 * gain).round() as i16;
                }
            }
        }
    }
    Pcm {
        sample_rate: pcm.sample_rate,
        channels: pcm.channels,
        samples,
    }
}

/// Re-encode `input` as `opts` says. `progress` gets 0.0..=1.0; `cancel` is polled between frames
/// and stops the work with [`VideoError::cancelled`]. `Ok(None)` when the result is not smaller
/// than the input file, so the original is kept — unless `opts.kept_parts`
/// removes part of the clip, in which case the result is always returned.
pub fn transcode(
    input: &Path,
    opts: &TranscodeOptions,
    progress: &dyn Fn(f32),
    cancel: &dyn Fn() -> bool,
) -> Result<Option<Transcoded>, VideoError> {
    let input_len = std::fs::metadata(input)
        .map_err(|e| VideoError(format!("{}: {e}", input.display())))?
        .len();
    let mut file = VideoFile::open(input)?;
    file.set_max_width(MAX_DIMENSION);
    let (w, h) = target_size(file.width(), file.height(), opts.max_height)?;
    let file_ms = file.duration_ms();
    let (parts, has_cuts) = resolve_kept_parts(&opts.kept_parts, file_ms)?;
    let clip_length_ms = parts
        .last()
        .map_or(0, |p| {
            p.clip_start_ms
                .saturating_add(p.end_ms.saturating_sub(p.start_ms))
        })
        .max(1);
    // Sample presentation times, sorted: a frame's display interval ends
    // where the next frame begins (or at the file end for the last one).
    let mut starts: Vec<u64> = file
        .track
        .samples
        .iter()
        .map(|&(ticks, _)| file.track.ms(ticks))
        .collect();
    starts.sort_unstable();
    starts.dedup();
    let kept_frame_count = parts
        .iter()
        .map(|p| {
            let in_part = starts.partition_point(|&s| s < p.end_ms)
                - starts.partition_point(|&s| s < p.start_ms);
            // Plus the frame shown across this part's start, if any.
            let at = starts.partition_point(|&s| s < p.start_ms);
            let crossing = at > 0 && starts.get(at).copied().unwrap_or(file_ms) > p.start_ms;
            in_part + usize::from(crossing)
        })
        .sum();
    let fps = if has_cuts {
        frame_rate(kept_frame_count, clip_length_ms)
    } else {
        frame_rate(file.track.samples.len(), file.duration_ms())
    };
    progress(0.0);
    if cancel() {
        return Err(VideoError::cancelled());
    }

    let audio = if file.has_audio() {
        match VideoFile::decode_audio(input)? {
            Some(pcm) if !pcm.samples.is_empty() => {
                let pcm = if has_cuts {
                    cut_pcm(&pcm, &opts.kept_parts)
                } else {
                    pcm
                };
                (!pcm.samples.is_empty())
                    .then(|| encode_audio(&pcm, opts, cancel))
                    .transpose()?
            }
            _ => None,
        }
    } else {
        None
    };

    let kbps = video_kbps(opts.target, opts.quality, w, h);
    let mut encoder = VideoEncoder::new(opts.target, w, h, fps, kbps)?;
    let mut mux = Muxing::new(
        opts.target,
        &encoder,
        w,
        h,
        fps,
        audio,
        has_cuts,
        clip_length_ms,
    )?;

    let mut last_pts: Option<u64> = None;
    let mut part_started = vec![false; parts.len()];
    let mut emitted_any = false;
    while let Some(frame) = file.next_frame()? {
        if cancel() {
            return Err(VideoError::cancelled());
        }
        progress(
            (clip_position(&parts, frame.pts_ms, clip_length_ms) as f64 / clip_length_ms as f64)
                .clamp(0.0, 0.99) as f32,
        );
        // Where this frame stops being shown.
        let shown_until = starts
            .get(starts.partition_point(|&t| t <= frame.pts_ms))
            .copied()
            .unwrap_or(file_ms);
        // The output times this frame is shown at: its own position in a
        // kept part, and the start of a kept part it is shown across.
        let mut emissions: Vec<(u64, bool)> = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            if (part.start_ms..part.end_ms).contains(&frame.pts_ms) {
                let mapped = if part_started[index] {
                    part.clip_start_ms
                        .saturating_add(frame.pts_ms.saturating_sub(part.start_ms))
                } else {
                    // The first kept frame of a part appears at its start.
                    part.clip_start_ms
                };
                emissions.push((mapped, !part_started[index]));
                part_started[index] = true;
            } else if frame.pts_ms < part.start_ms && shown_until > part.start_ms {
                // Shown across the part's start: it is the part's first
                // frame, instead of leaving a gap.
                if !part_started[index] {
                    emissions.push((part.clip_start_ms, true));
                    part_started[index] = true;
                }
            }
        }
        if emissions.is_empty() {
            continue;
        }
        let rgba = downscale(
            frame.rgba,
            frame.width as usize,
            frame.height as usize,
            w as usize,
            h as usize,
        );
        if rgba.len() != (w as usize) * (h as usize) * 4 {
            return Err(VideoError("scaled frame has the wrong size".to_string()));
        }
        let (y, u, v) = rgba_to_i420(&rgba, w as usize, h as usize);
        for (clip_ms, force_key) in emissions {
            // Encoders need strictly increasing times; a repeated or
            // backward time is dropped.
            if last_pts.is_some_and(|last| clip_ms <= last) {
                continue;
            }
            last_pts = Some(clip_ms);
            emitted_any = true;
            for packet in encoder.encode(&y, &u, &v, clip_ms, force_key)? {
                mux.video(packet)?;
            }
        }
    }
    if !emitted_any {
        return Err(VideoError("no frame decoded".to_string()));
    }
    for packet in encoder.flush() {
        mux.video(packet)?;
    }
    let bytes = mux.finish()?;
    progress(1.0);
    if !has_cuts && bytes.len() as u64 >= input_len {
        return Ok(None);
    }
    let ext = match opts.target {
        VideoTarget::Vp9Webm => "webm",
        VideoTarget::H264Mp4 | VideoTarget::Av1Mp4 => "mp4",
    };
    Ok(Some(Transcoded { bytes, ext }))
}

/// Output size: at most `max_height` tall and [`MAX_OUTPUT_SIDE`] on a side, aspect kept,
/// never larger than the source, both sides even.
fn target_size(sw: u32, sh: u32, max_height: Option<u32>) -> Result<(u32, u32), VideoError> {
    if sw == 0 || sh == 0 || sw > MAX_DIMENSION || sh > MAX_DIMENSION {
        return Err(VideoError(format!("unusable video size {sw}x{sh}")));
    }
    let max_h = max_height.map_or(MAX_OUTPUT_SIDE, |m| {
        m.clamp(MIN_OUTPUT_SIDE, MAX_OUTPUT_SIDE)
    });
    let scale = 1.0_f64
        .min(f64::from(max_h) / f64::from(sh))
        .min(f64::from(MAX_OUTPUT_SIDE) / f64::from(sw));
    let even = |v: f64| ((v.round() as u32) & !1).min(MAX_OUTPUT_SIDE);
    let (w, h) = (even(f64::from(sw) * scale), even(f64::from(sh) * scale));
    if w < MIN_OUTPUT_SIDE || h < MIN_OUTPUT_SIDE {
        return Err(VideoError(format!(
            "video {sw}x{sh} is too small to re-encode"
        )));
    }
    Ok((w, h))
}

/// Frames per second from the frame count and duration, within 1..=120 (30 when unknown).
fn frame_rate(frames: usize, duration_ms: u64) -> f64 {
    if frames == 0 || duration_ms == 0 {
        return 30.0;
    }
    (frames as f64 * 1000.0 / duration_ms as f64).clamp(1.0, 120.0)
}

/// Video bit rate in kbit/s for `quality` at `w`x`h`.
fn video_kbps(target: VideoTarget, quality: TranscodeQuality, w: u32, h: u32) -> u32 {
    // (bit rate at the reference size, reference pixels, floor) for H.264.
    let (bps, ref_px, floor) = match quality {
        TranscodeQuality::High => (5_000_000.0, 1920.0 * 1080.0, 400_000.0),
        TranscodeQuality::Medium => (2_000_000.0, 1280.0 * 720.0, 250_000.0),
        TranscodeQuality::Low => (900_000.0, 960.0 * 540.0, 150_000.0),
    };
    let px = f64::from(w) * f64::from(h);
    let factor = match target {
        VideoTarget::H264Mp4 => 1.0,
        VideoTarget::Vp9Webm | VideoTarget::Av1Mp4 => 0.7,
    };
    let bps = (bps * px / ref_px).max(floor) * factor;
    (bps / 1000.0).clamp(50.0, 40_000.0) as u32
}

/// One coded picture; `pts_ms` is the presentation time.
struct VideoPacket {
    data: Vec<u8>,
    pts_ms: u64,
    key: bool,
}

enum VideoEncoder {
    H264(Box<h264::Encoder>),
    Vp9(Box<vp9::Vp9Encoder>),
    Av1(Box<av1::Encoder>),
}

impl VideoEncoder {
    fn new(target: VideoTarget, w: u32, h: u32, fps: f64, kbps: u32) -> Result<Self, VideoError> {
        let fps_num = (fps * 1000.0).round().clamp(1000.0, 120_000.0) as u32;
        let keyint = (fps * 2.0).round().clamp(1.0, 240.0) as u32;
        Ok(match target {
            VideoTarget::H264Mp4 => {
                let mut config = h264::EncoderConfig::new(w, h, fps_num, 1000);
                config.profile = h264::Profile::High;
                config.preset = h264::Preset::Balanced;
                config.rate = h264::RateControl::Vbr {
                    target_kbps: kbps,
                    max_kbps: kbps.saturating_mul(2),
                };
                config.bframes = 0;
                config.keyint = keyint;
                config.format = h264::PacketFormat::LengthPrefixed;
                config.color = h264::ColorConfig {
                    primaries: 1,
                    transfer: 1,
                    matrix: 1,
                    full_range: false,
                };
                config.writer = "CourseCraft".to_string();
                VideoEncoder::H264(Box::new(h264::Encoder::new(config).map_err(err)?))
            }
            VideoTarget::Vp9Webm => {
                let config = vp9::EncoderConfig {
                    width: w,
                    height: h,
                    quality: 70,
                    full_range: false,
                    keyframe_interval: keyint,
                    target_kbps: Some(kbps),
                    frame_rate: fps,
                    loop_filter: true,
                };
                VideoEncoder::Vp9(Box::new(vp9::Vp9Encoder::new(config)))
            }
            VideoTarget::Av1Mp4 => {
                let mut config = av1::EncoderConfig::new(w, h, fps_num, 1000);
                config.rate = av1::RateControl::Bitrate { kbps };
                config.keyint = keyint;
                VideoEncoder::Av1(Box::new(av1::Encoder::new(config).map_err(err)?))
            }
        })
    }

    /// Encode one I420 picture (`w` and `h` even, planes tightly packed).
    /// `force_key` asks for a key frame at a join between kept parts;
    /// encoders without such a request rely on scene-cut detection.
    fn encode(
        &mut self,
        y: &[u8],
        u: &[u8],
        v: &[u8],
        pts_ms: u64,
        force_key: bool,
    ) -> Result<Vec<VideoPacket>, VideoError> {
        match self {
            VideoEncoder::H264(enc) => {
                let w = enc.config().width as usize;
                let frame = h264::YuvFrame {
                    y,
                    u,
                    v,
                    y_stride: w,
                    uv_stride: w / 2,
                };
                let pts = i64::try_from(pts_ms).map_err(err)?;
                let packets = enc.encode(&frame, pts).map_err(err)?;
                Ok(packets.into_iter().map(h264_packet).collect())
            }
            VideoEncoder::Vp9(enc) => {
                let coded = enc.encode_frame(y, u, v, force_key);
                if coded.is_empty() {
                    return Err(VideoError("VP9 encoder coded nothing".to_string()));
                }
                Ok(vec![VideoPacket {
                    data: coded.data,
                    pts_ms,
                    key: coded.key,
                }])
            }
            VideoEncoder::Av1(enc) => {
                let w = enc.config().width as usize;
                let wide = |p: &[u8]| p.iter().map(|&s| u16::from(s)).collect::<Vec<u16>>();
                let (y, u, v) = (wide(y), wide(u), wide(v));
                let frame = av1::Frame {
                    y: &y,
                    u: &u,
                    v: &v,
                    y_stride: w,
                    uv_stride: w / 2,
                };
                let packet = enc.encode_with_key(&frame, force_key).map_err(err)?;
                Ok(vec![VideoPacket {
                    data: packet.data,
                    pts_ms,
                    key: packet.keyframe,
                }])
            }
        }
    }

    /// Pictures still held by the encoder.
    fn flush(&mut self) -> Vec<VideoPacket> {
        match self {
            VideoEncoder::H264(enc) => enc.flush().into_iter().map(h264_packet).collect(),
            VideoEncoder::Vp9(_) | VideoEncoder::Av1(_) => Vec::new(),
        }
    }
}

fn h264_packet(p: h264::Packet) -> VideoPacket {
    VideoPacket {
        data: p.data,
        pts_ms: u64::try_from(p.pts).unwrap_or(0),
        key: p.keyframe,
    }
}

/// One compressed audio packet: `order_ms` places it among the video packets.
struct AudioPacket {
    data: Vec<u8>,
    order_ms: u64,
    /// MP4: duration in samples. WebM: unused.
    duration: u32,
    /// WebM: presentation time in nanoseconds (may be negative: the codec delay). MP4: unused.
    pts_ns: i64,
}

/// The encoded audio track.
struct EncodedAudio {
    codec: AudioCodec,
    channels: u16,
    packets: VecDeque<AudioPacket>,
}

enum AudioCodec {
    Aac {
        asc: Vec<u8>,
        rate: u32,
        priming: u32,
    },
    Opus {
        head: Vec<u8>,
        pre_skip: u16,
    },
}

/// Planar `f32` for output frames `start..start + len` of `pcm`, mixed to `out_channels` and
/// resampled (linear) from `pcm.sample_rate` to `out_rate`.
fn planar_chunk(
    pcm: &Pcm,
    out_channels: usize,
    out_rate: u32,
    start: u64,
    len: usize,
) -> Vec<Vec<f32>> {
    let in_channels = usize::from(pcm.channels.max(1));
    let in_frames = pcm.samples.len() / in_channels;
    let frame = |i: usize, ch: usize| -> f32 {
        let i = i.min(in_frames.saturating_sub(1));
        let base = i * in_channels;
        let at = |c: usize| f32::from(pcm.samples.get(base + c).copied().unwrap_or(0)) / 32768.0;
        if out_channels == 1 {
            (0..in_channels).map(at).sum::<f32>() / in_channels as f32
        } else if in_channels == 1 {
            at(0)
        } else {
            at(ch.min(in_channels - 1))
        }
    };
    let step = f64::from(pcm.sample_rate.max(1)) / f64::from(out_rate.max(1));
    let mut out = vec![Vec::with_capacity(len); out_channels];
    for k in 0..len {
        let pos = (start + k as u64) as f64 * step;
        let i = pos.floor() as usize;
        let frac = (pos - pos.floor()) as f32;
        for (ch, plane) in out.iter_mut().enumerate() {
            let a = frame(i, ch);
            let b = frame(i + 1, ch);
            plane.push(a + (b - a) * frac);
        }
    }
    out
}

/// Encode the whole audio track: AAC for MP4 targets, Opus for WebM.
fn encode_audio(
    pcm: &Pcm,
    opts: &TranscodeOptions,
    cancel: &dyn Fn() -> bool,
) -> Result<EncodedAudio, VideoError> {
    let in_channels = usize::from(pcm.channels.max(1));
    let channels: usize = if opts.audio_mono || in_channels == 1 {
        1
    } else {
        2
    };
    let in_frames = (pcm.samples.len() / in_channels) as u64;
    let in_rate = pcm.sample_rate.max(1);
    let out_rate = match opts.target {
        VideoTarget::Vp9Webm => OPUS_RATE,
        VideoTarget::H264Mp4 | VideoTarget::Av1Mp4 => {
            if (8000..=48_000).contains(&in_rate) {
                in_rate
            } else {
                48_000
            }
        }
    };
    let total = in_frames.saturating_mul(u64::from(out_rate)) / u64::from(in_rate);
    let bps = opts.audio_bitrate_bps.clamp(16_000, 320_000);
    let mut packets = VecDeque::new();
    match opts.target {
        VideoTarget::Vp9Webm => {
            let mut enc = OpusEncoder::new(channels as u8, bps).map_err(err)?;
            let pre_skip = enc.pre_skip();
            let delay_ns = i64::from(pre_skip) * 1_000_000_000 / i64::from(OPUS_RATE);
            let mut start = 0u64;
            let mut index = 0i64;
            while start < total {
                if cancel() {
                    return Err(VideoError::cancelled());
                }
                let len = (total - start).min(AUDIO_CHUNK as u64) as usize;
                let planar = planar_chunk(pcm, channels, out_rate, start, len);
                for block in 0..len.div_ceil(OPUS_FRAME) {
                    let mut interleaved = vec![0.0f32; OPUS_FRAME * channels];
                    for (j, slot) in interleaved.chunks_exact_mut(channels).enumerate() {
                        let i = block * OPUS_FRAME + j;
                        for (ch, s) in slot.iter_mut().enumerate() {
                            *s = planar
                                .get(ch)
                                .and_then(|p| p.get(i))
                                .copied()
                                .unwrap_or(0.0);
                        }
                    }
                    let data = enc.encode_float(&interleaved).map_err(err)?;
                    let pts_ns = index * 20_000_000 - delay_ns;
                    packets.push_back(AudioPacket {
                        data,
                        order_ms: u64::try_from(index * 20).unwrap_or(0),
                        duration: OPUS_FRAME as u32,
                        pts_ns,
                    });
                    index += 1;
                }
                // A chunk is a whole number of packets except the last one.
                start += len as u64;
            }
            Ok(EncodedAudio {
                codec: AudioCodec::Opus {
                    head: enc.opus_head(),
                    pre_skip,
                },
                channels: channels as u16,
                packets,
            })
        }
        VideoTarget::H264Mp4 | VideoTarget::Av1Mp4 => {
            let config = aac::EncoderConfig::cbr(out_rate, channels, bps);
            let mut enc = aac::Encoder::new(config).map_err(err)?;
            let priming = enc.priming_samples();
            let mut frames_out = 0u64;
            let mut push =
                |units: Vec<Vec<u8>>, last: bool, packets: &mut VecDeque<AudioPacket>| {
                    let count = units.len();
                    for (i, data) in units.into_iter().enumerate() {
                        let mut duration = 1024u64;
                        if last && i + 1 == count {
                            duration = (u64::from(priming) + total)
                                .saturating_sub(frames_out)
                                .clamp(1, 1024);
                        }
                        let order_ms = frames_out.saturating_sub(u64::from(priming)) * 1000
                            / u64::from(out_rate);
                        frames_out += duration;
                        packets.push_back(AudioPacket {
                            data,
                            order_ms,
                            duration: duration as u32,
                            pts_ns: 0,
                        });
                    }
                };
            let mut start = 0u64;
            while start < total {
                if cancel() {
                    return Err(VideoError::cancelled());
                }
                let len = (total - start).min(AUDIO_CHUNK as u64) as usize;
                let planar = planar_chunk(pcm, channels, out_rate, start, len);
                let slices: Vec<&[f32]> = planar.iter().map(Vec::as_slice).collect();
                push(enc.encode(&slices), false, &mut packets);
                start += len as u64;
            }
            push(enc.flush(), true, &mut packets);
            Ok(EncodedAudio {
                codec: AudioCodec::Aac {
                    asc: enc.audio_specific_config(),
                    rate: out_rate,
                    priming,
                },
                channels: channels as u16,
                packets,
            })
        }
    }
}

/// The container being written, in memory.
enum Mux {
    Mp4 {
        muxer: Box<Mp4Mux<Cursor<Vec<u8>>>>,
        video_track: usize,
        audio_track: Option<usize>,
        /// The last video packet, held until the next one gives its duration.
        held: Option<VideoPacket>,
        frame_ms: u32,
        has_cuts: bool,
        clip_length_ms: u64,
    },
    Webm {
        muxer: Box<MkvWriter<Cursor<Vec<u8>>>>,
        audio_track: Option<usize>,
    },
}

/// The muxer and the audio packets still to interleave.
struct Muxing {
    mux: Mux,
    audio: VecDeque<AudioPacket>,
}

impl Muxing {
    #[allow(clippy::too_many_arguments)]
    fn new(
        target: VideoTarget,
        encoder: &VideoEncoder,
        w: u32,
        h: u32,
        fps: f64,
        audio: Option<EncodedAudio>,
        has_cuts: bool,
        clip_length_ms: u64,
    ) -> Result<Muxing, VideoError> {
        let (audio_info, packets) = match audio {
            Some(a) => (Some((a.codec, a.channels)), a.packets),
            None => (None, VecDeque::new()),
        };
        let mux = match target {
            VideoTarget::Vp9Webm => {
                let mut video = TrackSpec::new(TrackKind::Video, "V_VP9");
                video.video_size = Some((w, h));
                video.default_duration_ns = Some((1e9 / fps).round() as u64);
                let mut tracks = vec![video];
                let mut audio_track = None;
                if let Some((AudioCodec::Opus { head, pre_skip }, channels)) = audio_info {
                    let mut spec = TrackSpec::new(TrackKind::Audio, "A_OPUS");
                    spec.codec_private = head;
                    spec.audio = Some((f64::from(OPUS_RATE), u64::from(channels), None));
                    spec.default_duration_ns = Some(20_000_000);
                    spec.codec_delay_ns =
                        u64::from(pre_skip) * 1_000_000_000 / u64::from(OPUS_RATE);
                    spec.seek_pre_roll_ns = 80_000_000;
                    audio_track = Some(tracks.len());
                    tracks.push(spec);
                }
                let options = MuxOptions {
                    doc_type: "webm".into(),
                    writing_app: "CourseCraft".into(),
                    ..MuxOptions::default()
                };
                let muxer =
                    MkvWriter::new(Cursor::new(Vec::new()), tracks, options).map_err(err)?;
                Mux::Webm {
                    muxer: Box::new(muxer),
                    audio_track,
                }
            }
            VideoTarget::H264Mp4 | VideoTarget::Av1Mp4 => {
                let mut options = WriterOptions::new(Brand::Mp4);
                let entry = match encoder {
                    VideoEncoder::H264(enc) => {
                        let avc = AvcConfig::parse(&enc.avcc()).map_err(err)?;
                        SampleEntry::avc(avc, w as u16, h as u16)
                    }
                    VideoEncoder::Av1(enc) => {
                        options.compatible_brands.push(*b"av01");
                        let config = Av1Config::parse(&enc.av1c()).map_err(err)?;
                        SampleEntry::av1(config, w as u16, h as u16)
                    }
                    VideoEncoder::Vp9(_) => {
                        return Err(VideoError("VP9 is written to WebM".to_string()));
                    }
                };
                let mut muxer = Mp4Mux::new(Cursor::new(Vec::new()), options).map_err(err)?;
                let video_track = muxer
                    .add_track(TrackConfig::new(entry, VIDEO_TIMESCALE))
                    .map_err(err)?;
                let mut audio_track = None;
                if let Some((AudioCodec::Aac { asc, rate, priming }, channels)) = audio_info {
                    let entry = SampleEntry::aac(asc, u32::from(channels), rate);
                    let mut config = TrackConfig::new(entry, rate);
                    config.media_start = Some(i64::from(priming));
                    config.roll_distance = Some(-1);
                    audio_track = Some(muxer.add_track(config).map_err(err)?);
                }
                Mux::Mp4 {
                    muxer: Box::new(muxer),
                    video_track,
                    audio_track,
                    held: None,
                    frame_ms: (1000.0 / fps).round().clamp(1.0, 1000.0) as u32,
                    has_cuts,
                    clip_length_ms,
                }
            }
        };
        Ok(Muxing {
            mux,
            audio: packets,
        })
    }

    /// Write the audio packets that start at or before `until_ms` (all with `None`).
    fn audio_until(&mut self, until_ms: Option<u64>) -> Result<(), VideoError> {
        while self
            .audio
            .front()
            .is_some_and(|p| until_ms.is_none_or(|t| p.order_ms <= t))
        {
            let Some(packet) = self.audio.pop_front() else {
                break;
            };
            match &mut self.mux {
                Mux::Mp4 {
                    muxer, audio_track, ..
                } => {
                    if let Some(track) = *audio_track {
                        let sample = WriteSample {
                            data: &packet.data,
                            duration: packet.duration,
                            composition_offset: 0,
                            is_sync: true,
                        };
                        muxer.write_sample(track, sample).map_err(err)?;
                    }
                }
                Mux::Webm { muxer, audio_track } => {
                    if let Some(track) = *audio_track {
                        muxer
                            .write_frame(track, packet.pts_ns, true, &packet.data, None)
                            .map_err(err)?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Write one video packet (with the audio before it).
    fn video(&mut self, packet: VideoPacket) -> Result<(), VideoError> {
        match &mut self.mux {
            Mux::Mp4 { held, .. } => {
                let Some(prev) = held.replace(packet) else {
                    return Ok(());
                };
                let next_pts = held.as_ref().map_or(prev.pts_ms, |p| p.pts_ms);
                let duration =
                    u32::try_from(next_pts.saturating_sub(prev.pts_ms).max(1)).unwrap_or(u32::MAX);
                self.write_mp4_video(&prev, duration)
            }
            Mux::Webm { .. } => {
                self.audio_until(Some(packet.pts_ms))?;
                if let Mux::Webm { muxer, .. } = &mut self.mux {
                    let pts_ns = i64::try_from(packet.pts_ms)
                        .map_err(err)?
                        .saturating_mul(1_000_000);
                    muxer
                        .write_frame(0, pts_ns, packet.key, &packet.data, None)
                        .map_err(err)?;
                }
                Ok(())
            }
        }
    }

    fn write_mp4_video(&mut self, packet: &VideoPacket, duration: u32) -> Result<(), VideoError> {
        self.audio_until(Some(packet.pts_ms))?;
        if let Mux::Mp4 {
            muxer, video_track, ..
        } = &mut self.mux
        {
            let sample = WriteSample {
                data: &packet.data,
                duration,
                composition_offset: 0,
                is_sync: packet.key,
            };
            muxer.write_sample(*video_track, sample).map_err(err)?;
        }
        Ok(())
    }

    /// Write what is left and return the file.
    fn finish(mut self) -> Result<Vec<u8>, VideoError> {
        if let Mux::Mp4 {
            held,
            frame_ms,
            has_cuts,
            clip_length_ms,
            ..
        } = &mut self.mux
            && let Some(last) = held.take()
        {
            let duration = if *has_cuts {
                u32::try_from(clip_length_ms.saturating_sub(last.pts_ms).max(1)).unwrap_or(u32::MAX)
            } else {
                *frame_ms
            };
            self.write_mp4_video(&last, duration)?;
        }
        self.audio_until(None)?;
        match self.mux {
            Mux::Mp4 { muxer, .. } => Ok(muxer.finish_faststart().map_err(err)?.into_inner()),
            Mux::Webm { muxer, .. } => Ok(muxer.finish().map_err(err)?.into_inner()),
        }
    }
}

#[cfg(test)]
#[path = "transcode_tests.rs"]
mod tests;
