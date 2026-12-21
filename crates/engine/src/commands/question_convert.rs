//! `question.convert_slide`: turn an ordinary slide's own objects into a graded question.
//!
//! The slide keeps every object where it is, with its frame, style, id and triggers. The
//! command only adds the question that points at them (and, unless asked not to, the
//! Correct and Incorrect feedback layers and a Submit button, as `question.insert` does).
//! Everything is checked before anything changes, and the whole conversion is one undo step.

use std::collections::BTreeMap;

use coursecraft_course::{
    Choice, Condition, Course, DragItem, Event, FeedbackKind, Object, ObjectKind, Question,
    QuestionKind, Slide, scaffold,
};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use super::question::{
    add_feedback_layers, add_submit_button, default_multiple_choice_question,
    freeform_default_condition,
};
use super::{bad, keep_valid, opt, req, slide_mut, text};
use crate::{EngineError, Result, Session};

const C: &str = "question.convert_slide";

/// The most ids any one list may carry. Longer lists are refused before they are read.
const MAX_LIST: usize = 50;
/// The most answers of a pick-one or pick-many question, drag items or drop targets.
const MAX_ANSWERS: usize = 20;
/// The longest text a converted answer or prompt takes from its object.
const MAX_TEXT_CHARS: usize = 200;

/// What the slide becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ConvertType {
    /// Multiple choice: one answer object is correct.
    PickOne,
    /// Multiple response: one or more answer objects are correct.
    PickMany,
    /// Drag and drop: each drag item has its own drop target.
    DragDrop,
    /// Hotspot: the learner clicks regions of a picture.
    Hotspot,
    /// Custom question graded by a text entry's variable.
    TextEntry,
    /// Custom question graded by a condition the author edits.
    Custom,
}

/// One drag item and the target it belongs on.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct DragPair {
    item: String,
    target: String,
}

/// Where the slide's objects may be used and what each one is for. A second use of one
/// object is refused.
#[derive(Default)]
struct Roles(BTreeMap<String, &'static str>);

impl Roles {
    fn claim(&mut self, id: &str, role: &'static str) -> Result<()> {
        match self.0.insert(id.to_owned(), role) {
            None => Ok(()),
            Some(first) if first == role => Err(bad(
                C,
                format!("object {id:?} is listed twice as {role}; each object can be used once"),
            )),
            Some(first) => Err(bad(
                C,
                format!(
                    "object {id:?} is used as {first} and as {role}; each object can be used once"
                ),
            )),
        }
    }
}

fn list_param(p: &Json, key: &str) -> Result<Option<Vec<String>>> {
    let list: Option<Vec<String>> = opt(C, p, key)?;
    if let Some(list) = &list
        && list.len() > MAX_LIST
    {
        return Err(bad(C, format!("`{key}` has more than {MAX_LIST} entries")));
    }
    Ok(list)
}

/// A base-layer object a converted question may use. A missing object, one on a layer and a
/// master placeholder are each refused with their own message.
fn pick<'a>(slide: &'a Slide, id: &str, what: &str) -> Result<&'a Object> {
    match slide.object(id) {
        None => Err(EngineError::NotFound(format!(
            "{what} {id:?} is not on slide {:?}",
            slide.id
        ))),
        Some((_, Some(layer))) => Err(EngineError::Invalid(format!(
            "{what} {id:?} is on layer {layer:?}; only base-layer objects can be used"
        ))),
        Some((object, None)) if object.is_placeholder() => Err(EngineError::Invalid(format!(
            "{what} {id:?} is a master placeholder that no learner sees"
        ))),
        Some((object, None)) => Ok(object),
    }
}

/// Whether a click on `id` already runs a trigger.
fn has_click_trigger(slide: &Slide, id: &str) -> bool {
    slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .any(|t| matches!(&t.when, Event::Click { object } if object == id))
}

/// Refuse an object that sits in an interactive group (a question widget may not).
fn refuse_interactive_group(slide: &Slide, id: &str, what: &str) -> Result<()> {
    if slide.interactive_group_of_object(id).is_some() {
        return Err(EngineError::Invalid(format!(
            "{what} {id:?} is in an interactive group; ungroup it first"
        )));
    }
    Ok(())
}

