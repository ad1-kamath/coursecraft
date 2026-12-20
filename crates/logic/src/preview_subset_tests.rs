use super::*;
use coursecraft_course::{CompletionStatus, Course};

fn three_slide_course() -> Course {
    let json = r#"{
        "schema_version": 1,
        "id": "subset-logic-test",
        "title": "Subset Logic Test",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "count", "value": 10 }
        ],
        "scenes": [
            {
                "id": "sc1",
                "title": "Scene 1",
                "slides": [
                    {
                        "id": "s1",
                        "title": "Slide 1",
                        "duration_ms": 5000,
                        "objects": [
                            {
                                "id": "btn_next",
                                "kind": { "type": "button", "label": "Go S2" },
                                "frame": { "x": 100, "y": 100, "w": 120, "h": 40 }
                            },
                            {
                                "id": "btn_s3",
                                "kind": { "type": "button", "label": "Go S3" },
                                "frame": { "x": 100, "y": 160, "w": 120, "h": 40 }
                            },
                            {
                                "id": "btn_complete",
                                "kind": { "type": "button", "label": "Finish" },
                                "frame": { "x": 100, "y": 220, "w": 120, "h": 40 }
                            },
                            {
                                "id": "btn_exit",
                                "kind": { "type": "button", "label": "Exit" },
                                "frame": { "x": 100, "y": 280, "w": 120, "h": 40 }
                            },
                            {
                                "id": "btn_lb_s2",
                                "kind": { "type": "button", "label": "LB S2" },
                                "frame": { "x": 100, "y": 340, "w": 120, "h": 40 }
                            }
                        ],
                        "triggers": [
                            {
                                "when": { "event": "click", "object": "btn_next" },
                                "action": { "action": "jump_to_slide", "target": "next" }
                            },
                            {
                                "when": { "event": "click", "object": "btn_s3" },
                                "action": { "action": "jump_to_slide", "target": { "id": "s3" } }
                            },
                            {
                                "when": { "event": "click", "object": "btn_complete" },
                                "action": { "action": "complete_course", "status": "completed" }
                            },
                            {
                                "when": { "event": "click", "object": "btn_exit" },
                                "action": { "action": "exit_course" }
                            },
                            {
                                "when": { "event": "click", "object": "btn_lb_s2" },
                                "action": { "action": "lightbox_slide", "slide": "s2" }
                            }
                        ]
                    },
                    {
                        "id": "s2",
                        "title": "Slide 2",
                        "duration_ms": 5000,
                        "objects": [],
                        "triggers": []
                    },
                    {
                        "id": "s3",
                        "title": "Slide 3",
                        "duration_ms": 5000,
                        "objects": [
                            {
                                "id": "btn_jump_s2",
                                "kind": { "type": "button", "label": "Jump S2" },
                                "frame": { "x": 100, "y": 100, "w": 120, "h": 40 }
                            }
                        ],
                        "triggers": [
                            {
                                "when": { "event": "click", "object": "btn_jump_s2" },
                                "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                            }
                        ]
                    }
                ]
            }
        ]
    }"#;
    Course::from_json(json).expect("valid course")
}

#[test]
fn single_slide_subset_hits_boundary_on_next_prev_jump_lightbox_and_course_end() {
    let course = three_slide_course();
    let mut player =
        Player::with_preview_subset(&course, 0, &["s1".to_owned()]).expect("valid subset");
    assert!(player.is_partial_preview());
    assert_eq!(player.play_order().len(), 1);
    player.handle(&Input::Start);
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s1"));
    assert!(!player.take_preview_boundary());

    // Next leaves subset
    player.handle(&Input::Next);
    assert!(player.take_preview_boundary());
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s1"));

    // Previous leaves subset
    player.handle(&Input::Previous);
    assert!(player.take_preview_boundary());
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s1"));

    // On-slide button jumping to Next
    player.handle(&Input::Click {
        object: "btn_next".into(),
    });
    assert!(player.take_preview_boundary());
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s1"));

    // On-slide button jumping to unselected s3
    player.handle(&Input::Click {
        object: "btn_s3".into(),
    });
    assert!(player.take_preview_boundary());
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s1"));

    // Lightbox to unselected s2
    player.handle(&Input::Click {
        object: "btn_lb_s2".into(),
    });
    assert!(player.take_preview_boundary());
    assert!(!player.lightbox_open());

    // CompleteCourse
    let fx = player.handle(&Input::Click {
        object: "btn_complete".into(),
    });
    assert!(fx.contains(&Effect::Completion {
        status: CompletionStatus::Completed
    }));
    assert!(player.take_preview_boundary());

    // ExitCourse stays on slide and does not emit Effect::Exit
    let fx = player.handle(&Input::Click {
        object: "btn_exit".into(),
    });
    assert!(!fx.contains(&Effect::Exit));
    assert!(!player.state().exited);
    assert!(player.take_preview_boundary());
}

