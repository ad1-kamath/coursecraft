//! Editor menu bar, command adapters, and keyboard shortcut handling.

use crate::shortcuts::{ShortcutAction, shortcut_for_action, shortcut_for_command};
use crate::{Editor, EditorRequest};
use coursecraft_engine::registry;
use egui::{Button, Key, KeyboardShortcut, MenuBar, Modifiers, Ui};
use serde_json::Value as Json;

/// Check if the proportional font has the given glyph.
#[must_use]
pub fn font_has_glyph(ctx: &egui::Context, c: char) -> bool {
    let font_id = egui::FontId::proportional(12.0);
    ctx.fonts_mut(|f| f.has_glyph(&font_id, c))
}

/// Platform-aware menu hint for a registry shortcut string (`⌘M` on macOS, `Ctrl+M` elsewhere).
/// Falls back to the registry string if it cannot be parsed.
#[must_use]
pub fn shortcut_label(ctx: &egui::Context, shortcut: &str) -> String {
    let is_mac = ctx.os().is_mac();
    format_shortcut(shortcut, is_mac, |c| font_has_glyph(ctx, c))
}

/// Format `"{base} ({formatted})"` with the platform-aware shortcut label,
/// or plain `base` when `shortcut` is `None` or empty.
#[must_use]
pub fn tooltip_with_shortcut(ctx: &egui::Context, base: &str, shortcut: Option<&str>) -> String {
    match shortcut.map(str::trim).filter(|s| !s.is_empty()) {
        Some(sc) => {
            let formatted = shortcut_label(ctx, sc);
            if formatted.is_empty() {
                base.to_owned()
            } else {
                format!("{base} ({formatted})")
            }
        }
        None => base.to_owned(),
    }
}

/// Render a destructive menu button whose label turns `danger` on hover/press.
fn menu_button_danger(ui: &mut Ui, label: &str, shortcut: Option<&str>) -> egui::Response {
    let p = coursecraft_render::palette(ui.ctx());
    ui.scope(|ui| {
        ui.visuals_mut().widgets.hovered.fg_stroke.color = p.danger;
        ui.visuals_mut().widgets.active.fg_stroke.color = p.danger;
        menu_button(ui, label, shortcut, true, None)
    })
    .inner
}

/// Render a menu button with an optional right-aligned shortcut hint, a hover
/// tooltip echoing the shortcut, and an optional disabled hover reason.
pub fn menu_button(
    ui: &mut Ui,
    label: &str,
    shortcut: Option<&str>,
    enabled: bool,
    disabled_reason: Option<&str>,
) -> egui::Response {
    let shortcut = shortcut.map(str::trim).filter(|s| !s.is_empty());
    let mut btn = Button::new(label);
    if let Some(sc) = shortcut {
        btn = btn.shortcut_text(shortcut_label(ui.ctx(), sc));
    }
    let mut resp = if let Some(reason) = disabled_reason {
        ui.add_enabled(enabled, btn).on_disabled_hover_text(reason)
    } else if enabled {
        ui.add(btn)
    } else {
        ui.add_enabled(false, btn)
            .on_disabled_hover_text(tl!("Not available right now"))
    };
    if let Some(sc) = shortcut {
        resp = resp.on_hover_text(tooltip_with_shortcut(ui.ctx(), label, Some(sc)));
    }
    resp
}

/// Format a shortcut string like `"Ctrl+Z"`, `"Ctrl+="`, `"Ctrl+-"`, `"Ctrl+Shift+Z"`, `"Delete"`
/// for the specified platform (`is_mac`) and glyph availability.
///
/// On macOS: ⌘Z, ⌘=, ⌘−, ⇧⌘Z, ⌫ for Delete, Esc.
/// Elsewhere: Ctrl+Z, Ctrl+=, Ctrl+−, Delete.
///
/// If glyphs are missing according to `has_glyph`, falls back to text ("Cmd", "Shift", "Delete", "-").
#[must_use]
pub fn format_shortcut(shortcut: &str, is_mac: bool, has_glyph: impl Fn(char) -> bool) -> String {
    let trimmed = shortcut.trim();
    if trimmed.contains(" / ") {
        return trimmed
            .split(" / ")
            .map(|part| format_single_shortcut(part, is_mac, &has_glyph))
            .collect::<Vec<_>>()
            .join(" / ");
    }
    format_single_shortcut(trimmed, is_mac, &has_glyph)
}

fn format_single_shortcut(
    shortcut: &str,
    is_mac: bool,
    has_glyph: &dyn Fn(char) -> bool,
) -> String {
    let trimmed = shortcut.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed == "?" {
        return "?".to_owned();
    }
    if trimmed.eq_ignore_ascii_case("escape") || trimmed.eq_ignore_ascii_case("esc") {
        return "Esc".to_owned();
    }
    if trimmed.eq_ignore_ascii_case("delete") || trimmed.eq_ignore_ascii_case("del") {
        if is_mac {
            return if has_glyph('⌫') {
                "⌫".to_owned()
            } else {
                "Delete".to_owned()
            };
        }
        return "Delete".to_owned();
    }

    let parts: Vec<&str> = trimmed.split('+').map(str::trim).collect();
    if parts.is_empty() {
        return trimmed.to_owned();
    }

    if parts.len() == 1 {
        return trimmed.to_owned();
    }

    let (&key_part, mod_parts) = match parts.split_last() {
        Some(pair) => pair,
        None => return trimmed.to_owned(),
    };

    let mut has_cmd = false;
    let mut has_shift = false;
    let mut has_alt = false;
    for &m in mod_parts {
        match m.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" | "command" => has_cmd = true,
            "shift" => has_shift = true,
            "alt" | "opt" | "option" => has_alt = true,
            _ => return trimmed.to_owned(),
        }
    }

    let key_str = match key_part.to_ascii_lowercase().as_str() {
        "equals" | "=" => "=".to_owned(),
        "minus" | "-" | "−" => {
            if has_glyph('−') {
                "−".to_owned()
            } else {
                "-".to_owned()
            }
        }
        "delete" | "del" => {
            if is_mac && has_glyph('⌫') {
                "⌫".to_owned()
            } else {
                "Delete".to_owned()
            }
        }
        "escape" | "esc" => "Esc".to_owned(),
        "drag" => "Drag".to_owned(),
        _ => {
            if key_part.len() == 1 || is_function_key(key_part) {
                key_part.to_ascii_uppercase()
            } else {
                return trimmed.to_owned();
            }
        }
    };

    if is_mac {
        let can_use_cmd = has_glyph('⌘');
        let can_use_shift = has_glyph('⇧');
        let can_use_alt = has_glyph('⌥');

        if can_use_cmd {
            let mut res = String::new();
            if has_shift {
                if can_use_shift {
                    res.push('⇧');
                } else {
                    res.push_str("Shift+");
                }
            }
            if has_alt {
                if can_use_alt {
                    res.push('⌥');
                } else {
                    res.push_str("Opt+");
                }
            }
            if has_cmd {
                res.push('⌘');
            }
            res.push_str(&key_str);
            res
        } else {
            let mut mods = Vec::new();
            if has_shift {
                mods.push("Shift");
            }
            if has_alt {
                mods.push("Opt");
            }
            if has_cmd {
                mods.push("Cmd");
            }
            mods.push(&key_str);
            mods.join("+")
        }
    } else {
        let mut mods = Vec::new();
        if has_cmd {
            mods.push("Ctrl");
        }
        if has_alt {
            mods.push("Alt");
        }
        if has_shift {
            mods.push("Shift");
        }
        mods.push(&key_str);
        mods.join("+")
    }
}

fn is_function_key(s: &str) -> bool {
    let Some(rest) = s.strip_prefix(['f', 'F']) else {
        return false;
    };
    (1..=2).contains(&rest.len())
        && rest.bytes().all(|b| b.is_ascii_digit())
        && rest.parse::<u8>().is_ok_and(|n| (1..=20).contains(&n))
}

/// Parse a shortcut string such as `"Ctrl+Z"`, `"Ctrl+Y"`, `"Ctrl+M"`, `"Delete"`.
///
/// On macOS, `"Ctrl"` maps to `egui::Modifiers::COMMAND`.
#[must_use]
pub fn parse_shortcut(s: &str) -> Option<KeyboardShortcut> {
    let parts: Vec<&str> = s.split('+').map(str::trim).collect();
    if parts.is_empty() {
        return None;
    }
    let (&key_part, mod_parts) = parts.split_last()?;
    let mut modifiers = Modifiers::NONE;
    for &m in mod_parts {
        match m.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" | "command" => modifiers |= Modifiers::COMMAND,
            "shift" => modifiers |= Modifiers::SHIFT,
            "alt" | "opt" | "option" => modifiers |= Modifiers::ALT,
            _ => return None,
        }
    }

    let key = match key_part.to_ascii_lowercase().as_str() {
        "delete" | "del" => Key::Delete,
        "backspace" => Key::Backspace,
        "enter" | "return" => Key::Enter,
        "escape" | "esc" => Key::Escape,
        "space" => Key::Space,
        "tab" => Key::Tab,
        _ => {
            if key_part.len() == 1 {
                let ch = key_part.chars().next()?;
                if ch.is_ascii_alphanumeric() {
                    let upper = key_part.to_ascii_uppercase();
                    Key::from_name(&upper)?
                } else {
                    Key::from_name(key_part)?
                }
            } else {
                Key::from_name(key_part)?
            }
        }
    };

    Some(KeyboardShortcut::new(modifiers, key))
}

/// Calculate reorder parameters for the currently selected object.
///
/// `delta > 0` brings forward (index + 1); `delta < 0` sends backward (index - 1).
#[must_use]
pub fn reorder_params(editor: &Editor, delta: isize) -> Option<Json> {
    let slide_id = &editor.selection.slide;
    if slide_id.is_empty() {
        return None;
    }
    let obj_id = editor.selection.object.as_ref()?;
    let slide = editor.session.course.slide(slide_id)?;

    let (pos, len) = match editor.selection.layer.as_deref() {
        Some(lid) => {
            let layer = slide.layer(lid)?;
            let p = layer.objects.iter().position(|o| &o.id == obj_id)?;
            (p, layer.objects.len())
        }
        None => {
            let p = slide.objects.iter().position(|o| &o.id == obj_id)?;
            (p, slide.objects.len())
        }
    };

    if delta > 0 {
        if pos + 1 < len {
            Some(serde_json::json!({
                "slide": slide_id,
                "object": obj_id,
                "index": pos + 1,
            }))
        } else {
            None
        }
    } else if pos > 0 {
        Some(serde_json::json!({
            "slide": slide_id,
            "object": obj_id,
            "index": pos.saturating_sub(1),
        }))
    } else {
        None
    }
}

/// How a registry command that appears in a menu is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRoute {
    /// Build params from the current selection and run it.
    Action,
    /// Open Course Settings.
    OpenCourseSettings,
    /// Switch the bottom panel to Variables.
    OpenVariables,
    /// Open the New Trigger dialog.
    OpenTriggerDialog,
    /// Ask before deleting the current slide's scene.
    OpenSceneDelete,
    /// Bring/send the selected object.
    Reorder,
    /// Open the Find and Replace window.
    OpenFind,
    /// Open the Slides from Outline window.
    OpenOutline,
    /// Open the History window.
    OpenHistory,
}

/// The route for every registry command that has a menu entry.
///
/// A `None` here for a command with a non-empty menu would mean a permanently
/// greyed-out menu item, which `menu_routes_cover_every_menu_command` rejects.
#[must_use]
pub fn menu_route(id: &str) -> Option<MenuRoute> {
    match id {
        "course.update" | "course.set_player" | "course.set_quiz" => {
            Some(MenuRoute::OpenCourseSettings)
        }
        "variable.add" => Some(MenuRoute::OpenVariables),
        "trigger.add" => Some(MenuRoute::OpenTriggerDialog),
        "scene.delete" => Some(MenuRoute::OpenSceneDelete),
        "object.reorder" => Some(MenuRoute::Reorder),
        "course.find" => Some(MenuRoute::OpenFind),
        "course.import_outline" => Some(MenuRoute::OpenOutline),
        "edit.history" => Some(MenuRoute::OpenHistory),
        "course.validate" | "edit.undo" | "edit.redo" | "scene.add" | "slide.add"
        | "slide.delete" | "layer.add" | "layer.delete" | "object.duplicate" | "object.delete"
        | "object.group" | "object.ungroup" | "object.regroup" | "question.insert"
        | "question.delete" | "results.insert" | "certificate.insert" => Some(MenuRoute::Action),
        _ => None,
    }
}