/// The words an object shows, on one line and at most [`MAX_TEXT_CHARS`] long; empty for
/// an object that shows none.
fn shown_text(object: &Object) -> String {
    let raw_owned;
    let raw = match &object.kind {
        // With runs, the concatenated runs are what is shown; `text` can be
        // empty or stale beside them.
        ObjectKind::Text { text, runs, .. } if !runs.is_empty() => {
            raw_owned = runs.iter().map(|r| r.text.as_str()).collect::<String>();
            raw_owned.as_str()
        }
        ObjectKind::Text { text, .. } => text.as_str(),
        ObjectKind::Button { label, .. } => label.as_str(),
        _ => "",
    };
    let one_line = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    one_line.chars().take(MAX_TEXT_CHARS).collect()
}

/// Whether the slide may become a question; the reason when it may not.
fn check_convertible(course: &Course, sid: &str) -> Result<()> {
    if course.master(sid).is_some() {
        return Err(EngineError::Invalid(format!(
            "slide {sid:?} is a slide master; masters cannot hold a question"
        )));
    }
    if course.template(sid).is_some() {
        return Err(EngineError::Invalid(format!(
            "slide {sid:?} is a slide template; templates cannot hold a question"
        )));
    }
    if course
        .feedback_layouts
        .as_ref()
        .is_some_and(|s| s.id == sid)
    {
        return Err(EngineError::Invalid(
            "the feedback layouts slide cannot hold a question".to_owned(),
        ));
    }
    if course.bank_slide(sid).is_some() {
        return Err(EngineError::Invalid(format!(
            "slide {sid:?} is a question bank slide and already has a question"
        )));
    }
    let slide = course
        .slides()
        .find(|s| s.id == sid)
        .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
    if slide.question.is_some() {
        return Err(EngineError::Invalid(format!(
            "slide {sid:?} already has a question"
        )));
    }
    if slide.draw.is_some() {
        return Err(EngineError::Invalid(format!(
            "slide {sid:?} draws questions from a bank and cannot hold a question of its own"
        )));
    }
    Ok(())
}

/// What the mapping parameters name; checked and turned into a question by [`build`].
struct Mapping {
    kind: ConvertType,
    prompt: Option<String>,
    prompt_object: Option<String>,
    answers: Option<Vec<String>>,
    correct: Option<Vec<String>>,
    items: Option<Vec<DragPair>>,
    targets: Option<Vec<String>>,
    picture: Option<String>,
    input: Option<String>,
    accepted: Option<Vec<String>>,
    case_sensitive: bool,
    condition: Option<Condition>,
}

fn parse_mapping(p: &Json) -> Result<Mapping> {
    let items: Option<Vec<DragPair>> = opt(C, p, "items")?;
    if let Some(items) = &items
        && items.len() > MAX_LIST
    {
        return Err(bad(C, format!("`items` has more than {MAX_LIST} entries")));
    }
    let prompt = match opt::<String>(C, p, "prompt")? {
        Some(prompt) => Some(text(C, prompt, "prompt")?),
        None => None,
    };
    let accepted = list_param(p, "accepted")?;
    if let Some(accepted) = &accepted {
        for answer in accepted {
            text(C, answer.clone(), "accepted")?;
        }
    }
    Ok(Mapping {
        kind: req(C, p, "type")?,
        prompt,
        prompt_object: opt(C, p, "prompt_object")?,
        answers: list_param(p, "answers")?,
        correct: list_param(p, "correct")?,
        items,
        targets: list_param(p, "targets")?,
        picture: opt(C, p, "picture")?,
        input: opt(C, p, "input")?,
        accepted,
        case_sensitive: opt(C, p, "case_sensitive")?.unwrap_or(false),
        condition: opt(C, p, "condition")?,
    })
}

