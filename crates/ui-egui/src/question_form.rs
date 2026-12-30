//! Question form view: the question's text, answers, feedback and scoring as one form that
//! replaces the canvas (docs/ui/contextual-tabs.md › Question form view).
//!
//! It edits the same data as the Question panel and shares its buffers
//! (`editor.ui.question`): a field edit marks the form as committed and one `question.set`
//! carries it; adding, removing or re-pointing things runs the existing structural commands.
//! Feedback text is `text.set` on the layer's main text object; a "Go to" is a trigger on
//! the feedback layer (`trigger.add`, `trigger.update`, `trigger.delete`). Nothing here
//! invents behaviour: the runtime plays exactly what those commands wrote.

use std::collections::BTreeMap;

use crate::languages::{PropertyLanguage, PropertyTranslation};
use crate::question;
use crate::question_media::{self, ListedKind, PickKind};
use coursecraft_course::{
    Action, Event, FeedbackMode, Layer, ObjectKind, QuestionKind, Scoring, Slide, SlideTarget,
    Trigger,
};
use coursecraft_render::Icon;
use egui::{DragValue, RichText, ScrollArea, TextEdit, Ui};
use serde_json::{Value as Json, json};

/// Buffers and test hooks of the form view.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QuestionFormState {
    /// Main text of each feedback layer: layer id → (object id, text being edited).
    text_bufs: BTreeMap<String, (String, String)>,
    /// The revision and slide the buffers were read at.
    bufs_key: Option<(u64, String)>,
    /// The language the buffers were filled in.
    bufs_language: Option<String>,
    /// The translations the layer-text and picture buffers hold, by `text/{object}`
    /// or `alt/{object}`.
    translated: BTreeMap<String, PropertyTranslation>,
    /// The question text field, rebuilt each frame (test hook).
    pub prompt_rect: Option<egui::Rect>,
    /// The choice text fields, rebuilt each frame (test hook).
    pub choice_text_rects: Vec<egui::Rect>,
    /// The choices' points fields, rebuilt each frame (test hook).
    pub choice_points_rects: Vec<egui::Rect>,
    /// The choices' Correct marks, rebuilt each frame (test hook).
    pub choice_correct_rects: Vec<egui::Rect>,
    /// The feedback text fields, rebuilt each frame (test hook).
    pub feedback_text_rects: Vec<egui::Rect>,
    /// The choice (by place) whose feedback is to stop sharing its layer with other choices.
    pub(crate) split_feedback: Option<usize>,
    /// Alt text of each answer picture: choice id → text being edited.
    choice_alt_bufs: BTreeMap<String, String>,
    /// Alt text of each picture object on the slide: object id → text being edited.
    media_alt_bufs: BTreeMap<String, String>,
    /// The Add picture buttons of the answers without a picture, rebuilt each frame (test hook).
    pub choice_picture_add_rects: Vec<egui::Rect>,
    /// The alt text fields of the answer pictures, rebuilt each frame (test hook).
    pub choice_picture_alt_rects: Vec<egui::Rect>,
    /// The Remove buttons of the answer pictures, rebuilt each frame (test hook).
    pub choice_picture_remove_rects: Vec<egui::Rect>,
    /// The Insert › Media button, rebuilt each frame (test hook).
    pub media_menu_rect: Option<egui::Rect>,
    /// The Insert › Audio button, rebuilt each frame (test hook).
    pub audio_menu_rect: Option<egui::Rect>,
    /// The Remove buttons of the question's media, rebuilt each frame (test hook).
    pub media_remove_rects: Vec<egui::Rect>,
    /// The alt text fields of the question's pictures, rebuilt each frame (test hook).
    pub media_alt_rects: Vec<egui::Rect>,
    /// The Media buttons of the feedback rows, rebuilt each frame (test hook).
    pub feedback_media_menu_rects: Vec<egui::Rect>,
    /// The alt text fields of the feedback layers' pictures, rebuilt each frame (test hook).
    pub feedback_media_alt_rects: Vec<egui::Rect>,
    /// The Remove buttons of the feedback media, rebuilt each frame (test hook).
    pub feedback_media_remove_rects: Vec<egui::Rect>,
    /// Bounding rect of the choices grid, rebuilt each frame (test hook).
    pub choices_grid_rect: Option<egui::Rect>,
    /// Bounding rect of the feedback grid, rebuilt each frame (test hook).
    pub feedback_grid_rect: Option<egui::Rect>,
}

/// Whether the form view replaces the canvas now: asked for, and the selected slide is a
/// question slide in the ordinary slide editor.
#[must_use]
pub(crate) fn wanted(editor: &crate::Editor) -> bool {
    editor.ui.question_form_view
        && !editor.ui.master_view
        && !editor.ui.story_view
        && editor
            .session
            .course
            .slide(&editor.selection.slide)
            .is_some_and(|s| s.draw.is_none() && s.question.is_some())
}

/// Switch between the form view and the canvas, keeping any half-typed edit.
pub(crate) fn set_form_view(editor: &mut crate::Editor, on: bool) {
    if editor.ui.question_form_view == on {
        return;
    }
    editor.flush_pending_edits();
    editor.ui.question_form_view = on;
}

/// Buffered form edits (feedback text, answer-picture alt text, media alt text)
/// collected against a pre-flush course snapshot.
pub(crate) struct PendingFormEdits {
    commands: Vec<(&'static str, Json)>,
}

impl PendingFormEdits {
    /// The commands a flush would run, in its order.
    pub(crate) fn into_commands(self) -> Vec<(&'static str, Json)> {
        self.commands
    }
}

impl QuestionFormState {
    /// The translation the buffer of `object`'s `field` holds.
    fn translation(&self, field: &str, object: &str) -> Option<PropertyTranslation> {
        self.translated.get(&format!("{field}/{object}")).cloned()
    }
}

/// The dirty form buffers for the slide they were read from, when that slide is
/// still at `expected_rev`. `None` when the buffers are stale (an outside
/// command moved the course on) or nothing is dirty.
pub(crate) fn collect_pending_edits(
    editor: &crate::Editor,
    expected_rev: u64,
) -> Option<PendingFormEdits> {
    let (rev, slide_id) = editor.ui.question_form.bufs_key.as_ref()?;
    if *rev != expected_rev {
        return None;
    }
    let slide = editor.session.course.slide(slide_id)?;
    let mut commands: Vec<(&'static str, Json)> = Vec::new();
    for (layer_id, (object_id, buf)) in &editor.ui.question_form.text_bufs {
        let current = slide
            .layers
            .iter()
            .find(|l| &l.id == layer_id)
            .and_then(main_text);
        let translation = editor.ui.question_form.translation("text", object_id);
        if PropertyLanguage::flush_field(translation, buf, &mut commands) {
        } else if let Some((current_object, current_text)) = current
            && current_object == *object_id
            && feedback_draft(&current_text) != buf
        {
            commands.push((
                "text.set",
                json!({ "slide": slide_id, "object": object_id, "text": buf }),
            ));
        }
    }
    if let Some(q) = &slide.question {
        for (choice_id, buf) in &editor.ui.question_form.choice_alt_bufs {
            let Some(choice) = q.choices.iter().find(|c| &c.id == choice_id) else {
                continue;
            };
            let Some(picture) = &choice.picture else {
                continue;
            };
            let key = format!("choice/{choice_id}/picture/alt");
            let translation = editor.ui.question.translation(&key);
            if PropertyLanguage::flush_field(translation, buf, &mut commands) {
            } else if picture.alt != *buf {
                commands.push((
                    "question.set_choice_picture",
                    json!({
                        "slide": slide_id, "choice": choice_id,
                        "src": picture.src, "alt": buf,
                    }),
                ));
            }
        }
    }
    for (object_id, buf) in &editor.ui.question_form.media_alt_bufs {
        let current_alt = slide.object(object_id).and_then(|(o, _)| match &o.kind {
            ObjectKind::Image { alt, .. } => Some(alt.clone()),
            _ => None,
        });
        let translation = editor.ui.question_form.translation("alt", object_id);
        if PropertyLanguage::flush_field(translation, buf, &mut commands) {
        } else if let Some(alt) = current_alt
            && alt != *buf
            && let Some(kind) = kind_with_alt(slide, object_id, buf)
        {
            commands.push((
                "object.update",
                json!({ "slide": slide_id, "object": object_id, "kind": kind }),
            ));
        }
    }
    (!commands.is_empty()).then_some(PendingFormEdits { commands })
}

pub(crate) fn apply_pending_edits(editor: &mut crate::Editor, pending: Option<PendingFormEdits>) {
    let Some(pending) = pending else {
        return;
    };
    for (command, params) in pending.commands {
        editor.run(command, params);
    }
}

/// Flush any half-typed form edits that have not lost focus yet.
pub(crate) fn flush_pending_edits(editor: &mut crate::Editor) {
    let pending = collect_pending_edits(editor, editor.session.revision);
    apply_pending_edits(editor, pending);
}

/// The Form View | Slide View toggle (Question panel header). `reversed` is for a
/// right-to-left row, where the second button is drawn first so they read Form, Slide.
pub(crate) fn view_toggle(editor: &mut crate::Editor, ui: &mut Ui, reversed: bool) {
    let form = editor.ui.question_form_view;
    let mut pick = None;
    let mut buttons = |ui: &mut Ui, which: bool| {
        let (label, tip) = if which {
            (
                crate::tl!("Form View"),
                crate::tl!("Edit the question in a form instead of on the slide"),
            )
        } else {
            (
                crate::tl!("Slide View"),
                crate::tl!("Back to the slide canvas"),
            )
        };
        if ui
            .selectable_label(form == which, label)
            .on_hover_text(tip)
            .clicked()
        {
            pick = Some(which);
        }
    };
    if reversed {
        buttons(ui, false);
        buttons(ui, true);
    } else {
        buttons(ui, true);
        buttons(ui, false);
    }
    if let Some(on) = pick {
        set_form_view(editor, on);
    }
}

fn selected_question(editor: &crate::Editor) -> Option<(String, coursecraft_course::Question)> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    Some((slide.id.clone(), slide.question.clone()?))
}

/// Run `question.set` for the selected slide when `change` alters its question.
fn edit_question(
    editor: &mut crate::Editor,
    change: impl FnOnce(&mut coursecraft_course::Question),
) {
    question::flush_pending_edits(editor);
    let Some((slide, old)) = selected_question(editor) else {
        return;
    };
    let mut new = old.clone();
    change(&mut new);
    if new != old {
        editor.run("question.set", json!({ "slide": slide, "question": new }));
    }
}

/// Feedback By question / By choice / None for the selected question (Question Tools ›
/// Design and the form). One `question.set_feedback_mode` command: it reconnects
/// the existing Correct/Incorrect layers when feedback was off (or creates the
/// missing ones) and rewrites the references, so every switch is one undo step
/// and no duplicate layers are minted.
pub(crate) fn apply_feedback_mode(editor: &mut crate::Editor, mode: FeedbackMode) {
    question::flush_pending_edits(editor);
    let Some((slide, q)) = selected_question(editor) else {
        return;
    };
    if q.feedback_mode() == mode || (mode == FeedbackMode::ByChoice && !q.takes_choice_feedback()) {
        return;
    }
    let mode_name = match mode {
        FeedbackMode::ByQuestion => "by_question",
        FeedbackMode::ByChoice => "by_choice",
        FeedbackMode::None => "none",
    };
    editor.run(
        "question.set_feedback_mode",
        json!({ "slide": slide, "mode": mode_name }),
    );
}

/// Score By question (all or nothing), By choice (points per answer) or partial credit.
pub(crate) fn apply_scoring(editor: &mut crate::Editor, scoring: Scoring) {
    edit_question(editor, |q| q.set_scoring(scoring));
}

/// Attempts allowed; 0 is unlimited.
pub(crate) fn apply_attempts(editor: &mut crate::Editor, attempts: u32) {
    edit_question(editor, |q| q.attempts = attempts.min(100));
}

pub(crate) fn feedback_mode_label(mode: FeedbackMode) -> &'static str {
    match mode {
        FeedbackMode::ByQuestion => "By question",
        FeedbackMode::ByChoice => "By choice",
        FeedbackMode::None => "None",
    }
}

