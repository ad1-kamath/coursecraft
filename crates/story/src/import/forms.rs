//! Question kinds beyond multiple choice and the freeform pick and drag-and-drop ones
//! (catalog page `questions.md`): word bank, matching and sequence (drag and drop or
//! drop-down lists), fill-in and numeric, short answer and how many, hotspot (form and
//! freeform), freeform fill-in, and the survey kinds (pick one, pick many, Likert,
//! ranking).
//!
//! 🟡 **To be checked.** No project of our own holds these kinds yet, so the element and
//! attribute names below come from public notes on the format: the open-source Midline
//! importer (MPL-2.0), read for the facts of the format only; none of its code is used.
//! Every rule here stays 🟡 in the knowledge roadmap until a save of our own confirms it.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::context::Ctx;
use super::objects::{self, SlideCx, clip};
use super::questions::{place, scoring};
use super::text;
use super::values::{flag, guid, num};
use crate::NoteKind;
use crate::model::{IntrProps, Item};

/// Interactions whose parts (choice rows, drop-down lists, entry boxes, hotspot areas)
/// the player draws itself. Their parts name the interaction, or another part, in
/// `@parentG`; they are converted with the question and never become objects.
const FORM_KINDS: [&str; 17] = [
    "multiChoiceIntr",
    "multiRespIntr",
    "trueFalseIntr",
    "whichWordIntr",
    "matchDragDropIntr",
    "matchDropDownIntr",
    "seqDragDropIntr",
    "seqDropDownIntr",
    "textEntryIntr",
    "numericIntr",
    "shortAnswerIntr",
    "howManyIntr",
    "hotSpotIntr",
    "pickOneIntr",
    "pickManyIntr",
    "likertIntr",
    "rankingDrapDropIntr",
];

/// Objects one surface may hold before the rest are ignored; a slide never comes close.
const MAX_SHAPES: usize = 4_000;

/// Whether [`convert`] reads this interaction.
pub(crate) fn handles(kind: &str) -> bool {
    matches!(
        kind,
        "whichWordIntr"
            | "matchDragDropIntr"
            | "matchDropDownIntr"
            | "seqDragDropIntr"
            | "seqDropDownIntr"
            | "textEntryIntr"
            | "numericIntr"
            | "shortAnswerIntr"
            | "howManyIntr"
            | "hotSpotIntr"
            | "freeHotSpotIntr"
            | "freeTextEntryIntr"
            | "pickOneIntr"
            | "pickManyIntr"
            | "likertIntr"
            | "rankingDrapDropIntr"
    )
}

/// The GUIDs of the objects on `shapes` that belong to a form question: every object
/// whose `@parentG` chain reaches a form interaction, except the prompt box
/// (`intrProps@titleBoxG`) and, for a hotspot question, the pictures the learner
/// clicks. Drop-down entries (`comboMatch`, `comboSeq`) and a Likert scale's parts
/// (`likert…`) count whatever their parent, when the slide holds that kind.
pub(crate) fn parts(shapes: Option<&Item>) -> HashSet<String> {
    let Some(shapes) = shapes else {
        return HashSet::new();
    };
    let els: Vec<&Item> = shapes.elements().take(MAX_SHAPES).collect();
    let mut owner: HashMap<&str, &str> = HashMap::new();
    let mut titles: HashSet<&str> = HashSet::new();
    for e in &els {
        if !FORM_KINDS.contains(&e.local()) {
            continue;
        }
        if let Some(g) = guid(e, "g") {
            owner.insert(g, e.local());
        }
        if let Some(t) = e.child("intrProps").and_then(|p| guid(p, "titleBoxG")) {
            titles.insert(t);
        }
    }
    if owner.is_empty() {
        return HashSet::new();
    }
    let kinds: HashSet<&str> = owner.values().copied().collect();
    // Parts can nest (a matching row holds its two halves); a few rounds reach them all.
    for _ in 0..8 {
        let mut grew = false;
        for e in &els {
            let (Some(g), Some(parent)) = (guid(e, "g"), guid(e, "parentG")) else {
                continue;
            };
            if owner.contains_key(g) || titles.contains(g) {
                continue;
            }
            let Some(kind) = owner.get(parent).copied() else {
                continue;
            };
            if kind == "hotSpotIntr" && is_picture(e) {
                continue;
            }
            owner.insert(g, kind);
            grew = true;
        }
        if !grew {
            break;
        }
    }
    for e in &els {
        let loose = match e.local() {
            "comboMatch" => kinds.contains("matchDropDownIntr"),
            "comboSeq" => kinds.contains("seqDropDownIntr"),
            name => name.starts_with("likert") && kinds.contains("likertIntr"),
        };
        if loose && let Some(g) = guid(e, "g") {
            owner.entry(g).or_insert("loose");
        }
    }
    owner.into_keys().map(str::to_string).collect()
}

