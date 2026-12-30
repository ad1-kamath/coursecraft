//! The One after another dialog: start several timeline items in turn.

use crate::Editor;
use crate::dialog::{Action, Actions, DIALOG_SMALL, Dialog, Form, check_row};
use crate::timeline_timing::{format_seconds_field, parse_seconds_field};
use coursecraft_course::Slide;
use coursecraft_engine::timing::{StaggerItem, StaggerOrder, StaggerPlan, plan_stagger};
use serde_json::{Value as Json, json};

/// The open One after another dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct StaggerDialog {
    pub slide: String,
    pub layer: Option<String>,
    pub objects: Vec<String>,
    /// Time between one item and the next, in seconds.
    pub gap: String,
    pub order: StaggerOrder,
    /// Give every item that has no entrance a Fade entrance in the same undo step.
    pub add_fade: bool,
    initial: (String, StaggerOrder, bool),
}

impl StaggerDialog {
    pub(crate) fn has_unsaved_changes(&self) -> bool {
        self.gap != self.initial.0
            || self.order != self.initial.1
            || self.add_fade != self.initial.2
    }
}

fn current_layer(editor: &Editor, slide: &Slide) -> Option<String> {
    editor
        .selection
        .layer
        .clone()
        .filter(|id| slide.layer(id).is_some())
}

/// Why the selected timeline items cannot be staggered, or `Ok(())` when there are two or more.
pub(crate) fn available(editor: &Editor) -> Result<(), &'static str> {
    if editor.is_editing_custom_state() {
        return Err(crate::ribbon::STATE);
    }
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return Err("Select an object first");
    };
    let ids = editor.selection.ids();
    if ids.is_empty() {
        return Err("Select an object first");
    }
    let layer = current_layer(editor, slide);
    let count = coursecraft_engine::timing::stagger_item_count(slide, layer.as_deref(), &ids)
        .map_err(|_| "Select an object first")?;
    if count < 2 {
        Err("Select two or more objects first")
    } else {
        Ok(())
    }
}

/// Open the One after another dialog for the selected timeline items.
pub fn open_stagger_dialog(editor: &mut Editor) {
    if available(editor).is_err() {
        return;
    }
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return;
    };
    let layer = current_layer(editor, slide);
    let gap = format_seconds_field(500);
    editor.ui.timeline.stagger_dialog = Some(StaggerDialog {
        slide: editor.selection.slide.clone(),
        layer,
        objects: editor.selection.ids(),
        initial: (gap.clone(), StaggerOrder::Given, false),
        gap,
        order: StaggerOrder::Given,
        add_fade: false,
    });
}

fn has_entrance(slide: &Slide, item: &StaggerItem) -> bool {
    if item.is_group {
        slide
            .group(&item.id)
            .is_some_and(|(group, _)| group.entrance.is_some())
    } else {
        slide
            .object(&item.id)
            .is_some_and(|(object, _)| object.entrance.is_some())
    }
}

fn stagger_params(dialog: &StaggerDialog, gap_ms: u32) -> Json {
    let mut params = json!({
        "slide": dialog.slide,
        "objects": dialog.objects,
        "gap_ms": gap_ms,
        "order": dialog.order.id(),
    });
    if let Some(layer) = &dialog.layer
        && let Some(map) = params.as_object_mut()
    {
        map.insert("layer".to_owned(), json!(layer));
    }
    params
}

/// Apply the open dialog to the course in one undo step and close it.
pub fn apply_stagger_dialog(editor: &mut Editor) -> bool {
    let Some(dialog) = editor.ui.timeline.stagger_dialog.clone() else {
        return false;
    };
    let Ok(Some(gap_ms)) = parse_seconds_field(&dialog.gap) else {
        return false;
    };
    let (plan, fade_targets) = {
        let Some(slide) = editor.session.course.slide(&dialog.slide) else {
            editor.ui.timeline.stagger_dialog = None;
            return false;
        };
        let Ok(plan) = plan_stagger(
            &editor.session.course,
            slide,
            dialog.layer.as_deref(),
            &dialog.objects,
            gap_ms,
            None,
            dialog.order,
        ) else {
            return false;
        };
        let fade_targets: Vec<String> = if dialog.add_fade {
            plan.items
                .iter()
                .filter(|item| !has_entrance(slide, item))
                .map(|item| item.id.clone())
                .collect()
        } else {
            Vec::new()
        };
        (plan, fade_targets)
    };
    if plan.changes.is_empty() && fade_targets.is_empty() {
        editor.ui.timeline.stagger_dialog = None;
        return true;
    }
    let mut steps: Vec<(String, Json)> =
        vec![("timing.stagger".to_owned(), stagger_params(&dialog, gap_ms))];
    for target in fade_targets {
        steps.push((
            "object.set_animation".to_owned(),
            json!({
                "slide": dialog.slide,
                "object": target,
                "which": "entrance",
                "animation": { "effect": { "type": "fade" } }
            }),
        ));
    }
    let changed = editor
        .run_batch_named(Some("One after another"), &steps)
        .is_some();
    if changed {
        editor.ui.timeline.stagger_dialog = None;
    }
    changed
}

