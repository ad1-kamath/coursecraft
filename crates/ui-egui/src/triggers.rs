//! Triggers bottom panel and Trigger Editor dialog.

use crate::dialog::Dialog;
use coursecraft_course::{
    Action, BACKGROUND_AUDIO_ID, BUILTIN_STATES, CmpOp, CompletionStatus, Condition, Course, Event,
    Slide, SlideTarget, Trigger, Value, ValueKind, ValueSource, VarOp,
};
use egui::{DragValue, RichText, ScrollArea, TextEdit, Ui};
use serde_json::Value as Json;

/// Helper to get the display name of an object or interactive group
/// (its name if non-empty, otherwise its id).
#[must_use]
pub fn object_name(slide: &Slide, obj_id: &str) -> String {
    for obj in &slide.objects {
        if obj.id == obj_id {
            if !obj.name.trim().is_empty() {
                return obj.name.clone();
            }
            return obj.id.clone();
        }
    }
    for layer in &slide.layers {
        for obj in &layer.objects {
            if obj.id == obj_id {
                if !obj.name.trim().is_empty() {
                    return obj.name.clone();
                }
                return obj.id.clone();
            }
        }
    }
    if let Some((group, _)) = slide.interactive_group(obj_id) {
        if !group.name.trim().is_empty() {
            return group.name.clone();
        }
        return group.id.clone();
    }
    obj_id.to_owned()
}

/// Every object on the slide, base layer first then layers in authored order.
pub(crate) fn all_objects(slide: &Slide) -> Vec<&coursecraft_course::Object> {
    slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
        .collect()
}

pub(crate) fn is_media_object(obj: &coursecraft_course::Object) -> bool {
    matches!(
        obj.kind,
        coursecraft_course::ObjectKind::Audio { .. }
            | coursecraft_course::ObjectKind::Video { .. }
            | coursecraft_course::ObjectKind::Lottie { .. }
    )
}

fn first_media_object_id(slide: &Slide, course: &Course) -> Option<String> {
    all_objects(slide)
        .into_iter()
        .find(|obj| is_media_object(obj))
        .map(|obj| obj.id.clone())
        .or_else(|| {
            course
                .background_audio
                .as_ref()
                .map(|_| BACKGROUND_AUDIO_ID.to_owned())
        })
}

fn is_valid_media_target(slide: &Slide, course: &Course, id: &str) -> bool {
    (id == BACKGROUND_AUDIO_ID && course.background_audio.is_some())
        || all_objects(slide)
            .into_iter()
            .any(|obj| obj.id == id && is_media_object(obj))
}

pub(crate) fn is_marker_object(obj: &coursecraft_course::Object) -> bool {
    matches!(obj.kind, coursecraft_course::ObjectKind::Marker { .. })
}

fn first_marker_object_id(slide: &Slide) -> Option<String> {
    all_objects(slide)
        .into_iter()
        .find(|obj| is_marker_object(obj))
        .map(|obj| obj.id.clone())
}

fn is_valid_marker_target(slide: &Slide, id: &str) -> bool {
    all_objects(slide)
        .into_iter()
        .any(|obj| obj.id == id && is_marker_object(obj))
}

pub(crate) fn slide_timer_remaining_vars(slide: &Slide) -> Vec<String> {
    all_objects(slide)
        .into_iter()
        .filter(|obj| matches!(obj.kind, coursecraft_course::ObjectKind::Timer { .. }))
        .map(|obj| coursecraft_course::timer_remaining_variable(&obj.id))
        .collect()
}

pub(crate) fn resolve_var_kind(var_name: &str, slide: &Slide, course: &Course) -> ValueKind {
    coursecraft_course::builtin_variable_kind(var_name)
        .or_else(|| {
            slide_timer_remaining_vars(slide)
                .iter()
                .any(|v| v == var_name)
                .then_some(ValueKind::Number)
        })
        .or_else(|| course.variable(var_name).map(|v| v.value.kind()))
        .unwrap_or(ValueKind::Number)
}

/// Every interactive group on the slide, base layer first then layers in authored order.
pub(crate) fn all_interactive_groups(slide: &Slide) -> Vec<&coursecraft_course::Group> {
    slide
        .groups
        .iter()
        .chain(slide.layers.iter().flat_map(|layer| layer.groups.iter()))
        .filter(|g| g.interactive)
        .collect()
}

/// Default trigger target for the current editor selection: when a single
/// complete interactive group is selected, target that group id; otherwise
/// target the primary selected object.
#[must_use]
pub(crate) fn default_trigger_target(
    selection: &crate::Selection,
    course: &Course,
    slide: &Slide,
) -> Option<String> {
    if selection.is_one_group(course)
        && let Some(primary) = selection.object.as_deref()
        && let Some((obj, _)) = slide.object(primary)
        && let Some(group_id) = obj.group.as_deref()
        && slide.interactive_group(group_id).is_some()
    {
        return Some(group_id.to_owned());
    }
    selection.object.clone()
}

/// States available for a trigger target (object or interactive group) in
/// `ChangeState` actions and `StateIs` conditions. Matches `Object::has_state`
/// and `Slide::group_has_state`.
pub(crate) fn available_states_for_target(slide: &Slide, target_id: &str) -> Vec<String> {
    if slide.interactive_group(target_id).is_some() {
        let mut states = vec![
            "normal".to_owned(),
            "hidden".to_owned(),
            "disabled".to_owned(),
        ];
        let mut extra: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for member in slide.group_members(target_id) {
            for s in &member.states {
                if !matches!(s.name.as_str(), "normal" | "hidden" | "disabled") {
                    extra.insert(s.name.clone());
                }
            }
        }
        states.extend(extra);
        return states;
    }
    let mut available_states: Vec<String> = vec!["normal".to_owned(), "hidden".to_owned()];
    if let Some((obj, _)) = slide.object(target_id) {
        for s in &obj.states {
            if !available_states.contains(&s.name) {
                available_states.push(s.name.clone());
            }
        }
    }
    available_states
}

/// States available for `Event::StateChanges`, which also fires on automatic
/// built-in states (hover, down, visited, selected, disabled).
pub(crate) fn available_states_for_state_change_event(
    slide: &Slide,
    target_id: &str,
) -> Vec<String> {
    if slide.interactive_group(target_id).is_some() {
        return available_states_for_target(slide, target_id);
    }
    let mut available_states: Vec<String> =
        BUILTIN_STATES.iter().map(|s| (*s).to_owned()).collect();
    if let Some((obj, _)) = slide.object(target_id) {
        for s in &obj.states {
            if !available_states.contains(&s.name) {
                available_states.push(s.name.clone());
            }
        }
    }
    available_states
}

/// Display name used inside readable trigger descriptions: uses `object_label`
/// for interactive groups so button groups stay distinct from plain objects.
pub(crate) fn target_display_name(slide: &Slide, target_id: &str) -> String {
    if slide.interactive_group(target_id).is_some() {
        object_label(slide, target_id)
    } else {
        object_name(slide, target_id)
    }
}

/// Maximum popup height for long combo lists: most of the window, so every entry is reachable
/// without relying on scrolling (the popup still scrolls when the window is smaller).
#[must_use]
pub fn combo_popup_height(ctx: &egui::Context) -> f32 {
    (ctx.content_rect().height() * 0.90).max(200.0)
}

/// A [`egui::ComboBox`] whose popup is tall enough to show long lists in full and has a minimum width.
fn tall_combo<'a>(ui: &Ui, id_salt: impl egui::AsIdSalt) -> egui::ComboBox<'a> {
    crate::widgets::styled_combo(ui, id_salt, 140.0).height(combo_popup_height(ui.ctx()))
}

/// Display name of a layer on `slide` (its name if non-empty, otherwise its id).
#[must_use]
pub fn layer_name(slide: &Slide, layer_id: &str) -> String {
    match slide.layer(layer_id) {
        Some(l) if !l.name.trim().is_empty() => l.name.clone(),
        _ => layer_id.to_owned(),
    }
}

/// Picker label for an object or interactive group: its name, plus ` (layer name)`
/// for objects on a layer, or ` (button group)` / ` (button group, layer name)` for
/// interactive groups. Used for both the open list and the closed combo so they
/// always agree.
#[must_use]
pub fn object_label(slide: &Slide, obj_id: &str) -> String {
    if let Some((group, owner)) = slide.interactive_group(obj_id) {
        let base = if !group.name.trim().is_empty() {
            group.name.as_str()
        } else {
            group.id.as_str()
        };
        return match owner {
            Some(layer_id) => crate::i18n::translate_with(
                "{name} (button group, {layer})",
                &[("name", base), ("layer", &layer_name(slide, layer_id))],
            ),
            None => crate::i18n::translate_with("{name} (button group)", &[("name", base)]),
        };
    }
    for l in &slide.layers {
        if l.objects.iter().any(|o| o.id == obj_id) {
            return crate::i18n::translate_with(
                "{name} ({layer})",
                &[
                    ("name", &object_name(slide, obj_id)),
                    ("layer", &layer_name(slide, &l.id)),
                ],
            );
        }
    }
    object_name(slide, obj_id)
}

/// Picker label for a media object, including the reserved background track.
#[must_use]
pub fn media_object_label(slide: &Slide, obj_id: &str) -> String {
    if obj_id == BACKGROUND_AUDIO_ID {
        tl!("Background audio").to_string()
    } else {
        object_label(slide, obj_id)
    }
}

pub(crate) fn media_object_name(slide: &Slide, obj_id: &str) -> String {
    if obj_id == BACKGROUND_AUDIO_ID {
        tl!("background audio").to_owned()
    } else {
        object_name(slide, obj_id)
    }
}

/// Picker label for a slide: `title (id)`, or the id alone when the slide is unknown.
#[must_use]
pub fn slide_label(course: &Course, slide_id: &str) -> String {
    match course.slide(slide_id) {
        Some(sl) => {
            crate::i18n::translate_with("{title} ({id})", &[("title", &sl.title), ("id", &sl.id)])
        }
        None => slide_id.to_owned(),
    }
}

/// Display title of a slide, falling back to `slide_id` if missing or blank.
pub(crate) fn slide_title_or_id(course: &Course, slide_id: &str) -> String {
    match course.slide(slide_id) {
        Some(sl) if !sl.title.trim().is_empty() => sl.title.clone(),
        _ => slide_id.to_owned(),
    }
}

/// Display title of a scene, falling back to `scene_id` if missing or blank.
pub(crate) fn scene_title_or_id(course: &Course, scene_id: &str) -> String {
    course
        .scenes
        .iter()
        .find(|s| s.id == scene_id)
        .filter(|s| !s.title.trim().is_empty())
        .map_or_else(|| scene_id.to_owned(), |s| s.title.clone())
}

/// Describe a Value for display.
#[must_use]
pub fn describe_value(value: &Value) -> String {
    match value {
        Value::Bool(true) => tl!("true").to_owned(),
        Value::Bool(false) => tl!("false").to_owned(),
        Value::Number(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        Value::Text(t) => format!("\"{t}\""),
    }
}

#[must_use]
pub fn describe_value_source(source: &ValueSource) -> String {
    match source {
        ValueSource::Constant(v) => describe_value(v),
        ValueSource::Variable { variable } => variable.clone(),
        ValueSource::Random { random } => random.whole_bounds().map_or_else(
            || tl!("a random number").to_owned(),
            |(lo, hi)| {
                crate::i18n::translate_with(
                    "a random number from {lo} to {hi}",
                    &[("lo", &lo.to_string()), ("hi", &hi.to_string())],
                )
            },
        ),
    }
}

/// One clickable placeholder span recorded while substituting a trigger sentence template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RenderedSpan {
    pub(crate) kind: crate::triggers_inline::InlineSlotKind,
    pub(crate) byte_range: std::ops::Range<usize>,
    pub(crate) missing: bool,
}

/// A rendered trigger sentence fragment with byte ranges of its clickable placeholder values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RenderedText {
    pub(crate) text: String,
    pub(crate) spans: Vec<RenderedSpan>,
}

pub(crate) enum RenderedArg<'a> {
    Text(&'a str),
    Slot {
        text: &'a str,
        kind: crate::triggers_inline::InlineSlotKind,
        missing: bool,
    },
    Nested(&'a RenderedText),
}

/// Substitute `{name}` placeholders in an already-localized template pattern while
/// recording the exact byte range of every `Slot` and shifting nested spans.
pub(crate) fn fmt_rendered_pattern(pat: &str, args: &[(&str, RenderedArg<'_>)]) -> RenderedText {
    let mut text = String::with_capacity(pat.len());
    let mut spans = Vec::new();
    let mut rest = pat;
    while let Some(open) = rest.find('{') {
        if let Some(before) = rest.get(..open) {
            text.push_str(before);
        }
        let Some(after_open) = rest.get(open + 1..) else {
            break;
        };
        let Some(close) = after_open.find('}') else {
            if let Some(tail) = rest.get(open..) {
                text.push_str(tail);
            }
            return RenderedText { text, spans };
        };
        let Some(name) = after_open.get(..close) else {
            break;
        };
        if let Some((_, arg)) = args.iter().find(|(k, _)| *k == name) {
            match arg {
                RenderedArg::Text(s) => text.push_str(s),
                RenderedArg::Slot {
                    text: s,
                    kind,
                    missing,
                } => {
                    let start = text.len();
                    let (shown, is_missing) = if s.trim().is_empty() {
                        (tl!("Choose…"), true)
                    } else {
                        (*s, *missing)
                    };
                    text.push_str(shown);
                    let end = text.len();
                    if end > start {
                        spans.push(RenderedSpan {
                            kind: *kind,
                            byte_range: start..end,
                            missing: is_missing,
                        });
                    }
                }
                RenderedArg::Nested(nested) => {
                    let offset = text.len();
                    text.push_str(&nested.text);
                    for sp in &nested.spans {
                        spans.push(RenderedSpan {
                            kind: sp.kind,
                            byte_range: (sp.byte_range.start + offset)
                                ..(sp.byte_range.end + offset),
                            missing: sp.missing,
                        });
                    }
                }
            }
        } else {
            text.push('{');
            text.push_str(name);
            text.push('}');
        }
        rest = after_open.get(close + 1..).unwrap_or("");
    }
    text.push_str(rest);
    RenderedText { text, spans }
}

pub(crate) fn fmt_rendered(template: &str, args: &[(&str, RenderedArg<'_>)]) -> RenderedText {
    fmt_rendered_pattern(tl!(template), args)
}

fn rendered_plain(template: &str) -> RenderedText {
    RenderedText {
        text: tl!(template).to_owned(),
        spans: Vec::new(),
    }
}

pub(crate) fn render_action(
    action: &Action,
    slide: &Slide,
    course: Option<&Course>,
) -> RenderedText {
    use crate::triggers_inline::{
        InlineSlotKind, is_valid_media_target, is_valid_object_or_group, is_valid_timer_target,
    };

    match action {
        Action::JumpToSlide { target } => match target {
            SlideTarget::Next => fmt_rendered(
                "Jump to {target}",
                &[(
                    "target",
                    RenderedArg::Slot {
                        text: tl!("next slide"),
                        kind: InlineSlotKind::ActionSlide,
                        missing: false,
                    },
                )],
            ),
            SlideTarget::Previous => fmt_rendered(
                "Jump to {target}",
                &[(
                    "target",
                    RenderedArg::Slot {
                        text: tl!("previous slide"),
                        kind: InlineSlotKind::ActionSlide,
                        missing: false,
                    },
                )],
            ),
            SlideTarget::LastVisited => fmt_rendered(
                "Jump to {target}",
                &[(
                    "target",
                    RenderedArg::Slot {
                        text: tl!("last visited slide"),
                        kind: InlineSlotKind::ActionSlide,
                        missing: false,
                    },
                )],
            ),
            SlideTarget::Id(sid) => {
                let name = course.map_or_else(|| sid.clone(), |c| slide_title_or_id(c, sid));
                let missing = course.is_some_and(|c| c.play_slide(sid).is_none());
                fmt_rendered(
                    "Jump to slide {slide}",
                    &[(
                        "slide",
                        RenderedArg::Slot {
                            text: &name,
                            kind: InlineSlotKind::ActionSlide,
                            missing,
                        },
                    )],
                )
            }
            SlideTarget::Scene(sid) => {
                let name = course.map_or_else(|| sid.clone(), |c| scene_title_or_id(c, sid));
                let missing = course.is_some_and(|c| !c.scenes.iter().any(|s| s.id == *sid));
                fmt_rendered(
                    "Jump to scene {scene}",
                    &[(
                        "scene",
                        RenderedArg::Slot {
                            text: &name,
                            kind: InlineSlotKind::ActionSlide,
                            missing,
                        },
                    )],
                )
            }
        },
        Action::ShowLayer { layer } => {
            let name = layer_name(slide, layer);
            fmt_rendered(
                "Show layer {layer}",
                &[(
                    "layer",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::ActionLayer,
                        missing: slide.layer(layer).is_none(),
                    },
                )],
            )
        }
        Action::HideLayer { layer } => match layer {
            Some(l) => {
                let name = layer_name(slide, l);
                fmt_rendered(
                    "Hide layer {layer}",
                    &[(
                        "layer",
                        RenderedArg::Slot {
                            text: &name,
                            kind: InlineSlotKind::ActionLayer,
                            missing: slide.layer(l).is_none(),
                        },
                    )],
                )
            }
            None => fmt_rendered(
                "Hide {layer}",
                &[(
                    "layer",
                    RenderedArg::Slot {
                        text: tc!("timeline target", "this layer"),
                        kind: InlineSlotKind::ActionLayer,
                        missing: false,
                    },
                )],
            ),
        },
        Action::ChangeState { object, state } => {
            let obj = target_display_name(slide, object);
            let state_missing = !available_states_for_target(slide, object)
                .iter()
                .any(|s| s == state);
            fmt_rendered(
                "Set {object} state to {state}",
                &[
                    (
                        "object",
                        RenderedArg::Slot {
                            text: &obj,
                            kind: InlineSlotKind::ActionObject,
                            missing: !is_valid_object_or_group(slide, object),
                        },
                    ),
                    (
                        "state",
                        RenderedArg::Slot {
                            text: state,
                            kind: InlineSlotKind::ActionState,
                            missing: state_missing,
                        },
                    ),
                ],
            )
        }
        Action::SetVariable {
            variable,
            op,
            value,
        } => {
            let var_missing = course.is_some_and(|c| c.variable(variable).is_none());
            let val_is_const = matches!(value, Some(ValueSource::Constant(_)))
                || (value.is_none() && *op != VarOp::Assign);
            let val_text = match value {
                Some(v) => describe_value_source(v),
                None => "1".to_owned(),
            };
            let val_arg = if val_is_const {
                RenderedArg::Slot {
                    text: &val_text,
                    kind: InlineSlotKind::ActionValue,
                    missing: false,
                }
            } else {
                RenderedArg::Text(&val_text)
            };
            let var_arg = RenderedArg::Slot {
                text: variable,
                kind: InlineSlotKind::ActionVariable,
                missing: var_missing,
            };
            match op {
                VarOp::Assign => match value {
                    Some(_) => fmt_rendered(
                        "Set {variable} = {value}",
                        &[("variable", var_arg), ("value", val_arg)],
                    ),
                    None => fmt_rendered("Set {variable}", &[("variable", var_arg)]),
                },
                VarOp::Add => fmt_rendered(
                    "Set {variable} + {value}",
                    &[("variable", var_arg), ("value", val_arg)],
                ),
                VarOp::Subtract => fmt_rendered(
                    "Set {variable} - {value}",
                    &[("variable", var_arg), ("value", val_arg)],
                ),
                VarOp::Multiply => fmt_rendered(
                    "Set {variable} * {value}",
                    &[("variable", var_arg), ("value", val_arg)],
                ),
                VarOp::Divide => fmt_rendered(
                    "Set {variable} / {value}",
                    &[("variable", var_arg), ("value", val_arg)],
                ),
                VarOp::Toggle => fmt_rendered("Toggle {variable}", &[("variable", var_arg)]),
            }
        }
        Action::PlayMedia { object } => {
            let name = media_object_name(slide, object);
            let missing = !is_valid_media_target(slide, course, object);
            fmt_rendered(
                "Play media {media}",
                &[(
                    "media",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::ActionObject,
                        missing,
                    },
                )],
            )
        }
        Action::PauseMedia { object } => {
            let name = media_object_name(slide, object);
            let missing = !is_valid_media_target(slide, course, object);
            fmt_rendered(
                "Pause media {media}",
                &[(
                    "media",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::ActionObject,
                        missing,
                    },
                )],
            )
        }
        Action::ToggleMedia { object } => {
            let name = media_object_name(slide, object);
            let missing = !is_valid_media_target(slide, course, object);
            fmt_rendered(
                "Play/pause media {media}",
                &[(
                    "media",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::ActionObject,
                        missing,
                    },
                )],
            )
        }
        Action::StopMedia { object } => {
            let name = media_object_name(slide, object);
            let missing = !is_valid_media_target(slide, course, object);
            fmt_rendered(
                "Stop media {media}",
                &[(
                    "media",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::ActionObject,
                        missing,
                    },
                )],
            )
        }
        Action::PauseTimeline { timeline } => match timeline {
            Some(coursecraft_course::TimelineTarget::Layer(id)) => {
                let name = layer_name(slide, id);
                fmt_rendered(
                    "Pause timeline of layer {layer}",
                    &[(
                        "layer",
                        RenderedArg::Slot {
                            text: &name,
                            kind: InlineSlotKind::ActionLayer,
                            missing: slide.layer(id).is_none(),
                        },
                    )],
                )
            }
            Some(coursecraft_course::TimelineTarget::Slide) => fmt_rendered(
                "Pause {timeline}",
                &[(
                    "timeline",
                    RenderedArg::Slot {
                        text: tc!("timeline target", "slide timeline"),
                        kind: InlineSlotKind::ActionLayer,
                        missing: false,
                    },
                )],
            ),
            None => fmt_rendered(
                "Pause {timeline}",
                &[(
                    "timeline",
                    RenderedArg::Slot {
                        text: tc!("timeline target", "timeline"),
                        kind: InlineSlotKind::ActionLayer,
                        missing: false,
                    },
                )],
            ),
        },
        Action::ResumeTimeline { timeline } => match timeline {
            Some(coursecraft_course::TimelineTarget::Layer(id)) => {
                let name = layer_name(slide, id);
                fmt_rendered(
                    "Resume timeline of layer {layer}",
                    &[(
                        "layer",
                        RenderedArg::Slot {
                            text: &name,
                            kind: InlineSlotKind::ActionLayer,
                            missing: slide.layer(id).is_none(),
                        },
                    )],
                )
            }
            Some(coursecraft_course::TimelineTarget::Slide) => fmt_rendered(
                "Resume {timeline}",
                &[(
                    "timeline",
                    RenderedArg::Slot {
                        text: tc!("timeline target", "slide timeline"),
                        kind: InlineSlotKind::ActionLayer,
                        missing: false,
                    },
                )],
            ),
            None => fmt_rendered(
                "Resume {timeline}",
                &[(
                    "timeline",
                    RenderedArg::Slot {
                        text: tc!("timeline target", "timeline"),
                        kind: InlineSlotKind::ActionLayer,
                        missing: false,
                    },
                )],
            ),
        },
        Action::SubmitQuestion => rendered_plain("Submit question"),
        Action::SubmitResults => rendered_plain("Submit results"),
        Action::RetryQuiz => rendered_plain("Retry quiz"),
        Action::ReviewQuiz => rendered_plain("Review quiz"),
        Action::ExitReview => rendered_plain("Exit review"),
        Action::PrintSlide => rendered_plain("Print slide"),
        Action::CompleteCourse { status } => {
            let s = match status {
                CompletionStatus::Passed => tc!("completion status", "passed"),
                CompletionStatus::Failed => tc!("completion status", "failed"),
                CompletionStatus::Completed => tc!("completion status", "completed"),
                CompletionStatus::Incomplete => tc!("completion status", "incomplete"),
            };
            fmt_rendered(
                "Complete course with status {status}",
                &[("status", RenderedArg::Text(s))],
            )
        }
        Action::ExitCourse => rendered_plain("Exit course"),
        Action::RestartCourse => rendered_plain("Restart course"),
        Action::OpenUrl { url } => {
            fmt_rendered("Open URL {url}", &[("url", RenderedArg::Text(url))])
        }
        Action::MoveOnPath { object, path } => {
            let name = object_name(slide, object);
            let missing = !slide
                .object(object)
                .is_some_and(|(o, _)| !o.motion_paths.is_empty());
            fmt_rendered(
                "Move {object} along {path}",
                &[
                    (
                        "object",
                        RenderedArg::Slot {
                            text: &name,
                            kind: InlineSlotKind::ActionObject,
                            missing,
                        },
                    ),
                    ("path", RenderedArg::Text(path)),
                ],
            )
        }
        Action::MoveToStart { object, .. } => {
            let name = object_name(slide, object);
            fmt_rendered(
                "Move {object} back to start",
                &[(
                    "object",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::ActionObject,
                        missing: slide.object(object).is_none(),
                    },
                )],
            )
        }
        Action::Emphasize { object, emphasis } => {
            let name = object_name(slide, object);
            let effect = coursecraft_course::emphasis_def(&emphasis.effect.id)
                .map_or(emphasis.effect.id.as_str(), |d| tl!(d.label));
            let missing = slide.object(object).is_none_or(|(o, _)| {
                matches!(o.kind, coursecraft_course::ObjectKind::Spotlight { .. })
            });
            fmt_rendered(
                "Emphasize {object} with {effect}",
                &[
                    (
                        "object",
                        RenderedArg::Slot {
                            text: &name,
                            kind: InlineSlotKind::ActionObject,
                            missing,
                        },
                    ),
                    ("effect", RenderedArg::Text(effect)),
                ],
            )
        }
        Action::RunJavaScript { code } => {
            let first = code.lines().next().unwrap_or_default().trim();
            if first.is_empty() {
                rendered_plain("Run JavaScript")
            } else {
                fmt_rendered(
                    "Run JavaScript: {code}",
                    &[("code", RenderedArg::Text(first))],
                )
            }
        }
        Action::LightboxSlide { slide: target } => {
            let name = course.map_or_else(|| target.clone(), |c| slide_title_or_id(c, target));
            let missing =
                course.is_some_and(|c| target == &slide.id || c.play_slide(target).is_none());
            fmt_rendered(
                "Show slide {slide} in a lightbox",
                &[(
                    "slide",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::ActionSlide,
                        missing,
                    },
                )],
            )
        }
        Action::CloseLightbox => rendered_plain("Close lightbox"),
        Action::StartTimer { timer } => {
            let name = object_name(slide, timer);
            fmt_rendered(
                "Start timer {timer}",
                &[(
                    "timer",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::ActionObject,
                        missing: !is_valid_timer_target(slide, timer),
                    },
                )],
            )
        }
        Action::PauseTimer { timer } => {
            let name = object_name(slide, timer);
            fmt_rendered(
                "Pause timer {timer}",
                &[(
                    "timer",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::ActionObject,
                        missing: !is_valid_timer_target(slide, timer),
                    },
                )],
            )
        }
        Action::ResetTimer { timer } => {
            let name = object_name(slide, timer);
            fmt_rendered(
                "Reset timer {timer}",
                &[(
                    "timer",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::ActionObject,
                        missing: !is_valid_timer_target(slide, timer),
                    },
                )],
            )
        }
    }
}

/// Describe an Action as a human-readable sentence fragment.
#[must_use]
pub fn describe_action(action: &Action, slide: &Slide) -> String {
    render_action(action, slide, None).text
}

/// Describe an Action with course context so slide and scene ids resolve to titles.
#[must_use]
pub fn describe_action_with_course(action: &Action, slide: &Slide, course: &Course) -> String {
    render_action(action, slide, Some(course)).text
}

