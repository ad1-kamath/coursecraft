//! The full lifecycle of all 14 question types in `coursecraft-logic`.
//! Every anomaly is collected, then reported at once.
#![allow(
    clippy::cognitive_complexity,
    clippy::bool_assert_comparison,
    clippy::approx_constant
)]

use coursecraft_course::{
    Choice, Condition, Course, DragItem, HotspotRegion, HotspotShape, MatchPair, NumericAnswer,
    NumericCondition, ObjectFeedback, Question, QuestionKind, RevisitMode, Scoring, Slide, Value,
};
use coursecraft_logic::{Effect, Input, Player, decode_suspend_report, encode_suspend};
use serde_json::{Value as Json, json};

const ALL_14_KINDS: [&str; 14] = [
    "multiple_choice",
    "multiple_response",
    "true_false",
    "likert",
    "fill_in",
    "numeric",
    "short_answer",
    "essay",
    "word_bank",
    "sequence",
    "matching",
    "hotspot",
    "drag_drop",
    "freeform",
];

fn feedback_layers_json() -> Json {
    json!([
        {
            "id": "l_correct",
            "name": "Correct",
            "duration_ms": 5000,
            "objects": [{
                "id": "btn_next_c",
                "name": "Continue",
                "frame": { "x": 500, "y": 500, "w": 160, "h": 48 },
                "kind": { "type": "button", "label": "Continue", "fill": "#2F6FEB" }
            }],
            "triggers": [{
                "when": { "event": "click", "object": "btn_next_c" },
                "action": { "action": "jump_to_slide", "target": "next" }
            }]
        },
        {
            "id": "l_incorrect",
            "name": "Incorrect",
            "duration_ms": 5000,
            "objects": [{
                "id": "btn_next_i",
                "name": "Continue",
                "frame": { "x": 500, "y": 500, "w": 160, "h": 48 },
                "kind": { "type": "button", "label": "Continue", "fill": "#2F6FEB" }
            }],
            "triggers": [{
                "when": { "event": "click", "object": "btn_next_i" },
                "action": { "action": "jump_to_slide", "target": "next" }
            }]
        },
        {
            "id": "l_try_again",
            "name": "Try Again",
            "duration_ms": 5000,
            "objects": [{
                "id": "btn_try",
                "name": "Try Again",
                "frame": { "x": 500, "y": 500, "w": 160, "h": 48 },
                "kind": { "type": "button", "label": "Try Again", "fill": "#2F6FEB" }
            }],
            "triggers": [{
                "when": { "event": "click", "object": "btn_try" },
                "action": { "action": "hide_layer", "layer": "l_try_again" }
            }]
        }
    ])
}

