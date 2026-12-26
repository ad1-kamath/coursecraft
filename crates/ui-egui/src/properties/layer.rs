//! The settings of the selected slide layer: what Properties › Slide shows, under the
//! name Layer, while a layer is being edited. The same fields as the Layer Settings
//! window, applied one by one.

use coursecraft_course::{LayerPresentation, RevisitMode, SeekMode};
use egui::{RichText, TextEdit, Ui};
use serde_json::Value as Json;

use super::{duration_ms_drag_sized, inspector_row, inspector_section_header, is_committed};
use crate::Editor;
use crate::layers::{
    dialog_object_picker, dialog_text_objects, load_layer_settings, presentation_label,
    revisit_label, seek_label, single_layer_changes,
};

/// Whether the Slide tab shows a layer instead of the slide.
#[must_use]
pub(crate) fn shown(editor: &Editor) -> bool {
    !editor.ui.master_view
        && !editor.ui.feedback_layouts_view
        && !editor.ui.story_view
        && editor.selection.layer.as_ref().is_some_and(|id| {
            editor
                .session
                .course
                .slide(&editor.selection.slide)
                .is_some_and(|slide| slide.layer(id).is_some())
        })
}

/// A typed name or duration not applied yet, as the `layer.update` that applies it.
pub(crate) fn pending(editor: &Editor) -> Option<Json> {
    let state = &editor.ui.layers.fields;
    let target = state.open.as_ref()?;
    (state.opened_revision == editor.session.revision)
        .then(|| single_layer_changes(target, state))
        .flatten()
}