fn is_picture(e: &Item) -> bool {
    matches!(e.local(), "pic" | "svgimage" | "char")
}

/// The slide's question from one of the interactions [`handles`] names, or `None` with
/// a note when it cannot be read.
pub(crate) fn convert(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    intr: &Item,
    shapes: &Item,
    base: &[Value],
    choices_by_guid: &mut HashMap<String, String>,
) -> Option<Value> {
    let result = match intr.local() {
        "whichWordIntr" => word_bank(cx, scx, intr, shapes, base),
        "pickOneIntr" | "pickManyIntr" => {
            choice_list(cx, scx, intr, shapes, base, "likert", choices_by_guid)
        }
        "matchDragDropIntr" | "matchDropDownIntr" => matching(cx, scx, intr, shapes, base),
        "seqDragDropIntr" | "seqDropDownIntr" | "rankingDrapDropIntr" => {
            sequence(cx, scx, intr, shapes, base)
        }
        "textEntryIntr" | "numericIntr" | "shortAnswerIntr" | "howManyIntr" => {
            typed_answer(cx, scx, intr, shapes, base)
        }
        "freeTextEntryIntr" => freeform_typed_answer(cx, scx, intr),
        "hotSpotIntr" | "freeHotSpotIntr" => hotspot(cx, scx, intr, shapes, base),
        "likertIntr" => likert(cx, scx, intr, shapes, base),
        _ => None,
    };
    if result.is_some() {
        cx.report.note(
            Some(scx.slide_no),
            NoteKind::Experimental,
            crate::EXPERIMENTAL_QUESTION_NOTE,
        );
    }
    result
}

/// Word bank (`whichWordIntr`): the `wordBankItem` words are the bank; they
/// carry no correct flag of their own, and the first word in the slide's
/// order is the right one. It becomes a one-blank `word_bank` question: the
/// prompt sentence with the right word in braces as its blank, and the other
/// words as distractors.
fn word_bank(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    intr: &Item,
    shapes: &Item,
    base: &[Value],
) -> Option<Value> {
    let ig = guid(intr, "g")?;
    let rows = sorted(
        children(shapes, ig)
            .into_iter()
            .filter(|e| e.local() == "wordBankItem")
            .collect(),
    );
    // The first word in the slide's own order, wherever it sits: look it
    // up across every row before any cap, so a correct word below the
    // fortieth row still converts.
    let first_guid = shapes
        .elements()
        .take(MAX_SHAPES)
        .find(|e| e.local() == "wordBankItem" && guid(e, "parentG") == Some(ig))
        .and_then(|e| guid(e, "g"));
    let correct_row = rows
        .iter()
        .position(|e| guid(e, "g").is_some() && guid(e, "g") == first_guid);
    let Some(correct_row) = correct_row else {
        note(cx, scx, "word bank question whose words were not found");
        return None;
    };
    let correct_raw = rows
        .get(correct_row)
        .map_or_else(|| "word".to_owned(), |row| words_or(scx, row, "word"));
    let mut correct = word_bank_word(&correct_raw);
    if correct.is_empty() {
        correct = "word".to_owned();
    }
    // The other rows are the distractors, capped so the bank (the one
    // correct word plus the distractors) never exceeds 40 words even
    // when the correct row itself was empty and fell back above.
    let mut distractors: Vec<Value> = Vec::new();
    for (idx, row) in rows.iter().enumerate() {
        if idx == correct_row || distractors.len() >= 39 {
            continue;
        }
        let word = word_bank_word(&words(scx, row));
        if !word.is_empty() {
            distractors.push(json!(word));
        }
    }
    let mut q = Map::new();
    place(cx, scx, intr, shapes, base, &rows, &mut q);
    let prompt = word_bank_clean(q.get("prompt").and_then(Value::as_str).unwrap_or_default());
    // The sentence joins the prompt and the correct word with braces, so
    // braces in either stay out, and the whole stays within the 4000
    // character sentence limit.
    let space = usize::from(!prompt.is_empty());
    let budget = 4_000usize
        .saturating_sub(correct.chars().count())
        .saturating_sub(2 + space);
    let prompt: String = prompt.chars().take(budget).collect();
    let prompt = prompt.trim_end();
    let sentence = if prompt.is_empty() {
        format!("{{{correct}}}")
    } else {
        format!("{prompt} {{{correct}}}")
    };
    q.insert("kind".into(), json!("word_bank"));
    q.insert("choices".into(), json!([]));
    q.insert("word_bank_text".into(), json!(sentence));
    q.insert("word_bank_distractors".into(), Value::Array(distractors));
    finish(scx, intr, false, false, &mut q);
    Some(Value::Object(q))
}

