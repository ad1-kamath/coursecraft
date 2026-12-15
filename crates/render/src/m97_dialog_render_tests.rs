//! M97 T1: dialog layer scrim, pointer blocking and authoring dimming.

use coursecraft_course::{ChromeMode, Course, PlayerTheme};
use coursecraft_logic::{Input, Player};
use egui::{Color32, Pos2, Rect, vec2};
use serde_json::{Value as Json, json};

use crate::compose::{DrawItem, Hit, Visual, compose, compose_authoring_layers_opts};
use crate::dialog_scrim_color;
use crate::view::{blocked_by_modal_layer, hit_test, is_object_clickable, widget_inert};

fn course(slides: Json) -> Course {
    let raw = json!({
        "schema_version": 1,
        "id": "m97-t1-render",
        "title": "M97 T1 Render",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "base_text", "value": "" },
            { "name": "std_text", "value": "" },
            { "name": "dlg_text", "value": "" }
        ],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    });
    Course::from_json(&raw.to_string()).expect("valid course")
}

fn started(course: &Course) -> Player<'_> {
    let mut player = Player::new(course).expect("player");
    player.handle(&Input::Start);
    player
}

fn show_layer_trigger(layer: &str) -> Json {
    json!({
        "when": { "event": "timeline_starts" },
        "action": { "action": "show_layer", "layer": layer }
    })
}

fn shape(id: &str, x: f64, y: f64, fill: &str) -> Json {
    json!({
        "id": id,
        "kind": { "type": "shape", "shape": "rectangle", "fill": fill },
        "frame": { "x": x, "y": y, "w": 100.0, "h": 50.0 }
    })
}

fn button(id: &str, x: f64, y: f64) -> Json {
    json!({
        "id": id,
        "kind": { "type": "button", "label": id },
        "frame": { "x": x, "y": y, "w": 100.0, "h": 40.0 }
    })
}

fn text_entry(id: &str, variable: &str, x: f64, y: f64) -> Json {
    json!({
        "id": id,
        "kind": { "type": "text_entry", "variable": variable },
        "frame": { "x": x, "y": y, "w": 160.0, "h": 40.0 }
    })
}

fn object_index(items: &[DrawItem], id: &str) -> usize {
    items
        .iter()
        .position(|item| item.hit == Hit::Object(id.to_owned()))
        .unwrap_or_else(|| panic!("missing object item {id}"))
}

fn shape_index_at_x(items: &[DrawItem], x: f32) -> usize {
    items
        .iter()
        .position(|item| {
            matches!(item.visual, Visual::Shape { .. }) && (item.rect.min.x - x).abs() < 0.01
        })
        .unwrap_or_else(|| panic!("missing shape item at x {x}"))
}

fn scrim_indices(items: &[DrawItem]) -> Vec<usize> {
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| matches!(item.visual, Visual::DialogScrim { .. }))
        .map(|(idx, _)| idx)
        .collect()
}

fn text_layout_context() -> egui::Context {
    let ctx = egui::Context::default();
    crate::install_fonts(&ctx);
    let output = ctx.run_ui(egui::RawInput::default(), |_ui| {});
    output.drop_without_applying_deltas();
    ctx
}

fn ordered_course() -> Course {
    course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [
            shape("base", 10.0, 10.0, "#111111"),
            button("open", 10.0, 100.0)
        ],
        "layers": [
            {
                "id": "lower",
                "name": "Lower",
                "hide_other_layers": false,
                "objects": [shape("lower_obj", 200.0, 10.0, "#222222")]
            },
            {
                "id": "top",
                "name": "Top",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [shape("top_obj", 400.0, 10.0, "#333333")]
            }
        ],
        "triggers": [
            show_layer_trigger("lower"),
            {
                "when": { "event": "click", "object": "open" },
                "action": { "action": "show_layer", "layer": "top" }
            }
        ]
    }]))
}

#[test]
fn m97_t1_compose_places_scrim_between_lower_layers_and_top_dialog() {
    let course = ordered_course();
    let mut player = started(&course);
    player.handle(&Input::Click {
        object: "open".to_owned(),
    });
    assert_eq!(player.active_dialog_layer_id(), Some("top"));

    let items = compose(&player);
    let base_idx = object_index(&items, "base");
    let lower_idx = object_index(&items, "lower_obj");
    let top_idx = object_index(&items, "top_obj");
    let scrims = scrim_indices(&items);
    assert_eq!(scrims.len(), 1, "one scrim under the top dialog");
    let scrim_idx = scrims[0];
    assert!(base_idx < lower_idx, "base before lower layer");
    assert!(lower_idx < scrim_idx, "lower layer before scrim");
    assert!(scrim_idx < top_idx, "scrim before top dialog objects");
    assert_eq!(lower_idx + 1, scrim_idx);
    assert_eq!(scrim_idx + 1, top_idx);

    let scrim = &items[scrim_idx];
    assert_eq!(scrim.hit, Hit::None);
    assert_eq!(
        scrim.rect,
        Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))
    );
    assert!(!scrim.dimmed);
    assert_eq!(scrim.opacity, 1.0);
    assert_eq!(
        scrim.visual,
        Visual::DialogScrim {
            color: dialog_scrim_color(&player.course().theme.player)
        }
    );
}

