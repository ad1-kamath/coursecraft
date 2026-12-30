//! Question bottom panel: kind, prompt, per-kind answers, attempts/points, and layer targets.

use crate::languages::{PropertyLanguage, PropertyTranslation};
use crate::widgets::{icon_button_danger_reason, icon_button_enabled_reason};
use coursecraft_course::{
    Action, Choice, Condition, DragItem, Event, HotspotRegion, HotspotShape, LanguagePart,
    MAX_PASSING_POINTS, MAX_QUESTION_PENALTY, MAX_QUIZ_ATTEMPTS, MAX_QUIZ_TIME_LIMIT_S,
    MIN_QUIZ_TIME_LIMIT_S, MatchPair, NumericAnswer, NumericCondition, ObjectKind, Question,
    QuestionKind, Scoring, Slide, Trigger,
};
use coursecraft_render::Icon;
use egui::{DragValue, RichText, ScrollArea, TextEdit, Ui};
use serde_json::Value as Json;
use std::collections::BTreeMap;

/// Human-readable name for a QuestionKind.
#[must_use]
pub fn question_kind_name(kind: QuestionKind) -> &'static str {
    match kind {
        QuestionKind::MultipleChoice => "Multiple choice",
        QuestionKind::MultipleResponse => "Multiple response",
        QuestionKind::TrueFalse => "True / false",
        QuestionKind::FillIn => "Fill in",
        QuestionKind::Numeric => "Numeric",
        QuestionKind::WordBank => "Word bank",
        QuestionKind::Sequence => "Sequence",
        QuestionKind::Matching => "Matching",
        QuestionKind::Hotspot => "Hotspot",
        QuestionKind::DragDrop => "Drag and drop",
        QuestionKind::Likert => "Likert scale",
        QuestionKind::ShortAnswer => "Short answer",
        QuestionKind::Essay => "Essay",
        QuestionKind::Freeform => "Custom question (graded by a condition)",
    }
}

pub const ALL_QUESTION_KINDS: [QuestionKind; 14] = [
    QuestionKind::MultipleChoice,
    QuestionKind::MultipleResponse,
    QuestionKind::TrueFalse,
    QuestionKind::FillIn,
    QuestionKind::Numeric,
    QuestionKind::WordBank,
    QuestionKind::Freeform,
    QuestionKind::Sequence,
    QuestionKind::Matching,
    QuestionKind::Hotspot,
    QuestionKind::DragDrop,
    QuestionKind::Likert,
    QuestionKind::ShortAnswer,
    QuestionKind::Essay,
];

/// Scoring options available for a question kind.
#[must_use]
pub(crate) fn scoring_options(kind: QuestionKind) -> &'static [Scoring] {
    Question::scoring_options(kind)
}

/// Human-readable name for a numeric answer condition.
#[must_use]
pub fn numeric_condition_name(condition: NumericCondition) -> &'static str {
    match condition {
        NumericCondition::EqualTo => "Equal to",
        NumericCondition::Between => "Between",
        NumericCondition::GreaterThan => "Greater than",
        NumericCondition::GreaterThanOrEqual => "Greater than or equal to",
        NumericCondition::LessThan => "Less than",
        NumericCondition::LessThanOrEqual => "Less than or equal to",
        NumericCondition::NotEqualTo => "Not equal to",
    }
}

/// Every numeric answer condition, in menu order.
pub const ALL_NUMERIC_CONDITIONS: [NumericCondition; 7] = [
    NumericCondition::EqualTo,
    NumericCondition::Between,
    NumericCondition::GreaterThan,
    NumericCondition::GreaterThanOrEqual,
    NumericCondition::LessThan,
    NumericCondition::LessThanOrEqual,
    NumericCondition::NotEqualTo,
];

/// Edit state and local buffers for the Question panel.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestionState {
    pub last_synced_revision: u64,
    pub last_synced_slide: String,

    pub kind: QuestionKind,
    pub prompt: String,
    pub choices: Vec<Choice>,
    pub points: u32,
    pub scoring: Scoring,
    pub attempts: u32,
    pub shuffle: bool,
    /// Practice (self-check): answered as usual, adds nothing to the quiz score.
    pub practice: bool,
    /// Points a wrong answer takes off.
    pub penalty: u32,
    /// Bank questions with the same name are drawn together.
    pub draw_group: String,
    /// Feedback by choice: each choice names its own layer instead of correct/incorrect.
    pub by_choice: bool,
    pub correct_layer: Option<String>,
    pub incorrect_layer: Option<String>,
    pub try_again_layer: Option<String>,
    pub accepted: Vec<String>,
    pub case_sensitive: bool,
    pub numeric_answers: Vec<NumericAnswer>,
    pub word_bank_text: String,
    pub word_bank_distractors: Vec<String>,
    pub word_bank_reuse: bool,
    /// Sequence: places picked from a list beside each item.
    pub drop_downs: bool,
    /// Pick one or many: the answers are objects on the slide, without marks.
    pub pick_on_slide: bool,
    /// Numeric: the answer is a count.
    pub how_many: bool,
    /// Seconds to answer the question in.
    pub time_limit_s: Option<u32>,
    pub pairs: Vec<MatchPair>,
    pub hotspot_image: Option<String>,
    pub regions: Vec<HotspotRegion>,
    pub markers: u32,
    /// Hotspot: the learner must put a marker in every correct region.
    pub require_all_regions: bool,
    pub drag_items: Vec<DragItem>,
    pub drop_targets: Vec<String>,
    pub snap_to_center: bool,
    pub return_if_wrong: bool,
    pub one_per_target: bool,
    pub drop_states_on_submit: bool,
    pub correct_when: Option<Condition>,
    pub object_feedback: Vec<coursecraft_course::ObjectFeedback>,
    /// The question's own frame, kept as authored; the panel does not edit it.
    pub frame: Option<coursecraft_course::Rect>,
    /// The object that shows the prompt, kept as authored; the panel does not edit it.
    pub prompt_object: Option<String>,
    /// The text entry a fill-in question is bound to, kept as authored; the
    /// panel does not edit it.
    pub input_object: Option<String>,
    /// Where the drawn prompt was moved to, kept as authored; the canvas edits it.
    pub prompt_frame: Option<coursecraft_course::Rect>,
    pub rows_frame: Option<coursecraft_course::Rect>,
    pub layout_prompt_frame: Option<coursecraft_course::Rect>,
    pub answers_frame: Option<coursecraft_course::Rect>,
    pub prompt_style: Option<coursecraft_course::TextStyle>,
    pub answer_style: Option<coursecraft_course::TextStyle>,
    /// When the answer rows show; kept as loaded (no editor for it yet).
    pub timing: coursecraft_course::Timing,
    /// How the answer rows appear; kept as loaded (no editor for it yet).
    pub entrance: Option<coursecraft_course::Animation>,
    pub selected_region: Option<String>,
    /// The prompt or answer row picked on the canvas (see `canvas::question_items`).
    pub selected_item: Option<String>,
    /// The slide `selected_item` was picked on.
    pub item_slide: String,
    /// Arrow keys pressed while an item is picked, for the next canvas frame.
    pub pending_nudge: Option<egui::Vec2>,
    /// Buffered per-region screen-reader label edits keyed by region id.
    pub region_label_edits: std::collections::BTreeMap<String, String>,

    /// Prompt field rect for headless tests.
    pub prompt_edit_rect: Option<egui::Rect>,
    /// Numeric answers' value field rects, rebuilt each frame (test hook).
    pub numeric_value_rects: Vec<Option<egui::Rect>>,
    /// Numeric answers' upper-bound field rects, rebuilt each frame (test hook).
    pub numeric_upper_rects: Vec<Option<egui::Rect>>,
    /// Numeric answers' remove button rects, rebuilt each frame (test hook).
    pub numeric_remove_rects: Vec<Option<egui::Rect>>,
    /// Vertical scroll offset of the panel's scroll area (tracked for tests).
    pub scroll_offset_y: f32,
    /// Content height beyond the visible area of the scroll area (tracked for tests).
    pub scroll_overflow_y: f32,
    /// Rect of the scroll area's viewport in the last frame (tracked for tests).
    pub scroll_inner_rect: egui::Rect,
    /// Cached slide for the current `(last_synced_revision, last_synced_slide)`.
    /// While the canvas shows another language its question holds that language's texts.
    pub cached_slide: Option<std::sync::Arc<Slide>>,
    /// The language the canvas showed at the last sync.
    pub(crate) shown_tag: Option<String>,
    /// The translations the text buffers hold, when they hold any.
    pub(crate) shown: Option<Box<ShownLanguage>>,
    /// Whether the Question panel was showing the shared multi-question view last frame.
    pub(crate) in_multi_selection: bool,
    /// An in-progress numeric edit in the multi-question panel.
    pub(crate) multi_draft: Option<MultiQuestionDraft>,
    /// Bumped whenever a multi-question draft is flushed or discarded externally so
    /// the widget gets a fresh egui id and never fires a stale blur commit.
    pub(crate) multi_edit_gen: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MultiQuestionField {
    Points,
    Penalty,
    Attempts,
    TimeMinutes,
    TimeSeconds,
}

/// An in-progress numeric edit in the multi-question panel.
///
/// Stored on [`QuestionState`] rather than only in egui temp data so it commits
/// to the exact slides that were selected when typing began, even if the selection
/// changes before the panel draws again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MultiQuestionDraft {
    field: MultiQuestionField,
    slides: Vec<String>,
    revision: u64,
    initial: u32,
    mixed: bool,
    value: u32,
    dirty: bool,
    other_part: u32,
    first_limit: u32,
    drawn_pass: u64,
}

impl MultiQuestionDraft {
    fn should_commit(&self) -> bool {
        if self.mixed {
            self.dirty || self.value != self.initial
        } else {
            self.value != self.initial
        }
    }

    fn to_command(&self, course: &coursecraft_course::Course) -> Option<(&'static str, Json)> {
        if !self.should_commit() {
            return None;
        }
        let slides: Vec<String> = self
            .slides
            .iter()
            .filter(|id| course.play_slide(id).is_some())
            .cloned()
            .collect();
        if slides.is_empty() {
            return None;
        }
        match self.field {
            MultiQuestionField::Points => Some((
                "question.set_many",
                serde_json::json!({ "slides": slides, "points": self.value }),
            )),
            MultiQuestionField::Penalty => Some((
                "question.set_many",
                serde_json::json!({ "slides": slides, "penalty": self.value }),
            )),
            MultiQuestionField::Attempts => Some((
                "question.set_many",
                serde_json::json!({ "slides": slides, "attempts": self.value }),
            )),
            MultiQuestionField::TimeMinutes | MultiQuestionField::TimeSeconds => {
                let (minutes, seconds) = match self.field {
                    MultiQuestionField::TimeMinutes => (self.value, self.other_part),
                    MultiQuestionField::TimeSeconds => (self.other_part, self.value),
                    _ => return None,
                };
                let total = minutes
                    .saturating_mul(60)
                    .saturating_add(seconds)
                    .clamp(MIN_QUIZ_TIME_LIMIT_S, MAX_QUIZ_TIME_LIMIT_S);
                (total != self.first_limit || self.mixed).then(|| {
                    (
                        "question.set_many",
                        serde_json::json!({ "slides": slides, "time_limit_s": total }),
                    )
                })
            }
        }
    }
}

/// What the text buffers show while the canvas shows another language.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShownLanguage {
    /// The question as it is in the main language.
    main: Question,
    /// By the text's place in the question, as in its unit id.
    texts: BTreeMap<String, PropertyTranslation>,
}

/// Every text of a question, by its place as in the unit id.
fn each_text(q: &mut Question, visit: &mut dyn FnMut(String, &mut String)) {
    visit("prompt".to_owned(), &mut q.prompt);
    for choice in &mut q.choices {
        visit(format!("choice/{}", choice.id), &mut choice.text);
        if let Some(picture) = &mut choice.picture {
            visit(
                format!("choice/{}/picture/alt", choice.id),
                &mut picture.alt,
            );
        }
    }
    for (index, answer) in q.accepted.iter_mut().enumerate() {
        visit(format!("accepted/{index}"), answer);
    }
    for pair in &mut q.pairs {
        visit(format!("pair/{}/left", pair.id), &mut pair.left);
        visit(format!("pair/{}/right", pair.id), &mut pair.right);
    }
    for region in &mut q.regions {
        visit(format!("region/{}", region.id), &mut region.label);
    }
    visit("word_bank_text".to_owned(), &mut q.word_bank_text);
    for (index, word) in q.word_bank_distractors.iter_mut().enumerate() {
        visit(format!("word_bank_distractors/{index}"), word);
    }
}

/// `slide` with its question's texts in `language`, and what to keep to store
/// them again. `None` when the main language is the one to edit.
fn question_in_language(
    slide: &Slide,
    language: PropertyLanguage<'_>,
) -> Option<(Slide, ShownLanguage)> {
    let main = slide.question.clone()?;
    let mut out = slide.clone();
    let mut texts = BTreeMap::new();
    each_text(out.question.as_mut()?, &mut |key, text| {
        let unit = format!("slide/{}/question/{key}", slide.id);
        if let Some(translation) = language.resolve(&unit, LanguagePart::Slides) {
            PropertyLanguage::sync_field(Some(translation.clone()), text);
            texts.insert(key, translation);
        }
    });
    (!texts.is_empty()).then_some((out, ShownLanguage { main, texts }))
}

/// Draw a text field, disabled while its text has to be written in the main
/// language first (what was typed there would be dropped).
pub(crate) fn translatable<R>(ui: &mut Ui, locked: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    if !locked {
        return add(ui);
    }
    ui.add_enabled_ui(false, |ui| {
        let out = ui.scope(add);
        out.response
            .on_disabled_hover_text(crate::tl!(crate::languages::ADD_MAIN_LANGUAGE_TEXT_FIRST));
        out.inner
    })
    .inner
}

impl Default for QuestionState {
    fn default() -> Self {
        Self {
            last_synced_revision: u64::MAX,
            last_synced_slide: String::new(),
            kind: QuestionKind::MultipleChoice,
            prompt: String::new(),
            choices: Vec::new(),
            points: 10,
            scoring: Scoring::default(),
            attempts: 1,
            shuffle: false,
            practice: false,
            penalty: 0,
            draw_group: String::new(),
            by_choice: false,
            correct_layer: None,
            incorrect_layer: None,
            try_again_layer: None,
            accepted: Vec::new(),
            case_sensitive: false,
            numeric_answers: Vec::new(),
            word_bank_text: String::new(),
            word_bank_distractors: Vec::new(),
            word_bank_reuse: false,
            drop_downs: false,
            pick_on_slide: false,
            how_many: false,
            time_limit_s: None,
            pairs: Vec::new(),
            hotspot_image: None,
            regions: Vec::new(),
            markers: 1,
            require_all_regions: true,
            drag_items: Vec::new(),
            drop_targets: Vec::new(),
            snap_to_center: true,
            return_if_wrong: false,
            one_per_target: true,
            drop_states_on_submit: false,
            correct_when: None,
            object_feedback: Vec::new(),
            frame: None,
            prompt_object: None,
            input_object: None,
            prompt_frame: None,
            rows_frame: None,
            layout_prompt_frame: None,
            answers_frame: None,
            prompt_style: None,
            answer_style: None,
            timing: coursecraft_course::Timing::default(),
            entrance: None,
            selected_region: None,
            selected_item: None,
            item_slide: String::new(),
            pending_nudge: None,
            region_label_edits: std::collections::BTreeMap::new(),
            prompt_edit_rect: None,
            numeric_value_rects: Vec::new(),
            numeric_upper_rects: Vec::new(),
            numeric_remove_rects: Vec::new(),
            scroll_offset_y: 0.0,
            scroll_overflow_y: 0.0,
            scroll_inner_rect: egui::Rect::NOTHING,
            cached_slide: None,
            shown_tag: None,
            shown: None,
            in_multi_selection: false,
            multi_draft: None,
            multi_edit_gen: 0,
        }
    }
}

/// Generate the next available single-letter choice id (`a`, `b`, `c`, …).
#[must_use]
pub fn next_choice_id(choices: &[Choice]) -> String {
    for ch in 'a'..='z' {
        let s = ch.to_string();
        if !choices.iter().any(|c| c.id == s) {
            return s;
        }
    }
    format!("choice_{}", choices.len() + 1)
}

impl QuestionState {
    /// The translation the buffer for the text at `key` holds.
    pub(crate) fn translation(&self, key: &str) -> Option<PropertyTranslation> {
        self.shown.as_ref()?.texts.get(key).cloned()
    }

    /// The text at `key` has no main-language words to translate yet.
    pub(crate) fn locked(&self, key: &str) -> bool {
        matches!(
            self.translation(key),
            Some(PropertyTranslation::NeedsMainLanguage)
        )
    }

