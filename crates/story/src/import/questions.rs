//! Questions (catalog page `questions.md`): a form-based multiple choice or multiple
//! response question, and the freeform pick and drag-and-drop ones, become the slide's
//! question. The other kinds are read in `forms.rs`; any other is reported.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::context::Ctx;
use super::forms;
use super::objects::{self, SlideCx};
use super::text;
use super::timeline;
use super::values::{elements, first_child, g, guid, n};
use crate::NoteKind;
use crate::model::{
    ChildLst, Element, FmtText, G, IntrProps, Item, Plain, Radio, ScoreData, StateLst, Text, raw,
};

/// The slide's question, read from its `…Intr` object and the `radio` choices that
/// name it as parent. The prompt box stays on the slide in its own style and place;
/// the player then lays out only the answer rows.
/// `choices` receives each choice's id by the GUID of its `radio`, for triggers
/// that watch the choices.
pub(crate) fn convert(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    root: &Item,
    base: &[Value],
    choices_by_guid: &mut HashMap<String, String>,
) -> Option<Value> {
    let shapes = root.child("shapeLst")?;
    let intr = shapes.elements().find(|e| e.local().ends_with("Intr"))?;
    let kind = match intr.local() {
        // A results slide's own triggers submit and report the quiz.
        "rsltsIntr" => return None,
        "multiChoiceIntr" => "multiple_choice",
        "multiRespIntr" => "multiple_response",
        "trueFalseIntr" => "true_false",
        "freePickOneIntr" | "freePickManyIntr" => return freeform_pick(cx, scx, intr),
        "dragDropIntr" => return drag_drop(cx, scx, intr, base),
        other if forms::handles(other) => {
            return forms::convert(cx, scx, intr, shapes, base, choices_by_guid);
        }
        _ => {
            cx.report
                .note(Some(scx.slide_no), NoteKind::Question, "question");
            return None;
        }
    };
    let ig = guid(intr, "g")?;
    let order: Vec<String> = intr
        .first::<ChildLst>()
        .map(|l| l.all::<G>().map(|g| g.text().trim().to_string()).collect())
        .unwrap_or_default();
    let mut radios: Vec<&Radio> = shapes
        .all::<Radio>()
        .filter(|r| raw(&r.parent_g) == Some(ig))
        .collect();
    // A multiple response list made of check boxes rather than radio buttons.
    if radios.is_empty() {
        return forms::choice_list(cx, scx, intr, shapes, base, kind, choices_by_guid);
    }
    // The rows show top to bottom as the radios sit on the slide; `childLst` keeps
    // its own order (a true/false question lists False first), so it only breaks ties.
    radios.sort_by_key(|r| {
        let top = r
            .first::<crate::model::Loc>()
            .and_then(|l| n(&l.t))
            .filter(|t| t.is_finite())
            .map_or(i64::MAX, |t| (t * 100.0) as i64);
        let listed = order
            .iter()
            .position(|g| Some(g.as_str()) == raw(&r.g))
            .unwrap_or(usize::MAX);
        (top, listed)
    });
    let props = intr.first::<IntrProps>();
    let by_choice = props.and_then(|p| raw(&p.feedbk)) == Some("choice");
    let mut choices = Vec::new();
    for (i, r) in radios.iter().take(20).enumerate() {
        let text = choice_text(scx, r);
        let score = r.first::<ScoreData>();
        let correct = score.is_some_and(|d| raw(&d.correct) == Some("true"));
        let id = format!("c{}", i.saturating_add(1));
        if let Some(rg) = raw(&r.g) {
            choices_by_guid.insert(rg.to_string(), id.clone());
        }
        let mut c = json!({ "id": id, "text": text, "correct": correct });
        if by_choice
            && let Some(layer) = score
                .and_then(|d| g(&d.feed_bk_g))
                .and_then(|g| scx.ids.get(g))
                .filter(|id| id.starts_with("layer"))
        {
            c["feedback_layer"] = json!(layer);
        }
        choices.push(c);
    }
    // Scored by choice: a choice worth points is a correct one.
    if !choices.iter().any(|c| c["correct"] == json!(true)) {
        for (c, r) in choices.iter_mut().zip(&radios) {
            let pts = r
                .first::<ScoreData>()
                .and_then(|d| n(&d.pts))
                .unwrap_or(0.0);
            if pts > 0.0 {
                c["correct"] = json!(true);
            }
        }
    }
    let correct = choices
        .iter()
        .filter(|c| c["correct"] == json!(true))
        .count();
    let kind = if kind == "multiple_choice" && correct > 1 {
        "multiple_response"
    } else {
        kind
    };
    if choices.len() < 2 || correct == 0 {
        cx.report.note(
            Some(scx.slide_no),
            NoteKind::Question,
            "question without a correct answer",
        );
        return None;
    }
    let rows: Vec<&Item> = radios
        .iter()
        .filter_map(|r| raw(&r.g))
        .filter_map(|g| shapes.elements().find(|e| e.attr("g") == Some(g)))
        .collect();
    let mut q = Map::new();
    place(cx, scx, intr, shapes, base, &rows, &mut q);
    q.insert("kind".into(), json!(kind));
    q.insert("choices".into(), Value::Array(choices));
    if props.and_then(|p| raw(&p.shuffle)) == Some("true") {
        q.insert("shuffle".into(), json!(true));
    }
    scoring(scx, props, &mut q);
    Some(Value::Object(q))
}