/// A word bank word or sentence fragment with the braces taken out: a
/// brace in imported copy would read as opening or closing a blank.
fn word_bank_clean(raw: &str) -> String {
    raw.chars()
        .filter(|c| *c != '{' && *c != '}')
        .collect::<String>()
        .trim()
        .to_owned()
}

/// [`word_bank_clean`] cut to the 500-character limit for a bank word.
fn word_bank_word(raw: &str) -> String {
    word_bank_clean(raw).chars().take(500).collect()
}

/// A choice list drawn by the player: radio buttons or check boxes naming the
/// interaction as parent, top to bottom. `kind` is the question kind for a
/// graded list.
///
/// - Survey pick one (`pickOneIntr`): an ungraded `likert` question over the choices.
/// - Survey pick many (`pickManyIntr`): CourseCraft has no ungraded pick-many kind, so
///   it becomes a practice `multiple_response` question (it adds nothing to the score)
///   whose every choice is correct, and both feedback layers are its Thank You layer.
/// - Multiple response or choice whose list is check boxes rather than radio buttons.
pub(super) fn choice_list(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    intr: &Item,
    shapes: &Item,
    base: &[Value],
    kind: &str,
    choices_by_guid: &mut HashMap<String, String>,
) -> Option<Value> {
    let ig = guid(intr, "g")?;
    let rows = sorted(
        children(shapes, ig)
            .into_iter()
            .filter(|e| matches!(e.local(), "radio" | "checkBox" | "wordBankItem"))
            .collect(),
    );
    let survey_one = intr.local() == "pickOneIntr";
    let survey_many = intr.local() == "pickManyIntr";
    // Each choice's id by its source GUID, so a trigger on the choice (a
    // check box of a multiple-response list, say) becomes a choice trigger.
    let mut choices: Vec<Value> = Vec::new();
    for (i, e) in rows.iter().take(20).enumerate() {
        let id = format!("c{}", i.saturating_add(1));
        if let Some(g) = guid(e, "g") {
            choices_by_guid.insert(g.to_string(), id.clone());
        }
        let correct = survey_many
            || (!survey_one
                && e.child("scoreData").and_then(|d| d.attr("correct")) == Some("true"));
        choices.push(json!({ "id": id, "text": words_or(scx, e, "Choice"), "correct": correct }));
    }
    let max = if survey_one { 11 } else { 20 };
    if choices.len() < 2 || choices.len() > max {
        note(cx, scx, "question whose choices were not found");
        return None;
    }
    let correct = choices
        .iter()
        .filter(|c| c["correct"] == json!(true))
        .count();
    let kind = match kind {
        _ if survey_one => "likert",
        _ if survey_many => "multiple_response",
        "multiple_choice" if correct > 1 => "multiple_response",
        k => k,
    };
    if !survey_one && correct == 0 {
        note(cx, scx, "question without a correct answer");
        return None;
    }
    if kind == "true_false" && choices.len() != 2 {
        note(cx, scx, "true/false question without two choices");
        return None;
    }
    let mut q = Map::new();
    place(cx, scx, intr, shapes, base, &rows, &mut q);
    q.insert("kind".into(), json!(kind));
    q.insert("choices".into(), Value::Array(std::mem::take(&mut choices)));
    if flag(intr.child("intrProps").unwrap_or(intr), "shuffle") == Some(true) {
        q.insert("shuffle".into(), json!(true));
    }
    finish(scx, intr, survey_one || survey_many, survey_many, &mut q);
    Some(Value::Object(q))
}