    /// The buffers as an edit of the question: the question with its
    /// main-language texts, and the commands that store the typed translations.
    pub(crate) fn main_edit(&self) -> (Question, Vec<(&'static str, Json)>) {
        let mut question = self.to_question();
        let mut actions = Vec::new();
        let Some(shown) = &self.shown else {
            return (question, actions);
        };
        let mut mains = BTreeMap::new();
        each_text(&mut shown.main.clone(), &mut |key, text| {
            mains.insert(key, text.clone());
        });
        each_text(&mut question, &mut |key, text| {
            let Some(translation) = shown.texts.get(&key) else {
                return;
            };
            // A region's label is typed in a buffer of its own.
            let label = key
                .strip_prefix("region/")
                .and_then(|id| self.region_label_edits.get(id))
                .map(|typed| typed.trim().chars().take(200).collect::<String>());
            PropertyLanguage::flush_field(
                Some(translation.clone()),
                label.as_deref().unwrap_or(text),
                &mut actions,
            );
            if let Some(main) = mains.get(&key) {
                text.clone_from(main);
            }
        });
        (question, actions)
    }

    /// Resync buffers from the selected slide's question.
    pub fn sync(&mut self, slide: &Slide, revision: u64) {
        if self.last_synced_revision == revision && self.last_synced_slide == slide.id {
            return;
        }
        self.last_synced_revision = revision;
        self.last_synced_slide = slide.id.clone();
        self.shown = None;
        #[cfg(test)]
        crate::guard_counters::note_slide_clone();
        self.cached_slide = Some(std::sync::Arc::new(slide.clone()));

        if let Some(ref q) = slide.question {
            self.kind = q.kind;
            self.prompt = q.prompt.clone();
            self.choices = q.choices.clone();
            self.points = q.points;
            self.scoring = q.scoring;
            self.attempts = q.attempts;
            self.shuffle = q.shuffle;
            self.practice = q.practice;
            self.penalty = q.penalty;
            self.draw_group = q.draw_group.clone();
            self.by_choice = q.choices.iter().any(|c| c.feedback_layer.is_some());
            self.correct_layer = q.correct_layer.clone();
            self.incorrect_layer = q.incorrect_layer.clone();
            self.try_again_layer = q.try_again_layer.clone();
            self.accepted = q.accepted.clone();
            self.case_sensitive = q.case_sensitive;
            self.numeric_answers = q.numeric_answers.clone();
            self.word_bank_text = q.word_bank_text.clone();
            self.word_bank_distractors = q.word_bank_distractors.clone();
            self.word_bank_reuse = q.word_bank_reuse;
            self.drop_downs = q.drop_downs;
            self.pick_on_slide = q.pick_on_slide;
            self.how_many = q.how_many;
            self.time_limit_s = q.time_limit_s;
            self.pairs = q.pairs.clone();
            self.hotspot_image = q.hotspot_image.clone();
            self.regions = q.regions.clone();
            self.markers = q.markers;
            self.require_all_regions = q.require_all_regions;
            self.drag_items = q.drag_items.clone();
            self.drop_targets = q.drop_targets.clone();
            self.snap_to_center = q.snap_to_center;
            self.return_if_wrong = q.return_if_wrong;
            self.one_per_target = q.one_per_target;
            self.drop_states_on_submit = q.drop_states_on_submit;
            self.correct_when = q.correct_when.clone();
            self.object_feedback = q.object_feedback.clone();
            self.frame = q.frame;
            self.prompt_object.clone_from(&q.prompt_object);
            self.input_object.clone_from(&q.input_object);
            self.prompt_frame = q.prompt_frame;
            self.rows_frame = q.rows_frame;
            self.layout_prompt_frame = q.layout_prompt_frame;
            self.answers_frame = q.answers_frame;
            self.prompt_style = q.prompt_style.clone();
            self.answer_style = q.answer_style.clone();
            self.timing = q.timing;
            self.entrance.clone_from(&q.entrance);
            if let Some(ref r_id) = self.selected_region {
                if !q.regions.iter().any(|r| &r.id == r_id) {
                    self.selected_region = q.regions.first().map(|r| r.id.clone());
                }
            } else {
                self.selected_region = q.regions.first().map(|r| r.id.clone());
            }
            self.region_label_edits.clear();
            for r in &q.regions {
                self.region_label_edits
                    .insert(r.id.clone(), r.label.clone());
            }
        } else {
            self.kind = QuestionKind::MultipleChoice;
            self.prompt.clear();
            self.choices.clear();
            self.points = 10;
            self.scoring = Scoring::default();
            self.attempts = 1;
            self.shuffle = false;
            self.practice = false;
            self.penalty = 0;
            self.draw_group = String::new();
            self.by_choice = false;
            self.correct_layer = None;
            self.incorrect_layer = None;
            self.try_again_layer = None;
            self.accepted.clear();
            self.case_sensitive = false;
            self.numeric_answers.clear();
            self.word_bank_text.clear();
            self.word_bank_distractors.clear();
            self.word_bank_reuse = false;
            self.drop_downs = false;
            self.pick_on_slide = false;
            self.how_many = false;
            self.time_limit_s = None;
            self.pairs.clear();
            self.hotspot_image = None;
            self.regions.clear();
            self.markers = 1;
            self.require_all_regions = true;
            self.drag_items.clear();
            self.drop_targets.clear();
            self.snap_to_center = true;
            self.return_if_wrong = false;
            self.one_per_target = true;
            self.drop_states_on_submit = false;
            self.correct_when = None;
            self.object_feedback.clear();
            self.frame = None;
            self.prompt_object = None;
            self.input_object = None;
            self.prompt_frame = None;
            self.rows_frame = None;
            self.layout_prompt_frame = None;
            self.answers_frame = None;
            self.prompt_style = None;
            self.answer_style = None;
            self.timing = coursecraft_course::Timing::default();
            self.entrance = None;
            self.selected_region = None;
            self.region_label_edits.clear();
        }
    }

    /// Construct a Question from the current state.
    #[must_use]
    pub fn to_question(&self) -> Question {
        Question {
            kind: self.kind,
            prompt: self.prompt.clone(),
            choices: self.choices.clone(),
            points: self.points,
            scoring: self.scoring,
            attempts: self.attempts,
            shuffle: self.shuffle,
            practice: self.practice,
            penalty: self.penalty,
            draw_group: self.draw_group.clone(),
            correct_layer: self.correct_layer.clone(),
            incorrect_layer: self.incorrect_layer.clone(),
            try_again_layer: self.try_again_layer.clone(),
            accepted: self.accepted.clone(),
            case_sensitive: self.case_sensitive,
            numeric_answers: self.numeric_answers.clone(),
            word_bank_text: self.word_bank_text.clone(),
            word_bank_distractors: self.word_bank_distractors.clone(),
            word_bank_reuse: self.word_bank_reuse,
            drop_downs: self.drop_downs,
            pick_on_slide: self.pick_on_slide,
            how_many: self.how_many,
            time_limit_s: self.time_limit_s,
            pairs: self.pairs.clone(),
            hotspot_image: self.hotspot_image.clone(),
            regions: self.regions.clone(),
            markers: self.markers,
            require_all_regions: self.require_all_regions,
            drag_items: self.drag_items.clone(),
            drop_targets: self.drop_targets.clone(),
            snap_to_center: self.snap_to_center,
            return_if_wrong: self.return_if_wrong,
            one_per_target: self.one_per_target,
            drop_states_on_submit: self.drop_states_on_submit,
            correct_when: self.correct_when.clone(),
            object_feedback: self.object_feedback.clone(),
            frame: self.frame,
            prompt_object: self.prompt_object.clone(),
            input_object: self.input_object.clone(),
            prompt_frame: self.prompt_frame,
            rows_frame: self.rows_frame,
            layout_prompt_frame: self.layout_prompt_frame,
            answers_frame: self.answers_frame,
            prompt_style: self.prompt_style.clone(),
            answer_style: self.answer_style.clone(),
            timing: self.timing,
            entrance: self.entrance.clone(),
        }
    }
}

/// Closed-combo label for an optional layer reference: the layer's name (id as fallback).
pub(crate) fn layer_label(slide: &Slide, id: Option<&str>) -> String {
    match id {
        None => crate::tl!("(None)").to_owned(),
        Some(id) => slide
            .layer(id)
            .map(|l| l.name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(id)
            .to_owned(),
    }
}

/// The panel on a slide without a question: a button for a new one, and the way to grade what is
/// on the slide already. The words say where the question goes ([`crate::toolbar::insert_question`]
/// puts it on this slide only while the slide is empty).
fn show_no_question(editor: &mut crate::Editor, ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    let course = &editor.session.course;
    let slide = editor.selection.slide.as_str();
    let empty = course
        .play_slide(slide)
        .or_else(|| course.bank_slide(slide))
        .is_some_and(crate::toolbar::slide_is_untouched);
    let button = if empty {
        crate::tl!("Add a question")
    } else {
        crate::tl!("Add a question slide")
    };
    ui.vertical_centered(|ui| {
        ui.add_space(20.0);
        ui.label(
            RichText::new(crate::tl!("This slide has no question."))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_BODY),
        );
        ui.add_space(12.0);
        if crate::primary_button(ui, button).clicked() {
            crate::toolbar::insert_question(editor, QuestionKind::MultipleChoice);
        }
        if !empty && crate::convert_question::available(editor).is_ok() {
            ui.add_space(24.0);
            ui.label(
                RichText::new(crate::tl!(
                    "Or turn what is already on this slide into a question."
                ))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_BODY),
            );
            ui.add_space(8.0);
            if ui
                .button(crate::tl!("Convert to Custom Question…"))
                .clicked()
            {
                crate::convert_question::open_dialog(editor);
            }
        }
    });
}

/// Names of visible base-layer text objects that overlap the question prompt.
///
/// Uses the renderer's prompt rect so the warning and the painted prompt agree.
pub(crate) fn prompt_overlap_names(
    course: &coursecraft_course::Course,
    slide: &Slide,
) -> Vec<String> {
    if slide
        .question
        .as_ref()
        .is_none_or(coursecraft_course::question_layout::has_own_prompt)
    {
        return Vec::new();
    }
    let Some(layout) = coursecraft_course::question_layout::question_layout(
        slide,
        course.slide_size.w as f32,
        course.slide_size.h as f32,
        &[],
    ) else {
        return Vec::new();
    };
    let Some(prompt) = coursecraft_render::compose::validate_frame(&layout.prompt) else {
        return Vec::new();
    };
    slide
        .objects
        .iter()
        .filter(|object| {
            matches!(
                object.kind,
                ObjectKind::Text { .. } | ObjectKind::Shape { text: Some(_), .. }
            )
        })
        .filter(|object| object.initial_state != "hidden")
        .filter_map(|object| {
            let frame = coursecraft_render::compose::validate_frame(&object.frame)?;
            frame
                .intersects(prompt)
                .then(|| crate::triggers::object_name(slide, &object.id))
        })
        .collect()
}

/// Render the amber overlap warnings for the question prompt.
fn show_prompt_overlap_warning(ui: &mut Ui, names: &[String]) {
    let p = coursecraft_render::palette(ui.ctx());
    for name in names {
        ui.horizontal_top(|ui| {
            ui.label(
                coursecraft_render::icon(
                    coursecraft_render::Icon::Warning,
                    coursecraft_render::ICON_SM,
                )
                .color(p.warning),
            );
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::i18n::translate_with(
                            "The question prompt overlaps \"{name}\". Move it or remove it.",
                            &[("name", name)],
                        ))
                        .color(p.warning)
                        .size(coursecraft_render::SIZE_BODY),
                    )
                    .wrap(),
                );
            });
        });
    }
}

/// Base-layer objects that must not become a drag item or drop target: anything
/// with a click trigger (the submit button included) and the prompt object.
pub(crate) fn drag_blocked_ids(slide: &Slide) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    for t in slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
    {
        if let Event::Click { object } = &t.when {
            out.insert(object.clone());
        }
    }
    if let Some(prompt) = slide
        .question
        .as_ref()
        .and_then(|q| q.prompt_object.as_ref())
    {
        out.insert(prompt.clone());
    }
    out
}

/// Whether `obj_id` is part of the slide's question: the hotspot image, a drag
/// item or drop target, the prompt object, or the control that submits it.
#[must_use]
pub(crate) fn is_question_object(slide: &Slide, obj_id: &str) -> bool {
    let Some(q) = &slide.question else {
        return false;
    };
    q.hotspot_image.as_deref() == Some(obj_id)
        || q.prompt_object.as_deref() == Some(obj_id)
        || q.drag_items.iter().any(|d| d.item == obj_id)
        || q.drop_targets.iter().any(|t| t == obj_id)
        || slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
            .any(|t| {
                t.action == Action::SubmitQuestion
                    && matches!(&t.when, Event::Click { object } if object == obj_id)
            })
}

/// Whether the currently selected object is related to the slide's question.
#[must_use]
pub(crate) fn selected_object_is_question_related(
    course: &coursecraft_course::Course,
    selection: &crate::Selection,
) -> bool {
    let Some(ref obj_id) = selection.object else {
        return false;
    };
    let Some(slide) = course.slide(&selection.slide) else {
        return false;
    };
    is_question_object(slide, obj_id)
}

/// Buffered Question panel edit collected against a pre-flush course snapshot.
pub(crate) struct PendingEdits {
    slide_id: String,
    question: Option<Question>,
    region_labels: Vec<(String, String)>,
    /// `language.set_text` commands for texts typed in another language.
    translations: Vec<(&'static str, Json)>,
    /// Pending multi-question `question.set_many` command.
    multi: Option<(&'static str, Json)>,
}

/// Flush any buffered Question panel edits that haven't lost focus yet
/// before a slide switch, dock switch, or save/close, provided no external
/// command has already advanced `session.revision`.
pub(crate) fn flush_pending_edits(editor: &mut crate::Editor) {
    let pending = collect_pending_edits(editor, editor.session.revision);
    apply_pending_edits(editor, pending);
}

/// Settle an active multi-question draft when the selection or revision changes
/// or the panel disappears: commits to its original slides unless `escape` was
/// pressed or another command already moved the revision on.
fn flush_multi_draft(editor: &mut crate::Editor, escape: bool) {
    let Some(draft) = editor.ui.question.multi_draft.take() else {
        return;
    };
    if draft.revision == editor.session.revision {
        editor.ui.question.multi_edit_gen = editor.ui.question.multi_edit_gen.wrapping_add(1);
        if !escape && let Some((cmd, params)) = draft.to_command(&editor.session.course) {
            editor.run(cmd, params);
        }
    } else if draft.dirty {
        editor.ui.question.multi_edit_gen = editor.ui.question.multi_edit_gen.wrapping_add(1);
    }
}

/// Flush a multi-question draft whose widget was not drawn this frame (for example
/// when the Question panel closed or switched away without going through the
/// Question panel draw path).
pub(crate) fn flush_stale_multi_draft(editor: &mut crate::Editor, ctx: &egui::Context) {
    let current_pass = ctx.cumulative_pass_nr();
    let Some(draft) = editor.ui.question.multi_draft.as_ref() else {
        return;
    };
    if draft.drawn_pass < current_pass {
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let rev_before = editor.session.revision;
        flush_multi_draft(editor, escape);
        if editor.session.revision != rev_before {
            ctx.request_repaint();
        }
    } else if draft.revision != editor.session.revision && draft.dirty {
        editor.ui.question.multi_draft = None;
        editor.ui.question.multi_edit_gen = editor.ui.question.multi_edit_gen.wrapping_add(1);
    }
}

pub(crate) fn collect_pending_edits(
    editor: &crate::Editor,
    expected_rev: u64,
) -> Option<PendingEdits> {
    let multi = editor
        .ui
        .question
        .multi_draft
        .as_ref()
        .filter(|draft| draft.revision == expected_rev)
        .and_then(|draft| draft.to_command(&editor.session.course));
    if editor.ui.question.last_synced_revision != expected_rev
        || editor.ui.question.last_synced_slide.is_empty()
    {
        return multi.map(|multi| PendingEdits {
            slide_id: String::new(),
            question: None,
            region_labels: Vec::new(),
            translations: Vec::new(),
            multi: Some(multi),
        });
    }
    let prev_slide_id = editor.ui.question.last_synced_slide.clone();
    let Some(slide) = editor.session.course.slide(&prev_slide_id) else {
        return multi.map(|multi| PendingEdits {
            slide_id: String::new(),
            question: None,
            region_labels: Vec::new(),
            translations: Vec::new(),
            multi: Some(multi),
        });
    };
    let Some(existing_q) = slide.question.as_ref() else {
        return multi.map(|multi| PendingEdits {
            slide_id: String::new(),
            question: None,
            region_labels: Vec::new(),
            translations: Vec::new(),
            multi: Some(multi),
        });
    };
    let (next_q, translations) = editor.ui.question.main_edit();
    let question = (next_q != *existing_q).then_some(next_q);
    let region_labels: Vec<(String, String)> = existing_q
        .regions
        .iter()
        .filter_map(|r| {
            let key = format!("region/{}", r.id);
            if editor.ui.question.translation(&key).is_some() {
                return None;
            }
            let buf = editor.ui.question.region_label_edits.get(&r.id)?;
            if buf == &r.label {
                return None;
            }
            let normalized: String = buf.trim().chars().take(200).collect();
            (normalized != r.label).then(|| (r.id.clone(), normalized))
        })
        .collect();
    if question.is_none() && region_labels.is_empty() && translations.is_empty() && multi.is_none()
    {
        None
    } else {
        Some(PendingEdits {
            slide_id: prev_slide_id,
            question,
            region_labels,
            translations,
            multi,
        })
    }
}

impl PendingEdits {
    /// The commands a flush would run, in its order.
    pub(crate) fn into_commands(self) -> Vec<(&'static str, serde_json::Value)> {
        let mut commands = self.translations;
        if let Some(question) = self.question {
            commands.push((
                "question.set",
                serde_json::json!({ "slide": self.slide_id, "question": question }),
            ));
        }
        commands.extend(self.region_labels.into_iter().map(|(id, label)| {
            (
                "question.update_region",
                serde_json::json!({ "slide": self.slide_id, "id": id, "label": label }),
            )
        }));
        if let Some(multi) = self.multi {
            commands.push(multi);
        }
        commands
    }
}

pub(crate) fn apply_pending_edits(editor: &mut crate::Editor, pending: Option<PendingEdits>) {
    let Some(PendingEdits {
        slide_id,
        question,
        region_labels,
        translations,
        multi,
    }) = pending
    else {
        return;
    };
    let revision = editor.session.revision;
    if let Some((cmd, params)) = multi {
        editor.ui.question.multi_draft = None;
        editor.ui.question.multi_edit_gen = editor.ui.question.multi_edit_gen.wrapping_add(1);
        editor.run(cmd, params);
    }
    for (command, params) in translations {
        editor.run(command, params);
    }
    if let Some(question) = question {
        let rev_before = editor.session.revision;
        editor.run(
            "question.set",
            serde_json::json!({
                "slide": slide_id,
                "question": question,
            }),
        );
        if editor.session.revision != rev_before {
            editor.ui.question.last_synced_revision = editor.session.revision;
            if let Some(updated_slide) = editor.session.course.slide(&slide_id) {
                #[cfg(test)]
                crate::guard_counters::note_slide_clone();
                editor.ui.question.cached_slide = Some(std::sync::Arc::new(updated_slide.clone()));
            }
        }
    }
    for (region_id, label) in region_labels {
        let rev_before = editor.session.revision;
        editor.run(
            "question.update_region",
            serde_json::json!({
                "slide": slide_id,
                "id": region_id,
                "label": label,
            }),
        );
        if editor.session.revision != rev_before {
            editor.ui.question.last_synced_revision = editor.session.revision;
            if let Some(reg) = editor
                .ui
                .question
                .regions
                .iter_mut()
                .find(|r| r.id == region_id)
            {
                reg.label.clone_from(&label);
            }
            editor
                .ui
                .question
                .region_label_edits
                .insert(region_id, label);
            if let Some(updated_slide) = editor.session.course.slide(&slide_id) {
                #[cfg(test)]
                crate::guard_counters::note_slide_clone();
                editor.ui.question.cached_slide = Some(std::sync::Arc::new(updated_slide.clone()));
            }
        }
    }
    // What was refused stays in its field.
    if editor.session.revision != revision {
        resync_translated(editor);
    }
}

/// Forget the buffers of a translated question after a command, so they are
/// read again in that language rather than the main one.
fn resync_translated(editor: &mut crate::Editor) {
    if editor.ui.question.shown_tag.is_some() {
        editor.ui.question.last_synced_revision = u64::MAX;
    }
}

pub(crate) fn sync_question_slide(editor: &mut crate::Editor) -> Option<std::sync::Arc<Slide>> {
    if editor.ui.question.last_synced_slide != editor.selection.slide
        && editor.ui.question.last_synced_revision == editor.session.revision
    {
        flush_pending_edits(editor);
    }
    let tag = editor
        .ui
        .languages
        .canvas_language(&editor.session.course)
        .map(ToOwned::to_owned);
    if editor.ui.question.shown_tag != tag {
        // What was typed belongs to the language it was typed in.
        flush_pending_edits(editor);
        editor.ui.question.shown_tag.clone_from(&tag);
        editor.ui.question.last_synced_revision = u64::MAX;
    }
    let revision = editor.session.revision;
    let texts = tag.as_ref().map(|tag| {
        editor
            .ui
            .course
            .languages
            .texts(&editor.session.course, revision, tag)
    });
    let crate::Editor {
        session,
        selection,
        ui: editor_ui,
        ..
    } = editor;
    let slide = session.course.slide(&selection.slide)?;
    if slide.draw.is_some() {
        return None;
    }
    let state = &mut editor_ui.question;
    if state.last_synced_revision != revision || state.last_synced_slide != slide.id {
        let translated = tag
            .as_deref()
            .zip(texts.as_deref())
            .and_then(|(tag, texts)| {
                question_in_language(
                    slide,
                    PropertyLanguage {
                        course: &session.course,
                        tag,
                        texts: texts.as_slice(),
                    },
                )
            });
        match translated {
            Some((shown_slide, shown)) => {
                state.sync(&shown_slide, revision);
                state.shown = Some(Box::new(shown));
            }
            None => state.sync(slide, revision),
        }
    }
    state.cached_slide.clone()
}

/// The Question section of Properties: what the slide asks, and the way to the Question
/// panel, the one place a question is edited in.
pub fn show_question_link(editor: &mut crate::Editor, ui: &mut Ui) {
    let Some(kind) = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|slide| slide.question.as_ref())
        .map(|question| question.kind)
    else {
        return;
    };
    crate::properties::inspector_row(ui, "Kind", |ui| {
        ui.label(crate::tl!(question_kind_name(kind)));
    });
    if crate::quiet_primary_button(ui, crate::tl!("Edit question")).clicked() {
        crate::dock::request_bottom_tab(editor, crate::BottomTab::Question);
    }
}

/// Render the Question panel.
pub fn show_question_tab(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
) {
    crate::triggers::column_panel_frame(editor).show(ui, |ui| question_panel(editor, ui, actions));
}

fn question_panel(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
) {
    if !editor.selection.also_slides.is_empty() {
        let mut rows = selected_question_rows(editor);
        if rows.len() >= 2 {
            if !editor.ui.question.in_multi_selection {
                // Save what was typed in the one-question form to its own slide first.
                let rev_before = editor.session.revision;
                flush_pending_edits(editor);
                crate::question_form::flush_pending_edits(editor);
                editor.ui.question.in_multi_selection = true;
                if editor.session.revision != rev_before {
                    rows = selected_question_rows(editor);
                }
            }
            if let Some(draft) = &editor.ui.question.multi_draft {
                let same_selection = draft.slides.len() == rows.len()
                    && draft
                        .slides
                        .iter()
                        .zip(&rows)
                        .all(|(id, row)| id == &row.id);
                if !same_selection || draft.revision != editor.session.revision {
                    let escape = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
                    let rev_before = editor.session.revision;
                    flush_multi_draft(editor, escape);
                    if editor.session.revision != rev_before {
                        rows = selected_question_rows(editor);
                    }
                }
            }
            if rows.len() >= 2 {
                scroll_question_panel(editor, ui, |editor, ui| {
                    show_multi_question_body(editor, ui, actions, &rows);
                });
                return;
            }
        }
    }
    if editor.ui.question.multi_draft.is_some() {
        let escape = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        flush_multi_draft(editor, escape);
    }
    editor.ui.question.in_multi_selection = false;
    if editor.ui.question.last_synced_slide != editor.selection.slide
        && editor.ui.question.last_synced_revision == editor.session.revision
    {
        flush_pending_edits(editor);
    }
    let slide_arc = {
        let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
            ui.label(crate::tl!("No slide selected"));
            return;
        };
        // A draw slide has no question of its own; its questions come from a bank.
        if slide.draw.is_some() {
            ui.add(
                egui::Label::new(crate::tl!(
                    "This slide draws questions from a bank. Edit the draw in Properties."
                ))
                .wrap(),
            );
            return;
        }
        let Some(slide_arc) = sync_question_slide(editor) else {
            return;
        };
        slide_arc
    };
    let slide_clone: &Slide = &slide_arc;

