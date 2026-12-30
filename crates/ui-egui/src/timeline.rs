//! Timeline bottom panel: time ruler, object timing bars, move/resize dragging, and owner duration.

use crate::Editor;
use crate::dialog::{Action, Actions, Dialog, Form};
use coursecraft_course::{Course, Cue, ObjectKind, Timing};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Key, Rect, RichText, Sense, Stroke,
    StrokeKind, TextEdit, Ui, pos2, vec2,
};
use serde_json::Value as Json;
use std::collections::{BTreeSet, HashMap};

#[path = "timeline_bullets.rs"]
pub(crate) mod bullets;
pub(crate) use bullets::handle_bullet_shortcuts;

#[path = "timeline_cuts.rs"]
pub(crate) mod cuts;

/// Default height of the bottom panel (user-resizable by dragging its top edge).
pub const TIMELINE_PANEL_HEIGHT: f32 = 260.0;
/// Minimum height of the bottom panel.
pub const TIMELINE_PANEL_MIN_HEIGHT: f32 = 140.0;
/// Maximum height of the bottom panel as a fraction of the window height.
pub const TIMELINE_PANEL_MAX_FRACTION: f32 = 0.65;
/// Height (px) of the grab zone just inside the bottom panel's top edge.
pub const PANEL_RESIZE_GRAB_PX: f32 = 8.0;
pub const TIMELINE_HEADER_HEIGHT: f32 = 28.0;
pub const TIME_RULER_HEIGHT: f32 = 22.0;
pub const TRACK_HEADER_WIDTH: f32 = 180.0;
pub const OBJECT_ROW_HEIGHT: f32 = 28.0;

/// Active tab in the bottom panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BottomTab {
    #[default]
    Timeline,
    States,
    Triggers,
    Variables,
    Question,
}

impl BottomTab {
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Timeline => tl!("Timeline"),
            Self::States => tl!("States"),
            Self::Triggers => tl!("Triggers"),
            Self::Variables => tl!("Variables"),
            Self::Question => tl!("Question"),
        }
    }
}

/// Drag operation on an object's timeline bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineDragOp {
    Move,
    ResizeStart,
    ResizeEnd,
}

/// Active drag state on the timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineDrag {
    pub op: TimelineDragOp,
    pub object_id: String,
    pub orig_start_ms: u32,
    pub orig_end_ms: Option<u32>,
    pub orig_duration_ms: u32,
    pub start_pointer_x: f32,
    /// Pointer y at the press: a mostly vertical pull on a bar becomes a row drag.
    pub start_pointer_y: f32,
    pub current_start_ms: u32,
    pub current_end_ms: Option<u32>,
    /// Other selected objects that move with a `Move` drag, with their timing at the press.
    pub companions: Vec<(String, Timing)>,
}

impl TimelineDrag {
    /// How far a `Move` drag has shifted the dragged object, in milliseconds.
    fn move_shift_ms(&self) -> i64 {
        i64::from(self.current_start_ms) - i64::from(self.orig_start_ms)
    }
}

/// Active drag of one or more timeline rows in the name column.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineRowDrag {
    /// Pointer y at the press, used for the plain-click threshold.
    pub start_pointer_y: f32,
    /// Ids moving together: the selection, with whole groups expanded.
    pub unit_ids: Vec<String>,
    /// True once the pointer moved past the click threshold.
    pub moved: bool,
    /// Insertion slot in the displayed (front-to-back) row list.
    pub target_slot: usize,
}

/// Active drag of one video cue marker.
#[derive(Debug, Clone, PartialEq)]
pub struct CueDrag {
    pub object_id: String,
    pub cue_id: String,
    pub orig_at_ms: f64,
    pub current_at_ms: f64,
    pub start_pointer_x: f32,
    pub duration_ms: u32,
}

/// Inline rename of one video cue opened by double-clicking its marker.
#[derive(Debug, Clone, PartialEq)]
pub struct CueRename {
    pub slide: String,
    pub object: String,
    pub cue: String,
    pub text: String,
    pub error: Option<String>,
}

/// Active drag of one slide/layer timeline cue marker.
#[derive(Debug, Clone, PartialEq)]
pub struct SlideCueDrag {
    pub layer: Option<String>,
    pub cue_id: String,
    pub orig_at_ms: u32,
    pub current_at_ms: u32,
    pub start_pointer_x: f32,
    pub duration_ms: u32,
}

/// Inline rename of one slide/layer timeline cue opened by double-clicking its marker.
#[derive(Debug, Clone, PartialEq)]
pub struct SlideCueRename {
    pub slide: String,
    pub layer: Option<String>,
    pub cue: String,
    pub text: String,
    pub error: Option<String>,
}

/// Inline rename of one object opened by double-clicking its name in the timeline's left column.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectRename {
    pub slide: String,
    pub object: String,
    pub buffer: String,
    pub original: String,
    pub just_entered: bool,
}

/// Cached object summary for timeline rendering.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CachedTimelineObject {
    pub id: String,
    /// The author's name, as stored; empty when there is none.
    pub name: String,
    /// What the row is called (see [`crate::object_names`]).
    pub(crate) label: String,
    pub timing: Timing,
    pub group: Option<String>,
    pub by_paragraph_entrance: bool,
    pub bullet_previews: Vec<String>,
    pub bullet_starts_ms: Vec<u32>,
    pub has_custom_bullet_starts: bool,
    pub(crate) entrance_duration_ms: u32,
    pub(crate) bullet_preview_labels: Vec<String>,
    pub(crate) video_cues: Vec<Cue>,
    /// Media source for audio/video objects (`None` for other kinds).
    pub media_src: Option<String>,
    /// Trim window for audio/video objects.
    pub media_trim: Option<coursecraft_course::Trim>,
    /// Removed parts of audio/video objects, in file time.
    pub media_cuts: Vec<coursecraft_course::MediaCut>,
    /// Split points of audio/video objects, in file time.
    pub media_splits: Vec<u64>,
    /// File time to clip time of audio/video objects, the playback rate included.
    pub(crate) media_map: Option<coursecraft_course::ClipMap>,
    /// Whether a transcript sidecar exists for `media_src` (refreshed per frame).
    pub has_transcript: bool,
}

/// Active drag of a group's summary bar: every member's timing moves by the same amount.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupBarDrag {
    pub group: String,
    /// Member ids with their timing at the press.
    pub members: Vec<(String, Timing)>,
    pub start_pointer_x: f32,
    /// Current shift in milliseconds (snapped and clamped).
    pub delta_ms: i64,
    /// Smallest and largest shift that keep every member inside the timeline.
    pub min_delta_ms: i64,
    pub max_delta_ms: i64,
}

/// One row of the timeline's name column, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TimelineRow {
    /// A group's folder row; `members` are indices into the object list, top row first.
    Group { group: String, members: Vec<usize> },
    /// An object row; `indented` when it sits under an expanded group row.
    Object { model_idx: usize, indented: bool },
    Paragraph {
        model_idx: usize,
        part_idx: usize,
        indented: bool,
    },
    /// Word strip row under a transcribed clip.
    Transcript { model_idx: usize, indented: bool },
}

/// Rows in display order. A group with two or more members on this timeline gets a
/// folder row at the place of its frontmost member, followed by its members unless
/// the group is collapsed. The course model is unchanged; this is a view only.
pub(crate) fn timeline_rows(
    objects: &[CachedTimelineObject],
    collapsed: &BTreeSet<String>,
    expanded_bullets: &BTreeSet<String>,
) -> Vec<TimelineRow> {
    let display: Vec<usize> = (0..objects.len()).rev().collect();
    let mut members_of: HashMap<&str, Vec<usize>> = HashMap::new();
    for &idx in &display {
        if let Some(group) = &objects[idx].group {
            members_of.entry(group.as_str()).or_default().push(idx);
        }
    }
    let mut emitted: BTreeSet<&str> = BTreeSet::new();
    let mut rows = Vec::with_capacity(objects.len());
    let push_object = |rows: &mut Vec<_>, model_idx: usize, indented| {
        rows.push(TimelineRow::Object {
            model_idx,
            indented,
        });
        let object = &objects[model_idx];
        if object.has_transcript {
            rows.push(TimelineRow::Transcript {
                model_idx,
                indented,
            });
        }
        if object.by_paragraph_entrance && expanded_bullets.contains(&object.id) {
            rows.extend(
                (0..object.bullet_previews.len()).map(|part_idx| TimelineRow::Paragraph {
                    model_idx,
                    part_idx,
                    indented,
                }),
            );
        }
    };
    for &idx in &display {
        let group = objects
            .get(idx)
            .and_then(|object| object.group.as_deref())
            .filter(|g| members_of.get(g).is_some_and(|m| m.len() >= 2));
        let Some(group) = group else {
            push_object(&mut rows, idx, false);
            continue;
        };
        if !emitted.insert(group) {
            continue;
        }
        let members = members_of.get(group).cloned().unwrap_or_default();
        let expanded = !collapsed.contains(group);
        rows.push(TimelineRow::Group {
            group: group.to_owned(),
            members: members.clone(),
        });
        if expanded {
            for model_idx in members {
                push_object(&mut rows, model_idx, true);
            }
        }
    }
    rows
}

/// Confirmation state before deleting a cue that triggers depend on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingDeleteCue {
    pub slide: String,
    /// `Some(object_id)` for a video cue; `None` for a slide/layer cue.
    pub object: Option<String>,
    /// `Some(layer_id)` for a layer cue; `None` for base slide or video cue.
    pub layer: Option<String>,
    pub cue: String,
    pub cue_name: String,
    pub trigger_count: usize,
}

/// Interaction and edit state for the Timeline panel.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineState {
    pub last_synced_revision: crate::SyncRevision,
    pub last_synced_selection: crate::Selection,

    pub duration_ms: u32,
    pub active_drag: Option<TimelineDrag>,
    pub active_row_drag: Option<TimelineRowDrag>,
    /// Current timeline playhead in milliseconds.
    pub playhead_ms: u32,
    /// Active video cue marker drag.
    pub cue_drag: Option<CueDrag>,
    /// The selected cue marker, for Delete.
    pub cue_selected: Option<(String, String)>,
    /// Open inline cue rename.
    pub cue_rename: Option<CueRename>,
    /// Cue marker rects from the last frame, keyed by (object id, cue id).
    pub cue_marker_rects: HashMap<(String, String), Rect>,
    /// True when the timeline panel was the last-clicked panel (for `C` shortcut).
    pub focused: bool,
    /// Active slide/layer cue marker drag.
    pub slide_cue_drag: Option<SlideCueDrag>,
    /// Selected slide/layer cue marker `(layer, cue_id)`, for Delete.
    pub slide_cue_selected: Option<(Option<String>, String)>,
    /// Open inline slide/layer cue rename.
    pub slide_cue_rename: Option<SlideCueRename>,
    /// Pending confirmation before deleting a cue referenced by triggers.
    pub pending_delete_cue: Option<PendingDeleteCue>,
    /// Open inline object rename in the left column.
    pub object_rename: Option<ObjectRename>,
    /// Slide/layer cue marker rects from the last frame, keyed by cue id.
    pub slide_cue_rects: HashMap<String, Rect>,
    /// Word chip rects from the last frame: (object id, word index, rect).
    pub word_chip_rects: Vec<(String, usize, Rect)>,
    /// Word start snap targets computed for the current frame.
    pub word_snap_ms: Vec<u32>,
    /// Snap target engaged by the active drag this frame, if any.
    pub active_snap_ms: Option<u32>,
    #[cfg(test)]
    pub snap_guide_x: Option<f32>,

    /// Height the user last chose for the bottom panel (kept for the session).
    pub panel_height: f32,

    // Tracked rects for test interaction
    /// Outer rect of the whole bottom panel (as laid out last frame).
    pub panel_rect: Option<Rect>,
    pub duration_edit_rect: Option<Rect>,
    pub tab_rects: HashMap<String, Rect>,
    pub object_row_rects: HashMap<String, Rect>,
    pub object_bar_rects: HashMap<String, Rect>,
    pub object_left_handle_rects: HashMap<String, Rect>,
    pub object_right_handle_rects: HashMap<String, Rect>,
    /// Rects of the time-ruler labels painted in the last frame (for layout tests).
    pub ruler_label_rects: Vec<Rect>,
    /// Comment mark rects on the ruler from the last frame: (comment id, rect).
    pub comment_mark_rects: Vec<(String, Rect)>,
    /// Play/Pause button rect in the timeline header (for tests).
    pub play_button_rect: Option<Rect>,
    /// Stop button rect in the timeline header (for tests).
    pub stop_button_rect: Option<Rect>,
    /// The empty part of the track area under the rows, as laid out last frame (for tests).
    pub empty_track_rect: Option<Rect>,
    /// Where the last Play started; Stop returns the playhead here.
    pub play_origin_ms: u32,
    /// The open Timing dialog.
    pub timing_dialog: Option<crate::timeline_timing::TimingDialog>,
    /// The open One after another dialog.
    pub stagger_dialog: Option<crate::timeline_stagger::StaggerDialog>,
    /// Confirmation before removing every cue point of the owner.
    pub pending_clear_cues: Option<crate::timeline_menu::PendingClearCues>,
    /// How far the track is zoomed in; 1.0 fits the whole duration. With the fixed scale it
    /// follows from the slide's length, and is less than 1.0 for a slide shorter than the panel.
    pub zoom: f32,
    /// The wheel changed the fixed scale, and the program has not kept it yet.
    pub(crate) scale_changed: bool,
    /// How far the zoomed track is scrolled, in screen points.
    pub scroll_x: f32,

    /// Cached object list for the current revision + slide/layer.
    pub cached_objects: std::sync::Arc<[CachedTimelineObject]>,
    /// Cached slide/layer cue points for the current revision + slide/layer.
    pub cached_slide_cues: std::sync::Arc<[coursecraft_course::SlideCue]>,
    /// Cached audio sources for the current revision + slide/layer.
    pub cached_audio_srcs: std::sync::Arc<[String]>,

    /// Groups shown collapsed (one folder row). View state only: not saved in the course.
    pub collapsed_groups: BTreeSet<String>,
    pub expanded_bullets: BTreeSet<String>,
    pub(crate) bullet_drag: Option<bullets::BulletDragState>,
    pub focused_bullet: Option<(String, usize)>,
    bullet_focus_id: Option<Id>,
    pub bullet_toggle_rects: HashMap<String, Rect>,
    pub bullet_row_rects: HashMap<(String, usize), Rect>,
    pub bullet_bar_rects: HashMap<(String, usize), Rect>,
    #[cfg(test)]
    pub(crate) bullet_ticks: HashMap<String, Vec<u32>>,
    /// Active drag of a group's summary bar.
    pub group_drag: Option<GroupBarDrag>,
    /// Group folder rows laid out last frame, keyed by group id (for tests).
    pub group_row_rects: HashMap<String, Rect>,
    /// Group summary bars laid out last frame, keyed by group id.
    pub group_bar_rects: HashMap<String, Rect>,
    /// Expand/collapse arrows laid out last frame, keyed by group id.
    pub group_toggle_rects: HashMap<String, Rect>,
    /// Group eye and lock buttons laid out last frame, keyed by group id.
    pub group_eye_rects: HashMap<String, Rect>,
    pub group_lock_rects: HashMap<String, Rect>,
    /// Active drag of an entrance or exit animation's length on a bar.
    pub anim_drag: Option<crate::timeline_bars::AnimDurationDrag>,
    /// Active drag of the horizontal scrollbar's thumb.
    pub hscroll_drag: Option<crate::timeline_bars::HScrollDrag>,
    /// The horizontal scrollbar's thumb as laid out last frame (for tests).
    pub hscroll_thumb_rect: Option<Rect>,
    /// Eye/toggle rects for base-slide objects shown while editing a layer, keyed by object id.
    pub base_hide_toggle_rects: HashMap<String, Rect>,
    /// Whether the "Base layer objects" section is collapsed while editing a layer.
    pub base_objects_collapsed: bool,
    /// Selected part or range of a clip on its bar, in file time (M109 s7).
    pub media_selection: Option<cuts::MediaPartSelection>,
    /// Mark start / Mark end file times at the playhead, by object id.
    pub media_mark_start: Option<(String, u64)>,
    pub media_mark_end: Option<(String, u64)>,
    /// Active Alt+drag of a range across a clip's bar.
    pub media_range_drag: Option<cuts::MediaRangeDrag>,
    /// Active drag of a removed part's edge.
    pub media_edge_drag: Option<cuts::MediaEdgeDrag>,
    /// Join hit rects from the last frame: (object id, removed part start_ms) -> rect.
    pub media_join_rects: HashMap<(String, u64), Rect>,
    /// Edge handle rects from the last frame: (object id, removed part start_ms, edge) -> rect.
    pub media_edge_handle_rects: HashMap<(String, u64, cuts::MediaEdge), Rect>,
    /// Active drag of a trim grip (M109 s8).
    pub media_trim_drag: Option<cuts::MediaTrimDrag>,
    /// Course revision at which the running edge or trim drag began:
    /// any later change cancels the drag instead of applying it.
    pub media_drag_revision: Option<u64>,
    /// True for the rest of the frame when a bar, range, edge or trim drag
    /// just finished on release/Escape, so part click widgets do not treat
    /// that release as a plain part click.
    pub(crate) media_drag_just_finished: bool,
    /// Trim grip rects from the last frame: (object id, edge) -> rect.
    pub media_trim_grip_rects: HashMap<(String, cuts::MediaEdge), Rect>,
    /// Trim grip widget ids from the last frame: (object id, edge) -> id.
    pub media_trim_grip_ids: HashMap<(String, cuts::MediaEdge), Id>,
    /// Kept part rects from the last frame: (object id, part start_ms) -> rect.
    pub media_part_rects: HashMap<(String, u64), Rect>,
    /// The media element holding keyboard focus (M109 s8).
    pub media_focus: Option<cuts::MediaFocusTarget>,
    /// Widget id of the last media element that held egui focus.
    pub media_focus_id: Option<Id>,
    /// The last arrow-key media edit, for one undo step per held-key burst.
    pub media_key_burst: Option<cuts::MediaKeyBurst>,
    /// Split at Playhead and Remove button rects in the timeline header (for tests).
    pub media_split_button_rect: Option<Rect>,
    pub media_remove_button_rect: Option<Rect>,
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            last_synced_revision: crate::SyncRevision::default(),
            last_synced_selection: crate::Selection::default(),
            duration_ms: 0,
            active_drag: None,
            active_row_drag: None,
            playhead_ms: 0,
            cue_drag: None,
            cue_selected: None,
            cue_rename: None,
            cue_marker_rects: HashMap::new(),
            focused: false,
            slide_cue_drag: None,
            slide_cue_selected: None,
            slide_cue_rename: None,
            pending_delete_cue: None,
            object_rename: None,
            slide_cue_rects: HashMap::new(),
            word_chip_rects: Vec::new(),
            word_snap_ms: Vec::new(),
            active_snap_ms: None,
            #[cfg(test)]
            snap_guide_x: None,
            panel_height: TIMELINE_PANEL_HEIGHT,
            panel_rect: None,
            duration_edit_rect: None,
            tab_rects: HashMap::new(),
            object_row_rects: HashMap::new(),
            object_bar_rects: HashMap::new(),
            object_left_handle_rects: HashMap::new(),
            object_right_handle_rects: HashMap::new(),
            ruler_label_rects: Vec::new(),
            comment_mark_rects: Vec::new(),
            play_button_rect: None,
            stop_button_rect: None,
            empty_track_rect: None,
            play_origin_ms: 0,
            timing_dialog: None,
            stagger_dialog: None,
            pending_clear_cues: None,
            zoom: 1.0,
            scale_changed: false,
            scroll_x: 0.0,
            cached_objects: std::sync::Arc::from([]),
            cached_slide_cues: std::sync::Arc::from([]),
            cached_audio_srcs: std::sync::Arc::from([]),
            collapsed_groups: BTreeSet::new(),
            expanded_bullets: BTreeSet::new(),
            bullet_drag: None,
            focused_bullet: None,
            bullet_focus_id: None,
            bullet_toggle_rects: HashMap::new(),
            bullet_row_rects: HashMap::new(),
            bullet_bar_rects: HashMap::new(),
            #[cfg(test)]
            bullet_ticks: HashMap::new(),
            group_drag: None,
            group_row_rects: HashMap::new(),
            group_bar_rects: HashMap::new(),
            group_toggle_rects: HashMap::new(),
            group_eye_rects: HashMap::new(),
            group_lock_rects: HashMap::new(),
            anim_drag: None,
            hscroll_drag: None,
            hscroll_thumb_rect: None,
            base_hide_toggle_rects: HashMap::new(),
            base_objects_collapsed: false,
            media_selection: None,
            media_mark_start: None,
            media_mark_end: None,
            media_range_drag: None,
            media_edge_drag: None,
            media_join_rects: HashMap::new(),
            media_edge_handle_rects: HashMap::new(),
            media_trim_drag: None,
            media_drag_revision: None,
            media_drag_just_finished: false,
            media_trim_grip_rects: HashMap::new(),
            media_trim_grip_ids: HashMap::new(),
            media_part_rects: HashMap::new(),
            media_focus: None,
            media_focus_id: None,
            media_key_burst: None,
            media_split_button_rect: None,
            media_remove_button_rect: None,
        }
    }
}

/// Snap radius for playhead dragging, in screen points.
pub const PLAYHEAD_SNAP_PX: f32 = 6.0;

/// Format `ms` in seconds with one decimal and an `"s"` suffix (for example `5.0 s`).
fn format_seconds(ms: u64) -> String {
    format!("{:.1} s", ms as f64 / 1000.0)
}

/// Format `ms` as `m:ss.d` (for example `0:03.2`).
#[must_use]
pub fn format_timeline_ms(ms: u32) -> String {
    let minutes = ms / 60_000;
    let seconds = (ms % 60_000) / 1000;
    let tenths = (ms % 1000) / 100;
    format!("{minutes}:{seconds:02}.{tenths}")
}

/// Playhead readout, for example `0:03.2 / 0:10.0`.
#[must_use]
pub fn format_timeline_readout(playhead_ms: u32, duration_ms: u32) -> String {
    format!(
        "{} / {}",
        format_timeline_ms(playhead_ms.min(duration_ms)),
        format_timeline_ms(duration_ms)
    )
}

// Snap the moving cue centre, even when the badge was grabbed off-centre.
fn dragged_cue_time(
    original: f64,
    travel: f32,
    width: f32,
    duration: u32,
    words: &[u32],
    shift: bool,
) -> (f64, Option<u32>) {
    let raw = original + f64::from(travel / width.max(1.0) * duration as f32);
    let x = raw as f32 / duration.max(100) as f32 * width;
    let word = if shift {
        None
    } else {
        nearest_cue_ms(x, 0.0, width, duration, words)
    };
    let snapped = match word {
        Some(ms) => f64::from(ms),
        None if shift => raw,
        None => (raw / 100.0).round() * 100.0,
    };
    (snapped.clamp(0.0, f64::from(duration)), word)
}

#[test]
fn cue_word_snap_uses_travel_from_badge_edge() {
    let travel = 343.0 - (200.0 - 7.0);
    let drag = |word| dragged_cue_time(2000.0, travel, 1000.0, 10000, &[word], false);
    assert_eq!(drag(3430), (3500.0, None));
    assert_eq!(drag(3500), (3500.0, Some(3500)));
}

/// Nearest cue time in `cue_ms` within [`PLAYHEAD_SNAP_PX`] points of `pointer_x`.
#[must_use]
pub fn nearest_cue_ms(
    pointer_x: f32,
    track_x: f32,
    track_width: f32,
    duration_ms: u32,
    cue_ms: &[u32],
) -> Option<u32> {
    let duration_ms = duration_ms.max(100);
    if !pointer_x.is_finite()
        || !track_x.is_finite()
        || !track_width.is_finite()
        || track_width <= 0.0
    {
        return None;
    }
    let mut nearest: Option<u32> = None;
    let mut nearest_dist = f32::INFINITY;
    for &cue in cue_ms {
        let cue = cue.min(duration_ms);
        let cue_x = track_x + ((cue as f32) / duration_ms as f32) * track_width;
        if !cue_x.is_finite() {
            continue;
        }
        let dist = (pointer_x - cue_x).abs();
        if dist <= PLAYHEAD_SNAP_PX && dist < nearest_dist {
            nearest = Some(cue);
            nearest_dist = dist;
        }
    }
    nearest.map(|cue| cue.min(duration_ms))
}