/// Draw the One after another dialog while it is open.
pub fn show_stagger_dialog(editor: &mut Editor, ctx: &egui::Context) {
    let Some(mut dialog) = editor.ui.timeline.stagger_dialog.clone() else {
        return;
    };
    if editor.session.course.slide(&dialog.slide).is_none() {
        editor.ui.timeline.stagger_dialog = None;
        return;
    }
    let gap_ms = match parse_seconds_field(&dialog.gap) {
        Ok(Some(ms)) => Some(ms),
        _ => None,
    };
    let (preview, error): (Option<(StaggerPlan, Vec<String>)>, Option<String>) = match gap_ms {
        Some(ms) => {
            let Some(slide) = editor.session.course.slide(&dialog.slide) else {
                return;
            };
            match plan_stagger(
                &editor.session.course,
                slide,
                dialog.layer.as_deref(),
                &dialog.objects,
                ms,
                None,
                dialog.order,
            ) {
                Ok(plan) => {
                    let names = plan
                        .items
                        .iter()
                        .map(|item| crate::triggers::object_name(slide, &item.id))
                        .collect();
                    (Some((plan, names)), None)
                }
                Err(message) => (None, Some(message)),
            }
        }
        None => (
            None,
            Some(tl!("Type a number of seconds for the time between objects").to_owned()),
        ),
    };
    let valid = preview.is_some();
    let mut open = true;
    let mut apply = false;
    let mut cancel = false;
    Dialog::new(
        tl!("One after another"),
        egui::Id::unique(("coursecraft_dialog", "One after another")),
    )
    .width(DIALOG_SMALL)
    .open(&mut open)
    .show_with_footer(ctx, |frame| {
        frame.body(|ui| {
            ui.label(tl!("Start the selected objects one after another."));
            let form = Form::new(ui, &[tl!("Time between them"), tl!("Order")]);
            form.row(ui, tl!("Time between them"), |ui, _| {
                crate::widgets::text_field(
                    ui,
                    egui::TextEdit::singleline(&mut dialog.gap)
                        .align(egui::Align2::LEFT_CENTER)
                        .desired_width(90.0),
                );
                ui.label(tl!("seconds"));
            });
            form.row_top(ui, tl!("Order"), |ui, _| {
                for (choice, label) in [
                    (StaggerOrder::Given, tl!("Order I selected them")),
                    (StaggerOrder::Layout, tl!("Top to bottom, as you read")),
                    (StaggerOrder::Stacking, tl!("Back to front")),
                ] {
                    if crate::widgets::radio(ui, dialog.order == choice, label).clicked() {
                        dialog.order = choice;
                    }
                }
            });
            check_row(
                ui,
                &mut dialog.add_fade,
                tl!("Give those without one an entrance: Fade"),
            );
            ui.separator();
            if let Some(message) = &error {
                ui.colored_label(coursecraft_render::palette(ui.ctx()).danger, tl!(message));
            }
            if let Some((plan, names)) = &preview {
                ui.label(tl!("Order and start times"));
                if plan.items.is_empty() {
                    ui.label(tl!("No objects can move."));
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .show(ui, |ui| {
                            for (item, name) in plan.items.iter().zip(names) {
                                ui.horizontal(|ui| {
                                    ui.label(name);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(crate::timeline::format_timeline_ms(
                                                item.start_ms,
                                            ));
                                        },
                                    );
                                });
                            }
                        });
                    if !plan.left_out.is_empty() {
                        ui.label(tl!("Locked objects stay where they are."));
                    }
                }
            }
        });
        match frame.actions(Actions::new().cancel(tl!("Cancel")).primary_enabled(
            tl!("Apply"),
            valid,
            tl!("Type a number of seconds for the time between objects"),
        )) {
            Some(Action::Primary) => apply = true,
            Some(_) => cancel = true,
            None => {}
        }
    });
    if cancel || !open {
        editor.ui.timeline.stagger_dialog = None;
        return;
    }
    editor.ui.timeline.stagger_dialog = Some(dialog);
    if apply {
        apply_stagger_dialog(editor);
    }
}