/// Whether the current selection includes an object that belongs to a group.
///
/// The canvas context menu, the Arrange menu and its disabled reason all use
/// this one rule, so Ungroup is never offered for a lone, ungrouped object.
#[must_use]
pub(crate) fn can_ungroup(editor: &Editor) -> bool {
    if editor.selection.slide.is_empty() {
        return false;
    }
    let ids = editor.selection.ids();
    if ids.is_empty() {
        return false;
    }
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return false;
    };
    ids.iter().any(|id| {
        slide
            .object(id)
            .is_some_and(|(object, _)| object.group.is_some())
    })
}

/// Whether the current selection can be put back into its former group.
///
/// Every selected object must be ungrouped, share one `former_group` id on the
/// same layer, and have at least two surviving ungrouped former members on that
/// layer.
#[must_use]
pub(crate) fn can_regroup(editor: &Editor) -> bool {
    if editor.is_editing_custom_state() || editor.selection.slide.is_empty() {
        return false;
    }
    let ids = editor.selection.ids();
    if ids.is_empty() {
        return false;
    }
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return false;
    };
    let mut layer: Option<Option<&str>> = None;
    let mut former_id: Option<&str> = None;
    for id in &ids {
        let Some((object, owner)) = slide.object(id) else {
            return false;
        };
        if object.group.is_some() {
            return false;
        }
        let Some(fg) = object.former_group.as_deref() else {
            return false;
        };
        match (layer, former_id) {
            (None, None) => {
                layer = Some(owner);
                former_id = Some(fg);
            }
            (Some(expected_layer), Some(expected_fg)) => {
                if owner != expected_layer || fg != expected_fg {
                    return false;
                }
            }
            _ => return false,
        }
    }
    let (Some(layer), Some(former_id)) = (layer, former_id) else {
        return false;
    };
    let layer_objects = match layer {
        Some(lid) => slide
            .layer(lid)
            .map(|l| l.objects.as_slice())
            .unwrap_or(&[]),
        None => slide.objects.as_slice(),
    };
    layer_objects
        .iter()
        .filter(|o| o.group.is_none() && o.former_group.as_deref() == Some(former_id))
        .count()
        >= 2
}

/// Build parameters for the given command id from the current editor selection.
///
/// Returns `None` if the command has no adapter, or if the current selection is invalid
/// for this command.
#[must_use]
pub fn adapter(editor: &Editor, id: &str) -> Option<Json> {
    if editor.ui.master_view
        && matches!(
            id,
            "slide.add"
                | "slide.delete"
                | "layer.add"
                | "layer.delete"
                | "question.insert"
                | "question.delete"
        )
    {
        return None;
    }
    match id {
        "edit.undo" => {
            if editor.session.can_undo() {
                Some(serde_json::json!({}))
            } else {
                None
            }
        }
        "edit.redo" => {
            if editor.session.can_redo() {
                Some(serde_json::json!({}))
            } else {
                None
            }
        }
        "course.validate" | "scene.add" => Some(serde_json::json!({})),
        "slide.add" => {
            let slide_id = &editor.selection.slide;
            if slide_id.is_empty() || editor.session.course.slide(slide_id).is_none() {
                return None;
            }
            let scene_id = editor.session.course.scenes.iter().find_map(|sc| {
                if sc.slides.iter().any(|s| &s.id == slide_id) {
                    Some(sc.id.clone())
                } else {
                    None
                }
            })?;
            Some(serde_json::json!({
                "scene": scene_id,
                "after": slide_id,
                "title": crate::toolbar::next_slide_title(&editor.session.course),
            }))
        }
        "slide.delete" => {
            let slide_id = &editor.selection.slide;
            if slide_id.is_empty() || editor.session.course.slide(slide_id).is_none() {
                return None;
            }
            Some(serde_json::json!({ "slide": slide_id }))
        }
        "layer.add" => {
            let slide_id = &editor.selection.slide;
            if slide_id.is_empty() || editor.session.course.slide(slide_id).is_none() {
                return None;
            }
            Some(serde_json::json!({ "slide": slide_id }))
        }
        "layer.delete" => {
            let slide_id = &editor.selection.slide;
            let layer_id = editor.selection.layer.as_ref()?;
            let slide = editor.session.course.slide(slide_id)?;
            slide.layer(layer_id)?;
            Some(serde_json::json!({
                "slide": slide_id,
                "layer": layer_id,
            }))
        }
        "question.insert" => {
            let slide_id = &editor.selection.slide;
            let slide = editor.session.course.slide(slide_id)?;
            if slide.question.is_some() {
                return None;
            }
            Some(serde_json::json!({
                "slide": slide_id,
                "kind": "multiple_choice",
            }))
        }
        "question.delete" => {
            let slide_id = &editor.selection.slide;
            let slide = editor.session.course.slide(slide_id)?;
            slide.question.as_ref()?;
            Some(serde_json::json!({ "slide": slide_id }))
        }
        "object.delete" => {
            let slide_id = &editor.selection.slide;
            let obj_id = editor.selection.object.as_ref()?;
            if slide_id.is_empty() || editor.session.course.slide(slide_id).is_none() {
                return None;
            }
            Some(serde_json::json!({
                "slide": slide_id,
                "object": obj_id,
            }))
        }
        "object.duplicate" => {
            let slide_id = &editor.selection.slide;
            let obj_id = editor.selection.object.as_ref()?;
            if slide_id.is_empty() || editor.session.course.slide(slide_id).is_none() {
                return None;
            }
            Some(serde_json::json!({
                "slide": slide_id,
                "object": obj_id,
            }))
        }
        "object.reorder" | "object.bring_forward" => reorder_params(editor, 1),
        "object.reorder_backward" | "object.send_backward" => reorder_params(editor, -1),
        "object.group" => {
            let slide = &editor.selection.slide;
            let ids = editor.selection.ids();
            if slide.is_empty() || ids.len() < 2 {
                return None;
            }
            editor.session.course.slide(slide)?;
            Some(serde_json::json!({
                "slide": slide,
                "objects": ids,
            }))
        }
        "object.ungroup" => {
            let slide_id = &editor.selection.slide;
            if !can_ungroup(editor) {
                return None;
            }
            Some(serde_json::json!({
                "slide": slide_id,
                "objects": editor.selection.ids(),
            }))
        }
        "object.regroup" => {
            if !can_regroup(editor) {
                return None;
            }
            Some(serde_json::json!({
                "slide": editor.selection.slide,
                "objects": editor.selection.ids(),
            }))
        }
        "group.set_interactive" => {
            if editor.is_editing_custom_state() {
                return None;
            }
            let (slide_id, group_id, is_interactive) = selected_group_interactive_info(editor)?;
            Some(serde_json::json!({
                "slide": slide_id,
                "group": group_id,
                "interactive": !is_interactive,
            }))
        }
        _ => None,
    }
}

/// Returns a human-readable explanation of why a command is disabled.
#[must_use]
pub fn adapter_reason(editor: &Editor, id: &str) -> &'static str {
    if editor.ui.master_view
        && matches!(
            id,
            "slide.add"
                | "slide.delete"
                | "layer.add"
                | "layer.delete"
                | "question.insert"
                | "question.delete"
        )
    {
        return "Not available in slide masters";
    }
    match id {
        "edit.undo" => "Nothing to undo",
        "edit.redo" => "Nothing to redo",
        "slide.add" | "slide.delete" | "layer.add" => {
            if editor.selection.slide.is_empty() {
                "Select a slide first"
            } else {
                "Slide not found"
            }
        }
        "layer.delete" => {
            if editor.selection.layer.is_none() {
                "Select a layer first"
            } else {
                "Layer not found"
            }
        }
        "question.insert" => "This slide already has a question",
        "question.delete" => "This slide has no question",
        "scene.delete" => {
            if editor.selection.slide.is_empty() {
                "Select a slide first"
            } else if editor.session.course.scenes.len() <= 1 {
                "A course needs at least one scene"
            } else {
                "Scene not found"
            }
        }
        "object.delete" | "object.duplicate" => {
            if editor.selection.object.is_none() {
                "Select an object first"
            } else {
                "Object not found"
            }
        }
        "object.reorder" | "object.bring_forward" => {
            if editor.selection.object.is_none() {
                "Select an object first"
            } else if !can_reorder(editor, 1) {
                "Object is already at the front"
            } else {
                ""
            }
        }
        "object.reorder_backward" | "object.send_backward" => {
            if editor.selection.object.is_none() {
                "Select an object first"
            } else if !can_reorder(editor, -1) {
                "Object is already at the back"
            } else {
                ""
            }
        }
        "object.group" => {
            if editor.selection.object.is_none() {
                "Select an object first"
            } else {
                "Select at least two objects"
            }
        }
        "object.ungroup" => {
            if editor.selection.object.is_none() {
                "Select an object first"
            } else if !can_ungroup(editor) {
                "This object isn't in a group"
            } else {
                ""
            }
        }
        "object.regroup" => {
            if editor.is_editing_custom_state() {
                crate::STATE_LOCK_TOOLTIP
            } else if editor.selection.object.is_none() {
                "Select an object first"
            } else {
                "Select a former group member with at least one other former member on this layer"
            }
        }
        "group.set_interactive" => {
            if editor.ui.master_view {
                "Not available in slide masters"
            } else if editor.is_editing_custom_state() {
                crate::STATE_LOCK_TOOLTIP
            } else {
                "Select a group first"
            }
        }
        _ => "Command not yet implemented",
    }
}