fn stacked_dialog_course() -> Course {
    course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [shape("base", 10.0, 10.0, "#111111")],
        "layers": [
            {
                "id": "lower",
                "name": "Lower dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [shape("low_obj", 200.0, 10.0, "#222222")]
            },
            {
                "id": "top",
                "name": "Top dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [shape("top_obj", 400.0, 10.0, "#333333")]
            }
        ],
        "triggers": [show_layer_trigger("lower"), show_layer_trigger("top")]
    }]))
}

#[test]
fn m97_t1_stacked_dialogs_draw_one_scrim_under_top_dialog_and_shift_on_hide() {
    let course = stacked_dialog_course();
    let mut player = started(&course);
    assert_eq!(player.state().visible_layers, vec!["lower", "top"]);
    assert_eq!(player.active_dialog_layer_id(), Some("top"));

    let items = compose(&player);
    let lower_idx = object_index(&items, "low_obj");
    let top_idx = object_index(&items, "top_obj");
    let scrims = scrim_indices(&items);
    assert_eq!(
        scrims.len(),
        1,
        "stacked dialogs draw a single scrim under the top dialog"
    );
    let scrim_idx = scrims[0];
    assert!(lower_idx < scrim_idx, "scrim sits above the lower dialog");
    assert_eq!(
        scrim_idx + 1,
        top_idx,
        "scrim sits directly below top dialog"
    );

    player.handle(&Input::Key {
        key: "escape".to_owned(),
    });
    assert_eq!(player.active_dialog_layer_id(), Some("lower"));
    let items = compose(&player);
    let lower_idx = object_index(&items, "low_obj");
    let scrims = scrim_indices(&items);
    assert_eq!(scrims.len(), 1);
    assert_eq!(scrims[0] + 1, lower_idx);
    assert!(
        !items
            .iter()
            .any(|item| item.hit == Hit::Object("top_obj".to_owned())),
        "hidden top dialog object is not drawn"
    );
}

#[test]
fn m97_t1_scrim_color_follows_player_theme() {
    let light = PlayerTheme {
        mode: ChromeMode::Light,
        ..PlayerTheme::default()
    };
    assert_eq!(
        dialog_scrim_color(&light),
        Color32::from_rgba_unmultiplied(0x0F, 0x17, 0x2A, 0x73)
    );
    let dark = PlayerTheme {
        mode: ChromeMode::Dark,
        ..PlayerTheme::default()
    };
    assert_eq!(
        dialog_scrim_color(&dark),
        Color32::from_rgba_unmultiplied(0x00, 0x00, 0x00, 0x99)
    );
}

fn link_course() -> Course {
    course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [
            shape("base_obj", 20.0, 20.0, "#111111"),
            {
                "id": "link_text",
                "kind": {
                    "type": "text",
                    "text": "Go",
                    "runs": [{
                        "text": "Go",
                        "link": { "type": "url", "url": "https://example.com" }
                    }]
                },
                "frame": { "x": 20.0, "y": 120.0, "w": 300.0, "h": 50.0 }
            },
            button("open", 20.0, 250.0)
        ],
        "layers": [{
            "id": "dlg",
            "name": "Dialog",
            "presentation": "dialog",
            "hide_other_layers": false,
            "objects": [shape("dlg_obj", 600.0, 20.0, "#333333")]
        }],
        "triggers": [{
            "when": { "event": "click", "object": "open" },
            "action": { "action": "show_layer", "layer": "dlg" }
        }]
    }]))
}

#[test]
fn m97_t1_hit_test_stops_at_dialog_scrim() {
    let course = link_course();
    let mut player = started(&course);
    let ctx = text_layout_context();

    let mut items = compose(&player);
    crate::text_layout::fill_item_links(&ctx, &mut items);
    let base_point = Pos2::new(70.0, 45.0);
    assert_eq!(
        hit_test(&items, base_point),
        Some(Hit::Object("base_obj".to_owned()))
    );
    let link_item = items
        .iter()
        .find(|item| item.hit == Hit::Object("link_text".to_owned()))
        .expect("text item");
    let link_rect = crate::compose::link_group_rect(link_item, 0).expect("filled link rect");
    let link_point = link_rect.center();
    assert!(matches!(
        hit_test(&items, link_point),
        Some(Hit::TextLink { .. })
    ));

    player.handle(&Input::Click {
        object: "open".to_owned(),
    });
    assert_eq!(player.active_dialog_layer_id(), Some("dlg"));
    let mut items = compose(&player);
    crate::text_layout::fill_item_links(&ctx, &mut items);
    assert_eq!(hit_test(&items, base_point), None);
    assert_eq!(hit_test(&items, link_point), None);
    assert_eq!(
        hit_test(&items, Pos2::new(650.0, 45.0)),
        Some(Hit::Object("dlg_obj".to_owned()))
    );
}

