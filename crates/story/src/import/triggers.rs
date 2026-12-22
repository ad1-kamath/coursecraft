//! Triggers: event, action and conditions of each `trig` element, mapped to
//! CourseCraft triggers. Targets come from the `…G` reference attributes, never
//! from `actSubType` alone (see `docs/formats/story/slides.md`, "Triggers").
//! Anything without an equivalent is dropped and reported; runtime semantics
//! stay those of `docs/spec/triggers.md`.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::context::Ctx;
use super::objects::{PendingTrigger, SlideCx};
use super::states::state_name;
use super::values::{elements, f, g, guid, n};
use crate::NoteKind;
use crate::model::{
    CondLst, Data, DataActSubType, DataAction, DataEvent, DropLst, Duration, Element, Frame, G,
    Other, Scene, Shape, ShapeState, ShapeStateInclude, ShapeStatesNot, SldLayer, Slide, StateLst,
    TrigCond, TrigCondAndOr, raw,
};

/// Most JavaScript kept from an Execute JavaScript trigger (the model's limit).
const MAX_JS_BYTES: usize = 64 * 1024;

/// What a slide knows that trigger conversion needs.
pub(crate) struct SlideInfo<'a> {
    /// CourseCraft layer ids in order, so `layer: Some(i)` names `layer_ids[i]`.
    pub(crate) layer_ids: &'a [String],
    /// The slide's own GUID, which a timeline action names for the base timeline.
    pub(crate) slide_g: Option<&'a str>,
    pub(crate) has_question: bool,
    /// The question's choice ids by the GUID of each choice (`radio` or
    /// `checkBox`).
    pub(crate) choices: &'a HashMap<String, String>,
}

/// Why a trigger was not converted, for the report.
struct Skip(String);

type Res<T> = Result<T, Skip>;

fn skip<T>(why: impl Into<String>) -> Res<T> {
    Err(Skip(why.into()))
}

/// Convert one pending trigger: usually one CourseCraft trigger, several when it
/// watches several objects. Empty (with a report note) when it has no equivalent.
pub(crate) fn convert(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    info: &SlideInfo<'_>,
    p: &PendingTrigger<'_>,
) -> Vec<Value> {
    let Some(data) = p.trig.first::<Data>() else {
        return Vec::new();
    };
    match build(cx, scx, info, p, data) {
        Ok(t) => t,
        Err(Skip(why)) => {
            let kind = if why.starts_with("condition") {
                NoteKind::Condition
            } else {
                NoteKind::Trigger
            };
            cx.report.note(Some(scx.slide_no), kind, why);
            Vec::new()
        }
    }
}

/// `frame@actionG` of the player's own Submit button, the same in every project.
const SUBMIT_BUTTON: &str = "ded656e9-96d2-4bb0-825c-2290fa8c4a2b";

/// What a trigger has to do with the player's own Prev / Next / Submit buttons.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PlayerClick {
    /// Nothing: an ordinary trigger.
    No,
    /// It is what CourseCraft's player already does by itself.
    Provided,
    /// Another action on the Submit button: it runs when the learner submits.
    Submit,
}

/// A slide-level click with a player-frame button (`frame@actionG`) is a click on the
/// player's own Prev / Next / Submit button.
fn player_click(info: &SlideInfo<'_>, p: &PendingTrigger<'_>, data: &Data) -> Res<PlayerClick> {
    let button = data.first::<Frame>().and_then(|f| g(&f.action_g));
    let Some(button) =
        button.filter(|_| p.owner.is_none() && data.event == Some(DataEvent::OnClick))
    else {
        return Ok(PlayerClick::No);
    };
    match data.action {
        Some(DataAction::SubmitInteraction) => Ok(PlayerClick::Provided),
        _ if button == SUBMIT_BUTTON && info.has_question => Ok(PlayerClick::Submit),
        Some(DataAction::JumpToSlide) => Ok(PlayerClick::Provided),
        _ if button == SUBMIT_BUTTON => skip("submit trigger on a slide without a question"),
        _ => skip("player button trigger"),
    }
}

