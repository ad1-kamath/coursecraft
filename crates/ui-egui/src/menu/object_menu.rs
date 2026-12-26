//! The right-click menu of an object, on the canvas and in the timeline.
//!
//! The first level holds what authors use every time: a trigger, the clipboard, the text. The
//! rest is one level down under a name that says what is there. An entry that makes no sense for
//! the selection is not drawn; one the author could make work is drawn off, with the reason.

use super::{
    adapter, menu_button, paste_enabled, render_align_actions, render_group_ungroup_items,
    render_reorder_menu_item, render_save_picture_submenu, save_objects_as_picture,
};
use crate::panels::Section;
use crate::shortcuts::{ShortcutAction, shortcut_for_action, shortcut_for_command};
use crate::{Editor, EditorRequest};
use coursecraft_course::{MAX_STATES_PER_OBJECT, Object, ObjectKind};
use egui::Ui;
use serde_json::Value as Json;

/// The object menu, with the timing entries in a submenu.
pub(crate) fn show_object_row_menu(editor: &mut Editor, ui: &mut Ui) {
    show(editor, ui, true);
}

/// The object menu under the timeline's own timing entries, which are not repeated in it.
pub(crate) fn show_object_menu_after_timing(editor: &mut Editor, ui: &mut Ui) {
    show(editor, ui, false);
}

fn show(editor: &mut Editor, ui: &mut Ui, timing: bool) {
    show_trigger_items(editor, ui);
    ui.separator();
    show_clipboard_items(editor, ui);
    ui.separator();
    show_content_items(editor, ui);
    show_arrange_menu(editor, ui);
    show_group_menu(editor, ui);
    show_states_menu(editor, ui);
    if timing && crate::timeline_timing::has_timeline_selection(editor) {
        state_locked_menu(editor, ui, tl!("Timing and animation"), |editor, ui| {
            crate::timeline_menu::show_timing_items(editor, ui, None);
        });
    }
    // The accessibility settings are those of one object.
    if !editor.selection.is_multi()
        && menu_button(ui, tl!("Accessibility…"), None, true, None).clicked()
    {
        open_properties(editor, ui, Section::ObjectA11y);
    }
    show_kind_menu(editor, ui);
}

fn open_properties(editor: &mut Editor, ui: &Ui, section: Section) {
    crate::panels::open_at(editor, crate::dock::Panel::Properties, Some(section));
    ui.close();
}

/// A submenu that is off, with the reason, while a state is being edited.
fn state_locked_menu(
    editor: &mut Editor,
    ui: &mut Ui,
    label: &str,
    contents: impl FnOnce(&mut Editor, &mut Ui),
) {
    ui.add_enabled_ui(!editor.is_editing_custom_state(), |ui| {
        ui.menu_button(label, |ui| contents(editor, ui));
    })
    .response
    .on_disabled_hover_text(crate::STATE_LOCK_TOOLTIP);
}

/// The selected objects, when all of them are on the slide.
fn selected_objects(editor: &Editor) -> Vec<Object> {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return Vec::new();
    };
    let ids = editor.selection.ids();
    let objects: Vec<Object> = ids
        .iter()
        .filter_map(|id| slide.object(id).map(|(object, _)| object.clone()))
        .collect();
    if objects.len() == ids.len() {
        objects
    } else {
        Vec::new()
    }
}

/// "Add trigger…" for the selected object or group and, when it has triggers already, the way
/// to them.
fn show_trigger_items(editor: &mut Editor, ui: &mut Ui) {
    let single =
        editor.selection.ids().len() == 1 || editor.selection.is_one_group(&editor.session.course);
    if menu_button(
        ui,
        tl!("Add trigger…"),
        None,
        single,
        Some(tl!("Select one object or group first")),
    )
    .clicked()
    {
        crate::triggers::open_new_trigger(editor);
        ui.close();
    }
    let count = if single {
        crate::triggers::selection_trigger_count(editor)
    } else {
        0
    };
    if count > 0 {
        let label = craft_i18n::fmt(
            tl!("Triggers on this object ({n})"),
            &[("n", &count.to_string())],
        );
        if ui.button(label).clicked() {
            crate::panels::open_at(editor, crate::dock::Panel::Triggers, None);
            ui.close();
        }
    }
}

