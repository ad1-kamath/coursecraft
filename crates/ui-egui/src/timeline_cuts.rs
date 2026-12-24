//! Cutting a clip on its timeline bar (M109 s7): split lines and join
//! marks, selecting a part or a range of the clip, removing and
//! restoring parts, and dragging a removed part's edges. Every edit
//! goes through the `media.*` engine commands with the probed file
//! length, in file time; all conversions between slide time, clip time
//! and file time go through [`ClipMap`].
//!
//! The modifier for dragging a range across a bar is Alt: it has no
//! meaning on a timeline bar today (Shift extends the object selection
//! and Cmd/Ctrl toggles it), so the plain drag that moves a bar and the
//! edge drags that resize it are unchanged. It is listed in the
//! shortcuts help (`shortcuts.rs`).
//!
//! While a removed part's edge is dragged, only a marker and its time
//! are shown; the bar changes on release, as one undo step, and Escape
//! cancels. The slide timeline itself never moves other objects: the
//! engine follows the clip's own bar end only when it matched the
//! clip's end before the edit.

use super::{ActiveDragContext, CachedTimelineObject, format_timeline_ms};
use crate::Editor;
use coursecraft_course::{
    ClipMap, MAX_MEDIA_SPLITS, MAX_TRIM_MS, MIN_MEDIA_CUT_MS, MIN_MEDIA_KEPT_MS, MediaCut,
    MediaRange, Timing, Trim,
};
use egui::{CornerRadius, CursorIcon, FontId, Key, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde_json::{Value as Json, json};

/// How far inside a bar a mark may sit and still be offered: inside this
/// margin the bar's own resize handles (and the move area on short bars)
/// keep the pointer.
const MARK_EDGE_MARGIN_PX: f32 = 8.0;
/// Width of a join's and an edge handle's hit rect.
const MARK_HIT_WIDTH_PX: f32 = 12.0;
/// A trim grip is offered only on a bar at least this wide: inside both
/// ends there must be room for the grip, clear of the bar's own resize
/// handles, and still room in the middle to move the bar.
const TRIM_GRIP_MIN_BAR_WIDTH_PX: f32 = 48.0;
/// Distance from a bar end to the centre of the trim grip there.
const TRIM_GRIP_INSET_PX: f32 = 15.0;
/// Arrow-key step on a focused part, join or grip, in clip milliseconds.
pub(crate) const MEDIA_KEY_STEP_MS: u64 = 100;
/// Arrow-key step with Shift held (the larger step), in clip milliseconds.
pub(crate) const MEDIA_KEY_LARGE_STEP_MS: u64 = 1_000;
/// Repeats of a held arrow key within this time stay one undo step,
/// following the canvas nudge burst in `shortcuts.rs`.
const MEDIA_KEY_BURST_SECS: f64 = 1.0;

/// What part of a clip is selected on the timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaSelectionKind {
    /// One whole kept part of the clip.
    KeptPart,
    /// A range of the clip, in file time, chosen with Alt+drag or the
    /// Mark start / Mark end actions at the playhead.
    Range,
    /// One removed part (a cut), chosen by clicking its join.
    RemovedPart,
}

/// The selected part or range of one clip, in file time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaPartSelection {
    pub object_id: String,
    pub kind: MediaSelectionKind,
    pub start_file_ms: u64,
    pub end_file_ms: u64,
}

impl MediaPartSelection {
    fn len_ms(&self) -> u64 {
        self.end_file_ms.saturating_sub(self.start_file_ms)
    }

    fn is_removed(&self) -> bool {
        self.kind == MediaSelectionKind::RemovedPart
    }
}

/// Which edge of a removed part an edge drag moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaEdge {
    Start,
    End,
}

/// Active drag of one edge of a removed part. Only the marker and its
/// time are drawn while this runs; the move applies on release.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaEdgeDrag {
    pub object_id: String,
    /// The removed part as it was when the drag began.
    pub orig_removed: MediaCut,
    pub edge: MediaEdge,
    /// Pointer x at the press, for computing the signed delta and placing
    /// the marker while dragging.
    pub press_pointer_x: f32,
    /// Current edge position, in file time.
    pub current_file_ms: u64,
    /// Track geometry at the press, kept so the drag reads the same
    /// pointer positions even if the panel is laid out again mid-drag.
    pub track_x: f32,
    pub track_width: f32,
    pub duration_ms: u32,
    pub timing_start_ms: u32,
}

/// Active drag of one trim grip of a clip. Only the marker and its time
/// are drawn while this runs; the move applies on release as one
/// `media.set_trim` dispatch.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaTrimDrag {
    pub object_id: String,
    pub edge: MediaEdge,
    /// The trim as it was when the drag began.
    pub orig_trim: Option<Trim>,
    /// Clip-time position of the press, for the drag's delta.
    pub press_clip_ms: u64,
    /// Pointer x at the press, for the marker while dragging.
    pub press_pointer_x: f32,
    /// Current trim edge position, in file time.
    pub current_file_ms: u64,
    pub track_x: f32,
    pub track_width: f32,
    pub duration_ms: u32,
    pub timing_start_ms: u32,
}

/// What kind of media element holds keyboard focus on the timeline.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MediaFocusKind {
    /// One kept part, by its file-time start.
    Part { start_file_ms: u64 },
    /// The selected range of a clip.
    Range,
    /// One removed part (a join), by its file-time start.
    Join { start_file_ms: u64 },
    /// One edge grip of the selected removed part.
    Edge {
        removed_start_file_ms: u64,
        edge: MediaEdge,
    },
    /// One trim grip of the selected clip.
    Trim { edge: MediaEdge },
}

/// The media element holding keyboard focus on the timeline.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MediaFocusTarget {
    pub object_id: String,
    pub kind: MediaFocusKind,
}

/// The last arrow-key media edit: a held key's repeats within
/// [`MEDIA_KEY_BURST_SECS`] merge into one undo step, as canvas nudging does.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaKeyBurst {
    pub revision: u64,
    pub object_id: String,
    pub target: String,
    pub time: f64,
}

/// Active Alt+drag of a range across a clip's bar.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaRangeDrag {
    pub object_id: String,
    /// Anchor and current positions, in clip time.
    pub anchor_clip_ms: u64,
    pub current_clip_ms: u64,
    pub timing_start_ms: u32,
}

/// Everything the timeline needs to know about one audio/video object.
#[derive(Debug, Clone)]
pub(crate) struct MediaClipInfo {
    pub object_id: String,
    pub trim: Option<Trim>,
    pub cuts: Vec<MediaCut>,
    pub splits: Vec<u64>,
    pub timing: Timing,
    pub locked: bool,
    /// Probed file length in milliseconds, when known.
    pub file_ms: Option<u64>,
}

impl MediaClipInfo {
    pub(crate) fn clip_map(&self) -> ClipMap {
        ClipMap::new(self.trim, &self.cuts, self.file_ms)
    }

    fn base_params(&self, slide_id: &str) -> Json {
        let mut params = json!({
            "slide": slide_id,
            "object": self.object_id,
        });
        if let Some(file_ms) = self.file_ms {
            params["file_duration_ms"] = json!(file_ms);
        }
        params
    }
}

/// The probed length of `src`, from the editor's caches where it keeps
/// them, else probed now from the stored bytes (`None` when the file
/// cannot be read, as on the web).
pub(crate) fn probed_file_ms(editor: &Editor, is_video: bool, src: &str) -> Option<u64> {
    let kind = if is_video {
        coursecraft_playback::MediaKind::Video
    } else {
        coursecraft_playback::MediaKind::Audio
    };
    if is_video {
        let cached = editor
            .video_durations
            .lock()
            .ok()
            .and_then(|map| map.get(src).copied());
        if let Some(known) = cached {
            return known;
        }
        let bytes = editor.media_get(src)?;
        let ms = coursecraft_playback::media_duration_ms(kind, src, bytes);
        if let Ok(mut map) = editor.video_durations.lock() {
            map.insert(src.to_owned(), ms);
        }
        ms
    } else {
        // Audio lengths arrive with the waveform analysis the timeline
        // already runs; until then the clip map stays open-ended rather
        // than probing the file again every frame.
        editor.audio_durations.get(src).copied().flatten()
    }
}

/// The clip facts of `object_id` on the editor's current slide, if it is
/// an audio or video object.
pub(crate) fn clip_info(editor: &Editor, object_id: &str) -> Option<MediaClipInfo> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let (object, _) = slide.object(object_id)?;
    let (is_video, src, trim, cuts, splits) = match &object.kind {
        coursecraft_course::ObjectKind::Audio {
            src,
            trim,
            cuts,
            splits,
            ..
        } => (false, src.clone(), *trim, cuts.clone(), splits.clone()),
        coursecraft_course::ObjectKind::Video {
            src,
            trim,
            cuts,
            splits,
            ..
        } => (true, src.clone(), *trim, cuts.clone(), splits.clone()),
        _ => return None,
    };
    let file_ms = probed_file_ms(editor, is_video, &src);
    Some(MediaClipInfo {
        object_id: object.id.clone(),
        trim,
        cuts,
        splits,
        timing: object.timing,
        locked: object.locked,
        file_ms,
    })
}

/// Clip time for a slide-time `slide_ms` on `info`'s bar (the bar's
/// start is clip time 0), or `None` before the bar starts.
fn slide_ms_to_clip_ms(info: &MediaClipInfo, slide_ms: u32) -> Option<u64> {
    slide_ms.checked_sub(info.timing.start_ms).map(u64::from)
}

/// The one lock check every timeline media edit goes through: a locked
/// clip refuses Delete, edge and trim edits, Split, marks, Restore and
/// Remove alike. Selecting a part to look at it is not an edit and
/// stays allowed. Refusing a keyboard or drag edit names the lock in
/// the status line, with the header buttons' wording.
fn media_edit_locked(editor: &mut Editor, object_id: &str, restore: bool) -> bool {
    let locked = clip_info(editor, object_id).is_some_and(|info| info.locked);
    if locked {
        editor.set_status(if restore {
            tl!("Unlock the clip to restore it").to_owned()
        } else {
            tl!("Unlock the clip to cut it").to_owned()
        });
    }
    locked
}

/// Forget the media focus and part selection: selecting a cue or any
/// other timeline item takes the keyboard and Delete away from the
/// clip part that was focused before it.
pub(crate) fn clear_media_focus_and_selection(editor: &mut Editor) {
    let tl = &mut editor.ui.timeline;
    tl.media_selection = None;
    tl.media_focus = None;
    tl.media_focus_id = None;
    tl.media_key_burst = None;
}

/// Clip time for a slide-time position on `info`'s visible bar, or
/// `None` past the bar's end (or past the clip's own end, when that is
/// earlier): marks and Split may only act on what the bar shows, never
/// on the clip's hidden tail.
fn clip_ms_on_visible_bar(info: &MediaClipInfo, slide_ms: u32) -> Option<u64> {
    let clip_ms = slide_ms_to_clip_ms(info, slide_ms)?;
    if let Some(end_ms) = info.timing.end_ms
        && slide_ms > end_ms
    {
        return None;
    }
    if let Some(length_ms) = info.clip_map().clip_length_ms()
        && clip_ms > length_ms
    {
        return None;
    }
    Some(clip_ms)
}

/// Whether a stored mark (file time) still stands on `info`'s visible
/// bar: a mark placed before the bar shrank past it must not pair
/// with a fresh mark to select a range in the hidden tail.
fn file_ms_on_visible_bar(info: &MediaClipInfo, file_ms: u64) -> bool {
    let map = info.clip_map();
    let Some(clip_ms) = map
        .file_to_clip_ms(file_ms)
        .or_else(|| map.file_to_clip_snapped_ms(file_ms))
    else {
        return false;
    };
    match info.timing.end_ms {
        Some(end_ms) => {
            u64::from(info.timing.start_ms).saturating_add(clip_ms) <= u64::from(end_ms)
        }
        None => true,
    }
}

/// File time for a clip-time position, through the clip's map. Past the
/// end of a finite clip this gives the effective end.
fn file_ms_at_clip_ms(map: &ClipMap, clip_ms: u64) -> Option<u64> {
    if let Some(length_ms) = map.clip_length_ms()
        && clip_ms > length_ms
    {
        return map.effective_end_ms();
    }
    map.clip_to_file_ms(clip_ms)
}

