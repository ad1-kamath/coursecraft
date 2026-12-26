//! Find and Replace: a small non-modal window that searches every
//! author-visible string in the course.
//!
//! Search and replace go through the engine commands `course.find` and
//! `course.replace`, so one Replace is one undo step. The results are cached
//! on the query, the options and the course revision, so they refresh after
//! typing, undo, redo and every other course change.

use crate::dialog::{Action as DialogAction, Actions, Dialog};
use std::collections::BTreeSet;

use coursecraft_course::{Hit, MAX_HITS};
use coursecraft_render::{SIZE_BODY, SIZE_SMALL, palette};
use egui::text::{LayoutJob, TextFormat};
use egui::{FontId, Id, Key, Modifiers, RichText, ScrollArea, TextEdit};
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::status::navigate_to_audit_finding;

/// Longest search or replacement the engine accepts (the engine's text limit).
const MAX_TEXT_BYTES: usize = 4096;

/// Find and Replace window state, held in `UiState`.
#[derive(Debug, Clone, Default)]
pub struct FindState {
    pub open: bool,
    /// Put the caret in the Find field on the next frame.
    pub focus_query: bool,
    pub query: String,
    pub replacement: String,
    pub case_sensitive: bool,
    pub whole_word: bool,
    /// Index of the selected row in the result list.
    pub selected: usize,
    /// Result of the last Replace or Replace all.
    pub message: Option<String>,
    /// Course revision when the message was set. Cleared when the revision changes.
    pub message_revision: Option<u64>,
    results: Option<Results>,
}