#[test]
fn multi_slide_subset_navigates_within_subset_and_blocks_outside() {
    let course = three_slide_course();
    // Pass out-of-order subset [s3, s1] -> should be in course order [s1, s3]
    let mut player = Player::with_preview_subset(&course, 0, &["s3".to_owned(), "s1".to_owned()])
        .expect("valid subset");
    let order: Vec<&str> = player.play_order().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(order, vec!["s1", "s3"]);

    player.handle(&Input::Start);
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s1"));

    // Jump to s3 (in subset) works
    player.handle(&Input::Click {
        object: "btn_s3".into(),
    });
    assert!(!player.take_preview_boundary());
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s3"));

    // Jump from s3 to unselected s2 hits boundary and stays on s3
    player.handle(&Input::Click {
        object: "btn_jump_s2".into(),
    });
    assert!(player.take_preview_boundary());
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s3"));

    // Previous from s3 goes back to s1
    player.handle(&Input::Previous);
    assert!(!player.take_preview_boundary());
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s1"));

    // Resume trusted preserves preview_subset
    let plan = player.play_plan();
    let resumed = Player::resume_trusted(&course, player.state().clone(), &plan).expect("resume");
    assert!(resumed.is_partial_preview());
    assert_eq!(
        resumed
            .play_order()
            .iter()
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>(),
        vec!["s1", "s3"]
    );
}

fn two_question_course_with_course_quiz_tracking() -> Course {
    let json = r#"{
        "schema_version": 1,
        "id": "m54-i08-quiz",
        "title": "M54 I08 Quiz",
        "slide_size": { "w": 1280, "h": 720 },
        "quiz": { "passing_percent": 50 },
        "tracking": { "quiz": { "slide": null } },
        "scenes": [
            {
                "id": "sc1",
                "title": "Scene 1",
                "slides": [
                    {
                        "id": "q1",
                        "title": "Q1",
                        "duration_ms": 5000,
                        "question": {
                            "kind": "multiple_choice",
                            "prompt": "Pick A.",
                            "choices": [
                                { "id": "a", "text": "A", "correct": true },
                                { "id": "b", "text": "B" }
                            ],
                            "points": 10,
                            "attempts": 1
                        },
                        "objects": [
                            {
                                "id": "btn_submit_1",
                                "kind": { "type": "button", "label": "Submit" },
                                "frame": { "x": 100, "y": 100, "w": 120, "h": 40 }
                            }
                        ],
                        "triggers": [
                            {
                                "when": { "event": "click", "object": "btn_submit_1" },
                                "action": { "action": "submit_question" }
                            }
                        ]
                    },
                    {
                        "id": "q2",
                        "title": "Q2",
                        "duration_ms": 5000,
                        "question": {
                            "kind": "multiple_choice",
                            "prompt": "Pick A.",
                            "choices": [
                                { "id": "a", "text": "A", "correct": true },
                                { "id": "b", "text": "B" }
                            ],
                            "points": 10,
                            "attempts": 1
                        },
                        "objects": [
                            {
                                "id": "btn_submit_2",
                                "kind": { "type": "button", "label": "Submit" },
                                "frame": { "x": 100, "y": 100, "w": 120, "h": 40 }
                            }
                        ],
                        "triggers": [
                            {
                                "when": { "event": "click", "object": "btn_submit_2" },
                                "action": { "action": "submit_question" }
                            }
                        ]
                    }
                ]
            }
        ]
    }"#;
    Course::from_json(json).expect("valid two-question course")
}