fn build(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    info: &SlideInfo<'_>,
    p: &PendingTrigger<'_>,
    data: &Data,
) -> Res<Vec<Value>> {
    let event = raw(&data.event).unwrap_or_default();
    let jump_to_slide = data.action == Some(DataAction::JumpToSlide);
    // The player's own Next / Prev buttons already go to the next / previous slide.
    if matches!(event, "OnNextButtonClick" | "OnPrevButtonClick")
        && jump_to_slide
        && jump_target(data).is_none()
    {
        return Ok(Vec::new());
    }
    // Next to the next scene from a scene's last slide is the player's own Next too.
    if event == "OnNextButtonClick"
        && data.action == Some(DataAction::JumpToScene)
        && scene_target(data).is_none()
        && data.act_sub_type != Some(DataActSubType::Prev)
        && cx.next_scene.get(&scx.slide_no).is_some_and(|n| n.1)
    {
        return Ok(Vec::new());
    }
    let click = player_click(info, p, data)?;
    if click == PlayerClick::Provided {
        return Ok(Vec::new());
    }
    let whens = if data.event == Some(DataEvent::OnStateChange) {
        state_change_events(scx, info, p, data, event)?
    } else if data.event == Some(DataEvent::OnDrop) {
        drop_events(scx, p, data, event)?
    } else if click == PlayerClick::Submit {
        vec![(json!({ "event": "submit" }), None)]
    } else {
        vec![(event_json(cx, scx, info, p, data, event)?, None)]
    };
    let act = action_json(cx, scx, info, p.layer, data)?;
    let own = conditions(
        cx,
        scx,
        p.layer,
        p.trig.first::<CondLst>(),
        p.owner.as_deref(),
    )?;
    let mut out = Vec::new();
    for (when, also) in whens {
        let mut t = Map::new();
        t.insert("action".into(), act.clone());
        t.insert("when".into(), when);
        let condition = match (own.clone(), also) {
            (Some(a), Some(b)) => Some(json!({ "all": [a, b] })),
            (a, b) => a.or(b),
        };
        if let Some(c) = condition {
            t.insert("condition".into(), c);
        }
        if f(&data.enabled) == Some(false) {
            t.insert("disabled".into(), json!(true));
        }
        out.push(Value::Object(t));
    }
    Ok(out)
}

/// Whether a trigger's meaning depends on the slide's place in its scene: a jump to
/// the next or previous scene names no scene, so each slide resolves it from its own
/// (`Ctx::next_scene`). A master's or layout's such trigger is converted slide by slide.
pub(crate) fn scene_relative(p: &PendingTrigger<'_>) -> bool {
    p.trig.first::<Data>().is_some_and(|data| {
        data.action == Some(DataAction::JumpToScene) && scene_target(data).is_none()
    })
}

/// `scene@jumpG`: the scene a scene jump names.
fn scene_target(data: &Data) -> Option<&str> {
    data.first::<Scene>().and_then(|s| g(&s.jump_g))
}

/// `slide@jumpG`: the slide a jump names.
fn jump_target(data: &Data) -> Option<&str> {
    data.first::<Slide>().and_then(|s| g(&s.jump_g))
}

/// A pause or resume of the timeline `other@pauseG` / `other@resumeG` names: the slide's
/// own GUID is the base timeline, a layer's GUID that layer's. Anything else (unset, or
/// something not imported) leaves the trigger owner's timeline.
fn timeline_action(
    tag: &str,
    target: Option<&str>,
    scx: &SlideCx<'_>,
    info: &SlideInfo<'_>,
    own_layer: Option<usize>,
) -> Value {
    let layer = target
        .and_then(|t| scx.scoped_id(own_layer, t))
        .filter(|id| info.layer_ids.contains(id));
    match (target, layer) {
        (_, Some(layer)) => json!({ "action": tag, "timeline": { "layer": layer } }),
        (Some(t), None) if Some(t) == info.slide_g => json!({ "action": tag, "timeline": "slide" }),
        _ => json!({ "action": tag }),
    }
}