/// Kept parts of `map` further subdivided at every split strictly inside a
/// kept part (sorted and deduplicated). Used for part selection, keyboard
/// navigation, and accessibility so splitting a clip makes each resulting
/// piece independently selectable and removable.
pub(crate) fn kept_parts_with_splits(map: &ClipMap, splits: &[u64]) -> Vec<MediaRange> {
    let mut sorted_splits: Vec<u64> = splits.to_vec();
    sorted_splits.sort_unstable();
    sorted_splits.dedup();
    let mut out = Vec::with_capacity(map.kept_parts().len().saturating_add(sorted_splits.len()));
    for &part in map.kept_parts() {
        let mut cursor = part.start_ms;
        for &split in &sorted_splits {
            if split > cursor && part.end_ms.is_none_or(|end| split < end) {
                out.push(MediaRange {
                    start_ms: cursor,
                    end_ms: Some(split),
                });
                cursor = split;
            }
        }
        out.push(MediaRange {
            start_ms: cursor,
            end_ms: part.end_ms,
        });
    }
    out
}

/// Signed millisecond delta from a pointer drag along the track, unclamped
/// and snapped to the timeline's 100 ms grid.
fn pointer_delta_ms(
    pointer_x: f32,
    press_pointer_x: f32,
    track_width: f32,
    duration_ms: u32,
) -> i64 {
    if !pointer_x.is_finite()
        || !press_pointer_x.is_finite()
        || !track_width.is_finite()
        || track_width <= 0.0
        || duration_ms == 0
    {
        return 0;
    }
    let raw =
        (f64::from(pointer_x - press_pointer_x) / f64::from(track_width)) * f64::from(duration_ms);
    if !raw.is_finite() {
        return 0;
    }
    let snapped = (raw / 100.0).round() * 100.0;
    if !snapped.is_finite() {
        return 0;
    }
    let bound = (i64::MAX / 2) as f64;
    snapped.clamp(-bound, bound) as i64
}

/// File time at a slide-time position on `info`'s bar.
fn file_ms_at_slide_ms(info: &MediaClipInfo, slide_ms: u32) -> Option<u64> {
    let clip_ms = slide_ms_to_clip_ms(info, slide_ms)?;
    file_ms_at_clip_ms(&info.clip_map(), clip_ms)
}

/// Format a millisecond value (either clock) for display, clamped so a
/// hostile time cannot overflow.
fn fmt_ms(ms: u64) -> String {
    format_timeline_ms(u32::try_from(ms.min(u64::from(u32::MAX))).unwrap_or(u32::MAX))
}

/// Announce an edit and the clip's new length through the status line,
/// the editor's announcement channel: after Split, Remove and Restore a
/// screen-reader user hears what happened and how long the clip now is.
fn announce_with_length(editor: &mut Editor, object_id: &str, what: String) {
    let length = clip_info(editor, object_id)
        .and_then(|info| info.clip_map().clip_length_ms())
        .map(fmt_ms);
    let message = match length {
        Some(length) => craft_i18n::fmt(
            tl!("{what}; clip length {length}"),
            &[("what", &what), ("length", &length)],
        ),
        None => craft_i18n::fmt(tl!("{what}; clip length unknown"), &[("what", &what)]),
    };
    editor.set_status(message);
}

/// The clip-time length a bar shows: its slide-time length, whatever the
/// clip's own length is (a bar may run past an open-ended clip's end).
fn displayed_clip_len_ms(info: &MediaClipInfo, duration_ms: u32) -> u64 {
    let end = info.timing.end_ms.unwrap_or(duration_ms).min(duration_ms);
    u64::from(end.saturating_sub(info.timing.start_ms))
}

/// Current file-time position of one trim edge: the trim start (0 with
/// no trim), or the trim end, else the effective end, else the file end,
/// else the file position at the bar's displayed end.
fn trim_edge_file_ms(info: &MediaClipInfo, edge: MediaEdge, duration_ms: u32) -> u64 {
    match edge {
        MediaEdge::Start => info.trim.map_or(0, |trim| trim.start_ms.min(MAX_TRIM_MS)),
        MediaEdge::End => {
            if let Some(end) = info.trim.and_then(|trim| trim.end_ms) {
                return end.min(MAX_TRIM_MS);
            }
            if let Some(end) = info.clip_map().effective_end_ms() {
                return end.min(MAX_TRIM_MS);
            }
            if let Some(file_ms) = info.file_ms {
                return file_ms.min(MAX_TRIM_MS);
            }
            info.clip_map()
                .clip_to_file_ms(displayed_clip_len_ms(info, duration_ms))
                .unwrap_or(0)
                .min(MAX_TRIM_MS)
        }
    }
}

/// Whether setting one trim edge to `wanted` (file time) leaves at least
/// one kept part and no kept part shorter than the minimum. The verdict
/// comes from [`ClipMap`] over the candidate trim, never from local
/// range arithmetic.
fn trim_candidate_valid(info: &MediaClipInfo, edge: MediaEdge, wanted: u64) -> bool {
    let mut trim = info.trim.unwrap_or(Trim {
        start_ms: 0,
        end_ms: None,
    });
    match edge {
        MediaEdge::Start => trim.start_ms = wanted,
        MediaEdge::End => trim.end_ms = Some(wanted),
    }
    if trim.end_ms.is_some_and(|end| end <= trim.start_ms) {
        return false;
    }
    let map = ClipMap::new(Some(trim), &info.cuts, info.file_ms);
    !map.kept_parts().is_empty()
        && map
            .kept_parts()
            .iter()
            .all(|part| part.len_ms().is_none_or(|len| len >= MIN_MEDIA_KEPT_MS))
}

/// Clamp a wanted trim edge (file time) to the nearest position the
/// candidate check accepts, stepping back toward the edge's current
/// position. Trimming past a removed part or back out over one is fine
/// (the map decides), past the file end stops at the end, and nothing
/// here can leave less than one kept part. Falls back to the current
/// edge when no nearby position is valid (a hostile course).
pub(crate) fn clamped_trim_file_ms(
    info: &MediaClipInfo,
    edge: MediaEdge,
    wanted: u64,
    duration_ms: u32,
) -> u64 {
    let orig = trim_edge_file_ms(info, edge, duration_ms);
    let mut value = wanted.min(MAX_TRIM_MS);
    if let Some(file_ms) = info.file_ms {
        value = match edge {
            MediaEdge::Start => value.min(file_ms),
            MediaEdge::End => value.min(file_ms),
        };
    }
    for _ in 0..10_000 {
        if trim_candidate_valid(info, edge, value) {
            return value;
        }
        if value == orig {
            break;
        }
        value = if value < orig {
            value.saturating_add(MIN_MEDIA_CUT_MS).min(orig)
        } else {
            value.saturating_sub(MIN_MEDIA_CUT_MS).max(orig)
        };
    }
    orig
}

/// The trim edge's new file-time position after moving it by a signed
/// clip-time delta. Forward moves (start later, end later past the
/// current end) go through a map widened on that side, so removed parts
/// take no clip time in either direction: crossing one in clip time
/// lands past it in file time. The result is clamped so it never
/// leaves nothing.
pub(crate) fn trim_file_after_delta_ms(
    info: &MediaClipInfo,
    edge: MediaEdge,
    delta_clip_ms: i64,
    duration_ms: u32,
) -> u64 {
    let map = info.clip_map();
    let wanted = match (edge, delta_clip_ms) {
        (MediaEdge::Start, delta) if delta >= 0 => map
            .clip_to_file_ms(u64::try_from(delta).unwrap_or(u64::MAX))
            .or_else(|| map.effective_end_ms())
            .or(info.file_ms),
        (MediaEdge::Start, delta) => {
            let expanded = ClipMap::new(
                Some(Trim {
                    start_ms: 0,
                    end_ms: info.trim.and_then(|trim| trim.end_ms),
                }),
                &info.cuts,
                info.file_ms,
            );
            let anchor = expanded
                .file_to_clip_ms(map.effective_start_ms())
                .or_else(|| expanded.file_to_clip_snapped_ms(map.effective_start_ms()))
                .unwrap_or(0);
            expanded.clip_to_file_ms(anchor.saturating_sub(delta.unsigned_abs()))
        }
        (MediaEdge::End, delta) if delta <= 0 => {
            let len = map
                .clip_length_ms()
                .unwrap_or_else(|| displayed_clip_len_ms(info, duration_ms));
            map.clip_to_file_ms(len.saturating_sub(delta.unsigned_abs()))
        }
        (MediaEdge::End, delta) => {
            let expanded = ClipMap::new(
                Some(Trim {
                    start_ms: 0,
                    end_ms: None,
                }),
                &info.cuts,
                info.file_ms,
            );
            let anchor_file = trim_edge_file_ms(info, MediaEdge::End, duration_ms);
            let anchor = expanded
                .file_to_clip_ms(anchor_file)
                .or_else(|| expanded.file_to_clip_snapped_ms(anchor_file))
                .unwrap_or(0);
            expanded
                .clip_to_file_ms(anchor.saturating_add(u64::try_from(delta).unwrap_or(0)))
                .or(info.file_ms)
        }
    };
    let wanted = wanted.unwrap_or_else(|| trim_edge_file_ms(info, edge, duration_ms));
    clamped_trim_file_ms(info, edge, wanted, duration_ms)
}

/// Apply one trim edge change through `media.set_trim` (one undo step,
/// dispatched once by the drag release or one key press). The engine
/// keeps the bar's left end where it is and follows its right end only
/// when it matched the clip's end before the edit.
fn apply_trim_change(
    editor: &mut Editor,
    object_id: &str,
    edge: MediaEdge,
    new_file_ms: u64,
) -> bool {
    if media_edit_locked(editor, object_id, false) {
        return false;
    }
    let Some(info) = clip_info(editor, object_id) else {
        return false;
    };
    let mut trim = info.trim.unwrap_or(Trim {
        start_ms: 0,
        end_ms: None,
    });
    match edge {
        MediaEdge::Start => trim.start_ms = new_file_ms.min(MAX_TRIM_MS),
        MediaEdge::End => trim.end_ms = Some(new_file_ms.min(MAX_TRIM_MS)),
    }
    if Some(trim) == info.trim {
        return false;
    }
    let slide_id = editor.selection.slide.clone();
    let mut params = info.base_params(&slide_id);
    params["trim"] = if trim.start_ms == 0 && trim.end_ms.is_none() {
        Json::Null
    } else {
        json!({ "start_ms": trim.start_ms, "end_ms": trim.end_ms })
    };
    editor.run("media.set_trim", params).is_some()
}

/// Whether a bar of this width may show trim grips.
fn trim_grips_fit(bar_width: f32) -> bool {
    bar_width.is_finite() && bar_width >= TRIM_GRIP_MIN_BAR_WIDTH_PX
}

/// The trim grip under `pos` for `object_id`, from last frame's layout.
pub(crate) fn trim_grip_at(editor: &Editor, object_id: &str, pos: egui::Pos2) -> Option<MediaEdge> {
    editor
        .ui
        .timeline
        .media_trim_grip_rects
        .iter()
        .find(|((oid, _), rect)| oid == object_id && rect.contains(pos))
        .map(|((_, edge), _)| *edge)
}

/// Begin a trim-grip drag at `pos` (the press that found the grip).
/// Returns true when a drag began.
pub(crate) fn begin_trim_drag(
    editor: &mut Editor,
    object_id: &str,
    edge: MediaEdge,
    pos: egui::Pos2,
    track_x: f32,
    track_width: f32,
    duration_ms: u32,
) -> bool {
    if media_edit_locked(editor, object_id, false) {
        return false;
    }
    let Some(info) = clip_info(editor, object_id) else {
        return false;
    };
    editor.ui.timeline.media_drag_revision = Some(editor.session.revision);
    editor.ui.timeline.media_trim_drag = Some(MediaTrimDrag {
        object_id: object_id.to_owned(),
        edge,
        orig_trim: info.trim,
        press_clip_ms: clip_ms_at_pointer_x(
            pos.x,
            track_x,
            track_width,
            duration_ms,
            info.timing.start_ms,
        ),
        press_pointer_x: pos.x,
        current_file_ms: trim_edge_file_ms(&info, edge, duration_ms),
        track_x,
        track_width,
        duration_ms,
        timing_start_ms: info.timing.start_ms,
    });
    true
}

/// Whether a running edge or trim drag has been overtaken by a course
/// change that did not come from the drag itself (undo, redo, another
/// command, a slide change): the drag captured the clip as it was, so
/// it must cancel and apply nothing on release. A drag begun with no
/// recorded revision (built directly in a test) adopts the current one.
fn media_drag_stale(editor: &mut Editor) -> bool {
    match editor.ui.timeline.media_drag_revision {
        Some(revision) => revision != editor.session.revision,
        None => {
            editor.ui.timeline.media_drag_revision = Some(editor.session.revision);
            false
        }
    }
}