#[test]
fn m54_i08_single_question_preview_subset_does_not_submit_course_quiz() {
    let course = two_question_course_with_course_quiz_tracking();
    let mut player =
        Player::with_preview_subset(&course, 0, &["q1".to_owned()]).expect("valid subset");
    player.handle(&Input::Start);
    player.handle(&Input::SelectChoice { choice: "a".into() });
    let fx = player.handle(&Input::Click {
        object: "btn_submit_1".into(),
    });
    assert!(fx.iter().any(|e| matches!(
        e,
        Effect::QuestionAnswered { slide, correct: true, .. } if slide == "q1"
    )));
    assert!(!fx.iter().any(|e| matches!(e, Effect::Score { .. })));
    assert!(!fx.iter().any(|e| matches!(e, Effect::Completion { .. })));
    assert_eq!(player.state().quiz_attempts, 0);
}

#[test]
fn m54_i08_full_graded_subset_still_submits_course_quiz() {
    let course = two_question_course_with_course_quiz_tracking();
    let mut player = Player::with_preview_subset(&course, 0, &["q1".to_owned(), "q2".to_owned()])
        .expect("valid subset");
    player.handle(&Input::Start);
    player.handle(&Input::SelectChoice { choice: "a".into() });
    let fx1 = player.handle(&Input::Click {
        object: "btn_submit_1".into(),
    });
    assert!(!fx1.iter().any(|e| matches!(e, Effect::Score { .. })));

    player.handle(&Input::Next);
    player.handle(&Input::SelectChoice { choice: "a".into() });
    let fx2 = player.handle(&Input::Click {
        object: "btn_submit_2".into(),
    });
    assert!(fx2.iter().any(|e| matches!(e, Effect::Score { .. })));
    assert!(fx2.iter().any(|e| matches!(
        e,
        Effect::Completion {
            status: CompletionStatus::Passed
        }
    )));
    assert_eq!(player.state().quiz_attempts, 1);
}

#[test]
fn m54_i08_preview_subset_omitting_graded_bank_draw_does_not_submit_course_quiz() {
    let json = r#"{
        "schema_version": 1,
        "id": "m54-i08-bank-quiz",
        "title": "M54 I08 Bank Quiz",
        "slide_size": { "w": 1280, "h": 720 },
        "quiz": { "passing_percent": 50 },
        "tracking": { "quiz": { "slide": null } },
        "banks": [
            {
                "id": "b1",
                "title": "Bank 1",
                "slides": [
                    {
                        "id": "bq1",
                        "title": "Bank Q1",
                        "duration_ms": 5000,
                        "question": {
                            "kind": "multiple_choice",
                            "prompt": "Pick A.",
                            "choices": [
                                { "id": "a", "text": "A", "correct": true },
                                { "id": "b", "text": "B" }
                            ],
                            "points": 10,
                            "attempts": 1
                        }
                    }
                ]
            }
        ],
        "scenes": [
            {
                "id": "sc1",
                "title": "Scene 1",
                "slides": [
                    {
                        "id": "q1",
                        "title": "Q1",
                        "duration_ms": 5000,
                        "question": {
                            "kind": "multiple_choice",
                            "prompt": "Pick A.",
                            "choices": [
                                { "id": "a", "text": "A", "correct": true },
                                { "id": "b", "text": "B" }
                            ],
                            "points": 10,
                            "attempts": 1
                        },
                        "objects": [
                            {
                                "id": "btn_submit_1",
                                "kind": { "type": "button", "label": "Submit" },
                                "frame": { "x": 100, "y": 100, "w": 120, "h": 40 }
                            }
                        ],
                        "triggers": [
                            {
                                "when": { "event": "click", "object": "btn_submit_1" },
                                "action": { "action": "submit_question" }
                            }
                        ]
                    },
                    {
                        "id": "draw1",
                        "title": "Draw 1",
                        "duration_ms": 5000,
                        "draw": { "bank": "b1", "count": 1 }
                    }
                ]
            }
        ]
    }"#;
    let course = Course::from_json(json).expect("valid bank course");
    let mut player =
        Player::with_preview_subset(&course, 0, &["q1".to_owned()]).expect("valid subset");
    player.handle(&Input::Start);
    player.handle(&Input::SelectChoice { choice: "a".into() });
    let fx = player.handle(&Input::Click {
        object: "btn_submit_1".into(),
    });
    assert!(fx.iter().any(|e| matches!(
        e,
        Effect::QuestionAnswered { slide, correct: true, .. } if slide == "q1"
    )));
    assert!(!fx.iter().any(|e| matches!(e, Effect::Score { .. })));
    assert!(!fx.iter().any(|e| matches!(e, Effect::Completion { .. })));
    assert_eq!(player.state().quiz_attempts, 0);
}

