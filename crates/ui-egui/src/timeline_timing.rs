//! Timeline timing tools: the value math behind the Timing dialog and the timeline menus,
//! and the dialog itself.
//!
//! The math is pure functions over [`Timing`] values, so it tests without a window. Every
//! edit reaches the course through `object.update` (and `slide.update` or `layer.update` when
//! the slide or layer is made longer), sent as one batch: one undo step.

use crate::Editor;
use crate::dialog::Dialog;
use coursecraft_course::{ClipMap, MAX_TIMELINE_DURATION_MS, ObjectKind, Timing};
use coursecraft_playback::MediaKind;
use serde_json::{Value as Json, json};

/// Shortest bar the timeline makes, in milliseconds (the end must come after the start).
pub const MIN_BAR_MS: u32 = 100;

/// How long an object stays on the timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndMode {
    /// From the start of the slide to its end.
    Always,
    /// From its start to the end of the slide.
    UntilEnd,
    /// From its start for its own length.
    Custom,
}

impl EndMode {
    /// The mode `timing` is in.
    #[must_use]
    pub fn of(timing: &Timing) -> Self {
        if timing.is_whole() {
            Self::Always
        } else if timing.end_ms.is_none() {
            Self::UntilEnd
        } else {
            Self::Custom
        }
    }
}

/// What the Timing dialog asks for. `None` leaves each object's own value alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TimingEdit {
    pub start_ms: Option<u32>,
    pub duration_ms: Option<u32>,
    pub mode: Option<EndMode>,
}

/// The timings a plan changes, and the new length of the slide or layer when it must grow.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TimingPlan {
    /// `(object id, new timing)`, only for objects whose timing changes.
    pub changes: Vec<(String, Timing)>,
    /// The new slide or layer duration when it grows to hold the result.
    pub owner_ms: Option<u32>,
}

fn cap(ms: u32) -> u32 {
    ms.min(MAX_TIMELINE_DURATION_MS)
}

/// A timing whose end is after its start, inside `0..=limit` (`limit` is the slide or layer
/// duration, or the 24 hour cap when the slide may grow).
fn settle(start: u32, end: Option<u32>, limit: u32) -> Timing {
    let limit = limit.max(MIN_BAR_MS);
    let start = start.min(limit - MIN_BAR_MS);
    let end = end.map(|end| end.min(limit).max(start + MIN_BAR_MS));
    Timing {
        start_ms: start,
        end_ms: end,
    }
}

/// The length the slide or layer needs to hold `timings`.
fn needed_ms(timings: &[Timing]) -> u32 {
    timings
        .iter()
        .map(|t| {
            t.end_ms
                .unwrap_or_else(|| t.start_ms.saturating_add(MIN_BAR_MS))
        })
        .max()
        .unwrap_or(0)
}

fn finish(items: &[(String, Timing)], new: Vec<Timing>, owner_ms: u32, extend: bool) -> TimingPlan {
    let owner_new = if extend {
        cap(needed_ms(&new)).max(owner_ms)
    } else {
        owner_ms
    };
    let changes = items
        .iter()
        .zip(new)
        .filter(|((_, old), new)| old != new)
        .map(|((id, _), new)| (id.clone(), new))
        .collect();
    TimingPlan {
        changes,
        owner_ms: (owner_new > owner_ms).then_some(owner_new),
    }
}

