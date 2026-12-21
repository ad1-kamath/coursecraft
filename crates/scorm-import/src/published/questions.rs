//! Questions, question banks and random draws of a published package (M84 Task 7).
//!
//! A slide record's `interactions[]` becomes the slide's question. Storyline draws a question's
//! choices as objects on the slide, and Task 4 already rebuilt them, so the question links to
//! them rather than drawing rows of its own, as the `.story` importer does for freeform pick and
//! drag-and-drop questions (`crates/story/src/import/questions.rs`):
//!
//! - Choice questions (`multiplechoice`, `multipleresponse`, `truefalse`) whose choices are
//!   objects on the slide become `freeform` questions graded by those objects' `selected` state:
//!   every choice of a correct answer selected and every other choice not. A pick-one question
//!   also gets the radio behaviour Storyline's player gave its choices: a click on one clears
//!   the others of its `radioGroup`.
//! - `matching` whose choices and statements are base-layer objects becomes `drag_drop`: each
//!   choice is a drag item, its correct statement the target.
//! - When the choices are not objects on the slide, the question keeps its kind and the player
//!   draws its rows from the choices' `lmstext` (`multiple_choice`, `multiple_response`,
//!   `true_false`, `matching`).
//! - Other types become `freeform` when their correct answer names choice objects.
//!
//! Feedback layers and attempts come from the answers' `actions`: an `if_action` on
//! `<interaction>.$AttemptCount` shows the try-again layer below the attempt limit and the
//! incorrect layer from it (10000 means unlimited). Points come from `maxpoints`. A question is
//! scored only when its slide (or its random draw) is in the quiz and it is not a survey.
//!
//! The question is checked against the course rules on its own slide before it is kept, so a
//! question that does not fit never breaks the course; it is noted instead.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::conditions;
use super::course::{Build, bare_slide_id, plain_title, valid_id};
use super::limits::MAX_TRIGGERS_PER_SLIDE;
use super::timeline::list;

/// Most choices or statements read from one question.
const MAX_CHOICES: usize = 64;
/// Most choices or pairs a question that draws its own rows may have.
const MAX_ROWS: usize = 20;
/// Most answers read from one question.
const MAX_ANSWERS: usize = 100;
/// Most actions read from one answer for its feedback.
const MAX_FEEDBACK_ACTIONS: usize = 200;
/// Deepest `if_action` nesting read for feedback.
const MAX_FEEDBACK_DEPTH: usize = 8;
/// Most nodes a `correct_when` may hold (as a trigger condition).
const MAX_CONDITION_NODES: usize = 256;
/// `$AttemptCount` limit that means unlimited attempts.
const UNLIMITED: f64 = 10_000.0;
/// Most points a question is worth.
const MAX_POINTS: f64 = 1_000.0;
/// Most random draws read from one scene.
const MAX_DRAWS: usize = 100;
/// Longest prompt or choice text kept, in characters.
const MAX_TEXT_CHARS: usize = 2_000;
/// Most choices of one radio group that get radio triggers (n² triggers).
const MAX_RADIOS_PER_SET: usize = 20;
/// Most states an object keeps (the course limit).
const MAX_STATES: usize = coursecraft_course::MAX_STATES_PER_OBJECT;

/// What the question rebuild made, for the course notes and the corpus check.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Stats {
    /// Questions on scene slides.
    pub(crate) scene_questions: usize,
    /// Questions on question bank slides.
    pub(crate) bank_questions: usize,
    /// Questions by course kind.
    pub(crate) by_kind: BTreeMap<String, usize>,
    /// Questions that add nothing to the score (surveys, slides outside the quiz).
    pub(crate) not_scored: usize,
    /// Feedback layers linked to questions.
    pub(crate) feedback_layers: usize,
    /// Random-draw slides made.
    pub(crate) draws: usize,
    /// Choice questions graded by their objects' state (`freeform`).
    pub(crate) from_objects: usize,
}

/// The question banks and draws, planned before any slide is built.
#[derive(Debug, Default)]
pub(crate) struct BankPlan {
    banks: Vec<PlannedBank>,
    /// Published ids of bank slides whose draw is in the quiz.
    quiz: HashSet<String>,
    /// Bank id → how many slides it kept, once the banks are built.
    sizes: HashMap<String, usize>,
    /// Set while a bank slide is built.
    in_bank: bool,
}

#[derive(Debug)]
struct PlannedBank {
    id: String,
    title: String,
    /// Published ids of the bank's slides, in draw order.
    slides: Vec<String>,
    draw: Option<PlannedDraw>,
}

#[derive(Debug)]
struct PlannedDraw {
    /// The draw slide's course id.
    slide: String,
    /// The 1-based content scene number the draw is in.
    scene: usize,
    /// `slideNumberInScene`, 1-based.
    position: usize,
    count: usize,
    /// The bare published slide id `exitaction` goes to.
    exit: Option<String>,
}

/// A draw slide for one scene, with where it goes.
pub(crate) struct DrawSlide {
    position: usize,
    slide: Value,
    exit: Option<String>,
}

// ------------------------------------------------------------------ banks and draws

/// Plan the question banks: one per `slidedraw` (the bank slides its `sliderefs` name, in that
/// order), plus one for bank slides no draw names. The draw slides get their course ids here,
/// so jumps to a draw resolve. `scenes` are the planned content scenes `(number, scene)`.
pub(crate) fn plan_banks(b: &mut Build<'_, '_>, scenes: &[(usize, &Value)]) {
    let records = bank_records(b);
    let mut owned: HashSet<String> = HashSet::new();
    let mut plan = BankPlan::default();
    let mut draws = 0usize;
    let mut extra_draws = 0usize;
    for (number, scene) in scenes {
        let all = list(scene.get("slidedraws"));
        extra_draws += all.len().saturating_sub(MAX_DRAWS);
        for draw in all.iter().take(MAX_DRAWS).filter(|d| d.is_object()) {
            draws += 1;
            let slide = format!("draw-{draws}");
            let pid = draw
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty());
            let in_quiz = pid.is_some_and(|p| b.quiz_slides.iter().any(|q| q == p));
            if let Some(p) = pid {
                b.slide_ids
                    .entry(p.to_owned())
                    .or_insert_with(|| slide.clone());
            }
            let mut slides = Vec::new();
            for r in list(draw.get("sliderefs")) {
                let Some(id) = r.get("id").and_then(Value::as_str).and_then(bare_slide_id) else {
                    continue;
                };
                if records.contains_key(id) && owned.insert(id.to_owned()) {
                    slides.push(id.to_owned());
                    if in_quiz {
                        plan.quiz.insert(id.to_owned());
                    }
                }
            }
            let listed = slides.len();
            let count = if draw.get("shuffle").and_then(Value::as_bool) == Some(true) {
                draw.get("shufflecount")
                    .and_then(Value::as_f64)
                    .filter(|n| n.is_finite() && *n >= 1.0)
                    .map_or(listed, |n| n.min(1e6) as usize)
            } else {
                listed
            };
            let position = draw
                .get("slideNumberInScene")
                .and_then(Value::as_f64)
                .filter(|n| n.is_finite() && *n >= 1.0)
                .map_or(usize::MAX, |n| n.min(1e6) as usize);
            let exit = draw
                .get("exitaction")
                .filter(|a| a.get("kind").and_then(Value::as_str) == Some("gotoplay"))
                .and_then(|a| a.get("objRef"))
                .and_then(|r| r.get("value"))
                .and_then(Value::as_str)
                .and_then(bare_slide_id)
                .map(str::to_owned);
            let n = plan.banks.len() + 1;
            plan.banks.push(PlannedBank {
                id: format!("bank-{n}"),
                title: format!("Question bank {n}"),
                slides,
                draw: Some(PlannedDraw {
                    slide,
                    scene: *number,
                    position,
                    count,
                    exit,
                }),
            });
        }
    }
    if extra_draws > 0 {
        b.note(format!(
            "Only the first {MAX_DRAWS} random draws of a scene were read; {extra_draws} were left out."
        ));
    }
    let rest: Vec<String> = list(
        b.published
            .data
            .get("slideBank")
            .and_then(|s| s.get("slides")),
    )
    .iter()
    .filter_map(|r| r.get("id").and_then(Value::as_str))
    .filter(|id| records.contains_key(*id) && !owned.contains(*id))
    .map(str::to_owned)
    .collect();
    if !rest.is_empty() {
        let n = plan.banks.len() + 1;
        plan.banks.push(PlannedBank {
            id: format!("bank-{n}"),
            title: format!("Question bank {n}"),
            slides: rest,
            draw: None,
        });
    }
    b.bank_plan = plan;
}

