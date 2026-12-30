//! `bank.import_csv`: quiz questions from a spreadsheet.
//!
//! The reader is a small RFC 4180 one (quoted fields, doubled quotes, commas
//! and line breaks inside quotes, a UTF-8 byte order mark, `\r\n` or `\n`).
//! Every row is checked first; if any row is wrong nothing is imported and the
//! error lists every problem with its row number.

use std::collections::BTreeSet;

use coursecraft_course::{
    Choice, NumericAnswer, NumericCondition, Question, QuestionKind, Slide, word_bank_segments,
};
use serde_json::{Value as Json, json};

use super::{bad, bank_create, keep_valid, new_bank_slide_with_id, next_fresh_id, opt, req};
use crate::{EngineError, Result, Session};

/// Largest CSV text accepted.
pub const MAX_CSV_BYTES: usize = 5 * 1024 * 1024;
/// Most question rows accepted.
pub const MAX_CSV_ROWS: usize = 2_000;
const MAX_CHOICES: usize = 10;
const MAX_ACCEPTED: usize = 50;
const MAX_FIELD_BYTES: usize = 4096;
const MAX_POINTS: u32 = 10_000;
const DEFAULT_POINTS: u32 = 10;
const MAX_PROBLEMS: usize = 100;

/// Split RFC 4180 text into records of fields. Blank lines are skipped.
///
/// # Errors
/// A sentence when the text ends inside a quoted field or has too many rows.
pub fn parse_csv(text: &str) -> std::result::Result<Vec<Vec<String>>, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut field_started = false;
    let separator = separator_of(text);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if !field_started => {
                quoted = true;
                field_started = true;
            }
            c if c == separator => {
                record.push(std::mem::take(&mut field));
                field_started = false;
            }
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                finish_record(&mut records, &mut record, &mut field, &mut field_started)?;
            }
            other => {
                field.push(other);
                field_started = true;
            }
        }
    }
    if quoted {
        return Err("the file ends inside a quoted field (a quote was never closed)".to_owned());
    }
    finish_record(&mut records, &mut record, &mut field, &mut field_started)?;
    Ok(records)
}

/// What separates the columns: the comma, semicolon or tab the header row has most of outside
/// quotes. Spreadsheets save with a semicolon wherever the comma is the decimal mark.
fn separator_of(text: &str) -> char {
    let (mut commas, mut semicolons, mut tabs) = (0usize, 0usize, 0usize);
    let mut quoted = false;
    for c in text.trim_start_matches(['\r', '\n']).chars() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '\r' | '\n' => break,
            ',' => commas += 1,
            ';' => semicolons += 1,
            '\t' => tabs += 1,
            _ => {}
        }
    }
    if semicolons > commas && semicolons >= tabs {
        ';'
    } else if tabs > commas {
        '\t'
    } else {
        ','
    }
}

fn finish_record(
    records: &mut Vec<Vec<String>>,
    record: &mut Vec<String>,
    field: &mut String,
    field_started: &mut bool,
) -> std::result::Result<(), String> {
    let blank = record.iter().all(|s| s.trim().is_empty()) && field.trim().is_empty();
    if !blank {
        record.push(std::mem::take(field));
        records.push(std::mem::take(record));
        if records.len() > MAX_CSV_ROWS + 1 {
            return Err(format!(
                "the file has more than {MAX_CSV_ROWS} question rows; split it into smaller files"
            ));
        }
    }
    field.clear();
    record.clear();
    *field_started = false;
    Ok(())
}

/// One checked row, ready to become a question slide.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedQuestion {
    pub kind: QuestionKind,
    pub prompt: String,
    pub choices: Vec<Choice>,
    pub accepted: Vec<String>,
    pub numeric_answers: Vec<NumericAnswer>,
    pub word_bank_text: String,
    pub word_bank_distractors: Vec<String>,
    pub word_bank_reuse: bool,
    /// Sequence whose places are picked from lists (`ranking`).
    pub drop_downs: bool,
    /// Numeric answered with a count (`how_many`).
    pub how_many: bool,
    pub points: u32,
    pub feedback_correct: Option<String>,
    pub feedback_incorrect: Option<String>,
}

struct Columns {
    kind: usize,
    question: usize,
    correct: usize,
    choices: Vec<Option<usize>>,
    feedback_correct: Option<usize>,
    feedback_incorrect: Option<usize>,
    points: Option<usize>,
    reuse: Option<usize>,
}

