//! Translate a course with AI, filling the XLIFF the importer already owns.
//!
//! The course is never changed from here. A run asks the endpoint for batches
//! of strings, the author reviews and edits them, and `Apply` builds an XLIFF
//! that goes through `course.import_xliff`, so the checks, the report and
//! the single undo step are the importer's.

use crate::dialog::{Action, Actions, Dialog, Form};
use std::collections::BTreeMap;

use coursecraft_ai::{
    AiError, ChatReply, TranslationOutcome, UnitIn, batch_units, parse_translations,
    translate_request, translation_problem,
};
use coursecraft_course::{Course, is_language_tag_valid, language_own_name, same_language_tag};
use coursecraft_format::languages::TextState;
use coursecraft_format::xliff::{fill_xliff, translation_units};
use coursecraft_render::{CONTROL_COMPACT, SIZE_BODY, SIZE_SMALL, palette};
use egui::{Button, Id, Key, Label, Modifiers, RichText, ScrollArea, TextEdit, Ui, vec2};

use crate::languages::TranslationsCategory;
use crate::{AiPurpose, Editor, EditorRequest};

/// Common target languages offered by the dropdown.
pub const COMMON_LANGUAGES: &[(&str, &str)] = &[
    ("French", "fr"),
    ("Spanish", "es"),
    ("German", "de"),
    ("Portuguese (Brazil)", "pt-BR"),
    ("Italian", "it"),
    ("Dutch", "nl"),
];

/// Fixed height of one review row, so a few thousand rows stay cheap.
pub const ROW_HEIGHT: f32 = 86.0;

/// One review row: a source string, its editable target and any problem.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TranslateRow {
    /// XLIFF unit id.
    pub id: String,
    /// Human-readable place in the course.
    pub location: String,
    /// Source text with formatting markers.
    pub source: String,
    /// The author's or model's target text.
    pub target: String,
    /// Why the model did not supply a usable target, if it did not.
    pub failure: Option<String>,
    /// The current problem with `target`, recomputed as it is edited.
    pub problem: Option<String>,
}

/// One batch in flight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTranslate {
    /// Zero-based batch position in the run.
    pub batch: usize,
    /// Units sent, in order.
    pub units: Vec<UnitIn>,
    /// Whether this batch has already used its one retry.
    pub retried: bool,
}

/// What the author wants while there are translations not applied yet. It
/// waits for their answer: the translations would be lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leaving {
    Close,
    TranslateAgain,
}

/// Transient state for Translate with AI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslateState {
    /// Whether the window is open.
    pub open: bool,
    /// Target BCP 47 tag, as it stands in its field.
    pub target_language: String,
    /// The language the units and rows are for. The field can hold half a tag
    /// while it is typed; a run goes on in this one.
    pub made_for: String,
    /// Opened from the Translations window, for this language of the course.
    /// It is not typed, and closing goes back to that window.
    pub(crate) from_translations: bool,
    /// The further language of the course the texts go into; `None` when they
    /// replace the main texts. It can go while the window is open.
    pub(crate) language: Option<String>,
    /// Send the texts the language already has a translation of too.
    pub(crate) with_finished: bool,
    /// The course revision the units were collected at.
    units_revision: u64,
    /// The language has texts, all of them translated.
    all_translated: bool,
    /// Asked before the translations are lost.
    leaving: Option<Leaving>,
    /// What the next run sends, for the consent count.
    pub units: Vec<UnitIn>,
    /// Review rows, filled when a run starts.
    pub rows: Vec<TranslateRow>,
    /// Batches not started yet.
    pub queue: Vec<Vec<UnitIn>>,
    /// The batch in flight.
    pub pending: Option<PendingTranslate>,
    /// Number of batches in the run.
    pub total_batches: usize,
    /// One-based number the next batch will use.
    pub next_batch: usize,
    /// Whether a run is active.
    pub running: bool,
    /// Course revision when the run started.
    pub revision: u64,
    /// Editor course epoch when the run started.
    pub course_epoch: u64,
    /// True when the course changed after the run started.
    pub changed: bool,
    /// Show only rows that need attention.
    pub only_attention: bool,
    /// A line shown above the table (apply or save problems).
    pub notice: Option<String>,
}

impl Default for TranslateState {
    fn default() -> Self {
        Self {
            open: false,
            target_language: "fr".to_string(),
            made_for: "fr".to_string(),
            from_translations: false,
            language: None,
            with_finished: false,
            units_revision: 0,
            all_translated: false,
            leaving: None,
            units: Vec::new(),
            rows: Vec::new(),
            queue: Vec::new(),
            pending: None,
            total_batches: 0,
            next_batch: 0,
            running: false,
            revision: 0,
            course_epoch: 0,
            changed: false,
            only_attention: false,
            notice: None,
        }
    }
}

impl TranslateState {
    /// True while a run is active.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.running
    }

    /// A run is active, or its rows are not applied yet.
    fn is_busy(&self) -> bool {
        self.open && (self.running || !self.rows.is_empty())
    }

    /// True when the dialog has unapplied translation rows waiting to be applied.
    #[must_use]
    pub(crate) fn has_unapplied_work(&self) -> bool {
        self.rows.iter().any(|row| !row.target.trim().is_empty())
    }
}

