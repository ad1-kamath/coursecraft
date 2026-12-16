//! M97 T1: dialog layer scrim, pointer blocking and authoring dimming.

use coursecraft_course::{ChromeMode, Course, PlayerTheme, Theme};
use coursecraft_logic::{Input, Player};
use egui::{Color32, Event, Modifiers, MouseWheelUnit, PointerButton, Pos2, Rect, vec2};
use serde_json::{Value as Json, json};

use crate::compose::{
    AuthoringPreviewOverride, DrawItem, Hit, Visual, compose, compose_authoring_layers_opts,
    compose_authoring_layers_with_override,
};
use crate::dialog_scrim_color;
use crate::layout::SlideTransform;
use crate::view::{
    ItemDrag, PanelDrag, PointerState, ValueDrag, blocked_by_modal_layer, hit_test,
    is_object_clickable, widget_inert,
};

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

#[test]
fn m97_t1_active_dialog_and_scrim_draw_above_visible_standard_layer_authored_after_it() {
    let course = course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [shape("base_obj", 10.0, 10.0, "#111111")],
        "layers": [
            {
                "id": "dlg",
                "name": "Dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [shape("dlg_obj", 600.0, 20.0, "#333333")]
            },
            {
                "id": "std_above",
                "name": "Standard authored after dialog",
                "hide_other_layers": false,
                "objects": [
                    shape("std_obj", 200.0, 20.0, "#222222"),
                    {
                        "id": "std_panel",
                        "kind": { "type": "scroll_panel", "content_height": 600.0 },
                        "frame": { "x": 200.0, "y": 150.0, "w": 220.0, "h": 180.0 }
                    }
                ]
            }
        ],
        "triggers": [show_layer_trigger("dlg"), show_layer_trigger("std_above")]
    }]));
    let player = started(&course);
    assert_eq!(player.state().visible_layers, vec!["dlg", "std_above"]);
    assert_eq!(player.active_dialog_layer_id(), Some("dlg"));
    assert!(player.layer_input_blocked(Some("std_above")));

    let items = compose(&player);
    let std_obj_idx = object_index(&items, "std_obj");
    let std_panel_idx = object_index(&items, "std_panel");
    let dlg_obj_idx = object_index(&items, "dlg_obj");
    let scrims = scrim_indices(&items);
    assert_eq!(scrims.len(), 1);
    let scrim_idx = scrims[0];

    assert!(
        std_obj_idx < scrim_idx,
        "standard layer authored after dialog draws before scrim"
    );
    assert!(
        std_panel_idx < scrim_idx,
        "standard layer scroll panel draws before scrim"
    );
    assert!(
        scrim_idx < dlg_obj_idx,
        "scrim draws directly beneath active dialog"
    );

    let std_obj_centre = Pos2::new(250.0, 45.0);
    let std_panel_centre = Pos2::new(310.0, 240.0);
    let dlg_obj_centre = Pos2::new(650.0, 45.0);
    assert_eq!(hit_test(&items, std_obj_centre), None);
    assert_eq!(hit_test(&items, std_panel_centre), None);
    assert_eq!(
        hit_test(&items, dlg_obj_centre),
        Some(Hit::Object("dlg_obj".to_owned()))
    );

    let t = SlideTransform::fit(
        Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0)),
        course.slide_size,
    )
    .expect("transform");
    let mut pointer = PointerState::new();
    let mut out = Vec::new();
    pointer.handle_event(
        &Event::PointerMoved(std_panel_centre),
        &t,
        &items,
        &|_| false,
        &mut out,
    );
    pointer.handle_event(
        &Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, -3.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        },
        &t,
        &items,
        &|_| false,
        &mut out,
    );
    pointer.handle_event(
        &Event::PointerButton {
            pos: std_panel_centre,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        &t,
        &items,
        &|_| false,
        &mut out,
    );
    assert!(
        out.is_empty(),
        "blocked scroll panel emits no inputs: {out:?}"
    );
    assert!(
        pointer.panel_drag.is_none(),
        "blocked scroll panel cannot start a drag"
    );
}

