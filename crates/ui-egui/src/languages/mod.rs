//! The languages of a course: what the author changes in them, the language the
//! canvas shows, and translating the texts of an object on the canvas. The
//! Translations window is in [`window`].

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use coursecraft_course::{
    Course, CourseLanguage, LanguagePart, ObjectKind, Slide, apply_caption_parts, same_language_tag,
};
use coursecraft_format::languages::{
    LanguageMedia, LanguageText, TextState, component_text_prefix, course_for_language_file,
    course_for_language_package, course_in_language, editable_text, first_language_problem,
    from_editable, language_media, language_problem, language_texts, plain_text,
};
use coursecraft_render::SlideTransform;
use egui::{Label, Rect, RichText, ScrollArea, TextEdit, Ui, pos2, vec2};
use serde_json::json;

use crate::{Editor, dialog};

mod window;

#[cfg(test)]
pub(crate) use window::TEXT_ROW;
#[cfg(test)]
pub(crate) use window::language_matches;

use window::{LanguageForm, LanguageRow, language_rows};
pub(crate) use window::{export_prompt_closed, show_translations_window};
pub(crate) use window::{language_field, main_language_help, main_language_problem};

const FIELD_HEIGHT: f32 = 44.0;

/// The side categories of the Translations window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TranslationsCategory {
    /// The languages of the course and what is translated in each.
    #[default]
    Languages,
    Texts,
    Media,
    /// Translation files: export and import.
    Files,
}

/// Which texts the window lists for the chosen language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LanguagesList {
    /// Texts that show the main language.
    #[default]
    ToTranslate,
    AllTexts,
}

/// Plain message shown when an author tries to edit a text in another language
/// before that object or field has any text in the main language.
pub(crate) const ADD_MAIN_LANGUAGE_TEXT_FIRST: &str =
    crate::i18n::looked_up_later("Add the text in the main language first.");

/// How Properties should show and edit one translatable text field while the
/// canvas shows another language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PropertyTranslation {
    /// The field has a translation unit in the shown language.
    Unit {
        language: String,
        unit_id: String,
        /// Editable text in the shown language (empty when not translated yet).
        value: String,
        /// Raw main-language text (for `from_editable` and hint text).
        source: String,
    },
    /// The canvas shows another language where this part is translated, but the
    /// main language has no text here yet so there is no unit to translate.
    NeedsMainLanguage,
}

impl PropertyTranslation {
    /// Editable version of the main-language text, for use as field hint text.
    #[must_use]
    pub(crate) fn hint(&self) -> Option<String> {
        match self {
            Self::Unit { source, .. } => Some(editable_text(source, source)),
            Self::NeedsMainLanguage => None,
        }
    }
}

/// Draw the plain notice in a Properties row that cannot be translated yet.
pub(crate) fn show_needs_main_language_notice(ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    ui.add(
        Label::new(
            coursecraft_render::small(crate::tl!(ADD_MAIN_LANGUAGE_TEXT_FIRST))
                .color(p.text_secondary),
        )
        .wrap(),
    );
}

/// In a window that edits the main language: say so while the canvas shows another.
pub(crate) fn show_main_language_note(editor: &Editor, ui: &mut Ui) {
    let languages = &editor.ui.languages;
    if languages.canvas_language(&editor.session.course).is_some() {
        let p = coursecraft_render::palette(ui.ctx());
        ui.label(coursecraft_render::small(crate::tl!("Main language")).color(p.text_secondary));
    }
}

/// The same, for a field too small to take the note: it shows on the pointer.
pub(crate) fn hint_main_language(editor: &Editor, field: &egui::Response) {
    let languages = &editor.ui.languages;
    if languages.canvas_language(&editor.session.course).is_some() {
        field.clone().on_hover_text(crate::tl!("Main language"));
    }
}

/// Build the `language.set_text` command for a translated Properties text field.
#[must_use]
pub(crate) fn set_property_translation_action(
    language: &str,
    unit_id: &str,
    source: &str,
    typed: &str,
) -> (&'static str, serde_json::Value) {
    let stored = (!typed.trim().is_empty()).then(|| from_editable(source, typed));
    (
        "language.set_text",
        json!({
            "language": language,
            "id": unit_id,
            "text": stored,
        }),
    )
}

/// Unit id of one field of an object on a slide, master or component.
#[must_use]
pub(crate) fn object_unit_id(
    course: &Course,
    slide_id: &str,
    object_id: &str,
    field: &str,
) -> String {
    let owner = if course.master(slide_id).is_some() {
        "master"
    } else if course.component(slide_id).is_some() {
        "component"
    } else {
        "slide"
    };
    format!("{owner}/{slide_id}/object/{object_id}/{field}")
}

/// Resolve how Properties should handle `unit_id` when the canvas shows `tag`.
/// Returns `None` when the main language should be edited normally (that part is
/// turned off for `tag`, or `tag` is not offered).
#[must_use]
pub(crate) fn property_translation_in(
    course: &Course,
    texts: &[LanguageText],
    tag: &str,
    unit_id: &str,
    part: LanguagePart,
) -> Option<PropertyTranslation> {
    let language = course.course_language(tag)?;
    if !language.is_offered() || !language.translates(part) {
        return None;
    }
    let find = |id: &str| texts.iter().find(|t| t.id == id);
    let found = find(unit_id)
        .or_else(|| component_text_prefix(course, unit_id).and_then(|comp_id| find(&comp_id)));
    Some(match found {
        Some(text) => {
            let stored = text.text.as_deref().unwrap_or_default();
            PropertyTranslation::Unit {
                language: language.tag.clone(),
                unit_id: text.id.clone(),
                value: editable_text(&text.source, stored),
                source: text.source.clone(),
            }
        }
        None => PropertyTranslation::NeedsMainLanguage,
    })
}

/// Resolve [`PropertyTranslation`] using the editor's cached language texts.
#[must_use]
pub(crate) fn property_translation(
    editor: &mut Editor,
    unit_id: &str,
    part: LanguagePart,
) -> Option<PropertyTranslation> {
    let tag = editor
        .ui
        .languages
        .canvas_language(&editor.session.course)?
        .to_owned();
    let revision = editor.session.revision;
    let texts = editor
        .ui
        .course
        .languages
        .texts(&editor.session.course, revision, &tag);
    property_translation_in(&editor.session.course, &texts, &tag, unit_id, part)
}

/// Snapshot of the canvas language and its cached text units for syncing, drawing
/// and flushing Properties fields without mutably borrowing `Editor`.
#[derive(Clone, Copy)]
pub(crate) struct PropertyLanguage<'a> {
    pub(crate) course: &'a Course,
    pub(crate) tag: &'a str,
    pub(crate) texts: &'a [LanguageText],
}

impl<'a> PropertyLanguage<'a> {
    #[must_use]
    pub(crate) fn resolve(&self, unit_id: &str, part: LanguagePart) -> Option<PropertyTranslation> {
        property_translation_in(self.course, self.texts, self.tag, unit_id, part)
    }

    #[must_use]
    pub(crate) fn object(
        &self,
        slide_id: &str,
        object_id: &str,
        field: &str,
    ) -> Option<PropertyTranslation> {
        let id = object_unit_id(self.course, slide_id, object_id, field);
        self.resolve(&id, LanguagePart::Slides)
    }

    #[must_use]
    pub(crate) fn slide(
        &self,
        slide_id: &str,
        field: &str,
        part: LanguagePart,
    ) -> Option<PropertyTranslation> {
        let id = format!("slide/{slide_id}/{field}");
        self.resolve(&id, part)
    }

    pub(crate) fn sync_field(translation: Option<PropertyTranslation>, buf: &mut String) {
        match translation {
            Some(PropertyTranslation::Unit { value, .. }) => *buf = value,
            Some(PropertyTranslation::NeedsMainLanguage) => buf.clear(),
            None => {}
        }
    }

    /// Returns `true` when `translation` handled the field (either emitting
    /// `language.set_text` if changed, or suppressing a main-language write
    /// when `NeedsMainLanguage`). Returns `false` when the main language should
    /// be flushed normally.
    pub(crate) fn flush_field(
        translation: Option<PropertyTranslation>,
        buf: &str,
        actions: &mut Vec<(&'static str, serde_json::Value)>,
    ) -> bool {
        match translation {
            Some(PropertyTranslation::Unit {
                language,
                unit_id,
                value,
                source,
            }) => {
                if buf != value {
                    actions.push(set_property_translation_action(
                        &language, &unit_id, &source, buf,
                    ));
                }
                true
            }
            Some(PropertyTranslation::NeedsMainLanguage) => true,
            None => false,
        }
    }
}

/// What the canvas translation popup is anchored to.
#[derive(Debug, Clone, PartialEq)]
enum CanvasTarget {
    Object(String),
    Question { rect: Rect },
}

/// The texts being translated on the canvas.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CanvasTranslation {
    slide: String,
    target: CanvasTarget,
    /// The texts whose ids match this prefix (or exact id when not ending in `/`).
    prefix: String,
    /// When translating a question's answer block, skip the prompt unit.
    skip_prompt: bool,
    /// The pass it opened in: the press that opened it does not close it.
    pass: u64,
    /// The cursor has been put in its first field.
    focused: bool,
}

