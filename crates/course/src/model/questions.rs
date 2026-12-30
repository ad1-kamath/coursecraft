//! Question and quiz item types.

use serde::{Deserialize, Serialize};

use super::objects::{Animation, ObjectKind, Timing};
use super::triggers::Condition;
use super::types::{Rect, is_false, is_true, yes};

// ---------------------------------------------------------------- questions

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub kind: QuestionKind,
    pub prompt: String,
    pub choices: Vec<Choice>,
    #[serde(default = "default_points")]
    pub points: u32,
    /// Points a wrong answer takes off the quiz score, never below zero in all.
    /// Omitted when 0.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub penalty: u32,
    /// In a question bank: questions with the same group name are drawn together or
    /// not at all, in the bank's order. Omitted when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub draw_group: String,
    #[serde(default, skip_serializing_if = "is_all_or_nothing")]
    pub scoring: Scoring,
    /// Attempts allowed; 0 = unlimited.
    #[serde(default = "one")]
    pub attempts: u32,
    #[serde(default)]
    pub shuffle: bool,
    /// A practice (self-check) question: answered and given feedback as usual, but it
    /// adds nothing to the quiz score and does not hold up quiz completion. Omitted
    /// when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub practice: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correct_layer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incorrect_layer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub try_again_layer: Option<String>,
    /// Accepted answers for a fill-in question. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accepted: Vec<String>,
    /// Fill-in comparison is case-sensitive when true. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub case_sensitive: bool,
    /// Accepted answers for a numeric question. Omitted when empty.
    #[serde(
        default,
        alias = "number_answers",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub numeric_answers: Vec<NumericAnswer>,
    /// Sentence or short paragraph for a word bank question, with each blank
    /// written as the correct word in braces (for example `The cat {sat} on
    /// the mat.`). Omitted when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub word_bank_text: String,
    /// Extra words in a word bank question's bank, beyond the blanks' correct
    /// words. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub word_bank_distractors: Vec<String>,
    /// Word bank: a bank word may be used in more than one blank. Omitted when
    /// false (each bank word can be used only once).
    #[serde(default, skip_serializing_if = "is_false")]
    pub word_bank_reuse: bool,
    /// Sequence: the learner picks each item's place from a list beside it,
    /// instead of moving the items. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub drop_downs: bool,
    /// Multiple choice and multiple response: the answers are objects on the slide, picked
    /// where they stand, with no radio button or check mark. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pick_on_slide: bool,
    /// Numeric: the learner gives a whole number of things, from 0 to [`MAX_COUNT`], typed
    /// or stepped with buttons. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub how_many: bool,
    /// Seconds the learner has to answer, counted while the question is on screen. When
    /// they end, the answer is submitted as it stands and the question takes no more.
    /// Omitted without a limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_limit_s: Option<u32>,
    /// Left/right pairs for a matching question. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pairs: Vec<MatchPair>,
    /// Base-layer image the learner clicks. Omitted when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hotspot_image: Option<String>,
    /// Hotspot regions in slide coordinates. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<HotspotRegion>,
    /// How many hotspot markers the learner may place. Omitted when 1.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub markers: u32,
    /// Hotspot grading: when true the learner must also put a marker in every correct
    /// region; when false any set of markers that are all inside correct regions is
    /// correct. Omitted when true.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub require_all_regions: bool,
    /// Drag item → correct target. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drag_items: Vec<DragItem>,
    /// Object ids that accept drops, including distractors. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drop_targets: Vec<String>,
    /// Centre a dropped item on its target. Omitted when true.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub snap_to_center: bool,
    /// Send a wrongly dropped item home immediately. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub return_if_wrong: bool,
    /// Only one item may occupy a target. Omitted when true.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub one_per_target: bool,
    /// Drag items take their `drop_correct` / `drop_incorrect` state when the
    /// question is submitted rather than when dropped. Omitted when false.
    #[serde(default, skip_serializing_if = "is_false")]
    pub drop_states_on_submit: bool,
    /// Freeform questions grade by this condition. Omitted when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correct_when: Option<Condition>,
    /// Freeform only: feedback by choice. When the question is submitted, the
    /// first entry whose object is in its `selected` state shows its layer in
    /// place of the correct or incorrect layer. Omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub object_feedback: Vec<ObjectFeedback>,
    /// The part of the slide the prompt and the answer rows are laid out in. Omitted when
    /// unset: the prompt and rows then use the whole slide width, as before frames existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Rect>,
    /// Id of a base-layer object that shows the prompt in its own style. The player
    /// then does not draw the prompt, and the answer rows start at the top of `frame`.
    /// `prompt` still names the question for the LMS and assistive technology.
    /// Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_object: Option<String>,
    /// Fill-in only: id of a base-layer text entry object the learner types
    /// into. The player draws no fill-in row of its own; the typed text in
    /// that object is graded like any fill-in answer. Omitted when unset,
    /// so an ordinary fill-in question (its own row) reads as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_object: Option<String>,
    /// Where the drawn prompt sits, when the author moved it off its automatic place.
    /// Ignored when `prompt_object` shows the prompt. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_frame: Option<Rect>,
    /// Where the block of drawn answers sits, when the author moved it off its automatic
    /// place. Only for the kinds that draw one block: fill in, numeric, short answer, essay,
    /// sequence, matching and word bank. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows_frame: Option<Rect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_prompt_frame: Option<crate::Rect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers_frame: Option<crate::Rect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_style: Option<crate::TextStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer_style: Option<crate::TextStyle>,
    /// When the answer rows show on the base timeline. Omitted when they show from
    /// the start of the slide to its end.
    #[serde(default, skip_serializing_if = "Timing::is_whole")]
    pub timing: Timing,
    /// How the answer rows appear, played as one block over `frame`. Omitted when
    /// they just show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entrance: Option<Animation>,
}

