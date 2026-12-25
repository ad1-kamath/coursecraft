//! Inline value editing in the Triggers panel list (M95 T3).
//!
//! Lays out each trigger row's sentence as an action line, a "When ..." line and, with a
//! condition, an "If ..." line, and makes each value token clickable to open an
//! anchored inline picker that dispatches `trigger.update` in one undo step.

use crate::triggers::{
    TriggersState, all_interactive_groups, all_objects, available_states_for_state_change_event,
    available_states_for_target, describe_action_with_course, describe_event, describe_value,
    is_marker_object, is_media_object, layer_name, media_object_label, media_object_name,
    object_label, object_name, resolve_var_kind, scene_title_or_id, slide_label,
    slide_timer_remaining_vars, slide_title_or_id, target_display_name, trigger_params,
};
use coursecraft_course::{
    Action, BACKGROUND_AUDIO_ID, BUILTINS, Course, Event, ObjectKind, Slide, SlideTarget,
    TimelineTarget, Trigger, Value, ValueKind, ValueSource, VarOp,
};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    CornerRadius, CursorIcon, Frame, Id, Key, Margin, Order, Pos2, Rect, ScrollArea, Sense, Stroke,
    TextEdit, Ui,
};
use serde_json::Value as Json;
use std::ops::Range;

/// Which slot in a trigger a clickable inline token represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InlineSlotKind {
    ActionObject,
    EventObject,
    EventSecondObject,
    ActionState,
    EventState,
    ActionLayer,
    EventLayer,
    ActionSlide,
    ActionVariable,
    EventVariable,
    ActionValue,
}

/// A clickable value span inside a trigger's rendered description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineSpan {
    pub slot_index: usize,
    pub kind: InlineSlotKind,
    /// Character range (Unicode scalar indices for `CCursor::new`) inside `desc`.
    pub char_range: Range<usize>,
    /// Byte range inside `desc` for slicing.
    pub byte_range: Range<usize>,
    pub missing: bool,
    pub current_label: String,
}

/// State of the open anchored inline picker popup.
#[derive(Debug, Clone, PartialEq)]
pub struct InlinePickerState {
    pub owner_key: String,
    pub opened_revision: u64,
    pub trigger_index: usize,
    pub slot: InlineSlotKind,
    pub anchor: Rect,
    pub text_buf: String,
    pub num_buf: String,
    pub error: Option<String>,
    pub just_opened: bool,
}

fn is_valid_timer_target(slide: &Slide, id: &str) -> bool {
    all_objects(slide)
        .into_iter()
        .any(|o| o.id == id && matches!(o.kind, ObjectKind::Timer { .. }))
}

fn is_valid_media_target(slide: &Slide, course: &Course, id: &str) -> bool {
    (id == BACKGROUND_AUDIO_ID && course.background_audio.is_some())
        || all_objects(slide)
            .into_iter()
            .any(|o| o.id == id && is_media_object(o))
}

fn is_valid_video_with_cues(slide: &Slide, id: &str) -> bool {
    slide
        .object(id)
        .is_some_and(|(o, _)| matches!(&o.kind, ObjectKind::Video { cues, .. } if !cues.is_empty()))
}

fn is_valid_marker_target(slide: &Slide, id: &str) -> bool {
    all_objects(slide)
        .into_iter()
        .any(|o| o.id == id && is_marker_object(o))
}

fn is_valid_object_or_group(slide: &Slide, id: &str) -> bool {
    slide.object(id).is_some() || slide.interactive_group(id).is_some()
}

fn make_span_at(
    desc: &str,
    byte_start: usize,
    needle: &str,
    kind: InlineSlotKind,
    missing: bool,
) -> Option<InlineSpan> {
    if needle.is_empty() {
        return None;
    }
    let byte_end = byte_start.checked_add(needle.len())?;
    if desc.get(byte_start..byte_end) != Some(needle) {
        return None;
    }
    let char_start = desc.get(..byte_start)?.chars().count();
    let char_end = char_start + needle.chars().count();
    Some(InlineSpan {
        slot_index: 0,
        kind,
        char_range: char_start..char_end,
        byte_range: byte_start..byte_end,
        missing,
        current_label: needle.to_owned(),
    })
}

fn span_after_prefix(
    desc: &str,
    range_start: usize,
    range_end: usize,
    prefix: &str,
    needle: &str,
    kind: InlineSlotKind,
    missing: bool,
) -> Option<InlineSpan> {
    let slice = desc.get(range_start..range_end)?;
    if !slice.starts_with(prefix) {
        return None;
    }
    let byte_start = range_start.checked_add(prefix.len())?;
    if byte_start.checked_add(needle.len())? > range_end {
        return None;
    }
    make_span_at(desc, byte_start, needle, kind, missing)
}

fn span_at_end_after(
    desc: &str,
    range_start: usize,
    range_end: usize,
    preceding_sep: &str,
    needle: &str,
    kind: InlineSlotKind,
    missing: bool,
) -> Option<InlineSpan> {
    if needle.is_empty() {
        return None;
    }
    let byte_start = range_end.checked_sub(needle.len())?;
    if byte_start < range_start {
        return None;
    }
    let sep_start = byte_start.checked_sub(preceding_sep.len())?;
    if sep_start < range_start || desc.get(sep_start..byte_start) != Some(preceding_sep) {
        return None;
    }
    make_span_at(desc, byte_start, needle, kind, missing)
}

fn push_span(spans: &mut Vec<InlineSpan>, span: Option<InlineSpan>) {
    if let Some(mut s) = span {
        s.slot_index = spans.len();
        spans.push(s);
    }
}

/// Where the action, the event and the condition stand inside a trigger's sentence (byte
/// ranges), without the words that join them.
struct SentenceParts {
    action: Range<usize>,
    event: Option<Range<usize>>,
    condition: Option<Range<usize>>,
}

fn sentence_parts(trigger: &Trigger, slide: &Slide, course: &Course, desc: &str) -> SentenceParts {
    let act_desc = describe_action_with_course(&trigger.action, slide, course);
    let evt_desc = describe_event(&trigger.when, slide);
    let act_end = if desc.starts_with(&act_desc) {
        act_desc.len()
    } else {
        desc.find(" when ").unwrap_or(desc.len())
    };
    let event = desc
        .get(act_end..)
        .and_then(|rest| rest.strip_prefix(" when "))
        .map(|after_when| {
            let start = act_end + " when ".len();
            let end = if after_when.starts_with(&evt_desc) {
                start + evt_desc.len()
            } else {
                after_when
                    .find(" if ")
                    .map_or(desc.len(), |rel| start + rel)
            };
            start..end
        });
    let condition = event.as_ref().and_then(|event| {
        desc.get(event.end..)?.strip_prefix(" if ")?;
        Some(event.end + " if ".len()..desc.len())
    });
    SentenceParts {
        action: 0..act_end,
        event,
        condition,
    }
}