/// Cancel a running edge or trim drag without applying anything.
fn cancel_media_drags(editor: &mut Editor) {
    editor.ui.timeline.media_edge_drag = None;
    editor.ui.timeline.media_trim_drag = None;
    editor.ui.timeline.media_drag_revision = None;
    editor.ui.timeline.media_drag_just_finished = true;
}

/// Feed a trim-grip drag: move only the marker, dispatch
/// `media.set_trim` once on release, and let Escape cancel.
pub(crate) fn handle_trim_drag(editor: &mut Editor, ui: &Ui) {
    if editor.ui.timeline.media_trim_drag.is_none() {
        return;
    }
    if media_drag_stale(editor) {
        cancel_media_drags(editor);
        return;
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        editor.ui.timeline.media_trim_drag = None;
        editor.ui.timeline.media_drag_revision = None;
        editor.ui.timeline.media_drag_just_finished = true;
        return;
    }
    let pointer = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
    let Some(drag) = editor.ui.timeline.media_trim_drag.clone() else {
        return;
    };
    if pointer.1 {
        if let Some(pos) = pointer.0
            && let Some(info) = clip_info(editor, &drag.object_id)
        {
            let delta = pointer_delta_ms(
                pos.x,
                drag.press_pointer_x,
                drag.track_width,
                drag.duration_ms,
            );
            let wanted = trim_file_after_delta_ms(&info, drag.edge, delta, drag.duration_ms);
            if let Some(live) = editor.ui.timeline.media_trim_drag.as_mut() {
                live.current_file_ms = wanted;
            }
        }
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        return;
    }
    editor.ui.timeline.media_trim_drag = None;
    editor.ui.timeline.media_drag_revision = None;
    editor.ui.timeline.media_drag_just_finished = true;
    apply_trim_change(editor, &drag.object_id, drag.edge, drag.current_file_ms);
}

/// The clip-time position a pointer x asks for on a track, through the
/// track geometry, snapped to the timeline's 100 ms grid like a bar drag.
fn clip_ms_at_pointer_x(
    pointer_x: f32,
    track_x: f32,
    track_width: f32,
    duration_ms: u32,
    timing_start_ms: u32,
) -> u64 {
    if !pointer_x.is_finite()
        || !track_x.is_finite()
        || !track_width.is_finite()
        || track_width <= 0.0
        || duration_ms == 0
    {
        return 0;
    }
    let fraction = ((pointer_x - track_x) / track_width).clamp(0.0, 1.0);
    let slide_ms = (fraction * duration_ms as f32)
        .round()
        .clamp(0.0, duration_ms as f32) as u64;
    let snapped_ms = ((slide_ms + 50) / 100 * 100).min(u64::from(duration_ms));
    snapped_ms.saturating_sub(u64::from(timing_start_ms))
}

/// Set the selected part, clearing any cue selection: one selection at
/// a time owns Delete. The part or join also takes keyboard focus, so
/// the arrow keys work on what was just picked.
fn set_selection(editor: &mut Editor, selection: MediaPartSelection) {
    editor.ui.timeline.cue_selected = None;
    editor.ui.timeline.slide_cue_selected = None;
    let kind = match selection.kind {
        MediaSelectionKind::KeptPart => MediaFocusKind::Part {
            start_file_ms: selection.start_file_ms,
        },
        MediaSelectionKind::Range => MediaFocusKind::Range,
        MediaSelectionKind::RemovedPart => MediaFocusKind::Join {
            start_file_ms: selection.start_file_ms,
        },
    };
    editor.ui.timeline.media_focus = Some(MediaFocusTarget {
        object_id: selection.object_id.clone(),
        kind,
    });
    editor.ui.timeline.media_key_burst = None;
    editor.ui.timeline.media_selection = Some(selection);
}

/// Forget the selected part and both marks of `object_id`.
pub(crate) fn clear_selection_for(editor: &mut Editor, object_id: &str) {
    let tl = &mut editor.ui.timeline;
    if tl
        .media_selection
        .as_ref()
        .is_some_and(|sel| sel.object_id == object_id)
    {
        tl.media_selection = None;
    }
    if tl
        .media_mark_start
        .as_ref()
        .is_some_and(|(id, _)| id == object_id)
    {
        tl.media_mark_start = None;
    }
    if tl
        .media_mark_end
        .as_ref()
        .is_some_and(|(id, _)| id == object_id)
    {
        tl.media_mark_end = None;
    }
    if tl
        .media_focus
        .as_ref()
        .is_some_and(|focus| focus.object_id == object_id)
    {
        tl.media_focus = None;
        tl.media_focus_id = None;
    }
}

/// The selected clip on this timeline: exactly one object selected, an
/// audio or video object shown in the timeline's cached rows.
fn selected_clip_info(editor: &Editor) -> Result<MediaClipInfo, String> {
    let Some(object_id) = editor.selection.object.clone() else {
        return Err(tl!("Select a clip first").to_owned());
    };
    if editor.selection.is_multi() {
        return Err(tl!("Select one clip").to_owned());
    }
    if !editor
        .ui
        .timeline
        .cached_objects
        .iter()
        .any(|object| object.id == object_id)
    {
        return Err(tl!("Select a clip on this timeline first").to_owned());
    }
    let Some(info) = clip_info(editor, &object_id) else {
        return Err(tl!("Select an audio or video clip first").to_owned());
    };
    if info.locked {
        return Err(tl!("Unlock the clip to cut it").to_owned());
    }
    Ok(info)
}

/// Whether the playhead can split `info`, and the file time it would
/// split at; otherwise the reason it cannot, for a disabled button.
pub(crate) fn split_at_playhead(editor: &Editor) -> Result<u64, String> {
    let info = selected_clip_info(editor)?;
    let map = info.clip_map();
    let playhead_ms = editor.ui.timeline.playhead_ms;
    let Some(clip_ms) = clip_ms_on_visible_bar(&info, playhead_ms) else {
        return Err(tl!("Move the playhead over the selected clip first").to_owned());
    };
    if clip_ms == 0 {
        return Err(tl!("Move the playhead inside the clip, not at its start").to_owned());
    }
    if let Some(length_ms) = map.clip_length_ms()
        && clip_ms >= length_ms
    {
        return Err(tl!("Move the playhead inside the clip, not at its end").to_owned());
    }
    let Some(file_ms) = file_ms_at_clip_ms(&map, clip_ms) else {
        return Err(tl!("Move the playhead over the selected clip first").to_owned());
    };
    if map.file_to_clip_ms(file_ms).is_none() {
        return Err(tl!("The playhead is in a removed part").to_owned());
    }
    let mut edges: Vec<u64> = vec![map.window_start_ms(), map.effective_start_ms()];
    if let Some(end_ms) = map.window_end_ms() {
        edges.push(end_ms);
    }
    if let Some(end_ms) = map.effective_end_ms() {
        edges.push(end_ms);
    }
    for cut in map.removed_parts() {
        edges.push(cut.start_ms);
        edges.push(cut.end_ms);
    }
    edges.extend(info.splits.iter().copied());
    for edge in &edges {
        if file_ms.abs_diff(*edge) < MIN_MEDIA_CUT_MS {
            return Err(craft_i18n::fmt(
                tl!("The playhead is too close to another mark at {edge}"),
                &[("edge", &edge.to_string())],
            ));
        }
    }
    if info.splits.len() >= MAX_MEDIA_SPLITS {
        return Err(tl!("This clip already has as many split points as allowed").to_owned());
    }
    Ok(file_ms)
}

/// Split the selected clip at the playhead (`media.split`, one undo step).
pub(crate) fn split_selected_at_playhead(editor: &mut Editor) -> bool {
    let Ok(file_ms) = split_at_playhead(editor) else {
        return false;
    };
    let Some(info) = editor
        .selection
        .object
        .clone()
        .and_then(|object_id| clip_info(editor, &object_id))
    else {
        return false;
    };
    if media_edit_locked(editor, &info.object_id, false) {
        return false;
    }
    let mut params = info.base_params(&editor.selection.slide.clone());
    params["at_ms"] = json!(file_ms);
    let applied = editor.run("media.split", params).is_some();
    if applied {
        let what = craft_i18n::fmt(tl!("Split at {time}"), &[("time", &fmt_ms(file_ms))]);
        announce_with_length(editor, &info.object_id, what);
    }
    applied
}

/// Why Remove cannot run, or `Ok(())` when it can.
pub(crate) fn remove_state(editor: &Editor) -> Result<(), String> {
    let Some(selection) = editor.ui.timeline.media_selection.as_ref() else {
        return Err(tl!("Select a part of a clip first").to_owned());
    };
    if selection.is_removed() {
        return Err(tl!("This part is already removed; Restore it instead").to_owned());
    }
    if selection.len_ms() < MIN_MEDIA_CUT_MS {
        return Err(tl!("The selected part is too short to remove").to_owned());
    }
    match clip_info(editor, &selection.object_id) {
        Some(info) if info.locked => Err(tl!("Unlock the clip to cut it").to_owned()),
        Some(_) => Ok(()),
        None => Err(tl!("Select a part of a clip first").to_owned()),
    }
}

/// Why Restore cannot run, or `Ok(())` when it can.
pub(crate) fn restore_state(editor: &Editor) -> Result<(), String> {
    let Some(selection) = editor.ui.timeline.media_selection.as_ref() else {
        return Err(tl!("Select a removed part first").to_owned());
    };
    if !selection.is_removed() {
        return Err(tl!("Select a removed part first").to_owned());
    }
    match clip_info(editor, &selection.object_id) {
        Some(info) if info.locked => Err(tl!("Unlock the clip to restore it").to_owned()),
        Some(_) => Ok(()),
        None => Err(tl!("Select a removed part first").to_owned()),
    }
}

fn run_cut(editor: &mut Editor, object_id: &str, start_file_ms: u64, end_file_ms: u64) -> bool {
    if media_edit_locked(editor, object_id, false) {
        return false;
    }
    let Some(info) = clip_info(editor, object_id) else {
        return false;
    };
    let slide_id = editor.selection.slide.clone();
    let mut params = info.base_params(&slide_id);
    params["start_ms"] = json!(start_file_ms.min(MAX_TRIM_MS));
    params["end_ms"] = json!(end_file_ms.min(MAX_TRIM_MS));
    editor.run("media.cut", params).is_some()
}

fn run_restore(editor: &mut Editor, object_id: &str, start_file_ms: u64, end_file_ms: u64) -> bool {
    if media_edit_locked(editor, object_id, true) {
        return false;
    }
    let Some(info) = clip_info(editor, object_id) else {
        return false;
    };
    let slide_id = editor.selection.slide.clone();
    let mut params = info.base_params(&slide_id);
    params["start_ms"] = json!(start_file_ms.min(MAX_TRIM_MS));
    params["end_ms"] = json!(end_file_ms.min(MAX_TRIM_MS));
    editor.run("media.restore", params).is_some()
}

/// Remove the selected kept part or range (`media.cut`). Returns true
/// when a part selection existed, so Delete never falls through to
/// deleting the object while one is selected: a selected removed part
/// is reported handled and left for Restore.
pub(crate) fn remove_selected_part(editor: &mut Editor) -> bool {
    let Some(selection) = editor.ui.timeline.media_selection.clone() else {
        return false;
    };
    if selection.is_removed() {
        return true;
    }
    if run_cut(
        editor,
        &selection.object_id,
        selection.start_file_ms,
        selection.end_file_ms,
    ) {
        announce_with_length(editor, &selection.object_id, tl!("Part removed").to_owned());
        clear_selection_for(editor, &selection.object_id);
    }
    true
}

/// Restore the selected removed part (`media.restore`).
pub(crate) fn restore_selected_part(editor: &mut Editor) -> bool {
    let Some(selection) = editor.ui.timeline.media_selection.clone() else {
        return false;
    };
    if !selection.is_removed() {
        return false;
    }
    if run_restore(
        editor,
        &selection.object_id,
        selection.start_file_ms,
        selection.end_file_ms,
    ) {
        announce_with_length(
            editor,
            &selection.object_id,
            tl!("Part restored").to_owned(),
        );
        clear_selection_for(editor, &selection.object_id);
    }
    true
}

