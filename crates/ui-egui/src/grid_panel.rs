//! The Grid and Guides panel (`docs/ui/panels.md`): the grid, its
//! spacing and snapping, the guides one by one, and the rulers. Opened by
//! View › Show ↘. Every change is a `view.*` command, so it undoes.

use coursecraft_course::EditorSettings;
use egui::{DragValue, Response, Ui};
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::panels::{Section, section_header};
use crate::properties::{inspector_row, inspector_separator};

/// Draw the panel's body.
pub fn show(editor: &mut Editor, ui: &mut Ui) {
    let mut actions: Vec<(&'static str, Json)> = Vec::new();
    egui::ScrollArea::vertical()
        .id_salt("grid_panel_scroll")
        .max_height(ui.available_height())
        .animated(false)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::same(coursecraft_render::PANEL_MARGIN as i8))
                .show(ui, |ui| sections(editor, ui, &mut actions));
        });
    for (cmd, params) in actions {
        editor.run(cmd, params);
    }
}

fn sections(editor: &mut Editor, ui: &mut Ui, actions: &mut Vec<(&'static str, Json)>) {
    let view = crate::rulers::settings_here(editor);
    let everywhere = editor.session.course.editor.guides.len();
    let size = editor.session.course.slide_size;

    section_header(&mut editor.ui.panels, ui, Section::Grid);
    view_toggle(ui, tl!("Show grid"), view.show_grid, "show_grid", actions);
    view_toggle(
        ui,
        tl!("Snap to grid"),
        view.snap_to_grid,
        "snap_to_grid",
        actions,
    );
    inspector_row(ui, "Spacing", |ui| {
        let range = EditorSettings::GRID_SPACING_RANGE;
        if let Some(v) = committed_value(
            ui,
            egui::Id::unique("grid_panel_spacing"),
            view.grid_step(),
            *range.start()..=*range.end(),
        ) {
            actions.push(("view.set", json!({ "grid_spacing": v })));
        }
    });

    inspector_separator(ui);
    section_header(&mut editor.ui.panels, ui, Section::Guides);
    view_toggle(
        ui,
        tl!("Show guides"),
        view.show_guides,
        "show_guides",
        actions,
    );
    // Snapping to guides is a setting of this editor, not of the course.
    crate::widgets::checkbox(ui, &mut editor.ui.snap_to_guides, tl!("Snap to guides"))
        .on_hover_text(tl!(
            "Moved and resized objects line up with guides and other objects."
        ));
    ui.add_space(4.0);
    if view.guides.is_empty() {
        ui.label(
            egui::RichText::new(tl!(
                "No guides yet. Add one here, or drag one out of a ruler."
            ))
            .color(coursecraft_render::palette(ui.ctx()).text_secondary),
        );
    }
    let (w, h) = (size.w as f32, size.h as f32);
    for (index, guide) in view.guides.iter().enumerate() {
        if index == everywhere {
            ui.label(
                egui::RichText::new(tl!("This slide only"))
                    .color(coursecraft_render::palette(ui.ctx()).text_secondary),
            );
        }
        let params = crate::rulers::guide_params(editor, index);
        // The guides after the first ones belong to the slide, so a half-typed value does too.
        let own = (index >= everywhere).then(|| editor.selection.slide.clone());
        let label = if guide.vertical {
            tl!("Vertical")
        } else {
            tl!("Horizontal")
        };
        inspector_row(ui, label, |ui| {
            let span = if guide.vertical { w } else { h };
            if let Some(at) = committed_value(
                ui,
                egui::Id::unique(("grid_panel_guide", own, index)),
                guide.at,
                -span..=span * 2.0,
            ) {
                let mut params = params.clone();
                params["at"] = json!(at);
                actions.push(("view.guides.move", params));
            }
            if crate::widgets::icon_button_danger(
                ui,
                coursecraft_render::Icon::X,
                true,
                tl!("Remove this guide"),
            )
            .clicked()
            {
                actions.push(("view.guides.remove", params));
            }
        });
    }
    crate::widgets::checkbox(
        ui,
        &mut editor.ui.rulers.this_slide_only,
        tl!("New guides on this slide only"),
    )
    .on_hover_text(tl!(
        "Off: a guide you add here or drag out of a ruler shows on every slide."
    ));
    ui.horizontal_wrapped(|ui| {
        if ui.button(tl!("Add vertical guide")).clicked() {
            actions.push((
                "view.guides.add",
                crate::rulers::add_guide_params(editor, true, w / 2.0),
            ));
        }
        if ui.button(tl!("Add horizontal guide")).clicked() {
            actions.push((
                "view.guides.add",
                crate::rulers::add_guide_params(editor, false, h / 2.0),
            ));
        }
    });

    inspector_separator(ui);
    section_header(&mut editor.ui.panels, ui, Section::Rulers);
    view_toggle(
        ui,
        tl!("Show rulers"),
        view.show_rulers,
        "show_rulers",
        actions,
    );
    inspector_row(ui, "Units", |ui| {
        ui.add_enabled_ui(false, |ui| ui.label(tl!("Pixels")))
            .response
            .on_disabled_hover_text(tl!("Not available yet: other ruler units"));
    });
}

/// A course view setting as a checkbox: a change runs `view.set`.
fn view_toggle(
    ui: &mut Ui,
    label: &str,
    on: bool,
    key: &str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    let mut value = on;
    if crate::widgets::checkbox(ui, &mut value, label).changed() {
        actions.push(("view.set", json!({ key: value })));
    }
}

/// A number in slide pixels, edited by dragging or typing. While the author
/// drags or types, the value lives here; it comes back once, when the drag
/// ends or the field loses focus, so one edit is one undo step.
pub(crate) fn committed_value(
    ui: &mut Ui,
    id: egui::Id,
    current: f32,
    range: std::ops::RangeInclusive<f32>,
) -> Option<f32> {
    committed_number(ui, id, current, range, " px")
}

/// [`committed_value`] with its own unit suffix (" px", "°", "%").
pub(crate) fn committed_number(
    ui: &mut Ui,
    id: egui::Id,
    current: f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
) -> Option<f32> {
    let mut value = ui
        .data(|d| d.get_temp::<f32>(id))
        .unwrap_or(current)
        .clamp(*range.start(), *range.end());
    let resp: Response = ui.add(
        DragValue::new(&mut value)
            .range(range)
            .speed(1.0)
            .max_decimals(1)
            .suffix(suffix),
    );
    let editing = resp.dragged() || resp.has_focus();
    let done = resp.drag_stopped()
        || resp.lost_focus()
        || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
    if editing && !done {
        ui.data_mut(|d| d.insert_temp(id, value));
        return None;
    }
    ui.data_mut(|d| d.remove::<f32>(id));
    (done && value.is_finite() && (value - current).abs() > f32::EPSILON).then_some(value)
}

/// Result of one frame of a number field edited in place.
pub(crate) enum DragEdit<N> {
    /// Still dragged or focused; the caller holds `(value, dirty)` until the next frame.
    Editing { value: N, dirty: bool },
    /// The edit ended (drag stop, blur or Enter) with a value to commit.
    Committed(N),
    /// The edit ended with nothing to commit (unchanged or cancelled with Escape).
    Done,
}

/// A [`DragValue`] of any number type whose value comes from the document every
/// frame. While the author drags or types, the value lives in a temp buffer, so
/// egui keeps the typed text. It comes back once, when the drag ends, the field
/// loses focus or Enter is pressed. `configure` sets range, speed and suffix.
/// Returns the response and the committed value, if any.
pub(crate) fn committed_drag<N>(
    ui: &mut Ui,
    id: egui::Id,
    current: N,
    configure: impl for<'a> FnOnce(DragValue<'a>) -> DragValue<'a>,
) -> (Response, Option<N>)
where
    N: egui::emath::Numeric + Send + Sync,
{
    let dirty_id = id.with("dirty");
    let in_progress = ui.data(|d| d.get_temp::<N>(id)).map(|value| {
        (
            value,
            ui.data(|d| d.get_temp::<bool>(dirty_id)).unwrap_or(false),
        )
    });
    let (resp, edit) = drag_edit_mixed(ui, current, false, in_progress, configure);
    match edit {
        DragEdit::Editing { value, dirty } => {
            ui.data_mut(|d| {
                d.insert_temp(id, value);
                d.insert_temp(dirty_id, dirty);
            });
            (resp, None)
        }
        DragEdit::Committed(value) => {
            ui.data_mut(|d| {
                d.remove::<N>(id);
                d.remove::<bool>(dirty_id);
            });
            (resp, Some(value))
        }
        DragEdit::Done => {
            ui.data_mut(|d| {
                d.remove::<N>(id);
                d.remove::<bool>(dirty_id);
            });
            (resp, None)
        }
    }
}

