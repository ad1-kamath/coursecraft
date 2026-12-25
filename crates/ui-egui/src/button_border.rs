//! Button Tools › Format › Button Border ▾ (docs/ui/contextual-tabs.md): colour, weight, dashes
//! and No Border for the selected buttons.
//!
//! Each pick is one undo step: `button.set_outline` on the buttons, or, while a state of the one
//! selected button is being edited (the States tab's Edit-State Mode), `object.patch_state` on
//! that state, so a hover or selected look can carry its own border like its own fill.

use coursecraft_course::{DashStyle, ObjectKind, Outline};
use egui::{Ui, vec2};
use serde_json::{Value as Json, json};

use crate::Editor;
use crate::picture_style::{BORDER_COLORS, BORDER_WEIGHTS, color_swatch};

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

/// Button Border ▾: colours, weight, dashes and No Border.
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
    ui.separator();
    ui.label(egui::RichText::new(tl!("Colour")).weak().small());
    let current = t.outline.as_ref().map(|o| o.color.0.to_uppercase());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        ui.set_max_width(7.0 * 24.0 + 24.0);
        let mut colours: Vec<(String, String)> =
            vec![(tl!("Course accent").to_owned(), accent.clone())];
        colours.extend(
            BORDER_COLORS
                .iter()
                .map(|(name, hex)| (crate::tc!("colour", *name).to_owned(), (*hex).to_owned())),
        );
        for (name, hex) in colours {
            let selected = current.as_deref() == Some(hex.to_uppercase().as_str());
            if color_swatch(ui, &hex, &name, selected).clicked() {
                let mut outline = base(&t, &accent);
                outline["color"] = json!(hex);
                if outline["width"].as_f64().is_none_or(|w| w <= 0.0) {
                    outline["width"] = json!(2.0);
                }
                apply(editor, &t, outline);
                ui.close();
            }
        }
    });
    ui.menu_button(tl!("Weight"), |ui| {
        let width = t.outline.as_ref().map(|o| o.width);
        for weight in BORDER_WEIGHTS {
            let on = width.is_some_and(|w| (w - weight).abs() < 0.01);
            if crate::widgets::radio(ui, on, format!("{weight} px")).clicked() {
                let mut outline = base(&t, &accent);
                outline["width"] = json!(weight);
                apply(editor, &t, outline);
                ui.close();
            }
        }
    });
    ui.menu_button(tl!("Dashes"), |ui| {
        let dash = t.outline.as_ref().map(|o| o.dash);
        for (style, name, value) in [
            (DashStyle::Solid, tl!("Solid"), "solid"),
            (DashStyle::Dash, tl!("Dashed"), "dash"),
            (DashStyle::Dot, tl!("Dotted"), "dot"),
            (DashStyle::DashDot, tl!("Dash and dot"), "dash_dot"),
        ] {
            if crate::widgets::radio(ui, dash == Some(style), name).clicked() {
                let mut outline = base(&t, &accent);
                outline["dash"] = json!(value);
                outline["dash_pattern"] = Json::Null;
                apply(editor, &t, outline);
                ui.close();
            }
        }
    });
    ui.separator();
    if ui.button(tl!("Options…")).clicked() {
        crate::panels::open_at(
            editor,
            crate::dock::Panel::Properties,
            Some(crate::panels::Section::ObjectStyle),
        );
        ui.close();
    }
}