fn question_slide_json(kind: &str, slide_id: &str, attempts: u32, extra_q: Json) -> Json {
    let mut objects = vec![json!({
        "id": "btn_submit",
        "name": "Submit",
        "frame": { "x": 1000, "y": 620, "w": 160, "h": 48 },
        "kind": { "type": "button", "label": "Submit", "fill": "#2F6FEB" }
    })];
    let mut triggers = vec![json!({
        "when": { "event": "click", "object": "btn_submit" },
        "action": { "action": "submit_question" }
    })];
    let mut q = match kind {
        "multiple_choice" => json!({
            "kind": "multiple_choice",
            "prompt": "Pick the right choice",
            "points": 10,
            "attempts": attempts,
            "correct_layer": "l_correct",
            "incorrect_layer": "l_incorrect",
            "try_again_layer": "l_try_again",
            "choices": [
                { "id": "c1", "text": "Alpha", "correct": true },
                { "id": "c2", "text": "Beta", "correct": false },
                { "id": "c3", "text": "Gamma", "correct": false }
            ]
        }),
        "multiple_response" => json!({
            "kind": "multiple_response",
            "prompt": "Pick all right choices",
            "points": 10,
            "attempts": attempts,
            "correct_layer": "l_correct",
            "incorrect_layer": "l_incorrect",
            "try_again_layer": "l_try_again",
            "choices": [
                { "id": "c1", "text": "One", "correct": true },
                { "id": "c2", "text": "Two", "correct": true },
                { "id": "c3", "text": "Three", "correct": false }
            ]
        }),
        "true_false" => json!({
            "kind": "true_false",
            "prompt": "Sky is blue",
            "points": 10,
            "attempts": attempts,
            "correct_layer": "l_correct",
            "incorrect_layer": "l_incorrect",
            "try_again_layer": "l_try_again",
            "choices": [
                { "id": "true", "text": "True", "correct": true },
                { "id": "false", "text": "False", "correct": false }
            ]
        }),
        "likert" => json!({
            "kind": "likert",
            "prompt": "Rate this topic",
            "points": 0,
            "attempts": attempts,
            "correct_layer": "l_correct",
            "choices": [
                { "id": "l1", "text": "Strongly disagree", "correct": false },
                { "id": "l2", "text": "Neutral", "correct": false },
                { "id": "l3", "text": "Strongly agree", "correct": false }
            ]
        }),
        "fill_in" => json!({
            "kind": "fill_in",
            "prompt": "Capital of France",
            "points": 10,
            "attempts": attempts,
            "correct_layer": "l_correct",
            "incorrect_layer": "l_incorrect",
            "try_again_layer": "l_try_again",
            "choices": [],
            "accepted": ["Paris", "Ville de Paris"]
        }),
        "numeric" => json!({
            "kind": "numeric",
            "prompt": "Enter a value",
            "points": 10,
            "attempts": attempts,
            "correct_layer": "l_correct",
            "incorrect_layer": "l_incorrect",
            "try_again_layer": "l_try_again",
            "choices": [],
            "numeric_answers": [
                { "condition": "equal_to", "value": 42.5 },
                { "condition": "between", "value": 10.0, "upper": 20.0 }
            ]
        }),
        "short_answer" => json!({
            "kind": "short_answer",
            "prompt": "Short note",
            "points": 0,
            "attempts": attempts,
            "correct_layer": "l_correct",
            "choices": []
        }),
        "essay" => json!({
            "kind": "essay",
            "prompt": "Long essay",
            "points": 0,
            "attempts": attempts,
            "correct_layer": "l_correct",
            "choices": []
        }),
        "word_bank" => json!({
            "kind": "word_bank",
            "prompt": "Complete the sentence",
            "points": 10,
            "attempts": attempts,
            "correct_layer": "l_correct",
            "incorrect_layer": "l_incorrect",
            "try_again_layer": "l_try_again",
            "choices": [],
            "word_bank_text": "The {cat} sat on the {mat}.",
            "word_bank_distractors": ["dog", "hat"]
        }),
        "sequence" => json!({
            "kind": "sequence",
            "prompt": "Order the steps",
            "points": 10,
            "attempts": attempts,
            "correct_layer": "l_correct",
            "incorrect_layer": "l_incorrect",
            "try_again_layer": "l_try_again",
            "choices": [
                { "id": "s1", "text": "First", "correct": false },
                { "id": "s2", "text": "Second", "correct": false },
                { "id": "s3", "text": "Third", "correct": false }
            ]
        }),
        "matching" => json!({
            "kind": "matching",
            "prompt": "Match pairs",
            "points": 10,
            "attempts": attempts,
            "correct_layer": "l_correct",
            "incorrect_layer": "l_incorrect",
            "try_again_layer": "l_try_again",
            "choices": [],
            "pairs": [
                { "id": "p1", "left": "Red", "right": "Apple" },
                { "id": "p2", "left": "Yellow", "right": "Banana" },
                { "id": "p3", "left": "Green", "right": "Lime" }
            ]
        }),
        "hotspot" => {
            objects.push(json!({
                "id": "hs_img",
                "name": "Hotspot Image",
                "frame": { "x": 100, "y": 160, "w": 500, "h": 400 },
                "kind": { "type": "image", "src": "diagram.png", "alt": "Diagram" }
            }));
            json!({
                "kind": "hotspot",
                "prompt": "Click the target",
                "points": 10,
                "attempts": attempts,
                "correct_layer": "l_correct",
                "incorrect_layer": "l_incorrect",
                "try_again_layer": "l_try_again",
                "choices": [],
                "hotspot_image": "hs_img",
                "markers": 2,
                "require_all_regions": true,
                "regions": [
                    { "id": "r1", "shape": "rect", "x": 120, "y": 180, "w": 100, "h": 100, "correct": true, "label": "Top Left" },
                    { "id": "r2", "shape": "ellipse", "x": 300, "y": 180, "w": 100, "h": 100, "correct": true, "label": "Top Right" },
                    { "id": "r3", "shape": "rect", "x": 120, "y": 350, "w": 100, "h": 100, "correct": false, "label": "Bottom Left" }
                ]
            })
        }
        "drag_drop" => {
            objects.push(json!({
                "id": "d1",
                "name": "Drag 1",
                "frame": { "x": 100, "y": 200, "w": 120, "h": 60 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                "states": [
                    { "name": "drop_correct", "fill": "#22AA44" },
                    { "name": "drop_incorrect", "fill": "#CC3333" }
                ]
            }));
            objects.push(json!({
                "id": "d2",
                "name": "Drag 2",
                "frame": { "x": 100, "y": 300, "w": 120, "h": 60 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                "states": [
                    { "name": "drop_correct", "fill": "#22AA44" },
                    { "name": "drop_incorrect", "fill": "#CC3333" }
                ]
            }));
            objects.push(json!({
                "id": "d_dist",
                "name": "Distractor",
                "frame": { "x": 100, "y": 400, "w": 120, "h": 60 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#888888" },
                "states": [
                    { "name": "drop_incorrect", "fill": "#CC3333" }
                ]
            }));
            objects.push(json!({
                "id": "t1",
                "name": "Target 1",
                "frame": { "x": 500, "y": 200, "w": 160, "h": 80 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" },
                "states": [
                    { "name": "drag_over", "fill": "#DDEEFF" }
                ]
            }));
            objects.push(json!({
                "id": "t2",
                "name": "Target 2",
                "frame": { "x": 500, "y": 320, "w": 160, "h": 80 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" }
            }));
            json!({
                "kind": "drag_drop",
                "prompt": "Drag items to targets",
                "points": 10,
                "attempts": attempts,
                "correct_layer": "l_correct",
                "incorrect_layer": "l_incorrect",
                "try_again_layer": "l_try_again",
                "choices": [],
                "drag_items": [
                    { "item": "d1", "target": "t1" },
                    { "item": "d2", "target": "t2" },
                    { "item": "d_dist" }
                ],
                "drop_targets": ["t1", "t2"]
            })
        }
        "freeform" => {
            objects.push(json!({
                "id": "ff_right",
                "name": "Option Right",
                "frame": { "x": 100, "y": 200, "w": 160, "h": 60 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                "button_set": "ff_set",
                "states": [{ "name": "selected", "fill": "#22AA44" }]
            }));
            objects.push(json!({
                "id": "ff_wrong",
                "name": "Option Wrong",
                "frame": { "x": 300, "y": 200, "w": 160, "h": 60 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                "button_set": "ff_set",
                "states": [{ "name": "selected", "fill": "#CC3333" }]
            }));
            json!({
                "kind": "freeform",
                "prompt": "Click the right shape",
                "points": 10,
                "attempts": attempts,
                "correct_layer": "l_correct",
                "incorrect_layer": "l_incorrect",
                "try_again_layer": "l_try_again",
                "choices": [],
                "correct_when": { "object_state": { "object": "ff_right", "state": "selected", "is": true } }
            })
        }
        _ => unreachable!(),
    };
    if let (Some(q_obj), Some(extra_obj)) = (q.as_object_mut(), extra_q.as_object()) {
        for (k, v) in extra_obj {
            q_obj.insert(k.clone(), v.clone());
        }
    }
    // Keep clippy happy
    let _ = &mut triggers;
    json!({
        "id": slide_id,
        "title": format!("Slide {kind}"),
        "duration_ms": 5000,
        "objects": objects,
        "layers": feedback_layers_json(),
        "triggers": triggers,
        "question": q
    })
}

fn results_slide_json(slide_id: &str) -> Json {
    json!({
        "id": slide_id,
        "title": "Results",
        "duration_ms": 5000,
        "objects": [
            {
                "id": "btn_review",
                "name": "Review Quiz",
                "frame": { "x": 100, "y": 400, "w": 180, "h": 48 },
                "kind": { "type": "button", "label": "Review", "fill": "#2F6FEB" }
            },
            {
                "id": "btn_retry",
                "name": "Retry Quiz",
                "frame": { "x": 320, "y": 400, "w": 180, "h": 48 },
                "kind": { "type": "button", "label": "Retry", "fill": "#2F6FEB" }
            }
        ],
        "triggers": [
            {
                "when": { "event": "timeline_starts" },
                "action": { "action": "submit_results" }
            },
            {
                "when": { "event": "click", "object": "btn_review" },
                "action": { "action": "review_quiz" }
            },
            {
                "when": { "event": "click", "object": "btn_retry" },
                "action": { "action": "retry_quiz" }
            }
        ]
    })
}

fn answer_correctly(player: &mut Player<'_>, kind: &str) {
    match kind {
        "multiple_choice" => {
            player.handle(&Input::SelectChoice {
                choice: "c1".into(),
            });
        }
        "multiple_response" => {
            player.handle(&Input::SelectChoice {
                choice: "c1".into(),
            });
            player.handle(&Input::SelectChoice {
                choice: "c2".into(),
            });
        }
        "true_false" => {
            player.handle(&Input::SelectChoice {
                choice: "true".into(),
            });
        }
        "likert" => {
            player.handle(&Input::SelectChoice {
                choice: "l2".into(),
            });
        }
        "fill_in" => {
            player.handle(&Input::TextEntered {
                text: "  paris  ".into(),
            });
        }
        "numeric" => {
            player.handle(&Input::TextEntered {
                text: "42.5".into(),
            });
        }
        "short_answer" => {
            player.handle(&Input::TextEntered {
                text: "My note".into(),
            });
        }
        "essay" => {
            player.handle(&Input::TextEntered {
                text: "Paragraph one.\nParagraph two.".into(),
            });
        }
        "word_bank" => {
            player.handle(&Input::WordBankPlaced {
                blank: 0,
                word: Some(0),
            });
            player.handle(&Input::WordBankPlaced {
                blank: 1,
                word: Some(1),
            });
        }
        "sequence" => {
            player.handle(&Input::SequenceMoved {
                choice: "s1".into(),
                to: 0,
            });
            player.handle(&Input::SequenceMoved {
                choice: "s2".into(),
                to: 1,
            });
            player.handle(&Input::SequenceMoved {
                choice: "s3".into(),
                to: 2,
            });
        }
        "matching" => {
            player.handle(&Input::MatchSelected {
                left: "p1".into(),
                right: Some("p1".into()),
            });
            player.handle(&Input::MatchSelected {
                left: "p2".into(),
                right: Some("p2".into()),
            });
            player.handle(&Input::MatchSelected {
                left: "p3".into(),
                right: Some("p3".into()),
            });
        }
        "hotspot" => {
            player.handle(&Input::HotspotClicked { x: 170.0, y: 230.0 });
            player.handle(&Input::HotspotClicked { x: 350.0, y: 230.0 });
        }
        "drag_drop" => {
            player.handle(&Input::DragDropped {
                item: "d1".into(),
                target: Some("t1".into()),
                x: 520.0,
                y: 210.0,
            });
            player.handle(&Input::DragDropped {
                item: "d2".into(),
                target: Some("t2".into()),
                x: 520.0,
                y: 330.0,
            });
        }
        "freeform" => {
            player.handle(&Input::Click {
                object: "ff_right".into(),
            });
        }
        _ => unreachable!(),
    }
}

fn answer_wrong(player: &mut Player<'_>, kind: &str) {
    match kind {
        "multiple_choice" => {
            player.handle(&Input::SelectChoice {
                choice: "c2".into(),
            });
        }
        "multiple_response" => {
            player.handle(&Input::SelectChoice {
                choice: "c1".into(),
            });
        }
        "true_false" => {
            player.handle(&Input::SelectChoice {
                choice: "false".into(),
            });
        }
        "likert" => {
            // Survey is always correct once answered
            player.handle(&Input::SelectChoice {
                choice: "l1".into(),
            });
        }
        "fill_in" => {
            player.handle(&Input::TextEntered {
                text: "Lyon".into(),
            });
        }
        "numeric" => {
            player.handle(&Input::TextEntered { text: "99".into() });
        }
        "short_answer" => {
            player.handle(&Input::TextEntered {
                text: "Answer".into(),
            });
        }
        "essay" => {
            player.handle(&Input::TextEntered {
                text: "Essay".into(),
            });
        }
        "word_bank" => {
            player.handle(&Input::WordBankPlaced {
                blank: 0,
                word: Some(2),
            });
            player.handle(&Input::WordBankPlaced {
                blank: 1,
                word: Some(3),
            });
        }
        "sequence" => {
            player.handle(&Input::SequenceMoved {
                choice: "s3".into(),
                to: 0,
            });
            player.handle(&Input::SequenceMoved {
                choice: "s2".into(),
                to: 1,
            });
            player.handle(&Input::SequenceMoved {
                choice: "s1".into(),
                to: 2,
            });
        }
        "matching" => {
            player.handle(&Input::MatchSelected {
                left: "p1".into(),
                right: Some("p2".into()),
            });
            player.handle(&Input::MatchSelected {
                left: "p2".into(),
                right: Some("p3".into()),
            });
            player.handle(&Input::MatchSelected {
                left: "p3".into(),
                right: Some("p1".into()),
            });
        }
        "hotspot" => {
            player.handle(&Input::HotspotClicked { x: 170.0, y: 400.0 });
        }
        "drag_drop" => {
            player.handle(&Input::DragDropped {
                item: "d1".into(),
                target: Some("t2".into()),
                x: 520.0,
                y: 330.0,
            });
        }
        "freeform" => {
            player.handle(&Input::Click {
                object: "ff_wrong".into(),
            });
        }
        _ => unreachable!(),
    }
}

fn answer_half(player: &mut Player<'_>, kind: &str) {
    match kind {
        "word_bank" => {
            player.handle(&Input::WordBankPlaced {
                blank: 0,
                word: Some(0),
            });
        }
        "matching" => {
            player.handle(&Input::MatchSelected {
                left: "p1".into(),
                right: Some("p1".into()),
            });
        }
        "hotspot" => {
            // Only 1 of 2 correct regions marked (with require_all_regions: true)
            player.handle(&Input::HotspotClicked { x: 170.0, y: 230.0 });
        }
        "drag_drop" => {
            // Only d1 dropped, d2 not dropped
            player.handle(&Input::DragDropped {
                item: "d1".into(),
                target: Some("t1".into()),
                x: 520.0,
                y: 210.0,
            });
        }
        "multiple_response" => {
            // 1 of 2 correct choices
            player.handle(&Input::SelectChoice {
                choice: "c1".into(),
            });
        }
        _ => {}
    }
}

#[test]
fn audit_01_all_14_full_lifecycle_empty_half_wrong_try_again_right_review_retry_resume() {
    let mut slides: Vec<Json> = ALL_14_KINDS
        .iter()
        .enumerate()
        .map(|(i, k)| question_slide_json(k, &format!("q_{i}_{k}"), 2, json!({})))
        .collect();
    slides.push(results_slide_json("res"));

    let course_json = json!({
        "schema_version": 1,
        "id": "audit-all-14",
        "title": "Audit All 14",
        "quiz": { "passing_percent": 70 },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": slides
        }]
    });
    let course: Course = serde_json::from_value(course_json).expect("valid course");
    let errs: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errs.is_empty(), "validation errors: {errs:#?}");

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    let mut findings = Vec::new();

    for (i, &kind) in ALL_14_KINDS.iter().enumerate() {
        let slide_id = format!("q_{i}_{kind}");
        assert_eq!(player.current_slide().unwrap().id, slide_id);

        // 1. Submit empty
        let eff = player.handle(&Input::Click {
            object: "btn_submit".into(),
        });
        let req = eff.iter().any(|e| matches!(e, Effect::AnswerRequired));
        let answered = eff
            .iter()
            .any(|e| matches!(e, Effect::QuestionAnswered { .. }));
        if matches!(kind, "sequence" | "freeform") {
            if req {
                findings.push(format!(
                    "{kind}: empty submit wrongly emitted AnswerRequired"
                ));
            }
            if !answered {
                findings.push(format!("{kind}: empty submit did not grade"));
            }
            // If it was wrong and still open (attempts=2), hide try_again
            if player
                .state()
                .visible_layers
                .contains(&"l_try_again".to_string())
            {
                player.handle(&Input::Click {
                    object: "btn_try".into(),
                });
            }
        } else {
            if !req {
                findings.push(format!("{kind}: empty submit did NOT emit AnswerRequired"));
            }
            if answered {
                findings.push(format!("{kind}: empty submit wrongly graded"));
            }
            if !player.state().answer_required {
                findings.push(format!(
                    "{kind}: answer_required flag not set on empty submit"
                ));
            }
        }

        // 2. Half-answered submit for word_bank and matching (should still require full answer)
        if matches!(kind, "word_bank" | "matching") {
            answer_half(&mut player, kind);
            if player.state().answer_required {
                findings.push(format!(
                    "{kind}: answer_required did not clear on partial answer"
                ));
            }
            let eff_half = player.handle(&Input::Click {
                object: "btn_submit".into(),
            });
            if !eff_half.iter().any(|e| matches!(e, Effect::AnswerRequired)) {
                findings.push(format!(
                    "{kind}: half-answered submit did not emit AnswerRequired"
                ));
            }
            if player.state().answers.contains_key(&slide_id) {
                findings.push(format!("{kind}: half-answered submit consumed an attempt"));
            }
        }

        // 3. Wrong answer on attempt 1 (for graded kinds other than sequence/freeform which already used attempt 1 above)
        let is_survey = matches!(kind, "likert" | "short_answer" | "essay");
        if !is_survey && !matches!(kind, "sequence" | "freeform") {
            answer_wrong(&mut player, kind);
            let eff_w = player.handle(&Input::Click {
                object: "btn_submit".into(),
            });
            let qa = eff_w.iter().find_map(|e| match e {
                Effect::QuestionAnswered {
                    correct,
                    points,
                    attempts_left,
                    ..
                } => Some((*correct, *points, *attempts_left)),
                _ => None,
            });
            if qa != Some((false, 0, Some(1))) {
                findings.push(format!(
                    "{kind}: wrong attempt 1 gave {qa:?}, expected (false, 0, Some(1))"
                ));
            }
            if !player
                .state()
                .visible_layers
                .contains(&"l_try_again".to_string())
            {
                findings.push(format!(
                    "{kind}: try_again_layer not shown on wrong attempt 1"
                ));
            }
            if player.question_locked() {
                findings.push(format!("{kind}: locked prematurely after attempt 1 of 2"));
            }
            // Hide try_again
            player.handle(&Input::Click {
                object: "btn_try".into(),
            });
            // Verify in-progress answer cleared
            let cleared_ok = match kind {
                "multiple_choice" | "multiple_response" | "true_false" => {
                    player.state().selected.is_empty()
                }
                "fill_in" | "numeric" => player.state().text_entry.is_empty(),
                "word_bank" => player.state().word_bank.iter().all(|w| w.is_none()),
                "matching" => player.state().matches.is_empty(),
                "hotspot" => player.state().hotspot_markers.is_empty(),
                "drag_drop" => {
                    player.state().drops.is_empty() && player.state().object_offsets.is_empty()
                }
                _ => true,
            };
            if !cleared_ok {
                findings.push(format!(
                    "{kind}: hiding try_again_layer did not clear in-progress answer"
                ));
            }
        }

        // 4. Right answer on attempt 2 (or attempt 1 for survey)
        answer_correctly(&mut player, kind);
        let eff_r = player.handle(&Input::Click {
            object: "btn_submit".into(),
        });
        let expected_pts = if is_survey { 0 } else { 10 };
        let qa = eff_r.iter().find_map(|e| match e {
            Effect::QuestionAnswered {
                correct, points, ..
            } => Some((*correct, *points)),
            _ => None,
        });
        if qa != Some((true, expected_pts)) {
            findings.push(format!(
                "{kind}: right answer gave {qa:?}, expected (true, {expected_pts})"
            ));
        }
        if !player.question_locked() {
            findings.push(format!("{kind}: not locked after right answer"));
        }
        if !player
            .state()
            .visible_layers
            .contains(&"l_correct".to_string())
        {
            findings.push(format!("{kind}: l_correct not shown after right answer"));
        }

        // Continue to next slide
        player.handle(&Input::Click {
            object: "btn_next_c".into(),
        });
    }

    // Now on results slide!
    assert_eq!(player.current_slide().unwrap().id, "res");
    // 11 graded questions * 10 = 110 points, 100%
    assert_eq!(
        player.value("Course.ScorePoints"),
        Some(Value::Number(110.0))
    );
    assert_eq!(
        player.value("Course.ScorePercent"),
        Some(Value::Number(100.0))
    );
    assert_eq!(player.value("Quiz.Passed"), Some(Value::Bool(true)));

    // 5. Review Quiz from results slide: walk all 14 slides!
    let eff_rev = player.handle(&Input::Click {
        object: "btn_review".into(),
    });
    assert!(
        eff_rev
            .iter()
            .any(|e| matches!(e, Effect::ReviewChanged { reviewing: true }))
    );
    for (i, &kind) in ALL_14_KINDS.iter().enumerate() {
        let slide_id = format!("q_{i}_{kind}");
        assert_eq!(
            player.current_slide().unwrap().id,
            slide_id,
            "review order mismatch at {kind}"
        );
        assert!(player.is_reviewing());
        assert!(player.question_locked(), "{kind}: not locked during review");
        assert!(
            player.state().visible_layers.is_empty(),
            "{kind}: feedback layer shown during review"
        );
        // Check restored answer state during review
        let restored_ok = match kind {
            "multiple_choice" => player.state().selected.contains("c1"),
            "multiple_response" => {
                player.state().selected.contains("c1") && player.state().selected.contains("c2")
            }
            "true_false" => player.state().selected.contains("true"),
            "likert" => player.state().selected.contains("l2"),
            "fill_in" => player
                .state()
                .text_entry
                .trim()
                .eq_ignore_ascii_case("paris"),
            "numeric" => player.state().text_entry == "42.5",
            "short_answer" => player.state().text_entry == "My note",
            "essay" => player.state().text_entry == "Paragraph one.\nParagraph two.",
            "word_bank" => player.state().word_bank == vec![Some(0), Some(1)],
            "sequence" => player.state().sequence == vec!["s1", "s2", "s3"],
            "matching" => player.state().matches.get("p1").map(String::as_str) == Some("p1"),
            "hotspot" => player.state().hotspot_markers.len() == 2,
            "drag_drop" => {
                player.state().drops.get("d1").map(String::as_str) == Some("t1")
                    && player.state().drops.get("d2").map(String::as_str) == Some("t2")
            }
            "freeform" => player.object_state("ff_right") == Some("selected"),
            _ => true,
        };
        if !restored_ok {
            findings.push(format!(
                "{kind}: review mode did not restore submitted answer"
            ));
        }
        // Try mutating during review!
        let mut_eff = match kind {
            "multiple_choice" | "multiple_response" | "true_false" | "likert" => {
                player.handle(&Input::SelectChoice {
                    choice: player
                        .current_slide()
                        .unwrap()
                        .question
                        .as_ref()
                        .unwrap()
                        .choices
                        .last()
                        .unwrap()
                        .id
                        .clone(),
                })
            }
            "fill_in" | "numeric" | "short_answer" | "essay" => {
                player.handle(&Input::TextEntered {
                    text: "MUTATED".into(),
                })
            }
            "word_bank" => player.handle(&Input::WordBankPlaced {
                blank: 0,
                word: None,
            }),
            "sequence" => player.handle(&Input::SequenceMoved {
                choice: "s1".into(),
                to: 2,
            }),
            "matching" => player.handle(&Input::MatchSelected {
                left: "p1".into(),
                right: None,
            }),
            "hotspot" => player.handle(&Input::HotspotClicked { x: 150.0, y: 200.0 }),
            "drag_drop" => player.handle(&Input::DragDropped {
                item: "d1".into(),
                target: None,
                x: 0.0,
                y: 0.0,
            }),
            "freeform" => {
                // PROBE: clicking the wrong freeform button during review!
                player.handle(&Input::Click {
                    object: "ff_wrong".into(),
                })
            }
            _ => vec![],
        };
        if kind == "freeform" {
            if player.object_state("ff_wrong") == Some("selected") {
                findings.push("FREEFORM REVIEW MUTATION: clicking ff_wrong during review changed its state to selected (and deselected ff_right)!".into());
            }
        } else if !mut_eff.iter().any(|e| matches!(e, Effect::Warning { .. })) {
            findings.push(format!(
                "{kind}: mutating during review did not warn: {mut_eff:?}"
            ));
        }

        // Next review slide
        player.handle(&Input::Next);
    }
    // After last reviewed question, Next exits review back to results slide
    assert!(!player.is_reviewing());
    assert_eq!(player.current_slide().unwrap().id, "res");

    // 6. Suspend and Resume: check score, answers, attempts, locked state!
    let encoded = encode_suspend(&course, player.state());
    let (decoded, _imp) = decode_suspend_report(&course, &encoded).expect("decode suspend");
    let mut resumed = Player::resume(&course, decoded).expect("resume");
    resumed.handle(&Input::Start);
    assert_eq!(resumed.current_slide().unwrap().id, "res");
    assert_eq!(
        resumed.value("Course.ScorePoints"),
        Some(Value::Number(110.0))
    );
    assert_eq!(
        resumed.value("Course.ScorePercent"),
        Some(Value::Number(100.0))
    );
    for (i, &kind) in ALL_14_KINDS.iter().enumerate() {
        let slide_id = format!("q_{i}_{kind}");
        resumed.handle(&Input::Jump {
            slide: slide_id.clone(),
        });
        assert!(
            resumed.question_locked(),
            "{kind}: lost locked state after suspend/resume"
        );
        assert!(
            resumed
                .state()
                .visible_layers
                .contains(&"l_correct".to_string()),
            "{kind}: safe resume did not show l_correct on revisited locked slide"
        );
    }

    // 7. Retry Quiz from results slide!
    resumed.handle(&Input::Jump {
        slide: "res".into(),
    });
    resumed.handle(&Input::Click {
        object: "btn_retry".into(),
    });
    assert_eq!(resumed.current_slide().unwrap().id, "q_0_multiple_choice");
    assert_eq!(
        resumed.value("Course.ScorePoints"),
        Some(Value::Number(0.0))
    );
    assert!(
        resumed.state().answers.is_empty(),
        "answers not cleared on retry"
    );

    // Check freeform objects were reset by retry
    resumed.handle(&Input::Jump {
        slide: "q_13_freeform".into(),
    });
    if resumed.object_state("ff_right") != Some("normal")
        || resumed.object_state("ff_wrong") != Some("normal")
    {
        findings.push(format!(
            "freeform retry did not reset states: ff_right={:?}, ff_wrong={:?}",
            resumed.object_state("ff_right"),
            resumed.object_state("ff_wrong")
        ));
    }

    println!("AUDIT_01 FINDINGS ({}):", findings.len());
    for f in &findings {
        println!("  - {f}");
    }
    assert!(
        findings.is_empty(),
        "Found bugs in audit_01:\n{}",
        findings.join("\n")
    );
}

#[test]
fn audit_02_bound_fill_in_try_again_review_revisit_retry_suspend() {
    let course_json = json!({
        "schema_version": 1,
        "id": "audit-bound-fill-in",
        "title": "Bound Fill In",
        "quiz": { "passing_percent": 80 },
        "variables": [{ "name": "ans_var", "value": "" }],
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [
                {
                    "id": "q_bound",
                    "title": "Bound Q",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "entry1",
                            "name": "Answer Entry",
                            "frame": { "x": 100, "y": 200, "w": 400, "h": 50 },
                            "kind": { "type": "text_entry", "variable": "ans_var", "placeholder": "Type here" }
                        },
                        {
                            "id": "btn_sub",
                            "name": "Submit",
                            "frame": { "x": 100, "y": 300, "w": 160, "h": 48 },
                            "kind": { "type": "button", "label": "Submit", "fill": "#2F6FEB" }
                        }
                    ],
                    "layers": feedback_layers_json(),
                    "triggers": [{
                        "when": { "event": "click", "object": "btn_sub" },
                        "action": { "action": "submit_question" }
                    }],
                    "question": {
                        "kind": "fill_in",
                        "prompt": "Bound prompt",
                        "choices": [],
                        "accepted": ["Paris"],
                        "input_object": "entry1",
                        "attempts": 2,
                        "points": 10,
                        "correct_layer": "l_correct",
                        "incorrect_layer": "l_incorrect",
                        "try_again_layer": "l_try_again"
                    }
                },
                {
                    "id": "s_mutate",
                    "title": "Mutate Var",
                    "duration_ms": 5000,
                    "objects": [],
                    "triggers": [{
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "set_variable", "variable": "ans_var", "op": "assign", "value": "OVERWRITTEN" }
                    }]
                },
                results_slide_json("res")
            ]
        }]
    });
    let course: Course = serde_json::from_value(course_json).expect("valid course");
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    let mut bugs: Vec<String> = Vec::new();

    // 1. Submit empty -> AnswerRequired
    let eff = player.handle(&Input::Click {
        object: "btn_sub".into(),
    });
    assert!(eff.iter().any(|e| matches!(e, Effect::AnswerRequired)));

    // 2. Type wrong via SetInputValue -> submit -> try_again_layer shown
    player.handle(&Input::SetInputValue {
        object: "entry1".into(),
        value: Value::Text("Lyon".into()),
    });
    let eff = player.handle(&Input::Click {
        object: "btn_sub".into(),
    });
    assert!(eff.iter().any(|e| matches!(
        e,
        Effect::QuestionAnswered {
            correct: false,
            attempts_left: Some(1),
            ..
        }
    )));
    assert!(
        player
            .state()
            .visible_layers
            .contains(&"l_try_again".to_string())
    );

    // 3. Hide try_again_layer -> check if ans_var AND text_entry are cleared!
    player.handle(&Input::Click {
        object: "btn_try".into(),
    });
    if player.variable("ans_var") != Some(&Value::Text(String::new())) {
        bugs.push(format!(
            "TRY_AGAIN_LEAK: hiding try_again_layer cleared text_entry={:?} but left bound input_object variable ans_var={:?}",
            player.state().text_entry,
            player.variable("ans_var")
        ));
    }
    // Now submit immediately without typing! Should emit AnswerRequired, NOT grade stale "Lyon" and burn attempt 2!
    let eff_stale = player.handle(&Input::Click {
        object: "btn_sub".into(),
    });
    if !eff_stale
        .iter()
        .any(|e| matches!(e, Effect::AnswerRequired))
    {
        bugs.push(format!(
            "TRY_AGAIN_BURNS_ATTEMPT: submitting right after hiding try_again_layer did NOT emit AnswerRequired; instead emitted {eff_stale:?} (locked={})",
            player.question_locked()
        ));
    }

    // 4. Fresh run: answer correctly, jump to s_mutate (overwrites ans_var), then review_quiz!
    let mut p2 = Player::new(&course).expect("player2");
    p2.handle(&Input::Start);
    p2.handle(&Input::SetInputValue {
        object: "entry1".into(),
        value: Value::Text("Paris".into()),
    });
    p2.handle(&Input::Click {
        object: "btn_sub".into(),
    });
    assert!(p2.question_locked());
    // Trying to edit entry1 while locked must be ignored
    p2.handle(&Input::SetInputValue {
        object: "entry1".into(),
        value: Value::Text("Hacked".into()),
    });
    assert_eq!(p2.variable("ans_var"), Some(&Value::Text("Paris".into())));

    // Go to s_mutate -> res -> review_quiz
    p2.handle(&Input::Jump {
        slide: "s_mutate".into(),
    });
    assert_eq!(
        p2.variable("ans_var"),
        Some(&Value::Text("OVERWRITTEN".into()))
    );
    p2.handle(&Input::Jump {
        slide: "res".into(),
    });
    p2.handle(&Input::Click {
        object: "btn_review".into(),
    });
    assert_eq!(p2.current_slide().unwrap().id, "q_bound");
    // Review draws what was submitted, not what the variable holds by now.
    let input = p2
        .current_slide()
        .and_then(|s| s.question.as_ref())
        .and_then(|q| q.input_object.clone())
        .unwrap();
    assert_eq!(p2.reviewed_input_text(&input), Some("Paris"));

    // 5. Check leave-and-return on unlocked bound fill_in!
    let mut p3 = Player::new(&course).expect("player3");
    p3.handle(&Input::Start);
    p3.handle(&Input::SetInputValue {
        object: "entry1".into(),
        value: Value::Text("Paris".into()),
    });
    // Leave before submitting, return
    p3.handle(&Input::Jump {
        slide: "res".into(),
    });
    p3.handle(&Input::Jump {
        slide: "q_bound".into(),
    });
    // Note: variables persist across slides, so ans_var is still "Paris" (consistent with TextEntry)

    println!("AUDIT_02 BUGS ({}):", bugs.len());
    for b in &bugs {
        println!("  - {b}");
    }
    assert!(
        bugs.is_empty(),
        "Found bugs in audit_02:\n{}",
        bugs.join("\n")
    );
}

