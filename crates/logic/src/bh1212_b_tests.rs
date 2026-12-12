#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Part B hostile bug hunt tests for `coursecraft-logic` (quizzes, triggers, variables, timeline).

use crate::{Effect, Input, Player};
use coursecraft_course::{CompletionStatus, Course, Value};

#[test]
#[ignore = "BH-B5: answering a 0-point graded question wrong scores 100% and Passed"]
fn zero_point_graded_question_answered_wrong_must_not_score_100_percent_passed() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "zero-pts",
            "title": "Zero Point Quiz",
            "quiz": { "passing_percent": 80 },
            "scenes": [{
                "id": "sc1",
                "title": "Quiz",
                "slides": [
                    {
                        "id": "q1",
                        "title": "Question 1",
                        "question": {
                            "kind": "multiple_choice",
                            "prompt": "Capital of France?",
                            "points": 0,
                            "choices": [
                                { "id": "a", "text": "Paris", "correct": true },
                                { "id": "b", "text": "Berlin", "correct": false }
                            ]
                        },
                        "objects": [{
                            "id": "submit_btn",
                            "frame": { "x": 100.0, "y": 500.0, "w": 120.0, "h": 40.0 },
                            "kind": { "type": "button", "label": "Submit", "fill": "#224488" }
                        }],
                        "triggers": [{
                            "when": { "event": "click", "object": "submit_btn" },
                            "action": { "action": "submit_question" }
                        }]
                    },
                    {
                        "id": "results",
                        "title": "Results",
                        "triggers": [{
                            "when": { "event": "timeline_starts" },
                            "action": { "action": "submit_results" }
                        }]
                    }
                ]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut player = Player::new(&course).expect("start player");
    let _ = player.handle(&Input::Start);
    // Learner selects the WRONG answer ("b" = Berlin) and submits.
    let _ = player.handle(&Input::SelectChoice { choice: "b".into() });
    let _ = player.handle(&Input::Click {
        object: "submit_btn".into(),
    });
    // Advance to the results slide.
    let effects = player.handle(&Input::Next);
    let score = effects.iter().find_map(|e| match e {
        Effect::Score {
            raw,
            max,
            percent,
            status,
        } => Some((*raw, *max, *percent, *status)),
        _ => None,
    });
    assert!(score.is_some(), "expected Effect::Score on results slide");
    let (raw, max, percent, status) = score.unwrap();
    assert_ne!(
        status,
        CompletionStatus::Passed,
        "Answering a 0-point graded question WRONG must not pass with 100%! Got raw={raw}, max={max}, percent={percent}, status={status:?}"
    );
    assert_eq!(percent, 0, "expected 0%, got {percent}%");
}

#[test]
#[ignore = "BH-B6: RetryQuiz does not reset the TextEntry variable bound to a FillIn question"]
fn retry_quiz_resets_fill_in_bound_text_entry_variable() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "fillin-retry",
            "title": "Fill In Retry",
            "quiz": { "passing_percent": 80 },
            "variables": [
                { "name": "user_answer", "value": "" }
            ],
            "scenes": [{
                "id": "sc1",
                "title": "Quiz",
                "slides": [
                    {
                        "id": "q1",
                        "title": "Question 1",
                        "question": {
                            "kind": "fill_in",
                            "prompt": "Type 'rust'",
                            "choices": [],
                            "input_object": "entry1",
                            "accepted": ["rust"],
                            "points": 10
                        },
                        "objects": [
                            {
                                "id": "entry1",
                                "frame": { "x": 100.0, "y": 200.0, "w": 300.0, "h": 40.0 },
                                "kind": { "type": "text_entry", "variable": "user_answer" }
                            },
                            {
                                "id": "submit_btn",
                                "frame": { "x": 100.0, "y": 300.0, "w": 120.0, "h": 40.0 },
                                "kind": { "type": "button", "label": "Submit", "fill": "#224488" }
                            }
                        ],
                        "triggers": [{
                            "when": { "event": "click", "object": "submit_btn" },
                            "action": { "action": "submit_question" }
                        }]
                    },
                    {
                        "id": "results",
                        "title": "Results",
                        "objects": [{
                            "id": "retry_btn",
                            "frame": { "x": 100.0, "y": 300.0, "w": 120.0, "h": 40.0 },
                            "kind": { "type": "button", "label": "Retry", "fill": "#224488" }
                        }],
                        "triggers": [{
                            "when": { "event": "click", "object": "retry_btn" },
                            "action": { "action": "retry_quiz" }
                        }]
                    }
                ]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut player = Player::new(&course).expect("start");
    let _ = player.handle(&Input::Start);
    let _ = player.handle(&Input::SetInputValue {
        object: "entry1".into(),
        value: Value::Text("wrong".into()),
    });
    let _ = player.handle(&Input::Click {
        object: "submit_btn".into(),
    });
    assert_eq!(
        player.variable("user_answer"),
        Some(&Value::Text("wrong".into()))
    );

    let _ = player.handle(&Input::Next);
    let _ = player.handle(&Input::Click {
        object: "retry_btn".into(),
    });
    assert_eq!(
        player.variable("user_answer"),
        Some(&Value::Text(String::new())),
        "RetryQuiz must reset the TextEntry variable bound to a FillIn question"
    );
}

#[test]
fn zero_duration_slide_fires_timeline_ends_on_tick() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "zero-dur",
            "title": "Zero Duration Slide",
            "variables": [{ "name": "ended", "value": false }],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Zero",
                    "duration_ms": 0,
                    "triggers": [{
                        "when": { "event": "timeline_ends" },
                        "action": { "action": "set_variable", "variable": "ended", "op": "assign", "value": true }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid");

    let mut player = Player::new(&course).expect("start");
    let _ = player.handle(&Input::Start);
    let _ = player.handle(&Input::Tick { ms: 100 });
    assert_eq!(
        player.variable("ended"),
        Some(&Value::Bool(true)),
        "A 0ms slide should fire timeline_ends on start or tick"
    );
}

// --- Regression guards (checked and fine) ---

#[test]
fn checked_slide_jump_loop_stops_with_warning_and_no_hang() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "loop",
            "title": "Loop Test",
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [
                    {
                        "id": "s1",
                        "title": "A",
                        "triggers": [{
                            "when": { "event": "timeline_starts" },
                            "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                        }]
                    },
                    {
                        "id": "s2",
                        "title": "B",
                        "triggers": [{
                            "when": { "event": "timeline_starts" },
                            "action": { "action": "jump_to_slide", "target": { "id": "s1" } }
                        }]
                    }
                ]
            }]
        })
        .to_string(),
    )
    .expect("valid");

    let mut player = Player::new(&course).expect("start");
    let effects = player.handle(&Input::Start);
    assert!(
        effects.iter().any(|e| matches!(e, Effect::Warning { .. })),
        "Slide jump loop should emit a runaway warning instead of hanging"
    );
    assert!(player.current_slide().is_some());
}

