//! CourseCraft video (L1): decoding and MP4 writing in pure Rust, the same on every platform.
//!
//! - [`VideoFile`]: the first video track of an MP4/MOV or WebM/MKV file (H.264, HEVC, VP9 or
//!   AV1) as RGBA frames, decoded in order or from a seek.
//! - [`VideoFile::decode_audio`]: a file's whole audio track as 16-bit PCM.
//! - [`mp4::Mp4Writer`]: H.264 video and AAC audio written to an MP4.
//! - [`transcode::transcode`]: a video re-encoded smaller as H.264 or AV1 MP4, or VP9 WebM, with
//!   its audio as AAC or Opus (native builds).
//!
//! The containers and codecs are craft-libs' clean-room crates (`craft-media`, `craft-video`,
//! `craft-audio`), as in DeckCraft; no operating-system media framework is used.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

mod decode;
#[cfg(not(target_arch = "wasm32"))]
pub mod edit;
pub mod mp4;
#[cfg(not(target_arch = "wasm32"))]
pub mod transcode;
mod yuv;

use std::collections::VecDeque;
use std::fs::File;
use std::path::{Path, PathBuf};

use decode::{Codec, Demux, Pic, Track};

/// Maximum decoded width in pixels unless the caller asks for less.
pub const DEFAULT_MAX_WIDTH: u32 = 1280;
/// Reject any side longer than this, from a hostile file.
pub const MAX_DIMENSION: u32 = 8192;
/// Audio is capped at 60 minutes of 16-bit interleaved PCM.
pub const MAX_AUDIO_MS: u64 = 60 * 60 * 1000;

/// Corrupt samples tolerated in a row before decoding gives up.
const MAX_SAMPLE_ERRORS: u32 = 50;

/// Error from the video decoder or writer. Hostile files become `Err`, never a panic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoError(pub String);

impl std::fmt::Display for VideoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "video decode failed: {}", self.0)
    }
}

impl std::error::Error for VideoError {}

impl VideoError {
    /// The error a cancelled long operation (such as a transcode) returns.
    #[must_use]
    pub fn cancelled() -> Self {
        VideoError(CANCELLED.to_string())
    }

    /// Whether this error is [`Self::cancelled`].
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0 == CANCELLED
    }
}

const CANCELLED: &str = "cancelled";

/// One decoded video frame, RGBA with alpha 255.
#[derive(Debug, Clone)]
pub struct VideoFrame {
    /// Presentation time in milliseconds.
    pub pts_ms: u64,
    /// Width in pixels (at most `max_width`).
    pub width: u32,
    /// Height in pixels, aspect preserved.
    pub height: u32,
    /// `width * height * 4` bytes, RGBA, row-major, no row padding.
    pub rgba: Vec<u8>,
}

/// Whole audio track as 16-bit interleaved PCM.
#[derive(Debug, Clone)]
pub struct Pcm {
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Channel count.
    pub channels: u16,
    /// Interleaved signed 16-bit samples.
    pub samples: Vec<i16>,
}

/// Scale `(width, height)` so the width is at most `max_width`, keeping the
/// aspect ratio, rejecting zero or over-`MAX_DIMENSION` dimensions.
fn scaled_size(width: u32, height: u32, max_width: u32) -> Result<(u32, u32), VideoError> {
    if width == 0 || height == 0 {
        return Err(VideoError(format!("empty frame {width}x{height}")));
    }
    if width > MAX_DIMENSION || height > MAX_DIMENSION {
        return Err(VideoError(format!("frame too large {width}x{height}")));
    }
    let max_width = max_width.clamp(1, MAX_DIMENSION);
    if width <= max_width {
        return Ok((width, height));
    }
    // Keep the aspect ratio; round to nearest, at least 1.
    let scale = f64::from(max_width) / f64::from(width);
    let h = (f64::from(height) * scale)
        .round()
        .clamp(1.0, f64::from(MAX_DIMENSION)) as u32;
    Ok((max_width, h))
}

