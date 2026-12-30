//! A skipped trigger is explained in the words of the trigger list.

use coursecraft_course::Course;
use serde_json::json;

use crate::{Input, Player, SkipReason, Trace, TraceOutcome, TriggerStatus};

#[test]
fn a_false_comparison_is_told_in_words() {
    for (op, words) in [
        ("eq", "seen equals true (seen is false)"),
        ("ne", "seen does not equal false (seen is false)"),
    ] {
        let course = Course::from_json(
            &json!({
                "schema_version": 1, "id": "c", "title": "C",
                "variables": [{ "name": "seen", "value": false }],
                "scenes": [{ "id": "scene1", "title": "S", "slides": [{
                    "id": "a", "title": "A",
                    "objects": [{ "id": "go", "kind": { "type": "button", "label": "Go" },
                                  "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } }],
                    "triggers": [{
                        "when": { "event": "click", "object": "go" },
                        "condition": { "compare": {
                            "variable": "seen", "op": op, "value": op == "eq" } },
                        "action": { "action": "exit_course" }
                    }]
                }] }]
            })
            .to_string(),
        )
        .unwrap();
        let mut player = Player::new(&course).unwrap();
        let mut trace = Trace::new();
        player.handle_traced(&Input::Start, &mut trace);
        trace.clear();
        player.handle_traced(
            &Input::Click {
                object: "go".into(),
            },
            &mut trace,
        );
        let TraceOutcome::EventProcessed { triggers, .. } = &trace.entries[0].outcome else {
            panic!("{:?}", trace.entries[0].outcome);
        };
        let TriggerStatus::Skipped(SkipReason::ConditionFalse { detail }) = &triggers[0].status
        else {
            panic!("{:?}", triggers[0].status);
        };
        assert_eq!(detail, words);
    }
}

/// A question whose own Submit button is `button`, with a second button that runs `action`.
fn question_with(button: &serde_json::Value, action: &serde_json::Value) -> Course {
    let mut submit = json!({
        "id": "send", "kind": { "type": "button", "label": "Submit" },
        "frame": { "x": 10, "y": 400, "w": 100, "h": 40 }
    });
    for (key, value) in button.as_object().unwrap() {
        submit[key] = value.clone();
    }
    Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "C",
            "player": { "show_submit": true },
            "scenes": [{ "id": "scene1", "title": "S", "slides": [{
                "id": "q", "title": "Q", "duration_ms": 5000,
                "objects": [submit, {
                    "id": "other", "kind": { "type": "button", "label": "Other" },
                    "frame": { "x": 300, "y": 400, "w": 100, "h": 40 } }],
                "triggers": [
                    { "when": { "event": "click", "object": "send" },
                      "action": { "action": "submit_question" } },
                    { "when": { "event": "click", "object": "other" }, "action": action }],
                "question": { "kind": "multiple_choice", "prompt": "P", "choices": [
                    { "id": "a", "text": "A", "correct": true },
                    { "id": "b", "text": "B" }] }
            }, { "id": "n", "title": "N" }] }]
        })
        .to_string(),
    )
    .unwrap()
}

fn bar_submits_after(button: serde_json::Value, inputs: &[Input]) -> bool {
    let hide = json!({ "action": "change_state", "object": "send", "state": "hidden" });
    let course = question_with(&button, &hide);
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    for input in inputs {
        player.handle(input);
    }
    let on_bar = player.effective_player().submit_available();
    assert_eq!(player.can_submit(), on_bar);
    on_bar
}

#[test]
fn the_bar_submits_again_when_the_slides_own_button_is_gone() {
    let hide = Input::Click {
        object: "other".into(),
    };
    assert!(!bar_submits_after(json!({}), &[]));
    assert!(bar_submits_after(json!({}), &[hide]));
    let ends = json!({ "timing": { "start_ms": 0, "end_ms": 1000 } });
    assert!(!bar_submits_after(ends.clone(), &[Input::Tick { ms: 500 }]));
    assert!(bar_submits_after(ends, &[Input::Tick { ms: 1500 }]));
}

#[test]
fn a_submit_button_still_to_come_keeps_the_bar_waiting() {
    let late = json!({ "timing": { "start_ms": 3000 } });
    assert!(!bar_submits_after(late, &[Input::Tick { ms: 100 }]));
    let disabled = json!({ "states": [{ "name": "disabled" }], "initial_state": "disabled" });
    assert!(!bar_submits_after(disabled, &[]));
}