/// Apply `edit` to `items`. Starts and ends are clamped to `owner_ms` (the slide or layer
/// duration), or, with `extend`, the slide or layer grows to hold them (up to 24 hours).
#[must_use]
pub fn plan_timing(
    items: &[(String, Timing)],
    owner_ms: u32,
    edit: TimingEdit,
    extend: bool,
) -> TimingPlan {
    let owner_ms = owner_ms.max(MIN_BAR_MS);
    let limit = if extend {
        MAX_TIMELINE_DURATION_MS
    } else {
        owner_ms
    };
    // A typed length means a bar with its own end.
    let mode = edit.mode.or(edit.duration_ms.map(|_| EndMode::Custom));
    let new = items
        .iter()
        .map(|(_, old)| {
            let mode = mode.unwrap_or_else(|| EndMode::of(old));
            let start = if mode == EndMode::Always {
                0
            } else {
                cap(edit.start_ms.unwrap_or(old.start_ms))
            };
            let end = match mode {
                EndMode::Always | EndMode::UntilEnd => None,
                EndMode::Custom => {
                    let length = edit
                        .duration_ms
                        .or_else(|| old.end_ms.map(|end| end.saturating_sub(old.start_ms)))
                        .unwrap_or_else(|| owner_ms.saturating_sub(start))
                        .max(MIN_BAR_MS);
                    Some(cap(start.saturating_add(length)))
                }
            };
            settle(start, end, limit)
        })
        .collect();
    finish(items, new, owner_ms, extend)
}

/// Move every item so it starts at `to_ms`, keeping its length. An end past the slide or layer
/// is cut at it, or, with `extend`, the slide or layer grows.
#[must_use]
pub fn plan_align(
    items: &[(String, Timing)],
    owner_ms: u32,
    to_ms: u32,
    extend: bool,
) -> TimingPlan {
    let owner_ms = owner_ms.max(MIN_BAR_MS);
    let limit = if extend {
        MAX_TIMELINE_DURATION_MS
    } else {
        owner_ms
    };
    let to = cap(to_ms);
    let new = items
        .iter()
        .map(|(_, old)| {
            let end = old.end_ms.map(|end| {
                let length = end.saturating_sub(old.start_ms).max(MIN_BAR_MS);
                cap(to.saturating_add(length))
            });
            settle(to, end, limit)
        })
        .collect();
    finish(items, new, owner_ms, extend)
}

/// End every item at `end_ms`, keeping its start. `None` when there is nothing to end or
/// the end would leave an item shorter than [`MIN_BAR_MS`]. With `extend`, the slide or
/// layer grows to hold the end.
#[must_use]
pub fn plan_end_at(
    items: &[(String, Timing)],
    owner_ms: u32,
    end_ms: u32,
    extend: bool,
) -> Option<TimingPlan> {
    if items.is_empty() {
        return None;
    }
    let end = cap(end_ms);
    if items
        .iter()
        .any(|(_, timing)| timing.start_ms.saturating_add(MIN_BAR_MS) > end)
    {
        return None;
    }
    let owner_ms = owner_ms.max(MIN_BAR_MS);
    let limit = if extend {
        MAX_TIMELINE_DURATION_MS
    } else {
        owner_ms
    };
    let new = items
        .iter()
        .map(|(_, old)| settle(old.start_ms, Some(end), limit))
        .collect();
    Some(finish(items, new, owner_ms, extend))
}

/// One object's contribution to Fit to Longest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FitItem {
    pub timing: Timing,
    /// Length of the media played from `timing.start_ms`, after any trim (audio and video).
    pub media_len_ms: Option<u32>,
}

/// The duration Fit to Longest gives the slide or layer: the end of its longest-running object
/// (an object with no end counts only through its media), and never before the last cue point.
/// `None` when nothing on the timeline has an end.
#[must_use]
pub fn fit_duration_ms(items: &[FitItem], last_cue_ms: u32) -> Option<u32> {
    let longest = items
        .iter()
        .filter_map(|item| match item.timing.end_ms {
            Some(end) => Some(end),
            None => item
                .media_len_ms
                .map(|len| item.timing.start_ms.saturating_add(len)),
        })
        .max()?;
    Some(cap(longest.max(last_cue_ms)).max(MIN_BAR_MS))
}

/// Seconds as a field shows them: up to three decimals, no trailing zeros.
#[must_use]
pub fn format_seconds_field(ms: u32) -> String {
    let text = format!("{:.3}", f64::from(ms) / 1000.0);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A seconds field that holds something other than a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotANumber;

/// Read a seconds field: empty is `Ok(None)` (leave as is), a number is milliseconds (negative
/// counts as 0, anything over 24 hours is cut to it), anything else is `Err`.
pub fn parse_seconds_field(text: &str) -> Result<Option<u32>, NotANumber> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Ok(None);
    }
    let seconds: f64 = text.parse().map_err(|_| NotANumber)?;
    if !seconds.is_finite() {
        return Err(NotANumber);
    }
    let ms = (seconds * 1000.0)
        .round()
        .clamp(0.0, f64::from(MAX_TIMELINE_DURATION_MS));
    Ok(Some(ms as u32))
}

