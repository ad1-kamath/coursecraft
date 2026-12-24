//! CourseCraft media playback (L2).
//!
//! Plays the audio and video the runtime asks for through `media` effects:
//! rodio on the desktop, HTML media elements in the browser. The runtime
//! decides; this crate only plays and reports when media ends.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

use std::sync::Arc;

pub mod overlay_clip;
pub use overlay_clip::{
    CachedClipAction, CachedOverlayClip, OverlayClip, OverlayClipKey, OverlayTransform,
    VideoOverlayLayout,
};

#[cfg(not(target_arch = "wasm32"))]
pub mod camera;
#[cfg(not(target_arch = "wasm32"))]
pub mod record;
#[cfg(not(target_arch = "wasm32"))]
mod sound;
#[cfg(not(target_arch = "wasm32"))]
mod system_audio;
#[cfg(not(target_arch = "wasm32"))]
use sound::{
    DecodeSlot, PcmSource, SharedDecode, SoundCache, SoundKey, SoundPcm, decode_result,
    decode_sound, spawn_decode,
};

/// One decoded video frame, RGBA with alpha 255.
#[derive(Debug, Clone)]
pub struct VideoFrame {
    /// Presentation time in milliseconds.
    pub pts_ms: u64,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes, RGBA, row-major.
    pub rgba: Vec<u8>,
}

/// Whole audio track as 16-bit interleaved PCM, decoded on the worker.
#[derive(Debug, Clone)]
pub struct AudioPcm {
    /// Sample rate in Hz.
    pub sample_rate: u32,
    /// Channel count.
    pub channels: u16,
    /// Interleaved signed 16-bit samples.
    pub samples: Vec<i16>,
}

/// Abstract video frame decoder owned by a worker thread.
pub trait VideoDecoder {
    /// Duration in milliseconds.
    fn duration_ms(&self) -> u64;
    /// Seek to `ms`.
    fn seek(&mut self, ms: u64) -> Result<(), String>;
    /// Next frame from the current position, or `None` at end of stream.
    fn next_frame(&mut self) -> Result<Option<VideoFrame>, String>;
    /// Cap the width of the frames decoded from now on, in pixels. The
    /// default ignores it, which is right for decoders without scaling.
    fn set_max_width(&mut self, max_width: u32) {
        let _ = max_width;
    }
    /// Whether the file has an audio track.
    fn has_audio(&self) -> bool {
        false
    }
    /// Decode the audio track as PCM. Called on the worker thread, never the
    /// UI thread. Default is no audio (`None`).
    fn decode_audio(&mut self) -> Option<AudioPcm> {
        let _ = self;
        None
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct RealDecoder {
    file: coursecraft_video::VideoFile,
}

#[cfg(not(target_arch = "wasm32"))]
impl VideoDecoder for RealDecoder {
    fn duration_ms(&self) -> u64 {
        self.file.duration_ms()
    }
    fn seek(&mut self, ms: u64) -> Result<(), String> {
        self.file.seek(ms).map_err(|e| e.to_string())
    }
    fn next_frame(&mut self) -> Result<Option<VideoFrame>, String> {
        self.file
            .next_frame()
            .map_err(|e| e.to_string())
            .map(|opt| {
                opt.map(|f| VideoFrame {
                    pts_ms: f.pts_ms,
                    width: f.width,
                    height: f.height,
                    rgba: f.rgba,
                })
            })
    }
    fn has_audio(&self) -> bool {
        self.file.has_audio()
    }
    fn set_max_width(&mut self, max_width: u32) {
        self.file.set_max_width(max_width);
    }
    // No `decode_audio` override: the real audio track is decoded on its
    // own dedicated thread in `RodioBackend::start_video` (path-based, so
    // it needs no `VideoFile`), and published through `WorkerState::audio`.
    // Returning the trait default (`None`) here keeps the video worker from
    // ever blocking on audio decoding, so frames keep playing while audio
    // is still decoding. Decoders that can publish PCM synchronously
    // (in-memory fakes in tests) override `decode_audio` instead.
}

/// Clock a video worker paces frames against.
///
/// The real worker uses [`SystemClock`]; tests use a fake clock whose
/// `sleep_ms` advances simulated time instantly, so 30 simulated seconds
/// run without waiting.
pub trait VideoClock: Send + Sync {
    /// Current clock time in milliseconds.
    fn now_ms(&self) -> u64;
    /// Wait `ms` milliseconds (real or simulated).
    fn sleep_ms(&self, ms: u64);
    /// Called when the worker publishes a frame (test seam; default no-op).
    fn on_publish(&self, _pts_ms: u64) {}
}

/// Monotonic system clock used by the real worker.
#[derive(Debug)]
pub struct SystemClock {
    start: std::time::Instant,
}

impl SystemClock {
    /// Create a clock anchored now.
    #[must_use]
    pub fn new() -> Self {
        Self {
            start: std::time::Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoClock for SystemClock {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn sleep_ms(&self, ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// Commands to a video worker thread.
#[cfg(any(not(target_arch = "wasm32"), test))]
#[derive(Debug, Clone)]
enum WorkerCmd {
    Play,
    Pause,
    Seek(u64),
    SetRate(f32),
    Stop,
}

/// Shared video worker state, published through a mutex (never blocks UI).
#[derive(Debug, Default)]
pub struct WorkerState {
    /// Newest published frame.
    pub frame: Option<Arc<VideoFrame>>,
    /// Real playback position in milliseconds, when playing.
    pub position_ms: Option<u64>,
    /// Whether the worker is playing.
    pub playing: bool,
    /// Whether the stream ended (once).
    pub ended: bool,
    /// Whether decoding is active (real video, not fallback).
    pub decoding: bool,
    /// Whether the file failed to open (fallback / ended immediately).
    pub failed: bool,
    /// Plain-language error message when decoding failed.
    pub error: Option<String>,
    /// Decoded audio track as PCM, published by the worker once ready.
    pub audio: Option<Arc<AudioPcm>>,
    /// Master-clock position in milliseconds, published by the backend
    /// from the audio sink while it is playing. `None` until the sink
    /// exists and is playing (or when there is no audio), in which case
    /// the worker paces itself with its own monotonic clock.
    pub audio_position_ms: Option<u64>,
    /// Total video duration in milliseconds once opened, when known.
    pub duration_ms: Option<u64>,
    /// Widest the painter shows this video, in physical pixels, rounded up
    /// to a [`VIDEO_WIDTH_STEP`]. The worker decodes frames no wider, so a
    /// 1080p file on a small slide costs a fraction of its full size.
    pub max_width: Option<u32>,
    /// First kept position of the clip in file time (its trim start, moved
    /// forward by a cut that touches it). `0` for a plain untrimmed clip.
    pub clip_effective_start_ms: u64,
    /// Last kept end of the clip in file time, or `None` when the clip runs
    /// to the end of a file of unknown length. A paused seek to this end
    /// when it falls short of the file duration holds the last kept frame.
    pub clip_effective_end_ms: Option<u64>,
    /// Removed parts of the clip in file time, used to derive the effective
    /// end against the opened file's duration when `clip_effective_end_ms`
    /// was configured before the file length was known.
    pub clip_removed_ms: Vec<(u64, u64)>,
}

/// Step the requested decode width is rounded up to, so resizing a window
/// does not rebuild the frame texture on every pixel.
pub const VIDEO_WIDTH_STEP: u32 = 320;

/// The decode width for a video shown `shown_px` physical pixels wide:
/// rounded up to [`VIDEO_WIDTH_STEP`], never zero; `None` for a non-finite
/// or non-positive width.
#[must_use]
pub fn video_decode_width(shown_px: f32) -> Option<u32> {
    if !shown_px.is_finite() || shown_px <= 0.0 {
        return None;
    }
    let px = shown_px.ceil().min(8192.0) as u32;
    Some(
        px.div_ceil(VIDEO_WIDTH_STEP)
            .max(1)
            .saturating_mul(VIDEO_WIDTH_STEP),
    )
}

#[cfg(any(not(target_arch = "wasm32"), test))]
struct WorkerHandle {
    cmd_tx: std::sync::mpsc::Sender<WorkerCmd>,
    shared: Arc<std::sync::Mutex<WorkerState>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(any(not(target_arch = "wasm32"), test))]
impl Drop for WorkerHandle {
    fn drop(&mut self) {
        // Send Stop and detach rather than joining on the UI thread: if the OS
        // decoder is blocked on a corrupt or slow file, joining would freeze
        // the UI.
        let _ = self.cmd_tx.send(WorkerCmd::Stop);
        let _ = self.thread.take();
    }
}

/// Outcome of trying to publish one frame after a paused seek.
#[cfg(any(not(target_arch = "wasm32"), test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameOutcome {
    /// A frame was published.
    Published,
    /// No frame yet, but one may still arrive (the reader is warming up):
    /// the caller retries.
    Retry,
    /// End of stream: no frame will ever arrive for this seek. The caller
    /// stops retrying and keeps the previous frame on screen.
    Done,
}

/// Decode one frame after a seek while paused for the timeline scrub.
///
/// A seek while playing is followed by the regular decode loop, so no
/// extra work is needed there. While paused the worker would otherwise
/// only reposition the decoder and the editor would keep showing the
/// previous frame forever. Decoding a single frame lets the canvas
/// show the requested position while still holding the last frame if
/// the stream has nothing to give. Never marks the stream ended: a
/// paused scrub to the end must not read as a finished player track.
#[cfg(any(not(target_arch = "wasm32"), test))]
fn publish_one_frame<D: VideoDecoder>(
    decoder: &mut D,
    shared: &Arc<std::sync::Mutex<WorkerState>>,
    duration: u64,
    position_ms: &mut u64,
) -> FrameOutcome {
    match decoder.next_frame() {
        Ok(Some(frame)) => {
            *position_ms = frame.pts_ms.min(duration);
            if let Ok(mut state) = shared.lock() {
                state.frame = Some(Arc::new(frame));
                state.position_ms = Some(*position_ms);
            }
            FrameOutcome::Published
        }
        // `None` is end of stream (see `VideoDecoder::next_frame`): at or
        // past the end the decoder never produces a frame, so retrying
        // would spin forever. Stop and keep the previous frame.
        Ok(None) => FrameOutcome::Done,
        // An error (e.g. the reader has not produced its first sample
        // yet) is not end of stream: retry later.
        Err(_) => FrameOutcome::Retry,
    }
}

/// Publish the last frame of the stream (scan from about 2 s before the
/// end, keeping the final frame; fall back to 0 only if that finds
/// nothing). Used when a paused seek lands past the last frame: the seek
/// itself produces nothing, but the canvas must show the last frame.
/// Seeking near the end avoids decoding the whole file on long media.
/// Returns whether a frame was published.
#[cfg(any(not(target_arch = "wasm32"), test))]
fn publish_last_frame<D: VideoDecoder>(
    decoder: &mut D,
    shared: &Arc<std::sync::Mutex<WorkerState>>,
    duration: u64,
    position_ms: &mut u64,
) -> bool {
    // Scan from about 2 s before the end first (or 0 for short media).
    let near_end = duration.saturating_sub(2000);
    let mut last = scan_last_frame(decoder, near_end);
    if last.is_none() && near_end > 0 {
        last = scan_last_frame(decoder, 0);
    }
    if let Some(frame) = last {
        *position_ms = frame.pts_ms.min(duration);
        if let Ok(mut state) = shared.lock() {
            state.frame = Some(Arc::new(frame));
            state.position_ms = Some(*position_ms);
        }
        true
    } else {
        false
    }
}

/// Decode from `seek_ms` to the end, keeping the final frame.
#[cfg(any(not(target_arch = "wasm32"), test))]
fn scan_last_frame<D: VideoDecoder>(decoder: &mut D, seek_ms: u64) -> Option<VideoFrame> {
    let _ = decoder.seek(seek_ms);
    let mut last: Option<VideoFrame> = None;
    loop {
        match decoder.next_frame() {
            Ok(Some(frame)) => last = Some(frame),
            Ok(None) => break,
            Err(_) => break,
        }
    }
    last
}

/// Resolve the clip's effective end against a known `duration`: when
/// `effective_end_ms` was configured as `None` (an untrimmed clip configured
/// before the file opened), any removed part reaching or passing `duration`
/// is a trailing cut and pulls the effective end back to its start.
fn resolved_effective_end_ms(
    duration: u64,
    effective_end_ms: Option<u64>,
    removed_ms: &[(u64, u64)],
) -> Option<u64> {
    if effective_end_ms.is_some() || duration == 0 {
        return effective_end_ms;
    }
    let mut end = duration;
    let mut changed = true;
    while changed {
        changed = false;
        for &(start_ms, cut_end_ms) in removed_ms {
            if cut_end_ms >= end && start_ms < end {
                end = start_ms;
                changed = true;
            }
        }
    }
    (end < duration).then_some(end)
}

/// The clip bounds a worker was configured with, with any untrimmed trailing
/// cut resolved against `duration` (see [`WorkerState::clip_effective_start_ms`]).
#[cfg(any(not(target_arch = "wasm32"), test))]
fn worker_clip_bounds(
    shared: &Arc<std::sync::Mutex<WorkerState>>,
    duration: u64,
) -> (u64, Option<u64>) {
    shared.lock().map_or((0, None), |state| {
        (
            state.clip_effective_start_ms,
            resolved_effective_end_ms(
                duration,
                state.clip_effective_end_ms,
                &state.clip_removed_ms,
            ),
        )
    })
}

/// The held file time for a paused seek at or past the clip's effective
/// end, when that end falls short of the file duration: one millisecond
/// before the end (never below the effective start), because the frame at
/// the end itself is already the first removed or trimmed-away frame.
/// `None` for every other seek (the caller uses [`seek_target`]). Also
/// used by the web backend, so it is compiled on every target.
fn held_end_ms(
    ms: u64,
    duration: u64,
    effective_start_ms: u64,
    effective_end_ms: Option<u64>,
) -> Option<u64> {
    let end_ms = effective_end_ms?;
    if ms < end_ms || end_ms >= duration || duration == 0 {
        return None;
    }
    let held_ms = end_ms
        .saturating_sub(1)
        .max(effective_start_ms)
        .min(duration.saturating_sub(1));
    Some(held_ms)
}

/// Decode from `scan_from` keeping the last frame strictly before
/// `end_ms`, stopping at the first frame at or after it.
#[cfg(any(not(target_arch = "wasm32"), test))]
fn last_kept_frame<D: VideoDecoder>(
    decoder: &mut D,
    scan_from_ms: u64,
    end_ms: u64,
) -> Option<VideoFrame> {
    let _ = decoder.seek(scan_from_ms);
    let mut last: Option<VideoFrame> = None;
    while let Ok(Some(frame)) = decoder.next_frame() {
        if frame.pts_ms >= end_ms {
            break;
        }
        last = Some(frame);
    }
    last
}

/// Publish the last kept frame before `end_ms` (see [`held_end_ms`]).
/// Scans from about 2 s before the end first, then from the clip's first
/// kept position, so a frame before the effective start (trimmed away)
/// is never shown. Returns whether a frame was published.
#[cfg(any(not(target_arch = "wasm32"), test))]
fn publish_last_kept_frame<D: VideoDecoder>(
    decoder: &mut D,
    shared: &Arc<std::sync::Mutex<WorkerState>>,
    duration: u64,
    position_ms: &mut u64,
    effective_start_ms: u64,
    end_ms: u64,
) -> bool {
    let near_end = end_ms.saturating_sub(2000).max(effective_start_ms);
    let mut last = last_kept_frame(decoder, near_end, end_ms);
    if last.is_none() && near_end > effective_start_ms {
        last = last_kept_frame(decoder, effective_start_ms, end_ms);
    }
    let Some(frame) = last else {
        return false;
    };
    *position_ms = frame.pts_ms.min(duration);
    if let Ok(mut state) = shared.lock() {
        state.frame = Some(Arc::new(frame));
        state.position_ms = Some(*position_ms);
    }
    true
}

/// Clamp a seek target so it lands on a real frame: seeking to exactly
/// the duration lands past the last frame, so step back 1 ms.
#[cfg(any(not(target_arch = "wasm32"), test))]
fn seek_target(ms: u64, duration: u64) -> u64 {
    if ms >= duration && duration > 0 {
        duration.saturating_sub(1)
    } else {
        ms
    }
}

/// How to pace one decoded frame against the master clock.
#[cfg(any(not(target_arch = "wasm32"), test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pace {
    /// The frame is due: publish it now.
    Publish,
    /// The frame is due in `ms`: wait (in short sleeps) until it is due.
    Wait(u64),
    /// The frame is more than one frame late: drop it and decode the next
    /// without publishing, so video catches up to the master clock.
    Drop,
}

/// Whether no frame has been published yet.
#[cfg(any(not(target_arch = "wasm32"), test))]
fn no_frame(shared: &Arc<std::sync::Mutex<WorkerState>>) -> bool {
    shared.lock().is_ok_and(|state| state.frame.is_none())
}

/// Decide what to do with a frame due at `due_ms` when the master clock
/// reads `now_ms` and frames are `interval_ms` apart.
#[cfg(any(not(target_arch = "wasm32"), test))]
fn pace_frame(due_ms: u64, now_ms: u64, interval_ms: u64) -> Pace {
    let interval = interval_ms.max(1);
    if due_ms > now_ms {
        Pace::Wait(due_ms - now_ms)
    } else if now_ms - due_ms > interval {
        Pace::Drop
    } else {
        Pace::Publish
    }
}

/// Decode and pace one frame while playing. Returns `false` when the
/// stream ended (the caller stops playing).
#[cfg(any(not(target_arch = "wasm32"), test))]
#[allow(clippy::too_many_arguments)]
fn play_one_frame<D: VideoDecoder, C: VideoClock>(
    decoder: &mut D,
    shared: &Arc<std::sync::Mutex<WorkerState>>,
    clock: &C,
    cmd_rx: &std::sync::mpsc::Receiver<WorkerCmd>,
    pending: &mut std::collections::VecDeque<WorkerCmd>,
    duration: u64,
    position_ms: &mut u64,
    last_pts: &mut Option<u64>,
    slow_decode: &mut bool,
    anchor_master_ms: u64,
    anchor_clock_ms: u64,
    rate: f32,
) -> bool {
    let decode_started = clock.now_ms();
    let next = decoder.next_frame();
    let decode_ms = clock.now_ms().saturating_sub(decode_started);
    match next {
        Ok(Some(frame)) => {
            let pts = frame.pts_ms;
            let interval = last_pts
                .map(|prev| pts.saturating_sub(prev))
                .filter(|gap| *gap > 0)
                .unwrap_or(33);
            *last_pts = Some(pts);
            // Two slow decodes in a row: the decoder cannot keep real time
            // (one slow decode is a hiccup that dropping catches up on).
            let behind = decode_ms > interval && *slow_decode;
            *slow_decode = decode_ms > interval;
            let now = master_now(shared, clock, anchor_master_ms, anchor_clock_ms, rate);
            match pace_frame(pts, now, interval) {
                Pace::Publish => publish_frame(shared, clock, frame, duration, position_ms),
                Pace::Drop if behind || no_frame(shared) => {
                    // Late because decoding one frame takes longer than showing
                    // it: dropping would never catch up and the picture would
                    // freeze, so a decoder slower than real time shows every
                    // frame it makes.
                    publish_frame(shared, clock, frame, duration, position_ms);
                }
                Pace::Drop => {
                    // More than one frame late: drop without publishing
                    // so video catches up to the master clock.
                    *position_ms = pts.min(duration);
                }
                Pace::Wait(wait_ms) => {
                    // Wait until the frame is due, in short sleeps so
                    // commands stay responsive.
                    let mut remaining = wait_ms;
                    while remaining > 0 {
                        let chunk = remaining.min(10);
                        clock.sleep_ms(chunk);
                        if let Ok(cmd) = cmd_rx.try_recv() {
                            pending.push_back(cmd);
                            break;
                        }
                        // The master may have jumped (audio sink):
                        // recompute what is left of the wait.
                        let now =
                            master_now(shared, clock, anchor_master_ms, anchor_clock_ms, rate);
                        remaining = pts.saturating_sub(now);
                    }
                    // Re-check lateness after waiting: a slow decode may
                    // have made this frame late.
                    let now = master_now(shared, clock, anchor_master_ms, anchor_clock_ms, rate);
                    if pace_frame(pts, now, interval) == Pace::Publish {
                        publish_frame(shared, clock, frame, duration, position_ms);
                    } else {
                        *position_ms = pts.min(duration);
                    }
                }
            }
            true
        }
        Ok(None) => {
            if let Ok(mut state) = shared.lock() {
                state.ended = true;
                state.playing = false;
                state.position_ms = Some(duration);
            }
            false
        }
        Err(_) => {
            if let Ok(mut state) = shared.lock() {
                state.ended = true;
                state.playing = false;
            }
            false
        }
    }
}

/// Publish a decoded frame to the shared state.
#[cfg(any(not(target_arch = "wasm32"), test))]
fn publish_frame<C: VideoClock>(
    shared: &Arc<std::sync::Mutex<WorkerState>>,
    clock: &C,
    frame: VideoFrame,
    duration: u64,
    position_ms: &mut u64,
) {
    let pts = frame.pts_ms;
    *position_ms = pts.min(duration);
    if let Ok(mut state) = shared.lock() {
        state.frame = Some(Arc::new(frame));
        state.position_ms = Some(*position_ms);
    }
    clock.on_publish(pts);
}

/// Master-clock position right now: the audio sink when it is running,
/// else the anchored monotonic clock.
#[cfg(any(not(target_arch = "wasm32"), test))]
fn master_now<C: VideoClock>(
    shared: &Arc<std::sync::Mutex<WorkerState>>,
    clock: &C,
    anchor_master_ms: u64,
    anchor_clock_ms: u64,
    rate: f32,
) -> u64 {
    if let Ok(state) = shared.lock()
        && let Some(audio_pos) = state.audio_position_ms
    {
        return audio_pos;
    }
    let elapsed = clock.now_ms().saturating_sub(anchor_clock_ms);
    let scaled = ((elapsed as f64) * f64::from(rate)).round();
    let delta = if scaled.is_finite() && scaled >= 0.0 {
        scaled.min(u64::MAX as f64) as u64
    } else {
        0
    };
    anchor_master_ms.saturating_add(delta)
}

/// Apply one drained `WorkerCmd::Seek(ms)` to the video worker state.
///
/// While playing, seeking at or past `duration` ends playback immediately
/// instead of clamping to `duration - 1` and decoding a trailing frame.
/// While paused (timeline scrub), decodes and publishes one frame at the target.
#[cfg(any(not(target_arch = "wasm32"), test))]
#[allow(clippy::too_many_arguments)]
fn apply_worker_seek<D: VideoDecoder, C: VideoClock>(
    decoder: &mut D,
    shared: &Arc<std::sync::Mutex<WorkerState>>,
    clock: &C,
    duration: u64,
    ms: u64,
    playing: &mut bool,
    position_ms: &mut u64,
    last_pts: &mut Option<u64>,
    anchor_master_ms: &mut u64,
    anchor_clock_ms: &mut u64,
    paused_seek: &mut Option<u64>,
) {
    if *playing && duration > 0 && ms >= duration {
        *playing = false;
        *position_ms = duration;
        *last_pts = None;
        *paused_seek = None;
        if let Ok(mut state) = shared.lock() {
            state.ended = true;
            state.playing = false;
            state.position_ms = Some(duration);
        }
        return;
    }
    if !*playing {
        // A paused seek to the clip's effective end (a trailing cut or
        // trim end short of the file's duration) holds the last kept
        // frame, never the first removed one at the end itself.
        let (clip_start_ms, clip_end_ms) = worker_clip_bounds(shared, duration);
        if let Some(end_ms) = clip_end_ms
            && let Some(held_ms) = held_end_ms(ms, duration, clip_start_ms, Some(end_ms))
        {
            *position_ms = held_ms;
            *last_pts = None;
            if let Ok(mut state) = shared.lock() {
                state.position_ms = Some(*position_ms);
            }
            let _ = publish_last_kept_frame(
                decoder,
                shared,
                duration,
                position_ms,
                clip_start_ms,
                end_ms,
            );
            *paused_seek = None;
            return;
        }
    }
    let target = seek_target(ms, duration);
    let _ = decoder.seek(target);
    *position_ms = target;
    *last_pts = None;
    if *playing {
        *anchor_master_ms = target;
        *anchor_clock_ms = clock.now_ms();
    }
    if let Ok(mut state) = shared.lock() {
        state.position_ms = Some(*position_ms);
    }
    if !*playing {
        match publish_one_frame(decoder, shared, duration, position_ms) {
            FrameOutcome::Published => *paused_seek = None,
            FrameOutcome::Done => {
                // Past the last frame: show the last frame instead of
                // nothing, and stop retrying.
                publish_last_frame(decoder, shared, duration, position_ms);
                *paused_seek = None;
            }
            FrameOutcome::Retry => *paused_seek = Some(ms),
        }
    }
}

#[cfg(any(not(target_arch = "wasm32"), test))]
pub(crate) fn run_video_worker<D: VideoDecoder, C: VideoClock>(
    mut decoder: D,
    cmd_rx: std::sync::mpsc::Receiver<WorkerCmd>,
    shared: Arc<std::sync::Mutex<WorkerState>>,
    clock: C,
) {
    let duration = decoder.duration_ms();
    let mut position_ms: u64 = 0;
    let mut playing = false;
    // A paused seek whose frame has not arrived yet. The reader may need
    // a moment to produce its first sample, so the frame is retried each
    // pass until it lands, the stream ends, or a newer command replaces it.
    let mut paused_seek: Option<u64> = None;
    // Commands received while pacing a frame, handled on the next pass.
    let mut pending: std::collections::VecDeque<WorkerCmd> = std::collections::VecDeque::new();
    // Monotonic-clock anchor: the master position when the clock read
    // `anchor_clock_ms`. Re-anchored on Play, resume and seek so the worker
    // never drifts from real time. When an audio sink is running its
    // published position is the master instead (see `audio_position_ms`).
    let mut anchor_master_ms: u64 = 0;
    let mut anchor_clock_ms: u64 = clock.now_ms();
    let mut rate: f32 = 1.0;
    // Previous frame's pts, for estimating the frame interval.
    let mut last_pts: Option<u64> = None;
    // Whether the previous frame took longer to decode than to show.
    let mut slow_decode = false;
    // Decode width last applied to the decoder.
    let mut applied_width: Option<u32> = None;
    // Publish PCM for decoders that can decode synchronously (in-memory
    // fakes in tests). The real decoder returns `None` here because its
    // audio is decoded on a dedicated thread in
    // `RodioBackend::start_video`, never on this video worker, so frames
    // must not wait for `decode_audio`. Without audio, the worker's own
    // frame clock drives playback.
    if decoder.has_audio()
        && let Some(pcm) = decoder.decode_audio()
        && let Ok(mut state) = shared.lock()
    {
        state.audio = Some(Arc::new(pcm));
    }
    loop {
        let wanted_width = shared.lock().ok().and_then(|state| state.max_width);
        if let Some(width) = wanted_width
            && applied_width != Some(width)
        {
            decoder.set_max_width(width);
            applied_width = Some(width);
        }
        // Drain commands, keeping only the newest seek/state.
        let mut pending_seek: Option<u64> = None;
        let mut pending_play: Option<bool> = None;
        let mut pending_rate: Option<f32> = None;
        let mut stop = false;
        while let Some(cmd) = pending.pop_front().or_else(|| cmd_rx.try_recv().ok()) {
            match cmd {
                WorkerCmd::Play => pending_play = Some(true),
                WorkerCmd::Pause => pending_play = Some(false),
                WorkerCmd::Seek(ms) => pending_seek = Some(ms),
                WorkerCmd::SetRate(r) => pending_rate = Some(r),
                WorkerCmd::Stop => stop = true,
            }
        }
        if let Some(new_rate) = pending_rate {
            let sanitized = if new_rate.is_finite() {
                new_rate.clamp(0.5, 2.0)
            } else {
                1.0
            };
            if playing {
                anchor_master_ms =
                    master_now(&shared, &clock, anchor_master_ms, anchor_clock_ms, rate);
                anchor_clock_ms = clock.now_ms();
            }
            rate = sanitized;
        }
        if stop {
            if let Ok(mut state) = shared.lock() {
                state.frame.take();
                state.audio.take();
                state.audio_position_ms = None;
                state.position_ms = None;
                state.playing = false;
            }
            return;
        }
        if let Some(want) = pending_play {
            if want && !playing {
                playing = true;
                paused_seek = None;
                anchor_master_ms = position_ms;
                anchor_clock_ms = clock.now_ms();
                if let Ok(mut state) = shared.lock() {
                    state.playing = true;
                    state.ended = false;
                    state.decoding = true;
                }
            } else if !want && playing {
                playing = false;
                if let Ok(mut state) = shared.lock() {
                    state.playing = false;
                    state.position_ms = Some(position_ms);
                }
            }
            // Paused before any picture arrived (a play and a pause can both be
            // waiting while the file opens): show the one at the position.
            if !want && !playing && paused_seek.is_none() && no_frame(&shared) {
                paused_seek = Some(position_ms);
            }
        }
        if let Some(ms) = pending_seek {
            apply_worker_seek(
                &mut decoder,
                &shared,
                &clock,
                duration,
                ms,
                &mut playing,
                &mut position_ms,
                &mut last_pts,
                &mut anchor_master_ms,
                &mut anchor_clock_ms,
                &mut paused_seek,
            );
        }
        if playing {
            playing = play_one_frame(
                &mut decoder,
                &shared,
                &clock,
                &cmd_rx,
                &mut pending,
                duration,
                &mut position_ms,
                &mut last_pts,
                &mut slow_decode,
                anchor_master_ms,
                anchor_clock_ms,
                rate,
            );
        } else {
            // Block briefly waiting for commands (seek-while-playing coalescing
            // happens on the next drain).
            if let Ok(cmd) = cmd_rx.recv_timeout(std::time::Duration::from_millis(10))
                && paused_command(
                    &mut decoder,
                    &shared,
                    duration,
                    &mut position_ms,
                    &mut playing,
                    &mut paused_seek,
                    &mut anchor_master_ms,
                    &mut anchor_clock_ms,
                    &mut rate,
                    &clock,
                    &mut pending,
                    cmd,
                )
            {
                return;
            }
            // A paused seek whose frame has not landed yet: retry until
            // the reader produces it or the stream ends. The 10 ms command
            // wait above paces this, so an idle worker does not spin.
            if !playing && paused_seek.is_some() {
                match publish_one_frame(&mut decoder, &shared, duration, &mut position_ms) {
                    FrameOutcome::Published => paused_seek = None,
                    FrameOutcome::Done => {
                        publish_last_frame(&mut decoder, &shared, duration, &mut position_ms);
                        paused_seek = None;
                    }
                    FrameOutcome::Retry => {}
                }
            }
        }
    }
}

/// Handle one command received while the worker is paused. Returns
/// `true` when the worker must stop.
#[cfg(any(not(target_arch = "wasm32"), test))]
#[allow(clippy::too_many_arguments)]
fn paused_command<D: VideoDecoder, C: VideoClock>(
    decoder: &mut D,
    shared: &Arc<std::sync::Mutex<WorkerState>>,
    duration: u64,
    position_ms: &mut u64,
    playing: &mut bool,
    paused_seek: &mut Option<u64>,
    anchor_master_ms: &mut u64,
    anchor_clock_ms: &mut u64,
    rate: &mut f32,
    clock: &C,
    _pending: &mut std::collections::VecDeque<WorkerCmd>,
    cmd: WorkerCmd,
) -> bool {
    match cmd {
        WorkerCmd::Play => {
            *paused_seek = None;
            *anchor_master_ms = *position_ms;
            *anchor_clock_ms = clock.now_ms();
            if let Ok(mut state) = shared.lock() {
                state.playing = true;
                state.decoding = true;
            }
            *playing = true;
            false
        }
        WorkerCmd::Pause => {
            *playing = false;
            if let Ok(mut state) = shared.lock() {
                state.playing = false;
                state.position_ms = Some(*position_ms);
            }
            // Paused before any picture arrived: show the one at the position.
            if no_frame(shared) {
                *paused_seek = Some(*position_ms);
            }
            false
        }
        WorkerCmd::Seek(ms) => {
            // Same held last kept frame as a drained paused seek (see
            // `apply_worker_seek`).
            let (clip_start_ms, clip_end_ms) = worker_clip_bounds(shared, duration);
            if !*playing
                && let Some(end_ms) = clip_end_ms
                && let Some(held_ms) = held_end_ms(ms, duration, clip_start_ms, Some(end_ms))
            {
                *position_ms = held_ms;
                if let Ok(mut state) = shared.lock() {
                    state.position_ms = Some(*position_ms);
                }
                let _ = publish_last_kept_frame(
                    decoder,
                    shared,
                    duration,
                    position_ms,
                    clip_start_ms,
                    end_ms,
                );
                *paused_seek = None;
                return false;
            }
            let ms = seek_target(ms, duration);
            let _ = decoder.seek(ms);
            *position_ms = ms;
            if let Ok(mut state) = shared.lock() {
                state.position_ms = Some(*position_ms);
            }
            if !*playing {
                match publish_one_frame(decoder, shared, duration, position_ms) {
                    FrameOutcome::Published => *paused_seek = None,
                    FrameOutcome::Done => {
                        publish_last_frame(decoder, shared, duration, position_ms);
                        *paused_seek = None;
                    }
                    FrameOutcome::Retry => *paused_seek = Some(ms),
                }
            }
            false
        }
        WorkerCmd::SetRate(r) => {
            *rate = if r.is_finite() {
                r.clamp(0.5, 2.0)
            } else {
                1.0
            };
            false
        }
        WorkerCmd::Stop => {
            if let Ok(mut state) = shared.lock() {
                state.frame.take();
                state.audio.take();
                state.audio_position_ms = None;
                state.position_ms = None;
                state.playing = false;
            }
            true
        }
    }
}

/// FNV-1a 64-bit content hash for temp-file naming.
#[cfg(not(target_arch = "wasm32"))]
fn content_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes.iter().take(1_000_000) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash ^ (bytes.len() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
}

#[cfg(not(target_arch = "wasm32"))]
fn video_cache_dir() -> Option<std::path::PathBuf> {
    let dir = std::env::temp_dir().join(format!("coursecraft-video-{}", std::process::id()));
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(&dir).ok()?;
    Some(dir)
}

#[cfg(not(target_arch = "wasm32"))]
fn is_matching_cached_file(path: &std::path::Path, expected_len: u64) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() == expected_len)
}

/// Write video bytes atomically to a private temp directory named by content hash.
#[cfg(not(target_arch = "wasm32"))]
fn write_video_bytes(bytes: &[u8]) -> Option<std::path::PathBuf> {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TMP_ID: AtomicU64 = AtomicU64::new(0);

    if bytes.is_empty() || bytes.len() > 512 * 1024 * 1024 {
        return None;
    }
    let expected_len = bytes.len() as u64;
    // Hash the whole file length plus a sample for speed on huge files, but
    // intro-sized files hash fully above via the len mix (take is capped).
    let hash = content_hash(bytes);
    let dir = video_cache_dir()?;
    let path = dir.join(format!("{hash:016x}.mp4"));
    if is_matching_cached_file(&path, expected_len) {
        return Some(path);
    }

    let seq = NEXT_TMP_ID.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!("{hash:016x}.{}.{seq}.tmp", std::process::id()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp).ok()?;
    if file.write_all(bytes).is_err() || file.flush().is_err() {
        drop(file);
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    drop(file);

    match std::fs::rename(&tmp, &path) {
        Ok(()) => Some(path),
        Err(_) => {
            let _ = std::fs::remove_file(&tmp);
            is_matching_cached_file(&path, expected_len).then_some(path)
        }
    }
}

/// Length of an audio or video file in milliseconds, when it can be read.
///
/// The editor uses it to stretch a slide to fit media placed on it. `None`
/// on the web and for files the decoders cannot open.
#[must_use]
pub fn media_duration_ms(kind: MediaKind, src: &str, bytes: &[u8]) -> Option<u64> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (kind, src, bytes);
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        match kind {
            MediaKind::Audio => audio_duration_ms(src, bytes),
            MediaKind::Video => {
                // Probe off-thread with a short timeout so a slow or hung OS
                // decoder never freezes the UI thread.
                let bytes = Arc::<[u8]>::from(bytes);
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let ms = write_video_bytes(&bytes)
                        .and_then(|path| coursecraft_video::VideoFile::open(&path).ok())
                        .map(|file| file.duration_ms())
                        .filter(|ms| *ms > 0);
                    let _ = tx.send(ms);
                });
                rx.recv_timeout(std::time::Duration::from_millis(500))
                    .ok()
                    .flatten()
            }
        }
    }
}

