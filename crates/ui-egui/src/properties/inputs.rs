use super::{
    PropertiesState, inspector_row, inspector_section_header, inspector_separator, is_committed,
    show_color_field,
};
use coursecraft_course::{Align, Course, MarkerLabelSide, ObjectKind, TimerFormat, VAlign};
use egui::{DragValue, RichText, TextEdit, Ui, vec2};
use serde_json::Value as Json;

pub(super) fn show_drag_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide: &coursecraft_course::Slide,
    obj: &coursecraft_course::Object,
    with_header: bool,
    actions: &mut Vec<(&'static str, Json)>,
) {
    // Question widgets are not allowed to be draggable
    let is_question_widget = slide.question.as_ref().is_some_and(|q| match q.kind {
        coursecraft_course::QuestionKind::Hotspot => q.hotspot_image.as_deref() == Some(&obj.id),
        coursecraft_course::QuestionKind::DragDrop => {
            q.drag_items.iter().any(|d| d.item == obj.id)
                || q.drop_targets.iter().any(|t| t == &obj.id)
        }
        _ => false,
    });
    if is_question_widget {
        return;
    }

    let mut drag_changed = false;
    if with_header {
        inspector_separator(ui);
        inspector_section_header(ui, "Draggable");
    }

    inspector_row(ui, "Draggable", |ui| {
        let response = crate::widgets::checkbox(ui, &mut props.drag_enabled, "");
        props.drag_toggle_rect = Some(response.rect);
        if response.changed() {
            drag_changed = true;
        }
    });

    if props.drag_enabled {
        inspector_row(ui, "Snap to centre", |ui| {
            if crate::widgets::checkbox(ui, &mut props.drag.snap, "").changed() {
                drag_changed = true;
            }
        });
        inspector_row(ui, "Return on miss", |ui| {
            if crate::widgets::checkbox(ui, &mut props.drag.return_on_miss, "").changed() {
                drag_changed = true;
            }
        });

        // Target list with available objects on the slide.
        inspector_row(ui, "Targets", |ui| {
            ui.vertical(|ui| {
                for candidate in slide
                    .objects
                    .iter()
                    .chain(slide.layers.iter().flat_map(|layer| layer.objects.iter()))
                {
                    if candidate.id == obj.id {
                        continue;
                    }
                    let mut is_target = props.drag.targets.iter().any(|t| t == &candidate.id);
                    let label = crate::triggers::object_label(slide, &candidate.id);
                    if crate::widgets::checkbox(ui, &mut is_target, label).changed() {
                        if is_target {
                            if !props.drag.targets.iter().any(|t| t == &candidate.id) {
                                props.drag.targets.push(candidate.id.clone());
                            }
                        } else {
                            props.drag.targets.retain(|t| t != &candidate.id);
                        }
                        drag_changed = true;
                    }
                }
            });
        });
    }

    if drag_changed {
        let drag_val = if props.drag_enabled {
            serde_json::to_value(&props.drag).unwrap_or(Json::Null)
        } else {
            Json::Null
        };
        actions.push((
            "object.set_drag",
            serde_json::json!({
                "slide": slide.id,
                "object": obj.id,
                "drag": drag_val,
            }),
        ));
    }
}

#[allow(clippy::cognitive_complexity)]
/// Build the `object.set_input` patch for an input's current inspector buffers.
pub(crate) fn input_patch(kind: &ObjectKind, props: &PropertiesState) -> Json {
    let translated = props.input_text_translated;
    match kind {
        ObjectKind::TextEntry { placeholder, .. } => serde_json::json!({
            "variable": props.input_variable,
            "placeholder": if translated { placeholder } else { &props.input_placeholder },
            "multiline": props.input_multiline,
            "max_chars": props.input_max_chars,
        }),
        ObjectKind::Slider { .. } => serde_json::json!({
            "variable": props.input_variable,
            "min": props.input_min,
            "max": props.input_max,
            "step": props.input_step,
            "orientation": props.input_orientation,
            "handle_size": props.input_handle_size,
        }),
        ObjectKind::Dial { .. } => serde_json::json!({
            "variable": props.input_variable,
            "min": props.input_min,
            "max": props.input_max,
            "step": props.input_step,
            "start_angle": props.input_start_angle,
            "end_angle": props.input_end_angle,
        }),
        ObjectKind::Checkbox { label, .. } => serde_json::json!({
            "variable": props.input_variable,
            "label": if translated { label } else { &props.input_label },
        }),
        ObjectKind::RadioGroup { .. } => {
            let patched_options = props
                .input_options
                .iter()
                .enumerate()
                .map(|(i, opt)| coursecraft_course::RadioOption {
                    value: opt.value.clone(),
                    label: props
                        .input_option_main
                        .get(i)
                        .and_then(Clone::clone)
                        .unwrap_or_else(|| opt.label.clone()),
                })
                .collect::<Vec<_>>();
            serde_json::json!({
                "variable": props.input_variable,
                "options": patched_options,
            })
        }
        _ => Json::Null,
    }
}

fn unique_input_variable_name(course: &Course, kind: &ObjectKind, object_name: &str) -> String {
    let base: String = object_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let base = if base.trim_matches('_').is_empty() {
        match kind {
            ObjectKind::TextEntry { .. } => "text_entry",
            ObjectKind::Slider { .. } => "slider",
            ObjectKind::Dial { .. } => "dial",
            ObjectKind::Checkbox { .. } => "checkbox",
            ObjectKind::RadioGroup { .. } => "radio",
            _ => "input",
        }
        .to_owned()
    } else {
        base
    };
    if course.variable(&base).is_none() {
        return base;
    }
    (2u64..)
        .map(|n| format!("{base}{n}"))
        .find(|name| course.variable(name).is_none())
        .unwrap_or_else(|| format!("{base}2"))
}

fn default_input_value(kind: &ObjectKind) -> coursecraft_course::Value {
    match kind {
        ObjectKind::Slider { min, .. } | ObjectKind::Dial { min, .. } => {
            coursecraft_course::Value::Number(*min)
        }
        ObjectKind::Checkbox { .. } => coursecraft_course::Value::Bool(false),
        _ => coursecraft_course::Value::Text(String::new()),
    }
}

