//! Pure destructive video editing (trim, cut, crop, volume, fade) producing a new MP4.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::mp4::{AudioSettings, Mp4Settings, Mp4Writer};
use crate::{MAX_DIMENSION, Pcm, VideoError, VideoFile};

const MAX_EDIT_OPS: usize = 64;
const MAX_DURATION_MS: u64 = 60 * 60 * 1000;
const MAX_GAIN: f32 = 4.0;
const MIN_OUTPUT_SIDE: u32 = 16;
const MAX_OUTPUT_SIDE: u32 = 4096;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Normalised crop rectangle in `0.0..=1.0` source coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoCrop {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// One destructive video edit operation.
#[derive(Debug, Clone, PartialEq)]
pub enum VideoEditOp {
    /// Keep only `[start_ms, end_ms)` and drop everything outside.
    KeepRange { start_ms: u64, end_ms: u64 },
    /// Delete `[start_ms, end_ms)` and splice the remainder together.
    CutRange { start_ms: u64, end_ms: u64 },
    /// Crop frames to `0.0..=1.0` normalised rectangle.
    Crop(VideoCrop),
    /// Multiply audio amplitude by linear `gain` (`0.0..=4.0`), either across
    /// the whole clip (both times `None`) or over `[start_ms, end_ms)`.
    Volume {
        start_ms: Option<u64>,
        end_ms: Option<u64>,
        gain: f32,
    },
    /// Linearly ramp audio gain from `0.0` to `1.0` over `[start_ms, end_ms)`.
    FadeIn { start_ms: u64, end_ms: u64 },
    /// Linearly ramp audio gain from `1.0` to `0.0` over `[start_ms, end_ms)`.
    FadeOut { start_ms: u64, end_ms: u64 },
}

/// Apply `ops` to the video at `input`, returning encoded MP4 bytes.
///
/// Reports progress in `0.0..=1.0` and polls `cancel` between frames,
/// returning [`VideoError::cancelled`] if cancelled.
pub fn apply_video_edits(
    input: &Path,
    ops: &[VideoEditOp],
    progress: &dyn Fn(f32),
    cancel: &dyn Fn() -> bool,
) -> Result<Vec<u8>, VideoError> {
    validate_ops_basic(ops)?;
    if cancel() {
        return Err(VideoError::cancelled());
    }

    let mut file = VideoFile::open(input)?;
    file.set_max_width(MAX_DIMENSION);
    let duration_ms = file.duration_ms();
    if duration_ms == 0 {
        return Err(VideoError("video has zero duration".to_owned()));
    }
    if duration_ms > MAX_DURATION_MS {
        return Err(VideoError(format!(
            "video duration {duration_ms} ms exceeds maximum {MAX_DURATION_MS} ms"
        )));
    }

    let segments = resolve_segments(ops, duration_ms)?;
    let out_duration_ms: u64 = segments.iter().map(|(s, e)| e - s).sum();
    if out_duration_ms == 0 {
        return Err(VideoError("remaining video duration is 0 ms".to_owned()));
    }

    let (src_w, src_h) = (file.width(), file.height());
    let (cx, cy, cw, ch) = resolve_crop(ops, src_w, src_h)?;
    let fps = estimate_fps(file.track.samples.len(), duration_ms);

    progress(0.0);
    if cancel() {
        return Err(VideoError::cancelled());
    }

    let edited_audio = if file.has_audio() {
        prepare_audio(input, ops, cancel)?
    } else {
        None
    };

    if cancel() {
        return Err(VideoError::cancelled());
    }

    let (temp_path, mut writer) = create_temp_writer(Mp4Settings {
        width: cw,
        height: ch,
        fps,
        audio: edited_audio.as_ref().map(|pcm| AudioSettings {
            sample_rate: pcm.sample_rate,
            channels: pcm.channels,
        }),
        video_bitrate_bps: 0,
    })?;

    if let Some(pcm) = edited_audio {
        writer.write_audio(&pcm.samples, 0)?;
    }

    let mut last_out_pts: Option<u64> = None;
    let is_identity_crop = cx == 0 && cy == 0 && cw == src_w && ch == src_h;

    while let Some(frame) = file.next_frame()? {
        if cancel() {
            return Err(VideoError::cancelled());
        }
        let Some(out_pts) = map_pts_to_output(frame.pts_ms, &segments) else {
            continue;
        };
        if last_out_pts.is_some_and(|last| out_pts <= last) {
            continue;
        }
        if is_identity_crop && frame.width == cw && frame.height == ch {
            writer.write_frame(&frame.rgba, out_pts)?;
        } else {
            let cropped = crop_rgba(&frame.rgba, frame.width, frame.height, cx, cy, cw, ch)?;
            writer.write_frame(&cropped, out_pts)?;
        }
        last_out_pts = Some(out_pts);
        let frac = (out_pts as f64 / out_duration_ms.max(1) as f64).clamp(0.0, 0.99) as f32;
        progress(frac);
    }

    if last_out_pts.is_none() {
        return Err(VideoError("no video frames in kept range".to_owned()));
    }

    writer.finish()?;
    let bytes =
        std::fs::read(&temp_path.0).map_err(|e| VideoError(format!("read edited video: {e}")))?;
    drop(temp_path);
    progress(1.0);
    Ok(bytes)
}

struct TempPath(PathBuf);

impl Drop for TempPath {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn create_temp_writer(settings: Mp4Settings) -> Result<(TempPath, Mp4Writer), VideoError> {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    for _ in 0..8 {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("coursecraft-video-edit-{pid}-{nanos}-{seq}.mp4"));
        if path.exists() {
            continue;
        }
        let guard = TempPath(path.clone());
        let writer = Mp4Writer::create(&path, settings)?;
        return Ok((guard, writer));
    }
    Err(VideoError(
        "failed to allocate unique temporary MP4 path".to_owned(),
    ))
}

fn validate_ops_basic(ops: &[VideoEditOp]) -> Result<(), VideoError> {
    if ops.is_empty() {
        return Err(VideoError("no edit operations".to_owned()));
    }
    if ops.len() > MAX_EDIT_OPS {
        return Err(VideoError(format!(
            "too many edit operations ({}, maximum {MAX_EDIT_OPS})",
            ops.len()
        )));
    }
    for (idx, op) in ops.iter().enumerate() {
        match *op {
            VideoEditOp::KeepRange { start_ms, end_ms }
            | VideoEditOp::CutRange { start_ms, end_ms }
            | VideoEditOp::FadeIn { start_ms, end_ms }
            | VideoEditOp::FadeOut { start_ms, end_ms } => {
                if start_ms >= end_ms || end_ms > MAX_DURATION_MS {
                    return Err(VideoError(format!(
                        "edit #{idx} has invalid range {start_ms}..{end_ms} ms"
                    )));
                }
            }
            VideoEditOp::Volume {
                start_ms,
                end_ms,
                gain,
            } => {
                if !gain.is_finite() || !(0.0..=MAX_GAIN).contains(&gain) {
                    return Err(VideoError(format!(
                        "edit #{idx} volume gain {gain} outside 0.0..={MAX_GAIN}"
                    )));
                }
                match (start_ms, end_ms) {
                    (None, None) => {}
                    (Some(s), Some(e)) if s < e && e <= MAX_DURATION_MS => {}
                    _ => {
                        return Err(VideoError(format!(
                            "edit #{idx} has invalid volume time range"
                        )));
                    }
                }
            }
            VideoEditOp::Crop(c) => validate_crop(c, idx)?,
        }
    }
    Ok(())
}

fn validate_crop(c: VideoCrop, idx: usize) -> Result<(), VideoError> {
    let vals = [c.x, c.y, c.w, c.h];
    if !vals.iter().all(|v| v.is_finite()) {
        return Err(VideoError(format!(
            "edit #{idx} crop values must be finite"
        )));
    }
    if !(0.0..=1.0).contains(&c.x)
        || !(0.0..=1.0).contains(&c.y)
        || !(0.0..=1.0).contains(&c.w)
        || !(0.0..=1.0).contains(&c.h)
        || c.w <= 0.0
        || c.h <= 0.0
        || c.x + c.w > 1.000_001
        || c.y + c.h > 1.000_001
    {
        return Err(VideoError(format!(
            "edit #{idx} crop must be a positive window inside 0.0..=1.0"
        )));
    }
    Ok(())
}

fn resolve_segments(ops: &[VideoEditOp], duration_ms: u64) -> Result<Vec<(u64, u64)>, VideoError> {
    let mut segments = vec![(0, duration_ms)];
    for (idx, op) in ops.iter().enumerate() {
        let cur_len: u64 = segments.iter().map(|(s, e)| e - s).sum();
        match *op {
            VideoEditOp::KeepRange { start_ms, end_ms } => {
                if start_ms >= end_ms || end_ms > cur_len {
                    return Err(VideoError(format!(
                        "edit #{idx} keep_range {start_ms}..{end_ms} ms exceeds duration {cur_len} ms"
                    )));
                }
                segments = slice_segments(&segments, start_ms, end_ms);
            }
            VideoEditOp::CutRange { start_ms, end_ms } => {
                if start_ms >= end_ms || end_ms > cur_len {
                    return Err(VideoError(format!(
                        "edit #{idx} cut_range {start_ms}..{end_ms} ms exceeds duration {cur_len} ms"
                    )));
                }
                if end_ms - start_ms >= cur_len {
                    return Err(VideoError(format!(
                        "edit #{idx} cut_range cannot delete the entire clip"
                    )));
                }
                segments = cut_segments(&segments, start_ms, end_ms);
            }
            VideoEditOp::FadeIn { start_ms, end_ms }
            | VideoEditOp::FadeOut { start_ms, end_ms } => {
                if start_ms >= end_ms || end_ms > cur_len {
                    return Err(VideoError(format!(
                        "edit #{idx} fade {start_ms}..{end_ms} ms exceeds duration {cur_len} ms"
                    )));
                }
            }
            VideoEditOp::Volume {
                start_ms: Some(s),
                end_ms: Some(e),
                ..
            } => {
                if s >= e || e > cur_len {
                    return Err(VideoError(format!(
                        "edit #{idx} volume {s}..{e} ms exceeds duration {cur_len} ms"
                    )));
                }
            }
            VideoEditOp::Volume { .. } | VideoEditOp::Crop(_) => {}
        }
    }
    Ok(segments)
}

fn slice_segments(segments: &[(u64, u64)], start_ms: u64, end_ms: u64) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    let mut pos = 0_u64;
    for &(seg_start, seg_end) in segments {
        let len = seg_end - seg_start;
        let ov_start = pos.max(start_ms);
        let ov_end = (pos + len).min(end_ms);
        if ov_start < ov_end {
            out.push((seg_start + (ov_start - pos), seg_start + (ov_end - pos)));
        }
        pos += len;
    }
    out
}

