//! The Translations window: the languages of the course and what is translated
//! in each, their texts, their pictures and media, and translation files.

use std::collections::BTreeSet;

use coursecraft_course::{
    Course, LanguagePart, MAX_COURSE_LANGUAGES, MAX_LANGUAGE_NAME_CHARS, MediaRole,
    is_language_tag_valid, known_languages, language_english_name, language_own_name,
    language_part, same_language_tag,
};
use coursecraft_format::languages::{
    LanguageMedia, LanguageStatus, LanguageText, TextState, language_status,
};
use coursecraft_render::{CONTROL_COMPACT, Icon};
use egui::{Button, Label, RichText, ScrollArea, TextEdit, Ui, vec2};

use super::{
    Closing, Edit, LanguagesList, LanguagesUi, TranslationsCategory, apply, choose,
    forget_gone_texts, settle, store_drafts, text_row,
};
use crate::dialog::{self, Action, Actions, Category, Dialog, Form};
use crate::i18n::{format_integer, translate_with};
use crate::{Editor, EditorRequest};

/// Height of one text of the list: its place, the main text and the field.
pub(crate) const TEXT_ROW: f32 = 78.0;
/// Height of one file of the list: its place, the main file and the choice.
const FILE_ROW: f32 = 60.0;
/// Height of one language of the list: its name, and what is translated in it.
const LANGUAGE_ROW: f32 = 44.0;

/// Shown in the empty tag field; a tag is the same in every language.
const TAG_EXAMPLE: &str = "fr-CA";

/// A language being added or changed, in place of the list of languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LanguageForm {
    Add {
        tag: String,
        parts: BTreeSet<LanguagePart>,
    },
    Change(String),
    /// The language the course is written in, as a tag.
    Main(String),
}

impl LanguageForm {
    pub(super) fn add() -> Self {
        Self::Add {
            tag: String::new(),
            parts: LanguagePart::ALL.into(),
        }
    }
}

/// A further language as the window lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LanguageRow {
    pub(super) tag: String,
    pub(super) name: String,
    pub(super) parts: BTreeSet<LanguagePart>,
    /// `false` for one known only from the caption tracks of clips.
    pub(super) in_course: bool,
    /// The name its caption tracks give it.
    pub(super) track_name: Option<String>,
    /// How much of it is done, of 100; `None` when there is nothing to do.
    percent: Option<usize>,
}

impl LanguageRow {
    fn is_offered(&self) -> bool {
        self.parts
            .iter()
            .any(|part| *part != LanguagePart::Captions)
    }
}

/// How much of what is on is done, of 100. It is 100 only when nothing is
/// missing or out of date. `None` when there is nothing to translate, and for
/// a language of captions alone while no clip has a file in it.
fn percent_done(status: &LanguageStatus, offered: bool) -> Option<usize> {
    if !offered && status.files == 0 {
        return None;
    }
    let count = |of: fn(&coursecraft_format::languages::PartStatus) -> usize| {
        status.parts.values().map(of).fold(0, usize::saturating_add)
    };
    let (done, total) = (count(|part| part.done), count(|part| part.total));
    done.saturating_mul(100).checked_div(total)
}

/// The further languages of the course, then those only caption tracks have.
pub(super) fn language_rows(course: &Course) -> Vec<LanguageRow> {
    let mut rows: Vec<LanguageRow> = course
        .languages
        .iter()
        .map(|language| LanguageRow {
            tag: language.tag.clone(),
            name: language.display_name().to_owned(),
            parts: LanguagePart::ALL
                .into_iter()
                .filter(|part| language.translates(*part))
                .collect(),
            in_course: true,
            track_name: None,
            percent: language_status(course, &language.tag)
                .and_then(|status| percent_done(&status, language.is_offered())),
        })
        .collect();
    let main = course.main_language();
    for slide in course.slides_with_copies() {
        let layers = slide.layers.iter().flat_map(|layer| &layer.objects);
        for track in slide
            .objects
            .iter()
            .chain(layers)
            .flat_map(|object| object.kind.caption_tracks())
        {
            let tag = &track.language;
            if !is_language_tag_valid(tag)
                || same_language_tag(main, tag)
                || rows.iter().any(|row| same_language_tag(&row.tag, tag))
            {
                continue;
            }
            let track_name = Some(track.name.trim().to_owned()).filter(|name| !name.is_empty());
            rows.push(LanguageRow {
                name: track_name
                    .clone()
                    .unwrap_or_else(|| language_own_name(tag).unwrap_or(tag).to_owned()),
                tag: tag.clone(),
                parts: [LanguagePart::Captions].into(),
                in_course: false,
                track_name,
                percent: None,
            });
        }
    }
    rows
}

fn main_name(course: &Course) -> &str {
    let main = course.main_language();
    language_own_name(main).unwrap_or(main)
}

fn part_label(part: LanguagePart) -> &'static str {
    match part {
        LanguagePart::Slides => crate::tl!("Slide texts"),
        LanguagePart::Media => crate::tl!("Pictures and media"),
        LanguagePart::Player => crate::tl!("Player"),
        LanguagePart::Captions => crate::tl!("Captions"),
    }
}

fn part_help(part: LanguagePart) -> &'static str {
    match part {
        LanguagePart::Slides => {
            crate::tl!("All that is read on the slides, with questions and alternative texts.")
        }
        LanguagePart::Media => crate::tl!("Pictures, sound, video and the covers of videos."),
        LanguagePart::Player => {
            crate::tl!("Menu, titles, buttons and labels, glossary and resources.")
        }
        LanguagePart::Captions => {
            crate::tl!("Captions of sound and video, and slide notes shown as transcript.")
        }
    }
}

