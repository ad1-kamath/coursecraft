//! Shared audio/video driver for the player app and the editor preview (L3).
//!
//! Turns `media` effects from the runtime into [`MediaBackend`] calls, waits for
//! asynchronously fetched bytes before starting a play, reports finished media
//! back as runtime inputs, and positions video elements over the slide. It makes
//! no play-time decisions: the rules live in `coursecraft-logic`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use coursecraft_course::{BACKGROUND_AUDIO_ID, ClipMap, MediaCut, ObjectKind, Slide, Trim};
use coursecraft_logic::{Effect, Input, MediaOp, Player};
use coursecraft_media::{Cue, cue_text_at, parse_webvtt};
use coursecraft_playback::{
    MediaBackend, MediaFailure, MediaKind, create_default_backend, sanitize_volume,
};
use egui::Rect;

use crate::compose::{Hit, Visual};
use crate::media::{MediaFetch, MediaSource};
use crate::view::SlideView;

/// Fade, trim and cut options for a media object. Times are file time;
/// conversions to clip time go through [`ClipMap`] only.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct MediaOptions {
    trim_start_ms: u64,
    trim_end_ms: Option<u64>,
    cuts: Vec<MediaCut>,
    fade_in_ms: u64,
    fade_out_ms: u64,
}

impl MediaOptions {
    /// The one time map of this clip over a file of `file_ms` milliseconds.
    fn clip_map(&self, file_ms: Option<u64>) -> ClipMap {
        ClipMap::new(
            Some(Trim {
                start_ms: self.trim_start_ms,
                end_ms: self.trim_end_ms,
            }),
            &self.cuts,
            file_ms,
        )
    }

    /// First kept position in file time.
    #[cfg(not(target_arch = "wasm32"))]
    fn effective_start_ms(&self) -> u64 {
        self.clip_map(None).effective_start_ms()
    }

    /// Whether any part is actually removed (a cut wholly outside the
    /// trim window removes nothing and does not count).
    fn has_cuts(&self) -> bool {
        !self.clip_map(None).is_plain()
    }

    /// Fade gain at a file-time position, ramped over the kept clip.
    fn fade_gain(&self, file_ms: u64, file_length_ms: Option<u64>) -> f32 {
        coursecraft_logic::media_fade_gain_with_map(
            &self.clip_map(file_length_ms),
            file_ms,
            self.fade_in_ms,
            self.fade_out_ms,
        )
    }
}

/// A play request waiting for its bytes to be fetched.
#[derive(Debug, Clone, PartialEq)]
struct PendingPlay {
    object: String,
    src: String,
    kind: MediaKind,
    volume: f32,
    options: MediaOptions,
}

/// The caption shown for the current frame.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptionFrame {
    /// Media object whose captions are showing.
    pub object: String,
    /// Cue text at the object's current position.
    pub text: String,
    /// Audio or video; video wins when both are playing.
    pub kind: MediaKind,
    /// Video object's screen rect on the slide, when it has one.
    pub rect: Option<Rect>,
    /// True when the backend draws this caption itself (a DOM box over a web
    /// video); the player frame then leaves it alone.
    pub dom: bool,
}

#[derive(Debug, Clone)]
enum CaptionEntry {
    Ready(Vec<Cue>),
    Missing,
    Failed,
}

/// Parsed WebVTT cues, loaded once per caption path.
#[derive(Debug, Default)]
pub struct CaptionStore {
    entries: HashMap<String, CaptionEntry>,
}

impl CaptionStore {
    /// Create an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of parsed (or failed) caption paths retained.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing has been loaded yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Forget the named caption files, including remembered missing and
    /// failed ones, so each is loaded again the next time it is needed.
    pub fn invalidate(&mut self, paths: &[String]) {
        self.entries
            .retain(|path, _| !paths.iter().any(|picked| picked == path));
    }

    /// Caption text active at `position_ms`, loading and parsing `path` once.
    ///
    /// A pending asset is retried next frame. A missing file or a parse error is
    /// logged once and then shows nothing.
    pub fn text_at(
        &mut self,
        path: &str,
        source: Option<&dyn MediaSource>,
        position_ms: u64,
    ) -> Option<String> {
        if !self.entries.contains_key(path) {
            match source.map_or(MediaFetch::Pending, |source| source.get(path)) {
                MediaFetch::Ready(bytes) => match parse_webvtt(&bytes) {
                    Ok(cues) => {
                        self.entries
                            .insert(path.to_owned(), CaptionEntry::Ready(cues));
                    }
                    Err(error) => {
                        log::warn!("Caption file {path} could not be parsed: {error}");
                        self.entries.insert(path.to_owned(), CaptionEntry::Failed);
                        return None;
                    }
                },
                MediaFetch::Pending => return None,
                MediaFetch::Missing => {
                    log::warn!("Caption file missing: {path}");
                    self.entries.insert(path.to_owned(), CaptionEntry::Missing);
                    return None;
                }
            }
        }
        match self.entries.get(path) {
            Some(CaptionEntry::Ready(cues)) => cue_text_at(cues, position_ms),
            Some(CaptionEntry::Missing | CaptionEntry::Failed) | None => None,
        }
    }
}

/// Source, kind and object volume of the audio or video object `object_id`.
///
/// Object ids are unique only per slide, so the lookup for a normal object
/// never leaves the current slide; base and layer objects are both searched.
/// The reserved [`BACKGROUND_AUDIO_ID`] resolves to the course's background
/// track instead.
#[must_use]
pub fn find_media_target(player: &Player<'_>, object_id: &str) -> Option<(String, MediaKind, f32)> {
    if object_id == BACKGROUND_AUDIO_ID {
        let audio = player.course().background_audio.as_ref()?;
        return Some((audio.src.clone(), MediaKind::Audio, audio.volume));
    }
    let (obj, _) = player.current_slide()?.object(object_id)?;
    match &obj.kind {
        ObjectKind::Audio { src, volume, .. } => Some((src.clone(), MediaKind::Audio, *volume)),
        ObjectKind::Video { src, volume, .. } => Some((src.clone(), MediaKind::Video, *volume)),
        _ => None,
    }
}

/// Trim and fade options of the audio or video object `object_id`.
fn find_media_options(player: &Player<'_>, object_id: &str) -> MediaOptions {
    if object_id == BACKGROUND_AUDIO_ID {
        return MediaOptions::default();
    }
    let Some((obj, _)) = player.current_slide().and_then(|s| s.object(object_id)) else {
        return MediaOptions::default();
    };
    match &obj.kind {
        ObjectKind::Audio {
            trim,
            cuts,
            fade_in_ms,
            fade_out_ms,
            ..
        }
        | ObjectKind::Video {
            trim,
            cuts,
            fade_in_ms,
            fade_out_ms,
            ..
        } => MediaOptions {
            trim_start_ms: trim.as_ref().map_or(0, |t| t.start_ms),
            trim_end_ms: trim.as_ref().and_then(|t| t.end_ms),
            cuts: cuts.clone(),
            fade_in_ms: *fade_in_ms,
            fade_out_ms: *fade_out_ms,
        },
        _ => MediaOptions::default(),
    }
}

/// The object a media effect or seek targets.
#[must_use]
pub fn effect_object(effect: &Effect) -> Option<&str> {
    match effect {
        Effect::Media { object, .. }
        | Effect::MediaSeek { object, .. }
        | Effect::MediaMute { object, .. } => Some(object),
        _ => None,
    }
}

/// Whether `object` on the current slide is a Lottie animation.
fn is_lottie(player: &Player<'_>, object: Option<&str>) -> bool {
    let Some(object) = object else {
        return false;
    };
    player
        .current_slide()
        .and_then(|slide| slide.object(object))
        .is_some_and(|(obj, _)| matches!(obj.kind, ObjectKind::Lottie { .. }))
}

/// Whether a video object carries cues.
#[cfg(not(target_arch = "wasm32"))]
fn video_has_cues(player: &Player<'_>, object: &str) -> bool {
    player
        .current_slide()
        .and_then(|slide| slide.object(object))
        .is_some_and(
            |(obj, _)| matches!(&obj.kind, ObjectKind::Video { cues, .. } if !cues.is_empty()),
        )
}

/// Ids of every video object on `slide` (base and layers).
#[must_use]
pub fn collect_video_ids(slide: &Slide) -> Vec<String> {
    slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
        .filter(|o| matches!(o.kind, ObjectKind::Video { .. }))
        .map(|o| o.id.clone())
        .collect()
}

/// Whether any audio or video object on `slide` declares captions.
#[must_use]
pub fn slide_has_captions(slide: &Slide) -> bool {
    slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
        .any(|object| match &object.kind {
            ObjectKind::Audio { captions, .. } | ObjectKind::Video { captions, .. } => {
                captions.is_some()
            }
            _ => false,
        })
}

/// A queued report belongs to one play, even across reentrant navigation.
pub struct MediaSignal {
    input: Input,
    token: u64,
}

/// Drives a [`MediaBackend`] from runtime effects.
pub struct MediaDriver {
    next_token: u64,
    plays: HashMap<String, u64>,
    base_positions: HashMap<String, u64>,
    backend: Box<dyn MediaBackend>,
    pending: Vec<PendingPlay>,
    /// Objects that currently have a live backend track (playing or paused).
    live: HashSet<String>,
    /// Desktop-only: videos with cues whose playback is simulated because the
    /// desktop backend draws a poster instead of playing the file.
    #[cfg(not(target_arch = "wasm32"))]
    simulated_videos: HashMap<String, u64>,
    #[cfg(not(target_arch = "wasm32"))]
    cued_sim_ends: HashMap<String, (u64, Option<u64>)>,
    /// Seeks for objects that have not started yet; applied once they play.
    pending_seeks: HashMap<String, u64>,
    /// Last wanted file position per object (trim start, resume position, or
    /// learner seek), applied when a failed or blocked track is retried.
    wanted_positions: HashMap<String, u64>,
    /// Objects currently muted by the learner's per-video mute toggle.
    muted_videos: HashSet<String>,
    /// Objects ended by the driver at a trailing cut's effective end (`< file_dur`)
    /// so a stale skip-seek emitted from the final `MediaTime` report is ignored.
    trailing_cut_ended: HashMap<String, u64>,
    volume: f32,
    rate: f32,
    laid_out: HashSet<String>,
    scratch_cutouts: Vec<[f32; 4]>,
    captions: CaptionStore,
    shown_video: Option<String>,
    shown_text: Option<String>,
    /// The learner's caption choice, resolved with the author style into the
    /// look the DOM caption box is painted with.
    caption_prefs: coursecraft_course::CaptionPrefs,
    /// What to do with a media failure (see [`MediaDriver::set_hold_failures`]).
    hold_failures: bool,
    /// Objects whose play failed or was blocked, waiting for the learner to retry or
    /// tap to play. Only filled while `hold_failures` is on.
    issues: BTreeMap<String, MediaFailure>,
}