/// Audio length from the container's headers, without decoding. Only a file
/// whose headers give no length (an MP3 without a Xing frame) is decoded to
/// count it, within the sound memory budget.
#[cfg(not(target_arch = "wasm32"))]
fn audio_duration_ms(src: &str, bytes: &[u8]) -> Option<u64> {
    let ext = sound::ext_hint(src);
    match coursecraft_codecs::header_duration_ms(bytes, ext.as_deref()) {
        Ok(Some(ms)) => Some(ms).filter(|ms| *ms > 0),
        Ok(None) => pcm_duration_ms(&*decode_sound(src, bytes)?),
        Err(_) => None,
    }
}

/// Length of decoded PCM in milliseconds; `None` when empty.
#[cfg(not(target_arch = "wasm32"))]
fn pcm_duration_ms(pcm: &coursecraft_codecs::Pcm) -> Option<u64> {
    let per_second = u64::from(pcm.sample_rate).saturating_mul(u64::from(pcm.channels));
    if per_second == 0 {
        return None;
    }
    let samples = u64::try_from(pcm.samples.len()).ok()?;
    Some(samples.saturating_mul(1000) / per_second).filter(|ms| *ms > 0)
}

/// Length and waveform of an audio clip, from one decode.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AudioAnalysis {
    /// Length in milliseconds, when the file can be read.
    pub duration_ms: Option<u64>,
    /// Peak envelope (`0.0..=1.0`), as [`audio_peak_envelope`] returns it.
    pub peaks: Option<Vec<f32>>,
}

/// Decode `bytes` once and derive the clip's length and peak envelope. It
/// decodes the whole file: call it through [`spawn_audio_analysis`] from a
/// thread that must stay responsive. Empty on wasm.
#[must_use]
pub fn analyze_audio(src: &str, bytes: &[u8], max_peaks: usize) -> AudioAnalysis {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (src, bytes, max_peaks);
        AudioAnalysis::default()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Some(pcm) = decode_sound(src, bytes) else {
            return AudioAnalysis::default();
        };
        AudioAnalysis {
            duration_ms: pcm_duration_ms(&pcm),
            peaks: pcm_peaks(&pcm, max_peaks),
        }
    }
}

/// [`analyze_audio`] on a worker thread: the receiver gets one result. The UI
/// thread polls it with `try_recv` and never waits on the decode. On wasm the
/// (empty) result is ready at once.
#[must_use]
pub fn spawn_audio_analysis(
    src: &str,
    bytes: Arc<[u8]>,
    max_peaks: usize,
) -> std::sync::mpsc::Receiver<AudioAnalysis> {
    let (tx, rx) = std::sync::mpsc::channel();
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (src, bytes, max_peaks);
        let _ = tx.send(AudioAnalysis::default());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let src = src.to_owned();
        let spawned = std::thread::Builder::new()
            .name("coursecraft-audio-analysis".to_owned())
            .spawn(move || {
                let analysis = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    analyze_audio(&src, &bytes, max_peaks)
                }))
                .unwrap_or_default();
                let _ = tx.send(analysis);
            });
        if let Err(error) = spawned {
            log::warn!("could not start the audio analysis thread: {error}");
        }
    }
    rx
}

/// Maximum number of peaks computed for a timeline audio waveform.
pub const MAX_WAVEFORM_PEAKS: usize = 2_000;

/// Compute a peak amplitude envelope (`0.0..=1.0`, at most `max_peaks` entries)
/// for an audio clip, or `None` when the file cannot be decoded (or on wasm).
/// It decodes the whole file: from the UI thread, use [`spawn_audio_analysis`].
#[must_use]
pub fn audio_peak_envelope(src: &str, bytes: &[u8], max_peaks: usize) -> Option<Vec<f32>> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (src, bytes, max_peaks);
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        audio_peak_envelope_native(src, bytes, max_peaks)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn audio_peak_envelope_native(src: &str, bytes: &[u8], max_peaks: usize) -> Option<Vec<f32>> {
    if max_peaks == 0 || bytes.is_empty() {
        return None;
    }
    pcm_peaks(&*decode_sound(src, bytes)?, max_peaks)
}