/// A part inside a sentence.
fn part_word(part: LanguagePart) -> &'static str {
    match part {
        LanguagePart::Slides => crate::tl!("slide texts"),
        LanguagePart::Media => crate::tl!("pictures and media"),
        LanguagePart::Player => crate::tl!("player"),
        LanguagePart::Captions => crate::tl!("captions"),
    }
}

/// What is translated in a language, as a phrase: "Player, captions".
fn parts_in_words(parts: &BTreeSet<LanguagePart>) -> String {
    if parts.len() == LanguagePart::ALL.len() {
        return crate::tl!("Everything").to_owned();
    }
    let words: Vec<&str> = parts
        .iter()
        .enumerate()
        .map(|(index, part)| match index {
            0 => part_label(*part),
            _ => part_word(*part),
        })
        .collect();
    crate::i18n::join_list_str(&words)
}

fn error_text(ui: &mut Ui, reason: &str) {
    let color = coursecraft_render::palette(ui.ctx()).danger;
    ui.add(Label::new(coursecraft_render::small(reason).color(color)).wrap());
}

fn to_translate(texts: &[LanguageText]) -> usize {
    texts
        .iter()
        .filter(|text| text.state != TextState::Translated)
        .count()
}

/// The Translations window, when open.
pub(crate) fn show_translations_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.languages.open {
        return;
    }
    let course = &editor.session.course;
    let chosen = editor
        .ui
        .languages
        .chosen
        .as_deref()
        .and_then(|tag| course.course_language(tag))
        .or_else(|| course.languages.first())
        .map(|language| language.tag.clone());
    if chosen != editor.ui.languages.chosen {
        choose(&mut editor.ui.languages, chosen.clone());
    }
    let tag = chosen.unwrap_or_default();
    let revision = editor.session.revision;
    let open_texts = if tag.is_empty() {
        0
    } else {
        let languages = &mut editor.ui.course.languages;
        to_translate(&languages.texts(&editor.session.course, revision, &tag))
    };
    let unstored = editor.ui.languages.unstored();
    let texts_label = if unstored > 0 {
        translate_with(
            "Texts: {count} not stored",
            &[("count", &format_integer(unstored))],
        )
    } else if open_texts == 0 {
        crate::tl!("Texts").to_owned()
    } else {
        translate_with("Texts ({count})", &[("count", &format_integer(open_texts))])
    };
    let categories = [
        Category::new(
            TranslationsCategory::Languages,
            Icon::List,
            crate::tl!("Languages"),
        ),
        Category::new(TranslationsCategory::Texts, Icon::TextT, &texts_label),
        Category::new(
            TranslationsCategory::Media,
            Icon::Image,
            crate::tl!("Pictures and media"),
        ),
        Category::new(
            TranslationsCategory::Files,
            Icon::Export,
            crate::tl!("Import and export"),
        ),
    ];
    let mut open = true;
    let mut closed = false;
    let mut asked = Asked::default();
    let mut edits = Vec::new();
    Dialog::new(
        crate::tl!("Translations"),
        egui::Id::unique(("coursecraft_dialog", "Translations")),
    )
    .open(&mut open)
    .close_on_escape(
        editor.ui.languages.removing.is_none()
            && editor.ui.languages.closing.is_none()
            && editor.ui.translation_report.is_none()
            && (editor.ui.languages.form.is_none()
                || editor.ui.languages.category != TranslationsCategory::Languages),
    )
    .width(dialog::DIALOG_LARGE)
    .height(dialog::DIALOG_LARGE_HEIGHT)
    .show_with_footer(ctx, |dialog| {
        let before = editor.ui.languages.category;
        let mut category = before;
        dialog.categories(&mut category, &categories, |dialog, category| {
            if category != before {
                edits.push(Edit::Show(category));
            }
            match category {
                TranslationsCategory::Languages => {
                    dialog.body(|ui| languages_body(editor, ui, &mut edits));
                }
                TranslationsCategory::Texts => dialog.body_unscrolled(|ui| {
                    asked.ai = texts_body(editor, ui, &tag, &mut edits);
                }),
                TranslationsCategory::Media => {
                    dialog.body_unscrolled(|ui| media_body(editor, ui, &tag, &mut edits));
                }
                TranslationsCategory::Files => {
                    dialog.body(|ui| files_body(editor, ui, &tag, &mut edits, &mut asked));
                }
            }
        });
        // A form has its own primary button, and a window has one.
        let actions = if editor.ui.languages.form.is_some() {
            Actions::new().cancel(crate::tl!("Close"))
        } else {
            Actions::close()
        };
        closed = dialog.actions(actions).is_some();
    });
    // What was typed is of what the window showed until now.
    edits.sort_by_key(Edit::moves_on);
    for edit in edits {
        apply(editor, &tag, edit);
    }
    ask_to_remove(editor, ctx, &tag);
    finish(editor, &tag, asked, closed || !open, requests);
}

/// What the window's buttons ask for, done once the frame is drawn.
#[derive(Default)]
struct Asked {
    export: bool,
    import: bool,
    ai: bool,
}