/// `slideBank.slides[]` by id (first of each id).
fn bank_records<'v>(b: &Build<'v, '_>) -> HashMap<&'v str, &'v Value> {
    let mut out = HashMap::new();
    let data: &'v Value = &b.published.data;
    for r in list(data.get("slideBank").and_then(|s| s.get("slides"))) {
        if let Some(id) = r
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            out.entry(id).or_insert(r);
        }
    }
    out
}

/// The random-draw slides of the content scene numbered `number`.
pub(crate) fn scene_draws(b: &mut Build<'_, '_>, number: usize) -> Vec<DrawSlide> {
    let mut out = Vec::new();
    for bank in &b.bank_plan.banks {
        let Some(d) = bank.draw.as_ref().filter(|d| d.scene == number) else {
            continue;
        };
        out.push(DrawSlide {
            position: d.position,
            slide: json!({
                "id": d.slide,
                "title": format!("Random questions ({})", bank.title),
                "draw": { "bank": bank.id, "count": d.count.max(1) },
            }),
            exit: d.exit.clone(),
        });
    }
    b.questions.draws += out.len();
    out
}

/// Put the draw slides among a scene's built `slides` by their place in the scene. A draw whose
/// exit goes anywhere but the slide that follows it gets a note: the course goes on in order.
pub(crate) fn place_draws(b: &mut Build<'_, '_>, slides: &mut Vec<Value>, draws: Vec<DrawSlide>) {
    let mut draws = draws;
    draws.sort_by_key(|d| d.position);
    let mut odd_exits = 0usize;
    for d in draws {
        let at = d.position.saturating_sub(1).min(slides.len());
        slides.insert(at, d.slide);
        if let Some(exit) = d.exit {
            let target = b.slide_ids.get(&exit);
            let next = slides
                .get(at + 1)
                .and_then(|s| s.get("id"))
                .and_then(Value::as_str);
            if target.map(String::as_str) != next {
                odd_exits += 1;
            }
        }
    }
    if odd_exits > 0 {
        b.note(format!(
            "{odd_exits} random draws jump elsewhere when they end; in CourseCraft the course goes on to the slide after the draw."
        ));
    }
}

/// The course's question banks, from `data.js` `slideBank.slides[]` and their slide files.
/// Called once, after every scene is built. A bank slide that gets no question is left out.
pub(crate) fn banks(b: &mut Build<'_, '_>) -> Vec<Value> {
    let planned = std::mem::take(&mut b.bank_plan.banks);
    let records = bank_records(b);
    let max = b.cx.limits.max_slides;
    let mut out = Vec::new();
    let (mut no_question, mut capped, mut n) = (0usize, 0usize, 0usize);
    for bank in &planned {
        let mut slides = Vec::new();
        for pid in &bank.slides {
            let Some(record) = records.get(pid.as_str()).copied() else {
                continue;
            };
            if b.built >= max {
                capped += 1;
                continue;
            }
            n += 1;
            let id = format!("bank-slide-{n}");
            b.slide_ids.insert(pid.clone(), id);
            b.bank_plan.in_bank = true;
            let slide = b.slide(&Value::Null, record);
            b.bank_plan.in_bank = false;
            match slide {
                Some(s) if s.get("question").is_some() => slides.push(s),
                _ => {
                    // Nothing may jump to it: later slides are built after this.
                    b.slide_ids.remove(pid);
                    no_question += 1;
                }
            }
        }
        b.bank_plan.sizes.insert(bank.id.clone(), slides.len());
        if !slides.is_empty() {
            out.push(json!({ "id": bank.id, "title": bank.title, "slides": slides }));
        }
    }
    b.bank_plan.banks = planned;
    if no_question > 0 {
        b.note(format!(
            "{no_question} question bank slides have no question that could be rebuilt, so they were left out."
        ));
    }
    if capped > 0 {
        b.note(format!(
            "{capped} question bank slides past the slide limit were left out."
        ));
    }
    out
}

/// Fit the draw slides in `scenes` to the banks that were built: the count is at most the
/// bank's size, and a draw whose bank kept no slide becomes an empty slide.
pub(crate) fn settle_draws(b: &mut Build<'_, '_>, scenes: &mut [Value]) {
    let mut emptied = 0usize;
    let mut used: HashMap<String, usize> = HashMap::new();
    for scene in scenes.iter_mut() {
        let Some(slides) = scene.get_mut("slides").and_then(Value::as_array_mut) else {
            continue;
        };
        for slide in slides.iter_mut() {
            let Some(m) = slide.as_object_mut() else {
                continue;
            };
            let Some(draw) = m.get("draw").cloned() else {
                continue;
            };
            let bank = draw.get("bank").and_then(Value::as_str).unwrap_or("");
            let size = b.bank_plan.sizes.get(bank).copied().unwrap_or(0);
            let taken = used.entry(bank.to_owned()).or_default();
            let left = size.saturating_sub(*taken);
            let want = draw.get("count").and_then(Value::as_u64).unwrap_or(1) as usize;
            let count = want.min(left);
            if count == 0 {
                m.remove("draw");
                emptied += 1;
                continue;
            }
            *taken += count;
            m.insert("draw".into(), json!({ "bank": bank, "count": count }));
        }
    }
    if emptied > 0 {
        b.questions.draws = b.questions.draws.saturating_sub(emptied);
        b.note(format!(
            "{emptied} random draws have no question bank slide that could be rebuilt, so they are empty slides."
        ));
    }
}

/// Course notes on the questions, and the pass mark kept only when a question exists.
pub(crate) fn finish(b: &mut Build<'_, '_>, quiz: &mut Option<Value>) {
    let s = b.questions.clone();
    let total = s.scene_questions + s.bank_questions;
    if total == 0 {
        if let Some(q) = quiz.take() {
            let p = q
                .get("passing_percent")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            b.note(format!(
                "The package sets a pass mark of {p}%, but no questions were imported, so the pass mark was not used."
            ));
        }
        return;
    }
    let kinds: Vec<String> = s.by_kind.iter().map(|(k, n)| format!("{n} {k}")).collect();
    b.note(format!(
        "Questions: {} on scene slides and {} in question banks ({}), with {} random draws; {} add nothing to the score (surveys, or slides outside the quiz).",
        s.scene_questions,
        s.bank_questions,
        kinds.join(", "),
        s.draws,
        s.not_scored
    ));
    if s.from_objects > 0 {
        b.note(format!(
            "{} choice questions draw their choices as objects on the slide, so they became freeform questions graded by which of those objects are selected.",
            s.from_objects
        ));
    }
}

// ------------------------------------------------------------------ the slide's question

/// One `answers[]` entry.
struct Answer<'v> {
    correct: bool,
    points: f64,
    statements: &'v [Value],
    actions: &'v [Value],
}

/// A choice or statement of the interaction: its published id and its text.
struct Part<'v> {
    id: &'v str,
    text: String,
}

/// What the slide offers a question: objects and interactive groups by course id, and layers.
#[derive(Default)]
struct Index {
    objects: HashMap<String, Obj>,
    /// Interactive group id → its layer.
    groups: HashMap<String, Option<String>>,
    layers: HashSet<String>,
}