/// Peak envelope of decoded PCM: at most `max_peaks` (and
/// [`MAX_WAVEFORM_PEAKS`]) buckets of whole frames.
#[cfg(not(target_arch = "wasm32"))]
fn pcm_peaks(pcm: &coursecraft_codecs::Pcm, max_peaks: usize) -> Option<Vec<f32>> {
    let max_peaks = max_peaks.min(MAX_WAVEFORM_PEAKS);
    if max_peaks == 0 {
        return None;
    }
    let channels = usize::from(pcm.channels).max(1);
    let frames = pcm.samples.len() / channels;
    if frames == 0 {
        return None;
    }
    let num_peaks = frames.min(max_peaks);
    let mut peaks = Vec::with_capacity(num_peaks);
    for i in 0..num_peaks {
        let start = i.saturating_mul(frames) / num_peaks;
        let end = ((i + 1).saturating_mul(frames) / num_peaks)
            .max(start + 1)
            .min(frames);
        let bucket = pcm
            .samples
            .get(start.saturating_mul(channels)..end.saturating_mul(channels))
            .unwrap_or(&[]);
        let peak = bucket
            .iter()
            .map(|s| s.abs())
            .filter(|amp| amp.is_finite())
            .fold(0.0_f32, |peak, amp| peak.max(amp.min(1.0)));
        peaks.push(peak);
    }
    Some(peaks)
}

/// Kind of media asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaKind {
    Audio,
    Video,
}

/// The caption look a web backend paints its caption box with, already
/// resolved to screen pixels by the player (see `resolve_caption_style` in the
/// course crate). Plain data so this crate needs no course types.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptionLook {
    /// Font family name; `None` uses the system UI font.
    pub font: Option<String>,
    /// Font size in screen pixels.
    pub font_px: f32,
    /// Text colour.
    pub text: [u8; 3],
    /// Background colour.
    pub background: [u8; 3],
    /// Background opacity, `0.0..=1.0`.
    pub background_alpha: f32,
    /// The box sits at the top of the video instead of the bottom.
    pub top: bool,
    /// Padding inside the box, in pixels.
    pub padding_px: f32,
    /// Corner radius in pixels.
    pub radius_px: f32,
    /// Gap between the box and the video edge, in pixels.
    pub margin_px: f32,
}

impl Default for CaptionLook {
    fn default() -> Self {
        Self {
            font: None,
            font_px: 16.0,
            text: [255, 255, 255],
            background: [0, 0, 0],
            background_alpha: 0.78,
            top: false,
            padding_px: 5.0,
            radius_px: 4.0,
            margin_px: 8.0,
        }
    }
}

fn sanitize_px(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// The CSS declarations that position the 80 % centred DOM caption container
/// over a video at `rect` (`[x, y, w, h]` in CSS pixels). Pure so it can be
/// tested without a browser; non-finite numbers fall back to safe values.
#[must_use]
pub fn caption_container_css(look: &CaptionLook, rect: [f32; 4]) -> Vec<(&'static str, String)> {
    let [x, y, w, h] = rect.map(|v| if v.is_finite() { v } else { 0.0 });
    let w = w.max(0.0);
    let h = h.max(0.0);
    let margin = sanitize_px(look.margin_px);
    let (top, transform) = if look.top {
        (y + margin, "none")
    } else {
        (y + h - margin, "translateY(-100%)")
    };
    vec![
        ("left", format!("{}px", x + w * 0.1)),
        ("width", format!("{}px", w * 0.8)),
        ("top", format!("{top}px")),
        ("transform", transform.to_owned()),
        ("text-align", "center".to_owned()),
    ]
}

/// The CSS declarations that paint the inner DOM caption box so it hugs its
/// text with the same padding, radius, font, and colours as Preview.
#[must_use]
pub fn caption_box_css(look: &CaptionLook) -> Vec<(&'static str, String)> {
    let family = look
        .font
        .as_deref()
        .map(|name| {
            name.chars()
                .filter(|c| !matches!(c, '"' | '\\' | ';' | '{' | '}' | '<' | '>' | '\n' | '\r'))
                .collect::<String>()
        })
        .filter(|name| !name.trim().is_empty())
        .map_or_else(
            || "system-ui, -apple-system, 'Segoe UI', sans-serif".to_owned(),
            |name| format!("\"{name}\", system-ui, -apple-system, 'Segoe UI', sans-serif"),
        );
    let alpha = if look.background_alpha.is_finite() {
        look.background_alpha.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let [tr, tg, tb] = look.text;
    let [br, bg, bb] = look.background;
    vec![
        ("display", "inline-block".to_owned()),
        ("max-width", "100%".to_owned()),
        ("box-sizing", "border-box".to_owned()),
        ("white-space", "pre-wrap".to_owned()),
        ("overflow-wrap", "break-word".to_owned()),
        ("font-family", family),
        ("font-size", format!("{}px", sanitize_px(look.font_px))),
        ("color", format!("rgb({tr}, {tg}, {tb})")),
        ("background", format!("rgba({br}, {bg}, {bb}, {alpha:.3})")),
        ("padding", format!("{}px", sanitize_px(look.padding_px))),
        (
            "border-radius",
            format!("{}px", sanitize_px(look.radius_px)),
        ),
    ]
}

/// Why a play did not start or stopped without finishing. Neither is "ended".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MediaFailure {
    /// The file could not be loaded or decoded (a bad file, an unsupported
    /// format, a broken element). Trying again may help.
    LoadFailed,
    /// The browser refused to start sound or video without a tap. The element is
    /// fine; playing it again from a tap works.
    AutoplayBlocked,
}

/// Abstract media playback backend.
pub trait MediaBackend {
    /// Play or resume media playback.
    /// Bytes for src come from the app's MediaSource; `kind` is Audio or Video.
    fn play(&mut self, object: &str, src: &str, kind: MediaKind, bytes: Arc<[u8]>);
    /// Play or resume media directly from a URL (streaming without buffering
    /// the whole file into RAM). Returns `true` if the backend handles URL
    /// streaming, or `false` if the caller should fall back to [`MediaBackend::play`].
    fn play_url(&mut self, _object: &str, _src: &str, _kind: MediaKind, _url: &str) -> bool {
        false
    }
    /// Hint that `url` for `src` (`kind`) may be needed soon. Default is a no-op.
    fn preload_url(&mut self, _src: &str, _kind: MediaKind, _url: &str) {}
    /// Register a callback invoked when an asynchronous backend event arrives
    /// so the host can wake its UI loop without 60 fps polling. Default is a no-op.
    fn set_repaint_callback(&mut self, _cb: Arc<dyn Fn() + Send + Sync>) {}
    /// Pause playback of the given media object.
    fn pause(&mut self, object: &str);
    /// Stop playback of the given media object and reset its position.
    fn stop(&mut self, object: &str);
    /// Stop all active media playback and reset.
    fn stop_all(&mut self);
    /// Move playback of the given media object to `ms`. Seeking past the end
    /// ends the media normally.
    fn seek(&mut self, object: &str, ms: u64);
    /// Set player volume (`0.0`–`1.0`) for current and later media. NaN becomes
    /// `0.0`; infinities and out-of-range values are clamped.
    fn set_volume(&mut self, volume: f32);
    /// Set one object's own volume (`0.0`–`1.0`). The effective level of the
    /// object is the player volume times this object volume. NaN becomes `0.0`;
    /// infinities and out-of-range values are clamped. Default is a no-op.
    fn set_object_volume(&mut self, _object: &str, _volume: f32) {}
    /// Set the playback rate (`0.5`–`2.0`) for current and later media. The
    /// default does nothing; only backends that return `true` from
    /// [`MediaBackend::supports_rate`] need to act on it.
    fn set_rate(&mut self, _rate: f32) {}
    /// Whether this backend can really change the playback rate. The player
    /// hides its speed control when this is `false`, so the slide clock never
    /// runs faster than the narration.
    fn supports_rate(&self) -> bool {
        false
    }
    /// Objects whose media finished since the last call (the app turns them into Input::MediaEnded).
    fn take_ended(&mut self) -> Vec<String>;
    /// Objects whose play failed since the last call, and why. A failure is not an
    /// end: the host decides what to do (the player shows a tap-to-play or retry
    /// control; hosts without one treat it as ended). The default reports none,
    /// which is right for backends that report every failure as an end.
    fn take_failures(&mut self) -> Vec<(String, MediaFailure)> {
        Vec::new()
    }
    /// Current playback position of the given media object in milliseconds,
    /// `Some(ms)` while playing or paused, and `None` when stopped, ended, or
    /// unstarted.
    fn position_ms(&self, object: &str) -> Option<u64>;
    /// Total duration of the loaded media for `object` in milliseconds, when known.
    /// Default is `None`.
    fn duration_ms(&self, _object: &str) -> Option<u64> {
        None
    }
    /// Set the fade gain multiplier (`0.0`–`1.0`) for `object`.
    /// Composes multiplicatively with player volume and object volume. Default is a no-op.
    fn set_object_fade_gain(&mut self, _object: &str, _gain: f32) {}
    /// Configure fade envelope parameters for `object` so backends that render
    /// sample-accurate envelopes (e.g. desktop PCM audio) can apply them directly.
    /// Default is a no-op.
    fn configure_object_fade(
        &mut self,
        _object: &str,
        _trim_start_ms: u64,
        _trim_end_ms: Option<u64>,
        _fade_in_ms: u64,
        _fade_out_ms: u64,
    ) {
    }
    /// Tell the backend where `object`'s kept clip starts and ends in file
    /// time and which parts are removed, so a seek that leaves a removed
    /// part is never treated as a no-op and a paused seek to the effective
    /// end holds the last kept frame instead of the first removed one.
    /// `removed_ms` holds half-open `[start_ms, end_ms)` ranges in file
    /// time. Default is a no-op.
    fn configure_object_clip(
        &mut self,
        _object: &str,
        _effective_start_ms: u64,
        _effective_end_ms: Option<u64>,
        _removed_ms: &[(u64, u64)],
    ) {
    }
    /// Wasm video only: position/size/visibility of each video's element in CSS px; desktop no-op.
    fn layout_video(&mut self, object: &str, rect: Option<[f32; 4]>);
    /// Wasm video only: position/size/visibility with optional visible crop and chrome cutouts.
    fn layout_video_clipped(&mut self, object: &str, layout: VideoOverlayLayout<'_>) {
        self.layout_video(object, layout.rect);
    }
    /// Wasm video only: show or clear the caption text drawn over one video.
    /// The default does nothing, which is right for audio and for desktop.
    fn show_caption(&mut self, _object: &str, _text: Option<&str>) {}
    /// Wasm video only: the resolved caption look for every caption box. The
    /// default does nothing, which is right for desktop (the player frame
    /// draws those captions).
    fn set_caption_look(&mut self, _look: &CaptionLook) {}
    /// Whether this backend draws video captions itself (a DOM box over the
    /// video). When `false`, the player frame draws video captions like audio
    /// ones. Default `false`, which is right for desktop.
    fn shows_video_captions(&self) -> bool {
        false
    }
    /// Desktop video: newest decoded frame for `object`, if any. Never blocks.
    /// Default is `None` (poster / wasm).
    fn video_frame(&self, _object: &str) -> Option<Arc<VideoFrame>> {
        let _ = _object;
        None
    }
    /// Desktop video: the painter shows `object` `shown_px` physical pixels
    /// wide, so later frames need be no wider. Default does nothing (wasm,
    /// where the browser scales the element).
    fn request_video_width(&self, object: &str, shown_px: f32) {
        let _ = (object, shown_px);
    }
    /// Wasm video only: shortest still-frame refresh interval (ms) across any
    /// covered, playing, non-tainted video tracks, or `None` when none need
    /// periodic still-frame refreshes.
    fn still_refresh_interval_ms(&self) -> Option<u32> {
        None
    }
    /// Desktop video: whether `object` is decoding real video (as opposed to
    /// a simulated-clock fallback when decoding fails). Default is `false`.
    fn is_video_decoding(&self, _object: &str) -> bool {
        let _ = _object;
        false
    }
    /// Desktop video: plain-language error message if decoding failed.
    fn video_error(&self, _object: &str) -> Option<&str> {
        let _ = _object;
        None
    }
    /// Whether this backend has reported that no audio output device is
    /// available. Default is `false`. The desktop backend sets it once
    /// opening the default audio stream has failed.
    fn no_device(&self) -> bool {
        false
    }
}

/// The MIME type a web media element needs for the file named `src`, by extension.
/// The match ignores case, so `CLIP.MP4` is video like `clip.mp4`, and any
/// `?`/`#` suffix or trailing spaces after the extension are ignored too
/// (`tone.wav?draft` is still a WAV). An unknown extension gets no type,
/// so the browser sniffs the bytes instead of refusing an octet-stream.
#[must_use]
pub fn mime_for_src(src: &str) -> &'static str {
    let clean = src.split(['?', '#']).next().unwrap_or(src).trim_end();
    let src = clean.to_ascii_lowercase();
    let src = src.as_str();
    if src.ends_with(".mp3") {
        "audio/mpeg"
    } else if src.ends_with(".wav") {
        "audio/wav"
    } else if src.ends_with(".ogg") {
        "audio/ogg"
    } else if src.ends_with(".m4a") {
        "audio/mp4"
    } else if src.ends_with(".mp4") {
        "video/mp4"
    } else if src.ends_with(".webm") {
        "video/webm"
    } else {
        ""
    }
}

/// Clamp a player volume into `0.0..=1.0`, turning NaN into silence.
#[must_use]
pub fn sanitize_volume(volume: f32) -> f32 {
    if volume.is_nan() {
        0.0
    } else {
        volume.clamp(0.0, 1.0)
    }
}

// The reserved course soundtrack id is shared with coursecraft-course,
// which is deliberately not a dependency of this backend crate.
fn track_rate(object: &str, rate: f32) -> f32 {
    if object == "Course.BackgroundAudio" {
        1.0
    } else {
        rate
    }
}

// ---------------------------------------------------------------- NullBackend

/// Latest clipped video layout recorded by [`NullBackend::layout_video_clipped`].
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedVideoClip {
    /// Video element bounds `[x, y, w, h]`, or `None` when hidden.
    pub rect: Option<[f32; 4]>,
    /// 2D affine transform around `rect`'s centre.
    pub transform: OverlayTransform,
    /// Optional local-space wipe reveal `[min_x, min_y, max_x, max_y]`.
    pub local_clip: Option<[f32; 4]>,
    /// Effective opacity in `[0.0, 1.0]`.
    pub opacity: f32,
    /// Visible crop bounds `[x, y, w, h]`, if any.
    pub visible_clip: Option<[f32; 4]>,
    /// Chrome cutout rectangles passed for the video element.
    pub cutouts: Vec<[f32; 4]>,
    /// Chrome cutout rectangles passed for DOM captions.
    pub caption_cutouts: Vec<[f32; 4]>,
    /// Still-frame fallback flag.
    pub needs_still: bool,
    /// Whether the video is covered by a dialog layer.
    pub covered_by_dialog: bool,
}

#[derive(Debug, Default)]
struct NullBackendInner {
    rate: f32,
    play_rates: Vec<(String, f32)>,
    calls: Vec<String>,
    ended: Vec<String>,
    failures: Vec<(String, MediaFailure)>,
    playing: std::collections::HashSet<String>,
    paused: std::collections::HashSet<String>,
    positions: std::collections::HashMap<String, u64>,
    volume: f32,
    object_volumes: std::collections::HashMap<String, f32>,
    video_clips: std::collections::HashMap<String, RecordedVideoClip>,
}

/// Null media playback backend for headless operation and unit tests.
#[derive(Debug, Clone)]
pub struct NullBackend {
    inner: Arc<std::sync::Mutex<NullBackendInner>>,
}

impl Default for NullBackend {
    fn default() -> Self {
        Self {
            inner: Arc::new(std::sync::Mutex::new(NullBackendInner {
                rate: 1.0,
                volume: 1.0,
                ..NullBackendInner::default()
            })),
        }
    }
}

impl NullBackend {
    /// Snapshot the effective rate at each start or resume.
    #[must_use]
    pub fn recorded_play_rates(&self) -> Vec<(String, f32)> {
        self.inner
            .lock()
            .map(|inner| inner.play_rates.clone())
            .unwrap_or_default()
    }

    /// Latest clipped video layout recorded for `object`, if any.
    #[must_use]
    pub fn last_video_clip(&self, object: &str) -> Option<RecordedVideoClip> {
        self.inner
            .lock()
            .ok()
            .and_then(|inner| inner.video_clips.get(object).cloned())
    }

    /// Create a new empty [`NullBackend`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Mark an object's media as ended, to be returned by [`take_ended`].
    pub fn mark_ended(&self, object: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.playing.remove(object);
            inner.paused.remove(object);
            inner.positions.remove(object);
            inner.ended.push(object.to_string());
        }
    }

    /// Report that `object`'s play failed, to be returned by [`MediaBackend::take_failures`].
    pub fn mark_failed(&self, object: &str, failure: MediaFailure) {
        if let Ok(mut inner) = self.inner.lock() {
            if failure == MediaFailure::LoadFailed {
                inner.playing.remove(object);
                inner.positions.remove(object);
            }
            inner.failures.push((object.to_string(), failure));
        }
    }

    /// Set the reported playback position for an object, for tests.
    pub fn set_position_ms(&self, object: &str, position_ms: u64) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.positions.insert(object.to_string(), position_ms);
        }
    }

    /// Return all recorded call signatures.
    #[must_use]
    pub fn recorded_calls(&self) -> Vec<String> {
        self.inner
            .lock()
            .map(|i| i.calls.clone())
            .unwrap_or_default()
    }

    /// Check if the given object is currently in the playing state.
    #[must_use]
    pub fn is_playing(&self, object: &str) -> bool {
        self.inner
            .lock()
            .map(|i| i.playing.contains(object))
            .unwrap_or(false)
    }

    /// Check if the given object is currently in the paused state.
    #[must_use]
    pub fn is_paused(&self, object: &str) -> bool {
        self.inner
            .lock()
            .map(|i| i.paused.contains(object))
            .unwrap_or(false)
    }

    /// Last volume set on this backend.
    #[must_use]
    pub fn volume(&self) -> f32 {
        self.inner.lock().map(|i| i.volume).unwrap_or(1.0)
    }

    /// Last volume set for `object`, if any.
    #[must_use]
    pub fn object_volume(&self, object: &str) -> Option<f32> {
        self.inner.lock().ok()?.object_volumes.get(object).copied()
    }
}

impl MediaBackend for NullBackend {
    fn set_rate(&mut self, rate: f32) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.rate = rate;
        }
    }

    fn play_url(&mut self, object: &str, src: &str, kind: MediaKind, _url: &str) -> bool {
        self.play(object, src, kind, Arc::from([]));
        true
    }

    fn play(&mut self, object: &str, src: &str, _kind: MediaKind, _bytes: Arc<[u8]>) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.ended.retain(|id| id != object);
            inner.failures.retain(|(id, _)| id != object);
            let rate = track_rate(object, inner.rate);
            inner.play_rates.push((object.to_owned(), rate));
            if inner.paused.remove(object) {
                inner.calls.push(format!("resume:{object}:{src}"));
            } else {
                inner.calls.push(format!("play:{object}:{src}"));
            }
            inner.playing.insert(object.to_string());
            inner.positions.entry(object.to_string()).or_insert(0);
        }
    }

    fn pause(&mut self, object: &str) {
        if let Ok(mut inner) = self.inner.lock()
            && inner.playing.remove(object)
        {
            inner.paused.insert(object.to_string());
            inner.calls.push(format!("pause:{object}"));
        }
    }

    fn stop(&mut self, object: &str) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.ended.retain(|id| id != object);
            inner.failures.retain(|(id, _)| id != object);
            inner.playing.remove(object);
            inner.paused.remove(object);
            inner.positions.remove(object);
            inner.calls.push(format!("stop:{object}"));
        }
    }

    fn stop_all(&mut self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.ended.clear();
            inner.failures.clear();
            inner.playing.clear();
            inner.paused.clear();
            inner.positions.clear();
            inner.calls.push("stop_all".to_string());
        }
    }

    fn seek(&mut self, object: &str, ms: u64) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.calls.push(format!("seek:{object}:{ms}"));
            inner.positions.insert(object.to_string(), ms);
        }
    }

    fn set_volume(&mut self, volume: f32) {
        if let Ok(mut inner) = self.inner.lock() {
            let volume = sanitize_volume(volume);
            inner.volume = volume;
            inner.calls.push(format!("volume:{volume}"));
        }
    }

    fn set_object_volume(&mut self, object: &str, volume: f32) {
        if let Ok(mut inner) = self.inner.lock() {
            let volume = sanitize_volume(volume);
            inner.object_volumes.insert(object.to_owned(), volume);
            inner
                .calls
                .push(format!("set_object_volume:{object}:{volume}"));
        }
    }

    fn take_ended(&mut self) -> Vec<String> {
        if let Ok(mut inner) = self.inner.lock() {
            std::mem::take(&mut inner.ended)
        } else {
            Vec::new()
        }
    }

    fn take_failures(&mut self) -> Vec<(String, MediaFailure)> {
        if let Ok(mut inner) = self.inner.lock() {
            std::mem::take(&mut inner.failures)
        } else {
            Vec::new()
        }
    }

    fn position_ms(&self, object: &str) -> Option<u64> {
        let inner = self.inner.lock().ok()?;
        if inner.playing.contains(object) || inner.paused.contains(object) {
            Some(inner.positions.get(object).copied().unwrap_or(0))
        } else {
            None
        }
    }

    fn layout_video(&mut self, object: &str, rect: Option<[f32; 4]>) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.calls.push(format!("layout_video:{object}:{rect:?}"));
        }
    }

    fn layout_video_clipped(&mut self, object: &str, layout: VideoOverlayLayout<'_>) {
        self.layout_video(object, layout.rect);
        if let Ok(mut inner) = self.inner.lock() {
            inner.video_clips.insert(
                object.to_string(),
                RecordedVideoClip {
                    rect: layout.rect,
                    transform: layout.transform,
                    local_clip: layout.local_clip,
                    opacity: layout.opacity,
                    visible_clip: layout.visible_clip,
                    cutouts: layout.cutouts.to_vec(),
                    caption_cutouts: layout.caption_cutouts.to_vec(),
                    needs_still: layout.needs_still,
                    covered_by_dialog: layout.covered_by_dialog,
                },
            );
        }
    }

    fn set_caption_look(&mut self, look: &CaptionLook) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.calls.push(format!(
                "caption_look:{:.1}:{}:{:.2}",
                look.font_px,
                if look.top { "top" } else { "bottom" },
                look.background_alpha
            ));
        }
    }
}

