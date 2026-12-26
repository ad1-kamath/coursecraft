//! Spell checking in the editor: wavy underlines, the word menu on a squiggle
//! and the course-wide Check Spelling window.
//!
//! One [`Speller`] is owned by the [`Editor`] and created the first time it is
//! needed. Misspellings (and their suggestions) are cached on the text's hash,
//! so an unchanged string is not re-checked on every frame. Words the author
//! adds live in the desktop preferences; words they ignore last for this
//! session only.

use std::collections::{BTreeMap, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};

use coursecraft_course::{Hit, course_strings};
use coursecraft_spell::{Misspelling, Speller};
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, Galley, Painter, Pos2, Rect, RichText, Stroke, Ui, pos2};
use serde_json::{Value as Json, json};

use crate::dialog::{Action, Actions, Dialog, Form, section};
use crate::{Editor, EditorRequest};

/// Theme-aware colour of the wavy line drawn under a misspelled word.
#[must_use]
pub fn squiggle_color(ctx: &egui::Context) -> Color32 {
    coursecraft_render::palette(ctx).danger
}

/// One misspelling with the screen rects of its underline. A word that wraps
/// onto two rows has one rect per row.
#[derive(Debug, Clone, PartialEq)]
pub struct WordRects {
    /// Byte range of the word in the text being edited.
    pub start: usize,
    pub end: usize,
    pub word: String,
    pub rects: Vec<Rect>,
}

/// A cached misspelling with its (at most five) suggestions.
#[derive(Debug, Clone, PartialEq)]
pub struct SpelledWord {
    pub misspelling: Misspelling,
    pub suggestions: Vec<String>,
}

/// Misspellings keyed by the hash of the text that produced them.
#[derive(Debug, Clone, Default)]
pub struct SpellCache {
    entries: Vec<(u64, Vec<SpelledWord>)>,
    /// Suggestions per word. Working them out is the slow part of spell
    /// checking, so it happens only when a menu or the window needs them.
    suggestions: Vec<(String, Vec<String>)>,
    /// What the course as a whole says about its language, at a course revision.
    course_language: Option<(u64, CourseLanguage)>,
}

impl SpellCache {
    /// Number of different texts kept. Oldest first, so a long editing session
    /// cannot grow this without bound.
    const CAPACITY: usize = 12;

    pub fn get(&self, hash: u64) -> Option<&Vec<SpelledWord>> {
        self.entries
            .iter()
            .find(|(key, _)| *key == hash)
            .map(|(_, words)| words)
    }

    pub fn insert(&mut self, hash: u64, words: Vec<SpelledWord>) {
        if self.entries.len() >= Self::CAPACITY {
            self.entries.remove(0);
        }
        self.entries.push((hash, words));
    }

    /// Number of words whose suggestions are kept.
    const SUGGESTION_CAPACITY: usize = 64;

    pub fn suggestions(&self, word: &str) -> Option<&Vec<String>> {
        self.suggestions
            .iter()
            .find(|(key, _)| key == word)
            .map(|(_, list)| list)
    }

    pub fn insert_suggestions(&mut self, word: &str, list: Vec<String>) {
        if self.suggestions.len() >= Self::SUGGESTION_CAPACITY {
            self.suggestions.remove(0);
        }
        self.suggestions.push((word.to_owned(), list));
    }

    /// Forget cached per-text misspelling lists while preserving word suggestions.
    pub fn clear_entries(&mut self) {
        self.entries.clear();
        self.course_language = None;
    }

    /// Forget everything: personal dictionary edits can change both misspellings
    /// and the suggestions returned for other words.
    pub fn clear(&mut self) {
        self.clear_entries();
        self.suggestions.clear();
    }
}

fn hash_text(text: &str, judge: bool) -> u64 {
    let mut hasher = DefaultHasher::new();
    judge.hash(&mut hasher);
    text.hash(&mut hasher);
    hasher.finish()
}

// ---------------------------------------------------------------- rects

