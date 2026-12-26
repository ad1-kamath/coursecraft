//! Named text styles and the theme palette in the editor. Everything here
//! only builds commands for the engine (`text_style.*`, `theme.set_palette*`);
//! the editor runs them, so each click is one undo step.

use crate::dialog::Dialog;
use coursecraft_course::{
    BUILTIN_TEXT_STYLES, Course, MAX_PALETTE_COLORS, MAX_TEXT_STYLES, Object, ObjectKind,
    StyleLink, all_text_styles, is_builtin_text_style, style_link, style_of_text_box,
    text_style_by_id,
};
use egui::{Context, Id, RichText, TextEdit, Ui};
use serde_json::{Value as Json, json};

use crate::properties::{color_swatch_picker, inspector_row, is_committed};

/// A command id and its params, as the inspector collects them.
pub(crate) type Action = (&'static str, Json);

fn manage_open_id() -> Id {
    Id::unique("coursecraft_manage_text_styles_open")
}

/// Open or close the "Manage styles" window.
pub(crate) fn set_manage_open(ctx: &Context, open: bool) {
    ctx.data_mut(|d| d.insert_temp(manage_open_id(), open));
}

fn manage_open(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(manage_open_id()))
        .unwrap_or(false)
}

/// A text buffer that survives frames while a field is being edited and
/// re-reads the course value once the field is left.
fn buffered_field(ui: &mut Ui, key: Id, current: &str, width: f32) -> (String, bool) {
    let mut text = ui
        .data(|d| d.get_temp::<String>(key))
        .unwrap_or_else(|| current.to_owned());
    let response = crate::widgets::text_field(
        ui,
        TextEdit::singleline(&mut text)
            .align(egui::Align2::LEFT_CENTER)
            .id_salt(key)
            .desired_width(width),
    );
    let committed = is_committed(&response, ui);
    if response.changed() && !committed {
        ui.data_mut(|d| d.insert_temp(key, text.clone()));
    } else if !response.has_focus() {
        ui.data_mut(|d| d.remove::<String>(key));
    }
    (text, committed)
}

// ------------------------------------------------------------ Format panel

fn link_note(link: StyleLink) -> Option<&'static str> {
    match link {
        StyleLink::Modified => Some("modified"),
        StyleLink::Missing => Some("style missing"),
        StyleLink::None | StyleLink::Matches => None,
    }
}

/// The "Text style" row of the Format panel for a text box: a style dropdown,
/// the "modified" mark, and a menu with the style actions. One row, so the
/// panel stays short.
pub(crate) fn show_style_section(
    ui: &mut Ui,
    course: &Course,
    slide_id: &str,
    object: &Object,
    hovered_style: &mut Option<String>,
) -> Option<Action> {
    let ObjectKind::Text { text_style, .. } = &object.kind else {
        return None;
    };
    let link = style_link(course, object);
    let linked_id = text_style
        .as_deref()
        .filter(|id| text_style_by_id(course, id).is_some());
    let mut action = None;
    inspector_row(ui, "Text style", |ui| {
        action = style_dropdown(ui, course, slide_id, object, link, hovered_style);
        if let Some(note) = link_note(link) {
            let color = coursecraft_render::palette(ui.ctx()).text_secondary;
            ui.label(RichText::new(note).small().italics().color(color));
        }
        if let Some(next) = style_menu(ui, course, slide_id, object, linked_id) {
            action = Some(next);
        }
    });
    action
}

fn style_dropdown(
    ui: &mut Ui,
    course: &Course,
    slide_id: &str,
    object: &Object,
    _link: StyleLink,
    hovered_style: &mut Option<String>,
) -> Option<Action> {
    let ObjectKind::Text { text_style, .. } = &object.kind else {
        return None;
    };
    let mut action = None;
    let shown = text_style
        .as_deref()
        .and_then(|id| text_style_by_id(course, id))
        .map_or_else(|| "None".to_owned(), |s| s.name);
    let styles = all_text_styles(course);
    egui::ComboBox::from_id_salt(("text_style_pick", &object.id))
        .selected_text(shown)
        .width(110.0)
        .show_ui(ui, |ui| {
            for (i, named) in styles.iter().enumerate() {
                if i == BUILTIN_TEXT_STYLES.len() {
                    ui.separator();
                }
                let selected = text_style.as_deref() == Some(named.id.as_str());
                let resp = ui.selectable_label(selected, &named.name);
                if resp.hovered() {
                    *hovered_style = Some(named.id.clone());
                }
                if resp.clicked() && !selected {
                    action = Some((
                        "text_style.apply",
                        json!({"id": named.id, "slide": slide_id, "objects": [object.id]}),
                    ));
                    ui.close();
                }
            }
        });
    action
}

