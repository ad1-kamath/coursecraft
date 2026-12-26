//! Drawing Tools › Format › Shape Effects ▾ (docs/ui/contextual-tabs.md): Shadow, Glow, Reflection
//! and Soft Edges presets for the selected shapes, buttons and other objects.
//!
//! The presets are the ones Picture Effects offers (`picture_style`), so a picture and a shape
//! with the same pick look alike. Shadow and Glow run on every selected object
//! (`object.set_shadow`, `object.set_glow`); Reflection and Soft Edges run on the selected shapes
//! and buttons only (`object.set_effects`). Each pick is one undo step. "No Reflection" and "No
//! Soft Edges" clear the effect; the Format inspector has the exact values.

use coursecraft_course::{Glow, ObjectKind, Reflection, Shadow};
use egui::Ui;
use serde_json::json;

use crate::Editor;
use crate::picture_style::{GLOWS, REFLECTIONS, SHADOWS, SOFT_EDGES};

/// What the menu acts on: the selection and the look of its first member.
struct Targets {
    slide: String,
    /// Every selected object.
    all: Vec<String>,
    /// The selected shapes and buttons, which take a reflection and a soft edge.
    with_fx: Vec<String>,
    shadow: Option<Shadow>,
    glow: Option<Glow>,
    reflection: Option<Reflection>,
    soft_edge: Option<f32>,
    effect_3d: Option<coursecraft_course::Effect3d>,
}

fn targets(editor: &Editor) -> Option<Targets> {
    let slide = editor.session.course.slide(&editor.selection.slide)?;
    let mut out = Targets {
        slide: slide.id.clone(),
        all: Vec::new(),
        with_fx: Vec::new(),
        shadow: None,
        glow: None,
        reflection: None,
        soft_edge: None,
        effect_3d: None,
    };
    for id in editor.selection.ids() {
        let Some((object, _)) = slide.object(&id) else {
            continue;
        };
        if out.all.is_empty() {
            out.shadow = object.shadow.clone();
            out.glow = object.glow.clone();
        }
        out.all.push(id.clone());
        if let ObjectKind::Shape {
            reflection,
            soft_edge,
            effect_3d,
            ..
        }
        | ObjectKind::Button {
            reflection,
            soft_edge,
            effect_3d,
            ..
        } = &object.kind
        {
            if out.with_fx.is_empty() {
                out.reflection = reflection.clone();
                out.soft_edge = *soft_edge;
                out.effect_3d = effect_3d.clone();
            }
            out.with_fx.push(id);
        }
    }
    (!out.all.is_empty()).then_some(out)
}

/// Whether the selection has a shape or a button the menu can change.
pub(crate) fn available(editor: &Editor) -> Result<(), &'static str> {
    targets(editor)
        .map(|_| ())
        .ok_or("Select a shape or a button")
}