fn layer_field(info: &SlideInfo<'_>, p: &PendingTrigger<'_>) -> Option<String> {
    p.layer.and_then(|i| info.layer_ids.get(i).cloned())
}

fn owner(p: &PendingTrigger<'_>, event: &str) -> Res<String> {
    p.owner
        .clone()
        .map_or_else(|| skip(format!("event {event} on a slide")), Ok)
}

fn with_layer(mut m: Map<String, Value>, layer: Option<String>) -> Value {
    if let Some(l) = layer {
        m.insert("layer".into(), json!(l));
    }
    Value::Object(m)
}

fn event_json(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    info: &SlideInfo<'_>,
    p: &PendingTrigger<'_>,
    data: &Data,
    event: &str,
) -> Res<Value> {
    let other = data.first::<Other>();
    let layer = layer_field(info, p);
    let mut m = Map::new();
    let Some(kind) = &data.event else {
        return skip(format!("event {event}"));
    };
    let tag = match kind {
        DataEvent::OnClick if p.choice.is_some() => {
            let choice = p.choice.and_then(|g| info.choices.get(g)).map_or_else(
                || skip("click on a question choice that was not imported"),
                Ok,
            )?;
            m.insert("choice".into(), json!(choice));
            "choice_selected"
        }
        DataEvent::OnClick => {
            m.insert("object".into(), json!(owner(p, event)?));
            "click"
        }
        DataEvent::OnMouseHover | DataEvent::OnHover => {
            m.insert("object".into(), json!(owner(p, event)?));
            "hover_start"
        }
        // On an object, "timeline starts" is the object's own start on its timeline.
        DataEvent::OnStart => {
            match p.owner.as_deref().and_then(|o| scx.starts.get(o)) {
                Some(&ms) if ms > 0 => {
                    m.insert("event".into(), json!("timeline_reaches"));
                    m.insert("ms".into(), json!(ms));
                }
                _ => {
                    m.insert("event".into(), json!("timeline_starts"));
                }
            }
            return Ok(with_layer(m, layer));
        }
        DataEvent::OnEnd => {
            m.insert("event".into(), json!("timeline_ends"));
            return Ok(with_layer(m, layer));
        }
        DataEvent::OnTimelineEvent => {
            let ms = other
                .and_then(|o| o.time.as_ref())
                .and_then(Duration::ms)
                .unwrap_or(0);
            m.insert("event".into(), json!("timeline_reaches"));
            m.insert("ms".into(), json!(ms));
            return Ok(with_layer(m, layer));
        }
        DataEvent::OnVariableValueChange => {
            let var = other
                .and_then(|o| g(&o.var_change_g))
                .and_then(|g| cx.variable_name(g))
                .map_or_else(
                    || skip("event OnVariableValueChange on an unknown variable"),
                    Ok,
                )?;
            m.insert("variable".into(), json!(var));
            "variable_changes"
        }
        DataEvent::OnSliderMoves | DataEvent::OnDialTurns => {
            let obj = owner(p, event)?;
            let var = scx.input_vars.get(&obj).cloned().map_or_else(
                || skip(format!("event {event} on an input without a variable")),
                Ok,
            )?;
            m.insert("variable".into(), json!(var));
            "variable_changes"
        }
        DataEvent::OnMediaComplete => {
            m.insert("object".into(), json!(owner(p, event)?));
            "media_ends"
        }
        // Read by `state_change_events`, which may make several triggers.
        DataEvent::OnStateChange => return skip(format!("event {event}")),
        DataEvent::OnAnimationComplete => {
            let obj = owner(p, event)?;
            // The end of an emphasis animation: the runtime has no such event, and
            // read as the end of the entrance it would fire on its own.
            if let Some(anim) = other.and_then(|o| g(&o.animation_g))
                && scx.path_ref(p.layer, anim).is_none()
                && scx.emphasis.keys().any(|(_, e)| e == anim)
            {
                return skip("event OnAnimationComplete of an emphasis animation");
            }
            if let Some((target, path)) = other
                .and_then(|o| g(&o.animation_g))
                .and_then(|g| scx.path_ref(p.layer, g))
                && *target == obj
            {
                m.insert("path".into(), json!(path));
            }
            m.insert("object".into(), json!(obj));
            "animation_completes"
        }
        _ => return skip(format!("event {event}")),
    };
    m.insert("event".into(), json!(tag));
    Ok(Value::Object(m))
}