pub(crate) fn render_event(event: &Event, slide: &Slide, course: Option<&Course>) -> RenderedText {
    use crate::triggers_inline::{
        InlineSlotKind, is_valid_marker_target, is_valid_media_target, is_valid_object_or_group,
        is_valid_timer_target, is_valid_video_with_cues,
    };

    match event {
        Event::TimelineStarts { layer } => match layer {
            Some(l) => {
                let name = layer_name(slide, l);
                fmt_rendered(
                    "timeline starts on layer {layer}",
                    &[(
                        "layer",
                        RenderedArg::Slot {
                            text: &name,
                            kind: InlineSlotKind::EventLayer,
                            missing: slide.layer(l).is_none(),
                        },
                    )],
                )
            }
            None => fmt_rendered(
                "the {timeline} starts",
                &[(
                    "timeline",
                    RenderedArg::Slot {
                        text: tc!("timeline target", "timeline"),
                        kind: InlineSlotKind::EventLayer,
                        missing: false,
                    },
                )],
            ),
        },
        Event::TimelineEnds { layer } => match layer {
            Some(l) => {
                let name = layer_name(slide, l);
                fmt_rendered(
                    "timeline ends on layer {layer}",
                    &[(
                        "layer",
                        RenderedArg::Slot {
                            text: &name,
                            kind: InlineSlotKind::EventLayer,
                            missing: slide.layer(l).is_none(),
                        },
                    )],
                )
            }
            None => fmt_rendered(
                "the {timeline} ends",
                &[(
                    "timeline",
                    RenderedArg::Slot {
                        text: tc!("timeline target", "timeline"),
                        kind: InlineSlotKind::EventLayer,
                        missing: false,
                    },
                )],
            ),
        },
        Event::TimelineReaches { ms, layer, cue } => {
            let cue_label = cue.as_deref().map(|cid| {
                let cues = match layer.as_deref() {
                    Some(l) => slide.layer(l).map_or(&[][..], |l| l.cue_points.as_slice()),
                    None => slide.cue_points.as_slice(),
                };
                cues.iter().find(|c| c.id == cid).map_or_else(
                    || cid.to_owned(),
                    |c| crate::i18n::translate_with("cue \"{name}\"", &[("name", &c.name)]),
                )
            });
            let ms_str = ms.to_string();
            match (layer, cue_label) {
                (Some(l), Some(c)) => {
                    let name = layer_name(slide, l);
                    fmt_rendered(
                        "timeline reaches {cue} on layer {layer}",
                        &[
                            ("cue", RenderedArg::Text(&c)),
                            (
                                "layer",
                                RenderedArg::Slot {
                                    text: &name,
                                    kind: InlineSlotKind::EventLayer,
                                    missing: slide.layer(l).is_none(),
                                },
                            ),
                        ],
                    )
                }
                (None, Some(c)) => fmt_rendered(
                    "{timeline} reaches {cue}",
                    &[
                        (
                            "timeline",
                            RenderedArg::Slot {
                                text: tc!("timeline target", "timeline"),
                                kind: InlineSlotKind::EventLayer,
                                missing: false,
                            },
                        ),
                        ("cue", RenderedArg::Text(&c)),
                    ],
                ),
                (Some(l), None) => {
                    let name = layer_name(slide, l);
                    fmt_rendered(
                        "timeline reaches {ms}ms on layer {layer}",
                        &[
                            ("ms", RenderedArg::Text(&ms_str)),
                            (
                                "layer",
                                RenderedArg::Slot {
                                    text: &name,
                                    kind: InlineSlotKind::EventLayer,
                                    missing: slide.layer(l).is_none(),
                                },
                            ),
                        ],
                    )
                }
                (None, None) => fmt_rendered(
                    "{timeline} reaches {ms}ms",
                    &[
                        (
                            "timeline",
                            RenderedArg::Slot {
                                text: tc!("timeline target", "timeline"),
                                kind: InlineSlotKind::EventLayer,
                                missing: false,
                            },
                        ),
                        ("ms", RenderedArg::Text(&ms_str)),
                    ],
                ),
            }
        }
        Event::Click { object } => {
            let name = target_display_name(slide, object);
            fmt_rendered(
                "the user clicks {object}",
                &[(
                    "object",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::EventObject,
                        missing: !is_valid_object_or_group(slide, object),
                    },
                )],
            )
        }
        Event::DoubleClick { object } => {
            let name = target_display_name(slide, object);
            fmt_rendered(
                "the user double-clicks {object}",
                &[(
                    "object",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::EventObject,
                        missing: !is_valid_object_or_group(slide, object),
                    },
                )],
            )
        }
        Event::ClickOutside { object } => {
            let name = target_display_name(slide, object);
            fmt_rendered(
                "the user clicks outside of {object}",
                &[(
                    "object",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::EventObject,
                        missing: !is_valid_object_or_group(slide, object),
                    },
                )],
            )
        }
        Event::HoverStart {
            object,
            restore_on_end,
        } => {
            let name = target_display_name(slide, object);
            let template = if *restore_on_end {
                "the user hovers over {object} (restore when the mouse leaves)"
            } else {
                "the user hovers over {object}"
            };
            fmt_rendered(
                template,
                &[(
                    "object",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::EventObject,
                        missing: !is_valid_object_or_group(slide, object),
                    },
                )],
            )
        }
        Event::HoverEnd { object } => {
            let name = target_display_name(slide, object);
            fmt_rendered(
                "the user stops hovering over {object}",
                &[(
                    "object",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::EventObject,
                        missing: !is_valid_object_or_group(slide, object),
                    },
                )],
            )
        }
        Event::VariableChanges { variable } => {
            let missing = course.is_some_and(|c| {
                c.variable(variable).is_none()
                    && coursecraft_course::builtin_variable_kind(variable).is_none()
                    && !slide_timer_remaining_vars(slide)
                        .iter()
                        .any(|v| v == variable)
            });
            fmt_rendered(
                "{variable} changes",
                &[(
                    "variable",
                    RenderedArg::Slot {
                        text: variable,
                        kind: InlineSlotKind::EventVariable,
                        missing,
                    },
                )],
            )
        }
        Event::StateChanges { object, to } => {
            let name = target_display_name(slide, object);
            let obj_arg = RenderedArg::Slot {
                text: &name,
                kind: InlineSlotKind::EventObject,
                missing: !is_valid_object_or_group(slide, object),
            };
            match to {
                Some(st) => {
                    let state_missing = !available_states_for_state_change_event(slide, object)
                        .iter()
                        .any(|s| s == st);
                    fmt_rendered(
                        "{object} state changes to {state}",
                        &[
                            ("object", obj_arg),
                            (
                                "state",
                                RenderedArg::Slot {
                                    text: st,
                                    kind: InlineSlotKind::EventState,
                                    missing: state_missing,
                                },
                            ),
                        ],
                    )
                }
                None => fmt_rendered("{object} state changes", &[("object", obj_arg)]),
            }
        }
        Event::MediaEnds { object } => {
            let name = media_object_name(slide, object);
            let missing = !is_valid_media_target(slide, course, object);
            fmt_rendered(
                "media ends on {media}",
                &[(
                    "media",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::EventObject,
                        missing,
                    },
                )],
            )
        }
        Event::CueReached { object, cue } => {
            let cue_label = all_objects(slide)
                .into_iter()
                .find(|o| o.id == *object)
                .and_then(|o| match &o.kind {
                    coursecraft_course::ObjectKind::Video { cues, .. } => {
                        cues.iter().find(|c| c.id == *cue)
                    }
                    _ => None,
                })
                .filter(|c| !c.name.trim().is_empty())
                .map_or_else(|| cue.clone(), |c| format!("\"{}\"", c.name));
            let name = object_name(slide, object);
            fmt_rendered(
                "cue {cue} is reached on {object}",
                &[
                    ("cue", RenderedArg::Text(&cue_label)),
                    (
                        "object",
                        RenderedArg::Slot {
                            text: &name,
                            kind: InlineSlotKind::EventObject,
                            missing: !is_valid_video_with_cues(slide, object),
                        },
                    ),
                ],
            )
        }
        Event::KeyPressed { key, object } => match object {
            Some(obj) => {
                let name = target_display_name(slide, obj);
                fmt_rendered(
                    "the user presses key '{key}' on {object}",
                    &[
                        ("key", RenderedArg::Text(key)),
                        (
                            "object",
                            RenderedArg::Slot {
                                text: &name,
                                kind: InlineSlotKind::EventObject,
                                missing: !is_valid_object_or_group(slide, obj),
                            },
                        ),
                    ],
                )
            }
            None => fmt_rendered(
                "the user presses key '{key}'",
                &[("key", RenderedArg::Text(key))],
            ),
        },
        Event::DroppedOn { object, target } => {
            let obj_name = object_name(slide, object);
            let tgt_name = object_name(slide, target);
            let obj_missing = slide.object(object).is_none_or(|(o, _)| o.drag.is_none());
            fmt_rendered(
                "{object} is dropped on {target}",
                &[
                    (
                        "object",
                        RenderedArg::Slot {
                            text: &obj_name,
                            kind: InlineSlotKind::EventObject,
                            missing: obj_missing,
                        },
                    ),
                    (
                        "target",
                        RenderedArg::Slot {
                            text: &tgt_name,
                            kind: InlineSlotKind::EventSecondObject,
                            missing: slide.object(target).is_none(),
                        },
                    ),
                ],
            )
        }
        Event::ObjectsIntersect { a, b } => {
            let a_name = object_name(slide, a);
            let b_name = object_name(slide, b);
            fmt_rendered(
                "{first} intersects {second}",
                &[
                    (
                        "first",
                        RenderedArg::Slot {
                            text: &a_name,
                            kind: InlineSlotKind::EventObject,
                            missing: slide.object(a).is_none(),
                        },
                    ),
                    (
                        "second",
                        RenderedArg::Slot {
                            text: &b_name,
                            kind: InlineSlotKind::EventSecondObject,
                            missing: slide.object(b).is_none(),
                        },
                    ),
                ],
            )
        }
        Event::ObjectsStopIntersecting { a, b } => {
            let a_name = object_name(slide, a);
            let b_name = object_name(slide, b);
            fmt_rendered(
                "{first} stops intersecting {second}",
                &[
                    (
                        "first",
                        RenderedArg::Slot {
                            text: &a_name,
                            kind: InlineSlotKind::EventObject,
                            missing: slide.object(a).is_none(),
                        },
                    ),
                    (
                        "second",
                        RenderedArg::Slot {
                            text: &b_name,
                            kind: InlineSlotKind::EventSecondObject,
                            missing: slide.object(b).is_none(),
                        },
                    ),
                ],
            )
        }
        Event::Submit => rendered_plain("the user submits"),
        Event::ChoiceSelected { choice } => match choice
            .as_deref()
            .and_then(|id| slide.question.as_ref()?.choices.iter().find(|c| c.id == id))
        {
            Some(c) => fmt_rendered(
                "the user selects the choice \"{choice}\"",
                &[("choice", RenderedArg::Text(&c.text))],
            ),
            None => rendered_plain("the user selects a choice"),
        },
        Event::AnimationCompletes { object, path } => {
            let name = object_name(slide, object);
            let obj_arg = RenderedArg::Slot {
                text: &name,
                kind: InlineSlotKind::EventObject,
                missing: slide.object(object).is_none(),
            };
            match path {
                Some(p) => fmt_rendered(
                    "{object} finishes moving along {path}",
                    &[("object", obj_arg), ("path", RenderedArg::Text(p))],
                ),
                None => fmt_rendered("{object}'s entrance finishes", &[("object", obj_arg)]),
            }
        }
        Event::MarkerOpened { object } => {
            let name = object_name(slide, object);
            fmt_rendered(
                "{object} opens",
                &[(
                    "object",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::EventObject,
                        missing: !is_valid_marker_target(slide, object),
                    },
                )],
            )
        }
        Event::MarkerClosed { object } => {
            let name = object_name(slide, object);
            fmt_rendered(
                "{object} closes",
                &[(
                    "object",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::EventObject,
                        missing: !is_valid_marker_target(slide, object),
                    },
                )],
            )
        }
        Event::TimerEnds { timer } => {
            let name = object_name(slide, timer);
            fmt_rendered(
                "timer {timer} ends",
                &[(
                    "timer",
                    RenderedArg::Slot {
                        text: &name,
                        kind: InlineSlotKind::EventObject,
                        missing: !is_valid_timer_target(slide, timer),
                    },
                )],
            )
        }
    }
}

/// Describe an Event as a human-readable sentence fragment.
#[must_use]
pub fn describe_event(event: &Event, slide: &Slide) -> String {
    render_event(event, slide, None).text
}

/// Describe a Condition as a human-readable sentence fragment.
#[must_use]
pub fn describe_condition(cond: &Condition, slide: &Slide) -> String {
    match cond {
        Condition::Compare {
            variable,
            op,
            value,
        } => {
            let template = match op {
                CmpOp::Eq => "{variable} equals {value}",
                CmpOp::Ne => "{variable} does not equal {value}",
                CmpOp::Lt => "{variable} < {value}",
                CmpOp::Le => "{variable} <= {value}",
                CmpOp::Gt => "{variable} > {value}",
                CmpOp::Ge => "{variable} >= {value}",
                CmpOp::Contains => "{variable} contains {value}",
                CmpOp::EqIgnoreCase => "{variable} equals (ignore case) {value}",
                CmpOp::ContainsIgnoreCase => "{variable} contains (ignore case) {value}",
            };
            crate::i18n::translate_with(
                template,
                &[
                    ("variable", variable),
                    ("value", &describe_value_source(value)),
                ],
            )
        }
        Condition::ObjectState { object, state, is } => {
            let obj = target_display_name(slide, object);
            let template = if *is {
                "{object} is {state}"
            } else {
                "{object} is not {state}"
            };
            crate::i18n::translate_with(template, &[("object", &obj), ("state", state)])
        }
        Condition::All(list) => {
            if list.is_empty() {
                tl!("all()").to_owned()
            } else {
                list.iter()
                    .map(|c| describe_condition(c, slide))
                    .collect::<Vec<_>>()
                    .join(tc!("condition join", " and "))
            }
        }
        Condition::Any(list) => {
            if list.is_empty() {
                tl!("any()").to_owned()
            } else {
                list.iter()
                    .map(|c| describe_condition(c, slide))
                    .collect::<Vec<_>>()
                    .join(tc!("condition join", " or "))
            }
        }
        Condition::Not(inner) => crate::i18n::translate_with(
            "not ({condition})",
            &[("condition", &describe_condition(inner, slide))],
        ),
    }
}

pub(crate) fn render_trigger(
    trigger: &Trigger,
    slide: &Slide,
    course: Option<&Course>,
) -> RenderedText {
    let act = render_action(&trigger.action, slide, course);
    let when = render_event(&trigger.when, slide, course);
    match &trigger.condition {
        Some(cond) => {
            let cond_text = describe_condition(cond, slide);
            fmt_rendered(
                "{action} when {when} if {condition}",
                &[
                    ("action", RenderedArg::Nested(&act)),
                    ("when", RenderedArg::Nested(&when)),
                    ("condition", RenderedArg::Text(&cond_text)),
                ],
            )
        }
        None => fmt_rendered(
            "{action} when {when}",
            &[
                ("action", RenderedArg::Nested(&act)),
                ("when", RenderedArg::Nested(&when)),
            ],
        ),
    }
}

/// Describe a Trigger as a readable sentence.
#[must_use]
pub fn describe(trigger: &Trigger, slide: &Slide) -> String {
    render_trigger(trigger, slide, None).text
}

/// Describe a Trigger as a readable sentence with course context for slide/scene titles.
#[must_use]
pub fn describe_with_course(trigger: &Trigger, slide: &Slide, course: &Course) -> String {
    render_trigger(trigger, slide, Some(course)).text
}

/// State for the Triggers panel.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TriggersState {
    pub last_synced_revision: crate::SyncRevision,
    /// Case-insensitive substring filter over trigger description text.
    pub filter: String,
    /// When true, group triggers under their event object's name.
    pub group_by_object: bool,
    /// When true, group triggers that share the same event under one header.
    pub group_by_event: bool,
    /// Event group headers drawn in the last frame when `group_by_event` is active.
    pub last_event_headers: Vec<String>,
    /// Selection key (slide, layer, target) the list last scrolled to. Set only
    /// when the panel is drawn, so a hidden panel never scrolls.
    pub last_scroll_key: Option<String>,
    /// Highlight of each drawn row (by trigger index) in the last frame.
    pub row_highlights: std::collections::HashMap<usize, RowHighlight>,
    /// The group header drawn highlighted in the last frame (Group by object).
    pub highlighted_header: Option<String>,
    /// Selected trigger indices in the current owner's list.
    pub selected_rows: std::collections::BTreeSet<usize>,
    /// Anchor index for Shift+click and Shift+arrow range selection.
    pub selection_anchor: Option<usize>,
    /// Most recently focused or navigated trigger index.
    pub selection_cursor: Option<usize>,
    /// Owner key (`"{slide_id}/{layer_id}"`); clears selection when it changes.
    pub selection_owner: String,
    /// True while the Triggers list owns keyboard focus.
    pub list_focused: bool,
    /// Trigger indices in the visual order drawn on the last frame.
    pub last_display_order: Vec<usize>,
    /// Trigger indices grouped in the visual order drawn on the last frame.
    pub(crate) last_display_groups: Vec<Vec<usize>>,
    /// Row rects from the last frame.
    pub row_rects: std::collections::HashMap<usize, egui::Rect>,
    /// Row widget ids from the last frame.
    pub(crate) row_ids: std::collections::HashMap<usize, egui::Id>,
    /// Outer rect of the triggers scroll list from the last frame.
    pub list_rect: Option<egui::Rect>,
    /// Set when keyboard navigation moves `selection_cursor` so the row requests egui focus.
    pub(crate) focus_cursor_row: bool,
    /// Egui widget id of the currently focused trigger row, so `handle_focused_keys`
    /// allows keys when a row has focus without stealing keys from text fields.
    pub(crate) focused_row_id: Option<egui::Id>,
    /// Active pointer drag state for reordering triggers in the Triggers list.
    pub active_row_drag: Option<TriggerRowDrag>,
    /// Open anchored inline value picker in the Triggers list (M95 T3).
    pub inline_picker: Option<crate::triggers_inline::InlinePickerState>,
    /// Clickable inline value token rects from the last frame (`(trigger_idx, slot_index)`).
    pub inline_token_rects: std::collections::HashMap<(usize, usize), egui::Rect>,
    /// Semantic identity for each entry in [`Self::inline_token_rects`], so callers match
    /// tokens by role rather than display order (which changes across translations).
    pub inline_token_kinds:
        std::collections::HashMap<(usize, usize), crate::triggers_inline::InlineSlotKind>,
}

/// Active pointer drag state for reordering triggers in the Triggers list.
#[derive(Debug, Clone, PartialEq)]
pub struct TriggerRowDrag {
    pub owner_key: String,
    pub dragged: Vec<usize>,
    pub start_pointer_y: f32,
    pub moved: bool,
    pub target_slot: usize,
    pub over_list: bool,
}

impl TriggersState {
    /// Keep selection state valid for the current owner and trigger count.
    pub(crate) fn sync_selection(&mut self, owner_key: &str, count: usize) {
        if self.selection_owner != owner_key {
            self.selection_owner = owner_key.to_owned();
            self.selected_rows.clear();
            self.selection_anchor = None;
            self.selection_cursor = None;
            self.list_focused = false;
            self.focus_cursor_row = false;
            self.last_display_order.clear();
            self.last_display_groups.clear();
            self.row_rects.clear();
            self.row_ids.clear();
            self.focused_row_id = None;
            self.active_row_drag = None;
            self.inline_picker = None;
        }
        self.selected_rows.retain(|&idx| idx < count);
        self.last_display_order.retain(|&idx| idx < count);
        for group in &mut self.last_display_groups {
            group.retain(|&idx| idx < count);
        }
        self.last_display_groups.retain(|g| !g.is_empty());
        if self.selection_anchor.is_some_and(|idx| idx >= count) {
            self.selection_anchor = None;
        }
        if self.selection_cursor.is_some_and(|idx| idx >= count) {
            self.selection_cursor = None;
        }
        if self
            .active_row_drag
            .as_ref()
            .is_some_and(|d| d.owner_key != owner_key || d.dragged.iter().any(|&idx| idx >= count))
        {
            self.active_row_drag = None;
        }
    }
}

/// Plan minimal `trigger.move` `(from, to)` steps to move `selected` indices
/// to `insert_before` (an index in `0..=len` before removal), returning
/// `(moves, new_selected_indices)`.
pub(crate) fn plan_trigger_moves(
    len: usize,
    selected: &[usize],
    insert_before: usize,
) -> (Vec<(usize, usize)>, Vec<usize>) {
    let mut sel: Vec<usize> = selected.iter().copied().filter(|&i| i < len).collect();
    sel.sort_unstable();
    sel.dedup();
    if sel.is_empty() || len == 0 {
        return (Vec::new(), Vec::new());
    }
    let insert_before = insert_before.min(len);
    let before_count = sel.iter().filter(|&&i| i < insert_before).count();
    let remaining: Vec<usize> = (0..len).filter(|i| !sel.contains(i)).collect();
    let adj_slot = insert_before
        .saturating_sub(before_count)
        .min(remaining.len());

    let mut desired = Vec::with_capacity(len);
    desired.extend_from_slice(&remaining[..adj_slot]);
    desired.extend_from_slice(&sel);
    desired.extend_from_slice(&remaining[adj_slot..]);

    if desired.iter().enumerate().all(|(i, &x)| i == x) {
        return (Vec::new(), sel);
    }

    let mut cur: Vec<usize> = (0..len).collect();
    let mut moves = Vec::new();
    for (dst, &want) in desired.iter().enumerate() {
        if let Some(pos) = cur.iter().position(|&x| x == want)
            && pos != dst
        {
            moves.push((pos, dst));
            let x = cur.remove(pos);
            cur.insert(dst.min(cur.len()), x);
        }
    }
    let new_selected: Vec<usize> = (adj_slot..adj_slot + sel.len()).collect();
    (moves, new_selected)
}

/// How a trigger row relates to the selected object or interactive group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowHighlight {
    /// The row's event object is the selection: strong tint and accent bar.
    Own,
    /// The row's actions or conditions (or a second event object) name the selection.
    Related,
}

/// Whether `trigger` belongs to `target` or only names it.
pub(crate) fn row_highlight(trigger: &Trigger, target: &str) -> Option<RowHighlight> {
    if event_object_id(&trigger.when) == Some(target) {
        return Some(RowHighlight::Own);
    }
    let second_event = match &trigger.when {
        Event::DroppedOn { target: t, .. } => t == target,
        Event::ObjectsIntersect { b, .. } | Event::ObjectsStopIntersecting { b, .. } => b == target,
        _ => false,
    };
    let action = match &trigger.action {
        Action::ChangeState { object, .. }
        | Action::PlayMedia { object }
        | Action::PauseMedia { object }
        | Action::ToggleMedia { object }
        | Action::StopMedia { object }
        | Action::MoveOnPath { object, .. }
        | Action::MoveToStart { object, .. }
        | Action::Emphasize { object, .. } => object == target,
        Action::StartTimer { timer }
        | Action::PauseTimer { timer }
        | Action::ResetTimer { timer } => timer == target,
        _ => false,
    };
    let condition = trigger
        .condition
        .as_ref()
        .is_some_and(|c| condition_names(c, target));
    (second_event || action || condition).then_some(RowHighlight::Related)
}

fn condition_names(condition: &Condition, target: &str) -> bool {
    match condition {
        Condition::All(list) | Condition::Any(list) => {
            list.iter().any(|inner| condition_names(inner, target))
        }
        Condition::Not(inner) => condition_names(inner, target),
        Condition::ObjectState { object, .. } => object == target,
        Condition::Compare { .. } => false,
    }
}

/// Tree editor node for editing conditions.
#[derive(Debug, Clone, PartialEq)]
pub enum ConditionNode {
    Compare {
        variable: String,
        op: CmpOp,
        value: ValueSource,
    },
    ObjectState {
        object: String,
        state: String,
        is: bool,
    },
    All(Vec<ConditionNode>),
    Any(Vec<ConditionNode>),
    Not(Box<ConditionNode>),
}

/// Kind selector for a condition node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConditionKind {
    Compare,
    ObjectState,
    All,
    Any,
    Not,
}

impl ConditionKind {
    /// Every kind, in menu order.
    pub const ALL: [Self; 5] = [
        Self::Compare,
        Self::ObjectState,
        Self::All,
        Self::Any,
        Self::Not,
    ];

    /// Menu label.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Compare => "Compare variable",
            Self::ObjectState => "Object state",
            Self::All => "All of",
            Self::Any => "Any of",
            Self::Not => "Not",
        }
    }
}

impl ConditionNode {
    /// The kind of this node.
    #[must_use]
    pub fn kind(&self) -> ConditionKind {
        match self {
            Self::Compare { .. } => ConditionKind::Compare,
            Self::ObjectState { .. } => ConditionKind::ObjectState,
            Self::All(_) => ConditionKind::All,
            Self::Any(_) => ConditionKind::Any,
            Self::Not(_) => ConditionKind::Not,
        }
    }

    /// Convert this node to another kind with sensible defaults: comparisons start on the first
    /// variable, object states on the first object, and groups/`Not` wrap the previous node.
    #[must_use]
    pub fn convert_to(&self, kind: ConditionKind, slide: &Slide, course: &Course) -> Self {
        if self.kind() == kind {
            return self.clone();
        }
        match kind {
            ConditionKind::Compare => {
                let (variable, op, value) = match course.variables.first() {
                    Some(v) => match v.value.kind() {
                        ValueKind::Number => (v.name.clone(), CmpOp::Ge, Value::Number(0.0)),
                        ValueKind::Bool => (v.name.clone(), CmpOp::Eq, Value::Bool(true)),
                        ValueKind::Text => (v.name.clone(), CmpOp::Eq, Value::Text(String::new())),
                    },
                    None => (
                        crate::variables::DEFAULT_BUILTIN.name().to_owned(),
                        CmpOp::Ge,
                        Value::Number(0.0),
                    ),
                };
                Self::Compare {
                    variable,
                    op,
                    value: ValueSource::Constant(value),
                }
            }
            ConditionKind::ObjectState => {
                let object = slide
                    .objects
                    .first()
                    .or_else(|| slide.layers.iter().find_map(|l| l.objects.first()))
                    .map(|o| o.id.clone())
                    .unwrap_or_default();
                Self::ObjectState {
                    object,
                    state: "visited".to_owned(),
                    is: true,
                }
            }
            ConditionKind::All => match self {
                Self::Any(list) => Self::All(list.clone()),
                other => Self::All(vec![other.clone()]),
            },
            ConditionKind::Any => match self {
                Self::All(list) => Self::Any(list.clone()),
                other => Self::Any(vec![other.clone()]),
            },
            ConditionKind::Not => Self::Not(Box::new(self.clone())),
        }
    }

    /// Convert to course model Condition.
    pub fn to_condition(&self) -> Result<Condition, String> {
        match self {
            Self::Compare {
                variable,
                op,
                value,
            } => {
                if variable.trim().is_empty() {
                    return Err("Variable name cannot be empty".to_owned());
                }
                if let ValueSource::Variable { variable: rhs } = value
                    && rhs.trim().is_empty()
                {
                    return Err("Comparison variable cannot be empty".to_owned());
                }
                Ok(Condition::Compare {
                    variable: variable.clone(),
                    op: *op,
                    value: value.clone(),
                })
            }
            Self::ObjectState { object, state, is } => {
                if object.trim().is_empty() {
                    return Err("Object cannot be empty".to_owned());
                }
                if state.trim().is_empty() {
                    return Err("State cannot be empty".to_owned());
                }
                Ok(Condition::ObjectState {
                    object: object.clone(),
                    state: state.clone(),
                    is: *is,
                })
            }
            Self::All(list) => {
                let mut conds = Vec::with_capacity(list.len());
                for n in list {
                    conds.push(n.to_condition()?);
                }
                Ok(Condition::All(conds))
            }
            Self::Any(list) => {
                let mut conds = Vec::with_capacity(list.len());
                for n in list {
                    conds.push(n.to_condition()?);
                }
                Ok(Condition::Any(conds))
            }
            Self::Not(inner) => Ok(Condition::Not(Box::new(inner.to_condition()?))),
        }
    }

    /// Build node tree from existing Condition.
    #[must_use]
    pub fn from_condition(c: &Condition) -> Self {
        match c {
            Condition::Compare {
                variable,
                op,
                value,
            } => Self::Compare {
                variable: variable.clone(),
                op: *op,
                value: value.clone(),
            },
            Condition::ObjectState { object, state, is } => Self::ObjectState {
                object: object.clone(),
                state: state.clone(),
                is: *is,
            },
            Condition::All(list) => Self::All(list.iter().map(Self::from_condition).collect()),
            Condition::Any(list) => Self::Any(list.iter().map(Self::from_condition).collect()),
            Condition::Not(inner) => Self::Not(Box::new(Self::from_condition(inner))),
        }
    }

    /// Compute tree depth.
    #[must_use]
    pub fn depth(&self) -> usize {
        match self {
            Self::Compare { .. } | Self::ObjectState { .. } => 1,
            Self::All(list) | Self::Any(list) => {
                1 + list.iter().map(|c| c.depth()).max().unwrap_or(0)
            }
            Self::Not(inner) => 1 + inner.depth(),
        }
    }
}

/// Action variant selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActionTag {
    #[default]
    JumpToSlide,
    ShowLayer,
    HideLayer,
    ChangeState,
    SetVariable,
    PlayMedia,
    PauseMedia,
    ToggleMedia,
    StopMedia,
    PauseTimeline,
    ResumeTimeline,
    SubmitQuestion,
    SubmitResults,
    RetryQuiz,
    ReviewQuiz,
    ExitReview,
    PrintSlide,
    CompleteCourse,
    ExitCourse,
    RestartCourse,
    OpenUrl,
    MoveOnPath,
    MoveToStart,
    Emphasize,
    RunJavaScript,
    LightboxSlide,
    CloseLightbox,
    StartTimer,
    PauseTimer,
    ResetTimer,
}