pub(crate) fn score_mode_label(scoring: Scoring) -> &'static str {
    match scoring {
        Scoring::AllOrNothing => "By question",
        Scoring::PerAnswer => "By choice",
        Scoring::Partial => "Partial credit",
    }
}

/// The dialog description or the first text object on older feedback layers.
fn main_text(layer: &Layer) -> Option<(String, String)> {
    let id = coursecraft_course::feedback_body_object_id(layer)?;
    layer
        .objects
        .iter()
        .find(|o| o.id == id)
        .and_then(|o| match &o.kind {
            ObjectKind::Text { text, runs, .. } => Some((
                o.id.clone(),
                if runs.is_empty() {
                    text.clone()
                } else {
                    runs.iter().map(|r| r.text.as_str()).collect()
                },
            )),
            _ => None,
        })
}

/// The jump a layer makes after it finishes: its first active, unconditional
/// `jump_to_slide` trigger fired by the layer's own timeline ending. Other
/// triggers on the layer (a button's click jump, a conditional or disabled
/// jump) are the author's own and never count as the Go to.
fn jump_of(layer: &Layer) -> Option<(usize, &Trigger, &SlideTarget)> {
    layer.triggers.iter().enumerate().find_map(|(i, t)| match &t.action {
        Action::JumpToSlide { target }
            if !t.disabled
                && t.condition.is_none()
                && matches!(&t.when, Event::TimelineEnds { layer: Some(id) } if id == &layer.id) =>
        {
            Some((i, t, target))
        }
        _ => None,
    })
}

fn refresh_buffers(editor: &mut crate::Editor, slide: &Slide) {
    // Switching slides must not silently drop a half-typed edit: flush the old
    // slide's buffers (still guarded by their revision) before overwriting.
    let language = editor.ui.question.shown_tag.clone();
    let language_changed = editor.ui.question_form.bufs_language != language;
    if let Some((rev, old_slide)) = editor.ui.question_form.bufs_key.clone()
        && (old_slide != slide.id || language_changed)
        && rev == editor.session.revision
    {
        flush_pending_edits(editor);
    }
    let key = (editor.session.revision, slide.id.clone());
    if editor.ui.question_form.bufs_key.as_ref() == Some(&key) && !language_changed {
        return;
    }
    editor.ui.question_form.bufs_key = Some(key);
    editor.ui.question_form.text_bufs = slide
        .layers
        .iter()
        .filter_map(|l| {
            main_text(l).map(|(id, text)| (l.id.clone(), (id, feedback_draft(&text).to_owned())))
        })
        .collect();
    editor.ui.question_form.choice_alt_bufs = slide
        .question
        .iter()
        .flat_map(|q| q.choices.iter())
        .filter_map(|c| c.picture.as_ref().map(|p| (c.id.clone(), p.alt.clone())))
        .collect();
    editor.ui.question_form.media_alt_bufs = slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
        .filter_map(|o| match &o.kind {
            ObjectKind::Image { alt, .. } => Some((o.id.clone(), alt.clone())),
            _ => None,
        })
        .collect();
    editor.ui.question_form.bufs_language.clone_from(&language);
    translate_buffers(editor, slide, language.as_deref());
}

/// Fill the layer-text and picture buffers with the shown language's texts.
fn translate_buffers(editor: &mut crate::Editor, slide: &Slide, tag: Option<&str>) {
    editor.ui.question_form.translated.clear();
    let Some(tag) = tag else {
        return;
    };
    let revision = editor.session.revision;
    let texts = editor
        .ui
        .course
        .languages
        .texts(&editor.session.course, revision, tag);
    let language = PropertyLanguage {
        course: &editor.session.course,
        tag,
        texts: texts.as_slice(),
    };
    let form = &mut editor.ui.course.question_form;
    let texts = form
        .text_bufs
        .values_mut()
        .map(|(object, buf)| ("text", object.as_str(), buf));
    let pictures = form
        .media_alt_bufs
        .iter_mut()
        .map(|(object, buf)| ("alt", object.as_str(), buf));
    for (field, object, buf) in texts.chain(pictures) {
        if let Some(translation) = language.object(&slide.id, object, field) {
            PropertyLanguage::sync_field(Some(translation.clone()), buf);
            form.translated
                .insert(format!("{field}/{object}"), translation);
        }
    }
}

fn target_label(editor: &crate::Editor, target: &SlideTarget) -> String {
    match target {
        SlideTarget::Next => crate::tl!("Next slide").to_string(),
        SlideTarget::Previous => crate::tl!("Previous slide").to_string(),
        SlideTarget::LastVisited => crate::tl!("Last visited slide").to_string(),
        SlideTarget::Scene(id) => editor
            .session
            .course
            .scenes
            .iter()
            .find(|s| &s.id == id)
            .map_or_else(|| id.clone(), |s| s.title.clone()),
        SlideTarget::Id(id) => editor
            .session
            .course
            .slide(id)
            .map_or_else(|| id.clone(), |s| s.title.clone()),
    }
}

fn letter(index: usize) -> String {
    match u8::try_from(index) {
        Ok(i) if i < 26 => char::from(b'A' + i).to_string(),
        _ => index.saturating_add(1).to_string(),
    }
}

/// Fixed width for compact attached-media cells inside the choices and feedback grids.
const COMPACT_MEDIA_W: f32 = 140.0;

/// The engine's `text.set` byte limit for feedback text (`MAX_TEXT` in
/// `coursecraft-engine`): a longer text is refused on save.
const FEEDBACK_MAX_BYTES: usize = 4096;

/// The tallest a feedback field grows before it scrolls inside its own box
/// (about three rows), so a long feedback cannot push the form down thousands
/// of pixels.
const FEEDBACK_FIELD_MAX_HEIGHT: f32 = 72.0;