/// The playhead `pointer_x` asks for, snapping to the nearest cue within
/// [`PLAYHEAD_SNAP_PX`] points unless Shift is held.
#[must_use]
pub fn snapped_playhead_ms(
    pointer_x: f32,
    track_x: f32,
    track_width: f32,
    duration_ms: u32,
    cue_ms: &[u32],
    shift: bool,
) -> u32 {
    let duration_ms = duration_ms.max(100);
    if !pointer_x.is_finite()
        || !track_x.is_finite()
        || !track_width.is_finite()
        || track_width <= 0.0
    {
        return 0;
    }
    if !shift
        && let Some(cue) = nearest_cue_ms(pointer_x, track_x, track_width, duration_ms, cue_ms)
    {
        return cue;
    }
    let fraction = ((pointer_x - track_x) / track_width).clamp(0.0, 1.0);
    (fraction * duration_ms as f32)
        .round()
        .clamp(0.0, duration_ms as f32) as u32
}

/// Refresh each cached object's `has_transcript` from the transcript cache,
/// so a sidecar that arrives without a course revision change gains its row.
fn refresh_transcript_flags(editor: &mut Editor) {
    let srcs: Vec<(usize, String, bool)> = editor
        .ui
        .timeline
        .cached_objects
        .iter()
        .enumerate()
        .filter_map(|(index, object)| {
            object
                .media_src
                .as_ref()
                .map(|src| (index, src.clone(), object.has_transcript))
        })
        .collect();
    if srcs.is_empty() {
        return;
    }
    let mut changed: Vec<(usize, bool)> = Vec::new();
    for (index, src, current) in srcs {
        let has = editor.transcript_for(&src).is_some();
        if has != current {
            changed.push((index, has));
        }
    }
    if changed.is_empty() {
        return;
    }
    let objects = std::sync::Arc::make_mut(&mut editor.ui.timeline.cached_objects);
    for (index, has) in changed {
        if let Some(object) = objects.get_mut(index) {
            object.has_transcript = has;
        }
    }
}

impl TimelineState {
    pub(crate) fn clear_bullet_focus(&mut self, ctx: &egui::Context) {
        self.focused_bullet = None;
        if let Some(id) = self.bullet_focus_id.take() {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    }

    /// Re-sync duration edit buffer if selection or revision changed.
    pub fn sync(&mut self, course: &Course, selection: &crate::Selection, revision: u64) {
        if self.last_synced_revision.is(revision) && &self.last_synced_selection == selection {
            return;
        }
        let owner_changed = !self.last_synced_revision.is(revision)
            || self.last_synced_selection.slide != selection.slide
            || self.last_synced_selection.layer != selection.layer;
        if self.last_synced_selection.slide != selection.slide {
            self.object_rename = None;
        }
        if self.last_synced_selection.slide != selection.slide
            || self.last_synced_selection.layer != selection.layer
        {
            // A part selection belongs to the timeline it was made on.
            self.media_selection = None;
            self.media_mark_start = None;
            self.media_mark_end = None;
            self.media_range_drag = None;
            self.media_edge_drag = None;
            self.media_join_rects.clear();
            self.media_edge_handle_rects.clear();
            self.media_trim_drag = None;
            self.media_drag_revision = None;
            self.media_trim_grip_rects.clear();
            self.media_trim_grip_ids.clear();
            self.media_part_rects.clear();
            self.media_focus = None;
            self.media_focus_id = None;
            self.media_key_burst = None;
        } else if let Some(sel_oid) = self
            .media_selection
            .as_ref()
            .map(|sel| sel.object_id.clone())
            && (selection.is_multi() || selection.object.as_deref() != Some(sel_oid.as_str()))
        {
            // Deselecting a clip or extending into a multi-selection clears
            // its part selection so Delete acts on the object selection.
            self.media_selection = None;
            if self
                .media_mark_start
                .as_ref()
                .is_some_and(|(id, _)| id == &sel_oid)
            {
                self.media_mark_start = None;
            }
            if self
                .media_mark_end
                .as_ref()
                .is_some_and(|(id, _)| id == &sel_oid)
            {
                self.media_mark_end = None;
            }
            if self
                .media_focus
                .as_ref()
                .is_some_and(|focus| focus.object_id == sel_oid)
            {
                self.media_focus = None;
                self.media_focus_id = None;
            }
        }
        if self.last_synced_selection.slide != selection.slide
            || self.last_synced_selection.layer != selection.layer
        {
            self.group_drag = None;
            self.focused_bullet = None;
            self.bullet_focus_id = None;
        }
        if owner_changed {
            self.bullet_drag = None;
        }
        self.last_synced_revision.set(revision);
        self.last_synced_selection = selection.clone();

        if let Some(slide) = course.slide(&selection.slide) {
            if owner_changed {
                #[cfg(test)]
                crate::guard_counters::note_timeline_list_rebuild();
                let layer = selection.layer.as_deref().and_then(|lid| slide.layer(lid));
                let objs = match (&selection.layer, layer) {
                    (Some(_), Some(l)) => l.objects.as_slice(),
                    (Some(_), None) => &[],
                    (None, _) => slide.objects.as_slice(),
                };
                self.cached_objects = objs
                    .iter()
                    .map(|object| CachedTimelineObject {
                        label: crate::triggers::object_name(slide, &object.id),
                        ..CachedTimelineObject::from(object)
                    })
                    .collect();
                let mut cues = match (&selection.layer, layer) {
                    (Some(_), Some(l)) => l.cue_points.clone(),
                    (Some(_), None) => Vec::new(),
                    (None, _) => slide.cue_points.clone(),
                };
                cues.sort_by_key(|c| c.at_ms);
                self.cached_slide_cues = cues.into();
                self.cached_audio_srcs = objs
                    .iter()
                    .filter_map(|o| match &o.kind {
                        coursecraft_course::ObjectKind::Audio { src, .. } => Some(src.clone()),
                        _ => None,
                    })
                    .collect();
            }
            if let Some(ref lid) = selection.layer
                && let Some(layer) = slide.layer(lid)
            {
                self.duration_ms = layer.duration_ms;
                return;
            }
            self.duration_ms = slide.duration_ms;
        } else if owner_changed {
            self.cached_objects = std::sync::Arc::from([]);
            self.cached_slide_cues = std::sync::Arc::from([]);
            self.cached_audio_srcs = std::sync::Arc::from([]);
        }
    }
}

/// A 1 px hairline across the whole bottom panel, bleeding through its horizontal inner margin.
/// `compact` keeps it close to its neighbours, so a low window shows one more row.
fn bleed_separator(ui: &mut Ui, compact: bool) {
    let space = if compact {
        0.0
    } else {
        ui.spacing().item_spacing.y
    };
    let p = coursecraft_render::palette(ui.ctx());
    ui.add_space(space);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    let bleed = coursecraft_render::PANEL_MARGIN;
    ui.painter().line_segment(
        [
            pos2(rect.left() - bleed, rect.center().y),
            pos2(rect.right() + bleed, rect.center().y),
        ],
        Stroke::new(1.0, p.border),
    );
    ui.add_space(space);
}

/// Hidden and locked object IDs on the active slide: its own objects and those
/// of every layer, so "Show all" and "Unlock all" mean the whole slide.
pub(crate) fn hidden_and_locked_ids(
    course: &Course,
    selection: &crate::Selection,
) -> (Vec<String>, Vec<String>) {
    let Some(slide) = course.slide(&selection.slide) else {
        return (Vec::new(), Vec::new());
    };
    let objs = || {
        slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
    };
    let hidden_ids = objs()
        .filter(|o| o.editor_hidden)
        .map(|o| o.id.clone())
        .collect();
    let locked_ids = objs().filter(|o| o.locked).map(|o| o.id.clone()).collect();
    (hidden_ids, locked_ids)
}

/// Width kept free at the right of the timeline header for the duration
/// field and the collapse button.
const HEADER_DURATION_WIDTH: f32 = 116.0;

/// Width of a row of [`media_header_button`]s with these labels.
fn media_header_width(ui: &Ui, labels: &[&str]) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    labels
        .iter()
        .map(|label| {
            let text = ui.painter().layout_no_wrap(
                (*label).to_owned(),
                font.clone(),
                Color32::PLACEHOLDER,
            );
            text.size().x + ui.spacing().button_padding.x * 2.0 + ui.spacing().item_spacing.x
        })
        .sum()
}

/// A text button in the timeline header for a clip cut action, drawn
/// disabled with its reason when the action cannot run.
fn media_header_button(
    ui: &mut Ui,
    label: &str,
    state: &Result<(), String>,
    hover: &str,
) -> egui::Response {
    let btn = egui::Button::new(label).min_size(vec2(0.0, coursecraft_render::CONTROL_COMPACT));
    match state {
        Ok(()) => ui.add(btn).on_hover_text(hover),
        Err(reason) => ui
            .add_enabled(false, btn)
            .on_disabled_hover_text(reason.clone()),
    }
}

fn timeline_header_quick_button(
    ui: &mut Ui,
    icon: coursecraft_render::Icon,
    label: &str,
    tooltip: &str,
) -> egui::Response {
    let p = coursecraft_render::palette(ui.ctx());
    let btn = egui::Button::new(
        coursecraft_render::icon_text(icon, label)
            .color(p.accent_text)
            .size(coursecraft_render::SIZE_BODY),
    )
    .fill(Color32::TRANSPARENT)
    .stroke(Stroke::NONE)
    .corner_radius(coursecraft_render::RADIUS_SM as u8)
    .min_size(vec2(0.0, coursecraft_render::CONTROL_COMPACT));
    ui.add(btn)
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[allow(clippy::too_many_arguments)]
fn render_timeline_header(
    editor: &mut Editor,
    ui: &mut Ui,
    slide_id: &str,
    _owner_title: &str,
    owner_duration: u32,
    is_layer: bool,
    selected_layer_id: Option<&str>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let is_dark = coursecraft_render::theme_mode(ui.ctx()) == coursecraft_render::ThemeMode::Dark;
    let seg_selected_fill = if is_dark { p.pressed } else { p.raised };

    ui.horizontal(|ui| {
        let mut tabs = vec![BottomTab::Timeline];
        // Docked, each bottom tab is a dock panel with its own dock tab.
        if editor.ui.dock.enabled {
            tabs.clear();
        } else if !editor.ui.master_view {
            tabs.extend([BottomTab::States, BottomTab::Triggers, BottomTab::Variables]);
            // A draw slide has no question panel.
            let slide_is_draw = editor
                .session
                .course
                .slide(&editor.selection.slide)
                .is_some_and(|slide| slide.draw.is_some());
            if !slide_is_draw || crate::question::has_multi_question_selection(editor) {
                tabs.push(BottomTab::Question);
            }
        } else {
            // A master has states, triggers and the built-in variables, but no question.
            tabs.extend([BottomTab::States, BottomTab::Triggers, BottomTab::Variables]);
            if editor.ui.bottom_tab == BottomTab::Question {
                editor.ui.bottom_tab = BottomTab::Timeline;
            }
        }
        editor.ui.timeline.tab_rects.clear();
        if !tabs.is_empty() {
            egui::Frame::NONE
                // In light, the white thumb needs a tinted track to show against.
                .fill(if is_dark { p.input } else { p.hover })
                .corner_radius(coursecraft_render::RADIUS_MD as u8)
                .inner_margin(egui::Margin::same(2))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    // The selected tab's fill glides to it; painted behind the tabs once they are laid out.
                    let thumb_slot = ui.painter().add(egui::Shape::Noop);
                    let mut selected_rect = None;
                    for tab in tabs {
                        let is_sel = editor.ui.bottom_tab == tab;
                        // Hover uses last frame's rect, so the text and fill change before layout.
                        let hot = !is_sel
                            && ui.is_enabled()
                            && editor
                                .ui
                                .timeline
                                .tab_rects
                                .get(tab.name())
                                .is_some_and(|r| ui.rect_contains_pointer(*r));
                        let text = if is_sel || hot {
                            RichText::new(tab.name()).color(p.text)
                        } else {
                            RichText::new(tab.name()).color(p.text_secondary)
                        };
                        // One step above the track: `hover` on the dark `input` track, `pressed` on
                        // the light `hover` track.
                        let hover_tab_fill = if is_dark { p.hover } else { p.pressed };
                        let btn = egui::Button::new(text)
                            .fill(if hot {
                                hover_tab_fill
                            } else {
                                Color32::TRANSPARENT
                            })
                            .corner_radius(coursecraft_render::RADIUS_SM as u8)
                            .min_size(vec2(0.0, 22.0));
                        let tab_btn = ui.add(btn);
                        if is_sel {
                            selected_rect = Some(tab_btn.rect);
                        }
                        editor
                            .ui
                            .timeline
                            .tab_rects
                            .insert(tab.name().to_string(), tab_btn.rect);
                        if tab_btn.clicked() {
                            editor.ui.bottom_tab = tab;
                        }
                    }
                    if let Some(target) = selected_rect {
                        let ctx = ui.ctx().clone();
                        let id = ui.scope_id().with("bottom_tab_thumb");
                        let left = ctx.animate_value_with_time(id.with("l"), target.left(), 0.14);
                        let right = ctx.animate_value_with_time(id.with("r"), target.right(), 0.14);
                        let thumb = Rect::from_x_y_ranges(left..=right, target.y_range());
                        ui.painter().set(
                            thumb_slot,
                            egui::Shape::rect_filled(
                                thumb,
                                CornerRadius::same(coursecraft_render::RADIUS_SM as u8),
                                seg_selected_fill,
                            ),
                        );
                    }
                });
        }

        // Timeline Play/Pause plus the playhead readout. Play is
        // authoring-only (M12 step 2): it never runs triggers, cues,
        // layers or states, and never changes the document, so nothing
        // here goes on the undo stack. Space does the same when no
        // text field has focus (handled in `Editor::show`).
        let playing = editor.timeline_playback.is_playing();
        let (icon, tooltip) = if playing {
            (coursecraft_render::Icon::Pause, "Pause timeline (Space)")
        } else {
            (coursecraft_render::Icon::Play, "Play timeline (Space)")
        };
        let play_resp = crate::widgets::icon_button(ui, icon, tooltip);
        editor.ui.timeline.play_button_rect = Some(play_resp.rect);
        if play_resp.clicked() {
            editor.toggle_timeline_playback(owner_duration);
        }
        // Always enabled: with nothing to stop it is a no-op, so no disabled state to explain.
        let stop_resp = crate::widgets::icon_button(
            ui,
            coursecraft_render::Icon::Square,
            tl!("Stop timeline: back to where Play started"),
        );
        editor.ui.timeline.stop_button_rect = Some(stop_resp.rect);
        if stop_resp.clicked() {
            editor.stop_timeline_playback(owner_duration);
        }
        // Clip cutting (M109 s7): split the selected clip at the playhead,
        // or remove its selected part. Each says why when it cannot run.
        // In a narrow panel the readout gives way first, then the long
        // Split label; a panel too small even for that has both in the
        // bar's context menu.
        let split_long = tl!("Split at playhead");
        // Only a timeline with a video or sound has something to cut.
        let has_clip = editor
            .ui
            .timeline
            .cached_objects
            .iter()
            .any(|object| object.media_src.is_some());
        let split_label = [split_long, tl!("Split")].into_iter().find(|label| {
            has_clip
                && media_header_width(ui, &[label, tl!("Remove")]) + HEADER_DURATION_WIDTH
                    <= ui.available_width()
        });
        if let Some(split_label) = split_label {
            let split_state = cuts::split_at_playhead(editor).map(|_| ());
            let split_resp = media_header_button(
                ui,
                split_label,
                &split_state,
                tl!("Split the selected clip at the playhead"),
            );
            split_resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, split_state.is_ok(), split_long)
            });
            editor.ui.timeline.media_split_button_rect = Some(split_resp.rect);
            if split_resp.clicked() {
                cuts::split_selected_at_playhead(editor);
            }
            let remove_state = cuts::remove_state(editor);
            let remove_resp = media_header_button(
                ui,
                tl!("Remove"),
                &remove_state,
                tl!("Remove the selected part of the clip"),
            );
            editor.ui.timeline.media_remove_button_rect = Some(remove_resp.rect);
            if remove_resp.clicked() {
                cuts::remove_selected_part(editor);
            }
        } else {
            editor.ui.timeline.media_split_button_rect = None;
            editor.ui.timeline.media_remove_button_rect = None;
        }
        let readout = format_timeline_readout(editor.ui.timeline.playhead_ms, owner_duration);
        // In a narrow panel (a docked timeline under the canvas) the readout
        // gives way to the duration field rather than overlap it.
        let readout_w = ui
            .painter()
            .layout_no_wrap(
                readout.clone(),
                egui::TextStyle::Body.resolve(ui.style()),
                p.text_secondary,
            )
            .size()
            .x;
        if ui.available_width() >= readout_w + 140.0 {
            ui.label(RichText::new(readout).color(p.text_secondary));
        }

        let (hidden_ids, locked_ids) =
            hidden_and_locked_ids(&editor.session.course, &editor.selection);
        if !hidden_ids.is_empty() {
            let count = hidden_ids.len().to_string();
            let label = craft_i18n::fmt(tl!("Show all ({n})"), &[("n", count.as_str())]);
            if timeline_header_quick_button(
                ui,
                coursecraft_render::Icon::Eye,
                &label,
                tl!("Show all hidden objects on this slide"),
            )
            .clicked()
            {
                actions.push((
                    "object.hide_in_editor",
                    serde_json::json!({
                        "slide": slide_id,
                        "objects": hidden_ids,
                        "hidden": false,
                    }),
                ));
            }
        }
        if !locked_ids.is_empty() {
            let count = locked_ids.len().to_string();
            let label = craft_i18n::fmt(tl!("Unlock all ({n})"), &[("n", count.as_str())]);
            if timeline_header_quick_button(
                ui,
                coursecraft_render::Icon::LockOpen,
                &label,
                tl!("Unlock all locked objects on this slide"),
            )
            .clicked()
            {
                actions.push((
                    "object.lock",
                    serde_json::json!({
                        "slide": slide_id,
                        "objects": locked_ids,
                        "locked": false,
                    }),
                ));
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            crate::dock::show_bottom_collapse_button(editor, ui);
            let dur_val = crate::properties::duration_ms_drag(
                ui,
                &mut editor.ui.timeline.duration_ms,
                100..=86_400_000,
                0.1,
            );
            editor.ui.timeline.duration_edit_rect = Some(dur_val.rect);
            let enter = dur_val.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (dur_val.drag_stopped() || dur_val.lost_focus() || enter)
                && editor.ui.timeline.duration_ms != owner_duration
            {
                if is_layer {
                    if let Some(lid) = selected_layer_id {
                        actions.push((
                            "layer.update",
                            serde_json::json!({
                                "slide": slide_id,
                                "layer": lid,
                                "duration_ms": editor.ui.timeline.duration_ms,
                            }),
                        ));
                    }
                } else {
                    actions.push((
                        "slide.update",
                        serde_json::json!({
                            "slide": slide_id,
                            "duration_ms": editor.ui.timeline.duration_ms,
                        }),
                    ));
                }
            }

            let dur_label = tl!("Duration");
            let dur_w = ui
                .painter()
                .layout_no_wrap(
                    dur_label.to_owned(),
                    egui::FontId::proportional(coursecraft_render::SIZE_CAPTION),
                    p.text_secondary,
                )
                .size()
                .x;
            if ui.available_width() >= dur_w + 10.0 {
                ui.label(coursecraft_render::caption(dur_label).color(p.text_secondary));
            }
            // The empty part of the track has the same choice in its menu.
            if ui.available_width() >= 34.0 {
                let toggle = crate::widgets::icon_toggle(
                    ui,
                    coursecraft_render::Icon::ArrowsOut,
                    editor.ui.timeline_scale.fixed,
                    crate::timeline_scale::tip(),
                );
                if toggle.clicked() {
                    crate::timeline_scale::toggle(editor);
                }
            }
        });
    });
}

fn visible_ruler_ticks(
    duration_ms: u32,
    track_min_x: f32,
    track_width: f32,
    vis_min_x: f32,
    vis_max_x: f32,
) -> Vec<u32> {
    if duration_ms == 0
        || !track_width.is_finite()
        || track_width <= 0.0
        || !vis_min_x.is_finite()
        || !vis_max_x.is_finite()
        || vis_max_x < vis_min_x
    {
        return Vec::new();
    }
    let half_second_px = 500.0 / duration_ms as f32 * track_width;
    let tick_step: u32 = if half_second_px >= 120.0 {
        100
    } else if half_second_px >= 4.0 {
        500
    } else {
        const STEPS: &[u32] = &[
            1_000, 2_000, 5_000, 10_000, 15_000, 30_000, 60_000, 120_000, 300_000, 600_000,
            1_800_000, 3_600_000, 7_200_000, 14_400_000, 28_800_000, 86_400_000,
        ];
        STEPS
            .iter()
            .copied()
            .find(|&step| (step as f64 / duration_ms as f64) * track_width as f64 >= 4.0)
            .unwrap_or_else(|| {
                ((4.0 / track_width as f64) * duration_ms as f64)
                    .ceil()
                    .clamp(1.0, u32::MAX as f64) as u32
            })
    };
    let start_frac = ((vis_min_x - track_min_x) as f64 / track_width as f64).clamp(0.0, 1.0);
    let end_frac = ((vis_max_x - track_min_x) as f64 / track_width as f64).clamp(0.0, 1.0);
    let start_ms = (start_frac * duration_ms as f64).floor() as u32;
    let end_ms = (end_frac * duration_ms as f64)
        .ceil()
        .min(duration_ms as f64) as u32;
    let mut ms_tick = (start_ms / tick_step) * tick_step;
    let mut ticks = Vec::new();
    while ms_tick <= end_ms {
        ticks.push(ms_tick);
        let next = ms_tick.saturating_add(tick_step);
        if next <= ms_tick {
            break;
        }
        ms_tick = next;
    }
    ticks
}

fn render_time_ruler(
    painter: &egui::Painter,
    track_rect: Rect,
    ruler_rect: Rect,
    duration_ms: u32,
    track_width: f32,
    total_area: Rect,
    label_rects: &mut Vec<Rect>,
) {
    let p = coursecraft_render::palette(painter.ctx());
    painter.rect_filled(ruler_rect, CornerRadius::ZERO, p.panel);
    painter.line_segment(
        [
            pos2(total_area.min.x, ruler_rect.max.y),
            pos2(total_area.max.x, ruler_rect.max.y),
        ],
        Stroke::new(1.0, p.border),
    );
    if duration_ms == 0 || !track_width.is_finite() || track_width <= 0.0 {
        return;
    }

    let ms_to_x =
        |ms: u32| -> f32 { track_rect.min.x + (ms as f32 / duration_ms as f32) * track_width };

    // Ticks and grid lines stay in the track when it is zoomed and scrolled.
    let label_painter = painter;
    let clipped_rect = painter.clip_rect().intersect(Rect::from_x_y_ranges(
        ruler_rect.x_range(),
        painter.clip_rect().y_range(),
    ));
    let painter = &painter.with_clip_rect(clipped_rect);
    let vis_min_x = clipped_rect.min.x;
    let vis_max_x = clipped_rect.max.x;
    // Label every 1, 2, 5, 10, ... seconds, whatever keeps labels about 40 px apart.
    let second_px = 1000.0 / duration_ms.max(1) as f32 * track_width;
    let label_every_s: u32 = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600]
        .into_iter()
        .find(|step| *step as f32 * second_px >= 40.0)
        .unwrap_or(600);
    let mut last_label_right = f32::NEG_INFINITY;
    for ms_tick in visible_ruler_ticks(
        duration_ms,
        track_rect.min.x,
        track_width,
        vis_min_x,
        vis_max_x,
    ) {
        let x = ms_to_x(ms_tick);
        let is_sec = ms_tick.is_multiple_of(1000);
        let labelled = is_sec && (ms_tick / 1000).is_multiple_of(label_every_s);
        let tick_h = if is_sec { 12.0 } else { 6.0 };
        painter.line_segment(
            [
                pos2(x, ruler_rect.max.y - tick_h),
                pos2(x, ruler_rect.max.y),
            ],
            Stroke::new(1.0, p.text_tertiary),
        );
        if labelled && (ruler_rect.min.x - 0.5..=ruler_rect.max.x + 0.5).contains(&x) {
            let galley = label_painter.layout_no_wrap(
                format!("{}s", ms_tick / 1000),
                FontId::proportional(11.0),
                p.text_tertiary,
            );
            // Keep every label inside the ruler: right-align the last label to the
            // edge instead of letting it run past the panel.
            let max_x = (ruler_rect.max.x - galley.size().x).max(ruler_rect.min.x);
            let label_x = (x + 2.0).clamp(ruler_rect.min.x, max_x);
            // The last label is pulled in to the edge; drop it rather than draw
            // it on top of the one before.
            if label_x >= last_label_right + 4.0 {
                let label_pos = pos2(label_x, ruler_rect.min.y + 2.0);
                last_label_right = label_x + galley.size().x;
                label_rects.push(Rect::from_min_size(label_pos, galley.size()));
                label_painter.galley(label_pos, galley, p.text_tertiary);
            }
        }
        painter.line_segment(
            [pos2(x, ruler_rect.max.y), pos2(x, total_area.max.y)],
            Stroke::new(1.0, p.border),
        );
    }
}

