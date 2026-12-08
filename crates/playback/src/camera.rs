//! Desktop webcam capture and H.264 + AAC MP4 recording encoder (L2).
//!
//! Because builds run offline (`CARGO_NET_OFFLINE=true`) with `unsafe_code = "forbid"`,
//! the default desktop camera backend ([`open_camera`]) invokes `ffmpeg` as a separate
//! subprocess (never linked) and reads raw RGBA frames from its stdout pipe. Once online,
//! a native Rust camera crate can implement [`CameraBackend`] directly behind this trait.
//!
//! Recorded frames stream directly into [`WebcamEncoder`] (wrapping
//! [`coursecraft_video::mp4::Mp4Writer`]) so memory remains bounded even for a 30-minute take.
//! Wasm compiles this module out.

use std::ffi::OsString;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub use coursecraft_video::mp4::AudioSettings;
use coursecraft_video::mp4::{Mp4Settings, Mp4Writer};

use crate::record::{Recording, downmix_to_mono};

/// Longest webcam take kept, in milliseconds (30 minutes).
pub const MAX_WEBCAM_MS: u64 = 30 * 60 * 1000;
/// Maximum encoded webcam frame width in pixels.
pub const MAX_WEBCAM_WIDTH: u32 = 1920;
/// Maximum encoded webcam frame height in pixels.
pub const MAX_WEBCAM_HEIGHT: u32 = 1080;
/// Default webcam capture frame rate in frames per second.
pub const DEFAULT_WEBCAM_FPS: u32 = 30;
/// Maximum number of cameras returned when enumerating devices.
pub const MAX_CAMERA_LIST: usize = 64;

const CAPTURE_WIDTH: u32 = 1280;
const CAPTURE_HEIGHT: u32 = 720;
const DEVICE_QUERY_TIMEOUT: Duration = Duration::from_secs(2);
const STARTUP_GRACE: Duration = Duration::from_millis(300);
const MAX_STDERR_BYTES: usize = 256 * 1024;
const MAX_LIST_LINES: usize = 4096;
const MAX_DEVICE_NAME_CHARS: usize = 200;
const MAX_DEVICE_ID_BYTES: usize = 256;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// One discovered camera device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraInfo {
    /// Backend-specific device identifier passed to [`open_camera`].
    pub id: String,
    /// Human-readable device name for the picker UI.
    pub name: String,
}

/// One captured RGBA video frame from a camera.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraFrame {
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// `width * height * 4` RGBA8 bytes, row-major.
    pub rgba: Vec<u8>,
    /// Presentation timestamp in milliseconds.
    pub pts_ms: u64,
}

/// Why opening, capturing from, or encoding a webcam failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CameraError {
    /// No camera is connected or available.
    NoCamera,
    /// The operating system denied camera access.
    AccessDenied,
    /// The external capture tool (`ffmpeg`) is not installed.
    BackendUnavailable(String),
    /// The requested camera could not be found or opened.
    Device(String),
    /// A capture stream error occurred.
    Stream(String),
    /// Encoding the recorded video failed.
    Encode(String),
    /// Stopped before any video frames were captured.
    Empty,
}

impl std::fmt::Display for CameraError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoCamera => write!(f, "No camera found"),
            Self::AccessDenied => write!(
                f,
                "Camera access was denied. Allow camera access in your system settings and try again."
            ),
            Self::BackendUnavailable(msg) => write!(f, "{msg}"),
            Self::Device(msg) => write!(f, "Camera error: {msg}"),
            Self::Stream(msg) => write!(f, "Camera stream error: {msg}"),
            Self::Encode(msg) => write!(f, "Video encoding error: {msg}"),
            Self::Empty => write!(f, "No video frames were captured"),
        }
    }
}

impl std::error::Error for CameraError {}