#[test]
fn m97_t1_open_marker_on_lower_layer_stays_below_dialog_scrim() {
    let course = course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [],
        "layers": [
            {
                "id": "lower",
                "name": "Lower",
                "hide_other_layers": false,
                "objects": [{
                    "id": "lower_marker",
                    "kind": { "type": "marker", "title": "Note", "body": "Lower layer info" },
                    "frame": { "x": 200.0, "y": 150.0, "w": 36.0, "h": 36.0 }
                }]
            },
            {
                "id": "dlg",
                "name": "Dialog",
                "presentation": "dialog",
                "hide_other_layers": false,
                "objects": [shape("dlg_obj", 600.0, 150.0, "#333333")]
            }
        ],
        "triggers": [
            show_layer_trigger("lower"),
            {
                "when": { "event": "timeline_reaches", "ms": 500 },
                "action": { "action": "show_layer", "layer": "dlg" }
            }
        ]
    }]));
    let mut player = started(&course);
    player.handle(&Input::MarkerToggled {
        object: "lower_marker".to_owned(),
    });
    assert_eq!(player.marker_open(), Some("lower_marker"));

    player.handle(&Input::Tick { ms: 500 });
    assert_eq!(player.active_dialog_layer_id(), Some("dlg"));
    assert_eq!(player.marker_open(), None);

    let items = compose(&player);
    let marker_idx = items
        .iter()
        .position(|item| {
            item.hit == Hit::Object("lower_marker".to_owned())
                && matches!(item.visual, Visual::Marker { open: false, .. })
        })
        .expect("closed marker on lower layer");
    let dlg_obj_idx = object_index(&items, "dlg_obj");
    let scrims = scrim_indices(&items);
    assert_eq!(scrims.len(), 1);
    let scrim_idx = scrims[0];

    assert!(
        marker_idx < scrim_idx,
        "lower-layer marker stays below dialog scrim"
    );
    assert!(
        scrim_idx < dlg_obj_idx,
        "dialog scrim stays below dialog layer objects"
    );
    assert_eq!(hit_test(&items, items[marker_idx].rect.center()), None);
}