fn commit_input_patch(
    props: &PropertiesState,
    kind: &ObjectKind,
    slide_id: &str,
    object_id: &str,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    *action_to_run = Some((
        "object.set_input",
        serde_json::json!({
            "slide": slide_id,
            "object": object_id,
            "patch": input_patch(kind, props),
        }),
    ));
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show_input_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    course: &Course,
    slide_id: &str,
    object_id: &str,
    object_name: &str,
    kind: &ObjectKind,
    lang: Option<crate::languages::PropertyLanguage<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let required = kind
        .input_variable()
        .map(|(_, value_kind)| value_kind)
        .unwrap_or(coursecraft_course::ValueKind::Text);
    let mut action_to_run: Option<(&'static str, Json)> = None;
    let mut create_variable = false;

    inspector_row(ui, "Variable", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let label = if props.input_variable.is_empty() {
            tl!("Choose…").to_owned()
        } else {
            props.input_variable.clone()
        };
        let combo = crate::widgets::styled_combo(ui, "prop_input_variable", rem_w)
            .selected_text(label)
            .show_ui(ui, |ui| {
                for variable in &course.variables {
                    if variable.value.kind() != required {
                        continue;
                    }
                    if ui
                        .selectable_value(
                            &mut props.input_variable,
                            variable.name.clone(),
                            &variable.name,
                        )
                        .clicked()
                    {
                        commit_input_patch(props, kind, slide_id, object_id, &mut action_to_run);
                    }
                }
                ui.separator();
                if ui.button(tl!("New variable…")).clicked() {
                    create_variable = true;
                }
            });
        props.input_variable_rect = Some(combo.response.rect);
    });
    if create_variable {
        let name = unique_input_variable_name(course, kind, object_name);
        let value = default_input_value(kind);
        let mut patch = input_patch(kind, props);
        patch["variable"] = Json::String(name.clone());
        actions.push((
            "variable.add",
            serde_json::json!({ "name": name, "value": value }),
        ));
        actions.push((
            "object.set_input",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "patch": patch,
            }),
        ));
        props.input_variable = name;
    }

    match kind {
        ObjectKind::TextEntry { .. } => {
            let placeholder_tr = lang.and_then(|l| l.object(slide_id, object_id, "placeholder"));
            inspector_row(ui, "Placeholder", |ui| match &placeholder_tr {
                Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                    crate::languages::show_needs_main_language_notice(ui);
                }
                Some(
                    tr @ crate::languages::PropertyTranslation::Unit {
                        language,
                        unit_id,
                        value,
                        source,
                    },
                ) => {
                    let rem_w = ui.available_width().max(30.0);
                    let mut edit = TextEdit::singleline(&mut props.input_placeholder)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt("prop_input_placeholder");
                    if let Some(hint) = tr.hint() {
                        edit = edit.hint_text(hint);
                    }
                    let r = crate::widgets::text_field_sized(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        edit,
                    );
                    if is_committed(&r, ui) && props.input_placeholder != *value {
                        action_to_run = Some(crate::languages::set_property_translation_action(
                            language,
                            unit_id,
                            source,
                            &props.input_placeholder,
                        ));
                    }
                }
                None => {
                    let rem_w = ui.available_width().max(30.0);
                    let r = crate::widgets::text_field_sized(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        TextEdit::singleline(&mut props.input_placeholder)
                            .align(egui::Align2::LEFT_CENTER)
                            .id_salt("prop_input_placeholder"),
                    );
                    if is_committed(&r, ui) {
                        commit_input_patch(props, kind, slide_id, object_id, &mut action_to_run);
                    }
                }
            });
            inspector_row(ui, "Multiline", |ui| {
                if crate::widgets::checkbox(ui, &mut props.input_multiline, "").changed() {
                    commit_input_patch(props, kind, slide_id, object_id, &mut action_to_run);
                }
            });
            inspector_row(ui, "Max chars", |ui| {
                let r = ui.add(
                    DragValue::new(&mut props.input_max_chars)
                        .speed(1.0)
                        .range(0..=coursecraft_course::MAX_INPUT_CHARS),
                );
                if crate::grid_panel::drag_committed(ui, &r) {
                    commit_input_patch(props, kind, slide_id, object_id, &mut action_to_run);
                }
            });
        }
        ObjectKind::Slider { .. } => {
            show_number_range(ui, props, kind, slide_id, object_id, &mut action_to_run);
            inspector_row(ui, "Direction", |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_value(
                            &mut props.input_orientation,
                            coursecraft_course::Orientation::Horizontal,
                            tl!("Horizontal"),
                        )
                        .clicked()
                    {
                        commit_input_patch(props, kind, slide_id, object_id, &mut action_to_run);
                    }
                    if ui
                        .selectable_value(
                            &mut props.input_orientation,
                            coursecraft_course::Orientation::Vertical,
                            tl!("Vertical"),
                        )
                        .clicked()
                    {
                        commit_input_patch(props, kind, slide_id, object_id, &mut action_to_run);
                    }
                });
            });
            inspector_row(ui, "Handle size", |ui| {
                let r = ui.add(
                    DragValue::new(&mut props.input_handle_size)
                        .speed(1.0)
                        .range(
                            coursecraft_course::MIN_SLIDER_HANDLE_SIZE
                                ..=coursecraft_course::MAX_SLIDER_HANDLE_SIZE,
                        )
                        .suffix(" px"),
                );
                if crate::grid_panel::drag_committed(ui, &r) {
                    commit_input_patch(props, kind, slide_id, object_id, &mut action_to_run);
                }
            });
        }
        ObjectKind::Dial {
            start_angle,
            end_angle,
            ..
        } => {
            show_number_range(ui, props, kind, slide_id, object_id, &mut action_to_run);
            inspector_row(ui, "Start angle", |ui| {
                let r = ui.add(
                    DragValue::new(&mut props.input_start_angle)
                        .speed(1.0)
                        .range(-360.0..=360.0)
                        .suffix("°"),
                );
                let valid = props.input_start_angle.is_finite()
                    && (props.input_start_angle - *start_angle).abs() > f32::EPSILON;
                match crate::drag_preview::track_drag_value(
                    ui,
                    &r,
                    &mut props.input_start_angle,
                    *start_angle,
                ) {
                    crate::drag_preview::DragPhase::Preview if valid => {
                        crate::drag_preview::submit_preview(
                            ui.ctx(),
                            r.id,
                            slide_id,
                            vec![(
                                "object.set_input",
                                serde_json::json!({
                                    "slide": slide_id,
                                    "object": object_id,
                                    "patch": input_patch(kind, props),
                                }),
                            )],
                        );
                    }
                    crate::drag_preview::DragPhase::Preview => {
                        crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
                    }
                    crate::drag_preview::DragPhase::Commit if valid => {
                        commit_input_patch(props, kind, slide_id, object_id, &mut action_to_run);
                    }
                    _ => {}
                }
            });
            inspector_row(ui, "End angle", |ui| {
                let r = ui.add(
                    DragValue::new(&mut props.input_end_angle)
                        .speed(1.0)
                        .range(-360.0..=360.0)
                        .suffix("°"),
                );
                let valid = props.input_end_angle.is_finite()
                    && (props.input_end_angle - *end_angle).abs() > f32::EPSILON;
                match crate::drag_preview::track_drag_value(
                    ui,
                    &r,
                    &mut props.input_end_angle,
                    *end_angle,
                ) {
                    crate::drag_preview::DragPhase::Preview if valid => {
                        crate::drag_preview::submit_preview(
                            ui.ctx(),
                            r.id,
                            slide_id,
                            vec![(
                                "object.set_input",
                                serde_json::json!({
                                    "slide": slide_id,
                                    "object": object_id,
                                    "patch": input_patch(kind, props),
                                }),
                            )],
                        );
                    }
                    crate::drag_preview::DragPhase::Preview => {
                        crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
                    }
                    crate::drag_preview::DragPhase::Commit if valid => {
                        commit_input_patch(props, kind, slide_id, object_id, &mut action_to_run);
                    }
                    _ => {}
                }
            });
        }
        ObjectKind::Checkbox { .. } => {
            let label_tr = lang.and_then(|l| l.object(slide_id, object_id, "label"));
            inspector_row(ui, "Label", |ui| match &label_tr {
                Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                    crate::languages::show_needs_main_language_notice(ui);
                }
                Some(
                    tr @ crate::languages::PropertyTranslation::Unit {
                        language,
                        unit_id,
                        value,
                        source,
                    },
                ) => {
                    let rem_w = ui.available_width().max(30.0);
                    let mut edit = TextEdit::singleline(&mut props.input_label)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt("prop_input_label");
                    if let Some(hint) = tr.hint() {
                        edit = edit.hint_text(hint);
                    }
                    let r = crate::widgets::text_field_sized(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        edit,
                    );
                    if is_committed(&r, ui) && props.input_label != *value {
                        action_to_run = Some(crate::languages::set_property_translation_action(
                            language,
                            unit_id,
                            source,
                            &props.input_label,
                        ));
                    }
                }
                None => {
                    let rem_w = ui.available_width().max(30.0);
                    let r = crate::widgets::text_field_sized(
                        ui,
                        [rem_w, coursecraft_render::CONTROL_COMPACT],
                        TextEdit::singleline(&mut props.input_label)
                            .align(egui::Align2::LEFT_CENTER)
                            .id_salt("prop_input_label"),
                    );
                    if is_committed(&r, ui) {
                        commit_input_patch(props, kind, slide_id, object_id, &mut action_to_run);
                    }
                }
            });
        }
        ObjectKind::RadioGroup { .. } => {
            show_radio_options(
                ui,
                props,
                course,
                kind,
                slide_id,
                object_id,
                lang,
                actions,
                &mut action_to_run,
            );
        }
        _ => {}
    }
    if let Some(action) = action_to_run {
        actions.push(action);
    }
}