fn finish(
    editor: &mut Editor,
    tag: &str,
    asked: Asked,
    close: bool,
    requests: &mut Vec<EditorRequest>,
) {
    let chosen = !tag.is_empty() && !editor.ui.languages.other_language;
    if asked.import {
        store_drafts(editor);
        requests.push(EditorRequest::ImportTranslation {
            language: chosen.then(|| tag.to_owned()),
        });
    }
    if !(asked.export || asked.ai || close) {
        return;
    }
    let settled = settle(editor);
    if close {
        forget_gone_texts(editor);
        let state = &editor.ui.languages;
        if !settled || state.unstored() > 0 || state.typed_new_language() {
            editor.ui.languages.closing = Some(Closing::Window);
            return;
        }
    } else if !settled {
        return;
    }
    editor.ui.languages.open = false;
    if asked.export {
        if chosen {
            tag.clone_into(&mut editor.ui.translation_target_language);
        }
        editor.ui.languages.exporting = true;
        editor.ui.show_export_translation = true;
    } else if asked.ai {
        editor.translate_language_with_ai(tag);
    }
}

/// The export prompt closed: back to the window it was opened from.
pub(crate) fn export_prompt_closed(editor: &mut Editor) {
    if std::mem::take(&mut editor.ui.languages.exporting) {
        editor.open_translations_at(TranslationsCategory::Files, None);
    }
}

/// Ask before a language goes with its translations.
fn ask_to_remove(editor: &mut Editor, ctx: &egui::Context, tag: &str) {
    let Some(language) = editor.ui.languages.removing.clone() else {
        return;
    };
    let Some(name) = editor
        .session
        .course
        .course_language(&language)
        .map(|language| language.display_name().to_owned())
    else {
        editor.ui.languages.removing = None;
        return;
    };
    let answer = dialog::confirm_blocking(
        ctx,
        egui::Id::unique("remove_language"),
        crate::tl!("Remove language"),
        &translate_with(
            "Remove {language} and its translations?",
            &[("language", &name)],
        ),
        Actions::new()
            .cancel(crate::tl!("Cancel"))
            .danger(crate::tl!("Remove language")),
    );
    if answer.is_some() {
        editor.ui.languages.removing = None;
    }
    if answer == Some(Action::Primary) {
        apply(editor, tag, Edit::Remove(language));
    }
}

/// The languages of the course, or the one being added or changed.
fn languages_body(editor: &mut Editor, ui: &mut Ui, edits: &mut Vec<Edit>) {
    let course = &editor.session.course;
    let state = &mut editor.ui.course.languages;
    let rows = state.rows(course, editor.session.revision);
    match state.form.clone() {
        Some(LanguageForm::Add { tag, parts }) => {
            add_form(course, state, ui, (tag, parts), edits);
        }
        Some(LanguageForm::Change(tag)) => {
            // An undo can take the language away.
            match rows.iter().find(|row| same_language_tag(&row.tag, &tag)) {
                Some(row) => change_form(course, state, ui, row, edits),
                None => {
                    state.form = None;
                    state.name = None;
                }
            }
        }
        Some(LanguageForm::Main(tag)) => main_language_form(course, state, ui, tag, edits),
        None => languages_list(course, state, ui, &rows, edits),
    }
}

fn languages_list(
    course: &Course,
    state: &mut LanguagesUi,
    ui: &mut Ui,
    rows: &[LanguageRow],
    edits: &mut Vec<Edit>,
) {
    dialog::intro(
        ui,
        crate::tl!(
            "Learners choose among these languages. What is not translated shows the main language."
        ),
    );
    let shown = state.canvas_language(course).map(ToOwned::to_owned);
    language_line(
        ui,
        main_name(course),
        (None, 0),
        crate::tl!("Main language"),
        |ui| {
            if ui
                .button(crate::tl!("Change…"))
                .on_hover_text(crate::tl!("Say which language the course is written in"))
                .clicked()
            {
                state.form = Some(LanguageForm::Main(course.main_language().to_owned()));
                state.refused = None;
            }
            if show_button(ui, shown.is_none(), true) {
                edits.push(Edit::ShowOnCanvas(None));
            }
        },
    );
    for row in rows {
        let percent = row
            .percent
            .map(|percent| translate_with("{percent}%", &[("percent", &format_integer(percent))]));
        let parts = parts_in_words(&row.parts);
        let marks = (percent.as_deref(), state.unstored_in(&row.tag));
        language_line(ui, &row.name, marks, &parts, |ui| {
            // The last button first: they are laid out from the end of the row.
            let remove = ui
                .add_enabled(row.in_course, Button::new(crate::tl!("Remove…")))
                .on_disabled_hover_text(crate::tl!(
                    "Only clips have captions in this language. Remove them in the clip's properties."
                ));
            if remove.clicked() {
                state.removing = Some(row.tag.clone());
            }
            if ui.button(crate::tl!("Edit…")).clicked() {
                state.form = Some(LanguageForm::Change(row.tag.clone()));
                state.name = None;
                state.refused = None;
            }
            let is_shown = shown.as_deref() == Some(row.tag.as_str());
            if show_button(ui, is_shown, row.is_offered()) {
                edits.push(Edit::ShowOnCanvas(Some(row.tag.clone())));
            }
        });
    }
    ui.add_space(coursecraft_render::SPACE_MD);
    add_button(course, state, ui);
}

