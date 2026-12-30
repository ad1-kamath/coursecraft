//! The words and the fields of trigger actions with options of their own: where a seek
//! goes, what showing a layer does with the others,
//! which file opens and where a page does. The rest of the trigger editor is in `triggers.rs`.

use coursecraft_course::{
    Course, OtherLayers, ResourceTarget, Slide, SlideCue, TimelineTarget, URL_WINDOW_RANGE,
    UrlWindow,
};
use egui::{DragValue, Ui};

use crate::triggers::{
    RenderedArg, RenderedText, TriggerFormState, field_combo, fmt_rendered, layer_name, trigger_row,
};
use crate::triggers_inline::InlineSlotKind;

/// A cue in a sentence; `id` when the timeline does not have it.
pub(crate) fn cue_phrase(cue: Option<&SlideCue>, id: &str) -> String {
    cue.map_or_else(
        || id.to_owned(),
        |c| crate::i18n::translate_with("cue \"{name}\"", &[("name", &c.name)]),
    )
}

pub(crate) fn render_seek(
    slide: &Slide,
    ms: u32,
    cue: Option<&str>,
    end: bool,
    timeline: Option<&TimelineTarget>,
) -> RenderedText {
    let point = match cue {
        Some(id) => Some(cue_phrase(slide.seek_cue_named(timeline, id, ms), id)),
        None => end.then(|| tc!("timeline target", "its end").to_owned()),
    };
    let ms = crate::triggers::seconds_text(ms.into());
    let to = match point.as_deref() {
        Some(point) => ("point", RenderedArg::Text(point)),
        None => ("time", RenderedArg::Text(&ms)),
    };
    if let Some(TimelineTarget::Layer(id)) = timeline {
        let name = layer_name(slide, id);
        let layer = RenderedArg::Slot {
            text: &name,
            kind: InlineSlotKind::ActionLayer,
            missing: slide.layer(id).is_none(),
        };
        let args = [("layer", layer), to];
        return if point.is_some() {
            fmt_rendered("Move the timeline of layer {layer} to {point}", &args)
        } else {
            fmt_rendered("Move the timeline of layer {layer} to {time}", &args)
        };
    }
    let text = if timeline.is_some() {
        tc!("timeline target", "slide timeline")
    } else {
        tc!("timeline target", "timeline")
    };
    let target = RenderedArg::Slot {
        text,
        kind: InlineSlotKind::ActionLayer,
        missing: false,
    };
    let args = [("timeline", target), to];
    if point.is_some() {
        fmt_rendered("Move {timeline} to {point}", &args)
    } else {
        fmt_rendered("Move {timeline} to {time}", &args)
    }
}

/// Drop the chosen cue when the form names another timeline than `before`: a cue there with
/// the same id is another cue. The time stays.
pub(crate) fn keep_cue_on_its_timeline(
    form: &mut TriggerFormState,
    before: Option<&TimelineTarget>,
) {
    let owner = form.owner_layer.as_deref();
    let now = TimelineTarget::layer_of(form.timeline_target.as_ref(), owner);
    if now != TimelineTarget::layer_of(before, owner) {
        form.seek_cue = None;
    }
}