/// Lays out a question the player draws: its prompt (the text of `intrProps@titleBoxG`,
/// whose box stays on the slide as `prompt_object` when it is on the base layer), the
/// `frame` the answer rows fill (the interaction's own place), and when and how the
/// rows show: from the earliest start among `rows`, with the interaction's entrance
/// (its own, else the one its layout placeholder gives).
pub(super) fn place(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    intr: &Item,
    shapes: &Item,
    base: &[Value],
    rows: &[&Item],
    q: &mut Map<String, Value>,
) {
    let mut prompt = String::new();
    if let Some(tg) = intr.child("intrProps").and_then(|p| guid(p, "titleBoxG"))
        && let Some(title_el) = shapes.elements().find(|e| e.attr("g") == Some(tg))
    {
        prompt = title_el
            .child_text("plain")
            .map(|p| p.trim().to_string())
            .unwrap_or_default();
        if let Some(id) = scx.ids.get(tg).filter(|id| {
            base.iter()
                .any(|o| o.get("id").and_then(Value::as_str) == Some(id.as_str()))
        }) {
            q.insert("prompt_object".into(), json!(id));
        }
    }
    q.insert(
        "prompt".into(),
        json!(prompt.chars().take(2_000).collect::<String>()),
    );
    q.insert("frame".into(), objects::frame(intr));
    let start = rows
        .iter()
        .filter_map(|e| timeline::timing(e).and_then(|t| t.get("start_ms").and_then(Value::as_u64)))
        .min()
        .unwrap_or(0);
    if start > 0 {
        q.insert("timing".into(), json!({ "start_ms": start }));
    }
    let entrance = intr
        .child("animEffect")
        .and_then(|a| a.child("entr"))
        .and_then(first_child)
        .or_else(|| {
            interaction_placeholder(scx)
                .and_then(|ph| ph.child("animEffect"))
                .and_then(|a| a.child("entr"))
                .and_then(first_child)
        });
    if let Some(effect) = entrance {
        q.insert("entrance".into(), timeline::animation(cx, scx, effect));
    }
}

/// Points, attempts and the feedback layers, as the question's properties give them.
pub(super) fn scoring(scx: &SlideCx<'_>, props: Option<&IntrProps>, q: &mut Map<String, Value>) {
    if let Some(points) = props
        .and_then(|p| raw(&p.cor_pts))
        .and_then(craft_xml::value::to_u32)
    {
        q.insert("points".into(), json!(points.min(1_000)));
    }
    let attempts = match props.and_then(|p| raw(&p.attempts)) {
        Some("two") => 2,
        Some("three") => 3,
        Some("unlimited") => 0,
        Some(n) => n.parse().unwrap_or(1).clamp(1, 10),
        None => 1,
    };
    q.insert("attempts".into(), json!(attempts));
    for (layer, key) in [
        (props.and_then(|p| g(&p.cor_fb_g)), "correct_layer"),
        (props.and_then(|p| g(&p.inc_fb_g)), "incorrect_layer"),
        (props.and_then(|p| g(&p.try_fb_g)), "try_again_layer"),
    ] {
        if let Some(layer) = layer
            .and_then(|g| scx.ids.get(g))
            .filter(|id| id.starts_with("layer"))
        {
            q.insert(key.into(), json!(layer));
        }
    }
}