/// One language: its name, how far it is and how many typed texts were refused, what is translated under it, and
/// its buttons at the end of the row.
fn language_line(
    ui: &mut Ui,
    name: &str,
    (percent, unstored): (Option<&str>, usize),
    words: &str,
    buttons: impl FnOnce(&mut Ui),
) {
    let p = coursecraft_render::palette(ui.ctx());
    let unstored = (unstored > 0)
        .then(|| crate::i18n::trn_count(unstored, "{n} text not stored", "{n} texts not stored"));
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), LANGUAGE_ROW),
        crate::i18n::trailing_layout(),
        |ui| {
            ui.set_min_height(LANGUAGE_ROW);
            buttons(ui);
            ui.add_space(coursecraft_render::SPACE_MD);
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), LANGUAGE_ROW),
                crate::i18n::column_layout(),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        // The name gives way, not the number after it.
                        let reserved = if percent.is_some() { 48.0 } else { 0.0 }
                            + if unstored.is_some() { 130.0 } else { 0.0 };
                        ui.scope(|ui| {
                            ui.set_max_width((ui.available_width() - reserved).max(40.0));
                            ui.add(
                                Label::new(
                                    RichText::new(name)
                                        .text_style(egui::TextStyle::Name("body_strong".into())),
                                )
                                .truncate(),
                            );
                        });
                        if let Some(percent) = percent {
                            ui.label(percent);
                        }
                        if let Some(unstored) = unstored {
                            ui.label(coursecraft_render::small(unstored).color(p.danger));
                        }
                    });
                    ui.add(
                        Label::new(coursecraft_render::small(words).color(p.text_secondary))
                            .truncate(),
                    );
                },
            );
        },
    );
}

/// Show a language on the canvas. One with captions alone would change nothing
/// there.
fn show_button(ui: &mut Ui, shown: bool, changes_slides: bool) -> bool {
    let why = if shown {
        crate::tl!("The canvas and Preview show this language now")
    } else {
        crate::tl!("Only its captions are translated: the slides look the same")
    };
    ui.add_enabled(!shown && changes_slides, Button::new(crate::tl!("Show")))
        .on_hover_text(crate::tl!(
            "Show this language on the canvas and in Preview"
        ))
        .on_disabled_hover_text(why)
        .clicked()
}

/// Open the form of a new language.
fn add_button(course: &Course, state: &mut LanguagesUi, ui: &mut Ui) -> bool {
    let full = course.languages.len() >= MAX_COURSE_LANGUAGES;
    let clicked = ui
        .add_enabled(!full, Button::new(crate::tl!("Add language…")))
        .on_disabled_hover_text(crate::tl!(
            "The course has as many languages as it can hold"
        ))
        .clicked();
    if clicked {
        state.show_add_form();
    }
    clicked
}

/// The four check boxes. `locked` keeps the last one that is on. Returns the
/// part the author switched.
fn part_boxes(
    ui: &mut Ui,
    parts: &BTreeSet<LanguagePart>,
    locked: bool,
    refused: Option<&(Option<LanguagePart>, String)>,
) -> Option<(LanguagePart, bool)> {
    let mut switched = None;
    for part in LanguagePart::ALL {
        let mut on = parts.contains(&part);
        let last = locked && on && parts.len() == 1;
        let label = part_label(part);
        let clicked = crate::widgets::checkbox_enabled(
            ui,
            !last,
            &mut on,
            label,
            crate::tl!("A language translates at least one thing. Remove the language instead."),
        )
        .clicked();
        dialog::check_help(ui, part_help(part));
        if let Some((_, reason)) = refused.filter(|(at, _)| *at == Some(part)) {
            error_text(ui, reason);
        }
        if clicked {
            switched = Some((part, on));
        }
    }
    switched
}

/// Say that the slides keep the main language, when they do.
fn slides_stay(course: &Course, ui: &mut Ui, parts: &BTreeSet<LanguagePart>) {
    if !parts.contains(&LanguagePart::Slides) {
        ui.label(translate_with(
            "The slides stay in {language}.",
            &[("language", main_name(course))],
        ));
    }
}

/// The list of languages to add from, with a field to find one by its own name, its
/// English name or its tag.
fn known_language_list(
    ui: &mut Ui,
    search: &mut String,
    tag: &mut String,
    taken: impl Fn(&str) -> bool,
) {
    let selected = match language_own_name(tag) {
        Some(name) => drawable_name(ui, tag, name).0,
        None => RichText::new(crate::tl!("Choose a language")),
    };
    let shown = crate::widgets::styled_combo(ui, "course_language_known", 200.0)
        .selected_text(selected)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            // Fonts for the names the interface font has no letters for, once.
            let _ = coursecraft_render::install_ui_picker_fonts(ui.ctx());
            let names: String = known_languages().map(|(_, name)| name).collect();
            super::make_name_drawable(ui, &names);

            let field = crate::widgets::text_field(
                ui,
                TextEdit::singleline(search)
                    .id_salt("course_language_search")
                    .desired_width(f32::INFINITY)
                    .hint_text(crate::tl!("Search languages")),
            );
            let opened = egui::Id::unique("course_language_search_opened");
            let pass = ui.ctx().cumulative_pass_nr();
            let last: u64 = ui.data(|d| d.get_temp(opened)).unwrap_or_default();
            ui.data_mut(|d| d.insert_temp(opened, pass));
            if last.saturating_add(1) < pass {
                field.request_focus();
            }
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let mut found = false;
            for (known, name) in known_languages().filter(|(known, _)| !taken(known)) {
                if !language_matches(search, known, name) {
                    continue;
                }
                let first = !found;
                found = true;
                let (text, drawn) = drawable_name(ui, known, name);
                let english =
                    language_english_name(known).filter(|english| drawn && *english != name);
                let item = ui
                    .horizontal(|ui| {
                        let item = ui.selectable_label(tag.as_str() == known, text);
                        if let Some(english) = english {
                            let p = coursecraft_render::palette(ui.ctx());
                            ui.label(coursecraft_render::small(english).color(p.text_secondary));
                        }
                        item
                    })
                    .inner;
                if item.clicked() || (entered && first && !search.trim().is_empty()) {
                    known.clone_into(tag);
                    ui.close();
                }
            }
            if !found {
                ui.label(crate::tl!("No language matches"));
            }
        });
    if shown.inner.is_none() {
        search.clear();
    }
}

