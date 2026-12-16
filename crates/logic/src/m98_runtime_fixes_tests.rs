//! M98 runtime fixes (M20, M21, L11, M22, L12).

use coursecraft_course::{Course, Value};
use serde_json::json;

use crate::{Effect, Input, Player};

#[test]
fn m98_m20_freeform_snap_uses_resting_target_center_after_drag_over_shrinks() {
    let raw = json!({
        "schema_version": 1,
        "id": "m98-m20",
        "title": "M20",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "item1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                        "frame": { "x": 20, "y": 20, "w": 60, "h": 40 },
                        "drag": { "targets": ["t1"], "snap": true, "return_on_miss": true }
                    },
                    {
                        "id": "t1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#DDDDDD" },
                        "frame": { "x": 200, "y": 20, "w": 120, "h": 80 },
                        "states": [
                            { "name": "drag_over", "frame": { "x": 150, "y": 0, "w": 300, "h": 300 } }
                        ]
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("valid course");
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    player.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t1".into()),
    });
    // Drop at (300, 130) -> item1 centre (330, 150), inside drag_over (150, 0, 300, 300).
    let effects = player.handle(&Input::ObjectDropped {
        object: "item1".into(),
        x: 300.0,
        y: 130.0,
    });
    assert!(
        effects.contains(&Effect::ObjectDropped {
            object: "item1".into(),
            target: "t1".into(),
        }),
        "expected drop hit on t1, got {effects:?}"
    );
    let bounds = player.object_current_bounds("item1").expect("bounds");
    let cx = bounds.x + bounds.w * 0.5;
    let cy = bounds.y + bounds.h * 0.5;
    assert!((cx - 260.0).abs() < 0.01, "expected cx 260.0, got {cx}");
    assert!((cy - 60.0).abs() < 0.01, "expected cy 60.0, got {cy}");
}

#[test]
fn m98_m21_freeform_drop_hits_target_grown_by_drag_over_state_scale() {
    let raw = json!({
        "schema_version": 1,
        "id": "m98-m21",
        "title": "M21",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "item1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                        "frame": { "x": 20, "y": 20, "w": 60, "h": 40 },
                        "drag": { "targets": ["t1"], "snap": true, "return_on_miss": true }
                    },
                    {
                        "id": "t1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#DDDDDD" },
                        "frame": { "x": 200, "y": 20, "w": 120, "h": 80 },
                        "states": [
                            { "name": "drag_over", "scale": 3.0 }
                        ]
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("valid course");
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    player.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t1".into()),
    });
    // t1 scaled 3x about centre (260, 60) -> (80, -60, 360, 240).
    // Item centre (330, 150) is outside unscaled (200..320, 20..100) but inside scaled!
    let effects = player.handle(&Input::ObjectDropped {
        object: "item1".into(),
        x: 300.0,
        y: 130.0,
    });
    assert!(
        effects.contains(&Effect::ObjectDropped {
            object: "item1".into(),
            target: "t1".into(),
        }),
        "expected drop hit on scaled t1, got {effects:?}"
    );
}

#[test]
fn m98_l11_freeform_drop_clamps_state_scaled_draggable_inside_slide() {
    let raw = json!({
        "schema_version": 1,
        "id": "m98-l11",
        "title": "L11",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "item1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                        "frame": { "x": 100, "y": 100, "w": 60, "h": 40 },
                        "states": [
                            { "name": "selected", "scale": 2.0 }
                        ],
                        "drag": { "targets": [], "snap": false, "return_on_miss": false }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("valid course");
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    // Click to toggle built-in selected state (scale 2.0 -> 120x80 visible).
    player.handle(&Input::Click {
        object: "item1".into(),
    });
    assert_eq!(player.object_state("item1"), Some("selected"));

    player.handle(&Input::ObjectDropped {
        object: "item1".into(),
        x: 1270.0,
        y: 700.0,
    });
    let vis = player.object_scaled_bounds("item1").expect("scaled bounds");
    assert!(vis.x >= 0.0, "left {} < 0", vis.x);
    assert!(vis.y >= 0.0, "top {} < 0", vis.y);
    assert!(
        (vis.x + vis.w - 1280.0).abs() < 0.01,
        "expected right clamped to 1280.0, got {}",
        vis.x + vis.w
    );
    assert!(
        (vis.y + vis.h - 720.0).abs() < 0.01,
        "expected bottom clamped to 720.0, got {}",
        vis.y + vis.h
    );
}

#[test]
fn m98_l11_huge_frame_with_state_scale_stays_finite() {
    let raw = json!({
        "schema_version": 1,
        "id": "m98-l11-huge",
        "title": "L11 Huge",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "huge",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 1e38, "h": 40.0 },
                        "initial_state": "selected",
                        "states": [
                            { "name": "selected", "scale": 5.0 }
                        ],
                        "drag": { "targets": [], "snap": false, "return_on_miss": false }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("valid json");
    let mut player = Player::new_unvalidated(&course);
    player.handle(&Input::Start);

    let bounds = player.object_scaled_bounds("huge").expect("scaled bounds");
    assert!(
        bounds.x.is_finite()
            && bounds.y.is_finite()
            && bounds.w.is_finite()
            && bounds.h.is_finite(),
        "object_scaled_bounds returned non-finite rect: {bounds:?}"
    );

    let effects = player.handle(&Input::ObjectDropped {
        object: "huge".into(),
        x: 100.0,
        y: 100.0,
    });
    for effect in &effects {
        if let Effect::ObjectMoved { object, offset } = effect
            && object == "huge"
        {
            assert!(
                offset.0.is_finite() && offset.1.is_finite(),
                "ObjectMoved emitted non-finite offset: {offset:?}"
            );
        }
    }
    let after = player.object_scaled_bounds("huge").expect("scaled bounds");
    assert!(
        after.x.is_finite() && after.y.is_finite() && after.w.is_finite() && after.h.is_finite(),
        "object_scaled_bounds after drop returned non-finite rect: {after:?}"
    );
}

#[test]
fn m98_m22_paused_dialog_tick_does_not_count_time_spent() {
    let raw = json!({
        "schema_version": 1,
        "id": "m98-m22",
        "title": "M22",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "open_dlg",
                        "kind": { "type": "button", "label": "Open" },
                        "frame": { "x": 20, "y": 20, "w": 100, "h": 40 }
                    }
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Dialog",
                    "presentation": "dialog",
                    "objects": []
                }],
                "triggers": [{
                    "when": { "event": "click", "object": "open_dlg" },
                    "action": { "action": "show_layer", "layer": "dlg" }
                }]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("valid course");
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 1000 });
    assert_eq!(
        player.value("Course.TimeSpentMs"),
        Some(Value::Number(1000.0))
    );
    assert_eq!(
        player.value("Slide.TimeSpentMs"),
        Some(Value::Number(1000.0))
    );

    player.handle(&Input::PlayerPause);
    player.handle(&Input::Click {
        object: "open_dlg".into(),
    });
    assert!(player.dialog_layer_open());

    player.handle(&Input::Tick { ms: 5000 });
    assert_eq!(
        player.value("Course.TimeSpentMs"),
        Some(Value::Number(1000.0))
    );
    assert_eq!(
        player.value("Slide.TimeSpentMs"),
        Some(Value::Number(1000.0))
    );
}