/// Render the menu bar.
pub fn show_menu_bar(editor: &mut Editor, ui: &mut Ui, requests: &mut Vec<EditorRequest>) {
    let mut action_to_run: Option<(&'static str, Json)> = None;

    // Collect top-level categories from the command registry in appearance order.
    let mut categories: Vec<&'static str> = Vec::new();
    for cmd in registry() {
        if let Some((first, _)) = cmd.menu.split_once('/')
            && !categories.contains(&first)
        {
            categories.push(first);
        }
    }

    MenuBar::new().ui(ui, |ui| {
        // 1. File menu (always first, combining shell requests and any File/* commands)
        ui.menu_button(tl!("File"), |ui| {
            if menu_button(
                ui,
                tl!("New"),
                Some(shortcut_for_action(ShortcutAction::NewCourse)),
                true,
                None,
            )
            .clicked()
            {
                requests.push(EditorRequest::New);
                ui.close();
            }

            let desktop_file_ops = editor.file_ops_available && !cfg!(target_arch = "wasm32");

            if menu_button(
                ui,
                crate::tc!("verb", "Open…"),
                Some(shortcut_for_action(ShortcutAction::OpenCourse)),
                editor.file_ops_available,
                Some(tl!(FILE_OPS_DISABLED_MSG)),
            )
            .clicked()
            {
                requests.push(EditorRequest::Open);
                ui.close();
            }

            file_op_item(
                ui,
                desktop_file_ops,
                "Open folder…",
                "Open a project folder, such as one kept in git",
                EditorRequest::OpenFolder,
                requests,
            );

            if desktop_file_ops {
                ui.menu_button(tl!("Open recent"), |ui| {
                    if editor.recent_files.is_empty() {
                        let p = coursecraft_render::palette(ui.ctx());
                        ui.label(
                            coursecraft_render::small(tl!("No recent files"))
                                .color(p.text_disabled),
                        );
                    } else {
                        for (idx, full_path) in editor.recent_files.iter().enumerate() {
                            let name = std::path::Path::new(full_path)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(full_path);
                            if ui.button(name).on_hover_text(full_path).clicked() {
                                requests.push(EditorRequest::OpenRecent(idx));
                                ui.close();
                            }
                        }
                    }
                });
            } else {
                ui.add_enabled(false, Button::new(tl!("Open recent")))
                    .on_disabled_hover_text(crate::tl!("Recent files are desktop-only"));
            }

            ui.separator();

            if menu_button(
                ui,
                tl!("Save"),
                Some(shortcut_for_action(ShortcutAction::Save)),
                editor.file_ops_available,
                Some(tl!(FILE_OPS_DISABLED_MSG)),
            )
            .clicked()
            {
                editor.flush_pending_edits();
                requests.push(EditorRequest::Save);
                ui.close();
            }

            if menu_button(
                ui,
                tl!("Save as…"),
                Some(shortcut_for_action(ShortcutAction::SaveAs)),
                editor.file_ops_available,
                Some(tl!(FILE_OPS_DISABLED_MSG)),
            )
            .clicked()
            {
                editor.flush_pending_edits();
                requests.push(EditorRequest::SaveAs);
                ui.close();
            }

            let prev_requests = requests.len();
            file_op_item(
                ui,
                desktop_file_ops,
                "Save as project folder (for git)…",
                "Save as a folder of plain files that git can track",
                EditorRequest::SaveAsFolder,
                requests,
            );
            if requests.len() > prev_requests {
                editor.flush_pending_edits();
            }

            let history_ready = desktop_file_ops && editor.ui.versions.has_file;
            let history = ui.add_enabled(history_ready, Button::new(tl!("Version history…")));
            let history = if desktop_file_ops {
                history.on_disabled_hover_text(tl!("Save the course first to start its history."))
            } else {
                history.on_disabled_hover_text(tl!(FILE_OPS_DISABLED_MSG))
            };
            if history.clicked() {
                requests.push(EditorRequest::ShowVersionHistory);
                ui.close();
            }

            ui.separator();

            if menu_button(
                ui,
                tl!("Preferences…"),
                Some(shortcut_for_action(ShortcutAction::Preferences)),
                true,
                None,
            )
            .clicked()
            {
                editor.open_preferences();
                ui.close();
            }
            if ui.button(tl!("Slide size…")).clicked() {
                editor.open_slide_size_dialog();
                ui.close();
            }

            if ui.button(tl!("Welcome screen")).clicked() {
                editor.flush_pending_edits();
                editor.ui.show_welcome = true;
                // The Start page, not the section of the File page that was open last.
                editor.ui.file_page.section = crate::file_page::FileSection::Start;
                ui.close();
            }

            ui.separator();

            ui.menu_button(tl!("Import"), |ui| {
                if ui.button(tl!("PowerPoint (.pptx)…")).clicked() {
                    requests.push(EditorRequest::PickPptx);
                    ui.close();
                }
                if ui.button(tl!("SCORM Package…")).clicked() {
                    requests.push(EditorRequest::PickScorm);
                    ui.close();
                }
                if ui.button(tl!("Course from document…")).clicked() {
                    editor.open_document_dialog();
                    ui.close();
                }
                if ui.button(tl!("Slides from outline…")).clicked() {
                    editor.open_outline_dialog();
                    ui.close();
                }
                if ui
                    .add_enabled(
                        desktop_file_ops,
                        Button::new(crate::tl!("Questions from spreadsheet (CSV)…")),
                    )
                    .on_disabled_hover_text(tl!(FILE_OPS_DISABLED_MSG))
                    .clicked()
                {
                    requests.push(EditorRequest::ImportQuestionsCsv);
                    ui.close();
                }
                if ui
                    .add_enabled(desktop_file_ops, Button::new(tl!("Translation (XLIFF)…")))
                    .on_disabled_hover_text(tl!(FILE_OPS_DISABLED_MSG))
                    .clicked()
                {
                    requests.push(EditorRequest::ImportTranslation);
                    ui.close();
                }
                if ui
                    .add_enabled(
                        desktop_file_ops,
                        Button::new(crate::tl!("Import feedback…")),
                    )
                    .on_disabled_hover_text(tl!(FILE_OPS_DISABLED_MSG))
                    .clicked()
                {
                    requests.push(EditorRequest::ImportFeedbackCsv);
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(desktop_file_ops, Button::new(tl!("Media files…")))
                    .on_disabled_hover_text(tl!(FILE_OPS_DISABLED_MSG))
                    .clicked()
                {
                    requests.push(EditorRequest::PickMediaFiles);
                    ui.close();
                }
                if ui.button(tl!("Font…")).clicked() {
                    requests.push(EditorRequest::PickFonts);
                    ui.close();
                }
            });

            ui.menu_button(tl!("Export"), |ui| {
                if ui.button(tl!("Video (MP4)…")).clicked() {
                    editor.open_export_dialog();
                    ui.close();
                }
                if ui.button(tl!("PDF for review…")).clicked() {
                    editor.open_export_review(crate::ReviewFormat::Pdf);
                    ui.close();
                }
                if ui.button(tl!("Word for review…")).clicked() {
                    editor.open_export_review(crate::ReviewFormat::Word);
                    ui.close();
                }
                if ui
                    .add_enabled(desktop_file_ops, Button::new(tl!("Translation (XLIFF)…")))
                    .on_disabled_hover_text(tl!(FILE_OPS_DISABLED_MSG))
                    .clicked()
                {
                    editor.ui.show_export_translation = true;
                    ui.close();
                }
            });

            if ui.button(tl!("Manage fonts…")).clicked() {
                editor.ui.show_fonts_window = true;
                ui.close();
            }

            ui.separator();

            if menu_button(
                ui,
                tl!("Publish…"),
                Some(shortcut_for_action(ShortcutAction::Publish)),
                editor.file_ops_available,
                Some(tl!(FILE_OPS_DISABLED_MSG)),
            )
            .clicked()
            {
                editor.flush_pending_edits();
                editor.open_publish_dialog();
                ui.close();
            }

            ui.separator();

            // Registry items under File/
            for cmd in registry() {
                if let Some(sub) = cmd.menu.strip_prefix("File/")
                    && !sub.starts_with("Import/")
                {
                    render_registry_menu_item(
                        editor,
                        ui,
                        cmd,
                        crate::i18n::tid(cmd.id, sub),
                        &mut action_to_run,
                    );
                }
            }

            ui.separator();
            if menu_button(
                ui,
                crate::tl!("Close"),
                Some(shortcut_for_action(ShortcutAction::CloseCourse)),
                desktop_file_ops && !editor.ui.show_welcome,
                Some(crate::tl!(
                    "Close is desktop-only, and needs an open course"
                )),
            )
            .clicked()
            {
                editor.flush_pending_edits();
                requests.push(EditorRequest::Close);
                ui.close();
            }
            if ui
                .add_enabled(desktop_file_ops, Button::new(crate::tl!("Quit")))
                .on_disabled_hover_text(crate::tl!(
                    "Quit is desktop-only — close the browser tab to quit"
                ))
                .clicked()
            {
                editor.flush_pending_edits();
                requests.push(EditorRequest::Quit);
                ui.close();
            }
        });

        // 2. Other categories from the registry. Insert lives on the ribbon's
        // Insert and Slides tabs while the ribbon is on.
        for category in categories {
            if category == "File" || (category == "Insert" && editor.ui.ribbon.visible) {
                continue;
            }
            if category == "Edit" {
                ui.menu_button(tl!("Edit"), |ui| {
                    show_edit_menu(editor, ui, &mut action_to_run);
                });
                continue;
            }
            ui.menu_button(tl!(category), |ui| {
                render_category_menu_items(editor, ui, category, &mut action_to_run, requests);
            });
        }

        // Slide menu
        ui.menu_button(tl!("Slide"), |ui| {
            if ui.button(tl!("Slide size…")).clicked() {
                editor.open_slide_size_dialog();
                ui.close();
            }
        });

        // View menu (Theme preference selection)
        ui.menu_button(tl!("View"), |ui| {
            let mut masters_on = editor.ui.master_view;
            if ui.checkbox(&mut masters_on, tl!("Slide masters")).changed() {
                editor.toggle_master_view();
                ui.close();
            }
            ui.checkbox(&mut editor.ui.show_media_library, tl!("Media library"));
            ui.checkbox(&mut editor.ui.ribbon.visible, tl!("Ribbon"))
                .on_hover_text(tl!(
                    "Commands in tabs above the slide. Off shows the older toolbar."
                ));
            ui.checkbox(&mut editor.ui.dock.enabled, tl!("Docked Panels"))
                .on_hover_text(tl!(
                    "Move, tab, float and close the panels. Off keeps them fixed."
                ));
            panels_menu(editor, ui);
            if menu_button(
                ui,
                tl!("Course map"),
                Some(shortcut_for_action(ShortcutAction::CourseMap)),
                !editor.ui.master_view,
                Some(tl!("Not available in slide masters")),
            )
            .clicked()
            {
                editor.flush_pending_edits();
                editor.ui.story_view = !editor.ui.story_view;
                ui.close();
            }
            ui.separator();
            if menu_button(
                ui,
                tl!("Zoom to fit"),
                Some(shortcut_for_action(ShortcutAction::ZoomFit)),
                true,
                None,
            )
            .clicked()
            {
                editor.ui.zoom = crate::ZoomLevel::Fit;
                ui.close();
            }
            if menu_button(
                ui,
                tl!("Zoom in"),
                Some(shortcut_for_action(ShortcutAction::ZoomIn)),
                true,
                None,
            )
            .clicked()
            {
                editor.zoom_in();
                ui.close();
            }
            if menu_button(
                ui,
                tl!("Zoom out"),
                Some(shortcut_for_action(ShortcutAction::ZoomOut)),
                true,
                None,
            )
            .clicked()
            {
                editor.zoom_out();
                ui.close();
            }
            ui.separator();
            ui.menu_button(tl!("Theme"), |ui| {
                let current = editor.theme_pref;
                for (pref, label) in [
                    (coursecraft_render::ThemePref::Dark, "Dark"),
                    (coursecraft_render::ThemePref::Light, "Light"),
                    (coursecraft_render::ThemePref::System, "Match system"),
                ] {
                    let loc = if label == "Light" {
                        crate::tc!("theme", "Light")
                    } else {
                        tl!(label)
                    };
                    if ui.radio(current == pref, loc).clicked() {
                        editor.theme_pref = pref;
                        requests.push(EditorRequest::SetTheme(pref));
                        ui.close();
                    }
                }
            });
            ui.separator();
            ui.checkbox(&mut editor.ui.snap_to_guides, tl!("Snap to guides"));
            let mut flow_arrows = editor.ui.prefs.flow_arrows;
            if ui
                .checkbox(&mut flow_arrows, crate::tl!("Flow arrows"))
                .changed()
            {
                editor.set_flow_arrows(flow_arrows);
                requests.push(EditorRequest::SetFlowArrows(flow_arrows));
            }
            let mut show_off_slide = editor.ui.prefs.show_off_slide_objects;
            if ui
                .checkbox(
                    &mut show_off_slide,
                    crate::tl!("Show objects off the slide"),
                )
                .changed()
            {
                editor.set_show_off_slide_objects(show_off_slide);
            }
            ui.separator();
            let mut show_rulers = editor.session.course.editor.show_rulers;
            if ui.checkbox(&mut show_rulers, tl!("Rulers")).changed() {
                editor.run(
                    "view.set",
                    serde_json::json!({ "show_rulers": show_rulers }),
                );
            }
            let mut show_grid = editor.session.course.editor.show_grid;
            if ui.checkbox(&mut show_grid, tl!("Grid")).changed() {
                editor.run("view.set", serde_json::json!({ "show_grid": show_grid }));
            }
            let mut snap_to_grid = editor.session.course.editor.snap_to_grid;
            if ui
                .checkbox(&mut snap_to_grid, tl!("Snap to grid"))
                .changed()
            {
                editor.run(
                    "view.set",
                    serde_json::json!({ "snap_to_grid": snap_to_grid }),
                );
            }
            let mut show_guides = editor.session.course.editor.show_guides;
            if ui.checkbox(&mut show_guides, tl!("Guides")).changed() {
                editor.run(
                    "view.set",
                    serde_json::json!({ "show_guides": show_guides }),
                );
            }
            ui.separator();
            let (hidden_ids, locked_ids) =
                crate::timeline::hidden_and_locked_ids(&editor.session.course, &editor.selection);
            if ui
                .add_enabled(
                    !hidden_ids.is_empty(),
                    Button::new(tl!("Show all hidden objects")),
                )
                .on_disabled_hover_text(tl!("No hidden objects on this slide"))
                .clicked()
            {
                let slide_id = editor.selection.slide.clone();
                editor.run(
                    "object.hide_in_editor",
                    serde_json::json!({
                        "slide": slide_id,
                        "objects": hidden_ids,
                        "hidden": false,
                    }),
                );
                ui.close();
            }
            if ui
                .add_enabled(
                    !locked_ids.is_empty(),
                    Button::new(tl!("Unlock all objects")),
                )
                .on_disabled_hover_text(tl!("No locked objects on this slide"))
                .clicked()
            {
                let slide_id = editor.selection.slide.clone();
                editor.run(
                    "object.lock",
                    serde_json::json!({
                        "slide": slide_id,
                        "objects": locked_ids,
                        "locked": false,
                    }),
                );
                ui.close();
            }
        });

        // 3. Preview menu
        ui.menu_button(tl!("Preview"), |ui| {
            show_preview_menu_items(editor, ui, requests);
        });

        // 4. Help menu
        ui.menu_button(tl!("Help"), |ui| {
            if menu_button(
                ui,
                tl!("Keyboard shortcuts"),
                Some(shortcut_for_action(ShortcutAction::KeyboardShortcuts)),
                true,
                None,
            )
            .clicked()
            {
                editor.ui.show_shortcuts_dialog = true;
                ui.close();
            }
            if editor.automation_available {
                ui.separator();
                let mut enabled = editor.automation_enabled;
                if ui.checkbox(&mut enabled, tl!("Allow automation")).changed() {
                    editor.automation_enabled = enabled;
                    requests.push(EditorRequest::SetAutomation(enabled));
                }
            }
            ui.separator();
            if ui
                .add_enabled(
                    editor.automation_available,
                    Button::new(crate::tl!("Connect an AI agent…")),
                )
                .on_disabled_hover_text(crate::tl!("AI agent connection is desktop-only"))
                .clicked()
            {
                editor.open_agent_settings();
                ui.close();
            }
            ui.separator();
            show_project_help_items(editor, ui, requests);
        });
    });

    if let Some((cmd, params)) = action_to_run {
        if cmd == "scene.add" {
            // A new scene from the menu starts with a slide, like the toolbar.
            crate::toolbar::add_new_scene(editor);
        } else {
            editor.run(cmd, params);
        }
    }
}

/// View › Panels: show or hide each docked panel, and reset the arrangement.
pub(crate) fn panels_menu(editor: &mut Editor, ui: &mut Ui) {
    let docked = editor.ui.dock.enabled;
    ui.add_enabled_ui(docked, |ui| {
        ui.menu_button(tl!("Panels"), |ui| {
            for panel in crate::dock::Panel::ALL {
                if panel == crate::dock::Panel::Canvas {
                    continue;
                }
                let mut open = crate::dock::is_open(editor, panel);
                if ui.checkbox(&mut open, tl!(panel.label())).changed() {
                    crate::dock::set_open(editor, panel, open);
                }
            }
            ui.separator();
            if ui.button(tl!("Reset Panel Layout")).clicked() {
                crate::dock::reset(editor);
                ui.close();
            }
        })
        .response
        .on_disabled_hover_text(tl!("Turn on Docked Panels first"));
    });
}

/// Shared menu items for both the top-level **Preview** menu and the toolbar's
/// Preview caret popup.
pub(crate) fn show_preview_menu_items(
    editor: &mut Editor,
    ui: &mut Ui,
    requests: &mut Vec<EditorRequest>,
) {
    let master_view = editor.ui.master_view;
    let slide_id = editor.selection.slide.clone();
    let slide_empty = slide_id.is_empty();
    let on_bank_slide = !slide_empty && editor.session.course.bank_slide(&slide_id).is_some();

    let can_preview_current = !master_view && !on_bank_slide && !slide_empty;
    let current_disabled_reason = if master_view {
        crate::tl!("Not available in slide masters")
    } else if on_bank_slide {
        crate::tl!("Question bank slides can't be previewed directly")
    } else {
        crate::tl!("Select a slide first")
    };

    if menu_button(
        ui,
        tl!("Preview this slide"),
        Some(shortcut_for_action(ShortcutAction::PreviewThisSlide)),
        can_preview_current,
        Some(current_disabled_reason),
    )
    .clicked()
    {
        editor.flush_pending_edits();
        crate::toolbar::preview_slide(editor, requests);
        ui.close();
    }

    let can_preview_scene = can_preview_current
        && editor
            .session
            .course
            .scenes
            .iter()
            .any(|scene| scene.slides.iter().any(|slide| slide.id == slide_id));
    if menu_button(
        ui,
        crate::tl!("Preview this scene"),
        None,
        can_preview_scene,
        Some(current_disabled_reason),
    )
    .clicked()
    {
        editor.flush_pending_edits();
        if let Some(first) = editor.open_preview_scene(&slide_id) {
            requests.push(EditorRequest::Preview { slide: first });
        }
        ui.close();
    }

    if menu_button(
        ui,
        tl!("Preview from here"),
        Some(shortcut_for_action(ShortcutAction::PreviewFromHere)),
        can_preview_current,
        Some(current_disabled_reason),
    )
    .clicked()
    {
        editor.flush_pending_edits();
        editor.open_preview_from(&slide_id);
        requests.push(EditorRequest::Preview { slide: slide_id });
        ui.close();
    }

    let selected_non_bank_count = editor
        .selection
        .slide_ids()
        .iter()
        .filter(|id| !id.is_empty() && editor.session.course.bank_slide(id).is_none())
        .count();
    let can_preview_selected = !master_view && selected_non_bank_count >= 2;
    let selected_disabled_reason = if master_view {
        tl!("Not available in slide masters")
    } else {
        tl!("Select two or more slides to preview them")
    };
    if menu_button(
        ui,
        tl!("Preview selected slides"),
        None,
        can_preview_selected,
        Some(selected_disabled_reason),
    )
    .clicked()
    {
        editor.flush_pending_edits();
        let slide = editor.selection.slide.clone();
        editor.open_preview_selected();
        requests.push(EditorRequest::Preview { slide });
        ui.close();
    }

    if menu_button(
        ui,
        tl!("Preview whole course"),
        Some(shortcut_for_action(ShortcutAction::PreviewWholeCourse)),
        !master_view,
        Some(tl!("Not available in slide masters")),
    )
    .clicked()
    {
        editor.flush_pending_edits();
        editor.open_preview_at(None);
        requests.push(EditorRequest::Preview {
            slide: String::new(),
        });
        ui.close();
    }
}

/// Help items that report a problem or open the project's pages on GitHub.
fn show_project_help_items(editor: &mut Editor, ui: &mut Ui, requests: &mut Vec<EditorRequest>) {
    use crate::project_links::REPO_URL;
    use crate::report::{open_feature_request, open_link};

    if ui.button(tl!("Report a problem…")).clicked() {
        editor.open_report();
        ui.close();
    }
    if ui.button(tl!("Suggest a feature…")).clicked() {
        open_feature_request(ui.ctx());
        ui.close();
    }
    if ui.button(tl!("CourseCraft on GitHub")).clicked() {
        open_link(ui.ctx(), REPO_URL);
        ui.close();
    }
    if editor.updates_available && ui.button(tl!("Check for updates…")).clicked() {
        requests.push(EditorRequest::CheckForUpdates);
        ui.close();
    }
}

pub(crate) fn format_undo_redo_label(prefix: &str, name: &str) -> String {
    const KEEP_CAPS: &[&str] = &[
        "AI",
        "CSV",
        "XLIFF",
        "Lottie",
        "PowerPoint",
        "PDF",
        "MP4",
        "Word",
        "SCORM",
        "LTI",
        "CourseCraft",
    ];
    let first_word = name
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("");
    let translated = crate::tl!(name);
    let final_cmd = if crate::i18n::current() == crate::i18n::Lang::EN {
        if KEEP_CAPS.contains(&first_word) {
            name.to_owned()
        } else {
            let mut chars = name.chars();
            match chars.next() {
                Some(first) if first.is_ascii_uppercase() => {
                    format!("{}{}", first.to_ascii_lowercase(), chars.as_str())
                }
                _ => name.to_owned(),
            }
        }
    } else {
        translated.to_owned()
    };
    match prefix {
        "Undo" => crate::i18n::translate_with("Undo {command}", &[("command", &final_cmd)]),
        "Redo" => crate::i18n::translate_with("Redo {command}", &[("command", &final_cmd)]),
        _ => crate::i18n::translate_with(
            "{prefix} {command}",
            &[("prefix", prefix), ("command", &final_cmd)],
        ),
    }
}

/// Why file and publish commands are disabled where there is no file system.
pub(crate) const FILE_OPS_DISABLED_MSG: &str =
    "Opening and saving files is desktop-only in this version";

/// Whether Cut, Copy and Paste can run now, each with its disabled reason.
/// The Edit menu and the ribbon's Clipboard group share these rules.
pub(crate) struct ClipboardRules {
    pub cut: Result<(), &'static str>,
    pub copy: Result<(), &'static str>,
    pub paste: Result<(), &'static str>,
}

pub(crate) fn clipboard_rules(editor: &Editor) -> ClipboardRules {
    let has_objects = editor.selection.object.is_some();
    let has_slide = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .is_some();
    let navigator = editor.ui.last_active_area == crate::ActiveArea::Navigator;
    if editor.ui.master_view {
        let reason = Err("Not available in slide masters");
        return ClipboardRules {
            cut: reason,
            copy: reason,
            paste: reason,
        };
    }
    let can_cut_slide = editor.session.course.slides().count() > 1;
    let cut = if (navigator && has_slide && can_cut_slide) || (!navigator && has_objects) {
        Ok(())
    } else if navigator {
        Err("Can't cut the only slide")
    } else {
        Err("Select an object first")
    };
    let copy = if (navigator && has_slide) || (!navigator && has_objects) {
        Ok(())
    } else {
        Err("Select something first")
    };
    let paste = if editor.ui.clipboard.is_some() || editor.file_ops_available {
        Ok(())
    } else {
        Err("Nothing to paste")
    };
    ClipboardRules { cut, copy, paste }
}

/// Paste: through the system clipboard on the desktop, else the editor's own.
pub(crate) fn paste_now(editor: &mut Editor, ctx: &egui::Context) {
    if editor.file_ops_available {
        crate::clipboard::request_system_paste(editor, ctx, None);
    } else {
        crate::clipboard::paste_private(editor);
    }
}

fn show_edit_menu(
    editor: &mut Editor,
    ui: &mut Ui,
    action_to_run: &mut Option<(&'static str, serde_json::Value)>,
) {
    for id in ["edit.undo", "edit.redo"] {
        if let Some(cmd) = registry().iter().find(|cmd| cmd.id == id) {
            let dynamic_label;
            let label = match id {
                "edit.undo" => {
                    if let Some(name) = editor.session.undo_names().first() {
                        dynamic_label = format_undo_redo_label("Undo", name);
                        dynamic_label.as_str()
                    } else {
                        crate::i18n::tid(cmd.id, cmd.label)
                    }
                }
                "edit.redo" => {
                    if let Some(name) = editor.session.redo_names().first() {
                        dynamic_label = format_undo_redo_label("Redo", name);
                        dynamic_label.as_str()
                    } else {
                        crate::i18n::tid(cmd.id, cmd.label)
                    }
                }
                _ => crate::i18n::tid(cmd.id, cmd.label),
            };
            render_registry_menu_item(editor, ui, cmd, label, action_to_run);
        }
    }
    ui.separator();

    let rules = clipboard_rules(editor);
    if menu_button(
        ui,
        tl!("Cut"),
        Some(shortcut_for_action(ShortcutAction::Cut)),
        rules.cut.is_ok(),
        rules.cut.err(),
    )
    .clicked()
    {
        crate::clipboard::cut(editor);
        ui.close();
    }

    if menu_button(
        ui,
        tl!("Copy"),
        Some(shortcut_for_action(ShortcutAction::Copy)),
        rules.copy.is_ok(),
        rules.copy.err(),
    )
    .clicked()
    {
        crate::clipboard::copy(editor);
        ui.close();
    }

    if menu_button(
        ui,
        tl!("Paste"),
        Some(shortcut_for_action(ShortcutAction::Paste)),
        rules.paste.is_ok(),
        rules.paste.err(),
    )
    .clicked()
    {
        paste_now(editor, ui.ctx());
        ui.close();
    }

    if menu_button(
        ui,
        tl!("Select all"),
        Some(shortcut_for_action(ShortcutAction::SelectAll)),
        true,
        None,
    )
    .clicked()
    {
        editor.select_all_objects();
        ui.close();
    }

    ui.separator();
    if menu_button(
        ui,
        tl!("Check spelling…"),
        Some(shortcut_for_action(ShortcutAction::CheckSpelling)),
        true,
        None,
    )
    .clicked()
    {
        crate::spell_check::open(editor);
        ui.close();
    }
    ui.separator();

    for cmd in registry() {
        if let Some(label) = cmd.menu.strip_prefix("Edit/")
            && cmd.id != "edit.undo"
            && cmd.id != "edit.redo"
        {
            render_registry_menu_item(
                editor,
                ui,
                cmd,
                crate::i18n::tid(cmd.id, label),
                action_to_run,
            );
        }
    }
}

/// The Arrange menu's entries (order, group, align, distribute), for the ribbon.
pub(crate) fn arrange_menu_items(
    editor: &mut Editor,
    ui: &mut Ui,
    action_to_run: &mut Option<(&'static str, serde_json::Value)>,
    requests: &mut Vec<EditorRequest>,
) {
    render_category_menu_items(editor, ui, "Arrange", action_to_run, requests);
}

fn render_category_menu_items(
    editor: &mut Editor,
    ui: &mut Ui,
    category: &str,
    action_to_run: &mut Option<(&'static str, serde_json::Value)>,
    requests: &mut Vec<EditorRequest>,
) {
    let prefix = format!("{category}/");
    for cmd in registry() {
        if let Some(label) = cmd.menu.strip_prefix(&prefix) {
            render_registry_menu_item(
                editor,
                ui,
                cmd,
                crate::i18n::tid(cmd.id, label),
                action_to_run,
            );
        }
    }
    render_extra_category_items(editor, ui, category, requests, action_to_run);
}

fn can_reorder(editor: &Editor, delta: isize) -> bool {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return false;
    };
    let ids: Vec<&str> = match editor.selection.layer.as_deref() {
        Some(lid) => slide
            .layer(lid)
            .map(|layer| layer.objects.iter().map(|o| o.id.as_str()).collect())
            .unwrap_or_default(),
        None => slide.objects.iter().map(|o| o.id.as_str()).collect(),
    };
    let selected = editor.selection.ids();
    let selected: std::collections::BTreeSet<&str> = selected.iter().map(String::as_str).collect();
    if selected.is_empty() {
        return false;
    }
    if delta > 0 {
        ids.iter().enumerate().any(|(i, id)| {
            selected.contains(id) && ids.get(i + 1).is_some_and(|n| !selected.contains(n))
        })
    } else {
        ids.iter().enumerate().any(|(i, id)| {
            selected.contains(id) && i > 0 && ids.get(i - 1).is_some_and(|p| !selected.contains(p))
        })
    }
}

fn render_reorder_menu_item(editor: &mut Editor, ui: &mut Ui) {
    let can_forward = can_reorder(editor, 1);
    let can_backward = can_reorder(editor, -1);
    let forward_reason = if editor.selection.object.is_none() {
        tl!("Select an object first")
    } else {
        tl!("Object is already at the front")
    };
    let backward_reason = if editor.selection.object.is_none() {
        tl!("Select an object first")
    } else {
        tl!("Object is already at the back")
    };

    if can_forward {
        if ui.button(tl!("Bring to front")).clicked() {
            editor.reorder_selection_to(true);
            ui.close();
        }
        if ui.button(tl!("Bring forward")).clicked() {
            editor.reorder_selection(1);
            ui.close();
        }
    } else {
        ui.add_enabled(false, Button::new(tl!("Bring to front")))
            .on_disabled_hover_text(forward_reason);
        ui.add_enabled(false, Button::new(tl!("Bring forward")))
            .on_disabled_hover_text(forward_reason);
    }

    if can_backward {
        if ui.button(tl!("Send backward")).clicked() {
            editor.reorder_selection(-1);
            ui.close();
        }
        if ui.button(tl!("Send to back")).clicked() {
            editor.reorder_selection_to(false);
            ui.close();
        }
    } else {
        ui.add_enabled(false, Button::new(tl!("Send backward")))
            .on_disabled_hover_text(backward_reason);
        ui.add_enabled(false, Button::new(tl!("Send to back")))
            .on_disabled_hover_text(backward_reason);
    }
}

/// Stacking and edit items for an object row's context menu.
///
/// The canvas and the timeline row menu share this path so their items,
/// shortcuts and disabled rules stay identical.
pub(crate) fn show_object_row_menu(editor: &mut Editor, ui: &mut Ui) {
    let has_selection = editor.selection.object.is_some();
    let master_view = editor.ui.master_view;

    let cut_enabled = has_selection && !master_view;
    let cut_reason = if master_view {
        tl!("Not available in slide masters")
    } else {
        tl!("Select an object first")
    };
    if menu_button(
        ui,
        tl!("Cut"),
        Some(shortcut_for_action(ShortcutAction::Cut)),
        cut_enabled,
        Some(cut_reason),
    )
    .clicked()
    {
        crate::clipboard::cut(editor);
        ui.close();
    }

    let copy_enabled = has_selection && !master_view;
    let copy_reason = if master_view {
        tl!("Not available in slide masters")
    } else {
        tl!("Select an object first")
    };
    if menu_button(
        ui,
        tl!("Copy"),
        Some(shortcut_for_action(ShortcutAction::Copy)),
        copy_enabled,
        Some(copy_reason),
    )
    .clicked()
    {
        crate::clipboard::copy(editor);
        ui.close();
    }

    let paste_enabled = paste_enabled(editor);
    let paste_reason = if master_view {
        tl!("Not available in slide masters")
    } else {
        tl!("Nothing copied yet")
    };
    if menu_button(
        ui,
        tl!("Paste"),
        Some(shortcut_for_action(ShortcutAction::Paste)),
        paste_enabled,
        Some(paste_reason),
    )
    .clicked()
    {
        crate::clipboard::paste_private(editor);
        ui.close();
    }
    render_paste_special_menu_item(editor, ui);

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

    let path_selected = editor
        .selection
        .object
        .as_ref()
        .and_then(|id| {
            editor
                .session
                .course
                .slide(&editor.selection.slide)
                .and_then(|slide| slide.object(id))
        })
        .is_some_and(|(object, _)| {
            matches!(&object.kind, coursecraft_course::ObjectKind::Path { path }
                if crate::canvas::path_points_editable(path))
        });
    if path_selected && ui.button(tl!("Edit points")).clicked() {
        if let Some(id) = editor.selection.object.clone() {
            crate::canvas::start_path_edit(editor, &id);
        }
        ui.close();
    }

    let (all_shapes, any_locked, edit_text_target, is_single_shape) =
        object_menu_selection_info(editor);
    render_shape_and_text_menu_items(editor, ui, all_shapes, any_locked, edit_text_target);

    let single_non_master = has_selection && !editor.selection.is_multi() && !master_view;
    let edit_states = Button::new(tl!("Edit states…"));
    if ui
        .add_enabled(single_non_master, edit_states)
        .on_disabled_hover_text(if master_view {
            tl!("Master objects don't have states")
        } else if editor.selection.is_multi() {
            tl!("Select a single object")
        } else {
            tl!("Select an object first")
        })
        .clicked()
    {
        if let Some(state_name) = editor.ui.preview_state.clone().filter(|s| s != "normal")
            && let Some(obj_id) = editor.selection.object.clone()
        {
            let slide_id = editor.selection.slide.clone();
            editor.enter_edit_state(&slide_id, &obj_id, &state_name);
        }
        crate::dock::request_bottom_tab(editor, crate::BottomTab::States);
        ui.close();
    }
    render_media_object_menu_items(editor, ui);
    let mut save_scale: Option<f32> = None;
    render_save_picture_submenu(
        ui,
        tl!("Save as Picture"),
        has_selection,
        Some(tl!("Select an object first")),
        |scale| save_scale = Some(scale),
    );
    if let Some(scale) = save_scale {
        save_objects_as_picture(editor, scale);
    }
    if is_single_shape {
        render_default_shape_menu_items(editor, ui);
    }
    if menu_button(
        ui,
        tl!("Size and Position…"),
        None,
        has_selection,
        Some(tl!("Select an object first")),
    )
    .clicked()
    {
        crate::panels::open_at(
            editor,
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectSize),
        );
        ui.close();
    }
    if menu_button(ui, tl!("Accessibility…"), None, true, None).clicked() {
        crate::panels::open_at(
            editor,
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectA11y),
        );
        ui.close();
    }

    ui.separator();
    let state_edit_locked = editor.is_editing_custom_state();
    ui.add_enabled_ui(!state_edit_locked, |ui| {
        render_group_ungroup_items(editor, ui, true);
        ui.separator();
        ui.menu_button(tl!("Order"), |ui| {
            render_reorder_menu_item(editor, ui);
        });
        ui.menu_button(tl!("Align"), |ui| {
            let mut action_to_run: Option<(&'static str, Json)> = None;
            render_align_actions(editor, ui, &mut action_to_run);
            ui.separator();
            ui.checkbox(&mut editor.ui.align_to_slide, tl!("Align to slide"));
            if let Some((cmd, params)) = action_to_run {
                editor.run(cmd, params);
            }
        });
        if crate::selection_group::applies(editor) {
            ui.menu_button(tl!("Selection group"), |ui| {
                crate::selection_group::menu(editor, ui);
            });
        }
    })
    .response
    .on_disabled_hover_text(tl!(crate::STATE_LOCK_TOOLTIP));
    ui.separator();

    if menu_button(
        ui,
        tl!("Select all"),
        Some(shortcut_for_action(ShortcutAction::SelectAll)),
        true,
        None,
    )
    .clicked()
    {
        editor.select_all_objects();
        ui.close();
    }
}

fn object_menu_selection_info(editor: &Editor) -> (bool, bool, Option<(String, bool)>, bool) {
    let selected_ids = editor.selection.ids();
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return (false, false, None, false);
    };
    let mut all_shapes = !selected_ids.is_empty();
    let mut any_locked = false;
    for id in &selected_ids {
        let Some((obj, _)) = slide.object(id) else {
            all_shapes = false;
            continue;
        };
        if obj.locked {
            any_locked = true;
        }
        if !matches!(obj.kind, coursecraft_course::ObjectKind::Shape { .. }) {
            all_shapes = false;
        }
    }
    let single_obj = (selected_ids.len() == 1)
        .then(|| slide.object(&selected_ids[0]).map(|(o, _)| o))
        .flatten();
    let edit_text_target = single_obj.and_then(|o| {
        let allows = match &o.kind {
            coursecraft_course::ObjectKind::Text { .. }
            | coursecraft_course::ObjectKind::Button { .. } => true,
            coursecraft_course::ObjectKind::Shape { shape, .. } => {
                coursecraft_course::shape_allows_text(*shape)
            }
            _ => false,
        };
        allows.then(|| (o.id.clone(), o.locked))
    });
    let is_single_shape =
        single_obj.is_some_and(|o| matches!(o.kind, coursecraft_course::ObjectKind::Shape { .. }));
    (all_shapes, any_locked, edit_text_target, is_single_shape)
}

fn render_shape_and_text_menu_items(
    editor: &mut Editor,
    ui: &mut Ui,
    all_shapes: bool,
    any_locked: bool,
    edit_text_target: Option<(String, bool)>,
) {
    if let Some((obj_id, obj_locked)) = edit_text_target
        && menu_button(
            ui,
            tl!("Edit Text"),
            None,
            !obj_locked,
            Some(tl!("Unlock the object first")),
        )
        .clicked()
    {
        crate::canvas::start_inline_edit(editor, &obj_id);
        ui.close();
    }

    if all_shapes {
        let change_enabled = !editor.is_editing_custom_state() && !any_locked;
        let change_reason = if editor.is_editing_custom_state() {
            crate::STATE_LOCK_TOOLTIP
        } else {
            tl!("Unlock the object first")
        };
        ui.add_enabled_ui(change_enabled, |ui| {
            ui.menu_button(tl!("Change Shape"), |ui| {
                crate::ribbon::contextual::change_shape_menu(editor, ui);
            });
        })
        .response
        .on_disabled_hover_text(change_reason);
    }
}

fn render_default_shape_menu_items(editor: &mut Editor, ui: &mut Ui) {
    let Some(obj_id) = editor.selection.object.clone() else {
        return;
    };
    let slide_id = editor.selection.slide.clone();
    ui.menu_button(tl!("Default shape"), |ui| {
        if menu_button(ui, tl!("Set as Default Shape"), None, true, None).clicked() {
            if editor
                .run(
                    "course.set_default_shape",
                    serde_json::json!({ "slide": slide_id, "object": obj_id }),
                )
                .is_some()
            {
                editor.set_status(tl!("Saved as the default shape for new shapes."));
            }
            ui.close();
        }
        if editor.session.course.editor.default_shape.is_some()
            && menu_button(ui, tl!("Reset Default Shape"), None, true, None).clicked()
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
    });
}

fn render_paste_special_menu_item(editor: &mut Editor, ui: &mut Ui) {
    let has_paste_format = crate::clipboard::paste_formats(editor)
        .iter()
        .any(|(_, available)| available.is_ok());
    let enabled = has_paste_format && !editor.ui.master_view;
    let reason = if editor.ui.master_view {
        tl!("Not available in slide masters")
    } else {
        tl!("Copy something first")
    };
    if menu_button(ui, tl!("Paste Special…"), None, enabled, Some(reason)).clicked() {
        editor.open_paste_special();
        ui.close();
    }
}

fn render_media_object_menu_items(editor: &mut Editor, ui: &mut Ui) {
    if editor.selection.is_multi() {
        let all_replaceable = editor
            .session
            .course
            .slide(&editor.selection.slide)
            .is_some_and(|slide| {
                let ids = editor.selection.ids();
                !ids.is_empty()
                    && ids.iter().all(|id| {
                        slide.object(id).is_some_and(|(obj, _)| {
                            matches!(
                                obj.kind,
                                coursecraft_course::ObjectKind::Shape { .. }
                                    | coursecraft_course::ObjectKind::Icon { .. }
                                    | coursecraft_course::ObjectKind::Text { .. }
                            )
                        })
                    })
            });
        if all_replaceable {
            let reason = if editor.ui.master_view {
                tl!("Not available in slide masters")
            } else if editor.is_editing_custom_state() {
                crate::STATE_LOCK_TOOLTIP
            } else {
                tl!("Select a single object")
            };
            menu_button(ui, tl!("Replace with Picture…"), None, false, Some(reason));
        }
        return;
    }
    let Some(obj_id) = editor.selection.object.clone() else {
        return;
    };
    let Some((kind, states_len, obj_locked)) = editor
        .session
        .course
        .slide(&editor.selection.slide)
        .and_then(|slide| slide.object(&obj_id))
        .map(|(obj, _)| (obj.kind.clone(), obj.states.len(), obj.locked))
    else {
        return;
    };

    if matches!(
        kind,
        coursecraft_course::ObjectKind::Shape { .. }
            | coursecraft_course::ObjectKind::Icon { .. }
            | coursecraft_course::ObjectKind::Text { .. }
    ) {
        let replace_enabled =
            !editor.ui.master_view && !editor.is_editing_custom_state() && !obj_locked;
        let replace_reason = if editor.ui.master_view {
            tl!("Not available in slide masters")
        } else if editor.is_editing_custom_state() {
            crate::STATE_LOCK_TOOLTIP
        } else {
            tl!("Unlock the object first")
        };
        if menu_button(
            ui,
            tl!("Replace with Picture…"),
            None,
            replace_enabled,
            Some(replace_reason),
        )
        .clicked()
        {
            editor.pending_image_pick =
                Some(crate::PendingImagePick::ReplaceWithPicture(obj_id.clone()));
            editor.request(EditorRequest::PickImage);
            ui.close();
        }
    }

    if let coursecraft_course::ObjectKind::Image { src, .. } = &kind {
        let replace_enabled = !editor.ui.master_view && !editor.is_editing_custom_state();
        let replace_reason = if editor.ui.master_view {
            tl!("Not available in slide masters")
        } else {
            crate::STATE_LOCK_TOOLTIP
        };
        if menu_button(
            ui,
            tl!("Replace Picture…"),
            None,
            replace_enabled,
            Some(replace_reason),
        )
        .clicked()
        {
            editor.pending_image_pick =
                Some(crate::PendingImagePick::ReplaceObject(obj_id.clone()));
            editor.request(EditorRequest::PickImage);
            ui.close();
        }
        let add_states_enabled = states_len < coursecraft_course::MAX_STATES_PER_OBJECT;
        let add_states_reason = craft_i18n::fmt(
            tl!("This object already has the maximum of {n} states."),
            &[("n", &coursecraft_course::MAX_STATES_PER_OBJECT.to_string())],
        );
        if menu_button(
            ui,
            tl!("Add states from pictures…"),
            None,
            add_states_enabled,
            Some(add_states_reason.as_str()),
        )
        .clicked()
        {
            editor.request(EditorRequest::PickStatePictures {
                slide: editor.selection.slide.clone(),
                object: obj_id,
            });
            ui.close();
        }

        let export_enabled = !src.is_empty() && editor.media.contains(src);
        if menu_button(
            ui,
            tl!("Export Picture…"),
            None,
            export_enabled,
            Some(tl!("Media file is missing from the project")),
        )
        .clicked()
        {
            editor.request(EditorRequest::ExportMedia { src: src.clone() });
            ui.close();
        }
    }

    let media_src = match &kind {
        coursecraft_course::ObjectKind::Image { src, .. }
        | coursecraft_course::ObjectKind::Video { src, .. }
        | coursecraft_course::ObjectKind::Audio { src, .. }
        | coursecraft_course::ObjectKind::Lottie { src, .. }
            if !src.is_empty() =>
        {
            Some(src.clone())
        }
        _ => None,
    };
    if let Some(src) = media_src {
        let reveal_enabled = editor.media.contains(&src);
        if menu_button(
            ui,
            tl!("Show in Media Library…"),
            None,
            reveal_enabled,
            Some(tl!("Media file is missing from the project")),
        )
        .clicked()
        {
            crate::media_library::reveal(editor, &src);
            ui.close();
        }
    }
}

pub(crate) fn selected_group_interactive_info(editor: &Editor) -> Option<(String, String, bool)> {
    if editor.ui.master_view || !editor.selection.is_one_group(&editor.session.course) {
        return None;
    }
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let primary = editor.selection.object.as_deref()?;
    let (obj, _) = slide.object(primary)?;
    let group_id = obj.group.clone()?;
    let is_interactive = slide.interactive_group(&group_id).is_some();
    Some((slide.id.clone(), group_id, is_interactive))
}

fn render_group_ungroup_items(editor: &mut Editor, ui: &mut Ui, shortcuts: bool) {
    let group_params = adapter(editor, "object.group");
    let group_sc = shortcuts
        .then(|| shortcut_for_command("object.group"))
        .flatten();
    if menu_button(
        ui,
        tl!("Group"),
        group_sc,
        group_params.is_some(),
        Some(tl!("Select at least two objects")),
    )
    .clicked()
    {
        if let Some(params) = group_params {
            editor.run("object.group", params);
        }
        ui.close();
    }

    let ungroup_params = adapter(editor, "object.ungroup");
    let ungroup_sc = shortcuts
        .then(|| shortcut_for_command("object.ungroup"))
        .flatten();
    if menu_button(
        ui,
        tl!("Ungroup"),
        ungroup_sc,
        ungroup_params.is_some(),
        Some(tl!("This object isn't in a group")),
    )
    .clicked()
    {
        if let Some(params) = ungroup_params {
            editor.run("object.ungroup", params);
        }
        ui.close();
    }

    let regroup_params = adapter(editor, "object.regroup");
    let regroup_sc = shortcuts
        .then(|| shortcut_for_command("object.regroup"))
        .flatten();
    if menu_button(
        ui,
        tl!("Regroup"),
        regroup_sc,
        regroup_params.is_some(),
        Some(tl!(adapter_reason(editor, "object.regroup"))),
    )
    .clicked()
    {
        if let Some(params) = regroup_params {
            editor.run("object.regroup", params);
        }
        ui.close();
    }

    if let Some((slide_id, group_id, is_interactive)) = selected_group_interactive_info(editor) {
        let label = if is_interactive {
            tl!("Remove button behaviour")
        } else {
            tl!("Make button from group")
        };
        if menu_button(ui, label, None, true, None).clicked() {
            editor.run(
                "group.set_interactive",
                serde_json::json!({
                    "slide": slide_id,
                    "group": group_id,
                    "interactive": !is_interactive,
                }),
            );
            ui.close();
        }
    }
}

/// Context menu for a selected `StateExtra` inside Canvas Edit-State Mode.
pub(crate) fn show_state_extra_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some(session) = editor.editing_custom_state().cloned() else {
        return;
    };
    let Some(extra_id) = session.selected_extra.clone() else {
        return;
    };
    let info = editor
        .session
        .course
        .slide(&session.slide_id)
        .and_then(|slide| slide.object(&session.object_id))
        .and_then(|(obj, _)| obj.states.iter().find(|st| st.name == session.state_name))
        .and_then(|st| {
            st.extras
                .iter()
                .position(|e| e.id == extra_id)
                .map(|idx| (st.extras[idx].clone(), idx, st.extras.len()))
        });
    let Some((extra, idx, count)) = info else {
        return;
    };

    if ui.button(tl!("Duplicate extra")).clicked() {
        let mut cloned = extra;
        cloned.id.clear();
        cloned.frame.x += 16.0;
        cloned.frame.y += 16.0;
        if let Some(res) = editor.run(
            "object.state_add_extra",
            serde_json::json!({
                "slide": session.slide_id,
                "object": session.object_id,
                "state": session.state_name,
                "extra": cloned,
            }),
        ) && let Some(new_id) = res.get("id").and_then(Json::as_str)
            && let Some(active) = editor.ui.editing_state.as_mut()
        {
            active.selected_extra = Some(new_id.to_owned());
        }
        ui.close();
    }

    let can_forward = idx + 1 < count;
    if ui
        .add_enabled(can_forward, Button::new(tl!("Bring forward")))
        .on_disabled_hover_text(tl!("Already in front"))
        .clicked()
    {
        editor.run(
            "object.state_reorder_extra",
            serde_json::json!({
                "slide": session.slide_id,
                "object": session.object_id,
                "state": session.state_name,
                "extra": extra_id,
                "index": idx + 1,
            }),
        );
        ui.close();
    }

    let can_backward = idx > 0;
    if ui
        .add_enabled(can_backward, Button::new(tl!("Send backward")))
        .on_disabled_hover_text(tl!("Already at back"))
        .clicked()
    {
        editor.run(
            "object.state_reorder_extra",
            serde_json::json!({
                "slide": session.slide_id,
                "object": session.object_id,
                "state": session.state_name,
                "extra": extra_id,
                "index": idx - 1,
            }),
        );
        ui.close();
    }

    ui.separator();
    if menu_button_danger(
        ui,
        crate::tl!("Delete extra"),
        shortcut_for_command("object.delete"),
    )
    .clicked()
    {
        editor.delete_selection();
        ui.close();
    }
}

/// The canvas context menu used while a placement tool, crop or inline text
/// editing owns the canvas. It keeps the menu that existed before the fuller
/// object menu: group/ungroup, then stacking and duplicate/delete when an object
/// is selected, with no selection change on right-click.
pub(crate) fn show_canvas_special_menu(editor: &mut Editor, ui: &mut Ui) {
    render_group_ungroup_items(editor, ui, false);
    if editor.selection.object.is_some() {
        ui.separator();
        render_reorder_menu_item(editor, ui);
        ui.separator();
        if ui.button(tl!("Duplicate")).clicked() {
            editor.duplicate_selection();
            ui.close();
        }
        if menu_button_danger(
            ui,
            crate::tl!("Delete"),
            shortcut_for_command("object.delete"),
        )
        .clicked()
        {
            editor.delete_selection();
            ui.close();
        }
    }
}

/// Whether a menu Paste item can run: the private clipboard holds a payload and
/// Master View is not active.
#[must_use]
pub(crate) fn paste_enabled(editor: &Editor) -> bool {
    editor.ui.clipboard.is_some() && !editor.ui.master_view
}

pub(crate) fn show_placeholder_menu(editor: &mut Editor, ui: &mut Ui) {
    if menu_button(ui, tl!("Delete"), Some("Del"), true, None)
        .on_hover_text(tl!(
            "Unfilled placeholders are never shown to learners, so removing them is optional."
        ))
        .clicked()
    {
        editor.delete_selection();
        ui.close();
    }
}

/// Items for the canvas background context menu: paste, insert picture, save slide as picture, and select all.
pub(crate) fn show_canvas_background_menu(editor: &mut Editor, ui: &mut Ui) {
    let can_paste = paste_enabled(editor);
    let paste_reason = if editor.ui.master_view {
        tl!("Not available in slide masters")
    } else {
        tl!("Nothing copied yet")
    };
    if menu_button(
        ui,
        tl!("Paste"),
        Some(shortcut_for_action(ShortcutAction::Paste)),
        can_paste,
        Some(paste_reason),
    )
    .clicked()
    {
        let point = editor.ui.canvas_context_pos;
        crate::clipboard::paste_private_at(editor, point);
        ui.close();
    }
    render_paste_special_menu_item(editor, ui);
    if !editor.ui.master_view
        && editor.selection.layer.is_none()
        && editor
            .session
            .course
            .play_slide(&editor.selection.slide)
            .is_some_and(|slide| !slide.hidden_placeholders.is_empty())
        && ui.button(tl!("Restore placeholders")).clicked()
    {
        editor.run(
            "slide.restore_placeholders",
            serde_json::json!({"slide":editor.selection.slide}),
        );
        ui.close();
    }

    let insert_enabled = !editor.is_editing_custom_state();
    if menu_button(
        ui,
        tl!("Insert Picture…"),
        None,
        insert_enabled,
        Some(crate::STATE_LOCK_TOOLTIP),
    )
    .clicked()
    {
        let size = editor.session.course.slide_size;
        let fallback = egui::pos2(size.w.max(1) as f32 * 0.5, size.h.max(1) as f32 * 0.5);
        let pos = editor.ui.canvas_context_pos.unwrap_or(fallback);
        editor.pending_image_pick = Some(crate::PendingImagePick::InsertAt(pos));
        editor.request(EditorRequest::PickImage);
        ui.close();
    }

    let slide_id = editor.selection.slide.clone();
    let has_slide = editor.session.course.slide(&slide_id).is_some();
    let mut save_scale: Option<f32> = None;
    render_save_picture_submenu(
        ui,
        tl!("Save Slide as Picture"),
        has_slide,
        Some(tl!("Select a slide first")),
        |scale| save_scale = Some(scale),
    );
    if let Some(scale) = save_scale {
        save_slide_as_picture(editor, &slide_id, scale);
    }

    if menu_button(
        ui,
        tl!("Select all"),
        Some(shortcut_for_action(ShortcutAction::SelectAll)),
        true,
        None,
    )
    .clicked()
    {
        editor.select_all_objects();
        ui.close();
    }
}

/// Compact `1× / 2× (default) / 4×` submenu for Save as Picture.
pub(crate) fn render_save_picture_submenu(
    ui: &mut Ui,
    label: &str,
    enabled: bool,
    disabled_reason: Option<&str>,
    mut on_pick: impl FnMut(f32),
) {
    let resp = ui
        .add_enabled_ui(enabled, |ui| {
            ui.menu_button(label, |ui| {
                if ui.button(tl!("1× (Standard)")).clicked() {
                    on_pick(1.0);
                    ui.close();
                }
                if ui.button(tl!("2× (High — default)")).clicked() {
                    on_pick(2.0);
                    ui.close();
                }
                if ui.button(tl!("4× (Ultra)")).clicked() {
                    on_pick(4.0);
                    ui.close();
                }
            });
        })
        .response;
    if !enabled && let Some(reason) = disabled_reason {
        resp.on_disabled_hover_text(reason);
    }
}

fn sanitize_picture_filename(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let stem = if trimmed.is_empty() {
        fallback
    } else {
        trimmed
    };
    format!("{stem}.png")
}

/// Render the currently selected objects (or group) to PNG and queue `EditorRequest::SaveImage`.
pub(crate) fn save_objects_as_picture(editor: &mut Editor, scale: f32) {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return;
    };
    let object_ids = editor.selection.ids();
    if object_ids.is_empty() {
        return;
    }
    let layer_id = editor.selection.layer.as_deref();
    let active_state: Option<(&str, &str)> = editor
        .editing_custom_state()
        .filter(|s| s.slide_id == slide.id)
        .map(|s| (s.object_id.as_str(), s.state_name.as_str()))
        .or_else(|| {
            if object_ids.len() == 1 {
                editor
                    .ui
                    .preview_state
                    .as_deref()
                    .filter(|st| *st != "normal")
                    .map(|st| (object_ids[0].as_str(), st))
            } else {
                None
            }
        });
    let suggested_name = if object_ids.len() == 1 {
        let raw = slide
            .object(&object_ids[0])
            .map(|(obj, _)| {
                if obj.name.trim().is_empty() {
                    obj.id.as_str()
                } else {
                    obj.name.as_str()
                }
            })
            .unwrap_or("object");
        sanitize_picture_filename(raw, "object")
    } else {
        let raw = if slide.title.trim().is_empty() {
            slide.id.as_str()
        } else {
            slide.title.as_str()
        };
        sanitize_picture_filename(raw, "selection")
    };
    let media = crate::MemoryMediaSource::from_store(&editor.media);
    match coursecraft_render::render_objects_picture_png_with_provider(
        &editor.session.course,
        slide,
        layer_id,
        &object_ids,
        active_state,
        &media,
        scale,
        editor.system_font_provider.clone(),
    ) {
        Ok(png) => editor.request(EditorRequest::SaveImage {
            png,
            suggested_name,
        }),
        Err(err) => editor.set_status(err.to_string()),
    }
}

