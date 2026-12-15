//! M94 T3: DoubleClick and ClickOutside runtime tests in `coursecraft-logic`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Course, Value};
use serde_json::json;

use crate::{DOUBLE_CLICK_MAX_DISTANCE_PX, DOUBLE_CLICK_MS, DoubleClickTracker, Input, Player};

fn course_from(raw: serde_json::Value) -> Course {
    serde_json::from_value(raw).expect("valid course")
}

#[test]
fn m94_t3_double_click_tracker_timing_and_distance_bounds() {
    let mut tracker = DoubleClickTracker::default();

    // <= 500 ms and <= 8 px fires.
    assert!(!tracker.record_click("a", 100.0, 100.0, 1000));
    assert!(tracker.record_click(
        "a",
        100.0 + DOUBLE_CLICK_MAX_DISTANCE_PX,
        100.0,
        1000 + DOUBLE_CLICK_MS
    ));

    // 3rd rapid click starts a fresh pair (does not re-fire immediately).
    assert!(!tracker.record_click("a", 100.0, 100.0, 1000 + DOUBLE_CLICK_MS + 50));

    // 501 ms misses, and becomes the new first click.
    assert!(!tracker.record_click("a", 100.0, 100.0, 1000 + DOUBLE_CLICK_MS + 50 + 501));
    // Now 100 ms later fires!
    assert!(tracker.record_click("a", 100.0, 100.0, 1000 + DOUBLE_CLICK_MS + 50 + 501 + 100));

    // 8.1 px misses.
    assert!(!tracker.record_click("a", 10.0, 10.0, 3000));
    assert!(!tracker.record_click("a", 18.1, 10.0, 3100));

    // Different object misses.
    assert!(!tracker.record_click("b", 18.1, 10.0, 3150));

    // Non-finite coordinates reset safely without firing.
    assert!(!tracker.record_click("b", f32::NAN, 10.0, 3200));
    assert!(!tracker.record_click("b", 18.1, 10.0, 3250));
}

#[test]
fn m94_t3_double_click_fires_and_respects_disabled_hidden_and_groups() {
    let course = course_from(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-dc",
        "title": "DoubleClick",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "hits", "value": 0 },
            { "name": "group_hits", "value": 0 },
            { "name": "member_hits", "value": 0 }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "btn",
                        "kind": { "type": "button", "label": "Btn" },
                        "frame": { "x": 40, "y": 40, "w": 120, "h": 48 }
                    },
                    {
                        "id": "btn_disabled",
                        "kind": { "type": "button", "label": "Disabled" },
                        "frame": { "x": 40, "y": 100, "w": 120, "h": 48 },
                        "states": [{ "name": "disabled" }],
                        "initial_state": "disabled"
                    },
                    {
                        "id": "btn_hidden",
                        "kind": { "type": "button", "label": "Hidden" },
                        "frame": { "x": 40, "y": 160, "w": 120, "h": 48 },
                        "initial_state": "hidden"
                    },
                    {
                        "id": "m1",
                        "group": "g1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 300, "y": 40, "w": 100, "h": 60 }
                    },
                    {
                        "id": "m2",
                        "group": "g1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 400, "y": 40, "w": 100, "h": 60 }
                    }
                ],
                "groups": [
                    { "id": "g1", "name": "Group 1", "interactive": true }
                ],
                "triggers": [
                    {
                        "when": { "event": "double_click", "object": "btn" },
                        "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "double_click", "object": "btn_disabled" },
                        "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 10 }
                    },
                    {
                        "when": { "event": "double_click", "object": "btn_hidden" },
                        "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 100 }
                    },
                    {
                        "when": { "event": "double_click", "object": "g1" },
                        "action": { "action": "set_variable", "variable": "group_hits", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "double_click", "object": "m1" },
                        "action": { "action": "set_variable", "variable": "member_hits", "op": "add", "value": 1 }
                    }
                ]
            }]
        }]
    }));

    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    assert!(player.has_double_click_triggers());

    player.handle(&Input::DoubleClick {
        object: "btn".to_owned(),
    });
    assert_eq!(
        player.state().variables.get("hits"),
        Some(&Value::Number(1.0))
    );

    // Disabled and hidden do not fire.
    player.handle(&Input::DoubleClick {
        object: "btn_disabled".to_owned(),
    });
    player.handle(&Input::DoubleClick {
        object: "btn_hidden".to_owned(),
    });
    assert_eq!(
        player.state().variables.get("hits"),
        Some(&Value::Number(1.0))
    );

    // Interactive group: double-clicking member fires group and that member.
    player.handle(&Input::DoubleClick {
        object: "m1".to_owned(),
    });
    assert_eq!(
        player.state().variables.get("group_hits"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        player.state().variables.get("member_hits"),
        Some(&Value::Number(1.0))
    );
}

