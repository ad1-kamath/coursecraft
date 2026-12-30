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
