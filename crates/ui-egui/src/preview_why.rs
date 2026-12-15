//! "Why?" panel for the in-editor Preview window.
//!
//! Formats observe-only [`coursecraft_logic::Trace`] records into plain-language
//! entries explaining why each click or input ran or skipped triggers, with
//! clickable links back to the trigger in the editor.

use crate::i18n::translate_with;
use crate::triggers::describe_action_with_course;
use coursecraft_course::{Course, Event, ObjectKind, Slide};
use coursecraft_logic::{
    BlockReason, Input, SkipReason, Trace, TraceEntry, TraceOutcome, TriggerStatus, TriggerTrace,
};
use coursecraft_render::palette;
use egui::{RichText, ScrollArea, Ui};

/// Maximum number of entries retained in the "Why?" panel before dropping oldest.
pub const MAX_WHY_ENTRIES: usize = 200;

/// Maximum character length for fallback text snippets used as an object name.
const MAX_OBJECT_SNIPPET_CHARS: usize = 32;

/// Target in the editor for a trigger shown in the "Why?" panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerLink {
    /// Slide id containing the trigger.
    pub slide_id: String,
    /// Optional layer id containing the trigger (`None` for the base slide).
    pub layer_id: Option<String>,
    /// Optional object id associated with the trigger's event.
    pub object_id: Option<String>,
    /// Zero-based index of the trigger in the slide or layer trigger list.
    pub trigger_index: usize,
}

/// One formatted trigger outcome line inside a [`WhyEntry`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhyLine {
    /// Plain-language explanation of what the trigger did or why it was skipped.
    pub text: String,
    /// Optional link to open that trigger in the editor.
    pub link: Option<TriggerLink>,
    /// Whether this trigger was skipped rather than executed.
    pub is_skipped: bool,
}

/// One traced interaction card displayed in the "Why?" panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhyEntry {
    /// Plain-language summary of the input or blocked interaction.
    pub heading: String,
    /// Per-trigger outcome lines, if any triggers matched.
    pub lines: Vec<WhyLine>,
}

/// Extract the primary object id associated with an [`Event`], if any.
#[must_use]
pub fn event_object_id(event: &Event) -> Option<String> {
    match event {
        Event::Click { object }
        | Event::DoubleClick { object }
        | Event::ClickOutside { object }
        | Event::HoverStart { object, .. }
        | Event::HoverEnd { object }
        | Event::StateChanges { object, .. }
        | Event::MediaEnds { object }
        | Event::CueReached { object, .. }
        | Event::DroppedOn { object, .. }
        | Event::AnimationCompletes { object, .. }
        | Event::MarkerOpened { object }
        | Event::MarkerClosed { object } => Some(object.clone()),
        Event::KeyPressed { object, .. } => object.clone(),
        Event::ObjectsIntersect { a, .. } | Event::ObjectsStopIntersecting { a, .. } => {
            Some(a.clone())
        }
        Event::TimerEnds { timer } => Some(timer.clone()),
        Event::TimelineStarts { .. }
        | Event::TimelineEnds { .. }
        | Event::TimelineReaches { .. }
        | Event::VariableChanges { .. }
        | Event::ChoiceSelected { .. }
        | Event::Submit => None,
    }
}

/// Resolve the object id for a [`TriggerLink`] by inspecting the trigger's `when` event.
#[must_use]
pub fn trigger_event_object(course: &Course, link: &TriggerLink) -> Option<String> {
    let slide = course.slide(&link.slide_id)?;
    let triggers = match link.layer_id.as_deref() {
        Some(lid) => &slide.layer(lid)?.triggers,
        None => &slide.triggers,
    };
    let trigger = triggers.get(link.trigger_index)?;
    event_object_id(&trigger.when)
}

/// Map a link recorded against the RESOLVED course the preview plays back to the authored
/// owner. `Course::for_play` prepends the slide's kept master triggers to its base triggers
/// (`Slide::master_triggers_kept_on_slide`: all but a lightbox of that slide, and, on a
/// slide that hides its master's graphics, those naming the master's objects), so a
/// base-trigger index below that count is that master's trigger, and any other index is
/// the slide's own trigger shifted by that count. Layer links are unchanged.
#[must_use]
pub fn authored_trigger_link(authored: &Course, link: &TriggerLink) -> TriggerLink {
    if link.layer_id.is_some() {
        return link.clone();
    }
    let Some(slide) = authored.slide(&link.slide_id) else {
        return link.clone();
    };
    let Some(master) = slide.master.as_deref().and_then(|id| authored.master(id)) else {
        return link.clone();
    };
    let kept = master.master_triggers_kept_on_slide(slide);
    let mut mapped = link.clone();
    if let Some(&index) = kept.get(link.trigger_index) {
        mapped.slide_id = master.id.clone();
        mapped.trigger_index = index;
    } else {
        mapped.trigger_index = link.trigger_index.saturating_sub(kept.len());
    }
    mapped
}