#[test]
fn m94_t3_click_outside_fires_on_background_and_other_object_not_self_or_group_child() {
    let course = course_from(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-co",
        "title": "ClickOutside",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "panel_outside", "value": 0 },
            { "name": "group_outside", "value": 0 }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "panel",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 40, "y": 40, "w": 200, "h": 150 }
                    },
                    {
                        "id": "other",
                        "kind": { "type": "button", "label": "Other" },
                        "frame": { "x": 300, "y": 40, "w": 120, "h": 48 }
                    },
                    {
                        "id": "g_child",
                        "group": "g_box",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 500, "y": 40, "w": 120, "h": 80 }
                    }
                ],
                "groups": [
                    { "id": "g_box", "name": "Group Box", "interactive": true }
                ],
                "triggers": [
                    {
                        "when": { "event": "click_outside", "object": "panel" },
                        "action": { "action": "set_variable", "variable": "panel_outside", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "click_outside", "object": "g_box" },
                        "action": { "action": "set_variable", "variable": "group_outside", "op": "add", "value": 1 }
                    }
                ]
            }]
        }]
    }));

    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    assert!(player.has_click_outside_triggers());

    // Clicking panel itself does not fire panel's ClickOutside, but DOES fire g_box's.
    player.handle(&Input::Click {
        object: "panel".to_owned(),
    });
    assert_eq!(
        player.state().variables.get("panel_outside"),
        Some(&Value::Number(0.0))
    );
    assert_eq!(
        player.state().variables.get("group_outside"),
        Some(&Value::Number(1.0))
    );

    // Clicking g_child does not fire g_box's ClickOutside, but DOES fire panel's.
    player.handle(&Input::Click {
        object: "g_child".to_owned(),
    });
    assert_eq!(
        player.state().variables.get("panel_outside"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        player.state().variables.get("group_outside"),
        Some(&Value::Number(1.0))
    );

    // Clicking empty slide background fires both.
    player.handle(&Input::SlideBackgroundClick);
    assert_eq!(
        player.state().variables.get("panel_outside"),
        Some(&Value::Number(2.0))
    );
    assert_eq!(
        player.state().variables.get("group_outside"),
        Some(&Value::Number(2.0))
    );

    // Clicking another object fires both.
    player.handle(&Input::Click {
        object: "other".to_owned(),
    });
    assert_eq!(
        player.state().variables.get("panel_outside"),
        Some(&Value::Number(3.0))
    );
    assert_eq!(
        player.state().variables.get("group_outside"),
        Some(&Value::Number(3.0))
    );
}