/// `OnStateChange`: the objects in `shape › stateLst` (else the trigger's owner)
/// change to `shape@stateName`. Watching a question's choices become Selected is
/// the learner selecting a choice. An object the importer joined to an interactive
/// group is watched through the group, which holds its state. Several objects make
/// one trigger each: with `stateInclude="all"` each also requires the others to be
/// in the state already, so the trigger fires when the last one gets there. Each
/// event comes with that extra condition, if any.
fn state_change_events(
    scx: &SlideCx<'_>,
    info: &SlideInfo<'_>,
    p: &PendingTrigger<'_>,
    data: &Data,
    event: &str,
) -> Res<Vec<(Value, Option<Value>)>> {
    let shape = data.first::<Shape>();
    let watched: Vec<String> = shape
        .and_then(|s| s.first::<StateLst>())
        .map(|l| {
            l.all::<G>()
                .take(64)
                .map(|g| g.text().trim().to_string())
                .collect()
        })
        .unwrap_or_default();
    let negated = shape.is_some_and(|s| matches!(s.states_not, Some(ShapeStatesNot::Not)));
    let to = shape
        .and_then(|s| raw(&s.state_name))
        .filter(|n| !n.trim().is_empty())
        .map(state_name);
    if !watched.is_empty() && watched.iter().all(|g| info.choices.contains_key(g)) {
        if negated || to.as_deref() != Some("selected") {
            return skip("event OnStateChange on question choices other than selected");
        }
        let mut m = Map::new();
        m.insert("event".into(), json!("choice_selected"));
        if let [one] = watched.as_slice()
            && let Some(id) = info.choices.get(one)
        {
            m.insert("choice".into(), json!(id));
        }
        return Ok(vec![(Value::Object(m), None)]);
    }
    let mut objects: Vec<String> = Vec::new();
    if watched.is_empty() {
        objects.push(owner(p, event)?);
    }
    for g in &watched {
        // A GUID found nowhere on the slide names an object deleted from it: the
        // player has nothing to watch there, so the rest of the list decides.
        if scx.scoped_id(p.layer, g).is_none()
            && !scx.present.is_empty()
            && !scx.present.contains(g)
        {
            continue;
        }
        let id = object_ref(scx, p.layer, Some(g.as_str()), "event OnStateChange")?;
        if !objects.contains(&id) {
            objects.push(id);
        }
    }
    if objects.is_empty() {
        return skip("event OnStateChange on an object that was not imported");
    }
    let event_of = |object: &str| {
        let target = scx.group_of.get(object).map_or(object, String::as_str);
        let mut m = Map::new();
        m.insert("event".into(), json!("state_changes"));
        m.insert("object".into(), json!(target));
        if let Some(to) = to.as_ref().filter(|_| !negated) {
            m.insert("to".into(), json!(to));
        }
        Value::Object(m)
    };
    if let [one] = objects.as_slice() {
        return Ok(vec![(event_of(one), None)]);
    }
    if negated {
        return skip("event OnStateChange on several objects leaving a state");
    }
    let all = !matches!(
        shape.and_then(|s| s.state_include.as_ref()),
        Some(ShapeStateInclude::Any)
    );
    let Some(state) = to.as_ref().filter(|_| all) else {
        if all {
            return skip("event OnStateChange on all of several objects with no state");
        }
        return Ok(objects.iter().map(|o| (event_of(o), None)).collect());
    };
    Ok(objects
        .iter()
        .map(|o| {
            let others: Vec<Value> = objects
                .iter()
                .filter(|x| *x != o)
                .map(|x| json!({ "object_state": { "object": x, "state": state, "is": true } }))
                .collect();
            let also = match others.len() {
                1 => others.into_iter().next(),
                _ => Some(json!({ "all": others })),
            };
            (event_of(o), also)
        })
        .collect())
}

