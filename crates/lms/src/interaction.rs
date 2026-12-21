//! Standard-neutral question interaction records.
//!
//! A [`InteractionRecord`] is what one graded question answer looks like to an
//! LMS, without any SCORM or xAPI vocabulary. The SCORM bridge formats it per
//! standard; later standards reuse the same record.

use std::collections::{HashMap, HashSet};

use coursecraft_course::{Course, Question, QuestionKind};
use coursecraft_logic::{LearnerResponse, PlayerState};

/// Most characters of a choice's text kept in its reported identifier.
const MAX_LABEL_CHARS: usize = 64;

/// The interaction type vocabulary shared by the supported standards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionKind {
    TrueFalse,
    Choice,
    FillIn,
    Numeric,
    Matching,
    Sequencing,
    Likert,
    Other,
}

impl InteractionKind {
    /// The SCORM interaction type token (`true-false`, `choice`, …).
    #[must_use]
    pub fn as_cmi_type(self) -> &'static str {
        match self {
            Self::TrueFalse => "true-false",
            Self::Choice => "choice",
            Self::FillIn => "fill-in",
            Self::Numeric => "numeric",
            Self::Matching => "matching",
            Self::Sequencing => "sequencing",
            Self::Likert => "likert",
            Self::Other => "other",
        }
    }
}

/// A learner's answer or one fully correct answer, independent of dialect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Response {
    Bool(bool),
    Ids(Vec<String>),
    Text(String),
    /// One item of plain text per blank, in blank order (a word bank
    /// question). Unlike [`Response::Ids`] the items are the words
    /// themselves: duplicates stay, and spaces and non-ASCII text survive.
    Words(Vec<String>),
    Pairs(Vec<(String, String)>),
}

/// One graded question answer, ready for an LMS-specific formatter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractionRecord {
    /// Sanitized slide id plus `_a` and the attempt number.
    pub id: String,
    /// The sanitized slide id, stable across attempts.
    pub question_id: String,
    /// How many graded attempts this answer is, starting at 1.
    pub attempt: u32,
    pub kind: InteractionKind,
    /// The question prompt.
    pub description: String,
    pub learner: Response,
    /// Each entry is one fully correct answer.
    pub correct: Vec<Response>,
    pub case_sensitive: bool,
    pub is_correct: bool,
    /// The question's point value.
    pub weighting: u32,
    /// The points the learner earned.
    pub awarded: u32,
    /// Whether this is an ungraded survey answer (Likert, short answer or essay).
    pub survey: bool,
    /// The objective the answer counts towards: the course title as an
    /// identifier, empty when the title has no usable characters.
    pub objective: String,
}

/// Build the interaction record for a graded answer, or `None` when there is
/// no such question or no submitted response in `state`.
#[must_use]
pub fn interaction_record(
    course: &Course,
    slide: &str,
    state: &PlayerState,
) -> Option<InteractionRecord> {
    let slide = course.play_slide(slide)?;
    let question = slide.question.as_ref()?;
    let learner = state.last_response.as_ref()?;
    let answer = state.answers.get(&slide.id)?;

    let mut id_map = QuestionIds::from_question(question);
    let correct = correct_responses(question, &mut id_map);
    let learner = response_of(question, learner, &mut id_map);
    // A numeric learner response is reported as a plain decimal in every
    // standard (`42.5`, never `42,5` or `+42`); text that is not a number
    // stays as typed.
    let learner = if question.kind == QuestionKind::Numeric {
        match learner {
            Response::Text(text) => {
                let decimal_comma =
                    coursecraft_course::language_uses_decimal_comma(course.language.as_deref());
                match coursecraft_logic::parse_numeric_entry(&text, decimal_comma) {
                    Some(value) => Response::Text(coursecraft_course::format_numeric_value(value)),
                    None => Response::Text(text),
                }
            }
            other => other,
        }
    } else {
        learner
    };

    Some(InteractionRecord {
        id: format!("{}_a{}", sanitize_identifier(&slide.id), answer.attempts),
        question_id: sanitize_identifier(&slide.id),
        attempt: answer.attempts,
        kind: kind_of(question.kind),
        description: question.prompt.clone(),
        learner: readable(question, learner, &id_map),
        correct: correct
            .into_iter()
            .map(|r| readable(question, r, &id_map))
            .collect(),
        // Only a fill-in question's own case rule is reported: case never
        // matters for a number, and a word bank's words are picked verbatim
        // from the bank, so its patterns carry no `{case_matters=true}`
        // prefix (a case rule left over from a kind the question was
        // converted from must not leak into the record).
        case_sensitive: question.case_sensitive && question.kind == QuestionKind::FillIn,
        is_correct: answer.correct,
        weighting: question.max_points(),
        awarded: answer.points,
        survey: question.is_survey(),
        objective: label_of(&course.title),
    })
}