fn default_points() -> u32 {
    10
}
fn one() -> u32 {
    1
}
fn is_one(n: &u32) -> bool {
    *n == 1
}
fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}
fn is_zero_i32(n: &i32) -> bool {
    *n == 0
}
fn is_all_or_nothing(s: &Scoring) -> bool {
    *s == Scoring::AllOrNothing
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionKind {
    MultipleChoice,
    MultipleResponse,
    /// Two choices, exactly one correct. The editor seeds ids `true` and `false`.
    TrueFalse,
    /// The learner types an answer matched against `accepted`.
    FillIn,
    /// The learner types a number matched against `numeric_answers`.
    Numeric,
    /// The learner fills the blanks in `word_bank_text` from a bank of words.
    WordBank,
    /// `choices` are listed in the correct order and shown shuffled.
    Sequence,
    /// Each `pairs` left is matched to that pair's right.
    Matching,
    /// The learner places markers on a base-layer image.
    Hotspot,
    /// The learner drags base-layer objects onto drop targets.
    DragDrop,
    /// A scale of labelled choices, pick one. Not graded.
    Likert,
    /// One line of free text. Not graded.
    ShortAnswer,
    /// Several lines of free text. Not graded.
    Essay,
    /// The author's own slide design, graded by `correct_when`.
    Freeform,
}

/// How a numeric question compares the learner's number with an accepted answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumericCondition {
    /// The number must equal `value`.
    #[serde(alias = "eq")]
    EqualTo,
    /// The number must lie between `value` and `upper`, both inclusive.
    #[serde(alias = "btwn")]
    Between,
    /// The number must be greater than `value`.
    #[serde(alias = "gt")]
    GreaterThan,
    /// The number must be greater than or equal to `value`.
    #[serde(alias = "ge")]
    GreaterThanOrEqual,
    /// The number must be less than `value`.
    #[serde(alias = "lt")]
    LessThan,
    /// The number must be less than or equal to `value`.
    #[serde(alias = "le")]
    LessThanOrEqual,
    /// The number must differ from `value`.
    #[serde(alias = "ne")]
    NotEqualTo,
}