impl CanvasTranslation {
    fn matches(&self, id: &str) -> bool {
        if self.skip_prompt && id == format!("slide/{}/question/prompt", self.slide) {
            return false;
        }
        if self.prefix.ends_with('/') {
            id.starts_with(&self.prefix)
        } else {
            id == self.prefix
                || id
                    .strip_prefix(&self.prefix)
                    .is_some_and(|rest| rest.starts_with('/'))
        }
    }
}

#[derive(Debug)]
struct ShownCourse {
    revision: u64,
    tag: String,
    course: Arc<Course>,
}

/// Lists of the course as it is now, one for each language that is shown. The
/// window and the canvas can show different ones at once.
#[derive(Debug)]
struct ByLanguage<T> {
    revision: u64,
    lists: BTreeMap<String, Arc<Vec<T>>>,
}

impl<T> Default for ByLanguage<T> {
    fn default() -> Self {
        Self {
            revision: 0,
            lists: BTreeMap::new(),
        }
    }
}

impl<T> ByLanguage<T> {
    fn get(&mut self, revision: u64, tag: &str, collect: impl FnOnce() -> Vec<T>) -> Arc<Vec<T>> {
        if self.revision != revision {
            self.lists.clear();
            self.revision = revision;
        }
        if let Some(list) = self.lists.get(tag) {
            return Arc::clone(list);
        }
        let list = Arc::new(collect());
        self.lists.insert(tag.to_owned(), Arc::clone(&list));
        list
    }
}

/// Fast content hash of the typed language drafts for caching dirty checks.
fn fingerprint_drafts(drafts: &BTreeMap<TextKey, String>) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    mix(&(drafts.len() as u64).to_le_bytes());
    for ((tag, id), text) in drafts {
        mix(tag.as_bytes());
        mix(&[0]);
        mix(id.as_bytes());
        mix(&[0]);
        mix(text.as_bytes());
        mix(&[0xff]);
    }
    h
}

/// A text in one further language: the language's tag and the text's id.
type TextKey = (String, String);

/// Why a typed text could not be stored, and the course revision it was tried
/// at: the same course refuses it again.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Problem {
    revision: u64,
    /// Not refused: only its language is missing.
    no_language: bool,
    reason: String,
}

/// What closes once the author has answered about the texts it would lose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Closing {
    Window,
    /// The translations open on the canvas.
    Canvas,
}

#[derive(Debug)]
struct ShownRows {
    revision: u64,
    rows: Arc<Vec<LanguageRow>>,
}

/// State of the languages of the open course.
#[derive(Debug, Default)]
pub struct LanguagesUi {
    /// Whether the Translations window is open.
    pub open: bool,
    pub category: TranslationsCategory,
    /// The further language chosen in the window.
    pub chosen: Option<String>,
    /// Which texts the window lists.
    pub list: LanguagesList,
    /// The further language the canvas shows; `None` for the main one.
    pub(crate) canvas: Option<String>,
    pub(crate) translating: Option<CanvasTranslation>,
    /// The language being added or changed, in place of the list of languages.
    form: Option<LanguageForm>,
    /// The name being typed in the form.
    name: Option<String>,
    /// The language to remove, while the window asks.
    removing: Option<String>,
    /// Why the last change of a language was refused, and the part it was of.
    refused: Option<(Option<LanguagePart>, String)>,
    /// Export and import go by the language of the file, not by the chosen one.
    other_language: bool,
    /// The export prompt was opened from the window, which comes back after it.
    exporting: bool,
    /// Typed texts not stored yet. One that was refused stays here until it is
    /// stored, or the author agrees to lose it.
    drafts: BTreeMap<TextKey, String>,
    /// The typed texts that could not be stored.
    problems: BTreeMap<TextKey, Problem>,
    /// What is typed to find a language in the list of those to add.
    search: String,
    /// What closes when the author agrees to lose the refused texts.
    closing: Option<Closing>,
    /// The further languages at the last look, to tell a new tag from another
    /// language ([`follow_tags`]).
    seen: Option<(u64, Vec<CourseLanguage>)>,
    shown_course: Option<ShownCourse>,
    shown_texts: ByLanguage<LanguageText>,
    shown_media: ByLanguage<LanguageMedia>,
    shown_rows: Option<ShownRows>,
    /// Cached draft-dirty state keyed by `(course_revision, course_epoch, drafts_fingerprint)`.
    drafts_dirty_cache: Cell<Option<(u64, u64, u64, bool)>>,
}