/// What the dialog's fields show for `timings`: a value shared by all, else `None` (empty).
#[must_use]
pub fn common_fields(timings: &[Timing]) -> (Option<u32>, Option<u32>, Option<EndMode>) {
    let same = |values: Vec<Option<u32>>| -> Option<u32> {
        let first = values.first().copied().flatten()?;
        values.iter().all(|v| *v == Some(first)).then_some(first)
    };
    let start = same(timings.iter().map(|t| Some(t.start_ms)).collect());
    let duration = same(
        timings
            .iter()
            .map(|t| t.end_ms.map(|end| end.saturating_sub(t.start_ms)))
            .collect(),
    );
    let mode = timings
        .first()
        .map(EndMode::of)
        .filter(|first| timings.iter().all(|t| EndMode::of(t) == *first));
    (start, duration, mode)
}

/// The batch that carries out `plan` on slide `slide`, layer `layer`.
#[must_use]
pub fn plan_steps(slide: &str, layer: Option<&str>, plan: &TimingPlan) -> Vec<(String, Json)> {
    let mut steps: Vec<(String, Json)> = Vec::new();
    // The owner grows first, so no timing is ever past its end.
    if let Some(ms) = plan.owner_ms {
        steps.push(match layer {
            Some(layer) => (
                "layer.update".to_owned(),
                json!({ "slide": slide, "layer": layer, "duration_ms": ms }),
            ),
            None => (
                "slide.update".to_owned(),
                json!({ "slide": slide, "duration_ms": ms }),
            ),
        });
    }
    for (id, timing) in &plan.changes {
        steps.push((
            "object.update".to_owned(),
            json!({ "slide": slide, "object": id, "timing": timing }),
        ));
    }
    steps
}

/// A timeline owner: slide id, layer id, its duration, and the chosen objects with their timing.
type OwnerItems = (String, Option<String>, u32, Vec<(String, Timing)>);

/// The timeline's current owner: its slide, layer and duration, with the timing of each of
/// `ids` that is on it. Objects not on this timeline are left out.
fn owner_items(editor: &Editor, ids: &[String]) -> Option<OwnerItems> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let layer = editor.selection.layer.clone();
    let (duration, objects) = match layer.as_deref().and_then(|id| slide.layer(id)) {
        Some(l) => (l.duration_ms, &l.objects),
        None => (slide.duration_ms, &slide.objects),
    };
    let layer = layer.filter(|id| slide.layer(id).is_some());
    let items = ids
        .iter()
        .filter_map(|id| {
            objects
                .iter()
                .find(|o| &o.id == id)
                .map(|o| (o.id.clone(), o.timing))
        })
        .collect();
    Some((slide.id.clone(), layer, duration, items))
}

/// The selected objects on this timeline, with their timing.
fn selected_items(editor: &Editor) -> Option<OwnerItems> {
    owner_items(editor, &editor.selection.ids())
}

/// Run `plan` as one undo step. Returns whether anything changed.
fn run_plan(editor: &mut Editor, slide: &str, layer: Option<&str>, plan: &TimingPlan) -> bool {
    let steps = plan_steps(slide, layer, plan);
    if steps.is_empty() {
        return false;
    }
    editor.run_batch(&steps).is_some()
}

/// Whether anything is selected on this timeline.
#[must_use]
pub fn has_timeline_selection(editor: &Editor) -> bool {
    selected_items(editor).is_some_and(|(_, _, _, items)| !items.is_empty())
}

/// The selected objects on this timeline, as `(object id, timing)`.
#[must_use]
pub(crate) fn selected_timings(editor: &Editor) -> Vec<(String, Timing)> {
    selected_items(editor).map_or_else(Vec::new, |(_, _, _, items)| items)
}