fn bank_question(id: &str) -> String {
    format!(
        r#"{{
            "id": "{id}",
            "title": "{id}",
            "duration_ms": 5000,
            "question": {{
                "kind": "multiple_choice",
                "prompt": "Pick A.",
                "choices": [
                    {{ "id": "a", "text": "A", "correct": true }},
                    {{ "id": "b", "text": "B" }}
                ],
                "points": 10,
                "attempts": 1
            }}
        }}"#
    )
}

fn nav_button(id: &str, y: u32) -> String {
    format!(
        r#"{{
            "id": "{id}",
            "kind": {{ "type": "button", "label": "{id}" }},
            "frame": {{ "x": 100, "y": {y}, "w": 120, "h": 40 }}
        }}"#
    )
}

fn nav_trigger(button: &str, action: &str) -> String {
    format!(r#"{{ "when": {{ "event": "click", "object": "{button}" }}, "action": {action} }}"#)
}

/// `s1`, `s2`, draw `draw1`, then scene `sc2` holding draw `draw2`; both draw
/// one question from bank `b1`. `s1` has buttons that go to `draw1`, to scene
/// `sc2`, and open `draw1` in a lightbox.
fn course_with_two_draws() -> Course {
    let buttons = [
        nav_button("btn_draw", 100),
        nav_button("btn_scene", 160),
        nav_button("btn_lb", 220),
        nav_button("retry", 280),
    ]
    .join(",");
    let triggers = [
        nav_trigger("retry", r#"{ "action": "retry_quiz" }"#),
        nav_trigger(
            "btn_draw",
            r#"{ "action": "jump_to_slide", "target": { "id": "draw1" } }"#,
        ),
        nav_trigger(
            "btn_scene",
            r#"{ "action": "jump_to_slide", "target": { "scene": "sc2" } }"#,
        ),
        nav_trigger(
            "btn_lb",
            r#"{ "action": "lightbox_slide", "slide": "draw1" }"#,
        ),
    ]
    .join(",");
    let json = format!(
        r#"{{
        "schema_version": 1,
        "id": "draw-subset",
        "title": "Draw Subset",
        "slide_size": {{ "w": 1280, "h": 720 }},
        "banks": [ {{ "id": "b1", "title": "Bank", "slides": [ {bq1}, {bq2} ] }} ],
        "scenes": [
            {{ "id": "sc1", "title": "Scene 1", "slides": [
                {{ "id": "s1", "title": "S1", "duration_ms": 5000,
                   "objects": [ {buttons} ], "triggers": [ {triggers} ] }},
                {{ "id": "s2", "title": "S2", "duration_ms": 5000 }},
                {{ "id": "draw1", "title": "Draw 1", "duration_ms": 5000,
                   "draw": {{ "bank": "b1", "count": 1 }} }}
            ] }},
            {{ "id": "sc2", "title": "Scene 2", "slides": [
                {{ "id": "draw2", "title": "Draw 2", "duration_ms": 5000,
                   "draw": {{ "bank": "b1", "count": 1 }} }}
            ] }}
        ]
    }}"#,
        bq1 = bank_question("bq1"),
        bq2 = bank_question("bq2"),
    );
    Course::from_json(&json).expect("valid course with two draws")
}