/// The hits for one query, options and course revision.
#[derive(Debug, Clone)]
struct Results {
    key: ResultsKey,
    hits: Vec<Hit>,
    truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ResultsKey {
    query: String,
    case_sensitive: bool,
    whole_word: bool,
    revision: u64,
}

/// What the window asks for this frame. Applied after the window is drawn,
/// so the window never edits the course while it is laid out.
enum Action {
    None,
    Select(usize),
    ReplaceOne(usize),
    ReplaceAll,
}

/// Open the window, or bring it forward and focus the Find field if it is open.
pub fn open(editor: &mut Editor) {
    let state = &mut editor.ui.find;
    if !state.open {
        state.open = true;
        state.selected = 0;
    }
    state.focus_query = true;
}

/// Close the window when Escape is pressed. Runs before the canvas sees the key,
/// so Escape closes this window and does not also clear the selection.
pub fn consume_escape(editor: &mut Editor, ctx: &egui::Context) {
    if editor.ui.find.open
        && !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
    {
        editor.ui.find.open = false;
    }
}

/// Draw the Find and replace window when it is open.
pub fn show_find_window(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.find.open {
        return;
    }
    let window_id = Id::unique("find_and_replace_window");
    let mut open = true;
    let mut action = Action::None;
    let mut close = false;
    Dialog::new(crate::tl!("Find and replace"), window_id)
        // Pinned by its top edge, so the window doesn't jump as its height changes.
        .pinned_top()
        .fills()
        .resizable(true)
        .default_size(egui::vec2(
            crate::dialog::DIALOG_MEDIUM,
            crate::dialog::DIALOG_LARGE_HEIGHT,
        ))
        .open(&mut open)
        .show_with_footer(ctx, |dialog| {
            dialog.body_unscrolled(|ui| {
                action = window_body(editor, ui);
            });
            let (footer_action, closed) = window_footer(editor, dialog);
            if let Some(footer_action) = footer_action {
                action = footer_action;
            }
            close = closed;
        });
    if !open || close {
        editor.ui.find.open = false;
    }
    match action {
        Action::None => {}
        Action::Select(index) => {
            editor.ui.find.selected = index;
            if let Some(hit) = hit_at(editor, index) {
                go_to(editor, &hit);
            }
        }
        Action::ReplaceOne(index) => replace_one(editor, index),
        Action::ReplaceAll => {
            let params = replace_params(editor, None);
            run_replace(editor, params);
        }
    }
}

fn window_body(editor: &mut Editor, ui: &mut egui::Ui) -> Action {
    let p = palette(ui.ctx());
    let mut action = Action::None;

    let form = crate::dialog::Form::new(ui, &[crate::tl!("Find"), crate::tl!("Replace")]);
    form.row(ui, crate::tl!("Find"), |ui, width| {
        let response = crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut editor.ui.find.query)
                .align(crate::i18n::text_edit_align())
                .hint_text(crate::tl!("Text to find"))
                .desired_width(width),
        );
        if editor.ui.find.focus_query {
            response.request_focus();
            editor.ui.find.focus_query = false;
        }
        if response.changed() {
            editor.ui.find.message = None;
            editor.ui.find.selected = 0;
        }
    });
    form.row(ui, crate::tl!("Replace"), |ui, width| {
        crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut editor.ui.find.replacement)
                .align(crate::i18n::text_edit_align())
                .hint_text(crate::tl!("Replacement text"))
                .desired_width(width),
        );
    });
    ui.horizontal(|ui| {
        if crate::widgets::checkbox(
            ui,
            &mut editor.ui.find.case_sensitive,
            crate::tl!("Match case"),
        )
        .changed()
        {
            editor.ui.find.message = None;
            editor.ui.find.selected = 0;
        }
        if crate::widgets::checkbox(ui, &mut editor.ui.find.whole_word, crate::tl!("Whole word"))
            .changed()
        {
            editor.ui.find.message = None;
            editor.ui.find.selected = 0;
        }
    });

    refresh(editor);

    let query_len = editor.ui.find.query.len();
    let (hits, truncated) = match &editor.ui.find.results {
        Some(results) => (results.hits.as_slice(), results.truncated),
        None => (&[][..], false),
    };
    let selected = editor.ui.find.selected;

    ui.add_space(4.0);
    let summary = if editor.ui.find.query.is_empty() {
        crate::tl!("Type to search every string in the course.").to_owned()
    } else if query_len > MAX_TEXT_BYTES {
        crate::tl!("That search is too long.").to_owned()
    } else if hits.is_empty() {
        crate::tl!("No matches").to_owned()
    } else {
        let slides = hits
            .iter()
            .filter_map(|hit| hit.slide.as_deref())
            .collect::<BTreeSet<_>>()
            .len();
        let matches_text = crate::i18n::trn_count(hits.len(), "{n} match", "{n} matches");
        let slides_text = crate::i18n::trn_count(slides, "{n} slide", "{n} slides");
        crate::i18n::translate_with(
            "{matches} on {slides}",
            &[("matches", &matches_text), ("slides", &slides_text)],
        )
    };
    ui.label(RichText::new(summary).color(p.text_secondary));
    if truncated {
        ui.label(
            RichText::new(crate::i18n::translate_with(
                "Showing the first {max} matches.",
                &[("max", &crate::i18n::ltr(&MAX_HITS.to_string()))],
            ))
            .size(SIZE_SMALL)
            .color(p.text_tertiary),
        );
    }

    ui.add_space(4.0);
    let list_height = (ui.available_height() - 72.0).clamp(120.0, 420.0);
    ScrollArea::vertical()
        .id_salt("find_results")
        .auto_shrink([false, false])
        .max_height(list_height)
        .show(ui, |ui| {
            #[cfg(test)]
            crate::scroll_audit::record_scroll(ui.ctx(), ui.layer_id(), ui.clip_rect(), true, true);
            for (index, hit) in hits.iter().enumerate() {
                ui.label(
                    RichText::new(&hit.label)
                        .size(SIZE_SMALL)
                        .color(p.text_secondary),
                );
                if ui
                    .selectable_label(index == selected, snippet_job(ui, hit))
                    .clicked()
                {
                    action = Action::Select(index);
                }
                ui.add_space(2.0);
            }
        });

    action
}