fn find_column(header: &[String], name: &str) -> Option<usize> {
    header
        .iter()
        .position(|h| h.trim().eq_ignore_ascii_case(name))
}

fn read_header(header: &[String]) -> std::result::Result<Columns, Vec<String>> {
    let mut missing = Vec::new();
    let mut need = |name: &str| {
        let found = find_column(header, name);
        if found.is_none() {
            missing.push(format!("the header row has no `{name}` column"));
        }
        found.unwrap_or(0)
    };
    let kind = need("type");
    let question = need("question");
    let correct = need("correct");
    if !missing.is_empty() {
        return Err(missing);
    }
    Ok(Columns {
        kind,
        question,
        correct,
        choices: (1..=MAX_CHOICES)
            .map(|n| find_column(header, &format!("choice{n}")))
            .collect(),
        feedback_correct: find_column(header, "feedback_correct"),
        feedback_incorrect: find_column(header, "feedback_incorrect"),
        points: find_column(header, "points"),
        reuse: find_column(header, "reuse"),
    })
}

fn cell(row: &[String], index: usize) -> &str {
    row.get(index).map_or("", |s| s.trim())
}

/// A row's type in lower case, with `_` between its words.
fn type_key(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c == '-' || c == ' ' { '_' } else { c })
        .collect()
}

fn kind_of(key: &str) -> Option<QuestionKind> {
    match key {
        "multiple_choice" => Some(QuestionKind::MultipleChoice),
        "multiple_response" => Some(QuestionKind::MultipleResponse),
        "true_false" => Some(QuestionKind::TrueFalse),
        "fill_in" => Some(QuestionKind::FillIn),
        "numeric" | "how_many" => Some(QuestionKind::Numeric),
        "sequence" | "ranking" => Some(QuestionKind::Sequence),
        "word_bank" => Some(QuestionKind::WordBank),
        _ => None,
    }
}

fn check_len(row: usize, what: &str, text: &str, problems: &mut Vec<String>) {
    if text.len() > MAX_FIELD_BYTES {
        problems.push(format!(
            "row {row}: the {what} is longer than {MAX_FIELD_BYTES} bytes"
        ));
    }
}

fn choice_letter(index: usize) -> String {
    let letter = u8::try_from(index)
        .ok()
        .and_then(|i| b'a'.checked_add(i))
        .map_or('z', char::from);
    letter.to_string()
}

fn row_choices(
    cols: &Columns,
    cells: &[String],
    row: usize,
    problems: &mut Vec<String>,
) -> Vec<String> {
    let texts: Vec<&str> = cols
        .choices
        .iter()
        .map(|c| c.map_or("", |i| cell(cells, i)))
        .collect();
    let last = texts.iter().rposition(|t| !t.is_empty());
    let Some(last) = last else {
        return Vec::new();
    };
    for (i, text) in texts.iter().enumerate().take(last) {
        if text.is_empty() {
            problems.push(format!(
                "row {row}: choice{} is empty but choice{} is filled",
                i + 1,
                last + 1
            ));
            return Vec::new();
        }
    }
    texts
        .iter()
        .take(last + 1)
        .map(|t| (*t).to_owned())
        .collect()
}

fn choice_numbers(
    row: usize,
    raw: &str,
    count: usize,
    problems: &mut Vec<String>,
) -> Option<Vec<usize>> {
    let mut numbers: Vec<usize> = Vec::new();
    for part in raw.split([';', ',']) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Ok(n) = part.parse::<usize>() else {
            problems.push(format!(
                "row {row}: correct answer {part:?} is not a choice number"
            ));
            return None;
        };
        if n == 0 || n > count {
            problems.push(format!(
                "row {row}: correct answer {n} but only {count} choice{}",
                if count == 1 { "" } else { "s" }
            ));
            return None;
        }
        if !numbers.contains(&n) {
            numbers.push(n);
        }
    }
    Some(numbers)
}

fn parse_points(cols: &Columns, cells: &[String], row: usize, problems: &mut Vec<String>) -> u32 {
    let raw = cols.points.map_or("", |i| cell(cells, i));
    if raw.is_empty() {
        return DEFAULT_POINTS;
    }
    match raw.parse::<u32>() {
        Ok(p) if p <= MAX_POINTS => p,
        _ => {
            problems.push(format!(
                "row {row}: points {raw:?} must be a whole number from 0 to {MAX_POINTS}"
            ));
            DEFAULT_POINTS
        }
    }
}