/// Shape Effects ▾: shadow, glow, reflection and soft edge presets.
pub(crate) fn effects_menu(editor: &mut Editor, ui: &mut Ui) {
    let Some(t) = targets(editor) else {
        ui.add_enabled(false, egui::Label::new(tl!("Select a shape")))
            .on_disabled_hover_text(tl!("Select a shape or a button"));
        return;
    };
    let accent = editor.session.course.theme.accent.0.clone();
    ui.menu_button(tl!("Shadow"), |ui| {
        if crate::widgets::radio(ui, t.shadow.is_none(), tl!("No Shadow")).clicked() {
            run(editor, "object.set_shadow", &t, &t.all, json!({ "shadow": null }));
            ui.close();
        }
        for (name, color, x, y, blur) in SHADOWS {
            let on = t.shadow.as_ref().is_some_and(|s| {
                s.color.0.eq_ignore_ascii_case(color)
                    && (s.offset_x - x).abs() < 0.01
                    && (s.offset_y - y).abs() < 0.01
                    && (s.blur - blur).abs() < 0.01
            });
            if crate::widgets::radio(ui, on, tl!(name)).clicked() {
                run(
                    editor,
                    "object.set_shadow",
                    &t,
                    &t.all,
                    json!({ "shadow": { "color": color, "offset_x": x, "offset_y": y, "blur": blur } }),
                );
                ui.close();
            }
        }
    });
    ui.menu_button(tl!("Glow"), |ui| {
        if crate::widgets::radio(ui, t.glow.is_none(), tl!("No Glow")).clicked() {
            run(
                editor,
                "object.set_glow",
                &t,
                &t.all,
                json!({ "glow": null }),
            );
            ui.close();
        }
        for (name, size) in GLOWS {
            let on = t
                .glow
                .as_ref()
                .is_some_and(|g| (g.size - size).abs() < 0.01);
            if crate::widgets::radio(ui, on, tl!(name)).clicked() {
                let color = t
                    .glow
                    .as_ref()
                    .map_or_else(|| accent.clone(), |g| g.color.0.clone());
                run(
                    editor,
                    "object.set_glow",
                    &t,
                    &t.all,
                    json!({ "glow": { "color": color, "size": size } }),
                );
                ui.close();
            }
        }
    });
    let can_fx = !t.with_fx.is_empty();
    ui.add_enabled_ui(can_fx, |ui| {
        ui.menu_button(tl!("Reflection"), |ui| {
            if crate::widgets::radio(ui, t.reflection.is_none(), tl!("No Reflection"))
                .clicked()
            {
                run(
                    editor,
                    "object.set_effects",
                    &t,
                    &t.with_fx,
                    json!({ "reflection": null }),
                );
                ui.close();
            }
            for (name, size, opacity, gap, blur) in REFLECTIONS {
                let on = t.reflection.as_ref().is_some_and(|r| {
                    (r.size - size).abs() < 0.001
                        && (r.opacity - opacity).abs() < 0.001
                        && (r.gap - gap).abs() < 0.01
                        && (r.blur - blur).abs() < 0.01
                });
                if crate::widgets::radio(ui, on, tl!(name)).clicked() {
                    run(
                        editor,
                        "object.set_effects",
                        &t,
                        &t.with_fx,
                        json!({ "reflection": { "size": size, "opacity": opacity, "gap": gap, "blur": blur } }),
                    );
                    ui.close();
                }
            }
        });
        ui.menu_button(tl!("Soft Edges"), |ui| {
            if crate::widgets::radio(ui, t.soft_edge.is_none(), tl!("No Soft Edges"))
                .clicked()
            {
                run(
                    editor,
                    "object.set_effects",
                    &t,
                    &t.with_fx,
                    json!({ "soft_edge": null }),
                );
                ui.close();
            }
            for (name, width) in SOFT_EDGES {
                let on = t.soft_edge.is_some_and(|w| (w - width).abs() < 0.01);
                if crate::widgets::radio(ui, on, tl!(name)).clicked() {
                    run(
                        editor,
                        "object.set_effects",
                        &t,
                        &t.with_fx,
                        json!({ "soft_edge": width }),
                    );
                    ui.close();
                }
            }
        });
    })
    .response
    .on_disabled_hover_text(tl!("Reflection and soft edges need a shape or a button"));
    ui.add_enabled_ui(can_fx, |ui| {
        crate::effect_3d_ui::menus(ui, t.effect_3d.as_ref(), &mut |value| {
            run(
                editor,
                "object.set_effects",
                &t,
                &t.with_fx,
                json!({ "effect_3d": value }),
            );
        });
    })
    .response
    .on_disabled_hover_text(tl!("3-D effects need a shape or a button"));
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

/// Run `command` on `ids` with `patch` merged into `{slide, objects}`.
fn run(editor: &mut Editor, command: &str, t: &Targets, ids: &[String], patch: serde_json::Value) {
    let mut params = json!({ "slide": t.slide, "objects": ids });
    if let (Some(map), Some(extra)) = (params.as_object_mut(), patch.as_object()) {
        for (key, value) in extra {
            map.insert(key.clone(), value.clone());
        }
    }
    editor.run(command, params);
}