#[test]
fn m97_t1_pointer_state_clears_hover_and_drags_behind_dialog_scrim() {
    let raw = json!({
        "schema_version": 1,
        "id": "m97-t1-pointer",
        "title": "M97 T1 Pointer",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "base_val", "value": 0 },
            { "name": "dlg_val", "value": 0 }
        ],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "One",
                "duration_ms": 10000,
                "objects": [
                    shape("base_box", 40.0, 40.0, "#111111"),
                    {
                        "id": "base_slider",
                        "kind": { "type": "slider", "variable": "base_val", "min": 0, "max": 100, "step": 10 },
                        "frame": { "x": 40.0, "y": 140.0, "w": 200.0, "h": 30.0 }
                    },
                    {
                        "id": "base_panel",
                        "kind": { "type": "scroll_panel", "content_height": 600.0 },
                        "frame": { "x": 40.0, "y": 220.0, "w": 200.0, "h": 150.0 }
                    }
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Dialog",
                    "presentation": "dialog",
                    "hide_other_layers": false,
                    "objects": [
                        shape("dlg_box", 500.0, 40.0, "#333333"),
                        {
                            "id": "dlg_slider",
                            "kind": { "type": "slider", "variable": "dlg_val", "min": 0, "max": 100, "step": 10 },
                            "frame": { "x": 500.0, "y": 140.0, "w": 200.0, "h": 30.0 }
                        },
                        {
                            "id": "dlg_panel",
                            "kind": { "type": "scroll_panel", "content_height": 600.0 },
                            "frame": { "x": 500.0, "y": 220.0, "w": 200.0, "h": 150.0 }
                        }
                    ]
                }],
                "triggers": [show_layer_trigger("dlg")]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("valid course");
    let player = started(&course);
    let mut items = compose(&player);
    assert_eq!(scrim_indices(&items).len(), 1);

    // 1. prune_uncomposed clears hover, press, drag, value_drag and panel_drag pointing below scrim.
    let mut behind = PointerState {
        hovered: Some(Hit::Object("base_box".to_owned())),
        pressed: Some(Hit::Object("base_box".to_owned())),
        drag: Some(ItemDrag {
            item: "base_box".to_owned(),
            origin: Rect::from_min_size(Pos2::new(40.0, 40.0), vec2(100.0, 50.0)),
            press: Pos2::new(90.0, 65.0),
            current: Pos2::new(110.0, 65.0),
            is_draggable_object: true,
            targets: Vec::new(),
            bounds: None,
            over_target: None,
            scaled_pad: egui::Vec2::ZERO,
        }),
        value_drag: Some(ValueDrag {
            grab_offset: egui::Vec2::ZERO,
            object: "base_slider".to_owned(),
            last: 0.0,
        }),
        panel_drag: Some(PanelDrag {
            object: "base_panel".to_owned(),
            start_offset: 0.0,
            start: Pos2::new(100.0, 260.0),
            viewport: 150.0,
            content_height: 600.0,
            on_thumb: false,
            ratio: 1.0,
            moved: true,
        }),
        ..PointerState::new()
    };
    behind.prune_uncomposed(&items);
    assert_eq!(behind.hovered, None);
    assert_eq!(behind.pressed, None);
    assert_eq!(behind.drag, None);
    assert_eq!(behind.value_drag, None);
    assert_eq!(behind.panel_drag, None);

    // 2. prune_uncomposed preserves pointer state targeting items above the scrim.
    let mut above = PointerState {
        hovered: Some(Hit::Object("dlg_box".to_owned())),
        pressed: Some(Hit::Object("dlg_box".to_owned())),
        drag: Some(ItemDrag {
            item: "dlg_box".to_owned(),
            origin: Rect::from_min_size(Pos2::new(500.0, 40.0), vec2(100.0, 50.0)),
            press: Pos2::new(550.0, 65.0),
            current: Pos2::new(560.0, 65.0),
            is_draggable_object: true,
            targets: Vec::new(),
            bounds: None,
            over_target: None,
            scaled_pad: egui::Vec2::ZERO,
        }),
        value_drag: Some(ValueDrag {
            grab_offset: egui::Vec2::ZERO,
            object: "dlg_slider".to_owned(),
            last: 0.0,
        }),
        panel_drag: Some(PanelDrag {
            object: "dlg_panel".to_owned(),
            start_offset: 0.0,
            start: Pos2::new(550.0, 260.0),
            viewport: 150.0,
            content_height: 600.0,
            on_thumb: false,
            ratio: 1.0,
            moved: true,
        }),
        ..PointerState::new()
    };
    above.prune_uncomposed(&items);
    assert!(above.hovered.is_some());
    assert!(above.pressed.is_some());
    assert!(above.drag.is_some());
    assert!(above.value_drag.is_some());
    assert!(above.panel_drag.is_some());

    let t = SlideTransform::fit(
        Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0)),
        course.slide_size,
    )
    .expect("transform");

    // 3. Shrinking-state hover hold does not retain hover on an item behind the scrim.
    let base_idx = object_index(&items, "base_box");
    items[base_idx].anim.state_scale = 0.5;
    let mut shrink_hover = PointerState {
        hovered: Some(Hit::Object("base_box".to_owned())),
        ..PointerState::new()
    };
    let mut out = Vec::new();
    shrink_hover.handle_event(
        &Event::PointerMoved(items[base_idx].rect.center()),
        &t,
        &items,
        &|_| false,
        &mut out,
    );
    assert_eq!(
        shrink_hover.hovered, None,
        "shrinking item behind scrim drops hover"
    );
    assert!(
        !out.iter()
            .any(|input| matches!(input, Input::HoverStart { .. })),
        "no HoverStart behind scrim: {out:?}"
    );

    // 4. Stale slider or panel drags behind the scrim emit no SetInputValue / PanelScrolled.
    let mut slider_state = PointerState {
        value_drag: Some(ValueDrag {
            grab_offset: egui::Vec2::ZERO,
            object: "base_slider".to_owned(),
            last: 0.0,
        }),
        ..PointerState::new()
    };
    let mut slider_out = Vec::new();
    slider_state.handle_event(
        &Event::PointerMoved(Pos2::new(200.0, 155.0)),
        &t,
        &items,
        &|_| false,
        &mut slider_out,
    );
    assert!(
        slider_out.is_empty(),
        "slider drag behind scrim must not emit SetInputValue: {slider_out:?}"
    );

    let mut panel_state = PointerState {
        panel_drag: Some(PanelDrag {
            object: "base_panel".to_owned(),
            start_offset: 0.0,
            start: Pos2::new(100.0, 260.0),
            viewport: 150.0,
            content_height: 600.0,
            on_thumb: false,
            ratio: 1.0,
            moved: true,
        }),
        ..PointerState::new()
    };
    let mut panel_out = Vec::new();
    panel_state.handle_event(
        &Event::PointerMoved(Pos2::new(100.0, 210.0)),
        &t,
        &items,
        &|_| false,
        &mut panel_out,
    );
    assert!(
        panel_out.is_empty(),
        "panel drag behind scrim must not emit PanelScrolled: {panel_out:?}"
    );

    // 5. Drag-drop release cannot snap to a drop target behind the scrim.
    let mut drop_state = PointerState {
        drag: Some(ItemDrag {
            item: "drag_card".to_owned(),
            origin: Rect::from_min_size(Pos2::new(500.0, 40.0), vec2(100.0, 50.0)),
            press: Pos2::new(550.0, 65.0),
            current: Pos2::new(90.0, 65.0),
            is_draggable_object: false,
            targets: vec!["base_box".to_owned()],
            bounds: None,
            over_target: None,
            scaled_pad: egui::Vec2::ZERO,
        }),
        drop_targets: vec!["base_box".to_owned()],
        ..PointerState::new()
    };
    let mut drop_out = Vec::new();
    drop_state.handle_event(
        &Event::PointerButton {
            pos: Pos2::new(90.0, 65.0),
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
        &t,
        &items,
        &|_| false,
        &mut drop_out,
    );
    assert!(
        matches!(
            drop_out.as_slice(),
            [Input::DragDropped { target: None, .. }]
        ),
        "drop target behind scrim must not match: {drop_out:?}"
    );
}

