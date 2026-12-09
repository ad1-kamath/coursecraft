//! IMS QTI 2.x items and tests and QTI 1.2 items, read into plain question data. The XML is
//! hostile: it is read through `craft-xml` limits, text is capped, and at most
//! [`MAX_ITEMS`] items are taken per resource.

use std::collections::HashMap;

use coursecraft_course::{Choice, MatchPair, Question, QuestionKind, Size, Theme, scaffold};
use craft_xml::{El, Local, Names, Node, Options};
use serde_json::Value;

use crate::package::{Package, resolve};

/// Points of an imported question.
const POINTS: u32 = 10;
/// Largest QTI file parsed.
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// Most `assessmentItemRef` elements of a test looked at.
const MAX_REFS: usize = 4 * MAX_ITEMS;
/// Most items read from one resource.
pub(crate) const MAX_ITEMS: usize = 500;
/// Most characters kept of one prompt, choice or answer.
const MAX_TEXT: usize = 2000;
/// Most choices of one question.
const MAX_CHOICES: usize = 20;
/// Most accepted answers of a fill-in question.
const MAX_ACCEPTED: usize = 50;
/// Longest accepted answer the course takes.
const MAX_ANSWER: usize = 500;
/// Deepest element nesting the text walk follows.
const MAX_DEPTH: usize = 64;

/// One question read from QTI.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct QtiItem {
    pub(crate) title: String,
    pub(crate) kind: QuestionKind,
    pub(crate) prompt: String,
    /// Choice text and whether it is correct. For `TrueFalse`: the True and False choices in
    /// the order the item gave them.
    pub(crate) choices: Vec<(String, bool)>,
    pub(crate) accepted: Vec<String>,
    pub(crate) pairs: Vec<(String, String)>,
}

/// What one import has read of QTI: bytes still to parse, and the questions of each file read,
/// so a distinct file is parsed and charged once per import and later references reuse them.
pub(crate) struct QtiState {
    pub(crate) budget: u64,
    max_xml_bytes: usize,
    max_xml_nodes: usize,
    cache: HashMap<String, Vec<QtiItem>>,
}

impl QtiState {
    #[cfg(test)]
    pub(crate) fn new(budget: u64) -> QtiState {
        let defaults = crate::Limits::default();
        Self::with_xml_limits(budget, defaults.max_xml_bytes, defaults.max_xml_nodes)
    }

    pub(crate) fn with_xml_limits(
        budget: u64,
        max_xml_bytes: usize,
        max_xml_nodes: usize,
    ) -> QtiState {
        QtiState {
            budget,
            max_xml_bytes,
            max_xml_nodes,
            cache: HashMap::new(),
        }
    }

    fn cached(&self, name: &str) -> Option<Vec<QtiItem>> {
        self.cache.get(name).cloned()
    }
}

/// The questions of the QTI file `href` (a stored package name) and notes on what was left out.
/// A file read before in this import gives its questions again, with no notes.
pub(crate) fn read(pkg: &Package, href: &str, state: &mut QtiState) -> (Vec<QtiItem>, Vec<String>) {
    if let Some(items) = state.cached(href) {
        return (items, Vec::new());
    }
    let mut notes = Vec::new();
    let items = read_file(pkg, href, state, &mut notes);
    state.cache.insert(href.to_owned(), items.clone());
    (items, notes)
}

fn read_file(
    pkg: &Package,
    href: &str,
    state: &mut QtiState,
    notes: &mut Vec<String>,
) -> Vec<QtiItem> {
    let mut items = Vec::new();
    let Some(root) = load(pkg, href, state, notes) else {
        return items;
    };
    match root.local() {
        "assessmentItem" => item_2x(&root, &mut items, notes),
        "questestinterop" => {
            for item in root.find_all(Local("item")) {
                if items.len() >= MAX_ITEMS {
                    notes.push(format!(
                        "Only the first {MAX_ITEMS} questions were imported."
                    ));
                    break;
                }
                item_12(item, &mut items, notes);
            }
        }
        "assessmentTest" => {
            let mut missing = 0usize;
            for (n, r) in root.find_all(Local("assessmentItemRef")).enumerate() {
                if n >= MAX_REFS {
                    notes.push(format!(
                        "Only the first {MAX_REFS} references of the test were followed."
                    ));
                    break;
                }
                if items.len() >= MAX_ITEMS {
                    notes.push(format!(
                        "Only the first {MAX_ITEMS} questions were imported."
                    ));
                    break;
                }
                let Some(target) = r
                    .attr("href")
                    .and_then(|h| resolve(href, h))
                    .and_then(|p| pkg.find(&p).map(str::to_owned))
                else {
                    missing += 1;
                    continue;
                };
                if let Some(found) = state.cached(&target) {
                    items.extend(found);
                    continue;
                }
                let mut found = Vec::new();
                if let Some(doc) = load(pkg, &target, state, notes) {
                    if doc.local() == "assessmentItem" {
                        item_2x(&doc, &mut found, notes);
                    } else {
                        notes.push(format!(
                            "{target} is not a question, so it was not followed."
                        ));
                    }
                }
                state.cache.insert(target, found.clone());
                items.extend(found);
            }
            if missing > 0 {
                notes.push(format!(
                    "{missing} questions of the test are missing from the package."
                ));
            }
            items.truncate(MAX_ITEMS);
        }
        _ => {}
    }
    items
}