/// Mark the playhead as the start (`start` true) or the end of a range
/// on the selected clip. When both marks stand on one clip, the range
/// between them becomes the selection.
pub(crate) fn mark_at_playhead(editor: &mut Editor, start: bool) -> bool {
    let Ok(info) = selected_clip_info(editor) else {
        return false;
    };
    let Some(clip_ms) = clip_ms_on_visible_bar(&info, editor.ui.timeline.playhead_ms) else {
        return false;
    };
    let Some(file_ms) = file_ms_at_clip_ms(&info.clip_map(), clip_ms) else {
        return false;
    };
    let object_id = info.object_id.clone();
    {
        let tl = &mut editor.ui.timeline;
        if start {
            tl.media_mark_start = Some((object_id.clone(), file_ms));
        } else {
            tl.media_mark_end = Some((object_id.clone(), file_ms));
        }
    }
    let (mark_start, mark_end) = (
        editor.ui.timeline.media_mark_start.clone(),
        editor.ui.timeline.media_mark_end.clone(),
    );
    if let (Some((start_id, start_file_ms)), Some((end_id, end_file_ms))) = (mark_start, mark_end)
        && start_id == object_id
        && end_id == object_id
        && start_file_ms < end_file_ms
        && file_ms_on_visible_bar(&info, start_file_ms)
        && file_ms_on_visible_bar(&info, end_file_ms)
    {
        set_selection(
            editor,
            MediaPartSelection {
                object_id,
                kind: MediaSelectionKind::Range,
                start_file_ms,
                end_file_ms,
            },
        );
    }
    true
}

/// Why Mark start / Mark end cannot run, or `Ok(())` when they can:
/// one clip selected on this timeline, playhead over it.
pub(crate) fn mark_state(editor: &Editor) -> Result<(), String> {
    let info = selected_clip_info(editor)?;
    if clip_ms_on_visible_bar(&info, editor.ui.timeline.playhead_ms).is_none() {
        return Err(tl!("Move the playhead over the selected clip first").to_owned());
    }
    Ok(())
}

/// The slide-time position of a video cue at fractional file time
/// `cue_file_ms`, or `None` when the cue falls outside the kept clip
/// (before the clip, inside a removed part, or past its end).
pub(crate) fn cue_slide_ms(info: &MediaClipInfo, cue_file_ms: f64) -> Option<u32> {
    let clip_ms = info.clip_map().file_to_clip_f64(cue_file_ms)?;
    let slide_ms = f64::from(info.timing.start_ms) + clip_ms;
    if !slide_ms.is_finite() || slide_ms < 0.0 {
        return None;
    }
    Some(slide_ms.round().clamp(0.0, f64::from(u32::MAX)) as u32)
}

/// Select the kept part of `object_id` under the pointer at `pos`.
/// Returns true when a part was selected.
#[allow(clippy::too_many_arguments)]
pub(crate) fn select_part_at_pointer(
    editor: &mut Editor,
    object_id: &str,
    pos: egui::Pos2,
    track_x: f32,
    track_width: f32,
    duration_ms: u32,
) -> bool {
    let Some(info) = clip_info(editor, object_id) else {
        return false;
    };
    let clip_ms = clip_ms_at_pointer_x(
        pos.x,
        track_x,
        track_width,
        duration_ms,
        info.timing.start_ms,
    );
    let map = info.clip_map();
    let Some(file_ms) = file_ms_at_clip_ms(&map, clip_ms) else {
        return false;
    };
    let parts = kept_parts_with_splits(&map, &info.splits);
    let Some(part) = parts
        .iter()
        .find(|part| part.start_ms <= file_ms && part.end_ms.is_none_or(|end| file_ms < end))
        .copied()
    else {
        return false;
    };
    // An open-ended last part ends where the bar ends (or at the
    // effective end when the bar runs past the clip).
    let fallback_end = file_ms_at_slide_ms(
        &info,
        info.timing.end_ms.unwrap_or(duration_ms).min(duration_ms),
    )
    .unwrap_or(file_ms);
    let end_file_ms = part.end_ms.unwrap_or(fallback_end).max(part.start_ms);
    set_selection(
        editor,
        MediaPartSelection {
            object_id: object_id.to_owned(),
            kind: MediaSelectionKind::KeptPart,
            start_file_ms: part.start_ms,
            end_file_ms,
        },
    );
    true
}

/// Select the removed part starting at `start_file_ms` on `object_id`.
pub(crate) fn select_removed_part(editor: &mut Editor, object_id: &str, removed: MediaCut) {
    set_selection(
        editor,
        MediaPartSelection {
            object_id: object_id.to_owned(),
            kind: MediaSelectionKind::RemovedPart,
            start_file_ms: removed.start_ms,
            end_file_ms: removed.end_ms,
        },
    );
}

/// The removed part whose join hit rect holds `pos`, from last frame's
/// layout, if this bar has one there.
pub(crate) fn join_at(editor: &Editor, object_id: &str, pos: egui::Pos2) -> Option<MediaCut> {
    let start_file_ms = editor
        .ui
        .timeline
        .media_join_rects
        .iter()
        .find(|((oid, _), rect)| oid == object_id && rect.contains(pos))
        .map(|((_, start_file_ms), _)| *start_file_ms)?;
    let info = clip_info(editor, object_id)?;
    info.clip_map()
        .removed_parts()
        .iter()
        .find(|cut| cut.start_ms == start_file_ms)
        .copied()
}

/// The stored removed part at `join`'s start, from the clip's own cuts
/// as the map merged them.
fn removed_part_at(info: &MediaClipInfo, start_file_ms: u64) -> Option<MediaCut> {
    info.clip_map()
        .removed_parts()
        .iter()
        .find(|cut| cut.start_ms == start_file_ms)
        .copied()
}

/// The edge handle under `pos` for the selected removed part of
/// `object_id`, from last frame's layout.
pub(crate) fn edge_handle_at(
    editor: &Editor,
    object_id: &str,
    pos: egui::Pos2,
) -> Option<MediaEdge> {
    editor
        .ui
        .timeline
        .media_edge_handle_rects
        .iter()
        .find(|((oid, _, _), rect)| oid == object_id && rect.contains(pos))
        .map(|((_, _, edge), _)| *edge)
}

/// Begin an Alt+drag of a range across `object_id`'s bar at `pos`
/// (the press that found the bar). Returns true when a drag began.
pub(crate) fn begin_range_drag(
    editor: &mut Editor,
    object_id: &str,
    pos: egui::Pos2,
    track_x: f32,
    track_width: f32,
    duration_ms: u32,
) -> bool {
    let Some(info) = clip_info(editor, object_id) else {
        return false;
    };
    let clip_ms = clip_ms_at_pointer_x(
        pos.x,
        track_x,
        track_width,
        duration_ms,
        info.timing.start_ms,
    );
    editor.ui.timeline.media_range_drag = Some(MediaRangeDrag {
        object_id: object_id.to_owned(),
        anchor_clip_ms: clip_ms,
        current_clip_ms: clip_ms,
        timing_start_ms: info.timing.start_ms,
    });
    if let Some(file_ms) = file_ms_at_clip_ms(&info.clip_map(), clip_ms) {
        set_selection(
            editor,
            MediaPartSelection {
                object_id: object_id.to_owned(),
                kind: MediaSelectionKind::Range,
                start_file_ms: file_ms,
                end_file_ms: file_ms,
            },
        );
    }
    true
}

/// Feed an Alt+drag across a clip's bar: update the range selection,
/// apply nothing until release, and let Escape cancel.
pub(crate) fn handle_range_drag(editor: &mut Editor, ui: &Ui, ctx: &ActiveDragContext<'_>) {
    if editor.ui.timeline.media_range_drag.is_none() {
        return;
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        editor.ui.timeline.media_range_drag = None;
        editor.ui.timeline.media_selection = None;
        editor.ui.timeline.media_drag_just_finished = true;
        return;
    }
    let pointer = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
    let Some(drag) = editor.ui.timeline.media_range_drag.clone() else {
        return;
    };
    if pointer.1 {
        if let Some(pos) = pointer.0 {
            let current_clip_ms = clip_ms_at_pointer_x(
                pos.x,
                ctx.track_x,
                ctx.track_width,
                ctx.duration_ms,
                drag.timing_start_ms,
            );
            if let Some(mut live) = editor.ui.timeline.media_range_drag.clone() {
                live.current_clip_ms = current_clip_ms;
                editor.ui.timeline.media_range_drag = Some(live);
            }
            if let Some(info) = clip_info(editor, &drag.object_id) {
                let map = info.clip_map();
                if let (Some(anchor_file), Some(current_file)) = (
                    file_ms_at_clip_ms(&map, drag.anchor_clip_ms),
                    file_ms_at_clip_ms(&map, current_clip_ms),
                ) {
                    let (start_file_ms, end_file_ms) =
                        (anchor_file.min(current_file), anchor_file.max(current_file));
                    editor.ui.timeline.media_selection = Some(MediaPartSelection {
                        object_id: drag.object_id.clone(),
                        kind: MediaSelectionKind::Range,
                        start_file_ms,
                        end_file_ms,
                    });
                    editor.ui.timeline.media_focus = Some(MediaFocusTarget {
                        object_id: drag.object_id.clone(),
                        kind: MediaFocusKind::Range,
                    });
                }
            }
        }
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    } else {
        editor.ui.timeline.media_range_drag = None;
        editor.ui.timeline.media_drag_just_finished = true;
    }
}

/// Begin an edge drag of the selected removed part at `pos` (the press
/// that found the handle). Returns true when a drag began.
pub(crate) fn begin_edge_drag(
    editor: &mut Editor,
    object_id: &str,
    edge: MediaEdge,
    pos: egui::Pos2,
    track_x: f32,
    track_width: f32,
    duration_ms: u32,
) -> bool {
    let Some(selection) = editor.ui.timeline.media_selection.clone() else {
        return false;
    };
    if selection.object_id != object_id || !selection.is_removed() {
        return false;
    }
    if media_edit_locked(editor, object_id, false) {
        return false;
    }
    let Some(info) = clip_info(editor, object_id) else {
        return false;
    };
    let Some(removed) = removed_part_at(&info, selection.start_file_ms) else {
        return false;
    };
    editor.ui.timeline.media_drag_revision = Some(editor.session.revision);
    editor.ui.timeline.media_edge_drag = Some(MediaEdgeDrag {
        object_id: object_id.to_owned(),
        orig_removed: removed,
        edge,
        press_pointer_x: pos.x,
        current_file_ms: match edge {
            MediaEdge::Start => removed.start_ms,
            MediaEdge::End => removed.end_ms,
        },
        track_x,
        track_width,
        duration_ms,
        timing_start_ms: info.timing.start_ms,
    });
    true
}

/// Clamp an edge's new file position between its neighbours: the
/// previous removed part's end (or the trim window's start) and one
/// minimum cut from the other edge (or the next removed part's start,
/// or the trim window's end). The window bounds the edges that are
/// also the clip's start or end, never the effective start or end:
/// those move with the cut itself, so bounding by them would restore
/// the removed media on the far side of the cut.
fn clamped_edge_file_ms(
    info: &MediaClipInfo,
    removed: MediaCut,
    edge: MediaEdge,
    wanted: u64,
) -> u64 {
    let map = info.clip_map();
    match edge {
        MediaEdge::Start => {
            let prev_end = map
                .removed_parts()
                .iter()
                .filter(|cut| cut.end_ms <= removed.start_ms)
                .map(|cut| cut.end_ms)
                .max();
            let hi = removed.end_ms.saturating_sub(MIN_MEDIA_CUT_MS);
            let window_start = map.window_start_ms();
            let can_touch_window_start = prev_end.is_none()
                && map
                    .kept_parts()
                    .iter()
                    .any(|part| part.start_ms >= removed.end_ms);
            if can_touch_window_start {
                if window_start > hi {
                    return removed.start_ms;
                }
                let min_kept_edge = window_start.saturating_add(MIN_MEDIA_KEPT_MS);
                if wanted <= window_start {
                    return window_start;
                }
                if wanted < min_kept_edge {
                    return if min_kept_edge <= hi
                        && wanted.saturating_sub(window_start) >= MIN_MEDIA_KEPT_MS / 2
                    {
                        min_kept_edge
                    } else {
                        window_start
                    };
                }
                if min_kept_edge > hi {
                    return window_start;
                }
                return wanted.clamp(min_kept_edge, hi);
            }
            let lo = prev_end
                .unwrap_or(window_start)
                .saturating_add(MIN_MEDIA_KEPT_MS);
            if lo > hi {
                return removed.start_ms;
            }
            wanted.clamp(lo, hi)
        }
        MediaEdge::End => {
            let next_start = map
                .removed_parts()
                .iter()
                .filter(|cut| cut.start_ms >= removed.end_ms)
                .map(|cut| cut.start_ms)
                .min();
            let lo = removed
                .start_ms
                .saturating_add(MIN_MEDIA_CUT_MS)
                .max(map.window_start_ms().saturating_add(MIN_MEDIA_CUT_MS));
            let can_touch_window_end = next_start.is_none()
                && map
                    .kept_parts()
                    .iter()
                    .any(|part| part.end_ms.is_some_and(|end| end <= removed.start_ms));
            if let Some(window_end) = map.window_end_ms()
                && can_touch_window_end
            {
                if lo > window_end {
                    return removed.end_ms;
                }
                let max_kept_edge = window_end.saturating_sub(MIN_MEDIA_KEPT_MS);
                if wanted >= window_end {
                    return window_end;
                }
                if wanted > max_kept_edge {
                    return if lo <= max_kept_edge
                        && window_end.saturating_sub(wanted) >= MIN_MEDIA_KEPT_MS / 2
                    {
                        max_kept_edge
                    } else {
                        window_end
                    };
                }
                if lo > max_kept_edge {
                    return window_end;
                }
                return wanted.clamp(lo, max_kept_edge);
            }
            let hi = match next_start.or_else(|| map.window_end_ms()) {
                Some(bound) => bound.saturating_sub(MIN_MEDIA_KEPT_MS),
                None => wanted.max(removed.end_ms),
            };
            if lo > hi {
                return removed.end_ms;
            }
            wanted.clamp(lo, hi)
        }
    }
}