/// How tall a feedback field needs to be for its text at `width`, capped at
/// [`FEEDBACK_FIELD_MAX_HEIGHT`]: a short feedback stays one row tall and a
/// long one scrolls inside the cap instead of growing the form.
fn feedback_field_height(ui: &Ui, text: &str, width: f32) -> f32 {
    if text.chars().count() > 1024 {
        return if width < 160.0 {
            34.0
        } else {
            FEEDBACK_FIELD_MAX_HEIGHT
        };
    }
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = (width - 16.0).max(20.0);
    job.append(
        text,
        0.0,
        egui::text::TextFormat::simple(font, egui::Color32::WHITE),
    );
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    // A narrow field stays one row tall and scrolls inside; a wide one
    // shows up to the full cap.
    let cap = if width < 160.0 {
        34.0
    } else {
        FEEDBACK_FIELD_MAX_HEIGHT
    };
    (galley.size().y + 12.0).clamp(24.0, cap)
}

// Leave room for one Unicode scalar when editing an oversized import.
fn feedback_draft(text: &str) -> &str {
    if text.len() <= FEEDBACK_MAX_BYTES {
        return text;
    }
    &text[..text.floor_char_boundary(FEEDBACK_MAX_BYTES - 4)]
}

struct FeedbackBuffer(String);

impl egui::TextBuffer for FeedbackBuffer {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        &self.0
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<Self>()
    }

    fn insert_text(&mut self, text: &str, index: egui::text::CharIndex) -> usize {
        // TextEdit deletes the selection before inserting its replacement.
        let room = FEEDBACK_MAX_BYTES.saturating_sub(self.0.len());
        self.0
            .insert_text(&text[..text.floor_char_boundary(room)], index)
    }

    fn delete_char_range(&mut self, range: std::ops::Range<egui::text::CharIndex>) {
        self.0.delete_char_range(range);
    }
}

/// Keep button and menu labels on one line even inside narrow grid columns.
fn no_wrap_scope<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let prev = ui.style().wrap_mode;
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
    let out = add(ui);
    ui.style_mut().wrap_mode = prev;
    out
}

/// A [`egui::ComboBox`] with a caller-chosen width (allowing narrow grid columns
/// at 1280×720) and the tall popup height used by [`crate::widgets::styled_combo`].
fn form_combo<'a>(ui: &Ui, id_salt: impl egui::AsIdSalt, width: f32) -> egui::ComboBox<'a> {
    let popup_height =
        (ui.ctx().content_rect().height() * 0.8).max(crate::widgets::COMBO_MIN_POPUP_HEIGHT);
    egui::ComboBox::from_id_salt(id_salt)
        .width(width)
        .height(popup_height)
}

/// Approximate rendered width of a button with `text`, including padding.
fn button_width(ui: &Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let text_w = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x;
    text_w + ui.spacing().button_padding.x * 2.0 + 4.0
}

/// Approximate rendered width of a grid header or row label.
fn label_width(ui: &Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text_w = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE)
        .size()
        .x;
    text_w + 8.0
}

/// The form view in place of the canvas.
pub(crate) fn show(editor: &mut crate::Editor, ui: &mut Ui) {
    let Some(slide) = question::sync_question_slide(editor) else {
        ui.label(crate::tl!("No slide selected"));
        return;
    };
    let Some(saved) = slide.question.clone() else {
        return;
    };
    refresh_buffers(editor, &slide);
    editor.ui.question_form.prompt_rect = None;
    editor.ui.question_form.choice_text_rects.clear();
    editor.ui.question_form.choice_points_rects.clear();
    editor.ui.question_form.choice_correct_rects.clear();
    editor.ui.question_form.feedback_text_rects.clear();
    let form = &mut editor.ui.question_form;
    form.choice_picture_add_rects.clear();
    form.choice_picture_alt_rects.clear();
    form.choice_picture_remove_rects.clear();
    form.media_menu_rect = None;
    form.audio_menu_rect = None;
    form.media_remove_rects.clear();
    form.media_alt_rects.clear();
    form.feedback_media_menu_rects.clear();
    form.feedback_media_alt_rects.clear();
    form.feedback_media_remove_rects.clear();
    form.choices_grid_rect = None;
    form.feedback_grid_rect = None;

    let mut committed = false;
    let mut structural: Vec<(&'static str, Json)> = Vec::new();
    // Feedback text and Go to edits, which are their own commands.
    let mut later: Vec<(&'static str, Json)> = Vec::new();
    let mut mode_change: Option<FeedbackMode> = None;

    let p = coursecraft_render::palette(ui.ctx());
    ScrollArea::vertical()
        .id_salt("question_form_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.push_id("question_form", |ui| {
                ui.set_max_width(ui.available_width());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.heading(crate::tl!("Question"));
                    ui.label(
                        RichText::new(crate::tl!(question::question_kind_name(saved.kind)))
                            .color(p.text_secondary),
                    );
                    view_toggle(editor, ui, false);
                });
                ui.add_space(8.0);

                ui.label(RichText::new(crate::tl!("Question text")).strong());
                let prompt_font = coursecraft_render::font::question_prompt_font(
                    ui.ctx(),
                    Some(&editor.session.course.theme),
                    15.0,
                );
                let locked = editor.ui.question.locked("prompt");
                let pr = question::translatable(ui, locked, |ui| {
                    crate::widgets::text_field(
                        ui,
                        TextEdit::multiline(&mut editor.ui.question.prompt)
                            .font(prompt_font)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY)
                            .id_salt("question_form_prompt"),
                    )
                });
                editor.ui.question_form.prompt_rect = Some(pr.rect);
                let enter = pr.has_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);
                if (pr.lost_focus() || enter) && editor.ui.question.prompt != saved.prompt {
                    committed = true;
                }

                ui.add_space(8.0);
                question_media_section(editor, ui, &slide, &mut later);

                ui.add_space(12.0);
                ui.label(RichText::new(crate::tl!("Answers")).strong());
                answers(editor, ui, &slide, &saved, &mut committed, &mut structural);

                ui.add_space(12.0);
                ui.label(RichText::new(crate::tl!("Feedback and branching")).strong());
                feedback_grid(editor, ui, &slide, &saved, &mut committed, &mut later);
                ui.horizontal_wrapped(|ui| {
                    question::add_feedback_button(editor, ui, &slide, &mut structural);
                    question::add_try_again_button(editor, ui, &slide, &mut structural);
                });

                ui.add_space(12.0);
                ui.label(RichText::new(crate::tl!("Display and scoring")).strong());
                settings(editor, ui, &saved, &mut committed, &mut mode_change);
                ui.add_space(16.0);
            });
        });

    if committed {
        let (updated, translations) = editor.ui.question.main_edit();
        for (command, params) in translations {
            if editor.run(command, params).is_none() {
                editor.ui.question.last_synced_revision = u64::MAX;
            }
        }
        if editor
            .run(
                "question.set",
                json!({ "slide": slide.id, "question": updated }),
            )
            .is_none()
        {
            // The edit was refused and `session.revision` did not move, so the
            // synced-revision guard would keep the invalid buffer forever.
            // Force a resync from the valid course on the next frame.
            editor.ui.question.last_synced_revision = u64::MAX;
        }
    }
    for (command, params) in structural.into_iter().chain(later) {
        editor.run(command, params);
    }
    if let Some(choice) = editor.ui.question_form.split_feedback.take() {
        split_choice_feedback(editor, choice);
    }
    if let Some(mode) = mode_change {
        apply_feedback_mode(editor, mode);
    }
}

/// Give one choice a copy of the feedback layer it shares with others, as one undo step, so
/// its text can be changed alone.
pub(crate) fn split_choice_feedback(editor: &mut crate::Editor, index: usize) {
    question::flush_pending_edits(editor);
    let Some((slide, mut q)) = selected_question(editor) else {
        return;
    };
    let Some(choice) = q.choices.get_mut(index) else {
        return;
    };
    let Some(layer) = choice.feedback_layer.clone() else {
        return;
    };
    // The form stays on the question: the copy must not become the layer being edited.
    let (shown, objects) = (editor.selection.layer.clone(), editor.selection.ids());
    let copy = editor
        .run("layer.duplicate", json!({ "slide": slide, "layer": layer }))
        .and_then(|made| made.get("id").and_then(Json::as_str).map(str::to_owned));
    if let Some(copy) = copy {
        choice.feedback_layer = Some(copy);
        if editor
            .run("question.set", json!({ "slide": slide, "question": q }))
            .is_some()
        {
            editor.session.merge_last_two_undos(None);
        }
    }
    editor.selection.layer = shown;
    editor.selection.set_many(objects);
}

/// Under a feedback text several choices use: which ones, and a way to give this one its own.
fn shared_note(editor: &mut crate::Editor, ui: &mut Ui, row: &FeedbackRow, width: f32) {
    if row.shared_with.is_empty() {
        return;
    }
    ui.vertical(|ui| {
        ui.set_width(width);
        let color = coursecraft_render::palette(ui.ctx()).text_secondary;
        let note = craft_i18n::fmt(
            crate::tl!("Same text as {answers}: a change here changes them all."),
            &[("answers", &row.shared_with)],
        );
        ui.add(egui::Label::new(coursecraft_render::caption(note).color(color)).wrap());
        if ui
            .button(craft_i18n::fmt(
                crate::tl!("Separate text for {answer}"),
                &[("answer", &row.label)],
            ))
            .on_hover_text(crate::tl!(
                "Copies the feedback layer for this answer, so its text can be different"
            ))
            .clicked()
        {
            editor.ui.question_form.split_feedback = row.choice;
        }
    });
}