/// Where a seek goes on the timeline the form names: a time, a cue point or the end.
pub(crate) fn seek_fields(form: &mut TriggerFormState, ui: &mut Ui, slide: &Slide) {
    let layer =
        TimelineTarget::layer_of(form.timeline_target.as_ref(), form.owner_layer.as_deref());
    let cues = slide.timeline_cues(layer);
    // A cue that is gone goes back to the time.
    if let Some(id) = &form.seek_cue
        && !cues.iter().any(|c| c.id == *id)
        && !opened_with_this_cue(form)
    {
        form.seek_cue = None;
    }
    trigger_row(ui, "At", |ui| {
        let shown = match form.seek_cue.as_deref() {
            Some(id) => cues.iter().find(|c| c.id == id).map_or_else(
                || id.to_owned(),
                |c| craft_i18n::fmt(tl!("Cue: {name}"), &[("name", c.name.as_str())]),
            ),
            None if form.seek_end => tl!("The end").to_owned(),
            None => tl!("Specific time").to_owned(),
        };
        field_combo(ui, "action_seek_to_combo")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                let at_time = form.seek_cue.is_none() && !form.seek_end;
                if ui.selectable_label(at_time, tl!("Specific time")).clicked() {
                    form.seek_cue = None;
                    form.seek_end = false;
                }
                let at_end = form.seek_cue.is_none() && form.seek_end;
                if ui.selectable_label(at_end, tl!("The end")).clicked() {
                    form.seek_cue = None;
                    form.seek_end = true;
                }
                for c in cues {
                    let label = craft_i18n::fmt(
                        tl!("Cue: {name} ({time})"),
                        &[
                            ("name", c.name.as_str()),
                            ("time", &crate::triggers::seconds_text(c.at_ms.into())),
                        ],
                    );
                    let on = form.seek_cue.as_deref() == Some(c.id.as_str());
                    if ui.selectable_label(on, label).clicked() {
                        form.seek_cue = Some(c.id.clone());
                        form.seek_end = false;
                        form.seek_ms = c.at_ms;
                    }
                }
            });
    });
    if form.seek_cue.is_none() && !form.seek_end {
        trigger_row(ui, "Time", |ui| {
            crate::properties::duration_ms_drag(ui, &mut form.seek_ms, 0..=86_400_000, 0.05)
                .on_hover_text(tl!("A time past the end goes to the end"));
        });
    }
}

/// Whether the trigger was opened with the missing cue it still names, on the same timeline:
/// that is shown as it is, not repaired unasked.
fn opened_with_this_cue(form: &TriggerFormState) -> bool {
    form.original.as_ref().is_some_and(|t| {
        matches!(
            &t.action,
            coursecraft_course::Action::SeekTimeline { cue, timeline, .. }
                if *cue == form.seek_cue && *timeline == form.timeline_target
        )
    })
}

pub(crate) fn render_show_layer(
    slide: &Slide,
    layer: &str,
    others: Option<OtherLayers>,
) -> RenderedText {
    let name = layer_name(slide, layer);
    let args = [(
        "layer",
        RenderedArg::Slot {
            text: &name,
            kind: InlineSlotKind::ActionLayer,
            missing: slide.layer(layer).is_none(),
        },
    )];
    match others {
        None => fmt_rendered("Show layer {layer}", &args),
        Some(OtherLayers::Hide) => {
            fmt_rendered("Show layer {layer} and hide the other layers", &args)
        }
        Some(OtherLayers::Keep) => {
            fmt_rendered("Show layer {layer} and keep the other layers", &args)
        }
    }
}

/// What showing the layer does with the layers that are open.
pub(crate) fn other_layers_field(form: &mut TriggerFormState, ui: &mut Ui) {
    let name = |others| match others {
        None => tl!("As the layer is set"),
        Some(OtherLayers::Hide) => tl!("Hide them"),
        Some(OtherLayers::Keep) => tl!("Keep them open"),
    };
    trigger_row(ui, "Other layers", |ui| {
        field_combo(ui, "action_show_layer_others_combo")
            .selected_text(name(form.show_layer_others))
            .show_ui(ui, |ui| {
                for others in [None, Some(OtherLayers::Hide), Some(OtherLayers::Keep)] {
                    ui.selectable_value(&mut form.show_layer_others, others, name(others));
                }
            });
    });
}

pub(crate) const CHOOSE_FILE: &str = "Choose a file";

pub(crate) fn render_open_file(
    course: Option<&Course>,
    resource: &str,
    download: bool,
) -> RenderedText {
    let name = course
        .and_then(|c| c.file_resource(resource))
        .map_or(resource, |(r, _)| r.title.trim());
    let args = [("file", RenderedArg::Text(name))];
    if download {
        fmt_rendered("Download file {file}", &args)
    } else {
        fmt_rendered("Open file {file}", &args)
    }
}