impl LanguagesUi {
    /// The further language the canvas shows, while learners can pick it.
    #[must_use]
    pub fn canvas_language<'a>(&self, course: &'a Course) -> Option<&'a str> {
        let language = course.course_language(self.canvas.as_deref()?)?;
        language.is_offered().then_some(language.tag.as_str())
    }

    /// The further language the canvas shows when slide texts are translated in it.
    #[must_use]
    pub fn canvas_slide_language<'a>(&self, course: &'a Course) -> Option<&'a str> {
        let language = course.course_language(self.canvas.as_deref()?)?;
        (language.is_offered() && language.translates(LanguagePart::Slides))
            .then_some(language.tag.as_str())
    }

    /// Whether the box that translates a text on the canvas is open. It owns the keyboard.
    #[must_use]
    pub(crate) fn canvas_box_open(&self) -> bool {
        self.translating.is_some()
    }

    /// The course as the canvas draws it, when that is not the main language.
    pub(crate) fn canvas_course(&mut self, course: &Course, revision: u64) -> Option<Arc<Course>> {
        let tag = self.canvas_language(course)?;
        if let Some(shown) = &self.shown_course
            && shown.revision == revision
            && shown.tag == tag
        {
            return Some(Arc::clone(&shown.course));
        }
        let shown = Arc::new(course_in_language(course, tag)?);
        self.shown_course = Some(ShownCourse {
            revision,
            tag: tag.to_owned(),
            course: Arc::clone(&shown),
        });
        Some(shown)
    }

    /// The texts of a further language.
    pub(crate) fn texts(
        &mut self,
        course: &Course,
        revision: u64,
        tag: &str,
    ) -> Arc<Vec<LanguageText>> {
        self.shown_texts.get(revision, tag, || {
            language_texts(course, tag).unwrap_or_default()
        })
    }

    /// The files of a further language.
    pub(crate) fn media(
        &mut self,
        course: &Course,
        revision: u64,
        tag: &str,
    ) -> Arc<Vec<LanguageMedia>> {
        self.shown_media.get(revision, tag, || {
            language_media(course, tag).unwrap_or_default()
        })
    }

    /// How many typed texts could not be stored, also those of a language the
    /// course has no more.
    fn unstored(&self) -> usize {
        self.problems.len()
    }

    fn unstored_in(&self, tag: &str) -> usize {
        self.problems
            .keys()
            .filter(|(of, _)| same_language_tag(of, tag))
            .count()
    }

    /// The typed texts that could not be stored and have no language any more.
    fn unstored_nowhere(&self, course: &Course) -> usize {
        self.problems
            .keys()
            .filter(|(of, _)| course.course_language(of).is_none())
            .count()
    }

    /// True when the form of a new language holds a typed tag.
    fn typed_new_language(&self) -> bool {
        matches!(&self.form, Some(LanguageForm::Add { tag, .. }) if !tag.trim().is_empty())
    }

    /// True when a blocking confirmation dialog for languages (such as losing
    /// refused canvas translations) is open.
    #[must_use]
    pub(crate) fn has_blocking_modal(&self) -> bool {
        self.closing.is_some() || self.removing.is_some()
    }

    /// True when the Translations window or canvas translation popup holds
    /// typed text, a refused text, or an unsaved language name/add draft.
    #[must_use]
    pub(crate) fn has_unsaved_drafts(&self, course: &Course, revision: u64, epoch: u64) -> bool {
        if !self.open && self.translating.is_none() {
            return false;
        }
        if !self.problems.is_empty() {
            return true;
        }
        if let Some(name) = &self.name {
            let saved = match &self.form {
                Some(LanguageForm::Change(tag)) => course
                    .course_language(tag)
                    .and_then(|l| l.name.as_deref())
                    .unwrap_or(""),
                _ => "",
            };
            if name.trim() != saved {
                return true;
            }
        }
        if self.typed_new_language() {
            return true;
        }
        if self.drafts.is_empty() {
            return false;
        }
        let fingerprint = fingerprint_drafts(&self.drafts);
        if let Some((cached_rev, cached_epoch, cached_fp, dirty)) = self.drafts_dirty_cache.get()
            && cached_rev == revision
            && cached_epoch == epoch
            && cached_fp == fingerprint
        {
            return dirty;
        }
        // `self.drafts` is a BTreeMap keyed by `(tag, id)`, so all drafts for one
        // language are contiguous. Read each language's texts at most once.
        let mut current_tag: Option<&str> = None;
        let mut sources: HashMap<String, String> = HashMap::new();
        let mut dirty = false;
        for ((tag, id), typed) in &self.drafts {
            if current_tag != Some(tag.as_str()) {
                current_tag = Some(tag.as_str());
                sources.clear();
                if self.shown_texts.revision == revision
                    && let Some(cached) = self.shown_texts.lists.get(tag.as_str())
                {
                    for item in cached.iter() {
                        sources.insert(item.id.clone(), item.source.clone());
                    }
                } else {
                    #[cfg(debug_assertions)]
                    crate::unsaved_check_counts::note_language_texts_scan();
                    if let Some(list) = language_texts(course, tag) {
                        for item in list {
                            sources.insert(item.id, item.source);
                        }
                    }
                }
            }
            let stored = course
                .course_language(tag)
                .and_then(|lang| lang.texts.get(id))
                .map(|entry| entry.text.as_str())
                .unwrap_or("");
            let source = sources.get(id.as_str()).map(String::as_str).unwrap_or("");
            if typed != &editable_text(source, stored) {
                dirty = true;
                break;
            }
        }
        self.drafts_dirty_cache
            .set(Some((revision, epoch, fingerprint, dirty)));
        dirty
    }

    /// A language has a new tag: what the window keeps for it goes along.
    fn retag(&mut self, old: &str, new: &str) {
        fn moved<T>(map: &mut BTreeMap<TextKey, T>, old: &str, new: &str) {
            let all = std::mem::take(map).into_iter();
            map.extend(all.map(|((tag, id), value)| {
                let tag = if tag == old { new.to_owned() } else { tag };
                ((tag, id), value)
            }));
        }
        moved(&mut self.drafts, old, new);
        moved(&mut self.problems, old, new);
        let form = match &mut self.form {
            Some(LanguageForm::Change(tag)) => Some(tag),
            _ => None,
        };
        for tag in [self.chosen.as_mut(), self.removing.as_mut(), form]
            .into_iter()
            .flatten()
        {
            if tag == old {
                new.clone_into(tag);
            }
        }
    }

    /// Forget what was typed in some of the texts.
    fn forget(&mut self, gone: impl Fn(&TextKey) -> bool) {
        self.drafts.retain(|key, _| !gone(key));
        self.problems.retain(|key, _| !gone(key));
    }

    /// Show the form of a new language.
    pub(crate) fn show_add_form(&mut self) {
        // A tag typed before another category was picked is still there.
        if !self.typed_new_language() {
            self.form = Some(LanguageForm::add());
        }
        self.refused = None;
    }

    /// Close the form for another place in the window. One that adds a language and
    /// holds a typed tag stays; only its Cancel drops the tag.
    fn leave_form(&mut self) {
        if !self.typed_new_language() {
            self.form = None;
        }
    }

    /// Show the form that changes one language.
    pub(crate) fn edit_language(&mut self, tag: &str) {
        self.form = Some(LanguageForm::Change(tag.to_owned()));
        self.name = None;
        self.refused = None;
    }

    /// The further languages as the window lists them.
    fn rows(&mut self, course: &Course, revision: u64) -> Arc<Vec<LanguageRow>> {
        if let Some(shown) = &self.shown_rows
            && shown.revision == revision
        {
            return Arc::clone(&shown.rows);
        }
        let rows = Arc::new(language_rows(course));
        self.shown_rows = Some(ShownRows {
            revision,
            rows: Arc::clone(&rows),
        });
        rows
    }
}

/// The dragged slide (new frames, main texts) with the texts of `shown`.
pub(crate) fn dragged_with_texts(dragged: &Slide, shown: &Slide) -> Slide {
    let mut out = dragged.clone();
    let base = out.objects.iter_mut();
    let layers = out
        .layers
        .iter_mut()
        .flat_map(|layer| layer.objects.iter_mut());
    for object in base.chain(layers) {
        let Some((translated, _)) = shown.object(&object.id) else {
            continue;
        };
        match (&mut object.kind, &translated.kind) {
            (ObjectKind::Shape { text, .. }, ObjectKind::Shape { text: new, .. }) => {
                text.clone_from(new);
            }
            (
                kind @ (ObjectKind::Text { .. }
                | ObjectKind::Button { .. }
                | ObjectKind::Table { .. }
                | ObjectKind::Chart { .. }),
                new,
            ) => kind.clone_from(new),
            _ => {}
        }
    }
    out
}

/// Something the window or the canvas asks for, done once the frame is drawn.
enum Edit {
    Text {
        id: String,
        typed: String,
    },
    /// Keep a translation whose main text changed.
    StillRight {
        id: String,
        text: String,
    },
    File {
        slot: String,
        src: Option<String>,
    },
    /// Show another language in the window, once what is typed is stored.
    Choose(String),
    /// Show another category, once what is typed is stored.
    Show(TranslationsCategory),
    Add {
        language: String,
        parts: BTreeSet<LanguagePart>,
    },
    Rename {
        language: String,
        name: String,
    },
    /// Switch parts of a language on or off, in one step.
    SetParts {
        language: String,
        parts: Vec<LanguagePart>,
        on: bool,
    },
    Remove(String),
    ShowOnCanvas(Option<String>),
    /// Say which language the course is written in.
    SetMain(String),
}

impl Edit {
    /// Whether it changes what the window shows. What was typed until now is
    /// of what it showed before, and is stored first.
    fn moves_on(&self) -> bool {
        matches!(
            self,
            Self::Choose(_) | Self::Show(_) | Self::Add { .. } | Self::SetParts { .. }
        )
    }
}

impl Editor {
    /// Open the Translations window where the author left it.
    pub fn open_translations(&mut self) {
        self.open_translations_at(self.ui.languages.category, None);
    }

    /// Open the Translations window at one category, for one of the course's
    /// further languages; `None` keeps the one chosen last.
    pub fn open_translations_at(&mut self, category: TranslationsCategory, tag: Option<&str>) {
        self.flush_pending_edits();
        follow_tags(self);
        close_translation(self);
        // A name that is refused stays in its field.
        if self.ui.languages.open && !settle(self) {
            return;
        }
        forget_gone_texts(self);
        let tag = tag
            .and_then(|tag| self.session.course.course_language(tag))
            .map(|language| language.tag.clone());
        let state = &mut self.ui.course.languages;
        if tag.is_some() {
            choose(state, tag);
            state.other_language = false;
        }
        state.open = true;
        state.category = category;
        state.leave_form();
        state.name = None;
        state.removing = None;
        state.refused = None;
        state.closing = None;
    }

    /// Show the canvas, and Preview, in one of the further languages learners
    /// can pick; `None`, or any other tag, for the main one.
    pub fn show_canvas_language(&mut self, tag: Option<&str>) {
        self.flush_pending_edits();
        let tag = tag
            .and_then(|tag| self.session.course.course_language(tag))
            .filter(|language| language.is_offered())
            .map(|language| language.tag.clone());
        if self.ui.languages.canvas == tag {
            return;
        }
        close_translation(self);
        self.ui.languages.canvas = tag;
        // The revision is the same, and the texts are not.
        self.ui.canvas_compose_cache = crate::ui_state::CanvasComposeCache::default();
    }

    /// The course as the canvas and Preview show it.
    pub(crate) fn shown_course(&self) -> std::borrow::Cow<'_, Course> {
        let course = &self.session.course;
        self.ui
            .languages
            .canvas_language(course)
            .and_then(|tag| course_in_language(course, tag))
            .map_or_else(|| with_caption_parts(course), std::borrow::Cow::Owned)
    }
}