/// A video file open for decoding. `&mut self` methods, so a decoder is only
/// ever used from one thread at a time and can move between threads.
pub struct VideoFile {
    path: PathBuf,
    file: File,
    demux: Demux,
    track: Track,
    codec: Box<dyn Codec>,
    max_width: u32,
    /// Next sample to feed, in decode order.
    next: usize,
    /// Decoded pictures waiting, in presentation order.
    ready: VecDeque<Pic>,
    /// Pictures before this pts (ticks) are dropped, after a seek.
    skip_before: Option<i64>,
    /// Presentation timestamp (ticks) of the last returned frame.
    last_pts: Option<i64>,
    /// Cached last returned frame and the `max_width` used to produce it.
    last_frame: Option<(u32, VideoFrame)>,
    eos: bool,
    errors: u32,
    #[cfg(test)]
    seeks: usize,
    #[cfg(test)]
    samples_fed: usize,
}

impl std::fmt::Debug for VideoFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoFile")
            .field("path", &self.path)
            .field("width", &self.track.width)
            .field("height", &self.track.height)
            .field("duration_ms", &self.track.duration_ms)
            .field("has_audio", &self.track.has_audio)
            .field("max_width", &self.max_width)
            .finish()
    }
}

impl VideoFile {
    /// Open `path` and read its track info. Hostile files error, never panic.
    pub fn open(path: &Path) -> Result<Self, VideoError> {
        let file = File::open(path).map_err(|e| VideoError(format!("{}: {e}", path.display())))?;
        let (demux, track, codec) = decode::open_track(&file)?;
        scaled_size(track.width, track.height, DEFAULT_MAX_WIDTH)?;
        Ok(Self {
            path: path.to_path_buf(),
            file,
            demux,
            track,
            codec,
            max_width: DEFAULT_MAX_WIDTH,
            next: 0,
            ready: VecDeque::new(),
            skip_before: None,
            last_pts: None,
            last_frame: None,
            eos: false,
            errors: 0,
            #[cfg(test)]
            seeks: 0,
            #[cfg(test)]
            samples_fed: 0,
        })
    }