/// The prompt: the prompt object's words when one is named, else the given text, else
/// blank (the slide's own text already asks the question).
fn prompt_for(slide: &Slide, m: &Mapping, roles: &mut Roles) -> Result<(String, Option<String>)> {
    if let Some(id) = &m.prompt_object {
        let object = pick(slide, id, "prompt object")?;
        if !matches!(object.kind, ObjectKind::Text { .. }) {
            return Err(EngineError::Invalid(format!(
                "prompt object {id:?} must be a text object"
            )));
        }
        roles.claim(id, "the prompt")?;
        let said = shown_text(object);
        let prompt = if said.is_empty() {
            m.prompt.clone().unwrap_or_default()
        } else {
            said
        };
        return Ok((prompt, Some(id.clone())));
    }
    Ok((m.prompt.clone().unwrap_or_default(), None))
}

/// Check the mapping against the slide and build the question. Nothing is changed.
fn build(course: &Course, slide: &Slide, m: &Mapping) -> Result<Question> {
    let mut roles = Roles::default();
    let (prompt, prompt_object) = prompt_for(slide, m, &mut roles)?;
    let mut q = default_multiple_choice_question();
    q.prompt = prompt;
    q.prompt_object = prompt_object;
    q.choices.clear();
    match m.kind {
        ConvertType::PickOne | ConvertType::PickMany => {
            pick_answers(slide, m, &mut roles, &mut q)?;
        }
        ConvertType::DragDrop => drag_drop(slide, m, &mut roles, &mut q)?,
        ConvertType::Hotspot => hotspot(slide, m, &mut roles, &mut q)?,
        ConvertType::TextEntry => text_entry(course, slide, m, &mut roles, &mut q)?,
        ConvertType::Custom => {
            q.kind = QuestionKind::Freeform;
            q.correct_when = Some(
                m.condition
                    .clone()
                    .unwrap_or_else(|| freeform_default_condition(course)),
            );
        }
    }
    Ok(q)
}

/// Pick one / pick many: the answers are the picked text or button objects.
fn pick_answers(slide: &Slide, m: &Mapping, roles: &mut Roles, q: &mut Question) -> Result<()> {
    let answers = m
        .answers
        .as_ref()
        .ok_or_else(|| bad(C, "missing `answers`"))?;
    let correct = m
        .correct
        .as_ref()
        .ok_or_else(|| bad(C, "missing `correct`"))?;
    if !(2..=MAX_ANSWERS).contains(&answers.len()) {
        return Err(bad(
            C,
            format!(
                "pick 2 to {MAX_ANSWERS} answer objects, found {}",
                answers.len()
            ),
        ));
    }
    let mut choices = Vec::with_capacity(answers.len());
    for (i, id) in answers.iter().enumerate() {
        let object = pick(slide, id, "answer")?;
        roles.claim(id, "an answer")?;
        if !matches!(
            object.kind,
            ObjectKind::Text { .. } | ObjectKind::Button { .. }
        ) {
            return Err(EngineError::Invalid(format!(
                "answer {id:?} must be a text or button object"
            )));
        }
        if object.drag.is_some() {
            return Err(EngineError::Invalid(format!(
                "answer {id:?} is draggable; a clicked answer cannot also be dragged"
            )));
        }
        if has_click_trigger(slide, id) {
            return Err(EngineError::Invalid(format!(
                "answer {id:?} has its own click trigger; a click on an answer already picks it"
            )));
        }
        refuse_interactive_group(slide, id, "answer")?;
        let shown = shown_text(object);
        choices.push(Choice {
            id: format!("c{}", i + 1),
            text: if shown.is_empty() {
                object.name.chars().take(MAX_TEXT_CHARS).collect()
            } else {
                shown
            },
            correct: false,
            points: 0,
            frame: None,
            object: Some(id.clone()),
            feedback_layer: None,
            picture: None,
        });
    }
    let mut marked = 0usize;
    for id in correct {
        let Some(position) = answers.iter().position(|a| a == id) else {
            return Err(EngineError::Invalid(format!(
                "correct answer {id:?} is not one of the picked answers"
            )));
        };
        let Some(choice) = choices.get_mut(position) else {
            continue;
        };
        if choice.correct {
            return Err(bad(C, format!("correct answer {id:?} is listed twice")));
        }
        choice.correct = true;
        marked += 1;
    }
    match m.kind {
        ConvertType::PickOne if marked != 1 => {
            return Err(bad(
                C,
                format!("pick one needs exactly 1 correct answer, found {marked}"),
            ));
        }
        ConvertType::PickMany if marked == 0 => {
            return Err(bad(C, "pick many needs at least 1 correct answer"));
        }
        _ => {}
    }
    q.kind = if m.kind == ConvertType::PickOne {
        QuestionKind::MultipleChoice
    } else {
        QuestionKind::MultipleResponse
    };
    q.choices = choices;
    Ok(())
}