    if slide_clone.question.is_none() {
        show_no_question(editor, ui);
        return;
    }

    scroll_question_panel(editor, ui, |editor, ui| {
        show_question_editor_body(editor, ui, slide_clone, actions, "bottom_question_panel");
    });
}

fn scroll_question_panel(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    body: impl FnOnce(&mut crate::Editor, &mut Ui),
) {
    // Docked, the scroll bar runs in the panel's outer margin, clear of the fields.
    let margin = if editor.ui.dock.enabled {
        coursecraft_render::PANEL_MARGIN
    } else {
        0.0
    };
    let mut room = ui.available_rect_before_wrap();
    let is_rtl = crate::i18n::is_rtl();
    if is_rtl {
        room.min.x -= margin;
    } else {
        room.max.x += margin;
    }
    let scroll_margin = if is_rtl {
        egui::Margin {
            left: margin as i8,
            ..egui::Margin::ZERO
        }
    } else {
        egui::Margin {
            right: margin as i8,
            ..egui::Margin::ZERO
        }
    };
    let scroll_out = ui
        .scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
            ScrollArea::vertical()
                .id_salt("question_panel_scroll")
                .auto_shrink([false, false])
                // Rows below the fold are reached by scrolling; show the bar so that is visible.
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .show(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(scroll_margin)
                        .show(ui, |ui| body(editor, ui));
                })
        })
        .inner;
    editor.ui.question.scroll_offset_y = scroll_out.state.clamped_offset().y;
    editor.ui.question.scroll_inner_rect = scroll_out.inner_rect;
    editor.ui.question.scroll_overflow_y =
        (scroll_out.content_size.y - scroll_out.inner_rect.height()).max(0.0);
}

/// True when two or more selected slides have a question (and Master View is off).
///
/// Scans slides in a single pass and builds the selected-id set lazily on the first
/// question slide, so large multi-selections on courses without questions do zero
/// allocations and never go quadratic.
pub(crate) fn has_multi_question_selection(editor: &crate::Editor) -> bool {
    if editor.ui.master_view || editor.selection.also_slides.is_empty() {
        return false;
    }
    let course = &editor.session.course;
    let mut selected: Option<std::collections::HashSet<&str>> = None;
    let mut found = 0usize;
    for slide in course
        .slides()
        .chain(course.banks.iter().flat_map(|bank| bank.slides.iter()))
    {
        if slide.question.is_none() {
            continue;
        }
        let ids = selected.get_or_insert_with(|| {
            let mut set = std::collections::HashSet::with_capacity(
                editor.selection.also_slides.len().saturating_add(1),
            );
            if !editor.selection.slide.is_empty() {
                set.insert(editor.selection.slide.as_str());
            }
            for id in &editor.selection.also_slides {
                if !id.is_empty() {
                    set.insert(id.as_str());
                }
            }
            set
        });
        if ids.contains(slide.id.as_str()) {
            found += 1;
            if found >= 2 {
                return true;
            }
        }
    }
    false
}

/// The settings of one question in a multi-slide selection, and whether it has each.
struct SelectedQuestion {
    id: String,
    points: Option<u32>,
    penalty: Option<u32>,
    attempts: Option<u32>,
    shuffle: Option<bool>,
    time_limit_s: Option<Option<u32>>,
}

fn selected_question_rows(editor: &crate::Editor) -> Vec<SelectedQuestion> {
    let course = &editor.session.course;
    let questions: std::collections::HashMap<&str, &Question> = course
        .slides()
        .chain(course.banks.iter().flat_map(|bank| bank.slides.iter()))
        .filter_map(|slide| slide.question.as_ref().map(|q| (slide.id.as_str(), q)))
        .collect();
    if questions.len() < 2 {
        return Vec::new();
    }
    editor
        .selection
        .slide_ids()
        .into_iter()
        .filter_map(|id| {
            let q = *questions.get(id.as_str())?;
            Some(SelectedQuestion {
                id,
                points: q.shows_points().then_some(q.points),
                penalty: q.shows_penalty().then_some(q.penalty),
                attempts: q.shows_attempts().then_some(q.attempts),
                shuffle: q.shows_shuffle().then_some(q.shuffle),
                time_limit_s: q.shows_time_limit().then_some(q.time_limit_s),
            })
        })
        .collect()
}

fn shared_value<T: PartialEq + Copy>(values: &[T]) -> Option<(T, bool)> {
    let first = *values.first()?;
    let mixed = values.iter().any(|value| *value != first);
    Some((first, mixed))
}

fn multi_mixed_label(ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    ui.label(
        RichText::new(crate::tl!("Mixed"))
            .size(coursecraft_render::SIZE_SMALL)
            .color(p.text_tertiary),
    );
}

fn multi_applies_note(ui: &mut Ui, count: usize, total: usize) {
    if count == 0 || count >= total {
        return;
    }
    let n = crate::i18n::ltr(&count.to_string());
    let m = crate::i18n::ltr(&total.to_string());
    let p = coursecraft_render::palette(ui.ctx());
    ui.label(
        RichText::new(crate::i18n::translate_with(
            "Applies to {n} of {m}",
            &[("n", &n), ("m", &m)],
        ))
        .size(coursecraft_render::SIZE_SMALL)
        .color(p.text_tertiary),
    );
}

#[allow(clippy::too_many_arguments)]
fn multi_question_drag(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    field: MultiQuestionField,
    slides: &[String],
    current: u32,
    mixed: bool,
    other_part: u32,
    first_limit: u32,
    configure: impl for<'a> FnOnce(DragValue<'a>) -> DragValue<'a>,
) -> Option<(Vec<String>, u32)> {
    let active = editor
        .ui
        .question
        .multi_draft
        .as_ref()
        .filter(|draft| draft.field == field)
        .map(|draft| (draft.value, draft.dirty));
    let edit_gen = editor.ui.question.multi_edit_gen;
    let (_, edit) = ui
        .push_id(("question_many_selected", edit_gen, field), |ui| {
            crate::grid_panel::drag_edit_mixed(ui, current, mixed, active, configure)
        })
        .inner;
    match edit {
        crate::grid_panel::DragEdit::Editing { value, dirty } => {
            let pass = ui.ctx().cumulative_pass_nr();
            if let Some(draft) = editor
                .ui
                .question
                .multi_draft
                .as_mut()
                .filter(|draft| draft.field == field)
            {
                draft.value = value;
                draft.dirty = dirty;
                draft.drawn_pass = pass;
            } else {
                // A field drawn earlier took the focus: the one typed in before has not been
                // drawn yet in this frame, so what was typed there is stored here.
                if let Some(previous) = editor.ui.question.multi_draft.take()
                    && previous.revision == editor.session.revision
                    && let Some(command) = previous.to_command(&editor.session.course)
                {
                    actions.push(command);
                }
                editor.ui.question.multi_draft = Some(MultiQuestionDraft {
                    field,
                    slides: slides.to_vec(),
                    revision: editor.session.revision,
                    initial: current,
                    mixed,
                    value,
                    dirty,
                    other_part,
                    first_limit,
                    drawn_pass: pass,
                });
            }
            None
        }
        crate::grid_panel::DragEdit::Committed(value) => {
            let target_slides = if editor
                .ui
                .question
                .multi_draft
                .as_ref()
                .is_some_and(|draft| draft.field == field)
            {
                editor
                    .ui
                    .question
                    .multi_draft
                    .take()
                    .map_or_else(|| slides.to_vec(), |draft| draft.slides)
            } else {
                slides.to_vec()
            };
            Some((target_slides, value))
        }
        crate::grid_panel::DragEdit::Done => {
            if editor
                .ui
                .question
                .multi_draft
                .as_ref()
                .is_some_and(|draft| draft.field == field)
            {
                editor.ui.question.multi_draft = None;
            }
            None
        }
    }
}

fn show_multi_question_body(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
    rows: &[SelectedQuestion],
) {
    ui.set_max_width(ui.available_width());
    let total = rows.len();
    let slide_ids: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();
    let count = crate::i18n::ltr(&total.to_string());
    ui.label(
        RichText::new(crate::i18n::translate_with(
            "{n} questions selected",
            &[("n", &count)],
        ))
        .strong()
        .size(coursecraft_render::SIZE_BODY),
    );
    ui.add_space(coursecraft_render::SPACE_MD);

    let points_values: Vec<u32> = rows.iter().filter_map(|row| row.points).collect();
    let points_total = points_values.len();
    if let Some((points, mixed)) = shared_value(&points_values) {
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::tl!("Points"));
            let committed = multi_question_drag(
                editor,
                ui,
                actions,
                MultiQuestionField::Points,
                &slide_ids,
                points,
                mixed,
                0,
                0,
                |d| d.speed(1.0).range(0..=MAX_PASSING_POINTS).suffix(" pts"),
            );
            if mixed {
                multi_mixed_label(ui);
            }
            if let Some((target_slides, value)) = committed {
                actions.push((
                    "question.set_many",
                    serde_json::json!({ "slides": target_slides, "points": value }),
                ));
            }
        });
        multi_applies_note(ui, points_total, total);
    }

    let penalty_values: Vec<u32> = rows.iter().filter_map(|row| row.penalty).collect();
    let penalty_total = penalty_values.len();
    if let Some((penalty, mixed)) = shared_value(&penalty_values) {
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::tl!("Points off when wrong"));
            let committed = multi_question_drag(
                editor,
                ui,
                actions,
                MultiQuestionField::Penalty,
                &slide_ids,
                penalty,
                mixed,
                0,
                0,
                |d| d.speed(1.0).range(0..=MAX_QUESTION_PENALTY),
            );
            if mixed {
                multi_mixed_label(ui);
            }
            if let Some((target_slides, value)) = committed {
                actions.push((
                    "question.set_many",
                    serde_json::json!({ "slides": target_slides, "penalty": value }),
                ));
            }
        });
        multi_applies_note(ui, penalty_total, total);
    }

    let attempts_values: Vec<u32> = rows.iter().filter_map(|row| row.attempts).collect();
    let attempts_total = attempts_values.len();
    if let Some((attempts, mixed)) = shared_value(&attempts_values) {
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::tl!("Attempts (0 = unlimited)"));
            let committed = multi_question_drag(
                editor,
                ui,
                actions,
                MultiQuestionField::Attempts,
                &slide_ids,
                attempts,
                mixed,
                0,
                0,
                |d| d.speed(1.0).range(0..=MAX_QUIZ_ATTEMPTS),
            );
            if mixed {
                multi_mixed_label(ui);
            }
            if let Some((target_slides, value)) = committed {
                actions.push((
                    "question.set_many",
                    serde_json::json!({ "slides": target_slides, "attempts": value }),
                ));
            }
        });
        multi_applies_note(ui, attempts_total, total);
    }

    let shuffle_values: Vec<bool> = rows.iter().filter_map(|row| row.shuffle).collect();
    let shuffle_total = shuffle_values.len();
    if let Some((shuffle, mixed)) = shared_value(&shuffle_values) {
        ui.horizontal_wrapped(|ui| {
            let mut checked = !mixed && shuffle;
            let response = crate::widgets::checkbox_indeterminate(
                ui,
                &mut checked,
                crate::tl!("Shuffle"),
                mixed,
            );
            if mixed {
                multi_mixed_label(ui);
            }
            if response.changed() {
                actions.push((
                    "question.set_many",
                    serde_json::json!({ "slides": slide_ids.clone(), "shuffle": checked }),
                ));
            }
        });
        multi_applies_note(ui, shuffle_total, total);
    }

    let time_values: Vec<Option<u32>> = rows.iter().filter_map(|row| row.time_limit_s).collect();
    let time_total = time_values.len();
    if time_total > 0 {
        let all_limited = time_values.iter().all(Option::is_some);
        let any_limited = time_values.iter().any(Option::is_some);
        let presence_mixed = any_limited && !all_limited;
        let limit_values: Vec<u32> = time_values.iter().filter_map(|value| *value).collect();
        let (first_limit, limits_differ) =
            shared_value(&limit_values).unwrap_or((crate::quiz_ui::NEW_QUESTION_LIMIT_S, false));
        let value_mixed = all_limited && limits_differ;
        let mut cleared_time_limit = false;
        ui.horizontal_wrapped(|ui| {
            let mut limited = all_limited;
            let response = crate::widgets::checkbox_indeterminate(
                ui,
                &mut limited,
                crate::tl!("Limit the time"),
                presence_mixed,
            );
            if presence_mixed {
                multi_mixed_label(ui);
            }
            if response.changed() {
                if limited {
                    let targets: Vec<String> = rows
                        .iter()
                        .filter(|row| row.time_limit_s == Some(None))
                        .map(|row| row.id.clone())
                        .collect();
                    if !targets.is_empty() {
                        actions.push((
                            "question.set_many",
                            serde_json::json!({
                                "slides": targets,
                                "time_limit_s": crate::quiz_ui::NEW_QUESTION_LIMIT_S,
                            }),
                        ));
                    }
                } else {
                    cleared_time_limit = true;
                    if editor
                        .ui
                        .question
                        .multi_draft
                        .as_ref()
                        .is_some_and(|draft| {
                            matches!(
                                draft.field,
                                MultiQuestionField::TimeMinutes | MultiQuestionField::TimeSeconds
                            )
                        })
                    {
                        editor.ui.question.multi_draft = None;
                        editor.ui.question.multi_edit_gen =
                            editor.ui.question.multi_edit_gen.wrapping_add(1);
                    }
                    actions.push((
                        "question.set_many",
                        serde_json::json!({
                            "slides": slide_ids.clone(),
                            "time_limit_s": serde_json::Value::Null,
                        }),
                    ));
                }
            }
        });
        if all_limited && !cleared_time_limit {
            ui.horizontal_wrapped(|ui| {
                let minutes = multi_question_drag(
                    editor,
                    ui,
                    actions,
                    MultiQuestionField::TimeMinutes,
                    &slide_ids,
                    first_limit / 60,
                    value_mixed,
                    first_limit % 60,
                    first_limit,
                    |d| {
                        d.speed(0.1)
                            .range(0..=MAX_QUIZ_TIME_LIMIT_S / 60)
                            .suffix(crate::tl!(" min"))
                    },
                );
                let seconds = multi_question_drag(
                    editor,
                    ui,
                    actions,
                    MultiQuestionField::TimeSeconds,
                    &slide_ids,
                    first_limit % 60,
                    value_mixed,
                    first_limit / 60,
                    first_limit,
                    |d| d.speed(0.2).range(0..=59).suffix(crate::tl!(" s")),
                );
                if value_mixed {
                    multi_mixed_label(ui);
                }
                if minutes.is_some() || seconds.is_some() {
                    let target_slides = minutes
                        .as_ref()
                        .or(seconds.as_ref())
                        .map_or_else(|| slide_ids.clone(), |(slides, _)| slides.clone());
                    let total = minutes
                        .map_or(first_limit / 60, |(_, value)| value)
                        .saturating_mul(60)
                        .saturating_add(seconds.map_or(first_limit % 60, |(_, value)| value))
                        .clamp(MIN_QUIZ_TIME_LIMIT_S, MAX_QUIZ_TIME_LIMIT_S);
                    if total != first_limit || value_mixed {
                        actions.push((
                            "question.set_many",
                            serde_json::json!({
                                "slides": target_slides,
                                "time_limit_s": total,
                            }),
                        ));
                    }
                }
            });
        }
        multi_applies_note(ui, time_total, total);
    }
}