/// The course in its main language, with the caption tracks learners get.
fn with_caption_parts(course: &Course) -> std::borrow::Cow<'_, Course> {
    if !course.languages.iter().any(CourseLanguage::changes_tracks) {
        return std::borrow::Cow::Borrowed(course);
    }
    let mut shown = course.clone();
    apply_caption_parts(&mut shown);
    std::borrow::Cow::Owned(shown)
}

impl Editor {
    /// The part of the course to publish, in the language chosen in the
    /// Publish dialog, or in all of them. A further language by itself has a
    /// course id of its own.
    ///
    /// # Errors
    /// When the scene or slide is gone, or the course would not play in a
    /// language that goes into the package.
    pub fn course_to_publish(
        &self,
        scope: &coursecraft_course::PublishScope,
    ) -> Result<Course, String> {
        self.course_for(scope, true)
    }

    /// [`Editor::course_to_publish`] for a file in one language, a video or a
    /// document: the chosen language, else the main one.
    ///
    /// # Errors
    /// As for [`Editor::course_to_publish`], for that language alone.
    pub fn course_to_export(
        &self,
        scope: &coursecraft_course::PublishScope,
    ) -> Result<Course, String> {
        self.course_for(scope, false)
    }

    fn course_for(
        &self,
        scope: &coursecraft_course::PublishScope,
        holds_all: bool,
    ) -> Result<Course, String> {
        let course = self.session.course.scoped_for_publish(scope)?;
        let one = self.publish_language();
        // What is wrong in the main language is said by the publisher itself.
        if course.first_error().is_none() {
            let problem = match one {
                Some(tag) => language_problem(&course, tag),
                None if holds_all => first_language_problem(&course),
                None => None,
            };
            if let Some(problem) = problem {
                return Err(problem.to_string());
            }
        }
        if holds_all {
            let one = one.and_then(|tag| course_for_language_package(&course, tag));
            return Ok(one.unwrap_or(course));
        }
        // A video or a document is in one language: the chosen one, else the main.
        let tag = one.unwrap_or_else(|| self.session.course.main_language());
        Ok(course_for_language_file(&course, tag).unwrap_or(course))
    }

    /// The one language to publish, while the course has several.
    fn publish_language(&self) -> Option<&str> {
        let tag = self.ui.publish.language.as_deref()?;
        let choices = self.session.course.language_choices();
        let several = choices.len() > 1;
        choices
            .into_iter()
            .map(|(known, _)| known)
            .find(|known| several && same_language_tag(known, tag))
    }

    /// The name of the published file: the title, and the language when one was
    /// chosen, so the packages of a course do not replace each other.
    #[must_use]
    pub fn publish_file_title(&self, course: &Course) -> String {
        match self.publish_language() {
            Some(tag) => format!("{} {tag}", course.title),
            None => course.title.clone(),
        }
    }
}

/// The Publish dialog's language row. A course in one language has none.
pub(crate) fn publish_row(editor: &mut Editor, ui: &mut Ui, form: &dialog::Form, busy: bool) {
    use crate::publish::{PublishDestination, PublishStandard};
    let course = &editor.session.course;
    if !course.several_languages() {
        return;
    }
    let publish = &editor.ui.publish;
    let with_player = publish.standard != PublishStandard::Cartridge
        && matches!(
            publish.destination,
            PublishDestination::Lms | PublishDestination::Web | PublishDestination::Review
        );
    let choices = course.language_choices();
    let main = choices.first().map_or("", |(_, name)| *name);
    let all = if with_player {
        crate::tl!("All, learners choose")
    } else {
        main
    };
    let chosen = editor.publish_language();
    let shown = chosen
        .and_then(|tag| choices.iter().find(|(known, _)| *known == tag))
        .map_or(all, |(_, name)| *name);
    let mut picked = None;
    form.row(ui, crate::tl!("Language"), |ui, _| {
        ui.add_enabled_ui(!busy, |ui| {
            crate::widgets::styled_combo(
                ui,
                "publish_language_combo",
                crate::widgets::COMBO_MIN_WIDTH,
            )
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if ui.selectable_label(chosen.is_none(), all).clicked() {
                    picked = Some(None);
                }
                for (tag, name) in choices.iter().skip(usize::from(!with_player)) {
                    if ui.selectable_label(chosen == Some(*tag), *name).clicked() {
                        picked = Some(Some((*tag).to_owned()));
                    }
                }
            });
        })
        .response
        .on_disabled_hover_text(crate::tl!("Wait for publishing to finish"));
    });
    if let Some(language) = picked {
        editor.ui.publish.language = language;
    }
}

fn apply(editor: &mut Editor, tag: &str, edit: Edit) {
    match edit {
        Edit::Text { id, typed } => store_text(editor, tag, &id, &typed),
        Edit::StillRight { id, text } => {
            editor.run(
                "language.set_text",
                json!({ "language": tag, "id": id, "text": text }),
            );
        }
        Edit::File { slot, src } => {
            editor.run(
                "language.set_file",
                json!({ "language": tag, "slot": slot, "src": src }),
            );
        }
        Edit::Choose(other) => {
            if settle(editor) {
                choose(&mut editor.ui.languages, Some(other));
            }
        }
        Edit::Show(category) => {
            if settle(editor) {
                let state = &mut editor.ui.languages;
                state.category = category;
                state.leave_form();
                state.name = None;
                state.refused = None;
            }
        }
        Edit::Add { language, parts } => {
            let params = json!({ "language": language, "parts": parts });
            if change_language(editor, "language.add", params, None) {
                let state = &mut editor.ui.languages;
                state.form = None;
                choose(state, Some(language));
            }
        }
        Edit::Rename { language, name } => {
            rename(editor, &language, &name);
        }
        Edit::SetParts {
            language,
            parts,
            on,
        } => set_parts(editor, &language, &parts, on),
        Edit::Remove(language) => {
            if editor
                .run("language.remove", json!({ "language": language }))
                .is_some()
            {
                let state = &mut editor.ui.languages;
                state.forget(|(of, _)| same_language_tag(of, &language));
                if same_language_tag(&language, tag) {
                    choose(state, None);
                }
            }
        }
        Edit::ShowOnCanvas(tag) => editor.show_canvas_language(tag.as_deref()),
        Edit::SetMain(language) => {
            let same = editor.session.course.language.as_deref() == Some(language.as_str());
            if same
                || change_language(
                    editor,
                    "course.update",
                    json!({ "language": language }),
                    None,
                )
            {
                editor.ui.languages.form = None;
            }
        }
    }
}

fn choose(state: &mut LanguagesUi, tag: Option<String>) {
    state.chosen = tag;
    state.refused = None;
}

/// Run a command on a language of the course, and keep the reason in the
/// window when it is refused.
fn change_language(
    editor: &mut Editor,
    command: &str,
    params: serde_json::Value,
    part: Option<LanguagePart>,
) -> bool {
    let done = editor.run(command, params).is_some();
    let reason = (!done).then(|| (part, last_error(editor)));
    editor.ui.languages.refused = reason;
    done
}

fn last_error(editor: &Editor) -> String {
    editor
        .ui
        .last_error
        .as_ref()
        .map(|(message, _)| message.clone())
        .unwrap_or_default()
}

/// Give a language the name learners see. A name that says what it said
/// changes nothing. One known only from caption tracks is added with it. A
/// refused one stays in its field: `false`.
fn rename(editor: &mut Editor, language: &str, name: &str) -> bool {
    let revision = editor.session.revision;
    let rows = editor
        .ui
        .course
        .languages
        .rows(&editor.session.course, revision);
    let row = rows
        .iter()
        .find(|row| same_language_tag(&row.tag, language));
    let name = name.trim();
    let done = match row {
        Some(row) if name != row.name && (row.in_course || !name.is_empty()) => {
            if row.in_course {
                let params = json!({ "language": language, "name": name });
                change_language(editor, "language.update", params, None)
            } else {
                let params = json!({ "language": language, "name": name, "parts": row.parts });
                change_language(editor, "language.add", params, None)
            }
        }
        _ => true,
    };
    if done {
        editor.ui.languages.name = None;
    }
    done
}

/// Switch parts of a language on or off, once what is typed is stored: a text
/// of a part that goes off has no field any more. One known only from caption
/// tracks is added with what is on now.
fn set_parts(editor: &mut Editor, language: &str, changed: &[LanguagePart], on: bool) {
    if !settle(editor) {
        return;
    }
    let revision = editor.session.revision;
    let rows = editor
        .ui
        .course
        .languages
        .rows(&editor.session.course, revision);
    let Some(row) = rows
        .iter()
        .find(|row| same_language_tag(&row.tag, language))
    else {
        return;
    };
    let mut parts = row.parts.clone();
    if on {
        parts.extend(changed);
    } else {
        parts.retain(|part| !changed.contains(part));
    }
    let first = changed.first().copied();
    if row.in_course {
        let params = json!({ "language": language, "parts": parts });
        change_language(editor, "language.update", params, first);
    } else {
        let mut params = json!({ "language": language, "parts": parts });
        if let (Some(name), Some(map)) = (&row.track_name, params.as_object_mut()) {
            map.insert("name".to_owned(), json!(name));
        }
        change_language(editor, "language.add", params, first);
    }
}