/// The cursor shown while a timeline bar drag is active: a closed hand to move, a
/// horizontal resize cursor to trim either edge.
fn timeline_drag_cursor(op: TimelineDragOp) -> CursorIcon {
    match op {
        TimelineDragOp::Move => CursorIcon::Grabbing,
        TimelineDragOp::ResizeStart | TimelineDragOp::ResizeEnd => CursorIcon::ResizeHorizontal,
    }
}

pub(crate) struct ActiveDragContext<'a> {
    duration_ms: u32,
    track_x: f32,
    track_width: f32,
    cue_ms: &'a [u32],
    word_snap_ms: &'a [u32],
    slide_id: &'a str,
}

fn handle_active_drag(
    editor: &mut Editor,
    ui: &mut Ui,
    ctx: &ActiveDragContext<'_>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let ActiveDragContext {
        duration_ms,
        track_x,
        track_width,
        cue_ms,
        word_snap_ms,
        slide_id,
    } = *ctx;
    // Cue times and word starts are both snap targets (Shift bypasses both).
    let mut snap_targets: Vec<u32> = cue_ms.to_vec();
    snap_targets.extend_from_slice(word_snap_ms);
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        editor.ui.timeline.active_drag = None;
        return;
    }

    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
    let pointer_down = ui.input(|i| i.pointer.primary_down());
    let is_shift = ui.input(|i| i.modifiers.shift);

    let Some(ref mut drag) = editor.ui.timeline.active_drag else {
        return;
    };

    if pointer_down {
        // Keep the drag cursor while the pointer is held, even off the bar.
        ui.ctx().set_cursor_icon(timeline_drag_cursor(drag.op));
    }

    if pointer_down && let Some(pos) = pointer_pos {
        let delta_x = pos.x - drag.start_pointer_x;
        let snap_step: i64 = if is_shift { 10 } else { 100 };
        let delta_ms_raw = (delta_x / track_width * duration_ms as f32).round() as i64;
        let delta_ms = (delta_ms_raw / snap_step) * snap_step;
        let ms_to_x = |ms: i64| -> f32 { track_x + (ms as f32 / duration_ms as f32) * track_width };

        match drag.op {
            TimelineDragOp::ResizeStart => {
                let eff_end = drag.orig_end_ms.unwrap_or(drag.orig_duration_ms);
                let max_start = eff_end.saturating_sub(snap_step as u32);
                let raw_unrounded = drag.orig_start_ms as i64 + delta_ms_raw;
                let snapped_cue = if is_shift {
                    None
                } else {
                    nearest_cue_ms(
                        ms_to_x(raw_unrounded),
                        track_x,
                        track_width,
                        duration_ms,
                        &snap_targets,
                    )
                };
                let new_start = snapped_cue
                    .map(i64::from)
                    .unwrap_or(drag.orig_start_ms as i64 + delta_ms);
                drag.current_start_ms = new_start.clamp(0, max_start as i64) as u32;
                // The guide only claims a snap the clamped edge actually reached.
                if snapped_cue == Some(drag.current_start_ms) {
                    editor.ui.timeline.active_snap_ms = snapped_cue;
                }
                drag.current_end_ms = drag.orig_end_ms;
            }
            TimelineDragOp::ResizeEnd => {
                let eff_end = drag.orig_end_ms.unwrap_or(drag.orig_duration_ms);
                let min_end = drag.orig_start_ms.saturating_add(snap_step as u32);
                let max_end = drag.orig_duration_ms.max(min_end);
                let raw_unrounded = eff_end as i64 + delta_ms_raw;
                let snapped_cue = if is_shift {
                    None
                } else {
                    nearest_cue_ms(
                        ms_to_x(raw_unrounded),
                        track_x,
                        track_width,
                        duration_ms,
                        &snap_targets,
                    )
                };
                let raw_end = snapped_cue
                    .map(i64::from)
                    .unwrap_or(eff_end as i64 + delta_ms);
                let new_end =
                    coursecraft_course::safe_clamp_ord(raw_end, min_end as i64, max_end as i64)
                        as u32;
                // The guide only claims a snap the clamped edge actually reached.
                if snapped_cue == Some(new_end) {
                    editor.ui.timeline.active_snap_ms = snapped_cue;
                }
                drag.current_start_ms = drag.orig_start_ms;
                drag.current_end_ms = Some(new_end);
            }
            TimelineDragOp::Move => {
                if let Some(orig_end) = drag.orig_end_ms {
                    let len = orig_end
                        .saturating_sub(drag.orig_start_ms)
                        .max(snap_step as u32);
                    let max_start = drag.orig_duration_ms.saturating_sub(len);
                    let raw_unrounded = drag.orig_start_ms as i64 + delta_ms_raw;
                    let snapped_start_cue = if is_shift {
                        None
                    } else {
                        nearest_cue_ms(
                            ms_to_x(raw_unrounded),
                            track_x,
                            track_width,
                            duration_ms,
                            &snap_targets,
                        )
                    };
                    let snapped_end_cue = if is_shift {
                        None
                    } else {
                        nearest_cue_ms(
                            ms_to_x(raw_unrounded + i64::from(len)),
                            track_x,
                            track_width,
                            duration_ms,
                            &snap_targets,
                        )
                    };
                    let snapped_start = snapped_start_cue
                        .map(i64::from)
                        .or_else(|| snapped_end_cue.map(|cue| i64::from(cue.saturating_sub(len))));
                    let raw_start = snapped_start.unwrap_or(drag.orig_start_ms as i64 + delta_ms);
                    let new_start = raw_start.clamp(0, max_start as i64) as u32;
                    // The guide only claims a snap an edge actually landed on:
                    // clamping to the slide can put both edges off the cue.
                    if snapped_start_cue == Some(new_start) {
                        editor.ui.timeline.active_snap_ms = snapped_start_cue;
                    } else if snapped_end_cue == Some(new_start + len) {
                        editor.ui.timeline.active_snap_ms = snapped_end_cue;
                    }
                    drag.current_start_ms = new_start;
                    drag.current_end_ms = Some(new_start + len);
                } else {
                    let max_start = drag.orig_duration_ms.saturating_sub(snap_step as u32);
                    let raw_unrounded = drag.orig_start_ms as i64 + delta_ms_raw;
                    let snapped_cue = if is_shift {
                        None
                    } else {
                        nearest_cue_ms(
                            ms_to_x(raw_unrounded),
                            track_x,
                            track_width,
                            duration_ms,
                            &snap_targets,
                        )
                    };
                    let raw_start = snapped_cue
                        .map(i64::from)
                        .unwrap_or(drag.orig_start_ms as i64 + delta_ms);
                    let new_start = raw_start.clamp(0, max_start as i64) as u32;
                    // The guide only claims a snap the clamped edge actually reached.
                    if snapped_cue == Some(new_start) {
                        editor.ui.timeline.active_snap_ms = snapped_cue;
                    }
                    drag.current_start_ms = new_start;
                    drag.current_end_ms = None;
                }
                if !drag.companions.is_empty() {
                    // Every selected object moves by the same amount and stays on the timeline.
                    let (lo, hi) =
                        group_shift_limits(&drag.companions, duration_ms, snap_step as u32);
                    let shift = drag.move_shift_ms().clamp(lo, hi);
                    drag.current_start_ms = shifted_ms(drag.orig_start_ms, shift);
                    drag.current_end_ms = drag.orig_end_ms.map(|end| shifted_ms(end, shift));
                }
            }
        }
    } else if !pointer_down {
        let finished_drag = editor.ui.timeline.active_drag.take();
        if let Some(drag) = finished_drag.as_ref().filter(|d| !d.companions.is_empty()) {
            // The whole selection moves in one undo step.
            let shift = drag.move_shift_ms();
            if shift != 0 {
                let own = Timing {
                    start_ms: drag.orig_start_ms,
                    end_ms: drag.orig_end_ms,
                };
                let steps: Vec<(String, Json)> = std::iter::once((&drag.object_id, own))
                    .chain(drag.companions.iter().map(|(id, timing)| (id, *timing)))
                    .map(|(id, timing)| {
                        let moved = Timing {
                            start_ms: shifted_ms(timing.start_ms, shift),
                            end_ms: timing.end_ms.map(|end| shifted_ms(end, shift)),
                        };
                        (
                            "object.update".to_owned(),
                            serde_json::json!({ "slide": slide_id, "object": id, "timing": moved }),
                        )
                    })
                    .collect();
                editor.run_batch(&steps);
                // A moved bar was a drag, not a click on a part.
                editor.ui.timeline.media_drag_just_finished = true;
                cuts::clear_selection_for(editor, &drag.object_id);
                for (id, _) in &drag.companions {
                    cuts::clear_selection_for(editor, id);
                }
            }
        } else if let Some(drag) = finished_drag {
            let new_timing = Timing {
                start_ms: drag.current_start_ms,
                end_ms: drag.current_end_ms,
            };
            let orig_timing = Timing {
                start_ms: drag.orig_start_ms,
                end_ms: drag.orig_end_ms,
            };
            if new_timing != orig_timing {
                // A moved bar was a drag, not a click on a part.
                editor.ui.timeline.media_drag_just_finished = true;
                cuts::clear_selection_for(editor, &drag.object_id);
                actions.push((
                    "object.update",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": drag.object_id,
                        "timing": new_timing,
                    }),
                ));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_bar_or_preview(
    editor: &Editor,
    painter: &egui::Painter,
    oid: &str,
    bar_rect: Rect,
    row_y: f32,
    is_selected: bool,
    eff_start: u32,
    timing: &Timing,
    duration_ms: u32,
    track_width: f32,
    track_rect: Rect,
) {
    let p = coursecraft_render::palette(painter.ctx());
    let is_dragging_this = editor
        .ui
        .timeline
        .active_drag
        .as_ref()
        .map(|d| d.object_id == oid)
        .unwrap_or(false);

    let ms_to_x =
        |ms: u32| -> f32 { track_rect.min.x + (ms as f32 / duration_ms as f32) * track_width };

    if is_dragging_this && let Some(ref drag) = editor.ui.timeline.active_drag {
        painter.rect_filled(bar_rect, CornerRadius::same(4), p.accent_subtle);

        let p_start_x = ms_to_x(drag.current_start_ms);
        let p_end_x = ms_to_x(drag.current_end_ms.unwrap_or(duration_ms)).max(p_start_x + 6.0);
        let preview_rect =
            Rect::from_min_max(pos2(p_start_x, row_y + 4.0), pos2(p_end_x, row_y + 24.0));

        painter.rect_filled(preview_rect, CornerRadius::same(4), p.accent);
        painter.rect_stroke(
            preview_rect,
            CornerRadius::same(4),
            // `text` is the strongest ink on the track in both themes; white vanished
            // on the light track.
            Stroke::new(1.5, p.text),
            StrokeKind::Outside,
        );

        let preview_label = format!(
            "{} - {}",
            format_seconds(u64::from(drag.current_start_ms)),
            drag.current_end_ms
                .map(|e| format_seconds(u64::from(e)))
                .unwrap_or_else(|| "end".to_owned())
        );
        painter.text(
            preview_rect.center(),
            Align2::CENTER_CENTER,
            preview_label,
            FontId::proportional(11.0),
            Color32::WHITE,
        );
    } else {
        let radius = CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
        // `hover` keeps `text_secondary` labels on the bar at 4.5:1 or more.
        let bar_color = if is_selected { p.accent } else { p.hover };
        painter.rect_filled(bar_rect, radius, bar_color);
        paint_animation_marks(
            editor,
            painter,
            oid,
            bar_rect,
            timing,
            duration_ms,
            &ms_to_x,
        );

        let waveform = audio_waveform_for_object(editor, oid);
        if let Some((obj, _)) = editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|s| s.object(oid))
        {
            // An audio bar shows its waveform; the icon alone keeps it readable.
            let show_text = waveform
                .as_ref()
                .is_none_or(|(peaks, _, _, _, _)| peaks.is_empty());
            crate::timeline_bars::paint_bar_label(painter, obj, bar_rect, is_selected, show_text);
        }

        if let Some((peaks, file_dur_ms, trim, media_cuts, rate)) = waveform
            && !peaks.is_empty()
            && bar_rect.width() >= 4.0
        {
            let shift = group_drag_shift(editor, oid);
            let eff_end = timing
                .end_ms
                .map_or(duration_ms, |end| shifted_ms(end, shift));
            // A clip at twice its speed shows twice as much of the file.
            let bar_len_ms =
                (f64::from(eff_end.saturating_sub(eff_start)) * f64::from(rate)).round() as u64;
            // One segment per kept part, at real time scale: removed
            // parts draw no peaks and take no width.
            let segments = match file_dur_ms {
                Some(dur) if dur > 0 && media_cuts.is_empty() => {
                    audio_waveform_window(dur, bar_len_ms, trim)
                        .map_or_else(Vec::new, |(ps, pe, fill)| vec![(ps, pe, 0.0, fill)])
                }
                Some(dur) if dur > 0 => {
                    cuts::audio_waveform_segments(dur, bar_len_ms, trim, media_cuts)
                }
                _ => vec![(0.0, 1.0, 0.0, 1.0)],
            };
            for (peak_start_frac, peak_end_frac, bar_start_frac, bar_fill_frac) in segments {
                let wf_painter = painter.with_clip_rect(painter.clip_rect().intersect(bar_rect));
                let center_y = bar_rect.center().y;
                let max_half_h = (bar_rect.height() * 0.42).max(1.0);
                // White reads on the accent fill of a selected bar; an unselected bar is
                // `pressed`, which is light in the light theme, so it takes theme ink.
                let wf_color = if is_selected {
                    Color32::from_white_alpha(175)
                } else {
                    p.text_secondary
                };
                let stroke = Stroke::new(1.0, wf_color);
                let step = 2.0_f32;
                let seg_x0 = bar_rect.min.x + bar_rect.width() * bar_start_frac;
                let wf_width = (bar_rect.width() * bar_fill_frac).max(1.0);
                let wf_max_x = (seg_x0 + wf_width).min(bar_rect.max.x - 1.0);
                let peak_span = (peak_end_frac - peak_start_frac).max(0.0);
                let n = peaks.len();
                // Draw only what is visible: a zoomed-in bar can be far wider
                // than the panel, and the clip would discard the rest.
                let visible = wf_painter.clip_rect();
                let first_x = seg_x0 + 1.0;
                let skipped = ((visible.min.x - first_x) / step).floor().max(0.0);
                let mut x = first_x + skipped * step;
                let wf_max_x = wf_max_x.min(visible.max.x + step);
                while x < wf_max_x {
                    let u0 = ((x - seg_x0) / wf_width).clamp(0.0, 1.0);
                    let u1 = ((x + step - seg_x0) / wf_width).clamp(0.0, 1.0);
                    let t0 = (peak_start_frac + u0 * peak_span).clamp(0.0, 1.0);
                    let t1 = (peak_start_frac + u1 * peak_span).clamp(0.0, 1.0);
                    let i0 = ((t0 * n as f32).floor() as usize).min(n - 1);
                    let i1 = ((t1 * n as f32).ceil() as usize).max(i0 + 1).min(n);
                    let peak = peaks[i0..i1].iter().copied().fold(0.0_f32, f32::max);
                    let half_h = (peak * max_half_h).max(1.0);
                    wf_painter.line_segment(
                        [pos2(x, center_y - half_h), pos2(x, center_y + half_h)],
                        stroke,
                    );
                    x += step;
                }
            }
        }

        // Trim grips only on the selected bar; the resize cursor teaches the rest.
        if is_selected {
            let grip = Stroke::new(1.0, Color32::from_white_alpha(120));
            for x in [bar_rect.min.x + 4.0, bar_rect.max.x - 4.0] {
                painter.line_segment(
                    [pos2(x, bar_rect.min.y + 5.0), pos2(x, bar_rect.max.y - 5.0)],
                    grip,
                );
            }
        }
        crate::timeline_bars::paint_anim_handles(
            editor,
            painter,
            oid,
            timing,
            duration_ms,
            bar_rect,
            is_selected,
            &ms_to_x,
        );
    }
}

/// The object's animations as strips along the bottom of its bar (M46 phase 6): entrance
/// green at the start, exit red at the end, each emphasis amber where it plays, and each
/// motion path that starts on the timeline in violet where it runs.
fn paint_animation_marks(
    editor: &Editor,
    painter: &egui::Painter,
    oid: &str,
    bar_rect: Rect,
    timing: &Timing,
    duration_ms: u32,
    ms_to_x: &dyn Fn(u32) -> f32,
) {
    let Some((obj, _)) = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|s| s.object(oid))
    else {
        return;
    };
    let start = timing.start_ms;
    let end = timing.end_ms.unwrap_or(duration_ms);
    let (entrance, exit) = crate::timeline_bars::effective_animations(editor, oid, obj);
    paint_anim_strips(
        painter,
        entrance.as_ref(),
        exit.as_ref(),
        &obj.emphasis,
        &obj.motion_paths,
        start,
        end,
        bar_rect,
        ms_to_x,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_anim_strips(
    painter: &egui::Painter,
    entrance: Option<&coursecraft_course::Animation>,
    exit: Option<&coursecraft_course::Animation>,
    emphasis: &[coursecraft_course::Emphasis],
    paths: &[coursecraft_course::MotionPath],
    start: u32,
    end: u32,
    bar_rect: Rect,
    ms_to_x: &dyn Fn(u32) -> f32,
) {
    let p = coursecraft_render::palette(painter.ctx());
    let painter = painter.with_clip_rect(painter.clip_rect().intersect(bar_rect));
    let strip = |from: u32, to: u32, color: Color32| {
        let x0 = ms_to_x(from).max(bar_rect.min.x);
        let x1 = ms_to_x(to).min(bar_rect.max.x).max(x0 + 2.0);
        let r = Rect::from_min_max(
            pos2(x0, bar_rect.max.y - 4.0),
            pos2(x1, bar_rect.max.y - 1.0),
        );
        // A thin backdrop in the panel colour keeps the strip readable on any bar fill
        // (the accent of a selected bar included).
        painter.rect_filled(r.expand(1.0), CornerRadius::same(2), p.panel);
        painter.rect_filled(r, CornerRadius::same(1), color);
    };
    if let Some(a) = entrance {
        strip(
            start,
            start.saturating_add(a.duration_ms).min(end),
            p.success,
        );
    }
    if let Some(a) = exit {
        strip(end.saturating_sub(a.duration_ms).max(start), end, p.danger);
    }
    for e in emphasis {
        strip(e.start_ms.max(start), e.end_ms().min(end), p.warning);
    }
    for path in paths {
        if let Some(from) = path.start_ms {
            strip(
                from,
                from.saturating_add(path.run_ms()),
                motion_path_color(&painter),
            );
        }
    }
}

/// The motion path strip's colour: a violet apart from the entrance green, exit red,
/// emphasis amber and the teal accent of a selected bar.
fn motion_path_color(painter: &egui::Painter) -> Color32 {
    if coursecraft_render::theme_mode(painter.ctx()) == coursecraft_render::ThemeMode::Dark {
        Color32::from_rgb(0xB3, 0x9D, 0xFF)
    } else {
        Color32::from_rgb(0x6E, 0x40, 0xD8)
    }
}

fn select_timeline_row(
    editor: &mut Editor,
    objects: &[CachedTimelineObject],
    oid: &str,
    modifiers: egui::Modifiers,
) {
    editor.ui.last_active_area = crate::ActiveArea::Canvas;
    if modifiers.shift {
        let ids: Vec<String> = objects.iter().map(|object| object.id.clone()).collect();
        let primary = editor
            .selection
            .object
            .as_ref()
            .and_then(|primary| ids.iter().position(|id| id == primary));
        let clicked = ids.iter().position(|id| id == oid);
        if let (Some(primary), Some(clicked)) = (primary, clicked) {
            let (start, end) = if primary <= clicked {
                (primary, clicked)
            } else {
                (clicked, primary)
            };
            editor.selection.set_many(
                ids.get(start..=end)
                    .map(<[String]>::to_vec)
                    .unwrap_or_default(),
            );
        } else {
            editor.selection.set_many([oid.to_owned()]);
        }
        editor.expand_selection_groups();
        editor.ui.group_focus = None;
    } else if modifiers.command {
        editor.toggle_object_group(oid);
    } else if !editor.selection.contains(oid) {
        editor.select_object_group(oid);
    }
    if let Some(sel_oid) = editor
        .ui
        .timeline
        .media_selection
        .as_ref()
        .map(|sel| sel.object_id.clone())
        && (editor.selection.is_multi()
            || editor.selection.object.as_deref() != Some(sel_oid.as_str()))
    {
        cuts::clear_selection_for(editor, &sel_oid);
    }
}

/// The other selected objects on this timeline that move with a bar dragged from `oid`.
fn move_companions(
    editor: &Editor,
    objects: &[CachedTimelineObject],
    oid: &str,
) -> Vec<(String, Timing)> {
    if !editor.selection.contains(oid) {
        return Vec::new();
    }
    let selected: Vec<&CachedTimelineObject> = objects
        .iter()
        .filter(|object| object.id != oid && editor.selection.contains(&object.id))
        .collect();
    // Clicking a member selects its whole group; its bar still moves on its own then.
    let own_group = objects
        .iter()
        .find(|object| object.id == oid)
        .and_then(|object| object.group.as_deref());
    if own_group.is_some()
        && selected
            .iter()
            .all(|object| object.group.as_deref() == own_group)
    {
        return Vec::new();
    }
    selected
        .into_iter()
        .map(|object| (object.id.clone(), object.timing))
        .collect()
}

/// Objects in displayed row order: the frontmost object is the top row.
fn display_ids(objects: &[CachedTimelineObject]) -> Vec<String> {
    objects
        .iter()
        .rev()
        .map(|object| object.id.clone())
        .collect()
}

/// Ids the press should move: the selection plus every member of any selected group,
/// restricted to the rows this panel shows, in stacking (model) order.
fn row_unit_ids(editor: &Editor, objects: &[CachedTimelineObject], object_id: &str) -> Vec<String> {
    let on_row: BTreeSet<&str> = objects.iter().map(|object| object.id.as_str()).collect();
    let mut wanted: BTreeSet<String> = editor
        .selection
        .ids()
        .into_iter()
        .filter(|id| on_row.contains(id.as_str()))
        .collect();
    if !wanted.contains(object_id) {
        wanted.clear();
        wanted.insert(object_id.to_owned());
    }
    let groups: BTreeSet<&str> = objects
        .iter()
        .filter(|object| wanted.contains(&object.id))
        .filter_map(|object| object.group.as_deref())
        .collect();
    for object in objects {
        if let Some(group) = &object.group
            && groups.contains(group.as_str())
        {
            wanted.insert(object.id.clone());
        }
    }
    objects
        .iter()
        .filter(|object| wanted.contains(&object.id))
        .map(|object| object.id.clone())
        .collect()
}

/// Insertion slot in the displayed list for a pointer y, using row centres.
fn drop_slot(display: &[String], row_rects: &HashMap<String, Rect>, pointer_y: f32) -> usize {
    display
        .iter()
        .enumerate()
        .filter_map(|(index, id)| Some((index, row_rects.get(id)?.center().y)))
        .filter(|(_, center)| pointer_y < *center)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(display.len(), |(index, _)| index)
}

/// Move `unit` to `slot` in the displayed list, gathering it into one block.
fn reorder_display_order(display: &[String], unit: &BTreeSet<&str>, slot: usize) -> Vec<String> {
    let slot = slot.min(display.len());
    let before = display
        .iter()
        .take(slot)
        .filter(|id| unit.contains(id.as_str()))
        .count();
    let mut remaining: Vec<String> = display
        .iter()
        .filter(|id| !unit.contains(id.as_str()))
        .cloned()
        .collect();
    let block: Vec<String> = display
        .iter()
        .filter(|id| unit.contains(id.as_str()))
        .cloned()
        .collect();
    let at = slot.saturating_sub(before).min(remaining.len());
    remaining.splice(at..at, block);
    remaining
}

/// y of the drop line for `slot`, or `None` when no row is laid out.
fn drop_line_y(display: &[String], row_rects: &HashMap<String, Rect>, slot: usize) -> Option<f32> {
    if let Some(id) = display.get(slot)
        && let Some(rect) = row_rects.get(id)
    {
        return Some(rect.min.y);
    }
    row_rects
        .values()
        .map(|rect| rect.bottom())
        .max_by(f32::total_cmp)
}

/// Pointer travel that decides a bar drag is a reorder rather than a timing move.
const BAR_REORDER_PULL: f32 = 8.0;

/// A move of a bar pulled mostly up or down is a reorder, so hand it to the row drag.
/// Bars usually fill their row, so this is where people grab first.
fn promote_bar_drag_to_row_drag(editor: &mut Editor, ui: &Ui, objects: &[CachedTimelineObject]) {
    let Some(drag) = editor.ui.timeline.active_drag.as_ref() else {
        return;
    };
    if !matches!(drag.op, TimelineDragOp::Move) {
        return;
    }
    let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    let pull_y = (pos.y - drag.start_pointer_y).abs();
    let pull_x = (pos.x - drag.start_pointer_x).abs();
    if pull_y < BAR_REORDER_PULL || pull_y <= pull_x {
        return;
    }
    let object_id = drag.object_id.clone();
    let start_pointer_y = drag.start_pointer_y;
    let unit_ids = row_unit_ids(editor, objects, &object_id);
    let target_slot = display_ids(objects)
        .iter()
        .position(|id| *id == object_id)
        .unwrap_or(0);
    editor.ui.timeline.active_drag = None;
    editor.ui.timeline.active_row_drag = Some(TimelineRowDrag {
        start_pointer_y,
        unit_ids,
        moved: true,
        target_slot,
    });
}

/// The name of what is being dragged, carried beside the pointer.
fn paint_row_drag_label(
    ui: &Ui,
    objects: &[CachedTimelineObject],
    drag: &TimelineRowDrag,
    pos: egui::Pos2,
) {
    let label = match drag.unit_ids.as_slice() {
        [only] => objects
            .iter()
            .find(|object| &object.id == only)
            .map(|object| object.label.clone())
            .unwrap_or_default(),
        many => format!("{} objects", many.len()),
    };
    let p = coursecraft_render::palette(ui.ctx());
    let painter = ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        ui.scope_id().with("timeline_row_drag_label"),
    ));
    let galley = painter.layout_no_wrap(label, FontId::proportional(13.0), p.text);
    let rect = Rect::from_min_size(pos + vec2(12.0, -10.0), galley.size() + vec2(16.0, 8.0));
    painter.rect_filled(rect, CornerRadius::same(4), p.hover);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, p.accent),
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.min + vec2(8.0, 4.0), galley, p.text);
}

