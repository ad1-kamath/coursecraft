//! M96 T7: automatic built-in states match by exact lowercase name.

use coursecraft_course::Course;
use serde_json::json;

use crate::{Input, Player};

fn course_with_state(state_name: &str) -> Course {
    let c = json!({
        "schema_version": 1,
        "id": "m96t7",
        "title": "T7",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "objects": [{
                    "id": "btn1",
                    "kind": { "type": "button", "label": "Go", "fill": "#2F6FEB" },
                    "frame": { "x": 10, "y": 10, "w": 120, "h": 40 },
                    "states": [{ "name": state_name, "fill": "#112233" }],
                    "initial_state": "normal"
                }]
            }]
        }]
    });
    Course::from_json(&c.to_string()).expect("valid course")
}

#[test]
fn m96_t7_builtin_state_matches_exact_name() {
    // 1. State named "selected" toggles automatically on click.
    let c_selected = course_with_state("selected");
    let mut p = Player::new(&c_selected).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.object_state("btn1"), Some("normal"));
    p.handle(&Input::Click {
        object: "btn1".into(),
    });
    assert_eq!(p.object_state("btn1"), Some("selected"));
    p.handle(&Input::Click {
        object: "btn1".into(),
    });
    assert_eq!(p.object_state("btn1"), Some("normal"));

    // 2. Renaming to "custom" stops the automatic click toggle.
    let c_custom = course_with_state("custom");
    let mut p_custom = Player::new(&c_custom).expect("player");
    p_custom.handle(&Input::Start);
    assert_eq!(p_custom.object_state("btn1"), Some("normal"));
    p_custom.handle(&Input::Click {
        object: "btn1".into(),
    });
    assert_eq!(p_custom.object_state("btn1"), Some("normal"));

    // 3. Renaming "custom" back to "selected" restores automatic toggling.
    let c_restored = course_with_state("selected");
    let mut p_restored = Player::new(&c_restored).expect("player");
    p_restored.handle(&Input::Start);
    p_restored.handle(&Input::Click {
        object: "btn1".into(),
    });
    assert_eq!(p_restored.object_state("btn1"), Some("selected"));
}