fn parse_row(
    cols: &Columns,
    cells: &[String],
    row: usize,
    problems: &mut Vec<String>,
) -> Option<ParsedQuestion> {
    let before = problems.len();
    let kind_text = cell(cells, cols.kind);
    let key = type_key(kind_text);
    let Some(kind) = kind_of(&key) else {
        let shown = if kind_text.is_empty() {
            "is empty".to_owned()
        } else {
            format!("{kind_text:?} is not known")
        };
        problems.push(format!(
            "row {row}: type {shown}; use multiple_choice, multiple_response, true_false, fill_in, numeric, how_many, word_bank, sequence or ranking"
        ));
        return None;
    };
    let prompt = cell(cells, cols.question).to_owned();
    if prompt.is_empty() {
        problems.push(format!("row {row}: the question is empty"));
    }
    check_len(row, "question", &prompt, problems);
    let points = parse_points(cols, cells, row, problems);
    let mut question = ParsedQuestion {
        kind,
        prompt,
        choices: Vec::new(),
        accepted: Vec::new(),
        numeric_answers: Vec::new(),
        word_bank_text: String::new(),
        word_bank_distractors: Vec::new(),
        word_bank_reuse: false,
        drop_downs: key == "ranking",
        how_many: key == "how_many",
        points,
        feedback_correct: cols
            .feedback_correct
            .map(|i| cell(cells, i).to_owned())
            .filter(|t| !t.is_empty()),
        feedback_incorrect: cols
            .feedback_incorrect
            .map(|i| cell(cells, i).to_owned())
            .filter(|t| !t.is_empty()),
    };
    for text in [&question.feedback_correct, &question.feedback_incorrect]
        .into_iter()
        .flatten()
    {
        check_len(row, "feedback", text, problems);
    }
    let correct = cell(cells, cols.correct);
    match kind {
        QuestionKind::TrueFalse => true_false(&mut question, correct, row, problems),
        QuestionKind::FillIn => fill_in(&mut question, correct, row, problems),
        QuestionKind::Numeric => numeric(&mut question, correct, row, problems),
        QuestionKind::WordBank => word_bank(&mut question, cols, cells, correct, row, problems),
        _ => choice_question(&mut question, cols, cells, correct, row, problems),
    }
    (problems.len() == before).then_some(question)
}

fn true_false(q: &mut ParsedQuestion, correct: &str, row: usize, problems: &mut Vec<String>) {
    let truth = match correct.to_ascii_lowercase().as_str() {
        "true" => true,
        "false" => false,
        _ => {
            problems.push(format!(
                "row {row}: a true_false question needs correct to be true or false, not {correct:?}"
            ));
            return;
        }
    };
    q.choices = vec![
        Choice {
            feedback_layer: None,
            picture: None,
            frame: None,
            object: None,
            id: "true".to_owned(),
            text: "True".to_owned(),
            correct: truth,
            points: 0,
        },
        Choice {
            feedback_layer: None,
            picture: None,
            frame: None,
            object: None,
            id: "false".to_owned(),
            text: "False".to_owned(),
            correct: !truth,
            points: 0,
        },
    ];
}

fn fill_in(q: &mut ParsedQuestion, correct: &str, row: usize, problems: &mut Vec<String>) {
    let accepted: Vec<String> = correct
        .split(';')
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(str::to_owned)
        .collect();
    if accepted.is_empty() {
        problems.push(format!(
            "row {row}: a fill_in question needs at least one accepted answer in correct"
        ));
    }
    if accepted.len() > MAX_ACCEPTED {
        problems.push(format!(
            "row {row}: a fill_in question takes at most {MAX_ACCEPTED} accepted answers"
        ));
    }
    for answer in &accepted {
        check_len(row, "accepted answer", answer, problems);
    }
    q.accepted = accepted;
}