fn blocking_course() -> Course {
    course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [
            button("base_btn", 10.0, 10.0),
            text_entry("base_entry", "base_text", 10.0, 60.0)
        ],
        "layers": [
            {
                "id": "std",
                "name": "Standard",
                "hide_other_layers": false,
                "objects": [
                    button("std_btn", 200.0, 10.0),
                    text_entry("std_entry", "std_text", 200.0, 60.0)
                ]
            },
            {
                "id": "dlg",
                "name": "Dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [
                    button("dlg_btn", 400.0, 10.0),
                    text_entry("dlg_entry", "dlg_text", 400.0, 60.0)
                ]
            }
        ],
        "triggers": [show_layer_trigger("std"), show_layer_trigger("dlg")]
    }]))
}

fn entry_inert(player: &Player<'_>, items: &[DrawItem], id: &str) -> bool {
    let item = items
        .iter()
        .find(|item| {
            item.hit == Hit::Object(id.to_owned())
                && matches!(item.visual, Visual::TextEntry { .. })
        })
        .unwrap_or_else(|| panic!("missing text entry {id}"));
    widget_inert(player, items, item)
}

#[test]
fn m97_t1_view_blocks_hover_drag_and_live_widgets_outside_dialog() {
    let course = blocking_course();
    let player = started(&course);
    assert_eq!(player.state().visible_layers, vec!["std", "dlg"]);
    assert_eq!(player.active_dialog_layer_id(), Some("dlg"));

    assert!(blocked_by_modal_layer(&player, "base_btn"));
    assert!(blocked_by_modal_layer(&player, "std_btn"));
    assert!(!blocked_by_modal_layer(&player, "dlg_btn"));

    assert!(!is_object_clickable(&player, "base_btn"));
    assert!(!is_object_clickable(&player, "std_btn"));
    assert!(is_object_clickable(&player, "dlg_btn"));

    let items = compose(&player);
    assert!(entry_inert(&player, &items, "base_entry"));
    assert!(entry_inert(&player, &items, "std_entry"));
    assert!(!entry_inert(&player, &items, "dlg_entry"));
}

#[test]
fn m97_t1_authoring_compose_dims_everything_outside_dialog_layer() {
    let course = course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [shape("base_obj", 10.0, 10.0, "#111111")],
        "layers": [
            {
                "id": "extra_below",
                "name": "Below",
                "objects": [shape("extra_below_obj", 200.0, 10.0, "#222222")]
            },
            {
                "id": "dlg",
                "name": "Dialog",
                "presentation": "dialog",
                "objects": [shape("dlg_obj", 400.0, 10.0, "#333333")]
            },
            {
                "id": "extra_above",
                "name": "Above",
                "objects": [shape("extra_above_obj", 600.0, 10.0, "#444444")]
            }
        ]
    }]));
    let slide = &course.scenes[0].slides[0];
    let extras = vec!["extra_below".to_owned(), "extra_above".to_owned()];
    let items = compose_authoring_layers_opts(&course, slide, Some("dlg"), &extras, false, true);

    let base_idx = object_index(&items, "base_obj");
    let below_idx = shape_index_at_x(&items, 200.0);
    let above_idx = shape_index_at_x(&items, 600.0);
    let dlg_idx = object_index(&items, "dlg_obj");
    let scrims = scrim_indices(&items);
    assert_eq!(scrims.len(), 1);
    let scrim_idx = scrims[0];

    assert!(
        items[base_idx].dimmed,
        "base dims even with dim_others false"
    );
    assert_eq!(items[below_idx].hit, Hit::None);
    assert!(items[below_idx].dimmed, "extra layer below dims");
    assert_eq!(items[above_idx].hit, Hit::None);
    assert!(
        items[above_idx].dimmed,
        "extra layer above dims under the scrim"
    );
    assert!(below_idx < scrim_idx);
    assert!(above_idx < scrim_idx);
    assert!(base_idx < scrim_idx);
    assert!(
        scrim_idx < dlg_idx,
        "scrim sits beneath the focused dialog layer"
    );
    assert_eq!(items[scrim_idx].hit, Hit::None);
    assert!(!items[dlg_idx].dimmed);
}
