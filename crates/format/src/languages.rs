//! A course in one of its languages (`docs/spec/course-model.md` › Several
//! languages).
//!
//! Translations are stored by the unit ids of [`crate::xliff`], the one list
//! of translatable texts. [`course_in_language`] resolves them into an
//! ordinary course in one language, which every player, renderer, check and
//! publisher takes as it is.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

use coursecraft_course::{
    CHROME_STRINGS, Course, CourseLanguage, LanguageFile, LanguageFileState, LanguagePart,
    MAX_COURSE_ID_CHARS, MAX_LANGUAGE_MEDIA, MAX_LANGUAGE_TEXTS, MAX_LANGUAGES_BYTES, MediaRole,
    ShownLanguage, Slide, Translation, align_paragraph_starts, apply_caption_parts,
    apply_language_media, is_language_tag_valid, language_file_state, language_media_slots,
    language_part, player_label_language, remove_captions_off, same_language_tag,
    slide_media_slots,
};

use crate::xliff::{
    ExportUnit, ImportReport, MAX_UNIT_BYTES, ParsedText, TextSegment, XliffDocument,
    collect_slide_units, collect_units, escape_marker_text, exceeds_chart_limit,
    is_earlier_label_default, parse_marked_text, placeholders_match, same_blanks, same_source,
    set_text, unit_id_for_issue_path,
};

/// Why a text shows the main language, or that it does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextState {
    Translated,
    /// No translation yet.
    Missing,
    /// The main language's text changed since it was translated.
    OutOfDate,
    /// The translation lost a `%name%`, a `{name}` or a word bank blank.
    Broken,
}

impl TextState {
    /// The id commands and the command line use.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::Translated => "translated",
            Self::Missing => "missing",
            Self::OutOfDate => "out_of_date",
            Self::Broken => "broken",
        }
    }
}

/// One translatable text of a course and where it stands in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageText {
    pub id: String,
    /// The main language's text now, in marker form.
    pub source: String,
    /// The stored translation in marker form, also when it is not shown.
    pub text: Option<String>,
    pub state: TextState,
}

/// One media slot of a course and its file in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageMedia {
    pub slot: String,
    pub role: MediaRole,
    /// The main language's file now; empty for none.
    pub source: String,
    /// The language's own file, also when it is not used.
    pub src: Option<String>,
    pub out_of_date: bool,
}

/// How far one part of a language is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PartStatus {
    pub total: usize,
    pub done: usize,
}

/// How far one language is. It counts the parts that are on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LanguageStatus {
    pub texts: usize,
    pub translated: usize,
    pub missing: usize,
    pub out_of_date: usize,
    pub broken: usize,
    /// Media slots with a file of their own.
    pub files: usize,
    pub files_out_of_date: usize,
    /// Stored ids and slots the course does not have any more. They are never
    /// used.
    pub unused: Vec<String>,
    /// Each part that is on. `total` is its texts and the files that are set,
    /// `done` those translated and those files not out of date.
    pub parts: BTreeMap<LanguagePart, PartStatus>,
}

/// Why a translation cannot be stored.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LanguageError {
    #[error("the course has no further language {0:?}")]
    NoLanguage(String),
    #[error("the course has no text {0:?}")]
    NoText(String),
    #[error("the course has no media slot {0:?}")]
    NoSlot(String),
    #[error("{0}: the translation must keep every %name% and {{name}}")]
    Placeholders(String),
    #[error("{0}: the translation must have as many {{blanks}} as the sentence it translates")]
    Blanks(String),
    #[error("{0}: the translation is too long")]
    TooLong(String),
    #[error("{0}: {1}")]
    Markers(String, String),
    #[error("the course has several languages: say which one the file is for")]
    Unclear,
    #[error("the course has no language {0:?}: add it first, or say which one the file is for")]
    NotOffered(String),
    #[error("the file is for {file:?}, not for {wanted:?}")]
    OtherLanguage { file: String, wanted: String },
}

/// Why a course that plays in its main language does not play in another.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the course would not play in {language}: {message} ({place})")]
pub struct LanguageProblem {
    pub language: String,
    pub message: String,
    /// The text's id and how it reads, or the place in the course.
    pub place: String,
}

/// Most characters of a text an error quotes.
const MAX_QUOTED_CHARS: usize = 80;

/// The first error of the course as it reads in `tag`: a translation can break
/// a rule a text has (two answers that read the same).
#[must_use]
pub fn language_problem(course: &Course, tag: &str) -> Option<LanguageProblem> {
    let shown = course_in_language(course, tag)?;
    let issue = shown.first_error()?;
    let text = unit_id_for_issue_path(&shown, &issue.path).map(|id| {
        let reads = collect_units(&shown)
            .iter()
            .find(|unit| unit.id == id)
            .and_then(|unit| parse_marked_text(&unit.marked()).ok())
            .map(|text| {
                text.text()
                    .chars()
                    .take(MAX_QUOTED_CHARS)
                    .collect::<String>()
            });
        (id, reads)
    });
    Some(LanguageProblem {
        language: tag.to_owned(),
        message: issue.message,
        place: match text {
            Some((id, Some(reads))) => format!("{id}: {reads:?}"),
            Some((id, None)) => id,
            None => issue.path,
        },
    })
}

/// [`language_problem`] of the first further language that has one, for a
/// package that holds them all.
#[must_use]
pub fn first_language_problem(course: &Course) -> Option<LanguageProblem> {
    course
        .languages
        .iter()
        .find_map(|language| language_problem(course, &language.tag))
}

