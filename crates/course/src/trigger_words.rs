//! A trigger as one plain-English sentence, for documents read outside the
//! editor (the review exports).
//!
//! The wording must match the editor's Triggers list
//! (`crates/ui-egui/src/triggers.rs`, state labels from `states.rs`), so a
//! reviewer and an author read the same sentence. What an object is called is
//! one shared rule (`object_words.rs`). The sentences are written twice: the
//! editor's are translated templates, literal so the string check finds them,
//! and drawn in parts that are links. Ids resolve to names; an id that names nothing is written as it
//! is.

use crate::object_words::{self, state_words};
use crate::{
    Action, BACKGROUND_AUDIO_ID, CmpOp, CompletionStatus, Condition, Course, Event, OtherLayers,
    RandomBound, Slide, SlideCue, SlideTarget, TimelineTarget, Trigger, UrlWindow, Value,
    ValueSource, VarOp,
};

/// Longest name an id is replaced with: many references to one long name must
/// not multiply it.
const MAX_NAME_CHARS: usize = 200;

/// Past this, the parts of a condition are not spelled out further.
const MAX_CONDITION_BYTES: usize = 20_000;

/// A time in seconds, as the editor shows every time: "1.5 s".
fn seconds(ms: impl Into<u64>) -> String {
    #[allow(clippy::cast_precision_loss)]
    let seconds = ms.into() as f64 / 1000.0;
    format!("{seconds} s")
}

fn short(name: &str) -> &str {
    name.char_indices()
        .nth(MAX_NAME_CHARS)
        .map_or(name, |(at, _)| &name[..at])
}

/// `"{action} when {when}"`, with `" if {condition}"` when the trigger has one
/// and `" (disabled)"` when it never fires. `slide` is the slide that owns the
/// trigger, on its base or on a layer.
#[must_use]
pub fn trigger_sentence(course: &Course, slide: &Slide, trigger: &Trigger) -> String {
    let mut out = format!(
        "{} when {}",
        action_words(course, slide, &trigger.action),
        event_words(slide, &trigger.when)
    );
    if let Some(condition) = &trigger.condition {
        out.push_str(" if ");
        out.push_str(&condition_words(slide, condition, 0));
    }
    if trigger.disabled {
        out.push_str(" (disabled)");
    }
    out
}

/// A condition in the words [`trigger_sentence`] uses, with object names.
#[must_use]
pub fn condition_sentence(slide: &Slide, condition: &Condition) -> String {
    condition_words(slide, condition, 0)
}

/// How the learner gets on from `slide` where its own rules say so: when Next and
/// Previous are locked, and that it goes on by itself.
#[must_use]
pub fn navigation_sentences(slide: &Slide) -> Vec<String> {
    let Some(player) = &slide.player else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if slide.goes_on_by_itself() {
        out.push("The player goes on to the next slide when the timeline ends".to_owned());
    }
    for (button, condition) in [
        ("Next", &player.next_when),
        ("Previous", &player.previous_when),
    ] {
        if let Some(condition) = condition {
            out.push(format!(
                "{button} works only while {}",
                condition_sentence(slide, condition)
            ));
        }
    }
    out
}

/// What each step of one of the author's own player buttons does: `"{action}"`, with
/// `" if {condition}"` when it has one.
#[must_use]
pub fn custom_button_sentences(course: &Course, button: &crate::CustomButton) -> Vec<String> {
    // The steps name nothing of one slide, so any slide does for the words.
    let Some(slide) = course.slides().next() else {
        return Vec::new();
    };
    let steps = button.steps.iter().take(crate::MAX_CUSTOM_BUTTON_STEPS);
    steps
        .map(|step| {
            let action = action_words(course, slide, &step.action);
            match &step.condition {
                Some(condition) => {
                    format!("{action} if {}", condition_sentence(slide, condition))
                }
                None => action,
            }
        })
        .collect()
}

fn object_words(slide: &Slide, id: &str) -> String {
    short(&object_words::object_name(slide, id)).to_owned()
}