#[test]
fn m98_l12_paused_dialog_tick_does_not_start_base_autostart_timer() {
    let raw = json!({
        "schema_version": 1,
        "id": "m98-l12",
        "title": "L12",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "btimer",
                        "kind": { "type": "timer", "duration_ms": 5000, "autostart": true },
                        "frame": { "x": 20, "y": 20, "w": 100, "h": 40 }
                    },
                    {
                        "id": "open_dlg",
                        "kind": { "type": "button", "label": "Open" },
                        "frame": { "x": 20, "y": 80, "w": 100, "h": 40 }
                    }
                ],
                "layers": [{
                    "id": "dlg",
                    "name": "Dialog",
                    "presentation": "dialog",
                    "objects": [
                        {
                            "id": "dtimer",
                            "kind": { "type": "timer", "duration_ms": 5000, "autostart": true },
                            "frame": { "x": 200, "y": 20, "w": 100, "h": 40 }
                        }
                    ]
                }],
                "triggers": [{
                    "when": { "event": "click", "object": "open_dlg" },
                    "action": { "action": "show_layer", "layer": "dlg" }
                }]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("valid course");
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::PlayerPause);
    player.handle(&Input::Click {
        object: "open_dlg".into(),
    });
    assert!(player.dialog_layer_open());

    let effects = player.handle(&Input::Tick { ms: 100 });
    assert!(
        !effects.contains(&Effect::TimerStarted {
            timer: "btimer".into()
        }),
        "base autostart timer should not start during paused dialog tick: {effects:?}"
    );
    assert!(
        effects.contains(&Effect::TimerStarted {
            timer: "dtimer".into()
        }),
        "dialog autostart timer should start during paused dialog tick: {effects:?}"
    );
}

#[test]
fn m98_l12_paused_base_timeline_does_not_start_autostart_timer() {
    let raw = json!({
        "schema_version": 1,
        "id": "m98-l12-paused-timeline",
        "title": "L12 Paused Timeline",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "btimer",
                        "kind": { "type": "timer", "duration_ms": 5000, "autostart": true },
                        "frame": { "x": 20, "y": 20, "w": 100, "h": 40 }
                    },
                    {
                        "id": "resume_btn",
                        "kind": { "type": "button", "label": "Resume" },
                        "frame": { "x": 20, "y": 80, "w": 100, "h": 40 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "click", "object": "resume_btn" },
                        "action": { "action": "resume_timeline" }
                    }
                ]
            }]
        }]
    });
    let course = Course::from_json(&raw.to_string()).expect("valid course");
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    // Base timeline was paused at t=0 by timeline_starts; ticking must not start btimer.
    let effects = player.handle(&Input::Tick { ms: 100 });
    assert!(
        !effects.contains(&Effect::TimerStarted {
            timer: "btimer".into()
        }),
        "autostart timer should not start while owning timeline is paused: {effects:?}"
    );

    // Resuming the timeline and ticking starts btimer.
    player.handle(&Input::Click {
        object: "resume_btn".into(),
    });
    let effects = player.handle(&Input::Tick { ms: 100 });
    assert!(
        effects.contains(&Effect::TimerStarted {
            timer: "btimer".into()
        }),
        "autostart timer should start once owning timeline resumes and advances: {effects:?}"
    );
}
