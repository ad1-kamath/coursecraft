//! M76: the `restart_course` action.

use crate::{Effect, Input, MediaOp, Player};
use coursecraft_course::{BACKGROUND_AUDIO_ID, Course, Value};

fn click(object: &str) -> Input {
    Input::Click {
        object: object.into(),
    }
}

fn button(id: &str, y: f32) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "kind": { "type": "button", "label": id },
        "frame": { "x": 0.0, "y": y, "w": 100.0, "h": 40.0 }
    })
}

fn on_click(object: &str, action: serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "when": { "event": "click", "object": object }, "action": action })
}

fn restart() -> serde_json::Value {
    serde_json::json!({ "action": "restart_course" })
}

/// s1 (start) → s2 (question) → s3 (review) and a lightbox slide `lb`. Every slide has a
/// `restart` button; s1's restart click also sets `after` in a second trigger.
fn restart_course(background: bool) -> Course {
    let mut json = serde_json::json!({
        "schema_version": 1,
        "id": "restart",
        "title": "Restart",
        "quiz": { "passing_percent": 50 },
        "variables": [
            { "name": "count", "value": 3 },
            { "name": "after", "value": false }
        ],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                {
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 5000,
                    "objects": [button("next", 0.0), button("restart", 50.0), button("set", 100.0), button("box", 150.0)],
                    "triggers": [
                        on_click("next", serde_json::json!({ "action": "jump_to_slide", "target": "next" })),
                        on_click("restart", restart()),
                        on_click("restart", serde_json::json!({ "action": "set_variable", "variable": "after", "op": "assign", "value": true })),
                        on_click("set", serde_json::json!({ "action": "set_variable", "variable": "count", "op": "assign", "value": 9 })),
                        on_click("box", serde_json::json!({ "action": "lightbox_slide", "slide": "lb" }))
                    ]
                },
                {
                    "id": "s2",
                    "title": "Question",
                    "duration_ms": 5000,
                    "objects": [button("next", 0.0), button("restart", 50.0), button("submit", 100.0), button("set", 150.0)],
                    "question": {
                        "kind": "multiple_choice", "prompt": "Pick b.", "points": 10, "attempts": 2,
                        "choices": [
                            { "id": "a", "text": "A" },
                            { "id": "b", "text": "B", "correct": true }
                        ]
                    },
                    "triggers": [
                        on_click("next", serde_json::json!({ "action": "jump_to_slide", "target": "next" })),
                        on_click("restart", restart()),
                        on_click("submit", serde_json::json!({ "action": "submit_question" })),
                        on_click("set", serde_json::json!({ "action": "set_variable", "variable": "count", "op": "assign", "value": 9 }))
                    ]
                },
                {
                    "id": "s3",
                    "title": "Results",
                    "duration_ms": 5000,
                    "objects": [button("restart", 50.0), button("review", 100.0), button("results", 150.0)],
                    "triggers": [
                        on_click("restart", restart()),
                        on_click("review", serde_json::json!({ "action": "review_quiz" })),
                        on_click("results", serde_json::json!({ "action": "submit_results" }))
                    ]
                },
                {
                    "id": "lb",
                    "title": "Box",
                    "duration_ms": 5000,
                    "objects": [button("restart_in_box", 50.0)],
                    "triggers": [on_click("restart_in_box", restart())]
                }
            ]
        }]
    });
    if background && let Some(map) = json.as_object_mut() {
        map.insert(
            "background_audio".into(),
            serde_json::json!({ "src": "music.mp3", "volume": 0.5, "loop": true }),
        );
    }
    Course::from_json(&json.to_string()).expect("course")
}

/// Visit s1, s2 (answer, set `count`), s3 (submit results).
fn play_through(p: &mut Player<'_>) {
    p.handle(&Input::Start);
    p.handle(&click("next"));
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit"));
    p.handle(&click("set"));
    p.handle(&click("next"));
    p.handle(&click("results"));
}

fn position(fx: &[Effect], wanted: &Effect) -> Option<usize> {
    fx.iter().position(|effect| effect == wanted)
}

#[test]
fn restart_clears_progress_and_returns_to_start() {
    let c = restart_course(false);
    let mut p = Player::new(&c).expect("player");
    play_through(&mut p);
    assert_eq!(p.value("count"), Some(Value::Number(9.0)));
    assert_eq!(p.value("Quiz.Attempts"), Some(Value::Number(1.0)));
    assert!(!p.state().answers.is_empty());

    let fx = p.handle(&click("restart"));
    let restarted = position(&fx, &Effect::Restarted).expect("Restarted");
    let entered = position(&fx, &Effect::SlideEntered { slide: "s1".into() }).expect("s1 entered");
    assert!(restarted < entered, "{fx:?}");
    assert_eq!(p.state().slide, 0);
    assert_eq!(p.state().visited.len(), 1);
    assert!(p.state().visited.contains("s1"));
    assert_eq!(p.value("count"), Some(Value::Number(3.0)));
    assert!(p.state().answers.is_empty());
    assert_eq!(p.value("Quiz.Attempts"), Some(Value::Number(0.0)));
    assert!(p.state().started);
    assert!(!p.state().exited);
    assert!(p.state().visit_history.is_empty());
}