/// SCORM 2004 `short_identifier_type` smallest permitted maximum (UTF-16 code units).
const SHORT_ID_LIMIT: usize = 250;

/// Upper bound on linear collision probes in [`unique_sanitized_id`].
const MAX_ID_PROBES: u32 = 10_000;

/// Keep only `[A-Za-z0-9_:-]`, replacing anything else with `_`.
#[must_use]
pub fn sanitize_identifier(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Truncate `value` so its UTF-16 code-unit length is at most `max`, without
/// splitting a Unicode scalar value.
#[must_use]
pub(crate) fn truncate_utf16(value: &str, max: usize) -> String {
    let mut units = 0usize;
    let mut end = 0usize;
    for (idx, ch) in value.char_indices() {
        let ch_units = ch.len_utf16();
        if units.saturating_add(ch_units) > max {
            break;
        }
        units = units.saturating_add(ch_units);
        end = idx + ch.len_utf8();
    }
    value.get(..end).unwrap_or(value).to_owned()
}

fn fnv1a_32(value: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in value.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

fn append_within_limit(prefix: &str, suffix: &str, max_len: usize) -> String {
    let prefix_max = max_len.saturating_sub(suffix.len());
    let mut out = truncate_utf16(prefix, prefix_max);
    out.push_str(suffix);
    truncate_utf16(&out, max_len)
}

/// Keep only `[A-Za-z0-9_]`, replacing anything else with `_`: the token
/// alphabet of response ids and pairs. SCORM allows `-` and `:` in a
/// `short_identifier_type`, but Moodle's SCORM 2004 runtime accepts only
/// `[A-Za-z0-9_.]` there and silently drops the whole response otherwise
/// (found by `cargo xtask lms-conformance`). `.` stays out: it is the SCORM 1.2
/// pair separator.
#[must_use]
pub fn sanitize_response_token(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Sanitize `raw` and ensure uniqueness against `seen` within `max_len` UTF-16
/// code units, appending a deterministic FNV-1a hex suffix on collision.
pub(crate) fn unique_sanitized_id(raw: &str, seen: &mut HashSet<String>, max_len: usize) -> String {
    unique_id_with(raw, seen, max_len, sanitize_identifier)
}

/// [`unique_sanitized_id`] for response tokens ([`sanitize_response_token`]).
pub(crate) fn unique_response_token(
    raw: &str,
    seen: &mut HashSet<String>,
    max_len: usize,
) -> String {
    unique_id_with(raw, seen, max_len, sanitize_response_token)
}

fn unique_id_with(
    raw: &str,
    seen: &mut HashSet<String>,
    max_len: usize,
    sanitize: fn(&str) -> String,
) -> String {
    if max_len == 0 {
        return String::new();
    }
    let sanitized = sanitize(raw);
    let base = truncate_utf16(&sanitized, max_len);
    if !seen.contains(&base) {
        seen.insert(base.clone());
        return base;
    }

    let hash = fnv1a_32(raw);
    let suffix = format!("_{hash:08x}");
    let candidate = append_within_limit(&sanitized, &suffix, max_len);
    if !seen.contains(&candidate) {
        seen.insert(candidate.clone());
        return candidate;
    }

    for n in 1u32..=MAX_ID_PROBES {
        let probe_suffix = format!("_{hash:08x}_{n}");
        let probe = if probe_suffix.len() <= max_len {
            append_within_limit(&sanitized, &probe_suffix, max_len)
        } else {
            let counter = format!("_{n:x}");
            if counter.len() <= max_len {
                append_within_limit(&sanitized, &counter, max_len)
            } else {
                let start = counter.len().saturating_sub(max_len);
                counter.get(start..).unwrap_or("").to_owned()
            }
        };
        if !seen.contains(&probe) {
            seen.insert(probe.clone());
            return probe;
        }
    }

    candidate
}

pub(crate) fn deduplicate_id_list(ids: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut emitted = HashSet::new();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if !emitted.insert(id.as_str()) {
            continue;
        }
        out.push(unique_sanitized_id(id, &mut seen, SHORT_ID_LIMIT));
    }
    out
}

pub(crate) fn deduplicate_pair_list(pairs: &[(String, String)]) -> Vec<(String, String)> {
    let mut seen = HashSet::new();
    let mut local_map: HashMap<&str, String> = HashMap::new();
    let mut out = Vec::with_capacity(pairs.len());
    for (left, right) in pairs {
        let mapped_left = if let Some(mapped) = local_map.get(left.as_str()) {
            mapped.clone()
        } else {
            let unique = unique_sanitized_id(left, &mut seen, SHORT_ID_LIMIT);
            local_map.insert(left.as_str(), unique.clone());
            unique
        };
        let mapped_right = if let Some(mapped) = local_map.get(right.as_str()) {
            mapped.clone()
        } else {
            let unique = unique_sanitized_id(right, &mut seen, SHORT_ID_LIMIT);
            local_map.insert(right.as_str(), unique.clone());
            unique
        };
        out.push((mapped_left, mapped_right));
    }
    out
}

/// Format a response with the SCORM 2004 xAPI interaction vocabulary:
/// `true`/`false`, `[,]` and `[.]` separators, and a `{case_matters=true}`
/// prefix on a case-sensitive correct text pattern.
///
/// This is the same vocabulary xAPI `answered` statements use; the SCORM
/// bridge's own formatter is kept byte-for-byte unchanged.
#[must_use]
pub(crate) fn format_response_2004(
    response: &Response,
    correct: bool,
    case_sensitive: bool,
) -> String {
    match response {
        Response::Bool(value) => {
            if *value {
                "true".to_owned()
            } else {
                "false".to_owned()
            }
        }
        Response::Ids(ids) => deduplicate_id_list(ids).join("[,]"),
        // One item per blank, duplicates and text intact, each item cut to
        // the fill-in item limit like a single text answer.
        Response::Words(words) => words
            .iter()
            .map(|word| {
                let text: String = word.chars().filter(|c| !c.is_control()).collect();
                let text = text.replace("[,]", ",").replace("[.]", ".");
                truncate_utf16(&text, 250)
            })
            .collect::<Vec<_>>()
            .join("[,]"),
        Response::Pairs(pairs) => deduplicate_pair_list(pairs)
            .into_iter()
            .map(|(left, right)| format!("{left}[.]{right}"))
            .collect::<Vec<_>>()
            .join("[,]"),
        Response::Text(text) => {
            let text: String = text.chars().filter(|c| !c.is_control()).collect();
            let mut value = text.replace("[,]", ",").replace("[.]", ".");
            if correct && case_sensitive {
                value = format!("{{case_matters=true}}{value}");
            }
            truncate_utf16(&value, 250)
        }
    }
}

/// Most items one SCORM 2004 / xAPI fill-in pattern or learner response may
/// carry joined by `[,]`: the standards' smallest permitted maximum (SPM)
/// for a fill-in array. A word bank with more blanks than this reports only
/// its first blanks there; SCORM 1.2 has no item limit (its 255-character
/// value limit truncates instead).
pub(crate) const FILL_IN_MAX_ITEMS: usize = 10;

/// `response` with an id or word list cut to [`FILL_IN_MAX_ITEMS`] items,
/// for a standards dialect whose fill-in array is capped there. Other
/// response shapes pass through unchanged.
pub(crate) fn cap_fill_in_items(response: &Response) -> Response {
    match response {
        Response::Ids(ids) => Response::Ids(
            ids.iter()
                .take(FILL_IN_MAX_ITEMS)
                .cloned()
                .collect::<Vec<_>>(),
        ),
        Response::Words(words) => Response::Words(
            words
                .iter()
                .take(FILL_IN_MAX_ITEMS)
                .cloned()
                .collect::<Vec<_>>(),
        ),
        other => other.clone(),
    }
}

fn kind_of(kind: QuestionKind) -> InteractionKind {
    match kind {
        QuestionKind::TrueFalse => InteractionKind::TrueFalse,
        QuestionKind::MultipleChoice | QuestionKind::MultipleResponse | QuestionKind::Hotspot => {
            InteractionKind::Choice
        }
        QuestionKind::Likert => InteractionKind::Likert,
        QuestionKind::FillIn | QuestionKind::ShortAnswer | QuestionKind::Essay => {
            InteractionKind::FillIn
        }
        QuestionKind::WordBank => InteractionKind::FillIn,
        QuestionKind::Numeric => InteractionKind::Numeric,
        QuestionKind::Sequence => InteractionKind::Sequencing,
        QuestionKind::Matching | QuestionKind::DragDrop => InteractionKind::Matching,
        QuestionKind::Freeform => InteractionKind::Other,
    }
}

/// The boolean a true/false choice stands for: the choice with id `true` is
/// true when there is one, otherwise the first choice is.
fn true_false_value(question: &Question, id: &str) -> bool {
    if question.choices.iter().any(|c| c.id == "true") {
        id == "true"
    } else {
        question.choices.first().is_some_and(|c| c.id == id)
    }
}

struct QuestionIds {
    map: HashMap<String, String>,
    seen: HashSet<String>,
}

impl QuestionIds {
    fn from_question(question: &Question) -> Self {
        let mut ids = Self {
            map: HashMap::new(),
            seen: HashSet::new(),
        };
        for c in &question.choices {
            ids.register(&c.id);
        }
        for r in &question.regions {
            ids.register(&r.id);
        }
        for p in &question.pairs {
            ids.register(&p.id);
        }
        for d in &question.drag_items {
            ids.register(&d.item);
            if let Some(target) = &d.target {
                ids.register(target);
            }
        }
        ids
    }

    fn register(&mut self, raw: &str) -> String {
        if let Some(mapped) = self.map.get(raw) {
            return mapped.clone();
        }
        let unique = unique_response_token(raw, &mut self.seen, SHORT_ID_LIMIT);
        self.map.insert(raw.to_owned(), unique.clone());
        unique
    }

    /// Re-key a map from raw ids to the sanitized ids a response carries.
    fn rekey(&self, by_raw: HashMap<String, String>) -> HashMap<String, String> {
        by_raw
            .into_iter()
            .map(|(raw, v)| (self.map.get(&raw).cloned().unwrap_or(raw), v))
            .collect()
    }
}

fn response_of(
    question: &Question,
    response: &LearnerResponse,
    id_map: &mut QuestionIds,
) -> Response {
    match response {
        LearnerResponse::Choices(ids) if question.kind == QuestionKind::TrueFalse => {
            Response::Bool(ids.first().is_some_and(|id| true_false_value(question, id)))
        }
        LearnerResponse::Choices(ids)
        | LearnerResponse::Sequence(ids)
        | LearnerResponse::Regions(ids) => {
            Response::Ids(ids.iter().map(|id| id_map.register(id)).collect())
        }
        // A word bank learner response already carries the words
        // themselves, in blank order: keep them verbatim (duplicates and
        // multi-word or non-ASCII phrases included), never as ids.
        LearnerResponse::Words(words) => Response::Words(words.clone()),
        LearnerResponse::Text(text) => Response::Text(text.clone()),
        LearnerResponse::Pairs(pairs) => Response::Pairs(
            pairs
                .iter()
                .map(|(left, right)| (id_map.register(left), id_map.register(right)))
                .collect(),
        ),
    }
}

fn correct_responses(question: &Question, id_map: &mut QuestionIds) -> Vec<Response> {
    match question.kind {
        QuestionKind::TrueFalse => {
            let value = question
                .choices
                .iter()
                .find(|c| c.correct)
                .is_some_and(|c| true_false_value(question, &c.id));
            vec![Response::Bool(value)]
        }
        QuestionKind::MultipleChoice => question
            .choices
            .iter()
            .filter(|c| c.correct)
            .map(|c| Response::Ids(vec![id_map.register(&c.id)]))
            .collect(),
        QuestionKind::MultipleResponse => vec![Response::Ids(
            question
                .choices
                .iter()
                .filter(|c| c.correct)
                .map(|c| id_map.register(&c.id))
                .collect(),
        )],
        QuestionKind::FillIn => question
            .accepted
            .iter()
            .map(|answer| Response::Text(answer.trim().to_owned()))
            .collect(),
        QuestionKind::Numeric => question
            .numeric_answers
            .iter()
            .filter_map(|answer| answer.pattern().map(Response::Text))
            .collect(),
        // One fill-in pattern: the correct words in blank order, joined by
        // the standard's separator (`[,]` in SCORM 2004 and xAPI).
        QuestionKind::WordBank => vec![Response::Words(question.word_bank_blanks())],
        QuestionKind::Sequence => vec![Response::Ids(
            question
                .choices
                .iter()
                .map(|c| id_map.register(&c.id))
                .collect(),
        )],
        QuestionKind::Matching => vec![Response::Pairs(
            question
                .pairs
                .iter()
                .map(|p| {
                    let id = id_map.register(&p.id);
                    (id.clone(), id)
                })
                .collect(),
        )],
        QuestionKind::Hotspot => {
            let correct: Vec<String> = question
                .regions
                .iter()
                .filter(|r| r.correct)
                .map(|r| id_map.register(&r.id))
                .collect();
            if question.markers == 1 {
                correct
                    .into_iter()
                    .map(|id| Response::Ids(vec![id]))
                    .collect()
            } else {
                vec![Response::Ids(correct)]
            }
        }
        QuestionKind::DragDrop => vec![Response::Pairs(
            question
                .drag_items
                .iter()
                .filter_map(|d| {
                    let target = d.target.as_deref()?;
                    Some((id_map.register(&d.item), id_map.register(target)))
                })
                .collect(),
        )],
        QuestionKind::Likert | QuestionKind::ShortAnswer | QuestionKind::Essay => vec![],
        QuestionKind::Freeform => vec![Response::Text("correct".to_owned())],
    }
}

/// Replace choice and pair ids with identifiers made from their text, so a
/// report reads the answer itself (`Saldo_positivo_ma...`) instead of `c1`.
/// Ids whose text gives no identifier, or the same one as another choice,
/// stay as they are. Hotspot regions and drag items keep their ids.
fn readable(question: &Question, response: Response, id_map: &QuestionIds) -> Response {
    let labelled = labelled(question, response.clone(), id_map);
    // SCORM 1.2 caps every interaction value at 255 characters; a response
    // whose labels would not fit keeps its ids rather than lose its end.
    if response_len(&labelled) > MAX_READABLE_CHARS {
        response
    } else {
        labelled
    }
}

/// Longest readable response kept; longer ones fall back to ids.
const MAX_READABLE_CHARS: usize = 250;

/// Characters a response takes with the longest (SCORM 2004) separators.
fn response_len(response: &Response) -> usize {
    match response {
        Response::Ids(ids) | Response::Words(ids) => ids
            .iter()
            .map(|id| id.chars().count().saturating_add(3))
            .sum(),
        Response::Pairs(pairs) => pairs
            .iter()
            .map(|(l, r)| {
                l.chars()
                    .count()
                    .saturating_add(r.chars().count())
                    .saturating_add(6)
            })
            .sum(),
        Response::Bool(_) | Response::Text(_) => 0,
    }
}

fn labelled(question: &Question, response: Response, id_map: &QuestionIds) -> Response {
    match question.kind {
        QuestionKind::MultipleChoice
        | QuestionKind::MultipleResponse
        | QuestionKind::Sequence
        | QuestionKind::Likert => {
            let labels = id_map.rekey(unique_labels(
                question.choices.iter().map(|c| (&c.id, &c.text)),
            ));
            match response {
                Response::Ids(ids) => Response::Ids(
                    ids.into_iter()
                        .map(|id| labels.get(&id).cloned().unwrap_or(id))
                        .collect(),
                ),
                other => other,
            }
        }
        QuestionKind::Matching => {
            let left = id_map.rekey(unique_labels(
                question.pairs.iter().map(|p| (&p.id, &p.left)),
            ));
            let right = id_map.rekey(unique_labels(
                question.pairs.iter().map(|p| (&p.id, &p.right)),
            ));
            match response {
                Response::Pairs(pairs) => Response::Pairs(
                    pairs
                        .into_iter()
                        .map(|(l, r)| {
                            (
                                left.get(&l).cloned().unwrap_or(l),
                                right.get(&r).cloned().unwrap_or(r),
                            )
                        })
                        .collect(),
                ),
                other => other,
            }
        }
        _ => response,
    }
}

/// Id → identifier from its text, for the ids whose identifier is non-empty
/// and shared with no other id.
fn unique_labels<'a>(
    items: impl Iterator<Item = (&'a String, &'a String)>,
) -> HashMap<String, String> {
    let items: Vec<(String, String)> = items
        .take(1_000)
        .map(|(id, text)| (id.clone(), label_of(text)))
        .collect();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut shared: HashSet<&str> = HashSet::new();
    for (_, label) in &items {
        if !seen.insert(label.as_str()) {
            shared.insert(label.as_str());
        }
    }
    items
        .iter()
        .filter(|(_, label)| !label.is_empty() && !shared.contains(label.as_str()))
        .map(|(id, label)| (id.clone(), label.clone()))
        .collect()
}

/// An interaction identifier made from text: accented Latin letters lose their
/// accent, anything outside `[A-Za-z0-9]` becomes `_`, runs of `_` collapse,
/// and at most [`MAX_LABEL_CHARS`] characters are kept.
#[must_use]
pub fn label_of(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let mapped = match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' => 'a',
            'À' | 'Á' | 'Â' | 'Ä' | 'Ã' => 'A',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'È' | 'É' | 'Ê' | 'Ë' => 'E',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'Ì' | 'Í' | 'Î' | 'Ï' => 'I',
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
            'Ò' | 'Ó' | 'Ô' | 'Ö' | 'Õ' => 'O',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'Ù' | 'Ú' | 'Û' | 'Ü' => 'U',
            'ç' => 'c',
            'Ç' => 'C',
            'ñ' => 'n',
            'Ñ' => 'N',
            c if c.is_ascii_alphanumeric() => c,
            _ => '_',
        };
        if mapped == '_' && (out.is_empty() || out.ends_with('_')) {
            continue;
        }
        out.push(mapped);
        if out.chars().count() >= MAX_LABEL_CHARS {
            break;
        }
    }
    out.trim_end_matches('_').to_owned()
}