/// A language's own name in a font that has its letters, and `true`; its English name and
/// `false` when no font has them.
fn drawable_name(ui: &Ui, tag: &str, name: &str) -> (RichText, bool) {
    let mut font = egui::TextStyle::Body.resolve(ui.style());
    if let Some(family) = coursecraft_render::picker_font_family(ui.ctx(), tag) {
        font.family = family;
    }
    let drawn = ui.fonts_mut(|fonts| fonts.has_glyphs(&font, name));
    if drawn {
        (RichText::new(name).family(font.family), true)
    } else {
        let english = language_english_name(tag).unwrap_or(tag);
        (RichText::new(english), false)
    }
}

/// Whether what was typed is in the language's own name, its English name or its tag.
pub(crate) fn language_matches(typed: &str, tag: &str, name: &str) -> bool {
    let typed = typed.trim().to_lowercase();
    let has = |text: &str| text.to_lowercase().contains(&typed);
    has(name) || has(tag) || language_english_name(tag).is_some_and(has)
}

/// The form that adds a language: which one, and what is translated.
fn add_form(
    course: &Course,
    state: &mut LanguagesUi,
    ui: &mut Ui,
    (mut tag, mut parts): (String, BTreeSet<LanguagePart>),
    edits: &mut Vec<Edit>,
) {
    let taken = |tag: &str| {
        same_language_tag(course.main_language(), tag) || course.course_language(tag).is_some()
    };
    dialog::section(ui, crate::tl!("Add language"));
    let form = Form::new(ui, &[crate::tl!("Language")]);
    form.row(ui, crate::tl!("Language"), |ui, _| {
        known_language_list(ui, &mut state.search, &mut tag, taken);
        crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut tag)
                .id_salt("course_language_tag")
                .desired_width(90.0)
                .hint_text(TAG_EXAMPLE),
        );
    });
    let wanted = tag.trim().to_owned();
    let reason = if !is_language_tag_valid(&wanted) {
        Some(crate::tl!("Use a tag such as fr, en-GB or pt-BR."))
    } else if taken(&wanted) {
        Some(crate::tl!("The course already has this language"))
    } else {
        None
    };
    match reason.filter(|_| !wanted.is_empty()) {
        Some(reason) => error_text(ui, reason),
        None => form.help(
            ui,
            crate::tl!("Choose it in the list, or type its tag beside it."),
        ),
    }
    dialog::section(ui, crate::tl!("What do you want to translate?"));
    if let Some((part, on)) = part_boxes(ui, &parts, false, None) {
        if on {
            parts.insert(part);
        } else {
            parts.remove(&part);
        }
    }
    slides_stay(course, ui, &parts);
    if let Some((_, reason)) = &state.refused {
        error_text(ui, reason);
    }
    let reason = reason.or_else(|| {
        parts
            .is_empty()
            .then(|| crate::tl!("Choose at least one thing to translate"))
    });
    ui.add_space(coursecraft_render::SPACE_MD);
    let escaped = !egui::Popup::is_any_open(ui.ctx())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let clicked = Actions::new()
        .cancel(crate::tl!("Cancel"))
        .primary_enabled(
            crate::tl!("Add"),
            reason.is_none(),
            reason.unwrap_or_default(),
        )
        .show(ui);
    match clicked {
        Some(Action::Primary) => edits.push(Edit::Add {
            language: wanted,
            parts: parts.clone(),
        }),
        Some(_) => {
            state.form = None;
            state.refused = None;
            return;
        }
        None if escaped => {
            state.form = None;
            state.refused = None;
            return;
        }
        None => {}
    }
    state.form = Some(LanguageForm::Add { tag, parts });
}

/// The language the course is written in: a tag, chosen in the list or typed. It translates
/// nothing.
fn main_language_form(
    course: &Course,
    state: &mut LanguagesUi,
    ui: &mut Ui,
    mut tag: String,
    edits: &mut Vec<Edit>,
) {
    dialog::section(ui, crate::tl!("Main language"));
    let form = Form::new(ui, &[crate::tl!("Language")]);
    form.row(ui, crate::tl!("Language"), |ui, _| {
        language_field(course, ui, &mut state.search, &mut tag);
    });
    let wanted = tag.trim().to_owned();
    let reason = main_language_problem(course, &wanted);
    match reason {
        Some(reason) => error_text(ui, reason),
        None => form.help(ui, main_language_help()),
    }
    if let Some((_, reason)) = &state.refused {
        error_text(ui, reason);
    }
    ui.add_space(coursecraft_render::SPACE_MD);
    let escaped = !egui::Popup::is_any_open(ui.ctx())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let clicked = Actions::new()
        .cancel(crate::tl!("Cancel"))
        .primary_enabled(
            crate::tl!("Change"),
            reason.is_none(),
            reason.unwrap_or_default(),
        )
        .show(ui);
    if clicked == Some(Action::Primary) {
        edits.push(Edit::SetMain(wanted));
    } else if clicked.is_some() || escaped {
        state.form = None;
        state.refused = None;
        return;
    }
    state.form = Some(LanguageForm::Main(tag));
}

/// What the main language is for, under its field.
pub(crate) fn main_language_help() -> &'static str {
    crate::tl!(
        "The language the course is written in. Changing it translates nothing. Screen readers use it too."
    )
}

/// Why this tag cannot be the main language.
pub(crate) fn main_language_problem(course: &Course, tag: &str) -> Option<&'static str> {
    if !is_language_tag_valid(tag) {
        Some(crate::tl!("Use a tag such as fr, en-GB or pt-BR."))
    } else if course.course_language(tag).is_some() {
        Some(crate::tl!("The course already has this language"))
    } else {
        None
    }
}