/// Feed an edge drag: move only the marker, apply on release as one
/// undo step, and let Escape cancel without touching the course.
pub(crate) fn handle_edge_drag(editor: &mut Editor, ui: &Ui) {
    if editor.ui.timeline.media_edge_drag.is_none() {
        return;
    }
    if media_drag_stale(editor) {
        cancel_media_drags(editor);
        return;
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        editor.ui.timeline.media_edge_drag = None;
        editor.ui.timeline.media_drag_revision = None;
        editor.ui.timeline.media_drag_just_finished = true;
        return;
    }
    let pointer = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
    let Some(drag) = editor.ui.timeline.media_edge_drag.clone() else {
        return;
    };
    if pointer.1 {
        if let Some(pos) = pointer.0
            && let Some(info) = clip_info(editor, &drag.object_id)
        {
            let map = info.clip_map();
            let delta = pointer_delta_ms(
                pos.x,
                drag.press_pointer_x,
                drag.track_width,
                drag.duration_ms,
            );
            let join_clip = map
                .file_to_clip_ms(drag.orig_removed.end_ms)
                .or_else(|| map.file_to_clip_snapped_ms(drag.orig_removed.start_ms))
                .unwrap_or(0);
            let wanted = match (drag.edge, delta) {
                // Dragging Start right shrinks the removed part linearly inside it.
                (MediaEdge::Start, d) if d >= 0 => {
                    drag.orig_removed.start_ms.saturating_add(d.unsigned_abs())
                }
                // Dragging Start left from the trim window start stays there
                // instead of snapping across the cut via ClipMap.
                (MediaEdge::Start, _) if drag.orig_removed.start_ms <= map.window_start_ms() => {
                    map.window_start_ms()
                }
                // Dragging Start left expands into the kept part before the join via ClipMap.
                (MediaEdge::Start, d) => {
                    let target_clip = join_clip.saturating_sub(d.unsigned_abs());
                    file_ms_at_clip_ms(&map, target_clip).unwrap_or_else(|| {
                        drag.orig_removed.start_ms.saturating_sub(d.unsigned_abs())
                    })
                }
                // Dragging End left shrinks the removed part linearly inside it.
                (MediaEdge::End, d) if d <= 0 => {
                    drag.orig_removed.end_ms.saturating_sub(d.unsigned_abs())
                }
                // Dragging End right from the trim window end stays there
                // instead of snapping across the cut via ClipMap.
                (MediaEdge::End, _)
                    if map
                        .window_end_ms()
                        .is_some_and(|end| drag.orig_removed.end_ms >= end) =>
                {
                    map.window_end_ms().unwrap_or(drag.orig_removed.end_ms)
                }
                // Dragging End right expands into the kept part after the join via ClipMap.
                (MediaEdge::End, d) => {
                    let target_clip = join_clip.saturating_add(d.unsigned_abs());
                    file_ms_at_clip_ms(&map, target_clip).unwrap_or_else(|| {
                        drag.orig_removed.end_ms.saturating_add(d.unsigned_abs())
                    })
                }
            };
            let clamped = clamped_edge_file_ms(&info, drag.orig_removed, drag.edge, wanted);
            if let Some(live) = editor.ui.timeline.media_edge_drag.as_mut() {
                live.current_file_ms = clamped;
            }
        }
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        return;
    }
    // Released: apply the new edge as one undo step.
    editor.ui.timeline.media_edge_drag = None;
    editor.ui.timeline.media_drag_revision = None;
    editor.ui.timeline.media_drag_just_finished = true;
    let new_removed = match drag.edge {
        MediaEdge::Start => MediaCut {
            start_ms: drag.current_file_ms,
            end_ms: drag.orig_removed.end_ms,
        },
        MediaEdge::End => MediaCut {
            start_ms: drag.orig_removed.start_ms,
            end_ms: drag.current_file_ms,
        },
    };
    if new_removed == drag.orig_removed || new_removed.end_ms <= new_removed.start_ms {
        return;
    }
    apply_edge_change(editor, &drag.object_id, drag.orig_removed, new_removed);
}

/// Apply a removed part's new range through `media.set_cut` using its
/// visible index in `ClipMap::removed_parts()` (merged inside the trim
/// window). When `orig_removed` is no longer in `removed_parts()` (e.g.
/// an undo moved the course under this edit), returns `false` without
/// applying stale edits.
fn apply_edge_change(
    editor: &mut Editor,
    object_id: &str,
    orig_removed: MediaCut,
    new_removed: MediaCut,
) -> bool {
    if media_edit_locked(editor, object_id, false) {
        return false;
    }
    let Some(info) = clip_info(editor, object_id) else {
        return false;
    };
    let slide_id = editor.selection.slide.clone();
    let Some(index) =
        info.clip_map().removed_parts().iter().position(|cut| {
            cut.start_ms == orig_removed.start_ms && cut.end_ms == orig_removed.end_ms
        })
    else {
        return false;
    };
    let mut params = info.base_params(&slide_id);
    params["index"] = json!(index);
    params["start_ms"] = json!(new_removed.start_ms);
    params["end_ms"] = json!(new_removed.end_ms);
    let applied = editor.run("media.set_cut", params).is_some();
    if applied {
        set_selection(
            editor,
            MediaPartSelection {
                object_id: object_id.to_owned(),
                kind: MediaSelectionKind::RemovedPart,
                start_file_ms: new_removed.start_ms,
                end_file_ms: new_removed.end_ms,
            },
        );
    }
    applied
}

/// The focusable media elements of one clip in clip order: kept parts
/// and joins interleaved by file time, a selected removed part's edge
/// grips after its join, then the selected range, then (on a wide
/// enough bar) the trim grips.
fn media_focus_sequence(editor: &Editor, object_id: &str) -> Vec<MediaFocusTarget> {
    let Some(info) = clip_info(editor, object_id) else {
        return Vec::new();
    };
    let map = info.clip_map();
    let selection = editor.ui.timeline.media_selection.clone();
    let mut entries: Vec<(u64, usize, MediaFocusTarget)> = Vec::new();
    let mut order = 0usize;
    for part in kept_parts_with_splits(&map, &info.splits) {
        entries.push((
            part.start_ms,
            order,
            MediaFocusTarget {
                object_id: object_id.to_owned(),
                kind: MediaFocusKind::Part {
                    start_file_ms: part.start_ms,
                },
            },
        ));
        order += 1;
    }
    for cut in map.removed_parts() {
        entries.push((
            cut.start_ms,
            order,
            MediaFocusTarget {
                object_id: object_id.to_owned(),
                kind: MediaFocusKind::Join {
                    start_file_ms: cut.start_ms,
                },
            },
        ));
        order += 1;
        let is_selected = selection.as_ref().is_some_and(|sel| {
            sel.is_removed() && sel.start_file_ms == cut.start_ms && sel.end_file_ms == cut.end_ms
        });
        if is_selected && !info.locked {
            for edge in [MediaEdge::Start, MediaEdge::End] {
                entries.push((
                    cut.start_ms,
                    order,
                    MediaFocusTarget {
                        object_id: object_id.to_owned(),
                        kind: MediaFocusKind::Edge {
                            removed_start_file_ms: cut.start_ms,
                            edge,
                        },
                    },
                ));
                order += 1;
            }
        }
    }
    entries.sort_by_key(|(start, order, _)| (*start, *order));
    let mut sequence: Vec<MediaFocusTarget> =
        entries.into_iter().map(|(_, _, target)| target).collect();
    if selection
        .as_ref()
        .is_some_and(|sel| sel.object_id == object_id && sel.kind == MediaSelectionKind::Range)
    {
        sequence.push(MediaFocusTarget {
            object_id: object_id.to_owned(),
            kind: MediaFocusKind::Range,
        });
    }
    let single_selected =
        editor.selection.object.as_deref() == Some(object_id) && !editor.selection.is_multi();
    let bar_fits = editor
        .ui
        .timeline
        .object_bar_rects
        .get(object_id)
        .is_some_and(|rect| trim_grips_fit(rect.width()));
    if single_selected && !info.locked && bar_fits {
        for edge in [MediaEdge::Start, MediaEdge::End] {
            sequence.push(MediaFocusTarget {
                object_id: object_id.to_owned(),
                kind: MediaFocusKind::Trim { edge },
            });
        }
    }
    sequence
}

/// Move keyboard focus to `target`, selecting its object and part so
/// the arrow keys and Delete act on what is focused.
fn move_media_focus_to(editor: &mut Editor, target: &MediaFocusTarget) {
    editor.ui.timeline.media_focus = Some(target.clone());
    editor.ui.timeline.media_key_burst = None;
    if !editor.selection.contains(&target.object_id) {
        let objects = editor.ui.timeline.cached_objects.clone();
        super::select_timeline_row(editor, &objects, &target.object_id, egui::Modifiers::NONE);
    }
    let object_id = target.object_id.clone();
    match &target.kind {
        MediaFocusKind::Part { start_file_ms } => {
            if let Some(info) = clip_info(editor, &object_id)
                && let Some(part) = kept_parts_with_splits(&info.clip_map(), &info.splits)
                    .into_iter()
                    .find(|part| part.start_ms == *start_file_ms)
            {
                let end_file_ms = part
                    .end_ms
                    .unwrap_or_else(|| {
                        trim_edge_file_ms(&info, MediaEdge::End, editor.ui.timeline.duration_ms)
                    })
                    .max(part.start_ms);
                set_selection(
                    editor,
                    MediaPartSelection {
                        object_id,
                        kind: MediaSelectionKind::KeptPart,
                        start_file_ms: part.start_ms,
                        end_file_ms,
                    },
                );
            }
        }
        MediaFocusKind::Join { start_file_ms }
        | MediaFocusKind::Edge {
            removed_start_file_ms: start_file_ms,
            ..
        } => {
            if let Some(info) = clip_info(editor, &object_id)
                && let Some(removed) = removed_part_at(&info, *start_file_ms)
            {
                select_removed_part(editor, &object_id, removed);
            }
        }
        MediaFocusKind::Range | MediaFocusKind::Trim { .. } => {}
    }
    // Selecting a removed part for its edge grip would otherwise bounce
    // focus back to the join; the grip keeps the focus it was given.
    editor.ui.timeline.media_focus = Some(target.clone());
}

/// Note that `response` holds keyboard focus for `target`: record it
/// and lock the arrow keys to this widget while it is focused (as
/// bullet rows do).
fn note_media_focus(
    editor: &mut Editor,
    ui: &Ui,
    response: &egui::Response,
    target: &MediaFocusTarget,
) {
    editor.ui.timeline.focused = true;
    editor.ui.timeline.media_focus_id = Some(response.id);
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            response.id,
            egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            },
        )
    });
    // Tabbing to an element only records focus; it must not change the
    // object or part selection (a word chip tabbed to later in the
    // same walk keeps the selection the author had). The arrow keys
    // select as they move.
    editor.ui.timeline.media_focus = Some(target.clone());
}