// ---------------------------------------------------------------- RodioBackend

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn pcm_to_f32(samples: &[i16]) -> Vec<f32> {
    samples
        .iter()
        .map(|s| {
            let f = f32::from(*s) / 32768.0;
            if f.is_finite() { f } else { 0.0 }
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
struct MediaClock {
    base_media_ms: f64,
    started_at: Option<std::time::Instant>,
    rate: f32,
}

#[cfg(not(target_arch = "wasm32"))]
impl MediaClock {
    fn new(now: std::time::Instant, base_media_ms: u64, rate: f32, playing: bool) -> Self {
        Self {
            base_media_ms: base_media_ms as f64,
            started_at: playing.then_some(now),
            rate,
        }
    }

    fn position_ms(&self, now: std::time::Instant) -> u64 {
        let pos = match self.started_at {
            Some(t0) => {
                let elapsed_ms = now.saturating_duration_since(t0).as_secs_f64() * 1000.0;
                self.base_media_ms + elapsed_ms * f64::from(self.rate)
            }
            None => self.base_media_ms,
        };
        if !pos.is_finite() || pos <= 0.0 {
            0
        } else if pos >= u64::MAX as f64 {
            u64::MAX
        } else {
            pos.round() as u64
        }
    }

    fn pause(&mut self, now: std::time::Instant) {
        if let Some(t0) = self.started_at.take() {
            let elapsed_ms = now.saturating_duration_since(t0).as_secs_f64() * 1000.0;
            self.base_media_ms += elapsed_ms * f64::from(self.rate);
        }
    }

    fn resume(&mut self, now: std::time::Instant, rate: f32) {
        if self.started_at.is_some() {
            self.set_rate(now, rate);
        } else {
            self.rate = rate;
            self.started_at = Some(now);
        }
    }

    fn set_rate(&mut self, now: std::time::Instant, rate: f32) {
        if let Some(t0) = self.started_at {
            let elapsed_ms = now.saturating_duration_since(t0).as_secs_f64() * 1000.0;
            self.base_media_ms += elapsed_ms * f64::from(self.rate);
            self.started_at = Some(now);
        }
        self.rate = rate;
    }

    fn seek(&mut self, now: std::time::Instant, media_ms: u64, playing: bool) {
        self.base_media_ms = media_ms as f64;
        self.started_at = playing.then_some(now);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn rodio_seek_duration(ms: u64, rate: f32) -> std::time::Duration {
    let secs = (ms as f64 / 1000.0) / f64::from(rate.max(0.01));
    std::time::Duration::try_from_secs_f64(secs).unwrap_or(std::time::Duration::ZERO)
}

#[cfg(not(target_arch = "wasm32"))]
struct RodioTrack {
    /// The file the track plays, so a later `play` of another file under the
    /// same object id (ids are unique per slide only) starts fresh.
    src: String,
    sink: rodio::Sink,
    /// The decoded sound a seek rebuilds the sink from; `None` for a
    /// video's audio track, whose whole decoded PCM a seek rebuilds its
    /// sink from instead (see `video_pcm`), so no sound queued before the
    /// seek can be heard after it.
    pcm: Option<SoundPcm>,
    /// A video's whole decoded audio track, kept so a seek rebuilds the
    /// sink at the new position rather than seeking a sink that may still
    /// hold queued sound from before the seek.
    video_pcm: Option<Arc<AudioPcm>>,
    is_paused: bool,
    clock: MediaClock,
}

/// A sound whose PCM is still decoding on its own thread. Pause and seek
/// update where it starts once the PCM is ready.
#[cfg(not(target_arch = "wasm32"))]
struct PendingSound {
    src: String,
    slot: SharedDecode,
    start_ms: u64,
    paused: bool,
}

/// Desktop media playback backend using `rodio` and OS video decoding.
///
/// Desktop video decodes on a worker thread (see [`WorkerHandle`]); the audio
/// track plays through the rodio sink and is the master clock when present.
#[cfg(not(target_arch = "wasm32"))]
pub struct RodioBackend {
    stream: Option<rodio::OutputStream>,
    no_device_mode: bool,
    warned_no_device: bool,
    warned_video: bool,
    tracks: std::collections::HashMap<String, RodioTrack>,
    videos: std::collections::HashMap<String, WorkerHandle>,
    last_frames: std::collections::HashMap<String, Arc<VideoFrame>>,
    video_errors: std::collections::HashMap<String, String>,
    ended: Vec<String>,
    volume: f32,
    rate: f32,
    /// Per-object volume, applied on top of the player volume. Missing is 1.0.
    object_volumes: std::collections::HashMap<String, f32>,
    /// Per-object fade gain multiplier, applied when the track does not use
    /// sample-level `PcmSource` envelopes (e.g. video audio). Missing is 1.0.
    fade_gains: std::collections::HashMap<String, f32>,
    /// Per-object fade envelope config for `PcmSource`.
    fade_configs: std::collections::HashMap<String, sound::FadeConfig>,
    /// Per-object kept-clip bounds and removed parts in file time, handed to
    /// each video worker so a paused seek to the effective end holds the
    /// last kept frame (even when the clip was configured before the file
    /// opened).
    clip_bounds: std::collections::HashMap<String, DesktopClipBounds>,
    /// Decoded sounds, so a replay or a seek does not decode again.
    sounds: SoundCache,
    /// Sound decodes running on their own threads, by file.
    decoding: std::collections::HashMap<SoundKey, SharedDecode>,
    /// Sounds asked to play whose PCM is not decoded yet, by object.
    pending: std::collections::HashMap<String, PendingSound>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Default)]
struct DesktopClipBounds {
    effective_start_ms: u64,
    effective_end_ms: Option<u64>,
    removed_ms: Vec<(u64, u64)>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for RodioBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl RodioBackend {
    /// Create a new [`RodioBackend`]. The audio output stream is opened lazily.
    #[must_use]
    pub fn new() -> Self {
        Self {
            stream: None,
            no_device_mode: false,
            warned_no_device: false,
            warned_video: false,
            tracks: std::collections::HashMap::new(),
            videos: std::collections::HashMap::new(),
            last_frames: std::collections::HashMap::new(),
            video_errors: std::collections::HashMap::new(),
            ended: Vec::new(),
            volume: 1.0,
            rate: 1.0,
            object_volumes: std::collections::HashMap::new(),
            fade_gains: std::collections::HashMap::new(),
            fade_configs: std::collections::HashMap::new(),
            clip_bounds: std::collections::HashMap::new(),
            sounds: SoundCache::default(),
            decoding: std::collections::HashMap::new(),
            pending: std::collections::HashMap::new(),
        }
    }

    /// Test constructor simulating an environment with no audio device.
    #[must_use]
    pub fn new_without_device() -> Self {
        Self {
            stream: None,
            no_device_mode: true,
            warned_no_device: false,
            warned_video: false,
            tracks: std::collections::HashMap::new(),
            videos: std::collections::HashMap::new(),
            last_frames: std::collections::HashMap::new(),
            video_errors: std::collections::HashMap::new(),
            ended: Vec::new(),
            volume: 1.0,
            rate: 1.0,
            object_volumes: std::collections::HashMap::new(),
            fade_gains: std::collections::HashMap::new(),
            fade_configs: std::collections::HashMap::new(),
            clip_bounds: std::collections::HashMap::new(),
            sounds: SoundCache::default(),
            decoding: std::collections::HashMap::new(),
            pending: std::collections::HashMap::new(),
        }
    }

    /// The level applied to `object`'s sink: the player volume times the
    /// object's own volume (and fade gain for non-`PcmSource` tracks), all
    /// clamped, so a NaN anywhere means silence.
    fn effective_volume(&self, object: &str) -> f32 {
        let object_volume = self.object_volumes.get(object).copied().unwrap_or(1.0);
        // A fade envelope baked into a `PcmSource` (a plain clip with
        // fades) already carries the fade, so the sink gain must not
        // apply it a second time. A cut clip's fades arrive only through
        // `fade_gains` (clip time cannot be baked into the PCM envelope),
        // so they apply here even on a `PcmSource` track.
        let uses_pcm_fade = self.tracks.get(object).is_some_and(|track| {
            track.pcm.is_some()
                && self
                    .fade_configs
                    .get(object)
                    .is_some_and(|config| config.fade_in_ms > 0 || config.fade_out_ms > 0)
        });
        let fade_gain = if uses_pcm_fade {
            1.0
        } else {
            self.fade_gains.get(object).copied().unwrap_or(1.0)
        };
        sanitize_volume(self.volume) * sanitize_volume(object_volume) * sanitize_volume(fade_gain)
    }

    fn start_video(&mut self, object: &str, src: &str, bytes: Arc<[u8]>) -> bool {
        if self.videos.contains_key(object) {
            return self.resume_video(object);
        }
        self.last_frames.remove(object);
        self.video_errors.remove(object);
        if bytes.is_empty() {
            log::warn!("video '{object}' ({src}) has no decodable bytes");
            self.video_errors
                .insert(object.to_owned(), "Could not decode video".to_owned());
            return false;
        }
        // `write_video_bytes` and `VideoFile::open` run on the worker thread,
        // never here: writing up to 512 MiB and reading the file's tables
        // must not block the UI thread.
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<WorkerCmd>();
        let clip = self.clip_bounds.get(object).cloned().unwrap_or_default();
        let shared = Arc::new(std::sync::Mutex::new(WorkerState {
            decoding: true,
            clip_effective_start_ms: clip.effective_start_ms,
            clip_effective_end_ms: clip.effective_end_ms,
            clip_removed_ms: clip.removed_ms,
            ..WorkerState::default()
        }));
        let shared_thread = Arc::clone(&shared);
        let bytes_for_worker = Arc::clone(&bytes);
        let handle = std::thread::spawn(move || {
            let Some(path) = write_video_bytes(&bytes_for_worker) else {
                if let Ok(mut state) = shared_thread.lock() {
                    state.failed = true;
                    state.decoding = false;
                    state.error = Some("Could not decode video".to_owned());
                }
                return;
            };
            let Ok(file) = coursecraft_video::VideoFile::open(&path) else {
                if let Ok(mut state) = shared_thread.lock() {
                    state.failed = true;
                    state.decoding = false;
                    state.error = Some("Could not decode video".to_owned());
                }
                return;
            };
            let dur = file.duration_ms();
            if dur > 0
                && let Ok(mut state) = shared_thread.lock()
            {
                state.duration_ms = Some(dur);
            }
            if file.has_audio() {
                // The audio track is decoded to PCM on its own dedicated thread
                // (never the UI thread, and never the video worker).
                let audio_shared = Arc::clone(&shared_thread);
                let audio_path = path.clone();
                std::thread::spawn(move || {
                    let Ok(Some(pcm)) = coursecraft_video::VideoFile::decode_audio(&audio_path)
                    else {
                        return;
                    };
                    if let Ok(mut state) = audio_shared.lock() {
                        state.audio = Some(Arc::new(AudioPcm {
                            sample_rate: pcm.sample_rate,
                            channels: pcm.channels,
                            samples: pcm.samples,
                        }));
                    }
                });
            }
            run_video_worker(
                RealDecoder { file },
                cmd_rx,
                shared_thread,
                SystemClock::new(),
            );
        });
        if (self.rate - 1.0).abs() > f32::EPSILON {
            let _ = cmd_tx.send(WorkerCmd::SetRate(self.rate));
        }
        self.videos.insert(
            object.to_string(),
            WorkerHandle {
                cmd_tx,
                shared,
                thread: Some(handle),
            },
        );
        self.resume_video(object)
    }

    fn resume_video(&mut self, object: &str) -> bool {
        if !self.videos.contains_key(object) {
            return false;
        }
        if let Some(worker) = self.videos.get(object) {
            let _ = worker.cmd_tx.send(WorkerCmd::Play);
        }
        // Create the audio sink if the worker has published PCM, then
        // resume it if paused.
        self.poll_video_audio(object);
        // Resume audio too if paused.
        if let Some(track) = self.tracks.get_mut(object)
            && track.is_paused
        {
            track.sink.play();
            track.is_paused = false;
            track.clock.resume(std::time::Instant::now(), self.rate);
        }
        true
    }

    /// Create the rodio sink for a video's decoded PCM once the worker has
    /// published it. The PCM was decoded on the worker thread; here we only
    /// wrap it in a `SamplesBuffer` whose position is the master clock.
    /// Seek, pause, stop and volume then apply to that sink like any track.
    fn poll_video_audio(&mut self, object: &str) {
        if self.tracks.contains_key(object) || self.no_device_mode {
            return;
        }
        if !self.videos.contains_key(object) {
            return;
        }
        let (pcm, playing, position) = {
            let Some(worker) = self.videos.get(object) else {
                return;
            };
            let Ok(state) = worker.shared.lock() else {
                return;
            };
            let Some(pcm) = state.audio.clone() else {
                return;
            };
            (pcm, state.playing, state.position_ms)
        };
        if pcm.sample_rate == 0 || pcm.channels == 0 || pcm.samples.is_empty() {
            return;
        }
        let start_ms = position.unwrap_or(0);
        self.start_video_audio(object, pcm, start_ms, !playing);
    }

    /// Build a video track's sink from its decoded PCM starting at `start_ms`,
    /// stopping any sink the object had first. Slicing from the frame-aligned
    /// sample offset prevents 0 ms samples from leaking before a seek or pause
    /// and lets an EOF seek end immediately instead of restarting at 0 ms.
    fn start_video_audio(&mut self, object: &str, pcm: Arc<AudioPcm>, start_ms: u64, paused: bool) {
        if let Some(old) = self.tracks.remove(object) {
            old.sink.stop();
        }
        let Some(stream) = self.ensure_stream() else {
            return;
        };
        let sink = rodio::Sink::connect_new(stream.mixer());
        sink.set_volume(self.effective_volume(object));
        sink.set_speed(self.rate);
        if paused {
            sink.pause();
        }
        let (slice, effective_ms) = video_audio_slice(&pcm, start_ms);
        if !slice.is_empty() {
            let f32_samples = pcm_to_f32(slice);
            let source =
                rodio::buffer::SamplesBuffer::new(pcm.channels, pcm.sample_rate, f32_samples);
            sink.append(source);
        }
        let clock = MediaClock::new(std::time::Instant::now(), effective_ms, self.rate, !paused);
        self.tracks.insert(
            object.to_string(),
            RodioTrack {
                src: String::new(),
                sink,
                pcm: None,
                video_pcm: Some(pcm),
                is_paused: paused,
                clock,
            },
        );
    }

    fn ensure_stream(&mut self) -> Option<&rodio::OutputStream> {
        if self.no_device_mode {
            if !self.warned_no_device {
                log::warn!("no audio output device available; audio playback disabled");
                self.warned_no_device = true;
            }
            return None;
        }

        if self.stream.is_none() {
            system_audio::hold();
            match rodio::OutputStreamBuilder::open_default_stream() {
                Ok(s) => self.stream = Some(s),
                Err(e) => {
                    if !self.warned_no_device {
                        log::warn!(
                            "failed to open default audio output stream ({e}); audio disabled"
                        );
                        self.warned_no_device = true;
                    }
                    self.no_device_mode = true;
                    return None;
                }
            }
        }

        self.stream.as_ref()
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// Return the tail of `pcm.samples` starting at `start_ms` (frame-aligned)
/// and the effective start timestamp in milliseconds. When `start_ms` is at
/// or past the last whole frame, returns an empty slice so the sink ends
/// immediately instead of restarting from 0 ms.
pub(crate) fn video_audio_slice(pcm: &AudioPcm, start_ms: u64) -> (&[i16], u64) {
    let offset =
        sound::pcm_offset_for_ms(pcm.sample_rate, pcm.channels, pcm.samples.len(), start_ms);
    let channels = usize::from(pcm.channels.max(1));
    let usable_end = pcm.samples.len() - pcm.samples.len() % channels;
    let slice = pcm.samples.get(offset..usable_end).unwrap_or(&[]);
    let effective_ms = if slice.is_empty() && pcm.sample_rate > 0 {
        let total_frames = usable_end / channels;
        let duration_ms = u128::try_from(total_frames)
            .unwrap_or(0)
            .saturating_mul(1000)
            / u128::from(pcm.sample_rate);
        u64::try_from(duration_ms).unwrap_or(u64::MAX).min(start_ms)
    } else {
        start_ms
    };
    (slice, effective_ms)
}

#[cfg(not(target_arch = "wasm32"))]
impl RodioBackend {
    /// Initial sink volume for a `PcmSource` track: applies `fade_gains` when
    /// the PCM envelope is flat (e.g. cut clips whose fades are driven in clip
    /// time), and leaves it at `1.0` when the PCM source bakes its own fade.
    pub(crate) fn sound_start_volume(&self, object: &str, fade: sound::FadeConfig) -> f32 {
        let object_volume = self.object_volumes.get(object).copied().unwrap_or(1.0);
        let fade_gain = if fade.fade_in_ms == 0 && fade.fade_out_ms == 0 {
            self.fade_gains.get(object).copied().unwrap_or(1.0)
        } else {
            1.0
        };
        sanitize_volume(self.volume) * sanitize_volume(object_volume) * sanitize_volume(fade_gain)
    }

    /// Play decoded `pcm` for `object` from `start_ms`, replacing (and so
    /// stopping) any sink the object had. A seek rebuilds the sink here at
    /// the new sample offset instead of seeking the old one.
    fn start_sound(&mut self, object: &str, src: &str, pcm: SoundPcm, start_ms: u64, paused: bool) {
        let fade = self.fade_configs.get(object).copied().unwrap_or_default();
        let volume = self.sound_start_volume(object, fade);
        let rate = track_rate(object, self.rate);
        if let Some(old) = self.tracks.remove(object) {
            old.sink.stop();
        }
        let Some(stream) = self.ensure_stream() else {
            self.ended.push(object.to_string());
            return;
        };
        let sink = rodio::Sink::connect_new(stream.mixer());
        sink.set_volume(volume);
        sink.set_speed(rate);
        if paused {
            sink.pause();
        }
        sink.append(PcmSource::starting_at_with_fade(
            Arc::clone(&pcm),
            start_ms,
            fade,
        ));
        let clock = MediaClock::new(std::time::Instant::now(), start_ms, rate, !paused);
        self.tracks.insert(
            object.to_string(),
            RodioTrack {
                src: src.to_string(),
                sink,
                pcm: Some(pcm),
                video_pcm: None,
                is_paused: paused,
                clock,
            },
        );
    }

    /// Move finished decodes into the cache and start the sounds that were
    /// waiting for them. A sound that failed to decode ends.
    fn poll_pending_sounds(&mut self) {
        let finished: Vec<(SoundKey, DecodeSlot)> = self
            .decoding
            .iter()
            .filter_map(|(key, slot)| decode_result(slot).map(|result| (key.clone(), result)))
            .collect();
        for (key, result) in finished {
            self.decoding.remove(&key);
            if let DecodeSlot::Done(pcm) = result {
                self.sounds.insert(key, pcm);
            }
        }
        let ready: Vec<(String, DecodeSlot)> = self
            .pending
            .iter()
            .filter_map(|(object, pending)| {
                decode_result(&pending.slot).map(|result| (object.clone(), result))
            })
            .collect();
        for (object, result) in ready {
            let Some(pending) = self.pending.remove(&object) else {
                continue;
            };
            match result {
                DecodeSlot::Done(pcm) => {
                    self.start_sound(&object, &pending.src, pcm, pending.start_ms, pending.paused);
                }
                DecodeSlot::Failed | DecodeSlot::Busy => {
                    log::warn!("audio for object '{object}' could not be decoded");
                    self.ended.push(object);
                }
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl MediaBackend for RodioBackend {
    fn play(&mut self, object: &str, src: &str, kind: MediaKind, bytes: Arc<[u8]>) {
        self.ended.retain(|id| id != object);
        if kind == MediaKind::Video {
            // Returns true immediately (worker owns decoding); UI never blocks.
            if self.start_video(object, src, bytes) {
                // Audio PCM is decoded on the worker; poll_video_audio()
                // turns it into a rodio sink on later &mut ticks.
            } else if !self.videos.contains_key(object) {
                // Decode failure: warn once (inside start_video) and report
                // ended immediately so triggers don't hang. Cue-bearing
                // videos are handled by the driver fallback, which suppresses
                // this ended while simulating.
                self.ended.push(object.to_string());
            }
            return;
        }

        // A sound still decoding: resume it if paused, else start it over.
        // Object ids are unique per slide only: a different file under the
        // same id stops the old one and starts fresh.
        if self
            .pending
            .get(object)
            .is_some_and(|pending| !reuse_track(&pending.src, src, false))
        {
            self.pending.remove(object);
        }
        if let Some(pending) = self.pending.get_mut(object) {
            if pending.paused {
                pending.paused = false;
            } else {
                pending.start_ms = 0;
            }
            return;
        }
        if self
            .tracks
            .get(object)
            .is_some_and(|track| !reuse_track(&track.src, src, false))
            && let Some(track) = self.tracks.remove(object)
        {
            track.sink.stop();
        }

        // Resume if already paused
        if let Some(track) = self.tracks.get_mut(object)
            && track.is_paused
        {
            track.sink.play();
            track.is_paused = false;
            track
                .clock
                .resume(std::time::Instant::now(), track_rate(object, self.rate));
            return;
        }

        if self.ensure_stream().is_none() {
            self.ended.push(object.to_string());
            return;
        }

        let key = SoundKey::new(src, &bytes);
        if let Some(pcm) = self.sounds.get(&key) {
            self.start_sound(object, src, pcm, 0, false);
            return;
        }
        // Decode on a thread of its own, never the UI thread; the sound
        // starts once the PCM is ready (see `poll_pending_sounds`).
        if let Some(track) = self.tracks.remove(object) {
            track.sink.stop();
        }
        let slot = Arc::clone(
            self.decoding
                .entry(key)
                .or_insert_with(|| spawn_decode(src, bytes)),
        );
        self.pending.insert(
            object.to_string(),
            PendingSound {
                src: src.to_string(),
                slot,
                start_ms: 0,
                paused: false,
            },
        );
    }

    fn pause(&mut self, object: &str) {
        // Create the audio sink first if PCM is ready so pause applies to it
        // like any audio track.
        self.poll_video_audio(object);
        if let Some(pending) = self.pending.get_mut(object) {
            pending.paused = true;
        }
        if let Some(track) = self.tracks.get_mut(object)
            && !track.is_paused
        {
            track.sink.pause();
            track.is_paused = true;
            track.clock.pause(std::time::Instant::now());
        }
        if let Some(worker) = self.videos.get(object) {
            let _ = worker.cmd_tx.send(WorkerCmd::Pause);
        }
    }

    fn stop(&mut self, object: &str) {
        self.ended.retain(|id| id != object);
        self.clip_bounds.remove(object);
        self.pending.remove(object);
        if let Some(track) = self.tracks.remove(object) {
            track.sink.stop();
        }
        self.videos.remove(object);
        self.last_frames.remove(object);
        self.video_errors.remove(object);
    }

    fn stop_all(&mut self) {
        self.pending.clear();
        self.clip_bounds.clear();
        for (_, track) in self.tracks.drain() {
            track.sink.stop();
        }
        self.videos.clear();
        self.last_frames.clear();
        self.video_errors.clear();
        self.ended.clear();
    }

    fn seek(&mut self, object: &str, ms: u64) {
        // Create the audio sink first so seek applies to it as well.
        self.poll_video_audio(object);
        if let Some(worker) = self.videos.get(object) {
            let _ = worker.cmd_tx.send(WorkerCmd::Seek(ms));
        }
        if let Some(pending) = self.pending.get_mut(object) {
            pending.start_ms = ms;
            return;
        }
        // A sound rebuilds its sink from the cached PCM at the new offset:
        // seeking back (Play again, a scrub left) and forward both work for
        // every format, and nothing is decoded again.
        if let Some((pcm, paused, src)) = self.tracks.get(object).and_then(|track| {
            track
                .pcm
                .as_ref()
                .map(|pcm| (Arc::clone(pcm), track.is_paused, track.src.clone()))
        }) {
            self.start_sound(object, &src, pcm, ms, paused);
            return;
        }
        // A video's audio track rebuilds its sink at the new offset too:
        // seeking the old sink in place could leave sound queued from
        // before the seek (a removed part the runtime just skipped over)
        // audible after it.
        if let Some((pcm, paused)) = self.tracks.get(object).and_then(|track| {
            track
                .video_pcm
                .as_ref()
                .map(|pcm| (Arc::clone(pcm), track.is_paused))
        }) {
            self.start_video_audio(object, pcm, ms, paused);
            return;
        }
        if let Some(track) = self.tracks.get_mut(object) {
            let now = std::time::Instant::now();
            let position = rodio_seek_duration(ms, track_rate(object, self.rate));
            if let Err(error) = track.sink.try_seek(position) {
                log::warn!("seek to {ms} ms failed for object '{object}' ({error})");
                // A format that cannot seek plays from the start instead.
                if track.sink.try_seek(std::time::Duration::ZERO).is_err() {
                    log::warn!("object '{object}' cannot seek; keeping its position");
                } else {
                    track.clock.seek(now, 0, !track.is_paused);
                }
            } else {
                track.clock.seek(now, ms, !track.is_paused);
            }
        }
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume = sanitize_volume(volume);
        for (object, track) in &self.tracks {
            track.sink.set_volume(self.effective_volume(object));
        }
    }

    fn set_object_volume(&mut self, object: &str, volume: f32) {
        self.object_volumes
            .insert(object.to_owned(), sanitize_volume(volume));
        if let Some(track) = self.tracks.get(object) {
            track.sink.set_volume(self.effective_volume(object));
        }
    }

    fn set_object_fade_gain(&mut self, object: &str, gain: f32) {
        self.fade_gains
            .insert(object.to_owned(), sanitize_volume(gain));
        // `effective_volume` decides whether the baked-in PCM fade or this
        // gain applies, so the sink level is always refreshed here.
        if let Some(track) = self.tracks.get(object) {
            track.sink.set_volume(self.effective_volume(object));
        }
    }

    fn configure_object_fade(
        &mut self,
        object: &str,
        trim_start_ms: u64,
        trim_end_ms: Option<u64>,
        fade_in_ms: u64,
        fade_out_ms: u64,
    ) {
        self.fade_configs.insert(
            object.to_owned(),
            sound::FadeConfig {
                trim_start_ms,
                trim_end_ms,
                fade_in_ms,
                fade_out_ms,
            },
        );
    }

    fn configure_object_clip(
        &mut self,
        object: &str,
        effective_start_ms: u64,
        effective_end_ms: Option<u64>,
        removed_ms: &[(u64, u64)],
    ) {
        self.clip_bounds.insert(
            object.to_owned(),
            DesktopClipBounds {
                effective_start_ms,
                effective_end_ms,
                removed_ms: removed_ms.to_vec(),
            },
        );
        // A worker that is already running reads its bounds from the
        // shared state, so refresh them there too.
        if let Some(worker) = self.videos.get(object)
            && let Ok(mut state) = worker.shared.lock()
        {
            state.clip_effective_start_ms = effective_start_ms;
            state.clip_effective_end_ms = effective_end_ms;
            state.clip_removed_ms = removed_ms.to_vec();
        }
    }

    fn set_rate(&mut self, rate: f32) {
        self.rate = if rate.is_finite() {
            rate.clamp(0.5, 2.0)
        } else {
            1.0
        };
        let now = std::time::Instant::now();
        for (object, track) in &mut self.tracks {
            let rate = track_rate(object, self.rate);
            track.sink.set_speed(rate);
            track.clock.set_rate(now, rate);
        }
        for worker in self.videos.values() {
            let _ = worker.cmd_tx.send(WorkerCmd::SetRate(self.rate));
        }
    }

    fn supports_rate(&self) -> bool {
        true
    }

    fn take_ended(&mut self) -> Vec<String> {
        // Start sounds whose PCM finished decoding (or end the ones that failed).
        self.poll_pending_sounds();
        // Turn any newly published PCM into a rodio sink so the audio clock
        // takes over as master clock without needing a separate &mut tick.
        let video_objects: Vec<String> = self.videos.keys().cloned().collect();
        for obj in video_objects {
            self.poll_video_audio(&obj);
        }
        let mut finished = Vec::new();
        let now = std::time::Instant::now();
        for (obj, track) in &self.tracks {
            // A paused track whose clock already reached the end of its PCM
            // finished in the race with the pause: report it ended too, so
            // the runtime can keep the end for the resume instead of the
            // element restarting from zero then.
            let reached_end = track
                .pcm
                .as_ref()
                .and_then(|pcm| pcm_duration_ms(pcm))
                .is_some_and(|dur| dur > 0 && track.clock.position_ms(now) >= dur);
            if track.sink.empty()
                && !self.videos.contains_key(obj)
                && (!track.is_paused || reached_end)
            {
                finished.push(obj.clone());
            }
        }
        for obj in &finished {
            self.tracks.remove(obj);
        }
        // Publish each video's audio-sink position to its worker: while a
        // sink is playing it is the master clock the worker paces frames
        // against. When the sink stops playing (paused, done, or not yet
        // created because the PCM arrived late), publish `None` so the
        // worker falls back to its own monotonic clock. A sink that has
        // finished (`empty()`) has a frozen position: publishing it would
        // freeze the picture mid-video when the sound is shorter than the
        // video, so it counts as no master.
        let now = std::time::Instant::now();
        for obj in self.videos.keys() {
            let audio_pos = match self.tracks.get(obj) {
                Some(track) if !track.is_paused && !track.sink.empty() => {
                    Some(track.clock.position_ms(now))
                }
                _ => None,
            };
            if let Some(worker) = self.videos.get(obj)
                && let Ok(mut state) = worker.shared.lock()
            {
                state.audio_position_ms = audio_pos;
            }
        }
        // Video workers that reported ended (once), plus workers whose
        // file failed to open on the worker thread: clear and remove
        // their worker so take_ended fires exactly once. Keep the last
        // decoded frame on natural end so callers can hold it on screen.
        let video_ended: Vec<(String, Option<String>, Option<Arc<VideoFrame>>)> = self
            .videos
            .iter()
            .filter_map(|(obj, worker)| {
                let mut state = worker.shared.lock().ok()?;
                if state.ended {
                    state.ended = false;
                    Some((obj.clone(), None, state.frame.as_ref().map(Arc::clone)))
                } else if state.failed {
                    state.failed = false;
                    let err = state
                        .error
                        .take()
                        .unwrap_or_else(|| "Could not decode video".to_owned());
                    Some((obj.clone(), Some(err), None))
                } else {
                    None
                }
            })
            .collect();
        for (obj, failed, last_frame) in &video_ended {
            if let Some(err) = failed {
                if !self.warned_video {
                    log::warn!(
                        "video '{obj}' could not be decoded; showing poster (first failure)"
                    );
                    self.warned_video = true;
                } else {
                    log::warn!("video '{obj}' could not be decoded");
                }
                self.last_frames.remove(obj);
                self.video_errors.insert(obj.clone(), err.clone());
            } else if let Some(frame) = last_frame {
                self.last_frames.insert(obj.clone(), Arc::clone(frame));
            }
        }
        for (obj, _, _) in &video_ended {
            self.videos.remove(obj);
            if let Some(track) = self.tracks.remove(obj) {
                track.sink.stop();
            }
        }
        let mut res = std::mem::take(&mut self.ended);
        res.extend(finished);
        for (obj, _, _) in video_ended {
            if !res.contains(&obj) {
                res.push(obj);
            }
        }
        res
    }

    fn position_ms(&self, object: &str) -> Option<u64> {
        let now = std::time::Instant::now();
        // Audio is the master clock when present. A finished sink
        // (`empty()`) has a frozen position, so fall through to the
        // worker's own position instead of reporting the stuck value.
        if let Some(worker) = self.videos.get(object) {
            if let Some(track) = self.tracks.get(object)
                && !track.is_paused
                && !track.sink.empty()
            {
                let pos = Some(track.clock.position_ms(now));
                // Keep the worker's master clock fresh even between
                // `take_ended` calls.
                if let Ok(mut state) = worker.shared.lock() {
                    state.audio_position_ms = pos;
                }
                return pos;
            }
            let state = worker.shared.lock().ok()?;
            return state.position_ms;
        }
        if let Some(pending) = self.pending.get(object) {
            return Some(pending.start_ms);
        }
        let track = self.tracks.get(object)?;
        Some(track.clock.position_ms(now))
    }

    fn duration_ms(&self, object: &str) -> Option<u64> {
        if let Some(worker) = self.videos.get(object)
            && let Ok(state) = worker.shared.lock()
            && state.duration_ms.is_some()
        {
            return state.duration_ms;
        }
        self.tracks
            .get(object)
            .and_then(|track| track.pcm.as_deref())
            .and_then(pcm_duration_ms)
    }

    fn layout_video(&mut self, _object: &str, _rect: Option<[f32; 4]>) {}

    fn video_frame(&self, object: &str) -> Option<Arc<VideoFrame>> {
        if let Some(worker) = self.videos.get(object)
            && let Ok(state) = worker.shared.lock()
            && let Some(frame) = &state.frame
        {
            return Some(Arc::clone(frame));
        }
        self.last_frames.get(object).map(Arc::clone)
    }

    fn request_video_width(&self, object: &str, shown_px: f32) {
        if let Some(worker) = self.videos.get(object)
            && let Some(width) = video_decode_width(shown_px)
            && let Ok(mut state) = worker.shared.lock()
        {
            state.max_width = Some(width);
        }
    }

    fn is_video_decoding(&self, object: &str) -> bool {
        let Some(worker) = self.videos.get(object) else {
            return false;
        };
        worker.shared.lock().is_ok_and(|state| state.decoding)
    }

    fn video_error(&self, object: &str) -> Option<&str> {
        self.video_errors.get(object).map(String::as_str)
    }

    fn no_device(&self) -> bool {
        self.no_device_mode
    }
}

// ---------------------------------------------------------------- WebBackend

/// Ended-queue entry: the object and the generation of the track that produced it.
/// Generation 0 means "unconditional" (the play never got as far as a live track).
#[cfg(target_arch = "wasm32")]
type EndedQueue = Arc<std::sync::Mutex<Vec<(String, u64)>>>;

/// Failure-queue entry: object, track generation (0 = unconditional) and why.
#[cfg(target_arch = "wasm32")]
type FailureQueue = Arc<std::sync::Mutex<Vec<(String, u64, MediaFailure)>>>;

/// Object id to the generation of its current track.
#[cfg(target_arch = "wasm32")]
type LiveTracks = Arc<std::sync::Mutex<std::collections::HashMap<String, u64>>>;

#[cfg(target_arch = "wasm32")]
type PlayClosure = wasm_bindgen::closure::Closure<dyn FnMut(wasm_bindgen::JsValue)>;

#[cfg(target_arch = "wasm32")]
enum TrackSource<'a> {
    Bytes(&'a [u8]),
    StreamUrl(&'a str),
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone)]
struct CaptionDom {
    container: web_sys::HtmlElement,
    box_el: web_sys::HtmlElement,
}

/// Kept-clip bounds and removed parts of one object, in file time, as
/// configured by the driver (see `MediaBackend::configure_object_clip`).
#[cfg(target_arch = "wasm32")]
#[derive(Clone, Default)]
struct ObjectClipSeek {
    effective_start_ms: u64,
    effective_end_ms: Option<u64>,
    removed_ms: Vec<(u64, u64)>,
}

#[cfg(target_arch = "wasm32")]
struct WebTrack {
    /// The file the track plays; see [`reuse_track`].
    src: String,
    element: web_sys::HtmlMediaElement,
    /// Present for in-memory Blob URLs; `None` for direct URL streaming.
    blob_url: Option<String>,
    is_video: bool,
    generation: u64,
    /// Wasm video only: outer 80 % container and inner text-hugging caption box.
    caption: Option<CaptionDom>,
    caption_visible: bool,
    video_clip: CachedOverlayClip,
    caption_clip: CachedOverlayClip,
    /// Seek target deferred until `ready_state() > 0` (`loadedmetadata`).
    pending_seek_secs: std::rc::Rc<std::cell::Cell<Option<f64>>>,
    /// A streamed file loaded whole because its server cannot seek; see
    /// [`WebBackend::load_whole_file`].
    whole_file: std::rc::Rc<WholeFile>,
    /// Set once a DOM `error` event or `NotSupportedError` / synchronous `play()`
    /// failure puts the media element into an error state so it is rebuilt rather
    /// than reused on the next `play`.
    load_failed: std::rc::Rc<std::cell::Cell<bool>>,
    ended_closure: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>,
    /// Reports a media element `error` event (bad or unsupported file) as a load failure.
    error_closure: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>,
    loadedmetadata_closure: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>,
    loadeddata_closure: Option<wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>>,
    seeked_closure: Option<wasm_bindgen::closure::Closure<dyn FnMut(web_sys::Event)>>,
    /// Number of unsettled `play()` promises referencing the shared handlers.
    pending_plays: std::rc::Rc<std::cell::Cell<usize>>,
    /// Shared fulfillment handler reused across `play()` calls on this track.
    resolve_closure: Option<PlayClosure>,
    /// Shared rejection handler reused across `play()` calls on this track.
    reject_closure: Option<PlayClosure>,
    /// Web Audio source node when routed through a [`web_sys::GainNode`].
    media_source: Option<web_sys::MediaElementAudioSourceNode>,
    /// Web Audio gain node driving volume and fades cleanly in browsers (e.g. iOS Safari).
    gain_node: Option<web_sys::GainNode>,
    /// Active Web Audio gain ramp, tracked so mid-ramp retargeting starts from
    /// the interpolated value rather than snapping after `cancelScheduledValues`.
    gain_ramp: std::cell::Cell<GainRamp>,
    /// Cached small still frame captured while covered by slide content or a dialog.
    still: Option<Arc<VideoFrame>>,
    still_captured_at_ms: Option<f64>,
    still_video_time_ms: Option<u64>,
    still_tainted: bool,
    still_active: bool,
    still_slow_streak: u8,
    still_slow: bool,
    still_interval_ms: Option<f64>,
}

/// State of loading a streamed file whole (see [`WebBackend::load_whole_file`]).
#[cfg(target_arch = "wasm32")]
#[derive(Default)]
struct WholeFile {
    started: std::cell::Cell<bool>,
    /// Set when a whole-file attempt failed (or the source cannot be
    /// reopened whole): later seeks go straight to the streaming element.
    failed: std::cell::Cell<bool>,
    /// The Blob URL the element now plays, revoked when the track drops.
    url: std::cell::RefCell<Option<String>>,
    /// Cleared when the track drops, so a late download is thrown away.
    dropped: std::cell::Cell<bool>,
    /// Aborts the in-flight download when the track drops.
    controller: std::cell::RefCell<Option<web_sys::AbortController>>,
    /// Play-promise handlers for the post-swap play, sharing the track's
    /// pending counter so a blocked autoplay surfaces as a media failure.
    pending_plays: std::rc::Rc<std::cell::Cell<usize>>,
    play_resolve: std::cell::RefCell<Option<PlayClosure>>,
    play_reject: std::cell::RefCell<Option<PlayClosure>>,
    /// Resumed before the post-swap play, as in a fresh play.
    audio_ctx: std::cell::RefCell<Option<web_sys::AudioContext>>,
}

#[cfg(target_arch = "wasm32")]
impl Drop for WebTrack {
    fn drop(&mut self) {
        use wasm_bindgen::JsCast as _;
        self.whole_file.dropped.set(true);
        if let Some(controller) = self.whole_file.controller.borrow().as_ref() {
            controller.abort();
        }
        if let Some(url) = self.whole_file.url.borrow_mut().take() {
            let _ = web_sys::Url::revoke_object_url(&url);
        }
        let _ = self.element.pause();
        let _ = self.element.remove_event_listener_with_callback(
            "ended",
            self.ended_closure.as_ref().unchecked_ref(),
        );
        let _ = self.element.remove_event_listener_with_callback(
            "error",
            self.error_closure.as_ref().unchecked_ref(),
        );
        let _ = self.element.remove_event_listener_with_callback(
            "loadedmetadata",
            self.loadedmetadata_closure.as_ref().unchecked_ref(),
        );
        if let Some(closure) = &self.loadeddata_closure {
            let _ = self.element.remove_event_listener_with_callback(
                "loadeddata",
                closure.as_ref().unchecked_ref(),
            );
        }
        if let Some(closure) = &self.seeked_closure {
            let _ = self
                .element
                .remove_event_listener_with_callback("seeked", closure.as_ref().unchecked_ref());
        }
        if self.is_video
            && let Some(parent) = self.element.parent_node()
        {
            let _ = parent.remove_child(&self.element);
        }
        if let Some(caption) = &self.caption
            && let Some(parent) = caption.container.parent_node()
        {
            let _ = parent.remove_child(&caption.container);
        }
        if let Some(blob_url) = &self.blob_url {
            let _ = web_sys::Url::revoke_object_url(blob_url);
        } else {
            // Cancel any active HTTP range transfer when leaving the slide.
            let _ = self.element.remove_attribute("src");
            self.element.load();
        }
        // Pausing rejects a pending play() with AbortError, which calls the
        // handler after this drop. Dropping a closure that JS can still call
        // throws, so leak only if a play() promise is still unsettled; when
        // settled (0), drop both closures normally with zero leak.
        if let Some(source) = &self.media_source {
            let _ = source.disconnect();
        }
        if let Some(gain) = &self.gain_node {
            let _ = gain.disconnect();
        }
        if self.pending_plays.get() > 0 {
            if let Some(closure) = self.resolve_closure.take() {
                closure.forget();
            }
            if let Some(closure) = self.reject_closure.take() {
                closure.forget();
            }
            // The whole-file post-swap play shares the same counter and its
            // handlers live in the shared state, so leak those the same way.
            if let Some(closure) = self.whole_file.play_resolve.borrow_mut().take() {
                closure.forget();
            }
            if let Some(closure) = self.whole_file.play_reject.borrow_mut().take() {
                closure.forget();
            }
        }
    }
}

/// Web media playback backend using `web-sys` HTML media elements.
#[cfg(target_arch = "wasm32")]
pub struct WebBackend {
    tracks: std::collections::HashMap<String, WebTrack>,
    ended_queue: EndedQueue,
    failure_queue: FailureQueue,
    live: LiveTracks,
    next_generation: u64,
    volume: f32,
    /// Per-object volume, applied on top of the player volume. Missing is 1.0.
    object_volumes: std::collections::HashMap<String, f32>,
    /// Per-object fade gain multiplier, applied on top of object and player volume. Missing is 1.0.
    fade_gains: std::collections::HashMap<String, f32>,
    /// Per-object kept-clip bounds and removed parts (see
    /// [`ObjectClipSeek`]).
    clip_seeks: std::collections::HashMap<String, std::rc::Rc<std::cell::RefCell<ObjectClipSeek>>>,
    /// Lazily created Web Audio context for `GainNode` fades.
    audio_ctx: Option<web_sys::AudioContext>,
    /// Playback rate applied to every element.
    rate: f32,
    /// The resolved caption look applied on every layout pass.
    caption_look: CaptionLook,
    /// Optional host callback woken on asynchronous DOM media events.
    repaint_cb: Option<Arc<dyn Fn() + Send + Sync>>,
    /// Lazily created scratch canvas for low-rate covered-video still capture.
    still_canvas: Option<web_sys::HtmlCanvasElement>,
    still_ctx: Option<web_sys::CanvasRenderingContext2d>,
}

#[cfg(target_arch = "wasm32")]
impl Default for WebBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(target_arch = "wasm32")]
impl WebBackend {
    /// Create a new [`WebBackend`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            tracks: std::collections::HashMap::new(),
            ended_queue: Arc::new(std::sync::Mutex::new(Vec::new())),
            failure_queue: Arc::new(std::sync::Mutex::new(Vec::new())),
            live: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            next_generation: 1,
            volume: 1.0,
            object_volumes: std::collections::HashMap::new(),
            fade_gains: std::collections::HashMap::new(),
            clip_seeks: std::collections::HashMap::new(),
            audio_ctx: None,
            rate: 1.0,
            caption_look: CaptionLook::default(),
            repaint_cb: None,
            still_canvas: None,
            still_ctx: None,
        }
    }

    /// Register a callback invoked when an asynchronous DOM media event arrives.
    pub fn set_repaint_callback(&mut self, cb: Arc<dyn Fn() + Send + Sync>) {
        self.repaint_cb = Some(cb);
    }

    fn notify_repaint(cb: &Option<Arc<dyn Fn() + Send + Sync>>) {
        if let Some(cb) = cb {
            cb();
        }
    }

    /// Seek `element` to `seconds`, clamping to `duration` when known.
    /// Returns `true` if `target >= duration` (the track should be treated as ended).
    /// `force_move` seeks even within the no-op threshold (a seek that
    /// leaves a removed part, however short the part is).
    fn apply_seek_to_element(
        element: &web_sys::HtmlMediaElement,
        seconds: f64,
        force_move: bool,
    ) -> bool {
        let duration = element.duration();
        let has_duration = duration.is_finite() && duration >= 0.0;
        let target = if has_duration {
            seconds.min(duration)
        } else {
            seconds
        };
        if force_move || seek_moves(element.current_time(), target) {
            element.set_current_time(target);
        }
        if has_duration && target >= duration {
            let _ = element.pause();
            true
        } else {
            false
        }
    }

    /// The level applied to `object`'s element or gain node: the player volume
    /// times the object's own volume times its fade gain, all clamped, so a
    /// NaN anywhere means silence.
    fn effective_volume(&self, object: &str) -> f32 {
        let object_volume = self.object_volumes.get(object).copied().unwrap_or(1.0);
        let fade_gain = self.fade_gains.get(object).copied().unwrap_or(1.0);
        sanitize_volume(self.volume) * sanitize_volume(object_volume) * sanitize_volume(fade_gain)
    }

    fn ensure_audio_context(&mut self) -> Option<&web_sys::AudioContext> {
        if self.audio_ctx.is_none() {
            self.audio_ctx = web_sys::AudioContext::new().ok();
        }
        self.audio_ctx.as_ref()
    }

    fn attach_gain_node(
        &mut self,
        element: &web_sys::HtmlMediaElement,
        initial_vol: f32,
    ) -> Option<(web_sys::MediaElementAudioSourceNode, web_sys::GainNode)> {
        let ctx = self.ensure_audio_context()?;
        let source = ctx.create_media_element_source(element).ok()?;
        let gain = ctx.create_gain().ok()?;
        gain.gain().set_value(initial_vol);
        if source.connect_with_audio_node(&gain).is_err()
            || gain.connect_with_audio_node(&ctx.destination()).is_err()
        {
            let _ = source.disconnect();
            let _ = gain.disconnect();
            return None;
        }
        element.set_volume(1.0);
        Some((source, gain))
    }

    fn apply_track_volume(&self, object: &str, track: &WebTrack, ramp: bool) {
        let vol = self.effective_volume(object);
        if let (Some(ctx), Some(gain_node)) = (&self.audio_ctx, &track.gain_node) {
            let param = gain_node.gain();
            let now = ctx.current_time();
            let (current, next_ramp) = track.gain_ramp.get().retarget(now, vol, ramp);
            let _ = param.cancel_scheduled_values(now);
            if ramp && now.is_finite() {
                let _ = param.set_value_at_time(current, now);
                let _ = param.linear_ramp_to_value_at_time(vol, next_ramp.end_time);
            } else {
                let _ = param.set_value_at_time(vol, now);
            }
            track.gain_ramp.set(next_ramp);
        } else {
            track.gain_ramp.set(GainRamp::constant(vol));
            track.element.set_volume(f64::from(vol));
        }
    }

    /// The element's seekable ranges, in seconds.
    fn seekable_ranges(element: &web_sys::HtmlMediaElement) -> Vec<(f64, f64)> {
        let ranges = element.seekable();
        (0..ranges.length())
            .filter_map(|i| Some((ranges.start(i).ok()?, ranges.end(i).ok()?)))
            .collect()
    }

    /// Download a streamed file whole, once, and play it from a Blob URL,
    /// which is always seekable: a server that ignores HTTP byte ranges (some
    /// learning platforms and simple web servers) cannot seek a stream, and
    /// the browser answers a seek by restarting the media. The pending seek
    /// (or else the position reached) is applied when the Blob loads, and a
    /// playing element keeps playing. Files over [`WHOLE_FILE_MAX_BYTES`]
    /// stay streamed and keep their position.
    fn load_whole_file(
        element: &web_sys::HtmlMediaElement,
        pending_seek: &std::rc::Rc<std::cell::Cell<Option<f64>>>,
        whole_file: &std::rc::Rc<WholeFile>,
    ) {
        use wasm_bindgen::JsCast as _;
        if whole_file.failed.get() {
            // A failed fallback must never leave a pending seek behind:
            // `position_ms` would report it forever while the element plays
            // on elsewhere.
            pending_seek.set(None);
            return;
        }
        if whole_file.started.replace(true) {
            return;
        }
        let Some(window) = web_sys::window() else {
            whole_file.failed.set(true);
            pending_seek.set(None);
            return;
        };
        let url = element.current_src();
        if !is_streamable_for_whole_file(&url) {
            // A blob or data URL is already in memory and seekable; reopening
            // it can only fail (an offline review page rejects the fetch).
            whole_file.failed.set(true);
            pending_seek.set(None);
            return;
        }
        let element = element.clone();
        let pending_seek = std::rc::Rc::clone(pending_seek);
        let state = std::rc::Rc::clone(whole_file);
        let controller = web_sys::AbortController::new().ok();
        if let Some(controller) = &controller {
            *state.controller.borrow_mut() = Some(controller.clone());
        }
        let request = match controller.as_ref().map(web_sys::AbortController::signal) {
            Some(signal) => {
                let init = web_sys::RequestInit::new();
                init.set_signal(Some(&signal));
                window.fetch_with_str_and_init(&url, &init)
            }
            None => window.fetch_with_str(&url),
        };
        wasm_bindgen_futures::spawn_local(async move {
            'task: {
                // Every failure path forgets the fallback, clears its controller,
                // and drops the pending seek so the reported position follows the
                // element again instead of freezing at the seek target.
                macro_rules! bail {
                    () => {{
                        state.failed.set(true);
                        *state.controller.borrow_mut() = None;
                        pending_seek.set(None);
                        break 'task;
                    }};
                }
                let Ok(response) = wasm_bindgen_futures::JsFuture::from(request).await else {
                    bail!();
                };
                let Ok(response) = response.dyn_into::<web_sys::Response>() else {
                    bail!();
                };
                let length = response
                    .headers()
                    .get("content-length")
                    .ok()
                    .flatten()
                    .and_then(|text| text.trim().parse::<f64>().ok());
                if state.dropped.get() {
                    bail!();
                }
                if !response.ok() || !whole_file_allowed(length) {
                    log::warn!("media cannot seek: its server ignores byte ranges");
                    bail!();
                }
                let Ok(blob) = response.blob() else {
                    bail!();
                };
                let Ok(blob) = wasm_bindgen_futures::JsFuture::from(blob).await else {
                    bail!();
                };
                let Ok(blob) = blob.dyn_into::<web_sys::Blob>() else {
                    bail!();
                };
                // A body larger than the cap is never swapped in, whatever the
                // header promised.
                if blob.size() > WHOLE_FILE_MAX_BYTES {
                    bail!();
                }
                let Ok(blob_url) = web_sys::Url::create_object_url_with_blob(&blob) else {
                    bail!();
                };
                if state.dropped.get() {
                    let _ = web_sys::Url::revoke_object_url(&blob_url);
                    bail!();
                }
                *state.controller.borrow_mut() = None;
                let position = pending_seek
                    .take()
                    .unwrap_or_else(|| element.current_time());
                let playing = !element.paused();
                pending_seek.set(Some(position));
                element.set_src(&blob_url);
                *state.url.borrow_mut() = Some(blob_url);
                if playing {
                    if let Some(ctx) = state.audio_ctx.borrow().as_ref() {
                        let _ = ctx.resume();
                    }
                    match element.play() {
                        Ok(promise) => {
                            // Route the verdict through the track's handlers so a
                            // blocked autoplay after the async swap is reported
                            // instead of becoming an unhandled rejection.
                            let resolve = state.play_resolve.borrow();
                            let reject = state.play_reject.borrow();
                            if let (Some(resolve), Some(reject)) = (&*resolve, &*reject) {
                                state
                                    .pending_plays
                                    .set(state.pending_plays.get().saturating_add(1));
                                let _ = promise.then2(resolve, reject);
                            }
                        }
                        Err(error) => {
                            log::warn!("media play() after whole-file load failed: {error:?}");
                        }
                    }
                }
            }
        });
    }

    fn make_blob_url(bytes: &[u8], src: &str) -> Result<String, wasm_bindgen::JsValue> {
        let array = js_sys::Array::new();
        let uint8 = js_sys::Uint8Array::from(bytes);
        array.push(&uint8);

        let mime = mime_for_src(src);

        let bag = web_sys::BlobPropertyBag::new();
        bag.set_type(mime);
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&array, &bag)?;
        web_sys::Url::create_object_url_with_blob(&blob)
    }

    fn closure_as_function<T: ?Sized>(
        closure: &wasm_bindgen::closure::Closure<T>,
    ) -> &js_sys::Function {
        use wasm_bindgen::JsCast as _;
        let val: &wasm_bindgen::JsValue = closure.as_ref();
        val.unchecked_ref()
    }

    fn push_ended(&self, object: &str, generation: u64) {
        if let Ok(mut q) = self.ended_queue.lock() {
            q.push((object.to_string(), generation));
        }
        Self::notify_repaint(&self.repaint_cb);
    }

    fn push_failure(&self, object: &str, generation: u64, failure: MediaFailure) {
        if let Ok(mut q) = self.failure_queue.lock() {
            q.push((object.to_string(), generation, failure));
        }
        Self::notify_repaint(&self.repaint_cb);
    }

    // load() restores the default, including on a later source reload.
    fn apply_rate(element: &web_sys::HtmlMediaElement, rate: f64) {
        if element.default_playback_rate() != rate {
            element.set_default_playback_rate(rate);
        }
        if element.playback_rate() != rate {
            element.set_playback_rate(rate);
        }
    }

    /// Start `track.element`, attaching the track's shared settle handlers.
    fn start_track_element(&self, track: &WebTrack, object: &str, kind: &str) -> Result<(), ()> {
        Self::apply_rate(&track.element, f64::from(track_rate(object, self.rate)));
        match track.element.play() {
            Ok(promise) => {
                if let (Some(resolve), Some(reject)) =
                    (&track.resolve_closure, &track.reject_closure)
                {
                    track
                        .pending_plays
                        .set(track.pending_plays.get().saturating_add(1));
                    let _ = promise.then2(resolve, reject);
                }
                Ok(())
            }
            Err(e) => {
                log::warn!("{kind} play() error for object '{object}': {e:?}");
                Err(())
            }
        }
    }

    /// Create the element, event listeners and track for a first play.
    fn new_track(
        &mut self,
        object: &str,
        src: &str,
        kind: MediaKind,
        source: TrackSource<'_>,
        generation: u64,
    ) -> Option<WebTrack> {
        use wasm_bindgen::JsCast as _;

        let is_video = kind == MediaKind::Video;
        let label = if is_video { "video" } else { "audio" };
        let (media_url, blob_url) = match source {
            TrackSource::Bytes(bytes) => match Self::make_blob_url(bytes, src) {
                Ok(url) => (url.clone(), Some(url)),
                Err(e) => {
                    log::warn!("failed to create blob URL for {label} '{object}': {e:?}");
                    self.push_failure(object, 0, MediaFailure::LoadFailed);
                    return None;
                }
            },
            TrackSource::StreamUrl(url) => (url.to_owned(), None),
        };

        let element = if is_video {
            let created = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.create_element("video").ok())
                .and_then(|e| e.dyn_into::<web_sys::HtmlMediaElement>().ok());
            let Some(video) = created else {
                log::warn!("failed to create video element for '{object}'");
                if let Some(url) = &blob_url {
                    let _ = web_sys::Url::revoke_object_url(url);
                }
                self.push_failure(object, 0, MediaFailure::LoadFailed);
                return None;
            };
            video.set_preload("auto");
            video.set_controls(false);
            let _ = video.set_attribute("playsinline", "");
            let style = video.style();
            let _ = style.set_property("position", "absolute");
            let _ = style.set_property("z-index", "10");
            let _ = style.set_property("display", "none");
            let _ = style.set_property("pointer-events", "none");
            if let Some(body) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.body())
            {
                let _ = body.append_child(&video);
            }
            video
        } else {
            match web_sys::HtmlAudioElement::new() {
                Ok(a) => {
                    a.set_preload("auto");
                    a.unchecked_into::<web_sys::HtmlMediaElement>()
                }
                Err(e) => {
                    log::warn!("failed to create HtmlAudioElement for '{object}': {e:?}");
                    if let Some(url) = &blob_url {
                        let _ = web_sys::Url::revoke_object_url(url);
                    }
                    self.push_failure(object, 0, MediaFailure::LoadFailed);
                    return None;
                }
            }
        };

        let initial_vol = self.effective_volume(object);
        let (media_source, gain_node) = match self.attach_gain_node(&element, initial_vol) {
            Some((src_node, gain)) => (Some(src_node), Some(gain)),
            None => {
                element.set_volume(f64::from(initial_vol));
                (None, None)
            }
        };
        let rate = f64::from(track_rate(object, self.rate));
        Self::apply_rate(&element, rate);

        let queue = Arc::clone(&self.ended_queue);
        let repaint = self.repaint_cb.clone();
        let obj = object.to_string();
        let ended_closure = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
            move |_e: web_sys::Event| {
                if let Ok(mut q) = queue.lock() {
                    q.push((obj.clone(), generation));
                }
                Self::notify_repaint(&repaint);
            },
        );
        let _ = element
            .add_event_listener_with_callback("ended", Self::closure_as_function(&ended_closure));

        let load_failed = std::rc::Rc::new(std::cell::Cell::new(false));
        let failed_on_error = std::rc::Rc::clone(&load_failed);
        let failures = Arc::clone(&self.failure_queue);
        let repaint = self.repaint_cb.clone();
        let obj = object.to_string();
        let error_closure = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
            move |_e: web_sys::Event| {
                failed_on_error.set(true);
                if let Ok(mut q) = failures.lock() {
                    q.push((obj.clone(), generation, MediaFailure::LoadFailed));
                }
                Self::notify_repaint(&repaint);
            },
        );
        let _ = element
            .add_event_listener_with_callback("error", Self::closure_as_function(&error_closure));

        let pending_seek_secs = std::rc::Rc::new(std::cell::Cell::new(None));
        let pending_seek_cb = std::rc::Rc::clone(&pending_seek_secs);
        let clip_cb = std::rc::Rc::clone(self.clip_seeks.entry(object.to_owned()).or_default());
        let pending_plays = std::rc::Rc::new(std::cell::Cell::new(0usize));
        let whole_file = std::rc::Rc::new(WholeFile {
            pending_plays: std::rc::Rc::clone(&pending_plays),
            ..WholeFile::default()
        });
        let whole_file_cb = std::rc::Rc::clone(&whole_file);
        let streamed = blob_url.is_none();
        let elem_cb = element.clone();
        let queue = Arc::clone(&self.ended_queue);
        let repaint = self.repaint_cb.clone();
        let obj = object.to_string();
        let loadedmetadata_closure =
            wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
                move |_e: web_sys::Event| {
                    // The learner may have changed speed since loading began.
                    Self::apply_rate(&elem_cb, elem_cb.default_playback_rate());
                    let clip = clip_cb.borrow().clone();
                    if streamed
                        && whole_file_cb.url.borrow().is_none()
                        && !whole_file_cb.failed.get()
                        && !whole_file_cb.started.get()
                        && is_streamable_for_whole_file(&elem_cb.current_src())
                        && let Some(seconds) = pending_seek_cb.get()
                    {
                        let (resolved_secs, held_end) = web_resolve_seek_secs(
                            seconds,
                            elem_cb.duration(),
                            is_video,
                            elem_cb.paused(),
                            clip.effective_start_ms,
                            clip.effective_end_ms,
                            &clip.removed_ms,
                        );
                        let target = clamped_seek_secs(resolved_secs, Some(elem_cb.duration()));
                        if web_seek_moves(
                            elem_cb.current_time(),
                            target,
                            &clip.removed_ms,
                            held_end,
                        ) && !seek_reachable_clamped(
                            &Self::seekable_ranges(&elem_cb),
                            resolved_secs,
                            Some(elem_cb.duration()),
                        ) {
                            // As in `seek`: this server cannot seek the stream.
                            pending_seek_cb.set(Some(target));
                            Self::load_whole_file(&elem_cb, &pending_seek_cb, &whole_file_cb);
                            return;
                        }
                    }
                    if let Some(seconds) = pending_seek_cb.take() {
                        let (resolved_secs, held_end) = web_resolve_seek_secs(
                            seconds,
                            elem_cb.duration(),
                            is_video,
                            elem_cb.paused(),
                            clip.effective_start_ms,
                            clip.effective_end_ms,
                            &clip.removed_ms,
                        );
                        let target = clamped_seek_secs(resolved_secs, Some(elem_cb.duration()));
                        let force_move = web_seek_forces_move(
                            elem_cb.current_time(),
                            target,
                            &clip.removed_ms,
                            held_end,
                        );
                        if Self::apply_seek_to_element(&elem_cb, resolved_secs, force_move) {
                            if let Ok(mut q) = queue.lock() {
                                q.push((obj.clone(), generation));
                            }
                            Self::notify_repaint(&repaint);
                        }
                    }
                },
            );
        let _ = element.add_event_listener_with_callback(
            "loadedmetadata",
            Self::closure_as_function(&loadedmetadata_closure),
        );

        let (loadeddata_closure, seeked_closure) = if is_video {
            let repaint_data = self.repaint_cb.clone();
            let loadeddata = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
                move |_e: web_sys::Event| {
                    Self::notify_repaint(&repaint_data);
                },
            );
            let _ = element.add_event_listener_with_callback(
                "loadeddata",
                Self::closure_as_function(&loadeddata),
            );
            let repaint_seek = self.repaint_cb.clone();
            let seeked = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
                move |_e: web_sys::Event| {
                    Self::notify_repaint(&repaint_seek);
                },
            );
            let _ = element
                .add_event_listener_with_callback("seeked", Self::closure_as_function(&seeked));
            (Some(loadeddata), Some(seeked))
        } else {
            (None, None)
        };

        element.set_src(&media_url);
        if blob_url.is_none() {
            element.load();
            Self::apply_rate(&element, rate);
        }

        let caption = if is_video {
            Self::create_caption_element(object)
        } else {
            None
        };

        let pending_resolve = std::rc::Rc::clone(&pending_plays);
        let resolve_closure =
            wasm_bindgen::closure::Closure::<dyn FnMut(wasm_bindgen::JsValue)>::new(
                move |_val: wasm_bindgen::JsValue| {
                    pending_resolve.set(pending_resolve.get().saturating_sub(1));
                },
            );

        let pending_reject = std::rc::Rc::clone(&pending_plays);
        let failed_on_reject = std::rc::Rc::clone(&load_failed);
        let queue = Arc::clone(&self.failure_queue);
        let repaint = self.repaint_cb.clone();
        let obj = object.to_string();
        let kind_label = label.to_string();
        let reject_closure =
            wasm_bindgen::closure::Closure::<dyn FnMut(wasm_bindgen::JsValue)>::new(
                move |err: wasm_bindgen::JsValue| {
                    pending_reject.set(pending_reject.get().saturating_sub(1));
                    let name = js_sys::Reflect::get(&err, &wasm_bindgen::JsValue::from_str("name"))
                        .ok()
                        .and_then(|v| v.as_string())
                        .unwrap_or_default();
                    if name == "NotAllowedError" || name == "NotSupportedError" {
                        log::warn!("{kind_label} play() rejected for '{obj}' ({name}): {err:?}");
                        // A refusal to autoplay is not a bad file: the element is fine and
                        // plays from a tap. An unsupported file is a load failure.
                        let failure = if name == "NotAllowedError" {
                            MediaFailure::AutoplayBlocked
                        } else {
                            failed_on_reject.set(true);
                            MediaFailure::LoadFailed
                        };
                        if let Ok(mut q) = queue.lock() {
                            q.push((obj.clone(), generation, failure));
                        }
                        Self::notify_repaint(&repaint);
                    } else {
                        log::info!(
                            "{kind_label} play() for '{obj}' interrupted or failed ({name}); ignored"
                        );
                    }
                },
            );

        // A second handler pair for the whole-file post-swap play: it shares
        // the pending counter and failure queue, so a blocked autoplay there
        // surfaces exactly like a blocked first play.
        {
            let whole_pending = std::rc::Rc::clone(&pending_plays);
            let whole_resolve =
                wasm_bindgen::closure::Closure::<dyn FnMut(wasm_bindgen::JsValue)>::new(
                    move |_val: wasm_bindgen::JsValue| {
                        whole_pending.set(whole_pending.get().saturating_sub(1));
                    },
                );
            let whole_pending_reject = std::rc::Rc::clone(&pending_plays);
            let whole_failed = std::rc::Rc::clone(&load_failed);
            let whole_queue = Arc::clone(&self.failure_queue);
            let whole_repaint = self.repaint_cb.clone();
            let whole_obj = object.to_string();
            let whole_reject =
                wasm_bindgen::closure::Closure::<dyn FnMut(wasm_bindgen::JsValue)>::new(
                    move |err: wasm_bindgen::JsValue| {
                        whole_pending_reject.set(whole_pending_reject.get().saturating_sub(1));
                        let name =
                            js_sys::Reflect::get(&err, &wasm_bindgen::JsValue::from_str("name"))
                                .ok()
                                .and_then(|v| v.as_string())
                                .unwrap_or_default();
                        if name == "NotAllowedError" || name == "NotSupportedError" {
                            let failure = if name == "NotAllowedError" {
                                MediaFailure::AutoplayBlocked
                            } else {
                                whole_failed.set(true);
                                MediaFailure::LoadFailed
                            };
                            if let Ok(mut q) = whole_queue.lock() {
                                q.push((whole_obj.clone(), generation, failure));
                            }
                            Self::notify_repaint(&whole_repaint);
                        }
                    },
                );
            *whole_file.play_resolve.borrow_mut() = Some(whole_resolve);
            *whole_file.play_reject.borrow_mut() = Some(whole_reject);
            *whole_file.audio_ctx.borrow_mut() = self.audio_ctx.clone();
        }

        // From here the track owns the element and optional blob URL: dropping it
        // on an error path removes listeners/element and revokes or aborts the URL.
        Some(WebTrack {
            src: src.to_string(),
            element,
            blob_url,
            is_video,
            generation,
            caption,
            caption_visible: false,
            video_clip: CachedOverlayClip::default(),
            caption_clip: CachedOverlayClip::default(),
            pending_seek_secs,
            whole_file,
            load_failed,
            ended_closure,
            error_closure,
            loadedmetadata_closure,
            loadeddata_closure,
            seeked_closure,
            pending_plays,
            resolve_closure: Some(resolve_closure),
            reject_closure: Some(reject_closure),
            media_source,
            gain_node,
            gain_ramp: std::cell::Cell::new(GainRamp::constant(initial_vol)),
            still: None,
            still_captured_at_ms: None,
            still_video_time_ms: None,
            still_tainted: false,
            still_active: false,
            still_slow_streak: 0,
            still_slow: false,
            still_interval_ms: None,
        })
    }

    fn play_inner(&mut self, object: &str, src: &str, kind: MediaKind, source: TrackSource<'_>) {
        let label = if kind == MediaKind::Video {
            "video"
        } else {
            "audio"
        };

        let reusable = self.tracks.get(object).is_some_and(|track| {
            reuse_track_for_state(
                &track.src,
                src,
                track.element.ended(),
                track.load_failed.get(),
            )
        });
        if let Some(ctx) = &self.audio_ctx {
            let _ = ctx.resume();
        }
        if reusable && let Some(track) = self.tracks.get(object) {
            let generation = track.generation;
            self.apply_track_volume(object, track, false);
            if self.start_track_element(track, object, label).is_err() {
                track.load_failed.set(true);
                self.push_failure(object, generation, MediaFailure::LoadFailed);
            }
            return;
        }
        // A finished or different file under this id (ids are unique per
        // slide only) is dropped and rebuilt below.
        self.stop(object);

        let generation = self.next_generation;
        self.next_generation = self.next_generation.saturating_add(1);
        let Some(track) = self.new_track(object, src, kind, source, generation) else {
            return;
        };
        if let Some(ctx) = &self.audio_ctx {
            let _ = ctx.resume();
        }
        if self.start_track_element(&track, object, label).is_ok() {
            if let Ok(mut live) = self.live.lock() {
                live.insert(object.to_string(), generation);
            }
            self.tracks.insert(object.to_string(), track);
        } else {
            // play() threw: dropping the track removes the element and
            // revokes the blob URL or aborts the stream.
            self.push_failure(object, 0, MediaFailure::LoadFailed);
        }
    }

    /// Create the outer 80 % caption container and inner text-hugging box for
    /// one video in the same stacking context.
    fn create_caption_element(_object: &str) -> Option<CaptionDom> {
        use wasm_bindgen::JsCast as _;

        let document = web_sys::window()?.document()?;
        let container = document
            .create_element("div")
            .ok()?
            .dyn_into::<web_sys::HtmlElement>()
            .ok()?;
        let container_style = container.style();
        let _ = container_style.set_property("position", "absolute");
        let _ = container_style.set_property("z-index", "11");
        let _ = container_style.set_property("display", "none");
        let _ = container_style.set_property("pointer-events", "none");
        let _ = container_style.set_property("box-sizing", "border-box");
        let _ = container_style.set_property("text-align", "center");
        let _ = container.set_attribute("aria-hidden", "true");

        let box_el = document
            .create_element("span")
            .ok()?
            .dyn_into::<web_sys::HtmlElement>()
            .ok()?;
        let box_style = box_el.style();
        let _ = box_style.set_property("display", "inline-block");
        let _ = box_style.set_property("max-width", "100%");
        let _ = box_style.set_property("box-sizing", "border-box");
        let _ = box_style.set_property("white-space", "pre-wrap");
        let _ = box_style.set_property("overflow-wrap", "break-word");
        let _ = box_style.set_property("line-height", "1.35");
        let _ = box_style.set_property("text-align", "center");
        box_el.set_text_content(Some(""));

        container.append_child(&box_el).ok()?;
        document.body()?.append_child(&container).ok()?;
        Some(CaptionDom { container, box_el })
    }
}