/// The list of languages, without the ones the course is translated into, and the tag beside
/// it. Returns the tag's field, and whether a language was chosen in the list.
pub(crate) fn language_field(
    course: &Course,
    ui: &mut Ui,
    search: &mut String,
    tag: &mut String,
) -> (egui::Response, bool) {
    let before = tag.clone();
    known_language_list(ui, search, tag, |tag| course.course_language(tag).is_some());
    let chosen = *tag != before;
    let field = crate::widgets::text_field(
        ui,
        TextEdit::singleline(tag)
            .id_salt("main_language_tag")
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(90.0)
            .hint_text(TAG_EXAMPLE),
    );
    (field, chosen)
}

/// The name learners see and what is translated. Each change is stored at once.
fn change_form(
    course: &Course,
    state: &mut LanguagesUi,
    ui: &mut Ui,
    row: &LanguageRow,
    edits: &mut Vec<Edit>,
) {
    dialog::section(ui, &row.name);
    let label = crate::tl!("Name learners see");
    let mut name = state.name.clone().unwrap_or_else(|| row.name.clone());
    let field = Form::new(ui, &[label]).row(ui, label, |ui, _| {
        crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut name)
                .id_salt(("course_language_name", &row.tag))
                .char_limit(MAX_LANGUAGE_NAME_CHARS)
                .desired_width(200.0),
        )
    });
    // Escape also makes the field lose focus: read it first, or that stores the name.
    let escaped = !egui::Popup::is_any_open(ui.ctx())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if field.changed() {
        state.name = Some(name.clone());
    }
    if escaped {
        state.name = None;
    } else if field.lost_focus() && state.name.is_some() {
        edits.push(Edit::Rename {
            language: row.tag.clone(),
            name,
        });
    }
    if let Some((None, reason)) = &state.refused {
        error_text(ui, reason);
    }
    dialog::section(ui, crate::tl!("What do you want to translate?"));
    if let Some((part, on)) = part_boxes(ui, &row.parts, true, state.refused.as_ref()) {
        edits.push(Edit::SetParts {
            language: row.tag.clone(),
            parts: vec![part],
            on,
        });
    }
    slides_stay(course, ui, &row.parts);
    if !row.in_course {
        ui.label(crate::tl!(
            "Now only clips have captions in this language. The first change adds it to the course."
        ));
    }
    ui.add_space(coursecraft_render::SPACE_MD);
    if Actions::new().cancel(crate::tl!("Done")).show(ui).is_some() || escaped {
        edits.push(Edit::Show(TranslationsCategory::Languages));
    }
}

/// Shown in place of a list while the course has no further language.
fn no_language(course: &Course, state: &mut LanguagesUi, ui: &mut Ui) {
    ui.label(translate_with(
        "The course is only in {language}. Add a language to translate it.",
        &[("language", main_name(course))],
    ));
    if add_button(course, state, ui) {
        // `Edit::Show` closes a form: the category changes here.
        state.category = TranslationsCategory::Languages;
    }
}

/// Which language the category is about, with `end` at the end of the row.
fn language_choice<R>(
    course: &Course,
    ui: &mut Ui,
    tag: &str,
    edits: &mut Vec<Edit>,
    end: impl FnOnce(&mut Ui) -> R,
) -> R {
    let label = crate::tl!("Language");
    Form::new(ui, &[label]).row(ui, label, |ui, _| {
        let name = course
            .course_language(tag)
            .map_or(tag, |language| language.display_name());
        crate::widgets::styled_combo(ui, "translations_language", 200.0)
            .selected_text(name)
            .show_ui(ui, |ui| {
                for language in &course.languages {
                    let selected = same_language_tag(&language.tag, tag);
                    if ui
                        .selectable_label(selected, language.display_name())
                        .clicked()
                        && !selected
                    {
                        edits.push(Edit::Choose(language.tag.clone()));
                    }
                }
            });
        ui.with_layout(crate::i18n::trailing_layout(), end).inner
    })
}

/// Say which of the category's parts are off, with the way to switch them on.
/// `true` when all are on.
fn say_what_is_off(
    course: &Course,
    state: &LanguagesUi,
    ui: &mut Ui,
    (tag, parts): (&str, &[LanguagePart]),
    edits: &mut Vec<Edit>,
) -> bool {
    let Some(language) = course.course_language(tag) else {
        return true;
    };
    let off: Vec<LanguagePart> = parts
        .iter()
        .copied()
        .filter(|part| !language.translates(*part))
        .collect();
    let hidden = off.clone();
    let main = ("language", main_name(course));
    let text = match off.as_slice() {
        [] => return true,
        [LanguagePart::Slides] => translate_with("The slides stay in {language}.", &[main]),
        [LanguagePart::Media] => {
            translate_with("The pictures and media stay in {language}.", &[main])
        }
        [LanguagePart::Player] => translate_with("The player stays in {language}.", &[main]),
        [LanguagePart::Captions] => translate_with("The captions stay in {language}.", &[main]),
        several => {
            let words: Vec<&str> = several.iter().map(|part| part_word(*part)).collect();
            translate_with(
                "These stay in {language}: {parts}.",
                &[main, ("parts", &crate::i18n::join_list_str(&words))],
            )
        }
    };
    ui.horizontal(|ui| {
        ui.label(text);
        if ui.button(crate::tl!("Translate it")).clicked() {
            edits.push(Edit::SetParts {
                language: tag.to_owned(),
                parts: off,
                on: true,
            });
        }
    });
    if let Some((_, reason)) = &state.refused {
        error_text(ui, reason);
    }
    say_what_is_not_stored(state, ui, tag, &hidden);
    false
}

