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
    ClipMap, MAX_MEDIA_SPLITS, MAX_TRIM_MS, MIN_MEDIA_CUT_MS, MediaCut, Timing, Trim,
};
use egui::{CornerRadius, CursorIcon, FontId, Key, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde_json::{Value as Json, json};

/// How far inside a bar a mark may sit and still be offered: inside this
/// margin the bar's own resize handles (and the move area on short bars)
/// keep the pointer.
const MARK_EDGE_MARGIN_PX: f32 = 8.0;
/// Width of a join's and an edge handle's hit rect.
const MARK_HIT_WIDTH_PX: f32 = 12.0;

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
    /// Current edge position, in file time.
    pub current_file_ms: u64,
    /// Track geometry at the press, kept so the drag reads the same
    /// pointer positions even if the panel is laid out again mid-drag.
    pub track_x: f32,
    pub track_width: f32,
    pub duration_ms: u32,
    pub timing_start_ms: u32,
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

/// File time at a slide-time position on `info`'s bar.
fn file_ms_at_slide_ms(info: &MediaClipInfo, slide_ms: u32) -> Option<u64> {
    let clip_ms = slide_ms_to_clip_ms(info, slide_ms)?;
    file_ms_at_clip_ms(&info.clip_map(), clip_ms)
}

/// Slide time at a file-time position, or `None` when the position is
/// not kept (before the clip or inside a removed part).
fn slide_ms_at_file_ms(map: &ClipMap, timing_start_ms: u32, file_ms: u64) -> Option<u32> {
    let clip_ms = map.file_to_clip_ms(file_ms)?;
    let slide_ms = u64::from(timing_start_ms).saturating_add(clip_ms);
    Some(u32::try_from(slide_ms.min(u64::from(u32::MAX))).unwrap_or(u32::MAX))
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
/// a time owns Delete.
fn set_selection(editor: &mut Editor, selection: MediaPartSelection) {
    editor.ui.timeline.cue_selected = None;
    editor.ui.timeline.slide_cue_selected = None;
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
    let Some(clip_ms) = slide_ms_to_clip_ms(&info, playhead_ms) else {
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
    let mut params = info.base_params(&editor.selection.slide.clone());
    params["at_ms"] = json!(file_ms);
    editor.run("media.split", params).is_some()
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
    let Some(file_ms) = file_ms_at_slide_ms(&info, editor.ui.timeline.playhead_ms) else {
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
    if file_ms_at_slide_ms(&info, editor.ui.timeline.playhead_ms).is_none() {
        return Err(tl!("Move the playhead over the selected clip first").to_owned());
    }
    Ok(())
}

/// The clip facts of a video cue's object, for placing its marker in
/// clip time (see `slide_ms_at_file_ms`).
pub(crate) fn cue_slide_ms(info: &MediaClipInfo, cue_file_ms: u64) -> Option<u32> {
    slide_ms_at_file_ms(&info.clip_map(), info.timing.start_ms, cue_file_ms)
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
    let Some(part) = map
        .kept_parts()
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
                }
            }
        }
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    } else {
        editor.ui.timeline.media_range_drag = None;
    }
}