/// `OnDrop`: the trigger's owner (a drag item) dropped on one of the objects in
/// `shape › dropLst`, one `dropped_on` trigger per target (the first 64).
fn drop_events(
    scx: &SlideCx<'_>,
    p: &PendingTrigger<'_>,
    data: &Data,
    event: &str,
) -> Res<Vec<(Value, Option<Value>)>> {
    let object = owner(p, event)?;
    let mut targets: Vec<String> = Vec::new();
    let listed = data
        .first::<Shape>()
        .and_then(|s| s.first::<DropLst>())
        .into_iter()
        .flat_map(|l| l.all::<G>())
        .take(64);
    for g in listed {
        if let Some(id) = scx.scoped_id(p.layer, g.text().trim())
            && *id != object
            && !targets.contains(id)
        {
            targets.push(id.clone());
        }
    }
    if targets.is_empty() {
        return skip("event OnDrop without a drop target that was imported");
    }
    Ok(targets
        .into_iter()
        .map(|target| {
            (
                json!({ "event": "dropped_on", "object": object, "target": target }),
                None,
            )
        })
        .collect())
}

fn object_ref(scx: &SlideCx<'_>, layer: Option<usize>, g: Option<&str>, what: &str) -> Res<String> {
    g.and_then(|g| scx.scoped_id(layer, g))
        // A master's and layout's objects are `mobj…` (`SlideCx::in_master`).
        .filter(|id| id.starts_with("obj") || id.starts_with("mobj"))
        .cloned()
        .map_or_else(
            || skip(format!("{what} on an object that was not imported")),
            Ok,
        )
}