/// One `correct` part of a numeric row: a plain number is an exact answer,
/// `10:20` a range (both ends included), `5±0.1` (or `5+-0.1`) a number with a
/// tolerance, and `>`, `>=`, `<`, `<=`, `!=` (or
/// `=`) prefix the compared number. Numbers are plain decimals with a
/// point; a comma would be a CSV column separator outside quotes.
fn numeric_part(raw: &str, row: usize, problems: &mut Vec<String>) -> Option<NumericAnswer> {
    let mut number = |text: &str| -> Option<f64> {
        let text = text.trim();
        match coursecraft_logic::parse_numeric_entry(text, false) {
            Some(value) => Some(value),
            None => {
                problems.push(format!(
                    "row {row}: numeric answer {raw:?} needs plain numbers (for example 42, 2.5, >5, 10:20)"
                ));
                None
            }
        }
    };
    let (condition, rest) = if let Some(rest) = raw.strip_prefix(">=") {
        (NumericCondition::GreaterThanOrEqual, rest)
    } else if let Some(rest) = raw.strip_prefix("<=") {
        (NumericCondition::LessThanOrEqual, rest)
    } else if let Some(rest) = raw.strip_prefix("!=") {
        (NumericCondition::NotEqualTo, rest)
    } else if let Some(rest) = raw.strip_prefix('>') {
        (NumericCondition::GreaterThan, rest)
    } else if let Some(rest) = raw.strip_prefix('<') {
        (NumericCondition::LessThan, rest)
    } else if let Some(rest) = raw.strip_prefix('=') {
        (NumericCondition::EqualTo, rest)
    } else {
        (NumericCondition::EqualTo, raw)
    };
    if condition == NumericCondition::EqualTo
        && let Some((low, high)) = raw.split_once(':')
    {
        let low = number(low)?;
        let high = number(high)?;
        if low > high {
            problems.push(format!(
                "row {row}: numeric range {raw:?} starts above its end"
            ));
            return None;
        }
        return Some(NumericAnswer {
            condition: NumericCondition::Between,
            value: low,
            upper: Some(high),
            tolerance: None,
        });
    }
    let near = (condition == NumericCondition::EqualTo)
        .then(|| {
            ["\u{b1}", "+/-", "+-"]
                .iter()
                .find_map(|sign| rest.split_once(sign))
        })
        .flatten();
    let (value, tolerance) = match near {
        Some((value, tolerance)) => (number(value)?, Some(number(tolerance)?)),
        None => (number(rest)?, None),
    };
    let answer = NumericAnswer {
        condition,
        value,
        upper: None,
        tolerance: tolerance.filter(|t| *t != 0.0),
    };
    if answer.tolerance.is_some() && answer.tolerance_range().is_none() {
        problems.push(format!(
            "row {row}: numeric answer {raw:?} needs a tolerance above 0"
        ));
        return None;
    }
    Some(answer)
}

fn numeric(q: &mut ParsedQuestion, correct: &str, row: usize, problems: &mut Vec<String>) {
    let parts: Vec<&str> = correct
        .split(';')
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .collect();
    if parts.is_empty() {
        problems.push(format!(
            "row {row}: a numeric question needs at least one accepted answer in correct (a number, >5, 10:20, …)"
        ));
        return;
    }
    if parts.len() > MAX_ACCEPTED {
        problems.push(format!(
            "row {row}: a numeric question takes at most {MAX_ACCEPTED} accepted answers"
        ));
        return;
    }
    let mut answers = Vec::new();
    for part in parts {
        if let Some(answer) = numeric_part(part, row, problems) {
            answers.push(answer);
        }
    }
    q.numeric_answers = answers;
}

/// A word bank row: `question` is the sentence, with each blank's correct
/// word in braces (`The cat {sat} on the mat.`); `correct` holds the extra
/// bank words (distractors), separated by `;` (may be empty); the optional
/// `reuse` column (`true`/`false`) allows using a word in more than one
/// blank.
fn word_bank(
    q: &mut ParsedQuestion,
    cols: &Columns,
    cells: &[String],
    correct: &str,
    row: usize,
    problems: &mut Vec<String>,
) {
    let sentence = q.prompt.clone();
    let blanks = match word_bank_segments(&sentence) {
        Ok(segments) => segments
            .into_iter()
            .filter(|segment| matches!(segment, coursecraft_course::WordBankSegment::Blank(_)))
            .count(),
        Err(problem) => {
            problems.push(format!(
                "row {row}: a word_bank question's sentence: {problem} (write each correct word in braces, like {{sat}})"
            ));
            return;
        }
    };
    if !(1..=20).contains(&blanks) {
        problems.push(format!(
            "row {row}: a word_bank question needs 1 to 20 blanks in its sentence (write each correct word in braces, like {{sat}}), found {blanks}"
        ));
        return;
    }
    let distractors: Vec<String> = correct
        .split(';')
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect();
    if blanks.saturating_add(distractors.len()) > 40 {
        problems.push(format!(
            "row {row}: a word_bank bank takes at most 40 words in all, found {}",
            blanks.saturating_add(distractors.len())
        ));
        return;
    }
    for word in &distractors {
        check_len(row, "extra bank word", word, problems);
        if word.contains(['{', '}']) {
            problems.push(format!(
                "row {row}: extra bank word {word:?} must not contain braces"
            ));
        }
    }
    let reuse_raw = cols.reuse.map_or("", |i| cell(cells, i));
    let reuse = match reuse_raw.to_ascii_lowercase().as_str() {
        "" | "false" | "no" | "0" => false,
        "true" | "yes" | "1" => true,
        other => {
            problems.push(format!("row {row}: reuse {other:?} must be true or false"));
            false
        }
    };
    q.word_bank_text = sentence;
    q.word_bank_distractors = distractors;
    q.word_bank_reuse = reuse;
}