/// Render a whole slide (with its background, clipped to the slide) to PNG and queue `EditorRequest::SaveImage`.
pub(crate) fn save_slide_as_picture(editor: &mut Editor, slide_id: &str, scale: f32) {
    let Some(slide) = editor.session.course.slide(slide_id) else {
        return;
    };
    let suggested_name = sanitize_picture_filename(&slide.title, &slide.id);
    let media = crate::MemoryMediaSource::from_store(&editor.media);
    match coursecraft_render::render_slide_picture_png_with_provider(
        &editor.session.course,
        slide,
        &media,
        scale,
        editor.system_font_provider.clone(),
    ) {
        Ok(png) => editor.request(EditorRequest::SaveImage {
            png,
            suggested_name,
        }),
        Err(err) => editor.set_status(err.to_string()),
    }
}

/// Commands that only open an editor window, so they dispatch no params.
fn render_open_window_menu_item(
    editor: &mut Editor,
    ui: &mut Ui,
    cmd: &'static coursecraft_engine::Command,
    label: &str,
) {
    if menu_button(ui, label, cmd.shortcut, true, None).clicked() {
        match cmd.id {
            "course.find" => crate::find::open(editor),
            "course.import_outline" => editor.open_outline_dialog(),
            "edit.history" => editor.ui.show_history = true,
            _ => crate::panels::open_at(
                editor,
                crate::dock::Panel::Properties,
                Some(crate::panels::Section::CourseTheme),
            ),
        }
        ui.close();
    }
}