/// Set the selected objects' mode (Show Until End, Show Always, Reset Timing).
pub fn set_mode(editor: &mut Editor, mode: EndMode) {
    let Some((slide, layer, owner, items)) = selected_items(editor) else {
        return;
    };
    let edit = TimingEdit {
        mode: Some(mode),
        ..TimingEdit::default()
    };
    let plan = plan_timing(&items, owner, edit, false);
    run_plan(editor, &slide, layer.as_deref(), &plan);
}

/// Keep only the unlocked items: word-menu timing actions must never move a
/// locked object, even when called directly rather than through the menu.
fn unlocked_items(editor: &Editor, items: Vec<(String, Timing)>) -> Vec<(String, Timing)> {
    let slide = editor.session.course.slide(&editor.selection.slide);
    items
        .into_iter()
        .filter(|(id, _)| {
            slide
                .and_then(|slide| slide.object(id))
                .is_some_and(|(obj, _)| !obj.locked)
        })
        .collect()
}

/// Start the selected objects at `to_ms`, keeping their length.
pub fn align_selection(editor: &mut Editor, to_ms: u32) {
    let Some((slide, layer, owner, items)) = selected_items(editor) else {
        return;
    };
    let items = unlocked_items(editor, items);
    if items.is_empty() {
        return;
    }
    let plan = plan_align(&items, owner, to_ms, false);
    run_plan(editor, &slide, layer.as_deref(), &plan);
}

/// End the selected objects at `end_ms`, growing the slide or layer first when the end
/// passes its duration. One undo step; a no-op when the end is too early for any of them.
pub fn end_selection_at(editor: &mut Editor, end_ms: u32) {
    let Some((slide, layer, owner, items)) = selected_items(editor) else {
        return;
    };
    let items = unlocked_items(editor, items);
    if items.is_empty() {
        return;
    }
    let Some(plan) = plan_end_at(&items, owner, end_ms, true) else {
        return;
    };
    run_plan(editor, &slide, layer.as_deref(), &plan);
}

// ---------------------------------------------------------------------------
// The Timing dialog
// ---------------------------------------------------------------------------

/// The open Timing dialog: the objects it edits and its fields.
#[derive(Debug, Clone, PartialEq)]
pub struct TimingDialog {
    pub slide: String,
    pub layer: Option<String>,
    pub objects: Vec<String>,
    /// Start, in seconds; empty when the objects differ (they keep their own).
    pub start: String,
    /// Length, in seconds; empty when the objects differ.
    pub duration: String,
    /// `None` when the objects differ.
    pub mode: Option<EndMode>,
    /// Make the slide or layer longer when a bar would pass its end.
    pub extend: bool,
}

impl TimingDialog {
    /// The edit the fields ask for; `Err` when a field is not a number.
    pub fn edit(&self) -> Result<TimingEdit, NotANumber> {
        Ok(TimingEdit {
            start_ms: parse_seconds_field(&self.start)?,
            duration_ms: parse_seconds_field(&self.duration)?,
            mode: self.mode,
        })
    }
}

/// Open the Timing dialog for the selected objects on this timeline.
pub fn open_timing_dialog(editor: &mut Editor) {
    let Some((slide, layer, _, items)) = selected_items(editor) else {
        return;
    };
    if items.is_empty() {
        return;
    }
    let timings: Vec<Timing> = items.iter().map(|(_, t)| *t).collect();
    let (start, duration, mode) = common_fields(&timings);
    editor.ui.timeline.timing_dialog = Some(TimingDialog {
        slide,
        layer,
        objects: items.into_iter().map(|(id, _)| id).collect(),
        start: start.map(format_seconds_field).unwrap_or_default(),
        duration: duration.map(format_seconds_field).unwrap_or_default(),
        mode,
        extend: false,
    });
}