#[test]
fn audit_03_suspend_cross_build_regrade_numeric_and_word_bank() {
    // Test whether changing numeric_answers or word_bank_text across builds invalidates saved answers!
    let mut bugs: Vec<String> = Vec::new();

    // A) Numeric regrade across builds
    let make_numeric = |build_id: &str, val: f64| -> Course {
        let j = json!({
            "schema_version": 1,
            "id": "c-regrade-num",
            "title": "Numeric Regrade",
            "build_id": build_id,
            "player": { "show_submit": true },
            "scenes": [{
                "id": "sc1",
                "title": "S",
                "slides": [{
                    "id": "s1",
                    "title": "Num",
                    "objects": [],
                    "question": {
                        "kind": "numeric",
                        "prompt": "Enter number",
                        "choices": [],
                        "numeric_answers": [{ "condition": "equal_to", "value": val }]
                    }
                }]
            }]
        });
        serde_json::from_value(j).unwrap()
    };
    let c1 = make_numeric("11111111-1111-1111-1111-111111111111", 42.0);
    let c2 = make_numeric("22222222-2222-2222-2222-222222222222", 99.0);
    let mut p = Player::new(&c1).unwrap();
    p.handle(&Input::Start);
    p.handle(&Input::TextEntered { text: "42".into() });
    p.handle(&Input::Submit);
    assert!(p.state().answers.get("s1").is_some_and(|a| a.correct));
    let sus = encode_suspend(&c1, p.state());
    let (decoded, report) = decode_suspend_report(&c2, &sus).unwrap();
    if decoded.answers.contains_key("s1") {
        bugs.push(format!(
            "SUSPEND_NUMERIC_REGRADE_KEPT_STALE_ANSWER: numeric_answers changed 42 -> 99 across builds, but decode kept old answer (report={report:?})"
        ));
    }

    // B) WordBank regrade across builds
    let make_wb = |build_id: &str, text: &str| -> Course {
        let j = json!({
            "schema_version": 1,
            "id": "c-regrade-wb",
            "title": "WB Regrade",
            "build_id": build_id,
            "player": { "show_submit": true },
            "scenes": [{
                "id": "sc1",
                "title": "S",
                "slides": [{
                    "id": "s1",
                    "title": "WB",
                    "objects": [],
                    "question": {
                        "kind": "word_bank",
                        "prompt": "Fill",
                        "choices": [],
                        "word_bank_text": text,
                        "word_bank_distractors": ["wrong"]
                    }
                }]
            }]
        });
        serde_json::from_value(j).unwrap()
    };
    let wb1 = make_wb("11111111-1111-1111-1111-111111111111", "The {cat} sat.");
    let wb2 = make_wb("22222222-2222-2222-2222-222222222222", "The {dog} ran.");
    let mut pwb = Player::new(&wb1).unwrap();
    pwb.handle(&Input::Start);
    pwb.handle(&Input::WordBankPlaced {
        blank: 0,
        word: Some(0),
    });
    pwb.handle(&Input::Submit);
    assert!(pwb.state().answers.get("s1").is_some_and(|a| a.correct));
    let sus_wb = encode_suspend(&wb1, pwb.state());
    let (decoded_wb, report_wb) = decode_suspend_report(&wb2, &sus_wb).unwrap();
    if decoded_wb.answers.contains_key("s1") {
        bugs.push(format!(
            "SUSPEND_WORD_BANK_REGRADE_KEPT_STALE_ANSWER: word_bank_text changed '{{cat}}' -> '{{dog}}' across builds, but decode kept old answer (report={report_wb:?})"
        ));
    }

    println!("AUDIT_03 BUGS ({}):", bugs.len());
    for b in &bugs {
        println!("  - {b}");
    }
    assert!(
        bugs.is_empty(),
        "Found bugs in audit_03:\n{}",
        bugs.join("\n")
    );
}

