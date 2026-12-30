//! All triggers: one window with every trigger of the course, on slides, layers, masters,
//! question banks and feedback layouts.
//!
//! The list is built once for a course revision and only the rows in view are drawn, so a
//! course with thousands of triggers scrolls like a short one. Turning triggers on or off and
//! deleting them go through `trigger.edit_many`, one undo step for any number of them.

use std::collections::BTreeSet;

use coursecraft_course::{Action, Course, FEEDBACK_LAYOUTS_ID, FeedbackKind, Slide, Trigger};
use coursecraft_render::{CONTROL_COMPACT, ICON_SM, Icon, SIZE_SMALL, SPACE_SM, palette};
use egui::{Id, Label, RichText, ScrollArea, Sense, TextEdit, Ui, vec2};
use serde_json::json;

use crate::Editor;
use crate::dialog::{Action as DialogAction, Actions, Dialog};
use crate::tl;
use crate::triggers::{ActionTag, TriggerFormState, describe_with_course, layer_name};

/// Width of the column that says where a trigger is.
const PLACE_WIDTH: f32 = 230.0;
/// Room at the end of a row for the warning mark and "Off".
const MARKS_WIDTH: f32 = 64.0;

/// A trigger by the list that holds it: slide, layer, place in the list.
type Key = (String, Option<String>, usize);

/// Window state, held in `UiState`.
#[derive(Debug, Clone, Default)]
pub struct AllTriggersState {
    pub open: bool,
    pub filter: String,
    /// Only triggers with this action.
    pub kind: Option<ActionTag>,
    /// Only triggers the course check has something to say about.
    pub only_problems: bool,
    pub selected: BTreeSet<Key>,
    /// The last clicked row, which Shift+click selects from.
    anchor: Option<Key>,
    list: Option<TriggerList>,
    /// Rows drawn in the last frame.
    #[cfg(test)]
    pub drawn_rows: usize,
}

/// Every trigger of the course, as shown.
#[derive(Debug, Clone)]
struct TriggerList {
    revision: u64,
    language: (String, u64),
    rows: Vec<TriggerRow>,
}

#[derive(Debug, Clone)]
struct TriggerRow {
    key: Key,
    place: String,
    sentence: String,
    /// Place and sentence in lower case, for the filter.
    haystack: String,
    kind: ActionTag,
    disabled: bool,
    /// The trigger's path in the course check, such as `/scenes/0/slides/2/triggers/1`.
    path: String,
}