#[allow(clippy::too_many_arguments)]
fn handle_row_drag(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    objects: &[CachedTimelineObject],
    total_area: Rect,
    row_rects: &HashMap<String, Rect>,
) {
    let Some(mut drag) = editor.ui.timeline.active_row_drag.take() else {
        return;
    };
    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
    let pointer_down = ui.input(|i| i.pointer.primary_down());

    if pointer_down {
        if let Some(pos) = pointer_pos {
            if (pos.y - drag.start_pointer_y).abs() >= 4.0 {
                drag.moved = true;
            }
            if drag.moved {
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                paint_row_drag_label(ui, objects, &drag, pos);
                // Scroll the rows when the pointer nears the visible top or bottom edge.
                let edge = OBJECT_ROW_HEIGHT;
                if pos.y < total_area.min.y + edge {
                    ui.scroll_with_delta(vec2(0.0, OBJECT_ROW_HEIGHT * 0.5));
                    ui.ctx().request_repaint();
                } else if pos.y > total_area.max.y - edge {
                    ui.scroll_with_delta(vec2(0.0, -OBJECT_ROW_HEIGHT * 0.5));
                    ui.ctx().request_repaint();
                }
                let display = display_ids(objects);
                drag.target_slot = drop_slot(&display, row_rects, pos.y);
                if let Some(y) = drop_line_y(&display, row_rects, drag.target_slot) {
                    let p = coursecraft_render::palette(ui.ctx());
                    painter.line_segment(
                        [pos2(total_area.min.x, y), pos2(total_area.max.x, y)],
                        Stroke::new(2.0, p.accent),
                    );
                }
            }
        }
        editor.ui.timeline.active_row_drag = Some(drag);
    } else if drag.moved {
        let display = display_ids(objects);
        let unit: BTreeSet<&str> = drag.unit_ids.iter().map(String::as_str).collect();
        let target_display = reorder_display_order(&display, &unit, drag.target_slot);
        let target_model: Vec<String> = target_display.into_iter().rev().collect();
        let current_model: Vec<String> = objects.iter().map(|object| object.id.clone()).collect();
        if target_model != current_model {
            editor.reorder_selection_to_order(target_model, drag.unit_ids);
        }
    }
}

/// Portion of a full-file peak envelope to draw in a timeline bar at real time scale.
///
/// Returns `Some((peak_start_frac, peak_end_frac, bar_fill_frac))`, all in `0.0..=1.0`:
/// - `peak_start_frac..peak_end_frac` is the kept slice of the file's peak array.
/// - `bar_fill_frac` is the fraction of the bar width occupied by audio (`< 1.0` when
///   the bar is longer than the remaining audio).
///
/// Returns `None` when nothing is audible in the bar (zero-length bar or trim past end).
pub(crate) fn audio_waveform_window(
    file_duration_ms: u64,
    bar_len_ms: u64,
    trim: Option<coursecraft_course::Trim>,
) -> Option<(f32, f32, f32)> {
    // The no-cuts case of `cuts::audio_waveform_segments`: one kept part
    // starting at the bar's start. A clip with cuts draws one segment
    // per kept part instead (see `draw_bar_or_preview`).
    let segments = cuts::audio_waveform_segments(file_duration_ms, bar_len_ms, trim, &[]);
    let (peak_start, peak_end, bar_start, bar_len) = segments.first().copied()?;
    if bar_start != 0.0 || bar_len <= 0.0 {
        return None;
    }
    Some((peak_start, peak_end, bar_len))
}

type AudioWaveform<'a> = (
    &'a [f32],
    Option<u64>,
    Option<coursecraft_course::Trim>,
    &'a [coursecraft_course::MediaCut],
    f32,
);

fn audio_waveform_for_object<'a>(editor: &'a Editor, oid: &str) -> Option<AudioWaveform<'a>> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let (obj, _) = slide.object(oid)?;
    let coursecraft_course::ObjectKind::Audio {
        src,
        trim,
        cuts,
        rate,
        ..
    } = &obj.kind
    else {
        return None;
    };
    let peaks = editor.audio_waveforms.get(src)?.as_deref()?;
    let dur = editor.audio_durations.get(src).copied().flatten();
    let rate = coursecraft_course::sane_media_rate(*rate);
    Some((peaks, dur, *trim, cuts, rate))
}

/// Whether the media object `oid` on the current timeline has a trim window.
fn object_is_trimmed(editor: &Editor, oid: &str) -> bool {
    editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|slide| slide.object(oid))
        .is_some_and(|(object, _)| match &object.kind {
            ObjectKind::Audio { trim, .. } | ObjectKind::Video { trim, .. } => trim.is_some(),
            _ => false,
        })
}

/// Open hand over a cue diamond, closed hand while it is dragged.
fn cue_marker_cursor(ui: &Ui, response: &egui::Response) {
    if response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
}

/// Paint one cue diamond. Returns its rect.
fn draw_cue_marker(painter: &egui::Painter, center: egui::Pos2, selected: bool) -> Rect {
    let p = coursecraft_render::palette(painter.ctx());
    let r = 5.5;
    let points = vec![
        pos2(center.x, center.y - r),
        pos2(center.x + r, center.y),
        pos2(center.x, center.y + r),
        pos2(center.x - r, center.y),
    ];
    let fill = if selected { p.text } else { p.accent };
    // Theme ink for the outline: a white edge vanished on the light ruler.
    let outline = if selected { p.accent_text } else { p.text };
    painter.add(egui::Shape::convex_polygon(
        points,
        fill,
        Stroke::new(1.0, outline),
    ));
    Rect::from_center_size(center, vec2(r * 2.4, r * 2.4))
}

/// Width of a numbered ruler cue badge holding `number`.
fn numbered_cue_badge_width(number: usize) -> f32 {
    if number < 10 {
        16.0
    } else if number < 100 {
        20.0
    } else {
        24.0
    }
}

/// Paint one numbered ruler cue badge. Returns its rect.
fn draw_numbered_cue_marker(
    painter: &egui::Painter,
    center: egui::Pos2,
    number: usize,
    selected: bool,
) -> Rect {
    let p = coursecraft_render::palette(painter.ctx());
    let width = numbered_cue_badge_width(number);
    let rect = Rect::from_center_size(center, vec2(width, 16.0));
    let fill = if selected { p.text } else { p.accent };
    let ink = if selected { p.app } else { Color32::WHITE };
    let stroke_color = if selected { p.accent_text } else { p.text };
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, stroke_color),
        StrokeKind::Inside,
    );
    painter.text(
        center,
        Align2::CENTER_CENTER,
        number.to_string(),
        FontId::new(10.0, egui::FontFamily::Name("ui-bold".into())),
        ink,
    );
    rect
}

/// Paint one comment's diamond mark on the ruler. Returns its rect.
fn draw_comment_mark(
    painter: &egui::Painter,
    center: egui::Pos2,
    fill: Color32,
    highlighted: bool,
) -> Rect {
    let p = coursecraft_render::palette(painter.ctx());
    let (half_w, half_h) = (5.0, 4.0);
    let points = vec![
        pos2(center.x, center.y - half_h),
        pos2(center.x + half_w, center.y),
        pos2(center.x, center.y + half_h),
        pos2(center.x - half_w, center.y),
    ];
    painter.add(egui::Shape::convex_polygon(
        points,
        fill,
        if highlighted {
            Stroke::new(1.5, p.text)
        } else {
            Stroke::new(1.0, p.app)
        },
    ));
    Rect::from_center_size(center, vec2(half_w * 2.0, half_h * 2.0))
}

