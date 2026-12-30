//! Properties › Object › Accessibility and Properties › Slide › Accessibility
//! (`docs/ui/panels.md`). Object: the text alternative (Description) and the decorative
//! flag, with the object's focus order and Bulk alt text… under More…. Slide: the slide's
//! focus and tab order, with the contrast check of the selected object under More….
//! Image alt text and a hotspot's accessible name stay with their Picture and kind rows.

use coursecraft_course::{ContrastStatus, ObjectKind, Rgba, check_selection_contrast};
use coursecraft_render::focus_order_candidates;
use egui::{Color32, CornerRadius, RichText, Stroke, TextEdit, Ui};
use serde_json::{Value as Json, json};

use super::{SectionRows, inspector_row, is_committed};
use crate::Editor;

/// Trimmed text, or null (which clears the field) when nothing is left.
fn text_or_null(text: &str) -> Json {
    match text.trim() {
        "" => Json::Null,
        text => Json::String(text.to_owned()),
    }
}

/// The command that sets (or clears) the text alternative of one state.
pub(super) fn state_description_action(
    slide: &str,
    object: &str,
    state: &str,
    text: &str,
) -> (&'static str, Json) {
    (
        "object.patch_state",
        json!({
            "slide": slide,
            "object": object,
            "name": state,
            "patch": { "description": text_or_null(text) },
        }),
    )
}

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
    // While a state is edited the Description row holds that state's own text.
    let edit_state = editor
        .ui
        .editing_state
        .as_ref()
        .filter(|s| s.is_custom() && s.slide_id == slide.id && s.object_id == obj.id)
        .and_then(|s| obj.states.iter().find(|state| state.name == s.state_name));
    let desc_field = match edit_state {
        Some(state) => format!("state/{}/description", state.name),
        None => "description".to_owned(),
    };
    let desc_unit =
        crate::languages::object_unit_id(&editor.session.course, &slide.id, &obj.id, &desc_field);
    let desc_tr = crate::languages::property_translation(
        editor,
        &desc_unit,
        coursecraft_course::LanguagePart::Slides,
    );
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return;
    };
    let Some(ref obj_id) = editor.selection.object else {
        return;
    };
    let Some((obj, _)) = slide.object(obj_id) else {
        return;
    };
    let edit_state = editor
        .ui
        .editing_state
        .as_ref()
        .filter(|s| s.is_custom() && s.slide_id == slide.id && s.object_id == obj.id)
        .and_then(|s| obj.states.iter().find(|state| state.name == s.state_name));
    let want_focus = editor.ui.focus_a11y_description && !ui.is_sizing_pass();
    let mut consumed_focus = false;
    let props = &mut editor.ui.properties;
    let mut bulk_alt = false;

    match rows {
        SectionRows::Common => {
            inspector_row(ui, "Description", |ui| {
                if matches!(
                    desc_tr,
                    Some(crate::languages::PropertyTranslation::NeedsMainLanguage)
                ) {
                    if want_focus {
                        consumed_focus = true;
                    }
                    crate::languages::show_needs_main_language_notice(ui);
                    return;
                }
                let rem_w = ui.available_width().max(30.0);
                let never_read =
                    edit_state.is_some_and(|state| matches!(state.name.as_str(), "hover" | "down"));
                let mut field = TextEdit::singleline(&mut props.description)
                    .align(egui::Align2::LEFT_CENTER)
                    .id_salt("prop_description");
                if let Some(hint) = desc_tr
                    .as_ref()
                    .and_then(crate::languages::PropertyTranslation::hint)
                {
                    field = field.hint_text(hint);
                } else if edit_state.is_some() {
                    // An empty state keeps the object's own text: show it as the hint.
                    let own = obj
                        .description
                        .as_deref()
                        .filter(|text| !text.trim().is_empty())
                        .or(match &obj.kind {
                            ObjectKind::Image { alt, .. } => Some(alt.as_str()),
                            _ => None,
                        })
                        .unwrap_or_default();
                    field = field.hint_text(own.to_owned());
                }
                let r = ui
                    .add_enabled_ui(!never_read, |ui| {
                        crate::widgets::text_field_sized(
                            ui,
                            [rem_w, coursecraft_render::CONTROL_COMPACT],
                            field,
                        )
                    })
                    .inner
                    .on_disabled_hover_text(tl!(
                        "Screen readers do not read hover and pressed looks."
                    ));
                if want_focus {
                    if !never_read {
                        r.request_focus();
                    }
                    consumed_focus = true;
                }
                if let Some(crate::languages::PropertyTranslation::Unit {
                    language,
                    unit_id,
                    value,
                    source,
                }) = &desc_tr
                {
                    if is_committed(&r, ui) && props.description != *value {
                        actions_to_run.push(crate::languages::set_property_translation_action(
                            language,
                            unit_id,
                            source,
                            &props.description,
                        ));
                    }
                    return;
                }
                let current = match edit_state {
                    Some(state) => state.description.as_deref().unwrap_or(""),
                    None => obj.description.as_deref().unwrap_or(""),
                };
                if is_committed(&r, ui) && props.description.trim() != current {
                    actions_to_run.push(match edit_state {
                        Some(state) => state_description_action(
                            &slide.id,
                            &obj.id,
                            &state.name,
                            &props.description,
                        ),
                        None => (
                            "object.update",
                            json!({
                                "slide": slide.id,
                                "object": obj.id,
                                "description": text_or_null(&props.description),
                            }),
                        ),
                    });
                }
            });
            inspector_row(ui, "Decorative", |ui| {
                if crate::widgets::checkbox(ui, &mut props.decorative, "").changed() {
                    actions_to_run.push((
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
                    actions_to_run.push((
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
                    actions_to_run.push((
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
            let wanted = coursecraft_course::phone_column_wanted(&editor.session.course, slide);
            show_phone_rows(ui, &slide.id, obj, wanted, actions_to_run);
        }
    }

    if consumed_focus {
        editor.ui.focus_a11y_description = false;
    }
    if bulk_alt {
        editor.open_alt_text_dialog();
    }
}

/// What the object does where the slide becomes a column on a phone.
fn show_phone_rows(
    ui: &mut Ui,
    slide: &str,
    object: &coursecraft_course::Object,
    wanted: bool,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let current = object.phone.unwrap_or_default();
    let mut phone = current;
    ui.add_enabled_ui(wanted, |ui| {
        inspector_row(ui, "Hide on phones", |ui| {
            crate::widgets::checkbox(ui, &mut phone.hide, "");
        });
        inspector_row(ui, "Keep with the next", |ui| {
            crate::widgets::checkbox(ui, &mut phone.keep_with_next, "").on_hover_text(tl!(
                "On a phone this object and the one after it stay together."
            ));
        });
        inspector_row(ui, "Place on phones", |ui| {
            let id = ui.make_persistent_id(("prop_phone_order", object.id.as_str()));
            let place = u32::from(phone.order.unwrap_or(0));
            let (_, committed) = crate::grid_panel::committed_drag(ui, id, place, |drag| {
                drag.speed(1.0)
                    .range(0..=u32::from(coursecraft_course::MAX_PHONE_ORDER))
            });
            if let Some(place) = committed {
                // 0 leaves the place to the reading order.
                phone.order = u16::try_from(place).ok().filter(|place| *place > 0);
            }
            if ui
                .add_enabled(phone.order.is_some(), egui::Button::new(tl!("Clear")))
                .on_disabled_hover_text(tl!("The object follows the reading order"))
                .clicked()
            {
                phone.order = None;
            }
        });
    })
    .response
    .on_disabled_hover_text(tl!("Turn on Phone layout in the Player window first"));
    if phone != current {
        actions_to_run.push((
            "object.update",
            json!({ "slide": slide, "object": object.id, "phone": phone }),
        ));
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
