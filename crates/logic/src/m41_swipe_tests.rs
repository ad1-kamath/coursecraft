//! M41: touch-swipe navigation. A swipe is the Next/Previous button plus its
//! own switch, so every case here compares it with the button it stands in
//! for: same gates, same jump, same slide-entry triggers.

use coursecraft_course::{Course, SlidePlayerOverrides};
use serde_json::json;

use crate::{BlockReason, Effect, Input, Player, Trace, TraceOutcome};

fn slide_entered(id: &str) -> Effect {
    Effect::SlideEntered { slide: id.into() }
}

fn warned(effects: &[Effect]) -> bool {
    effects.iter().any(|e| matches!(e, Effect::Warning { .. }))
}

/// Three slides; entering `s2` sets `reached`, and `btn_open` on `s1` opens
/// `s3` as a lightbox.
fn swipe_course(player: serde_json::Value) -> Course {
    let json = json!({
        "schema_version": 1,
        "id": "swipe-test",
        "title": "Swipe Test",
        "variables": [
            { "name": "flag", "value": false },
            { "name": "reached", "value": false }
        ],
        "player": player,
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 2000,
                    "objects": [{
                        "id": "btn_open",
                        "kind": { "type": "button", "label": "Open" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 50.0 }
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "btn_open" },
                        "action": { "action": "lightbox_slide", "slide": "s3" }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 2000,
                    "triggers": [{
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "set_variable", "variable": "reached", "value": true }
                    }]
                },
                { "id": "s3", "title": "Slide 3", "duration_ms": 2000 }
            ]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid swipe course")
}

fn started(course: &Course) -> Player<'_> {
    let mut p = Player::new(course).expect("player");
    p.handle(&Input::Start);
    p
}

fn current<'a, 'c>(p: &'a Player<'c>) -> &'a str {
    p.current_slide().map_or("", |s| s.id.as_str())
}

#[test]
fn swipe_next_and_previous_work_by_default_and_fire_entry_triggers() {
    let course = swipe_course(json!({}));
    let mut p = started(&course);
    assert!(p.can_swipe_next());
    assert!(p.can_swipe_previous());
    let fx = p.handle(&Input::SwipeNext);
    assert!(fx.contains(&slide_entered("s2")), "{fx:?}");
    assert_eq!(
        p.variable("reached"),
        Some(&crate::Value::Bool(true)),
        "the slide-entry trigger fires for a swipe, as for the button"
    );
    let fx = p.handle(&Input::SwipePrevious);
    assert!(fx.contains(&slide_entered("s1")), "{fx:?}");
}

#[test]
fn swipe_fires_exactly_like_the_button() {
    let course = swipe_course(json!({}));
    let mut by_button = started(&course);
    let mut by_swipe = started(&course);
    let button_fx = by_button.handle(&Input::Next);
    let swipe_fx = by_swipe.handle(&Input::SwipeNext);
    assert_eq!(swipe_fx, button_fx);
    let button_fx = by_button.handle(&Input::Previous);
    let swipe_fx = by_swipe.handle(&Input::SwipePrevious);
    assert_eq!(swipe_fx, button_fx);
}

#[test]
fn course_swipe_flags_gate_each_direction_independently() {
    let course = swipe_course(json!({ "swipe_next": false }));
    let mut p = started(&course);
    assert!(!p.can_swipe_next());
    assert!(p.can_swipe_previous());
    let fx = p.handle(&Input::SwipeNext);
    assert!(warned(&fx), "{fx:?}");
    assert_eq!(current(&p), "s1");
    // The button still works, and swipe-back is still on.
    p.handle(&Input::Next);
    assert_eq!(current(&p), "s2");
    let fx = p.handle(&Input::SwipePrevious);
    assert!(fx.contains(&slide_entered("s1")), "{fx:?}");
}

#[test]
fn slide_override_turns_swipe_off_on_one_slide_only() {
    let mut course = swipe_course(json!({}));
    course.slide_mut("s1").expect("s1").player = Some(SlidePlayerOverrides {
        swipe_next: Some(false),
        ..Default::default()
    });
    course.slide_mut("s2").expect("s2").player = Some(SlidePlayerOverrides {
        swipe_prev: Some(false),
        ..Default::default()
    });
    let mut p = started(&course);
    assert!(!p.can_swipe_next());
    let fx = p.handle(&Input::SwipeNext);
    assert!(warned(&fx), "{fx:?}");
    assert_eq!(current(&p), "s1");
    // The button still goes on; s2's own switch blocks only the way back.
    p.handle(&Input::Next);
    assert!(!p.can_swipe_previous());
    let fx = p.handle(&Input::SwipePrevious);
    assert!(warned(&fx), "{fx:?}");
    assert_eq!(current(&p), "s2");
}