#[cfg(target_arch = "wasm32")]
impl MediaBackend for WebBackend {
    fn play(&mut self, object: &str, src: &str, kind: MediaKind, bytes: Arc<[u8]>) {
        self.play_inner(object, src, kind, TrackSource::Bytes(&bytes));
    }

    fn play_url(&mut self, object: &str, src: &str, kind: MediaKind, url: &str) -> bool {
        self.play_inner(object, src, kind, TrackSource::StreamUrl(url));
        true
    }

    fn set_repaint_callback(&mut self, cb: Arc<dyn Fn() + Send + Sync>) {
        self.set_repaint_callback(cb);
    }

    fn pause(&mut self, object: &str) {
        if let Some(track) = self.tracks.get_mut(object) {
            let _ = track.element.pause();
        }
    }

    fn stop(&mut self, object: &str) {
        self.clip_seeks.remove(object);
        if let Some(track) = self.tracks.remove(object)
            && track.element.ready_state() > 0
        {
            track.element.set_current_time(0.0);
        }
        if let Ok(mut live) = self.live.lock() {
            live.remove(object);
        }
    }

    fn stop_all(&mut self) {
        self.tracks.clear();
        self.clip_seeks.clear();
        if let Ok(mut live) = self.live.lock() {
            live.clear();
        }
        if let Ok(mut q) = self.ended_queue.lock() {
            q.clear();
        }
        if let Ok(mut q) = self.failure_queue.lock() {
            q.clear();
        }
    }