/// Compute the underline rects for `misspellings` from a text edit's galley.
///
/// Byte ranges from [`Speller::misspellings`] are converted to character
/// indices, which is what egui's cursor API uses. `galley_pos` is the text
/// edit's `galley_pos`: where the left edge of the text is, whatever its
/// alignment. A word split by wrapping is underlined on each row separately.
#[must_use]
pub fn underline_rects(
    galley: &Galley,
    galley_pos: Pos2,
    text: &str,
    misspellings: &[Misspelling],
) -> Vec<WordRects> {
    let mut out = Vec::new();
    for miss in misspellings {
        if miss.start > miss.end
            || !text.is_char_boundary(miss.start)
            || !text.is_char_boundary(miss.end)
        {
            continue;
        }
        let Some(head) = text.get(..miss.start) else {
            continue;
        };
        let Some(word) = text.get(miss.start..miss.end) else {
            continue;
        };
        let first = head.chars().count();
        let last = first.saturating_add(word.chars().count());
        if last == first {
            continue;
        }

        // The galley of centred, right-aligned or justified text does not start at its own
        // x = 0; the selection's rects account for that, for wrapping and for right-to-left
        // runs, so the underline goes where the selection would.
        let rects: Vec<Rect> = coursecraft_render::selection_rects(galley, galley_pos, first, last)
            .into_iter()
            .filter(Rect::is_finite)
            .collect();
        if !rects.is_empty() {
            out.push(WordRects {
                start: miss.start,
                end: miss.end,
                word: miss.word.clone(),
                rects,
            });
        }
    }
    out
}

/// Draw a red wavy line under each misspelled word in a text edit.
pub fn spell_underlines(
    painter: &Painter,
    galley: &Galley,
    galley_pos: Pos2,
    text: &str,
    misspellings: &[Misspelling],
    color: Color32,
) {
    for word in underline_rects(galley, galley_pos, text, misspellings) {
        for rect in word.rects {
            paint_wavy(painter, rect, color);
        }
    }
}

fn paint_wavy(painter: &Painter, rect: Rect, color: Color32) {
    if rect.width() < 1.0 || !rect.is_finite() {
        return;
    }
    let baseline = rect.bottom() - 1.5;
    let amplitude = 1.4;
    let step = 3.0;
    let mut points = Vec::new();
    let mut x = rect.left();
    let mut up = false;
    while x < rect.right() - step {
        points.push(pos2(x, baseline + if up { -amplitude } else { amplitude }));
        x += step;
        up = !up;
    }
    points.push(pos2(rect.right(), baseline));
    if points.len() >= 2 {
        painter.add(egui::Shape::line(points, Stroke::new(1.0, color)));
    }
}

/// The squiggled word under a pointer position, if any.
#[must_use]
pub fn word_at(words: &[WordRects], pos: Pos2) -> Option<&WordRects> {
    words
        .iter()
        .find(|word| word.rects.iter().any(|rect| rect.contains(pos)))
}

/// What the author chose in a squiggled word's context menu. Byte ranges refer
/// to the text being edited.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WordMenuOutcome {
    pub replace: Option<(usize, usize, String)>,
    pub add: Option<String>,
    pub ignore: Option<String>,
}

/// Fill an open text-edit context menu with spelling actions for the word under
/// `click_pos`. Called from a `Response::context_menu` closure; if the click
/// was not on a squiggle it adds nothing and egui closes the empty menu.
pub fn show_word_menu(
    ui: &mut Ui,
    click_pos: Pos2,
    words: &[WordRects],
    suggestions: &BTreeMap<String, Vec<String>>,
) -> WordMenuOutcome {
    let mut outcome = WordMenuOutcome::default();
    let Some(word) = word_at(words, click_pos) else {
        return outcome;
    };
    let options = suggestions.get(&word.word).cloned().unwrap_or_default();
    for suggestion in options {
        if ui.button(&suggestion).clicked() {
            outcome.replace = Some((word.start, word.end, suggestion));
            ui.close();
            break;
        }
    }
    if !outcome.replace.is_some() {
        ui.separator();
        if ui.button(crate::tl!("Add to dictionary")).clicked() {
            outcome.add = Some(word.word.clone());
            ui.close();
        }
        if ui.button(crate::tl!("Ignore")).clicked() {
            outcome.ignore = Some(word.word.clone());
            ui.close();
        }
    }
    outcome
}