/// Extract clickable inline value spans from `desc` for `trigger`.
#[must_use]
pub fn extract_inline_spans(
    trigger: &Trigger,
    slide: &Slide,
    course: &Course,
    desc: &str,
) -> Vec<InlineSpan> {
    let mut spans = Vec::new();

    let parts = sentence_parts(trigger, slide, course, desc);
    let act_end = parts.action.end;
    let evt_range = parts.event.map(|range| (range.start, range.end));

    match &trigger.action {
        Action::ChangeState { object, state } => {
            let obj_str = target_display_name(slide, object);
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Set ",
                    &obj_str,
                    InlineSlotKind::ActionObject,
                    !is_valid_object_or_group(slide, object),
                ),
            );
            let state_missing = !available_states_for_target(slide, object)
                .iter()
                .any(|s| s == state);
            push_span(
                &mut spans,
                span_at_end_after(
                    desc,
                    0,
                    act_end,
                    " state to ",
                    &crate::states::state_label(state),
                    InlineSlotKind::ActionState,
                    state_missing,
                ),
            );
        }
        Action::PlayMedia { object } => {
            let name = media_object_name(slide, object);
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Play media ",
                    &name,
                    InlineSlotKind::ActionObject,
                    !is_valid_media_target(slide, course, object),
                ),
            );
        }
        Action::PauseMedia { object } => {
            let name = media_object_name(slide, object);
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Pause media ",
                    &name,
                    InlineSlotKind::ActionObject,
                    !is_valid_media_target(slide, course, object),
                ),
            );
        }
        Action::ToggleMedia { object } => {
            let name = media_object_name(slide, object);
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Play/pause media ",
                    &name,
                    InlineSlotKind::ActionObject,
                    !is_valid_media_target(slide, course, object),
                ),
            );
        }
        Action::StopMedia { object } => {
            let name = media_object_name(slide, object);
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Stop media ",
                    &name,
                    InlineSlotKind::ActionObject,
                    !is_valid_media_target(slide, course, object),
                ),
            );
        }
        Action::MoveOnPath { object, .. } => {
            let name = object_name(slide, object);
            let missing = !slide
                .object(object)
                .is_some_and(|(o, _)| !o.motion_paths.is_empty());
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Move ",
                    &name,
                    InlineSlotKind::ActionObject,
                    missing,
                ),
            );
        }
        Action::MoveToStart { object, .. } => {
            let name = object_name(slide, object);
            let tmpl = crate::tl!("Move {object} back to start");
            let span = tmpl.split_once("{object}").and_then(|(prefix, _)| {
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    prefix,
                    &name,
                    InlineSlotKind::ActionObject,
                    slide.object(object).is_none(),
                )
            });
            push_span(&mut spans, span);
        }
        Action::Emphasize { object, .. } => {
            let name = object_name(slide, object);
            let missing = slide
                .object(object)
                .is_none_or(|(o, _)| matches!(o.kind, ObjectKind::Spotlight { .. }));
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Emphasize ",
                    &name,
                    InlineSlotKind::ActionObject,
                    missing,
                ),
            );
        }
        Action::StartTimer { timer } => {
            let name = object_name(slide, timer);
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Start timer ",
                    &name,
                    InlineSlotKind::ActionObject,
                    !is_valid_timer_target(slide, timer),
                ),
            );
        }
        Action::PauseTimer { timer } => {
            let name = object_name(slide, timer);
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Pause timer ",
                    &name,
                    InlineSlotKind::ActionObject,
                    !is_valid_timer_target(slide, timer),
                ),
            );
        }
        Action::ResetTimer { timer } => {
            let name = object_name(slide, timer);
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Reset timer ",
                    &name,
                    InlineSlotKind::ActionObject,
                    !is_valid_timer_target(slide, timer),
                ),
            );
        }
        Action::ShowLayer { layer } => {
            let name = layer_name(slide, layer);
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Show layer ",
                    &name,
                    InlineSlotKind::ActionLayer,
                    slide.layer(layer).is_none(),
                ),
            );
        }
        Action::HideLayer { layer } => match layer {
            Some(l) => {
                let name = layer_name(slide, l);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        0,
                        act_end,
                        "Hide layer ",
                        &name,
                        InlineSlotKind::ActionLayer,
                        slide.layer(l).is_none(),
                    ),
                );
            }
            None => {
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        0,
                        act_end,
                        "Hide ",
                        "this layer",
                        InlineSlotKind::ActionLayer,
                        false,
                    ),
                );
            }
        },
        Action::PauseTimeline { timeline } | Action::ResumeTimeline { timeline } => {
            let verb = if matches!(trigger.action, Action::PauseTimeline { .. }) {
                "Pause "
            } else {
                "Resume "
            };
            match timeline {
                Some(TimelineTarget::Layer(l)) => {
                    let name = layer_name(slide, l);
                    let prefix = format!("{verb}timeline of layer ");
                    push_span(
                        &mut spans,
                        span_after_prefix(
                            desc,
                            0,
                            act_end,
                            &prefix,
                            &name,
                            InlineSlotKind::ActionLayer,
                            slide.layer(l).is_none(),
                        ),
                    );
                }
                Some(TimelineTarget::Slide) => {
                    push_span(
                        &mut spans,
                        span_after_prefix(
                            desc,
                            0,
                            act_end,
                            verb,
                            "slide timeline",
                            InlineSlotKind::ActionLayer,
                            false,
                        ),
                    );
                }
                None => {
                    push_span(
                        &mut spans,
                        span_after_prefix(
                            desc,
                            0,
                            act_end,
                            verb,
                            "timeline",
                            InlineSlotKind::ActionLayer,
                            false,
                        ),
                    );
                }
            }
        }
        Action::JumpToSlide { target } => match target {
            SlideTarget::Next => push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Jump to ",
                    "next slide",
                    InlineSlotKind::ActionSlide,
                    false,
                ),
            ),
            SlideTarget::Previous => push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Jump to ",
                    "previous slide",
                    InlineSlotKind::ActionSlide,
                    false,
                ),
            ),
            SlideTarget::LastVisited => push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Jump to ",
                    "last visited slide",
                    InlineSlotKind::ActionSlide,
                    false,
                ),
            ),
            SlideTarget::Id(sid) => {
                let name = slide_title_or_id(course, sid);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        0,
                        act_end,
                        "Jump to slide ",
                        &name,
                        InlineSlotKind::ActionSlide,
                        course.play_slide(sid).is_none(),
                    ),
                );
            }
            SlideTarget::Scene(sid) => {
                let name = scene_title_or_id(course, sid);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        0,
                        act_end,
                        "Jump to scene ",
                        &name,
                        InlineSlotKind::ActionSlide,
                        !course.scenes.iter().any(|s| s.id == *sid),
                    ),
                );
            }
        },
        Action::LightboxSlide { slide: target } => {
            let name = slide_title_or_id(course, target);
            let missing = target == &slide.id || course.play_slide(target).is_none();
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    "Show slide ",
                    &name,
                    InlineSlotKind::ActionSlide,
                    missing,
                ),
            );
        }
        Action::SetVariable {
            variable,
            op,
            value,
        } => {
            let var_prefix = if *op == VarOp::Toggle {
                "Toggle "
            } else {
                "Set "
            };
            push_span(
                &mut spans,
                span_after_prefix(
                    desc,
                    0,
                    act_end,
                    var_prefix,
                    variable,
                    InlineSlotKind::ActionVariable,
                    course.variable(variable).is_none(),
                ),
            );
            if *op != VarOp::Toggle {
                let op_sep = match op {
                    VarOp::Assign => " = ",
                    VarOp::Add => " + ",
                    VarOp::Subtract => " - ",
                    VarOp::Multiply => " * ",
                    VarOp::Divide => " / ",
                    VarOp::Toggle => "",
                };
                let val_str = match value {
                    Some(ValueSource::Constant(v)) => Some(describe_value(v)),
                    None if *op != VarOp::Assign => Some("1".to_owned()),
                    _ => None,
                };
                if let Some(vs) = val_str {
                    let sep_start = var_prefix.len() + variable.len();
                    let val_start = sep_start + op_sep.len();
                    if desc.get(sep_start..val_start) == Some(op_sep)
                        && val_start
                            .checked_add(vs.len())
                            .is_some_and(|e| e <= act_end)
                    {
                        push_span(
                            &mut spans,
                            make_span_at(desc, val_start, &vs, InlineSlotKind::ActionValue, false),
                        );
                    }
                }
            }
        }
        _ => {}
    }

    if let Some((evt_start, evt_end)) = evt_range {
        match &trigger.when {
            Event::Click { object } => {
                let name = target_display_name(slide, object);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "the user clicks ",
                        &name,
                        InlineSlotKind::EventObject,
                        !is_valid_object_or_group(slide, object),
                    ),
                );
            }
            Event::DoubleClick { object } => {
                let name = target_display_name(slide, object);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "the user double-clicks ",
                        &name,
                        InlineSlotKind::EventObject,
                        !is_valid_object_or_group(slide, object),
                    ),
                );
            }
            Event::ClickOutside { object } => {
                let name = target_display_name(slide, object);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "the user clicks outside of ",
                        &name,
                        InlineSlotKind::EventObject,
                        !is_valid_object_or_group(slide, object),
                    ),
                );
            }
            Event::HoverStart { object, .. } => {
                let name = target_display_name(slide, object);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "the user hovers over ",
                        &name,
                        InlineSlotKind::EventObject,
                        !is_valid_object_or_group(slide, object),
                    ),
                );
            }
            Event::HoverEnd { object } => {
                let name = target_display_name(slide, object);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "the user stops hovering over ",
                        &name,
                        InlineSlotKind::EventObject,
                        !is_valid_object_or_group(slide, object),
                    ),
                );
            }
            Event::StateChanges { object, to } => {
                let name = target_display_name(slide, object);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "",
                        &name,
                        InlineSlotKind::EventObject,
                        !is_valid_object_or_group(slide, object),
                    ),
                );
                if let Some(st) = to {
                    let state_missing = !available_states_for_state_change_event(slide, object)
                        .iter()
                        .any(|s| s == st);
                    push_span(
                        &mut spans,
                        span_at_end_after(
                            desc,
                            evt_start,
                            evt_end,
                            " state changes to ",
                            &crate::states::state_label(st),
                            InlineSlotKind::EventState,
                            state_missing,
                        ),
                    );
                }
            }
            Event::MediaEnds { object } => {
                let name = media_object_name(slide, object);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "media ends on ",
                        &name,
                        InlineSlotKind::EventObject,
                        !is_valid_media_target(slide, course, object),
                    ),
                );
            }
            Event::CueReached { object, .. } => {
                let name = object_name(slide, object);
                push_span(
                    &mut spans,
                    span_at_end_after(
                        desc,
                        evt_start,
                        evt_end,
                        " is reached on ",
                        &name,
                        InlineSlotKind::EventObject,
                        !is_valid_video_with_cues(slide, object),
                    ),
                );
            }
            Event::KeyPressed {
                object: Some(obj), ..
            } => {
                let name = target_display_name(slide, obj);
                push_span(
                    &mut spans,
                    span_at_end_after(
                        desc,
                        evt_start,
                        evt_end,
                        "' on ",
                        &name,
                        InlineSlotKind::EventObject,
                        !is_valid_object_or_group(slide, obj),
                    ),
                );
            }
            Event::DroppedOn { object, target } => {
                let obj_name = object_name(slide, object);
                let obj_missing = slide.object(object).is_none_or(|(o, _)| o.drag.is_none());
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "",
                        &obj_name,
                        InlineSlotKind::EventObject,
                        obj_missing,
                    ),
                );
                let tgt_name = object_name(slide, target);
                push_span(
                    &mut spans,
                    span_at_end_after(
                        desc,
                        evt_start,
                        evt_end,
                        " is dropped on ",
                        &tgt_name,
                        InlineSlotKind::EventSecondObject,
                        slide.object(target).is_none(),
                    ),
                );
            }
            Event::ObjectsIntersect { a, b } => {
                let a_name = object_name(slide, a);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "",
                        &a_name,
                        InlineSlotKind::EventObject,
                        slide.object(a).is_none(),
                    ),
                );
                let b_name = object_name(slide, b);
                push_span(
                    &mut spans,
                    span_at_end_after(
                        desc,
                        evt_start,
                        evt_end,
                        " intersects ",
                        &b_name,
                        InlineSlotKind::EventSecondObject,
                        slide.object(b).is_none(),
                    ),
                );
            }
            Event::ObjectsStopIntersecting { a, b } => {
                let a_name = object_name(slide, a);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "",
                        &a_name,
                        InlineSlotKind::EventObject,
                        slide.object(a).is_none(),
                    ),
                );
                let b_name = object_name(slide, b);
                push_span(
                    &mut spans,
                    span_at_end_after(
                        desc,
                        evt_start,
                        evt_end,
                        " stops intersecting ",
                        &b_name,
                        InlineSlotKind::EventSecondObject,
                        slide.object(b).is_none(),
                    ),
                );
            }
            Event::AnimationCompletes { object, .. } => {
                let name = object_name(slide, object);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "",
                        &name,
                        InlineSlotKind::EventObject,
                        slide.object(object).is_none(),
                    ),
                );
            }
            Event::MarkerOpened { object } | Event::MarkerClosed { object } => {
                let name = object_name(slide, object);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "",
                        &name,
                        InlineSlotKind::EventObject,
                        !is_valid_marker_target(slide, object),
                    ),
                );
            }
            Event::TimerEnds { timer } => {
                let name = object_name(slide, timer);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "timer ",
                        &name,
                        InlineSlotKind::EventObject,
                        !is_valid_timer_target(slide, timer),
                    ),
                );
            }
            Event::TimelineStarts { layer } => match layer {
                Some(l) => {
                    let name = layer_name(slide, l);
                    push_span(
                        &mut spans,
                        span_after_prefix(
                            desc,
                            evt_start,
                            evt_end,
                            "timeline starts on layer ",
                            &name,
                            InlineSlotKind::EventLayer,
                            slide.layer(l).is_none(),
                        ),
                    );
                }
                None => push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "the ",
                        "timeline",
                        InlineSlotKind::EventLayer,
                        false,
                    ),
                ),
            },
            Event::TimelineEnds { layer } => match layer {
                Some(l) => {
                    let name = layer_name(slide, l);
                    push_span(
                        &mut spans,
                        span_after_prefix(
                            desc,
                            evt_start,
                            evt_end,
                            "timeline ends on layer ",
                            &name,
                            InlineSlotKind::EventLayer,
                            slide.layer(l).is_none(),
                        ),
                    );
                }
                None => push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "the ",
                        "timeline",
                        InlineSlotKind::EventLayer,
                        false,
                    ),
                ),
            },
            Event::TimelineReaches { layer, .. } => match layer {
                Some(l) => {
                    let name = layer_name(slide, l);
                    push_span(
                        &mut spans,
                        span_at_end_after(
                            desc,
                            evt_start,
                            evt_end,
                            " on layer ",
                            &name,
                            InlineSlotKind::EventLayer,
                            slide.layer(l).is_none(),
                        ),
                    );
                }
                None => push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "",
                        "timeline",
                        InlineSlotKind::EventLayer,
                        false,
                    ),
                ),
            },
            Event::VariableChanges { variable } => {
                let missing = course.variable(variable).is_none()
                    && coursecraft_course::builtin_variable_kind(variable).is_none()
                    && !slide_timer_remaining_vars(slide)
                        .iter()
                        .any(|v| v == variable);
                push_span(
                    &mut spans,
                    span_after_prefix(
                        desc,
                        evt_start,
                        evt_end,
                        "",
                        variable,
                        InlineSlotKind::EventVariable,
                        missing,
                    ),
                );
            }
            _ => {}
        }
    }

    spans
}