/// The answers for the kind: a grid for the kinds with choices, the panel's own rows for
/// the kinds whose answers are text, pairs or blanks, a note for the rest.
fn answers(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    saved: &coursecraft_course::Question,
    committed: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let body_font = coursecraft_render::font::question_body_font(
        ui.ctx(),
        Some(&editor.session.course.theme),
        14.0,
    );
    match saved.kind {
        QuestionKind::MultipleChoice => choices_grid(
            editor,
            ui,
            slide,
            saved,
            committed,
            structural,
            (true, true, true),
        ),
        QuestionKind::MultipleResponse => choices_grid(
            editor,
            ui,
            slide,
            saved,
            committed,
            structural,
            (false, true, true),
        ),
        QuestionKind::TrueFalse => choices_grid(
            editor,
            ui,
            slide,
            saved,
            committed,
            structural,
            (true, false, true),
        ),
        QuestionKind::Likert => choices_grid(
            editor,
            ui,
            slide,
            saved,
            committed,
            structural,
            (true, true, false),
        ),
        QuestionKind::Sequence => {
            question::show_sequence(editor, ui, slide, committed, structural, Some(&body_font));
        }
        QuestionKind::Matching => {
            question::show_pairs(editor, ui, slide, committed, structural, Some(&body_font));
        }
        QuestionKind::FillIn => {
            question::show_fill_in(editor, ui, slide, committed, structural, Some(&body_font));
        }
        QuestionKind::Numeric => question::show_numeric(editor, ui, slide, committed, structural),
        QuestionKind::WordBank => {
            question::show_word_bank(editor, ui, slide, committed, structural, Some(&body_font));
        }
        QuestionKind::Hotspot | QuestionKind::DragDrop | QuestionKind::Freeform => {
            ui.label(
                coursecraft_render::caption(crate::tl!(
                    "The answers of this kind are edited on the slide. Switch to Slide View."
                ))
                .color(p.text_secondary),
            );
        }
        QuestionKind::ShortAnswer | QuestionKind::Essay => {
            ui.label(
                coursecraft_render::caption(crate::tl!(
                    "Learners type their own answer. It is not graded."
                ))
                .color(p.text_secondary),
            );
        }
    }
}

/// Rows A, B, C… with the columns Correct, Choice text, Feedback layer (feedback by choice)
/// and Points (scoring by choice). The last argument is `(single, list_edit, marks)` as in
/// the Question panel.
fn choices_grid(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    saved: &coursecraft_course::Question,
    committed: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
    (single, list_edit, marks): (bool, bool, bool),
) {
    let by_choice =
        saved.feedback_mode() == FeedbackMode::ByChoice && saved.takes_choice_feedback();
    let with_points = saved.scoring == Scoring::PerAnswer
        && matches!(
            saved.kind,
            QuestionKind::MultipleChoice | QuestionKind::MultipleResponse | QuestionKind::TrueFalse
        );
    let count = editor.ui.question.choices.len();
    let mut swap: Option<(usize, usize)> = None;
    let mut remove: Option<usize> = None;

    let avail_w = ui.available_width();
    let gap = 10.0_f32;
    let col_count = 3
        + usize::from(marks)
        + usize::from(by_choice)
        + usize::from(with_points)
        + usize::from(list_edit);
    let mut layer_combo_w: f32 = if avail_w < 820.0 { 104.0 } else { 120.0 };
    if avail_w < 560.0 {
        layer_combo_w = 72.0;
    }
    let letter_w = 22.0_f32;
    let correct_w = if marks {
        label_width(ui, crate::tl!("Correct")).max(48.0)
    } else {
        0.0
    };
    let any_picture = saved.choices.iter().any(|c| c.picture.is_some());
    let any_by_object = saved.choices.iter().any(|c| c.object.is_some());
    let add_pic_w = button_width(ui, crate::tl!("Add picture…"));
    let picture_w = if any_picture {
        COMPACT_MEDIA_W.max(add_pic_w)
    } else if any_by_object {
        126.0_f32.max(add_pic_w)
    } else {
        add_pic_w.max(96.0)
    };
    let layer_w = if by_choice {
        if avail_w < 560.0 {
            layer_combo_w
        } else {
            layer_combo_w.max(label_width(ui, crate::tl!("Feedback layer")))
        }
    } else {
        0.0
    };
    let points_w = if with_points {
        if avail_w < 560.0 {
            56.0
        } else {
            label_width(ui, crate::tl!("Points")).max(74.0)
        }
    } else {
        0.0
    };
    let actions_w = if list_edit {
        coursecraft_render::CONTROL_COMPACT * 3.0 + ui.spacing().item_spacing.x * 2.0 + 4.0
    } else {
        0.0
    };
    let gaps_w = gap * col_count.saturating_sub(1) as f32;
    let other_w = letter_w + correct_w + picture_w + layer_w + points_w + actions_w + gaps_w + 16.0;
    // At a narrow width the text column shrinks below its usual floor so
    // the grid fits the form instead of clipping its right edge.
    let choice_text_w = if avail_w < 560.0 {
        (avail_w - other_w).max(48.0)
    } else {
        (avail_w - other_w).max(180.0)
    };

    let grid = egui::Grid::new("question_form_choices")
        .num_columns(col_count)
        .min_col_width(0.0)
        .spacing([gap, 6.0])
        .striped(true)
        .show(ui, |ui| {
            // Headers are kept to their column widths so a shrunk column's
            // header wraps instead of widening the grid past the form.
            ui.vertical(|ui| {
                ui.set_width(letter_w);
                ui.label("");
            });
            if marks {
                ui.vertical(|ui| {
                    ui.set_width(correct_w);
                    ui.label(RichText::new(crate::tl!("Correct")).strong());
                });
            }
            ui.vertical(|ui| {
                ui.set_width(choice_text_w);
                ui.label(RichText::new(crate::tl!("Choice text")).strong());
            });
            ui.vertical(|ui| {
                ui.set_width(picture_w);
                ui.label(RichText::new(crate::tl!("Picture")).strong());
            });
            if by_choice {
                ui.vertical(|ui| {
                    ui.set_width(layer_w);
                    ui.label(RichText::new(crate::tl!("Feedback layer")).strong());
                });
            }
            if with_points {
                ui.vertical(|ui| {
                    ui.set_width(points_w);
                    ui.label(RichText::new(crate::tl!("Points")).strong());
                });
            }
            if list_edit {
                ui.vertical(|ui| {
                    ui.set_width(actions_w);
                    ui.label("");
                });
            }
            ui.end_row();

            for idx in 0..count {
                let Some((cid, is_correct)) = editor
                    .ui
                    .question
                    .choices
                    .get(idx)
                    .map(|c| (c.id.clone(), c.correct))
                else {
                    continue;
                };
                ui.label(RichText::new(letter(idx)).strong());
                if marks {
                    let response = if single {
                        crate::widgets::radio(ui, is_correct, "")
                    } else {
                        let mut checked = is_correct;
                        // The only correct choice cannot be unchecked: a
                        // multiple response question needs at least one.
                        let sole_correct = is_correct
                            && editor
                                .ui
                                .question
                                .choices
                                .iter()
                                .filter(|c| c.correct)
                                .count()
                                == 1;
                        let r = if sole_correct {
                            crate::widgets::checkbox_enabled(
                                ui,
                                false,
                                &mut checked,
                                "",
                                crate::tl!("At least one choice must be correct"),
                            )
                        } else {
                            crate::widgets::checkbox(ui, &mut checked, "")
                        };
                        if r.changed()
                            && let Some(c) = editor.ui.question.choices.get_mut(idx)
                        {
                            c.correct = checked;
                            *committed = true;
                        }
                        r
                    }
                    .on_hover_text(crate::tl!("Mark as correct choice"));
                    if single && response.clicked() && !is_correct {
                        for (i, c) in editor.ui.question.choices.iter_mut().enumerate() {
                            c.correct = i == idx;
                        }
                        *committed = true;
                    }
                    editor
                        .ui
                        .question_form
                        .choice_correct_rects
                        .push(response.rect);
                }
                let mut text_rect = None;
                let locked = editor.ui.question.locked(&format!("choice/{cid}"));
                if let Some(c) = editor.ui.question.choices.get_mut(idx) {
                    let body_font = coursecraft_render::font::question_body_font(
                        ui.ctx(),
                        Some(&editor.session.course.theme),
                        14.0,
                    );
                    let r = ui
                        .vertical(|ui| {
                            ui.set_width(choice_text_w);
                            question::translatable(ui, locked, |ui| {
                                crate::widgets::text_field(
                                    ui,
                                    TextEdit::singleline(&mut c.text)
                                        .align(egui::Align2::LEFT_CENTER)
                                        .font(body_font)
                                        .desired_width(choice_text_w)
                                        .id_salt(("question_form_choice_text", &cid)),
                                )
                            })
                        })
                        .inner;
                    text_rect = Some(r.rect);
                    let current = c.text.clone();
                    if question::singleline_done(ui, &r)
                        && saved.choices.get(idx).map(|s| &s.text) != Some(&current)
                    {
                        *committed = true;
                    }
                }
                if let Some(rect) = text_rect {
                    editor.ui.question_form.choice_text_rects.push(rect);
                }
                picture_cell(editor, ui, slide, saved, idx, &cid, structural);
                if by_choice && let Some(c) = editor.ui.question.choices.get_mut(idx) {
                    form_combo(ui, ("question_form_choice_layer", &cid), layer_combo_w)
                        .truncate()
                        .selected_text(question::layer_label(slide, c.feedback_layer.as_deref()))
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(c.feedback_layer.is_none(), crate::tl!("(None)"))
                                .clicked()
                                && c.feedback_layer.is_some()
                            {
                                c.feedback_layer = None;
                                *committed = true;
                            }
                            for l in &slide.layers {
                                let on = c.feedback_layer.as_deref() == Some(&l.id);
                                if ui.selectable_label(on, &l.name).clicked() && !on {
                                    c.feedback_layer = Some(l.id.clone());
                                    *committed = true;
                                }
                            }
                        });
                }
                let mut points_rect = None;
                if with_points && let Some(c) = editor.ui.question.choices.get_mut(idx) {
                    let r = ui
                        .vertical(|ui| {
                            ui.set_width(points_w);
                            ui.add(
                                DragValue::new(&mut c.points)
                                    .speed(1.0)
                                    .range(-1000..=1000)
                                    .suffix(" pts"),
                            )
                        })
                        .inner
                        .on_hover_text(crate::tl!("Points for this answer"));
                    points_rect = Some(r.rect);
                    let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (r.drag_stopped() || r.lost_focus() || enter)
                        && saved.choices.get(idx).map(|s| s.points) != Some(c.points)
                    {
                        *committed = true;
                    }
                }
                if let Some(rect) = points_rect {
                    editor.ui.question_form.choice_points_rects.push(rect);
                }
                if list_edit {
                    ui.horizontal(|ui| {
                        if crate::widgets::icon_button_enabled_reason(
                            ui,
                            Icon::ArrowUp,
                            idx > 0,
                            crate::tl!("Move up"),
                            crate::tl!("Already first"),
                        )
                        .clicked()
                        {
                            swap = Some((idx, idx.saturating_sub(1)));
                        }
                        if crate::widgets::icon_button_enabled_reason(
                            ui,
                            Icon::ArrowDown,
                            idx + 1 < count,
                            crate::tl!("Move down"),
                            crate::tl!("Already last"),
                        )
                        .clicked()
                        {
                            swap = Some((idx, idx + 1));
                        }
                        if crate::widgets::icon_button_danger_reason(
                            ui,
                            Icon::Trash,
                            count > 2,
                            crate::tl!("Remove choice"),
                            crate::tl!("At least two choices are required"),
                        )
                        .clicked()
                        {
                            remove = Some(idx);
                        }
                    });
                }
                ui.end_row();
            }
        });
    editor.ui.question_form.choices_grid_rect = Some(grid.response.rect);

    if list_edit
        && (marks || count < 11)
        && crate::quiet_primary_button(ui, crate::tl!("+ Add choice")).clicked()
    {
        let id = question::next_choice_id(&editor.ui.question.choices);
        let first = editor.ui.question.choices.is_empty();
        editor.ui.question.choices.push(coursecraft_course::Choice {
            feedback_layer: None,
            picture: None,
            frame: None,
            object: None,
            id,
            text: String::new(),
            correct: marks && first,
            points: 0,
        });
        *committed = true;
    }
    if let Some((a, b)) = swap {
        editor.ui.question.choices.swap(a, b);
        *committed = true;
    }
    if let Some(idx) = remove
        && idx < editor.ui.question.choices.len()
    {
        editor.ui.question.choices.remove(idx);
        if marks
            && !editor.ui.question.choices.iter().any(|c| c.correct)
            && let Some(first) = editor.ui.question.choices.first_mut()
        {
            first.correct = true;
        }
        *committed = true;
    }
}