/// Apply a choice from a text box's word menu to its buffer. The caller owns
/// the buffer, so this only reports what changed.
pub fn apply_word_menu(
    word: WordMenuOutcome,
    buffer: &mut String,
) -> (bool, Vec<String>, Vec<String>) {
    let mut changed = false;
    if let Some((start, end, replacement)) = word.replace
        && buffer.is_char_boundary(start)
        && buffer.is_char_boundary(end)
        && start <= end
    {
        buffer.replace_range(start..end, &replacement);
        changed = true;
    }
    let added = word.add.into_iter().collect();
    let ignored = word.ignore.into_iter().collect();
    (changed, added, ignored)
}

// ---------------------------------------------------------------- editor

impl Editor {
    /// The one speller for this session, built on first use. The bundled
    /// dictionary takes a moment to parse, so it is never rebuilt per frame.
    pub fn speller(&mut self) -> Option<&mut Speller> {
        if self.spell.is_none() && !self.spell_tried {
            self.spell_tried = true;
            match Speller::english() {
                Ok(mut speller) => {
                    for word in &self.ui.spell_words {
                        speller.add_word(word);
                    }
                    self.spell = Some(speller);
                }
                Err(error) => self.set_status(crate::i18n::translate_with(
                    "Spell check unavailable: {error}",
                    &[("error", &error.to_string())],
                )),
            }
        }
        self.spell.as_mut()
    }

    /// Suggestions for one word, best first, worked out once and cached.
    pub fn spell_suggestions(&mut self, word: &str) -> Vec<String> {
        if let Some(list) = self.spell_cache.suggestions(word) {
            return list.clone();
        }
        // Only a cache miss reaches the speller; typing never calls this.
        #[cfg(test)]
        crate::guard_counters::note_suggestion_lookup();
        let list = self
            .speller()
            .map(|speller| speller.suggestions(word))
            .unwrap_or_default();
        self.spell_cache.insert_suggestions(word, list.clone());
        list
    }

    /// Suggestions for every word in `words`, keyed by the word.
    pub fn spell_suggestion_map(
        &mut self,
        words: &[SpelledWord],
    ) -> std::collections::BTreeMap<String, Vec<String>> {
        words
            .iter()
            .map(|word| {
                let text = word.misspelling.word.clone();
                let list = self.spell_suggestions(&text);
                (text, list)
            })
            .collect()
    }

    /// What the course's own words, taken together, say about its language. Worked out once
    /// per course revision from its first few hundred words.
    fn course_language(&mut self) -> CourseLanguage {
        let revision = self.session.revision;
        if let Some((at, language)) = self.spell_cache.course_language
            && at == revision
        {
            return language;
        }
        // The prompts of the layouts ("Click to add title") are the program's, not the author's.
        let mut strings = course_strings(&self.session.course);
        strings.retain(|item| {
            let slide = item.location.slide.as_deref();
            slide.is_none_or(|id| self.session.course.master(id).is_none())
        });
        let language = self
            .speller()
            .map(|speller| {
                let (mut unknown, mut words) = (0usize, 0usize);
                let mut english_text = false;
                for item in &strings {
                    let (missed, checked) = speller.check(&item.text);
                    unknown = unknown.saturating_add(missed.len());
                    words = words.saturating_add(checked);
                    english_text |= shows_english(missed.len(), checked);
                    if words >= 300 {
                        break;
                    }
                }
                // Two in five here: names such as "Slide 3" are English in any course.
                let foreign = words >= MIN_COURSE_WORDS
                    && unknown.saturating_mul(5) >= words.saturating_mul(2);
                CourseLanguage {
                    foreign,
                    english: english_text && !foreign,
                }
            })
            .unwrap_or_default();
        self.spell_cache.course_language = Some((revision, language));
        language
    }