fn show_question_editor_body(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide_clone: &Slide,
    actions: &mut Vec<(&'static str, Json)>,
    id_salt: &str,
) {
    let mut committed = false;
    let mut delete_question = false;
    let mut kind_change: Option<QuestionKind> = None;
    let mut structural: Vec<(&'static str, Json)> = Vec::new();
    let overlaps = prompt_overlap_names(&editor.session.course, slide_clone);

    // A question can only be graded by a control the learner can click: a
    // click trigger, or the player bar's Submit button where it shows. A
    // submit-event trigger is dead without that button.
    let submit_triggers: Vec<&Trigger> = slide_clone
        .triggers
        .iter()
        .chain(slide_clone.layers.iter().flat_map(|l| l.triggers.iter()))
        .filter(|t| t.action == Action::SubmitQuestion && !t.disabled)
        .collect();
    let needs_submit_button = !editor.session.course.bar_submits(slide_clone)
        && submit_triggers
            .iter()
            .all(|trigger| trigger.when == Event::Submit);

    ui.push_id(id_salt, |ui| {
        ui.set_max_width(ui.available_width());
        let wide = ui.available_width() >= TWO_COLUMN_MIN_WIDTH;

        // Header bar: Kind, tip line, Remove button
        if wide {
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::tl!("Kind")).strong());
                let prev_kind = editor.ui.question.kind;
                crate::widgets::styled_combo(
                    ui,
                    "question_kind_combo",
                    ui.available_width().clamp(120.0, 200.0),
                )
                .truncate()
                .selected_text(crate::tl!(question_kind_name(editor.ui.question.kind)))
                .show_ui(ui, |ui| {
                    for kind in ALL_QUESTION_KINDS {
                        ui.selectable_value(
                            &mut editor.ui.question.kind,
                            kind,
                            crate::tl!(question_kind_name(kind)),
                        );
                    }
                });

                if editor.ui.question.kind != prev_kind {
                    // `question.set_kind` seeds a valid question for the new kind.
                    // Keep the buffers on the old kind so a same-frame `question.set`
                    // (a prompt edit that also lost focus) does not write the new
                    // kind with the old payload.
                    kind_change = Some(editor.ui.question.kind);
                    editor.ui.question.kind = prev_kind;
                }

                let p = coursecraft_render::palette(ui.ctx());
                if needs_submit_button {
                    ui.separator();
                    ui.colored_label(
                        p.warning,
                        crate::tl!(
                            "No control on this slide submits the question: add a Submit button"
                        ),
                    );
                    if crate::quiet_primary_button(ui, crate::tl!("Add Submit button")).clicked() {
                        structural.push((
                            "question.add_submit_button",
                            serde_json::json!({ "slide": slide_clone.id }),
                        ));
                    }
                }

                ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                    if crate::destructive_action_button(ui, crate::tl!("Remove question")).clicked()
                    {
                        delete_question = true;
                    }
                });
            });
        } else {
            ui.horizontal(|ui| {
                setting_label(ui, crate::tl!("Kind"));
                let prev_kind = editor.ui.question.kind;
                crate::widgets::styled_combo(ui, "question_kind_combo", ui.available_width())
                    .truncate()
                    .selected_text(crate::tl!(question_kind_name(editor.ui.question.kind)))
                    .show_ui(ui, |ui| {
                        for kind in ALL_QUESTION_KINDS {
                            ui.selectable_value(
                                &mut editor.ui.question.kind,
                                kind,
                                crate::tl!(question_kind_name(kind)),
                            );
                        }
                    });

                if editor.ui.question.kind != prev_kind {
                    kind_change = Some(editor.ui.question.kind);
                    editor.ui.question.kind = prev_kind;
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                crate::question_form::view_toggle(editor, ui, false);
            });

            if needs_submit_button {
                let p = coursecraft_render::palette(ui.ctx());
                ui.add_space(4.0);
                ui.label(
                    RichText::new(crate::tl!(
                        "No control on this slide submits the question: add a Submit button"
                    ))
                    .color(p.warning),
                );
                if crate::quiet_primary_button(ui, crate::tl!("Add Submit button")).clicked() {
                    structural.push((
                        "question.add_submit_button",
                        serde_json::json!({ "slide": slide_clone.id }),
                    ));
                }
            }
        }

        ui.add_space(4.0);
        if !overlaps.is_empty() {
            show_prompt_overlap_warning(ui, &overlaps);
            ui.add_space(4.0);
        }

        if wide {
            // Two columns: prompt and choices on the left, settings stacked on the right,
            // so the whole form fits a short panel without scrolling.
            let left_w = ui.available_width() - SETTINGS_COLUMN_WIDTH - 64.0;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(left_w, 0.0),
                    crate::i18n::column_layout(),
                    |ui| {
                        ui.set_width(left_w);
                        show_prompt_and_choices(
                            editor,
                            ui,
                            slide_clone,
                            &mut committed,
                            &mut structural,
                        );
                    },
                );
                ui.separator();
                ui.allocate_ui_with_layout(
                    egui::vec2(SETTINGS_COLUMN_WIDTH, 0.0),
                    crate::i18n::column_layout(),
                    |ui| {
                        ui.set_width(SETTINGS_COLUMN_WIDTH);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(crate::tl!("Settings")).strong());
                            crate::question_form::view_toggle(editor, ui, false);
                        });
                        show_settings(
                            editor,
                            ui,
                            slide_clone,
                            &mut committed,
                            &mut structural,
                            true,
                        );
                    },
                );
            });
        } else {
            ui.add_space(coursecraft_render::SPACE_MD);
            show_prompt_and_choices(editor, ui, slide_clone, &mut committed, &mut structural);
            ui.add_space(coursecraft_render::SPACE_24);
            show_settings(
                editor,
                ui,
                slide_clone,
                &mut committed,
                &mut structural,
                true,
            );
            ui.add_space(coursecraft_render::SPACE_24);
            if crate::destructive_action_button(ui, crate::tl!("Remove question")).clicked() {
                delete_question = true;
            }
            ui.add_space(coursecraft_render::SPACE_MD);
        }
    });

    if delete_question {
        actions.push((
            "question.delete",
            serde_json::json!({
                "slide": slide_clone.id,
            }),
        ));
        return;
    }

    // Text edits first, then structural edits, then a kind switch. The kind
    // switch reads the question `question.set` just wrote and replaces only
    // the fields that belong to the new kind.
    if committed {
        let (updated, translations) = editor.ui.question.main_edit();
        actions.extend(translations);
        actions.push((
            "question.set",
            serde_json::json!({
                "slide": slide_clone.id,
                "question": updated,
            }),
        ));
    }
    actions.extend(structural);
    if let Some(kind) = kind_change {
        actions.push((
            "question.set_kind",
            serde_json::json!({
                "slide": slide_clone.id,
                "kind": kind,
            }),
        ));
    }
}

/// True when a single-line field should be written (blur or Enter).
pub(crate) fn singleline_done(ui: &Ui, response: &egui::Response) -> bool {
    let enter = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    response.lost_focus() || enter
}

/// Single-line text edit that wraps visually in narrow panels instead of clipping.
pub(crate) fn show_singleline_text_field(
    ui: &mut Ui,
    text: &mut String,
    width: f32,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    narrow: bool,
    font: Option<egui::FontId>,
) -> bool {
    if narrow {
        let mut edit = TextEdit::multiline(text)
            .desired_rows(1)
            .desired_width(width)
            .id_salt(id_salt);
        if let Some(font) = font {
            edit = edit.font(font);
        }
        let res = crate::widgets::text_field(ui, edit);
        let had_newline = text.contains(['\n', '\r']);
        if had_newline {
            text.retain(|ch| ch != '\n' && ch != '\r');
        }
        had_newline || singleline_done(ui, &res)
    } else {
        let mut edit = TextEdit::singleline(text)
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(width)
            .id_salt(id_salt);
        if let Some(font) = font {
            edit = edit.font(font);
        }
        let res = crate::widgets::text_field(ui, edit);
        singleline_done(ui, &res)
    }
}

/// Prompt plus the editor for the current kind.
///
/// Text edits set `committed_out` (`question.set`). Add, remove, reorder, and the
/// case-sensitive flag go into `structural` and are not also applied locally.
fn show_prompt_and_choices(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed_out: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
) {
    let mut committed = false;
    ui.label(RichText::new(crate::tl!("Prompt")).strong());
    let locked = editor.ui.question.locked("prompt");
    let pr = translatable(ui, locked, |ui| {
        crate::widgets::text_field(
            ui,
            TextEdit::multiline(&mut editor.ui.question.prompt)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .id_salt("question_prompt_edit"),
        )
    });
    // Both the Question tab and Properties › Slide draw this editor; one scrolled out of
    // view does not take the tracked rect from the one on screen.
    if ui.is_rect_visible(pr.rect) || editor.ui.question.prompt_edit_rect.is_none() {
        editor.ui.question.prompt_edit_rect = Some(pr.rect);
    }
    let enter =
        pr.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);
    if (pr.lost_focus() || enter)
        && Some(&editor.ui.question.prompt) != slide.question.as_ref().map(|q| &q.prompt)
    {
        committed = true;
    }

    ui.add_space(8.0);
    match editor.ui.question.kind {
        QuestionKind::MultipleChoice => {
            show_choice_rows(
                editor,
                ui,
                slide,
                &mut committed,
                structural,
                (true, true, true),
            );
        }
        QuestionKind::MultipleResponse => {
            show_choice_rows(
                editor,
                ui,
                slide,
                &mut committed,
                structural,
                (false, true, true),
            );
        }
        QuestionKind::TrueFalse => {
            show_choice_rows(
                editor,
                ui,
                slide,
                &mut committed,
                structural,
                (true, false, true),
            );
        }
        QuestionKind::FillIn => show_fill_in(editor, ui, slide, &mut committed, structural, None),
        QuestionKind::Numeric => show_numeric(editor, ui, slide, &mut committed, structural),
        QuestionKind::WordBank => {
            show_word_bank(editor, ui, slide, &mut committed, structural, None);
        }
        QuestionKind::Sequence => {
            show_sequence(editor, ui, slide, &mut committed, structural, None);
        }
        QuestionKind::Matching => show_pairs(editor, ui, slide, &mut committed, structural, None),
        QuestionKind::Hotspot => show_hotspot(editor, ui, slide, &mut committed, structural),
        QuestionKind::DragDrop => show_drag_drop(editor, ui, slide, &mut committed, structural),
        QuestionKind::Likert => show_choice_rows(
            editor,
            ui,
            slide,
            &mut committed,
            structural,
            (true, true, false),
        ),
        QuestionKind::ShortAnswer | QuestionKind::Essay => {
            let p = coursecraft_render::palette(ui.ctx());
            ui.label(
                coursecraft_render::caption(crate::tl!(
                    "Learners type their own answer. It is not graded."
                ))
                .color(p.text_secondary),
            );
        }
        QuestionKind::Freeform => show_freeform(editor, ui, slide, &mut committed),
    }
    // The kinds with answer choices offer it beside their choices.
    if !coursecraft_course::question_layout::kind_has_placeable_choices(editor.ui.question.kind)
        && slide.question.as_ref().is_some_and(layout_is_changed)
        && crate::quiet_button_enabled(
            ui,
            crate::tl!("Reset layout"),
            crate::QuietTone::Secondary,
            true,
            crate::tl!("Nothing has been moved"),
        )
        .on_hover_text(crate::tl!(
            "Put the question text and the answers back in their places"
        ))
        .clicked()
    {
        structural.push((
            "question.reset_layout",
            serde_json::json!({ "slide": slide.id }),
        ));
    }
    *committed_out |= committed;
}

/// The freeform question's `correct_when` condition, edited with the trigger
/// form's condition builder.
fn show_freeform(editor: &mut crate::Editor, ui: &mut Ui, slide: &Slide, committed: &mut bool) {
    let p = coursecraft_render::palette(ui.ctx());
    ui.label(RichText::new(crate::tl!("Correct when")).strong());
    ui.label(
        coursecraft_render::caption(crate::tl!(
            "Design the slide yourself. Submit grades the condition."
        ))
        .color(p.text_secondary),
    );
    let Some(condition) = editor.ui.question.correct_when.clone() else {
        ui.label(
            coursecraft_render::caption(crate::tl!("No condition set.")).color(p.text_secondary),
        );
        return;
    };
    let mut node = crate::triggers::ConditionNode::from_condition(&condition);
    let before = node.clone();
    crate::triggers::render_condition_editor(&mut node, ui, slide, &editor.session.course, 1);
    if node != before
        && let Ok(condition) = node.to_condition()
    {
        editor.ui.question.correct_when = Some(condition);
        *committed = true;
    }
}

/// Choice rows. The last argument is `(single, list_edit, marks)`: `single` is a radio (one correct); `list_edit` shows add, reorder, and remove.
/// `marks` draws the correct marker and lets the first choice start correct; survey
/// choices (`marks: false`) never mark a choice correct.
fn show_choice_rows(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
    (single, list_edit, marks): (bool, bool, bool),
) {
    let p = coursecraft_render::palette(ui.ctx());
    let narrow_panel = is_narrow(ui);
    let avail_w = (ui.clip_rect().max.x - ui.cursor().min.x - 8.0)
        .max(80.0)
        .min(ui.available_width());
    let choices_lbl = crate::tl!("Choices");
    let reset_lbl = crate::tl!("Reset layout");
    let add_lbl = crate::tl!("+ Add choice");
    let moved = slide.question.as_ref().is_some_and(layout_is_changed);
    let show_reset = moved || !narrow_panel;
    let show_add = list_edit && (marks || editor.ui.question.choices.len() < 11);
    let gap = ui.spacing().item_spacing.x;
    let measure = |text: &str, size: f32| {
        ui.painter()
            .layout_no_wrap(
                text.to_owned(),
                egui::FontId::proportional(size),
                egui::Color32::PLACEHOLDER,
            )
            .size()
            .x
    };
    let btn_pad = 2.0 * coursecraft_render::SPACE_MD;
    let row_w = measure(
        choices_lbl,
        if narrow_panel {
            coursecraft_render::SIZE_BODY
        } else {
            coursecraft_render::SIZE_CAPTION
        },
    ) + if show_reset {
        gap + measure(reset_lbl, coursecraft_render::SIZE_BODY) + btn_pad
    } else {
        0.0
    } + if show_add {
        gap + measure(add_lbl, coursecraft_render::SIZE_BODY) + btn_pad
    } else {
        0.0
    };
    let stack_add = show_add && row_w > avail_w;

    let draw_choices_and_reset = |ui: &mut Ui, structural: &mut Vec<(&'static str, Json)>| {
        if narrow_panel {
            ui.label(RichText::new(choices_lbl).strong());
        } else {
            ui.label(coursecraft_render::caption(choices_lbl).color(p.text_secondary));
        }
        // The narrow panel offers it when there is something to put back.
        if show_reset
            && crate::quiet_button_enabled(
                ui,
                reset_lbl,
                crate::QuietTone::Secondary,
                moved,
                crate::tl!("Nothing has been moved"),
            )
            .on_hover_text(crate::tl!(
                "Put the question text and the answers back in their places"
            ))
            .clicked()
        {
            structural.push((
                "question.reset_layout",
                serde_json::json!({ "slide": slide.id }),
            ));
        }
    };
    let draw_add = |ui: &mut Ui, editor: &mut crate::Editor, committed: &mut bool| {
        if crate::quiet_primary_button(ui, add_lbl).clicked() {
            let next_id = next_choice_id(&editor.ui.question.choices);
            let is_first = editor.ui.question.choices.is_empty();
            editor.ui.question.choices.push(Choice {
                feedback_layer: None,
                picture: None,
                frame: None,
                object: None,
                id: next_id,
                text: String::new(),
                correct: marks && is_first,
                points: 0,
            });
            *committed = true;
        }
    };

    ui.horizontal(|ui| {
        draw_choices_and_reset(ui, structural);
        if show_add && !stack_add {
            draw_add(ui, editor, committed);
        }
    });
    if stack_add {
        ui.horizontal(|ui| {
            draw_add(ui, editor, committed);
        });
    }

    let choices_count = editor.ui.question.choices.len();
    let mut choice_to_remove = None;
    let mut choice_to_swap = None;
    let per_answer = editor.ui.question.scoring == Scoring::PerAnswer;
    // In a narrow panel the buttons sit close together, so the row stays one line.
    let button_gap = if narrow_panel {
        0.0
    } else {
        ui.spacing().item_spacing.x
    };
    let mut reserve = if narrow_panel {
        if list_edit {
            3.0 * coursecraft_render::CONTROL_COMPACT + 4.0
        } else {
            0.0
        }
    } else if list_edit {
        170.0
    } else {
        48.0
    };
    if per_answer && !narrow_panel {
        reserve += 64.0;
    }
    // Width of the `{cid}.` label plus optional radio/checkbox in single-row mode.
    let prefix_est = if marks { 70.0 } else { 22.0 };

    for idx in 0..choices_count {
        let Some((cid, is_correct)) = editor
            .ui
            .question
            .choices
            .get(idx)
            .map(|c| (c.id.clone(), c.correct))
        else {
            continue;
        };
        let row_avail = ui.available_width();
        let tight = narrow_panel || row_avail - prefix_est - reserve < MIN_INLINE_TEXT_WIDTH;
        // The points of an answer take a line of their own under it in a narrow panel.
        let stack = per_answer && tight;
        let mut text_indent = 0.0_f32;

        let draw_points = |ui: &mut Ui, editor: &mut crate::Editor, committed: &mut bool| {
            if per_answer {
                let saved = slide
                    .question
                    .as_ref()
                    .and_then(|q| q.choices.get(idx))
                    .map(|c| c.points);
                let pr = {
                    let Some(c) = editor.ui.question.choices.get_mut(idx) else {
                        return;
                    };
                    ui.add(
                        DragValue::new(&mut c.points)
                            .speed(1.0)
                            .range(-1000..=1000)
                            .suffix(" pts"),
                    )
                }
                .on_hover_text(crate::tl!("Points for this answer"));
                let enter = pr.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let current = editor.ui.question.choices.get(idx).map(|c| c.points);
                if (pr.drag_stopped() || pr.lost_focus() || enter) && current != saved {
                    *committed = true;
                }
            }
        };
        let draw_buttons = |ui: &mut Ui,
                            choice_to_swap: &mut Option<(usize, usize)>,
                            choice_to_remove: &mut Option<usize>| {
            ui.spacing_mut().item_spacing.x = button_gap;
            if list_edit {
                if icon_button_enabled_reason(
                    ui,
                    Icon::ArrowUp,
                    idx > 0,
                    crate::tl!("Move up"),
                    crate::tl!("Already first"),
                )
                .clicked()
                {
                    *choice_to_swap = Some((idx, idx - 1));
                }
                if icon_button_enabled_reason(
                    ui,
                    Icon::ArrowDown,
                    idx + 1 < choices_count,
                    crate::tl!("Move down"),
                    crate::tl!("Already last"),
                )
                .clicked()
                {
                    *choice_to_swap = Some((idx, idx + 1));
                }
                let min_choices = if marks { 2 } else { 1 };
                let can_remove = choices_count > min_choices;
                let remove_reason = if min_choices == 2 {
                    "At least two choices are required"
                } else {
                    "At least one choice is required"
                };
                if icon_button_danger_reason(
                    ui,
                    Icon::Trash,
                    can_remove,
                    crate::tl!("Remove choice"),
                    remove_reason,
                )
                .clicked()
                {
                    *choice_to_remove = Some(idx);
                }
            }
        };

        ui.horizontal(|ui| {
            let row_start_x = ui.cursor().min.x;
            if tight {
                ui.spacing_mut().item_spacing.x = 4.0;
            }
            if !narrow_panel {
                ui.label(RichText::new(format!("{cid}.")).strong());
            }

            if marks {
                let prev_interact_x = ui.spacing().interact_size.x;
                let prev_pad_x = ui.spacing().button_padding.x;
                if tight {
                    ui.spacing_mut().interact_size.x = 24.0;
                    ui.spacing_mut().button_padding.x = 4.0;
                }
                if single {
                    if crate::widgets::radio(ui, is_correct, "")
                        .on_hover_text(crate::tl!("Mark as correct choice"))
                        .clicked()
                        && !is_correct
                    {
                        for (ci, c) in editor.ui.question.choices.iter_mut().enumerate() {
                            c.correct = ci == idx;
                        }
                        *committed = true;
                    }
                } else {
                    let mut checked = is_correct;
                    if crate::widgets::checkbox(ui, &mut checked, "")
                        .on_hover_text(crate::tl!("Mark as correct choice"))
                        .changed()
                    {
                        if let Some(c) = editor.ui.question.choices.get_mut(idx) {
                            c.correct = checked;
                        }
                        *committed = true;
                    }
                }
                ui.spacing_mut().interact_size.x = prev_interact_x;
                ui.spacing_mut().button_padding.x = prev_pad_x;
            }

            text_indent = (ui.cursor().min.x - row_start_x).max(0.0);

            // Leave room for the three reorder/remove buttons so narrow windows never overflow.
            // hotspot_missing warning + button needs ~700 pt to sit on one line
            let narrow = tight || ui.available_width() < 700.0;
            let text_w = if tight {
                // The width left beside the buttons, less the field's own margins.
                (ui.available_width() - reserve - 8.0).max(40.0)
            } else {
                (ui.available_width() - reserve).clamp(40.0, 320.0)
            };
            let locked = editor.ui.question.locked(&format!("choice/{cid}"));
            let text_committed = {
                let Some(c) = editor.ui.question.choices.get_mut(idx) else {
                    return;
                };
                translatable(ui, locked, |ui| {
                    show_singleline_text_field(
                        ui,
                        &mut c.text,
                        text_w,
                        format!("choice_text_{cid}"),
                        narrow,
                        None,
                    )
                })
            };
            let current = editor.ui.question.choices.get(idx).map(|c| c.text.as_str());
            let saved = slide
                .question
                .as_ref()
                .and_then(|q| q.choices.get(idx))
                .map(|c| c.text.as_str());
            if text_committed && current != saved {
                *committed = true;
            }

            if !stack {
                draw_points(ui, editor, committed);
            }
            draw_buttons(ui, &mut choice_to_swap, &mut choice_to_remove);
        });

        if stack {
            ui.horizontal(|ui| {
                if text_indent > 0.0 {
                    ui.add_space(text_indent);
                }
                draw_points(ui, editor, committed);
            });
            ui.add_space(4.0);
        }
        if !narrow_panel {
            show_choice_text_box_picker(ui, slide, &cid, structural);
        }
    }
    if narrow_panel {
        show_choice_text_boxes(editor, ui, slide, structural);
    }
    show_pick_on_slide(editor, ui, slide, structural, marks && list_edit);
    // With nothing to offer, one disabled line says the feature exists and what it needs.
    if let Some(first) = editor.ui.question.choices.first()
        && editor
            .ui
            .question
            .choices
            .iter()
            .all(|c| c.object.is_none())
        && choice_object_candidates(slide, &first.id).is_empty()
        && !narrow_panel
    {
        crate::quiet_button_enabled(
            ui,
            crate::tl!("Use text box… (add one first)"),
            crate::QuietTone::Secondary,
            false,
            crate::tl!(
                "Add a text box or button to the slide first. An answer can then take its text and look from it (it must have no click trigger)"
            ),
        );
    }

    if let Some((i1, i2)) = choice_to_swap {
        editor.ui.question.choices.swap(i1, i2);
        *committed = true;
    }
    if let Some(idx) = choice_to_remove
        && idx < editor.ui.question.choices.len()
    {
        editor.ui.question.choices.remove(idx);
        if marks
            && single
            && !editor.ui.question.choices.iter().any(|c| c.correct)
            && let Some(first) = editor.ui.question.choices.first_mut()
        {
            first.correct = true;
        }
        *committed = true;
    }
}