/// Name the parts that are off and hold typed texts that were refused: their
/// rows show again once the part is on.
fn say_what_is_not_stored(state: &LanguagesUi, ui: &mut Ui, tag: &str, off: &[LanguagePart]) {
    let parts: Vec<LanguagePart> = state
        .problems
        .keys()
        .filter(|(of, _)| same_language_tag(of, tag))
        .map(|(_, id)| language_part(id))
        .filter(|part| off.contains(part))
        .collect();
    if parts.is_empty() {
        return;
    }
    let words: Vec<&str> = off
        .iter()
        .filter(|part| parts.contains(part))
        .map(|part| part_word(*part))
        .collect();
    let text = translate_with(
        "Not stored in {parts}: {count}",
        &[
            ("parts", &crate::i18n::join_list_str(&words)),
            ("count", &format_integer(parts.len())),
        ],
    );
    error_text(ui, &text);
}

/// The texts of the chosen language. `true` when Translate with AI is asked
/// for.
fn texts_body(editor: &mut Editor, ui: &mut Ui, tag: &str, edits: &mut Vec<Edit>) -> bool {
    let busy = crate::translate_ai::busy_with_another(editor, tag);
    let course = &editor.session.course;
    let state = &mut editor.ui.course.languages;
    let nowhere = state.unstored_nowhere(course);
    if nowhere > 0 {
        let text = translate_with(
            "Not stored, for a language the course no longer has: {count}",
            &[("count", &format_integer(nowhere))],
        );
        error_text(ui, &text);
    }
    if tag.is_empty() {
        no_language(course, state, ui);
        return false;
    }
    let texts = state.texts(course, editor.session.revision, tag);
    let no_ai = if texts.is_empty() {
        Some(crate::tl!("This language has no texts to translate").to_owned())
    } else {
        busy
    };
    let ai = language_choice(course, ui, tag, edits, |ui| {
        ui.add_enabled(
            no_ai.is_none(),
            Button::new(crate::tl!("Translate with AI…")),
        )
        .on_disabled_hover_text(no_ai.unwrap_or_default())
        .clicked()
    });
    let parts = [
        LanguagePart::Slides,
        LanguagePart::Player,
        LanguagePart::Captions,
    ];
    let all_on = say_what_is_off(course, state, ui, (tag, &parts), edits);
    if texts.is_empty() {
        if all_on {
            dialog::intro(ui, crate::tl!("This course has no text to translate."));
        }
        return ai;
    }
    ui.horizontal(|ui| {
        for (list, label) in [
            (LanguagesList::ToTranslate, crate::tl!("To translate")),
            (LanguagesList::AllTexts, crate::tl!("All")),
        ] {
            crate::widgets::radio_value(ui, &mut state.list, list, label);
        }
        let done = texts.len().saturating_sub(to_translate(&texts));
        ui.label(coursecraft_render::small(translate_with(
            "{done} of {total} texts translated",
            &[
                ("done", &format_integer(done)),
                ("total", &format_integer(texts.len())),
            ],
        )));
    });
    let all = state.list == LanguagesList::AllTexts;
    let listed: Vec<&LanguageText> = texts
        .iter()
        // A text being typed stays in the list until it is stored.
        .filter(|text| {
            all || text.state != TextState::Translated
                || state
                    .drafts
                    .contains_key(&(tag.to_owned(), text.id.clone()))
        })
        .collect();
    if listed.is_empty() {
        dialog::intro(ui, crate::tl!("Every text is translated."));
        return ai;
    }
    let height = ui.available_height().max(TEXT_ROW);
    ScrollArea::vertical()
        .id_salt("course_language_texts")
        .max_height(height)
        .auto_shrink([false, false])
        .show_rows(ui, TEXT_ROW, listed.len(), |ui, range| {
            for text in range.filter_map(|index| listed.get(index)) {
                ui.allocate_ui(vec2(ui.available_width(), TEXT_ROW), |ui| {
                    ui.set_min_height(TEXT_ROW);
                    let place = crate::translate_ai::unit_location(course, &text.id);
                    text_row(ui, state, (tag, &place), text, edits);
                });
            }
        });
    ai
}

/// Whether a file of the project can stand in a slot of this kind.
fn fits(role: MediaRole, name: &str) -> bool {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .unwrap_or_default();
    match role {
        MediaRole::Image
        | MediaRole::StateImage
        | MediaRole::StateExtraImage
        | MediaRole::PictureFill
        | MediaRole::ChoicePicture
        | MediaRole::VideoPoster => matches!(
            extension.as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg"
        ),
        MediaRole::Audio => matches!(
            extension.as_str(),
            "mp3" | "wav" | "m4a" | "ogg" | "oga" | "aac" | "flac"
        ),
        MediaRole::Video => crate::is_video_file_name(name),
        MediaRole::Caption => extension == "vtt",
        MediaRole::ResourceFile => true,
        _ => false,
    }
}