    /// Misspellings for `text`, or none when as-you-type checking is off, the course language
    /// is not English, or no language is set and the text does not look English.
    /// Ignored words are skipped for this session. `suggestions` is left
    /// empty: they are slow to work out, so ask [`Editor::spell_suggestions`]
    /// only when a menu needs them.
    #[must_use]
    pub fn spell_words(&mut self, text: &str) -> Vec<SpelledWord> {
        if !self.ui.prefs.spell_check_as_you_type
            || text.is_empty()
            || unsupported_course_language(self.session.course.language.as_deref()).is_some()
        {
            return Vec::new();
        }
        // Short texts were judged with the course as it was: judge them again after an edit.
        if self
            .spell_cache
            .course_language
            .is_some_and(|(at, _)| at != self.session.revision)
        {
            self.spell_cache.clear_entries();
        }
        let judge = !language_is_set(self.session.course.language.as_deref());
        let hash = hash_text(text, judge);
        if let Some(words) = self.spell_cache.get(hash) {
            return words.clone();
        }
        // One run per distinct edited text, not one per text box on screen:
        // the cache above absorbs every later frame with the same characters.
        #[cfg(test)]
        crate::guard_counters::note_speller_run();
        let ignored = self.ui.spell_ignored.clone();
        let (found, checked) = self
            .speller()
            .map(|speller| speller.check(text))
            .unwrap_or_default();
        let words = if !found.is_empty()
            && judge
            && (looks_foreign(found.len(), checked)
                || short_text_is_foreign(found.len(), checked, || self.course_language()))
        {
            Vec::new()
        } else {
            found
                .into_iter()
                .filter(|miss| !is_ignored(&ignored, &miss.word))
                .map(|miss| SpelledWord {
                    suggestions: Vec::new(),
                    misspelling: miss,
                })
                .collect()
        };
        self.spell_cache.insert(hash, words.clone());
        words
    }

    /// Add a word to the personal dictionary, in memory and in the preferences
    /// the app shell saves. One request marks prefs dirty, as other prefs do.
    pub fn add_spell_word(&mut self, word: &str) {
        let word = word.trim();
        if word.is_empty() {
            return;
        }
        if let Some(speller) = self.speller() {
            speller.add_word(word);
        }
        if !self
            .ui
            .spell_words
            .iter()
            .any(|known| known.eq_ignore_ascii_case(word))
        {
            self.ui.spell_words.push(word.to_owned());
        }
        self.spell_changed();
        self.push_spell_prefs_request();
    }

    /// Ignore a word for this session only; nothing is written to prefs.
    pub fn ignore_spell_word(&mut self, word: &str) {
        if word.is_empty() {
            return;
        }
        if !self
            .ui
            .spell_ignored
            .iter()
            .any(|known| known.eq_ignore_ascii_case(word))
        {
            self.ui.spell_ignored.push(word.to_owned());
        }
        self.spell_ignore_changed();
    }

    /// Ignore one occurrence in one field, for this session only.
    pub fn ignore_spell_at(&mut self, location: &coursecraft_course::Location, start: usize) {
        let entry = (location.clone(), start);
        if !self.ui.spell_ignored_at.contains(&entry) {
            self.ui.spell_ignored_at.push(entry);
        }
        self.spell_ignore_changed();
    }

    /// Load the personal dictionary and the as-you-type preference at start-up.
    pub fn set_spell_preferences(&mut self, check_as_you_type: bool, words: Vec<String>) {
        self.ui.prefs.spell_check_as_you_type = check_as_you_type;
        self.ui.spell_words = words
            .into_iter()
            .map(|word| word.trim().to_owned())
            .filter(|word| !word.is_empty())
            .collect();
        if let Some(speller) = self.spell.as_mut() {
            for word in &self.ui.spell_words {
                speller.add_word(word);
            }
        }
        self.spell_changed();
    }

    fn spell_changed(&mut self) {
        self.spell_cache.clear();
        self.spell_version = self.spell_version.wrapping_add(1);
        self.ui.spell_check.key = None;
    }

    /// Session ignores do not alter the speller's dictionary, so cached word
    /// suggestions remain valid across Ignore / Ignore all steps.
    fn spell_ignore_changed(&mut self) {
        self.spell_cache.clear_entries();
        self.spell_version = self.spell_version.wrapping_add(1);
        self.ui.spell_check.key = None;
    }

    fn push_spell_prefs_request(&mut self) {
        let prefs = &self.ui.prefs;
        self.pending_requests.push(EditorRequest::SetPreferences {
            autosave_minutes: prefs.autosave_minutes,
            versions_to_keep: prefs.versions_to_keep,
            default_slide: prefs.default_slide,
            spell_check_as_you_type: prefs.spell_check_as_you_type,
            spell_words: self.ui.spell_words.clone(),
            performance_mode: prefs.performance_mode,
        });
    }
}

fn is_ignored(ignored: &[String], word: &str) -> bool {
    ignored.iter().any(|known| known.eq_ignore_ascii_case(word))
}

// ---------------------------------------------------------------- window

/// One misspelling found while walking the course, in walk order.
#[derive(Debug, Clone, PartialEq)]
pub struct SpellingIssue {
    pub item: coursecraft_course::StringItem,
    pub misspelling: Misspelling,
}

