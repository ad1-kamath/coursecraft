//! The 3-D look of pictures and shapes in the UI (M88 T5): the 3-D Rotation, Bevel and Depth
//! menus of Picture Effects ▾ and Shape Effects ▾, and the Format inspector's 3-D rows.
//!
//! Every pick is one command carrying the whole new `effect_3d` (the current look with the
//! pick merged in; a look that changes nothing is sent as `null`): `image.set_style` for pictures
//! and `object.set_effects` for shapes and buttons.

use coursecraft_course::{Bevel, BevelProfile, Effect3d};
use egui::Ui;
use serde_json::{Value as Json, json};

/// 3-D Rotation presets: name, tilt about the horizontal axis, turn about the vertical axis and
/// perspective strength.
pub(crate) const ROTATIONS: [(&str, f32, f32, f32); 9] = [
    ("Swing Left", 0.0, -35.0, 35.0),
    ("Swing Right", 0.0, 35.0, 35.0),
    ("Lean Back", 35.0, 0.0, 35.0),
    ("Lean Forward", -35.0, 0.0, 35.0),
    ("Corner Left", 20.0, -30.0, 35.0),
    ("Corner Right", 20.0, 30.0, 35.0),
    ("Isometric Left", 30.0, -35.0, 0.0),
    ("Isometric Right", 30.0, 35.0, 0.0),
    ("Table Top", 60.0, 0.0, 40.0),
];

/// Bevel presets: name, profile, width and height in slide pixels.
pub(crate) const BEVELS: [(&str, BevelProfile, f32, f32); 4] = [
    ("Soft Round", BevelProfile::Round, 8.0, 8.0),
    ("Deep Round", BevelProfile::Round, 16.0, 16.0),
    ("Chiselled", BevelProfile::Chamfer, 8.0, 10.0),
    ("Stepped", BevelProfile::Step, 10.0, 8.0),
];

/// Depth presets: name and extrusion in slide pixels.
pub(crate) const DEPTHS: [(&str, f32); 3] = [("Shallow", 10.0), ("Medium", 30.0), ("Deep", 60.0)];

/// The effect as the command takes it: `null` when it changes nothing.
fn to_json(effect: &Effect3d) -> Json {
    if effect.is_inert() {
        Json::Null
    } else {
        serde_json::to_value(effect.sanitised()).unwrap_or(Json::Null)
    }
}

fn name_of(profile: BevelProfile) -> &'static str {
    match profile {
        BevelProfile::Round => tl!("Round"),
        BevelProfile::Chamfer => tl!("Chamfer"),
        BevelProfile::Step => tl!("Step"),
    }
}

/// The 3-D Rotation, Bevel and Depth submenus. `apply` receives the new `effect_3d` value.
pub(crate) fn menus(ui: &mut Ui, current: Option<&Effect3d>, apply: &mut dyn FnMut(Json)) {
    let now = current.cloned().unwrap_or_default();
    ui.menu_button(tl!("3-D Rotation"), |ui| {
        let flat = now.rot_x == 0.0 && now.rot_y == 0.0;
        if crate::widgets::radio(ui, flat, tl!("No 3-D Rotation")).clicked() {
            let next = Effect3d {
                rot_x: 0.0,
                rot_y: 0.0,
                perspective: 0.0,
                ..now.clone()
            };
            apply(to_json(&next));
            ui.close();
        }
        for (name, rot_x, rot_y, perspective) in ROTATIONS {
            let on = (now.rot_x - rot_x).abs() < 0.01
                && (now.rot_y - rot_y).abs() < 0.01
                && (now.perspective - perspective).abs() < 0.01;
            if crate::widgets::radio(ui, on, tl!(name)).clicked() {
                let next = Effect3d {
                    rot_x,
                    rot_y,
                    perspective,
                    ..now.clone()
                };
                apply(to_json(&next));
                ui.close();
            }
        }
    });
    ui.menu_button(tl!("Bevel"), |ui| {
        if crate::widgets::radio(ui, now.bevel.is_none(), tl!("No Bevel")).clicked() {
            let next = Effect3d {
                bevel: None,
                ..now.clone()
            };
            apply(to_json(&next));
            ui.close();
        }
        for (name, profile, width, height) in BEVELS {
            let on = now.bevel.is_some_and(|b| {
                b.profile == profile
                    && (b.width - width).abs() < 0.01
                    && (b.height - height).abs() < 0.01
            });
            if crate::widgets::radio(ui, on, tl!(name)).clicked() {
                let next = Effect3d {
                    bevel: Some(Bevel {
                        profile,
                        width,
                        height,
                    }),
                    ..now.clone()
                };
                apply(to_json(&next));
                ui.close();
            }
        }
    });
    ui.menu_button(tl!("Depth"), |ui| {
        if crate::widgets::radio(ui, now.depth == 0.0, tl!("No Depth")).clicked() {
            let next = Effect3d {
                depth: 0.0,
                ..now.clone()
            };
            apply(to_json(&next));
            ui.close();
        }
        for (name, depth) in DEPTHS {
            if crate::widgets::radio(ui, (now.depth - depth).abs() < 0.01, tl!(name)).clicked() {
                let next = Effect3d {
                    depth,
                    ..now.clone()
                };
                apply(to_json(&next));
                ui.close();
            }
        }
    });
}