/// Run a [`DragValue`] whose in-progress `(value, dirty)` buffer is owned by the caller
/// rather than egui temp data, so the caller can flush or discard it when selection changes.
/// When `mixed` is true, an edit that leaves the field at `current` still commits.
pub(crate) fn drag_edit_mixed<N>(
    ui: &mut Ui,
    current: N,
    mixed: bool,
    in_progress: Option<(N, bool)>,
    configure: impl for<'a> FnOnce(DragValue<'a>) -> DragValue<'a>,
) -> (Response, DragEdit<N>)
where
    N: egui::emath::Numeric,
{
    let (mut value, mut dirty) = in_progress.unwrap_or((current, false));
    let focus_before = ui.memory(|m| m.focused());
    let resp: Response = ui.add(configure(DragValue::new(&mut value)));
    let focus_after = ui.memory(|m| m.focused());
    // Keys on this frame belong to this field only if it kept focus or was the widget
    // that surrendered focus during `ui.add` (e.g. Enter/Escape in the same frame),
    // never when it lost focus because the user clicked another field.
    let surrendered_here = focus_before.is_some() && focus_after.is_none();
    let owns_keys = resp.has_focus() || surrendered_here;
    let (enter_key, escape_key, typed) = ui.input(|i| {
        let typed = i.events.iter().any(|ev| {
            matches!(
                ev,
                egui::Event::Text(_)
                    | egui::Event::Paste(_)
                    | egui::Event::Key {
                        key: egui::Key::Backspace | egui::Key::Delete,
                        pressed: true,
                        ..
                    }
            )
        });
        (
            i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Escape),
            typed,
        )
    });
    if resp.changed() || (owns_keys && typed) {
        dirty = true;
    }
    let editing = resp.dragged() || resp.has_focus();
    let enter = owns_keys && enter_key;
    let done = resp.drag_stopped() || resp.lost_focus() || enter;
    if editing && !done {
        return (resp, DragEdit::Editing { value, dirty });
    }
    let commit = done
        && !escape_key
        && if mixed {
            dirty || enter || value != current
        } else {
            value != current
        };
    (
        resp,
        if commit {
            DragEdit::Committed(value)
        } else {
            DragEdit::Done
        },
    )
}

/// For a [`DragValue`] bound to a value that lives across frames: true once,
/// when an edit ends (drag stopped, focus lost or Enter) and the value changed
/// during that edit. One drag or one typed number is one commit, so one undo
/// step, and an edit that changed nothing commits nothing.
pub(crate) fn drag_committed(ui: &Ui, resp: &Response) -> bool {
    let dirty_id = resp.id.with("drag_dirty");
    if resp.changed() {
        ui.data_mut(|d| d.insert_temp(dirty_id, true));
    }
    let done = resp.drag_stopped()
        || resp.lost_focus()
        || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
    if !done {
        return false;
    }
    ui.data_mut(|d| d.remove_temp::<bool>(dirty_id))
        .unwrap_or(false)
}