pub(super) fn show_marker_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    object_id: &str,
    lang: Option<crate::languages::PropertyLanguage<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    show_marker_label_controls(ui, props, slide_id, &[object_id], actions);
    let title_tr = lang.and_then(|l| l.object(slide_id, object_id, "title"));
    let body_tr = lang.and_then(|l| l.object(slide_id, object_id, "body"));
    inspector_row(ui, "Title", |ui| match &title_tr {
        Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
            crate::languages::show_needs_main_language_notice(ui);
        }
        Some(
            tr @ crate::languages::PropertyTranslation::Unit {
                language,
                unit_id,
                value,
                source,
            },
        ) => {
            let rem_w = ui.available_width().max(30.0);
            let mut edit = TextEdit::singleline(&mut props.marker_title)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt("prop_marker_title");
            if let Some(hint) = tr.hint() {
                edit = edit.hint_text(hint);
            }
            let r = crate::widgets::text_field_sized(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                edit,
            );
            props.marker_title_rect = Some(r.rect);
            if is_committed(&r, ui) && props.marker_title != *value {
                actions.push(crate::languages::set_property_translation_action(
                    language,
                    unit_id,
                    source,
                    &props.marker_title,
                ));
            }
        }
        None => {
            let rem_w = ui.available_width().max(30.0);
            let r = crate::widgets::text_field_sized(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT],
                TextEdit::singleline(&mut props.marker_title)
                    .align(egui::Align2::LEFT_CENTER)
                    .id_salt("prop_marker_title"),
            );
            props.marker_title_rect = Some(r.rect);
            if is_committed(&r, ui) {
                actions.push((
                    "object.set_marker",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "patch": { "title": props.marker_title },
                    }),
                ));
            }
        }
    });
    inspector_row(ui, "Body", |ui| match &body_tr {
        Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
            crate::languages::show_needs_main_language_notice(ui);
        }
        Some(
            tr @ crate::languages::PropertyTranslation::Unit {
                language,
                unit_id,
                value,
                source,
            },
        ) => {
            let rem_w = ui.available_width().max(30.0);
            let mut edit = TextEdit::multiline(&mut props.marker_body).id_salt("prop_marker_body");
            if let Some(hint) = tr.hint() {
                edit = edit.hint_text(hint);
            }
            let r = crate::widgets::text_field_sized(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT * 2.0],
                edit,
            );
            if r.lost_focus() && props.marker_body != *value {
                actions.push(crate::languages::set_property_translation_action(
                    language,
                    unit_id,
                    source,
                    &props.marker_body,
                ));
            }
        }
        None => {
            let rem_w = ui.available_width().max(30.0);
            let r = crate::widgets::text_field_sized(
                ui,
                [rem_w, coursecraft_render::CONTROL_COMPACT * 2.0],
                TextEdit::multiline(&mut props.marker_body).id_salt("prop_marker_body"),
            );
            if r.lost_focus() {
                actions.push((
                    "object.set_marker",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "patch": { "body": props.marker_body },
                    }),
                ));
            }
        }
    });
    inspector_row(ui, "Icon", |ui| {
        props.marker_icon_rects.clear();
        ui.horizontal_wrapped(|ui| {
            for (icon, label) in [
                (coursecraft_course::MarkerIcon::Info, tl!("Info")),
                (coursecraft_course::MarkerIcon::Plus, tl!("Plus")),
                (coursecraft_course::MarkerIcon::Question, tl!("Question")),
                (coursecraft_course::MarkerIcon::Star, tl!("Star")),
                (coursecraft_course::MarkerIcon::Pin, tl!("Pin")),
            ] {
                let selected = props.marker_icon == icon;
                let response = ui.selectable_label(selected, label);
                props.marker_icon_rects.push(response.rect);
                if response.clicked() {
                    props.marker_icon = icon;
                    let icon = serde_json::to_value(icon).unwrap_or(Json::Null);
                    actions.push((
                        "object.set_marker",
                        serde_json::json!({
                            "slide": slide_id,
                            "object": object_id,
                            "patch": { "icon": icon },
                        }),
                    ));
                }
            }
        });
    });
    inspector_row(ui, "Theme colour", |ui| {
        if crate::widgets::checkbox(
            ui,
            &mut props.marker_use_theme_color,
            tl!("Use theme accent"),
        )
        .changed()
        {
            let color = if props.marker_use_theme_color {
                Json::Null
            } else {
                Json::String(props.marker_color.clone())
            };
            actions.push((
                "object.set_marker",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "patch": { "color": color },
                }),
            ));
        }
    });
    if !props.marker_use_theme_color {
        let (response, valid) =
            show_color_field(ui, "Colour", &mut props.marker_color, "prop_marker_color");
        if is_committed(&response, ui) && valid {
            actions.push((
                "object.set_marker",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "patch": { "color": props.marker_color },
                }),
            ));
        }
    }
}