/// Drag and drop: each item has its own target; extra targets only catch wrong drops.
fn drag_drop(slide: &Slide, m: &Mapping, roles: &mut Roles, q: &mut Question) -> Result<()> {
    let items = m.items.as_ref().ok_or_else(|| bad(C, "missing `items`"))?;
    if !(1..=MAX_ANSWERS).contains(&items.len()) {
        return Err(bad(
            C,
            format!("pick 1 to {MAX_ANSWERS} drag items, found {}", items.len()),
        ));
    }
    let mut drag_items = Vec::with_capacity(items.len());
    let mut drop_targets: Vec<String> = Vec::new();
    for pair in items {
        let item = pick(slide, &pair.item, "drag item")?;
        roles.claim(&pair.item, "a drag item")?;
        if item.drag.is_some() || has_click_trigger(slide, &pair.item) {
            return Err(EngineError::Invalid(format!(
                "drag item {:?} has a drag setting or a click trigger of its own; \
                 a drag item's press starts the drag",
                pair.item
            )));
        }
        refuse_interactive_group(slide, &pair.item, "drag item")?;
        drag_items.push(DragItem {
            item: pair.item.clone(),
            target: Some(pair.target.clone()),
        });
    }
    let mut check_target = |id: &str, roles: &mut Roles| -> Result<()> {
        if drop_targets.iter().any(|t| t == id) {
            return Ok(());
        }
        let target = pick(slide, id, "drop target")?;
        roles.claim(id, "a drop target")?;
        refuse_interactive_group(slide, id, "drop target")?;
        if target.drag.is_some() {
            return Err(EngineError::Invalid(format!(
                "drop target {id:?} is draggable; a drop target cannot also be dragged"
            )));
        }
        drop_targets.push(id.to_owned());
        Ok(())
    };
    for pair in items {
        check_target(&pair.target, roles)?;
    }
    for id in m.targets.iter().flatten() {
        check_target(id, roles)?;
    }
    if drop_targets.len() > MAX_ANSWERS {
        return Err(bad(
            C,
            format!(
                "pick at most {MAX_ANSWERS} drop targets, found {}",
                drop_targets.len()
            ),
        ));
    }
    // Two items sharing one target can never both stay on it while only one
    // item may occupy a target.
    let mut item_targets: Vec<&str> = items.iter().map(|pair| pair.target.as_str()).collect();
    item_targets.sort_unstable();
    item_targets.dedup();
    if item_targets.len() < items.len() {
        q.one_per_target = false;
    }
    q.kind = QuestionKind::DragDrop;
    q.drag_items = drag_items;
    q.drop_targets = drop_targets;
    Ok(())
}

/// Hotspot: the conversion only sets the kind and the picture; the starting region is the
/// one a new hotspot question gets, to be edited in the Question panel.
fn hotspot(slide: &Slide, m: &Mapping, roles: &mut Roles, q: &mut Question) -> Result<()> {
    let id = m
        .picture
        .as_ref()
        .ok_or_else(|| bad(C, "missing `picture`"))?;
    let picture = pick(slide, id, "picture")?;
    roles.claim(id, "the picture")?;
    if !matches!(picture.kind, ObjectKind::Image { .. }) {
        return Err(EngineError::Invalid(format!(
            "picture {id:?} must be a picture object"
        )));
    }
    if picture.drag.is_some() {
        return Err(EngineError::Invalid(format!(
            "picture {id:?} is draggable; a hotspot picture cannot also be dragged"
        )));
    }
    refuse_interactive_group(slide, id, "picture")?;
    scaffold::apply_question_kind(
        std::slice::from_ref(picture),
        &std::collections::BTreeSet::new(),
        q,
        QuestionKind::Hotspot,
    )
    .map_err(EngineError::Invalid)
}