/// For what a learner acts on or a state belongs to: a button group says so.
fn target_words(slide: &Slide, id: &str) -> String {
    short(&object_words::target_name(slide, id)).to_owned()
}

fn media_words(slide: &Slide, id: &str) -> String {
    if id == BACKGROUND_AUDIO_ID {
        "background audio".to_owned()
    } else {
        object_words(slide, id)
    }
}

fn layer_words(slide: &Slide, id: &str) -> String {
    slide
        .layer(id)
        .map(|layer| layer.name.trim())
        .filter(|name| !name.is_empty())
        .map_or(id, short)
        .to_owned()
}

fn slide_words(course: &Course, id: &str) -> String {
    course
        .play_slide(id)
        .map(|slide| slide.title.trim())
        .filter(|title| !title.is_empty())
        .map_or(id, short)
        .to_owned()
}

fn value_words(value: &Value) -> String {
    match value {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                n.to_string()
            }
        }
        Value::Text(text) => format!("\"{text}\""),
    }
}

fn source_words(source: &ValueSource) -> String {
    match source {
        ValueSource::Constant(value) => value_words(value),
        ValueSource::Variable { variable } => variable.clone(),
        ValueSource::Random { random } if random.uses_variable() => {
            let end = |bound: &RandomBound| match bound {
                RandomBound::Number(n) => value_words(&Value::Number(n.round())),
                RandomBound::Variable { variable } => variable.clone(),
            };
            format!(
                "a random number from {} to {}",
                end(&random.min),
                end(&random.max)
            )
        }
        ValueSource::Random { random } => random.whole_bounds().map_or_else(
            || "a random number".to_owned(),
            |(lo, hi)| format!("a random number from {lo} to {hi}"),
        ),
    }
}

fn path_words(slide: &Slide, object: &str, path: &str) -> String {
    let number = slide.object(object).and_then(|(object, _)| {
        let index = object.motion_paths.iter().position(|p| p.id == path)?;
        (object.motion_paths.len() > 1).then(|| index.saturating_add(1))
    });
    number.map_or_else(
        || "a motion path".to_owned(),
        |n| format!("motion path {n}"),
    )
}

/// The cue point `id`, when the timeline has it.
fn cue_words(cue: Option<&SlideCue>, id: &str) -> String {
    cue.map_or_else(|| id.to_owned(), |c| format!("cue \"{}\"", short(&c.name)))
}

fn timeline_words(slide: &Slide, verb: &str, timeline: Option<&TimelineTarget>) -> String {
    match timeline {
        Some(TimelineTarget::Layer(id)) => {
            format!("{verb} timeline of layer {}", layer_words(slide, id))
        }
        Some(TimelineTarget::Slide) => format!("{verb} slide timeline"),
        None => format!("{verb} timeline"),
    }
}