/// One row of the feedback grid.
struct FeedbackRow {
    label: String,
    layer: Option<String>,
    /// Which layer reference the row's picker edits: 0 correct, 1 incorrect, 2 try again.
    slot: Option<u8>,
    points: PointsCell,
    /// By choice: the choice's place in the question.
    choice: Option<usize>,
    /// By choice: the letters of the other choices that show the same layer.
    shared_with: String,
}

enum PointsCell {
    /// The question's points, edited here.
    Question,
    /// A number shown as is.
    Shown(String),
}

fn feedback_rows(saved: &coursecraft_course::Question) -> Vec<FeedbackRow> {
    let graded = !saved.is_survey();
    let per_answer = saved.scoring == Scoring::PerAnswer;
    let mut rows = Vec::new();
    match saved.feedback_mode() {
        FeedbackMode::None => {}
        FeedbackMode::ByQuestion => {
            rows.push(FeedbackRow {
                label: crate::tl!("Correct").to_string(),
                layer: saved.correct_layer.clone(),
                slot: Some(0),
                choice: None,
                shared_with: String::new(),
                points: if !graded {
                    PointsCell::Shown("—".into())
                } else if per_answer {
                    PointsCell::Shown(saved.max_points().to_string())
                } else {
                    PointsCell::Question
                },
            });
            rows.push(FeedbackRow {
                label: crate::tl!("Incorrect").to_string(),
                layer: saved.incorrect_layer.clone(),
                slot: Some(1),
                choice: None,
                shared_with: String::new(),
                points: PointsCell::Shown(if graded { "0" } else { "—" }.into()),
            });
        }
        FeedbackMode::ByChoice => {
            for (i, c) in saved.choices.iter().enumerate() {
                let value = if !graded {
                    "—".to_owned()
                } else if per_answer {
                    c.points.to_string()
                } else if c.correct {
                    saved.points.to_string()
                } else {
                    "0".to_owned()
                };
                rows.push(FeedbackRow {
                    label: letter(i),
                    layer: c.feedback_layer.clone(),
                    slot: None,
                    choice: Some(i),
                    shared_with: sharing(saved, i),
                    points: PointsCell::Shown(value),
                });
            }
        }
    }
    if saved.feedback_mode() != FeedbackMode::None
        && !saved.is_survey()
        && (saved.attempts != 1 || saved.try_again_layer.is_some())
    {
        rows.push(FeedbackRow {
            label: crate::tl!("Try again").to_string(),
            layer: saved.try_again_layer.clone(),
            slot: Some(2),
            choice: None,
            shared_with: String::new(),
            points: PointsCell::Shown("—".into()),
        });
    }
    rows
}

/// The letters of the other choices whose feedback is the same layer as choice `index`'s.
fn sharing(saved: &coursecraft_course::Question, index: usize) -> String {
    let Some(layer) = saved
        .choices
        .get(index)
        .and_then(|c| c.feedback_layer.as_deref())
    else {
        return String::new();
    };
    let letters: Vec<String> = saved
        .choices
        .iter()
        .enumerate()
        .filter(|(i, c)| *i != index && c.feedback_layer.as_deref() == Some(layer))
        .map(|(i, _)| letter(i))
        .collect();
    letters.join(", ")
}