/// The Format inspector's 3-D rows. Each committed edit is one `command`.
pub(crate) fn rows(
    ui: &mut Ui,
    slide: &str,
    object: &str,
    effect: Option<&Effect3d>,
    command: &'static str,
    actions: &mut Vec<(&'static str, Json)>,
) {
    use crate::properties::inspector_row;
    let now = effect.cloned().unwrap_or_default();
    let push = |next: &Effect3d, actions: &mut Vec<(&'static str, Json)>| {
        actions.push((
            command,
            json!({ "slide": slide, "object": object, "effect_3d": to_json(next) }),
        ));
    };
    let max_tilt = coursecraft_course::MAX_3D_TILT;
    let numbers: [(&str, &str, f32, f32, f32, &str); 4] = [
        ("3-D tilt", "rot_x", now.rot_x, -max_tilt, max_tilt, "°"),
        ("3-D turn", "rot_y", now.rot_y, -max_tilt, max_tilt, "°"),
        (
            "3-D perspective",
            "perspective",
            now.perspective,
            0.0,
            coursecraft_course::MAX_3D_PERSPECTIVE,
            "",
        ),
        (
            "3-D depth",
            "depth",
            now.depth,
            0.0,
            coursecraft_course::MAX_3D_DEPTH,
            " px",
        ),
    ];
    for (label, key, value, lo, hi, unit) in numbers {
        inspector_row(ui, label, |ui| {
            let id = egui::Id::unique((command, "effect_3d", object, key));
            if let Some(cmd) = crate::drag_preview::live_committed_number(
                ui,
                id,
                value,
                lo..=hi,
                unit,
                slide,
                |entered| {
                    let mut next = now.clone();
                    match key {
                        "rot_x" => next.rot_x = entered,
                        "rot_y" => next.rot_y = entered,
                        "perspective" => next.perspective = entered,
                        _ => next.depth = entered,
                    }
                    (
                        command,
                        json!({ "slide": slide, "object": object, "effect_3d": to_json(&next) }),
                    )
                },
            ) {
                actions.push(cmd);
            }
        });
    }
    inspector_row(ui, "3-D bevel", |ui| {
        let selected = now.bevel.map_or(tl!("None"), |b| name_of(b.profile));
        crate::widgets::styled_combo(
            ui,
            ("effect_3d_bevel", object),
            ui.available_width().max(30.0),
        )
        .selected_text(selected)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(now.bevel.is_none(), tl!("None"))
                .clicked()
            {
                let next = Effect3d {
                    bevel: None,
                    ..now.clone()
                };
                push(&next, actions);
            }
            for profile in BevelProfile::ALL {
                let on = now.bevel.is_some_and(|b| b.profile == profile);
                if ui.selectable_label(on, name_of(profile)).clicked() && !on {
                    let base = now.bevel.unwrap_or_default();
                    let next = Effect3d {
                        bevel: Some(Bevel { profile, ..base }),
                        ..now.clone()
                    };
                    push(&next, actions);
                }
            }
        });
    });
    if let Some(bevel) = now.bevel {
        for (label, key, value) in [
            ("3-D bevel width", "width", bevel.width),
            ("3-D bevel height", "height", bevel.height),
        ] {
            inspector_row(ui, label, |ui| {
                let id = egui::Id::unique((command, "effect_3d_bevel", object, key));
                if let Some(cmd) = crate::drag_preview::live_committed_number(
                    ui,
                    id,
                    value,
                    0.0..=coursecraft_course::MAX_BEVEL_SIZE,
                    " px",
                    slide,
                    |entered| {
                        let mut b = bevel;
                        if key == "width" {
                            b.width = entered;
                        } else {
                            b.height = entered;
                        }
                        let next = Effect3d {
                            bevel: Some(b),
                            ..now.clone()
                        };
                        (
                            command,
                            json!({ "slide": slide, "object": object, "effect_3d": to_json(&next) }),
                        )
                    },
                ) {
                    actions.push(cmd);
                }
            });
        }
    }
    if effect.is_some() {
        inspector_row(ui, "", |ui| {
            if ui.button(tl!("Reset 3-D")).clicked() {
                actions.push((
                    command,
                    json!({ "slide": slide, "object": object, "effect_3d": null }),
                ));
            }
        });
    }
}