/// One accepted answer of a numeric question: a condition on the learner's
/// number. `upper` is the second bound of a `between` answer and is absent
/// for every other condition.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NumericAnswer {
    pub condition: NumericCondition,
    /// The number compared with, or the lower bound of a `between` answer.
    #[serde(alias = "number")]
    pub value: f64,
    /// The upper bound of a `between` answer. Omitted when absent.
    #[serde(
        default,
        alias = "value2",
        alias = "max",
        alias = "high",
        alias = "b",
        skip_serializing_if = "Option::is_none"
    )]
    pub upper: Option<f64>,
    /// How far from `value` an `equal_to` answer may be and still count.
    /// Omitted when absent: the number must then equal `value`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<f64>,
}

impl NumericAnswer {
    /// The lowest and highest number an `equal_to` answer with a tolerance
    /// takes, rounded to twelve digits so `5 ± 0.1` ends at `5.1`; a bound with
    /// more digits than that stays as it is. `None` for every other answer and
    /// for a tolerance that is not a finite number above 0.
    #[must_use]
    pub fn tolerance_range(&self) -> Option<(f64, f64)> {
        let tolerance = self.tolerance.filter(|t| t.is_finite() && *t > 0.0)?;
        if self.condition != NumericCondition::EqualTo || !self.value.is_finite() {
            return None;
        }
        let low = settle(self.value - tolerance, tolerance);
        let high = settle(self.value + tolerance, tolerance);
        (low.is_finite() && high.is_finite()).then_some((low, high))
    }

    /// Whether the finite number `value` satisfies this accepted answer.
    /// A non-finite number or bound never matches.
    #[must_use]
    pub fn matches(&self, value: f64) -> bool {
        if !value.is_finite() || !self.value.is_finite() {
            return false;
        }
        match self.condition {
            NumericCondition::EqualTo => {
                value == self.value
                    || self.tolerance_range().is_some_and(|(low, high)| {
                        let value = settle(value, self.tolerance.unwrap_or_default());
                        value >= low && value <= high
                    })
            }
            NumericCondition::Between => self
                .upper
                .is_some_and(|upper| upper.is_finite() && value >= self.value && value <= upper),
            NumericCondition::GreaterThan => value > self.value,
            NumericCondition::GreaterThanOrEqual => value >= self.value,
            NumericCondition::LessThan => value < self.value,
            NumericCondition::LessThanOrEqual => value <= self.value,
            NumericCondition::NotEqualTo => value != self.value,
        }
    }

    /// The SCORM 2004 / xAPI numeric correct-response pattern for this
    /// answer (`10[:]20` for a range, `10[:]` for at least 10, `[:]10` for
    /// at most 10, `42[:]42` for an exact answer), or `None` when the
    /// standards have no pattern for it (`not_equal_to` is two open ranges).
    /// Bounds in a pattern are inclusive, so `greater_than` and
    /// `greater_than_or_equal` share one pattern, as do the two `less`
    /// conditions. A non-finite bound gives no pattern.
    #[must_use]
    pub fn pattern(&self) -> Option<String> {
        if !self.value.is_finite() {
            return None;
        }
        if let Some((low, high)) = self.tolerance_range() {
            return Some(format!(
                "{}[:]{}",
                format_numeric_value(low),
                format_numeric_value(high)
            ));
        }
        let value = format_numeric_value(self.value);
        match self.condition {
            // SCORM 2004 and xAPI write an exact value as a range whose
            // bounds coincide (`42[:]42`); a bare `42` is not a range.
            NumericCondition::EqualTo => Some(format!("{value}[:]{value}")),
            NumericCondition::Between => {
                let upper = self.upper.filter(|u| u.is_finite())?;
                Some(format!(
                    "{value}[:]{upper}",
                    upper = format_numeric_value(upper)
                ))
            }
            NumericCondition::GreaterThan | NumericCondition::GreaterThanOrEqual => {
                Some(format!("{value}[:]"))
            }
            NumericCondition::LessThan | NumericCondition::LessThanOrEqual => {
                Some(format!("[:]{value}"))
            }
            NumericCondition::NotEqualTo => None,
        }
    }