/// A freeform pick question (`freePickOneIntr`, `freePickManyIntr`): its choices are
/// objects on the slide (radio buttons, check boxes) listed in `choices/intrFreeChoice`
/// by `shpG`, each marked correct or not. It becomes a `freeform` question graded by
/// the objects' Selected state: every correct choice selected and, for pick many,
/// no other. With feedback by choice (`intrProps@feedbk="choice"`) each choice's
/// `scoringData@feedBkG` layer becomes an `object_feedback` entry. The objects draw
/// themselves, so the question has no prompt of its own.
fn freeform_pick(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, intr: &Item) -> Option<Value> {
    let pick_many = intr.local() == "freePickManyIntr";
    let by_choice = intr.first::<IntrProps>().and_then(|p| raw(&p.feedbk)) == Some("choice");
    let mut feedback = Vec::new();
    let mut terms = Vec::new();
    let mut any_correct = false;
    let mut missing = false;
    let listed = intr
        .child("choices")
        .into_iter()
        .flat_map(|c| c.elements().filter(|e| e.local() == "intrFreeChoice"))
        .take(64);
    for choice in listed {
        let correct = choice.child("scoringData").and_then(|d| d.attr("correct")) == Some("true");
        let Some(id) = choice
            .attr("shpG")
            .and_then(|g| scx.ids.get(g))
            .map(|id| scx.group_of.get(id).unwrap_or(id))
        else {
            missing |= correct;
            continue;
        };
        any_correct |= correct;
        // Feedback by choice: each choice names its own feedback layer.
        if by_choice
            && let Some(layer) = choice
                .child("scoringData")
                .and_then(|d| d.attr("feedBkG"))
                .and_then(|g| scx.ids.get(g))
                .filter(|layer| layer.starts_with("layer"))
            && !feedback.iter().any(|f: &Value| f["object"] == json!(id))
        {
            feedback.push(json!({ "object": id, "layer": layer }));
        }
        if correct || pick_many {
            terms.push(
                json!({ "object_state": { "object": id, "state": "selected", "is": correct } }),
            );
        }
    }
    if missing || !any_correct || terms.is_empty() {
        cx.report.note(
            Some(scx.slide_no),
            NoteKind::Question,
            "freeform pick question without its correct choices",
        );
        return None;
    }
    let correct_when = if terms.len() == 1 {
        terms.swap_remove(0)
    } else {
        json!({ "all": terms })
    };
    let mut q = Map::new();
    q.insert("kind".into(), json!("freeform"));
    q.insert("prompt".into(), json!(""));
    q.insert("choices".into(), json!([]));
    q.insert("correct_when".into(), correct_when);
    if !feedback.is_empty() {
        q.insert("object_feedback".into(), Value::Array(feedback));
    }
    scoring(scx, intr.first::<IntrProps>(), &mut q);
    Some(Value::Object(q))
}