/// Paint the focus ring of a media element: the egui focus ring while
/// it has keyboard focus, or the same ring for the element the arrow
/// keys currently own (clicked, not tabbed to), as bullet rows do.
fn paint_media_focus_ring(
    editor: &Editor,
    ui: &Ui,
    painter: &egui::Painter,
    rect: Rect,
    response: &egui::Response,
    target: &MediaFocusTarget,
) {
    if response.has_focus() {
        crate::widgets::paint_focus_ring(ui, rect, CornerRadius::same(3), response);
    } else if editor.ui.timeline.media_focus.as_ref() == Some(target)
        && editor.ui.timeline.focused
        && ui.memory(|memory| memory.focused().is_none())
    {
        let p = coursecraft_render::palette(ui.ctx());
        painter.rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(4),
            Stroke::new(2.0, p.accent_text),
            egui::StrokeKind::Outside,
        );
    }
}

/// Run one arrow-key media edit, merging repeats of a held key into
/// one undo step exactly as canvas nudging does.
fn run_keyed_media_edit(
    editor: &mut Editor,
    object_id: &str,
    target: &str,
    edit: impl FnOnce(&mut Editor) -> bool,
) -> bool {
    let revision_before = editor.session.revision;
    let continues = editor
        .ui
        .timeline
        .media_key_burst
        .as_ref()
        .is_some_and(|burst| {
            burst.revision == revision_before
                && burst.object_id == object_id
                && burst.target == target
                && editor.ui.current_time - burst.time <= MEDIA_KEY_BURST_SECS
        });
    if !edit(editor) || editor.session.revision == revision_before {
        return false;
    }
    if continues {
        editor.session.merge_last_two_undos(None);
    }
    editor.ui.timeline.media_key_burst = Some(MediaKeyBurst {
        revision: editor.session.revision,
        object_id: object_id.to_owned(),
        target: target.to_owned(),
        time: editor.ui.current_time,
    });
    true
}

/// Keyboard use of the timeline clip parts, joins, edge grips and trim
/// grips (M109 s8), following the focused-bullet pattern: Tab reaches
/// an element, Left/Right move it (Shift is the larger step), Up/Down
/// move between elements, and a held key is one undo step. Runs before
/// the canvas nudge keys and consumes only the arrows it uses, so no
/// existing shortcut changes.
pub(crate) fn handle_media_keyboard(editor: &mut Editor, ui: &Ui) {
    if !editor.timeline_visible() {
        editor.ui.timeline.media_key_burst = None;
        return;
    }
    // A key that is not held ends a burst: the next press is a new undo step.
    let arrow_down = ui.input(|i| {
        [
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowDown,
        ]
        .iter()
        .any(|key| i.key_down(*key))
    });
    if !arrow_down {
        editor.ui.timeline.media_key_burst = None;
    }
    if egui::Popup::is_any_open(ui.ctx()) {
        return;
    }
    let focused_is_media = editor
        .ui
        .timeline
        .media_focus_id
        .is_some_and(|id| ui.memory(|memory| memory.has_focus(id)));
    if !focused_is_media
        && (ui.ctx().egui_wants_keyboard_input() || ui.memory(|memory| memory.focused().is_some()))
    {
        return;
    }
    if !editor.ui.timeline.focused && !focused_is_media {
        return;
    }
    // A selected cue owns the keyboard and Delete: stale media focus
    // must not resurrect a part selection under it.
    if editor.ui.timeline.cue_selected.is_some() || editor.ui.timeline.slide_cue_selected.is_some()
    {
        clear_media_focus_and_selection(editor);
        return;
    }
    let Some(focus) = editor.ui.timeline.media_focus.clone() else {
        return;
    };
    let consumed = ui.input_mut(|input| {
        let (key, modifiers) = input.events.iter().find_map(|event| match event {
            egui::Event::Key {
                key: key @ (Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown),
                pressed: true,
                modifiers,
                ..
            } if *modifiers == egui::Modifiers::NONE || *modifiers == egui::Modifiers::SHIFT => {
                Some((*key, *modifiers))
            }
            _ => None,
        })?;
        input.consume_key(modifiers, key);
        Some((key, modifiers.shift))
    });
    let Some((key, shift)) = consumed else {
        return;
    };
    // Egui queues directional focus navigation before the editor consumes keys.
    ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
    let step = if shift {
        MEDIA_KEY_LARGE_STEP_MS
    } else {
        MEDIA_KEY_STEP_MS
    };
    let dir: i64 = match key {
        Key::ArrowLeft | Key::ArrowUp => -1,
        Key::ArrowRight | Key::ArrowDown => 1,
        _ => return,
    };
    let moves_focus = matches!(key, Key::ArrowUp | Key::ArrowDown)
        || matches!(
            focus.kind,
            MediaFocusKind::Part { .. } | MediaFocusKind::Join { .. }
        );
    if moves_focus {
        let sequence = media_focus_sequence(editor, &focus.object_id);
        if let Some(index) = sequence.iter().position(|target| target == &focus) {
            let next = index as i64 + dir;
            if next >= 0 && (next as usize) < sequence.len() {
                let target = sequence[next as usize].clone();
                move_media_focus_to(editor, &target);
            }
        } else if let Some(first) = sequence.first() {
            let target = first.clone();
            move_media_focus_to(editor, &target);
        }
        return;
    }
    let object_id = focus.object_id.clone();
    match &focus.kind {
        MediaFocusKind::Range => {
            let Some(selection) = editor.ui.timeline.media_selection.clone() else {
                return;
            };
            if selection.object_id != object_id || selection.kind != MediaSelectionKind::Range {
                return;
            }
            let Some(info) = clip_info(editor, &object_id) else {
                return;
            };
            if info.locked {
                return;
            }
            let map = info.clip_map();
            let end_clip = map
                .file_to_clip_snapped_ms(selection.end_file_ms)
                .unwrap_or(0);
            let step_i64 = i64::try_from(step).unwrap_or(i64::MAX);
            let target_clip = (i64::try_from(end_clip)
                .unwrap_or(i64::MAX)
                .saturating_add(dir.saturating_mul(step_i64)))
            .max(0) as u64;
            let mut new_end = map
                .clip_to_file_ms(target_clip)
                .unwrap_or_else(|| map.effective_end_ms().unwrap_or(selection.end_file_ms));
            if new_end < selection.start_file_ms {
                new_end = selection.start_file_ms;
            }
            if let Some(live) = editor.ui.timeline.media_selection.as_mut() {
                live.end_file_ms = new_end;
            }
            editor.ui.timeline.media_focus = Some(focus);
        }
        MediaFocusKind::Edge {
            removed_start_file_ms,
            edge,
        } => {
            let Some(info) = clip_info(editor, &object_id) else {
                return;
            };
            if media_edit_locked(editor, &object_id, false) {
                return;
            }
            let Some(removed) = removed_part_at(&info, *removed_start_file_ms) else {
                return;
            };
            let orig_edge = match edge {
                MediaEdge::Start => removed.start_ms,
                MediaEdge::End => removed.end_ms,
            };
            let wanted = if dir < 0 {
                orig_edge.saturating_sub(step)
            } else {
                orig_edge.saturating_add(step)
            };
            let clamped = clamped_edge_file_ms(&info, removed, *edge, wanted);
            // A key press moves an edge by exactly its step or not at
            // all: a clamped partial step would jump the edge to a
            // bound the author never asked for.
            if clamped != wanted {
                return;
            }
            let new_removed = match edge {
                MediaEdge::Start => MediaCut {
                    start_ms: clamped,
                    end_ms: removed.end_ms,
                },
                MediaEdge::End => MediaCut {
                    start_ms: removed.start_ms,
                    end_ms: clamped,
                },
            };
            if new_removed == removed || new_removed.end_ms <= new_removed.start_ms {
                return;
            }
            // The burst key names only the edge: its start changes as
            // it moves, and a held key must still merge into one undo.
            let target = match edge {
                MediaEdge::Start => "edge:start",
                MediaEdge::End => "edge:end",
            };
            let applied = run_keyed_media_edit(editor, &object_id, target, |ed| {
                apply_edge_change(ed, &object_id, removed, new_removed)
            });
            if applied {
                // Applying selects the removed part at its new place
                // (focus: the join); the grip keeps keyboard focus so
                // the next arrow press moves it again.
                editor.ui.timeline.media_focus = Some(MediaFocusTarget {
                    object_id: object_id.clone(),
                    kind: MediaFocusKind::Edge {
                        removed_start_file_ms: new_removed.start_ms,
                        edge: *edge,
                    },
                });
            }
        }
        MediaFocusKind::Trim { edge } => {
            let Some(info) = clip_info(editor, &object_id) else {
                return;
            };
            if media_edit_locked(editor, &object_id, false) {
                return;
            }
            let step_i64 = i64::try_from(step).unwrap_or(i64::MAX);
            let delta = dir.saturating_mul(step_i64);
            let new_file =
                trim_file_after_delta_ms(&info, *edge, delta, editor.ui.timeline.duration_ms);
            let target = match edge {
                MediaEdge::Start => "trim:start",
                MediaEdge::End => "trim:end",
            };
            run_keyed_media_edit(editor, &object_id, target, |ed| {
                apply_trim_change(ed, &object_id, *edge, new_file)
            });
        }
        MediaFocusKind::Part { .. } | MediaFocusKind::Join { .. } => {}
    }
}

/// Each kept part as its own focusable element (a screen-reader name
/// in clip time, keyboard focus, and a click that selects the part
/// exactly like clicking the bar does), plus the selected range as its
/// own element so the arrow keys can move its end from the keyboard.
/// Returns `true` when any part or range widget was double-clicked so the
/// bar's Timing… shortcut stays intact.
#[allow(clippy::too_many_arguments)]
fn paint_part_widgets(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    info: &MediaClipInfo,
    oid: &str,
    bar_rect: Rect,
    interior: Rect,
    timing_label: &str,
    duration_ms: u32,
    map: &ClipMap,
    selection: &Option<MediaPartSelection>,
    x_at_clip_ms: &dyn Fn(u64) -> f32,
) -> bool {
    let parts = kept_parts_with_splits(map, &info.splits);
    let total_parts = parts.len();
    let displayed_len = displayed_clip_len_ms(info, duration_ms);
    let modifiers = ui.input(|i| i.modifiers);
    let no_media_drag = editor.ui.timeline.media_range_drag.is_none()
        && editor.ui.timeline.media_edge_drag.is_none()
        && editor.ui.timeline.media_trim_drag.is_none()
        && editor.ui.timeline.active_drag.is_none()
        && !editor.ui.timeline.media_drag_just_finished;
    let plain_single = !modifiers.alt
        && !modifiers.shift
        && !modifiers.command
        && !modifiers.ctrl
        && editor.selection.object.as_deref() == Some(oid)
        && !editor.selection.is_multi();
    let mut double_clicked = false;
    for (index, part) in parts.iter().enumerate() {
        let start_clip = map.file_to_clip_ms(part.start_ms).unwrap_or(0);
        let end_clip = part
            .len_ms()
            .map_or(displayed_len, |len| start_clip.saturating_add(len));
        let x0 = x_at_clip_ms(start_clip).clamp(bar_rect.min.x, bar_rect.max.x);
        let x1 = x_at_clip_ms(end_clip).clamp(x0, bar_rect.max.x);
        let rect = Rect::from_min_max(pos2(x0, bar_rect.min.y), pos2(x1, bar_rect.max.y))
            .intersect(interior);
        if rect.width() < 4.0 {
            continue;
        }
        editor
            .ui
            .timeline
            .media_part_rects
            .insert((oid.to_owned(), part.start_ms), rect);
        let label = craft_i18n::fmt(
            tl!("Part {index} of {total}, {start} to {end}"),
            &[
                ("index", &(index + 1).to_string()),
                ("total", &total_parts.to_string()),
                ("start", &fmt_ms(start_clip)),
                ("end", &fmt_ms(end_clip)),
            ],
        );
        let target = MediaFocusTarget {
            object_id: oid.to_owned(),
            kind: MediaFocusKind::Part {
                start_file_ms: part.start_ms,
            },
        };
        let is_selected_part = selection.as_ref().is_some_and(|sel| {
            sel.kind == MediaSelectionKind::KeptPart && sel.start_file_ms == part.start_ms
        });
        let response = ui
            .interact(
                rect,
                ui.scope_id()
                    .with("media_part")
                    .with(oid)
                    .with(part.start_ms),
                Sense::click(),
            )
            .on_hover_text(timing_label);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_selected(is_selected_part));
        if response.has_focus() {
            note_media_focus(editor, ui, &response, &target);
        }
        paint_media_focus_ring(editor, ui, painter, rect, &response, &target);
        if response.double_clicked() && no_media_drag {
            double_clicked = true;
        } else if response.clicked() && no_media_drag && plain_single {
            editor.ui.timeline.focused = true;
            let end_file_ms = part
                .end_ms
                .unwrap_or_else(|| trim_edge_file_ms(info, MediaEdge::End, duration_ms))
                .max(part.start_ms);
            set_selection(
                editor,
                MediaPartSelection {
                    object_id: oid.to_owned(),
                    kind: MediaSelectionKind::KeptPart,
                    start_file_ms: part.start_ms,
                    end_file_ms,
                },
            );
        }
    }
    if let Some(sel) = selection
        && sel.kind == MediaSelectionKind::Range
    {
        let start_clip = map.file_to_clip_snapped_ms(sel.start_file_ms).unwrap_or(0);
        let end_clip = map
            .file_to_clip_snapped_ms(sel.end_file_ms)
            .unwrap_or(start_clip);
        let x0 = x_at_clip_ms(start_clip).clamp(bar_rect.min.x, bar_rect.max.x);
        let x1 = x_at_clip_ms(end_clip).clamp(x0, bar_rect.max.x);
        let rect = Rect::from_min_max(pos2(x0, bar_rect.min.y), pos2(x1, bar_rect.max.y))
            .intersect(interior);
        if rect.width() >= 4.0 {
            let label = craft_i18n::fmt(
                tl!("Range, {start} to {end}"),
                &[("start", &fmt_ms(start_clip)), ("end", &fmt_ms(end_clip))],
            );
            let target = MediaFocusTarget {
                object_id: oid.to_owned(),
                kind: MediaFocusKind::Range,
            };
            let response = ui
                .interact(
                    rect,
                    ui.scope_id().with("media_range").with(oid),
                    Sense::click(),
                )
                .on_hover_text(timing_label);
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_selected(true));
            if response.has_focus() {
                note_media_focus(editor, ui, &response, &target);
            }
            paint_media_focus_ring(editor, ui, painter, rect, &response, &target);
            if response.double_clicked() && no_media_drag {
                double_clicked = true;
            } else if response.clicked() && no_media_drag && plain_single {
                editor.ui.timeline.focused = true;
                editor.ui.timeline.media_focus = Some(target);
            }
        }
    }
    double_clicked
}