impl Default for MediaDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaDriver {
    /// Create a driver on the platform's default backend.
    #[must_use]
    pub fn new() -> Self {
        Self {
            backend: create_default_backend(),
            next_token: 0,
            plays: HashMap::new(),
            base_positions: HashMap::new(),
            pending: Vec::new(),
            live: HashSet::new(),
            #[cfg(not(target_arch = "wasm32"))]
            simulated_videos: HashMap::new(),
            #[cfg(not(target_arch = "wasm32"))]
            cued_sim_ends: HashMap::new(),
            pending_seeks: HashMap::new(),
            wanted_positions: HashMap::new(),
            muted_videos: HashSet::new(),
            trailing_cut_ended: HashMap::new(),
            volume: 1.0,
            rate: 1.0,
            laid_out: HashSet::new(),
            scratch_cutouts: Vec::new(),
            captions: CaptionStore::new(),
            shown_video: None,
            shown_text: None,
            caption_prefs: coursecraft_course::CaptionPrefs::default(),
            hold_failures: false,
            issues: BTreeMap::new(),
        }
    }

    /// Choose what a failed or blocked play means.
    ///
    /// Off (the default, used by the editor preview and the desktop player): a failure
    /// is reported as ended right away, so `media_ends` triggers run and a course is
    /// never stuck. On (the web player): a failure is neither ended nor forgotten. It
    /// is kept as an issue (see [`MediaDriver::issue`]), the learner gets a tap-to-play
    /// or retry control, and `media_ends` fires only when the media really ends.
    pub fn set_hold_failures(&mut self, hold: bool) {
        self.hold_failures = hold;
        if !hold {
            self.issues.clear();
        }
    }

    /// The first object whose play is blocked or failed, and why, for the host to show
    /// a control for. Always `None` unless [`MediaDriver::set_hold_failures`] is on.
    #[must_use]
    pub fn issue(&self) -> Option<(&str, MediaFailure)> {
        self.issues
            .iter()
            .next()
            .map(|(object, failure)| (object.as_str(), *failure))
    }

    /// Rebind failed streams whose files just became available.
    pub fn retry_sources(
        &mut self,
        player: &Player<'_>,
        picked: &[String],
        source: &dyn MediaSource,
    ) -> Vec<Input> {
        self.captions.invalidate(picked);
        let files: std::collections::HashSet<_> = picked.iter().collect();
        let objects: Vec<_> = self
            .issues
            .iter()
            .filter(|(id, failure)| {
                **failure == MediaFailure::LoadFailed
                    && find_media_target(player, id).is_some_and(|(src, _, _)| files.contains(&src))
            })
            .map(|(id, _)| id.clone())
            .collect();
        objects
            .into_iter()
            .flat_map(|id| self.retry(player, &id, Some(source)))
            .collect()
    }

    /// Try again after the learner asked to: play the object again.
    ///
    /// A blocked play re-plays the same track, so call this from the tap. A failed
    /// one drops the broken track first and goes through the normal fetch and start,
    /// and `retry_source` should refetch bytes the source gave up on. Returns inputs
    /// to feed the player (an object the slide no longer has ends, as before).
    pub fn retry(
        &mut self,
        player: &Player<'_>,
        object: &str,
        source: Option<&dyn MediaSource>,
    ) -> Vec<Input> {
        let Some(failure) = self.issues.remove(object) else {
            return Vec::new();
        };
        if failure == MediaFailure::LoadFailed {
            self.live.remove(object);
            self.backend.stop(object);
            if let (Some(source), Some((src, _, _))) = (source, find_media_target(player, object)) {
                source.retry(&src);
            }
        }
        if let Some(&pos) = self.wanted_positions.get(object) {
            self.pending_seeks.entry(object.to_owned()).or_insert(pos);
        }
        let mut followups = Vec::new();
        self.play(player, object, source, &mut followups);
        followups
    }

    /// Register a callback invoked when an asynchronous backend event arrives
    /// (such as `ended`, `error`, or a `play()` rejection) so the host can wake
    /// its UI loop without polling.
    pub fn set_repaint_callback(&mut self, cb: Arc<dyn Fn() + Send + Sync>) {
        self.backend.set_repaint_callback(cb);
    }

    /// Replace the backend (for example with a null backend in tests). Plays
    /// still waiting for bytes are kept.
    #[must_use]
    pub fn with_backend(mut self, backend: Box<dyn MediaBackend>) -> Self {
        self.set_backend(backend);
        self
    }

    /// In-place variant of [`MediaDriver::with_backend`].
    pub fn set_backend(&mut self, backend: Box<dyn MediaBackend>) {
        self.backend.stop_all();
        self.live.clear();
        #[cfg(not(target_arch = "wasm32"))]
        self.simulated_videos.clear();
        #[cfg(not(target_arch = "wasm32"))]
        self.cued_sim_ends.clear();
        self.pending_seeks
            .retain(|id, _| self.pending.iter().any(|p| p.object == *id));
        self.muted_videos.clear();
        self.trailing_cut_ended.clear();
        self.issues.clear();
        self.shown_video = None;
        self.shown_text = None;
        self.backend = backend;
        self.backend.set_volume(self.volume);
        self.backend.set_rate(self.rate);
    }

    /// Number of plays still waiting for their bytes.
    #[must_use]
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Stop everything and forget plays that are still waiting for bytes.
    pub fn stop_all(&mut self) {
        self.plays.clear();
        self.base_positions.clear();
        self.pending.clear();
        self.issues.clear();
        self.live.clear();
        #[cfg(not(target_arch = "wasm32"))]
        self.simulated_videos.clear();
        #[cfg(not(target_arch = "wasm32"))]
        self.cued_sim_ends.clear();
        self.pending_seeks.clear();
        self.wanted_positions.clear();
        self.muted_videos.clear();
        self.trailing_cut_ended.clear();
        self.present_captions(None, false);
        self.backend.stop_all();
    }