pub(super) fn show_marker_label_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide: &str,
    objects: &[impl AsRef<str>],
    actions: &mut Vec<(&'static str, Json)>,
) {
    use crate::drag_preview::{DragPhase, clear_preview_for, submit_preview, track_drag_value};

    let ids: Vec<&str> = objects.iter().map(AsRef::as_ref).collect();
    let command = |patch: Json| {
        let params = if let [object] = ids.as_slice() {
            serde_json::json!({ "slide": slide, "object": object, "patch": patch })
        } else {
            serde_json::json!({ "slide": slide, "objects": ids, "patch": patch })
        };
        ("object.set_marker", params)
    };
    let width = if ids.len() > 1 {
        props.multi_marker_width
    } else {
        Some((!props.marker_label_width_auto).then_some(props.marker_label_width))
    };
    let auto_mixed = ids.len() > 1 && props.multi_marker_width_auto_mixed;
    let side = if ids.len() > 1 {
        props.multi_marker_side
    } else {
        Some(props.marker_label_side)
    };

    ui.push_id((slide, ids.as_slice()), |ui| {
        inspector_row(ui, "Label width", |ui| {
            ui.horizontal(|ui| {
                let mut auto = width == Some(None);
                let toggle =
                    crate::widgets::checkbox_indeterminate(ui, &mut auto, tl!("Auto"), auto_mixed);
                ui.ctx().accesskit_node_builder(toggle.id, |node| {
                    node.set_label(tl!("Automatic marker label width"));
                    if auto_mixed {
                        node.set_toggled(egui::accesskit::Toggled::Mixed);
                    }
                });
                let toggled = toggle.changed();
                if toggled {
                    let width = (!auto).then(|| props.marker_label_width.clamp(80.0, 800.0));
                    actions.push(command(serde_json::json!({ "label_width": width })));
                }
                #[cfg(test)]
                {
                    props.marker_width_rect = None;
                }
                if !auto {
                    if width.is_none() {
                        ui.label(tl!("Mixed"));
                    }
                    let original = props.marker_label_width;
                    let was_draft = props.marker_width_draft.is_some();
                    let mut value = props.marker_width_draft.unwrap_or(original);
                    let enter_key = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let response = ui.add(
                        DragValue::new(&mut value)
                            .range(80.0..=800.0)
                            .speed(2.0)
                            .suffix(tl!(" px"))
                            .update_while_editing(false),
                    );
                    ui.ctx().accesskit_node_builder(response.id, |node| {
                        node.set_label(tl!("Marker label width"));
                    });
                    #[cfg(test)]
                    {
                        props.marker_width_rect = Some(response.rect);
                    }
                    let enter_pressed = enter_key
                        && !response.gained_focus()
                        && (response.has_focus() || response.lost_focus());
                    let phase = track_drag_value(ui, &response, &mut value, original);
                    let committed = value.clamp(80.0, 800.0);
                    let changed = value.is_finite() && Some(Some(committed)) != width;
                    props.marker_width_draft = None;
                    if changed && !toggled {
                        match phase {
                            DragPhase::Preview
                                if was_draft || value != original || response.changed() =>
                            {
                                props.marker_width_draft = Some(committed);
                                submit_preview(
                                    ui.ctx(),
                                    response.id,
                                    slide,
                                    vec![command(serde_json::json!({ "label_width": committed }))],
                                );
                            }
                            DragPhase::Commit
                                if was_draft
                                    || enter_pressed
                                    || value != original
                                    || response.changed() =>
                            {
                                actions
                                    .push(command(serde_json::json!({ "label_width": committed })));
                            }
                            _ => {}
                        }
                    } else {
                        clear_preview_for(ui.ctx(), response.id);
                    }
                } else {
                    props.marker_width_draft = None;
                }
            });
        });
        inspector_row(ui, "Label position", |ui| {
            if let Some(side) = marker_label_position(ui, side) {
                actions.push(command(serde_json::json!({ "label_side": side })));
            }
        });
    });
}

fn marker_label_position(
    ui: &mut Ui,
    side: Option<Option<MarkerLabelSide>>,
) -> Option<Option<MarkerLabelSide>> {
    use MarkerLabelSide::{Bottom, BottomLeft, BottomRight, Left, Right, Top, TopLeft, TopRight};
    ui.horizontal(|ui| {
        let mut picked = None;
        ui.vertical(|ui| {
            let auto = ui
                .selectable_label(side == Some(None), tl!("Auto"))
                .on_hover_text(tl!("Automatic marker label position"));
            ui.ctx().accesskit_node_builder(auto.id, |node| {
                node.set_label(tl!("Automatic marker label position"));
            });
            if auto.clicked() {
                picked = Some(None);
            }
            if side.is_none() {
                ui.label(tl!("Mixed"));
            }
        });
        let cells = [
            Some((TopLeft, vec2(-1.0, -1.0), tl!("Top left"))),
            Some((Top, vec2(0.0, -1.0), tl!("Top"))),
            Some((TopRight, vec2(1.0, -1.0), tl!("Top right"))),
            Some((Left, vec2(-1.0, 0.0), tl!("Left"))),
            None,
            Some((Right, vec2(1.0, 0.0), tl!("Right"))),
            Some((BottomLeft, vec2(-1.0, 1.0), tl!("Bottom left"))),
            Some((Bottom, vec2(0.0, 1.0), tl!("Bottom"))),
            Some((BottomRight, vec2(1.0, 1.0), tl!("Bottom right"))),
        ];
        let mut buttons = [None; 9];
        let mut keyboard_target = None;
        let size = vec2(24.0, 24.0);
        ui.vertical(|ui| {
            for (row, cells) in cells.chunks(3).enumerate() {
                ui.horizontal(|ui| {
                    for (col, cell) in cells.iter().enumerate() {
                        let Some((direction, towards, label)) = *cell else {
                            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                            ui.painter().circle_filled(
                                rect.center(),
                                4.0,
                                coursecraft_render::palette(ui.ctx()).accent,
                            );
                            continue;
                        };
                        let selected = side == Some(Some(direction));
                        let button = ui
                            .add_sized(
                                size,
                                egui::Button::selectable(selected, crate::glyphs::arrow(towards)),
                            )
                            .on_hover_text(label);
                        ui.ctx().accesskit_node_builder(button.id, |node| {
                            node.set_label(label);
                            node.set_toggled(if selected {
                                egui::accesskit::Toggled::True
                            } else {
                                egui::accesskit::Toggled::False
                            });
                        });
                        buttons[row * 3 + col] = Some(button.id);
                        if button.clicked() {
                            picked = Some(Some(direction));
                        }
                        if button.has_focus() {
                            ui.memory_mut(|memory| {
                                memory.set_focus_lock_filter(
                                    button.id,
                                    egui::EventFilter {
                                        horizontal_arrows: true,
                                        vertical_arrows: true,
                                        ..Default::default()
                                    },
                                )
                            });
                            keyboard_target = ui.input(|input| {
                                [
                                    (egui::Key::ArrowLeft, col, true, false),
                                    (egui::Key::ArrowRight, col, true, true),
                                    (egui::Key::ArrowUp, row, false, false),
                                    (egui::Key::ArrowDown, row, false, true),
                                ]
                                .into_iter()
                                .find_map(
                                    |(key, at, horizontal, forward)| {
                                        if !input.key_pressed(key) {
                                            return None;
                                        }
                                        let step = if forward { 1 } else { 2 };
                                        let mut next = (at + step) % 3;
                                        if next == 1 && (if horizontal { row } else { col }) == 1 {
                                            next = (next + step) % 3;
                                        }
                                        Some(if horizontal {
                                            row * 3 + next
                                        } else {
                                            next * 3 + col
                                        })
                                    },
                                )
                            });
                        }
                    }
                });
            }
        });
        if let Some(id) = keyboard_target.and_then(|index| buttons[index]) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        picked
    })
    .inner
}