#[test]
fn m94_t3_click_outside_ignores_hidden_or_off_timeline_object() {
    let course = course_from(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-co-live",
        "title": "ClickOutside Live",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "hidden_hits", "value": 0 },
            { "name": "timed_hits", "value": 0 }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "hidden_box",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 40, "y": 40, "w": 100, "h": 80 },
                        "initial_state": "hidden"
                    },
                    {
                        "id": "timed_box",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                        "frame": { "x": 200, "y": 40, "w": 100, "h": 80 },
                        "timing": { "start_ms": 1000, "end_ms": 3000 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "click_outside", "object": "hidden_box" },
                        "action": { "action": "set_variable", "variable": "hidden_hits", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "click_outside", "object": "timed_box" },
                        "action": { "action": "set_variable", "variable": "timed_hits", "op": "add", "value": 1 }
                    }
                ]
            }]
        }]
    }));

    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);

    // At t=0: hidden_box is hidden, timed_box is not in timing window yet.
    player.handle(&Input::SlideBackgroundClick);
    assert_eq!(
        player.state().variables.get("hidden_hits"),
        Some(&Value::Number(0.0))
    );
    assert_eq!(
        player.state().variables.get("timed_hits"),
        Some(&Value::Number(0.0))
    );

    // Advance to t=1500ms: timed_box is now live.
    player.handle(&Input::Tick { ms: 1500 });
    player.handle(&Input::SlideBackgroundClick);
    assert_eq!(
        player.state().variables.get("hidden_hits"),
        Some(&Value::Number(0.0))
    );
    assert_eq!(
        player.state().variables.get("timed_hits"),
        Some(&Value::Number(1.0))
    );

    // Advance past t=3000ms: timed_box is off timeline again.
    player.handle(&Input::Tick { ms: 2000 });
    player.handle(&Input::SlideBackgroundClick);
    assert_eq!(
        player.state().variables.get("timed_hits"),
        Some(&Value::Number(1.0))
    );
}

#[test]
fn m94_t3_click_outside_on_dialog_scrim_fires_only_for_dialog_layer_objects() {
    let course = course_from(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-co-dlg",
        "title": "ClickOutside Dialog",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "base_hits", "value": 0 },
            { "name": "dlg_hits", "value": 0 }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "base_panel",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 40, "y": 40, "w": 200, "h": 150 }
                    },
                    {
                        "id": "open_dlg",
                        "kind": { "type": "button", "label": "Open" },
                        "frame": { "x": 300, "y": 40, "w": 120, "h": 48 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "open_dlg" },
                        "action": { "action": "show_layer", "layer": "dlg" }
                    },
                    {
                        "when": { "event": "click_outside", "object": "base_panel" },
                        "action": { "action": "set_variable", "variable": "base_hits", "op": "add", "value": 1 }
                    }
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Dialog",
                    "presentation": "dialog",
                    "objects": [
                        {
                            "id": "dlg_card",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FFFFFF" },
                            "frame": { "x": 400, "y": 200, "w": 400, "h": 240 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click_outside", "object": "dlg_card" },
                            "action": { "action": "set_variable", "variable": "dlg_hits", "op": "add", "value": 1 }
                        },
                        {
                            "when": { "event": "click_outside", "object": "dlg_card" },
                            "action": { "action": "hide_layer", "layer": "dlg" }
                        }
                    ]
                }]
            }]
        }]
    }));

    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);

    // Open dialog layer.
    player.handle(&Input::Click {
        object: "open_dlg".to_owned(),
    });
    assert_eq!(player.active_dialog_layer_id(), Some("dlg"));
    // Opening dialog clicked `open_dlg` (outside `base_panel` before dialog was shown,
    // wait: `show_layer` ran during `Event::Click` on `open_dlg`, so `dlg` was ALREADY active
    // when `fire_click_outside` ran!). Thus `base_hits` is still 0.
    assert_eq!(
        player.state().variables.get("base_hits"),
        Some(&Value::Number(0.0))
    );

    // Clicking the scrim sends SlideBackgroundClick: only dlg_card's ClickOutside fires,
    // base_panel's ClickOutside does NOT fire.
    player.handle(&Input::SlideBackgroundClick);
    assert_eq!(
        player.state().variables.get("dlg_hits"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        player.state().variables.get("base_hits"),
        Some(&Value::Number(0.0))
    );
    assert_eq!(player.active_dialog_layer_id(), None);
}