/// "Answers are objects on the slide" for pick one and pick many, when the slide holds an
/// object that can be one.
fn show_pick_on_slide(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    structural: &mut Vec<(&'static str, Json)>,
    picks: bool,
) {
    let offered = picks && slide.objects.iter().any(|o| o.kind.can_be_picked());
    if !offered && !editor.ui.question.pick_on_slide {
        return;
    }
    ui.add_space(4.0);
    // The course says whether it is on: turning it off can be refused.
    let mut on = editor.ui.question.pick_on_slide;
    if crate::widgets::checkbox(
        ui,
        &mut on,
        crate::tl!("The learner picks objects on the slide"),
    )
    .on_hover_text(crate::tl!(
        "Choose the object of each answer below. It is picked where it stands, with no radio button or check mark"
    ))
    .changed()
    {
        structural.push((
            "question.set_options",
            serde_json::json!({
                "slide": slide.id,
                "pick_on_slide": on,
            }),
        ));
    }
}

/// The answers that can take their text and look from a text box on the slide, folded under
/// one heading in a narrow panel: most questions never use it.
fn show_choice_text_boxes(
    editor: &crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    structural: &mut Vec<(&'static str, Json)>,
) {
    let choices = &editor.ui.question.choices;
    let set = choices.iter().filter(|c| c.object.is_some()).count();
    if set == 0
        && choices
            .iter()
            .all(|c| choice_object_candidates(slide, &c.id).is_empty())
    {
        return;
    }
    let heading = match set {
        0 => crate::tl!("Answers from text boxes").to_owned(),
        n => craft_i18n::fmt(
            crate::tl!("Answers from text boxes ({n})"),
            &[("n", &n.to_string())],
        ),
    };
    ui.add_space(4.0);
    egui::CollapsingHeader::new(heading)
        .id_salt("choice_text_boxes")
        .show(ui, |ui| {
            for choice in choices {
                ui.add(egui::Label::new(choice.text.as_str()).truncate());
                show_choice_text_box_picker(ui, slide, &choice.id, structural);
            }
        });
}

/// Whether any prompt or answer of `question` has been moved off its automatic place.
pub(crate) fn layout_is_changed(question: &Question) -> bool {
    question.prompt_frame.is_some()
        || question.rows_frame.is_some()
        || question
            .choices
            .iter()
            .any(|c| c.frame.is_some() || c.object.is_some())
}

/// Base-layer text and button objects that can draw the text of answer `choice`: not used by
/// another answer or as the prompt object, with no click trigger and not draggable.
/// Returns `(object id, name)` in slide order.
pub(crate) fn choice_object_candidates(slide: &Slide, choice: &str) -> Vec<(String, String)> {
    let Some(question) = slide.question.as_ref() else {
        return Vec::new();
    };
    let clicked = |id: &str| {
        slide
            .triggers
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
            .any(|t| matches!(&t.when, coursecraft_course::Event::Click { object } if object == id))
    };
    slide
        .objects
        .iter()
        .filter(|o| {
            question.takes_answer_object(&o.kind)
                && o.drag.is_none()
                && question.prompt_object.as_deref() != Some(o.id.as_str())
                && !clicked(&o.id)
                && !question
                    .choices
                    .iter()
                    .any(|c| c.id != choice && c.object.as_deref() == Some(o.id.as_str()))
        })
        .map(|o| (o.id.clone(), crate::triggers::object_name(slide, &o.id)))
        .collect()
}

/// "Use text box…" for one answer: the object that draws its text, or none.
fn show_choice_text_box_picker(
    ui: &mut Ui,
    slide: &Slide,
    choice: &str,
    structural: &mut Vec<(&'static str, Json)>,
) {
    let current = slide
        .question
        .as_ref()
        .and_then(|q| q.choices.iter().find(|c| c.id == choice))
        .and_then(|c| c.object.clone());
    let candidates = choice_object_candidates(slide, choice);
    // Without a text box or button to offer, the caller shows one disabled line instead.
    if candidates.is_empty() && current.is_none() {
        return;
    }
    let label = current
        .as_ref()
        .map(|id| {
            candidates
                .iter()
                .find(|(cid, _)| cid == id)
                .map_or_else(|| id.clone(), |(_, name)| name.clone())
        })
        .unwrap_or_else(|| crate::tl!("None").to_owned());
    let mut pick: Option<Option<String>> = None;
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        egui::ComboBox::from_id_salt(format!("choice_text_box_{choice}"))
            .selected_text(format!("{} {}", crate::tl!("Use text box…"), label))
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(current.is_none(), crate::tl!("None"))
                    .clicked()
                    && current.is_some()
                {
                    pick = Some(None);
                }
                for (id, name) in &candidates {
                    let on = current.as_deref() == Some(id.as_str());
                    if ui.selectable_label(on, name).clicked() && !on {
                        pick = Some(Some(id.clone()));
                    }
                }
            });
    });
    if let Some(object) = pick {
        structural.push((
            "question.set_choice_object",
            serde_json::json!({ "slide": slide.id, "choice": choice, "object": object }),
        ));
    }
}

pub(crate) fn show_fill_in(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
    answer_font: Option<&egui::FontId>,
) {
    let sid = slide.id.as_str();
    let n = editor.ui.question.accepted.len();
    let p = coursecraft_render::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(
            coursecraft_render::caption(crate::tl!("Accepted answers")).color(p.text_secondary),
        );
        if crate::quiet_button_enabled(
            ui,
            crate::tl!("+ Add answer"),
            crate::QuietTone::Accent,
            n < 50,
            crate::tl!("Maximum 50 answers reached"),
        )
        .clicked()
        {
            structural.push(("question.add_accepted", serde_json::json!({ "slide": sid })));
        }
    });

    let mut remove = None;
    for idx in 0..n {
        let stack = ui.available_width() - 48.0 < MIN_INLINE_TEXT_WIDTH;
        let draw_remove = |ui: &mut Ui, remove: &mut Option<usize>| {
            if icon_button_danger_reason(
                ui,
                Icon::Trash,
                n > 1,
                crate::tl!("Remove answer"),
                crate::tl!("At least one answer is required"),
            )
            .clicked()
            {
                *remove = Some(idx);
            }
        };
        ui.horizontal(|ui| {
            let text_w = if stack {
                f32::INFINITY
            } else {
                (ui.available_width() - 48.0).max(100.0)
            };
            let locked = editor.ui.question.locked(&format!("accepted/{idx}"));
            let text_committed = {
                let Some(slot) = editor.ui.question.accepted.get_mut(idx) else {
                    return;
                };
                translatable(ui, locked, |ui| {
                    show_singleline_text_field(
                        ui,
                        slot,
                        text_w,
                        format!("accepted_{idx}"),
                        stack,
                        answer_font.cloned(),
                    )
                })
            };
            let current = editor.ui.question.accepted.get(idx).map(String::as_str);
            let saved = slide
                .question
                .as_ref()
                .and_then(|q| q.accepted.get(idx))
                .map(String::as_str);
            if text_committed && current != saved {
                *committed = true;
            }
            if !stack {
                draw_remove(ui, &mut remove);
            }
        });
        if stack {
            ui.horizontal(|ui| {
                draw_remove(ui, &mut remove);
            });
            ui.add_space(4.0);
        }
    }
    if let Some(index) = remove {
        structural.push((
            "question.remove_accepted",
            serde_json::json!({ "slide": sid, "index": index }),
        ));
    }

    if crate::widgets::checkbox(
        ui,
        &mut editor.ui.question.case_sensitive,
        crate::tl!("Case sensitive"),
    )
    .changed()
    {
        structural.push((
            "question.set_case_sensitive",
            serde_json::json!({
                "slide": sid,
                "case_sensitive": editor.ui.question.case_sensitive,
            }),
        ));
    }
}

/// The tolerance of an exact numeric answer; 0 is none. True when it is to be saved.
fn tolerance_field(ui: &mut Ui, answer: &mut NumericAnswer) -> bool {
    // In one piece: in a narrow panel the row goes on below, not in the middle of the words.
    ui.add(egui::Label::new(crate::tl!("give or take")).extend());
    let mut tolerance = answer.tolerance.unwrap_or(0.0);
    let response = ui
        .add(
            DragValue::new(&mut tolerance)
                .speed(0.01)
                .range(0.0..=1_000_000_000.0),
        )
        .on_hover_text(crate::tl!(
            "How far from the number an answer may be and still be right. 0 takes only the number itself."
        ));
    if response.changed() {
        answer.tolerance = (tolerance > 0.0).then_some(tolerance);
    }
    let enter = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    response.drag_stopped() || response.lost_focus() || enter
}

pub(crate) fn show_numeric(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
) {
    let sid = slide.id.as_str();
    let n = editor.ui.question.numeric_answers.len();
    let p = coursecraft_render::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(
            coursecraft_render::caption(crate::tl!("Accepted answers")).color(p.text_secondary),
        );
        if crate::quiet_button_enabled(
            ui,
            crate::tl!("+ Add answer"),
            crate::QuietTone::Accent,
            n < 50,
            crate::tl!("Maximum 50 answers reached"),
        )
        .clicked()
        {
            structural.push((
                "question.add_numeric_answer",
                serde_json::json!({ "slide": sid }),
            ));
        }
    });

    let mut value_rects = Vec::with_capacity(n);
    let mut upper_rects = Vec::with_capacity(n);
    let mut remove_rects = Vec::with_capacity(n);
    let mut remove = None;
    for idx in 0..n {
        let saved = slide
            .question
            .as_ref()
            .and_then(|q| q.numeric_answers.get(idx))
            .copied();
        let mut changed = false;
        let mut value_rect = None;
        let mut upper_rect = None;
        let mut remove_rect = None;
        ui.horizontal_wrapped(|ui| {
            let Some(answer) = editor.ui.question.numeric_answers.get_mut(idx) else {
                return;
            };
            let current = answer.condition;
            crate::widgets::styled_combo(
                ui,
                format!("numeric_condition_{idx}"),
                ui.available_width().clamp(110.0, 190.0),
            )
            .truncate()
            .selected_text(crate::tl!(numeric_condition_name(current)))
            .show_ui(ui, |ui| {
                for condition in ALL_NUMERIC_CONDITIONS {
                    if ui
                        .selectable_label(
                            current == condition,
                            crate::tl!(numeric_condition_name(condition)),
                        )
                        .clicked()
                        && current != condition
                    {
                        answer.condition = condition;
                        if condition == NumericCondition::Between {
                            if answer.upper.is_none() {
                                answer.upper = Some(answer.value);
                            }
                        } else {
                            answer.upper = None;
                        }
                        if condition != NumericCondition::EqualTo {
                            answer.tolerance = None;
                        }
                        changed = true;
                    }
                }
            });
            let value_response = ui.add(DragValue::new(&mut answer.value).speed(0.1));
            value_rect = Some(value_response.rect);
            // Keep a between range ordered while either bound is edited:
            // raising the lower bound past the upper lifts the upper with
            // it (a fresh between answer starts as `0 and 0`), instead of
            // committing a range validation would refuse.
            if answer.condition == NumericCondition::Between
                && value_response.changed()
                && answer.upper.is_some_and(|upper| upper < answer.value)
            {
                answer.upper = Some(answer.value);
            }
            let enter = value_response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if value_response.drag_stopped() || value_response.lost_focus() || enter {
                changed = true;
            }
            if answer.condition == NumericCondition::Between {
                ui.label(crate::tl!("and"));
                let upper_response = {
                    let upper = answer.upper.get_or_insert(answer.value);
                    ui.add(DragValue::new(upper).speed(0.1))
                };
                upper_rect = Some(upper_response.rect);
                if upper_response.changed()
                    && let Some(upper) = answer.upper
                    && upper < answer.value
                {
                    answer.value = upper;
                }
                let enter =
                    upper_response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if upper_response.drag_stopped() || upper_response.lost_focus() || enter {
                    changed = true;
                }
            }
            if answer.condition == NumericCondition::EqualTo {
                changed |= tolerance_field(ui, answer);
            }
            let remove_response = icon_button_danger_reason(
                ui,
                Icon::Trash,
                n > 1,
                crate::tl!("Remove answer"),
                crate::tl!("At least one answer is required"),
            );
            remove_rect = Some(remove_response.rect);
            if remove_response.clicked() {
                remove = Some(idx);
            }
        });
        value_rects.push(value_rect);
        upper_rects.push(upper_rect);
        remove_rects.push(remove_rect);
        let current = editor.ui.question.numeric_answers.get(idx).copied();
        if changed && current != saved {
            *committed = true;
        }
    }
    // Both the Question tab and Properties › Slide draw this editor; one scrolled out of
    // view does not take the tracked rects from the one on screen.
    let on_screen = value_rects.iter().flatten().any(|r| ui.is_rect_visible(*r));
    if on_screen || value_rects.is_empty() || editor.ui.question.numeric_value_rects.is_empty() {
        editor.ui.question.numeric_value_rects = value_rects;
        editor.ui.question.numeric_upper_rects = upper_rects;
        editor.ui.question.numeric_remove_rects = remove_rects;
    }
    if let Some(index) = remove {
        structural.push((
            "question.remove_numeric_answer",
            serde_json::json!({ "slide": sid, "index": index }),
        ));
    }
    if crate::widgets::checkbox(
        ui,
        &mut editor.ui.question.how_many,
        crate::tl!("How many: the answer is a count"),
    )
    .on_hover_text(crate::tl!(
        "The learner gives a whole number from 0, typed or changed with plus and minus buttons"
    ))
    .changed()
    {
        structural.push((
            "question.set_options",
            serde_json::json!({ "slide": sid, "how_many": editor.ui.question.how_many }),
        ));
    }
}