/// Begin an edge drag of the selected removed part at `pos` (the press
/// that found the handle). Returns true when a drag began.
pub(crate) fn begin_edge_drag(
    editor: &mut Editor,
    object_id: &str,
    edge: MediaEdge,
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
    let Some(info) = clip_info(editor, object_id) else {
        return false;
    };
    let Some(removed) = removed_part_at(&info, selection.start_file_ms) else {
        return false;
    };
    editor.ui.timeline.media_edge_drag = Some(MediaEdgeDrag {
        object_id: object_id.to_owned(),
        orig_removed: removed,
        edge,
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
/// previous removed part's end (or the effective start) and one
/// minimum cut from the other edge (or the next removed part's start,
/// or the effective end).
fn clamped_edge_file_ms(
    info: &MediaClipInfo,
    removed: MediaCut,
    edge: MediaEdge,
    wanted: u64,
) -> u64 {
    let map = info.clip_map();
    let lo = match edge {
        MediaEdge::Start => {
            let prev_end = map
                .removed_parts()
                .iter()
                .filter(|cut| cut.end_ms <= removed.start_ms)
                .map(|cut| cut.end_ms)
                .max();
            prev_end
                .unwrap_or_else(|| map.effective_start_ms())
                .saturating_add(MIN_MEDIA_CUT_MS)
                .min(removed.end_ms.saturating_sub(MIN_MEDIA_CUT_MS))
        }
        MediaEdge::End => removed
            .start_ms
            .saturating_add(MIN_MEDIA_CUT_MS)
            .max(map.effective_start_ms()),
    };
    let hi = match edge {
        MediaEdge::Start => removed.end_ms.saturating_sub(MIN_MEDIA_CUT_MS),
        MediaEdge::End => {
            let next_start = map
                .removed_parts()
                .iter()
                .filter(|cut| cut.start_ms >= removed.end_ms)
                .map(|cut| cut.start_ms)
                .min();
            let window_hi = next_start
                .or_else(|| map.effective_end_ms())
                .unwrap_or_else(|| wanted.max(removed.end_ms));
            window_hi
                .saturating_sub(MIN_MEDIA_CUT_MS)
                .max(removed.start_ms.saturating_add(MIN_MEDIA_CUT_MS))
        }
    };
    wanted.clamp(lo.min(hi), hi.max(lo))
}

/// Feed an edge drag: move only the marker, apply on release as one
/// undo step, and let Escape cancel without touching the course.
pub(crate) fn handle_edge_drag(editor: &mut Editor, ui: &Ui) {
    if editor.ui.timeline.media_edge_drag.is_none() {
        return;
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        editor.ui.timeline.media_edge_drag = None;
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
            let clip_ms = clip_ms_at_pointer_x(
                pos.x,
                drag.track_x,
                drag.track_width,
                drag.duration_ms,
                drag.timing_start_ms,
            );
            if let Some(wanted) = file_ms_at_clip_ms(&map, clip_ms) {
                let clamped = clamped_edge_file_ms(&info, drag.orig_removed, drag.edge, wanted);
                if let Some(live) = editor.ui.timeline.media_edge_drag.as_mut() {
                    live.current_file_ms = clamped;
                }
            }
        }
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        return;
    }
    // Released: apply the new edge as one undo step.
    editor.ui.timeline.media_edge_drag = None;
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

/// Apply a removed part's new range. When the stored cuts hold the
/// original part exactly, `media.set_cut` changes its edge in one
/// step; a merged part (hand-edited overlapping cuts) is restored and
/// re-cut in one batch, still one undo step and never dropped quietly:
/// a failure stops both halves and reports the error.
fn apply_edge_change(
    editor: &mut Editor,
    object_id: &str,
    orig_removed: MediaCut,
    new_removed: MediaCut,
) {
    let Some(info) = clip_info(editor, object_id) else {
        return;
    };
    let slide_id = editor.selection.slide.clone();
    let mut stored: Vec<MediaCut> = info
        .cuts
        .iter()
        .copied()
        .filter(|cut| cut.end_ms > cut.start_ms)
        .collect();
    stored.sort();
    let exact = stored
        .iter()
        .position(|cut| cut.start_ms == orig_removed.start_ms && cut.end_ms == orig_removed.end_ms);
    let applied = match exact {
        Some(index) => {
            let mut params = info.base_params(&slide_id);
            params["index"] = json!(index);
            params["start_ms"] = json!(new_removed.start_ms);
            params["end_ms"] = json!(new_removed.end_ms);
            editor.run("media.set_cut", params).is_some()
        }
        None => {
            let mut restore = info.base_params(&slide_id);
            restore["start_ms"] = json!(orig_removed.start_ms);
            restore["end_ms"] = json!(orig_removed.end_ms);
            let mut cut = info.base_params(&slide_id);
            cut["start_ms"] = json!(new_removed.start_ms);
            cut["end_ms"] = json!(new_removed.end_ms);
            editor
                .run_batch(&[
                    ("media.restore".to_owned(), restore),
                    ("media.cut".to_owned(), cut),
                ])
                .is_some()
        }
    };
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
}

/// Everything needed to draw and hit-test a clip's marks on its bar.
#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_marks(
    editor: &mut Editor,
    ui: &mut Ui,
    painter: &egui::Painter,
    object: &CachedTimelineObject,
    bar_rect: Rect,
    duration_ms: u32,
    track_width: f32,
    track_rect: Rect,
) {
    let oid = &object.id;
    let Some(info) = clip_info(editor, oid) else {
        return;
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
    if bar_rect.width() < MARK_EDGE_MARGIN_PX * 3.0 || duration_ms == 0 || track_width <= 0.0 {
        return;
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
        return;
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

    // A thin line at each split point.
    for split in &info.splits {
        if let Some(clip_ms) = map.file_to_clip_ms(*split) {
            let x = x_at_clip_ms(clip_ms);
            if (interior.min.x..=interior.max.x).contains(&x) {
                painter.line_segment(
                    [pos2(x, bar_rect.min.y + 2.0), pos2(x, bar_rect.max.y - 2.0)],
                    Stroke::new(1.0, p.text_secondary),
                );
            }
        }
    }

    // A thin line and a small mark at each join, clickable to select
    // the removed part.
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
            let line_color = if is_selected {
                p.accent
            } else {
                p.text_secondary
            };
            painter.line_segment(
                [pos2(x, bar_rect.min.y + 1.0), pos2(x, bar_rect.max.y - 1.0)],
                Stroke::new(if is_selected { 2.0 } else { 1.0 }, line_color),
            );
            // The small mark: a short tick across the top of the line.
            let tick = Rect::from_min_max(
                pos2(x - 3.0, bar_rect.min.y + 1.0),
                pos2(x + 3.0, bar_rect.min.y + 4.0),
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
                .insert((oid.clone(), removed.start_ms), hit);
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
                        .with(oid.as_str())
                        .with(removed.start_ms),
                    Sense::click(),
                )
                .on_hover_text(hover);
            if response.clicked() {
                select_removed_part(editor, oid, removed);
            }
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
        }
        // Handles for either edge of the selected removed part: one
        // just left of the join (its start), one just right (its end).
        // While that edge is being dragged, only the marker below shows.
        if is_selected && edge_drag.is_none() {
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
                    .insert((oid.clone(), removed.start_ms, edge), rect);
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(center_x - 1.5, bar_rect.min.y + 3.0),
                        pos2(center_x + 1.5, bar_rect.max.y - 3.0),
                    ),
                    CornerRadius::same(1),
                    p.accent,
                );
                let response = ui
                    .interact(
                        rect,
                        ui.scope_id()
                            .with("media_edge")
                            .with(oid.as_str())
                            .with(removed.start_ms)
                            .with(match edge {
                                MediaEdge::Start => "start",
                                MediaEdge::End => "end",
                            }),
                        Sense::hover(),
                    )
                    .on_hover_text(label);
                if response.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                }
            }
        }
    }

    // While an edge is dragged: only its marker and its time.
    if let Some(drag) = &edge_drag {
        let clip_ms = map
            .file_to_clip_snapped_ms(drag.current_file_ms)
            .unwrap_or(0);
        let x = x_at_clip_ms(clip_ms).clamp(bar_rect.min.x, bar_rect.max.x);
        painter.line_segment(
            [pos2(x, bar_rect.min.y - 3.0), pos2(x, bar_rect.max.y + 3.0)],
            Stroke::new(2.0, p.accent),
        );
        let shown_ms =
            u32::try_from(drag.current_file_ms.min(u64::from(u32::MAX))).unwrap_or(u32::MAX);
        painter.text(
            pos2(x, bar_rect.min.y - 3.0),
            egui::Align2::CENTER_BOTTOM,
            format_timeline_ms(shown_ms),
            FontId::proportional(11.0),
            p.text,
        );
    }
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
        MediaSelectionKind::KeptPart | MediaSelectionKind::Range => {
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
    if editor.ui.timeline.media_selection.is_some() && !selection_still_valid(editor) {
        editor.ui.timeline.media_selection = None;
        editor.ui.timeline.media_mark_start = None;
        editor.ui.timeline.media_mark_end = None;
    }
}