/// What the window asks for this frame, done after it is drawn.
enum Request {
    /// Select the trigger in the Triggers panel; `edit` also opens it for editing.
    Open {
        key: Key,
        edit: bool,
    },
    Edit(&'static str),
}

/// The action list entry `action` belongs to.
fn kind_of(action: &Action) -> ActionTag {
    match action {
        Action::JumpToSlide { .. } => ActionTag::JumpToSlide,
        Action::ShowLayer { .. } => ActionTag::ShowLayer,
        Action::HideLayer { .. } => ActionTag::HideLayer,
        Action::ChangeState { .. } => ActionTag::ChangeState,
        Action::SetVariable { .. } => ActionTag::SetVariable,
        Action::PlayMedia { .. } => ActionTag::PlayMedia,
        Action::PauseMedia { .. } => ActionTag::PauseMedia,
        Action::ToggleMedia { .. } => ActionTag::ToggleMedia,
        Action::StopMedia { .. } => ActionTag::StopMedia,
        Action::PauseTimeline { .. } => ActionTag::PauseTimeline,
        Action::ResumeTimeline { .. } => ActionTag::ResumeTimeline,
        Action::SeekTimeline { .. } => ActionTag::SeekTimeline,
        Action::StopAllMedia => ActionTag::StopAllMedia,
        Action::SetFocus { .. } => ActionTag::SetFocus,
        Action::ResetObjectStates => ActionTag::ResetObjectStates,
        Action::SubmitQuestion => ActionTag::SubmitQuestion,
        Action::SubmitResults => ActionTag::SubmitResults,
        Action::RetryQuiz => ActionTag::RetryQuiz,
        Action::ReviewQuiz => ActionTag::ReviewQuiz,
        Action::ExitReview => ActionTag::ExitReview,
        Action::PrintSlide => ActionTag::PrintSlide,
        Action::PrintResults => ActionTag::PrintResults,
        Action::CompleteCourse { .. } => ActionTag::CompleteCourse,
        Action::ExitCourse => ActionTag::ExitCourse,
        Action::RestartCourse { .. } => ActionTag::RestartCourse,
        Action::OpenUrl { .. } => ActionTag::OpenUrl,
        Action::OpenFile { .. } => ActionTag::OpenFile,
        Action::MoveOnPath { .. } => ActionTag::MoveOnPath,
        Action::MoveToStart { .. } => ActionTag::MoveToStart,
        Action::Emphasize { .. } => ActionTag::Emphasize,
        Action::RunJavaScript { .. } => ActionTag::RunJavaScript,
        Action::LightboxSlide { .. } => ActionTag::LightboxSlide,
        Action::CloseLightbox => ActionTag::CloseLightbox,
        Action::StartTimer { .. } => ActionTag::StartTimer,
        Action::PauseTimer { .. } => ActionTag::PauseTimer,
        Action::ResetTimer { .. } => ActionTag::ResetTimer,
    }
}

fn title_or_id(slide: &Slide) -> &str {
    if slide.title.trim().is_empty() {
        &slide.id
    } else {
        &slide.title
    }
}

/// The triggers of one slide: the slide's own, then those of each layer.
fn slide_rows(course: &Course, slide: &Slide, place: &str, path: &str, out: &mut Vec<TriggerRow>) {
    let mut add = |layer: Option<&str>, place: &str, path: &str, triggers: &[Trigger]| {
        for (index, trigger) in triggers.iter().enumerate() {
            let sentence = describe_with_course(trigger, slide, course);
            out.push(TriggerRow {
                key: (slide.id.clone(), layer.map(str::to_owned), index),
                haystack: format!("{place}\n{sentence}").to_lowercase(),
                place: place.to_owned(),
                sentence,
                kind: kind_of(&trigger.action),
                disabled: trigger.disabled,
                path: format!("{path}/triggers/{index}"),
            });
        }
    };
    add(None, place, path, &slide.triggers);
    for (i, layer) in slide.layers.iter().enumerate() {
        let layer_place = crate::i18n::translate_with(
            "{slide} › {layer}",
            &[("slide", place), ("layer", &layer_name(slide, &layer.id))],
        );
        add(
            Some(&layer.id),
            &layer_place,
            &format!("{path}/layers/{i}"),
            &layer.triggers,
        );
    }
}

/// Every trigger in the course: slides in play order, masters, banks, feedback layouts.
fn build_rows(course: &Course) -> Vec<TriggerRow> {
    let mut rows = Vec::new();
    let mut number = 0usize;
    for (si, scene) in course.scenes.iter().enumerate() {
        for (li, slide) in scene.slides.iter().enumerate() {
            number = number.saturating_add(1);
            let place = crate::i18n::translate_with(
                "{number}. {title}",
                &[
                    ("number", &crate::i18n::format_integer(number)),
                    ("title", title_or_id(slide)),
                ],
            );
            let path = format!("/scenes/{si}/slides/{li}");
            slide_rows(course, slide, &place, &path, &mut rows);
        }
    }
    for (i, master) in course.masters.iter().enumerate() {
        let place =
            crate::i18n::translate_with("Slide Master: {title}", &[("title", title_or_id(master))]);
        slide_rows(course, master, &place, &format!("/masters/{i}"), &mut rows);
    }
    for (i, component) in course.components.iter().enumerate() {
        let place =
            crate::i18n::translate_with("Component: {title}", &[("title", title_or_id(component))]);
        slide_rows(
            course,
            component,
            &place,
            &format!("/components/{i}"),
            &mut rows,
        );
    }
    for (bi, bank) in course.banks.iter().enumerate() {
        let bank_name = if bank.title.trim().is_empty() {
            &bank.id
        } else {
            &bank.title
        };
        for (li, slide) in bank.slides.iter().enumerate() {
            let place = crate::i18n::translate_with(
                "{bank}: {title}",
                &[("bank", bank_name), ("title", title_or_id(slide))],
            );
            let path = format!("/banks/{bi}/slides/{li}");
            slide_rows(course, slide, &place, &path, &mut rows);
        }
    }
    if let Some(layouts) = &course.feedback_layouts {
        slide_rows(
            course,
            layouts,
            tl!("Feedback Layouts"),
            "/feedback_layouts",
            &mut rows,
        );
    }
    rows
}

/// Open the window.
pub fn open(editor: &mut Editor) {
    editor.ui.all_triggers.open = true;
}

/// Close the window on Escape. A trigger open for editing above it closes first.
pub fn consume_escape(editor: &mut Editor, ctx: &egui::Context) {
    if editor.ui.all_triggers.open
        && editor.ui.trigger_form.is_none()
        && !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        editor.ui.all_triggers.open = false;
    }
}