#[test]
fn audit_04_typed_answers_decimal_commas_accents_case_spaces_rtl() {
    let mut bugs: Vec<String> = Vec::new();

    // 1. Numeric decimal commas in de-DE, fr-FR, en-US, and edge formats
    for (lang, input, expected) in [
        (Some("de-DE"), "3,14", true),
        (Some("de-DE"), "3.14", true),
        (Some("de-DE"), "  +3,14  ", true),
        (Some("fr-FR"), "3,14", true),
        (Some("en-US"), "3,14", false),
        (Some("en-US"), "3.14", true),
        (Some("de-DE"), "3,14,15", false),
        (Some("de-DE"), "3.14,5", false),
        (Some("de-DE"), ",5", false), // check if ,5 matches 0.5 in de-DE
        (Some("en-US"), "3.14e0", false),
    ] {
        let target = if input == ",5" { 0.5 } else { 3.14 };
        let j = json!({
            "schema_version": 1,
            "id": "num-locale",
            "title": "Num Locale",
            "language": lang,
            "player": { "show_submit": true },
            "scenes": [{
                "id": "sc1",
                "title": "S",
                "slides": [{
                    "id": "s1",
                    "title": "N",
                    "objects": [],
                    "question": {
                        "kind": "numeric",
                        "prompt": "Enter",
                        "choices": [],
                        "numeric_answers": [{ "condition": "equal_to", "value": target }]
                    }
                }]
            }]
        });
        let c: Course = serde_json::from_value(j).unwrap();
        let mut p = Player::new(&c).unwrap();
        p.handle(&Input::Start);
        p.handle(&Input::TextEntered { text: input.into() });
        let eff = p.handle(&Input::Submit);
        let got = eff.iter().find_map(|e| match e {
            Effect::QuestionAnswered { correct, .. } => Some(*correct),
            _ => None,
        });
        // For ",5" in de-DE: check what actually happens!
        if input == ",5" {
            println!("INFO: de-DE ',5' against 0.5 -> {got:?}");
        } else if got != Some(expected) {
            bugs.push(format!(
                "NUMERIC lang={lang:?} input={input:?} expected={expected} got={got:?}"
            ));
        }
    }

    // 2. Fill-in accents (NFC vs NFD), case, spaces, NBSP, RTL Arabic/Hebrew, %var%
    let fill_cases = [
        ("café", "CAFÉ", false, true, "accented case-insensitive"),
        ("café", "CAFÉ", true, false, "accented case-sensitive"),
        (
            "caf\u{00E9}",
            "cafe\u{0301}",
            false,
            true,
            "NFC vs NFD accent normalization",
        ),
        (
            "  Paris  ",
            "Paris",
            false,
            true,
            "leading/trailing ASCII spaces",
        ),
        (
            "\u{00A0}Paris\u{00A0}",
            "Paris",
            false,
            true,
            "leading/trailing NBSP",
        ),
        (
            "New York",
            "New  York",
            false,
            false,
            "extra internal space",
        ),
        (
            "مرحبا بالعالم",
            "  مرحبا بالعالم  ",
            false,
            true,
            "RTL Arabic with spaces",
        ),
        ("שלום עולם", "שלום עולם", false, true, "RTL Hebrew exact"),
        (
            "%score%",
            "%score%",
            false,
            true,
            "literal %var% not expanded",
        ),
        ("straße", "STRASSE", false, true, "German eszett lowercase"),
    ];
    for (accepted, entry, case_sensitive, expected, desc) in fill_cases {
        let j = json!({
            "schema_version": 1,
            "id": "fill-test",
            "title": "Fill Test",
            "player": { "show_submit": true },
            "variables": [{ "name": "score", "value": "999" }],
            "scenes": [{
                "id": "sc1",
                "title": "S",
                "slides": [{
                    "id": "s1",
                    "title": "F",
                    "objects": [],
                    "question": {
                        "kind": "fill_in",
                        "prompt": "Type",
                        "choices": [],
                        "accepted": [accepted],
                        "case_sensitive": case_sensitive
                    }
                }]
            }]
        });
        let c: Course = serde_json::from_value(j).unwrap();
        let mut p = Player::new(&c).unwrap();
        p.handle(&Input::Start);
        p.handle(&Input::TextEntered { text: entry.into() });
        let eff = p.handle(&Input::Submit);
        let got = eff.iter().find_map(|e| match e {
            Effect::QuestionAnswered { correct, .. } => Some(*correct),
            _ => None,
        });
        println!(
            "FILL_IN [{desc}]: accepted={accepted:?} entry={entry:?} -> {got:?} (expected {expected})"
        );
        if got != Some(expected) {
            bugs.push(format!(
                "FILL_IN [{desc}]: expected={expected}, got={got:?}"
            ));
        }
    }

    // 3. Very long answers & caps (short_answer=250, fill_in/essay=2000) with multi-byte unicode
    for (kind, cap) in [
        ("short_answer", 250usize),
        ("essay", 2000usize),
        ("fill_in", 2000usize),
    ] {
        let j = json!({
            "schema_version": 1,
            "id": "cap-test",
            "title": "Cap",
            "scenes": [{
                "id": "sc1",
                "title": "S",
                "slides": [question_slide_json(kind, "s1", 1, json!({}))]
            }]
        });
        let c: Course = serde_json::from_value(j).unwrap();
        let mut p = Player::new(&c).unwrap();
        p.handle(&Input::Start);
        let long: String = "é🎉م".repeat(1000); // 3000 chars, multi-byte
        p.handle(&Input::TextEntered { text: long });
        assert_eq!(
            p.state().text_entry.chars().count(),
            cap,
            "{kind} cap mismatch"
        );
    }

    println!("AUDIT_04 BUGS ({}):", bugs.len());
    for b in &bugs {
        println!("  - {b}");
    }
    assert!(
        bugs.is_empty(),
        "Found bugs in audit_04:\n{}",
        bugs.join("\n")
    );
}