/// Whether the player has no built-in labels in this language, so its labels
/// are texts to translate like any other.
pub(crate) fn labels_need_translation(tag: &str) -> bool {
    let base = tag.split(['-', '_']).next().unwrap_or_default();
    player_label_language(Some(tag)) == "en" && !base.eq_ignore_ascii_case("en")
}

/// The texts of `course` to translate into `language`, those of the parts that
/// are on. A player label counts only when the author typed it or the language
/// has no built-in labels.
fn units_for<'a>(course: &'a Course, language: &CourseLanguage) -> Vec<ExportUnit<'a>> {
    let all_labels = labels_need_translation(&language.tag);
    let mut units = collect_units(course);
    units.retain(|unit| {
        language.translates(language_part(&unit.id))
            && unit
                .id
                .strip_prefix("chrome/")
                .is_none_or(|key| all_labels || course.strings.contains_key(key))
    });
    units
}

/// Whether a translation made from `source` still belongs to the text. A
/// built-in label changes with the course's language, not its meaning.
fn is_current(course: &Course, id: &str, source: &str, now: &str) -> bool {
    source == now
        || id
            .strip_prefix("chrome/")
            .is_some_and(|key| !course.strings.contains_key(key))
}

/// Check a translation (marker form) of one text.
fn check_translation(
    course: &Course,
    id: &str,
    source: &str,
    text: &str,
) -> Result<ParsedText, LanguageError> {
    if text.len() > MAX_UNIT_BYTES {
        return Err(LanguageError::TooLong(id.to_owned()));
    }
    let parse = |marked: &str| {
        parse_marked_text(marked).map_err(|e| LanguageError::Markers(id.to_owned(), e.to_string()))
    };
    let (from, to) = (parse(source)?.text(), parse(text)?);
    if !placeholders_match(&from, &to.text(), id.starts_with("chrome/")) {
        return Err(LanguageError::Placeholders(id.to_owned()));
    }
    if id.ends_with("/question/word_bank_text") && !same_blanks(&from, &to.text()) {
        return Err(LanguageError::Blanks(id.to_owned()));
    }
    if exceeds_chart_limit(course, id, &to.text()) {
        return Err(LanguageError::TooLong(id.to_owned()));
    }
    Ok(to)
}

/// Where one text stands, with the parsed translation when it is shown.
fn resolve(
    course: &Course,
    language: &CourseLanguage,
    id: &str,
    now: &str,
) -> (TextState, Option<ParsedText>) {
    let Some(stored) = language.texts.get(id) else {
        return (TextState::Missing, None);
    };
    if stored.text.trim().is_empty() {
        return (TextState::Missing, None);
    }
    if !is_current(course, id, &stored.source, now) {
        return (TextState::OutOfDate, None);
    }
    match check_translation(course, id, now, &stored.text) {
        Ok(text) if text.is_blank() => (TextState::Missing, None),
        Ok(text) => (TextState::Translated, Some(text)),
        Err(_) => (TextState::Broken, None),
    }
}

/// Every text to translate into `tag`, in course order; a part that is off has
/// none. `None` when the course has no such further language.
#[must_use]
pub fn language_texts(course: &Course, tag: &str) -> Option<Vec<LanguageText>> {
    let language = course.course_language(tag)?;
    Some(
        units_for(course, language)
            .into_iter()
            .map(|unit| {
                let source = unit.marked();
                let (state, _) = resolve(course, language, &unit.id, &source);
                LanguageText {
                    text: language
                        .texts
                        .get(&unit.id)
                        .map(|stored| stored.text.clone())
                        .filter(|text| !text.trim().is_empty()),
                    id: unit.id,
                    source,
                    state,
                }
            })
            .collect(),
    )
}

/// Every media slot of the course with its file in `tag`, without those whose
/// file learners would not get ([`CourseLanguage::uses_slot`]). `None` when the
/// course has no such further language.
#[must_use]
pub fn language_media(course: &Course, tag: &str) -> Option<Vec<LanguageMedia>> {
    let language = course.course_language(tag)?;
    Some(
        language_media_slots(course)
            .into_iter()
            .filter(|slot| language.uses_slot(&slot.id))
            .map(|slot| {
                let file = language.media.get(&slot.id);
                LanguageMedia {
                    role: slot.role,
                    source: slot.src.to_owned(),
                    src: file.map(|file| file.src.clone()),
                    out_of_date: file.is_some_and(|file| {
                        language_file_state(file, slot.src) == LanguageFileState::OutOfDate
                    }),
                    slot: slot.id,
                }
            })
            .collect(),
    )
}

/// How far `tag` is. `None` when the course has no such further language.
#[must_use]
pub fn language_status(course: &Course, tag: &str) -> Option<LanguageStatus> {
    let language = course.course_language(tag)?;
    let texts = language_texts(course, tag)?;
    let media = language_media(course, tag)?;
    let mut status = LanguageStatus {
        texts: texts.len(),
        parts: LanguagePart::ALL
            .into_iter()
            .filter(|part| language.translates(*part))
            .map(|part| (part, PartStatus::default()))
            .collect(),
        ..LanguageStatus::default()
    };
    for text in &texts {
        count_in(
            &mut status.parts,
            &text.id,
            text.state == TextState::Translated,
        );
        let count = match text.state {
            TextState::Translated => &mut status.translated,
            TextState::Missing => &mut status.missing,
            TextState::OutOfDate => &mut status.out_of_date,
            TextState::Broken => &mut status.broken,
        };
        *count = count.saturating_add(1);
    }
    for file in media.iter().filter(|file| file.src.is_some()) {
        count_in(&mut status.parts, &file.slot, !file.out_of_date);
        status.files = status.files.saturating_add(1);
    }
    status.files_out_of_date = media.iter().filter(|file| file.out_of_date).count();
    status.unused = unused_ids(course, language);
    Some(status)
}