fn render_delete_slide_menu_item(
    editor: &mut Editor,
    ui: &mut Ui,
    cmd: &'static coursecraft_engine::Command,
    label: &str,
) {
    let total = editor.session.course.slides().count();
    let multi = !editor.selection.also_slides.is_empty() && editor.selection.slide_ids().len() > 1;
    let selected_count = if multi {
        editor.selection.slide_ids().len()
    } else {
        1
    };
    let enabled = adapter(editor, cmd.id).is_some() && total > selected_count;
    let reason = if total <= selected_count {
        "A course needs at least one slide"
    } else {
        adapter_reason(editor, cmd.id)
    };
    if menu_button(ui, label, cmd.shortcut, enabled, Some(reason)).clicked() {
        editor.delete_selected_slides();
        ui.close();
    }
}

fn render_registry_menu_item(
    editor: &mut Editor,
    ui: &mut Ui,
    cmd: &'static coursecraft_engine::Command,
    label: &str,
    action_to_run: &mut Option<(&'static str, serde_json::Value)>,
) {
    if cmd.id == "object.reorder" {
        render_reorder_menu_item(editor, ui);
        return;
    }

    if matches!(
        cmd.id,
        "course.find" | "course.import_outline" | "course.set_theme" | "edit.history"
    ) {
        render_open_window_menu_item(editor, ui, cmd, label);
        return;
    }

    if cmd.id == "slide.delete" {
        render_delete_slide_menu_item(editor, ui, cmd, label);
        return;
    }

    if cmd.id == "object.duplicate" || cmd.id == "object.delete" {
        let enabled = editor.selection.object.is_some();
        if menu_button(
            ui,
            label,
            cmd.shortcut,
            enabled,
            Some(tl!("Select an object first")),
        )
        .clicked()
        {
            if cmd.id == "object.duplicate" {
                editor.duplicate_selection();
            } else {
                editor.delete_selection();
            }
            ui.close();
        }
        return;
    }

    if cmd.id == "course.update" || cmd.id == "course.set_player" || cmd.id == "course.set_quiz" {
        if menu_button(ui, label, cmd.shortcut, true, None).clicked() {
            editor.ui.course_settings.open_resources = false;
            editor.ui.course_settings.tab = match cmd.id {
                "course.set_player" => crate::course_settings::CourseSettingsTab::Player,
                "course.set_quiz" => crate::course_settings::CourseSettingsTab::Quiz,
                _ => crate::course_settings::CourseSettingsTab::General,
            };
            editor.ui.show_course_settings_window = true;
            ui.close();
        }
        return;
    }

    if cmd.id == "variable.add" {
        if menu_button(ui, label, cmd.shortcut, true, None).clicked() {
            crate::dock::request_bottom_tab(editor, crate::BottomTab::Variables);
            ui.close();
        }
        return;
    }

    if cmd.id == "trigger.add" {
        let master = editor.ui.master_view;
        let reason = master.then_some("Not available in Master View");
        if menu_button(ui, label, cmd.shortcut, !master, reason).clicked() {
            crate::toolbar::insert_trigger(editor);
            ui.close();
        }
        return;
    }

    if cmd.id == "results.insert" || cmd.id == "certificate.insert" {
        let master = editor.ui.master_view;
        let reason = master.then_some("Not available in Master View");
        if menu_button(ui, label, cmd.shortcut, !master, reason).clicked() {
            if cmd.id == "results.insert" {
                crate::toolbar::insert_results_slide(editor);
            } else {
                crate::toolbar::insert_certificate_slide(editor);
            }
            ui.close();
        }
        return;
    }

    if cmd.id == "scene.delete" {
        let scene_id = editor.session.course.scenes.iter().find_map(|scene| {
            if scene
                .slides
                .iter()
                .any(|slide| slide.id == editor.selection.slide)
            {
                Some(scene.id.clone())
            } else {
                None
            }
        });
        let enabled = scene_id.is_some() && editor.session.course.scenes.len() > 1;
        if menu_button(
            ui,
            label,
            cmd.shortcut,
            enabled,
            Some(adapter_reason(editor, cmd.id)),
        )
        .clicked()
            && let Some(id) = scene_id
        {
            editor.ui.pending_delete_scene = Some(id);
            ui.close();
        }
        return;
    }

    let params = adapter(editor, cmd.id);
    let enabled = params.is_some();
    let reason = adapter_reason(editor, cmd.id);
    if menu_button(ui, label, cmd.shortcut, enabled, Some(reason)).clicked()
        && let Some(params) = params
    {
        *action_to_run = Some((cmd.id, params));
        ui.close();
    }
}

/// Parameters for one align action, or `None` when nothing is selected.
#[must_use]
pub fn align_params(editor: &Editor, edge: &str) -> Option<Json> {
    let slide = &editor.selection.slide;
    let ids = editor.selection.ids();
    if slide.is_empty() || ids.is_empty() {
        return None;
    }
    editor.session.course.slide(slide)?;
    Some(serde_json::json!({
        "slide": slide,
        "objects": ids,
        "edge": edge,
        "to": if editor.ui.align_to_slide { "slide" } else { "selection" },
    }))
}

/// Parameters for distribute, or `None` when fewer than three units are selected.
/// A group counts as one unit.
#[must_use]
pub fn distribute_params(editor: &Editor, axis: &str) -> Option<Json> {
    let slide = &editor.selection.slide;
    let ids = editor.selection.ids();
    if slide.is_empty() || selection_unit_count(editor) < 3 {
        return None;
    }
    editor.session.course.slide(slide)?;
    Some(serde_json::json!({
        "slide": slide,
        "objects": ids,
        "axis": axis,
    }))
}

/// How many rigid units the object selection forms: each ungrouped object and
/// each distinct group counts once.
#[must_use]
pub fn selection_unit_count(editor: &Editor) -> usize {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return 0;
    };
    let mut groups: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut units = 0usize;
    for id in editor.selection.ids() {
        let Some((object, _)) = slide.object(&id) else {
            continue;
        };
        match &object.group {
            Some(group) => {
                if groups.insert(group.clone()) {
                    units = units.saturating_add(1);
                }
            }
            None => units = units.saturating_add(1),
        }
    }
    units
}