/// The slide's title and its new translation, when the text is that of a title
/// box that reads like it. A title translated in other words keeps them.
fn title_too(
    course: &Course,
    texts: &[LanguageText],
    text: &LanguageText,
    typed: Option<&str>,
) -> Option<(String, Option<String>)> {
    let (slide_id, field) = text.id.strip_prefix("slide/")?.split_once('/')?;
    let object = field.strip_prefix("object/")?.strip_suffix("/text")?;
    let box_of_title = course.slide_title_object(course.play_slide(slide_id)?)?;
    if box_of_title.id != object {
        return None;
    }
    let id = format!("slide/{slide_id}/title");
    let title = texts.iter().find(|text| text.id == id)?;
    // A title has no line breaks; its box may.
    let words = |marked: &str| {
        let plain = plain_text(marked);
        plain.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let now = title
        .text
        .as_deref()
        .filter(|_| title.state == TextState::Translated)
        .map(words);
    let follows = now.is_none() || now == text.text.as_deref().map(words);
    let new = typed.map(words);
    if words(&text.source) != words(&title.source) || !follows || new == now {
        return None;
    }
    let new = new.map(|new| from_editable(&title.source, &new));
    Some((id, new))
}

/// Store one typed text. A refused one stays in its field with the reason.
fn store_text(editor: &mut Editor, tag: &str, id: &str, typed: &str) {
    let revision = editor.session.revision;
    let texts = editor
        .ui
        .course
        .languages
        .texts(&editor.session.course, revision, tag);
    let key = (tag.to_owned(), id.to_owned());
    let state = &mut editor.ui.languages;
    let Some(text) = texts.iter().find(|text| text.id == id) else {
        // A refused text waits for its part, or its language, to be back.
        if !state.problems.contains_key(&key) {
            state.drafts.remove(&key);
        }
        return;
    };
    let before = state.problems.get(&key).cloned();
    if before
        .as_ref()
        .is_some_and(|problem| problem.revision == revision)
    {
        return;
    }
    let shown_error = editor.ui.last_error.clone();
    let errors = editor.ui.error_history.len();
    let typed = typed_text(text, typed);
    if typed == text.text {
        editor.ui.languages.forget(|known| *known == key);
        return;
    }
    let title = title_too(&editor.session.course, &texts, text, typed.as_deref());
    let own = json!({ "language": tag, "id": id, "text": typed });
    let stored = match title {
        None => editor.run(SET_TEXT, own).is_some(),
        Some((title, text)) => {
            let title = json!({ "language": tag, "id": title, "text": text });
            let steps = [(SET_TEXT.to_owned(), own), (SET_TEXT.to_owned(), title)];
            editor
                .run_batch_named(Some(crate::tl!("Translate text")), &steps)
                .is_some()
        }
    };
    if stored {
        editor.ui.languages.forget(|known| *known == key);
    } else {
        let problem = Problem {
            revision,
            no_language: false,
            // Its place is beside it in plain words.
            reason: last_error(editor).replacen(&format!("{id}: "), "", 1),
        };
        // Tried again without the author asking: the same reason is no news.
        if before.is_some_and(|before| before.reason == problem.reason) {
            editor.ui.last_error = shown_error;
            editor.ui.error_history.truncate(errors);
        }
        editor.ui.languages.problems.insert(key, problem);
    }
}

/// Store every text still in its field, and try the refused ones again when
/// the course has changed.
fn store_drafts(editor: &mut Editor) {
    for ((tag, id), typed) in editor.ui.languages.drafts.clone() {
        store_text(editor, &tag, &id, &typed);
    }
}

/// Store what is typed in the translation box open on the canvas, so Save and
/// Preview do not miss it.
pub(crate) fn store_canvas_drafts(editor: &mut Editor) {
    if editor.ui.languages.translating.is_some() {
        store_drafts(editor);
    }
}

/// Whether the translation box open on the canvas holds texts not stored yet.
pub(crate) fn has_canvas_drafts(editor: &Editor) -> bool {
    editor.ui.languages.translating.is_some() && !editor.ui.languages.drafts.is_empty()
}

/// What [`has_canvas_drafts`] speaks of, to tell new typing from old.
pub(crate) fn hash_canvas_drafts(editor: &Editor, hasher: &mut impl std::hash::Hasher) {
    use std::hash::Hash;
    editor.ui.languages.drafts.hash(hasher);
}

/// The commands [`store_canvas_drafts`] would run on `course`, without running them.
pub(crate) fn canvas_draft_commands(
    editor: &Editor,
    course: &Course,
) -> Vec<(&'static str, serde_json::Value)> {
    let mut commands = Vec::new();
    if !has_canvas_drafts(editor) {
        return commands;
    }
    for ((tag, id), typed) in &editor.ui.languages.drafts {
        let texts = language_texts(course, tag).unwrap_or_default();
        let Some(text) = texts.iter().find(|text| &text.id == id) else {
            continue;
        };
        let typed = typed_text(text, typed);
        if typed == text.text {
            continue;
        }
        if let Some((title, new)) = title_too(course, &texts, text, typed.as_deref()) {
            let params = json!({ "language": tag, "id": title, "text": new });
            commands.push((SET_TEXT, params));
        }
        let params = json!({ "language": tag, "id": id, "text": typed });
        commands.push((SET_TEXT, params));
    }
    commands
}

const SET_TEXT: &str = "language.set_text";

/// The translation a typed field stands for: none when it is blank.
fn typed_text(text: &LanguageText, typed: &str) -> Option<String> {
    (!typed.trim().is_empty()).then(|| from_editable(&text.source, typed))
}

/// Keep what is typed with its language when another program gives that
/// language a new tag, and count what is typed for one that is gone.
pub(crate) fn follow_tags(editor: &mut Editor) {
    let revision = editor.session.revision;
    let course = &editor.session.course;
    let state = &mut editor.ui.course.languages;
    if !state.open && state.translating.is_none() && state.drafts.is_empty() {
        state.seen = None;
        return;
    }
    if state.seen.as_ref().is_some_and(|(at, _)| *at == revision) {
        return;
    }
    fn base(tag: &str) -> &str {
        tag.split('-').next().unwrap_or(tag)
    }
    let before = state.seen.take().map_or_else(Vec::new, |(_, seen)| seen);
    for (index, old) in before.iter().enumerate() {
        // The same language: in the same place, with the same texts, under a tag
        // that is new. After a removal the next language takes the place. With
        // nothing stored the texts tell nothing, and only a tag of the same
        // language is a new one for it.
        let has_own = !old.texts.is_empty() || !old.media.is_empty();
        let same = course.course_language(&old.tag).or_else(|| {
            course
                .languages
                .get(index)
                .filter(|new| new.texts == old.texts && new.media == old.media)
                .filter(|new| has_own || base(&new.tag).eq_ignore_ascii_case(base(&old.tag)))
                .filter(|new| {
                    !before
                        .iter()
                        .any(|old| same_language_tag(&old.tag, &new.tag))
                })
        });
        if let Some(new) = same.filter(|new| new.tag != old.tag) {
            state.retag(&old.tag, &new.tag);
        }
    }
    // Back again, for example by an undo: a typed text like any other.
    state
        .problems
        .retain(|(tag, _), problem| !problem.no_language || course.course_language(tag).is_none());
    let gone: Vec<TextKey> = state
        .drafts
        .keys()
        .filter(|key| course.course_language(&key.0).is_none() && !state.problems.contains_key(key))
        .cloned()
        .collect();
    for key in gone {
        let reason = crate::tl!("The course no longer has this language.").to_owned();
        let problem = Problem {
            revision,
            no_language: true,
            reason,
        };
        state.problems.insert(key, problem);
    }
    state.seen = Some((revision, course.languages.clone()));
}

/// Store what is typed before its fields go. A refused text is kept with its
/// reason. `false` when the name of a language is refused: its field stays.
fn settle(editor: &mut Editor) -> bool {
    store_drafts(editor);
    let state = &editor.ui.languages;
    if let Some(LanguageForm::Change(language)) = state.form.clone()
        && let Some(name) = state.name.clone()
    {
        return rename(editor, &language, &name);
    }
    true
}

/// Forget the refused texts a language does not have any more: they have no
/// field to go back to, also with every part on. Those of a language that is
/// gone itself stay, to be asked about.
fn forget_gone_texts(editor: &mut Editor) {
    let state = &mut editor.ui.course.languages;
    if state.problems.is_empty() {
        return;
    }
    let mut course = editor.session.course.clone();
    for language in &mut course.languages {
        language.off.clear();
    }
    for language in &course.languages {
        let tag = &language.tag;
        if state.unstored_in(tag) == 0 {
            continue;
        }
        let known: BTreeSet<String> = language_texts(&course, tag)
            .unwrap_or_default()
            .into_iter()
            .map(|text| text.id)
            .collect();
        state.forget(|(of, id)| same_language_tag(of, tag) && !known.contains(id));
    }
}

/// Ask before refused texts are lost with the window, or with the translations
/// open on the canvas.
pub(crate) fn ask_before_closing(editor: &mut Editor, ctx: &egui::Context) {
    let Some(closing) = editor.ui.languages.closing else {
        return;
    };
    let count = match closing {
        Closing::Window => {
            let state = &editor.ui.languages;
            let form = usize::from(state.name.is_some() || state.typed_new_language());
            state.unstored().saturating_add(form)
        }
        Closing::Canvas => canvas_unstored(editor).len(),
    };
    if count == 0 {
        editor.ui.languages.closing = None;
        return;
    }
    let answer = dialog::confirm_blocking(
        ctx,
        egui::Id::unique("lose_translations"),
        crate::tl!("Texts not stored"),
        &crate::i18n::trn_count(
            count,
            "{n} text could not be stored. Close and lose it?",
            "{n} texts could not be stored. Close and lose them?",
        ),
        dialog::Actions::new()
            .cancel(crate::tl!("Keep editing"))
            .danger(crate::tl!("Close and lose")),
    );
    let Some(answer) = answer else {
        return;
    };
    let lost = canvas_unstored(editor);
    let state = &mut editor.ui.course.languages;
    state.closing = None;
    match (answer == dialog::Action::Primary, closing) {
        (true, Closing::Window) => {
            state.drafts.clear();
            state.problems.clear();
            state.name = None;
            state.form = None;
            state.open = false;
        }
        (true, Closing::Canvas) => {
            state.forget(|key| lost.contains(key));
            close_translation(editor);
        }
        (false, Closing::Window) => {
            // Back to what needs the author, unless it is in view.
            let form = state.typed_new_language();
            let in_view = state.name.is_some()
                || form && state.category == TranslationsCategory::Languages
                || state.category == TranslationsCategory::Texts
                    && state
                        .chosen
                        .as_deref()
                        .is_some_and(|tag| state.unstored_in(tag) > 0);
            let tag = state
                .problems
                .keys()
                .map(|(tag, _)| tag)
                .find(|tag| editor.session.course.course_language(tag).is_some())
                .cloned();
            if !in_view && form {
                state.category = TranslationsCategory::Languages;
            } else if !in_view {
                editor.open_translations_at(TranslationsCategory::Texts, tag.as_deref());
            }
        }
        (false, Closing::Canvas) => {}
    }
}

/// The refused texts of the translations open on the canvas.
fn canvas_unstored(editor: &Editor) -> BTreeSet<TextKey> {
    let state = &editor.ui.languages;
    let (Some(open), Some(tag)) = (
        &state.translating,
        state.canvas_language(&editor.session.course),
    ) else {
        return BTreeSet::new();
    };
    state
        .problems
        .keys()
        .filter(|(of, id)| same_language_tag(of, tag) && open.matches(id))
        .cloned()
        .collect()
}

fn state_label(state: TextState) -> Option<&'static str> {
    match state {
        TextState::Translated => None,
        TextState::Missing => Some("Not translated"),
        TextState::OutOfDate => Some("The main text changed"),
        TextState::Broken => Some("A placeholder or a blank is missing, or it is too long"),
    }
}