/// State of the Check Spelling window.
#[derive(Debug, Clone, Default)]
pub struct SpellingState {
    pub open: bool,
    pub index: usize,
    pub change_to: String,
    pub issues: Vec<SpellingIssue>,
    pub message: Option<String>,
    /// Texts left out because no language is set and they do not look English.
    pub skipped: usize,
    pub(crate) key: Option<(u64, u64)>,
}

/// Open the window, starting at the first issue.
pub fn open(editor: &mut Editor) {
    if !editor.ui.spell_check.open {
        editor.ui.spell_check.index = 0;
        editor.ui.spell_check.change_to.clear();
        editor.ui.spell_check.message = None;
    }
    editor.ui.spell_check.open = true;
}

/// Escape closes the window before the canvas can act on it.
pub fn consume_escape(editor: &mut Editor, ctx: &egui::Context) {
    if editor.ui.spell_check.open
        && !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        editor.ui.spell_check.open = false;
    }
}

/// Returns the trimmed BCP 47 tag when the course language is set to a
/// non-English tag that the bundled English dictionary does not cover.
/// Returns `None` when no language is set, empty, or starts with the `en`
/// primary subtag (case-insensitive, e.g. `en`, `en-GB`, `en-US`).
#[must_use]
pub fn unsupported_course_language(language: Option<&str>) -> Option<&str> {
    let tag = language?.trim();
    if tag.is_empty() {
        return None;
    }
    let primary = tag.split(['-', '_']).next().unwrap_or(tag);
    if primary.eq_ignore_ascii_case("en") {
        None
    } else {
        Some(tag)
    }
}

/// Whether the author has told the course its language.
fn language_is_set(language: Option<&str>) -> bool {
    language.is_some_and(|tag| !tag.trim().is_empty())
}

/// Fewer words than this say nothing about a text's language.
const MIN_JUDGED_WORDS: usize = 5;

/// Fewer words than this in the whole course say nothing about the course's language.
const MIN_COURSE_WORDS: usize = 20;

/// Whether a text with `unknown` of its `words` missing from the English dictionary is in
/// another language: half or more. A foreign text shares only short words with English ("in",
/// "a", "die"), and careless English seldom has a typo in every second word.
#[must_use]
pub(crate) fn looks_foreign(unknown: usize, words: usize) -> bool {
    words >= MIN_JUDGED_WORDS && unknown.saturating_mul(2) >= words
}

/// What a course without a set language shows about it.
#[derive(Debug, Clone, Copy, Default)]
struct CourseLanguage {
    /// Its words, taken together, do not look English.
    foreign: bool,
    /// At least one of its texts reads as English.
    english: bool,
}

/// Whether a text says that its author writes English: three words or more, two in three of
/// them known. Names a new course starts with ("Slide 1", "Untitled course") are shorter.
fn shows_english(unknown: usize, words: usize) -> bool {
    words >= 3 && unknown.saturating_mul(3) <= words
}

/// Whether a text too short to judge by itself is in another language: the course is, or not
/// one of its two or more words is English and nothing in the course is English yet.
fn short_text_is_foreign(
    unknown: usize,
    words: usize,
    course: impl FnOnce() -> CourseLanguage,
) -> bool {
    if words >= MIN_JUDGED_WORDS {
        return false;
    }
    let course = course();
    course.foreign || (words >= 2 && unknown == words && !course.english)
}

/// Walk every author-visible string, skipping ignored words and occurrences.
/// The Check Spelling window uses this; it does not depend on the as-you-type
/// preference.
#[must_use]
pub fn collect_issues(editor: &mut Editor) -> Vec<SpellingIssue> {
    collect(editor).0
}