    /// Width in pixels of the video track.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.track.width
    }

    /// Height in pixels of the video track.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.track.height
    }

    /// Duration in milliseconds.
    #[must_use]
    pub fn duration_ms(&self) -> u64 {
        self.track.duration_ms
    }

    /// Whether an audio track exists.
    #[must_use]
    pub fn has_audio(&self) -> bool {
        self.track.has_audio
    }

    /// Cap decoded frames at `max_width` (aspect preserved). Zero becomes 1.
    pub fn set_max_width(&mut self, max_width: u32) {
        self.max_width = max_width.clamp(1, MAX_DIMENSION);
    }

    /// Sequential decode from the current position. A new position is set by
    /// [`Self::seek`]; `None` means end of stream.
    pub fn next_frame(&mut self) -> Result<Option<VideoFrame>, VideoError> {
        self.last_frame = None;
        loop {
            if let Some(pic) = self.ready.pop_front() {
                let pic_pts = pic.pts();
                if self.skip_before.is_some_and(|t| pic_pts < t) {
                    continue;
                }
                self.skip_before = None;
                let frame = self.frame(pic)?;
                self.last_pts = Some(pic_pts);
                return Ok(Some(frame));
            }
            if self.eos {
                return Ok(None);
            }
            let i = self.next;
            let Some(&(pts, _)) = self.track.samples.get(i) else {
                self.eos = true;
                let pics = self.codec.flush();
                self.queue(pics);
                continue;
            };
            self.next += 1;
            #[cfg(test)]
            {
                self.samples_fed += 1;
            }
            let data = self.demux.read(&self.file, i)?;
            match self.codec.decode(&data, pts) {
                Ok(pics) => {
                    self.errors = 0;
                    self.queue(pics);
                }
                Err(e) => {
                    // A corrupt sample loses its picture; many in a row end the stream.
                    self.errors += 1;
                    log::debug!("video sample {i}: {}", e.0);
                    if self.errors > MAX_SAMPLE_ERRORS {
                        return Err(e);
                    }
                }
            }
        }
    }

    fn queue(&mut self, mut pics: Vec<Pic>) {
        pics.sort_by_key(Pic::pts);
        self.ready.extend(pics);
    }

    fn frame(&self, pic: Pic) -> Result<VideoFrame, VideoError> {
        let pts_ms = self.track.ms(pic.pts());
        // The container's quarter turn is applied here, where every frame is decoded, so the
        // size and pixels are upright for every reader. `max_width` caps the displayed width;
        // the coded target is that size turned back.
        let rotation = self.track.rotation % 4;
        let (sw, sh) = (pic.width(), pic.height());
        let (dw, dh) = if rotation % 2 == 1 {
            (sh, sw)
        } else {
            (sw, sh)
        };
        let (w, h) = scaled_size(dw, dh, self.max_width)?;
        let (cw, ch) = if rotation % 2 == 1 { (h, w) } else { (w, h) };
        let (rw, rh, rgba) = pic.into_rgba_sized(cw, ch);
        if rw != cw || rh != ch {
            return Err(VideoError("decoded picture has the wrong size".to_string()));
        }
        let expected = if rotation % 2 == 1 {
            (ch, cw)
        } else {
            (cw, ch)
        };
        let (w, h, rgba) = decode::rotate_rgba(rgba, cw, ch, rotation);
        if (w, h) != expected || rgba.len() != (w as usize) * (h as usize) * 4 {
            return Err(VideoError("decoded picture has the wrong size".to_string()));
        }
        Ok(VideoFrame {
            pts_ms,
            width: w,
            height: h,
            rgba,
        })
    }

    /// Seek to `ms` and reset sequential decoding from there: the next frame is
    /// the one shown at `ms`.
    pub fn seek(&mut self, ms: u64) -> Result<(), VideoError> {
        let ms = ms.min(self.track.duration_ms.saturating_add(1_000_000));
        let target = self.track.ticks(ms);
        // Decoding restarts at the last sync sample at or before the target.
        let start = self
            .track
            .samples
            .iter()
            .enumerate()
            .filter(|(_, (pts, sync))| *sync && *pts <= target)
            .map(|(i, _)| i)
            .next_back()
            .unwrap_or(0);
        self.codec.reset();
        self.ready.clear();
        self.next = start;
        self.eos = false;
        self.errors = 0;
        self.last_pts = None;
        self.last_frame = None;
        #[cfg(test)]
        {
            self.seeks += 1;
        }
        // Keep the frame on screen at `ms`: the one whose pts is the last at or before it.
        self.skip_before = self
            .track
            .samples
            .iter()
            .map(|(pts, _)| *pts)
            .filter(|pts| *pts <= target)
            .max();
        Ok(())
    }

    /// Seek and decode forward to the frame shown at `ms` (one frame tolerance).
    pub fn frame_at(&mut self, ms: u64) -> Result<Option<VideoFrame>, VideoError> {
        // Seeking to exactly the duration lands past the last frame; step
        // back 1 ms so the final frame is returned instead of `None`.
        let ms = if ms >= self.track.duration_ms && self.track.duration_ms > 0 {
            self.track.duration_ms.saturating_sub(1)
        } else {
            ms
        };
        let clamped_ms = ms.min(self.track.duration_ms.saturating_add(1_000_000));
        let target = self.track.ticks(clamped_ms);
        let want_pts = self
            .track
            .samples
            .iter()
            .map(|(pts, _)| *pts)
            .filter(|pts| *pts <= target)
            .max();

        if let Some(want) = want_pts {
            // Case A: same frame as last returned, at matching max_width.
            if self.last_pts == Some(want)
                && let Some((cached_mw, ref frame)) = self.last_frame
                && cached_mw == self.max_width
            {
                return Ok(Some(frame.clone()));
            }
            // Case B: forward within the current GOP without a closer sync sample ahead.
            let has_closer_sync = self
                .track
                .samples
                .get(self.next..)
                .is_some_and(|rest| rest.iter().any(|&(pts, sync)| sync && pts <= want));
            if !self.eos && self.last_pts.is_some_and(|lp| want > lp) && !has_closer_sync {
                self.skip_before = Some(want);
                let frame = self.next_frame()?;
                self.last_frame = frame.as_ref().map(|f| (self.max_width, f.clone()));
                return Ok(frame);
            }
        }

        // Case C: backward jump, fresh stream past a keyframe, eos, or closer sync sample.
        self.seek(ms)?;
        let frame = self.next_frame()?;
        self.last_frame = frame.as_ref().map(|f| (self.max_width, f.clone()));
        Ok(frame)
    }

    /// Decode the whole audio track as 16-bit interleaved PCM, capped at 60
    /// minutes. `None` when a video file has no audio track. Sound that starts
    /// late in the file (an MP4 empty edit, a first Matroska timestamp past the
    /// codec delay) keeps its silence at the front, so frame 0 of the PCM is
    /// file time 0; the encoder delay ordinary AAC and Opus files record is
    /// not presented and adds nothing.
    pub fn decode_audio(path: &Path) -> Result<Option<Pcm>, VideoError> {
        let file = File::open(path).map_err(|e| VideoError(format!("{}: {e}", path.display())))?;
        if decode::has_audio_track(&file) == Some(false) {
            return Ok(None);
        }
        drop(file);
        let bytes =
            std::fs::read(path).map_err(|e| VideoError(format!("{}: {e}", path.display())))?;
        let hint = path.extension().and_then(|e| e.to_str());
        let mut options = craft_audio::DecodeOptions::default();
        // 60 minutes of 48 kHz stereo; a longer or denser track is refused.
        options.max_samples = MAX_AUDIO_MS * 48 * 2;
        let (_, buffer) = craft_audio::decode_with(&bytes, hint, &options)
            .map_err(|e| VideoError(format!("audio: {e}")))?;
        let mut pcm = to_pcm(&buffer);
        prepend_leading_silence(&mut pcm, decode::audio_start_delay_ms(&bytes));
        Ok(Some(pcm))
    }
}