fn action_json(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    info: &SlideInfo<'_>,
    layer: Option<usize>,
    data: &Data,
) -> Res<Value> {
    let other = data.first::<Other>();
    let sub = data.act_sub_type.as_ref();
    let layer_ref = data.first::<SldLayer>();
    let action = raw(&data.action).unwrap_or_default();
    let Some(kind) = &data.action else {
        return skip(format!("action {action}"));
    };
    let v = match kind {
        DataAction::JumpToSlide => {
            let target = match jump_target(data) {
                Some(g) => match cx.slide_id(g) {
                    Some(id) => json!({ "id": id }),
                    None => return skip("jump to a slide that was not imported"),
                },
                None if sub == Some(&DataActSubType::Prev) => json!("previous"),
                None => json!("next"),
            };
            json!({ "action": "jump_to_slide", "target": target })
        }
        DataAction::JumpToScene => {
            let target = match scene_target(data) {
                Some(g) => cx.scene_first.get(g).cloned(),
                None if sub == Some(&DataActSubType::Next) => {
                    cx.next_scene.get(&scx.slide_no).map(|n| n.0.clone())
                }
                None => return skip("jump to the previous scene"),
            };
            let id = target.map_or_else(|| skip("jump to a scene that was not imported"), Ok)?;
            json!({ "action": "jump_to_slide", "target": { "id": id } })
        }
        DataAction::SubmitQuizSL => json!({ "action": "submit_results" }),
        DataAction::ReviewQuizSL => json!({ "action": "review_quiz" }),
        DataAction::ShowSubSlide => {
            let layer = layer_ref
                .and_then(|l| g(&l.show_g))
                .and_then(|g| scx.scoped_id(layer, g))
                .filter(|id| id.starts_with("layer"))
                .map_or_else(|| skip("show a layer that was not imported"), Ok)?;
            json!({ "action": "show_layer", "layer": layer })
        }
        DataAction::HideSubSlide => match layer_ref.and_then(|l| g(&l.hide_g)) {
            Some(g) if sub != Some(&DataActSubType::Me) => {
                let layer = scx
                    .scoped_id(layer, g)
                    .filter(|id| id.starts_with("layer"))
                    .map_or_else(|| skip("hide a layer that was not imported"), Ok)?;
                json!({ "action": "hide_layer", "layer": layer })
            }
            _ => json!({ "action": "hide_layer" }),
        },
        DataAction::ChangeShapeState => {
            let shape = data.first::<Shape>();
            let obj = object_ref(
                scx,
                layer,
                shape.and_then(|s| g(&s.set_state_g)),
                "change state",
            )?;
            let state = state_name(
                shape
                    .and_then(|s| raw(&s.set_state_name))
                    .unwrap_or("Normal"),
            );
            let known = state == "normal"
                || state == "hidden"
                || scx
                    .states
                    .get(&obj)
                    .is_some_and(|names| names.contains(&state));
            if !known {
                return skip("change to a state that was not imported");
            }
            json!({ "action": "change_state", "object": obj, "state": state })
        }
        DataAction::AdjustVar => set_variable(cx, other)?,
        DataAction::Move => {
            let path = other
                .and_then(|o| g(&o.motion_path_g))
                .and_then(|g| scx.path_ref(layer, g))
                .map_or_else(|| skip("move on a path that was not imported"), Ok)?;
            json!({ "action": "move_on_path", "object": path.0, "path": path.1 })
        }
        DataAction::PlayMedia | DataAction::PauseMedia => {
            let (tag, attr) = if *kind == DataAction::PlayMedia {
                ("play_media", "playG")
            } else {
                ("pause_media", "pauseG")
            };
            let obj = object_ref(scx, layer, media_target(data, attr), "media action")?;
            json!({ "action": tag, "object": obj })
        }
        DataAction::StopMedia => {
            let obj = object_ref(scx, layer, media_target(data, "stopG"), "media action")?;
            json!({ "action": "stop_media", "object": obj })
        }
        DataAction::PauseTimeline => timeline_action(
            "pause_timeline",
            other.and_then(|o| g(&o.pause_g)),
            scx,
            info,
            layer,
        ),
        DataAction::ResumeTimeline => timeline_action(
            "resume_timeline",
            other.and_then(|o| g(&o.resume_g)),
            scx,
            info,
            layer,
        ),
        DataAction::SubmitInteraction if info.has_question => {
            json!({ "action": "submit_question" })
        }
        DataAction::SubmitInteraction => {
            return skip("submit a question that was not converted");
        }
        DataAction::ExitProject => json!({ "action": "exit_course" }),
        DataAction::RestartProject => json!({ "action": "restart_course" }),
        DataAction::CompleteCourse => {
            json!({ "action": "complete_course", "status": "completed" })
        }
        DataAction::ResetQuizSL => json!({ "action": "retry_quiz" }),
        DataAction::JumpToFileUrl => {
            let url = other.and_then(|o| raw(&o.open)).unwrap_or_default().trim();
            if !(url.starts_with("http://")
                || url.starts_with("https://")
                || url.starts_with("mailto:"))
            {
                return skip("open a file or an unsupported link");
            }
            json!({ "action": "open_url", "url": url })
        }
        DataAction::Emphasize => {
            let data_el = elements(&data.children).find(|e| e.local() == "emphasisAnimationData");
            let shape = data_el.and_then(|e| guid(e, "ShapeGuid"));
            let anim = data_el.and_then(|e| guid(e, "EmphasisAnimationGuid"));
            let obj = object_ref(scx, layer, shape, "emphasize")?;
            let (Some(shape), Some(anim)) = (shape, anim) else {
                return skip("emphasize with no emphasis animation");
            };
            let emphasis = match scx.emphasis.get(&(shape.to_owned(), anim.to_owned())) {
                Some(Ok(e)) => e.clone(),
                Some(Err(kind)) => return skip(format!("emphasis {kind}")),
                None => return skip("emphasize with an emphasis that was not found"),
            };
            json!({ "action": "emphasize", "object": obj, "emphasis": emphasis })
        }
        DataAction::ExecuteJavaScript => {
            let code = other.and_then(|o| raw(&o.js)).unwrap_or_default();
            if code.trim().is_empty() || code.len() > MAX_JS_BYTES {
                return skip("JavaScript that is empty or too long");
            }
            json!({ "action": "run_javascript", "code": code })
        }
        _ => return skip(format!("action {action}")),
    };
    Ok(v)
}

