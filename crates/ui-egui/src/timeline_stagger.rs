//! The One after another dialog: start several timeline items in turn.

use crate::Editor;
use crate::dialog::{Action, Actions, DIALOG_SMALL, Dialog, Form, check_row};
use crate::timeline_timing::{format_seconds_field, parse_seconds_field};
use coursecraft_course::Slide;
use coursecraft_engine::timing::{StaggerItem, StaggerOrder, StaggerPlan, plan_stagger};
use serde_json::{Value as Json, json};

/// Cached preview for [`StaggerDialog`] so idle frames do not re-plan or re-scan names.
#[derive(Debug, Clone, PartialEq)]
struct PreviewCache {
    revision: u64,
    gap: String,
    order: StaggerOrder,
    language: String,
    preview: Option<(StaggerPlan, Vec<String>)>,
    error: Option<String>,
}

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
    cache: Option<PreviewCache>,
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
        return Err("Select two or more objects first");
    };
    let ids = editor.selection.ids();
    if ids.is_empty() {
        return Err("Select two or more objects first");
    }
    let layer = current_layer(editor, slide);
    let count = coursecraft_engine::timing::stagger_item_count(slide, layer.as_deref(), &ids)
        .map_err(|_| "Select two or more objects first")?;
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
        cache: None,
    });
}

fn item_name(slide: &Slide, layer: Option<&str>, item: &StaggerItem) -> String {
    if item.is_group {
        let groups = match layer {
            Some(lid) => slide.layer(lid).map(|l| l.groups.as_slice()).unwrap_or(&[]),
            None => slide.groups.as_slice(),
        };
        if let Some(name) = groups
            .iter()
            .find(|group| group.id == item.id)
            .map(|group| group.name.trim())
            .filter(|name| !name.is_empty())
        {
            return name.to_owned();
        }
        if let Some(name) = crate::object_names::group_display_name(slide, &item.id) {
            return name;
        }
        return craft_i18n::fmt(
            tl!("Group ({count})"),
            &[("count", &item.objects.len().to_string())],
        );
    }
    crate::triggers::object_name(slide, &item.id)
}

fn has_entrance(slide: &Slide, layer: Option<&str>, item: &StaggerItem) -> bool {
    if item.is_group {
        let groups = match layer {
            Some(lid) => slide.layer(lid).map(|l| l.groups.as_slice()).unwrap_or(&[]),
            None => slide.groups.as_slice(),
        };
        groups
            .iter()
            .find(|group| group.id == item.id)
            .is_some_and(|group| group.entrance.is_some())
    } else {
        let objects = match layer {
            Some(lid) => slide
                .layer(lid)
                .map(|l| l.objects.as_slice())
                .unwrap_or(&[]),
            None => slide.objects.as_slice(),
        };
        objects
            .iter()
            .find(|object| object.id == item.id)
            .is_some_and(|object| object.entrance.is_some())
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
                .filter(|item| !has_entrance(slide, dialog.layer.as_deref(), item))
                .map(|item| item.id.clone())
                .collect()
        } else {
            Vec::new()
        };
        (plan, fade_targets)
    };
    if plan.items.is_empty() {
        return false;
    }
    if plan.changes.is_empty() && plan.owner_ms.is_none() && fade_targets.is_empty() {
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

fn build_preview(editor: &Editor, dialog: &StaggerDialog) -> PreviewCache {
    let gap_ms = match parse_seconds_field(&dialog.gap) {
        Ok(Some(ms)) => Some(ms),
        _ => None,
    };
    let (preview, error) = match gap_ms {
        Some(ms) => match editor.session.course.slide(&dialog.slide) {
            Some(slide) => match plan_stagger(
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
                        .map(|item| item_name(slide, dialog.layer.as_deref(), item))
                        .collect();
                    (Some((plan, names)), None)
                }
                Err(message) => (None, Some(crate::i18n::t_msg(&message))),
            },
            None => (None, None),
        },
        None => (
            None,
            Some(tl!("Type a number of seconds for the time between objects").to_owned()),
        ),
    };
    PreviewCache {
        revision: editor.session.revision,
        gap: dialog.gap.clone(),
        order: dialog.order,
        language: editor.language.clone(),
        preview,
        error,
    }
}

/// Draw the One after another dialog while it is open.
pub fn show_stagger_dialog(editor: &mut Editor, ctx: &egui::Context) {
    let Some(mut dialog) = editor.ui.timeline.stagger_dialog.take() else {
        return;
    };
    if editor.session.course.slide(&dialog.slide).is_none() {
        return;
    }
    let cache_fresh = dialog.cache.as_ref().is_some_and(|cached| {
        cached.revision == editor.session.revision
            && cached.gap == dialog.gap
            && cached.order == dialog.order
            && cached.language == editor.language
    });
    let cache = if cache_fresh {
        dialog
            .cache
            .take()
            .unwrap_or_else(|| build_preview(editor, &dialog))
    } else {
        build_preview(editor, &dialog)
    };
    let can_apply = cache
        .preview
        .as_ref()
        .is_some_and(|(plan, _)| !plan.items.is_empty());
    let disabled_reason = cache
        .error
        .as_deref()
        .unwrap_or_else(|| tl!("No objects can move."));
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
            if let Some(message) = &cache.error {
                ui.colored_label(coursecraft_render::palette(ui.ctx()).danger, message);
            }
            if let Some((plan, names)) = &cache.preview {
                ui.label(tl!("Order and start times"));
                if plan.items.is_empty() {
                    ui.label(tl!("No objects can move."));
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let row_h = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
                            for (item, name) in plan.items.iter().zip(names) {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(ui.available_width(), row_h),
                                    crate::i18n::trailing_layout(),
                                    |ui| {
                                        ui.label(crate::timeline::format_timeline_ms(
                                            item.start_ms,
                                        ));
                                        ui.with_layout(crate::i18n::row_layout(), |ui| {
                                            ui.add(egui::Label::new(name).truncate());
                                        });
                                    },
                                );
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
            can_apply,
            disabled_reason,
        )) {
            Some(Action::Primary) => apply = true,
            Some(_) => cancel = true,
            None => {}
        }
    });
    if cancel || !open {
        return;
    }
    dialog.cache = Some(cache);
    editor.ui.timeline.stagger_dialog = Some(dialog);
    if apply {
        apply_stagger_dialog(editor);
    }
}