/// The `object.set_timer` patch for a timer's current inspector buffers.
pub(crate) fn timer_patch(props: &PropertiesState) -> Json {
    serde_json::json!({
        "duration_ms": props.timer_duration_ms,
        "format": props.timer_format,
        "autostart": props.timer_autostart,
        "style": {
            "font": props.timer_font,
            "size": props.text_size,
            "color": props.text_color,
            "bold": props.text_bold,
            "italic": props.text_italic,
            "underline": props.text_underline,
            "align": props.text_align,
            "valign": props.text_valign,
        },
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show_timer_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    course: &Course,
    slide_id: &str,
    object_id: &str,
    font_families: &[String],
    system_fonts: Option<&[crate::SystemFontChoice]>,
    font_requests: &mut Vec<crate::EditorRequest>,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let mut action_to_run: Option<(&'static str, Json)> = None;
    let commit = |props: &PropertiesState| -> (&'static str, Json) {
        (
            "object.set_timer",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "patch": timer_patch(props),
            }),
        )
    };
    inspector_row(ui, "Duration", |ui| {
        let orig_dur = match course
            .slide(slide_id)
            .and_then(|s| s.object(object_id))
            .map(|(o, _)| &o.kind)
        {
            Some(ObjectKind::Timer { duration_ms, .. }) => *duration_ms,
            _ => props.timer_duration_ms,
        };
        let r = super::duration_ms_drag(
            ui,
            &mut props.timer_duration_ms,
            1..=coursecraft_course::MAX_TIMER_DURATION_MS,
            0.1,
        );
        props.timer_duration_rect = Some(r.rect);
        let phase =
            crate::drag_preview::track_drag_value(ui, &r, &mut props.timer_duration_ms, orig_dur);
        let changed = props.timer_duration_ms != orig_dur;
        match phase {
            crate::drag_preview::DragPhase::Preview if changed => {
                crate::drag_preview::submit_preview(ui.ctx(), r.id, slide_id, vec![commit(props)]);
            }
            crate::drag_preview::DragPhase::Preview => {
                crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
            }
            crate::drag_preview::DragPhase::Commit if changed => {
                action_to_run = Some(commit(props));
            }
            _ => {}
        }
    });
    inspector_row(ui, "Format", |ui| {
        ui.horizontal(|ui| {
            if ui
                .selectable_value(&mut props.timer_format, TimerFormat::MmSs, tl!("mm:ss"))
                .clicked()
            {
                action_to_run = Some(commit(props));
            }
            if ui
                .selectable_value(
                    &mut props.timer_format,
                    TimerFormat::Seconds,
                    tl!("Seconds"),
                )
                .clicked()
            {
                action_to_run = Some(commit(props));
            }
            if ui
                .selectable_value(&mut props.timer_format, TimerFormat::Hidden, tl!("Hidden"))
                .clicked()
            {
                action_to_run = Some(commit(props));
            }
        });
    });
    inspector_row(ui, "Autostart", |ui| {
        if crate::widgets::checkbox(ui, &mut props.timer_autostart, "").changed() {
            action_to_run = Some(commit(props));
        }
    });
    inspector_row(ui, "Font", |ui| {
        let shown = crate::font_picker::displayed_font(&props.timer_font);
        if let Some(picked) = crate::font_picker::show_font_picker(
            ui,
            "timer",
            &shown,
            None,
            false,
            font_families,
            &mut props.recent_fonts,
            system_fonts,
            &mut props.system_fonts_list_requested,
            &mut props.system_font_search,
            font_requests,
        ) {
            match picked {
                crate::font_picker::FontPickerAction::PickCourseOrRecent {
                    family: name, ..
                } => {
                    if shown != name {
                        props.timer_font = name;
                        action_to_run = Some(commit(props));
                    }
                }
                crate::font_picker::FontPickerAction::PickSystem { family: name, .. } => {
                    props.timer_font = name.clone();
                    action_to_run = Some(commit(props));
                    font_requests.push(crate::EditorRequest::AddSystemFont {
                        family: name,
                        apply: None,
                    });
                }
                crate::font_picker::FontPickerAction::AddFont => {
                    props.add_font_requested = true;
                }
            }
        }
    });
    inspector_row(ui, "Style", |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let bold_tip = crate::menu::tooltip_with_shortcut(
            ui.ctx(),
            tl!("Bold"),
            Some(crate::shortcuts::shortcut_for_action(
                crate::shortcuts::ShortcutAction::Bold,
            )),
        );
        if crate::widgets::mixed_toggle(
            ui,
            RichText::new("B").strong(),
            Some(props.text_bold),
            &bold_tip,
        )
        .clicked()
        {
            props.text_bold = !props.text_bold;
            action_to_run = Some(commit(props));
        }
        let italic_tip = crate::menu::tooltip_with_shortcut(
            ui.ctx(),
            tl!("Italic"),
            Some(crate::shortcuts::shortcut_for_action(
                crate::shortcuts::ShortcutAction::Italic,
            )),
        );
        if crate::widgets::mixed_toggle(
            ui,
            RichText::new("I").italics(),
            Some(props.text_italic),
            &italic_tip,
        )
        .clicked()
        {
            props.text_italic = !props.text_italic;
            action_to_run = Some(commit(props));
        }
        let underline_tip = crate::menu::tooltip_with_shortcut(
            ui.ctx(),
            tl!("Underline"),
            Some(crate::shortcuts::shortcut_for_action(
                crate::shortcuts::ShortcutAction::Underline,
            )),
        );
        if crate::widgets::mixed_toggle(
            ui,
            RichText::new("U").underline(),
            Some(props.text_underline),
            &underline_tip,
        )
        .clicked()
        {
            props.text_underline = !props.text_underline;
            action_to_run = Some(commit(props));
        }
    });
    inspector_row(ui, "Size", |ui| {
        let unit = props.text_unit;
        let size_before = match course
            .slide(slide_id)
            .and_then(|s| s.object(object_id))
            .map(|(o, _)| &o.kind)
        {
            Some(ObjectKind::Timer { style, .. }) => style.size,
            _ => props.text_size,
        };
        let r = unit.drag_px(ui, &mut props.text_size, 1.0, 1.0..=400.0, false);
        let valid = props.text_size.is_finite() && !unit.same(props.text_size, size_before);
        match crate::drag_preview::track_drag_value(ui, &r, &mut props.text_size, size_before) {
            crate::drag_preview::DragPhase::Preview if valid => {
                crate::drag_preview::submit_preview(ui.ctx(), r.id, slide_id, vec![commit(props)]);
            }
            crate::drag_preview::DragPhase::Preview => {
                crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
            }
            crate::drag_preview::DragPhase::Commit if valid => {
                action_to_run = Some(commit(props));
            }
            _ => {}
        }
    });
    let (cr, valid_color) =
        show_color_field(ui, "Colour", &mut props.text_color, "prop_timer_color");
    props.color_rect = Some(cr.rect);
    if is_committed(&cr, ui) && valid_color {
        action_to_run = Some(commit(props));
    }
    inspector_row(ui, "Align", |ui| {
        ui.horizontal(|ui| {
            for (align, name) in [
                (Align::Left, tl!("Left")),
                (Align::Center, tl!("Centre")),
                (Align::Right, tl!("Right")),
            ] {
                if ui
                    .selectable_value(&mut props.text_align, align, name)
                    .clicked()
                {
                    action_to_run = Some(commit(props));
                }
            }
        });
    });
    inspector_row(ui, "Vertical align", |ui| {
        ui.horizontal(|ui| {
            for (valign, name) in [
                (VAlign::Top, tl!("Top")),
                (VAlign::Middle, tl!("Middle")),
                (VAlign::Bottom, tl!("Bottom")),
            ] {
                if ui
                    .selectable_value(&mut props.text_valign, valign, name)
                    .clicked()
                {
                    action_to_run = Some(commit(props));
                }
            }
        });
    });
    let _ = course;
    if let Some(action) = action_to_run {
        actions.push(action);
    }
}