/// The media object a play / pause / stop action names: `attr` (the reference for
/// that action) in its `audio` or `video` element, else the first reference there.
/// An element keeps stale references for the other actions, left from an earlier
/// choice in the editor, so the action's own one wins. `stopG` is in neither type,
/// so they are read by name.
fn media_target<'a>(data: &'a Data, attr: &str) -> Option<&'a str> {
    let refs = || {
        ["audio", "video"]
            .into_iter()
            .filter_map(|child| elements(&data.children).find(|e| e.local() == child))
    };
    refs().find_map(|el| guid(el, attr)).or_else(|| {
        refs().find_map(|el| {
            ["playG", "pauseG", "stopG"]
                .into_iter()
                .find_map(|a| guid(el, a))
        })
    })
}

fn set_variable(cx: &mut Ctx<'_>, other: Option<&Other>) -> Res<Value> {
    let other = other.map_or_else(|| skip("set an unknown variable"), Ok)?;
    let var = g(&other.var_g).map_or_else(|| skip("set an unknown variable"), Ok)?;
    let name = cx
        .user_variable_name(var)
        .map_or_else(|| skip("set a built-in or unknown variable"), Ok)?;
    let kind = cx.variable_kind(var).unwrap_or("text");
    // Matched as written: the census lists some operations, older projects use others.
    let op = match raw(&other.op).unwrap_or("ass") {
        "ass" => "assign",
        "add" | "plus" => "add",
        "sub" | "minus" => "subtract",
        "mul" | "mult" => "multiply",
        "div" | "divide" => "divide",
        "tgl" | "not" | "toggle" => "toggle",
        o => return skip(format!("variable operation {o}")),
    };
    let mut m = Map::new();
    m.insert("action".into(), json!("set_variable"));
    m.insert("variable".into(), json!(name));
    m.insert("op".into(), json!(op));
    if op != "toggle" {
        let value = if f(&other.use_random) == Some(true) && kind == "num" {
            // A whole number between the two bounds, both included.
            let (Some(min), Some(max)) = (n(&other.random_min), n(&other.random_max)) else {
                return skip("set a random value with no range");
            };
            let range = coursecraft_course::RandomRange { min, max };
            if range.whole_bounds().is_none() {
                return skip("set a random value with an invalid range");
            }
            json!({ "random": { "min": min, "max": max } })
        } else if f(&other.use_var) == Some(true) {
            // The source variable is named by GUID in `var1G`, or in `varVal1`.
            let source = g(&other.var1_g)
                .and_then(|g| cx.variable_name(g))
                .or_else(|| {
                    raw(&other.var_val1)
                        .and_then(|v| cx.variable_name(v).or_else(|| cx.variable_by_name(v)))
                })
                .map_or_else(|| skip("set from an unknown variable"), Ok)?;
            json!({ "variable": source })
        } else {
            literal(
                kind,
                raw(&other.bool_val),
                n(&other.dbl_val),
                raw(&other.var_val1),
            )
        };
        m.insert("value".into(), value);
    }
    Ok(Value::Object(m))
}

fn literal(kind: &str, b: Option<&str>, n: Option<f64>, s: Option<&str>) -> Value {
    match kind {
        "bool" => json!(matches!(b, Some("True" | "true"))),
        "num" => json!(n.unwrap_or(0.0)),
        _ => json!(s.unwrap_or_default()),
    }
}