/// Build the list again when the course or the language changed. The places in a list move
/// when the course changes, so the selection is dropped with the old list.
fn refresh(editor: &mut Editor) {
    let revision = editor.session.revision;
    let language = (editor.language.clone(), crate::i18n::catalog_generation());
    let state = &mut editor.ui.all_triggers;
    if state
        .list
        .as_ref()
        .is_some_and(|l| l.revision == revision && l.language == language)
    {
        return;
    }
    if state.list.as_ref().is_some_and(|l| l.revision != revision) {
        state.selected.clear();
        state.anchor = None;
    }
    state.list = Some(TriggerList {
        revision,
        language,
        rows: build_rows(&editor.session.course),
    });
}

/// Draw the All triggers window when it is open.
pub fn show_all_triggers_window(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.all_triggers.open {
        // The list holds a sentence for every trigger: not kept while nobody looks.
        editor.ui.all_triggers.list = None;
        return;
    }
    refresh(editor);
    let mut open = true;
    let mut close = false;
    let mut request = None;
    Dialog::new(
        tl!("All triggers"),
        Id::unique(("coursecraft_dialog", "all_triggers")),
    )
    .fills()
    .resizable(true)
    .default_size(vec2(
        crate::dialog::DIALOG_LARGE,
        crate::dialog::DIALOG_LARGE_HEIGHT,
    ))
    .open(&mut open)
    .show_with_footer(ctx, |dialog| {
        dialog.body_unscrolled(|ui| request = window_body(editor, ui));
        let selected = editor.ui.all_triggers.selected.len();
        let busy = editor.ui.trigger_form.is_some();
        let can_edit = selected > 0 && !busy;
        let reason = if busy {
            tl!("Finish editing the trigger first")
        } else {
            tl!("Select triggers first")
        };
        let actions = Actions::new()
            .other_enabled(tl!("Turn on"), can_edit, reason)
            .other_enabled(tl!("Turn off"), can_edit, reason)
            .other_enabled(tl!("Delete"), can_edit, reason)
            .primary(tl!("Close"));
        let ((), clicked) = dialog.actions_with(actions, |ui| {
            if selected > 0 {
                let p = palette(ui.ctx());
                ui.label(
                    coursecraft_render::small(crate::i18n::trn_count(
                        selected,
                        "{n} selected",
                        "{n} selected",
                    ))
                    .color(p.text_secondary),
                );
            }
        });
        match clicked {
            Some(DialogAction::Other(0)) => request = Some(Request::Edit("enable")),
            Some(DialogAction::Other(1)) => request = Some(Request::Edit("disable")),
            Some(DialogAction::Other(_)) => request = Some(Request::Edit("delete")),
            Some(_) => close = true,
            None => {}
        }
    });
    if !open || close {
        editor.ui.all_triggers.open = false;
    }
    match request {
        Some(Request::Edit(edit)) => edit_selected(editor, edit),
        Some(Request::Open { key, edit }) => open_trigger(editor, &key, edit),
        None => {}
    }
}

fn window_body(editor: &mut Editor, ui: &mut Ui) -> Option<Request> {
    let p = palette(ui.ctx());
    let mut request = None;
    // Taken out while the rows are drawn, so the state can change beside it.
    let list = editor.ui.all_triggers.list.take()?;
    let view = &mut *editor.ui;
    let issues = &view.trigger_issues_by_path;
    let state = &mut view.all_triggers;

    filter_row(state, &list.rows, ui);

    let needle = state.filter.trim().to_lowercase();
    let shown: Vec<&TriggerRow> = list
        .rows
        .iter()
        .filter(|row| state.kind.is_none_or(|kind| kind == row.kind))
        .filter(|row| needle.is_empty() || row.haystack.contains(&needle))
        .filter(|row| !state.only_problems || issues.contains_key(&row.path))
        .collect();
    // Only what is listed can be selected, so a button never edits a hidden trigger.
    if !state.selected.is_empty() {
        let listed: BTreeSet<&Key> = shown.iter().map(|row| &row.key).collect();
        state.selected.retain(|key| listed.contains(key));
    }

    ui.horizontal(|ui| {
        let mut all = !shown.is_empty() && state.selected.len() == shown.len();
        let some = !all && !state.selected.is_empty();
        let label = crate::i18n::trn_count(shown.len(), "{n} trigger", "{n} triggers");
        if crate::widgets::checkbox_indeterminate(ui, &mut all, label, some)
            .on_hover_text(tl!("Select every trigger in the list"))
            .clicked()
        {
            state.selected = if all {
                shown.iter().map(|row| row.key.clone()).collect()
            } else {
                BTreeSet::new()
            };
        }
    });
    if shown.is_empty() {
        let text = if list.rows.is_empty() {
            tl!("This course has no triggers yet.")
        } else {
            tl!("No triggers match the filter.")
        };
        ui.label(RichText::new(text).color(p.text_secondary));
    }

    #[cfg(test)]
    {
        state.drawn_rows = 0;
    }
    ScrollArea::vertical()
        .id_salt("all_triggers_rows")
        .auto_shrink([false, false])
        .show_rows(ui, CONTROL_COMPACT, shown.len(), |ui, range| {
            for at in range {
                let Some(row) = shown.get(at) else {
                    continue;
                };
                #[cfg(test)]
                {
                    state.drawn_rows += 1;
                }
                let problem = issues.get(&row.path).map(Vec::as_slice).unwrap_or_default();
                if let Some(asked) = trigger_row(state, &shown, at, row, problem, ui) {
                    request = Some(asked);
                }
            }
        });
    editor.ui.all_triggers.list = Some(list);
    request
}