/// Matching: drag and drop (`matchDragDropItem` rows, each holding a
/// `matchDropArea` on the left and the `matchDragItem` that belongs on it) or drop-down
/// lists (`intrLabelDropDown` labels on the left, `comboMatch` lists paired with them
/// in order). Pairs read top to bottom.
fn matching(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    intr: &Item,
    shapes: &Item,
    base: &[Value],
) -> Option<Value> {
    let ig = guid(intr, "g")?;
    let mut sides: Vec<(String, String)> = Vec::new();
    let rows: Vec<&Item>;
    if intr.local() == "matchDragDropIntr" {
        rows = sorted(
            children(shapes, ig)
                .into_iter()
                .filter(|e| e.local() == "matchDragDropItem")
                .collect(),
        );
        for row in rows.iter().take(20) {
            let members = members(shapes, row);
            let side = |name: &str| {
                members
                    .iter()
                    .find(|m| m.local() == name)
                    .map(|m| words(scx, m))
                    .unwrap_or_default()
            };
            sides.push((side("matchDropArea"), side("matchDragItem")));
        }
    } else {
        rows = sorted(
            children(shapes, ig)
                .into_iter()
                .filter(|e| e.local() == "intrLabelDropDown")
                .collect(),
        );
        let lists: Vec<&Item> = shapes
            .elements()
            .take(MAX_SHAPES)
            .filter(|e| e.local() == "comboMatch")
            .collect();
        for (label, list) in rows.iter().zip(lists) {
            sides.push((words(scx, label), words(scx, list)));
        }
    }
    let pairs: Vec<Value> = sides
        .into_iter()
        .filter(|(l, r)| !l.is_empty() && !r.is_empty())
        .take(20)
        .enumerate()
        .map(|(i, (left, right))| {
            json!({ "id": format!("p{}", i.saturating_add(1)), "left": left, "right": right })
        })
        .collect();
    if pairs.len() < 2 {
        note(cx, scx, "matching question whose pairs were not found");
        return None;
    }
    let mut q = Map::new();
    place(cx, scx, intr, shapes, base, &rows, &mut q);
    q.insert("kind".into(), json!("matching"));
    q.insert("choices".into(), json!([]));
    q.insert("pairs".into(), Value::Array(pairs));
    finish(scx, intr, false, false, &mut q);
    Some(Value::Object(q))
}

/// Sequence: drag and drop (`seqDragDropItem`) or drop-down lists (`comboSeq`), whose
/// items stand on the slide in the right order, top to bottom. A survey ranking
/// (`rankingDrapDropIntr`) has no right order: it becomes a practice sequence (it adds
/// nothing to the score) whose feedback layers are both its Thank You layer.
fn sequence(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    intr: &Item,
    shapes: &Item,
    base: &[Value],
) -> Option<Value> {
    let ig = guid(intr, "g")?;
    let ranking = intr.local() == "rankingDrapDropIntr";
    let mut rows: Vec<&Item> = children(shapes, ig)
        .into_iter()
        .filter(|e| {
            if ranking {
                e.child("loc").is_some() && !words(scx, e).is_empty()
            } else {
                matches!(e.local(), "seqDragDropItem" | "comboSeq")
            }
        })
        .collect();
    if rows.is_empty() && intr.local() == "seqDropDownIntr" {
        rows = shapes
            .elements()
            .take(MAX_SHAPES)
            .filter(|e| e.local() == "comboSeq")
            .collect();
    }
    let rows = sorted(rows);
    let choices: Vec<Value> = rows
        .iter()
        .map(|e| words(scx, e))
        .filter(|t| !t.is_empty())
        .take(20)
        .enumerate()
        .map(|(i, text)| json!({ "id": format!("c{}", i.saturating_add(1)), "text": text }))
        .collect();
    if choices.len() < 2 {
        note(cx, scx, "sequence question whose items were not found");
        return None;
    }
    let mut q = Map::new();
    place(cx, scx, intr, shapes, base, &rows, &mut q);
    q.insert("kind".into(), json!("sequence"));
    q.insert("choices".into(), Value::Array(choices));
    finish(scx, intr, ranking, ranking, &mut q);
    Some(Value::Object(q))
}

