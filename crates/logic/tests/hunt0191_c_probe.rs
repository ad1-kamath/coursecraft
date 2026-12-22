use coursecraft_course::Course;
use coursecraft_logic::{Effect, Input, Player, decode_suspend, encode_suspend};

fn course(
    question: serde_json::Value,
    objects: serde_json::Value,
    extra: serde_json::Value,
) -> Course {
    let mut c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "hunt-c",
        "title": "Hunt C",
        "slide_size": { "w": 800, "h": 600 },
        "player": { "show_submit": true },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                {
                    "id": "q",
                    "title": "Question",
                    "duration_ms": 5000,
                    "objects": objects,
                    "layers": extra.get("layers").cloned().unwrap_or(serde_json::json!([])),
                    "triggers": extra.get("triggers").cloned().unwrap_or(serde_json::json!([])),
                    "question": question
                },
                {
                    "id": "res",
                    "title": "Results",
                    "duration_ms": 5000,
                    "objects": [
                        { "id": "btn-retry", "kind": { "type": "button", "label": "Retry" }, "frame": { "x": 100, "y": 100, "w": 150, "h": 50 } }
                    ],
                    "triggers": [
                        { "when": { "event": "click", "object": "btn-retry" }, "action": { "action": "retry_quiz" } }
                    ]
                }
            ]
        }]
    })).expect("parse course");
    let _ = &mut c;
    c
}

fn answered(fx: &[Effect]) -> Option<(bool, Option<u32>)> {
    fx.iter().find_map(|e| match e {
        Effect::QuestionAnswered {
            correct,
            attempts_left,
            ..
        } => Some((*correct, *attempts_left)),
        _ => None,
    })
}

fn answer_objects() -> serde_json::Value {
    serde_json::json!([
        {
            "id": "a",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
            "frame": { "x": 10, "y": 10, "w": 100, "h": 100 },
            "states": [{ "name": "selected", "fill": "#334455" }]
        },
        {
            "id": "b",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
            "frame": { "x": 200, "y": 10, "w": 100, "h": 100 },
            "states": [{ "name": "selected", "fill": "#334455" }]
        }
    ])
}

fn freeform(extra_layers: serde_json::Value) -> Course {
    course(
        serde_json::json!({
            "kind": "freeform",
            "prompt": "Pick one",
            "choices": [],
            "attempts": 1,
            "points": 10,
            "correct_when": { "object_state": { "object": "a", "state": "selected", "is": true } },
            "object_feedback": [{ "object": "a", "layer": "fb-a" }, { "object": "b", "layer": "fb-b" }]
        }),
        answer_objects(),
        serde_json::json!({
            "layers": extra_layers,
            "triggers": [
                { "when": { "event": "click", "object": "a" }, "action": { "action": "change_state", "object": "a", "state": "selected" } },
                { "when": { "event": "click", "object": "b" }, "action": { "action": "change_state", "object": "b", "state": "selected" } }
            ]
        }),
    )
}

fn layers_fb() -> serde_json::Value {
    serde_json::json!([
        { "id": "fb-a", "name": "Feedback A", "objects": [
            { "id": "fb-a-text", "kind": { "type": "text", "text": "A" }, "frame": { "x": 0, "y": 0, "w": 100, "h": 40 } }
        ]},
        { "id": "fb-b", "name": "Feedback B", "objects": [
            { "id": "fb-b-text", "kind": { "type": "text", "text": "B" }, "frame": { "x": 0, "y": 0, "w": 100, "h": 40 } }
        ]}
    ])
}

#[test]
fn hunt0191_c_retry_quiz_keeps_freeform_selected_state() {
    let c = freeform(layers_fb());
    let mut p = Player::new(&c).unwrap();
    p.handle(&Input::Start);
    p.handle(&Input::GoTo { slide: "q".into() });
    p.handle(&Input::Click { object: "a".into() });
    let fx = p.handle(&Input::Submit);
    assert_eq!(answered(&fx).map(|a| a.0), Some(true), "{fx:?}");
    assert!(
        p.state().visible_layers.iter().any(|l| l == "fb-a"),
        "{:?}",
        p.state().visible_layers
    );
    // Go to the results slide (Next works once locked) and press Retry.
    let fx = p.handle(&Input::Next);
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::SlideEntered { slide } if slide == "res"))
    );
    let fx = p.handle(&Input::Click {
        object: "btn-retry".into(),
    });
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::SlideEntered { slide } if slide == "q")),
        "{fx:?}"
    );
    // Fresh attempt: submitting now with nothing selected must not be correct.
    let fx = p.handle(&Input::Submit);
    assert_ne!(
        answered(&fx).map(|a| a.0),
        Some(true),
        "retry_quiz left the freeform object selected: {fx:?}"
    );
}