/// How far the event and condition lines stand in from the action.
const SUB_LINE_INDENT: f32 = coursecraft_render::SPACE_LG;
/// Room between the action, event and condition lines.
const LINE_GAP: f32 = 1.0;

/// One of a trigger's lines: its laid out text and the clickable spans in it.
struct DescriptionLine {
    galley: std::sync::Arc<egui::Galley>,
    offset: egui::Vec2,
    /// Index into [`TriggerDescription::spans`] and the characters of `galley` it covers.
    tokens: Vec<(usize, Range<usize>)>,
}

/// A trigger's sentence laid out for a row: the action on top, "When ..." below it, then
/// "If ..." when it has a condition. Every line wraps; nothing is cut.
pub(crate) struct TriggerDescription {
    lines: Vec<DescriptionLine>,
    spans: Vec<InlineSpan>,
    height: f32,
}

impl TriggerDescription {
    pub(crate) fn height(&self) -> f32 {
        self.height
    }

    /// The height of the first line of text, for what stands beside it.
    pub(crate) fn first_line_height(&self) -> f32 {
        self.lines
            .first()
            .and_then(|line| line.galley.rows.first())
            .map_or(0.0, |row| row.size.y)
    }
}

/// Lay out `trig`'s sentence `desc` in lines at most `width` wide.
pub(crate) fn layout_trigger_description(
    ui: &Ui,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    desc: &str,
    width: f32,
    p: &coursecraft_render::Palette,
) -> TriggerDescription {
    let spans = extract_inline_spans(trig, slide, course, desc);
    let parts = sentence_parts(trig, slide, course, desc);
    let strong = if trig.disabled {
        p.text_tertiary
    } else {
        ui.visuals().strong_text_color()
    };
    let secondary = if trig.disabled {
        p.text_tertiary
    } else {
        p.text_secondary
    };
    let around = |template: &'static str, name: &str| -> (&'static str, &'static str) {
        template.split_once(name).unwrap_or((template, ""))
    };
    let mut sources = vec![(parts.action, ("", ""), strong, 0.0)];
    if let Some(event) = parts.event {
        sources.push((
            event,
            around(crate::tl!("When {event}"), "{event}"),
            secondary,
            SUB_LINE_INDENT,
        ));
    }
    if let Some(condition) = parts.condition {
        sources.push((
            condition,
            around(crate::tl!("If {condition}"), "{condition}"),
            secondary,
            SUB_LINE_INDENT,
        ));
    }

    let font_id = egui::TextStyle::Body.resolve(ui.style());
    let mut lines = Vec::with_capacity(sources.len());
    let mut y = 0.0;
    for (range, (before, after), color, indent) in sources {
        let plain = TextFormat {
            font_id: font_id.clone(),
            color,
            ..Default::default()
        };
        let mut job = LayoutJob {
            wrap: TextWrapping {
                max_width: (width - indent).max(24.0),
                ..Default::default()
            },
            ..Default::default()
        };
        let mut chars = before.chars().count();
        job.append(before, 0.0, plain.clone());
        let mut tokens = Vec::new();
        let mut cursor = range.start;
        for (index, span) in spans.iter().enumerate() {
            if span.byte_range.start < cursor || span.byte_range.end > range.end {
                continue;
            }
            let (Some(between), Some(token)) = (
                desc.get(cursor..span.byte_range.start),
                desc.get(span.byte_range.clone()),
            ) else {
                continue;
            };
            job.append(between, 0.0, plain.clone());
            chars += between.chars().count();
            let color = if span.missing {
                p.danger
            } else if trig.disabled {
                p.text_secondary
            } else {
                p.accent_text
            };
            let underline = if span.missing {
                p.danger
            } else {
                color.gamma_multiply(0.55)
            };
            job.append(
                token,
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color,
                    underline: Stroke::new(1.0, underline),
                    ..Default::default()
                },
            );
            let count = token.chars().count();
            tokens.push((index, chars..chars + count));
            chars += count;
            cursor = span.byte_range.end;
        }
        job.append(
            desc.get(cursor..range.end).unwrap_or_default(),
            0.0,
            plain.clone(),
        );
        job.append(after, 0.0, plain);
        let galley = ui.fonts_mut(|f| f.layout_job(job));
        let height = galley.size().y;
        lines.push(DescriptionLine {
            galley,
            offset: egui::vec2(indent, y),
            tokens,
        });
        y += height + LINE_GAP;
    }
    TriggerDescription {
        lines,
        spans,
        height: (y - LINE_GAP).max(0.0),
    }
}