impl Editor {
    /// Open Translate with AI and collect how many strings the course has.
    pub fn open_translate_dialog(&mut self) {
        if self.ui.translate.running {
            self.ui.translate.open = true;
            return;
        }
        let target = if is_language_tag_valid(self.ui.translate.target_language.trim()) {
            self.ui.translate.target_language.trim().to_string()
        } else {
            "fr".to_string()
        };
        let language = known_language(&self.session.course, &target);
        self.ui.translate = TranslateState {
            open: true,
            made_for: target.clone(),
            target_language: target,
            language,
            revision: self.session.revision,
            course_epoch: self.course_epoch,
            ..TranslateState::default()
        };
        collect_units(self);
    }

    /// Open Translate with AI for a further language of the course. Closing it
    /// goes back to the texts of that language in the Translations window. Rows
    /// not applied yet stay, and keep another language out.
    pub(crate) fn translate_language_with_ai(&mut self, tag: &str) {
        if busy_with_another(self, tag).is_some() {
            return;
        }
        let state = &mut self.ui.translate;
        tag.clone_into(&mut state.target_language);
        if !state.is_busy() {
            self.open_translate_dialog();
        }
        self.ui.translate.from_translations = true;
    }

    /// Start a translation run for every text the window counts.
    pub fn start_translation(&mut self) -> bool {
        if self.ui.translate.running {
            return false;
        }
        let target = self.ui.translate.target_language.trim().to_string();
        if !is_language_tag_valid(&target) {
            self.ui.translate.notice =
                Some(crate::tl!("Use a tag such as fr, en-GB or pt-BR.").to_string());
            return false;
        }
        if !same_language_tag(&target, &self.ui.translate.made_for) {
            self.ui.translate.language = known_language(&self.session.course, &target);
        }
        if language_is_gone(self) {
            return false;
        }
        collect_units(self);
        let units = self.ui.translate.units.clone();
        if units.is_empty() {
            self.ui.translate.rows.clear();
            self.ui.translate.notice = Some(nothing_to_send(self).to_owned());
            return false;
        }
        let rows: Vec<TranslateRow> = units
            .iter()
            .map(|unit| TranslateRow {
                id: unit.id.clone(),
                location: unit_location(&self.session.course, &unit.id),
                source: unit.text.clone(),
                target: String::new(),
                failure: None,
                problem: Some(crate::tl!("No translation yet.").to_string()),
            })
            .collect();
        let queue = batch_units(&units);
        let total = queue.len();
        let course_epoch = self.course_epoch;
        let state = &mut self.ui.translate;
        state.made_for.clone_from(&target);
        state.target_language = target;
        state.rows = rows;
        state.queue = queue;
        state.pending = None;
        state.total_batches = total;
        state.next_batch = 0;
        state.running = true;
        state.revision = self.session.revision;
        state.course_epoch = course_epoch;
        state.changed = false;
        state.notice = None;
        start_next(self);
        true
    }
}

/// Hand a finished translation request to the window.
pub fn set_result(editor: &mut Editor, batch: usize, result: Result<ChatReply, String>) {
    let Some(pending) = editor.ui.translate.pending.clone() else {
        return;
    };
    if !editor.ui.translate.is_running()
        || editor.ui.translate.course_epoch != editor.course_epoch
        || pending.batch != batch
    {
        return;
    }
    editor.ui.translate.pending = None;
    match result {
        Ok(reply) => {
            let parsed = parse_translations(&reply.text, &pending.units);
            let usable = parsed.translated() > 0;
            if !usable && !pending.retried && !reply.truncated {
                retry_batch(editor, pending);
                return;
            }
            apply_batch(editor, parsed, reply.truncated);
            start_next(editor);
        }
        Err(message) => {
            if message == AiError::RejectedKey.to_string() {
                mark_batch_failed(editor, &pending, message);
                editor.ui.translate.queue.clear();
                editor.ui.translate.running = false;
                editor.ui.translate.pending = None;
                return;
            }
            if !pending.retried {
                retry_batch(editor, pending);
                return;
            }
            mark_batch_failed(editor, &pending, message);
            start_next(editor);
        }
    }
}

/// Forget a late answer after Cancel.
pub fn set_cancelled(editor: &mut Editor, batch: usize) {
    if editor
        .ui
        .translate
        .pending
        .as_ref()
        .is_some_and(|pending| pending.batch == batch)
    {
        editor.ui.translate.pending = None;
        editor.ui.translate.running = false;
    }
}

/// Escape closes the window, cancelling any run first.
pub fn consume_escape(editor: &mut Editor, ctx: &egui::Context) {
    // The question before closing takes the key itself.
    if !editor.ui.translate.open
        || editor.ui.translate.leaving.is_some()
        || egui::Popup::is_any_open(ctx)
    {
        return;
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        leave(editor, Leaving::Close);
    }
}

/// How many rows have a translation. Applying them closes the window, so these
/// are not applied.
fn unapplied(editor: &Editor) -> usize {
    let rows = &editor.ui.translate.rows;
    rows.iter()
        .filter(|row| !row.target.trim().is_empty())
        .count()
}

/// Close the window or translate again, asking first when that loses
/// translations.
fn leave(editor: &mut Editor, how: Leaving) {
    if unapplied(editor) > 0 {
        editor.ui.translate.leaving = Some(how);
    } else {
        leave_now(editor, how);
    }
}

