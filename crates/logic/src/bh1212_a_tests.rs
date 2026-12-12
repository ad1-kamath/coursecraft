//! Bug hunt Part A (States, Layers, Gradients) — player runtime proofs.

use crate::{Effect, Input, MediaOp, Player};
use coursecraft_course::{Course, Value};
use serde_json::json;

fn load_player(raw: serde_json::Value) -> (Course, Vec<Effect>) {
    let course = Course::from_json(&raw.to_string()).expect("valid JSON");
    assert!(
        course
            .validate()
            .iter()
            .all(|i| i.severity != coursecraft_course::Severity::Error),
        "course must validate cleanly: {:?}",
        course.validate()
    );
    (course, Vec::new())
}

#[test]
#[ignore = "BH-A8: disabled objects still fire HoverStart and HoverEnd triggers"]
fn disabled_object_still_fires_hover_start_and_hover_end_triggers() {
    let (course, _) = load_player(json!({
        "schema_version": 1,
        "id": "c1",
        "title": "Disabled hover",
        "variables": [{ "name": "hovered", "value": 0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "btn1",
                    "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 48.0 },
                    "kind": { "type": "button", "label": "Locked" },
                    "initial_state": "disabled",
                    "states": [{ "name": "disabled", "fill": "#888888" }]
                }],
                "triggers": [
                    {
                        "when": { "event": "hover_start", "object": "btn1" },
                        "action": { "action": "set_variable", "variable": "hovered", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "hover_end", "object": "btn1" },
                        "action": { "action": "set_variable", "variable": "hovered", "op": "add", "value": 10 }
                    }
                ]
            }]
        }]
    }));
    let mut p = Player::new(&course).expect("player");
    let _ = p.handle(&Input::Start);
    let _ = p.handle(&Input::HoverStart {
        object: "btn1".to_owned(),
    });
    let _ = p.handle(&Input::HoverEnd {
        object: "btn1".to_owned(),
    });
    assert_eq!(
        p.variable("hovered"),
        Some(&Value::Number(0.0)),
        "disabled object should swallow hover_start and hover_end just like clicks"
    );
}

#[test]
#[ignore = "BH-A9: visible prevent_base_clicks modal layer still fires base HoverStart triggers"]
fn prevent_base_clicks_modal_layer_still_allows_base_hover_triggers() {
    let (course, _) = load_player(json!({
        "schema_version": 1,
        "id": "c1",
        "title": "Modal hover",
        "variables": [{ "name": "hovered", "value": 0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "base_btn",
                    "frame": { "x": 100.0, "y": 100.0, "w": 160.0, "h": 48.0 },
                    "kind": { "type": "button", "label": "Base" }
                }],
                "triggers": [
                    {
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "show_layer", "layer": "modal" }
                    },
                    {
                        "when": { "event": "hover_start", "object": "base_btn" },
                        "action": { "action": "set_variable", "variable": "hovered", "op": "add", "value": 1 }
                    }
                ],
                "layers": [{
                    "id": "modal",
                    "name": "Modal",
                    "prevent_base_clicks": true,
                    "objects": []
                }]
            }]
        }]
    }));
    let mut p = Player::new(&course).expect("player");
    let _ = p.handle(&Input::Start);
    assert_eq!(p.state().visible_layers, vec!["modal".to_owned()]);
    let _ = p.handle(&Input::HoverStart {
        object: "base_btn".to_owned(),
    });
    assert_eq!(
        p.variable("hovered"),
        Some(&Value::Number(0.0)),
        "a visible prevent_base_clicks modal layer should block base hover triggers too"
    );
}

#[test]
#[ignore = "BH-A11: duration_ms=0 layer with hide_when_timeline_ends=true never hides"]
fn zero_duration_layer_with_hide_when_timeline_ends_never_hides() {
    let (course, _) = load_player(json!({
        "schema_version": 1,
        "id": "c1",
        "title": "Zero duration layer",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "show_layer", "layer": "flash" }
                }],
                "layers": [{
                    "id": "flash",
                    "name": "Flash",
                    "duration_ms": 0,
                    "hide_when_timeline_ends": true,
                    "objects": []
                }]
            }]
        }]
    }));
    let mut p = Player::new(&course).expect("player");
    let _ = p.handle(&Input::Start);
    let _ = p.handle(&Input::Tick { ms: 500 });
    assert!(
        p.state().visible_layers.is_empty(),
        "a 0ms layer with hide_when_timeline_ends=true should hide once its timeline ends, still visible: {:?}",
        p.state().visible_layers
    );
}