#[test]
fn checked_variable_overflow_and_divide_by_zero_warn_safely() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "arith",
            "title": "Arith",
            "variables": [
                { "name": "n", "value": 1e308 },
                { "name": "z", "value": 0.0 }
            ],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "S1",
                    "objects": [
                        {
                            "id": "mul_btn",
                            "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 },
                            "kind": { "type": "button", "label": "Mul", "fill": "#224488" }
                        },
                        {
                            "id": "div_btn",
                            "frame": { "x": 100.0, "y": 10.0, "w": 80.0, "h": 40.0 },
                            "kind": { "type": "button", "label": "Div", "fill": "#224488" }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "mul_btn" },
                            "action": { "action": "set_variable", "variable": "n", "op": "multiply", "value": 10.0 }
                        },
                        {
                            "when": { "event": "click", "object": "div_btn" },
                            "action": { "action": "set_variable", "variable": "n", "op": "divide", "value": { "variable": "z" } }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid");

    let mut player = Player::new(&course).expect("start");
    let _ = player.handle(&Input::Start);
    let e1 = player.handle(&Input::Click {
        object: "mul_btn".into(),
    });
    assert!(e1.iter().any(|e| matches!(e, Effect::Warning { .. })));
    assert_eq!(player.variable("n"), Some(&Value::Number(1e308)));

    let e2 = player.handle(&Input::Click {
        object: "div_btn".into(),
    });
    assert!(e2.iter().any(|e| matches!(e, Effect::Warning { .. })));
    assert_eq!(player.variable("n"), Some(&Value::Number(1e308)));
}