fn leave_now(editor: &mut Editor, how: Leaving) {
    match how {
        Leaving::Close => {
            if editor.ui.translate.running {
                cancel_run(editor);
            }
            close(editor);
        }
        Leaving::TranslateAgain => {
            editor.start_translation();
        }
    }
}

/// Ask before translations that are not applied are lost.
fn ask_before_leaving(editor: &mut Editor, ctx: &egui::Context) {
    let Some(how) = editor.ui.translate.leaving else {
        return;
    };
    let count = unapplied(editor);
    let (question, lose) = match how {
        Leaving::Close => (
            crate::i18n::trn_count(
                count,
                "{n} translation is not applied. Close and lose it?",
                "{n} translations are not applied. Close and lose them?",
            ),
            crate::tl!("Close and lose"),
        ),
        Leaving::TranslateAgain => (
            crate::i18n::trn_count(
                count,
                "{n} translation is not applied. Translate again and lose it?",
                "{n} translations are not applied. Translate again and lose them?",
            ),
            crate::tl!("Translate and lose"),
        ),
    };
    let answer = crate::dialog::confirm_blocking(
        ctx,
        Id::unique("lose_ai_translations"),
        crate::tl!("Translations not applied"),
        &question,
        Actions::new()
            .cancel(crate::tl!("Keep editing"))
            .danger(lose),
    );
    if let Some(answer) = answer {
        editor.ui.translate.leaving = None;
        if answer == Action::Primary {
            leave_now(editor, how);
        }
    }
}

fn known_language(course: &Course, tag: &str) -> Option<String> {
    course
        .course_language(tag)
        .map(|language| language.tag.clone())
}

/// The course lost the language the window works on. Its texts must not go
/// into the main language instead.
fn language_is_gone(editor: &Editor) -> bool {
    editor
        .ui
        .translate
        .language
        .as_deref()
        .is_some_and(|tag| editor.session.course.course_language(tag).is_none())
}

/// Why Translate with AI cannot open for `tag` now: it works on another
/// language, and its rows would be lost.
pub(crate) fn busy_with_another(editor: &Editor, tag: &str) -> Option<String> {
    let state = &editor.ui.translate;
    if !state.is_busy() || same_language_tag(&state.made_for, tag) {
        return None;
    }
    let name = editor
        .session
        .course
        .course_language(&state.made_for)
        .map(|language| language.display_name())
        .or_else(|| language_own_name(&state.made_for))
        .unwrap_or(&state.made_for);
    Some(crate::i18n::translate_with(
        "Apply or close the AI translation into {language} first",
        &[("language", name)],
    ))
}

/// Collect what the next run sends. For a language of the course these are the
/// texts it shows the main language for, and the finished ones when asked for;
/// a label the player already has in that language is never one of them.
fn collect_units(editor: &mut Editor) {
    let course = &editor.session.course;
    let revision = editor.session.revision;
    let languages = &mut editor.ui.course.languages;
    let state = &mut editor.ui.course.translate;
    let texts = state
        .language
        .as_deref()
        .map(|tag| languages.texts(course, revision, tag));
    state.all_translated = texts.as_ref().is_some_and(|texts| {
        !texts.is_empty() && texts.iter().all(|text| text.state == TextState::Translated)
    });
    state.units = match texts {
        Some(texts) => texts
            .iter()
            .filter(|text| state.with_finished || text.state != TextState::Translated)
            .map(|text| UnitIn {
                id: text.id.clone(),
                text: text.source.clone(),
            })
            .collect(),
        None => translation_units(course, &state.made_for)
            .into_iter()
            .map(|unit| UnitIn {
                id: unit.id,
                text: unit.source,
            })
            .collect(),
    };
    state.units_revision = revision;
}

/// Why there is nothing to send, as a sentence.
fn nothing_to_send(editor: &Editor) -> &'static str {
    if editor.ui.translate.all_translated {
        crate::tl!("Every text is translated.")
    } else {
        crate::tl!("This course has no text to translate.")
    }
}

fn start_next(editor: &mut Editor) {
    let Some(batch) = editor.ui.translate.queue.first().cloned() else {
        editor.ui.translate.running = false;
        editor.ui.translate.pending = None;
        return;
    };
    editor.ui.translate.queue.remove(0);
    let number = editor.ui.translate.next_batch;
    editor.ui.translate.next_batch = number.saturating_add(1);
    let request = translate_request(
        &batch,
        editor.session.course.slides_language(),
        &editor.ui.translate.made_for,
    );
    editor.ui.translate.running = true;
    editor.ui.translate.pending = Some(PendingTranslate {
        batch: number,
        units: batch,
        retried: false,
    });
    editor.request(EditorRequest::AiChat {
        purpose: AiPurpose::Translate { batch: number },
        request,
    });
}

fn retry_batch(editor: &mut Editor, mut pending: PendingTranslate) {
    pending.retried = true;
    let request = translate_request(
        &pending.units,
        editor.session.course.slides_language(),
        &editor.ui.translate.made_for,
    );
    editor.ui.translate.running = true;
    editor.ui.translate.pending = Some(pending.clone());
    editor.request(EditorRequest::AiChat {
        purpose: AiPurpose::Translate {
            batch: pending.batch,
        },
        request,
    });
}