/// The rects, relative to the galley, of the characters `range`: one for each row of text a
/// wrapped token runs over.
fn token_rects(galley: &egui::Galley, range: &Range<usize>) -> Vec<Rect> {
    let mut rects = Vec::new();
    let mut row_start = 0usize;
    for row in &galley.rows {
        let row_end = row_start + row.glyphs.len();
        let from = range.start.max(row_start);
        let to = range.end.min(row_end);
        if from < to {
            let glyphs = row.glyphs.get(from - row_start..to - row_start);
            let (left, right) = glyphs
                .unwrap_or_default()
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(left, right), g| {
                    (left.min(g.pos.x), right.max(g.pos.x + g.advance_width))
                });
            if right - left >= 1.0 {
                rects.push(Rect::from_min_max(
                    Pos2::new(row.pos.x + left, row.pos.y),
                    Pos2::new(row.pos.x + right, row.pos.y + row.size.y),
                ));
            }
        }
        row_start = row_end + usize::from(row.ends_with_newline);
    }
    rects
}

/// Paint `layout` with its top left corner at `origin` and handle clicks on its values: a click
/// opens the inline picker (Shift and Ctrl clicks go to the row, for multi-select) and a double
/// click the trigger editor.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_trigger_description(
    ui: &Ui,
    layout: &TriggerDescription,
    origin: Pos2,
    triggers_state: &mut TriggersState,
    owner_key: &str,
    revision: u64,
    idx: usize,
    trig: &Trigger,
    form_open: bool,
    drag_moved_now: bool,
    p: &coursecraft_render::Palette,
    open_editor_for_row: &mut bool,
) {
    let no_mod_keys = ui.input(|i| !i.modifiers.shift && !i.modifiers.command);
    for line in &layout.lines {
        let line_origin = origin + line.offset;
        ui.painter()
            .galley(line_origin, line.galley.clone(), p.text_secondary);
        for (index, chars) in &line.tokens {
            let Some(span) = layout.spans.get(*index) else {
                continue;
            };
            let rects: Vec<Rect> = token_rects(&line.galley, chars)
                .into_iter()
                .map(|rect| rect.translate(line_origin.to_vec2()))
                .collect();
            let Some(first) = rects.first().copied() else {
                continue;
            };
            triggers_state
                .inline_token_rects
                .insert((idx, span.slot_index), first);
            if !no_mod_keys {
                continue;
            }

            let token_id = ui.scope_id().with(("inline_tok", idx, span.slot_index));
            let mut token_resp = ui.interact(first, token_id, Sense::click());
            for (part, rect) in rects.iter().enumerate().skip(1) {
                token_resp |= ui.interact(*rect, token_id.with(part), Sense::click());
            }
            let token_resp = token_resp.on_hover_cursor(CursorIcon::PointingHand);

            if token_resp.hovered() {
                let stroke_color = if span.missing { p.danger } else { p.accent };
                for rect in &rects {
                    ui.painter().line_segment(
                        [
                            Pos2::new(rect.min.x, rect.max.y - 1.0),
                            Pos2::new(rect.max.x, rect.max.y - 1.0),
                        ],
                        Stroke::new(1.5, stroke_color),
                    );
                }
            }
            if span.missing {
                token_resp
                    .clone()
                    .on_hover_text(crate::tl!("Missing target — click to choose a valid one"));
            }

            if token_resp.double_clicked() {
                triggers_state.inline_picker = None;
                *open_editor_for_row = true;
            } else if token_resp.clicked() && !form_open && !drag_moved_now {
                triggers_state.list_focused = true;
                triggers_state.selected_rows.clear();
                triggers_state.selected_rows.insert(idx);
                triggers_state.selection_anchor = Some(idx);
                triggers_state.selection_cursor = Some(idx);

                let (text_buf, num_buf) = initial_value_buffers(trig);
                triggers_state.inline_picker = Some(InlinePickerState {
                    owner_key: owner_key.to_owned(),
                    opened_revision: revision,
                    trigger_index: idx,
                    slot: span.kind,
                    anchor: first,
                    text_buf,
                    num_buf,
                    error: None,
                    just_opened: true,
                });
            }
        }
    }
}

fn initial_value_buffers(trig: &Trigger) -> (String, String) {
    if let Action::SetVariable {
        value: Some(ValueSource::Constant(v)),
        ..
    } = &trig.action
    {
        match v {
            Value::Text(t) => return (t.clone(), String::new()),
            Value::Number(n) => {
                let s = if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                };
                return (String::new(), s);
            }
            Value::Bool(_) => {}
        }
    }
    (String::new(), "1".to_owned())
}