fn style_menu(
    ui: &mut Ui,
    course: &Course,
    slide_id: &str,
    object: &Object,
    linked_id: Option<&str>,
) -> Option<Action> {
    let mut action = None;
    let full = course.text_styles.len() >= MAX_TEXT_STYLES;
    let more = crate::widgets::icon_button(
        ui,
        coursecraft_render::Icon::DotsThree,
        crate::tl!("Text style options"),
    );
    egui::Popup::menu(&more).show(|ui| {
        let new = ui
            .add_enabled(
                !full,
                egui::Button::new(crate::tl!("New style from selection")),
            )
            .on_disabled_hover_text(crate::tl!("A course holds at most 50 text styles"));
        if new.clicked() {
            let name = format!("Style {}", course.text_styles.len() + 1);
            action = Some((
                "text_style.create",
                json!({"name": name, "from_object": {"slide": slide_id, "object": object.id}}),
            ));
            ui.close();
        }
        if let Some(id) = linked_id {
            if ui.button(crate::tl!("Update style from selection")).clicked() {
                action = update_from_selection(id, object);
                ui.close();
            }
            if ui.button(crate::tl!("Reset to style")).clicked() {
                action = Some((
                    "text_style.apply",
                    json!({"id": id, "slide": slide_id, "objects": [object.id], "clear_overrides": true}),
                ));
                ui.close();
            }
        }
        if ui.button(crate::tl!("Manage styles…")).clicked() {
            set_manage_open(ui.ctx(), true);
            ui.close();
        }
    });
    action
}

fn update_from_selection(id: &str, object: &Object) -> Option<Action> {
    let (style, paragraphs) = style_of_text_box(&object.kind)?;
    let style = serde_json::to_value(style).ok()?;
    let paragraphs = serde_json::to_value(paragraphs).ok()?;
    Some((
        "text_style.update",
        json!({"id": id, "style": style, "paragraphs": paragraphs}),
    ))
}

// ----------------------------------------------------------- Manage window

/// The small "Text styles" window: rename and delete.
pub fn show_manage_styles_window(editor: &mut crate::Editor, ctx: &Context) {
    if std::mem::take(&mut editor.ui.open_text_styles_window) {
        set_manage_open(ctx, true);
    }
    if !manage_open(ctx) {
        return;
    }
    let mut open = true;
    let mut close = false;
    let mut actions: Vec<Action> = Vec::new();
    Dialog::new(
        crate::tl!("Text styles"),
        Id::unique(("coursecraft_dialog", "Text styles")),
    )
    .open(&mut open)
    .width(crate::dialog::DIALOG_SMALL)
    .resizable(true)
    .show_with_footer(ctx, |dialog| {
        dialog.body(|ui| {
            let course = &editor.session.course;
            for named in all_text_styles(course) {
                ui.horizontal(|ui| {
                    if is_builtin_text_style(&named.id) {
                        // Built-ins keep their name and cannot be deleted;
                        // a changed one can go back to its default look.
                        ui.allocate_ui_with_layout(
                            egui::vec2(200.0, coursecraft_render::CONTROL_COMPACT),
                            crate::i18n::row_layout(),
                            |ui| {
                                ui.set_min_width(200.0);
                                ui.add(
                                    egui::Label::new(crate::tl!(named.name.as_str())).truncate(),
                                );
                            },
                        );
                        let changed = course.text_styles.iter().any(|s| s.id == named.id);
                        if ui
                            .add_enabled(changed, egui::Button::new(crate::tl!("Reset")))
                            .on_hover_text(crate::tl!(
                                "Return this built-in style to its default look"
                            ))
                            .on_disabled_hover_text(crate::tl!(
                                "This built-in style already has its default look"
                            ))
                            .clicked()
                        {
                            actions.push(("text_style.delete", json!({"id": named.id})));
                        }
                        return;
                    }
                    let key = Id::unique(("text_style_name", &named.id));
                    let (name, committed) = buffered_field(ui, key, &named.name, 200.0);
                    if committed && !name.trim().is_empty() && name.trim() != named.name {
                        actions.push((
                            "text_style.update",
                            json!({"id": named.id, "name": name.trim()}),
                        ));
                    }
                    if crate::destructive_action_button(ui, tl!("Delete")).clicked() {
                        actions.push(("text_style.delete", json!({"id": named.id})));
                    }
                });
            }
        });
        close = dialog.actions(crate::dialog::Actions::close()).is_some();
    });
    for (id, params) in actions {
        editor.run(id, params);
    }
    if close || !open {
        set_manage_open(ctx, false);
    }
}

// ------------------------------------------------------------- Palette UI

/// The palette part of the Theme dialog: add, rename, recolour, delete.
pub(crate) fn show_palette_section(ui: &mut Ui, course: &Course) -> Vec<Action> {
    let mut actions = Vec::new();
    let palette = &course.theme.palette;
    if palette.is_empty() {
        ui.small(tl!("No palette colours yet"));
    }
    for entry in palette {
        ui.horizontal_wrapped(|ui| palette_row(ui, course, &entry.id, &mut actions));
    }
    let full = palette.len() >= MAX_PALETTE_COLORS;
    if ui
        .add_enabled(!full, egui::Button::new(tl!("Add colour")))
        .on_disabled_hover_text(tl!("A palette holds at most 12 colours"))
        .clicked()
    {
        actions.push(("theme.set_palette", palette_with_new(course)));
    }
    ui.small(tl!(
        "Changing a palette colour recolours every use of it in the course."
    ));
    actions
}