/// Apply the open dialog to the course as one undo step and close it. A field that is not a
/// number keeps the dialog open.
pub fn apply_timing_dialog(editor: &mut Editor) -> bool {
    let Some(dialog) = editor.ui.timeline.timing_dialog.clone() else {
        return false;
    };
    let Ok(edit) = dialog.edit() else {
        return false;
    };
    let Some(slide) = editor.session.course.slide(&dialog.slide) else {
        editor.ui.timeline.timing_dialog = None;
        return false;
    };
    let (owner, objects) = match dialog.layer.as_deref().and_then(|id| slide.layer(id)) {
        Some(l) => (l.duration_ms, &l.objects),
        None => (slide.duration_ms, &slide.objects),
    };
    let items: Vec<(String, Timing)> = dialog
        .objects
        .iter()
        .filter_map(|id| {
            objects
                .iter()
                .find(|o| &o.id == id)
                .map(|o| (o.id.clone(), o.timing))
        })
        .collect();
    let plan = plan_timing(&items, owner, edit, dialog.extend);
    editor.ui.timeline.timing_dialog = None;
    run_plan(editor, &dialog.slide, dialog.layer.as_deref(), &plan);
    true
}

/// Draw the Timing dialog while it is open.
pub fn show_timing_dialog(editor: &mut Editor, ctx: &egui::Context) {
    let Some(mut dialog) = editor.ui.timeline.timing_dialog.clone() else {
        return;
    };
    if editor.session.course.slide(&dialog.slide).is_none() {
        editor.ui.timeline.timing_dialog = None;
        return;
    }
    let mut open = true;
    let mut apply = false;
    let mut cancel = false;
    let valid = dialog.edit().is_ok();
    let mode = dialog.mode;
    let mut new_mode = mode;
    let mut start_changed = false;
    Dialog::new(tl!("Timing"), egui::Id::unique(("coursecraft_dialog", "Timing")))
        .width(340.0)
        .open(&mut open)
        .show_with_footer(ctx, |frame| {
            frame.body(|ui| {
                ui.label(if dialog.objects.len() == 1 {
                    tl!("Applies to the selected object.").to_owned()
                } else {
                    craft_i18n::fmt(
                        tl!("Applies to {count} selected objects. A field left empty keeps each object's own value."),
                        &[("count", &dialog.objects.len().to_string())],
                    )
                });
                ui.add_space(6.0);
                let always = mode == Some(EndMode::Always);
                let start_lbl = tl!("Start (seconds)");
                let dur_lbl = tl!("Duration (seconds)");
                let form = crate::dialog::Form::new(ui, &[start_lbl, dur_lbl]);
                form.row(ui, start_lbl, |ui, _| {
                    let start = crate::widgets::text_field_enabled(
                        ui,
                        !always,
                        egui::TextEdit::singleline(&mut dialog.start)
                            .align(egui::Align2::LEFT_CENTER)
                            .desired_width(90.0),
                        tl!("Always shows the object for the whole slide"),
                    );
                    start_changed |= start.changed();
                });
                form.row(ui, dur_lbl, |ui, _| {
                    let can_edit_length = mode != Some(EndMode::UntilEnd) && !always;
                    let length = crate::widgets::text_field_enabled(
                        ui,
                        can_edit_length,
                        egui::TextEdit::singleline(&mut dialog.duration)
                            .align(egui::Align2::LEFT_CENTER)
                            .desired_width(90.0),
                        tl!(
                            "The object stays until the end of the slide, so it has no set duration"
                        ),
                    );
                    if length.changed() {
                        // A typed length means the bar has its own end.
                        new_mode = Some(EndMode::Custom);
                    }
                });
                ui.add_space(6.0);
                ui.label(tl!("Show"));
                for (choice, label) in [
                    (EndMode::UntilEnd, tl!("Until end of slide")),
                    (EndMode::Always, tl!("Always")),
                    (EndMode::Custom, tl!("Custom")),
                ] {
                    if crate::widgets::radio(ui, new_mode == Some(choice), label).clicked() {
                        new_mode = Some(choice);
                    }
                }
                ui.add_space(6.0);
                crate::widgets::checkbox(ui,
                    &mut dialog.extend,
                    tl!("Make the slide longer if a bar passes its end"),
                );
                if !valid {
                    ui.colored_label(
                        coursecraft_render::palette(ui.ctx()).danger,
                        tl!("Start and duration must be numbers."),
                    );
                }
            });
            frame.footer(|ui| {
                ui.horizontal(|ui| {
                    if ui.button(tl!("Cancel")).clicked() {
                        cancel = true;
                    }
                    let ok = ui
                        .add_enabled(valid, egui::Button::new(tl!("Apply")))
                        .on_disabled_hover_text(tl!("Type a number of seconds in each field"));
                    if ok.clicked() {
                        apply = true;
                    }
                });
            });
        });
    dialog.mode = new_mode;
    if start_changed && dialog.mode == Some(EndMode::Always) {
        dialog.mode = Some(EndMode::Custom);
    }
    if cancel || !open {
        editor.ui.timeline.timing_dialog = None;
        return;
    }
    editor.ui.timeline.timing_dialog = Some(dialog);
    if apply {
        apply_timing_dialog(editor);
    }
}