/// Parameters for match size, or `None` when fewer than two objects are selected.
#[must_use]
pub fn match_size_params(editor: &Editor, dimension: &str) -> Option<Json> {
    let slide = &editor.selection.slide;
    let ids = editor.selection.ids();
    if slide.is_empty() || ids.len() < 2 {
        return None;
    }
    editor.session.course.slide(slide)?;
    Some(serde_json::json!({
        "slide": slide,
        "objects": ids,
        "dimension": dimension,
    }))
}

fn arrange_menu_item(
    ui: &mut Ui,
    label: &str,
    command: &'static str,
    params: Option<Json>,
    reason: &'static str,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    if let Some(params) = params {
        if ui.button(tl!(label)).clicked() {
            *action_to_run = Some((command, params));
            ui.close();
        }
    } else {
        ui.add_enabled(false, Button::new(tl!(label)))
            .on_disabled_hover_text(tl!(reason));
    }
}

fn render_align_actions(
    editor: &mut Editor,
    ui: &mut Ui,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    for (label, edge) in [
        ("Align left", "left"),
        ("Align center", "center"),
        ("Align right", "right"),
        ("Align top", "top"),
        ("Align middle", "middle"),
        ("Align bottom", "bottom"),
    ] {
        arrange_menu_item(
            ui,
            label,
            "object.align",
            align_params(editor, edge),
            "Select an object first",
            action_to_run,
        );
    }
    ui.separator();
    for (label, axis) in [
        ("Distribute horizontally", "horizontal"),
        ("Distribute vertically", "vertical"),
    ] {
        arrange_menu_item(
            ui,
            label,
            "object.distribute",
            distribute_params(editor, axis),
            "Select at least three objects",
            action_to_run,
        );
    }
    ui.separator();
    for (label, dimension) in [("Match width", "width"), ("Match height", "height")] {
        arrange_menu_item(
            ui,
            label,
            "object.match_size",
            match_size_params(editor, dimension),
            "Select at least two objects",
            action_to_run,
        );
    }
}