fn show_clipboard_items(editor: &mut Editor, ui: &mut Ui) {
    let has_selection = editor.selection.object.is_some();
    let master_view = editor.ui.master_view;
    let reason = if master_view {
        tl!("Not available in slide masters")
    } else {
        tl!("Select an object first")
    };
    let can_copy = has_selection && !master_view;
    let shortcut = |action| Some(shortcut_for_action(action));
    if menu_button(
        ui,
        tl!("Cut"),
        shortcut(ShortcutAction::Cut),
        can_copy,
        Some(reason),
    )
    .clicked()
    {
        crate::clipboard::cut(editor);
        ui.close();
    }
    if menu_button(
        ui,
        tl!("Copy"),
        shortcut(ShortcutAction::Copy),
        can_copy,
        Some(reason),
    )
    .clicked()
    {
        crate::clipboard::copy(editor);
        ui.close();
    }
    let paste_reason = if master_view {
        reason
    } else {
        tl!("Nothing copied yet")
    };
    if menu_button(
        ui,
        tl!("Paste"),
        shortcut(ShortcutAction::Paste),
        paste_enabled(editor),
        Some(paste_reason),
    )
    .clicked()
    {
        crate::clipboard::paste_private(editor);
        ui.close();
    }
    if menu_button(
        ui,
        tl!("Duplicate"),
        shortcut_for_command("object.duplicate"),
        has_selection,
        Some(tl!("Select an object first")),
    )
    .clicked()
    {
        editor.duplicate_selection();
        ui.close();
    }
    if menu_button(
        ui,
        tl!("Delete"),
        shortcut_for_command("object.delete"),
        has_selection,
        Some(tl!("Select an object first")),
    )
    .clicked()
    {
        editor.delete_selection();
        ui.close();
    }
}

/// "Edit Text" for an object that shows text, "Edit points" for a drawing.
fn show_content_items(editor: &mut Editor, ui: &mut Ui) {
    let objects = selected_objects(editor);
    let [object] = objects.as_slice() else {
        return;
    };
    let has_text = match &object.kind {
        ObjectKind::Text { .. } | ObjectKind::Button { .. } => true,
        ObjectKind::Shape { shape, .. } => coursecraft_course::shape_allows_text(*shape),
        _ => false,
    };
    if has_text
        && menu_button(
            ui,
            tl!("Edit Text"),
            None,
            !object.locked,
            Some(tl!("Unlock the object first")),
        )
        .clicked()
    {
        crate::canvas::start_inline_edit(editor, &object.id);
        ui.close();
    }
    if matches!(&object.kind, ObjectKind::Path { path }
        if crate::canvas::path_points_editable(path))
        && ui.button(tl!("Edit points")).clicked()
    {
        crate::canvas::start_path_edit(editor, &object.id);
        ui.close();
    }
}