#[test]
fn slide_override_turns_swipe_back_on_when_the_course_turns_it_off() {
    let mut course = swipe_course(json!({ "swipe_next": false, "swipe_prev": false }));
    course.slide_mut("s1").expect("s1").player = Some(SlidePlayerOverrides {
        swipe_next: Some(true),
        ..Default::default()
    });
    let mut p = started(&course);
    assert!(p.can_swipe_next());
    let fx = p.handle(&Input::SwipeNext);
    assert!(fx.contains(&slide_entered("s2")), "{fx:?}");
    // The way back stays off on s2, which set no override of its own.
    assert!(!p.can_swipe_previous());
    let fx = p.handle(&Input::SwipePrevious);
    assert!(warned(&fx), "{fx:?}");
    assert_eq!(current(&p), "s2");
}

#[test]
fn hidden_navigation_blocks_swipe_like_the_button() {
    for player in [json!({ "show_nav": false }), json!({ "show_bar": false })] {
        let course = swipe_course(player.clone());
        let mut p = started(&course);
        assert!(!p.can_swipe_next(), "{player}");
        assert!(!p.can_swipe_previous(), "{player}");
        for input in [Input::SwipeNext, Input::SwipePrevious, Input::Next] {
            let fx = p.handle(&input);
            assert!(warned(&fx), "{input:?} {fx:?}");
            assert_eq!(current(&p), "s1", "{input:?}");
        }
    }
    // A slide that hides its own bar blocks swipe on that slide only.
    let mut course = swipe_course(json!({}));
    course.slide_mut("s1").expect("s1").player = Some(SlidePlayerOverrides {
        show_bar: Some(false),
        ..Default::default()
    });
    let mut p = started(&course);
    assert!(!p.can_swipe_next());
    let fx = p.handle(&Input::SwipeNext);
    assert!(
        fx.iter().any(|e| matches!(
            e,
            Effect::Warning { message } if message.contains("turned off")
        )),
        "{fx:?}"
    );
}

#[test]
fn next_rule_blocks_swipe_until_it_is_met() {
    let course = swipe_course(json!({
        "next_requires": { "kind": "variable", "name": "flag" }
    }));
    let mut p = started(&course);
    assert!(!p.can_swipe_next());
    let fx = p.handle(&Input::SwipeNext);
    assert!(warned(&fx), "{fx:?}");
    assert_eq!(current(&p), "s1");
    p.handle(&Input::SetVariable {
        variable: "flag".into(),
        value: crate::Value::Bool(true),
    });
    assert!(p.can_swipe_next());
    let fx = p.handle(&Input::SwipeNext);
    assert!(fx.contains(&slide_entered("s2")), "{fx:?}");

    let course = swipe_course(json!({
        "next_requires": { "kind": "timeline_ends" }
    }));
    let mut p = started(&course);
    assert!(!p.can_swipe_next());
    assert!(warned(&p.handle(&Input::SwipeNext)));
    assert_eq!(current(&p), "s1");
    p.handle(&Input::Tick { ms: 2000 });
    assert!(p.can_swipe_next());
    let fx = p.handle(&Input::SwipeNext);
    assert!(fx.contains(&slide_entered("s2")), "{fx:?}");
}

#[test]
fn locked_menu_mode_does_not_block_swipe() {
    // The navigation mode gates the slide menu only, for buttons and swipes.
    let course = swipe_course(json!({ "navigation": "locked" }));
    let mut p = started(&course);
    let fx = p.handle(&Input::SwipeNext);
    assert!(fx.contains(&slide_entered("s2")), "{fx:?}");
    let fx = p.handle(&Input::SwipePrevious);
    assert!(fx.contains(&slide_entered("s1")), "{fx:?}");
}