/// Live camera preview and recording controller.
///
/// Recording streams directly into [`WebcamEncoder`] on the capture thread so
/// memory remains bounded for takes up to [`MAX_WEBCAM_MS`], returning the
/// finished MP4 bytes from [`CameraBackend::stop_recording`].
pub trait CameraBackend: Send {
    /// Newest preview frame for the UI texture, if one has arrived.
    fn latest_frame(&self) -> Option<CameraFrame>;
    /// Begin recording frames into an MP4 take with an optional AAC audio track.
    fn start_recording_with_audio(
        &mut self,
        audio: Option<AudioSettings>,
    ) -> Result<(), CameraError>;
    /// Begin recording video-only frames into an MP4 take.
    fn start_recording(&mut self) -> Result<(), CameraError> {
        self.start_recording_with_audio(None)
    }
    /// Whether a recording is currently active.
    fn is_recording(&self) -> bool;
    /// Recorded duration so far in milliseconds.
    fn elapsed_ms(&self) -> u64;
    /// Whether the recording hit [`MAX_WEBCAM_MS`] and stopped accepting frames.
    fn truncated(&self) -> bool;
    /// Stop recording, muxing an optional microphone [`Recording`], and return
    /// the encoded MP4 bytes.
    fn stop_recording_with_audio(
        &mut self,
        audio: Option<&Recording>,
    ) -> Result<Vec<u8>, CameraError>;
    /// Stop recording and return the encoded MP4 bytes without microphone audio.
    fn stop_recording(&mut self) -> Result<Vec<u8>, CameraError> {
        self.stop_recording_with_audio(None)
    }
    /// Stop camera preview and clean up the background thread and process.
    fn stop(self: Box<Self>);
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Incremental H.264 + optional AAC MP4 encoder backed by a temporary file.
pub struct WebcamEncoder {
    width: u32,
    height: u32,
    audio: Option<AudioSettings>,
    writer: Option<Mp4Writer>,
    temp_path: TempFileGuard,
    last_video_pts: Option<u64>,
    last_audio_pts: Option<u64>,
    frame_count: u64,
    truncated: bool,
}

impl WebcamEncoder {
    /// Create an encoder whose dimensions are clamped to even `16..=1920` ×
    /// `16..=1080` and frame rate to `1..=60`.
    pub fn new(
        width: u32,
        height: u32,
        fps: u32,
        audio: Option<AudioSettings>,
    ) -> Result<Self, CameraError> {
        let width = clamp_even(width, 16, MAX_WEBCAM_WIDTH);
        let height = clamp_even(height, 16, MAX_WEBCAM_HEIGHT);
        let fps = fps.clamp(1, 60);
        let audio = audio.map(|a| AudioSettings {
            sample_rate: a.sample_rate.clamp(8000, 96_000),
            channels: a.channels.clamp(1, 2),
        });
        let settings = Mp4Settings {
            width,
            height,
            fps,
            audio,
            video_bitrate_bps: 0,
        };
        let (temp_path, writer) = create_temp_writer(settings)?;
        Ok(Self {
            width,
            height,
            audio,
            writer: Some(writer),
            temp_path,
            last_video_pts: None,
            last_audio_pts: None,
            frame_count: 0,
            truncated: false,
        })
    }

    /// Output video width in pixels (even, `16..=MAX_WEBCAM_WIDTH`).
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Output video height in pixels (even, `16..=MAX_WEBCAM_HEIGHT`).
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Whether [`MAX_WEBCAM_MS`] was exceeded and further frames were dropped.
    #[must_use]
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// Configured AAC audio track settings, if any.
    #[must_use]
    pub fn audio_settings(&self) -> Option<AudioSettings> {
        self.audio
    }

    /// Encode one RGBA frame.
    ///
    /// Returns `Ok(false)` when `frame.pts_ms > MAX_WEBCAM_MS` (marking
    /// `truncated`). Frames whose dimensions differ from the encoder's clamped
    /// size are scaled cleanly in pure Rust. Non-increasing timestamps are
    /// skipped without error.
    pub fn push_frame(&mut self, frame: &CameraFrame) -> Result<bool, CameraError> {
        if self.truncated || frame.pts_ms > MAX_WEBCAM_MS {
            self.truncated = true;
            return Ok(false);
        }
        if frame.width == 0 || frame.height == 0 {
            return Err(CameraError::Encode("empty camera frame".to_owned()));
        }
        let expected_len = usize::try_from(frame.width)
            .ok()
            .and_then(|w| {
                usize::try_from(frame.height)
                    .ok()
                    .and_then(|h| w.checked_mul(h))
            })
            .and_then(|px| px.checked_mul(4));
        if expected_len != Some(frame.rgba.len()) {
            return Err(CameraError::Encode(format!(
                "frame buffer size {} does not match {}x{} RGBA",
                frame.rgba.len(),
                frame.width,
                frame.height
            )));
        }
        if self.last_video_pts.is_some_and(|last| frame.pts_ms <= last) {
            return Ok(true);
        }
        let scaled;
        let rgba: &[u8] = if frame.width == self.width && frame.height == self.height {
            &frame.rgba
        } else {
            scaled = scale_rgba(
                &frame.rgba,
                frame.width as usize,
                frame.height as usize,
                self.width as usize,
                self.height as usize,
            );
            &scaled
        };
        let writer = self
            .writer
            .as_mut()
            .ok_or_else(|| CameraError::Encode("encoder already finished".to_owned()))?;
        writer
            .write_frame(rgba, frame.pts_ms)
            .map_err(|e| CameraError::Encode(e.to_string()))?;
        self.last_video_pts = Some(frame.pts_ms);
        self.frame_count = self.frame_count.saturating_add(1);
        Ok(true)
    }

