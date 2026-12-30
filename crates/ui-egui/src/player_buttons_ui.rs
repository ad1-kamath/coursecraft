//! The Player window's editor of the author's own player buttons: a label, a place and
//! the actions a press runs.
//!
//! The actions use the fields of the trigger editor on a slide without content, so
//! nothing of one slide can be chosen. Edits commit through the `player.button_*`
//! commands.

use coursecraft_course::{
    Course, CustomButton, CustomButtonPlace, CustomButtonStep, Event, MAX_CUSTOM_BUTTON_STEPS,
    MAX_CUSTOM_BUTTONS, Slide, Trigger,
};
use coursecraft_render::{Icon, SPACE_SM, SPACE_XS};
use egui::{Response, TextEdit, Ui};
use serde_json::{Value as Json, json};

use crate::dialog::{intro, section};
use crate::triggers::{
    ActionTag, ConditionKind, ConditionNode, TriggerFormState, render_action_fields,
    render_condition_editor,
};

/// An engine command to run, with its parameters.
type Run = (&'static str, Json);

/// The actions a button can run, in menu order. Each fits every slide, as
/// [`coursecraft_course::Action::fits_custom_button`] asks.
const ACTIONS: [ActionTag; 10] = [
    ActionTag::JumpToSlide,
    ActionTag::LightboxSlide,
    ActionTag::SetVariable,
    ActionTag::OpenUrl,
    ActionTag::StopAllMedia,
    ActionTag::PrintSlide,
    ActionTag::RestartCourse,
    ActionTag::CompleteCourse,
    ActionTag::ExitCourse,
    ActionTag::RunJavaScript,
];

/// How many buttons end a line.
const ORDER_BUTTONS: u8 = 3;

/// A slide without an id and content: it stands for every slide.
fn any_slide(course: &Course) -> Option<Slide> {
    let mut slide = course.slides().next()?.clone();
    slide.id = String::new();
    slide.objects.clear();
    slide.layers.clear();
    slide.groups.clear();
    slide.triggers.clear();
    slide.cue_points.clear();
    slide.question = None;
    slide.draw = None;
    Some(slide)
}

/// A step being edited. It is kept between frames, so a half-typed value is not lost.
#[derive(Debug, Clone, PartialEq)]
struct StepDraft {
    stored: CustomButtonStep,
    form: TriggerFormState,
    /// What was last sent to the course, so a refused step is not sent again.
    sent: Option<CustomButtonStep>,
}

impl StepDraft {
    fn new(stored: &CustomButtonStep, any: &Slide, course: &Course) -> Self {
        let trigger = Trigger {
            action: stored.action.clone(),
            when: Event::SlideLeft,
            condition: stored.condition.clone(),
            disabled: false,
        };
        Self {
            stored: stored.clone(),
            form: TriggerFormState::from_existing(0, &trigger, any, None, course),
            sent: None,
        }
    }

    fn step(&self, course: &Course) -> Result<CustomButtonStep, String> {
        let trigger = self.form.build_trigger(course)?;
        Ok(CustomButtonStep {
            action: trigger.action,
            condition: trigger.condition,
        })
    }

    /// The step to store, when the draft is complete and holds a new one.
    fn change(&self, course: &Course) -> Option<CustomButtonStep> {
        let step = self.step(course).ok()?;
        (step != self.stored && self.sent.as_ref() != Some(&step)).then_some(step)
    }
}

/// The step a new action starts with, or `None` while the course has nothing for it.
fn new_step(tag: ActionTag, any: &Slide, course: &Course) -> Option<CustomButtonStep> {
    let mut form = TriggerFormState::new_for_owner(any, None, course);
    form.action_tag = tag;
    form.event_tag = crate::triggers::EventKindTag::SlideLeft;
    form.open_url = "https://example.com".to_owned();
    form.javascript_code = "// JavaScript".to_owned();
    let trigger = form.build_trigger(course).ok()?;
    Some(CustomButtonStep {
        action: trigger.action,
        condition: None,
    })
}

/// One button's buffers.
#[derive(Debug, Clone, PartialEq, Default)]
struct Row {
    id: String,
    label: String,
    steps: Vec<StepDraft>,
}

/// Buffers for the author's own buttons.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ButtonBuffers {
    rows: Vec<Row>,
}