impl ActionTag {
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::JumpToSlide => "Jump to slide",
            Self::ShowLayer => "Show layer",
            Self::HideLayer => "Hide layer",
            Self::ChangeState => "Change state",
            Self::SetVariable => "Set variable",
            Self::PlayMedia => "Play media",
            Self::PauseMedia => "Pause media",
            Self::ToggleMedia => "Play/pause media",
            Self::StopMedia => "Stop media",
            Self::PauseTimeline => "Pause timeline",
            Self::ResumeTimeline => "Resume timeline",
            Self::SubmitQuestion => "Submit question",
            Self::SubmitResults => "Submit results",
            Self::RetryQuiz => "Retry quiz",
            Self::ReviewQuiz => "Review quiz",
            Self::ExitReview => "Exit review",
            Self::PrintSlide => "Print slide",
            Self::CompleteCourse => "Complete course",
            Self::ExitCourse => "Exit course",
            Self::RestartCourse => "Restart course",
            Self::OpenUrl => "Open URL",
            Self::MoveOnPath => "Move on path",
            Self::MoveToStart => "Move back to start",
            Self::Emphasize => "Emphasize",
            Self::RunJavaScript => "Run JavaScript",
            Self::LightboxSlide => "Lightbox slide",
            Self::CloseLightbox => "Close lightbox",
            Self::StartTimer => "Start timer",
            Self::PauseTimer => "Pause timer",
            Self::ResetTimer => "Reset timer",
        }
    }

    pub const ALL: [Self; 30] = [
        Self::JumpToSlide,
        Self::ShowLayer,
        Self::HideLayer,
        Self::ChangeState,
        Self::SetVariable,
        Self::PlayMedia,
        Self::PauseMedia,
        Self::ToggleMedia,
        Self::StopMedia,
        Self::PauseTimeline,
        Self::ResumeTimeline,
        Self::SubmitQuestion,
        Self::SubmitResults,
        Self::RetryQuiz,
        Self::ReviewQuiz,
        Self::ExitReview,
        Self::PrintSlide,
        Self::CompleteCourse,
        Self::ExitCourse,
        Self::RestartCourse,
        Self::OpenUrl,
        Self::MoveOnPath,
        Self::MoveToStart,
        Self::Emphasize,
        Self::RunJavaScript,
        Self::LightboxSlide,
        Self::CloseLightbox,
        Self::StartTimer,
        Self::PauseTimer,
        Self::ResetTimer,
    ];

    /// The actions a trigger on this owner can pick. A master has no layers, so it gets no
    /// layer actions.
    #[must_use]
    pub fn options(owner_is_master: bool) -> Vec<Self> {
        Self::ALL
            .into_iter()
            .filter(|tag| !(owner_is_master && matches!(tag, Self::ShowLayer | Self::HideLayer)))
            .collect()
    }
}

/// Jump to slide target variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JumpTargetTag {
    #[default]
    Next,
    Previous,
    LastVisited,
    SlideId,
    Scene,
}

/// Event variant selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EventKindTag {
    #[default]
    Click,
    DoubleClick,
    ClickOutside,
    HoverStart,
    HoverEnd,
    TimelineStarts,
    TimelineEnds,
    TimelineReaches,
    VariableChanges,
    StateChanges,
    MediaEnds,
    CueReached,
    KeyPress,
    DroppedOn,
    ObjectsIntersect,
    ObjectsStopIntersecting,
    Submit,
    ChoiceSelected,
    AnimationCompletes,
    MarkerOpened,
    MarkerClosed,
    TimerEnds,
}

impl EventKindTag {
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Click => "User clicks",
            Self::DoubleClick => "User double-clicks",
            Self::ClickOutside => "User clicks outside of",
            Self::HoverStart => "User hovers over",
            Self::HoverEnd => "User stops hovering",
            Self::TimelineStarts => "Timeline starts",
            Self::TimelineEnds => "Timeline ends",
            Self::TimelineReaches => "Timeline reaches",
            Self::VariableChanges => "Variable changes",
            Self::StateChanges => "State changes",
            Self::MediaEnds => "Media ends",
            Self::CueReached => "Video cue reached",
            Self::KeyPress => "Key press",
            Self::DroppedOn => "Dropped on",
            Self::ObjectsIntersect => "Objects intersect",
            Self::ObjectsStopIntersecting => "Objects stop intersecting",
            Self::Submit => "User submits",
            Self::ChoiceSelected => "User selects a choice",
            Self::AnimationCompletes => "Animation completes",
            Self::MarkerOpened => "Marker opens",
            Self::MarkerClosed => "Marker closes",
            Self::TimerEnds => "Timer ends",
        }
    }

    pub const ALL: [Self; 22] = [
        Self::Click,
        Self::DoubleClick,
        Self::ClickOutside,
        Self::HoverStart,
        Self::HoverEnd,
        Self::TimelineStarts,
        Self::TimelineEnds,
        Self::TimelineReaches,
        Self::VariableChanges,
        Self::StateChanges,
        Self::MediaEnds,
        Self::CueReached,
        Self::KeyPress,
        Self::DroppedOn,
        Self::ObjectsIntersect,
        Self::ObjectsStopIntersecting,
        Self::Submit,
        Self::ChoiceSelected,
        Self::AnimationCompletes,
        Self::MarkerOpened,
        Self::MarkerClosed,
        Self::TimerEnds,
    ];
}

/// State for editing a trigger in the Trigger Editor modal window.
#[derive(Debug, Clone, PartialEq)]
pub struct TriggerFormState {
    pub editing_index: Option<usize>,
    /// The trigger as it was when the editor opened. Save looks it up again,
    /// so an Undo or Redo that moved the list never saves over another trigger.
    pub original: Option<Trigger>,
    /// Kept when an existing trigger is edited.
    pub disabled: bool,
    pub owner_slide: String,
    pub owner_layer: Option<String>,

    // Action fields
    pub action_tag: ActionTag,
    pub jump_target_tag: JumpTargetTag,
    pub jump_slide_id: String,
    pub jump_scene_id: String,
    pub show_layer_id: String,
    pub hide_layer_id: Option<String>,
    pub change_state_object: String,
    pub change_state_state: String,
    pub set_var_name: String,
    pub set_var_op: VarOp,
    pub set_var_use_var: bool,
    pub set_var_src_var: String,
    pub set_var_val_bool: bool,
    pub set_var_val_num: f64,
    pub set_var_val_text: String,
    /// The value is a random whole number between `set_var_rand_min` and
    /// `set_var_rand_max` (number variables only; wins over `set_var_use_var`).
    pub set_var_random: bool,
    pub set_var_rand_min: f64,
    pub set_var_rand_max: f64,
    pub media_object: String,
    /// The timeline a pause or resume names (`None` targets the trigger owner's timeline).
    pub timeline_target: Option<coursecraft_course::TimelineTarget>,
    pub complete_status: CompletionStatus,
    pub open_url: String,
    pub move_path_object: String,
    pub move_path_id: String,
    pub move_to_start_object: String,
    pub move_to_start_duration_ms: u32,
    pub move_to_start_easing: coursecraft_course::Easing,
    /// Emphasize: the object, the effect id, one pass in ms and how many passes.
    pub emph_object: String,
    pub emph_effect: String,
    pub emph_duration_ms: u32,
    pub emph_repeat: u8,
    pub emph_easing: coursecraft_course::Easing,
    pub javascript_code: String,
    pub lightbox_slide_id: String,
    pub timer_object: String,
    /// The timer of a Timer Ends event; apart from `timer_object` (the timer an action
    /// starts, pauses or resets), so a trigger can use two timers (`N90`).
    pub event_timer_object: String,

    // When fields
    pub event_tag: EventKindTag,
    pub event_layer: Option<String>,
    pub event_ms: u32,
    pub event_timeline_cue: Option<String>,
    pub event_object: String,
    pub event_hover_restore: bool,
    pub event_cue: String,
    pub event_var: String,
    pub event_state_to: Option<String>,
    pub event_key: String,
    pub event_key_object: Option<String>,
    pub event_drop_target: String,
    pub event_intersect_other: String,
    pub anim_complete_object: String,
    pub anim_complete_which: String,

    // Condition fields
    pub condition_enabled: bool,
    pub condition_root: ConditionNode,

    pub error_message: Option<String>,
}

impl TriggerFormState {
    /// Initialize a new trigger form for the given slide and layer.
    #[must_use]
    pub fn new_for_owner(slide: &Slide, layer_id: Option<&str>, course: &Course) -> Self {
        let first_scene_id = course
            .scenes
            .first()
            .map(|s| s.id.clone())
            .unwrap_or_default();
        let first_slide_id = course
            .slides()
            .next()
            .map(|s| s.id.clone())
            .unwrap_or_default();
        let first_obj_id = slide
            .objects
            .first()
            .map(|o| o.id.clone())
            .unwrap_or_default();
        let first_var = course
            .variables
            .first()
            .map(|v| v.name.clone())
            .unwrap_or_default();
        let first_layer = slide
            .layers
            .first()
            .map(|l| l.id.clone())
            .unwrap_or_default();

        let first_path_id = slide
            .objects
            .first()
            .and_then(|o| o.motion_paths.first())
            .map(|p| p.id.clone())
            .unwrap_or_default();
        let first_timer_id = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
            .find(|o| matches!(o.kind, coursecraft_course::ObjectKind::Timer { .. }))
            .map(|o| o.id.clone())
            .unwrap_or_default();
        let first_cue = slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
            .find_map(|object| match &object.kind {
                coursecraft_course::ObjectKind::Video { cues, .. } if !cues.is_empty() => {
                    cues.first().map(|cue| cue.id.clone())
                }
                _ => None,
            })
            .unwrap_or_default();

        Self {
            editing_index: None,
            original: None,
            disabled: false,
            owner_slide: slide.id.clone(),
            owner_layer: layer_id.map(str::to_owned),
            action_tag: ActionTag::JumpToSlide,
            jump_target_tag: JumpTargetTag::Next,
            jump_slide_id: first_slide_id,
            jump_scene_id: first_scene_id,
            show_layer_id: first_layer,
            hide_layer_id: None,
            change_state_object: first_obj_id.clone(),
            change_state_state: "normal".to_owned(),
            set_var_name: first_var.clone(),
            set_var_op: VarOp::Assign,
            set_var_use_var: false,
            set_var_src_var: first_var.clone(),
            set_var_val_bool: false,
            set_var_val_num: 0.0,
            set_var_val_text: String::new(),
            set_var_random: false,
            set_var_rand_min: 1.0,
            set_var_rand_max: 10.0,
            media_object: first_media_object_id(slide, course).unwrap_or_default(),
            timeline_target: None,
            complete_status: CompletionStatus::Completed,
            open_url: String::new(),
            move_path_object: first_obj_id.clone(),
            move_path_id: first_path_id,
            move_to_start_object: first_obj_id.clone(),
            move_to_start_duration_ms: 500,
            move_to_start_easing: coursecraft_course::Easing::default(),
            emph_object: first_obj_id.clone(),
            emph_effect: "pulse".to_owned(),
            emph_duration_ms: 500,
            emph_repeat: 1,
            emph_easing: coursecraft_course::Easing::Linear,
            javascript_code: String::new(),
            timer_object: first_timer_id.clone(),
            event_timer_object: first_timer_id,
            lightbox_slide_id: course
                .slides()
                .find(|other| other.id != slide.id)
                .map(|other| other.id.clone())
                .unwrap_or_default(),

            event_tag: EventKindTag::Click,
            event_layer: None,
            event_ms: 0,
            event_timeline_cue: None,
            event_object: first_obj_id.clone(),
            event_hover_restore: false,
            event_cue: first_cue,
            event_var: first_var,
            event_state_to: None,
            event_key: "enter".to_owned(),
            event_key_object: None,
            event_drop_target: first_obj_id.clone(),
            event_intersect_other: first_obj_id.clone(),
            anim_complete_object: first_obj_id.clone(),
            anim_complete_which: "entrance".to_owned(),

            condition_enabled: false,
            condition_root: ConditionNode::ObjectState {
                object: first_obj_id,
                state: "visited".to_owned(),
                is: false,
            },
            error_message: None,
        }
    }

    /// Default the trigger's event object to `object_id` when it exists on `slide`
    /// as an object or an interactive group.
    #[must_use]
    pub fn with_selected_object(mut self, slide: &Slide, object_id: Option<&str>) -> Self {
        if let Some(id) = object_id
            && (slide.object(id).is_some() || slide.interactive_group(id).is_some())
        {
            self.event_object = id.to_owned();
        }
        self
    }

    /// Populate form state from an existing trigger.
    #[must_use]
    pub fn from_existing(
        index: usize,
        trigger: &Trigger,
        slide: &Slide,
        layer_id: Option<&str>,
        course: &Course,
    ) -> Self {
        let mut s = Self::new_for_owner(slide, layer_id, course);
        s.editing_index = Some(index);
        s.original = Some(trigger.clone());
        s.disabled = trigger.disabled;

        match &trigger.action {
            Action::JumpToSlide { target } => {
                s.action_tag = ActionTag::JumpToSlide;
                match target {
                    SlideTarget::Next => s.jump_target_tag = JumpTargetTag::Next,
                    SlideTarget::Previous => s.jump_target_tag = JumpTargetTag::Previous,
                    SlideTarget::LastVisited => s.jump_target_tag = JumpTargetTag::LastVisited,
                    SlideTarget::Id(id) => {
                        s.jump_target_tag = JumpTargetTag::SlideId;
                        s.jump_slide_id = id.clone();
                    }
                    SlideTarget::Scene(id) => {
                        s.jump_target_tag = JumpTargetTag::Scene;
                        s.jump_scene_id = id.clone();
                    }
                }
            }
            Action::ShowLayer { layer } => {
                s.action_tag = ActionTag::ShowLayer;
                s.show_layer_id = layer.clone();
            }
            Action::HideLayer { layer } => {
                s.action_tag = ActionTag::HideLayer;
                s.hide_layer_id = layer.clone();
            }
            Action::ChangeState { object, state } => {
                s.action_tag = ActionTag::ChangeState;
                s.change_state_object = object.clone();
                s.change_state_state = state.clone();
            }
            Action::SetVariable {
                variable,
                op,
                value,
            } => {
                s.action_tag = ActionTag::SetVariable;
                s.set_var_name = variable.clone();
                s.set_var_op = *op;
                if let Some(v) = value {
                    match v {
                        ValueSource::Constant(val) => {
                            s.set_var_use_var = false;
                            match val {
                                Value::Bool(b) => s.set_var_val_bool = *b,
                                Value::Number(n) => s.set_var_val_num = *n,
                                Value::Text(t) => s.set_var_val_text = t.clone(),
                            }
                        }
                        ValueSource::Variable { variable: src } => {
                            s.set_var_use_var = true;
                            s.set_var_src_var = src.clone();
                        }
                        ValueSource::Random { random } => {
                            s.set_var_random = true;
                            s.set_var_rand_min = random.min;
                            s.set_var_rand_max = random.max;
                        }
                    }
                }
            }
            Action::PlayMedia { object } => {
                s.action_tag = ActionTag::PlayMedia;
                s.media_object = object.clone();
            }
            Action::PauseMedia { object } => {
                s.action_tag = ActionTag::PauseMedia;
                s.media_object = object.clone();
            }
            Action::ToggleMedia { object } => {
                s.action_tag = ActionTag::ToggleMedia;
                s.media_object = object.clone();
            }
            Action::StopMedia { object } => {
                s.action_tag = ActionTag::StopMedia;
                s.media_object = object.clone();
            }
            Action::PauseTimeline { timeline } => {
                s.action_tag = ActionTag::PauseTimeline;
                s.timeline_target = timeline.clone();
            }
            Action::ResumeTimeline { timeline } => {
                s.action_tag = ActionTag::ResumeTimeline;
                s.timeline_target = timeline.clone();
            }
            Action::SubmitQuestion => s.action_tag = ActionTag::SubmitQuestion,
            Action::SubmitResults => s.action_tag = ActionTag::SubmitResults,
            Action::RetryQuiz => s.action_tag = ActionTag::RetryQuiz,
            Action::ReviewQuiz => s.action_tag = ActionTag::ReviewQuiz,
            Action::ExitReview => s.action_tag = ActionTag::ExitReview,
            Action::PrintSlide => s.action_tag = ActionTag::PrintSlide,
            Action::CompleteCourse { status } => {
                s.action_tag = ActionTag::CompleteCourse;
                s.complete_status = *status;
            }
            Action::ExitCourse => s.action_tag = ActionTag::ExitCourse,
            Action::RestartCourse => s.action_tag = ActionTag::RestartCourse,
            Action::OpenUrl { url } => {
                s.action_tag = ActionTag::OpenUrl;
                s.open_url = url.clone();
            }
            Action::MoveOnPath { object, path } => {
                s.action_tag = ActionTag::MoveOnPath;
                s.move_path_object = object.clone();
                s.move_path_id = path.clone();
            }
            Action::MoveToStart {
                object,
                duration_ms,
                easing,
            } => {
                s.action_tag = ActionTag::MoveToStart;
                s.move_to_start_object = object.clone();
                s.move_to_start_duration_ms = *duration_ms;
                s.move_to_start_easing = *easing;
            }
            Action::Emphasize { object, emphasis } => {
                s.action_tag = ActionTag::Emphasize;
                s.emph_object = object.clone();
                s.emph_effect = emphasis.effect.id.clone();
                s.emph_duration_ms = emphasis.duration_ms;
                s.emph_repeat = emphasis.repeat;
                s.emph_easing = emphasis.easing;
            }
            Action::RunJavaScript { code } => {
                s.action_tag = ActionTag::RunJavaScript;
                s.javascript_code = code.clone();
            }
            Action::LightboxSlide { slide: target } => {
                s.action_tag = ActionTag::LightboxSlide;
                s.lightbox_slide_id = target.clone();
            }
            Action::CloseLightbox => s.action_tag = ActionTag::CloseLightbox,
            Action::StartTimer { timer } => {
                s.action_tag = ActionTag::StartTimer;
                s.timer_object = timer.clone();
            }
            Action::PauseTimer { timer } => {
                s.action_tag = ActionTag::PauseTimer;
                s.timer_object = timer.clone();
            }
            Action::ResetTimer { timer } => {
                s.action_tag = ActionTag::ResetTimer;
                s.timer_object = timer.clone();
            }
        }

        match &trigger.when {
            Event::TimelineStarts { layer } => {
                s.event_tag = EventKindTag::TimelineStarts;
                s.event_layer = layer.clone();
            }
            Event::TimelineEnds { layer } => {
                s.event_tag = EventKindTag::TimelineEnds;
                s.event_layer = layer.clone();
            }
            Event::TimelineReaches { ms, layer, cue } => {
                s.event_tag = EventKindTag::TimelineReaches;
                s.event_ms = *ms;
                s.event_layer = layer.clone();
                s.event_timeline_cue = cue.clone();
            }
            Event::Click { object } => {
                s.event_tag = EventKindTag::Click;
                s.event_object = object.clone();
            }
            Event::DoubleClick { object } => {
                s.event_tag = EventKindTag::DoubleClick;
                s.event_object = object.clone();
            }
            Event::ClickOutside { object } => {
                s.event_tag = EventKindTag::ClickOutside;
                s.event_object = object.clone();
            }
            Event::HoverStart {
                object,
                restore_on_end,
            } => {
                s.event_tag = EventKindTag::HoverStart;
                s.event_object = object.clone();
                s.event_hover_restore = *restore_on_end;
            }
            Event::HoverEnd { object } => {
                s.event_tag = EventKindTag::HoverEnd;
                s.event_object = object.clone();
            }
            Event::VariableChanges { variable } => {
                s.event_tag = EventKindTag::VariableChanges;
                s.event_var = variable.clone();
            }
            Event::StateChanges { object, to } => {
                s.event_tag = EventKindTag::StateChanges;
                s.event_object = object.clone();
                s.event_state_to = to.clone();
            }
            Event::MediaEnds { object } => {
                s.event_tag = EventKindTag::MediaEnds;
                s.event_object = object.clone();
            }
            Event::CueReached { object, cue } => {
                s.event_tag = EventKindTag::CueReached;
                s.event_object = object.clone();
                s.event_cue = cue.clone();
            }
            Event::MarkerOpened { object } => {
                s.event_tag = EventKindTag::MarkerOpened;
                s.event_object = object.clone();
            }
            Event::MarkerClosed { object } => {
                s.event_tag = EventKindTag::MarkerClosed;
                s.event_object = object.clone();
            }
            Event::KeyPressed { key, object } => {
                s.event_tag = EventKindTag::KeyPress;
                s.event_key = key.clone();
                s.event_key_object = object.clone();
            }
            Event::DroppedOn { object, target } => {
                s.event_tag = EventKindTag::DroppedOn;
                s.event_object = object.clone();
                s.event_drop_target = target.clone();
            }
            Event::ObjectsIntersect { a, b } => {
                s.event_tag = EventKindTag::ObjectsIntersect;
                s.event_object = a.clone();
                s.event_intersect_other = b.clone();
            }
            Event::ObjectsStopIntersecting { a, b } => {
                s.event_tag = EventKindTag::ObjectsStopIntersecting;
                s.event_object = a.clone();
                s.event_intersect_other = b.clone();
            }
            Event::TimerEnds { timer } => {
                s.event_tag = EventKindTag::TimerEnds;
                s.event_timer_object = timer.clone();
            }
            Event::Submit => s.event_tag = EventKindTag::Submit,
            Event::ChoiceSelected { choice } => {
                s.event_tag = EventKindTag::ChoiceSelected;
                s.event_object = choice.clone().unwrap_or_default();
            }
            Event::AnimationCompletes { object, path } => {
                s.event_tag = EventKindTag::AnimationCompletes;
                s.anim_complete_object = object.clone();
                s.anim_complete_which = path.clone().unwrap_or_else(|| "entrance".to_owned());
            }
        }

        if let Some(ref cond) = trigger.condition {
            s.condition_enabled = true;
            s.condition_root = ConditionNode::from_condition(cond);
        } else {
            s.condition_enabled = false;
        }

        s
    }

    /// Construct a Trigger from the form fields.
    pub fn build_trigger(&self, course: &Course) -> Result<Trigger, String> {
        let action = match self.action_tag {
            ActionTag::JumpToSlide => {
                let target = match self.jump_target_tag {
                    JumpTargetTag::Next => SlideTarget::Next,
                    JumpTargetTag::Previous => SlideTarget::Previous,
                    JumpTargetTag::LastVisited => SlideTarget::LastVisited,
                    JumpTargetTag::SlideId => {
                        if self.jump_slide_id.trim().is_empty() {
                            return Err("Target slide cannot be empty".to_owned());
                        }
                        SlideTarget::Id(self.jump_slide_id.clone())
                    }
                    JumpTargetTag::Scene => {
                        if self.jump_scene_id.trim().is_empty() {
                            return Err("Target scene cannot be empty".to_owned());
                        }
                        SlideTarget::Scene(self.jump_scene_id.clone())
                    }
                };
                Action::JumpToSlide { target }
            }
            ActionTag::ShowLayer => {
                if self.show_layer_id.trim().is_empty() {
                    return Err("Layer to show cannot be empty".to_owned());
                }
                Action::ShowLayer {
                    layer: self.show_layer_id.clone(),
                }
            }
            ActionTag::HideLayer => Action::HideLayer {
                layer: self.hide_layer_id.clone(),
            },
            ActionTag::ChangeState => {
                if self.change_state_object.trim().is_empty() {
                    return Err("Target object cannot be empty".to_owned());
                }
                if self.change_state_state.trim().is_empty() {
                    return Err("Target state cannot be empty".to_owned());
                }
                Action::ChangeState {
                    object: self.change_state_object.clone(),
                    state: self.change_state_state.clone(),
                }
            }
            ActionTag::SetVariable => {
                if self.set_var_name.trim().is_empty() {
                    return Err("Variable name cannot be empty".to_owned());
                }
                let var_kind = course
                    .variable(&self.set_var_name)
                    .map(|v| v.value.kind())
                    .unwrap_or(ValueKind::Number);
                let value = if self.set_var_op == VarOp::Toggle {
                    None
                } else if self.set_var_random && var_kind == ValueKind::Number {
                    let random = coursecraft_course::RandomRange {
                        min: self.set_var_rand_min,
                        max: self.set_var_rand_max,
                    };
                    if random.whole_bounds().is_none() {
                        return Err("Random range must be two finite numbers".to_owned());
                    }
                    Some(ValueSource::Random { random })
                } else if self.set_var_use_var {
                    if self.set_var_src_var.trim().is_empty() {
                        return Err("Source variable cannot be empty".to_owned());
                    }
                    Some(ValueSource::Variable {
                        variable: self.set_var_src_var.clone(),
                    })
                } else {
                    match var_kind {
                        ValueKind::Bool => {
                            Some(ValueSource::Constant(Value::Bool(self.set_var_val_bool)))
                        }
                        ValueKind::Number => {
                            Some(ValueSource::Constant(Value::Number(self.set_var_val_num)))
                        }
                        ValueKind::Text => Some(ValueSource::Constant(Value::Text(
                            self.set_var_val_text.clone(),
                        ))),
                    }
                };
                Action::SetVariable {
                    variable: self.set_var_name.clone(),
                    op: self.set_var_op,
                    value,
                }
            }
            ActionTag::PlayMedia => Action::PlayMedia {
                object: self.media_object.clone(),
            },
            ActionTag::PauseMedia => Action::PauseMedia {
                object: self.media_object.clone(),
            },
            ActionTag::ToggleMedia => Action::ToggleMedia {
                object: self.media_object.clone(),
            },
            ActionTag::StopMedia => Action::StopMedia {
                object: self.media_object.clone(),
            },
            ActionTag::PauseTimeline => Action::PauseTimeline {
                timeline: self.timeline_target.clone(),
            },
            ActionTag::ResumeTimeline => Action::ResumeTimeline {
                timeline: self.timeline_target.clone(),
            },
            ActionTag::SubmitQuestion => Action::SubmitQuestion,
            ActionTag::SubmitResults => Action::SubmitResults,
            ActionTag::RetryQuiz => Action::RetryQuiz,
            ActionTag::ReviewQuiz => Action::ReviewQuiz,
            ActionTag::ExitReview => Action::ExitReview,
            ActionTag::PrintSlide => Action::PrintSlide,
            ActionTag::CompleteCourse => Action::CompleteCourse {
                status: self.complete_status,
            },
            ActionTag::ExitCourse => Action::ExitCourse,
            ActionTag::RestartCourse => Action::RestartCourse,
            ActionTag::OpenUrl => Action::OpenUrl {
                url: self.open_url.clone(),
            },
            ActionTag::MoveOnPath => {
                if self.move_path_object.trim().is_empty() {
                    return Err("Target object cannot be empty".to_owned());
                }
                if self.move_path_id.trim().is_empty() {
                    return Err("Target motion path cannot be empty".to_owned());
                }
                Action::MoveOnPath {
                    object: self.move_path_object.clone(),
                    path: self.move_path_id.clone(),
                }
            }
            ActionTag::MoveToStart => {
                if self.move_to_start_object.trim().is_empty() {
                    return Err("Target object cannot be empty".to_owned());
                }
                Action::MoveToStart {
                    object: self.move_to_start_object.clone(),
                    duration_ms: self.move_to_start_duration_ms.min(60_000),
                    easing: self.move_to_start_easing,
                }
            }
            ActionTag::Emphasize => {
                if self.emph_object.trim().is_empty() {
                    return Err("Target object cannot be empty".to_owned());
                }
                Action::Emphasize {
                    object: self.emph_object.clone(),
                    emphasis: coursecraft_course::Emphasis {
                        effect: coursecraft_course::EmphasisEffect {
                            id: self.emph_effect.clone(),
                        },
                        start_ms: 0,
                        duration_ms: self.emph_duration_ms.clamp(1, 60_000),
                        easing: self.emph_easing,
                        repeat: self
                            .emph_repeat
                            .clamp(1, coursecraft_course::MAX_EMPHASIS_REPEAT),
                    },
                }
            }
            ActionTag::RunJavaScript => {
                if self.javascript_code.trim().is_empty() {
                    return Err("JavaScript cannot be empty".to_owned());
                }
                if self.javascript_code.len() > coursecraft_course::MAX_JAVASCRIPT_BYTES {
                    return Err(format!(
                        "JavaScript must be at most {} bytes",
                        coursecraft_course::MAX_JAVASCRIPT_BYTES
                    ));
                }
                Action::RunJavaScript {
                    code: self.javascript_code.clone(),
                }
            }
            ActionTag::LightboxSlide => {
                if self.lightbox_slide_id.trim().is_empty() {
                    return Err("Lightbox slide cannot be empty".to_owned());
                }
                if self.lightbox_slide_id == self.owner_slide {
                    return Err("A lightbox cannot show the slide it is on".to_owned());
                }
                Action::LightboxSlide {
                    slide: self.lightbox_slide_id.clone(),
                }
            }
            ActionTag::CloseLightbox => Action::CloseLightbox,
            ActionTag::StartTimer => Action::StartTimer {
                timer: self.timer_object.clone(),
            },
            ActionTag::PauseTimer => Action::PauseTimer {
                timer: self.timer_object.clone(),
            },
            ActionTag::ResetTimer => Action::ResetTimer {
                timer: self.timer_object.clone(),
            },
        };

        let when = match self.event_tag {
            EventKindTag::TimelineStarts => Event::TimelineStarts {
                layer: self.event_layer.clone(),
            },
            EventKindTag::TimelineEnds => Event::TimelineEnds {
                layer: self.event_layer.clone(),
            },
            EventKindTag::TimelineReaches => Event::TimelineReaches {
                ms: self.event_ms,
                layer: self.event_layer.clone(),
                cue: self.event_timeline_cue.clone(),
            },
            EventKindTag::Click => Event::Click {
                object: self.event_object.clone(),
            },
            EventKindTag::DoubleClick => Event::DoubleClick {
                object: self.event_object.clone(),
            },
            EventKindTag::ClickOutside => Event::ClickOutside {
                object: self.event_object.clone(),
            },
            EventKindTag::HoverStart => Event::HoverStart {
                object: self.event_object.clone(),
                restore_on_end: self.event_hover_restore
                    && self.action_tag == ActionTag::ChangeState,
            },
            EventKindTag::HoverEnd => Event::HoverEnd {
                object: self.event_object.clone(),
            },
            EventKindTag::VariableChanges => Event::VariableChanges {
                variable: self.event_var.clone(),
            },
            EventKindTag::StateChanges => Event::StateChanges {
                object: self.event_object.clone(),
                to: self.event_state_to.clone(),
            },
            EventKindTag::MediaEnds => Event::MediaEnds {
                object: self.event_object.clone(),
            },
            EventKindTag::CueReached => {
                if self.event_object.trim().is_empty() {
                    return Err("Video cannot be empty".to_owned());
                }
                if self.event_cue.trim().is_empty() {
                    return Err("Cue cannot be empty".to_owned());
                }
                Event::CueReached {
                    object: self.event_object.clone(),
                    cue: self.event_cue.clone(),
                }
            }
            EventKindTag::MarkerOpened => Event::MarkerOpened {
                object: self.event_object.clone(),
            },
            EventKindTag::MarkerClosed => Event::MarkerClosed {
                object: self.event_object.clone(),
            },
            EventKindTag::KeyPress => {
                if self.event_key.trim().is_empty() {
                    return Err("Key cannot be empty".to_owned());
                }
                Event::KeyPressed {
                    key: self.event_key.clone(),
                    object: self.event_key_object.clone(),
                }
            }
            EventKindTag::DroppedOn => Event::DroppedOn {
                object: self.event_object.clone(),
                target: self.event_drop_target.clone(),
            },
            EventKindTag::ObjectsIntersect => Event::ObjectsIntersect {
                a: self.event_object.clone(),
                b: self.event_intersect_other.clone(),
            },
            EventKindTag::ObjectsStopIntersecting => Event::ObjectsStopIntersecting {
                a: self.event_object.clone(),
                b: self.event_intersect_other.clone(),
            },
            EventKindTag::Submit => Event::Submit,
            EventKindTag::ChoiceSelected => Event::ChoiceSelected {
                choice: Some(self.event_object.clone()).filter(|c| !c.is_empty()),
            },
            EventKindTag::AnimationCompletes => {
                if self.anim_complete_object.trim().is_empty() {
                    return Err("Target object cannot be empty".to_owned());
                }
                let path = if self.anim_complete_which.is_empty()
                    || self.anim_complete_which == "entrance"
                {
                    None
                } else {
                    Some(self.anim_complete_which.clone())
                };
                Event::AnimationCompletes {
                    object: self.anim_complete_object.clone(),
                    path,
                }
            }
            EventKindTag::TimerEnds => Event::TimerEnds {
                timer: self.event_timer_object.clone(),
            },
        };

        let condition = if self.condition_enabled {
            Some(self.condition_root.to_condition()?)
        } else {
            None
        };

        Ok(Trigger {
            action,
            when,
            condition,
            disabled: self.disabled,
        })
    }