fn cut_segments(segments: &[(u64, u64)], start_ms: u64, end_ms: u64) -> Vec<(u64, u64)> {
    let mut out: Vec<(u64, u64)> = Vec::new();
    let mut pos = 0_u64;
    for &(seg_start, seg_end) in segments {
        let len = seg_end - seg_start;
        let before_end = (pos + len).min(start_ms);
        if pos < before_end {
            push_merged(&mut out, seg_start, seg_start + (before_end - pos));
        }
        let after_start = pos.max(end_ms);
        if after_start < pos + len {
            push_merged(&mut out, seg_start + (after_start - pos), seg_start + len);
        }
        pos += len;
    }
    out
}

fn push_merged(out: &mut Vec<(u64, u64)>, start: u64, end: u64) {
    if let Some((_, prev_end)) = out.last_mut()
        && *prev_end == start
    {
        *prev_end = end;
        return;
    }
    out.push((start, end));
}

fn resolve_crop(
    ops: &[VideoEditOp],
    src_w: u32,
    src_h: u32,
) -> Result<(u32, u32, u32, u32), VideoError> {
    if src_w < MIN_OUTPUT_SIDE || src_h < MIN_OUTPUT_SIDE {
        return Err(VideoError(format!(
            "video {src_w}x{src_h} is too small to edit"
        )));
    }
    let mut acc = VideoCrop {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };
    for op in ops {
        if let VideoEditOp::Crop(c) = *op {
            acc = VideoCrop {
                x: (acc.x + acc.w * c.x).clamp(0.0, 1.0),
                y: (acc.y + acc.h * c.y).clamp(0.0, 1.0),
                w: (acc.w * c.w).clamp(0.0, 1.0),
                h: (acc.h * c.h).clamp(0.0, 1.0),
            };
        }
    }

    let max_w = src_w.min(MAX_OUTPUT_SIDE) & !1;
    let max_h = src_h.min(MAX_OUTPUT_SIDE) & !1;
    if max_w < MIN_OUTPUT_SIDE || max_h < MIN_OUTPUT_SIDE {
        return Err(VideoError(format!(
            "video {src_w}x{src_h} cannot produce even >= 16 px dimensions"
        )));
    }

    let raw_w = (f64::from(acc.w) * f64::from(src_w)).round() as u32;
    let raw_h = (f64::from(acc.h) * f64::from(src_h)).round() as u32;
    let cw = (raw_w & !1).clamp(MIN_OUTPUT_SIDE, max_w);
    let ch = (raw_h & !1).clamp(MIN_OUTPUT_SIDE, max_h);

    let cx = (f64::from(acc.x) * f64::from(src_w))
        .round()
        .clamp(0.0, f64::from(src_w.saturating_sub(cw))) as u32;
    let cy = (f64::from(acc.y) * f64::from(src_h))
        .round()
        .clamp(0.0, f64::from(src_h.saturating_sub(ch))) as u32;
    Ok((cx, cy, cw, ch))
}