fn truncate_snippet(text: &str) -> String {
    let trimmed = text.trim();
    let first_line = trimmed.lines().next().unwrap_or(trimmed).trim();
    let mut out = String::new();
    for (idx, ch) in first_line.chars().enumerate() {
        if idx >= MAX_OBJECT_SNIPPET_CHARS {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

fn object_fallback_label(kind: &ObjectKind) -> Option<&str> {
    match kind {
        ObjectKind::Button { label, .. } | ObjectKind::Checkbox { label, .. } => {
            let t = label.trim();
            (!t.is_empty()).then_some(t)
        }
        ObjectKind::Text { text, .. } => {
            let t = text.trim();
            (!t.is_empty()).then_some(t)
        }
        ObjectKind::Shape { text: Some(st), .. } => {
            let t = st.text.trim();
            (!t.is_empty()).then_some(t)
        }
        _ => None,
    }
}

fn display_object_name(slide: Option<&Slide>, obj_id: &str) -> String {
    let Some(slide) = slide else {
        return obj_id.to_owned();
    };
    let all_objs = slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()));
    for obj in all_objs {
        if obj.id == obj_id {
            if !obj.name.trim().is_empty() {
                return obj.name.trim().to_owned();
            }
            if let Some(snippet) = object_fallback_label(&obj.kind) {
                return truncate_snippet(snippet);
            }
            return obj.id.clone();
        }
    }
    if let Some((group, _)) = slide.interactive_group(obj_id) {
        if !group.name.trim().is_empty() {
            return group.name.trim().to_owned();
        }
        return group.id.clone();
    }
    obj_id.to_owned()
}

fn display_layer_name(slide: Option<&Slide>, layer_id: &str) -> String {
    slide
        .and_then(|s| s.layer(layer_id))
        .map(|l| l.name.trim())
        .filter(|n| !n.is_empty())
        .unwrap_or(layer_id)
        .to_owned()
}

fn display_slide_name(course: &Course, slide_id: &str) -> String {
    course
        .slide(slide_id)
        .map(|s| s.title.trim())
        .filter(|t| !t.is_empty())
        .unwrap_or(slide_id)
        .to_owned()
}

fn blocked_object_lead(input: &Input, name: &str) -> String {
    match input {
        Input::Click { .. } => translate_with("You clicked {name}", &[("name", name)]),
        Input::DoubleClick { .. } => translate_with("You double-clicked {name}", &[("name", name)]),
        Input::HoverStart { .. } => translate_with("You hovered over {name}", &[("name", name)]),
        Input::HoverEnd { .. } => {
            translate_with("You stopped hovering over {name}", &[("name", name)])
        }
        _ => name.to_owned(),
    }
}

fn format_block_reason(slide: Option<&Slide>, input: &Input, reason: &BlockReason) -> String {
    match reason {
        BlockReason::NoTriggers { object } => {
            let lead = blocked_object_lead(input, &display_object_name(slide, object));
            translate_with("{lead}: it has no triggers.", &[("lead", &lead)])
        }
        BlockReason::ModalLayerBlocked {
            object,
            blocking_layer,
        } => {
            let lead = blocked_object_lead(input, &display_object_name(slide, object));
            if blocking_layer.trim().is_empty() {
                translate_with(
                    "{lead}: a layer is blocking clicks on the slide.",
                    &[("lead", &lead)],
                )
            } else {
                let layer = display_layer_name(slide, blocking_layer);
                translate_with(
                    "{lead}: layer {layer} is blocking clicks on the slide.",
                    &[("lead", &lead), ("layer", &layer)],
                )
            }
        }
        BlockReason::ObjectDisabled { object } => {
            let lead = blocked_object_lead(input, &display_object_name(slide, object));
            translate_with("{lead}: it is disabled.", &[("lead", &lead)])
        }
        BlockReason::ObjectHidden { object } => {
            let lead = blocked_object_lead(input, &display_object_name(slide, object));
            translate_with("{lead}: it is hidden.", &[("lead", &lead)])
        }
        BlockReason::TimingWindowNotStarted { object, .. } => {
            let lead = blocked_object_lead(input, &display_object_name(slide, object));
            translate_with(
                "{lead}: its timing window has not started yet.",
                &[("lead", &lead)],
            )
        }
        BlockReason::TimingWindowPassed { object, .. } => {
            let lead = blocked_object_lead(input, &display_object_name(slide, object));
            translate_with("{lead}: its timing window has passed.", &[("lead", &lead)])
        }
        BlockReason::LayerNotVisible { object, layer } => {
            let lead = blocked_object_lead(input, &display_object_name(slide, object));
            let layer_name = display_layer_name(slide, layer);
            translate_with(
                "{lead}: layer {layer} is not visible.",
                &[("lead", &lead), ("layer", &layer_name)],
            )
        }
        BlockReason::BaseHiddenByLayer { object } => {
            let lead = blocked_object_lead(input, &display_object_name(slide, object));
            translate_with(
                "{lead}: a layer is hiding the base slide.",
                &[("lead", &lead)],
            )
        }
        BlockReason::ObjectMissing { object } => {
            let lead = blocked_object_lead(input, &display_object_name(slide, object));
            translate_with("{lead}: the object is missing.", &[("lead", &lead)])
        }
        BlockReason::KeyTakenByControl { key, object } => {
            if object.trim().is_empty() {
                translate_with(
                    "You pressed {key}: the focused control handled the key.",
                    &[("key", key)],
                )
            } else {
                let name = display_object_name(slide, object);
                translate_with(
                    "You pressed {key}: {name} handled the key.",
                    &[("key", key), ("name", &name)],
                )
            }
        }
        BlockReason::NextLocked => tl!("Clicked Next: Next is locked.").to_owned(),
        BlockReason::NavDisabled => tl!("Navigation is disabled on this slide.").to_owned(),
        BlockReason::MenuDisabled => tl!("Menu navigation is disabled on this slide.").to_owned(),
        BlockReason::LightboxBlocksNav => {
            tl!("Navigation is blocked while a lightbox is open.").to_owned()
        }
        BlockReason::SwipeDisabled => tl!("Swipe navigation is turned off.").to_owned(),
        BlockReason::CourseExited => tl!("The course has ended.").to_owned(),
        BlockReason::NotStarted => tl!("The course has not started yet.").to_owned(),
        BlockReason::AlreadyStarted => tl!("The course has already started.").to_owned(),
    }
}

fn format_input_heading(
    course: &Course,
    slide: Option<&Slide>,
    slide_id: &str,
    input: &Input,
    event: &Event,
) -> String {
    match event {
        Event::Click { object } => {
            let name = display_object_name(slide, object);
            translate_with("You clicked {name}.", &[("name", &name)])
        }
        Event::DoubleClick { object } => {
            let name = display_object_name(slide, object);
            translate_with("You double-clicked {name}.", &[("name", &name)])
        }
        Event::ClickOutside { object } => {
            let name = display_object_name(slide, object);
            translate_with("You clicked outside of {name}.", &[("name", &name)])
        }
        Event::KeyPressed { key, .. } => translate_with("You pressed {key}.", &[("key", key)]),
        Event::Submit => tl!("You clicked Submit.").to_owned(),
        Event::HoverStart { object, .. } => {
            let name = display_object_name(slide, object);
            translate_with("You hovered over {name}.", &[("name", &name)])
        }
        Event::HoverEnd { object } => {
            let name = display_object_name(slide, object);
            translate_with("You stopped hovering over {name}.", &[("name", &name)])
        }
        Event::MediaEnds { object } => {
            let name = display_object_name(slide, object);
            translate_with("{name} finished playing.", &[("name", &name)])
        }
        Event::TimelineStarts { layer: None } => {
            let name = display_slide_name(course, slide_id);
            translate_with("Slide {slide} started.", &[("slide", &name)])
        }
        Event::TimelineStarts { layer: Some(lid) } => {
            let name = display_layer_name(slide, lid);
            translate_with("Layer {layer} started.", &[("layer", &name)])
        }
        _ => match input {
            Input::Next => tl!("You clicked Next.").to_owned(),
            Input::Previous => tl!("You clicked Previous.").to_owned(),
            Input::SwipeNext => tl!("You swiped to Next.").to_owned(),
            Input::SwipePrevious => tl!("You swiped to Previous.").to_owned(),
            Input::GoTo { slide: target } => {
                let name = display_slide_name(course, target);
                translate_with("You navigated to {slide}.", &[("slide", &name)])
            }
            _ => {
                let desc = slide
                    .map(|s| crate::triggers::describe_event(event, s))
                    .unwrap_or_else(|| display_slide_name(course, slide_id));
                translate_with("When {event}.", &[("event", &desc)])
            }
        },
    }
}

fn format_trigger_line(course: &Course, event: &Event, tr: &TriggerTrace) -> WhyLine {
    let tr_slide = course.slide(&tr.slide_id);
    let num = tr.trigger_index.saturating_add(1).to_string();
    let mut link = TriggerLink {
        slide_id: tr.slide_id.clone(),
        layer_id: tr.layer_id.clone(),
        object_id: event_object_id(event),
        trigger_index: tr.trigger_index,
    };
    if link.object_id.is_none() {
        link.object_id = trigger_event_object(course, &link);
    }

    match &tr.status {
        TriggerStatus::Ran { action, .. } => {
            let action_desc = tr_slide
                .map(|s| describe_action_with_course(action, s, course))
                .unwrap_or_else(|| format!("{action:?}"));
            WhyLine {
                text: translate_with(
                    "Trigger {num} ran: {action}.",
                    &[("num", &num), ("action", &action_desc)],
                ),
                link: Some(link),
                is_skipped: false,
            }
        }
        TriggerStatus::Skipped(SkipReason::ConditionFalse { detail }) => WhyLine {
            text: translate_with(
                "Trigger {num} was skipped: {detail}.",
                &[("num", &num), ("detail", detail)],
            ),
            link: Some(link),
            is_skipped: true,
        },
        TriggerStatus::Skipped(SkipReason::Disabled) => WhyLine {
            text: translate_with(
                "Trigger {num} was skipped: trigger is disabled.",
                &[("num", &num)],
            ),
            link: Some(link),
            is_skipped: true,
        },
        TriggerStatus::Skipped(SkipReason::NeverReached { .. }) => WhyLine {
            text: translate_with(
                "Trigger {num} never ran: an earlier trigger left the slide.",
                &[("num", &num)],
            ),
            link: Some(link),
            is_skipped: true,
        },
        TriggerStatus::Skipped(SkipReason::ObjectStateSuppresses { object, state }) => {
            let obj_name = display_object_name(tr_slide, object);
            WhyLine {
                text: translate_with(
                    "Trigger {num} was skipped: {object} is in state {state}.",
                    &[("num", &num), ("object", &obj_name), ("state", state)],
                ),
                link: Some(link),
                is_skipped: true,
            }
        }
    }
}

fn format_trace_entry(course: &Course, entry: &TraceEntry) -> Option<WhyEntry> {
    if matches!(entry.input, Input::Tick { .. } | Input::MediaTime { .. }) {
        match &entry.outcome {
            TraceOutcome::EventProcessed { triggers, .. } if triggers.is_empty() => return None,
            TraceOutcome::InputBlocked {
                reason: BlockReason::CourseExited | BlockReason::NotStarted,
                ..
            } => return None,
            _ => {}
        }
    }

    let slide = course.slide(&entry.slide_id);
    match &entry.outcome {
        TraceOutcome::InputBlocked { reason, .. } => Some(WhyEntry {
            heading: format_block_reason(slide, &entry.input, reason),
            lines: Vec::new(),
        }),
        TraceOutcome::EventProcessed { event, triggers } => {
            if triggers.is_empty() {
                return None;
            }
            let heading = format_input_heading(course, slide, &entry.slide_id, &entry.input, event);
            let lines = triggers
                .iter()
                .map(|tr| format_trigger_line(course, event, tr))
                .collect();
            Some(WhyEntry { heading, lines })
        }
    }
}

/// Convert a [`Trace`] into plain-language [`WhyEntry`] cards and append them,
/// capping the stored history at [`MAX_WHY_ENTRIES`].
pub fn record_trace(course: &Course, trace: &Trace, entries: &mut Vec<WhyEntry>) {
    for entry in &trace.entries {
        if let Some(formatted) = format_trace_entry(course, entry) {
            entries.push(formatted);
        }
    }
    if entries.len() > MAX_WHY_ENTRIES {
        let excess = entries.len().saturating_sub(MAX_WHY_ENTRIES);
        entries.drain(0..excess);
    }
}

/// Render the "Why?" side panel inside the Preview window.
pub fn show_why_panel(
    ui: &mut Ui,
    entries: &[WhyEntry],
    clear_clicked: &mut bool,
    clicked_link: &mut Option<TriggerLink>,
) {
    let p = palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(RichText::new(tl!("Why?")).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tl!("Clear")).clicked() {
                *clear_clicked = true;
            }
        });
    });
    ui.add_space(4.0);

    if entries.is_empty() {
        ui.label(
            RichText::new(tl!(
                "Interact with the preview to see why triggers run or skip."
            ))
            .small()
            .color(p.text_secondary),
        );
        return;
    }

    let scroll_h = ui.available_height().max(0.0);
    ScrollArea::vertical()
        .id_salt("preview_why_scroll")
        .min_scrolled_height(0.0)
        .max_height(scroll_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for entry in entries.iter().rev() {
                egui::Frame::new()
                    .fill(p.panel)
                    .inner_margin(egui::Margin::symmetric(6, 5))
                    .corner_radius(4.0)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(&entry.heading).strong());
                        for line in &entry.lines {
                            let color = if line.is_skipped {
                                p.text_secondary
                            } else {
                                p.text
                            };
                            ui.label(RichText::new(&line.text).small().color(color));
                            if let Some(link) = &line.link
                                && ui.small_button(tl!("Open trigger")).clicked()
                            {
                                *clicked_link = Some(link.clone());
                            }
                        }
                    });
                ui.add_space(4.0);
            }
        });
}