/// The `object.set_meter` patch for a meter's current inspector buffers.
pub(crate) fn meter_patch(props: &PropertiesState) -> Json {
    serde_json::json!({
        "variable": props.input_variable,
        "min": props.input_min,
        "max": props.input_max,
        "style": props.meter_style,
        "show_value": props.meter_show_value,
    })
}

pub(super) fn show_meter_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    course: &Course,
    slide_id: &str,
    object_id: &str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let mut action_to_run: Option<(&'static str, Json)> = None;
    let commit = |props: &PropertiesState| -> (&'static str, Json) {
        (
            "object.set_meter",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "patch": meter_patch(props),
            }),
        )
    };
    let mut create_variable = false;
    inspector_row(ui, "Variable", |ui| {
        let rem_w = ui.available_width().max(30.0);
        let label = if props.input_variable.is_empty() {
            tl!("Choose…").to_owned()
        } else {
            props.input_variable.clone()
        };
        let combo = crate::widgets::styled_combo(ui, "prop_meter_variable", rem_w)
            .selected_text(label)
            .show_ui(ui, |ui| {
                for variable in &course.variables {
                    if variable.value.kind() != coursecraft_course::ValueKind::Number {
                        continue;
                    }
                    if ui
                        .selectable_value(
                            &mut props.input_variable,
                            variable.name.clone(),
                            &variable.name,
                        )
                        .clicked()
                    {
                        action_to_run = Some(commit(props));
                    }
                }
                ui.separator();
                if ui.button(tl!("New variable…")).clicked() {
                    create_variable = true;
                }
            });
        props.input_variable_rect = Some(combo.response.rect);
    });
    if create_variable {
        let name = unique_input_variable_name(
            course,
            &ObjectKind::ProgressMeter {
                variable: String::new(),
                min: 0.0,
                max: 100.0,
                style: coursecraft_course::MeterStyle::Bar,
                show_value: false,
            },
            "Progress meter",
        );
        let mut patch = meter_patch(props);
        patch["variable"] = Json::String(name.clone());
        actions.push((
            "variable.add",
            serde_json::json!({ "name": name, "value": 0.0 }),
        ));
        actions.push((
            "object.set_meter",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "patch": patch,
            }),
        ));
        props.input_variable = name;
    }
    let (doc_min, doc_max) = match course
        .slide(slide_id)
        .and_then(|s| s.object(object_id))
        .map(|(o, _)| &o.kind)
    {
        Some(ObjectKind::ProgressMeter { min, max, .. }) => (*min, *max),
        _ => (props.input_min, props.input_max),
    };
    inspector_row(ui, "Min", |ui| {
        let r = ui.add(DragValue::new(&mut props.input_min).speed(1.0));
        let valid = props.input_min.is_finite() && (props.input_min - doc_min).abs() > 1e-9;
        match crate::drag_preview::track_drag_value(ui, &r, &mut props.input_min, doc_min) {
            crate::drag_preview::DragPhase::Preview if valid => {
                crate::drag_preview::submit_preview(ui.ctx(), r.id, slide_id, vec![commit(props)]);
            }
            crate::drag_preview::DragPhase::Preview => {
                crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
            }
            crate::drag_preview::DragPhase::Commit if valid => {
                action_to_run = Some(commit(props));
            }
            _ => {}
        }
    });
    inspector_row(ui, "Max", |ui| {
        let r = ui.add(DragValue::new(&mut props.input_max).speed(1.0));
        let valid = props.input_max.is_finite() && (props.input_max - doc_max).abs() > 1e-9;
        match crate::drag_preview::track_drag_value(ui, &r, &mut props.input_max, doc_max) {
            crate::drag_preview::DragPhase::Preview if valid => {
                crate::drag_preview::submit_preview(ui.ctx(), r.id, slide_id, vec![commit(props)]);
            }
            crate::drag_preview::DragPhase::Preview => {
                crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
            }
            crate::drag_preview::DragPhase::Commit if valid => {
                action_to_run = Some(commit(props));
            }
            _ => {}
        }
    });
    inspector_row(ui, "Style", |ui| {
        ui.horizontal(|ui| {
            if ui
                .selectable_value(
                    &mut props.meter_style,
                    coursecraft_course::MeterStyle::Bar,
                    tl!("Bar"),
                )
                .clicked()
            {
                action_to_run = Some(commit(props));
            }
            if ui
                .selectable_value(
                    &mut props.meter_style,
                    coursecraft_course::MeterStyle::Ring,
                    tl!("Ring"),
                )
                .clicked()
            {
                action_to_run = Some(commit(props));
            }
        });
    });
    inspector_row(ui, "Show value", |ui| {
        if crate::widgets::checkbox(ui, &mut props.meter_show_value, "").changed() {
            action_to_run = Some(commit(props));
        }
    });
    if let Some(action) = action_to_run {
        actions.push(action);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show_scroll_panel_controls(
    ui: &mut Ui,
    props: &mut PropertiesState,
    slide_id: &str,
    object_id: &str,
    orig_content_height: f32,
    frame_height: f32,
    fit_height: f32,
    actions: &mut Vec<(&'static str, Json)>,
) {
    inspector_row(ui, "Content height", |ui| {
        let lo = coursecraft_course::safe_clamp(
            frame_height,
            0.0,
            coursecraft_course::MAX_SCROLL_CONTENT_HEIGHT,
        );
        let orig = orig_content_height;
        let r = ui.add(
            DragValue::new(&mut props.scroll_content_height)
                .speed(1.0)
                .range(lo..=coursecraft_course::MAX_SCROLL_CONTENT_HEIGHT)
                .suffix(" px"),
        );
        props.scroll_content_height_rect = Some(r.rect);
        let mut h_val = props.scroll_content_height;
        let valid = h_val.is_finite() && (h_val - orig).abs() > f32::EPSILON;
        let mut commit_cmd = None;
        crate::drag_preview::handle_drag(
            ui,
            &r,
            &mut h_val,
            orig,
            valid,
            slide_id,
            |content_height| {
                (
                    "object.set_scroll_panel",
                    serde_json::json!({
                        "slide": slide_id,
                        "object": object_id,
                        "patch": { "content_height": content_height },
                    }),
                )
            },
            &mut commit_cmd,
        );
        props.scroll_content_height = h_val;
        if let Some(cmd) = commit_cmd {
            actions.push(cmd);
        }
    });
    inspector_row(ui, "Scrollbar", |ui| {
        if crate::widgets::checkbox(ui, &mut props.scroll_bar_visible, tl!("Show scrollbar"))
            .changed()
        {
            actions.push((
                "object.set_scroll_panel",
                serde_json::json!({
                    "slide": slide_id,
                    "object": object_id,
                    "patch": { "bar": if props.scroll_bar_visible { "visible" } else { "hidden" } },
                }),
            ));
        }
    });
    if ui.button(tl!("Fit to content")).clicked() {
        let height = coursecraft_course::safe_clamp(
            fit_height,
            frame_height.max(0.0),
            coursecraft_course::MAX_SCROLL_CONTENT_HEIGHT,
        );
        props.scroll_content_height = height;
        actions.push((
            "object.set_scroll_panel",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "patch": { "content_height": height },
            }),
        ));
    }
}

