//! Slides from an outline: a pasted-Markdown window that calls
//! `course.import_outline`.
//!
//! The parser and its limits live in `coursecraft_course::outline`; this module
//! only draws the window, shows a live summary, and dispatches the one engine
//! command. It needs no file dialog or network, so it behaves the same on the
//! web and on the desktop.

use crate::dialog::{Action, Actions, Dialog};
use coursecraft_course::{CourseOutline, OutlineProblem, outline_from_markdown};
use coursecraft_render::{SIZE_BODY, SIZE_SMALL, palette};
use egui::{Id, Key, Modifiers, RichText, ScrollArea, TextEdit};
use serde_json::{Value as Json, json};

use crate::Editor;

/// A small example shown under the help line.
const EXAMPLE: &str = "# Safety\n\
## Welcome\n\
- Keep exits clear\n\
- Know the alarm sound\n\
> Point at the nearest exit.\n\
## Quiz\n\
? What do you do when the alarm sounds?\n\
[x] Leave by the nearest exit\n\
[ ] Wait for an email";

/// Open the window, or bring it forward and focus the field if it is open.
pub fn open(editor: &mut Editor) {
    if !editor.ui.show_outline_dialog {
        editor.ui.show_outline_dialog = true;
        editor.ui.outline_text.clear();
        editor.ui.outline_last_first_slide = None;
        editor.ui.outline_warning = None;
    }
    editor.ui.outline_focus = true;
}

/// Close the window when Escape is pressed. Runs before the canvas sees the
/// key, so Escape closes this window instead of moving or clearing anything.
pub fn consume_escape(editor: &mut Editor, ctx: &egui::Context) {
    if editor.ui.show_outline_dialog
        && !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
    {
        close(editor);
    }
}

fn close(editor: &mut Editor) {
    editor.ui.show_outline_dialog = false;
    editor.ui.outline_focus = false;
}

/// Parse the field with the same rules the command will apply.
pub fn parse(editor: &Editor) -> Result<CourseOutline, Vec<OutlineProblem>> {
    outline_from_markdown(&editor.ui.outline_text)
}

/// True when the field parses and has at least one slide to add.
#[must_use]
pub fn can_add(editor: &Editor) -> bool {
    match parse(editor) {
        Ok(outline) => outline.slides().next().is_some(),
        Err(_) => false,
    }
}

/// Run the import for the current field. Returns whether it succeeded.
pub fn add(editor: &mut Editor) -> bool {
    let Ok(outline) = parse(editor) else {
        return false;
    };
    if outline.slides().next().is_none() {
        return false;
    }
    let after = if editor
        .session
        .course
        .play_slide(&editor.selection.slide)
        .is_some()
    {
        Some(editor.selection.slide.clone())
    } else {
        None
    };
    let params = json!({ "outline": outline, "after": after });
    let Some(result) = editor.run("course.import_outline", params) else {
        return false;
    };
    let first = result
        .get("first_slide")
        .and_then(Json::as_str)
        .map(str::to_owned);
    let slides = result
        .get("slides")
        .and_then(Json::as_u64)
        .unwrap_or_default();
    let scenes = result
        .get("scenes")
        .and_then(Json::as_u64)
        .unwrap_or_default();
    if let Some(first) = first {
        editor.selection.slide = first.clone();
        editor.selection.layer = None;
        editor.selection.clear_objects();
        editor.ui.outline_last_first_slide = Some(first);
    }
    close(editor);
    // Imported from the Start or File page: the slides are the course now, so leave that
    // page instead of stranding the author behind it (`N87`).
    editor.ui.show_welcome = false;
    editor.ui.file_page.open = false;
    editor.ui.has_loaded_course = true;
    let slides_text = crate::i18n::trn_count(slides as usize, "{n} slide", "{n} slides");
    let scenes_text = crate::i18n::trn_count(scenes as usize, "{n} scene", "{n} scenes");
    let added = crate::i18n::translate_with(
        "Added {slides} in {scenes}",
        &[("slides", &slides_text), ("scenes", &scenes_text)],
    );
    let in_notes = result
        .get("body_in_notes")
        .and_then(Json::as_u64)
        .unwrap_or_default();
    if in_notes == 0 {
        editor.set_status(added);
    } else {
        let moved = crate::i18n::trn_count(
            in_notes as usize,
            "The text of {n} question slide did not fit, so it is in the slide's notes.",
            "The text of {n} question slides did not fit, so it is in the slides' notes.",
        );
        editor.set_status(format!("{added}. {moved}"));
    }
    true
}