/// Which file of the course's resources opens, and how.
pub(crate) fn file_fields(form: &mut TriggerFormState, ui: &mut Ui, course: &Course) {
    let files = || {
        course
            .resources
            .iter()
            .filter(|r| matches!(r.target, ResourceTarget::File { .. }))
    };
    trigger_row(ui, "File", |ui| {
        if files().next().is_none() {
            ui.label(tl!("Add the file first: Home › Player › Resources"));
            return;
        }
        let shown = match course.file_resource(&form.file_resource) {
            Some((resource, _)) => resource.title.clone(),
            None if form.file_resource.is_empty() => tl!("Choose a file").to_owned(),
            None => form.file_resource.clone(),
        };
        field_combo(ui, "action_open_file_combo")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for resource in files() {
                    ui.selectable_value(
                        &mut form.file_resource,
                        resource.id.clone(),
                        &resource.title,
                    );
                }
            });
    });
    trigger_row(ui, "How", |ui| {
        ui.selectable_value(&mut form.file_download, false, tl!("Open in a new tab"));
        ui.selectable_value(&mut form.file_download, true, tl!("Download"));
    });
}

pub(crate) fn render_open_url(url: &str, window: Option<UrlWindow>) -> RenderedText {
    let address = ("url", RenderedArg::Text(url));
    match window {
        None => fmt_rendered("Open URL {url}", &[address]),
        Some(UrlWindow::Same) => fmt_rendered("Open URL {url} in the same window", &[address]),
        Some(UrlWindow::Popup { width, height }) => fmt_rendered(
            "Open URL {url} in a window of {width} by {height} pixels",
            &[
                address,
                ("width", RenderedArg::Text(&width.to_string())),
                ("height", RenderedArg::Text(&height.to_string())),
            ],
        ),
    }
}

/// Where the page opens, and how large its window is.
pub(crate) fn url_window_fields(form: &mut TriggerFormState, ui: &mut Ui) {
    let name = |window| match window {
        None => tl!("A new tab"),
        Some(UrlWindow::Same) => tl!("The same window"),
        Some(UrlWindow::Popup { .. }) => tl!("A window with a size"),
    };
    let sized = match form.url_window {
        Some(window @ UrlWindow::Popup { .. }) => window,
        _ => UrlWindow::Popup {
            width: 800,
            height: 600,
        },
    };
    trigger_row(ui, "Opens in", |ui| {
        field_combo(ui, "action_open_url_window_combo")
            .selected_text(name(form.url_window))
            .show_ui(ui, |ui| {
                for window in [None, Some(UrlWindow::Same), Some(sized)] {
                    ui.selectable_value(&mut form.url_window, window, name(window));
                }
            });
    });
    match &mut form.url_window {
        Some(UrlWindow::Popup { width, height }) => {
            trigger_row(ui, "Window size", |ui| {
                for (size, hint) in [(width, tl!("Width")), (height, tl!("Height"))] {
                    ui.add(DragValue::new(size).range(URL_WINDOW_RANGE).suffix(" px"))
                        .on_hover_text(hint);
                }
            });
        }
        Some(UrlWindow::Same) => {
            ui.weak(tl!(
                "Saves the progress, then the page replaces the course. In an LMS it opens in the frame of the course; some sites refuse that."
            ));
        }
        None => {}
    }
}

/// Whether the learner is asked before the course starts again.
pub(crate) fn restart_fields(form: &mut TriggerFormState, ui: &mut Ui) {
    trigger_row(ui, "First", |ui| {
        crate::widgets::checkbox(ui, &mut form.restart_confirm, tl!("Ask the learner"))
            .on_hover_text(tl!(
                "The question is a player text: Home › Player › Text labels"
            ));
    });
}
