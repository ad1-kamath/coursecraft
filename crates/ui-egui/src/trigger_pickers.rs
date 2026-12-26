//! The pick lists of the trigger dialog: actions and events under headings, and the objects a
//! trigger can be about.

use crate::triggers::{ActionTag, EventKindTag, media_object_label};
use crate::triggers_inline::{ObjectFilter, collect_object_choices};
use coursecraft_course::{Course, Slide};
use egui::{ComboBox, RichText, Ui};

/// Choices under one heading.
pub(crate) type Group<T> = (&'static str, &'static [T]);

/// Every action, the most used first.
pub(crate) const ACTION_GROUPS: &[Group<ActionTag>] = &[
    (
        "Most used",
        &[
            ActionTag::JumpToSlide,
            ActionTag::ShowLayer,
            ActionTag::HideLayer,
            ActionTag::ChangeState,
            ActionTag::SetVariable,
            ActionTag::OpenUrl,
        ],
    ),
    (
        "Media and timing",
        &[
            ActionTag::PlayMedia,
            ActionTag::PauseMedia,
            ActionTag::ToggleMedia,
            ActionTag::StopMedia,
            ActionTag::PauseTimeline,
            ActionTag::ResumeTimeline,
            ActionTag::StartTimer,
            ActionTag::PauseTimer,
            ActionTag::ResetTimer,
        ],
    ),
    (
        "Movement and effects",
        &[
            ActionTag::MoveOnPath,
            ActionTag::MoveToStart,
            ActionTag::Emphasize,
        ],
    ),
    (
        "Questions and results",
        &[
            ActionTag::SubmitQuestion,
            ActionTag::SubmitResults,
            ActionTag::RetryQuiz,
            ActionTag::ReviewQuiz,
            ActionTag::ExitReview,
        ],
    ),
    (
        "Course and player",
        &[
            ActionTag::LightboxSlide,
            ActionTag::CloseLightbox,
            ActionTag::CompleteCourse,
            ActionTag::RestartCourse,
            ActionTag::ExitCourse,
            ActionTag::PrintSlide,
        ],
    ),
    ("Advanced", &[ActionTag::RunJavaScript]),
];

/// Every event, the most used first.
pub(crate) const EVENT_GROUPS: &[Group<EventKindTag>] = &[
    (
        "Mouse and keyboard",
        &[
            EventKindTag::Click,
            EventKindTag::DoubleClick,
            EventKindTag::HoverStart,
            EventKindTag::HoverEnd,
            EventKindTag::ClickOutside,
            EventKindTag::KeyPress,
            EventKindTag::DroppedOn,
        ],
    ),
    (
        "Timeline and media",
        &[
            EventKindTag::TimelineStarts,
            EventKindTag::TimelineEnds,
            EventKindTag::TimelineReaches,
            EventKindTag::AnimationCompletes,
            EventKindTag::MediaEnds,
            EventKindTag::CueReached,
            EventKindTag::TimerEnds,
        ],
    ),
    (
        "Variables and objects",
        &[
            EventKindTag::VariableChanges,
            EventKindTag::StateChanges,
            EventKindTag::MarkerOpened,
            EventKindTag::MarkerClosed,
            EventKindTag::ObjectsIntersect,
            EventKindTag::ObjectsStopIntersecting,
        ],
    ),
    (
        "Questions",
        &[EventKindTag::Submit, EventKindTag::ChoiceSelected],
    ),
];

/// The contents of a pick list: each group's heading, then its choices for which `offered`
/// holds. A group with nothing to offer is left out. The list opens at the current choice, not
/// where it was last scrolled to.
pub(crate) fn grouped_choices<T: Copy + PartialEq>(
    ui: &mut Ui,
    value: &mut T,
    groups: &[Group<T>],
    name: impl Fn(T) -> &'static str,
    offered: impl Fn(T) -> bool,
) {
    let secondary = coursecraft_render::palette(ui.ctx()).text_secondary;
    let pass = ui.ctx().cumulative_pass_nr();
    let shown_id = ui.scope_id().with("grouped_choices_shown");
    let last_shown = ui.data_mut(|d| {
        let last = d.get_temp::<u64>(shown_id);
        d.insert_temp(shown_id, pass);
        last
    });
    let just_opened = last_shown.is_none_or(|last| last + 1 < pass);
    let mut first = true;
    for (heading, tags) in groups {
        if !tags.iter().any(|&tag| offered(tag)) {
            continue;
        }
        if !std::mem::take(&mut first) {
            ui.add_space(coursecraft_render::SPACE_SM);
        }
        ui.label(coursecraft_render::caption(tl!(heading)).color(secondary));
        for &tag in *tags {
            if offered(tag) {
                let current = *value == tag;
                let choice = ui.selectable_value(value, tag, tl!(name(tag)));
                if just_opened && current {
                    choice.scroll_to_me_animation(
                        Some(egui::Align::Center),
                        egui::style::ScrollAnimation::none(),
                    );
                }
            }
        }
    }
}

/// Pick the object `value` names among those `filter` lets through. While none is chosen the
/// field says `missing`.
pub(crate) fn object_choice(
    combo: ComboBox<'_>,
    ui: &mut Ui,
    value: &mut String,
    slide: &Slide,
    course: &Course,
    filter: ObjectFilter,
    missing: &str,
) {
    let text = if value.is_empty() {
        RichText::new(tl!(missing)).color(coursecraft_render::palette(ui.ctx()).text_secondary)
    } else {
        RichText::new(media_object_label(slide, value))
    };
    combo.selected_text(text).show_ui(ui, |ui| {
        let choices = collect_object_choices(slide, course, filter);
        if choices.is_empty() {
            ui.add_enabled(
                false,
                egui::Label::new(tl!("Nothing on this slide to choose")),
            )
            .on_disabled_hover_text(tl!("Add an object of this kind to the slide first"));
        }
        for (id, label) in choices {
            ui.selectable_value(value, id, label);
        }
    });
}

/// `id` when it is one of `valid`; else the only valid one, or nothing when there is a choice
/// to make.
pub(crate) fn keep_or_only<'a>(id: &str, valid: impl IntoIterator<Item = &'a str>) -> String {
    let mut only = None;
    let mut count = 0usize;
    for candidate in valid {
        if candidate == id {
            return id.to_owned();
        }
        count += 1;
        only = Some(candidate);
    }
    match only {
        Some(only) if count == 1 => only.to_owned(),
        _ => String::new(),
    }
}
