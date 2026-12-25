//! Button Tools › Format › Button Border ▾ (docs/ui/contextual-tabs.md): colour, weight, dashes
//! and No Border for the selected buttons.
//!
//! Each pick is one undo step: `button.set_outline` on the buttons, or, while a state of the one
//! selected button is being edited (the States tab's Edit-State Mode), `object.patch_state` on
//! that state, so a hover or selected look can carry its own border like its own fill.

use coursecraft_course::{ObjectKind, Outline};
use egui::Ui;
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::ribbon::style_menus;

/// What the menu acts on.
struct Targets {
    slide: String,
    /// The selected buttons.
    ids: Vec<String>,
    /// The state being edited, when the one selected button has one open.
    state: Option<String>,
    /// The border the first button shows now (the state's, while one is edited).
    outline: Option<Outline>,
    /// Whether the base button has a border (decides how a state clears it).
    base_has_outline: bool,
}

fn targets(editor: &Editor) -> Option<Targets> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let mut ids = Vec::new();
    let mut first: Option<&Outline> = None;
    let mut first_seen = false;
    let mut base_has_outline = false;
    let mut state_def = None;
    let editing = editor
        .editing_custom_state()
        .filter(|s| s.slide_id == slide.id);
    for id in editor.selection.ids() {
        let Some((object, _)) = slide.object(&id) else {
            continue;
        };
        let ObjectKind::Button { outline, .. } = &object.kind else {
            continue;
        };
        if !first_seen {
            first_seen = true;
            first = outline.as_ref();
            base_has_outline = outline.is_some();
            state_def = editing
                .filter(|s| s.object_id == object.id)
                .and_then(|s| object.states.iter().find(|st| st.name == s.state_name));
        }
        ids.push(id);
    }
    if ids.is_empty() {
        return None;
    }
    // A state is only edited for a single selected button.
    let state = state_def.filter(|_| ids.len() == 1);
    let outline = match state {
        Some(s) if s.clear_outline => None,
        Some(s) if s.outline.is_some() => s.outline.clone(),
        _ => first.cloned(),
    };
    Some(Targets {
        slide: slide.id.clone(),
        ids,
        state: state.map(|s| s.name.clone()),
        outline,
        base_has_outline,
    })
}

/// The border as JSON, from the current one or a plain 2 px line in the course accent.
fn base(t: &Targets, accent: &str) -> Json {
    match &t.outline {
        Some(outline) => serde_json::to_value(outline).unwrap_or(Json::Null),
        None => json!({ "color": accent, "width": 2.0 }),
    }
}

/// Run the pick: `outline` is the new border, or `null` for none.
fn apply(editor: &mut Editor, t: &Targets, outline: Json) {
    match (&t.state, t.ids.first()) {
        (Some(state), Some(id)) => {
            let patch = if outline.is_null() {
                // A state hides an inherited border with `clear_outline`.
                json!({ "outline": null, "clear_outline": t.base_has_outline })
            } else {
                json!({ "outline": outline, "clear_outline": false })
            };
            editor.run(
                "object.patch_state",
                json!({ "slide": t.slide, "object": id, "name": state, "patch": patch }),
            );
        }
        _ => {
            editor.run(
                "button.set_outline",
                json!({ "slide": t.slide, "objects": t.ids, "outline": outline }),
            );
        }
    }
}

/// Button Border ▾: No Border, the colour palette, weight, dashes and More options….
pub(crate) fn border_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some(t) = targets(editor) else {
        ui.add_enabled(false, egui::Label::new(tl!("Select a button")))
            .on_disabled_hover_text(tl!("Select a button to give it a border"));
        return;
    };
    let accent = editor.session.course.theme.accent.0.clone();
    if ui
        .add_enabled(t.outline.is_some(), egui::Button::new(tl!("No Border")))
        .on_disabled_hover_text(tl!("The button has no border"))
        .clicked()
    {
        apply(editor, &t, Json::Null);
        ui.close();
    }
    let current = t
        .outline
        .as_ref()
        .map(|o| o.color.0.clone())
        .unwrap_or_default();
    if let Some(hex) = style_menus::palette(ui, "button_border", &current) {
        set_color(editor, &hex);
    }
    ui.separator();
    if let Some(pick) = style_menus::line_menus(ui, t.outline.as_ref()) {
        let mut outline = base(&t, &accent);
        pick.write(&mut outline);
        apply(editor, &t, outline);
    }
    style_menus::more_options(editor, ui, crate::panels::Section::ObjectStyle);
}

/// Whether a button is selected.
pub(crate) fn has_target(editor: &Editor) -> bool {
    targets(editor).is_some()
}

/// Give the selected buttons a border of this colour, keeping its weight and dashes.
pub(crate) fn set_color(editor: &mut Editor, hex: &str) {
    let Some(t) = targets(editor) else {
        return;
    };
    let mut outline = base(&t, hex);
    outline["color"] = json!(hex);
    if outline["width"].as_f64().is_none_or(|w| w <= 0.0) {
        outline["width"] = json!(2.0);
    }
    apply(editor, &t, outline);
}