/// Search, kind and problems.
fn filter_row(state: &mut AllTriggersState, rows: &[TriggerRow], ui: &mut Ui) {
    ui.horizontal_wrapped(|ui| {
        crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut state.filter)
                .id_salt("all_triggers_filter")
                .align(crate::i18n::text_edit_align())
                .hint_text(tl!("Filter triggers…"))
                .desired_width(260.0),
        );
        let chosen = match state.kind {
            Some(kind) => tl!(kind.name()),
            None => tl!("Every kind"),
        };
        egui::ComboBox::from_id_salt("all_triggers_kind")
            .width(180.0)
            .truncate()
            .selected_text(chosen)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut state.kind, None, tl!("Every kind"));
                for kind in ActionTag::ALL {
                    if rows.iter().any(|row| row.kind == kind) {
                        ui.selectable_value(&mut state.kind, Some(kind), tl!(kind.name()));
                    }
                }
            });
        crate::widgets::checkbox(ui, &mut state.only_problems, tl!("Only with a problem"));
    });
}

/// One cell of a row, `width` wide, with its text at the start of the line.
fn cell(ui: &mut Ui, width: f32, label: Label) -> egui::Response {
    ui.allocate_ui_with_layout(
        vec2(width, CONTROL_COMPACT),
        crate::i18n::row_layout(),
        |ui| {
            ui.set_min_width(width);
            ui.add(label)
        },
    )
    .inner
}

fn trigger_row(
    state: &mut AllTriggersState,
    shown: &[&TriggerRow],
    at: usize,
    row: &TriggerRow,
    problems: &[crate::ValidationIssueSummary],
    ui: &mut Ui,
) -> Option<Request> {
    let p = palette(ui.ctx());
    let mut request = None;
    let size = vec2(ui.available_width(), CONTROL_COMPACT);
    ui.push_id(&row.key, |ui| {
        ui.allocate_ui_with_layout(size, crate::i18n::row_layout(), |ui| {
            let was = state.selected.contains(&row.key);
            let mut on = was;
            if crate::widgets::checkbox(ui, &mut on, "")
                .on_hover_text(tl!("Select this trigger"))
                .clicked()
            {
                let range = ui.input(|i| i.modifiers.shift);
                select(state, shown, at, on, range);
            }
            cell(
                ui,
                PLACE_WIDTH,
                Label::new(
                    RichText::new(&row.place)
                        .size(SIZE_SMALL)
                        .color(p.text_secondary),
                )
                .truncate(),
            );
            let color = if row.disabled {
                p.text_disabled
            } else {
                p.text
            };
            let width = (ui.available_width() - MARKS_WIDTH).max(80.0);
            let sentence = cell(
                ui,
                width,
                Label::new(RichText::new(&row.sentence).color(color))
                    .truncate()
                    .sense(Sense::click()),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tl!("Click to show it, double-click to edit it"));
            if sentence.double_clicked() {
                request = Some(Request::Open {
                    key: row.key.clone(),
                    edit: true,
                });
            } else if sentence.clicked() {
                request = Some(Request::Open {
                    key: row.key.clone(),
                    edit: false,
                });
            }
            if row.disabled {
                ui.add_space(SPACE_SM);
                ui.label(coursecraft_render::small(tl!("Off")).color(p.text_secondary));
            }
            if let Some(first) = problems.first() {
                let color = if problems.iter().any(|i| i.severity == "error") {
                    p.danger
                } else {
                    p.warning
                };
                ui.label(coursecraft_render::icon(Icon::Warning, ICON_SM).color(color))
                    .on_hover_text(crate::i18n::t_msg(&first.message));
            }
        });
    });
    request
}