    /// Where the trigger being edited is now. The stored index when the trigger
    /// there is still the one the editor opened, else the only other place it
    /// is found. `None` when it is gone, changed, or found more than once.
    fn resolve_index(&self, course: &Course, stored: usize) -> Option<usize> {
        let original = self.original.as_ref()?;
        let slide = course.slide(&self.owner_slide)?;
        let list = match &self.owner_layer {
            Some(lid) => &slide.layer(lid)?.triggers,
            None => &slide.triggers,
        };
        if list.get(stored) == Some(original) {
            return Some(stored);
        }
        let mut matches = list
            .iter()
            .enumerate()
            .filter(|(_, trigger)| *trigger == original)
            .map(|(index, _)| index);
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    /// Commit the trigger via Editor::run, returning true on success.
    pub fn commit_ok(&mut self, editor: &mut crate::Editor) -> bool {
        let trigger = match self.build_trigger(&editor.session.course) {
            Ok(t) => t,
            Err(e) => {
                self.error_message = Some(e.clone());
                editor.ui.last_error = Some((e.clone(), editor.ui.current_time));
                editor.ui.error_history.push(e);
                return false;
            }
        };

        let result = match self.editing_index {
            None => {
                let params = match &self.owner_layer {
                    Some(lid) => serde_json::json!({
                        "slide": self.owner_slide,
                        "layer": lid,
                        "trigger": trigger,
                    }),
                    None => serde_json::json!({
                        "slide": self.owner_slide,
                        "trigger": trigger,
                    }),
                };
                editor.run("trigger.add", params)
            }
            Some(stored) => {
                let Some(index) = self.resolve_index(&editor.session.course, stored) else {
                    self.error_message = Some(report_trigger_gone(editor));
                    return false;
                };
                self.editing_index = Some(index);
                let params = match &self.owner_layer {
                    Some(lid) => serde_json::json!({
                        "slide": self.owner_slide,
                        "layer": lid,
                        "index": index,
                        "trigger": trigger,
                    }),
                    None => serde_json::json!({
                        "slide": self.owner_slide,
                        "index": index,
                        "trigger": trigger,
                    }),
                };
                editor.run("trigger.update", params)
            }
        };

        if result.is_some() {
            self.error_message = None;
            true
        } else {
            self.error_message = editor.ui.last_error.as_ref().map(|(msg, _)| msg.clone());
            false
        }
    }
}

/// Render the Triggers tab inside the bottom panel.
struct PendingTriggerMoveBatch {
    moves: Vec<(usize, usize)>,
    new_selected: Vec<usize>,
    focus_idx: Option<usize>,
}

fn trigger_row_fill(
    ui: &Ui,
    p: &coursecraft_render::Palette,
    is_being_dragged: bool,
    pressed: bool,
    is_selected: bool,
    hovered: bool,
) -> Option<egui::Color32> {
    if is_being_dragged {
        Some(p.hover)
    } else if pressed {
        Some(p.pressed)
    } else if is_selected && hovered {
        Some(crate::widgets::selected_hover_fill(p))
    } else if is_selected {
        Some(p.accent_subtle)
    } else if hovered {
        Some(crate::widgets::hover_fill(ui, p))
    } else {
        None
    }
}

fn maybe_start_trigger_row_drag(
    ui: &Ui,
    triggers_state: &mut TriggersState,
    form_open: bool,
    owner_key: &str,
    idx: usize,
    interact_rect: egui::Rect,
) {
    if form_open
        || triggers_state.active_row_drag.is_some()
        || !ui.input(|i| i.pointer.primary_pressed())
        || ui.input(|i| i.modifiers.shift || i.modifiers.command)
    {
        return;
    }
    let Some(pointer_pos) = ui.input(|i| i.pointer.interact_pos()) else {
        return;
    };
    let visible_rect = ui.clip_rect().intersect(interact_rect);
    if !visible_rect.contains(pointer_pos) || !crate::widgets::pointer_reaches(ui, pointer_pos) {
        return;
    }
    let dragged: Vec<usize> = if triggers_state.selected_rows.contains(&idx) {
        triggers_state.selected_rows.iter().copied().collect()
    } else {
        vec![idx]
    };
    let same_group = !dragged.is_empty()
        && triggers_state
            .last_display_groups
            .iter()
            .any(|group| dragged.iter().all(|d| group.contains(d)));
    if !same_group {
        return;
    }
    triggers_state.active_row_drag = Some(TriggerRowDrag {
        owner_key: owner_key.to_owned(),
        dragged,
        start_pointer_y: pointer_pos.y,
        moved: false,
        target_slot: 0,
        over_list: true,
    });
}

#[allow(clippy::too_many_arguments)]
fn handle_trigger_row_drag(
    ui: &Ui,
    triggers_state: &mut TriggersState,
    owner_key: &str,
    trigger_count: usize,
    form_open: bool,
    list_rect: egui::Rect,
    tab_rect: egui::Rect,
    accent: egui::Color32,
) -> Option<PendingTriggerMoveBatch> {
    let mut drag = triggers_state.active_row_drag.take()?;
    if drag.owner_key != owner_key || form_open {
        return None;
    }
    let (down, released, pointer) = ui.input(|i| {
        (
            i.pointer.primary_down(),
            i.pointer.primary_released(),
            i.pointer.interact_pos(),
        )
    });
    let group = triggers_state
        .last_display_groups
        .iter()
        .find(|g| !drag.dragged.is_empty() && drag.dragged.iter().all(|d| g.contains(d)))?;
    let hit_rect = list_rect.expand2(egui::vec2(0.0, 12.0)).intersect(tab_rect);
    if let Some(pointer_pos) = pointer {
        if (pointer_pos.y - drag.start_pointer_y).abs() >= 4.0 {
            drag.moved = true;
        }
        if drag.moved {
            drag.over_list = hit_rect.contains(pointer_pos);
            if drag.over_list && !group.is_empty() {
                drag.target_slot = group
                    .iter()
                    .position(|idx| {
                        triggers_state
                            .row_rects
                            .get(idx)
                            .is_some_and(|r| r.center().y > pointer_pos.y)
                    })
                    .unwrap_or(group.len());
            }
        }
    }
    if down {
        if drag.moved {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if drag.over_list && !group.is_empty() {
                let drop_y = if let Some(idx) = group.get(drag.target_slot)
                    && let Some(rect) = triggers_state.row_rects.get(idx)
                {
                    Some(rect.min.y)
                } else {
                    group
                        .last()
                        .and_then(|idx| triggers_state.row_rects.get(idx))
                        .map(|rect| rect.max.y)
                };
                if let Some(y) = drop_y {
                    ui.painter_at(list_rect).line_segment(
                        [
                            egui::pos2(list_rect.min.x, y),
                            egui::pos2(list_rect.max.x, y),
                        ],
                        egui::Stroke::new(2.0, accent),
                    );
                }
            }
        }
        triggers_state.active_row_drag = Some(drag);
        return None;
    }
    if released && drag.moved && drag.over_list && !group.is_empty() {
        let target_slot = drag.target_slot.min(group.len());
        let dragged_in_group: Vec<usize> = group
            .iter()
            .copied()
            .filter(|idx| drag.dragged.contains(idx))
            .collect();
        let remaining_in_group: Vec<usize> = group
            .iter()
            .copied()
            .filter(|idx| !drag.dragged.contains(idx))
            .collect();
        let before_in_group = group
            .iter()
            .take(target_slot)
            .filter(|idx| drag.dragged.contains(idx))
            .count();
        let adj_slot = target_slot
            .saturating_sub(before_in_group)
            .min(remaining_in_group.len());
        let mut desired_group = Vec::with_capacity(group.len());
        desired_group.extend(remaining_in_group.iter().take(adj_slot).copied());
        desired_group.extend_from_slice(&dragged_in_group);
        desired_group.extend(remaining_in_group.iter().skip(adj_slot).copied());
        if desired_group == *group {
            return None;
        }
        let insert_before = if let Some(&next_idx) = group.get(target_slot) {
            next_idx
        } else {
            group
                .last()
                .map_or(trigger_count, |&last| (last + 1).min(trigger_count))
        };
        let (moves, new_selected) = plan_trigger_moves(trigger_count, &drag.dragged, insert_before);
        if !moves.is_empty() {
            let focus_idx = new_selected.last().copied();
            return Some(PendingTriggerMoveBatch {
                moves,
                new_selected,
                focus_idx,
            });
        }
    }
    None
}

fn apply_trigger_move_batch(
    editor: &mut crate::Editor,
    ui: &Ui,
    active_id: egui::Id,
    slide_id: &str,
    selected_layer: Option<&str>,
    batch: PendingTriggerMoveBatch,
) {
    let steps: Vec<(String, Json)> = batch
        .moves
        .into_iter()
        .map(|(from, to)| {
            let params = match selected_layer {
                Some(lid) => serde_json::json!({
                    "slide": slide_id,
                    "layer": lid,
                    "from": from,
                    "to": to,
                }),
                None => serde_json::json!({
                    "slide": slide_id,
                    "from": from,
                    "to": to,
                }),
            };
            ("trigger.move".to_owned(), params)
        })
        .collect();
    if !steps.is_empty() && editor.run_batch(&steps).is_some() {
        editor.ui.triggers.selected_rows = batch.new_selected.iter().copied().collect();
        editor.ui.triggers.selection_anchor = batch.new_selected.first().copied();
        editor.ui.triggers.selection_cursor = batch
            .focus_idx
            .or_else(|| batch.new_selected.last().copied());
        if let Some(active) = batch
            .focus_idx
            .or_else(|| batch.new_selected.last().copied())
        {
            let owner_key = format!("{}/{}", slide_id, selected_layer.unwrap_or(""));
            ui.data_mut(|d| d.insert_temp(active_id, (owner_key, active)));
        }
    }
}

struct TriggerMoveState {
    can_down: bool,
    down_tip: &'static str,
    can_up: bool,
    up_tip: &'static str,
}

fn trigger_move_state(
    triggers_state: &TriggersState,
    is_selected: bool,
    prev_idx: Option<usize>,
    next_idx: Option<usize>,
    form_open: bool,
) -> TriggerMoveState {
    let multi_selected = triggers_state.selected_rows.len() > 1 && is_selected;
    let selected: Vec<usize> = triggers_state.selected_rows.iter().copied().collect();
    let active_seq: &[usize] = if multi_selected {
        triggers_state
            .last_display_groups
            .iter()
            .find(|g| selected.iter().all(|s| g.contains(s)))
            .map_or(triggers_state.last_display_order.as_slice(), Vec::as_slice)
    } else {
        &[]
    };
    let first_pos = if multi_selected {
        selected
            .iter()
            .filter_map(|s| active_seq.iter().position(|&x| x == *s))
            .min()
    } else {
        None
    };
    let last_pos = if multi_selected {
        selected
            .iter()
            .filter_map(|s| active_seq.iter().position(|&x| x == *s))
            .max()
    } else {
        None
    };
    let can_down = if multi_selected {
        !form_open && last_pos.is_some_and(|p| p + 1 < active_seq.len())
    } else {
        !form_open && next_idx.is_some()
    };
    let down_tip = if form_open {
        tl!("Close the trigger editor to reorder triggers")
    } else if !can_down {
        tl!("Already at the bottom")
    } else {
        tl!("Move trigger down")
    };
    let can_up = if multi_selected {
        !form_open && first_pos.is_some_and(|p| p > 0)
    } else {
        !form_open && prev_idx.is_some()
    };
    let up_tip = if form_open {
        tl!("Close the trigger editor to reorder triggers")
    } else if !can_up {
        tl!("Already at the top")
    } else {
        tl!("Move trigger up")
    };
    TriggerMoveState {
        can_down,
        down_tip,
        can_up,
        up_tip,
    }
}

#[allow(clippy::too_many_arguments)]
fn perform_trigger_move(
    dir_down: bool,
    triggers_state: &mut TriggersState,
    slide_id: &str,
    selected_layer: Option<&str>,
    trigger_count: usize,
    idx: usize,
    is_selected: bool,
    prev_idx: Option<usize>,
    next_idx: Option<usize>,
    actions: &mut Vec<(&'static str, Json)>,
    new_active_row: &mut Option<usize>,
    pending_move_batch: &mut Option<PendingTriggerMoveBatch>,
) {
    let multi_selected = triggers_state.selected_rows.len() > 1 && is_selected;
    let selected: Vec<usize> = triggers_state.selected_rows.iter().copied().collect();
    if multi_selected {
        let active_seq: &[usize] = triggers_state
            .last_display_groups
            .iter()
            .find(|g| selected.iter().all(|s| g.contains(s)))
            .map_or(triggers_state.last_display_order.as_slice(), Vec::as_slice);
        if dir_down {
            let last_pos = selected
                .iter()
                .filter_map(|s| active_seq.iter().position(|&x| x == *s))
                .max();
            if let Some(p) = last_pos
                && let Some(&below_idx) = active_seq.get(p + 1)
            {
                let (moves, new_selected) = plan_trigger_moves(
                    trigger_count,
                    &selected,
                    (below_idx + 1).min(trigger_count),
                );
                if !moves.is_empty() {
                    let focus_idx = new_selected.last().copied();
                    *pending_move_batch = Some(PendingTriggerMoveBatch {
                        moves,
                        new_selected,
                        focus_idx,
                    });
                }
            }
        } else {
            let first_pos = selected
                .iter()
                .filter_map(|s| active_seq.iter().position(|&x| x == *s))
                .min();
            if let Some(p) = first_pos
                && p > 0
                && let Some(&above_idx) = active_seq.get(p - 1)
            {
                let (moves, new_selected) = plan_trigger_moves(trigger_count, &selected, above_idx);
                if !moves.is_empty() {
                    let focus_idx = new_selected.first().copied();
                    *pending_move_batch = Some(PendingTriggerMoveBatch {
                        moves,
                        new_selected,
                        focus_idx,
                    });
                }
            }
        }
    } else if let Some(to) = if dir_down { next_idx } else { prev_idx } {
        let params = match selected_layer {
            Some(lid) => serde_json::json!({
                "slide": slide_id,
                "layer": lid,
                "from": idx,
                "to": to,
            }),
            None => serde_json::json!({
                "slide": slide_id,
                "from": idx,
                "to": to,
            }),
        };
        actions.push(("trigger.move", params));
        *new_active_row = Some(to);
        triggers_state.selected_rows.clear();
        triggers_state.selected_rows.insert(to);
        triggers_state.selection_anchor = Some(to);
        triggers_state.selection_cursor = Some(to);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_trigger_row_actions(
    ui: &mut Ui,
    row_rect: egui::Rect,
    desc_zone_bounds: egui::Rect,
    occupied_rects: &[egui::Rect],
    editor_ui: &mut crate::UiState,
    slide: &Slide,
    course: &Course,
    selected_layer: Option<&str>,
    trigger_count: usize,
    idx: usize,
    trig: &Trigger,
    is_selected: bool,
    prev_idx: Option<usize>,
    next_idx: Option<usize>,
    actions: &mut Vec<(&'static str, Json)>,
    new_active_row: &mut Option<usize>,
    pending_move_batch: &mut Option<PendingTriggerMoveBatch>,
    copy_clicked: &mut bool,
    copy_selected_clicked: &mut bool,
) {
    let (more_rect, extra_rect) = trigger_action_rects(
        row_rect,
        desc_zone_bounds,
        occupied_rects,
        crate::i18n::is_rtl(),
    );
    let form_open = editor_ui.trigger_form.is_some();
    let move_state = trigger_move_state(
        &editor_ui.triggers,
        is_selected,
        prev_idx,
        next_idx,
        form_open,
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(more_rect), |ui| {
        // More: every row action is always available here.
        let more = crate::widgets::icon_button(
            ui,
            coursecraft_render::Icon::DotsThree,
            tl!("More trigger actions"),
        );
        // The row stays active so the menu below survives the pointer leaving it.
        if more.clicked() {
            *new_active_row = Some(idx);
        }
        egui::Popup::menu(&more).show(|ui| {
            render_trigger_more_menu(
                ui,
                editor_ui,
                slide,
                course,
                selected_layer,
                trigger_count,
                idx,
                trig,
                is_selected,
                prev_idx,
                next_idx,
                form_open,
                &move_state,
                actions,
                new_active_row,
                pending_move_batch,
                copy_clicked,
                copy_selected_clicked,
            );
        });
    });
    if let Some(extra_rect) = extra_rect {
        render_trigger_quick_buttons(
            ui,
            extra_rect,
            editor_ui,
            slide,
            course,
            selected_layer,
            trigger_count,
            idx,
            trig,
            is_selected,
            prev_idx,
            next_idx,
            form_open,
            actions,
            new_active_row,
            pending_move_batch,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn render_trigger_more_menu(
    ui: &mut Ui,
    editor_ui: &mut crate::UiState,
    slide: &Slide,
    course: &Course,
    selected_layer: Option<&str>,
    trigger_count: usize,
    idx: usize,
    trig: &Trigger,
    is_selected: bool,
    prev_idx: Option<usize>,
    next_idx: Option<usize>,
    form_open: bool,
    move_state: &TriggerMoveState,
    actions: &mut Vec<(&'static str, Json)>,
    new_active_row: &mut Option<usize>,
    pending_move_batch: &mut Option<PendingTriggerMoveBatch>,
    copy_clicked: &mut bool,
    copy_selected_clicked: &mut bool,
) {
    if ui.button(tl!("Edit trigger")).clicked() {
        *new_active_row = Some(idx);
        editor_ui.trigger_form = Some(TriggerFormState::from_existing(
            idx,
            trig,
            slide,
            selected_layer,
            course,
        ));
        ui.close();
    }
    if ui
        .add_enabled(move_state.can_up, egui::Button::new(tl!("Move trigger up")))
        .on_disabled_hover_text(move_state.up_tip)
        .clicked()
    {
        perform_trigger_move(
            false,
            &mut editor_ui.triggers,
            &slide.id,
            selected_layer,
            trigger_count,
            idx,
            is_selected,
            prev_idx,
            next_idx,
            actions,
            new_active_row,
            pending_move_batch,
        );
        ui.close();
    }
    if ui
        .add_enabled(
            move_state.can_down,
            egui::Button::new(tl!("Move trigger down")),
        )
        .on_disabled_hover_text(move_state.down_tip)
        .clicked()
    {
        perform_trigger_move(
            true,
            &mut editor_ui.triggers,
            &slide.id,
            selected_layer,
            trigger_count,
            idx,
            is_selected,
            prev_idx,
            next_idx,
            actions,
            new_active_row,
            pending_move_batch,
        );
        ui.close();
    }
    ui.separator();
    if ui
        .add_enabled(!form_open, egui::Button::new(tl!("Duplicate")))
        .on_disabled_hover_text(tl!("Close the trigger editor to duplicate triggers"))
        .clicked()
    {
        actions.push((
            "trigger.add",
            trigger_params(&slide.id, selected_layer, trig, Some(idx + 1), None),
        ));
        ui.close();
    }
    if ui.button(tl!("Copy")).clicked() {
        if editor_ui.triggers.selected_rows.contains(&idx)
            && editor_ui.triggers.selected_rows.len() > 1
        {
            *copy_selected_clicked = true;
        } else {
            editor_ui.copied_triggers = vec![trig.clone()];
            *copy_clicked = true;
        }
        ui.close();
    }
    let label = if trig.disabled {
        tl!("Enable")
    } else {
        tl!("Disable")
    };
    if ui.button(label).clicked() {
        let mut toggled = trig.clone();
        toggled.disabled = !toggled.disabled;
        actions.push((
            "trigger.update",
            trigger_params(&slide.id, selected_layer, &toggled, None, Some(idx)),
        ));
        ui.close();
    }
    ui.separator();
    if ui
        .add_enabled(!form_open, egui::Button::new(tl!("Delete trigger")))
        .on_disabled_hover_text(tl!("Close the trigger editor first"))
        .clicked()
    {
        let params = match selected_layer {
            Some(lid) => serde_json::json!({
                "slide": slide.id,
                "layer": lid,
                "index": idx,
            }),
            None => serde_json::json!({
                "slide": slide.id,
                "index": idx,
            }),
        };
        actions.push(("trigger.delete", params));
        ui.close();
    }
}

#[allow(clippy::too_many_arguments)]
fn render_trigger_quick_buttons(
    ui: &mut Ui,
    extra_rect: egui::Rect,
    editor_ui: &mut crate::UiState,
    slide: &Slide,
    course: &Course,
    selected_layer: Option<&str>,
    trigger_count: usize,
    idx: usize,
    trig: &Trigger,
    is_selected: bool,
    prev_idx: Option<usize>,
    next_idx: Option<usize>,
    form_open: bool,
    actions: &mut Vec<(&'static str, Json)>,
    new_active_row: &mut Option<usize>,
    pending_move_batch: &mut Option<PendingTriggerMoveBatch>,
) {
    ui.scope_builder(egui::UiBuilder::new().max_rect(extra_rect), |ui| {
        ui.with_layout(crate::i18n::trailing_layout(), |ui| {
            ui.spacing_mut().item_spacing.x = coursecraft_render::SPACE_XS;
            // Delete
            if crate::widgets::icon_button_danger_reason(
                ui,
                coursecraft_render::Icon::Trash,
                !form_open,
                tl!("Delete trigger"),
                tl!("Close the trigger editor first"),
            )
            .clicked()
            {
                let params = match selected_layer {
                    Some(lid) => serde_json::json!({
                        "slide": slide.id,
                        "layer": lid,
                        "index": idx,
                    }),
                    None => serde_json::json!({
                        "slide": slide.id,
                        "index": idx,
                    }),
                };
                actions.push(("trigger.delete", params));
            }

            render_trigger_move_buttons(
                ui,
                &mut editor_ui.triggers,
                &slide.id,
                selected_layer,
                trigger_count,
                idx,
                is_selected,
                prev_idx,
                next_idx,
                form_open,
                actions,
                new_active_row,
                pending_move_batch,
            );

            // Edit
            if crate::widgets::icon_button(
                ui,
                coursecraft_render::Icon::PencilSimple,
                tl!("Edit trigger"),
            )
            .clicked()
            {
                editor_ui.trigger_form = Some(TriggerFormState::from_existing(
                    idx,
                    trig,
                    slide,
                    selected_layer,
                    course,
                ));
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn render_trigger_move_buttons(
    ui: &mut Ui,
    triggers_state: &mut TriggersState,
    slide_id: &str,
    selected_layer: Option<&str>,
    trigger_count: usize,
    idx: usize,
    is_selected: bool,
    prev_idx: Option<usize>,
    next_idx: Option<usize>,
    form_open: bool,
    actions: &mut Vec<(&'static str, Json)>,
    new_active_row: &mut Option<usize>,
    pending_move_batch: &mut Option<PendingTriggerMoveBatch>,
) {
    let ms = trigger_move_state(triggers_state, is_selected, prev_idx, next_idx, form_open);
    if crate::widgets::icon_button_enabled(
        ui,
        coursecraft_render::Icon::ArrowDown,
        ms.can_down,
        ms.down_tip,
    )
    .clicked()
    {
        perform_trigger_move(
            true,
            triggers_state,
            slide_id,
            selected_layer,
            trigger_count,
            idx,
            is_selected,
            prev_idx,
            next_idx,
            actions,
            new_active_row,
            pending_move_batch,
        );
    }
    if crate::widgets::icon_button_enabled(
        ui,
        coursecraft_render::Icon::ArrowUp,
        ms.can_up,
        ms.up_tip,
    )
    .clicked()
    {
        perform_trigger_move(
            false,
            triggers_state,
            slide_id,
            selected_layer,
            trigger_count,
            idx,
            is_selected,
            prev_idx,
            next_idx,
            actions,
            new_active_row,
            pending_move_batch,
        );
    }
}

fn render_trigger_selection_controls(
    ui: &mut Ui,
    sel_count: usize,
    form_open: bool,
    text_secondary: egui::Color32,
) -> (bool, bool) {
    let mut copy_clicked = false;
    let mut delete_clicked = false;
    let count_text = if sel_count == 1 {
        tl!("1 trigger selected").to_string()
    } else {
        craft_i18n::fmt(
            tl!("{n} triggers selected"),
            &[("n", &sel_count.to_string())],
        )
    };
    let count_resp = ui.label(coursecraft_render::small(count_text.clone()).color(text_secondary));
    count_resp
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, count_text.clone()));
    if sel_count > 1 {
        if crate::quiet_button(ui, tl!("Copy"), crate::QuietTone::Secondary, true).clicked() {
            copy_clicked = true;
        }
        if crate::quiet_button(ui, tl!("Delete"), crate::QuietTone::Danger, !form_open)
            .on_disabled_hover_text(tl!("Close the trigger editor first"))
            .clicked()
        {
            delete_clicked = true;
        }
    }
    (copy_clicked, delete_clicked)
}

pub fn show_triggers_tab(
    editor: &mut crate::Editor,
    ui: &mut Ui,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let tab_rect = ui.max_rect();
    let slide_id = editor.selection.slide.clone();
    let selected_layer = editor.selection.layer.clone();
    let mut paste_clicked = false;
    let mut copy_clicked = false;
    let mut copy_selected_clicked = false;
    let mut delete_selected_clicked = false;
    let mut open_variables = false;
    let mut pending_move_batch: Option<PendingTriggerMoveBatch> = None;
    let active_id = ui.make_persistent_id("triggers_active_row");
    {
        let crate::Editor {
            session,
            selection,
            ui: editor_ui,
            ..
        } = editor;
        let Some(slide) = session.course.slide(&selection.slide) else {
            ui.label(tl!("No slide selected"));
            return;
        };

        let triggers: &[Trigger] = match &selected_layer {
            Some(lid) => match slide.layer(lid) {
                Some(l) => &l.triggers,
                None => &[],
            },
            None => &slide.triggers,
        };
        let owner_key = format!("{}/{}", slide.id, selected_layer.as_deref().unwrap_or(""));
        editor_ui
            .triggers
            .sync_selection(&owner_key, triggers.len());
        editor_ui.triggers.row_rects.clear();
        editor_ui.triggers.row_ids.clear();
        editor_ui.triggers.last_display_order.clear();
        editor_ui.triggers.last_display_groups.clear();
        editor_ui.triggers.last_event_headers.clear();
        editor_ui.triggers.inline_token_rects.clear();
        editor_ui.triggers.inline_token_kinds.clear();
        if editor_ui.trigger_form.is_some() {
            editor_ui.triggers.inline_picker = None;
        }
        if editor_ui.trigger_form.is_some()
            || (editor_ui.triggers.active_row_drag.is_some()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
        {
            editor_ui.triggers.active_row_drag = None;
        }
        let drag_moved_now = editor_ui
            .triggers
            .active_row_drag
            .as_ref()
            .is_some_and(|d| d.moved);

        let trigger_prefix =
            trigger_list_path_prefix(&session.course, &slide.id, selected_layer.as_deref());
        let trigger_issues: Vec<Vec<crate::ValidationIssueSummary>> = (0..triggers.len())
            .map(|idx| {
                trigger_prefix
                    .as_ref()
                    .and_then(|prefix| {
                        editor_ui
                            .trigger_issues_by_path
                            .get(&format!("{prefix}/{idx}"))
                    })
                    .cloned()
                    .unwrap_or_default()
            })
            .collect();
        let problem_indices: Vec<usize> = trigger_issues
            .iter()
            .enumerate()
            .filter_map(|(idx, issues)| (!issues.is_empty()).then_some(idx))
            .collect();

        let p = coursecraft_render::palette(ui.ctx());
        // Inset the panel body so text never touches the dock divider.
        let top_pad = if ui.spacing().extra_text_line_spacing > 0.0 {
            coursecraft_render::SPACE_XS as i8
        } else {
            0
        };
        egui::Frame::NONE
            .inner_margin(egui::Margin {
                left: coursecraft_render::SPACE_6 as i8,
                right: coursecraft_render::SPACE_SM as i8,
                top: top_pad,
                bottom: 0,
            })
            .show(ui, |ui| {
        let panel_content_w = (tab_rect.width()
            - coursecraft_render::SPACE_6
            - coursecraft_render::SPACE_SM)
            .max(80.0);
        ui.set_max_width(panel_content_w);
        // Header row: caption on the left, quiet actions on the right.
        // When the row is too narrow for both, put the caption on row 1
        // (truncated with a tooltip if still wider than the panel) and
        // wrap the actions onto row 2 so nothing ever overlaps.
        let header = match &selected_layer {
            Some(lid) => craft_i18n::fmt(
                tl!("Triggers on layer {name}"),
                &[("name", layer_name(slide, lid).as_str())],
            ),
            None => tl!("Triggers on this slide").to_string(),
        };
        let can_paste = !editor_ui.copied_triggers.is_empty();
        let btn_font = egui::TextStyle::Button.resolve(ui.style());
        let cap_font = egui::FontId::new(
            coursecraft_render::SIZE_CAPTION,
            egui::FontFamily::Name("ui-semibold".into()),
        );
        let text_w = |ctx: &egui::Context, s: &str, f: egui::FontId| {
            ctx.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(s.to_owned(), f, egui::Color32::PLACEHOLDER)
                    .size()
                    .x
            })
        };
        let ui_ctx = ui.ctx().clone();
        let header_w = text_w(&ui_ctx, &header, cap_font);
        let mut actions_w = text_w(&ui_ctx, tl!("Variables"), btn_font.clone()) + 14.0;
        if can_paste {
            actions_w += text_w(&ui_ctx, tl!("Paste triggers"), btn_font.clone()) + 18.0;
        }
        if !triggers.is_empty() {
            actions_w += text_w(&ui_ctx, tl!("+ Add trigger"), btn_font) + 18.0;
        }
        let header_fits_one_row = header_w + actions_w + 12.0 <= ui.available_width();
        let mut draw_header_actions = |ui: &mut Ui| {
            if !triggers.is_empty()
                && crate::quiet_button(ui, tl!("+ Add trigger"), crate::QuietTone::Accent, true)
                    .clicked()
            {
                let default_target = default_trigger_target(selection, &session.course, slide);
                editor_ui.trigger_form = Some(
                    TriggerFormState::new_for_owner(
                        slide,
                        selected_layer.as_deref(),
                        &session.course,
                    )
                    .with_selected_object(slide, default_target.as_deref()),
                );
            }
            if can_paste
                && crate::quiet_button(ui, tl!("Paste triggers"), crate::QuietTone::Accent, true)
                    .clicked()
            {
                paste_clicked = true;
            }
            if crate::quiet_button(ui, tl!("Variables"), crate::QuietTone::Secondary, true)
                .clicked()
            {
                open_variables = true;
            }
        };
        if header_fits_one_row {
            ui.horizontal(|ui| {
                ui.label(coursecraft_render::caption(&header).color(p.text_secondary));
                ui.with_layout(crate::i18n::trailing_layout(), |ui| {
                    draw_header_actions(ui);
                });
            });
        } else {
            let lbl = ui.add(
                egui::Label::new(coursecraft_render::caption(&header).color(p.text_secondary))
                    .truncate(),
            );
            lbl.on_hover_text(&header);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                draw_header_actions(ui);
            });
        }

        ui.separator();

        // The row the user last clicked keeps its actions visible. It is remembered per owner
        // (slide and layer) so switching slides starts clean.
        let active_row: Option<usize> = ui.data(|d| {
            d.get_temp::<(String, usize)>(active_id)
                .and_then(|(k, i)| (k == owner_key).then_some(i))
        });
        let mut new_active_row: Option<usize> = None;
        let mut clear_active_row = false;

        if !problem_indices.is_empty() {
            let has_error = problem_indices.iter().any(|&idx| {
                trigger_issues
                    .get(idx)
                    .is_some_and(|issues| issues.iter().any(|i| i.severity == "error"))
            });
            let note_color = if has_error { p.danger } else { p.warning };
            let note = match (selected_layer.is_some(), problem_indices.len()) {
                (true, 1) => tl!("1 trigger on this layer needs attention").to_string(),
                (false, 1) => tl!("1 trigger on this slide needs attention").to_string(),
                (true, n) => craft_i18n::fmt(
                    tl!("{n} triggers on this layer need attention"),
                    &[("n", &n.to_string())],
                ),
                (false, n) => craft_i18n::fmt(
                    tl!("{n} triggers on this slide need attention"),
                    &[("n", &n.to_string())],
                ),
            };
            let warn_btn_label = tl!("Fix the first one");
            let warn_btn_w = text_w(
                &ui_ctx,
                warn_btn_label,
                egui::TextStyle::Button.resolve(ui.style()),
            ) + 18.0;
            let warn_note_w = text_w(&ui_ctx, &note, egui::TextStyle::Small.resolve(ui.style()));
            let warn_icon_w = coursecraft_render::ICON_SM + ui.spacing().item_spacing.x;
            let warn_one_row = problem_indices.is_empty()
                || (warn_icon_w + warn_note_w + warn_btn_w + 12.0 <= panel_content_w);
            let mut draw_fix_btn = |ui: &mut Ui| {
                if let Some(&first_idx) = problem_indices.first()
                    && let Some(trig) = triggers.get(first_idx)
                    && crate::quiet_button(ui, warn_btn_label, crate::QuietTone::Accent, true)
                        .clicked()
                {
                    new_active_row = Some(first_idx);
                    editor_ui.trigger_form = Some(TriggerFormState::from_existing(
                        first_idx,
                        trig,
                        slide,
                        selected_layer.as_deref(),
                        &session.course,
                    ));
                }
            };
            if warn_one_row {
                ui.horizontal(|ui| {
                    ui.label(
                        coursecraft_render::icon(
                            coursecraft_render::Icon::Warning,
                            coursecraft_render::ICON_SM,
                        )
                        .color(note_color),
                    );
                    ui.add(
                        egui::Label::new(
                            coursecraft_render::small(&note)
                                .color(note_color)
                                .line_height(coursecraft_render::ui_line_height(
                                    ui.ctx(),
                                    coursecraft_render::SIZE_SMALL,
                                )),
                        )
                        .wrap(),
                    );
                    draw_fix_btn(ui);
                });
            } else {
                ui.horizontal(|ui| {
                    ui.label(
                        coursecraft_render::icon(
                            coursecraft_render::Icon::Warning,
                            coursecraft_render::ICON_SM,
                        )
                        .color(note_color),
                    );
                    let note_w = (panel_content_w - warn_icon_w - 4.0).max(40.0);
                    let note_line_h = coursecraft_render::ui_line_height(
                        ui.ctx(),
                        coursecraft_render::SIZE_SMALL,
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(note_w, coursecraft_render::ICON_SM),
                        crate::i18n::column_layout(),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    coursecraft_render::small(&note)
                                        .color(note_color)
                                        .line_height(note_line_h),
                                )
                                .wrap(),
                            );
                        },
                    );
                });
                ui.horizontal(|ui| {
                    ui.add_space(warn_icon_w);
                    draw_fix_btn(ui);
                });
            }
        }

        type TriggerRow<'a> = (usize, &'a Trigger, String);
        let mut visible: Vec<TriggerRow<'_>> = Vec::new();
        let mut show_footer_bar = false;
        if !triggers.is_empty() {
            let panel_width = panel_content_w;
            let inline_selection = panel_width >= 760.0;
            let filter_w = if inline_selection {
                (panel_width - 340.0).clamp(100.0, 200.0)
            } else {
                let clear_reserve = if triggers.is_empty() || editor_ui.triggers.filter.is_empty() {
                    0.0
                } else {
                    28.0
                };
                (panel_width - clear_reserve - 4.0).max(80.0)
            };
            let draw_filter_input = |ui: &mut Ui, triggers_ui: &mut TriggersState| {
                let hint = tl!("Filter triggers…");
                crate::widgets::text_field(ui, egui::TextEdit::singleline(&mut triggers_ui.filter)
                        .hint_text(crate::widgets::hint_text(ui, hint))
                        .align(crate::i18n::text_edit_align())
                        .desired_width(filter_w))
                .on_hover_text(hint);
                if !triggers_ui.filter.is_empty()
                    && crate::widgets::icon_button(
                        ui,
                        coursecraft_render::Icon::X,
                        tl!("Clear filter"),
                    )
                    .clicked()
                {
                    triggers_ui.filter.clear();
                }
            };
            let draw_group_toggles = |ui: &mut Ui, triggers_ui: &mut TriggersState| {
                if crate::widgets::wrapping_checkbox(
                    ui,
                    &mut triggers_ui.group_by_object,
                    tl!("Group by object"),
                )
                .changed()
                    && triggers_ui.group_by_object
                {
                    triggers_ui.group_by_event = false;
                }
                if crate::widgets::wrapping_checkbox(
                    ui,
                    &mut triggers_ui.group_by_event,
                    tl!("Group by event"),
                )
                .changed()
                    && triggers_ui.group_by_event
                {
                    triggers_ui.group_by_object = false;
                }
            };
            let draw_filter_controls = |ui: &mut Ui, triggers_ui: &mut TriggersState| {
                draw_filter_input(ui, triggers_ui);
                draw_group_toggles(ui, triggers_ui);
            };
            let filter_and_prune = |triggers_ui: &mut TriggersState| -> Vec<TriggerRow<'_>> {
                let filter_lower = triggers_ui.filter.trim().to_ascii_lowercase();
                let rows: Vec<TriggerRow<'_>> = triggers
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, trig)| {
                        let desc = describe_with_course(trig, slide, &session.course);
                        if filter_lower.is_empty()
                            || desc.to_ascii_lowercase().contains(&filter_lower)
                        {
                            Some((idx, trig, desc))
                        } else {
                            None
                        }
                    })
                    .collect();
                if !filter_lower.is_empty() {
                    triggers_ui
                        .selected_rows
                        .retain(|idx| rows.iter().any(|(v_idx, _, _)| v_idx == idx));
                    if triggers_ui
                        .selection_anchor
                        .is_some_and(|a| !rows.iter().any(|(v_idx, _, _)| *v_idx == a))
                    {
                        triggers_ui.selection_anchor = None;
                    }
                    if triggers_ui
                        .selection_cursor
                        .is_some_and(|c| !rows.iter().any(|(v_idx, _, _)| *v_idx == c))
                    {
                        triggers_ui.selection_cursor = None;
                    }
                }
                rows
            };

            if inline_selection {
                ui.horizontal(|ui| {
                    draw_filter_controls(ui, &mut editor_ui.triggers);
                    visible = filter_and_prune(&mut editor_ui.triggers);
                    let sel_count = editor_ui.triggers.selected_rows.len();
                    if sel_count > 0 {
                        ui.separator();
                        let (copy_clicked, delete_clicked) = render_trigger_selection_controls(
                            ui,
                            sel_count,
                            editor_ui.trigger_form.is_some(),
                            p.text_secondary,
                        );
                        copy_selected_clicked |= copy_clicked;
                        delete_selected_clicked |= delete_clicked;
                    }
                });
            } else {
                let body_font = egui::TextStyle::Body.resolve(ui.style());
                let obj_w = text_w(&ui_ctx, tl!("Group by object"), body_font.clone()) + 26.0;
                let evt_w = text_w(&ui_ctx, tl!("Group by event"), body_font.clone()) + 26.0;
                if obj_w + evt_w + 8.0 <= panel_width {
                    // Wide enough for both checkboxes (English at default 320 px panel width).
                    ui.horizontal(|ui| {
                        draw_filter_input(ui, &mut editor_ui.triggers);
                    });
                    ui.horizontal(|ui| {
                        draw_group_toggles(ui, &mut editor_ui.triggers);
                    });
                } else {
                    // Compact single row: filter input beside a "Group by" menu button.
                    let none_lbl = tl!("None");
                    let obj_lbl = tl!("Object");
                    let evt_lbl = tl!("Event");
                    let group_lbl = tl!("Group by");
                    let active_lbl = if editor_ui.triggers.group_by_object {
                        obj_lbl
                    } else if editor_ui.triggers.group_by_event {
                        evt_lbl
                    } else {
                        group_lbl
                    };
                    let item_gap = ui.spacing().item_spacing.x;
                    let pad_reserve = ui.spacing().button_padding.x * 2.0
                        + ui.spacing().icon_width
                        + ui.spacing().icon_spacing;
                    let max_menu_w = (panel_width * 0.45).clamp(76.0, 140.0);
                    let measured_menu_w =
                        text_w(&ui_ctx, active_lbl, body_font.clone()) + pad_reserve;
                    let menu_w = measured_menu_w.clamp(68.0, max_menu_w);
                    let max_label_w = (menu_w - pad_reserve).max(24.0);
                    let shown_lbl = {
                        let mut job = egui::text::LayoutJob::simple_singleline(
                            active_lbl.to_owned(),
                            body_font,
                            p.text,
                        );
                        job.wrap = egui::text::TextWrapping::truncate_at_width(max_label_w);
                        let galley = ui.painter().layout_job(job);
                        if galley.elided {
                            galley
                                .rows
                                .first()
                                .map_or_else(|| active_lbl.to_owned(), |r| r.text().to_owned())
                        } else {
                            active_lbl.to_owned()
                        }
                    };
                    let has_clear = !editor_ui.triggers.filter.is_empty();
                    let clear_w = if has_clear {
                        coursecraft_render::CONTROL_COMPACT + item_gap
                    } else {
                        0.0
                    };
                    // Account for actual gap + combo box outer width so it keeps right padding.
                    let compact_filter_w =
                        (panel_width - menu_w - item_gap - clear_w - 6.0).max(56.0);
                    ui.horizontal(|ui| {
                        let hint = tl!("Filter triggers…");
                        crate::widgets::text_field(ui, egui::TextEdit::singleline(&mut editor_ui.triggers.filter)
                                .hint_text(crate::widgets::hint_text(ui, hint))
                                .align(crate::i18n::text_edit_align())
                                .desired_width(compact_filter_w))
                        .on_hover_text(hint);
                        if has_clear
                            && crate::widgets::icon_button(
                                ui,
                                coursecraft_render::Icon::X,
                                tl!("Clear filter"),
                            )
                            .clicked()
                        {
                            editor_ui.triggers.filter.clear();
                        }
                        let combo = egui::ComboBox::from_id_salt("triggers_group_by_menu")
                            .width(menu_w)
                            .selected_text(shown_lbl)
                            .show_ui(ui, |ui| {
                                let is_none = !editor_ui.triggers.group_by_object
                                    && !editor_ui.triggers.group_by_event;
                                if ui.selectable_label(is_none, none_lbl).clicked() {
                                    editor_ui.triggers.group_by_object = false;
                                    editor_ui.triggers.group_by_event = false;
                                }
                                if ui
                                    .selectable_label(editor_ui.triggers.group_by_object, obj_lbl)
                                    .clicked()
                                {
                                    editor_ui.triggers.group_by_object = true;
                                    editor_ui.triggers.group_by_event = false;
                                }
                                if ui
                                    .selectable_label(editor_ui.triggers.group_by_event, evt_lbl)
                                    .clicked()
                                {
                                    editor_ui.triggers.group_by_object = false;
                                    editor_ui.triggers.group_by_event = true;
                                }
                            });
                        combo.response.on_hover_text(group_lbl);
                    });
                }
                visible = filter_and_prune(&mut editor_ui.triggers);
                show_footer_bar = !editor_ui.triggers.selected_rows.is_empty();
            }
        }

        let mut scroll_area = ScrollArea::vertical()
            .id_salt("triggers_list_scroll")
            .auto_shrink([false, false])
            .min_scrolled_height(0.0);
        if show_footer_bar {
            scroll_area = scroll_area.max_height((ui.available_height() - 28.0).max(24.0));
        }
        let scroll_out = scroll_area.show(ui, |ui| {
                if triggers.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(20.0);
                        let empty_msg = if selected_layer.is_some() {
                            tl!("No triggers on this layer yet. Triggers make objects respond to clicks, timing and variables.")
                        } else {
                            tl!("No triggers on this slide yet. Triggers make objects respond to clicks, timing and variables.")
                        };
                        ui.label(
                            RichText::new(empty_msg)
                                .color(p.text_secondary)
                                .size(coursecraft_render::SIZE_BODY),
                        );
                        ui.add_space(12.0);
                        if crate::primary_button(ui, tl!("+ Add trigger")).clicked() {
                            let default_target =
                                default_trigger_target(selection, &session.course, slide);
                            editor_ui.trigger_form = Some(
                                TriggerFormState::new_for_owner(
                                    slide,
                                    selected_layer.as_deref(),
                                    &session.course,
                                )
                                .with_selected_object(slide, default_target.as_deref()),
                            );
                        }
                    });
                    return;
                }

                if visible.is_empty() {
                    editor_ui.triggers.selected_rows.clear();
                    editor_ui.triggers.selection_anchor = None;
                    editor_ui.triggers.selection_cursor = None;
                    ui.vertical_centered(|ui| {
                        ui.add_space(16.0);
                        ui.label(
                            RichText::new(tl!("No triggers match the filter."))
                                .color(p.text_secondary)
                                .size(coursecraft_render::SIZE_BODY),
                        );
                    });
                    return;
                }

                let active_target = default_trigger_target(selection, &session.course, slide);
                type GroupHeader = Option<(String, bool)>;
                let groups: Vec<(GroupHeader, Vec<TriggerRow<'_>>)> =
                    if editor_ui.triggers.group_by_object {
                        let mut grouped: Vec<(Option<String>, String, Vec<TriggerRow<'_>>)> =
                            Vec::new();
                        for item in visible {
                            let key = event_object_id(&item.1.when).map(str::to_owned);
                            if let Some(existing) = grouped.iter_mut().find(|(k, _, _)| *k == key) {
                                existing.2.push(item);
                            } else {
                                let label = match key.as_deref() {
                                    Some(id) => target_display_name(slide, id),
                                    None => tl!("Slide").to_string(),
                                };
                                grouped.push((key, label, vec![item]));
                            }
                        }
                        grouped
                            .into_iter()
                            .map(|(key, label, rows)| {
                                let selected = active_target.is_some() && key == active_target;
                                (Some((label, selected)), rows)
                            })
                            .collect()
                    } else if editor_ui.triggers.group_by_event {
                        let mut grouped: Vec<(
                            &coursecraft_course::Event,
                            String,
                            Vec<TriggerRow<'_>>,
                        )> = Vec::new();
                        for item in visible {
                            if let Some(existing) =
                                grouped.iter_mut().find(|(ev, _, _)| *ev == &item.1.when)
                            {
                                existing.2.push(item);
                            } else {
                                let desc = describe_event(&item.1.when, slide);
                                let label =
                                    craft_i18n::fmt(tl!("When {event}"), &[("event", &desc)]);
                                grouped.push((&item.1.when, label, vec![item]));
                            }
                        }
                        grouped
                            .into_iter()
                            .map(|(ev, label, rows)| {
                                let selected = active_target.is_some()
                                    && event_object_id(ev).map(str::to_owned) == active_target;
                                (Some((label, selected)), rows)
                            })
                            .collect()
                    } else {
                        vec![(None, visible)]
                    };

                // Highlights for the selected object or group, and the one-time scroll.
                let highlight_of = |trig: &Trigger| -> Option<RowHighlight> {
                    active_target
                        .as_deref()
                        .and_then(|target| row_highlight(trig, target))
                };
                editor_ui.triggers.row_highlights.clear();
                editor_ui.triggers.highlighted_header = None;
                let scroll_key = active_target
                    .as_deref()
                    .map(|target| format!("{}/{}/{target}", slide.id, owner_key));
                let scroll_now = match &scroll_key {
                    Some(key) => editor_ui.triggers.last_scroll_key.as_ref() != Some(key),
                    None => {
                        editor_ui.triggers.last_scroll_key = None;
                        false
                    }
                };
                // The first own row, else the first related row, in drawing order.
                let scroll_idx: Option<usize> = if scroll_now {
                    let all = || groups.iter().flat_map(|(_, rows)| rows.iter());
                    all()
                        .find(|(_, trig, _)| highlight_of(trig) == Some(RowHighlight::Own))
                        .or_else(|| all().find(|(_, trig, _)| highlight_of(trig).is_some()))
                        .map(|(idx, _, _)| *idx)
                } else {
                    None
                };
                if scroll_now {
                    editor_ui.triggers.last_scroll_key = scroll_key;
                }

                let display_order: Vec<usize> = groups
                    .iter()
                    .flat_map(|(_, rows)| rows.iter().map(|(idx, _, _)| *idx))
                    .collect();
                editor_ui.triggers.last_display_order = display_order.clone();
                editor_ui.triggers.last_display_groups = groups
                    .iter()
                    .map(|(_, rows)| rows.iter().map(|(idx, _, _)| *idx).collect())
                    .collect();

                for (group_header, rows) in groups {
                    if let Some((header, selected)) = group_header {
                        if !editor_ui.triggers.group_by_object && editor_ui.triggers.group_by_event
                        {
                            editor_ui.triggers.last_event_headers.push(header.clone());
                        }
                        ui.add_space(coursecraft_render::SPACE_SM);
                        let header_text = coursecraft_render::caption(header.clone())
                            .color(if selected { p.accent } else { p.text_secondary })
                            .strong();
                        if selected {
                            editor_ui.triggers.highlighted_header = Some(header);
                            let row = ui
                                .horizontal(|ui| {
                                    ui.add_space(coursecraft_render::SPACE_XS);
                                    ui.label(header_text);
                                })
                                .response
                                .rect;
                            let bar = egui::Rect::from_min_size(
                                row.min,
                                egui::vec2(3.0, row.height()),
                            );
                            ui.painter().rect_filled(bar, 0.0, p.accent);
                        } else {
                            ui.label(header_text);
                        }
                    }
                    let row_neighbors: Vec<(Option<usize>, Option<usize>)> = (0..rows.len())
                        .map(|pos| {
                            let prev = pos.checked_sub(1).map(|p_idx| rows[p_idx].0);
                            let next = (pos + 1 < rows.len()).then(|| rows[pos + 1].0);
                            (prev, next)
                        })
                        .collect();
                    for (pos, (idx, trig, desc)) in rows.into_iter().enumerate() {
                        ui.push_id(idx, |ui| {
                        let (prev_idx, next_idx) = row_neighbors[pos];
                        let avail_w = ui.available_width().min(panel_content_w);
                        let has_issue = trigger_issues.get(idx).is_some_and(|v| !v.is_empty());
                        let prefix_w = coursecraft_render::SPACE_SM
                            + coursecraft_render::SPACE_20
                            + ui.spacing().item_spacing.x * 2.0
                            + if has_issue {
                                coursecraft_render::ICON_SM + ui.spacing().item_spacing.x
                            } else {
                                0.0
                            };
                        let is_selected = editor_ui.triggers.selected_rows.contains(&idx);
                        // Always reserve space for the More button only so text never moves,
                        // rewraps, or gets covered on hover, selection, or focus.
                        let est_base_h =
                            measure_trigger_row_height(ui, &desc, avail_w, prefix_w, trig.disabled);
                        let est_row_rect = egui::Rect::from_min_size(
                            ui.cursor().min,
                            egui::vec2(avail_w, est_base_h),
                        );
                        // No row hover while a menu or popup covers the pointer.
                        let hovered = ui.ctx().pointer_hover_pos().is_some_and(|pos| {
                            ui.clip_rect().intersect(est_row_rect).contains(pos)
                                && crate::widgets::pointer_reaches(ui, pos)
                        });
                        let show_actions = hovered
                            || active_row == Some(idx)
                            || (is_selected
                                && (editor_ui.triggers.selected_rows.len() == 1
                                    || editor_ui.triggers.selection_cursor == Some(idx)));
                        // Keep row height stable across hover/selection so subsequent rows
                        // never jump under the pointer while clicking or dragging.
                        let row_h = est_base_h;
                        let row_rect = egui::Rect::from_min_size(
                            ui.cursor().min,
                            egui::vec2(avail_w, row_h),
                        );
                        editor_ui.triggers.row_rects.insert(idx, row_rect);
                        let interact_rect =
                            trigger_row_interact_rect(row_rect, show_actions);
                        // Registered before the row's widgets so the buttons win clicks over the row.
                        let row_resp = ui.interact(
                            interact_rect,
                            ui.scope_id().with(("trigger_row", idx)),
                            egui::Sense::click(),
                        );
                        editor_ui.triggers.row_ids.insert(idx, row_resp.id);
                        let row_label = if desc.trim().chars().count() >= 3 {
                            desc.clone()
                        } else {
                            craft_i18n::fmt(
                                crate::tl!("Trigger {n}"),
                                &[("n", &(idx + 1).to_string())],
                            )
                        };
                        let sel_count = editor_ui.triggers.selected_rows.len();
                        let a11y_label = if is_selected && sel_count > 1 {
                            format!(
                                "{row_label}, {}",
                                craft_i18n::fmt(
                                    tl!("{n} triggers selected"),
                                    &[("n", &sel_count.to_string())],
                                )
                            )
                        } else {
                            row_label.clone()
                        };
                        row_resp.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::Button,
                                true,
                                is_selected,
                                a11y_label.clone(),
                            )
                        });
                        let row_resp = crate::widgets::with_pointer(row_resp, true);
                        if editor_ui.triggers.focus_cursor_row
                            && editor_ui.triggers.selection_cursor == Some(idx)
                        {
                            editor_ui.triggers.focus_cursor_row = false;
                            row_resp.request_focus();
                            editor_ui.triggers.focused_row_id = Some(row_resp.id);
                        } else if row_resp.has_focus() {
                            editor_ui.triggers.list_focused = true;
                            if editor_ui.triggers.focused_row_id != Some(row_resp.id) {
                                editor_ui.triggers.focused_row_id = Some(row_resp.id);
                                editor_ui.triggers.selection_cursor = Some(idx);
                            }
                            ui.memory_mut(|m| {
                                m.set_focus_lock_filter(
                                    row_resp.id,
                                    egui::EventFilter {
                                        vertical_arrows: true,
                                        ..Default::default()
                                    },
                                );
                            });
                        }
                        if row_resp.clicked() && !drag_moved_now {
                            if let Some(old_id) = editor_ui.triggers.focused_row_id
                                && old_id != row_resp.id
                            {
                                ui.memory_mut(|m| m.surrender_focus(old_id));
                                editor_ui.triggers.focused_row_id = None;
                            }
                            editor_ui.triggers.list_focused = true;
                            let modifiers = ui.input(|i| i.modifiers);
                            if modifiers.shift {
                                let anchor = editor_ui.triggers.selection_anchor.unwrap_or(idx);
                                if let (Some(a_pos), Some(b_pos)) = (
                                    display_order.iter().position(|&i| i == anchor),
                                    display_order.iter().position(|&i| i == idx),
                                ) {
                                    let lo = a_pos.min(b_pos);
                                    let hi = a_pos.max(b_pos);
                                    editor_ui.triggers.selected_rows =
                                        display_order[lo..=hi].iter().copied().collect();
                                    editor_ui.triggers.selection_anchor = Some(anchor);
                                } else {
                                    editor_ui.triggers.selected_rows.clear();
                                    editor_ui.triggers.selected_rows.insert(idx);
                                    editor_ui.triggers.selection_anchor = Some(idx);
                                }
                                editor_ui.triggers.selection_cursor = Some(idx);
                            } else if modifiers.command {
                                if editor_ui.triggers.selected_rows.contains(&idx) {
                                    editor_ui.triggers.selected_rows.remove(&idx);
                                } else {
                                    editor_ui.triggers.selected_rows.insert(idx);
                                    editor_ui.triggers.selection_anchor = Some(idx);
                                }
                                editor_ui.triggers.selection_cursor = Some(idx);
                            } else {
                                editor_ui.triggers.selected_rows.clear();
                                editor_ui.triggers.selected_rows.insert(idx);
                                editor_ui.triggers.selection_anchor = Some(idx);
                                editor_ui.triggers.selection_cursor = Some(idx);
                            }
                            if editor_ui.triggers.selected_rows.contains(&idx) {
                                new_active_row = Some(idx);
                            } else if editor_ui.triggers.selected_rows.is_empty()
                                || active_row == Some(idx)
                            {
                                clear_active_row = true;
                            }
                        }
                        if row_resp.double_clicked() {
                            new_active_row = Some(idx);
                            editor_ui.trigger_form = Some(TriggerFormState::from_existing(
                                idx,
                                trig,
                                slide,
                                selected_layer.as_deref(),
                                &session.course,
                            ));
                        }
                        let form_open = editor_ui.trigger_form.is_some();
                        maybe_start_trigger_row_drag(
                            ui,
                            &mut editor_ui.triggers,
                            form_open,
                            &owner_key,
                            idx,
                            interact_rect,
                        );
                        let is_being_dragged = editor_ui
                            .triggers
                            .active_row_drag
                            .as_ref()
                            .is_some_and(|d| d.moved && d.dragged.contains(&idx));
                        let pressed = row_resp.is_pointer_button_down_on();
                        let row_fill = trigger_row_fill(
                            ui,
                            &p,
                            is_being_dragged,
                            pressed,
                            is_selected,
                            hovered,
                        );
                        if let Some(fill) = row_fill {
                            ui.painter().rect_filled(
                                row_rect,
                                egui::CornerRadius::same(coursecraft_render::RADIUS_SM as u8),
                                fill,
                            );
                        }

                        let highlight = highlight_of(trig);
                        if let Some(kind) = highlight {
                            editor_ui.triggers.row_highlights.insert(idx, kind);
                            match kind {
                                RowHighlight::Own => {
                                    if !pressed && !is_selected && !hovered {
                                        ui.painter().rect_filled(
                                            row_rect,
                                            egui::CornerRadius::same(
                                                coursecraft_render::RADIUS_SM as u8,
                                            ),
                                            p.accent_subtle,
                                        );
                                    }
                                    let bar_x = if crate::i18n::is_rtl() {
                                        row_rect.max.x - 3.0
                                    } else {
                                        row_rect.min.x
                                    };
                                    ui.painter().rect_filled(
                                        egui::Rect::from_min_size(
                                            egui::pos2(bar_x, row_rect.min.y),
                                            egui::vec2(3.0, row_rect.height()),
                                        ),
                                        0.0,
                                        p.accent,
                                    );
                                }
                                RowHighlight::Related => {
                                    if !pressed && !is_selected && !hovered {
                                        ui.painter().rect_filled(
                                            row_rect,
                                            egui::CornerRadius::same(
                                                coursecraft_render::RADIUS_SM as u8,
                                            ),
                                            p.accent.gamma_multiply(0.08),
                                        );
                                    }
                                }
                            }
                        }
                        if scroll_idx == Some(idx) {
                            ui.scroll_to_rect(row_rect, Some(egui::Align::Center));
                        }

                        let mut warn_hovered = false;
                        let mut occupied_rects: Vec<egui::Rect> = Vec::new();
                        let mut desc_zone_bounds = row_rect;
                        ui.scope_builder(egui::UiBuilder::new().max_rect(row_rect), |ui| {
                            ui.with_layout(crate::i18n::row_layout(), |ui| {
                                ui.add_space(coursecraft_render::SPACE_SM);
                                // Fixed-width index column keeps the descriptions aligned.
                                ui.allocate_ui_with_layout(
                                    egui::vec2(coursecraft_render::SPACE_20, row_h),
                                    crate::i18n::row_layout(),
                                    |ui| {
                                        ui.set_min_width(coursecraft_render::SPACE_20);
                                        ui.add(
                                            egui::Label::new(format!("{}.", idx + 1))
                                                .selectable(false),
                                        )
                                    },
                                );
                                if let Some(issues) =
                                    trigger_issues.get(idx).filter(|v| !v.is_empty())
                                {
                                    let is_error = issues.iter().any(|i| i.severity == "error");
                                    let icon_color = if is_error { p.danger } else { p.warning };
                                    let tooltip = issues
                                        .iter()
                                        .map(|i| i.message.as_str())
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    let warn_resp = ui
                                        .label(
                                            coursecraft_render::icon(
                                                coursecraft_render::Icon::Warning,
                                                coursecraft_render::ICON_SM,
                                            )
                                            .color(icon_color),
                                        )
                                        .on_hover_text(tooltip);
                                    warn_hovered = warn_resp.contains_pointer();
                                }
                                let text_max_w =
                                    (ui.available_width() - TRIGGER_MORE_RESERVE).max(60.0);
                                let mut open_editor_for_row = false;
                                let desc_max_w = if trig.disabled {
                                    (text_max_w - 32.0).max(50.0)
                                } else {
                                    text_max_w
                                };
                                let zone_resp = ui.allocate_ui_with_layout(
                                    egui::vec2(text_max_w, row_h),
                                    crate::i18n::row_layout(),
                                    |ui| {
                                        occupied_rects =
                                            crate::triggers_inline::render_trigger_description(
                                                ui,
                                                &mut editor_ui.triggers,
                                                &owner_key,
                                                session.revision,
                                                idx,
                                                trig,
                                                slide,
                                                &session.course,
                                                &desc,
                                                desc_max_w,
                                                form_open,
                                                drag_moved_now,
                                                &p,
                                                &mut open_editor_for_row,
                                            );
                                        if trig.disabled {
                                            let off_resp = ui.add(
                                                egui::Label::new(
                                                    coursecraft_render::small(tl!("Off"))
                                                        .color(p.text_tertiary),
                                                )
                                                .selectable(false),
                                            );
                                            if off_resp.rect.is_positive() {
                                                occupied_rects.push(off_resp.rect);
                                            }
                                        }
                                    },
                                );
                                desc_zone_bounds = trigger_desc_zone_bounds(
                                    zone_resp.response.rect,
                                    row_rect,
                                    crate::i18n::is_rtl(),
                                );
                                if open_editor_for_row {
                                    new_active_row = Some(idx);
                                    editor_ui.trigger_form = Some(TriggerFormState::from_existing(
                                        idx,
                                        trig,
                                        slide,
                                        selected_layer.as_deref(),
                                        &session.course,
                                    ));
                                }
                            });
                        });
                        if show_actions {
                            render_trigger_row_actions(
                                ui,
                                row_rect,
                                desc_zone_bounds,
                                &occupied_rects,
                                editor_ui,
                                slide,
                                &session.course,
                                selected_layer.as_deref(),
                                triggers.len(),
                                idx,
                                trig,
                                is_selected,
                                prev_idx,
                                next_idx,
                                actions,
                                &mut new_active_row,
                                &mut pending_move_batch,
                                &mut copy_clicked,
                                &mut copy_selected_clicked,
                            );
                        }
                        crate::widgets::paint_focus_ring(
                            ui,
                            row_rect.shrink(1.0),
                            egui::CornerRadius::same(coursecraft_render::RADIUS_SM as u8),
                            &row_resp,
                        );
                        if !warn_hovered {
                            row_resp.on_hover_text(&desc);
                        }
                        ui.advance_cursor_after_rect(row_rect);
                        });
                    }
                }
            });
        editor_ui.triggers.focus_cursor_row = false;
        editor_ui.triggers.list_rect = Some(scroll_out.inner_rect);
        if show_footer_bar && !editor_ui.triggers.selected_rows.is_empty() {
            ui.horizontal(|ui| {
                let (copy_clicked, delete_clicked) = render_trigger_selection_controls(
                    ui,
                    editor_ui.triggers.selected_rows.len(),
                    editor_ui.trigger_form.is_some(),
                    p.text_secondary,
                );
                copy_selected_clicked |= copy_clicked;
                delete_selected_clicked |= delete_clicked;
            });
        }
        let form_open = editor_ui.trigger_form.is_some();
        if form_open {
            editor_ui.triggers.inline_picker = None;
        }
        if let Some(batch) = handle_trigger_row_drag(
            ui,
            &mut editor_ui.triggers,
            &owner_key,
            triggers.len(),
            form_open,
            scroll_out.inner_rect,
            tab_rect,
            p.accent,
        ) {
            pending_move_batch = Some(batch);
        }
        crate::triggers_inline::show_inline_picker(
            ui.ctx(),
            &mut editor_ui.triggers,
            &owner_key,
            session.revision,
            slide,
            &session.course,
            triggers,
            selected_layer.as_deref(),
            actions,
        );
        if ui.input(|i| i.pointer.primary_pressed())
            && ui
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|pos| !tab_rect.contains(pos))
        {
            editor_ui.triggers.list_focused = false;
        }

        if let Some(idx) = new_active_row {
            ui.data_mut(|d| d.insert_temp(active_id, (owner_key, idx)));
        } else if clear_active_row {
            ui.data_mut(|d| d.remove::<(String, usize)>(active_id));
        }
        });
    }
    if let Some(batch) = pending_move_batch {
        apply_trigger_move_batch(
            editor,
            ui,
            active_id,
            &slide_id,
            selected_layer.as_deref(),
            batch,
        );
    }
    if paste_clicked {
        paste_triggers(editor, &slide_id, selected_layer.as_deref());
    }
    if copy_clicked {
        editor.set_status(tl!("Copied"));
    }
    if copy_selected_clicked {
        copy_selected_triggers(editor);
    }
    if delete_selected_clicked {
        delete_selected_triggers(editor);
    }
    if open_variables {
        crate::panels::open_at(editor, crate::dock::Panel::Variables, None);
    }
}