    fn configure_object_clip(
        &mut self,
        object: &str,
        effective_start_ms: u64,
        effective_end_ms: Option<u64>,
        removed_ms: &[(u64, u64)],
    ) {
        let slot = self.clip_seeks.entry(object.to_owned()).or_default();
        *slot.borrow_mut() = ObjectClipSeek {
            effective_start_ms,
            effective_end_ms,
            removed_ms: removed_ms.to_vec(),
        };
    }

    fn seek(&mut self, object: &str, ms: u64) {
        let clip = self
            .clip_seeks
            .get(object)
            .map(|slot| slot.borrow().clone());
        let ended = {
            let Some(track) = self.tracks.get_mut(object) else {
                return;
            };
            // A paused seek to the clip's effective end (a trailing cut
            // or trim end short of the file's duration) holds the last
            // kept frame, 1 ms before the end, never the first removed
            // frame at the end itself.
            let raw_seconds = ms as f64 / 1000.0;
            let (seconds, held_end) = match &clip {
                Some(clip) => web_resolve_seek_secs(
                    raw_seconds,
                    track.element.duration(),
                    track.is_video,
                    track.element.paused(),
                    clip.effective_start_ms,
                    clip.effective_end_ms,
                    &clip.removed_ms,
                ),
                None => (raw_seconds, None),
            };
            if !seconds.is_finite() || seconds < 0.0 {
                return;
            }
            if track.element.ready_state() == 0 {
                track.pending_seek_secs.set(Some(seconds));
                return;
            }
            track.pending_seek_secs.set(None);
            // Clamp first: a seek past a clip's duration ends the clip, it
            // does not make an unreachable stream worth downloading whole.
            let target = clamped_seek_secs(seconds, Some(track.element.duration()));
            // A seek that leaves a removed part or moves off a trimmed /
            // removed tail onto the held last kept frame always moves the
            // element, however short the gap is; every other seek keeps
            // the no-op threshold.
            let removed_ms = clip.as_ref().map_or(&[][..], |c| c.removed_ms.as_slice());
            let force_move =
                web_seek_forces_move(track.element.current_time(), target, removed_ms, held_end);
            let streamed_whole = track.blob_url.is_none()
                && track.whole_file.url.borrow().is_none()
                && !track.whole_file.failed.get()
                && is_streamable_for_whole_file(&track.element.current_src());
            if streamed_whole && track.whole_file.started.get() {
                // A whole-file download is already in flight: leave the
                // newest target for it to apply, instead of seeking the
                // unseekable stream underneath it.
                track.pending_seek_secs.set(Some(target));
                return;
            }
            let moves = web_seek_moves(track.element.current_time(), target, removed_ms, held_end);
            if streamed_whole
                && !track.whole_file.started.get()
                && moves
                && !seek_reachable_clamped(
                    &Self::seekable_ranges(&track.element),
                    seconds,
                    Some(track.element.duration()),
                )
            {
                // The server ignores byte ranges: seeking this stream would
                // send it back to the start. Load the file whole and seek
                // there once it is in; the position meanwhile stays put.
                track.pending_seek_secs.set(Some(target));
                Self::load_whole_file(&track.element, &track.pending_seek_secs, &track.whole_file);
                return;
            }
            // Browsers differ on whether seeking to the end of a paused element
            // fires `ended`; finish it here so the runtime always hears about it.
            if Self::apply_seek_to_element(&track.element, target, force_move) {
                Some((object.to_owned(), track.generation))
            } else {
                None
            }
        };
        if let Some((object, generation)) = ended {
            self.push_ended(&object, generation);
        }
    }