#[test]
fn retry_redraws_the_authored_subset_and_resumes_it() {
    let course = course_with_two_draws();
    let subset = ["s1".to_owned(), "draw1".to_owned()];
    for seed in 0..64 {
        let mut player = Player::with_preview_subset(&course, seed, &subset).unwrap();
        let plan = player.play_plan();
        let old = player.play_order()[1].id.clone();
        player.handle(&Input::Start);
        player.handle(&Input::Click {
            object: "retry".into(),
        });
        let expected = Player::with_draw_seed(&course, player.state().draw_seed).unwrap();
        let replacement = &expected.play_order()[2].id;
        if replacement == &old {
            continue;
        }
        assert!(!player.take_preview_boundary());
        let resumed = Player::resume_trusted(&course, player.state().clone(), &plan).unwrap();
        for p in [&player, &resumed] {
            assert!(p.is_partial_preview());
            assert_eq!(p.play_order().len(), 2);
            assert_eq!(p.play_order()[0].id, "s1");
            assert_eq!(&p.current_slide().unwrap().id, replacement);
            assert_eq!(p.slide_position("draw1"), Some(1));
        }
        return;
    }
    panic!("expected a replacement question");
}

/// The bank slides that `draw1` and `draw2` drew for seed 0.
fn drawn_ids(course: &Course) -> (String, String) {
    let full = Player::with_draw_seed(course, 0).expect("full player");
    let ids: Vec<&str> = full.play_order().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids.len(), 4, "{ids:?}");
    (ids[2].to_owned(), ids[3].to_owned())
}

#[test]
fn m69_draw_omitted_from_preview_subset_hits_boundary_for_jump_scene_and_lightbox() {
    let course = course_with_two_draws();
    let subset = ["s1".to_owned(), "s2".to_owned()];
    for button in ["btn_draw", "btn_scene", "btn_lb"] {
        let mut player = Player::with_preview_subset(&course, 0, &subset).expect("subset");
        player.handle(&Input::Start);
        assert_eq!(player.slide_position("draw1"), None);
        assert_eq!(player.slide_position("draw2"), None);
        player.handle(&Input::Click {
            object: button.into(),
        });
        assert!(
            player.take_preview_boundary(),
            "{button} must hit the boundary"
        );
        assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s1"));
    }
}

#[test]
fn m69_draw_in_preview_subset_lands_on_the_exact_drawn_slide() {
    let course = course_with_two_draws();
    let (first, second) = drawn_ids(&course);

    // `draw1` drew `first`; the earlier slide s2 is skipped, so the drawn slide
    // sits at index 1 of the subset, not index 2 of the full order.
    let subset = ["s1".to_owned(), first.clone()];
    let mut player = Player::with_preview_subset(&course, 0, &subset).expect("subset");
    assert_eq!(player.slide_position("draw1"), Some(1));
    player.handle(&Input::Start);
    player.handle(&Input::Click {
        object: "btn_draw".into(),
    });
    assert!(!player.take_preview_boundary());
    assert_eq!(
        player.current_slide().map(|s| s.id.clone()),
        Some(first.clone())
    );

    // Scene `sc2` starts with `draw2`, which drew `second`.
    let subset = ["s1".to_owned(), second.clone()];
    let mut player = Player::with_preview_subset(&course, 0, &subset).expect("subset");
    assert_eq!(player.slide_position("draw2"), Some(1));
    player.handle(&Input::Start);
    player.handle(&Input::Click {
        object: "btn_scene".into(),
    });
    assert!(!player.take_preview_boundary());
    assert_eq!(player.current_slide().map(|s| s.id.clone()), Some(second));
    // `draw1` drew a slide that is not in this subset.
    assert_eq!(player.slide_position("draw1"), None);

    // A lightbox on the draw slide opens the drawn slide.
    let subset = ["s1".to_owned(), first.clone()];
    let mut player = Player::with_preview_subset(&course, 0, &subset).expect("subset");
    player.handle(&Input::Start);
    player.handle(&Input::Click {
        object: "btn_lb".into(),
    });
    assert!(!player.take_preview_boundary());
    assert_eq!(player.state().lightbox.as_ref().map(|l| l.slide), Some(1));
    assert_eq!(
        player.play_order().get(1).map(|s| s.id.clone()),
        Some(first)
    );
}