#[test]
fn audit_05_bank_draw_all_14_types_and_scoring_modes_and_practice() {
    // Put all 14 types into a question bank, draw 14, plus 1 practice question + results slide!
    let bank_slides: Vec<Json> = ALL_14_KINDS
        .iter()
        .enumerate()
        .map(|(i, k)| question_slide_json(k, &format!("b_{i}_{k}"), 2, json!({})))
        .collect();
    let course_json = json!({
        "schema_version": 1,
        "id": "audit-bank-14",
        "title": "Bank 14",
        "quiz": { "passing_percent": 50 },
        "player": { "show_bar": true, "show_nav": true, "show_submit": true },
        "banks": [{
            "id": "bk1",
            "title": "All 14 Bank",
            "slides": bank_slides
        }],
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [
                question_slide_json("multiple_choice", "q_practice", 1, json!({ "practice": true, "points": 50 })),
                {
                    "id": "draw_1",
                    "title": "Draw All",
                    "draw": { "bank": "bk1", "count": 14 }
                },
                results_slide_json("res")
            ]
        }]
    });
    let mut course: Course = serde_json::from_value(course_json).unwrap();
    // The player bar shows its Submit only where the slide has none of its own.
    let bank = course.banks.iter_mut().flat_map(|b| &mut b.slides);
    let slides = course.scenes.iter_mut().flat_map(|s| &mut s.slides);
    for slide in bank.chain(slides) {
        slide
            .triggers
            .retain(|t| t.action != coursecraft_course::Action::SubmitQuestion);
    }
    let errs: Vec<_> = course
        .validate()
        .into_iter()
        .filter(|i| i.severity == coursecraft_course::Severity::Error)
        .collect();
    assert!(errs.is_empty(), "bank course errors: {errs:#?}");

    let mut player = Player::with_draw_seed(&course, 42).unwrap();
    player.handle(&Input::Start);

    // Answer practice question right (50 pts - must NOT count in score!)
    assert_eq!(player.current_slide().unwrap().id, "q_practice");
    assert!(player.effective_player().show_submit);
    assert!(!player.effective_player().show_nav);
    player.handle(&Input::SelectChoice {
        choice: "c1".into(),
    });
    // Submit via bar Submit (Input::Submit)
    let eff = player.handle(&Input::Submit);
    assert!(eff.iter().any(|e| matches!(
        e,
        Effect::QuestionAnswered {
            correct: true,
            points: 50,
            ..
        }
    )));
    assert!(player.question_locked());
    assert!(
        !player.effective_player().show_submit,
        "show_submit should turn off when locked"
    );
    assert!(
        player.effective_player().show_nav,
        "show_nav should return when locked"
    );
    assert_eq!(
        player.value("Course.ScorePoints"),
        Some(Value::Number(0.0)),
        "practice question must add 0 to ScorePoints"
    );
    player.handle(&Input::Next);

    // Walk all 14 drawn bank slides and answer every single one via bar Input::Submit!
    let mut seen_kinds = Vec::new();
    for _ in 0..14 {
        let slide = player.current_slide().unwrap();
        let kind_str = match slide.question.as_ref().unwrap().kind {
            QuestionKind::MultipleChoice => "multiple_choice",
            QuestionKind::MultipleResponse => "multiple_response",
            QuestionKind::TrueFalse => "true_false",
            QuestionKind::Likert => "likert",
            QuestionKind::FillIn => "fill_in",
            QuestionKind::Numeric => "numeric",
            QuestionKind::ShortAnswer => "short_answer",
            QuestionKind::Essay => "essay",
            QuestionKind::WordBank => "word_bank",
            QuestionKind::Sequence => "sequence",
            QuestionKind::Matching => "matching",
            QuestionKind::Hotspot => "hotspot",
            QuestionKind::DragDrop => "drag_drop",
            QuestionKind::Freeform => "freeform",
        };
        seen_kinds.push(kind_str);
        assert!(
            player.can_submit(),
            "{kind_str}: bar can_submit should be true before submit"
        );
        answer_correctly(&mut player, kind_str);
        let eff = player.handle(&Input::Submit);
        assert!(
            eff.iter()
                .any(|e| matches!(e, Effect::QuestionAnswered { correct: true, .. })),
            "{kind_str}: bar Input::Submit failed to grade on bank slide: {eff:?}"
        );
        assert!(
            !player.can_submit(),
            "{kind_str}: can_submit must be false while locked/feedback visible"
        );
        player.handle(&Input::Next);
    }
    assert_eq!(seen_kinds.len(), 14);
    assert_eq!(player.current_slide().unwrap().id, "res");
    assert_eq!(
        player.value("Course.ScorePoints"),
        Some(Value::Number(110.0))
    );
    assert_eq!(
        player.value("Course.ScorePercent"),
        Some(Value::Number(100.0))
    );

    // Retry quiz: practice question answer MUST stay, drawn bank questions reset & redraw!
    let prev_seed = player.state().draw_seed;
    player.handle(&Input::Click {
        object: "btn_retry".into(),
    });
    assert_ne!(
        player.state().draw_seed,
        prev_seed,
        "retry should advance draw_seed"
    );
    assert!(
        player.state().answers.contains_key("q_practice"),
        "practice answer must survive retry"
    );
    assert_eq!(
        player.state().answers.len(),
        1,
        "only practice answer should remain after retry"
    );
    // Retry must land on first QUIZ question (not practice!)
    assert_ne!(
        player.current_slide().unwrap().id,
        "q_practice",
        "retry should skip practice question"
    );
}