/// A typed answer drawn by the player in the entry box (`@textEntryG`, else the
/// interaction's `intrTextEntryBox` or `textEntry`).
///
/// - Fill-in (`textEntryIntr`): the accepted answers are the `choices/intrFreeChoice`
///   words; `@case="true"` compares them case-sensitively.
/// - Numeric (`numericIntr`): each `intrFreeChoice` compares the answer with `@numA`
///   (`@compType`); "equal to" (`eq`) and "between" (`btwn`, `@numA` to `@numB`)
///   answers become a `numeric` question's accepted answers, and any other
///   comparison is reported and left out.
/// - Short answer and how many (`shortAnswerIntr`, `howManyIntr`) have no right answer:
///   a `short_answer`, or an `essay` when the entry box takes several lines (`@multi`).
///   A fill-in without accepted answers becomes the same, and is reported.
fn typed_answer(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    intr: &Item,
    shapes: &Item,
    base: &[Value],
) -> Option<Value> {
    let ig = guid(intr, "g")?;
    let entry = guid(intr, "textEntryG")
        .and_then(|g| by_guid(shapes, g))
        .or_else(|| {
            children(shapes, ig)
                .into_iter()
                .find(|e| matches!(e.local(), "intrTextEntryBox" | "textEntry"))
        });
    let free: Vec<&Item> = intr
        .child("choices")
        .into_iter()
        .flat_map(|c| c.elements().filter(|e| e.local() == "intrFreeChoice"))
        .take(50)
        .collect();
    let accepted: Vec<String> = match intr.local() {
        "textEntryIntr" => free
            .iter()
            .map(|c| words(scx, c))
            .filter(|w| !w.trim().is_empty())
            .map(|w| clip(w.trim(), 500))
            .collect(),
        _ => Vec::new(),
    };
    let mut numeric_answers: Vec<Value> = Vec::new();
    if intr.local() == "numericIntr" {
        let mut left_out = false;
        for c in &free {
            match c.attr("compType") {
                None | Some("eq") => match num(c, "numA").filter(|v| v.is_finite()) {
                    Some(value) => numeric_answers.push(json!({
                        "condition": "equal_to",
                        "value": value,
                    })),
                    None => left_out = true,
                },
                Some("btwn") => {
                    let bounds = match (num(c, "numA"), num(c, "numB")) {
                        (Some(low), Some(high))
                            if low.is_finite() && high.is_finite() && low <= high =>
                        {
                            Some((low, high))
                        }
                        _ => None,
                    };
                    match bounds {
                        Some((low, high)) => numeric_answers.push(json!({
                            "condition": "between",
                            "value": low,
                            "upper": high,
                        })),
                        None => left_out = true,
                    }
                }
                Some(_) => left_out = true,
            }
        }
        if left_out {
            note(
                cx,
                scx,
                "numeric answer with a comparison CourseCraft cannot read, left out; check the correct answer",
            );
        }
    }
    let graded = matches!(intr.local(), "textEntryIntr" | "numericIntr");
    if graded && accepted.is_empty() && numeric_answers.is_empty() {
        note(
            cx,
            scx,
            "fill-in question without accepted answers, imported as a short answer",
        );
    }
    let rows: Vec<&Item> = entry.into_iter().collect();
    let mut q = Map::new();
    place(cx, scx, intr, shapes, base, &rows, &mut q);
    q.insert("choices".into(), json!([]));
    if !numeric_answers.is_empty() {
        q.insert("kind".into(), json!("numeric"));
        q.insert("numeric_answers".into(), json!(numeric_answers));
        finish(scx, intr, false, false, &mut q);
    } else if accepted.is_empty() {
        let essay = entry.and_then(|e| flag(e, "multi")) == Some(true);
        q.insert(
            "kind".into(),
            json!(if essay { "essay" } else { "short_answer" }),
        );
        finish(scx, intr, true, false, &mut q);
    } else {
        q.insert("kind".into(), json!("fill_in"));
        q.insert("accepted".into(), json!(accepted));
        if flag(intr, "case") == Some(true) {
            q.insert("case_sensitive".into(), json!(true));
        }
        finish(scx, intr, false, false, &mut q);
    }
    Some(Value::Object(q))
}

