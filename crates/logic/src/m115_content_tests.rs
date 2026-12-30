//! M115: one Submit button for a question.

#![allow(clippy::unwrap_used)]

use coursecraft_course::Course;
use serde_json::{Value as Json, json};

use crate::{Input, Player};

fn quiz(triggers: Json) -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "C",
            "player": { "show_submit": true },
            "scenes": [{ "id": "scene1", "title": "S", "slides": [
                { "id": "q", "title": "Q",
                  "objects": [{ "id": "send", "kind": { "type": "button", "label": "Submit" },
                                "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } }],
                  "question": { "kind": "true_false", "prompt": "Yes?", "choices": [
                      { "id": "t", "text": "True", "correct": true },
                      { "id": "f", "text": "False" } ] },
                  "triggers": triggers },
                { "id": "end", "title": "End" }
            ] }]
        })
        .to_string(),
    )
    .unwrap()
}

fn bar_has_submit(course: &Course) -> bool {
    let mut player = Player::new(course).unwrap();
    player.handle(&Input::Start);
    let settings = player.effective_player();
    assert!(!settings.show_nav, "the question still holds Next");
    settings.show_submit
}

#[test]
fn the_bar_adds_no_second_submit() {
    let own = json!({ "when": { "event": "click", "object": "send" },
                      "action": { "action": "submit_question" } });
    assert!(bar_has_submit(&quiz(json!([]))));
    assert!(!bar_has_submit(&quiz(json!([own.clone()]))));
    let mut off = own.clone();
    off["disabled"] = json!(true);
    assert!(bar_has_submit(&quiz(json!([off]))));
    // Only the bar's button runs what waits for `submit`.
    let work = json!({ "when": { "event": "submit" }, "action": { "action": "exit_course" } });
    assert!(bar_has_submit(&quiz(json!([own, work]))));
}