#[test]
fn hunt0191_c_locked_freeform_object_feedback_lost_on_revisit_reset() {
    // A question slide that resets its states on revisit: leaving it and coming
    // back must still show its outcome layer (safe resume).
    let mut c = freeform(layers_fb());
    if let Some(slide) = c.slide_mut("q") {
        slide.revisit = coursecraft_course::RevisitMode::Reset;
    }
    let mut p = Player::new(&c).unwrap();
    p.handle(&Input::Start);
    p.handle(&Input::GoTo { slide: "q".into() });
    p.handle(&Input::Click { object: "b".into() });
    let fx = p.handle(&Input::Submit);
    assert_eq!(answered(&fx).map(|a| a.0), Some(false), "{fx:?}");
    assert!(
        p.state().visible_layers.iter().any(|l| l == "fb-b"),
        "{:?}",
        p.state().visible_layers
    );
    // Leave to results and come back with Previous.
    p.handle(&Input::Next);
    p.handle(&Input::Previous);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("q"));
    assert!(
        p.state().visible_layers.iter().any(|l| l == "fb-b"),
        "re-entering a locked freeform question must show its choice feedback layer: {:?}",
        p.state().visible_layers
    );
}

#[test]
fn hunt0191_c_conditional_submit_trigger_blocks_bar_submit() {
    // The bar Submit leaves grading to an enabled submit+submit_question trigger.
    // When that trigger's condition is false, the button does nothing at all.
    let mut c = freeform(layers_fb());
    c.variables.push(coursecraft_course::VariableDef {
        name: "go".into(),
        value: coursecraft_course::Value::Bool(false),
    });
    {
        let slide = c.slide_mut("q").unwrap();
        slide.triggers.push(coursecraft_course::Trigger {
            when: coursecraft_course::Event::Submit,
            action: coursecraft_course::Action::SubmitQuestion,
            condition: Some(coursecraft_course::Condition::Compare {
                variable: "go".into(),
                op: coursecraft_course::CmpOp::Eq,
                value: coursecraft_course::ValueSource::Constant(coursecraft_course::Value::Bool(
                    true,
                )),
            }),
            disabled: false,
        });
    }
    let mut p = Player::new(&c).unwrap();
    p.handle(&Input::Start);
    p.handle(&Input::GoTo { slide: "q".into() });
    p.handle(&Input::Click { object: "a".into() });
    let fx = p.handle(&Input::Submit);
    assert_eq!(
        answered(&fx).map(|a| a.0),
        Some(true),
        "bar Submit silently did nothing when the submit_question trigger's condition was false: {fx:?}"
    );
}

#[test]
fn hunt0191_c_suspend_keeps_drop_state_without_drop() {
    // Suspend after dropping a drag item on its target with a built-in
    // drop_correct state. Drops are not saved in suspend data, so on resume
    // the item is back home with no drop recorded; it must not stay in the
    // drop_correct state.
    let c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "hunt-dd",
        "title": "Hunt DD",
        "slide_size": { "w": 800, "h": 600 },
        "player": { "show_submit": true },
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "q", "title": "Q", "duration_ms": 5000,
            "objects": [
                { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                  "frame": { "x": 0, "y": 0, "w": 40, "h": 40 },
                  "states": [{ "name": "drop_correct", "fill": "#00CC00" }, { "name": "drop_incorrect", "fill": "#CC0000" }] },
                { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" }, "frame": { "x": 200, "y": 0, "w": 80, "h": 80 } }
            ],
            "question": {
                "kind": "drag_drop", "prompt": "Sort", "choices": [],
                "drag_items": [{ "item": "card", "target": "box" }],
                "drop_targets": ["box"],
                "points": 10, "attempts": 1
            }
        }]}]
    })).unwrap();
    let mut p = Player::new(&c).unwrap();
    p.handle(&Input::Start);
    p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 200.0,
        y: 20.0,
    });
    assert_eq!(p.object_state("card"), Some("drop_correct"));
    let s = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &s).unwrap();
    let mut r = Player::resume(&c, decoded).unwrap();
    r.handle(&Input::Start);
    assert_eq!(r.current_slide().map(|s| s.id.as_str()), Some("q"));
    assert!(
        r.state().drops.is_empty(),
        "drops are documented not to resume"
    );
    assert_ne!(
        r.object_state("card"),
        Some("drop_correct"),
        "resumed with no drop but the item still shows its drop_correct state"
    );
}