/// One text: its place and state, the main text, and the field.
fn text_row(
    ui: &mut Ui,
    state: &mut LanguagesUi,
    (tag, place): (&str, &str),
    text: &LanguageText,
    edits: &mut Vec<Edit>,
) -> egui::Response {
    let p = coursecraft_render::palette(ui.ctx());
    let key = (tag.to_owned(), text.id.clone());
    ui.horizontal(|ui| {
        ui.add(Label::new(RichText::new(place).strong()).truncate());
        if let Some(problem) = state.problems.get(&key) {
            let reason = coursecraft_render::small(&problem.reason).color(p.danger);
            ui.add(Label::new(reason).truncate());
        } else if let Some(label) = state_label(text.state) {
            ui.label(coursecraft_render::small(crate::tl!(label)).color(p.warning));
        }
        if text.state == TextState::OutOfDate
            && let Some(old) = &text.text
            && ui
                .small_button(crate::tl!("Still right"))
                .on_hover_text(crate::tl!(
                    "Keep this translation for the main text as it is now"
                ))
                .clicked()
        {
            edits.push(Edit::StillRight {
                id: text.id.clone(),
                text: old.clone(),
            });
        }
    });
    ui.horizontal(|ui| {
        let half = ((ui.available_width() - 12.0) / 2.0).max(80.0);
        let source = editable_text(&text.source, &text.source);
        ui.allocate_ui(vec2(half, FIELD_HEIGHT), |ui| {
            ui.set_width(half);
            // Cut short, the label shows its whole text on the pointer by itself.
            ui.add(Label::new(RichText::new(&source).color(p.text_secondary)).truncate());
        });
        let stored = text.text.as_deref().unwrap_or_default();
        let mut typed = state
            .drafts
            .get(&key)
            .cloned()
            .unwrap_or_else(|| editable_text(&text.source, stored));
        // Two rows high: a longer text scrolls in its field.
        let field = ScrollArea::vertical()
            .id_salt(("course_language_field", &key))
            .max_width(half)
            .max_height(FIELD_HEIGHT)
            .min_scrolled_height(FIELD_HEIGHT)
            .show(ui, |ui| {
                crate::widgets::text_field_sized(
                    ui,
                    [half, FIELD_HEIGHT],
                    TextEdit::multiline(&mut typed)
                        .id_salt(("course_language_text", &key))
                        .desired_rows(2)
                        .hint_text(crate::tl!("Translation")),
                )
            })
            .inner;
        if field.changed() {
            state.problems.remove(&key);
            state.drafts.insert(key.clone(), typed.clone());
        }
        if field.lost_focus() && state.drafts.contains_key(&key) {
            edits.push(Edit::Text {
                id: text.id.clone(),
                typed,
            });
        }
        if let Some(problem) = state.problems.get(&key) {
            field
                .clone()
                .on_hover_text(RichText::new(&problem.reason).color(p.danger));
        }
        field
    })
    .inner
}

/// While the canvas shows a further language with slide texts enabled, open the
/// translations of an object, or of one cell of a table, instead of its main text.
/// When the object has no main-language text unit yet, shows a plain notice and
/// still returns `true` so the main language is never edited silently.
/// Returns `false` only when the canvas shows the main language (or slide texts
/// are off for the shown language), or for a freshly created placeholder.
pub(crate) fn translate_in_place(
    editor: &mut Editor,
    object: &str,
    cell: Option<(usize, usize)>,
) -> bool {
    let course = &editor.session.course;
    let Some(tag) = editor.ui.languages.canvas_slide_language(course) else {
        return false;
    };
    let tag = tag.to_owned();
    let slide = editor.selection.slide.clone();
    let fresh = editor
        .ui
        .fresh_placeholder
        .as_ref()
        .is_some_and(|(s, o, _)| *s == slide && o == object);
    if fresh {
        return false;
    }
    let owner = if course.master(&slide).is_some() {
        "master"
    } else if course.component(&slide).is_some() {
        "component"
    } else {
        "slide"
    };
    let mut prefix = format!("{owner}/{slide}/object/{object}/");
    if let Some((row, column)) = cell {
        prefix.push_str(&format!("table/{row}/{column}/"));
    }
    let revision = editor.session.revision;
    let texts = editor
        .ui
        .course
        .languages
        .texts(&editor.session.course, revision, &tag);
    let listed = |prefix: &str| texts.iter().any(|text| text.id.starts_with(prefix));
    if !listed(&prefix) {
        // A copy that reads as its component shows the component's translation.
        match component_text_prefix(&editor.session.course, &prefix) {
            Some(component) if listed(&component) => prefix = component,
            _ => {
                close_translation(editor);
                editor.set_status(crate::tl!(ADD_MAIN_LANGUAGE_TEXT_FIRST));
                return true;
            }
        }
    }
    editor.selection.set_many([object.to_owned()]);
    close_translation(editor);
    editor.ui.languages.translating = Some(CanvasTranslation {
        slide,
        target: CanvasTarget::Object(object.to_owned()),
        prefix,
        skip_prompt: false,
        pass: 0,
        focused: false,
    });
    true
}