fn action_words(course: &Course, slide: &Slide, action: &Action) -> String {
    let object = |id: &str| object_words(slide, id);
    match action {
        Action::JumpToSlide { target } => match target {
            SlideTarget::Next => "Jump to next slide".to_owned(),
            SlideTarget::Previous => "Jump to previous slide".to_owned(),
            SlideTarget::LastVisited => "Jump to last visited slide".to_owned(),
            SlideTarget::Id(id) => format!("Jump to slide {}", slide_words(course, id)),
            SlideTarget::Scene(id) => {
                let title = course
                    .scenes
                    .iter()
                    .find(|scene| scene.id == *id)
                    .map_or(id.as_str(), |scene| short(&scene.title));
                format!("Jump to scene {title}")
            }
        },
        Action::ShowLayer { layer, others } => {
            let name = layer_words(slide, layer);
            match others {
                None => format!("Show layer {name}"),
                Some(OtherLayers::Hide) => format!("Show layer {name} and hide the other layers"),
                Some(OtherLayers::Keep) => format!("Show layer {name} and keep the other layers"),
            }
        }
        Action::HideLayer { layer } => layer.as_deref().map_or_else(
            || "Hide this layer".to_owned(),
            |id| format!("Hide layer {}", layer_words(slide, id)),
        ),
        Action::ChangeState { object: id, state } => {
            format!(
                "Set {} state to {}",
                target_words(slide, id),
                state_words(state)
            )
        }
        Action::SetVariable {
            variable,
            op,
            value,
        } => {
            let shown = value.as_ref().map(source_words);
            let operand = shown.clone().unwrap_or_else(|| "1".to_owned());
            match op {
                VarOp::Assign => shown.map_or_else(
                    || format!("Set {variable}"),
                    |v| format!("Set {variable} = {v}"),
                ),
                VarOp::Add => format!("Set {variable} + {operand}"),
                VarOp::Subtract => format!("Set {variable} - {operand}"),
                VarOp::Multiply => format!("Set {variable} * {operand}"),
                VarOp::Divide => format!("Set {variable} / {operand}"),
                VarOp::Toggle => format!("Toggle {variable}"),
                VarOp::Append => format!("Append {operand} to {variable}"),
                VarOp::Modulo => {
                    format!("Set {variable} to its remainder after dividing by {operand}")
                }
                VarOp::Min => format!("Set {variable} to the smaller of itself and {operand}"),
                VarOp::Max => format!("Set {variable} to the larger of itself and {operand}"),
                VarOp::Round => shown.map_or_else(
                    || format!("Round {variable} to a whole number"),
                    |v| format!("Round {variable} to {v} decimals"),
                ),
                VarOp::Absolute => format!("Remove the sign of {variable}"),
            }
        }
        Action::PlayMedia { object: id } => format!("Play media {}", media_words(slide, id)),
        Action::PauseMedia { object: id } => format!("Pause media {}", media_words(slide, id)),
        Action::ToggleMedia { object: id } => {
            format!("Play/pause media {}", media_words(slide, id))
        }
        Action::StopMedia { object: id } => format!("Stop media {}", media_words(slide, id)),
        Action::MoveOnPath { object: id, path } => {
            format!("Move {} along {}", object(id), path_words(slide, id, path))
        }
        Action::MoveToStart { object: id, .. } => format!("Move {} back to start", object(id)),
        Action::Emphasize {
            object: id,
            emphasis,
        } => {
            let effect = crate::emphasis_def(&emphasis.effect.id)
                .map_or(emphasis.effect.id.as_str(), |def| def.label);
            format!("Emphasize {} with {effect}", object(id))
        }
        Action::PauseTimeline { timeline } => timeline_words(slide, "Pause", timeline.as_ref()),
        Action::ResumeTimeline { timeline } => timeline_words(slide, "Resume", timeline.as_ref()),
        Action::SeekTimeline {
            ms,
            cue,
            end,
            timeline,
        } => {
            let to = match cue {
                Some(cue) => cue_words(slide.seek_cue_named(timeline.as_ref(), cue, *ms), cue),
                None if *end => "its end".to_owned(),
                None => seconds(*ms),
            };
            match timeline {
                Some(TimelineTarget::Layer(id)) => {
                    format!(
                        "Move the timeline of layer {} to {to}",
                        layer_words(slide, id)
                    )
                }
                Some(TimelineTarget::Slide) => format!("Move slide timeline to {to}"),
                None => format!("Move timeline to {to}"),
            }
        }
        Action::StopAllMedia => "Stop all media".to_owned(),
        Action::SetFocus { object: id } => format!("Set the focus to {}", object(id)),
        Action::ResetObjectStates => "Reset object states".to_owned(),
        Action::SubmitQuestion => "Submit question".to_owned(),
        Action::SubmitResults => "Submit results".to_owned(),
        Action::RetryQuiz => "Retry quiz".to_owned(),
        Action::ReviewQuiz => "Review quiz".to_owned(),
        Action::ExitReview => "Exit review".to_owned(),
        Action::PrintSlide => "Print slide".to_owned(),
        Action::PrintResults => "Print results".to_owned(),
        Action::CompleteCourse { status } => {
            let status = match status {
                CompletionStatus::Passed => "passed",
                CompletionStatus::Failed => "failed",
                CompletionStatus::Completed => "completed",
                CompletionStatus::Incomplete => "incomplete",
            };
            format!("Complete course with status {status}")
        }
        Action::ExitCourse => "Exit course".to_owned(),
        Action::RestartCourse { confirm: false } => "Restart course".to_owned(),
        Action::RestartCourse { confirm: true } => "Ask whether to restart the course".to_owned(),
        Action::OpenUrl { url, window } => match window {
            None => format!("Open URL {url}"),
            Some(UrlWindow::Same) => format!("Open URL {url} in the same window"),
            Some(UrlWindow::Popup { width, height }) => {
                format!("Open URL {url} in a window of {width} by {height} pixels")
            }
        },
        Action::OpenFile { resource, download } => {
            let name = course
                .file_resource(resource)
                .map_or(resource.as_str(), |(r, _)| r.title.trim());
            if *download {
                format!("Download file {name}")
            } else {
                format!("Open file {name}")
            }
        }
        Action::RunJavaScript { code } => {
            let first = code.lines().next().unwrap_or_default().trim();
            if first.is_empty() {
                "Run JavaScript".to_owned()
            } else {
                format!("Run JavaScript: {first}")
            }
        }
        Action::LightboxSlide { slide: id } => {
            format!("Show slide {} in a lightbox", slide_words(course, id))
        }
        Action::CloseLightbox => "Close lightbox".to_owned(),
        Action::StartTimer { timer } => format!("Start timer {}", object(timer)),
        Action::PauseTimer { timer } => format!("Pause timer {}", object(timer)),
        Action::ResetTimer { timer } => format!("Reset timer {}", object(timer)),
    }
}