/// [`collect_issues`], and how many texts were left out for not looking English.
fn collect(editor: &mut Editor) -> (Vec<SpellingIssue>, usize) {
    if unsupported_course_language(editor.session.course.language.as_deref()).is_some() {
        return (Vec::new(), 0);
    }
    let judge = !language_is_set(editor.session.course.language.as_deref());
    let course_language = if judge {
        editor.course_language()
    } else {
        CourseLanguage::default()
    };
    let strings = course_strings(&editor.session.course);
    let ignored_words = editor.ui.spell_ignored.clone();
    let ignored_at = editor.ui.spell_ignored_at.clone();
    let Some(speller) = editor.speller() else {
        return (Vec::new(), 0);
    };
    let mut issues = Vec::new();
    let mut skipped = 0usize;
    for item in strings {
        // The counter is a thread-local, so it does not borrow `editor` while
        // the mutable `speller` reference is alive.
        #[cfg(test)]
        crate::guard_counters::note_speller_run();
        let (found, checked) = speller.check(&item.text);
        if judge
            && !found.is_empty()
            && (looks_foreign(found.len(), checked)
                || short_text_is_foreign(found.len(), checked, || course_language))
        {
            skipped = skipped.saturating_add(1);
            continue;
        }
        for miss in found {
            if is_ignored(&ignored_words, &miss.word)
                || ignored_at
                    .iter()
                    .any(|(location, start)| location == &item.location && *start == miss.start)
            {
                continue;
            }
            issues.push(SpellingIssue {
                item: item.clone(),
                misspelling: miss,
            });
        }
    }
    (issues, skipped)
}

fn refresh(editor: &mut Editor) {
    let key = (editor.session.revision, editor.spell_version);
    if editor.ui.spell_check.key == Some(key) {
        return;
    }
    let (issues, skipped) = collect(editor);
    let state = &mut editor.ui.spell_check;
    state.issues = issues;
    state.skipped = skipped;
    state.key = Some(key);
    state.index = state.index.min(state.issues.len().saturating_sub(1));
    sync_change_to(state);
}

fn current_word(state: &SpellingState) -> String {
    state
        .issues
        .get(state.index)
        .map_or_else(String::new, |issue| issue.misspelling.word.clone())
}

fn sync_change_to(state: &mut SpellingState) {
    state.index = state.index.min(state.issues.len().saturating_sub(1));
    state.change_to = current_word(state);
}

/// Replace the word at `index` in its one location, as one undo step.
pub fn change_one(editor: &mut Editor, index: usize, replacement: &str) -> bool {
    let Some(issue) = editor.ui.spell_check.issues.get(index).cloned() else {
        return false;
    };
    run_change(editor, &issue, replacement, true)
}

/// Replace the word in every location, as one undo step.
pub fn change_all(editor: &mut Editor, index: usize, replacement: &str) -> bool {
    let Some(issue) = editor.ui.spell_check.issues.get(index).cloned() else {
        return false;
    };
    run_change(editor, &issue, replacement, false)
}

fn run_change(editor: &mut Editor, issue: &SpellingIssue, replacement: &str, one: bool) -> bool {
    let mut params = json!({
        "query": issue.misspelling.word,
        "replacement": replacement,
        "case": true,
        "whole_word": true,
    });
    if one {
        let only = serde_json::to_value(&issue.item.location).unwrap_or(Json::Null);
        params["only"] = json!([only]);
    }
    let replaced = editor
        .run("course.replace", params)
        .and_then(|reply| reply.get("replaced").and_then(Json::as_u64))
        .unwrap_or(0);
    if replaced > 0 {
        refresh(editor);
    }
    replaced > 0
}

/// Ignore one occurrence, or every occurrence of its word, for this session.
pub fn ignore_issue(editor: &mut Editor, index: usize, all: bool) {
    let Some(issue) = editor.ui.spell_check.issues.get(index).cloned() else {
        return;
    };
    let was_fresh =
        editor.ui.spell_check.key == Some((editor.session.revision, editor.spell_version));
    if all {
        editor.ignore_spell_word(&issue.misspelling.word);
    } else {
        editor.ignore_spell_at(&issue.item.location, issue.misspelling.start);
    }
    if was_fresh {
        let key = (editor.session.revision, editor.spell_version);
        let state = &mut editor.ui.spell_check;
        if all {
            state.issues.retain(|other| {
                !other
                    .misspelling
                    .word
                    .eq_ignore_ascii_case(&issue.misspelling.word)
            });
        } else {
            state.issues.retain(|other| {
                !(other.item.location == issue.item.location
                    && other.misspelling.start == issue.misspelling.start)
            });
        }
        state.key = Some(key);
        sync_change_to(state);
    } else {
        refresh(editor);
        sync_change_to(&mut editor.ui.spell_check);
    }
}