/// Comment marks on the ruler at their times, for the shown slide and
/// layer. Group nearby marks at the first visible time. Returns whether the pointer is on a mark and the comment whose
/// mark was clicked; the caller selects it after drawing.
#[allow(clippy::too_many_arguments)]
fn render_comment_marks(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    slide_id: &str,
    layer_id: Option<&str>,
    track_rect: Rect,
    ruler_rect: Rect,
    visible_track: Rect,
    duration_ms: u32,
    track_width: f32,
) -> (bool, Option<String>) {
    editor.ui.timeline.comment_mark_rects.clear();
    if !crate::comments_panel::comments_shown(&editor.session.course, &editor.ui.comments_panel) {
        return (false, None);
    }
    if duration_ms == 0 || !track_width.is_finite() || track_width <= 0.0 {
        return (false, None);
    }
    let marks = crate::comments_panel::timed_comments(&editor.session.course, slide_id, layer_id);
    let palette = coursecraft_render::palette(ui.ctx());
    let highlighted = editor.ui.comments_panel.highlighted_comment_id.clone();
    let ruler_painter = painter.with_clip_rect(painter.clip_rect().intersect(
        Rect::from_x_y_ranges(visible_track.x_range(), ruler_rect.y_range()),
    ));
    let mut marks = marks;
    marks.sort_by_key(|mark| mark.time_ms);
    let mut groups: Vec<(f32, crate::comments_panel::TimedComment)> = Vec::new();
    let mut on_mark = false;
    let mut clicked: Option<String> = None;
    for mark in marks {
        let at_ms = u32::try_from(mark.time_ms)
            .unwrap_or(u32::MAX)
            .min(duration_ms);
        let cx = track_rect.min.x + (at_ms as f32 / duration_ms as f32) * track_width;
        if !visible_track.x_range().contains(cx) {
            continue;
        }
        if let Some((x, group)) = groups.last_mut()
            && cx - *x < 48.0
        {
            group.members.extend(mark.members);
            continue;
        }
        groups.push((cx, mark));
    }
    for (cx, mark) in groups {
        let center = pos2(cx, ruler_rect.min.y + 5.0);
        let mut rect = Rect::from_center_size(center, vec2(12.0, 10.0));
        if mark.members.len() > 1 {
            let width = visible_track.width().min(46.0);
            let left = (cx - width / 2.0)
                .max(visible_track.left())
                .min(visible_track.right() - width);
            rect = Rect::from_min_size(pos2(left, ruler_rect.top()), vec2(width, 20.0));
            ruler_painter.text(
                pos2(rect.center().x, rect.bottom()),
                egui::Align2::CENTER_BOTTOM,
                mark.members.len().to_string(),
                egui::FontId::proportional(10.0),
                palette.text,
            );
        }
        let resp = ui
            .interact(
                rect,
                ui.scope_id()
                    .with("timeline_comment_mark")
                    .with(mark.comment_id.as_str()),
                Sense::click(),
            )
            .on_hover_text(if mark.members.len() > 1 {
                crate::comments_panel::group_label(mark.members.len())
            } else if mark.text.trim().is_empty() {
                tl!(crate::comments_panel::status_label(mark.status)).to_owned()
            } else {
                mark.text.clone()
            });
        if resp.hovered() {
            on_mark = true;
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        draw_comment_mark(
            &ruler_painter,
            center,
            crate::comments_panel::comment_status_color(mark.status, &palette),
            highlighted
                .as_ref()
                .is_some_and(|id| mark.members.contains(id)),
        );
        editor
            .ui
            .timeline
            .comment_mark_rects
            .push((mark.comment_id.clone(), rect));
        if resp.clicked() {
            clicked = crate::comments_panel::next_member(&mark.members, highlighted.as_deref());
        }
    }
    (on_mark, clicked)
}

#[allow(clippy::too_many_arguments, clippy::cognitive_complexity)]
fn render_object_rows(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    objects: &[CachedTimelineObject],
    rows: &[TimelineRow],
    content_start_y: f32,
    total_area: Rect,
    track_rect: Rect,
    visible_track: Rect,
    duration_ms: u32,
    track_width: f32,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    editor.ui.timeline.cue_marker_rects.clear();
    editor.ui.timeline.word_chip_rects.clear();
    let word_snap_ms = editor.ui.timeline.word_snap_ms.clone();
    // Rows of a collapsed group are not laid out, so drop last frame's rects.
    let tl = &mut editor.ui.timeline;
    tl.object_row_rects.clear();
    tl.object_bar_rects.clear();
    tl.object_left_handle_rects.clear();
    tl.object_right_handle_rects.clear();
    tl.group_row_rects.clear();
    tl.group_bar_rects.clear();
    tl.group_toggle_rects.clear();
    tl.group_eye_rects.clear();
    tl.group_lock_rects.clear();
    tl.base_hide_toggle_rects.clear();
    tl.bullet_toggle_rects.clear();
    tl.bullet_row_rects.clear();
    tl.bullet_bar_rects.clear();
    #[cfg(test)]
    tl.bullet_ticks.clear();
    let slide_id = editor.selection.slide.clone();
    // Bars scroll under the row names when zoomed, so neither paint nor hit there.
    let bar_painter = painter.with_clip_rect(painter.clip_rect().intersect(Rect::from_x_y_ranges(
        visible_track.x_range(),
        painter.clip_rect().y_range(),
    )));

    let has_base_section = base_section_row_count(editor) > 0;
    if objects.is_empty() {
        if has_base_section {
            let msg_rect = Rect::from_min_max(
                pos2(total_area.min.x, content_start_y),
                pos2(total_area.max.x, content_start_y + OBJECT_ROW_HEIGHT),
            );
            painter.text(
                pos2(total_area.min.x + 8.0, msg_rect.center().y),
                Align2::LEFT_CENTER,
                tl!("Objects you add appear here on the timeline."),
                FontId::proportional(12.0),
                p.text_secondary,
            );
            render_base_objects_section(
                editor,
                ui,
                painter,
                &bar_painter,
                content_start_y + OBJECT_ROW_HEIGHT,
                total_area,
                track_rect,
                visible_track,
                duration_ms,
                track_width,
                actions,
            );
        } else {
            let center_y = content_start_y + (total_area.max.y - content_start_y) * 0.5;
            painter.text(
                pos2(total_area.center().x, center_y),
                Align2::CENTER_CENTER,
                tl!("Objects you add appear here on the timeline."),
                FontId::proportional(13.0),
                p.text_secondary,
            );
        }
        return;
    }

    // A pointer over a menu or window drawn on top of the timeline is not over its rows.
    let pointer_pos = ui
        .input(|i| i.pointer.interact_pos())
        .filter(|pos| crate::widgets::pointer_reaches(ui, *pos));
    let primary_pressed = pointer_pos.is_some() && ui.input(|i| i.pointer.primary_pressed());
    let modifiers = ui.input(|i| i.modifiers);

    handle_group_drag(editor, ui, duration_ms, track_width);

    // The top row is the frontmost object, so display order is stacking order reversed.
    let display = display_ids(objects);
    let geometry = RowGeometry {
        total_area,
        track_rect,
        visible_track,
        duration_ms,
        track_width,
        pointer_pos,
        primary_pressed,
        modifiers,
    };
    // Preserve the original row and handle geometry on timelines without paragraph
    // tracks. Paragraph tracks can add hundreds of rows per object.
    let (first_row, last_row) = if objects
        .iter()
        .any(|object| !object.bullet_starts_ms.is_empty())
    {
        let clip = ui.clip_rect().intersect(total_area);
        (
            ((clip.top() - content_start_y) / OBJECT_ROW_HEIGHT).floor() as usize,
            ((clip.bottom() - content_start_y) / OBJECT_ROW_HEIGHT).ceil() as usize,
        )
    } else {
        (0, rows.len())
    };
    for (row_idx, row) in rows.iter().enumerate().take(last_row).skip(first_row) {
        let row_y = content_start_y + row_idx as f32 * OBJECT_ROW_HEIGHT;
        let (model_idx, indented) = match row {
            TimelineRow::Group { group, members } => {
                render_group_row(
                    editor,
                    ui,
                    painter,
                    &bar_painter,
                    objects,
                    &display,
                    group,
                    members,
                    row_y,
                    &geometry,
                );
                continue;
            }
            TimelineRow::Object {
                model_idx,
                indented,
            } => (*model_idx, *indented),
            TimelineRow::Transcript {
                model_idx,
                indented,
            } => {
                if let Some(object) = objects.get(*model_idx) {
                    let object = object.clone();
                    crate::timeline_transcript::render_word_strip_row(
                        editor,
                        ui,
                        painter,
                        &bar_painter,
                        &object,
                        *indented,
                        row_y,
                        total_area,
                        track_rect,
                        visible_track,
                        duration_ms,
                        track_width,
                    );
                }
                continue;
            }
            TimelineRow::Paragraph {
                model_idx,
                part_idx,
                indented,
            } => {
                bullets::render_row(
                    editor,
                    ui,
                    painter,
                    &bar_painter,
                    objects,
                    &objects[*model_idx],
                    *part_idx,
                    *indented,
                    row_y,
                    &geometry,
                );
                continue;
            }
        };
        let Some(object) = objects.get(model_idx) else {
            continue;
        };
        let CachedTimelineObject {
            id: oid,
            name: oname,
            timing,
            group,
            ..
        } = object;
        let display_idx = objects.len() - 1 - model_idx;

        let is_selected = editor.selection.contains(oid);
        let row_rect = Rect::from_min_max(
            pos2(total_area.min.x, row_y),
            pos2(total_area.max.x, row_y + OBJECT_ROW_HEIGHT),
        );
        let header_row_rect = Rect::from_min_max(
            pos2(total_area.min.x, row_y),
            pos2(visible_track.min.x, row_y + OBJECT_ROW_HEIGHT),
        );
        let bleed = coursecraft_render::PANEL_MARGIN;
        let header_bg_rect = Rect::from_min_max(
            pos2(header_row_rect.min.x - bleed, header_row_rect.min.y),
            header_row_rect.max,
        );

        editor
            .ui
            .timeline
            .object_row_rects
            .insert(oid.clone(), row_rect);
        let row_response = ui.interact(
            row_rect,
            ui.scope_id().with("timeline_row").with(oid),
            Sense::click(),
        );
        // Eye and lock buttons at the right end of the name column (>= 24x24 hit target).
        let lock_rect = Rect::from_center_size(
            pos2(header_row_rect.max.x - 12.0, header_row_rect.center().y),
            vec2(24.0, 24.0),
        );
        let eye_rect = lock_rect.translate(vec2(-26.0, 0.0));
        let (is_hidden, is_locked) = editor
            .session
            .course
            .slide(&editor.selection.slide)
            .and_then(|s| s.object(oid))
            .map(|(o, _)| (o.editor_hidden, o.locked))
            .unwrap_or((false, false));
        let eye_label = if is_hidden {
            tl!("Show (editor and player)")
        } else {
            tl!("Hide (editor and player)")
        };
        let lock_label = if is_locked {
            tl!("Unlock")
        } else {
            tl!("Lock")
        };
        let eye_resp = ui
            .interact(
                eye_rect,
                ui.scope_id().with("timeline_eye").with(oid),
                Sense::click(),
            )
            .on_hover_text(eye_label);
        let lock_resp = ui
            .interact(
                lock_rect,
                ui.scope_id().with("timeline_lock").with(oid),
                Sense::click(),
            )
            .on_hover_text(lock_label);
        eye_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, eye_label));
        lock_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, lock_label));
        let eye_hot = eye_resp.hovered();
        let lock_hot = lock_resp.hovered();
        let icon_radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
        crate::widgets::paint_focus_ring(ui, eye_rect, icon_radius, &eye_resp);
        crate::widgets::paint_focus_ring(ui, lock_rect, icon_radius, &lock_resp);
        let eye_resp = crate::widgets::with_pointer(eye_resp, true);
        let lock_resp = crate::widgets::with_pointer(lock_resp, true);
        if eye_resp.clicked() {
            let next = !is_hidden;
            let slide_id = editor.selection.slide.clone();
            editor.run(
                "object.hide_in_editor",
                serde_json::json!({
                    "slide": slide_id,
                    "object": oid,
                    "hidden": next,
                }),
            );
            if next && editor.selection.contains(oid) {
                editor.selection.toggle(oid);
            }
        }
        if lock_resp.clicked() {
            let next = !is_locked;
            let slide_id = editor.selection.slide.clone();
            editor.run(
                "object.lock",
                serde_json::json!({
                    "slide": slide_id,
                    "object": oid,
                    "locked": next,
                }),
            );
        }
        let mut on_icons =
            pointer_pos.is_some_and(|pos| eye_rect.contains(pos) || lock_rect.contains(pos));

        let is_dragged = editor
            .ui
            .timeline
            .active_row_drag
            .as_ref()
            .is_some_and(|drag| drag.unit_ids.iter().any(|id| id == oid));
        let row_bg = if is_dragged {
            p.hover
        } else if is_selected {
            p.accent_subtle
        } else {
            p.panel
        };
        painter.rect_filled(header_bg_rect, CornerRadius::ZERO, row_bg);

        let display_name = object.label.clone();
        let display_name = if object_is_trimmed(editor, oid) {
            crate::i18n::translate_with("{name} (trimmed)", &[("name", &display_name)])
        } else {
            display_name
        };
        let text_color = if is_selected {
            p.text
        } else {
            p.text_secondary
        };
        let row_pad_x = coursecraft_render::SPACE_MD;
        let mut text_x = if indented {
            // Members sit under their group's folder row.
            header_row_rect.min.x + GROUP_INDENT
        } else if group.is_some() {
            painter.text(
                pos2(
                    header_row_rect.min.x + row_pad_x,
                    header_row_rect.center().y,
                ),
                Align2::LEFT_CENTER,
                coursecraft_render::Icon::Stack.codepoint().to_string(),
                FontId::new(12.0, egui::FontFamily::Name("phosphor".into())),
                p.text_tertiary,
            );
            header_row_rect.min.x + row_pad_x + 16.0
        } else {
            header_row_rect.min.x + row_pad_x
        };
        if object.by_paragraph_entrance && !object.bullet_previews.is_empty() {
            let toggle = Rect::from_center_size(
                pos2(text_x + 12.0, header_row_rect.center().y),
                vec2(24.0, 24.0),
            );
            bullets::render_toggle(editor, ui, painter, object, toggle);
            on_icons |= pointer_pos.is_some_and(|pos| toggle.contains(pos));
            text_x += toggle.width();
        }
        let name_slot_rect = Rect::from_min_max(
            pos2(text_x, header_row_rect.min.y + 2.0),
            pos2(
                (eye_rect.min.x - 4.0).max(text_x + 20.0),
                header_row_rect.max.y - 2.0,
            ),
        );
        let renaming_this = editor
            .ui
            .timeline
            .object_rename
            .as_ref()
            .is_some_and(|r| r.object == *oid);
        if renaming_this {
            show_object_rename_editor(editor, ui, name_slot_rect, actions);
        } else {
            // The name stops short of the eye icon: elided with "...", full name on hover.
            let name_max_w = (eye_rect.min.x - 6.0 - text_x).max(0.0);
            coursecraft_render::ensure_family_coverage(
                painter.ctx(),
                &egui::FontFamily::Proportional,
                &display_name,
            );
            let mut name_job = egui::text::LayoutJob::simple_singleline(
                display_name.clone(),
                FontId::proportional(13.0),
                text_color,
            );
            name_job.wrap = egui::text::TextWrapping::truncate_at_width(name_max_w);
            let name_galley = painter.layout_job(name_job);
            let name_elided = name_galley.elided;
            let name_rect = Rect::from_min_size(
                pos2(
                    text_x,
                    header_row_rect.center().y - name_galley.size().y * 0.5,
                ),
                name_galley.size(),
            );
            painter.galley(name_rect.min, name_galley, text_color);
            if name_elided {
                ui.interact(
                    name_rect,
                    ui.scope_id().with("timeline_name").with(oid),
                    Sense::hover(),
                )
                .on_hover_text(display_name);
            }
            if row_response.double_clicked()
                && pointer_pos.is_some_and(|pos| header_row_rect.contains(pos) && !on_icons)
            {
                editor.ui.timeline.object_rename = Some(ObjectRename {
                    slide: slide_id.clone(),
                    object: oid.clone(),
                    buffer: oname.clone(),
                    original: oname.clone(),
                    just_entered: true,
                });
            }
        }

        for (rect, icon, on, hot) in [
            (
                eye_rect,
                if is_hidden {
                    coursecraft_render::Icon::EyeSlash
                } else {
                    coursecraft_render::Icon::Eye
                },
                is_hidden,
                eye_hot,
            ),
            (
                lock_rect,
                if is_locked {
                    coursecraft_render::Icon::Lock
                } else {
                    coursecraft_render::Icon::LockOpen
                },
                is_locked,
                lock_hot,
            ),
        ] {
            if hot {
                painter.rect_filled(rect.shrink(2.0), icon_radius, p.hover);
            }
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                icon.codepoint().to_string(),
                FontId::new(12.0, egui::FontFamily::Name("phosphor".into())),
                if on {
                    p.accent
                } else if hot {
                    p.text
                } else {
                    p.text_tertiary
                },
            );
        }

        let track_row_rect = Rect::from_min_max(
            pos2(visible_track.min.x, row_y),
            pos2(visible_track.max.x, row_y + OBJECT_ROW_HEIGHT),
        );
        let track_bg_rect = Rect::from_min_max(
            track_row_rect.min,
            // Bleed to the panel edge, but never past the clip (the layers divider).
            pos2(
                (track_row_rect.max.x + bleed).min(painter.clip_rect().max.x),
                track_row_rect.max.y,
            ),
        );
        painter.rect_filled(track_bg_rect, CornerRadius::ZERO, row_bg);
        painter.line_segment(
            [track_bg_rect.left_bottom(), track_bg_rect.right_bottom()],
            Stroke::new(1.0, p.border),
        );

        let ms_to_x =
            |ms: u32| -> f32 { track_rect.min.x + (ms as f32 / duration_ms as f32) * track_width };
        // While the group's bar is dragged, its members' bars show the shift too.
        let shift = group_drag_shift(editor, oid);
        let eff_start = shifted_ms(timing.start_ms, shift);
        let eff_end = timing
            .end_ms
            .map_or(duration_ms, |end| shifted_ms(end, shift));
        let bar_x1 = ms_to_x(eff_start);
        let bar_x2 = ms_to_x(eff_end).max(bar_x1 + 6.0);
        let bar_rect = Rect::from_min_max(pos2(bar_x1, row_y + 4.0), pos2(bar_x2, row_y + 24.0));

        // A clip with a trim or cuts places its cue markers in clip
        // time, and a cue in a removed part is not drawn on the bar.
        let cue_info = if object
            .media_map
            .as_ref()
            .is_some_and(|map| !map.is_plain() || !map.is_normal_rate())
        {
            cuts::clip_info(editor, oid)
        } else {
            None
        };
        let mut markers: Vec<(Cue, Rect, u32)> = Vec::new();
        for cue in &object.video_cues {
            let dragging_this = editor
                .ui
                .timeline
                .cue_drag
                .as_ref()
                .is_some_and(|drag| drag.object_id == *oid && drag.cue_id == cue.id);
            let at_ms = if dragging_this {
                editor
                    .ui
                    .timeline
                    .cue_drag
                    .as_ref()
                    .map_or(cue.at_ms, |drag| drag.current_at_ms)
            } else {
                cue.at_ms
            };
            let at = if let Some(info) = &cue_info {
                let Some(slide_ms) = cuts::cue_slide_ms(info, at_ms) else {
                    continue;
                };
                slide_ms.min(duration_ms)
            } else {
                at_ms.round().clamp(0.0, f64::from(duration_ms)) as u32
            };
            let rect = Rect::from_center_size(
                pos2(ms_to_x(at), row_y + OBJECT_ROW_HEIGHT * 0.5),
                vec2(12.0, 12.0),
            );
            markers.push((cue.clone(), rect, at));
        }
        let on_cue =
            pointer_pos.is_some_and(|pos| markers.iter().any(|(_, rect, _)| rect.contains(pos)));
        if !on_cue && row_response.container_secondary_clicked() {
            editor.ui.timeline.clear_bullet_focus(ui.ctx());
            editor.ui.last_active_area = crate::ActiveArea::Canvas;
            if !editor.selection.contains(oid) {
                select_timeline_row(editor, objects, oid, egui::Modifiers::NONE);
            }
        }
        if !on_cue || !row_response.container_secondary_clicked() {
            row_response.container_context_menu(|ui| {
                crate::timeline_menu::show_object_timing_menu(editor, ui, Some(object));
            });
        }
        if object.by_paragraph_entrance {
            crate::timeline_menu::keyboard_menu(ui, &row_response, false, |ui| {
                if !editor.selection.contains(oid) {
                    select_timeline_row(editor, objects, oid, egui::Modifiers::NONE);
                }
                crate::timeline_menu::show_object_timing_menu(editor, ui, Some(object));
            });
        }

        let timing_label = format!(
            "{} – {}",
            format_seconds(u64::from(eff_start)),
            timing
                .end_ms
                .map(|e| format_seconds(u64::from(shifted_ms(e, shift))))
                .unwrap_or_else(|| "end".to_owned())
        );
        ui.interact(
            bar_rect.intersect(visible_track),
            ui.scope_id().with(oid),
            Sense::hover(),
        )
        .on_hover_text(timing_label.clone());
        let mut opened_timing_dialog = false;
        if row_response.double_clicked()
            && !on_cue
            && !on_icons
            && pointer_pos.is_some_and(|pos| {
                bar_rect.intersect(visible_track).contains(pos) && !header_row_rect.contains(pos)
            })
        {
            crate::timeline_timing::open_timing_dialog(editor);
            opened_timing_dialog = true;
        }

        let left_h_rect = Rect::from_min_max(
            pos2(bar_rect.min.x - 3.0, bar_rect.min.y),
            pos2(bar_rect.min.x + 5.0, bar_rect.max.y),
        );
        let right_h_rect = Rect::from_min_max(
            pos2(bar_rect.max.x - 5.0, bar_rect.min.y),
            pos2(bar_rect.max.x + 3.0, bar_rect.max.y),
        );

        editor
            .ui
            .timeline
            .object_bar_rects
            .insert(oid.clone(), bar_rect);
        editor
            .ui
            .timeline
            .object_left_handle_rects
            .insert(oid.clone(), left_h_rect);
        editor
            .ui
            .timeline
            .object_right_handle_rects
            .insert(oid.clone(), right_h_rect);

        if editor.ui.timeline.active_drag.is_none()
            && editor.ui.timeline.active_row_drag.is_none()
            && editor.ui.timeline.cue_drag.is_none()
            && editor.ui.timeline.group_drag.is_none()
            && editor.ui.timeline.anim_drag.is_none()
            && editor.ui.timeline.hscroll_drag.is_none()
            && editor.ui.timeline.bullet_drag.is_none()
            && editor.ui.timeline.media_edge_drag.is_none()
            && editor.ui.timeline.media_range_drag.is_none()
            && editor.ui.timeline.media_trim_drag.is_none()
            && let Some(pos) = pointer_pos
            && !on_cue
            && !on_icons
        {
            // The start handle reaches 3 px left of time zero, unless scrolled away.
            let left_reach = if track_rect.min.x < visible_track.min.x {
                0.0
            } else {
                3.0
            };
            let in_track =
                (visible_track.min.x - left_reach..=visible_track.max.x + 3.0).contains(&pos.x);
            if in_track
                && crate::timeline_bars::press_anim_handle(
                    editor,
                    ui,
                    oid,
                    timing,
                    duration_ms,
                    bar_rect,
                    pos,
                    primary_pressed,
                    &ms_to_x,
                )
            {
                if primary_pressed {
                    editor.ui.timeline.clear_bullet_focus(ui.ctx());
                    select_timeline_row(editor, objects, oid, modifiers);
                }
            } else if in_track && left_h_rect.contains(pos) {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                if primary_pressed {
                    editor.ui.timeline.clear_bullet_focus(ui.ctx());
                    select_timeline_row(editor, objects, oid, modifiers);
                    editor.ui.timeline.active_drag = Some(TimelineDrag {
                        op: TimelineDragOp::ResizeStart,
                        object_id: oid.clone(),
                        orig_start_ms: timing.start_ms,
                        orig_end_ms: timing.end_ms,
                        orig_duration_ms: duration_ms,
                        start_pointer_x: pos.x,
                        start_pointer_y: pos.y,
                        current_start_ms: timing.start_ms,
                        current_end_ms: timing.end_ms,
                        companions: Vec::new(),
                    });
                }
            } else if in_track && right_h_rect.contains(pos) {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                if primary_pressed {
                    editor.ui.timeline.clear_bullet_focus(ui.ctx());
                    select_timeline_row(editor, objects, oid, modifiers);
                    editor.ui.timeline.active_drag = Some(TimelineDrag {
                        op: TimelineDragOp::ResizeEnd,
                        object_id: oid.clone(),
                        orig_start_ms: timing.start_ms,
                        orig_end_ms: timing.end_ms,
                        orig_duration_ms: duration_ms,
                        start_pointer_x: pos.x,
                        start_pointer_y: pos.y,
                        current_start_ms: timing.start_ms,
                        current_end_ms: timing.end_ms,
                        companions: Vec::new(),
                    });
                }
            } else if in_track && cuts::trim_grip_at(editor, oid, pos).is_some() {
                // A trim grip inside the bar's end, clear of its own
                // resize handle: dragging it changes the trim, never
                // the bar's timing (the bar's edges keep their meaning).
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                if primary_pressed {
                    editor.ui.timeline.clear_bullet_focus(ui.ctx());
                    select_timeline_row(editor, objects, oid, modifiers);
                    if let Some(edge) = cuts::trim_grip_at(editor, oid, pos) {
                        cuts::begin_trim_drag(
                            editor,
                            oid,
                            edge,
                            pos,
                            track_rect.min.x,
                            track_width,
                            duration_ms,
                        );
                    }
                }
            } else if in_track
                && modifiers.alt
                && bar_rect.contains(pos)
                && cuts::clip_info(editor, oid).is_some()
            {
                // Alt+drag selects a range of the clip; the plain drag
                // that moves the bar (below) is unchanged.
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                if primary_pressed {
                    editor.ui.timeline.clear_bullet_focus(ui.ctx());
                    select_timeline_row(editor, objects, oid, modifiers);
                    cuts::begin_range_drag(
                        editor,
                        oid,
                        pos,
                        track_rect.min.x,
                        track_width,
                        duration_ms,
                    );
                }
            } else if in_track && cuts::edge_handle_at(editor, oid, pos).is_some() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                if primary_pressed {
                    editor.ui.timeline.clear_bullet_focus(ui.ctx());
                    select_timeline_row(editor, objects, oid, modifiers);
                    if let Some(edge) = cuts::edge_handle_at(editor, oid, pos) {
                        cuts::begin_edge_drag(
                            editor,
                            oid,
                            edge,
                            pos,
                            track_rect.min.x,
                            track_width,
                            duration_ms,
                        );
                    }
                }
            } else if in_track && cuts::join_at(editor, oid, pos).is_some() {
                // Clicking a join selects its removed part; the drag
                // still moves the bar, exactly as a plain bar drag does.
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                if primary_pressed {
                    editor.ui.timeline.clear_bullet_focus(ui.ctx());
                    select_timeline_row(editor, objects, oid, modifiers);
                    let plain_single = !modifiers.shift
                        && !modifiers.command
                        && !modifiers.ctrl
                        && editor.selection.object.as_deref() == Some(oid.as_str())
                        && !editor.selection.is_multi();
                    if plain_single && let Some(removed) = cuts::join_at(editor, oid, pos) {
                        cuts::select_removed_part(editor, oid, removed);
                    }
                    let companions = move_companions(editor, objects, oid);
                    editor.ui.timeline.active_drag = Some(TimelineDrag {
                        op: TimelineDragOp::Move,
                        object_id: oid.clone(),
                        orig_start_ms: timing.start_ms,
                        orig_end_ms: timing.end_ms,
                        orig_duration_ms: duration_ms,
                        start_pointer_x: pos.x,
                        start_pointer_y: pos.y,
                        current_start_ms: timing.start_ms,
                        current_end_ms: timing.end_ms,
                        companions,
                    });
                }
            } else if in_track && bar_rect.contains(pos) {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
                if primary_pressed {
                    editor.ui.timeline.clear_bullet_focus(ui.ctx());
                    select_timeline_row(editor, objects, oid, modifiers);
                    // Clicking a part of a clip selects it too (only on a
                    // plain single-clip selection); a drag that actually
                    // moves the bar clears it again in `handle_active_drag`.
                    let plain_single = !modifiers.shift
                        && !modifiers.command
                        && !modifiers.ctrl
                        && editor.selection.object.as_deref() == Some(oid.as_str())
                        && !editor.selection.is_multi();
                    if plain_single {
                        cuts::select_part_at_pointer(
                            editor,
                            oid,
                            pos,
                            track_rect.min.x,
                            track_width,
                            duration_ms,
                        );
                    }
                    let companions = move_companions(editor, objects, oid);
                    editor.ui.timeline.active_drag = Some(TimelineDrag {
                        op: TimelineDragOp::Move,
                        object_id: oid.clone(),
                        orig_start_ms: timing.start_ms,
                        orig_end_ms: timing.end_ms,
                        orig_duration_ms: duration_ms,
                        start_pointer_x: pos.x,
                        start_pointer_y: pos.y,
                        current_start_ms: timing.start_ms,
                        current_end_ms: timing.end_ms,
                        companions,
                    });
                }
            } else if !renaming_this
                && header_row_rect.contains(pos)
                && row_response.contains_pointer()
            {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
                if primary_pressed {
                    editor.ui.timeline.clear_bullet_focus(ui.ctx());
                    select_timeline_row(editor, objects, oid, modifiers);
                    if editor.selection.contains(oid) {
                        let unit_ids = row_unit_ids(editor, objects, oid);
                        editor.ui.timeline.active_row_drag = Some(TimelineRowDrag {
                            start_pointer_y: pos.y,
                            unit_ids,
                            moved: false,
                            target_slot: display_idx,
                        });
                    }
                }
            } else if row_rect.contains(pos) && primary_pressed {
                editor.ui.timeline.clear_bullet_focus(ui.ctx());
                select_timeline_row(editor, objects, oid, modifiers);
            }
        }

        draw_bar_or_preview(
            editor,
            &bar_painter,
            oid,
            bar_rect,
            row_y,
            is_selected,
            eff_start,
            timing,
            duration_ms,
            track_width,
            track_rect,
        );
        // Split lines, join marks, the selected part's shading and its
        // edge handles, drawn over the bar (never over its resize ends).
        let part_double_clicked = cuts::paint_marks(
            editor,
            ui,
            &bar_painter,
            object,
            bar_rect,
            &timing_label,
            duration_ms,
            track_width,
            track_rect,
        );
        if !opened_timing_dialog && part_double_clicked && !on_cue && !on_icons {
            crate::timeline_timing::open_timing_dialog(editor);
        }
        if !editor.ui.timeline.expanded_bullets.contains(oid) {
            let (start, end) = editor
                .ui
                .timeline
                .active_drag
                .as_ref()
                .filter(|drag| drag.object_id == *oid)
                .map_or((eff_start, eff_end), |drag| {
                    (
                        drag.current_start_ms,
                        drag.current_end_ms.unwrap_or(duration_ms),
                    )
                });
            for &offset in &object.bullet_starts_ms {
                let at = start.saturating_add(offset).min(end.min(duration_ms));
                let x = ms_to_x(at);
                bar_painter.line_segment(
                    [pos2(x, bar_rect.top() + 1.0), pos2(x, bar_rect.top() + 6.0)],
                    Stroke::new(
                        1.5,
                        if is_selected {
                            Color32::WHITE
                        } else {
                            p.accent
                        },
                    ),
                );
                #[cfg(test)]
                editor
                    .ui
                    .timeline
                    .bullet_ticks
                    .entry(oid.clone())
                    .or_default()
                    .push(at);
            }
        }

        for (cue, rect, at_slide) in &markers {
            let selected = editor
                .ui
                .timeline
                .cue_selected
                .as_ref()
                .is_some_and(|(o, c)| o == oid && c == &cue.id);
            let response = ui
                .interact(
                    *rect,
                    ui.scope_id()
                        .with("timeline_cue")
                        .with(oid)
                        .with(cue.id.as_str()),
                    Sense::click_and_drag(),
                )
                .on_hover_text(format!(
                    "{} ({})",
                    cue.name,
                    format_seconds(cue.at_ms_u64())
                ));
            draw_cue_marker(&bar_painter, rect.center(), selected);
            cue_marker_cursor(ui, &response);
            editor
                .ui
                .timeline
                .cue_marker_rects
                .insert((oid.clone(), cue.id.clone()), *rect);
            if response.clicked() {
                editor.ui.timeline.cue_selected = Some((oid.clone(), cue.id.clone()));
                cuts::clear_media_focus_and_selection(editor);
            }
            if response.double_clicked() {
                editor.ui.timeline.cue_selected = Some((oid.clone(), cue.id.clone()));
                cuts::clear_media_focus_and_selection(editor);
                editor.ui.timeline.cue_rename = Some(CueRename {
                    slide: slide_id.to_owned(),
                    object: oid.clone(),
                    cue: cue.id.clone(),
                    text: cue.name.clone(),
                    error: None,
                });
            }
            if response.secondary_clicked() {
                editor.ui.timeline.cue_selected = Some((oid.clone(), cue.id.clone()));
                cuts::clear_media_focus_and_selection(editor);
            }
            response.context_menu(|ui| {
                if ui.button(tl!("Jump to cue")).clicked() {
                    let target_ms = *at_slide;
                    editor.ui.timeline.playhead_ms = target_ms;
                    editor.timeline_playback.seek_to(
                        target_ms,
                        duration_ms,
                        editor.timeline_mono_ms,
                    );
                    ui.ctx().request_repaint();
                    ui.close();
                }
                if ui.button(tl!("Rename")).clicked() {
                    editor.ui.timeline.cue_selected = Some((oid.clone(), cue.id.clone()));
                    cuts::clear_media_focus_and_selection(editor);
                    editor.ui.timeline.cue_rename = Some(CueRename {
                        slide: slide_id.to_owned(),
                        object: oid.clone(),
                        cue: cue.id.clone(),
                        text: cue.name.clone(),
                        error: None,
                    });
                    ui.close();
                }
                if ui.button(tl!("Delete cue")).clicked() {
                    let trigger_count = editor
                        .session
                        .course
                        .slide(slide_id.as_str())
                        .map_or(0, |s| count_video_cue_triggers(s, oid, &cue.id));
                    if trigger_count == 0 {
                        actions.push((
                            "video.remove_cue",
                            serde_json::json!({
                                "slide": &slide_id,
                                "object": oid,
                                "cue": cue.id,
                            }),
                        ));
                        editor.ui.timeline.cue_selected = None;
                    } else {
                        editor.ui.timeline.pending_delete_cue = Some(PendingDeleteCue {
                            slide: slide_id.to_owned(),
                            object: Some(oid.clone()),
                            layer: None,
                            cue: cue.id.clone(),
                            cue_name: cue.name.clone(),
                            trigger_count,
                        });
                    }
                    ui.close();
                }
            });
            if response.drag_started() {
                // Travel is measured from where the pointer actually pressed,
                // not the marker centre, so grabbing near an edge does not jump.
                let start_pointer_x = ui
                    .input(|i| i.pointer.press_origin())
                    .or_else(|| response.interact_pointer_pos())
                    .map_or(rect.center().x, |pos| pos.x);
                editor.ui.timeline.cue_drag = Some(CueDrag {
                    object_id: oid.clone(),
                    cue_id: cue.id.clone(),
                    orig_at_ms: cue.at_ms,
                    current_at_ms: cue.at_ms,
                    start_pointer_x,
                    duration_ms,
                });
            }
            if response.dragged()
                && let Some(pos) = pointer_pos
                && let Some(drag) = &mut editor.ui.timeline.cue_drag
                && drag.object_id == *oid
                && drag.cue_id == cue.id
            {
                if let Some(info) = &cue_info {
                    // Trimmed/cut clip: travel in clip time, store the
                    // result back in file time for `video.set_cue`.
                    let map = info.clip_map();
                    let orig_file_ms = if drag.orig_at_ms.is_finite() && drag.orig_at_ms > 0.0 {
                        drag.orig_at_ms.round().min(u64::MAX as f64) as u64
                    } else {
                        0
                    };
                    let orig_clip_ms = map.file_to_clip_ms(orig_file_ms).unwrap_or(0);
                    let (new_clip_ms, _) = dragged_cue_time(
                        orig_clip_ms as f64,
                        pos.x - drag.start_pointer_x,
                        track_width,
                        duration_ms,
                        &[],
                        ui.input(|i| i.modifiers.shift),
                    );
                    let new_clip_u64 = new_clip_ms.round().clamp(0.0, u64::MAX as f64) as u64;
                    drag.current_at_ms =
                        map.clip_to_file_ms(new_clip_u64).unwrap_or(orig_file_ms) as f64;
                } else {
                    let (snapped, word_snap) = dragged_cue_time(
                        drag.orig_at_ms,
                        pos.x - drag.start_pointer_x,
                        track_width,
                        duration_ms,
                        &word_snap_ms,
                        ui.input(|i| i.modifiers.shift),
                    );
                    drag.current_at_ms = snapped;
                    // The guide only claims a snap the clamped drag actually reached.
                    if word_snap.is_some_and(|word_ms| {
                        (drag.current_at_ms - f64::from(word_ms)).abs() < 0.5
                    }) {
                        editor.ui.timeline.active_snap_ms = word_snap;
                    }
                }
            }
            if response.drag_stopped()
                && let Some(drag) = editor.ui.timeline.cue_drag.take()
                && drag.object_id == *oid
                && drag.cue_id == cue.id
                && (drag.current_at_ms - drag.orig_at_ms).abs() >= 0.5
            {
                actions.push((
                    "video.set_cue",
                    serde_json::json!({
                        "slide": &slide_id,
                        "object": drag.object_id,
                        "cue": drag.cue_id,
                        "patch": { "at_ms": drag.current_at_ms },
                    }),
                ));
            }
        }
    }

    promote_bar_drag_to_row_drag(editor, ui, objects);
    if editor.ui.timeline.active_row_drag.is_some() {
        let mut drop_rects = HashMap::new();
        let mut index = 0;
        while let Some(row) = rows.get(index) {
            let top = content_start_y + index as f32 * OBJECT_ROW_HEIGHT;
            let mut count = 1;
            let ids = match row {
                TimelineRow::Group { group, members }
                    if editor.ui.timeline.collapsed_groups.contains(group) =>
                {
                    members.as_slice()
                }
                TimelineRow::Object { model_idx, .. } => {
                    if matches!(
                        rows.get(index + count),
                        Some(TimelineRow::Transcript { .. })
                    ) {
                        count += 1;
                    }
                    if matches!(rows.get(index + count), Some(TimelineRow::Paragraph { .. })) {
                        count += objects[*model_idx].bullet_previews.len();
                    }
                    std::slice::from_ref(model_idx)
                }
                _ => &[],
            };
            let rect = Rect::from_min_max(
                pos2(total_area.left(), top),
                pos2(total_area.right(), top + count as f32 * OBJECT_ROW_HEIGHT),
            );
            for &idx in ids {
                drop_rects.insert(objects[idx].id.clone(), rect);
            }
            index += count;
        }
        handle_row_drag(editor, ui, painter, objects, total_area, &drop_rects);
    }

    if has_base_section {
        render_base_objects_section(
            editor,
            ui,
            painter,
            &bar_painter,
            content_start_y + rows.len() as f32 * OBJECT_ROW_HEIGHT,
            total_area,
            track_rect,
            visible_track,
            duration_ms,
            track_width,
            actions,
        );
    }
}