fn apply_batch(editor: &mut Editor, parsed: coursecraft_ai::TranslationBatch, truncated: bool) {
    for result in parsed.units {
        let Some(row) = editor
            .ui
            .translate
            .rows
            .iter_mut()
            .find(|row| row.id == result.id)
        else {
            continue;
        };
        match result.outcome {
            TranslationOutcome::Translated(text) => {
                row.target = text;
                row.failure = None;
            }
            TranslationOutcome::Missing => {
                row.target.clear();
                row.failure = Some(if truncated {
                    crate::tl!("The answer was cut off before it finished.").to_string()
                } else {
                    crate::tl!("The model didn't translate this one.").to_string()
                });
            }
            TranslationOutcome::Rejected(reason) => {
                row.target.clear();
                row.failure = Some(reason);
            }
        }
        row.problem = row_problem(row);
    }
    refresh_problems(editor);
}

fn mark_batch_failed(editor: &mut Editor, pending: &PendingTranslate, message: String) {
    for unit in &pending.units {
        if let Some(row) = editor
            .ui
            .translate
            .rows
            .iter_mut()
            .find(|row| row.id == unit.id)
        {
            row.target.clear();
            row.failure = Some(message.clone());
            row.problem = row_problem(row);
        }
    }
}

fn cancel_run(editor: &mut Editor) {
    if let Some(pending) = editor.ui.translate.pending.take() {
        editor.request(EditorRequest::CancelAi(AiPurpose::Translate {
            batch: pending.batch,
        }));
    }
    editor.ui.translate.queue.clear();
    editor.ui.translate.running = false;
}

/// The field of the target language changed. Another language may have parts
/// off, so it can have other texts and another count, and rows made for the
/// old one could be dropped by Apply or Save without a word: start over. Half
/// a tag, or the same one in other letters, changes nothing.
fn retarget(editor: &mut Editor) {
    let target = editor.ui.translate.target_language.trim().to_string();
    if !is_language_tag_valid(&target) || same_language_tag(&target, &editor.ui.translate.made_for)
    {
        return;
    }
    if editor.ui.translate.running {
        cancel_run(editor);
    }
    let language = known_language(&editor.session.course, &target);
    let state = &mut editor.ui.translate;
    state.made_for = target;
    state.language = language;
    state.rows.clear();
    state.changed = false;
    state.notice = None;
    collect_units(editor);
}

/// Close the window, back to the Translations window when it came from there.
fn close(editor: &mut Editor) {
    let target = std::mem::take(&mut editor.ui.translate.target_language);
    if reset(editor, target.clone()) {
        editor.open_translations_at(TranslationsCategory::Texts, Some(&target));
    }
}

/// Close the window and keep its language. `true` when it was opened from the
/// Translations window.
fn reset(editor: &mut Editor, target_language: String) -> bool {
    let old = std::mem::replace(
        &mut editor.ui.translate,
        TranslateState {
            target_language,
            ..TranslateState::default()
        },
    );
    old.from_translations
}

fn refresh_problems(editor: &mut Editor) {
    for row in &mut editor.ui.translate.rows {
        row.problem = row_problem(row);
    }
}

fn row_problem(row: &TranslateRow) -> Option<String> {
    if row.target.trim().is_empty() {
        return Some(
            row.failure
                .clone()
                .unwrap_or_else(|| crate::tl!("No translation yet.").to_string()),
        );
    }
    translation_problem(&row.source, &row.target, row.id.starts_with("chrome/"))
}

fn valid_targets(editor: &Editor) -> BTreeMap<String, String> {
    editor
        .ui
        .translate
        .rows
        .iter()
        .filter(|row| row.problem.is_none() && !row.target.trim().is_empty())
        .map(|row| (row.id.clone(), row.target.clone()))
        .collect()
}

fn attention_count(editor: &Editor) -> usize {
    editor
        .ui
        .translate
        .rows
        .iter()
        .filter(|row| row.problem.is_some())
        .count()
}

fn translated_count(editor: &Editor) -> usize {
    editor
        .ui
        .translate
        .rows
        .len()
        .saturating_sub(attention_count(editor))
}

/// The name of the language the Translations window gave.
fn target_name(editor: &Editor) -> String {
    let tag = &editor.ui.translate.target_language;
    match editor.session.course.course_language(tag) {
        Some(language) => language.display_name().to_owned(),
        None => language_own_name(tag).unwrap_or(tag).to_owned(),
    }
}

/// The language to translate into: its tag, or one of the common ones.
fn target_field(editor: &mut Editor, ui: &mut Ui) {
    let before = editor.ui.translate.target_language.clone();
    crate::widgets::text_field(
        ui,
        TextEdit::singleline(&mut editor.ui.translate.target_language)
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(80.0)
            .hint_text("fr"),
    );
    crate::widgets::styled_combo(ui, "translate_common_language", 220.0)
        .selected_text(crate::tl!("Common languages"))
        .show_ui(ui, |ui| {
            for (name, tag) in COMMON_LANGUAGES {
                if ui
                    .selectable_label(
                        editor.ui.translate.target_language == *tag,
                        format!("{name} ({tag})"),
                    )
                    .clicked()
                {
                    editor.ui.translate.target_language = (*tag).to_string();
                }
            }
        });
    if before != editor.ui.translate.target_language {
        retarget(editor);
    }
}