/// Text entry: a fill-in question bound to the input object, so the learner's
/// typed text in that object is graded exactly like a fill-in answer (trimmed,
/// its case rule, and an empty entry asks for an answer instead of consuming
/// an attempt).
fn text_entry(
    course: &Course,
    slide: &Slide,
    m: &Mapping,
    roles: &mut Roles,
    q: &mut Question,
) -> Result<()> {
    let id = m.input.as_ref().ok_or_else(|| bad(C, "missing `input`"))?;
    let input = pick(slide, id, "text entry")?;
    roles.claim(id, "the text entry")?;
    let ObjectKind::TextEntry { variable, .. } = &input.kind else {
        return Err(EngineError::Invalid(format!(
            "object {id:?} is not a text entry input"
        )));
    };
    if course.variable(variable).is_none() {
        return Err(EngineError::Invalid(format!(
            "the text entry {id:?} writes variable {variable:?}, which does not exist"
        )));
    }
    let accepted = m
        .accepted
        .as_ref()
        .ok_or_else(|| bad(C, "missing `accepted`"))?;
    if !(1..=MAX_LIST).contains(&accepted.len()) {
        return Err(bad(
            C,
            format!(
                "give 1 to {MAX_LIST} accepted answers, found {}",
                accepted.len()
            ),
        ));
    }
    let mut answers = Vec::with_capacity(accepted.len());
    for answer in accepted {
        let answer = answer.trim();
        if !(1..=500).contains(&answer.chars().count()) {
            return Err(bad(
                C,
                "an accepted answer must be 1 to 500 characters after trimming",
            ));
        }
        answers.push(answer.to_owned());
    }
    q.kind = QuestionKind::FillIn;
    q.accepted = answers;
    q.case_sensitive = m.case_sensitive;
    q.input_object = Some(id.clone());
    q.correct_when = None;
    Ok(())
}

pub(super) fn question_convert_slide(s: &mut Session, p: &Json) -> Result<Json> {
    let was_valid = s.is_playable();
    let sid: String = req(C, p, "slide")?;
    let mapping = parse_mapping(p)?;
    let feedback: bool = opt(C, p, "feedback")?.unwrap_or(true);
    let submit: bool = opt(C, p, "submit_button")?.unwrap_or(true);
    check_convertible(&s.course, &sid)?;
    let theme = s.course.theme.clone();
    let slide_size = s.course.slide_size;
    let question = {
        let slide = s
            .course
            .slides()
            .find(|slide| slide.id == sid)
            .ok_or_else(|| EngineError::NotFound(format!("slide {sid:?} does not exist")))?;
        build(&s.course, slide, &mapping)?
    };
    let kind = question.kind;
    let follow = super::slide::TitleFollowBefore::capture(&s.course, &sid);
    let fit = question.prompt_object.is_none();
    let show_submit = s
        .course
        .slide(&sid)
        .is_some_and(|slide| s.course.player_for(slide).submit_available());
    let slide = slide_mut(s, &sid)?;
    slide.question = Some(question);
    let layers = if feedback {
        Some(add_feedback_layers(slide, &theme, slide_size))
    } else {
        None
    };
    let already_submits = slide
        .triggers
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.triggers.iter()))
        .any(|t| {
            t.action == coursecraft_course::Action::SubmitQuestion
                && !t.disabled
                && t.when != Event::Submit
        });
    let button = (submit && !already_submits && !show_submit)
        .then(|| add_submit_button(slide, &theme, slide_size));
    if feedback {
        super::feedback_layouts::fill_generated(
            s,
            &sid,
            &[FeedbackKind::Correct, FeedbackKind::Incorrect],
        )?;
    }
    if fit {
        super::slide::apply_layout_to_question(&mut s.course, &sid, false, true);
    }
    if let Some(follow) = follow {
        follow.apply_source(&mut s.course, &sid);
    }
    keep_valid(s, was_valid)?;
    Ok(json!({
        "kind": kind,
        "button": button,
        "correct_layer": layers.as_ref().map(|(correct, _)| correct),
        "incorrect_layer": layers.as_ref().map(|(_, incorrect)| incorrect),
    }))
}