fn render_arrange_extras(
    editor: &mut Editor,
    ui: &mut Ui,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    if let Some((slide_id, group_id, is_interactive)) = selected_group_interactive_info(editor) {
        let label = if is_interactive {
            tl!("Remove button behaviour")
        } else {
            tl!("Make button from group")
        };
        if menu_button(ui, label, None, true, None).clicked() {
            *action_to_run = Some((
                "group.set_interactive",
                serde_json::json!({
                    "slide": slide_id,
                    "group": group_id,
                    "interactive": !is_interactive,
                }),
            ));
            ui.close();
        }
    }
    ui.separator();
    render_align_actions(editor, ui, action_to_run);
    ui.separator();
    ui.checkbox(&mut editor.ui.align_to_slide, tl!("Align to slide"));
}

fn render_extra_category_items(
    editor: &mut Editor,
    ui: &mut Ui,
    category: &str,
    requests: &mut Vec<EditorRequest>,
    action_to_run: &mut Option<(&'static str, Json)>,
) {
    if category == "Arrange" {
        render_arrange_extras(editor, ui, action_to_run);
    }

    if category == "Project" {
        ui.separator();
        if ui.button(tl!("Theme…")).clicked() {
            crate::panels::open_at(
                editor,
                crate::dock::Panel::Properties,
                Some(crate::panels::Section::CourseTheme),
            );
            ui.close();
        }
        if ui.button(tl!("AI settings…")).clicked() {
            editor.open_ai_settings();
            ui.close();
        }
        if ui.button(tl!("Suggest alt text…")).clicked() {
            editor.open_alt_text_dialog();
            ui.close();
        }
        if ui.button(tl!("Translate with AI…")).clicked() {
            editor.open_translate_dialog();
            ui.close();
        }
        let template_slide = editor.selection.slide.clone();
        let can_template = editor.session.course.play_slide(&template_slide).is_some();
        if ui
            .add_enabled(can_template, Button::new(tl!("Save as template")))
            .on_disabled_hover_text(tl!("Select a slide first"))
            .clicked()
        {
            *action_to_run = Some((
                "template.save",
                serde_json::json!({ "slide": template_slide }),
            ));
            ui.close();
        }
    }

    if category == "Insert" {
        let state_locked = editor.is_editing_custom_state();
        let state_tip = tl!("Not available inside a state");
        ui.separator();
        if menu_button(
            ui,
            tl!("Text box"),
            Some(shortcut_for_action(ShortcutAction::InsertTextBox)),
            true,
            None,
        )
        .clicked()
        {
            crate::toolbar::insert_text_box(editor);
            ui.close();
        }
        let master = editor.ui.master_view;
        if ui
            .add_enabled(!state_locked && !master, egui::Button::new(tl!("Table")))
            .on_disabled_hover_text(if master {
                tl!("Not available in Master View")
            } else {
                state_tip
            })
            .clicked()
        {
            crate::toolbar::insert_table(editor);
            ui.close();
        }
        if ui
            .add_enabled(!state_locked, egui::Button::new(tl!("Button")))
            .on_disabled_hover_text(state_tip)
            .clicked()
        {
            crate::toolbar::insert_button(editor);
            ui.close();
        }
        if ui.button(tl!("Shape")).clicked() {
            editor.ui.shape_gallery_category = None;
            editor.ui.shape_gallery_spotlight = false;
            editor.ui.show_shape_gallery_window = true;
            ui.close();
        }
        if menu_button(
            ui,
            tl!("Image"),
            Some(shortcut_for_action(ShortcutAction::InsertPicture)),
            true,
            None,
        )
        .clicked()
        {
            crate::toolbar::insert_image(editor, requests);
            ui.close();
        }
        if ui
            .add_enabled(!state_locked, egui::Button::new(tl!("Audio")))
            .on_disabled_hover_text(state_tip)
            .clicked()
        {
            crate::toolbar::insert_audio(editor, requests);
            ui.close();
        }
        if ui
            .add_enabled(!state_locked, egui::Button::new(tl!("Video")))
            .on_disabled_hover_text(state_tip)
            .clicked()
        {
            crate::toolbar::insert_video(editor, requests);
            ui.close();
        }
        if ui
            .add_enabled(!state_locked, egui::Button::new(tl!("Lottie…")))
            .on_disabled_hover_text(state_tip)
            .clicked()
        {
            crate::toolbar::insert_lottie(editor, requests);
            ui.close();
        }
        ui.add_enabled_ui(!state_locked, |ui| {
            ui.menu_button(tl!("Input"), |ui| {
                if ui.button(tl!("Text entry")).clicked() {
                    crate::input_insert::insert_text_entry(editor);
                    ui.close();
                }
                if ui.button(tl!("Slider")).clicked() {
                    crate::input_insert::insert_slider(editor);
                    ui.close();
                }
                if ui.button(tl!("Dial")).clicked() {
                    crate::input_insert::insert_dial(editor);
                    ui.close();
                }
                if ui.button(tl!("Checkbox")).clicked() {
                    crate::input_insert::insert_checkbox(editor);
                    ui.close();
                }
                if ui.button(tl!("Radio buttons")).clicked() {
                    crate::input_insert::insert_radio_group(editor);
                    ui.close();
                }
            })
            .response
            .on_disabled_hover_text(state_tip);
        });
        if ui
            .add_enabled(!state_locked, egui::Button::new(tl!("Interaction…")))
            .on_disabled_hover_text(state_tip)
            .clicked()
        {
            editor.ui.show_interaction_gallery = true;
            ui.close();
        }
        if ui
            .add_enabled(!state_locked, egui::Button::new(tl!("Web object…")))
            .on_disabled_hover_text(state_tip)
            .clicked()
        {
            editor.ui.web_error = None;
            editor.ui.web_pending_folder = None;
            editor.ui.show_web_window = true;
            ui.close();
        }
        ui.separator();
        let audio_off = state_locked || master;
        let audio_tip = if master {
            tl!("Not available in Master View")
        } else {
            state_tip
        };
        if ui
            .add_enabled(!audio_off, egui::Button::new(tl!("Record narration…")))
            .on_disabled_hover_text(audio_tip)
            .clicked()
        {
            editor.open_record_narration();
            ui.close();
        }
        if ui
            .add_enabled(!audio_off, egui::Button::new(tl!("Narration from text…")))
            .on_disabled_hover_text(audio_tip)
            .clicked()
        {
            editor.open_speech_dialog();
            ui.close();
        }
    }
}

/// A File menu item that needs the desktop's file access: enabled with a hover
/// hint when available, disabled with the shared explanation when not.
fn file_op_item(
    ui: &mut egui::Ui,
    available: bool,
    label: &str,
    hint: &str,
    request: EditorRequest,
    requests: &mut Vec<EditorRequest>,
) {
    if !available {
        ui.add_enabled(false, Button::new(tl!(label)))
            .on_disabled_hover_text(tl!(
                "Opening and saving files is desktop-only in this version"
            ));
    } else if ui.button(tl!(label)).on_hover_text(tl!(hint)).clicked() {
        requests.push(request);
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_shortcuts_correctly() {
        let sc_z = parse_shortcut("Ctrl+Z").expect("parse Ctrl+Z");
        assert_eq!(sc_z.modifiers, Modifiers::COMMAND);
        assert_eq!(sc_z.logical_key, Key::Z);

        let sc_y = parse_shortcut("Ctrl+Y").expect("parse Ctrl+Y");
        assert_eq!(sc_y.modifiers, Modifiers::COMMAND);
        assert_eq!(sc_y.logical_key, Key::Y);

        let sc_m = parse_shortcut("Ctrl+M").expect("parse Ctrl+M");
        assert_eq!(sc_m.modifiers, Modifiers::COMMAND);
        assert_eq!(sc_m.logical_key, Key::M);

        let sc_del = parse_shortcut("Delete").expect("parse Delete");
        assert_eq!(sc_del.modifiers, Modifiers::NONE);
        assert_eq!(sc_del.logical_key, Key::Delete);
    }
}