#[test]
fn m97_t1_authoring_dialog_scrim_respects_theme_override() {
    let mut course = course(json!([{
        "id": "s1",
        "title": "One",
        "duration_ms": 10000,
        "objects": [shape("base_obj", 10.0, 10.0, "#111111")],
        "layers": [{
            "id": "dlg",
            "name": "Dialog",
            "presentation": "dialog",
            "objects": [shape("dlg_obj", 400.0, 10.0, "#333333")]
        }]
    }]));
    course.theme.player.mode = ChromeMode::Light;
    let mut dark_theme = Theme::default();
    dark_theme.player.mode = ChromeMode::Dark;

    let slide = &course.scenes[0].slides[0];
    let items = compose_authoring_layers_with_override(
        &course,
        slide,
        Some("dlg"),
        &[],
        false,
        true,
        &AuthoringPreviewOverride {
            theme: Some(&dark_theme),
            ..AuthoringPreviewOverride::default()
        },
    );
    let scrims = scrim_indices(&items);
    assert_eq!(scrims.len(), 1);
    assert_eq!(
        items[scrims[0]].visual,
        Visual::DialogScrim {
            color: dialog_scrim_color(&dark_theme.player)
        }
    );
    assert_ne!(
        dialog_scrim_color(&dark_theme.player),
        dialog_scrim_color(&course.theme.player)
    );
}

#[test]
fn drag_over_target_skips_items_behind_dialog_scrim() {
    let course = ordered_course();
    let mut player = started(&course);
    player.handle(&Input::Click {
        object: "open".into(),
    });
    let items = compose(&player);
    let t = SlideTransform::fit(
        Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0)),
        course.slide_size,
    )
    .unwrap();
    let press = Pos2::new(700.0, 35.0);
    let mut pointer = PointerState {
        drag: Some(ItemDrag {
            item: "item".into(),
            origin: Rect::from_center_size(press, vec2(20.0, 20.0)),
            press,
            current: press,
            is_draggable_object: true,
            targets: vec!["base".into(), "lower_obj".into(), "top_obj".into()],
            bounds: None,
            over_target: None,
            scaled_pad: egui::Vec2::ZERO,
        }),
        ..PointerState::new()
    };
    let mut out = Vec::new();
    for id in ["base", "lower_obj", "top_obj"] {
        let centre = items[object_index(&items, id)].rect.center();
        pointer.handle_event(
            &Event::PointerMoved(centre),
            &t,
            &items,
            &|_| false,
            &mut out,
        );
    }
    assert_eq!(
        out,
        [Input::DragOver {
            item: "item".into(),
            target: Some("top_obj".into())
        }]
    );
}