    /// How this answer reads in answer review (for example `42`, `10–20`,
    /// `> 5`, `5 ± 0.1`). Numbers use plain decimal notation with a point.
    #[must_use]
    pub fn shown(&self) -> String {
        self.shown_in(false)
    }

    /// [`Self::shown`] with a decimal comma when the course's language writes
    /// numbers with one ([`language_uses_decimal_comma`]).
    #[must_use]
    pub fn shown_in(&self, decimal_comma: bool) -> String {
        let number = |value: f64| {
            let text = format_numeric_value(value);
            if decimal_comma {
                text.replace('.', ",")
            } else {
                text
            }
        };
        let value = number(self.value);
        match self.condition {
            NumericCondition::EqualTo => match self.tolerance.filter(|t| *t > 0.0) {
                Some(tolerance) => format!("{value} \u{b1} {}", number(tolerance)),
                None => value,
            },
            NumericCondition::Between => match self.upper {
                Some(upper) => format!("{value}\u{2013}{}", number(upper)),
                None => value,
            },
            NumericCondition::GreaterThan => format!("> {value}"),
            NumericCondition::GreaterThanOrEqual => format!("\u{2265} {value}"),
            NumericCondition::LessThan => format!("< {value}"),
            NumericCondition::LessThanOrEqual => format!("\u{2264} {value}"),
            NumericCondition::NotEqualTo => format!("\u{2260} {value}"),
        }
    }
}

/// One piece of a word bank question's sentence: plain text, or a blank whose
/// correct word is the payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordBankSegment {
    Text(String),
    Blank(String),
}

/// Split a word bank sentence into text and blank segments. A blank is the
/// correct word in braces (`{sat}`); the word is trimmed, so `{ sat }` is the
/// blank for `sat`. Anything else in braces is rejected, never panics.
///
/// # Errors
/// A sentence describing an unclosed blank, a nested or empty blank, or a
/// stray closing brace.
pub fn word_bank_segments(text: &str) -> Result<Vec<WordBankSegment>, String> {
    let mut segments = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let (before, after_open) = rest.split_at(open);
        if before.contains('}') {
            return Err("a closing brace has no opening blank".to_owned());
        }
        if !before.is_empty() {
            segments.push(WordBankSegment::Text(before.to_owned()));
        }
        let inner = &after_open[1..];
        let Some(close) = inner.find('}') else {
            return Err("a blank is not closed".to_owned());
        };
        let (word, after) = inner.split_at(close);
        if word.contains('{') {
            return Err("a blank opens inside another blank".to_owned());
        }
        let word = word.trim();
        if word.is_empty() {
            return Err("a blank needs a word inside its braces".to_owned());
        }
        segments.push(WordBankSegment::Blank(word.to_owned()));
        rest = &after[1..];
    }
    if rest.contains('}') {
        return Err("a closing brace has no opening blank".to_owned());
    }
    if !rest.is_empty() {
        segments.push(WordBankSegment::Text(rest.to_owned()));
    }
    Ok(segments)
}