/// Count one text or file in its part.
fn count_in(parts: &mut BTreeMap<LanguagePart, PartStatus>, id: &str, done: bool) {
    if let Some(part) = parts.get_mut(&language_part(id)) {
        part.total = part.total.saturating_add(1);
        part.done = part.done.saturating_add(usize::from(done));
    }
}

/// How deep components may stand inside each other when the text of a part is
/// looked for. Far more than a course may have.
const MAX_COMPONENT_DEPTH: usize = 32;

/// A text of a component's copy that reads as the component does. It is not a
/// text to translate of its own: it shows the component's translation.
struct FollowingText {
    id: String,
    /// The text in marker form.
    source: String,
    /// The component's text.
    from: String,
}

/// `course` with every part of a copy taken for an object of its own.
fn without_copies(course: &Course) -> Course {
    let mut plain = course.clone();
    for slide in plain.slides_with_copies_mut() {
        slide.component_copies.clear();
    }
    plain
}

/// The texts of copies that follow their component.
fn following_texts(course: &Course) -> Vec<FollowingText> {
    if !course.has_component_data() {
        return Vec::new();
    }
    let listed: HashSet<String> = collect_units(course)
        .into_iter()
        .map(|unit| unit.id)
        .collect();
    let owners: HashMap<&str, &Slide> = course
        .slides_with_copies()
        .filter(|slide| !slide.component_copies.is_empty())
        .map(|slide| (slide.id.as_str(), slide))
        .collect();
    collect_units(&without_copies(course))
        .iter()
        .filter(|unit| !listed.contains(&unit.id))
        .filter_map(|unit| {
            Some(FollowingText {
                from: component_text(&owners, &listed, &unit.id)?,
                source: unit.marked(),
                id: unit.id.clone(),
            })
        })
        .collect()
}

/// The text of a component that the part's text `id` is a copy of, through the
/// components in between when a component holds a copy of another.
fn component_text(
    owners: &HashMap<&str, &Slide>,
    listed: &HashSet<String>,
    id: &str,
) -> Option<String> {
    let mut id = id.to_owned();
    for _ in 0..MAX_COMPONENT_DEPTH {
        let next = {
            let mut parts = id.splitn(5, '/').skip(1);
            let slide = owners.get(parts.next()?)?;
            let object = parts.nth(1)?;
            let rest = parts.next()?;
            slide.component_copies.iter().find_map(|copy| {
                let source = copy.source_of(object)?;
                Some(format!(
                    "component/{}/object/{source}/{rest}",
                    copy.component
                ))
            })?
        };
        if listed.contains(&next) {
            return Some(next);
        }
        id = next;
    }
    None
}

/// The text whose translation the text `id` shows: `id`, or the component's
/// when it belongs to a copy that reads as its component. `None` when the
/// course has no such text.
#[must_use]
pub fn translated_text_id(course: &Course, id: &str) -> Option<String> {
    if collect_units(course).iter().any(|unit| unit.id == id) {
        return Some(id.to_owned());
    }
    following_texts(course)
        .into_iter()
        .find(|text| text.id == id)
        .map(|text| text.from)
}

/// For each text of a copy that currently follows a component, returns
/// `(component_unit_id, copy_unit_id)`.
#[must_use]
pub fn component_copy_text_pairs(course: &Course) -> Vec<(String, String)> {
    following_texts(course)
        .into_iter()
        .map(|text| (text.from, text.id))
        .collect()
}

/// For an object of a copy that reads as its component: what the ids of the
/// component's texts start with, for `prefix`, what the object's own would
/// (`slide/s1/object/o1/`).
#[must_use]
pub fn component_text_prefix(course: &Course, prefix: &str) -> Option<String> {
    following_texts(course).iter().find_map(|text| {
        let rest = text.id.strip_prefix(prefix)?;
        text.from.strip_suffix(rest).map(ToOwned::to_owned)
    })
}

/// The words of a text in marker form, without its formatting.
#[must_use]
pub fn plain_text(marked: &str) -> String {
    parse_marked_text(marked).map_or_else(|_| marked.to_owned(), |text| text.text())
}

fn unused_ids(course: &Course, language: &CourseLanguage) -> Vec<String> {
    let texts: HashSet<String> = collect_units(course)
        .into_iter()
        .map(|unit| unit.id)
        .collect();
    let slots: HashSet<String> = language_media_slots(course)
        .into_iter()
        .map(|slot| slot.id)
        .collect();
    language
        .texts
        .keys()
        // The label of the list of languages is a text of the course only while
        // there is such a list; its translation waits for it.
        .filter(|id| !texts.contains(*id) && *id != "chrome/courseLanguage")
        .chain(language.media.keys().filter(|id| !slots.contains(*id)))
        .cloned()
        .collect()
}

/// Drop what [`LanguageStatus::unused`] lists, in every language. Returns the
/// dropped ids.
pub fn remove_unused(course: &mut Course) -> Vec<String> {
    let mut languages = std::mem::take(&mut course.languages);
    let mut dropped = Vec::new();
    for language in &mut languages {
        for id in unused_ids(course, language) {
            language.texts.remove(&id);
            language.media.remove(&id);
            dropped.push(id);
        }
    }
    course.languages = languages;
    dropped
}