/// Draw the Translate with AI window when it is open.
pub fn show_translate_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.translate.open {
        return;
    }
    ask_before_leaving(editor, ctx);
    if !editor.ui.translate.open {
        return;
    }

    // Any edit, undo or course replace makes the collected sources stale.
    if !editor.ui.translate.rows.is_empty()
        && editor.ui.translate.revision != editor.session.revision
        && !editor.ui.translate.changed
    {
        editor.ui.translate.changed = true;
        if editor.ui.translate.running {
            cancel_run(editor);
        }
    }
    if editor.ui.translate.units_revision != editor.session.revision {
        collect_units(editor);
    }
    refresh_problems(editor);
    let gone = language_is_gone(editor);

    let max_height = crate::dialog::dialog_area(ctx).height().max(300.0);
    let ready = editor.ai_ready();
    let units_count = editor.ui.translate.units.len();
    let translated = translated_count(editor);
    let attention = attention_count(editor);
    let only_attention = editor.ui.translate.only_attention;
    let visible: Vec<usize> = editor
        .ui
        .translate
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| !only_attention || row.problem.is_some())
        .map(|(index, _)| index)
        .collect();

    let mut open = true;
    let mut close_clicked = false;
    let mut translate = false;
    let mut cancel = false;
    let mut apply = false;
    let mut save = false;
    let mut open_settings = false;
    let mut recount = false;
    let gone_reason = crate::tl!("The course no longer has this language.");

    let frame = Dialog::new(
        crate::tl!("Translate with AI"),
        Id::unique(("translate_with_ai_dialog", 0_u64)),
    )
    .close_on_escape(editor.ui.translate.leaving.is_none())
    .open(&mut open);
    // Without an AI there is only a note and a button: no reason for a large window.
    let frame = if ready {
        frame
            .default_size(vec2(
                crate::dialog::DIALOG_LARGE,
                // Room for several texts, on a screen that has it.
                (max_height * 0.9).clamp(crate::dialog::DIALOG_LARGE_HEIGHT, 800.0),
            ))
            .pinned_top()
            .fills()
            .resizable(true)
    } else {
        frame.width(crate::dialog::DIALOG_MEDIUM)
    };
    frame
        .show_with_footer(ctx, |dialog| {
            let p = palette(ctx);
            dialog.body_unscrolled(|ui| {
                if !ready {
                    if crate::ai_settings::show_ai_not_ready(
                        ui,
                        crate::tl!(
                            "AI isn't set up yet. CourseCraft can translate this course once an AI is set up in AI settings."
                        ),
                    ) {
                        open_settings = true;
                    }
                    return;
                }

                ui.label(
                    RichText::new(crate::tl!(
                        "The translations are shown here first. Nothing changes until you click Apply."
                    ))
                    .size(SIZE_SMALL)
                    .color(p.text_secondary),
                );
                ui.add_space(6.0);

                let form = Form::new(ui, &[crate::tl!("Translate to")]);
                form.row(ui, crate::tl!("Translate to"), |ui, _| {
                    if editor.ui.translate.from_translations {
                        ui.label(target_name(editor));
                    } else {
                        target_field(editor, ui);
                    }
                });
                let target = editor.ui.translate.target_language.trim().to_string();
                let valid = is_language_tag_valid(&target);
                if !valid && !target.is_empty() {
                    ui.label(
                        RichText::new(crate::tl!("Use a tag such as fr, en-GB or pt-BR."))
                            .color(p.danger),
                    );
                }
                ui.label(
                    RichText::new(crate::tl!(
                        "Bundled fonts cover Latin, Greek, and Cyrillic; other scripts can embed a font."
                    ))
                    .size(SIZE_SMALL)
                    .color(p.text_tertiary),
                );
                if language_may_lack_glyphs(&target) {
                    ui.label(
                        RichText::new(crate::tl!(
                            "This language uses a script the bundled font may not draw. The translation will still be saved."
                        ))
                        .size(SIZE_SMALL)
                        .color(p.warning),
                    );
                }
                ui.add_space(4.0);

                if editor.ui.translate.language.is_some()
                    && !gone
                    && crate::widgets::checkbox_enabled(
                        ui,
                        !editor.ui.translate.running,
                        &mut editor.ui.translate.with_finished,
                        crate::tl!("Also texts already translated"),
                        crate::tl!("Wait for translation to finish"),
                    )
                    .changed()
                {
                    recount = true;
                }
                if gone {
                    ui.label(RichText::new(gone_reason).color(p.danger));
                } else if units_count == 0 {
                    ui.label(nothing_to_send(editor));
                } else {
                    ui.label(
                        RichText::new(consent_line(editor, units_count))
                            .size(SIZE_BODY)
                            .color(p.text_secondary),
                    );
                }

                if let Some(notice) = &editor.ui.translate.notice {
                    ui.add_space(4.0);
                    ui.label(RichText::new(notice).color(p.danger));
                }
                if editor.ui.translate.changed && !gone {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(crate::tl!("The course changed. Translate again."))
                            .color(p.danger),
                    );
                }

                if editor.ui.translate.running {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        crate::widgets::spinner(ui);
                        let number = editor
                            .ui
                            .translate
                            .pending
                            .as_ref()
                            .map_or(1, |pending| pending.batch.saturating_add(1));
                        ui.label(crate::i18n::translate_with(
                            "Batch {number} of {total}",
                            &[
                                ("number", &crate::i18n::format_integer(number)),
                                (
                                    "total",
                                    &crate::i18n::format_integer(editor.ui.translate.total_batches),
                                ),
                            ],
                        ));
                        if ui.button(crate::tl!("Cancel")).clicked() {
                            cancel = true;
                        }
                    });
                } else {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let can_translate = valid && !gone && units_count > 0;
                        let translate_reason = if gone {
                            gone_reason
                        } else if units_count == 0 {
                            nothing_to_send(editor)
                        } else {
                            crate::tl!("Enter a valid BCP-47 language tag (for example, fr or pt-BR)")
                        };
                        if ui
                            .add_enabled(can_translate, Button::new(crate::tl!("Translate")))
                            .on_disabled_hover_text(translate_reason)
                            .clicked()
                        {
                            translate = true;
                        }
                    });
                }

                if !editor.ui.translate.rows.is_empty() {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(crate::i18n::translate_with(
                                "{translated} translated, {attention} need attention.",
                                &[
                                    ("translated", &crate::i18n::format_integer(translated)),
                                    ("attention", &crate::i18n::format_integer(attention)),
                                ],
                            ))
                            .strong(),
                        );
                        crate::widgets::checkbox(ui,
                            &mut editor.ui.translate.only_attention,
                            crate::tl!("Show only those needing attention"),
                        );
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [190.0, CONTROL_COMPACT],
                            Label::new(RichText::new(crate::tl!("Location")).strong()).truncate(),
                        );
                        ui.add_sized(
                            [220.0, CONTROL_COMPACT],
                            Label::new(RichText::new(crate::tl!("Source")).strong()).truncate(),
                        );
                        ui.label(RichText::new(crate::tl!("Target")).strong());
                    });

                    // The rest of the window, so the list grows with it.
                    ScrollArea::vertical()
                        .id_salt("translate_review_rows")
                        .auto_shrink([true, false])
                        .max_height(ui.available_height().max(40.0))
                        .show_rows(ui, ROW_HEIGHT, visible.len(), |ui, range| {
                            for visible_index in range {
                                let Some(&row_index) = visible.get(visible_index) else {
                                    continue;
                                };
                                let Some(row) = editor.ui.translate.rows.get_mut(row_index) else {
                                    continue;
                                };
                                ui.allocate_ui_with_layout(
                                    vec2(ui.available_width(), ROW_HEIGHT),
                                    crate::i18n::column_layout(),
                                    |ui| {
                                        ui.horizontal(|ui| {
                                            let colour = if row.problem.is_some() {
                                                p.danger
                                            } else {
                                                p.text
                                            };
                                            ui.add_sized(
                                                [190.0, CONTROL_COMPACT],
                                                Label::new(
                                                    RichText::new(&row.location)
                                                        .strong()
                                                        .color(colour),
                                                )
                                                .truncate(),
                                            );
                                            ui.add_sized(
                                                [220.0, CONTROL_COMPACT],
                                                Label::new(
                                                    RichText::new(&row.source)
                                                        .size(SIZE_SMALL)
                                                        .color(p.text_secondary),
                                                )
                                                .truncate(),
                                            );
                                            let width = ui.available_width().max(120.0);
                                            crate::widgets::text_field_sized(ui, [width, CONTROL_COMPACT], TextEdit::singleline(&mut row.target).align(egui::Align2::LEFT_CENTER)
                                                    .id_salt(("translate_target", row_index))
                                                    .hint_text(crate::tl!("Translation")));
                                        });
                                        if let Some(problem) = &row.problem {
                                            ui.label(
                                                RichText::new(problem)
                                                    .size(SIZE_SMALL)
                                                    .color(p.danger),
                                            );
                                        }
                                    },
                                );
                                row.problem = row_problem(row);
                            }
                        });
                }
            });
            if !ready {
                close_clicked |= dialog.actions(Actions::close()).is_some();
                return;
            }
            if editor.ui.translate.rows.is_empty() {
                close_clicked |= dialog
                    .actions(Actions::new().cancel(crate::tl!("Close")))
                    .is_some();
                return;
            }
            let valid_count = valid_targets(editor).len();
            let valid = is_language_tag_valid(editor.ui.translate.target_language.trim());
            let can_apply = valid
                && !gone
                && !editor.ui.translate.running
                && !editor.ui.translate.changed
                && valid_count > 0;
            let apply_reason = if !valid {
                crate::tl!("Enter a valid BCP-47 language tag (for example, fr or pt-BR)")
            } else if gone {
                gone_reason
            } else if editor.ui.translate.changed {
                crate::tl!("The course changed; translate again first")
            } else if editor.ui.translate.running {
                crate::tl!("Wait for translation to finish")
            } else {
                crate::tl!("Enter at least one translation first")
            };
            let apply_label = crate::i18n::translate_with(
                "Apply {count}",
                &[("count", &crate::i18n::format_integer(valid_count))],
            );
            let can_save = editor.file_ops_available && valid;
            let save_reason = if valid {
                crate::tl!("Saving files is desktop-only in this version")
            } else {
                apply_reason
            };
            let actions = Actions::new()
                .cancel(crate::tl!("Close"))
                .primary_enabled(&apply_label, can_apply, apply_reason);
            let (save_clicked, action) = dialog.actions_with(actions, |ui| {
                ui.add_enabled(can_save, Button::new(crate::tl!("Save as XLIFF…")))
                    .on_disabled_hover_text(save_reason)
                    .clicked()
            });
            save = save_clicked;
            match action {
                Some(Action::Primary) => apply = true,
                Some(_) => close_clicked = true,
                None => {}
            }
        });

    if !open {
        close_clicked = true;
    }

    if open_settings {
        let target = editor.ui.translate.target_language.clone();
        reset(editor, target);
        editor.open_ai_settings();
        return;
    }
    if recount {
        collect_units(editor);
    }
    if cancel {
        cancel_run(editor);
        return;
    }
    if translate {
        leave(editor, Leaving::TranslateAgain);
        return;
    }
    if apply {
        apply_translation(editor);
        return;
    }
    if save {
        save_translation(editor, requests);
        return;
    }
    if close_clicked {
        leave(editor, Leaving::Close);
    }
}