/// The correct word of each blank in a word bank sentence, in order. An
/// unparsable sentence gives no blanks.
#[must_use]
pub fn word_bank_blanks_of(text: &str) -> Vec<String> {
    match word_bank_segments(text) {
        Ok(segments) => segments
            .into_iter()
            .filter_map(|segment| match segment {
                WordBankSegment::Blank(word) => Some(word),
                WordBankSegment::Text(_) => None,
            })
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// A word bank sentence with a line in place of each blank, so it can be shown without
/// giving the answers away. An unparsable sentence loses only its braces' content.
#[must_use]
pub fn word_bank_text_with_gaps(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_blank = false;
    for c in text.chars() {
        match c {
            '{' if !in_blank => {
                in_blank = true;
                out.push_str("_____");
            }
            '}' => in_blank = false,
            _ if in_blank => {}
            _ => out.push(c),
        }
    }
    out
}

/// A finite number in plain decimal notation (`42`, `2.5`, `-3`), with no
/// exponent and no signed zero. A non-finite value renders as its Rust
/// display (`inf`, `NaN`); callers check finiteness before reporting it.
#[must_use]
pub fn format_numeric_value(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    format!("{value}")
}

/// `value` kept to twelve significant digits, so sums of decimals such as
/// `0.1 + 0.2` compare as they are written.
fn round_to_twelve_digits(value: f64) -> f64 {
    format!("{value:.11e}").parse().unwrap_or(value)
}

/// [`round_to_twelve_digits`] unless that moves `value` by more than a thousandth of
/// `tolerance`: a long number would then take answers outside the tolerance.
fn settle(value: f64, tolerance: f64) -> f64 {
    let rounded = round_to_twelve_digits(value);
    if (rounded - value).abs() <= tolerance * 1e-3 {
        rounded
    } else {
        value
    }
}

/// Whether courses in `language` (a BCP-47 tag such as `de-DE`, or `None`)
/// write numbers with a decimal comma.
#[must_use]
pub fn language_uses_decimal_comma(language: Option<&str>) -> bool {
    let Some(tag) = language else { return false };
    let primary = tag
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        primary.as_str(),
        "af" | "be"
            | "bg"
            | "bs"
            | "ca"
            | "cs"
            | "da"
            | "de"
            | "el"
            | "es"
            | "et"
            | "eu"
            | "fi"
            | "fr"
            | "gl"
            | "hr"
            | "hu"
            | "id"
            | "it"
            | "lt"
            | "lv"
            | "mk"
            | "nb"
            | "nl"
            | "nn"
            | "no"
            | "pl"
            | "pt"
            | "ro"
            | "ru"
            | "sk"
            | "sl"
            | "sq"
            | "sr"
            | "sv"
            | "tr"
            | "uk"
            | "vi"
    )
}

/// How a question awards points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scoring {
    /// All points or none, based on correctness.
    #[default]
    AllOrNothing,
    /// Points are summed per chosen answer.
    PerAnswer,
    /// Partial credit proportional to correct answers.
    Partial,
}

/// Which feedback layers a question plays after it is graded (the Question Tools
/// "Feedback" choice). Derived from the layer references; there is no stored field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedbackMode {
    /// A correct layer and an incorrect layer for the whole question.
    ByQuestion,
    /// One layer per choice (multiple choice and true/false).
    ByChoice,
    /// No feedback layer at all.
    None,
}

impl Question {
    /// The feedback mode the layer references describe: a layer on any choice is by
    /// choice, a correct, incorrect or try again layer is by question, otherwise none.
    #[must_use]
    pub fn feedback_mode(&self) -> FeedbackMode {
        if self.choices.iter().any(|c| c.feedback_layer.is_some())
            || !self.object_feedback.is_empty()
        {
            FeedbackMode::ByChoice
        } else if self.correct_layer.is_some()
            || self.incorrect_layer.is_some()
            || self.try_again_layer.is_some()
        {
            FeedbackMode::ByQuestion
        } else {
            FeedbackMode::None
        }
    }

    /// Whether the kind can give each choice its own feedback layer.
    #[must_use]
    pub fn takes_choice_feedback(&self) -> bool {
        matches!(
            self.kind,
            QuestionKind::MultipleChoice | QuestionKind::TrueFalse
        )
    }

    /// Point the layer references at `mode`. By choice gives each choice the correct
    /// layer (the right one) or the incorrect layer (the others), when there are any, and
    /// is ignored for kinds that cannot; by question takes the layers off the choices;
    /// none clears every reference. No layer is deleted.
    pub fn set_feedback_mode(&mut self, mode: FeedbackMode) {
        match mode {
            FeedbackMode::ByChoice => {
                if !self.takes_choice_feedback() {
                    return;
                }
                let (right, wrong) = (self.correct_layer.clone(), self.incorrect_layer.clone());
                for c in &mut self.choices {
                    c.feedback_layer = if c.correct {
                        right.clone()
                    } else {
                        wrong.clone()
                    };
                }
            }
            FeedbackMode::ByQuestion => {
                for c in &mut self.choices {
                    c.feedback_layer = None;
                }
                self.object_feedback.clear();
            }
            FeedbackMode::None => {
                for c in &mut self.choices {
                    c.feedback_layer = None;
                }
                self.object_feedback.clear();
                self.correct_layer = None;
                self.incorrect_layer = None;
                self.try_again_layer = None;
            }
        }
    }