pub(super) fn show_panel_picker(
    ui: &mut Ui,
    props: &mut PropertiesState,
    panels: &[(String, String)],
    slide_id: &str,
    object_id: &str,
    object_kind: &ObjectKind,
    actions: &mut Vec<(&'static str, Json)>,
) {
    if matches!(object_kind, ObjectKind::ScrollPanel { .. }) {
        return;
    }
    if panels.is_empty() && props.panel_target.is_empty() {
        return;
    }
    let before = props.panel_target.clone();
    inspector_row(ui, "Inside panel", |ui| {
        let label = if props.panel_target.is_empty() {
            tl!("(None)").to_owned()
        } else {
            panels
                .iter()
                .find(|(id, _)| id == &props.panel_target)
                .map_or_else(|| props.panel_target.clone(), |(_, name)| name.clone())
        };
        let rem_w = ui.available_width().max(30.0);
        let combo = crate::widgets::styled_combo(ui, "prop_panel_target", rem_w)
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut props.panel_target, String::new(), tl!("(None)"));
                for (id, name) in panels {
                    ui.selectable_value(&mut props.panel_target, id.clone(), name);
                }
            });
        props.panel_target_rect = Some(combo.response.rect);
    });
    if props.panel_target != before {
        let panel = if props.panel_target.is_empty() {
            Json::Null
        } else {
            Json::String(props.panel_target.clone())
        };
        actions.push((
            "object.set_panel",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "panel": panel,
            }),
        ));
    }
}

fn show_number_range(
    ui: &mut Ui,
    props: &mut PropertiesState,
    kind: &ObjectKind,
    slide_id: &str,
    object_id: &str,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    let preview_cmd = |props: &PropertiesState| {
        (
            "object.set_input",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "patch": input_patch(kind, props),
            }),
        )
    };
    let (doc_min, doc_max, doc_step) = match kind {
        ObjectKind::Slider { min, max, step, .. } | ObjectKind::Dial { min, max, step, .. } => {
            (*min, *max, *step)
        }
        _ => (props.input_min, props.input_max, props.input_step),
    };
    inspector_row(ui, "Min", |ui| {
        let r = ui.add(DragValue::new(&mut props.input_min).speed(0.1));
        let valid = props.input_min.is_finite() && (props.input_min - doc_min).abs() > 1e-9;
        match crate::drag_preview::track_drag_value(ui, &r, &mut props.input_min, doc_min) {
            crate::drag_preview::DragPhase::Preview if valid => {
                crate::drag_preview::submit_preview(
                    ui.ctx(),
                    r.id,
                    slide_id,
                    vec![preview_cmd(props)],
                );
            }
            crate::drag_preview::DragPhase::Preview => {
                crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
            }
            crate::drag_preview::DragPhase::Commit if valid => {
                commit_input_patch(props, kind, slide_id, object_id, action_to_run);
            }
            _ => {}
        }
    });
    inspector_row(ui, "Max", |ui| {
        let r = ui.add(DragValue::new(&mut props.input_max).speed(0.1));
        let valid = props.input_max.is_finite() && (props.input_max - doc_max).abs() > 1e-9;
        match crate::drag_preview::track_drag_value(ui, &r, &mut props.input_max, doc_max) {
            crate::drag_preview::DragPhase::Preview if valid => {
                crate::drag_preview::submit_preview(
                    ui.ctx(),
                    r.id,
                    slide_id,
                    vec![preview_cmd(props)],
                );
            }
            crate::drag_preview::DragPhase::Preview => {
                crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
            }
            crate::drag_preview::DragPhase::Commit if valid => {
                commit_input_patch(props, kind, slide_id, object_id, action_to_run);
            }
            _ => {}
        }
    });
    inspector_row(ui, "Step", |ui| {
        let r = ui.add(
            DragValue::new(&mut props.input_step)
                .speed(0.1)
                .range(0.0..=1_000_000.0),
        );
        let valid = props.input_step.is_finite() && (props.input_step - doc_step).abs() > 1e-9;
        match crate::drag_preview::track_drag_value(ui, &r, &mut props.input_step, doc_step) {
            crate::drag_preview::DragPhase::Preview if valid => {
                crate::drag_preview::submit_preview(
                    ui.ctx(),
                    r.id,
                    slide_id,
                    vec![preview_cmd(props)],
                );
            }
            crate::drag_preview::DragPhase::Preview => {
                crate::drag_preview::clear_preview_for(ui.ctx(), r.id);
            }
            crate::drag_preview::DragPhase::Commit if valid => {
                commit_input_patch(props, kind, slide_id, object_id, action_to_run);
            }
            _ => {}
        }
    });
}