fn apply_translation(editor: &mut Editor) {
    if editor.ui.translate.course_epoch != editor.course_epoch {
        return;
    }
    let targets = valid_targets(editor);
    if targets.is_empty() {
        editor.ui.translate.notice = Some(crate::tl!("There is nothing to apply yet.").to_string());
        return;
    }
    let target_language = editor.ui.translate.target_language.trim().to_string();
    let xliff = match fill_xliff(&editor.session.course, &target_language, &targets) {
        Ok(text) => text,
        Err(error) => {
            editor.ui.translate.notice = Some(crate::i18n::translate_with(
                "Couldn't build the XLIFF: {error}",
                &[("error", &error.to_string())],
            ));
            return;
        }
    };
    // The language is named: without it a file for a course that lost the
    // language would replace the main texts.
    let mut params = serde_json::json!({ "xliff": xliff });
    if let Some(tag) = &editor.ui.translate.language {
        params["language"] = serde_json::json!(tag);
    }
    match editor.run("course.import_xliff", params) {
        Some(mut report) => {
            // A text that was not sent is not missing from the answer.
            let rows = &editor.ui.translate.rows;
            if let Some(missing) = report
                .get_mut("missing_target")
                .and_then(serde_json::Value::as_array_mut)
            {
                missing.retain(|id| rows.iter().any(|row| id.as_str() == Some(row.id.as_str())));
            }
            let text = crate::translation::import_report_text(&report);
            close(editor);
            editor.set_translation_report(text);
        }
        None => {
            let message = editor
                .ui
                .last_error
                .as_ref()
                .map(|(message, _)| message.clone())
                .unwrap_or_else(|| crate::tl!("Couldn't apply the translation.").to_string());
            editor.ui.translate.notice = Some(message);
        }
    }
}