    /// The correct word of each word bank blank, in sentence order. Empty for
    /// other kinds and for an unparsable sentence.
    #[must_use]
    pub fn word_bank_blanks(&self) -> Vec<String> {
        if self.kind != QuestionKind::WordBank {
            return Vec::new();
        }
        word_bank_blanks_of(&self.word_bank_text)
    }

    /// The word bank question's bank: each blank's correct word in blank
    /// order, then the distractors, each trimmed. Empty for other kinds.
    #[must_use]
    pub fn word_bank_words(&self) -> Vec<String> {
        if self.kind != QuestionKind::WordBank {
            return Vec::new();
        }
        let mut words = self.word_bank_blanks();
        words.extend(
            self.word_bank_distractors
                .iter()
                .map(|word| word.trim().to_owned()),
        );
        words
    }

    /// Whether this question is a survey question (not graded, no points).
    #[must_use]
    pub fn is_survey(&self) -> bool {
        matches!(
            self.kind,
            QuestionKind::Likert | QuestionKind::ShortAnswer | QuestionKind::Essay
        )
    }

    /// Whether `shuffle` does anything for this kind.
    #[must_use]
    pub fn takes_shuffle(&self) -> bool {
        matches!(
            self.kind,
            QuestionKind::MultipleChoice | QuestionKind::MultipleResponse | QuestionKind::TrueFalse
        )
    }

    /// Whether this question has a whole-question points value to set: survey,
    /// practice and per-answer questions have none.
    #[must_use]
    pub fn shows_points(&self) -> bool {
        !self.is_survey() && !self.practice && self.scoring != Scoring::PerAnswer
    }

    /// Whether this question has points off when wrong to set: survey and practice
    /// questions have none.
    #[must_use]
    pub fn shows_penalty(&self) -> bool {
        !self.is_survey() && !self.practice
    }

    /// Whether this question has attempts to set: survey questions have none.
    #[must_use]
    pub fn shows_attempts(&self) -> bool {
        !self.is_survey()
    }

    /// Whether this question has a shuffle setting to set.
    #[must_use]
    pub fn shows_shuffle(&self) -> bool {
        self.takes_shuffle()
    }

    /// Whether this question has a time limit to set. Every kind does.
    #[must_use]
    pub fn shows_time_limit(&self) -> bool {
        true
    }

    /// Whether the learner answers with a count of things.
    #[must_use]
    pub fn asks_how_many(&self) -> bool {
        self.kind == QuestionKind::Numeric && self.how_many
    }

    /// Whether an answer of this question can be drawn by an object of `kind`: text and
    /// buttons, and when the answers are picked on the slide also pictures and shapes.
    #[must_use]
    pub fn takes_answer_object(&self, kind: &ObjectKind) -> bool {
        matches!(kind, ObjectKind::Text { .. } | ObjectKind::Button { .. })
            || (self.pick_on_slide && kind.can_be_picked())
    }