/// Canonical validation path prefix for the triggers on `slide_id` (and optional `layer_id`),
/// matching `coursecraft_course::Course::validate` paths (e.g. `"/scenes/0/slides/2/triggers"`).
fn trigger_list_path_prefix(
    course: &coursecraft_course::Course,
    slide_id: &str,
    layer_id: Option<&str>,
) -> Option<String> {
    let slide_path = course
        .scenes
        .iter()
        .enumerate()
        .find_map(|(si, scene)| {
            scene
                .slides
                .iter()
                .position(|s| s.id == slide_id)
                .map(|li| format!("/scenes/{si}/slides/{li}"))
        })
        .or_else(|| {
            course.banks.iter().enumerate().find_map(|(bi, bank)| {
                bank.slides
                    .iter()
                    .position(|s| s.id == slide_id)
                    .map(|si| format!("/banks/{bi}/slides/{si}"))
            })
        })
        .or_else(|| {
            course
                .masters
                .iter()
                .position(|m| m.id == slide_id)
                .map(|mi| format!("/masters/{mi}"))
        })?;
    match layer_id {
        Some(lid) => {
            let slide = course.slide(slide_id)?;
            let lyi = slide.layers.iter().position(|l| l.id == lid)?;
            Some(format!("{slide_path}/layers/{lyi}/triggers"))
        }
        None => Some(format!("{slide_path}/triggers")),
    }
}