struct Obj {
    layer: Option<String>,
    /// The interactive group the object is a member of.
    group: Option<String>,
    states: HashSet<String>,
}

impl Index {
    fn of(slide: &Map<String, Value>) -> Index {
        let mut ix = Index::default();
        let interactive = |groups: Option<&Value>| -> Vec<String> {
            list(groups)
                .iter()
                .filter(|g| g.get("interactive").and_then(Value::as_bool) == Some(true))
                .filter_map(|g| g.get("id").and_then(Value::as_str).map(str::to_owned))
                .collect()
        };
        for g in interactive(slide.get("groups")) {
            ix.groups.insert(g, None);
        }
        let mut lists: Vec<(Option<String>, &Value)> = Vec::new();
        if let Some(o) = slide.get("objects") {
            lists.push((None, o));
        }
        for l in list(slide.get("layers")) {
            let Some(id) = l.get("id").and_then(Value::as_str) else {
                continue;
            };
            ix.layers.insert(id.to_owned());
            for g in interactive(l.get("groups")) {
                ix.groups.insert(g, Some(id.to_owned()));
            }
            if let Some(o) = l.get("objects") {
                lists.push((Some(id.to_owned()), o));
            }
        }
        for (layer, objects) in lists {
            for o in list(Some(objects)) {
                let Some(id) = o.get("id").and_then(Value::as_str) else {
                    continue;
                };
                let group = o
                    .get("group")
                    .and_then(Value::as_str)
                    .filter(|g| ix.groups.contains_key(*g))
                    .map(str::to_owned);
                let states = list(o.get("states"))
                    .iter()
                    .filter_map(|s| s.get("name").and_then(Value::as_str).map(str::to_owned))
                    .collect();
                ix.objects.insert(
                    id.to_owned(),
                    Obj {
                        layer: layer.clone(),
                        group,
                        states,
                    },
                );
            }
        }
        ix
    }

    /// The course object or interactive group a choice names, with its layer.
    fn target(&self, b: &Build<'_, '_>, raw: &str) -> Option<(String, Option<String>)> {
        let last = raw.rsplit('.').next()?;
        let bare = last
            .strip_prefix("choice_")
            .or_else(|| last.strip_prefix("statement_"))
            .unwrap_or(last);
        let id = b.at.ids.get(bare)?;
        if let Some(o) = self.objects.get(id) {
            return Some(match &o.group {
                Some(g) => (g.clone(), o.layer.clone()),
                None => (id.clone(), o.layer.clone()),
            });
        }
        self.groups.get(id).map(|l| (id.clone(), l.clone()))
    }

    /// A base-layer object that is not in an interactive group (a drag item or target).
    fn base_object(&self, b: &Build<'_, '_>, raw: &str) -> Option<String> {
        let last = raw.rsplit('.').next()?;
        let bare = last
            .strip_prefix("choice_")
            .or_else(|| last.strip_prefix("statement_"))
            .unwrap_or(last);
        let id = b.at.ids.get(bare)?;
        let o = self.objects.get(id)?;
        (o.layer.is_none() && o.group.is_none()).then(|| id.clone())
    }

    /// Objects that carry the state (an interactive group's members, or the object itself).
    fn members(&self, id: &str) -> Vec<String> {
        if self.groups.contains_key(id) {
            let mut m: Vec<String> = self
                .objects
                .iter()
                .filter(|(_, o)| o.group.as_deref() == Some(id))
                .map(|(k, _)| k.clone())
                .collect();
            m.sort();
            return m;
        }
        vec![id.to_owned()]
    }
}

/// The question of a slide, from the record's `interactions[]` and the slide's built objects,
/// put on `slide` with what it needs (submit triggers, radio triggers, `selected` states).
/// Objects that a drop trigger moves and no question holds become draggable. Called last for
/// the slide, once its objects and triggers are built.
pub(crate) fn slide_question(
    b: &mut Build<'_, '_>,
    slide: &mut Map<String, Value>,
    record: &Value,
) {
    let interactions: Vec<&Value> = list(record.get("interactions"))
        .iter()
        .filter(|i| i.is_object())
        .collect();
    if interactions.len() > 1 {
        b.at.left_out(
            "questions past the first on the slide (a slide has one question)",
            interactions.len() - 1,
        );
    }
    let mut draft = slide.clone();
    let mut items: HashSet<String> = HashSet::new();
    let mut made: Option<(String, bool, usize)> = None;
    if let Some(it) = interactions.first() {
        match question(b, &mut draft, it, &mut items) {
            Ok(m) => made = Some(m),
            Err(why) => {
                draft = slide.clone();
                b.slide_note(format!("The question was not rebuilt: {why}."));
            }
        }
    }
    drags(b, &mut draft, &items);
    // Only errors the slide did not have before count against the question.
    if draft != *slide {
        let baseline = errors(b, slide);
        if fits(b, &draft, &baseline) {
            *slide = draft;
        } else {
            if made.take().is_some() {
                b.slide_note(
                    "The question was not rebuilt: it does not fit CourseCraft's question rules."
                        .to_owned(),
                );
            }
            // The slide without the question, with its draggable objects when those fit.
            let mut d = slide.clone();
            drags(b, &mut d, &HashSet::new());
            if d != *slide && fits(b, &d, &baseline) {
                *slide = d;
            }
        }
    }
    waiting_drops(b, slide);
    if let Some((kind, scored, layers)) = made {
        let s = &mut b.questions;
        if b.bank_plan.in_bank {
            s.bank_questions += 1;
        } else {
            s.scene_questions += 1;
        }
        *s.by_kind.entry(kind.clone()).or_default() += 1;
        if !scored {
            s.not_scored += 1;
        }
        s.feedback_layers += layers;
        if kind == "freeform" && is_choice_type(interactions.first().copied()) {
            s.from_objects += 1;
        }
    }
}

fn is_choice_type(it: Option<&Value>) -> bool {
    matches!(
        it.and_then(|i| i.get("type")).and_then(Value::as_str),
        Some("multiplechoice" | "multipleresponse" | "truefalse")
    )
}