    fn set_volume(&mut self, volume: f32) {
        self.volume = sanitize_volume(volume);
        for (object, track) in &self.tracks {
            self.apply_track_volume(object, track, false);
        }
    }

    fn set_rate(&mut self, rate: f32) {
        self.rate = if rate.is_finite() {
            rate.clamp(0.5, 2.0)
        } else {
            1.0
        };
        for (object, track) in &self.tracks {
            Self::apply_rate(&track.element, f64::from(track_rate(object, self.rate)));
        }
    }

    fn supports_rate(&self) -> bool {
        true
    }

    fn set_object_volume(&mut self, object: &str, volume: f32) {
        self.object_volumes
            .insert(object.to_owned(), sanitize_volume(volume));
        if let Some(track) = self.tracks.get(object) {
            self.apply_track_volume(object, track, false);
        }
    }

    fn set_object_fade_gain(&mut self, object: &str, gain: f32) {
        let sanitized = sanitize_volume(gain);
        let prev = self.fade_gains.insert(object.to_owned(), sanitized);
        if prev.is_some_and(|p| (p - sanitized).abs() < 1e-4) {
            return;
        }
        if let Some(track) = self.tracks.get(object) {
            self.apply_track_volume(object, track, true);
        }
    }

    fn take_ended(&mut self) -> Vec<String> {
        let queued = match self.ended_queue.lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(_) => return Vec::new(),
        };
        let Ok(live) = self.live.lock() else {
            return Vec::new();
        };
        let mut seen = std::collections::HashSet::new();
        queued
            .into_iter()
            .filter(|(object, generation)| *generation == 0 || live.get(object) == Some(generation))
            .map(|(object, _)| object)
            .filter(|object| seen.insert(object.clone()))
            .collect()
    }

    fn take_failures(&mut self) -> Vec<(String, MediaFailure)> {
        let queued = match self.failure_queue.lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(_) => return Vec::new(),
        };
        let Ok(live) = self.live.lock() else {
            return Vec::new();
        };
        let mut seen = std::collections::HashSet::new();
        queued
            .into_iter()
            .filter(|(object, generation, _)| {
                *generation == 0 || live.get(object) == Some(generation)
            })
            .map(|(object, _, failure)| (object, failure))
            .filter(|(object, failure)| seen.insert((object.clone(), *failure)))
            .collect()
    }

    fn position_ms(&self, object: &str) -> Option<u64> {
        let track = self.tracks.get(object)?;
        if track.element.ended() {
            return None;
        }
        let seconds = track
            .pending_seek_secs
            .get()
            .unwrap_or_else(|| track.element.current_time());
        if !seconds.is_finite() || seconds < 0.0 {
            return None;
        }
        let millis = (seconds * 1000.0).round();
        if millis > u64::MAX as f64 {
            None
        } else {
            Some(millis as u64)
        }
    }

    fn duration_ms(&self, object: &str) -> Option<u64> {
        let track = self.tracks.get(object)?;
        let dur = track.element.duration();
        if dur.is_finite() && dur > 0.0 {
            Some((dur * 1000.0).round() as u64)
        } else {
            None
        }
    }

    fn layout_video(&mut self, object: &str, rect: Option<[f32; 4]>) {
        self.layout_video_clipped(
            object,
            VideoOverlayLayout {
                rect,
                transform: OverlayTransform::IDENTITY,
                local_clip: None,
                opacity: 1.0,
                visible_clip: None,
                cutouts: &[],
                caption_cutouts: &[],
                needs_still: false,
                covered_by_dialog: false,
                stretch: false,
            },
        );
    }

    fn layout_video_clipped(&mut self, object: &str, layout: VideoOverlayLayout<'_>) {
        let Self {
            tracks,
            still_canvas,
            still_ctx,
            repaint_cb,
            caption_look,
            ..
        } = self;
        let Some(track) = tracks.get_mut(object) else {
            return;
        };
        if !track.is_video {
            return;
        }
        let style = track.element.style();
        let _ = style.set_property(
            "object-fit",
            if layout.stretch { "fill" } else { "contain" },
        );
        match layout.rect {
            Some([x, y, w, h]) => {
                let supports_clip = overlay_clip::browser_supports_clip_path_evenodd();
                let rect = [x, y, w, h];
                if let CachedClipAction::Apply(clip) = track.video_clip.evaluate_transformed(
                    rect,
                    layout.transform,
                    layout.local_clip,
                    layout.opacity,
                    layout.visible_clip,
                    layout.cutouts,
                    supports_clip,
                ) {
                    overlay_clip::apply_element_overlay_style(
                        &style,
                        rect,
                        layout.transform,
                        layout.opacity,
                        &clip,
                    );
                }
                let video_hidden = track.video_clip.is_hidden();
                if let Some(caption) = &track.caption {
                    let container_style = caption.container.style();
                    if video_hidden || !track.caption_visible {
                        let _ = container_style.set_property("display", "none");
                        let _ = container_style.remove_property("clip-path");
                        let _ = container_style.remove_property("-webkit-clip-path");
                        track.caption_clip.reset();
                    } else {
                        let screen_bounds = layout.transform.screen_bounds(rect);
                        for (name, value) in caption_container_css(caption_look, screen_bounds) {
                            let _ = container_style.set_property(name, &value);
                        }
                        let box_style = caption.box_el.style();
                        for (name, value) in caption_box_css(caption_look) {
                            let _ = box_style.set_property(name, &value);
                        }
                        if layout.caption_cutouts.is_empty() {
                            let _ = container_style.set_property("display", "block");
                            if track.caption_clip.take_clip_path() {
                                let _ = container_style.remove_property("clip-path");
                                let _ = container_style.remove_property("-webkit-clip-path");
                            }
                        } else {
                            let temporarily_shown = track.caption_clip.needs_show_to_measure();
                            if temporarily_shown {
                                let _ = container_style.set_property("display", "block");
                            }
                            let dom_rect = caption.container.get_bounding_client_rect();
                            let cap_rect = [
                                dom_rect.left() as f32,
                                dom_rect.top() as f32,
                                dom_rect.width() as f32,
                                dom_rect.height() as f32,
                            ];
                            match track.caption_clip.evaluate(
                                cap_rect,
                                layout.visible_clip,
                                layout.caption_cutouts,
                                supports_clip,
                            ) {
                                CachedClipAction::UnchangedVisible => {}
                                CachedClipAction::UnchangedHidden => {
                                    if temporarily_shown {
                                        let _ = container_style.set_property("display", "none");
                                    }
                                }
                                CachedClipAction::Apply(cap_clip) => match cap_clip {
                                    OverlayClip::Hidden => {
                                        let _ = container_style.set_property("display", "none");
                                        let _ = container_style.remove_property("clip-path");
                                        let _ =
                                            container_style.remove_property("-webkit-clip-path");
                                    }
                                    OverlayClip::Full => {
                                        let _ = container_style.set_property("display", "block");
                                        let _ = container_style.remove_property("clip-path");
                                        let _ =
                                            container_style.remove_property("-webkit-clip-path");
                                    }
                                    OverlayClip::Cutout(path) => {
                                        let _ = container_style.set_property("display", "block");
                                        let _ = container_style.set_property("clip-path", &path);
                                        let _ = container_style
                                            .set_property("-webkit-clip-path", &path);
                                    }
                                },
                            }
                        }
                    }
                }
            }
            None => {
                track.video_clip.reset();
                track.caption_clip.reset();
                let _ = style.set_property("display", "none");
                let _ = style.remove_property("clip-path");
                let _ = style.remove_property("-webkit-clip-path");
                let _ = style.remove_property("transform");
                let _ = style.remove_property("transform-origin");
                let _ = style.remove_property("opacity");
                if let Some(caption) = &track.caption {
                    let container_style = caption.container.style();
                    let _ = container_style.set_property("display", "none");
                    let _ = container_style.remove_property("clip-path");
                    let _ = container_style.remove_property("-webkit-clip-path");
                }
            }
        }
        track.still_active = layout.needs_still;
        if !layout.needs_still {
            track.still = None;
            track.still_captured_at_ms = None;
            track.still_video_time_ms = None;
            track.still_slow_streak = 0;
            track.still_slow = false;
            track.still_interval_ms = None;
            return;
        }
        let playing = !track.element.paused() && !track.element.ended();
        let (max_side, interval_ms) =
            overlay_clip::still_policy(playing, layout.covered_by_dialog, track.still_slow);
        track.still_interval_ms = interval_ms;
        let now_ms = web_sys::window()
            .and_then(|w| w.performance())
            .map_or(0.0, |p| p.now());
        let current_time_s = track.element.current_time();
        let video_time_ms = if current_time_s.is_finite() && current_time_s >= 0.0 {
            Some((current_time_s * 1000.0).round() as u64)
        } else {
            None
        };
        if overlay_clip::should_capture_still(
            layout.needs_still,
            interval_ms,
            track.still.is_some(),
            track.still_tainted,
            now_ms,
            track.still_captured_at_ms,
            video_time_ms,
            track.still_video_time_ms,
        ) {
            capture_web_video_still(
                track,
                still_canvas,
                still_ctx,
                repaint_cb,
                max_side,
                now_ms,
                video_time_ms,
            );
        }
    }

    fn video_frame(&self, object: &str) -> Option<Arc<VideoFrame>> {
        self.tracks
            .get(object)
            .and_then(|track| track.still.as_ref().map(Arc::clone))
    }

    fn still_refresh_interval_ms(&self) -> Option<u32> {
        let mut best: Option<u32> = None;
        for track in self.tracks.values() {
            if track.is_video
                && track.still_active
                && !track.still_tainted
                && !track.element.paused()
                && !track.element.ended()
                && let Some(ms) = track.still_interval_ms
                && ms.is_finite()
                && ms > 0.0
            {
                let ms_u32 = (ms.ceil() as u32).max(1);
                best = Some(best.map_or(ms_u32, |cur| cur.min(ms_u32)));
            }
        }
        best
    }

    fn set_caption_look(&mut self, look: &CaptionLook) {
        if self.caption_look != *look {
            self.caption_look = look.clone();
            for track in self.tracks.values_mut() {
                track.caption_clip.invalidate();
            }
        }
    }

    fn shows_video_captions(&self) -> bool {
        true
    }

    fn show_caption(&mut self, object: &str, text: Option<&str>) {
        let Some(track) = self.tracks.get_mut(object) else {
            return;
        };
        if !track.is_video {
            return;
        }
        let Some(caption) = track.caption.clone() else {
            return;
        };
        let container_style = caption.container.style();
        track.caption_clip.reset();
        let _ = container_style.remove_property("clip-path");
        let _ = container_style.remove_property("-webkit-clip-path");
        match text.filter(|text| !text.is_empty()) {
            Some(text) => {
                caption.box_el.set_text_content(Some(text));
                track.caption_visible = true;
                let _ = container_style.set_property("display", "block");
            }
            None => {
                caption.box_el.set_text_content(Some(""));
                track.caption_visible = false;
                let _ = container_style.set_property("display", "none");
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn capture_web_video_still(
    track: &mut WebTrack,
    still_canvas: &mut Option<web_sys::HtmlCanvasElement>,
    still_ctx: &mut Option<web_sys::CanvasRenderingContext2d>,
    repaint_cb: &Option<Arc<dyn Fn() + Send + Sync>>,
    max_side: u32,
    now_ms: f64,
    video_time_ms: Option<u64>,
) {
    use wasm_bindgen::JsCast as _;
    let Some(video) = track.element.dyn_ref::<web_sys::HtmlVideoElement>() else {
        return;
    };
    if video.ready_state() < 2 {
        return;
    }
    let Some((cw, ch)) =
        overlay_clip::capture_still_dimensions(video.video_width(), video.video_height(), max_side)
    else {
        return;
    };
    if still_canvas.is_none() || still_ctx.is_none() {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let Ok(el) = document.create_element("canvas") else {
            return;
        };
        let Ok(canvas) = el.dyn_into::<web_sys::HtmlCanvasElement>() else {
            return;
        };
        let opts = js_sys::Object::new();
        let _ = js_sys::Reflect::set(
            &opts,
            &wasm_bindgen::JsValue::from_str("willReadFrequently"),
            &wasm_bindgen::JsValue::TRUE,
        );
        let Ok(Some(ctx_obj)) = canvas.get_context_with_context_options("2d", &opts) else {
            return;
        };
        let Ok(ctx) = ctx_obj.dyn_into::<web_sys::CanvasRenderingContext2d>() else {
            return;
        };
        *still_canvas = Some(canvas);
        *still_ctx = Some(ctx);
    }
    let (Some(canvas), Some(ctx)) = (still_canvas.as_ref(), still_ctx.as_ref()) else {
        return;
    };
    if canvas.width() != cw {
        canvas.set_width(cw);
    }
    if canvas.height() != ch {
        canvas.set_height(ch);
    }
    if ctx
        .draw_image_with_html_video_element_and_dw_and_dh(
            video,
            0.0,
            0.0,
            f64::from(cw),
            f64::from(ch),
        )
        .is_err()
    {
        return;
    }
    let image_data = ctx.get_image_data(0.0, 0.0, f64::from(cw), f64::from(ch));
    match image_data {
        Ok(img) => {
            let after_ms = web_sys::window()
                .and_then(|w| w.performance())
                .map_or(now_ms, |p| p.now());
            let elapsed_ms = after_ms - now_ms;
            overlay_clip::record_still_capture_duration(
                elapsed_ms,
                &mut track.still_slow_streak,
                &mut track.still_slow,
            );
            track.still = Some(Arc::new(VideoFrame {
                pts_ms: video_time_ms.unwrap_or(0),
                width: cw,
                height: ch,
                rgba: img.data().0,
            }));
            track.still_captured_at_ms = Some(now_ms);
            track.still_video_time_ms = video_time_ms;
            WebBackend::notify_repaint(repaint_cb);
        }
        Err(_) => {
            *still_canvas = None;
            *still_ctx = None;
            track.still_tainted = true;
            track.still = None;
        }
    }
}

// ---------------------------------------------------------------- Default Backend Factory

/// Default backend type for the target platform.
#[cfg(not(target_arch = "wasm32"))]
pub type DefaultMediaBackend = RodioBackend;

/// Default backend type for the target platform.
#[cfg(target_arch = "wasm32")]
pub type DefaultMediaBackend = WebBackend;

/// Create a new default media backend for the current platform.
#[must_use]
pub fn create_default_backend() -> Box<dyn MediaBackend> {
    Box::new(DefaultMediaBackend::new())
}

/// Generate a valid 44-byte WAV header plus PCM samples for testing and fallback.
#[must_use]
pub fn tiny_wav_bytes() -> Vec<u8> {
    let num_samples: u32 = 100;
    let data_len: u32 = num_samples.saturating_mul(2); // 16-bit mono = 2 bytes per sample
    let file_size: u32 = 36u32.saturating_add(data_len);

    let mut bytes = Vec::with_capacity(44usize.saturating_add(data_len as usize));
    // RIFF header
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&file_size.to_le_bytes());
    bytes.extend_from_slice(b"WAVE");

    // fmt chunk
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes()); // subchunk size (16 for PCM)
    bytes.extend_from_slice(&1u16.to_le_bytes()); // audio format (1 = PCM)
    bytes.extend_from_slice(&1u16.to_le_bytes()); // channels (1 = mono)
    bytes.extend_from_slice(&44100u32.to_le_bytes()); // sample rate
    bytes.extend_from_slice(&(44100u32.saturating_mul(2)).to_le_bytes()); // byte rate
    bytes.extend_from_slice(&2u16.to_le_bytes()); // block align
    bytes.extend_from_slice(&16u16.to_le_bytes()); // bits per sample

    // data chunk
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());

    // 100 samples of a small sine/triangle wave
    for i in 0..num_samples {
        let sample = if (i % 2) == 0 { 500i16 } else { -500i16 };
        bytes.extend_from_slice(&sample.to_le_bytes());
    }

    bytes
}