/// Trim grips for the one selected clip: small pills inside the bar's
/// ends, clear of the bar's own resize handles at the very edges. They
/// appear only on a bar wide enough to leave room to move and resize
/// the bar itself. Dragging changes the trim on release; the bar's
/// left end stays where it is.
#[allow(clippy::too_many_arguments)]
fn paint_trim_grips(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    info: &MediaClipInfo,
    oid: &str,
    bar_rect: Rect,
    duration_ms: u32,
    map: &ClipMap,
    p: &coursecraft_render::Palette,
    trim_drag: &Option<MediaTrimDrag>,
) {
    let only_selected_clip =
        editor.selection.object.as_deref() == Some(oid) && !editor.selection.is_multi();
    if only_selected_clip && !info.locked && trim_grips_fit(bar_rect.width()) {
        for edge in [MediaEdge::Start, MediaEdge::End] {
            let center_x = match edge {
                MediaEdge::Start => bar_rect.min.x + TRIM_GRIP_INSET_PX,
                MediaEdge::End => bar_rect.max.x - TRIM_GRIP_INSET_PX,
            };
            let hit = Rect::from_center_size(
                pos2(center_x, bar_rect.center().y),
                vec2(MARK_HIT_WIDTH_PX, bar_rect.height()),
            )
            .intersect(bar_rect);
            if hit.width() < 4.0 {
                continue;
            }
            editor
                .ui
                .timeline
                .media_trim_grip_rects
                .insert((oid.to_owned(), edge), hit);
            let dragging_this = trim_drag.as_ref().is_some_and(|drag| drag.edge == edge);
            if !dragging_this {
                // White ink reads on the selected bar's accent fill in
                // both themes; the dark outline keeps the pill visible
                // in high contrast too. No animation is involved.
                let pill = Rect::from_min_max(
                    pos2(center_x - 2.0, bar_rect.min.y + 3.0),
                    pos2(center_x + 2.0, bar_rect.max.y - 3.0),
                );
                painter.rect_filled(pill, CornerRadius::same(2), egui::Color32::WHITE);
                painter.rect_stroke(
                    pill,
                    CornerRadius::same(2),
                    Stroke::new(1.0, p.text),
                    egui::StrokeKind::Inside,
                );
            }
            let edge_file_ms = trim_edge_file_ms(info, edge, duration_ms);
            let label = match edge {
                MediaEdge::Start => craft_i18n::fmt(
                    tl!("Trim start, {time}"),
                    &[("time", &fmt_ms(edge_file_ms))],
                ),
                MediaEdge::End => {
                    craft_i18n::fmt(tl!("Trim end, {time}"), &[("time", &fmt_ms(edge_file_ms))])
                }
            };
            let response = ui
                .interact(
                    hit,
                    ui.scope_id()
                        .with("media_trim_grip")
                        .with(oid)
                        .with(match edge {
                            MediaEdge::Start => "start",
                            MediaEdge::End => "end",
                        }),
                    Sense::click_and_drag(),
                )
                .on_hover_text(label.clone());
            editor
                .ui
                .timeline
                .media_trim_grip_ids
                .insert((oid.to_owned(), edge), response.id);
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, label.clone()));
            let (lo, hi) = match edge {
                MediaEdge::Start => (
                    0,
                    map.effective_end_ms()
                        .or(info.file_ms)
                        .unwrap_or(edge_file_ms)
                        .max(edge_file_ms),
                ),
                MediaEdge::End => (
                    map.effective_start_ms().min(edge_file_ms),
                    info.file_ms.unwrap_or(edge_file_ms).max(edge_file_ms),
                ),
            };
            let value = edge_file_ms as f64;
            let min_value = (lo as f64).min(value);
            let max_value = (hi as f64).max(value).max(min_value);
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_numeric_value(value);
                node.set_min_numeric_value(min_value);
                node.set_max_numeric_value(max_value);
            });
            let target = MediaFocusTarget {
                object_id: oid.to_owned(),
                kind: MediaFocusKind::Trim { edge },
            };
            if response.has_focus() {
                note_media_focus(editor, ui, &response, &target);
            }
            paint_media_focus_ring(editor, ui, painter, hit, &response, &target);
            if response.clicked() || response.drag_started() {
                editor.ui.timeline.focused = true;
                editor.ui.timeline.media_focus = Some(target);
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
        }
    }
}

/// Colour of the split and join marks: white on the accent fill of a
/// selected clip's bar, like the bar's label, and secondary text otherwise.
pub(crate) fn mark_ink(
    editor: &Editor,
    oid: &str,
    p: &coursecraft_render::Palette,
) -> egui::Color32 {
    if editor.selection.contains(oid) {
        egui::Color32::WHITE
    } else {
        p.text_secondary
    }
}

/// A thin line and a small mark at each join, clickable to select the
/// removed part, with edge grips for the selected removed part.
#[allow(clippy::too_many_arguments)]
fn paint_joins_and_edges(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    info: &MediaClipInfo,
    oid: &str,
    bar_rect: Rect,
    interior: Rect,
    map: &ClipMap,
    p: &coursecraft_render::Palette,
    selection: &Option<MediaPartSelection>,
    edge_drag: &Option<MediaEdgeDrag>,
    x_at_clip_ms: &dyn Fn(u64) -> f32,
) {
    let clip_length = map.clip_length_ms();
    for removed in map.removed_parts().iter().copied() {
        let dragging_this = edge_drag
            .as_ref()
            .is_some_and(|drag| drag.orig_removed == removed);
        // Joints at the very start or end of the clip are not joins:
        // nothing kept stands on one side of them on the bar.
        let Some(join_clip) = map
            .file_to_clip_ms(removed.end_ms)
            .or_else(|| map.file_to_clip_snapped_ms(removed.start_ms))
        else {
            continue;
        };
        if join_clip == 0 || clip_length.is_some_and(|len| join_clip >= len) {
            continue;
        }
        let x = x_at_clip_ms(join_clip);
        if !(interior.min.x..=interior.max.x).contains(&x) {
            continue;
        }
        let is_selected = selection.as_ref().is_some_and(|sel| {
            sel.is_removed()
                && sel.start_file_ms == removed.start_ms
                && sel.end_file_ms == removed.end_ms
        });
        if !dragging_this {
            // The bar of a selected clip is filled with the accent, so a
            // selected join stands out by its weight there, not its colour.
            let line_color = mark_ink(editor, oid, p);
            let tick_half = if is_selected { 5.0 } else { 3.0 };
            painter.line_segment(
                [pos2(x, bar_rect.min.y + 1.0), pos2(x, bar_rect.max.y - 1.0)],
                Stroke::new(if is_selected { 3.0 } else { 1.5 }, line_color),
            );
            // The small mark: a short tick across the top of the line.
            let tick = Rect::from_min_max(
                pos2(x - tick_half, bar_rect.min.y + 1.0),
                pos2(x + tick_half, bar_rect.min.y + 4.0),
            );
            painter.rect_filled(tick, CornerRadius::same(1), line_color);
        }
        // Hit rect, clipped clear of the bar's resize areas at its ends.
        let hit = Rect::from_center_size(
            pos2(x, bar_rect.center().y),
            vec2(MARK_HIT_WIDTH_PX, bar_rect.height()),
        )
        .intersect(interior);
        if hit.width() >= 4.0 {
            editor
                .ui
                .timeline
                .media_join_rects
                .insert((oid.to_owned(), removed.start_ms), hit);
            let removed_ms =
                u32::try_from(removed.end_ms.saturating_sub(removed.start_ms)).unwrap_or(u32::MAX);
            let hover = craft_i18n::fmt(
                tl!("Removed part, {time}"),
                &[("time", &format_timeline_ms(removed_ms))],
            );
            let response = ui
                .interact(
                    hit,
                    ui.scope_id()
                        .with("media_join")
                        .with(oid)
                        .with(removed.start_ms),
                    Sense::click_and_drag(),
                )
                .on_hover_text(hover.clone());
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, hover.clone()));
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_selected(is_selected));
            let target = MediaFocusTarget {
                object_id: oid.to_owned(),
                kind: MediaFocusKind::Join {
                    start_file_ms: removed.start_ms,
                },
            };
            if response.has_focus() {
                note_media_focus(editor, ui, &response, &target);
            }
            paint_media_focus_ring(editor, ui, painter, hit, &response, &target);
            let modifiers = ui.input(|i| i.modifiers);
            let plain_single = !modifiers.alt
                && !modifiers.shift
                && !modifiers.command
                && !modifiers.ctrl
                && editor.selection.object.as_deref() == Some(oid)
                && !editor.selection.is_multi()
                && !editor.ui.timeline.media_drag_just_finished;
            if response.clicked() && plain_single {
                select_removed_part(editor, oid, removed);
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
        }
        // Handles for either edge of the selected removed part: one
        // just left of the join (its start), one just right (its end).
        // While that edge is being dragged, only the marker shows, and
        // a locked clip draws no edit handles at all.
        if is_selected && edge_drag.is_none() && !info.locked {
            for (edge, center_x, label) in [
                (MediaEdge::Start, x - 5.0, tl!("Trim start")),
                (MediaEdge::End, x + 5.0, tl!("Trim end")),
            ] {
                let rect = Rect::from_center_size(
                    pos2(center_x, bar_rect.center().y),
                    vec2(10.0, bar_rect.height()),
                )
                .intersect(interior);
                if rect.width() < 4.0 {
                    continue;
                }
                editor
                    .ui
                    .timeline
                    .media_edge_handle_rects
                    .insert((oid.to_owned(), removed.start_ms, edge), rect);
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(center_x - 1.5, bar_rect.min.y + 3.0),
                        pos2(center_x + 1.5, bar_rect.max.y - 3.0),
                    ),
                    CornerRadius::same(1),
                    p.accent,
                );
                let edge_file_ms = match edge {
                    MediaEdge::Start => removed.start_ms,
                    MediaEdge::End => removed.end_ms,
                };
                let sr_label = match edge {
                    MediaEdge::Start => craft_i18n::fmt(
                        tl!("Removed part start, {time}"),
                        &[("time", &fmt_ms(edge_file_ms))],
                    ),
                    MediaEdge::End => craft_i18n::fmt(
                        tl!("Removed part end, {time}"),
                        &[("time", &fmt_ms(edge_file_ms))],
                    ),
                };
                let lo = clamped_edge_file_ms(info, removed, edge, 0);
                let hi = clamped_edge_file_ms(info, removed, edge, u64::MAX)
                    .max(lo)
                    .max(edge_file_ms);
                let response = ui
                    .interact(
                        rect,
                        ui.scope_id()
                            .with("media_edge")
                            .with(oid)
                            .with(removed.start_ms)
                            .with(match edge {
                                MediaEdge::Start => "start",
                                MediaEdge::End => "end",
                            }),
                        Sense::click_and_drag(),
                    )
                    .on_hover_text(label);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Slider, true, sr_label.clone())
                });
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_numeric_value(edge_file_ms as f64);
                    node.set_min_numeric_value(lo as f64);
                    node.set_max_numeric_value(hi as f64);
                });
                let target = MediaFocusTarget {
                    object_id: oid.to_owned(),
                    kind: MediaFocusKind::Edge {
                        removed_start_file_ms: removed.start_ms,
                        edge,
                    },
                };
                if response.has_focus() {
                    note_media_focus(editor, ui, &response, &target);
                }
                paint_media_focus_ring(editor, ui, painter, rect, &response, &target);
                if response.clicked() || response.drag_started() {
                    editor.ui.timeline.focused = true;
                    editor.ui.timeline.media_focus = Some(target);
                }
                if response.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                }
            }
        }
    }
}