fn event_words(slide: &Slide, event: &Event) -> String {
    let object = |id: &str| object_words(slide, id);
    let target = |id: &str| target_words(slide, id);
    match event {
        Event::TimelineStarts { layer } => layer.as_deref().map_or_else(
            || "the timeline starts".to_owned(),
            |id| format!("timeline starts on layer {}", layer_words(slide, id)),
        ),
        Event::TimelineEnds { layer } => layer.as_deref().map_or_else(
            || "the timeline ends".to_owned(),
            |id| format!("timeline ends on layer {}", layer_words(slide, id)),
        ),
        Event::TimelineReaches { ms, layer, cue } => {
            let at = cue.as_deref().map_or_else(
                || seconds(*ms),
                |id| {
                    let cues = slide.timeline_cues(layer.as_deref());
                    cue_words(cues.iter().find(|c| c.id == id), id)
                },
            );
            match layer.as_deref() {
                Some(id) => format!("timeline reaches {at} on layer {}", layer_words(slide, id)),
                None => format!("timeline reaches {at}"),
            }
        }
        Event::Click { object: id } => format!("the user clicks {}", target(id)),
        Event::DoubleClick { object: id } => format!("the user double-clicks {}", target(id)),
        Event::RightClick { object: id } => format!("the user right-clicks {}", target(id)),
        Event::FocusGained { object: id } => format!("the focus arrives on {}", target(id)),
        Event::FocusLost { object: id } => format!("the focus leaves {}", target(id)),
        Event::SliderReleased { object: id } => format!("the user lets go of {}", object(id)),
        Event::MediaStarts { object: id } => format!("media starts on {}", media_words(slide, id)),
        Event::MediaPauses { object: id } => format!("media pauses on {}", media_words(slide, id)),
        Event::MediaReaches { object: id, ms } => {
            format!("{} reaches {}", object(id), seconds(*ms))
        }
        Event::LayerShown { layer } => format!("layer {} is shown", layer_words(slide, layer)),
        Event::LayerHidden { layer } => format!("layer {} is hidden", layer_words(slide, layer)),
        Event::SlideLeft => "the learner leaves the slide".to_owned(),
        Event::PlayerButtonPressed { button, replace } => {
            let own = if *replace {
                " (in place of what the button does)"
            } else {
                ""
            };
            format!("the learner presses {} in the player{own}", button.name())
        }
        Event::ClickOutside { object: id } => format!("the user clicks outside of {}", target(id)),
        Event::HoverStart {
            object: id,
            restore_on_end,
        } => {
            let restore = if *restore_on_end {
                " (restore when the mouse leaves)"
            } else {
                ""
            };
            format!("the user hovers over {}{restore}", target(id))
        }
        Event::HoverEnd { object: id } => format!("the user stops hovering over {}", target(id)),
        Event::VariableChanges { variable } => format!("{variable} changes"),
        Event::StateChanges { object: id, to } => to.as_deref().map_or_else(
            || format!("{} state changes", target(id)),
            |state| format!("{} state changes to {}", target(id), state_words(state)),
        ),
        Event::MediaEnds { object: id } => format!("media ends on {}", media_words(slide, id)),
        Event::CueReached { object: id, cue } => {
            let name = slide
                .object(id)
                .and_then(|(o, _)| match &o.kind {
                    crate::ObjectKind::Video { cues, .. } => cues.iter().find(|c| c.id == *cue),
                    _ => None,
                })
                .filter(|c| !c.name.trim().is_empty())
                .map_or_else(|| cue.clone(), |c| format!("\"{}\"", short(&c.name)));
            format!("cue {name} is reached on {}", object(id))
        }
        Event::KeyPressed { key, object: id } => id.as_deref().map_or_else(
            || format!("the user presses key '{key}'"),
            |id| format!("the user presses key '{key}' on {}", target(id)),
        ),
        Event::DroppedOn { object: id, target } => {
            format!("{} is dropped on {}", object(id), object(target))
        }
        Event::ObjectsIntersect { a, b } => format!("{} intersects {}", object(a), object(b)),
        Event::ObjectsStopIntersecting { a, b } => {
            format!("{} stops intersecting {}", object(a), object(b))
        }
        Event::Submit => "the user submits".to_owned(),
        Event::ChoiceSelected { choice } => choice
            .as_deref()
            .and_then(|id| slide.question.as_ref()?.choices.iter().find(|c| c.id == id))
            .map_or_else(
                || "the user selects a choice".to_owned(),
                |c| format!("the user selects the choice \"{}\"", short(&c.text)),
            ),
        Event::AnimationCompletes { object: id, path } => path.as_deref().map_or_else(
            || format!("{}'s entrance finishes", object(id)),
            |path| {
                format!(
                    "{} finishes moving along {}",
                    object(id),
                    path_words(slide, id, path)
                )
            },
        ),
        Event::MarkerOpened { object: id } => format!("{} opens", object(id)),
        Event::MarkerClosed { object: id } => format!("{} closes", object(id)),
        Event::TimerEnds { timer } => format!("timer {} ends", object(timer)),
    }
}