/// A seek closer than this to where the media already is changes nothing a
/// learner can see, so it is skipped (a cue that holds a video snaps it back
/// to the cue a frame or two after it played past it).
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) const SEEK_NOOP_SECS: f64 = 0.1;

/// Largest file the web player loads whole to make a stream seekable.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) const WHOLE_FILE_MAX_BYTES: f64 = 512.0 * 1024.0 * 1024.0;

/// Whether seeking from `current` to `target` (seconds) moves the media.
/// A target of any size moves media that has not moved yet (`current` is
/// the start), so a trim start of a few milliseconds is always applied
/// instead of playing the trimmed lead-in; elsewhere a seek within
/// [`SEEK_NOOP_SECS`] of where the media already is (a cue snap-back a
/// frame after it played past the cue) changes nothing visible and is
/// skipped.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn seek_moves(current: f64, target: f64) -> bool {
    !current.is_finite()
        || (current == 0.0 && target > 0.0)
        || (current - target).abs() >= SEEK_NOOP_SECS
}

/// Whether a seek from `current` to `target` (seconds) leaves a removed
/// part: the position is inside a removed part (`removed_ms`, half-open
/// file-time ranges) and the target is outside that same part. Such a
/// seek always moves the media, however short the part is.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn seek_leaves_removed_part(
    current: f64,
    target: f64,
    removed_ms: &[(u64, u64)],
) -> bool {
    if !current.is_finite() || !target.is_finite() || current < 0.0 || target < 0.0 {
        return false;
    }
    removed_ms.iter().any(|&(start_ms, end_ms)| {
        let start_secs = start_ms as f64 / 1000.0;
        let end_secs = end_ms as f64 / 1000.0;
        start_secs <= current && current < end_secs && (target < start_secs || target >= end_secs)
    })
}

/// [`seek_moves`] plus [`seek_leaves_removed_part`]: the no-op threshold
/// still applies to every other seek.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn seek_moves_with_removed(
    current: f64,
    target: f64,
    removed_ms: &[(u64, u64)],
) -> bool {
    seek_moves(current, target) || seek_leaves_removed_part(current, target, removed_ms)
}

/// Resolve a web seek target in seconds: for a paused video seeking at or
/// past its effective end (including an untrimmed trailing cut resolved
/// against a known element duration), maps onto the held last kept frame
/// (1 ms before the end) and returns `(effective_secs, Some(end_ms))`.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_resolve_seek_secs(
    seconds: f64,
    duration_secs: f64,
    is_video: bool,
    paused: bool,
    effective_start_ms: u64,
    effective_end_ms: Option<u64>,
    removed_ms: &[(u64, u64)],
) -> (f64, Option<u64>) {
    if !seconds.is_finite() || seconds < 0.0 || !is_video || !paused {
        return (seconds, None);
    }
    let known_duration_ms = (duration_secs.is_finite()
        && duration_secs > 0.0
        && duration_secs * 1000.0 < u64::MAX as f64)
        .then(|| (duration_secs * 1000.0).round() as u64);
    let resolved_end_ms = effective_end_ms.or_else(|| {
        known_duration_ms.and_then(|dur| resolved_effective_end_ms(dur, None, removed_ms))
    });
    let duration_ms = known_duration_ms.unwrap_or(u64::MAX);
    let ms = if seconds * 1000.0 >= u64::MAX as f64 {
        u64::MAX
    } else {
        (seconds * 1000.0).round() as u64
    };
    if let Some(held_ms) = held_end_ms(ms, duration_ms, effective_start_ms, resolved_end_ms) {
        (held_ms as f64 / 1000.0, resolved_end_ms)
    } else {
        (seconds, None)
    }
}

/// Whether a web seek from `current` to `target` (seconds) must bypass the
/// no-op threshold: either it leaves a removed part, or it is a paused
/// held-end seek (`held_end_ms = Some(end_ms)`) moving off a trimmed or
/// removed tail (`current >= end_ms`).
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_seek_forces_move(
    current: f64,
    target: f64,
    removed_ms: &[(u64, u64)],
    held_end_ms: Option<u64>,
) -> bool {
    seek_leaves_removed_part(current, target, removed_ms)
        || held_end_ms
            .is_some_and(|end_ms| !current.is_finite() || current >= end_ms as f64 / 1000.0)
}

/// Whether a web seek from `current` to `target` (seconds) moves the media
/// element, accounting for removed parts and paused held-end seeks.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn web_seek_moves(
    current: f64,
    target: f64,
    removed_ms: &[(u64, u64)],
    held_end_ms: Option<u64>,
) -> bool {
    seek_moves_with_removed(current, target, removed_ms)
        || web_seek_forces_move(current, target, removed_ms, held_end_ms)
}

/// Whether a stream whose browser-reported seekable ranges are `ranges` can
/// seek to `target`. A server that ignores HTTP byte ranges leaves nothing
/// seekable but the start (`[0, 0]`), and a seek past it sends the media back
/// to the start instead.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn seek_reachable(ranges: &[(f64, f64)], target: f64) -> bool {
    target <= SEEK_NOOP_SECS
        || ranges.iter().any(|&(start, end)| {
            start.is_finite()
                && end.is_finite()
                && target >= start - SEEK_NOOP_SECS
                && target <= end + SEEK_NOOP_SECS
        })
}

/// Whether the web player may load a file of `content_length` bytes (from the
/// HTTP header) whole so it can seek in it. A missing length is not allowed:
/// without a declared bound, a chunked or live body could be buffered into
/// memory without limit.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn whole_file_allowed(content_length: Option<f64>) -> bool {
    content_length.is_some_and(|len| (0.0..=WHOLE_FILE_MAX_BYTES).contains(&len))
}

/// `seconds` clamped to a known `duration`, so a seek past the end of a clip
/// (a slide longer than its media) is judged against the clip's real end.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn clamped_seek_secs(seconds: f64, duration: Option<f64>) -> f64 {
    match duration {
        Some(duration) if duration.is_finite() && duration >= 0.0 => seconds.min(duration),
        _ => seconds,
    }
}

/// [`seek_reachable`] with the target first clamped to `duration`.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn seek_reachable_clamped(
    ranges: &[(f64, f64)],
    target: f64,
    duration: Option<f64>,
) -> bool {
    seek_reachable(ranges, clamped_seek_secs(target, duration))
}

/// Whether `url` names a streamed file worth reopening whole. An empty URL
/// has nothing to fetch, and a blob or data URL is already in memory and
/// seekable, so reopening it can only fail.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn is_streamable_for_whole_file(url: &str) -> bool {
    !url.is_empty() && !url.starts_with("blob:") && !url.starts_with("data:")
}

/// Whether a track already playing `track_src` under an object id may serve a
/// `play` of `new_src`. Object ids are unique per slide only, so a finished
/// track or one holding another file must never be reused.
pub(crate) fn reuse_track(track_src: &str, new_src: &str, ended: bool) -> bool {
    !ended && track_src == new_src
}

/// Variant of [`reuse_track`] that also rejects tracks whose media element
/// entered a load-error state (e.g. HTTP/network failure or `NotSupportedError`),
/// while still reusing healthy paused or autoplay-blocked tracks.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn reuse_track_for_state(
    track_src: &str,
    new_src: &str,
    ended: bool,
    load_failed: bool,
) -> bool {
    !load_failed && reuse_track(track_src, new_src, ended)
}

/// Active linear ramp on a Web Audio `GainNode`, tracked in Rust so cancelling
/// and retargeting a ramp mid-flight (e.g. at 120 Hz where frames arrive faster
/// than the 15 ms ramp) starts from the interpolated value instead of snapping
/// back to the previous `setValueAtTime` anchor.
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GainRamp {
    pub(crate) start_time: f64,
    pub(crate) end_time: f64,
    pub(crate) start_val: f32,
    pub(crate) end_val: f32,
}

#[cfg(any(target_arch = "wasm32", test))]
impl GainRamp {
    pub(crate) const WEB_RAMP_SECS: f64 = 0.015;

    pub(crate) fn constant(val: f32) -> Self {
        let v = sanitize_volume(val);
        Self {
            start_time: 0.0,
            end_time: 0.0,
            start_val: v,
            end_val: v,
        }
    }

    pub(crate) fn value_at(self, now: f64) -> f32 {
        let start = sanitize_volume(self.start_val);
        let end = sanitize_volume(self.end_val);
        if !now.is_finite()
            || !self.start_time.is_finite()
            || !self.end_time.is_finite()
            || self.end_time <= self.start_time
        {
            return end;
        }
        if now <= self.start_time {
            return start;
        }
        if now >= self.end_time {
            return end;
        }
        let span = self.end_time - self.start_time;
        if span <= 0.0 || !span.is_finite() {
            return end;
        }
        let frac = ((now - self.start_time) / span).clamp(0.0, 1.0);
        let val = f64::from(start) + (f64::from(end) - f64::from(start)) * frac;
        #[allow(clippy::cast_possible_truncation)]
        sanitize_volume(val as f32)
    }

    pub(crate) fn retarget(self, now: f64, target: f32, ramp: bool) -> (f32, Self) {
        let target = sanitize_volume(target);
        if !ramp || !now.is_finite() {
            return (target, Self::constant(target));
        }
        let current = self.value_at(now);
        let next = Self {
            start_time: now,
            end_time: now + Self::WEB_RAMP_SECS,
            start_val: current,
            end_val: target,
        };
        (current, next)
    }
}

#[cfg(test)]
mod bughunt_m26_a7_native_video;
#[cfg(test)]
mod f23_last_frame_tests;
#[cfg(test)]
mod hunt0191_d_tests;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod m85_camera_tests;
#[cfg(test)]
mod tests;
