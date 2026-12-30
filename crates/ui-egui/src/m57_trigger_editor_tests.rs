//! M57: the trigger editor reads, words and writes back the new variable operations,
//! conditions, events and actions.

use coursecraft_course::{Course, Trigger};
use serde_json::{Value as Json, json};

use crate::triggers::{TriggerFormState, describe_with_course};

pub(crate) fn course() -> Course {
    let frame = json!({ "x": 10.0, "y": 10.0, "w": 100.0, "h": 40.0 });
    let raw = json!({
        "schema_version": 1,
        "id": "m57",
        "title": "M57",
        "variables": [
            { "name": "score", "value": 5 },
            { "name": "word", "value": "a" }
        ],
        "resources": [
            { "id": "guide", "title": "Guide", "target": { "kind": "file", "src": "guide.pdf" } }
        ],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 5000,
                "cue_points": [{ "id": "q1", "name": "Chorus", "at_ms": 1500 }],
                "objects": [
                    { "id": "go", "name": "Go", "kind": { "type": "button", "label": "Go" }, "frame": frame },
                    { "id": "level", "name": "Level", "kind": { "type": "slider", "variable": "score", "min": 0, "max": 10 }, "frame": frame },
                    { "id": "sound", "name": "Sound", "kind": { "type": "audio", "src": "a.mp3" }, "frame": frame }
                ],
                "layers": [{ "id": "l1", "name": "Help", "duration_ms": 5000 }]
            }]
        }]
    });
    Course::from_json(&raw.to_string()).expect("course")
}

/// The sentence of `trigger`, after checking that opening and saving it changes nothing,
/// and that the review exports say the same words.
pub(crate) fn round_trip(trigger: Json) -> String {
    let course = course();
    let slide = course.slide("s1").expect("slide");
    let trigger: Trigger = serde_json::from_value(trigger).expect("trigger");
    let form = TriggerFormState::from_existing(0, &trigger, slide, None, &course);
    assert_eq!(form.build_trigger(&course).as_ref(), Ok(&trigger));
    let text = describe_with_course(&trigger, slide, &course);
    assert_eq!(
        coursecraft_course::trigger_sentence(&course, slide, &trigger),
        text
    );
    text
}