pub(crate) fn show_word_bank(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
    answer_font: Option<&egui::FontId>,
) {
    let sid = slide.id.as_str();
    let p = coursecraft_render::palette(ui.ctx());
    ui.label(RichText::new(crate::tl!("Sentence")).strong());
    ui.label(
        coursecraft_render::caption(crate::tl!(
            "Write each blank's correct word between braces."
        ))
        .color(p.text_secondary),
    );
    let locked = editor.ui.question.locked("word_bank_text");
    let mut sentence_edit = TextEdit::multiline(&mut editor.ui.question.word_bank_text)
        .desired_rows(3)
        .desired_width(f32::INFINITY)
        .id_salt("word_bank_sentence_edit");
    if let Some(font) = answer_font {
        sentence_edit = sentence_edit.font(font.clone());
    }
    let response = translatable(ui, locked, |ui| {
        crate::widgets::text_field(ui, sentence_edit)
    });
    let enter = response.has_focus()
        && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);
    if (response.lost_focus() || enter)
        && Some(&editor.ui.question.word_bank_text)
            != slide.question.as_ref().map(|q| &q.word_bank_text)
    {
        *committed = true;
    }

    let blanks = coursecraft_course::word_bank_blanks_of(&editor.ui.question.word_bank_text);
    let bank_total = blanks
        .len()
        .saturating_add(editor.ui.question.word_bank_distractors.len());
    ui.horizontal_wrapped(|ui| {
        if crate::quiet_button_enabled(
            ui,
            crate::tl!("Insert blank"),
            crate::QuietTone::Accent,
            blanks.len() < 20 && bank_total < 40,
            if bank_total >= 40 {
                crate::tl!("Maximum 40 bank words reached")
            } else {
                crate::tl!("Maximum 20 blanks reached")
            },
        )
        .clicked()
        {
            let add_blank = |text: &mut String| {
                if text.is_empty() || text.ends_with(char::is_whitespace) {
                    text.push_str("{word}");
                } else {
                    text.push_str(" {word}");
                }
            };
            if editor.ui.question.translation("word_bank_text").is_some() {
                let mut main = editor.ui.question.main_edit().0;
                add_blank(&mut main.word_bank_text);
                structural.push((
                    "question.set",
                    serde_json::json!({ "slide": sid, "question": main }),
                ));
            } else {
                add_blank(&mut editor.ui.question.word_bank_text);
                *committed = true;
            }
        }
        for (i, word) in blanks.iter().enumerate() {
            let n = (i + 1).to_string();
            ui.label(coursecraft_render::caption(craft_i18n::fmt(
                crate::tl!("Blank {n}: {word}"),
                &[("n", n.as_str()), ("word", word.as_str())],
            )));
        }
    });

    ui.add_space(4.0);
    let n_distractors = editor.ui.question.word_bank_distractors.len();
    ui.horizontal(|ui| {
        ui.label(
            coursecraft_render::caption(crate::tl!("Extra bank words")).color(p.text_secondary),
        );
        if crate::quiet_button_enabled(
            ui,
            crate::tl!("+ Add word"),
            crate::QuietTone::Accent,
            bank_total < 40,
            crate::tl!("Maximum 40 bank words reached"),
        )
        .clicked()
        {
            structural.push((
                "question.add_word_bank_distractor",
                serde_json::json!({ "slide": sid }),
            ));
        }
    });
    let mut remove = None;
    for idx in 0..n_distractors {
        let stack = ui.available_width() - 48.0 < MIN_INLINE_TEXT_WIDTH;
        let draw_remove = |ui: &mut Ui, remove: &mut Option<usize>| {
            if icon_button_danger_reason(ui, Icon::Trash, true, crate::tl!("Remove word"), "")
                .clicked()
            {
                *remove = Some(idx);
            }
        };
        ui.horizontal(|ui| {
            let text_w = if stack {
                f32::INFINITY
            } else {
                (ui.available_width() - 48.0).max(100.0)
            };
            let locked = editor
                .ui
                .question
                .locked(&format!("word_bank_distractors/{idx}"));
            let text_committed = {
                let Some(slot) = editor.ui.question.word_bank_distractors.get_mut(idx) else {
                    return;
                };
                translatable(ui, locked, |ui| {
                    show_singleline_text_field(
                        ui,
                        slot,
                        text_w,
                        format!("word_bank_distractor_{idx}"),
                        stack,
                        answer_font.cloned(),
                    )
                })
            };
            let current = editor
                .ui
                .question
                .word_bank_distractors
                .get(idx)
                .map(String::as_str);
            let saved = slide
                .question
                .as_ref()
                .and_then(|q| q.word_bank_distractors.get(idx))
                .map(String::as_str);
            if text_committed && current != saved {
                *committed = true;
            }
            if !stack {
                draw_remove(ui, &mut remove);
            }
        });
        if stack {
            ui.horizontal(|ui| {
                draw_remove(ui, &mut remove);
            });
            ui.add_space(4.0);
        }
    }
    if let Some(index) = remove {
        structural.push((
            "question.remove_word_bank_distractor",
            serde_json::json!({ "slide": sid, "index": index }),
        ));
    }

    if crate::widgets::checkbox(
        ui,
        &mut editor.ui.question.word_bank_reuse,
        crate::tl!("Words can be reused"),
    )
    .changed()
    {
        structural.push((
            "question.set_word_bank_reuse",
            serde_json::json!({
                "slide": sid,
                "reuse": editor.ui.question.word_bank_reuse,
            }),
        ));
    }
}

pub(crate) fn show_sequence(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
    answer_font: Option<&egui::FontId>,
) {
    let sid = slide.id.as_str();
    let n = editor.ui.question.choices.len();
    let p = coursecraft_render::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(
            coursecraft_render::caption(crate::tl!("Items (correct order)"))
                .color(p.text_secondary),
        );
        if crate::quiet_button_enabled(
            ui,
            crate::tl!("+ Add item"),
            crate::QuietTone::Accent,
            n < 20,
            crate::tl!("Maximum 20 items reached"),
        )
        .clicked()
        {
            let next_id = next_choice_id(&editor.ui.question.choices);
            let label = format!("Item {}", n.saturating_add(1));
            editor.ui.question.choices.push(Choice {
                feedback_layer: None,
                picture: None,
                frame: None,
                object: None,
                id: next_id,
                text: label,
                correct: false,
                points: 0,
            });
            *committed = true;
        }
    });

    let mut remove = None;
    let mut reorder: Option<(String, usize)> = None;
    for idx in 0..n {
        let Some(cid) = editor.ui.question.choices.get(idx).map(|c| c.id.clone()) else {
            continue;
        };
        let stack = ui.available_width() - 22.0 - 130.0 < MIN_INLINE_TEXT_WIDTH;
        let mut text_indent = 0.0_f32;
        let draw_buttons =
            |ui: &mut Ui, reorder: &mut Option<(String, usize)>, remove: &mut Option<usize>| {
                if icon_button_enabled_reason(
                    ui,
                    Icon::ArrowUp,
                    idx > 0,
                    crate::tl!("Move up"),
                    crate::tl!("Already first"),
                )
                .clicked()
                {
                    *reorder = Some((cid.clone(), idx - 1));
                }
                if icon_button_enabled_reason(
                    ui,
                    Icon::ArrowDown,
                    idx + 1 < n,
                    crate::tl!("Move down"),
                    crate::tl!("Already last"),
                )
                .clicked()
                {
                    *reorder = Some((cid.clone(), idx + 1));
                }
                if icon_button_danger_reason(
                    ui,
                    Icon::Trash,
                    n > 2,
                    crate::tl!("Remove choice"),
                    crate::tl!("At least two choices are required"),
                )
                .clicked()
                {
                    *remove = Some(idx);
                }
            };
        ui.horizontal(|ui| {
            let row_start_x = ui.cursor().min.x;
            if stack {
                ui.spacing_mut().item_spacing.x = 4.0;
            }
            ui.label(RichText::new(format!("{}.", idx + 1)).strong());
            text_indent = (ui.cursor().min.x - row_start_x).max(0.0);
            // hotspot_missing warning + button needs ~700 pt to sit on one line
            let narrow = stack || ui.available_width() < 700.0;
            let text_w = if stack {
                f32::INFINITY
            } else {
                (ui.available_width() - 130.0).max(100.0)
            };
            let locked = editor.ui.question.locked(&format!("choice/{cid}"));
            let text_committed = {
                let Some(choice) = editor.ui.question.choices.get_mut(idx) else {
                    return;
                };
                translatable(ui, locked, |ui| {
                    show_singleline_text_field(
                        ui,
                        &mut choice.text,
                        text_w,
                        format!("seq_text_{cid}"),
                        narrow,
                        answer_font.cloned(),
                    )
                })
            };
            let current = editor.ui.question.choices.get(idx).map(|c| c.text.as_str());
            let saved = slide
                .question
                .as_ref()
                .and_then(|q| q.choices.get(idx))
                .map(|c| c.text.as_str());
            if text_committed && current != saved {
                *committed = true;
            }
            if !stack {
                draw_buttons(ui, &mut reorder, &mut remove);
            }
        });
        if stack {
            ui.horizontal(|ui| {
                if text_indent > 0.0 {
                    ui.add_space(text_indent);
                }
                draw_buttons(ui, &mut reorder, &mut remove);
            });
            ui.add_space(4.0);
        }
    }
    if crate::widgets::checkbox(
        ui,
        &mut editor.ui.question.drop_downs,
        crate::tl!("Choose each place from a list"),
    )
    .on_hover_text(crate::tl!(
        "The learner picks the place of each item from a list beside it, instead of moving the items"
    ))
    .changed()
    {
        structural.push((
            "question.set_options",
            serde_json::json!({
                "slide": sid,
                "drop_downs": editor.ui.question.drop_downs,
            }),
        ));
    }
    if let Some((id, to)) = reorder {
        structural.push((
            "question.reorder_sequence",
            serde_json::json!({ "slide": sid, "id": id, "to": to }),
        ));
    }
    if let Some(idx) = remove
        && idx < editor.ui.question.choices.len()
    {
        editor.ui.question.choices.remove(idx);
        *committed = true;
    }
}

pub(crate) fn show_pairs(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
    answer_font: Option<&egui::FontId>,
) {
    let sid = slide.id.as_str();
    let n = editor.ui.question.pairs.len();
    let p = coursecraft_render::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(coursecraft_render::caption(crate::tl!("Pairs")).color(p.text_secondary));
        if crate::quiet_button_enabled(
            ui,
            crate::tl!("+ Add pair"),
            crate::QuietTone::Accent,
            n < 20,
            crate::tl!("Maximum 20 items reached"),
        )
        .clicked()
        {
            structural.push(("question.add_pair", serde_json::json!({ "slide": sid })));
        }
    });

    let mut remove: Option<String> = None;
    let mut reorder: Option<(String, usize)> = None;
    let narrow = ui.available_width() < MIN_INLINE_TEXT_WIDTH * 2.0 + 150.0 + 20.0;
    for idx in 0..n {
        let Some(pair_id) = editor.ui.question.pairs.get(idx).map(|p| p.id.clone()) else {
            continue;
        };
        if narrow {
            let mut text_indent = 16.0_f32;
            ui.horizontal(|ui| {
                let row_start_x = ui.cursor().min.x;
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new(format!("{}.", idx + 1)).strong());
                text_indent = (ui.cursor().min.x - row_start_x).max(0.0);
                let locked = editor.ui.question.locked(&format!("pair/{pair_id}/left"));
                let left_committed = {
                    let Some(pair) = editor.ui.question.pairs.get_mut(idx) else {
                        return;
                    };
                    translatable(ui, locked, |ui| {
                        show_singleline_text_field(
                            ui,
                            &mut pair.left,
                            f32::INFINITY,
                            format!("pair_left_{pair_id}"),
                            true,
                            answer_font.cloned(),
                        )
                    })
                };
                let current = editor.ui.question.pairs.get(idx).map(|p| p.left.as_str());
                let saved = slide
                    .question
                    .as_ref()
                    .and_then(|q| q.pairs.get(idx))
                    .map(|p| p.left.as_str());
                if left_committed && current != saved {
                    *committed = true;
                }
            });
            ui.horizontal(|ui| {
                if text_indent > 0.0 {
                    ui.add_space(text_indent);
                }
                let locked = editor.ui.question.locked(&format!("pair/{pair_id}/right"));
                let right_committed = {
                    let Some(pair) = editor.ui.question.pairs.get_mut(idx) else {
                        return;
                    };
                    translatable(ui, locked, |ui| {
                        show_singleline_text_field(
                            ui,
                            &mut pair.right,
                            f32::INFINITY,
                            format!("pair_right_{pair_id}"),
                            true,
                            answer_font.cloned(),
                        )
                    })
                };
                let current = editor.ui.question.pairs.get(idx).map(|p| p.right.as_str());
                let saved = slide
                    .question
                    .as_ref()
                    .and_then(|q| q.pairs.get(idx))
                    .map(|p| p.right.as_str());
                if right_committed && current != saved {
                    *committed = true;
                }
            });
            ui.horizontal(|ui| {
                if text_indent > 0.0 {
                    ui.add_space(text_indent);
                }
                if icon_button_enabled_reason(
                    ui,
                    Icon::ArrowUp,
                    idx > 0,
                    crate::tl!("Move up"),
                    crate::tl!("Already first"),
                )
                .clicked()
                {
                    reorder = Some((pair_id.clone(), idx - 1));
                }
                if icon_button_enabled_reason(
                    ui,
                    Icon::ArrowDown,
                    idx + 1 < n,
                    crate::tl!("Move down"),
                    crate::tl!("Already last"),
                )
                .clicked()
                {
                    reorder = Some((pair_id.clone(), idx + 1));
                }
                if icon_button_danger_reason(
                    ui,
                    Icon::Trash,
                    n > 2,
                    crate::tl!("Remove pair"),
                    crate::tl!("At least two pairs are required"),
                )
                .clicked()
                {
                    remove = Some(pair_id.clone());
                }
            });
            ui.add_space(4.0);
            continue;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}.", idx + 1)).strong());
            let text_w = ((ui.available_width() - 150.0) * 0.5).max(80.0);
            let locked = editor.ui.question.locked(&format!("pair/{pair_id}/left"));
            let left_res = {
                let Some(pair) = editor.ui.question.pairs.get_mut(idx) else {
                    return;
                };
                let mut edit = TextEdit::singleline(&mut pair.left)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(text_w)
                    .id_salt(format!("pair_left_{pair_id}"));
                if let Some(font) = answer_font {
                    edit = edit.font(font.clone());
                }
                translatable(ui, locked, |ui| crate::widgets::text_field(ui, edit))
            };
            let current = editor.ui.question.pairs.get(idx).map(|p| p.left.as_str());
            let saved = slide
                .question
                .as_ref()
                .and_then(|q| q.pairs.get(idx))
                .map(|p| p.left.as_str());
            if singleline_done(ui, &left_res) && current != saved {
                *committed = true;
            }
            let locked = editor.ui.question.locked(&format!("pair/{pair_id}/right"));
            let right_res = {
                let Some(pair) = editor.ui.question.pairs.get_mut(idx) else {
                    return;
                };
                let mut edit = TextEdit::singleline(&mut pair.right)
                    .align(egui::Align2::LEFT_CENTER)
                    .desired_width(text_w)
                    .id_salt(format!("pair_right_{pair_id}"));
                if let Some(font) = answer_font {
                    edit = edit.font(font.clone());
                }
                translatable(ui, locked, |ui| crate::widgets::text_field(ui, edit))
            };
            let current = editor.ui.question.pairs.get(idx).map(|p| p.right.as_str());
            let saved = slide
                .question
                .as_ref()
                .and_then(|q| q.pairs.get(idx))
                .map(|p| p.right.as_str());
            if singleline_done(ui, &right_res) && current != saved {
                *committed = true;
            }
            if icon_button_enabled_reason(
                ui,
                Icon::ArrowUp,
                idx > 0,
                crate::tl!("Move up"),
                crate::tl!("Already first"),
            )
            .clicked()
            {
                reorder = Some((pair_id.clone(), idx - 1));
            }
            if icon_button_enabled_reason(
                ui,
                Icon::ArrowDown,
                idx + 1 < n,
                crate::tl!("Move down"),
                crate::tl!("Already last"),
            )
            .clicked()
            {
                reorder = Some((pair_id.clone(), idx + 1));
            }
            if icon_button_danger_reason(
                ui,
                Icon::Trash,
                n > 2,
                crate::tl!("Remove pair"),
                crate::tl!("At least two pairs are required"),
            )
            .clicked()
            {
                remove = Some(pair_id);
            }
        });
    }
    if let Some((id, to)) = reorder {
        structural.push((
            "question.reorder_pair",
            serde_json::json!({ "slide": sid, "id": id, "to": to }),
        ));
    }
    if let Some(id) = remove {
        structural.push((
            "question.remove_pair",
            serde_json::json!({ "slide": sid, "id": id }),
        ));
    }
}