/// Everything needed to draw and hit-test a clip's marks on its bar.
/// Returns `true` if a part or range widget on the bar was double-clicked.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_marks(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    object: &CachedTimelineObject,
    bar_rect: Rect,
    timing_label: &str,
    duration_ms: u32,
    track_width: f32,
    track_rect: Rect,
) -> bool {
    let oid = &object.id;
    let Some(info) = clip_info(editor, oid) else {
        return false;
    };
    // Drop this object's last frame's marks before laying out new ones.
    editor
        .ui
        .timeline
        .media_join_rects
        .retain(|(id, _), _| id != oid);
    editor
        .ui
        .timeline
        .media_edge_handle_rects
        .retain(|(id, _, _), _| id != oid);
    editor
        .ui
        .timeline
        .media_trim_grip_rects
        .retain(|(id, _), _| id != oid);
    editor
        .ui
        .timeline
        .media_trim_grip_ids
        .retain(|(id, _), _| id != oid);
    editor
        .ui
        .timeline
        .media_part_rects
        .retain(|(id, _), _| id != oid);
    if bar_rect.width() < MARK_EDGE_MARGIN_PX * 3.0 || duration_ms == 0 || track_width <= 0.0 {
        return false;
    }
    let p = coursecraft_render::palette(ui.ctx());
    let map = info.clip_map();
    let x_at_clip_ms = |clip_ms: u64| -> f32 {
        let slide_ms = u64::from(info.timing.start_ms).saturating_add(clip_ms);
        track_rect.min.x + (slide_ms as f32 / duration_ms as f32) * track_width
    };
    let interior = Rect::from_min_max(
        pos2(bar_rect.min.x + MARK_EDGE_MARGIN_PX, bar_rect.min.y),
        pos2(bar_rect.max.x - MARK_EDGE_MARGIN_PX, bar_rect.max.y),
    );
    if interior.width() < 4.0 {
        return false;
    }
    let edge_drag = editor
        .ui
        .timeline
        .media_edge_drag
        .as_ref()
        .filter(|drag| drag.object_id == *oid)
        .cloned();
    let selection = editor
        .ui
        .timeline
        .media_selection
        .clone()
        .filter(|sel| sel.object_id == *oid);
    let trim_drag = editor
        .ui
        .timeline
        .media_trim_drag
        .as_ref()
        .filter(|drag| drag.object_id == *oid)
        .cloned();

    // The selected kept part or range, shaded on the bar.
    if let Some(sel) = &selection
        && !sel.is_removed()
    {
        let start_clip = map.file_to_clip_snapped_ms(sel.start_file_ms).unwrap_or(0);
        let end_clip = map
            .file_to_clip_snapped_ms(sel.end_file_ms)
            .unwrap_or(start_clip);
        let x0 = x_at_clip_ms(start_clip).clamp(bar_rect.min.x, bar_rect.max.x);
        let x1 = x_at_clip_ms(end_clip).clamp(x0, bar_rect.max.x);
        if x1 > x0 {
            let rect = Rect::from_min_max(pos2(x0, bar_rect.min.y), pos2(x1, bar_rect.max.y));
            painter.rect_filled(rect, CornerRadius::same(3), p.accent_subtle);
            painter.rect_stroke(
                rect,
                CornerRadius::same(3),
                Stroke::new(1.5, p.accent),
                egui::StrokeKind::Inside,
            );
        }
    }

    let double_clicked = paint_part_widgets(
        editor,
        ui,
        painter,
        &info,
        oid,
        bar_rect,
        interior,
        timing_label,
        duration_ms,
        &map,
        &selection,
        &x_at_clip_ms,
    );

    let ink = mark_ink(editor, oid, &p);
    // A thin line at each split point.
    for split in &info.splits {
        if let Some(clip_ms) = map.file_to_clip_ms(*split) {
            let x = x_at_clip_ms(clip_ms);
            if (interior.min.x..=interior.max.x).contains(&x) {
                painter.line_segment(
                    [pos2(x, bar_rect.min.y + 2.0), pos2(x, bar_rect.max.y - 2.0)],
                    Stroke::new(1.0, ink),
                );
            }
        }
    }

    paint_joins_and_edges(
        editor,
        ui,
        painter,
        &info,
        oid,
        bar_rect,
        interior,
        &map,
        &p,
        &selection,
        &edge_drag,
        &x_at_clip_ms,
    );

    paint_trim_grips(
        editor,
        ui,
        painter,
        &info,
        oid,
        bar_rect,
        duration_ms,
        &map,
        &p,
        &trim_drag,
    );

    // While a trim grip is dragged: only its marker and its time.
    if let Some(drag) = &trim_drag {
        let pointer_x = ui
            .input(|i| i.pointer.interact_pos())
            .map_or(drag.press_pointer_x, |pos| pos.x);
        let x = pointer_x.clamp(bar_rect.min.x, bar_rect.max.x);
        paint_drag_marker(painter, bar_rect, &p, x, drag.current_file_ms);
    }

    // While an edge is dragged: only its marker and its time.
    if let Some(drag) = &edge_drag {
        let pointer_x = ui
            .input(|i| i.pointer.interact_pos())
            .map_or(drag.press_pointer_x, |pos| pos.x);
        let x = pointer_x.clamp(bar_rect.min.x, bar_rect.max.x);
        paint_drag_marker(painter, bar_rect, &p, x, drag.current_file_ms);
    }
    double_clicked
}

/// One drag marker and its time above the bar: the only thing drawn
/// while an edge or a trim grip is being dragged.
fn paint_drag_marker(
    painter: &egui::Painter,
    bar_rect: Rect,
    p: &coursecraft_render::Palette,
    x: f32,
    file_ms: u64,
) {
    painter.line_segment(
        [pos2(x, bar_rect.min.y - 3.0), pos2(x, bar_rect.max.y + 3.0)],
        Stroke::new(2.0, p.accent),
    );
    painter.text(
        pos2(x, bar_rect.min.y - 3.0),
        egui::Align2::CENTER_BOTTOM,
        fmt_ms(file_ms),
        FontId::proportional(11.0),
        p.text,
    );
}

/// Waveform segments for a clip on a bar of `bar_len_ms` at real time
/// scale: one `(peak_start, peak_end, bar_start, bar_len)` per shown
/// kept part, all as fractions (`0.0..=1.0`). Removed parts take no
/// bar width and no peaks. Built through [`ClipMap`] so the bar shows
/// exactly what the learner hears.
pub(crate) fn audio_waveform_segments(
    file_duration_ms: u64,
    bar_len_ms: u64,
    trim: Option<Trim>,
    cuts: &[MediaCut],
) -> Vec<(f32, f32, f32, f32)> {
    if file_duration_ms == 0 || bar_len_ms == 0 {
        return Vec::new();
    }
    let map = ClipMap::new(trim, cuts, Some(file_duration_ms));
    let file_frac = |file_ms: u64| -> f32 {
        ((file_ms as f64 / file_duration_ms as f64).clamp(0.0, 1.0)) as f32
    };
    let mut segments = Vec::new();
    for part in map.kept_parts() {
        let Some(part_clip_start) = map.file_to_clip_ms(part.start_ms) else {
            continue;
        };
        // Inside one kept part the clocks differ by a constant, so the
        // part's clip end is its clip start plus its length. (Asking
        // the map for the part's file end would answer `None` at a
        // join: that file position is the removed part's start.)
        let part_clip_end = part_clip_start.saturating_add(part.len_ms().unwrap_or(0));
        if part_clip_end <= part_clip_start {
            continue;
        }
        let shown_clip_end = part_clip_end.min(bar_len_ms);
        if shown_clip_end <= part_clip_start {
            continue;
        }
        // File time at the shown end: the part's own end at its
        // boundary (the map would give the next kept part's start at a
        // join), else the map's conversion inside the part.
        let shown_file_end = if shown_clip_end == part_clip_end {
            part.end_ms.unwrap_or(part.start_ms)
        } else {
            map.clip_to_file_ms(shown_clip_end).unwrap_or(part.start_ms)
        };
        let peak_start = file_frac(part.start_ms);
        let peak_end = file_frac(shown_file_end).max(peak_start);
        let bar_start = (part_clip_start as f64 / bar_len_ms as f64).clamp(0.0, 1.0) as f32;
        let bar_len =
            ((shown_clip_end - part_clip_start) as f64 / bar_len_ms as f64).clamp(0.0, 1.0) as f32;
        if bar_len > 0.0 && peak_end > peak_start {
            segments.push((peak_start, peak_end, bar_start, bar_len));
        }
    }
    segments
}

/// Re-validate a remembered selection after the course changed in
/// `sync`: the object must still be a clip on the shown timeline and
/// the range must still be kept (or still removed, for a removed part).
pub(crate) fn selection_still_valid(editor: &Editor) -> bool {
    let Some(selection) = editor.ui.timeline.media_selection.as_ref() else {
        return true;
    };
    let Some(info) = clip_info(editor, &selection.object_id) else {
        return false;
    };
    let map = info.clip_map();
    match selection.kind {
        MediaSelectionKind::RemovedPart => map.removed_parts().iter().any(|cut| {
            cut.start_ms == selection.start_file_ms && cut.end_ms == selection.end_file_ms
        }),
        MediaSelectionKind::KeptPart => {
            kept_parts_with_splits(&map, &info.splits)
                .iter()
                .any(|part| {
                    part.start_ms == selection.start_file_ms
                        && match part.end_ms {
                            Some(end) => end == selection.end_file_ms,
                            None => {
                                selection.end_file_ms >= part.start_ms
                                    && map.file_to_clip_snapped_ms(selection.end_file_ms).is_some()
                            }
                        }
                })
        }
        MediaSelectionKind::Range => {
            map.file_to_clip_ms(selection.start_file_ms).is_some()
                && (selection.end_file_ms == selection.start_file_ms
                    || map.file_to_clip_snapped_ms(selection.end_file_ms).is_some())
        }
    }
}

/// Drop a remembered part selection that the course no longer holds
/// (after an undo or an edit elsewhere), so Delete cannot act on a
/// range that is no longer there.
pub(crate) fn revalidate(editor: &mut Editor) {
    // A course change that did not come from a running drag (undo,
    // redo, another command) cancels the drag: it captured the clip
    // as it was, and applying it on release would resurrect edits.
    if (editor.ui.timeline.media_edge_drag.is_some()
        || editor.ui.timeline.media_trim_drag.is_some())
        && media_drag_stale(editor)
    {
        cancel_media_drags(editor);
    }
    if editor.ui.timeline.media_selection.is_some() && !selection_still_valid(editor) {
        let dropped_object = editor
            .ui
            .timeline
            .media_selection
            .as_ref()
            .map(|sel| sel.object_id.clone());
        editor.ui.timeline.media_selection = None;
        editor.ui.timeline.media_mark_start = None;
        editor.ui.timeline.media_mark_end = None;
        // A part, join or range focus belonged to the dropped
        // selection; a trim or edge grip focus does not.
        let drop_focus = editor
            .ui
            .timeline
            .media_focus
            .as_ref()
            .is_some_and(|focus| {
                focus.object_id == dropped_object.unwrap_or_default()
                    && matches!(
                        focus.kind,
                        MediaFocusKind::Part { .. }
                            | MediaFocusKind::Join { .. }
                            | MediaFocusKind::Range
                    )
            });
        if drop_focus {
            editor.ui.timeline.media_focus = None;
            editor.ui.timeline.media_focus_id = None;
        }
    }
}