/// A freeform fill-in (`freeTextEntryIntr`): its entry box (`@textEntryG`) is a text
/// entry object on the slide that writes to a variable, and the accepted answers are
/// the `choices/intrFreeChoice` words. It becomes a `freeform` question correct when
/// the variable equals one of them (ignoring case unless `@case="true"`).
fn freeform_typed_answer(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, intr: &Item) -> Option<Value> {
    let variable = guid(intr, "textEntryG")
        .and_then(|g| scx.ids.get(g))
        .and_then(|id| scx.input_vars.get(id));
    let op = if flag(intr, "case") == Some(true) {
        "eq"
    } else {
        "eq_ignore_case"
    };
    let mut terms: Vec<Value> = Vec::new();
    if let Some(variable) = variable {
        let answers = intr
            .child("choices")
            .into_iter()
            .flat_map(|c| c.elements().filter(|e| e.local() == "intrFreeChoice"))
            .take(50)
            .map(|c| clip(words(scx, c).trim(), 500))
            .filter(|w| !w.is_empty());
        for answer in answers {
            terms.push(json!({ "compare": { "variable": variable, "op": op, "value": answer } }));
        }
    }
    if terms.is_empty() {
        note(
            cx,
            scx,
            "freeform fill-in question without its entry box or accepted answers",
        );
        return None;
    }
    let correct_when = if terms.len() == 1 {
        terms.swap_remove(0)
    } else {
        json!({ "any": terms })
    };
    let mut q = Map::new();
    q.insert("kind".into(), json!("freeform"));
    q.insert("prompt".into(), json!(""));
    q.insert("choices".into(), json!([]));
    q.insert("correct_when".into(), correct_when);
    finish(scx, intr, false, false, &mut q);
    Some(Value::Object(q))
}

/// A hotspot question. Form (`hotSpotIntr`): its click areas (`clkArea…`, oval ones
/// drawn as ellipses) are the regions, correct by `scoreData@correct`. Freeform
/// (`freeHotSpotIntr`): each `choices/intrFreeChoice` names a slide object (`@shpG`)
/// whose frame is a region, correct by `scoringData@correct`; the objects stay on the
/// slide. The learner places one marker on the picture the regions sit on: the largest
/// base-layer picture holding the first correct region's centre.
fn hotspot(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    intr: &Item,
    shapes: &Item,
    base: &[Value],
) -> Option<Value> {
    let ig = guid(intr, "g")?;
    let spots: Vec<(&Item, bool)> = if intr.local() == "hotSpotIntr" {
        children(shapes, ig)
            .into_iter()
            .filter(|e| e.local().starts_with("clkArea"))
            .map(|e| {
                let correct = e.child("scoreData").and_then(|d| d.attr("correct")) == Some("true");
                (e, correct)
            })
            .collect()
    } else {
        intr.child("choices")
            .into_iter()
            .flat_map(|c| c.elements().filter(|e| e.local() == "intrFreeChoice"))
            .take(20)
            .filter_map(|c| {
                let shape = guid(c, "shpG").and_then(|g| by_guid(shapes, g))?;
                let correct =
                    c.child("scoringData").and_then(|d| d.attr("correct")) == Some("true");
                Some((shape, correct))
            })
            .collect()
    };
    let regions: Vec<Value> = spots
        .iter()
        .take(20)
        .enumerate()
        .map(|(i, (e, correct))| {
            let f = objects::frame(e);
            let ellipse = matches!(e.local(), "oval" | "clkAreaOval");
            json!({
                "id": format!("r{}", i.saturating_add(1)),
                "shape": if ellipse { "ellipse" } else { "rect" },
                "x": f["x"], "y": f["y"], "w": f["w"], "h": f["h"],
                "correct": correct,
            })
        })
        .collect();
    let Some(spot) = regions.iter().find(|r| r["correct"] == json!(true)) else {
        note(cx, scx, "hotspot question without a correct area");
        return None;
    };
    let centre = (
        spot["x"].as_f64().unwrap_or(0.0) + spot["w"].as_f64().unwrap_or(0.0) / 2.0,
        spot["y"].as_f64().unwrap_or(0.0) + spot["h"].as_f64().unwrap_or(0.0) / 2.0,
    );
    let Some(image) = picture_under(base, centre) else {
        note(
            cx,
            scx,
            "hotspot question without a picture under its areas",
        );
        return None;
    };
    let mut q = Map::new();
    let rows: Vec<&Item> = spots.iter().map(|(e, _)| *e).collect();
    place(cx, scx, intr, shapes, base, &rows, &mut q);
    q.insert("kind".into(), json!("hotspot"));
    q.insert("choices".into(), json!([]));
    q.insert("hotspot_image".into(), json!(image));
    q.insert("regions".into(), Value::Array(regions));
    q.insert("require_all_regions".into(), json!(false));
    finish(scx, intr, false, false, &mut q);
    Some(Value::Object(q))
}