/// Read one QTI file under the per-file cap and the import's parse budget.
fn load(pkg: &Package, name: &str, state: &mut QtiState, notes: &mut Vec<String>) -> Option<El> {
    let bytes = pkg.get(name)?;
    let len = bytes.len() as u64;
    if len > MAX_FILE_BYTES {
        notes.push(format!("{name} is too large to read as QTI."));
        return None;
    }
    if len > state.budget {
        if !notes.iter().any(|n| n.contains("budget")) {
            notes.push(
                "The QTI files are over the size budget, so the rest were skipped (budget).".into(),
            );
        }
        state.budget = 0;
        return None;
    }
    state.budget -= len;
    let doc = parse(bytes, state.max_xml_bytes, state.max_xml_nodes);
    if doc.is_none() {
        notes.push(format!("{name} could not be read as QTI."));
    }
    doc
}

/// The slide of one item: a scaffolded question slide with the item filled in, as JSON. The
/// caller gives it its id. `fallback_title` names it when the item has no title.
pub(crate) fn question_slide(
    item: &QtiItem,
    fallback_title: &str,
    size: Size,
) -> Result<Value, String> {
    let title = if item.title.is_empty() {
        fallback_title.to_owned()
    } else {
        item.title.clone()
    };
    let fill = |q: &mut Question| {
        q.prompt = item.prompt.clone();
        q.points = POINTS;
        q.shuffle = false;
        q.attempts = 1;
        match item.kind {
            QuestionKind::FillIn => q.accepted = item.accepted.clone(),
            QuestionKind::Matching => {
                q.pairs = item
                    .pairs
                    .iter()
                    .enumerate()
                    .map(|(i, (l, r))| MatchPair {
                        id: format!("p{}", i + 1),
                        left: l.clone(),
                        right: r.clone(),
                    })
                    .collect();
            }
            QuestionKind::TrueFalse => {
                let true_correct = item
                    .choices
                    .iter()
                    .find(|(t, _)| t.eq_ignore_ascii_case("true"))
                    .is_some_and(|(_, ok)| *ok);
                q.choices = vec![
                    choice("true", "True", true_correct),
                    choice("false", "False", !true_correct),
                ];
            }
            _ => {
                q.choices = item
                    .choices
                    .iter()
                    .enumerate()
                    .map(|(i, (t, ok))| choice(&format!("c{}", i + 1), t, *ok))
                    .collect();
            }
        }
    };
    let slide = scaffold::question_slide(
        &Theme::default(),
        size,
        String::new(),
        item.kind,
        title,
        &fill,
    )?;
    serde_json::to_value(&slide).map_err(|e| e.to_string())
}

fn choice(id: &str, text: &str, correct: bool) -> Choice {
    Choice {
        id: id.to_owned(),
        text: text.to_owned(),
        correct,
        points: 0,
        feedback_layer: None,
        picture: None,
        frame: None,
        object: None,
    }
}

fn parse(bytes: &[u8], max_xml_bytes: usize, max_xml_nodes: usize) -> Option<El> {
    let xml_limits = craft_xml::Limits {
        max_input: max_xml_bytes,
        max_nodes: max_xml_nodes,
        ..craft_xml::Limits::DEFAULT
    };
    Options {
        limits: xml_limits,
        names: Names::Local,
        ns_decls: false,
        ..Options::default()
    }
    .parse(bytes)
    .ok()
}

fn cap(s: &str) -> String {
    s.chars().take(MAX_TEXT).collect()
}