#[test]
fn m103_s3_subset_naming_a_draw_slide_holds_its_drawn_questions() {
    let course = course_with_two_draws();
    let (first, second) = drawn_ids(&course);

    // The draw slide alone: only the question it drew, as a partial preview.
    let mut player =
        Player::with_preview_subset(&course, 0, &["draw2".to_owned()]).expect("subset");
    assert!(player.is_partial_preview());
    let order: Vec<&str> = player.play_order().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(order, vec![second.as_str()]);
    player.handle(&Input::Start);
    assert_eq!(
        player.current_slide().map(|s| s.id.clone()),
        Some(second.clone())
    );

    // Mixed with a normal slide: the normal slide, then the drawn question.
    let player = Player::with_preview_subset(&course, 0, &["s1".to_owned(), "draw1".to_owned()])
        .expect("subset");
    let order: Vec<&str> = player.play_order().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(order, vec!["s1", first.as_str()]);
}

#[test]
fn m103_s3_subset_from_starts_and_restarts_on_the_named_slide() {
    let course = three_slide_course();
    let subset = ["s1".to_owned(), "s2".to_owned(), "s3".to_owned()];
    let mut player =
        Player::with_preview_subset_from(&course, 0, &subset, "s2").expect("subset from s2");
    assert!(player.is_partial_preview());
    assert_eq!(player.state().slide, 1);
    player.handle(&Input::Start);
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s2"));
}

#[test]
fn m103_s3_restart_in_subset_from_returns_to_the_named_start() {
    let json = r#"{
        "schema_version": 1,
        "id": "subset-from-restart",
        "title": "Subset From Restart",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [
            { "id": "s1", "title": "S1", "duration_ms": 5000 },
            { "id": "s2", "title": "S2", "duration_ms": 5000,
              "objects": [
                  { "id": "btn_restart", "kind": { "type": "button", "label": "Restart" },
                    "frame": { "x": 100, "y": 100, "w": 120, "h": 40 } }
              ],
              "triggers": [
                  { "when": { "event": "click", "object": "btn_restart" },
                    "action": { "action": "restart_course" } }
              ] },
            { "id": "s3", "title": "S3", "duration_ms": 5000 }
        ] }]
    }"#;
    let course = Course::from_json(json).expect("valid course");
    let subset = ["s1".to_owned(), "s2".to_owned(), "s3".to_owned()];
    let mut player =
        Player::with_preview_subset_from(&course, 0, &subset, "s2").expect("subset from s2");
    player.handle(&Input::Start);
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s2"));
    player.handle(&Input::Next);
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s3"));
    player.handle(&Input::Previous);
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s2"));
    let fx = player.handle(&Input::Click {
        object: "btn_restart".into(),
    });
    assert!(fx.contains(&Effect::Restarted), "{fx:?}");
    assert_eq!(player.current_slide().map(|s| s.id.as_str()), Some("s2"));
    assert_eq!(player.state().slide, 1);
}

#[test]
fn m103_s3_subset_from_a_draw_slide_start_lands_on_its_first_drawn_question() {
    let course = course_with_two_draws();
    let (first, _) = drawn_ids(&course);
    let subset = ["s1".to_owned(), "draw1".to_owned()];
    let mut player =
        Player::with_preview_subset_from(&course, 0, &subset, "draw1").expect("subset from draw");
    assert_eq!(player.state().slide, 1);
    player.handle(&Input::Start);
    assert_eq!(player.current_slide().map(|s| s.id.clone()), Some(first));
}