fn palette_json(course: &Course) -> Vec<Json> {
    course
        .theme
        .palette
        .iter()
        .map(|c| json!({"id": c.id, "name": c.name, "color": c.color.0}))
        .collect()
}

fn palette_with_new(course: &Course) -> Json {
    let mut colors = palette_json(course);
    colors.push(json!({
        "name": format!("Colour {}", course.theme.palette.len() + 1),
        "color": "#808080",
    }));
    json!({ "colors": colors })
}

fn palette_row(ui: &mut Ui, course: &Course, id: &str, actions: &mut Vec<Action>) {
    let Some(entry) = course.theme.palette.iter().find(|c| c.id == id) else {
        return;
    };
    ui.spacing_mut().item_spacing.x = 6.0;
    // While the picker is dragged the colour lives here, with the colour it started from. A
    // draft of an older colour (the hex field or an undo changed it since) is dropped, so the
    // swatch never sticks on its first value (`N103`).
    let hex_key = Id::unique(("palette_hex", id));
    let mut hex = ui
        .data(|d| d.get_temp::<(String, String)>(hex_key))
        .filter(|(from, _)| *from == entry.color.0)
        .map_or_else(|| entry.color.0.clone(), |(_, draft)| draft);
    if color_swatch_picker(ui, &mut hex, ("palette_swatch", id.to_owned()), 18.0, 4) {
        ui.data_mut(|d| d.remove::<(String, String)>(hex_key));
        if hex != entry.color.0 {
            actions.push(("theme.set_palette_color", json!({"id": id, "color": hex})));
        }
    } else if hex == entry.color.0 {
        ui.data_mut(|d| d.remove::<(String, String)>(hex_key));
    } else {
        let from = entry.color.0.clone();
        ui.data_mut(|d| d.insert_temp(hex_key, (from, hex)));
    }
    let (name, committed) =
        buffered_field(ui, Id::unique(("palette_name", id)), &entry.name, 120.0);
    if committed && !name.trim().is_empty() && name.trim() != entry.name {
        let colors: Vec<Json> = palette_json(course)
            .into_iter()
            .map(|mut c| {
                if c["id"] == id {
                    c["name"] = json!(name.trim());
                }
                c
            })
            .collect();
        actions.push(("theme.set_palette", json!({ "colors": colors })));
    }
    palette_hex_field(ui, entry.color.0.as_str(), id, actions);
    if crate::destructive_action_button(ui, tl!("Delete")).clicked() {
        let colors: Vec<Json> = palette_json(course)
            .into_iter()
            .filter(|c| c["id"] != id)
            .collect();
        actions.push(("theme.set_palette", json!({ "colors": colors })));
    }
}

/// A hex text box for a palette colour; committing recolours the course.
fn palette_hex_field(ui: &mut Ui, current: &str, id: &str, actions: &mut Vec<Action>) {
    let key = Id::unique(("palette_hex_text", id));
    let (text, committed) = buffered_field(ui, key, current, 80.0);
    let valid = coursecraft_course::normalize_hex(&text).is_some();
    if committed && valid && coursecraft_course::normalize_hex(&text).as_deref() != Some(current) {
        actions.push((
            "theme.set_palette_color",
            json!({"id": id, "color": text.trim()}),
        ));
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use coursecraft_course::Course;
    use coursecraft_engine::Session;
    use serde_json::json;

    use super::{palette_with_new, update_from_selection};

    const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

    #[test]
    fn the_panel_commands_run_and_are_one_undo_step_each() {
        let mut s = Session::new(Course::from_json(HELLO).unwrap());
        let slide = s.course.slides().next().unwrap().id.clone();
        s.execute(
            "object.add",
            &json!({"slide": slide, "id": "t", "frame": {"x": 0, "y": 0, "w": 300, "h": 80},
                "kind": {"type": "text", "text": "Hi"}}),
        )
        .unwrap();
        let made = s
            .execute(
                "text_style.create",
                &json!({"name": "Style 1", "from_object": {"slide": slide, "object": "t"}}),
            )
            .unwrap();
        let id = made["id"].as_str().unwrap().to_owned();
        s.execute(
            "object.update",
            &json!({"slide": slide, "object": "t",
                "kind": {"type": "text", "text": "Hi", "style": {"size": 44.0}}}),
        )
        .unwrap();
        let object = s
            .course
            .slide(&slide)
            .unwrap()
            .object("t")
            .unwrap()
            .0
            .clone();
        let (cmd, params) = update_from_selection(&id, &object).expect("a text box");
        assert_eq!(cmd, "text_style.update");
        let before = s.undo_len();
        s.execute(cmd, &params).unwrap();
        assert_eq!(s.undo_len(), before + 1);
        assert!((s.course.text_styles[0].style.size - 44.0).abs() < f32::EPSILON);

        let params = palette_with_new(&s.course);
        s.execute("theme.set_palette", &params).unwrap();
        assert_eq!(s.course.theme.palette.len(), 1);
    }
}