/// Draw the anchored inline picker popup if open, and dispatch `trigger.update`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_inline_picker(
    ctx: &egui::Context,
    triggers_state: &mut TriggersState,
    owner_key: &str,
    revision: u64,
    slide: &Slide,
    course: &Course,
    triggers: &[Trigger],
    selected_layer: Option<&str>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let Some(mut picker) = triggers_state.inline_picker.take() else {
        return;
    };
    if picker.owner_key != owner_key
        || picker.opened_revision != revision
        || picker.trigger_index >= triggers.len()
    {
        return;
    }
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        return;
    }

    let trig = &triggers[picker.trigger_index];
    let p = coursecraft_render::palette(ctx);
    let frame = Frame::new()
        .fill(p.raised)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(coursecraft_render::RADIUS_MD as u8))
        .inner_margin(Margin::same(coursecraft_render::SPACE_SM as i8))
        .shadow(ctx.global_style().visuals.popup_shadow);

    let max_h = (ctx.content_rect().height() * 0.5).clamp(160.0, 320.0);
    let mut updated_trigger: Option<Trigger> = None;
    let mut close_picker = false;

    let screen = ctx.content_rect();
    let space_below = screen.max.y - picker.anchor.max.y;
    let space_above = picker.anchor.min.y - screen.min.y;
    let open_above = space_below < max_h.min(220.0) && space_above > space_below;
    let (pivot, fixed_pos) = if open_above {
        (
            egui::Align2::LEFT_BOTTOM,
            picker.anchor.left_top() - egui::vec2(0.0, 2.0),
        )
    } else {
        (
            egui::Align2::LEFT_TOP,
            picker.anchor.left_bottom() + egui::vec2(0.0, 2.0),
        )
    };

    if picker.just_opened {
        ctx.request_repaint();
    }
    let area_id = Id::NULL.with(("trigger_inline_picker", picker.trigger_index, picker.slot));
    let scroll_salt = (
        "trigger_inline_picker_scroll",
        picker.trigger_index,
        picker.slot,
    );

    let area_resp = egui::Area::new(area_id)
        .order(Order::Foreground)
        .pivot(pivot)
        .fixed_pos(fixed_pos)
        .constrain(true)
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_min_width(200.0);
                ui.set_max_width(340.0);
                if picker.slot == InlineSlotKind::ActionValue {
                    render_picker_contents(
                        ui,
                        &mut picker,
                        trig,
                        slide,
                        course,
                        selected_layer,
                        &p,
                        &mut updated_trigger,
                        &mut close_picker,
                    );
                } else {
                    ScrollArea::vertical()
                        .id_salt(scroll_salt)
                        .max_height(max_h)
                        .show(ui, |ui| {
                            render_picker_contents(
                                ui,
                                &mut picker,
                                trig,
                                slide,
                                course,
                                selected_layer,
                                &p,
                                &mut updated_trigger,
                                &mut close_picker,
                            );
                        });
                }
            });
        });

    if let Some(updated) = updated_trigger {
        actions.push((
            "trigger.update",
            trigger_params(
                &slide.id,
                selected_layer,
                &updated,
                None,
                Some(picker.trigger_index),
            ),
        ));
        return;
    }
    if close_picker {
        return;
    }

    let clicked_outside = !picker.just_opened
        && ctx.input(|i| i.pointer.primary_pressed())
        && ctx.input(|i| i.pointer.interact_pos()).is_some_and(|pos| {
            !area_resp.response.rect.contains(pos) && !picker.anchor.contains(pos)
        });
    if clicked_outside {
        return;
    }

    picker.just_opened = false;
    triggers_state.inline_picker = Some(picker);
}

fn missing_header(ui: &mut Ui, label: &str, p: &coursecraft_render::Palette) {
    let msg = craft_i18n::fmt(crate::tl!("{name} (missing)"), &[("name", label)]);
    ui.label(coursecraft_render::small(msg).color(p.danger));
    ui.separator();
}

#[allow(clippy::too_many_arguments)]
fn render_picker_contents(
    ui: &mut Ui,
    picker: &mut InlinePickerState,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    selected_layer: Option<&str>,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
    close_picker: &mut bool,
) {
    match picker.slot {
        InlineSlotKind::ActionObject
        | InlineSlotKind::EventObject
        | InlineSlotKind::EventSecondObject => {
            render_object_picker(ui, picker.slot, trig, slide, course, p, updated_trigger);
        }
        InlineSlotKind::ActionState => {
            render_action_state_picker(ui, trig, slide, p, updated_trigger);
        }
        InlineSlotKind::EventState => {
            render_event_state_picker(ui, trig, slide, p, updated_trigger);
        }
        InlineSlotKind::ActionLayer => {
            render_action_layer_picker(ui, trig, slide, selected_layer, p, updated_trigger);
        }
        InlineSlotKind::EventLayer => {
            render_event_layer_picker(ui, trig, slide, p, updated_trigger);
        }
        InlineSlotKind::ActionSlide => {
            render_slide_picker(ui, trig, slide, course, p, updated_trigger);
        }
        InlineSlotKind::ActionVariable => {
            render_action_variable_picker(ui, trig, slide, course, p, updated_trigger);
        }
        InlineSlotKind::EventVariable => {
            render_event_variable_picker(ui, trig, slide, course, p, updated_trigger);
        }
        InlineSlotKind::ActionValue => {
            render_value_picker(
                ui,
                picker,
                trig,
                slide,
                course,
                p,
                updated_trigger,
                close_picker,
            );
        }
    }
}

fn render_action_state_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    if let Action::ChangeState { object, state } = &trig.action {
        let states = available_states_for_target(slide, object);
        if !states.iter().any(|s| s == state) {
            missing_header(ui, &crate::states::state_label(state), p);
        }
        for s in states {
            if ui
                .selectable_label(*state == s, crate::states::state_label(&s))
                .clicked()
            {
                let mut next = trig.clone();
                next.action = Action::ChangeState {
                    object: object.clone(),
                    state: s,
                };
                *updated_trigger = Some(next);
            }
        }
    }
}

fn render_event_state_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    if let Event::StateChanges { object, to } = &trig.when {
        let states = available_states_for_state_change_event(slide, object);
        if let Some(st) = to
            && !states.iter().any(|s| s == st)
        {
            missing_header(ui, &crate::states::state_label(st), p);
        }
        if ui
            .selectable_label(to.is_none(), crate::tl!("Any state"))
            .clicked()
        {
            let mut next = trig.clone();
            next.when = Event::StateChanges {
                object: object.clone(),
                to: None,
            };
            *updated_trigger = Some(next);
        }
        for s in states {
            if ui
                .selectable_label(
                    to.as_deref() == Some(s.as_str()),
                    crate::states::state_label(&s),
                )
                .clicked()
            {
                let mut next = trig.clone();
                next.when = Event::StateChanges {
                    object: object.clone(),
                    to: Some(s),
                };
                *updated_trigger = Some(next);
            }
        }
    }
}

fn resolve_known_var_kind(var_name: &str, slide: &Slide, course: &Course) -> Option<ValueKind> {
    coursecraft_course::builtin_variable_kind(var_name)
        .or_else(|| {
            slide_timer_remaining_vars(slide)
                .iter()
                .any(|v| v == var_name)
                .then_some(ValueKind::Number)
        })
        .or_else(|| course.variable(var_name).map(|v| v.value.kind()))
}

fn is_set_var_compatible(
    op: VarOp,
    value: Option<&ValueSource>,
    target_kind: ValueKind,
    slide: &Slide,
    course: &Course,
) -> bool {
    match op {
        VarOp::Toggle => target_kind == ValueKind::Bool,
        VarOp::Assign => match value {
            Some(ValueSource::Constant(v)) => v.kind() == target_kind,
            Some(ValueSource::Variable { variable: src }) => {
                resolve_known_var_kind(src, slide, course) == Some(target_kind)
            }
            Some(ValueSource::Random { .. }) => target_kind == ValueKind::Number,
            None => false,
        },
        VarOp::Add | VarOp::Subtract | VarOp::Multiply | VarOp::Divide => {
            if target_kind != ValueKind::Number {
                return false;
            }
            match value {
                Some(ValueSource::Constant(Value::Number(n))) => {
                    n.is_finite() && (op != VarOp::Divide || *n != 0.0)
                }
                Some(ValueSource::Variable { variable: src }) => {
                    resolve_known_var_kind(src, slide, course) == Some(ValueKind::Number)
                }
                Some(ValueSource::Random { .. }) => true,
                _ => false,
            }
        }
    }
}