fn label_edit(row: &Row, saved: &CustomButton) -> Option<Run> {
    let label = row.label.trim();
    (!label.is_empty() && label != saved.label).then(|| {
        (
            "player.button_update",
            json!({ "id": row.id, "label": label }),
        )
    })
}

/// Store the steps of `row` that were changed.
fn steps_edit(row: &Row, course: &Course) -> Option<Run> {
    let changed = row.steps.iter().any(|step| step.change(course).is_some());
    changed.then(|| set_steps(&row.id, &steps_now(row, course)))
}

/// The steps of `row` as they are now; an unfinished one stays as it is stored.
fn steps_now(row: &Row, course: &Course) -> Vec<CustomButtonStep> {
    row.steps
        .iter()
        .map(|step| step.change(course).unwrap_or_else(|| step.stored.clone()))
        .collect()
}

fn set_steps(id: &str, steps: &[CustomButtonStep]) -> Run {
    ("player.button_update", json!({ "id": id, "steps": steps }))
}

fn committed(response: &Response, ui: &Ui) -> bool {
    response.lost_focus() || (response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
}

impl ButtonBuffers {
    /// Copy the buttons from the course. A step that did not change keeps its draft.
    pub fn sync(&mut self, course: &Course) {
        let mut old = std::mem::take(&mut self.rows);
        let Some(any) = any_slide(course) else {
            return;
        };
        for button in &course.player.buttons {
            let mut drafts = old
                .iter_mut()
                .find(|row| row.id == button.id)
                .map(|row| std::mem::take(&mut row.steps))
                .unwrap_or_default();
            let steps = button
                .steps
                .iter()
                .map(|step| {
                    let kept = drafts.iter().position(|draft| draft.stored == *step);
                    match kept {
                        Some(at) => drafts.remove(at),
                        None => StepDraft::new(step, &any, course),
                    }
                })
                .collect();
            self.rows.push(Row {
                id: button.id.clone(),
                label: button.label.clone(),
                steps,
            });
        }
    }

    /// What was changed but not yet committed, as commands against `course`.
    pub(crate) fn pending(&self, course: &Course) -> Vec<Run> {
        self.rows
            .iter()
            .zip(&course.player.buttons)
            .filter(|(row, saved)| row.id == saved.id)
            .flat_map(|(row, saved)| [label_edit(row, saved), steps_edit(row, course)])
            .flatten()
            .collect()
    }

    /// True when any button label or step draft differs from `course`, including unfinished drafts.
    #[must_use]
    pub(crate) fn has_uncommitted(&self, course: &Course) -> bool {
        let any = any_slide(course);
        self.rows
            .iter()
            .zip(&course.player.buttons)
            .filter(|(row, saved)| row.id == saved.id)
            .any(|(row, saved)| {
                if row.label.trim() != saved.label {
                    return true;
                }
                row.steps.iter().any(|draft| {
                    if draft.change(course).is_some() {
                        return true;
                    }
                    any.as_ref().is_some_and(|slide| {
                        draft.form != StepDraft::new(&draft.stored, slide, course).form
                    })
                })
            })
    }

    /// Draw the editor; returns the commands the author's edits ask for.
    pub(crate) fn show(&mut self, ui: &mut Ui, course: &Course) -> Vec<Run> {
        let mut runs = Vec::new();
        section(ui, crate::tl!("Your own buttons"));
        intro(
            ui,
            crate::tl!(
                "Buttons you add to the player, the same on every slide. A press runs their actions in order."
            ),
        );
        ui.add_space(SPACE_SM);
        let Some(any) = any_slide(course) else {
            return runs;
        };
        let count = course.player.buttons.len();
        for (index, (row, button)) in self.rows.iter_mut().zip(&course.player.buttons).enumerate() {
            ui.push_id(("player_button", button.id.as_str()), |ui| {
                show_button(ui, row, button, (index, count), &any, course, &mut runs);
            });
            ui.add_space(SPACE_SM);
            ui.separator();
        }
        let full = count >= MAX_CUSTOM_BUTTONS;
        if ui
            .add_enabled(!full, egui::Button::new(crate::tl!("Add a button")))
            .on_disabled_hover_text(crate::tl!("The player has no room for more buttons"))
            .clicked()
        {
            runs.push((
                "player.button_add",
                json!({ "label": crate::tl!("New button") }),
            ));
        }
        runs
    }
}

/// Move up, Move down and Remove. Returns the place to move to, and whether to remove.
fn order_buttons(ui: &mut Ui, index: usize, count: usize) -> (Option<usize>, bool) {
    let mut to = None;
    let up = crate::widgets::icon_button_enabled_reason(
        ui,
        Icon::ArrowUp,
        index > 0,
        crate::tl!("Move up"),
        crate::tl!("Already at the top"),
    );
    if up.clicked() {
        to = index.checked_sub(1);
    }
    let down = crate::widgets::icon_button_enabled_reason(
        ui,
        Icon::ArrowDown,
        index.saturating_add(1) < count,
        crate::tl!("Move down"),
        crate::tl!("Already at the bottom"),
    );
    if down.clicked() {
        to = Some(index.saturating_add(1));
    }
    let remove =
        crate::widgets::icon_button_danger(ui, Icon::Trash, true, crate::tl!("Remove")).clicked();
    (to, remove)
}

fn show_button(
    ui: &mut Ui,
    row: &mut Row,
    button: &CustomButton,
    (index, count): (usize, usize),
    any: &Slide,
    course: &Course,
    runs: &mut Vec<Run>,
) {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - crate::widgets::icon_buttons_width(ui, ORDER_BUTTONS))
            .max(80.0);
        let label = crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut row.label)
                .align(crate::i18n::text_edit_align())
                .id_salt("label")
                .desired_width(width)
                .hint_text(crate::tl!("Text on the button")),
        );
        if committed(&label, ui) {
            runs.extend(label_edit(row, button));
        }
        let (to, remove) = order_buttons(ui, index, count);
        if let Some(to) = to {
            runs.push(("player.button_move", json!({ "id": button.id, "to": to })));
        }
        if remove {
            runs.push(("player.button_remove", json!({ "id": button.id })));
        }
    });
    place_choice(ui, button, runs);
    show_steps(ui, row, any, course, runs);
}