#[test]
fn m108_b2_locked_freeform_feedback_survives_suspend_resume_on_reset_slide() {
    // The C2 fix across a suspend/resume: the pick's state is saved, but
    // entering the reset-on-revisit slide restores start states, so the
    // feedback layer has to come from the recorded pick.
    let mut c = freeform(layers_fb());
    if let Some(slide) = c.slide_mut("q") {
        slide.revisit = coursecraft_course::RevisitMode::Reset;
    }
    let mut p = Player::new(&c).unwrap();
    p.handle(&Input::Start);
    p.handle(&Input::GoTo { slide: "q".into() });
    p.handle(&Input::Click { object: "b".into() });
    let fx = p.handle(&Input::Submit);
    assert_eq!(answered(&fx).map(|a| a.0), Some(false), "{fx:?}");
    let s = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &s).unwrap();
    let mut r = Player::resume(&c, decoded).unwrap();
    r.handle(&Input::Start);
    assert_eq!(r.current_slide().map(|s| s.id.as_str()), Some("q"));
    assert!(
        r.state().visible_layers.iter().any(|l| l == "fb-b"),
        "resumed locked freeform question must show its pick's feedback layer: {:?}",
        r.state().visible_layers
    );

    // Revisit + second suspend/resume: enter_slide on the revisit: reset slide
    // reset object_states back to normal, so the second suspend has no live
    // `selected` object; safe-resume must still show a consistent feedback layer.
    let s2 = encode_suspend(&c, r.state());
    let decoded2 = decode_suspend(&c, &s2).unwrap();
    let mut r2 = Player::resume(&c, decoded2).unwrap();
    r2.handle(&Input::Start);
    assert_eq!(r2.current_slide().map(|s| s.id.as_str()), Some("q"));
    assert!(
        r2.state().visible_layers.iter().any(|l| l == "fb-b"),
        "second resume on revisit: reset freeform question must still show a feedback layer: {:?}",
        r2.state().visible_layers
    );
}

#[test]
fn m108_b2_try_again_hide_clears_freeform_pick() {
    // Hiding the try-again layer clears the in-progress answer; for a
    // freeform question that is the pick's object state.
    let c = course(
        serde_json::json!({
            "kind": "freeform",
            "prompt": "Pick one",
            "choices": [],
            "attempts": 2,
            "points": 10,
            "try_again_layer": "ta",
            "correct_when": { "object_state": { "object": "a", "state": "selected", "is": true } },
            "object_feedback": [{ "object": "a", "layer": "fb-a" }, { "object": "b", "layer": "fb-b" }]
        }),
        answer_objects(),
        serde_json::json!({
            "layers": [
                { "id": "fb-a", "name": "Feedback A", "objects": [] },
                { "id": "fb-b", "name": "Feedback B", "objects": [] },
                { "id": "ta", "name": "Try again", "objects": [
                    { "id": "again", "kind": { "type": "button", "label": "Again" }, "frame": { "x": 0, "y": 0, "w": 100, "h": 40 } }
                ]}
            ],
            "triggers": [
                { "when": { "event": "click", "object": "a" }, "action": { "action": "change_state", "object": "a", "state": "selected" } },
                { "when": { "event": "click", "object": "b" }, "action": { "action": "change_state", "object": "b", "state": "selected" } },
                { "when": { "event": "click", "object": "again" }, "action": { "action": "hide_layer", "layer": "ta" } }
            ]
        }),
    );
    let mut p = Player::new(&c).unwrap();
    p.handle(&Input::Start);
    p.handle(&Input::GoTo { slide: "q".into() });
    p.handle(&Input::Click { object: "b".into() });
    let fx = p.handle(&Input::Submit);
    assert_eq!(answered(&fx).map(|a| a.0), Some(false), "{fx:?}");
    assert!(
        p.state().visible_layers.iter().any(|l| l == "ta"),
        "{:?}",
        p.state().visible_layers
    );
    p.handle(&Input::Click {
        object: "again".into(),
    });
    assert_ne!(
        p.object_state("b"),
        Some("selected"),
        "hiding the try-again layer must clear the freeform pick"
    );
}