fn estimate_fps(sample_count: usize, duration_ms: u64) -> u32 {
    if sample_count == 0 || duration_ms == 0 {
        return 30;
    }
    let fps = (sample_count as f64 * 1000.0) / duration_ms as f64;
    fps.round().clamp(1.0, 60.0) as u32
}

fn map_pts_to_output(pts_ms: u64, segments: &[(u64, u64)]) -> Option<u64> {
    let mut out_offset = 0_u64;
    for &(start, end) in segments {
        if pts_ms >= start && pts_ms < end {
            return Some(out_offset + (pts_ms - start));
        }
        out_offset += end - start;
    }
    None
}

fn crop_rgba(
    rgba: &[u8],
    fw: u32,
    fh: u32,
    cx: u32,
    cy: u32,
    cw: u32,
    ch: u32,
) -> Result<Vec<u8>, VideoError> {
    if cx.saturating_add(cw) > fw || cy.saturating_add(ch) > fh {
        return Err(VideoError(format!(
            "decoded frame {fw}x{fh} is smaller than crop {cw}x{ch} at ({cx}, {cy})"
        )));
    }
    let stride = (fw as usize).saturating_mul(4);
    let row_bytes = (cw as usize).saturating_mul(4);
    let x_off = (cx as usize).saturating_mul(4);
    let mut out = Vec::with_capacity(row_bytes.saturating_mul(ch as usize));
    for row in 0..(ch as usize) {
        let start = ((cy as usize) + row)
            .saturating_mul(stride)
            .saturating_add(x_off);
        let end = start.saturating_add(row_bytes);
        let slice = rgba
            .get(start..end)
            .ok_or_else(|| VideoError("decoded frame buffer out of bounds".to_owned()))?;
        out.extend_from_slice(slice);
    }
    Ok(out)
}