/// Correct, Incorrect and Try again (or one row per choice) × Feedback text, Go to, Points.
fn feedback_grid(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    saved: &coursecraft_course::Question,
    committed: &mut bool,
    later: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let rows = feedback_rows(saved);
    if rows.is_empty() {
        ui.label(
            coursecraft_render::caption(crate::tl!(
                "No feedback is shown. Choose By question or By choice under Display."
            ))
            .color(p.text_secondary),
        );
        return;
    }
    let avail_w = ui.available_width();
    let gap = 10.0_f32;
    let mut combo_w: f32 = if avail_w < 820.0 { 104.0 } else { 120.0 };
    let add_btn_w = button_width(ui, crate::tl!("Add"))
        + ui.spacing().icon_spacing
        + crate::glyphs::CARET_WIDTH;
    let any_media = rows.iter().any(|row| {
        row.layer
            .as_deref()
            .is_some_and(|id| !question_media::listed_media(slide, Some(id)).is_empty())
    });
    let mut for_w = rows
        .iter()
        .map(|row| label_width(ui, &row.label))
        .fold(label_width(ui, crate::tl!("Feedback for")), f32::max)
        .max(64.0);
    let mut points_w = button_width(ui, crate::tl!("Points")).max(64.0);
    let media_w = if any_media {
        152.0_f32.max(add_btn_w)
    } else {
        add_btn_w
            .max(label_width(ui, crate::tl!("Media")))
            .max(48.0)
    };
    let gaps_w = gap * 5.0 + 16.0;
    let column_w = |for_w: f32, combo_w: f32, points_w: f32, ui: &Ui| {
        let layer_w = combo_w.max(label_width(ui, crate::tl!("Layer")));
        let goto_w = combo_w.max(label_width(ui, crate::tl!("Go to")));
        for_w + layer_w + media_w + goto_w + points_w + gaps_w
    };
    let mut feedback_text_w = avail_w - column_w(for_w, combo_w, points_w, ui);
    if feedback_text_w < 160.0 {
        // Narrow form: shrink the fixed columns (their labels wrap or
        // truncate) so the grid still fits instead of clipping its right
        // edge, keeping the feedback text as wide as the room left.
        combo_w = 72.0;
        for_w = for_w.min(72.0);
        points_w = points_w.min(56.0);
        feedback_text_w = (avail_w - column_w(for_w, combo_w, points_w, ui)).max(72.0);
    }
    let layer_w = combo_w.max(label_width(ui, crate::tl!("Layer")));
    let goto_w = combo_w.max(label_width(ui, crate::tl!("Go to")));

    if avail_w < 430.0 {
        // Too narrow for six columns: stack each row on its own lines
        // inside the form width (the pickers side by side, then the text,
        // then Media and Points).
        let inner_w = (avail_w - 16.0).max(120.0);
        let stacked_combo_w = ((inner_w - gap) / 2.0).clamp(72.0, 120.0);
        let block = ui.vertical(|ui| {
            for (n, row) in rows.iter().enumerate() {
                ui.label(RichText::new(row.label.clone()).strong());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(stacked_combo_w);
                        ui.label(crate::tl!("Layer"));
                        layer_cell(editor, ui, slide, row, n, stacked_combo_w, committed);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(stacked_combo_w);
                        ui.label(crate::tl!("Go to"));
                        goto_cell(editor, ui, slide, row, n, stacked_combo_w, later);
                    });
                });
                text_cell(editor, ui, row, n, inner_w, later);
                shared_note(editor, ui, row, inner_w);
                ui.horizontal(|ui| {
                    feedback_media_cell(editor, ui, slide, row, n, COMPACT_MEDIA_W, later);
                    ui.vertical(|ui| {
                        ui.label(crate::tl!("Points"));
                        feedback_points_cell(editor, ui, row, saved, committed, 96.0);
                    });
                });
                ui.add_space(8.0);
            }
        });
        editor.ui.question_form.feedback_grid_rect = Some(block.response.rect);
        return;
    }

    let grid = egui::Grid::new("question_form_feedback")
        .num_columns(6)
        .min_col_width(0.0)
        .spacing([gap, 6.0])
        .striped(true)
        .show(ui, |ui| {
            for (head, head_w) in [
                "Feedback for",
                "Layer",
                "Feedback text",
                "Media",
                "Go to",
                "Points",
            ]
            .iter()
            .zip([for_w, layer_w, feedback_text_w, media_w, goto_w, points_w])
            {
                ui.vertical(|ui| {
                    ui.set_width(head_w);
                    ui.label(RichText::new(crate::tl!(head)).strong());
                });
            }
            ui.end_row();
            for (n, row) in rows.iter().enumerate() {
                ui.vertical(|ui| {
                    ui.set_width(for_w);
                    ui.label(&row.label);
                });
                layer_cell(editor, ui, slide, row, n, combo_w, committed);
                ui.vertical(|ui| {
                    text_cell(editor, ui, row, n, feedback_text_w, later);
                    shared_note(editor, ui, row, feedback_text_w);
                });
                feedback_media_cell(editor, ui, slide, row, n, media_w, later);
                goto_cell(editor, ui, slide, row, n, combo_w, later);
                feedback_points_cell(editor, ui, row, saved, committed, points_w);
                ui.end_row();
            }
        });
    editor.ui.question_form.feedback_grid_rect = Some(grid.response.rect);
}

/// The Points cell of a feedback row, kept to `width` so a narrow grid's
/// last column stays inside the form.
fn feedback_points_cell(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    row: &FeedbackRow,
    saved: &coursecraft_course::Question,
    committed: &mut bool,
    width: f32,
) {
    match &row.points {
        PointsCell::Question => {
            ui.vertical(|ui| {
                ui.set_width(width);
                let r = ui.add(
                    DragValue::new(&mut editor.ui.question.points)
                        .speed(1.0)
                        .range(0..=1000)
                        .suffix(" pts"),
                );
                let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (r.drag_stopped() || r.lost_focus() || enter)
                    && editor.ui.question.points != saved.points
                {
                    *committed = true;
                }
            });
        }
        PointsCell::Shown(text) => {
            ui.label(text);
        }
    }
}

fn layer_cell(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    row: &FeedbackRow,
    n: usize,
    combo_w: f32,
    committed: &mut bool,
) {
    let Some(slot) = row.slot else {
        // By choice: the layer is picked in the choices grid.
        ui.label(question::layer_label(slide, row.layer.as_deref()));
        return;
    };
    let q = &mut editor.ui.question;
    let current = match slot {
        0 => &mut q.correct_layer,
        1 => &mut q.incorrect_layer,
        _ => &mut q.try_again_layer,
    };
    form_combo(ui, ("question_form_layer", n), combo_w)
        .truncate()
        .selected_text(question::layer_label(slide, current.as_deref()))
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(current.is_none(), crate::tl!("(None)"))
                .clicked()
                && current.is_some()
            {
                *current = None;
                *committed = true;
            }
            for l in &slide.layers {
                let on = current.as_deref() == Some(&l.id);
                if ui.selectable_label(on, &l.name).clicked() && !on {
                    *current = Some(l.id.clone());
                    *committed = true;
                }
            }
        });
}

fn text_cell(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    row: &FeedbackRow,
    n: usize,
    width: f32,
    later: &mut Vec<(&'static str, Json)>,
) {
    let slide_id = editor.ui.question.last_synced_slide.clone();
    let Some(layer) = row.layer.as_deref() else {
        ui.label("—");
        return;
    };
    let stored_text = editor
        .session
        .course
        .slide(&slide_id)
        .and_then(|s| s.layers.iter().find(|l| l.id == layer))
        .and_then(main_text)
        .map(|(_, t)| t);
    let stored_len = stored_text.as_ref().map_or(0, String::len);
    let translation = editor
        .ui
        .question_form
        .text_bufs
        .get(layer)
        .and_then(|(object, _)| editor.ui.question_form.translation("text", object));
    let locked = matches!(translation, Some(PropertyTranslation::NeedsMainLanguage));
    let Some((object, buf)) = editor.ui.question_form.text_bufs.get_mut(layer) else {
        ui.label("—")
            .on_hover_text(crate::tl!("This layer has no text box"));
        return;
    };
    let width = width.max(40.0);
    let overlong = stored_len > FEEDBACK_MAX_BYTES;
    let field_height = feedback_field_height(ui, buf, width);
    let p = coursecraft_render::palette(ui.ctx());
    // A Grid initially sizes this column to its short header. Reserve the
    // computed width so feedback text uses the available room. The field
    // sits in its own scroll area capped to a few rows, so a very long
    // feedback scrolls inside the field instead of growing the form.
    let (r, visible_rect) = ui
        .vertical(|ui| {
            ui.set_width(width);
            let mut draft = FeedbackBuffer(std::mem::take(buf));
            let out = ScrollArea::vertical()
                .id_salt(("question_form_feedback_scroll", n, layer))
                .max_width(width)
                .max_height(field_height)
                .min_scrolled_height(field_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(width);
                    question::translatable(ui, locked, |ui| {
                        crate::widgets::text_field(
                            ui,
                            TextEdit::multiline(&mut draft)
                                .desired_rows(1)
                                .desired_width(width)
                                .id_salt(("question_form_feedback_text", n, layer)),
                        )
                    })
                });
            *buf = draft.0;
            if overlong {
                ui.add(egui::Label::new(coursecraft_render::caption(crate::tl!(
                    "Only the beginning is shown. Editing this feedback replaces the original with up to 4096 bytes."
                )).color(p.warning)).wrap());
            }
            (out.inner, out.inner_rect)
        })
        .inner;
    let (object, text) = (object.clone(), buf.clone());
    if translation.is_some() {
        if r.lost_focus() {
            PropertyLanguage::flush_field(translation, &text, later);
        }
    } else if r.lost_focus()
        && stored_text.as_deref().map(feedback_draft) != Some(text.as_str())
        && !later.iter().any(|(command, params)| {
            *command == "text.set"
                && params.get("object").and_then(Json::as_str) == Some(object.as_str())
        })
    {
        later.push((
            "text.set",
            json!({ "slide": slide_id, "object": object, "text": text }),
        ));
    }
    editor
        .ui
        .question_form
        .feedback_text_rects
        .push(visible_rect);
}