/// While the canvas shows a further language with slide texts enabled, open the
/// translations of a question item (prompt, choice, or answer block) on the
/// canvas instead of opening the main-language Question panel.
pub(crate) fn translate_question_in_place(
    editor: &mut Editor,
    item_key: &str,
    item_rect: Rect,
) -> bool {
    let course = &editor.session.course;
    let Some(tag) = editor.ui.languages.canvas_slide_language(course) else {
        return false;
    };
    let tag = tag.to_owned();
    let slide = editor.selection.slide.clone();
    let (prefix, skip_prompt) = if item_key == crate::canvas::question_items::PROMPT_KEY {
        (format!("slide/{slide}/question/prompt"), false)
    } else if let Some(choice_id) = item_key.strip_prefix("qi:choice:") {
        (format!("slide/{slide}/question/choice/{choice_id}"), false)
    } else if item_key == crate::canvas::question_items::ROWS_KEY {
        (format!("slide/{slide}/question/"), true)
    } else {
        (format!("slide/{slide}/question/"), false)
    };
    let candidate = CanvasTranslation {
        slide,
        target: CanvasTarget::Question { rect: item_rect },
        prefix,
        skip_prompt,
        pass: 0,
        focused: false,
    };
    let revision = editor.session.revision;
    let texts = editor
        .ui
        .course
        .languages
        .texts(&editor.session.course, revision, &tag);
    close_translation(editor);
    if !texts.iter().any(|text| candidate.matches(&text.id)) {
        editor.set_status(crate::tl!(ADD_MAIN_LANGUAGE_TEXT_FIRST));
        return true;
    }
    editor.ui.languages.translating = Some(candidate);
    true
}

/// Store and close the translations open on the canvas. A refused text is kept
/// for the next time its field shows, here or in the window.
fn close_translation(editor: &mut Editor) {
    if editor.ui.languages.translating.take().is_none() {
        return;
    }
    store_drafts(editor);
}

/// Mark the objects of the slide with a text that shows the main language.
fn mark_untranslated(editor: &mut Editor, ui: &Ui, t: &SlideTransform, tag: &str) {
    let course = &editor.session.course;
    let texts = editor
        .ui
        .course
        .languages
        .texts(course, editor.session.revision, tag);
    let slide_id = editor.selection.slide.as_str();
    let Some(slide) = course.slide(slide_id) else {
        return;
    };
    let layer = editor.selection.layer.as_deref();
    let objects = match layer.and_then(|id| slide.layer(id)) {
        Some(layer) => &layer.objects,
        None => &slide.objects,
    };
    let is_open = |id: &str| {
        ["slide", "master", "component"].iter().any(|owner| {
            id.strip_prefix(owner)
                .and_then(|rest| rest.strip_prefix('/'))
                .and_then(|rest| rest.strip_prefix(slide_id))
                .is_some_and(|rest| rest.starts_with("/object/"))
        })
    };
    let open: std::collections::HashSet<&str> = texts
        .iter()
        .filter(|text| text.state != TextState::Translated && is_open(&text.id))
        .filter_map(|text| text.id.split('/').nth(3))
        .collect();
    let colour = coursecraft_render::palette(ui.ctx()).warning;
    for object in objects.iter().filter(|o| open.contains(o.id.as_str())) {
        let frame = object.frame;
        let rect = t.to_screen_rect(Rect::from_min_size(
            pos2(frame.x, frame.y),
            vec2(frame.w, frame.h),
        ));
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::ZERO,
            egui::Stroke::new(1.5, colour),
            egui::StrokeKind::Outside,
        );
    }
}

/// The marks and the open translations over the canvas.
pub(crate) fn show_on_canvas(editor: &mut Editor, ui: &Ui, t: &SlideTransform) {
    follow_tags(editor);
    let course = &editor.session.course;
    let Some(tag) = editor
        .ui
        .languages
        .canvas_language(course)
        .map(ToOwned::to_owned)
    else {
        close_translation(editor);
        return;
    };
    mark_untranslated(editor, ui, t, &tag);
    let Some(open) = editor.ui.languages.translating.clone() else {
        return;
    };
    let course = &editor.session.course;
    let slide = course
        .slide(&open.slide)
        .filter(|_| editor.selection.slide == open.slide);
    let anchor_rect = match (&open.target, slide) {
        (CanvasTarget::Object(object_id), Some(slide)) => {
            slide.object(object_id).map(|(object, _)| {
                let frame = object.frame;
                Rect::from_min_size(pos2(frame.x, frame.y), vec2(frame.w, frame.h))
            })
        }
        (CanvasTarget::Question { rect }, Some(slide)) if slide.question.is_some() => Some(*rect),
        _ => None,
    };
    let Some(anchor_rect) = anchor_rect else {
        close_translation(editor);
        return;
    };
    let rect = t.to_screen_rect(anchor_rect);
    let revision = editor.session.revision;
    let state = &mut editor.ui.course.languages;
    let texts = state.texts(course, revision, &tag);
    let mut edits = Vec::new();
    let mut first_field = None;
    let width = rect.width().clamp(380.0, 620.0);
    let height = (ui.ctx().content_rect().height() - 40.0).clamp(80.0, 320.0);
    let area = egui::Area::new(egui::Id::unique("course_language_canvas"))
        .fixed_pos(rect.left_top())
        .constrain(true)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(width);
                // The room of the box is its own, not the size it had for the last object.
                ui.set_max_height(height);
                ScrollArea::vertical().max_height(height).show(ui, |ui| {
                    for text in texts.iter().filter(|t| open.matches(&t.id)) {
                        let place = crate::translate_ai::unit_location(course, &text.id);
                        let field = text_row(ui, state, (&tag, &place), text, &mut edits);
                        first_field.get_or_insert(field);
                    }
                });
            });
        });
    // The first pass only measures the box, and a field there cannot keep the cursor.
    if !open.focused
        && let Some(field) = first_field
    {
        if field.has_focus() {
            if let Some(open) = &mut state.translating {
                open.focused = true;
            }
        } else {
            field.request_focus();
            ui.ctx().request_repaint();
        }
    }
    for edit in edits {
        apply(editor, &tag, edit);
    }
    let pass = ui.ctx().cumulative_pass_nr();
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let outside = ui.input(|i| {
        i.pointer.primary_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|pos| !area.response.rect.contains(pos))
    });
    if open.pass == 0 {
        if let Some(open) = &mut editor.ui.languages.translating {
            open.pass = pass;
        }
    } else if (escape || outside) && editor.ui.languages.closing.is_none() {
        store_drafts(editor);
        if canvas_unstored(editor).is_empty() {
            close_translation(editor);
        } else {
            editor.ui.languages.closing = Some(Closing::Canvas);
        }
    }
}

/// Put the canvas back on the main language once the one it shows is no longer
/// offered: the globe would not list it, and after an undo or a part switched
/// on again it must not come back by itself.
pub(crate) fn leave_hidden_language(editor: &mut Editor) {
    let state = &editor.ui.languages;
    if state.canvas.is_some() && state.canvas_language(&editor.session.course).is_none() {
        editor.show_canvas_language(None);
    }
}

/// The room the bare globe takes at the far end of the status bar, for what
/// stands before it; none in a course that has no globe.
pub(crate) fn globe_room(course: &Course) -> f32 {
    if course.several_languages() {
        GLOBE_ALONE
    } else {
        0.0
    }
}

/// The width of the globe without the language's name.
const GLOBE_ALONE: f32 = 30.0;

/// The longest language name the status bar writes out before it is cut.
const GLOBE_NAME_WIDTH: f32 = 160.0;