fn render_action_variable_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    if let Action::SetVariable {
        variable,
        op,
        value,
    } = &trig.action
    {
        if course.variable(variable).is_none() {
            missing_header(ui, variable, p);
        }
        if course.variables.is_empty() {
            ui.label(
                coursecraft_render::small(crate::tl!("No variables defined"))
                    .color(p.text_secondary),
            );
        }
        for v in &course.variables {
            if ui.selectable_label(*variable == v.name, &v.name).clicked() {
                let new_kind = v.value.kind();
                let mut next = trig.clone();
                let (next_op, next_val) =
                    if is_set_var_compatible(*op, value.as_ref(), new_kind, slide, course) {
                        (*op, value.clone())
                    } else {
                        let coerced = match new_kind {
                            ValueKind::Bool => Value::Bool(false),
                            ValueKind::Number => Value::Number(0.0),
                            ValueKind::Text => Value::Text(String::new()),
                        };
                        (VarOp::Assign, Some(ValueSource::Constant(coerced)))
                    };
                next.action = Action::SetVariable {
                    variable: v.name.clone(),
                    op: next_op,
                    value: next_val,
                };
                *updated_trigger = Some(next);
            }
        }
    }
}

fn render_event_variable_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    if let Event::VariableChanges { variable } = &trig.when {
        let timer_vars = slide_timer_remaining_vars(slide);
        let exists = course.variable(variable).is_some()
            || coursecraft_course::builtin_variable_kind(variable).is_some()
            || timer_vars.iter().any(|v| v == variable);
        if !exists {
            missing_header(ui, variable, p);
        }
        for v in &course.variables {
            if ui.selectable_label(*variable == v.name, &v.name).clicked() {
                let mut next = trig.clone();
                next.when = Event::VariableChanges {
                    variable: v.name.clone(),
                };
                *updated_trigger = Some(next);
            }
        }
        for tv in &timer_vars {
            if ui.selectable_label(variable == tv, tv).clicked() {
                let mut next = trig.clone();
                next.when = Event::VariableChanges {
                    variable: tv.clone(),
                };
                *updated_trigger = Some(next);
            }
        }
        for b in BUILTINS {
            let b_name = b.name();
            if ui.selectable_label(variable == b_name, b_name).clicked() {
                let mut next = trig.clone();
                next.when = Event::VariableChanges {
                    variable: b_name.to_owned(),
                };
                *updated_trigger = Some(next);
            }
        }
    }
}

/// Which of a slide's objects a picker offers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ObjectFilter {
    AllWithGroups,
    ObjectsOnly,
    EmphasizeTargets,
    WithMotionPathsOnly,
    MediaWithBackground,
    VideoWithCuesOnly,
    MarkerOnly,
    TimerOnly,
    DraggableOnly,
}