/// How long a file's sound stays silent before its first presented sample, in milliseconds
/// (see [`VideoFile::decode_audio`]). Zero for ordinary files. Bounded by [`MAX_AUDIO_MS`].
#[must_use]
pub fn audio_start_delay_ms(bytes: &[u8]) -> u64 {
    decode::audio_start_delay_ms(bytes)
}

/// Put `delay_ms` of silence at the front of `pcm`, keeping the whole track within
/// [`MAX_AUDIO_MS`] at its own rate. Zero, empty and hostile inputs change nothing beyond
/// the cap.
fn prepend_leading_silence(pcm: &mut Pcm, delay_ms: u64) {
    if delay_ms == 0 || pcm.sample_rate == 0 || pcm.channels == 0 {
        return;
    }
    let channels = usize::from(pcm.channels);
    let rate = u128::from(pcm.sample_rate);
    let cap_frames = u128::from(MAX_AUDIO_MS).saturating_mul(rate) / 1000;
    let have_frames = u128::try_from(pcm.samples.len() / channels).unwrap_or(u128::MAX);
    let room = cap_frames.saturating_sub(have_frames);
    let delay_frames =
        (u128::from(delay_ms.min(MAX_AUDIO_MS)).saturating_mul(rate) / 1000).min(room);
    let delay_frames = usize::try_from(delay_frames).unwrap_or(usize::MAX);
    if delay_frames == 0 {
        return;
    }
    let zeros = delay_frames.saturating_mul(channels);
    let mut samples = vec![0i16; zeros];
    samples.extend_from_slice(&pcm.samples);
    pcm.samples = samples;
}

/// Planar `f32` to interleaved 16-bit, capped at [`MAX_AUDIO_MS`].
fn to_pcm(buffer: &craft_audio::AudioBuffer) -> Pcm {
    let channels = buffer.num_channels().max(1);
    let cap = usize::try_from(MAX_AUDIO_MS.saturating_mul(u64::from(buffer.sample_rate)) / 1000)
        .unwrap_or(usize::MAX);
    let frames = buffer.frames().min(cap);
    let mut samples = Vec::with_capacity(frames.saturating_mul(usize::from(channels)));
    for i in 0..frames {
        for ch in &buffer.channels {
            let v = ch.get(i).copied().unwrap_or(0.0);
            let v = if v.is_finite() {
                v.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            samples.push((v * 32767.0).round() as i16);
        }
    }
    Pcm {
        sample_rate: buffer.sample_rate,
        channels,
        samples,
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod m85_edit_tests;
#[cfg(test)]
mod tests;