#[test]
#[ignore = "BH-A10: re-showing a revisit:resume layer mid-timeline never resumes its autoplaying media"]
fn resumed_layer_does_not_resume_its_autoplaying_media() {
    let (course, _) = load_player(json!({
        "schema_version": 1,
        "id": "c1",
        "title": "Resumed layer media",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "show_btn",
                        "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 },
                        "kind": { "type": "button", "label": "Show" }
                    },
                    {
                        "id": "hide_btn",
                        "frame": { "x": 100.0, "y": 10.0, "w": 80.0, "h": 40.0 },
                        "kind": { "type": "button", "label": "Hide" }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "show_btn" },
                        "action": { "action": "show_layer", "layer": "l1" }
                    },
                    {
                        "when": { "event": "click", "object": "hide_btn" },
                        "action": { "action": "hide_layer", "layer": "l1" }
                    }
                ],
                "layers": [{
                    "id": "l1",
                    "name": "Audio Layer",
                    "duration_ms": 5000,
                    "revisit": "resume",
                    "objects": [{
                        "id": "aud1",
                        "frame": { "x": 200.0, "y": 200.0, "w": 40.0, "h": 40.0 },
                        "kind": { "type": "audio", "src": "voice.mp3", "autoplay": true }
                    }]
                }]
            }]
        }]
    }));
    let mut p = Player::new(&course).expect("player");
    let _ = p.handle(&Input::Start);
    let show1 = p.handle(&Input::Click {
        object: "show_btn".to_owned(),
    });
    assert!(show1.iter().any(|e| matches!(
        e,
        Effect::Media {
            object,
            op: MediaOp::Play
        } if object == "aud1"
    )));
    let _ = p.handle(&Input::Tick { ms: 1000 });
    let hide = p.handle(&Input::Click {
        object: "hide_btn".to_owned(),
    });
    assert!(hide.iter().any(|e| matches!(
        e,
        Effect::Media {
            object,
            op: MediaOp::Stop
        } if object == "aud1"
    )));
    // Re-show the resumed layer (clock is at 1000ms of 5000ms).
    let show2 = p.handle(&Input::Click {
        object: "show_btn".to_owned(),
    });
    assert!(
        p.is_media_playing("aud1")
            || show2.iter().any(|e| matches!(
                e,
                Effect::Media {
                    object,
                    op: MediaOp::Play
                } if object == "aud1"
            )),
        "re-showing a revisit:resume layer mid-timeline should resume its media, effects={show2:?}"
    );
}

#[test]
fn layers_showing_self_and_each_other_terminate_safely() {
    let (course, _) = load_player(json!({
        "schema_version": 1,
        "id": "c1",
        "title": "Layer loops",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "btn",
                    "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 },
                    "kind": { "type": "button", "label": "Go" }
                }],
                "triggers": [{
                    "when": { "event": "click", "object": "btn" },
                    "action": { "action": "show_layer", "layer": "a" }
                }],
                "layers": [
                    {
                        "id": "a",
                        "name": "A",
                        "hide_other_layers": true,
                        "triggers": [
                            {
                                "when": { "event": "timeline_starts", "layer": "a" },
                                "action": { "action": "show_layer", "layer": "a" }
                            },
                            {
                                "when": { "event": "timeline_starts", "layer": "a" },
                                "action": { "action": "show_layer", "layer": "b" }
                            }
                        ]
                    },
                    {
                        "id": "b",
                        "name": "B",
                        "hide_other_layers": true,
                        "triggers": [{
                            "when": { "event": "timeline_starts", "layer": "b" },
                            "action": { "action": "show_layer", "layer": "a" }
                        }]
                    }
                ]
            }]
        }]
    }));
    let mut p = Player::new(&course).expect("player");
    let _ = p.handle(&Input::Start);
    let fx = p.handle(&Input::Click {
        object: "btn".to_owned(),
    });
    assert!(
        fx.iter().any(|e| matches!(e, Effect::Warning { .. })),
        "mutual layer loop must stop with a warning instead of hanging"
    );
}