/// Build the question of `it` onto `slide`. `items` receives the drag items and targets it
/// holds. Gives the course kind, whether it is scored and how many feedback layers it links.
fn question(
    b: &mut Build<'_, '_>,
    slide: &mut Map<String, Value>,
    it: &Value,
    items: &mut HashSet<String>,
) -> Result<(String, bool, usize), String> {
    let ty = it.get("type").and_then(Value::as_str).unwrap_or("");
    let parts = |key: &str| -> Result<Vec<Part<'_>>, String> {
        let all = list(it.get(key));
        if all.len() > MAX_CHOICES {
            return Err(format!("it has more than {MAX_CHOICES} {key}"));
        }
        Ok(all
            .iter()
            .filter_map(|c| {
                let id = c.get("id").and_then(Value::as_str)?;
                let text = c
                    .get("lmstext")
                    .and_then(Value::as_str)
                    .map(plain_title)
                    .unwrap_or_default();
                Some(Part {
                    id,
                    text: text.chars().take(MAX_TEXT_CHARS).collect(),
                })
            })
            .collect())
    };
    let choices = parts("choices")?;
    let statements = parts("statements")?;
    let answers: Vec<Answer<'_>> = list(it.get("answers"))
        .iter()
        .take(MAX_ANSWERS)
        .filter(|a| a.is_object())
        .map(|a| Answer {
            correct: a.get("status").and_then(Value::as_str) == Some("correct"),
            points: a
                .get("points")
                .and_then(Value::as_f64)
                .filter(|p| p.is_finite())
                .unwrap_or(0.0),
            statements: list(a.get("evaluate").and_then(|e| e.get("statements"))),
            actions: list(a.get("actions")),
        })
        .collect();
    let survey = it.get("issurvey").and_then(Value::as_bool) == Some(true);
    let ix = Index::of(slide);
    let mut radio = false;
    let mut q = match ty {
        "multiplechoice" | "multipleresponse" | "truefalse" => {
            match from_objects(b, &ix, slide, &choices, &answers, survey)? {
                Some(q) => {
                    radio = ty != "multipleresponse";
                    q
                }
                None => listed(ty, it, &choices, &answers, survey)?,
            }
        }
        "matching" if !statements.is_empty() => {
            match drag_drop(b, &ix, &choices, &statements, &answers)? {
                Some(q) => q,
                None => {
                    let mut q = matching(it, &choices, &statements, &answers)?;
                    let items: Vec<String> = choices
                        .iter()
                        .filter_map(|c| ix.target(b, c.id).map(|(id, _)| id))
                        .collect();
                    if !items.is_empty() {
                        // The player draws the list where the items were; the items go, and
                        // the slide's own text stays the prompt.
                        if let Some(frame) = cover(b, &ix, slide, &items) {
                            q.insert("frame".into(), frame);
                        }
                        for id in &items {
                            start_hidden(slide, id);
                        }
                        q.insert("prompt".into(), json!(""));
                        b.slide_note(
                            "The drag-and-drop question's items are groups or sit on a layer, which CourseCraft cannot drag, so the items are hidden and the player shows a matching list in their place; check its layout."
                                .to_owned(),
                        );
                    }
                    q
                }
            }
        }
        _ => from_objects(b, &ix, slide, &choices, &answers, survey)?.ok_or_else(|| {
            format!(
                "its type ({}) has no CourseCraft match and its answer names no objects on the slide",
                ty.chars().take(40).collect::<String>()
            )
        })?,
    };
    let kind = q
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    if kind == "drag_drop" {
        for d in list(q.get("drag_items")) {
            for k in ["item", "target"] {
                if let Some(id) = d.get(k).and_then(Value::as_str) {
                    items.insert(id.to_owned());
                }
            }
        }
        for t in list(q.get("drop_targets")) {
            if let Some(id) = t.as_str() {
                items.insert(id.to_owned());
            }
        }
    }
    // Points and scoring.
    let points = it
        .get("maxpoints")
        .and_then(Value::as_f64)
        .filter(|p| p.is_finite() && *p >= 0.0)
        .or_else(|| {
            answers
                .iter()
                .filter(|a| a.correct)
                .map(|a| a.points)
                .reduce(f64::max)
        })
        .map(|p| p.clamp(0.0, MAX_POINTS).round() as u32);
    if let Some(p) = points {
        q.insert("points".into(), json!(p));
    }
    if partial_scoring(b)
        && matches!(
            kind.as_str(),
            "multiple_response" | "matching" | "drag_drop"
        )
    {
        q.insert("scoring".into(), json!("partial"));
    }
    // Quiz membership: a quiz that lists slides scores only those.
    let pid = b.at_slide.clone();
    let in_quiz = b.quiz_slides.is_empty()
        || pid
            .as_deref()
            .is_some_and(|p| b.quiz_slides.iter().any(|q| q == p) || b.bank_plan.quiz.contains(p));
    let scored = in_quiz && !survey;
    if !scored {
        q.insert("practice".into(), json!(true));
    }
    let layers = feedback(b, &ix, slide, it, &answers, &mut q);
    // A Submit that starts disabled is enabled by a click on a choice object.
    let mut enablers: Vec<(String, Option<String>)> = Vec::new();
    if kind == "freeform" {
        for c in &choices {
            if let Some(t) = ix.target(b, c.id)
                && !enablers.contains(&t)
            {
                enablers.push(t);
            }
        }
    }
    // Submit first, so the radio helpers can never take its room under the trigger limit.
    let mut refused = submits(b, slide, it, &enablers);
    if radio {
        refused += radios(b, &ix, slide, &choices);
    }
    if refused > 0 {
        b.slide_note(format!(
            "{refused} question triggers were left out: the slide is past the limit of 2,000 triggers."
        ));
    }
    slide.insert("question".into(), Value::Object(q));
    Ok((kind, scored, layers))
}

/// Whether the quiz scores partly right answers (`scoretype: partial`).
fn partial_scoring(b: &Build<'_, '_>) -> bool {
    list(b.published.data.get("quizzes"))
        .first()
        .and_then(|q| q.get("scoretype"))
        .and_then(Value::as_str)
        == Some("partial")
}

