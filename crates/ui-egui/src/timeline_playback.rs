//! Timeline playback for the editor (M12 step 2).
//!
//! Authoring-only playback: the timeline Play button and scrubbing move
//! the playhead and ask the desktop backend for the frame at
//! `playhead_ms - timing.start_ms` for each video whose timing includes
//! the playhead. No `coursecraft-logic` player runs here, so triggers,
//! cues, layers and states never fire and the document is never changed:
//! nothing here touches `Session`, the undo stack, or stored fields.
//!
//! The backend is behind the [`TimelineMedia`] trait so tests can drive
//! the whole state machine with a fake frame source.
//!
//! # Web placeholder
//!
//! The web editor keeps its existing placeholder for now (plan M12 step
//! 2): on `wasm32` `TimelinePlayback::create_default()` uses the null
//! backend, so no video frames are drawn and the poster stays. The play
//! state machine still compiles and runs, but no media sounds.

use coursecraft_course::{ClipMap, Course, MediaCut, ObjectKind, Timing};
use coursecraft_playback::{MediaBackend, MediaFailure, MediaKind, VideoFrame};
use std::sync::Arc;

/// How far the media clock may sit from `target + elapsed` and still count as
/// having caught up with a seek made during playback.
const SEEK_GUARD_TOLERANCE_MS: i64 = 300;
/// The media clock is trusted again this long after a seek, caught up or not.
const SEEK_GUARD_TIMEOUT_MS: u64 = 1500;

/// Backend the timeline drives, without the runtime's trigger rules.
///
/// Implemented by the desktop (`RodioBackend`) and web backends through
/// [`MediaBackend`] and by fakes in tests.
pub trait TimelineMedia {
    /// Play or resume one track.
    fn play(&mut self, object: &str, src: &str, kind: MediaKind, bytes: Arc<[u8]>);
    /// Pause one track, keeping its last frame.
    fn pause(&mut self, object: &str);
    /// Move one track's decoder to `ms`.
    fn seek(&mut self, object: &str, ms: u64);
    /// Current playback position, when playing.
    fn position_ms(&self, object: &str) -> Option<u64>;
    /// Newest decoded frame, when the backend has one.
    fn video_frame(&self, object: &str) -> Option<Arc<VideoFrame>>;
    /// Plain-language error message if video preview decoding failed.
    fn video_error(&self, _object: &str) -> Option<String> {
        None
    }
    /// Set one track's own volume (`0.0`-`1.0`). Default is a no-op.
    fn set_object_volume(&mut self, _object: &str, _volume: f32) {}
    /// Set one track's own playback rate, the author's. Default is a no-op.
    fn set_object_rate(&mut self, _object: &str, _rate: f32) {}
    /// Objects that finished since the last call.
    fn take_ended(&mut self) -> Vec<String>;
    /// Objects whose play failed since the last call.
    fn take_failures(&mut self) -> Vec<(String, MediaFailure)> {
        Vec::new()
    }
    /// Stop every track and drop workers.
    fn stop_all(&mut self);
    /// Simulate real time passing (fakes only; the real backend's
    /// positions advance on their own). Default is a no-op.
    fn advance_clock(&mut self, _delta_ms: u64) {}
    /// Fakes only: seeks stop moving the reported position, like a decoder that
    /// has not caught up yet.
    #[cfg(test)]
    fn set_seek_lag_for_test(&mut self, _lag: bool) {}
    /// Fakes only: force the reported position of one track.
    #[cfg(test)]
    fn set_position_for_test(&mut self, _object: &str, _ms: u64) {}
    /// Whether the backend has reported no audio output device. Default
    /// is `false`.
    fn no_device(&self) -> bool {
        false
    }
    /// Backend calls in order (tests only; default is empty).
    #[cfg(test)]
    fn calls_for_test(&self) -> Vec<String> {
        Vec::new()
    }
}

impl TimelineMedia for Box<dyn MediaBackend> {
    fn play(&mut self, object: &str, src: &str, kind: MediaKind, bytes: Arc<[u8]>) {
        (**self).play(object, src, kind, bytes);
    }

    fn pause(&mut self, object: &str) {
        (**self).pause(object);
    }

    fn seek(&mut self, object: &str, ms: u64) {
        (**self).seek(object, ms);
    }

    fn position_ms(&self, object: &str) -> Option<u64> {
        (**self).position_ms(object)
    }

    fn video_frame(&self, object: &str) -> Option<Arc<VideoFrame>> {
        (**self).video_frame(object)
    }

    fn video_error(&self, object: &str) -> Option<String> {
        (**self).video_error(object).map(str::to_owned)
    }

    fn set_object_volume(&mut self, object: &str, volume: f32) {
        (**self).set_object_volume(object, volume);
    }

    fn set_object_rate(&mut self, object: &str, rate: f32) {
        (**self).set_object_rate(object, rate);
    }

    fn take_ended(&mut self) -> Vec<String> {
        (**self).take_ended()
    }

    fn take_failures(&mut self) -> Vec<(String, MediaFailure)> {
        (**self).take_failures()
    }

    fn stop_all(&mut self) {
        (**self).stop_all();
    }

    fn no_device(&self) -> bool {
        (**self).no_device()
    }
}

/// One audio or video object on the slide being played.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineTrack {
    /// Object id on the slide.
    pub object_id: String,
    /// Media `src` under `media/`.
    pub src: String,
    /// Audio or video.
    pub kind: MediaKind,
    /// Start of the track on the slide timeline.
    pub start_ms: u32,
    /// Effective end of the track on the slide timeline (exclusive).
    pub end_ms: u32,
    /// Optional file-time trim bounds.
    pub trim: Option<coursecraft_course::Trim>,
    /// Removed parts of the clip, in file time.
    pub cuts: Vec<MediaCut>,
    /// The author's playback rate.
    pub rate: f32,
    /// Media bytes, resolved from the editor's store at sync time.
    pub bytes: Arc<[u8]>,
    /// The backend has a live (paused or playing) track for this object.
    pub started: bool,
    /// The media reached its natural end during this playback/seek pass; do not
    /// re-start it while the slide timeline continues past the media's end.
    ended: bool,
    /// Probed media file duration in ms, if known.
    media_duration_ms: Option<u64>,
    /// Monotonic timestamp when we started waiting for a frame, if any.
    pending_since_mono: Option<u64>,
    /// Plain-language error message when preview decoding failed or timed out.
    failed: Option<String>,
    /// The removed part a skip seek was last sent for during Play, as
    /// `(cut start_ms, file position the seek was sent at)`, so a decoder
    /// still reporting positions inside the part is not seeked every tick.
    cut_skip_state: Option<(u64, u64)>,
}

/// Tracks a timing row needs to build one [`TimelineTrack`].
#[derive(Debug, Clone, PartialEq)]
pub struct TrackSpec {
    /// Object id on the slide.
    pub object_id: String,
    /// Media `src`.
    pub src: String,
    /// Audio or video.
    pub kind: MediaKind,
    /// Stored timing.
    pub timing: Timing,
    /// Optional file-time trim bounds.
    pub trim: Option<coursecraft_course::Trim>,
    /// Removed parts of the clip, in file time.
    pub cuts: Vec<MediaCut>,
    /// The author's playback rate.
    pub rate: f32,
}

/// Every audio and video object on `slide_id`, base and layers in order.
#[must_use]
pub fn timeline_track_specs(course: &Course, slide_id: &str) -> Vec<TrackSpec> {
    let Some(slide) = course.slide(slide_id) else {
        return Vec::new();
    };
    let mut specs = Vec::new();
    let mut push = |object: &coursecraft_course::Object| {
        // A closed timeline eye mutes the object here too, as it does for the learner.
        if object.editor_hidden {
            return;
        }
        let (src, kind, trim, cuts, rate) = match &object.kind {
            ObjectKind::Audio {
                src,
                trim,
                cuts,
                rate,
                ..
            } => (src.clone(), MediaKind::Audio, *trim, cuts.clone(), *rate),
            ObjectKind::Video {
                src,
                trim,
                cuts,
                rate,
                ..
            } => (src.clone(), MediaKind::Video, *trim, cuts.clone(), *rate),
            _ => return,
        };
        specs.push(TrackSpec {
            object_id: object.id.clone(),
            src,
            kind,
            timing: object.timing,
            trim,
            cuts,
            rate,
        });
    };
    for object in &slide.objects {
        push(object);
    }
    for layer in &slide.layers {
        for object in &layer.objects {
            push(object);
        }
    }
    specs
}

/// Whether `playhead_ms` falls inside `[start_ms, end_ms]`.
/// The end is included so scrubbing to the exact end of the timeline
/// still shows the track's last frame instead of the poster.
#[must_use]
pub fn timing_includes(start_ms: u32, end_ms: u32, playhead_ms: u32) -> bool {
    playhead_ms >= start_ms && playhead_ms <= end_ms
}

/// Whether `playhead_ms` falls inside the half-open playback window `[start_ms, end_ms)`.
fn playback_includes(start_ms: u32, end_ms: u32, playhead_ms: u32) -> bool {
    playhead_ms >= start_ms && playhead_ms < end_ms
}

/// The one time map of `track`'s clip over its probed file length.
/// Slide time since the track's start is clip time (the track's bar start
/// is where the kept clip begins), so every offset goes through this map.
fn track_clip_map(track: &TimelineTrack) -> ClipMap {
    ClipMap::new(track.trim, &track.cuts, track.media_duration_ms).at_rate(track.rate)
}

/// File-time offset in ms for `track` at `playhead_ms`: the slide-time
/// distance from the track's start, read as clip time and converted to
/// file time. Past the kept end this gives the effective end.
fn track_file_offset_ms(track: &TimelineTrack, playhead_ms: u32) -> u64 {
    let clip_ms = u64::from(playhead_ms.saturating_sub(track.start_ms));
    let map = track_clip_map(track);
    map.clip_to_file_ms(clip_ms)
        .or_else(|| map.effective_end_ms())
        .unwrap_or_else(|| map.effective_start_ms())
}

/// Effective end of playable media in file time for `track`.
fn effective_media_end_ms(track: &TimelineTrack) -> Option<u64> {
    track_clip_map(track).effective_end_ms()
}

/// The file time a paused video should hold at the end of its clip.
///
/// Ranges are half-open, so the frame at `effective_end_ms()` is already
/// the first removed (or trimmed-away) frame when a cut or the trim ends
/// the clip early: hold the last kept frame instead, one millisecond
/// before the end and never below the effective start. When the end is
/// the real end of the probed file there is no removed frame past it, so
/// the end itself is held, exactly as before.
fn held_end_file_ms(map: &ClipMap, file_ms: Option<u64>) -> Option<u64> {
    let end_ms = map.effective_end_ms()?;
    if file_ms.is_some_and(|file_end| file_end == end_ms) {
        return Some(end_ms);
    }
    Some(end_ms.saturating_sub(1).max(map.effective_start_ms()))
}