    /// Append interleaved 16-bit PCM audio, truncating past [`MAX_WEBCAM_MS`].
    pub fn push_audio(&mut self, samples: &[i16], pts_ms: u64) -> Result<(), CameraError> {
        let Some(cfg) = self.audio else {
            return Err(CameraError::Encode(
                "encoder was created without an audio track".to_owned(),
            ));
        };
        if samples.is_empty() || pts_ms >= MAX_WEBCAM_MS {
            return Ok(());
        }
        let channels = usize::from(cfg.channels);
        let usable = (samples.len() / channels) * channels;
        if usable == 0 {
            return Ok(());
        }
        let remaining_ms = MAX_WEBCAM_MS.saturating_sub(pts_ms);
        let max_frames = remaining_ms.saturating_mul(u64::from(cfg.sample_rate)) / 1000;
        let max_samples =
            usize::try_from(max_frames.saturating_mul(channels as u64)).unwrap_or(usize::MAX);
        let capped_len = usable.min(max_samples);
        if capped_len == 0 {
            return Ok(());
        }
        // Write in 1-second slices to bound Mp4Writer's temporary planar buffer.
        let chunk_samples = (cfg.sample_rate as usize)
            .saturating_mul(channels)
            .max(channels);
        let mut offset = 0usize;
        let mut cur_pts = pts_ms;
        while offset < capped_len {
            let end = offset.saturating_add(chunk_samples).min(capped_len);
            let effective_pts = match self.last_audio_pts {
                Some(last) if cur_pts <= last => last.saturating_add(1),
                _ => cur_pts,
            };
            if effective_pts >= MAX_WEBCAM_MS {
                break;
            }
            let writer = self
                .writer
                .as_mut()
                .ok_or_else(|| CameraError::Encode("encoder already finished".to_owned()))?;
            writer
                .write_audio(&samples[offset..end], effective_pts)
                .map_err(|e| CameraError::Encode(e.to_string()))?;
            self.last_audio_pts = Some(effective_pts);
            let frames_written = (end - offset) / channels;
            let delta_ms =
                (frames_written as u64).saturating_mul(1000) / u64::from(cfg.sample_rate);
            cur_pts = effective_pts.saturating_add(delta_ms.max(1));
            offset = end;
        }
        Ok(())
    }

    /// Normalize a microphone [`Recording`] to match this encoder's configured
    /// [`AudioSettings`] (channel layout and sample rate) and append it at
    /// `pts_ms`, truncating past [`MAX_WEBCAM_MS`].
    pub fn push_recording(
        &mut self,
        recording: &Recording,
        pts_ms: u64,
    ) -> Result<(), CameraError> {
        let Some(cfg) = self.audio else {
            return Err(CameraError::Encode(
                "encoder was created without an audio track".to_owned(),
            ));
        };
        let normalized = normalize_audio_for_settings(recording, cfg);
        if normalized.is_empty() {
            return Ok(());
        }
        self.push_audio(&normalized, pts_ms)
    }

    /// Finalise the MP4 container and return its bytes.
    pub fn finish(mut self) -> Result<Vec<u8>, CameraError> {
        if self.frame_count == 0 {
            return Err(CameraError::Empty);
        }
        if let Some(cfg) = self.audio
            && self.last_audio_pts.is_none()
        {
            // Keep the configured AAC track valid for all MP4 demuxers when no
            // microphone samples arrived (e.g. muted or empty mic take).
            let silence = vec![0i16; 1024 * usize::from(cfg.channels)];
            self.push_audio(&silence, 0)?;
        }
        let writer = self
            .writer
            .take()
            .ok_or_else(|| CameraError::Encode("encoder already finished".to_owned()))?;
        writer
            .finish()
            .map_err(|e| CameraError::Encode(e.to_string()))?;
        std::fs::read(&self.temp_path.0).map_err(|e| CameraError::Encode(e.to_string()))
    }