#[test]
fn variable_operations_round_trip_and_read_well() {
    for (action, expected) in [
        (
            json!({ "variable": "word", "op": "append", "value": "!" }),
            "Append \"!\" to word",
        ),
        (
            json!({ "variable": "score", "op": "modulo", "value": 3 }),
            "remainder after dividing by 3",
        ),
        (
            json!({ "variable": "score", "op": "min", "value": 3 }),
            "the smaller of itself and 3",
        ),
        (
            json!({ "variable": "score", "op": "max", "value": 3 }),
            "the larger of itself and 3",
        ),
        (
            json!({ "variable": "score", "op": "round", "value": 2 }),
            "Round score to 2 decimals",
        ),
        (
            json!({ "variable": "score", "op": "absolute" }),
            "Remove the sign of score",
        ),
        (
            json!({
                "variable": "score", "op": "assign",
                "value": { "random": { "min": 1, "max": { "variable": "score" } } }
            }),
            "a random number from 1 to score",
        ),
    ] {
        let mut action = action;
        action["action"] = json!("set_variable");
        let text = round_trip(json!({
            "when": { "event": "click", "object": "go" },
            "action": action
        }));
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn text_conditions_round_trip_and_read_well() {
    for (op, expected) in [
        ("starts_with", "word starts with \"a\""),
        ("starts_with_ignore_case", "word starts with (ignore case)"),
        ("ends_with", "word ends with \"a\""),
        ("ends_with_ignore_case", "word ends with (ignore case)"),
        ("is_empty", "word is empty"),
    ] {
        let value = if op == "is_empty" { "" } else { "a" };
        let text = round_trip(json!({
            "when": { "event": "click", "object": "go" },
            "action": { "action": "submit_results" },
            "condition": { "compare": { "variable": "word", "op": op, "value": value } }
        }));
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn the_new_events_round_trip_and_read_well() {
    for (when, expected) in [
        (
            json!({ "event": "right_click", "object": "go" }),
            "the user right-clicks Go",
        ),
        (
            json!({ "event": "focus_gained", "object": "go" }),
            "the focus arrives on Go",
        ),
        (
            json!({ "event": "focus_lost", "object": "go" }),
            "the focus leaves Go",
        ),
        (
            json!({ "event": "slider_released", "object": "level" }),
            "the user lets go of Level",
        ),
        (
            json!({ "event": "media_starts", "object": "sound" }),
            "media starts on Sound",
        ),
        (
            json!({ "event": "media_pauses", "object": "sound" }),
            "media pauses on Sound",
        ),
        (
            json!({ "event": "media_reaches", "object": "sound", "ms": 1500 }),
            "Sound reaches 1.5 s",
        ),
        (json!({ "event": "layer_shown", "layer": "l1" }), "is shown"),
        (
            json!({ "event": "layer_hidden", "layer": "l1" }),
            "is hidden",
        ),
        (
            json!({ "event": "slide_left" }),
            "the learner leaves the slide",
        ),
        (
            json!({ "event": "player_button_pressed", "button": "previous" }),
            "the learner presses Previous in the player",
        ),
        (
            json!({ "event": "player_button_pressed", "button": "next", "replace": true }),
            "the learner presses Next in the player (in place of",
        ),
    ] {
        let text = round_trip(json!({
            "when": when,
            "action": { "action": "submit_results" }
        }));
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn the_new_actions_round_trip_and_read_well() {
    for (action, expected) in [
        (
            json!({ "action": "seek_timeline", "ms": 1500 }),
            "Move timeline to 1.5 s",
        ),
        (
            json!({ "action": "seek_timeline", "ms": 1500, "timeline": "slide" }),
            "Move slide timeline to 1.5 s",
        ),
        (
            json!({ "action": "seek_timeline", "ms": 0, "timeline": { "layer": "l1" } }),
            "Move the timeline of layer Help to 0 s",
        ),
        (
            json!({ "action": "seek_timeline", "ms": 1500, "cue": "q1" }),
            "Move timeline to cue \"Chorus\"",
        ),
        (
            json!({ "action": "seek_timeline", "ms": 0, "end": true, "timeline": { "layer": "l1" } }),
            "Move the timeline of layer Help to its end",
        ),
        (
            json!({ "action": "show_layer", "layer": "l1", "others": "hide" }),
            "Show layer Help and hide the other layers",
        ),
        (
            json!({ "action": "show_layer", "layer": "l1", "others": "keep" }),
            "Show layer Help and keep the other layers",
        ),
        (
            json!({ "action": "open_file", "resource": "guide" }),
            "Open file Guide",
        ),
        (
            json!({ "action": "open_file", "resource": "guide", "download": true }),
            "Download file Guide",
        ),
        (
            json!({ "action": "open_url", "url": "https://example.com", "window": "same" }),
            "Open URL https://example.com in the same window",
        ),
        (
            json!({
                "action": "open_url", "url": "https://example.com",
                "window": { "popup": { "width": 640, "height": 480 } }
            }),
            "Open URL https://example.com in a window of 640 by 480 pixels",
        ),
        (
            json!({ "action": "restart_course", "confirm": true }),
            "Ask whether to restart the course",
        ),
        (json!({ "action": "stop_all_media" }), "Stop all media"),
        (
            json!({ "action": "set_focus", "object": "go" }),
            "Set the focus to Go",
        ),
        (
            json!({ "action": "reset_object_states" }),
            "Reset object states",
        ),
    ] {
        let text = round_trip(json!({
            "when": { "event": "click", "object": "go" },
            "action": action
        }));
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn visited_conditions_round_trip_and_read_well() {
    for (is, expected) in [
        (true, "Go has been visited"),
        (false, "Go has not been visited"),
    ] {
        let text = round_trip(json!({
            "when": { "event": "click", "object": "go" },
            "action": { "action": "submit_results" },
            "condition": { "object_visited": { "object": "go", "is": is } }
        }));
        assert!(text.contains(expected), "{text}");
    }
}

#[test]
fn opening_and_saving_keeps_what_append_adds_and_a_round_without_decimals() {
    round_trip(json!({
        "when": { "event": "click", "object": "go" },
        "action": { "action": "set_variable", "variable": "score", "op": "round" }
    }));
    let course = course();
    let slide = course.slide("s1").expect("slide");
    for (value, text) in [(json!(5), "5"), (json!(2.5), "2.5"), (json!(true), "true")] {
        let trigger: Trigger = serde_json::from_value(json!({
            "when": { "event": "click", "object": "go" },
            "action": { "action": "set_variable", "variable": "word", "op": "append", "value": value }
        }))
        .expect("trigger");
        let form = TriggerFormState::from_existing(0, &trigger, slide, None, &course);
        let saved = form.build_trigger(&course).expect("built");
        let json = serde_json::to_value(&saved).expect("json");
        assert_eq!(json["action"]["value"], json!(text));
    }
}