fn goto_cell(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    row: &FeedbackRow,
    n: usize,
    combo_w: f32,
    later: &mut Vec<(&'static str, Json)>,
) {
    let Some(layer) = row
        .layer
        .as_deref()
        .and_then(|id| slide.layers.iter().find(|l| l.id == id))
    else {
        ui.label("—");
        return;
    };
    let current = jump_of(layer);
    let shown = current.map_or_else(
        || crate::tl!("Stay on slide").to_string(),
        |(_, _, target)| target_label(editor, target),
    );
    let mut choice: Option<Option<SlideTarget>> = None;
    form_combo(ui, ("question_form_goto", n), combo_w)
        .truncate()
        .selected_text(shown)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(current.is_none(), crate::tl!("Stay on slide"))
                .clicked()
            {
                choice = Some(None);
            }
            let mut options = vec![SlideTarget::Next, SlideTarget::Previous];
            options.extend(
                editor
                    .session
                    .course
                    .slides()
                    .map(|s| SlideTarget::Id(s.id.clone())),
            );
            for target in options {
                let on = current.is_some_and(|(_, _, t)| *t == target);
                if ui
                    .selectable_label(on, target_label(editor, &target))
                    .clicked()
                {
                    choice = Some(Some(target));
                }
            }
        })
        .response
        .on_hover_text(crate::tl!(
            "Where the course goes when this feedback has finished"
        ));
    let Some(choice) = choice else {
        return;
    };
    let slide_id = slide.id.clone();
    match (choice, current) {
        (None, Some((index, _, _))) => later.push((
            "trigger.delete",
            json!({ "slide": slide_id, "layer": layer.id, "index": index }),
        )),
        (Some(target), Some((index, old, _))) => {
            if jump_of(layer).is_some_and(|(_, _, t)| *t != target) {
                let mut trigger = old.clone();
                trigger.action = Action::JumpToSlide { target };
                later.push((
                    "trigger.update",
                    json!({ "slide": slide_id, "layer": layer.id, "index": index, "trigger": trigger }),
                ));
            }
        }
        (Some(target), None) => {
            let trigger = Trigger {
                action: Action::JumpToSlide { target },
                when: Event::TimelineEnds {
                    layer: Some(layer.id.clone()),
                },
                condition: None,
                disabled: false,
            };
            later.push((
                "trigger.add",
                json!({ "slide": slide_id, "layer": layer.id, "trigger": trigger }),
            ));
        }
        (None, None) => {}
    }
}

/// Display and Scoring controls: Feedback, Shuffle, Attempts, Score, Points, Practice.
fn settings(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    saved: &coursecraft_course::Question,
    committed: &mut bool,
    mode_change: &mut Option<FeedbackMode>,
) {
    let slide = editor.ui.question.cached_slide.clone();
    let Some(slide) = slide else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(crate::tl!("Feedback"));
        let now = saved.feedback_mode();
        crate::widgets::styled_combo(ui, "question_form_feedback_mode", 120.0)
            .truncate()
            .selected_text(crate::tl!(feedback_mode_label(now)))
            .show_ui(ui, |ui| {
                let mut modes = vec![FeedbackMode::ByQuestion];
                if saved.takes_choice_feedback() {
                    modes.push(FeedbackMode::ByChoice);
                }
                modes.push(FeedbackMode::None);
                for mode in modes {
                    if ui
                        .selectable_label(mode == now, crate::tl!(feedback_mode_label(mode)))
                        .clicked()
                        && mode != now
                    {
                        *mode_change = Some(mode);
                    }
                }
            });
        ui.add_space(12.0);
        question::shuffle_ui(editor, ui, committed);
        ui.add_space(12.0);
        question::attempts_ui(editor, ui, &slide, committed);
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if saved.is_survey() {
            ui.label(crate::tl!("Not graded"));
        } else {
            question::points_ui(editor, ui, &slide, committed);
            ui.add_space(12.0);
            score_combo(editor, ui, committed);
            ui.add_space(12.0);
            question::practice_ui(editor, ui, committed);
            ui.add_space(12.0);
        }
        crate::quiz_ui::question_options_ui(editor, ui, &slide, committed);
    });
}

/// Score By question / By choice / Partial credit, for the kinds that offer them.
fn score_combo(editor: &mut crate::Editor, ui: &mut Ui, committed: &mut bool) {
    let options = question::scoring_options(editor.ui.question.kind);
    if options.is_empty() {
        return;
    }
    ui.label(crate::tl!("Score"));
    let current = editor.ui.question.scoring;
    crate::widgets::styled_combo(ui, "question_form_score", 120.0)
        .truncate()
        .selected_text(crate::tl!(score_mode_label(current)))
        .show_ui(ui, |ui| {
            for &scoring in options {
                if ui
                    .selectable_label(scoring == current, crate::tl!(score_mode_label(scoring)))
                    .clicked()
                    && scoring != current
                {
                    let mut q = editor.ui.question.to_question();
                    q.set_scoring(scoring);
                    editor.ui.question.scoring = q.scoring;
                    editor.ui.question.choices = q.choices;
                    *committed = true;
                }
            }
        });
}

/// The file name part of a media path.
fn file_name(src: &str) -> &str {
    src.rsplit('/').next().unwrap_or(src)
}

/// The `kind` of object `id` with its picture's alt text replaced, for `object.update`.
fn kind_with_alt(slide: &Slide, id: &str, alt: &str) -> Option<Json> {
    let (object, _) = slide.object(id)?;
    Some(crate::properties::patch_object_kind(&object.kind, |map| {
        map.insert("alt".into(), json!(alt));
    }))
}

/// The Insert › Media ▾ (Picture, Video) and Audio ▾ menus of `layer` (`None`: the base
/// layer) and the list of what is already there.
fn insert_menus(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    layer: Option<&str>,
    feedback: bool,
) {
    let slide_id = slide.id.clone();
    let mut pick: Option<PickKind> = None;
    no_wrap_scope(ui, |ui| {
        if feedback {
            let r = ui
                .menu_button((crate::tl!("Add"), crate::glyphs::caret()), |ui| {
                    if ui.button(crate::tl!("Picture…")).clicked() {
                        pick = Some(PickKind::Picture);
                        ui.close();
                    }
                    if ui.button(crate::tl!("Audio clip…")).clicked() {
                        pick = Some(PickKind::Audio);
                        ui.close();
                    }
                })
                .response
                .on_hover_text(crate::tl!(
                    "Add a picture or an audio clip to this feedback layer"
                ));
            editor
                .ui
                .question_form
                .feedback_media_menu_rects
                .push(r.rect);
        } else {
            let media = ui
                .menu_button((crate::tl!("Media"), crate::glyphs::caret()), |ui| {
                    if ui.button(crate::tl!("Picture…")).clicked() {
                        pick = Some(PickKind::Picture);
                        ui.close();
                    }
                    if ui.button(crate::tl!("Video…")).clicked() {
                        pick = Some(PickKind::Video);
                        ui.close();
                    }
                })
                .response
                .on_hover_text(crate::tl!("Add a picture or a video to the question slide"));
            editor.ui.question_form.media_menu_rect = Some(media.rect);
            let audio = ui
                .menu_button((crate::tl!("Audio"), crate::glyphs::caret()), |ui| {
                    if ui.button(crate::tl!("Audio clip…")).clicked() {
                        pick = Some(PickKind::Audio);
                        ui.close();
                    }
                })
                .response
                .on_hover_text(crate::tl!(
                    "Add an audio clip that plays when the question slide shows"
                ));
            editor.ui.question_form.audio_menu_rect = Some(audio.rect);
        }
    });
    if let Some(kind) = pick {
        question_media::pick_media(editor, &slide_id, layer, kind);
    }
}