#[test]
fn swipe_is_blocked_while_a_lightbox_is_open() {
    let course = swipe_course(json!({}));
    let mut p = started(&course);
    p.handle(&Input::Click {
        object: "btn_open".into(),
    });
    assert!(p.lightbox_open());
    assert!(
        !p.can_swipe_next() && !p.can_swipe_previous(),
        "the queries agree with handle(): no swipe works under a lightbox"
    );
    let fx = p.handle(&Input::SwipeNext);
    assert!(warned(&fx), "{fx:?}");
    assert_eq!(current(&p), "s3", "inside the box, unmoved");
    p.handle(&Input::CloseLightbox);
    let fx = p.handle(&Input::SwipeNext);
    assert!(fx.contains(&slide_entered("s2")), "{fx:?}");
}

#[test]
fn can_swipe_is_false_before_the_course_starts() {
    let course = swipe_course(json!({}));
    let p = Player::new(&course).expect("player");
    assert!(
        !p.can_swipe_next() && !p.can_swipe_previous(),
        "handle() refuses swipe inputs before start, so the queries must too"
    );
}

#[test]
fn a_blocked_swipe_is_traced_as_swipe_disabled() {
    let course = swipe_course(json!({ "swipe_next": false }));
    let mut p = Player::new(&course).expect("player");
    let mut trace = Trace::new();
    p.handle_traced(&Input::Start, &mut trace);
    let fx = p.handle_traced(&Input::SwipeNext, &mut trace);
    assert!(warned(&fx), "{fx:?}");
    let entry = trace.entries.last().expect("trace entry");
    assert_eq!(
        entry.outcome,
        TraceOutcome::InputBlocked {
            target: None,
            reason: BlockReason::SwipeDisabled,
        }
    );
}

fn review_course(swipe_next_off: bool) -> Course {
    let player = if swipe_next_off {
        json!({ "swipe_next": false })
    } else {
        json!({})
    };
    let json = json!({
        "schema_version": 1,
        "id": "swipe-review",
        "title": "Swipe Review",
        "player": player,
        "scenes": [{ "id": "sc", "title": "Sc", "slides": [{
            "id": "q",
            "title": "Q",
            "duration_ms": 5000,
            "objects": [
                { "id": "submit", "kind": { "type": "button", "label": "Submit" },
                  "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
                { "id": "review", "kind": { "type": "button", "label": "Review" },
                  "frame": { "x": 0.0, "y": 60.0, "w": 40.0, "h": 40.0 } }
            ],
            "triggers": [
                { "action": { "action": "submit_question" },
                  "when": { "event": "click", "object": "submit" } },
                { "action": { "action": "review_quiz" },
                  "when": { "event": "click", "object": "review" } }
            ],
            "question": { "kind": "multiple_choice", "prompt": "P", "points": 10,
                "attempts": 1,
                "choices": [
                    { "id": "a", "text": "A", "correct": true },
                    { "id": "b", "text": "B" }
                ] }
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid review course")
}

fn into_review(p: &mut Player<'_>) {
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&Input::Click {
        object: "submit".into(),
    });
    p.handle(&Input::Click {
        object: "review".into(),
    });
    assert!(p.is_reviewing());
}

#[test]
fn swipe_moves_through_review_like_the_next_button() {
    let course = review_course(false);
    let mut p = Player::new(&course).expect("player");
    into_review(&mut p);
    assert!(p.can_swipe_next());
    // Past the last answered question the button exits review; so does swipe.
    p.handle(&Input::SwipeNext);
    assert!(!p.is_reviewing());

    let course = review_course(true);
    let mut p = Player::new(&course).expect("player");
    into_review(&mut p);
    assert!(!p.can_swipe_next());
    let fx = p.handle(&Input::SwipeNext);
    assert!(warned(&fx), "{fx:?}");
    assert!(p.is_reviewing(), "swipe-off keeps the learner in review");
}

#[test]
fn swipe_inputs_serialize_by_name_for_scripts() {
    assert_eq!(
        serde_json::to_value(Input::SwipeNext).expect("serializes"),
        json!({ "input": "swipe_next" })
    );
    assert_eq!(
        serde_json::to_value(Input::SwipePrevious).expect("serializes"),
        json!({ "input": "swipe_previous" })
    );
    let back: Input = serde_json::from_value(json!({ "input": "swipe_next" })).expect("parses");
    assert_eq!(back, Input::SwipeNext);
}