/// Leave only what a published package uses: out-of-date and unused entries
/// go, and files lose the note of what they replace (publish renames files).
/// A package has no components, so a copy that follows one gets the
/// component's translations as its own. Nothing of a part that is off stays,
/// nor a language that translates only captions: its files are caption tracks.
pub fn keep_shown_only(course: &mut Course) {
    if course.languages.is_empty() {
        return;
    }
    if course.has_component_data() {
        for text in following_texts(course) {
            for language in &mut course.languages {
                if let Some(stored) = language.texts.get(&text.from).cloned() {
                    language.texts.insert(text.id.clone(), stored);
                } else {
                    language.texts.remove(&text.id);
                }
            }
        }
        course.drop_components();
    }
    // After the texts of copies are found: a copy with other tracks than its
    // component would no longer read as it.
    apply_caption_parts(course);
    course.languages.retain(CourseLanguage::is_offered);
    // Listed while the course has its languages: the label of the list of
    // languages is a text only then.
    let sources: HashMap<String, String> = collect_units(course)
        .iter()
        .map(|unit| (unit.id.clone(), unit.marked()))
        .collect();
    let mut languages = std::mem::take(&mut course.languages);
    {
        let slots: HashMap<String, String> = language_media_slots(course)
            .into_iter()
            .map(|slot| (slot.id, slot.src.to_owned()))
            .collect();
        for language in &mut languages {
            let shown: HashSet<String> = language
                .texts
                .keys()
                .filter(|id| language.translates(language_part(id)))
                .filter(|id| {
                    sources.get(*id).is_some_and(|now| {
                        resolve(course, language, id, now).0 == TextState::Translated
                    })
                })
                .cloned()
                .collect();
            language.texts.retain(|id, _| shown.contains(id));
            language.media = used_files(language).into_owned();
            language.media.retain(|slot, file| {
                slots
                    .get(slot)
                    .is_some_and(|now| language_file_state(file, now) == LanguageFileState::Used)
            });
            for file in language.media.values_mut() {
                file.source = None;
            }
        }
    }
    course.languages = languages;
}

/// The files of a language without those of the parts that are off.
fn used_files(language: &CourseLanguage) -> Cow<'_, BTreeMap<String, LanguageFile>> {
    if language.off.is_empty() {
        return Cow::Borrowed(&language.media);
    }
    Cow::Owned(
        language
            .media
            .iter()
            .filter(|(slot, _)| language.uses_slot(slot))
            .map(|(slot, file)| (slot.clone(), file.clone()))
            .collect(),
    )
}

/// The player labels a language starts with, before its own translations. A
/// language with built-in labels uses those; another shows the main
/// language's, as every text that is not translated does.
fn starting_labels(course: &Course, tag: &str) -> BTreeMap<String, String> {
    if !labels_need_translation(tag) {
        return BTreeMap::new();
    }
    CHROME_STRINGS
        .iter()
        .map(|(key, english)| (*key, *english, course.chrome_string(key)))
        .filter(|(_, english, shown)| english != shown)
        .map(|(key, _, shown)| (key.to_owned(), shown.to_owned()))
        .collect()
}

/// The course as it reads in `tag`: an ordinary course in one language, with
/// the same ids and structure. The main language gives the course without its
/// further languages. `None` when the course has no such language.
///
/// A part the language leaves out ([`CourseLanguage::off`]) stays in the main
/// language. The result's `language` is the player's; [`Course::shown`] names
/// the others when they differ.
///
/// The caller validates the result before it plays or publishes it: the texts
/// come from the file.
#[must_use]
pub fn course_in_language(course: &Course, tag: &str) -> Option<Course> {
    in_language(course, tag, apply_caption_parts)
}

/// [`course_in_language`] for a file in one language, a video or a document: it
/// has no captions menu, so the captions of a language with only captions are
/// not among the clips' tracks, where one could become what the file shows.
/// Those of a language with captions off are taken away all the same.
#[must_use]
pub fn course_in_language_for_file(course: &Course, tag: &str) -> Option<Course> {
    in_language(course, tag, remove_captions_off)
}

fn in_language(course: &Course, tag: &str, captions: fn(&mut Course)) -> Option<Course> {
    let Some(language) = course.course_language(tag) else {
        return same_language_tag(course.main_language(), tag).then(|| {
            let mut out = course.clone();
            captions(&mut out);
            out.languages = Vec::new();
            out
        });
    };
    let mut out = course.clone();
    captions(&mut out);
    out.languages = Vec::new();
    if language.translates(LanguagePart::Player) {
        out.language = Some(language.tag.clone());
        out.player.english_labels = language.english_labels;
        out.strings = starting_labels(course, &language.tag);
    }
    out.shown = shown_language(course, language);
    // Going through the course's own list, not the stored ids, means an id
    // that no longer exists is never looked up.
    for unit in collect_units(course) {
        if !language.translates(language_part(&unit.id)) {
            continue;
        }
        let (_, Some(text)) = resolve(course, language, &unit.id, &unit.marked()) else {
            continue;
        };
        if let Some(key) = unit.id.strip_prefix("chrome/") {
            out.strings.insert(key.to_owned(), text.text());
        } else {
            set_text(&mut out, &unit.id, &text);
        }
    }
    for part in following_texts(course) {
        if language.translates(language_part(&part.id))
            && let (_, Some(text)) = resolve(course, language, &part.from, &part.source)
        {
            set_text(&mut out, &part.id, &text);
        }
    }
    align_entrances(course, &mut out);
    apply_language_media(&mut out, course.main_language(), &used_files(language));
    Some(out)
}