/// Number of extra rows occupied by the "Base layer objects" section while editing a layer.
fn base_section_row_count(editor: &Editor) -> usize {
    if editor.ui.master_view {
        return 0;
    }
    let Some(layer_id) = editor.selection.layer.as_deref() else {
        return 0;
    };
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return 0;
    };
    if slide.objects.is_empty() || slide.layer(layer_id).is_none() {
        return 0;
    }
    if editor.ui.timeline.base_objects_collapsed {
        1
    } else {
        1 + slide.objects.len()
    }
}

/// Render the "Base layer objects" visibility section below a layer's own rows.
#[allow(clippy::too_many_arguments)]
fn render_base_objects_section(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    bar_painter: &egui::Painter,
    start_y: f32,
    total_area: Rect,
    track_rect: Rect,
    visible_track: Rect,
    duration_ms: u32,
    track_width: f32,
    actions: &mut Vec<(&'static str, Json)>,
) {
    if editor.ui.master_view {
        return;
    }
    let slide_id = editor.selection.slide.clone();
    let Some(layer_id) = editor.selection.layer.as_deref() else {
        return;
    };
    let Some(slide) = editor.session.course.slide(&slide_id) else {
        return;
    };
    if slide.objects.is_empty() {
        return;
    }
    let Some(layer) = slide.layer(layer_id) else {
        return;
    };

    let layer_id = layer.id.clone();
    let hide_all = layer.hide_base_objects;
    let hidden_base_objects = layer.hidden_base_objects.clone();
    let base_objects: Vec<(String, String, Timing, bool)> = slide
        .objects
        .iter()
        .rev()
        .map(|obj| {
            let name = crate::triggers::object_name(slide, &obj.id);
            let hidden_individually = hidden_base_objects.iter().any(|id| id == &obj.id);
            (obj.id.clone(), name, obj.timing, hidden_individually)
        })
        .collect();

    let p = coursecraft_render::palette(ui.ctx());
    let bleed = coursecraft_render::PANEL_MARGIN;
    let phosphor = FontId::new(12.0, egui::FontFamily::Name("phosphor".into()));

    // Section header row
    let header_full_rect = Rect::from_min_max(
        pos2(total_area.min.x, start_y),
        pos2(total_area.max.x, start_y + OBJECT_ROW_HEIGHT),
    );
    let header_bg_rect = Rect::from_min_max(
        pos2(total_area.min.x - bleed, start_y),
        pos2(
            (total_area.max.x + bleed).min(painter.clip_rect().max.x),
            start_y + OBJECT_ROW_HEIGHT,
        ),
    );
    painter.rect_filled(header_bg_rect, CornerRadius::ZERO, p.panel);
    painter.line_segment(
        [header_bg_rect.left_top(), header_bg_rect.right_top()],
        Stroke::new(1.0, p.border),
    );
    painter.line_segment(
        [header_bg_rect.left_bottom(), header_bg_rect.right_bottom()],
        Stroke::new(1.0, p.border),
    );

    let section_resp = ui.interact(
        header_full_rect,
        ui.scope_id()
            .with("timeline_base_objects_header")
            .with(&layer_id),
        Sense::click(),
    );
    let collapsed = editor.ui.timeline.base_objects_collapsed;
    let section_label = tl!("Base layer objects");
    section_resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, !collapsed, section_label)
    });
    let section_resp = crate::widgets::with_pointer(section_resp, true);
    if section_resp.clicked() {
        editor.ui.timeline.base_objects_collapsed = !collapsed;
    }

    let caret = if collapsed {
        coursecraft_render::Icon::CaretRight
    } else {
        coursecraft_render::Icon::CaretDown
    };
    let caret_x = total_area.min.x + 8.0;
    painter.text(
        pos2(caret_x, header_full_rect.center().y),
        Align2::LEFT_CENTER,
        caret.codepoint().to_string(),
        phosphor.clone(),
        p.text_secondary,
    );
    painter.text(
        pos2(caret_x + 16.0, header_full_rect.center().y),
        Align2::LEFT_CENTER,
        section_label,
        FontId::proportional(11.0),
        p.text_secondary,
    );
    if hide_all {
        bar_painter.text(
            pos2(visible_track.min.x + 8.0, header_full_rect.center().y),
            Align2::LEFT_CENTER,
            tl!("All hidden in Layer settings"),
            FontId::proportional(11.0),
            p.text_tertiary,
        );
    }

    if editor.ui.timeline.base_objects_collapsed {
        return;
    }

    let icon_radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    let ms_to_x = |ms: u32| -> f32 {
        track_rect.min.x + (ms as f32 / duration_ms.max(1) as f32) * track_width
    };

    for (idx, (oid, display_name, timing, hidden_individually)) in base_objects.iter().enumerate() {
        let row_y = start_y + (idx + 1) as f32 * OBJECT_ROW_HEIGHT;
        let header_row_rect = Rect::from_min_max(
            pos2(total_area.min.x, row_y),
            pos2(visible_track.min.x, row_y + OBJECT_ROW_HEIGHT),
        );
        let header_bg_rect = Rect::from_min_max(
            pos2(header_row_rect.min.x - bleed, row_y),
            header_row_rect.max,
        );
        painter.rect_filled(header_bg_rect, CornerRadius::ZERO, p.panel);
        painter.line_segment(
            [header_bg_rect.left_bottom(), header_bg_rect.right_bottom()],
            Stroke::new(1.0, p.border),
        );

        let toggle_rect = Rect::from_center_size(
            pos2(header_row_rect.max.x - 12.0, header_row_rect.center().y),
            vec2(24.0, 24.0),
        );
        editor
            .ui
            .timeline
            .base_hide_toggle_rects
            .insert(oid.clone(), toggle_rect);

        let is_hidden = hide_all || *hidden_individually;
        let tooltip = if hide_all {
            tl!("All base objects are hidden in Layer settings")
        } else if *hidden_individually {
            tl!("Show while this layer shows")
        } else {
            tl!("Hide while this layer shows")
        };
        let toggle_resp = ui
            .interact(
                toggle_rect,
                ui.scope_id()
                    .with("timeline_base_hide")
                    .with(&layer_id)
                    .with(oid),
                Sense::click(),
            )
            .on_hover_text(tooltip);
        let toggle_a11y = craft_i18n::fmt(
            tl!("{action}: {name}"),
            &[("action", tooltip), ("name", display_name.as_str())],
        );
        toggle_resp.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                !hide_all,
                is_hidden,
                toggle_a11y.clone(),
            )
        });
        if !hide_all {
            crate::widgets::paint_focus_ring(ui, toggle_rect, icon_radius, &toggle_resp);
        }
        let toggle_hot = !hide_all && toggle_resp.hovered();
        let toggle_resp = crate::widgets::with_pointer(toggle_resp, !hide_all);
        if !hide_all && toggle_resp.clicked() {
            let mut next = hidden_base_objects.clone();
            if let Some(pos) = next.iter().position(|id| id == oid) {
                next.remove(pos);
            } else {
                next.push(oid.clone());
            }
            actions.push((
                "layer.update",
                serde_json::json!({
                    "slide": &slide_id,
                    "layer": &layer_id,
                    "hidden_base_objects": next,
                }),
            ));
        }

        if toggle_hot {
            painter.rect_filled(toggle_rect.shrink(2.0), icon_radius, p.hover);
        }
        let icon = if is_hidden {
            coursecraft_render::Icon::EyeSlash
        } else {
            coursecraft_render::Icon::Eye
        };
        let icon_color = if hide_all {
            p.text_tertiary
        } else if *hidden_individually {
            p.accent
        } else if toggle_hot {
            p.text
        } else {
            p.text_secondary
        };
        painter.text(
            toggle_rect.center(),
            Align2::CENTER_CENTER,
            icon.codepoint().to_string(),
            phosphor.clone(),
            icon_color,
        );

        let text_x = header_row_rect.min.x + 8.0;
        let name_max_w = (toggle_rect.min.x - 6.0 - text_x).max(0.0);
        let text_color = if is_hidden {
            p.text_tertiary
        } else {
            p.text_secondary
        };
        coursecraft_render::ensure_family_coverage(
            painter.ctx(),
            &egui::FontFamily::Proportional,
            display_name,
        );
        let mut name_job = egui::text::LayoutJob::simple_singleline(
            display_name.clone(),
            FontId::proportional(13.0),
            text_color,
        );
        name_job.wrap = egui::text::TextWrapping::truncate_at_width(name_max_w);
        let name_galley = painter.layout_job(name_job);
        let name_elided = name_galley.elided;
        let name_rect = Rect::from_min_size(
            pos2(
                text_x,
                header_row_rect.center().y - name_galley.size().y * 0.5,
            ),
            name_galley.size(),
        );
        painter.galley(name_rect.min, name_galley, text_color);
        if name_elided {
            ui.interact(
                name_rect,
                ui.scope_id().with("timeline_base_name").with(oid),
                Sense::hover(),
            )
            .on_hover_text(display_name);
        }

        let track_row_rect = Rect::from_min_max(
            pos2(visible_track.min.x, row_y),
            pos2(visible_track.max.x, row_y + OBJECT_ROW_HEIGHT),
        );
        let track_bg_rect = Rect::from_min_max(
            track_row_rect.min,
            pos2(
                (track_row_rect.max.x + bleed).min(painter.clip_rect().max.x),
                track_row_rect.max.y,
            ),
        );
        painter.rect_filled(track_bg_rect, CornerRadius::ZERO, p.panel);
        painter.line_segment(
            [track_bg_rect.left_bottom(), track_bg_rect.right_bottom()],
            Stroke::new(1.0, p.border),
        );
        let bar_x1 = ms_to_x(timing.start_ms);
        let bar_x2 = ms_to_x(timing.end_ms.unwrap_or(duration_ms)).max(bar_x1 + 6.0);
        let bar_rect = Rect::from_min_max(
            pos2(bar_x1, row_y + 6.0),
            pos2(bar_x2, row_y + OBJECT_ROW_HEIGHT - 6.0),
        );
        let bar_fill = if is_hidden { p.hover } else { p.border };
        bar_painter.rect_filled(bar_rect, CornerRadius::same(3), bar_fill);
    }
}

/// How far a group's members' names are indented under its folder row.
pub(crate) const GROUP_INDENT: f32 = 18.0;

/// Shared layout and pointer facts for one frame of timeline rows.
struct RowGeometry {
    total_area: Rect,
    track_rect: Rect,
    visible_track: Rect,
    duration_ms: u32,
    track_width: f32,
    pointer_pos: Option<egui::Pos2>,
    primary_pressed: bool,
    modifiers: egui::Modifiers,
}

/// The shift of the group bar drag, or of the moved bar `oid` rides along with, or 0.
fn group_drag_shift(editor: &Editor, oid: &str) -> i64 {
    editor
        .ui
        .timeline
        .group_drag
        .as_ref()
        .filter(|drag| drag.members.iter().any(|(id, _)| id == oid))
        .map(|drag| drag.delta_ms)
        .or_else(|| {
            // Selected objects ride along with the bar being moved.
            editor
                .ui
                .timeline
                .active_drag
                .as_ref()
                .filter(|drag| drag.companions.iter().any(|(id, _)| id == oid))
                .map(TimelineDrag::move_shift_ms)
        })
        .unwrap_or(0)
}

/// `ms` moved by `shift`, kept inside `u32`.
fn shifted_ms(ms: u32, shift: i64) -> u32 {
    i64::from(ms)
        .saturating_add(shift)
        .clamp(0, i64::from(u32::MAX)) as u32
}

/// The shifts that keep every member inside `0..=duration_ms`.
/// A member that runs to the end of the slide keeps at least `min_len_ms` visible.
fn group_shift_limits(
    members: &[(String, Timing)],
    duration_ms: u32,
    min_len_ms: u32,
) -> (i64, i64) {
    let duration = i64::from(duration_ms);
    let mut min_delta = i64::MIN;
    let mut max_delta = i64::MAX;
    for (_, timing) in members {
        let start = i64::from(timing.start_ms);
        let (lo, room) = match timing.end_ms {
            Some(end) => {
                let end = i64::from(end);
                (-start.min(end), duration - end.max(start))
            }
            None => (-start, duration - i64::from(min_len_ms) - start),
        };
        min_delta = min_delta.max(lo);
        max_delta = max_delta.min(room);
    }
    if members.is_empty() || max_delta < min_delta {
        return (0, 0);
    }
    (min_delta.min(0), max_delta.max(0))
}

/// The earliest start and latest end of the members, as drawn on the track.
/// Open-ended members (`end_ms: None`) remain pinned to `duration_ms` during a shift.
fn group_span(
    objects: &[CachedTimelineObject],
    members: &[usize],
    duration_ms: u32,
    shift: i64,
) -> (u32, u32) {
    let mut start = u32::MAX;
    let mut end = 0;
    for CachedTimelineObject { timing, .. } in members.iter().filter_map(|&i| objects.get(i)) {
        let s = shifted_ms(timing.start_ms, shift);
        let e = timing
            .end_ms
            .map_or(duration_ms, |end_ms| shifted_ms(end_ms, shift));
        start = start.min(s);
        end = end.max(e);
    }
    if start == u32::MAX {
        return (0, 0);
    }
    (start, end.max(start))
}

/// Update or finish the group bar drag. On release, all members move in one undo step.
fn handle_group_drag(editor: &mut Editor, ui: &Ui, duration_ms: u32, track_width: f32) {
    if editor.ui.timeline.group_drag.is_none() {
        return;
    }
    // Consume Escape so cancelling a group bar drag does not also clear the canvas selection.
    let escaped = ui.input_mut(|i| {
        i.consume_key(egui::Modifiers::NONE, Key::Escape)
            || i.consume_key(egui::Modifiers::SHIFT, Key::Escape)
            || i.key_pressed(Key::Escape)
    });
    if escaped {
        editor.ui.timeline.group_drag = None;
        return;
    }
    let pointer_down = ui.input(|i| i.pointer.primary_down());
    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
    let shift = ui.input(|i| i.modifiers.shift);
    if pointer_down {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        if let (Some(pos), Some(drag)) = (pointer_pos, editor.ui.timeline.group_drag.as_mut())
            && track_width > 0.0
        {
            let step: i64 = if shift { 10 } else { 100 };
            let raw = ((pos.x - drag.start_pointer_x) / track_width * duration_ms as f32).round();
            let raw = if raw.is_finite() { raw as i64 } else { 0 };
            let snapped = (raw / step) * step;
            drag.delta_ms = snapped.clamp(drag.min_delta_ms, drag.max_delta_ms);
        }
        return;
    }
    let Some(drag) = editor.ui.timeline.group_drag.take() else {
        return;
    };
    if drag.delta_ms == 0 {
        return;
    }
    let slide_id = editor.selection.slide.clone();
    let steps: Vec<(String, Json)> = drag
        .members
        .iter()
        .map(|(id, timing)| {
            let moved = Timing {
                start_ms: shifted_ms(timing.start_ms, drag.delta_ms),
                end_ms: timing.end_ms.map(|end| shifted_ms(end, drag.delta_ms)),
            };
            (
                "object.update".to_owned(),
                serde_json::json!({ "slide": slide_id, "object": id, "timing": moved }),
            )
        })
        .collect();
    editor.run_batch(&steps);
}

/// Paint a group folder row's label and optional quiet `"Button"` pill for interactive groups.
#[allow(clippy::too_many_arguments)]
fn paint_group_row_label(
    painter: &egui::Painter,
    p: &coursecraft_render::Palette,
    header_row_rect: Rect,
    text_x: f32,
    max_right: f32,
    is_selected: bool,
    member_count: usize,
    interactive_info: Option<(String, bool)>,
) {
    let is_interactive_group = interactive_info
        .as_ref()
        .is_some_and(|(_, interactive)| *interactive);
    let name = match interactive_info
        .as_ref()
        .map(|(group_name, _)| group_name.trim())
    {
        Some(group_name) if !group_name.is_empty() => group_name.to_owned(),
        _ => format!("Group ({member_count})"),
    };
    let text_color = if is_selected {
        p.text
    } else {
        p.text_secondary
    };
    let badge_galley = is_interactive_group.then(|| {
        painter.layout_no_wrap(
            tl!("Button").to_owned(),
            FontId::proportional(coursecraft_render::SIZE_CAPTION),
            p.text_secondary,
        )
    });
    let badge_pad_x = 5.0;
    let badge_pad_y = 2.0;
    let badge_gap = 6.0;
    let badge_w = badge_galley
        .as_ref()
        .map_or(0.0, |galley| galley.size().x + badge_pad_x * 2.0);
    let show_badge = badge_galley.is_some() && (max_right - text_x) >= badge_w + badge_gap + 12.0;
    let name_max_w = if show_badge {
        (max_right - badge_w - badge_gap - text_x).max(0.0)
    } else {
        (max_right - text_x).max(0.0)
    };
    coursecraft_render::ensure_family_coverage(
        painter.ctx(),
        &egui::FontFamily::Proportional,
        &name,
    );
    let mut name_job =
        egui::text::LayoutJob::simple_singleline(name, FontId::proportional(13.0), text_color);
    name_job.wrap = egui::text::TextWrapping::truncate_at_width(name_max_w);
    let galley = painter.layout_job(name_job);
    let name_w = galley.size().x;
    painter.galley(
        pos2(text_x, header_row_rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
    if show_badge && let Some(badge) = badge_galley {
        let pill_h = (badge.size().y + badge_pad_y * 2.0).min(OBJECT_ROW_HEIGHT - 6.0);
        let pill_x = (text_x + name_w + badge_gap).min(max_right - badge_w);
        let pill_rect = Rect::from_min_size(
            pos2(pill_x, header_row_rect.center().y - pill_h * 0.5),
            vec2(badge_w, pill_h),
        );
        let pill_bg = if is_selected {
            p.raised
        } else {
            p.accent_subtle
        };
        painter.rect_filled(
            pill_rect,
            CornerRadius::same(coursecraft_render::RADIUS_SM as u8),
            pill_bg,
        );
        painter.galley(
            pos2(
                pill_rect.min.x + badge_pad_x,
                pill_rect.center().y - badge.size().y * 0.5,
            ),
            badge,
            p.text_secondary,
        );
    }
}

/// An eye or lock icon in a timeline row: a hover fill behind it, then the glyph in
/// accent when on, `text` under the pointer and `text_tertiary` at rest.
#[allow(clippy::too_many_arguments)]
fn paint_row_toggle_icon(
    painter: &egui::Painter,
    p: &coursecraft_render::Palette,
    rect: egui::Rect,
    radius: CornerRadius,
    icon: coursecraft_render::Icon,
    font: FontId,
    on: bool,
    hot: bool,
) {
    if hot {
        painter.rect_filled(rect.shrink(2.0), radius, p.hover);
    }
    let color = if on {
        p.accent
    } else if hot {
        p.text
    } else {
        p.text_tertiary
    };
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon.codepoint().to_string(),
        font,
        color,
    );
}

/// One group's folder row: expand/collapse arrow, name, eye and lock for all members,
/// and a summary bar that moves every member's timing together.
#[allow(clippy::too_many_arguments)]
fn render_group_row(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    bar_painter: &egui::Painter,
    objects: &[CachedTimelineObject],
    display: &[String],
    group: &str,
    members: &[usize],
    row_y: f32,
    g: &RowGeometry,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let member_ids: Vec<String> = members
        .iter()
        .filter_map(|&i| objects.get(i).map(|object| object.id.clone()))
        .collect();
    let Some(first) = member_ids.first().cloned() else {
        return;
    };
    let collapsed = editor.ui.timeline.collapsed_groups.contains(group);

    let row_rect = Rect::from_min_max(
        pos2(g.total_area.min.x, row_y),
        pos2(g.total_area.max.x, row_y + OBJECT_ROW_HEIGHT),
    );
    let header_row_rect = Rect::from_min_max(
        pos2(g.total_area.min.x, row_y),
        pos2(g.visible_track.min.x, row_y + OBJECT_ROW_HEIGHT),
    );
    let bleed = coursecraft_render::PANEL_MARGIN;
    let header_bg_rect = Rect::from_min_max(
        pos2(header_row_rect.min.x - bleed, header_row_rect.min.y),
        header_row_rect.max,
    );
    let toggle_rect = Rect::from_center_size(
        pos2(header_row_rect.min.x + 10.0, header_row_rect.center().y),
        vec2(24.0, 24.0),
    );
    let lock_rect = Rect::from_center_size(
        pos2(header_row_rect.max.x - 12.0, header_row_rect.center().y),
        vec2(24.0, 24.0),
    );
    let eye_rect = lock_rect.translate(vec2(-26.0, 0.0));
    {
        let tl = &mut editor.ui.timeline;
        tl.group_row_rects.insert(group.to_owned(), row_rect);
        tl.group_toggle_rects.insert(group.to_owned(), toggle_rect);
        tl.group_eye_rects.insert(group.to_owned(), eye_rect);
        tl.group_lock_rects.insert(group.to_owned(), lock_rect);
    }

    let row_response = ui.interact(
        row_rect,
        ui.scope_id().with("timeline_group_row").with(group),
        Sense::click(),
    );

    let (all_hidden, all_locked) = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .map(|slide| {
            let flags: Vec<(bool, bool)> = member_ids
                .iter()
                .filter_map(|id| slide.object(id))
                .map(|(o, _)| (o.editor_hidden, o.locked))
                .collect();
            (
                !flags.is_empty() && flags.iter().all(|(h, _)| *h),
                !flags.is_empty() && flags.iter().all(|(_, l)| *l),
            )
        })
        .unwrap_or((false, false));

    let toggle_label = if collapsed {
        tl!("Expand group")
    } else {
        tl!("Collapse group")
    };
    let eye_label = if all_hidden {
        tl!("Show group (editor and player)")
    } else {
        tl!("Hide group (editor and player)")
    };
    let lock_label = if all_locked {
        tl!("Unlock group")
    } else {
        tl!("Lock group")
    };
    let toggle_resp = ui
        .interact(
            toggle_rect,
            ui.scope_id().with("timeline_group_toggle").with(group),
            Sense::click(),
        )
        .on_hover_text(toggle_label);
    let eye_resp = ui
        .interact(
            eye_rect,
            ui.scope_id().with("timeline_group_eye").with(group),
            Sense::click(),
        )
        .on_hover_text(eye_label);
    let lock_resp = ui
        .interact(
            lock_rect,
            ui.scope_id().with("timeline_group_lock").with(group),
            Sense::click(),
        )
        .on_hover_text(lock_label);
    toggle_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, toggle_label));
    eye_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, eye_label));
    lock_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, lock_label));
    let eye_hot = eye_resp.hovered();
    let lock_hot = lock_resp.hovered();
    let icon_radius = CornerRadius::same(coursecraft_render::RADIUS_SM as u8);
    crate::widgets::paint_focus_ring(ui, toggle_rect, icon_radius, &toggle_resp);
    crate::widgets::paint_focus_ring(ui, eye_rect, icon_radius, &eye_resp);
    crate::widgets::paint_focus_ring(ui, lock_rect, icon_radius, &lock_resp);
    let toggle_resp = crate::widgets::with_pointer(toggle_resp, true);
    let eye_resp = crate::widgets::with_pointer(eye_resp, true);
    let lock_resp = crate::widgets::with_pointer(lock_resp, true);

    if toggle_resp.clicked() {
        toggle_group_collapsed(editor, ui.ctx(), group);
    }
    if eye_resp.clicked() {
        let hidden = !all_hidden;
        if set_group_flag(
            editor,
            &member_ids,
            "object.hide_in_editor",
            "hidden",
            hidden,
        ) && hidden
        {
            for id in &member_ids {
                if editor.selection.contains(id) {
                    editor.selection.toggle(id);
                }
            }
        }
    }
    if lock_resp.clicked() {
        set_group_flag(editor, &member_ids, "object.lock", "locked", !all_locked);
    }
    let on_icons = g.pointer_pos.is_some_and(|pos| {
        toggle_rect.contains(pos) || eye_rect.contains(pos) || lock_rect.contains(pos)
    });

    if row_response.container_secondary_clicked() {
        editor.ui.timeline.clear_bullet_focus(ui.ctx());
        editor.ui.last_active_area = crate::ActiveArea::Canvas;
        if !editor.selection.contains(&first) {
            select_timeline_row(editor, objects, &first, egui::Modifiers::NONE);
        }
    }
    row_response.container_context_menu(|ui| {
        crate::timeline_menu::show_row_menu(editor, ui);
    });
    if row_response.double_clicked()
        && g.pointer_pos
            .is_some_and(|pos| header_row_rect.contains(pos) && !on_icons)
    {
        toggle_group_collapsed(editor, ui.ctx(), group);
    }

    let is_selected = member_ids.iter().all(|id| editor.selection.contains(id));
    let is_dragged = editor
        .ui
        .timeline
        .active_row_drag
        .as_ref()
        .is_some_and(|drag| drag.unit_ids.contains(&first));
    let row_bg = if is_dragged {
        p.hover
    } else if is_selected {
        p.accent_subtle
    } else {
        p.panel
    };
    painter.rect_filled(header_bg_rect, CornerRadius::ZERO, row_bg);

    let phosphor = FontId::new(12.0, egui::FontFamily::Name("phosphor".into()));
    let caret = if collapsed {
        coursecraft_render::Icon::CaretRight
    } else {
        coursecraft_render::Icon::CaretDown
    };
    painter.text(
        toggle_rect.center(),
        Align2::CENTER_CENTER,
        caret.codepoint().to_string(),
        phosphor.clone(),
        p.text_secondary,
    );
    let icon_x = toggle_rect.max.x;
    painter.text(
        pos2(icon_x, header_row_rect.center().y),
        Align2::LEFT_CENTER,
        coursecraft_render::Icon::Stack.codepoint().to_string(),
        phosphor.clone(),
        p.text_tertiary,
    );
    let interactive_group_info: Option<(String, bool)> = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|slide| {
            let (g, _) = slide.interactive_group(group)?;
            Some((
                crate::object_names::group_display_name(slide, group)?,
                g.interactive,
            ))
        });
    paint_group_row_label(
        painter,
        &p,
        header_row_rect,
        icon_x + 16.0,
        eye_rect.min.x - 6.0,
        is_selected,
        member_ids.len(),
        interactive_group_info,
    );
    for (rect, icon, on, hot) in [
        (
            eye_rect,
            if all_hidden {
                coursecraft_render::Icon::EyeSlash
            } else {
                coursecraft_render::Icon::Eye
            },
            all_hidden,
            eye_hot,
        ),
        (
            lock_rect,
            if all_locked {
                coursecraft_render::Icon::Lock
            } else {
                coursecraft_render::Icon::LockOpen
            },
            all_locked,
            lock_hot,
        ),
    ] {
        paint_row_toggle_icon(
            painter,
            &p,
            rect,
            icon_radius,
            icon,
            phosphor.clone(),
            on,
            hot,
        );
    }

    // Track side: row background and the summary bar.
    let track_row_rect = Rect::from_min_max(
        pos2(g.visible_track.min.x, row_y),
        pos2(g.visible_track.max.x, row_y + OBJECT_ROW_HEIGHT),
    );
    let track_bg_rect = Rect::from_min_max(
        track_row_rect.min,
        pos2(
            (track_row_rect.max.x + bleed).min(painter.clip_rect().max.x),
            track_row_rect.max.y,
        ),
    );
    painter.rect_filled(track_bg_rect, CornerRadius::ZERO, row_bg);
    painter.line_segment(
        [track_bg_rect.left_bottom(), track_bg_rect.right_bottom()],
        Stroke::new(1.0, p.border),
    );

    let duration_ms = g.duration_ms.max(1);
    let dragging_this = editor
        .ui
        .timeline
        .group_drag
        .as_ref()
        .is_some_and(|drag| drag.group == group);
    let shift = editor
        .ui
        .timeline
        .group_drag
        .as_ref()
        .filter(|drag| drag.group == group)
        .map_or(0, |drag| drag.delta_ms);
    let (span_start, span_end) = group_span(objects, members, g.duration_ms, shift);
    let ms_to_x =
        |ms: u32| -> f32 { g.track_rect.min.x + (ms as f32 / duration_ms as f32) * g.track_width };
    let x1 = ms_to_x(span_start);
    let x2 = ms_to_x(span_end).max(x1 + 6.0);
    let bar_rect = Rect::from_min_max(pos2(x1, row_y + 7.0), pos2(x2, row_y + 21.0));
    editor
        .ui
        .timeline
        .group_bar_rects
        .insert(group.to_owned(), bar_rect);
    let radius = CornerRadius::same(coursecraft_render::RADIUS_MD as u8);
    let bar_color = if is_selected || dragging_this {
        p.accent
    } else {
        p.hover
    };
    bar_painter.rect_filled(bar_rect, radius, bar_color.gamma_multiply(0.7));
    bar_painter.rect_stroke(
        bar_rect,
        radius,
        Stroke::new(1.0, bar_color),
        StrokeKind::Inside,
    );
    if let Some((grp, _)) = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|s| s.group(group))
        && grp.has_animation()
    {
        paint_anim_strips(
            bar_painter,
            grp.entrance.as_ref(),
            grp.exit.as_ref(),
            &grp.emphasis,
            &[],
            span_start,
            span_end,
            bar_rect,
            &ms_to_x,
        );
    }
    ui.interact(
        bar_rect.intersect(g.visible_track),
        ui.scope_id().with("timeline_group_bar").with(group),
        Sense::hover(),
    )
    .on_hover_text(crate::i18n::translate_with(
        "{start} – {end} (drag to move the whole group)",
        &[
            (
                "start",
                &crate::i18n::ltr(&format_seconds(u64::from(span_start))),
            ),
            (
                "end",
                &crate::i18n::ltr(&format_seconds(u64::from(span_end))),
            ),
        ],
    ));

    let hit = GroupRowHit {
        row_rect,
        header_row_rect,
        bar_rect,
        pointer_in_row: row_response.contains_pointer(),
        on_icons,
    };
    handle_group_row_press(
        editor, ui, objects, display, group, members, &first, &hit, g,
    );
}