#[test]
fn checked_mc_and_tf_all_wrong_fails_and_retry_allows_passing() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "normal-quiz",
            "title": "Quiz",
            "quiz": { "passing_percent": 50 },
            "scenes": [{
                "id": "sc1",
                "title": "Quiz",
                "slides": [
                    {
                        "id": "q1",
                        "title": "MC",
                        "question": {
                            "kind": "multiple_choice",
                            "prompt": "2+2?",
                            "points": 10,
                            "choices": [
                                { "id": "a", "text": "3", "correct": false },
                                { "id": "b", "text": "4", "correct": true }
                            ]
                        },
                        "objects": [{
                            "id": "sub1",
                            "frame": { "x": 10.0, "y": 400.0, "w": 100.0, "h": 40.0 },
                            "kind": { "type": "button", "label": "Submit", "fill": "#224488" }
                        }],
                        "triggers": [{
                            "when": { "event": "click", "object": "sub1" },
                            "action": { "action": "submit_question" }
                        }]
                    },
                    {
                        "id": "q2",
                        "title": "TF",
                        "question": {
                            "kind": "true_false",
                            "prompt": "Earth is flat?",
                            "points": 10,
                            "choices": [
                                { "id": "t", "text": "True", "correct": false },
                                { "id": "f", "text": "False", "correct": true }
                            ]
                        },
                        "objects": [{
                            "id": "sub2",
                            "frame": { "x": 10.0, "y": 400.0, "w": 100.0, "h": 40.0 },
                            "kind": { "type": "button", "label": "Submit", "fill": "#224488" }
                        }],
                        "triggers": [{
                            "when": { "event": "click", "object": "sub2" },
                            "action": { "action": "submit_question" }
                        }]
                    },
                    {
                        "id": "res",
                        "title": "Results",
                        "objects": [{
                            "id": "retry",
                            "frame": { "x": 10.0, "y": 400.0, "w": 100.0, "h": 40.0 },
                            "kind": { "type": "button", "label": "Retry", "fill": "#224488" }
                        }],
                        "triggers": [
                            {
                                "when": { "event": "timeline_starts" },
                                "action": { "action": "submit_results" }
                            },
                            {
                                "when": { "event": "click", "object": "retry" },
                                "action": { "action": "retry_quiz" }
                            }
                        ]
                    }
                ]
            }]
        })
        .to_string(),
    )
    .expect("valid");

    let mut player = Player::new(&course).expect("start");
    let _ = player.handle(&Input::Start);
    let _ = player.handle(&Input::SelectChoice { choice: "a".into() });
    let _ = player.handle(&Input::Click {
        object: "sub1".into(),
    });
    let _ = player.handle(&Input::Next);
    let _ = player.handle(&Input::SelectChoice { choice: "t".into() });
    let _ = player.handle(&Input::Click {
        object: "sub2".into(),
    });
    let eff = player.handle(&Input::Next);
    assert!(eff.iter().any(|e| matches!(
        e,
        Effect::Score {
            raw: 0,
            max: 20,
            percent: 0,
            status: CompletionStatus::Failed
        }
    )));

    // Retry and pass
    let _ = player.handle(&Input::Click {
        object: "retry".into(),
    });
    let _ = player.handle(&Input::SelectChoice { choice: "b".into() });
    let _ = player.handle(&Input::Click {
        object: "sub1".into(),
    });
    let _ = player.handle(&Input::Next);
    let _ = player.handle(&Input::SelectChoice { choice: "f".into() });
    let _ = player.handle(&Input::Click {
        object: "sub2".into(),
    });
    let eff2 = player.handle(&Input::Next);
    assert!(eff2.iter().any(|e| matches!(
        e,
        Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Passed
        }
    )));
}