/// Parameters for `trigger.add` (with `insert_at`) or `trigger.update` (with `index`).
pub(crate) fn trigger_params(
    slide: &str,
    layer: Option<&str>,
    trigger: &Trigger,
    insert_at: Option<usize>,
    index: Option<usize>,
) -> Json {
    let mut params = serde_json::json!({ "slide": slide, "trigger": trigger });
    if let Some(layer) = layer {
        params["layer"] = serde_json::json!(layer);
    }
    if let Some(at) = insert_at {
        params["index"] = serde_json::json!(at);
    }
    if let Some(index) = index {
        params["index"] = serde_json::json!(index);
    }
    params
}

/// Paste the copied triggers at the end of the current owner's list, as one undo step.
/// A trigger that would make the course invalid there is skipped and counted.
pub(crate) fn paste_triggers(editor: &mut crate::Editor, slide_id: &str, layer: Option<&str>) {
    let copied = editor.ui.copied_triggers.clone();
    paste_triggers_from(editor, slide_id, layer, &copied);
}

fn event_fits_target(slide: &Slide, event: &Event) -> bool {
    match event {
        Event::DroppedOn { object, target } => {
            object != target
                && slide.object(object).is_some_and(|(o, _)| {
                    o.drag.is_some()
                        || slide.question.as_ref().is_some_and(|q| {
                            q.kind == coursecraft_course::QuestionKind::DragDrop
                                && q.drag_items.iter().any(|d| d.item == o.id)
                        })
                })
        }
        Event::MarkerOpened { object } | Event::MarkerClosed { object } => slide
            .object(object)
            .is_some_and(|(o, _)| matches!(o.kind, coursecraft_course::ObjectKind::Marker { .. })),
        Event::MediaEnds { object } => {
            object == BACKGROUND_AUDIO_ID
                || slide
                    .object(object)
                    .is_some_and(|(o, _)| is_media_object(o))
        }
        _ => true,
    }
}

fn paste_status_message(pasted: usize, obj_count: usize, skipped: usize) -> Option<String> {
    let pasted_s = pasted.to_string();
    let obj_s = obj_count.to_string();
    let skipped_s = skipped.to_string();
    if obj_count > 0 {
        let msg = match (pasted == 1, obj_count == 1, skipped > 0) {
            (true, true, false) => tl!("Pasted 1 trigger onto 1 object").to_owned(),
            (false, true, false) => craft_i18n::fmt(
                tl!("Pasted {pasted} triggers onto 1 object"),
                &[("pasted", &pasted_s)],
            ),
            (true, false, false) => craft_i18n::fmt(
                tl!("Pasted 1 trigger onto {objects} objects"),
                &[("objects", &obj_s)],
            ),
            (false, false, false) => craft_i18n::fmt(
                tl!("Pasted {pasted} triggers onto {objects} objects"),
                &[("pasted", &pasted_s), ("objects", &obj_s)],
            ),
            (true, true, true) => craft_i18n::fmt(
                tl!("Pasted 1 trigger onto 1 object; skipped {skipped} that do not fit here"),
                &[("skipped", &skipped_s)],
            ),
            (false, true, true) => craft_i18n::fmt(
                tl!(
                    "Pasted {pasted} triggers onto 1 object; skipped {skipped} that do not fit here"
                ),
                &[("pasted", &pasted_s), ("skipped", &skipped_s)],
            ),
            (true, false, true) => craft_i18n::fmt(
                tl!(
                    "Pasted 1 trigger onto {objects} objects; skipped {skipped} that do not fit here"
                ),
                &[("objects", &obj_s), ("skipped", &skipped_s)],
            ),
            (false, false, true) => craft_i18n::fmt(
                tl!(
                    "Pasted {pasted} triggers onto {objects} objects; skipped {skipped} that do not fit here"
                ),
                &[
                    ("pasted", &pasted_s),
                    ("objects", &obj_s),
                    ("skipped", &skipped_s),
                ],
            ),
        };
        return Some(msg);
    }
    if skipped > 0 {
        let msg = if pasted == 1 {
            craft_i18n::fmt(
                tl!("Pasted {pasted} trigger; skipped {skipped} that do not fit here"),
                &[("pasted", &pasted_s), ("skipped", &skipped_s)],
            )
        } else {
            craft_i18n::fmt(
                tl!("Pasted {pasted} triggers; skipped {skipped} that do not fit here"),
                &[("pasted", &pasted_s), ("skipped", &skipped_s)],
            )
        };
        return Some(msg);
    }
    None
}

/// Paste `copied` triggers at the end of the current owner's list, as one undo step.
/// When canvas objects are selected, triggers with a subject object are rebound
/// once per selected object; triggers that would make the course invalid are skipped.
pub(crate) fn paste_triggers_from(
    editor: &mut crate::Editor,
    slide_id: &str,
    layer: Option<&str>,
    copied: &[Trigger],
) {
    let is_master = editor.session.course.master(slide_id).is_some();
    let Some(slide) = editor
        .session
        .course
        .slide(slide_id)
        .or_else(|| editor.session.course.master(slide_id))
    else {
        return;
    };

    let mut targets: Vec<String> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for id in editor.selection.ids() {
        if (slide.object(&id).is_some() || slide.interactive_group(&id).is_some())
            && seen.insert(id.clone())
        {
            targets.push(id);
        }
    }

    let was_playable = editor.session.course.is_playable();
    let mut steps: Vec<(String, Json)> = Vec::new();
    let mut skipped = 0usize;
    let mut rebound_targets: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();

    for trigger in copied {
        if !targets.is_empty()
            && let Some(subject) = trigger.when.subject_object()
        {
            for target_id in &targets {
                let candidate = trigger.rebind_object(subject, target_id);
                let fits = event_fits_target(slide, &candidate.when);
                let valid = fits
                    && (!was_playable
                        || editor
                            .session
                            .course
                            .validate_trigger_errors(slide, layer, &candidate, is_master)
                            .is_none());
                if valid {
                    steps.push((
                        "trigger.add".to_owned(),
                        trigger_params(slide_id, layer, &candidate, None, None),
                    ));
                    rebound_targets.insert(target_id.as_str());
                } else {
                    skipped += 1;
                }
            }
        } else {
            let valid = !was_playable
                || editor
                    .session
                    .course
                    .validate_trigger_errors(slide, layer, trigger, is_master)
                    .is_none();
            if valid {
                steps.push((
                    "trigger.add".to_owned(),
                    trigger_params(slide_id, layer, trigger, None, None),
                ));
            } else {
                skipped += 1;
            }
        }
    }

    let pasted = steps.len();
    if !steps.is_empty() && editor.run_batch(&steps).is_none() {
        return;
    }
    if let Some(msg) = paste_status_message(pasted, rebound_targets.len(), skipped) {
        editor.set_status(msg);
    }
}

/// Copy all selected triggers in ascending index order into `copied_triggers`.
pub(crate) fn copy_selected_triggers(editor: &mut crate::Editor) {
    let copied: Vec<Trigger> = {
        let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
            return;
        };
        let triggers: &[Trigger] = match &editor.selection.layer {
            Some(lid) => slide.layer(lid).map_or(&[], |l| l.triggers.as_slice()),
            None => slide.triggers.as_slice(),
        };
        editor
            .ui
            .triggers
            .selected_rows
            .iter()
            .copied()
            .filter_map(|idx| triggers.get(idx).cloned())
            .collect()
    };
    if copied.is_empty() {
        return;
    }
    let n = copied.len();
    editor.ui.copied_triggers = copied;
    if n == 1 {
        editor.set_status(tl!("Copied"));
    } else {
        editor.set_status(craft_i18n::fmt(
            tl!("Copied {n} triggers"),
            &[("n", &n.to_string())],
        ));
    }
}

/// Delete all selected triggers in a single undo step.
pub(crate) fn delete_selected_triggers(editor: &mut crate::Editor) -> bool {
    if editor.ui.trigger_form.is_some() || editor.ui.triggers.selected_rows.is_empty() {
        return false;
    }
    let slide_id = editor.selection.slide.clone();
    let selected_layer = editor.selection.layer.clone();
    let count = editor
        .session
        .course
        .slide(&slide_id)
        .map(|s| match &selected_layer {
            Some(lid) => s.layer(lid).map_or(0, |l| l.triggers.len()),
            None => s.triggers.len(),
        })
        .unwrap_or(0);
    let mut indices: Vec<usize> = editor
        .ui
        .triggers
        .selected_rows
        .iter()
        .copied()
        .filter(|&idx| idx < count)
        .collect();
    if indices.is_empty() {
        editor.ui.triggers.selected_rows.clear();
        return false;
    }
    indices.sort_unstable_by(|a, b| b.cmp(a));
    let smallest_deleted = indices.last().copied().unwrap_or(0);
    let steps: Vec<(String, Json)> = indices
        .iter()
        .map(|&idx| {
            let params = match &selected_layer {
                Some(lid) => serde_json::json!({
                    "slide": slide_id,
                    "layer": lid,
                    "index": idx,
                }),
                None => serde_json::json!({
                    "slide": slide_id,
                    "index": idx,
                }),
            };
            ("trigger.delete".to_owned(), params)
        })
        .collect();
    if editor.run_batch(&steps).is_none() {
        return false;
    }
    let new_count = count.saturating_sub(indices.len());
    editor.ui.triggers.selected_rows.clear();
    if new_count > 0 {
        let next_idx = smallest_deleted.min(new_count - 1);
        editor.ui.triggers.selected_rows.insert(next_idx);
        editor.ui.triggers.selection_anchor = Some(next_idx);
        editor.ui.triggers.selection_cursor = Some(next_idx);
    } else {
        editor.ui.triggers.selection_anchor = None;
        editor.ui.triggers.selection_cursor = None;
        editor.ui.triggers.focus_cursor_row = false;
        editor.ui.triggers.focused_row_id = None;
    }
    editor.ui.triggers.list_focused = true;
    true
}

/// Handle keyboard navigation, copy, and delete while the Triggers list owns focus.
pub(crate) fn handle_focused_keys(editor: &mut crate::Editor, ui: &mut Ui) {
    if !editor.triggers_visible() {
        editor.ui.triggers.inline_picker = None;
        return;
    }
    if editor.edit_keys_blocked() || editor.is_cropping() || editor.preview.is_some() {
        editor.ui.triggers.inline_picker = None;
        return;
    }
    let focused_is_row = editor.ui.triggers.focused_row_id.is_some()
        && ui.memory(|m| m.focused()) == editor.ui.triggers.focused_row_id;
    let text_input_active = ui.ctx().egui_wants_keyboard_input() && !focused_is_row;

    let owner_key = format!(
        "{}/{}",
        editor.selection.slide,
        editor.selection.layer.as_deref().unwrap_or("")
    );
    if let Some(picker) = &editor.ui.triggers.inline_picker {
        if picker.owner_key != owner_key || picker.opened_revision != editor.session.revision {
            editor.ui.triggers.inline_picker = None;
        } else {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                editor.ui.triggers.inline_picker = None;
                return;
            }
            if !text_input_active {
                ui.input_mut(|i| {
                    let _ = i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                        || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace);
                    let _ = i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowUp)
                        || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
                        || i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowDown)
                        || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown);
                });
            }
            return;
        }
    }

    if !editor.ui.triggers.list_focused || text_input_active || editor.ui.inline_edit.is_some() {
        return;
    }
    let count = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .map(|s| match &editor.selection.layer {
            Some(lid) => s.layer(lid).map_or(0, |l| l.triggers.len()),
            None => s.triggers.len(),
        })
        .unwrap_or(0);
    editor.ui.triggers.sync_selection(&owner_key, count);
    if !editor.ui.triggers.list_focused {
        return;
    }

    let del_pressed = ui.input_mut(|i| {
        i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
            || i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
    });
    if del_pressed {
        if !editor.ui.triggers.selected_rows.is_empty()
            && delete_selected_triggers(editor)
            && focused_is_row
            && editor.ui.triggers.selection_cursor.is_some()
        {
            editor.ui.triggers.focus_cursor_row = true;
        }
        return;
    }

    if !editor.ui.triggers.selected_rows.is_empty() {
        let mut copied_event = false;
        ui.input_mut(|i| {
            i.events.retain(|event| {
                if matches!(event, egui::Event::Copy) {
                    copied_event = true;
                    false
                } else {
                    true
                }
            });
        });
        if copied_event {
            copy_selected_triggers(editor);
            return;
        }
    }

    if editor.ui.triggers.last_display_order.is_empty() {
        return;
    }
    let (dir, shift) = ui.input_mut(|i| {
        if i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowUp) {
            (-1isize, true)
        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
            (-1isize, false)
        } else if i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowDown) {
            (1isize, true)
        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
            (1isize, false)
        } else {
            (0isize, false)
        }
    });
    if dir == 0 {
        return;
    }
    if focused_is_row {
        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
    }
    let order = &editor.ui.triggers.last_display_order;
    let cur_pos = editor
        .ui
        .triggers
        .selection_cursor
        .and_then(|c| order.iter().position(|&idx| idx == c));
    let next_pos = match cur_pos {
        Some(p) => {
            if dir < 0 {
                p.saturating_sub(1)
            } else {
                (p + 1).min(order.len() - 1)
            }
        }
        None => {
            if dir < 0 {
                order.len() - 1
            } else {
                0
            }
        }
    };
    let next_idx = order[next_pos];
    if shift {
        let anchor = editor
            .ui
            .triggers
            .selection_anchor
            .unwrap_or_else(|| cur_pos.map_or(next_idx, |p| order[p]));
        let anchor_pos = order
            .iter()
            .position(|&idx| idx == anchor)
            .unwrap_or(next_pos);
        let lo = anchor_pos.min(next_pos);
        let hi = anchor_pos.max(next_pos);
        editor.ui.triggers.selected_rows = order[lo..=hi].iter().copied().collect();
        editor.ui.triggers.selection_anchor = Some(anchor);
        editor.ui.triggers.selection_cursor = Some(next_idx);
    } else {
        editor.ui.triggers.selected_rows.clear();
        editor.ui.triggers.selected_rows.insert(next_idx);
        editor.ui.triggers.selection_anchor = Some(next_idx);
        editor.ui.triggers.selection_cursor = Some(next_idx);
    }
    if focused_is_row {
        editor.ui.triggers.focus_cursor_row = true;
    }
}

/// Event object id for grouping and prioritizing triggers in the list, if any.
fn event_object_id(event: &Event) -> Option<&str> {
    event.subject_object()
}

/// Report that the trigger in the editor changed or was removed while it was
/// open, and return the message.
fn report_trigger_gone(editor: &mut crate::Editor) -> String {
    let e = tl!(
        "The trigger changed or was removed while the editor was open, so it was not saved. Open it again to edit it."
    )
    .to_string();
    editor.ui.last_error = Some((e.clone(), editor.ui.current_time));
    editor.ui.error_history.push(e.clone());
    e
}

/// Height of one row in the Triggers tab list.
const TRIGGER_ROW_HEIGHT: f32 = coursecraft_render::CONTROL_COMPACT + coursecraft_render::SPACE_SM;

fn trigger_desc_zone_bounds(zone_rect: egui::Rect, row_rect: egui::Rect, rtl: bool) -> egui::Rect {
    let min_x = if rtl {
        zone_rect.min.x.min(row_rect.min.x + TRIGGER_MORE_RESERVE)
    } else {
        zone_rect.min.x
    };
    let max_x = if rtl {
        zone_rect.max.x
    } else {
        zone_rect.max.x.max(row_rect.max.x - TRIGGER_MORE_RESERVE)
    };
    egui::Rect::from_min_max(
        egui::pos2(min_x, row_rect.min.y),
        egui::pos2(max_x, row_rect.max.y),
    )
}

/// Trailing width always reserved for the "More trigger actions" button so
/// trigger sentences never move, rewrap, or get covered on hover or selection.
const TRIGGER_MORE_RESERVE: f32 =
    coursecraft_render::CONTROL_COMPACT + coursecraft_render::SPACE_XS;

fn trigger_row_interact_rect(row_rect: egui::Rect, show_actions: bool) -> egui::Rect {
    if !show_actions {
        return row_rect;
    }
    if crate::i18n::is_rtl() {
        egui::Rect::from_min_max(
            egui::pos2(
                (row_rect.min.x + TRIGGER_MORE_RESERVE).min(row_rect.max.x),
                row_rect.min.y,
            ),
            row_rect.max,
        )
    } else {
        egui::Rect::from_min_max(
            row_rect.min,
            egui::pos2(
                (row_rect.max.x - TRIGGER_MORE_RESERVE).max(row_rect.min.x),
                row_rect.max.y,
            ),
        )
    }
}

/// Compute the rectangle for the always-available More button and, when all 4
/// quick action buttons fit into empty space without touching any text row of
/// the sentence, the rectangle for those extra buttons beside it.
fn trigger_action_rects(
    row_rect: egui::Rect,
    desc_zone: egui::Rect,
    occupied_rects: &[egui::Rect],
    rtl: bool,
) -> (egui::Rect, Option<egui::Rect>) {
    let btn_sz = coursecraft_render::CONTROL_COMPACT;
    let btn_gap = coursecraft_render::SPACE_XS;
    let extra_w = 4.0 * btn_sz + 3.0 * btn_gap;
    let max_y = (row_rect.max.y - btn_sz).max(row_rect.min.y);
    let center_y = (row_rect.center().y - btn_sz * 0.5).clamp(row_rect.min.y, max_y);
    let last_y = occupied_rects
        .iter()
        .map(|r| r.center().y)
        .fold(None::<f32>, |acc, y| Some(acc.map_or(y, |p| p.max(y))))
        .map_or(center_y, |cy| {
            (cy - btn_sz * 0.5).clamp(row_rect.min.y, max_y)
        });

    let make_rects = |btn_y: f32| {
        if rtl {
            let more_r = egui::Rect::from_min_size(
                egui::pos2(row_rect.min.x + 1.0, btn_y),
                egui::vec2(btn_sz, btn_sz),
            );
            let extra_r = egui::Rect::from_min_size(
                egui::pos2(more_r.max.x + btn_gap, btn_y),
                egui::vec2(extra_w, btn_sz),
            );
            (more_r, extra_r)
        } else {
            let more_r = egui::Rect::from_min_size(
                egui::pos2(row_rect.max.x - 1.0 - btn_sz, btn_y),
                egui::vec2(btn_sz, btn_sz),
            );
            let extra_r = egui::Rect::from_min_size(
                egui::pos2(more_r.min.x - btn_gap - extra_w, btn_y),
                egui::vec2(extra_w, btn_sz),
            );
            (more_r, extra_r)
        }
    };

    let (more_at_last, extra_at_last) = make_rects(last_y);
    let fits_zone = extra_at_last.min.x >= desc_zone.min.x - 0.5
        && extra_at_last.max.x <= desc_zone.max.x + 0.5;
    let clear_of_text = occupied_rects
        .iter()
        .all(|occ| !extra_at_last.intersects(occ.expand2(egui::vec2(4.0, 1.0))));
    if fits_zone && clear_of_text {
        (more_at_last, Some(extra_at_last))
    } else {
        let (more_at_center, _) = make_rects(center_y);
        (more_at_center, None)
    }
}

fn measure_trigger_row_height(
    ui: &Ui,
    desc: &str,
    avail_w: f32,
    prefix_w: f32,
    disabled: bool,
) -> f32 {
    let text_w = (avail_w - prefix_w - TRIGGER_MORE_RESERVE).max(60.0);
    let desc_w = if disabled {
        (text_w - 32.0).max(50.0)
    } else {
        text_w
    };
    let h = crate::triggers_inline::measure_trigger_description_height(ui, desc, desc_w);
    (h + coursecraft_render::SPACE_SM).max(TRIGGER_ROW_HEIGHT)
}