fn show_arrange_menu(editor: &mut Editor, ui: &mut Ui) {
    ui.menu_button(tl!("Arrange"), |ui| {
        // Order and alignment belong to the object, not to one of its states.
        ui.add_enabled_ui(!editor.is_editing_custom_state(), |ui| {
            render_reorder_menu_item(editor, ui);
            ui.separator();
            ui.menu_button(tl!("Align and distribute"), |ui| {
                let mut action_to_run: Option<(&'static str, Json)> = None;
                render_align_actions(editor, ui, &mut action_to_run);
                ui.separator();
                crate::widgets::checkbox(ui, &mut editor.ui.align_to_slide, tl!("Align to slide"));
                if let Some((cmd, params)) = action_to_run {
                    editor.run(cmd, params);
                }
            });
        })
        .response
        .on_disabled_hover_text(crate::STATE_LOCK_TOOLTIP);
        if menu_button(ui, tl!("Size and Position…"), None, true, None).clicked() {
            open_properties(editor, ui, Section::ObjectSize);
        }
    });
}

/// Group, Ungroup, Regroup and the button behaviour of a group. A single object that is in no
/// group and was in none has nothing to do here.
fn show_group_menu(editor: &mut Editor, ui: &mut Ui) {
    let useful = editor.selection.is_multi()
        || ["object.ungroup", "object.regroup"]
            .iter()
            .any(|id| adapter(editor, id).is_some());
    if useful {
        state_locked_menu(editor, ui, tl!("Group"), |editor, ui| {
            render_group_ungroup_items(editor, ui, true);
        });
    }
}

/// The states of the selection: one entry stands on its own, more go in a submenu.
fn show_states_menu(editor: &mut Editor, ui: &mut Ui) {
    let objects = selected_objects(editor);
    // Objects of a slide master have no states.
    let one = match objects.as_slice() {
        [object] if !editor.ui.master_view => Some(object),
        _ => None,
    };
    let from_pictures = one.filter(|object| matches!(object.kind, ObjectKind::Image { .. }));
    let selection_group = crate::selection_group::applies(editor);
    if one.is_some() && (from_pictures.is_some() || selection_group) {
        ui.menu_button(tl!("States"), |ui| {
            edit_states_item(editor, ui);
            if let Some(object) = from_pictures {
                states_from_pictures_item(editor, ui, object);
            }
            if selection_group {
                selection_group_menu(editor, ui);
            }
        });
    } else if one.is_some() {
        edit_states_item(editor, ui);
    } else if selection_group {
        selection_group_menu(editor, ui);
    }
}

fn edit_states_item(editor: &mut Editor, ui: &mut Ui) {
    if !ui.button(tl!("Edit states…")).clicked() {
        return;
    }
    if let Some(state_name) = editor.ui.preview_state.clone().filter(|s| s != "normal")
        && let Some(object) = editor.selection.object.clone()
    {
        let slide = editor.selection.slide.clone();
        editor.enter_edit_state(&slide, &object, &state_name);
    }
    crate::dock::request_bottom_tab(editor, crate::BottomTab::States);
    ui.close();
}

fn states_from_pictures_item(editor: &mut Editor, ui: &mut Ui, object: &Object) {
    let reason = craft_i18n::fmt(
        tl!("This object already has the maximum of {n} states."),
        &[("n", &MAX_STATES_PER_OBJECT.to_string())],
    );
    if menu_button(
        ui,
        tl!("Add states from pictures…"),
        None,
        object.states.len() < MAX_STATES_PER_OBJECT,
        Some(reason.as_str()),
    )
    .clicked()
    {
        editor.request(EditorRequest::PickStatePictures {
            slide: editor.selection.slide.clone(),
            object: object.id.clone(),
        });
        ui.close();
    }
}

fn selection_group_menu(editor: &mut Editor, ui: &mut Ui) {
    state_locked_menu(editor, ui, tl!("Selection group"), |editor, ui| {
        crate::selection_group::menu(editor, ui);
    });
}

/// What belongs to the kind of object that is selected, under the name of that kind. Objects
/// with nothing of their own get "Save as Picture" directly.
fn show_kind_menu(editor: &mut Editor, ui: &mut Ui) {
    let objects = selected_objects(editor);
    let shapes = !objects.is_empty()
        && objects
            .iter()
            .all(|object| matches!(object.kind, ObjectKind::Shape { .. }));
    match objects.as_slice() {
        [object]
            if matches!(
                object.kind,
                ObjectKind::Shape { .. }
                    | ObjectKind::Text { .. }
                    | ObjectKind::Icon { .. }
                    | ObjectKind::Image { .. }
                    | ObjectKind::Video { .. }
                    | ObjectKind::Audio { .. }
                    | ObjectKind::Lottie { .. }
            ) =>
        {
            ui.menu_button(crate::object_names::kind_name(&object.kind), |ui| {
                if shapes {
                    change_shape_menu(editor, ui, object.locked);
                }
                show_picture_items(editor, ui, object);
                show_library_item(editor, ui, object);
                save_picture_menu(editor, ui);
                if shapes {
                    show_default_shape_items(editor, ui, object);
                }
            });
        }
        _ if shapes => {
            ui.menu_button(tl!("Shapes"), |ui| {
                change_shape_menu(editor, ui, objects.iter().any(|object| object.locked));
                save_picture_menu(editor, ui);
            });
        }
        _ => save_picture_menu(editor, ui),
    }
}

fn save_picture_menu(editor: &mut Editor, ui: &mut Ui) {
    let mut save_scale: Option<f32> = None;
    render_save_picture_submenu(ui, tl!("Save as Picture"), true, None, |scale| {
        save_scale = Some(scale);
    });
    if let Some(scale) = save_scale {
        save_objects_as_picture(editor, scale);
    }
}

fn change_shape_menu(editor: &mut Editor, ui: &mut Ui, any_locked: bool) {
    let state_locked = editor.is_editing_custom_state();
    ui.add_enabled_ui(!state_locked && !any_locked, |ui| {
        ui.menu_button(tl!("Change Shape"), |ui| {
            crate::ribbon::contextual::change_shape_menu(editor, ui);
        });
    })
    .response
    .on_disabled_hover_text(if state_locked {
        crate::STATE_LOCK_TOOLTIP
    } else {
        tl!("Unlock the object first")
    });
}

fn show_picture_items(editor: &mut Editor, ui: &mut Ui, object: &Object) {
    let blocked = if editor.ui.master_view {
        Some(tl!("Not available in slide masters"))
    } else if editor.is_editing_custom_state() {
        Some(crate::STATE_LOCK_TOOLTIP)
    } else {
        None
    };
    match &object.kind {
        ObjectKind::Shape { .. } | ObjectKind::Icon { .. } | ObjectKind::Text { .. } => {
            let blocked = blocked.or_else(|| object.locked.then(|| tl!("Unlock the object first")));
            if menu_button(
                ui,
                tl!("Replace with Picture…"),
                None,
                blocked.is_none(),
                blocked,
            )
            .clicked()
            {
                editor.pending_image_pick = Some(crate::PendingImagePick::ReplaceWithPicture(
                    object.id.clone(),
                ));
                editor.request(EditorRequest::PickImage);
                ui.close();
            }
        }
        ObjectKind::Image { src, .. } => {
            if menu_button(
                ui,
                tl!("Replace Picture…"),
                None,
                blocked.is_none(),
                blocked,
            )
            .clicked()
            {
                editor.pending_image_pick =
                    Some(crate::PendingImagePick::ReplaceObject(object.id.clone()));
                editor.request(EditorRequest::PickImage);
                ui.close();
            }
            if menu_button(
                ui,
                tl!("Export Picture…"),
                None,
                !src.is_empty() && editor.media.contains(src),
                Some(tl!("Media file is missing from the project")),
            )
            .clicked()
            {
                editor.request(EditorRequest::ExportMedia { src: src.clone() });
                ui.close();
            }
        }
        _ => {}
    }
}

fn show_library_item(editor: &mut Editor, ui: &mut Ui, object: &Object) {
    let (ObjectKind::Image { src, .. }
    | ObjectKind::Video { src, .. }
    | ObjectKind::Audio { src, .. }
    | ObjectKind::Lottie { src, .. }) = &object.kind
    else {
        return;
    };
    if !src.is_empty()
        && menu_button(
            ui,
            tl!("Show in Media Library…"),
            None,
            editor.media.contains(src),
            Some(tl!("Media file is missing from the project")),
        )
        .clicked()
    {
        crate::media_library::reveal(editor, src);
        ui.close();
    }
}

fn show_default_shape_items(editor: &mut Editor, ui: &mut Ui, object: &Object) {
    ui.separator();
    if ui.button(tl!("Set as Default Shape")).clicked() {
        let slide = editor.selection.slide.clone();
        if editor
            .run(
                "course.set_default_shape",
                serde_json::json!({ "slide": slide, "object": object.id }),
            )
            .is_some()
        {
            editor.set_status(tl!("Saved as the default shape for new shapes."));
        }
        ui.close();
    }
    if editor.session.course.editor.default_shape.is_some()
        && ui.button(tl!("Reset Default Shape")).clicked()
    {
        if editor
            .run(
                "course.set_default_shape",
                serde_json::json!({ "style": null }),
            )
            .is_some()
        {
            editor.set_status(tl!("Reset the default shape."));
        }
        ui.close();
    }
}
