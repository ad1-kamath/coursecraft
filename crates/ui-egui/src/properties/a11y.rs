//! Properties › Object › Accessibility and Properties › Slide › Accessibility
//! (`docs/ui/panels.md`). Object: the text alternative (Description) and the decorative
//! flag, with the object's focus order and Bulk alt text… under More…. Slide: the slide's
//! focus and tab order, with the contrast check of the selected object under More….
//! Image alt text and a hotspot's accessible name stay with their Picture and kind rows.

use coursecraft_course::{ContrastStatus, Rgba, check_selection_contrast};
use coursecraft_render::focus_order_candidates;
use egui::{Color32, CornerRadius, RichText, Stroke, TextEdit, Ui};
use serde_json::{Value as Json, json};

use super::{SectionRows, inspector_row, is_committed};
use crate::Editor;

/// The Object › Accessibility section: Description and Decorative are common rows; the
/// object's focus order and Bulk alt text… are More… rows.
pub(super) fn show_object_a11y(
    editor: &mut Editor,
    ui: &mut Ui,
    rows: SectionRows,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return;
    };
    let Some(ref obj_id) = editor.selection.object else {
        return;
    };
    let Some((obj, _)) = slide.object(obj_id) else {
        return;
    };
    let props = &mut editor.ui.properties;
    let mut action_to_run: Option<(&'static str, Json)> = None;
    let mut bulk_alt = false;

    match rows {
        SectionRows::Common => {
            inspector_row(ui, "Description", |ui| {
                let rem_w = ui.available_width().max(30.0);
                let r = ui.add_sized(
                    [rem_w, coursecraft_render::CONTROL_COMPACT],
                    TextEdit::singleline(&mut props.description).id_salt("prop_description"),
                );
                let current = obj.description.as_deref().unwrap_or("");
                if is_committed(&r, ui) && props.description.trim() != current {
                    let value = if props.description.trim().is_empty() {
                        Json::Null
                    } else {
                        Json::String(props.description.trim().to_owned())
                    };
                    action_to_run = Some((
                        "object.update",
                        json!({ "slide": slide.id, "object": obj.id, "description": value }),
                    ));
                }
            });
            inspector_row(ui, "Decorative", |ui| {
                if ui.checkbox(&mut props.decorative, "").changed() {
                    action_to_run = Some((
                        "object.update",
                        json!({ "slide": slide.id, "object": obj.id, "decorative": props.decorative }),
                    ));
                }
            });
        }
        SectionRows::More => {
            inspector_row(ui, "Focus order", |ui| {
                let id = ui.make_persistent_id(("prop_focus_order", obj.id.as_str()));
                let current = props.focus_order.unwrap_or(0);
                let (_, committed) =
                    crate::grid_panel::committed_drag(ui, id, current, |d| d.speed(1.0));
                if let Some(order) = committed {
                    props.focus_order = Some(order);
                    action_to_run = Some((
                        "object.update",
                        json!({ "slide": slide.id, "object": obj.id, "focus_order": order }),
                    ));
                }
                if ui
                    .add_enabled(props.focus_order.is_some(), egui::Button::new(tl!("Clear")))
                    .on_disabled_hover_text(tl!("No focus order set"))
                    .clicked()
                {
                    props.focus_order = None;
                    action_to_run = Some((
                        "object.update",
                        json!({ "slide": slide.id, "object": obj.id, "focus_order": Json::Null }),
                    ));
                }
            });
            inspector_row(ui, "", |ui| {
                if ui.button(tl!("Bulk alt text…")).clicked() {
                    bulk_alt = true;
                }
            });
        }
    }

    if let Some(act) = action_to_run {
        actions_to_run.push(act);
    }
    if bulk_alt {
        editor.open_alt_text_dialog();
    }
}

/// The Slide › Accessibility section: the slide's focus and tab order are the common
/// rows; More… adds the contrast check of the selected object.
pub(super) fn show_slide_a11y(editor: &mut Editor, ui: &mut Ui, rows: SectionRows) {
    match rows {
        SectionRows::Common => show_focus_order_section(editor, ui),
        SectionRows::More => {
            // Bulk alt text works on the whole slide, so it belongs here
            // too: with nothing or several objects selected there is no
            // single-object Accessibility section to hold it.
            let mut bulk_alt = false;
            inspector_row(ui, "", |ui| {
                if ui.button(tl!("Bulk alt text…")).clicked() {
                    bulk_alt = true;
                }
            });
            if bulk_alt {
                editor.open_alt_text_dialog();
            }
            show_contrast_section(editor, ui);
        }
    }
}