#[test]
fn restart_keeps_playback_speed_and_time_spent() {
    let c = restart_course(false);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.set_speed(1.5);
    p.handle(&Input::Tick { ms: 400 });
    p.handle(&click("next"));
    p.handle(&Input::Tick { ms: 300 });
    let speed = p.state().speed_quarters;
    let carry = p.state().speed_carry;
    let spent = p.state().time_spent.clone();
    assert_ne!(speed, 0);
    p.handle(&click("restart"));
    assert_eq!(p.state().speed_quarters, speed);
    assert_eq!(p.state().speed_carry, carry);
    assert_eq!(p.state().time_spent, spent);
}

#[test]
fn restart_ends_the_event() {
    let c = restart_course(false);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("restart"));
    assert_eq!(p.value("after"), Some(Value::Bool(false)));
}

#[test]
fn restart_from_a_lightbox_closes_it_first() {
    let c = restart_course(false);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("box"));
    assert!(p.state().lightbox.is_some());
    let fx = p.handle(&click("restart_in_box"));
    let closed = position(&fx, &Effect::LightboxClosed { slide: "lb".into() }).expect("closed");
    let restarted = position(&fx, &Effect::Restarted).expect("Restarted");
    assert!(closed < restarted, "{fx:?}");
    assert!(p.state().lightbox.is_none());
    assert_eq!(p.state().slide, 0);
    assert!(position(&fx, &Effect::SlideEntered { slide: "s1".into() }).is_some());
}

#[test]
fn restart_during_review_leaves_review() {
    let c = restart_course(false);
    let mut p = Player::new(&c).expect("player");
    play_through(&mut p);
    p.handle(&click("review"));
    assert!(p.state().reviewing_from.is_some());
    // Review shows s2; its restart button restarts the course.
    let fx = p.handle(&click("restart"));
    let left = position(&fx, &Effect::ReviewChanged { reviewing: false }).expect("left review");
    let restarted = position(&fx, &Effect::Restarted).expect("Restarted");
    assert!(left < restarted, "{fx:?}");
    assert!(p.state().reviewing_from.is_none());
    assert!(p.state().review_answers.is_empty());
    assert_eq!(p.value("Quiz.Reviewing"), Some(Value::Bool(false)));
}

#[test]
fn restart_stops_background_audio_then_it_starts_again_as_at_launch() {
    let c = restart_course(true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(p.is_media_playing(BACKGROUND_AUDIO_ID));
    let fx = p.handle(&click("restart"));
    let stop = position(
        &fx,
        &Effect::Media {
            object: BACKGROUND_AUDIO_ID.into(),
            op: MediaOp::Stop,
        },
    )
    .expect("stop");
    let restarted = position(&fx, &Effect::Restarted).expect("Restarted");
    let play = position(
        &fx,
        &Effect::Media {
            object: BACKGROUND_AUDIO_ID.into(),
            op: MediaOp::Play,
        },
    )
    .expect("play again");
    assert!(stop < restarted && restarted < play, "{fx:?}");
    assert!(p.is_media_playing(BACKGROUND_AUDIO_ID));
}

#[test]
fn restart_in_preview_subset_goes_to_the_subset_start() {
    let c = restart_course(false);
    let subset = vec!["s2".to_owned(), "s3".to_owned()];
    let mut p = Player::with_preview_subset(&c, 0, &subset).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("next"));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s3"));
    let fx = p.handle(&click("restart"));
    assert!(fx.contains(&Effect::Restarted), "{fx:?}");
    assert!(fx.contains(&Effect::SlideEntered { slide: "s2".into() }));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
    assert!(!p.take_preview_boundary());
}

#[test]
fn restart_keeps_draw_seed() {
    let c = restart_course(false);
    let mut p = Player::with_draw_seed(&c, 77).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("restart"));
    assert_eq!(p.state().draw_seed, 77);
}

#[test]
fn restart_round_trips_as_an_effect() {
    let json = serde_json::to_string(&Effect::Restarted).expect("serialize");
    assert_eq!(json, r#"{"effect":"restarted"}"#);
}