#[test]
fn m94_t3_click_outside_fires_on_disabled_and_prevented_base_objects() {
    let course = course_from(json!({
        "schema_version": coursecraft_course::SCHEMA_VERSION,
        "id": "m94-t3-co-disabled-prevented",
        "title": "ClickOutside Disabled & Prevented",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "panel_outside", "value": 0 },
            { "name": "disabled_clicks", "value": 0 },
            { "name": "bg_clicks", "value": 0 },
            { "name": "popup_outside", "value": 0 }
        ],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "panel",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#225588" },
                        "frame": { "x": 40, "y": 40, "w": 200, "h": 150 }
                    },
                    {
                        "id": "btn_disabled",
                        "kind": { "type": "button", "label": "Disabled" },
                        "frame": { "x": 300, "y": 40, "w": 120, "h": 48 },
                        "states": [{ "name": "disabled" }],
                        "initial_state": "disabled"
                    },
                    {
                        "id": "bg",
                        "kind": { "type": "image", "src": "bg.png", "alt": "Background", "zoomable": true },
                        "frame": { "x": 500, "y": 40, "w": 200, "h": 150 }
                    },
                    {
                        "id": "open_modal",
                        "kind": { "type": "button", "label": "Open modal" },
                        "frame": { "x": 300, "y": 120, "w": 120, "h": 48 }
                    },
                    {
                        "id": "disabled_marker",
                        "kind": { "type": "marker", "title": "M", "body": "Info" },
                        "frame": { "x": 760, "y": 40, "w": 40, "h": 40 },
                        "states": [{ "name": "disabled" }],
                        "initial_state": "disabled"
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "click_outside", "object": "panel" },
                        "action": { "action": "set_variable", "variable": "panel_outside", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "click", "object": "btn_disabled" },
                        "action": { "action": "set_variable", "variable": "disabled_clicks", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "click", "object": "bg" },
                        "action": { "action": "set_variable", "variable": "bg_clicks", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "click", "object": "open_modal" },
                        "action": { "action": "show_layer", "layer": "modal" }
                    }
                ],
                "layers": [{
                    "id": "modal",
                    "name": "Modal overlay",
                    "presentation": "standard",
                    "prevent_base_clicks": true,
                    "objects": [{
                        "id": "popup",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FFFFFF" },
                        "frame": { "x": 400, "y": 240, "w": 360, "h": 200 }
                    }],
                    "triggers": [
                        {
                            "when": { "event": "click_outside", "object": "popup" },
                            "action": { "action": "set_variable", "variable": "popup_outside", "op": "add", "value": 1 }
                        },
                        {
                            "when": { "event": "click_outside", "object": "popup" },
                            "action": { "action": "hide_layer", "layer": "modal" }
                        }
                    ]
                }]
            }]
        }]
    }));

    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);

    // 1. Clicking a disabled object fires ClickOutside on live sibling `panel`,
    //    without firing `btn_disabled`'s own Click trigger.
    player.handle(&Input::Click {
        object: "btn_disabled".to_owned(),
    });
    assert_eq!(
        player.state().variables.get("disabled_clicks"),
        Some(&Value::Number(0.0))
    );
    assert_eq!(
        player.state().variables.get("panel_outside"),
        Some(&Value::Number(1.0))
    );

    // Disabled marker toggle also fires ClickOutside on `panel` without opening the marker.
    player.handle(&Input::MarkerToggled {
        object: "disabled_marker".to_owned(),
    });
    assert_eq!(player.state().marker_open, None);
    assert_eq!(
        player.state().variables.get("panel_outside"),
        Some(&Value::Number(2.0))
    );

    // 2. Show non-dialog modal layer (`prevent_base_clicks: true`), then click base object `bg`.
    //    `bg`'s Click and `panel`'s ClickOutside must stay blocked, `bg` must not open zoom,
    //    and `popup`'s ClickOutside must fire and hide `modal`.
    player.handle(&Input::Click {
        object: "open_modal".to_owned(),
    });
    assert!(player.state().visible_layers.iter().any(|l| l == "modal"));
    let panel_before = player.state().variables.get("panel_outside").cloned();

    player.handle(&Input::Click {
        object: "bg".to_owned(),
    });
    assert_eq!(
        player.state().variables.get("bg_clicks"),
        Some(&Value::Number(0.0))
    );
    assert_eq!(
        player.state().variables.get("panel_outside"),
        panel_before.as_ref()
    );
    assert_eq!(player.zoomed_object(), None);
    assert_eq!(
        player.state().variables.get("popup_outside"),
        Some(&Value::Number(1.0))
    );
    assert!(!player.state().visible_layers.iter().any(|l| l == "modal"));
}