fn show_hotspot(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    _committed: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
) {
    let sid = slide.id.as_str();

    // The hotspot image is a normal base-layer image object. Its default
    // placeholder file is not in the project's media until the author chooses
    // one, so point that out and offer the same picker the image inspector uses.
    let hotspot_image = editor
        .ui
        .question
        .hotspot_image
        .as_deref()
        .and_then(|id| slide.objects.iter().find(|o| o.id == id))
        .filter(|o| matches!(o.kind, ObjectKind::Image { .. }))
        .or_else(|| {
            slide
                .objects
                .iter()
                .find(|o| matches!(o.kind, ObjectKind::Image { .. }))
        })
        .map(|o| {
            let src = match &o.kind {
                ObjectKind::Image { src, .. } => src.as_str(),
                _ => "",
            };
            (o.id.clone(), src.to_owned())
        });
    let hotspot_missing = hotspot_image.as_ref().is_some_and(|(_, src)| {
        src.trim().is_empty() || !editor.media().iter().any(|(name, _)| name == src)
    });

    let narrow_hotspot = ui.available_width() < 660.0;
    // 1. Image picker row
    ui.horizontal(|ui| {
        ui.label(RichText::new(crate::tl!("Hotspot image")).strong());
        let base_images: Vec<(&str, String)> = slide
            .objects
            .iter()
            .filter(|o| matches!(o.kind, ObjectKind::Image { .. }))
            .map(|o| (o.id.as_str(), crate::triggers::object_name(slide, &o.id)))
            .collect();

        let current_image_id = editor.ui.question.hotspot_image.as_deref().unwrap_or("");
        let current_image_name = base_images
            .iter()
            .find(|(id, _)| *id == current_image_id)
            .map(|(_, name)| name.as_str())
            .unwrap_or(if current_image_id.is_empty() {
                "Select an image…"
            } else {
                current_image_id
            });

        crate::widgets::styled_combo(
            ui,
            "hotspot_image_combo",
            ui.available_width().clamp(100.0, 180.0),
        )
        .truncate()
        .selected_text(current_image_name)
        .show_ui(ui, |ui| {
            for (id, name) in &base_images {
                let is_selected = *id == current_image_id;
                if ui.selectable_label(is_selected, name).clicked() && !is_selected {
                    structural.push((
                        "question.set_hotspot_image",
                        serde_json::json!({
                            "slide": sid,
                            "image": *id,
                        }),
                    ));
                }
            }
        });

        if hotspot_missing && !narrow_hotspot {
            let p = coursecraft_render::palette(ui.ctx());
            ui.add_space(12.0);
            ui.label(
                coursecraft_render::icon(
                    coursecraft_render::Icon::Warning,
                    coursecraft_render::ICON_SM,
                )
                .color(p.warning),
            );
            ui.label(
                RichText::new(crate::tl!("Choose the image learners will click on."))
                    .color(p.warning)
                    .size(coursecraft_render::SIZE_BODY),
            );
            if let Some((image_id, _)) = hotspot_image.as_ref()
                && crate::quiet_primary_button(ui, crate::tl!("Choose image…")).clicked()
            {
                editor.pending_image_pick =
                    Some(crate::PendingImagePick::ReplaceObject(image_id.clone()));
                editor.request(crate::EditorRequest::PickImage);
            }
        }
    });

    if hotspot_missing && narrow_hotspot {
        let p = coursecraft_render::palette(ui.ctx());
        ui.horizontal(|ui| {
            ui.label(
                coursecraft_render::icon(
                    coursecraft_render::Icon::Warning,
                    coursecraft_render::ICON_SM,
                )
                .color(p.warning),
            );
            ui.label(
                RichText::new(crate::tl!("Choose a hotspot image."))
                    .color(p.warning)
                    .size(coursecraft_render::SIZE_BODY),
            );
        });
        if let Some((image_id, _)) = hotspot_image.as_ref()
            && crate::quiet_primary_button(ui, crate::tl!("Choose image…")).clicked()
        {
            editor.pending_image_pick =
                Some(crate::PendingImagePick::ReplaceObject(image_id.clone()));
            editor.request(crate::EditorRequest::PickImage);
        }
    }
    // Markers get their own line: the warning above can fill the whole row.
    ui.horizontal(|ui| {
        ui.label(RichText::new(crate::tl!("Markers")).strong());
        let (_, committed_markers) = crate::grid_panel::committed_drag(
            ui,
            ui.make_persistent_id("question_markers"),
            editor.ui.question.markers,
            |d| d.speed(1.0).range(1..=10),
        );
        if let Some(markers) = committed_markers {
            editor.ui.question.markers = markers;
            structural.push((
                "question.set_markers",
                serde_json::json!({
                    "slide": sid,
                    "markers": markers,
                }),
            ));
        }
    });
    let mut require_all = editor.ui.question.require_all_regions;
    if crate::widgets::checkbox(
        ui,
        &mut require_all,
        crate::tl!("Learner must find every correct area"),
    )
    .on_hover_text(crate::tl!(
        "When off, any marker inside a correct area counts as correct."
    ))
    .changed()
    {
        editor.ui.question.require_all_regions = require_all;
        structural.push((
            "question.set_markers",
            serde_json::json!({
                "slide": sid,
                "require_all_regions": require_all,
            }),
        ));
    }
    let correct_regions = editor
        .ui
        .question
        .regions
        .iter()
        .filter(|r| r.correct)
        .count();
    if editor.ui.question.require_all_regions
        && (editor.ui.question.markers as usize) < correct_regions
    {
        let p = coursecraft_render::palette(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            ui.label(
                coursecraft_render::icon(
                    coursecraft_render::Icon::Warning,
                    coursecraft_render::ICON_SM,
                )
                .color(p.warning),
            );
            ui.label(
                RichText::new(craft_i18n::fmt(
                    crate::tl!(
                        "Set Markers to at least {n}, or the learner can never mark every correct area."
                    ),
                    &[("n", correct_regions.to_string().as_str())],
                ))
                .color(p.warning)
                .size(coursecraft_render::SIZE_BODY),
            );
        });
    }

    ui.add_space(8.0);

    // 2. Regions list
    let regions = editor.ui.question.regions.clone();
    let n = regions.len();
    let p = coursecraft_render::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(coursecraft_render::caption(crate::tl!("Regions")).color(p.text_secondary));
        if crate::quiet_button_enabled(
            ui,
            crate::tl!("+ Add region"),
            crate::QuietTone::Accent,
            n < 20,
            crate::tl!("Maximum 20 items reached"),
        )
        .clicked()
        {
            structural.push(("question.add_region", serde_json::json!({ "slide": sid })));
        }
    });

    let mut remove_region: Option<String> = None;
    for (idx, r) in regions.iter().enumerate() {
        ui.horizontal(|ui| {
            let p = coursecraft_render::palette(ui.ctx());
            let is_selected = editor.ui.question.selected_region.as_deref() == Some(&r.id);
            let select_label = if is_selected {
                RichText::new(format!("● #{}", idx + 1))
                    .strong()
                    .color(p.accent_text)
            } else {
                RichText::new(format!("#{}", idx + 1))
            };
            if ui.selectable_label(is_selected, select_label).clicked() {
                editor.ui.question.selected_region = Some(r.id.clone());
            }

            // Shape combo
            let current_shape = r.shape;
            let shape_text = match current_shape {
                HotspotShape::Rect => "Rectangle",
                HotspotShape::Ellipse => "Ellipse",
            };
            crate::widgets::styled_combo(ui, format!("region_shape_{}", r.id), 120.0)
                .selected_text(shape_text)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(
                            &mut r.shape.clone(),
                            HotspotShape::Rect,
                            crate::tl!("Rectangle"),
                        )
                        .clicked()
                        && current_shape != HotspotShape::Rect
                    {
                        structural.push((
                            "question.update_region",
                            serde_json::json!({
                                "slide": sid,
                                "id": r.id,
                                "shape": "rect",
                            }),
                        ));
                    }
                    if ui
                        .selectable_value(
                            &mut r.shape.clone(),
                            HotspotShape::Ellipse,
                            crate::tl!("Ellipse"),
                        )
                        .clicked()
                        && current_shape != HotspotShape::Ellipse
                    {
                        structural.push((
                            "question.update_region",
                            serde_json::json!({
                                "slide": sid,
                                "id": r.id,
                                "shape": "ellipse",
                            }),
                        ));
                    }
                });
        });
        // The frame, the Correct box and Remove go on a second line, indented under the name:
        // one line is wider than a narrow panel.
        let narrow_region = ui.available_width() < 520.0;
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            ui.label(crate::tl!("X"));
            let (_, committed_x) = crate::grid_panel::committed_drag(
                ui,
                ui.make_persistent_id(("question_region_x", r.id.as_str())),
                r.x,
                |d| d.speed(1.0).range(-100_000.0..=100_000.0).suffix(" px"),
            );
            if let Some(x) = committed_x {
                structural.push((
                    "question.update_region",
                    serde_json::json!({
                        "slide": sid,
                        "id": r.id,
                        "x": x,
                    }),
                ));
            }

            ui.label(crate::tl!("Y"));
            let (_, committed_y) = crate::grid_panel::committed_drag(
                ui,
                ui.make_persistent_id(("question_region_y", r.id.as_str())),
                r.y,
                |d| d.speed(1.0).range(-100_000.0..=100_000.0).suffix(" px"),
            );
            if let Some(y) = committed_y {
                structural.push((
                    "question.update_region",
                    serde_json::json!({
                        "slide": sid,
                        "id": r.id,
                        "y": y,
                    }),
                ));
            }

            if !narrow_region {
                ui.label(crate::tl!("W"));
                let (_, committed_w) = crate::grid_panel::committed_drag(
                    ui,
                    ui.make_persistent_id(("question_region_w", r.id.as_str())),
                    r.w,
                    |d| d.speed(1.0).range(1.0..=100_000.0).suffix(" px"),
                );
                if let Some(w) = committed_w {
                    structural.push((
                        "question.update_region",
                        serde_json::json!({
                            "slide": sid,
                            "id": r.id,
                            "w": w,
                        }),
                    ));
                }

                ui.label(crate::tl!("H"));
                let (_, committed_h) = crate::grid_panel::committed_drag(
                    ui,
                    ui.make_persistent_id(("question_region_h", r.id.as_str())),
                    r.h,
                    |d| d.speed(1.0).range(1.0..=100_000.0).suffix(" px"),
                );
                if let Some(h) = committed_h {
                    structural.push((
                        "question.update_region",
                        serde_json::json!({
                            "slide": sid,
                            "id": r.id,
                            "h": h,
                        }),
                    ));
                }

                let mut correct = r.correct;
                let can_toggle_correct =
                    !correct || regions.iter().filter(|reg| reg.correct).count() > 1;
                if crate::widgets::checkbox_enabled(
                    ui,
                    can_toggle_correct,
                    &mut correct,
                    crate::tl!("Correct"),
                    crate::tl!("At least one region must be marked correct"),
                )
                .changed()
                {
                    structural.push((
                        "question.update_region",
                        serde_json::json!({
                            "slide": sid,
                            "id": r.id,
                            "correct": correct,
                        }),
                    ));
                }

                let can_delete =
                    n > 1 && (!r.correct || regions.iter().filter(|reg| reg.correct).count() > 1);
                let remove_reason = if n <= 1 {
                    "At least one region is required"
                } else {
                    "At least one region must be marked correct"
                };
                if icon_button_danger_reason(
                    ui,
                    Icon::Trash,
                    can_delete,
                    crate::tl!("Remove region"),
                    remove_reason,
                )
                .clicked()
                {
                    remove_region = Some(r.id.clone());
                }
            }
        });
        if narrow_region {
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                ui.label(crate::tl!("W"));
                let (_, committed_w) = crate::grid_panel::committed_drag(
                    ui,
                    ui.make_persistent_id(("question_region_w", r.id.as_str())),
                    r.w,
                    |d| d.speed(1.0).range(1.0..=100_000.0).suffix(" px"),
                );
                if let Some(w) = committed_w {
                    structural.push((
                        "question.update_region",
                        serde_json::json!({
                            "slide": sid,
                            "id": r.id,
                            "w": w,
                        }),
                    ));
                }

                ui.label(crate::tl!("H"));
                let (_, committed_h) = crate::grid_panel::committed_drag(
                    ui,
                    ui.make_persistent_id(("question_region_h", r.id.as_str())),
                    r.h,
                    |d| d.speed(1.0).range(1.0..=100_000.0).suffix(" px"),
                );
                if let Some(h) = committed_h {
                    structural.push((
                        "question.update_region",
                        serde_json::json!({
                            "slide": sid,
                            "id": r.id,
                            "h": h,
                        }),
                    ));
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                let mut correct = r.correct;
                let can_toggle_correct =
                    !correct || regions.iter().filter(|reg| reg.correct).count() > 1;
                if crate::widgets::checkbox_enabled(
                    ui,
                    can_toggle_correct,
                    &mut correct,
                    crate::tl!("Correct"),
                    crate::tl!("At least one region must be marked correct"),
                )
                .changed()
                {
                    structural.push((
                        "question.update_region",
                        serde_json::json!({
                            "slide": sid,
                            "id": r.id,
                            "correct": correct,
                        }),
                    ));
                }

                let can_delete =
                    n > 1 && (!r.correct || regions.iter().filter(|reg| reg.correct).count() > 1);
                let remove_reason = if n <= 1 {
                    "At least one region is required"
                } else {
                    "At least one region must be marked correct"
                };
                if icon_button_danger_reason(
                    ui,
                    Icon::Trash,
                    can_delete,
                    crate::tl!("Remove region"),
                    remove_reason,
                )
                .clicked()
                {
                    remove_region = Some(r.id.clone());
                }
            });
        }

        let narrow_label = ui.available_width() < 340.0;
        let translation = editor.ui.question.translation(&format!("region/{}", r.id));
        let locked = matches!(translation, Some(PropertyTranslation::NeedsMainLanguage));
        let mut show_region_label_input = |ui: &mut Ui, text_w: f32| {
            let buf = editor
                .ui
                .question
                .region_label_edits
                .entry(r.id.clone())
                .or_insert_with(|| r.label.clone());
            let res = translatable(ui, locked, |ui| {
                crate::widgets::text_field(
                    ui,
                    TextEdit::singleline(buf)
                        .align(egui::Align2::LEFT_CENTER)
                        .min_size(egui::vec2(0.0, coursecraft_render::CONTROL_COMPACT))
                        .desired_width(text_w)
                        .hint_text(crate::tl!("e.g. Fire extinguisher"))
                        .id_salt(format!("region_label_{}", r.id)),
                )
            })
            .on_hover_text(crate::tl!(
                "What a screen-reader user hears for this area. Label some incorrect areas too."
            ));
            if singleline_done(ui, &res) {
                let trimmed: String = buf.trim().chars().take(200).collect();
                if PropertyLanguage::flush_field(translation.clone(), &trimmed, structural) {
                } else if trimmed != r.label {
                    structural.push((
                        "question.update_region",
                        serde_json::json!({
                            "slide": sid,
                            "id": r.id,
                            "label": trimmed,
                        }),
                    ));
                } else if *buf != r.label {
                    *buf = r.label.clone();
                }
            }
        };
        if narrow_label {
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                ui.label(crate::tl!("Screen-reader label"));
            });
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                let text_w = ui.available_width().clamp(0.0, 320.0);
                show_region_label_input(ui, text_w);
            });
        } else {
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                ui.label(crate::tl!("Screen-reader label"));
                let text_w = ui.available_width().clamp(0.0, 320.0);
                show_region_label_input(ui, text_w);
            });
        }
    }

    if let Some(id) = remove_region {
        structural.push((
            "question.remove_region",
            serde_json::json!({
                "slide": sid,
                "id": id,
            }),
        ));
    }
}

fn show_drag_drop(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    _committed: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
) {
    let sid = slide.id.as_str();

    // The three option checkboxes
    ui.horizontal_wrapped(|ui| {
        let mut snap = editor.ui.question.snap_to_center;
        if crate::widgets::checkbox(ui, &mut snap, crate::tl!("Snap to centre")).changed() {
            editor.ui.question.snap_to_center = snap;
            structural.push((
                "question.set_drag_options",
                serde_json::json!({
                    "slide": sid,
                    "snap_to_center": snap,
                }),
            ));
        }

        let mut ret = editor.ui.question.return_if_wrong;
        if crate::widgets::checkbox(ui, &mut ret, crate::tl!("Return if wrong")).changed() {
            editor.ui.question.return_if_wrong = ret;
            structural.push((
                "question.set_drag_options",
                serde_json::json!({
                    "slide": sid,
                    "return_if_wrong": ret,
                }),
            ));
        }

        let mut one = editor.ui.question.one_per_target;
        if crate::widgets::checkbox(ui, &mut one, crate::tl!("One per target")).changed() {
            editor.ui.question.one_per_target = one;
            structural.push((
                "question.set_drag_options",
                serde_json::json!({
                    "slide": sid,
                    "one_per_target": one,
                }),
            ));
        }
    });
    let mut after_submit = editor.ui.question.drop_states_on_submit;
    if crate::widgets::checkbox(
        ui,
        &mut after_submit,
        crate::tl!("Show right/wrong states only after Submit"),
    )
    .changed()
    {
        editor.ui.question.drop_states_on_submit = after_submit;
        structural.push((
            "question.set_drag_options",
            serde_json::json!({
                "slide": sid,
                "drop_states_on_submit": after_submit,
            }),
        ));
    }

    ui.add_space(8.0);

    // Rows of item -> target pickers
    let drag_items = editor.ui.question.drag_items.clone();
    let n = drag_items.len();

    let obj_name = |id: &str| crate::triggers::object_name(slide, id);

    let blocked = drag_blocked_ids(slide);
    // Objects that can still become a drag item: not already an item or a drop
    // target, and not the submit control or anything else with a click trigger.
    let available_new_items: Vec<String> = slide
        .objects
        .iter()
        .filter(|o| {
            !blocked.contains(&o.id)
                && !drag_items.iter().any(|d| d.item == o.id)
                && !editor.ui.question.drop_targets.contains(&o.id)
        })
        .map(|o| o.id.clone())
        .collect();

    let target_candidates: Vec<String> = slide
        .objects
        .iter()
        .filter(|o| !blocked.contains(&o.id) && !drag_items.iter().any(|d| d.item == o.id))
        .map(|o| o.id.clone())
        .collect();

    // Where a newly added item lands: the first existing drop target, or else
    // another free object.
    let default_target_for = |item: &str| -> Option<String> {
        editor
            .ui
            .question
            .drop_targets
            .iter()
            .find(|t| t.as_str() != item && !blocked.contains(t.as_str()))
            .cloned()
            .or_else(|| {
                target_candidates
                    .iter()
                    .find(|t| t.as_str() != item)
                    .cloned()
            })
    };

    let p = coursecraft_render::palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(
            coursecraft_render::caption(crate::tl!("Drag items & targets")).color(p.text_secondary),
        );
        let can_add = n < 20 && !available_new_items.is_empty();
        let reason = if n >= 20 {
            crate::tl!("Drag and drop allows at most 20 items")
        } else {
            crate::tl!("Every object on the slide is already a drag item or a drop target")
        };
        let add_resp = crate::quiet_button_enabled(
            ui,
            crate::tl!("+ Add item"),
            crate::QuietTone::Accent,
            can_add,
            reason,
        );
        if can_add {
            egui::Popup::menu(&add_resp).show(|ui| {
                ui.label(RichText::new(crate::tl!("Choose the object to drag")).weak());
                for item_id in &available_new_items {
                    let Some(target) = default_target_for(item_id) else {
                        continue;
                    };
                    if ui.button(obj_name(item_id)).clicked() {
                        structural.push((
                            "question.add_drag_item",
                            serde_json::json!({
                                "slide": sid,
                                "item": item_id,
                                "target": target,
                            }),
                        ));
                        ui.close();
                    }
                }
            });
        }
    });

    let mut remove_item: Option<String> = None;
    for (idx, d) in drag_items.iter().enumerate() {
        let mut stack = false;
        let mut indent = 0.0_f32;
        let item_options: Vec<&String> = std::iter::once(&d.item)
            .chain(available_new_items.iter())
            .collect();
        let draw_item =
            |ui: &mut Ui, max_combo: f32, structural: &mut Vec<(&'static str, Json)>| {
                let combo_w = ui.available_width().clamp(80.0, max_combo);
                crate::widgets::styled_combo(ui, format!("item_combo_{}", d.item), combo_w)
                    .truncate()
                    .selected_text(obj_name(&d.item))
                    .show_ui(ui, |ui| {
                        for o_id in &item_options {
                            let is_selected = **o_id == d.item;
                            if ui.selectable_label(is_selected, obj_name(o_id)).clicked()
                                && !is_selected
                            {
                                structural.push((
                                    "question.update_drag_item",
                                    serde_json::json!({
                                        "slide": sid,
                                        "item": d.item,
                                        "target": d.target,
                                        "new_item": o_id,
                                    }),
                                ));
                            }
                        }
                    });
            };
        let draw_target_and_remove =
            |ui: &mut Ui,
             max_combo: f32,
             remove_item: &mut Option<String>,
             structural: &mut Vec<(&'static str, Json)>| {
                let no_target = crate::tl!("No target (distractor)");
                let current_target_name = d
                    .target
                    .as_deref()
                    .map_or_else(|| no_target.to_string(), obj_name);
                ui.label("→");
                let combo_w = (ui.available_width() - 34.0).clamp(90.0, max_combo);
                crate::widgets::styled_combo(ui, format!("target_combo_{}", d.item), combo_w)
                    .truncate()
                    .selected_text(current_target_name)
                    .show_ui(ui, |ui| {
                        // The last item with a target keeps it: the question
                        // needs one right answer.
                        let can_clear = drag_items
                            .iter()
                            .any(|other| other.item != d.item && other.target.is_some());
                        let clear = ui
                            .add_enabled(
                                can_clear || d.target.is_none(),
                                egui::Button::selectable(d.target.is_none(), no_target),
                            )
                            .on_hover_text(crate::tl!(
                                "A wrong answer: it is right only when it stays off every target"
                            ))
                            .on_disabled_hover_text(crate::tl!("At least one item needs a target"));
                        if clear.clicked() && d.target.is_some() {
                            structural.push((
                                "question.update_drag_item",
                                serde_json::json!({
                                    "slide": sid,
                                    "item": d.item,
                                    "target": null,
                                }),
                            ));
                        }
                        for t_id in &target_candidates {
                            if t_id == &d.item {
                                continue;
                            }
                            let name = obj_name(t_id);
                            let is_selected = d.target.as_ref() == Some(t_id);
                            if ui.selectable_label(is_selected, name).clicked() && !is_selected {
                                structural.push((
                                    "question.update_drag_item",
                                    serde_json::json!({
                                        "slide": sid,
                                        "item": d.item,
                                        "target": t_id,
                                    }),
                                ));
                            }
                        }
                    });

                if icon_button_danger_reason(
                    ui,
                    Icon::Trash,
                    n > 1,
                    crate::tl!("Remove item"),
                    crate::tl!(
                        "A drag-and-drop question needs at least one item; choose a different object for it instead"
                    ),
                )
                .clicked()
                {
                    *remove_item = Some(d.item.clone());
                }
            };
        ui.horizontal(|ui| {
            let row_avail = ui.available_width();
            let row_start_x = ui.cursor().min.x;
            ui.label(RichText::new(format!("{}.", idx + 1)).strong());
            indent = (ui.cursor().min.x - row_start_x).max(0.0);
            stack = row_avail < 380.0;
            if stack {
                draw_item(ui, 180.0, structural);
            } else {
                draw_item(
                    ui,
                    ((row_avail - 80.0) / 2.0).clamp(80.0, 150.0),
                    structural,
                );
                draw_target_and_remove(ui, 150.0, &mut remove_item, structural);
            }
        });
        if stack {
            ui.horizontal(|ui| {
                if indent > 0.0 {
                    ui.add_space(indent);
                }
                draw_target_and_remove(ui, 180.0, &mut remove_item, structural);
            });
            ui.add_space(4.0);
        }
    }

    if let Some(item) = remove_item {
        structural.push((
            "question.remove_drag_item",
            serde_json::json!({
                "slide": sid,
                "item": item,
            }),
        ));
    }

    // The same two warnings the course check gives, shown where they are fixed.
    let mut warnings: Vec<String> = Vec::new();
    if editor.ui.question.one_per_target {
        let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        let mut shared: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        for target in drag_items.iter().filter_map(|d| d.target.as_deref()) {
            if !seen.insert(target) {
                shared.insert(target);
            }
        }
        for target in shared {
            warnings.push(craft_i18n::fmt(
                crate::tl!(
                    "Two or more items use {target}, but only one item can stay on a target. Turn off One per target or give each item its own target."
                ),
                &[("target", obj_name(target).as_str())],
            ));
        }
    }
    for id in &editor.ui.question.drop_targets {
        if slide.interactive_group_of_object(id).is_some() {
            warnings.push(craft_i18n::fmt(
                crate::tl!(
                    "{target} is in an interactive group, so items dropped on it are never counted. Ungroup it or turn the group's interactivity off."
                ),
                &[("target", obj_name(id).as_str())],
            ));
        }
    }
    if !warnings.is_empty() {
        let warn_color = coursecraft_render::palette(ui.ctx()).warning;
        for w in &warnings {
            ui.label(RichText::new(w).color(warn_color));
        }
    }

    ui.add_space(8.0);

    // Drop-target checklist
    ui.label(RichText::new(crate::tl!("Drop targets")).strong());
    let mut updated_targets = editor.ui.question.drop_targets.clone();
    let mut targets_changed = false;

    for o in &slide.objects {
        if drag_items.iter().any(|d| d.item == o.id) {
            continue;
        }
        if blocked.contains(&o.id) && !updated_targets.contains(&o.id) {
            continue;
        }
        let is_required = drag_items.iter().any(|d| d.target.as_ref() == Some(&o.id));
        let mut is_checked = updated_targets.contains(&o.id);
        let name = obj_name(&o.id);

        let cb = crate::widgets::checkbox_enabled(
            ui,
            !is_required,
            &mut is_checked,
            name,
            crate::tl!("Required because a drag item targets this object"),
        );
        if cb.changed() {
            if is_checked && !updated_targets.contains(&o.id) {
                if updated_targets.len() < 20 {
                    updated_targets.push(o.id.clone());
                    targets_changed = true;
                }
            } else if !is_checked && updated_targets.contains(&o.id) && !is_required {
                updated_targets.retain(|t| t != &o.id);
                targets_changed = true;
            }
        }
    }

    if targets_changed && !updated_targets.is_empty() {
        structural.push((
            "question.set_drop_targets",
            serde_json::json!({
                "slide": sid,
                "targets": updated_targets,
            }),
        ));
    }
}