#[test]
fn audit_06_scoring_per_answer_partial_and_freeform_group_reset() {
    let mut bugs: Vec<String> = Vec::new();

    // 1. Partial scoring across MR, Sequence, Matching, WordBank, Hotspot (both require_all), DragDrop (with distractor)
    let partial_slides = vec![
        question_slide_json(
            "multiple_response",
            "p_mr",
            1,
            json!({ "scoring": "partial", "points": 10 }),
        ),
        question_slide_json(
            "sequence",
            "p_seq",
            1,
            json!({ "scoring": "partial", "points": 9 }),
        ),
        question_slide_json(
            "matching",
            "p_mat",
            1,
            json!({ "scoring": "partial", "points": 9 }),
        ),
        question_slide_json(
            "word_bank",
            "p_wb",
            1,
            json!({ "scoring": "partial", "points": 10 }),
        ),
        question_slide_json(
            "hotspot",
            "p_hs",
            1,
            json!({ "scoring": "partial", "points": 10, "require_all_regions": true }),
        ),
        question_slide_json(
            "drag_drop",
            "p_dd",
            1,
            json!({ "scoring": "partial", "points": 10 }),
        ),
        question_slide_json(
            "multiple_choice",
            "pa_mc",
            1,
            json!({
                "scoring": "per_answer",
                "points": 99, // ignored under per_answer
                "choices": [
                    { "id": "c1", "text": "Best", "correct": true, "points": 20 },
                    { "id": "c2", "text": "Ok", "correct": false, "points": 5 },
                    { "id": "c3", "text": "Bad", "correct": false, "points": -10 }
                ]
            }),
        ),
        results_slide_json("res"),
    ];
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "audit-scoring",
        "title": "Scoring",
        "quiz": { "passing_percent": 40 },
        "scenes": [{ "id": "sc1", "title": "S", "slides": partial_slides }]
    }))
    .unwrap();
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);

    // MR: 1 of 2 correct = 5 pts
    p.handle(&Input::SelectChoice {
        choice: "c1".into(),
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert_eq!(p.state().answers["p_mr"].points, 5);
    p.handle(&Input::Jump {
        slide: "p_seq".into(),
    });

    // Sequence: [s1, s3, s2] -> 1 of 3 in right place = 3 pts
    p.handle(&Input::SequenceMoved {
        choice: "s1".into(),
        to: 0,
    });
    p.handle(&Input::SequenceMoved {
        choice: "s3".into(),
        to: 1,
    });
    p.handle(&Input::SequenceMoved {
        choice: "s2".into(),
        to: 2,
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert_eq!(p.state().answers["p_seq"].points, 3);
    p.handle(&Input::Jump {
        slide: "p_mat".into(),
    });

    // Matching: 1 of 3 right = 3 pts
    p.handle(&Input::MatchSelected {
        left: "p1".into(),
        right: Some("p1".into()),
    });
    p.handle(&Input::MatchSelected {
        left: "p2".into(),
        right: Some("p3".into()),
    });
    p.handle(&Input::MatchSelected {
        left: "p3".into(),
        right: Some("p2".into()),
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert_eq!(p.state().answers["p_mat"].points, 3);
    p.handle(&Input::Jump {
        slide: "p_wb".into(),
    });

    // WordBank: 1 of 2 right = 5 pts
    p.handle(&Input::WordBankPlaced {
        blank: 0,
        word: Some(0),
    });
    p.handle(&Input::WordBankPlaced {
        blank: 1,
        word: Some(2),
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert_eq!(p.state().answers["p_wb"].points, 5);
    p.handle(&Input::Jump {
        slide: "p_hs".into(),
    });

    // Hotspot: 1 of 2 correct regions marked = 5 pts
    p.handle(&Input::HotspotClicked { x: 170.0, y: 230.0 });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert_eq!(p.state().answers["p_hs"].points, 5);
    p.handle(&Input::Jump {
        slide: "p_dd".into(),
    });

    // DragDrop: d1 on t1 (right), d2 not dropped, d_dist on t2 (cancels 1 right!) -> 0 pts!
    p.handle(&Input::DragDropped {
        item: "d1".into(),
        target: Some("t1".into()),
        x: 520.0,
        y: 210.0,
    });
    p.handle(&Input::DragDropped {
        item: "d_dist".into(),
        target: Some("t2".into()),
        x: 520.0,
        y: 330.0,
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert_eq!(p.state().answers["p_dd"].points, 0);
    p.handle(&Input::Jump {
        slide: "pa_mc".into(),
    });

    // PerAnswer MC: pick c2 (+5 pts, wrong!)
    p.handle(&Input::SelectChoice {
        choice: "c2".into(),
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert_eq!(p.state().answers["pa_mc"].correct, false);
    assert_eq!(p.state().answers["pa_mc"].points, 5);

    // Results: total raw = 5+3+3+5+5+0+5 = 26, max = 10+9+9+10+10+10+20 = 78 -> floor(26*100/78) = 33%
    p.handle(&Input::Jump {
        slide: "res".into(),
    });
    assert_eq!(p.value("Course.ScorePoints"), Some(Value::Number(26.0)));
    assert_eq!(p.value("Course.ScorePercent"), Some(Value::Number(33.0)));
    assert_eq!(p.value("Quiz.Passed"), Some(Value::Bool(false)));

    // 2. Check freeform with interactive group initial_state != "normal" on retry_quiz / try_again!
    let ff_group_course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "ff-grp",
        "title": "FF Group",
        "scenes": [{
            "id": "sc1",
            "title": "S",
            "slides": [
                {
                    "id": "q_ff",
                    "title": "FF",
                    "groups": [{ "id": "g1", "name": "Card", "interactive": true, "initial_state": "custom_start" }],
                    "objects": [
                        {
                            "id": "m1",
                            "name": "M1",
                            "group": "g1",
                            "frame": { "x": 100, "y": 200, "w": 120, "h": 60 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                            "states": [
                                { "name": "custom_start", "fill": "#999999" },
                                { "name": "selected", "fill": "#22AA44" }
                            ]
                        },
                        {
                            "id": "btn_sub",
                            "name": "Submit",
                            "frame": { "x": 300, "y": 200, "w": 120, "h": 48 },
                            "kind": { "type": "button", "label": "Submit", "fill": "#2F6FEB" }
                        }
                    ],
                    "layers": feedback_layers_json(),
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "g1" },
                            "action": { "action": "change_state", "object": "g1", "state": "selected" }
                        },
                        {
                            "when": { "event": "click", "object": "btn_sub" },
                            "action": { "action": "submit_question" }
                        }
                    ],
                    "question": {
                        "kind": "freeform",
                        "prompt": "Pick card",
                        "choices": [],
                        "attempts": 2,
                        "correct_when": { "object_state": { "object": "g1", "state": "selected", "is": true } },
                        "correct_layer": "l_correct",
                        "incorrect_layer": "l_incorrect",
                        "try_again_layer": "l_try_again"
                    }
                },
                results_slide_json("res")
            ]
        }]
    })).unwrap();
    let mut pg = Player::new(&ff_group_course).unwrap();
    pg.handle(&Input::Start);
    assert_eq!(pg.object_state("g1"), Some("custom_start"));
    pg.handle(&Input::Click {
        object: "g1".into(),
    });
    assert_eq!(pg.object_state("g1"), Some("selected"));
    pg.handle(&Input::Click {
        object: "btn_sub".into(),
    });
    pg.handle(&Input::Jump {
        slide: "res".into(),
    });
    pg.handle(&Input::Click {
        object: "btn_retry".into(),
    });
    if pg.object_state("g1") != Some("custom_start") {
        bugs.push(format!(
            "FREEFORM_GROUP_RETRY_STATE: interactive group g1 had initial_state='custom_start' but retry_quiz reset it to {:?}",
            pg.object_state("g1")
        ));
    }

    println!("AUDIT_06 BUGS ({}):", bugs.len());
    for b in &bugs {
        println!("  - {b}");
    }
    assert!(
        bugs.is_empty(),
        "Found bugs in audit_06:\n{}",
        bugs.join("\n")
    );
}

#[test]
fn audit_07_shuffle_stability_and_sequence_reshuffle() {
    let mut bugs: Vec<String> = Vec::new();
    // MC with shuffle: true -> must stay stable across revisit, try-again, review, and suspend/resume (even WITHOUT banks!)
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "audit-shuffle",
        "title": "Shuffle",
        "scenes": [{
            "id": "sc1",
            "title": "S",
            "slides": [
                question_slide_json("multiple_choice", "q_mc", 2, json!({
                    "shuffle": true,
                    "choices": [
                        { "id": "c1", "text": "A", "correct": true },
                        { "id": "c2", "text": "B", "correct": false },
                        { "id": "c3", "text": "C", "correct": false },
                        { "id": "c4", "text": "D", "correct": false },
                        { "id": "c5", "text": "E", "correct": false }
                    ]
                })),
                question_slide_json("sequence", "q_seq", 2, json!({})),
                question_slide_json("matching", "q_mat", 2, json!({})),
                question_slide_json("word_bank", "q_wb", 2, json!({})),
                results_slide_json("res")
            ]
        }]
    }))
    .unwrap();

    let mut p = Player::with_draw_seed(&course, 12345).unwrap();
    p.handle(&Input::Start);
    let initial_order = p.choice_order();
    assert_eq!(initial_order.len(), 5);
    // Wrong attempt 1 -> try again -> order stays same
    p.handle(&Input::SelectChoice {
        choice: "c2".into(),
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    p.handle(&Input::Click {
        object: "btn_try".into(),
    });
    assert_eq!(
        p.choice_order(),
        initial_order,
        "MC shuffle changed after try again"
    );
    // Answer right
    p.handle(&Input::SelectChoice {
        choice: "c1".into(),
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    // Leave and return
    p.handle(&Input::Jump {
        slide: "res".into(),
    });
    p.handle(&Input::Jump {
        slide: "q_mc".into(),
    });
    assert_eq!(
        p.choice_order(),
        initial_order,
        "MC shuffle changed on revisit"
    );
    // Suspend and resume -> cc2 always stores draw_seed
    let sus = encode_suspend(&course, p.state());
    let (dec, _) = decode_suspend_report(&course, &sus).unwrap();
    let mut pr = Player::resume(&course, dec).unwrap();
    pr.handle(&Input::Start);
    assert_eq!(
        pr.choice_order(),
        initial_order,
        "MC shuffle changed after suspend/resume"
    );

    // Sequence: initial order must NOT equal authored [s1, s2, s3]
    p.handle(&Input::Jump {
        slide: "q_seq".into(),
    });
    let seq0 = p.sequence_order().to_vec();
    assert_ne!(
        seq0,
        vec!["s1", "s2", "s3"],
        "Sequence started already in correct order"
    );
    // Wrong attempt 1 -> reshuffles (still not authored order)
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    let seq1 = p.sequence_order().to_vec();
    assert_ne!(
        seq1,
        vec!["s1", "s2", "s3"],
        "Sequence reshuffled to authored order on attempt 2"
    );

    // Matching: right options shuffle, and change on attempt 2
    p.handle(&Input::Jump {
        slide: "q_mat".into(),
    });
    let mat0 = p.matching_options();
    assert_eq!(mat0.len(), 3);

    // WordBank: bank order shuffles on entry, reshuffles on wrong attempt 1
    p.handle(&Input::Jump {
        slide: "q_wb".into(),
    });
    let wb0 = p.word_bank_order().to_vec();
    assert_eq!(wb0.len(), 4);

    // Unused helper warning check
    let _ = (
        &mut bugs,
        Choice {
            id: String::new(),
            text: String::new(),
            correct: false,
            points: 0,
            frame: None,
            object: None,
            feedback_layer: None,
            picture: None,
        },
    );
    let _ = (
        Condition::All(vec![]),
        DragItem {
            item: String::new(),
            target: None,
        },
        HotspotRegion {
            id: String::new(),
            shape: HotspotShape::Rect,
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            correct: true,
            label: String::new(),
        },
        MatchPair {
            id: String::new(),
            left: String::new(),
            right: String::new(),
        },
        NumericAnswer {
            condition: NumericCondition::EqualTo,
            value: 0.0,
            upper: None,
            tolerance: None,
        },
        ObjectFeedback {
            object: String::new(),
            layer: String::new(),
        },
        QuestionKind::FillIn,
        RevisitMode::Auto,
        Scoring::AllOrNothing,
        std::any::type_name::<Question>(),
        std::any::type_name::<Slide>(),
    );
}

#[test]
fn audit_08_revisit_reset_review_drag_initial_state_freeform_try_again_and_timing() {
    let mut bugs: Vec<String> = Vec::new();

    // 1. Freeform with revisit: "reset" + review_quiz -> seed_slide_states runs BEFORE `if reviewing`, wiping learner's pick!
    // 2. DragDrop with revisit: "reset" + drop_states_on_submit: true + review_quiz -> wipes drop_correct in review!
    // 3. DragDrop with custom initial_state ("idle_custom") -> try_again hide & retry_quiz hardcode "normal"!
    // 4. Freeform wrong pick + try_again_layer hide -> ff_wrong stays "selected"!
    let course: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "audit-08",
        "title": "Audit 08",
        "quiz": { "passing_percent": 70 },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [
                {
                    "id": "q_ff_reset",
                    "title": "FF Reset",
                    "revisit": "reset",
                    "objects": [
                        {
                            "id": "ff_right", "name": "Right",
                            "frame": { "x": 100, "y": 200, "w": 120, "h": 60 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                            "states": [{ "name": "selected", "fill": "#22AA44" }]
                        },
                        {
                            "id": "ff_wrong", "name": "Wrong",
                            "frame": { "x": 300, "y": 200, "w": 120, "h": 60 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                            "states": [{ "name": "selected", "fill": "#CC3333" }]
                        },
                        {
                            "id": "btn_submit", "name": "Submit",
                            "frame": { "x": 1000, "y": 620, "w": 160, "h": 48 },
                            "kind": { "type": "button", "label": "Submit", "fill": "#2F6FEB" }
                        }
                    ],
                    "layers": feedback_layers_json(),
                    "triggers": [{ "when": { "event": "click", "object": "btn_submit" }, "action": { "action": "submit_question" } }],
                    "question": {
                        "kind": "freeform",
                        "prompt": "Pick Right",
                        "choices": [],
                        "attempts": 2,
                        "points": 10,
                        "correct_layer": "l_correct",
                        "incorrect_layer": "l_incorrect",
                        "try_again_layer": "l_try_again",
                        "correct_when": { "object_state": { "object": "ff_right", "state": "selected", "is": true } }
                    }
                },
                {
                    "id": "q_dd_reset",
                    "title": "DD Reset",
                    "revisit": "reset",
                    "objects": [
                        {
                            "id": "d1", "name": "D1",
                            "frame": { "x": 100, "y": 200, "w": 120, "h": 60 },
                            "initial_state": "idle_custom",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                            "states": [
                                { "name": "idle_custom", "fill": "#888888" },
                                { "name": "drop_correct", "fill": "#22AA44" },
                                { "name": "drop_incorrect", "fill": "#CC3333" }
                            ]
                        },
                        {
                            "id": "t1", "name": "T1",
                            "frame": { "x": 500, "y": 200, "w": 160, "h": 80 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" }
                        },
                        {
                            "id": "t2", "name": "T2",
                            "frame": { "x": 500, "y": 340, "w": 160, "h": 80 },
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" }
                        },
                        {
                            "id": "btn_submit", "name": "Submit",
                            "frame": { "x": 1000, "y": 620, "w": 160, "h": 48 },
                            "kind": { "type": "button", "label": "Submit", "fill": "#2F6FEB" }
                        }
                    ],
                    "layers": feedback_layers_json(),
                    "triggers": [{ "when": { "event": "click", "object": "btn_submit" }, "action": { "action": "submit_question" } }],
                    "question": {
                        "kind": "drag_drop",
                        "prompt": "Drag D1 to T1",
                        "choices": [],
                        "attempts": 2,
                        "points": 10,
                        "drop_states_on_submit": true,
                        "correct_layer": "l_correct",
                        "incorrect_layer": "l_incorrect",
                        "try_again_layer": "l_try_again",
                        "drag_items": [{ "item": "d1", "target": "t1" }],
                        "drop_targets": ["t1", "t2"]
                    }
                },
                results_slide_json("res")
            ]
        }]
    }))
    .unwrap();

    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);

    // Test 4: Freeform wrong pick -> try_again -> hide try_again -> ff_wrong stuck in "selected"!
    p.handle(&Input::Click {
        object: "ff_wrong".into(),
    });
    assert_eq!(p.object_state("ff_wrong"), Some("selected"));
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert!(
        p.state()
            .visible_layers
            .contains(&"l_try_again".to_string())
    );
    p.handle(&Input::Click {
        object: "btn_try".into(),
    });
    if p.object_state("ff_wrong") == Some("selected") {
        bugs.push(
            "FREEFORM_TRY_AGAIN_STUCK_DISTRACTOR: hiding try_again_layer left wrong pick ff_wrong in state 'selected' because it is not in correct_when/object_feedback".into(),
        );
    }
    // Now pick ff_right and submit correctly
    p.handle(&Input::Click {
        object: "ff_right".into(),
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert!(p.question_locked());

    // Test 3: DragDrop custom initial_state ("idle_custom") + try_again -> resets to "normal" instead of "idle_custom"!
    p.handle(&Input::Jump {
        slide: "q_dd_reset".into(),
    });
    assert_eq!(p.object_state("d1"), Some("idle_custom"));
    p.handle(&Input::DragDropped {
        item: "d1".into(),
        target: Some("t2".into()),
        x: 520.0,
        y: 350.0,
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert_eq!(p.object_state("d1"), Some("drop_incorrect"));
    p.handle(&Input::Click {
        object: "btn_try".into(),
    });
    if p.object_state("d1") != Some("idle_custom") {
        bugs.push(format!(
            "DRAG_DROP_TRY_AGAIN_IGNORES_INITIAL_STATE: hiding try_again_layer reset d1 to {:?} instead of its initial_state 'idle_custom'",
            p.object_state("d1")
        ));
    }
    // Now drop correctly on t1 and submit
    p.handle(&Input::DragDropped {
        item: "d1".into(),
        target: Some("t1".into()),
        x: 520.0,
        y: 210.0,
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert_eq!(p.object_state("d1"), Some("drop_correct"));

    // Test 1 & 2: Go to results -> Review Quiz -> check revisit:"reset" slides in review mode!
    p.handle(&Input::Jump {
        slide: "res".into(),
    });
    p.handle(&Input::Click {
        object: "btn_review".into(),
    });
    assert!(p.is_reviewing());
    assert_eq!(p.current_slide().unwrap().id, "q_ff_reset");
    if p.object_state("ff_right") != Some("selected") {
        bugs.push(format!(
            "FREEFORM_REVISIT_RESET_WIPES_REVIEW: entering revisit:'reset' Freeform slide in review mode wiped ff_right from 'selected' to {:?}",
            p.object_state("ff_right")
        ));
    }
    p.handle(&Input::Next);
    assert_eq!(p.current_slide().unwrap().id, "q_dd_reset");
    if p.object_state("d1") != Some("drop_correct") {
        bugs.push(format!(
            "DRAG_DROP_REVISIT_RESET_WIPES_REVIEW_STATE: entering revisit:'reset' DragDrop slide in review mode wiped d1 from 'drop_correct' to {:?}",
            p.object_state("d1")
        ));
    }

    // Test 3b: Retry quiz -> check d1's initial_state after retry!
    p.handle(&Input::Jump {
        slide: "res".into(),
    });
    p.handle(&Input::Click {
        object: "btn_retry".into(),
    });
    p.handle(&Input::Jump {
        slide: "q_dd_reset".into(),
    });
    if p.object_state("d1") != Some("idle_custom") {
        bugs.push(format!(
            "DRAG_DROP_RETRY_IGNORES_INITIAL_STATE: retry_quiz reset d1 to {:?} instead of 'idle_custom'",
            p.object_state("d1")
        ));
    }

    // Test 5: Question timing window + WordBank reuse + DragDrop return_if_wrong & one_per_target=false & snap_to_center=false + Hotspot require_all_regions=false & marker removal!
    let c_feat: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "audit-08-feat",
        "title": "Features",
        "scenes": [{
            "id": "sc1",
            "title": "S",
            "slides": [
                {
                    "id": "s_timing",
                    "title": "Timed MC",
                    "duration_ms": 6000,
                    "objects": [{ "id": "btn_submit", "name": "Submit", "frame": { "x": 100, "y": 600, "w": 120, "h": 48 }, "kind": { "type": "button", "label": "Submit", "fill": "#2F6FEB" } }],
                    "triggers": [{ "when": { "event": "click", "object": "btn_submit" }, "action": { "action": "submit_question" } }],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Timed",
                        "timing": { "start_ms": 2000, "end_ms": 4000 },
                        "choices": [
                            { "id": "c1", "text": "Yes", "correct": true },
                            { "id": "c2", "text": "No", "correct": false }
                        ]
                    }
                },
                {
                    "id": "s_wb_reuse",
                    "title": "WB Reuse",
                    "objects": [{ "id": "btn_submit", "name": "Submit", "frame": { "x": 100, "y": 600, "w": 120, "h": 48 }, "kind": { "type": "button", "label": "Submit", "fill": "#2F6FEB" } }],
                    "triggers": [{ "when": { "event": "click", "object": "btn_submit" }, "action": { "action": "submit_question" } }],
                    "question": {
                        "kind": "word_bank",
                        "prompt": "Reuse",
                        "choices": [],
                        "word_bank_text": "{go} and {go}.",
                        "word_bank_distractors": ["stop"],
                        "word_bank_reuse": true
                    }
                },
                {
                    "id": "s_dd_opts",
                    "title": "DD Opts",
                    "objects": [
                        { "id": "d1", "name": "D1", "frame": { "x": 100, "y": 100, "w": 80, "h": 40 }, "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" } },
                        { "id": "d2", "name": "D2", "frame": { "x": 100, "y": 200, "w": 80, "h": 40 }, "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" } },
                        { "id": "t1", "name": "T1", "frame": { "x": 400, "y": 100, "w": 120, "h": 80 }, "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" } },
                        { "id": "t2", "name": "T2", "frame": { "x": 400, "y": 220, "w": 120, "h": 80 }, "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" } },
                        { "id": "btn_submit", "name": "Submit", "frame": { "x": 100, "y": 600, "w": 120, "h": 48 }, "kind": { "type": "button", "label": "Submit", "fill": "#2F6FEB" } }
                    ],
                    "triggers": [{ "when": { "event": "click", "object": "btn_submit" }, "action": { "action": "submit_question" } }],
                    "question": {
                        "kind": "drag_drop",
                        "prompt": "DD Opts",
                        "choices": [],
                        "return_if_wrong": true,
                        "one_per_target": false,
                        "snap_to_center": false,
                        "drag_items": [
                            { "item": "d1", "target": "t1" },
                            { "item": "d2", "target": "t1" }
                        ],
                        "drop_targets": ["t1", "t2"]
                    }
                },
                {
                    "id": "s_hs_any",
                    "title": "HS Any",
                    "objects": [
                        { "id": "hs_img", "name": "Img", "frame": { "x": 100, "y": 100, "w": 400, "h": 300 }, "kind": { "type": "image", "src": "img.png", "alt": "Img" } },
                        { "id": "btn_submit", "name": "Submit", "frame": { "x": 100, "y": 600, "w": 120, "h": 48 }, "kind": { "type": "button", "label": "Submit", "fill": "#2F6FEB" } }
                    ],
                    "triggers": [{ "when": { "event": "click", "object": "btn_submit" }, "action": { "action": "submit_question" } }],
                    "question": {
                        "kind": "hotspot",
                        "prompt": "HS Any",
                        "choices": [],
                        "hotspot_image": "hs_img",
                        "markers": 2,
                        "require_all_regions": false,
                        "regions": [
                            { "id": "r1", "shape": "rect", "x": 120, "y": 120, "w": 80, "h": 80, "correct": true },
                            { "id": "r2", "shape": "rect", "x": 260, "y": 120, "w": 80, "h": 80, "correct": true }
                        ]
                    }
                }
            ]
        }]
    }))
    .unwrap();
    let mut pf = Player::new(&c_feat).unwrap();
    pf.handle(&Input::Start);
    // Before start_ms (0 < 2000) -> warns and does not select
    let e_early = pf.handle(&Input::SelectChoice {
        choice: "c1".into(),
    });
    assert!(e_early.iter().any(|e| matches!(e, Effect::Warning { .. })));
    assert!(pf.state().selected.is_empty());
    // Inside window (2500) -> selects
    pf.handle(&Input::Tick { ms: 2500 });
    pf.handle(&Input::SelectChoice {
        choice: "c1".into(),
    });
    assert!(pf.state().selected.contains("c1"));
    // After end_ms (4500) -> warns
    pf.handle(&Input::Tick { ms: 2000 });
    let e_late = pf.handle(&Input::SelectChoice {
        choice: "c2".into(),
    });
    assert!(e_late.iter().any(|e| matches!(e, Effect::Warning { .. })));

    // WordBank reuse: same index 0 placed in blank 0 and blank 1
    pf.handle(&Input::Jump {
        slide: "s_wb_reuse".into(),
    });
    pf.handle(&Input::WordBankPlaced {
        blank: 0,
        word: Some(0),
    });
    pf.handle(&Input::WordBankPlaced {
        blank: 1,
        word: Some(0),
    });
    assert_eq!(pf.word_bank_fill(0), Some(0));
    assert_eq!(pf.word_bank_fill(1), Some(0));
    let e_wb = pf.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert!(
        e_wb.iter()
            .any(|e| matches!(e, Effect::QuestionAnswered { correct: true, .. }))
    );

    // DragDrop return_if_wrong + one_per_target: false + snap_to_center: false
    pf.handle(&Input::Jump {
        slide: "s_dd_opts".into(),
    });
    // Drop d1 on wrong target t2 -> returns immediately, drop not recorded
    pf.handle(&Input::DragDropped {
        item: "d1".into(),
        target: Some("t2".into()),
        x: 410.0,
        y: 230.0,
    });
    assert!(pf.state().drops.is_empty());
    // Drop both d1 and d2 on t1 with custom positions (snap_to_center: false)
    pf.handle(&Input::DragDropped {
        item: "d1".into(),
        target: Some("t1".into()),
        x: 412.0,
        y: 115.0,
    });
    pf.handle(&Input::DragDropped {
        item: "d2".into(),
        target: Some("t1".into()),
        x: 430.0,
        y: 125.0,
    });
    assert_eq!(pf.state().drops.get("d1").map(String::as_str), Some("t1"));
    assert_eq!(pf.state().drops.get("d2").map(String::as_str), Some("t1"));
    assert_eq!(pf.state().object_offsets.get("d1"), Some(&(312.0, 15.0)));
    let e_dd = pf.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert!(
        e_dd.iter()
            .any(|e| matches!(e, Effect::QuestionAnswered { correct: true, .. }))
    );

    // Hotspot require_all_regions: false + marker removal
    pf.handle(&Input::Jump {
        slide: "s_hs_any".into(),
    });
    pf.handle(&Input::HotspotClicked { x: 150.0, y: 150.0 });
    pf.handle(&Input::HotspotClicked { x: 450.0, y: 350.0 }); // outside region
    pf.handle(&Input::HotspotMarkerRemoved { index: 1 }); // remove stray
    assert_eq!(pf.state().hotspot_markers.len(), 1);
    let e_hs = pf.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert!(
        e_hs.iter()
            .any(|e| matches!(e, Effect::QuestionAnswered { correct: true, .. }))
    );

    println!("AUDIT_08 BUGS ({}):", bugs.len());
    for b in &bugs {
        println!("  - {b}");
    }
    assert!(
        bugs.is_empty(),
        "Found bugs in audit_08:\n{}",
        bugs.join("\n")
    );
}