    /// The kinds [`Question::takes_answer_object`] allows, for messages.
    #[must_use]
    pub fn answer_object_kinds(&self) -> &'static str {
        if self.pick_on_slide {
            "text, button, picture, icon, shape or animation"
        } else {
            "text or button"
        }
    }

    /// The answer drawn by the object `id`.
    #[must_use]
    pub fn choice_of_object(&self, id: &str) -> Option<&Choice> {
        self.choices
            .iter()
            .find(|choice| choice.object.as_deref() == Some(id))
    }

    /// Whether the learner answers a sequence by picking each item's place from a list.
    #[must_use]
    pub fn ranks_with_lists(&self) -> bool {
        self.kind == QuestionKind::Sequence && self.drop_downs
    }

    /// The rows answered from a list, each with the entry that is right for it: the pairs
    /// of a matching question; for a sequence with drop-downs its items, whose entries are
    /// the places from 1. Empty for every other question.
    #[must_use]
    pub fn list_rows(&self) -> std::borrow::Cow<'_, [MatchPair]> {
        if self.kind == QuestionKind::Matching {
            return std::borrow::Cow::Borrowed(&self.pairs);
        }
        if !self.ranks_with_lists() {
            return std::borrow::Cow::Borrowed(&[]);
        }
        let rows = self.choices.iter().enumerate().map(|(index, choice)| {
            let place = index.saturating_add(1);
            MatchPair {
                id: choice.id.clone(),
                left: choice.text.clone(),
                right: place.to_string(),
            }
        });
        std::borrow::Cow::Owned(rows.collect())
    }

    /// Whether the question counts toward the quiz score: graded and not practice.
    #[must_use]
    pub fn counts_toward_score(&self) -> bool {
        !self.practice && self.max_points() > 0
    }

    /// The scoring modes that make sense for `kind`, "all or nothing" first. Survey and
    /// ungraded kinds have none.
    #[must_use]
    pub fn scoring_options(kind: QuestionKind) -> &'static [Scoring] {
        match kind {
            QuestionKind::MultipleChoice | QuestionKind::TrueFalse => {
                &[Scoring::AllOrNothing, Scoring::PerAnswer]
            }
            QuestionKind::MultipleResponse => {
                &[Scoring::AllOrNothing, Scoring::PerAnswer, Scoring::Partial]
            }
            QuestionKind::Sequence
            | QuestionKind::Matching
            | QuestionKind::WordBank
            | QuestionKind::Hotspot
            | QuestionKind::DragDrop => &[Scoring::AllOrNothing, Scoring::Partial],
            QuestionKind::FillIn
            | QuestionKind::Numeric
            | QuestionKind::Likert
            | QuestionKind::ShortAnswer
            | QuestionKind::Essay
            | QuestionKind::Freeform => &[],
        }
    }

    /// Switch how the question is scored. Moving to `PerAnswer` while every choice is
    /// worth 0 points gives the correct choices the question's `points` (shared among
    /// them for multiple response, the first taking the remainder), so the question is
    /// not silently worth nothing; choices an author already priced are left alone. A mode
    /// the kind does not offer is ignored.
    pub fn set_scoring(&mut self, scoring: Scoring) {
        if scoring != Scoring::AllOrNothing && !Self::scoring_options(self.kind).contains(&scoring)
        {
            return;
        }
        self.scoring = scoring;
        if scoring != Scoring::PerAnswer || self.choices.iter().any(|c| c.points != 0) {
            return;
        }
        let total = i64::from(self.points).min(1000);
        let correct = self.choices.iter().filter(|c| c.correct).count();
        let Ok(count) = i64::try_from(correct) else {
            return;
        };
        if count == 0 {
            return;
        }
        let (share, remainder) = if self.kind == QuestionKind::MultipleResponse {
            (total / count, total % count)
        } else {
            (total, 0)
        };
        let mut first = true;
        for choice in self.choices.iter_mut().filter(|c| c.correct) {
            let value = share + if first { remainder } else { 0 };
            choice.points = i32::try_from(value).unwrap_or(0);
            first = false;
            if self.kind != QuestionKind::MultipleResponse {
                break;
            }
        }
    }

    /// The most points this question can award.
    #[must_use]
    pub fn max_points(&self) -> u32 {
        if self.is_survey() {
            return 0;
        }
        match (self.scoring, self.kind) {
            (Scoring::PerAnswer, QuestionKind::MultipleResponse) => {
                let mut total: u32 = 0;
                for choice in &self.choices {
                    if choice.points > 0 {
                        total = total.saturating_add(choice.points as u32);
                    }
                }
                total
            }
            (Scoring::PerAnswer, _) => self
                .choices
                .iter()
                .map(|c| c.points)
                .max()
                .map_or(0, |p| if p < 0 { 0 } else { p as u32 }),
            _ => self.points,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub correct: bool,
    #[serde(default, skip_serializing_if = "is_zero_i32")]
    pub points: i32,
    /// Where this answer sits on the slide, when the author moved it off its automatic
    /// row. Multiple choice, multiple response, true/false and likert only. Omitted when
    /// unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<Rect>,
    /// Id of a base-layer text or button object (any drawn object with
    /// [`Question::pick_on_slide`]) that draws this answer's text in its own style. The player draws only the radio or check mark, at the left inside the
    /// object's frame, and a click on the object picks the answer. Same kinds as
    /// `frame`; wins over `frame`. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<String>,
    /// Layer shown when this choice is submitted, in place of the question's
    /// correct or incorrect layer (feedback by choice). Multiple choice and
    /// true/false only. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback_layer: Option<String>,
    /// Picture drawn with this answer in the generated answer row (M41). Multiple
    /// choice, multiple response, true/false and likert only. Not drawn when the answer
    /// is drawn by an `object`. Omitted when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<ChoicePicture>,
}

impl ObjectKind {
    /// Whether an object of this kind can be an answer picked on the slide.
    #[must_use]
    pub fn can_be_picked(&self) -> bool {
        matches!(
            self,
            Self::Text { .. }
                | Self::Button { .. }
                | Self::Shape { .. }
                | Self::Image { .. }
                | Self::Path { .. }
                | Self::Icon { .. }
                | Self::Lottie { .. }
        )
    }
}

/// The largest count a "how many" question takes.
pub const MAX_COUNT: u32 = 999_999;

/// Longest `alt` text of a [`ChoicePicture`], in bytes.
pub const CHOICE_PICTURE_MAX_ALT: usize = 500;

/// A picture shown beside an answer's text. `src` is a safe relative media path to an
/// image; `alt` is read by screen readers together with the answer's text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChoicePicture {
    pub src: String,
    #[serde(default)]
    pub alt: String,
}