/// The selected layer's settings.
pub(super) fn show(
    editor: &mut Editor,
    ui: &mut Ui,
    actions_to_run: &mut Vec<(&'static str, Json)>,
) {
    let p = coursecraft_render::palette(ui.ctx());
    let slide_id = editor.selection.slide.clone();
    let several = editor.ui.layers.selected_layers.len();
    if several > 1 {
        ui.add(
            egui::Label::new(
                RichText::new(craft_i18n::fmt(
                    tl!("{n} layers selected."),
                    &[("n", &several.to_string())],
                ))
                .color(p.text_secondary),
            )
            .wrap(),
        );
        ui.add_space(coursecraft_render::SPACE_MD);
        if ui.button(tl!("Settings for all of them…")).clicked()
            && let Some(slide) = editor.session.course.slide(&slide_id)
        {
            let ids = editor
                .ui
                .layers
                .selected_layer_ids_in_authored_order(slide, None);
            crate::layers::open_multi_layer_settings(editor, &slide_id, &ids);
        }
        return;
    }

    let mut state = std::mem::take(&mut editor.ui.layers.fields);
    let Some((slide, layer)) = editor.session.course.slide(&slide_id).and_then(|slide| {
        let layer = slide.layer(editor.selection.layer.as_deref()?)?;
        Some((slide, layer))
    }) else {
        return;
    };
    if state.opened_revision != editor.session.revision
        || state
            .open
            .as_ref()
            .is_none_or(|t| t.slide != slide.id || t.layer != layer.id)
    {
        load_layer_settings(&mut state, slide, layer, editor.session.revision);
    }
    let text_objects = dialog_text_objects(layer);
    let mut commit = false;

    inspector_section_header(ui, "Layer");
    inspector_row(ui, "Name", |ui| {
        let width = ui.available_width();
        let field = crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut state.name)
                .id_salt("layer_props_name")
                .align(crate::i18n::text_edit_align())
                .desired_width(width),
        );
        state.name_rect = Some(field.rect);
        if is_committed(&field, ui) {
            if state.name.trim().is_empty() {
                state.name.clone_from(&state.original_name);
            }
            commit = true;
        }
    });
    inspector_row(ui, "Duration", |ui| {
        let width = ui.available_width();
        let field = duration_ms_drag_sized(
            ui,
            [width, coursecraft_render::CONTROL_COMPACT],
            &mut state.duration_ms,
            100..=86_400_000,
            0.1,
        );
        state.duration_rect = Some(field.rect);
        commit |= field.drag_stopped() || is_committed(&field, ui);
    });
    inspector_row(ui, "Show as", |ui| {
        let width = ui.available_width();
        let before = state.presentation;
        crate::widgets::styled_combo(ui, "layer_props_presentation", width)
            .selected_text(presentation_label(state.presentation))
            .show_ui(ui, |ui| {
                for mode in [LayerPresentation::Standard, LayerPresentation::Dialog] {
                    ui.selectable_value(&mut state.presentation, mode, presentation_label(mode));
                }
            });
        commit |= state.presentation != before;
    });
    let is_dialog = state.presentation == LayerPresentation::Dialog;
    if is_dialog {
        let before = (state.dialog_label.clone(), state.dialog_description.clone());
        inspector_row(ui, "Dialog title", |ui| {
            let width = ui.available_width();
            dialog_object_picker(
                ui,
                "layer_props_title",
                width,
                &mut state.dialog_label,
                &text_objects,
            );
        });
        inspector_row(ui, "Dialog description", |ui| {
            let width = ui.available_width();
            dialog_object_picker(
                ui,
                "layer_props_description",
                width,
                &mut state.dialog_description,
                &text_objects,
            );
        });
        commit |= before.0 != state.dialog_label || before.1 != state.dialog_description;
    }

    ui.add_space(coursecraft_render::SPACE_24);
    inspector_section_header(ui, "While this layer shows");
    let mut check = |ui: &mut Ui, value: &mut bool, label: &str| {
        commit |= crate::widgets::checkbox(ui, value, label).changed();
    };
    check(ui, &mut state.hide_other_layers, tl!("Hide other layers"));
    check(
        ui,
        &mut state.hide_base_objects,
        tl!("Hide objects on the base layer"),
    );
    if is_dialog {
        // A dialog always holds the slide behind it.
        for label in [
            tl!("Pause the base timeline"),
            tl!("Block clicks on the base layer"),
        ] {
            crate::widgets::checkbox_enabled(
                ui,
                false,
                &mut true,
                label,
                tl!("Always on for a dialog layer"),
            );
        }
    } else {
        check(
            ui,
            &mut state.pause_base_timeline,
            tl!("Pause the base timeline"),
        );
        check(
            ui,
            &mut state.prevent_base_clicks,
            tl!("Block clicks on the base layer"),
        );
    }
    check(
        ui,
        &mut state.hide_when_timeline_ends,
        tl!("Hide it when its timeline ends"),
    );

    ui.add_space(coursecraft_render::SPACE_24);
    inspector_section_header(ui, "For the learner");
    inspector_row(ui, "Allow seeking", |ui| {
        let width = ui.available_width();
        let before = state.allow_seek;
        crate::widgets::styled_combo(ui, "layer_props_seek", width)
            .selected_text(seek_label(state.allow_seek))
            .show_ui(ui, |ui| {
                for mode in [SeekMode::Auto, SeekMode::Yes, SeekMode::No] {
                    ui.selectable_value(&mut state.allow_seek, mode, seek_label(mode));
                }
            })
            .response
            .on_hover_text(tl!("Automatic means the seekbar controls this layer only if it pauses the base timeline."));
        commit |= state.allow_seek != before;
    });
    inspector_row(ui, "When revisiting", |ui| {
        let width = ui.available_width();
        let before = state.revisit;
        crate::widgets::styled_combo(ui, "layer_props_revisit", width)
            .truncate()
            .selected_text(revisit_label(state.revisit))
            .show_ui(ui, |ui| {
                for mode in [RevisitMode::Auto, RevisitMode::Reset, RevisitMode::Resume] {
                    ui.selectable_value(&mut state.revisit, mode, revisit_label(mode));
                }
            });
        commit |= state.revisit != before;
    });

    ui.add_space(coursecraft_render::SPACE_24);
    if crate::quiet_button(
        ui,
        tl!("Edit the slide instead"),
        crate::QuietTone::Accent,
        true,
    )
    .clicked()
    {
        editor.selection.layer = None;
        editor.selection.repair(&editor.session.course);
    }

    if commit
        && let Some(target) = &state.open
        && let Some(params) = single_layer_changes(target, &state)
    {
        actions_to_run.push(("layer.update", params));
    }
    editor.ui.layers.fields = state;
}