/// The variable of a radio group and its new start value, when the option it starts on got
/// another value: without it no option would be chosen at the start.
pub(crate) fn renamed_start_value(
    course: &Course,
    kind: &ObjectKind,
    options: &[coursecraft_course::RadioOption],
) -> Option<(String, String)> {
    let ObjectKind::RadioGroup {
        variable,
        options: before,
        ..
    } = kind
    else {
        return None;
    };
    let start = course
        .variables
        .iter()
        .find(|v| v.name == *variable)
        .and_then(|v| match &v.value {
            coursecraft_course::Value::Text(text) => Some(text.as_str()),
            _ => None,
        })?;
    let at = before.iter().position(|option| option.value == start)?;
    let now = options.get(at)?;
    let still_there = options.iter().any(|option| option.value == start);
    (!still_there).then(|| (variable.clone(), now.value.clone()))
}

#[allow(clippy::too_many_arguments)]
fn show_radio_options(
    ui: &mut Ui,
    props: &mut PropertiesState,
    course: &Course,
    kind: &ObjectKind,
    slide_id: &str,
    object_id: &str,
    lang: Option<crate::languages::PropertyLanguage<'_>>,
    actions: &mut Vec<(&'static str, Json)>,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    let mut remove: Option<usize> = None;
    let mut move_up: Option<usize> = None;
    let mut move_down: Option<usize> = None;
    let mut edited = false;
    props.input_option_rects.clear();
    inspector_section_header(ui, "Options");
    let count = props.input_options.len();
    for (index, option) in props.input_options.iter_mut().enumerate() {
        let label_tr =
            lang.and_then(|l| l.object(slide_id, object_id, &format!("options/{index}/label")));
        // Laid out from the right: the buttons and the value field take their
        // size first and the label field fills what is left, so the row (and
        // with it the whole panel) never grows past the panel's edge.
        let row_w = ui.available_width();
        ui.allocate_ui_with_layout(
            vec2(row_w, coursecraft_render::CONTROL_COMPACT),
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                if crate::widgets::icon_button_danger_reason(
                    ui,
                    coursecraft_render::Icon::X,
                    count > coursecraft_course::MIN_RADIO_OPTIONS,
                    tl!("Remove option"),
                    tl!("At least two options are required"),
                )
                .clicked()
                {
                    remove = Some(index);
                }
                if crate::widgets::icon_button_enabled_reason(
                    ui,
                    coursecraft_render::Icon::ArrowDown,
                    index + 1 < count,
                    tl!("Move down"),
                    tl!("Already last option"),
                )
                .clicked()
                {
                    move_down = Some(index);
                }
                if crate::widgets::icon_button_enabled_reason(
                    ui,
                    coursecraft_render::Icon::ArrowUp,
                    index > 0,
                    tl!("Move up"),
                    tl!("Already first option"),
                )
                .clicked()
                {
                    move_up = Some(index);
                }
                let value_w = (ui.available_width() * 0.4).clamp(64.0, 100.0);
                let value = crate::widgets::text_field_sized(
                    ui,
                    [value_w, coursecraft_render::CONTROL_COMPACT],
                    TextEdit::singleline(&mut option.value)
                        .align(egui::Align2::LEFT_CENTER)
                        .id_salt(("prop_input_option_value", index))
                        .hint_text(tl!("Value")),
                );
                match &label_tr {
                    Some(crate::languages::PropertyTranslation::NeedsMainLanguage) => {
                        crate::languages::show_needs_main_language_notice(ui);
                    }
                    Some(
                        tr @ crate::languages::PropertyTranslation::Unit {
                            language,
                            unit_id,
                            value: tr_val,
                            source,
                        },
                    ) => {
                        let label_w = ui.available_width().max(40.0);
                        let mut edit = TextEdit::singleline(&mut option.label)
                            .align(egui::Align2::LEFT_CENTER)
                            .id_salt(("prop_input_option_label", index));
                        if let Some(hint) = tr.hint() {
                            edit = edit.hint_text(hint);
                        } else {
                            edit = edit.hint_text(tl!("Label"));
                        }
                        let label = crate::widgets::text_field_sized(
                            ui,
                            [label_w, coursecraft_render::CONTROL_COMPACT],
                            edit,
                        );
                        props.input_option_rects.push(label.rect);
                        if label.lost_focus() && option.label != *tr_val {
                            // Before any move below, while the row and its
                            // text still have the same place.
                            actions.push(crate::languages::set_property_translation_action(
                                language,
                                unit_id,
                                source,
                                &option.label,
                            ));
                        }
                    }
                    None => {
                        let label_w = ui.available_width().max(40.0);
                        let label = crate::widgets::text_field_sized(
                            ui,
                            [label_w, coursecraft_render::CONTROL_COMPACT],
                            TextEdit::singleline(&mut option.label)
                                .align(egui::Align2::LEFT_CENTER)
                                .id_salt(("prop_input_option_label", index))
                                .hint_text(tl!("Label")),
                        );
                        props.input_option_rects.push(label.rect);
                        if label.lost_focus() {
                            edited = true;
                        }
                    }
                }
                if value.lost_focus() {
                    edited = true;
                }
            },
        );
    }
    // Before any move below, while the rows still line up with the course's options.
    let start_value = edited
        .then(|| renamed_start_value(course, kind, &props.input_options))
        .flatten();
    // The closure above may have changed the number of options; edit after it.
    if let Some(index) = move_up {
        props.input_options.swap(index, index.saturating_sub(1));
        props.input_option_main.swap(index, index.saturating_sub(1));
    }
    if let Some(index) = move_down
        && index + 1 < props.input_options.len()
    {
        props.input_options.swap(index, index + 1);
        props.input_option_main.swap(index, index + 1);
    }
    if let Some(index) = remove
        && props.input_options.len() > coursecraft_course::MIN_RADIO_OPTIONS
    {
        props.input_options.remove(index);
        props.input_option_main.remove(index);
    }
    let moved = move_up.is_some() || move_down.is_some() || remove.is_some();
    if edited || moved {
        commit_input_patch(props, kind, slide_id, object_id, action_to_run);
        if let Some((name, value)) = start_value {
            // After the options, in the same undo step.
            actions.extend(action_to_run.take());
            actions.push((
                "variable.set_value",
                serde_json::json!({ "name": name, "value": value }),
            ));
        }
    }
    // A refused patch leaves the course as it was, and a translated label is
    // stored by its row's place: read the rows again rather than keep them moved.
    if moved && lang.is_some() {
        props.last_synced_revision = u64::MAX;
    }
    if ui
        .add_enabled(
            props.input_options.len() < coursecraft_course::MAX_RADIO_OPTIONS,
            egui::Button::new(tl!("+ Add option")),
        )
        .on_disabled_hover_text(tl!("Maximum number of options reached"))
        .clicked()
    {
        let mut n = props.input_options.len() + 1;
        let value = loop {
            let candidate = format!("option{n}");
            if !props
                .input_options
                .iter()
                .any(|option| option.value == candidate)
            {
                break candidate;
            }
            n += 1;
        };
        props.input_options.push(coursecraft_course::RadioOption {
            label: format!("Option {n}"),
            value,
        });
        props.input_option_main.push(None);
        commit_input_patch(props, kind, slide_id, object_id, action_to_run);
    }
}