    /// Set player volume (`0.0`–`1.0`) for current and later media.
    ///
    /// NaN becomes silence; infinities and out-of-range values are clamped.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = sanitize_volume(volume);
        self.backend.set_volume(self.volume);
    }

    /// Set the playback rate for current and later media. A no-op on backends
    /// that cannot change rate.
    pub fn set_rate(&mut self, rate: f32) {
        self.rate = if rate.is_finite() { rate } else { 1.0 };
        self.backend.set_rate(self.rate);
    }

    /// The playback rate last set.
    #[must_use]
    pub fn rate(&self) -> f32 {
        self.rate
    }

    /// Whether the active backend can change the playback rate. The host passes
    /// this to the player frame, which hides the speed control otherwise.
    #[must_use]
    pub fn supports_rate(&self) -> bool {
        self.backend.supports_rate()
    }

    /// Current player volume (`0.0`–`1.0`).
    #[must_use]
    pub fn volume(&self) -> f32 {
        self.volume
    }

    fn begin_play(&mut self, object: &str) {
        self.next_token = self.next_token.wrapping_add(1);
        self.plays.insert(object.to_owned(), self.next_token);
        self.trailing_cut_ended.remove(object);
    }

    /// Stamp position reports and compositor ends before dispatching any of them.
    pub fn signals(&self, inputs: Vec<Input>) -> Vec<MediaSignal> {
        inputs
            .into_iter()
            .filter_map(|input| {
                let token = match &input {
                    Input::MediaEnded { object } | Input::MediaTime { object, .. } => {
                        *self.plays.get(object)?
                    }
                    _ => 0,
                };
                Some(MediaSignal { input, token })
            })
            .collect()
    }

    /// Check at dequeue time. An earlier input may have replaced this play.
    pub fn current_input(&mut self, signal: MediaSignal) -> Option<Input> {
        if let Input::MediaEnded { object } | Input::MediaTime { object, .. } = &signal.input {
            if self.plays.get(object) != Some(&signal.token) {
                return None;
            }
            if matches!(signal.input, Input::MediaEnded { .. }) {
                self.plays.remove(object);
                self.issues.remove(object);
                self.wanted_positions.remove(object);
            }
        }
        Some(signal.input)
    }

    fn has_backend_track(&self, object: &str) -> bool {
        let has_sim = {
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.simulated_videos.contains_key(object)
            }
            #[cfg(target_arch = "wasm32")]
            {
                false
            }
        };
        has_sim
            || self.live.contains(object)
            || self.pending.iter().any(|p| p.object == object)
            || self.issues.contains_key(object)
    }

    fn stop_track(&mut self, object: &str) {
        self.plays.remove(object);
        self.pending.retain(|p| p.object != object);
        self.issues.remove(object);
        self.live.remove(object);
        self.pending_seeks.remove(object);
        self.wanted_positions.remove(object);
        self.trailing_cut_ended.remove(object);
        #[cfg(not(target_arch = "wasm32"))]
        self.simulated_videos.remove(object);
        #[cfg(not(target_arch = "wasm32"))]
        self.cued_sim_ends.remove(object);
        self.backend.stop(object);
    }

    fn save_base_positions(&mut self, player: &Player<'_>) {
        let Some(base) = player.lightbox_base_slide() else {
            return;
        };
        let Some(box_slide) = player.current_slide() else {
            return;
        };
        for obj in box_slide
            .objects
            .iter()
            .chain(box_slide.layers.iter().flat_map(|l| &l.objects))
        {
            let id = &obj.id;
            if !matches!(
                obj.kind,
                ObjectKind::Audio { .. } | ObjectKind::Video { .. } | ObjectKind::Lottie { .. }
            ) || self.base_positions.contains_key(id)
                || !(self.plays.contains_key(id)
                    || self.pending_seeks.contains_key(id)
                    || self.live.contains(id))
            {
                continue;
            }
            let Some((original, _)) = base.object(id) else {
                continue;
            };
            let Some(map) = original.clip_map(None) else {
                continue;
            };
            let start = map.effective_start_ms();
            let position = self.pending_seeks.get(id).copied();
            #[cfg(not(target_arch = "wasm32"))]
            let position = position.or_else(|| {
                (!self.backend.is_video_decoding(id))
                    .then(|| self.simulated_videos.get(id).copied())
                    .flatten()
            });
            let position = position
                .or_else(|| self.backend.position_ms(id))
                .unwrap_or(start);
            self.base_positions.insert(id.clone(), position.max(start));
            self.stop_track(id);
        }
    }

    /// Dispatch the media effects in `effects` (emitted by `player`).
    ///
    /// A missing or unknown media object yields a follow-up
    /// [`Input::MediaEnded`]; the caller feeds the returned inputs to the player
    /// and applies the effects they produce. With `source` set to `None` every
    /// play waits as pending.
    pub fn apply(
        &mut self,
        player: &Player<'_>,
        effects: &[Effect],
        source: Option<&dyn MediaSource>,
    ) -> Vec<Input> {
        self.apply_signals(player, effects, source)
            .into_iter()
            .map(|s| s.input)
            .collect()
    }

    /// Keep the originating play on immediate failures queued by a host.
    pub fn apply_signals(
        &mut self,
        player: &Player<'_>,
        effects: &[Effect],
        source: Option<&dyn MediaSource>,
    ) -> Vec<MediaSignal> {
        let mut followups = Vec::new();
        for effect in effects {
            // Lottie playback is drawn by the compositor from the runtime's
            // media clock; it has no audio/video backend track. Still stop or
            // pause any leftover backend track from a previous slide's object
            // that shared this id.
            if is_lottie(player, effect_object(effect)) {
                match effect {
                    Effect::Media {
                        object,
                        op: MediaOp::Play,
                    } => {
                        if self.has_backend_track(object) {
                            self.stop_track(object);
                        }
                        self.begin_play(object);
                    }
                    Effect::Media {
                        object,
                        op: MediaOp::Pause,
                    } if self.has_backend_track(object) => {
                        self.pending.retain(|p| p.object != *object);
                        self.issues.remove(object);
                        self.backend.pause(object);
                    }
                    Effect::Media {
                        object,
                        op: MediaOp::Stop,
                    } => self.stop_track(object),
                    _ => {}
                }
                continue;
            }
            match effect {
                Effect::Media { object, op } => match op {
                    MediaOp::Play => {
                        let mut inputs = Vec::new();
                        self.play(player, object, source, &mut inputs);
                        followups.extend(self.signals(inputs));
                    }
                    MediaOp::Pause => {
                        // The runtime re-sends Play on resume. A held failure prompt goes:
                        // a tap on it while the runtime thinks the object is paused would
                        // start the track unseen, and its end would be dropped as stale.
                        self.pending.retain(|p| p.object != *object);
                        self.issues.remove(object);
                        self.backend.pause(object);
                    }
                    MediaOp::Stop => self.stop_track(object),
                },
                Effect::MediaSeek { object, ms } => {
                    if self
                        .trailing_cut_ended
                        .get(object)
                        .is_some_and(|&eff_end| *ms >= eff_end)
                    {
                        continue;
                    }
                    self.wanted_positions.insert(object.clone(), *ms);
                    // Refresh the backend's clip bounds over the file
                    // length it knows now (it may not have known it when
                    // the play started), before the seek is applied.
                    {
                        let opts = find_media_options(player, object);
                        let map = opts.clip_map(self.backend.duration_ms(object));
                        self.configure_clip(object, &map);
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if self.simulated_videos.contains_key(object)
                        && !self.backend.is_video_decoding(object)
                    {
                        if let Some(position) = self.simulated_videos.get_mut(object) {
                            *position = *ms;
                        }
                        self.pending_seeks.remove(object);
                        // Fallback only: no real decoder to seek.
                        continue;
                    }
                    if self.live.contains(object) {
                        self.backend.seek(object, *ms);
                        let opts = find_media_options(player, object);
                        if opts.fade_in_ms > 0 || opts.fade_out_ms > 0 {
                            let gain = opts.fade_gain(*ms, self.backend.duration_ms(object));
                            self.backend.set_object_fade_gain(object, gain);
                        }
                    } else {
                        // The bytes may still be fetching, or the media is paused
                        // by the player before it ever started.
                        self.pending_seeks.insert(object.clone(), *ms);
                        self.backend.seek(object, *ms);
                    }
                }
                Effect::MediaMute { object, muted } => {
                    if *muted {
                        self.muted_videos.insert(object.clone());
                    } else {
                        self.muted_videos.remove(object);
                    }
                    let obj_volume = find_media_target(player, object).map_or(1.0, |(_, _, v)| v);
                    self.backend
                        .set_object_volume(object, if *muted { 0.0 } else { obj_volume });
                }
                Effect::SlideEntered { .. } => {
                    self.plays.retain(|id, _| id == BACKGROUND_AUDIO_ID);
                    self.pending_seeks.retain(|id, _| id == BACKGROUND_AUDIO_ID);
                    self.wanted_positions
                        .retain(|id, _| id == BACKGROUND_AUDIO_ID);
                    self.issues.retain(|id, _| id == BACKGROUND_AUDIO_ID);
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        self.simulated_videos.clear();
                        self.cued_sim_ends.clear();
                    }
                    self.base_positions.clear();
                    self.muted_videos.clear();
                    self.trailing_cut_ended.clear();
                }
                Effect::LightboxOpened { .. } | Effect::LightboxClosed { .. } => {
                    if matches!(effect, Effect::LightboxOpened { .. }) {
                        self.save_base_positions(player);
                    } else {
                        for (id, position) in std::mem::take(&mut self.base_positions) {
                            self.stop_track(&id);
                            self.wanted_positions.insert(id.clone(), position);
                            self.pending_seeks.insert(id, position);
                        }
                    }
                    self.muted_videos = player.state().muted_videos.iter().cloned().collect();
                }
                Effect::Exit | Effect::Restarted => self.stop_all(),
                _ => {}
            }
        }
        followups
    }

    fn play(
        &mut self,
        player: &Player<'_>,
        object: &str,
        source: Option<&dyn MediaSource>,
        followups: &mut Vec<Input>,
    ) {
        self.begin_play(object);
        // A new play replaces an earlier failure; if it fails again it is reported again.
        // Drop a load-failed track so backends rebuild the element instead of reusing an
        // errored element, while keeping autoplay-blocked tracks reusable inside a gesture.
        let previous_issue = self.issues.remove(object);
        let load_failed = previous_issue == Some(MediaFailure::LoadFailed);
        if load_failed {
            self.live.remove(object);
            self.backend.stop(object);
        }
        if previous_issue.is_some()
            && let Some(&pos) = self.wanted_positions.get(object)
        {
            self.pending_seeks.entry(object.to_owned()).or_insert(pos);
        }
        let Some((src, kind, volume)) = find_media_target(player, object) else {
            log::warn!("Media object not found: {object}");
            followups.push(Input::MediaEnded {
                object: object.to_owned(),
            });
            return;
        };
        let options = find_media_options(player, object);
        if load_failed && let Some(source) = source {
            source.retry(&src);
        }
        let effective_volume =
            if self.muted_videos.contains(object) || player.is_video_muted(object) {
                self.muted_videos.insert(object.to_owned());
                0.0
            } else {
                volume
            };
        // Desktop plays real video now; the simulated clock is only the
        // fallback when decoding fails (backend reports no worker), so cues
        // can still be tested. Real position replaces it whenever available.
        #[cfg(not(target_arch = "wasm32"))]
        if kind == MediaKind::Video && video_has_cues(player, object) {
            self.pending.retain(|p| p.object != object);
            let pending_position = self.pending_seeks.get(object).copied();
            // Start the real backend in parallel; the fallback clock drives
            // cues only until decoding reports a worker.
            match source.map_or(MediaFetch::Pending, |s| s.get(&src)) {
                MediaFetch::Ready(bytes) => {
                    self.start(object, &src, kind, effective_volume, options.clone(), bytes);
                    let effective_end = options
                        .clip_map(self.backend.duration_ms(object))
                        .effective_end_ms();
                    if !self.backend.is_video_decoding(object) {
                        self.cued_sim_ends.remove(object);
                        if effective_end.is_some() {
                            self.simulated_videos.entry(object.to_owned()).or_insert(
                                pending_position.unwrap_or(options.effective_start_ms()),
                            );
                        } else {
                            self.simulated_videos.remove(object);
                            self.report_failure(object, MediaFailure::LoadFailed, followups);
                        }
                    } else {
                        self.simulated_videos.remove(object);
                        self.cued_sim_ends.insert(
                            object.to_owned(),
                            (
                                pending_position.unwrap_or(options.effective_start_ms()),
                                effective_end,
                            ),
                        );
                    }
                }
                MediaFetch::Pending => {
                    self.pending.push(PendingPlay {
                        object: object.to_owned(),
                        src,
                        kind,
                        volume,
                        options: options.clone(),
                    });
                    if !self.backend.is_video_decoding(object) {
                        self.simulated_videos
                            .entry(object.to_owned())
                            .or_insert(pending_position.unwrap_or(options.effective_start_ms()));
                    }
                }
                MediaFetch::Missing => {
                    log::warn!("Media missing for object {object}: {src}");
                    self.simulated_videos.remove(object);
                    self.report_failure(object, MediaFailure::LoadFailed, followups);
                }
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.simulated_videos.remove(object);
            self.cued_sim_ends.remove(object);
        }
        self.pending.retain(|p| p.object != object);
        if let Some(url) = source.and_then(|s| s.stream_url(&src)) {
            self.backend.set_object_volume(object, effective_volume);
            self.configure_fade_before_start(object, options.clone());
            self.backend.set_rate(self.rate);
            if self.backend.play_url(object, &src, kind, &url) {
                self.finish_start(object);
                return;
            }
        }
        match source.map_or(MediaFetch::Pending, |s| s.get(&src)) {
            MediaFetch::Ready(bytes) => {
                self.start(object, &src, kind, effective_volume, options, bytes)
            }
            MediaFetch::Pending => self.pending.push(PendingPlay {
                object: object.to_owned(),
                src,
                kind,
                volume,
                options,
            }),
            MediaFetch::Missing => {
                log::warn!("Media missing for object {object}: {src}");
                self.report_failure(object, MediaFailure::LoadFailed, followups);
            }
        }
    }

    /// A play that failed: ended right away, or kept as an issue for the learner
    /// (see [`MediaDriver::set_hold_failures`]).
    fn report_failure(&mut self, object: &str, failure: MediaFailure, out: &mut Vec<Input>) {
        #[cfg(not(target_arch = "wasm32"))]
        self.cued_sim_ends.remove(object);
        if self.hold_failures {
            self.issues.insert(object.to_owned(), failure);
            if failure == MediaFailure::LoadFailed {
                self.live.remove(object);
                #[cfg(not(target_arch = "wasm32"))]
                self.simulated_videos.remove(object);
            }
        } else {
            self.live.remove(object);
            self.pending_seeks.remove(object);
            self.wanted_positions.remove(object);
            #[cfg(not(target_arch = "wasm32"))]
            self.simulated_videos.remove(object);
            out.push(Input::MediaEnded {
                object: object.to_owned(),
            });
        }
    }

    /// Start one play, remembering it as live and applying a seek that arrived
    /// while it was still being fetched.
    fn start(
        &mut self,
        object: &str,
        src: &str,
        kind: MediaKind,
        volume: f32,
        options: MediaOptions,
        bytes: Arc<[u8]>,
    ) {
        self.backend.set_object_volume(object, volume);
        self.configure_fade_before_start(object, options);
        self.backend.set_rate(self.rate);
        self.backend.play(object, src, kind, bytes);
        self.finish_start(object);
    }

    /// Tell the backend the clip's kept bounds and removed parts (file
    /// time, through its map over the backend's known file length), so
    /// cut-skip seeks are never swallowed as no-ops and a paused seek to
    /// the effective end holds the last kept frame.
    fn configure_clip(&mut self, object: &str, map: &ClipMap) {
        let removed_ms: Vec<(u64, u64)> = map
            .removed_parts()
            .iter()
            .map(|cut| (cut.start_ms, cut.end_ms))
            .collect();
        self.backend.configure_object_clip(
            object,
            map.effective_start_ms(),
            map.effective_end_ms(),
            &removed_ms,
        );
    }

    fn configure_fade_before_start(&mut self, object: &str, options: MediaOptions) {
        let map = options.clip_map(self.backend.duration_ms(object));
        // A plain clip's fade envelope is baked into the backend's sound
        // samples. A cut clip's fades run in clip time, which that
        // envelope (file time only) cannot express, so it is configured
        // flat and the driver supplies the gain each frame instead.
        let (env_in_ms, env_out_ms) = if map.is_plain() {
            (options.fade_in_ms, options.fade_out_ms)
        } else {
            (0, 0)
        };
        self.backend.configure_object_fade(
            object,
            options.trim_start_ms,
            options.trim_end_ms,
            env_in_ms,
            env_out_ms,
        );
        self.configure_clip(object, &map);
        let initial_pos = self
            .pending_seeks
            .get(object)
            .copied()
            .or_else(|| {
                self.live
                    .contains(object)
                    .then(|| self.backend.position_ms(object))
                    .flatten()
            })
            .unwrap_or_else(|| map.effective_start_ms());
        let initial_gain = coursecraft_logic::media_fade_gain_with_map(
            &map,
            initial_pos,
            options.fade_in_ms,
            options.fade_out_ms,
        );
        self.backend.set_object_fade_gain(object, initial_gain);
    }

    fn finish_start(&mut self, object: &str) {
        self.live.insert(object.to_owned());
        if let Some(ms) = self.pending_seeks.remove(object) {
            self.backend.seek(object, ms);
        }
    }

    /// Collect finished media and start plays whose bytes have arrived.
    ///
    /// Returns [`Input::MediaEnded`] for every finished or missing media object.
    pub fn poll(&mut self, source: Option<&dyn MediaSource>) -> Vec<MediaSignal> {
        let mut ended = HashSet::new();
        let mut inputs = Vec::new();
        for object in self.backend.take_ended() {
            // A cue-bearing fallback video never ends via decode failure;
            // its simulated clock keeps driving cues (as before).
            #[cfg(not(target_arch = "wasm32"))]
            {
                if self.simulated_videos.contains_key(&object) {
                    continue;
                }
                if let Some((start_ms, end_ms)) = self.cued_sim_ends.remove(&object)
                    && self.backend.video_error(&object).is_some()
                    && (end_ms.is_some() || self.backend.duration_ms(&object).is_some())
                {
                    let pos = self
                        .pending_seeks
                        .remove(&object)
                        .or_else(|| self.wanted_positions.get(&object).copied())
                        .unwrap_or(start_ms);
                    self.simulated_videos.entry(object).or_insert(pos);
                    continue;
                }
            }
            self.live.remove(&object);
            self.pending_seeks.remove(&object);
            ended.insert(object.clone());
            inputs.push(Input::MediaEnded { object });
        }

        for p in std::mem::take(&mut self.pending) {
            match source.map_or(MediaFetch::Pending, |s| s.get(&p.src)) {
                MediaFetch::Ready(bytes) => {
                    let effective_volume = if self.muted_videos.contains(&p.object) {
                        0.0
                    } else {
                        p.volume
                    };
                    self.start(
                        &p.object,
                        &p.src,
                        p.kind,
                        effective_volume,
                        p.options.clone(),
                        bytes,
                    );
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(sim_pos) = self.simulated_videos.get(&p.object).copied() {
                        let effective_end = p
                            .options
                            .clip_map(self.backend.duration_ms(&p.object))
                            .effective_end_ms();
                        if self.backend.is_video_decoding(&p.object) {
                            self.simulated_videos.remove(&p.object);
                            self.cued_sim_ends
                                .insert(p.object.clone(), (sim_pos, effective_end));
                        } else if effective_end.is_none() {
                            self.simulated_videos.remove(&p.object);
                            self.report_failure(&p.object, MediaFailure::LoadFailed, &mut inputs);
                        }
                    }
                }
                MediaFetch::Pending => self.pending.push(p),
                MediaFetch::Missing => {
                    log::warn!("Pending media missing for object {}: {}", p.object, p.src);
                    self.report_failure(&p.object, MediaFailure::LoadFailed, &mut inputs);
                }
            }
        }
        for (object, failure) in self.backend.take_failures() {
            if self.plays.contains_key(&object) && !ended.contains(&object) {
                self.report_failure(&object, failure, &mut inputs);
            }
        }
        self.signals(inputs)
    }

    /// Report each playing media object's current position as a runtime input.
    ///
    /// Reports every video with cues, as before, plus every audio or video with
    /// a trim end (the runtime ends the clip at that file time) or with removed
    /// parts (the runtime seeks over them). The web
    /// backend reads the real HTML element. On desktop the real decoder or
    /// sink position is used whenever it is available; the simulated clock is
    /// only the fallback for cued videos whose decoding failed. Call this next
    /// to [`MediaDriver::layout_videos`] every frame.
    pub fn media_time_inputs(&mut self, player: &Player<'_>, dt_ms: u64) -> Vec<Input> {
        #[cfg(target_arch = "wasm32")]
        let _ = dt_ms;
        let Some(slide) = player.current_slide() else {
            return Vec::new();
        };
        let tracked: Vec<(String, MediaOptions, bool)> = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
            .filter_map(|object| match &object.kind {
                ObjectKind::Video {
                    cues,
                    trim,
                    cuts,
                    fade_in_ms,
                    fade_out_ms,
                    ..
                } => {
                    let options = MediaOptions {
                        trim_start_ms: trim.as_ref().map_or(0, |t| t.start_ms),
                        trim_end_ms: trim.as_ref().and_then(|t| t.end_ms),
                        cuts: cuts.clone(),
                        fade_in_ms: *fade_in_ms,
                        fade_out_ms: *fade_out_ms,
                    };
                    let needs_time =
                        !cues.is_empty() || options.trim_end_ms.is_some() || options.has_cuts();
                    let has_fade = *fade_in_ms > 0 || *fade_out_ms > 0;
                    (needs_time || has_fade).then(|| (object.id.clone(), options, needs_time))
                }
                ObjectKind::Audio {
                    trim,
                    cuts,
                    fade_in_ms,
                    fade_out_ms,
                    ..
                } => {
                    let options = MediaOptions {
                        trim_start_ms: trim.as_ref().map_or(0, |t| t.start_ms),
                        trim_end_ms: trim.as_ref().and_then(|t| t.end_ms),
                        cuts: cuts.clone(),
                        fade_in_ms: *fade_in_ms,
                        fade_out_ms: *fade_out_ms,
                    };
                    let needs_time = options.trim_end_ms.is_some() || options.has_cuts();
                    let has_fade = *fade_in_ms > 0 || *fade_out_ms > 0;
                    (needs_time || has_fade).then(|| (object.id.clone(), options, needs_time))
                }
                _ => None,
            })
            .collect();
        let mut inputs = Vec::new();
        for (object, opts, needs_time) in tracked {
            if !player.is_media_playing(&object) {
                continue;
            }
            #[cfg(not(target_arch = "wasm32"))]
            let (position, sim_ended) = if video_has_cues(player, &object)
                && !self.backend.is_video_decoding(&object)
                && let Some(position) = self.simulated_videos.get_mut(&object)
            {
                // The simulated clock advances in clip time: a removed
                // part takes no time, so the file position jumps over it.
                let map = opts.clip_map(self.backend.duration_ms(&object));
                let clip_pos = map.file_to_clip_snapped_ms(*position).unwrap_or(0);
                let next_clip = clip_pos.saturating_add(dt_ms);
                *position = map
                    .clip_to_file_ms(next_clip)
                    .or_else(|| map.effective_end_ms())
                    .unwrap_or(*position);
                let pos = *position;
                let ended = opts.trim_end_ms.is_none()
                    && map.effective_end_ms().is_some_and(|end| pos >= end);
                (Some(pos), ended)
            } else {
                (self.backend.position_ms(&object), false)
            };
            #[cfg(target_arch = "wasm32")]
            let (position, sim_ended) = (self.backend.position_ms(&object), false);
            if let Some(position) = position {
                // On an untrimmed clip whose backend knows the file length,
                // a trailing cut shortens the effective end below `file_dur`.
                // End cleanly at `eff_end` instead of letting the runtime seek
                // to `file_dur` (which would decode/show a removed frame).
                let file_dur = self.backend.duration_ms(&object);
                let trailing_end = if !sim_ended && opts.trim_end_ms.is_none() {
                    file_dur.and_then(|dur| {
                        let eff_end = opts.clip_map(Some(dur)).effective_end_ms()?;
                        (eff_end < dur && position >= eff_end).then_some(eff_end)
                    })
                } else {
                    None
                };
                let report_pos = trailing_end.unwrap_or(position);
                if opts.fade_in_ms > 0 || opts.fade_out_ms > 0 {
                    let gain = opts.fade_gain(report_pos, file_dur);
                    self.backend.set_object_fade_gain(&object, gain);
                }
                if needs_time {
                    inputs.push(Input::MediaTime {
                        object: object.clone(),
                        at_ms: report_pos as f64,
                    });
                }
                if sim_ended || trailing_end.is_some() {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        self.simulated_videos.remove(&object);
                        self.cued_sim_ends.remove(&object);
                    }
                    self.live.remove(&object);
                    self.pending_seeks.remove(&object);
                    if let Some(eff_end) = trailing_end {
                        self.trailing_cut_ended.insert(object.clone(), eff_end);
                        self.backend.stop(&object);
                    } else if sim_ended {
                        // The simulated clock gets the same treatment as
                        // the real backend above: remember the effective
                        // end so the runtime's skip seek to the removed
                        // part's end (sent for the report at the cut start,
                        // which sits inside the part to a map built without
                        // a file length) is ignored instead of landing in
                        // `pending_seeks` and starting a replay at the end.
                        if let Some(eff_end) = opts.clip_map(file_dur).effective_end_ms() {
                            self.trailing_cut_ended.insert(object.clone(), eff_end);
                        }
                    }
                    inputs.push(Input::MediaEnded { object });
                }
            }
        }
        inputs
    }

    /// Set the learner's caption size and background choice (read from
    /// [`crate::PlayerFrame::caption_prefs`]); it reaches the DOM caption box on the
    /// next layout pass.
    pub fn set_caption_prefs(&mut self, prefs: coursecraft_course::CaptionPrefs) {
        self.caption_prefs = prefs;
    }

    /// Position the current slide's video elements over the slide, hiding videos
    /// whose object is not on screen (including those of slides left behind).
    pub fn layout_videos(&mut self, player: &Player<'_>, view: &SlideView) {
        self.layout_videos_with_visibility(player, view, false);
    }

    /// Position the current slide's video elements over the slide, or hide all
    /// laid-out videos when `hide_overlays` is true (e.g. behind the start
    /// gate, drawer, or ended card).
    pub fn layout_videos_with_visibility(
        &mut self,
        player: &Player<'_>,
        view: &SlideView,
        hide_overlays: bool,
    ) {
        self.layout_videos_with_cutouts(player, view, hide_overlays, &[]);
    }

    /// Position the current slide's video elements over the slide with chrome
    /// cutout rectangles, or hide all laid-out videos when `hide_overlays` is true.
    pub fn layout_videos_with_cutouts(
        &mut self,
        player: &Player<'_>,
        view: &SlideView,
        hide_overlays: bool,
        chrome_cutouts: &[[f32; 4]],
    ) {
        // A start gate, open drawer, or ended card needs the UI above every
        // DOM element, so all video elements hide while active.
        if hide_overlays || player.zoomed_object().is_some() {
            for vid in self.laid_out.drain() {
                self.backend.layout_video_clipped(
                    &vid,
                    coursecraft_playback::VideoOverlayLayout {
                        rect: None,
                        transform: coursecraft_playback::OverlayTransform::IDENTITY,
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
            return;
        }
        let transform = if player.lightbox_open() {
            view.lightbox_transform()
        } else {
            view.last_transform()
        };
        // One caption look for every video: the author style, the learner's
        // choice and the displayed slide height.
        if let Some(t) = view.last_transform() {
            let look = coursecraft_course::resolve_caption_style(
                &player.course().player.caption_style,
                self.caption_prefs,
                t.slide_rect().height(),
            );
            self.backend.set_caption_look(&caption_look(&look));
        }
        self.scratch_cutouts.clear();
        self.scratch_cutouts.extend_from_slice(chrome_cutouts);

        // HTML video sits above the canvas and can't follow a sliding slide, so it
        // stays hidden until the transition ends.
        let transitioning = view.transition_active();
        if let Some(open_vid) = player.video_window_object() {
            for vid in self.laid_out.drain() {
                if vid != open_vid {
                    self.backend.layout_video_clipped(
                        &vid,
                        coursecraft_playback::VideoOverlayLayout {
                            rect: None,
                            transform: coursecraft_playback::OverlayTransform::IDENTITY,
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
            }
            let win_transform = view.last_transform().filter(|_| !transitioning);
            let rect = win_transform
                .and_then(|t| crate::view::video_window_layout(player, t.slide_rect()))
                .map(|l| {
                    [
                        l.video.min.x,
                        l.video.min.y,
                        l.video.width(),
                        l.video.height(),
                    ]
                });
            let visible_clip = win_transform.map(|t| {
                let r = t.slide_rect();
                [r.min.x, r.min.y, r.width(), r.height()]
            });
            self.backend.layout_video_clipped(
                open_vid,
                coursecraft_playback::VideoOverlayLayout {
                    rect,
                    transform: coursecraft_playback::OverlayTransform::IDENTITY,
                    local_clip: None,
                    opacity: 1.0,
                    visible_clip,
                    cutouts: &self.scratch_cutouts,
                    caption_cutouts: &self.scratch_cutouts,
                    needs_still: false,
                    covered_by_dialog: false,
                    stretch: false,
                },
            );
            self.laid_out.insert(open_vid.to_owned());
            return;
        }
        let current = player.current_slide().map(collect_video_ids);
        let current = current.unwrap_or_default();
        let items = view.last_items();

        for gone in self.laid_out.difference(&current.iter().cloned().collect()) {
            self.backend.layout_video_clipped(
                gone,
                coursecraft_playback::VideoOverlayLayout {
                    rect: None,
                    transform: coursecraft_playback::OverlayTransform::IDENTITY,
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
        for vid in &current {
            let geom_and_vis = transform.filter(|_| !transitioning).and_then(|t| {
                items.iter().find_map(|item| match &item.hit {
                    Hit::Object(id)
                        if id == vid
                            && matches!(
                                item.visual,
                                Visual::Video {
                                    new_window: false,
                                    ..
                                }
                            ) =>
                    {
                        let g = crate::compose::overlay_screen_geometry(&t, item)?;
                        let use_axis_aligned_vis =
                            g.transform.is_identity() && item.group_anim.is_none();
                        let vis = if use_axis_aligned_vis {
                            crate::compose::overlay_visible_clip(&t, item)
                        } else {
                            g.visible_clip
                        };
                        Some((g, vis, use_axis_aligned_vis, item.stretch))
                    }
                    _ => None,
                })
            });
            let occ = view.slide_overlay_occlusion(vid);
            if occ.is_some_and(|o| o.covered_by_dialog) {
                self.backend.layout_video_clipped(
                    vid,
                    coursecraft_playback::VideoOverlayLayout {
                        rect: None,
                        transform: coursecraft_playback::OverlayTransform::IDENTITY,
                        local_clip: None,
                        opacity: 1.0,
                        visible_clip: None,
                        cutouts: &[],
                        caption_cutouts: &[],
                        needs_still: true,
                        covered_by_dialog: true,
                        stretch: false,
                    },
                );
            } else {
                self.scratch_cutouts.clear();
                self.scratch_cutouts.extend_from_slice(chrome_cutouts);
                if let Some(occ) = occ {
                    self.scratch_cutouts.extend(
                        occ.cutouts
                            .iter()
                            .filter(|r| r.is_finite() && r.is_positive())
                            .map(|r| [r.min.x, r.min.y, r.width(), r.height()]),
                    );
                }
                let needs_still = geom_and_vis.is_some_and(|(g, vis, _, _)| {
                    coursecraft_playback::overlay_clip::rects_intersect_any(
                        g.screen_bounds(),
                        Some(vis),
                        &self.scratch_cutouts,
                    )
                });
                let stretch = geom_and_vis.is_some_and(|(_, _, _, stretch)| stretch);
                let (rect, tx, local_clip, opacity, visible_clip) = match geom_and_vis {
                    Some((g, vis, use_axis_aligned_vis, _)) => (
                        Some(g.rect),
                        g.transform,
                        if use_axis_aligned_vis {
                            None
                        } else {
                            g.local_clip
                        },
                        g.opacity,
                        Some(vis),
                    ),
                    None => (
                        None,
                        coursecraft_playback::OverlayTransform::IDENTITY,
                        None,
                        1.0,
                        None,
                    ),
                };
                self.backend.layout_video_clipped(
                    vid,
                    coursecraft_playback::VideoOverlayLayout {
                        rect,
                        transform: tx,
                        local_clip,
                        opacity,
                        visible_clip,
                        cutouts: &self.scratch_cutouts,
                        caption_cutouts: chrome_cutouts,
                        needs_still,
                        covered_by_dialog: false,
                        stretch,
                    },
                );
            }
        }
        self.laid_out = current.into_iter().collect();
    }

    /// Shortest still-frame refresh interval (ms) across covered, playing,
    /// non-tainted web videos, or `None` when no periodic still refresh is needed.
    #[must_use]
    pub fn still_refresh_interval_ms(&self) -> Option<u32> {
        self.backend.still_refresh_interval_ms()
    }

    /// The caption to present for this frame, if any media object with captions
    /// is playing or paused and has active cue text.
    ///
    /// When a modal video window is open, only that video's captions are
    /// eligible so paused slide media behind it cannot override or leak over
    /// the overlay. Otherwise, video wins over audio and the first object in
    /// slide order wins. Video objects carry their screen rect so a DOM layer
    /// can place the text.
    pub fn caption_frame(
        &mut self,
        player: &Player<'_>,
        source: Option<&dyn MediaSource>,
        view: &SlideView,
    ) -> Option<CaptionFrame> {
        let slide = player.current_slide()?;
        let video_window = player.video_window_object();
        let mut chosen: Option<CaptionFrame> = None;
        for object in slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
        {
            if video_window.is_some_and(|open| object.id != open) {
                continue;
            }
            let (path, kind) = match &object.kind {
                ObjectKind::Audio {
                    captions: Some(path),
                    ..
                } => (path, MediaKind::Audio),
                ObjectKind::Video {
                    captions: Some(path),
                    ..
                } => (path, MediaKind::Video),
                _ => continue,
            };
            if !(player.is_media_playing(&object.id) || player.is_media_paused(&object.id)) {
                continue;
            }
            let Some(position) = self.backend.position_ms(&object.id) else {
                continue;
            };
            let Some(text) = self.captions.text_at(path, source, position) else {
                continue;
            };
            if text.is_empty() {
                continue;
            }
            let rect = if kind == MediaKind::Video {
                if video_window == Some(object.id.as_str()) {
                    view.last_transform()
                        .and_then(|t| crate::view::video_window_layout(player, t.slide_rect()))
                        .map(|l| l.video)
                } else {
                    video_screen_rect(view, player.lightbox_open(), &object.id)
                }
            } else {
                None
            };
            let candidate = CaptionFrame {
                object: object.id.clone(),
                text,
                kind,
                rect,
                dom: kind == MediaKind::Video && self.backend.shows_video_captions(),
            };
            match &chosen {
                None => chosen = Some(candidate),
                Some(current) if current.kind == MediaKind::Audio && kind == MediaKind::Video => {
                    chosen = Some(candidate);
                }
                _ => {}
            }
        }
        chosen
    }

    /// Milliseconds until the next caption cue boundary for any playing
    /// captioned media object, scaled by `player.speed()`.
    ///
    /// Returns `None` when `captions_on` is `false` or no playing captioned
    /// media has a loaded caption track with an upcoming cue change.
    #[must_use]
    pub fn next_caption_wake_ms(&self, player: &Player<'_>, captions_on: bool) -> Option<u32> {
        if !captions_on {
            return None;
        }
        let state = player.state();
        if !state.started || state.exited || state.player_paused || state.reviewing_from.is_some() {
            return None;
        }
        let slide = player.current_slide()?;
        let video_window = player.video_window_object();
        let speed = f64::from(player.speed().max(0.25));
        let mut best: Option<u32> = None;
        for object in slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
        {
            if video_window.is_some_and(|open| object.id != open) {
                continue;
            }
            let path = match &object.kind {
                ObjectKind::Audio {
                    captions: Some(path),
                    ..
                }
                | ObjectKind::Video {
                    captions: Some(path),
                    ..
                } => path,
                _ => continue,
            };
            if !player.is_media_playing(&object.id) {
                continue;
            }
            let Some((_, layer_id)) = slide.object(&object.id) else {
                continue;
            };
            let visible =
                layer_id.is_none_or(|lid| state.visible_layers.iter().any(|vl| vl == lid));
            if !visible {
                continue;
            }
            let Some(position) = self.backend.position_ms(&object.id) else {
                continue;
            };
            let Some(CaptionEntry::Ready(cues)) = self.captions.entries.get(path.as_str()) else {
                continue;
            };
            let Some(next_ms) = coursecraft_media::next_cue_change_ms(cues, position) else {
                continue;
            };
            // The wake is due when the learner reaches the change in clip
            // time: a removed part between here and it takes no time, so
            // the file-time gap overstates the wait.
            let map = find_media_options(player, &object.id)
                .clip_map(self.backend.duration_ms(&object.id));
            let clip_now = map.file_to_clip_snapped_ms(position).unwrap_or(position);
            let clip_next = map.file_to_clip_snapped_ms(next_ms).unwrap_or(next_ms);
            let media_delta = clip_next.saturating_sub(clip_now);
            let wall_ms = ((media_delta as f64) / speed)
                .ceil()
                .clamp(1.0, f64::from(u32::MAX)) as u32;
            best = Some(best.map_or(wall_ms, |cur| cur.min(wall_ms)));
        }
        best
    }

    /// Newest decoded frame for a video object via the backend. Never blocks.
    #[must_use]
    pub fn video_frame(&self, object: &str) -> Option<Arc<coursecraft_playback::VideoFrame>> {
        self.backend.video_frame(object)
    }

    /// Source that merges a byte source with live video frames for painting.
    #[must_use]
    pub fn as_media_source<'a>(&'a self, inner: &'a dyn MediaSource) -> PlaybackMediaSource<'a> {
        PlaybackMediaSource {
            inner,
            backend: &*self.backend,
        }
    }

    /// Show or clear the DOM caption box over a web video.
    ///
    /// This writes to the DOM only when the cue text changes, never every frame.
    pub fn present_captions(&mut self, frame: Option<&CaptionFrame>, on: bool) {
        let active = if on {
            frame.filter(|frame| frame.dom)
        } else {
            None
        };
        let object = active.map(|frame| frame.object.as_str());
        let text = active.map(|frame| frame.text.as_str());
        if self.shown_video.as_deref() != object {
            if let Some(old) = self.shown_video.take() {
                self.backend.show_caption(&old, None);
            }
            self.shown_text = None;
            if let Some(object) = object {
                self.backend.show_caption(object, text);
                self.shown_video = Some(object.to_owned());
                self.shown_text = text.map(str::to_owned);
            }
        } else if let Some(object) = object
            && self.shown_text.as_deref() != text
        {
            self.backend.show_caption(object, text);
            self.shown_text = text.map(str::to_owned);
        }
    }
}

/// The resolved caption look as the backend paints it.
#[must_use]
pub fn caption_look(
    look: &coursecraft_course::ResolvedCaption,
) -> coursecraft_playback::CaptionLook {
    coursecraft_playback::CaptionLook {
        font: look.font.clone(),
        font_px: look.font_px,
        text: look.text,
        background: look.background,
        background_alpha: look.background_alpha,
        top: look.top,
        padding_px: look.padding_px,
        radius_px: look.radius_px,
        margin_px: look.margin_px,
    }
}

fn video_screen_rect(view: &SlideView, lightbox_open: bool, object: &str) -> Option<Rect> {
    let transform = if lightbox_open {
        view.lightbox_transform()
    } else {
        view.last_transform()
    }?;
    view.last_items().iter().find_map(|item| match &item.hit {
        Hit::Object(id) if id == object && matches!(item.visual, Visual::Video { .. }) => {
            Some(transform.to_screen_rect(item.rect))
        }
        _ => None,
    })
}

/// Media source merging a byte source with live desktop video frames.
///
/// Hosts with a [`MediaDriver`] pass this (not the bare byte source) to the
/// slide view so [`Visual::Video`](crate::compose::Visual::Video) can draw the
/// current decoded frame.
pub struct PlaybackMediaSource<'a> {
    /// Byte source (images, captions).
    pub inner: &'a dyn MediaSource,
    /// Playback backend for video frames and positions.
    pub backend: &'a dyn MediaBackend,
}

impl MediaSource for PlaybackMediaSource<'_> {
    fn get(&self, src: &str) -> MediaFetch {
        self.inner.get(src)
    }
    fn video_frame(&self, object: &str) -> Option<Arc<coursecraft_playback::VideoFrame>> {
        self.backend.video_frame(object)
    }
    fn request_video_width(&self, object: &str, shown_px: f32) {
        self.backend.request_video_width(object, shown_px);
    }
    fn video_error(&self, object: &str) -> Option<&str> {
        self.backend.video_error(object)
    }
    fn media_position_ms(&self, object: &str) -> Option<u64> {
        self.backend.position_ms(object)
    }
    fn media_duration_ms(&self, object: &str) -> Option<u64> {
        self.backend.duration_ms(object)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player_frame::PlayerFrame;
    use coursecraft_course::Course;
    use coursecraft_logic::{Input, Player};
    use coursecraft_playback::NullBackend;
    use egui::{Rect, pos2, vec2};

    #[test]
    fn b07_layout_videos_with_visibility_hides_laid_out_videos() {
        let course = Course::from_json(
            r#"{
              "schema_version": 1,
              "id": "b07-video-overlay",
              "title": "B07",
              "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                  "id": "s1",
                  "title": "Slide",
                  "duration_ms": 5000,
                  "objects": [{
                    "id": "vid1",
                    "kind": { "type": "video", "src": "media/clip.mp4" },
                    "frame": { "x": 100.0, "y": 80.0, "w": 640.0, "h": 360.0 }
                  }]
                }]
              }]
            }"#,
        )
        .expect("valid course");
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);

        let ctx = egui::Context::default();
        let mut frame = PlayerFrame::new();
        let mut view = SlideView::new();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0))),
            ..Default::default()
        };
        let full = ctx.run_ui(raw, |ui| {
            let _ = frame.show(ui, &player, &mut view, None);
        });
        full.drop_without_applying_deltas();

        let backend = NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));

        driver.layout_videos_with_visibility(&player, &view, false);
        assert!(
            backend
                .recorded_calls()
                .iter()
                .any(|call| call.starts_with("layout_video:vid1:Some(")),
            "expected vid1 to be laid out when visible: {:?}",
            backend.recorded_calls()
        );

        driver.layout_videos_with_visibility(&player, &view, true);
        assert_eq!(
            backend.recorded_calls().last().map(String::as_str),
            Some("layout_video:vid1:None"),
            "expected vid1 to be hidden when overlays are hidden: {:?}",
            backend.recorded_calls()
        );
    }

    #[test]
    fn t7_layout_passes_the_resolved_caption_look_to_the_backend() {
        use coursecraft_course::{CaptionBackground, CaptionPrefs, CaptionSize};
        let mut course = Course::from_json(
            r#"{
              "schema_version": 1, "id": "t7-look", "title": "T7",
              "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
                "id": "s1", "title": "Slide", "duration_ms": 5000,
                "objects": [{ "id": "vid1",
                  "kind": { "type": "video", "src": "media/clip.mp4" },
                  "frame": { "x": 100.0, "y": 80.0, "w": 640.0, "h": 360.0 } }]
              }] }]
            }"#,
        )
        .expect("valid course");
        course.player.caption_style = coursecraft_course::CaptionStyle::sanitized(
            None,
            60,
            "#FFFFFF",
            "#000000",
            50,
            coursecraft_course::CaptionPosition::Top,
        );
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);
        let ctx = egui::Context::default();
        let mut frame = PlayerFrame::new();
        let mut view = SlideView::new();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0))),
            ..Default::default()
        };
        let full = ctx.run_ui(raw, |ui| {
            let _ = frame.show(ui, &player, &mut view, None);
        });
        full.drop_without_applying_deltas();
        let slide_h = view
            .last_transform()
            .expect("transform")
            .slide_rect()
            .height();

        let backend = NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
        driver.layout_videos_with_visibility(&player, &view, false);
        let expect = |size: f32, bg: f32| format!("caption_look:{size:.1}:top:{bg:.2}");
        let calls = backend.recorded_calls();
        assert!(
            calls.contains(&expect(slide_h * 0.06, 0.5)),
            "author size, position and opacity: {calls:?}"
        );

        driver.set_caption_prefs(CaptionPrefs {
            size: CaptionSize::Large,
            background: CaptionBackground::Solid,
        });
        driver.layout_videos_with_visibility(&player, &view, false);
        let calls = backend.recorded_calls();
        assert!(
            calls.contains(&expect(slide_h * 0.06 * 1.5, 1.0)),
            "learner size and background: {calls:?}"
        );
    }

    struct MapSource(std::collections::HashMap<String, Vec<u8>>);

    impl MediaSource for MapSource {
        fn get(&self, src: &str) -> MediaFetch {
            match self.0.get(src) {
                Some(bytes) => MediaFetch::Ready(Arc::from(bytes.as_slice())),
                None => MediaFetch::Missing,
            }
        }
    }

    #[test]
    fn m50_s3_captions_stay_visible_while_media_is_paused() {
        let course = Course::from_json(
            r#"{
              "schema_version": 1,
              "id": "m50-s3-paused-captions",
              "title": "Paused Captions",
              "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                  "id": "s1",
                  "title": "Slide",
                  "duration_ms": 5000,
                  "objects": [{
                    "id": "aud1",
                    "kind": {
                      "type": "audio",
                      "src": "media/narration.mp3",
                      "autoplay": true,
                      "captions": "media/narration.vtt"
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
                  }]
                }]
              }]
            }"#,
        )
        .expect("valid course");
        let mut files = std::collections::HashMap::new();
        files.insert(
            "media/narration.vtt".to_owned(),
            b"WEBVTT\n\n00:00.000 --> 00:04.000\nHello while paused\n".to_vec(),
        );
        files.insert("media/narration.mp3".to_owned(), vec![1, 2, 3]);
        let source = MapSource(files);
        let mut player = Player::new(&course).expect("player");
        let start_effects = player.handle(&Input::Start);
        let backend = NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
        let view = SlideView::new();

        driver.apply(&player, &start_effects, Some(&source));
        backend.set_position_ms("aud1", 1000);
        let playing = driver.caption_frame(&player, Some(&source), &view);
        assert_eq!(
            playing.as_ref().map(|c| c.text.as_str()),
            Some("Hello while paused")
        );

        let pause_effects = player.handle(&Input::PlayerPause);
        driver.apply(&player, &pause_effects, Some(&source));
        assert!(player.is_media_paused("aud1"));
        let paused = driver.caption_frame(&player, Some(&source), &view);
        assert_eq!(
            paused.as_ref().map(|c| c.text.as_str()),
            Some("Hello while paused")
        );
        assert!(
            driver.media_time_inputs(&player, 100).is_empty(),
            "paused media must not emit MediaTime inputs"
        );

        let resume_effects = player.handle(&Input::PlayerResume);
        driver.apply(&player, &resume_effects, Some(&source));
        let end_effects = player.handle(&Input::MediaEnded {
            object: "aud1".to_owned(),
        });
        driver.apply(&player, &end_effects, Some(&source));
        assert!(
            driver
                .caption_frame(&player, Some(&source), &view)
                .is_none(),
            "ended media must clear captions"
        );
    }

    #[test]
    fn m53_b24_lightbox_video_lays_out_with_lightbox_transform_and_hides_base_video() {
        let course = Course::from_json(
            r#"{
              "schema_version": 1,
              "id": "m53-b24-lightbox-video",
              "title": "B24",
              "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [
                  {
                    "id": "s1",
                    "title": "Base",
                    "duration_ms": 5000,
                    "objects": [
                      {
                        "id": "vid_base",
                        "kind": { "type": "video", "src": "media/base.mp4" },
                        "frame": { "x": 100.0, "y": 80.0, "w": 640.0, "h": 360.0 }
                      },
                      {
                        "id": "btn",
                        "kind": { "type": "button", "label": "Open" },
                        "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 40.0 }
                      }
                    ],
                    "triggers": [{
                      "when": { "event": "click", "object": "btn" },
                      "action": { "action": "lightbox_slide", "slide": "s2" }
                    }]
                  },
                  {
                    "id": "s2",
                    "title": "Lightbox",
                    "duration_ms": 5000,
                    "objects": [
                      {
                        "id": "vid_box",
                        "kind": { "type": "video", "src": "media/box.mp4" },
                        "frame": { "x": 100.0, "y": 80.0, "w": 640.0, "h": 360.0 }
                      }
                    ]
                  }
                ]
              }]
            }"#,
        )
        .expect("valid course");
        let mut player = Player::new(&course).expect("player");
        player.handle(&Input::Start);

        let ctx = egui::Context::default();
        let mut frame = PlayerFrame::new();
        let mut view = SlideView::new();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0))),
            ..Default::default()
        };
        let full = ctx.run_ui(raw.clone(), |ui| {
            let _ = frame.show(ui, &player, &mut view, None);
        });
        full.drop_without_applying_deltas();

        let backend = NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));

        driver.layout_videos_with_visibility(&player, &view, false);
        let base_rect = view
            .last_transform()
            .expect("base transform")
            .to_screen_rect(Rect::from_min_size(pos2(100.0, 80.0), vec2(640.0, 360.0)));
        let expected_base = format!(
            "layout_video:vid_base:Some([{:?}, {:?}, {:?}, {:?}])",
            base_rect.left(),
            base_rect.top(),
            base_rect.width(),
            base_rect.height()
        );
        assert!(
            backend
                .recorded_calls()
                .iter()
                .any(|call| call == &expected_base),
            "expected vid_base at base transform {expected_base}: {:?}",
            backend.recorded_calls()
        );

        player.handle(&Input::Click {
            object: "btn".to_owned(),
        });
        assert!(player.lightbox_open(), "expected lightbox to be open");

        let full = ctx.run_ui(raw, |ui| {
            let _ = frame.show(ui, &player, &mut view, None);
        });
        full.drop_without_applying_deltas();

        driver.layout_videos_with_visibility(&player, &view, false);
        let calls = backend.recorded_calls();
        assert!(
            calls
                .iter()
                .any(|call| call == "layout_video:vid_base:None"),
            "expected vid_base to be hidden while lightbox is open: {calls:?}"
        );
        let box_rect = view
            .lightbox_transform()
            .expect("lightbox transform")
            .to_screen_rect(Rect::from_min_size(pos2(100.0, 80.0), vec2(640.0, 360.0)));
        assert!(
            box_rect.width() < base_rect.width(),
            "lightbox video rect {box_rect:?} should be scaled down from base {base_rect:?}"
        );
        let expected_box = format!(
            "layout_video:vid_box:Some([{:?}, {:?}, {:?}, {:?}])",
            box_rect.left(),
            box_rect.top(),
            box_rect.width(),
            box_rect.height()
        );
        assert!(
            calls.iter().any(|call| call == &expected_box),
            "expected vid_box at lightbox transform {expected_box}: {calls:?}"
        );
    }

    fn m109_cut_course() -> Course {
        Course::from_json(
            r#"{
              "schema_version": 1,
              "id": "m109-s4-driver",
              "title": "M109 s4 driver",
              "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                  "id": "s1",
                  "title": "Slide",
                  "duration_ms": 20000,
                  "objects": [
                    {
                      "id": "cut",
                      "kind": {
                        "type": "audio",
                        "src": "media/cut.mp3",
                        "autoplay": true,
                        "cuts": [{ "start_ms": 3000, "end_ms": 5000 }]
                      },
                      "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
                    },
                    {
                      "id": "plain",
                      "kind": { "type": "audio", "src": "media/plain.mp3", "autoplay": true },
                      "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
                    }
                  ]
                }]
              }]
            }"#,
        )
        .expect("valid course")
    }

    #[test]
    fn m109_s4_driver_reports_cut_audio_time_and_seeks_over_the_removed_part() {
        let course = m109_cut_course();
        let mut player = Player::new(&course).expect("player");
        let backend = NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
        struct Ready;
        impl MediaSource for Ready {
            fn get(&self, _src: &str) -> MediaFetch {
                MediaFetch::Ready(Arc::from(&[1u8][..]))
            }
        }
        let effects = player.handle(&Input::Start);
        driver.apply(&player, &effects, Some(&Ready));
        // The backend transiently reports a position inside the removed
        // part (3000..5000); the plain clip's position reports nothing.
        backend.set_position_ms("cut", 3100);
        backend.set_position_ms("plain", 700);
        let inputs = driver.media_time_inputs(&player, 16);
        assert_eq!(
            inputs,
            vec![Input::MediaTime {
                object: "cut".to_owned(),
                at_ms: 3100.0,
            }],
            "a clip with cuts reports time even without a trim end or cues"
        );
        // The runtime answers with a seek to the end of the removed part,
        // and the driver passes that file position to the backend, so no
        // sound from the removed part is heard after the skip.
        let effects = player.handle(&inputs[0].clone());
        assert!(
            effects.contains(&Effect::MediaSeek {
                object: "cut".to_owned(),
                ms: 5000,
            }),
            "runtime seeks over the removed part: {effects:?}"
        );
        driver.apply(&player, &effects, Some(&Ready));
        assert!(
            backend
                .recorded_calls()
                .iter()
                .any(|call| call == "seek:cut:5000"),
            "backend seeked past the removed part: {:?}",
            backend.recorded_calls()
        );
    }

    #[test]
    fn m109_s4_driver_fade_gain_ramps_over_the_kept_clip_and_tolerates_hostile() {
        let options = MediaOptions {
            trim_start_ms: 1000,
            trim_end_ms: Some(11_000),
            cuts: vec![MediaCut {
                start_ms: 3000,
                end_ms: 5000,
            }],
            fade_in_ms: 2000,
            fade_out_ms: 2000,
        };
        // Kept clip: file 1000..11000 minus 3000..5000 = 8000 ms of clip time.
        let file_len = Some(20_000);
        assert_eq!(options.fade_gain(1000, file_len), 0.0);
        assert_eq!(options.fade_gain(2000, file_len), 0.5);
        // File 6000 is clip 4000: past the fade-in, gain is full.
        assert_eq!(options.fade_gain(6000, file_len), 1.0);
        // File 10500 is clip 7500 of 8000: 500 ms left of the 2000 ms fade-out.
        assert_eq!(options.fade_gain(10_500, file_len), 0.25);
        for hostile in [0, u64::MAX] {
            for len in [None, Some(0), Some(u64::MAX)] {
                let gain = options.fade_gain(hostile, len);
                assert!(
                    (0.0..=1.0).contains(&gain),
                    "gain {gain} at {hostile} len {len:?} must stay in range"
                );
            }
        }
    }

    #[test]
    fn m109_s4_captions_use_the_file_position_so_cuts_keep_them_aligned() {
        let course = Course::from_json(
            r#"{
              "schema_version": 1,
              "id": "m109-s4-captions",
              "title": "M109 s4 captions",
              "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                  "id": "s1",
                  "title": "Slide",
                  "duration_ms": 20000,
                  "objects": [{
                    "id": "aud1",
                    "kind": {
                      "type": "audio",
                      "src": "media/narration.mp3",
                      "autoplay": true,
                      "captions": "media/narration.vtt",
                      "cuts": [{ "start_ms": 3000, "end_ms": 5000 }]
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
                  }]
                }]
              }]
            }"#,
        )
        .expect("valid course");
        let mut files = std::collections::HashMap::new();
        files.insert(
            "media/narration.vtt".to_owned(),
            b"WEBVTT\n\n00:00.000 --> 00:03.000\nBefore the cut\n\n00:03.000 --> 00:05.000\nInside the removed part\n\n00:05.000 --> 00:08.000\nAfter the cut\n".to_vec(),
        );
        files.insert("media/narration.mp3".to_owned(), vec![1, 2, 3]);
        let source = MapSource(files);
        let mut player = Player::new(&course).expect("player");
        let start_effects = player.handle(&Input::Start);
        let backend = NullBackend::new();
        let mut driver = MediaDriver::new().with_backend(Box::new(backend.clone()));
        let view = SlideView::new();
        driver.apply(&player, &start_effects, Some(&source));

        // File position 6000 is after the removed part; the caption shown
        // is the one cueing from file time 5000, not a clip-time shift.
        backend.set_position_ms("aud1", 6000);
        let frame = driver.caption_frame(&player, Some(&source), &view);
        assert_eq!(
            frame.as_ref().map(|c| c.text.as_str()),
            Some("After the cut")
        );
        backend.set_position_ms("aud1", 1000);
        let frame = driver.caption_frame(&player, Some(&source), &view);
        assert_eq!(
            frame.as_ref().map(|c| c.text.as_str()),
            Some("Before the cut")
        );
    }

    #[test]
    fn m109_s4_trailing_cut_untrimmed_real_video_ends_at_cut_start_without_seeking_past_end() {
        struct DurationBackend {
            inner: NullBackend,
            duration: Option<u64>,
        }
        impl MediaBackend for DurationBackend {
            fn play(
                &mut self,
                object: &str,
                src: &str,
                kind: coursecraft_playback::MediaKind,
                bytes: Arc<[u8]>,
            ) {
                self.inner.play(object, src, kind, bytes);
            }
            fn pause(&mut self, object: &str) {
                self.inner.pause(object);
            }
            fn stop(&mut self, object: &str) {
                self.inner.stop(object);
            }
            fn stop_all(&mut self) {
                self.inner.stop_all();
            }
            fn seek(&mut self, object: &str, ms: u64) {
                self.inner.seek(object, ms);
            }
            fn set_volume(&mut self, volume: f32) {
                self.inner.set_volume(volume);
            }
            fn take_ended(&mut self) -> Vec<String> {
                self.inner.take_ended()
            }
            fn position_ms(&self, object: &str) -> Option<u64> {
                self.inner.position_ms(object)
            }
            fn duration_ms(&self, _object: &str) -> Option<u64> {
                self.duration
            }
            fn layout_video(&mut self, object: &str, rect: Option<[f32; 4]>) {
                self.inner.layout_video(object, rect);
            }
            fn is_video_decoding(&self, _object: &str) -> bool {
                true
            }
        }

        let course = Course::from_json(
            r#"{
              "schema_version": 1,
              "id": "m109-s4-trailing-real",
              "title": "Trailing cut real backend",
              "variables": [
                { "name": "cue_fired", "value": 0 },
                { "name": "ended", "value": 0 }
              ],
              "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                  "id": "s1",
                  "title": "Slide",
                  "duration_ms": 20000,
                  "objects": [{
                    "id": "vid",
                    "kind": {
                      "type": "video",
                      "src": "media/clip.mp4",
                      "autoplay": true,
                      "cuts": [{ "start_ms": 8000, "end_ms": 10000 }],
                      "cues": [{ "id": "near", "at_ms": 7990.0, "name": "Near" }]
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                  }],
                  "triggers": [
                    {
                      "when": { "event": "cue_reached", "object": "vid", "cue": "near" },
                      "action": { "action": "set_variable", "variable": "cue_fired", "value": 1 }
                    },
                    {
                      "when": { "event": "media_ends", "object": "vid" },
                      "action": { "action": "set_variable", "variable": "ended", "value": 1 }
                    }
                  ]
                }]
              }]
            }"#,
        )
        .expect("valid course");

        struct Ready;
        impl MediaSource for Ready {
            fn get(&self, _src: &str) -> MediaFetch {
                MediaFetch::Ready(Arc::from(&[1u8][..]))
            }
        }

        let inner = NullBackend::new();
        let backend = DurationBackend {
            inner: inner.clone(),
            duration: Some(10_000),
        };
        let mut player = Player::new(&course).expect("player");
        let mut driver = MediaDriver::new().with_backend(Box::new(backend));
        let start_fx = player.handle(&Input::Start);
        driver.apply(&player, &start_fx, Some(&Ready));

        inner.set_position_ms("vid", 8016);
        let inputs = driver.media_time_inputs(&player, 16);
        assert_eq!(
            inputs,
            vec![
                Input::MediaTime {
                    object: "vid".to_owned(),
                    at_ms: 8000.0,
                },
                Input::MediaEnded {
                    object: "vid".to_owned(),
                },
            ],
            "expected MediaTime(8000) followed by MediaEnded(vid)"
        );

        for input in &inputs {
            let fx = player.handle(input);
            driver.apply(&player, &fx, Some(&Ready));
        }

        assert_eq!(
            player.state().variables.get("cue_fired"),
            Some(&coursecraft_course::Value::Number(1.0)),
            "kept cue before trailing cut must fire"
        );
        assert_eq!(
            player.state().variables.get("ended"),
            Some(&coursecraft_course::Value::Number(1.0)),
            "video must end cleanly at trailing cut"
        );
        assert!(
            !inner.recorded_calls().iter().any(|c| c == "seek:vid:10000"),
            "must never seek backend into/past trailing cut: {:?}",
            inner.recorded_calls()
        );
    }
}