fn place_choice(ui: &mut Ui, button: &CustomButton, runs: &mut Vec<Run>) {
    let label = |place| match place {
        CustomButtonPlace::Bar => crate::tl!("On the player bar"),
        CustomButtonPlace::Tab => crate::tl!("In the menu panel"),
    };
    let mut place = button.place;
    crate::widgets::styled_combo(ui, "place", 180.0)
        .selected_text(label(place))
        .show_ui(ui, |ui| {
            for choice in [CustomButtonPlace::Bar, CustomButtonPlace::Tab] {
                ui.selectable_value(&mut place, choice, label(choice));
            }
        })
        .response
        .on_hover_text(crate::tl!(
            "Without a menu panel, the button goes on the player bar"
        ));
    if place != button.place {
        runs.push((
            "player.button_update",
            json!({ "id": button.id, "place": place }),
        ));
    }
}

fn show_steps(ui: &mut Ui, row: &mut Row, any: &Slide, course: &Course, runs: &mut Vec<Run>) {
    let count = row.steps.len();
    let mut moved: Option<(usize, Option<usize>)> = None;
    for (index, draft) in row.steps.iter_mut().enumerate() {
        ui.add_space(SPACE_XS);
        let (to, remove) = ui
            .push_id(("step", index), |ui| {
                show_step(ui, draft, (index, count), any, course)
            })
            .inner;
        if remove || to.is_some() {
            moved = Some((index, to.filter(|_| !remove)));
        }
    }
    let added = add_choice(ui, any, course, count).and_then(|tag| new_step(tag, any, course));
    if moved.is_some() || added.is_some() {
        let mut steps = steps_now(row, course);
        match moved {
            Some((index, Some(to))) if index < steps.len() && to < steps.len() => {
                steps.swap(index, to);
            }
            Some((index, None)) if index < steps.len() => {
                steps.remove(index);
            }
            _ => {}
        }
        steps.extend(added);
        runs.push(set_steps(&row.id, &steps));
        return;
    }
    // A value being typed or dragged is stored once, when that is over.
    let busy = ui.ctx().egui_wants_keyboard_input() || ui.ctx().dragged_id().is_some();
    if !busy && let Some(run) = steps_edit(row, course) {
        for draft in &mut row.steps {
            draft.sent = draft.change(course).or_else(|| draft.sent.take());
        }
        runs.push(run);
    }
}