fn show_focus_order_section(editor: &mut Editor, ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    if editor.ui.master_view {
        ui.label(
            RichText::new(tl!("Slide masters have no tab order."))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
        return;
    }
    let Some(slide) = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .cloned()
    else {
        ui.label(
            RichText::new(tl!("Select a slide to edit tab order."))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
        return;
    };

    if editor.ui.a11y_focus_order.slide != slide.id
        || editor.ui.a11y_focus_order.revision != editor.session.revision
    {
        let prev_selected = if editor.ui.a11y_focus_order.slide == slide.id {
            editor.ui.a11y_focus_order.selected
        } else {
            None
        };
        let items = crate::focus_order::grouped_items(&slide, focus_order_candidates(&slide));
        let selected = prev_selected.filter(|&i| i < items.len());
        let mut next = crate::focus_order::FocusOrderState::default();
        next.slide = slide.id.clone();
        next.revision = editor.session.revision;
        next.items = items;
        next.selected = selected;
        editor.ui.a11y_focus_order = next;
    }

    if editor.ui.a11y_focus_order.items.is_empty() {
        ui.label(
            RichText::new(tl!("Nothing on this slide can take keyboard focus."))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
        return;
    }

    crate::focus_order::draw_rows(ui, &mut editor.ui.a11y_focus_order, &slide);
    ui.add_space(6.0);

    ui.horizontal_wrapped(|ui| {
        let state = &mut editor.ui.a11y_focus_order;
        let selected = state.selected;
        if ui
            .add_enabled(
                selected.is_some_and(|i| state.can_move_up(i)),
                egui::Button::new(tl!("Move Up")),
            )
            .on_disabled_hover_text(tl!("Select a row below the first row of its layer"))
            .clicked()
            && let Some(i) = selected
        {
            state.move_up(i);
        }
        if ui
            .add_enabled(
                selected.is_some_and(|i| state.can_move_down(i)),
                egui::Button::new(tl!("Move Down")),
            )
            .on_disabled_hover_text(tl!("Select a row above the last row of its layer"))
            .clicked()
            && let Some(i) = selected
        {
            state.move_down(i);
        }
        if ui.button(tl!("Reset to default order")).clicked() {
            state.reset_to_default(&slide);
        }
    });

    if editor.ui.a11y_focus_order.dirty {
        let steps = editor.ui.a11y_focus_order.steps();
        editor.ui.a11y_focus_order.dirty = false;
        editor.ui.a11y_focus_order.cleared = false;
        if !steps.is_empty() {
            if editor.run_batch(&steps).is_some() {
                editor.ui.a11y_focus_order.revision = editor.session.revision;
            } else {
                editor.ui.a11y_focus_order.items =
                    crate::focus_order::grouped_items(&slide, focus_order_candidates(&slide));
                editor.ui.a11y_focus_order.selected = editor
                    .ui
                    .a11y_focus_order
                    .selected
                    .filter(|&i| i < editor.ui.a11y_focus_order.items.len());
                editor.ui.a11y_focus_order.revision = u64::MAX;
            }
        }
    }
}

fn show_contrast_section(editor: &Editor, ui: &mut Ui) {
    let p = coursecraft_render::palette(ui.ctx());
    let selection = (!editor.selection.is_multi())
        .then(|| {
            let slide = editor.session.course.slide(&editor.selection.slide)?;
            let obj_id = editor.selection.object.as_ref()?;
            Some((slide, obj_id))
        })
        .flatten();

    let Some((slide, obj_id)) = selection else {
        ui.label(
            RichText::new(tl!("Select an object to check its text contrast."))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
        return;
    };

    let check = check_selection_contrast(&editor.session.course, slide, obj_id);

    let (badge_text, badge_color) = match &check.status {
        ContrastStatus::Pass => (tl!("Pass"), p.success),
        ContrastStatus::Fail => (tl!("Fail"), p.danger),
        ContrastStatus::Unknown { .. } => (tl!("Unknown"), p.text_secondary),
    };
    inspector_row(ui, "Check contrast", |ui| {
        ui.label(RichText::new(badge_text).strong().color(badge_color));
    });

    if let (Some(fg), Some(bg)) = (check.foreground, check.background) {
        inspector_row(ui, "Foreground", |ui| {
            draw_swatch(ui, fg, p.border_strong);
            ui.label(
                RichText::new(format!("#{:02X}{:02X}{:02X}", fg.r, fg.g, fg.b))
                    .size(coursecraft_render::SIZE_SMALL),
            );
        });
        inspector_row(ui, "Background", |ui| {
            draw_swatch(ui, bg, p.border_strong);
            ui.label(
                RichText::new(format!("#{:02X}{:02X}{:02X}", bg.r, bg.g, bg.b))
                    .size(coursecraft_render::SIZE_SMALL),
            );
        });
    }

    if let Some(ratio) = check.ratio {
        inspector_row(ui, "Ratio", |ui| {
            ui.label(format!("{ratio:.1} : 1"));
        });
        let size_kind = if check.large_text {
            tl!("large text")
        } else {
            tl!("normal text")
        };
        inspector_row(ui, "Required", |ui| {
            ui.label(format!("{:.1} : 1 ({size_kind})", check.required_ratio));
        });
    }

    if let ContrastStatus::Unknown { reason } = &check.status {
        ui.add_space(4.0);
        ui.label(
            RichText::new(tl!(reason.as_str()))
                .color(p.text_secondary)
                .size(coursecraft_render::SIZE_SMALL),
        );
    }
}

fn draw_swatch(ui: &mut Ui, rgba: Rgba, border: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(3),
        Color32::from_rgba_unmultiplied(rgba.r, rgba.g, rgba.b, rgba.a),
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
}