/// Render the Trigger Editor window dialog.
pub fn show_trigger_editor_window(editor: &mut crate::Editor, ctx: &egui::Context) {
    let Some(mut form) = editor.ui.trigger_form.take() else {
        return;
    };

    if editor.selection.slide != form.owner_slide || editor.selection.layer != form.owner_layer {
        return;
    }

    let title = if form.editing_index.is_some() {
        tl!("Edit trigger")
    } else {
        tl!("New trigger")
    };

    // The trigger being edited was undone, removed or changed elsewhere: close,
    // and say why, since the unsaved edits are dropped.
    if let Some(idx) = form.editing_index
        && form.resolve_index(&editor.session.course, idx).is_none()
    {
        report_trigger_gone(editor);
        return;
    }

    let course = &editor.session.course;
    let Some(slide) = course.slide(&form.owner_slide) else {
        return;
    };
    if let Some(lid) = &form.owner_layer
        && slide.layer(lid).is_none()
    {
        return;
    }

    let owner_is_master = course.master(&form.owner_slide).is_some();
    if owner_is_master && !ActionTag::options(true).contains(&form.action_tag) {
        form.action_tag = ActionTag::JumpToSlide;
    }

    let mut open = true;
    let mut close_dialog = false;
    let mut commit_requested = false;
    let popup_was_open = egui::Popup::is_any_open(ctx);

    Dialog::new(
        title,
        egui::Id::unique(("coursecraft_dialog", "trigger_editor")),
    )
    .open(&mut open)
    .default_size([550.0, 600.0])
    .resizable(true)
    .pinned_top()
    .show_with_footer(ctx, |dialog| {
        let p = coursecraft_render::palette(ctx);
        if let Some(ref err) = form.error_message {
            let ui = dialog.ui();
            ui.colored_label(p.danger, err);
            ui.separator();
        }

        dialog.body(|ui| {
            render_live_summary_banner(ui, &form, slide, course);

            // ---------------- 1. Action ----------------
            ui.heading(tl!("1. Action"));
            trigger_row(ui, "Action", |ui| {
                tall_combo(ui, "trigger_action_combo")
                    .selected_text(tl!(form.action_tag.name()))
                    .show_ui(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for tag in ActionTag::options(owner_is_master) {
                            ui.selectable_value(&mut form.action_tag, tag, tl!(tag.name()));
                        }
                    });
            });

            render_action_fields(&mut form, ui, slide, course);

            ui.add_space(8.0);
            ui.separator();

            // ---------------- 2. When ----------------
            ui.heading(tl!("2. When"));
            trigger_row(ui, "When", |ui| {
                tall_combo(ui, "trigger_event_combo")
                    .selected_text(tl!(form.event_tag.name()))
                    .show_ui(ui, |ui| {
                        for tag in EventKindTag::ALL {
                            ui.selectable_value(&mut form.event_tag, tag, tl!(tag.name()));
                        }
                    });
            });

            render_event_fields(&mut form, ui, slide, course);

            ui.add_space(8.0);
            ui.separator();

            // ---------------- 3. Conditions ----------------
            ui.heading(tl!("3. Conditions (optional)"));
            crate::widgets::checkbox(ui, &mut form.condition_enabled, tl!("Enable condition"));
            if form.condition_enabled {
                ui.indent("condition_tree_indent", |ui| {
                    render_condition_editor(&mut form.condition_root, ui, slide, course, 1);
                });
            }
        });

        dialog.footer(|ui| {
            ui.add_space(coursecraft_render::SPACE_SM);
            ui.horizontal(|ui| {
                if crate::primary_button(ui, tl!("OK")).clicked() {
                    commit_requested = true;
                }
                if ui.button(tl!("Cancel")).clicked() {
                    close_dialog = true;
                }
            });
        });
    });

    if !open {
        close_dialog = true;
    }

    if !close_dialog && !commit_requested {
        if ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)
                || i.consume_key(egui::Modifiers::CTRL, egui::Key::Enter)
        }) {
            commit_requested = true;
        } else if !popup_was_open
            && !egui::Popup::is_any_open(ctx)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            close_dialog = true;
        }
    }

    if commit_requested {
        let ok = form.commit_ok(editor);
        if ok {
            editor.ui.trigger_form = None;
        } else {
            editor.ui.trigger_form = Some(form);
        }
    } else if close_dialog {
        editor.ui.trigger_form = None;
    } else {
        editor.ui.trigger_form = Some(form);
    }
}

fn live_summary_text(form: &TriggerFormState, slide: &Slide, course: &Course) -> String {
    match form.build_trigger(course) {
        Ok(trig) => describe_with_course(&trig, slide, course),
        Err(err) => craft_i18n::fmt(
            tl!("{action} when {when} ({missing})"),
            &[
                ("action", tl!(form.action_tag.name()).as_ref()),
                ("when", tl!(form.event_tag.name()).as_ref()),
                ("missing", tl!(err.as_str()).as_ref()),
            ],
        ),
    }
}

fn render_live_summary_banner(
    ui: &mut Ui,
    form: &TriggerFormState,
    slide: &Slide,
    course: &Course,
) {
    let p = coursecraft_render::palette(ui.ctx());
    egui::Frame::new()
        .fill(p.panel)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(egui::CornerRadius::same(
            coursecraft_render::RADIUS_MD as u8,
        ))
        .inner_margin(egui::Margin::same(coursecraft_render::SPACE_SM as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(coursecraft_render::caption(tl!("Trigger summary")).color(p.text_secondary));
            let summary = live_summary_text(form, slide, course);
            ui.add(egui::Label::new(RichText::new(summary).strong()).wrap());
        });
    ui.add_space(coursecraft_render::SPACE_SM);
}

/// Every label of a trigger dialog's rows. The label column is as wide as the widest, so all
/// the fields of the dialog start at the same x.
const TRIGGER_ROW_LABELS: &[&str] = &[
    "Action",
    "When",
    "Timer",
    "Target",
    "Slide",
    "Scene",
    "Layer",
    "Object",
    "State",
    "Variable",
    "Operator",
    "Source",
    "Between",
    "From variable",
    "Value",
    "Media object",
    "Status",
    "URL",
    "Path",
    "Effect",
    "Duration",
    "Easing",
    "Repeat",
    "Timeline",
    "Time (ms)",
    "At",
    "To state",
    "Video",
    "Cue",
    "Key",
    "Object (optional)",
    "Draggable object",
    "Object A",
    "Object B",
    "Choice",
    "Marker",
    "Animation",
];

/// One label-plus-field row of the trigger dialog.
fn trigger_row<R>(ui: &mut Ui, label: &str, add_field: impl FnOnce(&mut Ui) -> R) -> R {
    let translate = |l: &str| -> String {
        match l {
            "State" => crate::tc!("object state", "State").to_owned(),
            "Cue" => crate::tc!("timeline", "Cue").to_owned(),
            other => tl!(other).to_owned(),
        }
    };
    let owned: Vec<String> = TRIGGER_ROW_LABELS.iter().map(|l| translate(l)).collect();
    let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
    let row_label = translate(label);
    crate::dialog::Form::new(ui, &refs).row(ui, &row_label, |ui, _| add_field(ui))
}

/// Pick one of the slide's timers (base layer and layers).
fn timer_picker(value: &mut String, ui: &mut Ui, slide: &Slide, salt: &str) {
    trigger_row(ui, "Timer", |ui| {
        tall_combo(ui, salt)
            .selected_text(object_label(slide, value))
            .show_ui(ui, |ui| {
                for obj in &slide.objects {
                    if matches!(obj.kind, coursecraft_course::ObjectKind::Timer { .. }) {
                        let label = object_name(slide, &obj.id);
                        ui.selectable_value(value, obj.id.clone(), label);
                    }
                }
                for l in &slide.layers {
                    for obj in &l.objects {
                        if matches!(obj.kind, coursecraft_course::ObjectKind::Timer { .. }) {
                            let label = object_label(slide, &obj.id);
                            ui.selectable_value(value, obj.id.clone(), label);
                        }
                    }
                }
            });
    });
}

pub(crate) fn render_action_fields(
    form: &mut TriggerFormState,
    ui: &mut Ui,
    slide: &Slide,
    course: &Course,
) {
    match form.action_tag {
        ActionTag::JumpToSlide => {
            trigger_row(ui, "Target", |ui| {
                ui.selectable_value(&mut form.jump_target_tag, JumpTargetTag::Next, tl!("Next"));
                ui.selectable_value(
                    &mut form.jump_target_tag,
                    JumpTargetTag::Previous,
                    tl!("Previous"),
                );
                ui.selectable_value(
                    &mut form.jump_target_tag,
                    JumpTargetTag::LastVisited,
                    tl!("Last visited"),
                );
                ui.selectable_value(
                    &mut form.jump_target_tag,
                    JumpTargetTag::SlideId,
                    tl!("Specific slide"),
                );
                ui.selectable_value(
                    &mut form.jump_target_tag,
                    JumpTargetTag::Scene,
                    tl!("Scene"),
                );
            });
            if form.jump_target_tag == JumpTargetTag::SlideId {
                trigger_row(ui, "Slide", |ui| {
                    tall_combo(ui, "action_jump_slide_combo")
                        .selected_text(slide_label(course, &form.jump_slide_id))
                        .show_ui(ui, |ui| {
                            for sc in &course.scenes {
                                for sl in &sc.slides {
                                    let label = slide_label(course, &sl.id);
                                    ui.selectable_value(
                                        &mut form.jump_slide_id,
                                        sl.id.clone(),
                                        label,
                                    );
                                }
                            }
                        });
                });
            }
            if form.jump_target_tag == JumpTargetTag::Scene {
                if form.jump_scene_id.is_empty()
                    && let Some(first) = course.scenes.first()
                {
                    form.jump_scene_id = first.id.clone();
                }
                let scene_label = course
                    .scenes
                    .iter()
                    .find(|s| s.id == form.jump_scene_id)
                    .map(|s| {
                        if s.title.is_empty() {
                            s.id.clone()
                        } else {
                            s.title.clone()
                        }
                    })
                    .unwrap_or_else(|| form.jump_scene_id.clone());
                trigger_row(ui, "Scene", |ui| {
                    tall_combo(ui, "action_jump_scene_combo")
                        .selected_text(scene_label)
                        .show_ui(ui, |ui| {
                            for sc in &course.scenes {
                                let label = if sc.title.is_empty() {
                                    sc.id.as_str()
                                } else {
                                    sc.title.as_str()
                                };
                                ui.selectable_value(&mut form.jump_scene_id, sc.id.clone(), label);
                            }
                        });
                });
            }
        }
        ActionTag::ShowLayer => {
            trigger_row(ui, "Layer", |ui| {
                tall_combo(ui, "action_show_layer_combo")
                    .selected_text(layer_name(slide, &form.show_layer_id))
                    .show_ui(ui, |ui| {
                        for l in &slide.layers {
                            let label = layer_name(slide, &l.id);
                            ui.selectable_value(&mut form.show_layer_id, l.id.clone(), label);
                        }
                    });
            });
        }
        ActionTag::HideLayer => {
            trigger_row(ui, "Layer", |ui| {
                let is_self = form.hide_layer_id.is_none();
                let display = match form.hide_layer_id.as_deref() {
                    Some(id) => layer_name(slide, id),
                    None => tl!("This layer (owner)").to_string(),
                };
                tall_combo(ui, "action_hide_layer_combo")
                    .selected_text(display)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(is_self, tl!("This layer (owner)"))
                            .clicked()
                        {
                            form.hide_layer_id = None;
                        }
                        for l in &slide.layers {
                            let label = layer_name(slide, &l.id);
                            let sel = form.hide_layer_id.as_deref() == Some(&l.id);
                            if ui.selectable_label(sel, label).clicked() {
                                form.hide_layer_id = Some(l.id.clone());
                            }
                        }
                    });
            });
        }
        ActionTag::ChangeState => {
            trigger_row(ui, "Object", |ui| {
                tall_combo(ui, "action_change_state_obj_combo")
                    .selected_text(object_label(slide, &form.change_state_object))
                    .show_ui(ui, |ui| {
                        for obj in &slide.objects {
                            let label = object_name(slide, &obj.id);
                            ui.selectable_value(
                                &mut form.change_state_object,
                                obj.id.clone(),
                                label,
                            );
                        }
                        for l in &slide.layers {
                            for obj in &l.objects {
                                let label = object_label(slide, &obj.id);
                                ui.selectable_value(
                                    &mut form.change_state_object,
                                    obj.id.clone(),
                                    label,
                                );
                            }
                        }
                        for g in all_interactive_groups(slide) {
                            let label = object_label(slide, &g.id);
                            ui.selectable_value(&mut form.change_state_object, g.id.clone(), label);
                        }
                    });
            });

            // Find states available on this object or interactive group
            let available_states = available_states_for_target(slide, &form.change_state_object);
            // A state of the previous target may not exist on this one (`N101`).
            if !available_states.contains(&form.change_state_state) {
                form.change_state_state = available_states.first().cloned().unwrap_or_default();
            }

            trigger_row(ui, "State", |ui| {
                tall_combo(ui, "action_change_state_st_combo")
                    .selected_text(&form.change_state_state)
                    .show_ui(ui, |ui| {
                        for st in &available_states {
                            ui.selectable_value(&mut form.change_state_state, st.clone(), st);
                        }
                    });
            });
        }
        ActionTag::SetVariable => {
            trigger_row(ui, "Variable", |ui| {
                tall_combo(ui, "action_set_var_name_combo")
                    .selected_text(&form.set_var_name)
                    .show_ui(ui, |ui| {
                        for v in &course.variables {
                            ui.selectable_value(&mut form.set_var_name, v.name.clone(), &v.name);
                        }
                    });
            });

            let var_kind = course
                .variable(&form.set_var_name)
                .map(|v| v.value.kind())
                .unwrap_or(ValueKind::Number);

            let valid_ops = match var_kind {
                ValueKind::Bool => vec![VarOp::Assign, VarOp::Toggle],
                ValueKind::Number => vec![
                    VarOp::Assign,
                    VarOp::Add,
                    VarOp::Subtract,
                    VarOp::Multiply,
                    VarOp::Divide,
                ],
                ValueKind::Text => vec![VarOp::Assign],
            };

            // The operator of the previous variable's type may not fit this one (`N101`).
            if !valid_ops.contains(&form.set_var_op) {
                form.set_var_op = VarOp::Assign;
            }
            trigger_row(ui, "Operator", |ui| {
                let op_name = |op| match op {
                    VarOp::Assign => tl!("Assign (=)"),
                    VarOp::Add => tl!("Add (+)"),
                    VarOp::Subtract => tl!("Subtract (-)"),
                    VarOp::Multiply => tl!("Multiply (*)"),
                    VarOp::Divide => tl!("Divide (/)"),
                    VarOp::Toggle => tl!("Toggle"),
                };
                tall_combo(ui, "action_set_var_op_combo")
                    .selected_text(op_name(form.set_var_op))
                    .show_ui(ui, |ui| {
                        for op in valid_ops {
                            ui.selectable_value(&mut form.set_var_op, op, op_name(op));
                        }
                    });
            });

            if form.set_var_op != VarOp::Toggle {
                // A random number only fits a number variable.
                if var_kind != ValueKind::Number {
                    form.set_var_random = false;
                }
                trigger_row(ui, "Source", |ui| {
                    if ui
                        .selectable_label(
                            !form.set_var_use_var && !form.set_var_random,
                            tl!("A value"),
                        )
                        .clicked()
                    {
                        form.set_var_use_var = false;
                        form.set_var_random = false;
                    }
                    if ui
                        .selectable_label(
                            form.set_var_use_var && !form.set_var_random,
                            tl!("Another variable"),
                        )
                        .clicked()
                    {
                        form.set_var_use_var = true;
                        form.set_var_random = false;
                    }
                    if var_kind == ValueKind::Number
                        && ui
                            .selectable_label(form.set_var_random, tl!("A random number"))
                            .clicked()
                    {
                        form.set_var_random = true;
                    }
                });
                if form.set_var_random {
                    trigger_row(ui, "Between", |ui| {
                        ui.add(
                            DragValue::new(&mut form.set_var_rand_min)
                                .speed(1.0)
                                .fixed_decimals(0),
                        );
                        ui.label(tl!("and"));
                        ui.add(
                            DragValue::new(&mut form.set_var_rand_max)
                                .speed(1.0)
                                .fixed_decimals(0),
                        )
                        .on_hover_text(tl!(
                            "A whole number, both ends included, picked each time the trigger runs"
                        ));
                    });
                } else if form.set_var_use_var {
                    if form.set_var_src_var.is_empty() {
                        form.set_var_src_var = crate::variables::default_variable(course);
                    }
                    trigger_row(ui, "From variable", |ui| {
                        tall_combo(ui, "action_set_var_src_combo")
                            .selected_text(&form.set_var_src_var)
                            .show_ui(ui, |ui| {
                                crate::variables::variable_choices(
                                    ui,
                                    &mut form.set_var_src_var,
                                    course,
                                    &slide_timer_remaining_vars(slide),
                                );
                            });
                    });
                } else {
                    trigger_row(ui, "Value", |ui| match var_kind {
                        ValueKind::Bool => {
                            let label = if form.set_var_val_bool {
                                tl!("True")
                            } else {
                                tl!("False")
                            };
                            crate::widgets::checkbox(ui, &mut form.set_var_val_bool, label);
                        }
                        ValueKind::Number => {
                            ui.add(DragValue::new(&mut form.set_var_val_num).speed(1.0));
                        }
                        ValueKind::Text => {
                            crate::widgets::text_field(
                                ui,
                                TextEdit::singleline(&mut form.set_var_val_text)
                                    .align(egui::Align2::LEFT_CENTER),
                            );
                        }
                    });
                }
            }
        }
        ActionTag::PlayMedia
        | ActionTag::PauseMedia
        | ActionTag::ToggleMedia
        | ActionTag::StopMedia => {
            if !is_valid_media_target(slide, course, &form.media_object) {
                form.media_object = first_media_object_id(slide, course).unwrap_or_default();
            }
            trigger_row(ui, "Media object", |ui| {
                tall_combo(ui, "action_media_obj_combo")
                    .selected_text(media_object_label(slide, &form.media_object))
                    .show_ui(ui, |ui| {
                        if course.background_audio.is_some() {
                            ui.selectable_value(
                                &mut form.media_object,
                                BACKGROUND_AUDIO_ID.to_owned(),
                                tl!("Background audio"),
                            );
                        }
                        for obj in &slide.objects {
                            if is_media_object(obj) {
                                let label = object_name(slide, &obj.id);
                                ui.selectable_value(&mut form.media_object, obj.id.clone(), label);
                            }
                        }
                        for l in &slide.layers {
                            for obj in &l.objects {
                                if is_media_object(obj) {
                                    let label = object_label(slide, &obj.id);
                                    ui.selectable_value(
                                        &mut form.media_object,
                                        obj.id.clone(),
                                        label,
                                    );
                                }
                            }
                        }
                    });
            });
        }
        ActionTag::CompleteCourse => {
            trigger_row(ui, "Status", |ui| {
                let status_label = |status| match status {
                    CompletionStatus::Passed => tl!("Passed"),
                    CompletionStatus::Failed => tl!("Failed"),
                    CompletionStatus::Completed => tl!("Completed"),
                    CompletionStatus::Incomplete => tl!("Incomplete"),
                };
                tall_combo(ui, "action_complete_status_combo")
                    .selected_text(status_label(form.complete_status))
                    .show_ui(ui, |ui| {
                        for status in [
                            CompletionStatus::Passed,
                            CompletionStatus::Failed,
                            CompletionStatus::Completed,
                            CompletionStatus::Incomplete,
                        ] {
                            ui.selectable_value(
                                &mut form.complete_status,
                                status,
                                status_label(status),
                            );
                        }
                    });
            });
        }
        ActionTag::OpenUrl => {
            trigger_row(ui, "URL", |ui| {
                crate::widgets::text_field(
                    ui,
                    TextEdit::singleline(&mut form.open_url)
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(300.0),
                );
            });
        }
        ActionTag::MoveOnPath => {
            trigger_row(ui, "Object", |ui| {
                tall_combo(ui, "action_move_path_obj_combo")
                    .selected_text(object_label(slide, &form.move_path_object))
                    .show_ui(ui, |ui| {
                        for obj in &slide.objects {
                            let label = object_name(slide, &obj.id);
                            ui.selectable_value(&mut form.move_path_object, obj.id.clone(), label);
                        }
                        for l in &slide.layers {
                            for obj in &l.objects {
                                let label = object_label(slide, &obj.id);
                                ui.selectable_value(
                                    &mut form.move_path_object,
                                    obj.id.clone(),
                                    label,
                                );
                            }
                        }
                    });
            });
            trigger_row(ui, "Path", |ui| {
                let paths: Vec<String> = slide
                    .object(&form.move_path_object)
                    .map(|(o, _)| o.motion_paths.iter().map(|p| p.id.clone()).collect())
                    .unwrap_or_default();
                // A path of the previous object does not exist on this one (`N101`).
                if !paths.contains(&form.move_path_id) {
                    form.move_path_id = paths.first().cloned().unwrap_or_default();
                }
                let current_text = if form.move_path_id.is_empty() {
                    tl!("Select path").to_string()
                } else {
                    form.move_path_id.clone()
                };
                tall_combo(ui, "action_move_path_id_combo")
                    .selected_text(current_text)
                    .show_ui(ui, |ui| {
                        for p in paths {
                            ui.selectable_value(&mut form.move_path_id, p.clone(), p);
                        }
                    });
            });
        }
        ActionTag::MoveToStart => {
            trigger_row(ui, "Object", |ui| {
                tall_combo(ui, "action_move_to_start_obj_combo")
                    .selected_text(object_label(slide, &form.move_to_start_object))
                    .show_ui(ui, |ui| {
                        for obj in &slide.objects {
                            let label = object_name(slide, &obj.id);
                            ui.selectable_value(
                                &mut form.move_to_start_object,
                                obj.id.clone(),
                                label,
                            );
                        }
                        for l in &slide.layers {
                            for obj in &l.objects {
                                let label = object_label(slide, &obj.id);
                                ui.selectable_value(
                                    &mut form.move_to_start_object,
                                    obj.id.clone(),
                                    label,
                                );
                            }
                        }
                    });
            });
            trigger_row(ui, "Duration", |ui| {
                let mut secs = f64::from(form.move_to_start_duration_ms) / 1000.0;
                let resp = ui
                    .add(
                        DragValue::new(&mut secs)
                            .speed(0.05)
                            .range(0.0..=60.0)
                            .fixed_decimals(2)
                            .suffix(" s"),
                    )
                    .on_hover_text(tl!("0 s jumps back immediately"));
                if resp.changed() {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let ms = (secs * 1000.0).round().clamp(0.0, 60_000.0) as u32;
                    form.move_to_start_duration_ms = ms;
                }
            });
            trigger_row(ui, "Easing", |ui| {
                tall_combo(ui, "action_move_to_start_easing_combo")
                    .selected_text(tl!(form.move_to_start_easing.label()))
                    .show_ui(ui, |ui| {
                        for easing in coursecraft_course::Easing::ALL {
                            ui.selectable_value(
                                &mut form.move_to_start_easing,
                                easing,
                                tl!(easing.label()),
                            );
                        }
                    });
            });
        }
        ActionTag::Emphasize => {
            trigger_row(ui, "Object", |ui| {
                tall_combo(ui, "action_emph_obj_combo")
                    .selected_text(object_label(slide, &form.emph_object))
                    .show_ui(ui, |ui| {
                        let layer_objects = slide.layers.iter().flat_map(|l| l.objects.iter());
                        for obj in slide.objects.iter().chain(layer_objects) {
                            if matches!(obj.kind, coursecraft_course::ObjectKind::Spotlight { .. })
                            {
                                continue;
                            }
                            let label = object_label(slide, &obj.id);
                            ui.selectable_value(&mut form.emph_object, obj.id.clone(), label);
                        }
                    });
            });
            trigger_row(ui, "Effect", |ui| {
                let current = coursecraft_course::emphasis_def(&form.emph_effect)
                    .map_or(form.emph_effect.clone(), |d| tl!(d.label).to_string());
                tall_combo(ui, "action_emph_effect_combo")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        for def in coursecraft_course::EMPHASIS {
                            if ui
                                .selectable_label(form.emph_effect == def.id, tl!(def.label))
                                .on_hover_text(tl!(def.hint))
                                .clicked()
                            {
                                form.emph_effect = def.id.to_owned();
                                form.emph_duration_ms = def.default_duration_ms;
                            }
                        }
                    });
            });
            trigger_row(ui, "Duration", |ui| {
                let mut secs = f64::from(form.emph_duration_ms) / 1000.0;
                if ui
                    .add(
                        DragValue::new(&mut secs)
                            .speed(0.05)
                            .range(0.01..=60.0)
                            .fixed_decimals(2)
                            .suffix(" s"),
                    )
                    .changed()
                {
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let ms = (secs * 1000.0).round().clamp(1.0, 60_000.0) as u32;
                    form.emph_duration_ms = ms;
                }
            });
            trigger_row(ui, "Repeat", |ui| {
                ui.add(
                    DragValue::new(&mut form.emph_repeat)
                        .range(1..=coursecraft_course::MAX_EMPHASIS_REPEAT),
                );
            });
        }
        ActionTag::RunJavaScript => {
            ui.label(tl!("Code"));
            let width = ui.available_width().max(120.0);
            egui::Resize::default()
                .id_salt("trigger_javascript_resize")
                .default_width(width)
                .default_height(160.0)
                .min_height(80.0)
                .show(ui, |ui| {
                    let response = crate::widgets::text_field_sized(
                        ui,
                        [ui.available_width(), ui.available_height().max(72.0)],
                        TextEdit::multiline(&mut form.javascript_code)
                            .id_salt("trigger_javascript_code")
                            .code_editor()
                            .desired_rows(8),
                    );
                    if response.changed() && form.javascript_code.contains('\t') {
                        form.javascript_code = form.javascript_code.replace('\t', "  ");
                    }
                });
            if form.javascript_code.len() > coursecraft_course::MAX_JAVASCRIPT_BYTES {
                ui.colored_label(
                    coursecraft_render::palette(ui.ctx()).danger,
                    craft_i18n::fmt(
                        tl!("At most {max} bytes"),
                        &[("max", &coursecraft_course::MAX_JAVASCRIPT_BYTES.to_string())],
                    ),
                );
            }
            ui.label(
                RichText::new(tl!(
                    "Runs in the published web and desktop players, not in Preview (window and document are web-only)"
                ))
                    .small()
                    .color(coursecraft_render::palette(ui.ctx()).text_secondary),
            );
        }
        ActionTag::LightboxSlide => {
            trigger_row(ui, "Slide", |ui| {
                tall_combo(ui, "action_lightbox_slide_combo")
                    .selected_text(slide_label(course, &form.lightbox_slide_id))
                    .show_ui(ui, |ui| {
                        for scene in &course.scenes {
                            for candidate in &scene.slides {
                                if candidate.id == form.owner_slide {
                                    continue;
                                }
                                let label = slide_label(course, &candidate.id);
                                ui.selectable_value(
                                    &mut form.lightbox_slide_id,
                                    candidate.id.clone(),
                                    label,
                                );
                            }
                        }
                    });
            });
        }
        ActionTag::StartTimer | ActionTag::PauseTimer | ActionTag::ResetTimer => {
            timer_picker(&mut form.timer_object, ui, slide, "action_timer_obj_combo");
        }
        ActionTag::PauseTimeline | ActionTag::ResumeTimeline => {
            timeline_target_picker(
                &mut form.timeline_target,
                form.owner_layer.is_some(),
                ui,
                slide,
            );
        }
        ActionTag::SubmitQuestion
        | ActionTag::SubmitResults
        | ActionTag::RetryQuiz
        | ActionTag::ReviewQuiz
        | ActionTag::ExitReview
        | ActionTag::PrintSlide
        | ActionTag::ExitCourse
        | ActionTag::RestartCourse
        | ActionTag::CloseLightbox => {}
    }
}

/// Pick which timeline a `PauseTimeline` or `ResumeTimeline` action targets.
fn timeline_target_picker(
    target: &mut Option<coursecraft_course::TimelineTarget>,
    on_layer: bool,
    ui: &mut Ui,
    slide: &Slide,
) {
    let owner_label = if on_layer {
        tl!("This layer (owner)")
    } else {
        tl!("This slide")
    };
    trigger_row(ui, "Timeline", |ui| {
        let display = match target.as_ref() {
            None => owner_label.to_string(),
            Some(coursecraft_course::TimelineTarget::Slide) => {
                tl!("Slide base timeline").to_string()
            }
            Some(coursecraft_course::TimelineTarget::Layer(id)) => craft_i18n::fmt(
                tl!("Layer: {name}"),
                &[("name", layer_name(slide, id).as_str())],
            ),
        };
        tall_combo(ui, "action_timeline_target_combo")
            .selected_text(display)
            .show_ui(ui, |ui| {
                ui.selectable_value(target, None, owner_label);
                ui.selectable_value(
                    target,
                    Some(coursecraft_course::TimelineTarget::Slide),
                    tl!("Slide base timeline"),
                );
                for l in &slide.layers {
                    let label = craft_i18n::fmt(
                        tl!("Layer: {name}"),
                        &[("name", layer_name(slide, &l.id).as_str())],
                    );
                    ui.selectable_value(
                        target,
                        Some(coursecraft_course::TimelineTarget::Layer(l.id.clone())),
                        label,
                    );
                }
            });
    });
}