fn prepare_audio(
    input: &Path,
    ops: &[VideoEditOp],
    cancel: &dyn Fn() -> bool,
) -> Result<Option<Pcm>, VideoError> {
    let Some(src) = VideoFile::decode_audio(input)? else {
        return Ok(None);
    };
    if cancel() {
        return Err(VideoError::cancelled());
    }
    if src.samples.is_empty() || src.sample_rate == 0 || src.channels == 0 {
        return Ok(None);
    }

    let mut pcm = normalise_audio_for_aac(src);
    apply_audio_ops(&mut pcm, ops);
    if pcm.samples.is_empty() {
        return Ok(None);
    }
    Ok(Some(pcm))
}

fn normalise_audio_for_aac(mut pcm: Pcm) -> Pcm {
    if pcm.channels > 2 {
        let in_ch = usize::from(pcm.channels);
        let frames = pcm.samples.len() / in_ch;
        let mut mono = Vec::with_capacity(frames);
        for frame in pcm.samples.chunks_exact(in_ch) {
            let sum: i32 = frame.iter().map(|&s| i32::from(s)).sum();
            let avg = (sum / i32::try_from(in_ch).unwrap_or(1))
                .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
            mono.push(avg);
        }
        pcm.samples = mono;
        pcm.channels = 1;
    }
    if !(8000..=96_000).contains(&pcm.sample_rate) {
        pcm = resample_linear(&pcm, 48_000);
    }
    pcm
}