/// The pictures, videos and audio clips of `layer`, each with a Remove button and, for a
/// picture, an alt text field. Edits are `object.update` and `object.delete`.
fn media_list(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    layer: Option<&str>,
    row_index: Option<usize>,
    later: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let feedback = layer.is_some();
    for item in question_media::listed_media(slide, layer) {
        let kind = match item.kind {
            ListedKind::Picture => crate::tl!("Picture"),
            ListedKind::Video => crate::tl!("Video"),
            ListedKind::Audio => crate::tl!("Audio"),
        };
        if feedback {
            ui.vertical(|ui| {
                ui.set_width(COMPACT_MEDIA_W);
                let removed_out = ui.horizontal(|ui| {
                    let label_max_w = (COMPACT_MEDIA_W
                        - coursecraft_render::CONTROL_COMPACT
                        - ui.spacing().item_spacing.x)
                        .max(40.0);
                    let mut job = egui::text::LayoutJob::default();
                    let body_font = egui::TextStyle::Body.resolve(ui.style());
                    job.append(
                        kind,
                        0.0,
                        egui::TextFormat::simple(body_font.clone(), p.text),
                    );
                    job.append(
                        &format!(" {}", file_name(&item.src)),
                        0.0,
                        egui::TextFormat::simple(body_font, p.text_secondary),
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(label_max_w, coursecraft_render::CONTROL_COMPACT),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.add(egui::Label::new(job).truncate())
                                .on_hover_text(&item.src);
                        },
                    );
                    let mut removed = false;
                    let remove = crate::widgets::icon_button_danger_reason(
                        ui,
                        Icon::Trash,
                        true,
                        crate::tl!("Remove"),
                        "",
                    );
                    editor
                        .ui
                        .question_form
                        .feedback_media_remove_rects
                        .push(remove.rect);
                    if remove.clicked() {
                        removed = true;
                        later.push((
                            "object.delete",
                            json!({ "slide": slide.id, "object": item.id }),
                        ));
                    }
                    removed
                });
                let removed = removed_out.inner;
                if item.alt.is_some() {
                    let translation = editor.ui.question_form.translation("alt", &item.id);
                    let locked =
                        matches!(translation, Some(PropertyTranslation::NeedsMainLanguage));
                    let buf = editor
                        .ui
                        .question_form
                        .media_alt_bufs
                        .entry(item.id.clone())
                        .or_default();
                    let r = ui
                        .vertical(|ui| {
                            ui.set_width(COMPACT_MEDIA_W);
                            question::translatable(ui, locked, |ui| {
                                crate::widgets::text_field(
                                    ui,
                                    TextEdit::singleline(buf)
                                        .align(egui::Align2::LEFT_CENTER)
                                        .hint_text(crate::tl!("Alt text"))
                                        .desired_width(COMPACT_MEDIA_W)
                                        .id_salt(match row_index {
                                            Some(n) => {
                                                ("question_form_media_alt", n, item.id.clone())
                                            }
                                            None => (
                                                "question_form_media_alt",
                                                usize::MAX,
                                                item.id.clone(),
                                            ),
                                        }),
                                )
                            })
                        })
                        .inner;
                    let text = buf.clone();
                    editor
                        .ui
                        .question_form
                        .feedback_media_alt_rects
                        .push(r.rect);
                    if !removed {
                        if translation.is_some() {
                            if question::singleline_done(ui, &r) {
                                PropertyLanguage::flush_field(translation, &text, later);
                            }
                        } else if question::singleline_done(ui, &r)
                            && item.alt.as_deref() != Some(text.as_str())
                            && let Some(kind) = kind_with_alt(slide, &item.id, &text)
                        {
                            later.push((
                                "object.update",
                                json!({ "slide": slide.id, "object": item.id, "kind": kind }),
                            ));
                        }
                    }
                }
            });
        } else {
            ui.horizontal(|ui| {
                ui.label(kind);
                ui.label(RichText::new(file_name(&item.src)).color(p.text_secondary))
                    .on_hover_text(&item.src);
                if item.alt.is_some() {
                    let alt_w = (ui.available_width() - 40.0).max(180.0);
                    let translation = editor.ui.question_form.translation("alt", &item.id);
                    let locked =
                        matches!(translation, Some(PropertyTranslation::NeedsMainLanguage));
                    let buf = editor
                        .ui
                        .question_form
                        .media_alt_bufs
                        .entry(item.id.clone())
                        .or_default();
                    let r = question::translatable(ui, locked, |ui| {
                        crate::widgets::text_field(
                            ui,
                            TextEdit::singleline(buf)
                                .align(egui::Align2::LEFT_CENTER)
                                .hint_text(crate::tl!("Alt text"))
                                .desired_width(alt_w)
                                .id_salt(match row_index {
                                    Some(n) => ("question_form_media_alt", n, item.id.clone()),
                                    None => {
                                        ("question_form_media_alt", usize::MAX, item.id.clone())
                                    }
                                }),
                        )
                    });
                    let text = buf.clone();
                    editor.ui.question_form.media_alt_rects.push(r.rect);
                    if translation.is_some() {
                        if question::singleline_done(ui, &r) {
                            PropertyLanguage::flush_field(translation, &text, later);
                        }
                    } else if question::singleline_done(ui, &r)
                        && item.alt.as_deref() != Some(text.as_str())
                        && let Some(kind) = kind_with_alt(slide, &item.id, &text)
                    {
                        later.push((
                            "object.update",
                            json!({ "slide": slide.id, "object": item.id, "kind": kind }),
                        ));
                    }
                }
                let remove = crate::widgets::icon_button_danger_reason(
                    ui,
                    Icon::Trash,
                    true,
                    crate::tl!("Remove"),
                    "",
                );
                editor.ui.question_form.media_remove_rects.push(remove.rect);
                if remove.clicked() {
                    later.push((
                        "object.delete",
                        json!({ "slide": slide.id, "object": item.id }),
                    ));
                }
            });
        }
    }
}

/// Media on the question itself: Insert › Media ▾ and Audio ▾, and what the base layer has.
fn question_media_section(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    later: &mut Vec<(&'static str, Json)>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(crate::tl!("Insert")).strong());
        insert_menus(editor, ui, slide, None, false);
    });
    media_list(editor, ui, slide, None, None, later);
}

/// The Media cell of a feedback row: the layer's pictures and audio clips and an Add menu.
fn feedback_media_cell(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    row: &FeedbackRow,
    n: usize,
    width: f32,
    later: &mut Vec<(&'static str, Json)>,
) {
    let Some(layer) = row
        .layer
        .as_deref()
        .filter(|id| slide.layers.iter().any(|l| l.id == *id))
    else {
        ui.label("—");
        return;
    };
    ui.vertical(|ui| {
        ui.set_width(width);
        media_list(editor, ui, slide, Some(layer), Some(n), later);
        insert_menus(editor, ui, slide, Some(layer), true);
    });
}

/// The Picture cell of an answer: Add picture, or the picture's file, alt text and Remove.
fn picture_cell(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    saved: &coursecraft_course::Question,
    idx: usize,
    cid: &str,
    structural: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let choice = saved.choices.get(idx);
    let picture = choice.and_then(|c| c.picture.clone());
    let by_object = choice.is_some_and(|c| c.object.is_some());
    let drawn_label = choice
        .and_then(|c| c.object.as_deref())
        .and_then(|id| slide.object(id))
        .map_or("Drawn by an object", |(o, _)| match &o.kind {
            ObjectKind::Button { .. } => "Drawn by a button",
            ObjectKind::Text { .. } => "Drawn by a text box",
            _ => "Drawn by an object",
        });
    let Some(picture) = picture else {
        no_wrap_scope(ui, |ui| {
            if by_object {
                ui.label(coursecraft_render::caption(crate::tl!(drawn_label)).color(p.text_secondary))
                .on_hover_text(crate::tl!(
                    "A picture is not shown for an answer drawn by an object on the slide. Reset the layout to add one."
                ));
            } else {
                let r = ui
                    .button(crate::tl!("Add picture…"))
                    .on_hover_text(crate::tl!("Show a picture with this answer"));
                editor
                    .ui
                    .question_form
                    .choice_picture_add_rects
                    .push(r.rect);
                if r.clicked() {
                    question::flush_pending_edits(editor);
                    question_media::pick_choice_picture(editor, &slide.id, cid);
                }
            }
        });
        return;
    };
    ui.vertical(|ui| {
        ui.set_width(COMPACT_MEDIA_W);
        ui.horizontal(|ui| {
            let label_max_w = (COMPACT_MEDIA_W
                - coursecraft_render::CONTROL_COMPACT
                - ui.spacing().item_spacing.x)
                .max(40.0);
            ui.allocate_ui_with_layout(
                egui::vec2(label_max_w, coursecraft_render::CONTROL_COMPACT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(file_name(&picture.src)).color(p.text_secondary),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&picture.src);
                },
            );
            let remove = crate::widgets::icon_button_danger_reason(
                ui,
                Icon::Trash,
                true,
                crate::tl!("Remove picture"),
                "",
            );
            editor
                .ui
                .question_form
                .choice_picture_remove_rects
                .push(remove.rect);
            if remove.clicked() {
                structural.push((
                    "question.set_choice_picture",
                    json!({ "slide": slide.id, "choice": cid, "src": null }),
                ));
            }
        });
        let translation = editor
            .ui
            .question
            .translation(&format!("choice/{cid}/picture/alt"));
        let locked = matches!(translation, Some(PropertyTranslation::NeedsMainLanguage));
        let buf = editor
            .ui
            .question_form
            .choice_alt_bufs
            .entry(cid.to_owned())
            .or_default();
        let r = ui
            .vertical(|ui| {
                ui.set_width(COMPACT_MEDIA_W);
                question::translatable(ui, locked, |ui| {
                    crate::widgets::text_field(
                        ui,
                        TextEdit::singleline(buf)
                            .align(egui::Align2::LEFT_CENTER)
                            .hint_text(crate::tl!("Alt text"))
                            .desired_width(COMPACT_MEDIA_W)
                            .id_salt(("question_form_choice_alt", cid)),
                    )
                })
            })
            .inner;
        let alt = buf.clone();
        editor
            .ui
            .question_form
            .choice_picture_alt_rects
            .push(r.rect);
        if translation.is_some() {
            if question::singleline_done(ui, &r) {
                PropertyLanguage::flush_field(translation, &alt, structural);
            }
        } else if question::singleline_done(ui, &r) && alt != picture.alt {
            structural.push((
                "question.set_choice_picture",
                json!({ "slide": slide.id, "choice": cid, "src": picture.src, "alt": alt }),
            ));
        }
        if by_object {
            ui.label(
                coursecraft_render::caption(crate::tl!(
                    "Not shown: an object on the slide draws this answer"
                ))
                .color(p.warning),
            );
        }
    });
}