/// `raw_file_ms` clamped for display: at or past the clip's effective end
/// it becomes the held last-kept frame of [`held_end_file_ms`].
fn clamped_track_offset_ms(track: &TimelineTrack, raw_file_ms: u64) -> u64 {
    let map = track_clip_map(track);
    match (
        map.effective_end_ms(),
        held_end_file_ms(&map, track.media_duration_ms),
    ) {
        (Some(end_ms), Some(held_ms)) if raw_file_ms >= end_ms => held_ms,
        _ => raw_file_ms,
    }
}

/// Clamp `ms` into the checked `u32` range for slide time.
fn clamp_playhead(ms: u64, duration_ms: u32) -> u32 {
    let duration = u64::from(duration_ms);
    ms.min(duration).min(u64::from(u32::MAX)) as u32
}

/// Probe and cache the natural media duration for `track`, if bytes are present.
fn ensure_media_duration(track: &mut TimelineTrack) -> Option<u64> {
    if track.media_duration_ms.is_none() && !track.bytes.is_empty() {
        track.media_duration_ms =
            coursecraft_playback::media_duration_ms(track.kind, &track.src, &track.bytes);
    }
    track.media_duration_ms
}

/// Default timeout (ms) before a hung video preview decode gives up and shows a placeholder.
pub(crate) const DEFAULT_VIDEO_DECODE_TIMEOUT_MS: u64 = 5_000;

/// Editor timeline playback: owns the current slide's audio and video
/// tracks and advances the playhead during Play.
pub struct TimelinePlayback {
    backend: Box<dyn TimelineMedia>,
    tracks: Vec<TimelineTrack>,
    slide_id: String,
    duration_ms: u32,
    playing: bool,
    /// Playhead at the last start or seek, for the real-time fallback clock.
    anchor_playhead: u32,
    /// Monotonic clock value at the anchor.
    anchor_mono: u64,
    /// Newest monotonic clock value seen.
    last_mono: u64,
    /// The playhead was scrubbed or sought and no seek has been flushed yet.
    /// Rapid scrubs coalesce: only the newest position is ever sent.
    seek_pending: bool,
    /// A seek made while playing: `(target playhead, mono at seek)`. Until the
    /// backend's media clock agrees with the target the playhead ignores it, since
    /// a decoder reports its old position for a moment after a seek.
    seek_guard: Option<(u32, u64)>,
    /// Timeout before a hung video preview decode gives up.
    decode_timeout_ms: u64,
    /// Last synced `(revision, slide_id, media.len())` to skip rebuilding track specs on idle frames.
    synced_key: Option<(u64, String, usize)>,
}

impl TimelinePlayback {
    /// Create playback on the default backend for this platform.
    #[must_use]
    pub fn create_default() -> Self {
        #[cfg(target_arch = "wasm32")]
        {
            // The web editor keeps its placeholder for now (plan M12
            // step 2): no video frames are drawn and no audio sounds,
            // so nothing changes there yet.
            let backend: Box<dyn MediaBackend> = Box::new(coursecraft_playback::NullBackend::new());
            Self::with_backend(Box::new(backend))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Self::with_backend(Box::new(coursecraft_playback::create_default_backend()))
        }
    }

    /// Create playback on an explicit backend (fakes in tests).
    #[must_use]
    pub fn with_backend(backend: Box<dyn TimelineMedia>) -> Self {
        Self {
            backend,
            tracks: Vec::new(),
            slide_id: String::new(),
            duration_ms: 100,
            playing: false,
            anchor_playhead: 0,
            anchor_mono: 0,
            last_mono: 0,
            seek_pending: false,
            seek_guard: None,
            decode_timeout_ms: DEFAULT_VIDEO_DECODE_TIMEOUT_MS,
            synced_key: None,
        }
    }

    /// Update the monotonic clock so paused video decode timeouts can be tracked.
    pub fn update_clock(&mut self, now_mono: u64) {
        self.last_mono = now_mono;
    }

    /// Plain-language error message if `object` failed or timed out during preview decode.
    #[must_use]
    pub fn video_error_for(&self, object: &str) -> Option<&str> {
        self.tracks
            .iter()
            .find(|track| track.object_id == object)
            .and_then(|track| track.failed.as_deref())
    }

    /// Whether Play is running.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Slide this state is bound to (`""` until the first sync).
    #[must_use]
    pub fn slide_id(&self) -> &str {
        &self.slide_id
    }

    /// The slide's tracks, in slide order.
    #[must_use]
    pub fn tracks(&self) -> &[TimelineTrack] {
        &self.tracks
    }

    /// Rebuild the track list for `slide_id` from the course.
    ///
    /// Changing the slide stops everything and drops workers. Changing
    /// the track list on the same slide (a document edit) stops playback
    /// but keeps the workers, so the frame on screen stays correct.
    /// Calling this every frame is cheap: an unchanged list is a no-op.
    pub fn sync_slide(
        &mut self,
        course: &Course,
        slide_id: &str,
        duration_ms: u32,
        media: &[(String, Arc<[u8]>)],
        playhead_ms: u32,
    ) {
        self.sync_slide_indexed(
            course,
            slide_id,
            duration_ms,
            media,
            None,
            None,
            playhead_ms,
        );
    }