    /// Encode a sequence of frames and optional microphone [`Recording`] into MP4 bytes.
    pub fn encode_take(
        frames: &[CameraFrame],
        audio: Option<&Recording>,
        fps: u32,
    ) -> Result<Vec<u8>, CameraError> {
        encode_take(frames, audio, fps)
    }
}

/// Encode a sequence of frames and optional microphone [`Recording`] into MP4 bytes.
pub fn encode_take(
    frames: &[CameraFrame],
    audio: Option<&Recording>,
    fps: u32,
) -> Result<Vec<u8>, CameraError> {
    let Some(first) = frames.first() else {
        return Err(CameraError::Empty);
    };
    if first.width == 0 || first.height == 0 {
        return Err(CameraError::Encode("empty camera frame".to_owned()));
    }
    let prepared_audio = prepare_recording_audio(audio);
    let audio_settings = prepared_audio.as_ref().map(|rec| AudioSettings {
        sample_rate: rec.sample_rate,
        channels: rec.channels,
    });
    let mut encoder = WebcamEncoder::new(first.width, first.height, fps, audio_settings)?;
    if let Some(rec) = prepared_audio.as_ref() {
        encoder.push_audio(&rec.samples, 0)?;
    }
    for frame in frames {
        if !encoder.push_frame(frame)? {
            break;
        }
    }
    encoder.finish()
}

fn prepare_recording_audio(audio: Option<&Recording>) -> Option<Recording> {
    let rec = audio?;
    if rec.samples.is_empty() || rec.sample_rate == 0 || rec.channels == 0 {
        return None;
    }
    let mut normalized = if rec.channels > 2 {
        downmix_to_mono(rec)
    } else {
        rec.clone()
    };
    normalized.sample_rate = normalized.sample_rate.clamp(8000, 96_000);
    let ch = usize::from(normalized.channels);
    let usable = (normalized.samples.len() / ch) * ch;
    normalized.samples.truncate(usable);
    if normalized.samples.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

/// Normalize a microphone [`Recording`] to match `target` channel count (1 or 2)
/// and sample rate, truncating to whole frames and capping at [`MAX_WEBCAM_MS`].
pub(crate) fn normalize_audio_for_settings(rec: &Recording, target: AudioSettings) -> Vec<i16> {
    if rec.samples.is_empty()
        || rec.sample_rate == 0
        || rec.channels == 0
        || target.sample_rate == 0
        || !(1..=2).contains(&target.channels)
    {
        return Vec::new();
    }
    let src_ch = usize::from(rec.channels);
    let dst_ch = usize::from(target.channels);
    let max_src_frames =
        usize::try_from(MAX_WEBCAM_MS.saturating_mul(u64::from(rec.sample_rate)) / 1000)
            .unwrap_or(usize::MAX);
    let src_frames = (rec.samples.len() / src_ch).min(max_src_frames);
    if src_frames == 0 {
        return Vec::new();
    }
    let channel_matched: Vec<i16> = match (src_ch, dst_ch) {
        (s, d) if s == d => rec.samples[..src_frames * src_ch].to_vec(),
        (_, 1) => {
            let mut mono = downmix_to_mono(rec).samples;
            mono.truncate(src_frames);
            mono
        }
        (1, 2) => {
            let mut stereo = Vec::with_capacity(src_frames.saturating_mul(2));
            for &s in &rec.samples[..src_frames] {
                stereo.push(s);
                stereo.push(s);
            }
            stereo
        }
        (_, 2) => {
            let mut mono = downmix_to_mono(rec).samples;
            mono.truncate(src_frames);
            let mut stereo = Vec::with_capacity(mono.len().saturating_mul(2));
            for s in mono {
                stereo.push(s);
                stereo.push(s);
            }
            stereo
        }
        _ => return Vec::new(),
    };
    if rec.sample_rate == target.sample_rate {
        return channel_matched;
    }
    resample_pcm(
        &channel_matched,
        dst_ch,
        rec.sample_rate,
        target.sample_rate,
    )
}

fn resample_pcm(samples: &[i16], channels: usize, src_rate: u32, dst_rate: u32) -> Vec<i16> {
    if samples.is_empty() || channels == 0 || src_rate == 0 || dst_rate == 0 {
        return Vec::new();
    }
    let src_frames = samples.len() / channels;
    if src_frames == 0 {
        return Vec::new();
    }
    let max_dst_frames = usize::try_from(MAX_WEBCAM_MS.saturating_mul(u64::from(dst_rate)) / 1000)
        .unwrap_or(usize::MAX);
    let dst_frames_u128 =
        (u128::from(src_frames as u64) * u128::from(dst_rate)) / u128::from(src_rate);
    let dst_frames = usize::try_from(dst_frames_u128)
        .unwrap_or(usize::MAX)
        .min(max_dst_frames);
    if dst_frames == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(dst_frames.saturating_mul(channels));
    let last_src = src_frames.saturating_sub(1);
    for i in 0..dst_frames {
        let pos_num = u128::from(i as u64) * u128::from(src_rate);
        let idx = usize::try_from(pos_num / u128::from(dst_rate))
            .unwrap_or(last_src)
            .min(last_src);
        let next = idx.saturating_add(1).min(last_src);
        let frac = (pos_num % u128::from(dst_rate)) as f64 / f64::from(dst_rate);
        let base_a = idx.saturating_mul(channels);
        let base_b = next.saturating_mul(channels);
        for ch in 0..channels {
            let a = f64::from(samples.get(base_a + ch).copied().unwrap_or(0));
            let b = f64::from(samples.get(base_b + ch).copied().unwrap_or(0));
            let val = (a + (b - a) * frac)
                .round()
                .clamp(f64::from(i16::MIN), f64::from(i16::MAX));
            out.push(val as i16);
        }
    }
    out
}

fn clamp_even(value: u32, min: u32, max: u32) -> u32 {
    let clamped = value.clamp(min, max);
    let even = clamped & !1;
    even.max(min)
}

fn create_temp_writer(settings: Mp4Settings) -> Result<(TempFileGuard, Mp4Writer), CameraError> {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    for _ in 0..16 {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("coursecraft-webcam-{pid}-{nanos}-{seq}.mp4"));
        if path.exists() {
            continue;
        }
        let guard = TempFileGuard(path.clone());
        let writer =
            Mp4Writer::create(&path, settings).map_err(|e| CameraError::Encode(e.to_string()))?;
        return Ok((guard, writer));
    }
    Err(CameraError::Encode(
        "failed to allocate temporary webcam MP4 file".to_owned(),
    ))
}

/// Resize tightly packed RGBA8 from `sw`×`sh` to `dw`×`dh` by box averaging
/// (or repeating pixels along axes that grow).
fn scale_rgba(rgba: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    if dw == 0 || dh == 0 || sw == 0 || sh == 0 || rgba.len() < sw * sh * 4 {
        return Vec::new();
    }
    if sw == dw && sh == dh {
        return rgba.to_vec();
    }
    let mut out = vec![0u8; dw * dh * 4];
    let x_spans: Vec<(usize, usize)> = (0..dw).map(|dx| axis_span(dx, sw, dw)).collect();
    for dy in 0..dh {
        let (y0, y1) = axis_span(dy, sh, dh);
        for (dx, &(x0, x1)) in x_spans.iter().enumerate() {
            let avg = average_block(rgba, sw, x0, x1, y0, y1);
            let o = (dy * dw + dx) * 4;
            if let Some(dst) = out.get_mut(o..o + 4) {
                dst.copy_from_slice(&avg);
            }
        }
    }
    out
}

fn axis_span(dst_idx: usize, src_len: usize, dst_len: usize) -> (usize, usize) {
    let start = ((dst_idx as u128 * src_len as u128) / dst_len as u128) as usize;
    let next = (((dst_idx + 1) as u128 * src_len as u128) / dst_len as u128) as usize;
    let end = next.max(start + 1).min(src_len);
    (start.min(src_len.saturating_sub(1)), end)
}

fn average_block(rgba: &[u8], sw: usize, x0: usize, x1: usize, y0: usize, y1: usize) -> [u8; 4] {
    let mut sum = [0u64; 4];
    let mut count = 0u64;
    for y in y0..y1 {
        let row = y * sw * 4;
        for x in x0..x1 {
            let idx = row + x * 4;
            if let Some(px) = rgba.get(idx..idx + 4) {
                sum[0] += u64::from(px[0]);
                sum[1] += u64::from(px[1]);
                sum[2] += u64::from(px[2]);
                sum[3] += u64::from(px[3]);
                count += 1;
            }
        }
    }
    let count = count.max(1);
    [
        ((sum[0] + count / 2) / count) as u8,
        ((sum[1] + count / 2) / count) as u8,
        ((sum[2] + count / 2) / count) as u8,
        ((sum[3] + count / 2) / count) as u8,
    ]
}

/// Locate the `ffmpeg` binary on `PATH` (or standard macOS Homebrew prefixes).
#[must_use]
pub fn find_ffmpeg() -> Option<PathBuf> {
    let bin = if cfg!(target_os = "windows") {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    if let Some(path_env) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let candidate = dir.join(bin);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    if cfg!(target_os = "macos") {
        for dir in ["/opt/homebrew/bin", "/usr/local/bin"] {
            let candidate = Path::new(dir).join(bin);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Parse `ffmpeg -hide_banner -f avfoundation -list_devices true -i ""` stderr output.
#[must_use]
pub fn parse_avfoundation_devices(output: &str) -> Vec<CameraInfo> {
    let mut devices = Vec::new();
    let mut in_video = false;
    for line in output.lines().take(MAX_LIST_LINES) {
        if line.contains("AVFoundation video devices:") {
            in_video = true;
            continue;
        }
        if line.contains("AVFoundation audio devices:") {
            break;
        }
        if !in_video {
            continue;
        }
        let Some((id, rest)) = extract_bracket_index(line) else {
            continue;
        };
        let Some(name) = sanitize_device_name(rest) else {
            continue;
        };
        if devices.iter().any(|d: &CameraInfo| d.id == id) {
            continue;
        }
        devices.push(CameraInfo {
            id: id.to_owned(),
            name,
        });
        if devices.len() >= MAX_CAMERA_LIST {
            break;
        }
    }
    devices
}

fn extract_bracket_index(line: &str) -> Option<(&str, &str)> {
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let after_open = &rest[open + 1..];
        let close = after_open.find(']')?;
        let inside = &after_open[..close];
        let after = &after_open[close + 1..];
        if !inside.is_empty() && inside.bytes().all(|b| b.is_ascii_digit()) {
            return Some((inside, after));
        }
        rest = after;
    }
    None
}

/// Parse `ffmpeg -hide_banner -f dshow -list_devices true -i dummy` stderr output.
#[must_use]
pub fn parse_dshow_devices(output: &str) -> Vec<CameraInfo> {
    let mut devices = Vec::new();
    let mut in_video = false;
    for line in output.lines().take(MAX_LIST_LINES) {
        if line.contains("DirectShow video devices") {
            in_video = true;
            continue;
        }
        if line.contains("DirectShow audio devices") {
            break;
        }
        if line.contains("Alternative name") {
            continue;
        }
        let Some((raw_name, suffix)) = extract_quoted_name(line) else {
            continue;
        };
        if suffix.contains("(audio)") || suffix.contains("(none)") {
            continue;
        }
        if !suffix.contains("(video)") && !in_video {
            continue;
        }
        let Some(name) = sanitize_device_name(raw_name) else {
            continue;
        };
        if devices.iter().any(|d: &CameraInfo| d.id == name) {
            continue;
        }
        devices.push(CameraInfo {
            id: name.clone(),
            name,
        });
        if devices.len() >= MAX_CAMERA_LIST {
            break;
        }
    }
    devices
}

fn extract_quoted_name(line: &str) -> Option<(&str, &str)> {
    let start = line.find('"')?;
    let rest = &line[start + 1..];
    let end = rest.find('"')?;
    Some((&rest[..end], &rest[end + 1..]))
}

fn sanitize_device_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    Some(trimmed.chars().take(MAX_DEVICE_NAME_CHARS).collect())
}

/// Enumerate available cameras on this computer, returning an empty list if none
/// are found or `ffmpeg` is missing. Never blocks longer than 2 seconds.
#[must_use]
pub fn list_cameras() -> Vec<CameraInfo> {
    let (tx, rx) = std::sync::mpsc::channel::<Vec<CameraInfo>>();
    std::thread::spawn(move || {
        let cameras = list_cameras_inner();
        let _ = tx.send(cameras);
    });
    rx.recv_timeout(DEVICE_QUERY_TIMEOUT).unwrap_or_default()
}

fn list_cameras_inner() -> Vec<CameraInfo> {
    if cfg!(target_os = "linux") {
        return list_linux_v4l2();
    }
    let Some(ffmpeg) = find_ffmpeg() else {
        return Vec::new();
    };
    let args: Vec<OsString> = if cfg!(target_os = "macos") {
        [
            "-hide_banner",
            "-f",
            "avfoundation",
            "-list_devices",
            "true",
            "-i",
            "",
        ]
        .iter()
        .map(OsString::from)
        .collect()
    } else if cfg!(target_os = "windows") {
        [
            "-hide_banner",
            "-f",
            "dshow",
            "-list_devices",
            "true",
            "-i",
            "dummy",
        ]
        .iter()
        .map(OsString::from)
        .collect()
    } else {
        return Vec::new();
    };
    let stderr = run_capture_stderr(&ffmpeg, &args);
    if cfg!(target_os = "macos") {
        parse_avfoundation_devices(&stderr)
    } else {
        parse_dshow_devices(&stderr)
    }
}

fn list_linux_v4l2() -> Vec<CameraInfo> {
    let Ok(entries) = std::fs::read_dir("/sys/class/video4linux") else {
        return Vec::new();
    };
    let mut dirs: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| name.starts_with("video") && !name.contains('/'))
        .collect();
    dirs.sort_by(|a, b| {
        let na = a.strip_prefix("video").and_then(|s| s.parse::<u32>().ok());
        let nb = b.strip_prefix("video").and_then(|s| s.parse::<u32>().ok());
        na.cmp(&nb).then_with(|| a.cmp(b))
    });
    let mut cameras = Vec::new();
    for dir_name in dirs {
        let name_path = Path::new("/sys/class/video4linux")
            .join(&dir_name)
            .join("name");
        let Ok(raw) = std::fs::read_to_string(name_path) else {
            continue;
        };
        let Some(name) = sanitize_device_name(&raw) else {
            continue;
        };
        cameras.push(CameraInfo {
            id: format!("/dev/{dir_name}"),
            name,
        });
        if cameras.len() >= MAX_CAMERA_LIST {
            break;
        }
    }
    cameras
}

fn run_capture_stderr(program: &Path, args: &[OsString]) -> String {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    configure_no_window(&mut cmd);
    let Ok(mut child) = cmd.spawn() else {
        return String::new();
    };
    let stderr_handle = child.stderr.take().map(spawn_stderr_reader);
    let deadline = Instant::now() + DEVICE_QUERY_TIMEOUT;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default()
}

fn configure_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

fn spawn_stderr_reader(stderr: ChildStderr) -> JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr.take(MAX_STDERR_BYTES as u64).read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
}

fn classify_ffmpeg_error(stderr: &str) -> CameraError {
    let lower = stderr.to_ascii_lowercase();
    if lower.contains("not authorized")
        || lower.contains("permission denied")
        || lower.contains("not permitted")
        || lower.contains("authorization")
    {
        return CameraError::AccessDenied;
    }
    let detail = stderr
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("camera stream ended unexpectedly");
    CameraError::Device(detail.chars().take(MAX_DEVICE_NAME_CHARS).collect())
}

pub(crate) fn validate_device_id(id: &str) -> Result<&str, CameraError> {
    let trimmed = id.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_DEVICE_ID_BYTES
        || trimmed.starts_with('-')
        || trimmed.chars().any(char::is_control)
    {
        return Err(CameraError::Device("Invalid camera device id".to_owned()));
    }
    Ok(trimmed)
}

pub(crate) fn build_capture_args(device_id: &str) -> Result<Vec<OsString>, CameraError> {
    let vf = format!(
        "fps={DEFAULT_WEBCAM_FPS},scale={CAPTURE_WIDTH}:{CAPTURE_HEIGHT}:force_original_aspect_ratio=decrease,pad={CAPTURE_WIDTH}:{CAPTURE_HEIGHT}:(ow-iw)/2:(oh-ih)/2"
    );
    let mut args: Vec<OsString> = vec![
        OsString::from("-hide_banner"),
        OsString::from("-loglevel"),
        OsString::from("error"),
    ];
    if cfg!(target_os = "macos") {
        args.extend([
            OsString::from("-f"),
            OsString::from("avfoundation"),
            OsString::from("-framerate"),
            OsString::from(DEFAULT_WEBCAM_FPS.to_string()),
            OsString::from("-i"),
            OsString::from(format!("{device_id}:none")),
        ]);
    } else if cfg!(target_os = "linux") {
        args.extend([
            OsString::from("-f"),
            OsString::from("v4l2"),
            OsString::from("-i"),
            OsString::from(device_id),
        ]);
    } else if cfg!(target_os = "windows") {
        args.extend([
            OsString::from("-f"),
            OsString::from("dshow"),
            OsString::from("-i"),
            OsString::from(format!("video={device_id}")),
        ]);
    } else {
        return Err(CameraError::BackendUnavailable(
            "Webcam capture is not supported on this platform.".to_owned(),
        ));
    }
    args.extend([
        OsString::from("-vf"),
        OsString::from(vf),
        OsString::from("-f"),
        OsString::from("rawvideo"),
        OsString::from("-pix_fmt"),
        OsString::from("rgba"),
        OsString::from("pipe:1"),
    ]);
    Ok(args)
}

struct RecordingSession {
    encoder: WebcamEncoder,
    started_at: Option<Instant>,
    last_pts_ms: u64,
    has_first: bool,
    error: Option<CameraError>,
}

#[derive(Default)]
struct SharedCameraState {
    latest_frame: Mutex<Option<CameraFrame>>,
    recording: Mutex<Option<RecordingSession>>,
    stream_error: Mutex<Option<CameraError>>,
    is_recording: AtomicBool,
    elapsed_ms: AtomicU64,
    truncated: AtomicBool,
    stop_flag: AtomicBool,
}

/// Desktop camera backend driven by an `ffmpeg` subprocess streaming raw RGBA frames.
pub struct FfmpegCamera {
    child: Option<Child>,
    reader_thread: Option<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<String>>,
    shared: Arc<SharedCameraState>,
    width: u32,
    height: u32,
    fps: u32,
}

impl FfmpegCamera {
    fn shutdown(&mut self) {
        self.shared.stop_flag.store(true, Ordering::Relaxed);
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(handle) = self.reader_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for FfmpegCamera {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl CameraBackend for FfmpegCamera {
    fn latest_frame(&self) -> Option<CameraFrame> {
        self.shared
            .latest_frame
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    }

    fn start_recording_with_audio(
        &mut self,
        audio: Option<AudioSettings>,
    ) -> Result<(), CameraError> {
        if let Ok(guard) = self.shared.stream_error.lock()
            && let Some(err) = guard.as_ref()
        {
            return Err(err.clone());
        }
        if self.shared.is_recording.load(Ordering::Relaxed) {
            return Err(CameraError::Stream(
                "recording is already in progress".to_owned(),
            ));
        }
        let encoder = WebcamEncoder::new(self.width, self.height, self.fps, audio)?;
        self.shared.elapsed_ms.store(0, Ordering::Relaxed);
        self.shared.truncated.store(false, Ordering::Relaxed);
        let session = RecordingSession {
            encoder,
            started_at: None,
            last_pts_ms: 0,
            has_first: false,
            error: None,
        };
        let mut guard = self
            .shared
            .recording
            .lock()
            .map_err(|_| CameraError::Stream("camera state poisoned".to_owned()))?;
        *guard = Some(session);
        self.shared.is_recording.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn is_recording(&self) -> bool {
        self.shared.is_recording.load(Ordering::Relaxed)
    }

    fn elapsed_ms(&self) -> u64 {
        self.shared.elapsed_ms.load(Ordering::Relaxed)
    }

    fn truncated(&self) -> bool {
        self.shared.truncated.load(Ordering::Relaxed)
    }

    fn stop_recording_with_audio(
        &mut self,
        audio: Option<&Recording>,
    ) -> Result<Vec<u8>, CameraError> {
        self.shared.is_recording.store(false, Ordering::Relaxed);
        let session = self
            .shared
            .recording
            .lock()
            .map_err(|_| CameraError::Stream("camera state poisoned".to_owned()))?
            .take();
        let Some(mut session) = session else {
            return Err(CameraError::Empty);
        };
        if let Some(err) = session.error {
            return Err(err);
        }
        if session.encoder.frame_count > 0
            && let Some(rec) = audio
            && session.encoder.audio_settings().is_some()
        {
            session.encoder.push_recording(rec, 0)?;
        }
        match session.encoder.finish() {
            Ok(bytes) => Ok(bytes),
            Err(CameraError::Empty) => {
                if let Ok(guard) = self.shared.stream_error.lock()
                    && let Some(err) = guard.as_ref()
                {
                    return Err(err.clone());
                }
                Err(CameraError::Empty)
            }
            Err(err) => Err(err),
        }
    }

    fn stop(mut self: Box<Self>) {
        self.shutdown();
    }
}

/// Open a desktop camera stream for live preview and recording.
pub fn open_camera(device_id: Option<&str>) -> Result<Box<dyn CameraBackend>, CameraError> {
    let ffmpeg = find_ffmpeg().ok_or_else(|| {
        CameraError::BackendUnavailable("Install ffmpeg to record from a webcam.".to_owned())
    })?;
    let resolved_id = match device_id {
        Some(id) => validate_device_id(id)?.to_owned(),
        None => {
            let cameras = list_cameras();
            let Some(first) = cameras.into_iter().next() else {
                return Err(CameraError::NoCamera);
            };
            validate_device_id(&first.id)?.to_owned()
        }
    };
    let args = build_capture_args(&resolved_id)?;
    let mut cmd = Command::new(ffmpeg);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_no_window(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| CameraError::Stream(e.to_string()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| CameraError::Stream("failed to attach camera stdout".to_owned()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| CameraError::Stream("failed to attach camera stderr".to_owned()))?;

    let shared = Arc::new(SharedCameraState::default());
    let stderr_shared = Arc::clone(&shared);
    let stderr_thread = std::thread::spawn(move || read_stderr_loop(stderr, stderr_shared));
    let reader_shared = Arc::clone(&shared);
    let reader_thread = std::thread::spawn(move || {
        read_frame_loop(stdout, reader_shared, CAPTURE_WIDTH, CAPTURE_HEIGHT);
    });

    let deadline = Instant::now() + STARTUP_GRACE;
    while Instant::now() < deadline {
        if shared.latest_frame.lock().is_ok_and(|g| g.is_some()) {
            break;
        }
        match child.try_wait() {
            Ok(Some(_)) => {
                shared.stop_flag.store(true, Ordering::Relaxed);
                let _ = reader_thread.join();
                let stderr_text = stderr_thread.join().unwrap_or_default();
                return Err(classify_ffmpeg_error(&stderr_text));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CameraError::Stream(e.to_string()));
            }
        }
    }

    Ok(Box::new(FfmpegCamera {
        child: Some(child),
        reader_thread: Some(reader_thread),
        stderr_thread: Some(stderr_thread),
        shared,
        width: CAPTURE_WIDTH,
        height: CAPTURE_HEIGHT,
        fps: DEFAULT_WEBCAM_FPS,
    }))
}

fn read_stderr_loop(stderr: ChildStderr, shared: Arc<SharedCameraState>) -> String {
    let mut buf = Vec::new();
    let _ = stderr.take(MAX_STDERR_BYTES as u64).read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf).into_owned();
    if !text.trim().is_empty()
        && let Ok(mut guard) = shared.stream_error.lock()
        && guard.is_none()
    {
        *guard = Some(classify_ffmpeg_error(&text));
    }
    text
}

fn read_frame_loop(
    mut stdout: ChildStdout,
    shared: Arc<SharedCameraState>,
    width: u32,
    height: u32,
) {
    let frame_bytes = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    let mut buf = vec![0u8; frame_bytes];
    let started = Instant::now();
    while !shared.stop_flag.load(Ordering::Relaxed) {
        if !read_exact_frame(&mut stdout, &mut buf) {
            break;
        }
        let preview_pts = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let frame = CameraFrame {
            width,
            height,
            rgba: buf.clone(),
            pts_ms: preview_pts,
        };
        if let Ok(mut latest) = shared.latest_frame.lock() {
            *latest = Some(frame);
        }
        record_frame_to_session(&shared, &buf, width, height);
    }
}

fn read_exact_frame(stdout: &mut ChildStdout, buf: &mut [u8]) -> bool {
    loop {
        match stdout.read_exact(buf) {
            Ok(()) => return true,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return false,
        }
    }
}

fn record_frame_to_session(shared: &SharedCameraState, rgba: &[u8], width: u32, height: u32) {
    if !shared.is_recording.load(Ordering::Relaxed) {
        return;
    }
    let Ok(mut guard) = shared.recording.lock() else {
        return;
    };
    let Some(session) = guard.as_mut() else {
        return;
    };
    if session.error.is_some() || session.encoder.truncated() {
        return;
    }
    let now = Instant::now();
    let started = *session.started_at.get_or_insert(now);
    let mut pts_ms =
        u64::try_from(now.saturating_duration_since(started).as_millis()).unwrap_or(u64::MAX);
    if session.has_first && pts_ms <= session.last_pts_ms {
        pts_ms = session.last_pts_ms.saturating_add(1);
    }
    session.has_first = true;
    session.last_pts_ms = pts_ms;
    shared
        .elapsed_ms
        .store(pts_ms.min(MAX_WEBCAM_MS), Ordering::Relaxed);
    let rec_frame = CameraFrame {
        width,
        height,
        rgba: rgba.to_vec(),
        pts_ms,
    };
    match session.encoder.push_frame(&rec_frame) {
        Ok(true) => {}
        Ok(false) => {
            shared.truncated.store(true, Ordering::Relaxed);
            shared.is_recording.store(false, Ordering::Relaxed);
        }
        Err(err) => {
            session.error = Some(err);
            shared.is_recording.store(false, Ordering::Relaxed);
        }
    }
}