/// The objects (and groups) `filter` lets through, as `(id, label)`.
pub(crate) fn collect_object_choices(
    slide: &Slide,
    course: &Course,
    filter: ObjectFilter,
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    match filter {
        ObjectFilter::AllWithGroups => {
            for obj in all_objects(slide) {
                out.push((obj.id.clone(), object_label(slide, &obj.id)));
            }
            for grp in all_interactive_groups(slide) {
                out.push((grp.id.clone(), object_label(slide, &grp.id)));
            }
        }
        ObjectFilter::ObjectsOnly => {
            for obj in all_objects(slide) {
                out.push((obj.id.clone(), object_label(slide, &obj.id)));
            }
        }
        ObjectFilter::EmphasizeTargets => {
            for obj in all_objects(slide) {
                if !matches!(obj.kind, ObjectKind::Spotlight { .. }) {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
        ObjectFilter::WithMotionPathsOnly => {
            for obj in all_objects(slide) {
                if !obj.motion_paths.is_empty() {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
        ObjectFilter::MediaWithBackground => {
            for obj in all_objects(slide) {
                if is_media_object(obj) {
                    out.push((obj.id.clone(), media_object_label(slide, &obj.id)));
                }
            }
            if course.background_audio.is_some() {
                out.push((
                    BACKGROUND_AUDIO_ID.to_owned(),
                    media_object_label(slide, BACKGROUND_AUDIO_ID),
                ));
            }
        }
        ObjectFilter::VideoWithCuesOnly => {
            for obj in all_objects(slide) {
                if matches!(&obj.kind, ObjectKind::Video { cues, .. } if !cues.is_empty()) {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
        ObjectFilter::MarkerOnly => {
            for obj in all_objects(slide) {
                if is_marker_object(obj) {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
        ObjectFilter::TimerOnly => {
            for obj in all_objects(slide) {
                if matches!(obj.kind, ObjectKind::Timer { .. }) {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
        ObjectFilter::DraggableOnly => {
            for obj in all_objects(slide) {
                if obj.drag.is_some() {
                    out.push((obj.id.clone(), object_label(slide, &obj.id)));
                }
            }
        }
    }
    out
}

fn render_object_picker(
    ui: &mut Ui,
    slot: InlineSlotKind,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    let (current_id, filter): (&str, ObjectFilter) = match slot {
        InlineSlotKind::ActionObject => match &trig.action {
            Action::ChangeState { object, .. } => (object, ObjectFilter::AllWithGroups),
            Action::PlayMedia { object }
            | Action::PauseMedia { object }
            | Action::ToggleMedia { object }
            | Action::StopMedia { object } => (object, ObjectFilter::MediaWithBackground),
            Action::MoveOnPath { object, .. } => (object, ObjectFilter::WithMotionPathsOnly),
            Action::MoveToStart { object, .. } => (object, ObjectFilter::ObjectsOnly),
            Action::Emphasize { object, .. } => (object, ObjectFilter::EmphasizeTargets),
            Action::StartTimer { timer }
            | Action::PauseTimer { timer }
            | Action::ResetTimer { timer } => (timer, ObjectFilter::TimerOnly),
            _ => return,
        },
        InlineSlotKind::EventObject => match &trig.when {
            Event::Click { object }
            | Event::DoubleClick { object }
            | Event::ClickOutside { object }
            | Event::HoverStart { object, .. }
            | Event::HoverEnd { object }
            | Event::StateChanges { object, .. } => (object, ObjectFilter::AllWithGroups),
            Event::KeyPressed {
                object: Some(obj), ..
            } => (obj, ObjectFilter::AllWithGroups),
            Event::MediaEnds { object } => (object, ObjectFilter::MediaWithBackground),
            Event::CueReached { object, .. } => (object, ObjectFilter::VideoWithCuesOnly),
            Event::DroppedOn { object, .. } => (object, ObjectFilter::DraggableOnly),
            Event::ObjectsIntersect { a, .. } | Event::ObjectsStopIntersecting { a, .. } => {
                (a, ObjectFilter::ObjectsOnly)
            }
            Event::AnimationCompletes { object, .. } => (object, ObjectFilter::ObjectsOnly),
            Event::MarkerOpened { object } | Event::MarkerClosed { object } => {
                (object, ObjectFilter::MarkerOnly)
            }
            Event::TimerEnds { timer } => (timer, ObjectFilter::TimerOnly),
            _ => return,
        },
        InlineSlotKind::EventSecondObject => match &trig.when {
            Event::DroppedOn { target, .. } => (target, ObjectFilter::ObjectsOnly),
            Event::ObjectsIntersect { b, .. } | Event::ObjectsStopIntersecting { b, .. } => {
                (b, ObjectFilter::ObjectsOnly)
            }
            _ => return,
        },
        _ => return,
    };

    let choices = match (slot, &trig.when) {
        (InlineSlotKind::EventSecondObject, Event::DroppedOn { object, .. }) => {
            let explicit: Vec<(String, String)> = slide
                .object(object)
                .and_then(|(o, _)| o.drag.as_ref())
                .map(|drag| {
                    drag.targets
                        .iter()
                        .filter(|tid| slide.object(tid).is_some())
                        .map(|tid| (tid.clone(), object_label(slide, tid)))
                        .collect()
                })
                .unwrap_or_default();
            if explicit.is_empty() {
                collect_object_choices(slide, course, filter)
            } else {
                explicit
            }
        }
        (
            InlineSlotKind::EventObject,
            Event::ObjectsIntersect { b, .. } | Event::ObjectsStopIntersecting { b, .. },
        ) => collect_object_choices(slide, course, filter)
            .into_iter()
            .filter(|(id, _)| id != b)
            .collect(),
        (
            InlineSlotKind::EventSecondObject,
            Event::ObjectsIntersect { a, .. } | Event::ObjectsStopIntersecting { a, .. },
        ) => collect_object_choices(slide, course, filter)
            .into_iter()
            .filter(|(id, _)| id != a)
            .collect(),
        _ => collect_object_choices(slide, course, filter),
    };
    if !choices.iter().any(|(id, _)| id == current_id) {
        let missing_label = if filter == ObjectFilter::MediaWithBackground {
            media_object_name(slide, current_id)
        } else {
            object_name(slide, current_id)
        };
        missing_header(ui, &missing_label, p);
    }
    if choices.is_empty() {
        ui.label(
            coursecraft_render::small(crate::tl!("No matching objects on this slide"))
                .color(p.text_secondary),
        );
        return;
    }

    for (id, label) in choices {
        if ui.selectable_label(current_id == id, &label).clicked() {
            let mut next = trig.clone();
            match slot {
                InlineSlotKind::ActionObject => match &mut next.action {
                    Action::ChangeState { object, state } => {
                        *object = id.clone();
                        if !available_states_for_target(slide, &id)
                            .iter()
                            .any(|s| s == state)
                        {
                            *state = "normal".to_owned();
                        }
                    }
                    Action::MoveOnPath { object, path } => {
                        *object = id.clone();
                        if let Some((obj, _)) = slide.object(&id)
                            && !obj.motion_paths.iter().any(|mp| mp.id == *path)
                            && let Some(first_path) = obj.motion_paths.first()
                        {
                            *path = first_path.id.clone();
                        }
                    }
                    Action::PlayMedia { object }
                    | Action::PauseMedia { object }
                    | Action::ToggleMedia { object }
                    | Action::StopMedia { object }
                    | Action::MoveToStart { object, .. }
                    | Action::Emphasize { object, .. } => *object = id,
                    Action::StartTimer { timer }
                    | Action::PauseTimer { timer }
                    | Action::ResetTimer { timer } => *timer = id,
                    _ => {}
                },
                InlineSlotKind::EventObject => match &mut next.when {
                    Event::Click { object }
                    | Event::DoubleClick { object }
                    | Event::ClickOutside { object }
                    | Event::HoverStart { object, .. }
                    | Event::HoverEnd { object }
                    | Event::MediaEnds { object }
                    | Event::MarkerOpened { object }
                    | Event::MarkerClosed { object } => *object = id,
                    Event::CueReached { object, cue } => {
                        *object = id.clone();
                        if let Some((obj, _)) = slide.object(&id)
                            && let ObjectKind::Video { cues, .. } = &obj.kind
                            && !cues.iter().any(|c| c.id == *cue)
                            && let Some(first_cue) = cues.first()
                        {
                            *cue = first_cue.id.clone();
                        }
                    }
                    Event::DroppedOn { object, target } => {
                        *object = id.clone();
                        if let Some((obj, _)) = slide.object(&id)
                            && let Some(drag) = &obj.drag
                            && !drag.targets.is_empty()
                            && !drag.targets.iter().any(|t| t == target)
                            && let Some(first_target) = drag.targets.first()
                        {
                            *target = first_target.clone();
                        }
                    }
                    Event::AnimationCompletes { object, path } => {
                        *object = id.clone();
                        if let Some(path_id) = path.as_deref() {
                            let has_path = slide.object(&id).is_some_and(|(o, _)| {
                                o.motion_paths.iter().any(|mp| mp.id == path_id)
                            });
                            if !has_path {
                                *path = slide.object(&id).and_then(|(o, _)| {
                                    o.motion_paths.first().map(|mp| mp.id.clone())
                                });
                            }
                        }
                    }
                    Event::StateChanges { object, to } => {
                        *object = id.clone();
                        if let Some(st) = to.as_deref()
                            && !available_states_for_state_change_event(slide, &id)
                                .iter()
                                .any(|s| s == st)
                        {
                            *to = None;
                        }
                    }
                    Event::KeyPressed { object, .. } => *object = Some(id),
                    Event::ObjectsIntersect { a, .. }
                    | Event::ObjectsStopIntersecting { a, .. } => *a = id,
                    Event::TimerEnds { timer } => *timer = id,
                    _ => {}
                },
                InlineSlotKind::EventSecondObject => match &mut next.when {
                    Event::DroppedOn { target, .. } => *target = id,
                    Event::ObjectsIntersect { b, .. }
                    | Event::ObjectsStopIntersecting { b, .. } => *b = id,
                    _ => {}
                },
                _ => {}
            }
            *updated_trigger = Some(next);
        }
    }
}

fn render_action_layer_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    selected_layer: Option<&str>,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    match &trig.action {
        Action::ShowLayer { layer } => {
            if slide.layer(layer).is_none() {
                missing_header(ui, &layer_name(slide, layer), p);
            }
            if slide.layers.is_empty() {
                ui.label(
                    coursecraft_render::small(crate::tl!("No layers on this slide"))
                        .color(p.text_secondary),
                );
            }
            for l in &slide.layers {
                if ui
                    .selectable_label(*layer == l.id, layer_name(slide, &l.id))
                    .clicked()
                {
                    let mut next = trig.clone();
                    next.action = Action::ShowLayer {
                        layer: l.id.clone(),
                    };
                    *updated_trigger = Some(next);
                }
            }
        }
        Action::HideLayer { layer } => {
            if let Some(l) = layer
                && slide.layer(l).is_none()
            {
                missing_header(ui, &layer_name(slide, l), p);
            }
            if selected_layer.is_some()
                && ui
                    .selectable_label(layer.is_none(), crate::tl!("This layer"))
                    .clicked()
            {
                let mut next = trig.clone();
                next.action = Action::HideLayer { layer: None };
                *updated_trigger = Some(next);
            }
            for l in &slide.layers {
                if ui
                    .selectable_label(
                        layer.as_deref() == Some(l.id.as_str()),
                        layer_name(slide, &l.id),
                    )
                    .clicked()
                {
                    let mut next = trig.clone();
                    next.action = Action::HideLayer {
                        layer: Some(l.id.clone()),
                    };
                    *updated_trigger = Some(next);
                }
            }
        }
        Action::PauseTimeline { timeline } | Action::ResumeTimeline { timeline } => {
            let is_pause = matches!(trig.action, Action::PauseTimeline { .. });
            if let Some(TimelineTarget::Layer(l)) = timeline
                && slide.layer(l).is_none()
            {
                missing_header(ui, &layer_name(slide, l), p);
            }
            if selected_layer.is_some()
                && ui
                    .selectable_label(timeline.is_none(), crate::tl!("This layer"))
                    .clicked()
            {
                let mut next = trig.clone();
                next.action = if is_pause {
                    Action::PauseTimeline { timeline: None }
                } else {
                    Action::ResumeTimeline { timeline: None }
                };
                *updated_trigger = Some(next);
            }
            let base_selected = if selected_layer.is_some() {
                matches!(timeline, Some(TimelineTarget::Slide))
            } else {
                matches!(timeline, None | Some(TimelineTarget::Slide))
            };
            if ui
                .selectable_label(base_selected, crate::tl!("Base slide"))
                .clicked()
            {
                let mut next = trig.clone();
                let t = Some(TimelineTarget::Slide);
                next.action = if is_pause {
                    Action::PauseTimeline { timeline: t }
                } else {
                    Action::ResumeTimeline { timeline: t }
                };
                *updated_trigger = Some(next);
            }
            for l in &slide.layers {
                let selected = matches!(timeline, Some(TimelineTarget::Layer(id)) if id == &l.id);
                if ui
                    .selectable_label(selected, layer_name(slide, &l.id))
                    .clicked()
                {
                    let mut next = trig.clone();
                    let t = Some(TimelineTarget::Layer(l.id.clone()));
                    next.action = if is_pause {
                        Action::PauseTimeline { timeline: t }
                    } else {
                        Action::ResumeTimeline { timeline: t }
                    };
                    *updated_trigger = Some(next);
                }
            }
        }
        _ => {}
    }
}

fn render_event_layer_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    let current_layer = match &trig.when {
        Event::TimelineStarts { layer }
        | Event::TimelineEnds { layer }
        | Event::TimelineReaches { layer, .. } => layer.as_deref(),
        _ => return,
    };
    if let Some(l) = current_layer
        && slide.layer(l).is_none()
    {
        missing_header(ui, &layer_name(slide, l), p);
    }
    if ui
        .selectable_label(current_layer.is_none(), crate::tl!("Base slide"))
        .clicked()
    {
        let mut next = trig.clone();
        match &mut next.when {
            Event::TimelineStarts { layer } | Event::TimelineEnds { layer } => *layer = None,
            Event::TimelineReaches { layer, cue, .. } => {
                *layer = None;
                if let Some(cid) = cue.as_deref()
                    && !slide.cue_points.iter().any(|c| c.id == cid)
                {
                    *cue = None;
                }
            }
            _ => {}
        }
        *updated_trigger = Some(next);
    }
    for l in &slide.layers {
        if ui
            .selectable_label(
                current_layer == Some(l.id.as_str()),
                layer_name(slide, &l.id),
            )
            .clicked()
        {
            let mut next = trig.clone();
            match &mut next.when {
                Event::TimelineStarts { layer } | Event::TimelineEnds { layer } => {
                    *layer = Some(l.id.clone());
                }
                Event::TimelineReaches { layer, cue, .. } => {
                    *layer = Some(l.id.clone());
                    if let Some(cid) = cue.as_deref()
                        && !l.cue_points.iter().any(|c| c.id == cid)
                    {
                        *cue = None;
                    }
                }
                _ => {}
            }
            *updated_trigger = Some(next);
        }
    }
}

fn render_slide_picker(
    ui: &mut Ui,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
) {
    match &trig.action {
        Action::JumpToSlide { target } => {
            match target {
                SlideTarget::Id(sid) if course.play_slide(sid).is_none() => {
                    missing_header(ui, &slide_title_or_id(course, sid), p);
                }
                SlideTarget::Scene(sid) if !course.scenes.iter().any(|s| s.id == *sid) => {
                    missing_header(ui, &scene_title_or_id(course, sid), p);
                }
                _ => {}
            }
            for (rel_target, label) in [
                (SlideTarget::Next, crate::tl!("Next slide")),
                (SlideTarget::Previous, crate::tl!("Previous slide")),
                (SlideTarget::LastVisited, crate::tl!("Last visited slide")),
            ] {
                if ui.selectable_label(*target == rel_target, label).clicked() {
                    let mut next = trig.clone();
                    next.action = Action::JumpToSlide { target: rel_target };
                    *updated_trigger = Some(next);
                }
            }
            ui.separator();
            for scene in &course.scenes {
                for sl in &scene.slides {
                    let selected = matches!(target, SlideTarget::Id(id) if id == &sl.id);
                    if ui
                        .selectable_label(selected, slide_label(course, &sl.id))
                        .clicked()
                    {
                        let mut next = trig.clone();
                        next.action = Action::JumpToSlide {
                            target: SlideTarget::Id(sl.id.clone()),
                        };
                        *updated_trigger = Some(next);
                    }
                }
            }
            if !course.scenes.is_empty() {
                ui.separator();
                for scene in &course.scenes {
                    let selected = matches!(target, SlideTarget::Scene(id) if id == &scene.id);
                    let label = craft_i18n::fmt(
                        crate::tl!("Scene: {title}"),
                        &[("title", scene_title_or_id(course, &scene.id).as_str())],
                    );
                    if ui.selectable_label(selected, label).clicked() {
                        let mut next = trig.clone();
                        next.action = Action::JumpToSlide {
                            target: SlideTarget::Scene(scene.id.clone()),
                        };
                        *updated_trigger = Some(next);
                    }
                }
            }
        }
        Action::LightboxSlide { slide: target } => {
            if target == &slide.id || course.play_slide(target).is_none() {
                missing_header(ui, &slide_title_or_id(course, target), p);
            }
            let mut offered = 0usize;
            for scene in &course.scenes {
                for sl in &scene.slides {
                    if sl.id == slide.id {
                        continue;
                    }
                    offered += 1;
                    if ui
                        .selectable_label(*target == sl.id, slide_label(course, &sl.id))
                        .clicked()
                    {
                        let mut next = trig.clone();
                        next.action = Action::LightboxSlide {
                            slide: sl.id.clone(),
                        };
                        *updated_trigger = Some(next);
                    }
                }
            }
            if offered == 0 {
                ui.label(
                    coursecraft_render::small(crate::tl!("No other slides in this course"))
                        .color(p.text_secondary),
                );
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn render_value_picker(
    ui: &mut Ui,
    picker: &mut InlinePickerState,
    trig: &Trigger,
    slide: &Slide,
    course: &Course,
    p: &coursecraft_render::Palette,
    updated_trigger: &mut Option<Trigger>,
    close_picker: &mut bool,
) {
    let Action::SetVariable {
        variable,
        op,
        value,
    } = &trig.action
    else {
        return;
    };
    let kind = if let Some(v) = course.variable(variable) {
        v.value.kind()
    } else if let Some(ValueSource::Constant(v)) = value {
        v.kind()
    } else {
        resolve_var_kind(variable, slide, course)
    };
    match kind {
        ValueKind::Bool => {
            let cur = matches!(value, Some(ValueSource::Constant(Value::Bool(true))));
            let cur_false = matches!(value, Some(ValueSource::Constant(Value::Bool(false))));
            for (val, label, is_cur) in [
                (true, crate::tl!("True"), cur),
                (false, crate::tl!("False"), cur_false),
            ] {
                if ui.selectable_label(is_cur, label).clicked() {
                    let mut next = trig.clone();
                    next.action = Action::SetVariable {
                        variable: variable.clone(),
                        op: *op,
                        value: Some(ValueSource::Constant(Value::Bool(val))),
                    };
                    *updated_trigger = Some(next);
                }
            }
        }
        ValueKind::Number => {
            ui.label(coursecraft_render::small(crate::tl!("Number value")).color(p.text_secondary));
            let resp = ui.add(
                TextEdit::singleline(&mut picker.num_buf)
                    .desired_width(160.0)
                    .id_salt("inline_num_edit"),
            );
            if picker.just_opened {
                resp.request_focus();
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                if ui.button(crate::tl!("Apply")).clicked() || enter {
                    match picker.num_buf.trim().parse::<f64>() {
                        Ok(n) if n.is_finite() => {
                            if *op == VarOp::Divide && n == 0.0 {
                                picker.error = Some(crate::tl!("Cannot divide by zero").to_owned());
                            } else {
                                let mut next = trig.clone();
                                next.action = Action::SetVariable {
                                    variable: variable.clone(),
                                    op: *op,
                                    value: Some(ValueSource::Constant(Value::Number(n))),
                                };
                                *updated_trigger = Some(next);
                            }
                        }
                        _ => {
                            picker.error = Some(crate::tl!("Enter a valid number").to_owned());
                        }
                    }
                }
                if ui.button(crate::tl!("Cancel")).clicked() {
                    *close_picker = true;
                }
            });
            if let Some(err) = &picker.error {
                ui.label(coursecraft_render::small(err).color(p.danger));
            }
        }
        ValueKind::Text => {
            ui.label(coursecraft_render::small(crate::tl!("Text value")).color(p.text_secondary));
            let resp = ui.add(
                TextEdit::singleline(&mut picker.text_buf)
                    .desired_width(180.0)
                    .id_salt("inline_text_edit"),
            );
            if picker.just_opened {
                resp.request_focus();
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                if ui.button(crate::tl!("Apply")).clicked() || enter {
                    let mut next = trig.clone();
                    next.action = Action::SetVariable {
                        variable: variable.clone(),
                        op: *op,
                        value: Some(ValueSource::Constant(Value::Text(picker.text_buf.clone()))),
                    };
                    *updated_trigger = Some(next);
                }
                if ui.button(crate::tl!("Cancel")).clicked() {
                    *close_picker = true;
                }
            });
        }
    }
}