fn resample_linear(pcm: &Pcm, target_rate: u32) -> Pcm {
    let ch = usize::from(pcm.channels.max(1));
    let in_frames = pcm.samples.len() / ch;
    if in_frames == 0 || pcm.sample_rate == 0 {
        return Pcm {
            sample_rate: target_rate,
            channels: pcm.channels,
            samples: Vec::new(),
        };
    }
    let out_frames = ((in_frames as u128 * u128::from(target_rate)) / u128::from(pcm.sample_rate))
        .max(1) as usize;
    let step = f64::from(pcm.sample_rate) / f64::from(target_rate);
    let mut out = Vec::with_capacity(out_frames.saturating_mul(ch));
    for i in 0..out_frames {
        let pos = i as f64 * step;
        let idx = (pos.floor() as usize).min(in_frames - 1);
        let next = (idx + 1).min(in_frames - 1);
        let frac = pos - pos.floor();
        for c in 0..ch {
            let a = f64::from(pcm.samples[idx * ch + c]);
            let b = f64::from(pcm.samples[next * ch + c]);
            let val = (a + (b - a) * frac)
                .round()
                .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16;
            out.push(val);
        }
    }
    Pcm {
        sample_rate: target_rate,
        channels: pcm.channels,
        samples: out,
    }
}

fn apply_audio_ops(pcm: &mut Pcm, ops: &[VideoEditOp]) {
    let ch = usize::from(pcm.channels);
    if ch == 0 {
        pcm.samples.clear();
        return;
    }
    pcm.samples.truncate((pcm.samples.len() / ch) * ch);
    for op in ops {
        if pcm.samples.is_empty() {
            return;
        }
        apply_one_audio_op(pcm, ch, op);
    }
}

fn apply_one_audio_op(pcm: &mut Pcm, ch: usize, op: &VideoEditOp) {
    let total_frames = pcm.samples.len() / ch;
    match *op {
        VideoEditOp::KeepRange { start_ms, end_ms } => {
            let start = ms_to_frame(start_ms, pcm.sample_rate).min(total_frames);
            let end = ms_to_frame(end_ms, pcm.sample_rate).min(total_frames);
            if start >= end {
                pcm.samples.clear();
            } else {
                pcm.samples = pcm.samples[start * ch..end * ch].to_vec();
            }
        }
        VideoEditOp::CutRange { start_ms, end_ms } => {
            let start = ms_to_frame(start_ms, pcm.sample_rate).min(total_frames);
            let end = ms_to_frame(end_ms, pcm.sample_rate).min(total_frames);
            if start < end {
                pcm.samples.drain(start * ch..end * ch);
            }
        }
        VideoEditOp::Volume {
            start_ms,
            end_ms,
            gain,
        } => apply_pcm_volume(pcm, ch, start_ms, end_ms, gain),
        VideoEditOp::FadeIn { start_ms, end_ms } => {
            let start = ms_to_frame(start_ms, pcm.sample_rate).min(total_frames);
            let end = ms_to_frame(end_ms, pcm.sample_rate).min(total_frames);
            apply_pcm_fade(&mut pcm.samples, ch, start, end, true);
        }
        VideoEditOp::FadeOut { start_ms, end_ms } => {
            let start = ms_to_frame(start_ms, pcm.sample_rate).min(total_frames);
            let end = ms_to_frame(end_ms, pcm.sample_rate).min(total_frames);
            apply_pcm_fade(&mut pcm.samples, ch, start, end, false);
        }
        VideoEditOp::Crop(_) => {}
    }
}

fn apply_pcm_volume(
    pcm: &mut Pcm,
    ch: usize,
    start_ms: Option<u64>,
    end_ms: Option<u64>,
    gain: f32,
) {
    let total_frames = pcm.samples.len() / ch;
    let (start, end) = match (start_ms, end_ms) {
        (None, None) => (0, total_frames),
        (Some(s), Some(e)) => (
            ms_to_frame(s, pcm.sample_rate).min(total_frames),
            ms_to_frame(e, pcm.sample_rate).min(total_frames),
        ),
        _ => return,
    };
    if start >= end {
        return;
    }
    for sample in &mut pcm.samples[start * ch..end * ch] {
        let scaled = (f32::from(*sample) * gain)
            .round()
            .clamp(f32::from(i16::MIN), f32::from(i16::MAX));
        *sample = scaled as i16;
    }
}

fn apply_pcm_fade(samples: &mut [i16], channels: usize, start: usize, end: usize, fade_in: bool) {
    if start >= end {
        return;
    }
    let len = end - start;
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
            let scaled = (f32::from(*sample) * gain)
                .round()
                .clamp(f32::from(i16::MIN), f32::from(i16::MAX));
            *sample = scaled as i16;
        }
    }
}

fn ms_to_frame(ms: u64, sample_rate: u32) -> usize {
    let frames = (u128::from(ms).saturating_mul(u128::from(sample_rate))) / 1000;
    usize::try_from(frames).unwrap_or(usize::MAX)
}