fn choice_question(
    q: &mut ParsedQuestion,
    cols: &Columns,
    cells: &[String],
    correct: &str,
    row: usize,
    problems: &mut Vec<String>,
) {
    let texts = row_choices(cols, cells, row, problems);
    if texts.len() < 2 {
        if problems
            .iter()
            .all(|p| !p.starts_with(&format!("row {row}: choice")))
        {
            problems.push(format!(
                "row {row}: needs at least 2 choices, found {}",
                texts.len()
            ));
        }
        return;
    }
    for text in &texts {
        check_len(row, "choice", text, problems);
    }
    if q.kind == QuestionKind::Sequence {
        // The choices stand in the right order already.
        if !correct.is_empty() {
            problems.push(format!(
                "row {row}: leave correct empty and list the choices in the right order"
            ));
        }
        q.choices = choices_of(texts, &[]);
        return;
    }
    let Some(numbers) = choice_numbers(row, correct, texts.len(), problems) else {
        return;
    };
    let wanted_one = q.kind == QuestionKind::MultipleChoice;
    if numbers.is_empty() || (wanted_one && numbers.len() != 1) {
        problems.push(if wanted_one {
            format!("row {row}: a multiple_choice question needs exactly one correct answer")
        } else {
            format!("row {row}: a multiple_response question needs at least one correct answer")
        });
        return;
    }
    q.choices = choices_of(texts, &numbers);
}

/// The choices of a row; `correct` holds the numbers of the right ones, from 1.
fn choices_of(texts: Vec<String>, correct: &[usize]) -> Vec<Choice> {
    texts
        .into_iter()
        .enumerate()
        .map(|(i, text)| Choice {
            feedback_layer: None,
            picture: None,
            frame: None,
            object: None,
            id: choice_letter(i),
            text,
            correct: correct.contains(&(i + 1)),
            points: 0,
        })
        .collect()
}

/// Check a whole CSV text and turn it into questions.
///
/// # Errors
/// Every problem found, each starting with its row number. The header row is
/// row 1, so the first question is row 2, as a spreadsheet shows it.
pub fn parse_questions(csv: &str) -> std::result::Result<Vec<ParsedQuestion>, Vec<String>> {
    if csv.len() > MAX_CSV_BYTES {
        return Err(vec![format!(
            "the file is larger than {} MB",
            MAX_CSV_BYTES / (1024 * 1024)
        )]);
    }
    let records = parse_csv(csv).map_err(|e| vec![e])?;
    let Some((header, rows)) = records.split_first() else {
        return Err(vec!["the file is empty".to_owned()]);
    };
    let cols = read_header(header)?;
    if rows.is_empty() {
        return Err(vec![
            "the file has a header row but no questions".to_owned(),
        ]);
    }
    let mut problems = Vec::new();
    let mut questions = Vec::new();
    for (index, cells) in rows.iter().enumerate() {
        if problems.len() >= MAX_PROBLEMS {
            problems.push(format!(
                "more than {MAX_PROBLEMS} problems; fix these first"
            ));
            break;
        }
        if let Some(q) = parse_row(&cols, cells, index + 2, &mut problems) {
            questions.push(q);
        }
    }
    if problems.is_empty() {
        Ok(questions)
    } else {
        Err(problems)
    }
}

fn slide_title(prompt: &str) -> String {
    let flat: String = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut title: String = flat.chars().take(60).collect();
    if flat.chars().count() > 60 {
        title.push('…');
    }
    if title.is_empty() {
        "Question".to_owned()
    } else {
        title
    }
}