/// `condLst`: conditions joined left to right by `andOr`; an OR starts a new group.
fn conditions(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    layer: Option<usize>,
    list: Option<&CondLst>,
    owner: Option<&str>,
) -> Res<Option<Value>> {
    let Some(list) = list else { return Ok(None) };
    let mut groups: Vec<Vec<Value>> = Vec::new();
    for (i, c) in list.all::<TrigCond>().take(64).enumerate() {
        let v = condition(cx, scx, layer, c, owner)?;
        if i == 0 || c.and_or == Some(TrigCondAndOr::Or) {
            groups.push(vec![v]);
        } else if let Some(g) = groups.last_mut() {
            g.push(v);
        }
    }
    let mut parts: Vec<Value> = groups
        .into_iter()
        .map(|mut g| {
            if g.len() == 1 {
                g.remove(0)
            } else {
                json!({ "all": g })
            }
        })
        .collect();
    Ok(match parts.len() {
        0 => None,
        1 => Some(parts.remove(0)),
        _ => Some(json!({ "any": parts })),
    })
}

fn condition(
    cx: &mut Ctx<'_>,
    scx: &SlideCx<'_>,
    layer: Option<usize>,
    c: &TrigCond,
    owner: Option<&str>,
) -> Res<Value> {
    match raw(&c.data_type).unwrap_or_default() {
        "state" => state_condition(scx, layer, c, owner),
        "value" | "var" => compare_condition(cx, c),
        other => skip(format!("condition on {other}")),
    }
}

fn state_condition(
    scx: &SlideCx<'_>,
    layer: Option<usize>,
    c: &TrigCond,
    owner: Option<&str>,
) -> Res<Value> {
    let st = c
        .first::<ShapeState>()
        .map_or_else(|| skip("condition on an object state"), Ok)?;
    let obj = match g(&st.shape_g) {
        Some(g) => object_ref(scx, layer, Some(g), "condition")?,
        None => owner
            .map(str::to_string)
            .map_or_else(|| skip("condition on an object state"), Ok)?,
    };
    let state = state_name(raw(&st.name).unwrap_or("Normal"));
    let known = state == "normal"
        || state == "hidden"
        || scx.states.get(&obj).is_some_and(|n| n.contains(&state));
    if !known {
        return skip("condition on a state that was not imported");
    }
    let is = !matches!(raw(&st.op), Some("noteq" | "ne"));
    Ok(json!({ "object_state": { "object": obj, "state": state, "is": is } }))
}

fn compare_condition(cx: &mut Ctx<'_>, c: &TrigCond) -> Res<Value> {
    let var = g(&c.var_g).map_or_else(|| skip("condition on an unknown variable"), Ok)?;
    let variable = cx
        .variable_name(var)
        .map_or_else(|| skip("condition on an unsupported built-in variable"), Ok)?;
    let kind = cx.variable_kind(var).unwrap_or("text").to_string();
    let (first, second) = if raw(&c.data_type) == Some("var") {
        let other = g(&c.var_g2)
            .and_then(|g2| cx.variable_name(g2))
            .map_or_else(|| skip("condition on an unknown variable"), Ok)?;
        (json!({ "variable": other }), None)
    } else {
        (
            literal(&kind, raw(&c.bool_val), n(&c.float_val1), raw(&c.str_val1)),
            Some(literal(
                &kind,
                raw(&c.bool_val),
                n(&c.float_val2),
                raw(&c.str_val2),
            )),
        )
    };
    let cmp = |op: &str, value: Value| json!({ "compare": { "variable": variable, "op": op, "value": value } });
    Ok(match raw(&c.op).unwrap_or("eq") {
        "eq" => cmp("eq", first),
        "noteq" | "ne" => cmp("ne", first),
        "lt" => cmp("lt", first),
        "lte" => cmp("le", first),
        "gt" => cmp("gt", first),
        "gte" => cmp("ge", first),
        "eqIgnore" => cmp("eq_ignore_case", first),
        "noteqIgnore" => json!({ "not": cmp("eq_ignore_case", first) }),
        "contains" | "cont" => cmp("contains", first),
        "btw" => match second {
            Some(hi) => json!({ "all": [cmp("ge", first), cmp("le", hi)] }),
            None => return skip("condition between two variables"),
        },
        other => return skip(format!("condition operator {other}")),
    })
}