/// Where a group row's parts are this frame.
struct GroupRowHit {
    row_rect: Rect,
    header_row_rect: Rect,
    bar_rect: Rect,
    pointer_in_row: bool,
    on_icons: bool,
}

/// A press on a group row: the bar starts a group timing drag, the header a reorder.
#[allow(clippy::too_many_arguments)]
fn handle_group_row_press(
    editor: &mut Editor,
    ui: &Ui,
    objects: &[CachedTimelineObject],
    display: &[String],
    group: &str,
    members: &[usize],
    first: &str,
    hit: &GroupRowHit,
    g: &RowGeometry,
) {
    let GroupRowHit {
        row_rect,
        header_row_rect,
        bar_rect,
        pointer_in_row,
        on_icons,
    } = *hit;
    let tl = &editor.ui.timeline;
    let idle = tl.active_drag.is_none()
        && tl.active_row_drag.is_none()
        && tl.cue_drag.is_none()
        && tl.group_drag.is_none()
        && tl.bullet_drag.is_none();
    let Some(pos) = g.pointer_pos.filter(|_| idle && !on_icons) else {
        return;
    };
    let in_track = (g.visible_track.min.x..=g.visible_track.max.x).contains(&pos.x);
    if in_track && bar_rect.contains(pos) {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
        if g.primary_pressed {
            editor.ui.timeline.clear_bullet_focus(ui.ctx());
            select_timeline_row(editor, objects, first, g.modifiers);
            let timings: Vec<(String, Timing)> = members
                .iter()
                .filter_map(|&i| objects.get(i))
                .map(|object| (object.id.clone(), object.timing))
                .collect();
            let (min_delta_ms, max_delta_ms) = group_shift_limits(&timings, g.duration_ms, 100);
            editor.ui.timeline.group_drag = Some(GroupBarDrag {
                group: group.to_owned(),
                members: timings,
                start_pointer_x: pos.x,
                delta_ms: 0,
                min_delta_ms,
                max_delta_ms,
            });
        }
    } else if header_row_rect.contains(pos) && pointer_in_row {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
        if g.primary_pressed {
            editor.ui.timeline.clear_bullet_focus(ui.ctx());
            select_timeline_row(editor, objects, first, g.modifiers);
            if editor.selection.contains(first) {
                let unit_ids = row_unit_ids(editor, objects, first);
                let target_slot = display.iter().position(|id| *id == first).unwrap_or(0);
                editor.ui.timeline.active_row_drag = Some(TimelineRowDrag {
                    start_pointer_y: pos.y,
                    unit_ids,
                    moved: false,
                    target_slot,
                });
            }
        }
    } else if row_rect.contains(pos) && g.primary_pressed {
        editor.ui.timeline.clear_bullet_focus(ui.ctx());
        select_timeline_row(editor, objects, first, g.modifiers);
    }
}

/// Run `command` with `key: value` on every member, as one undo step.
fn set_group_flag(
    editor: &mut Editor,
    member_ids: &[String],
    command: &str,
    key: &str,
    value: bool,
) -> bool {
    let slide_id = editor.selection.slide.clone();
    let steps: Vec<(String, Json)> = member_ids
        .iter()
        .map(|id| {
            let mut params = serde_json::json!({ "slide": slide_id, "object": id });
            if let Some(map) = params.as_object_mut() {
                map.insert(key.to_owned(), Json::Bool(value));
            }
            (command.to_owned(), params)
        })
        .collect();
    editor.run_batch(&steps).is_some()
}

/// Collapse an expanded group row, or expand a collapsed one.
fn toggle_group_collapsed(editor: &mut Editor, ctx: &egui::Context, group: &str) {
    let tl = &mut editor.ui.timeline;
    if !tl.collapsed_groups.remove(group) {
        tl.collapsed_groups.insert(group.to_owned());
        tl.clear_bullet_focus(ctx);
    }
}

/// The most a pinch can zoom the timeline in.
const TIMELINE_MAX_ZOOM: f32 = 20.0;

/// Pinch (or Ctrl+scroll) over the timeline zooms around the pointer, and a
/// sideways two-finger swipe (or Shift+scroll) pans once it is zoomed in.
///
/// With the fixed scale a second is as long on every slide, so the zoom goes both ways and a
/// short slide can end before the panel does.
fn zoom_and_scroll_track(editor: &mut Editor, ui: &Ui, area: Rect, track: Rect, duration_ms: u32) {
    let width = track.width();
    let scale = &mut editor.ui.timeline_scale;
    let state = &mut editor.ui.timeline;
    if scale.fixed {
        state.zoom = scale.zoom(duration_ms, width);
    }
    let mut zooming = false;
    if ui.rect_contains_pointer(area)
        && state.active_drag.is_none()
        && state.group_drag.is_none()
        && state.anim_drag.is_none()
        && state.bullet_drag.is_none()
    {
        let (delta, scroll, pointer) = ui.input(|i| {
            (
                i.zoom_delta(),
                i.smooth_scroll_delta().x,
                i.pointer.hover_pos(),
            )
        });
        if delta.is_finite() && delta > 0.0 && (delta - 1.0).abs() >= 0.0001 {
            let zoom = if scale.fixed {
                scale.points_per_s =
                    crate::TimelineScale::points_for(state.zoom * delta, duration_ms, width);
                state.scale_changed = true;
                zooming = true;
                scale.zoom(duration_ms, width)
            } else {
                (state.zoom * delta).clamp(1.0, TIMELINE_MAX_ZOOM)
            };
            let anchor = pointer
                .map_or(0.0, |pos| pos.x - track.min.x)
                .clamp(0.0, width);
            let fraction = (anchor + state.scroll_x) / (width * state.zoom);
            state.zoom = zoom;
            state.scroll_x = fraction * width * zoom - anchor;
        }
        state.scroll_x -= scroll;
    }
    if !state.zoom.is_finite() {
        state.zoom = 1.0;
    }
    let max_scroll = width * (state.zoom - 1.0);
    state.scroll_x = if state.scroll_x.is_finite() {
        state.scroll_x.clamp(0.0, max_scroll.max(0.0))
    } else {
        0.0
    };
    // Kept once the wheel rests, not at every step of it.
    if zooming {
        ui.ctx().request_repaint();
    } else if state.scale_changed {
        crate::timeline_scale::remember(editor);
    }
}

/// Render the Timeline bottom panel, with the Slide Layers panel on its right.
pub fn show_timeline_panel(
    editor: &mut Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
) {
    // A master has no layers, so the layers panel is hidden there.
    if editor.ui.master_view {
        show_timeline_content(editor, ui, actions);
        return;
    }

    let total = ui.available_rect_before_wrap();
    // A window this narrow cannot give both panels usable width; keep the
    // timeline only rather than lay out a negative-width layers panel.
    if !total.is_finite() || total.width() < 240.0 {
        show_timeline_content(editor, ui, actions);
        return;
    }
    let desired = if total.width() < crate::LAYERS_PANEL_NARROW_BELOW {
        crate::LAYERS_PANEL_NARROW_WIDTH
    } else {
        crate::LAYERS_PANEL_WIDTH
    };
    // Never let the layers panel take the whole bottom panel on a tiny window.
    let layers_width = desired.min((total.width() - 120.0).max(120.0)).max(120.0);
    let right_x = total.max.x - layers_width;
    let divider_rect =
        Rect::from_min_max(pos2(right_x - 1.0, total.min.y), pos2(right_x, total.max.y));
    let left_rect = Rect::from_min_max(total.min, pos2(right_x - 1.0, total.max.y));
    let right_rect = Rect::from_min_max(pos2(right_x, total.min.y), total.max);

    let p = coursecraft_render::palette(ui.ctx());
    ui.painter()
        .rect_filled(divider_rect, CornerRadius::ZERO, p.border);

    let parent_clip = ui.clip_rect();
    let mut left_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    left_ui.set_clip_rect(left_rect.intersect(parent_clip));
    show_timeline_content(editor, &mut left_ui, actions);

    let mut right_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    right_ui.set_clip_rect(right_rect.intersect(parent_clip));
    crate::layers::show_layers_panel(editor, &mut right_ui, actions);
}

/// Inline text field for renaming an object in the timeline's left column.
fn show_object_rename_editor(
    editor: &mut Editor,
    ui: &mut Ui,
    rect: Rect,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let Some(rename) = editor.ui.timeline.object_rename.clone() else {
        return;
    };
    let mut buffer = rename.buffer.clone();
    let edit_id = Id::unique(("timeline_object_rename", &rename.object));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.spacing_mut().item_spacing = egui::Vec2::ZERO;
    if rename.just_entered {
        ui.memory_mut(|m| m.request_focus(edit_id));
        let mut state = egui::text_edit::TextEditState::default();
        state
            .cursor
            .set_char_range(Some(egui::text_selection::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(buffer.chars().count()),
            )));
        state.store(ui.ctx(), edit_id);
        if let Some(state) = editor.ui.timeline.object_rename.as_mut() {
            state.just_entered = false;
        }
    }
    let output = crate::widgets::text_field_show(
        &mut child,
        TextEdit::singleline(&mut buffer)
            .align(egui::Align2::LEFT_CENTER)
            .id(edit_id)
            .font(FontId::proportional(13.0))
            .desired_width(rect.width())
            .margin(egui::Margin::same(1)),
    );
    if let Some(state) = editor.ui.timeline.object_rename.as_mut() {
        state.buffer = buffer.clone();
    }
    let enter = ui.input(|i| i.key_pressed(Key::Enter));
    let escaped = ui.input(|i| i.key_pressed(Key::Escape));
    let lost = output.response.lost_focus();
    if escaped {
        editor.ui.timeline.object_rename = None;
    } else if enter || lost {
        let name = buffer.trim().to_owned();
        if !name.is_empty() && name != rename.original {
            actions.push((
                "object.update",
                serde_json::json!({
                    "slide": rename.slide,
                    "object": rename.object,
                    "name": name,
                }),
            ));
        }
        editor.ui.timeline.object_rename = None;
    }
}