/// Whitespace collapsed to single spaces, trimmed, capped.
fn collapse(s: &str) -> String {
    cap(&s.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The text of `el` in document order. Elements named in `skip` are left out and those named
/// in `blank` give `____`; an element for which `prompt_only` holds gives only its `prompt`.
fn text_of(el: &El, skip: &[&str], blank: &[&str], prompt_only: &[&str]) -> String {
    let mut out = String::new();
    let mut left = MAX_TEXT * 4;
    walk(el, skip, blank, prompt_only, &mut out, &mut left, 0);
    collapse(&out)
}

/// Add at most `left` characters of `t` to `out`.
fn push_capped(out: &mut String, left: &mut usize, t: &str) {
    let before = out.len();
    out.extend(t.chars().take(*left));
    *left -= out[before..].chars().count();
}

fn walk(
    el: &El,
    skip: &[&str],
    blank: &[&str],
    prompt_only: &[&str],
    out: &mut String,
    left: &mut usize,
    depth: usize,
) {
    if depth > MAX_DEPTH {
        return;
    }
    for node in &el.children {
        if *left == 0 {
            return;
        }
        match node {
            Node::Text(t) | Node::CData(t) => push_capped(out, left, t),
            Node::El(c) => {
                let name = c.local();
                if skip.contains(&name) {
                    continue;
                }
                if blank.contains(&name) {
                    push_capped(out, left, " ____ ");
                } else if prompt_only.contains(&name) {
                    if let Some(p) = c.child(Local("prompt")) {
                        push_capped(out, left, " ");
                        walk(p, skip, blank, prompt_only, out, left, depth + 1);
                        push_capped(out, left, " ");
                    }
                } else {
                    push_capped(out, left, " ");
                    walk(c, skip, blank, prompt_only, out, left, depth + 1);
                    push_capped(out, left, " ");
                }
            }
            _ => {}
        }
    }
}

/// The QTI 1.2 response elements (`response_label` is a choice, not a response).
const RESPONSES: &[&str] = &[
    "response_lid",
    "response_str",
    "response_grp",
    "response_num",
    "response_xy",
    "response_extension",
];

const FEEDBACK: &[&str] = &["feedbackInline", "feedbackBlock", "modalFeedback"];

fn title_of(item: &El) -> String {
    collapse(item.attr("title").unwrap_or(""))
}

fn is_interaction(name: &str) -> bool {
    name.ends_with("Interaction")
}

fn item_2x(item: &El, items: &mut Vec<QtiItem>, notes: &mut Vec<String>) {
    if items.len() >= MAX_ITEMS {
        return;
    }
    let title = title_of(item);
    let label = if title.is_empty() {
        "A question".to_owned()
    } else {
        format!("The question \"{title}\"")
    };
    let Some(body) = item.child(Local("itemBody")) else {
        notes.push(format!("{label} has no body, so it was left out."));
        return;
    };
    let interactions: Vec<&El> = body
        .descendants()
        .filter(|e| is_interaction(e.local()))
        .collect();
    let [inter] = interactions.as_slice() else {
        notes.push(format!(
            "{label} has {} interactions, so it was left out.",
            interactions.len()
        ));
        return;
    };
    let name = inter.local();
    let ident = inter.attr("responseIdentifier").unwrap_or("");
    let decl = item
        .children(Local("responseDeclaration"))
        .find(|d| d.attr("identifier") == Some(ident));
    let correct: Vec<String> = decl
        .and_then(|d| d.child(Local("correctResponse")))
        .map(|c| {
            c.children(Local("value"))
                .map(|v| v.text().trim().to_owned())
                .collect()
        })
        .unwrap_or_default();
    let prompt_only: &[&str] = &[
        "choiceInteraction",
        "matchInteraction",
        "associateInteraction",
    ];
    let blank: &[&str] = &["textEntryInteraction", "inlineChoiceInteraction"];
    let prompt = text_of(body, FEEDBACK, blank, prompt_only);

    let made = match name {
        "choiceInteraction" => {
            let choices: Vec<(String, String)> = inter
                .children(Local("simpleChoice"))
                .map(|c| {
                    (
                        c.attr("identifier").unwrap_or("").to_owned(),
                        text_of(c, FEEDBACK, &[], &[]),
                    )
                })
                .collect();
            let single = inter.attr("maxChoices").is_none_or(|m| m.trim() == "1");
            choice_question(&label, &correct, choices, single)
        }
        "inlineChoiceInteraction" => {
            let choices: Vec<(String, String)> = inter
                .children(Local("inlineChoice"))
                .map(|c| {
                    (
                        c.attr("identifier").unwrap_or("").to_owned(),
                        text_of(c, FEEDBACK, &[], &[]),
                    )
                })
                .collect();
            choice_question(&label, &correct, choices, true).map(|mut q| {
                if q.kind == QuestionKind::TrueFalse {
                    q.kind = QuestionKind::MultipleChoice;
                }
                q
            })
        }
        "textEntryInteraction" => {
            let mut answers = correct.clone();
            if let Some(d) = decl {
                for e in d.find_all(Local("mapEntry")) {
                    let mapped = e
                        .attr("mappedValue")
                        .is_none_or(|v| v.trim().parse::<f64>().is_ok_and(|v| v > 0.0));
                    if let (true, Some(k)) = (mapped, e.attr("mapKey")) {
                        answers.push(k.trim().to_owned());
                    }
                }
            }
            fill_in(&label, answers)
        }
        "matchInteraction" | "associateInteraction" => {
            let texts: Vec<(String, String)> = inter
                .find_all(Local("simpleAssociableChoice"))
                .map(|c| {
                    (
                        c.attr("identifier").unwrap_or("").to_owned(),
                        text_of(c, FEEDBACK, &[], &[]),
                    )
                })
                .collect();
            // One lookup per correct value: a hostile item may carry many of both.
            let mut by_id: HashMap<&str, &str> = HashMap::with_capacity(texts.len());
            for (i, t) in &texts {
                by_id.entry(i.as_str()).or_insert(t.as_str());
            }
            let find = |id: &str| by_id.get(id).map(|t| (*t).to_owned());
            let pairs: Vec<(String, String)> = correct
                .iter()
                .filter_map(|v| {
                    let mut parts = v.split_whitespace();
                    let (a, b) = (parts.next()?, parts.next()?);
                    Some((find(a)?, find(b)?))
                })
                .filter(|(l, r)| !l.is_empty() && !r.is_empty())
                .take(MAX_CHOICES)
                .collect();
            if pairs.len() < 2 {
                Err(format!(
                    "{label} has no recoverable correct pairs, so it was left out."
                ))
            } else {
                Ok(Made::pairs(pairs))
            }
        }
        other => Err(format!(
            "{label} uses {other}, which CourseCraft cannot import, so it was left out."
        )),
    };
    push(made, title, prompt, items, notes);
}

/// The answer part of a question, before the item's title and prompt are added.
struct Made {
    kind: QuestionKind,
    choices: Vec<(String, bool)>,
    accepted: Vec<String>,
    pairs: Vec<(String, String)>,
}

impl Made {
    fn pairs(pairs: Vec<(String, String)>) -> Made {
        Made {
            kind: QuestionKind::Matching,
            choices: Vec::new(),
            accepted: Vec::new(),
            pairs,
        }
    }
}

fn push(
    made: Result<Made, String>,
    title: String,
    prompt: String,
    items: &mut Vec<QtiItem>,
    notes: &mut Vec<String>,
) {
    match made {
        Ok(m) => items.push(QtiItem {
            title,
            kind: m.kind,
            prompt: if prompt.is_empty() {
                "Question".to_owned()
            } else {
                prompt
            },
            choices: m.choices,
            accepted: m.accepted,
            pairs: m.pairs,
        }),
        Err(note) => notes.push(note),
    }
}

/// A choice question from `(identifier, text)` choices and the identifiers that are correct.
fn choice_question(
    label: &str,
    correct: &[String],
    choices: Vec<(String, String)>,
    single: bool,
) -> Result<Made, String> {
    if choices.len() < 2 || choices.len() > MAX_CHOICES || choices.iter().any(|(_, t)| t.is_empty())
    {
        return Err(format!(
            "{label} needs 2 to {MAX_CHOICES} choices with text, so it was left out."
        ));
    }
    let marked: Vec<(String, bool)> = choices
        .into_iter()
        .map(|(id, text)| {
            let ok = correct.contains(&id);
            (text, ok)
        })
        .collect();
    let n = marked.iter().filter(|(_, ok)| *ok).count();
    if n == 0 {
        return Err(format!(
            "{label} has no correct answer, so it was left out."
        ));
    }
    let kind = if single && n == 1 {
        let tf = marked.len() == 2 && {
            let a = marked[0].0.to_lowercase();
            let b = marked[1].0.to_lowercase();
            (a == "true" && b == "false") || (a == "false" && b == "true")
        };
        if tf {
            QuestionKind::TrueFalse
        } else {
            QuestionKind::MultipleChoice
        }
    } else {
        QuestionKind::MultipleResponse
    };
    Ok(Made {
        kind,
        choices: marked,
        accepted: Vec::new(),
        pairs: Vec::new(),
    })
}

fn fill_in(label: &str, answers: Vec<String>) -> Result<Made, String> {
    let mut accepted: Vec<String> = Vec::new();
    for a in answers {
        let a = collapse(&a);
        if a.is_empty() || a.chars().count() > MAX_ANSWER || accepted.contains(&a) {
            continue;
        }
        if accepted.len() < MAX_ACCEPTED {
            accepted.push(a);
        }
    }
    if accepted.is_empty() {
        return Err(format!(
            "{label} has no correct answer, so it was left out."
        ));
    }
    Ok(Made {
        kind: QuestionKind::FillIn,
        choices: Vec::new(),
        accepted,
        pairs: Vec::new(),
    })
}

fn item_12(item: &El, items: &mut Vec<QtiItem>, notes: &mut Vec<String>) {
    if items.len() >= MAX_ITEMS {
        return;
    }
    let title = title_of(item);
    let label = if title.is_empty() {
        "A question".to_owned()
    } else {
        format!("The question \"{title}\"")
    };
    let Some(presentation) = item.child(Local("presentation")) else {
        notes.push(format!("{label} has no presentation, so it was left out."));
        return;
    };
    let responses: Vec<&El> = presentation
        .descendants()
        .filter(|e| RESPONSES.contains(&e.local()))
        .collect();
    let [resp] = responses.as_slice() else {
        notes.push(format!(
            "{label} has {} responses, so it was left out.",
            responses.len()
        ));
        return;
    };
    let ident = resp.attr("ident").unwrap_or("");
    let correct = correct_12(item, ident);
    let prompt = text_of(
        presentation,
        &[
            "response_lid",
            "response_str",
            "response_grp",
            "response_num",
            "response_xy",
            "response_extension",
        ],
        &[],
        &[],
    );
    let made = match resp.local() {
        "response_lid" => {
            if resp
                .attr("rcardinality")
                .is_some_and(|c| c.eq_ignore_ascii_case("ordered"))
            {
                Err(format!(
                    "{label} is an ordering question, which CourseCraft cannot import, so it was left out."
                ))
            } else {
                let single = !resp
                    .attr("rcardinality")
                    .is_some_and(|c| c.eq_ignore_ascii_case("multiple"));
                let choices: Vec<(String, String)> = resp
                    .find_all(Local("response_label"))
                    .map(|l| {
                        (
                            l.attr("ident").unwrap_or("").to_owned(),
                            text_of(l, FEEDBACK, &[], &[]),
                        )
                    })
                    .collect();
                choice_question(&label, &correct, choices, single)
            }
        }
        "response_str" => fill_in(&label, correct),
        other => Err(format!(
            "{label} uses {other}, which CourseCraft cannot import, so it was left out."
        )),
    };
    push(made, title, prompt, items, notes);
}

/// The values the item scores for `ident`: `varequal` of a `respcondition` that sets or adds a
/// positive score, outside any `not`. Nothing is guessed: no such condition, no answer.
fn correct_12(item: &El, ident: &str) -> Vec<String> {
    let Some(processing) = item.child(Local("resprocessing")) else {
        return Vec::new();
    };
    let scores = |c: &El| {
        c.children(Local("setvar")).any(|s| {
            let action_ok = s
                .attr("action")
                .is_none_or(|a| a.eq_ignore_ascii_case("set") || a.eq_ignore_ascii_case("add"));
            action_ok && s.text().trim().parse::<f64>().is_ok_and(|v| v > 0.0)
        })
    };
    let mut out = Vec::new();
    for c in processing.children(Local("respcondition")) {
        if !scores(c) {
            continue;
        }
        if let Some(cv) = c.child(Local("conditionvar")) {
            equals(cv, ident, &mut out, 0);
        }
    }
    out
}

fn equals(el: &El, ident: &str, out: &mut Vec<String>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for c in el.elements() {
        match c.local() {
            "not" => {}
            "varequal" => {
                if c.attr("respident") == Some(ident) {
                    out.push(c.text().trim().to_owned());
                }
            }
            _ => equals(c, ident, out, depth + 1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Limits;
    use craft_zip::{Compression, Writer};

    fn package(files: &[(&str, &str)]) -> Package {
        let mut w = Writer::new();
        for (name, data) in files {
            w.add(name, data.as_bytes(), Compression::Deflated).unwrap();
        }
        Package::open(&w.finish().unwrap(), &Limits::default()).unwrap()
    }

    fn one(xml: &str) -> (Vec<QtiItem>, Vec<String>) {
        read(
            &package(&[("q.xml", xml)]),
            "q.xml",
            &mut QtiState::new(u64::MAX / 2),
        )
    }

    fn choice_item(max: &str, correct: &[&str], texts: &[(&str, &str)]) -> String {
        let values: String = correct
            .iter()
            .map(|c| format!("<value>{c}</value>"))
            .collect();
        let choices: String = texts
            .iter()
            .map(|(i, t)| format!("<simpleChoice identifier=\"{i}\">{t}</simpleChoice>"))
            .collect();
        format!(
            r#"<assessmentItem xmlns="http://www.imsglobal.org/xsd/imsqti_v2p1" identifier="q" title="Pick">
<responseDeclaration identifier="RESPONSE" cardinality="single" baseType="identifier">
<correctResponse>{values}</correctResponse></responseDeclaration>
<itemBody><p>Capital of   Italy?</p>
<choiceInteraction responseIdentifier="RESPONSE" maxChoices="{max}"><prompt>Choose well</prompt>{choices}</choiceInteraction>
</itemBody></assessmentItem>"#
        )
    }

    #[test]
    fn qti2_single_choice() {
        let (items, notes) = one(&choice_item("1", &["A"], &[("A", "Rome"), ("B", "Paris")]));
        assert!(notes.is_empty(), "{notes:?}");
        let [q] = items.as_slice() else {
            panic!("one item")
        };
        assert_eq!(q.kind, QuestionKind::MultipleChoice);
        assert_eq!(q.title, "Pick");
        assert_eq!(
            q.choices,
            vec![("Rome".to_owned(), true), ("Paris".to_owned(), false)]
        );
        assert!(q.prompt.contains("Capital of Italy?") && q.prompt.contains("Choose well"));
    }

    #[test]
    fn qti2_true_false_by_labels() {
        let (items, _) = one(&choice_item("1", &["B"], &[("A", "True"), ("B", "False")]));
        assert_eq!(items[0].kind, QuestionKind::TrueFalse);
        assert_eq!(
            items[0].choices,
            vec![("True".to_owned(), false), ("False".to_owned(), true)]
        );
    }

    #[test]
    fn qti2_multiple_response() {
        let (items, _) = one(&choice_item(
            "0",
            &["A", "C"],
            &[("A", "x"), ("B", "y"), ("C", "z")],
        ));
        assert_eq!(items[0].kind, QuestionKind::MultipleResponse);
        let ok: Vec<bool> = items[0].choices.iter().map(|c| c.1).collect();
        assert_eq!(ok, vec![true, false, true]);
    }

    #[test]
    fn qti2_text_entry_takes_mapped_answers() {
        let xml = r#"<assessmentItem title="Fill"><responseDeclaration identifier="R" cardinality="single" baseType="string">
<correctResponse><value>Rome</value></correctResponse>
<mapping defaultValue="0"><mapEntry mapKey="roma" mappedValue="1"/><mapEntry mapKey="Rome" mappedValue="1"/></mapping></responseDeclaration>
<itemBody><p>The capital is <textEntryInteraction responseIdentifier="R"/>.</p></itemBody></assessmentItem>"#;
        let (items, _) = one(xml);
        assert_eq!(items[0].kind, QuestionKind::FillIn);
        assert_eq!(items[0].accepted, vec!["Rome", "roma"]);
        assert!(items[0].prompt.contains("____"));
    }

    #[test]
    fn qti2_inline_choice_is_multiple_choice() {
        let xml = r#"<assessmentItem title="Gap"><responseDeclaration identifier="R" cardinality="single" baseType="identifier">
<correctResponse><value>b</value></correctResponse></responseDeclaration>
<itemBody><p>Rome is in <inlineChoiceInteraction responseIdentifier="R"><inlineChoice identifier="a">Spain</inlineChoice><inlineChoice identifier="b">Italy</inlineChoice></inlineChoiceInteraction>.</p></itemBody></assessmentItem>"#;
        let (items, _) = one(xml);
        assert_eq!(items[0].kind, QuestionKind::MultipleChoice);
        assert_eq!(items[0].prompt, "Rome is in ____ .");
    }

    #[test]
    fn qti2_match() {
        let xml = r#"<assessmentItem title="Match"><responseDeclaration identifier="R" cardinality="multiple" baseType="directedPair">
<correctResponse><value>a1 b1</value><value>a2 b2</value></correctResponse></responseDeclaration>
<itemBody><matchInteraction responseIdentifier="R" maxAssociations="2"><prompt>Match them</prompt>
<simpleMatchSet><simpleAssociableChoice identifier="a1" matchMax="1">Rome</simpleAssociableChoice><simpleAssociableChoice identifier="a2" matchMax="1">Paris</simpleAssociableChoice></simpleMatchSet>
<simpleMatchSet><simpleAssociableChoice identifier="b1" matchMax="1">Italy</simpleAssociableChoice><simpleAssociableChoice identifier="b2" matchMax="1">France</simpleAssociableChoice></simpleMatchSet>
</matchInteraction></itemBody></assessmentItem>"#;
        let (items, _) = one(xml);
        assert_eq!(items[0].kind, QuestionKind::Matching);
        assert_eq!(
            items[0].pairs,
            vec![
                ("Rome".to_owned(), "Italy".to_owned()),
                ("Paris".to_owned(), "France".to_owned())
            ]
        );
    }

    #[test]
    fn qti12_single_choice() {
        let xml = r#"<questestinterop><item ident="i1" title="Old"><presentation>
<material><mattext>Pick one</mattext></material>
<response_lid ident="R1" rcardinality="Single"><render_choice>
<response_label ident="A"><material><mattext>Yes</mattext></material></response_label>
<response_label ident="B"><material><mattext>No</mattext></material></response_label>
</render_choice></response_lid></presentation>
<resprocessing><respcondition><conditionvar><varequal respident="R1">B</varequal></conditionvar><setvar action="Set">1</setvar></respcondition></resprocessing></item></questestinterop>"#;
        let (items, notes) = one(xml);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(items[0].kind, QuestionKind::MultipleChoice);
        assert_eq!(items[0].prompt, "Pick one");
        assert_eq!(
            items[0].choices,
            vec![("Yes".to_owned(), false), ("No".to_owned(), true)]
        );
    }

    #[test]
    fn item_without_answer_is_left_out() {
        let xml = choice_item("1", &[], &[("A", "x"), ("B", "y")]);
        let (items, notes) = one(&xml);
        assert!(items.is_empty());
        assert!(
            notes.iter().any(|n| n.contains("no correct answer")),
            "{notes:?}"
        );
    }

    #[test]
    fn ordering_is_left_out_with_a_note() {
        let xml = r#"<assessmentItem title="Order"><itemBody><orderInteraction responseIdentifier="R"><simpleChoice identifier="a">1</simpleChoice></orderInteraction></itemBody></assessmentItem>"#;
        let (items, notes) = one(xml);
        assert!(items.is_empty());
        assert!(
            notes.iter().any(|n| n.contains("orderInteraction")),
            "{notes:?}"
        );
    }

    #[test]
    fn assessment_test_reads_its_items_once() {
        let test = r#"<assessmentTest identifier="t" title="T">
<testPart identifier="p" navigationMode="linear" submissionMode="individual"><assessmentSection identifier="s" title="S" visible="true">
<assessmentItemRef identifier="i1" href="items/a.xml"/><assessmentItemRef identifier="i2" href="items/b.xml"/>
<assessmentItemRef identifier="i3" href="other-test.xml"/></assessmentSection></testPart></assessmentTest>"#;
        let a = choice_item("1", &["A"], &[("A", "x"), ("B", "y")]);
        let b = choice_item("1", &["B"], &[("A", "x"), ("B", "y")]);
        let inner = r#"<assessmentTest identifier="t2" title="T2"><testPart identifier="p"><assessmentSection identifier="s" title="S"><assessmentItemRef identifier="z" href="items/a.xml"/></assessmentSection></testPart></assessmentTest>"#;
        let pkg = package(&[
            ("test.xml", test),
            ("items/a.xml", &a),
            ("items/b.xml", &b),
            ("other-test.xml", inner),
        ]);
        let (items, notes) = read(&pkg, "test.xml", &mut QtiState::new(u64::MAX / 2));
        assert_eq!(items.len(), 2);
        assert!(
            notes.iter().any(|n| n.contains("not followed")),
            "{notes:?}"
        );
    }

    #[test]
    fn item_cap_is_enforced() {
        let one_item = r#"<item ident="i" title="t"><presentation><response_str ident="R"/></presentation><resprocessing><respcondition><conditionvar><varequal respident="R">a</varequal></conditionvar><setvar>1</setvar></respcondition></resprocessing></item>"#;
        let xml = format!(
            "<questestinterop>{}</questestinterop>",
            one_item.repeat(MAX_ITEMS + 5)
        );
        let (items, notes) = one(&xml);
        assert_eq!(items.len(), MAX_ITEMS);
        assert!(!notes.is_empty());
    }

    #[test]
    fn qti12_without_a_scoring_condition_is_left_out() {
        let xml = r#"<questestinterop><item ident="i1" title="Fb"><presentation>
<response_lid ident="R1" rcardinality="Single"><render_choice>
<response_label ident="A"><material><mattext>Yes</mattext></material></response_label>
<response_label ident="B"><material><mattext>No</mattext></material></response_label>
</render_choice></response_lid></presentation>
<resprocessing><respcondition><conditionvar><varequal respident="R1">A</varequal></conditionvar><displayfeedback feedbacktype="Response" linkrefid="f"/></respcondition></resprocessing></item></questestinterop>"#;
        let (items, notes) = one(xml);
        assert!(items.is_empty());
        assert!(
            notes.iter().any(|n| n.contains("no correct answer")),
            "{notes:?}"
        );
    }

    #[test]
    fn repeated_item_refs_parse_the_file_once() {
        let refs = r#"<assessmentItemRef identifier="i" href="a.xml"/>"#.repeat(500);
        let test = format!(
            "<assessmentTest><testPart><assessmentSection>{refs}</assessmentSection></testPart></assessmentTest>"
        );
        let a = choice_item("1", &["A"], &[("A", "x"), ("B", "y")]);
        let pkg = package(&[("test.xml", &test), ("a.xml", &a)]);
        let mut state = QtiState::new((test.len() + a.len()) as u64);
        let (items, _) = read(&pkg, "test.xml", &mut state);
        assert_eq!(items.len(), MAX_ITEMS);
        assert_eq!(state.budget, 0);
    }

    #[test]
    fn parse_budget_skips_the_rest() {
        let test = r#"<assessmentTest><assessmentItemRef href="a.xml"/><assessmentItemRef href="b.xml"/></assessmentTest>"#;
        let a = choice_item("1", &["A"], &[("A", "x"), ("B", "y")]);
        let pkg = package(&[("test.xml", test), ("a.xml", &a), ("b.xml", &a)]);
        let mut state = QtiState::new((test.len() + a.len()) as u64);
        let (items, notes) = read(&pkg, "test.xml", &mut state);
        assert_eq!(items.len(), 1);
        assert!(notes.iter().any(|n| n.contains("budget")), "{notes:?}");
    }

    #[test]
    fn many_text_nodes_stay_capped_and_fast() {
        let body = "<b>w</b>x".repeat(50_000);
        let xml = format!(
            r#"<assessmentItem title="Big"><responseDeclaration identifier="R"><correctResponse><value>a</value></correctResponse></responseDeclaration>
<itemBody><p>{body}</p><textEntryInteraction responseIdentifier="R"/></itemBody></assessmentItem>"#
        );
        let started = std::time::Instant::now();
        let (items, _) = one(&xml);
        assert!(started.elapsed().as_secs() < 120);
        assert!(items[0].prompt.chars().count() <= MAX_TEXT);
    }

    #[test]
    fn match_with_many_choices_and_values_stays_linear() {
        // Before each correct value was looked up by a scan of the choices: 50 000 of each
        // was about 2.5e9 comparisons.
        let n = 50_000;
        let choices: String = (0..n)
            .map(|i| format!("<simpleAssociableChoice identifier=\"k{i}\"/>"))
            .collect();
        let last = n - 1;
        let values = format!("<value>k{last} k{last}</value>").repeat(n);
        let xml = format!(
            r#"<assessmentItem title="M"><responseDeclaration identifier="R"><correctResponse>{values}</correctResponse></responseDeclaration>
<itemBody><matchInteraction responseIdentifier="R"><simpleMatchSet>{choices}</simpleMatchSet></matchInteraction></itemBody></assessmentItem>"#
        );
        assert!(xml.len() as u64 <= MAX_FILE_BYTES);
        let started = std::time::Instant::now();
        let (items, notes) = one(&xml);
        assert!(started.elapsed().as_secs() < 120);
        assert!(items.is_empty());
        assert!(
            notes
                .iter()
                .any(|n| n.contains("no recoverable correct pairs")),
            "{notes:?}"
        );
    }

    #[test]
    fn map_entry_with_zero_value_is_not_accepted() {
        let xml = r#"<assessmentItem title="F"><responseDeclaration identifier="R"><correctResponse><value>Rome</value></correctResponse>
<mapping><mapEntry mapKey="bad" mappedValue="0"/><mapEntry mapKey="ok"/></mapping></responseDeclaration>
<itemBody><textEntryInteraction responseIdentifier="R"/></itemBody></assessmentItem>"#;
        assert_eq!(one(xml).0[0].accepted, vec!["Rome", "ok"]);
    }

    #[test]
    fn a_file_is_read_once_per_import() {
        let t1 = r#"<assessmentTest><assessmentItemRef href="a.xml"/></assessmentTest>"#;
        let a = choice_item("1", &["A"], &[("A", "x"), ("B", "y")]);
        let pkg = package(&[("t1.xml", t1), ("t2.xml", t1), ("a.xml", &a)]);
        let mut state = QtiState::new((t1.len() * 2 + a.len()) as u64);
        let first = read(&pkg, "t1.xml", &mut state).0;
        let (second, notes) = read(&pkg, "t2.xml", &mut state);
        assert_eq!(first.len(), 1);
        assert_eq!(second, first);
        assert!(notes.is_empty(), "{notes:?}");
        // t1 + a charged once, t2 once (its own bytes); a.xml was not charged again.
        assert_eq!(state.budget, 0);
        let (again, _) = read(&pkg, "t1.xml", &mut state);
        assert_eq!(again, first);
    }

    #[test]
    fn a_file_over_the_cap_is_skipped() {
        let pad = " ".repeat(MAX_FILE_BYTES as usize);
        let xml = format!("<assessmentItem title=\"x\">{pad}</assessmentItem>");
        let mut w = Writer::new();
        w.add("q.xml", xml.as_bytes(), Compression::Stored).unwrap();
        let pkg = Package::open(&w.finish().unwrap(), &Limits::default()).unwrap();
        let (items, notes) = read(&pkg, "q.xml", &mut QtiState::new(u64::MAX / 2));
        assert!(items.is_empty());
        assert!(notes.iter().any(|n| n.contains("too large")), "{notes:?}");
    }

    #[test]
    fn many_missing_refs_give_one_note() {
        let refs = r#"<assessmentItemRef href="nope.xml"/>"#.repeat(50_000);
        let test = format!("<assessmentTest>{refs}</assessmentTest>");
        let mut w = Writer::new();
        w.add("t.xml", test.as_bytes(), Compression::Stored)
            .unwrap();
        let pkg = Package::open(&w.finish().unwrap(), &Limits::default()).unwrap();
        let started = std::time::Instant::now();
        let (items, notes) = read(&pkg, "t.xml", &mut QtiState::new(u64::MAX / 2));
        assert!(started.elapsed().as_secs() < 120);
        assert!(items.is_empty());
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(
            notes.iter().any(|n| n.contains("Only the first")),
            "{notes:?}"
        );
        assert!(
            notes.iter().any(|n| n.contains("missing from the package")),
            "{notes:?}"
        );
    }

    /// M79-4: a QTI XML file exceeding `max_xml_nodes` is refused cleanly with a note.
    #[test]
    fn m79_qti_respects_xml_node_limit() {
        let xml = choice_item("1", &["A"], &[("A", "x"), ("B", "y"), ("C", "z")]);
        let pkg = package(&[("q.xml", &xml)]);
        let mut state = QtiState::with_xml_limits(u64::MAX / 2, 1024 * 1024, 5);
        let (items, notes) = read(&pkg, "q.xml", &mut state);
        assert!(items.is_empty());
        assert!(
            notes.iter().any(|n| n.contains("could not be read as QTI")),
            "{notes:?}"
        );
    }
}