/// The files of the chosen language: pictures, sound, video, captions and
/// resources.
fn media_body(editor: &mut Editor, ui: &mut Ui, tag: &str, edits: &mut Vec<Edit>) {
    let course = &editor.session.course;
    let state = &mut editor.ui.course.languages;
    if tag.is_empty() {
        no_language(course, state, ui);
        return;
    }
    language_choice(course, ui, tag, edits, |_| ());
    let parts = [LanguagePart::Media, LanguagePart::Captions];
    let all_on = say_what_is_off(course, state, ui, (tag, &parts), edits);
    let media = state.media(course, editor.session.revision, tag);
    let slots: Vec<&LanguageMedia> = media
        .iter()
        .filter(|slot| {
            !slot.source.is_empty() || slot.src.is_some() || slot.role == MediaRole::Caption
        })
        .collect();
    if slots.is_empty() {
        if all_on {
            dialog::intro(
                ui,
                crate::tl!("The course has no pictures, sound, video or files."),
            );
        }
        return;
    }
    dialog::intro(
        ui,
        crate::tl!("Choose among the files of the project. Add new ones in the media library."),
    );
    let height = ui.available_height().max(FILE_ROW);
    ScrollArea::vertical()
        .id_salt("course_language_files")
        .max_height(height)
        .auto_shrink([false, false])
        .show_rows(ui, FILE_ROW, slots.len(), |ui, range| {
            for slot in range.filter_map(|index| slots.get(index)) {
                ui.allocate_ui(vec2(ui.available_width(), FILE_ROW), |ui| {
                    ui.set_min_height(FILE_ROW);
                    let place = crate::translate_ai::unit_location(course, &slot.slot);
                    file_row(ui, &place, slot, &editor.media, edits);
                });
            }
        });
}

/// One file: its place, the main language's file, and the choice beside it.
fn file_row(
    ui: &mut Ui,
    place: &str,
    slot: &LanguageMedia,
    media: &crate::MediaStore,
    edits: &mut Vec<Edit>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.add(Label::new(RichText::new(place).strong()).truncate());
        if slot.out_of_date {
            ui.label(
                coursecraft_render::small(crate::tl!("The main file changed")).color(p.warning),
            );
        }
    });
    ui.horizontal(|ui| {
        let half = ((ui.available_width() - 12.0) / 2.0).max(80.0);
        ui.allocate_ui(vec2(half, CONTROL_COMPACT), |ui| {
            ui.set_width(half);
            ui.add(Label::new(RichText::new(&slot.source).color(p.text_secondary)).truncate())
                .on_hover_text(&slot.source);
        });
        let current = slot.src.as_deref();
        let same = crate::tl!("Same as the main language");
        let mut picked = None;
        crate::widgets::styled_combo(ui, ("course_language_file", &slot.slot), half)
            .selected_text(current.unwrap_or(same))
            .show_ui(ui, |ui| {
                if ui.selectable_label(current.is_none(), same).clicked() {
                    picked = Some(None);
                }
                for (name, _) in media.iter() {
                    if fits(slot.role, name)
                        && ui
                            .selectable_label(current == Some(name.as_str()), name.as_str())
                            .clicked()
                    {
                        picked = Some(Some(name.clone()));
                    }
                }
            });
        if let Some(src) = picked
            && (src.as_deref() != current || slot.out_of_date)
        {
            edits.push(Edit::File {
                slot: slot.slot.clone(),
                src,
            });
        }
    });
}

/// Translation files. They work for a course without further languages too.
fn files_body(
    editor: &mut Editor,
    ui: &mut Ui,
    tag: &str,
    edits: &mut Vec<Edit>,
    asked: &mut Asked,
) {
    let ready = editor.file_ops_available;
    let course = &editor.session.course;
    let state = &mut editor.ui.course.languages;
    if tag.is_empty() {
        no_language(course, state, ui);
    } else {
        files_language(course, state, ui, tag, edits);
    }
    let why = crate::tl!("Opening and saving files is desktop-only in this version");
    let language = course
        .course_language(tag)
        .filter(|_| !state.other_language)
        .map(|language| language.display_name());
    dialog::section(ui, crate::tl!("Export"));
    dialog::intro(
        ui,
        crate::tl!("Writes a file with the texts, to translate it outside CourseCraft."),
    );
    asked.export = ui
        .add_enabled(ready, Button::new(crate::tl!("Export…")))
        .on_disabled_hover_text(why)
        .clicked();
    dialog::section(ui, crate::tl!("Import"));
    let help = match language {
        Some(name) => translate_with(
            "Reads a translated file into {language}. The main language stays as it is.",
            &[("language", name)],
        ),
        None if tag.is_empty() => crate::tl!(
            "Reads a translated file. While the course has one language, its texts replace those of the course."
        )
        .to_owned(),
        None => crate::tl!(
            "Reads a translated file into the language the file is for. Add that language first."
        )
        .to_owned(),
    };
    dialog::intro(ui, &help);
    asked.import = ui
        .add_enabled(ready, Button::new(crate::tl!("Import…")))
        .on_disabled_hover_text(why)
        .clicked();
}

/// The language of the files, or another one, which the file names.
fn files_language(
    course: &Course,
    state: &mut LanguagesUi,
    ui: &mut Ui,
    tag: &str,
    edits: &mut Vec<Edit>,
) {
    let label = crate::tl!("Language");
    let other = crate::tl!("Another language");
    let chosen = course
        .course_language(tag)
        .filter(|_| !state.other_language)
        .map(|language| language.tag.as_str());
    let name = chosen
        .and_then(|tag| course.course_language(tag))
        .map_or(other, |language| language.display_name());
    Form::new(ui, &[label]).row(ui, label, |ui, _| {
        crate::widgets::styled_combo(ui, "translations_file_language", 200.0)
            .selected_text(name)
            .show_ui(ui, |ui| {
                for language in &course.languages {
                    let selected = chosen == Some(language.tag.as_str());
                    if ui
                        .selectable_label(selected, language.display_name())
                        .clicked()
                    {
                        state.other_language = false;
                        edits.push(Edit::Choose(language.tag.clone()));
                    }
                }
                if ui.selectable_label(chosen.is_none(), other).clicked() {
                    state.other_language = true;
                }
            });
    });
}