/// The name row of the two cue rename dialogs. True when Enter was pressed in the field.
fn cue_name_field(ui: &mut Ui, text: &mut String, error: &Option<String>, salt: &str) -> bool {
    let form = Form::new(ui, &[tl!("Cue name")]);
    let response = form.row(ui, tl!("Cue name"), |ui, width| {
        crate::widgets::text_field(
            ui,
            TextEdit::singleline(text)
                .id_salt(salt)
                .desired_width(width)
                .align(crate::i18n::text_edit_align()),
        )
    });
    if let Some(error) = error {
        ui.colored_label(coursecraft_render::palette(ui.ctx()).danger, error);
    }
    (response.has_focus() || response.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// Rename window opened by double-clicking a cue marker.
fn show_cue_rename_window(
    editor: &mut Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let Some(mut rename) = editor.ui.timeline.cue_rename.take() else {
        return;
    };
    let mut open = true;
    let mut commit = false;
    let mut cancel = false;
    Dialog::new(
        crate::tl!("Rename cue"),
        egui::Id::unique(("coursecraft_dialog", "Rename cue")),
    )
    .width(crate::dialog::DIALOG_SMALL)
    .open(&mut open)
    .show_with_footer(ui.ctx(), |dialog| {
        dialog.body(|ui| {
            commit = cue_name_field(
                ui,
                &mut rename.text,
                &rename.error,
                "timeline_cue_rename_text",
            )
        });
        match dialog.actions(Actions::cancel_and(tl!("Rename"))) {
            Some(Action::Primary) => commit = true,
            Some(_) => cancel = true,
            None => {}
        }
    });
    if !open {
        cancel = true;
    }
    if commit {
        let name = rename.text.trim();
        if name.is_empty() {
            rename.error = Some(crate::tl!("Cue name cannot be empty").to_owned());
            editor.ui.timeline.cue_rename = Some(rename);
        } else {
            actions.push((
                "video.set_cue",
                serde_json::json!({
                    "slide": rename.slide,
                    "object": rename.object,
                    "cue": rename.cue,
                    "patch": { "name": name },
                }),
            ));
        }
    } else if !cancel {
        editor.ui.timeline.cue_rename = Some(rename);
    }
}

fn show_slide_cue_rename_window(
    editor: &mut Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let Some(mut rename) = editor.ui.timeline.slide_cue_rename.take() else {
        return;
    };
    let mut open = true;
    let mut commit = false;
    let mut cancel = false;
    Dialog::new(
        crate::tl!("Rename timeline cue"),
        egui::Id::unique(("coursecraft_dialog", "Rename timeline cue")),
    )
    .width(crate::dialog::DIALOG_SMALL)
    .open(&mut open)
    .show_with_footer(ui.ctx(), |dialog| {
        dialog.body(|ui| {
            commit = cue_name_field(
                ui,
                &mut rename.text,
                &rename.error,
                "timeline_slide_cue_rename_text",
            )
        });
        match dialog.actions(Actions::cancel_and(tl!("Rename"))) {
            Some(Action::Primary) => commit = true,
            Some(_) => cancel = true,
            None => {}
        }
    });
    if !open {
        cancel = true;
    }
    if commit {
        let name = rename.text.trim();
        if name.is_empty() {
            rename.error = Some(crate::tl!("Cue name cannot be empty").to_owned());
            editor.ui.timeline.slide_cue_rename = Some(rename);
        } else {
            let mut params = serde_json::json!({
                "slide": rename.slide,
                "cue": rename.cue,
                "patch": { "name": name },
            });
            if let Some(lid) = rename.layer {
                params["layer"] = serde_json::json!(lid);
            }
            actions.push(("slide.set_cue", params));
        }
    } else if !cancel {
        editor.ui.timeline.slide_cue_rename = Some(rename);
    }
}

fn count_video_cue_triggers(
    slide: &coursecraft_course::Slide,
    object_id: &str,
    cue_id: &str,
) -> usize {
    let matches = |t: &coursecraft_course::Trigger| {
        matches!(
            &t.when,
            coursecraft_course::Event::CueReached { object, cue }
                if object == object_id && cue == cue_id
        )
    };
    slide.triggers.iter().filter(|t| matches(t)).count()
        + slide
            .layers
            .iter()
            .map(|l| l.triggers.iter().filter(|t| matches(t)).count())
            .sum::<usize>()
}

pub(crate) fn count_slide_cue_triggers(
    slide: &coursecraft_course::Slide,
    layer_id: Option<&str>,
    cue_id: &str,
) -> usize {
    let on = |owner: Option<&str>, list: &[coursecraft_course::Trigger]| {
        list.iter()
            .filter(|t| t.uses_cue(owner, layer_id, cue_id))
            .count()
    };
    on(None, &slide.triggers)
        + slide
            .layers
            .iter()
            .map(|l| on(Some(l.id.as_str()), &l.triggers))
            .sum::<usize>()
}

pub(crate) fn show_cue_delete_confirm_window(editor: &mut Editor, ctx: &egui::Context) {
    let Some(pending) = editor.ui.timeline.pending_delete_cue.clone() else {
        return;
    };
    if editor.session.course.slide(&pending.slide).is_none() {
        editor.ui.timeline.pending_delete_cue = None;
        return;
    }
    let count_str = pending.trigger_count.to_string();
    let message = if pending.trigger_count == 1 {
        crate::i18n::translate_with(
            "1 trigger uses \"{name}\". Deleting this cue also removes that trigger.",
            &[("name", &pending.cue_name)],
        )
    } else {
        crate::i18n::translate_with(
            "{count} triggers use \"{name}\". Deleting this cue also removes those triggers.",
            &[("count", &count_str), ("name", &pending.cue_name)],
        )
    };
    let answer = crate::dialog::confirm(
        ctx,
        egui::Id::unique(("coursecraft_dialog", "Delete cue?")),
        tl!("Delete cue?"),
        &message,
        Actions::new()
            .cancel(tl!("Cancel"))
            .danger(tl!("Delete cue")),
    );
    let confirm = answer == Some(Action::Primary);
    if confirm {
        if let Some(oid) = &pending.object {
            editor.run(
                "video.remove_cue",
                serde_json::json!({
                    "slide": pending.slide,
                    "object": oid,
                    "cue": pending.cue,
                }),
            );
            editor.ui.timeline.cue_selected = None;
        } else {
            let mut params = serde_json::json!({
                "slide": pending.slide,
                "cue": pending.cue,
            });
            if let Some(lid) = &pending.layer {
                params["layer"] = serde_json::json!(lid);
            }
            editor.run("slide.remove_cue", params);
            editor.ui.timeline.slide_cue_selected = None;
        }
        editor.ui.timeline.pending_delete_cue = None;
    } else if answer.is_some() {
        editor.ui.timeline.pending_delete_cue = None;
    }
}

struct SlideCueRulerContext<'a> {
    slide_id: &'a str,
    selected_layer_id: &'a Option<String>,
    slide_cues: &'a [coursecraft_course::SlideCue],
    track_rect: Rect,
    ruler_rect: Rect,
    visible_track: Rect,
    duration_ms: u32,
    track_width: f32,
    pointer_pos: Option<egui::Pos2>,
    word_snap_ms: &'a [u32],
}

fn render_slide_cue_markers(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    ctx: &SlideCueRulerContext<'_>,
    actions: &mut Vec<(&'static str, Json)>,
) -> bool {
    let SlideCueRulerContext {
        slide_id,
        selected_layer_id,
        slide_cues,
        track_rect,
        ruler_rect,
        visible_track,
        duration_ms,
        track_width,
        pointer_pos,
        word_snap_ms,
    } = ctx;
    let duration_ms = *duration_ms;
    let track_width = *track_width;

    editor.ui.timeline.slide_cue_rects.clear();
    let mut slide_cue_markers: Vec<(coursecraft_course::SlideCue, Rect, usize)> = Vec::new();
    for (idx, cue) in (*slide_cues).iter().enumerate() {
        let dragging_this = editor
            .ui
            .timeline
            .slide_cue_drag
            .as_ref()
            .is_some_and(|d| &d.layer == *selected_layer_id && d.cue_id == cue.id);
        let at_ms = if dragging_this {
            editor
                .ui
                .timeline
                .slide_cue_drag
                .as_ref()
                .map_or(cue.at_ms, |d| d.current_at_ms)
        } else {
            cue.at_ms
        };
        let cx =
            track_rect.min.x + (at_ms.min(duration_ms) as f32 / duration_ms as f32) * track_width;
        let number = idx + 1;
        let badge_width = numbered_cue_badge_width(number);
        // Shift edge badges inward so the whole badge (and its number) stays
        // inside the ruler instead of being clipped at the track ends. The
        // shifted rect is what is drawn and hit-tested below.
        let min_cx = visible_track.min.x + badge_width / 2.0;
        let max_cx = visible_track.max.x - badge_width / 2.0;
        let drawn_cx = if max_cx >= min_cx {
            cx.clamp(min_cx, max_cx)
        } else {
            visible_track.center().x
        };
        let rect = Rect::from_center_size(
            pos2(drawn_cx, ruler_rect.max.y - 8.5),
            vec2(badge_width, 16.0),
        );
        if visible_track.x_range().contains(cx) {
            slide_cue_markers.push((cue.clone(), rect, number));
        }
    }
    let on_slide_cue =
        pointer_pos.is_some_and(|pos| slide_cue_markers.iter().any(|(_, r, _)| r.contains(pos)));

    let ruler_cue_painter = painter.with_clip_rect(painter.clip_rect().intersect(
        Rect::from_x_y_ranges(visible_track.x_range(), ruler_rect.y_range()),
    ));
    for (cue, rect, number) in &slide_cue_markers {
        let selected = editor
            .ui
            .timeline
            .slide_cue_selected
            .as_ref()
            .is_some_and(|(l, id)| l == *selected_layer_id && id == &cue.id);
        let response = ui
            .interact(
                *rect,
                ui.scope_id()
                    .with("timeline_slide_cue")
                    .with(cue.id.as_str()),
                Sense::click_and_drag(),
            )
            .on_hover_text(format!(
                "{} ({})",
                cue.name,
                format_seconds(u64::from(cue.at_ms))
            ));
        draw_numbered_cue_marker(&ruler_cue_painter, rect.center(), *number, selected);
        cue_marker_cursor(ui, &response);
        editor
            .ui
            .timeline
            .slide_cue_rects
            .insert(cue.id.clone(), *rect);
        if response.clicked() {
            editor.ui.timeline.cue_selected = None;
            editor.ui.timeline.slide_cue_selected =
                Some(((*selected_layer_id).clone(), cue.id.clone()));
            cuts::clear_media_focus_and_selection(editor);
        }
        if response.double_clicked() {
            editor.ui.timeline.cue_selected = None;
            editor.ui.timeline.slide_cue_selected =
                Some(((*selected_layer_id).clone(), cue.id.clone()));
            cuts::clear_media_focus_and_selection(editor);
            editor.ui.timeline.slide_cue_rename = Some(SlideCueRename {
                slide: (*slide_id).to_owned(),
                layer: (*selected_layer_id).clone(),
                cue: cue.id.clone(),
                text: cue.name.clone(),
                error: None,
            });
        }
        if response.secondary_clicked() {
            editor.ui.timeline.cue_selected = None;
            editor.ui.timeline.slide_cue_selected =
                Some(((*selected_layer_id).clone(), cue.id.clone()));
            cuts::clear_media_focus_and_selection(editor);
        }
        response.context_menu(|ui| {
            if ui.button(tl!("Jump to cue")).clicked() {
                let target_ms = cue.at_ms.min(duration_ms);
                editor.ui.timeline.playhead_ms = target_ms;
                editor
                    .timeline_playback
                    .seek_to(target_ms, duration_ms, editor.timeline_mono_ms);
                ui.ctx().request_repaint();
                ui.close();
            }
            if ui.button(tl!("Rename")).clicked() {
                editor.ui.timeline.cue_selected = None;
                editor.ui.timeline.slide_cue_selected =
                    Some(((*selected_layer_id).clone(), cue.id.clone()));
                cuts::clear_media_focus_and_selection(editor);
                editor.ui.timeline.slide_cue_rename = Some(SlideCueRename {
                    slide: (*slide_id).to_owned(),
                    layer: (*selected_layer_id).clone(),
                    cue: cue.id.clone(),
                    text: cue.name.clone(),
                    error: None,
                });
                ui.close();
            }
            if ui.button(tl!("Delete cue")).clicked() {
                let trigger_count = editor.session.course.slide(slide_id).map_or(0, |s| {
                    count_slide_cue_triggers(s, (*selected_layer_id).as_deref(), &cue.id)
                });
                if trigger_count == 0 {
                    let mut params = serde_json::json!({
                        "slide": *slide_id,
                        "cue": cue.id,
                    });
                    if let Some(lid) = *selected_layer_id {
                        params["layer"] = serde_json::json!(lid);
                    }
                    actions.push(("slide.remove_cue", params));
                    editor.ui.timeline.slide_cue_selected = None;
                } else {
                    editor.ui.timeline.pending_delete_cue = Some(PendingDeleteCue {
                        slide: (*slide_id).to_owned(),
                        object: None,
                        layer: (*selected_layer_id).clone(),
                        cue: cue.id.clone(),
                        cue_name: cue.name.clone(),
                        trigger_count,
                    });
                }
                ui.close();
            }
        });
        if response.drag_started() {
            // Travel is measured from where the pointer actually pressed,
            // not the badge centre, so grabbing near an edge does not jump.
            let start_pointer_x = ui
                .input(|i| i.pointer.press_origin())
                .or(*pointer_pos)
                .map_or(rect.center().x, |pos| pos.x);
            editor.ui.timeline.slide_cue_drag = Some(SlideCueDrag {
                layer: (*selected_layer_id).clone(),
                cue_id: cue.id.clone(),
                orig_at_ms: cue.at_ms,
                current_at_ms: cue.at_ms,
                start_pointer_x,
                duration_ms,
            });
        }
        if response.dragged()
            && let Some(pos) = *pointer_pos
            && let Some(drag) = &mut editor.ui.timeline.slide_cue_drag
            && &drag.layer == *selected_layer_id
            && drag.cue_id == cue.id
        {
            let (snapped, word_snap) = dragged_cue_time(
                f64::from(drag.orig_at_ms),
                pos.x - drag.start_pointer_x,
                track_width,
                duration_ms,
                word_snap_ms,
                ui.input(|i| i.modifiers.shift),
            );
            drag.current_at_ms = snapped.round() as u32;
            // The guide only claims a snap the clamped drag actually reached.
            if word_snap == Some(drag.current_at_ms) {
                editor.ui.timeline.active_snap_ms = word_snap;
            }
        }
        if response.drag_stopped()
            && let Some(drag) = editor.ui.timeline.slide_cue_drag.take()
            && &drag.layer == *selected_layer_id
            && drag.cue_id == cue.id
            && drag.current_at_ms != drag.orig_at_ms
        {
            let mut params = serde_json::json!({
                "slide": *slide_id,
                "cue": drag.cue_id,
                "patch": { "at_ms": drag.current_at_ms },
            });
            if let Some(ref lid) = drag.layer {
                params["layer"] = serde_json::json!(lid);
            }
            actions.push(("slide.set_cue", params));
        }
    }
    on_slide_cue
}

/// Draw one of the bottom tabs other than the timeline.
pub fn show_bottom_tab(
    editor: &mut Editor,
    ui: &mut Ui,
    tab: BottomTab,
    actions: &mut Vec<(&'static str, Json)>,
) {
    match tab {
        BottomTab::Timeline => {}
        BottomTab::States => crate::states::show_states_tab(editor, ui, actions),
        BottomTab::Triggers => crate::triggers::show_triggers_tab(editor, ui, actions),
        BottomTab::Variables => crate::variables::show_variables_tab(editor, ui, actions),
        BottomTab::Question => crate::question::show_question_tab(editor, ui, actions),
    }
}

/// Why a bottom tab has nothing to show for the slide in hand, if it has not:
/// the fixed panel hides these tabs, a dock panel says why.
#[must_use]
pub fn bottom_tab_unavailable(editor: &Editor, tab: BottomTab) -> Option<&'static str> {
    if editor.ui.master_view {
        return match tab {
            BottomTab::Timeline => None,
            // Masters carry states and triggers; built-ins such as `%Slide.Reference%` show too.
            BottomTab::States | BottomTab::Triggers | BottomTab::Variables => None,
            BottomTab::Question => Some(tl!("Slide masters have no question.")),
        };
    }
    let slide_is_draw = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .is_some_and(|slide| slide.draw.is_some());
    (tab == BottomTab::Question
        && slide_is_draw
        && !crate::question::has_multi_question_selection(editor))
    .then(|| tl!("A draw slide has no question."))
}

pub(crate) fn show_timeline_content(
    editor: &mut Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
) {
    if editor.ui.master_view && editor.ui.bottom_tab == BottomTab::Question {
        editor.ui.bottom_tab = BottomTab::Timeline;
    }
    if !editor.ui.dock.enabled && crate::tutorials::is_recording(ui.ctx()) {
        crate::tutorials::record_panel(
            ui.ctx(),
            crate::dock::Panel::for_bottom_tab(editor.ui.bottom_tab),
            ui.max_rect(),
        );
    }
    editor.ui.timeline.sync(
        &editor.session.course,
        &editor.selection,
        editor.session.revision,
    );
    cuts::revalidate(editor);
    refresh_transcript_flags(editor);
    editor.ui.timeline.active_snap_ms = None;
    #[cfg(test)]
    {
        editor.ui.timeline.snap_guide_x = None;
    }

    // Escape cancels a row drag without also clearing the selection on the canvas.
    if editor.ui.timeline.active_row_drag.is_some()
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        editor.ui.timeline.active_row_drag = None;
    }

    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        ui.horizontal(|ui| {
            ui.label(tl!("No slide selected"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                crate::dock::show_bottom_collapse_button(editor, ui);
            });
        });
        return;
    };

    let slide_id = slide.id.clone();
    let selected_layer_id = editor.selection.layer.clone();
    let (owner_title, owner_duration, is_layer) = match &selected_layer_id {
        Some(lid) => match slide.layer(lid) {
            Some(l) => (format!("Layer: {}", l.name), l.duration_ms, true),
            None => ("Slide Base".to_owned(), slide.duration_ms, false),
        },
        None => (format!("Slide: {}", slide.title), slide.duration_ms, false),
    };

    let objects = std::sync::Arc::clone(&editor.ui.timeline.cached_objects);
    let slide_cues = std::sync::Arc::clone(&editor.ui.timeline.cached_slide_cues);
    let audio_srcs = std::sync::Arc::clone(&editor.ui.timeline.cached_audio_srcs);
    for src in audio_srcs.iter() {
        let _ = editor.ensure_audio_waveform(src);
    }

    render_timeline_header(
        editor,
        ui,
        &slide_id,
        &owner_title,
        owner_duration,
        is_layer,
        selected_layer_id.as_deref(),
        actions,
    );

    bleed_separator(ui, editor.ui.dock.enabled && editor.ui.dock.compact);

    // Docked, the other bottom tabs are dock panels of their own.
    if editor.ui.bottom_tab != BottomTab::Timeline && !editor.ui.dock.enabled {
        show_bottom_tab(editor, ui, editor.ui.bottom_tab, actions);
        return;
    }

    let duration_ms = owner_duration.max(100);
    let total_area = ui.available_rect_before_wrap();
    if total_area.width() <= TRACK_HEADER_WIDTH + 50.0
        || total_area.height() <= TIME_RULER_HEIGHT + crate::timeline_bars::TIMELINE_HSCROLL_HEIGHT
        || !total_area.is_finite()
    {
        return;
    }

    let scroll_gutter = timeline_scrollbar_gutter(ui);
    let track_rect = Rect::from_min_max(
        pos2(total_area.min.x + TRACK_HEADER_WIDTH, total_area.min.y),
        pos2(
            (total_area.max.x - scroll_gutter).max(total_area.min.x + TRACK_HEADER_WIDTH + 1.0),
            total_area.max.y,
        ),
    );
    let visible_track = track_rect;
    zoom_and_scroll_track(editor, ui, total_area, visible_track, duration_ms);
    // The horizontal scrollbar runs under the track, below the rows.
    let hscroll_top = total_area.max.y - crate::timeline_bars::TIMELINE_HSCROLL_HEIGHT;
    let hscroll_rect = Rect::from_min_max(
        pos2(visible_track.min.x, hscroll_top),
        pos2(visible_track.max.x, total_area.max.y),
    );
    crate::timeline_bars::horizontal_scrollbar(editor, ui, hscroll_rect);
    let zoom = editor.ui.timeline.zoom;
    let scroll_x = editor.ui.timeline.scroll_x;
    let track_width = visible_track.width() * zoom;
    // Everything below maps time onto this full-length track; only part of it shows.
    let track_rect = Rect::from_min_size(
        pos2(visible_track.min.x - scroll_x, visible_track.min.y),
        vec2(track_width, visible_track.height()),
    );
    let ruler_rect = Rect::from_min_size(
        visible_track.min,
        vec2(visible_track.width(), TIME_RULER_HEIGHT),
    );
    // Row backgrounds bleed into the panel's horizontal inner margin; text and bars stay inside.
    let painter = ui.painter_at(total_area.expand2(vec2(coursecraft_render::PANEL_MARGIN, 0.0)));

    editor.ui.timeline.ruler_label_rects.clear();
    render_time_ruler(
        &painter,
        track_rect,
        ruler_rect,
        duration_ms,
        track_width,
        total_area,
        &mut editor.ui.timeline.ruler_label_rects,
    );

    editor.ui.timeline.playhead_ms = editor.ui.timeline.playhead_ms.min(duration_ms);
    let accent = coursecraft_render::palette(ui.ctx()).accent;

    let mut all_cue_ms: Vec<u32> = objects
        .iter()
        .flat_map(|object| &object.video_cues)
        .map(|cue| cue.at_ms_u64().min(u64::from(u32::MAX)) as u32)
        .collect();
    for cue in slide_cues.iter() {
        all_cue_ms.push(cue.at_ms);
    }
    let word_snap_ms =
        crate::timeline_transcript::collect_word_snap_ms(editor, &objects, duration_ms);
    editor.ui.timeline.word_snap_ms.clone_from(&word_snap_ms);

    // Slide/layer cue markers on the ruler.
    let pointer_pos = ui
        .input(|i| i.pointer.interact_pos())
        .filter(|pos| crate::widgets::pointer_reaches(ui, *pos));
    let cue_ctx = SlideCueRulerContext {
        slide_id: &slide_id,
        selected_layer_id: &selected_layer_id,
        slide_cues: &slide_cues,
        track_rect,
        ruler_rect,
        visible_track,
        duration_ms,
        track_width,
        pointer_pos,
        word_snap_ms: &word_snap_ms,
    };
    let playhead_response = ui.interact(
        ruler_rect,
        ui.scope_id().with("timeline_playhead"),
        Sense::click_and_drag(),
    );
    let on_slide_cue = render_slide_cue_markers(editor, ui, &painter, &cue_ctx, actions);
    // Comment marks sit on the ruler at their times; a click on one selects
    // the comment in the panel (applied after the rows are drawn) instead
    // of scrubbing the playhead.
    let comment_layer_id = if is_layer {
        selected_layer_id.as_deref()
    } else {
        None
    };
    let (on_comment_mark, pending_comment) = render_comment_marks(
        editor,
        ui,
        &painter,
        &slide_id,
        comment_layer_id,
        track_rect,
        ruler_rect,
        visible_track,
        duration_ms,
        track_width,
    );
    // The ruler scrubs the playhead left and right.
    if !on_slide_cue
        && !on_comment_mark
        && editor.ui.timeline.slide_cue_drag.is_none()
        && (playhead_response.hovered() || playhead_response.dragged())
    {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if !on_slide_cue
        && !on_comment_mark
        && editor.ui.timeline.slide_cue_drag.is_none()
        && (playhead_response.clicked() || playhead_response.dragged())
        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
    {
        // Dragging within PLAYHEAD_SNAP_PX of a cue marker snaps to it;
        // Shift disables snapping. Clicking or dragging while playing
        // seeks and keeps playing.
        let shift = ui.input(|i| i.modifiers.shift);
        let snapped = snapped_playhead_ms(
            pos.x,
            track_rect.min.x,
            track_width,
            duration_ms,
            &all_cue_ms,
            shift,
        );
        editor.ui.timeline.playhead_ms = snapped;
        let now_mono = editor.timeline_mono_ms;
        editor
            .timeline_playback
            .seek_to(snapped, duration_ms, now_mono);
        ui.ctx().request_repaint();
    }
    let playhead_x = track_rect.min.x
        + (editor.ui.timeline.playhead_ms as f32 / duration_ms as f32) * track_width;
    // Without objects the line stops at the ruler and goes on below the hint's row, so it
    // never crosses the words; with no rows at all there is nothing to run over.
    let rows_line_top = if !objects.is_empty() {
        ruler_rect.max.y
    } else if base_section_row_count(editor) > 0 {
        ruler_rect.max.y + OBJECT_ROW_HEIGHT
    } else {
        hscroll_top
    };
    let ruler_line_bottom = if objects.is_empty() {
        ruler_rect.max.y
    } else {
        hscroll_top
    };
    painter.line_segment(
        [
            pos2(playhead_x, ruler_rect.min.y),
            pos2(playhead_x, ruler_line_bottom),
        ],
        Stroke::new(1.5, accent),
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(playhead_x - 5.0, ruler_rect.min.y),
            pos2(playhead_x + 5.0, ruler_rect.min.y),
            pos2(playhead_x, ruler_rect.min.y + 6.0),
        ],
        accent,
        Stroke::NONE,
    ));

    let drag_ctx = ActiveDragContext {
        duration_ms,
        track_x: track_rect.min.x,
        track_width,
        cue_ms: &all_cue_ms,
        word_snap_ms: &word_snap_ms,
        slide_id: &slide_id,
    };
    editor.ui.timeline.media_drag_just_finished = false;
    handle_active_drag(editor, ui, &drag_ctx, actions);
    cuts::handle_range_drag(editor, ui, &drag_ctx);
    cuts::handle_edge_drag(editor, ui);
    cuts::handle_trim_drag(editor, ui);
    bullets::handle_drag(editor, ui, &objects, &drag_ctx, actions);
    crate::timeline_bars::handle_anim_drag(
        editor,
        ui,
        duration_ms,
        track_width,
        &slide_id,
        actions,
    );

    show_cue_rename_window(editor, ui, actions);
    show_slide_cue_rename_window(editor, ui, actions);

    let row_area = Rect::from_min_max(
        pos2(total_area.min.x, ruler_rect.max.y),
        pos2(total_area.max.x, hscroll_top),
    );
    if row_area.height() > 0.0 {
        // The ruler is only painted, so step past it or the top row hides beneath it.
        ui.allocate_space(vec2(row_area.width(), row_area.min.y - total_area.min.y));
        ui.scope(|ui| {
            configure_timeline_scroll_style(&mut ui.spacing_mut().scroll);
            egui::ScrollArea::vertical()
                .id_salt("timeline_object_rows_scroll")
                .max_height(row_area.height())
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let origin = ui.available_rect_before_wrap();
                    let rows = timeline_rows(
                        &objects,
                        &editor.ui.timeline.collapsed_groups,
                        &editor.ui.timeline.expanded_bullets,
                    );
                    let row_painter = ui
                        .painter_at(row_area.expand2(vec2(coursecraft_render::PANEL_MARGIN, 0.0)));
                    render_object_rows(
                        editor,
                        ui,
                        &row_painter,
                        &objects,
                        &rows,
                        origin.min.y,
                        row_area,
                        track_rect,
                        visible_track,
                        duration_ms,
                        track_width,
                        actions,
                    );
                    let layer_rows = rows.len();
                    let base_rows = base_section_row_count(editor);
                    let row_count = if layer_rows == 0 && base_rows > 0 {
                        1 + base_rows
                    } else {
                        layer_rows + base_rows
                    };
                    let content_height =
                        (row_count as f32 * OBJECT_ROW_HEIGHT).max(row_area.height());
                    let empty = Rect::from_min_max(
                        pos2(
                            total_area.min.x,
                            origin.min.y + row_count as f32 * OBJECT_ROW_HEIGHT,
                        ),
                        pos2(total_area.max.x, origin.min.y + content_height),
                    );
                    editor.ui.timeline.empty_track_rect = Some(empty);
                    if empty.height() > 1.0 {
                        let empty_resp = ui.interact(
                            empty,
                            ui.scope_id().with("timeline_empty_track"),
                            Sense::click(),
                        );
                        if empty_resp.clicked() || empty_resp.secondary_clicked() {
                            editor.ui.timeline.clear_bullet_focus(ui.ctx());
                        }
                        empty_resp
                            .context_menu(|ui| crate::timeline_menu::show_track_menu(editor, ui));
                    }
                    ui.allocate_space(vec2(ui.available_width(), content_height));
                });
        });
        // The playhead runs on down over every row, above the bars, so the current time
        // reads on each layer.
        if visible_track.x_range().contains(playhead_x) && rows_line_top < row_area.max.y {
            painter.line_segment(
                [
                    pos2(playhead_x, rows_line_top),
                    pos2(playhead_x, row_area.max.y),
                ],
                Stroke::new(1.0, accent),
            );
        }
        if let Some(snap_ms) = editor.ui.timeline.active_snap_ms {
            let snap_x = track_rect.min.x
                + (snap_ms.min(duration_ms) as f32 / duration_ms as f32) * track_width;
            if visible_track.x_range().contains(snap_x) {
                painter.add(egui::Shape::dashed_line(
                    &[pos2(snap_x, ruler_rect.min.y), pos2(snap_x, row_area.max.y)],
                    Stroke::new(1.5, accent),
                    4.0,
                    3.0,
                ));
                #[cfg(test)]
                {
                    editor.ui.timeline.snap_guide_x = Some(snap_x);
                }
            }
        }
    }
    if let Some(comment_id) = &pending_comment
        && let Some(comment) = editor.session.course.comment(comment_id).cloned()
    {
        editor.select_comment(&comment);
    }
}

/// Constant width of the timeline vertical scrollbar, in screen points.
const TIMELINE_SCROLLBAR_WIDTH: f32 = 8.0;

/// Use a solid, constant-width scrollbar that reserves space and never grows on hover.
fn configure_timeline_scroll_style(scroll: &mut egui::style::ScrollStyle) {
    scroll.floating = false;
    scroll.bar_width = TIMELINE_SCROLLBAR_WIDTH;
    scroll.floating_width = TIMELINE_SCROLLBAR_WIDTH;
    scroll.floating_allocated_width = TIMELINE_SCROLLBAR_WIDTH;
}

/// Horizontal space reserved on the right of the timeline track so the vertical
/// scrollbar and the 3 px overhang of an object's end handle never overlap.
fn timeline_scrollbar_gutter(ui: &Ui) -> f32 {
    let scroll = &ui.spacing().scroll;
    TIMELINE_SCROLLBAR_WIDTH + scroll.bar_inner_margin + scroll.bar_outer_margin + 3.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_end_near_timeline_end_does_not_panic() {
        let course = coursecraft_engine::Session::blank("Timeline").course;
        let mut editor = Editor::new(course);
        editor.ui.timeline.active_drag = Some(TimelineDrag {
            op: TimelineDragOp::ResizeEnd,
            object_id: "obj1".to_owned(),
            orig_start_ms: 4950,
            orig_end_ms: None,
            orig_duration_ms: 5000,
            start_pointer_x: 100.0,
            start_pointer_y: 10.0,
            current_start_ms: 4950,
            current_end_ms: None,
            companions: Vec::new(),
        });
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input
            .events
            .push(egui::Event::PointerMoved(pos2(100.0, 10.0)));
        input.events.push(egui::Event::PointerButton {
            pos: pos2(100.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        let out = ctx.run_ui(input, |ui| {
            let drag_ctx = ActiveDragContext {
                duration_ms: 5000,
                track_x: 0.0,
                track_width: 500.0,
                cue_ms: &[],
                word_snap_ms: &[],
                slide_id: "slide1",
            };
            let mut actions = Vec::new();
            handle_active_drag(&mut editor, ui, &drag_ctx, &mut actions);
        });
        out.drop_without_applying_deltas();
        assert!(editor.ui.timeline.active_drag.is_some());
    }

    #[test]
    fn visible_ruler_ticks_with_u32_max_duration_returns_quickly() {
        let ticks = visible_ruler_ticks(u32::MAX, 0.0, 800.0, 0.0, 800.0);
        assert!(!ticks.is_empty());
        assert!(ticks.len() <= 500, "too many ticks: {}", ticks.len());
    }

    #[test]
    fn audio_waveform_window_keeps_real_time_scale_for_shorter_trimmed_and_longer_bars() {
        assert_eq!(
            audio_waveform_window(10_000, 5_000, None),
            Some((0.0, 0.5, 1.0))
        );

        let trim_start = Some(coursecraft_course::Trim {
            start_ms: 2_000,
            end_ms: None,
        });
        assert_eq!(
            audio_waveform_window(10_000, 5_000, trim_start),
            Some((0.2, 0.7, 1.0))
        );

        let (ps, pe, fill) = audio_waveform_window(10_000, 15_000, None).expect("window");
        assert_eq!((ps, pe), (0.0, 1.0));
        assert!((fill - (10.0_f32 / 15.0_f32)).abs() < 1e-5);

        let trim_both = Some(coursecraft_course::Trim {
            start_ms: 2_000,
            end_ms: Some(6_000),
        });
        assert_eq!(
            audio_waveform_window(10_000, 8_000, trim_both),
            Some((0.2, 0.6, 0.5))
        );

        assert_eq!(audio_waveform_window(10_000, 0, None), None);
        assert_eq!(
            audio_waveform_window(
                10_000,
                5_000,
                Some(coursecraft_course::Trim {
                    start_ms: 10_000,
                    end_ms: None,
                })
            ),
            None
        );
    }
}