/// Layer picker combo: `current` is the selected layer id (None = no layer).
fn layer_picker(
    ui: &mut Ui,
    label: &str,
    salt: &str,
    current: &mut Option<String>,
    slide: &Slide,
    committed: &mut bool,
) {
    setting_label(ui, label);
    crate::widgets::styled_combo(ui, salt, setting_width(ui))
        .truncate()
        .selected_text(layer_label(slide, current.as_deref()))
        .show_ui(ui, |ui| {
            let is_none = current.is_none();
            if ui.selectable_label(is_none, crate::tl!("(None)")).clicked() && !is_none {
                *current = None;
                *committed = true;
            }
            for l in &slide.layers {
                let is_sel = current.as_deref() == Some(&l.id);
                if ui.selectable_label(is_sel, &l.name).clicked() && !is_sel {
                    *current = Some(l.id.clone());
                    *committed = true;
                }
            }
        });
}

pub(crate) fn points_ui(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed: &mut bool,
) {
    let q = editor.ui.question.to_question();
    if !q.shows_points() {
        if !q.is_survey() && !q.practice && q.scoring == Scoring::PerAnswer {
            let n = q.max_points();
            ui.label(crate::i18n::translate_with(
                "Worth {n} points",
                &[("n", &crate::i18n::ltr(&n.to_string()))],
            ));
        }
        return;
    }
    setting_label(ui, crate::tl!("Points"));
    let pr = ui.add(
        DragValue::new(&mut editor.ui.question.points)
            .speed(1.0)
            .range(0..=1000)
            .suffix(" pts"),
    );
    let enter = pr.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if (pr.drag_stopped() || pr.lost_focus() || enter)
        && Some(editor.ui.question.points) != slide.question.as_ref().map(|q| q.points)
    {
        *committed = true;
    }
}

pub(crate) fn scoring_label(scoring: Scoring) -> &'static str {
    match scoring {
        Scoring::AllOrNothing => "All or nothing",
        Scoring::PerAnswer => "Points per answer",
        Scoring::Partial => "Partial credit",
    }
}

pub(crate) fn scoring_ui(editor: &mut crate::Editor, ui: &mut Ui, committed: &mut bool) {
    let options = scoring_options(editor.ui.question.kind);
    if options.is_empty() {
        return;
    }
    setting_label(ui, crate::tl!("Scoring"));
    let current = editor.ui.question.scoring;
    let selected = scoring_label(current);
    crate::widgets::styled_combo(ui, "question_scoring_combo", setting_width(ui))
        .truncate()
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for &scoring in options {
                let label = scoring_label(scoring);
                if ui.selectable_label(scoring == current, label).clicked() && scoring != current {
                    // Going to per-answer points prices the correct choices, so the question
                    // is not left worth nothing.
                    let mut q = editor.ui.question.to_question();
                    q.set_scoring(scoring);
                    editor.ui.question.scoring = q.scoring;
                    editor.ui.question.choices = q.choices;
                    *committed = true;
                }
            }
        });
}

pub(crate) fn attempts_ui(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed: &mut bool,
) {
    if !editor.ui.question.to_question().shows_attempts() {
        return;
    }
    if is_narrow(ui) {
        setting_label(ui, crate::tl!("Attempts"));
    } else {
        ui.label(crate::tl!("Attempts (0 = unlimited)"));
    }
    let ar = ui
        .add(
            DragValue::new(&mut editor.ui.question.attempts)
                .speed(1.0)
                .range(0..=100),
        )
        .on_hover_text(crate::tl!("0 = unlimited"));
    let enter = ar.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if (ar.drag_stopped() || ar.lost_focus() || enter)
        && Some(editor.ui.question.attempts) != slide.question.as_ref().map(|q| q.attempts)
    {
        *committed = true;
    }
}

pub(crate) fn shuffle_ui(editor: &mut crate::Editor, ui: &mut Ui, committed: &mut bool) {
    if editor.ui.question.to_question().shows_shuffle() {
        if crate::widgets::checkbox(
            ui,
            &mut editor.ui.question.shuffle,
            crate::tl!("Shuffle choices"),
        )
        .changed()
        {
            *committed = true;
        }
        return;
    }
    match editor.ui.question.kind {
        QuestionKind::Sequence | QuestionKind::Matching | QuestionKind::WordBank => {
            ui.label(crate::tl!("Shuffled each attempt"));
        }
        // A fill-in question has blanks, not choices to shuffle (`N102`). The kinds
        // that take shuffle were handled above.
        _ => {}
    }
}

/// Feedback layers, then points, attempts and shuffle. `stacked` puts every setting on its
/// own row (narrow side column); otherwise they flow in two wide rows.
fn show_settings(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed: &mut bool,
    structural: &mut Vec<(&'static str, Json)>,
    stacked: bool,
) {
    let is_survey = editor.ui.question.to_question().is_survey();
    if stacked {
        ui.label(RichText::new(crate::tl!("Feedback")).strong());
        ui.add_space(4.0);
        feedback_rows(editor, ui, slide, committed, true);
        if !is_survey
            && (editor.ui.question.attempts != 1 || editor.ui.question.try_again_layer.is_some())
        {
            ui.horizontal(|ui| {
                let q = &mut editor.ui.question;
                layer_picker(
                    ui,
                    crate::tl!("Try Again layer"),
                    "try_again_layer_combo",
                    &mut q.try_again_layer,
                    slide,
                    committed,
                );
            });
        }
        add_feedback_button(editor, ui, slide, structural);
        add_try_again_button(editor, ui, slide, structural);

        ui.add_space(coursecraft_render::SPACE_24);
        ui.label(RichText::new(crate::tl!("Scoring and attempts")).strong());
        ui.add_space(4.0);
        if is_survey {
            ui.label(crate::tl!("Not graded"));
        } else {
            ui.horizontal(|ui| points_ui(editor, ui, slide, committed));
        }
        ui.horizontal(|ui| scoring_ui(editor, ui, committed));
        ui.horizontal(|ui| attempts_ui(editor, ui, slide, committed));
        ui.horizontal(|ui| shuffle_ui(editor, ui, committed));
        if !is_survey {
            ui.horizontal(|ui| practice_ui(editor, ui, committed));
        }
        ui.horizontal_wrapped(|ui| {
            crate::quiz_ui::question_options_ui(editor, ui, slide, committed);
        });
        return;
    }
    ui.horizontal(|ui| {
        if is_survey {
            ui.label(crate::tl!("Not graded"));
        } else {
            points_ui(editor, ui, slide, committed);
        }
        ui.add_space(16.0);
        scoring_ui(editor, ui, committed);
        ui.add_space(16.0);
        attempts_ui(editor, ui, slide, committed);
        ui.add_space(16.0);
        shuffle_ui(editor, ui, committed);
    });
    ui.add_space(4.0);
    feedback_rows(editor, ui, slide, committed, false);
    if !is_survey {
        ui.horizontal(|ui| practice_ui(editor, ui, committed));
    }
    ui.horizontal_wrapped(|ui| {
        crate::quiz_ui::question_options_ui(editor, ui, slide, committed);
    });
    if !is_survey
        && (editor.ui.question.attempts != 1 || editor.ui.question.try_again_layer.is_some())
    {
        ui.horizontal(|ui| {
            let q = &mut editor.ui.question;
            layer_picker(
                ui,
                "Try Again layer",
                "try_again_layer_combo",
                &mut q.try_again_layer,
                slide,
                committed,
            );
        });
    }
    let show_feedback = !by_choice_feedback(&editor.ui.question)
        && editor.ui.question.correct_layer.is_none()
        && editor.ui.question.incorrect_layer.is_none();
    let show_try_again = !is_survey
        && editor.ui.question.attempts != 1
        && editor.ui.question.try_again_layer.is_none();
    if show_feedback || show_try_again {
        ui.horizontal(|ui| {
            add_feedback_button(editor, ui, slide, structural);
            add_try_again_button(editor, ui, slide, structural);
        });
    }
}

/// "Practice question": answered as usual but left out of the quiz score.
pub(crate) fn practice_ui(editor: &mut crate::Editor, ui: &mut Ui, committed: &mut bool) {
    if crate::widgets::checkbox(
        ui,
        &mut editor.ui.question.practice,
        crate::tl!("Practice (not scored)"),
    )
    .on_hover_text(crate::tl!(
        "Answered and given feedback as usual, but adds nothing to the quiz score"
    ))
    .changed()
    {
        *committed = true;
    }
}

/// Whether the question takes feedback by choice (one pick, one layer per choice).
pub(crate) fn takes_choice_feedback(kind: QuestionKind) -> bool {
    matches!(kind, QuestionKind::MultipleChoice | QuestionKind::TrueFalse)
}

/// Whether the panel shows feedback by choice for the current question.
fn by_choice_feedback(q: &QuestionState) -> bool {
    takes_choice_feedback(q.kind) && q.by_choice
}

/// The feedback layer pickers: Feedback by question (a correct and an incorrect layer) or,
/// for a pick-one question, by choice (a layer for each choice). `stacked` puts each picker
/// on its own row.
fn feedback_rows(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    committed: &mut bool,
    stacked: bool,
) {
    let q = &mut editor.ui.question;
    if takes_choice_feedback(q.kind) {
        ui.horizontal(|ui| {
            setting_label(ui, crate::tl!("Show"));
            let mut by = q.by_choice;
            let label = if by {
                crate::tl!("By choice")
            } else {
                crate::tl!("By question")
            };
            crate::widgets::styled_combo(ui, "feedback_mode_combo", setting_width(ui))
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut by, false, crate::tl!("By question"));
                    ui.selectable_value(&mut by, true, crate::tl!("By choice"));
                });
            if by != q.by_choice {
                q.by_choice = by;
                if !by && q.choices.iter().any(|c| c.feedback_layer.is_some()) {
                    for c in &mut q.choices {
                        c.feedback_layer = None;
                    }
                    *committed = true;
                }
            }
        });
    }
    if by_choice_feedback(q) {
        for (i, choice) in q.choices.iter_mut().enumerate() {
            let text: String = choice.text.chars().take(24).collect();
            let label = format!("{}. {}", i.saturating_add(1), text.trim());
            ui.horizontal(|ui| {
                layer_picker(
                    ui,
                    &label,
                    &format!("choice_layer_combo_{i}"),
                    &mut choice.feedback_layer,
                    slide,
                    committed,
                );
            });
        }
        return;
    }
    if stacked {
        ui.horizontal(|ui| {
            layer_picker(
                ui,
                "Correct layer",
                "correct_layer_combo",
                &mut q.correct_layer,
                slide,
                committed,
            );
        });
        ui.horizontal(|ui| {
            layer_picker(
                ui,
                "Incorrect layer",
                "incorrect_layer_combo",
                &mut q.incorrect_layer,
                slide,
                committed,
            );
        });
        return;
    }
    ui.horizontal(|ui| {
        layer_picker(
            ui,
            "Correct layer",
            "correct_layer_combo",
            &mut q.correct_layer,
            slide,
            committed,
        );
        ui.add_space(16.0);
        layer_picker(
            ui,
            "Incorrect layer",
            "incorrect_layer_combo",
            &mut q.incorrect_layer,
            slide,
            committed,
        );
    });
}

/// Offer the two default feedback layers while the question has neither.
pub(crate) fn add_feedback_button(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    structural: &mut Vec<(&'static str, Json)>,
) {
    if by_choice_feedback(&editor.ui.question)
        || editor.ui.question.correct_layer.is_some()
        || editor.ui.question.incorrect_layer.is_some()
    {
        return;
    }
    if crate::quiet_primary_button(ui, crate::tl!("Add feedback layers")).clicked() {
        structural.push((
            "question.add_feedback_layers",
            serde_json::json!({ "slide": slide.id }),
        ));
    }
}

/// Offer a Try Again layer while the question allows more than one attempt and has none yet.
pub(crate) fn add_try_again_button(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    slide: &Slide,
    structural: &mut Vec<(&'static str, Json)>,
) {
    if editor.ui.question.attempts == 1
        || editor.ui.question.try_again_layer.is_some()
        || editor.ui.question.to_question().is_survey()
    {
        return;
    }
    if crate::quiet_primary_button(ui, crate::tl!("Add Try Again layer")).clicked() {
        structural.push((
            "question.add_try_again_layer",
            serde_json::json!({ "slide": slide.id }),
        ));
    }
}

/// Minimum width a row's text field must get alongside trailing controls before
/// those controls wrap onto a second row indented under the text field.
const MIN_INLINE_TEXT_WIDTH: f32 = 180.0;
/// Minimum width of the whole form for the two-column layout (choices left, settings right).
const TWO_COLUMN_MIN_WIDTH: f32 = 760.0;
/// Width reserved for the settings column in the two-column layout.
const SETTINGS_COLUMN_WIDTH: f32 = 250.0;
/// Below this width a form is a side column: one setting per row, labels in one column.
const NARROW_WIDTH: f32 = 400.0;
/// Width of the label column of a narrow form.
const SETTING_LABEL_WIDTH: f32 = 104.0;

fn is_narrow(ui: &Ui) -> bool {
    ui.max_rect().width() < NARROW_WIDTH
}

/// The label of a setting on the current row: in a narrow form it fills the label column,
/// so the fields under each other line up. A cut label shows whole in a tooltip.
fn setting_label(ui: &mut Ui, label: &str) {
    if !is_narrow(ui) {
        ui.label(label);
        return;
    }
    let size = egui::vec2(SETTING_LABEL_WIDTH, coursecraft_render::CONTROL_COMPACT);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(SETTING_LABEL_WIDTH);
            ui.add(egui::Label::new(label).truncate());
        },
    );
}

/// Width of a setting's combo box: the rest of the row in a narrow form.
fn setting_width(ui: &Ui) -> f32 {
    if is_narrow(ui) {
        ui.available_width().max(100.0)
    } else {
        ui.available_width().clamp(100.0, 140.0)
    }
}
