//! Selection Group ▸ (docs/ui/shell-panels-dialogs.md, Button Tools › Format): the authoring
//! front end for button sets (`docs/spec/triggers.md`, Button sets).
//!
//! A selection group is a button set: clicking one member makes it `selected` and sends the
//! others back to `normal`. The menu has Create new (asks for a name and puts the selected
//! objects in it), Add to (the sets that already exist on the selection's layer) and Remove from
//! set. Each pick is one `object.set_button_set` command, so one undo step. Sets are scoped to
//! one slide layer, so the menu is disabled while the selection spans layers.
//!
//! Joining a named set via `object.set_button_set` automatically adds a theme-derived `selected`
//! state to any member that lacks one, while leaving a set preserves any existing `selected` state.

use coursecraft_course::{Object, ObjectKind, Slide};
use egui::Ui;
use serde_json::json;

use crate::Editor;

/// Longest set name the model accepts, in bytes.
const MAX_NAME: usize = coursecraft_course::BUTTON_SET_MAX_NAME;

/// What the menu acts on.
struct Targets {
    slide: String,
    /// The selected buttons and objects with a `selected` state.
    ids: Vec<String>,
    /// The set names already in use on the selection's layer, in authored order.
    sets: Vec<String>,
    /// The set names the selection is in now.
    current: Vec<String>,
}

/// Whether the object can take part in a set: a button, or anything with a `selected` state.
fn takes_part(object: &Object) -> bool {
    matches!(object.kind, ObjectKind::Button { .. })
        || object.states.iter().any(|s| s.name == "selected")
}

/// Why the menu cannot act, or what it acts on.
fn targets(editor: &Editor) -> Result<Targets, &'static str> {
    if editor.ui.master_view {
        return Err("Not available in slide masters");
    }
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return Err("Select a button first");
    };
    let mut ids = Vec::new();
    let mut owner: Option<Option<String>> = None;
    for id in editor.selection.ids() {
        let Some((object, layer)) = slide.object(&id) else {
            continue;
        };
        if !takes_part(object) {
            continue;
        }
        let layer = layer.map(str::to_owned);
        match &owner {
            None => owner = Some(layer),
            Some(first) if *first != layer => {
                return Err("The selected objects are on different layers");
            }
            Some(_) => {}
        }
        ids.push(id);
    }
    let Some(owner) = owner else {
        return Err("Select a button or an object with a Selected state");
    };
    Ok(Targets {
        slide: slide.id.clone(),
        sets: sets_on_layer(slide, owner.as_deref()),
        current: ids
            .iter()
            .filter_map(|id| slide.object(id))
            .filter_map(|(o, _)| o.button_set.clone())
            .fold(Vec::new(), |mut names, name| {
                if !names.contains(&name) {
                    names.push(name);
                }
                names
            }),
        ids,
    })
}

/// The set names in use on one layer (`None` = base), each once, in authored order.
fn sets_on_layer(slide: &Slide, owner: Option<&str>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (_, name, layer) in slide.button_set_units() {
        if layer.as_deref() == owner && !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// Why the menu cannot act on the selection, if it cannot.
#[cfg(test)]
pub(crate) fn blocked(editor: &Editor) -> Option<&'static str> {
    targets(editor).err()
}

/// Whether the selection holds anything that can join a group (the context menu shows the
/// entry only then, so a plain shape's menu stays short).
pub(crate) fn applies(editor: &Editor) -> bool {
    if editor.ui.master_view {
        return false;
    }
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return false;
    };
    editor
        .selection
        .ids()
        .iter()
        .filter_map(|id| slide.object(id))
        .any(|(object, _)| takes_part(object))
}

/// `name` cut to at most [`MAX_NAME`] UTF-8 bytes on a character boundary: the text field
/// limits characters, but `object.set_button_set` limits bytes, so a long multi-byte name
/// would pass the field and then be refused.
fn clamp_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if out.len().saturating_add(c.len_utf8()) > MAX_NAME {
            break;
        }
        out.push(c);
    }
    out
}

fn run(editor: &mut Editor, t: &Targets, name: Option<&str>) {
    editor.run(
        "object.set_button_set",
        json!({ "slide": t.slide, "objects": t.ids, "button_set": name }),
    );
}

/// The Selection Group ▸ items: Create new, Add to ▸ and Remove from set.
pub(crate) fn menu(editor: &mut Editor, ui: &mut Ui) {
    let t = match targets(editor) {
        Ok(t) => t,
        Err(reason) => {
            ui.add_enabled(false, egui::Label::new(tl!("Selection group")))
                .on_disabled_hover_text(tl!(reason));
            return;
        }
    };
    ui.label(egui::RichText::new(tl!("Create new")).weak().small());
    let buffer_id = ui.make_persistent_id("selection_group_new_name");
    let mut name: String = ui.data_mut(|d| d.get_temp(buffer_id).unwrap_or_default());
    let edit = crate::widgets::text_field(
        ui,
        egui::TextEdit::singleline(&mut name)
            .align(egui::Align2::LEFT_CENTER)
            .hint_text(tl!("Group name"))
            .char_limit(MAX_NAME)
            .desired_width(160.0),
    );
    name = clamp_name(&name);
    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let clean = name.trim().to_owned();
    let create = ui
        .add_enabled(!clean.is_empty(), egui::Button::new(tl!("Create")))
        .on_disabled_hover_text(tl!("Type a name for the group"))
        .clicked()
        || (enter && !clean.is_empty());
    if create {
        run(editor, &t, Some(&clean));
        name.clear();
        ui.data_mut(|d| d.remove::<String>(buffer_id));
        ui.close();
    } else {
        ui.data_mut(|d| d.insert_temp(buffer_id, name));
    }
    ui.separator();
    ui.add_enabled_ui(!t.sets.is_empty(), |ui| {
        ui.menu_button(tl!("Add to"), |ui| {
            for set in &t.sets {
                let on = t.current.len() == 1 && t.current.first() == Some(set);
                if crate::widgets::radio(ui, on, set.as_str()).clicked() {
                    run(editor, &t, Some(set));
                    ui.close();
                }
            }
        })
        .response
        .on_disabled_hover_text(tl!("No selection groups on this layer yet"));
    })
    .response
    .on_disabled_hover_text(tl!("No selection groups on this layer yet"));
    if ui
        .add_enabled(
            !t.current.is_empty(),
            egui::Button::new(tl!("Remove from group")),
        )
        .on_disabled_hover_text(tl!("The selection is not in a group"))
        .clicked()
    {
        run(editor, &t, None);
        ui.close();
    }
}

#[cfg(test)]
mod fixa_tests {
    use super::*;

    #[test]
    fn clamp_name_keeps_multi_byte_names_within_the_byte_limit() {
        // 30 two-byte characters are 60 bytes: fine. 40 of them are 80 bytes: cut at 64.
        let short = "é".repeat(30);
        assert_eq!(clamp_name(&short), short);
        let long = "é".repeat(40);
        let cut = clamp_name(&long);
        assert!(cut.len() <= MAX_NAME);
        assert_eq!(cut.chars().count(), MAX_NAME / 2);
        // A three-byte character that would straddle the limit is dropped whole.
        let wide = format!("{}{}", "a".repeat(MAX_NAME - 1), "€");
        assert_eq!(clamp_name(&wide), "a".repeat(MAX_NAME - 1));
    }
}