/// What the course in `language` is in, when a part that decides it is off.
/// Pictures and sounds decide none.
fn shown_language(course: &Course, language: &CourseLanguage) -> Option<ShownLanguage> {
    let of = |part| {
        if language.translates(part) {
            language.tag.clone()
        } else {
            course.main_language().to_owned()
        }
    };
    let decides = [
        LanguagePart::Slides,
        LanguagePart::Player,
        LanguagePart::Captions,
    ];
    (!decides.into_iter().all(|part| language.translates(part))).then(|| ShownLanguage {
        tag: language.tag.clone(),
        slides: of(LanguagePart::Slides),
        captions: of(LanguagePart::Captions),
    })
}

/// The id of a package that holds only the further language `tag`: the
/// course's id, `-` and the tag, so an LMS or LRS keeps the packages of a
/// course apart. It is the same at every publish, whatever the capitals of the
/// tag, and as long as a course id may be.
///
/// Cutting a long id can give the course's own id, or the id of a language
/// whose tag ends this one (`br` of `pt-br`). Only then `_` joins the id and
/// the parts of the tag, which no id of the usual form ends with.
fn package_id(id: &str, tag: &str) -> String {
    let tag: String = tag
        .chars()
        .map(|c| {
            if c == '_' {
                '-'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    let joined = |separator: char, tag: &str| {
        let room = MAX_COURSE_ID_CHARS.saturating_sub(tag.chars().count().saturating_add(1));
        let id: String = id.chars().take(room).collect();
        format!("{id}{separator}{tag}")
    };
    let usual = joined('-', &tag);
    let taken = usual == id
        || tag
            .match_indices('-')
            .filter_map(|(at, _)| tag.get(at.saturating_add(1)..))
            .any(|end| joined('-', end) == usual);
    if taken {
        joined('_', &tag.replace('-', "_"))
    } else {
        usual
    }
}

/// The course to publish or write as one that is only in `tag`:
/// [`course_in_language`], and a further language has a course id of its own.
/// The main language keeps the course's. A language that translates only
/// captions has no package: `None`.
#[must_use]
pub fn course_for_language_package(course: &Course, tag: &str) -> Option<Course> {
    offered_alone(course, tag, course_in_language)
}

/// [`course_for_language_package`] for a video or a document:
/// [`course_in_language_for_file`] with the same course id.
#[must_use]
pub fn course_for_language_file(course: &Course, tag: &str) -> Option<Course> {
    offered_alone(course, tag, course_in_language_for_file)
}

fn offered_alone(
    course: &Course,
    tag: &str,
    resolve: fn(&Course, &str) -> Option<Course>,
) -> Option<Course> {
    let further = course.course_language(tag);
    if further.is_some_and(|language| !language.is_offered()) {
        return None;
    }
    let mut out = resolve(course, tag)?;
    if let Some(language) = further {
        out.id = package_id(&course.id, &language.tag);
    }
    Some(out)
}

fn slides_mut(course: &mut Course) -> impl Iterator<Item = &mut Slide> {
    course
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.slides.iter_mut())
        .chain(
            course
                .banks
                .iter_mut()
                .flat_map(|bank| bank.slides.iter_mut()),
        )
        .chain(course.masters.iter_mut())
}

/// A translation may have another number of paragraphs; the start times of a
/// text that comes in by paragraph follow it.
fn align_entrances(course: &Course, out: &mut Course) {
    let before = course
        .slides()
        .chain(course.banks.iter().flat_map(|bank| bank.slides.iter()))
        .chain(course.masters.iter());
    for (old, new) in before.zip(slides_mut(out)) {
        let old_objects = old
            .objects
            .iter()
            .chain(old.layers.iter().flat_map(|layer| layer.objects.iter()));
        let new_objects = new.objects.iter_mut().chain(
            new.layers
                .iter_mut()
                .flat_map(|layer| layer.objects.iter_mut()),
        );
        for (old, new) in old_objects.zip(new_objects) {
            if let Some(anim) = &mut new.entrance
                && let Some(starts) = &mut anim.paragraph_starts_ms
                && !starts.is_empty()
                && let Some(was) = old.kind.paragraph_animation_text()
                && let Some(is) = new.kind.paragraph_animation_text()
                && was != is
            {
                *starts = align_paragraph_starts(&was, &is, starts, anim.duration_ms);
            }
        }
    }
}

/// Store the translation of one text, made from what the course says now.
/// `None` or a blank text removes it. For a text of a copy that follows its
/// component this is the component's translation, which every such copy shows.
///
/// # Errors
/// An unknown language or text, or a translation that loses a placeholder or
/// a blank.
pub fn set_translation(
    course: &mut Course,
    tag: &str,
    id: &str,
    text: Option<&str>,
) -> Result<(), LanguageError> {
    let no_language = || LanguageError::NoLanguage(tag.chars().take(64).collect());
    if course.course_language(tag).is_none() {
        return Err(no_language());
    }
    let component = if course.has_component_data() {
        translated_text_id(course, id)
    } else {
        None
    };
    let id = component.as_deref().unwrap_or(id);
    let Some(text) = text.filter(|text| !text.trim().is_empty()) else {
        if let Some(language) = course.course_language_mut(tag) {
            language.texts.remove(id);
        }
        return Ok(());
    };
    let source = collect_units(course)
        .iter()
        .find(|unit| unit.id == id)
        .map(ExportUnit::marked)
        .ok_or_else(|| LanguageError::NoText(id.chars().take(200).collect()))?;
    check_translation(course, id, &source, text)?;
    let language = course.course_language_mut(tag).ok_or_else(no_language)?;
    language.texts.insert(
        id.to_owned(),
        Translation {
            source,
            text: text.to_owned(),
        },
    );
    Ok(())
}

/// Give one media slot its own file in `tag`; `None` removes it.
///
/// # Errors
/// An unknown language or slot.
pub fn set_language_file(
    course: &mut Course,
    tag: &str,
    slot: &str,
    src: Option<&str>,
) -> Result<(), LanguageError> {
    let source = language_media_slots(course)
        .into_iter()
        .find(|known| known.id == slot)
        .map(|known| known.src.to_owned());
    let language = course
        .course_language_mut(tag)
        .ok_or_else(|| LanguageError::NoLanguage(tag.chars().take(64).collect()))?;
    let Some(src) = src else {
        language.media.remove(slot);
        return Ok(());
    };
    let source = source.ok_or_else(|| LanguageError::NoSlot(slot.chars().take(200).collect()))?;
    language.media.insert(
        slot.to_owned(),
        LanguageFile {
            source: Some(source),
            src: src.to_owned(),
        },
    );
    Ok(())
}

/// A parsed text in marker form.
fn marked(text: &ParsedText) -> String {
    text.segments
        .iter()
        .map(|segment| {
            let escaped = escape_marker_text(&segment.text);
            match segment.run {
                Some(run) => format!("<g id=\"r{run}\">{escaped}</g>"),
                None => escaped,
            }
        })
        .collect()
}

/// Whether a text (marker form) has more than one formatted part, so a person
/// who translates it has to see the markers.
fn shows_markers(source: &str) -> bool {
    parse_marked_text(source).is_ok_and(|text| text.segments.len() > 1)
}

/// A text in marker form as a person types it: plain words, except when
/// `source`, the main text, has several formatted parts.
#[must_use]
pub fn editable_text(source: &str, text: &str) -> String {
    if shows_markers(source) {
        return text.to_owned();
    }
    parse_marked_text(text).map_or_else(|_| text.to_owned(), |text| text.text())
}

/// What a person typed in the form of [`editable_text`], in marker form.
#[must_use]
pub fn from_editable(source: &str, typed: &str) -> String {
    if shows_markers(source) {
        return typed.to_owned();
    }
    let run = parse_marked_text(source)
        .ok()
        .and_then(|text| text.segments.first().and_then(|segment| segment.run));
    marked(&ParsedText {
        segments: vec![TextSegment {
            text: typed.to_owned(),
            run,
        }],
    })
}

/// Read a translation file into the further language `tag`, by the rules of
/// [`crate::xliff::apply_xliff`]. The course's own texts do not change.
///
/// # Errors
/// [`LanguageError::NoLanguage`] when the course does not have the language.
pub fn import_language(
    course: &mut Course,
    tag: &str,
    doc: &XliffDocument,
) -> Result<ImportReport, LanguageError> {
    let mut report = ImportReport::default();
    let mut found: Vec<(String, Translation)> = Vec::new();
    if course.course_language(tag).is_none() {
        return Err(LanguageError::NoLanguage(tag.chars().take(64).collect()));
    }
    {
        let units: HashMap<String, ExportUnit<'_>> = collect_units(course)
            .into_iter()
            .map(|unit| (unit.id.clone(), unit))
            .collect();
        for unit in &doc.units {
            let Some(now) = units.get(&unit.id) else {
                report.unknown_ids.push(unit.id.clone());
                continue;
            };
            let source = unit.source.text();
            let now_plain = now.runs.map_or_else(
                || now.text.to_owned(),
                |runs| runs.iter().map(|run| run.text.as_str()).collect(),
            );
            if !same_source(&source, &now_plain)
                && !is_earlier_label_default(course, &unit.id, &source, &doc.source_language)
            {
                report.source_changed.push(unit.id.clone());
                continue;
            }
            let Some(target) = unit.target.as_ref().filter(|target| !target.is_blank()) else {
                report.missing_target.push(unit.id.clone());
                continue;
            };
            let (source, text) = (now.marked(), marked(target));
            if let Err(error) = check_translation(course, &unit.id, &source, &text) {
                match error {
                    LanguageError::TooLong(_) => report.too_long.push(unit.id.clone()),
                    _ => report.placeholder_mismatch.push(unit.id.clone()),
                }
                continue;
            }
            found.push((unit.id.clone(), Translation { source, text }));
        }
    }
    report.applied = found.len();
    if let Some(language) = course.course_language_mut(tag) {
        language.texts.extend(found);
    }
    Ok(report)
}

/// The further language a translation file goes into; `None` for the main
/// texts, which the file then replaces.
///
/// `wanted` decides when it is given; a file for another base language is refused
/// then. Without it the file's target language decides. A course
/// in one language always takes the file as its text. In a course with several,
/// a file for none of them is refused, or it would replace the main texts.
///
/// # Errors
/// When the course does not have the language, or it cannot be told.
pub fn import_target(
    course: &Course,
    wanted: Option<&str>,
    doc: &XliffDocument,
) -> Result<Option<String>, LanguageError> {
    let known = |tag: &str| course.course_language(tag).map(|found| found.tag.clone());
    let is_main = |tag: &str| same_language_tag(course.main_language(), tag);
    let short = |tag: &str| tag.chars().take(64).collect::<String>();
    if let Some(tag) = wanted {
        let file = doc.target_language.trim();
        if !file.is_empty() && !same_base_language(file, tag) {
            return Err(LanguageError::OtherLanguage {
                file: short(file),
                wanted: short(tag),
            });
        }
        return match known(tag) {
            Some(found) => Ok(Some(found)),
            None if is_main(tag) => Ok(None),
            None => Err(LanguageError::NoLanguage(short(tag))),
        };
    }
    let tag = doc.target_language.trim();
    if course.languages.is_empty() || (!tag.is_empty() && is_main(tag)) {
        return Ok(None);
    }
    if tag.is_empty() {
        return Err(LanguageError::Unclear);
    }
    known(tag)
        .map(Some)
        .ok_or_else(|| LanguageError::NotOffered(short(tag)))
}

/// Whether two tags are of one language: `fr` and `fr-CA`.
fn same_base_language(a: &str, b: &str) -> bool {
    let base = |tag: &str| {
        tag.split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    base(a) == base(b)
}

/// What sort of text an id names, without the ids in it: two texts with the
/// same words are the same text only within one sort. In a question that is
/// what stands after the id of the answer (`choice/c1/picture/alt`), or else
/// the list the answer is in (`choice/c1`, `accepted/0`).
fn kind_of(id: &str) -> &str {
    if let Some((_, question)) = id.split_once("/question/") {
        let mut parts = question.splitn(3, '/');
        let list = parts.next().unwrap_or(question);
        return parts.nth(1).unwrap_or(list);
    }
    id.rsplit('/')
        .find(|part| !part.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or(id)
}

/// Give new texts and slots the translation of what they are a copy of.
///
/// A copy (a duplicated slide, a pasted object, a renamed state) has new ids
/// and the same words; a removed answer moves the ones after it to other ids.
/// A text that is new under its id takes the translation that every text of
/// the same sort with the same words had in `before`. When those differ, or
/// there is none, it stays untranslated. What no longer fits the bounds of a
/// course is left out. `renumbered` says that texts may have moved to ids that
/// had another text; without it a text that already has a translation, out of
/// date or not, keeps it.
pub fn carry_translations(before: &Course, after: &mut Course, renumbered: bool) {
    if after.languages.is_empty() || before.languages.is_empty() {
        return;
    }
    let old: HashMap<String, String> = collect_units(before)
        .iter()
        .map(|unit| (unit.id.clone(), unit.marked()))
        .collect();
    let new: Vec<(String, String)> = collect_units(after)
        .iter()
        .map(|unit| (unit.id.clone(), unit.marked()))
        .filter(|(id, source)| old.get(id) != Some(source))
        .collect();
    let old_slots: HashMap<String, String> = language_media_slots(before)
        .into_iter()
        .map(|slot| (slot.id, slot.src.to_owned()))
        .collect();
    let new_slots: Vec<(String, String)> = language_media_slots(after)
        .into_iter()
        .filter(|slot| !old_slots.contains_key(&slot.id))
        .map(|slot| (slot.id, slot.src.to_owned()))
        .collect();
    if new.is_empty() && new_slots.is_empty() {
        return;
    }
    let used = after
        .languages
        .iter()
        .map(CourseLanguage::content_bytes)
        .fold(0, usize::saturating_add);
    let mut room = MAX_LANGUAGES_BYTES.saturating_sub(used);
    for language in &mut after.languages {
        carry_texts(language, &old, &new, renumbered, &mut room);
        carry_files(language, &old_slots, &new_slots, &mut room);
    }
}

/// The one value every place agrees on, by `(sort, main text)`.
type Agreed = HashMap<(String, String), Option<String>>;

fn agree(agreed: &mut Agreed, key: (String, String), value: &str) {
    agreed
        .entry(key)
        .and_modify(|held| {
            if held.as_deref() != Some(value) {
                *held = None;
            }
        })
        .or_insert_with(|| Some(value.to_owned()));
}

/// Take `bytes` of the room left for translations, or say there is not enough.
fn take_room(room: &mut usize, bytes: usize) -> bool {
    let Some(left) = room.checked_sub(bytes) else {
        return false;
    };
    *room = left;
    true
}

fn carry_texts(
    language: &mut CourseLanguage,
    old: &HashMap<String, String>,
    new: &[(String, String)],
    renumbered: bool,
    room: &mut usize,
) {
    let mut agreed = Agreed::new();
    for (id, stored) in &language.texts {
        if old.get(id) == Some(&stored.source) {
            let key = (kind_of(id).to_owned(), stored.source.clone());
            agree(&mut agreed, key, &stored.text);
        }
    }
    for (id, source) in new {
        if language
            .texts
            .get(id)
            .is_some_and(|t| !renumbered || t.source == *source)
        {
            continue;
        }
        let key = (kind_of(id).to_owned(), source.clone());
        let bytes = id.len().saturating_add(source.len());
        if let Some(Some(text)) = agreed.get(&key)
            && language.texts.len() < MAX_LANGUAGE_TEXTS
            && take_room(room, bytes.saturating_add(text.len()))
        {
            language.texts.insert(
                id.clone(),
                Translation {
                    source: source.clone(),
                    text: text.clone(),
                },
            );
        }
    }
}

fn carry_files(
    language: &mut CourseLanguage,
    old: &HashMap<String, String>,
    new: &[(String, String)],
    room: &mut usize,
) {
    let mut agreed = Agreed::new();
    for (slot, file) in &language.media {
        if let Some(now) = old.get(slot)
            && language_file_state(file, now) == LanguageFileState::Used
        {
            agree(
                &mut agreed,
                (kind_of(slot).to_owned(), now.clone()),
                &file.src,
            );
        }
    }
    for (slot, source) in new {
        // An empty slot says nothing about which clip it belongs to.
        if source.is_empty() || language.media.contains_key(slot) {
            continue;
        }
        let bytes = slot.len().saturating_add(source.len());
        if let Some(Some(src)) = agreed.get(&(kind_of(slot).to_owned(), source.clone()))
            && language.media.len() < MAX_LANGUAGE_MEDIA
            && take_room(room, bytes.saturating_add(src.len()))
        {
            language.media.insert(
                slot.clone(),
                LanguageFile {
                    source: Some(source.clone()),
                    src: src.clone(),
                },
            );
        }
    }
}

/// Ids with what each stands for: a text or a file.
type IdList = Vec<(String, String)>;

/// Every text of a slide, the parts of copies included, and its media slots.
fn slide_ids(course: &Course, slide: &Slide) -> (IdList, IdList) {
    let mut plain = slide.clone();
    plain.component_copies.clear();
    let mut units = Vec::new();
    collect_slide_units(&mut units, course, &plain);
    (
        units
            .iter()
            .map(|unit| (unit.id.clone(), unit.marked()))
            .collect(),
        slide_media_slots(slide)
            .into_iter()
            .map(|slot| (slot.id, slot.src.to_owned()))
            .collect(),
    )
}

/// The component's text for each text of a copy that follows it.
fn following_ids(course: &Course) -> HashMap<String, String> {
    following_texts(course)
        .into_iter()
        .map(|text| (text.id, text.from))
        .collect()
}

/// What the further languages hold for one slide, to travel with a copy of
/// it. Empty when the course is in one language.
#[must_use]
pub fn languages_of_slide(course: &Course, slide: &Slide) -> Vec<CourseLanguage> {
    if course.languages.is_empty() {
        return Vec::new();
    }
    let (texts, slots) = slide_ids(course, slide);
    let following = following_ids(course);
    let source = |id: &String| following.get(id).unwrap_or(id).clone();
    course
        .languages
        .iter()
        .map(|language| CourseLanguage {
            texts: texts
                .iter()
                .filter_map(|(id, _)| Some((id.clone(), language.texts.get(&source(id))?.clone())))
                .collect(),
            media: slots
                .iter()
                .filter_map(|(id, _)| Some((id.clone(), language.media.get(id)?.clone())))
                .collect(),
            ..CourseLanguage::new(language.tag.clone())
        })
        .filter(|language| !language.texts.is_empty() || !language.media.is_empty())
        .collect()
}

/// Copy the translations of texts to others with the same words: `same` pairs the id of
/// a text with that of its copy. What does not fit the bounds of a course is left out.
pub fn copy_translations(course: &mut Course, same: &[(String, String)]) {
    let used = course
        .languages
        .iter()
        .map(CourseLanguage::content_bytes)
        .fold(0, usize::saturating_add);
    let mut room = MAX_LANGUAGES_BYTES.saturating_sub(used);
    for language in &mut course.languages {
        for (from, to) in same {
            let Some(text) = language.texts.get(from).cloned() else {
                continue;
            };
            let bytes = to
                .len()
                .saturating_add(text.source.len())
                .saturating_add(text.text.len());
            if (language.texts.contains_key(to) || language.texts.len() < MAX_LANGUAGE_TEXTS)
                && take_room(&mut room, bytes)
            {
                language.texts.insert(to.clone(), text);
            }
        }
    }
}

/// Bring the translations of a pasted slide: `source` as it was copied, with
/// what [`languages_of_slide`] gave, and `pasted_id`, its copy in `course`.
/// Only the languages both courses have come along. The translation of a copy
/// that follows a component goes to the component, unless that has one.
pub fn paste_slide_languages(
    course: &mut Course,
    source: &Slide,
    pasted_id: &str,
    languages: &[CourseLanguage],
) {
    let Some(pasted) = course.slide(pasted_id) else {
        return;
    };
    // The copy has the same texts in the same order under new ids.
    let (from_texts, from_slots) = slide_ids(course, source);
    let (to_texts, to_slots) = slide_ids(course, pasted);
    let following = following_ids(course);
    for coming in languages {
        let Some(language) = course.course_language_mut(&coming.tag) else {
            continue;
        };
        if from_texts.len() == to_texts.len() {
            for ((from, was), (to, now)) in from_texts.iter().zip(&to_texts) {
                if was == now
                    && let Some(text) = coming.texts.get(from)
                {
                    if let Some(component) = following.get(to) {
                        language
                            .texts
                            .entry(component.clone())
                            .or_insert_with(|| text.clone());
                    } else {
                        language.texts.insert(to.clone(), text.clone());
                    }
                }
            }
        }
        if from_slots.len() == to_slots.len() {
            for ((from, was), (to, now)) in from_slots.iter().zip(&to_slots) {
                if was == now
                    && let Some(file) = coming.media.get(from)
                {
                    language.media.insert(to.clone(), file.clone());
                }
            }
        }
    }
}

/// Whether `tag` can be added to `course` as a further language.
#[must_use]
pub fn can_add_language(course: &Course, tag: &str) -> bool {
    is_language_tag_valid(tag)
        && !same_language_tag(course.main_language(), tag)
        && course.course_language(tag).is_none()
}