// ---------------------------------------------------------------------------
// Fit to Longest
// ---------------------------------------------------------------------------

/// Length of the media file in milliseconds, from what the editor already probed, else probed
/// now (`None` on the web and for files the decoders cannot open).
fn media_file_ms(editor: &Editor, kind: MediaKind, src: &str) -> Option<u64> {
    let cached = match kind {
        MediaKind::Audio => editor.audio_durations.get(src).copied(),
        MediaKind::Video => editor
            .video_durations
            .lock()
            .ok()
            .and_then(|map| map.get(src).copied()),
    };
    if let Some(known) = cached {
        return known;
    }
    let bytes = editor.media_get(src)?;
    let ms = coursecraft_playback::media_duration_ms(kind, src, bytes);
    if kind == MediaKind::Video
        && let Ok(mut map) = editor.video_durations.lock()
    {
        map.insert(src.to_owned(), ms);
    }
    ms
}

/// Length a media object plays on the timeline, after its trim and cuts.
fn media_play_ms(editor: &Editor, kind: &ObjectKind) -> Option<u32> {
    let (media, src, trim, cuts) = match kind {
        ObjectKind::Audio {
            src, trim, cuts, ..
        } => (MediaKind::Audio, src, *trim, cuts),
        ObjectKind::Video {
            src, trim, cuts, ..
        } => (MediaKind::Video, src, *trim, cuts),
        _ => return None,
    };
    let file = media_file_ms(editor, media, src)?;
    let len = ClipMap::new(trim, cuts, Some(file)).clip_length_ms()?;
    u32::try_from(len).ok()
}

/// The duration Fit to Longest would give the timeline's owner (the layer or the slide).
#[must_use]
pub fn fit_target_ms(editor: &Editor) -> Option<u32> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let layer = editor
        .selection
        .layer
        .as_deref()
        .and_then(|id| slide.layer(id));
    let (objects, cues) = match layer {
        Some(l) => (&l.objects, &l.cue_points),
        None => (&slide.objects, &slide.cue_points),
    };
    let items: Vec<FitItem> = objects
        .iter()
        .map(|o| FitItem {
            timing: o.timing,
            media_len_ms: media_play_ms(editor, &o.kind),
        })
        .collect();
    let last_cue = cues.iter().map(|c| c.at_ms).max().unwrap_or(0);
    fit_duration_ms(&items, last_cue)
}

/// Set the timeline's owner to the end of its longest-running object. One undo step.
pub fn fit_to_longest(editor: &mut Editor) {
    let Some(target) = fit_target_ms(editor) else {
        return;
    };
    let slide = editor.selection.slide.clone();
    let layer = editor.selection.layer.clone().filter(|id| {
        editor
            .session
            .course
            .slide(&slide)
            .is_some_and(|s| s.layer(id).is_some())
    });
    let step = match layer {
        Some(layer) => (
            "layer.update".to_owned(),
            json!({ "slide": slide, "layer": layer, "duration_ms": target }),
        ),
        None => (
            "slide.update".to_owned(),
            json!({ "slide": slide, "duration_ms": target }),
        ),
    };
    editor.run_batch(&[step]);
}
