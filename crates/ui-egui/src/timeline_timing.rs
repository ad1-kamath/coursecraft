//! Timeline timing tools: the value math behind the Timing dialog and the timeline menus,
//! and the dialog itself.
//!
//! The math is pure functions over [`Timing`] values in `coursecraft_engine::timing`, shared
//! with the engine's `timing.stagger` command, so it tests without a window. Every edit reaches
//! the course through `object.update` (and `slide.update` or `layer.update` when the slide or
//! layer is made longer), sent as one batch: one undo step.

use crate::Editor;
use crate::dialog::{Action, Actions, DIALOG_SMALL, Dialog, Form, check_row};
use coursecraft_course::{ClipMap, ObjectKind, Timing};
use coursecraft_playback::MediaKind;
use serde_json::{Value as Json, json};

pub use coursecraft_engine::timing::{
    EndMode, FitItem, MIN_BAR_MS, NotANumber, TimingEdit, TimingPlan, common_fields,
    fit_duration_ms, format_seconds_field, parse_seconds_field, plan_align, plan_end_at,
    plan_timing,
};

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
    /// Snapshot of `(start, duration, mode, extend)` when the dialog opened.
    initial: (String, String, Option<EndMode>, bool),
}

impl TimingDialog {
    /// True when any field differs from its initial value on open.
    #[must_use]
    pub(crate) fn has_unsaved_changes(&self) -> bool {
        self.start != self.initial.0
            || self.duration != self.initial.1
            || self.mode != self.initial.2
            || self.extend != self.initial.3
    }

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
    let start_s = start.map(format_seconds_field).unwrap_or_default();
    let duration_s = duration.map(format_seconds_field).unwrap_or_default();
    editor.ui.timeline.timing_dialog = Some(TimingDialog {
        slide,
        layer,
        objects: items.into_iter().map(|(id, _)| id).collect(),
        initial: (start_s.clone(), duration_s.clone(), mode, false),
        start: start_s,
        duration: duration_s,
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
        .width(DIALOG_SMALL)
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
                let always = mode == Some(EndMode::Always);
                let form = Form::new(ui, &[tl!("Start"), tl!("Duration"), tl!("Show")]);
                // The end mode comes first: it decides which of the two times can be typed.
                form.row_top(ui, tl!("Show"), |ui, _| {
                    for (choice, label) in [
                        (EndMode::UntilEnd, tl!("Until end of slide")),
                        (EndMode::Always, tl!("Always")),
                        (EndMode::Custom, tl!("Custom")),
                    ] {
                        if crate::widgets::radio(ui, new_mode == Some(choice), label).clicked() {
                            new_mode = Some(choice);
                        }
                    }
                });
                form.row(ui, tl!("Start"), |ui, _| {
                    let start = crate::widgets::text_field_enabled(
                        ui,
                        !always,
                        egui::TextEdit::singleline(&mut dialog.start)
                            .align(egui::Align2::LEFT_CENTER)
                            .desired_width(90.0),
                        tl!("Always shows the object for the whole slide"),
                    );
                    start_changed |= start.changed();
                    ui.label(tl!("seconds"));
                });
                form.row(ui, tl!("Duration"), |ui, _| {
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
                    ui.label(tl!("seconds"));
                });
                check_row(
                    ui,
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
            match frame.actions(Actions::new().cancel(tl!("Cancel")).primary_enabled(
                tl!("Apply"),
                valid,
                tl!("Type a number of seconds in each field"),
            )) {
                Some(Action::Primary) => apply = true,
                Some(_) => cancel = true,
                None => {}
            }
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
    let (media, src, trim, cuts, rate) = match kind {
        ObjectKind::Audio {
            src,
            trim,
            cuts,
            rate,
            ..
        } => (MediaKind::Audio, src, *trim, cuts, *rate),
        ObjectKind::Video {
            src,
            trim,
            cuts,
            rate,
            ..
        } => (MediaKind::Video, src, *trim, cuts, *rate),
        _ => return None,
    };
    let file = media_file_ms(editor, media, src)?;
    let len = ClipMap::new(trim, cuts, Some(file))
        .at_rate(rate)
        .clip_length_ms()?;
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