/// The id of the largest base-layer picture whose frame holds `(x, y)`.
fn picture_under(base: &[Value], (x, y): (f64, f64)) -> Option<String> {
    let mut best: Option<(f64, &str)> = None;
    for o in base {
        if o.pointer("/kind/type").and_then(Value::as_str) != Some("image") {
            continue;
        }
        let f = |k: &str| {
            o.pointer(&format!("/frame/{k}"))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        let (l, t, w, h) = (f("x"), f("y"), f("w"), f("h"));
        if x < l || x > l + w || y < t || y > t + h {
            continue;
        }
        let area = w * h;
        if let Some(id) = o.get("id").and_then(Value::as_str)
            && best.is_none_or(|(a, _)| area > a)
        {
            best = Some((area, id));
        }
    }
    best.map(|(_, id)| id.to_string())
}

/// A Likert question (`likertIntr`): CourseCraft's Likert is one statement on one scale.
/// The statement is the prompt (the prompt box, else the first `likertStatement`); the
/// scale is the other `likert…` parts that carry words, left to right. A question with
/// several statements keeps the first and is reported.
fn likert(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    intr: &Item,
    shapes: &Item,
    base: &[Value],
) -> Option<Value> {
    let parts: Vec<&Item> = shapes
        .elements()
        .take(MAX_SHAPES)
        .filter(|e| e.local().starts_with("likert"))
        .collect();
    let statements = sorted(
        parts
            .iter()
            .copied()
            .filter(|e| e.local() == "likertStatement")
            .collect(),
    );
    let mut scale: Vec<&Item> = parts
        .iter()
        .copied()
        .filter(|e| e.local() != "likertStatement" && !words(scx, e).is_empty())
        .collect();
    scale.sort_by_key(|e| position(e).1);
    let mut labels: Vec<String> = Vec::new();
    for e in &scale {
        let w = words(scx, e);
        if !labels.contains(&w) {
            labels.push(w);
        }
    }
    if !(2..=11).contains(&labels.len()) {
        note(cx, scx, "Likert question whose scale was not found");
        return None;
    }
    if statements.len() > 1 {
        note(
            cx,
            scx,
            "Likert question with several statements, first kept",
        );
    }
    let mut q = Map::new();
    place(cx, scx, intr, shapes, base, &statements, &mut q);
    let prompt_empty = q
        .get("prompt")
        .and_then(Value::as_str)
        .is_none_or(str::is_empty);
    if prompt_empty && let Some(first) = statements.first() {
        q.insert("prompt".into(), json!(clip(&words(scx, first), 2_000)));
    }
    let choices: Vec<Value> = labels
        .into_iter()
        .enumerate()
        .map(|(i, text)| json!({ "id": format!("c{}", i.saturating_add(1)), "text": text }))
        .collect();
    q.insert("kind".into(), json!("likert"));
    q.insert("choices".into(), Value::Array(choices));
    finish(scx, intr, true, false, &mut q);
    Some(Value::Object(q))
}

/// Points, attempts and feedback layers. A question with no right answer (`survey`)
/// shows its Thank You layer (`intrProps@thankFbG`) as its correct layer when it names
/// no other, and, when it is graded as practice (`practice`), as its incorrect layer
/// too.
fn finish(
    scx: &SlideCx<'_>,
    intr: &Item,
    survey: bool,
    practice: bool,
    q: &mut Map<String, Value>,
) {
    scoring(scx, intr.first::<IntrProps>(), q);
    if practice {
        q.insert("practice".into(), json!(true));
    }
    if !survey {
        return;
    }
    let Some(thanks) = intr
        .child("intrProps")
        .and_then(|p| guid(p, "thankFbG"))
        .and_then(|g| scx.ids.get(g))
        .filter(|id| id.starts_with("layer"))
    else {
        return;
    };
    q.entry("correct_layer").or_insert_with(|| json!(thanks));
    if practice {
        q.entry("incorrect_layer").or_insert_with(|| json!(thanks));
    }
}

fn note(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, detail: &str) {
    cx.report
        .note(Some(scx.slide_no), NoteKind::Question, detail);
}

/// The object whose `@g` is `g`.
fn by_guid<'a>(shapes: &'a Item, g: &str) -> Option<&'a Item> {
    shapes
        .elements()
        .take(MAX_SHAPES)
        .find(|e| guid(e, "g") == Some(g))
}