fn show_step(
    ui: &mut Ui,
    draft: &mut StepDraft,
    (index, count): (usize, usize),
    any: &Slide,
    course: &Course,
) -> (Option<usize>, bool) {
    let order = ui
        .horizontal(|ui| {
            let width = (ui.available_width()
                - crate::widgets::icon_buttons_width(ui, ORDER_BUTTONS))
            .max(80.0);
            ui.allocate_ui(egui::vec2(width, 26.0), |ui| {
                ui.set_width(width);
                ui.strong(crate::tl!(draft.form.action_tag.name()));
            });
            order_buttons(ui, index, count)
        })
        .inner;
    render_action_fields(&mut draft.form, ui, any, course);
    let mut enabled = draft.form.condition_enabled;
    if crate::widgets::checkbox(ui, &mut enabled, crate::tl!("Only if a condition is true"))
        .changed()
    {
        draft.form.condition_enabled = enabled;
        draft.form.condition_root =
            ConditionNode::All(Vec::new()).convert_to(ConditionKind::Compare, course);
    }
    if draft.form.condition_enabled {
        ui.indent("step_condition", |ui| {
            render_condition_editor(&mut draft.form.condition_root, ui, any, course, 1);
        });
    }
    if let Err(missing) = draft.step(course) {
        ui.colored_label(
            coursecraft_render::palette(ui.ctx()).warning,
            crate::tl!(missing.as_str()),
        );
    }
    order
}

fn add_choice(ui: &mut Ui, any: &Slide, course: &Course, count: usize) -> Option<ActionTag> {
    if count >= MAX_CUSTOM_BUTTON_STEPS {
        return None;
    }
    let mut chosen = None;
    ui.add_space(SPACE_XS);
    crate::widgets::styled_combo(ui, "add_action", 180.0)
        .selected_text(crate::tl!("Add an action"))
        .show_ui(ui, |ui| {
            for tag in ACTIONS {
                let ready = new_step(tag, any, course).is_some();
                let label = egui::Button::selectable(false, crate::tl!(tag.name()));
                if ui
                    .add_enabled(ready, label)
                    .on_disabled_hover_text(crate::tl!("Add a variable first"))
                    .clicked()
                {
                    chosen = Some(tag);
                }
            }
        });
    chosen
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    #[test]
    fn every_action_starts_complete_and_fits_every_slide() {
        let course = crate::m57_trigger_editor_tests::course();
        let any = any_slide(&course).expect("a slide");
        for tag in ACTIONS {
            let step = new_step(tag, &any, &course).unwrap_or_else(|| panic!("{tag:?}"));
            assert!(step.fits(), "{tag:?}");
            let draft = StepDraft::new(&step, &any, &course);
            assert_eq!(draft.step(&course), Ok(step), "{tag:?} opens as it was");
            assert_eq!(draft.change(&course), None, "{tag:?} is no change");
        }
    }

    #[test]
    fn a_changed_step_and_a_label_are_pending_until_they_are_stored() {
        let mut course = crate::m57_trigger_editor_tests::course();
        let any = any_slide(&course).expect("a slide");
        course.player.buttons = vec![CustomButton {
            id: "button".to_owned(),
            label: "Help".to_owned(),
            place: CustomButtonPlace::Bar,
            steps: vec![new_step(ActionTag::OpenUrl, &any, &course).expect("a step")],
        }];
        let mut buffers = ButtonBuffers::default();
        buffers.sync(&course);
        assert!(buffers.pending(&course).is_empty());

        buffers.rows[0].label = "Support".to_owned();
        buffers.rows[0].steps[0].form.open_url = "https://example.org".to_owned();
        let runs = buffers.pending(&course);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].1["label"], "Support");
        assert_eq!(
            runs[1].1["steps"][0]["action"]["url"],
            "https://example.org"
        );
        buffers.rows[0].label = "  ".to_owned();
        assert_eq!(
            buffers.pending(&course).len(),
            1,
            "a button keeps its label when the field is empty"
        );
    }
}