fn render_event_fields(form: &mut TriggerFormState, ui: &mut Ui, slide: &Slide, course: &Course) {
    match form.event_tag {
        EventKindTag::Click
        | EventKindTag::DoubleClick
        | EventKindTag::ClickOutside
        | EventKindTag::HoverStart
        | EventKindTag::HoverEnd => {
            trigger_row(ui, "Object", |ui| {
                tall_combo(ui, "event_obj_combo")
                    .selected_text(object_label(slide, &form.event_object))
                    .show_ui(ui, |ui| {
                        for obj in &slide.objects {
                            let label = object_name(slide, &obj.id);
                            ui.selectable_value(&mut form.event_object, obj.id.clone(), label);
                        }
                        for l in &slide.layers {
                            for obj in &l.objects {
                                let label = object_label(slide, &obj.id);
                                ui.selectable_value(&mut form.event_object, obj.id.clone(), label);
                            }
                        }
                        for g in all_interactive_groups(slide) {
                            let label = object_label(slide, &g.id);
                            ui.selectable_value(&mut form.event_object, g.id.clone(), label);
                        }
                    });
            });
            if form.event_tag == EventKindTag::HoverStart
                && form.action_tag == ActionTag::ChangeState
            {
                crate::widgets::checkbox(
                    ui,
                    &mut form.event_hover_restore,
                    tl!("Restore when the mouse leaves"),
                );
            }
            if form.event_tag == EventKindTag::Click
                && slide.object(&form.event_object).is_some_and(|(obj, _)| {
                    matches!(obj.kind, coursecraft_course::ObjectKind::Video { .. })
                })
            {
                ui.add(
                    egui::Label::new(
                        RichText::new(tl!(
                            "A click trigger on a video turns off its built-in click-to-pause. Use Play/pause media to keep it."
                        ))
                        .small()
                        .color(coursecraft_render::palette(ui.ctx()).text_secondary),
                    )
                    .wrap(),
                );
            }
        }
        EventKindTag::MarkerOpened | EventKindTag::MarkerClosed => {
            if !is_valid_marker_target(slide, &form.event_object) {
                form.event_object = first_marker_object_id(slide).unwrap_or_default();
            }
            trigger_row(ui, "Marker", |ui| {
                tall_combo(ui, "event_marker_obj_combo")
                    .selected_text(object_label(slide, &form.event_object))
                    .show_ui(ui, |ui| {
                        for obj in &slide.objects {
                            if is_marker_object(obj) {
                                let label = object_name(slide, &obj.id);
                                ui.selectable_value(&mut form.event_object, obj.id.clone(), label);
                            }
                        }
                        for l in &slide.layers {
                            for obj in &l.objects {
                                if is_marker_object(obj) {
                                    let label = object_label(slide, &obj.id);
                                    ui.selectable_value(
                                        &mut form.event_object,
                                        obj.id.clone(),
                                        label,
                                    );
                                }
                            }
                        }
                    });
            });
        }
        EventKindTag::TimelineStarts | EventKindTag::TimelineEnds => {
            trigger_row(ui, "Timeline", |ui| {
                let is_base = form.event_layer.is_none();
                let display = match form.event_layer.as_deref() {
                    Some(id) => craft_i18n::fmt(
                        tl!("Layer: {name}"),
                        &[("name", layer_name(slide, id).as_str())],
                    ),
                    None => tl!("Slide base timeline").to_string(),
                };
                tall_combo(ui, "event_layer_combo")
                    .selected_text(display)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(is_base, tl!("Slide base timeline"))
                            .clicked()
                        {
                            form.event_layer = None;
                        }
                        for l in &slide.layers {
                            let label = craft_i18n::fmt(
                                tl!("Layer: {name}"),
                                &[("name", layer_name(slide, &l.id).as_str())],
                            );
                            let sel = form.event_layer.as_deref() == Some(&l.id);
                            if ui.selectable_label(sel, label).clicked() {
                                form.event_layer = Some(l.id.clone());
                            }
                        }
                    });
            });
        }
        EventKindTag::TimelineReaches => {
            trigger_row(ui, "Timeline", |ui| {
                let is_base = form.event_layer.is_none();
                let display = match form.event_layer.as_deref() {
                    Some(id) => craft_i18n::fmt(
                        tl!("Layer: {name}"),
                        &[("name", layer_name(slide, id).as_str())],
                    ),
                    None => tl!("Slide base timeline").to_string(),
                };
                tall_combo(ui, "event_reach_layer_combo")
                    .selected_text(display)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(is_base, tl!("Slide base timeline"))
                            .clicked()
                        {
                            form.event_layer = None;
                            form.event_timeline_cue = None;
                        }
                        for l in &slide.layers {
                            let label = craft_i18n::fmt(
                                tl!("Layer: {name}"),
                                &[("name", layer_name(slide, &l.id).as_str())],
                            );
                            let sel = form.event_layer.as_deref() == Some(&l.id);
                            if ui.selectable_label(sel, label).clicked() {
                                form.event_layer = Some(l.id.clone());
                                form.event_timeline_cue = None;
                            }
                        }
                    });
            });
            let cues: &[coursecraft_course::SlideCue] = match form.event_layer.as_deref() {
                Some(lid) => slide.layer(lid).map_or(&[], |l| l.cue_points.as_slice()),
                None => slide.cue_points.as_slice(),
            };
            if !cues.is_empty() {
                trigger_row(ui, "At", |ui| {
                    let cue_text = match form.event_timeline_cue.as_deref() {
                        Some(cid) => cues.iter().find(|c| c.id == cid).map_or_else(
                            || cid.to_owned(),
                            |c| craft_i18n::fmt(tl!("Cue: {name}"), &[("name", c.name.as_str())]),
                        ),
                        None => tl!("Specific time (ms)").to_string(),
                    };
                    tall_combo(ui, "event_reach_cue_combo")
                        .selected_text(cue_text)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(
                                    form.event_timeline_cue.is_none(),
                                    tl!("Specific time (ms)"),
                                )
                                .clicked()
                            {
                                form.event_timeline_cue = None;
                            }
                            for c in cues {
                                let sel = form.event_timeline_cue.as_deref() == Some(c.id.as_str());
                                let cue_label = craft_i18n::fmt(
                                    tl!("Cue: {name} ({ms} ms)"),
                                    &[("name", c.name.as_str()), ("ms", &c.at_ms.to_string())],
                                );
                                if ui.selectable_label(sel, cue_label).clicked() {
                                    form.event_timeline_cue = Some(c.id.clone());
                                    form.event_ms = c.at_ms;
                                }
                            }
                        });
                });
            }
            if form.event_timeline_cue.is_none() {
                trigger_row(ui, "Time (ms)", |ui| {
                    ui.add(
                        DragValue::new(&mut form.event_ms)
                            .speed(50.0)
                            .range(0..=86_400_000)
                            .suffix(" ms"),
                    );
                });
            }
        }
        EventKindTag::VariableChanges => {
            if form.event_var.is_empty() {
                form.event_var = course
                    .variables
                    .first()
                    .map(|v| v.name.clone())
                    .or_else(|| slide_timer_remaining_vars(slide).into_iter().next())
                    .unwrap_or_default();
            }
            trigger_row(ui, "Variable", |ui| {
                tall_combo(ui, "event_var_combo")
                    .selected_text(&form.event_var)
                    .show_ui(ui, |ui| {
                        crate::variables::variable_choices(
                            ui,
                            &mut form.event_var,
                            course,
                            &slide_timer_remaining_vars(slide),
                        );
                    });
            });
        }
        EventKindTag::StateChanges => {
            trigger_row(ui, "Object", |ui| {
                tall_combo(ui, "event_state_obj_combo")
                    .selected_text(object_label(slide, &form.event_object))
                    .show_ui(ui, |ui| {
                        for obj in &slide.objects {
                            let label = object_name(slide, &obj.id);
                            ui.selectable_value(&mut form.event_object, obj.id.clone(), label);
                        }
                        for l in &slide.layers {
                            for obj in &l.objects {
                                let label = object_label(slide, &obj.id);
                                ui.selectable_value(&mut form.event_object, obj.id.clone(), label);
                            }
                        }
                        for g in all_interactive_groups(slide) {
                            let label = object_label(slide, &g.id);
                            ui.selectable_value(&mut form.event_object, g.id.clone(), label);
                        }
                    });
            });

            let available_states =
                available_states_for_state_change_event(slide, &form.event_object);

            trigger_row(ui, "To state", |ui| {
                let display = form
                    .event_state_to
                    .as_deref()
                    .map_or_else(|| tl!("Any state change").to_string(), str::to_owned);
                let is_any = form.event_state_to.is_none();
                tall_combo(ui, "event_state_to_combo")
                    .selected_text(display)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(is_any, tl!("Any state change"))
                            .clicked()
                        {
                            form.event_state_to = None;
                        }
                        for st in &available_states {
                            let sel = form.event_state_to.as_deref() == Some(st.as_str());
                            if ui.selectable_label(sel, st).clicked() {
                                form.event_state_to = Some(st.clone());
                            }
                        }
                    });
            });
        }
        EventKindTag::MediaEnds => {
            if !is_valid_media_target(slide, course, &form.event_object) {
                form.event_object = first_media_object_id(slide, course).unwrap_or_default();
            }
            trigger_row(ui, "Media object", |ui| {
                tall_combo(ui, "event_media_ends_obj_combo")
                    .selected_text(media_object_label(slide, &form.event_object))
                    .show_ui(ui, |ui| {
                        if course.background_audio.is_some() {
                            ui.selectable_value(
                                &mut form.event_object,
                                BACKGROUND_AUDIO_ID.to_owned(),
                                tl!("Background audio"),
                            );
                        }
                        for obj in &slide.objects {
                            if is_media_object(obj) {
                                let label = object_name(slide, &obj.id);
                                ui.selectable_value(&mut form.event_object, obj.id.clone(), label);
                            }
                        }
                        for l in &slide.layers {
                            for obj in &l.objects {
                                if is_media_object(obj) {
                                    let label = object_label(slide, &obj.id);
                                    ui.selectable_value(
                                        &mut form.event_object,
                                        obj.id.clone(),
                                        label,
                                    );
                                }
                            }
                        }
                    });
            });
        }
        EventKindTag::CueReached => {
            let videos: Vec<&coursecraft_course::Object> = all_objects(slide)
                .into_iter()
                .filter(|object| {
                    matches!(&object.kind, coursecraft_course::ObjectKind::Video { cues, .. } if !cues.is_empty())
                })
                .collect();
            if !videos.iter().any(|object| object.id == form.event_object) {
                form.event_object = videos
                    .first()
                    .map(|object| object.id.clone())
                    .unwrap_or_default();
            }
            let cues: Vec<coursecraft_course::Cue> = videos
                .iter()
                .find(|object| object.id == form.event_object)
                .and_then(|object| match &object.kind {
                    coursecraft_course::ObjectKind::Video { cues, .. } => Some(cues.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            if !cues.iter().any(|cue| cue.id == form.event_cue) {
                form.event_cue = cues.first().map(|cue| cue.id.clone()).unwrap_or_default();
            }
            trigger_row(ui, "Video", |ui| {
                tall_combo(ui, "event_cue_video_combo")
                    .selected_text(object_label(slide, &form.event_object))
                    .show_ui(ui, |ui| {
                        for object in &videos {
                            let label = object_label(slide, &object.id);
                            ui.selectable_value(&mut form.event_object, object.id.clone(), label);
                        }
                    });
            });
            trigger_row(ui, "Cue", |ui| {
                let cue_label = cues
                    .iter()
                    .find(|cue| cue.id == form.event_cue)
                    .map(|cue| {
                        craft_i18n::fmt(
                            tl!("{name} ({ms} ms)"),
                            &[
                                ("name", cue.name.as_str()),
                                ("ms", &cue.at_ms_u64().to_string()),
                            ],
                        )
                    })
                    .unwrap_or_else(|| tl!("No cues").to_string());
                tall_combo(ui, "event_cue_combo")
                    .selected_text(cue_label)
                    .show_ui(ui, |ui| {
                        for cue in &cues {
                            let label = craft_i18n::fmt(
                                tl!("{name} ({ms} ms)"),
                                &[
                                    ("name", cue.name.as_str()),
                                    ("ms", &cue.at_ms_u64().to_string()),
                                ],
                            );
                            ui.selectable_value(&mut form.event_cue, cue.id.clone(), label);
                        }
                    });
            });
        }
        EventKindTag::KeyPress => {
            trigger_row(ui, "Key", |ui| {
                tall_combo(ui, "event_key_pressed_combo")
                    .selected_text(&form.event_key)
                    .show_ui(ui, |ui| {
                        for k in coursecraft_course::VALID_TRIGGER_KEYS {
                            ui.selectable_value(&mut form.event_key, (*k).to_string(), *k);
                        }
                    });
            });
            trigger_row(ui, "Object (optional)", |ui| {
                let current_label = match &form.event_key_object {
                    Some(obj) => object_label(slide, obj),
                    None => tl!("Anywhere on slide").to_string(),
                };
                tall_combo(ui, "event_key_pressed_obj_combo")
                    .selected_text(current_label)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut form.event_key_object,
                            None,
                            tl!("Anywhere on slide"),
                        );
                        for obj in all_objects(slide) {
                            let label = object_label(slide, &obj.id);
                            ui.selectable_value(
                                &mut form.event_key_object,
                                Some(obj.id.clone()),
                                label,
                            );
                        }
                        for g in all_interactive_groups(slide) {
                            let label = object_label(slide, &g.id);
                            ui.selectable_value(
                                &mut form.event_key_object,
                                Some(g.id.clone()),
                                label,
                            );
                        }
                    });
            });
        }
        EventKindTag::DroppedOn => {
            let draggables: Vec<&coursecraft_course::Object> = all_objects(slide)
                .into_iter()
                .filter(|object| object.drag.is_some())
                .collect();
            if !draggables
                .iter()
                .any(|object| object.id == form.event_object)
            {
                form.event_object = draggables
                    .first()
                    .map(|object| object.id.clone())
                    .unwrap_or_default();
            }
            trigger_row(ui, "Draggable object", |ui| {
                tall_combo(ui, "event_dropped_on_obj_combo")
                    .selected_text(object_label(slide, &form.event_object))
                    .show_ui(ui, |ui| {
                        for obj in &draggables {
                            let label = object_label(slide, &obj.id);
                            ui.selectable_value(&mut form.event_object, obj.id.clone(), label);
                        }
                    });
            });
            let targets: Vec<String> = slide
                .object(&form.event_object)
                .and_then(|(object, _)| object.drag.as_ref())
                .map(|drag| drag.targets.clone())
                .unwrap_or_default();
            if !targets.contains(&form.event_drop_target) {
                form.event_drop_target = targets.first().cloned().unwrap_or_default();
            }
            trigger_row(ui, "Target", |ui| {
                tall_combo(ui, "event_dropped_on_tgt_combo")
                    .selected_text(object_label(slide, &form.event_drop_target))
                    .show_ui(ui, |ui| {
                        for target in &targets {
                            let label = object_label(slide, target);
                            ui.selectable_value(&mut form.event_drop_target, target.clone(), label);
                        }
                    });
            });
        }
        EventKindTag::ObjectsIntersect | EventKindTag::ObjectsStopIntersecting => {
            let objects = all_objects(slide);
            if !objects.iter().any(|object| object.id == form.event_object) {
                form.event_object = objects
                    .first()
                    .map(|object| object.id.clone())
                    .unwrap_or_default();
            }
            if form.event_intersect_other == form.event_object
                || !objects
                    .iter()
                    .any(|object| object.id == form.event_intersect_other)
            {
                form.event_intersect_other = objects
                    .iter()
                    .find(|object| object.id != form.event_object)
                    .map(|object| object.id.clone())
                    .unwrap_or_default();
            }
            trigger_row(ui, "Object A", |ui| {
                tall_combo(ui, "event_intersect_obj_a_combo")
                    .selected_text(object_label(slide, &form.event_object))
                    .show_ui(ui, |ui| {
                        for obj in &objects {
                            let label = object_label(slide, &obj.id);
                            ui.selectable_value(&mut form.event_object, obj.id.clone(), label);
                        }
                    });
            });
            trigger_row(ui, "Object B", |ui| {
                tall_combo(ui, "event_intersect_obj_b_combo")
                    .selected_text(object_label(slide, &form.event_intersect_other))
                    .show_ui(ui, |ui| {
                        for obj in &objects {
                            if obj.id == form.event_object {
                                continue;
                            }
                            let label = object_label(slide, &obj.id);
                            ui.selectable_value(
                                &mut form.event_intersect_other,
                                obj.id.clone(),
                                label,
                            );
                        }
                    });
            });
        }
        EventKindTag::Submit => {}
        EventKindTag::ChoiceSelected => {
            let choices = slide
                .question
                .as_ref()
                .map_or(&[][..], |q| q.choices.as_slice());
            let label = |id: &str| {
                choices
                    .iter()
                    .find(|c| c.id == id)
                    .map_or_else(|| tl!("Any choice").to_string(), |c| c.text.clone())
            };
            trigger_row(ui, "Choice", |ui| {
                tall_combo(ui, "event_choice_combo")
                    .selected_text(label(&form.event_object))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut form.event_object,
                            String::new(),
                            tl!("Any choice"),
                        );
                        for c in choices {
                            ui.selectable_value(
                                &mut form.event_object,
                                c.id.clone(),
                                c.text.clone(),
                            );
                        }
                    });
            });
        }
        EventKindTag::AnimationCompletes => {
            trigger_row(ui, "Object", |ui| {
                tall_combo(ui, "event_anim_complete_obj_combo")
                    .selected_text(object_label(slide, &form.anim_complete_object))
                    .show_ui(ui, |ui| {
                        for obj in &slide.objects {
                            let label = object_name(slide, &obj.id);
                            ui.selectable_value(
                                &mut form.anim_complete_object,
                                obj.id.clone(),
                                label,
                            );
                        }
                        for l in &slide.layers {
                            for obj in &l.objects {
                                let label = object_label(slide, &obj.id);
                                ui.selectable_value(
                                    &mut form.anim_complete_object,
                                    obj.id.clone(),
                                    label,
                                );
                            }
                        }
                    });
            });
            trigger_row(ui, "Animation", |ui| {
                let mut options = vec![("entrance".to_owned(), tl!("Entrance").to_string())];
                if let Some((o, _)) = slide.object(&form.anim_complete_object) {
                    for p in &o.motion_paths {
                        options.push((
                            p.id.clone(),
                            craft_i18n::fmt(tl!("Path: {id}"), &[("id", p.id.as_str())]),
                        ));
                    }
                }
                // A path of the previous object does not exist on this one (`N101`).
                if !options
                    .iter()
                    .any(|(val, _)| *val == form.anim_complete_which)
                {
                    form.anim_complete_which = "entrance".to_owned();
                }
                let current_text = if form.anim_complete_which.is_empty()
                    || form.anim_complete_which == "entrance"
                {
                    tl!("Entrance").to_string()
                } else {
                    craft_i18n::fmt(
                        tl!("Path: {id}"),
                        &[("id", form.anim_complete_which.as_str())],
                    )
                };
                tall_combo(ui, "event_anim_complete_which_combo")
                    .selected_text(current_text)
                    .show_ui(ui, |ui| {
                        for (val, label) in options {
                            ui.selectable_value(&mut form.anim_complete_which, val, label);
                        }
                    });
            });
        }
        EventKindTag::TimerEnds => {
            timer_picker(
                &mut form.event_timer_object,
                ui,
                slide,
                "event_timer_obj_combo",
            );
        }
    }
}

pub(crate) fn render_condition_editor(
    node: &mut ConditionNode,
    ui: &mut Ui,
    slide: &Slide,
    course: &Course,
    depth: usize,
) {
    let snapshot = node.clone();
    let mut replacement: Option<ConditionNode> = None;
    match node {
        ConditionNode::Compare {
            variable,
            op,
            value,
        } => {
            ui.horizontal_wrapped(|ui| {
                condition_kind_picker(&snapshot, ui, slide, course, depth, &mut replacement);
                tall_combo(ui, ("var_picker", depth))
                    .selected_text(variable.as_str())
                    .show_ui(ui, |ui| {
                        crate::variables::variable_choices(
                            ui,
                            variable,
                            course,
                            &slide_timer_remaining_vars(slide),
                        );
                    });

                let var_kind = resolve_var_kind(variable, slide, course);

                let ops = match var_kind {
                    ValueKind::Number => vec![
                        CmpOp::Eq,
                        CmpOp::Ne,
                        CmpOp::Lt,
                        CmpOp::Le,
                        CmpOp::Gt,
                        CmpOp::Ge,
                    ],
                    ValueKind::Text => vec![
                        CmpOp::Eq,
                        CmpOp::Ne,
                        CmpOp::Contains,
                        CmpOp::EqIgnoreCase,
                        CmpOp::ContainsIgnoreCase,
                    ],
                    ValueKind::Bool => vec![CmpOp::Eq, CmpOp::Ne],
                };

                // Keep the stored constant value and operator valid for the chosen variable's type.
                if let ValueSource::Constant(const_val) = value
                    && const_val.kind() != var_kind
                {
                    *const_val = match var_kind {
                        ValueKind::Number => Value::Number(0.0),
                        ValueKind::Bool => Value::Bool(true),
                        ValueKind::Text => Value::Text(String::new()),
                    };
                }
                if !ops.contains(op) {
                    *op = CmpOp::Eq;
                }

                let cmp_op_label = |o: CmpOp| match o {
                    CmpOp::Eq => "==",
                    CmpOp::Ne => "!=",
                    CmpOp::Lt => "<",
                    CmpOp::Le => "<=",
                    CmpOp::Gt => ">",
                    CmpOp::Ge => ">=",
                    CmpOp::Contains => tl!("contains"),
                    CmpOp::EqIgnoreCase => tl!("equals (ignore case)"),
                    CmpOp::ContainsIgnoreCase => tl!("contains (ignore case)"),
                };

                tall_combo(ui, ("op_picker", depth))
                    .selected_text(cmp_op_label(*op))
                    .show_ui(ui, |ui| {
                        for o in ops {
                            ui.selectable_value(op, o, cmp_op_label(o));
                        }
                    });

                let mut is_var = matches!(value, ValueSource::Variable { .. });
                let prev_is_var = is_var;
                tall_combo(ui, ("cmp_source_picker", depth))
                    .selected_text(if is_var {
                        tl!("Another variable")
                    } else {
                        tl!("A value")
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut is_var, false, tl!("A value"));
                        ui.selectable_value(&mut is_var, true, tl!("Another variable"));
                    });
                if is_var != prev_is_var {
                    if is_var {
                        let first_rhs = crate::variables::default_variable(course);
                        *value = ValueSource::Variable {
                            variable: first_rhs,
                        };
                    } else {
                        let default_val = match var_kind {
                            ValueKind::Number => Value::Number(0.0),
                            ValueKind::Bool => Value::Bool(true),
                            ValueKind::Text => Value::Text(String::new()),
                        };
                        *value = ValueSource::Constant(default_val);
                    }
                }

                match value {
                    ValueSource::Variable { variable: rhs_var } => {
                        tall_combo(ui, ("cmp_rhs_var_picker", depth))
                            .selected_text(rhs_var.as_str())
                            .show_ui(ui, |ui| {
                                crate::variables::variable_choices(
                                    ui,
                                    rhs_var,
                                    course,
                                    &slide_timer_remaining_vars(slide),
                                );
                            });
                    }
                    ValueSource::Constant(const_val) => match var_kind {
                        ValueKind::Bool => {
                            let mut b = match const_val {
                                Value::Bool(bv) => *bv,
                                _ => false,
                            };
                            let label = if b { tl!("True") } else { tl!("False") };
                            if crate::widgets::checkbox(ui, &mut b, label).changed() {
                                *const_val = Value::Bool(b);
                            }
                        }
                        ValueKind::Number => {
                            let mut n = match const_val {
                                Value::Number(nv) => *nv,
                                _ => 0.0,
                            };
                            if ui.add(DragValue::new(&mut n).speed(1.0)).changed() {
                                *const_val = Value::Number(n);
                            }
                        }
                        ValueKind::Text => {
                            let mut t = match const_val {
                                Value::Text(tv) => tv.clone(),
                                _ => String::new(),
                            };
                            let w = ui.available_width().clamp(80.0, 180.0);
                            if crate::widgets::text_field(
                                ui,
                                TextEdit::singleline(&mut t)
                                    .align(egui::Align2::LEFT_CENTER)
                                    .desired_width(w),
                            )
                            .changed()
                            {
                                *const_val = Value::Text(t);
                            }
                        }
                    },
                    // Only `set_variable` takes a random value; the validator rejects it here.
                    ValueSource::Random { .. } => {
                        ui.label(tl!("a random number (not allowed in a condition)"));
                    }
                }
            });
        }
        ConditionNode::ObjectState { object, state, is } => {
            ui.horizontal_wrapped(|ui| {
                condition_kind_picker(&snapshot, ui, slide, course, depth, &mut replacement);
                tall_combo(ui, ("obj_state_picker", depth))
                    .selected_text(object_label(slide, object))
                    .show_ui(ui, |ui| {
                        for obj in &slide.objects {
                            let label = object_name(slide, &obj.id);
                            ui.selectable_value(object, obj.id.clone(), label);
                        }
                        for l in &slide.layers {
                            for obj in &l.objects {
                                let label = object_label(slide, &obj.id);
                                ui.selectable_value(object, obj.id.clone(), label);
                            }
                        }
                        for g in all_interactive_groups(slide) {
                            let label = object_label(slide, &g.id);
                            ui.selectable_value(object, g.id.clone(), label);
                        }
                    });

                let is_label = if *is { tl!("is") } else { tl!("is not") };
                tall_combo(ui, ("is_picker", depth))
                    .selected_text(is_label)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(is, true, tl!("is"));
                        ui.selectable_value(is, false, tl!("is not"));
                    });

                let available_states = available_states_for_target(slide, object);

                tall_combo(ui, ("state_name_picker", depth))
                    .selected_text(state.as_str())
                    .show_ui(ui, |ui| {
                        for st in &available_states {
                            ui.selectable_value(state, st.clone(), st);
                        }
                    });
            });
        }
        ConditionNode::All(list) => {
            ui.horizontal(|ui| {
                condition_kind_picker(&snapshot, ui, slide, course, depth, &mut replacement);
                ui.label(RichText::new(tl!("the following")).strong());
            });
            render_condition_group(list, ui, slide, course, depth);
        }
        ConditionNode::Any(list) => {
            ui.horizontal(|ui| {
                condition_kind_picker(&snapshot, ui, slide, course, depth, &mut replacement);
                ui.label(RichText::new(tl!("the following")).strong());
            });
            render_condition_group(list, ui, slide, course, depth);
        }
        ConditionNode::Not(inner) => {
            ui.horizontal(|ui| {
                condition_kind_picker(&snapshot, ui, slide, course, depth, &mut replacement);
                ui.label(RichText::new(tl!("the following")).strong());
            });
            ui.indent("not_child_indent", |ui| {
                render_condition_editor(inner, ui, slide, course, depth + 1);
            });
        }
    }
    if let Some(new_node) = replacement {
        *node = new_node;
    }
}

/// Kind selector shown on every condition node (including the root). Sets `replacement` when
/// the user picks a different kind. Kinds whose conversion would nest deeper than
/// [`coursecraft_course::MAX_CONDITION_DEPTH`] are not offered.
fn condition_kind_picker(
    node: &ConditionNode,
    ui: &mut Ui,
    slide: &Slide,
    course: &Course,
    depth: usize,
    replacement: &mut Option<ConditionNode>,
) {
    let current = node.kind();
    tall_combo(ui, ("cond_kind_picker", depth))
        .selected_text(tl!(current.name()))
        .width(130.0)
        .show_ui(ui, |ui| {
            for kind in ConditionKind::ALL {
                if kind != current {
                    let converted = node.convert_to(kind, slide, course);
                    // The deepest leaf of this subtree sits at `depth + converted.depth() - 1`.
                    if depth + converted.depth() - 1 > coursecraft_course::MAX_CONDITION_DEPTH {
                        continue;
                    }
                }
                if ui
                    .selectable_label(kind == current, tl!(kind.name()))
                    .clicked()
                    && kind != current
                {
                    *replacement = Some(node.convert_to(kind, slide, course));
                }
            }
        });
}

fn render_condition_group(
    list: &mut Vec<ConditionNode>,
    ui: &mut Ui,
    slide: &Slide,
    course: &Course,
    depth: usize,
) {
    let mut to_remove = None;
    for (idx, child) in list.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            if crate::widgets::icon_button_danger(
                ui,
                coursecraft_render::Icon::Trash,
                true,
                tl!("Remove condition"),
            )
            .clicked()
            {
                to_remove = Some(idx);
            }
            ui.vertical(|ui| {
                ui.indent(("child_indent", depth, idx), |ui| {
                    render_condition_editor(child, ui, slide, course, depth + 1);
                });
            });
        });
    }
    if let Some(idx) = to_remove
        && idx < list.len()
    {
        list.remove(idx);
    }

    if depth < coursecraft_course::MAX_CONDITION_DEPTH {
        ui.horizontal(|ui| {
            if ui.button(tl!("+ Add comparison")).clicked() {
                let first_var = crate::variables::default_variable(course);
                list.push(ConditionNode::Compare {
                    variable: first_var,
                    op: CmpOp::Eq,
                    value: ValueSource::Constant(Value::Number(0.0)),
                });
            }
            if ui.button(tl!("+ Add object state")).clicked() {
                let first_obj = slide
                    .objects
                    .first()
                    .map(|o| o.id.clone())
                    .unwrap_or_default();
                list.push(ConditionNode::ObjectState {
                    object: first_obj,
                    state: "visited".to_owned(),
                    is: true,
                });
            }
        });
    }
}