fn set_feedback(slide: &mut Slide, layer: Option<&str>, text: Option<&str>) {
    let (Some(layer), Some(text)) = (layer, text) else {
        return;
    };
    super::question::set_layer_feedback_text(slide, Some(layer), text);
}

fn fill_question(q: &mut Question, parsed: &ParsedQuestion) {
    q.prompt.clone_from(&parsed.prompt);
    q.points = parsed.points;
    q.choices.clone_from(&parsed.choices);
    q.accepted.clone_from(&parsed.accepted);
    q.numeric_answers.clone_from(&parsed.numeric_answers);
    q.word_bank_text.clone_from(&parsed.word_bank_text);
    q.word_bank_distractors
        .clone_from(&parsed.word_bank_distractors);
    q.word_bank_reuse = parsed.word_bank_reuse;
    q.drop_downs = parsed.drop_downs;
    q.how_many = parsed.how_many;
    if q.kind == QuestionKind::WordBank {
        // The sentence itself carries the question; a prompt repeating it
        // (braces and all) would be drawn above it.
        q.prompt.clear();
    }
    q.shuffle = false;
}

/// Find a bank by title (ignoring case) or make one. No name makes a new bank.
fn target_bank(s: &mut Session, name: Option<&str>) -> Result<String> {
    if let Some(name) = name {
        let wanted = name.trim();
        if let Some(bank) = s
            .course
            .banks
            .iter()
            .find(|b| b.title.trim().eq_ignore_ascii_case(wanted))
        {
            return Ok(bank.id.clone());
        }
    }
    let title = name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("Imported questions");
    let made = bank_create(s, &json!({ "title": title }))?;
    made.get("id")
        .and_then(Json::as_str)
        .map(str::to_owned)
        .ok_or_else(|| EngineError::Invalid("bank was not created".into()))
}

/// `bank.import_csv {csv, bank?}`: every row becomes a question slide in the
/// named bank (made if it does not exist) or in a new bank. All or nothing.
pub(super) fn bank_import_csv(s: &mut Session, p: &Json) -> Result<Json> {
    const C: &str = "bank.import_csv";
    let was_valid = s.is_playable();
    let csv: String = req(C, p, "csv")?;
    let name: Option<String> = opt(C, p, "bank")?;
    let parsed = parse_questions(&csv).map_err(|problems| {
        bad(
            C,
            format!(
                "{} problem{} in the CSV, nothing was imported:\n{}",
                problems.len(),
                if problems.len() == 1 { "" } else { "s" },
                problems.join("\n")
            ),
        )
    })?;
    let bank_id = target_bank(s, name.as_deref())?;
    let mut taken: BTreeSet<String> = s.course.taken_slide_ids().map(str::to_owned).collect();
    let mut next_id = 1u64;
    let mut ids = Vec::with_capacity(parsed.len());
    let mut new_slides = Vec::with_capacity(parsed.len());
    for item in &parsed {
        // The title shows in the player: it must not name the words that fill the blanks.
        let title = if item.kind == QuestionKind::WordBank {
            slide_title(&coursecraft_course::word_bank_text_with_gaps(&item.prompt))
        } else {
            slide_title(&item.prompt)
        };
        let id = next_fresh_id("slide", &mut taken, &mut next_id);
        let mut slide =
            new_bank_slide_with_id(&s.course, id, item.kind, title, &|q| fill_question(q, item))?;
        let (correct, incorrect) = slide
            .question
            .as_ref()
            .map(|q| (q.correct_layer.clone(), q.incorrect_layer.clone()))
            .unwrap_or_default();
        set_feedback(
            &mut slide,
            correct.as_deref(),
            item.feedback_correct.as_deref(),
        );
        set_feedback(
            &mut slide,
            incorrect.as_deref(),
            item.feedback_incorrect.as_deref(),
        );
        ids.push(slide.id.clone());
        new_slides.push(slide);
    }
    let bank = s
        .course
        .banks
        .iter_mut()
        .find(|b| b.id == bank_id)
        .ok_or_else(|| EngineError::NotFound(format!("bank {bank_id:?} does not exist")))?;
    bank.slides.extend(new_slides);
    super::slide::drop_submit_the_bar_has(&mut s.course, &bank_id, &ids);
    keep_valid(s, was_valid)?;
    Ok(json!({ "bank": bank_id, "imported": ids.len(), "slides": ids }))
}