/// The objects naming `g` as their parent, in the slide's order.
fn children<'a>(shapes: &'a Item, g: &str) -> Vec<&'a Item> {
    shapes
        .elements()
        .take(MAX_SHAPES)
        .filter(|e| guid(e, "parentG") == Some(g))
        .collect()
}

/// The objects a matching row holds: those its `childLst` lists, and those naming it
/// as their parent.
fn members<'a>(shapes: &'a Item, row: &Item) -> Vec<&'a Item> {
    let listed: HashSet<String> = row
        .child("childLst")
        .into_iter()
        .flat_map(|l| l.elements().filter(|e| e.local() == "g"))
        .take(16)
        .map(|e| e.text().trim().to_string())
        .collect();
    let own = guid(row, "g");
    shapes
        .elements()
        .take(MAX_SHAPES)
        .filter(|e| {
            guid(e, "g").is_some_and(|g| listed.contains(g))
                || (own.is_some() && guid(e, "parentG") == own)
        })
        .collect()
}

/// Top, then left, of an object's frame.
fn position(e: &Item) -> (i64, i64) {
    let side = |a: &str, b: &str| {
        let loc = e.child("loc");
        let (x, y) = (loc.and_then(|l| num(l, a)), loc.and_then(|l| num(l, b)));
        match (x, y) {
            (Some(x), Some(y)) => (x.min(y) * 100.0) as i64,
            (Some(v), None) | (None, Some(v)) => (v * 100.0) as i64,
            (None, None) => i64::MAX,
        }
    };
    (side("t", "b"), side("l", "r"))
}

/// Objects top to bottom, then left to right; the slide's order breaks ties.
fn sorted(mut els: Vec<&Item>) -> Vec<&Item> {
    els.sort_by_key(|e| position(e));
    els
}

fn words_or(scx: &SlideCx<'_>, el: &Item, fallback: &str) -> String {
    let w = words(scx, el);
    if w.is_empty() {
        fallback.to_string()
    } else {
        w
    }
}

/// The words an object shows: its plain copy, else its text (bare words, as accepted
/// answers are stored, or a rich-text document), else its Normal state's copy.
fn words(scx: &SlideCx<'_>, el: &Item) -> String {
    words_at(scx, el, 0)
}

fn words_at(scx: &SlideCx<'_>, el: &Item, depth: u8) -> String {
    if let Some(p) = el.child_text("plain") {
        let p = p.trim();
        if !p.is_empty() {
            return clip(p, 1_000);
        }
    }
    // `text` counts where present, even when blank: a `fmtText` beside it is
    // the stale label from before the text was cleared.
    let field = if el.child("text").is_some() {
        "text"
    } else {
        "fmtText"
    };
    if let Some(raw) = el.child(field).map(Item::text) {
        let t = raw.trim();
        if !t.is_empty() {
            if !t.starts_with('<') {
                return clip(t, 1_000);
            }
            if let Some(rich) = text::read(t, scx.palette, scx.fonts) {
                let s = rich.text.trim();
                if !s.is_empty() {
                    return clip(s, 1_000);
                }
            }
        }
    }
    if depth >= 2 {
        return String::new();
    }
    let Some(state) = el.child("stateLst").and_then(|l| l.elements().next()) else {
        return String::new();
    };
    let own = words_at(scx, state, depth.saturating_add(1));
    if !own.is_empty() {
        return own;
    }
    state
        .child("shapeLst")
        .into_iter()
        .flat_map(Item::elements)
        .map(|e| words_at(scx, e, depth.saturating_add(1)))
        .find(|w| !w.is_empty())
        .unwrap_or_default()
}