/// Tick or untick a row; with Shift, every row from the last one clicked.
fn select(
    state: &mut AllTriggersState,
    shown: &[&TriggerRow],
    at: usize,
    on: bool,
    with_range: bool,
) {
    let Some(row) = shown.get(at) else {
        return;
    };
    let from = state
        .anchor
        .as_ref()
        .filter(|_| with_range)
        .and_then(|anchor| shown.iter().position(|row| &row.key == anchor))
        .unwrap_or(at);
    for row in shown
        .iter()
        .skip(from.min(at))
        .take(from.abs_diff(at).saturating_add(1))
    {
        if on {
            state.selected.insert(row.key.clone());
        } else {
            state.selected.remove(&row.key);
        }
    }
    state.anchor = Some(row.key.clone());
}

fn edit_selected(editor: &mut Editor, edit: &'static str) {
    let selected = editor.ui.all_triggers.selected.clone();
    if selected.is_empty() {
        return;
    }
    let triggers: Vec<_> = selected
        .iter()
        .map(|(slide, layer, index)| json!({ "slide": slide, "layer": layer, "index": index }))
        .collect();
    let done = editor
        .run(
            "trigger.edit_many",
            json!({ "triggers": triggers, "edit": edit }),
        )
        .is_some();
    if done && edit != "delete" {
        // Turning triggers on or off moves none of them, so the ticks still name the same ones.
        refresh(editor);
        editor.ui.all_triggers.selected = selected;
    }
}

/// Show the trigger's slide and layer with its row selected in the Triggers panel.
pub(crate) fn open_trigger(editor: &mut Editor, (slide_id, layer_id, index): &Key, edit: bool) {
    editor.flush_pending_edits();
    if slide_id == FEEDBACK_LAYOUTS_ID {
        editor.enter_feedback_layouts_view();
        if let Some(kind) = layer_id.as_deref().and_then(FeedbackKind::from_layer_id) {
            editor.select_feedback_layout(kind);
        }
    } else if editor.session.course.component(slide_id).is_some() {
        editor.enter_component_view(slide_id);
        editor.selection.layer.clone_from(layer_id);
        editor.selection.clear_objects();
    } else {
        if editor.session.course.master(slide_id).is_some() {
            editor.enter_master_view();
            if editor.ui.feedback_layouts_view {
                editor.clear_mode_transients();
            }
            editor.ui.feedback_layouts_view = false;
            editor.ui.pending_apply_feedback = None;
        } else {
            editor.leave_master_view();
        }
        editor.exit_edit_state();
        editor.selection.also_slides.clear();
        editor.selection.slide.clone_from(slide_id);
        editor.selection.layer.clone_from(layer_id);
        editor.selection.clear_objects();
    }
    editor.ui.story_view = false;
    crate::dock::request_bottom_tab(editor, crate::BottomTab::Triggers);
    reveal_row(editor, slide_id, layer_id.as_deref(), *index);
    if !edit {
        return;
    }

    let course = &editor.session.course;
    let Some(slide) = course.slide(slide_id) else {
        return;
    };
    let list = match layer_id.as_deref() {
        Some(id) => slide.layer(id).map(|layer| layer.triggers.as_slice()),
        None => Some(slide.triggers.as_slice()),
    };
    if let Some(trigger) = list.and_then(|list| list.get(*index)) {
        editor.ui.trigger_form = Some(TriggerFormState::from_existing(
            *index,
            trigger,
            slide,
            layer_id.as_deref(),
            course,
        ));
    }
}

/// Select one row of the Triggers panel, which shows this slide or layer, and scroll to it.
pub(crate) fn reveal_row(
    editor: &mut Editor,
    slide_id: &str,
    layer_id: Option<&str>,
    index: usize,
) {
    let Some(slide) = editor.session.course.slide(slide_id) else {
        return;
    };
    let count = match layer_id {
        Some(id) => slide.layer(id).map_or(0, |layer| layer.triggers.len()),
        None => slide.triggers.len(),
    };
    if index >= count {
        return;
    }
    let panel = &mut editor.ui.triggers;
    panel.filter.clear();
    panel.sync_selection(&format!("{slide_id}/{}", layer_id.unwrap_or("")), count);
    panel.selected_rows = BTreeSet::from([index]);
    panel.selection_anchor = Some(index);
    panel.selection_cursor = Some(index);
    panel.focus_cursor_row = true;
    panel.reveal_cursor_row = true;
}