    /// Revision- and index-accelerated variant of [`Self::sync_slide`].
    ///
    /// When `(revision, slide_id, media.len())` and `duration_ms` are unchanged,
    /// skips rebuilding `specs` and `next` and only services ended/pending videos.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync_slide_indexed(
        &mut self,
        course: &Course,
        slide_id: &str,
        duration_ms: u32,
        media: &[(String, Arc<[u8]>)],
        media_index: Option<&std::collections::HashMap<String, usize>>,
        revision: Option<u64>,
        playhead_ms: u32,
    ) {
        let duration_ms = duration_ms.max(100);
        if let Some(rev) = revision
            && self.duration_ms == duration_ms
            && self
                .synced_key
                .as_ref()
                .is_some_and(|(r, sid, mlen)| *r == rev && sid == slide_id && *mlen == media.len())
        {
            self.drain_ended();
            self.update_video_decode_status(playhead_ms.min(duration_ms));
            if !self.playing {
                self.arm_videos_at(playhead_ms.min(duration_ms));
            }
            return;
        }
        let specs = timeline_track_specs(course, slide_id);
        let next: Vec<TimelineTrack> = specs
            .iter()
            .map(|spec| {
                let bytes = match media_index {
                    Some(index) => match index.get(&spec.src) {
                        Some(&idx) => match media.get(idx) {
                            Some((name, bytes)) if name == &spec.src => Arc::clone(bytes),
                            _ => media
                                .iter()
                                .find(|(name, _)| name == &spec.src)
                                .map(|(_, bytes)| Arc::clone(bytes))
                                .unwrap_or_else(|| Arc::new([])),
                        },
                        None => Arc::new([]),
                    },
                    None => media
                        .iter()
                        .find(|(name, _)| name == &spec.src)
                        .map(|(_, bytes)| Arc::clone(bytes))
                        .unwrap_or_else(|| Arc::new([])),
                };
                let start_ms = spec.timing.start_ms.min(duration_ms);
                let end_ms = spec
                    .timing
                    .end_ms
                    .unwrap_or(duration_ms)
                    .max(start_ms)
                    .min(duration_ms);
                TimelineTrack {
                    object_id: spec.object_id.clone(),
                    src: spec.src.clone(),
                    kind: spec.kind,
                    start_ms,
                    end_ms,
                    trim: spec.trim,
                    cuts: spec.cuts.clone(),
                    rate: spec.rate,
                    bytes,
                    started: false,
                    ended: false,
                    media_duration_ms: None,
                    pending_since_mono: None,
                    failed: None,
                    cut_skip_state: None,
                }
            })
            .collect();
        if slide_id != self.slide_id.as_str() {
            self.backend.stop_all();
            self.playing = false;
            self.seek_pending = false;
            self.seek_guard = None;
            self.slide_id = slide_id.to_owned();
            self.tracks = next;
            self.duration_ms = duration_ms;
            self.synced_key = revision.map(|rev| (rev, slide_id.to_owned(), media.len()));
            // Arm each video whose timing includes the playhead and
            // request its frame, without needing a click: a worker only
            // exists after a seek, so without this the canvas would show
            // the placeholder on a freshly selected slide.
            self.arm_videos_at(playhead_ms.min(duration_ms));
            return;
        }
        // Same slide: compare without `started`, so an unchanged list
        // does not stop a running Play.
        let same = self.tracks.len() == next.len()
            && self.tracks.iter().zip(next.iter()).all(|(old, new)| {
                old.object_id == new.object_id
                    && old.src == new.src
                    && old.kind == new.kind
                    && old.start_ms == new.start_ms
                    && old.end_ms == new.end_ms
                    && old.trim == new.trim
                    && old.cuts == new.cuts
                    && (old.rate - new.rate).abs() <= f32::EPSILON
            });
        if same {
            self.duration_ms = duration_ms;
            self.synced_key = revision.map(|rev| (rev, slide_id.to_owned(), media.len()));
            // A track whose worker ended (e.g. Play reached the end and
            // the backend removed the worker) is re-armed here so a later
            // scrub still produces a frame.
            self.drain_ended();
            self.update_video_decode_status(playhead_ms.min(duration_ms));
            if !self.playing {
                self.arm_videos_at(playhead_ms.min(duration_ms));
            }
            return;
        }
        if self.playing {
            for track in &self.tracks {
                if track.started {
                    self.backend.pause(&track.object_id);
                }
            }
            self.playing = false;
        }
        // Keep the frame and error/pending state for tracks that survive the edit
        // with the same src; forget the rest.
        struct PrevTrackState {
            src: String,
            started: bool,
            start_ms: u32,
            end_ms: u32,
            trim: Option<coursecraft_course::Trim>,
            cuts: Vec<coursecraft_course::MediaCut>,
            media_duration_ms: Option<u64>,
            pending_since_mono: Option<u64>,
            failed: Option<String>,
        }
        let prev_state: std::collections::HashMap<String, PrevTrackState> = self
            .tracks
            .iter()
            .map(|track| {
                (
                    track.object_id.clone(),
                    PrevTrackState {
                        src: track.src.clone(),
                        started: track.started,
                        start_ms: track.start_ms,
                        end_ms: track.end_ms,
                        trim: track.trim,
                        cuts: track.cuts.clone(),
                        media_duration_ms: track.media_duration_ms,
                        pending_since_mono: track.pending_since_mono,
                        failed: track.failed.clone(),
                    },
                )
            })
            .collect();
        self.tracks = next;
        let clamped_playhead = playhead_ms.min(duration_ms);
        let mut reseek_videos: Vec<(usize, String, u64)> = Vec::new();
        for (index, track) in self.tracks.iter_mut().enumerate() {
            if let Some(prev) = prev_state.get(&track.object_id)
                && prev.src == track.src
            {
                track.started = prev.started;
                track.media_duration_ms = prev.media_duration_ms;
                track.pending_since_mono = prev.pending_since_mono;
                track.failed = prev.failed.clone();
                let mapping_changed = prev.start_ms != track.start_ms
                    || prev.end_ms != track.end_ms
                    || prev.trim != track.trim
                    || prev.cuts != track.cuts;
                if track.kind == MediaKind::Video
                    && track.started
                    && track.failed.is_none()
                    && mapping_changed
                    && timing_includes(track.start_ms, track.end_ms, clamped_playhead)
                {
                    let _ = ensure_media_duration(track);
                    let raw_offset = track_file_offset_ms(track, clamped_playhead);
                    let offset = clamped_track_offset_ms(track, raw_offset);
                    reseek_videos.push((index, track.object_id.clone(), offset));
                }
            }
        }
        self.duration_ms = duration_ms;
        self.synced_key = revision.map(|rev| (rev, slide_id.to_owned(), media.len()));
        if !self.playing {
            for (index, object_id, offset) in reseek_videos {
                self.backend.seek(&object_id, offset);
                if let Some(track) = self.tracks.get_mut(index) {
                    track.pending_since_mono = Some(self.last_mono);
                }
            }
            self.arm_videos_at(clamped_playhead);
            self.update_video_decode_status(clamped_playhead);
        }
    }

    /// Drain finished tracks from the backend and forget their workers,
    /// so a later seek re-arms them instead of seeking a removed worker.
    /// If a paused video ended without ever producing a frame (or reported an
    /// error), mark it failed so we don't re-arm it in an infinite loop.
    fn drain_ended(&mut self) {
        for object in self.backend.take_ended() {
            let backend_err = self.backend.video_error(&object);
            let has_frame = self.backend.video_frame(&object).is_some();
            if let Some(track) = self
                .tracks
                .iter_mut()
                .find(|track| track.object_id == object)
            {
                if track.kind == MediaKind::Video
                    && (!self.playing && !has_frame || backend_err.is_some())
                {
                    track.failed =
                        Some(backend_err.unwrap_or_else(|| "Could not decode video".to_owned()));
                }
                track.started = false;
                track.ended = true;
                track.pending_since_mono = None;
            }
        }
        self.drain_failures();
    }

    fn drain_failures(&mut self) {
        for (object, _failure) in self.backend.take_failures() {
            let backend_err = self.backend.video_error(&object);
            if let Some(track) = self
                .tracks
                .iter_mut()
                .find(|track| track.object_id == object)
            {
                if track.kind == MediaKind::Video {
                    track.failed =
                        Some(backend_err.unwrap_or_else(|| "Could not decode video".to_owned()));
                }
                track.started = false;
                track.ended = true;
                track.pending_since_mono = None;
            }
        }
    }

    /// Check whether any pending video decode has completed, errored, or timed out.
    fn update_video_decode_status(&mut self, playhead_ms: u32) {
        let mut timed_out = Vec::new();
        for track in &mut self.tracks {
            if track.kind != MediaKind::Video || track.ended || track.failed.is_some() {
                continue;
            }
            if !timing_includes(track.start_ms, track.end_ms, playhead_ms) {
                track.pending_since_mono = None;
                continue;
            }
            if let Some(err) = self.backend.video_error(&track.object_id) {
                track.failed = Some(err);
                track.started = false;
                track.pending_since_mono = None;
                continue;
            }
            if let Some(frame) = self.backend.video_frame(&track.object_id) {
                let raw_expected = track_file_offset_ms(track, playhead_ms);
                let expected = clamped_track_offset_ms(track, raw_expected);
                if frame.pts_ms.abs_diff(expected) <= 100 {
                    track.pending_since_mono = None;
                    continue;
                }
            }
            if let Some(since) = track.pending_since_mono
                && self.last_mono.saturating_sub(since) >= self.decode_timeout_ms
            {
                track.failed = Some("Video preview timed out".to_owned());
                track.started = false;
                track.pending_since_mono = None;
                timed_out.push(track.object_id.clone());
            }
        }
        for object_id in timed_out {
            self.backend.pause(&object_id);
        }
    }

    /// Arm each video whose timing includes `playhead_ms` (play then
    /// immediate pause, so the worker exists) and seek it to the frame
    /// at the playhead. Used when a slide is selected or its tracks
    /// change, so the frame appears without a click.
    fn arm_videos_at(&mut self, playhead_ms: u32) {
        if self.playing {
            return;
        }
        for index in 0..self.tracks.len() {
            if let Some(track) = self.tracks.get_mut(index) {
                ensure_media_duration(track);
            }
            let Some(track) = self.tracks.get(index).cloned() else {
                continue;
            };
            if track.kind != MediaKind::Video
                || track.started
                || track.ended
                || track.failed.is_some()
            {
                continue;
            }
            if !timing_includes(track.start_ms, track.end_ms, playhead_ms) {
                continue;
            }
            let raw_offset = track_file_offset_ms(&track, playhead_ms);
            let offset = clamped_track_offset_ms(&track, raw_offset);
            self.play_track(&track);
            self.backend.pause(&track.object_id);
            self.backend.seek(&track.object_id, offset);
            if let Some(track) = self.tracks.get_mut(index) {
                track.started = true;
                track.pending_since_mono.get_or_insert(self.last_mono);
            }
        }
    }

    /// Start (or restart) Play from `playhead_ms`.
    ///
    /// Play from the end restarts at 0. Each track whose window includes
    /// the starting playhead starts at its own offset; later tracks are
    /// scheduled as the playhead reaches them. Returns the playhead the
    /// author now sees.
    pub fn start_play(&mut self, playhead_ms: u32, now_mono: u64, duration_ms: u32) -> u32 {
        let duration_ms = duration_ms.max(100);
        self.duration_ms = duration_ms;
        self.last_mono = now_mono;
        let effective = if playhead_ms >= duration_ms {
            0
        } else {
            playhead_ms
        };
        for track in &mut self.tracks {
            track.ended = false;
            track.cut_skip_state = None;
        }
        self.playing = true;
        self.anchor_playhead = effective;
        self.anchor_mono = now_mono;
        self.seek_pending = false;
        self.seek_guard = None;
        self.start_tracks_in_window(effective);
        effective
    }

    /// Play or resume one track at the author's rate.
    fn play_track(&mut self, track: &TimelineTrack) {
        self.backend.set_object_rate(&track.object_id, track.rate);
        self.backend.play(
            &track.object_id,
            &track.src,
            track.kind,
            Arc::clone(&track.bytes),
        );
    }

    /// Play one clip by itself from the start of its kept part, on its own track
    /// list and ignoring where it sits on the slide timeline.
    pub(crate) fn start_clip(
        &mut self,
        slide_id: &str,
        spec: &TrackSpec,
        bytes: Arc<[u8]>,
        volume: f32,
        now_mono: u64,
    ) {
        self.reset();
        self.slide_id = slide_id.to_owned();
        self.tracks = vec![TimelineTrack {
            object_id: spec.object_id.clone(),
            src: spec.src.clone(),
            kind: spec.kind,
            start_ms: 0,
            end_ms: u32::MAX,
            trim: spec.trim,
            cuts: spec.cuts.clone(),
            rate: spec.rate,
            bytes,
            started: false,
            ended: false,
            media_duration_ms: None,
            pending_since_mono: None,
            failed: None,
            cut_skip_state: None,
        }];
        self.backend.set_object_volume(&spec.object_id, volume);
        self.start_play(0, now_mono, u32::MAX);
    }

    /// Whether every track reached the end of its media.
    pub(crate) fn clip_finished(&self) -> bool {
        self.tracks.iter().all(|track| track.ended)
    }

    /// Whether the backend knows where `object` is, so it really is playing it.
    pub(crate) fn clip_has_position(&self, object: &str) -> bool {
        self.backend.position_ms(object).is_some()
    }

    /// Why the backend says `object` could not be played, when it gives a reason.
    pub(crate) fn clip_error(&self, object: &str) -> Option<String> {
        self.backend.video_error(object)
    }

    /// Whether the backend has no audio output device.
    pub(crate) fn has_no_device(&self) -> bool {
        self.backend.no_device()
    }

    /// Pause Play, keeping every track's last frame.
    pub fn pause_play(&mut self) {
        if !self.playing {
            return;
        }
        self.playing = false;
        self.seek_guard = None;
        for track in &mut self.tracks {
            track.cut_skip_state = None;
            if track.started {
                self.backend.pause(&track.object_id);
            }
        }
    }

    /// Forget everything: stop the backend and drop the track list.
    pub fn reset(&mut self) {
        self.backend.stop_all();
        self.tracks.clear();
        self.slide_id.clear();
        self.playing = false;
        self.seek_pending = false;
        self.seek_guard = None;
        self.anchor_playhead = 0;
        self.anchor_mono = 0;
        self.last_mono = 0;
        self.synced_key = None;
    }

    /// Record a scrub or seek to `playhead_ms`.
    ///
    /// Seeks are coalesced: several calls before [`Self::flush_seeks`]
    /// send only the newest request. Seeking while playing keeps
    /// playing and re-anchors the fallback clock at the new position.
    pub fn seek_to(&mut self, playhead_ms: u32, duration_ms: u32, now_mono: u64) {
        let duration_ms = duration_ms.max(100);
        self.duration_ms = duration_ms;
        self.last_mono = now_mono;
        let playhead_ms = playhead_ms.min(duration_ms);
        self.seek_pending = true;
        if self.playing {
            self.anchor_playhead = playhead_ms;
            self.anchor_mono = now_mono;
            self.seek_guard = Some((playhead_ms, now_mono));
        }
    }

    /// Whether a seek is waiting to be sent to the backend.
    #[must_use]
    pub fn seek_pending(&self) -> bool {
        self.seek_pending
    }

    /// Send the newest pending seek (if any) to the backend.
    ///
    /// Scrubbing while paused arms each video in the window
    /// (play then immediate pause) so the worker exists, and seeks it;
    /// the desktop worker decodes one frame after a paused seek, so the
    /// canvas keeps showing the last frame until the new one arrives,
    /// never a blank flash and never a blocked frame. While playing,
    /// every started track is sought; tracks whose window the seek
    /// left are paused.
    pub fn flush_seeks(&mut self, playhead_ms: u32) {
        if !self.seek_pending {
            return;
        }
        self.seek_pending = false;
        // A worker removed after ending (Play reached the end) must be
        // re-armed by the branches below, not just sought: seeking a
        // removed worker is a no-op and no frame would ever arrive.
        self.drain_ended();
        let playhead_ms = playhead_ms.min(self.duration_ms);
        let playing = self.playing;
        for index in 0..self.tracks.len() {
            if let Some(track) = self.tracks.get_mut(index) {
                track.cut_skip_state = None;
            }
            let in_window = self.tracks.get(index).is_some_and(|track| {
                if playing {
                    playback_includes(track.start_ms, track.end_ms, playhead_ms)
                } else {
                    timing_includes(track.start_ms, track.end_ms, playhead_ms)
                }
            });
            if in_window {
                let _ = self.tracks.get_mut(index).and_then(ensure_media_duration);
                let Some(track) = self.tracks.get(index).cloned() else {
                    continue;
                };
                let (object_id, kind, started) =
                    (track.object_id.clone(), track.kind, track.started);
                let raw_offset = track_file_offset_ms(&track, playhead_ms);
                let eff_end = effective_media_end_ms(&track);
                let offset = clamped_track_offset_ms(&track, raw_offset);
                let past_media_end = eff_end.is_some_and(|end| raw_offset >= end);
                if let Some(track) = self.tracks.get_mut(index) {
                    track.ended = past_media_end;
                }
                if playing {
                    if past_media_end {
                        if started {
                            self.backend.pause(&object_id);
                            // Hold the last kept frame at the end, as a
                            // track ending during Play does in `tick`.
                            self.backend.seek(&object_id, offset);
                            if let Some(track) = self.tracks.get_mut(index) {
                                track.started = false;
                            }
                        } else if kind == MediaKind::Video && track.failed.is_none() {
                            // Seek a newly-reached video to its last frame so it holds on screen.
                            self.play_track(&track);
                            self.backend.pause(&object_id);
                            self.backend.seek(&object_id, offset);
                        }
                    } else if !started {
                        self.play_track(&track);
                        self.backend.seek(&object_id, offset);
                        if let Some(track) = self.tracks.get_mut(index) {
                            track.started = true;
                        }
                    } else {
                        self.backend.seek(&object_id, offset);
                    }
                } else if kind == MediaKind::Video {
                    if track.failed.is_some() {
                        continue;
                    }
                    if !started {
                        self.play_track(&track);
                        self.backend.pause(&object_id);
                        if let Some(track) = self.tracks.get_mut(index) {
                            track.started = true;
                        }
                    }
                    self.backend.seek(&object_id, offset);
                    if let Some(track) = self.tracks.get_mut(index) {
                        track.pending_since_mono.get_or_insert(self.last_mono);
                    }
                }
            } else {
                if let Some(track) = self.tracks.get_mut(index)
                    && playhead_ms < track.start_ms
                {
                    track.ended = false;
                }
                if playing {
                    let Some(track) = self.tracks.get(index).cloned() else {
                        continue;
                    };
                    if track.started {
                        self.backend.pause(&track.object_id);
                        if let Some(track) = self.tracks.get_mut(index) {
                            track.started = false;
                        }
                    }
                }
            }
        }
    }

    /// Right after a seek the media clock still reports the old position: drop
    /// `master` (so the real-time clock drives) until it agrees with the target.
    fn guard_against_stale_clock(&mut self, master: Option<u32>, now_mono: u64) -> Option<u32> {
        if self.seek_pending {
            return None;
        }
        let Some((target, seek_mono)) = self.seek_guard else {
            return master;
        };
        let since = now_mono.saturating_sub(seek_mono);
        let expected = i64::from(target).saturating_add(i64::try_from(since).unwrap_or(i64::MAX));
        let agrees =
            master.is_some_and(|m| (i64::from(m) - expected).abs() <= SEEK_GUARD_TOLERANCE_MS);
        if agrees || since > SEEK_GUARD_TIMEOUT_MS {
            self.seek_guard = None;
            return master;
        }
        None
    }

    /// Skip removed parts while playing: a track reporting a position
    /// inside one is seeked to its end. A decoder still reporting the
    /// old position is re-seeked only once it has advanced 250 ms past
    /// where the last skip was sent, so one seek is not repeated every
    /// tick but a lost seek cannot play the removed part for long.
    fn skip_removed_parts(&mut self) {
        let mut skips: Vec<(String, u64)> = Vec::new();
        for track in &mut self.tracks {
            if !track.started {
                continue;
            }
            let _ = ensure_media_duration(track);
            let Some(position) = self.backend.position_ms(&track.object_id) else {
                continue;
            };
            let map = track_clip_map(track);
            if map.effective_end_ms().is_some_and(|end| position >= end) {
                track.cut_skip_state = None;
                continue;
            }
            match map.removed_at(position) {
                Some(cut) => {
                    let resend = match track.cut_skip_state {
                        Some((start_ms, sent_at)) if start_ms == cut.start_ms => {
                            position.saturating_sub(sent_at) >= 250
                        }
                        _ => true,
                    };
                    if resend {
                        track.cut_skip_state = Some((cut.start_ms, position));
                        skips.push((track.object_id.clone(), cut.end_ms));
                    }
                }
                None => track.cut_skip_state = None,
            }
        }
        for (object_id, file_ms) in skips {
            self.backend.seek(&object_id, file_ms);
        }
    }

    /// Advance Play to `now_mono` and return the new playhead.
    ///
    /// The playhead follows the audio clock when a sound track reports
    /// a position (a video with sound or an audio object), else real
    /// time from the anchor. Stops at the end of the timeline and stays
    /// there; the next Play restarts at 0.
    pub fn tick(&mut self, playhead_ms: u32, now_mono: u64, duration_ms: u32) -> u32 {
        let duration_ms = duration_ms.max(100);
        self.duration_ms = duration_ms;
        self.last_mono = now_mono;
        if !self.playing {
            return playhead_ms.min(duration_ms);
        }
        for object in self.backend.take_ended() {
            if let Some(track) = self
                .tracks
                .iter_mut()
                .find(|track| track.object_id == object)
            {
                track.started = false;
                track.ended = true;
                track.pending_since_mono = None;
            }
        }
        self.drain_failures();
        self.skip_removed_parts();
        let mut master: Option<u32> = None;
        // Audio objects first: they are pure sound clocks.
        for track in self.tracks.iter() {
            if track.kind == MediaKind::Audio
                && track.started
                && let Some(position) = self.backend.position_ms(&track.object_id)
            {
                let rel = track_clip_map(track)
                    .file_to_clip_snapped_ms(position)
                    .unwrap_or(0);
                master = Some(
                    track
                        .start_ms
                        .saturating_add(clamp_playhead(rel, u32::MAX))
                        .min(duration_ms),
                );
                break;
            }
        }
        // Then videos: with sound their position is the audio clock,
        // without sound it is the worker's own clock (real time).
        if master.is_none() {
            for track in self.tracks.iter() {
                if track.kind == MediaKind::Video
                    && track.started
                    && let Some(position) = self.backend.position_ms(&track.object_id)
                {
                    let rel = track_clip_map(track)
                        .file_to_clip_snapped_ms(position)
                        .unwrap_or(0);
                    master = Some(
                        track
                            .start_ms
                            .saturating_add(clamp_playhead(rel, u32::MAX))
                            .min(duration_ms),
                    );
                    break;
                }
            }
        }
        let master = self.guard_against_stale_clock(master, now_mono);
        let mut new_playhead = if let Some(master) = master {
            master
        } else {
            let elapsed = now_mono.saturating_sub(self.anchor_mono);
            playhead_ms.saturating_add(clamp_playhead(elapsed, u32::MAX))
        }
        .min(duration_ms);
        // Schedule tracks whose window the playhead just entered and
        // pause tracks whose window it left. Never re-start a track that
        // already reached its natural end.
        for index in 0..self.tracks.len() {
            let _ = self.tracks.get_mut(index).and_then(ensure_media_duration);
            let Some(track) = self.tracks.get(index).cloned() else {
                continue;
            };
            let in_window = playback_includes(track.start_ms, track.end_ms, new_playhead);
            if in_window && !track.started && !track.ended {
                let offset = track_file_offset_ms(&track, new_playhead);
                let eff_end = effective_media_end_ms(&track);
                if eff_end.is_some_and(|end| offset >= end) {
                    if let Some(track) = self.tracks.get_mut(index) {
                        track.ended = true;
                    }
                    continue;
                }
                self.play_track(&track);
                self.backend.seek(&track.object_id, offset);
                if let Some(track) = self.tracks.get_mut(index) {
                    track.started = true;
                }
            }
        }
        for index in 0..self.tracks.len() {
            let Some(track) = self.tracks.get(index) else {
                continue;
            };
            if !track.started || new_playhead >= duration_ms {
                continue;
            }
            let in_window = playback_includes(track.start_ms, track.end_ms, new_playhead);
            let eff_end = effective_media_end_ms(track);
            let past_media_end =
                eff_end.is_some_and(|end| track_file_offset_ms(track, new_playhead) >= end);
            if !in_window || past_media_end {
                let reached_end = new_playhead >= track.end_ms || past_media_end;
                let object_id = track.object_id.clone();
                let snap_to_held = if past_media_end && track.kind == MediaKind::Video {
                    held_end_file_ms(&track_clip_map(track), track.media_duration_ms).filter(
                        |&held| {
                            self.backend
                                .position_ms(&object_id)
                                .is_some_and(|pos| pos > held)
                        },
                    )
                } else {
                    None
                };
                self.backend.pause(&object_id);
                if let Some(held) = snap_to_held {
                    // Hold the last kept frame, not the first removed one
                    // at the half-open end (the end itself at the real
                    // end of the file, see `held_end_file_ms`).
                    self.backend.seek(&object_id, held);
                }
                if let Some(track) = self.tracks.get_mut(index) {
                    track.started = false;
                    track.cut_skip_state = None;
                    if reached_end {
                        track.ended = true;
                    }
                }
            }
        }
        self.anchor_playhead = new_playhead;
        self.anchor_mono = now_mono;
        if new_playhead >= duration_ms {
            self.playing = false;
            new_playhead = duration_ms;
            for track in &self.tracks {
                if track.started {
                    self.backend.pause(&track.object_id);
                }
            }
        }
        new_playhead
    }

    /// The frame the canvas should draw for `object` at `playhead_ms`.
    ///
    /// `None` outside the track's timing (the poster), and `None` until
    /// the backend has produced a frame. While a seek is in flight the
    /// backend's newest frame keeps showing: never a blank flash.
    #[must_use]
    pub fn video_frame_for(&self, object: &str, playhead_ms: u32) -> Option<Arc<VideoFrame>> {
        let track = self.tracks.iter().find(|track| track.object_id == object)?;
        if track.kind != MediaKind::Video {
            return None;
        }
        if !timing_includes(track.start_ms, track.end_ms, playhead_ms) {
            return None;
        }
        self.backend.video_frame(object)
    }

    /// How long `object` plays once trimmed and cut, when its file has been read.
    #[must_use]
    pub fn clip_length_for(&self, object: &str) -> Option<u64> {
        let track = self.tracks.iter().find(|track| track.object_id == object)?;
        track.media_duration_ms?;
        track_clip_map(track).clip_length_ms()
    }

    /// Whether the canvas has a frame in flight for `playhead_ms`:
    /// any video in the window whose frame has not arrived yet, or whose
    /// newest frame is not the one at the playhead (a seek is still in
    /// flight and the old frame is on screen). Keeping repaint true
    /// until the requested frame lands is what lets the canvas pick it
    /// up without a click.
    #[must_use]
    pub fn has_pending_frame(&self, playhead_ms: u32) -> bool {
        self.tracks.iter().any(|track| {
            if track.kind != MediaKind::Video
                || track.ended
                || track.failed.is_some()
                || !timing_includes(track.start_ms, track.end_ms, playhead_ms)
            {
                return false;
            }
            match self.backend.video_frame(&track.object_id) {
                None => true,
                Some(frame) => {
                    let raw_expected = track_file_offset_ms(track, playhead_ms);
                    let expected = clamped_track_offset_ms(track, raw_expected);
                    // One frame of tolerance (the decoder returns the
                    // frame at or just after the seek).
                    frame.pts_ms.abs_diff(expected) > 100
                }
            }
        })
    }

    /// Whether the UI should request a repaint: playback runs, a seek
    /// is pending, or a frame has not arrived yet.
    #[must_use]
    pub fn needs_repaint(&self, playhead_ms: u32) -> bool {
        self.playing || self.seek_pending || self.has_pending_frame(playhead_ms)
    }

    fn start_tracks_in_window(&mut self, playhead_ms: u32) {
        for index in 0..self.tracks.len() {
            if let Some(track) = self.tracks.get_mut(index) {
                track.cut_skip_state = None;
                let _ = ensure_media_duration(track);
            }
            let Some(track) = self.tracks.get(index).cloned() else {
                continue;
            };
            if !playback_includes(track.start_ms, track.end_ms, playhead_ms) {
                if let Some(track) = self.tracks.get_mut(index) {
                    track.started = false;
                }
                continue;
            }
            let offset = track_file_offset_ms(&track, playhead_ms);
            let eff_end = effective_media_end_ms(&track);
            if eff_end.is_some_and(|end| offset >= end) {
                if let Some(track) = self.tracks.get_mut(index) {
                    track.ended = true;
                    track.started = false;
                }
                continue;
            }
            self.play_track(&track);
            self.backend.seek(&track.object_id, offset);
            if let Some(track) = self.tracks.get_mut(index) {
                track.started = true;
            }
        }
    }

    /// All backend calls in order (tests).
    #[cfg(test)]
    #[must_use]
    pub fn backend_calls_for_test(&self) -> Vec<String> {
        self.backend.calls_for_test()
    }

    /// Simulate real time passing for a fake backend (tests).
    #[cfg(test)]
    pub fn advance_clock_for_test(&mut self, delta_ms: u64) {
        self.backend.advance_clock(delta_ms);
    }

    /// Make the fake backend's seeks lag behind (tests).
    #[cfg(test)]
    pub fn set_seek_lag_for_test(&mut self, lag: bool) {
        self.backend.set_seek_lag_for_test(lag);
    }

    /// Force a fake track's reported position (tests).
    #[cfg(test)]
    pub fn set_position_for_test(&mut self, object: &str, ms: u64) {
        self.backend.set_position_for_test(object, ms);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    /// Fake frame source: positions only move when the test moves them,
    /// and a seek publishes its frame immediately (like the worker
    /// thread would, but synchronously for determinism).
    #[derive(Debug, Default)]
    pub(crate) struct FakeTimelineMedia {
        pub calls: Vec<String>,
        playing: HashSet<String>,
        positions: HashMap<String, u64>,
        frames: HashMap<String, u64>,
        ended: Vec<String>,
        failures: Vec<(String, MediaFailure)>,
        lag: bool,
    }

    impl FakeTimelineMedia {
        pub(crate) fn new() -> Self {
            Self::default()
        }
    }

    impl TimelineMedia for FakeTimelineMedia {
        fn play(&mut self, object: &str, src: &str, _kind: MediaKind, _bytes: Arc<[u8]>) {
            let key = format!("play:{object}:{src}");
            if !self.playing.insert(object.to_owned()) {
                self.calls.push(format!("resume:{object}:{src}"));
            } else {
                self.calls.push(key);
            }
        }

        fn pause(&mut self, object: &str) {
            self.playing.remove(object);
            self.calls.push(format!("pause:{object}"));
        }

        fn seek(&mut self, object: &str, ms: u64) {
            self.calls.push(format!("seek:{object}:{ms}"));
            if !self.lag {
                self.positions.insert(object.to_owned(), ms);
            }
            self.frames.insert(object.to_owned(), ms);
        }

        fn position_ms(&self, object: &str) -> Option<u64> {
            if self.playing.contains(object) {
                self.positions.get(object).copied().or(Some(0))
            } else {
                None
            }
        }

        fn video_frame(&self, object: &str) -> Option<Arc<VideoFrame>> {
            self.frames.get(object).map(|pts| {
                Arc::new(VideoFrame {
                    pts_ms: *pts,
                    width: 16,
                    height: 16,
                    rgba: vec![0; 16 * 16 * 4],
                })
            })
        }

        fn set_object_volume(&mut self, object: &str, volume: f32) {
            self.calls.push(format!("volume:{object}:{volume}"));
        }

        fn take_ended(&mut self) -> Vec<String> {
            std::mem::take(&mut self.ended)
        }

        fn take_failures(&mut self) -> Vec<(String, MediaFailure)> {
            std::mem::take(&mut self.failures)
        }

        fn stop_all(&mut self) {
            self.playing.clear();
            self.positions.clear();
            self.calls.push("stop_all".to_owned());
        }

        fn set_object_rate(&mut self, object: &str, rate: f32) {
            if (rate - 1.0).abs() > f32::EPSILON {
                self.calls.push(format!("rate:{object}:{rate}"));
            }
        }

        fn calls_for_test(&self) -> Vec<String> {
            self.calls.clone()
        }

        fn set_seek_lag_for_test(&mut self, lag: bool) {
            self.lag = lag;
        }

        fn set_position_for_test(&mut self, object: &str, ms: u64) {
            self.positions.insert(object.to_owned(), ms);
        }

        fn advance_clock(&mut self, delta_ms: u64) {
            for object in self.playing.clone() {
                let entry = self.positions.entry(object).or_insert(0);
                *entry = entry.saturating_add(delta_ms);
            }
        }
    }

    fn two_slide_course() -> Course {
        let json = serde_json::json!({
            "schema_version": 1,
            "id": "timeline-media",
            "title": "Timeline media",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene 1",
                "slides": [
                    {
                        "id": "s1",
                        "title": "One",
                        "duration_ms": 10000,
                        "objects": [
                            {
                                "id": "vid",
                                "kind": { "type": "video", "src": "intro.mp4", "autoplay": false },
                                "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                                "timing": { "start_ms": 1000, "end_ms": 6000 }
                            },
                            {
                                "id": "aud",
                                "kind": { "type": "audio", "src": "note.wav", "autoplay": false },
                                "frame": { "x": 0, "y": 400, "w": 48, "h": 48 },
                                "timing": { "start_ms": 2000, "end_ms": 8000 }
                            }
                        ]
                    },
                    {
                        "id": "s2",
                        "title": "Two",
                        "duration_ms": 5000,
                        "objects": [
                            {
                                "id": "vid2",
                                "kind": { "type": "video", "src": "intro.mp4", "autoplay": false },
                                "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                                "timing": { "start_ms": 0, "end_ms": 5000 }
                            }
                        ]
                    }
                ]
            }]
        });
        Course::from_json(&json.to_string()).expect("valid timeline course")
    }

    fn media() -> Vec<(String, Arc<[u8]>)> {
        vec![
            (
                "intro.mp4".to_owned(),
                Arc::from(vec![7u8; 32].into_boxed_slice()),
            ),
            (
                "note.wav".to_owned(),
                Arc::from(vec![9u8; 32].into_boxed_slice()),
            ),
        ]
    }

    fn fake_playback() -> TimelinePlayback {
        TimelinePlayback::with_backend(Box::new(FakeTimelineMedia::new()) as Box<dyn TimelineMedia>)
    }

    #[test]
    fn scrub_shows_the_requested_frame_and_coalesces() {
        let course = two_slide_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        assert_eq!(playback.tracks().len(), 2, "video and audio tracks");
        // Rapid scrubs: only the newest seek is sent.
        playback.seek_to(2500, 10000, 0);
        playback.seek_to(3000, 10000, 0);
        playback.seek_to(3500, 10000, 0);
        assert!(playback.seek_pending());
        playback.flush_seeks(3500);
        let frame = playback
            .video_frame_for("vid", 3500)
            .expect("frame for scrubbed playhead");
        assert_eq!(frame.pts_ms, 2500, "3500 - start 1000");
        let vid_calls: Vec<String> = playback
            .backend_calls_for_test()
            .into_iter()
            .filter(|call| call.contains(":vid"))
            .collect();
        assert_eq!(
            vid_calls,
            vec![
                "play:vid:intro.mp4".to_owned(),
                "pause:vid".to_owned(),
                "seek:vid:2500".to_owned()
            ],
            "only the newest seek is sent"
        );
        assert!(!playback.seek_pending());
        assert!(!playback.has_pending_frame(3500), "frame arrived");
    }

    fn cut_course() -> Course {
        let json = serde_json::json!({
            "schema_version": 1,
            "id": "timeline-cut-media",
            "title": "Timeline cut media",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "objects": [{
                        "id": "vid",
                        "kind": {
                            "type": "video",
                            "src": "intro.mp4",
                            "autoplay": false,
                            "trim": { "start_ms": 2000 },
                            "cuts": [{ "start_ms": 5000, "end_ms": 7000 }]
                        },
                        "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                        "timing": { "start_ms": 1000, "end_ms": 9000 }
                    }]
                }]
            }]
        });
        Course::from_json(&json.to_string()).expect("valid cut course")
    }

    #[test]
    fn m109_s4_scrub_shows_the_frame_the_clip_map_gives() {
        let course = cut_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        assert_eq!(playback.tracks().len(), 1);
        assert_eq!(playback.tracks()[0].cuts.len(), 1);
        // Playhead 3000 is clip 2000 (track starts at slide 1000), which is
        // file 4000: trim start 2000 plus 2000 ms of kept clip.
        playback.seek_to(3000, 10000, 0);
        playback.flush_seeks(3000);
        let frame = playback
            .video_frame_for("vid", 3000)
            .expect("frame for scrubbed playhead");
        assert_eq!(frame.pts_ms, 4000, "clip time converted through the map");
        assert!(!playback.has_pending_frame(3000), "frame arrived");
        // Playhead 4000 is clip 3000, exactly the join: the frame is the
        // first kept frame after the removed part (file 7000), never a
        // frame inside it.
        playback.seek_to(4000, 10000, 0);
        playback.flush_seeks(4000);
        let frame = playback
            .video_frame_for("vid", 4000)
            .expect("frame at the join");
        assert_eq!(frame.pts_ms, 7000, "the join shows the next kept frame");
        assert!(!playback.has_pending_frame(4000), "join frame arrived");
        let vid_calls: Vec<String> = playback
            .backend_calls_for_test()
            .into_iter()
            .filter(|call| call.contains(":vid"))
            .collect();
        assert!(
            vid_calls.contains(&"seek:vid:7000".to_owned()),
            "scrub seeked past the removed part: {vid_calls:?}"
        );
        assert!(
            !vid_calls
                .iter()
                .any(|call| call.contains("seek:vid:5000") || call.contains("seek:vid:6000")),
            "no seek lands inside the removed part: {vid_calls:?}"
        );
    }

    #[test]
    fn m109_s4_playing_seeks_over_the_removed_part_and_the_playhead_follows() {
        let course = cut_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 1000);
        // Play from the track start: clip 0 is file 2000 (the trim start).
        let at = playback.start_play(1000, 0, 10000);
        assert_eq!(at, 1000);
        // Let the backend run 3500 ms: it reports file 5500, inside the
        // removed part 5000..7000. The timeline must seek it to 7000 and
        // the playhead follows in clip time (track start + 3000 kept ms).
        playback.advance_clock_for_test(3500);
        let at = playback.tick(at, 3500, 10000);
        assert_eq!(at, 4000, "playhead at the join in slide time");
        let vid_calls = playback.backend_calls_for_test();
        assert!(
            vid_calls.contains(&"seek:vid:7000".to_owned()),
            "playing seeked over the removed part: {vid_calls:?}"
        );
        // The held frame is the first kept frame after the cut.
        let frame = playback
            .video_frame_for("vid", at)
            .expect("frame after the skip");
        assert_eq!(frame.pts_ms, 7000);
    }

    #[test]
    fn selecting_the_slide_arms_the_video_at_the_playhead() {
        // No scrub, no click: syncing the slide at a playhead inside the
        // video's timing arms the worker and requests the frame.
        let course = two_slide_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 2500);
        let frame = playback
            .video_frame_for("vid", 2500)
            .expect("frame appears with no scrub after selecting the slide");
        assert_eq!(frame.pts_ms, 1500, "2500 - start 1000");
        assert!(!playback.has_pending_frame(2500), "frame already arrived");
        // A playhead whose frame has not arrived (no seek sent for it)
        // stays pending, so the canvas keeps repainting.
        assert!(
            playback.has_pending_frame(4000),
            "stale frame means a frame is still in flight"
        );
        assert!(playback.needs_repaint(4000));
    }

    #[test]
    fn timing_includes_the_exact_end() {
        assert!(timing_includes(1000, 6000, 6000), "exact end is included");
        assert!(!timing_includes(1000, 6000, 6001), "past the end is not");
        assert!(timing_includes(1000, 6000, 1000), "start is included");
        assert!(!timing_includes(1000, 6000, 999), "before start is not");
        let course = two_slide_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        playback.seek_to(6000, 10000, 0);
        playback.flush_seeks(6000);
        let frame = playback
            .video_frame_for("vid", 6000)
            .expect("frame at the exact end of the timing");
        assert_eq!(frame.pts_ms, 5000, "6000 - start 1000");
    }

    #[test]
    fn poster_outside_timing_and_kept_frame_while_pending() {
        let course = two_slide_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        playback.seek_to(2500, 10000, 0);
        playback.flush_seeks(2500);
        assert_eq!(
            playback.video_frame_for("vid", 2500).map(|f| f.pts_ms),
            Some(1500)
        );
        // Outside the timing (video runs 1000..6000) the poster shows.
        assert!(
            playback.video_frame_for("vid", 7000).is_none(),
            "poster outside timing"
        );
        assert!(
            playback.video_frame_for("vid", 500).is_none(),
            "poster before timing"
        );
    }

    #[test]
    fn play_advances_and_stops_at_the_end() {
        let course = two_slide_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        let started = playback.start_play(0, 0, 10000);
        assert_eq!(started, 0);
        assert!(playback.is_playing());
        // Real-time clock: the fake's positions advance with the mono
        // clock, as the real backend's would.
        playback.advance_clock_for_test(1000);
        let next = playback.tick(0, 1000, 10000);
        assert_eq!(next, 1000, "real time drives the playhead");
        assert!(playback.is_playing());
        playback.advance_clock_for_test(9000);
        let end = playback.tick(next, 10000, 10000);
        assert_eq!(end, 10000, "stops at the end");
        assert!(!playback.is_playing(), "stays there");
        let stays = playback.tick(10000, 12000, 10000);
        assert_eq!(stays, 10000, "tick while stopped changes nothing");
    }

    #[test]
    fn play_from_the_end_restarts_at_zero() {
        let course = two_slide_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        let _ = playback.start_play(10000, 5000, 10000);
        assert!(playback.is_playing());
        assert_eq!(playback.tracks().len(), 2);
        let stopped = playback.tick(0, 5000, 10000);
        assert_eq!(stopped, 0, "restarted playhead");
        assert!(playback.is_playing());
    }

    #[test]
    fn seek_during_play_keeps_playing() {
        let course = two_slide_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        let _ = playback.start_play(0, 0, 10000);
        playback.advance_clock_for_test(2000);
        let at = playback.tick(0, 2000, 10000);
        assert_eq!(at, 2000);
        playback.seek_to(5000, 10000, 2000);
        assert!(playback.is_playing(), "seek keeps playing");
        playback.flush_seeks(5000);
        assert!(playback.is_playing(), "flush keeps playing");
        assert_eq!(
            playback.video_frame_for("vid", 5000).map(|f| f.pts_ms),
            Some(4000),
            "5000 - start 1000"
        );
        playback.advance_clock_for_test(1000);
        let next = playback.tick(5000, 3000, 10000);
        assert_eq!(next, 6000, "playhead continues from the seek");
    }

    #[test]
    fn seek_during_play_survives_tick_before_flush() {
        let course = two_slide_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        // Audio starts at 2000 on the timeline: playhead 5000 is file position 3000.
        let _ = playback.start_play(5000, 0, 10000);
        assert_eq!(playback.tick(5000, 0, 10000), 5000, "audio clock drives");
        // The author clicks the ruler at 3000; the tick runs before the flush.
        playback.seek_to(3000, 10000, 100);
        let at = playback.tick(3000, 100, 10000);
        assert!((3000..=3100).contains(&at), "tick before flush: {at}");
        // The backend lags: it still reports the old position after the flush.
        playback.set_seek_lag_for_test(true);
        playback.flush_seeks(3000);
        let at = playback.tick(at, 200, 10000);
        assert!((3000..=3200).contains(&at), "lagging backend ignored: {at}");
        // Once the audio clock reports about the new position it drives again.
        playback.set_position_for_test("aud", 1250);
        let at = playback.tick(at, 250, 10000);
        assert_eq!(at, 3250, "follows the caught up clock");
    }

    #[test]
    fn audio_start_offset_when_playing_from_the_middle() {
        let course = two_slide_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        let started = playback.start_play(3500, 0, 10000);
        assert_eq!(started, 3500);
        let aud_calls: Vec<String> = playback
            .backend_calls_for_test()
            .into_iter()
            .filter(|call| call.contains(":aud"))
            .collect();
        assert_eq!(
            aud_calls,
            vec!["play:aud:note.wav".to_owned(), "seek:aud:1500".to_owned()],
            "audio starts at 3500 - start 2000 = 1500"
        );
        // The audio clock then drives the playhead: position 1500 -> 3500.
        let next = playback.tick(3500, 1000, 10000);
        assert_eq!(next, 3500, "fake audio clock holds the playhead");
    }

    #[test]
    fn slide_change_stops_playback() {
        let course = two_slide_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        let _ = playback.start_play(0, 0, 10000);
        assert!(playback.is_playing());
        playback.sync_slide(&course, "s2", 5000, &media(), 0);
        assert!(!playback.is_playing(), "slide change stops playback");
        assert_eq!(playback.slide_id(), "s2");
        assert_eq!(playback.tracks().len(), 1, "only the new slide's tracks");
        assert!(
            playback
                .backend_calls_for_test()
                .contains(&"stop_all".to_owned())
        );
    }

    #[test]
    fn document_edit_on_the_slide_stops_playback() {
        let course = two_slide_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        let _ = playback.start_play(0, 0, 10000);
        assert!(playback.is_playing());
        // An edit that moves the video: same slide, changed timing.
        let mut edited = course.clone();
        if let Some(slide) = edited.slide_mut("s1") {
            for object in &mut slide.objects {
                if object.id == "vid" {
                    object.timing.start_ms = 1500;
                }
            }
        }
        playback.sync_slide(&edited, "s1", 10000, &media(), 0);
        assert!(!playback.is_playing(), "document edit stops playback");
        let track = playback
            .tracks()
            .iter()
            .find(|track| track.object_id == "vid")
            .expect("video track after edit");
        assert_eq!(track.start_ms, 1500, "new timing is in place");
    }

    /// One-slide course whose video spans the whole 3 s showcase clip.
    fn showcase_course() -> Course {
        let json = serde_json::json!({
            "schema_version": 1,
            "id": "timeline-real",
            "title": "Timeline real decoder",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 3000,
                    "objects": [{
                        "id": "vid",
                        "kind": { "type": "video", "src": "intro.mp4", "autoplay": false },
                        "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                        "timing": { "start_ms": 0, "end_ms": 3000 }
                    }]
                }]
            }]
        });
        Course::from_json(&json.to_string()).expect("valid showcase course")
    }

    /// Poll `playback` until a frame near `want_ms` arrives or `timeout`
    /// passes. Returns the frame, or `None` on timeout (the caller
    /// decides whether a missing audio device explains it).
    fn poll_frame_near(
        playback: &TimelinePlayback,
        want_ms: u64,
        timeout: std::time::Duration,
    ) -> Option<std::sync::Arc<VideoFrame>> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if let Some(frame) = playback.video_frame_for("vid", want_ms as u32) {
                let diff = frame.pts_ms.abs_diff(want_ms);
                if diff <= 100 {
                    return Some(frame);
                }
            }
            if std::time::Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    /// Real decoder, real file: scrubbing must deliver frames whose
    /// presentation time matches the request, and different positions
    /// must give different pixels (the clip has a burnt-in timecode).
    #[test]
    fn real_decoder_scrubs_to_the_requested_frames() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/showcase/media/intro.mp4");
        let bytes = std::fs::read(&path).expect("showcase intro.mp4 reads");
        assert!(!bytes.is_empty(), "showcase clip is not empty");
        let course = showcase_course();
        let media = vec![("intro.mp4".to_owned(), Arc::from(bytes.into_boxed_slice()))];
        let backend: Box<dyn TimelineMedia> =
            Box::new(coursecraft_playback::create_default_backend());
        let mut playback = TimelinePlayback::with_backend(backend);
        playback.sync_slide(&course, "s1", 3000, &media, 0);
        assert_eq!(playback.tracks().len(), 1, "one video track");

        // No scrub at all: selecting the slide arms the video at the
        // playhead (0) and a frame must appear on its own. Opening the
        // file and the first seek happen on the worker thread, so allow a
        // generous poll for slow (debug) builds.
        let Some(_) = poll_frame_near(&playback, 0, std::time::Duration::from_secs(180)) else {
            assert!(
                playback.backend.no_device(),
                "no frame near 0 ms without a scrub and the backend did not report no device"
            );
            return;
        };

        playback.seek_to(500, 3000, 0);
        playback.flush_seeks(500);
        let Some(first) = poll_frame_near(&playback, 500, std::time::Duration::from_secs(20))
        else {
            assert!(
                playback.backend.no_device(),
                "no frame near 500 ms and the backend did not report no device"
            );
            return;
        };
        assert!(
            first.pts_ms.abs_diff(500) <= 100,
            "first frame pts {} is near 500 ms",
            first.pts_ms
        );
        assert!(!first.rgba.is_empty(), "first frame has pixels");

        playback.seek_to(2000, 3000, 0);
        playback.flush_seeks(2000);
        let Some(second) = poll_frame_near(&playback, 2000, std::time::Duration::from_secs(20))
        else {
            assert!(
                playback.backend.no_device(),
                "no frame near 2000 ms and the backend did not report no device"
            );
            return;
        };
        assert!(
            second.pts_ms.abs_diff(2000) <= 100,
            "second frame pts {} is near 2000 ms",
            second.pts_ms
        );
        assert_ne!(
            first.rgba, second.rgba,
            "different positions give different pixels"
        );

        // Scrubbing to the exact end of the timeline shows the last frame
        // (not the poster, not nothing).
        playback.seek_to(3000, 3000, 0);
        playback.flush_seeks(3000);
        let Some(last) = poll_frame_near(&playback, 3000, std::time::Duration::from_secs(30))
        else {
            assert!(
                playback.backend.no_device(),
                "no frame near the end and the backend did not report no device"
            );
            return;
        };
        assert!(
            last.pts_ms >= 2800,
            "last frame pts {} is near the end",
            last.pts_ms
        );

        // Play to the end, then scrub: a worker that reported `ended`
        // must still produce a frame for a later scrub.
        let started = playback.start_play(0, 0, 3000);
        assert_eq!(started, 0);
        let mut playhead = 0u32;
        let mut mono = 0u64;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
        while playback.is_playing() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
            mono = mono.saturating_add(50);
            playhead = playback.tick(playhead, mono, 3000);
        }
        assert!(
            !playback.is_playing(),
            "playback stopped at the end (playhead={playhead})"
        );
        assert_eq!(playhead, 3000, "playhead reached the end");

        playback.seek_to(500, 3000, mono);
        playback.flush_seeks(500);
        let Some(after_end) = poll_frame_near(&playback, 500, std::time::Duration::from_secs(30))
        else {
            assert!(
                playback.backend.no_device(),
                "no frame near 500 ms after playing to the end"
            );
            return;
        };
        assert!(
            after_end.pts_ms.abs_diff(500) <= 100,
            "frame after playing to the end has pts {} near 500 ms",
            after_end.pts_ms
        );
        playback.reset();
    }

    #[test]
    fn audio_bar_cropped_to_5s_stops_at_bar_end_and_ignores_play_after_end() {
        let json = serde_json::json!({
            "schema_version": 1,
            "id": "cropped-audio",
            "title": "Cropped audio",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "objects": [{
                        "id": "aud",
                        "kind": { "type": "audio", "src": "note.wav", "autoplay": false },
                        "frame": { "x": 0, "y": 400, "w": 48, "h": 48 },
                        "timing": { "start_ms": 0, "end_ms": 5000 }
                    }]
                }]
            }]
        });
        let course = Course::from_json(&json.to_string()).expect("valid course");
        let mut playback = TimelinePlayback::with_backend(Box::new(FakeTimelineMedia::new()));
        playback.sync_slide(&course, "s1", 10000, &media(), 0);

        let started = playback.start_play(0, 0, 10000);
        assert_eq!(started, 0);
        assert!(
            playback
                .backend_calls_for_test()
                .contains(&"play:aud:note.wav".to_owned())
        );

        playback.advance_clock_for_test(5000);
        let playhead = playback.tick(0, 5000, 10000);
        assert_eq!(playhead, 5000);
        assert!(
            playback
                .backend_calls_for_test()
                .contains(&"pause:aud".to_owned()),
            "audio must pause when playhead reaches bar end: {:?}",
            playback.backend_calls_for_test()
        );
        assert!(!playback.tracks()[0].started);

        // Continue past bar end to slide end: audio must not restart.
        let play_count_before = playback
            .backend_calls_for_test()
            .iter()
            .filter(|c| c.starts_with("play:aud"))
            .count();
        let playhead = playback.tick(5000, 10000, 10000);
        assert_eq!(playhead, 10000);
        let play_count_after = playback
            .backend_calls_for_test()
            .iter()
            .filter(|c| c.starts_with("play:aud"))
            .count();
        assert_eq!(play_count_before, play_count_after);

        // Starting Play at or after bar end emits no play:aud.
        let mut playback2 = TimelinePlayback::with_backend(Box::new(FakeTimelineMedia::new()));
        playback2.sync_slide(&course, "s1", 10000, &media(), 5000);
        let _ = playback2.start_play(5000, 0, 10000);
        let _ = playback2.start_play(6000, 100, 10000);
        assert!(
            !playback2
                .backend_calls_for_test()
                .iter()
                .any(|c| c.starts_with("play:aud")),
            "must not play at/after bar end: {:?}",
            playback2.backend_calls_for_test()
        );
    }

    #[test]
    fn trimmed_audio_mid_bar_play_seeks_from_trim_start() {
        let json = serde_json::json!({
            "schema_version": 1,
            "id": "trimmed-audio",
            "title": "Trimmed audio",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "objects": [{
                        "id": "aud",
                        "kind": {
                            "type": "audio",
                            "src": "note.wav",
                            "autoplay": false,
                            "trim": { "start_ms": 2000 }
                        },
                        "frame": { "x": 0, "y": 400, "w": 48, "h": 48 },
                        "timing": { "start_ms": 1000, "end_ms": 6000 }
                    }]
                }]
            }]
        });
        let course = Course::from_json(&json.to_string()).expect("valid course");
        let mut playback = TimelinePlayback::with_backend(Box::new(FakeTimelineMedia::new()));
        playback.sync_slide(&course, "s1", 10000, &media(), 3500);

        let started = playback.start_play(3500, 0, 10000);
        assert_eq!(started, 3500);
        let calls = playback.backend_calls_for_test();
        assert!(calls.contains(&"play:aud:note.wav".to_owned()), "{calls:?}");
        assert!(calls.contains(&"seek:aud:4500".to_owned()), "{calls:?}");

        // Advancing audio file clock by 500 ms (to 5000 ms) maps back to playhead 4000 ms.
        playback.advance_clock_for_test(500);
        let playhead = playback.tick(3500, 500, 10000);
        assert_eq!(playhead, 4000);
    }

    #[test]
    fn seeking_while_playing_past_video_trim_end_clamps_last_frame_seek() {
        let json = serde_json::json!({
            "schema_version": 1,
            "id": "trimmed-video",
            "title": "Trimmed video",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "objects": [{
                        "id": "vid",
                        "kind": {
                            "type": "video",
                            "src": "clip.mp4",
                            "autoplay": false,
                            "trim": { "start_ms": 1000, "end_ms": 4000 }
                        },
                        "frame": { "x": 0, "y": 0, "w": 320, "h": 180 },
                        "timing": { "start_ms": 2000, "end_ms": 8000 }
                    }]
                }]
            }]
        });
        let course = Course::from_json(&json.to_string()).expect("valid course");
        let mut playback = TimelinePlayback::with_backend(Box::new(FakeTimelineMedia::new()));
        playback.sync_slide(&course, "s1", 10000, &media(), 0);

        let _ = playback.start_play(0, 0, 10000);
        // Seek while playing into the bar at 6500 ms (file offset 1000 + 4500 = 5500 > trim.end_ms 4000).
        playback.seek_to(6500, 10000, 100);
        playback.flush_seeks(6500);
        let calls = playback.backend_calls_for_test();
        assert!(
            calls.contains(&"seek:vid:3999".to_owned()),
            "must hold the last kept trimmed frame at 3999 ms (the half-open end 4000 is the first removed frame), not seek to trim.end_ms: {calls:?}"
        );
        assert!(
            !calls.contains(&"seek:vid:4000".to_owned()),
            "must not seek to the trim end itself: {calls:?}"
        );
        assert!(
            !calls.contains(&"seek:vid:5500".to_owned()),
            "must not seek past trim.end_ms: {calls:?}"
        );
    }

    #[test]
    fn m109_s4_trailing_cut_video_never_seeks_past_cut_and_holds_kept_frame() {
        let json = serde_json::json!({
            "schema_version": 1,
            "id": "trailing-cut-video",
            "title": "Trailing cut video",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "objects": [{
                        "id": "vid",
                        "kind": {
                            "type": "video",
                            "src": "clip.mp4",
                            "autoplay": false,
                            "cuts": [{ "start_ms": 5000, "end_ms": 8000 }]
                        },
                        "frame": { "x": 0, "y": 0, "w": 320, "h": 180 },
                        "timing": { "start_ms": 0, "end_ms": 10000 }
                    }]
                }]
            }]
        });
        let course = Course::from_json(&json.to_string()).expect("valid course");
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 0);
        // Simulate an 8000 ms source file with trailing cut [5000, 8000).
        playback.tracks[0].media_duration_ms = Some(8000);

        let at = playback.start_play(0, 0, 10000);
        assert_eq!(at, 0);
        // Advance just past 5000 into the trailing cut (5010 ms).
        playback.advance_clock_for_test(5010);
        let at = playback.tick(at, 5010, 10000);
        assert_eq!(at, 5000);

        let calls = playback.backend_calls_for_test();
        assert!(
            !calls.contains(&"seek:vid:8000".to_owned()),
            "trailing cut must never seek to cut.end_ms (8000): {calls:?}"
        );
        let frame = playback
            .video_frame_for("vid", at)
            .expect("held frame at end of kept video");
        assert!(
            frame.pts_ms <= 5000,
            "held frame must be at or before 5000 ms, got {} ms",
            frame.pts_ms
        );
        assert!(!playback.tracks()[0].started);
        assert!(playback.tracks()[0].ended);
    }

    #[test]
    fn m109_s4_cut_skip_state_clears_on_seek_and_restart_so_reentry_skips_immediately() {
        let course = cut_course();
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 1000);

        // Play and enter the cut [5000, 7000) at file 5200 ms: triggers skip to 7000.
        let at = playback.start_play(1000, 0, 10000);
        playback.set_seek_lag_for_test(true);
        playback.set_position_for_test("vid", 5200);
        let _ = playback.tick(at, 3200, 10000);
        let first_skips = playback
            .backend_calls_for_test()
            .iter()
            .filter(|c| c.as_str() == "seek:vid:7000")
            .count();
        assert_eq!(first_skips, 1, "first entry into cut skips to 7000");

        // Seek back before the cut while playing, then re-enter at 5100 ms (< previous sent_at 5200):
        // must skip immediately instead of waiting for 5200 + 250 ms.
        playback.seek_to(1000, 10000, 3300);
        playback.flush_seeks(1000);
        playback.set_position_for_test("vid", 5100);
        let _ = playback.tick(1000, 3400, 10000);
        let second_skips = playback
            .backend_calls_for_test()
            .iter()
            .filter(|c| c.as_str() == "seek:vid:7000")
            .count();
        assert_eq!(
            second_skips,
            2,
            "seek must clear cut_skip_state so re-entering at 5100 skips immediately: {:?}",
            playback.backend_calls_for_test()
        );

        // Pause and restart Play, then re-enter at 5050 ms: must also skip immediately.
        playback.pause_play();
        let at = playback.start_play(1000, 3500, 10000);
        playback.set_position_for_test("vid", 5050);
        let _ = playback.tick(at, 3600, 10000);
        let third_skips = playback
            .backend_calls_for_test()
            .iter()
            .filter(|c| c.as_str() == "seek:vid:7000")
            .count();
        assert_eq!(
            third_skips,
            3,
            "pause/restart must clear cut_skip_state so re-entering at 5050 skips immediately: {:?}",
            playback.backend_calls_for_test()
        );
    }

    #[test]
    fn m109_s4_editing_cuts_while_paused_reseeks_canvas_and_clears_pending_frame() {
        let mut course = cut_course();
        // Start without cuts so playhead 4000 (track start 1000, trim start 2000) maps to file 5000.
        if let coursecraft_course::ObjectKind::Video { ref mut cuts, .. } =
            course.scenes[0].slides[0].objects[0].kind
        {
            cuts.clear();
        }
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10000, &media(), 4000);
        let before = playback
            .video_frame_for("vid", 4000)
            .expect("initial paused frame");
        assert_eq!(before.pts_ms, 5000);
        assert!(!playback.has_pending_frame(4000));

        // Add cut [5000, 7000) while paused at playhead 4000: mapped file offset jumps to 7000.
        if let coursecraft_course::ObjectKind::Video { ref mut cuts, .. } =
            course.scenes[0].slides[0].objects[0].kind
        {
            cuts.push(coursecraft_course::MediaCut {
                start_ms: 5000,
                end_ms: 7000,
            });
        }
        playback.sync_slide(&course, "s1", 10000, &media(), 4000);
        let calls = playback.backend_calls_for_test();
        assert!(
            calls.contains(&"seek:vid:7000".to_owned()),
            "editing cuts while paused must re-seek started video to new mapped offset: {calls:?}"
        );
        let after = playback
            .video_frame_for("vid", 4000)
            .expect("updated paused frame");
        assert_eq!(after.pts_ms, 7000);
        assert!(
            !playback.has_pending_frame(4000),
            "pending frame must clear once updated frame lands"
        );
    }

    /// One-slide course whose only video has a trailing cut: the kept
    /// clip is file `[0, 5000)` of an 8000 ms file.
    fn trailing_cut_course() -> Course {
        let json = serde_json::json!({
            "schema_version": 1,
            "id": "trailing-cut-held-frame",
            "title": "Trailing cut held frame",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "objects": [{
                        "id": "vid",
                        "kind": {
                            "type": "video",
                            "src": "clip.mp4",
                            "autoplay": false,
                            "cuts": [{ "start_ms": 5000, "end_ms": 8000 }]
                        },
                        "frame": { "x": 0, "y": 0, "w": 320, "h": 180 },
                        "timing": { "start_ms": 0, "end_ms": 10000 }
                    }]
                }]
            }]
        });
        Course::from_json(&json.to_string()).expect("valid trailing-cut course")
    }

    #[test]
    fn m109_s7_paused_scrub_past_cut_end_holds_last_kept_frame() {
        let course = trailing_cut_course();
        let mut playback = fake_playback();
        let clip_media = vec![(
            "clip.mp4".to_owned(),
            Arc::from(vec![7u8; 32].into_boxed_slice()),
        )];
        playback.sync_slide(&course, "s1", 10000, &clip_media, 0);
        playback.tracks[0].media_duration_ms = Some(8000);
        // Scrub past the kept clip's end (clip length 5000) while its bar
        // still runs to 10000: the half-open end 5000 is the first
        // removed frame, so the paused video must hold 4999 instead.
        playback.seek_to(9000, 10000, 0);
        playback.flush_seeks(9000);
        let calls = playback.backend_calls_for_test();
        assert!(
            calls.contains(&"seek:vid:4999".to_owned()),
            "paused scrub holds the last kept frame: {calls:?}"
        );
        assert!(
            !calls.contains(&"seek:vid:5000".to_owned()),
            "no seek lands on the first removed frame: {calls:?}"
        );
        let frame = playback
            .video_frame_for("vid", 9000)
            .expect("held frame past the cut end");
        assert_eq!(frame.pts_ms, 4999);
        assert!(!playback.has_pending_frame(9000), "held frame arrived");
    }

    #[test]
    fn m109_s7_arm_and_reseek_at_cut_end_hold_last_kept_but_real_file_end_stays() {
        let mut course = trailing_cut_course();
        let mut playback = fake_playback();
        let clip_media = vec![(
            "clip.mp4".to_owned(),
            Arc::from(vec![7u8; 32].into_boxed_slice()),
        )];
        // Arm at the playhead 0, probe the file length, then scrub past
        // the kept end: the paused seek holds 4999, not the removed 5000.
        playback.sync_slide(&course, "s1", 10000, &clip_media, 0);
        playback.tracks[0].media_duration_ms = Some(8000);
        playback.seek_to(9000, 10000, 0);
        playback.flush_seeks(9000);
        let calls = playback.backend_calls_for_test();
        assert!(
            calls.contains(&"seek:vid:4999".to_owned()),
            "seeking past the cut end holds the last kept frame: {calls:?}"
        );
        assert!(
            !calls.contains(&"seek:vid:5000".to_owned()),
            "no seek lands on the first removed frame: {calls:?}"
        );
        // Removing the cut while paused reseeks to the new offset; past
        // the real end of the file that is the file end itself, held
        // exactly as before the fix.
        if let coursecraft_course::ObjectKind::Video { ref mut cuts, .. } =
            course.scenes[0].slides[0].objects[0].kind
        {
            cuts.clear();
        }
        playback.sync_slide(&course, "s1", 10000, &clip_media, 9000);
        let calls = playback.backend_calls_for_test();
        assert!(
            calls.contains(&"seek:vid:8000".to_owned()),
            "reseek past the real file end holds the file end: {calls:?}"
        );
        let frame = playback
            .video_frame_for("vid", 9000)
            .expect("frame at the real file end");
        assert_eq!(frame.pts_ms, 8000);
    }

    #[test]
    fn m109_s7_playing_trailing_cut_video_pausing_at_exact_end_seeks_to_held_frame() {
        let course = trailing_cut_course();
        let mut playback = fake_playback();
        let clip_media = vec![(
            "clip.mp4".to_owned(),
            Arc::from(vec![7u8; 32].into_boxed_slice()),
        )];
        playback.sync_slide(&course, "s1", 10000, &clip_media, 0);
        playback.tracks[0].media_duration_ms = Some(8000);

        let at = playback.start_play(0, 0, 10000);
        assert_eq!(at, 0);
        // Report position_ms == Some(5000), the exact half-open start of
        // the trailing cut [5000, 8000): tick must pause and seek back to
        // the last kept frame (4999) instead of holding the removed frame.
        playback.set_position_for_test("vid", 5000);
        let at = playback.tick(at, 5000, 10000);
        assert_eq!(at, 5000);
        assert!(!playback.tracks()[0].started);
        assert!(playback.tracks()[0].ended);
        let calls = playback.backend_calls_for_test();
        assert!(
            calls.contains(&"pause:vid".to_owned()),
            "must pause video at trailing cut end: {calls:?}"
        );
        assert!(
            calls.contains(&"seek:vid:4999".to_owned()),
            "must seek back to last kept frame 4999 when stopping at exact end 5000: {calls:?}"
        );
        let frame = playback
            .video_frame_for("vid", at)
            .expect("held frame after pausing at exact end");
        assert_eq!(frame.pts_ms, 4999);
    }

    #[test]
    fn m112_f2_12_timeline_playback_drains_take_failures() {
        let course = trailing_cut_course();
        let clip_media = vec![(
            "clip.mp4".to_owned(),
            Arc::from(vec![7u8; 32].into_boxed_slice()),
        )];
        let mut playback = fake_playback();
        playback.sync_slide(&course, "s1", 10_000, &clip_media, 0);
        let at = playback.start_play(0, 100, 10_000);
        assert!(playback.tracks()[0].started);
        assert!(!playback.tracks()[0].ended);
        playback.tracks[0].pending_since_mono = Some(100);
        let mut fake = FakeTimelineMedia::new();
        fake.failures
            .push(("vid".to_owned(), MediaFailure::LoadFailed));
        playback.backend = Box::new(fake);
        let _ = playback.tick(at, 150, 10_000);
        assert!(
            !playback.tracks()[0].started,
            "failed video must clear started"
        );
        assert!(playback.tracks()[0].ended, "failed video must set ended");
        assert!(
            playback.tracks()[0].failed.is_some(),
            "failed video must record a failure message"
        );
        assert!(
            playback.tracks()[0].pending_since_mono.is_none(),
            "failed video must clear pending_since_mono"
        );
    }
}