/// A freeform drag-and-drop question (`dragDropIntr`): each `choices/intrFreeChoice`
/// names a drag item (`shpG`) and its correct drop target (`matchShpG`), both objects
/// on the slide. An item with no target (an empty `matchShpG`, or one no object of the
/// slide has) is a distractor. `dragDrop` holds the options: `@snapTarget` snaps a dropped item to
/// its target's centre, `@onlyOne` keeps one item per target, `@delay` gives the
/// items their Drop Correct / Drop Incorrect states on submit. The objects draw
/// themselves, so the question has no prompt of its own.
fn drag_drop(cx: &mut Ctx<'_>, scx: &SlideCx<'_>, intr: &Item, base: &[Value]) -> Option<Value> {
    let on_base = |id: &str| {
        base.iter()
            .any(|o| o.get("id").and_then(Value::as_str) == Some(id))
    };
    let id_of = |g: Option<&str>| {
        g.and_then(|g| scx.ids.get(g))
            .filter(|id| on_base(id))
            .cloned()
    };
    let mut items: Vec<Value> = Vec::new();
    let mut item_ids: Vec<String> = Vec::new();
    let mut targets: Vec<String> = Vec::new();
    let mut missing = false;
    let listed = intr
        .child("choices")
        .into_iter()
        .flat_map(|c| c.elements().filter(|e| e.local() == "intrFreeChoice"))
        .take(20);
    for choice in listed {
        let Some(item) = id_of(choice.attr("shpG")) else {
            missing = true;
            continue;
        };
        let target = id_of(choice.attr("matchShpG"));
        let names_target = guid(choice, "matchShpG").is_some_and(|g| scx.present.contains(g));
        if (target.is_none() && names_target)
            || target.as_ref() == Some(&item)
            || item_ids.contains(&item)
        {
            missing = true;
            continue;
        }
        if let Some(target) = target {
            if !targets.contains(&target) {
                targets.push(target.clone());
            }
            items.push(json!({ "item": item, "target": target }));
        } else {
            items.push(json!({ "item": item }));
        }
        item_ids.push(item);
    }
    if missing || targets.is_empty() || targets.iter().any(|t| item_ids.contains(t)) {
        cx.report.note(
            Some(scx.slide_no),
            NoteKind::Question,
            "drag-and-drop question with items or targets that were not imported",
        );
        return None;
    }
    let options = intr.child("dragDrop");
    let mut q = Map::new();
    q.insert("kind".into(), json!("drag_drop"));
    q.insert("prompt".into(), json!(""));
    q.insert("choices".into(), json!([]));
    q.insert("drag_items".into(), Value::Array(items));
    q.insert("drop_targets".into(), json!(targets));
    if options.and_then(|o| o.attr("snapTarget")) == Some("false") {
        q.insert("snap_to_center".into(), json!(false));
    }
    if options.and_then(|o| o.attr("onlyOne")) == Some("false") {
        q.insert("one_per_target".into(), json!(false));
    }
    if options.and_then(|o| o.attr("delay")) == Some("true") {
        q.insert("drop_states_on_submit".into(), json!(true));
    }
    scoring(scx, intr.first::<IntrProps>(), &mut q);
    Some(Value::Object(q))
}

/// The layout placeholder a question's choice list is made from (`ph@type="text"`,
/// `@subType="Interaction"`); the list names it by kind only.
fn interaction_placeholder<'a>(scx: &SlideCx<'a>) -> Option<&'a Item> {
    let mut found: Vec<&Item> = scx
        .placeholders
        .values()
        .copied()
        .filter(|ph| {
            ph.child("ph").is_some_and(|p| {
                p.attr("type") == Some("text") && p.attr("subType") == Some("Interaction")
            })
        })
        .collect();
    // One per layout in practice; pick a stable one if there are more.
    found.sort_by_key(|ph| ph.attr("g"));
    found.first().copied()
}

fn choice_text(scx: &SlideCx<'_>, r: &Radio) -> String {
    let plain = r
        .first::<Plain>()
        .map(|p| p.text().trim().to_string())
        .unwrap_or_default();
    if !plain.is_empty() {
        return plain.chars().take(1_000).collect();
    }
    // `text` counts where present, even when it is a blank document: a
    // `fmtText` beside it is the stale label from before it was cleared.
    let field = r
        .first::<Text>()
        .map(Element::text)
        .or_else(|| r.first::<FmtText>().map(Element::text));
    if let Some(field) = field
        && let Some(t) = text::read(&field, scx.palette, scx.fonts)
    {
        let t = t.text.trim().to_string();
        if !t.is_empty() {
            return t.chars().take(1_000).collect();
        }
    }
    // The text may live only in the Normal state's copy, directly or in the radio
    // that state draws (`stateLst/*/shapeLst/radio/text`).
    let state = r
        .first::<StateLst>()
        .and_then(|l| elements(&l.children).next());
    let inner = state
        .and_then(|s| s.child("shapeLst"))
        .into_iter()
        .flat_map(|l| l.elements().filter_map(|e| e.child("text")));
    state
        .and_then(|s| s.child("text"))
        .into_iter()
        .chain(inner)
        .filter_map(|f| text::read(&f.text(), scx.palette, scx.fonts))
        .map(|t| t.text.trim().chars().take(1_000).collect::<String>())
        .find(|t| !t.is_empty())
        .unwrap_or_else(|| "Choice".to_string())
}