/// Words for a condition nested `depth` deep; past the validator's limit the
/// tree is cut with `...`, so a hostile tree cannot overflow the stack.
fn condition_words(slide: &Slide, condition: &Condition, depth: usize) -> String {
    if depth > crate::MAX_CONDITION_DEPTH {
        return "...".to_owned();
    }
    let join = |parts: &[Condition], glue: &str, empty: &str| {
        if parts.is_empty() {
            return empty.to_owned();
        }
        let mut out = String::new();
        for part in parts {
            if !out.is_empty() {
                out.push_str(glue);
            }
            if out.len() > MAX_CONDITION_BYTES {
                out.push_str("...");
                break;
            }
            out.push_str(&condition_words(slide, part, depth.saturating_add(1)));
        }
        out
    };
    match condition {
        Condition::All(parts) => join(parts, " and ", "all()"),
        Condition::Any(parts) => join(parts, " or ", "any()"),
        Condition::Not(inner) => format!(
            "not ({})",
            condition_words(slide, inner, depth.saturating_add(1))
        ),
        Condition::Compare {
            variable,
            op,
            value,
        } => {
            let op = match op {
                CmpOp::Eq => "equals",
                CmpOp::Ne => "does not equal",
                CmpOp::Lt => "<",
                CmpOp::Le => "<=",
                CmpOp::Gt => ">",
                CmpOp::Ge => ">=",
                CmpOp::Contains => "contains",
                CmpOp::EqIgnoreCase => "equals (ignore case)",
                CmpOp::ContainsIgnoreCase => "contains (ignore case)",
                CmpOp::StartsWith => "starts with",
                CmpOp::StartsWithIgnoreCase => "starts with (ignore case)",
                CmpOp::EndsWith => "ends with",
                CmpOp::EndsWithIgnoreCase => "ends with (ignore case)",
                CmpOp::IsEmpty => return format!("{variable} is empty"),
            };
            format!("{variable} {op} {}", source_words(value))
        }
        Condition::ObjectState { object, state, is } => {
            let not = if *is { "" } else { "not " };
            format!(
                "{} is {not}{}",
                target_words(slide, object),
                state_words(state)
            )
        }
        Condition::ObjectVisited { object, is } => {
            let not = if *is { "" } else { "not " };
            format!("{} has {not}been visited", target_words(slide, object))
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn course() -> Course {
        Course::from_json(
            r#"{"schema_version":1,"id":"c","title":"C","variables":[{"name":"score","value":0}],
            "scenes":[{"id":"sc","title":"Start","slides":[
              {"id":"a","title":"Welcome","objects":[
                {"id":"b1","name":"Go","kind":{"type":"button","label":"Go"},"frame":{"x":0,"y":0,"w":10,"h":10}}
              ],"layers":[{"id":"l1","name":"Help","objects":[]}],"triggers":[
                {"when":{"event":"click","object":"b1"},"action":{"action":"jump_to_slide","target":{"id":"b"}},
                 "condition":{"compare":{"variable":"score","op":"gt","value":3}}},
                {"when":{"event":"timeline_starts"},"action":{"action":"show_layer","layer":"l1"},"disabled":true}
              ]},
              {"id":"b","title":"Details","objects":[]}
            ]}]}"#,
        )
        .expect("course")
    }

    #[test]
    fn unnamed_objects_states_and_background_audio_read_as_in_the_editor() {
        let course = Course::from_json(
            r#"{"schema_version":1,"id":"c","title":"C",
            "scenes":[{"id":"sc","title":"Start","slides":[
              {"id":"a","title":"Welcome","objects":[
                {"id":"b1","kind":{"type":"button","label":""},"frame":{"x":0,"y":0,"w":10,"h":10}},
                {"id":"b2","kind":{"type":"button","label":"Send"},"frame":{"x":0,"y":0,"w":10,"h":10}}
              ],"triggers":[
                {"when":{"event":"click","object":"b1"},"action":{"action":"change_state","object":"b2","state":"drop_correct"}},
                {"when":{"event":"media_ends","object":"Course.BackgroundAudio"},"action":{"action":"pause_media","object":"Course.BackgroundAudio"}}
              ]}
            ]}]}"#,
        )
        .expect("course");
        let slide = course.slide("a").expect("slide");
        let words: Vec<String> = slide
            .triggers
            .iter()
            .map(|t| trigger_sentence(&course, slide, t))
            .collect();
        assert_eq!(
            words,
            [
                "Set Send state to Drop correct when the user clicks Button 1",
                "Pause media background audio when media ends on background audio",
            ]
        );
    }

    #[test]
    fn ids_resolve_to_names_and_the_condition_follows() {
        let course = course();
        let slide = course.slide("a").expect("slide");
        let words: Vec<String> = slide
            .triggers
            .iter()
            .map(|t| trigger_sentence(&course, slide, t))
            .collect();
        assert_eq!(
            words,
            [
                "Jump to slide Details when the user clicks Go if score > 3",
                "Show layer Help when the timeline starts (disabled)",
            ]
        );
    }
}