/// A choice question whose choices (and the choices its answers name) are objects on the
/// slide: `freeform`, graded by their `selected` state. `None` when a choice is not an object
/// on the slide. Objects that have no `selected` state get an empty one, so a click selects
/// them.
fn from_objects(
    b: &Build<'_, '_>,
    ix: &Index,
    slide: &mut Map<String, Value>,
    choices: &[Part<'_>],
    answers: &[Answer<'_>],
    survey: bool,
) -> Result<Option<Map<String, Value>>, String> {
    let mut targets: Vec<String> = Vec::new();
    for c in choices {
        let Some((id, _)) = ix.target(b, c.id) else {
            return Ok(None);
        };
        if !targets.contains(&id) {
            targets.push(id);
        }
    }
    let mut sets: Vec<Vec<String>> = Vec::new();
    for a in answers.iter().filter(|a| a.correct) {
        let mut set = Vec::new();
        for st in a.statements {
            if st.get("kind").and_then(Value::as_str) != Some("equals") {
                continue;
            }
            let Some(raw) = st.get("choiceid").and_then(Value::as_str) else {
                continue;
            };
            let Some((id, _)) = ix.target(b, raw) else {
                return Ok(None);
            };
            if !targets.contains(&id) {
                if targets.len() >= MAX_CHOICES {
                    return Err(format!("it has more than {MAX_CHOICES} choices"));
                }
                targets.push(id.clone());
            }
            set.push(id);
        }
        if !set.is_empty() {
            sets.push(set);
        }
    }
    if targets.is_empty() {
        return Ok(None);
    }
    let selected = |id: &str, is: bool| json!({ "object_state": { "object": id, "state": "selected", "is": is } });
    let correct_when = if sets.is_empty() {
        if !survey {
            return Err("it has no correct answer".to_owned());
        }
        any(targets.iter().map(|t| selected(t, true)).collect())
    } else {
        any(sets
            .iter()
            .map(|set| {
                all(targets
                    .iter()
                    .map(|t| selected(t, set.contains(t)))
                    .collect())
            })
            .collect())
    };
    if conditions::size(&correct_when, MAX_CONDITION_NODES + 1) > MAX_CONDITION_NODES {
        return Err("its correct answers are too large to grade".to_owned());
    }
    // A click selects an object only when it defines `selected`.
    let mut need: Vec<String> = Vec::new();
    for t in &targets {
        let members = ix.members(t);
        let has = members.iter().any(|m| {
            ix.objects
                .get(m)
                .is_some_and(|o| o.states.contains("selected"))
        });
        if !has {
            need.extend(members);
        }
    }
    for id in need {
        add_state(slide, &id, "selected");
    }
    let mut q = Map::new();
    q.insert("kind".into(), json!("freeform"));
    q.insert("prompt".into(), json!(""));
    q.insert("choices".into(), json!([]));
    q.insert("correct_when".into(), correct_when);
    Ok(Some(q))
}

fn all(mut terms: Vec<Value>) -> Value {
    if terms.len() == 1 {
        return terms.swap_remove(0);
    }
    json!({ "all": terms })
}

fn any(mut terms: Vec<Value>) -> Value {
    if terms.len() == 1 {
        return terms.swap_remove(0);
    }
    json!({ "any": terms })
}

/// Give the object `id` (base or layer) an empty state `name`, within the state limit.
fn add_state(slide: &mut Map<String, Value>, id: &str, name: &str) {
    let mut lists: Vec<&mut Value> = Vec::new();
    for (key, v) in slide.iter_mut() {
        match (key.as_str(), v) {
            ("objects", o) => lists.push(o),
            ("layers", Value::Array(layers)) => {
                for l in layers.iter_mut() {
                    if let Some(o) = l.get_mut("objects") {
                        lists.push(o);
                    }
                }
            }
            _ => {}
        }
    }
    for objects in lists {
        let Some(objects) = objects.as_array_mut() else {
            continue;
        };
        for o in objects.iter_mut() {
            if o.get("id").and_then(Value::as_str) != Some(id) {
                continue;
            }
            let Some(m) = o.as_object_mut() else { return };
            let states = m
                .entry("states")
                .or_insert_with(|| Value::Array(Vec::new()));
            if let Value::Array(states) = states
                && states.len() < MAX_STATES
                && !states.iter().any(|s| s.get("name") == Some(&json!(name)))
            {
                states.push(json!({ "name": name }));
            }
            return;
        }
    }
}

/// A choice question whose choices are not objects on the slide: the player draws its rows.
fn listed(
    ty: &str,
    it: &Value,
    choices: &[Part<'_>],
    answers: &[Answer<'_>],
    survey: bool,
) -> Result<Map<String, Value>, String> {
    if choices.len() > MAX_ROWS {
        return Err(format!("it has more than {MAX_ROWS} choices"));
    }
    let named = |a: &Answer<'_>, id: &str| {
        a.statements.iter().any(|s| {
            s.get("kind").and_then(Value::as_str) == Some("equals")
                && s.get("choiceid")
                    .and_then(Value::as_str)
                    .and_then(|r| r.rsplit('.').next())
                    == Some(id)
        })
    };
    let rows: Vec<Value> = choices
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let correct = answers.iter().any(|a| a.correct && named(a, c.id));
            let text = if c.text.trim().is_empty() {
                format!("Choice {}", i + 1)
            } else {
                c.text.clone()
            };
            json!({ "id": format!("c{}", i + 1), "text": text, "correct": correct })
        })
        .collect();
    let mut rows = rows;
    let correct = rows.iter().filter(|c| c["correct"] == json!(true)).count();
    if survey && correct == 0 && rows.len() >= 2 {
        // A survey has no right answer: a pick-one scale is `likert`, anything else counts
        // every choice as right. Either way it is not scored (`practice`).
        if ty != "multipleresponse" && rows.len() <= 11 {
            for r in rows.iter_mut() {
                if let Some(m) = r.as_object_mut() {
                    m.remove("correct");
                }
            }
            let mut q = Map::new();
            q.insert("kind".into(), json!("likert"));
            q.insert("prompt".into(), json!(prompt(it)));
            q.insert("choices".into(), Value::Array(rows));
            return Ok(q);
        }
        for r in rows.iter_mut() {
            r["correct"] = json!(true);
        }
        let mut q = Map::new();
        q.insert("kind".into(), json!("multiple_response"));
        q.insert("prompt".into(), json!(prompt(it)));
        q.insert("choices".into(), Value::Array(rows));
        return Ok(q);
    }
    if rows.len() < 2 || correct == 0 {
        return Err("it has no correct choice among two or more".to_owned());
    }
    let kind = match ty {
        "truefalse" if rows.len() == 2 && correct == 1 => "true_false",
        "multipleresponse" => "multiple_response",
        _ if correct > 1 => "multiple_response",
        _ => "multiple_choice",
    };
    let mut q = Map::new();
    q.insert("kind".into(), json!(kind));
    q.insert("prompt".into(), json!(prompt(it)));
    q.insert("choices".into(), Value::Array(rows));
    Ok(q)
}

fn prompt(it: &Value) -> String {
    it.get("lmstext")
        .and_then(Value::as_str)
        .map(plain_title)
        .unwrap_or_default()
        .chars()
        .take(MAX_TEXT_CHARS)
        .collect()
}

/// The correct pairs `(choice id, statement id)` of a matching question, bare published ids.
fn pairs<'v>(answers: &[Answer<'v>]) -> Vec<(&'v str, &'v str)> {
    let mut out = Vec::new();
    for a in answers.iter().filter(|a| a.correct) {
        for s in a.statements {
            if s.get("kind").and_then(Value::as_str) != Some("pair") {
                continue;
            }
            let id = |k: &str| {
                s.get(k)
                    .and_then(Value::as_str)
                    .and_then(|r| r.rsplit('.').next())
            };
            if let (Some(c), Some(t)) = (id("choiceid"), id("statementid")) {
                out.push((c, t));
            }
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

/// A matching question whose choices and statements are base-layer objects: `drag_drop`.
/// `None` when any is not.
fn drag_drop(
    b: &Build<'_, '_>,
    ix: &Index,
    choices: &[Part<'_>],
    statements: &[Part<'_>],
    answers: &[Answer<'_>],
) -> Result<Option<Map<String, Value>>, String> {
    let mut targets: Vec<String> = Vec::new();
    for s in statements {
        let Some(id) = ix.base_object(b, s.id) else {
            return Ok(None);
        };
        if !targets.contains(&id) {
            targets.push(id);
        }
    }
    for c in choices {
        if ix.base_object(b, c.id).is_none() {
            return Ok(None);
        }
    }
    let mut items: Vec<Value> = Vec::new();
    let mut item_ids: Vec<String> = Vec::new();
    for (c, s) in pairs(answers) {
        let (Some(item), Some(target)) = (ix.base_object(b, c), ix.base_object(b, s)) else {
            return Ok(None);
        };
        if item == target || item_ids.contains(&item) {
            continue;
        }
        if !targets.contains(&target) {
            targets.push(target.clone());
        }
        items.push(json!({ "item": item, "target": target }));
        item_ids.push(item);
    }
    if items.is_empty() {
        return Err("it has no correct pairs".to_owned());
    }
    // A choice no correct pair names is a distractor: it belongs on no target.
    for c in choices {
        if let Some(item) = ix.base_object(b, c.id)
            && !item_ids.contains(&item)
        {
            items.push(json!({ "item": item }));
            item_ids.push(item);
        }
    }
    if targets.iter().any(|t| item_ids.contains(t)) {
        return Ok(None);
    }
    if items.len() > MAX_ROWS || targets.len() > MAX_ROWS {
        return Err(format!("it has more than {MAX_ROWS} drag items or targets"));
    }
    let published = published_objects(b);
    let dd = |id: &str| {
        b.at.sources
            .get(id)
            .and_then(|p| published.get(p.rsplit('.').next().unwrap_or(p)).copied())
            .and_then(|o| o.get("dragdrop"))
    };
    let mut q = Map::new();
    q.insert("kind".into(), json!("drag_drop"));
    q.insert("prompt".into(), json!(""));
    q.insert("choices".into(), json!([]));
    q.insert("drag_items".into(), Value::Array(items));
    q.insert("drop_targets".into(), json!(targets));
    if item_ids.iter().any(|i| {
        dd(i)
            .and_then(|d| d.get("droptype"))
            .and_then(Value::as_str)
            .is_some_and(|t| t != "snap")
    }) {
        q.insert("snap_to_center".into(), json!(false));
    }
    if targets.iter().any(|t| {
        dd(t)
            .and_then(|d| d.get("multidrop"))
            .and_then(Value::as_bool)
            == Some(true)
    }) {
        q.insert("one_per_target".into(), json!(false));
    }
    Ok(Some(q))
}

/// The published objects of the slide being built, by bare id.
fn published_objects<'v>(b: &Build<'v, '_>) -> HashMap<&'v str, &'v Value> {
    let mut out = HashMap::new();
    if let Some(file) = b.at_file {
        for l in list(file.get("slideLayers")) {
            index_objects(list(l.get("objects")), &mut out, 0);
        }
    }
    out
}

fn index_objects<'v>(objects: &'v [Value], out: &mut HashMap<&'v str, &'v Value>, depth: usize) {
    if depth > 32 {
        return;
    }
    for o in objects {
        if let Some(id) = o.get("id").and_then(Value::as_str) {
            out.entry(id).or_insert(o);
        }
        index_objects(list(o.get("objects")), out, depth + 1);
    }
}

/// A matching question the player draws: one pair per correct `pair`, texts from `lmstext`.
fn matching(
    it: &Value,
    choices: &[Part<'_>],
    statements: &[Part<'_>],
    answers: &[Answer<'_>],
) -> Result<Map<String, Value>, String> {
    let text = |parts: &[Part<'_>], id: &str| {
        parts
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.text.trim().to_owned())
            .filter(|t| !t.is_empty())
    };
    let mut rows = Vec::new();
    for (c, s) in pairs(answers) {
        let n = rows.len() + 1;
        rows.push(json!({
            "id": format!("p{n}"),
            "left": text(choices, c).unwrap_or_else(|| format!("Item {n}")),
            "right": text(statements, s).unwrap_or_else(|| format!("Match {n}")),
        }));
    }
    if !(2..=MAX_ROWS).contains(&rows.len()) {
        return Err(format!(
            "a matching question needs 2 to {MAX_ROWS} correct pairs"
        ));
    }
    let mut q = Map::new();
    q.insert("kind".into(), json!("matching"));
    q.insert("prompt".into(), json!(prompt(it)));
    q.insert("choices".into(), json!([]));
    q.insert("pairs".into(), Value::Array(rows));
    Ok(q)
}

// ------------------------------------------------------------------ feedback and attempts

/// A layer an answer's actions show, and under which attempt test.
struct Shown {
    layer: String,
    /// `Some(true)`: shown below the attempt limit; `Some(false)`: from it on.
    below: Option<bool>,
    never: bool,
}

/// Read the answers' feedback layers and attempt limit into `q`; set how the layers hide the
/// others. Gives how many layers were linked.
fn feedback(
    b: &mut Build<'_, '_>,
    ix: &Index,
    slide: &mut Map<String, Value>,
    it: &Value,
    answers: &[Answer<'_>],
    q: &mut Map<String, Value>,
) -> usize {
    let iid = it.get("id").and_then(Value::as_str).unwrap_or("");
    let mut limit: Option<f64> = None;
    let mut correct: Vec<Shown> = Vec::new();
    let mut wrong: Vec<Vec<Shown>> = Vec::new();
    for a in answers {
        let mut shown = Vec::new();
        let mut budget = MAX_FEEDBACK_ACTIONS;
        scan(
            b,
            ix,
            iid,
            a.actions,
            None,
            0,
            &mut budget,
            &mut shown,
            &mut limit,
            a.correct,
        );
        if a.correct {
            correct.extend(shown);
        } else if !shown.is_empty() {
            wrong.push(shown);
        }
    }
    let attempts = match limit {
        Some(n) if n >= UNLIMITED => 0,
        Some(n) => n.clamp(1.0, UNLIMITED - 1.0) as u32,
        None => 1,
    };
    q.insert("attempts".into(), json!(attempts));
    let mut linked: Vec<(String, bool)> = Vec::new();
    if let Some(s) = correct.first() {
        q.insert("correct_layer".into(), json!(s.layer));
        linked.push((s.layer.clone(), s.never));
    }
    if let Some(first) = wrong.first() {
        let below = first.iter().find(|s| s.below == Some(true));
        let from = first.iter().find(|s| s.below != Some(true));
        match (below, from) {
            (Some(t), Some(f)) if t.layer != f.layer => {
                q.insert("try_again_layer".into(), json!(t.layer));
                q.insert("incorrect_layer".into(), json!(f.layer));
                linked.push((t.layer.clone(), t.never));
                linked.push((f.layer.clone(), f.never));
            }
            (_, Some(s)) | (Some(s), None) => {
                q.insert("incorrect_layer".into(), json!(s.layer));
                linked.push((s.layer.clone(), s.never));
            }
            (None, None) => {}
        }
        let layers = |v: &Vec<Shown>| v.iter().map(|s| s.layer.clone()).collect::<Vec<_>>();
        if wrong.iter().any(|w| layers(w) != layers(first)) {
            b.slide_note(
                "The question shows a different feedback layer for each wrong answer; the rebuilt question shows the first answer's layers for every wrong answer."
                    .to_owned(),
            );
        }
    }
    hide_others(slide, &linked);
    let mut distinct: Vec<&str> = linked.iter().map(|(l, _)| l.as_str()).collect();
    distinct.sort_unstable();
    distinct.dedup();
    distinct.len()
}

/// Walk an answer's actions for `show_slidelayer`, noting the `$AttemptCount` test above it.
#[allow(clippy::too_many_arguments)]
fn scan(
    b: &Build<'_, '_>,
    ix: &Index,
    iid: &str,
    actions: &[Value],
    below: Option<bool>,
    depth: usize,
    budget: &mut usize,
    out: &mut Vec<Shown>,
    limit: &mut Option<f64>,
    correct: bool,
) {
    if depth > MAX_FEEDBACK_DEPTH {
        return;
    }
    for a in actions {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        match a.get("kind").and_then(Value::as_str).unwrap_or("") {
            "show_slidelayer" => {
                let Some(r) = a
                    .get("objRef")
                    .and_then(|r| r.get("value"))
                    .and_then(Value::as_str)
                else {
                    continue;
                };
                let Some(id) = r.rsplit('.').next().and_then(|l| b.at.ids.get(l)) else {
                    continue;
                };
                if ix.layers.contains(id) {
                    out.push(Shown {
                        layer: id.clone(),
                        below,
                        never: a.get("hideOthers").and_then(Value::as_str) == Some("never"),
                    });
                }
            }
            "if_action" => {
                let st = a.get("condition").and_then(|c| c.get("statement"));
                let test = st.and_then(|s| attempt_test(s, iid));
                if let Some((op, n)) = test {
                    // The limit: `lt n`/`gte n` say n attempts; `lte n`/`gt n` (the same test as
                    // `lt n+1`/`gte n+1`) say n + 1.
                    let at = match op {
                        "gt" | "lte" => n + 1.0,
                        _ => n,
                    };
                    if !correct || limit.is_none() {
                        *limit = Some(at);
                    }
                }
                let (then_below, else_below) = match test.map(|(op, _)| op) {
                    Some("lt" | "lte") => (Some(true), Some(false)),
                    Some("gt" | "gte") => (Some(false), Some(true)),
                    _ => (below, below),
                };
                scan(
                    b,
                    ix,
                    iid,
                    list(a.get("thenActions")),
                    then_below,
                    depth + 1,
                    budget,
                    out,
                    limit,
                    correct,
                );
                scan(
                    b,
                    ix,
                    iid,
                    list(a.get("elseActions")),
                    else_below,
                    depth + 1,
                    budget,
                    out,
                    limit,
                    correct,
                );
            }
            _ => {}
        }
    }
}

/// `<iid>.$AttemptCount <op> <n>`: the operator and the number.
fn attempt_test<'v>(st: &'v Value, iid: &str) -> Option<(&'v str, f64)> {
    if st.get("kind").and_then(Value::as_str) != Some("compare") {
        return None;
    }
    let a = st.get("valuea").and_then(Value::as_str)?;
    let (who, prop) = a.rsplit_once('.')?;
    if prop != "$AttemptCount" || who.rsplit('.').next() != Some(iid) {
        return None;
    }
    let n = st
        .get("valueb")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())?;
    let op = st.get("operator").and_then(Value::as_str)?;
    matches!(op, "lt" | "lte" | "gt" | "gte").then_some((op, n))
}

/// A layer shown only with `hideOthers: never` keeps the other layers up; one shown otherwise
/// (by the question or a trigger) hides them.
fn hide_others(slide: &mut Map<String, Value>, linked: &[(String, bool)]) {
    let mut by_layer: HashMap<&str, (bool, bool)> = HashMap::new();
    for (l, never) in linked {
        let e = by_layer.entry(l.as_str()).or_default();
        if *never {
            e.0 = true;
        } else {
            e.1 = true;
        }
    }
    let shown_by_trigger = |slide: &Map<String, Value>, layer: &str| {
        let mut all = list(slide.get("triggers")).iter().collect::<Vec<_>>();
        for l in list(slide.get("layers")) {
            all.extend(list(l.get("triggers")));
        }
        all.iter().any(|t| {
            t["action"]["action"] == json!("show_layer") && t["action"]["layer"] == json!(layer)
        })
    };
    let Some(Value::Array(layers)) = slide.get("layers").cloned() else {
        return;
    };
    let mut layers = layers;
    for l in layers.iter_mut() {
        let Some(id) = l.get("id").and_then(Value::as_str).map(str::to_owned) else {
            continue;
        };
        let Some((never, other)) = by_layer.get(id.as_str()).copied() else {
            continue;
        };
        let kept_up = l.get("hide_other_layers") == Some(&json!(false));
        let Some(m) = l.as_object_mut() else { continue };
        if other && kept_up {
            m.remove("hide_other_layers");
        } else if never && !other && !kept_up && !shown_by_trigger(slide, &id) {
            m.insert("hide_other_layers".into(), json!(false));
        }
    }
    slide.insert("layers".into(), Value::Array(layers));
}

// ------------------------------------------------------------------ triggers

/// `submit_question` where Storyline evaluated the question: a click on the object, or the
/// slide's `submit` event (the player's Submit button, which the slide then shows).
///
/// Storyline keeps Submit disabled until a choice is picked. A Submit object that starts
/// `disabled` becomes `normal` on a click on any of `enablers` (choice objects with their
/// layer), or starts enabled when the question has none.
fn submits(
    b: &mut Build<'_, '_>,
    slide: &mut Map<String, Value>,
    it: &Value,
    enablers: &[(String, Option<String>)],
) -> usize {
    let mut refused = 0usize;
    let iid = it.get("id").and_then(Value::as_str).unwrap_or("");
    let mut seen: HashSet<(Option<String>, Option<String>)> = HashSet::new();
    let evals: Vec<(Option<String>, Option<String>)> =
        b.at.trig
            .evaluations
            .iter()
            .filter(|e| e.interaction == iid)
            .map(|e| (e.object.clone(), e.layer.clone()))
            .filter(|k| seen.insert(k.clone()))
            .collect();
    let mut player = false;
    for (object, layer) in evals {
        let when = match &object {
            Some(o) => json!({ "event": "click", "object": o }),
            None => {
                player = true;
                json!({ "event": "submit" })
            }
        };
        let t = json!({ "action": { "action": "submit_question" }, "when": when });
        refused += usize::from(!push_trigger(slide, layer.as_deref(), t));
        let Some(o) = object.filter(|o| starts_disabled(slide, o)) else {
            continue;
        };
        if enablers.is_empty() {
            enable(slide, &o);
            continue;
        }
        for (c, l) in enablers {
            let t = json!({
                "action": { "action": "change_state", "object": o, "state": "normal" },
                "when": { "event": "click", "object": c },
                "condition": { "object_state": { "object": o, "state": "disabled", "is": true } },
            });
            refused += usize::from(!push_trigger(slide, l.as_deref(), t));
        }
    }
    if player {
        let settings = slide.entry("player").or_insert_with(|| json!({}));
        if let Some(settings) = settings.as_object_mut() {
            settings.insert("show_submit".into(), json!(true));
        }
    }
    refused
}

/// The part of the slide the objects (or interactive groups' members) `ids` cover, clamped to
/// the slide: `{x, y, w, h}`.
fn cover(
    b: &Build<'_, '_>,
    ix: &Index,
    slide: &mut Map<String, Value>,
    ids: &[String],
) -> Option<Value> {
    let members: HashSet<String> = ids.iter().flat_map(|id| ix.members(id)).collect();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for r in records_mut(slide) {
        let Some(id) = r.get("id").and_then(Value::as_str) else {
            continue;
        };
        if !members.contains(id) {
            continue;
        }
        let f = &r["frame"];
        let n = |k: &str| f.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
        let (Some(x), Some(y), Some(w), Some(h)) = (n("x"), n("y"), n("w"), n("h")) else {
            continue;
        };
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x + w);
        y1 = y1.max(y + h);
    }
    let (sw, sh) = (f64::from(b.size.w), f64::from(b.size.h));
    let (x0, y0) = (x0.clamp(0.0, sw), y0.clamp(0.0, sh));
    let (x1, y1) = (x1.clamp(0.0, sw), y1.clamp(0.0, sh));
    (x1 - x0 >= 1.0 && y1 - y0 >= 1.0)
        .then(|| json!({ "x": x0, "y": y0, "w": x1 - x0, "h": y1 - y0 }))
}

/// Start the object or group record `id` hidden.
fn start_hidden(slide: &mut Map<String, Value>, id: &str) {
    for r in records_mut(slide) {
        if r.get("id").and_then(Value::as_str) == Some(id)
            && let Some(m) = r.as_object_mut()
        {
            m.insert("initial_state".into(), json!("hidden"));
        }
    }
}

/// Every object and group record of the slide (base and layers), mutably.
fn records_mut(slide: &mut Map<String, Value>) -> Vec<&mut Value> {
    let mut out: Vec<&mut Value> = Vec::new();
    for (key, v) in slide.iter_mut() {
        match (key.as_str(), v) {
            ("objects" | "groups", Value::Array(items)) => out.extend(items.iter_mut()),
            ("layers", Value::Array(layers)) => {
                for l in layers.iter_mut() {
                    let Some(m) = l.as_object_mut() else { continue };
                    for (k, v) in m.iter_mut() {
                        if let ("objects" | "groups", Value::Array(items)) = (k.as_str(), v) {
                            out.extend(items.iter_mut());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Whether the object or group record `id` starts `disabled`.
fn starts_disabled(slide: &mut Map<String, Value>, id: &str) -> bool {
    records_mut(slide).into_iter().any(|r| {
        r.get("id").and_then(Value::as_str) == Some(id)
            && r.get("initial_state").and_then(Value::as_str) == Some("disabled")
    })
}

/// Make the object or group record `id` start in its normal state.
fn enable(slide: &mut Map<String, Value>, id: &str) {
    for r in records_mut(slide) {
        if r.get("id").and_then(Value::as_str) == Some(id)
            && let Some(m) = r.as_object_mut()
        {
            m.remove("initial_state");
        }
    }
}

/// A pick-one question's choices act as radio buttons: a click on one clears the others of
/// its `radioGroup` that are selected, and a click on the selected one keeps it selected. A
/// click selects the choice first; on a click of the selected one, the built-in click turns it
/// back to normal and a `state_changes` trigger selects it again when no other choice of the
/// group is selected. At most [`MAX_RADIOS_PER_SET`] choices of a group
/// get these triggers. Gives how many triggers the slide limit refused.
fn radios(
    b: &Build<'_, '_>,
    ix: &Index,
    slide: &mut Map<String, Value>,
    choices: &[Part<'_>],
) -> usize {
    let published = published_objects(b);
    let mut groups: BTreeMap<String, Vec<(String, Option<String>)>> = BTreeMap::new();
    for c in choices {
        let Some((id, layer)) = ix.target(b, c.id) else {
            continue;
        };
        let bare = c.id.strip_prefix("choice_").unwrap_or(c.id);
        let group = published
            .get(bare)
            .and_then(|o| o.get("radioGroup"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let members = groups.entry(group).or_default();
        if !members.iter().any(|(m, _)| m == &id) && members.len() < MAX_RADIOS_PER_SET {
            members.push((id, layer));
        }
    }
    let mut refused = 0usize;
    let selected = |o: &str, is: bool| json!({ "object_state": { "object": o, "state": "selected", "is": is } });
    for members in groups.values().filter(|m| m.len() > 1) {
        for (a, layer) in members {
            // Select the clicked choice first, so the cleared ones see it selected (and the
            // built-in click, seeing a change, leaves it alone).
            let t = json!({
                "action": { "action": "change_state", "object": a, "state": "selected" },
                "when": { "event": "click", "object": a },
                "condition": selected(a, false),
            });
            refused += usize::from(!push_trigger(slide, layer.as_deref(), t));
            for (other, _) in members {
                if other == a {
                    continue;
                }
                let t = json!({
                    "action": { "action": "change_state", "object": other, "state": "normal" },
                    "when": { "event": "click", "object": a },
                    "condition": selected(other, true),
                });
                refused += usize::from(!push_trigger(slide, layer.as_deref(), t));
            }
            let none_other: Vec<Value> = members
                .iter()
                .filter(|(o, _)| o != a)
                .map(|(o, _)| selected(o, false))
                .collect();
            let t = json!({
                "action": { "action": "change_state", "object": a, "state": "selected" },
                "when": { "event": "state_changes", "object": a, "to": "normal" },
                "condition": all(none_other),
            });
            refused += usize::from(!push_trigger(slide, layer.as_deref(), t));
        }
    }
    refused
}

/// Add trigger `t` to the base layer or to `layer`, within the slide's trigger limit. `false`
/// when it was not added.
fn push_trigger(slide: &mut Map<String, Value>, layer: Option<&str>, t: Value) -> bool {
    if serde_json::from_value::<coursecraft_course::Trigger>(t.clone()).is_err() {
        return false;
    }
    let mut count = list(slide.get("triggers")).len();
    for l in list(slide.get("layers")) {
        count += list(l.get("triggers")).len();
    }
    if count >= MAX_TRIGGERS_PER_SLIDE {
        return false;
    }
    let target = match layer {
        None => Some(slide),
        Some(id) => slide
            .get_mut("layers")
            .and_then(Value::as_array_mut)
            .and_then(|ls| {
                ls.iter_mut()
                    .find(|l| l.get("id").and_then(Value::as_str) == Some(id))
            })
            .and_then(Value::as_object_mut),
    };
    if let Some(m) = target {
        let list = m
            .entry("triggers")
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(list) = list {
            list.push(t);
            return true;
        }
    }
    false
}

// ------------------------------------------------------------------ draggable objects

/// Objects a drop trigger moves (`b.at.trig.drops`) and that no question holds become
/// draggable onto their targets, with the snap and return of their `dragdrop`.
fn drags(b: &Build<'_, '_>, slide: &mut Map<String, Value>, question: &HashSet<String>) {
    let ix = Index::of(slide);
    let mut targets: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (dragged, target) in &b.at.trig.drops {
        if question.contains(dragged) || question.contains(target) {
            continue;
        }
        let ok = |id: &str| ix.objects.get(id).is_some_and(|o| o.group.is_none());
        if !ok(dragged) || !ix.objects.contains_key(target) || dragged == target {
            continue;
        }
        let list = targets.entry(dragged.clone()).or_default();
        if !list.contains(target) {
            list.push(target.clone());
        }
    }
    if targets.is_empty() {
        return;
    }
    let published = published_objects(b);
    let apply = |objects: &mut Value| {
        let Some(objects) = objects.as_array_mut() else {
            return;
        };
        for o in objects.iter_mut() {
            let Some(id) = o.get("id").and_then(Value::as_str).map(str::to_owned) else {
                continue;
            };
            let Some(list) = targets.get(&id) else {
                continue;
            };
            let dd =
                b.at.sources
                    .get(&id)
                    .and_then(|p| published.get(p.rsplit('.').next().unwrap_or(p)).copied())
                    .and_then(|p| p.get("dragdrop"));
            let mut spec = Map::new();
            spec.insert("targets".into(), json!(list));
            if dd
                .and_then(|d| d.get("droptype"))
                .and_then(Value::as_str)
                .is_some_and(|t| t != "snap")
            {
                spec.insert("snap".into(), json!(false));
            }
            if dd
                .and_then(|d| d.get("dragreturn"))
                .and_then(Value::as_bool)
                == Some(false)
            {
                spec.insert("return_on_miss".into(), json!(false));
            }
            if let Some(m) = o.as_object_mut() {
                m.insert("drag".into(), Value::Object(spec));
            }
        }
    };
    if let Some(o) = slide.get_mut("objects") {
        apply(o);
    }
    if let Some(Value::Array(layers)) = slide.get_mut("layers") {
        for l in layers.iter_mut() {
            if let Some(o) = l.get_mut("objects") {
                apply(o);
            }
        }
    }
}

/// One note for the `dropped_on` triggers whose object is neither draggable nor a drag item of
/// the slide's question, so they never fire.
fn waiting_drops(b: &mut Build<'_, '_>, slide: &Map<String, Value>) {
    let mut movable: HashSet<&str> = HashSet::new();
    let mut objects: Vec<&Value> = list(slide.get("objects")).iter().collect();
    for l in list(slide.get("layers")) {
        objects.extend(list(l.get("objects")));
    }
    for o in objects {
        if o.get("drag").is_some()
            && let Some(id) = o.get("id").and_then(Value::as_str)
        {
            movable.insert(id);
        }
    }
    if let Some(q) = slide.get("question") {
        for d in list(q.get("drag_items")) {
            if let Some(id) = d.get("item").and_then(Value::as_str) {
                movable.insert(id);
            }
        }
    }
    let mut all: Vec<&Value> = list(slide.get("triggers")).iter().collect();
    for l in list(slide.get("layers")) {
        all.extend(list(l.get("triggers")));
    }
    let waiting = all
        .iter()
        .filter(|t| t["when"]["event"] == json!("dropped_on"))
        .filter(|t| {
            t["when"]["object"]
                .as_str()
                .is_none_or(|o| !movable.contains(o))
        })
        .count();
    if waiting > 0 {
        b.slide_note(format!(
            "{waiting} drop triggers are on objects that could not be made draggable, so they never run."
        ));
    }
}

// ------------------------------------------------------------------ the check

/// Whether `slide` has no validation error that `baseline` (the slide before the question)
/// does not have.
fn fits(b: &Build<'_, '_>, slide: &Map<String, Value>, baseline: &Option<HashSet<String>>) -> bool {
    match (errors(b, slide), baseline) {
        (Some(now), Some(before)) => now.is_subset(before),
        (Some(now), None) => now.is_empty(),
        (None, _) => false,
    }
}

/// The validation errors of `slide` checked on its own, without its triggers (they may name
/// other slides and course variables), as `path: message`. `None` when it does not load.
fn errors(b: &Build<'_, '_>, slide: &Map<String, Value>) -> Option<HashSet<String>> {
    let mut s = slide.clone();
    s.remove("triggers");
    if let Some(Value::Array(layers)) = s.get_mut("layers") {
        for l in layers.iter_mut() {
            if let Some(m) = l.as_object_mut() {
                m.remove("triggers");
            }
        }
    }
    let id = s
        .get("id")
        .and_then(Value::as_str)
        .filter(|i| valid_id(i))
        .unwrap_or("check")
        .to_owned();
    s.insert("id".into(), json!(id));
    let doc = json!({
        "schema_version": 1,
        "id": "check",
        "title": "check",
        "slide_size": { "w": b.size.w, "h": b.size.h },
        "scenes": [{ "id": "check", "title": "check", "slides": [Value::Object(s)] }],
    });
    let course = coursecraft_course::Course::from_json(&doc.to_string()).ok()?;
    Some(
        course
            .validate()
            .into_iter()
            .filter(|i| i.severity == coursecraft_course::Severity::Error)
            .map(|i| format!("{}: {}", i.path, i.message))
            .collect(),
    )
}