/// Add the word at `index` to the personal dictionary.
pub fn add_issue_word(editor: &mut Editor, index: usize) {
    let Some(word) = editor
        .ui
        .spell_check
        .issues
        .get(index)
        .map(|issue| issue.misspelling.word.clone())
    else {
        return;
    };
    let was_fresh =
        editor.ui.spell_check.key == Some((editor.session.revision, editor.spell_version));
    editor.add_spell_word(&word);
    if was_fresh {
        let key = (editor.session.revision, editor.spell_version);
        let state = &mut editor.ui.spell_check;
        if word.is_ascii() {
            state
                .issues
                .retain(|other| !other.misspelling.word.eq_ignore_ascii_case(&word));
        } else {
            let lowered = word.to_lowercase();
            state
                .issues
                .retain(|other| other.misspelling.word.to_lowercase() != lowered);
        }
        state.key = Some(key);
        sync_change_to(state);
    } else {
        refresh(editor);
        sync_change_to(&mut editor.ui.spell_check);
    }
}

/// Draw the Check Spelling window when it is open.
pub fn show_spelling_window(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.spell_check.open {
        return;
    }
    refresh(editor);

    let index = editor.ui.spell_check.index;
    let word = editor
        .ui
        .spell_check
        .issues
        .get(index)
        .map(|issue| issue.misspelling.word.clone());
    let suggestions = word
        .as_deref()
        .map(|word| editor.spell_suggestions(word))
        .unwrap_or_default();

    let unsupported_lang =
        unsupported_course_language(editor.session.course.language.as_deref()).map(str::to_owned);
    let mut open = true;
    let mut action = WindowAction::None;
    let mut change_to = editor.ui.spell_check.change_to.clone();
    Dialog::new(
        crate::tl!("Check spelling"),
        egui::Id::unique(("coursecraft_dialog", "Check spelling")),
    )
    .width(crate::dialog::DIALOG_MEDIUM)
    .open(&mut open)
    .show_with_footer(ctx, |dialog| {
        let state = &editor.ui.spell_check;
        dialog.body(|ui| {
            window_body(
                state,
                &suggestions,
                unsupported_lang.as_deref(),
                ui,
                &mut change_to,
                &mut action,
            );
        });
        if unsupported_lang.is_some() || state.issues.is_empty() {
            if dialog.actions(Actions::close()).is_some() {
                action = WindowAction::Close;
            }
            return;
        }
        let actions = Actions::new()
            .other(crate::tl!("Change all"))
            .cancel(crate::tl!("Close"))
            .primary(crate::tl!("Change"));
        match dialog.actions(actions) {
            Some(Action::Primary) => action = WindowAction::Change,
            Some(Action::Other(_)) => action = WindowAction::ChangeAll,
            Some(Action::Cancel) => action = WindowAction::Close,
            None => {}
        }
    });
    if !open {
        editor.ui.spell_check.open = false;
    }
    editor.ui.spell_check.change_to = change_to;
    apply_action(editor, action);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowAction {
    None,
    Change,
    ChangeAll,
    Ignore,
    IgnoreAll,
    Add,
    Close,
    Goto(usize),
}

fn window_body(
    state: &SpellingState,
    suggestions: &[String],
    unsupported_lang: Option<&str>,
    ui: &mut Ui,
    change_to: &mut String,
    action: &mut WindowAction,
) {
    let p = coursecraft_render::palette(ui.ctx());
    if let Some(tag) = unsupported_lang {
        let note = craft_i18n::fmt(
            crate::tl!("Spelling is checked in English only. This course's language is {lang}."),
            &[("lang", tag)],
        );
        ui.add(egui::Label::new(RichText::new(note).color(p.text_secondary)).wrap());
        return;
    }
    if state.skipped > 0 {
        let note = tl!(
            "Text that does not look English was left out: spelling is checked in English only. If it is English, set the course language in Course Info."
        );
        ui.add(egui::Label::new(RichText::new(note).color(p.text_secondary)).wrap());
        ui.add_space(6.0);
    }
    if state.issues.is_empty() {
        ui.label(RichText::new(crate::tl!("Spelling check complete.")).color(p.text));
        return;
    }
    let index = state.index.min(state.issues.len().saturating_sub(1));
    let issue = &state.issues[index];
    let done = index.saturating_add(1);
    ui.label(
        RichText::new(crate::i18n::translate_with(
            "{done} of {total}",
            &[
                ("done", &crate::i18n::format_integer(done)),
                ("total", &crate::i18n::format_integer(state.issues.len())),
            ],
        ))
        .color(p.text_secondary)
        .small(),
    );
    ui.horizontal(|ui| {
        ui.label(RichText::new(&issue.item.label).strong());
        if ui.link(crate::tl!("Go to")).clicked() {
            *action = WindowAction::Goto(index);
        }
    });

    let (snippet, highlight) = coursecraft_course::snippet(
        &issue.item.text,
        issue.misspelling.start..issue.misspelling.end,
    );
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    let font = egui::FontId::proportional(coursecraft_render::SIZE_BODY);
    job.append(
        snippet.get(..highlight.start).unwrap_or(""),
        0.0,
        TextFormat::simple(font.clone(), p.text),
    );
    job.append(
        snippet.get(highlight.clone()).unwrap_or(""),
        0.0,
        TextFormat::simple(font.clone(), squiggle_color(ui.ctx())),
    );
    job.append(
        snippet.get(highlight.end..).unwrap_or(""),
        0.0,
        TextFormat::simple(font, p.text),
    );
    ui.add_space(6.0);
    ui.label(job);

    let form = Form::new(ui, &[crate::tl!("Word"), crate::tl!("Change to")]);
    form.row(ui, crate::tl!("Word"), |ui, _| {
        ui.label(RichText::new(&issue.misspelling.word).strong());
    });
    form.row(ui, crate::tl!("Change to"), |ui, width| {
        crate::widgets::text_field(
            ui,
            egui::TextEdit::singleline(change_to)
                .align(crate::i18n::text_edit_align())
                .hint_text(crate::tl!("Type a replacement"))
                .desired_width(width),
        );
    });

    section(ui, crate::tl!("Suggestions"));
    if suggestions.is_empty() {
        ui.label(RichText::new(crate::tl!("No suggestions")).color(p.text_secondary));
    } else {
        for suggestion in suggestions {
            if ui
                .selectable_label(*change_to == *suggestion, suggestion)
                .clicked()
            {
                *change_to = suggestion.clone();
            }
        }
    }

    section(ui, crate::tl!("Not a mistake?"));
    ui.horizontal_wrapped(|ui| {
        if ui.button(crate::tl!("Ignore")).clicked() {
            *action = WindowAction::Ignore;
        }
        if ui.button(crate::tl!("Ignore all")).clicked() {
            *action = WindowAction::IgnoreAll;
        }
        if ui.button(crate::tl!("Add to dictionary")).clicked() {
            *action = WindowAction::Add;
        }
    });
}

fn apply_action(editor: &mut Editor, action: WindowAction) {
    match action {
        WindowAction::None => {}
        WindowAction::Close => editor.ui.spell_check.open = false,
        WindowAction::Change => {
            let replacement = editor.ui.spell_check.change_to.clone();
            if change_one(editor, editor.ui.spell_check.index, &replacement) {
                advance(editor);
            }
        }
        WindowAction::ChangeAll => {
            let replacement = editor.ui.spell_check.change_to.clone();
            if change_all(editor, editor.ui.spell_check.index, &replacement) {
                advance(editor);
            }
        }
        WindowAction::Ignore => {
            ignore_issue(editor, editor.ui.spell_check.index, false);
        }
        WindowAction::IgnoreAll => {
            ignore_issue(editor, editor.ui.spell_check.index, true);
        }
        WindowAction::Add => {
            add_issue_word(editor, editor.ui.spell_check.index);
        }
        WindowAction::Goto(index) => {
            if let Some(issue) = editor.ui.spell_check.issues.get(index).cloned() {
                go_to(editor, &issue);
            }
        }
    }
}

fn advance(editor: &mut Editor) {
    sync_change_to(&mut editor.ui.spell_check);
    editor.ui.spell_check.message = None;
}

fn go_to(editor: &mut Editor, issue: &SpellingIssue) {
    let location = &issue.item.location;
    let hit = Hit {
        slide: location.slide.clone(),
        object: location.object.clone(),
        layer: location.layer.clone(),
        field: location.field.clone(),
        label: issue.item.label.clone(),
        snippet: String::new(),
        snippet_match: 0..0,
        start: issue.misspelling.start,
        end: issue.misspelling.end,
    };
    crate::find::go_to(editor, &hit);
}
