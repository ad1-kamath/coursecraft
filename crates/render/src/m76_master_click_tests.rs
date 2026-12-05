//! M76: a playing master object is a base-layer object of each slide using the master,
//! so it takes clicks and a `hide_base_objects` layer hides it; static master objects
//! keep drawing under such a layer.

use coursecraft_course::Course;
use coursecraft_logic::{Effect, Input, Player};
use egui::pos2;

use crate::compose::{Hit, compose};
use crate::view::hit_test;

fn course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m76-master-click",
        "title": "Master click",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1",
            "title": "Master",
            "duration_ms": 5000,
            "objects": [
                { "id": "logo", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                  "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 40.0 } },
                { "id": "next_btn", "kind": { "type": "button", "label": "Next" },
                  "frame": { "x": 1100.0, "y": 640.0, "w": 120.0, "h": 50.0 } }
            ],
            "triggers": [
                { "when": { "event": "click", "object": "next_btn" },
                  "action": { "action": "jump_to_slide", "target": "next" } }
            ]
        }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [
                { "id": "s1", "title": "One", "duration_ms": 5000, "master": "m1", "objects": [] },
                {
                    "id": "s2", "title": "Two", "duration_ms": 5000, "master": "m1", "objects": [],
                    "layers": [{
                        "id": "cover", "name": "Cover", "duration_ms": 5000,
                        "hide_base_objects": true,
                        "objects": [
                            { "id": "cover_text", "kind": { "type": "text", "text": "Cover" },
                              "frame": { "x": 400.0, "y": 300.0, "w": 400.0, "h": 60.0 } }
                        ]
                    }],
                    "triggers": [
                        { "when": { "event": "timeline_starts" },
                          "action": { "action": "show_layer", "layer": "cover" } }
                    ]
                }
            ]
        }]
    });
    Course::from_json(&json.to_string()).expect("course json")
}

fn has_logo(items: &[crate::compose::DrawItem]) -> bool {
    items
        .iter()
        .any(|it| it.hit == Hit::None && it.rect.min == pos2(10.0, 10.0))
}

#[test]
fn m76_master_button_is_clickable_and_hidden_by_hide_base_layer() {
    let c = course();
    let play = c.for_play();
    let mut p = Player::new(&play).expect("player");
    p.handle(&Input::Start);

    let items = compose(&p);
    assert_eq!(
        hit_test(&items, pos2(1160.0, 665.0)),
        Some(Hit::Object("next_btn".into())),
        "the master button takes clicks on a slide using the master"
    );
    assert!(has_logo(&items), "the static master object draws");

    let fx = p.handle(&Input::Click {
        object: "next_btn".into(),
    });
    assert!(fx.contains(&Effect::SlideEntered { slide: "s2".into() }));

    // s2 shows a `hide_base_objects` layer: the master button goes, the static logo stays.
    let items = compose(&p);
    assert!(
        !items
            .iter()
            .any(|it| it.hit == Hit::Object("next_btn".into())),
        "a hide_base_objects layer hides the playing master object"
    );
    assert_ne!(
        hit_test(&items, pos2(1160.0, 665.0)),
        Some(Hit::Object("next_btn".into()))
    );
    assert!(has_logo(&items), "a static master object still draws");
}