/// The footer: Replace, Replace all and Close, with what the last replace did at the left.
/// Returns the action to run and whether Close was clicked.
fn window_footer(
    editor: &Editor,
    dialog: &mut crate::dialog::DialogUi<'_>,
) -> (Option<Action>, bool) {
    let query_len = editor.ui.find.query.len();
    let replacement_too_long = editor.ui.find.replacement.len() > MAX_TEXT_BYTES;
    let searchable = !editor.ui.find.query.is_empty() && query_len <= MAX_TEXT_BYTES;
    let hits_len = editor
        .ui
        .find
        .results
        .as_ref()
        .map_or(0, |results| results.hits.len());
    let selected = editor.ui.find.selected;
    let can_replace = searchable && !replacement_too_long && hits_len > 0;
    let disabled_reason = if query_len > MAX_TEXT_BYTES {
        crate::tl!("Search text is too long")
    } else if replacement_too_long {
        crate::tl!("Replacement text is too long")
    } else {
        crate::tl!("Enter search text with at least one match")
    };

    let actions = Actions::new()
        .other_enabled(crate::tl!("Replace all"), can_replace, disabled_reason)
        .cancel(crate::tl!("Close"))
        .primary_enabled(
            crate::tl!("Replace"),
            can_replace && selected < hits_len,
            disabled_reason,
        );
    let ((), clicked) = dialog.actions_with(actions, |ui| {
        let p = palette(ui.ctx());
        if replacement_too_long {
            ui.label(
                RichText::new(crate::i18n::translate_with(
                    "Replacement exceeds {max} bytes.",
                    &[("max", &crate::i18n::ltr(&MAX_TEXT_BYTES.to_string()))],
                ))
                .size(SIZE_SMALL)
                .color(p.danger),
            );
        } else if let Some(message) = &editor.ui.find.message {
            ui.label(
                RichText::new(message.as_str())
                    .size(SIZE_SMALL)
                    .color(p.text_secondary),
            );
        }
    });
    match clicked {
        Some(DialogAction::Primary) => (Some(Action::ReplaceOne(selected)), false),
        Some(DialogAction::Other(_)) => (Some(Action::ReplaceAll), false),
        Some(DialogAction::Cancel) => (None, true),
        None => (None, false),
    }
}

/// Re-run the search when the query, the options or the course changed.
fn refresh(editor: &mut Editor) {
    let key = ResultsKey {
        query: editor.ui.find.query.clone(),
        case_sensitive: editor.ui.find.case_sensitive,
        whole_word: editor.ui.find.whole_word,
        revision: editor.session.revision,
    };
    if editor.ui.find.message_revision != Some(editor.session.revision) {
        editor.ui.find.message = None;
        editor.ui.find.message_revision = None;
    }
    if editor
        .ui
        .find
        .results
        .as_ref()
        .is_some_and(|results| results.key == key)
    {
        return;
    }
    let (hits, truncated) = if key.query.is_empty() || key.query.len() > MAX_TEXT_BYTES {
        (Vec::new(), false)
    } else {
        let params = json!({
            "query": key.query,
            "case": key.case_sensitive,
            "whole_word": key.whole_word,
        });
        editor
            .run("course.find", params)
            .map(|reply| read_hits(&reply))
            .unwrap_or_default()
    };
    let state = &mut editor.ui.find;
    state.selected = state.selected.min(hits.len().saturating_sub(1));
    state.results = Some(Results {
        key,
        hits,
        truncated,
    });
}

fn read_hits(reply: &Json) -> (Vec<Hit>, bool) {
    let hits = reply
        .get("hits")
        .and_then(|hits| serde_json::from_value::<Vec<Hit>>(hits.clone()).ok())
        .unwrap_or_default();
    let truncated = reply
        .get("truncated")
        .and_then(Json::as_bool)
        .unwrap_or(false);
    (hits, truncated)
}

fn hit_at(editor: &Editor, index: usize) -> Option<Hit> {
    editor
        .ui
        .find
        .results
        .as_ref()
        .and_then(|results| results.hits.get(index))
        .cloned()
}

fn replace_one(editor: &mut Editor, index: usize) {
    let Some(hit) = hit_at(editor, index) else {
        return;
    };
    let only = json!([{
        "slide": hit.slide,
        "object": hit.object,
        "layer": hit.layer,
        "field": hit.field,
    }]);
    let params = replace_params(editor, Some(only));
    run_replace(editor, params);
}

fn replace_params(editor: &Editor, only: Option<Json>) -> Json {
    let state = &editor.ui.find;
    let mut params = json!({
        "query": state.query,
        "replacement": state.replacement,
        "case": state.case_sensitive,
        "whole_word": state.whole_word,
    });
    if let Some(only) = only {
        params["only"] = only;
    }
    params
}

fn run_replace(editor: &mut Editor, params: Json) {
    let Some(reply) = editor.run("course.replace", params) else {
        return;
    };
    let replaced = reply.get("replaced").and_then(Json::as_u64).unwrap_or(0);
    let skipped = reply
        .get("skipped_variable_refs")
        .and_then(Json::as_u64)
        .unwrap_or(0);
    let skipped_empty = reply
        .get("skipped_empty")
        .and_then(Json::as_u64)
        .unwrap_or(0);
    editor.ui.find.message = Some(replace_message(replaced, skipped, skipped_empty));
    editor.ui.find.message_revision = Some(editor.session.revision);
}