fn save_translation(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    let targets = valid_targets(editor);
    if targets.is_empty() {
        editor.ui.translate.notice = Some(crate::tl!("There is nothing to save yet.").to_string());
        return;
    }
    let target_language = editor.ui.translate.target_language.trim().to_string();
    match fill_xliff(&editor.session.course, &target_language, &targets) {
        Ok(xliff) => requests.push(EditorRequest::SaveTranslation { xliff }),
        Err(error) => {
            editor.ui.translate.notice = Some(crate::i18n::translate_with(
                "Couldn't build the XLIFF: {error}",
                &[("error", &error.to_string())],
            ));
        }
    }
}

fn consent_line(editor: &Editor, count: usize) -> String {
    let pieces = crate::i18n::trn_count(count, "{n} piece of text", "{n} pieces of text");
    if let Some(destination) = crate::ai_settings::agent_destination(editor.ui.ai.source) {
        return crate::i18n::translate_with(
            "This sends {pieces} from this course to {destination}.",
            &[("pieces", &pieces), ("destination", destination)],
        );
    }
    let host = coursecraft_ai::endpoint_host(&editor.ui.ai.config);
    let local = coursecraft_ai::endpoint_is_local(&editor.ui.ai.config);
    match host {
        Some(host) if local => crate::i18n::translate_with(
            "This sends {pieces} from this course to {host}, on this computer.",
            &[("pieces", &pieces), ("host", &host.to_string())],
        ),
        Some(host) => crate::i18n::translate_with(
            "This sends {pieces} from this course to {host}.",
            &[("pieces", &pieces), ("host", &host.to_string())],
        ),
        None => crate::i18n::translate_with(
            "This sends {pieces} from this course to the AI endpoint.",
            &[("pieces", &pieces)],
        ),
    }
}

fn language_may_lack_glyphs(tag: &str) -> bool {
    let primary = tag
        .split('-')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        primary.as_str(),
        "hi" | "ar"
            | "zh"
            | "ja"
            | "ko"
            | "he"
            | "fa"
            | "ur"
            | "th"
            | "bn"
            | "ta"
            | "te"
            | "ml"
            | "kn"
            | "gu"
            | "pa"
            | "mr"
            | "ne"
            | "si"
            | "my"
            | "am"
            | "km"
            | "lo"
            | "bo"
    )
}