/// Draw the window when it is open.
pub fn show_outline_dialog(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.show_outline_dialog {
        return;
    }
    let max_height = crate::dialog::dialog_area(ctx).height().max(260.0);
    let mut open = true;
    let mut add_clicked = false;
    let mut cancel_clicked = false;

    Dialog::new(
        crate::tl!("Slides from outline"),
        Id::unique(("slides_from_outline_dialog", 0_u64)),
    )
    .width(crate::dialog::DIALOG_MEDIUM)
        .open(&mut open)
        .show_with_footer(ctx, |dialog| {
            let p = palette(ctx);
            let mut can = false;
            let mut disabled_reason = "";
            dialog.body_unscrolled(|ui| {
                ui.label(
                    RichText::new(crate::tl!(
                        "Paste an outline. Start a line with # for a scene, ## for a slide, - for text on the slide, > for speaker notes, ? for a question, [x] for a right answer and [ ] for a wrong one."
                    ))
                    .size(SIZE_SMALL)
                    .color(p.text_secondary),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new(EXAMPLE)
                        .monospace()
                        .size(SIZE_SMALL)
                        .color(p.text_tertiary),
                );
                if let Some(warning) = editor.ui.outline_warning.clone() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(warning).size(SIZE_SMALL).color(p.warning));
                }
                ui.add_space(6.0);

                let field_height = (max_height - 380.0).clamp(100.0, 420.0);
                let response = ScrollArea::vertical()
                    .id_salt("outline_source_scroll")
                    .max_height(field_height)
                    .min_scrolled_height(field_height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        crate::widgets::text_field(ui, TextEdit::multiline(&mut editor.ui.outline_text)
                                .id_salt("outline_source")
                                .hint_text(crate::widgets::hint_text(
                                    ui,
                                    crate::tl!("Paste your outline here"),
                                ))
                                .align(crate::i18n::text_edit_align())
                                .desired_width(f32::INFINITY)
                                .desired_rows(14))
                    })
                    .inner;
                if editor.ui.outline_focus {
                    response.request_focus();
                    editor.ui.outline_focus = false;
                }

                ui.add_space(6.0);
                let parsed = parse(editor);
                disabled_reason = if editor.ui.outline_text.trim().is_empty() {
                    crate::tl!("Add at least one slide to the outline")
                } else {
                    match &parsed {
                        Err(_) => crate::tl!("Fix the problems above first"),
                        Ok(outline) if outline.slides().next().is_none() => {
                            crate::tl!("Add at least one slide to the outline")
                        }
                        Ok(_) => "",
                    }
                };
                can = disabled_reason.is_empty();
                match &parsed {
                    Ok(outline) => {
                        ui.label(
                            RichText::new(summary(outline))
                                .size(SIZE_BODY)
                                .color(p.text_secondary),
                        );
                    }
                    // Nothing written yet is not a mistake.
                    Err(_) if editor.ui.outline_text.trim().is_empty() => {}
                    Err(problems) => {
                        for problem in problems {
                            ui.label(
                                RichText::new(crate::tl!(&problem.message))
                                    .size(SIZE_SMALL)
                                    .color(p.danger),
                            );
                        }
                    }
                }
            });
            match dialog.actions(Actions::new().cancel(crate::tl!("Cancel")).primary_enabled(
                crate::tl!("Add slides"),
                can,
                disabled_reason,
            )) {
                Some(Action::Primary) => add_clicked = true,
                Some(_) => cancel_clicked = true,
                None => {}
            }
        });

    if add_clicked {
        let _ = add(editor);
    } else if cancel_clicked || !open {
        close(editor);
    }
}

fn summary(outline: &CourseOutline) -> String {
    let scenes = outline
        .scenes
        .iter()
        .filter(|scene| !scene.slides.is_empty())
        .count() as u64;
    let slides = outline.slides().count() as u64;
    let questions = outline.question_count() as u64;
    let scenes_text = crate::i18n::trn_count(scenes as usize, "{n} scene", "{n} scenes");
    let slides_text = crate::i18n::trn_count(slides as usize, "{n} slide", "{n} slides");
    if questions == 0 {
        crate::i18n::join_list(&[scenes_text, slides_text])
    } else {
        let questions_text =
            crate::i18n::trn_count(questions as usize, "{n} question", "{n} questions");
        crate::i18n::join_list(&[scenes_text, slides_text, questions_text])
    }
}