/// The status line after Replace All. Each sentence is one lookup with its count.
fn replace_message(replaced: u64, skipped: u64, skipped_empty: u64) -> String {
    use crate::i18n::{I18N, current};
    let mut parts = vec![I18N.trn(current(), replaced, "Replaced {n}.", "Replaced {n}.")];
    if skipped > 0 {
        parts.push(I18N.trn(
            current(),
            skipped,
            "Skipped {n} inside a variable reference.",
            "Skipped {n} inside variable references.",
        ));
    }
    if skipped_empty > 0 {
        parts.push(I18N.trn(
            current(),
            skipped_empty,
            "Skipped {n} text that would be left empty, such as a glossary term or a title.",
            "Skipped {n} texts that would be left empty, such as a glossary term or a title.",
        ));
    }
    parts.join(" ")
}

/// Select the slide, layer, object or question tab a hit lives in.
pub(crate) fn go_to(editor: &mut Editor, hit: &Hit) {
    editor.ui.story_view = false;
    let on_master = hit
        .slide
        .as_deref()
        .is_some_and(|id| editor.session.course.master(id).is_some());
    if on_master {
        editor.enter_master_view();
    } else {
        editor.leave_master_view();
    }

    if let Some(slide) = hit.slide.as_deref() {
        navigate_to_audit_finding(
            &editor.session.course,
            &mut editor.selection,
            Some(slide),
            hit.object.as_deref(),
        );
    } else if let Some(scene_id) = scene_title_id(&hit.field) {
        let first = editor
            .session
            .course
            .scenes
            .iter()
            .find(|scene| scene.id == scene_id)
            .and_then(|scene| scene.slides.first())
            .map(|slide| slide.id.clone());
        if let Some(first) = first {
            navigate_to_audit_finding(
                &editor.session.course,
                &mut editor.selection,
                Some(&first),
                None,
            );
        }
    } else if hit.field.starts_with("glossary/") {
        editor.open_player_window_at(crate::player_window::PlayerCategory::Glossary, false);
    } else if hit.field.starts_with("resource/") {
        editor.open_player_window_at(crate::player_window::PlayerCategory::Resources, false);
    } else {
        editor.open_course_info(crate::course_settings::CourseSettingsTab::General);
    }

    if hit.field.starts_with("question/") {
        crate::dock::request_bottom_tab(editor, crate::BottomTab::Question);
    } else if !editor.ui.master_view
        && let Some(state_name) = state_name_from_find_field(&hit.field)
    {
        editor.preview_navigated_state(state_name.to_owned());
    }
}

fn state_name_from_find_field(field: &str) -> Option<&str> {
    let rest = field.strip_prefix("state/")?;
    let name = rest.split('/').next().unwrap_or(rest);
    (!name.is_empty()).then_some(name)
}

fn scene_title_id(field: &str) -> Option<&str> {
    field.strip_prefix("scene/")?.strip_suffix("/title")
}

/// The snippet with the match in the accent colour.
fn snippet_job(ui: &egui::Ui, hit: &Hit) -> LayoutJob {
    let p = palette(ui.ctx());
    let font = FontId::proportional(SIZE_BODY);
    let snippet = hit.snippet.as_str();
    let range = hit.snippet_match.clone();
    let before = snippet.get(..range.start).unwrap_or("");
    let matched = snippet.get(range.clone()).unwrap_or("");
    let after = snippet.get(range.end..).unwrap_or("");
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    job.append(before, 0.0, TextFormat::simple(font.clone(), p.text));
    job.append(
        matched,
        0.0,
        TextFormat::simple(font.clone(), p.accent_text),
    );
    job.append(after, 0.0, TextFormat::simple(font, p.text));
    job
}

#[cfg(test)]
mod replace_message_tests {
    use super::replace_message;

    #[test]
    fn mentions_required_texts_left_alone() {
        assert_eq!(replace_message(3, 0, 0), "Replaced 3.");
        assert!(
            replace_message(2, 0, 1).starts_with("Replaced 2. Skipped 1 text that would be left")
        );
        assert!(replace_message(0, 2, 1).contains("Skipped 2 inside variable references."));
    }
}