pub(crate) fn unit_location(course: &Course, id: &str) -> String {
    if id == "course/title" {
        return crate::tl!("Course title").to_string();
    }
    if let Some(key) = id.strip_prefix("chrome/") {
        return format!("{} › {key}", crate::tl!("Course text"));
    }
    if let Some(rest) = id.strip_prefix("scene/")
        && let Some(scene_id) = rest.strip_suffix("/title")
    {
        let title = course
            .scenes
            .iter()
            .find(|scene| scene.id == scene_id)
            .map(|scene| scene.title.trim().to_string())
            .unwrap_or_default();
        return if title.is_empty() {
            format!("{} › {}", crate::tl!("Scene"), crate::tl!("Title"))
        } else {
            format!(
                "{} › {title} › {}",
                crate::tl!("Scene"),
                crate::tl!("Title")
            )
        };
    }
    if let Some(rest) = id.strip_prefix("master/")
        && let Some((master_id, field)) = rest.split_once('/')
    {
        let title = course
            .masters
            .iter()
            .find(|master| master.id == master_id)
            .map(|master| master.title.trim().to_string())
            .unwrap_or_default();
        let place = if title.is_empty() {
            crate::tl!("Master").to_string()
        } else {
            format!("{} › {title}", crate::tl!("Master"))
        };
        return format!("{place} › {}", field_label(field));
    }
    if let Some(rest) = id.strip_prefix("component/")
        && let Some((component_id, field)) = rest.split_once('/')
    {
        let title = course
            .component(component_id)
            .map_or("", |component| component.title.trim());
        let place = if title.is_empty() {
            crate::tl!("Component").to_string()
        } else {
            format!("{} › {title}", crate::tl!("Component"))
        };
        return format!("{place} › {}", field_label(field));
    }
    if let Some(rest) = id.strip_prefix("slide/")
        && let Some((slide_id, field)) = rest.split_once('/')
    {
        let index = course
            .slides()
            .position(|slide| slide.id == slide_id)
            .map(|index| index.saturating_add(1));
        let title = course
            .slide(slide_id)
            .map(|slide| slide.title.trim().to_string())
            .unwrap_or_default();
        let bank_title = course
            .banks
            .iter()
            .find(|bank| bank.slides.iter().any(|slide| slide.id == slide_id))
            .map(|bank| bank.title.trim().to_string())
            .unwrap_or_default();
        let numbered = |number: usize| {
            crate::i18n::translate_with(
                "Slide {number}",
                &[("number", &crate::i18n::format_integer(number))],
            )
        };
        let place = match (index, title.is_empty(), bank_title.is_empty()) {
            (Some(number), false, _) => format!("{} › {title}", numbered(number)),
            (Some(number), true, _) => numbered(number),
            (None, false, false) => format!("{} › {bank_title} › {title}", crate::tl!("Bank")),
            (None, true, false) => format!("{} › {bank_title}", crate::tl!("Bank")),
            (None, false, true) => title,
            (None, true, true) => crate::tl!("Slide").to_string(),
        };
        return format!("{place} › {}", field_label(field));
    }
    id.to_string()
}

/// The place of a chart's text inside its chart.
fn chart_field_label(field: &str) -> Option<String> {
    let numbered = |template: &'static str, index: &str| {
        let number = index.parse::<usize>().ok()?.checked_add(1)?;
        Some(crate::i18n::translate_with(
            template,
            &[("n", &crate::i18n::format_integer(number))],
        ))
    };
    let mut parts = field.rsplit('/');
    match (parts.next()?, parts.next()?) {
        ("title", _) if field.contains("object/") => Some(crate::tl!("Title").to_owned()),
        ("category_axis_title", _) => Some(crate::tl!("Category axis").to_owned()),
        ("value_axis_title", _) => Some(crate::tl!("Value axis").to_owned()),
        ("prefix", _) => Some(crate::tl!("Prefix").to_owned()),
        ("suffix", _) => Some(crate::tl!("Suffix").to_owned()),
        (index, "categories") => numbered("Category {n}", index),
        ("name", index) if parts.next() == Some("series") => numbered("Series {n}", index),
        _ => None,
    }
}

fn field_label(field: &str) -> String {
    if field == "title" {
        return crate::tl!("Title").to_string();
    }
    if field == "notes" {
        return crate::tl!("Notes").to_string();
    }
    if field == "question/prompt" {
        return crate::tl!("Question prompt").to_string();
    }
    if field.starts_with("question/choice/") {
        return crate::tl!("Choice").to_string();
    }
    if field.starts_with("question/accepted/") {
        return crate::tl!("Accepted answer").to_string();
    }
    if field.ends_with("/left") {
        return crate::tl!("Pair left").to_string();
    }
    if field.ends_with("/right") {
        return crate::tl!("Pair right").to_string();
    }
    if let Some(label) = chart_field_label(field) {
        return label;
    }
    let last = field.rsplit('/').next().unwrap_or(field);
    match last {
        "text" => crate::tl!("Text").to_string(),
        "label" => crate::tl!("Button label").to_string(),
        "alt" => crate::tl!("Alt text").to_string(),
        "description" => crate::tl!("Description").to_string(),
        "image" | "fill" => crate::tl!("Picture").to_string(),
        "audio" => crate::tl!("Sound").to_string(),
        "video" => crate::tl!("Video").to_string(),
        "captions" => crate::tl!("Captions").to_string(),
        "poster" => crate::tl!("Video cover").to_string(),
        other => other.to_string(),
    }
}