/// One row of a matching question. `id` identifies both the left item and its correct right.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchPair {
    pub id: String,
    pub left: String,
    pub right: String,
}

/// Outline of a hotspot region, in slide coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotspotShape {
    Rect,
    Ellipse,
}

/// One clickable region of a hotspot question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HotspotRegion {
    pub id: String,
    pub shape: HotspotShape,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub correct: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

impl HotspotRegion {
    /// Returns whether `(px, py)` lies inside this region in slide coordinates.
    #[must_use]
    pub fn contains_point(&self, px: f32, py: f32) -> bool {
        if !px.is_finite()
            || !py.is_finite()
            || !self.x.is_finite()
            || !self.y.is_finite()
            || !self.w.is_finite()
            || !self.h.is_finite()
            || self.w <= 0.0
            || self.h <= 0.0
        {
            return false;
        }
        match self.shape {
            HotspotShape::Rect => {
                px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
            }
            HotspotShape::Ellipse => {
                let rx = self.w * 0.5;
                let ry = self.h * 0.5;
                if rx <= 0.0 || ry <= 0.0 {
                    return false;
                }
                let dx = (px - (self.x + rx)) / rx;
                let dy = (py - (self.y + ry)) / ry;
                dx * dx + dy * dy <= 1.0
            }
        }
    }

    /// Returns the centre `(x, y)` of this region's bounding box.
    #[must_use]
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
}

/// A freeform question's feedback for one picked object: `layer` shows when the
/// question is submitted with `object` in its `selected` state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectFeedback {
    pub object: String,
    pub layer: String,
}

/// A drag item and the drop target that grades as correct. An item without a
/// target is a distractor: it is right while it sits on no drop target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DragItem {
    pub item: String,
    /// The drop target this item belongs on; `None` marks a distractor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

impl DragItem {
    /// Whether the item is right where it is: on its own target, or on no
    /// target for a distractor.
    #[must_use]
    pub fn is_right_on(&self, target: Option<&str>) -> bool {
        self.target.as_deref() == target
    }
}