/// The status bar's globe: the language shown, at the far end of `bar`. With
/// less than 140 px of room it is the globe alone, and it is never left out. A
/// course in one language has none.
pub(crate) fn show_status(editor: &mut Editor, ui: &mut Ui, bar: Rect) {
    if !editor.session.course.several_languages() {
        return;
    }
    let choices: Vec<(String, String)> = editor
        .session
        .course
        .language_choices()
        .into_iter()
        .map(|(tag, name)| (tag.to_owned(), name.to_owned()))
        .collect();
    let current = editor
        .ui
        .languages
        .canvas_language(&editor.session.course)
        .unwrap_or_else(|| editor.session.course.main_language())
        .to_owned();
    let name = choices
        .iter()
        .find(|(tag, _)| *tag == current)
        .map_or(current.as_str(), |(_, name)| name.as_str());
    make_name_drawable(ui, name);
    let response = globe_button(ui, name, bar);
    if egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response)) {
        for (_, name) in &choices {
            make_name_drawable(ui, name);
        }
    }
    let by_keyboard = response.clicked() && !response.clicked_by(egui::PointerButton::Primary);
    let was_open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let mut picked = None;
    let mut picked_by_keyboard = false;
    let mut window = false;
    let shown = egui::Popup::menu(&response).show(|ui| {
        for (index, (tag, name)) in choices.iter().enumerate() {
            let marked = *tag == current;
            let item = crate::widgets::radio(ui, marked, name.as_str());
            // Opened from the keyboard, the menu takes it.
            if marked && by_keyboard {
                item.request_focus();
            }
            if item.clicked() {
                picked = Some((index > 0).then(|| tag.clone()));
                picked_by_keyboard = !item.clicked_by(egui::PointerButton::Primary);
                ui.close();
            }
        }
        ui.separator();
        if ui.button(crate::tl!("Translations…")).clicked() {
            window = true;
            ui.close();
        }
    });
    // Closed from the keyboard, the keyboard is back on the globe.
    let escaped = was_open && ui.input(|i| i.key_pressed(egui::Key::Escape));
    if picked_by_keyboard || escaped && shown.is_some() {
        response.request_focus();
    }
    response.on_hover_text(crate::tl!("The language the canvas and Preview show"));
    if let Some(tag) = picked {
        editor.show_canvas_language(tag.as_deref());
    }
    if window {
        editor.open_translations();
    }
}

/// Look for an installed font for the letters of a language's name that the interface font
/// does not have.
fn make_name_drawable(ui: &Ui, name: &str) {
    let family = egui::TextStyle::Body.resolve(ui.style()).family;
    coursecraft_render::ensure_family_coverage(ui.ctx(), &family, name);
}

/// A pill with the globe, the language's name and a caret, or the globe alone.
fn globe_button(ui: &mut Ui, name: &str, bar: Rect) -> egui::Response {
    const PAD: f32 = 8.0;
    const GLOBE: f32 = 14.0;
    const GAP: f32 = 5.0;
    let p = coursecraft_render::palette(ui.ctx());
    let galley = |ui: &Ui, text: RichText, width: f32| {
        egui::WidgetText::from(text).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            width,
            egui::TextStyle::Small,
        )
    };
    let room = ui.available_width();
    let words = (room >= 140.0).then(|| {
        let text = coursecraft_render::small(name).color(p.text_secondary);
        let caret = coursecraft_render::icon(coursecraft_render::Icon::CaretDown, 10.0);
        (
            galley(ui, text, GLOBE_NAME_WIDTH.min(room - 60.0)),
            galley(ui, caret.color(p.text_secondary), GLOBE_NAME_WIDTH),
        )
    });
    let width = words.as_ref().map_or(GLOBE_ALONE, |(name, caret)| {
        PAD * 2.0 + GLOBE + GAP + name.size().x + GAP + caret.size().x
    });
    let size = vec2(width, 24.0);
    let rect = if room >= width {
        ui.allocate_exact_size(size, egui::Sense::hover()).0
    } else {
        // What stands before it has taken the bar: it goes over that.
        let trailing = ui.layout().main_dir() == egui::Direction::RightToLeft;
        let x = if trailing {
            bar.right() - width
        } else {
            bar.left()
        };
        Rect::from_min_size(pos2(x, bar.center().y - size.y / 2.0), size)
    };
    let id = egui::Id::unique("language_globe");
    let response = ui.interact(rect, id, egui::Sense::click());
    let label = crate::i18n::translate_with("Language shown: {language}", &[("language", name)]);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
    let bg = if response.is_pointer_button_down_on() {
        p.pressed
    } else if response.hovered() {
        p.hover
    } else {
        p.input
    };
    let border = if response.hovered() {
        p.border_strong
    } else {
        p.border
    };
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(12),
        bg,
        egui::Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    crate::widgets::paint_focus_ring(ui, rect, 12, &response);
    // The globe leads, on the side the interface language starts at.
    let rtl = crate::i18n::is_rtl();
    let mut used = PAD;
    let mut place = |width: f32| {
        let x = if rtl {
            rect.right() - used - width
        } else {
            rect.left() + used
        };
        used += width + GAP;
        x
    };
    let globe = Rect::from_min_size(
        pos2(place(GLOBE), rect.center().y - GLOBE / 2.0),
        vec2(GLOBE, GLOBE),
    );
    crate::welcome::paint_globe(ui.painter(), globe, p.text_secondary);
    if let Some((name, caret)) = words {
        for galley in [name, caret] {
            let at = pos2(
                place(galley.size().x),
                rect.center().y - galley.size().y / 2.0,
            );
            ui.painter().galley(at, galley, p.text_secondary);
        }
    }
    crate::widgets::with_pointer(response, true)
}

#[cfg(all(test, debug_assertions))]
mod draft_check_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn has_unsaved_drafts_reads_each_language_at_most_once_and_caches_unchanged_state() {
        let mut course = Course::from_json(
            &json!({
                "schema_version": 1,
                "id": "lang-perf",
                "title": "Course Title",
                "language": "en",
                "languages": [
                    { "tag": "fr", "name": "Français" },
                    { "tag": "de", "name": "Deutsch" }
                ],
                "scenes": [{
                    "id": "sc1",
                    "title": "Scene",
                    "slides": [{
                        "id": "s1",
                        "title": "Slide One",
                        "duration_ms": 5000,
                        "objects": [
                            { "id": "t1", "kind": { "type": "text", "text": "One" }, "frame": { "x": 10, "y": 10, "w": 200, "h": 40 } },
                            { "id": "t2", "kind": { "type": "text", "text": "Two" }, "frame": { "x": 10, "y": 60, "w": 200, "h": 40 } },
                            { "id": "t3", "kind": { "type": "text", "text": "Three" }, "frame": { "x": 10, "y": 110, "w": 200, "h": 40 } },
                            { "id": "t4", "kind": { "type": "text", "text": "Four" }, "frame": { "x": 10, "y": 160, "w": 200, "h": 40 } }
                        ]
                    }]
                }]
            })
            .to_string(),
        )
        .expect("course");
        let fr_units = language_texts(&course, "fr").expect("fr units");
        let de_units = language_texts(&course, "de").expect("de units");
        assert!(fr_units.len() >= 5, "expected multiple translatable units");

        let mut ui = LanguagesUi {
            open: true,
            ..LanguagesUi::default()
        };
        // Populate drafts matching stored (empty) values across both languages so the loop
        // must inspect every draft rather than stopping on the first entry.
        for u in &fr_units {
            ui.drafts
                .insert(("fr".to_owned(), u.id.clone()), String::new());
        }
        for u in &de_units {
            ui.drafts
                .insert(("de".to_owned(), u.id.clone()), String::new());
        }

        crate::unsaved_check_counts::reset_all();
        assert!(!ui.has_unsaved_drafts(&course, 1, 1));
        assert_eq!(
            crate::unsaved_check_counts::language_texts_scan_count(),
            2,
            "language_texts must be read at most once per language across all drafts"
        );

        // Repeated calls with unchanged revision and drafts hit the cache (0 scans).
        for _ in 0..10 {
            assert!(!ui.has_unsaved_drafts(&course, 1, 1));
        }
        assert_eq!(
            crate::unsaved_check_counts::language_texts_scan_count(),
            2,
            "unchanged revision + drafts must not re-scan language_texts"
        );

        // Editing one draft immediately reports dirty without stale cache.
        ui.drafts.insert(
            ("fr".to_owned(), fr_units[0].id.clone()),
            "Titre traduit".to_owned(),
        );
        assert!(ui.has_unsaved_drafts(&course, 1, 1));
        // Updating the stored value and bumping revision updates the cache cleanly.
        if let Some(fr) = course.languages.iter_mut().find(|l| l.tag == "fr") {
            fr.texts.insert(
                fr_units[0].id.clone(),
                coursecraft_course::Translation {
                    text: "Titre traduit".to_owned(),
                    source: fr_units[0].source.clone(),
                },
            );
        }
        assert!(!ui.has_unsaved_drafts(&course, 2, 1));
    }
}
