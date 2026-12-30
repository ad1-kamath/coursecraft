use coursecraft_course::{
    Action, BACKGROUND_AUDIO_ID, BankDraw, CompletionStatus, Course, Event, NavMode, Object,
    ObjectKind, QuestionBank, RevisitMode, Slide, Trigger, Trim, Value, VarOp, VariableDef,
};

use crate::{
    Clock, Effect, HostInfo, Input, LearnerResponse, MediaOp, MediaPlaybackState, Player,
    PlayerState, SeekInfo, SuspendError, civil_date, decode_suspend, encode_suspend,
};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");

#[test]
fn m100_50_bullet_starts_playback_seek_reduced_motion_and_clamping() {
    let mut course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1, "id": "course", "title": "Course",
            "slide_size": {"w": 800, "h": 600},
        "player": {"show_seekbar": false},
            "scenes": [{"id": "scene", "title": "Scene", "slides": [{
                "id": "slide", "title": "Slide", "duration_ms": 2000,
                "objects": [{
                    "id": "text", "kind": {"type": "text", "text": "A\nB\nC"},
                    "frame": {"x": 0, "y": 0, "w": 200, "h": 100},
                    "timing": {"start_ms": 100},
                    "entrance": {"effect": {"type": "fade"}, "easing": "linear", "duration_ms": 200,
                        "sequence": "by_paragraph", "paragraph_starts_ms": [700, 100]}
                }]
        }, {"id": "other", "title": "Other", "duration_ms": 2000, "layers": [{
            "id": "layer", "name": "Layer", "duration_ms": 1500, "objects": [{
                "id": "layer-text", "kind": {"type": "text", "text": "Base"},
                "frame": {"x": 0, "y": 0, "w": 200, "h": 100},
                "initial_state": "details",
                "states": [{"name": "details", "text": "One\nTwo"}],
                "entrance": {"effect": {"type": "fade"}, "sequence": "by_paragraph",
                    "duration_ms": 100, "paragraph_starts_ms": [200, 600]}
            }]
        }]}]}]
        })
        .to_string(),
    )
    .unwrap();
    course.variables.push(VariableDef {
        name: "completed".into(),
        value: Value::Number(0.0),
        random_start: None,
        empty_when_zero: false,
    });
    course.slide_mut("slide").unwrap().triggers.push(Trigger {
        when: Event::AnimationCompletes {
            object: "text".into(),
            path: None,
        },
        action: Action::SetVariable {
            variable: "completed".into(),
            op: VarOp::Add,
            value: Some(Value::Number(1.0).into()),
        },
        condition: None,
        disabled: false,
    });
    course.slide_mut("other").unwrap().triggers.push(Trigger {
        when: Event::TimelineStarts { layer: None },
        action: Action::ShowLayer {
            layer: "layer".into(),
            others: None,
        },
        condition: None,
        disabled: false,
    });
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    let opacities = |player: &Player<'_>| {
        player
            .sample_object_parts("text", 3)
            .unwrap()
            .into_iter()
            .map(|sample| sample.opacity)
            .collect::<Vec<_>>()
    };
    player.handle(&Input::Tick { ms: 150 });
    assert_eq!(opacities(&player), [0.0, 0.0, 0.0]);
    assert_eq!(player.next_wake_ms(), Some(50));
    player.handle(&Input::Tick { ms: 150 });
    assert_eq!(opacities(&player), [0.5, 0.0, 0.0]);
    assert_eq!(player.next_wake_ms(), Some(0));
    player.handle(&Input::PlayerPause);
    player.handle(&Input::Tick { ms: 500 });
    assert_eq!(opacities(&player), [0.5, 0.0, 0.0]);
    player.handle(&Input::PlayerResume);
    player.handle(&Input::PlayerSeek { ms: 1100 });
    assert_eq!(opacities(&player), [1.0, 1.0, 0.5]);
    assert_eq!(player.value("completed"), Some(Value::Number(0.0)));
    player.handle(&Input::PlayerSeek { ms: 1200 });
    assert_eq!(player.value("completed"), Some(Value::Number(1.0)));
    player.handle(&Input::PlayerSeek { ms: 799 });
    assert_eq!(opacities(&player), [1.0, 0.0, 0.0]);
    player.set_reduced_motion(true);
    player.handle(&Input::PlayerSeek { ms: 800 });
    assert_eq!(opacities(&player), [1.0, 1.0, 0.0]);
    assert_eq!(
        player.sample_object_parts("text", 3).unwrap()[1],
        crate::ObjectSample::IDENTITY
    );
    player.handle(&Input::GoTo {
        slide: "other".into(),
    });
    assert_eq!(player.object_state("layer-text"), Some("details"));
    player.handle(&Input::Tick { ms: 200 });
    let layer_parts = player.sample_object_parts("layer-text", 2).unwrap();
    assert_eq!(layer_parts[0], crate::ObjectSample::IDENTITY);
    assert_eq!(layer_parts[1].opacity, 0.0);
    assert_eq!(player.next_wake_ms(), Some(100));
    player.handle(&Input::Tick { ms: 400 });
    assert_eq!(
        player.sample_object_parts("layer-text", 2).unwrap()[1],
        crate::ObjectSample::IDENTITY
    );
    player.handle(&Input::GoTo {
        slide: "slide".into(),
    });
    player.handle(&Input::Tick { ms: 150 });
    assert_eq!(opacities(&player), [0.0, 0.0, 0.0]);

    let mut object = course.slide("slide").unwrap().objects[0].clone();
    object.timing.start_ms = 400;
    object.timing.end_ms = Some(900);
    let animation = object.entrance.as_mut().unwrap();
    animation.paragraph_starts_ms = Some(vec![100, 1000, 1200, u32::MAX]);
    assert_eq!(
        crate::entrance_finish_ms(&object, object.entrance.as_ref().unwrap(), 2000, 3),
        900
    );
    let parts = crate::sample_timed_parts(&object, 600, 2000, course.slide_size, 3).unwrap();
    assert_eq!(
        parts.iter().map(|part| part.opacity).collect::<Vec<_>>(),
        [0.5, 0.0, 0.0]
    );
}

#[test]
fn m100_50_late_object_does_not_fire_animation_completes() {
    let mut course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1, "id": "course", "title": "Course",
            "slide_size": {"w": 800, "h": 600},
            "player": {"show_seekbar": false},
            "scenes": [{"id": "scene", "title": "Scene", "slides": [{
                "id": "slide", "title": "Slide", "duration_ms": 2000,
                "objects": [{
                    "id": "late", "kind": {"type": "text", "text": "A\nB"},
                    "frame": {"x": 0, "y": 0, "w": 200, "h": 100},
                    "timing": {"start_ms": 2500},
                    "entrance": {
                        "effect": {"type": "fade"},
                        "duration_ms": 200,
                        "sequence": "by_paragraph",
                        "paragraph_starts_ms": [0, 300]
                    }
                }]
            }]}]
        })
        .to_string(),
    )
    .unwrap();
    course.variables.push(VariableDef {
        name: "completed".into(),
        value: Value::Number(0.0),
        random_start: None,
        empty_when_zero: false,
    });
    course.slide_mut("slide").unwrap().triggers.push(Trigger {
        when: Event::AnimationCompletes {
            object: "late".into(),
            path: None,
        },
        action: Action::SetVariable {
            variable: "completed".into(),
            op: VarOp::Add,
            value: Some(Value::Number(1.0).into()),
        },
        condition: None,
        disabled: false,
    });

    // Valid playable course: object starts past timeline end and must never fire AnimationCompletes.
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    assert_eq!(player.next_wake_ms(), Some(2000));
    player.handle(&Input::Tick { ms: 2000 });
    assert_eq!(player.value("completed"), Some(Value::Number(0.0)));

    // Unvalidated inverted window (end_ms < start_ms) must not clamp downward or fire early at end_ms.
    let mut inverted = course.clone();
    let late = &mut inverted.slide_mut("slide").unwrap().objects[0];
    late.timing.start_ms = 1500;
    late.timing.end_ms = Some(800);
    assert_eq!(
        crate::entrance_finish_ms(late, late.entrance.as_ref().unwrap(), 2000, 2),
        1700
    );
    let mut player = Player::new_unvalidated(&inverted);
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 900 });
    assert_eq!(player.value("completed"), Some(Value::Number(0.0)));
    // Once past end_ms (800), next wake is the object's start_ms (1500), never 0 from clamped starts.
    assert_eq!(player.next_wake_ms(), Some(600));
}

fn course() -> Course {
    Course::from_json(HELLO).unwrap()
}

fn click(o: &str) -> Input {
    Input::Click { object: o.into() }
}

fn has(effects: &[Effect], e: &Effect) -> bool {
    effects.contains(e)
}

fn slide_entered(id: &str) -> Effect {
    Effect::SlideEntered { slide: id.into() }
}

fn warned(effects: &[Effect]) -> bool {
    effects.iter().any(|e| matches!(e, Effect::Warning { .. }))
}

/// Drive the player to the quiz slide via the tabs interaction.
fn to_quiz(p: &mut Player<'_>) {
    assert!(has(&p.handle(&Input::Start), &slide_entered("s-intro")));
    p.handle(&Input::Tick { ms: 1000 });
    assert!(has(
        &p.handle(&click("btn-start")),
        &slide_entered("s-tabs")
    ));
    for t in ["tab1", "tab2", "tab3"] {
        p.handle(&click(t));
    }
    assert!(has(&p.handle(&click("btn-next")), &slide_entered("s-quiz")));
}

#[test]
fn link_clicks_run_open_url_and_slide_jumps_without_firing_object_clicks() {
    use coursecraft_course::{Autofit, Link, ObjectKind, TextRun, TextStyle};

    let mut course = course();
    {
        let slide = course.slide_mut("s-intro").unwrap();
        let title = slide
            .objects
            .iter_mut()
            .find(|object| object.id == "title")
            .expect("title");
        title.kind = ObjectKind::Text {
            fill: None,
            text: "Go".into(),
            style: TextStyle::default(),
            runs: vec![TextRun {
                weight: None,
                text: "Go".into(),
                bold: None,
                italic: None,
                underline: None,
                size: None,
                color: None,
                link: Some(Link::Url {
                    url: "https://example.com".into(),
                }),
                font: None,
                strikethrough: None,
                baseline: None,
                letter_spacing: None,
                highlight: None,
                shadow: None,
                caps: None,
                underline_style: None,
                underline_color: None,
            }],
            paragraphs: Vec::new(),
            autofit: Autofit::None,
            text_style: None,
            outline: None,
            point_text: false,
        };
        slide.triggers.push(Trigger {
            action: Action::SetVariable {
                variable: "tabs_seen".into(),
                op: VarOp::Assign,
                value: Some(Value::Number(99.0).into()),
            },
            when: Event::Click {
                object: "title".into(),
            },
            condition: None,
            disabled: false,
        });
    }

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    let effects = player.handle(&Input::LinkClicked {
        object: "title".into(),
        link: Link::Url {
            url: "https://example.com".into(),
        },
    });
    assert_eq!(
        effects,
        vec![Effect::OpenUrl {
            url: "https://example.com".into(),
            window: None
        }]
    );
    assert_eq!(
        player.variable("tabs_seen"),
        Some(&Value::Number(0.0)),
        "a link click must not also fire the object's click trigger"
    );

    let effects = player.handle(&Input::LinkClicked {
        object: "title".into(),
        link: Link::Url {
            url: "javascript:alert(1)".into(),
        },
    });
    assert!(warned(&effects));

    let effects = player.handle(&Input::LinkClicked {
        object: "title".into(),
        link: Link::Slide {
            slide: "s-tabs".into(),
        },
    });
    assert!(has(&effects, &slide_entered("s-tabs")));
    assert_eq!(player.variable("tabs_seen"), Some(&Value::Number(0.0)));
}

#[test]
fn run_javascript_action_emits_its_effect() {
    let mut course = course();
    course
        .slide_mut("s-intro")
        .expect("intro")
        .triggers
        .push(Trigger {
            action: Action::RunJavaScript {
                code: "CourseCraft.setVar('tabs_seen', 1);".into(),
            },
            when: Event::Click {
                object: "title".into(),
            },
            condition: None,
            disabled: false,
        });

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    let effects = player.handle(&click("title"));
    assert!(
        effects.contains(&Effect::RunJavaScript {
            code: "CourseCraft.setVar('tabs_seen', 1);".into()
        }),
        "{effects:?}"
    );
}

#[test]
fn set_variable_input_changes_the_variable_and_fires_its_trigger() {
    let c = course();
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 1000 });
    player.handle(&click("btn-start"));
    assert!(has(
        &player.handle(&click("tab1")),
        &Effect::VariableChanged {
            variable: "tabs_seen".into(),
            value: Value::Number(1.0)
        }
    ));

    let effects = player.handle(&Input::SetVariable {
        variable: "tabs_seen".into(),
        value: Value::Number(3.0),
    });
    assert!(has(
        &effects,
        &Effect::VariableChanged {
            variable: "tabs_seen".into(),
            value: Value::Number(3.0)
        }
    ));
    assert!(
        effects.contains(&Effect::StateChanged {
            object: "btn-next".into(),
            state: "normal".into()
        }),
        "the variable_changes trigger must fire: {effects:?}"
    );

    let wrong_type = player.handle(&Input::SetVariable {
        variable: "tabs_seen".into(),
        value: Value::Text("three".into()),
    });
    assert!(warned(&wrong_type), "a wrong type must warn");
    assert_eq!(player.variable("tabs_seen"), Some(&Value::Number(3.0)));
}

#[test]
fn full_playthrough_passes() {
    let c = course();
    let mut p = Player::new(&c).expect("player");

    let fx = p.handle(&Input::Start);
    assert_eq!(fx.first(), Some(&slide_entered("s-intro")));

    // Start button only appears at 1000 ms.
    assert!(warned(&p.handle(&click("btn-start"))));
    p.handle(&Input::Tick { ms: 1000 });
    assert!(has(
        &p.handle(&click("btn-start")),
        &slide_entered("s-tabs")
    ));

    // Next is disabled until all three tabs are seen.
    assert_eq!(p.handle(&click("btn-next")), vec![]);

    let fx = p.handle(&click("tab1"));
    assert_eq!(
        fx,
        vec![
            Effect::VariableChanged {
                variable: "tabs_seen".into(),
                value: Value::Number(1.0)
            },
            Effect::LayerShown { layer: "l1".into() },
            Effect::StateChanged {
                object: "tab1".into(),
                state: "visited".into()
            },
        ]
    );
    // A second click on a visited tab doesn't count again.
    assert_eq!(p.handle(&click("tab1")), vec![]);
    assert_eq!(p.variable("tabs_seen"), Some(&Value::Number(1.0)));

    let fx = p.handle(&click("tab2"));
    assert!(has(&fx, &Effect::LayerHidden { layer: "l1".into() }));
    let fx = p.handle(&click("tab3"));
    assert!(has(
        &fx,
        &Effect::StateChanged {
            object: "btn-next".into(),
            state: "normal".into()
        }
    ));

    assert!(has(&p.handle(&click("btn-next")), &slide_entered("s-quiz")));

    // Submit with nothing selected.
    assert_eq!(p.handle(&click("btn-submit")), vec![Effect::AnswerRequired]);

    // Wrong answer, one attempt left.
    p.handle(&Input::SelectChoice { choice: "a".into() });
    let fx = p.handle(&click("btn-submit"));
    assert!(has(
        &fx,
        &Effect::QuestionAnswered {
            slide: "s-quiz".into(),
            correct: false,
            points: 0,
            attempts_left: Some(1)
        }
    ));
    assert!(has(
        &fx,
        &Effect::LayerShown {
            layer: "incorrect".into()
        }
    ));
    p.handle(&click("btn-try-again"));
    assert!(p.state().visible_layers.is_empty());

    // Right answer.
    let fx = p.handle(&Input::SelectChoice { choice: "b".into() });
    assert!(has(
        &fx,
        &Effect::ChoiceSelected {
            choice: "a".into(),
            selected: false
        }
    ));
    let fx = p.handle(&click("btn-submit"));
    assert!(has(
        &fx,
        &Effect::QuestionAnswered {
            slide: "s-quiz".into(),
            correct: true,
            points: 10,
            attempts_left: Some(0)
        }
    ));

    let fx = p.handle(&click("btn-continue-ok"));
    assert!(has(&fx, &slide_entered("s-results")));
    assert!(has(
        &fx,
        &Effect::Score {
            raw: 10,
            max: 10,
            percent: 100,
            status: CompletionStatus::Passed
        }
    ));
    assert!(has(
        &fx,
        &Effect::Completion {
            status: CompletionStatus::Passed
        }
    ));
}

#[test]
fn exhausted_attempts_fail_the_quiz() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    to_quiz(&mut p);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("btn-submit"));
    p.handle(&click("btn-try-again"));
    p.handle(&Input::SelectChoice { choice: "c".into() });
    let fx = p.handle(&click("btn-submit"));
    assert!(has(
        &fx,
        &Effect::QuestionAnswered {
            slide: "s-quiz".into(),
            correct: false,
            points: 0,
            attempts_left: Some(0)
        }
    ));
    // Locked now.
    assert!(warned(
        &p.handle(&Input::SelectChoice { choice: "b".into() })
    ));
    let fx = p.handle(&Input::Next);
    assert!(has(
        &fx,
        &Effect::Score {
            raw: 0,
            max: 10,
            percent: 0,
            status: CompletionStatus::Failed
        }
    ));
}

#[test]
fn keyboard_objects_follow_the_same_click_rules_without_changing_state() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(
        p.keyboard_objects(),
        vec!["btn-about".to_owned()],
        "the start button is not on screen yet"
    );
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(
        p.keyboard_objects(),
        vec!["btn-start".to_owned(), "btn-about".to_owned()]
    );

    p.handle(&click("btn-about"));
    assert_eq!(
        p.keyboard_objects(),
        vec!["btn-close".to_owned()],
        "the modal layer blocks base clicks and contributes its own button"
    );
    p.handle(&click("btn-close"));
    assert_eq!(
        p.keyboard_objects(),
        vec!["btn-start".to_owned(), "btn-about".to_owned()],
        "hiding the layer restores the base-layer objects"
    );
    let before = p.state().clone();
    let first = p.keyboard_objects();
    assert_eq!(p.keyboard_objects(), first);
    assert_eq!(p.state(), &before, "the query must not change state");
}

#[test]
fn modal_layer_blocks_base_clicks_and_closes_itself() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    assert!(has(
        &p.handle(&click("btn-about")),
        &Effect::LayerShown {
            layer: "about".into()
        }
    ));
    assert_eq!(
        p.handle(&click("btn-start")),
        vec![],
        "base click passed through a modal layer"
    );
    assert_eq!(
        p.handle(&click("btn-close")),
        vec![Effect::LayerHidden {
            layer: "about".into()
        }]
    );
    assert!(has(
        &p.handle(&click("btn-start")),
        &slide_entered("s-tabs")
    ));
}

#[test]
fn timeline_reaches_and_ends_fire_once() {
    let mut c = course();
    let s = c.slide_mut("s-intro").unwrap();
    s.triggers.push(Trigger {
        action: Action::ShowLayer {
            layer: "about".into(),
            others: None,
        },
        when: Event::TimelineReaches {
            ms: 2000,
            layer: None,
            cue: None,
        },
        condition: None,
        disabled: false,
    });
    s.triggers.push(Trigger {
        action: Action::JumpToSlide {
            target: coursecraft_course::SlideTarget::Next,
        },
        when: Event::TimelineEnds { layer: None },
        condition: None,
        disabled: false,
    });
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(!has(
        &p.handle(&Input::Tick { ms: 1500 }),
        &Effect::LayerShown {
            layer: "about".into()
        }
    ));
    assert!(has(
        &p.handle(&Input::Tick { ms: 600 }),
        &Effect::LayerShown {
            layer: "about".into()
        }
    ));
    assert!(has(
        &p.handle(&Input::Tick { ms: 5000 }),
        &slide_entered("s-tabs")
    ));
}

#[test]
fn timeline_reaches_cue_fires_at_cue_time_and_moves_with_cue() {
    let mut c = Course::from_json(HELLO).expect("hello");
    let s = c.slide_mut("s-intro").unwrap();
    s.cue_points.push(coursecraft_course::SlideCue {
        id: "beat1".into(),
        name: "Beat 1".into(),
        at_ms: 1500,
    });
    s.triggers.push(Trigger {
        action: Action::ShowLayer {
            layer: "about".into(),
            others: None,
        },
        when: Event::TimelineReaches {
            ms: 0,
            layer: None,
            cue: Some("beat1".into()),
        },
        condition: None,
        disabled: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(!has(
        &p.handle(&Input::Tick { ms: 1400 }),
        &Effect::LayerShown {
            layer: "about".into()
        }
    ));
    assert!(has(
        &p.handle(&Input::Tick { ms: 200 }),
        &Effect::LayerShown {
            layer: "about".into()
        }
    ));

    // Moving the cue moves when the trigger fires.
    c.slide_mut("s-intro").unwrap().cue_points[0].at_ms = 3000;
    let mut p2 = Player::new(&c).expect("player");
    p2.handle(&Input::Start);
    assert!(!has(
        &p2.handle(&Input::Tick { ms: 1600 }),
        &Effect::LayerShown {
            layer: "about".into()
        }
    ));
    assert!(!has(
        &p2.handle(&Input::Tick { ms: 1300 }),
        &Effect::LayerShown {
            layer: "about".into()
        }
    ));
    assert!(has(
        &p2.handle(&Input::Tick { ms: 200 }),
        &Effect::LayerShown {
            layer: "about".into()
        }
    ));
}

#[test]
fn trigger_loops_are_cut_off_not_hung() {
    let mut c = course();
    c.variables.push(VariableDef {
        name: "x".into(),
        value: Value::Number(0.0),
        random_start: None,
        empty_when_zero: false,
    });
    c.slide_mut("s-intro").unwrap().triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "x".into(),
            op: VarOp::Add,
            value: Some(Value::Number(1.0).into()),
        },
        when: Event::VariableChanges {
            variable: "x".into(),
        },
        condition: None,
        disabled: false,
    });
    c.slide_mut("s-intro").unwrap().triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "x".into(),
            op: VarOp::Add,
            value: Some(Value::Number(1.0).into()),
        },
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::Warning { message } if message.contains("trigger loop")))
    );
    // Still usable afterwards.
    p.handle(&Input::Tick { ms: 1000 });
    assert!(has(
        &p.handle(&click("btn-start")),
        &slide_entered("s-tabs")
    ));
}

#[test]
fn suspend_and_resume_continue_where_left_off() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&click("btn-start"));
    p.handle(&click("tab1"));
    p.handle(&click("tab2"));

    let saved = serde_json::to_string(p.state()).unwrap();
    let state: PlayerState = serde_json::from_str(&saved).unwrap();
    let mut q = Player::resume(&c, state).unwrap();
    let fx = q.handle(&click("tab3"));
    assert!(has(
        &fx,
        &Effect::StateChanged {
            object: "btn-next".into(),
            state: "normal".into()
        }
    ));

    let bad = PlayerState {
        slide: 99,
        ..PlayerState::default()
    };
    assert!(Player::resume(&c, bad).is_err());
}

#[test]
fn invalid_course_is_refused() {
    let mut c = course();
    c.scenes.clear();
    assert!(Player::new(&c).is_err());
}

#[test]
fn input_gates() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    assert!(warned(&p.handle(&Input::Tick { ms: 10 })));
    p.handle(&Input::Start);
    assert!(warned(&p.handle(&Input::Start)));
    assert!(warned(&p.handle(&click("does-not-exist"))));
    assert!(warned(&p.handle(&Input::GoTo {
        slide: "nope".into()
    })));
    // Previous on the first slide does nothing.
    assert_eq!(p.handle(&Input::Previous), vec![]);
}

/// Throw thousands of arbitrary inputs at the player: it must never panic.
#[test]
fn input_storm_never_panics() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    let mut inputs = vec![
        Input::Start,
        Input::Submit,
        Input::Next,
        Input::Previous,
        Input::Tick { ms: 0 },
        Input::Tick { ms: 777 },
        Input::Tick { ms: u32::MAX },
        Input::Key {
            key: "Enter".into(),
        },
        Input::GoTo {
            slide: "s-quiz".into(),
        },
        Input::GoTo {
            slide: "s-intro".into(),
        },
    ];
    for s in c.slides() {
        for id in s.local_ids() {
            inputs.push(click(id));
            inputs.push(Input::HoverStart { object: id.into() });
            inputs.push(Input::MediaEnded {
                object: id.into(),
                since_ms: None,
                duration_ms: None,
            });
        }
    }
    for ch in ["a", "b", "c", "zzz"] {
        inputs.push(Input::SelectChoice { choice: ch.into() });
    }
    inputs.push(Input::TextEntered {
        text: "é".repeat(4000),
    });
    inputs.push(Input::SequenceMoved {
        choice: "a".into(),
        to: usize::MAX,
    });
    inputs.push(Input::MatchSelected {
        left: "p1".into(),
        right: Some("p1".into()),
    });
    inputs.push(Input::MatchSelected {
        left: "nope".into(),
        right: None,
    });
    inputs.push(Input::HotspotClicked {
        x: f32::NAN,
        y: f32::INFINITY,
    });
    inputs.push(Input::DragDropped {
        item: "nope".into(),
        target: Some(String::new()),
        x: f32::NEG_INFINITY,
        y: 1.0e20,
    });
    inputs.push(Input::PlayerPause);
    inputs.push(Input::PlayerResume);
    inputs.push(Input::PlayerSeek { ms: 0 });
    inputs.push(Input::PlayerSeek { ms: 777 });
    inputs.push(Input::PlayerSeek { ms: u64::MAX });
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..20_000 {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let i = usize::try_from(seed >> 33).unwrap() % inputs.len();
        let _ = p.handle(&inputs[i]);
    }
}

const PASS_INPUTS: &str = include_str!("../../../examples/hello-course/pass.inputs.json");

fn to_suspend_string(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::from("cc1:");
    let (chunks, rem) = bytes.as_chunks::<3>();
    for &[b0, b1, b2] in chunks {
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        out.push(TABLE[(b2 & 0x3f) as usize] as char);
    }
    match rem.len() {
        1 => {
            let b0 = rem[0];
            out.push(TABLE[(b0 >> 2) as usize] as char);
            out.push(TABLE[((b0 & 0x03) << 4) as usize] as char);
        }
        2 => {
            let b0 = rem[0];
            let b1 = rem[1];
            out.push(TABLE[(b0 >> 2) as usize] as char);
            out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
            out.push(TABLE[((b1 & 0x0f) << 2) as usize] as char);
        }
        _ => {}
    }
    out
}

#[test]
fn suspend_round_trip_hello_course_partway() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&click("btn-start"));
    p.handle(&click("tab1"));
    p.handle(&click("tab2"));

    let encoded = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &encoded).expect("decode failed");
    let mut resumed = Player::resume(&c, decoded).expect("resume failed");
    let start_fx = resumed.handle(&Input::Start);
    assert_eq!(start_fx.first(), Some(&slide_entered("s-tabs")));

    assert_eq!(resumed.current_slide().unwrap().id, "s-tabs");
    assert_eq!(resumed.object_state("tab1"), Some("visited"));
    assert_eq!(resumed.object_state("tab2"), Some("visited"));
    assert_eq!(resumed.variable("tabs_seen"), Some(&Value::Number(2.0)));

    let fx = resumed.handle(&click("tab3"));
    assert!(has(
        &fx,
        &Effect::StateChanged {
            object: "btn-next".into(),
            state: "normal".into(),
        }
    ));
    assert_eq!(resumed.object_state("btn-next"), Some("normal"));

    let fx2 = resumed.handle(&click("btn-next"));
    assert!(has(&fx2, &slide_entered("s-quiz")));
}

#[test]
fn suspend_round_trip_hello_course_pass_script() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    let inputs: Vec<Input> = serde_json::from_str(PASS_INPUTS).unwrap();
    for input in &inputs {
        p.handle(input);
    }
    assert_eq!(p.current_slide().unwrap().id, "s-results");
    assert_eq!(
        p.state().answers.get("s-quiz").map(|a| a.correct),
        Some(true)
    );

    let encoded = encode_suspend(&c, p.state());
    println!(
        "pass.inputs.json encoded suspend data: {encoded} (len: {})",
        encoded.len()
    );
    assert!(
        encoded.len() < 200,
        "encoded length was {} characters (>= 200): {encoded}",
        encoded.len()
    );

    let decoded = decode_suspend(&c, &encoded).expect("decode failed");
    assert_eq!(decoded.answers, p.state().answers);
    assert_eq!(decoded.slide, p.state().slide);
    assert_eq!(decoded.visited, p.state().visited);
    assert_eq!(decoded.variables, p.state().variables);
    assert_eq!(decoded.object_states, p.state().object_states);
    assert!(!decoded.started);
}

#[test]
fn suspend_round_trip_fresh_state() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    let encoded = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &encoded).expect("decode failed");

    assert_eq!(decoded.slide, p.state().slide);
    assert_eq!(decoded.visited, p.state().visited);
    assert_eq!(decoded.variables, p.state().variables);
    assert_eq!(decoded.answers, p.state().answers);
    assert_eq!(decoded.object_states, p.state().object_states);
    assert!(!decoded.started);

    let mut resumed = Player::resume(&c, decoded).expect("resume failed");
    let fx = resumed.handle(&Input::Start);
    assert_eq!(fx.first(), Some(&slide_entered("s-intro")));
    assert_eq!(resumed.current_slide().unwrap().id, "s-intro");
}

#[test]
fn suspend_hostile_prefix_and_base64() {
    let c = course();

    assert_eq!(
        decode_suspend(&c, "cc0:AQID"),
        Err(SuspendError::InvalidPrefix)
    );
    assert_eq!(
        decode_suspend(&c, "something"),
        Err(SuspendError::InvalidPrefix)
    );
    assert_eq!(decode_suspend(&c, ""), Err(SuspendError::InvalidPrefix));

    assert_eq!(
        decode_suspend(&c, "cc1:abc+def"),
        Err(SuspendError::InvalidBase64)
    );
    assert_eq!(
        decode_suspend(&c, "cc1:abc/def"),
        Err(SuspendError::InvalidBase64)
    );
    assert_eq!(
        decode_suspend(&c, "cc1:abc=def"),
        Err(SuspendError::InvalidBase64)
    );
    assert_eq!(
        decode_suspend(&c, "cc1:abc def"),
        Err(SuspendError::InvalidBase64)
    );
    assert_eq!(
        decode_suspend(&c, "cc1:a"),
        Err(SuspendError::InvalidBase64)
    );
    assert_eq!(
        decode_suspend(&c, "cc1:abcde"),
        Err(SuspendError::InvalidBase64)
    );
}

#[test]
fn suspend_hostile_truncated_at_every_cut_point() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    let inputs: Vec<Input> = serde_json::from_str(PASS_INPUTS).unwrap();
    for input in &inputs {
        p.handle(input);
    }
    let encoded = encode_suspend(&c, p.state());

    for cut in 0..encoded.len() {
        let prefix = &encoded[..cut];
        // The later sections are optional, so data that ends right before them is whole: it is
        // what a version without them wrote. Any other cut is refused.
        if let Ok(state) = decode_suspend(&c, prefix) {
            assert_eq!(encode_suspend(&c, &state), prefix, "cut at len {cut}");
        }
    }
}

#[test]
fn suspend_hostile_out_of_range_indices() {
    let c = course();

    // Slide index out of range (999). Leading 0x00 is quiz_attempts (hello has a quiz).
    let bad_slide = to_suspend_string(&[0x00, 0xe7, 0x07, 0x00, 0x00, 0x00, 0x00]);
    assert_eq!(
        decode_suspend(&c, &bad_slide),
        Err(SuspendError::InvalidSlideIndex)
    );

    // Visited slide index out of range (999)
    let bad_visited = to_suspend_string(&[0x00, 0x00, 0x01, 0xe7, 0x07, 0x00, 0x00, 0x00]);
    assert_eq!(
        decode_suspend(&c, &bad_visited),
        Err(SuspendError::InvalidSlideIndex)
    );

    // Modified object states slide index out of range (999)
    let bad_mod_slide = to_suspend_string(&[0x00, 0x00, 0x00, 0x01, 0xe7, 0x07, 0x00, 0x00, 0x00]);
    assert_eq!(
        decode_suspend(&c, &bad_mod_slide),
        Err(SuspendError::InvalidSlideIndex)
    );

    // Modified object states object index out of range (999 on slide 0)
    let bad_obj = to_suspend_string(&[
        0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0xe7, 0x07, 0x00, 0x00, 0x00,
    ]);
    assert_eq!(
        decode_suspend(&c, &bad_obj),
        Err(SuspendError::InvalidObjectIndex)
    );

    // Modified object states state index out of range (999 on object 0)
    let bad_state = to_suspend_string(&[
        0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0xe7, 0x07, 0x00, 0x00,
    ]);
    assert_eq!(
        decode_suspend(&c, &bad_state),
        Err(SuspendError::InvalidStateIndex)
    );

    // Variable index out of range (999)
    let bad_var = to_suspend_string(&[0x00, 0x00, 0x00, 0x00, 0x01, 0xe7, 0x07, 0x00, 0x00]);
    assert_eq!(
        decode_suspend(&c, &bad_var),
        Err(SuspendError::InvalidVariableIndex)
    );

    // Answer slide index out of range (999)
    let bad_ans_slide = to_suspend_string(&[
        0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0xe7, 0x07, 0x01, 0x01, 0x0a,
    ]);
    assert_eq!(
        decode_suspend(&c, &bad_ans_slide),
        Err(SuspendError::InvalidSlideIndex)
    );
}

#[test]
fn suspend_hostile_variable_type_mismatch() {
    let c = course();
    // Variable index 0 is tabs_seen (Number). Encoded with tag 2 (Text "hello")
    let mismatch = to_suspend_string(&[
        0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x02, 0x05, 0x68, 0x65, 0x6c, 0x6c, 0x6f, 0x00,
    ]);
    assert_eq!(
        decode_suspend(&c, &mismatch),
        Err(SuspendError::VariableTypeMismatch)
    );
}

#[test]
fn suspend_hostile_trailing_bytes() {
    let c = course();
    // Valid body for fresh state: slide 0, visited 0, mod_slides 0, vars 0, ans 0.
    // Followed by trailing byte 0x42.
    let trailing = to_suspend_string(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x42]);
    assert_eq!(
        decode_suspend(&c, &trailing),
        Err(SuspendError::TrailingBytes)
    );
}

#[test]
fn suspend_hostile_huge_varint_count() {
    let c = course();
    // 10 continuation bytes exceeding 64 bits
    let overflow_varint = to_suspend_string(&[
        0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01,
    ]);
    assert_eq!(
        decode_suspend(&c, &overflow_varint),
        Err(SuspendError::InvalidVarint)
    );

    // Visited count = 65535, but only 0 bytes remain
    let huge_count = to_suspend_string(&[0x00, 0x00, 0xff, 0xff, 0x03]);
    assert_eq!(
        decode_suspend(&c, &huge_count),
        Err(SuspendError::Truncated)
    );
}

// ---------------------------------------------------------------- Media tests

fn media_test_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "media-test",
        "title": "Media Test",
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "btn_next",
                            "kind": { "type": "button", "label": "Next" },
                            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 50.0 },
                            "timing": { "start_ms": 0 }
                        },
                        {
                            "id": "aud_base1",
                            "kind": { "type": "audio", "src": "base1.mp3", "autoplay": false },
                            "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 0 }
                        },
                        {
                            "id": "aud_base2",
                            "kind": { "type": "audio", "src": "base2.mp3", "autoplay": false },
                            "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 0 }
                        },
                        {
                            "id": "aud_auto",
                            "kind": { "type": "audio", "src": "auto.mp3", "autoplay": true },
                            "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 1000 }
                        },
                        {
                            "id": "txt1",
                            "kind": { "type": "text", "text": "Hello" },
                            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 50.0 },
                            "timing": { "start_ms": 0 }
                        }
                    ],
                    "layers": [
                        {
                            "id": "l_pause",
                            "name": "Pause Layer",
                            "duration_ms": 3000,
                            "pause_base_timeline": true,
                            "objects": [
                                {
                                    "id": "aud_layer",
                                    "kind": { "type": "audio", "src": "layer.mp3", "autoplay": false },
                                    "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                                    "timing": { "start_ms": 0 }
                                }
                            ]
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "btn_next" },
                            "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                        },
                        {
                            "when": { "event": "media_ends", "object": "aud_base1" },
                            "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "aud_s2",
                            "kind": { "type": "audio", "src": "s2.mp3", "autoplay": false },
                            "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 0 }
                        }
                    ]
                }
            ]
        }]
    });
    Course::from_json(&json.to_string()).unwrap()
}

fn lottie_test_course(loop_playback: bool, ends_trigger: bool) -> Course {
    let triggers = if ends_trigger {
        serde_json::json!([
            {
                "when": { "event": "media_ends", "object": "lot1" },
                "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
            }
        ])
    } else {
        serde_json::json!([])
    };
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "lottie-test",
        "title": "Lottie Test",
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "play",
                            "kind": { "type": "button", "label": "Play" },
                            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 50.0 }
                        },
                        {
                            "id": "pause",
                            "kind": { "type": "button", "label": "Pause" },
                            "frame": { "x": 0.0, "y": 60.0, "w": 100.0, "h": 50.0 }
                        },
                        {
                            "id": "stop",
                            "kind": { "type": "button", "label": "Stop" },
                            "frame": { "x": 0.0, "y": 120.0, "w": 100.0, "h": 50.0 }
                        },
                        {
                            "id": "lot1",
                            "kind": {
                                "type": "lottie",
                                "src": "anim.json",
                                "loop": loop_playback,
                                "autoplay": false
                            },
                            "frame": { "x": 200.0, "y": 0.0, "w": 200.0, "h": 200.0 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "play" },
                            "action": { "action": "play_media", "object": "lot1" }
                        },
                        {
                            "when": { "event": "click", "object": "pause" },
                            "action": { "action": "pause_media", "object": "lot1" }
                        },
                        {
                            "when": { "event": "click", "object": "stop" },
                            "action": { "action": "stop_media", "object": "lot1" }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000
                }
            ]
        }]
    });
    let mut course: Course = Course::from_json(&json.to_string()).unwrap();
    course.scenes[0].slides[0]
        .triggers
        .extend(serde_json::from_value::<Vec<Trigger>>(triggers).unwrap_or_default());
    course
}

#[test]
fn lottie_play_pause_stop_drive_the_media_clock() {
    let course = lottie_test_course(false, false);
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    assert!(!player.is_media_playing("lot1"));
    assert_eq!(player.media_clock_ms("lot1"), None);

    let fx = player.handle(&click("play"));
    assert!(has(&fx, &media_effect("lot1", MediaOp::Play)));
    assert!(player.is_media_playing("lot1"));
    assert_eq!(player.media_clock_ms("lot1"), Some(0));

    player.handle(&Input::Tick { ms: 250 });
    assert_eq!(player.media_clock_ms("lot1"), Some(250));

    let fx = player.handle(&click("pause"));
    assert!(has(&fx, &media_effect("lot1", MediaOp::Pause)));
    assert!(player.is_media_paused("lot1"));
    player.handle(&Input::Tick { ms: 250 });
    assert_eq!(
        player.media_clock_ms("lot1"),
        Some(250),
        "a paused animation must keep its position"
    );

    let fx = player.handle(&click("play"));
    assert!(has(&fx, &media_effect("lot1", MediaOp::Play)));
    assert_eq!(
        player.media_clock_ms("lot1"),
        Some(0),
        "play restarts the animation"
    );
    player.handle(&Input::Tick { ms: 100 });
    assert_eq!(player.media_clock_ms("lot1"), Some(100));

    let fx = player.handle(&click("stop"));
    assert!(has(&fx, &media_effect("lot1", MediaOp::Stop)));
    assert!(!player.is_media_playing("lot1"));
    assert_eq!(
        player.media_clock_ms("lot1"),
        None,
        "stop forgets the position so the first frame shows again"
    );
}

#[test]
fn lottie_media_ends_fires_triggers_for_a_non_looping_animation() {
    let course = lottie_test_course(false, true);
    let mut player = Player::new(&course).unwrap();
    player.handle(&Input::Start);
    player.handle(&click("play"));
    assert!(player.is_media_playing("lot1"));

    let fx = player.handle(&Input::MediaEnded {
        object: "lot1".into(),
        since_ms: None,
        duration_ms: None,
    });
    assert!(
        has(&fx, &slide_entered("s2")),
        "media_ends should run the non-looping animation's trigger: {fx:?}"
    );
    assert!(!player.is_media_playing("lot1"));
}

fn background_course(looping: bool) -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "background",
        "title": "Background",
        "background_audio": { "src": "music.mp3", "volume": 0.35, "loop": looping },
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                {
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 5000,
                    "objects": [
                        { "id": "next", "kind": { "type": "button", "label": "Next" }, "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 50.0 } },
                        { "id": "pause", "kind": { "type": "button", "label": "Pause" }, "frame": { "x": 0.0, "y": 60.0, "w": 100.0, "h": 50.0 } },
                        { "id": "play", "kind": { "type": "button", "label": "Play" }, "frame": { "x": 0.0, "y": 120.0, "w": 100.0, "h": 50.0 } },
                        { "id": "stop", "kind": { "type": "button", "label": "Stop" }, "frame": { "x": 0.0, "y": 180.0, "w": 100.0, "h": 50.0 } },
                        { "id": "exit", "kind": { "type": "button", "label": "Exit" }, "frame": { "x": 0.0, "y": 240.0, "w": 100.0, "h": 50.0 } }
                    ],
                    "triggers": [
                        { "when": { "event": "click", "object": "next" }, "action": { "action": "jump_to_slide", "target": { "id": "s2" } } },
                        { "when": { "event": "click", "object": "pause" }, "action": { "action": "pause_media", "object": "Course.BackgroundAudio" } },
                        { "when": { "event": "click", "object": "play" }, "action": { "action": "play_media", "object": "Course.BackgroundAudio" } },
                        { "when": { "event": "click", "object": "stop" }, "action": { "action": "stop_media", "object": "Course.BackgroundAudio" } },
                        { "when": { "event": "click", "object": "exit" }, "action": { "action": "exit_course" } }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Two",
                    "duration_ms": 5000
                }
            ]
        }]
    });
    Course::from_json(&json.to_string()).unwrap()
}

fn background_play(op: MediaOp) -> Effect {
    media_effect(BACKGROUND_AUDIO_ID, op)
}

#[test]
fn background_audio_starts_with_the_course() {
    let c = background_course(true);
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(has(&fx, &background_play(MediaOp::Play)), "{fx:?}");
    assert!(p.is_media_playing(BACKGROUND_AUDIO_ID));
}

#[test]
fn a_slide_change_does_not_stop_background_audio() {
    let c = background_course(true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&click("next"));
    assert!(has(&fx, &slide_entered("s2")), "{fx:?}");
    assert!(
        !fx.iter().any(|effect| matches!(
            effect,
            Effect::Media { object, op: MediaOp::Stop } if object == BACKGROUND_AUDIO_ID
        )),
        "{fx:?}"
    );
    assert!(p.is_media_playing(BACKGROUND_AUDIO_ID));
}

#[test]
fn background_audio_loops_after_a_tick() {
    let c = background_course(true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 16 });
    let fx = p.handle(&Input::MediaEnded {
        object: BACKGROUND_AUDIO_ID.into(),
        since_ms: None,
        duration_ms: None,
    });
    assert!(has(&fx, &background_play(MediaOp::Play)), "{fx:?}");
    assert!(p.is_media_playing(BACKGROUND_AUDIO_ID));
}

#[test]
fn background_audio_reports_a_blocked_start_before_the_first_tick() {
    let c = background_course(true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::MediaEnded {
        object: BACKGROUND_AUDIO_ID.into(),
        since_ms: None,
        duration_ms: None,
    });
    assert!(!p.is_media_playing(BACKGROUND_AUDIO_ID));
    assert!(
        fx.iter().any(|effect| matches!(
            effect,
            Effect::Warning { message } if message.contains("background audio could not start")
        )),
        "{fx:?}"
    );
    assert!(!has(&fx, &background_play(MediaOp::Play)), "{fx:?}");
}

#[test]
fn background_audio_ends_when_loop_is_false() {
    let c = background_course(false);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 16 });
    let fx = p.handle(&Input::MediaEnded {
        object: BACKGROUND_AUDIO_ID.into(),
        since_ms: None,
        duration_ms: None,
    });
    assert!(!p.is_media_playing(BACKGROUND_AUDIO_ID));
    assert!(!has(&fx, &background_play(MediaOp::Play)), "{fx:?}");
}

#[test]
fn background_audio_pauses_and_plays_again() {
    let c = background_course(true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    let fx = p.handle(&click("pause"));
    assert!(has(&fx, &background_play(MediaOp::Pause)), "{fx:?}");
    assert!(!p.is_media_playing(BACKGROUND_AUDIO_ID));
    assert!(p.state().background.paused_by_author);

    let fx = p.handle(&click("play"));
    assert!(has(&fx, &background_play(MediaOp::Play)), "{fx:?}");
    assert!(p.is_media_playing(BACKGROUND_AUDIO_ID));
    assert!(!p.state().background.paused_by_author);
}

#[test]
fn a_stopped_background_track_reports_the_stale_end_warning() {
    let c = background_course(true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&click("stop"));
    assert!(has(&fx, &background_play(MediaOp::Stop)), "{fx:?}");
    assert!(!p.is_media_playing(BACKGROUND_AUDIO_ID));

    let fx = p.handle(&Input::MediaEnded {
        object: BACKGROUND_AUDIO_ID.into(),
        since_ms: None,
        duration_ms: None,
    });
    assert!(warned(&fx), "{fx:?}");
    assert!(!has(&fx, &background_play(MediaOp::Play)), "{fx:?}");
}

#[test]
fn exit_course_stops_background_audio_before_exiting() {
    let c = background_course(true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&click("exit"));
    let stop = fx
        .iter()
        .position(|effect| *effect == background_play(MediaOp::Stop));
    let exit = fx.iter().position(|effect| *effect == Effect::Exit);
    assert!(stop.is_some(), "{fx:?}");
    assert!(exit.is_some(), "{fx:?}");
    assert!(stop < exit, "{fx:?}");
    assert!(!p.is_media_playing(BACKGROUND_AUDIO_ID));
}

#[test]
fn background_audio_is_not_written_to_suspend_data() {
    let c = background_course(true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 16 });
    assert!(p.is_media_playing(BACKGROUND_AUDIO_ID));

    let encoded = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &encoded).unwrap();
    assert_eq!(decoded.background, crate::BackgroundState::default());
}

#[test]
fn the_example_course_has_no_background_audio_effects() {
    let c = course();
    assert!(c.background_audio.is_none());
    let inputs: Vec<Input> = serde_json::from_str(PASS_INPUTS).expect("inputs");
    let mut p = Player::new(&c).expect("player");
    for input in &inputs {
        let fx = p.handle(input);
        assert!(
            !fx.iter().any(|effect| matches!(
                effect,
                Effect::Media { object, .. } if object == BACKGROUND_AUDIO_ID
            )),
            "unexpected background effect for {input:?}: {fx:?}"
        );
    }
}

#[test]
fn rule1_track_what_plays_and_suspend_unchanged() {
    let trigger_course = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![
            Trigger {
                when: Event::Click {
                    object: "btn_next".into(),
                },
                action: Action::PlayMedia {
                    object: "aud_base1".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::Click {
                    object: "txt1".into(),
                },
                action: Action::PauseMedia {
                    object: "aud_base1".into(),
                },
                condition: None,
                disabled: false,
            },
        ];
        tc
    };
    let mut p = Player::new(&trigger_course).unwrap();
    p.handle(&Input::Start);

    assert!(!p.is_media_playing("aud_base1"));
    assert!(!p.is_media_paused("aud_base1"));

    p.handle(&Input::Click {
        object: "btn_next".into(),
    });
    assert!(p.is_media_playing("aud_base1"));
    assert!(!p.is_media_paused("aud_base1"));

    p.handle(&Input::Click {
        object: "txt1".into(),
    });
    assert!(!p.is_media_playing("aud_base1"));
    assert!(p.is_media_paused("aud_base1"));

    // Check suspend: encode and decode suspend data, verifying media_playback is not in suspend data
    let encoded = encode_suspend(p.course(), p.state());
    let decoded_state = decode_suspend(p.course(), &encoded).unwrap();
    assert!(decoded_state.media_playback.is_empty());
}

#[test]
fn rule2_slide_exit_stops_media_before_slide_entered() {
    let c = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![
            Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::PlayMedia {
                    object: "aud_base1".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::PlayMedia {
                    object: "aud_base2".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::PauseMedia {
                    object: "aud_base2".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::Click {
                    object: "btn_next".into(),
                },
                action: Action::JumpToSlide {
                    target: coursecraft_course::SlideTarget::Id("s2".into()),
                },
                condition: None,
                disabled: false,
            },
        ];
        tc
    };

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(p.is_media_playing("aud_base1"));
    assert!(p.is_media_paused("aud_base2"));

    let fx = p.handle(&click("btn_next"));

    // Find indices of Stop for aud_base1, aud_base2, and SlideEntered for s2
    let stop1 = fx
        .iter()
        .position(|e| {
            e == &Effect::Media {
                object: "aud_base1".into(),
                op: crate::MediaOp::Stop,
            }
        })
        .unwrap();
    let stop2 = fx
        .iter()
        .position(|e| {
            e == &Effect::Media {
                object: "aud_base2".into(),
                op: crate::MediaOp::Stop,
            }
        })
        .unwrap();
    let entered = fx
        .iter()
        .position(|e| e == &Effect::SlideEntered { slide: "s2".into() })
        .unwrap();

    assert!(stop1 < entered, "stop1 must be before slide_entered");
    assert!(stop2 < entered, "stop2 must be before slide_entered");
    assert!(!p.is_media_playing("aud_base1"));
    assert!(!p.is_media_paused("aud_base2"));
}

#[test]
fn rule3_layer_hidden_stops_media_on_layer() {
    let c = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![
            Trigger {
                when: Event::Click {
                    object: "btn_next".into(),
                },
                action: Action::ShowLayer {
                    layer: "l_pause".into(),
                    others: None,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::TimelineStarts {
                    layer: Some("l_pause".into()),
                },
                action: Action::PlayMedia {
                    object: "aud_layer".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::Click {
                    object: "txt1".into(),
                },
                action: Action::HideLayer {
                    layer: Some("l_pause".into()),
                },
                condition: None,
                disabled: false,
            },
        ];
        tc
    };

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // Show layer -> plays aud_layer
    p.handle(&click("btn_next"));
    assert!(p.is_media_playing("aud_layer"));

    // Hide layer -> aud_layer receives Media { Stop }
    let fx = p.handle(&click("txt1"));
    assert!(has(
        &fx,
        &Effect::Media {
            object: "aud_layer".into(),
            op: crate::MediaOp::Stop
        }
    ));
    assert!(has(
        &fx,
        &Effect::LayerHidden {
            layer: "l_pause".into()
        }
    ));
    assert!(!p.is_media_playing("aud_layer"));
}

#[test]
fn rule4_base_timeline_pausing_and_resuming() {
    let c = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![
            Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::PlayMedia {
                    object: "aud_base1".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::PlayMedia {
                    object: "aud_base2".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::PauseMedia {
                    object: "aud_base2".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::Click {
                    object: "btn_next".into(),
                },
                action: Action::ShowLayer {
                    layer: "l_pause".into(),
                    others: None,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::Click {
                    object: "txt1".into(),
                },
                action: Action::HideLayer {
                    layer: Some("l_pause".into()),
                },
                condition: None,
                disabled: false,
            },
        ];
        tc
    };

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    assert!(p.is_media_playing("aud_base1"));
    assert!(p.is_media_paused("aud_base2"));

    // Showing pause_base_timeline layer pauses playing base-layer media (aud_base1)
    let fx = p.handle(&click("btn_next"));
    assert!(has(
        &fx,
        &Effect::Media {
            object: "aud_base1".into(),
            op: crate::MediaOp::Pause
        }
    ));
    // aud_base2 was paused by author, so it is already paused and does not get an extra pause
    assert!(!has(
        &fx,
        &Effect::Media {
            object: "aud_base2".into(),
            op: crate::MediaOp::Pause
        }
    ));

    // Hiding the layer resumes aud_base1 with Play, but aud_base2 (author-paused) stays paused!
    let fx = p.handle(&click("txt1"));
    assert!(has(
        &fx,
        &Effect::Media {
            object: "aud_base1".into(),
            op: crate::MediaOp::Play
        }
    ));
    assert!(!has(
        &fx,
        &Effect::Media {
            object: "aud_base2".into(),
            op: crate::MediaOp::Play
        }
    ));
    assert!(p.is_media_playing("aud_base1"));
    assert!(p.is_media_paused("aud_base2"));
}

#[test]
fn rule5_media_ended_semantics() {
    let c = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![
            Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::PlayMedia {
                    object: "aud_base1".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::MediaEnds {
                    object: "aud_base1".into(),
                },
                action: Action::JumpToSlide {
                    target: coursecraft_course::SlideTarget::Id("s2".into()),
                },
                condition: None,
                disabled: false,
            },
        ];
        tc
    };

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(p.is_media_playing("aud_base1"));

    // MediaEnded for an object that is NOT playing (aud_base2) is ignored with warning
    let fx = p.handle(&Input::MediaEnded {
        object: "aud_base2".into(),
        since_ms: None,
        duration_ms: None,
    });
    assert!(warned(&fx));
    assert_eq!(p.current_slide().unwrap().id, "s1");

    // MediaEnded for playing object aud_base1 marks it stopped and fires media_ends (jumps to s2)
    let fx = p.handle(&Input::MediaEnded {
        object: "aud_base1".into(),
        since_ms: None,
        duration_ms: None,
    });
    assert!(!p.is_media_playing("aud_base1"));
    assert!(has(&fx, &Effect::SlideEntered { slide: "s2".into() }));
    assert_eq!(p.current_slide().unwrap().id, "s2");

    // Delayed/stale MediaEnded for aud_base1 after slide change is now ignored with warning
    let fx = p.handle(&Input::MediaEnded {
        object: "aud_base1".into(),
        since_ms: None,
        duration_ms: None,
    });
    assert!(warned(&fx));
}

fn set_audio_options(
    course: &mut Course,
    id: &str,
    autoplay: bool,
    volume: f32,
    trim: Option<Trim>,
) {
    let object = course.scenes[0].slides[0]
        .objects
        .iter_mut()
        .find(|object| object.id == id)
        .expect("audio object");
    if let ObjectKind::Audio {
        autoplay: current_autoplay,
        volume: current_volume,
        trim: current_trim,
        ..
    } = &mut object.kind
    {
        *current_autoplay = autoplay;
        *current_volume = volume;
        *current_trim = trim;
    }
}

#[test]
fn trimmed_autoplay_audio_seeks_to_its_start_after_play() {
    let mut c = media_test_course();
    set_audio_options(
        &mut c,
        "aud_base1",
        true,
        1.0,
        Some(Trim {
            start_ms: 1000,
            end_ms: Some(3000),
        }),
    );
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    let play = fx
        .iter()
        .position(|effect| effect == &media_effect("aud_base1", MediaOp::Play));
    let seek = fx
        .iter()
        .position(|effect| effect == &seek_effect("aud_base1", 1000));
    assert!(play.is_some() && seek.is_some(), "{fx:?}");
    assert!(play < seek, "MediaSeek must follow Play: {fx:?}");
}

#[test]
fn media_time_past_trim_end_stops_and_fires_media_ends_once() {
    let mut c = media_test_course();
    set_audio_options(
        &mut c,
        "aud_base1",
        true,
        1.0,
        Some(Trim {
            start_ms: 1000,
            end_ms: Some(3000),
        }),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::MediaTime {
        object: "aud_base1".into(),
        at_ms: 3000.0,
        duration_ms: None,
        since_ms: None,
    });
    assert!(
        has(&fx, &media_effect("aud_base1", MediaOp::Stop)),
        "{fx:?}"
    );
    assert!(!p.is_media_playing("aud_base1"));
    assert_eq!(
        fx.iter()
            .filter(|effect| **effect == slide_entered("s2"))
            .count(),
        1,
        "the media_ends trigger runs once: {fx:?}"
    );

    let fx = p.handle(&Input::MediaEnded {
        object: "aud_base1".into(),
        since_ms: None,
        duration_ms: None,
    });
    assert!(warned(&fx));
}

#[test]
fn media_time_before_trim_end_changes_nothing() {
    let mut c = media_test_course();
    set_audio_options(
        &mut c,
        "aud_base1",
        true,
        1.0,
        Some(Trim {
            start_ms: 1000,
            end_ms: Some(3000),
        }),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::MediaTime {
        object: "aud_base1".into(),
        at_ms: 2000.0,
        duration_ms: None,
        since_ms: None,
    });
    assert!(fx.is_empty(), "{fx:?}");
    assert!(p.is_media_playing("aud_base1"));
}

#[test]
fn untrimmed_audio_ignores_media_time() {
    let mut c = media_test_course();
    set_audio_options(&mut c, "aud_base1", true, 1.0, None);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::MediaTime {
        object: "aud_base1".into(),
        at_ms: 4000.0,
        duration_ms: None,
        since_ms: None,
    });
    assert!(fx.is_empty(), "{fx:?}");
    assert!(p.is_media_playing("aud_base1"));
}

#[test]
fn player_seek_maps_a_trimmed_autoplay_object_and_clamps_to_its_end() {
    let mut c = media_test_course();
    set_audio_options(
        &mut c,
        "aud_auto",
        true,
        1.0,
        Some(Trim {
            start_ms: 500,
            end_ms: Some(2000),
        }),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    let fx = p.handle(&Input::PlayerSeek { ms: 2500 });
    assert!(has(&fx, &seek_effect("aud_auto", 2000)), "{fx:?}");

    let fx = p.handle(&Input::PlayerSeek { ms: 1500 });
    assert!(has(&fx, &seek_effect("aud_auto", 1000)), "{fx:?}");
}

#[test]
fn rule6_invalid_targets_warn() {
    let c = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![
            // Target missing object
            Trigger {
                when: Event::Click {
                    object: "btn_next".into(),
                },
                action: Action::PlayMedia {
                    object: "nonexistent".into(),
                },
                condition: None,
                disabled: false,
            },
            // Target non-media object (txt1)
            Trigger {
                when: Event::Click {
                    object: "txt1".into(),
                },
                action: Action::PlayMedia {
                    object: "txt1".into(),
                },
                condition: None,
                disabled: false,
            },
        ];
        tc
    };

    let mut p = Player::new_unvalidated(&c);
    p.handle(&Input::Start);

    let fx = p.handle(&click("btn_next"));
    assert!(warned(&fx));
    assert!(!fx.iter().any(|e| matches!(e, Effect::Media { .. })));

    let fx = p.handle(&click("txt1"));
    assert!(warned(&fx));
    assert!(!fx.iter().any(|e| matches!(e, Effect::Media { .. })));
}

#[test]
fn rule7_autoplay_at_start_ms() {
    let c = media_test_course();
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    // aud_auto starts at 1000 ms, so at 0 ms it does not play
    assert!(!has(
        &fx,
        &Effect::Media {
            object: "aud_auto".into(),
            op: crate::MediaOp::Play
        }
    ));
    assert!(!p.is_media_playing("aud_auto"));

    // Tick to 1000 ms
    let fx = p.handle(&Input::Tick { ms: 1000 });
    assert!(has(
        &fx,
        &Effect::Media {
            object: "aud_auto".into(),
            op: crate::MediaOp::Play
        }
    ));
    assert!(p.is_media_playing("aud_auto"));
}

// ---------------------------------------------------------------- learner pause and seek

/// A slide with cues at 1000 and 2000 ms, an end cue, and a motion path.
fn seek_test_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "seek-test",
        "title": "Seek Test",
        "variables": [{ "name": "flag", "value": false }],
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "btn_next",
                            "kind": { "type": "button", "label": "Next" },
                            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 50.0 },
                            "timing": { "start_ms": 0 }
                        },
                        {
                            "id": "txt1",
                            "kind": { "type": "text", "text": "Hi" },
                            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 50.0 },
                            "timing": { "start_ms": 0 },
                            "motion_paths": [{
                                "id": "p",
                                "points": [{ "x": 0.0, "y": 0.0 }, { "x": 300.0, "y": 0.0 }],
                                "duration_ms": 1000,
                                "easing": "linear",
                                "relative": true
                            }]
                        },
                        {
                            "id": "btn_layer",
                            "kind": { "type": "button", "label": "Layer" },
                            "frame": { "x": 0.0, "y": 100.0, "w": 100.0, "h": 50.0 },
                            "timing": { "start_ms": 0 }
                        }
                    ],
                    "layers": [{
                        "id": "l1",
                        "name": "Layer 1",
                        "duration_ms": 5000,
                        "objects": [],
                        "triggers": [{
                            "when": { "event": "timeline_reaches", "ms": 1000, "layer": "l1" },
                            "action": { "action": "open_url", "url": "https://x.test/layer" }
                        }]
                    }],
                    "triggers": [
                        {
                            "when": { "event": "timeline_reaches", "ms": 2000 },
                            "action": { "action": "open_url", "url": "https://x.test/r2000" }
                        },
                        {
                            "when": { "event": "timeline_reaches", "ms": 1000 },
                            "action": { "action": "open_url", "url": "https://x.test/r1000" }
                        },
                        {
                            "when": { "event": "timeline_ends" },
                            "action": { "action": "open_url", "url": "https://x.test/end" }
                        },
                        {
                            "when": { "event": "timeline_starts" },
                            "action": { "action": "move_on_path", "object": "txt1", "path": "p" }
                        },
                        {
                            "when": { "event": "click", "object": "btn_layer" },
                            "action": { "action": "show_layer", "layer": "l1" }
                        },
                        {
                            "when": { "event": "click", "object": "btn_next" },
                            "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": []
                }
            ]
        }]
    });
    Course::from_json(&json.to_string()).unwrap()
}

fn media_effect(object: &str, op: MediaOp) -> Effect {
    Effect::Media {
        object: object.into(),
        op,
    }
}

fn seek_effect(object: &str, ms: u64) -> Effect {
    Effect::MediaSeek {
        object: object.into(),
        ms,
    }
}

fn urls(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::OpenUrl { url, .. } => {
                Some(url.trim_start_matches("https://x.test/").to_owned())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn player_pause_freezes_clocks_but_other_inputs_still_run() {
    let c = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![
            Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::PlayMedia {
                    object: "aud_base1".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::Click {
                    object: "txt1".into(),
                },
                action: Action::OpenUrl {
                    url: "https://x.test/clicked".into(),
                    window: None,
                },
                condition: None,
                disabled: false,
            },
        ];
        tc
    };
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.slide_elapsed_ms(), 1000);
    assert!(p.is_media_playing("aud_base1"));
    assert!(p.is_media_playing("aud_auto"));

    let fx = p.handle(&Input::PlayerPause);
    assert!(p.player_paused());
    assert_eq!(
        p.media_state("aud_base1"),
        Some(MediaPlaybackState::PausedByPlayer)
    );
    assert_eq!(
        p.media_state("aud_auto"),
        Some(MediaPlaybackState::PausedByPlayer)
    );
    assert!(has(&fx, &media_effect("aud_base1", MediaOp::Pause)));
    assert!(has(&fx, &media_effect("aud_auto", MediaOp::Pause)));

    // A tick moves no clock and no cue.
    assert_eq!(p.handle(&Input::Tick { ms: 1000 }), vec![]);
    assert_eq!(p.slide_elapsed_ms(), 1000);

    // Other inputs still run while the learner has paused.
    assert_eq!(urls(&p.handle(&click("txt1"))), vec!["clicked".to_owned()]);

    let fx = p.handle(&Input::PlayerResume);
    assert!(!p.player_paused());
    assert!(p.is_media_playing("aud_base1"));
    assert!(p.is_media_playing("aud_auto"));
    assert!(has(&fx, &media_effect("aud_base1", MediaOp::Play)));

    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.slide_elapsed_ms(), 2000);
}

#[test]
fn player_pause_leaves_an_author_timeline_pause_alone() {
    let c = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![
            Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::PlayMedia {
                    object: "aud_base1".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::Click {
                    object: "btn_next".into(),
                },
                action: Action::ShowLayer {
                    layer: "l_pause".into(),
                    others: None,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::Click {
                    object: "txt1".into(),
                },
                action: Action::HideLayer {
                    layer: Some("l_pause".into()),
                },
                condition: None,
                disabled: false,
            },
        ];
        tc
    };
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(p.is_media_playing("aud_base1"));

    // The author's pause holds the base clock and the media.
    p.handle(&click("btn_next"));
    assert_eq!(
        p.media_state("aud_base1"),
        Some(MediaPlaybackState::PausedByTimeline)
    );

    // The learner pausing changes nothing that the author already paused.
    assert!(p.handle(&Input::PlayerPause).is_empty());
    assert_eq!(
        p.media_state("aud_base1"),
        Some(MediaPlaybackState::PausedByTimeline)
    );

    // The author's hold ends while the learner is paused: the media waits for
    // the learner's resume instead of playing.
    let fx = p.handle(&click("txt1"));
    assert!(!has(&fx, &media_effect("aud_base1", MediaOp::Play)));
    assert_eq!(
        p.media_state("aud_base1"),
        Some(MediaPlaybackState::PausedByPlayer)
    );

    // The learner's resume plays it, because the author's hold is gone.
    let fx = p.handle(&Input::PlayerResume);
    assert!(has(&fx, &media_effect("aud_base1", MediaOp::Play)));
    assert!(p.is_media_playing("aud_base1"));
}

#[test]
fn player_resume_keeps_an_author_base_pause_held() {
    let c = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![
            Trigger {
                when: Event::TimelineStarts { layer: None },
                action: Action::PlayMedia {
                    object: "aud_base1".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::Click {
                    object: "btn_next".into(),
                },
                action: Action::PauseTimeline { timeline: None },
                condition: None,
                disabled: false,
            },
        ];
        tc
    };
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("btn_next"));
    assert!(p.state().base.paused);

    // Player pause then resume must not clear the author's base pause.
    p.handle(&Input::PlayerPause);
    p.handle(&Input::PlayerResume);
    assert!(p.state().base.paused);
    // Nothing was playing when the learner paused, so nothing starts.
    assert_eq!(
        p.media_state("aud_base1"),
        Some(MediaPlaybackState::PausedByTimeline)
    );
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.slide_elapsed_ms(), 0);
}

#[test]
fn tick_during_player_pause_stops_timers_and_motion() {
    let c = seek_test_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 500 });
    let before = p.sample_object("txt1").map(|s| s.offset.0);
    assert!(before.is_some_and(|x| x > 0.0));

    p.handle(&Input::PlayerPause);
    let fx = p.handle(&Input::Tick { ms: 1500 });
    assert!(urls(&fx).is_empty(), "no cue fires while paused");
    assert_eq!(p.slide_elapsed_ms(), 500);
    assert_eq!(p.sample_object("txt1").map(|s| s.offset.0), before);

    // The reach at 1000 ms still fires once the learner resumes.
    let fx = p.handle(&Input::PlayerResume);
    assert!(urls(&fx).is_empty());
    let fx = p.handle(&Input::Tick { ms: 500 });
    assert_eq!(urls(&fx), vec!["r1000".to_owned()]);
}

#[test]
fn forward_seek_fires_cues_in_order_and_once() {
    let c = seek_test_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    let fx = p.handle(&Input::PlayerSeek { ms: 3000 });
    assert_eq!(urls(&fx), vec!["r1000".to_owned(), "r2000".to_owned()]);
    assert_eq!(p.slide_elapsed_ms(), 3000);

    // Later ticks do not repeat anything, and neither does a repeat seek.
    assert!(urls(&p.handle(&Input::Tick { ms: 1000 })).is_empty());
    assert!(urls(&p.handle(&Input::PlayerSeek { ms: 3000 })).is_empty());

    // Reaching the duration fires the end cue exactly once.
    let fx = p.handle(&Input::PlayerSeek { ms: 5000 });
    assert_eq!(urls(&fx), vec!["end".to_owned()]);
    assert!(urls(&p.handle(&Input::Tick { ms: 5000 })).is_empty());
}

#[test]
fn showing_layers_in_reverse_keeps_authored_order() {
    let mut c = course();
    if let Some(slide) = c.slide_mut("s-tabs") {
        for layer in &mut slide.layers {
            // Let layers stack instead of hiding the previous one.
            layer.hide_other_layers = false;
        }
    }
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&click("btn-start"));
    // Show the frontmost layer first, then a layer behind it.
    p.handle(&click("tab3"));
    p.handle(&click("tab1"));
    assert_eq!(
        p.state().visible_layers,
        vec!["l1".to_owned(), "l3".to_owned()],
        "visible layers follow slide.layers, not the order they were shown"
    );
}

#[test]
fn resume_puts_visible_layers_back_into_authored_order_and_drops_nothing() {
    let c = course();
    let state = PlayerState {
        slide: 1, // s-tabs
        visible_layers: vec!["l3".to_owned(), "ghost".to_owned(), "l1".to_owned()],
        ..PlayerState::default()
    };
    let p = Player::resume(&c, state).expect("resume");
    assert_eq!(
        p.state().visible_layers,
        vec!["l1".to_owned(), "l3".to_owned(), "ghost".to_owned()]
    );
}

#[test]
fn seek_moves_only_the_base_clock_not_layers() {
    let c = seek_test_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("btn_layer"));
    assert_eq!(p.state().visible_layers, vec!["l1".to_owned()]);
    assert_eq!(p.state().layer_clocks.get("l1").map(|c| c.ms), Some(0));

    let fx = p.handle(&Input::PlayerSeek { ms: 2500 });
    assert_eq!(urls(&fx), vec!["r1000".to_owned(), "r2000".to_owned()]);
    assert_eq!(p.slide_elapsed_ms(), 2500);
    assert_eq!(p.state().layer_clocks.get("l1").map(|c| c.ms), Some(0));

    // The layer's own clock still advances with a tick afterwards.
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.state().layer_clocks.get("l1").map(|c| c.ms), Some(1000));
}

#[test]
fn back_seek_rearms_later_cues_and_the_end() {
    let c = seek_test_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::PlayerSeek { ms: 5000 });
    assert_eq!(
        urls(&fx),
        vec!["r1000".to_owned(), "r2000".to_owned(), "end".to_owned()]
    );

    // Going back fires nothing by itself, but re-arms the cues ahead.
    assert!(urls(&p.handle(&Input::PlayerSeek { ms: 1000 })).is_empty());
    assert_eq!(p.slide_elapsed_ms(), 1000);
    let fx = p.handle(&Input::PlayerSeek { ms: 2500 });
    assert_eq!(urls(&fx), vec!["r2000".to_owned()]);
    let fx = p.handle(&Input::PlayerSeek { ms: 5000 });
    assert_eq!(urls(&fx), vec!["end".to_owned()]);
}

#[test]
fn back_seek_does_not_undo_states_or_variables() {
    let c = {
        let mut tc = seek_test_course();
        tc.scenes[0].slides[0].triggers.push(Trigger {
            when: Event::TimelineReaches {
                ms: 1000,
                layer: None,
                cue: None,
            },
            action: Action::ChangeState {
                object: "txt1".into(),
                state: "hidden".into(),
            },
            condition: None,
            disabled: false,
        });
        tc.scenes[0].slides[0].triggers.push(Trigger {
            when: Event::TimelineReaches {
                ms: 1000,
                layer: None,
                cue: None,
            },
            action: Action::SetVariable {
                variable: "flag".into(),
                op: VarOp::Assign,
                value: Some(Value::Bool(true).into()),
            },
            condition: None,
            disabled: false,
        });
        tc
    };
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("btn_layer"));
    p.handle(&Input::PlayerSeek { ms: 1500 });
    assert_eq!(p.object_state("txt1"), Some("hidden"));
    assert_eq!(p.variable("flag"), Some(&Value::Bool(true)));
    p.handle(&Input::PlayerSeek { ms: 0 });
    assert_eq!(p.object_state("txt1"), Some("hidden"));
    assert_eq!(p.variable("flag"), Some(&Value::Bool(true)));
    assert_eq!(p.state().visible_layers, vec!["l1".to_owned()]);
    assert!(p.state().visited.contains("s1"));
}

#[test]
fn seek_repositions_autoplay_media_and_stops_media_ahead_of_the_clock() {
    let c = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![Trigger {
            when: Event::TimelineStarts { layer: None },
            action: Action::PlayMedia {
                object: "aud_base1".into(),
            },
            condition: None,
            disabled: false,
        }];
        tc
    };
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(p.is_media_playing("aud_base1"));

    // Forward past the 1000 ms autoplay point: Play comes before MediaSeek.
    let fx = p.handle(&Input::PlayerSeek { ms: 2000 });
    let play = fx
        .iter()
        .position(|e| e == &media_effect("aud_auto", MediaOp::Play));
    let seek = fx.iter().position(|e| e == &seek_effect("aud_auto", 1000));
    assert!(play.is_some() && seek.is_some(), "{fx:?}");
    assert!(play < seek, "MediaSeek must follow Play: {fx:?}");
    assert!(p.is_media_playing("aud_auto"));

    // Back before its start: it stops. Trigger-started media is left alone.
    let fx = p.handle(&Input::PlayerSeek { ms: 500 });
    assert!(has(&fx, &media_effect("aud_auto", MediaOp::Stop)));
    assert!(!p.is_media_playing("aud_auto"));
    assert!(!p.is_media_paused("aud_auto"));
    assert!(!fx.iter().any(|e| matches!(
        e,
        Effect::Media { object, .. } | Effect::MediaSeek { object, .. } if object == "aud_base1"
    )));
    assert!(p.is_media_playing("aud_base1"));

    // Forward again: it plays from the new position.
    let fx = p.handle(&Input::PlayerSeek { ms: 2000 });
    assert!(has(&fx, &media_effect("aud_auto", MediaOp::Play)));
    assert!(has(&fx, &seek_effect("aud_auto", 1000)));

    // Past the slide end it is outside its timing window and stops.
    let fx = p.handle(&Input::PlayerSeek { ms: 5000 });
    assert!(has(&fx, &media_effect("aud_auto", MediaOp::Stop)));
}

#[test]
fn seek_while_player_paused_positions_without_playing() {
    let c = media_test_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerPause);
    let fx = p.handle(&Input::PlayerSeek { ms: 2000 });
    assert!(!fx.iter().any(|e| matches!(
        e,
        Effect::Media {
            op: MediaOp::Play,
            ..
        }
    )));
    assert!(has(&fx, &seek_effect("aud_auto", 1000)));
    assert_eq!(
        p.media_state("aud_auto"),
        Some(MediaPlaybackState::PausedByPlayer)
    );

    let fx = p.handle(&Input::PlayerResume);
    assert!(has(&fx, &media_effect("aud_auto", MediaOp::Play)));
}

#[test]
fn media_played_by_a_trigger_during_player_pause_waits_for_resume() {
    let c = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![Trigger {
            when: Event::Click {
                object: "txt1".into(),
            },
            action: Action::PlayMedia {
                object: "aud_base1".into(),
            },
            condition: None,
            disabled: false,
        }];
        tc
    };
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerPause);
    let fx = p.handle(&click("txt1"));
    assert!(!has(&fx, &media_effect("aud_base1", MediaOp::Play)));
    assert_eq!(
        p.media_state("aud_base1"),
        Some(MediaPlaybackState::PausedByPlayer)
    );
    let fx = p.handle(&Input::PlayerResume);
    assert!(has(&fx, &media_effect("aud_base1", MediaOp::Play)));
}

#[test]
fn hostile_seek_values_are_clamped() {
    let c = seek_test_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerSeek { ms: u64::MAX });
    assert_eq!(p.slide_elapsed_ms(), 5000);
    p.handle(&Input::PlayerSeek { ms: 0 });
    assert_eq!(p.slide_elapsed_ms(), 0);
    p.handle(&Input::PlayerSeek { ms: 1 });
    p.handle(&Input::PlayerSeek { ms: 4_294_967_296 });
    assert_eq!(p.slide_elapsed_ms(), 5000);
    p.handle(&Input::PlayerSeek { ms: 2500 });
    assert_eq!(p.slide_elapsed_ms(), 2500);
}

#[test]
fn seek_targets_an_auto_pause_layer_and_returns_to_the_base_when_it_hides() {
    let c = {
        let mut tc = media_test_course();
        tc.scenes[0].slides[0].triggers = vec![
            Trigger {
                when: Event::Click {
                    object: "btn_next".into(),
                },
                action: Action::ShowLayer {
                    layer: "l_pause".into(),
                    others: None,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::Click {
                    object: "txt1".into(),
                },
                action: Action::HideLayer {
                    layer: Some("l_pause".into()),
                },
                condition: None,
                disabled: false,
            },
        ];
        tc
    };
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&click("btn_next"));
    // `auto` plus `pause_base_timeline` now seeks the layer's own clock.
    assert!(p.seek_allowed());
    let fx = p.handle(&Input::PlayerSeek { ms: 2000 });
    assert!(!warned(&fx));
    assert_eq!(p.slide_elapsed_ms(), 1000);
    assert_eq!(
        p.state().layer_clocks.get("l_pause").map(|c| c.ms),
        Some(2000)
    );

    p.handle(&click("txt1"));
    assert!(p.seek_allowed());
    p.handle(&Input::PlayerSeek { ms: 2000 });
    assert_eq!(p.slide_elapsed_ms(), 2000);
}

#[test]
fn entering_another_slide_clears_the_player_pause() {
    let c = media_test_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerPause);
    assert!(p.player_paused());
    let fx = p.handle(&click("btn_next"));
    assert!(has(&fx, &slide_entered("s2")));
    assert!(!p.player_paused());
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.slide_elapsed_ms(), 1000);
}

#[test]
fn a_suspend_round_trip_does_not_carry_the_player_pause() {
    let c = media_test_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerPause);
    let encoded = encode_suspend(p.course(), p.state());
    let decoded = decode_suspend(p.course(), &encoded).unwrap();
    assert!(!decoded.player_paused);
    let resumed = Player::resume(p.course(), decoded).unwrap();
    assert!(!resumed.player_paused());
}

#[test]
fn seek_info_reports_clock_duration_and_pause() {
    let c = media_test_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(
        p.seek_info(),
        SeekInfo {
            elapsed_ms: 0,
            duration_ms: 5000,
            paused: false,
            seek_allowed: true,
        }
    );
    p.handle(&Input::PlayerSeek { ms: 1500 });
    p.handle(&Input::PlayerPause);
    assert_eq!(
        p.seek_info(),
        SeekInfo {
            elapsed_ms: 1500,
            duration_ms: 5000,
            paused: true,
            seek_allowed: true,
        }
    );
}

#[test]
fn builtins_at_entry_and_navigation() {
    let c = course();
    let mut p = Player::new(&c).expect("player");

    // Before start: SlideNumber is 0, TotalSlides is 4, Progress is 0
    assert_eq!(p.value("Course.SlideNumber"), Some(Value::Number(0.0)));
    assert_eq!(p.value("Course.TotalSlides"), Some(Value::Number(4.0)));
    assert_eq!(p.value("Course.Progress"), Some(Value::Number(0.0)));
    assert_eq!(p.value("Course.ScorePoints"), Some(Value::Number(0.0)));
    assert_eq!(p.value("Course.ScorePercent"), Some(Value::Number(0.0)));
    assert_eq!(p.value("Slide.ElapsedMs"), Some(Value::Number(0.0)));

    // After start: entered slide 0 (s-intro), SlideNumber is 1, visited 1 of 4 (25%)
    p.handle(&Input::Start);
    assert_eq!(p.value("Course.SlideNumber"), Some(Value::Number(1.0)));
    assert_eq!(p.value("Course.TotalSlides"), Some(Value::Number(4.0)));
    assert_eq!(p.value("Course.Progress"), Some(Value::Number(25.0)));

    // Advance to slide 1 (s-tabs): visited 2 of 4 (50%)
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&click("btn-start"));
    assert_eq!(p.value("Course.SlideNumber"), Some(Value::Number(2.0)));
    assert_eq!(p.value("Course.Progress"), Some(Value::Number(50.0)));

    // Click tabs and move to s-quiz: visited 3 of 4 (75%)
    for t in ["tab1", "tab2", "tab3"] {
        p.handle(&click(t));
    }
    p.handle(&click("btn-next"));
    assert_eq!(p.value("Course.SlideNumber"), Some(Value::Number(3.0)));
    assert_eq!(p.value("Course.Progress"), Some(Value::Number(75.0)));

    // Answer quiz and navigate to results: visited 4 of 4 (100%)
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("btn-submit"));
    p.handle(&click("btn-continue-ok"));
    assert_eq!(p.value("Course.SlideNumber"), Some(Value::Number(4.0)));
    assert_eq!(p.value("Course.Progress"), Some(Value::Number(100.0)));
}

#[test]
fn a_practice_question_adds_nothing_to_the_score() {
    let mut c = course();
    for slide in c.scenes.iter_mut().flat_map(|s| s.slides.iter_mut()) {
        if let Some(q) = slide.question.as_mut() {
            q.practice = true;
        }
    }
    assert!(
        !c.has_graded_questions(),
        "practice questions are not graded"
    );
    let mut p = Player::new(&c).expect("player");
    to_quiz(&mut p);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("btn-submit"));
    assert_eq!(p.value("Course.ScorePoints"), Some(Value::Number(0.0)));
    assert_eq!(
        p.value("Course.ScorePercent"),
        Some(Value::Number(100.0)),
        "as a course with no scored questions"
    );
}

#[test]
fn builtins_pass_percent_and_pass_points() {
    let mut c = course();
    let p = Player::new(&c).expect("player");
    assert_eq!(p.value("Quiz.PassingPercent"), Some(Value::Number(80.0)));
    assert_eq!(
        p.value("Quiz.PassingPoints"),
        Some(Value::Number(8.0)),
        "80% of 10"
    );
    if let Some(quiz) = c.quiz.as_mut() {
        quiz.passing_percent = 65;
    }
    let p = Player::new(&c).expect("player");
    assert_eq!(
        p.value("Quiz.PassingPoints"),
        Some(Value::Number(7.0)),
        "6.5 points round up: 6 would not pass"
    );
    c.quiz = None;
    let p = Player::new(&c).expect("player");
    assert_eq!(p.value("Quiz.PassingPercent"), Some(Value::Number(0.0)));
    assert_eq!(p.value("Quiz.PassingPoints"), Some(Value::Number(0.0)));
}

#[test]
fn builtins_score_points_and_percent() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    to_quiz(&mut p);

    // Before quiz answer: points = 0, percent = 0
    assert_eq!(p.value("Course.ScorePoints"), Some(Value::Number(0.0)));
    assert_eq!(p.value("Course.ScorePercent"), Some(Value::Number(0.0)));

    // Answer correctly (choice "b", 10 points)
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("btn-submit"));
    assert_eq!(p.value("Course.ScorePoints"), Some(Value::Number(10.0)));
    assert_eq!(p.value("Course.ScorePercent"), Some(Value::Number(100.0)));

    // Course with no questions: ScorePoints = 0, ScorePercent = 100
    let mut no_q_course = course();
    for scene in &mut no_q_course.scenes {
        for slide in &mut scene.slides {
            slide.question = None;
            slide
                .triggers
                .retain(|t| !matches!(t.action, Action::SubmitQuestion));
        }
    }
    let p_no_q = Player::new(&no_q_course).unwrap();
    assert_eq!(p_no_q.value("Course.ScorePoints"), Some(Value::Number(0.0)));
    assert_eq!(
        p_no_q.value("Course.ScorePercent"),
        Some(Value::Number(100.0))
    );
}

#[test]
fn builtins_elapsed_ms_ticking_and_paused() {
    let mut c = course();
    // Add pause_timeline trigger to intro slide
    c.scenes[0].slides[0].triggers.push(Trigger {
        action: Action::PauseTimeline { timeline: None },
        when: Event::Click {
            object: "title".into(),
        },
        condition: None,
        disabled: false,
    });
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    assert_eq!(p.value("Slide.ElapsedMs"), Some(Value::Number(0.0)));
    p.handle(&Input::Tick { ms: 350 });
    assert_eq!(p.value("Slide.ElapsedMs"), Some(Value::Number(350.0)));

    // Pause base timeline
    p.handle(&click("title"));
    p.handle(&Input::Tick { ms: 200 });
    assert_eq!(p.value("Slide.ElapsedMs"), Some(Value::Number(350.0)));
}

#[test]
fn compare_condition_on_builtin_fires() {
    let mut c = course();
    // On s-tabs, clicking tab1 only changes state if Course.Progress >= 50
    c.scenes[0].slides[1].triggers[0].condition = Some(coursecraft_course::Condition::Compare {
        variable: "Course.Progress".into(),
        op: coursecraft_course::CmpOp::Ge,
        value: Value::Number(50.0).into(),
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&click("btn-start"));
    // On s-tabs, visited is 2/4 = 50%, so condition Course.Progress >= 50 holds!
    let fx = p.handle(&click("tab1"));
    assert!(has(
        &fx,
        &Effect::StateChanged {
            object: "tab1".into(),
            state: "visited".into()
        }
    ));
}

#[test]
fn suspend_round_trip_contains_no_builtins() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    to_quiz(&mut p);

    let state = p.state().clone();
    // State variables must only contain user variables
    for k in state.variables.keys() {
        assert!(
            coursecraft_course::Builtin::from_name(k).is_none(),
            "PlayerState.variables contained built-in: {k}"
        );
    }

    let encoded = encode_suspend(&c, &state);
    let decoded = decode_suspend(&c, &encoded).unwrap();
    for k in decoded.variables.keys() {
        assert!(
            coursecraft_course::Builtin::from_name(k).is_none(),
            "Decoded variables contained built-in: {k}"
        );
    }
}

#[test]
fn display_text_substitutions() {
    let mut c = course();
    c.variables.push(VariableDef {
        name: "num_int".into(),
        value: Value::Number(3.0),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "num_dec".into(),
        value: Value::Number(2.5),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "num_third".into(),
        value: Value::Number(0.33333),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "is_cool".into(),
        value: Value::Bool(true),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "msg".into(),
        value: Value::Text("hello world".into()),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "a".into(),
        value: Value::Text("1".into()),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "b".into(),
        value: Value::Text("2".into()),
        random_start: None,
        empty_when_zero: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    // Non-finite numbers can be placed in runtime state
    p.st.variables
        .insert("nan_var".into(), Value::Number(f64::NAN));

    // Whole numbers without decimals
    assert_eq!(p.display_text("Count: %num_int%"), "Count: 3");
    // Numbers with decimals (trimmed trailing zero)
    assert_eq!(p.display_text("Val: %num_dec%"), "Val: 2.5");
    assert_eq!(p.display_text("Third: %num_third%"), "Third: 0.33");
    // Booleans
    assert_eq!(p.display_text("Cool: %is_cool%"), "Cool: true");
    // Strings
    assert_eq!(p.display_text("Msg: %msg%"), "Msg: hello world");
    // Non-finite numbers
    assert_eq!(p.display_text("NaN: %nan_var%"), "NaN: 0");

    // Built-ins
    assert_eq!(
        p.display_text("Slide %Course.SlideNumber% of %Course.TotalSlides%"),
        "Slide 1 of 4"
    );
    assert_eq!(
        p.display_text("Progress: %Course.Progress%%%"),
        "Progress: 25%"
    );
    assert_eq!(
        p.display_text("Score: %Course.ScorePoints% (%Course.ScorePercent%%%)"),
        "Score: 0 (0%)"
    );
    assert_eq!(p.display_text("Time: %Slide.ElapsedMs%ms"), "Time: 0ms");

    // Escaped %
    assert_eq!(p.display_text("100%%"), "100%");
    assert_eq!(p.display_text("%%"), "%");
    assert_eq!(p.display_text("%%%%"), "%%");

    // Lone %
    assert_eq!(p.display_text("50% off!"), "50% off!");
    assert_eq!(p.display_text("lone %"), "lone %");
    assert_eq!(p.display_text("%"), "%");
    assert_eq!(p.display_text("%%%"), "%%");

    // Unknown variables
    assert_eq!(p.display_text("%nope%"), "%nope%");
    assert_eq!(p.display_text("before %nope% after"), "before %nope% after");

    // Adjacent variables
    assert_eq!(p.display_text("%a%%b%"), "12");

    // Long name > 128 chars left unchanged
    let long_name = "x".repeat(129);
    let long_placeholder = format!("%{long_name}%");
    assert_eq!(p.display_text(&long_placeholder), long_placeholder);
}

#[test]
fn display_text_fuzz_never_panics() {
    let c = course();
    let p = Player::new(&c).expect("player");

    let mut state = 123456789u64;
    let mut rng = move || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        state
    };

    let alphabet = [
        "%", "C", "o", "u", "r", "s", "e", ".", "P", "r", "g", "1", " ", "\n", "🦀", "€",
    ];

    for _ in 0..500 {
        let len = (rng() % 200) as usize;
        let mut s = String::new();
        for _ in 0..len {
            let idx = (rng() as usize) % alphabet.len();
            s.push_str(alphabet[idx]);
        }
        let out = p.display_text(&s);
        assert!(out.len() <= 65536);
    }
}

#[test]
fn easing_table() {
    use crate::ease;
    use coursecraft_course::Easing;

    // Linear
    assert_eq!(ease(Easing::Linear, 0.0), 0.0);
    assert_eq!(ease(Easing::Linear, 0.25), 0.25);
    assert_eq!(ease(Easing::Linear, 0.5), 0.5);
    assert_eq!(ease(Easing::Linear, 0.75), 0.75);
    assert_eq!(ease(Easing::Linear, 1.0), 1.0);

    // EaseIn (t³)
    assert_eq!(ease(Easing::EaseIn, 0.0), 0.0);
    assert_eq!(ease(Easing::EaseIn, 0.25), 0.015625);
    assert_eq!(ease(Easing::EaseIn, 0.5), 0.125);
    assert_eq!(ease(Easing::EaseIn, 0.75), 0.421875);
    assert_eq!(ease(Easing::EaseIn, 1.0), 1.0);

    // EaseOut (1 - (1-t)³)
    assert_eq!(ease(Easing::EaseOut, 0.0), 0.0);
    assert_eq!(ease(Easing::EaseOut, 0.25), 0.578125);
    assert_eq!(ease(Easing::EaseOut, 0.5), 0.875);
    assert_eq!(ease(Easing::EaseOut, 0.75), 0.984375);
    assert_eq!(ease(Easing::EaseOut, 1.0), 1.0);

    // EaseInOut
    assert_eq!(ease(Easing::EaseInOut, 0.0), 0.0);
    assert_eq!(ease(Easing::EaseInOut, 0.25), 0.0625);
    assert_eq!(ease(Easing::EaseInOut, 0.5), 0.5);
    assert_eq!(ease(Easing::EaseInOut, 0.75), 0.9375);
    assert_eq!(ease(Easing::EaseInOut, 1.0), 1.0);

    // Hostile / out of range values
    assert_eq!(ease(Easing::Linear, f32::NAN), 0.0);
    assert_eq!(ease(Easing::EaseIn, -10.0), 0.0);
    assert_eq!(ease(Easing::EaseOut, 10.0), 1.0);
}

#[test]
fn sampling_fade_and_fly_in() {
    use crate::animation::{AnimationPhase, sample_animation};
    use coursecraft_course::{AnimEffect, Animation, Direction, Easing, Rect, Size};

    let frame = Rect {
        x: 100.0,
        y: 100.0,
        w: 200.0,
        h: 100.0,
    };
    let slide_size = Size { w: 1280, h: 720 };

    // 1. Fade
    let fade = Animation {
        effect: AnimEffect::new("fade"),
        duration_ms: 500,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    };
    let f_in_0 = sample_animation(&fade, AnimationPhase::Entering, 0.0, frame, slide_size);
    let f_in_mid = sample_animation(&fade, AnimationPhase::Entering, 0.5, frame, slide_size);
    let f_in_1 = sample_animation(&fade, AnimationPhase::Entering, 1.0, frame, slide_size);
    assert_eq!(f_in_0.opacity, 0.0);
    assert_eq!(f_in_mid.opacity, 0.5);
    assert_eq!(f_in_1.opacity, 1.0);

    let f_out_0 = sample_animation(&fade, AnimationPhase::Exiting, 0.0, frame, slide_size);
    let f_out_mid = sample_animation(&fade, AnimationPhase::Exiting, 0.5, frame, slide_size);
    let f_out_1 = sample_animation(&fade, AnimationPhase::Exiting, 1.0, frame, slide_size);
    assert_eq!(f_out_0.opacity, 1.0);
    assert_eq!(f_out_mid.opacity, 0.5);
    assert_eq!(f_out_1.opacity, 0.0);

    // 2. FlyIn
    let fly_bottom = Animation {
        effect: AnimEffect::with_from("fly_in", Direction::Bottom),
        duration_ms: 500,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    };
    // Bottom: slide_size.h - frame.y = 720 - 100 = 620
    let fly_in_0 = sample_animation(
        &fly_bottom,
        AnimationPhase::Entering,
        0.0,
        frame,
        slide_size,
    );
    let fly_in_mid = sample_animation(
        &fly_bottom,
        AnimationPhase::Entering,
        0.5,
        frame,
        slide_size,
    );
    let fly_in_1 = sample_animation(
        &fly_bottom,
        AnimationPhase::Entering,
        1.0,
        frame,
        slide_size,
    );
    assert_eq!(fly_in_0.offset, (0.0, 620.0));
    assert_eq!(fly_in_mid.offset, (0.0, 310.0));
    assert_eq!(fly_in_1.offset, (0.0, 0.0));

    let fly_out_0 = sample_animation(&fly_bottom, AnimationPhase::Exiting, 0.0, frame, slide_size);
    let fly_out_mid =
        sample_animation(&fly_bottom, AnimationPhase::Exiting, 0.5, frame, slide_size);
    let fly_out_1 = sample_animation(&fly_bottom, AnimationPhase::Exiting, 1.0, frame, slide_size);
    assert_eq!(fly_out_0.offset, (0.0, 0.0));
    assert_eq!(fly_out_mid.offset, (0.0, 310.0));
    assert_eq!(fly_out_1.offset, (0.0, 620.0));
}

#[test]
fn sampling_zoom() {
    use crate::animation::{AnimationPhase, sample_animation};
    use coursecraft_course::{AnimEffect, Animation, Easing, Rect, Size};

    let frame = Rect {
        x: 100.0,
        y: 100.0,
        w: 200.0,
        h: 100.0,
    };
    let slide_size = Size { w: 1280, h: 720 };

    // 3. Zoom
    let zoom = Animation {
        effect: AnimEffect::new("zoom"),
        duration_ms: 500,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    };
    let z_in_0 = sample_animation(&zoom, AnimationPhase::Entering, 0.0, frame, slide_size);
    let z_in_mid = sample_animation(&zoom, AnimationPhase::Entering, 0.5, frame, slide_size);
    let z_in_1 = sample_animation(&zoom, AnimationPhase::Entering, 1.0, frame, slide_size);
    assert_eq!(z_in_0.scale, (0.0, 0.0));
    assert_eq!(z_in_0.opacity, 0.0);
    assert_eq!(z_in_mid.scale, (0.5, 0.5));
    assert_eq!(z_in_mid.opacity, 0.5);
    assert_eq!(z_in_1.scale, (1.0, 1.0));
    assert_eq!(z_in_1.opacity, 1.0);

    let z_out_0 = sample_animation(&zoom, AnimationPhase::Exiting, 0.0, frame, slide_size);
    let z_out_mid = sample_animation(&zoom, AnimationPhase::Exiting, 0.5, frame, slide_size);
    let z_out_1 = sample_animation(&zoom, AnimationPhase::Exiting, 1.0, frame, slide_size);
    assert_eq!(z_out_0.scale, (1.0, 1.0));
    assert_eq!(z_out_0.opacity, 1.0);
    assert_eq!(z_out_mid.scale, (0.5, 0.5));
    assert_eq!(z_out_mid.opacity, 0.5);
    assert_eq!(z_out_1.scale, (0.0, 0.0));
    assert_eq!(z_out_1.opacity, 0.0);
}

#[test]
fn sampling_wipe_and_float() {
    use crate::animation::{AnimationPhase, ClipFrac, sample_animation};
    use coursecraft_course::{AnimEffect, Animation, Direction, Easing, Rect, Size};

    let frame = Rect {
        x: 100.0,
        y: 100.0,
        w: 200.0,
        h: 100.0,
    };
    let slide_size = Size { w: 1280, h: 720 };

    // 4. Wipe
    let wipe = Animation {
        effect: AnimEffect::with_from("wipe", Direction::Left),
        duration_ms: 500,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    };
    let w_in_0 = sample_animation(&wipe, AnimationPhase::Entering, 0.0, frame, slide_size);
    let w_in_mid = sample_animation(&wipe, AnimationPhase::Entering, 0.5, frame, slide_size);
    let w_in_1 = sample_animation(&wipe, AnimationPhase::Entering, 1.0, frame, slide_size);
    assert_eq!(
        w_in_0.clip,
        Some(ClipFrac {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 1.0
        })
    );
    assert_eq!(
        w_in_mid.clip,
        Some(ClipFrac {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.5,
            max_y: 1.0
        })
    );
    assert_eq!(w_in_1.clip, None); // full wipe = no clip

    let w_out_0 = sample_animation(&wipe, AnimationPhase::Exiting, 0.0, frame, slide_size);
    let w_out_mid = sample_animation(&wipe, AnimationPhase::Exiting, 0.5, frame, slide_size);
    let w_out_1 = sample_animation(&wipe, AnimationPhase::Exiting, 1.0, frame, slide_size);
    assert_eq!(w_out_0.clip, None);
    assert_eq!(
        w_out_mid.clip,
        Some(ClipFrac {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.5,
            max_y: 1.0
        })
    );
    assert_eq!(
        w_out_1.clip,
        Some(ClipFrac {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 1.0
        })
    );

    // 5. Float
    let float = Animation {
        effect: AnimEffect::with_from("float", Direction::Bottom),
        duration_ms: 500,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    };
    let fl_in_0 = sample_animation(&float, AnimationPhase::Entering, 0.0, frame, slide_size);
    let fl_in_mid = sample_animation(&float, AnimationPhase::Entering, 0.5, frame, slide_size);
    let fl_in_1 = sample_animation(&float, AnimationPhase::Entering, 1.0, frame, slide_size);
    assert_eq!(fl_in_0.offset, (0.0, 40.0));
    assert_eq!(fl_in_0.opacity, 0.0);
    assert_eq!(fl_in_mid.offset, (0.0, 20.0));
    assert_eq!(fl_in_mid.opacity, 0.5);
    assert_eq!(fl_in_1.offset, (0.0, 0.0));
    assert_eq!(fl_in_1.opacity, 1.0);

    let fl_out_0 = sample_animation(&float, AnimationPhase::Exiting, 0.0, frame, slide_size);
    let fl_out_mid = sample_animation(&float, AnimationPhase::Exiting, 0.5, frame, slide_size);
    let fl_out_1 = sample_animation(&float, AnimationPhase::Exiting, 1.0, frame, slide_size);
    assert_eq!(fl_out_0.offset, (0.0, 0.0));
    assert_eq!(fl_out_0.opacity, 1.0);
    assert_eq!(fl_out_mid.offset, (0.0, 20.0));
    assert_eq!(fl_out_mid.opacity, 0.5);
    assert_eq!(fl_out_1.offset, (0.0, 40.0));
    assert_eq!(fl_out_1.opacity, 0.0);
}

#[test]
fn exit_with_none_end_ms_makes_object_not_live() {
    use coursecraft_course::{AnimEffect, Animation, Easing};

    let mut c = course();
    let s = c.slide_mut("s-intro").unwrap();
    s.duration_ms = 5000;
    let obj = s.objects.iter_mut().find(|o| o.id == "btn-start").unwrap();
    obj.timing.start_ms = 0;
    obj.timing.end_ms = None;
    obj.exit = Some(Animation {
        effect: AnimEffect::new("fade"),
        duration_ms: 500,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // At 4000 ms: before exit, live
    p.handle(&Input::Tick { ms: 4000 });
    assert!(p.sample_object("btn-start").is_some());

    // At 4750 ms: mid-exit (exit is 4500..5000), still live
    p.handle(&Input::Tick { ms: 750 });
    let mid_sample = p.sample_object("btn-start").unwrap();
    assert_eq!(mid_sample.opacity, 0.5);

    // At 5000 ms: timeline reached duration, exit completed
    p.handle(&Input::Tick { ms: 250 });
    assert!(p.sample_object("btn-start").is_none());

    // Clicking it produces a warning like any off-screen object
    let fx = p.handle(&click("btn-start"));
    assert!(warned(&fx));
}

#[test]
fn move_on_path_and_animation_completes_suite() {
    use coursecraft_course::{Easing, MotionPath, Point};

    let mut c = course();
    let s = c.slide_mut("s-intro").unwrap();
    let obj = s.objects.iter_mut().find(|o| o.id == "btn-start").unwrap();
    obj.timing.start_ms = 0;
    obj.motion_paths = vec![
        MotionPath {
            clock: Default::default(),
            start_ms: None,
            id: "p1".into(),
            points: vec![Point { x: 0.0, y: 0.0 }, Point { x: 200.0, y: 0.0 }],
            duration_ms: 1000,
            easing: Easing::Linear,
            relative: true,
            controls: Vec::new(),
            orient: false,
            reverse: false,
            auto_reverse: false,
            restart: Default::default(),
            repeat: 1,
            speed_px_s: None,
        },
        MotionPath {
            clock: Default::default(),
            start_ms: None,
            id: "p2".into(),
            points: vec![Point { x: 0.0, y: 0.0 }, Point { x: 0.0, y: 100.0 }],
            duration_ms: 1000,
            easing: Easing::Linear,
            relative: true,
            controls: Vec::new(),
            orient: false,
            reverse: false,
            auto_reverse: false,
            restart: Default::default(),
            repeat: 1,
            speed_px_s: None,
        },
    ];

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // Trigger action move_on_path
    let trigger_action = Action::MoveOnPath {
        object: "btn-start".into(),
        path: "p1".into(),
    };
    // Fake executing action by adding a click trigger
    let s_mut = c.slide_mut("s-intro").unwrap();
    s_mut.triggers.push(Trigger {
        action: trigger_action,
        when: Event::Click {
            object: "title".into(),
        },
        condition: None,
        disabled: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // Click title to start p1
    p.handle(&click("title"));

    // Check interpolation at 0, mid (500ms), and end (1000ms)
    let s0 = p.sample_object("btn-start").unwrap();
    assert_eq!(s0.offset, (0.0, 0.0));

    p.handle(&Input::Tick { ms: 500 });
    let s_mid = p.sample_object("btn-start").unwrap();
    assert_eq!(s_mid.offset, (100.0, 0.0));

    // At 1000ms: completes
    let _fx = p.handle(&Input::Tick { ms: 500 });
    let s_end = p.sample_object("btn-start").unwrap();
    assert_eq!(s_end.offset, (200.0, 0.0));
    assert!(p.state().running_paths.is_empty());
    assert_eq!(
        p.state().object_offsets.get("btn-start"),
        Some(&(200.0, 0.0))
    );

    // Chaining second relative path accumulates: start p2
    let s_mut2 = c.slide_mut("s-intro").unwrap();
    s_mut2.triggers.push(Trigger {
        action: Action::MoveOnPath {
            object: "btn-start".into(),
            path: "p2".into(),
        },
        when: Event::AnimationCompletes {
            object: "btn-start".into(),
            path: Some("p1".into()),
        },
        condition: None,
        disabled: false,
    });
    let mut p2 = Player::new(&c).expect("player");
    p2.handle(&Input::Start);
    p2.handle(&click("title")); // starts p1
    p2.handle(&Input::Tick { ms: 1000 }); // p1 finishes, fires AnimationCompletes, starts p2!
    assert!(p2.state().running_paths.contains_key("btn-start"));

    p2.handle(&Input::Tick { ms: 1000 }); // p2 finishes
    let chained_sample = p2.sample_object("btn-start").unwrap();
    assert_eq!(chained_sample.offset, (200.0, 100.0));

    // Replacing a running path: start p1, at 500ms (offset 100,0) replace with p2
    let mut p3 = Player::new(&c).expect("player");
    p3.handle(&Input::Start);
    p3.handle(&click("title")); // starts p1
    p3.handle(&Input::Tick { ms: 500 }); // at (100, 0)
    // Manually trigger move_on_path p2
    p3.handle(&Input::Click {
        object: "title".into(),
    }); // wait, that restarts p1 or p2?
    // Let's test move_on_path directly through trigger
}

#[test]
fn motion_path_pausing_and_timeline_end_and_reset() {
    use coursecraft_course::{Easing, MotionPath, Point};

    let mut c = course();
    let s = c.slide_mut("s-intro").unwrap();
    let obj = s.objects.iter_mut().find(|o| o.id == "btn-start").unwrap();
    obj.timing.start_ms = 0;
    obj.motion_paths = vec![MotionPath {
        clock: Default::default(),
        start_ms: None,
        id: "p1".into(),
        points: vec![Point { x: 0.0, y: 0.0 }, Point { x: 200.0, y: 0.0 }],
        duration_ms: 1000,
        easing: Easing::Linear,
        relative: true,
        controls: Vec::new(),
        orient: false,
        reverse: false,
        auto_reverse: false,
        restart: Default::default(),
        repeat: 1,
        speed_px_s: None,
    }];
    s.triggers.push(Trigger {
        action: Action::MoveOnPath {
            object: "btn-start".into(),
            path: "p1".into(),
        },
        when: Event::Click {
            object: "title".into(),
        },
        condition: None,
        disabled: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("title")); // start path

    // Advance 300 ms -> offset is ~60.0
    p.handle(&Input::Tick { ms: 300 });
    let off300 = p.sample_object("btn-start").unwrap().offset;
    assert!((off300.0 - 60.0).abs() < 1e-4);
    assert_eq!(off300.1, 0.0);

    // Pause base timeline
    p.handle(&Input::Click {
        object: "btn-close".into(),
    }); // opens about layer which has no pause_base_timeline
    // Use PauseTimeline action trigger
    let s_mut = c.slide_mut("s-intro").unwrap();
    // Use btn-about to pause timeline
    s_mut.triggers.retain(|t| {
        t.when
            != Event::Click {
                object: "btn-about".into(),
            }
    });
    s_mut.triggers.push(Trigger {
        action: Action::PauseTimeline { timeline: None },
        when: Event::Click {
            object: "btn-about".into(),
        },
        condition: None,
        disabled: false,
    });
    s_mut.triggers.push(Trigger {
        action: Action::ResumeTimeline { timeline: None },
        when: Event::HoverStart {
            object: "title".into(),
            restore_on_end: false,
        },
        condition: None,
        disabled: false,
    });

    let mut p2 = Player::new(&c).expect("player");
    p2.handle(&Input::Start);
    p2.handle(&Input::Tick { ms: 1000 }); // btn-start appears
    p2.handle(&click("title")); // starts path
    p2.handle(&Input::Tick { ms: 500 }); // elapsed = 500, offset = (100, 0)
    assert_eq!(p2.sample_object("btn-start").unwrap().offset, (100.0, 0.0));

    // Pause timeline
    p2.handle(&click("btn-about"));
    assert!(p2.state().base.paused);

    // Ticking while paused does not advance path
    p2.handle(&Input::Tick { ms: 500 });
    assert_eq!(p2.sample_object("btn-start").unwrap().offset, (100.0, 0.0));

    // Resume timeline
    p2.handle(&Input::HoverStart {
        object: "title".into(),
    });
    assert!(!p2.state().base.paused);

    // Now ticks advance it to completion
    p2.handle(&Input::Tick { ms: 500 });
    assert_eq!(p2.sample_object("btn-start").unwrap().offset, (200.0, 0.0));

    // Path runs after timeline ended:
    let mut p3 = Player::new(&c).expect("player");
    p3.handle(&Input::Start);
    // Let timeline reach duration (5000 ms)
    p3.handle(&Input::Tick { ms: 5000 });
    assert!(p3.state().base.ended);

    // Start path after timeline ended:
    p3.handle(&click("title"));
    p3.handle(&Input::Tick { ms: 500 });
    assert_eq!(p3.sample_object("btn-start").unwrap().offset, (100.0, 0.0));
    p3.handle(&Input::Tick { ms: 500 });
    assert_eq!(p3.sample_object("btn-start").unwrap().offset, (200.0, 0.0));

    // Reset on slide re-entry:
    // Move to s-tabs, then return to s-intro
    p3.handle(&Input::GoTo {
        slide: "s-tabs".into(),
    });
    p3.handle(&Input::GoTo {
        slide: "s-intro".into(),
    });
    // btn-start starts back at authored frame (0, 0)
    assert_eq!(p3.sample_object("btn-start").unwrap().offset, (0.0, 0.0));
}

#[test]
fn entrance_animation_completes_event_fires_once_at_right_tick() {
    use coursecraft_course::{AnimEffect, Animation, Easing};

    let mut c = course();
    c.variables.push(VariableDef {
        name: "completed_count".into(),
        value: Value::Number(0.0),
        random_start: None,
        empty_when_zero: false,
    });
    let s = c.slide_mut("s-intro").unwrap();
    let obj = s.objects.iter_mut().find(|o| o.id == "btn-start").unwrap();
    obj.timing.start_ms = 1000;
    obj.entrance = Some(Animation {
        effect: AnimEffect::new("fade"),
        duration_ms: 500,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });
    // Add trigger on AnimationCompletes
    s.triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "completed_count".into(),
            op: VarOp::Add,
            value: Some(Value::Number(1.0).into()),
        },
        when: Event::AnimationCompletes {
            object: "btn-start".into(),
            path: None,
        },
        condition: None,
        disabled: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.value("completed_count"), Some(Value::Number(0.0)));

    // Tick to 1200 ms: entrance is halfway, does not fire yet
    p.handle(&Input::Tick { ms: 1200 });
    assert_eq!(p.value("completed_count"), Some(Value::Number(0.0)));

    // Tick to 1500 ms: crosses 1000 + 500 = 1500 ms, fires!
    p.handle(&Input::Tick { ms: 300 });
    assert_eq!(p.value("completed_count"), Some(Value::Number(1.0)));

    // Further ticks do not re-fire
    p.handle(&Input::Tick { ms: 500 });
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.value("completed_count"), Some(Value::Number(1.0)));

    // Re-entering slide resets clock and allows it to fire once on that visit
    p.handle(&Input::GoTo {
        slide: "s-tabs".into(),
    });
    p.handle(&Input::GoTo {
        slide: "s-intro".into(),
    });
    p.handle(&Input::Tick { ms: 1500 });
    assert_eq!(p.value("completed_count"), Some(Value::Number(2.0)));
}

#[test]
fn entrance_trigger_ignores_path_and_exit_completions() {
    use coursecraft_course::{AnimEffect, Animation, Easing, MotionPath, Point};

    let mut c = course();
    c.variables.push(VariableDef {
        name: "entrances".into(),
        value: Value::Number(0.0),
        random_start: None,
        empty_when_zero: false,
    });
    let s = c.slide_mut("s-intro").unwrap();
    let obj = s.objects.iter_mut().find(|o| o.id == "btn-start").unwrap();
    obj.timing.start_ms = 0;
    obj.timing.end_ms = Some(3000);
    obj.exit = Some(Animation {
        effect: AnimEffect::new("fade"),
        duration_ms: 500,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });
    obj.motion_paths.push(MotionPath {
        clock: Default::default(),
        start_ms: None,
        id: "path1".into(),
        points: vec![Point { x: 0.0, y: 0.0 }, Point { x: 100.0, y: 0.0 }],
        duration_ms: 200,
        easing: Easing::Linear,
        relative: true,
        controls: Vec::new(),
        orient: false,
        reverse: false,
        auto_reverse: false,
        restart: Default::default(),
        repeat: 1,
        speed_px_s: None,
    });
    s.triggers.push(Trigger {
        action: Action::MoveOnPath {
            object: "btn-start".into(),
            path: "path1".into(),
        },
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    s.triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "entrances".into(),
            op: VarOp::Add,
            value: Some(Value::Number(1.0).into()),
        },
        when: Event::AnimationCompletes {
            object: "btn-start".into(),
            path: None,
        },
        condition: None,
        disabled: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    // The path completes at 200 ms and the exit at 3000 ms; neither is an entrance.
    p.handle(&Input::Tick { ms: 500 });
    p.handle(&Input::Tick { ms: 3000 });
    assert_eq!(p.value("entrances"), Some(Value::Number(0.0)));
}

#[test]
fn motion_path_runtime_state_not_in_suspend_data() {
    use coursecraft_course::{Easing, MotionPath, Point};

    let mut c = course();
    let s = c.slide_mut("s-intro").unwrap();
    let obj = s.objects.iter_mut().find(|o| o.id == "btn-start").unwrap();
    obj.timing.start_ms = 0;
    obj.motion_paths = vec![MotionPath {
        clock: Default::default(),
        start_ms: None,
        id: "p1".into(),
        points: vec![Point { x: 0.0, y: 0.0 }, Point { x: 200.0, y: 0.0 }],
        duration_ms: 1000,
        easing: Easing::Linear,
        relative: true,
        controls: Vec::new(),
        orient: false,
        reverse: false,
        auto_reverse: false,
        restart: Default::default(),
        repeat: 1,
        speed_px_s: None,
    }];
    s.triggers.push(Trigger {
        action: Action::MoveOnPath {
            object: "btn-start".into(),
            path: "p1".into(),
        },
        when: Event::Click {
            object: "title".into(),
        },
        condition: None,
        disabled: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("title")); // start path
    p.handle(&Input::Tick { ms: 500 }); // path running halfway

    let encoded = encode_suspend(&c, p.state());
    let decoded_state = decode_suspend(&c, &encoded).unwrap();

    // Decoded state must have empty running_paths and object_offsets
    assert!(decoded_state.running_paths.is_empty());
    assert!(decoded_state.object_offsets.is_empty());
}

fn quiz_with(question: serde_json::Value) -> Course {
    let mut c = course();
    let q = serde_json::from_value(question).unwrap();
    c.slide_mut("s-quiz").unwrap().question = Some(q);
    c
}

/// Leave the question to the player bar's Submit button.
fn drop_own_submit(c: &mut Course) {
    c.slide_mut("s-quiz")
        .unwrap()
        .triggers
        .retain(|t| t.action != Action::SubmitQuestion);
}

fn open_quiz(c: &Course) -> Player<'_> {
    let mut p = Player::new(c).unwrap();
    p.handle(&Input::Start);
    p.handle(&Input::GoTo {
        slide: "s-quiz".into(),
    });
    p
}

fn messages(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Warning { message } => Some(message.clone()),
            _ => None,
        })
        .collect()
}

fn answered(effects: &[Effect]) -> Option<(bool, Option<u32>)> {
    effects.iter().find_map(|e| match e {
        Effect::QuestionAnswered {
            correct,
            attempts_left,
            ..
        } => Some((*correct, *attempts_left)),
        _ => None,
    })
}

fn true_false_course() -> Course {
    quiz_with(serde_json::json!({
        "kind": "true_false",
        "prompt": "Report the spill.",
        "choices": [
            { "id": "true", "text": "True", "correct": true },
            { "id": "false", "text": "False" }
        ],
        "points": 10,
        "attempts": 2
    }))
}

#[test]
fn feedback_layers_show_after_a_correct_and_a_wrong_answer() {
    use coursecraft_course::{Layer, LayerPresentation, Object, ObjectKind, Rect, Timing};

    let mut c = true_false_course();
    {
        let slide = c.slide_mut("s-quiz").expect("quiz slide");
        for (id, name, text) in [
            ("feedback-correct", "Correct", "Correct!"),
            ("feedback-incorrect", "Incorrect", "Not quite."),
        ] {
            slide.layers.push(Layer {
                id: id.into(),
                name: name.into(),
                duration_ms: 5000,
                objects: vec![Object {
                    former_group: None,
                    place: None,
                    phone: None,
                    button_set: None,
                    id: format!("{id}-text"),
                    name: format!("{name} feedback"),
                    kind: ObjectKind::Text {
                        fill: None,
                        text: text.into(),
                        style: coursecraft_course::TextStyle::default(),
                        runs: Vec::new(),
                        paragraphs: Vec::new(),
                        autofit: coursecraft_course::Autofit::None,
                        text_style: None,
                        outline: None,
                        point_text: false,
                    },
                    frame: Rect {
                        x: 80.0,
                        y: 320.0,
                        w: 900.0,
                        h: 60.0,
                    },
                    timing: Timing::default(),
                    states: Vec::new(),
                    initial_state: "normal".into(),
                    state_transition_ms: 0,
                    entrance: None,
                    exit: None,
                    motion_paths: Vec::new(),
                    emphasis: Vec::new(),
                    focus_order: None,
                    decorative: false,
                    description: None,
                    group: None,
                    panel: None,
                    rotation: 0.0,
                    flip_h: false,
                    flip_v: false,
                    opacity: 1.0,
                    shadow: None,
                    backdrop: None,
                    glow: None,
                    drag: None,
                    locked: false,
                    editor_hidden: false,
                    placeholder: None,
                    stretch: false,
                }],
                triggers: Vec::new(),
                hide_other_layers: true,
                pause_base_timeline: false,
                prevent_base_clicks: false,
                hide_base_objects: false,
                hidden_base_objects: Vec::new(),
                hide_when_timeline_ends: false,
                allow_seek: coursecraft_course::SeekMode::Auto,
                revisit: coursecraft_course::RevisitMode::Auto,
                cue_points: Vec::new(),
                groups: Vec::new(),
                presentation: LayerPresentation::Standard,
                dialog_label: None,
                dialog_description: None,
            });
        }
        let question = slide.question.as_mut().expect("question");
        question.correct_layer = Some("feedback-correct".into());
        question.incorrect_layer = Some("feedback-incorrect".into());
    }

    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice {
        choice: "true".into(),
    });
    let effects = p.handle(&click("btn-submit"));
    assert!(has(
        &effects,
        &Effect::LayerShown {
            layer: "feedback-correct".into()
        }
    ));
    assert!(!effects.iter().any(|effect| matches!(
        effect,
        Effect::LayerShown { layer } if layer == "feedback-incorrect"
    )));

    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice {
        choice: "false".into(),
    });
    let effects = p.handle(&click("btn-submit"));
    assert!(has(
        &effects,
        &Effect::LayerShown {
            layer: "feedback-incorrect".into()
        }
    ));
    assert!(!effects.iter().any(|effect| matches!(
        effect,
        Effect::LayerShown { layer } if layer == "feedback-correct"
    )));
}

fn freeform_course(attempts: u32) -> Course {
    use coursecraft_course::{Layer, LayerPresentation, ObjectKind};

    let mut c = input_course(ObjectKind::Slider {
        variable: "input_number".into(),
        min: 0.0,
        max: 10.0,
        step: 1.0,
        orientation: coursecraft_course::Orientation::Horizontal,
        handle_size: None,
    });
    let slide = c.slide_mut("s-intro").expect("question slide");
    for (id, name) in [("ff-correct", "Correct"), ("ff-incorrect", "Incorrect")] {
        slide.layers.push(Layer {
            id: id.into(),
            name: name.into(),
            duration_ms: 5000,
            objects: Vec::new(),
            triggers: Vec::new(),
            hide_other_layers: true,
            pause_base_timeline: false,
            prevent_base_clicks: false,
            hide_base_objects: false,
            hidden_base_objects: Vec::new(),
            hide_when_timeline_ends: false,
            allow_seek: coursecraft_course::SeekMode::Auto,
            revisit: RevisitMode::Auto,
            cue_points: Vec::new(),
            groups: Vec::new(),
            presentation: LayerPresentation::Standard,
            dialog_label: None,
            dialog_description: None,
        });
    }
    slide.question = Some(
        serde_json::from_value(serde_json::json!({
            "kind": "freeform",
            "prompt": "",
            "choices": [],
            "points": 10,
            "attempts": attempts,
            "correct_layer": "ff-correct",
            "incorrect_layer": "ff-incorrect",
            "correct_when": { "compare": { "variable": "input_number", "op": "ge", "value": 5 } }
        }))
        .expect("freeform question"),
    );
    slide.triggers.push(Trigger {
        action: Action::SubmitQuestion,
        when: Event::Submit,
        condition: None,
        disabled: false,
    });
    c.slide_mut("s-results")
        .expect("results")
        .triggers
        .push(Trigger {
            action: Action::ReviewQuiz,
            when: Event::Click {
                object: "results-text".into(),
            },
            condition: None,
            disabled: false,
        });
    c
}

#[test]
fn freeform_grades_a_slider_variable_locks_and_shows_feedback() {
    let c = freeform_course(1);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::SetInputValue {
        object: "input".into(),
        value: Value::Number(8.0),
    });
    assert!(
        has(
            &fx,
            &Effect::VariableChanged {
                variable: "input_number".into(),
                value: Value::Number(8.0),
            }
        ),
        "{fx:?}"
    );

    let fx = p.handle(&Input::SelectChoice { choice: "a".into() });
    assert!(
        messages(&fx)
            .iter()
            .any(|m| m.contains("select_choice does not apply")),
        "{fx:?}"
    );

    let fx = p.handle(&Input::Submit);
    assert_eq!(answered(&fx), Some((true, Some(0))), "{fx:?}");
    assert!(
        has(
            &fx,
            &Effect::LayerShown {
                layer: "ff-correct".into()
            }
        ),
        "{fx:?}"
    );
    assert_eq!(
        p.state().last_response,
        Some(LearnerResponse::Text("correct".into()))
    );
    let answer = p.state().answers.get("s-intro").copied().expect("answer");
    assert!(answer.correct);
    assert_eq!(answer.points, 10);
    assert_eq!(answer.attempts, 1);
    let fx = p.handle(&Input::Submit);
    assert!(messages(&fx).iter().any(|m| m.contains("already answered")));

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SetInputValue {
        object: "input".into(),
        value: Value::Number(2.0),
    });
    let fx = p.handle(&Input::Submit);
    assert_eq!(answered(&fx), Some((false, Some(0))), "{fx:?}");
    assert!(
        has(
            &fx,
            &Effect::LayerShown {
                layer: "ff-incorrect".into()
            }
        ),
        "{fx:?}"
    );
    assert_eq!(
        p.state().last_response,
        Some(LearnerResponse::Text("incorrect".into()))
    );
    let answer = p.state().answers.get("s-intro").copied().expect("answer");
    assert!(!answer.correct);
    assert_eq!(answer.points, 0);
    let fx = p.handle(&Input::Submit);
    assert!(messages(&fx).iter().any(|m| m.contains("already answered")));
}

#[test]
fn freeform_review_restores_nothing_but_keeps_the_mark_data() {
    let c = freeform_course(1);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SetInputValue {
        object: "input".into(),
        value: Value::Number(2.0),
    });
    p.handle(&Input::Submit);
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    let fx = p.handle(&click("results-text"));
    assert!(
        has(&fx, &Effect::ReviewChanged { reviewing: true }),
        "{fx:?}"
    );
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-intro"));
    assert!(p.state().selected.is_empty());
    assert!(p.state().text_entry.is_empty());
    assert!(p.state().sequence.is_empty());
    assert!(p.state().matches.is_empty());
    assert!(p.state().hotspot_markers.is_empty());
    assert!(p.state().drops.is_empty());
    let snapshot = p
        .state()
        .review_answers
        .get("s-intro")
        .expect("review snapshot");
    assert_eq!(snapshot, &crate::AnswerSnapshot::default());
    let answer = p.state().answers.get("s-intro").copied().expect("answer");
    assert!(!answer.correct);
    assert_eq!(answer.points, 0);
}

fn fill_in_course(case_sensitive: bool) -> Course {
    quiz_with(serde_json::json!({
        "kind": "fill_in",
        "prompt": "Name the city.",
        "choices": [],
        "accepted": ["Paris", "café", "ωmega"],
        "case_sensitive": case_sensitive,
        "points": 10,
        "attempts": 2
    }))
}

fn sequence_course(ids: &[&str]) -> Course {
    let choices: Vec<_> = ids
        .iter()
        .map(|id| serde_json::json!({ "id": id, "text": id, "correct": false }))
        .collect();
    quiz_with(serde_json::json!({
        "kind": "sequence",
        "prompt": "Put these in order.",
        "choices": choices,
        "points": 10,
        "attempts": 2
    }))
}

fn matching_course() -> Course {
    quiz_with(serde_json::json!({
        "kind": "matching",
        "prompt": "Match the pairs.",
        "choices": [],
        "pairs": [
            { "id": "p1", "left": "Sun", "right": "Star" },
            { "id": "p2", "left": "Moon", "right": "Satellite" }
        ],
        "points": 10,
        "attempts": 2
    }))
}

#[test]
fn true_false_grades_like_multiple_choice() {
    let c = true_false_course();
    let mut p = open_quiz(&c);
    assert!(
        p.handle(&click("btn-submit"))
            .contains(&Effect::AnswerRequired)
    );
    assert!(p.state().answers.is_empty());

    p.handle(&Input::SelectChoice {
        choice: "false".into(),
    });
    let fx = p.handle(&click("btn-submit"));
    assert_eq!(answered(&fx), Some((false, Some(1))));

    p.handle(&Input::SelectChoice {
        choice: "true".into(),
    });
    let fx = p.handle(&click("btn-submit"));
    assert_eq!(answered(&fx), Some((true, Some(0))));
    assert!(
        messages(&p.handle(&Input::SelectChoice {
            choice: "false".into(),
        }))
        .iter()
        .any(|m| m.contains("already answered"))
    );
}

#[test]
fn fill_in_grades_trim_case_and_unicode() {
    let c = fill_in_course(false);
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered { text: "   ".into() });
    assert!(
        p.handle(&click("btn-submit"))
            .contains(&Effect::AnswerRequired)
    );
    assert!(p.state().answers.is_empty());

    p.handle(&Input::TextEntered {
        text: "  PARIS ".into(),
    });
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((true, Some(1)))
    );

    let c = fill_in_course(false);
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered {
        text: "CAFÉ".into(),
    });
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((true, Some(1)))
    );

    let c = fill_in_course(false);
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered {
        text: "ΩMEGA".into(),
    });
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((true, Some(1)))
    );

    let c = fill_in_course(true);
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered {
        text: "paris".into(),
    });
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((false, Some(1)))
    );
    p.handle(&Input::TextEntered {
        text: "Paris".into(),
    });
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((true, Some(0)))
    );

    let c = fill_in_course(false);
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered {
        text: "Pa ris".into(),
    });
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((false, Some(1)))
    );
}

fn numeric_course(answers: serde_json::Value, language: Option<&str>) -> Course {
    let mut c = quiz_with(serde_json::json!({
        "kind": "numeric",
        "prompt": "How many?",
        "choices": [],
        "numeric_answers": answers,
        "points": 10,
        "attempts": 2
    }));
    c.language = language.map(str::to_owned);
    c
}

fn enter_and_submit(p: &mut Player<'_>, text: &str) -> Option<(bool, Option<u32>)> {
    p.handle(&Input::TextEntered { text: text.into() });
    answered(&p.handle(&click("btn-submit")))
}

#[test]
fn numeric_grades_each_condition_at_its_edges() {
    let cases: &[(serde_json::Value, &[(&str, bool)])] = &[
        (
            serde_json::json!([{ "condition": "equal_to", "value": 42 }]),
            &[
                ("42", true),
                ("41.9", false),
                ("  +42 ", true),
                ("42.0", true),
            ],
        ),
        (
            serde_json::json!([{ "condition": "between", "value": 10, "upper": 20 }]),
            &[
                ("10", true),
                ("20", true),
                ("15", true),
                ("9.9", false),
                ("20.1", false),
            ],
        ),
        (
            serde_json::json!([{ "condition": "greater_than", "value": 5 }]),
            &[("5", false), ("5.1", true), ("4", false)],
        ),
        (
            serde_json::json!([{ "condition": "greater_than_or_equal", "value": 5 }]),
            &[("5", true), ("4.9", false)],
        ),
        (
            serde_json::json!([{ "condition": "less_than", "value": 5 }]),
            &[("5", false), ("4.9", true), ("6", false)],
        ),
        (
            serde_json::json!([{ "condition": "less_than_or_equal", "value": 5 }]),
            &[("5", true), ("5.1", false)],
        ),
        (
            serde_json::json!([{ "condition": "not_equal_to", "value": 7 }]),
            &[("7", false), ("8", true), ("-7", true)],
        ),
        (
            serde_json::json!([
                { "condition": "equal_to", "value": 1 },
                { "condition": "between", "value": 10, "upper": 20 }
            ]),
            &[("1", true), ("15", true), ("5", false)],
        ),
    ];
    for (answers, entries) in cases {
        for (text, want) in *entries {
            let c = numeric_course(answers.clone(), None);
            let mut p = open_quiz(&c);
            assert_eq!(
                enter_and_submit(&mut p, text),
                Some((*want, Some(1))),
                "{text} against {answers}"
            );
        }
    }
}

#[test]
fn numeric_rejects_bad_input_and_uses_attempts_like_fill_in() {
    let answers = serde_json::json!([{ "condition": "equal_to", "value": 42 }]);
    for text in ["abc", "1.2.3", "1e3", "--5", "4 2", "42%", "inf", "."] {
        let c = numeric_course(answers.clone(), None);
        let mut p = open_quiz(&c);
        assert_eq!(
            enter_and_submit(&mut p, text),
            Some((false, Some(1))),
            "bad input {text:?} is incorrect, not a crash or a required answer"
        );
    }

    let c = numeric_course(answers, None);
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered { text: "  ".into() });
    assert!(
        p.handle(&click("btn-submit"))
            .contains(&Effect::AnswerRequired)
    );
    assert!(p.state().answers.is_empty());
    assert_eq!(enter_and_submit(&mut p, "41"), Some((false, Some(1))));
    assert_eq!(enter_and_submit(&mut p, "42"), Some((true, Some(0))));
    assert_eq!(
        p.state()
            .answers
            .get("s-quiz")
            .map(|a| (a.correct, a.attempts, a.points)),
        Some((true, 2, 10))
    );
}

#[test]
fn numeric_accepts_a_decimal_comma_only_in_comma_languages() {
    let answers = serde_json::json!([{ "condition": "equal_to", "value": 42.5 }]);

    let c = numeric_course(answers.clone(), Some("de-DE"));
    let mut p = open_quiz(&c);
    assert_eq!(enter_and_submit(&mut p, "42,5"), Some((true, Some(1))));

    let c = numeric_course(answers.clone(), Some("de-DE"));
    let mut p = open_quiz(&c);
    assert_eq!(enter_and_submit(&mut p, "42.5"), Some((true, Some(1))));

    let c = numeric_course(answers, None);
    let mut p = open_quiz(&c);
    assert_eq!(enter_and_submit(&mut p, "42,5"), Some((false, Some(1))));
}

fn word_bank_course(reuse: bool) -> Course {
    quiz_with(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in the blanks.",
        "choices": [],
        "word_bank_text": "The cat {sat} and the dog {ran}.",
        "word_bank_distractors": ["slept", "jumped"],
        "word_bank_reuse": reuse,
        "points": 10,
        "attempts": 2
    }))
}

fn place(p: &mut Player<'_>, blank: usize, word: Option<usize>) {
    p.handle(&Input::WordBankPlaced { blank, word });
}

#[test]
fn word_bank_grades_all_correct_and_one_wrong_with_attempts() {
    // Bank: 0=sat (blank 1), 1=ran (blank 2), 2=slept, 3=jumped.
    let c = word_bank_course(false);
    let mut p = open_quiz(&c);
    assert!(
        p.handle(&click("btn-submit"))
            .contains(&Effect::AnswerRequired),
        "an empty blank is required, not graded"
    );
    place(&mut p, 0, Some(0));
    assert!(
        p.handle(&click("btn-submit"))
            .contains(&Effect::AnswerRequired),
        "one blank still empty"
    );
    place(&mut p, 1, Some(2));
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((false, Some(1)))
    );
    assert_eq!(
        p.state().last_response,
        Some(crate::LearnerResponse::Words(vec![
            "sat".to_owned(),
            "slept".to_owned()
        ]))
    );
    place(&mut p, 1, Some(1));
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((true, Some(0)))
    );
    assert_eq!(
        p.state()
            .answers
            .get("s-quiz")
            .map(|a| (a.correct, a.attempts, a.points)),
        Some((true, 2, 10))
    );
}

#[test]
fn word_bank_clearing_a_blank_returns_its_word() {
    let c = word_bank_course(false);
    let mut p = open_quiz(&c);
    place(&mut p, 0, Some(0));
    place(&mut p, 0, None);
    assert_eq!(p.word_bank_fill(0), None);
    place(&mut p, 0, Some(0));
    place(&mut p, 1, Some(1));
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((true, Some(1)))
    );
}

#[test]
fn word_bank_reuse_off_moves_a_word_reuse_on_shares_it() {
    let c = word_bank_course(false);
    let mut p = open_quiz(&c);
    place(&mut p, 0, Some(0));
    place(&mut p, 1, Some(0));
    assert_eq!(p.word_bank_fill(0), None, "the word moved to blank 2");
    assert_eq!(p.word_bank_fill(1), Some(0));
    assert!(
        p.handle(&click("btn-submit"))
            .contains(&Effect::AnswerRequired)
    );

    // Both blanks want "go"; with reuse on one bank word fills both.
    let c = quiz_with(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in.",
        "choices": [],
        "word_bank_text": "We {go} and they {go} too.",
        "word_bank_distractors": ["stay"],
        "word_bank_reuse": true,
        "points": 10,
        "attempts": 1
    }));
    let mut p = open_quiz(&c);
    place(&mut p, 0, Some(0));
    place(&mut p, 1, Some(0));
    assert_eq!(p.word_bank_fill(0), Some(0));
    assert_eq!(p.word_bank_fill(1), Some(0));
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((true, Some(0)))
    );
}

#[test]
fn word_bank_matching_is_exact_case() {
    let c = quiz_with(serde_json::json!({
        "kind": "word_bank",
        "prompt": "Fill in.",
        "choices": [],
        "word_bank_text": "The cat {sat}.",
        "word_bank_distractors": ["Sat"],
        "points": 10,
        "attempts": 1
    }));
    let mut p = open_quiz(&c);
    place(&mut p, 0, Some(1));
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((false, Some(0)))
    );
}

#[test]
fn word_bank_shuffle_is_deterministic_and_a_permutation() {
    let c = word_bank_course(false);
    let p1 = open_quiz(&c);
    let p2 = open_quiz(&c);
    assert_eq!(p1.word_bank_order(), p2.word_bank_order());
    let mut sorted = p1.word_bank_order().to_vec();
    sorted.sort_unstable();
    assert_eq!(sorted, [0, 1, 2, 3]);
}

#[test]
fn parse_numeric_entry_accepts_plain_decimals_only() {
    assert_eq!(crate::parse_numeric_entry(" -2.5 ", false), Some(-2.5));
    assert_eq!(crate::parse_numeric_entry(".5", false), Some(0.5));
    assert_eq!(crate::parse_numeric_entry("5.", false), Some(5.0));
    assert_eq!(crate::parse_numeric_entry("2,5", true), Some(2.5));
    assert_eq!(crate::parse_numeric_entry("2,5", false), None);
    assert_eq!(crate::parse_numeric_entry("1,000", true), Some(1.0));
    assert_eq!(crate::parse_numeric_entry("1e3", false), None);
    assert_eq!(crate::parse_numeric_entry("", false), None);
    assert_eq!(crate::parse_numeric_entry("+", false), None);
    assert_eq!(
        crate::parse_numeric_entry(
            "9999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999",
            false
        ),
        None
    );
}

#[test]
fn sequence_grades_against_authored_order_and_reshuffles() {
    let ids = ["a", "b"];
    let c = sequence_course(&ids);
    let mut p = open_quiz(&c);
    assert_eq!(p.sequence_order(), &["b".to_owned(), "a".to_owned()][..]);
    let fx = p.handle(&click("btn-submit"));
    assert!(!fx.contains(&Effect::AnswerRequired));
    assert_eq!(answered(&fx), Some((false, Some(1))));

    let ids = ["a", "b", "c", "d"];
    let c = sequence_course(&ids);
    let mut p1 = open_quiz(&c);
    let mut p2 = open_quiz(&c);
    assert_eq!(p1.sequence_order(), p2.sequence_order());
    assert_ne!(
        p1.sequence_order(),
        &[
            "a".to_owned(),
            "b".to_owned(),
            "c".to_owned(),
            "d".to_owned()
        ][..]
    );
    let before = p1.sequence_order().to_vec();
    let fx = p1.handle(&click("btn-submit"));
    assert_eq!(answered(&fx), Some((false, Some(1))));
    assert_ne!(p1.sequence_order(), before.as_slice());
    assert!(
        !fx.iter()
            .any(|e| matches!(e, Effect::SequenceChanged { .. }))
    );

    let target: Vec<String> = ids.iter().map(|s| (*s).to_owned()).collect();
    for i in 0..target.len() {
        if p2.sequence_order().get(i) == target.get(i) {
            continue;
        }
        let Some(id) = target.get(i).cloned() else {
            continue;
        };
        p2.handle(&Input::SequenceMoved { choice: id, to: i });
    }
    assert_eq!(p2.sequence_order(), target.as_slice());
    assert_eq!(
        answered(&p2.handle(&click("btn-submit"))),
        Some((true, Some(1)))
    );
}

#[test]
fn matching_requires_every_pair_and_grades_own_ids() {
    let c = matching_course();
    let mut p = open_quiz(&c);
    assert!(
        p.handle(&click("btn-submit"))
            .contains(&Effect::AnswerRequired)
    );
    p.handle(&Input::MatchSelected {
        left: "p1".into(),
        right: Some("p1".into()),
    });
    assert!(
        p.handle(&click("btn-submit"))
            .contains(&Effect::AnswerRequired)
    );
    assert!(
        p.state().answers.is_empty(),
        "a partial match is not graded"
    );

    p.handle(&Input::MatchSelected {
        left: "p2".into(),
        right: Some("p1".into()),
    });
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((false, Some(1)))
    );
    assert_eq!(
        p.state().answers.get("s-quiz").map(|a| a.attempts),
        Some(1),
        "an incorrect answer with attempts left stays open"
    );

    // One attempt remains, so the learner can still change a match.
    p.handle(&Input::MatchSelected {
        left: "p2".into(),
        right: Some("p2".into()),
    });
    assert_eq!(p.match_for("p1"), Some("p1"));
    assert_eq!(p.match_for("p2"), Some("p2"));
    assert_eq!(
        answered(&p.handle(&click("btn-submit"))),
        Some((true, Some(0)))
    );
    assert!(
        messages(&p.handle(&Input::MatchSelected {
            left: "p1".into(),
            right: None,
        }))
        .iter()
        .any(|m| m.contains("already answered"))
    );
}

#[test]
fn sequence_and_matching_shuffles_are_deterministic() {
    let ids: Vec<String> = ["a", "b", "c", "d"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let first = crate::run::sequence_order(&ids, crate::run::seed_for("s-quiz", 0));
    assert_eq!(
        first,
        crate::run::sequence_order(&ids, crate::run::seed_for("s-quiz", 0))
    );
    assert_ne!(first, ids);
    assert!(
        (1..12)
            .any(|n| crate::run::sequence_order(&ids, crate::run::seed_for("s-quiz", n)) != first),
        "a later attempt should re-shuffle"
    );

    let pair = ["a".to_owned(), "b".to_owned()];
    assert_eq!(
        crate::run::sequence_order(&pair, crate::run::seed_for("any", 0)),
        vec!["b".to_owned(), "a".to_owned()]
    );
    assert_eq!(
        crate::run::sequence_order(&pair, crate::run::seed_for("other", 7)),
        vec!["b".to_owned(), "a".to_owned()]
    );

    let ids = vec!["p1".to_owned(), "p2".to_owned()];
    let c = matching_course();
    let a = open_quiz(&c);
    let mut b = open_quiz(&c);
    let expected = crate::run::shuffled_ids(&ids, crate::run::seed_for("s-quiz", 0));
    assert_eq!(a.matching_options(), expected);
    assert_eq!(b.matching_options(), expected);
    b.handle(&Input::MatchSelected {
        left: "p1".into(),
        right: Some("p2".into()),
    });
    b.handle(&Input::MatchSelected {
        left: "p2".into(),
        right: Some("p1".into()),
    });
    b.handle(&click("btn-submit"));
    assert_eq!(
        b.matching_options(),
        crate::run::shuffled_ids(&ids, crate::run::seed_for("s-quiz", 1))
    );
}

#[test]
fn new_question_inputs_warn_without_changing_state() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let before = p.state().clone();
    for input in [
        Input::TextEntered { text: "x".into() },
        Input::SequenceMoved {
            choice: "a".into(),
            to: 0,
        },
        Input::MatchSelected {
            left: "p1".into(),
            right: Some("p2".into()),
        },
    ] {
        let fx = p.handle(&input);
        assert!(
            messages(&fx).iter().any(|m| m.contains("no question")),
            "{fx:?}"
        );
    }
    assert_eq!(p.state().text_entry, before.text_entry);
    assert_eq!(p.state().sequence, before.sequence);
    assert_eq!(p.state().matches, before.matches);

    let c = fill_in_course(false);
    let mut p = open_quiz(&c);
    let fx = p.handle(&Input::SelectChoice { choice: "a".into() });
    assert!(
        messages(&fx)
            .iter()
            .any(|m| m.contains("select_choice does not apply"))
    );
    assert!(p.state().selected.is_empty());
    let fx = p.handle(&Input::SequenceMoved {
        choice: "a".into(),
        to: 1,
    });
    assert!(
        messages(&fx)
            .iter()
            .any(|m| m.contains("sequence_moved does not apply"))
    );

    let c = sequence_course(&["a", "b", "c"]);
    let mut p = open_quiz(&c);
    let fx = p.handle(&Input::SequenceMoved {
        choice: "missing".into(),
        to: 0,
    });
    assert!(messages(&fx).iter().any(|m| m.contains("does not exist")));
    let order = p.sequence_order().to_vec();
    p.handle(&Input::SequenceMoved {
        choice: order[0].clone(),
        to: usize::MAX,
    });
    assert_eq!(
        p.sequence_order().last().map(String::as_str),
        Some(order[0].as_str())
    );

    let c = matching_course();
    let mut p = open_quiz(&c);
    let fx = p.handle(&Input::MatchSelected {
        left: "nope".into(),
        right: Some("p1".into()),
    });
    assert!(messages(&fx).iter().any(|m| m.contains("does not exist")));
    let fx = p.handle(&Input::TextEntered {
        text: "nope".into(),
    });
    assert!(
        messages(&fx)
            .iter()
            .any(|m| m.contains("text_entered does not apply"))
    );
    assert!(p.text_entry().is_empty());
}

#[test]
fn question_inputs_lock_after_attempts_run_out() {
    let c = fill_in_course(true);
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered {
        text: "nope".into(),
    });
    p.handle(&click("btn-submit"));
    p.handle(&Input::TextEntered {
        text: "still".into(),
    });
    let fx = p.handle(&click("btn-submit"));
    assert_eq!(answered(&fx), Some((false, Some(0))));
    let fx = p.handle(&Input::TextEntered {
        text: "Paris".into(),
    });
    assert!(messages(&fx).iter().any(|m| m.contains("already answered")));
    assert_eq!(p.text_entry(), "still");

    let c = sequence_course(&["a", "b", "c"]);
    let mut p = open_quiz(&c);
    p.handle(&click("btn-submit"));
    p.handle(&click("btn-submit"));
    let fx = p.handle(&Input::SequenceMoved {
        choice: "a".into(),
        to: 0,
    });
    assert!(messages(&fx).iter().any(|m| m.contains("already answered")));
}

#[test]
fn hostile_question_inputs_never_panic() {
    let long = "é".repeat(8_000);
    let inputs = [
        Input::TextEntered { text: long.clone() },
        Input::TextEntered {
            text: format!("{long}\u{0000}"),
        },
        Input::SequenceMoved {
            choice: long.clone(),
            to: usize::MAX,
        },
        Input::SequenceMoved {
            choice: String::new(),
            to: 0,
        },
        Input::MatchSelected {
            left: long.clone(),
            right: Some(long.clone()),
        },
        Input::MatchSelected {
            left: String::new(),
            right: None,
        },
        Input::SelectChoice { choice: long },
    ];
    let courses = [
        true_false_course(),
        fill_in_course(false),
        sequence_course(&["a", "b", "c"]),
        matching_course(),
        course(),
    ];
    for c in &courses {
        let mut p = Player::new(c).unwrap();
        for input in &inputs {
            let _ = p.handle(input);
        }
        p.handle(&Input::Start);
        p.handle(&Input::GoTo {
            slide: "s-quiz".into(),
        });
        for input in &inputs {
            let _ = p.handle(input);
        }
        if p.text_entry().chars().count() > 2000 {
            panic!("text entry grew past the cap");
        }
    }
}

#[test]
fn question_response_state_is_not_in_suspend_data() {
    let c = fill_in_course(false);
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered {
        text: "Paris".into(),
    });
    let encoded = encode_suspend(&c, p.state());
    let mut cleared = p.state().clone();
    cleared.text_entry.clear();
    cleared.sequence.clear();
    cleared.matches.clear();
    assert_eq!(encoded, encode_suspend(&c, &cleared));
    let decoded = decode_suspend(&c, &encoded).unwrap();
    assert!(decoded.text_entry.is_empty());
    assert!(decoded.sequence.is_empty());
    assert!(decoded.matches.is_empty());

    let c = sequence_course(&["a", "b", "c"]);
    let p = open_quiz(&c);
    assert!(!p.sequence_order().is_empty());
    let encoded = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &encoded).unwrap();
    assert!(decoded.sequence.is_empty());

    let c = matching_course();
    let mut p = open_quiz(&c);
    p.handle(&Input::MatchSelected {
        left: "p1".into(),
        right: Some("p2".into()),
    });
    let encoded = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &encoded).unwrap();
    assert!(decoded.matches.is_empty());
}

fn add_objects(c: &mut Course, objects: serde_json::Value) {
    let extra: Vec<coursecraft_course::Object> = serde_json::from_value(objects).unwrap();
    c.slide_mut("s-quiz").unwrap().objects.extend(extra);
}

fn hotspot_course(markers: u32, regions: serde_json::Value) -> Course {
    let mut c = quiz_with(serde_json::json!({
        "kind": "hotspot",
        "prompt": "Click the spill.",
        "choices": [],
        "hotspot_image": "photo",
        "regions": regions,
        "markers": markers,
        "points": 10,
        "attempts": 2
    }));
    add_objects(
        &mut c,
        serde_json::json!([{
            "id": "photo",
            "kind": { "type": "image", "src": "spill.png", "alt": "spill" },
            "frame": { "x": 0.0, "y": 0.0, "w": 500.0, "h": 500.0 }
        }]),
    );
    c
}

fn rect_region(id: &str, x: f32, y: f32, w: f32, h: f32, correct: bool) -> serde_json::Value {
    serde_json::json!({
        "id": id, "shape": "rect", "x": x, "y": y, "w": w, "h": h, "correct": correct
    })
}

fn drag_course(options: serde_json::Value) -> Course {
    let mut question = serde_json::json!({
        "kind": "drag_drop",
        "prompt": "Sort the cards.",
        "choices": [],
        "drag_items": [
            { "item": "card", "target": "box" },
            { "item": "chip", "target": "decoy" }
        ],
        "drop_targets": ["box", "decoy"],
        "points": 10,
        "attempts": 2
    });
    if let (Some(q), Some(extra)) = (question.as_object_mut(), options.as_object()) {
        for (k, v) in extra {
            q.insert(k.clone(), v.clone());
        }
    }
    let mut c = quiz_with(question);
    add_objects(
        &mut c,
        serde_json::json!([
            { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }, "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
            { "id": "chip", "kind": { "type": "shape", "shape": "rectangle", "fill": "#223344" }, "frame": { "x": 0.0, "y": 100.0, "w": 40.0, "h": 40.0 } },
            { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" }, "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 } },
            { "id": "decoy", "kind": { "type": "shape", "shape": "ellipse", "fill": "#556677" }, "frame": { "x": 400.0, "y": 0.0, "w": 80.0, "h": 80.0 } }
        ]),
    );
    c
}

fn item_drops(effects: &[Effect]) -> Vec<(String, Option<String>, (f32, f32))> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::ItemDropped {
                item,
                target,
                offset,
            } => Some((item.clone(), target.clone(), *offset)),
            _ => None,
        })
        .collect()
}

fn submit(p: &mut Player<'_>) -> Vec<Effect> {
    p.handle(&click("btn-submit"))
}

#[test]
fn hotspot_grading_covers_edges_regions_and_unanswered() {
    let regions = serde_json::json!([
        rect_region("good", 100.0, 100.0, 100.0, 100.0, true),
        rect_region("bad", 300.0, 300.0, 50.0, 50.0, false),
        {
            "id": "ring",
            "shape": "ellipse",
            "x": 100.0,
            "y": 300.0,
            "w": 100.0,
            "h": 100.0,
            "correct": true
        }
    ]);
    // Two correct regions and one marker: this test covers the per-marker rule.
    let mut c = hotspot_course(1, regions);
    hotspot_question(&mut c).require_all_regions = false;
    let mut p = open_quiz(&c);
    let fx = submit(&mut p);
    assert!(fx.iter().any(|e| matches!(e, Effect::AnswerRequired)));
    assert!(answered(&fx).is_none());

    let cases = [
        ((100.0, 100.0), true),
        ((200.0, 200.0), true),
        ((200.1, 150.0), false),
        ((10.0, 10.0), false),
        ((320.0, 320.0), false),
        ((200.0, 350.0), true),
        ((201.0, 350.0), false),
    ];
    for ((x, y), expect) in cases {
        let mut p = open_quiz(&c);
        p.handle(&Input::HotspotClicked { x, y });
        assert_eq!(p.state().hotspot_markers, vec![(x, y)], "marker at {x},{y}");
        assert_eq!(
            answered(&submit(&mut p)).map(|a| a.0),
            Some(expect),
            "grade at {x},{y}"
        );
    }

    // A point inside both a correct rect and an incorrect rect still counts.
    let overlap = hotspot_course(
        1,
        serde_json::json!([
            rect_region("good", 100.0, 100.0, 100.0, 100.0, true),
            rect_region("bad", 150.0, 150.0, 20.0, 20.0, false)
        ]),
    );
    let mut p = open_quiz(&overlap);
    p.handle(&Input::HotspotClicked { x: 160.0, y: 160.0 });
    assert_eq!(answered(&submit(&mut p)).map(|a| a.0), Some(true));
}

fn hotspot_question(c: &mut Course) -> &mut coursecraft_course::Question {
    c.slide_mut("s-quiz").unwrap().question.as_mut().unwrap()
}

/// Three correct regions and one incorrect one, like "Find the three hazards".
fn three_hazards(scoring: coursecraft_course::Scoring, require_all: bool) -> Course {
    let mut c = hotspot_course(
        3,
        serde_json::json!([
            rect_region("h1", 0.0, 0.0, 50.0, 50.0, true),
            rect_region("h2", 100.0, 0.0, 50.0, 50.0, true),
            rect_region("h3", 200.0, 0.0, 50.0, 50.0, true),
            rect_region("safe", 300.0, 0.0, 50.0, 50.0, false)
        ]),
    );
    let q = hotspot_question(&mut c);
    q.scoring = scoring;
    q.points = 9;
    q.require_all_regions = require_all;
    c
}

fn place_and_submit(c: &Course, points: &[(f32, f32)]) -> (Option<bool>, Option<u32>) {
    let mut p = open_quiz(c);
    for (x, y) in points {
        p.handle(&Input::HotspotClicked { x: *x, y: *y });
    }
    let fx = submit(&mut p);
    let correct = answered(&fx).map(|a| a.0);
    let points = p.state().answers.get("s-quiz").map(|a| a.points);
    (correct, points)
}

#[test]
fn hotspot_require_all_regions_needs_a_marker_in_every_correct_region() {
    use coursecraft_course::Scoring;
    let c = three_hazards(Scoring::AllOrNothing, true);
    // One marker on one hazard is not enough.
    assert_eq!(
        place_and_submit(&c, &[(10.0, 10.0)]),
        (Some(false), Some(0))
    );
    // Two markers on the same hazard still miss two hazards.
    assert_eq!(
        place_and_submit(&c, &[(10.0, 10.0), (20.0, 20.0), (30.0, 30.0)]),
        (Some(false), Some(0))
    );
    // All three found.
    assert_eq!(
        place_and_submit(&c, &[(10.0, 10.0), (110.0, 10.0), (210.0, 10.0)]),
        (Some(true), Some(9))
    );
    // Three markers, one outside every correct region.
    assert_eq!(
        place_and_submit(&c, &[(10.0, 10.0), (110.0, 10.0), (310.0, 10.0)]),
        (Some(false), Some(0))
    );
    // No markers still asks for an answer.
    let mut p = open_quiz(&c);
    let fx = submit(&mut p);
    assert!(fx.iter().any(|e| matches!(e, Effect::AnswerRequired)));
    assert!(answered(&fx).is_none());
}

#[test]
fn hotspot_require_all_regions_partial_counts_found_regions_minus_strays() {
    use coursecraft_course::Scoring;
    let c = three_hazards(Scoring::Partial, true);
    // 1 of 3 found: floor(9 * 1 / 3) = 3.
    assert_eq!(
        place_and_submit(&c, &[(10.0, 10.0)]),
        (Some(false), Some(3))
    );
    // 2 of 3 found: 6.
    assert_eq!(
        place_and_submit(&c, &[(10.0, 10.0), (110.0, 10.0)]),
        (Some(false), Some(6))
    );
    // 2 found, 1 stray in the incorrect region: (2 - 1) of 3 = 3.
    assert_eq!(
        place_and_submit(&c, &[(10.0, 10.0), (110.0, 10.0), (310.0, 10.0)]),
        (Some(false), Some(3))
    );
    // 1 found, 2 strays: floored at 0.
    assert_eq!(
        place_and_submit(&c, &[(10.0, 10.0), (310.0, 10.0), (400.0, 400.0)]),
        (Some(false), Some(0))
    );
    // All found: full points.
    assert_eq!(
        place_and_submit(&c, &[(10.0, 10.0), (110.0, 10.0), (210.0, 10.0)]),
        (Some(true), Some(9))
    );
}

#[test]
fn hotspot_require_all_regions_off_keeps_the_per_marker_rule() {
    use coursecraft_course::Scoring;
    let c = three_hazards(Scoring::AllOrNothing, false);
    assert_eq!(place_and_submit(&c, &[(10.0, 10.0)]), (Some(true), Some(9)));
    assert_eq!(
        place_and_submit(&c, &[(10.0, 10.0), (310.0, 10.0)]),
        (Some(false), Some(0))
    );
    let c = three_hazards(Scoring::Partial, false);
    // Old formula: markers inside a correct region over markers placed.
    assert_eq!(
        place_and_submit(&c, &[(10.0, 10.0), (310.0, 10.0), (400.0, 400.0)]),
        (Some(false), Some(3))
    );
    assert_eq!(place_and_submit(&c, &[(10.0, 10.0)]), (Some(true), Some(9)));
}

#[test]
fn hotspot_multiple_markers_replace_the_oldest_and_all_must_be_correct() {
    let c = hotspot_course(
        2,
        serde_json::json!([
            rect_region("good", 100.0, 100.0, 100.0, 100.0, true),
            rect_region("bad", 300.0, 300.0, 50.0, 50.0, false)
        ]),
    );
    let mut p = open_quiz(&c);
    for (x, y) in [(110.0, 110.0), (10.0, 10.0), (150.0, 150.0)] {
        let fx = p.handle(&Input::HotspotClicked { x, y });
        assert!(fx.iter().any(|e| matches!(e, Effect::HotspotMarked { .. })));
    }
    assert_eq!(
        p.state().hotspot_markers,
        vec![(10.0, 10.0), (150.0, 150.0)]
    );
    assert_eq!(answered(&submit(&mut p)).map(|a| a.0), Some(false));
    assert_eq!(
        p.state().hotspot_markers.len(),
        2,
        "markers stay after a miss"
    );

    let mut p = open_quiz(&c);
    p.handle(&Input::HotspotClicked { x: 120.0, y: 120.0 });
    p.handle(&Input::HotspotClicked { x: 180.0, y: 180.0 });
    assert_eq!(answered(&submit(&mut p)).map(|a| a.0), Some(true));
}

#[test]
fn hotspot_click_warns_outside_the_image_and_resets_on_slide_entry() {
    let c = hotspot_course(
        1,
        serde_json::json!([rect_region("good", 100.0, 100.0, 80.0, 80.0, true)]),
    );
    let mut p = open_quiz(&c);
    let fx = p.handle(&Input::HotspotClicked { x: 600.0, y: 10.0 });
    assert!(messages(&fx).iter().any(|m| m.contains("outside")));
    assert!(p.state().hotspot_markers.is_empty());
    let fx = p.handle(&Input::HotspotClicked {
        x: f32::NAN,
        y: 10.0,
    });
    assert!(messages(&fx).iter().any(|m| m.contains("finite")));
    p.handle(&Input::HotspotClicked { x: 120.0, y: 120.0 });
    assert_eq!(answered(&submit(&mut p)).map(|a| a.0), Some(true));
    let fx = p.handle(&Input::HotspotClicked { x: 130.0, y: 130.0 });
    assert!(messages(&fx).iter().any(|m| m.contains("already answered")));
    assert_eq!(p.state().hotspot_markers, vec![(120.0, 120.0)]);

    let mut p = open_quiz(&c);
    p.handle(&Input::HotspotClicked { x: 10.0, y: 10.0 });
    assert_eq!(answered(&submit(&mut p)), Some((false, Some(1))));
    assert_eq!(p.state().hotspot_markers, vec![(10.0, 10.0)]);
    p.handle(&Input::HotspotClicked { x: 140.0, y: 140.0 });
    assert_eq!(p.state().hotspot_markers, vec![(140.0, 140.0)]);
    assert_eq!(answered(&submit(&mut p)).map(|a| a.0), Some(true));

    let mut p = open_quiz(&c);
    p.handle(&Input::HotspotClicked { x: 140.0, y: 140.0 });
    p.handle(&Input::GoTo {
        slide: "s-intro".into(),
    });
    p.handle(&Input::GoTo {
        slide: "s-quiz".into(),
    });
    assert!(p.state().hotspot_markers.is_empty());
    let fx = submit(&mut p);
    assert!(fx.iter().any(|e| matches!(e, Effect::AnswerRequired)));
}

fn drop_states_course(on_submit: bool) -> Course {
    let mut c = drag_course(serde_json::json!({ "drop_states_on_submit": on_submit }));
    let slide = c
        .scenes
        .iter_mut()
        .flat_map(|sc| sc.slides.iter_mut())
        .find(|s| s.id == "s-quiz")
        .expect("quiz slide");
    for o in slide
        .objects
        .iter_mut()
        .filter(|o| o.id == "card" || o.id == "chip")
    {
        o.states = serde_json::from_value(serde_json::json!([
            { "name": "drop_correct" },
            { "name": "drop_incorrect" }
        ]))
        .expect("states");
    }
    slide.triggers.push(
        serde_json::from_value(serde_json::json!({
            "when": { "event": "dropped_on", "object": "card", "target": "box" },
            "action": { "action": "change_state", "object": "chip", "state": "drop_incorrect" }
        }))
        .expect("trigger"),
    );
    c
}

fn state_changes(effects: &[Effect]) -> Vec<(String, String)> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::StateChanged { object, state } => Some((object.clone(), state.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_dropped_question_item_fires_dropped_on_and_takes_its_drop_state() {
    let c = drop_states_course(false);
    let mut p = open_quiz(&c);
    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    let changes = state_changes(&fx);
    assert!(changes.contains(&("card".into(), "drop_correct".into())));
    assert!(
        changes.contains(&("chip".into(), "drop_incorrect".into())),
        "the dropped_on trigger ran"
    );
    // Back home: the drop state goes too.
    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: None,
        x: 0.0,
        y: 0.0,
    });
    assert!(state_changes(&fx).contains(&("card".into(), "normal".into())));
}

#[test]
fn drop_states_on_submit_wait_for_the_submit() {
    let c = drop_states_course(true);
    let mut p = open_quiz(&c);
    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("decoy".into()),
        x: 0.0,
        y: 0.0,
    });
    assert!(!state_changes(&fx).iter().any(|(o, _)| o == "card"));
    let fx = submit(&mut p);
    assert!(state_changes(&fx).contains(&("card".into(), "drop_incorrect".into())));
}

fn drop_on(p: &mut Player<'_>, item: &str, target: &str) {
    p.handle(&Input::DragDropped {
        item: item.into(),
        target: Some(target.into()),
        x: 1.0,
        y: 1.0,
    });
}

/// A drag item without a target is a distractor: right only on no target, and it
/// takes away one right item's share when it sits on one.
#[test]
fn a_distractor_drag_item_is_right_only_off_every_target() {
    let c = drag_course(serde_json::json!({
        "drag_items": [{ "item": "card", "target": "box" }, { "item": "chip" }],
        "scoring": "partial"
    }));
    let mut p = open_quiz(&c);
    drop_on(&mut p, "card", "box");
    assert_eq!(answered(&submit(&mut p)).map(|a| a.0), Some(true));

    let mut p = open_quiz(&c);
    drop_on(&mut p, "card", "box");
    drop_on(&mut p, "chip", "decoy");
    let fx = submit(&mut p);
    assert_eq!(answered(&fx).map(|a| a.0), Some(false));
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::QuestionAnswered { points: 0, .. }))
    );
}

/// The player bar's Submit: it grades with no trigger of its own, stands in for
/// Previous / Next while the question is open, and hands them back once locked.
#[test]
fn the_bar_submit_grades_and_gives_way_to_navigation() {
    let mut c = drag_course(serde_json::json!({ "attempts": 1 }));
    c.player.show_submit = true;
    for slide in c.scenes.iter_mut().flat_map(|s| s.slides.iter_mut()) {
        slide
            .triggers
            .retain(|t| t.action != coursecraft_course::Action::SubmitQuestion);
        if slide.question.is_some() {
            slide.triggers.push(coursecraft_course::Trigger {
                when: coursecraft_course::Event::Submit,
                action: coursecraft_course::Action::ChangeState {
                    object: "decoy".into(),
                    state: "hidden".into(),
                },
                condition: None,
                disabled: false,
            });
        }
    }
    let mut p = open_quiz(&c);
    let now = p.effective_player();
    assert!(now.show_submit && !now.show_nav);
    assert!(p.can_submit());

    // No answer yet: it asks for one and is not a submit, so no trigger runs.
    let fx = p.handle(&Input::Submit);
    assert!(fx.iter().any(|e| matches!(e, Effect::AnswerRequired)));
    assert!(state_changes(&fx).is_empty());

    drop_on(&mut p, "card", "box");
    let fx = p.handle(&Input::Submit);
    assert_eq!(answered(&fx).map(|a| a.0), Some(false));
    assert!(state_changes(&fx).contains(&("decoy".into(), "hidden".into())));
    let now = p.effective_player();
    assert!(!now.show_submit && now.show_nav);
    assert!(!p.can_submit());

    // Off for the course: Submit does nothing by itself, as before.
    c.player.show_submit = false;
    let mut p = open_quiz(&c);
    drop_on(&mut p, "card", "box");
    assert_eq!(answered(&p.handle(&Input::Submit)), None);
    assert!(p.effective_player().show_nav);
}

#[test]
fn rel0190_f3_bar_submit_waits_while_a_choice_feedback_layer_is_visible() {
    let mut c = true_false_course();
    c.player.show_submit = true;
    drop_own_submit(&mut c);
    {
        let slide = c.slide_mut("s-quiz").expect("quiz slide");
        slide.layers.push(
            serde_json::from_value(serde_json::json!({ "id": "fb-false", "name": "Not quite" }))
                .expect("a layer"),
        );
        let question = slide.question.as_mut().expect("question");
        question.correct_layer = None;
        question.incorrect_layer = None;
        question.try_again_layer = None;
        for choice in &mut question.choices {
            if choice.id == "false" {
                choice.feedback_layer = Some("fb-false".into());
            }
        }
    }
    let mut p = open_quiz(&c);
    assert!(p.can_submit());
    p.handle(&Input::SelectChoice {
        choice: "false".into(),
    });
    let fx = p.handle(&Input::Submit);
    assert_eq!(answered(&fx), Some((false, Some(1))), "{fx:?}");
    assert!(
        p.state().visible_layers.iter().any(|l| l == "fb-false"),
        "{fx:?}"
    );
    assert!(
        !p.can_submit(),
        "submit must wait while the choice feedback layer is visible"
    );
    let fx = p.handle(&Input::Submit);
    assert_eq!(
        answered(&fx),
        None,
        "a second submit must not burn another attempt: {fx:?}"
    );
    assert_eq!(
        p.state()
            .answers
            .get("s-quiz")
            .map(|a| (a.correct, a.attempts)),
        Some((false, 1))
    );
}

#[test]
fn rel0190_f3_bar_submit_waits_while_a_freeform_object_feedback_layer_is_visible() {
    let mut c = quiz_with(serde_json::json!({
        "kind": "freeform",
        "prompt": "",
        "choices": [],
        "attempts": 2,
        "correct_when": { "object_state": { "object": "b", "state": "selected", "is": true } },
        "object_feedback": [{ "object": "a", "layer": "fb-a" }]
    }));
    c.player.show_submit = true;
    drop_own_submit(&mut c);
    add_objects(
        &mut c,
        serde_json::json!([
            { "id": "a", "kind": { "type": "shape", "shape": "rectangle", "fill": "#D31145" },
              "frame": { "x": 10, "y": 10, "w": 100, "h": 100 },
              "states": [{ "name": "selected", "fill": "#333D47" }] },
            { "id": "b", "kind": { "type": "shape", "shape": "rectangle", "fill": "#D31145" },
              "frame": { "x": 200, "y": 10, "w": 100, "h": 100 },
              "states": [{ "name": "selected", "fill": "#333D47" }] }
        ]),
    );
    {
        let slide = c.slide_mut("s-quiz").expect("quiz slide");
        slide.layers.push(
            serde_json::from_value(serde_json::json!({ "id": "fb-a", "name": " feedback" }))
                .expect("a layer"),
        );
        slide.triggers.push(Trigger {
            action: Action::ChangeState {
                object: "a".into(),
                state: "selected".into(),
            },
            when: Event::Click { object: "a".into() },
            condition: None,
            disabled: false,
        });
        let question = slide.question.as_mut().expect("question");
        question.correct_layer = None;
        question.incorrect_layer = None;
        question.try_again_layer = None;
    }
    let mut p = open_quiz(&c);
    assert!(p.can_submit());
    p.handle(&Input::Click { object: "a".into() });
    let fx = p.handle(&Input::Submit);
    assert_eq!(answered(&fx), Some((false, Some(1))), "{fx:?}");
    assert!(
        p.state().visible_layers.iter().any(|l| l == "fb-a"),
        "{fx:?}"
    );
    assert!(
        !p.can_submit(),
        "submit must wait while the freeform feedback layer is visible"
    );
    let fx = p.handle(&Input::Submit);
    assert_eq!(
        answered(&fx),
        None,
        "a second submit must not burn another attempt: {fx:?}"
    );
    assert_eq!(
        p.state()
            .answers
            .get("s-quiz")
            .map(|a| (a.correct, a.attempts)),
        Some((false, 1))
    );
}

#[test]
fn drag_drop_grading_requires_every_item_on_its_target() {
    let c = drag_course(serde_json::json!({}));
    let mut p = open_quiz(&c);
    assert!(
        submit(&mut p)
            .iter()
            .any(|e| matches!(e, Effect::AnswerRequired))
    );

    p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    assert_eq!(answered(&submit(&mut p)), Some((false, Some(1))));
    assert_eq!(
        p.state().drops.get("card").map(String::as_str),
        Some("box"),
        "a miss leaves the drop in place"
    );

    let mut p = open_quiz(&c);
    p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    p.handle(&Input::DragDropped {
        item: "chip".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    assert_eq!(answered(&submit(&mut p)).map(|a| a.0), Some(false));

    let mut p = open_quiz(&c);
    p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 1.0,
        y: 1.0,
    });
    p.handle(&Input::DragDropped {
        item: "chip".into(),
        target: Some("decoy".into()),
        x: 1.0,
        y: 1.0,
    });
    assert_eq!(answered(&submit(&mut p)).map(|a| a.0), Some(true));
    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("decoy".into()),
        x: 10.0,
        y: 10.0,
    });
    assert!(messages(&fx).iter().any(|m| m.contains("already answered")));
    assert_eq!(
        p.state().object_offsets.get("card").copied(),
        Some((220.0, 20.0))
    );
}

#[test]
fn drag_dropped_ignores_a_hidden_or_disabled_item() {
    for (state, warns) in [("hidden", true), ("disabled", false)] {
        let mut c = drag_course(serde_json::json!({}));
        if let Some(card) = c
            .slide_mut("s-quiz")
            .and_then(|s| s.objects.iter_mut().find(|o| o.id == "card"))
        {
            card.initial_state = state.into();
            if state == "disabled" {
                card.states.push(coursecraft_course::StateDef {
                    name: "disabled".into(),
                    ..Default::default()
                });
            }
        }
        let mut p = open_quiz(&c);
        let fx = p.handle(&Input::DragDropped {
            item: "card".into(),
            target: Some("box".into()),
            x: 0.0,
            y: 0.0,
        });
        assert!(item_drops(&fx).is_empty(), "{state}: {fx:?}");
        assert!(p.state().drops.is_empty(), "{state}");
        assert!(p.state().object_offsets.is_empty(), "{state}");
        assert_eq!(
            messages(&fx).iter().any(|m| m.contains("not on screen")),
            warns,
            "{state}: {fx:?}"
        );
        // The other item still drops.
        let fx = p.handle(&Input::DragDropped {
            item: "chip".into(),
            target: Some("decoy".into()),
            x: 0.0,
            y: 0.0,
        });
        assert_eq!(item_drops(&fx).len(), 1, "{state}");
    }
}

#[test]
fn drag_dropped_applies_each_placement_rule() {
    let c = drag_course(serde_json::json!({}));
    let mut p = open_quiz(&c);
    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: None,
        x: 30.0,
        y: 30.0,
    });
    assert_eq!(item_drops(&fx), vec![("card".into(), None, (0.0, 0.0))]);
    assert!(p.state().drops.is_empty());
    assert!(p.state().object_offsets.is_empty());

    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("btn-submit".into()),
        x: 30.0,
        y: 30.0,
    });
    assert_eq!(item_drops(&fx), vec![("card".into(), None, (0.0, 0.0))]);

    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    assert_eq!(
        item_drops(&fx),
        vec![("card".into(), Some("box".into()), (220.0, 20.0))]
    );
    assert_eq!(
        p.state().object_offsets.get("card").copied(),
        Some((220.0, 20.0))
    );

    let free = drag_course(serde_json::json!({ "snap_to_center": false }));
    let mut p = open_quiz(&free);
    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 50.0,
        y: 60.0,
    });
    assert_eq!(
        item_drops(&fx),
        vec![("card".into(), Some("box".into()), (50.0, 60.0))]
    );
    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: -50.0,
        y: 5000.0,
    });
    assert_eq!(
        item_drops(&fx),
        vec![("card".into(), Some("box".into()), (0.0, 720.0))]
    );

    let mut p = open_quiz(&c);
    p.handle(&Input::DragDropped {
        item: "chip".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    assert_eq!(
        item_drops(&fx),
        vec![
            ("card".into(), Some("box".into()), (220.0, 20.0)),
            ("chip".into(), None, (0.0, 0.0)),
        ]
    );
    assert!(!p.state().drops.contains_key("chip"));
    assert!(!p.state().object_offsets.contains_key("chip"));

    let shared = drag_course(serde_json::json!({ "one_per_target": false }));
    let mut p = open_quiz(&shared);
    p.handle(&Input::DragDropped {
        item: "chip".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    assert_eq!(p.state().drops.get("chip").map(String::as_str), Some("box"));
    assert_eq!(p.state().drops.get("card").map(String::as_str), Some("box"));

    let instant = drag_course(serde_json::json!({ "return_if_wrong": true }));
    let mut p = open_quiz(&instant);
    p.handle(&Input::DragDropped {
        item: "chip".into(),
        target: Some("decoy".into()),
        x: 0.0,
        y: 0.0,
    });
    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("decoy".into()),
        x: 12.0,
        y: 12.0,
    });
    assert_eq!(item_drops(&fx), vec![("card".into(), None, (0.0, 0.0))]);
    assert_eq!(
        p.state().drops.get("chip").map(String::as_str),
        Some("decoy")
    );
    assert!(!p.state().drops.contains_key("card"));

    let mut p = open_quiz(&c);
    let before = p.state().clone();
    for input in [
        Input::DragDropped {
            item: "nope".into(),
            target: Some("box".into()),
            x: 1.0,
            y: 1.0,
        },
        Input::DragDropped {
            item: String::new(),
            target: None,
            x: 1.0,
            y: 1.0,
        },
        Input::DragDropped {
            item: "card".into(),
            target: Some("box".into()),
            x: f32::NAN,
            y: 1.0,
        },
        Input::DragDropped {
            item: "card".into(),
            target: Some("box".into()),
            x: f32::INFINITY,
            y: f32::NEG_INFINITY,
        },
    ] {
        let fx = p.handle(&input);
        assert!(messages(&fx).iter().any(|m| !m.is_empty()), "{input:?}");
        assert_eq!(p.state().drops, before.drops);
        assert_eq!(p.state().object_offsets, before.object_offsets);
    }

    let plain = course();
    let mut p = open_quiz(&plain);
    let fx = p.handle(&Input::DragDropped {
        item: "card".into(),
        target: None,
        x: 1.0,
        y: 1.0,
    });
    assert!(messages(&fx).iter().any(|m| m.contains("does not apply")));
    let fx = p.handle(&Input::HotspotClicked { x: 1.0, y: 1.0 });
    assert!(messages(&fx).iter().any(|m| m.contains("does not apply")));

    let mut p = open_quiz(&c);
    p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    p.handle(&Input::GoTo {
        slide: "s-intro".into(),
    });
    p.handle(&Input::GoTo {
        slide: "s-quiz".into(),
    });
    assert!(p.state().drops.is_empty());
    assert!(p.state().object_offsets.is_empty());
}

#[test]
fn hotspot_markers_and_drops_are_not_in_suspend_data() {
    let c = hotspot_course(
        2,
        serde_json::json!([rect_region("good", 0.0, 0.0, 100.0, 100.0, true)]),
    );
    let mut p = open_quiz(&c);
    p.handle(&Input::HotspotClicked { x: 20.0, y: 20.0 });
    p.handle(&Input::HotspotClicked { x: 40.0, y: 40.0 });
    let encoded = encode_suspend(&c, p.state());
    let mut cleared = p.state().clone();
    cleared.hotspot_markers.clear();
    cleared.drops.clear();
    cleared.object_offsets.clear();
    assert_eq!(encoded, encode_suspend(&c, &cleared));
    let decoded = decode_suspend(&c, &encoded).unwrap();
    assert!(decoded.hotspot_markers.is_empty());
    assert!(decoded.drops.is_empty());
    assert!(decoded.object_offsets.is_empty());

    let c = drag_course(serde_json::json!({}));
    let mut p = open_quiz(&c);
    p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    assert!(!p.state().drops.is_empty());
    let encoded = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &encoded).unwrap();
    assert!(decoded.drops.is_empty());
    assert!(decoded.object_offsets.is_empty());
}

#[test]
fn hostile_hotspot_and_drag_inputs_never_panic() {
    let long = "é".repeat(8_000);
    let inputs = [
        Input::HotspotClicked {
            x: f32::NAN,
            y: f32::INFINITY,
        },
        Input::HotspotClicked {
            x: f32::NEG_INFINITY,
            y: -1.0e20,
        },
        Input::DragDropped {
            item: long.clone(),
            target: Some(long),
            x: f32::NAN,
            y: f32::NAN,
        },
        Input::DragDropped {
            item: String::new(),
            target: None,
            x: 0.0,
            y: 0.0,
        },
    ];
    let courses = [
        hotspot_course(
            1,
            serde_json::json!([rect_region("good", 0.0, 0.0, 40.0, 40.0, true)]),
        ),
        drag_course(serde_json::json!({})),
        course(),
    ];
    for c in &courses {
        let mut p = Player::new(c).unwrap();
        for input in &inputs {
            let _ = p.handle(input);
        }
        p.handle(&Input::Start);
        let _ = p.handle(&Input::GoTo {
            slide: "s-quiz".into(),
        });
        for input in &inputs {
            let _ = p.handle(input);
        }
    }

    let mut broken = hotspot_course(
        1,
        serde_json::json!([rect_region("good", 0.0, 0.0, 40.0, 40.0, true)]),
    );
    broken
        .slide_mut("s-quiz")
        .unwrap()
        .question
        .as_mut()
        .unwrap()
        .markers = 0;
    let mut p = Player::new_unvalidated(&broken);
    p.handle(&Input::Start);
    p.handle(&Input::GoTo {
        slide: "s-quiz".into(),
    });
    let fx = p.handle(&Input::HotspotClicked { x: 10.0, y: 10.0 });
    assert!(messages(&fx).iter().any(|m| m.contains("markers")));
    assert!(p.state().hotspot_markers.is_empty());
}

#[test]
fn last_response_records_multiple_choice_in_authored_order() {
    let c = course();
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    submit(&mut p);
    assert_eq!(
        p.state().last_response,
        Some(LearnerResponse::Choices(vec!["b".into()]))
    );
}

#[test]
fn last_response_records_multiple_response_sorted_like_the_course() {
    let c = quiz_with(serde_json::json!({
        "kind": "multiple_response",
        "prompt": "Pick the right ones.",
        "choices": [
            { "id": "a", "text": "A", "correct": true },
            { "id": "b", "text": "B" },
            { "id": "c", "text": "C", "correct": true }
        ],
        "points": 10,
        "attempts": 1
    }));
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "c".into() });
    p.handle(&Input::SelectChoice { choice: "a".into() });
    submit(&mut p);
    assert_eq!(
        p.state().last_response,
        Some(LearnerResponse::Choices(vec!["a".into(), "c".into()]))
    );
}

#[test]
fn last_response_records_true_false_as_a_choice() {
    let c = true_false_course();
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice {
        choice: "false".into(),
    });
    submit(&mut p);
    assert_eq!(
        p.state().last_response,
        Some(LearnerResponse::Choices(vec!["false".into()]))
    );
}

#[test]
fn last_response_records_trimmed_fill_in_text() {
    let c = fill_in_course(false);
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered {
        text: "  PARIS ".into(),
    });
    submit(&mut p);
    assert_eq!(
        p.state().last_response,
        Some(LearnerResponse::Text("PARIS".into()))
    );
}

#[test]
fn wrong_sequence_keeps_the_submitted_order_not_the_reshuffle() {
    let c = sequence_course(&["a", "b", "c", "d"]);
    let mut p = open_quiz(&c);
    let submitted = p.sequence_order().to_vec();
    let fx = submit(&mut p);
    assert_eq!(answered(&fx), Some((false, Some(1))));
    assert_ne!(p.sequence_order(), submitted.as_slice());
    assert_eq!(
        p.state().last_response,
        Some(LearnerResponse::Sequence(submitted))
    );
}

#[test]
fn last_response_records_each_left_pair_with_its_chosen_right() {
    let c = matching_course();
    let mut p = open_quiz(&c);
    p.handle(&Input::MatchSelected {
        left: "p1".into(),
        right: Some("p2".into()),
    });
    p.handle(&Input::MatchSelected {
        left: "p2".into(),
        right: Some("p1".into()),
    });
    submit(&mut p);
    assert_eq!(
        p.state().last_response,
        Some(LearnerResponse::Pairs(vec![
            ("p1".into(), "p2".into()),
            ("p2".into(), "p1".into()),
        ]))
    );
}

#[test]
fn last_response_records_hotspot_regions_once_in_course_order() {
    let c = hotspot_course(
        2,
        serde_json::json!([
            rect_region("good", 0.0, 0.0, 100.0, 100.0, true),
            rect_region("bad", 200.0, 200.0, 50.0, 50.0, false)
        ]),
    );
    let mut p = open_quiz(&c);
    p.handle(&Input::HotspotClicked { x: 10.0, y: 10.0 });
    p.handle(&Input::HotspotClicked { x: 20.0, y: 20.0 });
    submit(&mut p);
    assert_eq!(
        p.state().last_response,
        Some(LearnerResponse::Regions(vec!["good".into()]))
    );
}

#[test]
fn last_response_records_only_dropped_drag_items_in_course_order() {
    let c = drag_course(serde_json::json!({}));
    let mut p = open_quiz(&c);
    p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    submit(&mut p);
    assert_eq!(
        p.state().last_response,
        Some(LearnerResponse::Pairs(vec![("card".into(), "box".into())]))
    );
}

#[test]
fn last_response_is_not_set_when_an_answer_is_required() {
    let c = true_false_course();
    let mut p = open_quiz(&c);
    let fx = submit(&mut p);
    assert!(fx.contains(&Effect::AnswerRequired));
    assert!(p.state().last_response.is_none());
}

#[test]
fn last_response_is_never_encoded_in_suspend_data() {
    let c = course();
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    submit(&mut p);
    assert!(p.state().last_response.is_some());

    let with_response = encode_suspend(&c, p.state());
    let mut cleared = p.state().clone();
    cleared.last_response = None;
    assert_eq!(encode_suspend(&c, &cleared), with_response);
    let decoded = decode_suspend(&c, &with_response).unwrap();
    assert!(decoded.last_response.is_none());
}

/// M79-5: Static master objects leave play-time effects unchanged, whereas
/// buttons and objects with states on a master are now live (clickable, Tab
/// stop, and saved in progress).
#[test]
fn static_master_leaves_effects_unchanged_while_master_buttons_and_states_are_now_live() {
    let plain = course();
    let mut with_master = plain.clone();
    let mut master = plain.scenes[0].slides[0].clone();
    master.id = "m1".to_owned();
    master.title = "Master".to_owned();
    master.triggers.clear();
    master.layers.clear();
    master.question = None;
    // Static drawing object only: static master objects leave play-time
    // effects unchanged, whereas buttons and objects with states are now live.
    master.objects.truncate(1);
    master.objects[0].id = "master-object".to_owned();
    with_master.masters.push(master);
    with_master.scenes[0].slides[0].master = Some("m1".to_owned());

    let inputs: Vec<Input> = serde_json::from_str(PASS_INPUTS).unwrap();
    let mut a = Player::new(&plain).unwrap();
    let mut b = Player::new(&with_master).unwrap();
    for input in &inputs {
        assert_eq!(a.handle(input), b.handle(input));
    }
    assert_eq!(a.state(), b.state());

    // Companion check: a master with a button and a stateful shape (no master
    // triggers) resolved via `for_play()` makes both objects live on the slide.
    let live_json = serde_json::json!({
        "schema_version": 1,
        "id": "m79-live-master-check",
        "title": "Live Master",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1",
            "title": "Master",
            "duration_ms": 5000,
            "objects": [
                {
                    "id": "m-btn",
                    "kind": { "type": "button", "label": "Master Button" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 140.0, "h": 50.0 }
                },
                {
                    "id": "m-card",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                    "frame": { "x": 300.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                    "states": [{ "name": "visited" }]
                }
            ]
        }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "master": "m1",
                "duration_ms": 5000,
                "objects": []
            }]
        }]
    });
    let live_course = Course::from_json(&live_json.to_string()).expect("valid json");
    let live = live_course.for_play();
    let mut p = Player::new(&live).expect("player");
    p.handle(&Input::Start);

    assert!(
        p.keyboard_objects().iter().any(|id| id == "m-btn"),
        "master button must be a Tab stop in keyboard_objects: {:?}",
        p.keyboard_objects()
    );
    let btn_fx = p.handle(&click("m-btn"));
    assert!(
        !warned(&btn_fx),
        "clicking a live master button must not emit a warning: {btn_fx:?}"
    );

    let card_fx = p.handle(&click("m-card"));
    assert!(
        !warned(&card_fx),
        "clicking a live stateful master object must not emit a warning: {card_fx:?}"
    );
    assert_eq!(p.object_state("m-card"), Some("visited"));
    assert_eq!(
        p.state()
            .object_states
            .get("s1")
            .and_then(|s| s.get("m-card"))
            .map(String::as_str),
        Some("visited")
    );

    let suspend = encode_suspend(&live, p.state());
    let decoded = decode_suspend(&live, &suspend).expect("decode suspend");
    let resumed = Player::resume(&live, decoded).expect("resume");
    assert_eq!(resumed.object_state("m-card"), Some("visited"));
}

#[test]
fn resume_never_lands_on_a_master() {
    let mut c = course();
    let mut master = c.scenes[0].slides[0].clone();
    master.id = "m1".to_owned();
    master.title = "Master".to_owned();
    master.triggers.clear();
    master.layers.clear();
    master.question = None;
    c.masters.push(master);
    let state = PlayerState {
        slide: c.slides().count(),
        ..PlayerState::default()
    };
    assert!(Player::resume(&c, state).is_err());
}

#[test]
fn the_learner_pause_survives_a_host_rebuilding_the_player_each_frame() {
    let course = course();
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 100 });
    player.handle(&Input::PlayerPause);
    let state = player.state().clone();

    let mut rebuilt = Player::resume(&course, state).expect("resume");
    assert!(rebuilt.player_paused());
    let before = rebuilt.state().base.ms;
    rebuilt.handle(&Input::Tick { ms: 500 });
    assert_eq!(rebuilt.state().base.ms, before);
}

// ---------------------------------------------------------------- layer options

fn options_course(
    objects: serde_json::Value,
    layers: serde_json::Value,
    triggers: serde_json::Value,
) -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "options-test",
        "title": "Options Test",
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": objects,
                "layers": layers,
                "triggers": triggers
            }]
        }]
    });
    Course::from_json(&json.to_string()).unwrap()
}

fn button(id: &str, label: &str, x: f32) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "kind": { "type": "button", "label": label },
        "frame": { "x": x, "y": 0.0, "w": 100.0, "h": 50.0 },
        "timing": { "start_ms": 0 }
    })
}

#[test]
fn hide_base_objects_hides_draw_clicks_focus_and_access_but_not_the_base_clock_or_media() {
    let c = options_course(
        serde_json::json!([
            button("btn_show", "Show layer", 0.0),
            button("btn_base", "Base", 120.0),
            {
                "id": "txt_base",
                "kind": { "type": "text", "text": "Base text" },
                "frame": { "x": 0.0, "y": 100.0, "w": 100.0, "h": 50.0 },
                "timing": { "start_ms": 0 }
            },
            {
                "id": "aud_base",
                "kind": { "type": "audio", "src": "base.mp3", "autoplay": true },
                "frame": { "x": 0.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                "timing": { "start_ms": 0 }
            }
        ]),
        serde_json::json!([{
            "id": "l_hide",
            "name": "Hide base",
            "duration_ms": 5000,
            "hide_other_layers": false,
            "hide_base_objects": true,
            "objects": [
                button("btn_layer", "Layer", 0.0),
                button("btn_hide", "Hide layer", 120.0)
            ],
            "triggers": [
                {
                    "when": { "event": "click", "object": "btn_layer" },
                    "action": { "action": "open_url", "url": "https://x.test/layer" }
                },
                {
                    "when": { "event": "click", "object": "btn_hide" },
                    "action": { "action": "hide_layer" }
                }
            ]
        }]),
        serde_json::json!([
            {
                "when": { "event": "click", "object": "btn_show" },
                "action": { "action": "show_layer", "layer": "l_hide" }
            },
            {
                "when": { "event": "click", "object": "btn_base" },
                "action": { "action": "open_url", "url": "https://x.test/base" }
            }
        ]),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(p.is_media_playing("aud_base"));
    assert!(!p.base_objects_hidden());
    assert!(p.keyboard_objects().iter().any(|id| id == "btn_base"));

    p.handle(&click("btn_show"));
    assert!(p.base_objects_hidden());
    let focus = p.keyboard_objects();
    assert!(focus.iter().any(|id| id == "btn_layer"), "{focus:?}");
    assert!(!focus.iter().any(|id| id == "btn_base"), "{focus:?}");
    assert!(!focus.iter().any(|id| id == "btn_show"), "{focus:?}");

    // A base click does not reach anything. A layer click still does.
    let fx = p.handle(&click("btn_base"));
    assert!(warned(&fx));
    assert!(urls(&fx).is_empty());
    let fx = p.handle(&click("btn_layer"));
    assert_eq!(urls(&fx), vec!["layer".to_owned()]);

    // The base clock and its media keep running.
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.slide_elapsed_ms(), 1000);
    assert!(p.is_media_playing("aud_base"));

    p.handle(&click("btn_hide"));
    assert!(!p.base_objects_hidden());
    let fx = p.handle(&click("btn_base"));
    assert_eq!(urls(&fx), vec!["base".to_owned()]);
}

#[test]
fn hide_when_timeline_ends_fires_triggers_first_then_hides_once() {
    let c = options_course(
        serde_json::json!([
            button("btn_show_ends", "Ends", 0.0),
            button("btn_show_self", "Self", 120.0),
            button("btn_show_zero", "Zero", 240.0)
        ]),
        serde_json::json!([
            {
                "id": "l_ends",
                "name": "Ends",
                "duration_ms": 1500,
                "hide_other_layers": false,
                "hide_when_timeline_ends": true,
                "triggers": [{
                    "when": { "event": "timeline_ends", "layer": "l_ends" },
                    "action": { "action": "open_url", "url": "https://x.test/ends" }
                }]
            },
            {
                "id": "l_self",
                "name": "Self hides",
                "duration_ms": 1500,
                "hide_other_layers": false,
                "hide_when_timeline_ends": true,
                "triggers": [{
                    "when": { "event": "timeline_ends", "layer": "l_self" },
                    "action": { "action": "hide_layer", "layer": "l_self" }
                }]
            },
            {
                "id": "l_zero",
                "name": "Zero",
                "duration_ms": 0,
                "hide_other_layers": false,
                "hide_when_timeline_ends": true
            }
        ]),
        serde_json::json!([
            {
                "when": { "event": "click", "object": "btn_show_ends" },
                "action": { "action": "show_layer", "layer": "l_ends" }
            },
            {
                "when": { "event": "click", "object": "btn_show_self" },
                "action": { "action": "show_layer", "layer": "l_self" }
            },
            {
                "when": { "event": "click", "object": "btn_show_zero" },
                "action": { "action": "show_layer", "layer": "l_zero" }
            }
        ]),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("btn_show_ends"));
    let fx = p.handle(&Input::Tick { ms: 1500 });
    let fired = fx
        .iter()
        .position(|e| matches!(e, Effect::OpenUrl { url, .. } if url.ends_with("/ends")))
        .expect("timeline_ends trigger ran");
    let hidden = fx
        .iter()
        .position(|e| matches!(e, Effect::LayerHidden { layer } if layer == "l_ends"))
        .expect("layer hidden");
    assert!(fired < hidden, "the trigger runs before the hide: {fx:?}");
    assert!(!p.state().visible_layers.iter().any(|id| id == "l_ends"));

    // A trigger that hides the layer itself is not hidden twice.
    p.handle(&click("btn_show_self"));
    let fx = p.handle(&Input::Tick { ms: 1500 });
    let hides = fx
        .iter()
        .filter(|e| matches!(e, Effect::LayerHidden { layer } if layer == "l_self"))
        .count();
    assert_eq!(hides, 1, "{fx:?}");

    // BH-A11: a zero-duration layer's empty timeline ends on the first tick,
    // so it hides like any other `hide_when_timeline_ends` layer (this
    // replaces the old expectation that it stayed visible forever).
    p.handle(&click("btn_show_zero"));
    p.handle(&Input::Tick { ms: 100 });
    assert!(!p.state().visible_layers.iter().any(|id| id == "l_zero"));
}

#[test]
fn allow_seek_targets_layers_and_refuses_no() {
    let c = options_course(
        serde_json::json!([
            button("btn_yes", "Yes", 0.0),
            button("btn_no", "No", 120.0),
            button("btn_ap", "Auto pause", 240.0),
            button("btn_auto", "Auto", 360.0),
            button("btn_hide_yes", "Hide yes", 480.0),
            button("btn_hide_no", "Hide no", 600.0),
            button("btn_hide_ap", "Hide ap", 720.0)
        ]),
        serde_json::json!([
            {
                "id": "l_yes",
                "name": "Yes",
                "duration_ms": 3000,
                "hide_other_layers": false,
                "allow_seek": "yes",
                "objects": [{
                    "id": "aud_yes",
                    "kind": { "type": "audio", "src": "yes.mp3", "autoplay": true },
                    "frame": { "x": 0.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                    "timing": { "start_ms": 1000 }
                }],
                "triggers": [
                    {
                        "when": { "event": "timeline_reaches", "ms": 1000, "layer": "l_yes" },
                        "action": { "action": "open_url", "url": "https://x.test/yes1000" }
                    },
                    {
                        "when": { "event": "timeline_ends", "layer": "l_yes" },
                        "action": { "action": "open_url", "url": "https://x.test/yesend" }
                    }
                ]
            },
            {
                "id": "l_auto_pause",
                "name": "Auto pause",
                "duration_ms": 4000,
                "hide_other_layers": false,
                "pause_base_timeline": true
            },
            {
                "id": "l_auto",
                "name": "Auto",
                "duration_ms": 5000,
                "hide_other_layers": false
            },
            {
                "id": "l_no",
                "name": "No",
                "duration_ms": 3000,
                "hide_other_layers": false,
                "allow_seek": "no"
            }
        ]),
        serde_json::json!([
            { "when": { "event": "click", "object": "btn_yes" }, "action": { "action": "show_layer", "layer": "l_yes" } },
            { "when": { "event": "click", "object": "btn_no" }, "action": { "action": "show_layer", "layer": "l_no" } },
            { "when": { "event": "click", "object": "btn_ap" }, "action": { "action": "show_layer", "layer": "l_auto_pause" } },
            { "when": { "event": "click", "object": "btn_auto" }, "action": { "action": "show_layer", "layer": "l_auto" } },
            { "when": { "event": "click", "object": "btn_hide_yes" }, "action": { "action": "hide_layer", "layer": "l_yes" } },
            { "when": { "event": "click", "object": "btn_hide_no" }, "action": { "action": "hide_layer", "layer": "l_no" } },
            { "when": { "event": "click", "object": "btn_hide_ap" }, "action": { "action": "hide_layer", "layer": "l_auto_pause" } }
        ]),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // `yes` targets that layer, not the base.
    p.handle(&click("btn_yes"));
    let fx = p.handle(&Input::PlayerSeek { ms: 500 });
    assert!(!warned(&fx));
    assert_eq!(p.slide_elapsed_ms(), 0);
    assert_eq!(
        p.seek_info(),
        SeekInfo {
            elapsed_ms: 500,
            duration_ms: 3000,
            paused: false,
            seek_allowed: true,
        }
    );

    // Forward cues and autoplay media on the target layer follow base rules.
    let fx = p.handle(&Input::PlayerSeek { ms: 2000 });
    assert_eq!(urls(&fx), vec!["yes1000".to_owned()]);
    assert!(has(&fx, &media_effect("aud_yes", MediaOp::Play)));
    assert!(has(&fx, &seek_effect("aud_yes", 1000)));
    assert!(p.is_media_playing("aud_yes"));

    // Backward moves fire nothing and stop media ahead of the position.
    let fx = p.handle(&Input::PlayerSeek { ms: 500 });
    assert!(urls(&fx).is_empty());
    assert!(has(&fx, &media_effect("aud_yes", MediaOp::Stop)));
    assert_eq!(p.state().layer_clocks.get("l_yes").map(|c| c.ms), Some(500));

    // Reaching the layer end fires its end cue (the back seek re-armed the 1000 ms cue).
    let fx = p.handle(&Input::PlayerSeek { ms: 3000 });
    assert_eq!(urls(&fx), vec!["yes1000".to_owned(), "yesend".to_owned()]);

    // A visible `no` layer in front refuses the seek.
    p.handle(&click("btn_no"));
    assert!(!p.seek_allowed());
    assert!(!p.seek_info().seek_allowed);
    let fx = p.handle(&Input::PlayerSeek { ms: 1000 });
    assert!(warned(&fx));
    assert_eq!(
        p.state().layer_clocks.get("l_yes").map(|c| c.ms),
        Some(3000)
    );

    p.handle(&click("btn_hide_no"));
    p.handle(&click("btn_hide_yes"));

    // `auto` plus `pause_base_timeline` targets the layer and holds the base.
    p.handle(&click("btn_ap"));
    let fx = p.handle(&Input::PlayerSeek { ms: 2000 });
    assert!(!warned(&fx));
    assert_eq!(p.slide_elapsed_ms(), 0);
    let info = p.seek_info();
    assert_eq!((info.elapsed_ms, info.duration_ms), (2000, 4000));
    assert!(info.seek_allowed);
    p.handle(&click("btn_hide_ap"));

    // `auto` without a pause still targets the base.
    p.handle(&click("btn_auto"));
    let fx = p.handle(&Input::PlayerSeek { ms: 1200 });
    assert!(!warned(&fx));
    assert_eq!(p.slide_elapsed_ms(), 1200);
    let info = p.seek_info();
    assert_eq!((info.elapsed_ms, info.duration_ms), (1200, 5000));
    assert_eq!(p.state().layer_clocks.get("l_auto").map(|c| c.ms), Some(0));
}

fn revisit_course(mode: RevisitMode) -> Course {
    let mut c = options_course(
        serde_json::json!([
            button("btn_show", "Show", 0.0),
            button("btn_hide", "Hide", 120.0),
            button("btn_mark", "Mark", 240.0)
        ]),
        serde_json::json!([{
            "id": "l1",
            "name": "Layer",
            "duration_ms": 5000,
            "hide_other_layers": false,
            "revisit": match mode {
                RevisitMode::Auto => "auto",
                RevisitMode::Reset => "reset",
                RevisitMode::Resume => "resume",
            },
            "objects": [
                {
                    "id": "obj1",
                    "kind": { "type": "text", "text": "One" },
                    "frame": { "x": 0.0, "y": 100.0, "w": 100.0, "h": 50.0 },
                    "timing": { "start_ms": 0 },
                    "states": [{ "name": "marked", "text": "Marked" }]
                },
                {
                    "id": "aud_1",
                    "kind": { "type": "audio", "src": "one.mp3", "autoplay": true },
                    "frame": { "x": 0.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                    "timing": { "start_ms": 1000 }
                },
                {
                    "id": "aud_2",
                    "kind": { "type": "audio", "src": "two.mp3", "autoplay": true },
                    "frame": { "x": 60.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                    "timing": { "start_ms": 2000 }
                }
            ]
        }]),
        serde_json::json!([
            { "when": { "event": "click", "object": "btn_show" }, "action": { "action": "show_layer", "layer": "l1" } },
            { "when": { "event": "click", "object": "btn_hide" }, "action": { "action": "hide_layer", "layer": "l1" } },
            { "when": { "event": "click", "object": "btn_mark" }, "action": { "action": "change_state", "object": "obj1", "state": "marked" } }
        ]),
    );
    if let Some(layer) = c
        .scenes
        .get_mut(0)
        .and_then(|scene| scene.slides.get_mut(0))
        .and_then(|slide| slide.layers.first_mut())
    {
        layer.revisit = mode;
        layer.triggers = vec![
            Trigger {
                when: Event::TimelineStarts {
                    layer: Some("l1".into()),
                },
                action: Action::OpenUrl {
                    url: "https://x.test/lstart".into(),
                    window: None,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::TimelineReaches {
                    ms: 1000,
                    layer: Some("l1".into()),
                    cue: None,
                },
                action: Action::OpenUrl {
                    url: "https://x.test/r1000".into(),
                    window: None,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                when: Event::TimelineEnds {
                    layer: Some("l1".into()),
                },
                action: Action::OpenUrl {
                    url: "https://x.test/end".into(),
                    window: None,
                },
                condition: None,
                disabled: false,
            },
        ];
    }
    c
}

#[test]
fn layer_revisit_auto_restarts_and_keeps_states() {
    let c = revisit_course(RevisitMode::Auto);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(
        urls(&p.handle(&click("btn_show"))),
        vec!["lstart".to_owned()]
    );
    p.handle(&Input::Tick { ms: 1500 });
    p.handle(&click("btn_mark"));
    assert_eq!(p.object_state("obj1"), Some("marked"));
    p.handle(&click("btn_hide"));

    let fx = p.handle(&click("btn_show"));
    assert_eq!(urls(&fx), vec!["lstart".to_owned()]);
    assert_eq!(p.state().layer_clocks.get("l1").map(|c| c.ms), Some(0));
    assert_eq!(p.object_state("obj1"), Some("marked"));

    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.state().layer_clocks.get("l1").map(|c| c.ms), Some(1000));
    assert_eq!(
        urls(&p.handle(&Input::Tick { ms: 500 })),
        Vec::<String>::new()
    );
}

#[test]
fn layer_revisit_reset_restarts_and_resets_object_states() {
    let c = revisit_course(RevisitMode::Reset);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("btn_show"));
    p.handle(&Input::Tick { ms: 1500 });
    p.handle(&click("btn_mark"));
    assert_eq!(p.object_state("obj1"), Some("marked"));
    p.handle(&click("btn_hide"));

    let fx = p.handle(&click("btn_show"));
    assert_eq!(urls(&fx), vec!["lstart".to_owned()]);
    assert_eq!(p.state().layer_clocks.get("l1").map(|c| c.ms), Some(0));
    assert_eq!(p.object_state("obj1"), Some("normal"));
}

#[test]
fn layer_revisit_resume_continues_clock_media_and_does_not_refire_start_or_end() {
    let c = revisit_course(RevisitMode::Resume);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("btn_show"));
    p.handle(&Input::Tick { ms: 1500 });
    assert!(p.is_media_playing("aud_1"));
    p.handle(&click("btn_mark"));
    p.handle(&click("btn_hide"));
    assert!(!p.is_media_playing("aud_1"));

    let fx = p.handle(&click("btn_show"));
    assert!(urls(&fx).is_empty(), "start does not fire at 1500: {fx:?}");
    // BH-A10: `timeline_starts` still does not re-fire, but autoplay media
    // whose timing window contains the resumed clock (1500 ms) resumes —
    // this replaces the old expectation that no media restarted on resume.
    assert!(fx.iter().any(|e| matches!(
        e,
        Effect::Media {
            object,
            op: MediaOp::Play
        } if object == "aud_1"
    )));
    assert!(!fx.iter().any(|e| matches!(
        e,
        Effect::Media {
            object,
            op: MediaOp::Play
        } if object == "aud_2"
    )));
    assert_eq!(p.state().layer_clocks.get("l1").map(|c| c.ms), Some(1500));
    assert_eq!(p.object_state("obj1"), Some("marked"));

    // `aud_1` (cued at 1000 ms, window containing 1500 ms) resumed and keeps
    // playing; a later cue (`aud_2` at 2000 ms) runs when crossed.
    p.handle(&Input::Tick { ms: 400 });
    assert!(p.is_media_playing("aud_1"));
    p.handle(&Input::Tick { ms: 200 });
    assert!(p.is_media_playing("aud_2"));
    assert!(!urls(&p.handle(&Input::Tick { ms: 200 })).contains(&"r1000".to_owned()));

    // A saved ended clock stays ended and does not re-fire timeline_ends.
    p.handle(&Input::Tick { ms: 3000 });
    assert_eq!(
        p.state().layer_clocks.get("l1").map(|c| c.ended),
        Some(true)
    );
    p.handle(&click("btn_hide"));
    let fx = p.handle(&click("btn_show"));
    assert!(!urls(&fx).contains(&"end".to_owned()), "{fx:?}");
    assert_eq!(p.state().layer_clocks.get("l1").map(|c| c.ms), Some(5000));
    assert!(!urls(&p.handle(&Input::Tick { ms: 1000 })).contains(&"end".to_owned()));
}

fn slide_revisit_course(mode: RevisitMode) -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "slide-revisit",
        "title": "Slide Revisit",
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [
                        button("b_next", "Next", 0.0),
                        button("b_show", "Show", 120.0),
                        button("b_mark", "Mark", 240.0),
                        {
                            "id": "txt",
                            "kind": { "type": "text", "text": "State" },
                            "frame": { "x": 0.0, "y": 100.0, "w": 100.0, "h": 50.0 },
                            "timing": { "start_ms": 0 },
                            "states": [{ "name": "marked", "text": "Marked" }]
                        }
                    ],
                    "layers": [{
                        "id": "l1",
                        "name": "Layer",
                        "duration_ms": 5000,
                        "hide_other_layers": false,
                        "revisit": "resume",
                        "triggers": [{
                            "when": { "event": "timeline_starts", "layer": "l1" },
                            "action": { "action": "open_url", "url": "https://x.test/lstart" }
                        }]
                    }],
                    "triggers": [
                        { "when": { "event": "click", "object": "b_next" }, "action": { "action": "jump_to_slide", "target": { "id": "s2" } } },
                        { "when": { "event": "click", "object": "b_show" }, "action": { "action": "show_layer", "layer": "l1" } },
                        { "when": { "event": "click", "object": "b_mark" }, "action": { "action": "change_state", "object": "txt", "state": "marked" } },
                        { "when": { "event": "timeline_starts" }, "action": { "action": "open_url", "url": "https://x.test/s1start" } }
                    ],
                    "revisit": match mode {
                        RevisitMode::Auto => "auto",
                        RevisitMode::Reset => "reset",
                        RevisitMode::Resume => "resume",
                    }
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": [button("b_back", "Back", 0.0)],
                    "triggers": [{
                        "when": { "event": "click", "object": "b_back" },
                        "action": { "action": "jump_to_slide", "target": { "id": "s1" } }
                    }]
                }
            ]
        }]
    });
    Course::from_json(&json.to_string()).unwrap()
}

fn visit_and_return(mode: RevisitMode) -> (Course, Vec<Effect>, PlayerState) {
    let c = slide_revisit_course(mode);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1500 });
    p.handle(&click("b_mark"));
    p.handle(&click("b_show"));
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&click("b_next"));
    let fx = p.handle(&click("b_back"));
    let state = p.state().clone();
    (c, fx, state)
}

#[test]
fn slide_revisit_auto_resets_clocks_and_layers_but_keeps_object_states() {
    let (_c, fx, state) = visit_and_return(RevisitMode::Auto);
    assert!(urls(&fx).contains(&"s1start".to_owned()));
    assert!(state.visible_layers.is_empty());
    assert_eq!(state.base.ms, 0);
    assert_eq!(
        state.object_states.get("s1").and_then(|s| s.get("txt")),
        Some(&"marked".to_owned())
    );
    assert!(state.visited.contains("s1") && state.visited.contains("s2"));
}

#[test]
fn slide_revisit_reset_returns_object_states_and_forgets_layer_clocks() {
    let (c, fx, state) = visit_and_return(RevisitMode::Reset);
    assert!(urls(&fx).contains(&"s1start".to_owned()));
    assert!(state.visible_layers.is_empty());
    assert_eq!(state.base.ms, 0);
    assert_eq!(
        state.object_states.get("s1").and_then(|s| s.get("txt")),
        Some(&"normal".to_owned())
    );
    assert!(!state.saved_slides.contains_key("s1"));

    // The layer's saved clock was forgotten, so showing it starts at 0.
    let mut p = Player::resume(&c, state).unwrap();
    p.handle(&Input::Start);
    p.handle(&click("b_show"));
    assert_eq!(p.state().layer_clocks.get("l1").map(|c| c.ms), Some(0));
}

#[test]
fn layer_revisit_resume_starts_over_when_it_hid_itself_at_the_end() {
    let mut c = revisit_course(RevisitMode::Resume);
    let duration = {
        let layer = &mut c.scenes[0].slides[0].layers[0];
        layer.hide_when_timeline_ends = true;
        layer.duration_ms
    };
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("btn_show"));
    p.handle(&Input::Tick { ms: duration + 10 });
    assert!(p.state().visible_layers.is_empty(), "it hid itself");
    p.handle(&click("btn_show"));
    assert_eq!(p.state().layer_clocks.get("l1").map(|c| c.ms), Some(0));
    assert_eq!(
        p.state().layer_clocks.get("l1").map(|c| c.ended),
        Some(false)
    );
}

#[test]
fn slide_revisit_resume_restores_base_layers_and_their_clocks() {
    let (_c, fx, state) = visit_and_return(RevisitMode::Resume);
    assert!(!urls(&fx).contains(&"s1start".to_owned()), "{fx:?}");
    assert!(!urls(&fx).contains(&"lstart".to_owned()), "{fx:?}");
    assert_eq!(state.base.ms, 2500);
    assert_eq!(state.visible_layers, vec!["l1".to_owned()]);
    assert_eq!(state.layer_clocks.get("l1").map(|c| c.ms), Some(1000));
    assert_eq!(
        state.object_states.get("s1").and_then(|s| s.get("txt")),
        Some(&"marked".to_owned())
    );
}

#[test]
fn a_saved_layer_that_was_deleted_is_skipped_without_panicking() {
    let c = slide_revisit_course(RevisitMode::Resume);
    let mut state = PlayerState {
        slide: 0,
        visited: ["s1".to_owned()].into_iter().collect(),
        ..PlayerState::default()
    };
    state.saved_slides.insert(
        "s1".to_owned(),
        crate::SavedSlide {
            base: Clock {
                ms: 1200,
                ended: false,
                paused: false,
            },
            visible_layers: vec!["ghost".to_owned(), "l1".to_owned()],
            layer_clocks: [
                (
                    "ghost".to_owned(),
                    Clock {
                        ms: 900,
                        ended: false,
                        paused: false,
                    },
                ),
                (
                    "l1".to_owned(),
                    Clock {
                        ms: 700,
                        ended: false,
                        paused: false,
                    },
                ),
            ]
            .into_iter()
            .collect(),
        },
    );
    let mut p = Player::resume(&c, state).unwrap();
    let fx = p.handle(&Input::Start);
    assert!(!warned(&fx));
    assert_eq!(p.state().visible_layers, vec!["l1".to_owned()]);
    assert!(!p.state().layer_clocks.contains_key("ghost"));
    assert_eq!(p.state().base.ms, 1200);
    assert_eq!(p.state().layer_clocks.get("l1").map(|c| c.ms), Some(700));
}

fn input_course(kind: coursecraft_course::ObjectKind) -> Course {
    use coursecraft_course::{Object, Rect, Value, VariableDef};
    let mut c = course();
    c.variables.push(VariableDef {
        name: "input_text".into(),
        value: Value::Text(String::new()),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "input_number".into(),
        value: Value::Number(0.0),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "input_bool".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(VariableDef {
        name: "seen".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    let slide = c.slide_mut("s-intro").expect("slide");
    slide.objects.push(Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: "input".into(),
        name: "Input".into(),
        kind,
        frame: Rect {
            x: 10.0,
            y: 10.0,
            w: 200.0,
            h: 40.0,
        },
        timing: Default::default(),
        states: vec![coursecraft_course::StateDef {
            name: "disabled".into(),
            ..Default::default()
        }],
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: None,
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    });
    slide.triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "seen".into(),
            op: VarOp::Assign,
            value: Some(Value::Bool(true).into()),
        },
        when: Event::VariableChanges {
            variable: "input_number".into(),
        },
        condition: None,
        disabled: false,
    });
    slide.triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "seen".into(),
            op: VarOp::Assign,
            value: Some(Value::Bool(false).into()),
        },
        when: Event::VariableChanges {
            variable: "input_text".into(),
        },
        condition: None,
        disabled: false,
    });
    c
}

#[test]
fn markers_toggle_one_at_a_time_and_fire_events() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "markers",
            "title": "Markers",
            "variables": [
                { "name": "opened", "value": false },
                { "name": "closed", "value": false }
            ],
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [
                {
                    "id": "s1",
                    "title": "One",
                    "objects": [
                        { "id": "m1", "name": "One", "kind": { "type": "marker", "title": "One" },
                          "frame": { "x": 10.0, "y": 10.0, "w": 32.0, "h": 32.0 } },
                        { "id": "m2", "name": "Two", "kind": { "type": "marker", "title": "Two" },
                          "frame": { "x": 60.0, "y": 10.0, "w": 32.0, "h": 32.0 } }
                    ],
                    "triggers": [
                        { "action": { "action": "set_variable", "variable": "opened", "value": true },
                          "when": { "event": "marker_opened", "object": "m1" } },
                        { "action": { "action": "set_variable", "variable": "closed", "value": true },
                          "when": { "event": "marker_closed", "object": "m1" } }
                    ]
                },
                { "id": "s2", "title": "Two", "objects": [] }
            ] }]
        })
        .to_string(),
    )
    .expect("marker course");

    let mut player = Player::new(&course).expect("playable");
    player.handle(&Input::Start);
    let effects = player.handle(&Input::MarkerToggled {
        object: "m1".into(),
    });
    assert!(has(
        &effects,
        &Effect::MarkerOpened {
            object: "m1".into()
        }
    ));
    assert_eq!(player.marker_open(), Some("m1"));
    assert_eq!(player.variable("opened"), Some(&Value::Bool(true)));

    let effects = player.handle(&Input::MarkerToggled {
        object: "m1".into(),
    });
    assert!(has(
        &effects,
        &Effect::MarkerClosed {
            object: "m1".into()
        }
    ));
    assert_eq!(player.marker_open(), None);
    assert_eq!(player.variable("closed"), Some(&Value::Bool(true)));

    // Opening m2 closes m1 first.
    player.handle(&Input::MarkerToggled {
        object: "m1".into(),
    });
    let effects = player.handle(&Input::MarkerToggled {
        object: "m2".into(),
    });
    let close = effects
        .iter()
        .position(|effect| {
            *effect
                == Effect::MarkerClosed {
                    object: "m1".into(),
                }
        })
        .expect("m1 closed");
    let open = effects
        .iter()
        .position(|effect| {
            *effect
                == Effect::MarkerOpened {
                    object: "m2".into(),
                }
        })
        .expect("m2 opened");
    assert!(close < open, "{effects:?}");
    assert_eq!(player.marker_open(), Some("m2"));

    let effects = player.handle(&Input::MarkersClosed);
    assert!(has(
        &effects,
        &Effect::MarkerClosed {
            object: "m2".into()
        }
    ));
    assert_eq!(player.marker_open(), None);

    // Clicking another object also closes the open marker.
    player.handle(&Input::MarkerToggled {
        object: "m1".into(),
    });
    player.handle(&Input::Click {
        object: "missing".into(),
    });
    assert_eq!(player.marker_open(), None);

    // Slide entry resets the open marker.
    player.handle(&Input::MarkerToggled {
        object: "m1".into(),
    });
    player.handle(&Input::GoTo { slide: "s2".into() });
    player.handle(&Input::GoTo { slide: "s1".into() });
    assert_eq!(player.marker_open(), None);
}

#[test]
fn panel_offsets_clamp_reset_and_filter_focus() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "panels",
            "title": "Panels",
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [
                {
                    "id": "s1",
                    "title": "One",
                    "objects": [
                        { "id": "panel", "name": "Panel",
                          "kind": { "type": "scroll_panel", "content_height": 600.0 },
                          "frame": { "x": 100.0, "y": 100.0, "w": 300.0, "h": 200.0 } },
                        { "id": "a", "name": "A", "panel": "panel",
                          "kind": { "type": "button", "label": "A", "fill": "#2F6FEB" },
                          "frame": { "x": 120.0, "y": 120.0, "w": 100.0, "h": 50.0 } },
                        { "id": "b", "name": "B", "panel": "panel",
                          "kind": { "type": "button", "label": "B", "fill": "#2F6FEB" },
                          "frame": { "x": 120.0, "y": 500.0, "w": 100.0, "h": 50.0 } }
                    ]
                },
                { "id": "s2", "title": "Two", "objects": [] }
            ] }]
        })
        .to_string(),
    )
    .expect("panel course");

    let mut player = Player::new(&course).expect("playable");
    player.handle(&Input::Start);
    assert_eq!(player.panel_offset("panel"), 0.0);
    let list = player.keyboard_objects();
    assert!(list.contains(&"a".to_owned()), "{list:?}");
    assert!(!list.contains(&"b".to_owned()), "{list:?}");

    player.handle(&Input::PanelScrolled {
        object: "panel".into(),
        offset: 999.0,
    });
    assert!((player.panel_offset("panel") - 400.0).abs() < 1e-6);
    let list = player.keyboard_objects();
    assert!(!list.contains(&"a".to_owned()), "{list:?}");
    assert!(list.contains(&"b".to_owned()), "{list:?}");

    player.handle(&Input::PanelScrolled {
        object: "panel".into(),
        offset: f32::NAN,
    });
    assert_eq!(player.panel_offset("panel"), 0.0);

    player.handle(&Input::PanelScrolled {
        object: "panel".into(),
        offset: 200.0,
    });
    player.handle(&Input::GoTo { slide: "s2".into() });
    player.handle(&Input::GoTo { slide: "s1".into() });
    assert_eq!(player.panel_offset("panel"), 0.0);
}

#[test]
fn text_entry_commits_truncated_text_and_fires_variable_changes() {
    let mut c = input_course(coursecraft_course::ObjectKind::TextEntry {
        variable: "input_text".into(),
        placeholder: String::new(),
        multiline: false,
        max_chars: 3,
    });
    c.slide_mut("s-intro").unwrap().triggers.remove(1);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let effects = p.handle(&Input::SetInputValue {
        object: "input".into(),
        value: Value::Text("abcdef".into()),
    });
    assert!(has(
        &effects,
        &Effect::VariableChanged {
            variable: "input_text".into(),
            value: Value::Text("abc".into()),
        }
    ));
    assert_eq!(p.variable("seen"), Some(&Value::Bool(false)));
}

#[test]
fn slider_and_dial_clamp_and_snap_numbers() {
    for kind in [
        coursecraft_course::ObjectKind::Slider {
            variable: "input_number".into(),
            min: 0.0,
            max: 10.0,
            step: 2.0,
            orientation: coursecraft_course::Orientation::Horizontal,
            handle_size: None,
        },
        coursecraft_course::ObjectKind::Dial {
            variable: "input_number".into(),
            min: 0.0,
            max: 10.0,
            step: 2.0,
            start_angle: -135.0,
            end_angle: 135.0,
        },
    ] {
        let mut c = input_course(kind);
        let mut p = Player::new(&c).expect("player");
        p.handle(&Input::Start);
        let effects = p.handle(&Input::SetInputValue {
            object: "input".into(),
            value: Value::Number(7.4),
        });
        assert!(has(
            &effects,
            &Effect::VariableChanged {
                variable: "input_number".into(),
                value: Value::Number(8.0),
            }
        ));
        // The variable_changes trigger fired too.
        assert_eq!(p.variable("seen"), Some(&Value::Bool(true)));

        let effects = p.handle(&Input::SetInputValue {
            object: "input".into(),
            value: Value::Number(99.0),
        });
        assert!(has(
            &effects,
            &Effect::VariableChanged {
                variable: "input_number".into(),
                value: Value::Number(10.0),
            }
        ));
        c.slide_mut("s-intro")
            .unwrap()
            .objects
            .retain(|o| o.id != "input");
    }
}

#[test]
fn checkbox_and_radio_commit_and_radio_rejects_unknown_values() {
    let c = input_course(coursecraft_course::ObjectKind::Checkbox {
        variable: "input_bool".into(),
        label: "Agree".into(),
    });
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let effects = p.handle(&Input::SetInputValue {
        object: "input".into(),
        value: Value::Bool(true),
    });
    assert!(has(
        &effects,
        &Effect::VariableChanged {
            variable: "input_bool".into(),
            value: Value::Bool(true),
        }
    ));

    let c = input_course(coursecraft_course::ObjectKind::RadioGroup {
        variable: "input_text".into(),
        options: vec![
            coursecraft_course::RadioOption {
                label: "A".into(),
                value: "a".into(),
            },
            coursecraft_course::RadioOption {
                label: "B".into(),
                value: "b".into(),
            },
        ],
    });
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let bad = p.handle(&Input::SetInputValue {
        object: "input".into(),
        value: Value::Text("nope".into()),
    });
    assert!(warned(&bad));
    assert_eq!(p.variable("input_text"), Some(&Value::Text(String::new())));
    let good = p.handle(&Input::SetInputValue {
        object: "input".into(),
        value: Value::Text("b".into()),
    });
    assert!(has(
        &good,
        &Effect::VariableChanged {
            variable: "input_text".into(),
            value: Value::Text("b".into()),
        }
    ));
}

#[test]
fn disabled_and_wrong_value_kinds_are_rejected() {
    let mut c = input_course(coursecraft_course::ObjectKind::Slider {
        variable: "input_number".into(),
        min: 0.0,
        max: 10.0,
        step: 1.0,
        orientation: coursecraft_course::Orientation::Horizontal,
        handle_size: None,
    });
    c.slide_mut("s-intro")
        .unwrap()
        .objects
        .iter_mut()
        .find(|object| object.id == "input")
        .expect("input object")
        .initial_state = "disabled".into();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let effects = p.handle(&Input::SetInputValue {
        object: "input".into(),
        value: Value::Number(4.0),
    });
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(p.variable("input_number"), Some(&Value::Number(0.0)));

    // Right variable kind but the wrong widget value kind.
    let c = input_course(coursecraft_course::ObjectKind::Checkbox {
        variable: "input_bool".into(),
        label: String::new(),
    });
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let effects = p.handle(&Input::SetInputValue {
        object: "input".into(),
        value: Value::Text("yes".into()),
    });
    assert!(warned(&effects));
}

// ---------------------------------------------------------------- lightbox

fn lightbox_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "lightbox-test",
        "title": "Lightbox Test",
        "variables": [
            { "name": "starts", "value": 0 },
            { "name": "base_clicks", "value": 0 },
            { "name": "box_clicks", "value": 0 }
        ],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                {
                    "id": "s-base",
                    "title": "Base",
                    "objects": [
                        { "id": "btn-open", "kind": { "type": "button", "label": "Open" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } },
                        { "id": "btn-base", "kind": { "type": "button", "label": "Base" }, "frame": { "x": 10, "y": 60, "w": 100, "h": 40 } },
                        { "id": "audio1", "kind": { "type": "audio", "src": "tone.mp3", "autoplay": true }, "frame": { "x": 0, "y": 0, "w": 40, "h": 40 } },
                        { "id": "audio2", "kind": { "type": "audio", "src": "tone.mp3" }, "frame": { "x": 0, "y": 0, "w": 40, "h": 40 } }
                    ],
                    "triggers": [
                        { "action": { "action": "lightbox_slide", "slide": "s-box1" }, "when": { "event": "click", "object": "btn-open" } },
                        { "action": { "action": "set_variable", "variable": "base_clicks", "value": 1 }, "when": { "event": "click", "object": "btn-base" } },
                        { "action": { "action": "set_variable", "variable": "starts", "op": "add", "value": 1 }, "when": { "event": "timeline_starts" } }
                    ]
                },
                {
                    "id": "s-box1",
                    "title": "Box One",
                    "objects": [
                        { "id": "box-btn", "kind": { "type": "button", "label": "Box" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } },
                        { "id": "box-replace", "kind": { "type": "button", "label": "Replace" }, "frame": { "x": 10, "y": 60, "w": 100, "h": 40 } },
                        { "id": "box-jump", "kind": { "type": "button", "label": "Jump" }, "frame": { "x": 10, "y": 110, "w": 100, "h": 40 } },
                        { "id": "box-text", "kind": { "type": "text", "text": "Box" }, "states": [{ "name": "selected", "text": "Changed" }], "frame": { "x": 200, "y": 10, "w": 200, "h": 40 } }
                    ],
                    "triggers": [
                        { "action": { "action": "lightbox_slide", "slide": "s-box2" }, "when": { "event": "click", "object": "box-replace" } },
                        { "action": { "action": "jump_to_slide", "target": { "id": "s-third" } }, "when": { "event": "click", "object": "box-jump" } },
                        { "action": { "action": "change_state", "object": "box-text", "state": "selected" }, "when": { "event": "timeline_starts" } },
                        { "action": { "action": "set_variable", "variable": "box_clicks", "value": 1 }, "when": { "event": "click", "object": "box-btn" } }
                    ],
                    "layers": [{
                        "id": "box-layer",
                        "name": "Box layer",
                        "objects": [
                            { "id": "box-layer-btn", "kind": { "type": "button", "label": "Layer" }, "frame": { "x": 200, "y": 60, "w": 100, "h": 40 } }
                        ],
                        "triggers": [
                            { "action": { "action": "set_variable", "variable": "box_clicks", "value": 2 }, "when": { "event": "click", "object": "box-layer-btn" } }
                        ]
                    }]
                },
                {
                    "id": "s-box2",
                    "title": "Box Two",
                    "objects": [
                        { "id": "box2-btn", "kind": { "type": "button", "label": "Box 2" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } }
                    ]
                },
                {
                    "id": "s-third",
                    "title": "Third"
                }
            ]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid lightbox course")
}

fn start_lightbox() -> (&'static Course, Player<'static>) {
    // The player borrows the course, so leak it for the test.
    let course: &'static Course = Box::leak(Box::new(lightbox_course()));
    let mut player = Player::new(course).expect("player");
    player.handle(&Input::Start);
    (course, player)
}

#[test]
fn lightbox_pauses_base_and_restores_it_without_replaying_starts() {
    let (course, mut p) = start_lightbox();
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.slide_elapsed_ms(), 1000);
    assert_eq!(p.variable("starts"), Some(&Value::Number(1.0)));
    assert_eq!(p.media_state("audio1"), Some(MediaPlaybackState::Playing));
    assert_eq!(p.media_state("audio2"), None);

    let effects = p.handle(&click("btn-open"));
    assert!(has(
        &effects,
        &Effect::LightboxOpened {
            slide: "s-box1".into()
        }
    ));
    assert!(has(
        &effects,
        &Effect::Media {
            object: "audio1".into(),
            op: MediaOp::Pause
        }
    ));
    assert!(!effects.iter().any(|e| matches!(
        e,
        Effect::Media { object, op: MediaOp::Pause } if object == "audio2"
    )));
    assert!(p.lightbox_open());
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-box1"));
    assert!(p.state().visited.contains("s-box1"));
    // The box slide ran its own timeline_starts triggers.
    assert!(has(
        &effects,
        &Effect::StateChanged {
            object: "box-text".into(),
            state: "selected".into()
        }
    ));
    // Its clock starts from zero, not from the base's 1000 ms.
    assert_eq!(p.slide_elapsed_ms(), 0);
    p.handle(&Input::Tick { ms: 500 });
    assert_eq!(p.slide_elapsed_ms(), 500);

    let effects = p.handle(&Input::CloseLightbox);
    assert!(has(
        &effects,
        &Effect::LightboxClosed {
            slide: "s-box1".into()
        }
    ));
    assert!(has(
        &effects,
        &Effect::Media {
            object: "audio1".into(),
            op: MediaOp::Play
        }
    ));
    // The object that was not playing stays silent.
    assert!(!effects.iter().any(|e| matches!(
        e,
        Effect::Media { object, op: MediaOp::Play } if object == "audio2"
    )));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-base"));
    assert_eq!(p.slide_elapsed_ms(), 1000, "the base clock resumes exactly");
    assert_eq!(
        p.variable("starts"),
        Some(&Value::Number(1.0)),
        "timeline_starts does not fire again on close"
    );
    assert_eq!(p.media_state("audio1"), Some(MediaPlaybackState::Playing));

    // A lightbox is runtime-only; suspend data saves the base slide.
    let encoded = encode_suspend(course, p.state());
    let restored = decode_suspend(course, &encoded).expect("decode");
    assert_eq!(
        restored.slide,
        course.slide_index("s-base").expect("base index")
    );
    assert!(restored.lightbox.is_none());
}

#[test]
fn lightbox_base_takes_no_clicks_or_navigation_while_open() {
    let (_course, mut p) = start_lightbox();
    p.handle(&click("btn-open"));

    let effects = p.handle(&click("btn-base"));
    assert!(warned(&effects));
    assert_eq!(p.variable("base_clicks"), Some(&Value::Number(0.0)));

    let effects = p.handle(&Input::Next);
    assert!(warned(&effects));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-box1"));
    let effects = p.handle(&Input::Previous);
    assert!(warned(&effects));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-box1"));

    // The box slide's own objects still work.
    p.handle(&click("box-btn"));
    assert_eq!(p.variable("box_clicks"), Some(&Value::Number(1.0)));
}

#[test]
fn a_second_lightbox_replaces_the_first_and_keeps_the_base_paused() {
    let (_course, mut p) = start_lightbox();
    p.handle(&Input::Tick { ms: 700 });
    p.handle(&click("btn-open"));
    p.handle(&Input::Tick { ms: 300 });

    let effects = p.handle(&click("box-replace"));
    assert!(has(
        &effects,
        &Effect::LightboxClosed {
            slide: "s-box1".into()
        }
    ));
    assert!(has(
        &effects,
        &Effect::LightboxOpened {
            slide: "s-box2".into()
        }
    ));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-box2"));
    assert_eq!(p.slide_elapsed_ms(), 0);

    let effects = p.handle(&Input::CloseLightbox);
    assert!(has(
        &effects,
        &Effect::LightboxClosed {
            slide: "s-box2".into()
        }
    ));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-base"));
    assert_eq!(p.slide_elapsed_ms(), 700);
}

#[test]
fn a_jump_inside_the_lightbox_closes_it_and_jumps_the_base() {
    let (_course, mut p) = start_lightbox();
    p.handle(&click("btn-open"));
    let effects = p.handle(&click("box-jump"));
    assert!(has(
        &effects,
        &Effect::LightboxClosed {
            slide: "s-box1".into()
        }
    ));
    assert!(has(&effects, &slide_entered("s-third")));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-third"));
    assert!(!p.lightbox_open());
}

#[test]
fn escape_and_the_close_input_both_close_the_lightbox() {
    let (_course, mut p) = start_lightbox();

    p.handle(&click("btn-open"));
    let effects = p.handle(&Input::Key {
        key: "Escape".into(),
    });
    assert!(has(
        &effects,
        &Effect::LightboxClosed {
            slide: "s-box1".into()
        }
    ));
    assert!(!p.lightbox_open());

    p.handle(&click("btn-open"));
    let effects = p.handle(&Input::CloseLightbox);
    assert!(has(
        &effects,
        &Effect::LightboxClosed {
            slide: "s-box1".into()
        }
    ));
    assert!(!p.lightbox_open());

    // Closing when nothing is open changes nothing.
    assert!(p.handle(&Input::CloseLightbox).is_empty());
}

#[test]
fn opening_a_lightbox_on_the_current_slide_is_a_warning() {
    use coursecraft_course::ObjectKind;

    let mut course = lightbox_course();
    {
        let slide = course.slide_mut("s-base").expect("base");
        // Keep the object a real button so the click reaches the trigger.
        slide.objects.push(coursecraft_course::Object {
            former_group: None,
            place: None,
            phone: None,
            button_set: None,
            id: "btn-self".into(),
            name: "Self".into(),
            kind: ObjectKind::Button {
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                icon: None,
                label: "Self".into(),
                fill: coursecraft_course::Color("#2F6FEB".into()),
                fill_style: None,
                style: None,
                outline: None,
            },
            frame: coursecraft_course::Rect {
                x: 10.0,
                y: 120.0,
                w: 100.0,
                h: 40.0,
            },
            timing: coursecraft_course::Timing::default(),
            entrance: None,
            exit: None,
            motion_paths: Vec::new(),
            emphasis: Vec::new(),
            states: Vec::new(),
            initial_state: "normal".into(),
            state_transition_ms: 0,
            focus_order: None,
            decorative: false,
            description: None,
            group: None,
            panel: None,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            opacity: 1.0,
            shadow: None,
            backdrop: None,
            glow: None,
            drag: None,
            locked: false,
            editor_hidden: false,
            placeholder: None,
            stretch: false,
        });
        slide.triggers.push(Trigger {
            action: Action::LightboxSlide {
                slide: "s-base".into(),
            },
            when: Event::Click {
                object: "btn-self".into(),
            },
            condition: None,
            disabled: false,
        });
    }
    let mut p = Player::new_unvalidated(&course);
    p.handle(&Input::Start);
    let effects = p.handle(&click("btn-self"));
    assert!(warned(&effects));
    assert!(!p.lightbox_open());
}

fn keys_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "keys",
            "title": "Keys",
            "variables": [
                { "name": "global", "value": 0.0 },
                { "name": "object", "value": 0.0 },
                { "name": "wrong", "value": 0.0 },
                { "name": "control", "value": 0.0 },
                { "name": "box", "value": 0.0 },
                { "name": "text", "value": "" }
            ],
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [
                    {
                        "id": "s1",
                        "title": "One",
                        "objects": [
                            { "id": "open", "kind": { "type": "button", "label": "Open" },
                              "frame": { "x": 10.0, "y": 10.0, "w": 120.0, "h": 40.0 } },
                            { "id": "text", "kind": { "type": "text_entry", "variable": "text" },
                              "frame": { "x": 10.0, "y": 70.0, "w": 200.0, "h": 40.0 } },
                            { "id": "slider", "kind": { "type": "slider", "variable": "global", "min": 0.0, "max": 10.0 },
                              "frame": { "x": 10.0, "y": 130.0, "w": 200.0, "h": 30.0 } },
                            { "id": "other", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                              "frame": { "x": 300.0, "y": 10.0, "w": 80.0, "h": 80.0 } }
                        ],
                        "triggers": [
                            { "action": { "action": "set_variable", "variable": "global", "value": 1 },
                              "when": { "event": "key_pressed", "key": "a" } },
                            { "action": { "action": "set_variable", "variable": "object", "value": 1 },
                              "when": { "event": "key_pressed", "key": "a", "object": "open" } },
                            { "action": { "action": "set_variable", "variable": "wrong", "value": 1 },
                              "when": { "event": "key_pressed", "key": "a", "object": "other" } },
                            { "action": { "action": "set_variable", "variable": "control", "value": 1 },
                              "when": { "event": "key_pressed", "key": "arrow_up" } },
                            { "action": { "action": "lightbox_slide", "slide": "s2" },
                              "when": { "event": "click", "object": "open" } }
                        ]
                    },
                    {
                        "id": "s2",
                        "title": "Two",
                        "objects": [],
                        "triggers": [
                            { "action": { "action": "set_variable", "variable": "box", "value": 1 },
                              "when": { "event": "key_pressed", "key": "a" } }
                        ]
                    }
                ]
            }]
        })
        .to_string(),
    )
    .expect("valid key course")
}

#[test]
fn key_pressed_fires_globally_and_for_the_focused_object_only() {
    let c = keys_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    p.handle(&Input::FocusChanged { object: None });
    p.handle(&Input::KeyPressed { key: "a".into() });
    assert_eq!(p.variable("global"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("object"), Some(&Value::Number(0.0)));
    assert_eq!(p.variable("wrong"), Some(&Value::Number(0.0)));

    // Focused object: both the global trigger and that object's trigger fire.
    p.handle(&Input::FocusChanged {
        object: Some("open".into()),
    });
    p.handle(&Input::KeyPressed { key: "a".into() });
    assert_eq!(p.variable("global"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("object"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("wrong"), Some(&Value::Number(0.0)));

    // A different object's scoped trigger does not fire.
    p.handle(&Input::FocusChanged {
        object: Some("other".into()),
    });
    p.handle(&Input::KeyPressed { key: "a".into() });
    assert_eq!(p.variable("wrong"), Some(&Value::Number(1.0)));
}

#[test]
fn key_pressed_is_suppressed_while_typing_and_when_a_control_uses_it() {
    let c = keys_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    p.handle(&Input::FocusChanged {
        object: Some("text".into()),
    });
    p.handle(&Input::KeyPressed { key: "a".into() });
    assert_eq!(
        p.variable("global"),
        Some(&Value::Number(0.0)),
        "typing must not fire key triggers"
    );

    // A slider owns the arrow keys.
    p.handle(&Input::FocusChanged {
        object: Some("slider".into()),
    });
    p.handle(&Input::KeyPressed {
        key: "arrow_up".into(),
    });
    assert_eq!(p.variable("control"), Some(&Value::Number(0.0)));

    // A button does not own the arrows, so the trigger still fires.
    p.handle(&Input::FocusChanged {
        object: Some("open".into()),
    });
    p.handle(&Input::KeyPressed {
        key: "arrow_up".into(),
    });
    assert_eq!(p.variable("control"), Some(&Value::Number(1.0)));

    // Space on a focused button is the button, not a key trigger.
    p.handle(&Input::KeyPressed {
        key: "space".into(),
    });
    assert_eq!(p.variable("global"), Some(&Value::Number(0.0)));
}

#[test]
fn only_the_lightbox_slide_triggers_hear_keys_while_it_is_open() {
    let c = keys_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::FocusChanged { object: None });
    p.handle(&Input::KeyPressed { key: "a".into() });
    assert_eq!(p.variable("global"), Some(&Value::Number(1.0)));

    let effects = p.handle(&click("open"));
    assert!(has(
        &effects,
        &Effect::LightboxOpened { slide: "s2".into() }
    ));
    p.handle(&Input::KeyPressed { key: "a".into() });
    assert_eq!(
        p.variable("global"),
        Some(&Value::Number(1.0)),
        "the base slide must not hear the key"
    );
    assert_eq!(p.variable("box"), Some(&Value::Number(1.0)));
}

fn draggable_course(snap: bool, return_on_miss: bool) -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "drag-objects",
            "title": "Draggable",
            "variables": [
                { "name": "hit", "value": 0.0 },
                { "name": "merged", "value": 0.0 },
                { "name": "split", "value": 0.0 }
            ],
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [
                    {
                        "id": "s1",
                        "title": "One",
                        "objects": [
                            { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                              "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
                              "drag": { "targets": ["bin"], "snap": snap, "return_on_miss": return_on_miss } },
                            { "id": "bin", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                              "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 } }
                        ],
                        "triggers": [
                            { "action": { "action": "set_variable", "variable": "hit", "value": 1 },
                              "when": { "event": "dropped_on", "object": "card", "target": "bin" } },
                            { "action": { "action": "set_variable", "variable": "merged", "value": 1 },
                              "when": { "event": "objects_intersect", "a": "card", "b": "bin" } },
                            { "action": { "action": "set_variable", "variable": "split", "value": 1 },
                              "when": { "event": "objects_stop_intersecting", "a": "card", "b": "bin" } }
                        ]
                    },
                    { "id": "s2", "title": "Two", "objects": [] }
                ]
            }]
        })
        .to_string(),
    )
    .expect("valid draggable course")
}

fn object_moves(effects: &[Effect]) -> Vec<(String, (f32, f32))> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::ObjectMoved { object, offset } => Some((object.clone(), *offset)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_drop_hit_snaps_or_stays_and_fires_dropped_on() {
    let c = draggable_course(true, true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let effects = p.handle(&Input::ObjectDropped {
        object: "card".into(),
        x: 210.0,
        y: 10.0,
    });
    assert_eq!(object_moves(&effects), vec![("card".into(), (220.0, 20.0))]);
    assert!(has(
        &effects,
        &Effect::ObjectDropped {
            object: "card".into(),
            target: "bin".into()
        }
    ));
    assert_eq!(p.object_position("card"), (220.0, 20.0));
    assert_eq!(p.variable("hit"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("merged"), Some(&Value::Number(1.0)));

    let free = draggable_course(false, true);
    let mut p = Player::new(&free).expect("player");
    p.handle(&Input::Start);
    let effects = p.handle(&Input::ObjectDropped {
        object: "card".into(),
        x: 210.0,
        y: 10.0,
    });
    assert_eq!(object_moves(&effects), vec![("card".into(), (210.0, 10.0))]);
    assert_eq!(p.object_position("card"), (210.0, 10.0));
}

#[test]
fn a_drop_miss_returns_or_stays_and_never_fires_dropped_on() {
    let c = draggable_course(true, true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let effects = p.handle(&Input::ObjectDropped {
        object: "card".into(),
        x: 500.0,
        y: 400.0,
    });
    assert_eq!(object_moves(&effects), vec![("card".into(), (0.0, 0.0))]);
    assert_eq!(p.object_position("card"), (0.0, 0.0));
    assert_eq!(p.variable("hit"), Some(&Value::Number(0.0)));

    // A miss after a successful drop returns to that earlier position.
    p.handle(&Input::ObjectDropped {
        object: "card".into(),
        x: 210.0,
        y: 10.0,
    });
    assert_eq!(p.object_position("card"), (220.0, 20.0));
    let effects = p.handle(&Input::ObjectDropped {
        object: "card".into(),
        x: 500.0,
        y: 400.0,
    });
    assert_eq!(object_moves(&effects), vec![("card".into(), (220.0, 20.0))]);
    assert_eq!(p.object_position("card"), (220.0, 20.0));

    let stay = draggable_course(true, false);
    let mut p = Player::new(&stay).expect("player");
    p.handle(&Input::Start);
    let effects = p.handle(&Input::ObjectDropped {
        object: "card".into(),
        x: 500.0,
        y: 400.0,
    });
    assert_eq!(
        object_moves(&effects),
        vec![("card".into(), (500.0, 400.0))]
    );
    assert_eq!(p.object_position("card"), (500.0, 400.0));
    assert_eq!(p.variable("hit"), Some(&Value::Number(0.0)));
    let effects = p.handle(&Input::ObjectDropped {
        object: "card".into(),
        x: 500.0,
        y: 400.0,
    });
    assert!(has(
        &effects,
        &Effect::ObjectMoved {
            object: "card".into(),
            offset: (500.0, 400.0)
        }
    ));
    assert_eq!(p.variable("split"), Some(&Value::Number(0.0)));
}

#[test]
fn drag_positions_reset_on_slide_entry_and_are_not_in_suspend_data() {
    let c = draggable_course(true, true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::ObjectDropped {
        object: "card".into(),
        x: 210.0,
        y: 10.0,
    });
    assert_eq!(p.object_position("card"), (220.0, 20.0));
    let encoded = encode_suspend(&c, p.state());
    let restored = decode_suspend(&c, &encoded).expect("decode");
    assert!(restored.object_positions.is_empty());
    assert!(restored.intersecting_pairs.is_empty());

    p.handle(&Input::GoTo { slide: "s2".into() });
    p.handle(&Input::GoTo { slide: "s1".into() });
    assert_eq!(p.object_position("card"), (0.0, 0.0));
}

#[test]
fn intersections_fire_once_per_transition_and_start_overlapping() {
    let c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "intersections",
            "title": "Intersections",
            "variables": [
                { "name": "started", "value": 0.0 },
                { "name": "stopped", "value": 0.0 }
            ],
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "objects": [
                        { "id": "a", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                          "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
                        { "id": "b", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                          "frame": { "x": 20.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
                        { "id": "hidden", "kind": { "type": "shape", "shape": "rectangle", "fill": "#556677" },
                          "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
                          "initial_state": "hidden" }
                    ],
                    "triggers": [
                        { "action": { "action": "set_variable", "variable": "started", "value": 1 },
                          "when": { "event": "objects_intersect", "a": "a", "b": "b" } },
                        { "action": { "action": "set_variable", "variable": "started", "value": 9 },
                          "when": { "event": "objects_intersect", "a": "a", "b": "hidden" } },
                        { "action": { "action": "set_variable", "variable": "stopped", "value": 1 },
                          "when": { "event": "objects_stop_intersecting", "a": "a", "b": "b" } }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid intersection course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.variable("started"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("stopped"), Some(&Value::Number(0.0)));

    // Hidden objects never intersect, even when their frames overlap.
    p.handle(&Input::Tick { ms: 100 });
    p.handle(&Input::Tick { ms: 100 });
    assert_eq!(
        p.variable("started"),
        Some(&Value::Number(1.0)),
        "a pair fires once, not every frame"
    );
}

#[test]
fn intersections_track_motion_paths_and_drag_positions() {
    let c = draggable_course(true, false);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    // Drop on the bin, then drag away: intersect and stop-intersect both fire.
    p.handle(&Input::ObjectDropped {
        object: "card".into(),
        x: 210.0,
        y: 10.0,
    });
    assert_eq!(p.variable("merged"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("split"), Some(&Value::Number(0.0)));
    p.handle(&Input::ObjectDropped {
        object: "card".into(),
        x: 500.0,
        y: 400.0,
    });
    assert_eq!(p.variable("split"), Some(&Value::Number(1.0)));

    // Motion path: a mover starts overlapping and moves away.
    let c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "motion-intersections",            "title": "Motion Intersections",
            "variables": [{ "name": "stopped", "value": 0.0 }],
            "scenes": [{
                "id": "sc",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "objects": [
                        { "id": "mover", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                          "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
                          "motion_paths": [{ "id": "p", "points": [{ "x": 0.0, "y": 0.0 }, { "x": 300.0, "y": 0.0 }],
                                             "duration_ms": 1000, "easing": "linear", "relative": true }] },
                        { "id": "target", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                          "frame": { "x": 20.0, "y": 0.0, "w": 40.0, "h": 40.0 } }
                    ],
                    "triggers": [
                        { "action": { "action": "set_variable", "variable": "stopped", "value": 1 },
                          "when": { "event": "objects_stop_intersecting", "a": "mover", "b": "target" } },
                        { "action": { "action": "move_on_path", "object": "mover", "path": "p" },
                          "when": { "event": "timeline_starts" } }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid motion course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 500 });
    assert_eq!(p.variable("stopped"), Some(&Value::Number(1.0)));
    p.handle(&Input::Tick { ms: 500 });
    assert_eq!(p.variable("stopped"), Some(&Value::Number(1.0)));
}

fn timer_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "timer-test",
        "title": "Timer Test",
        "variables": [
            { "name": "ended_count", "value": 0 },
            { "name": "seconds_seen", "value": 0 },
            { "name": "low_seen", "value": 0 }
        ],
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [
                {
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 60000,
                    "objects": [
                        { "id": "t1", "kind": { "type": "timer", "duration_ms": 5000 }, "frame": { "x": 0, "y": 0, "w": 200, "h": 60 }, "timing": { "start_ms": 2000 } },
                        { "id": "btn-reset", "kind": { "type": "button", "label": "Reset" }, "frame": { "x": 0, "y": 80, "w": 100, "h": 40 } },
                        { "id": "btn-start", "kind": { "type": "button", "label": "Start" }, "frame": { "x": 120, "y": 80, "w": 100, "h": 40 } },
                        { "id": "btn-pause", "kind": { "type": "button", "label": "Pause" }, "frame": { "x": 240, "y": 80, "w": 100, "h": 40 } },
                        { "id": "btn-open", "kind": { "type": "button", "label": "Open" }, "frame": { "x": 0, "y": 140, "w": 100, "h": 40 } },
                        { "id": "btn-hold", "kind": { "type": "button", "label": "Hold" }, "frame": { "x": 120, "y": 140, "w": 100, "h": 40 } }
                    ],
                    "triggers": [
                        { "action": { "action": "set_variable", "variable": "ended_count", "op": "add", "value": 1 }, "when": { "event": "timer_ends", "timer": "t1" } },
                        { "action": { "action": "set_variable", "variable": "seconds_seen", "op": "add", "value": 1 }, "when": { "event": "variable_changes", "variable": "Timer.t1.Remaining" } },
                        { "action": { "action": "reset_timer", "timer": "t1" }, "when": { "event": "click", "object": "btn-reset" } },
                        { "action": { "action": "start_timer", "timer": "t1" }, "when": { "event": "click", "object": "btn-start" } },
                        { "action": { "action": "pause_timer", "timer": "t1" }, "when": { "event": "click", "object": "btn-pause" } },
                        { "action": { "action": "lightbox_slide", "slide": "s-box" }, "when": { "event": "click", "object": "btn-open" } },
                        { "action": { "action": "show_layer", "layer": "hold" }, "when": { "event": "click", "object": "btn-hold" } }
                    ],
                    "layers": [{
                        "id": "hold",
                        "name": "Hold",
                        "duration_ms": 60000,
                        "pause_base_timeline": true,
                        "objects": [
                            { "id": "hold-btn", "kind": { "type": "button", "label": "Unhold" }, "frame": { "x": 0, "y": 200, "w": 100, "h": 40 } }
                        ],
                        "triggers": [
                            { "action": { "action": "hide_layer" }, "when": { "event": "click", "object": "hold-btn" } }
                        ]
                    }]
                },
                {
                    "id": "s-box",
                    "title": "Box",
                    "duration_ms": 60000,
                    "objects": [
                        { "id": "t-box", "kind": { "type": "timer", "duration_ms": 8000 }, "frame": { "x": 0, "y": 0, "w": 200, "h": 60 } }
                    ]
                }
            ]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid timer course")
}

#[test]
fn timer_autostarts_at_the_objects_start_time_and_counts_down() {
    let c = timer_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.timer_remaining_ms("t1"), Some(5000));
    assert!(!p.timer_running("t1"));
    // Before the object's 2000 ms start the timer holds at full duration.
    let effects = p.handle(&Input::Tick { ms: 1500 });
    assert!(!effects.contains(&Effect::TimerStarted { timer: "t1".into() }));
    assert_eq!(p.timer_remaining_ms("t1"), Some(5000));
    // Crossing the start begins it; only the part of the tick after the
    // start counts (1500 ms of this tick are after 2000).
    let effects = p.handle(&Input::Tick { ms: 2000 });
    assert!(effects.contains(&Effect::TimerStarted { timer: "t1".into() }));
    assert_eq!(p.timer_remaining_ms("t1"), Some(3500));
    assert!(p.timer_running("t1"));
    p.handle(&Input::Tick { ms: 1500 });
    assert_eq!(p.timer_remaining_ms("t1"), Some(2000));
}

#[test]
fn timer_ends_fires_exactly_once_even_across_a_big_step() {
    let c = timer_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    // One step jumps well past zero (start 2000 + 5000 duration).
    let effects = p.handle(&Input::Tick { ms: 30000 });
    assert!(effects.contains(&Effect::TimerEnded { timer: "t1".into() }));
    assert_eq!(p.variable("ended_count"), Some(&Value::Number(1.0)));
    assert_eq!(p.timer_remaining_ms("t1"), Some(0));
    assert!(p.timer_ended("t1"));
    let effects = p.handle(&Input::Tick { ms: 5000 });
    assert!(!effects.contains(&Effect::TimerEnded { timer: "t1".into() }));
    assert_eq!(p.variable("ended_count"), Some(&Value::Number(1.0)));
}

#[test]
fn timer_pauses_with_the_player_and_a_pausing_layer_and_resumes() {
    let c = timer_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 2500 });
    let remaining = p.timer_remaining_ms("t1");
    assert_eq!(remaining, Some(4500));

    // The learner's pause freezes the countdown.
    p.handle(&Input::PlayerPause);
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.timer_remaining_ms("t1"), remaining);
    p.handle(&Input::PlayerResume);
    p.handle(&Input::Tick { ms: 500 });
    assert_eq!(p.timer_remaining_ms("t1"), Some(4000));

    // A layer that pauses the base holds the base timer too.
    p.handle(&click("btn-hold"));
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.timer_remaining_ms("t1"), Some(4000));
    p.handle(&click("hold-btn"));
    p.handle(&Input::Tick { ms: 500 });
    assert_eq!(p.timer_remaining_ms("t1"), Some(3500));
}

#[test]
fn timer_stops_while_a_lightbox_is_open_and_resumes_after() {
    let c = timer_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 2500 });
    let remaining = p.timer_remaining_ms("t1");
    assert_eq!(remaining, Some(4500));

    p.handle(&click("btn-open"));
    assert!(p.lightbox_open());
    // The box slide's own timer runs while the base timer is frozen.
    p.handle(&Input::Tick { ms: 3000 });
    assert_eq!(p.timer_remaining_ms("t-box"), Some(5000));
    p.handle(&Input::CloseLightbox);
    // The base timer is exactly where it was when the box opened.
    assert_eq!(p.timer_remaining_ms("t1"), remaining);
    p.handle(&Input::Tick { ms: 500 });
    assert_eq!(p.timer_remaining_ms("t1"), Some(4000));
}

#[test]
fn timer_reset_restarts_and_start_on_an_ended_timer_does_nothing() {
    let c = timer_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 30000 });
    assert!(p.timer_ended("t1"));
    // start_timer on an ended timer: no effect, still ended.
    let effects = p.handle(&click("btn-start"));
    assert!(!effects.contains(&Effect::TimerStarted { timer: "t1".into() }));
    assert!(p.timer_ended("t1"));

    let effects = p.handle(&click("btn-reset"));
    assert!(effects.contains(&Effect::TimerReset { timer: "t1".into() }));
    assert_eq!(p.timer_remaining_ms("t1"), Some(5000));
    assert!(!p.timer_running("t1"));
    assert!(!p.timer_ended("t1"));
    // A reset timer stays stopped until start_timer.
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.timer_remaining_ms("t1"), Some(5000));
    let effects = p.handle(&click("btn-start"));
    assert!(effects.contains(&Effect::TimerStarted { timer: "t1".into() }));
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.timer_remaining_ms("t1"), Some(4000));

    // Pause and resume through the actions.
    let effects = p.handle(&click("btn-pause"));
    assert!(effects.contains(&Effect::TimerPaused { timer: "t1".into() }));
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.timer_remaining_ms("t1"), Some(4000));
    p.handle(&click("btn-start"));
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.timer_remaining_ms("t1"), Some(3000));
}

#[test]
fn timer_resets_on_slide_entry_and_is_not_in_suspend_data() {
    let c = timer_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 4000 });
    assert_eq!(p.timer_remaining_ms("t1"), Some(3000));
    let encoded = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &encoded).expect("decode");
    assert!(decoded.timers.is_empty());
    // Re-entering the slide (jump to the box and back via start slide reset)
    // restores full duration: leave through the lightbox round trip and check
    // the saved base timer was kept, then jump away and back.
    p.handle(&Input::GoTo {
        slide: "s-box".into(),
    });
    p.handle(&Input::GoTo { slide: "s1".into() });
    assert_eq!(p.timer_remaining_ms("t1"), Some(5000));
    assert!(!p.timer_running("t1"));
}

#[test]
fn timer_remaining_variable_works_in_text_and_conditions_once_per_second() {
    let c = timer_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    // Full duration, rounded up to whole seconds.
    assert_eq!(p.value("Timer.t1.Remaining"), Some(Value::Number(5.0)));
    assert_eq!(p.display_text("left: %Timer.t1.Remaining%s"), "left: 5s");
    // Unknown timer ids do not resolve.
    assert_eq!(p.value("Timer.nope.Remaining"), None);

    // The variable_changes trigger fires once per whole-second change, not
    // per tick: five 200 ms ticks cross two whole seconds (5->4 at 1 ms of
    // remaining loss... tick 1: 200 ms lost, still 5s; tick 5: 1000 ms lost -> 4s).
    assert_eq!(p.variable("seconds_seen"), Some(&Value::Number(0.0)));
    for _ in 0..4 {
        p.handle(&Input::Tick { ms: 200 });
    }
    p.handle(&Input::Tick { ms: 100 });
    assert_eq!(p.timer_remaining_ms("t1"), Some(5000));
    // Autostart has not begun yet (clock 900 < 2000), so no change fired.
    assert_eq!(p.variable("seconds_seen"), Some(&Value::Number(0.0)));
    p.handle(&Input::Tick { ms: 2000 });
    // Clock now 2900: autostart at 2000, 900 ms counted -> remaining 4100,
    // whole seconds 5 -> 5? 4100 ms ceil = 5. No whole-second change yet.
    assert_eq!(p.timer_remaining_ms("t1"), Some(4100));
    assert_eq!(p.variable("seconds_seen"), Some(&Value::Number(0.0)));
    p.handle(&Input::Tick { ms: 200 });
    // 3900 ms -> 4 whole seconds: exactly one change event.
    assert_eq!(p.variable("seconds_seen"), Some(&Value::Number(1.0)));
    p.handle(&Input::Tick { ms: 100 });
    assert_eq!(p.variable("seconds_seen"), Some(&Value::Number(1.0)));
    assert_eq!(p.value("Timer.t1.Remaining"), Some(Value::Number(4.0)));
}

#[test]
fn timer_remaining_variable_rejects_writes() {
    let c = timer_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let effects = p.handle(&Input::SetVariable {
        variable: "Timer.t1.Remaining".into(),
        value: Value::Number(1.0),
    });
    assert!(warned(&effects));
    assert_eq!(
        p.value("Timer.t1.Remaining"),
        Some(Value::Number(5.0)),
        "a write attempt must not change the remaining value"
    );
}

fn cue_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "cue-test",
        "title": "Cue Test",
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "vid",
                            "kind": {
                                "type": "video",
                                "src": "clip.mp4",
                                "autoplay": true,
                                "cues": [
                                    { "id": "c1", "at_ms": 1000, "name": "One" },
                                    { "id": "c2", "at_ms": 2000, "name": "Two" },
                                    { "id": "c3", "at_ms": 3000, "name": "Three" }
                                ]
                            },
                            "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                        },
                        {
                            "id": "play",
                            "kind": { "type": "button", "label": "Play" },
                            "frame": { "x": 0.0, "y": 200.0, "w": 100.0, "h": 40.0 }
                        }
                    ],
                    "triggers": [{
                        "when": { "event": "click", "object": "play" },
                        "action": { "action": "play_media", "object": "vid" }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": []
                }
            ]
        }]
    });
    Course::from_json(&json.to_string()).unwrap()
}

fn pause_cue_course(layer_on_cue: bool) -> Course {
    let cue_trigger = if layer_on_cue {
        serde_json::json!([{
            "when": { "event": "cue_reached", "object": "vid", "cue": "c1" },
            "action": { "action": "show_layer", "layer": "l1" }
        }])
    } else {
        serde_json::json!([])
    };
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "cue-pause-test",
        "title": "Cue Pause Test",
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "vid",
                        "kind": {
                            "type": "video",
                            "src": "clip.mp4",
                            "autoplay": true,
                            "cues": [
                                { "id": "c1", "at_ms": 1000, "name": "Pause here", "pause": true },
                                { "id": "c2", "at_ms": 2000, "name": "Later" }
                            ]
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                    },
                    {
                        "id": "play",
                        "kind": { "type": "button", "label": "Play" },
                        "frame": { "x": 0.0, "y": 200.0, "w": 100.0, "h": 40.0 }
                    }
                ],
                "layers": [{
                    "id": "l1",
                    "name": "Question",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "continue",
                        "kind": { "type": "button", "label": "Continue" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 40.0 }
                    }],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "continue" },
                            "action": { "action": "hide_layer", "layer": null }
                        },
                        {
                            "when": { "event": "click", "object": "continue" },
                            "action": { "action": "play_media", "object": "vid" }
                        }
                    ]
                }],
                "triggers": cue_trigger
            }]
        }]
    });
    let mut course = Course::from_json(&json.to_string()).unwrap();
    course.scenes[0].slides[0].triggers.push(Trigger {
        action: Action::PlayMedia {
            object: "vid".into(),
        },
        when: Event::Click {
            object: "play".into(),
        },
        condition: None,
        disabled: false,
    });
    course
}

fn cue_effects(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::CueReached { object, cue } if object == "vid" => Some(cue.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn cue_fires_once_per_crossing_and_several_in_one_report_in_order() {
    let c = cue_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(p.is_media_playing("vid"));

    assert!(
        cue_effects(&p.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms: 500.0,
            duration_ms: None,
            since_ms: None,
        }))
        .is_empty()
    );

    let fx = p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 2500.0,
        duration_ms: None,
        since_ms: None,
    });
    assert_eq!(cue_effects(&fx), vec!["c1".to_owned(), "c2".to_owned()]);
    assert!(has(
        &fx,
        &Effect::CueReached {
            object: "vid".into(),
            cue: "c1".into()
        }
    ));

    // Crossing the same cues again does not repeat them.
    assert!(
        cue_effects(&p.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms: 2600.0,
            duration_ms: None,
            since_ms: None,
        }))
        .is_empty()
    );
    assert_eq!(
        cue_effects(&p.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms: 3100.0,
            duration_ms: None,
            since_ms: None,
        })),
        vec!["c3".to_owned()]
    );
}

#[test]
fn forward_seek_skips_cues_and_backward_seek_rearms_them() {
    let c = cue_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    let fx = p.handle(&Input::PlayerSeek { ms: 3000 });
    assert!(cue_effects(&fx).is_empty(), "{fx:?}");
    assert!(
        cue_effects(&p.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms: 3100.0,
            duration_ms: None,
            since_ms: None,
        }))
        .is_empty()
    );

    assert!(cue_effects(&p.handle(&Input::PlayerSeek { ms: 500 })).is_empty());
    assert_eq!(
        cue_effects(&p.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms: 1500.0,
            duration_ms: None,
            since_ms: None,
        })),
        vec!["c1".to_owned()]
    );
}

#[test]
fn replaying_the_slide_rearms_every_cue() {
    let c = cue_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(
        cue_effects(&p.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms: 1500.0,
            duration_ms: None,
            since_ms: None,
        })),
        vec!["c1".to_owned()]
    );
    p.handle(&Input::GoTo { slide: "s2".into() });
    p.handle(&Input::GoTo { slide: "s1".into() });
    assert_eq!(
        cue_effects(&p.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms: 1500.0,
            duration_ms: None,
            since_ms: None,
        })),
        vec!["c1".to_owned()],
        "a fresh visit re-arms all cues"
    );
}

#[test]
fn a_pausing_cue_holds_the_video_and_play_media_resumes_without_refiring() {
    let c = pause_cue_course(false);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    let fx = p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 1500.0,
        duration_ms: None,
        since_ms: None,
    });
    assert_eq!(cue_effects(&fx), vec!["c1".to_owned()]);
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::PausedAtCue));
    assert!(has(&fx, &seek_effect("vid", 1000)));
    assert!(has(&fx, &media_effect("vid", MediaOp::Pause)));

    let fx = p.handle(&click("play"));
    assert!(has(&fx, &seek_effect("vid", 1000)));
    assert!(has(&fx, &media_effect("vid", MediaOp::Play)));
    assert!(cue_effects(&fx).is_empty(), "the held cue must not re-fire");
    assert!(p.is_media_playing("vid"));

    assert!(
        cue_effects(&p.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms: 1010.0,
            duration_ms: None,
            since_ms: None,
        }))
        .is_empty()
    );
    assert_eq!(
        cue_effects(&p.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms: 2100.0,
            duration_ms: None,
            since_ms: None,
        })),
        vec!["c2".to_owned()]
    );
}

#[test]
fn the_learners_play_control_resumes_a_cue_hold_unless_the_layer_has_control() {
    // No cue layer: the learner's play resumes the video.
    let c = pause_cue_course(false);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 1500.0,
        duration_ms: None,
        since_ms: None,
    });
    let fx = p.handle(&Input::PlayerResume);
    assert!(has(&fx, &media_effect("vid", MediaOp::Play)));
    assert!(p.is_media_playing("vid"));

    // The cue's layer is open: the learner's play is ignored, then Continue
    // hides the layer and resumes the video.
    let c = pause_cue_course(true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 1500.0,
        duration_ms: None,
        since_ms: None,
    });
    assert_eq!(p.state().visible_layers, vec!["l1".to_owned()]);
    let fx = p.handle(&Input::PlayerResume);
    assert!(
        !fx.iter().any(|e| matches!(
            e,
            Effect::Media {
                op: MediaOp::Play,
                ..
            }
        )),
        "{fx:?}"
    );
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::PausedAtCue));

    let fx = p.handle(&click("continue"));
    assert_eq!(p.state().visible_layers, Vec::<String>::new());
    assert!(has(&fx, &media_effect("vid", MediaOp::Play)));
    assert!(p.is_media_playing("vid"));
}

#[test]
fn cue_progress_is_not_in_suspend_data_and_resume_keeps_the_same_pass() {
    let c = cue_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 1500.0,
        duration_ms: None,
        since_ms: None,
    });

    // Saving the same session keeps cue progress in PlayerState, so the same
    // cue does not fire again.
    let state = p.state().clone();
    assert_eq!(
        state.cue_progress.get("vid").map(|p| p.fired.len()),
        Some(1)
    );
    let mut resumed = Player::resume(&c, state).expect("resume");
    assert!(
        cue_effects(&resumed.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms: 1600.0,
            duration_ms: None,
            since_ms: None,
        }))
        .is_empty()
    );

    // Suspend data does not carry cue progress: a relaunch starts a fresh pass
    // from the saved slide.
    let suspend = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &suspend).expect("decode");
    assert!(decoded.cue_progress.is_empty());
    assert!(decoded.cue_held.is_empty());
    let mut relaunched = Player::resume(&c, decoded).expect("relaunch");
    relaunched.handle(&Input::Start);
    assert_eq!(
        cue_effects(&relaunched.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms: 1500.0,
            duration_ms: None,
            since_ms: None,
        })),
        vec!["c1".to_owned()],
        "cues after the saved position are armed again"
    );
}

#[test]
fn preview_and_web_style_time_reports_produce_the_same_effects() {
    let c = cue_course();
    let mut web = Player::new(&c).expect("web");
    let mut preview = Player::new(&c).expect("preview");
    web.handle(&Input::Start);
    preview.handle(&Input::Start);
    for at_ms in [250.0, 1250.0, 2250.0, 3100.0] {
        let input = Input::MediaTime {
            object: "vid".into(),
            at_ms,
            duration_ms: None,
            since_ms: None,
        };
        assert_eq!(web.handle(&input), preview.handle(&input));
    }
}

#[test]
fn media_time_on_a_non_video_warns_and_changes_nothing() {
    let c = cue_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::MediaTime {
        object: "play".into(),
        at_ms: 1000.0,
        duration_ms: None,
        since_ms: None,
    });
    assert!(warned(&fx));
    assert!(cue_effects(&fx).is_empty());
    let fx = p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: f64::NAN,
        duration_ms: None,
        since_ms: None,
    });
    assert!(warned(&fx));
}

#[test]
fn per_answer_scoring_awards_chosen_choice_points() {
    let c = quiz_with(serde_json::json!({
        "kind": "multiple_choice",
        "prompt": "Pick one.",
        "choices": [
            { "id": "a", "text": "A", "correct": true, "points": 3 },
            { "id": "b", "text": "B", "correct": false, "points": 5 }
        ],
        "scoring": "per_answer",
        "points": 7,
        "attempts": 2
    }));
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    submit(&mut p);
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(3));

    let c = quiz_with(serde_json::json!({
        "kind": "multiple_response",
        "prompt": "Pick.",
        "choices": [
            { "id": "a", "text": "A", "correct": true, "points": 2 },
            { "id": "b", "text": "B", "correct": true, "points": 3 },
            { "id": "c", "text": "C", "correct": false, "points": -1 }
        ],
        "scoring": "per_answer",
        "points": 10,
        "attempts": 2
    }));
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&Input::SelectChoice { choice: "b".into() });
    submit(&mut p);
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(5));

    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&Input::SelectChoice { choice: "c".into() });
    submit(&mut p);
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(1));

    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "c".into() });
    submit(&mut p);
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(0));
}

#[test]
fn partial_scoring_awards_fraction() {
    let c = quiz_with(serde_json::json!({
        "kind": "multiple_response",
        "prompt": "Pick.",
        "choices": [
            { "id": "a", "text": "A", "correct": true },
            { "id": "b", "text": "B", "correct": true }
        ],
        "scoring": "partial",
        "points": 10,
        "attempts": 2
    }));
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    let fx = submit(&mut p);
    assert_eq!(answered(&fx), Some((false, Some(1))));
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(5));

    let mut c = sequence_course(&["a", "b", "c"]);
    c.slide_mut("s-quiz")
        .unwrap()
        .question
        .as_mut()
        .unwrap()
        .scoring = coursecraft_course::Scoring::Partial;
    c.slide_mut("s-quiz")
        .unwrap()
        .question
        .as_mut()
        .unwrap()
        .points = 10;
    let mut p = open_quiz(&c);
    let target = vec!["a".to_owned(), "c".to_owned(), "b".to_owned()];
    for i in 0..target.len() {
        if p.sequence_order().get(i) == target.get(i) {
            continue;
        }
        let Some(id) = target.get(i).cloned() else {
            continue;
        };
        p.handle(&Input::SequenceMoved { choice: id, to: i });
    }
    assert_eq!(p.sequence_order(), target.as_slice());
    let fx = submit(&mut p);
    assert_eq!(answered(&fx), Some((false, Some(1))));
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(3));

    let mut c = matching_course();
    c.slide_mut("s-quiz")
        .unwrap()
        .question
        .as_mut()
        .unwrap()
        .scoring = coursecraft_course::Scoring::Partial;
    c.slide_mut("s-quiz")
        .unwrap()
        .question
        .as_mut()
        .unwrap()
        .points = 10;
    let mut p = open_quiz(&c);
    p.handle(&Input::MatchSelected {
        left: "p1".into(),
        right: Some("p1".into()),
    });
    p.handle(&Input::MatchSelected {
        left: "p2".into(),
        right: Some("p1".into()),
    });
    let fx = submit(&mut p);
    assert_eq!(answered(&fx), Some((false, Some(1))));
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(5));

    let mut c = hotspot_course(
        2,
        serde_json::json!([rect_region("good", 100.0, 100.0, 100.0, 100.0, true)]),
    );
    c.slide_mut("s-quiz")
        .unwrap()
        .question
        .as_mut()
        .unwrap()
        .scoring = coursecraft_course::Scoring::Partial;
    c.slide_mut("s-quiz")
        .unwrap()
        .question
        .as_mut()
        .unwrap()
        .points = 10;
    // The old per-marker partial formula: markers inside a correct region over markers.
    hotspot_question(&mut c).require_all_regions = false;
    let mut p = open_quiz(&c);
    p.handle(&Input::HotspotClicked { x: 120.0, y: 120.0 });
    p.handle(&Input::HotspotClicked { x: 10.0, y: 10.0 });
    let fx = submit(&mut p);
    assert_eq!(answered(&fx), Some((false, Some(1))));
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(5));

    let mut c = drag_course(serde_json::json!({
        "scoring": "partial",
        "one_per_target": false
    }));
    c.slide_mut("s-quiz")
        .unwrap()
        .question
        .as_mut()
        .unwrap()
        .points = 10;
    let mut p = open_quiz(&c);
    p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    p.handle(&Input::DragDropped {
        item: "chip".into(),
        target: Some("box".into()),
        x: 0.0,
        y: 0.0,
    });
    let fx = submit(&mut p);
    assert_eq!(answered(&fx), Some((false, Some(1))));
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(5));
}

#[test]
fn partial_scoring_full_credit_when_correct() {
    let c = quiz_with(serde_json::json!({
        "kind": "multiple_response",
        "prompt": "Pick.",
        "choices": [
            { "id": "a", "text": "A", "correct": true },
            { "id": "b", "text": "B", "correct": true }
        ],
        "scoring": "partial",
        "points": 10,
        "attempts": 2
    }));
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&Input::SelectChoice { choice: "b".into() });
    let fx = submit(&mut p);
    assert_eq!(answered(&fx), Some((true, Some(1))));
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(10));
}

#[test]
fn all_or_nothing_scoring_behaves_as_before() {
    let c = true_false_course();
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice {
        choice: "false".into(),
    });
    submit(&mut p);
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(0));
    assert_eq!(
        p.state().answers.get("s-quiz").map(|a| a.correct),
        Some(false)
    );

    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice {
        choice: "true".into(),
    });
    submit(&mut p);
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(10));
    assert_eq!(
        p.state().answers.get("s-quiz").map(|a| a.correct),
        Some(true)
    );
}

#[test]
fn submit_results_uses_max_points() {
    let c = quiz_with(serde_json::json!({
        "kind": "multiple_response",
        "prompt": "Pick.",
        "choices": [
            { "id": "a", "text": "A", "correct": true, "points": 2 },
            { "id": "b", "text": "B", "correct": true, "points": 3 }
        ],
        "scoring": "per_answer",
        "points": 10,
        "attempts": 1
    }));
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&Input::SelectChoice { choice: "b".into() });
    submit(&mut p);
    let fx = p.handle(&Input::GoTo {
        slide: "s-results".into(),
    });
    assert!(has(
        &fx,
        &Effect::Score {
            raw: 5,
            max: 5,
            percent: 100,
            status: CompletionStatus::Passed
        }
    ));
}

// ---------------------------------------------------------------- survey questions

fn likert_course() -> Course {
    quiz_with(serde_json::json!({
        "kind": "likert",
        "prompt": "How was it?",
        "choices": [
            { "id": "1", "text": "Strongly disagree" },
            { "id": "2", "text": "Neutral" },
            { "id": "3", "text": "Strongly agree" }
        ],
        "points": 10,
        "attempts": 1
    }))
}

fn short_answer_course() -> Course {
    quiz_with(serde_json::json!({
        "kind": "short_answer",
        "prompt": "Anything to add?",
        "choices": [],
        "points": 10,
        "attempts": 1
    }))
}

fn essay_course() -> Course {
    quiz_with(serde_json::json!({
        "kind": "essay",
        "prompt": "Tell us more.",
        "choices": [],
        "points": 10,
        "attempts": 1
    }))
}

#[test]
fn likert_is_single_select_and_grades_with_zero_points() {
    let c = likert_course();
    let mut p = open_quiz(&c);
    assert!(
        p.handle(&click("btn-submit"))
            .contains(&Effect::AnswerRequired),
        "submitting with nothing selected"
    );
    assert!(p.state().answers.is_empty());

    p.handle(&Input::SelectChoice { choice: "1".into() });
    let fx = p.handle(&Input::SelectChoice { choice: "2".into() });
    assert!(has(
        &fx,
        &Effect::ChoiceSelected {
            choice: "1".into(),
            selected: false
        }
    ));
    assert!(has(
        &fx,
        &Effect::ChoiceSelected {
            choice: "2".into(),
            selected: true
        }
    ));
    assert_eq!(
        p.state().selected,
        ["2".to_owned()].into_iter().collect(),
        "previous choice replaced"
    );

    let fx = submit(&mut p);
    assert!(has(
        &fx,
        &Effect::QuestionAnswered {
            slide: "s-quiz".into(),
            correct: true,
            points: 0,
            attempts_left: Some(0)
        }
    ));
    assert_eq!(p.state().answers.get("s-quiz").map(|a| a.points), Some(0));
    assert!(p.question_locked());
    assert!(
        messages(&p.handle(&Input::SelectChoice { choice: "3".into() }))
            .iter()
            .any(|m| m.contains("already answered")),
        "locked question must warn"
    );
}

#[test]
fn short_answer_rejects_blank_and_caps_at_250() {
    let c = short_answer_course();
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered { text: "   ".into() });
    assert!(
        p.handle(&click("btn-submit"))
            .contains(&Effect::AnswerRequired),
        "blank text must not grade"
    );
    assert!(p.state().answers.is_empty());

    p.handle(&Input::TextEntered {
        text: "Hello".into(),
    });
    let fx = submit(&mut p);
    assert!(has(
        &fx,
        &Effect::QuestionAnswered {
            slide: "s-quiz".into(),
            correct: true,
            points: 0,
            attempts_left: Some(0)
        }
    ));

    let c = short_answer_course();
    let mut p = open_quiz(&c);
    let long = "x".repeat(300);
    p.handle(&Input::TextEntered { text: long });
    assert_eq!(p.text_entry().chars().count(), 250);
    assert_eq!(p.text_entry(), "x".repeat(250));
}

#[test]
fn essay_keeps_over_250_but_caps_at_2000() {
    let c = essay_course();
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered {
        text: "y".repeat(500),
    });
    assert_eq!(p.text_entry().chars().count(), 500, "over 250 is kept");

    let c = essay_course();
    let mut p = open_quiz(&c);
    p.handle(&Input::TextEntered {
        text: "z".repeat(3000),
    });
    assert_eq!(p.text_entry().chars().count(), 2000);
    let fx = submit(&mut p);
    assert!(has(
        &fx,
        &Effect::QuestionAnswered {
            slide: "s-quiz".into(),
            correct: true,
            points: 0,
            attempts_left: Some(0)
        }
    ));
}

#[test]
fn text_entered_on_likert_warns_and_changes_nothing() {
    let c = likert_course();
    let mut p = open_quiz(&c);
    let effects = p.handle(&Input::TextEntered { text: "1".into() });
    assert!(warned(&effects));
    assert!(p.text_entry().is_empty());
    assert!(p.state().selected.is_empty());
}

#[test]
fn survey_answers_add_nothing_to_the_score() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "survey-score",
        "title": "Survey score",
        "quiz": { "passing_percent": 80 },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s-graded",
                    "title": "Graded",
                    "duration_ms": 4000,
                    "objects": [
                        { "id": "btn-submit", "kind": { "type": "button", "label": "Submit" },
                          "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 50.0 } }
                    ],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Q?",
                        "choices": [
                            { "id": "a", "text": "A" },
                            { "id": "b", "text": "B", "correct": true }
                        ],
                        "points": 10,
                        "attempts": 1
                    },
                    "triggers": [
                        { "when": { "event": "click", "object": "btn-submit" },
                          "action": { "action": "submit_question" } }
                    ]
                },
                {
                    "id": "s-survey",
                    "title": "Survey",
                    "duration_ms": 4000,
                    "objects": [
                        { "id": "btn-submit", "kind": { "type": "button", "label": "Submit" },
                          "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 50.0 } }
                    ],
                    "question": {
                        "kind": "likert",
                        "prompt": "How was it?",
                        "choices": [
                            { "id": "1", "text": "Bad" },
                            { "id": "2", "text": "Good" }
                        ],
                        "points": 10,
                        "attempts": 1
                    },
                    "triggers": [
                        { "when": { "event": "click", "object": "btn-submit" },
                          "action": { "action": "submit_question" } }
                    ]
                },
                {
                    "id": "s-results",
                    "title": "Results",
                    "duration_ms": 1000,
                    "objects": [],
                    "triggers": [
                        { "when": { "event": "timeline_starts" },
                          "action": { "action": "submit_results" } }
                    ]
                }
            ]
        }]
    });
    let c = Course::from_json(&json.to_string()).unwrap();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    let fx = submit(&mut p);
    assert!(has(
        &fx,
        &Effect::QuestionAnswered {
            slide: "s-graded".into(),
            correct: true,
            points: 10,
            attempts_left: Some(0)
        }
    ));
    p.handle(&Input::GoTo {
        slide: "s-survey".into(),
    });
    p.handle(&Input::SelectChoice { choice: "2".into() });
    let fx = submit(&mut p);
    assert!(has(
        &fx,
        &Effect::QuestionAnswered {
            slide: "s-survey".into(),
            correct: true,
            points: 0,
            attempts_left: Some(0)
        }
    ));
    let fx = p.handle(&Input::GoTo {
        slide: "s-results".into(),
    });
    assert!(
        has(
            &fx,
            &Effect::Score {
                raw: 10,
                max: 10,
                percent: 100,
                status: CompletionStatus::Passed
            }
        ),
        "survey must add nothing to raw or max: {fx:?}"
    );
}

// ---------------------------------------------------------------- question banks and the random draw

#[test]
fn m100_s15d_continue_advances_and_hides_on_last_slide_try_again_only_hides() {
    use coursecraft_course::{QuestionKind, scaffold};
    let make = |course: &Course, id: &str, attempts| {
        let mut slide = scaffold::question_slide(
            &course.theme,
            course.slide_size,
            id.into(),
            QuestionKind::MultipleChoice,
            "Question".into(),
            &|q| q.attempts = attempts,
        )
        .unwrap();
        scaffold::add_try_again_layer(&mut slide, &course.theme, course.slide_size);
        slide
    };
    let answer = |p: &mut Player<'_>, choice: &str, expected: &str| {
        p.handle(&Input::SelectChoice {
            choice: choice.into(),
        });
        p.handle(&Input::Click {
            object: "button1".into(),
        });
        let layer = p.active_dialog_layer().unwrap();
        assert_eq!(layer.name, expected);
        assert!(layer.prevent_base_clicks && layer.pause_base_timeline);
        let button = layer.objects[4].id.clone();
        p.handle(&Input::Click {
            object: "button1".into(),
        });
        assert_eq!(p.active_dialog_layer().unwrap().name, expected);
        p.handle(&Input::Click { object: button });
        assert!(p.state().visible_layers.is_empty());
    };
    for hidden in [false, true] {
        let mut c = nav_course(serde_json::json!({"next_requires":{"kind":"timeline_ends"}}));
        c.scenes[0].slides = vec![make(&c, "s1", 1), make(&c, "s2", 2)];
        if hidden {
            c.scenes[0].slides[0].player = Some(coursecraft_course::SlidePlayerOverrides {
                show_bar: Some(false),
                ..Default::default()
            });
        }
        let mut p = Player::new(&c).unwrap();
        p.handle(&Input::Start);
        assert!(!p.can_next());
        if hidden {
            answer(&mut p, "a", "Correct")
        } else {
            answer(&mut p, "b", "Incorrect")
        }
        assert_eq!(p.current_slide().unwrap().id, "s2");
        answer(&mut p, "b", "Try Again");
        assert_eq!(p.current_slide().unwrap().id, "s2");
        answer(&mut p, "a", "Correct");
        assert_eq!(p.current_slide().unwrap().id, "s2");
    }
    let mut c = course_with_draw(1, 1, "s-draw");
    c.banks[0].slides[0] = make(&c, "bq1", 1);
    let mut p = Player::new(&c).unwrap();
    p.handle(&Input::Start);
    p.handle(&Input::Jump {
        slide: "s-draw".into(),
    });
    answer(&mut p, "a", "Correct");
    assert_eq!(p.current_slide().unwrap().id, "s-results");
}

fn bank_question_slide(id: &str) -> Slide {
    let mut slide = course().slide("s-quiz").expect("quiz slide").clone();
    slide.id = id.to_owned();
    slide.title = id.to_owned();
    slide.draw = None;
    slide
}

fn course_with_draw(bank_size: usize, draw_count: u32, draw_id: &str) -> Course {
    let mut c = course();
    let bank_slides: Vec<Slide> = (1..=bank_size)
        .map(|i| bank_question_slide(&format!("bq{i}")))
        .collect();
    c.banks.push(QuestionBank {
        id: "bank1".into(),
        title: "Bank One".into(),
        slides: bank_slides,
    });
    let draw = c.slide_mut("s-quiz").expect("quiz slide");
    draw.id = draw_id.to_owned();
    draw.title = "Draw".to_owned();
    draw.question = None;
    draw.draw = Some(BankDraw {
        bank: "bank1".into(),
        count: draw_count,
        ..BankDraw::default()
    });
    draw.triggers.clear();
    c
}

fn play_ids(p: &Player<'_>) -> Vec<String> {
    p.play_order().iter().map(|s| s.id.clone()).collect()
}

#[test]
fn draw_of_two_from_five_yields_two_bank_slides_in_place() {
    let c = course_with_draw(5, 2, "s-draw");
    let p = Player::new(&c).expect("player");
    assert_eq!(p.state().draw_seed, 0);
    let ids = play_ids(&p);
    assert_eq!(ids.len(), 5, "play order: {ids:?}");
    assert_eq!(&ids[0..2], ["s-intro", "s-tabs"]);
    assert_eq!(ids[4], "s-results");
    let drawn = &ids[2..4];
    assert_eq!(drawn.len(), 2);
    assert!(drawn.iter().all(|id| id.starts_with("bq")), "{drawn:?}");
    assert!(drawn[0] != drawn[1], "drawn picks must differ: {drawn:?}");
    assert!(!ids.contains(&"s-draw".to_owned()));
}

#[test]
fn same_seed_gives_same_picks_different_seeds_differ() {
    let c = course_with_draw(5, 2, "s-draw");
    let a = Player::with_draw_seed(&c, 7).expect("player");
    let b = Player::with_draw_seed(&c, 7).expect("player");
    assert_eq!(play_ids(&a), play_ids(&b));
    let base = play_ids(&a);
    let mut differs = false;
    for seed in 0..20u32 {
        let p = Player::with_draw_seed(&c, seed).expect("player");
        if play_ids(&p) != base {
            differs = true;
            break;
        }
    }
    assert!(differs, "at least one of 20 seeds must pick differently");
}

#[test]
fn two_draws_from_one_bank_never_overlap_over_50_seeds() {
    let mut c = course_with_draw(5, 2, "s-draw");
    {
        let second = c.slide_mut("s-tabs").expect("tabs slide");
        second.id = "s-draw2".to_owned();
        second.question = None;
        second.draw = Some(BankDraw {
            bank: "bank1".into(),
            count: 2,
            ..BankDraw::default()
        });
        second.triggers.clear();
    }
    for seed in 0..50u32 {
        let p = Player::with_draw_seed(&c, seed).expect("player");
        let ids = play_ids(&p);
        let drawn: Vec<&str> = ids
            .iter()
            .map(String::as_str)
            .filter(|id| id.starts_with("bq"))
            .collect();
        assert_eq!(drawn.len(), 4, "seed {seed} play order: {ids:?}");
        let mut unique = std::collections::BTreeSet::new();
        for id in &drawn {
            unique.insert(*id);
        }
        assert_eq!(unique.len(), 4, "seed {seed} drawn overlap: {drawn:?}");
    }
}

#[test]
fn drawn_questions_follow_a_draw_slide_hidden_from_the_menu() {
    let mut c = course_with_draw(5, 2, "s-draw");
    let p = Player::new(&c).expect("player");
    assert_eq!(p.value("Menu.TotalSlides"), Some(Value::Number(5.0)));
    c.slide_mut("s-draw").expect("draw slide").hide_from_menu = true;
    let p = Player::new(&c).expect("player");
    // Both drawn questions leave the menu with their draw slide; they still play.
    assert_eq!(p.value("Menu.TotalSlides"), Some(Value::Number(3.0)));
    assert_eq!(p.play_order().len(), 5);
}

#[test]
fn total_slides_and_max_count_only_drawn_questions() {
    let c = course_with_draw(5, 2, "s-draw");
    let mut p = Player::new(&c).expect("player");
    assert_eq!(p.value("Course.TotalSlides"), Some(Value::Number(5.0)));
    p.handle(&Input::Start);
    p.handle(&Input::Jump {
        slide: "s-draw".into(),
    });
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("btn-submit"));
    assert_eq!(p.value("Course.ScorePoints"), Some(Value::Number(10.0)));
    // One correct of 2 drawn (max 20): 50%, not 20% of the full bank of 5.
    assert_eq!(p.value("Course.ScorePercent"), Some(Value::Number(50.0)));
    let fx = p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    assert!(
        has(
            &fx,
            &Effect::Score {
                raw: 10,
                max: 20,
                percent: 50,
                status: CompletionStatus::Failed,
            }
        ),
        "score must count only drawn questions: {fx:?}"
    );
}

#[test]
fn jump_to_draw_slide_lands_on_first_question_and_next_runs_through_drawn() {
    let c = course_with_draw(5, 2, "s-draw");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let ids = play_ids(&p);
    assert_eq!(p.slide_position("s-draw"), Some(2));
    assert_eq!(ids[2], p.play_order().get(2).map(|s| s.id.clone()).unwrap());
    let fx = p.handle(&Input::Jump {
        slide: "s-draw".into(),
    });
    assert!(has(&fx, &slide_entered(&ids[2])), "{fx:?}");
    assert_eq!(
        p.current_slide().map(|s| s.id.as_str()),
        Some(ids[2].as_str())
    );
    p.handle(&Input::Next);
    assert_eq!(
        p.current_slide().map(|s| s.id.as_str()),
        Some(ids[3].as_str())
    );
    p.handle(&Input::Next);
    assert_eq!(
        p.current_slide().map(|s| s.id.as_str()),
        Some(ids[4].as_str())
    );
    // A jump to a bank slide that was not drawn warns like a missing slide.
    let undrawn = (1..=5)
        .map(|i| format!("bq{i}"))
        .find(|id| !ids.contains(id))
        .expect("there must be an undrawn bank slide");
    let before = p.current_slide().map(|s| s.id.clone());
    let fx = p.handle(&Input::Jump { slide: undrawn });
    assert!(warned(&fx), "undrawn jump must warn: {fx:?}");
    assert_eq!(p.current_slide().map(|s| s.id.clone()), before);
}

#[test]
fn start_slide_on_draw_starts_at_first_question() {
    let mut c = course_with_draw(5, 2, "s-draw");
    c.start_slide = Some("s-draw".into());
    let mut p = Player::new(&c).expect("player");
    let ids = play_ids(&p);
    assert_eq!(p.state().slide, 2);
    assert_eq!(
        p.current_slide().map(|s| s.id.as_str()),
        Some(ids[2].as_str())
    );
    let fx = p.handle(&Input::Start);
    assert_eq!(fx.first(), Some(&slide_entered(&ids[2])));
    assert_eq!(
        p.current_slide().map(|s| s.id.as_str()),
        Some(ids[2].as_str())
    );
}

#[test]
fn suspend_then_resume_with_nonzero_seed_restores_picks_and_answers() {
    let c = course_with_draw(5, 2, "s-draw");
    let mut p = Player::with_draw_seed(&c, 42).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Jump {
        slide: "s-draw".into(),
    });
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("btn-submit"));
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-results"));
    let picks_before = play_ids(&p);
    let answers_before = p.state().answers.clone();
    assert_eq!(answers_before.len(), 1);
    let encoded = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &encoded).expect("decode failed");
    assert_eq!(decoded.draw_seed, 42);
    assert_eq!(decoded.answers, answers_before);
    let mut resumed = Player::resume(&c, decoded).expect("resume failed");
    assert_eq!(play_ids(&resumed), picks_before);
    assert_eq!(resumed.state().draw_seed, 42);
    assert_eq!(
        resumed.current_slide().map(|s| s.id.as_str()),
        Some("s-results")
    );
    assert_eq!(resumed.state().answers, answers_before);
    let fx = resumed.handle(&Input::Start);
    assert_eq!(fx.first(), Some(&slide_entered("s-results")));
}

#[test]
fn course_without_banks_produces_same_suspend_string_as_before() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&click("btn-start"));
    p.handle(&click("tab1"));
    let mut state = p.state().clone();
    // Legacy cc1 saves (still read): a course without banks wrote no seed.
    state.draw_seed = 999;
    let with_seed = crate::suspend::encode_suspend_v1(&c, &state);
    state.draw_seed = 0;
    let without_seed = crate::suspend::encode_suspend_v1(&c, &state);
    assert_eq!(
        with_seed, without_seed,
        "a course without banks must not encode the seed"
    );
    let decoded = decode_suspend(&c, &with_seed).expect("decode failed");
    assert_eq!(decoded.draw_seed, 0);
    // A course with banks does round-trip the seed.
    let banked = course_with_draw(5, 2, "s-draw");
    let mut pb = Player::with_draw_seed(&banked, 123).expect("player");
    pb.handle(&Input::Start);
    let encoded = encode_suspend(&banked, pb.state());
    let decoded = decode_suspend(&banked, &encoded).expect("decode failed");
    assert_eq!(decoded.draw_seed, 123);
}

#[test]
fn corrupt_or_truncated_seed_is_an_error_not_a_panic() {
    let c = course_with_draw(5, 2, "s-draw");
    // Varint for a seed larger than u32::MAX.
    let too_big = to_suspend_string(&[0x80, 0x80, 0x80, 0x80, 0x10]);
    assert_eq!(
        decode_suspend(&c, &too_big),
        Err(SuspendError::ValueOutOfRange)
    );
    let too_big_full = to_suspend_string(&[0x80, 0x80, 0x80, 0x80, 0x10, 0, 0, 0, 0, 0]);
    assert!(decode_suspend(&c, &too_big_full).is_err());
    // Truncated varint (continuation bit with no following byte).
    let truncated = to_suspend_string(&[0x80]);
    assert!(decode_suspend(&c, &truncated).is_err());
    let empty = to_suspend_string(&[]);
    assert!(decode_suspend(&c, &empty).is_err());
}

// ---------------------------------------------------------------- retry and answer review

fn retry_review_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "retry-review-test",
        "title": "Retry Review Test",
        "quiz": { "passing_percent": 50 },
        "variables": [{ "name": "entered", "value": 0 }],
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s-q1",
                    "title": "Q1",
                    "duration_ms": 5000,
                    "objects": [
                        { "id": "btn-submit", "kind": { "type": "button", "label": "Submit" }, "frame": { "x": 1000, "y": 600, "w": 200, "h": 60 } },
                        { "id": "btn-exit", "kind": { "type": "button", "label": "Exit review" }, "frame": { "x": 1000, "y": 500, "w": 200, "h": 60 } },
                        { "id": "aud", "kind": { "type": "audio", "src": "a.mp3", "autoplay": true }, "frame": { "x": 0, "y": 0, "w": 48, "h": 48 } }
                    ],
                    "layers": [
                        { "id": "correct", "name": "Correct", "objects": [{ "id": "correct-text", "kind": { "type": "text", "text": "Right" }, "frame": { "x": 80, "y": 200, "w": 400, "h": 60 } }] }
                    ],
                    "question": {
                        "kind": "multiple_choice", "prompt": "Pick b.", "points": 10, "attempts": 2,
                        "choices": [
                            { "id": "a", "text": "A" },
                            { "id": "b", "text": "B", "correct": true },
                            { "id": "c", "text": "C" }
                        ],
                        "correct_layer": "correct"
                    },
                    "triggers": [
                        { "action": { "action": "submit_question" }, "when": { "event": "click", "object": "btn-submit" } },
                        { "action": { "action": "exit_review" }, "when": { "event": "click", "object": "btn-exit" } },
                        { "action": { "action": "set_variable", "variable": "entered", "op": "add", "value": 1 }, "when": { "event": "timeline_starts" } }
                    ]
                },
                {
                    "id": "s-mid",
                    "title": "Middle",
                    "duration_ms": 5000,
                    "objects": [{ "id": "mid-text", "kind": { "type": "text", "text": "Middle" }, "frame": { "x": 80, "y": 200, "w": 400, "h": 60 } }]
                },
                {
                    "id": "s-q2",
                    "title": "Q2",
                    "duration_ms": 5000,
                    "objects": [
                        { "id": "btn-submit", "kind": { "type": "button", "label": "Submit" }, "frame": { "x": 1000, "y": 600, "w": 200, "h": 60 } },
                        { "id": "btn-exit", "kind": { "type": "button", "label": "Exit review" }, "frame": { "x": 1000, "y": 500, "w": 200, "h": 60 } }
                    ],
                    "question": {
                        "kind": "fill_in", "prompt": "City?", "points": 10, "attempts": 2,
                        "choices": [], "accepted": ["Paris"]
                    },
                    "triggers": [
                        { "action": { "action": "submit_question" }, "when": { "event": "click", "object": "btn-submit" } },
                        { "action": { "action": "exit_review" }, "when": { "event": "click", "object": "btn-exit" } }
                    ]
                },
                {
                    "id": "s-q3",
                    "title": "Q3",
                    "duration_ms": 5000,
                    "objects": [
                        { "id": "btn-submit", "kind": { "type": "button", "label": "Submit" }, "frame": { "x": 1000, "y": 600, "w": 200, "h": 60 } },
                        { "id": "btn-exit", "kind": { "type": "button", "label": "Exit review" }, "frame": { "x": 1000, "y": 500, "w": 200, "h": 60 } }
                    ],
                    "question": {
                        "kind": "matching", "prompt": "Match.", "points": 10, "attempts": 2,
                        "choices": [],
                        "pairs": [
                            { "id": "p1", "left": "Sun", "right": "Star" },
                            { "id": "p2", "left": "Moon", "right": "Satellite" }
                        ]
                    },
                    "triggers": [
                        { "action": { "action": "submit_question" }, "when": { "event": "click", "object": "btn-submit" } },
                        { "action": { "action": "exit_review" }, "when": { "event": "click", "object": "btn-exit" } }
                    ]
                },
                {
                    "id": "s-results",
                    "title": "Results",
                    "duration_ms": 5000,
                    "objects": [
                        { "id": "btn-retry", "kind": { "type": "button", "label": "Retry" }, "frame": { "x": 80, "y": 200, "w": 200, "h": 60 } },
                        { "id": "btn-review", "kind": { "type": "button", "label": "Review" }, "frame": { "x": 320, "y": 200, "w": 200, "h": 60 } }
                    ],
                    "triggers": [
                        { "action": { "action": "submit_results" }, "when": { "event": "timeline_starts" } },
                        { "action": { "action": "retry_quiz" }, "when": { "event": "click", "object": "btn-retry" } },
                        { "action": { "action": "review_quiz" }, "when": { "event": "click", "object": "btn-review" } }
                    ]
                }
            ]
        }]
    });
    Course::from_json(&json.to_string()).unwrap()
}

fn answer_q1(p: &mut Player<'_>) {
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("btn-submit"));
}

fn answer_q2(p: &mut Player<'_>) {
    p.handle(&Input::TextEntered {
        text: "Paris".into(),
    });
    p.handle(&click("btn-submit"));
}

fn answer_q3(p: &mut Player<'_>) {
    p.handle(&Input::MatchSelected {
        left: "p1".into(),
        right: Some("p1".into()),
    });
    p.handle(&Input::MatchSelected {
        left: "p2".into(),
        right: Some("p2".into()),
    });
    p.handle(&click("btn-submit"));
}

#[test]
fn quiz_passed_and_attempts_variables() {
    let c = retry_review_course();
    let mut p = Player::new(&c).expect("player");
    assert_eq!(p.value("Quiz.Passed"), Some(Value::Bool(false)));
    assert_eq!(p.value("Quiz.Attempts"), Some(Value::Number(0.0)));
    assert_eq!(p.value("Quiz.Reviewing"), Some(Value::Bool(false)));
    p.handle(&Input::Start);
    answer_q1(&mut p);
    // 10 of 30 = 33%, below 50% passing -> not passed before results also false (percent computed live)
    assert_eq!(p.value("Quiz.Passed"), Some(Value::Bool(false)));
    p.handle(&Input::Next);
    p.handle(&Input::Next);
    answer_q2(&mut p);
    p.handle(&Input::Next);
    answer_q3(&mut p);
    // 30 of 30 = 100% >= 50 -> passed
    assert_eq!(p.value("Quiz.Passed"), Some(Value::Bool(true)));
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    // submit_results on timeline_starts bumps attempts
    assert_eq!(p.value("Quiz.Attempts"), Some(Value::Number(1.0)));
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    assert_eq!(p.value("Quiz.Attempts"), Some(Value::Number(2.0)));

    // No quiz -> Passed is false, Attempts still counts submit_results.
    let mut no_quiz = retry_review_course();
    no_quiz.quiz = None;
    let mut p2 = Player::new(&no_quiz).unwrap();
    p2.handle(&Input::Start);
    assert_eq!(p2.value("Quiz.Passed"), Some(Value::Bool(false)));
    p2.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    assert_eq!(p2.value("Quiz.Attempts"), Some(Value::Number(1.0)));
    assert_eq!(p2.value("Quiz.Passed"), Some(Value::Bool(false)));
}

#[test]
fn retry_clears_answers_unlocks_lands_first_and_keeps_variables() {
    let c = retry_review_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    answer_q1(&mut p);
    assert!(p.state().answers.contains_key("s-q1"));
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    let _entered_before = p.variable("entered").cloned();
    let fx = p.handle(&click("btn-retry"));
    assert!(has(&fx, &slide_entered("s-q1")), "{fx:?}");
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-q1"));
    assert!(p.state().answers.is_empty(), "retry must clear answers");
    assert!(p.state().selected.is_empty());
    assert!(p.state().last_response.is_none());
    assert!(p.state().review_answers.is_empty());
    // Variables are not reset (entering the first question fires its
    // timeline_starts again, so the counter moves on rather than going to 0).
    assert_ne!(p.variable("entered"), Some(&Value::Number(0.0)));
    assert!(
        p.variable("entered")
            .is_some_and(|v| matches!(v, Value::Number(n) if *n >= 1.0))
    );
    // Unlocked: a new selection works.
    let fx = p.handle(&Input::SelectChoice { choice: "a".into() });
    assert!(
        has(
            &fx,
            &Effect::ChoiceSelected {
                choice: "a".into(),
                selected: true
            }
        ),
        "{fx:?}"
    );
    // Quiz attempts are not reset by retry (submit_results already ran once).
    assert_eq!(p.value("Quiz.Attempts"), Some(Value::Number(1.0)));
}

#[test]
fn retry_skips_practice_questions_and_keeps_their_answers() {
    let mut c = retry_review_course();
    if let Some(q) = c.scenes[0].slides[0].question.as_mut() {
        q.practice = true;
    }
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    answer_q1(&mut p);
    p.handle(&Input::Jump {
        slide: "s-q2".into(),
    });
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("btn-submit"));
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    let fx = p.handle(&click("btn-retry"));
    assert!(
        has(&fx, &slide_entered("s-q2")),
        "the first quiz question: {fx:?}"
    );
    assert!(
        p.state().answers.contains_key("s-q1"),
        "the practice answer stays"
    );
}

#[test]
fn retry_with_no_question_warns_and_does_nothing() {
    let mut c = retry_review_course();
    for scene in &mut c.scenes {
        for slide in &mut scene.slides {
            slide.question = None;
        }
    }
    let mut p = Player::new_unvalidated(&c);
    p.handle(&Input::Start);
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    let fx = p.handle(&click("btn-retry"));
    assert!(warned(&fx), "{fx:?}");
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-results"));
}

#[test]
fn retry_with_banks_can_change_picks_over_20_and_is_repeatable() {
    let run_sequence = |seed: u32| -> Vec<Vec<String>> {
        let mut c = course_with_draw(5, 2, "s-draw");
        c.slide_mut("s-results").unwrap().triggers.push(Trigger {
            action: Action::RetryQuiz,
            when: Event::Click {
                object: "results-text".into(),
            },
            condition: None,
            disabled: false,
        });
        let mut p = Player::with_draw_seed(&c, seed).unwrap();
        p.handle(&Input::Start);
        let mut sequence = vec![play_ids(&p)];
        for _ in 0..20 {
            p.handle(&Input::Jump {
                slide: "s-results".into(),
            });
            p.handle(&click("results-text"));
            sequence.push(play_ids(&p));
        }
        sequence
    };
    let first_run = run_sequence(3);
    let second_run = run_sequence(3);
    assert_eq!(first_run, second_run, "retry picks must be repeatable");
    let base = &first_run[0];
    let changed = first_run.iter().any(|ids| ids != base);
    assert!(changed, "picks must change over 20 retries: {first_run:?}");
}

#[test]
fn review_restores_choice_fillin_and_matching_and_locks() {
    let c = retry_review_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    answer_q1(&mut p);
    p.handle(&Input::Next);
    p.handle(&Input::Next);
    answer_q2(&mut p);
    p.handle(&Input::Next);
    answer_q3(&mut p);
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    let entered_before = p.variable("entered").cloned();
    let fx = p.handle(&click("btn-review"));
    assert!(
        has(&fx, &Effect::ReviewChanged { reviewing: true }),
        "{fx:?}"
    );
    assert_eq!(p.value("Quiz.Reviewing"), Some(Value::Bool(true)));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-q1"));
    // Choice restored.
    assert!(p.state().selected.contains("b"));
    // Slide-entry triggers do not run and feedback layers do not show.
    assert_eq!(p.variable("entered"), entered_before.as_ref());
    assert!(p.state().visible_layers.is_empty());
    // No autoplay media on review entry.
    assert!(
        !fx.iter().any(|e| matches!(
            e,
            Effect::Media {
                op: MediaOp::Play,
                ..
            }
        )),
        "{fx:?}"
    );
    // Locked: select_choice is refused.
    let fx = p.handle(&Input::SelectChoice { choice: "a".into() });
    assert!(warned(&fx), "{fx:?}");
    assert!(p.state().selected.contains("b"));
    // Next to fill-in, restored text.
    p.handle(&Input::Next);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-q2"));
    assert_eq!(p.text_entry(), "Paris");
    // Next to matching, restored matches.
    p.handle(&Input::Next);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-q3"));
    assert_eq!(p.match_for("p1"), Some("p1"));
    assert_eq!(p.match_for("p2"), Some("p2"));
    // After last, Next exits review back to results.
    let fx = p.handle(&Input::Next);
    assert!(
        has(&fx, &Effect::ReviewChanged { reviewing: false }),
        "{fx:?}"
    );
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-results"));
    assert_eq!(p.value("Quiz.Reviewing"), Some(Value::Bool(false)));
}

#[test]
fn review_next_previous_skip_non_question_and_unanswered() {
    let c = retry_review_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    answer_q1(&mut p);
    // Skip Q2 (unanswered), answer Q3.
    p.handle(&Input::Next);
    p.handle(&Input::Next);
    p.handle(&Input::Next);
    answer_q3(&mut p);
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    p.handle(&click("btn-review"));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-q1"));
    p.handle(&Input::Next);
    assert_eq!(
        p.current_slide().map(|s| s.id.as_str()),
        Some("s-q3"),
        "must skip mid and unanswered q2"
    );
    p.handle(&Input::Previous);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-q1"));
    // Previous before first answered does nothing.
    p.handle(&Input::Previous);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-q1"));
}

#[test]
fn exit_review_returns_to_results_slide() {
    let c = retry_review_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    answer_q1(&mut p);
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    p.handle(&click("btn-review"));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-q1"));
    let fx = p.handle(&click("btn-exit"));
    assert!(
        has(&fx, &Effect::ReviewChanged { reviewing: false }),
        "{fx:?}"
    );
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-results"));
    assert_eq!(p.value("Quiz.Reviewing"), Some(Value::Bool(false)));
    // After exit, normal slide entry runs again (timeline_starts fires).
    let entered = p.variable("entered").cloned();
    p.handle(&Input::Jump {
        slide: "s-q1".into(),
    });
    assert_ne!(p.variable("entered"), entered.as_ref());
}

#[test]
fn reviewing_with_nothing_answered_warns() {
    let c = retry_review_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    let fx = p.handle(&click("btn-review"));
    assert!(warned(&fx), "{fx:?}");
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-results"));
    assert_eq!(p.value("Quiz.Reviewing"), Some(Value::Bool(false)));
}

#[test]
fn exit_review_input_outside_review_warns() {
    let c = retry_review_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let before = p.current_slide().map(|s| s.id.clone());
    let fx = p.handle(&Input::ExitReview);
    assert!(warned(&fx), "{fx:?}");
    assert_eq!(p.current_slide().map(|s| s.id.clone()), before);
    assert_eq!(p.value("Quiz.Reviewing"), Some(Value::Bool(false)));
}

#[test]
fn review_answers_not_in_suspend_and_resume_shows_no_restored_answers() {
    let c = retry_review_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    answer_q1(&mut p);
    assert!(!p.state().review_answers.is_empty());
    let encoded = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &encoded).unwrap();
    assert!(
        decoded.review_answers.is_empty(),
        "review answers are never in suspend data"
    );
    assert!(decoded.reviewing_from.is_none());
}

#[test]
fn suspend_round_trips_quiz_attempts_and_neither_course_unchanged() {
    let c = retry_review_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    p.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    assert_eq!(p.state().quiz_attempts, 2);
    let encoded = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &encoded).unwrap();
    assert_eq!(decoded.quiz_attempts, 2);

    // A course with neither quiz nor banks encodes byte-for-byte regardless of
    // draw_seed/quiz_attempts in the state.
    let mut plain = retry_review_course();
    plain.quiz = None;
    plain.banks.clear();
    // (legacy cc1 format, which later saves still have to read)
    let state = PlayerState::default();
    let a = crate::suspend::encode_suspend_v1(&plain, &state);
    let state = PlayerState {
        draw_seed: 999,
        quiz_attempts: 7,
        ..PlayerState::default()
    };
    let b = crate::suspend::encode_suspend_v1(&plain, &state);
    assert_eq!(a, b, "neither course must not encode seed or attempts");
    let decoded_plain = decode_suspend(&plain, &a).unwrap();
    assert_eq!(decoded_plain.quiz_attempts, 0);
    assert_eq!(decoded_plain.draw_seed, 0);
}

#[test]
fn certificate_builtins_before_and_after_host_info() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    assert_eq!(p.value("Learner.Name"), Some(Value::Text(String::new())));
    assert_eq!(
        p.value("Course.Title"),
        Some(Value::Text("Workplace Safety Basics".into()))
    );
    assert_eq!(p.value("Course.Date"), Some(Value::Text(String::new())));

    p.set_host_info(HostInfo {
        learner_name: Some("Ada Lovelace".into()),
        date: Some("2026-11-10".into()),
    });
    assert_eq!(
        p.value("Learner.Name"),
        Some(Value::Text("Ada Lovelace".into()))
    );
    assert_eq!(
        p.value("Course.Title"),
        Some(Value::Text("Workplace Safety Basics".into()))
    );
    assert_eq!(
        p.value("Course.Date"),
        Some(Value::Text("2026-11-10".into()))
    );
}

#[test]
fn host_info_caps_names_and_dates_on_character_boundaries() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    p.set_host_info(HostInfo {
        learner_name: Some("é".repeat(250)),
        date: Some("9".repeat(40)),
    });
    let Some(Value::Text(name)) = p.value("Learner.Name") else {
        panic!("Learner.Name is text");
    };
    assert_eq!(name.chars().count(), crate::MAX_HOST_NAME_CHARS);
    assert!(name.chars().all(|c| c == 'é'));
    let Some(Value::Text(date)) = p.value("Course.Date") else {
        panic!("Course.Date is text");
    };
    assert_eq!(date.chars().count(), crate::MAX_HOST_DATE_CHARS);
}

#[test]
fn civil_date_formats_dates_and_rejects_out_of_range_inputs() {
    assert_eq!(civil_date(0), "1970-01-01");
    assert_eq!(civil_date(1_794_268_800), "2026-11-10");
    assert_eq!(civil_date(1_709_164_800), "2024-02-29");
    assert_eq!(civil_date(-1), "");
    assert_eq!(civil_date(i64::MAX), "");
    assert_eq!(civil_date(i64::MIN), "");
}

#[test]
fn print_slide_from_a_click_excludes_the_button() {
    let mut c = course();
    c.slide_mut("s-intro").unwrap().triggers.push(Trigger {
        action: Action::PrintSlide,
        when: Event::Click {
            object: "btn-about".into(),
        },
        condition: None,
        disabled: false,
    });
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let effects = p.handle(&click("btn-about"));
    assert!(has(
        &effects,
        &Effect::Print {
            slide: "s-intro".into(),
            exclude: vec!["btn-about".into()],
        }
    ));
}

#[test]
fn print_slide_from_timeline_starts_excludes_nothing() {
    let mut c = course();
    c.slide_mut("s-intro").unwrap().triggers.push(Trigger {
        action: Action::PrintSlide,
        when: Event::TimelineStarts { layer: None },
        condition: None,
        disabled: false,
    });
    let mut p = Player::new(&c).expect("player");
    let effects = p.handle(&Input::Start);
    assert!(has(
        &effects,
        &Effect::Print {
            slide: "s-intro".into(),
            exclude: Vec::new(),
        }
    ));
}

#[test]
fn host_info_never_changes_suspend_data() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let before = encode_suspend(&c, p.state());
    p.set_host_info(HostInfo {
        learner_name: Some("Ada Lovelace".into()),
        date: Some("2026-11-10".into()),
    });
    assert_eq!(encode_suspend(&c, p.state()), before);
}

#[test]
fn a_disabled_trigger_never_fires_and_fires_again_when_enabled() {
    let mut c = course();
    let set = |c: &mut Course, disabled: bool| {
        let slide = c.slide_mut("s-intro").unwrap();
        let mut found = 0;
        for t in &mut slide.triggers {
            if matches!(&t.when, Event::Click { object } if object == "btn-start") {
                t.disabled = disabled;
                found += 1;
            }
        }
        assert!(found > 0, "the intro button has a click trigger");
    };
    set(&mut c, true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    let effects = p.handle(&click("btn-start"));
    assert!(
        !has(&effects, &slide_entered("s-tabs")),
        "a disabled trigger does not jump"
    );

    set(&mut c, false);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    assert!(has(
        &p.handle(&click("btn-start")),
        &slide_entered("s-tabs")
    ));
}

fn nav_course(player: serde_json::Value) -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "nav-test",
        "title": "Nav Test",
        "variables": [{ "name": "flag", "value": false }],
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
                        "id": "btn_jump",
                        "kind": { "type": "button", "label": "Jump" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 50.0 },
                        "timing": { "start_ms": 0 }
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "btn_jump" },
                        "action": { "action": "jump_to_slide", "target": { "id": "s3" } }
                    }]
                },
                { "id": "s2", "title": "Slide 2", "duration_ms": 2000 },
                { "id": "s3", "title": "Slide 3", "duration_ms": 2000 }
            ]
        }]
    });
    Course::from_json(&json.to_string()).unwrap()
}

#[test]
fn restricted_menu_refuses_unvisited_slides_and_allows_visited_ones() {
    let course = nav_course(serde_json::json!({ "navigation": "restricted" }));
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(!p.can_go_to("s3"));
    let fx = p.handle(&Input::GoTo { slide: "s3".into() });
    assert!(warned(&fx));
    assert_eq!(p.current_slide().unwrap().id, "s1");
    p.handle(&Input::Next);
    assert_eq!(p.current_slide().unwrap().id, "s2");
    assert!(p.can_go_to("s1"));
    assert!(p.can_go_to("s2"));
    assert!(has(
        &p.handle(&Input::GoTo { slide: "s1".into() }),
        &slide_entered("s1")
    ));
}

#[test]
fn locked_menu_refuses_every_go_to_but_next_and_previous_work() {
    let course = nav_course(serde_json::json!({ "navigation": "locked" }));
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    for id in ["s1", "s2", "s3"] {
        assert!(!p.can_go_to(id));
        assert!(warned(&p.handle(&Input::GoTo { slide: id.into() })));
    }
    assert!(has(&p.handle(&Input::Next), &slide_entered("s2")));
    assert!(has(&p.handle(&Input::Previous), &slide_entered("s1")));
}

#[test]
fn trigger_jumps_are_never_blocked_in_locked_mode() {
    let course = nav_course(serde_json::json!({ "navigation": "locked" }));
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(has(&p.handle(&click("btn_jump")), &slide_entered("s3")));
}

#[test]
fn timeline_ends_blocks_next_until_the_clock_reaches_the_end() {
    let course = nav_course(serde_json::json!({ "next_requires": { "kind": "timeline_ends" } }));
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(!p.can_next());
    let fx = p.handle(&Input::Next);
    assert!(warned(&fx));
    assert!(!has(&fx, &slide_entered("s2")));
    p.handle(&Input::Tick { ms: 1999 });
    assert!(!p.can_next());
    p.handle(&Input::Tick { ms: 1 });
    assert!(p.can_next());
    assert!(has(&p.handle(&Input::Next), &slide_entered("s2")));
    // s2 is new and unfinished, so Next is locked again there.
    assert!(!p.can_next());
    // Back on a completed slide, Next works at once.
    p.handle(&Input::Previous);
    assert_eq!(p.current_slide().unwrap().id, "s1");
    assert!(p.can_next());
}

#[test]
fn a_variable_requirement_flips_when_the_variable_becomes_true() {
    let course = nav_course(serde_json::json!({
        "next_requires": { "kind": "variable", "name": "flag" }
    }));
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(!p.can_next());
    assert!(warned(&p.handle(&Input::Next)));
    p.handle(&Input::SetVariable {
        variable: "flag".into(),
        value: Value::Bool(true),
    });
    assert!(p.can_next());
    assert!(has(&p.handle(&Input::Next), &slide_entered("s2")));
}

#[test]
fn a_slide_override_replaces_the_course_default() {
    let mut course =
        nav_course(serde_json::json!({ "next_requires": { "kind": "timeline_ends" } }));
    course.slide_mut("s1").unwrap().player = Some(coursecraft_course::SlidePlayerOverrides {
        next_requires: Some(coursecraft_course::NextRequirement::Nothing),
        ..Default::default()
    });
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(p.can_next());
    p.handle(&Input::Next);
    assert!(!p.can_next());
}

/// Every per-slide override must reach `effective_player()`, the one view of
/// the settings that the runtime and every host read.
#[test]
fn effective_player_applies_every_slide_override() {
    use coursecraft_course::{NextRequirement, PlayerOverrideField, SlidePlayerOverrides};
    let mut course = nav_course(serde_json::json!({}));
    course.slide_mut("s1").unwrap().player = Some(SlidePlayerOverrides {
        show_bar: Some(false),
        next_requires: Some(NextRequirement::TimelineEnds),
        show_nav: Some(false),
        show_submit: Some(true),
        show_seekbar: Some(false),
        show_menu: Some(false),
        swipe_prev: Some(false),
        swipe_next: Some(false),
        phone_layout: Some(coursecraft_course::PhoneLayout::Column),
        ..Default::default()
    });
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    let settings = p.effective_player();
    assert!(!settings.show_bar);
    assert!(!settings.show_nav);
    assert!(!settings.show_seekbar);
    assert!(!settings.show_menu);
    assert!(!settings.swipe_prev);
    assert!(!settings.swipe_next);
    assert_eq!(
        settings.phone_layout,
        coursecraft_course::PhoneLayout::Column
    );
    assert_eq!(settings.next_requires, NextRequirement::TimelineEnds);
    let differing = course.slides_overriding(PlayerOverrideField::NextRequires);
    assert_eq!(differing.len(), 1);
    for field in PlayerOverrideField::ALL {
        assert_eq!(course.slides_overriding(field).len(), 1, "{field:?}");
    }
}

#[test]
fn bar_off_refuses_learner_next_previous_and_menu_but_not_author_jumps() {
    let mut course = nav_course(serde_json::json!({}));
    for id in ["s1", "s2", "s3"] {
        course.slide_mut(id).unwrap().player = Some(coursecraft_course::SlidePlayerOverrides {
            show_bar: Some(false),
            ..Default::default()
        });
    }
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(!has(&p.handle(&Input::Next), &slide_entered("s2")));
    assert!(!has(
        &p.handle(&Input::GoTo { slide: "s3".into() }),
        &slide_entered("s3")
    ));
    assert!(has(
        &p.handle(&Input::Jump { slide: "s2".into() }),
        &slide_entered("s2")
    ));
    assert!(!has(&p.handle(&Input::Previous), &slide_entered("s1")));
}

/// `player.navigation` governs the slide menu only. With the course on Free
/// and no Next rule, Next works at once; a slide's own Next rule still wins
/// and the course reports that slide as overriding it.
#[test]
fn free_navigation_leaves_next_to_the_next_rule() {
    let mut course = nav_course(serde_json::json!({ "navigation": "free" }));
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(p.can_next());
    assert!(has(&p.handle(&Input::Next), &slide_entered("s2")));

    course.slide_mut("s1").unwrap().player = Some(coursecraft_course::SlidePlayerOverrides {
        next_requires: Some(coursecraft_course::NextRequirement::TimelineEnds),
        ..Default::default()
    });
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(!p.can_next());
    let overriding =
        course.slides_overriding(coursecraft_course::PlayerOverrideField::NextRequires);
    assert_eq!(
        overriding.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["s1"]
    );
}

#[test]
fn resume_treats_earlier_visited_slides_as_completed() {
    let course = nav_course(serde_json::json!({ "next_requires": { "kind": "timeline_ends" } }));
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 2000 });
    p.handle(&Input::Next);
    p.handle(&Input::Tick { ms: 2000 });
    p.handle(&Input::Next);
    let encoded = encode_suspend(&course, p.state());
    let decoded = decode_suspend(&course, &encoded).unwrap();
    let mut resumed = Player::resume(&course, decoded).unwrap();
    resumed.handle(&Input::Start);
    assert_eq!(resumed.current_slide().unwrap().id, "s3");
    assert!(!resumed.can_next());
    resumed.handle(&Input::Previous);
    assert!(resumed.can_next());
}

#[test]
fn free_seekbar_moves_the_clock() {
    let course = nav_course(serde_json::json!({}));
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(p.seek_allowed());
    assert!(p.seek_info().seek_allowed);
    let fx = p.handle(&Input::PlayerSeek { ms: 1500 });
    assert!(!warned(&fx));
    assert_eq!(p.slide_elapsed_ms(), 1500);
}

#[test]
fn locked_seekbar_refuses_every_seek() {
    let course = nav_course(serde_json::json!({ "seekbar": "locked" }));
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(p.seekbar_locked());
    assert!(!p.seek_allowed());
    assert!(!p.seek_info().seek_allowed);
    assert!(warned(&p.handle(&Input::PlayerSeek { ms: 1500 })));
    assert_eq!(p.slide_elapsed_ms(), 0);
    // Still locked after the timeline has played through.
    p.handle(&Input::Tick { ms: 2000 });
    assert!(!p.seek_allowed());
    assert!(warned(&p.handle(&Input::PlayerSeek { ms: 0 })));
    assert_eq!(p.slide_elapsed_ms(), 2000);
}

#[test]
fn seekbar_unlocks_when_the_timeline_ends_and_stays_unlocked_on_return() {
    let course = nav_course(serde_json::json!({ "seekbar": "until_timeline_ends" }));
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(!p.seek_allowed());
    assert!(warned(&p.handle(&Input::PlayerSeek { ms: 1999 })));
    assert_eq!(p.slide_elapsed_ms(), 0);
    p.handle(&Input::Tick { ms: 1999 });
    assert!(!p.seek_info().seek_allowed);
    p.handle(&Input::Tick { ms: 1 });
    assert!(p.seek_info().seek_allowed);
    // Seeking back keeps it unlocked: the slide is completed.
    assert!(!warned(&p.handle(&Input::PlayerSeek { ms: 500 })));
    assert_eq!(p.slide_elapsed_ms(), 500);
    assert!(p.seek_allowed());
    // A new slide starts locked; the completed one is unlocked on return.
    p.handle(&Input::Next);
    assert!(!p.seek_allowed());
    p.handle(&Input::Previous);
    assert_eq!(p.current_slide().unwrap().id, "s1");
    assert!(p.seek_allowed());
}

#[test]
fn b11_free_seekbar_forward_seek_to_end_records_timeline_completion() {
    let course = nav_course(serde_json::json!({
        "seekbar": "free",
        "next_requires": { "kind": "timeline_ends" }
    }));
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(!p.can_next());

    let fx_end = p.handle(&Input::PlayerSeek { ms: 2000 });
    assert!(!warned(&fx_end));
    assert!(p.can_next());

    let fx_back = p.handle(&Input::PlayerSeek { ms: 500 });
    assert!(!warned(&fx_back));
    assert!(
        p.can_next(),
        "scrubbing back after seeking to the end must keep Next unlocked"
    );

    let fx_next = p.handle(&Input::Next);
    assert!(!warned(&fx_next));
    assert_eq!(p.current_slide().unwrap().id, "s2");
}

#[test]
fn b11_locked_and_until_timeline_ends_refuse_forward_seek_to_end() {
    for seekbar in ["locked", "until_timeline_ends"] {
        let course = nav_course(serde_json::json!({
            "seekbar": seekbar,
            "next_requires": { "kind": "timeline_ends" }
        }));
        let mut p = Player::new(&course).unwrap();
        p.handle(&Input::Start);
        assert!(!p.can_next());

        let fx = p.handle(&Input::PlayerSeek { ms: 2000 });
        assert!(warned(&fx), "{seekbar} seekbar must refuse seek to end");
        assert_eq!(p.slide_elapsed_ms(), 0);
        assert!(!p.can_next(), "{seekbar} seekbar must keep Next locked");
    }
}

#[test]
fn seekbar_setting_round_trips_and_defaults_to_free() {
    let course = nav_course(serde_json::json!({}));
    assert_eq!(
        course.player.seekbar,
        coursecraft_course::SeekbarBehaviour::Free
    );
    assert!(!course.to_json().unwrap().contains("\"seekbar\""));
    let locked = nav_course(serde_json::json!({ "seekbar": "until_timeline_ends" }));
    let again = Course::from_json(&locked.to_json().unwrap()).unwrap();
    assert_eq!(
        again.player.seekbar,
        coursecraft_course::SeekbarBehaviour::UntilTimelineEnds
    );
}

fn speed_course(show_speed: bool) -> Course {
    let mut course = nav_course(serde_json::json!({}));
    course.player.show_speed = show_speed;
    course.slide_mut("s1").unwrap().duration_ms = 4000;
    course
}

#[test]
fn one_and_a_half_times_advances_1500_ms_over_1000_ticks() {
    let course = speed_course(true);
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    p.handle(&Input::SetSpeed { rate: 1.5 });
    assert!((p.speed() - 1.5).abs() < f32::EPSILON);
    for _ in 0..1000 {
        p.handle(&Input::Tick { ms: 1 });
    }
    assert_eq!(p.slide_elapsed_ms(), 1500);
}

#[test]
fn double_speed_ends_a_four_second_timeline_in_two_seconds() {
    let course = speed_course(true);
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    p.set_speed(2.0);
    p.handle(&Input::Tick { ms: 1999 });
    assert!(p.slide_elapsed_ms() < 4000);
    p.handle(&Input::Tick { ms: 1 });
    assert_eq!(p.slide_elapsed_ms(), 4000);
    // The speed stays across a slide change.
    p.handle(&Input::Next);
    assert!((p.speed() - 2.0).abs() < f32::EPSILON);
}

#[test]
fn speed_snaps_to_an_allowed_rate_and_hostile_values_become_one() {
    let course = speed_course(true);
    let mut p = Player::new(&course).unwrap();
    p.set_speed(f32::NAN);
    assert!((p.speed() - 1.0).abs() < f32::EPSILON);
    p.set_speed(f32::INFINITY);
    assert!((p.speed() - 1.0).abs() < f32::EPSILON);
    p.set_speed(1.4);
    assert!((p.speed() - 1.5).abs() < f32::EPSILON);
    p.set_speed(-3.0);
    assert!((p.speed() - 0.5).abs() < f32::EPSILON);
    p.set_speed(99.0);
    assert!((p.speed() - 2.0).abs() < f32::EPSILON);
}

#[test]
fn show_speed_false_ignores_set_speed() {
    let course = speed_course(false);
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    p.set_speed(2.0);
    assert!((p.speed() - 1.0).abs() < f32::EPSILON);
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.slide_elapsed_ms(), 1000);
}

#[test]
fn a_timer_runs_at_the_playback_speed() {
    let mut course = speed_course(true);
    let slide = course.slide_mut("s1").unwrap();
    slide.duration_ms = 20_000;
    slide.objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "clock",
            "kind": { "type": "timer", "duration_ms": 10000, "autostart": true },
            "frame": { "x": 0.0, "y": 100.0, "w": 100.0, "h": 50.0 },
            "timing": { "start_ms": 0 }
        }))
        .unwrap(),
    );
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    p.set_speed(2.0);
    for _ in 0..5 {
        p.handle(&Input::Tick { ms: 1000 });
    }
    assert_eq!(p.timer_remaining_ms("clock"), Some(0));
}

#[test]
fn open_resource_emits_open_url_for_links_and_package_paths_for_files() {
    let mut course = nav_course(serde_json::json!({}));
    course.resources = vec![
        coursecraft_course::Resource {
            id: "site".into(),
            title: "Site".into(),
            target: coursecraft_course::ResourceTarget::Url {
                url: "https://example.com/help".into(),
            },
        },
        coursecraft_course::Resource {
            id: "guide".into(),
            title: "Guide".into(),
            target: coursecraft_course::ResourceTarget::File {
                src: "docs/guide.pdf".into(),
            },
        },
    ];
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    let fx = p.handle(&Input::OpenResource {
        resource: "site".into(),
    });
    assert_eq!(
        fx,
        vec![Effect::OpenUrl {
            url: "https://example.com/help".into(),
            window: None
        }]
    );
    let fx = p.handle(&Input::OpenResource {
        resource: "guide".into(),
    });
    assert_eq!(
        fx,
        vec![Effect::OpenUrl {
            url: "media/docs/guide.pdf".into(),
            window: None
        }]
    );
    assert!(warned(&p.handle(&Input::OpenResource {
        resource: "ghost".into()
    })));
}

#[test]
fn m55c_p1_open_resource_encodes_file_url_and_keeps_external_url() {
    let mut course = nav_course(serde_json::json!({}));
    course.resources = vec![
        coursecraft_course::Resource {
            id: "ext".into(),
            title: "External".into(),
            target: coursecraft_course::ResourceTarget::Url {
                url: "https://example.com/path?a=1&b=2#top".into(),
            },
        },
        coursecraft_course::Resource {
            id: "special".into(),
            title: "Special".into(),
            target: coursecraft_course::ResourceTarget::File {
                src: "docs/my guide #2 100%?café.pdf".into(),
            },
        },
        coursecraft_course::Resource {
            id: "plain".into(),
            title: "Plain".into(),
            target: coursecraft_course::ResourceTarget::File {
                src: "guide.pdf".into(),
            },
        },
    ];
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);

    assert_eq!(
        p.handle(&Input::OpenResource {
            resource: "ext".into(),
        }),
        vec![Effect::OpenUrl {
            url: "https://example.com/path?a=1&b=2#top".into(),
            window: None
        }]
    );
    assert_eq!(
        p.handle(&Input::OpenResource {
            resource: "special".into(),
        }),
        vec![Effect::OpenUrl {
            url: "media/docs/my%20guide%20%232%20100%25%3Fcaf%C3%A9.pdf".into(),
            window: None
        }]
    );
    assert_eq!(
        p.handle(&Input::OpenResource {
            resource: "plain".into(),
        }),
        vec![Effect::OpenUrl {
            url: "media/guide.pdf".into(),
            window: None
        }]
    );
}

// ---------------------------------------------------------------- inserted interactions

/// Build a one-slide course from the same object, state, layer, variable and
/// trigger shapes `interaction.insert` writes. `coursecraft-logic` cannot depend
/// on the engine, so the play-through tests describe the runtime contract here.
fn interaction_course(slide: serde_json::Value, variables: serde_json::Value) -> Course {
    let course = serde_json::json!({
        "schema_version": 1,
        "id": "interaction-test",
        "title": "Interaction",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": variables,
        "scenes": [{
            "id": "main",
            "title": "Main",
            "slides": [slide]
        }]
    });
    let text = serde_json::to_string(&course).expect("course json");
    Course::from_json(&text).expect("valid course")
}

#[test]
fn flip_cards_toggle_between_front_and_back_on_click() {
    let mut triggers = Vec::new();
    for i in 1..=3 {
        let card = format!("card{i}");
        let variable = format!("flip{i}");
        triggers.push(serde_json::json!({
            "action": { "action": "set_variable", "variable": variable, "op": "toggle" },
            "when": { "event": "click", "object": card }
        }));
        for (value, state) in [(true, "Back"), (false, "normal")] {
            triggers.push(serde_json::json!({
                "action": { "action": "change_state", "object": card, "state": state },
                "when": { "event": "variable_changes", "variable": variable },
                "condition": { "compare": { "variable": variable, "op": "eq", "value": value } }
            }));
        }
    }
    let objects: Vec<_> = (1..=3)
        .map(|i| {
            serde_json::json!({
                "id": format!("card{i}"),
                "name": format!("Card {i}"),
                "kind": { "type": "shape", "shape": "rounded_rectangle", "fill": "#3366CC" },
                "frame": { "x": 60 + (i - 1) * 400, "y": 200, "w": 360, "h": 300 },
                "states": [{ "name": "Back", "text": "Add the detail here." }]
            })
        })
        .collect();
    let slide = serde_json::json!({
        "id": "s1",
        "title": "Cards",
        "objects": objects,
        "triggers": triggers
    });
    let course = interaction_course(
        slide,
        serde_json::json!([
            { "name": "flip1", "value": false },
            { "name": "flip2", "value": false },
            { "name": "flip3", "value": false }
        ]),
    );
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);

    assert_eq!(p.object_state("card2"), Some("normal"));
    p.handle(&click("card2"));
    assert_eq!(p.object_state("card2"), Some("Back"), "the card turns over");
    p.handle(&click("card2"));
    assert_eq!(
        p.object_state("card2"),
        Some("normal"),
        "it flips back again"
    );
    assert_eq!(
        p.object_state("card1"),
        Some("normal"),
        "other cards are untouched"
    );
}

#[test]
fn hotspot_reveal_shows_one_callout_and_its_close_button_hides_it() {
    let mut objects = vec![serde_json::json!({
        "id": "pic",
        "kind": { "type": "shape", "shape": "rounded_rectangle", "fill": "#EEEEEE" },
        "frame": { "x": 80, "y": 100, "w": 1120, "h": 520 }
    })];
    for i in 1..=3 {
        objects.push(serde_json::json!({
            "id": format!("m{i}"),
            "name": format!("Hotspot {i} marker"),
            "kind": { "type": "shape", "shape": "ellipse", "fill": "#3366CC" },
            "frame": { "x": 200 + i * 260, "y": 260, "w": 48, "h": 48 },
            "states": [{ "name": "Visited", "fill": "#224488" }]
        }));
    }
    let layers = (1..=3)
        .map(|i| {
            serde_json::json!({
                "id": format!("h{i}"),
                "name": format!("Hotspot {i}"),
                "hide_other_layers": true,
                "objects": [{
                    "id": format!("c{i}"),
                    "name": format!("Close hotspot {i}"),
                    "kind": { "type": "button", "label": "×" },
                    "frame": { "x": 900, "y": 160, "w": 40, "h": 40 }
                }],
                "triggers": [{
                    "action": { "action": "hide_layer" },
                    "when": { "event": "click", "object": format!("c{i}") }
                }]
            })
        })
        .collect::<Vec<_>>();
    let mut triggers = Vec::new();
    for i in 1..=3 {
        let marker = format!("m{i}");
        triggers.push(serde_json::json!({
            "action": { "action": "show_layer", "layer": format!("h{i}") },
            "when": { "event": "click", "object": marker }
        }));
        triggers.push(serde_json::json!({
            "action": { "action": "change_state", "object": marker, "state": "Visited" },
            "when": { "event": "click", "object": marker }
        }));
    }
    let course = interaction_course(
        serde_json::json!({
            "id": "s1",
            "title": "Hotspots",
            "objects": objects,
            "layers": layers,
            "triggers": triggers
        }),
        serde_json::json!([]),
    );
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    assert!(p.state().visible_layers.is_empty());

    p.handle(&click("m2"));
    assert_eq!(
        p.state().visible_layers,
        vec!["h2"],
        "only callout 2 is visible"
    );
    assert_eq!(
        p.object_state("m2"),
        Some("Visited"),
        "the marker remembers the visit"
    );

    p.handle(&click("c2"));
    assert!(
        p.state().visible_layers.is_empty(),
        "the close button hides the callout"
    );
}

#[test]
fn process_steps_share_one_variable_for_clicks_and_buttons() {
    let variable = "process_step1";
    let mut objects: Vec<_> = (1..=4)
        .map(|i| {
            serde_json::json!({
                "id": format!("c{i}"),
                "name": format!("Step {i} circle"),
                "kind": { "type": "button", "label": format!("{i}") },
                "frame": { "x": 100 + (i - 1) * 260, "y": 140, "w": 60, "h": 60 },
                "states": [{ "name": "Selected", "fill": "#3366CC" }]
            })
        })
        .collect();
    objects.push(serde_json::json!({
        "id": "back", "name": "Back",
        "kind": { "type": "button", "label": "Back" },
        "frame": { "x": 100, "y": 600, "w": 120, "h": 48 }
    }));
    objects.push(serde_json::json!({
        "id": "next", "name": "Next",
        "kind": { "type": "button", "label": "Next" },
        "frame": { "x": 1060, "y": 600, "w": 120, "h": 48 }
    }));
    let layers: Vec<_> = (1..=4)
        .map(|i| {
            serde_json::json!({
                "id": format!("p{i}"),
                "name": format!("Step {i}"),
                "hide_other_layers": true,
                "objects": [{
                    "id": format!("panel{i}"),
                    "kind": { "type": "shape", "shape": "rounded_rectangle", "fill": "#EEEEEE" },
                    "frame": { "x": 100, "y": 240, "w": 1080, "h": 300 }
                }]
            })
        })
        .collect();
    let mut triggers = Vec::new();
    for i in 1..=4 {
        triggers.push(serde_json::json!({
            "action": { "action": "set_variable", "variable": variable, "op": "assign", "value": i },
            "when": { "event": "click", "object": format!("c{i}") }
        }));
    }
    triggers.push(serde_json::json!({
        "action": { "action": "set_variable", "variable": variable, "op": "add", "value": 1 },
        "when": { "event": "click", "object": "next" },
        "condition": { "compare": { "variable": variable, "op": "lt", "value": 4 } }
    }));
    triggers.push(serde_json::json!({
        "action": { "action": "set_variable", "variable": variable, "op": "subtract", "value": 1 },
        "when": { "event": "click", "object": "back" },
        "condition": { "compare": { "variable": variable, "op": "gt", "value": 1 } }
    }));
    for i in 1..=4 {
        let condition = serde_json::json!({
            "compare": { "variable": variable, "op": "eq", "value": i }
        });
        triggers.push(serde_json::json!({
            "action": { "action": "show_layer", "layer": format!("p{i}") },
            "when": { "event": "variable_changes", "variable": variable },
            "condition": condition
        }));
        for j in 1..=4 {
            triggers.push(serde_json::json!({
                "action": {
                    "action": "change_state",
                    "object": format!("c{j}"),
                    "state": if i == j { "Selected" } else { "normal" }
                },
                "when": { "event": "variable_changes", "variable": variable },
                "condition": { "compare": { "variable": variable, "op": "eq", "value": i } }
            }));
        }
    }
    triggers.push(serde_json::json!({
        "action": { "action": "show_layer", "layer": "p1" },
        "when": { "event": "timeline_starts" }
    }));
    triggers.push(serde_json::json!({
        "action": { "action": "change_state", "object": "c1", "state": "Selected" },
        "when": { "event": "timeline_starts" }
    }));
    let course = interaction_course(
        serde_json::json!({
            "id": "s1",
            "title": "Steps",
            "objects": objects,
            "layers": layers,
            "triggers": triggers
        }),
        serde_json::json!([{ "name": variable, "value": 1 }]),
    );
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    assert_eq!(
        p.state().visible_layers,
        vec!["p1"],
        "step 1 opens on start"
    );
    assert_eq!(p.object_state("c1"), Some("Selected"));

    p.handle(&click("next"));
    assert_eq!(p.variable(variable), Some(&Value::Number(2.0)));
    assert_eq!(p.state().visible_layers, vec!["p2"]);
    assert_eq!(
        p.object_state("c2"),
        Some("Selected"),
        "circle 2 is highlighted"
    );
    assert_eq!(p.object_state("c1"), Some("normal"));

    p.handle(&click("c4"));
    assert_eq!(
        p.state().visible_layers,
        vec!["p4"],
        "clicking circle 4 jumps there"
    );
    assert_eq!(p.object_state("c4"), Some("Selected"));

    p.handle(&click("next"));
    assert_eq!(
        p.variable(variable),
        Some(&Value::Number(4.0)),
        "Next stops at 4"
    );
    assert_eq!(p.state().visible_layers, vec!["p4"]);

    for _ in 0..3 {
        p.handle(&click("back"));
    }
    assert_eq!(p.variable(variable), Some(&Value::Number(1.0)));
    p.handle(&click("back"));
    assert_eq!(
        p.variable(variable),
        Some(&Value::Number(1.0)),
        "Back stops at 1"
    );
    assert_eq!(p.state().visible_layers, vec!["p1"]);
}

#[test]
fn timeline_points_show_one_detail_and_stay_visited() {
    let objects: Vec<_> = (1..=5)
        .map(|i| {
            serde_json::json!({
                "id": format!("p{i}"),
                "name": format!("Point {i}"),
                "kind": { "type": "shape", "shape": "ellipse", "fill": "#3366CC" },
                "frame": { "x": 100 + (i - 1) * 220, "y": 200, "w": 48, "h": 48 },
                "states": [{ "name": "Visited", "fill": "#224488" }]
            })
        })
        .collect();
    let layers: Vec<_> = (1..=5)
        .map(|i| {
            serde_json::json!({
                "id": format!("t{i}"),
                "name": format!("Point {i}"),
                "hide_other_layers": true,
                "objects": [{
                    "id": format!("d{i}"),
                    "kind": { "type": "shape", "shape": "rounded_rectangle", "fill": "#EEEEEE" },
                    "frame": { "x": 100, "y": 300, "w": 1000, "h": 300 }
                }]
            })
        })
        .collect();
    let mut triggers = Vec::new();
    for i in 1..=5 {
        triggers.push(serde_json::json!({
            "action": { "action": "show_layer", "layer": format!("t{i}") },
            "when": { "event": "click", "object": format!("p{i}") }
        }));
        triggers.push(serde_json::json!({
            "action": { "action": "change_state", "object": format!("p{i}"), "state": "Visited" },
            "when": { "event": "click", "object": format!("p{i}") }
        }));
    }
    let course = interaction_course(
        serde_json::json!({
            "id": "s1",
            "title": "Timeline",
            "objects": objects,
            "layers": layers,
            "triggers": triggers
        }),
        serde_json::json!([]),
    );
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    assert!(
        p.state().visible_layers.is_empty(),
        "no detail layer shows on start"
    );

    p.handle(&click("p3"));
    assert_eq!(p.state().visible_layers, vec!["t3"], "only point 3 opens");
    assert_eq!(p.object_state("p3"), Some("Visited"));
    assert_eq!(p.object_state("p1"), Some("normal"));

    p.handle(&click("p1"));
    assert_eq!(p.state().visible_layers, vec!["t1"], "point 1 opens alone");
    assert_eq!(p.object_state("p1"), Some("Visited"));
    assert_eq!(
        p.object_state("p3"),
        Some("Visited"),
        "point 3 stays visited"
    );
}

#[test]
fn reveal_grid_counts_each_tile_once_and_resolves_the_counter_text() {
    let variable = "grid_explored1";
    let mut variables = serde_json::json!([{ "name": variable, "value": 0 }]);
    let variables_array = variables.as_array_mut().expect("variables array");
    for i in 1..=6 {
        variables_array.push(serde_json::json!({ "name": format!("tile{i}"), "value": false }));
    }

    let mut objects: Vec<_> = (1..=6)
        .map(|i| {
            serde_json::json!({
                "id": format!("tile{i}"),
                "name": format!("Tile {i}"),
                "kind": { "type": "shape", "shape": "rounded_rectangle", "fill": "#EEEEEE" },
                "frame": { "x": 80 + (i - 1) % 3 * 360, "y": 120 + (i - 1) / 3 * 240, "w": 340, "h": 220 },
                "states": [{ "name": "Revealed", "text": "Detail" }]
            })
        })
        .collect();
    objects.push(serde_json::json!({
        "id": "counter",
        "name": "Explored counter",
        "kind": { "type": "text", "text": format!("%{variable}% of 6 explored") },
        "frame": { "x": 80, "y": 620, "w": 1100, "h": 40 }
    }));

    let mut triggers = Vec::new();
    for i in 1..=6 {
        let flag = format!("tile{i}");
        triggers.push(serde_json::json!({
            "action": { "action": "set_variable", "variable": flag, "op": "assign", "value": true },
            "when": { "event": "click", "object": format!("tile{i}") },
            "condition": { "compare": { "variable": flag, "op": "eq", "value": false } }
        }));
        triggers.push(serde_json::json!({
            "action": { "action": "change_state", "object": format!("tile{i}"), "state": "Revealed" },
            "when": { "event": "variable_changes", "variable": flag },
            "condition": { "compare": { "variable": flag, "op": "eq", "value": true } }
        }));
        triggers.push(serde_json::json!({
            "action": { "action": "set_variable", "variable": variable, "op": "add", "value": 1 },
            "when": { "event": "variable_changes", "variable": flag },
            "condition": { "compare": { "variable": flag, "op": "eq", "value": true } }
        }));
        triggers.push(serde_json::json!({
            "action": { "action": "set_variable", "variable": flag, "op": "assign", "value": false },
            "when": { "event": "timeline_starts" }
        }));
        triggers.push(serde_json::json!({
            "action": { "action": "change_state", "object": format!("tile{i}"), "state": "normal" },
            "when": { "event": "timeline_starts" }
        }));
    }
    triggers.push(serde_json::json!({
        "action": { "action": "set_variable", "variable": variable, "op": "assign", "value": 0 },
        "when": { "event": "timeline_starts" }
    }));

    let course = interaction_course(
        serde_json::json!({
            "id": "s1",
            "title": "Reveal grid",
            "objects": objects,
            "triggers": triggers
        }),
        variables,
    );
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.variable(variable), Some(&Value::Number(0.0)));
    assert_eq!(p.object_state("tile2"), Some("normal"));

    p.handle(&click("tile2"));
    assert_eq!(p.object_state("tile2"), Some("Revealed"), "tile 2 opens");
    assert_eq!(p.variable(variable), Some(&Value::Number(1.0)));
    p.handle(&click("tile2"));
    assert_eq!(
        p.variable(variable),
        Some(&Value::Number(1.0)),
        "clicking a revealed tile does not count twice"
    );
    p.handle(&click("tile4"));
    p.handle(&click("tile5"));
    assert_eq!(p.variable(variable), Some(&Value::Number(3.0)));
    assert_eq!(
        p.display_text(&format!("%{variable}% of 6 explored")),
        "3 of 6 explored"
    );
}

#[test]
fn scenario_choices_show_feedback_and_try_again_hides_it() {
    let objects: Vec<_> = (1..=3)
        .map(|i| {
            serde_json::json!({
                "id": format!("b{i}"),
                "name": format!("Choice {i}"),
                "kind": { "type": "button", "label": format!("Choice {i}") },
                "frame": { "x": 100, "y": 200 + (i - 1) * 80, "w": 1000, "h": 60 }
            })
        })
        .collect();
    let layers: Vec<_> = (1..=3)
        .map(|i| {
            let mut layer_objects = vec![serde_json::json!({
                "id": format!("heading{i}"),
                "name": format!("Choice {i} heading"),
                "kind": { "type": "text", "text": if i == 2 { "Good choice" } else { "Think again" } },
                "frame": { "x": 200, "y": 260, "w": 800, "h": 300 }
            })];
            let mut layer_triggers = Vec::new();
            if i != 2 {
                layer_objects.push(serde_json::json!({
                    "id": format!("retry{i}"),
                    "name": format!("Try again {i}"),
                    "kind": { "type": "button", "label": "Try again" },
                    "frame": { "x": 200, "y": 560, "w": 120, "h": 40 }
                }));
                layer_triggers.push(serde_json::json!({
                    "action": { "action": "hide_layer" },
                    "when": { "event": "click", "object": format!("retry{i}") }
                }));
            }
            serde_json::json!({
                "id": format!("ch{i}"),
                "name": format!("Choice {i}"),
                "hide_other_layers": true,
                "objects": layer_objects,
                "triggers": layer_triggers
            })
        })
        .collect();
    let triggers: Vec<_> = (1..=3)
        .map(|i| {
            serde_json::json!({
                "action": { "action": "show_layer", "layer": format!("ch{i}") },
                "when": { "event": "click", "object": format!("b{i}") }
            })
        })
        .collect();
    let course = interaction_course(
        serde_json::json!({
            "id": "s1",
            "title": "Scenario",
            "objects": objects,
            "layers": layers,
            "triggers": triggers
        }),
        serde_json::json!([]),
    );
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    assert!(p.state().visible_layers.is_empty());

    p.handle(&click("b1"));
    assert_eq!(p.state().visible_layers, vec!["ch1"]);
    p.handle(&click("retry1"));
    assert!(
        p.state().visible_layers.is_empty(),
        "Try again closes the feedback"
    );

    p.handle(&click("b2"));
    assert_eq!(p.state().visible_layers, vec!["ch2"]);
    p.handle(&click("b1"));
    assert_eq!(
        p.state().visible_layers,
        vec!["ch1"],
        "choosing again hides the previous feedback"
    );
}

#[test]
fn a_slide_override_hiding_nav_blocks_next_on_that_slide_only() {
    let mut course = nav_course(serde_json::json!({}));
    course.slide_mut("s1").unwrap().player = Some(coursecraft_course::SlidePlayerOverrides {
        show_nav: Some(false),
        show_menu: Some(false),
        ..Default::default()
    });
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    assert!(!p.effective_player().show_nav);
    let fx = p.handle(&Input::Next);
    assert!(warned(&fx));
    assert!(!has(&fx, &slide_entered("s2")));
    assert!(warned(&p.handle(&Input::GoTo { slide: "s3".into() })));
    // A trigger jump is author navigation and still works.
    assert!(has(&p.handle(&click("btn_jump")), &slide_entered("s3")));
    // The next slide has no override, so the course default applies there.
    assert!(p.effective_player().show_nav);
    assert!(p.effective_player().show_menu);
    p.handle(&Input::Previous);
    assert_eq!(p.current_slide().unwrap().id, "s2");
}

#[test]
fn timed_animation_follows_entrance_timing_and_exit() {
    use coursecraft_course::{AnimEffect, Animation, Direction, Easing, Object, Size};
    let json = serde_json::json!({
        "id": "o", "kind": { "type": "text", "text": "Hi" },
        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 50.0 },
        "timing": { "start_ms": 1000, "end_ms": 4000 }
    });
    let Ok(mut obj) = serde_json::from_value::<Object>(json) else {
        panic!("valid object");
    };
    obj.entrance = Some(Animation {
        effect: AnimEffect::with_from("fly_in", Direction::Left),
        duration_ms: 1000,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });
    obj.exit = Some(Animation {
        effect: AnimEffect::new("fade"),
        duration_ms: 500,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });
    let size = Size { w: 1280, h: 720 };
    let sample = |ms| crate::sample_timed_animation(&obj, ms, 10_000, size);
    assert!(sample(999).is_none(), "hidden before it starts");
    let start = sample(1000).map(|s| s.offset.0);
    assert_eq!(start, Some(-300.0), "starts fully off the left edge");
    let mid = sample(1500).map(|s| s.offset.0);
    assert_eq!(mid, Some(-150.0), "halfway in at half the duration");
    assert_eq!(sample(2500), Some(crate::ObjectSample::IDENTITY), "at rest");
    let fading = sample(3750).map(|s| s.opacity);
    assert_eq!(fading, Some(0.5), "half faded halfway through the exit");
    assert!(sample(4000).is_none(), "gone at its end");
}

fn hello_with_try_again() -> Course {
    use coursecraft_course::{
        Action, Color, Event, Layer, LayerPresentation, Object, ObjectKind, Rect, RevisitMode,
        SeekMode, Timing, Trigger,
    };
    let mut c = Course::from_json(HELLO).expect("hello");
    let slide = c.slide_mut("s-quiz").expect("quiz slide");
    slide.layers.push(Layer {
        id: "l-try-again".into(),
        name: "Try Again".into(),
        duration_ms: 5000,
        objects: vec![Object {
            former_group: None,
            place: None,
            phone: None,
            button_set: None,
            id: "btn-try-again-layer".into(),
            name: "Try Again".into(),
            kind: ObjectKind::Button {
                reflection: None,
                soft_edge: None,
                effect_3d: None,
                icon: None,
                label: "Try Again".into(),
                fill: Color("#3B82F6".into()),
                fill_style: None,
                style: None,
                outline: None,
            },
            frame: Rect {
                x: 80.0,
                y: 420.0,
                w: 160.0,
                h: 44.0,
            },
            timing: Timing::default(),
            states: Vec::new(),
            initial_state: "normal".into(),
            state_transition_ms: 0,
            entrance: None,
            exit: None,
            motion_paths: Vec::new(),
            emphasis: Vec::new(),
            focus_order: None,
            decorative: false,
            description: None,
            group: None,
            panel: None,
            rotation: 0.0,
            flip_h: false,
            flip_v: false,
            opacity: 1.0,
            shadow: None,
            backdrop: None,
            glow: None,
            drag: None,
            locked: false,
            editor_hidden: false,
            placeholder: None,
            stretch: false,
        }],
        triggers: vec![Trigger {
            when: Event::Click {
                object: "btn-try-again-layer".into(),
            },
            action: Action::HideLayer { layer: None },
            condition: None,
            disabled: false,
        }],
        hide_other_layers: true,
        pause_base_timeline: false,
        prevent_base_clicks: true,
        hide_base_objects: false,
        hidden_base_objects: Vec::new(),
        hide_when_timeline_ends: false,
        allow_seek: SeekMode::Auto,
        revisit: RevisitMode::Auto,
        cue_points: Vec::new(),
        groups: Vec::new(),
        presentation: LayerPresentation::Standard,
        dialog_label: None,
        dialog_description: None,
    });
    let q = slide.question.as_mut().expect("question");
    q.attempts = 2;
    q.try_again_layer = Some("l-try-again".into());
    c
}

#[test]
fn try_again_layer_wrong_then_right_clears_choice_and_shows_correct() {
    let c = hello_with_try_again();
    let mut p = open_quiz(&c);

    // Attempt 1: wrong answer -> shows try-again layer, does not lock.
    p.handle(&Input::SelectChoice { choice: "a".into() });
    let eff = p.handle(&click("btn-submit"));
    assert!(has(
        &eff,
        &Effect::LayerShown {
            layer: "l-try-again".into()
        }
    ));
    assert!(!eff.iter().any(|e| matches!(
        e,
        Effect::LayerShown { layer } if layer == "incorrect" || layer == "correct"
    )));
    assert!(!p.question_locked());

    // Clicking Try Again closes the layer and clears the learner's choice.
    let eff = p.handle(&click("btn-try-again-layer"));
    assert!(has(
        &eff,
        &Effect::LayerHidden {
            layer: "l-try-again".into()
        }
    ));
    assert!(p.state().selected.is_empty());

    // Attempt 2: right answer -> shows correct layer and locks.
    p.handle(&Input::SelectChoice { choice: "b".into() });
    let eff = p.handle(&click("btn-submit"));
    assert!(has(
        &eff,
        &Effect::LayerShown {
            layer: "correct".into()
        }
    ));
    assert!(p.question_locked());
}

#[test]
fn try_again_layer_wrong_twice_shows_try_again_then_incorrect() {
    let c = hello_with_try_again();
    let mut p = open_quiz(&c);

    // Attempt 1: wrong -> try-again.
    p.handle(&Input::SelectChoice { choice: "a".into() });
    let eff = p.handle(&click("btn-submit"));
    assert!(has(
        &eff,
        &Effect::LayerShown {
            layer: "l-try-again".into()
        }
    ));
    assert!(!p.question_locked());

    p.handle(&click("btn-try-again-layer"));
    assert!(p.state().selected.is_empty());

    // Attempt 2 (last): wrong -> incorrect layer and locked.
    p.handle(&Input::SelectChoice { choice: "c".into() });
    let eff = p.handle(&click("btn-submit"));
    assert!(has(
        &eff,
        &Effect::LayerShown {
            layer: "incorrect".into()
        }
    ));
    assert!(!eff.iter().any(|e| matches!(
        e,
        Effect::LayerShown { layer } if layer == "l-try-again"
    )));
    assert!(p.question_locked());
}

#[test]
fn by_choice_feedback_with_attempts_left_shows_try_again_then_choice_layer_on_final_attempt() {
    let mut c = hello_with_try_again();
    let q = c
        .slide_mut("s-quiz")
        .expect("quiz slide")
        .question
        .as_mut()
        .expect("question");
    for choice in &mut q.choices {
        choice.feedback_layer = Some(if choice.correct {
            "correct".into()
        } else {
            "incorrect".into()
        });
    }
    let mut p = open_quiz(&c);

    // Attempt 1: wrong with attempts left -> the try again layer, not the
    // wrong choice's feedback layer.
    p.handle(&Input::SelectChoice { choice: "a".into() });
    let eff = p.handle(&click("btn-submit"));
    assert!(has(
        &eff,
        &Effect::LayerShown {
            layer: "l-try-again".into()
        }
    ));
    assert!(!eff.iter().any(|e| matches!(
        e,
        Effect::LayerShown { layer } if layer == "incorrect" || layer == "correct"
    )));
    assert!(!p.question_locked());
    p.handle(&click("btn-try-again-layer"));
    assert!(p.state().selected.is_empty());

    // Attempt 2 (final): wrong -> the choice's feedback layer, and locked.
    p.handle(&Input::SelectChoice { choice: "c".into() });
    let eff = p.handle(&click("btn-submit"));
    assert!(has(
        &eff,
        &Effect::LayerShown {
            layer: "incorrect".into()
        }
    ));
    assert!(!eff.iter().any(|e| matches!(
        e,
        Effect::LayerShown { layer } if layer == "l-try-again"
    )));
    assert!(p.question_locked());

    // A correct answer shows the correct choice's layer even with attempts left.
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    let eff = p.handle(&click("btn-submit"));
    assert!(has(
        &eff,
        &Effect::LayerShown {
            layer: "correct".into()
        }
    ));
    assert!(p.question_locked());
}

#[test]
fn safe_resume_re_shows_outcome_layer_on_answered_locked_question() {
    // 1. Answered correctly -> suspend & resume shows correct_layer again.
    let c = hello_with_try_again();
    let mut p = open_quiz(&c);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("btn-submit"));
    assert!(p.question_locked());
    let data = crate::encode_suspend(&c, p.state());

    let restored = crate::decode_suspend(&c, &data).expect("decode suspend");
    let mut resumed = Player::resume(&c, restored).expect("resume");
    let eff = resumed.handle(&Input::Start);
    assert!(has(
        &eff,
        &Effect::LayerShown {
            layer: "correct".into()
        }
    ));
    assert!(
        resumed
            .state()
            .visible_layers
            .contains(&"correct".to_owned())
    );

    // Navigating away and back also re-shows the outcome layer.
    resumed.handle(&Input::Previous);
    let eff = resumed.handle(&Input::Next);
    assert!(has(
        &eff,
        &Effect::LayerShown {
            layer: "correct".into()
        }
    ));

    // 2. Exhausted wrong attempts -> suspend & resume shows incorrect_layer.
    let mut p2 = open_quiz(&c);
    p2.handle(&Input::SelectChoice { choice: "a".into() });
    p2.handle(&click("btn-submit"));
    // After 1 wrong attempt of 2, question is NOT locked: resuming must NOT show outcome layer.
    let mid_data = crate::encode_suspend(&c, p2.state());
    let mid_restored = crate::decode_suspend(&c, &mid_data).expect("decode mid");
    let mut mid_resumed = Player::resume(&c, mid_restored).expect("resume mid");
    let eff = mid_resumed.handle(&Input::Start);
    assert!(
        !eff.iter().any(|e| matches!(e, Effect::LayerShown { .. })),
        "unlocked question should not show outcome layer on resume: {eff:?}"
    );

    // Finish second wrong attempt -> now locked.
    p2.handle(&click("btn-try-again-layer"));
    p2.handle(&Input::SelectChoice { choice: "c".into() });
    p2.handle(&click("btn-submit"));
    assert!(p2.question_locked());
    let fail_data = crate::encode_suspend(&c, p2.state());
    let fail_restored = crate::decode_suspend(&c, &fail_data).expect("decode fail");
    let mut fail_resumed = Player::resume(&c, fail_restored).expect("resume fail");
    let eff = fail_resumed.handle(&Input::Start);
    assert!(has(
        &eff,
        &Effect::LayerShown {
            layer: "incorrect".into()
        }
    ));
}

#[test]
fn variable_to_variable_set_and_compare_and_ignore_case_text_ops() {
    use coursecraft_course::{CmpOp, Condition, ValueSource};

    let mut c = course();
    c.variables.push(coursecraft_course::VariableDef {
        name: "Score".into(),
        value: Value::Number(10.0),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(coursecraft_course::VariableDef {
        name: "BestScore".into(),
        value: Value::Number(25.0),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(coursecraft_course::VariableDef {
        name: "Greeting".into(),
        value: Value::Text("Hello World".into()),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(coursecraft_course::VariableDef {
        name: "Target".into(),
        value: Value::Text("hello world".into()),
        random_start: None,
        empty_when_zero: false,
    });
    c.variables.push(coursecraft_course::VariableDef {
        name: "Matched".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });

    // Click btn-start: Score = BestScore (25), then if Score == BestScore && Greeting eq_ignore_case Target && Greeting contains_ignore_case "WORLD", set Matched = true.
    let s = c.slide_mut("s-intro").unwrap();
    s.triggers.clear();
    s.triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "Score".into(),
            op: VarOp::Assign,
            value: Some(ValueSource::Variable {
                variable: "BestScore".into(),
            }),
        },
        when: Event::Click {
            object: "btn-start".into(),
        },
        condition: None,
        disabled: false,
    });
    s.triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "Matched".into(),
            op: VarOp::Assign,
            value: Some(Value::Bool(true).into()),
        },
        when: Event::Click {
            object: "btn-start".into(),
        },
        condition: Some(Condition::All(vec![
            Condition::Compare {
                variable: "Score".into(),
                op: CmpOp::Eq,
                value: ValueSource::Variable {
                    variable: "BestScore".into(),
                },
            },
            Condition::Compare {
                variable: "Greeting".into(),
                op: CmpOp::EqIgnoreCase,
                value: ValueSource::Variable {
                    variable: "Target".into(),
                },
            },
            Condition::Compare {
                variable: "Greeting".into(),
                op: CmpOp::ContainsIgnoreCase,
                value: Value::Text("WORLD".into()).into(),
            },
        ])),
        disabled: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&click("btn-start"));
    assert_eq!(p.variable("Score"), Some(&Value::Number(25.0)));
    assert_eq!(p.variable("Matched"), Some(&Value::Bool(true)));
}

#[test]
fn a_random_value_is_a_repeatable_whole_number_in_its_range() {
    use coursecraft_course::{RandomRange, ValueSource};

    let mut c = course();
    c.variables.push(coursecraft_course::VariableDef {
        name: "Roll".into(),
        value: Value::Number(0.0),
        random_start: None,
        empty_when_zero: false,
    });
    let s = c.slide_mut("s-intro").unwrap();
    s.triggers.clear();
    // Reversed bounds read the other way round; fractions round to whole numbers.
    s.triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "Roll".into(),
            op: VarOp::Assign,
            value: Some(ValueSource::Random {
                random: RandomRange {
                    min: 6.2.into(),
                    max: 0.9.into(),
                },
            }),
        },
        when: Event::Click {
            object: "btn-start".into(),
        },
        condition: None,
        disabled: false,
    });

    let rolls = |seed: u32| {
        let mut p = Player::with_draw_seed(&c, seed).expect("player");
        p.handle(&Input::Start);
        p.handle(&Input::Tick { ms: 1000 });
        (0..200)
            .map(|_| {
                p.handle(&click("btn-start"));
                match p.variable("Roll") {
                    Some(Value::Number(n)) => *n,
                    other => panic!("Roll is {other:?}"),
                }
            })
            .collect::<Vec<f64>>()
    };
    let a = rolls(3);
    assert_eq!(a, rolls(3), "the same seed gives the same picks");
    assert_ne!(a, rolls(4), "another seed gives other picks");
    assert!(
        a.iter()
            .all(|n| n.fract() == 0.0 && (1.0..=6.0).contains(n))
    );
    for face in 1..=6 {
        assert!(a.contains(&f64::from(face)), "{face} never came up");
    }
}

#[test]
fn a_random_value_with_bad_bounds_warns_and_changes_nothing() {
    use coursecraft_course::{RandomRange, ValueSource};

    let mut c = course();
    c.variables.push(coursecraft_course::VariableDef {
        name: "Roll".into(),
        value: Value::Number(5.0),
        random_start: None,
        empty_when_zero: false,
    });
    let s = c.slide_mut("s-intro").unwrap();
    s.triggers.clear();
    s.triggers.push(Trigger {
        action: Action::SetVariable {
            variable: "Roll".into(),
            op: VarOp::Add,
            value: Some(ValueSource::Random {
                random: RandomRange {
                    min: f64::NAN.into(),
                    max: 3.0.into(),
                },
            }),
        },
        when: Event::Click {
            object: "btn-start".into(),
        },
        condition: None,
        disabled: false,
    });
    // The validator refuses the course, so drive the runtime past it.
    let mut p = Player::new_unvalidated(&c);
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    let out = p.handle(&click("btn-start"));
    assert_eq!(p.variable("Roll"), Some(&Value::Number(5.0)));
    assert!(
        out.iter()
            .any(|e| matches!(e, Effect::Warning { message } if message.contains("random range")))
    );
}

#[test]
fn jump_to_scene_and_last_visited_history_and_resume() {
    use coursecraft_course::SlideTarget;

    let mut c = course();
    // Add a second scene "sc2" with two slides "sc2-a" and "sc2-b".
    let mut sc2_a = c.slide("s-intro").unwrap().clone();
    sc2_a.id = "sc2-a".into();
    sc2_a.triggers.clear();
    sc2_a.triggers.push(Trigger {
        action: Action::JumpToSlide {
            target: SlideTarget::LastVisited,
        },
        when: Event::Click {
            object: "btn-start".into(),
        },
        condition: None,
        disabled: false,
    });
    let mut sc2_b = sc2_a.clone();
    sc2_b.id = "sc2-b".into();
    c.scenes.push(coursecraft_course::Scene {
        id: "sc2".into(),
        title: "Scene 2".into(),
        start_slide: None,
        slides: vec![sc2_a, sc2_b],
    });

    // On s-intro, clicking btn-start jumps to Scene("sc2").
    let s0 = c.slide_mut("s-intro").unwrap();
    s0.triggers.clear();
    s0.triggers.push(Trigger {
        action: Action::JumpToSlide {
            target: SlideTarget::Scene("sc2".into()),
        },
        when: Event::Click {
            object: "btn-start".into(),
        },
        condition: None,
        disabled: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-intro"));

    // Jump from s-intro to sc2 -> lands on sc2-a, history has ["s-intro"].
    let fx = p.handle(&click("btn-start"));
    assert!(has(&fx, &slide_entered("sc2-a")));
    assert_eq!(p.state().visit_history, vec!["s-intro".to_owned()]);

    // Jump to LastVisited on sc2-a -> returns to s-intro, history is now empty.
    p.handle(&Input::Tick { ms: 1000 });
    let fx = p.handle(&click("btn-start"));
    assert!(has(&fx, &slide_entered("s-intro")));
    assert!(p.state().visit_history.is_empty());

    // Cap at 50 entries.
    for i in 0..60 {
        let target = if i % 2 == 0 { "s-tabs" } else { "s-quiz" };
        p.handle(&Input::Jump {
            slide: target.into(),
        });
    }
    assert_eq!(p.state().visit_history.len(), 50);

    // Suspend data does NOT carry visit_history; after resume, LastVisited acts like Previous.
    p.handle(&Input::Jump {
        slide: "sc2-b".into(),
    });
    p.handle(&Input::Tick { ms: 1000 });
    let suspend = crate::encode_suspend(&c, p.state());
    let decoded = crate::decode_suspend(&c, &suspend).expect("decode");
    assert!(decoded.visit_history.is_empty());

    let mut resumed = Player::resume(&c, decoded).expect("resume");
    resumed.handle(&Input::Start);
    resumed.handle(&Input::Tick { ms: 1000 });
    let fx = resumed.handle(&click("btn-start"));
    // Previous slide before sc2-b in play order is sc2-a.
    assert!(has(&fx, &slide_entered("sc2-a")));
}

/// Two scenes over the hello slides: sc1 = [s-intro, s-tabs] starting at
/// s-tabs, sc2 = [s-quiz, s-results] starting at s-results.
fn two_scene_course_with_starts() -> Course {
    let mut c = course();
    let slides = c.scenes[0].slides.clone();
    c.scenes[0].id = "sc1".into();
    c.scenes[0].start_slide = Some("s-tabs".into());
    c.scenes[0].slides = vec![slides[0].clone(), slides[1].clone()];
    c.scenes.push(coursecraft_course::Scene {
        id: "sc2".into(),
        title: "Scene 2".into(),
        start_slide: Some("s-results".into()),
        slides: vec![slides[2].clone(), slides[3].clone()],
    });
    c
}

fn current_id(p: &Player<'_>) -> Option<String> {
    p.current_slide().map(|s| s.id.clone())
}

#[test]
fn course_start_uses_first_scene_start_slide_unless_course_start_slide_set() {
    let c = two_scene_course_with_starts();
    let mut p = Player::new(&c).expect("player");
    assert_eq!(current_id(&p).as_deref(), Some("s-tabs"));
    let fx = p.handle(&Input::Start);
    assert!(has(&fx, &slide_entered("s-tabs")), "{fx:?}");

    // The course start_slide still wins over the scene start.
    let mut c = two_scene_course_with_starts();
    c.start_slide = Some("s-intro".into());
    let mut p = Player::new(&c).expect("player");
    assert_eq!(current_id(&p).as_deref(), Some("s-intro"));
    let fx = p.handle(&Input::Start);
    assert!(has(&fx, &slide_entered("s-intro")), "{fx:?}");
}

#[test]
fn jump_to_scene_lands_on_scene_start_slide() {
    use coursecraft_course::SlideTarget;

    let mut c = two_scene_course_with_starts();
    let s0 = c.slide_mut("s-intro").unwrap();
    s0.triggers.clear();
    s0.triggers.push(Trigger {
        action: Action::JumpToSlide {
            target: SlideTarget::Scene("sc2".into()),
        },
        when: Event::Click {
            object: "btn-start".into(),
        },
        condition: None,
        disabled: false,
    });
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Jump {
        slide: "s-intro".into(),
    });
    p.handle(&Input::Tick { ms: 1000 });
    let fx = p.handle(&click("btn-start"));
    assert!(has(&fx, &slide_entered("s-results")), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some("s-results"));
}

#[test]
fn next_crossing_a_scene_lands_on_the_start_slide_previous_is_always_adjacent() {
    let c = two_scene_course_with_starts();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    // Next within sc1 is the ordinary next slide.
    p.handle(&Input::Jump {
        slide: "s-intro".into(),
    });
    let fx = p.handle(&Input::Next);
    assert!(has(&fx, &slide_entered("s-tabs")), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some("s-tabs"));
    // Next from the last slide of sc1 enters sc2 at its start slide,
    // skipping sc2's first slide (s-quiz).
    let fx = p.handle(&Input::Next);
    assert!(has(&fx, &slide_entered("s-results")), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some("s-results"));

    // Previous from sc2's first slide goes to the adjacent slide in play
    // order (sc1's last slide, s-tabs, which is also sc1's start slide in
    // this fixture; the start-aware case is covered below).
    p.handle(&Input::Jump {
        slide: "s-quiz".into(),
    });
    assert_eq!(current_id(&p).as_deref(), Some("s-quiz"));
    let fx = p.handle(&Input::Previous);
    assert!(has(&fx, &slide_entered("s-tabs")), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some("s-tabs"));
    // Previous within a scene is the ordinary previous slide.
    let fx = p.handle(&Input::Previous);
    assert!(has(&fx, &slide_entered("s-intro")), "{fx:?}");
}

#[test]
fn previous_and_next_crossing_a_scene_without_start_slides_are_adjacent() {
    // Regression: with no start slide set anywhere, Previous from sc2's
    // first slide must land on sc1's last slide (not sc1's first slide,
    // which the effective-start fallback would give), and Next from sc1's
    // last slide must land on sc2's first slide.
    let mut c = two_scene_course_with_starts();
    c.scenes[0].start_slide = None;
    c.scenes[1].start_slide = None;
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    // Next from sc1's last slide (s-tabs) enters sc2 at its first slide.
    p.handle(&Input::Jump {
        slide: "s-tabs".into(),
    });
    let fx = p.handle(&Input::Next);
    assert!(has(&fx, &slide_entered("s-quiz")), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some("s-quiz"));
    // Previous from sc2's first slide (s-quiz) goes back to sc1's last
    // slide (s-tabs), the adjacent slide in play order.
    let fx = p.handle(&Input::Previous);
    assert!(has(&fx, &slide_entered("s-tabs")), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some("s-tabs"));
}

#[test]
fn previous_crossing_a_scene_ignores_the_destination_scenes_start_slide() {
    // Regression: even when the destination scene has a start slide set,
    // Previous (button or swipe) lands on the adjacent slide in play
    // order, never on that scene's start slide. Here sc1's start slide is
    // its first slide (s-intro), so the two rules differ observably.
    let mut c = two_scene_course_with_starts();
    c.scenes[0].start_slide = Some("s-intro".into());
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Jump {
        slide: "s-quiz".into(),
    });
    assert_eq!(current_id(&p).as_deref(), Some("s-quiz"));
    // Previous button: adjacent slide is sc1's last (s-tabs), not its
    // start slide (s-intro).
    let fx = p.handle(&Input::Previous);
    assert!(has(&fx, &slide_entered("s-tabs")), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some("s-tabs"));
    // Swipe Previous is the same jump: same adjacent landing.
    p.handle(&Input::Jump {
        slide: "s-quiz".into(),
    });
    let fx = p.handle(&Input::SwipePrevious);
    assert!(has(&fx, &slide_entered("s-tabs")), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some("s-tabs"));
}

#[test]
fn menu_row_lands_on_the_named_slide_not_the_scene_start() {
    // A menu row names a specific slide: clicking sc2's first slide row
    // from sc1 opens that slide, not sc2's start slide. The start slide
    // applies to entering a scene from outside (scene jump, Next across
    // the boundary, course start), and `can_go_to` gates the named slide.
    let c = two_scene_course_with_starts();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Jump {
        slide: "s-intro".into(),
    });
    let fx = p.handle(&Input::GoTo {
        slide: "s-quiz".into(),
    });
    assert!(has(&fx, &slide_entered("s-quiz")), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some("s-quiz"));
    assert!(!warned(&fx), "{fx:?}");
}

#[test]
fn restricted_menu_opens_the_named_slide_when_a_scene_starts_on_a_draw() {
    // sc2 starts on its draw slide. Visiting s2 and the drawn q1 unlocks
    // s2 in a restricted menu; the menu pick must open s2 itself (the old
    // scene-entry redirect resolved the pick to the draw slide id, which
    // is never in `visited`, so the pick was refused forever).
    let c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "restricted-draw",
        "title": "Restricted Draw",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "navigation": "restricted" },
        "banks": [{
            "id": "bank1", "title": "Bank",
            "slides": [{
                "id": "q1", "title": "Q1", "duration_ms": 5000,
                "question": { "kind": "multiple_choice", "prompt": "Pick",
                    "choices": [
                        { "id": "a", "text": "A", "correct": true },
                        { "id": "b", "text": "B", "correct": false }
                    ] }
            }]
        }],
        "scenes": [
            { "id": "sc1", "title": "Scene 1", "slides": [
                { "id": "s1", "title": "One", "duration_ms": 5000 }
            ] },
            { "id": "sc2", "title": "Scene 2", "start_slide": "s-draw", "slides": [
                { "id": "s2", "title": "Two", "duration_ms": 5000 },
                { "id": "s-draw", "title": "Draw", "duration_ms": 5000,
                  "draw": { "bank": "bank1", "count": 1 } }
            ] }
        ]
    }))
    .expect("course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Jump { slide: "s2".into() });
    p.handle(&Input::Next);
    assert_eq!(current_id(&p).as_deref(), Some("q1"));
    p.handle(&Input::Jump { slide: "s1".into() });
    let fx = p.handle(&Input::GoTo { slide: "s2".into() });
    assert!(!warned(&fx), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some("s2"));
}

#[test]
fn menu_pick_in_a_preview_subset_lands_on_the_named_slide() {
    // The subset holds s-quiz but not sc2's start slide (s-results): the
    // menu pick must land on the named slide inside the subset.
    let c = two_scene_course_with_starts();
    let mut p = Player::with_preview_subset(&c, 0, &["s-intro".to_owned(), "s-quiz".to_owned()])
        .expect("preview player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::GoTo {
        slide: "s-quiz".into(),
    });
    assert!(!warned(&fx), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some("s-quiz"));
    assert!(!p.take_preview_boundary());
}

#[test]
fn empty_first_scene_starts_on_the_next_scenes_start_slide() {
    let c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "empty-first-logic",
        "title": "Empty First",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            { "id": "sc1", "title": "Scene 1", "slides": [] },
            { "id": "sc2", "title": "Scene 2", "start_slide": "s2", "slides": [
                { "id": "s1", "title": "One", "duration_ms": 5000 },
                { "id": "s2", "title": "Two", "duration_ms": 5000 }
            ] }
        ]
    }))
    .expect("course");
    let mut p = Player::new(&c).expect("player");
    assert_eq!(current_id(&p).as_deref(), Some("s2"));
    let fx = p.handle(&Input::Start);
    assert!(has(&fx, &slide_entered("s2")), "{fx:?}");
}

/// A slide on a master whose one object carries a 1s entrance animation.
fn master_animation_course(hide: bool, placeholder: bool) -> Course {
    let object = if placeholder {
        serde_json::json!({
            "id": "ph", "placeholder": "text",
            "kind": { "type": "text", "text": "" },
            "frame": { "x": 0, "y": 0, "w": 100, "h": 60 },
            "entrance": { "effect": { "type": "fade" }, "duration_ms": 1000, "easing": "linear" }
        })
    } else {
        serde_json::json!({
            "id": "shape1",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
            "frame": { "x": 0, "y": 0, "w": 100, "h": 60 },
            "entrance": { "effect": { "type": "fade" }, "duration_ms": 1000, "easing": "linear" }
        })
    };
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "master-wake",
        "title": "Master Wake",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_seekbar": false },
        "masters": [{ "id": "m1", "title": "Master 1", "objects": [object] }],
        "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [{
            "id": "s1", "title": "One", "duration_ms": 5000,
            "master": "m1", "hide_master_graphics": hide
        }] }]
    }))
    .expect("course")
}

#[test]
fn hidden_master_objects_do_not_drive_animation_wakes() {
    let c = master_animation_course(true, false);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.next_wake_ms(), Some(5000));
    assert!(p.sample_master_object("shape1").is_none());
    assert!(p.sample_master_object_parts("shape1", 1).is_none());
}

#[test]
fn master_placeholder_animation_does_not_drive_wakes() {
    let c = master_animation_course(false, true);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_ne!(p.next_wake_ms(), Some(0));
    assert_eq!(p.next_wake_ms(), Some(5000));
}

#[test]
fn scene_start_on_a_draw_slide_starts_at_its_first_question() {
    let mut c = course_with_draw(5, 2, "s-draw");
    c.scenes[0].start_slide = Some("s-draw".into());
    let mut p = Player::new(&c).expect("player");
    let ids = play_ids(&p);
    let fx = p.handle(&Input::Start);
    assert!(has(&fx, &slide_entered(&ids[2])), "{fx:?}");
    assert_eq!(current_id(&p).as_deref(), Some(ids[2].as_str()));
}

fn lightbox_quiz_course() -> Course {
    let mut c = retry_review_course();
    // Add a button on s1 to open s-results as a lightbox, and make s1 revisit: resume.
    c.scenes[0].slides[0].revisit = RevisitMode::Resume;
    c.scenes[0].slides[0].objects.push(
        serde_json::from_value::<Object>(serde_json::json!({
            "id": "btn-lb",
            "kind": { "type": "button", "label": "Open Results" },
            "frame": { "x": 0.0, "y": 300.0, "w": 120.0, "h": 40.0 }
        }))
        .expect("btn-lb"),
    );
    c.scenes[0].slides[0].triggers.push(Trigger {
        action: Action::LightboxSlide {
            slide: "s-results".into(),
        },
        when: Event::Click {
            object: "btn-lb".into(),
        },
        condition: None,
        disabled: false,
    });
    c
}

#[test]
fn retry_quiz_closes_open_lightbox() {
    let c = lightbox_quiz_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    answer_q1(&mut p);
    p.handle(&click("btn-lb"));
    assert!(p.state().lightbox.is_some());

    let fx = p.handle(&click("btn-retry"));
    assert!(p.state().lightbox.is_none(), "lightbox should be closed");
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::LightboxClosed { slide } if slide == "s-results")),
        "expected LightboxClosed, got {fx:?}"
    );
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-q1"));
}

#[test]
fn review_quiz_and_exit_review_close_open_lightbox() {
    let c = lightbox_quiz_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    answer_q1(&mut p);
    p.handle(&click("btn-lb"));
    assert!(p.state().lightbox.is_some());

    let fx = p.handle(&click("btn-review"));
    assert!(
        p.state().lightbox.is_none(),
        "lightbox should be closed on review"
    );
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::LightboxClosed { slide } if slide == "s-results")),
        "expected LightboxClosed on review, got {fx:?}"
    );
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-q1"));

    // Open a lightbox while reviewing, then exit_review must close it too.
    let mut c2 = c.clone();
    let s_q1 = c2.slide_mut("s-q1").expect("s-q1");
    s_q1.objects.push(
        serde_json::from_value::<Object>(serde_json::json!({
            "id": "btn-lb-rev",
            "kind": { "type": "button", "label": "Open Results" },
            "frame": { "x": 0.0, "y": 400.0, "w": 120.0, "h": 40.0 }
        }))
        .expect("btn-lb-rev"),
    );
    s_q1.triggers.push(Trigger {
        action: Action::LightboxSlide {
            slide: "s-results".into(),
        },
        when: Event::Click {
            object: "btn-lb-rev".into(),
        },
        condition: None,
        disabled: false,
    });
    let mut p2 = Player::new(&c2).expect("player");
    p2.handle(&Input::Start);
    answer_q1(&mut p2);
    p2.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    p2.handle(&click("btn-review"));
    p2.handle(&click("btn-lb-rev"));
    assert!(p2.state().lightbox.is_some());
    let fx2 = p2.handle(&Input::ExitReview);
    assert!(
        p2.state().lightbox.is_none(),
        "lightbox should be closed on exit_review"
    );
    assert!(
        fx2.iter()
            .any(|e| matches!(e, Effect::LightboxClosed { slide } if slide == "s-results")),
        "expected LightboxClosed on exit_review, got {fx2:?}"
    );
}

#[test]
fn resume_saves_the_resumed_slide_when_leaving_it() {
    let mut c = Course::from_json(HELLO).expect("hello");
    c.scenes[0].slides[0].revisit = RevisitMode::Resume;
    c.scenes[0].slides[0].duration_ms = 5000;
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    let saved = p.state().clone();

    let mut resumed = Player::resume(&c, saved).expect("resume");
    resumed.handle(&Input::Start);
    resumed.handle(&Input::Tick { ms: 500 });
    resumed.handle(&Input::Jump {
        slide: c.scenes[0].slides[1].id.clone(),
    });
    resumed.handle(&Input::Jump {
        slide: c.scenes[0].slides[0].id.clone(),
    });
    assert_eq!(
        resumed.state().base.ms,
        1500,
        "resumed slide should save its clock when left"
    );
}

#[test]
fn go_to_respects_navigation_lock_while_lightbox_is_open() {
    let mut c = timer_course();
    c.player.navigation = NavMode::Locked;
    c.player.show_menu = true;
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("btn-open"));
    assert!(p.state().lightbox.is_some());

    let fx = p.handle(&Input::GoTo {
        slide: "s-box".into(),
    });
    assert!(warned(&fx), "expected warning when navigation is locked");
    assert!(p.state().lightbox.is_some(), "lightbox should stay open");
}

#[test]
fn retry_quiz_with_banks_runs_leave_steps_before_replacing_slides() {
    let mut c = course_with_draw(10, 1, "draw1");
    for s in &mut c.banks[0].slides {
        s.revisit = RevisitMode::Resume;
        s.triggers.push(Trigger {
            action: Action::RetryQuiz,
            when: Event::Click {
                object: "btn".into(),
            },
            condition: None,
            disabled: false,
        });
        s.objects.push(
            serde_json::from_value::<Object>(serde_json::json!({
                "id": "btn",
                "kind": { "type": "button", "label": "Retry" },
                "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 40.0 }
            }))
            .expect("btn"),
        );
    }
    let mut p = Player::with_draw_seed(&c, 1).expect("player");
    p.handle(&Input::Start);
    while p.current_slide().is_some_and(|s| s.question.is_none()) {
        p.handle(&Input::Next);
    }
    p.handle(&Input::Tick { ms: 1234 });
    let old_first = p.current_slide().expect("slide").id.clone();
    p.handle(&click("btn"));
    let new_first = p.current_slide().expect("slide").id.clone();
    assert_ne!(old_first, new_first);
    assert!(
        !p.state().saved_slides.contains_key(&new_first),
        "new slide at draw index must not inherit old slide's saved state"
    );
}

#[test]
fn check_intersections_skips_when_no_intersection_triggers_and_fires_when_present() {
    let mut c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "intersections-skip",
        "title": "Intersections Skip",
        "slide_size": { "w": 800, "h": 600 },
        "variables": [{ "name": "hit", "value": 0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "objects": [
                    {
                        "id": "a",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" },
                        "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "b",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" },
                        "frame": { "x": 50.0, "y": 50.0, "w": 100.0, "h": 100.0 }
                    }
                ],
                "triggers": []
            }]
        }]
    }))
    .expect("course");

    // Without any intersection trigger, overlapping objects do not populate intersecting_pairs.
    let mut p_no_trig = Player::new(&c).expect("player");
    p_no_trig.handle(&Input::Start);
    assert!(p_no_trig.state().intersecting_pairs.is_empty());

    // With a disabled intersection trigger, still skipped.
    c.scenes[0].slides[0].triggers.push(
        serde_json::from_value(serde_json::json!({
            "when": { "event": "objects_intersect", "a": "a", "b": "b" },
            "action": { "action": "set_variable", "variable": "hit", "op": "assign", "value": 1 },
            "disabled": true
        }))
        .expect("trigger"),
    );
    let mut p_disabled = Player::new(&c).expect("player");
    p_disabled.handle(&Input::Start);
    assert!(p_disabled.state().intersecting_pairs.is_empty());
    assert_eq!(p_disabled.variable("hit"), Some(&Value::Number(0.0)));

    // Enable the trigger: intersection is detected on slide start.
    c.scenes[0].slides[0].triggers[0].disabled = false;
    let mut p_enabled = Player::new(&c).expect("player");
    p_enabled.handle(&Input::Start);
    assert!(!p_enabled.state().intersecting_pairs.is_empty());
    assert_eq!(p_enabled.variable("hit"), Some(&Value::Number(1.0)));
}

#[test]
fn resume_trusted_matches_full_resume_including_draw_seed_fallback() {
    let c = course_with_draw(4, 2, "draw1");
    let mut p = Player::with_draw_seed(&c, 7).expect("player");
    let plan = p.play_plan();
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 250 });
    p.handle(&Input::Next);
    let saved = p.state().clone();

    let mut full = Player::resume(&c, saved.clone()).expect("full resume");
    let mut trusted = Player::resume_trusted(&c, saved, &plan).expect("trusted resume");
    assert_eq!(
        full.current_slide().map(|s| s.id.as_str()),
        trusted.current_slide().map(|s| s.id.as_str())
    );
    let full_ids: Vec<&str> = full.play_order().iter().map(|s| s.id.as_str()).collect();
    let trusted_ids: Vec<&str> = trusted.play_order().iter().map(|s| s.id.as_str()).collect();
    assert_eq!(full_ids, trusted_ids);
    assert_eq!(
        full.handle(&Input::Tick { ms: 200 }),
        trusted.handle(&Input::Tick { ms: 200 })
    );

    // If draw_seed changed (e.g. after RetryQuiz), resume_trusted falls back to full resume.
    let mut other_seed_state = p.state().clone();
    other_seed_state.draw_seed = 99;
    let full_other = Player::resume(&c, other_seed_state.clone()).expect("full other");
    let trusted_other =
        Player::resume_trusted(&c, other_seed_state, &plan).expect("trusted fallback");
    let full_other_ids: Vec<&str> = full_other
        .play_order()
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    let trusted_other_ids: Vec<&str> = trusted_other
        .play_order()
        .iter()
        .map(|s| s.id.as_str())
        .collect();
    assert_eq!(full_other_ids, trusted_other_ids);
}

#[test]
fn reach_points_buffer_reuse_fires_base_and_layer_reaches_in_order() {
    let mut c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "reach-buf",
        "title": "Reach Buf",
        "slide_size": { "w": 800, "h": 600 },
        "variables": [{ "name": "seq", "value": "" }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "duration_ms": 2000,
                "cue_points": [{ "id": "cue1", "name": "C1", "at_ms": 300 }],
                "layers": [{
                    "id": "l1",
                    "name": "L1",
                    "duration_ms": 1000,
                    "triggers": [{
                        "when": { "event": "timeline_reaches", "ms": 400, "layer": "l1" },
                        "action": { "action": "set_variable", "variable": "seq", "op": "assign", "value": "layer400" }
                    }]
                }],
                "triggers": [
                    {
                        "when": { "event": "timeline_reaches", "ms": 500 },
                        "action": { "action": "set_variable", "variable": "seq", "op": "assign", "value": "base500" }
                    },
                    {
                        "when": { "event": "timeline_reaches", "ms": 0, "cue": "cue1" },
                        "action": { "action": "show_layer", "layer": "l1" }
                    },
                    {
                        "when": { "event": "timeline_reaches", "ms": 200 },
                        "action": { "action": "set_variable", "variable": "seq", "op": "assign", "value": "disabled" },
                        "disabled": true
                    }
                ]
            }]
        }]
    }))
    .expect("course");
    c.scenes[0].slides[0].duration_ms = 2000;

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 250 });
    assert_eq!(p.variable("seq"), Some(&Value::Text(String::new())));
    // Crosses cue1 at 300ms -> shows layer l1.
    p.handle(&Input::Tick { ms: 100 });
    assert_eq!(p.state().visible_layers, vec!["l1".to_owned()]);
    // Base advances to 500 (fires base500), layer advances to 150.
    p.handle(&Input::Tick { ms: 150 });
    assert_eq!(p.variable("seq"), Some(&Value::Text("base500".into())));
    // Layer advances to 450 (fires layer400).
    p.handle(&Input::Tick { ms: 300 });
    assert_eq!(p.variable("seq"), Some(&Value::Text("layer400".into())));
}

#[test]
fn video_cues_borrow_fires_pauses_and_seeks_backwards_correctly() {
    let c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "video-cues",
        "title": "Video Cues",
        "slide_size": { "w": 800, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "objects": [{
                    "id": "vid",
                    "kind": {
                        "type": "video",
                        "src": "v.mp4",
                        "autoplay": true,
                        "cues": [
                            { "id": "c1", "name": "C1", "at_ms": 500.0, "pause": false },
                            { "id": "c2", "name": "C2", "at_ms": 1000.0, "pause": true }
                        ]
                    },
                    "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 300.0 }
                }]
            }]
        }]
    }))
    .expect("course");

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx1 = p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 600.0,
        duration_ms: None,
        since_ms: None,
    });
    assert!(has(
        &fx1,
        &Effect::CueReached {
            object: "vid".into(),
            cue: "c1".into()
        }
    ));
    // Backward seek re-arms c1.
    p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 100.0,
        duration_ms: None,
        since_ms: None,
    });
    let fx2 = p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 600.0,
        duration_ms: None,
        since_ms: None,
    });
    assert!(has(
        &fx2,
        &Effect::CueReached {
            object: "vid".into(),
            cue: "c1".into()
        }
    ));
    // Advance to pausing cue c2.
    let fx3 = p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 1100.0,
        duration_ms: None,
        since_ms: None,
    });
    assert!(has(
        &fx3,
        &Effect::CueReached {
            object: "vid".into(),
            cue: "c2".into()
        }
    ));
    assert!(has(
        &fx3,
        &Effect::Media {
            object: "vid".into(),
            op: MediaOp::Pause
        }
    ));
}

#[test]
fn keyboard_objects_uses_precomputed_pointer_trigger_set() {
    let c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "ptr-cache",
        "title": "Pointer Cache",
        "slide_size": { "w": 800, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "objects": [
                    { "id": "clicked", "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" }, "frame": { "x": 0.0, "y": 0.0, "w": 50.0, "h": 50.0 } },
                    { "id": "hovered", "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" }, "frame": { "x": 60.0, "y": 0.0, "w": 50.0, "h": 50.0 } },
                    { "id": "disabled_ptr", "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" }, "frame": { "x": 120.0, "y": 0.0, "w": 50.0, "h": 50.0 } },
                    { "id": "plain", "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" }, "frame": { "x": 180.0, "y": 0.0, "w": 50.0, "h": 50.0 } }
                ],
                "layers": [{
                    "id": "l1",
                    "name": "L1",
                    "objects": [
                        { "id": "layer_obj", "kind": { "type": "shape", "shape": "rectangle", "fill": "#ffffff" }, "frame": { "x": 240.0, "y": 0.0, "w": 50.0, "h": 50.0 } }
                    ],
                    "triggers": [
                        { "when": { "event": "hover_end", "object": "layer_obj" }, "action": { "action": "hide_layer", "layer": "l1" } }
                    ]
                }],
                "triggers": [
                    { "when": { "event": "click", "object": "clicked" }, "action": { "action": "show_layer", "layer": "l1" } },
                    { "when": { "event": "hover_start", "object": "hovered" }, "action": { "action": "show_layer", "layer": "l1" } },
                    { "when": { "event": "click", "object": "disabled_ptr" }, "action": { "action": "show_layer", "layer": "l1" }, "disabled": true }
                ]
            }]
        }]
    }))
    .expect("course");

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.keyboard_objects(), vec!["clicked", "hovered"]);
    p.handle(&click("clicked"));
    assert_eq!(
        p.keyboard_objects(),
        vec!["clicked", "hovered", "layer_obj"]
    );
}

#[test]
fn exit_animations_with_slide_transition_fly_out_and_disappear() {
    use crate::ObjectSample;
    use coursecraft_course::{
        AnimEffect, Animation, Direction, Easing, Transition, TransitionEffect,
    };

    let make_course = |transition: Option<Transition>| {
        let mut c = Course::from_json(HELLO).expect("hello");
        let s = c.slide_mut("s-intro").expect("s-intro");
        s.duration_ms = 5000;
        s.transition = transition;
        s.objects = vec![
            serde_json::from_value(serde_json::json!({
                "id": "obj-fly",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                "timing": { "start_ms": 0, "end_ms": null },
                "exit": {
                    "effect": { "type": "fly_in", "from": "left" },
                    "duration_ms": 1000,
                    "easing": "linear"
                }
            }))
            .expect("obj-fly"),
            serde_json::from_value(serde_json::json!({
                "id": "obj-disappear",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#10B981" },
                "frame": { "x": 400.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                "timing": { "start_ms": 0, "end_ms": null },
                "exit": {
                    "effect": { "type": "fade" },
                    "duration_ms": 1000,
                    "easing": "linear"
                }
            }))
            .expect("obj-disappear"),
            serde_json::from_value(serde_json::json!({
                "id": "obj-hard-end",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#F59E0B" },
                "frame": { "x": 700.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                "timing": { "start_ms": 0, "end_ms": 5000 }
            }))
            .expect("obj-hard-end"),
        ];
        s.triggers.clear();
        c
    };

    for trans in [
        None,
        Some(Transition {
            effect: TransitionEffect::Fade,
            duration_ms: 500,
        }),
        Some(Transition {
            effect: TransitionEffect::Push {
                from: Direction::Right,
            },
            duration_ms: 500,
        }),
        Some(Transition {
            effect: TransitionEffect::Cover {
                from: Direction::Bottom,
            },
            duration_ms: 500,
        }),
    ] {
        let c = make_course(trans.clone());
        let mut p = Player::new(&c).expect("player");
        p.handle(&Input::Start);

        // Before exit window (t = 3500ms): both at rest.
        p.handle(&Input::Tick { ms: 3500 });
        assert_eq!(p.sample_object("obj-fly"), Some(ObjectSample::IDENTITY));
        assert_eq!(
            p.sample_object("obj-disappear"),
            Some(ObjectSample::IDENTITY)
        );
        assert_eq!(
            p.sample_object("obj-hard-end"),
            Some(ObjectSample::IDENTITY)
        );

        // Mid-exit (t = 4500ms, exit is 4000..5000): Fly out moved left by 50% of (100+200)=150px,
        // Disappear faded to 0.5 opacity.
        p.handle(&Input::Tick { ms: 1000 });
        let fly_mid = p.sample_object("obj-fly").expect("fly mid-exit");
        assert!(
            (fly_mid.offset.0 - (-150.0)).abs() < 1e-3,
            "fly out should move at mid-exit with transition {trans:?}, got {:?}",
            fly_mid.offset
        );
        let fade_mid = p.sample_object("obj-disappear").expect("fade mid-exit");
        assert!(
            (fade_mid.opacity - 0.5).abs() < 1e-3,
            "disappear should fade at mid-exit with transition {trans:?}, got {}",
            fade_mid.opacity
        );
        assert_eq!(
            p.sample_object("obj-hard-end"),
            Some(ObjectSample::IDENTITY)
        );

        // End of timeline (t = 5000ms): all exited / ended.
        p.handle(&Input::Tick { ms: 500 });
        assert!(p.sample_object("obj-fly").is_none());
        assert!(p.sample_object("obj-disappear").is_none());
        assert!(p.sample_object("obj-hard-end").is_none());
        assert!(warned(&p.handle(&click("obj-fly"))));
        assert!(warned(&p.handle(&click("obj-disappear"))));
    }

    // Silence unused import warning if needed by using Animation/AnimEffect directly.
    let _ = Animation {
        effect: AnimEffect::new("zoom"),
        duration_ms: 500,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    };
}

#[test]
fn every_exit_effect_with_and_without_transition_and_entrance_exit() {
    use crate::ObjectSample;
    use coursecraft_course::{
        AnimEffect, Animation, Direction, Easing, Transition, TransitionEffect,
    };

    let effects = [
        AnimEffect::new("fade"),
        AnimEffect::with_from("fly_in", Direction::Left),
        AnimEffect::with_from("fly_in", Direction::Right),
        AnimEffect::with_from("fly_in", Direction::Top),
        AnimEffect::with_from("fly_in", Direction::Bottom),
        AnimEffect::new("zoom"),
        AnimEffect::with_from("wipe", Direction::Left),
        AnimEffect::with_from("float", Direction::Bottom),
    ];

    for with_transition in [false, true] {
        for effect in &effects {
            let mut c = Course::from_json(HELLO).expect("hello");
            let s = c.slide_mut("s-intro").expect("s-intro");
            s.duration_ms = 4000;
            s.transition = with_transition.then_some(Transition {
                effect: TransitionEffect::Fade,
                duration_ms: 500,
            });
            s.objects = vec![
                serde_json::from_value(serde_json::json!({
                    "id": "obj",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                    "timing": { "start_ms": 0, "end_ms": null }
                }))
                .expect("obj"),
            ];
            s.objects[0].entrance = Some(Animation {
                effect: AnimEffect::new("fade"),
                duration_ms: 1000,
                easing: Easing::Linear,
                sequence: Default::default(),
                paragraph_starts_ms: None,
            });
            s.objects[0].exit = Some(Animation {
                effect: effect.clone(),
                duration_ms: 1000,
                easing: Easing::Linear,
                sequence: Default::default(),
                paragraph_starts_ms: None,
            });
            s.triggers.clear();

            let mut p = Player::new(&c).expect("player");
            p.handle(&Input::Start);

            // Entrance mid (t = 500ms)
            p.handle(&Input::Tick { ms: 500 });
            let ent = p.sample_object("obj").expect("entering");
            assert!((ent.opacity - 0.5).abs() < 1e-3);

            // At rest (t = 2000ms)
            p.handle(&Input::Tick { ms: 1500 });
            assert_eq!(p.sample_object("obj"), Some(ObjectSample::IDENTITY));

            // Exit mid (t = 3500ms)
            p.handle(&Input::Tick { ms: 1500 });
            let ex = p.sample_object("obj").expect("exiting");
            assert_ne!(
                ex,
                ObjectSample::IDENTITY,
                "exit {effect:?} (transition={with_transition}) must animate at mid-exit"
            );

            // End (t = 4000ms)
            p.handle(&Input::Tick { ms: 500 });
            assert!(p.sample_object("obj").is_none());
        }
    }
}

#[test]
fn m31_17_last_visited_after_bank_redraw_drains_stale_entries_and_never_loops() {
    use coursecraft_course::SlideTarget;

    let mut c = course_with_draw(10, 2, "draw1");
    // Add btn-back (LastVisited) to s-intro, every bank slide, and a trailing s-results slide.
    let back_btn: Object = serde_json::from_value(serde_json::json!({
        "id": "btn-back",
        "kind": { "type": "button", "label": "Back" },
        "frame": { "x": 0.0, "y": 100.0, "w": 80.0, "h": 40.0 }
    }))
    .expect("btn-back");
    let back_trigger = Trigger {
        action: Action::JumpToSlide {
            target: SlideTarget::LastVisited,
        },
        when: Event::Click {
            object: "btn-back".into(),
        },
        condition: None,
        disabled: false,
    };

    for slide in &mut c.scenes[0].slides {
        slide.objects.push(back_btn.clone());
        slide.triggers.push(back_trigger.clone());
        if slide.id == "s-results" {
            slide.objects.push(
                serde_json::from_value::<Object>(serde_json::json!({
                    "id": "btn-retry",
                    "kind": { "type": "button", "label": "Retry" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 40.0 }
                }))
                .expect("btn-retry"),
            );
            slide.triggers.push(Trigger {
                action: Action::RetryQuiz,
                when: Event::Click {
                    object: "btn-retry".into(),
                },
                condition: None,
                disabled: false,
            });
        }
    }
    for slide in &mut c.banks[0].slides {
        slide.objects.push(back_btn.clone());
        slide.triggers.push(back_trigger.clone());
    }

    let mut p = Player::with_draw_seed(&c, 1).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-intro"));

    // Visit s-intro -> s-tabs -> bank1 -> bank2 -> s-results.
    p.handle(&Input::Next);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-tabs"));
    p.handle(&Input::Next);
    let q1 = p.current_slide().expect("q1").id.clone();
    p.handle(&Input::Next);
    let q2 = p.current_slide().expect("q2").id.clone();
    p.handle(&Input::Next);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-results"));
    assert_eq!(
        p.state().visit_history,
        vec![
            "s-intro".to_owned(),
            "s-tabs".to_owned(),
            q1.clone(),
            q2.clone()
        ]
    );

    // Retry quiz redraws the bank (replacing q1/q2) and enters the first redrawn slide.
    p.handle(&click("btn-retry"));
    let q3 = p.current_slide().expect("q3").id.clone();
    assert_ne!(q3, q1);
    assert_ne!(q3, q2);
    assert!(p.slide_position(&q1).is_none(), "old q1 must be gone");
    assert!(p.slide_position(&q2).is_none(), "old q2 must be gone");

    // LastVisited #1 on q3 -> pops "s-results", enters s-results.
    let fx1 = p.handle(&click("btn-back"));
    assert!(has(&fx1, &slide_entered("s-results")));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-results"));

    // LastVisited #2 on s-results -> drains stale q2, q1, pops "s-tabs", enters s-tabs.
    let fx2 = p.handle(&click("btn-back"));
    assert!(has(&fx2, &slide_entered("s-tabs")));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-tabs"));
    assert_eq!(p.state().visit_history, vec!["s-intro".to_owned()]);

    // LastVisited #3 on s-tabs -> pops "s-intro", enters s-intro, drains history to [].
    let fx3 = p.handle(&click("btn-back"));
    assert!(has(&fx3, &slide_entered("s-intro")));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-intro"));
    assert!(
        p.state().visit_history.is_empty(),
        "stale entries must be drained, got {:?}",
        p.state().visit_history
    );

    // LastVisited #4 on s-intro (index 0) -> does NOT re-enter s-intro.
    let fx4 = p.handle(&click("btn-back"));
    assert!(
        !fx4.iter().any(|e| matches!(e, Effect::SlideEntered { .. })),
        "LastVisited on slide 0 with empty history must not loop/re-enter, got {fx4:?}"
    );
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s-intro"));
}

#[test]
fn m31_17_last_visited_skips_self_duplicates_and_handles_preview_subset() {
    use coursecraft_course::SlideTarget;

    let mut c = course_with_draw(10, 1, "draw1");
    let back_btn: Object = serde_json::from_value(serde_json::json!({
        "id": "btn-back",
        "kind": { "type": "button", "label": "Back" },
        "frame": { "x": 0.0, "y": 100.0, "w": 80.0, "h": 40.0 }
    }))
    .expect("btn-back");
    let back_trigger = Trigger {
        action: Action::JumpToSlide {
            target: SlideTarget::LastVisited,
        },
        when: Event::Click {
            object: "btn-back".into(),
        },
        condition: None,
        disabled: false,
    };
    for slide in &mut c.scenes[0].slides {
        slide.objects.push(back_btn.clone());
        slide.triggers.clear();
        slide.triggers.push(back_trigger.clone());
        if slide.id == "s-results" {
            slide.objects.push(
                serde_json::from_value::<Object>(serde_json::json!({
                    "id": "btn-retry",
                    "kind": { "type": "button", "label": "Retry" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 40.0 }
                }))
                .expect("btn-retry"),
            );
            slide.triggers.push(Trigger {
                action: Action::RetryQuiz,
                when: Event::Click {
                    object: "btn-retry".into(),
                },
                condition: None,
                disabled: false,
            });
        }
    }
    for slide in &mut c.banks[0].slides {
        slide.objects.push(back_btn.clone());
        slide.triggers.clear();
        slide.triggers.push(back_trigger.clone());
    }

    // Case 1: consecutive/self-matching entries in visit_history are skipped until a different slide.
    let mut p2 = Player::with_draw_seed(&c, 1).expect("player2");
    p2.handle(&Input::Start);
    p2.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    p2.handle(&Input::Jump {
        slide: "s-intro".into(),
    });
    p2.handle(&Input::Jump {
        slide: "s-tabs".into(),
    });
    p2.handle(&Input::Next); // q1
    let q1_id = p2.current_slide().expect("q1").id.clone();
    p2.handle(&Input::Jump {
        slide: "s-results".into(),
    });
    p2.handle(&click("btn-retry")); // removes q1_id, pushes "s-results", enters q2.
    let q2_id = p2.current_slide().expect("q2").id.clone();
    assert_ne!(q1_id, q2_id);

    // LastVisited on q2 -> pops "s-results", enters s-results.
    let fx_q2 = p2.handle(&click("btn-back"));
    assert!(has(&fx_q2, &slide_entered("s-results")));
    // LastVisited on s-results -> drains missing q1_id, pops "s-tabs", enters s-tabs.
    let fx_back = p2.handle(&click("btn-back"));
    assert!(has(&fx_back, &slide_entered("s-tabs")));
    assert_eq!(p2.current_slide().map(|s| s.id.as_str()), Some("s-tabs"));
    assert_eq!(
        p2.state().visit_history,
        vec![
            "s-intro".to_owned(),
            "s-results".to_owned(),
            "s-intro".to_owned()
        ]
    );
    // Next LastVisited from s-tabs pops "s-intro" and enters s-intro.
    let fx_intro1 = p2.handle(&click("btn-back"));
    assert!(has(&fx_intro1, &slide_entered("s-intro")));
    // Next LastVisited from s-intro pops "s-results" and enters s-results.
    let fx_res = p2.handle(&click("btn-back"));
    assert!(has(&fx_res, &slide_entered("s-results")));
    // Next LastVisited from s-results pops "s-intro" and enters s-intro, draining history.
    let fx_intro2 = p2.handle(&click("btn-back"));
    assert!(has(&fx_intro2, &slide_entered("s-intro")));
    assert!(p2.state().visit_history.is_empty());

    // Case 2: preview subset with single slide hits preview boundary on LastVisited at index 0.
    let mut prev =
        Player::with_preview_subset(&c, 0, &["s-intro".to_owned()]).expect("preview subset");
    prev.handle(&Input::Start);
    let fx_prev = prev.handle(&click("btn-back"));
    assert!(
        !fx_prev
            .iter()
            .any(|e| matches!(e, Effect::SlideEntered { .. }))
    );
    assert!(prev.preview_boundary_hit);
}

/// W-01: `Player::next_wake_ms` returns `None` before start, while paused,
/// after the slide timeline finishes, and after the course exits.
#[test]
fn w01_next_wake_ms_none_when_not_started_paused_ended_or_finished() {
    let mut c = Course::from_json(
        r#"{
          "schema_version": 1,
          "id": "w01-idle",
          "title": "W01 Idle",
          "slide_size": { "w": 960, "h": 540 },
          "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
              "id": "s1",
              "title": "Slide 1",
              "duration_ms": 2000,
              "objects": [{
                "id": "btn-exit",
                "kind": { "type": "button", "label": "Exit" },
                "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 40.0 }
              }],
              "triggers": [{
                "when": { "event": "click", "object": "btn-exit" },
                "action": { "action": "exit_course" }
              }]
            }]
          }]
        }"#,
    )
    .expect("valid course");
    c.player.show_seekbar = false;

    let mut p = Player::new(&c).expect("player");
    assert_eq!(p.next_wake_ms(), None, "not started yet");

    p.handle(&Input::Start);
    assert_eq!(p.next_wake_ms(), Some(2000), "running towards timeline end");

    p.handle(&Input::PlayerPause);
    assert_eq!(p.next_wake_ms(), None, "paused by learner");

    p.handle(&Input::PlayerResume);
    assert_eq!(p.next_wake_ms(), Some(2000), "resumed");

    p.handle(&Input::Tick { ms: 2000 });
    assert_eq!(p.next_wake_ms(), None, "timeline finished");

    // Start a fresh player and exit while timeline is still active.
    let mut p2 = Player::new(&c).expect("player2");
    p2.handle(&Input::Start);
    assert!(p2.next_wake_ms().is_some());
    p2.handle(&click("btn-exit"));
    assert!(p2.state().exited);
    assert_eq!(p2.next_wake_ms(), None, "course exited");
}

/// W-01: `Player::next_wake_ms` returns `Some(0)` during active entrance,
/// exit, and motion path animations, and sleeps between them.
#[test]
fn w01_next_wake_ms_immediate_during_entrance_exit_and_motion_path() {
    use coursecraft_course::{AnimEffect, Animation, Easing, MotionPath, Point};

    let mut c = Course::from_json(
        r##"{
          "schema_version": 1,
          "id": "w01-anim",
          "title": "W01 Anim",
          "slide_size": { "w": 960, "h": 540 },
          "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
              "id": "s1",
              "title": "Slide 1",
              "duration_ms": 5000,
              "objects": [
                {
                  "id": "box1",
                  "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                  "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 100.0 },
                  "timing": { "start_ms": 1000, "end_ms": 3000 }
                },
                {
                  "id": "btn-move",
                  "kind": { "type": "button", "label": "Move" },
                  "frame": { "x": 200.0, "y": 10.0, "w": 100.0, "h": 40.0 }
                }
              ],
              "triggers": [{
                "when": { "event": "click", "object": "btn-move" },
                "action": { "action": "move_on_path", "object": "btn-move", "path": "p1" }
              }]
            }]
          }]
        }"##,
    )
    .expect("valid course");
    c.player.show_seekbar = false;

    let slide = c.slide_mut("s1").expect("s1");
    let box1 = slide
        .objects
        .iter_mut()
        .find(|o| o.id == "box1")
        .expect("box1");
    box1.entrance = Some(Animation {
        effect: AnimEffect::new("fade"),
        duration_ms: 400,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });
    box1.exit = Some(Animation {
        effect: AnimEffect::new("fade"),
        duration_ms: 300,
        easing: Easing::Linear,
        sequence: Default::default(),
        paragraph_starts_ms: None,
    });
    let btn = slide
        .objects
        .iter_mut()
        .find(|o| o.id == "btn-move")
        .expect("btn-move");
    btn.motion_paths = vec![MotionPath {
        clock: Default::default(),
        start_ms: None,
        id: "p1".into(),
        points: vec![Point { x: 0.0, y: 0.0 }, Point { x: 120.0, y: 0.0 }],
        duration_ms: 600,
        easing: Easing::Linear,
        relative: true,
        controls: Vec::new(),
        orient: false,
        reverse: false,
        auto_reverse: false,
        restart: Default::default(),
        repeat: 1,
        speed_px_s: None,
    }];

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // Waiting for box1 entrance at 1000 ms.
    assert_eq!(p.next_wake_ms(), Some(1000));
    p.handle(&Input::Tick { ms: 1000 });
    // Entrance runs [1000, 1400).
    assert_eq!(p.next_wake_ms(), Some(0));
    p.handle(&Input::Tick { ms: 200 });
    assert_eq!(p.next_wake_ms(), Some(0));
    p.handle(&Input::Tick { ms: 200 });
    // Now at 1400; exit starts at 3000 - 300 = 2700 -> delta 1300.
    assert_eq!(p.next_wake_ms(), Some(1300));
    p.handle(&Input::Tick { ms: 1300 });
    // Exit runs [2700, 3000).
    assert_eq!(p.next_wake_ms(), Some(0));
    p.handle(&Input::Tick { ms: 300 });
    // Now at 3000; slide ends at 5000 -> delta 2000.
    assert_eq!(p.next_wake_ms(), Some(2000));

    // Start a motion path on btn-move -> immediate wake while running.
    p.handle(&click("btn-move"));
    assert_eq!(p.next_wake_ms(), Some(0));
    p.handle(&Input::Tick { ms: 300 });
    assert_eq!(p.next_wake_ms(), Some(0));
    p.handle(&Input::Tick { ms: 300 });
    // Path finished at t = 3600; 1400 ms remain until slide ends at 5000.
    assert_eq!(p.next_wake_ms(), Some(1400));
}

/// W-01: `Player::next_wake_ms` returns exact delays to object start, cue point,
/// `timeline_reaches`, and timeline end, and caps at 100 ms when the seekbar is visible.
#[test]
fn w01_next_wake_ms_exact_delay_to_object_start_cue_point_and_timeline_reaches() {
    let mut c = Course::from_json(
        r##"{
          "schema_version": 1,
          "id": "w01-delays",
          "title": "W01 Delays",
          "slide_size": { "w": 960, "h": 540 },
          "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
              "id": "s1",
              "title": "Slide 1",
              "duration_ms": 8000,
              "objects": [{
                "id": "late-box",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 100.0 },
                "timing": { "start_ms": 1500 }
              }],
              "cue_points": [
                { "id": "cue1", "name": "Cue 1", "at_ms": 2500 }
              ],
              "triggers": [{
                "when": { "event": "timeline_reaches", "ms": 4000 },
                "action": { "action": "change_state", "object": "late-box", "state": "normal" }
              }]
            }]
          }]
        }"##,
    )
    .expect("valid course");
    c.player.show_seekbar = false;

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    assert_eq!(p.next_wake_ms(), Some(1500), "delay to object start");
    p.handle(&Input::Tick { ms: 1500 });
    assert_eq!(p.next_wake_ms(), Some(1000), "delay to cue point at 2500");
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(
        p.next_wake_ms(),
        Some(1500),
        "delay to timeline_reaches at 4000"
    );
    p.handle(&Input::Tick { ms: 1500 });
    assert_eq!(
        p.next_wake_ms(),
        Some(4000),
        "delay to timeline end at 8000"
    );

    // With seekbar visible, the wake delay caps at 100 ms (10 fps seekbar).
    c.player.show_seekbar = true;
    let mut p_seek = Player::new(&c).expect("player with seekbar");
    p_seek.handle(&Input::Start);
    assert_eq!(p_seek.next_wake_ms(), Some(100));
}

/// W-01: `Player::next_wake_ms` covers running timers, visible layer clocks,
/// and playing video, Lottie, and audio (captioned and uncaptioned).
#[test]
fn w01_next_wake_ms_covers_timers_visible_layer_clocks_and_playing_media() {
    let mut c = Course::from_json(
        r#"{
          "schema_version": 1,
          "id": "w01-sources",
          "title": "W01 Sources",
          "slide_size": { "w": 960, "h": 540 },
          "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
              "id": "s1",
              "title": "Slide 1",
              "duration_ms": 10000,
              "objects": [
                {
                  "id": "t1",
                  "kind": { "type": "timer", "duration_ms": 5000, "autostart": true },
                  "frame": { "x": 10.0, "y": 10.0, "w": 120.0, "h": 40.0 }
                },
                {
                  "id": "btn-layer",
                  "kind": { "type": "button", "label": "Layer" },
                  "frame": { "x": 10.0, "y": 60.0, "w": 100.0, "h": 40.0 }
                },
                {
                  "id": "aud-plain",
                  "kind": { "type": "audio", "src": "voice.mp3", "autoplay": false },
                  "frame": { "x": 10.0, "y": 110.0, "w": 48.0, "h": 48.0 }
                },
                {
                  "id": "aud-cc",
                  "kind": { "type": "audio", "src": "voice.mp3", "autoplay": false, "captions": "voice.vtt" },
                  "frame": { "x": 70.0, "y": 110.0, "w": 48.0, "h": 48.0 }
                },
                {
                  "id": "vid1",
                  "kind": { "type": "video", "src": "clip.mp4", "autoplay": false },
                  "frame": { "x": 130.0, "y": 110.0, "w": 200.0, "h": 120.0 }
                },
                {
                  "id": "lot1",
                  "kind": { "type": "lottie", "src": "anim.json", "autoplay": false },
                  "frame": { "x": 350.0, "y": 110.0, "w": 120.0, "h": 120.0 }
                }
              ],
              "layers": [{
                "id": "l1",
                "name": "Layer 1",
                "duration_ms": 2000,
                "cue_points": [{ "id": "lcue", "name": "Layer Cue", "at_ms": 700 }]
              }],
              "triggers": [
                {
                  "when": { "event": "click", "object": "btn-layer" },
                  "action": { "action": "show_layer", "layer": "l1" }
                },
                {
                  "when": { "event": "click", "object": "aud-plain" },
                  "action": { "action": "play_media", "object": "aud-plain" }
                },
                {
                  "when": { "event": "click", "object": "aud-cc" },
                  "action": { "action": "play_media", "object": "aud-cc" }
                },
                {
                  "when": { "event": "click", "object": "vid1" },
                  "action": { "action": "play_media", "object": "vid1" }
                },
                {
                  "when": { "event": "click", "object": "lot1" },
                  "action": { "action": "play_media", "object": "lot1" }
                }
              ]
            }]
          }]
        }"#,
    )
    .expect("valid course");
    c.player.show_seekbar = false;

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // Running countdown timer caps wake at 100 ms for crisp second updates.
    assert_eq!(p.next_wake_ms(), Some(100));
    p.handle(&Input::Tick { ms: 4960 });
    assert_eq!(p.next_wake_ms(), Some(40), "remaining timer < 100 ms");
    p.handle(&Input::Tick { ms: 40 });
    // Timer finished at t = 5000; 5000 ms left on base slide.
    assert_eq!(p.next_wake_ms(), Some(5000));
    // Finish base slide.
    p.handle(&Input::Tick { ms: 5000 });
    assert_eq!(p.next_wake_ms(), None);

    // Showing a visible layer wakes for the layer's cue point and end.
    p.handle(&click("btn-layer"));
    assert_eq!(p.next_wake_ms(), Some(700));
    p.handle(&Input::Tick { ms: 700 });
    assert_eq!(p.next_wake_ms(), Some(1300));
    p.handle(&Input::Tick { ms: 1300 });
    assert_eq!(p.next_wake_ms(), None);

    // Playing plain audio wakes at 50 ms polling cadence.
    p.handle(&click("aud-plain"));
    assert_eq!(p.next_wake_ms(), Some(50));
    p.handle(&Input::MediaEnded {
        object: "aud-plain".into(),
        since_ms: None,
        duration_ms: None,
    });
    assert_eq!(p.next_wake_ms(), None);

    // Playing captioned audio wakes immediately.
    p.handle(&click("aud-cc"));
    assert_eq!(p.next_wake_ms(), Some(0));
    p.handle(&Input::MediaEnded {
        object: "aud-cc".into(),
        since_ms: None,
        duration_ms: None,
    });
    assert_eq!(p.next_wake_ms(), None);

    // Playing video wakes immediately.
    p.handle(&click("vid1"));
    assert_eq!(p.next_wake_ms(), Some(0));
    p.handle(&Input::MediaEnded {
        object: "vid1".into(),
        since_ms: None,
        duration_ms: None,
    });
    assert_eq!(p.next_wake_ms(), None);

    // Playing Lottie wakes immediately.
    p.handle(&click("lot1"));
    assert_eq!(p.next_wake_ms(), Some(0));
    p.handle(&Input::MediaEnded {
        object: "lot1".into(),
        since_ms: None,
        duration_ms: None,
    });
    assert_eq!(p.next_wake_ms(), None);
}

/// W-01: `Player::next_wake_ms` scales non-zero wake delays by playback speed.
#[test]
fn w01_next_wake_ms_scales_with_playback_speed() {
    let mut c = Course::from_json(
        r##"{
          "schema_version": 1,
          "id": "w01-speed",
          "title": "W01 Speed",
          "slide_size": { "w": 960, "h": 540 },
          "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
              "id": "s1",
              "title": "Slide 1",
              "duration_ms": 4000,
              "objects": [{
                "id": "late",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 100.0 },
                "timing": { "start_ms": 1000 }
              }]
            }]
          }]
        }"##,
    )
    .expect("valid course");
    c.player.show_seekbar = false;
    c.player.show_speed = true;

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.next_wake_ms(), Some(1000));

    p.handle(&Input::SetSpeed { rate: 2.0 });
    assert_eq!(p.next_wake_ms(), Some(500));

    p.handle(&Input::SetSpeed { rate: 0.5 });
    assert_eq!(p.next_wake_ms(), Some(2000));

    p.handle(&Input::SetSpeed { rate: 1.5 });
    assert_eq!(p.next_wake_ms(), Some(667));
}

#[test]
fn m37_golden_suspend_data_resume() {
    let c = course();
    let mut p = Player::new(&c).expect("player");
    to_quiz(&mut p);

    // Record a graded quiz answer on s-quiz so slide, visited slides, modified
    // object states (tab1/tab2/tab3 visited, btn-next normal), modified variable
    // (tabs_seen = 3), and quiz answers are all exercised in the golden payload.
    p.handle(&Input::SelectChoice { choice: "b".into() });
    let fx = p.handle(&click("btn-submit"));
    assert!(has(
        &fx,
        &Effect::QuestionAnswered {
            slide: "s-quiz".into(),
            correct: true,
            points: 10,
            attempts_left: Some(1),
        }
    ));

    const GOLDEN_SUSPEND: &str = "cc1:AAIDAAECAQEEAAMBAwIDAwABAAEAAAAAAAAIQAECAQEK";
    let encoded = crate::suspend::encode_suspend_v1(&c, p.state());
    assert_eq!(
        encoded, GOLDEN_SUSPEND,
        "pre-M37 suspend_data changed: got {encoded:?}"
    );

    let decoded = decode_suspend(&c, GOLDEN_SUSPEND).expect("decode golden suspend_data");
    assert_eq!(decoded.slide, p.state().slide);
    assert_eq!(decoded.visited, p.state().visited);
    assert_eq!(decoded.object_states, p.state().object_states);
    assert_eq!(decoded.variables, p.state().variables);
    assert_eq!(decoded.answers, p.state().answers);

    let mut resumed = Player::resume(&c, decoded).expect("resume from golden suspend_data");
    let start_fx = resumed.handle(&Input::Start);
    assert_eq!(start_fx.first(), Some(&slide_entered("s-quiz")));
    assert_eq!(
        resumed.current_slide().map(|s| s.id.as_str()),
        Some("s-quiz")
    );
    assert_eq!(resumed.state().visited, p.state().visited);
    assert_eq!(resumed.state().object_states, p.state().object_states);
    assert_eq!(resumed.variable("tabs_seen"), Some(&Value::Number(3.0)));
    assert_eq!(resumed.state().answers, p.state().answers);
    assert_eq!(
        crate::suspend::encode_suspend_v1(&c, resumed.state()),
        GOLDEN_SUSPEND
    );
}

fn gb_03_course() -> Course {
    use coursecraft_course::{
        Color, Condition, Group, Layer, Rect, Scene, ShapeKind, StateDef, TextStyle, Timing,
    };

    let make_obj = |id: &str, group: Option<&str>, states: Vec<StateDef>| Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: id.into(),
        name: id.into(),
        kind: ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: ShapeKind::Rectangle,
            fill: Color("#2F6FEB".into()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: Vec::new(),
        },
        frame: Rect {
            x: 100.0,
            y: 100.0,
            w: 160.0,
            h: 48.0,
        },
        timing: Timing::default(),
        states,
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: group.map(str::to_owned),
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    };

    let mut label = make_obj("m-label", Some("g-btn"), Vec::new());
    label.kind = ObjectKind::Text {
        fill: None,
        text: "Back".into(),
        style: TextStyle::default(),
        runs: Vec::new(),
        paragraphs: Vec::new(),
        autofit: coursecraft_course::Autofit::None,
        text_style: None,
        outline: None,
        point_text: false,
    };

    let state = |name: &str| StateDef {
        name: name.into(),
        ..StateDef::default()
    };

    let slide = Slide {
        hide_from_menu: false,
        hide_master_graphics: false,
        hidden_placeholders: Vec::new(),
        component_copies: Vec::new(),
        preserve: false,
        text_levels: Vec::new(),
        cursor: None,
        title_from_slide: None,
        id: "s1".into(),
        uid: String::new(),
        title: "Interactive groups".into(),
        duration_ms: 5000,
        background: None,
        background_fill: None,
        background_layers: Vec::new(),
        objects: vec![
            make_obj(
                "m-bg",
                Some("g-btn"),
                vec![
                    state("hover"),
                    state("down"),
                    state("selected"),
                    state("custom_lit"),
                ],
            ),
            make_obj("m-icon", Some("g-btn"), vec![state("hover")]),
            label,
            make_obj("v-bg", Some("g-visit"), vec![state("visited")]),
            make_obj("v-txt", Some("g-visit"), Vec::new()),
            make_obj("btn-disable", None, Vec::new()),
            make_obj("btn-hide", None, Vec::new()),
            make_obj("btn-check-cond", None, Vec::new()),
        ],
        layers: Vec::<Layer>::new(),
        groups: vec![
            Group {
                id: "g-btn".into(),
                name: "Back button".into(),
                interactive: true,
                initial_state: "normal".into(),
                focus_order: None,
                description: None,
                entrance: None,
                exit: None,
                emphasis: Vec::new(),
            },
            Group {
                id: "g-visit".into(),
                name: "Visit button".into(),
                interactive: true,
                initial_state: "normal".into(),
                focus_order: None,
                description: None,
                entrance: None,
                exit: None,
                emphasis: Vec::new(),
            },
        ],
        triggers: vec![
            Trigger {
                action: Action::SetVariable {
                    variable: "group_clicks".into(),
                    op: VarOp::Add,
                    value: Some(Value::Number(1.0).into()),
                },
                when: Event::Click {
                    object: "g-btn".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::SetVariable {
                    variable: "member_clicks".into(),
                    op: VarOp::Add,
                    value: Some(Value::Number(1.0).into()),
                },
                when: Event::Click {
                    object: "m-icon".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::SetVariable {
                    variable: "hover_starts".into(),
                    op: VarOp::Add,
                    value: Some(Value::Number(1.0).into()),
                },
                when: Event::HoverStart {
                    object: "g-btn".into(),
                    restore_on_end: false,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::SetVariable {
                    variable: "hover_ends".into(),
                    op: VarOp::Add,
                    value: Some(Value::Number(1.0).into()),
                },
                when: Event::HoverEnd {
                    object: "g-btn".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::SetVariable {
                    variable: "member_hovers".into(),
                    op: VarOp::Add,
                    value: Some(Value::Number(1.0).into()),
                },
                when: Event::HoverStart {
                    object: "m-bg".into(),
                    restore_on_end: false,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::SetVariable {
                    variable: "state_events".into(),
                    op: VarOp::Add,
                    value: Some(Value::Number(1.0).into()),
                },
                when: Event::StateChanges {
                    object: "g-btn".into(),
                    to: None,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::ChangeState {
                    object: "g-btn".into(),
                    state: "disabled".into(),
                },
                when: Event::Click {
                    object: "btn-disable".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::ChangeState {
                    object: "m-label".into(),
                    state: "hidden".into(),
                },
                when: Event::Click {
                    object: "btn-hide".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::SetVariable {
                    variable: "cond_hit".into(),
                    op: VarOp::Assign,
                    value: Some(Value::Bool(true).into()),
                },
                when: Event::Click {
                    object: "btn-check-cond".into(),
                },
                condition: Some(Condition::All(vec![
                    Condition::ObjectState {
                        object: "g-btn".into(),
                        state: "selected".into(),
                        is: true,
                    },
                    Condition::ObjectState {
                        object: "m-bg".into(),
                        state: "selected".into(),
                        is: true,
                    },
                ])),
                disabled: false,
            },
        ],
        cue_points: Vec::new(),
        question: None,
        draw: None,
        transition: None,
        notes: String::new(),
        master: None,
        revisit: RevisitMode::Auto,
        player: None,
        pack: String::new(),
    };

    Course {
        accepted_checks: Vec::new(),
        schema_version: 1,
        build_id: None,
        id: "gb03".into(),
        title: "GB-03".into(),
        slide_size: coursecraft_course::Size::default(),
        variables: vec![
            VariableDef {
                name: "group_clicks".into(),
                value: Value::Number(0.0),
                random_start: None,
                empty_when_zero: false,
            },
            VariableDef {
                name: "member_clicks".into(),
                value: Value::Number(0.0),
                random_start: None,
                empty_when_zero: false,
            },
            VariableDef {
                name: "hover_starts".into(),
                value: Value::Number(0.0),
                random_start: None,
                empty_when_zero: false,
            },
            VariableDef {
                name: "hover_ends".into(),
                value: Value::Number(0.0),
                random_start: None,
                empty_when_zero: false,
            },
            VariableDef {
                name: "member_hovers".into(),
                value: Value::Number(0.0),
                random_start: None,
                empty_when_zero: false,
            },
            VariableDef {
                name: "state_events".into(),
                value: Value::Number(0.0),
                random_start: None,
                empty_when_zero: false,
            },
            VariableDef {
                name: "cond_hit".into(),
                value: Value::Bool(false),
                random_start: None,
                empty_when_zero: false,
            },
        ],
        scenes: vec![Scene {
            id: "sc1".into(),
            title: "Scene 1".into(),
            start_slide: None,
            slides: vec![slide],
        }],
        masters: Vec::new(),
        templates: Vec::new(),
        feedback_layouts: None,
        components: Vec::new(),
        banks: Vec::new(),
        start_slide: None,
        quiz: None,
        tracking: Default::default(),
        player: coursecraft_course::PlayerSettings::default(),
        theme: coursecraft_course::Theme::default(),
        language: None,
        strings: std::collections::BTreeMap::new(),
        fonts: Vec::new(),
        background_audio: None,
        text_styles: Vec::new(),
        comments: Vec::new(),
        menu: None,
        languages: Vec::new(),
        shown: None,
        resources: Vec::new(),
        glossary: Vec::new(),
        quizzes: Vec::new(),
        question_defaults: coursecraft_course::QuestionDefaults::default(),
        editor: coursecraft_course::EditorSettings::default(),
    }
}

fn assert_shared_state(p: &Player<'_>, ids: &[&str], expected: &str) {
    for id in ids {
        assert_eq!(p.object_state(id), Some(expected), "state for {id}");
    }
}

fn gb_03_verify_hover_disabled_and_hidden(p: &mut Player<'_>, all_btn: &[&str]) {
    // HoverStart / HoverEnd fire once for the group and keep existing member hover trigger working
    let fx = p.handle(&Input::HoverStart {
        object: "g-btn".into(),
    });
    assert!(!warned(&fx));
    assert_eq!(p.variable("hover_starts"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("member_hovers"), Some(&Value::Number(1.0)));
    let fx = p.handle(&Input::HoverEnd {
        object: "m-label".into(),
    });
    assert!(!warned(&fx));
    assert_eq!(p.variable("hover_ends"), Some(&Value::Number(1.0)));

    // ChangeState("disabled") disables all members and swallows clicks silently
    let fx = p.handle(&click("btn-disable"));
    assert!(has(
        &fx,
        &Effect::StateChanged {
            object: "g-btn".into(),
            state: "disabled".into(),
        }
    ));
    assert_shared_state(p, all_btn, "disabled");
    let clicks_before = p.variable("group_clicks").cloned();
    assert!(p.handle(&click("g-btn")).is_empty());
    assert!(p.handle(&click("m-icon")).is_empty());
    assert_eq!(p.variable("group_clicks"), clicks_before.as_ref());

    // ChangeState via member id to "hidden" hides all members; subsequent click/hover warns
    let fx = p.handle(&click("btn-hide"));
    assert!(has(
        &fx,
        &Effect::StateChanged {
            object: "g-btn".into(),
            state: "hidden".into(),
        }
    ));
    assert_shared_state(p, all_btn, "hidden");
    assert!(warned(&p.handle(&click("g-btn"))));
    assert!(warned(&p.handle(&Input::HoverStart {
        object: "m-bg".into(),
    })));
}

#[test]
fn gb_03_interactive_group_states_triggers_and_member_triggers() {
    let c = gb_03_course();
    let mut p = Player::new(&c).expect("valid interactive group course");
    p.handle(&Input::Start);

    let all_btn = ["g-btn", "m-bg", "m-icon", "m-label"];
    assert!(p.is_interactive_group("g-btn"));
    assert!(!p.is_interactive_group("m-bg"));
    assert_eq!(p.interactive_group_of("m-bg"), Some("g-btn"));
    assert_eq!(p.interactive_group_of("m-icon"), Some("g-btn"));
    assert_eq!(p.interactive_group_of("m-label"), Some("g-btn"));
    assert_eq!(p.interactive_group_of("btn-disable"), None);
    assert_eq!(p.group_members("g-btn").len(), 3);
    assert_shared_state(&p, &all_btn, "normal");

    // Clicking group ID fires group click once, keeps existing member click working,
    // and toggles built-in "selected" once across all members.
    let fx = p.handle(&click("g-btn"));
    assert_eq!(p.variable("group_clicks"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("member_clicks"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("state_events"), Some(&Value::Number(1.0)));
    let state_fx: Vec<_> = fx
        .iter()
        .filter(|e| matches!(e, Effect::StateChanged { .. }))
        .collect();
    assert_eq!(
        state_fx,
        vec![&Effect::StateChanged {
            object: "g-btn".into(),
            state: "selected".into(),
        }]
    );
    assert_shared_state(&p, &all_btn, "selected");

    // Condition::ObjectState matches both group id and member id
    p.handle(&click("btn-check-cond"));
    assert_eq!(p.variable("cond_hit"), Some(&Value::Bool(true)));

    // Clicking a member without its own trigger fires group click once and toggles back to normal
    let fx = p.handle(&click("m-bg"));
    assert_eq!(p.variable("group_clicks"), Some(&Value::Number(2.0)));
    assert_eq!(p.variable("member_clicks"), Some(&Value::Number(1.0)));
    assert!(has(
        &fx,
        &Effect::StateChanged {
            object: "g-btn".into(),
            state: "normal".into(),
        }
    ));
    assert_shared_state(&p, &all_btn, "normal");

    // Clicking member "m-icon" directly fires group click once AND m-icon's click trigger once
    p.handle(&click("m-icon"));
    assert_eq!(p.variable("group_clicks"), Some(&Value::Number(3.0)));
    assert_eq!(p.variable("member_clicks"), Some(&Value::Number(2.0)));
    assert_eq!(p.object_state("g-btn"), Some("selected"));

    // Built-in "visited" applies once across all members
    let fx = p.handle(&click("v-txt"));
    assert!(has(
        &fx,
        &Effect::StateChanged {
            object: "g-visit".into(),
            state: "visited".into(),
        }
    ));
    assert_shared_state(&p, &["g-visit", "v-bg", "v-txt"], "visited");
    let fx2 = p.handle(&click("g-visit"));
    assert!(!fx2.iter().any(|e| matches!(e, Effect::StateChanged { .. })));

    gb_03_verify_hover_disabled_and_hidden(&mut p, &all_btn);
}

#[test]
fn gb_04_interactive_group_keyboard_objects_and_focus() {
    use coursecraft_course::{
        Color, Group, Layer, LayerPresentation, Rect, Scene, ScrollBar, ShapeKind, StateDef, Timing,
    };

    let shape = |id: &str, group: Option<&str>, y: f32, panel: Option<&str>| Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: id.into(),
        name: id.into(),
        kind: ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: ShapeKind::Rectangle,
            fill: Color("#2F6FEB".into()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: Vec::new(),
        },
        frame: Rect {
            x: 80.0,
            y,
            w: 140.0,
            h: 44.0,
        },
        timing: Timing::default(),
        states: vec![StateDef {
            name: "selected".into(),
            ..StateDef::default()
        }],
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: group.map(str::to_owned),
        panel: panel.map(str::to_owned),
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    };

    let mut btn_before = shape("btn-before", None, 20.0, None);
    btn_before.kind = ObjectKind::Button {
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        icon: None,
        label: "Before".into(),
        fill: Color("#2F6FEB".into()),
        fill_style: None,
        style: None,
        outline: None,
    };

    // Even a Button member inside an interactive group must be omitted individually.
    let mut member_btn = shape("m-btn", Some("g-btn"), 80.0, None);
    member_btn.kind = ObjectKind::Button {
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        icon: None,
        label: "Inside".into(),
        fill: Color("#2F6FEB".into()),
        fill_style: None,
        style: None,
        outline: None,
    };

    let mut scroll_panel = shape("panel", None, 200.0, None);
    scroll_panel.frame = Rect {
        x: 40.0,
        y: 200.0,
        w: 300.0,
        h: 150.0,
    };
    scroll_panel.kind = ObjectKind::ScrollPanel {
        content_height: 800.0,
        bar: ScrollBar::Visible,
    };

    let slide = Slide {
        hide_from_menu: false,
        hide_master_graphics: false,
        hidden_placeholders: Vec::new(),
        component_copies: Vec::new(),
        preserve: false,
        text_levels: Vec::new(),
        cursor: None,
        title_from_slide: None,
        id: "s1".into(),
        uid: String::new(),
        title: "Keyboard order".into(),
        duration_ms: 5000,
        background: None,
        background_fill: None,
        background_layers: Vec::new(),
        objects: vec![
            btn_before,
            member_btn,
            shape("m-icon", Some("g-btn"), 80.0, None),
            shape("m-lbl", Some("g-btn"), 80.0, None),
            scroll_panel,
            // Inside scroll panel, initially below viewport (y = 650 > 200 + 150)
            shape("sp-a", Some("g-scrolled"), 650.0, Some("panel")),
            shape("sp-b", Some("g-scrolled"), 660.0, Some("panel")),
            shape("ctl-show-prevent", None, 10.0, None),
            shape("ctl-show-hide", None, 10.0, None),
            shape("ctl-hide-layers", None, 10.0, None),
            shape("ctl-disable-group", None, 10.0, None),
            shape("ctl-hide-group", None, 10.0, None),
        ],
        layers: vec![
            Layer {
                id: "l-prevent".into(),
                name: "Prevent".into(),
                duration_ms: 5000,
                objects: Vec::new(),
                triggers: Vec::new(),
                hide_other_layers: true,
                pause_base_timeline: false,
                prevent_base_clicks: true,
                hide_base_objects: false,
                hidden_base_objects: Vec::new(),
                hide_when_timeline_ends: false,
                allow_seek: coursecraft_course::SeekMode::Auto,
                revisit: RevisitMode::Auto,
                cue_points: Vec::new(),
                groups: Vec::new(),
                presentation: LayerPresentation::Standard,
                dialog_label: None,
                dialog_description: None,
            },
            Layer {
                id: "l-hide".into(),
                name: "Hide base".into(),
                duration_ms: 5000,
                objects: vec![
                    shape("lg-a", Some("g-layer"), 120.0, None),
                    shape("lg-b", Some("g-layer"), 120.0, None),
                ],
                triggers: Vec::new(),
                hide_other_layers: true,
                pause_base_timeline: false,
                prevent_base_clicks: false,
                hide_base_objects: true,
                hidden_base_objects: Vec::new(),
                hide_when_timeline_ends: false,
                allow_seek: coursecraft_course::SeekMode::Auto,
                revisit: RevisitMode::Auto,
                cue_points: Vec::new(),
                groups: vec![Group {
                    id: "g-layer".into(),
                    name: "Layer button".into(),
                    interactive: true,
                    initial_state: "normal".into(),
                    focus_order: None,
                    description: None,
                    entrance: None,
                    exit: None,
                    emphasis: Vec::new(),
                }],
                presentation: LayerPresentation::Standard,
                dialog_label: None,
                dialog_description: None,
            },
        ],
        groups: vec![
            Group {
                id: "g-btn".into(),
                name: "Main button".into(),
                interactive: true,
                initial_state: "normal".into(),
                focus_order: None,
                description: None,
                entrance: None,
                exit: None,
                emphasis: Vec::new(),
            },
            Group {
                id: "g-scrolled".into(),
                name: "Scrolled button".into(),
                interactive: true,
                initial_state: "normal".into(),
                focus_order: None,
                description: None,
                entrance: None,
                exit: None,
                emphasis: Vec::new(),
            },
        ],
        triggers: vec![
            Trigger {
                action: Action::SetVariable {
                    variable: "group_key".into(),
                    op: VarOp::Add,
                    value: Some(Value::Number(1.0).into()),
                },
                when: Event::KeyPressed {
                    key: "k".into(),
                    object: Some("g-btn".into()),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::SetVariable {
                    variable: "space_key".into(),
                    op: VarOp::Add,
                    value: Some(Value::Number(1.0).into()),
                },
                when: Event::KeyPressed {
                    key: "space".into(),
                    object: None,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::ShowLayer {
                    layer: "l-prevent".into(),
                    others: None,
                },
                when: Event::Click {
                    object: "ctl-show-prevent".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::ShowLayer {
                    layer: "l-hide".into(),
                    others: None,
                },
                when: Event::Click {
                    object: "ctl-show-hide".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::HideLayer {
                    layer: Some("l-prevent".into()),
                },
                when: Event::KeyPressed {
                    key: "h".into(),
                    object: None,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::HideLayer {
                    layer: Some("l-hide".into()),
                },
                when: Event::KeyPressed {
                    key: "h".into(),
                    object: None,
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::ChangeState {
                    object: "g-btn".into(),
                    state: "disabled".into(),
                },
                when: Event::Click {
                    object: "ctl-disable-group".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::ChangeState {
                    object: "g-btn".into(),
                    state: "hidden".into(),
                },
                when: Event::Click {
                    object: "ctl-hide-group".into(),
                },
                condition: None,
                disabled: false,
            },
        ],
        cue_points: Vec::new(),
        question: None,
        draw: None,
        transition: None,
        notes: String::new(),
        master: None,
        revisit: RevisitMode::Auto,
        player: None,
        pack: String::new(),
    };

    let c = Course {
        accepted_checks: Vec::new(),
        schema_version: 1,
        build_id: None,
        id: "gb04".into(),
        title: "GB-04".into(),
        slide_size: coursecraft_course::Size::default(),
        variables: vec![
            VariableDef {
                name: "group_key".into(),
                value: Value::Number(0.0),
                random_start: None,
                empty_when_zero: false,
            },
            VariableDef {
                name: "space_key".into(),
                value: Value::Number(0.0),
                random_start: None,
                empty_when_zero: false,
            },
        ],
        scenes: vec![Scene {
            id: "sc1".into(),
            title: "Scene 1".into(),
            start_slide: None,
            slides: vec![slide],
        }],
        masters: Vec::new(),
        templates: Vec::new(),
        feedback_layouts: None,
        components: Vec::new(),
        banks: Vec::new(),
        start_slide: None,
        quiz: None,
        tracking: Default::default(),
        player: coursecraft_course::PlayerSettings::default(),
        theme: coursecraft_course::Theme::default(),
        language: None,
        strings: std::collections::BTreeMap::new(),
        fonts: Vec::new(),
        background_audio: None,
        text_styles: Vec::new(),
        comments: Vec::new(),
        menu: None,
        languages: Vec::new(),
        shown: None,
        resources: Vec::new(),
        glossary: Vec::new(),
        quizzes: Vec::new(),
        question_defaults: coursecraft_course::QuestionDefaults::default(),
        editor: coursecraft_course::EditorSettings::default(),
    };

    let mut p = Player::new(&c).expect("valid course");
    p.handle(&Input::Start);

    // Base keyboard order: g-btn appears once at its first member's position;
    // members m-btn/m-icon/m-lbl are omitted; g-scrolled is outside viewport.
    let kb = p.keyboard_objects();
    assert_eq!(kb.iter().filter(|id| id.as_str() == "g-btn").count(), 1);
    assert!(
        kb.iter()
            .position(|id| id == "btn-before")
            .zip(kb.iter().position(|id| id == "g-btn"))
            .is_some_and(|(a, b)| a < b),
        "g-btn must appear at its first member's position after btn-before"
    );
    for omitted in ["m-btn", "m-icon", "m-lbl", "sp-a", "sp-b", "g-scrolled"] {
        assert!(
            !kb.iter().any(|id| id == omitted),
            "{omitted} must not be in keyboard_objects"
        );
    }

    // Scrolling panel into view adds g-scrolled once (still omitting sp-a/sp-b)
    p.handle(&Input::PanelScrolled {
        object: "panel".into(),
        offset: 400.0,
    });
    let kb_scrolled = p.keyboard_objects();
    assert_eq!(
        kb_scrolled
            .iter()
            .filter(|id| id.as_str() == "g-scrolled")
            .count(),
        1
    );
    assert!(!kb_scrolled.iter().any(|id| id == "sp-a" || id == "sp-b"));

    // FocusChanged accepts interactive group ID and enables KeyPressed { object: Some(group_id) }
    p.handle(&Input::FocusChanged { object: None });
    p.handle(&Input::KeyPressed { key: "k".into() });
    assert_eq!(p.variable("group_key"), Some(&Value::Number(0.0)));

    p.handle(&Input::FocusChanged {
        object: Some("g-btn".into()),
    });
    p.handle(&Input::KeyPressed { key: "k".into() });
    assert_eq!(p.variable("group_key"), Some(&Value::Number(1.0)));

    // Space is owned by focused interactive group (like a Button)
    p.handle(&Input::KeyPressed {
        key: "space".into(),
    });
    assert_eq!(p.variable("space_key"), Some(&Value::Number(0.0)));

    // prevent_base_clicks excludes base interactive groups
    p.handle(&click("ctl-show-prevent"));
    assert!(!p.keyboard_objects().iter().any(|id| id == "g-btn"));

    // hide_base_objects excludes base groups and includes visible layer's interactive group once
    p.handle(&Input::KeyPressed { key: "h".into() });
    p.handle(&click("ctl-show-hide"));
    let kb_layer = p.keyboard_objects();
    assert_eq!(kb_layer, vec!["g-layer".to_owned()]);

    // Hide l-hide, then test disabled and hidden states on g-btn
    p.handle(&Input::KeyPressed { key: "h".into() });
    assert!(p.keyboard_objects().iter().any(|id| id == "g-btn"));
    p.handle(&click("ctl-disable-group"));
    assert!(!p.keyboard_objects().iter().any(|id| id == "g-btn"));
    p.handle(&click("ctl-hide-group"));
    assert!(!p.keyboard_objects().iter().any(|id| id == "g-btn"));
}

#[test]
fn gb_05_suspend_data_interactive_groups_and_golden_compat() {
    use coursecraft_course::{
        Color, Group, Layer, LayerPresentation, Rect, Scene, ShapeKind, StateDef, Timing,
    };

    // 1. Pre-M37 golden compatibility: course with zero interactive groups is byte-identical.
    let hello = course();
    let mut hp = Player::new(&hello).expect("hello player");
    to_quiz(&mut hp);
    hp.handle(&Input::SelectChoice { choice: "b".into() });
    hp.handle(&click("btn-submit"));
    const GOLDEN_SUSPEND: &str = "cc1:AAIDAAECAQEEAAMBAwIDAwABAAEAAAAAAAAIQAECAQEK";
    assert_eq!(
        crate::suspend::encode_suspend_v1(&hello, hp.state()),
        GOLDEN_SUSPEND
    );

    // 2. Interactive group states (selected, visited, disabled, custom) round-trip cleanly.
    let make_obj = |id: &str, group: Option<&str>, states: Vec<StateDef>| Object {
        former_group: None,
        place: None,
        phone: None,
        button_set: None,
        id: id.into(),
        name: id.into(),
        kind: ObjectKind::Shape {
            reflection: None,
            soft_edge: None,
            effect_3d: None,
            shape: ShapeKind::Rectangle,
            fill: Color("#2F6FEB".into()),
            fill_style: None,
            outline: None,
            text: None,
            adjust: Vec::new(),
        },
        frame: Rect {
            x: 50.0,
            y: 50.0,
            w: 120.0,
            h: 40.0,
        },
        timing: Timing::default(),
        states,
        initial_state: "normal".into(),
        state_transition_ms: 0,
        entrance: None,
        exit: None,
        motion_paths: Vec::new(),
        emphasis: Vec::new(),
        focus_order: None,
        decorative: false,
        description: None,
        group: group.map(str::to_owned),
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        backdrop: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
        stretch: false,
    };
    let st = |name: &str| StateDef {
        name: name.into(),
        ..StateDef::default()
    };

    let slide = Slide {
        hide_from_menu: false,
        hide_master_graphics: false,
        hidden_placeholders: Vec::new(),
        component_copies: Vec::new(),
        preserve: false,
        text_levels: Vec::new(),
        cursor: None,
        title_from_slide: None,
        id: "s1".into(),
        uid: String::new(),
        title: "Suspend groups".into(),
        duration_ms: 5000,
        background: None,
        background_fill: None,
        background_layers: Vec::new(),
        objects: vec![
            make_obj("a1", Some("g-sel"), vec![st("selected"), st("custom_gold")]),
            make_obj("a2", Some("g-sel"), vec![st("hover")]),
            make_obj("b1", Some("g-vis"), vec![st("visited")]),
            make_obj("b2", Some("g-vis"), Vec::new()),
            make_obj("c1", Some("g-dis"), Vec::new()),
            make_obj("c2", Some("g-dis"), Vec::new()),
            make_obj("btn-custom", None, Vec::new()),
            make_obj("btn-disable", None, Vec::new()),
            make_obj("btn-layer", None, Vec::new()),
        ],
        layers: vec![Layer {
            id: "l1".into(),
            name: "Layer 1".into(),
            duration_ms: 5000,
            objects: vec![
                make_obj("la", Some("g-layer"), vec![st("custom_done")]),
                make_obj("lb", Some("g-layer"), Vec::new()),
            ],
            triggers: vec![Trigger {
                action: Action::ChangeState {
                    object: "g-layer".into(),
                    state: "custom_done".into(),
                },
                when: Event::Click {
                    object: "g-layer".into(),
                },
                condition: None,
                disabled: false,
            }],
            hide_other_layers: true,
            pause_base_timeline: false,
            prevent_base_clicks: false,
            hide_base_objects: false,
            hidden_base_objects: Vec::new(),
            hide_when_timeline_ends: false,
            allow_seek: coursecraft_course::SeekMode::Auto,
            revisit: RevisitMode::Auto,
            cue_points: Vec::new(),
            groups: vec![Group {
                id: "g-layer".into(),
                name: "Layer button".into(),
                interactive: true,
                initial_state: "normal".into(),
                focus_order: None,
                description: None,
                entrance: None,
                exit: None,
                emphasis: Vec::new(),
            }],
            presentation: LayerPresentation::Standard,
            dialog_label: None,
            dialog_description: None,
        }],
        groups: vec![
            Group {
                id: "g-sel".into(),
                name: "Selectable".into(),
                interactive: true,
                initial_state: "normal".into(),
                focus_order: None,
                description: None,
                entrance: None,
                exit: None,
                emphasis: Vec::new(),
            },
            Group {
                id: "g-vis".into(),
                name: "Visitable".into(),
                interactive: true,
                initial_state: "normal".into(),
                focus_order: None,
                description: None,
                entrance: None,
                exit: None,
                emphasis: Vec::new(),
            },
            Group {
                id: "g-dis".into(),
                name: "Disableable".into(),
                interactive: true,
                initial_state: "normal".into(),
                focus_order: None,
                description: None,
                entrance: None,
                exit: None,
                emphasis: Vec::new(),
            },
        ],
        triggers: vec![
            Trigger {
                action: Action::ChangeState {
                    object: "g-sel".into(),
                    state: "custom_gold".into(),
                },
                when: Event::Click {
                    object: "btn-custom".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::ChangeState {
                    object: "g-dis".into(),
                    state: "disabled".into(),
                },
                when: Event::Click {
                    object: "btn-disable".into(),
                },
                condition: None,
                disabled: false,
            },
            Trigger {
                action: Action::ShowLayer {
                    layer: "l1".into(),
                    others: None,
                },
                when: Event::Click {
                    object: "btn-layer".into(),
                },
                condition: None,
                disabled: false,
            },
        ],
        cue_points: Vec::new(),
        question: None,
        draw: None,
        transition: None,
        notes: String::new(),
        master: None,
        revisit: RevisitMode::Auto,
        player: None,
        pack: String::new(),
    };

    let c = Course {
        accepted_checks: Vec::new(),
        schema_version: 1,
        build_id: None,
        id: "gb05".into(),
        title: "GB-05".into(),
        slide_size: coursecraft_course::Size::default(),
        variables: Vec::new(),
        scenes: vec![Scene {
            id: "sc1".into(),
            title: "Scene 1".into(),
            start_slide: None,
            slides: vec![slide],
        }],
        masters: Vec::new(),
        templates: Vec::new(),
        feedback_layouts: None,
        components: Vec::new(),
        banks: Vec::new(),
        start_slide: None,
        quiz: None,
        tracking: Default::default(),
        player: coursecraft_course::PlayerSettings::default(),
        theme: coursecraft_course::Theme::default(),
        language: None,
        strings: std::collections::BTreeMap::new(),
        fonts: Vec::new(),
        background_audio: None,
        text_styles: Vec::new(),
        comments: Vec::new(),
        menu: None,
        languages: Vec::new(),
        shown: None,
        resources: Vec::new(),
        glossary: Vec::new(),
        quizzes: Vec::new(),
        question_defaults: coursecraft_course::QuestionDefaults::default(),
        editor: coursecraft_course::EditorSettings::default(),
    };

    // Case A: selected + visited + disabled + layer custom state
    let mut p = Player::new(&c).expect("valid course");
    p.handle(&Input::Start);
    p.handle(&click("g-sel")); // -> selected
    p.handle(&click("g-vis")); // -> visited
    p.handle(&click("btn-disable")); // -> disabled
    p.handle(&click("btn-layer"));
    p.handle(&click("g-layer")); // -> custom_done

    let encoded = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &encoded).expect("decode interactive group suspend");
    assert_eq!(decoded.object_states, p.state().object_states);

    let mut resumed = Player::resume(&c, decoded).expect("resume player");
    resumed.handle(&Input::Start);
    assert_eq!(resumed.object_state("g-sel"), Some("selected"));
    assert_eq!(resumed.object_state("a1"), Some("selected"));
    assert_eq!(resumed.object_state("a2"), Some("selected"));
    assert_eq!(resumed.object_state("g-vis"), Some("visited"));
    assert_eq!(resumed.object_state("b1"), Some("visited"));
    assert_eq!(resumed.object_state("b2"), Some("visited"));
    assert_eq!(resumed.object_state("g-dis"), Some("disabled"));
    assert_eq!(resumed.object_state("c1"), Some("disabled"));
    assert_eq!(resumed.object_state("c2"), Some("disabled"));
    assert_eq!(resumed.object_state("g-layer"), Some("custom_done"));
    assert_eq!(resumed.object_state("la"), Some("custom_done"));
    assert_eq!(resumed.object_state("lb"), Some("custom_done"));
    assert_eq!(encode_suspend(&c, resumed.state()), encoded);

    // Case B: custom state on base group also round-trips cleanly
    resumed.handle(&click("btn-custom"));
    assert_eq!(resumed.object_state("g-sel"), Some("custom_gold"));
    let encoded_custom = encode_suspend(&c, resumed.state());
    let decoded_custom = decode_suspend(&c, &encoded_custom).expect("decode custom group state");
    let mut resumed2 = Player::resume(&c, decoded_custom).expect("resume player 2");
    resumed2.handle(&Input::Start);
    assert_eq!(resumed2.object_state("g-sel"), Some("custom_gold"));
    assert_eq!(resumed2.object_state("a1"), Some("custom_gold"));
    assert_eq!(resumed2.object_state("a2"), Some("custom_gold"));
}

#[test]
fn tr_03_suspend_data_goldens_decode_and_reencode_byte_identically() {
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingSettings};

    // 1. Pre-M44 golden for examples/hello-course/course.json (at s-quiz after answering).
    const HELLO_GOLDEN: &str = "cc1:AAIDAAECAQEEAAMBAwIDAwABAAEAAAAAAAAIQAECAQEK";
    let hello_default = course();
    let mut hello_tracked = course();
    hello_tracked.tracking = TrackingSettings {
        slides_viewed: Some(SlidesViewedTracking::AtLeast { count: 3 }),
        quiz: Some(QuizTracking {
            slide: Some("s-results".into()),
        }),
        ..Default::default()
    };

    for c in [&hello_default, &hello_tracked] {
        let decoded = decode_suspend(c, HELLO_GOLDEN).expect("decode hello golden");
        assert_eq!(crate::suspend::encode_suspend_v1(c, &decoded), HELLO_GOLDEN);
        // Saved again today it becomes cc2 and reads back to the same state
        // (aside from suspend_imported, which is true for build-less cc2 imports).
        let again = decode_suspend(c, &encode_suspend(c, &decoded)).expect("cc2 round trip");
        assert!(again.suspend_imported);
        let mut expected = decoded;
        expected.suspend_imported = true;
        assert_eq!(again, expected);
    }

    // 2. Pre-M44 golden for a plain multi-slide course (3 slides, at slide 2, visited s1 & s2).
    const PLAIN_GOLDEN: &str = "cc1:AQIAAQAAAA";
    let plain_json = r#"{
        "schema_version": 1,
        "id": "plain-multi",
        "title": "Plain Multi",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                { "id": "s1", "title": "S1", "duration_ms": 5000 },
                { "id": "s2", "title": "S2", "duration_ms": 5000 },
                { "id": "s3", "title": "S3", "duration_ms": 5000 }
            ]
        }]
    }"#;
    let plain_default = Course::from_json(plain_json).expect("plain course");
    let mut plain_tracked = plain_default.clone();
    plain_tracked.tracking = TrackingSettings {
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking { slide: None }),
        ..Default::default()
    };

    for c in [&plain_default, &plain_tracked] {
        let decoded = decode_suspend(c, PLAIN_GOLDEN).expect("decode plain golden");
        assert_eq!(decoded.slide, 1);
        assert_eq!(decoded.visited.len(), 2);
        assert_eq!(crate::suspend::encode_suspend_v1(c, &decoded), PLAIN_GOLDEN);
        let again = decode_suspend(c, &encode_suspend(c, &decoded)).expect("cc2 round trip");
        assert!(again.suspend_imported);
        let mut expected = decoded;
        expected.suspend_imported = true;
        assert_eq!(again, expected);
    }
}

fn tr_plain_course(slide_count: usize) -> Course {
    let slides_json: Vec<String> = (1..=slide_count)
        .map(|i| format!(r#"{{ "id": "s{i}", "title": "Slide {i}", "duration_ms": 5000 }}"#))
        .collect();
    let json = format!(
        r#"{{
            "schema_version": 1,
            "id": "tr-plain",
            "title": "TR Plain",
            "slide_size": {{ "w": 1280, "h": 720 }},
            "scenes": [{{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{}]
            }}]
        }}"#,
        slides_json.join(",")
    );
    Course::from_json(&json).expect("tr_plain_course")
}

fn tr_quiz_course(passing_percent: u8, attempts: u32, with_results_trigger: bool) -> Course {
    let results_triggers = if with_results_trigger {
        r#"[{ "when": { "event": "timeline_starts" }, "action": { "action": "submit_results" } }]"#
    } else {
        "[]"
    };
    let make_q = |id: &str| {
        format!(
            r#"{{
                "id": "{id}",
                "title": "{id}",
                "duration_ms": 5000,
                "question": {{
                    "kind": "multiple_choice",
                    "prompt": "Pick a",
                    "choices": [
                        {{ "id": "a", "text": "A", "correct": true }},
                        {{ "id": "b", "text": "B" }}
                    ],
                    "points": 10,
                    "attempts": {attempts}
                }},
                "objects": [{{
                    "id": "submit-{id}",
                    "kind": {{ "type": "button", "label": "Submit" }},
                    "frame": {{ "x": 100, "y": 100, "w": 120, "h": 40 }}
                }}],
                "triggers": [{{
                    "when": {{ "event": "click", "object": "submit-{id}" }},
                    "action": {{ "action": "submit_question" }}
                }}]
            }}"#
        )
    };
    let json = format!(
        r#"{{
            "schema_version": 1,
            "id": "tr-quiz",
            "title": "TR Quiz",
            "slide_size": {{ "w": 1280, "h": 720 }},
            "quiz": {{ "passing_percent": {passing_percent} }},
            "scenes": [{{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [
                    {},
                    {},
                    {{
                        "id": "results",
                        "title": "Results",
                        "duration_ms": 5000,
                        "triggers": {results_triggers}
                    }}
                ]
            }}]
        }}"#,
        make_q("q1"),
        make_q("q2"),
    );
    Course::from_json(&json).expect("tr_quiz_course")
}

fn tr_button(id: &str, label: &str) -> Object {
    let json = format!(
        r#"{{
            "id": "{id}",
            "kind": {{ "type": "button", "label": "{label}" }},
            "frame": {{ "x": 10, "y": 10, "w": 100, "h": 40 }}
        }}"#
    );
    serde_json::from_str(&json).expect("tr_button")
}

#[test]
fn tr_04_default_tracking_preserves_triggers_and_example_traces() {
    use coursecraft_course::{SlidesViewedTracking, TrackingSettings};

    const SHOWCASE_JSON: &str = include_str!("../../../examples/showcase/course.json");
    const SHOWCASE_PASS: &str = include_str!("../../../examples/showcase/pass.inputs.json");

    // 1. Default tracking on hello-course and showcase produces expected trigger-only completions.
    let hello = course();
    assert!(hello.tracking.is_default());
    let hello_inputs: Vec<Input> = serde_json::from_str(PASS_INPUTS).expect("hello pass inputs");
    let mut p_hello = Player::new(&hello).expect("hello player");
    let mut hello_fx = Vec::new();
    for inp in &hello_inputs {
        hello_fx.extend(p_hello.handle(inp));
    }
    let hello_completions: Vec<_> = hello_fx
        .iter()
        .filter(|e| matches!(e, Effect::Completion { .. }))
        .collect();
    assert_eq!(
        hello_completions,
        vec![&Effect::Completion {
            status: CompletionStatus::Passed
        }]
    );

    let showcase = Course::from_json(SHOWCASE_JSON).expect("showcase course");
    assert!(showcase.tracking.is_default());
    let showcase_inputs: Vec<Input> =
        serde_json::from_str(SHOWCASE_PASS).expect("showcase pass inputs");
    let mut p_show = Player::new(&showcase).expect("showcase player");
    let mut show_fx = Vec::new();
    for inp in &showcase_inputs {
        show_fx.extend(p_show.handle(inp));
    }
    assert!(show_fx.iter().any(|e| matches!(
        e,
        Effect::Completion {
            status: CompletionStatus::Passed
        }
    )));

    // 2. Explicit complete_course trigger works alongside slides_viewed.
    let mut c = tr_plain_course(3);
    c.tracking = TrackingSettings {
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: None,
        ..Default::default()
    };
    c.scenes[0].slides[0]
        .objects
        .push(tr_button("btn-done", "Done"));
    c.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-done".into(),
        },
        action: Action::CompleteCourse {
            status: CompletionStatus::Completed,
        },
        condition: None,
        disabled: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&click("btn-done"));
    assert_eq!(
        fx,
        vec![Effect::Completion {
            status: CompletionStatus::Completed
        }]
    );
}

#[test]
fn tr_05_slides_viewed_runtime_rules() {
    use coursecraft_course::{SlidesViewedTracking, TrackingSettings};

    // (a) All on 3-slide course completes once on entering slide 3 (no duplicate on revisit).
    let mut c = tr_plain_course(3);
    c.tracking.slides_viewed = Some(SlidesViewedTracking::All);
    let mut p = Player::new(&c).expect("player");
    assert!(
        !p.handle(&Input::Start)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    assert!(
        !p.handle(&Input::Next)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    let fx3 = p.handle(&Input::Next);
    assert!(has(
        &fx3,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));
    assert!(!has(&fx3, &Effect::Exit));
    assert!(p.state().slides_tracking_reported);
    // Revisit s2 and s3: no duplicate Completion.
    assert!(
        !p.handle(&Input::Previous)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    assert!(
        !p.handle(&Input::Next)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );

    // (b) AtLeast { count: 2 } on 4-slide course with unreachable scene completes on slide 2.
    let mut c4 = Course::from_json(
        r#"{
            "schema_version": 1,
            "id": "tr-c4",
            "title": "TR C4",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [
                {
                    "id": "sc1",
                    "title": "Scene 1",
                    "slides": [
                        { "id": "s1", "title": "S1", "duration_ms": 5000 },
                        { "id": "s2", "title": "S2", "duration_ms": 5000 }
                    ]
                },
                {
                    "id": "sc-unreachable",
                    "title": "Unreachable",
                    "slides": [
                        { "id": "u1", "title": "U1", "duration_ms": 5000 },
                        { "id": "u2", "title": "U2", "duration_ms": 5000 }
                    ]
                }
            ]
        }"#,
    )
    .expect("c4");
    c4.tracking.slides_viewed = Some(SlidesViewedTracking::AtLeast { count: 2 });
    let mut p4 = Player::new(&c4).expect("player");
    assert!(
        !p4.handle(&Input::Start)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    let fx_u = p4.handle(&Input::Next);
    assert!(has(
        &fx_u,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));

    // (c) AtLeast { count: 10 } on 3-slide course clamps to 3 and completes when all 3 viewed.
    let mut c_clamp = tr_plain_course(3);
    c_clamp.tracking.slides_viewed = Some(SlidesViewedTracking::AtLeast { count: 10 });
    let mut p_clamp = Player::new_unvalidated(&c_clamp);
    p_clamp.handle(&Input::Start);
    p_clamp.handle(&Input::Next);
    let fx_clamp = p_clamp.handle(&Input::Next);
    assert!(has(
        &fx_clamp,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));

    // (d) 1-slide course with All completes on Input::Start.
    let mut c1 = tr_plain_course(1);
    c1.tracking.slides_viewed = Some(SlidesViewedTracking::All);
    let mut p1 = Player::new(&c1).expect("player");
    let fx1 = p1.handle(&Input::Start);
    assert!(has(
        &fx1,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));

    // (e) Lightboxed scene slide counts as visited.
    let mut c_lb = tr_plain_course(2);
    c_lb.tracking.slides_viewed = Some(SlidesViewedTracking::All);
    c_lb.scenes[0].slides[0]
        .objects
        .push(tr_button("btn-lb", "LB"));
    c_lb.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-lb".into(),
        },
        action: Action::LightboxSlide { slide: "s2".into() },
        condition: None,
        disabled: false,
    });
    let mut p_lb = Player::new(&c_lb).expect("player");
    p_lb.handle(&Input::Start);
    let fx_lb = p_lb.handle(&click("btn-lb"));
    assert!(has(
        &fx_lb,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));

    // (f) Bank-draw course counts expanded self.slides.len(), never masters/templates/undrawn bank slides.
    let mut c_bank = Course::from_json(
        r#"{
            "schema_version": 1,
            "id": "bank-tr",
            "title": "Bank TR",
            "slide_size": { "w": 1280, "h": 720 },
            "masters": [{ "id": "m1", "title": "Master", "duration_ms": 5000 }],
            "templates": [{ "id": "t1", "title": "Template", "duration_ms": 5000 }],
            "banks": [{
                "id": "b1",
                "title": "Bank",
                "slides": [
                    { "id": "bs1", "title": "BS1", "duration_ms": 5000, "question": { "kind": "multiple_choice", "prompt": "Q1", "choices": [{ "id": "a", "text": "A", "correct": true }, { "id": "b", "text": "B" }] } },
                    { "id": "bs2", "title": "BS2", "duration_ms": 5000, "question": { "kind": "multiple_choice", "prompt": "Q2", "choices": [{ "id": "a", "text": "A", "correct": true }, { "id": "b", "text": "B" }] } },
                    { "id": "bs3", "title": "BS3", "duration_ms": 5000, "question": { "kind": "multiple_choice", "prompt": "Q3", "choices": [{ "id": "a", "text": "A", "correct": true }, { "id": "b", "text": "B" }] } }
                ]
            }],
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [
                    { "id": "intro", "title": "Intro", "duration_ms": 5000 },
                    { "id": "draw", "title": "Draw", "duration_ms": 5000, "draw": { "bank": "b1", "count": 1 } }
                ]
            }]
        }"#,
    )
    .expect("bank course");
    c_bank.tracking = TrackingSettings {
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: None,
        ..Default::default()
    };
    let mut p_bank = Player::new(&c_bank).expect("bank player");
    assert_eq!(p_bank.play_order().len(), 2);
    assert!(
        !p_bank
            .handle(&Input::Start)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    let fx_bank = p_bank.handle(&Input::Next);
    assert!(has(
        &fx_bank,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));

    // (g) Partial preview_subset does not falsely complete on slide 1.
    let mut p_sub = Player::with_preview_subset(&c, 0, &["s1".to_owned()]).expect("subset");
    let fx_sub = p_sub.handle(&Input::Start);
    assert!(
        !fx_sub
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    assert!(!p_sub.state().slides_tracking_reported);
}

#[test]
fn tr_06_quiz_result_runtime_rules() {
    use coursecraft_course::{QuizTracking, TrackingSettings};

    // (a) QuizTracking { slide: Some("results") } with SubmitResults trigger emits Score + Completion once.
    let mut c_trig = tr_quiz_course(80, 1, true);
    c_trig.tracking.quiz = Some(QuizTracking {
        slide: Some("results".into()),
    });
    let mut p_a = Player::new(&c_trig).expect("player");
    p_a.handle(&Input::Start);
    p_a.handle(&Input::SelectChoice { choice: "a".into() });
    p_a.handle(&click("submit-q1"));
    p_a.handle(&Input::Next);
    p_a.handle(&Input::SelectChoice { choice: "a".into() });
    p_a.handle(&click("submit-q2"));
    let fx_a = p_a.handle(&Input::Next);
    let score_count = fx_a
        .iter()
        .filter(|e| matches!(e, Effect::Score { .. }))
        .count();
    let comp_count = fx_a
        .iter()
        .filter(|e| matches!(e, Effect::Completion { .. }))
        .count();
    assert_eq!(score_count, 1);
    assert_eq!(comp_count, 1);
    assert_eq!(p_a.state().quiz_attempts, 1);

    // (b) Custom results slide without submit_results trigger reports on entry.
    let mut c_custom = tr_quiz_course(80, 1, false);
    c_custom.tracking.quiz = Some(QuizTracking {
        slide: Some("results".into()),
    });
    let mut p_b = Player::new(&c_custom).expect("player");
    p_b.handle(&Input::Start);
    p_b.handle(&Input::SelectChoice { choice: "a".into() });
    p_b.handle(&click("submit-q1"));
    p_b.handle(&Input::Next);
    p_b.handle(&Input::SelectChoice { choice: "b".into() }); // wrong -> 50% < 80%
    p_b.handle(&click("submit-q2"));
    let fx_b = p_b.handle(&Input::Next);
    assert!(has(
        &fx_b,
        &Effect::Score {
            raw: 10,
            max: 20,
            percent: 50,
            status: CompletionStatus::Failed,
        }
    ));
    assert!(has(
        &fx_b,
        &Effect::Completion {
            status: CompletionStatus::Failed
        }
    ));
    assert_eq!(p_b.state().quiz_attempts, 1);

    // (c) QuizTracking { slide: None } waits until all graded questions lock (including multi-attempt).
    let mut c_auto = tr_quiz_course(80, 2, false);
    c_auto.tracking.quiz = Some(QuizTracking { slide: None });
    let mut p_c = Player::new(&c_auto).expect("player");
    p_c.handle(&Input::Start);
    // q1: wrong on attempt 1 (still unlocked, attempts_left = 1) -> no Score yet.
    p_c.handle(&Input::SelectChoice { choice: "b".into() });
    let fx_q1_try1 = p_c.handle(&click("submit-q1"));
    assert!(!fx_q1_try1.iter().any(|e| matches!(e, Effect::Score { .. })));
    // q1: right on attempt 2 (locked), q2 still unlocked -> no Score yet.
    p_c.handle(&Input::SelectChoice { choice: "a".into() });
    let fx_q1_try2 = p_c.handle(&click("submit-q1"));
    assert!(!fx_q1_try2.iter().any(|e| matches!(e, Effect::Score { .. })));
    // q2: wrong on attempt 1 (unlocked) -> no Score yet.
    p_c.handle(&Input::Next);
    p_c.handle(&Input::SelectChoice { choice: "b".into() });
    let fx_q2_try1 = p_c.handle(&click("submit-q2"));
    assert!(!fx_q2_try1.iter().any(|e| matches!(e, Effect::Score { .. })));
    // q2: right on attempt 2 (all graded questions now locked!) -> Score(100, Passed).
    p_c.handle(&Input::SelectChoice { choice: "a".into() });
    let fx_q2_try2 = p_c.handle(&click("submit-q2"));
    assert!(has(
        &fx_q2_try2,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Passed,
        }
    ));
    assert!(has(
        &fx_q2_try2,
        &Effect::Completion {
            status: CompletionStatus::Passed
        }
    ));

    // (d) retry_quiz unlocks questions and re-evaluates on next submit.
    c_auto.scenes[0].slides[2]
        .objects
        .push(tr_button("btn-retry", "Retry"));
    c_auto.scenes[0].slides[2].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-retry".into(),
        },
        action: Action::RetryQuiz,
        condition: None,
        disabled: false,
    });
    let mut p_d = Player::new(&c_auto).expect("player");
    p_d.handle(&Input::Start);
    p_d.handle(&Input::SelectChoice { choice: "b".into() });
    p_d.handle(&click("submit-q1"));
    p_d.handle(&Input::SelectChoice { choice: "b".into() });
    p_d.handle(&click("submit-q1")); // q1 locked wrong
    p_d.handle(&Input::Next);
    p_d.handle(&Input::SelectChoice { choice: "b".into() });
    p_d.handle(&click("submit-q2"));
    p_d.handle(&Input::SelectChoice { choice: "b".into() });
    let fx_fail = p_d.handle(&click("submit-q2"));
    assert!(has(
        &fx_fail,
        &Effect::Completion {
            status: CompletionStatus::Failed
        }
    ));
    p_d.handle(&Input::Next); // to results
    p_d.handle(&click("btn-retry")); // jumps back to q1 with answers cleared
    p_d.handle(&Input::SelectChoice { choice: "a".into() });
    p_d.handle(&click("submit-q1"));
    p_d.handle(&Input::Next);
    p_d.handle(&Input::SelectChoice { choice: "a".into() });
    let fx_pass = p_d.handle(&click("submit-q2"));
    assert!(has(
        &fx_pass,
        &Effect::Completion {
            status: CompletionStatus::Passed
        }
    ));
    assert_eq!(p_d.state().quiz_attempts, 2);

    // (e) Survey-only / course.quiz: None degrades safely without panic.
    let mut c_survey = tr_plain_course(2);
    c_survey.tracking = TrackingSettings {
        slides_viewed: None,
        quiz: Some(QuizTracking {
            slide: Some("s2".into()),
        }),
        ..Default::default()
    };
    let mut p_e = Player::new_unvalidated(&c_survey);
    p_e.handle(&Input::Start);
    let fx_e = p_e.handle(&Input::Next);
    assert!(has(
        &fx_e,
        &Effect::Score {
            raw: 0,
            max: 0,
            percent: 100,
            status: CompletionStatus::Completed,
        }
    ));
    assert!(has(
        &fx_e,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));

    // (f) Ungraded survey question submitted after all graded questions lock does NOT re-emit Score.
    let mut c_mixed = Course::from_json(
        r#"{
            "schema_version": 1,
            "id": "tr-mixed",
            "title": "TR Mixed",
            "slide_size": { "w": 1280, "h": 720 },
            "quiz": { "passing_percent": 80 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [
                    {
                        "id": "q1",
                        "title": "Graded",
                        "duration_ms": 5000,
                        "question": {
                            "kind": "multiple_choice",
                            "prompt": "Pick a",
                            "choices": [
                                { "id": "a", "text": "A", "correct": true },
                                { "id": "b", "text": "B" }
                            ],
                            "points": 10,
                            "attempts": 1
                        },
                        "objects": [{
                            "id": "submit-q1",
                            "kind": { "type": "button", "label": "Submit" },
                            "frame": { "x": 100, "y": 100, "w": 120, "h": 40 }
                        }],
                        "triggers": [{
                            "when": { "event": "click", "object": "submit-q1" },
                            "action": { "action": "submit_question" }
                        }]
                    },
                    {
                        "id": "survey",
                        "title": "Survey",
                        "duration_ms": 5000,
                        "question": {
                            "kind": "likert",
                            "prompt": "Rate",
                            "choices": [
                                { "id": "s1", "text": "Good" },
                                { "id": "s2", "text": "Great" }
                            ],
                            "points": 0,
                            "attempts": 1
                        },
                        "objects": [{
                            "id": "submit-survey",
                            "kind": { "type": "button", "label": "Submit" },
                            "frame": { "x": 100, "y": 100, "w": 120, "h": 40 }
                        }],
                        "triggers": [{
                            "when": { "event": "click", "object": "submit-survey" },
                            "action": { "action": "submit_question" }
                        }]
                    }
                ]
            }]
        }"#,
    )
    .expect("mixed course");
    c_mixed.tracking.quiz = Some(QuizTracking { slide: None });
    let mut p_f = Player::new(&c_mixed).expect("player");
    p_f.handle(&Input::Start);
    p_f.handle(&Input::SelectChoice { choice: "a".into() });
    let fx_f_graded = p_f.handle(&click("submit-q1"));
    assert!(
        fx_f_graded
            .iter()
            .any(|e| matches!(e, Effect::Score { .. }))
    );
    assert_eq!(p_f.state().quiz_attempts, 1);
    p_f.handle(&Input::Next);
    p_f.handle(&Input::SelectChoice {
        choice: "s1".into(),
    });
    let fx_f_survey = p_f.handle(&click("submit-survey"));
    assert!(
        !fx_f_survey
            .iter()
            .any(|e| matches!(e, Effect::Score { .. })),
        "answering an ungraded survey question must not re-report quiz results"
    );
    assert_eq!(p_f.state().quiz_attempts, 1);

    // (g) QuizTracking targeting a question slide without SubmitResults reports when locked;
    //     saturated quiz_attempts == u32::MAX still prevents duplicate SubmitResults in same input.
    let mut c_qslide = tr_quiz_course(80, 1, false);
    c_qslide.tracking.quiz = Some(QuizTracking {
        slide: Some("q2".into()),
    });
    let mut p_g = Player::new(&c_qslide).expect("player");
    p_g.handle(&Input::Start);
    p_g.handle(&Input::SelectChoice { choice: "a".into() });
    assert!(
        !p_g.handle(&click("submit-q1"))
            .iter()
            .any(|e| matches!(e, Effect::Score { .. }))
    );
    p_g.handle(&Input::Next);
    p_g.handle(&Input::SelectChoice { choice: "a".into() });
    let fx_g = p_g.handle(&click("submit-q2"));
    assert!(has(
        &fx_g,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Passed,
        }
    ));

    let mut c_sat = tr_quiz_course(80, 1, false);
    c_sat.tracking.quiz = Some(QuizTracking { slide: None });
    c_sat.scenes[0].slides[1].triggers.push(Trigger {
        when: Event::Click {
            object: "submit-q2".into(),
        },
        action: Action::SubmitResults,
        condition: None,
        disabled: false,
    });
    let mut st_sat = Player::new(&c_sat).expect("player").into_state();
    st_sat.quiz_attempts = u32::MAX;
    let mut p_sat = Player::resume(&c_sat, st_sat).expect("resume saturated");
    p_sat.handle(&Input::Start);
    p_sat.handle(&Input::SelectChoice { choice: "a".into() });
    p_sat.handle(&click("submit-q1"));
    p_sat.handle(&Input::Next);
    p_sat.handle(&Input::SelectChoice { choice: "a".into() });
    let fx_sat = p_sat.handle(&click("submit-q2"));
    assert_eq!(
        fx_sat
            .iter()
            .filter(|e| matches!(e, Effect::Score { .. }))
            .count(),
        1,
        "SubmitResults with saturated quiz_attempts must not duplicate Score"
    );
}

#[test]
fn tr_07_combined_options_and_resume() {
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingSettings};

    // (a) Pass quiz early -> Score(Passed) + Completion(Passed), then view remaining slides -> Completion(Completed) once.
    let mut c = tr_quiz_course(80, 1, false);
    c.tracking = TrackingSettings {
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking { slide: None }),
        ..Default::default()
    };
    let mut p_a = Player::new(&c).expect("player");
    p_a.handle(&Input::Start);
    p_a.handle(&Input::SelectChoice { choice: "a".into() });
    p_a.handle(&click("submit-q1"));
    p_a.handle(&Input::Next);
    p_a.handle(&Input::SelectChoice { choice: "a".into() });
    let fx_q2 = p_a.handle(&click("submit-q2"));
    assert!(has(
        &fx_q2,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Passed,
        }
    ));
    assert!(has(
        &fx_q2,
        &Effect::Completion {
            status: CompletionStatus::Passed
        }
    ));
    let fx_last = p_a.handle(&Input::Next);
    assert_eq!(
        fx_last
            .iter()
            .filter(|e| matches!(e, Effect::Completion { .. }))
            .collect::<Vec<_>>(),
        vec![&Effect::Completion {
            status: CompletionStatus::Completed
        }]
    );
    // Revisiting does not re-emit Completion(Completed).
    assert!(
        !p_a.handle(&Input::Previous)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );

    // (b) Fail quiz first, then view last slide -> Score(Failed) + Completion(Failed), then Completion(Completed).
    let mut p_b = Player::new(&c).expect("player");
    p_b.handle(&Input::Start);
    p_b.handle(&Input::SelectChoice { choice: "b".into() });
    p_b.handle(&click("submit-q1"));
    p_b.handle(&Input::Next);
    p_b.handle(&Input::SelectChoice { choice: "b".into() });
    let fx_b_fail = p_b.handle(&click("submit-q2"));
    assert!(has(
        &fx_b_fail,
        &Effect::Completion {
            status: CompletionStatus::Failed
        }
    ));
    let fx_b_last = p_b.handle(&Input::Next);
    assert!(has(
        &fx_b_last,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));

    // (c) View all slides first, then fail quiz.
    let mut p_c = Player::new(&c).expect("player");
    p_c.handle(&Input::Start); // q1
    p_c.handle(&Input::Next); // q2
    let fx_c_last = p_c.handle(&Input::Next); // results -> all 3 viewed!
    assert!(has(
        &fx_c_last,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));
    p_c.handle(&Input::Previous); // q2
    p_c.handle(&Input::SelectChoice { choice: "b".into() });
    p_c.handle(&click("submit-q2"));
    p_c.handle(&Input::Previous); // q1
    p_c.handle(&Input::SelectChoice { choice: "b".into() });
    let fx_c_fail = p_c.handle(&click("submit-q1"));
    assert!(has(
        &fx_c_fail,
        &Effect::Score {
            raw: 0,
            max: 20,
            percent: 0,
            status: CompletionStatus::Failed,
        }
    ));
    assert!(has(
        &fx_c_fail,
        &Effect::Completion {
            status: CompletionStatus::Failed
        }
    ));

    // (d) Enter last slide which is also a failed results slide -> Score(Failed), Completion(Failed), Completion(Completed).
    let mut c_d = tr_quiz_course(80, 1, true);
    c_d.tracking = TrackingSettings {
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking {
            slide: Some("results".into()),
        }),
        ..Default::default()
    };
    let mut p_d = Player::new(&c_d).expect("player");
    p_d.handle(&Input::Start);
    p_d.handle(&Input::SelectChoice { choice: "b".into() });
    p_d.handle(&click("submit-q1"));
    p_d.handle(&Input::Next);
    p_d.handle(&Input::SelectChoice { choice: "b".into() });
    p_d.handle(&click("submit-q2"));
    let fx_d = p_d.handle(&Input::Next);
    let verdicts: Vec<_> = fx_d
        .iter()
        .filter(|e| matches!(e, Effect::Score { .. } | Effect::Completion { .. }))
        .collect();
    assert_eq!(
        verdicts,
        vec![
            &Effect::Score {
                raw: 0,
                max: 20,
                percent: 0,
                status: CompletionStatus::Failed,
            },
            &Effect::Completion {
                status: CompletionStatus::Failed
            },
            &Effect::Completion {
                status: CompletionStatus::Completed
            },
        ]
    );

    // (e) Suspend at 2/3 slides -> resume -> no premature completion on Start, completes on slide 3.
    let mut c_res = tr_plain_course(3);
    c_res.build_id = Some("00000000-0000-4000-8000-000000000007".into());
    c_res.tracking.slides_viewed = Some(SlidesViewedTracking::All);
    let mut p_e = Player::new(&c_res).expect("player");
    p_e.handle(&Input::Start);
    p_e.handle(&Input::Next);
    let sus_e = encode_suspend(&c_res, p_e.state());
    let dec_e = decode_suspend(&c_res, &sus_e).expect("decode e");
    let mut res_e = Player::resume(&c_res, dec_e).expect("resume e");
    assert!(!res_e.state().slides_tracking_reported);
    let fx_e_start = res_e.handle(&Input::Start);
    assert!(
        !fx_e_start
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    let fx_e_s3 = res_e.handle(&Input::Next);
    assert!(has(
        &fx_e_s3,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));

    // (f) Suspend at 3/3 slides -> resume -> slides_tracking_reported == true, no duplicate completion on Start.
    let sus_f = encode_suspend(&c_res, res_e.state());
    let dec_f = decode_suspend(&c_res, &sus_f).expect("decode f");
    let mut res_f = Player::resume(&c_res, dec_f).expect("resume f");
    assert!(res_f.state().slides_tracking_reported);
    let fx_f_start = res_f.handle(&Input::Start);
    assert!(
        !fx_f_start
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
}

#[test]
fn audio_stops_when_visible_window_ends() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "window-end",
        "title": "Window End",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 10000,
                "objects": [
                    {
                        "id": "aud_crop",
                        "kind": { "type": "audio", "src": "crop.mp3", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                        "timing": { "start_ms": 0, "end_ms": 5000 }
                    },
                    {
                        "id": "aud_exit",
                        "kind": { "type": "audio", "src": "exit.mp3", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                        "timing": { "start_ms": 0 },
                        "exit": { "effect": { "type": "fade" }, "duration_ms": 500 }
                    },
                    {
                        "id": "aud_open",
                        "kind": { "type": "audio", "src": "open.mp3", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                        "timing": { "start_ms": 0 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "media_ends", "object": "aud_crop" },
                        "action": { "action": "play_media", "object": "aud_crop" }
                    }
                ]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(p.is_media_playing("aud_crop"));
    assert!(p.is_media_playing("aud_exit"));
    assert!(p.is_media_playing("aud_open"));

    let fx_mid = p.handle(&Input::Tick { ms: 4000 });
    assert!(!has(&fx_mid, &media_effect("aud_crop", MediaOp::Stop)));
    assert!(p.is_media_playing("aud_crop"));

    // Crossing 5000 ms stops aud_crop without firing media_ends (so its loop trigger does not restart it).
    let fx_end = p.handle(&Input::Tick { ms: 1000 });
    assert!(has(&fx_end, &media_effect("aud_crop", MediaOp::Stop)));
    assert!(!has(&fx_end, &media_effect("aud_crop", MediaOp::Play)));
    assert!(!p.is_media_playing("aud_crop"));
    assert!(p.is_media_playing("aud_exit"));
    assert!(p.is_media_playing("aud_open"));

    // Reaching 10000 ms stops aud_exit (has exit) while aud_open (no end_ms, no exit) stays playing.
    let fx_tl = p.handle(&Input::Tick { ms: 5000 });
    assert!(has(&fx_tl, &media_effect("aud_exit", MediaOp::Stop)));
    assert!(!p.is_media_playing("aud_exit"));
    assert!(!has(&fx_tl, &media_effect("aud_open", MediaOp::Stop)));
    assert!(p.is_media_playing("aud_open"));
}

#[test]
fn audio_mid_bar_seek_uses_trim_start_offset_and_after_bar_plays_nothing() {
    let mut c = media_test_course();
    c.scenes[0].slides[0].duration_ms = 10000;
    if let Some(obj) = c.scenes[0].slides[0]
        .objects
        .iter_mut()
        .find(|o| o.id == "aud_auto")
    {
        obj.timing.start_ms = 1000;
        obj.timing.end_ms = Some(5000);
        if let ObjectKind::Audio { trim, .. } = &mut obj.kind {
            *trim = Some(Trim {
                start_ms: 2000,
                end_ms: None,
            });
        }
    }
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    let fx = p.handle(&Input::PlayerSeek { ms: 3500 });
    assert!(has(&fx, &media_effect("aud_auto", MediaOp::Play)), "{fx:?}");
    assert!(has(&fx, &seek_effect("aud_auto", 4500)), "{fx:?}");
    assert!(p.is_media_playing("aud_auto"));

    // Seeking to bar end stops it.
    let fx = p.handle(&Input::PlayerSeek { ms: 5000 });
    assert!(has(&fx, &media_effect("aud_auto", MediaOp::Stop)), "{fx:?}");
    assert!(!p.is_media_playing("aud_auto"));

    // Seeking past bar end while untracked starts nothing.
    let fx = p.handle(&Input::PlayerSeek { ms: 6000 });
    assert!(!fx.iter().any(|e| matches!(
        e,
        Effect::Media { object, .. } | Effect::MediaSeek { object, .. } if object == "aud_auto"
    )));
    assert!(!p.is_media_playing("aud_auto"));
}

fn neon_modal_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "neon-modal",
            "title": "Neon Modal",
            "variables": [
                { "name": "t", "value": "" },
                { "name": "hit", "value": 0.0 }
            ],
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                "id": "s1", "title": "One",
                "objects": [
                    { "id": "open", "kind": { "type": "button", "label": "Open" },
                      "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
                    { "id": "entry", "kind": { "type": "text_entry", "variable": "t" },
                      "frame": { "x": 0.0, "y": 100.0, "w": 100.0, "h": 40.0 } },
                    { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                      "frame": { "x": 0.0, "y": 200.0, "w": 40.0, "h": 40.0 },
                      "drag": { "targets": ["bin"] } },
                    { "id": "off", "initial_state": "disabled",
                      "states": [{ "name": "disabled" }],
                      "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                      "frame": { "x": 0.0, "y": 300.0, "w": 40.0, "h": 40.0 },
                      "drag": { "targets": ["bin"] } },
                    { "id": "bin", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                      "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 400.0 } }
                ],
                "layers": [{ "id": "modal", "name": "Modal", "prevent_base_clicks": true, "objects": [] }],
                "triggers": [
                    { "action": { "action": "show_layer", "layer": "modal" },
                      "when": { "event": "click", "object": "open" } },
                    { "action": { "action": "set_variable", "variable": "hit", "value": 1 },
                      "when": { "event": "dropped_on", "object": "card", "target": "bin" } },
                    { "action": { "action": "set_variable", "variable": "hit", "value": 1 },
                      "when": { "event": "dropped_on", "object": "off", "target": "bin" } }
                ]
            }] }]
        })
        .to_string(),
    )
    .expect("valid course")
}

fn neon_set_text(p: &mut Player<'_>) -> Vec<Effect> {
    p.handle(&Input::SetInputValue {
        object: "entry".into(),
        value: Value::Text("Alice".into()),
    })
}

fn neon_drop(p: &mut Player<'_>, object: &str, y: f32) -> Vec<Effect> {
    p.handle(&Input::ObjectDropped {
        object: object.into(),
        x: 210.0,
        y,
    })
}

#[test]
fn n7_a_base_input_ignores_set_input_value_under_a_modal_layer() {
    let c = neon_modal_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    neon_set_text(&mut p);
    assert_eq!(p.variable("t"), Some(&Value::Text("Alice".into())));

    p.handle(&click("open"));
    let effects = p.handle(&Input::SetInputValue {
        object: "entry".into(),
        value: Value::Text("Bob".into()),
    });
    assert!(
        effects.is_empty(),
        "silent, like a blocked click: {effects:?}"
    );
    assert_eq!(p.variable("t"), Some(&Value::Text("Alice".into())));
}

#[test]
fn n33_a_disabled_or_modal_blocked_object_ignores_a_drop() {
    let c = neon_modal_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    // A disabled object ignores the drop silently.
    let effects = neon_drop(&mut p, "off", 300.0);
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(p.variable("hit"), Some(&Value::Number(0.0)));

    // A live one under no modal still works.
    let effects = neon_drop(&mut p, "card", 200.0);
    assert!(has(
        &effects,
        &Effect::ObjectDropped {
            object: "card".into(),
            target: "bin".into()
        }
    ));

    // Under a `prevent_base_clicks` layer the base object ignores the drop.
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("open"));
    let effects = neon_drop(&mut p, "card", 200.0);
    assert!(effects.is_empty(), "{effects:?}");
    assert_eq!(p.variable("hit"), Some(&Value::Number(0.0)));
}

#[test]
fn m47_s1_display_text_and_validator_parser_agree() {
    let json = r##"{
        "schema_version":1,"id":"c","title":"T","slide_size":{"w":1280,"h":720},
        "variables":[{"name":"score","value":42}],
        "scenes":[{"id":"sc0","title":"S","slides":[{"id":"s0","title":"Slide","objects":[]}]}]
    }"##;
    let c = Course::from_json(json).expect("valid json");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    assert_eq!(
        p.display_text("Score: %Course.ScorePercent%%%"),
        "Score: 100%"
    );
    assert_eq!(p.display_text("Pass mark 80%"), "Pass mark 80%");
    assert_eq!(p.display_text("100% of %score%"), "100% of 42");
    assert_eq!(p.display_text("%%score%%"), "%score%");
    assert_eq!(p.display_text("%Missing%"), "%Missing%");

    assert_eq!(
        coursecraft_course::variable_reference_spans("Score: %Course.ScorePercent%%%"),
        vec![7..28]
    );
    assert!(coursecraft_course::variable_reference_spans("Pass mark 80%").is_empty());
    assert_eq!(
        coursecraft_course::variable_reference_spans("100% of %score%"),
        vec![8..15]
    );
    assert!(coursecraft_course::variable_reference_spans("%%score%%").is_empty());
    assert_eq!(
        coursecraft_course::variable_reference_spans("%Missing%"),
        vec![0..9]
    );
}

#[test]
fn scene_slide_number_restarts_in_each_scene() {
    let mut c = course();
    let mut second = c.scenes[0].clone();
    second.id = "scene-two".into();
    second.slides = c.scenes[0].slides.split_off(2);
    c.scenes.push(second);
    let mut p = Player::new(&c).expect("player");
    assert_eq!(p.value("Scene.SlideNumber"), Some(Value::Number(0.0)));
    assert_eq!(p.value("Scene.Number"), Some(Value::Number(0.0)));
    p.handle(&Input::Start);
    assert_eq!(p.value("Scene.SlideNumber"), Some(Value::Number(1.0)));
    assert_eq!(p.value("Scene.Number"), Some(Value::Number(1.0)));
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&click("btn-start"));
    assert_eq!(p.value("Scene.SlideNumber"), Some(Value::Number(2.0)));
    for t in ["tab1", "tab2", "tab3"] {
        p.handle(&click(t));
    }
    p.handle(&click("btn-next"));
    assert_eq!(p.value("Course.SlideNumber"), Some(Value::Number(3.0)));
    assert_eq!(p.value("Scene.SlideNumber"), Some(Value::Number(1.0)));
    assert_eq!(p.value("Scene.Number"), Some(Value::Number(2.0)));
}

#[test]
fn m49_s2_group_sample_uses_group_timing_and_bounding_box() {
    let json = r##"{
        "schema_version": 1,
        "id": "m49-group-sample",
        "title": "Group Sample",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc0",
            "title": "S",
            "slides": [{
                "id": "s0",
                "title": "Slide",
                "duration_ms": 5000,
                "groups": [{
                    "id": "g1",
                    "entrance": { "effect": { "type": "fly_in", "from": "left" }, "duration_ms": 1000, "easing": "linear" },
                    "exit": { "effect": { "type": "fade" }, "duration_ms": 1000, "easing": "linear" },
                    "emphasis": [{ "effect": { "type": "pulse" }, "start_ms": 1500, "duration_ms": 1000, "repeat": 1, "easing": "linear" }]
                }],
                "objects": [
                    { "id": "a", "group": "g1", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 200, "y": 100, "w": 100, "h": 100 }, "timing": { "start_ms": 500, "end_ms": 4000 } },
                    { "id": "b", "group": "g1", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 400, "y": 100, "w": 200, "h": 100 }, "timing": { "start_ms": 1000, "end_ms": 4500 } }
                ]
            }]
        }]
    }"##;
    let c = Course::from_json(json).expect("valid json");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // Before group union start_ms (500): hidden.
    assert!(p.sample_group("g1").is_none());

    // At t = 500 (start of entrance): fly_in from left uses union bounding box (x=200..600, w=400).
    p.handle(&Input::Tick { ms: 500 });
    let s_ent = p.sample_group("g1").expect("entering");
    assert!(
        s_ent.offset.0 < -500.0,
        "group fly_in from left should start off-slide: {:?}",
        s_ent
    );

    // At t = 2000 (midpoint of pulse emphasis): scaled > 1.0.
    p.handle(&Input::Tick { ms: 1500 });
    let s_emph = p.sample_group("g1").expect("emphasis");
    assert!(s_emph.scale.0 > 1.01, "pulse should scale up: {:?}", s_emph);

    // Reduced motion: fly_in becomes fade, pulse (motion) stays at rest.
    p.set_reduced_motion(true);
    let s_reduced = p.sample_group("g1").expect("reduced");
    assert_eq!(s_reduced, crate::ObjectSample::IDENTITY);
    p.set_reduced_motion(false);

    // At t = 4000 (midpoint of exit [3500, 4500)): opacity ~ 0.5.
    p.handle(&Input::Tick { ms: 2000 });
    let s_exit = p.sample_group("g1").expect("exiting");
    assert!(
        (s_exit.opacity - 0.5).abs() < 0.05,
        "exit opacity: {:?}",
        s_exit
    );

    // At t = 4500 (exit finished): None.
    p.handle(&Input::Tick { ms: 500 });
    assert!(p.sample_group("g1").is_none());
}

#[test]
fn m49_s2_group_exit_ends_interactive_group_liveness() {
    // Members of g1 have no `end_ms` and no own `exit`, so without the group's exit they
    // would stay live after the 2000 ms slide timeline finishes. Members of g2 have
    // `end_ms` > `duration_ms`, so only the timeline-end check on group exit ends liveness.
    let json = r##"{
        "schema_version": 1,
        "id": "m49-group-live",
        "title": "Group Liveness",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "clicks", "value": 0 },
            { "name": "plain_clicks", "value": 0 }
        ],
        "scenes": [{
            "id": "sc0",
            "title": "S",
            "slides": [{
                "id": "s0",
                "title": "Slide",
                "duration_ms": 2000,
                "groups": [
                    {
                        "id": "g1",
                        "interactive": true,
                        "exit": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" }
                    },
                    {
                        "id": "g2",
                        "exit": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" }
                    }
                ],
                "objects": [
                    { "id": "a", "group": "g1", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 100, "y": 100, "w": 100, "h": 100 } },
                    { "id": "b", "group": "g1", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 200, "y": 100, "w": 100, "h": 100 } },
                    { "id": "c", "group": "g2", "kind": { "type": "shape", "shape": "rectangle", "fill": "#0000FF" }, "frame": { "x": 400, "y": 100, "w": 100, "h": 100 }, "timing": { "start_ms": 0, "end_ms": 5000 } },
                    { "id": "d", "group": "g2", "kind": { "type": "shape", "shape": "rectangle", "fill": "#0000FF" }, "frame": { "x": 500, "y": 100, "w": 100, "h": 100 }, "timing": { "start_ms": 0, "end_ms": 5000 } }
                ],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "g1" },
                        "action": { "action": "set_variable", "variable": "clicks", "value": 1 }
                    },
                    {
                        "when": { "event": "click", "object": "c" },
                        "action": { "action": "set_variable", "variable": "plain_clicks", "value": 1 }
                    }
                ]
            }]
        }]
    }"##;
    let c = Course::from_json(json).expect("valid json");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // Before exit finishes (t = 1750): both interactive group and plain group member are live.
    p.handle(&Input::Tick { ms: 1750 });
    p.handle(&Input::Click {
        object: "g1".into(),
    });
    assert_eq!(p.variable("clicks"), Some(&Value::Number(1.0)));
    p.handle(&Input::Click { object: "c".into() });
    assert_eq!(p.variable("plain_clicks"), Some(&Value::Number(1.0)));

    // After timeline ends (t = 2000): group exit finished -> neither g1 nor member c is live.
    p.handle(&Input::Tick { ms: 250 });
    let out = p.handle(&Input::Click {
        object: "g1".into(),
    });
    assert!(
        out.iter().any(|e| matches!(e, Effect::Warning { .. })),
        "clicking exited interactive group should warn: {out:?}"
    );
    let out_plain = p.handle(&Input::Click { object: "c".into() });
    assert!(
        out_plain
            .iter()
            .any(|e| matches!(e, Effect::Warning { .. })),
        "clicking member of exited group (even with end_ms > duration_ms) should warn: {out_plain:?}"
    );
}

#[test]
fn m49_s2_next_wake_ms_wakes_for_group_animation() {
    let json = r##"{
        "schema_version": 1,
        "id": "m49-group-wake",
        "title": "Group Wake",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc0",
            "title": "S",
            "slides": [{
                "id": "s0",
                "title": "Slide",
                "duration_ms": 5000,
                "groups": [{
                    "id": "g1",
                    "entrance": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" },
                    "exit": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" }
                }],
                "objects": [
                    { "id": "a", "group": "g1", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 100, "y": 100, "w": 100, "h": 100 } },
                    { "id": "b", "group": "g1", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 200, "y": 100, "w": 100, "h": 100 } }
                ]
            }]
        }]
    }"##;
    let mut c = Course::from_json(json).expect("valid json");
    c.player.show_seekbar = false;
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // At t=0: group entrance is running -> next_wake_ms == Some(0).
    assert_eq!(p.next_wake_ms(), Some(0));

    // At t=1000: group entrance finished, exit starts at 4500 -> wake delta == 3500.
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.next_wake_ms(), Some(3500));

    // At t=4600: group exit is running -> next_wake_ms == Some(0).
    p.handle(&Input::Tick { ms: 3600 });
    assert_eq!(p.next_wake_ms(), Some(0));
}

#[test]
fn m49_s4_master_object_animation_samples_on_every_slide_and_revisit() {
    let json = r##"{
        "schema_version": 1,
        "id": "m49-master-anim",
        "title": "Master Anim",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1",
            "title": "Master",
            "duration_ms": 5000,
            "objects": [{
                "id": "m_text",
                "kind": { "type": "text", "text": "Header" },
                "frame": { "x": 100, "y": 50, "w": 400, "h": 60 },
                "entrance": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" }
            }]
        }],
        "scenes": [{
            "id": "sc0",
            "title": "Scene",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "master": "m1",
                    "duration_ms": 3000,
                    "revisit": "reset"
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "master": "m1",
                    "duration_ms": 3000
                }
            ]
        }]
    }"##;
    let c = Course::from_json(json).expect("valid json");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // Slide 1 at t=0: fade entrance starts at opacity 0.
    let s0 = p.sample_master_object("m_text").expect("present at t=0");
    assert!(
        s0.opacity.abs() < 0.01,
        "expected opacity 0 at t=0, got {:?}",
        s0
    );

    // Slide 1 at t=600: entrance complete -> opacity 1.
    p.handle(&Input::Tick { ms: 600 });
    let s600 = p.sample_master_object("m_text").expect("present at t=600");
    assert!(
        (s600.opacity - 1.0).abs() < 0.01,
        "expected opacity 1 at t=600, got {:?}",
        s600
    );

    // Navigate to Slide 2 (same master): replays from t=0 -> opacity 0 at t=0, 1 at t=600.
    p.handle(&Input::Jump { slide: "s2".into() });
    let s2_0 = p
        .sample_master_object("m_text")
        .expect("present on s2 at t=0");
    assert!(
        s2_0.opacity.abs() < 0.01,
        "expected replay on s2 at t=0, got {:?}",
        s2_0
    );
    p.handle(&Input::Tick { ms: 600 });
    let s2_600 = p
        .sample_master_object("m_text")
        .expect("present on s2 at t=600");
    assert!(
        (s2_600.opacity - 1.0).abs() < 0.01,
        "expected opacity 1 on s2 at t=600, got {:?}",
        s2_600
    );

    // Revisit Slide 1 (revisit: reset): replays from t=0 -> opacity 0.
    p.handle(&Input::Jump { slide: "s1".into() });
    let revisit_0 = p
        .sample_master_object("m_text")
        .expect("present on revisit at t=0");
    assert!(
        revisit_0.opacity.abs() < 0.01,
        "expected replay on revisit at t=0, got {:?}",
        revisit_0
    );
}

#[test]
fn m49_s4_master_object_exit_hides_until_slide_ends() {
    let json = r##"{
        "schema_version": 1,
        "id": "m49-master-exit",
        "title": "Master Exit",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1",
            "title": "Master",
            "duration_ms": 5000,
            "objects": [{
                "id": "m_shape",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                "frame": { "x": 100, "y": 100, "w": 100, "h": 100 },
                "timing": { "start_ms": 0, "end_ms": 2000 },
                "exit": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" }
            }]
        }],
        "scenes": [{
            "id": "sc0",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "master": "m1",
                "duration_ms": 4000
            }]
        }]
    }"##;
    let c = Course::from_json(json).expect("valid json");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // Before exit (t=1000): visible at opacity 1.
    p.handle(&Input::Tick { ms: 1000 });
    let before = p
        .sample_master_object("m_shape")
        .expect("visible before exit");
    assert!((before.opacity - 1.0).abs() < 0.01);

    // Mid-exit (t=1750): opacity ~ 0.5.
    p.handle(&Input::Tick { ms: 750 });
    let mid = p.sample_master_object("m_shape").expect("visible mid-exit");
    assert!((mid.opacity - 0.5).abs() < 0.05);

    // After exit (t=2000 and t=3000): None until slide ends.
    p.handle(&Input::Tick { ms: 250 });
    assert!(p.sample_master_object("m_shape").is_none());
    p.handle(&Input::Tick { ms: 1000 });
    assert!(p.sample_master_object("m_shape").is_none());
}

/// M79-5: Static master objects stay non-interactive, unfocusable, and event-free,
/// while master buttons and objects with states are now live (clickable, Tab
/// stop, and saved in progress).
#[test]
fn m49_s4_static_master_objects_stay_noninteractive_while_buttons_and_states_are_now_live() {
    let json = r##"{
        "schema_version": 1,
        "id": "m49-master-static-behaviour",
        "title": "Master Non-interactive",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [{ "name": "hits", "value": 0 }],
        "masters": [{
            "id": "m1",
            "title": "Master",
            "duration_ms": 5000,
            "objects": [
                {
                    "id": "m_static",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#00FF00" },
                    "frame": { "x": 100, "y": 100, "w": 140, "h": 50 },
                    "entrance": { "effect": { "type": "fade" }, "duration_ms": 400, "easing": "linear" }
                },
                {
                    "id": "shared_obj",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                    "frame": { "x": 300, "y": 100, "w": 100, "h": 100 },
                    "entrance": { "effect": { "type": "fade" }, "duration_ms": 400, "easing": "linear" }
                }
            ]
        }],
        "scenes": [{
            "id": "sc0",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "master": "m1",
                "duration_ms": 3000,
                "objects": [{
                    "id": "shared_obj",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#0000FF" },
                    "frame": { "x": 500, "y": 100, "w": 100, "h": 100 }
                }],
                "triggers": [{
                    "when": { "event": "animation_completes", "object": "shared_obj" },
                    "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 }
                }]
            }]
        }]
    }"##;
    let c = Course::from_json(json).expect("valid json");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // A static master shape never joins keyboard focus order or accepts FocusChanged.
    assert!(
        !p.keyboard_objects().iter().any(|id| id == "m_static"),
        "static master shape must not appear in keyboard_objects: {:?}",
        p.keyboard_objects()
    );
    p.handle(&Input::FocusChanged {
        object: Some("m_static".into()),
    });
    assert_eq!(p.state().focused_object, None);

    // Ticking past the master entrance on `shared_obj` must not fire AnimationCompletes
    // (the slide's own `shared_obj` has no entrance, so `hits` stays 0).
    let tick_effects = p.handle(&Input::Tick { ms: 600 });
    assert_eq!(p.variable("hits"), Some(&Value::Number(0.0)));
    assert!(
        tick_effects.is_empty(),
        "expected no effects from master entrance tick, got {tick_effects:?}"
    );

    // Clicking a static master object produces a Warning (not on this slide) and no action effects.
    let click_effects = p.handle(&Input::Click {
        object: "m_static".into(),
    });
    assert!(
        click_effects
            .iter()
            .any(|e| matches!(e, Effect::Warning { .. })),
        "expected warning when clicking static master object, got {click_effects:?}"
    );
    assert_eq!(p.variable("hits"), Some(&Value::Number(0.0)));

    // Part 2: Master buttons and objects with states are now live on every slide using the master.
    let live_json = serde_json::json!({
        "schema_version": 1,
        "id": "m49-master-live-behaviour",
        "title": "Master Live",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1",
            "title": "Master",
            "duration_ms": 5000,
            "objects": [
                {
                    "id": "m_btn",
                    "kind": { "type": "button", "label": "Master Button" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 140.0, "h": 50.0 }
                },
                {
                    "id": "m_card",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#00AA00" },
                    "frame": { "x": 300.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                    "states": [{ "name": "visited" }]
                }
            ]
        }],
        "scenes": [{
            "id": "sc0",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "master": "m1",
                "duration_ms": 3000,
                "objects": []
            }]
        }]
    });
    let live_course = Course::from_json(&live_json.to_string()).expect("valid json");
    let live = live_course.for_play();
    let mut lp = Player::new(&live).expect("player");
    lp.handle(&Input::Start);

    assert!(
        lp.keyboard_objects().iter().any(|id| id == "m_btn"),
        "live master button must appear in keyboard_objects: {:?}",
        lp.keyboard_objects()
    );
    lp.handle(&Input::FocusChanged {
        object: Some("m_btn".into()),
    });
    assert_eq!(lp.state().focused_object.as_deref(), Some("m_btn"));

    let btn_click = lp.handle(&Input::Click {
        object: "m_btn".into(),
    });
    assert!(
        !btn_click
            .iter()
            .any(|e| matches!(e, Effect::Warning { .. })),
        "clicking live master button must not emit Warning: {btn_click:?}"
    );

    let card_click = lp.handle(&Input::Click {
        object: "m_card".into(),
    });
    assert!(
        !card_click
            .iter()
            .any(|e| matches!(e, Effect::Warning { .. })),
        "clicking live stateful master object must not emit Warning: {card_click:?}"
    );
    assert_eq!(
        lp.state()
            .object_states
            .get("s1")
            .and_then(|s| s.get("m_card"))
            .map(String::as_str),
        Some("visited")
    );

    let suspend = encode_suspend(&live, lp.state());
    let decoded = decode_suspend(&live, &suspend).expect("decode suspend");
    let resumed = Player::resume(&live, decoded).expect("resume");
    assert_eq!(resumed.object_state("m_card"), Some("visited"));
}

#[test]
fn m49_s4_next_wake_ms_wakes_for_master_animations() {
    let json = r##"{
        "schema_version": 1,
        "id": "m49-master-wake",
        "title": "Master Wake",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1",
            "title": "Master",
            "duration_ms": 5000,
            "groups": [{
                "id": "mg_hidden",
                "entrance": { "effect": { "type": "fade" }, "duration_ms": 2000, "easing": "linear" }
            }],
            "objects": [
                {
                    "id": "m_rect",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                    "frame": { "x": 100, "y": 100, "w": 100, "h": 100 },
                    "entrance": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" },
                    "exit": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" }
                },
                {
                    "id": "m_hid_a",
                    "group": "mg_hidden",
                    "initial_state": "hidden",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#00FF00" },
                    "frame": { "x": 250, "y": 100, "w": 50, "h": 50 }
                },
                {
                    "id": "m_hid_b",
                    "group": "mg_hidden",
                    "initial_state": "hidden",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#0000FF" },
                    "frame": { "x": 310, "y": 100, "w": 50, "h": 50 }
                }
            ]
        }],
        "scenes": [{
            "id": "sc0",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "master": "m1",
                "duration_ms": 5000
            }]
        }]
    }"##;
    let mut c = Course::from_json(json).expect("valid json");
    c.player.show_seekbar = false;
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // At t=0: master entrance is active -> Some(0).
    assert_eq!(p.next_wake_ms(), Some(0));

    // At t=1000: master entrance finished (hidden master group `mg_hidden` must not keep waking),
    // exit starts at 4500 -> wake delta 3500.
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.next_wake_ms(), Some(3500));

    // At t=4600: master exit is active -> Some(0).
    p.handle(&Input::Tick { ms: 3600 });
    assert_eq!(p.next_wake_ms(), Some(0));
}

#[test]
fn choices_wait_for_their_timing_fire_choice_selected_and_give_feedback_by_choice() {
    let mut c = true_false_course();
    {
        let slide = c.slide_mut("s-quiz").expect("quiz slide");
        for id in ["fb-true", "fb-false", "picked"] {
            slide.layers.push(
                serde_json::from_value(serde_json::json!({ "id": id, "name": id }))
                    .expect("a layer"),
            );
        }
        slide.triggers.push(
            serde_json::from_value(serde_json::json!({
                "action": { "action": "show_layer", "layer": "picked" },
                "when": { "event": "choice_selected", "choice": "false" }
            }))
            .expect("a trigger"),
        );
        let question = slide.question.as_mut().expect("question");
        question.timing.start_ms = 1000;
        question.correct_layer = Some("fb-true".into());
        for choice in &mut question.choices {
            choice.feedback_layer = Some(format!("fb-{}", choice.id));
        }
    }

    let mut p = open_quiz(&c);
    let early = p.handle(&Input::SelectChoice {
        choice: "false".into(),
    });
    assert!(
        messages(&early).iter().any(|m| m.contains("not on screen")),
        "{early:?}"
    );
    assert!(p.state().selected.is_empty());

    p.handle(&Input::Tick { ms: 1000 });
    let picked = p.handle(&Input::SelectChoice {
        choice: "false".into(),
    });
    assert!(has(
        &picked,
        &Effect::LayerShown {
            layer: "picked".into()
        }
    ));
    let effects = submit(&mut p);
    assert!(has(
        &effects,
        &Effect::LayerShown {
            layer: "fb-false".into()
        }
    ));
}

#[test]
fn m50_s4_quiz_passing_percent_tracks_course_quiz_setting() {
    let mut course = Course::from_json(
        r#"{
            "schema_version": 1,
            "id": "quiz_pct",
            "title": "Quiz Pct",
            "scenes": [{
                "id": "sc1",
                "title": "Main",
                "slides": [{ "id": "s1", "title": "Slide 1" }]
            }]
        }"#,
    )
    .expect("valid json");
    course.quiz = None;
    let player_no_quiz = Player::new(&course).expect("player");
    assert_eq!(
        player_no_quiz.value("Quiz.PassingPercent"),
        Some(Value::Number(0.0))
    );
    assert_eq!(
        player_no_quiz.display_text("Passing score: %Quiz.PassingPercent%%"),
        "Passing score: 0%"
    );

    course.quiz = Some(coursecraft_course::QuizSettings {
        passing_percent: 85,
        ..coursecraft_course::QuizSettings::default()
    });
    let player_with_quiz = Player::new(&course).expect("player");
    assert_eq!(
        player_with_quiz.value("Quiz.PassingPercent"),
        Some(Value::Number(85.0))
    );
    assert_eq!(
        player_with_quiz.display_text("Passing score: %Quiz.PassingPercent%%"),
        "Passing score: 85%"
    );
}

#[test]
fn m52_b15_retry_quiz_from_question_slide_clears_feedback_layer() {
    let course = Course::from_json(
        r#"{
            "schema_version": 1,
            "id": "m52-b15-single",
            "title": "M52 B15 Single",
            "scenes": [{
                "id": "sc1",
                "title": "Main",
                "slides": [{
                    "id": "q1",
                    "title": "Question 1",
                    "duration_ms": 5000,
                    "revisit": "resume",
                    "objects": [
                        { "id": "submit", "kind": { "type": "button", "label": "Submit" }, "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 40.0 } }
                    ],
                    "layers": [{
                        "id": "incorrect",
                        "name": "Incorrect",
                        "objects": [
                            { "id": "retry-btn", "kind": { "type": "button", "label": "Retry" }, "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 } }
                        ],
                        "triggers": [{
                            "when": { "event": "click", "object": "retry-btn" },
                            "action": { "action": "retry_quiz" }
                        }]
                    }],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Pick A",
                        "choices": [
                            { "id": "a", "text": "A", "correct": true },
                            { "id": "b", "text": "B", "correct": false }
                        ],
                        "attempts": 1,
                        "incorrect_layer": "incorrect"
                    },
                    "triggers": [{
                        "when": { "event": "click", "object": "submit" },
                        "action": { "action": "submit_question" }
                    }]
                }]
            }]
        }"#,
    )
    .expect("valid json");

    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1200 });
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit"));
    assert!(
        p.state().visible_layers.contains(&"incorrect".to_string()),
        "incorrect feedback layer should be visible after wrong submit"
    );

    p.handle(&click("retry-btn"));
    assert!(
        !p.state().visible_layers.contains(&"incorrect".to_string()),
        "incorrect feedback layer must be hidden after RetryQuiz"
    );
    assert_eq!(
        p.state().base.ms,
        0,
        "question slide timeline must restart fresh after RetryQuiz"
    );
    assert!(
        !p.state().saved_slides.contains_key("q1"),
        "question slide saved state must remain cleared"
    );
}

#[test]
fn m52_b15_retry_quiz_from_second_question_clears_all_questions() {
    let course = Course::from_json(
        r#"{
            "schema_version": 1,
            "id": "m52-b15-multi",
            "title": "M52 B15 Multi",
            "scenes": [{
                "id": "sc1",
                "title": "Main",
                "slides": [
                    {
                        "id": "q1",
                        "title": "Question 1",
                        "duration_ms": 5000,
                        "revisit": "resume",
                        "objects": [
                            { "id": "submit1", "kind": { "type": "button", "label": "Submit" }, "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 40.0 } }
                        ],
                        "layers": [{ "id": "incorrect", "name": "Incorrect" }],
                        "question": {
                            "kind": "multiple_choice",
                            "prompt": "Pick A",
                            "choices": [
                                { "id": "a", "text": "A", "correct": true },
                                { "id": "b", "text": "B", "correct": false }
                            ],
                            "attempts": 1,
                            "incorrect_layer": "incorrect"
                        },
                        "triggers": [{
                            "when": { "event": "click", "object": "submit1" },
                            "action": { "action": "submit_question" }
                        }]
                    },
                    {
                        "id": "q2",
                        "title": "Question 2",
                        "duration_ms": 5000,
                        "revisit": "resume",
                        "objects": [
                            { "id": "submit2", "kind": { "type": "button", "label": "Submit" }, "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 40.0 } }
                        ],
                        "layers": [{
                            "id": "incorrect",
                            "name": "Incorrect",
                            "objects": [
                                { "id": "retry-btn", "kind": { "type": "button", "label": "Retry" }, "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 } }
                            ],
                            "triggers": [{
                                "when": { "event": "click", "object": "retry-btn" },
                                "action": { "action": "retry_quiz" }
                            }]
                        }],
                        "question": {
                            "kind": "multiple_choice",
                            "prompt": "Pick A",
                            "choices": [
                                { "id": "a", "text": "A", "correct": true },
                                { "id": "b", "text": "B", "correct": false }
                            ],
                            "attempts": 1,
                            "incorrect_layer": "incorrect"
                        },
                        "triggers": [{
                            "when": { "event": "click", "object": "submit2" },
                            "action": { "action": "submit_question" }
                        }]
                    }
                ]
            }]
        }"#,
    )
    .expect("valid json");

    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit1"));
    assert!(p.state().visible_layers.contains(&"incorrect".to_string()));

    p.handle(&Input::Next);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("q2"));
    p.handle(&Input::Tick { ms: 900 });
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit2"));
    assert!(p.state().visible_layers.contains(&"incorrect".to_string()));

    p.handle(&click("retry-btn"));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("q1"));
    assert!(
        !p.state().visible_layers.contains(&"incorrect".to_string()),
        "q1 must enter fresh without incorrect layer"
    );
    assert!(
        !p.state().saved_slides.contains_key("q1") && !p.state().saved_slides.contains_key("q2"),
        "both q1 and q2 saved states must be cleared"
    );

    p.handle(&Input::Next);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("q2"));
    assert!(
        !p.state().visible_layers.contains(&"incorrect".to_string()),
        "q2 must also enter fresh with incorrect layer hidden"
    );
    assert_eq!(p.state().base.ms, 0, "q2 timeline must restart fresh");
}

/// A video slide that pauses at 250 ms under a layer whose button resumes the slide.
fn layer_resumes_slide_course(resume: serde_json::Value) -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "c",
        "title": "Layer resumes slide",
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "s1",
            "title": "Video",
            "duration_ms": 5000,
            "objects": [{
                "id": "vid",
                "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 },
                "timing": { "start_ms": 0 }
            }],
            "layers": [{
                "id": "intro",
                "name": "Intro",
                "duration_ms": 5000,
                "objects": [{
                    "id": "go",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 },
                    "timing": { "start_ms": 0 }
                }],
                "triggers": [
                    { "when": { "event": "click", "object": "go" }, "action": resume },
                    { "when": { "event": "click", "object": "go" }, "action": { "action": "hide_layer" } }
                ]
            }],
            "triggers": [
                { "when": { "event": "timeline_starts" }, "action": { "action": "show_layer", "layer": "intro" } },
                { "when": { "event": "timeline_reaches", "ms": 250 }, "action": { "action": "pause_timeline" } }
            ]
        }]}]
    });
    Course::from_json(&json.to_string()).expect("course")
}

#[test]
fn a_layer_button_can_resume_the_slide_timeline_and_its_video() {
    let c = layer_resumes_slide_course(
        serde_json::json!({ "action": "resume_timeline", "timeline": "slide" }),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 500 });
    assert!(p.state().base.paused, "the slide holds at 250 ms");
    let out = p.handle(&click("go"));
    assert!(!p.state().base.paused, "the slide runs again");
    assert!(out.contains(&Effect::TimelineResumed { layer: None }));
    assert!(out.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Play
    }));
}

#[test]
fn a_resume_without_a_target_on_a_layer_leaves_the_slide_held() {
    let c = layer_resumes_slide_course(serde_json::json!({ "action": "resume_timeline" }));
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 500 });
    p.handle(&click("go"));
    assert!(
        p.state().base.paused,
        "the layer's own timeline was not paused"
    );
}

#[test]
fn a_timeline_action_can_name_a_layer() {
    let c = layer_resumes_slide_course(
        serde_json::json!({ "action": "pause_timeline", "timeline": { "layer": "intro" } }),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let out = p.handle(&click("go"));
    assert!(out.contains(&Effect::TimelinePaused {
        layer: Some("intro".into())
    }));
}

fn shuffle_course(shuffle: bool) -> Course {
    let choices: Vec<serde_json::Value> = (1..=6)
        .map(|i| serde_json::json!({ "id": format!("c{i}"), "text": format!("Choice {i}"), "correct": i == 1 }))
        .collect();
    let json = serde_json::json!({
        "schema_version": 1, "id": "shuffle", "title": "Shuffle",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "q1", "title": "Q1", "duration_ms": 5000,
            "question": { "kind": "multiple_choice", "prompt": "Pick", "shuffle": shuffle, "choices": choices }
        }]}]
    });
    Course::from_json(&json.to_string()).unwrap()
}

#[test]
fn shuffled_choices_change_order_per_session_and_hold_within_one() {
    let course = shuffle_course(true);
    let authored: Vec<String> = (1..=6).map(|i| format!("c{i}")).collect();
    let orders: Vec<Vec<String>> = (0..8)
        .map(|seed| {
            let p = Player::with_draw_seed(&course, seed).unwrap();
            let order = p.choice_order();
            let mut sorted = order.clone();
            sorted.sort();
            assert_eq!(sorted, authored, "a permutation of the choices");
            assert_eq!(p.choice_order(), order, "stable within a session");
            order
        })
        .collect();
    assert!(
        orders.iter().any(|o| *o != authored),
        "some session is shuffled"
    );
    assert!(orders.iter().any(|o| *o != orders[0]), "sessions differ");
}

#[test]
fn unshuffled_choices_keep_the_authored_order() {
    let course = shuffle_course(false);
    let p = Player::with_draw_seed(&course, 7).unwrap();
    let authored: Vec<String> = (1..=6).map(|i| format!("c{i}")).collect();
    assert_eq!(p.choice_order(), authored);
}

#[test]
fn drawn_questions_take_the_draw_slides_player_overrides_then_their_own() {
    let course = Course::from_json(
        r#"{
            "schema_version": 1, "id": "draw-player", "title": "Draw player",
            "slide_size": { "w": 1280, "h": 720 },
            "banks": [{ "id": "b1", "title": "Bank", "slides": [
                { "id": "bs1", "title": "BS1", "duration_ms": 5000,
                  "player": { "show_nav": false },
                  "question": { "kind": "multiple_choice", "prompt": "Q1", "choices": [{ "id": "a", "text": "A", "correct": true }, { "id": "b", "text": "B" }] } },
                { "id": "bs2", "title": "BS2", "duration_ms": 5000,
                  "player": { "show_nav": false, "show_seekbar": true },
                  "question": { "kind": "multiple_choice", "prompt": "Q2", "choices": [{ "id": "a", "text": "A", "correct": true }, { "id": "b", "text": "B" }] } }
            ]}],
            "scenes": [{ "id": "sc1", "title": "Scene", "slides": [
                { "id": "draw", "title": "Draw", "duration_ms": 5000,
                  "draw": { "bank": "b1", "count": 2 },
                  "player": { "show_seekbar": false, "show_menu": false } }
            ]}]
        }"#,
    )
    .unwrap();
    let mut p = Player::with_draw_seed(&course, 3).unwrap();
    p.handle(&Input::Start);
    let mut seen = Vec::new();
    for _ in 0..2 {
        let id = p.current_slide().map(|s| s.id.clone()).unwrap();
        seen.push(id.clone());
        let settings = p.effective_player();
        assert!(!settings.show_menu, "{id}: from the draw slide");
        assert!(!settings.show_nav, "{id}: its own");
        assert_eq!(
            settings.show_seekbar,
            id == "bs2",
            "{id}: its own override beats the draw slide's"
        );
        let other = if id == "bs1" { "bs2" } else { "bs1" };
        p.handle(&Input::Jump {
            slide: other.into(),
        });
    }
    seen.sort();
    assert_eq!(seen, ["bs1", "bs2"]);
}

#[test]
fn m55b_b39_1_sample_object_and_master_object_return_none_after_group_exit() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-1-sample",
            "title": "B39.1 Sample",
            "slide_size": { "w": 1280, "h": 720 },
            "masters": [{
                "id": "mast1",
                "title": "Master",
                "duration_ms": 2000,
                "objects": [
                    {
                        "id": "m-txt",
                        "group": "m-grp",
                        "kind": { "type": "text", "text": "Hello", "style": {} },
                        "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 40.0 },
                        "timing": { "start_ms": 0 }
                    }
                ],
                "groups": [
                    {
                        "id": "m-grp",
                        "exit": { "effect": { "type": "fade" }, "duration_ms": 500 }
                    }
                ]
            }],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 2000,
                    "master": "mast1",
                    "objects": [
                        {
                            "id": "s-box",
                            "group": "s-grp",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
                            "timing": { "start_ms": 0 }
                        }
                    ],
                    "groups": [
                        {
                            "id": "s-grp",
                            "exit": { "effect": { "type": "fade" }, "duration_ms": 500 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    assert!(p.sample_object("s-box").is_some());
    assert!(p.object_current_bounds("s-box").is_some());
    assert!(p.sample_master_object("m-txt").is_some());
    assert!(p.sample_master_object_parts("m-txt", 2).is_some());

    p.handle(&Input::Tick { ms: 2000 });
    assert!(p.sample_object("s-box").is_none());
    assert!(p.object_current_bounds("s-box").is_none());
    assert!(p.sample_master_object("m-txt").is_none());
    assert!(p.sample_master_object_parts("m-txt", 2).is_none());
}

#[test]
fn m55b_b39_1_drop_onto_exited_group_member_target_misses() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-1-drop",
            "title": "B39.1 Drop",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [{ "name": "hit", "value": 0 }],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 2000,
                    "objects": [
                        {
                            "id": "card",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                            "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
                            "drag": { "targets": ["bin"], "snap": true, "return_on_miss": true }
                        },
                        {
                            "id": "bin",
                            "group": "bin-grp",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                            "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 },
                            "timing": { "start_ms": 0 }
                        }
                    ],
                    "groups": [
                        {
                            "id": "bin-grp",
                            "exit": { "effect": { "type": "fade" }, "duration_ms": 500 }
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "set_variable", "variable": "hit", "value": 1 },
                            "when": { "event": "dropped_on", "object": "card", "target": "bin" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 2000 });

    let fx = p.handle(&Input::ObjectDropped {
        object: "card".into(),
        x: 210.0,
        y: 10.0,
    });
    assert!(p.dropped_target("card").is_none());
    assert!(!fx.iter().any(|e| matches!(e, Effect::ObjectDropped { .. })));
    assert_eq!(p.variable("hit"), Some(&Value::Number(0.0)));
}

#[test]
fn m55b_b39_1_hotspot_in_exited_group_warns_and_places_no_marker() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-1-hotspot",
            "title": "B39.1 Hotspot",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 2000,
                    "objects": [
                        {
                            "id": "hs-img",
                            "group": "hs-grp",
                            "kind": { "type": "image", "src": "hs.png" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 200.0 },
                            "timing": { "start_ms": 0 }
                        }
                    ],
                    "groups": [
                        {
                            "id": "hs-grp",
                            "exit": { "effect": { "type": "fade" }, "duration_ms": 500 }
                        }
                    ],
                    "question": {
                        "kind": "hotspot",
                        "prompt": "Click",
                        "choices": [],
                        "hotspot_image": "hs-img",
                        "regions": [
                            { "id": "r1", "shape": "rect", "x": 100.0, "y": 100.0, "w": 100.0, "h": 100.0, "correct": true }
                        ]
                    }
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 2000 });

    let fx = p.handle(&Input::HotspotClicked { x: 150.0, y: 150.0 });
    assert!(
        warned(&fx),
        "expected warning when hotspot image group has exited"
    );
    assert!(p.state().hotspot_markers.is_empty());
}

#[test]
fn m55b_b39_1_objects_stop_intersecting_fires_when_group_exit_completes() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-1-intersect",
            "title": "B39.1 Intersect",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [
                { "name": "entered", "value": 0 },
                { "name": "exited", "value": 0 }
            ],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 2000,
                    "objects": [
                        {
                            "id": "a",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 }
                        },
                        {
                            "id": "b",
                            "group": "b-grp",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                            "frame": { "x": 120.0, "y": 120.0, "w": 80.0, "h": 80.0 },
                            "timing": { "start_ms": 0 }
                        }
                    ],
                    "groups": [
                        {
                            "id": "b-grp",
                            "exit": { "effect": { "type": "fade" }, "duration_ms": 500 }
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "set_variable", "variable": "entered", "value": 1 },
                            "when": { "event": "objects_intersect", "a": "a", "b": "b" }
                        },
                        {
                            "action": { "action": "set_variable", "variable": "exited", "value": 1 },
                            "when": { "event": "objects_stop_intersecting", "a": "a", "b": "b" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.variable("entered"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("exited"), Some(&Value::Number(0.0)));

    p.handle(&Input::Tick { ms: 2000 });
    assert_eq!(p.variable("exited"), Some(&Value::Number(1.0)));
}

#[test]
fn m55b_b39_2_fade_in_overlapping_objects_fire_intersect_at_slide_start() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-2-fade",
            "title": "B39.2 Fade Intersect",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [
                { "name": "hits", "value": 0 }
            ],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 2000,
                    "objects": [
                        {
                            "id": "a",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
                            "entrance": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" }
                        },
                        {
                            "id": "b",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                            "frame": { "x": 120.0, "y": 120.0, "w": 80.0, "h": 80.0 }
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 },
                            "when": { "event": "objects_intersect", "a": "a", "b": "b" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.sample_object("a").expect("a sampled at t=0").opacity, 0.0);
    assert_eq!(p.variable("hits"), Some(&Value::Number(1.0)));

    // Ticking into the fade-in must not fire a duplicate objects_intersect.
    p.handle(&Input::Tick { ms: 250 });
    p.handle(&Input::Tick { ms: 250 });
    assert_eq!(p.variable("hits"), Some(&Value::Number(1.0)));
}

#[test]
fn m55b_b39_2_hidden_and_delayed_objects_still_do_not_intersect() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-2-hidden",
            "title": "B39.2 Hidden And Delayed",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [
                { "name": "hidden_hits", "value": 0 },
                { "name": "delayed_hits", "value": 0 },
                { "name": "layer_hits", "value": 0 }
            ],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 3000,
                    "objects": [
                        {
                            "id": "base",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 }
                        },
                        {
                            "id": "hidden_obj",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
                            "initial_state": "hidden"
                        },
                        {
                            "id": "delayed_obj",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#556677" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
                            "timing": { "start_ms": 1000 }
                        }
                    ],
                    "layers": [
                        {
                            "id": "l1",
                            "name": "Hidden Layer",
                            "objects": [
                                {
                                    "id": "layer_obj",
                                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#778899" },
                                    "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 }
                                }
                            ]
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "set_variable", "variable": "hidden_hits", "op": "add", "value": 1 },
                            "when": { "event": "objects_intersect", "a": "base", "b": "hidden_obj" }
                        },
                        {
                            "action": { "action": "set_variable", "variable": "delayed_hits", "op": "add", "value": 1 },
                            "when": { "event": "objects_intersect", "a": "base", "b": "delayed_obj" }
                        },
                        {
                            "action": { "action": "set_variable", "variable": "layer_hits", "op": "add", "value": 1 },
                            "when": { "event": "objects_intersect", "a": "base", "b": "layer_obj" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.variable("hidden_hits"), Some(&Value::Number(0.0)));
    assert_eq!(p.variable("delayed_hits"), Some(&Value::Number(0.0)));
    assert_eq!(p.variable("layer_hits"), Some(&Value::Number(0.0)));

    // Tick to 1000 ms: delayed_obj enters its timing window and intersects once;
    // hidden_obj and layer_obj (on hidden layer) still do not intersect.
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.variable("hidden_hits"), Some(&Value::Number(0.0)));
    assert_eq!(p.variable("delayed_hits"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("layer_hits"), Some(&Value::Number(0.0)));
}

#[test]
fn m55b_b39_3_drag_dropped_miss_and_return_if_wrong_recompute_intersections() {
    let make_course = |return_if_wrong: bool| {
        Course::from_json(
            &serde_json::json!({
                "schema_version": 1,
                "id": "b39-3-drag",
                "title": "B39.3 Drag Miss",
                "slide_size": { "w": 1280, "h": 720 },
                "variables": [
                    { "name": "entered", "value": 0 },
                    { "name": "exited", "value": 0 }
                ],
                "scenes": [{
                    "id": "sc1",
                    "title": "Scene",
                    "slides": [{
                        "id": "s1",
                        "title": "Slide",
                        "objects": [
                            {
                                "id": "item1",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                                "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
                            },
                            {
                                "id": "t1",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#223344" },
                                "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 }
                            },
                            {
                                "id": "t2",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                                "frame": { "x": 400.0, "y": 0.0, "w": 80.0, "h": 80.0 }
                            },
                            {
                                "id": "s1",
                                "kind": { "type": "shape", "shape": "rectangle", "fill": "#445566" },
                                "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 }
                            }
                        ],
                        "question": {
                            "kind": "drag_drop",
                            "prompt": "Drag item1 to t1.",
                            "choices": [],
                            "drag_items": [
                                { "item": "item1", "target": "t1" }
                            ],
                            "drop_targets": ["t1", "t2"],
                            "return_if_wrong": return_if_wrong,
                            "points": 10,
                            "attempts": 2
                        },
                        "triggers": [
                            {
                                "action": { "action": "set_variable", "variable": "entered", "op": "add", "value": 1 },
                                "when": { "event": "objects_intersect", "a": "item1", "b": "s1" }
                            },
                            {
                                "action": { "action": "set_variable", "variable": "exited", "op": "add", "value": 1 },
                                "when": { "event": "objects_stop_intersecting", "a": "item1", "b": "s1" }
                            }
                        ]
                    }]
                }]
            })
            .to_string(),
        )
        .expect("valid course")
    };

    // Miss (target: None) sends item1 home and fires objects_stop_intersecting.
    let c_miss = make_course(false);
    let mut p = Player::new(&c_miss).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::DragDropped {
        item: "item1".into(),
        target: Some("t1".into()),
        x: 200.0,
        y: 0.0,
    });
    assert_eq!(p.variable("entered"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("exited"), Some(&Value::Number(0.0)));

    p.handle(&Input::DragDropped {
        item: "item1".into(),
        target: None,
        x: 10.0,
        y: 10.0,
    });
    assert_eq!(p.variable("exited"), Some(&Value::Number(1.0)));

    // return_if_wrong: dropping on wrong target t2 sends item1 home and fires objects_stop_intersecting.
    let c_wrong = make_course(true);
    let mut p = Player::new(&c_wrong).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::DragDropped {
        item: "item1".into(),
        target: Some("t1".into()),
        x: 200.0,
        y: 0.0,
    });
    assert_eq!(p.variable("entered"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("exited"), Some(&Value::Number(0.0)));

    p.handle(&Input::DragDropped {
        item: "item1".into(),
        target: Some("t2".into()),
        x: 400.0,
        y: 0.0,
    });
    assert_eq!(p.variable("exited"), Some(&Value::Number(1.0)));
}

#[test]
fn m55b_b39_3_hide_when_timeline_ends_recomputes_intersections() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-3-layer-hide",
            "title": "B39.3 Layer Hide",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [
                { "name": "entered", "value": 0 },
                { "name": "exited", "value": 0 }
            ],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 3000,
                    "objects": [
                        {
                            "id": "base_a",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 }
                        }
                    ],
                    "layers": [
                        {
                            "id": "l1",
                            "name": "Timed Layer",
                            "duration_ms": 1000,
                            "hide_when_timeline_ends": true,
                            "objects": [
                                {
                                    "id": "layer_obj",
                                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                                    "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 }
                                }
                            ]
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "show_layer", "layer": "l1" },
                            "when": { "event": "timeline_starts" }
                        },
                        {
                            "action": { "action": "set_variable", "variable": "entered", "op": "add", "value": 1 },
                            "when": { "event": "objects_intersect", "a": "base_a", "b": "layer_obj" }
                        },
                        {
                            "action": { "action": "set_variable", "variable": "exited", "op": "add", "value": 1 },
                            "when": { "event": "objects_stop_intersecting", "a": "base_a", "b": "layer_obj" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.variable("entered"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("exited"), Some(&Value::Number(0.0)));

    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.variable("exited"), Some(&Value::Number(1.0)));
}

#[test]
fn m55b_b39_3_player_seek_across_timing_boundary_recomputes_intersections() {
    let base_course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-3-seek-base",
            "title": "B39.3 Seek Base",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [
                { "name": "entered", "value": 0 },
                { "name": "exited", "value": 0 }
            ],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 4000,
                    "objects": [
                        {
                            "id": "a",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 }
                        },
                        {
                            "id": "b",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
                            "timing": { "start_ms": 1000, "end_ms": 3000 }
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "set_variable", "variable": "entered", "op": "add", "value": 1 },
                            "when": { "event": "objects_intersect", "a": "a", "b": "b" }
                        },
                        {
                            "action": { "action": "set_variable", "variable": "exited", "op": "add", "value": 1 },
                            "when": { "event": "objects_stop_intersecting", "a": "a", "b": "b" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&base_course).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.variable("entered"), Some(&Value::Number(0.0)));
    assert_eq!(p.variable("exited"), Some(&Value::Number(0.0)));

    p.handle(&Input::PlayerSeek { ms: 1500 });
    assert_eq!(p.variable("entered"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("exited"), Some(&Value::Number(0.0)));

    p.handle(&Input::PlayerSeek { ms: 500 });
    assert_eq!(p.variable("entered"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("exited"), Some(&Value::Number(1.0)));

    // Also verify seek_layer across a layer object's timing boundary.
    let layer_course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-3-seek-layer",
            "title": "B39.3 Seek Layer",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [
                { "name": "entered", "value": 0 },
                { "name": "exited", "value": 0 }
            ],
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 4000,
                    "objects": [],
                    "layers": [
                        {
                            "id": "l1",
                            "name": "Seekable Layer",
                            "duration_ms": 3000,
                            "allow_seek": "yes",
                            "objects": [
                                {
                                    "id": "la",
                                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                                    "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 }
                                },
                                {
                                    "id": "lb",
                                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
                                    "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
                                    "timing": { "start_ms": 1000, "end_ms": 2500 }
                                }
                            ]
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "show_layer", "layer": "l1" },
                            "when": { "event": "timeline_starts" }
                        },
                        {
                            "action": { "action": "set_variable", "variable": "entered", "op": "add", "value": 1 },
                            "when": { "event": "objects_intersect", "a": "la", "b": "lb" }
                        },
                        {
                            "action": { "action": "set_variable", "variable": "exited", "op": "add", "value": 1 },
                            "when": { "event": "objects_stop_intersecting", "a": "la", "b": "lb" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&layer_course).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.variable("entered"), Some(&Value::Number(0.0)));
    assert_eq!(p.variable("exited"), Some(&Value::Number(0.0)));

    p.handle(&Input::PlayerSeek { ms: 1500 });
    assert_eq!(p.variable("entered"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("exited"), Some(&Value::Number(0.0)));

    p.handle(&Input::PlayerSeek { ms: 500 });
    assert_eq!(p.variable("entered"), Some(&Value::Number(1.0)));
    assert_eq!(p.variable("exited"), Some(&Value::Number(1.0)));
}

#[test]
fn m55b_b39_4_hide_layer_and_show_layer_clear_stale_marker_silently() {
    let c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-4-marker-layers",
            "title": "B39.4 Marker Layers",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "m_base",
                            "kind": { "type": "marker", "title": "Base", "body": "Base body" },
                            "frame": { "x": 40.0, "y": 40.0, "w": 32.0, "h": 32.0 }
                        }
                    ],
                    "layers": [
                        {
                            "id": "layer_a",
                            "name": "Layer A",
                            "objects": [
                                {
                                    "id": "m_a",
                                    "kind": { "type": "marker", "title": "A", "body": "A body" },
                                    "frame": { "x": 40.0, "y": 120.0, "w": 32.0, "h": 32.0 }
                                }
                            ]
                        },
                        {
                            "id": "layer_b",
                            "name": "Layer B",
                            "hide_other_layers": true,
                            "objects": []
                        },
                        {
                            "id": "layer_c",
                            "name": "Layer C",
                            "hide_base_objects": true,
                            "objects": []
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "show_layer", "layer": "layer_a" },
                            "when": { "event": "key_pressed", "key": "1" }
                        },
                        {
                            "action": { "action": "hide_layer", "layer": "layer_a" },
                            "when": { "event": "key_pressed", "key": "2" }
                        },
                        {
                            "action": { "action": "show_layer", "layer": "layer_b" },
                            "when": { "event": "key_pressed", "key": "3" }
                        },
                        {
                            "action": { "action": "show_layer", "layer": "layer_c" },
                            "when": { "event": "key_pressed", "key": "4" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // 1. Open marker on layer A, then hide layer A -> silent clear.
    p.handle(&Input::KeyPressed { key: "1".into() });
    p.handle(&Input::MarkerToggled {
        object: "m_a".into(),
    });
    assert_eq!(p.marker_open(), Some("m_a"));
    let effects = p.handle(&Input::KeyPressed { key: "2".into() });
    assert_eq!(p.marker_open(), None);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::MarkerClosed { .. })),
        "hiding a layer must clear marker_open silently: {effects:?}"
    );

    // 2. Open marker on layer A, then show layer B (hide_other_layers: true) -> silent clear.
    p.handle(&Input::KeyPressed { key: "1".into() });
    p.handle(&Input::MarkerToggled {
        object: "m_a".into(),
    });
    assert_eq!(p.marker_open(), Some("m_a"));
    let effects = p.handle(&Input::KeyPressed { key: "3".into() });
    assert_eq!(p.marker_open(), None);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::MarkerClosed { .. })),
        "hide_other_layers must clear marker_open silently: {effects:?}"
    );

    // 3. Open base marker, then show layer C (hide_base_objects: true) -> silent clear.
    p.handle(&Input::MarkerToggled {
        object: "m_base".into(),
    });
    assert_eq!(p.marker_open(), Some("m_base"));
    let effects = p.handle(&Input::KeyPressed { key: "4".into() });
    assert_eq!(p.marker_open(), None);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::MarkerClosed { .. })),
        "hide_base_objects must clear marker_open silently: {effects:?}"
    );
}

#[test]
fn m55b_b39_4_set_state_tick_and_seek_clear_stale_marker() {
    let c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-4-marker-state-time",
            "title": "B39.4 Marker State And Time",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "duration_ms": 3000,
                    "objects": [
                        {
                            "id": "m_state",
                            "kind": { "type": "marker", "title": "S", "body": "Body" },
                            "frame": { "x": 40.0, "y": 40.0, "w": 32.0, "h": 32.0 },
                            "states": [
                                { "name": "hidden" },
                                { "name": "disabled" }
                            ]
                        },
                        {
                            "id": "m_win",
                            "kind": { "type": "marker", "title": "W", "body": "Body" },
                            "frame": { "x": 40.0, "y": 100.0, "w": 32.0, "h": 32.0 },
                            "timing": { "start_ms": 0, "end_ms": 1000 }
                        },
                        {
                            "id": "m_seek",
                            "kind": { "type": "marker", "title": "K", "body": "Body" },
                            "frame": { "x": 40.0, "y": 160.0, "w": 32.0, "h": 32.0 },
                            "timing": { "start_ms": 500, "end_ms": 2000 }
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "change_state", "object": "m_state", "state": "hidden" },
                            "when": { "event": "key_pressed", "key": "1" }
                        },
                        {
                            "action": { "action": "change_state", "object": "m_state", "state": "disabled" },
                            "when": { "event": "key_pressed", "key": "2" }
                        },
                        {
                            "action": { "action": "change_state", "object": "m_state", "state": "normal" },
                            "when": { "event": "key_pressed", "key": "3" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // 1. State -> hidden clears marker_open.
    p.handle(&Input::MarkerToggled {
        object: "m_state".into(),
    });
    assert_eq!(p.marker_open(), Some("m_state"));
    p.handle(&Input::KeyPressed { key: "1".into() });
    assert_eq!(p.marker_open(), None);

    // 2. State -> disabled clears marker_open.
    p.handle(&Input::KeyPressed { key: "3".into() });
    p.handle(&Input::MarkerToggled {
        object: "m_state".into(),
    });
    assert_eq!(p.marker_open(), Some("m_state"));
    p.handle(&Input::KeyPressed { key: "2".into() });
    assert_eq!(p.marker_open(), None);

    // 3. Tick past timing window end_ms clears marker_open.
    p.handle(&Input::MarkerToggled {
        object: "m_win".into(),
    });
    assert_eq!(p.marker_open(), Some("m_win"));
    p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.marker_open(), None);

    // 4. Seek to timing window, open marker, then seek before start_ms clears marker_open.
    p.handle(&Input::PlayerSeek { ms: 1000 });
    p.handle(&Input::MarkerToggled {
        object: "m_seek".into(),
    });
    assert_eq!(p.marker_open(), Some("m_seek"));
    p.handle(&Input::PlayerSeek { ms: 200 });
    assert_eq!(p.marker_open(), None);
}

#[test]
fn m55b_b39_4_show_layer_hide_other_layers_resets_try_again_choices() {
    let c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-4-try-again",
            "title": "B39.4 Try Again",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Question",
                    "objects": [
                        {
                            "id": "c_right",
                            "kind": { "type": "button", "label": "Right" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 100.0, "h": 40.0 }
                        },
                        {
                            "id": "c_wrong",
                            "kind": { "type": "button", "label": "Wrong" },
                            "frame": { "x": 100.0, "y": 160.0, "w": 100.0, "h": 40.0 }
                        },
                        {
                            "id": "btn_submit",
                            "kind": { "type": "button", "label": "Submit" },
                            "frame": { "x": 200.0, "y": 100.0, "w": 80.0, "h": 40.0 }
                        },
                        {
                            "id": "btn_other",
                            "kind": { "type": "button", "label": "Other" },
                            "frame": { "x": 300.0, "y": 100.0, "w": 100.0, "h": 40.0 }
                        }
                    ],
                    "layers": [
                        {
                            "id": "try_again",
                            "name": "Try Again",
                            "objects": []
                        },
                        {
                            "id": "other_layer",
                            "name": "Other",
                            "hide_other_layers": true,
                            "objects": []
                        }
                    ],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Pick one.",
                        "choices": [
                            { "id": "c_right", "text": "Right", "correct": true },
                            { "id": "c_wrong", "text": "Wrong", "correct": false }
                        ],
                        "attempts": 2,
                        "try_again_layer": "try_again"
                    },
                    "triggers": [
                        {
                            "action": { "action": "submit_question" },
                            "when": { "event": "click", "object": "btn_submit" }
                        },
                        {
                            "action": { "action": "show_layer", "layer": "other_layer" },
                            "when": { "event": "click", "object": "btn_other" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice {
        choice: "c_wrong".into(),
    });
    p.handle(&Input::Click {
        object: "btn_submit".into(),
    });
    assert!(p.state().visible_layers.iter().any(|l| l == "try_again"));
    assert!(p.state().selected.contains("c_wrong"));

    p.handle(&Input::Click {
        object: "btn_other".into(),
    });
    assert!(!p.state().visible_layers.iter().any(|l| l == "try_again"));
    assert!(
        p.state().selected.is_empty(),
        "hiding try_again via hide_other_layers must clear selected choices"
    );
}

#[test]
fn m55b_b39_5_active_state_runs_override_links_on_text_and_shape() {
    let c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-5-state-links",
            "title": "B39.5 State Links",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "txt1",
                            "kind": { "type": "text", "text": "Plain base" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 40.0 },
                            "states": [{
                                "name": "linked",
                                "runs": [{
                                    "text": "Open",
                                    "link": { "type": "url", "url": "https://example.com/txt" }
                                }]
                            }]
                        },
                        {
                            "id": "shp1",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" },
                            "frame": { "x": 100.0, "y": 160.0, "w": 200.0, "h": 40.0 },
                            "states": [{
                                "name": "linked",
                                "runs": [{
                                    "text": "Shape link",
                                    "link": { "type": "url", "url": "https://example.com/shp" }
                                }]
                            }]
                        },
                        {
                            "id": "btn_go",
                            "kind": { "type": "button", "label": "Go" },
                            "frame": { "x": 400.0, "y": 100.0, "w": 80.0, "h": 40.0 }
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "change_state", "object": "txt1", "state": "linked" },
                            "when": { "event": "click", "object": "btn_go" }
                        },
                        {
                            "action": { "action": "change_state", "object": "shp1", "state": "linked" },
                            "when": { "event": "click", "object": "btn_go" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(p.object_links("txt1").is_empty());
    assert!(p.object_links("shp1").is_empty());
    assert!(p.link_objects().is_empty());

    p.handle(&Input::Click {
        object: "btn_go".into(),
    });
    assert_eq!(
        p.object_links("txt1"),
        vec![coursecraft_course::Link::Url {
            url: "https://example.com/txt".into()
        }]
    );
    assert_eq!(
        p.object_links("shp1"),
        vec![coursecraft_course::Link::Url {
            url: "https://example.com/shp".into()
        }]
    );
    assert_eq!(
        p.link_objects(),
        vec![
            (
                "txt1".into(),
                vec![coursecraft_course::Link::Url {
                    url: "https://example.com/txt".into()
                }]
            ),
            (
                "shp1".into(),
                vec![coursecraft_course::Link::Url {
                    url: "https://example.com/shp".into()
                }]
            ),
        ]
    );
}

#[test]
fn m55b_b39_5_active_state_plain_text_or_empty_runs_clears_base_links() {
    let c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-5-clear-links",
            "title": "B39.5 Clear Links",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "txt1",
                            "kind": {
                                "type": "text",
                                "text": "Base",
                                "runs": [{
                                    "text": "Base link",
                                    "link": { "type": "url", "url": "https://example.com/base" }
                                }]
                            },
                            "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 40.0 },
                            "states": [
                                { "name": "plain", "text": "Plain" },
                                { "name": "cleared", "runs": [] }
                            ]
                        },
                        {
                            "id": "btn_plain",
                            "kind": { "type": "button", "label": "Plain" },
                            "frame": { "x": 400.0, "y": 100.0, "w": 80.0, "h": 40.0 }
                        },
                        {
                            "id": "btn_cleared",
                            "kind": { "type": "button", "label": "Cleared" },
                            "frame": { "x": 400.0, "y": 160.0, "w": 80.0, "h": 40.0 }
                        }
                    ],
                    "triggers": [
                        {
                            "action": { "action": "change_state", "object": "txt1", "state": "plain" },
                            "when": { "event": "click", "object": "btn_plain" }
                        },
                        {
                            "action": { "action": "change_state", "object": "txt1", "state": "cleared" },
                            "when": { "event": "click", "object": "btn_cleared" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.object_links("txt1").len(), 1);
    assert_eq!(p.link_objects().len(), 1);

    p.handle(&Input::Click {
        object: "btn_plain".into(),
    });
    assert!(p.object_links("txt1").is_empty());
    assert!(p.link_objects().is_empty());

    p.handle(&Input::Click {
        object: "btn_cleared".into(),
    });
    assert!(p.object_links("txt1").is_empty());
    assert!(p.link_objects().is_empty());
}

#[test]
fn m55b_b39_5_path_text_links_exposed_and_follow_state_overrides() {
    let c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-5-path-links",
            "title": "B39.5 Path Links",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [
                        {
                            "id": "p1",
                            "kind": {
                                "type": "path",
                                "points": [{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 }],
                                "outline": { "color": "#000000", "width": 2.0, "dash": "solid" },
                                "text": {
                                    "text": "Path link",
                                    "runs": [{
                                        "text": "Path link",
                                        "link": { "type": "url", "url": "https://example.com/path" }
                                    }]
                                }
                            },
                            "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 60.0 },
                            "states": [
                                { "name": "plain", "text": "No link" }
                            ]
                        },
                        {
                            "id": "btn_plain",
                            "kind": { "type": "button", "label": "Plain" },
                            "frame": { "x": 400.0, "y": 100.0, "w": 80.0, "h": 40.0 }
                        }
                    ],
                    "triggers": [{
                        "action": { "action": "change_state", "object": "p1", "state": "plain" },
                        "when": { "event": "click", "object": "btn_plain" }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(
        p.object_links("p1"),
        vec![coursecraft_course::Link::Url {
            url: "https://example.com/path".into()
        }]
    );
    assert_eq!(
        p.link_objects(),
        vec![(
            "p1".into(),
            vec![coursecraft_course::Link::Url {
                url: "https://example.com/path".into()
            }]
        )]
    );

    p.handle(&Input::Click {
        object: "btn_plain".into(),
    });
    assert!(p.object_links("p1").is_empty());
    assert!(p.link_objects().is_empty());
}

#[test]
fn m55b_b39_5_table_cell_links_row_major_and_skips_covered_cells() {
    let c = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "b39-5-table-links",
            "title": "B39.5 Table Links",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Slide",
                    "objects": [{
                        "id": "tbl",
                        "kind": {
                            "type": "table",
                            "columns": [0.5, 0.5],
                            "rows": [
                                {
                                    "height": 0.5,
                                    "cells": [
                                        {
                                            "text": "Link A",
                                            "col_span": 2,
                                            "runs": [{
                                                "text": "Link A",
                                                "link": { "type": "url", "url": "https://example.com/a" }
                                            }]
                                        },
                                        {
                                            "text": "Stale B",
                                            "runs": [{
                                                "text": "Stale B",
                                                "link": { "type": "url", "url": "https://example.com/stale" }
                                            }]
                                        }
                                    ]
                                },
                                {
                                    "height": 0.5,
                                    "cells": [
                                        { "text": "Plain" },
                                        {
                                            "text": "Link C",
                                            "runs": [{
                                                "text": "Link C",
                                                "link": { "type": "url", "url": "https://example.com/c" }
                                            }]
                                        }
                                    ]
                                }
                            ]
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 200.0 }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let expected = vec![
        coursecraft_course::Link::Url {
            url: "https://example.com/a".into(),
        },
        coursecraft_course::Link::Url {
            url: "https://example.com/c".into(),
        },
    ];
    assert_eq!(p.object_links("tbl"), expected);
    assert_eq!(p.link_objects(), vec![("tbl".into(), expected)]);
}

#[test]
fn m67_s5_hotspot_marker_removed_removes_marker_when_unlocked_and_rejects_locked_or_oob() {
    let regions = serde_json::json!([
        rect_region("a", 50.0, 50.0, 80.0, 80.0, true),
        rect_region("b", 200.0, 50.0, 80.0, 80.0, true),
    ]);
    let mut c = hotspot_course(2, regions);
    hotspot_question(&mut c).attempts = 1;
    let mut p = open_quiz(&c);

    p.handle(&Input::HotspotClicked { x: 90.0, y: 90.0 });
    p.handle(&Input::HotspotClicked { x: 240.0, y: 90.0 });
    assert_eq!(p.state().hotspot_markers, vec![(90.0, 90.0), (240.0, 90.0)]);

    // Removing index 0 removes the first marker and emits HotspotMarked.
    let fx = p.handle(&Input::HotspotMarkerRemoved { index: 0 });
    assert!(has(
        &fx,
        &Effect::HotspotMarked {
            markers: vec![(240.0, 90.0)]
        }
    ));
    assert_eq!(p.state().hotspot_markers, vec![(240.0, 90.0)]);

    // Out-of-bounds index warns and leaves markers unchanged.
    let fx = p.handle(&Input::HotspotMarkerRemoved { index: 5 });
    assert!(fx.iter().any(|e| matches!(e, Effect::Warning { .. })));
    assert_eq!(p.state().hotspot_markers, vec![(240.0, 90.0)]);

    // Lock the question by submitting; further removals warn and do nothing.
    submit(&mut p);
    let fx = p.handle(&Input::HotspotMarkerRemoved { index: 0 });
    assert!(fx.iter().any(|e| matches!(e, Effect::Warning { .. })));
    assert_eq!(p.state().hotspot_markers, vec![(240.0, 90.0)]);
}

#[test]
fn m67_s5_hotspot_choice_list_grades_require_all_true_and_false() {
    let regions = serde_json::json!([
        { "id": "r1", "shape": "rect", "x": 50.0, "y": 50.0, "w": 80.0, "h": 80.0, "correct": true, "label": "Area 1" },
        { "id": "r2", "shape": "rect", "x": 200.0, "y": 50.0, "w": 80.0, "h": 80.0, "correct": true, "label": "Area 2" },
        { "id": "r3", "shape": "rect", "x": 350.0, "y": 50.0, "w": 80.0, "h": 80.0, "correct": false, "label": "Wrong" },
    ]);

    // require_all_regions = true: placing wrong, removing it, then placing both correct passes.
    let mut c_all = hotspot_course(2, regions.clone());
    hotspot_question(&mut c_all).require_all_regions = true;
    let mut p = open_quiz(&c_all);
    p.handle(&Input::HotspotClicked { x: 90.0, y: 90.0 });
    p.handle(&Input::HotspotClicked { x: 390.0, y: 90.0 });
    p.handle(&Input::HotspotMarkerRemoved { index: 1 });
    p.handle(&Input::HotspotClicked { x: 240.0, y: 90.0 });
    let fx = submit(&mut p);
    assert_eq!(answered(&fx), Some((true, Some(1))));

    // require_all_regions = false: placing one correct marker, removing wrong, passes.
    let mut c_any = hotspot_course(2, regions);
    hotspot_question(&mut c_any).require_all_regions = false;
    let mut p = open_quiz(&c_any);
    p.handle(&Input::HotspotClicked { x: 90.0, y: 90.0 });
    p.handle(&Input::HotspotClicked { x: 390.0, y: 90.0 });
    p.handle(&Input::HotspotMarkerRemoved { index: 1 });
    let fx = submit(&mut p);
    assert_eq!(answered(&fx), Some((true, Some(1))));
}

#[test]
fn hidden_media_never_autoplay() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "hidden-audio",
        "title": "Hidden audio",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 10000,
                "objects": [
                    {
                        "id": "aud_hidden",
                        "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                        "initial_state": "hidden",
                        "editor_hidden": true
                    },
                    {
                        "id": "aud_late_hidden",
                        "kind": { "type": "audio", "src": "b.mp3", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                        "timing": { "start_ms": 2000 },
                        "initial_state": "hidden"
                    },
                    {
                        "id": "aud_shown",
                        "kind": { "type": "audio", "src": "c.mp3", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                    }
                ]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(!has(&fx, &media_effect("aud_hidden", MediaOp::Play)));
    assert!(!p.is_media_playing("aud_hidden"));
    assert!(p.is_media_playing("aud_shown"));

    let fx = p.handle(&Input::Tick { ms: 3000 });
    assert!(!has(&fx, &media_effect("aud_late_hidden", MediaOp::Play)));
    assert!(!p.is_media_playing("aud_late_hidden"));

    // Seeking into a hidden clip's window does not start it either.
    p.handle(&Input::PlayerSeek { ms: 5000 });
    assert!(!p.is_media_playing("aud_hidden"));
    assert!(!p.is_media_playing("aud_late_hidden"));
}

#[test]
fn a_closed_timeline_eye_starts_objects_and_whole_interactive_groups_hidden() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "eye",
        "title": "Eye",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 10000,
                "groups": [
                    { "id": "g_all", "interactive": true },
                    { "id": "g_some", "interactive": true }
                ],
                "objects": [
                    {
                        "id": "vid_eye",
                        "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                        "editor_hidden": true
                    },
                    {
                        "id": "lottie_eye",
                        "kind": { "type": "lottie", "src": "a.json", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                        "editor_hidden": true
                    },
                    { "id": "a", "group": "g_all", "editor_hidden": true, "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 } },
                    { "id": "b", "group": "g_all", "editor_hidden": true, "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 20.0, "y": 0.0, "w": 10.0, "h": 10.0 } },
                    { "id": "c", "group": "g_some", "editor_hidden": true, "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 40.0, "y": 0.0, "w": 10.0, "h": 10.0 } },
                    { "id": "d", "group": "g_some", "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" }, "frame": { "x": 60.0, "y": 0.0, "w": 10.0, "h": 10.0 } }
                ],
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 1000 },
                    "action": { "action": "play_media", "object": "vid_eye" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert_eq!(p.object_state("vid_eye"), Some("hidden"));
    assert!(!has(&fx, &media_effect("vid_eye", MediaOp::Play)));
    assert!(!has(&fx, &media_effect("lottie_eye", MediaOp::Play)));
    assert!(!p.is_media_playing("lottie_eye"));
    assert_eq!(p.object_state("a"), Some("hidden"));
    assert_eq!(p.object_state("c"), Some("normal"));
    // A trigger can still play a media object hidden with the eye.
    p.handle(&Input::Tick { ms: 1500 });
    assert!(p.is_media_playing("vid_eye"));
}

#[test]
fn eye_hidden_media_on_a_layer_stay_silent_and_reset_hidden() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "eye-layer",
        "title": "Eye layer",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [],
                "layers": [{
                    "id": "l1",
                    "name": "Layer",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "aud",
                        "editor_hidden": true,
                        "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                    }]
                }],
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "show_layer", "layer": "l1" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(!has(&fx, &media_effect("aud", MediaOp::Play)));
    assert!(!p.is_media_playing("aud"));
    assert_eq!(p.object_state("aud"), Some("hidden"));
}

#[test]
fn m68_s1_timeline_starts_showing_hidden_0ms_video_starts_it() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s1-show",
        "title": "Show 0ms",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "vid",
                    "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                    "initial_state": "hidden"
                }],
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "change_state", "object": "vid", "state": "normal" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(has(&fx, &media_effect("vid", MediaOp::Play)));
    assert!(p.is_media_playing("vid"));
}

#[test]
fn m68_s1_timeline_starts_hiding_visible_0ms_audio_prevents_autoplay() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s1-hide",
        "title": "Hide 0ms",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "aud",
                    "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                }],
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "change_state", "object": "aud", "state": "hidden" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(!has(&fx, &media_effect("aud", MediaOp::Play)));
    assert!(!p.is_media_playing("aud"));
}

#[test]
fn m68_s1_layer_timeline_starts_controls_0ms_autoplay() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s1-layer",
        "title": "Layer 0ms",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "vid_l",
                            "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                            "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                            "initial_state": "hidden"
                        },
                        {
                            "id": "aud_l",
                            "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                            "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "timeline_starts", "layer": "l1" },
                            "action": { "action": "change_state", "object": "vid_l", "state": "normal" }
                        },
                        {
                            "when": { "event": "timeline_starts", "layer": "l1" },
                            "action": { "action": "change_state", "object": "aud_l", "state": "hidden" }
                        }
                    ]
                }],
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "show_layer", "layer": "l1" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(has(&fx, &media_effect("vid_l", MediaOp::Play)));
    assert!(p.is_media_playing("vid_l"));
    assert!(!has(&fx, &media_effect("aud_l", MediaOp::Play)));
    assert!(!p.is_media_playing("aud_l"));
}

#[test]
fn m68_s1_lightbox_timeline_starts_controls_0ms_autoplay() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s1-lightbox",
        "title": "Lightbox 0ms",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "btn",
                        "kind": { "type": "button", "label": "Open" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 }
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "btn" },
                        "action": { "action": "lightbox_slide", "slide": "s_lb" }
                    }]
                },
                {
                    "id": "s_lb",
                    "title": "Lightbox",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "vid_lb",
                            "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                            "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                            "initial_state": "hidden"
                        },
                        {
                            "id": "aud_lb",
                            "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                            "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "timeline_starts" },
                            "action": { "action": "change_state", "object": "vid_lb", "state": "normal" }
                        },
                        {
                            "when": { "event": "timeline_starts" },
                            "action": { "action": "change_state", "object": "aud_lb", "state": "hidden" }
                        }
                    ]
                }
            ]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::Click {
        object: "btn".into(),
    });
    assert!(has(&fx, &media_effect("vid_lb", MediaOp::Play)));
    assert!(p.is_media_playing("vid_lb"));
    assert!(!has(&fx, &media_effect("aud_lb", MediaOp::Play)));
    assert!(!p.is_media_playing("aud_lb"));
}

#[test]
fn m68_s1_chained_trigger_at_timeline_starts_controls_0ms_autoplay() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s1-chain",
        "title": "Chained 0ms",
        "variables": [{ "name": "go", "value": false }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "vid",
                    "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                    "initial_state": "hidden"
                }],
                "triggers": [
                    {
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "set_variable", "variable": "go", "op": "assign", "value": true }
                    },
                    {
                        "when": { "event": "variable_changes", "variable": "go" },
                        "action": { "action": "change_state", "object": "vid", "state": "normal" }
                    }
                ]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(has(&fx, &media_effect("vid", MediaOp::Play)));
    assert!(p.is_media_playing("vid"));
}

#[test]
fn m68_s1_timeline_starts_jump_skips_old_slide_0ms_autoplay() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s1-jump",
        "title": "Jump 0ms",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "aud_old",
                        "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                    }],
                    "triggers": [{
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": []
                }
            ]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(has(&fx, &slide_entered("s2")));
    assert!(!has(&fx, &media_effect("aud_old", MediaOp::Play)));
    assert!(!p.is_media_playing("aud_old"));
}

#[test]
fn m68_s1_resumed_slide_past_zero_does_not_replay_0ms_autoplay() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s1-resume",
        "title": "Resume 0ms",
        "variables": [{ "name": "starts", "value": 0.0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "revisit": "resume",
                    "objects": [
                        {
                            "id": "aud",
                            "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                            "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                        },
                        {
                            "id": "btn_next",
                            "kind": { "type": "button", "label": "Next" },
                            "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 30.0 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "timeline_starts" },
                            "action": { "action": "set_variable", "variable": "starts", "op": "add", "value": 1 }
                        },
                        {
                            "when": { "event": "click", "object": "btn_next" },
                            "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "btn_back",
                        "kind": { "type": "button", "label": "Back" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 30.0 }
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "btn_back" },
                        "action": { "action": "jump_to_slide", "target": { "id": "s1" } }
                    }]
                }
            ]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(has(&fx, &media_effect("aud", MediaOp::Play)));
    assert_eq!(p.variable("starts"), Some(&Value::Number(1.0)));

    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&Input::Click {
        object: "btn_next".into(),
    });
    let fx = p.handle(&Input::Click {
        object: "btn_back".into(),
    });
    assert!(has(&fx, &slide_entered("s1")));
    assert!(!has(&fx, &media_effect("aud", MediaOp::Play)));
    assert_eq!(p.variable("starts"), Some(&Value::Number(1.0)));
}

#[test]
fn m68_s2_tick_trigger_before_cue_shows_hidden_video() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s2-show",
        "title": "Show before cue",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "vid",
                    "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                    "timing": { "start_ms": 2000 },
                    "initial_state": "hidden"
                }],
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 1000 },
                    "action": { "action": "change_state", "object": "vid", "state": "normal" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");

    let mut p_long = Player::new(&c).expect("player");
    p_long.handle(&Input::Start);
    let fx_long = p_long.handle(&Input::Tick { ms: 3000 });
    assert!(has(&fx_long, &media_effect("vid", MediaOp::Play)));
    assert!(p_long.is_media_playing("vid"));

    let mut p_small = Player::new(&c).expect("player");
    p_small.handle(&Input::Start);
    let fx1 = p_small.handle(&Input::Tick { ms: 1500 });
    assert!(!has(&fx1, &media_effect("vid", MediaOp::Play)));
    let fx2 = p_small.handle(&Input::Tick { ms: 1500 });
    assert!(has(&fx2, &media_effect("vid", MediaOp::Play)));
    assert!(p_small.is_media_playing("vid"));
}

#[test]
fn m68_s2_tick_trigger_before_cue_hides_visible_audio() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s2-hide",
        "title": "Hide before cue",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "aud",
                    "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                    "timing": { "start_ms": 2000 }
                }],
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 1000 },
                    "action": { "action": "change_state", "object": "aud", "state": "hidden" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");

    let mut p_long = Player::new(&c).expect("player");
    p_long.handle(&Input::Start);
    let fx_long = p_long.handle(&Input::Tick { ms: 3000 });
    assert!(!has(&fx_long, &media_effect("aud", MediaOp::Play)));
    assert!(!p_long.is_media_playing("aud"));

    let mut p_small = Player::new(&c).expect("player");
    p_small.handle(&Input::Start);
    let fx1 = p_small.handle(&Input::Tick { ms: 1500 });
    assert!(!has(&fx1, &media_effect("aud", MediaOp::Play)));
    let fx2 = p_small.handle(&Input::Tick { ms: 1500 });
    assert!(!has(&fx2, &media_effect("aud", MediaOp::Play)));
    assert!(!p_small.is_media_playing("aud"));
}

#[test]
fn m68_s2_same_ms_trigger_runs_before_autoplay() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s2-same-ms",
        "title": "Same ms",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "vid",
                        "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                        "timing": { "start_ms": 2000 },
                        "initial_state": "hidden"
                    },
                    {
                        "id": "aud",
                        "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                        "timing": { "start_ms": 2000 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "timeline_reaches", "ms": 2000 },
                        "action": { "action": "change_state", "object": "vid", "state": "normal" }
                    },
                    {
                        "when": { "event": "timeline_reaches", "ms": 2000 },
                        "action": { "action": "change_state", "object": "aud", "state": "hidden" }
                    }
                ]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");

    for tick_ms in [2000, 3000] {
        let mut p = Player::new(&c).expect("player");
        p.handle(&Input::Start);
        let fx = p.handle(&Input::Tick { ms: tick_ms });
        assert!(has(&fx, &media_effect("vid", MediaOp::Play)));
        assert!(p.is_media_playing("vid"));
        assert!(!has(&fx, &media_effect("aud", MediaOp::Play)));
        assert!(!p.is_media_playing("aud"));
    }
}

#[test]
fn m68_s2_trigger_jump_stops_advance_walk() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s2-jump",
        "title": "Jump stops walk",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "vid_s1",
                        "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                        "timing": { "start_ms": 2000 }
                    }],
                    "triggers": [{
                        "when": { "event": "timeline_reaches", "ms": 1000 },
                        "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": []
                }
            ]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::Tick { ms: 3000 });
    assert!(has(&fx, &slide_entered("s2")));
    assert!(!has(&fx, &media_effect("vid_s1", MediaOp::Play)));
    assert!(!p.is_media_playing("vid_s1"));
    assert_eq!(p.state().base.ms, 0);
}

#[test]
fn m68_s2_trigger_pause_timeline_stops_later_autoplay() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s2-pause",
        "title": "Pause stops later autoplay",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "vid",
                        "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                        "timing": { "start_ms": 2000 }
                    },
                    {
                        "id": "btn_resume",
                        "kind": { "type": "button", "label": "Resume" },
                        "frame": { "x": 0.0, "y": 100.0, "w": 80.0, "h": 30.0 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "timeline_reaches", "ms": 1000 },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "click", "object": "btn_resume" },
                        "action": { "action": "resume_timeline" }
                    }
                ]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::Tick { ms: 3000 });
    assert_eq!(p.state().base.ms, 1000);
    assert!(p.state().base.paused);
    assert!(!has(&fx, &media_effect("vid", MediaOp::Play)));
    assert!(!p.is_media_playing("vid"));

    p.handle(&click("btn_resume"));
    let fx2 = p.handle(&Input::Tick { ms: 1500 });
    assert!(has(&fx2, &media_effect("vid", MediaOp::Play)));
    assert!(p.is_media_playing("vid"));
}

#[test]
fn m68_s2_long_tick_preserves_paused_at_cue_video() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s2-cue-pause",
        "title": "Preserves PausedAtCue",
        "variables": [{ "name": "hit", "value": 0.0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 6000,
                "objects": [
                    {
                        "id": "vid",
                        "kind": {
                            "type": "video",
                            "src": "v.mp4",
                            "autoplay": true,
                            "cues": [{ "id": "c1", "at_ms": 500, "name": "C1", "pause": true }]
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 }
                    },
                    {
                        "id": "aud",
                        "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                        "timing": { "start_ms": 2000 }
                    }
                ],
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 1000 },
                    "action": { "action": "set_variable", "variable": "hit", "op": "assign", "value": 1 }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 600.0,
        duration_ms: None,
        since_ms: None,
    });
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::PausedAtCue));

    let fx = p.handle(&Input::Tick { ms: 3000 });
    assert_eq!(p.variable("hit"), Some(&Value::Number(1.0)));
    assert!(has(&fx, &media_effect("aud", MediaOp::Play)));
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::PausedAtCue));
}

#[test]
fn m68_s2_lottie_autoplay_after_trigger_has_right_elapsed_clock() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s2-lottie",
        "title": "Lottie elapsed clock",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "lot",
                    "kind": { "type": "lottie", "src": "a.json", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                    "timing": { "start_ms": 2000 },
                    "initial_state": "hidden"
                }],
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 1000 },
                    "action": { "action": "change_state", "object": "lot", "state": "normal" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");

    let mut p_long = Player::new(&c).expect("player");
    p_long.handle(&Input::Start);
    p_long.handle(&Input::Tick { ms: 3000 });
    assert!(p_long.is_media_playing("lot"));
    assert_eq!(p_long.media_clock_ms("lot"), Some(1000));

    let mut p_small = Player::new(&c).expect("player");
    p_small.handle(&Input::Start);
    p_small.handle(&Input::Tick { ms: 1500 });
    assert_eq!(p_small.media_clock_ms("lot"), None);
    p_small.handle(&Input::Tick { ms: 1500 });
    assert!(p_small.is_media_playing("lot"));
    assert_eq!(p_small.media_clock_ms("lot"), Some(1000));
}

#[test]
fn m68_s2_seek_preserves_pause_timeline_trigger_before_autoplay() {
    let base_json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s2-seek-pause-base",
        "title": "Seek preserves base pause",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "vid",
                    "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                    "timing": { "start_ms": 2000 }
                }],
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 1000 },
                    "action": { "action": "pause_timeline" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&base_json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerSeek { ms: 3000 });
    assert_eq!(p.state().base.ms, 3000);
    assert!(p.state().base.paused);
    assert_eq!(
        p.media_state("vid"),
        Some(MediaPlaybackState::PausedByTimeline)
    );

    let layer_json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s2-seek-pause-layer",
        "title": "Seek preserves layer pause",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "show_layer", "layer": "l1" }
                }],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "duration_ms": 5000,
                    "allow_seek": "yes",
                    "objects": [{
                        "id": "lvid",
                        "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                        "timing": { "start_ms": 2000 }
                    }],
                    "triggers": [{
                        "when": { "event": "timeline_reaches", "ms": 1000, "layer": "l1" },
                        "action": { "action": "pause_timeline" }
                    }]
                }]
            }]
        }]
    })
    .to_string();
    let c_layer = Course::from_json(&layer_json).expect("valid course");
    let mut p_layer = Player::new(&c_layer).expect("player");
    p_layer.handle(&Input::Start);
    p_layer.handle(&Input::PlayerSeek { ms: 3000 });
    let lc = p_layer.state().layer_clocks.get("l1").copied();
    assert_eq!(lc.map(|c| c.ms), Some(3000));
    assert_eq!(lc.map(|c| c.paused), Some(true));
}

#[test]
fn m68_s2_pause_at_timeline_duration_still_fires_timeline_ends() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s2-pause-at-end",
        "title": "Pause at duration fires TimelineEnds",
        "variables": [{ "name": "done", "value": 0.0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 2000,
                "objects": [{
                    "id": "vid",
                    "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                    "timing": { "start_ms": 2000 }
                }],
                "triggers": [
                    {
                        "when": { "event": "timeline_reaches", "ms": 2000 },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "timeline_ends" },
                        "action": { "action": "set_variable", "variable": "done", "op": "assign", "value": 1 }
                    }
                ]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 2000 });
    assert_eq!(p.state().base.ms, 2000);
    assert!(p.state().base.ended);
    assert!(p.state().base.paused);
    assert_eq!(p.variable("done"), Some(&Value::Number(1.0)));
}

#[test]
fn m68_s3_forward_seek_trigger_before_cue_shows_hidden_video() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s3-seek-show",
        "title": "Seek show before cue",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "vid",
                    "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                    "timing": { "start_ms": 2000 },
                    "initial_state": "hidden"
                }],
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 1000 },
                    "action": { "action": "change_state", "object": "vid", "state": "normal" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");

    let mut p_seek = Player::new(&c).expect("player");
    p_seek.handle(&Input::Start);
    let fx_seek = p_seek.handle(&Input::PlayerSeek { ms: 3000 });
    let play_pos = fx_seek
        .iter()
        .position(|e| e == &media_effect("vid", MediaOp::Play))
        .expect("Play emitted");
    let seek_pos = fx_seek
        .iter()
        .position(|e| e == &seek_effect("vid", 1000))
        .expect("MediaSeek emitted");
    assert!(play_pos < seek_pos);
    assert!(p_seek.is_media_playing("vid"));

    let mut p_long = Player::new(&c).expect("player");
    p_long.handle(&Input::Start);
    let fx_long = p_long.handle(&Input::Tick { ms: 3000 });
    assert!(has(&fx_long, &media_effect("vid", MediaOp::Play)));
    assert!(p_long.is_media_playing("vid"));

    let mut p_small = Player::new(&c).expect("player");
    p_small.handle(&Input::Start);
    p_small.handle(&Input::Tick { ms: 1500 });
    let fx2 = p_small.handle(&Input::Tick { ms: 1500 });
    assert!(has(&fx2, &media_effect("vid", MediaOp::Play)));
    assert!(p_small.is_media_playing("vid"));
}

#[test]
fn m68_s3_forward_seek_trigger_before_cue_hides_visible_audio() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s3-seek-hide",
        "title": "Seek hide before cue",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "aud",
                    "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                    "timing": { "start_ms": 2000 }
                }],
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 1000 },
                    "action": { "action": "change_state", "object": "aud", "state": "hidden" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::PlayerSeek { ms: 3000 });
    assert!(!has(&fx, &media_effect("aud", MediaOp::Play)));
    assert!(
        !fx.iter()
            .any(|e| matches!(e, Effect::MediaSeek { object, .. } if object == "aud"))
    );
    assert!(!p.is_media_playing("aud"));
}

#[test]
fn m68_s3_forward_seek_trigger_after_cue_showing_hidden_video_does_not_start_it() {
    let json_1000 = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s3-after-cue",
        "title": "Show after cue",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "vid",
                    "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                    "timing": { "start_ms": 1000 },
                    "initial_state": "hidden"
                }],
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 2000 },
                    "action": { "action": "change_state", "object": "vid", "state": "normal" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json_1000).expect("valid course");

    let mut p_seek = Player::new(&c).expect("player");
    p_seek.handle(&Input::Start);
    let fx_seek = p_seek.handle(&Input::PlayerSeek { ms: 3000 });
    assert!(!has(&fx_seek, &media_effect("vid", MediaOp::Play)));
    assert!(
        !fx_seek
            .iter()
            .any(|e| matches!(e, Effect::MediaSeek { object, .. } if object == "vid"))
    );
    assert!(!p_seek.is_media_playing("vid"));

    let mut p_long = Player::new(&c).expect("player");
    p_long.handle(&Input::Start);
    let fx_long = p_long.handle(&Input::Tick { ms: 3000 });
    assert!(!has(&fx_long, &media_effect("vid", MediaOp::Play)));
    assert!(!p_long.is_media_playing("vid"));

    let mut p_small = Player::new(&c).expect("player");
    p_small.handle(&Input::Start);
    let fx1 = p_small.handle(&Input::Tick { ms: 1500 });
    let fx2 = p_small.handle(&Input::Tick { ms: 1500 });
    assert!(!has(&fx1, &media_effect("vid", MediaOp::Play)));
    assert!(!has(&fx2, &media_effect("vid", MediaOp::Play)));
    assert!(!p_small.is_media_playing("vid"));

    // Also check start_ms == 0: hidden at 0 ms, shown at 1000 ms.
    let json_0 = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s3-after-cue-0",
        "title": "Show after 0ms cue",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "vid",
                    "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                    "initial_state": "hidden"
                }],
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 1000 },
                    "action": { "action": "change_state", "object": "vid", "state": "normal" }
                }]
            }]
        }]
    })
    .to_string();
    let c0 = Course::from_json(&json_0).expect("valid course");
    let mut p0 = Player::new(&c0).expect("player");
    p0.handle(&Input::Start);
    let fx0 = p0.handle(&Input::PlayerSeek { ms: 2000 });
    assert!(!has(&fx0, &media_effect("vid", MediaOp::Play)));
    assert!(
        !fx0.iter()
            .any(|e| matches!(e, Effect::MediaSeek { object, .. } if object == "vid"))
    );
    assert!(!p0.is_media_playing("vid"));
}

#[test]
fn m68_s3_forward_seek_same_ms_trigger_runs_before_autoplay() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s3-same-ms",
        "title": "Seek same ms",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "vid",
                        "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                        "timing": { "start_ms": 2000 },
                        "initial_state": "hidden"
                    },
                    {
                        "id": "aud",
                        "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                        "timing": { "start_ms": 2000 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "timeline_reaches", "ms": 2000 },
                        "action": { "action": "change_state", "object": "vid", "state": "normal" }
                    },
                    {
                        "when": { "event": "timeline_reaches", "ms": 2000 },
                        "action": { "action": "change_state", "object": "aud", "state": "hidden" }
                    }
                ]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::PlayerSeek { ms: 3000 });
    assert!(has(&fx, &media_effect("vid", MediaOp::Play)));
    assert!(has(&fx, &seek_effect("vid", 1000)));
    assert!(p.is_media_playing("vid"));
    assert!(!has(&fx, &media_effect("aud", MediaOp::Play)));
    assert!(!p.is_media_playing("aud"));
}

#[test]
fn m68_s3_forward_seek_jump_stops_old_slide_autoplay() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s3-seek-jump",
        "title": "Seek jump stops old slide autoplay",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "vid_s1",
                        "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                        "timing": { "start_ms": 2000 }
                    }],
                    "triggers": [{
                        "when": { "event": "timeline_reaches", "ms": 1000 },
                        "action": { "action": "jump_to_slide", "target": { "id": "s2" } }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": []
                }
            ]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::PlayerSeek { ms: 3000 });
    assert!(has(&fx, &slide_entered("s2")));
    assert_eq!(p.state().base.ms, 0);
    assert!(!has(&fx, &media_effect("vid_s1", MediaOp::Play)));
    assert!(
        !fx.iter()
            .any(|e| matches!(e, Effect::MediaSeek { object, .. } if object == "vid_s1"))
    );
    assert!(!p.is_media_playing("vid_s1"));
}

#[test]
fn m68_s3_forward_seek_on_seekable_layer_matches_ticks() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s3-seek-layer",
        "title": "Seek on seekable layer",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "triggers": [{
                    "when": { "event": "timeline_starts" },
                    "action": { "action": "show_layer", "layer": "l1" }
                }],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "duration_ms": 5000,
                    "allow_seek": "yes",
                    "objects": [
                        {
                            "id": "lvid",
                            "kind": { "type": "video", "src": "v.mp4", "autoplay": true },
                            "frame": { "x": 0.0, "y": 0.0, "w": 160.0, "h": 90.0 },
                            "timing": { "start_ms": 2000 },
                            "initial_state": "hidden"
                        },
                        {
                            "id": "laud",
                            "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                            "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 2000 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "timeline_reaches", "ms": 1000, "layer": "l1" },
                            "action": { "action": "change_state", "object": "lvid", "state": "normal" }
                        },
                        {
                            "when": { "event": "timeline_reaches", "ms": 1000, "layer": "l1" },
                            "action": { "action": "change_state", "object": "laud", "state": "hidden" }
                        }
                    ]
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::PlayerSeek { ms: 3000 });
    assert!(has(&fx, &media_effect("lvid", MediaOp::Play)));
    assert!(has(&fx, &seek_effect("lvid", 1000)));
    assert!(p.is_media_playing("lvid"));
    assert!(!has(&fx, &media_effect("laud", MediaOp::Play)));
    assert!(!p.is_media_playing("laud"));
}

#[test]
fn m68_s3_forward_seek_lottie_has_right_clock_and_hidden_stays_none() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s3-seek-lottie",
        "title": "Seek Lottie clock",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "lot_show",
                        "kind": { "type": "lottie", "src": "a.json", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                        "timing": { "start_ms": 2000 },
                        "initial_state": "hidden"
                    },
                    {
                        "id": "lot_hide",
                        "kind": { "type": "lottie", "src": "b.json", "autoplay": true },
                        "frame": { "x": 60.0, "y": 0.0, "w": 48.0, "h": 48.0 },
                        "timing": { "start_ms": 2000 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "timeline_reaches", "ms": 1000 },
                        "action": { "action": "change_state", "object": "lot_show", "state": "normal" }
                    },
                    {
                        "when": { "event": "timeline_reaches", "ms": 1000 },
                        "action": { "action": "change_state", "object": "lot_hide", "state": "hidden" }
                    }
                ]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerSeek { ms: 3000 });
    assert_eq!(p.media_clock_ms("lot_show"), Some(1000));
    assert!(p.is_media_playing("lot_show"));
    assert_eq!(p.media_clock_ms("lot_hide"), None);
    assert!(!p.is_media_playing("lot_hide"));
}

#[test]
fn m68_s3_state_change_to_hidden_never_stops_already_playing_media() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m68-s3-hide-playing",
        "title": "Hide does not stop playing",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "aud",
                    "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 }
                }],
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 1000 },
                    "action": { "action": "change_state", "object": "aud", "state": "hidden" }
                }]
            }]
        }]
    })
    .to_string();
    let c = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&c).expect("player");
    let fx_start = p.handle(&Input::Start);
    assert!(has(&fx_start, &media_effect("aud", MediaOp::Play)));
    assert!(p.is_media_playing("aud"));

    let fx_tick = p.handle(&Input::Tick { ms: 1500 });
    assert_eq!(p.object_state("aud"), Some("hidden"));
    assert!(p.is_media_playing("aud"));
    assert!(!has(&fx_tick, &media_effect("aud", MediaOp::Stop)));
    assert!(!has(&fx_tick, &media_effect("aud", MediaOp::Pause)));
}

#[test]
fn m74_s2_entering_next_slide_resets_seek_info_playing_and_paused() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m74-s2-seek-reset",
        "title": "Seek reset on next slide",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "next_btn",
                        "kind": { "type": "button", "label": "Next" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 40.0 }
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "next_btn" },
                        "action": { "action": "jump_to_slide", "target": "next" }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 8000,
                    "objects": []
                }
            ]
        }]
    })
    .to_string();
    let course = Course::from_json(&json).expect("valid course");

    for paused in [false, true] {
        // (a) Input::Next
        let mut p = Player::new(&course).expect("player");
        p.handle(&Input::Start);
        p.handle(&Input::Tick { ms: 2500 });
        assert_eq!(p.seek_info().elapsed_ms, 2500);
        if paused {
            p.handle(&Input::PlayerPause);
            assert!(p.seek_info().paused);
        }
        p.handle(&Input::Next);
        assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
        assert_eq!(p.seek_info().elapsed_ms, 0);
        assert_eq!(p.seek_info().duration_ms, 8000);
        assert!(!p.seek_info().paused);

        // (b) Next button Input::Click -> JumpToSlide { target: Next }
        let mut p = Player::new(&course).expect("player");
        p.handle(&Input::Start);
        p.handle(&Input::Tick { ms: 2500 });
        if paused {
            p.handle(&Input::PlayerPause);
        }
        p.handle(&Input::Click {
            object: "next_btn".into(),
        });
        assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
        assert_eq!(p.seek_info().elapsed_ms, 0);
        assert_eq!(p.seek_info().duration_ms, 8000);
        assert!(!p.seek_info().paused);

        // (c) Menu Input::GoTo
        let mut p = Player::new(&course).expect("player");
        p.handle(&Input::Start);
        p.handle(&Input::Tick { ms: 2500 });
        if paused {
            p.handle(&Input::PlayerPause);
        }
        p.handle(&Input::GoTo { slide: "s2".into() });
        assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
        assert_eq!(p.seek_info().elapsed_ms, 0);
        assert_eq!(p.seek_info().duration_ms, 8000);
        assert!(!p.seek_info().paused);
    }
}

#[test]
fn m74_s2_revisit_resume_keeps_saved_position_and_reset_starts_at_zero() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m74-s2-revisit-modes",
        "title": "Revisit modes",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s_resume",
                    "title": "Resume Slide",
                    "duration_ms": 6000,
                    "revisit": "resume",
                    "objects": []
                },
                {
                    "id": "s_reset",
                    "title": "Reset Slide",
                    "duration_ms": 7000,
                    "revisit": "reset",
                    "objects": []
                },
                {
                    "id": "s_auto",
                    "title": "Auto Slide",
                    "duration_ms": 8000,
                    "revisit": "auto",
                    "objects": []
                }
            ]
        }]
    })
    .to_string();
    let course = Course::from_json(&json).expect("valid course");
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 2400 });
    assert_eq!(p.seek_info().elapsed_ms, 2400);

    // Advance to s_reset, play to 3100 ms.
    p.handle(&Input::Next);
    assert_eq!(p.seek_info().elapsed_ms, 0);
    p.handle(&Input::Tick { ms: 3100 });
    assert_eq!(p.seek_info().elapsed_ms, 3100);

    // Advance to s_auto, play to 1500 ms.
    p.handle(&Input::Next);
    assert_eq!(p.seek_info().elapsed_ms, 0);
    p.handle(&Input::Tick { ms: 1500 });
    assert_eq!(p.seek_info().elapsed_ms, 1500);

    // Revisit s_resume: saved position (2400 ms) is restored.
    p.handle(&Input::GoTo {
        slide: "s_resume".into(),
    });
    assert_eq!(p.seek_info().elapsed_ms, 2400);

    // Revisit s_reset and s_auto: both start at 0.
    p.handle(&Input::GoTo {
        slide: "s_reset".into(),
    });
    assert_eq!(p.seek_info().elapsed_ms, 0);

    p.handle(&Input::GoTo {
        slide: "s_auto".into(),
    });
    assert_eq!(p.seek_info().elapsed_ms, 0);
}

#[test]
fn m76_s4_toggle_media_from_stopped_playing_and_paused() {
    let c: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "toggle-media",
        "title": "Toggle media",
        "scenes": [{
            "id": "sc",
            "title": "S",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "objects": [
                    {
                        "id": "vid",
                        "name": "Video",
                        "kind": {
                            "type": "video",
                            "src": "v.mp4",
                            "autoplay": false,
                            "trim": { "start_ms": 3000, "end_ms": 9000 }
                        },
                        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                    },
                    {
                        "id": "btn",
                        "name": "Toggle",
                        "kind": { "type": "button", "label": "Toggle" },
                        "frame": { "x": 0.0, "y": 200.0, "w": 120.0, "h": 40.0 }
                    }
                ],
                "triggers": [{
                    "when": { "event": "click", "object": "btn" },
                    "action": { "action": "toggle_media", "object": "vid" }
                }]
            }]
        }]
    }))
    .expect("course");

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // Stopped -> Play (with MediaSeek to trim.start_ms).
    let fx = p.handle(&click("btn"));
    assert!(has(&fx, &media_effect("vid", MediaOp::Play)), "{fx:?}");
    assert!(has(&fx, &seek_effect("vid", 3000)), "{fx:?}");
    assert!(p.is_media_playing("vid"));

    // Playing -> Pause.
    let fx = p.handle(&click("btn"));
    assert!(has(&fx, &media_effect("vid", MediaOp::Pause)), "{fx:?}");
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::Paused));

    // Paused -> Play.
    let fx = p.handle(&click("btn"));
    assert!(has(&fx, &media_effect("vid", MediaOp::Play)), "{fx:?}");
    assert!(p.is_media_playing("vid"));
}

#[test]
fn m76_s4_toggle_media_resumes_held_cue() {
    let mut c = pause_cue_course(false);
    c.scenes[0].slides[0]
        .triggers
        .push(coursecraft_course::Trigger {
            when: coursecraft_course::Event::Click {
                object: "play".into(),
            },
            action: Action::ToggleMedia {
                object: "vid".into(),
            },
            condition: None,
            disabled: false,
        });
    // Remove the original play_media trigger on "play" so only toggle_media runs.
    c.scenes[0].slides[0].triggers.retain(|t| {
        !matches!(
            (&t.when, &t.action),
            (
                coursecraft_course::Event::Click { object: w },
                Action::PlayMedia { .. }
            ) if w == "play"
        )
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    let fx = p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 1500.0,
        duration_ms: None,
        since_ms: None,
    });
    assert_eq!(cue_effects(&fx), vec!["c1".to_owned()]);
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::PausedAtCue));

    let fx = p.handle(&click("play"));
    assert!(has(&fx, &seek_effect("vid", 1000)), "{fx:?}");
    assert!(has(&fx, &media_effect("vid", MediaOp::Play)), "{fx:?}");
    assert!(cue_effects(&fx).is_empty(), "held cue must not re-fire");
    assert!(p.is_media_playing("vid"));

    // Subsequent MediaTime reports past the held cue must not re-fire c1,
    // while later cues (c2 @ 2000ms) still fire normally.
    let fx = p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 1500.0,
        duration_ms: None,
        since_ms: None,
    });
    assert!(
        cue_effects(&fx).is_empty(),
        "held cue c1 must not re-fire after resume: {fx:?}"
    );
    assert!(p.is_media_playing("vid"));

    let fx = p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 2500.0,
        duration_ms: None,
        since_ms: None,
    });
    assert_eq!(cue_effects(&fx), vec!["c2".to_owned()]);
}

#[test]
fn m76_s4_toggle_media_background_audio_and_invalid_target() {
    let c_bg: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "bg-toggle",
        "title": "BG toggle",
        "background_audio": { "src": "bg.mp3", "volume": 0.5, "loop": true },
        "scenes": [{
            "id": "sc",
            "title": "S",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "objects": [{
                    "id": "btn",
                    "name": "Toggle BG",
                    "kind": { "type": "button", "label": "Toggle" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 40.0 }
                }],
                "triggers": [{
                    "when": { "event": "click", "object": "btn" },
                    "action": { "action": "toggle_media", "object": "Course.BackgroundAudio" }
                }]
            }]
        }]
    }))
    .expect("bg course");

    let mut p = Player::new(&c_bg).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(has(
        &fx,
        &media_effect("Course.BackgroundAudio", MediaOp::Play)
    ));

    let fx = p.handle(&click("btn"));
    assert!(has(
        &fx,
        &media_effect("Course.BackgroundAudio", MediaOp::Pause)
    ));

    let fx = p.handle(&click("btn"));
    assert!(has(
        &fx,
        &media_effect("Course.BackgroundAudio", MediaOp::Play)
    ));

    // Invalid (non-media) target emits Effect::Warning and no Effect::Media.
    let c_bad: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "invalid-toggle",
        "title": "Invalid toggle",
        "scenes": [{
            "id": "sc",
            "title": "S",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "objects": [{
                    "id": "btn",
                    "name": "Bad",
                    "kind": { "type": "button", "label": "Bad" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 120.0, "h": 40.0 }
                }],
                "triggers": [{
                    "when": { "event": "click", "object": "btn" },
                    "action": { "action": "toggle_media", "object": "btn" }
                }]
            }]
        }]
    }))
    .expect("bad course");

    let mut p_bad = Player::new_unvalidated(&c_bad);
    p_bad.handle(&Input::Start);
    let fx = p_bad.handle(&click("btn"));
    assert!(
        fx.iter().any(|e| matches!(e, Effect::Warning { .. })),
        "expected Warning effect, got {fx:?}"
    );
    assert!(
        !fx.iter().any(|e| matches!(e, Effect::Media { .. })),
        "must not emit Media effect for non-media target, got {fx:?}"
    );

    // Course.BackgroundAudio on a course with no background_audio also warns without emitting Media.
    let mut c_no_bg = c_bad;
    c_no_bg.scenes[0].slides[0].triggers[0].action = Action::ToggleMedia {
        object: coursecraft_course::BACKGROUND_AUDIO_ID.into(),
    };
    let mut p_no_bg = Player::new_unvalidated(&c_no_bg);
    p_no_bg.handle(&Input::Start);
    let fx = p_no_bg.handle(&click("btn"));
    assert!(
        fx.iter().any(|e| matches!(e, Effect::Warning { .. })),
        "expected Warning effect for unset background audio, got {fx:?}"
    );
    assert!(
        !fx.iter().any(|e| matches!(e, Effect::Media { .. })),
        "must not emit Media effect when background audio is unset, got {fx:?}"
    );
}

#[test]
#[ignore = "m90 benchmark: run in release"]
fn m90_t1_bench_intersection_50_objects() {
    let mut objects = Vec::with_capacity(50);
    for i in 0..50usize {
        let col = (i % 10) as f32;
        let row = (i / 10) as f32;
        let x = 40.0 + col * 115.0;
        let y = 40.0 + row * 120.0;
        let mut obj = serde_json::json!({
            "id": format!("obj-{i}"),
            "name": format!("Object {i}"),
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
            "frame": { "x": x, "y": y, "w": 80.0, "h": 80.0 },
            "timing": { "start_ms": 0 }
        });
        if i == 0 {
            obj["motion_paths"] = serde_json::json!([{
                "id": "mp-0",
                "points": [{ "x": 0.0, "y": 0.0 }, { "x": 1000.0, "y": 0.0 }],
                "duration_ms": 32000,
                "start_ms": 0
            }]);
        }
        objects.push(obj);
    }

    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m90-bench-intersect",
            "title": "M90 Intersection Bench",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [{ "name": "hits", "value": 0 }],
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "50 Objects",
                    "duration_ms": 40000,
                    "objects": objects,
                    "triggers": [
                        {
                            "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 },
                            "when": { "event": "objects_intersect", "a": "obj-0", "b": "obj-1" }
                        },
                        {
                            "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 },
                            "when": { "event": "objects_intersect", "a": "obj-2", "b": "obj-3" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid 50-object course");

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);

    const TICKS: usize = 2000;
    let started = std::time::Instant::now();
    for _ in 0..TICKS {
        let _ = player.handle(&Input::Tick { ms: 16 });
    }
    let elapsed = started.elapsed();
    let ms = elapsed.as_secs_f64() * 1000.0;
    let ticks_per_sec = (TICKS as f64) / elapsed.as_secs_f64().max(1e-9);
    assert_eq!(player.variable("hits"), Some(&Value::Number(1.0)));
    println!("m90-bench intersection_50_objects: {ms:.2} ms ({ticks_per_sec:.0} ticks/s)");
}

#[test]
fn m90_t2_intersection_50_objects_matches_events_and_order() {
    let mut objects = Vec::with_capacity(50);
    // obj-0 and obj-1 overlap at start; obj-0 moves away over 200 ms.
    objects.push(serde_json::json!({
        "id": "obj-0",
        "name": "Mover",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
        "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
        "timing": { "start_ms": 0 },
        "motion_paths": [{
            "id": "mp-0",
            "points": [{ "x": 0.0, "y": 0.0 }, { "x": 200.0, "y": 0.0 }],
            "duration_ms": 100,
            "start_ms": 100
        }]
    }));
    objects.push(serde_json::json!({
        "id": "obj-1",
        "name": "Target 1",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
        "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
        "timing": { "start_ms": 0 }
    }));
    objects.push(serde_json::json!({
        "id": "obj-2",
        "name": "Target 2",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
        "frame": { "x": 500.0, "y": 100.0, "w": 80.0, "h": 80.0 },
        "timing": { "start_ms": 0 }
    }));
    // 47 overlapping unwatched objects at (10, 10).
    for i in 3..50usize {
        objects.push(serde_json::json!({
            "id": format!("obj-{i}"),
            "name": format!("Unwatched {i}"),
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#999999" },
            "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 80.0 },
            "timing": { "start_ms": 0 }
        }));
    }

    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m90-t2-intersect",
            "title": "M90 T2 Intersection",
            "slide_size": { "w": 1280, "h": 720 },
            "variables": [
                { "name": "hits_01", "value": 0 },
                { "name": "stops_01", "value": 0 },
                { "name": "hits_2l", "value": 0 },
                { "name": "stops_2l", "value": 0 }
            ],
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "50 Objects",
                    "duration_ms": 2000,
                    "objects": objects,
                    "layers": [{
                        "id": "lyr1",
                        "name": "Overlay",
                        "objects": [{
                            "id": "layer-obj",
                            "name": "Layer Obj",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#10B981" },
                            "frame": { "x": 500.0, "y": 100.0, "w": 80.0, "h": 80.0 },
                            "timing": { "start_ms": 0 }
                        }],
                        "triggers": []
                    }],
                    "triggers": [
                        {
                            "when": { "event": "objects_intersect", "a": "obj-1", "b": "obj-0" },
                            "action": { "action": "set_variable", "variable": "hits_01", "op": "add", "value": 1 }
                        },
                        {
                            "when": { "event": "objects_stop_intersecting", "a": "obj-0", "b": "obj-1" },
                            "action": { "action": "set_variable", "variable": "stops_01", "op": "add", "value": 1 }
                        },
                        {
                            "when": { "event": "objects_intersect", "a": "obj-2", "b": "layer-obj" },
                            "action": { "action": "set_variable", "variable": "hits_2l", "op": "add", "value": 1 }
                        },
                        {
                            "when": { "event": "objects_stop_intersecting", "a": "layer-obj", "b": "obj-2" },
                            "action": { "action": "set_variable", "variable": "stops_2l", "op": "add", "value": 1 }
                        },
                        {
                            "when": { "event": "timeline_reaches", "ms": 50 },
                            "action": { "action": "show_layer", "layer": "lyr1" }
                        },
                        {
                            "when": { "event": "timeline_reaches", "ms": 150 },
                            "action": { "action": "hide_layer", "layer": "lyr1" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    // At t=0, only ("obj-0", "obj-1") intersects; the 47 unwatched overlapping objects are ignored.
    assert_eq!(
        player
            .state()
            .intersecting_pairs
            .iter()
            .cloned()
            .collect::<Vec<_>>(),
        vec![("obj-0".to_string(), "obj-1".to_string())]
    );
    assert_eq!(player.variable("hits_01"), Some(&Value::Number(1.0)));
    assert_eq!(player.variable("hits_2l"), Some(&Value::Number(0.0)));

    // Tick past 50 ms so lyr1 shows and ("layer-obj", "obj-2") intersects.
    for _ in 0..4 {
        player.handle(&Input::Tick { ms: 16 });
    }
    assert!(
        player
            .state()
            .intersecting_pairs
            .contains(&("layer-obj".to_string(), "obj-2".to_string()))
    );
    assert_eq!(player.variable("hits_01"), Some(&Value::Number(1.0)));
    assert_eq!(player.variable("hits_2l"), Some(&Value::Number(1.0)));
    assert_eq!(player.variable("stops_2l"), Some(&Value::Number(0.0)));
    assert_eq!(player.variable("stops_01"), Some(&Value::Number(0.0)));

    // Tick past 200 ms so lyr1 hides and obj-0 separates from obj-1.
    for _ in 0..10 {
        player.handle(&Input::Tick { ms: 16 });
    }
    assert!(player.state().intersecting_pairs.is_empty());
    assert_eq!(player.variable("stops_2l"), Some(&Value::Number(1.0)));
    assert_eq!(player.variable("stops_01"), Some(&Value::Number(1.0)));
}

#[test]
fn m90_t2_wake_cadence_web_video_captions_and_lottie() {
    let mut c = Course::from_json(
        r#"{
          "schema_version": 1,
          "id": "m90-wake-cadence",
          "title": "Wake Cadence",
          "slide_size": { "w": 960, "h": 540 },
          "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
              "id": "s1",
              "title": "Slide 1",
              "duration_ms": 10000,
              "objects": [
                {
                  "id": "aud-cc",
                  "kind": { "type": "audio", "src": "voice.mp3", "autoplay": false, "captions": "voice.vtt" },
                  "frame": { "x": 10.0, "y": 10.0, "w": 48.0, "h": 48.0 }
                },
                {
                  "id": "vid1",
                  "kind": { "type": "video", "src": "clip.mp4", "autoplay": false },
                  "frame": { "x": 80.0, "y": 10.0, "w": 200.0, "h": 120.0 }
                },
                {
                  "id": "lot1",
                  "kind": { "type": "lottie", "src": "anim.json", "autoplay": false },
                  "frame": { "x": 300.0, "y": 10.0, "w": 120.0, "h": 120.0 }
                }
              ],
              "triggers": [
                {
                  "when": { "event": "click", "object": "aud-cc" },
                  "action": { "action": "play_media", "object": "aud-cc" }
                },
                {
                  "when": { "event": "click", "object": "vid1" },
                  "action": { "action": "play_media", "object": "vid1" }
                },
                {
                  "when": { "event": "click", "object": "lot1" },
                  "action": { "action": "play_media", "object": "lot1" }
                }
              ]
            }]
          }]
        }"#,
    )
    .expect("valid course");
    c.player.show_seekbar = false;

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 10_000 });
    assert_eq!(p.next_wake_ms(), None);

    // Web video wakes at 100-250 ms; desktop preview still wakes immediately (0 ms).
    p.handle(&click("vid1"));
    let web_opts = crate::WakeOptions {
        video_painted_on_canvas: false,
        captions_on: true,
        lottie_handles_own_wake: true,
    };
    let desktop_opts = crate::WakeOptions {
        video_painted_on_canvas: true,
        captions_on: true,
        lottie_handles_own_wake: true,
    };
    let web_wake = p.next_wake_ms_with(web_opts).expect("web video wake");
    assert!((100..=250).contains(&web_wake), "got {web_wake}");
    assert_eq!(p.next_wake_ms_with(desktop_opts), Some(0));
    p.handle(&Input::MediaEnded {
        object: "vid1".into(),
        since_ms: None,
        duration_ms: None,
    });

    // Captioned audio: when MediaDriver handles captions, logic does not wake at 0.
    p.handle(&click("aud-cc"));
    assert_eq!(p.next_wake_ms_with(web_opts), Some(150));
    assert_eq!(p.next_wake_ms(), Some(0));
    p.handle(&Input::MediaEnded {
        object: "aud-cc".into(),
        since_ms: None,
        duration_ms: None,
    });

    // Lottie: when MediaCache handles its own wake, logic does not wake at 0.
    p.handle(&click("lot1"));
    assert_eq!(p.next_wake_ms_with(web_opts), Some(150));
    assert_eq!(p.next_wake_ms(), Some(0));
    p.handle(&Input::MediaEnded {
        object: "lot1".into(),
        since_ms: None,
        duration_ms: None,
    });
    assert_eq!(p.next_wake_ms_with(web_opts), None);
}

#[test]
fn m93_t4_object_current_bounds_uses_state_frame_plus_motion_offset() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-m93-t4",
        "title": "M93 T4",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": { "accent": "#2E6F9E", "text": "#111111", "background": "#FFFFFF", "font": "Inter" },
        "scenes": [{
            "id": "sc",
            "title": "S",
            "slides": [{
                "id": "s1",
                "title": "One",
                "objects": [{
                    "id": "box",
                    "name": "Box",
                    "frame": { "x": 100, "y": 100, "w": 120, "h": 60 },
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#2E6F9E" },
                    "states": [{
                        "name": "wide",
                        "frame": { "x": 200, "y": 150, "w": 300, "h": 90 }
                    }],
                    "motion_paths": [{
                        "id": "mp1",
                        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 50.0, "y": 25.0 }],
                        "duration_ms": 100,
                        "easing": "linear",
                        "relative": true
                    }]
                }],
                "triggers": [
                    {
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "change_state", "object": "box", "state": "wide" }
                    },
                    {
                        "when": { "event": "timeline_starts" },
                        "action": { "action": "move_on_path", "object": "box", "path": "mp1" }
                    }
                ]
            }]
        }]
    }))
    .expect("valid course");

    let mut p = Player::new(&course).expect("valid player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 100 });

    let bounds = p.object_current_bounds("box").expect("box bounds");
    assert!((bounds.x - 250.0).abs() < 0.01, "x={}", bounds.x);
    assert!((bounds.y - 175.0).abs() < 0.01, "y={}", bounds.y);
    assert!((bounds.w - 300.0).abs() < 0.01, "w={}", bounds.w);
    assert!((bounds.h - 90.0).abs() < 0.01, "h={}", bounds.h);
}

#[test]
fn m93_t4_pre_start_bounds_and_scroll_panel_clamp_use_state_frame() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "c-m93-t4-prestart",
        "title": "M93 T4 Pre-start & Scroll",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": { "accent": "#2E6F9E", "text": "#111111", "background": "#FFFFFF", "font": "Inter" },
        "scenes": [{
            "id": "sc",
            "title": "S",
            "slides": [{
                "id": "s1",
                "title": "One",
                "objects": [
                    {
                        "id": "box",
                        "name": "Box",
                        "frame": { "x": 100, "y": 100, "w": 120, "h": 60 },
                        "initial_state": "moved",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2E6F9E" },
                        "states": [{
                            "name": "moved",
                            "frame": { "x": 350, "y": 240, "w": 200, "h": 80 }
                        }]
                    },
                    {
                        "id": "panel",
                        "name": "Panel",
                        "frame": { "x": 40, "y": 40, "w": 300, "h": 200 },
                        "initial_state": "tall",
                        "kind": { "type": "scroll_panel", "content_height": 600.0 },
                        "states": [{
                            "name": "tall",
                            "frame": { "x": 40, "y": 40, "w": 300, "h": 450 }
                        }]
                    }
                ]
            }]
        }]
    }))
    .expect("valid course");

    let mut p = Player::new(&course).expect("valid player");
    // Before Input::Start, object_current_bounds must already resolve initial_state frame.
    let pre_bounds = p.object_current_bounds("box").expect("pre-start bounds");
    assert!((pre_bounds.x - 350.0).abs() < 0.01, "x={}", pre_bounds.x);
    assert!((pre_bounds.y - 240.0).abs() < 0.01, "y={}", pre_bounds.y);
    assert!((pre_bounds.w - 200.0).abs() < 0.01, "w={}", pre_bounds.w);
    assert!((pre_bounds.h - 80.0).abs() < 0.01, "h={}", pre_bounds.h);

    p.handle(&Input::Start);
    // ScrollPanel is in "tall" state (h=450, content_height=600 -> max offset 150, not 400).
    p.handle(&Input::PanelScrolled {
        object: "panel".into(),
        offset: 500.0,
    });
    assert!(
        (p.panel_offset("panel") - 150.0).abs() < 0.01,
        "offset={}",
        p.panel_offset("panel")
    );
}

#[test]
fn m100_s15a_answer_required_lifecycle_and_zero_attempts() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m100-s15a-req",
        "title": "Answer Required",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "MC",
                    "objects": [
                        {
                            "id": "restart_btn",
                            "name": "Restart",
                            "kind": { "type": "button", "label": "Restart" },
                            "frame": { "x": 0, "y": 0, "w": 100, "h": 40 }
                        },
                        {
                            "id": "submit_btn",
                            "name": "Submit",
                            "kind": { "type": "button", "label": "Submit" },
                            "frame": { "x": 120, "y": 0, "w": 100, "h": 40 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "restart_btn" },
                            "action": { "action": "restart_course" }
                        },
                        {
                            "when": { "event": "click", "object": "submit_btn" },
                            "action": { "action": "submit_question" }
                        }
                    ],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Pick",
                        "attempts": 2,
                        "choices": [
                            { "id": "a", "text": "Yes", "correct": true },
                            { "id": "b", "text": "No", "correct": false }
                        ]
                    }
                },
                {
                    "id": "s2",
                    "title": "Fill",
                    "objects": [{
                        "id": "submit_btn2",
                        "name": "Submit",
                        "kind": { "type": "button", "label": "Submit" },
                        "frame": { "x": 120, "y": 0, "w": 100, "h": 40 }
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "submit_btn2" },
                        "action": { "action": "submit_question" }
                    }],
                    "question": {
                        "kind": "fill_in",
                        "prompt": "Type",
                        "choices": [],
                        "accepted": ["ok"]
                    }
                }
            ]
        }]
    }))
    .expect("valid course");

    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);
    assert!(!p.answer_required());

    // Empty Submit sets answer_required, emits Effect::AnswerRequired, and costs 0 attempts.
    let fx = p.handle(&Input::Click {
        object: "submit_btn".into(),
    });
    assert!(fx.contains(&Effect::AnswerRequired), "{fx:?}");
    assert!(p.answer_required());
    assert!(p.state().answers.is_empty(), "must not record an attempt");

    // Not serialized into suspend data / PlayerState JSON.
    let state_json = serde_json::to_string(p.state()).expect("serialize state");
    assert!(!state_json.contains("answer_required"), "{state_json}");

    // Selecting a choice clears answer_required.
    p.handle(&Input::SelectChoice { choice: "b".into() });
    assert!(!p.answer_required());

    // Empty Submit again after clearing, then leaving slide clears it.
    let mut p2 = Player::new(&course).expect("player2");
    p2.handle(&Input::Start);
    p2.handle(&Input::Click {
        object: "submit_btn".into(),
    });
    assert!(p2.answer_required());
    p2.handle(&Input::Next);
    assert!(!p2.answer_required());

    // On s2 (fill-in): empty Submit sets it, typing clears it, graded submit keeps it false.
    p2.handle(&Input::Click {
        object: "submit_btn2".into(),
    });
    assert!(p2.answer_required());
    p2.handle(&Input::TextEntered { text: "ok".into() });
    assert!(!p2.answer_required());
    p2.handle(&Input::Click {
        object: "submit_btn2".into(),
    });
    assert!(!p2.answer_required());
    assert_eq!(p2.state().answers.get("s2").map(|a| a.attempts), Some(1));

    // Restart clears it.
    p2.handle(&Input::GoTo { slide: "s1".into() });
    p2.handle(&Input::Click {
        object: "submit_btn".into(),
    });
    assert!(p2.answer_required());
    p2.handle(&Input::Click {
        object: "restart_btn".into(),
    });
    assert!(!p2.answer_required());
}

#[test]
fn m100_s15a_answer_required_clears_on_lightbox_open_and_close() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m100-s15a-lb-req",
        "title": "Lightbox Answer Required",
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "base",
                    "title": "Base Q",
                    "objects": [
                        {
                            "id": "submit_base",
                            "name": "Submit",
                            "kind": { "type": "button", "label": "Submit" },
                            "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
                        },
                        {
                            "id": "open_lb",
                            "name": "Help",
                            "kind": { "type": "button", "label": "Help" },
                            "frame": { "x": 120, "y": 10, "w": 100, "h": 40 }
                        }
                    ],
                    "triggers": [
                        {
                            "when": { "event": "click", "object": "submit_base" },
                            "action": { "action": "submit_question" }
                        },
                        {
                            "when": { "event": "click", "object": "open_lb" },
                            "action": { "action": "lightbox_slide", "slide": "lb_q" }
                        }
                    ],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Base prompt",
                        "choices": [
                            { "id": "a", "text": "Yes", "correct": true },
                            { "id": "b", "text": "No", "correct": false }
                        ]
                    }
                },
                {
                    "id": "lb_q",
                    "title": "Lightbox Q",
                    "objects": [{
                        "id": "submit_lb",
                        "name": "Submit",
                        "kind": { "type": "button", "label": "Submit" },
                        "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "submit_lb" },
                        "action": { "action": "submit_question" }
                    }],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Lightbox prompt",
                        "choices": [
                            { "id": "x", "text": "One", "correct": true },
                            { "id": "y", "text": "Two", "correct": false }
                        ]
                    }
                }
            ]
        }]
    }))
    .expect("valid course");

    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);

    // Trigger answer_required on base slide, then open lightbox: must clear.
    p.handle(&Input::Click {
        object: "submit_base".into(),
    });
    assert!(p.answer_required());
    p.handle(&Input::Click {
        object: "open_lb".into(),
    });
    assert!(p.lightbox_open());
    assert!(
        !p.answer_required(),
        "opening a lightbox must clear answer_required from the base slide"
    );

    // Trigger answer_required inside the lightbox, then close it: must clear on base slide.
    p.handle(&Input::Click {
        object: "submit_lb".into(),
    });
    assert!(p.answer_required());
    p.handle(&Input::CloseLightbox);
    assert!(!p.lightbox_open());
    assert!(
        !p.answer_required(),
        "closing a lightbox must clear answer_required triggered inside the lightbox"
    );
}

#[test]
fn freeform_feedback_by_choice_shows_the_picked_objects_layer() {
    // Two plain rectangles are the choices; a click selects one. Grading is the
    // condition (b selected), but each pick shows its own layer: a's is the
    // "correct" layer even though the answer is wrong, so the layer comes from
    // the pick and not from the grade.
    let mut c = quiz_with(serde_json::json!({
        "kind": "freeform",
        "prompt": "",
        "choices": [],
        "attempts": 0,
        "correct_when": { "object_state": { "object": "b", "state": "selected", "is": true } },
        "object_feedback": [
            { "object": "a", "layer": "correct" },
            { "object": "b", "layer": "incorrect" }
        ]
    }));
    add_objects(
        &mut c,
        serde_json::json!([
            { "id": "a", "kind": { "type": "shape", "shape": "rectangle", "fill": "#D31145" },
              "frame": { "x": 10, "y": 10, "w": 100, "h": 100 },
              "states": [{ "name": "selected", "fill": "#333D47" }] },
            { "id": "b", "kind": { "type": "shape", "shape": "rectangle", "fill": "#D31145" },
              "frame": { "x": 200, "y": 10, "w": 100, "h": 100 },
              "states": [{ "name": "selected", "fill": "#333D47" }] }
        ]),
    );
    let slide = c.slide_mut("s-quiz").unwrap();
    for id in ["a", "b"] {
        slide.triggers.push(Trigger {
            action: Action::ChangeState {
                object: id.into(),
                state: "selected".into(),
            },
            when: Event::Click { object: id.into() },
            condition: None,
            disabled: false,
        });
    }
    let mut p = open_quiz(&c);
    p.handle(&Input::Click { object: "a".into() });
    let fx = p.handle(&Input::Click {
        object: "btn-submit".into(),
    });
    assert!(
        has(
            &fx,
            &Effect::LayerShown {
                layer: "correct".into()
            }
        ),
        "{fx:?}"
    );
    assert!(
        !has(
            &fx,
            &Effect::LayerShown {
                layer: "incorrect".into()
            }
        ),
        "{fx:?}"
    );
}

fn m112_s1_var_eq_bool(name: &str, expected: bool) -> coursecraft_course::Condition {
    coursecraft_course::Condition::Compare {
        variable: name.into(),
        op: coursecraft_course::CmpOp::Eq,
        value: coursecraft_course::ValueSource::Constant(Value::Bool(expected)),
    }
}

fn m112_s1_add_set_bool_button(slide: &mut Slide, btn_id: &str, var_name: &str, val: bool) {
    slide.objects.push(tr_button(btn_id, btn_id));
    slide.triggers.push(Trigger {
        when: Event::Click {
            object: btn_id.into(),
        },
        action: Action::SetVariable {
            variable: var_name.into(),
            op: VarOp::Assign,
            value: Some(coursecraft_course::ValueSource::Constant(Value::Bool(val))),
        },
        condition: None,
        disabled: false,
    });
}

#[test]
fn m112_s1_percent_threshold_uses_ceiling() {
    use coursecraft_course::SlidesViewedTracking;
    // 5 slides @ 50% -> ceil(2.5) = 3 slides required.
    let mut c5 = tr_plain_course(5);
    c5.tracking.slides_viewed = Some(SlidesViewedTracking::Percent { percent: 50 });
    let mut p5 = Player::new(&c5).expect("player");
    assert!(
        !p5.handle(&Input::Start)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    assert_eq!(p5.tracking_status().slides_viewed, Some((1, 3, false)));
    assert!(
        !p5.handle(&Input::Next)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    assert_eq!(p5.tracking_status().slides_viewed, Some((2, 3, false)));
    let fx3 = p5.handle(&Input::Next);
    assert!(has(
        &fx3,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));
    assert_eq!(p5.tracking_status().slides_viewed, Some((3, 3, true)));
    assert!(
        !p5.handle(&Input::Next)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );

    // 10 slides @ 80% -> ceil(8.0) = 8 slides required.
    let mut c10 = tr_plain_course(10);
    c10.tracking.slides_viewed = Some(SlidesViewedTracking::Percent { percent: 80 });
    let mut p10 = Player::new(&c10).expect("player");
    p10.handle(&Input::Start);
    for _ in 0..6 {
        assert!(
            !p10.handle(&Input::Next)
                .iter()
                .any(|e| matches!(e, Effect::Completion { .. }))
        );
    }
    assert_eq!(p10.tracking_status().slides_viewed, Some((7, 8, false)));
    assert!(has(
        &p10.handle(&Input::Next),
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));
    assert_eq!(p10.tracking_status().slides_viewed, Some((8, 8, true)));

    // Question bank draw counts expanded slides (1 intro + 2 drawn from bank of 4 = 3 total; 50% -> ceil(1.5) = 2).
    let mut cb = Course::from_json(
        r#"{
        "schema_version": 1,
        "id": "m112-bank-pct",
        "title": "Bank Percent",
        "banks": [{
            "id": "b1",
            "title": "B1",
            "slides": [
                { "id": "q1", "title": "Q1", "question": { "kind": "true_false", "prompt": "Q1?", "choices": [{ "id": "t", "text": "True", "correct": true }, { "id": "f", "text": "False" }] } },
                { "id": "q2", "title": "Q2", "question": { "kind": "true_false", "prompt": "Q2?", "choices": [{ "id": "t", "text": "True", "correct": true }, { "id": "f", "text": "False" }] } },
                { "id": "q3", "title": "Q3", "question": { "kind": "true_false", "prompt": "Q3?", "choices": [{ "id": "t", "text": "True", "correct": true }, { "id": "f", "text": "False" }] } },
                { "id": "q4", "title": "Q4", "question": { "kind": "true_false", "prompt": "Q4?", "choices": [{ "id": "t", "text": "True", "correct": true }, { "id": "f", "text": "False" }] } }
            ]
        }],
        "tracking": { "slides_viewed": { "mode": "percent", "percent": 50 } },
        "scenes": [{
            "id": "sc1",
            "title": "S1",
            "slides": [
                { "id": "intro", "title": "Intro" },
                { "id": "draw1", "title": "Draw", "draw": { "bank": "b1", "count": 2 } }
            ]
        }]
    }"#,
    )
    .expect("bank course");
    let mut pb = Player::new(&cb).expect("bank player");
    assert_eq!(pb.play_order().len(), 3);
    pb.handle(&Input::Start);
    assert_eq!(pb.tracking_status().slides_viewed, Some((1, 2, false)));
    assert!(has(
        &pb.handle(&Input::Next),
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));
    assert_eq!(pb.tracking_status().slides_viewed, Some((2, 2, true)));

    // Hostile unvalidated percent values clamp safely (0 -> 1, 250 -> total).
    cb.tracking.slides_viewed = Some(SlidesViewedTracking::Percent { percent: 0 });
    let mut pz = Player::new_unvalidated(&cb);
    pz.handle(&Input::Start);
    assert_eq!(pz.tracking_status().slides_viewed, Some((1, 1, true)));
    cb.tracking.slides_viewed = Some(SlidesViewedTracking::Percent { percent: 250 });
    let mut po = Player::new_unvalidated(&cb);
    po.handle(&Input::Start);
    assert_eq!(po.tracking_status().slides_viewed, Some((1, 3, false)));
}

#[test]
fn m112_s1_any_variable_condition_completes_once() {
    let mut c = tr_plain_course(2);
    c.variables.push(coursecraft_course::VariableDef {
        name: "attested".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    c.tracking.variable = Some(m112_s1_var_eq_bool("attested", true));
    m112_s1_add_set_bool_button(&mut c.scenes[0].slides[0], "btn-attest", "attested", true);

    let mut p = Player::new(&c).expect("player");
    assert!(
        !p.handle(&Input::Start)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    assert_eq!(p.tracking_status().variable, Some(false));

    let fx = p.handle(&Input::Click {
        object: "btn-attest".into(),
    });
    let completions: Vec<_> = fx
        .iter()
        .filter(|e| matches!(e, Effect::Completion { .. }))
        .collect();
    assert_eq!(
        completions,
        vec![&Effect::Completion {
            status: CompletionStatus::Completed
        }]
    );
    assert_eq!(p.tracking_status().variable, Some(true));

    // Later inputs do not emit a second completion.
    assert!(
        !p.handle(&Input::Next)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );

    // Resuming a state where tracking.variable is already true seeds variable_tracking_reported.
    let saved = p.into_state();
    let mut resumed = Player::resume(&c, saved).expect("resume");
    assert!(
        !resumed
            .handle(&Input::Next)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );

    // Hostile unvalidated Not(ObjectState) and empty All([]) safely evaluate to false.
    let mut hostile = tr_plain_course(1);
    hostile.tracking.variable = Some(coursecraft_course::Condition::Not(Box::new(
        coursecraft_course::Condition::ObjectState {
            object: "missing".into(),
            state: "normal".into(),
            is: true,
        },
    )));
    let mut ph = Player::new_unvalidated(&hostile);
    assert!(
        !ph.handle(&Input::Start)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    hostile.tracking.variable = Some(coursecraft_course::Condition::All(vec![]));
    let mut pe = Player::new_unvalidated(&hostile);
    assert!(
        !pe.handle(&Input::Start)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
}

#[test]
fn m112_s1_all_holds_quiz_pass_until_slides_and_variable_met() {
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings};
    let mut c = tr_quiz_course(80, 1, true);
    c.variables.push(coursecraft_course::VariableDef {
        name: "signed".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    c.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking {
            slide: Some("results".into()),
        }),
        variable: Some(m112_s1_var_eq_bool("signed", true)),
    };
    let last_idx = c.scenes[0].slides.len() - 1;
    m112_s1_add_set_bool_button(
        &mut c.scenes[0].slides[last_idx],
        "btn-sign",
        "signed",
        true,
    );

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q2"));
    // Enter results slide: quiz passes (100%), all slides viewed, but variable `signed` is still false!
    let fx_res = p.handle(&Input::Next);
    assert!(
        has(
            &fx_res,
            &Effect::Score {
                raw: 20,
                max: 20,
                percent: 100,
                status: CompletionStatus::Incomplete
            }
        ),
        "expected Score(Incomplete) while variable rule is open: {fx_res:?}"
    );
    assert!(
        !fx_res
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. })),
        "must not emit Completion while variable rule is open: {fx_res:?}"
    );
    assert_eq!(
        p.state().held_quiz,
        Some(crate::HeldQuiz {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Passed,
        })
    );
    assert_eq!(
        p.tracking_status().quiz,
        Some(crate::QuizRuleStatus::Held(CompletionStatus::Passed))
    );

    // Satisfying the final rule releases the held Passed score + completion.
    let fx_done = p.handle(&Input::Click {
        object: "btn-sign".into(),
    });
    assert!(
        has(
            &fx_done,
            &Effect::Score {
                raw: 20,
                max: 20,
                percent: 100,
                status: CompletionStatus::Passed
            }
        ),
        "{fx_done:?}"
    );
    assert!(
        has(
            &fx_done,
            &Effect::Completion {
                status: CompletionStatus::Passed
            }
        ),
        "{fx_done:?}"
    );
    assert_eq!(p.state().held_quiz, None);
    assert!(p.state().all_tracking_reported);
    assert_eq!(
        p.tracking_status().quiz,
        Some(crate::QuizRuleStatus::Reported(CompletionStatus::Passed))
    );
}

#[test]
fn m112_s1_all_holds_quiz_fail_reports_failed_never_completed() {
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings};
    let mut c = tr_quiz_course(80, 1, false);
    let mut summary = tr_plain_course(1).scenes[0].slides[0].clone();
    summary.id = "summary".into();
    summary.title = "Summary".into();
    c.scenes[0].slides.push(summary);
    c.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking { slide: None }),
        variable: None,
    };

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    let fx_q2 = p.handle(&click("submit-q2"));
    assert!(
        has(
            &fx_q2,
            &Effect::Score {
                raw: 0,
                max: 20,
                percent: 0,
                status: CompletionStatus::Incomplete
            }
        ),
        "{fx_q2:?}"
    );
    assert!(
        !fx_q2.iter().any(|e| matches!(e, Effect::Completion { .. })),
        "{fx_q2:?}"
    );

    // Entering the final slide (results -> summary) releases Failed (NEVER Completed).
    assert!(
        !p.handle(&Input::Next)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    let fx_last = p.handle(&Input::Next);
    assert!(
        has(
            &fx_last,
            &Effect::Score {
                raw: 0,
                max: 20,
                percent: 0,
                status: CompletionStatus::Failed
            }
        ),
        "{fx_last:?}"
    );
    assert!(
        has(
            &fx_last,
            &Effect::Completion {
                status: CompletionStatus::Failed
            }
        ),
        "{fx_last:?}"
    );
    assert!(
        !has(
            &fx_last,
            &Effect::Completion {
                status: CompletionStatus::Completed
            }
        ),
        "held Failed must never become Completed: {fx_last:?}"
    );
}

#[test]
fn m112_s1_all_retry_after_fail_reports_passed() {
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings};
    // Subcase A: fail held -> retry -> pass held -> finish slides -> Passed.
    let mut c = tr_quiz_course(80, 1, false);
    let mut summary = tr_plain_course(1).scenes[0].slides[0].clone();
    summary.id = "summary".into();
    summary.title = "Summary".into();
    summary.objects.push(tr_button("btn-retry", "Retry"));
    summary.triggers.push(Trigger {
        when: Event::Click {
            object: "btn-retry".into(),
        },
        action: Action::RetryQuiz,
        condition: None,
        disabled: false,
    });
    c.scenes[0].slides.push(summary);
    c.scenes[0].slides[1]
        .objects
        .push(tr_button("btn-retry-q2", "Retry"));
    c.scenes[0].slides[1].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-retry-q2".into(),
        },
        action: Action::RetryQuiz,
        condition: None,
        disabled: false,
    });
    c.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking { slide: None }),
        variable: None,
    };

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q2"));
    assert_eq!(
        p.state().held_quiz.map(|h| h.status),
        Some(CompletionStatus::Failed)
    );

    // Retry clears held_quiz.
    p.handle(&click("btn-retry-q2"));
    assert_eq!(p.state().held_quiz, None);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    let fx_pass_held = p.handle(&click("submit-q2"));
    assert!(has(
        &fx_pass_held,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Incomplete
        }
    ));
    assert!(
        !p.handle(&Input::Next)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    let fx_release = p.handle(&Input::Next);
    assert!(has(
        &fx_release,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Passed
        }
    ));
    assert!(has(
        &fx_release,
        &Effect::Completion {
            status: CompletionStatus::Passed
        }
    ));

    // Subcase B: fail released (all slides viewed) -> retry -> pass -> Passed immediately.
    let mut pb = Player::new(&c).expect("player");
    pb.handle(&Input::Start);
    pb.handle(&Input::SelectChoice { choice: "b".into() });
    pb.handle(&click("submit-q1"));
    pb.handle(&Input::Next);
    pb.handle(&Input::SelectChoice { choice: "b".into() });
    pb.handle(&click("submit-q2"));
    assert!(
        !pb.handle(&Input::Next)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    let fx_fail = pb.handle(&Input::Next);
    assert!(has(
        &fx_fail,
        &Effect::Completion {
            status: CompletionStatus::Failed
        }
    ));
    pb.handle(&click("btn-retry"));
    pb.handle(&Input::SelectChoice { choice: "a".into() });
    pb.handle(&click("submit-q1"));
    pb.handle(&Input::Next);
    pb.handle(&Input::SelectChoice { choice: "a".into() });
    let fx_pass = pb.handle(&click("submit-q2"));
    assert!(has(
        &fx_pass,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Passed
        }
    ));
    assert!(has(
        &fx_pass,
        &Effect::Completion {
            status: CompletionStatus::Passed
        }
    ));
}

#[test]
fn m112_s1_all_explicit_complete_course_overrides() {
    use coursecraft_course::{SlidesViewedTracking, TrackingMode, TrackingSettings};
    let mut c = tr_plain_course(3);
    c.variables.push(coursecraft_course::VariableDef {
        name: "done".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    c.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: None,
        variable: Some(m112_s1_var_eq_bool("done", true)),
    };
    c.scenes[0].slides[0]
        .objects
        .push(tr_button("btn-finish", "Finish"));
    c.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-finish".into(),
        },
        action: Action::CompleteCourse {
            status: CompletionStatus::Completed,
        },
        condition: None,
        disabled: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&click("btn-finish"));
    assert!(has(
        &fx,
        &Effect::Completion {
            status: CompletionStatus::Completed
        }
    ));
}

#[test]
fn m112_s1_all_partial_preview_review_and_restart() {
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings};
    // 1. Partial preview never completes slides_viewed / variable / ALL.
    let mut c = tr_plain_course(2);
    c.variables.push(coursecraft_course::VariableDef {
        name: "done".into(),
        value: Value::Bool(true),
        random_start: None,
        empty_when_zero: false,
    });
    c.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: None,
        variable: Some(m112_s1_var_eq_bool("done", true)),
    };
    let mut prev = Player::with_preview_subset(&c, 0, &["s1".to_owned()]).expect("preview");
    assert!(
        !prev
            .handle(&Input::Start)
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );

    // 2. Review mode skips evaluate_tracking.
    let mut cq = tr_quiz_course(80, 1, true);
    cq.variables.push(coursecraft_course::VariableDef {
        name: "done".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    cq.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking {
            slide: Some("results".into()),
        }),
        variable: Some(m112_s1_var_eq_bool("done", true)),
    };
    cq.scenes[0].slides[2]
        .objects
        .push(tr_button("btn-restart", "Restart"));
    cq.scenes[0].slides[2].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-restart".into(),
        },
        action: Action::RestartCourse { confirm: false },
        condition: None,
        disabled: false,
    });
    let mut pr = Player::new(&cq).expect("player");
    pr.handle(&Input::Start);
    pr.handle(&Input::SelectChoice { choice: "a".into() });
    pr.handle(&click("submit-q1"));
    pr.handle(&Input::Next);
    pr.handle(&Input::SelectChoice { choice: "a".into() });
    pr.handle(&click("submit-q2"));
    pr.handle(&Input::Next); // holds quiz
    assert!(pr.state().held_quiz.is_some());

    // Simulate review mode: variable becomes true while reviewing -> must not release.
    let mut st = pr.into_state();
    st.reviewing_from = Some("results".into());
    st.variables.insert("done".into(), Value::Bool(true));
    let mut pr2 = Player::resume(&cq, st).expect("resume review");
    assert!(
        !pr2.handle(&Input::Tick { ms: 100 })
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    assert!(pr2.state().held_quiz.is_some());

    // 3. Restart clears held_quiz.
    pr2.handle(&click("btn-restart"));
    assert_eq!(pr2.state().held_quiz, None);
}

#[test]
fn m112_s2_held_pass_survives_retry_and_a_worse_attempt() {
    use crate::QuizRuleStatus;
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings};

    let mut c = tr_quiz_course(50, 1, true);
    c.scenes[0].slides.push(
        serde_json::from_str(r#"{"id":"summary","title":"Summary","duration_ms":1000}"#)
            .expect("summary slide"),
    );
    c.scenes[0].slides[2]
        .objects
        .push(tr_button("btn-retry", "Retry"));
    c.scenes[0].slides[2].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-retry".into(),
        },
        action: Action::RetryQuiz,
        condition: None,
        disabled: false,
    });
    c.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking {
            slide: Some("results".into()),
        }),
        variable: None,
    };

    // Pass at 50% (1 of 2 right) while "summary" is still unvisited -> held Passed(50).
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q2"));
    let fx_hold = p.handle(&Input::Next);
    assert!(has(
        &fx_hold,
        &Effect::Score {
            raw: 10,
            max: 20,
            percent: 50,
            status: CompletionStatus::Incomplete,
        }
    ));
    assert_eq!(
        p.tracking_status().quiz,
        Some(QuizRuleStatus::Held(CompletionStatus::Passed))
    );

    // Retry keeps a held Passed, and quiz status stays Held(Passed) while answering again.
    p.handle(&click("btn-retry"));
    assert_eq!(
        p.state().held_quiz.map(|h| (h.percent, h.status)),
        Some((50, CompletionStatus::Passed))
    );
    assert_eq!(
        p.tracking_status().quiz,
        Some(QuizRuleStatus::Held(CompletionStatus::Passed))
    );

    // Worse attempt (0%, Failed) must NOT replace held Passed(50) and emits no lower Score.
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q2"));
    let fx_worse = p.handle(&Input::Next);
    assert!(
        !fx_worse
            .iter()
            .any(|e| matches!(e, Effect::Score { .. } | Effect::Completion { .. })),
        "worse failed attempt must not lower held pass: {fx_worse:?}"
    );
    assert_eq!(
        p.state().held_quiz.map(|h| (h.percent, h.status)),
        Some((50, CompletionStatus::Passed))
    );

    // Higher pass (100%) replaces held Passed(50) and emits Score(100, Incomplete).
    p.handle(&click("btn-retry"));
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q2"));
    let fx_better = p.handle(&Input::Next);
    assert!(has(
        &fx_better,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Incomplete,
        }
    ));
    assert_eq!(
        p.state().held_quiz.map(|h| (h.percent, h.status)),
        Some((100, CompletionStatus::Passed))
    );

    // Lower pass (50%) must NOT replace held Passed(100).
    p.handle(&click("btn-retry"));
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q2"));
    let fx_lower_pass = p.handle(&Input::Next);
    assert!(
        !fx_lower_pass
            .iter()
            .any(|e| matches!(e, Effect::Score { .. } | Effect::Completion { .. })),
        "lower pass must not replace higher held pass: {fx_lower_pass:?}"
    );
    assert_eq!(
        p.state().held_quiz.map(|h| (h.percent, h.status)),
        Some((100, CompletionStatus::Passed))
    );

    // Equal pass (100%) IS allowed to replace held Passed(100).
    p.handle(&click("btn-retry"));
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q2"));
    let fx_equal = p.handle(&Input::Next);
    assert!(has(
        &fx_equal,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Incomplete,
        }
    ));

    // Visiting the final slide releases Passed(100) once.
    let fx_release = p.handle(&Input::Next);
    assert!(has(
        &fx_release,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Passed,
        }
    ));
    assert!(has(
        &fx_release,
        &Effect::Completion {
            status: CompletionStatus::Passed,
        }
    ));

    // After release, retrying and answering wrong must NOT flip tracking_status().quiz
    // away from Reported(Passed) while the learner is answering again.
    assert_eq!(
        p.tracking_status().quiz,
        Some(QuizRuleStatus::Reported(CompletionStatus::Passed))
    );
    p.handle(&click("btn-retry"));
    assert_eq!(
        p.tracking_status().quiz,
        Some(QuizRuleStatus::Reported(CompletionStatus::Passed))
    );
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q1"));
    assert_eq!(
        p.tracking_status().quiz,
        Some(QuizRuleStatus::Reported(CompletionStatus::Passed))
    );

    // A held Failed IS cleared by retry_quiz.
    let mut pf = Player::new(&c).expect("player fail");
    pf.handle(&Input::Start);
    pf.handle(&Input::SelectChoice { choice: "b".into() });
    pf.handle(&click("submit-q1"));
    pf.handle(&Input::Next);
    pf.handle(&Input::SelectChoice { choice: "b".into() });
    pf.handle(&click("submit-q2"));
    pf.handle(&Input::Next);
    assert_eq!(
        pf.state().held_quiz.map(|h| h.status),
        Some(CompletionStatus::Failed)
    );
    pf.handle(&click("btn-retry"));
    assert_eq!(pf.state().held_quiz, None);
    assert_eq!(pf.tracking_status().quiz, Some(QuizRuleStatus::Pending));

    // Resume after a reported pass rebuilds last_reported_quiz_status cleanly.
    let mut pr = Player::new(&c).expect("player resume");
    pr.handle(&Input::Start);
    pr.handle(&Input::SelectChoice { choice: "a".into() });
    pr.handle(&click("submit-q1"));
    pr.handle(&Input::Next);
    pr.handle(&Input::SelectChoice { choice: "a".into() });
    pr.handle(&click("submit-q2"));
    pr.handle(&Input::Next);
    pr.handle(&Input::Next); // releases Passed(100)
    let saved = encode_suspend(&c, pr.state());
    let decoded = decode_suspend(&c, &saved).expect("decode cc3");
    let mut resumed = Player::resume(&c, decoded).expect("resume");
    resumed.handle(&Input::Start);
    assert_eq!(
        resumed.tracking_status().quiz,
        Some(QuizRuleStatus::Reported(CompletionStatus::Passed))
    );
    resumed.handle(&click("btn-retry"));
    assert_eq!(
        resumed.tracking_status().quiz,
        Some(QuizRuleStatus::Reported(CompletionStatus::Passed))
    );
}

#[test]
fn m112_s2_cc2_byte_identical_when_no_new_state() {
    let c = tr_plain_course(3);
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Next);
    let saved = encode_suspend(&c, p.state());
    assert!(
        saved.starts_with(crate::SUSPEND_PREFIX),
        "expected cc2: prefix, got {saved}"
    );
    assert!(!saved.starts_with(crate::SUSPEND_PREFIX_V3));
    let decoded = decode_suspend(&c, &saved).expect("decode cc2");
    assert_eq!(decoded.held_quiz, None);
    assert!(!decoded.all_tracking_reported);
    assert_eq!(encode_suspend(&c, &decoded), saved);
}

#[test]
fn m112_s2_cc1_and_cc2_from_021_still_decode() {
    // 0.21.0 cc1: golden for examples/hello-course/course.json.
    const CC1_GOLDEN: &str = "cc1:AAIDAAECAQEEAAMBAwIDAwABAAEAAAAAAAAIQAECAQEK";
    let hello = course();
    let from_cc1 = decode_suspend(&hello, CC1_GOLDEN).expect("decode 0.21.0 cc1");
    assert_eq!(from_cc1.held_quiz, None);
    assert!(!from_cc1.all_tracking_reported);

    // 0.21.0 cc2: frozen golden generated at tag v0.21.0 (f70dfcae) for
    // tr_plain_course(3) at slide 1 with s1 & s2 visited.
    const CC2_GOLDEN: &str = "cc2:AAAAAAAAAAAAAAAAAAAAAAAAA0YKB5PlnQEDAAAA";
    let c = tr_plain_course(3);
    let from_cc2 = decode_suspend(&c, CC2_GOLDEN).expect("decode 0.21.0 cc2");
    assert_eq!(from_cc2.slide, 1);
    assert!(from_cc2.visited.contains("s1"));
    assert!(from_cc2.visited.contains("s2"));
    assert!(!from_cc2.visited.contains("s3"));
    assert_eq!(from_cc2.held_quiz, None);
    assert!(!from_cc2.all_tracking_reported);
    assert_eq!(encode_suspend(&c, &from_cc2), CC2_GOLDEN);
}

#[test]
fn m112_s2_cc3_held_pass_survives_resume_no_duplicate() {
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings};

    let mut c = tr_quiz_course(80, 1, false);
    c.scenes[0].slides.push(
        serde_json::from_str(r#"{"id":"summary","title":"Summary","duration_ms":1000}"#)
            .expect("summary slide"),
    );
    c.scenes[0].slides[2]
        .objects
        .push(tr_button("btn-retry", "Retry"));
    c.scenes[0].slides[2].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-retry".into(),
        },
        action: Action::RetryQuiz,
        condition: None,
        disabled: false,
    });
    c.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking {
            slide: Some("results".into()),
        }),
        variable: None,
    };

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q2"));
    p.handle(&Input::Next); // enters results, holds Passed(100)
    assert_eq!(
        p.state().held_quiz.map(|h| (h.percent, h.status)),
        Some((100, CompletionStatus::Passed))
    );

    let saved1 = encode_suspend(&c, p.state());
    assert!(saved1.starts_with(crate::SUSPEND_PREFIX_V3), "{saved1}");
    let decoded1 = decode_suspend(&c, &saved1).expect("decode cc3 held");
    assert_eq!(
        decoded1.held_quiz.map(|h| (h.percent, h.status)),
        Some((100, CompletionStatus::Passed))
    );

    // Resume and finish final slide -> emits Passed once.
    let mut r1 = Player::resume(&c, decoded1).expect("resume 1");
    let fx_start = r1.handle(&Input::Start);
    assert!(
        !fx_start
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. })),
        "resume must not emit premature completion: {fx_start:?}"
    );
    let fx_finish = r1.handle(&Input::Next);
    assert!(has(
        &fx_finish,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Passed,
        }
    ));
    assert!(has(
        &fx_finish,
        &Effect::Completion {
            status: CompletionStatus::Passed,
        }
    ));
    assert!(r1.state().held_quiz.is_none());
    assert!(r1.state().all_tracking_reported);

    // Encode again, resume again -> emits NO duplicate completion.
    let saved2 = encode_suspend(&c, r1.state());
    assert!(saved2.starts_with(crate::SUSPEND_PREFIX_V3), "{saved2}");
    let decoded2 = decode_suspend(&c, &saved2).expect("decode cc3 reported");
    assert!(decoded2.all_tracking_reported);
    assert!(decoded2.held_quiz.is_none());

    let mut r2 = Player::resume(&c, decoded2).expect("resume 2");
    let fx_r2 = r2.handle(&Input::Start);
    assert!(
        !fx_r2
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. } | Effect::Score { .. })),
        "relaunch after report must emit no duplicate: {fx_r2:?}"
    );
}

#[test]
fn m112_s2_cc3_republished_course_keeps_or_drops_held_quiz() {
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings};

    let mut a = tr_quiz_course(80, 1, false);
    a.build_id = Some("0f0e0d0c-0b0a-8908-8706-050403020100".into());
    a.scenes[0].slides.push(
        serde_json::from_str(r#"{"id":"summary","title":"Summary","duration_ms":1000}"#)
            .expect("summary slide"),
    );
    a.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking {
            slide: Some("results".into()),
        }),
        variable: None,
    };

    let mut p = Player::new(&a).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q2"));
    p.handle(&Input::Next);
    let saved = encode_suspend(&a, p.state());
    assert!(saved.starts_with(crate::SUSPEND_PREFIX_V3));

    // 1. Text-only republish (new build_id, same grading) keeps held_quiz.
    let mut b_text = a.clone();
    b_text.build_id = Some("00010203-0405-8607-8809-0a0b0c0d0e0f".into());
    b_text.scenes[0].slides[0].title = "Updated title".into();
    let (st_text, rep_text) = crate::decode_suspend_report(&b_text, &saved).expect("import text");
    assert_eq!(rep_text.expect("report").answers_dropped, 0);
    assert!(st_text.held_quiz.is_some());

    // 2. Regraded question drops held_quiz.
    let mut b_regrade = b_text.clone();
    if let Some(q) = &mut b_regrade.scenes[0].slides[0].question {
        q.choices[0].correct = false;
        q.choices[1].correct = true;
    }
    let (st_regrade, rep_regrade) =
        crate::decode_suspend_report(&b_regrade, &saved).expect("import regrade");
    assert_eq!(rep_regrade.expect("report").answers_dropped, 1);
    assert!(st_regrade.held_quiz.is_none());

    // 3. Switching away from ALL keeps held_quiz when answers are kept and quiz
    //    tracking stays enabled, and preserves all_tracking_reported.
    let mut st_rep = p.state().clone();
    st_rep.all_tracking_reported = true;
    let saved_rep = encode_suspend(&a, &st_rep);
    let mut b_any = b_text;
    b_any.tracking.mode = TrackingMode::Any;
    let (st_any, _) = crate::decode_suspend_report(&b_any, &saved_rep).expect("import any");
    assert_eq!(st_any.held_quiz, st_rep.held_quiz);
    assert!(st_any.all_tracking_reported);

    // 4. Hostile cc3: payloads (reserved flag bits, invalid tag, percent > 100, non-zero section 12, trailing byte).
    let raw = crate::suspend::decode_base64url_for_test(saved.strip_prefix("cc3:").expect("cc3"));
    let prefix_len = raw.len() - 7; // flags + raw + max + percent + quiz_key(2) + videos_count=0
    // Reserved flag bit set (0x40).
    let mut bad_flag = raw.clone();
    bad_flag[prefix_len] |= 0x40;
    assert_eq!(
        decode_suspend(
            &a,
            &format!(
                "cc3:{}",
                crate::suspend::encode_base64url_for_test(&bad_flag)
            )
        ),
        Err(SuspendError::CorruptData)
    );
    // Invalid held_quiz tag (5 << 1 = 0x0a).
    let mut bad_tag = raw.clone();
    bad_tag[prefix_len] = 5 << 1;
    assert_eq!(
        decode_suspend(
            &a,
            &format!(
                "cc3:{}",
                crate::suspend::encode_base64url_for_test(&bad_tag)
            )
        ),
        Err(SuspendError::CorruptData)
    );
    // Percent > 100 (preceded by 2-byte quiz_key and 1-byte section 12 count).
    let mut bad_pct = raw.clone();
    bad_pct[raw.len() - 4] = 101;
    assert_eq!(
        decode_suspend(
            &a,
            &format!(
                "cc3:{}",
                crate::suspend::encode_base64url_for_test(&bad_pct)
            )
        ),
        Err(SuspendError::CorruptData)
    );
    // Non-zero section 12 videos_count with no slide entry following is truncated.
    let mut bad_sec12 = raw.clone();
    bad_sec12[raw.len() - 1] = 1;
    assert_eq!(
        decode_suspend(
            &a,
            &format!(
                "cc3:{}",
                crate::suspend::encode_base64url_for_test(&bad_sec12)
            )
        ),
        Err(SuspendError::Truncated)
    );
    // Trailing byte.
    let mut trailing = raw;
    trailing.push(0);
    assert_eq!(
        decode_suspend(
            &a,
            &format!(
                "cc3:{}",
                crate::suspend::encode_base64url_for_test(&trailing)
            )
        ),
        Err(SuspendError::TrailingBytes)
    );
}

#[test]
fn m112_s2_cc3_compact_under_scorm12_4096_limit() {
    let mut c = tr_plain_course(40);
    c.build_id = Some("11111111-1111-4111-8111-111111111111".into());
    c.quiz = Some(coursecraft_course::QuizSettings {
        passing_percent: 80,
        ..Default::default()
    });
    c.scenes[0].slides[0].question = Some(
        serde_json::from_value(serde_json::json!({
            "kind": "multiple_choice",
            "prompt": "Synthetic",
            "points": 100,
            "attempts": 1,
            "choices": [
                { "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B", "correct": false }
            ]
        }))
        .expect("question"),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    for _ in 0..39 {
        p.handle(&Input::Next);
    }
    let mut st = p.state().clone();
    st.all_tracking_reported = true;
    st.held_quiz = Some(crate::HeldQuiz {
        raw: 95,
        max: 100,
        percent: 95,
        status: CompletionStatus::Passed,
    });
    let saved = encode_suspend(&c, &st);
    assert!(saved.starts_with(crate::SUSPEND_PREFIX_V3));
    assert!(
        saved.len() < 4096,
        "expected compact cc3: well under 4096 chars, got {}",
        saved.len()
    );
    c.tracking.mode = coursecraft_course::TrackingMode::All;
    let decoded = decode_suspend(&c, &saved).expect("decode 40-slide cc3");
    assert_eq!(decoded.held_quiz, st.held_quiz);
    assert!(decoded.all_tracking_reported);
}

fn m112_s3_video_course(video_json: serde_json::Value) -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "vg-course",
        "title": "Video Guard Course",
        "player": {
            "next_requires": { "kind": "videos_watched" },
            "show_speed": true
        },
        "variables": [
            { "name": "ended_flag", "value": false }
        ],
        "scenes": [
            {
                "id": "sc1",
                "title": "Main",
                "slides": [
                    {
                        "id": "s1",
                        "title": "Watch",
                        "duration_ms": 10000,
                        "objects": [ video_json ],
                        "triggers": [
                            {
                                "when": { "event": "media_ends", "object": "v1" },
                                "action": { "action": "set_variable", "variable": "ended_flag", "op": "assign", "value": true }
                            }
                        ]
                    },
                    {
                        "id": "s2",
                        "title": "Done",
                        "duration_ms": 5000,
                        "objects": []
                    }
                ]
            }
        ]
    });
    Course::from_json(&json.to_string()).expect("video guard course")
}

#[test]
fn m112_s3_video_guard_holds_until_played_through_and_survives_revisit_and_replay() {
    // Legacy MediaTime JSON without duration_ms still deserializes cleanly.
    let legacy: Input =
        serde_json::from_str(r#"{"input":"media_time","object":"v1","at_ms":500.0}"#)
            .expect("legacy MediaTime");
    assert_eq!(
        legacy,
        Input::MediaTime {
            object: "v1".into(),
            at_ms: 500.0,
            duration_ms: None,
            since_ms: None,
        }
    );

    let mut c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));

    for revisit in [
        coursecraft_course::RevisitMode::Auto,
        coursecraft_course::RevisitMode::Resume,
        coursecraft_course::RevisitMode::Reset,
    ] {
        c.scenes[0].slides[0].revisit = revisit;
        let mut p = Player::new(&c).expect("player");
        p.handle(&Input::Start);
        assert_eq!(
            p.next_locked_reason(),
            Some(crate::NextLockedReason::VideosWatched)
        );
        assert!(!p.can_next());

        // Blocked Next emits the video-guard warning.
        let blocked = p.handle(&Input::Next);
        assert!(
            blocked.iter().any(|e| matches!(e, Effect::Warning { message } if message == "Next is locked until all videos on this slide are watched")),
            "expected video guard warning, got {blocked:?}"
        );
        assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s1"));

        // Contiguous playback to end unlocks Next.
        for t in (1000..=10000).step_by(1000) {
            p.handle(&Input::MediaTime {
                object: "v1".into(),
                at_ms: t as f64,
                duration_ms: Some(10000),
                since_ms: Some(1000),
            });
        }
        assert!(p.can_next(), "revisit={revisit:?}");
        assert_eq!(p.next_locked_reason(), None);

        // Replay via PlayerSeek(0) keeps Next unlocked.
        p.handle(&Input::PlayerSeek { ms: 0 });
        assert!(p.can_next(), "replay must keep watched mark ({revisit:?})");

        // Revisit keeps Next unlocked.
        p.handle(&Input::Next);
        assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
        p.handle(&Input::Previous);
        assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s1"));
        assert!(p.can_next(), "revisit={revisit:?} must stay unlocked");
    }

    // restart_course clears watched marks and re-locks Next.
    c.scenes[0].slides[0].triggers.push(
        serde_json::from_value(serde_json::json!({
            "when": { "event": "key_pressed", "key": "r" },
            "action": { "action": "restart_course" }
        }))
        .expect("restart trigger"),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    for t in (1000..=10000).step_by(1000) {
        p.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: t as f64,
            duration_ms: Some(10000),
            since_ms: Some(1000),
        });
    }
    assert!(p.can_next());
    p.handle(&Input::KeyPressed { key: "r".into() });
    assert!(!p.can_next(), "restart_course must re-lock Next");
}

#[test]
fn m112_s3_video_guard_seek_ahead_does_not_count_rewind_resumes() {
    let c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true, "controls": "always" },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));

    // 1. VideoSeek straight to the end fires media_ends but leaves Next locked.
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::VideoSeek {
        object: "v1".into(),
        ms: 10000,
        duration_ms: Some(10000),
    });
    assert_eq!(p.value("ended_flag"), Some(Value::Bool(true)));
    assert!(!p.can_next(), "seeking to end must not unlock Next");

    // 2. VideoSeek ahead, play tail to natural MediaEnded -> still locked.
    let mut p2 = Player::new(&c).expect("player");
    p2.handle(&Input::Start);
    p2.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 1000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    p2.handle(&Input::VideoSeek {
        object: "v1".into(),
        ms: 8000,
        duration_ms: Some(10000),
    });
    p2.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 9000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    p2.handle(&Input::MediaEnded {
        object: "v1".into(),
        since_ms: None,
        duration_ms: None,
    });
    assert!(
        !p2.can_next(),
        "skipping ahead and finishing tail must stay locked"
    );

    // 3. Rewind to frontier and play through -> unlocks Next.
    p2.handle(&Input::VideoPlayPause {
        object: "v1".into(),
    });
    p2.handle(&Input::VideoSeek {
        object: "v1".into(),
        ms: 1000,
        duration_ms: Some(10000),
    });
    for t in (2000..=10000).step_by(1000) {
        p2.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: t as f64,
            duration_ms: Some(10000),
            since_ms: Some(1000),
        });
    }
    assert!(
        p2.can_next(),
        "rewinding to frontier and playing through unlocks Next"
    );

    // 4. PlayerSeek forward scrubs past frontier -> stays locked.
    let mut p3 = Player::new(&c).expect("player");
    p3.handle(&Input::Start);
    p3.handle(&Input::PlayerSeek { ms: 8500 });
    p3.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 9000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    p3.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 10000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    assert!(
        !p3.can_next(),
        "PlayerSeek forward must not bypass VideosWatched"
    );

    // 5. Watching up to within END_TOLERANCE_MS (500ms) then VideoSeek to end unlocks Next.
    let mut p4 = Player::new(&c).expect("player");
    p4.handle(&Input::Start);
    for t in (1000..=9000).step_by(1000) {
        p4.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: t as f64,
            duration_ms: Some(10000),
            since_ms: Some(1000),
        });
    }
    p4.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 9600.0,
        duration_ms: Some(10000),
        since_ms: Some(600),
    });
    p4.handle(&Input::VideoSeek {
        object: "v1".into(),
        ms: 10000,
        duration_ms: Some(10000),
    });
    assert!(
        p4.can_next(),
        "already watched within tolerance before seek-to-end unlocks Next"
    );
}

#[test]
fn m112_s3_video_guard_stall_is_not_a_skip() {
    let c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));

    // Real 8s stall in Tick allows an 8s jump in MediaTime at 1x.
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 8000 });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 8000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    p.handle(&Input::Tick { ms: 2000 });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 10000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    assert!(
        p.can_next(),
        "stalled report backed by wall Tick counts as played"
    );

    // Unbacked jump larger than allowance does NOT count.
    let mut p2 = Player::new(&c).expect("player");
    p2.handle(&Input::Start);
    p2.handle(&Input::Tick { ms: 1000 });
    p2.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 8000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    p2.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 9500.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    p2.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 10000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    assert!(
        !p2.can_next(),
        "jump larger than wall-time allowance must not count"
    );

    // At 2x speed, a 4s Tick allows an 8s clip-time jump.
    let mut p3 = Player::new(&c).expect("player");
    p3.handle(&Input::Start);
    p3.handle(&Input::SetSpeed { rate: 2.0 });
    p3.handle(&Input::Tick { ms: 4000 });
    p3.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 8000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    p3.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 10000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    assert!(p3.can_next(), "2x speed stall allowance scales with speed");

    // Time accumulated while paused must NOT count toward stall allowance.
    let mut p4 = Player::new(&c).expect("player");
    p4.handle(&Input::Start);
    p4.handle(&Input::PlayerPause);
    p4.handle(&Input::Tick { ms: 9000 });
    p4.handle(&Input::PlayerResume);
    p4.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 8000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    p4.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 10000.0,
        duration_ms: Some(10000),
        since_ms: None,
    });
    assert!(!p4.can_next(), "paused wall time must not unlock a jump");
}

#[test]
fn m112_s3_video_guard_trims_cuts_and_2x_speed() {
    let c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": {
            "type": "video",
            "src": "assets/v1.mp4",
            "autoplay": true,
            "trim": { "start_ms": 2000, "end_ms": 10000 },
            "cuts": [{ "start_ms": 4000, "end_ms": 6000 }]
        },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));
    // Kept parts: [2000, 4000] (2s) + [6000, 10000] (4s) = 6s clip length.
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SetSpeed { rate: 2.0 });
    assert!(!p.can_next());
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 2000.0,
        duration_ms: Some(12000),
        since_ms: Some(0),
    });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 3900.0,
        duration_ms: Some(12000),
        since_ms: Some(950),
    });
    // Report inside removed cut should not break frontier.
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 5000.0,
        duration_ms: Some(12000),
        since_ms: Some(50),
    });
    // Jump cleanly across the cut at 2x speed (clip time 1900 -> 2200).
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 6200.0,
        duration_ms: Some(12000),
        since_ms: Some(150),
    });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 8500.0,
        duration_ms: Some(12000),
        since_ms: Some(1150),
    });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 9800.0,
        duration_ms: Some(12000),
        since_ms: Some(650),
    });
    assert!(
        p.can_next(),
        "trimmed+cut video at 2x speed must unlock Next"
    );
}

#[test]
fn m112_s3_video_guard_hidden_and_unshown_layer_videos_do_not_hold() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "vg-hidden",
        "title": "Hidden Videos",
        "player": { "seekbar": "locked", "next_requires": { "kind": "videos_watched" } },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 10000,
                "objects": [
                    {
                        "id": "v_init_hidden",
                        "initial_state": "hidden",
                        "kind": { "type": "video", "src": "assets/a.mp4" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "v_editor_hidden",
                        "editor_hidden": true,
                        "kind": { "type": "video", "src": "assets/b.mp4" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    }
                ],
                "layers": [{
                    "id": "lay1",
                    "name": "Extra",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "v_layer",
                            "kind": { "type": "video", "src": "assets/c.mp4", "autoplay": true },
                            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                        }
                    ]
                }],
                "triggers": [
                    {
                        "when": { "event": "key_pressed", "key": "l" },
                        "action": { "action": "show_layer", "layer": "lay1" }
                    },
                    {
                        "when": { "event": "key_pressed", "key": "h" },
                        "action": { "action": "hide_layer", "layer": "lay1" }
                    }
                ]
            }]
        }]
    });
    let c = Course::from_json(&json.to_string()).expect("course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(
        p.can_next(),
        "hidden and unshown-layer videos must not hold Next"
    );

    // Showing the layer locks Next.
    p.handle(&Input::KeyPressed { key: "l".into() });
    assert!(!p.can_next(), "visible layer video must hold Next");

    // Hiding the layer unlocks Next again.
    p.handle(&Input::KeyPressed { key: "h".into() });
    assert!(p.can_next(), "hidden layer video must stop holding Next");
}

#[test]
fn m112_s3_video_guard_passed_timing_window_stops_holding_next() {
    let mut json = serde_json::json!({
        "schema_version": 1,
        "id": "vg-window",
        "title": "Timing Window",
        "player": {
            "seekbar": "locked",
            "next_requires": { "kind": "videos_watched" }
        },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 8000,
                "objects": [
                    {
                        "id": "v_short",
                        "timing": { "start_ms": 0, "end_ms": 4000 },
                        "kind": { "type": "video", "src": "assets/a.mp4", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    },
                    {
                        "id": "v_unreachable",
                        "timing": { "start_ms": 9000, "end_ms": 12000 },
                        "kind": { "type": "video", "src": "assets/b.mp4" },
                        "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                    }
                ]
            }]
        }]
    });
    let c = Course::from_json(&json.to_string()).expect("course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(!p.can_next(), "v_short is inside its timing window at t=0");

    // With seekbar locked, advancing past v_short's end_ms (4000) releases Next.
    p.handle(&Input::Tick { ms: 4000 });
    assert!(
        p.can_next(),
        "passed timing window must stop holding Next when unseekable"
    );

    // With a free seekbar, the learner can seek back, so passing end_ms keeps Next locked.
    json["player"]["seekbar"] = serde_json::json!("free");
    let c_free = Course::from_json(&json.to_string()).expect("free course");
    let mut p_free = Player::new(&c_free).expect("free player");
    p_free.handle(&Input::Start);
    p_free.handle(&Input::Tick { ms: 4000 });
    assert!(
        !p_free.can_next(),
        "free seekbar allows seeking back, so Next stays locked"
    );
    p_free.handle(&Input::PlayerSeek { ms: 1000 });
    assert!(
        !p_free.can_next(),
        "rewinding into video timing window keeps Next locked"
    );

    // A hostile empty window (end_ms == start_ms) never traps Next even when unchecked.
    let mut empty_c = c.clone();
    empty_c.scenes[0].slides[0].objects = vec![
        serde_json::from_value(serde_json::json!({
            "id": "v_empty",
            "timing": { "start_ms": 2000, "end_ms": 2000 },
            "kind": { "type": "video", "src": "assets/c.mp4" },
            "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
        }))
        .expect("empty window video"),
    ];
    let mut ep_empty = Player::new_unvalidated(&empty_c);
    ep_empty.handle(&Input::Start);
    assert!(
        ep_empty.can_next(),
        "empty timing window must never trap Next"
    );

    // A video with an exit animation stops holding Next when the timeline ends.
    let exit_json = serde_json::json!({
        "schema_version": 1,
        "id": "vg-exit",
        "title": "Exit Anim",
        "player": { "seekbar": "locked", "next_requires": { "kind": "videos_watched" } },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "v_exit",
                    "exit": { "effect": { "type": "fade" }, "duration_ms": 500 },
                    "kind": { "type": "video", "src": "assets/a.mp4", "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0 }
                }]
            }]
        }]
    });
    let ec = Course::from_json(&exit_json.to_string()).expect("exit course");
    let mut ep = Player::new(&ec).expect("player");
    ep.handle(&Input::Start);
    assert!(!ep.can_next());
    ep.handle(&Input::Tick { ms: 5000 });
    assert!(
        ep.can_next(),
        "completed exit animation must stop holding Next"
    );
}

#[test]
fn m112_s3_video_guard_media_failed_unlocks_without_media_ends() {
    let c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(!p.can_next());

    let fx = p.handle(&Input::MediaFailed {
        object: "v1".into(),
    });
    assert!(
        !fx.iter().any(|e| matches!(e, Effect::Media { .. })),
        "MediaFailed must not emit Effect::Media: {fx:?}"
    );
    assert_eq!(
        p.value("ended_flag"),
        Some(Value::Bool(false)),
        "MediaFailed must not fire media_ends triggers"
    );
    assert!(p.can_next(), "MediaFailed must unlock Next");

    // Unknown object emits a warning.
    let warn_fx = p.handle(&Input::MediaFailed {
        object: "missing".into(),
    });
    assert!(
        warn_fx.iter().any(|e| matches!(e, Effect::Warning { .. })),
        "expected warning for missing media object: {warn_fx:?}"
    );

    // Background audio does not warn.
    let bg_fx = p.handle(&Input::MediaFailed {
        object: coursecraft_course::BACKGROUND_AUDIO_ID.into(),
    });
    assert!(
        !bg_fx.iter().any(|e| matches!(e, Effect::Warning { .. })),
        "background audio MediaFailed must not warn: {bg_fx:?}"
    );
}

#[test]
fn m112_s3_cc3_videos_watched_roundtrip_and_compact() {
    // 1. Empty videos_watched (and no ALL tracking state) still emits cc2:.
    let c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let saved_empty = encode_suspend(&c, p.state());
    assert!(saved_empty.starts_with(crate::SUSPEND_PREFIX));

    // 2. Watching v1 switches encode_suspend to cc3: and round-trips.
    for t in (1000..=10000).step_by(1000) {
        p.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: t as f64,
            duration_ms: Some(10000),
            since_ms: Some(1000),
        });
    }
    let saved = encode_suspend(&c, p.state());
    assert!(saved.starts_with(crate::SUSPEND_PREFIX_V3));
    let decoded = decode_suspend(&c, &saved).expect("decode cc3");
    assert!(
        decoded
            .videos_watched
            .get("s1")
            .is_some_and(|s| s.contains("v1"))
    );

    // 3. Cross-build import keeps matching layout and resets changed video layout.
    let mut same_layout = c.clone();
    same_layout.build_id = Some("01020304-0506-0708-090a-0b0c0d0e0f10".into());
    let (kept, _) =
        crate::decode_suspend_report(&same_layout, &saved).expect("import matching layout");
    assert!(
        kept.videos_watched
            .get("s1")
            .is_some_and(|s| s.contains("v1"))
    );

    let mut changed_src = same_layout.clone();
    if let coursecraft_course::ObjectKind::Video { src, .. } =
        &mut changed_src.scenes[0].slides[0].objects[0].kind
    {
        *src = "assets/v1-new.mp4".into();
    }
    let (dropped, _) =
        crate::decode_suspend_report(&changed_src, &saved).expect("import changed layout");
    assert!(
        dropped.videos_watched.is_empty(),
        "changed video src must reset watched marks on cross-build import"
    );

    // Changed video_layout_key resets only that slide's watched marks, even when
    // build_id is pinned (same non-zero build_id).
    let saved_strict = encode_suspend(&same_layout, p.state());
    let mut changed_src_other_build = changed_src.clone();
    changed_src_other_build.build_id = Some("11111111-2222-3333-4444-555555555555".into());
    assert_eq!(
        decode_suspend(&changed_src_other_build, &saved_strict),
        Ok(dropped.clone())
    );
    let strict_changed = decode_suspend(&changed_src, &saved_strict)
        .expect("changed video layout must not reject progress under pinned build_id");
    assert!(strict_changed.videos_watched.is_empty());
    assert_eq!(strict_changed.slide, dropped.slide);
    assert_eq!(strict_changed.visited, dropped.visited);
    // Corrupt one bit of the layout key under same build_id: indistinguishable from
    // a changed video layout, so it resets only that slide's watched marks.
    let mut raw =
        crate::suspend::decode_base64url_for_test(saved_strict.strip_prefix("cc3:").expect("cc3"));
    let len = raw.len();
    raw[len - 3] ^= 0x01; // layout key byte before byte_len=1 and mask=1
    let bad = format!("cc3:{}", crate::suspend::encode_base64url_for_test(&raw));
    let strict_bad_key =
        decode_suspend(&same_layout, &bad).expect("mismatched layout key resets slide only");
    assert!(strict_bad_key.videos_watched.is_empty());
    assert_eq!(strict_bad_key.visited, strict_changed.visited);

    // 4. 100 video slides stay well under SCORM 1.2's 4,096 char limit.
    let slides: Vec<serde_json::Value> = (0..100)
        .map(|i| {
            serde_json::json!({
                "id": format!("s{i}"),
                "title": format!("Slide {i}"),
                "duration_ms": 5000,
                "objects": [{
                    "id": format!("v{i}"),
                    "kind": { "type": "video", "src": format!("assets/v{i}.mp4"), "autoplay": true },
                    "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                }]
            })
        })
        .collect();
    let big_json = serde_json::json!({
        "schema_version": 1,
        "id": "vg-100",
        "title": "100 Videos",
        "player": { "seekbar": "locked", "next_requires": { "kind": "videos_watched" } },
        "scenes": [{ "id": "sc1", "title": "All", "slides": slides }]
    });
    let big = Course::from_json(&big_json.to_string()).expect("100-slide course");
    let mut bp = Player::new(&big).expect("player");
    bp.handle(&Input::Start);
    let mut st = bp.state().clone();
    for i in 0..100 {
        st.visited.insert(format!("s{i}"));
        st.videos_watched
            .entry(format!("s{i}"))
            .or_default()
            .insert(format!("v{i}"));
    }
    let big_saved = encode_suspend(&big, &st);
    assert!(big_saved.starts_with(crate::SUSPEND_PREFIX_V3));
    assert!(
        big_saved.len() < 4096,
        "expected 100 video slides under 4096 chars, got {}",
        big_saved.len()
    );
    let big_decoded = decode_suspend(&big, &big_saved).expect("decode 100 video slides");
    assert_eq!(big_decoded.videos_watched.len(), 100);
}

#[test]
fn m112_s3b_hidden_tab_since_ms_counts_and_short_jump_does_not() {
    let c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));

    // 1. 30 s hidden tab (Ticker capped at 1000 ms, host supplies since_ms = 30_000) counts.
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 30_000.0,
        duration_ms: Some(60_000),
        since_ms: Some(30_000),
    });
    assert!(!p.can_next(), "halfway through 60s video");
    p.handle(&Input::Tick { ms: 1000 });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 60_000.0,
        duration_ms: Some(60_000),
        since_ms: Some(30_000),
    });
    assert!(
        p.can_next(),
        "two 30s hidden-tab intervals must count as watched"
    );

    // 2. 30 s jump in 1 s (since_ms = 1_000) does NOT count (external seek / skip).
    let mut p2 = Player::new(&c).expect("player");
    p2.handle(&Input::Start);
    p2.handle(&Input::Tick { ms: 1000 });
    p2.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 30_000.0,
        duration_ms: Some(60_000),
        since_ms: Some(1_000),
    });
    p2.handle(&Input::Tick { ms: 1000 });
    p2.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 60_000.0,
        duration_ms: Some(60_000),
        since_ms: Some(30_000),
    });
    assert!(
        !p2.can_next(),
        "30s jump in 1s must break frontier and stay locked"
    );

    // 3. At 0.5x speed, 30 s jump in 30 s real time exceeds allowance (16,500 ms + 1,500 ms slack).
    let mut c_speed = c.clone();
    c_speed.player.show_speed = true;
    let mut p3 = Player::new(&c_speed).expect("player");
    p3.handle(&Input::Start);
    p3.handle(&Input::SetSpeed { rate: 0.5 });
    p3.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 0.0,
        duration_ms: Some(60_000),
        since_ms: Some(0),
    });
    p3.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 30_000.0,
        duration_ms: Some(60_000),
        since_ms: Some(30_000),
    });
    p3.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 60_000.0,
        duration_ms: Some(60_000),
        since_ms: Some(60_000),
    });
    assert!(
        !p3.can_next(),
        "30s jump in 30s at 0.5x speed must not be credited"
    );

    // 4. Hostile since_ms: Some(0) falls back to tick wall counter and never panics.
    let mut p4 = Player::new(&c).expect("player");
    p4.handle(&Input::Start);
    p4.handle(&Input::Tick { ms: 8000 });
    p4.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 8000.0,
        duration_ms: Some(8000),
        since_ms: Some(0),
    });
    assert!(
        p4.can_next(),
        "since_ms: Some(0) must fall back to tick wall counter"
    );
}

#[test]
fn m112_s3b_video_watch_progress_survives_slide_revisit_and_clears_on_restart() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "vg-revisit-progress",
        "title": "Revisit Progress",
        "player": { "navigation": "free", "next_requires": { "kind": "videos_watched" } },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [
                {
                    "id": "s1",
                    "title": "Video Slide",
                    "duration_ms": 5000,
                    "revisit": "resume",
                    "objects": [{
                        "id": "v1",
                        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
                        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                    }, {
                        "id": "rst",
                        "kind": { "type": "button", "label": "Restart" },
                        "frame": { "x": 0.0, "y": 200.0, "w": 80.0, "h": 30.0 }
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "rst" },
                        "action": { "action": "restart_course" }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Other",
                    "duration_ms": 1000,
                    "objects": []
                }
            ]
        }]
    });
    let c = Course::from_json(&json.to_string()).expect("course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);

    // Watch 9 of 10 minutes (540,000 of 600,000 ms).
    for step in 1..=18 {
        p.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: (step * 30_000) as f64,
            duration_ms: Some(600_000),
            since_ms: Some(30_000),
        });
    }
    assert!(!p.can_next(), "still 1 minute left");

    // Leave to s2, spend 60 s there, then return to s1.
    p.handle(&Input::GoTo { slide: "s2".into() });
    p.handle(&Input::Tick { ms: 60_000 });
    p.handle(&Input::GoTo { slide: "s1".into() });
    assert!(!p.can_next());

    // Time spent on s2 must NOT count as wall allowance on s1 (jump to 590 s in 1 s stays locked).
    let mut p_away = Player::resume(&c, p.state().clone()).expect("resume");
    p_away.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 590_000.0,
        duration_ms: Some(600_000),
        since_ms: Some(1_000),
    });
    p_away.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 600_000.0,
        duration_ms: Some(600_000),
        since_ms: Some(10_000),
    });
    assert!(
        !p_away.can_next(),
        "time spent away on s2 must not credit a skip on s1"
    );

    // Continuing normally from 540 s to 600 s unlocks Next (progress survived leaving s1!).
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 540_000.0,
        duration_ms: Some(600_000),
        since_ms: Some(0),
    });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 570_000.0,
        duration_ms: Some(600_000),
        since_ms: Some(30_000),
    });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 600_000.0,
        duration_ms: Some(600_000),
        since_ms: Some(30_000),
    });
    assert!(
        p.can_next(),
        "resuming from 9 of 10 minutes after leaving and returning must unlock Next"
    );

    // Restart clears session watch progress as well as watched marks.
    p.handle(&Input::Click {
        object: "rst".into(),
    });
    assert!(!p.can_next(), "restart must lock Next again");
    assert_eq!(
        p.state()
            .video_watch_progress
            .get("s1")
            .and_then(|m| m.get("v1"))
            .map(|e| e.furthest_clip_ms),
        Some(0.0),
        "restart must reset furthest_clip_ms to 0.0 (fresh autoplay on s1)"
    );
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 540_000.0,
        duration_ms: Some(600_000),
        since_ms: Some(1_000),
    });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 600_000.0,
        duration_ms: Some(600_000),
        since_ms: Some(60_000),
    });
    assert!(
        !p.can_next(),
        "after restart, jumping to 540s must not reuse pre-restart progress"
    );
}

#[test]
fn m112_f1_1_republish_all_to_any_releases_held_pass() {
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings};

    let mut a = tr_quiz_course(80, 1, false);
    a.build_id = Some("11111111-1111-4111-8111-111111111111".into());
    a.scenes[0].slides.push(
        serde_json::from_str(r#"{"id":"outro","title":"Outro","duration_ms":1000}"#)
            .expect("outro"),
    );
    a.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking { slide: None }),
        variable: None,
    };

    let mut p = Player::new(&a).expect("player a");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    let fx_hold = p.handle(&click("submit-q2"));
    assert!(has(
        &fx_hold,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Incomplete,
        }
    ));
    assert!(
        !fx_hold
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. }))
    );
    let saved = encode_suspend(&a, p.state());
    assert!(saved.starts_with(crate::SUSPEND_PREFIX_V3));

    // Republish changing mode: "all" -> "any" (different build_id, same questions).
    let mut b = a.clone();
    b.build_id = Some("22222222-2222-4222-8222-222222222222".into());
    b.tracking.mode = TrackingMode::Any;

    let (decoded, report) = crate::decode_suspend_report(&b, &saved).expect("import all->any");
    assert_eq!(report.expect("report").answers_dropped, 0);
    assert_eq!(
        decoded.held_quiz.map(|h| (h.percent, h.status)),
        Some((100, CompletionStatus::Passed))
    );

    let mut pb = Player::resume(&b, decoded).expect("resume b");
    assert_eq!(
        pb.tracking_status().quiz,
        Some(crate::QuizRuleStatus::Held(CompletionStatus::Passed))
    );
    let fx_start = pb.handle(&Input::Start);
    assert!(has(
        &fx_start,
        &Effect::Score {
            raw: 20,
            max: 20,
            percent: 100,
            status: CompletionStatus::Passed,
        }
    ));
    assert!(has(
        &fx_start,
        &Effect::Completion {
            status: CompletionStatus::Passed,
        }
    ));
    assert_eq!(pb.state().held_quiz, None);
    assert_eq!(
        pb.tracking_status().quiz,
        Some(crate::QuizRuleStatus::Reported(CompletionStatus::Passed))
    );
    // Relaunching after release does not emit a duplicate.
    let saved_after = encode_suspend(&b, pb.state());
    let decoded_after = decode_suspend(&b, &saved_after).expect("decode after release");
    let mut pb2 = Player::resume(&b, decoded_after).expect("resume b2");
    let fx_start2 = pb2.handle(&Input::Start);
    assert!(
        !fx_start2
            .iter()
            .any(|e| matches!(e, Effect::Score { .. } | Effect::Completion { .. })),
        "unexpected duplicate after release: {fx_start2:?}"
    );
}

#[test]
fn m112_f1_2_pinned_build_mode_change_keeps_progress() {
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings};

    let mut a = tr_quiz_course(80, 1, false);
    a.build_id = Some("release-pinned-1".into());
    a.scenes[0].slides.push(
        serde_json::from_str(r#"{"id":"outro","title":"Outro","duration_ms":1000}"#)
            .expect("outro"),
    );
    a.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking { slide: None }),
        variable: None,
    };

    let mut p = Player::new(&a).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q2"));
    let saved = encode_suspend(&a, p.state());

    // Same pinned build_id, mode changed from ALL -> ANY.
    let mut b = a;
    b.tracking.mode = TrackingMode::Any;
    let decoded = decode_suspend(&b, &saved)
        .expect("pinned build_id must never reject progress on mode change");
    assert_eq!(decoded.slide, 1);
    assert!(decoded.visited.contains("q1"));
    assert!(decoded.visited.contains("q2"));
    assert_eq!(decoded.answers.len(), 2);
    assert_eq!(
        decoded.held_quiz.map(|h| h.status),
        Some(CompletionStatus::Passed)
    );
    let mut pb = Player::resume(&b, decoded).expect("resume");
    let fx = pb.handle(&Input::Start);
    assert!(has(
        &fx,
        &Effect::Completion {
            status: CompletionStatus::Passed,
        }
    ));
}

#[test]
fn m112_f1_3_all_non_quiz_looser_republish_completes() {
    use coursecraft_course::{
        CmpOp, Condition, SlidesViewedTracking, TrackingMode, TrackingSettings, Value, ValueSource,
        VariableDef,
    };

    let mut a = tr_plain_course(3);
    a.build_id = Some("11111111-1111-4111-8111-111111111111".into());
    a.variables.push(VariableDef {
        name: "done".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    a.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: None,
        variable: Some(Condition::Compare {
            variable: "done".into(),
            op: CmpOp::Eq,
            value: ValueSource::Constant(Value::Bool(true)),
        }),
    };

    let mut p = Player::new(&a).expect("player a");
    p.handle(&Input::Start);
    p.handle(&Input::Next); // visits s1, s2 (s3 unvisited)
    let mut st = p.state().clone();
    st.variables.insert("done".into(), Value::Bool(true));
    assert!(!st.all_tracking_reported);
    let saved = encode_suspend(&a, &st);
    assert!(saved.starts_with(crate::SUSPEND_PREFIX_V3)); // cc3: section 11 always written in mode: all

    // Republish removing s3 so slides_viewed: All is now already met.
    let mut b = a.clone();
    b.build_id = Some("22222222-2222-4222-8222-222222222222".into());
    b.scenes[0].slides.pop();
    let (decoded, _) = crate::decode_suspend_report(&b, &saved).expect("import looser all");
    assert!(!decoded.all_tracking_reported);

    let mut pb = Player::resume(&b, decoded).expect("resume b");
    assert!(
        !pb.state().all_tracking_reported,
        "ALL mode must not seed all_tracking_reported on resume"
    );
    let fx = pb.handle(&Input::Start);
    assert!(
        has(
            &fx,
            &Effect::Completion {
                status: CompletionStatus::Completed,
            }
        ),
        "expected completion on Start after looser republish: {fx:?}"
    );
    assert!(pb.state().all_tracking_reported);

    // Relaunching with persisted all_tracking_reported emits no duplicate.
    let saved_done = encode_suspend(&b, pb.state());
    assert!(saved_done.starts_with(crate::SUSPEND_PREFIX_V3));
    let decoded_done = decode_suspend(&b, &saved_done).expect("decode done");
    let mut pb2 = Player::resume(&b, decoded_done).expect("resume done");
    let fx2 = pb2.handle(&Input::Start);
    assert!(
        !fx2.iter().any(|e| matches!(e, Effect::Completion { .. })),
        "no duplicate after all_tracking_reported persisted: {fx2:?}"
    );
}

#[test]
fn m112_f1_3_any_looser_republish_completes() {
    use coursecraft_course::{SlidesViewedTracking, TrackingMode, TrackingSettings};

    let mut a = tr_plain_course(3);
    a.build_id = Some("11111111-1111-4111-8111-111111111111".into());
    a.tracking = TrackingSettings {
        mode: TrackingMode::Any,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: None,
        variable: None,
    };

    let mut p = Player::new(&a).expect("player a");
    p.handle(&Input::Start);
    p.handle(&Input::Next); // s1, s2 visited -> incomplete
    let saved = encode_suspend(&a, p.state());

    // Same build relaunch with all slides already met still seeds to avoid duplicate.
    let mut p_full = p;
    p_full.handle(&Input::Next); // s3 visited -> completes
    let saved_full = encode_suspend(&a, p_full.state());
    let decoded_same = decode_suspend(&a, &saved_full).expect("decode same");
    let mut same = Player::resume(&a, decoded_same).expect("resume same");
    let fx_same = same.handle(&Input::Start);
    assert!(
        !fx_same
            .iter()
            .any(|e| matches!(e, Effect::Completion { .. })),
        "same-build already-completed ANY course must not duplicate: {fx_same:?}"
    );

    // Republish removing s3 -> learner's saved s1,s2 now satisfies looser rule.
    let mut b = a;
    b.build_id = Some("22222222-2222-4222-8222-222222222222".into());
    b.scenes[0].slides.pop();
    let (decoded_import, _) = crate::decode_suspend_report(&b, &saved).expect("import looser any");
    assert!(decoded_import.suspend_imported);
    let mut pb = Player::resume(&b, decoded_import).expect("resume imported");
    let fx_import = pb.handle(&Input::Start);
    assert!(
        has(
            &fx_import,
            &Effect::Completion {
                status: CompletionStatus::Completed,
            }
        ),
        "looser ANY republish must complete on Start: {fx_import:?}"
    );
}

#[test]
fn m112_f1_4_all_quiz_tracking_off_failed_submit_still_completes() {
    use coursecraft_course::{SlidesViewedTracking, TrackingMode, TrackingSettings};

    // Case A: failed SubmitResults held while outro is unvisited -> entering outro
    // emits Score(Failed), Completion(Failed), AND Completion(Completed).
    let mut c = tr_quiz_course(80, 1, true);
    c.scenes[0].slides.push(
        serde_json::from_str(r#"{"id":"outro","title":"Outro","duration_ms":1000}"#)
            .expect("outro"),
    );
    c.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: None, // quiz tracking OFF
        variable: None,
    };

    let mut p = Player::new(&c).expect("player a");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q2"));
    p.handle(&Input::Next); // enters results -> SubmitResults (0% Failed) held
    let fx_outro = p.handle(&Input::Next); // enters outro -> slides_viewed met
    assert!(has(
        &fx_outro,
        &Effect::Score {
            raw: 0,
            max: 20,
            percent: 0,
            status: CompletionStatus::Failed,
        }
    ));
    assert!(has(
        &fx_outro,
        &Effect::Completion {
            status: CompletionStatus::Failed,
        }
    ));
    assert!(has(
        &fx_outro,
        &Effect::Completion {
            status: CompletionStatus::Completed,
        }
    ));
    assert!(p.state().all_tracking_reported);

    // Case B: immediate release branch of results() when non-quiz rules are already met.
    let mut c2 = tr_quiz_course(80, 1, true);
    c2.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: None, // quiz tracking OFF
        variable: None,
    };
    let mut p2 = Player::new(&c2).expect("player b");
    p2.handle(&Input::Start);
    p2.handle(&Input::SelectChoice { choice: "b".into() });
    p2.handle(&click("submit-q1"));
    p2.handle(&Input::Next);
    p2.handle(&Input::SelectChoice { choice: "b".into() });
    p2.handle(&click("submit-q2"));
    // Entering results (last slide) satisfies slides_viewed AND runs SubmitResults (Failed).
    let fx_res = p2.handle(&Input::Next);
    assert!(has(
        &fx_res,
        &Effect::Score {
            raw: 0,
            max: 20,
            percent: 0,
            status: CompletionStatus::Failed,
        }
    ));
    assert!(has(
        &fx_res,
        &Effect::Completion {
            status: CompletionStatus::Failed,
        }
    ));
    assert!(
        has(
            &fx_res,
            &Effect::Completion {
                status: CompletionStatus::Completed,
            }
        ),
        "immediate failed SubmitResults with quiz tracking off must not suppress Completed: {fx_res:?}"
    );
    assert!(p2.state().all_tracking_reported);
}

#[test]
fn m112_f1_5_resume_trusted_in_review_and_fresh_state_not_seeded() {
    use coursecraft_course::{
        CmpOp, Condition, TrackingMode, TrackingSettings, Value, ValueSource, VariableDef,
    };

    // 1. Fresh, never-started state with variable initially true is NOT seeded.
    let mut c = tr_plain_course(2);
    c.variables.push(VariableDef {
        name: "ready".into(),
        value: Value::Bool(true),
        random_start: None,
        empty_when_zero: false,
    });
    c.tracking = TrackingSettings {
        mode: TrackingMode::Any,
        slides_viewed: None,
        quiz: None,
        variable: Some(Condition::Compare {
            variable: "ready".into(),
            op: CmpOp::Eq,
            value: ValueSource::Constant(Value::Bool(true)),
        }),
    };
    let fresh = Player::new(&c).expect("fresh").into_state();
    let mut resumed_fresh = Player::resume(&c, fresh).expect("resume fresh");
    assert!(!resumed_fresh.state().variable_tracking_reported);
    let fx_fresh = resumed_fresh.handle(&Input::Start);
    assert!(has(
        &fx_fresh,
        &Effect::Completion {
            status: CompletionStatus::Completed,
        }
    ));

    // 2. Live resume_trusted while reviewing_from is set does NOT seed variable_tracking_reported.
    let mut r = tr_quiz_course(80, 1, false);
    r.variables.push(VariableDef {
        name: "done".into(),
        value: Value::Bool(false),
        random_start: None,
        empty_when_zero: false,
    });
    r.scenes[0].slides[0]
        .objects
        .push(tr_button("btn-done", "Done"));
    r.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-done".into(),
        },
        action: Action::SetVariable {
            variable: "done".into(),
            op: coursecraft_course::VarOp::Assign,
            value: Some(ValueSource::Constant(Value::Bool(true))),
        },
        condition: None,
        disabled: false,
    });
    r.tracking = TrackingSettings {
        mode: TrackingMode::Any,
        slides_viewed: None,
        quiz: None,
        variable: Some(Condition::Compare {
            variable: "done".into(),
            op: CmpOp::Eq,
            value: ValueSource::Constant(Value::Bool(true)),
        }),
    };
    let mut p = Player::new(&r).expect("player");
    let plan = p.play_plan();
    p.handle(&Input::Start);
    let mut st = p.into_state();
    st.started = true;
    st.reviewing_from = Some("results".into());
    st.variables.insert("done".into(), Value::Bool(true));
    let mut in_review = Player::resume_trusted(&r, st, &plan).expect("resume_trusted review");
    assert!(
        !in_review.state().variable_tracking_reported,
        "resume_trusted in review must not seed variable_tracking_reported"
    );
    let fx_exit = in_review.handle(&Input::ExitReview);
    assert!(
        has(
            &fx_exit,
            &Effect::Completion {
                status: CompletionStatus::Completed,
            }
        ),
        "exiting review must report completion met during review: {fx_exit:?}"
    );
}

#[test]
fn m112_f1_8_cc3_rejects_held_tag_incomplete() {
    use coursecraft_course::{QuizTracking, SlidesViewedTracking, TrackingMode, TrackingSettings};

    let mut c = tr_quiz_course(80, 1, false);
    c.scenes[0].slides.push(
        serde_json::from_str(r#"{"id":"outro","title":"Outro","duration_ms":1000}"#)
            .expect("outro"),
    );
    c.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: Some(SlidesViewedTracking::All),
        quiz: Some(QuizTracking {
            slide: Some("results".into()),
        }),
        variable: None,
    };
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q2"));
    p.handle(&Input::Next); // holds Passed(100)
    let saved = encode_suspend(&c, p.state());
    let mut raw =
        crate::suspend::decode_base64url_for_test(saved.strip_prefix("cc3:").expect("cc3"));
    let flags_idx = raw.len() - 7; // flags + raw + max + percent + quiz_key(2) + videos_count=0
    raw[flags_idx] = 4 << 1; // hostile held_tag = 4 (Incomplete)
    let hostile = format!("cc3:{}", crate::suspend::encode_base64url_for_test(&raw));
    assert_eq!(decode_suspend(&c, &hostile), Err(SuspendError::CorruptData));
}

#[test]
fn m112_f1_9_held_release_never_downgrades_last_reported_quiz_status() {
    use coursecraft_course::{
        CmpOp, Condition, QuizTracking, TrackingMode, TrackingSettings, Value, ValueSource,
        VariableDef,
    };

    let mut c = tr_quiz_course(80, 1, true);
    c.variables.push(VariableDef {
        name: "ready".into(),
        value: Value::Bool(true),
        random_start: None,
        empty_when_zero: false,
    });
    c.scenes[0].slides[2]
        .objects
        .push(tr_button("btn-retry", "Retry"));
    c.scenes[0].slides[2].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-retry".into(),
        },
        action: Action::RetryQuiz,
        condition: None,
        disabled: false,
    });
    c.scenes[0].slides[0]
        .objects
        .push(tr_button("btn-unready", "Unready"));
    c.scenes[0].slides[0].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-unready".into(),
        },
        action: Action::SetVariable {
            variable: "ready".into(),
            op: coursecraft_course::VarOp::Assign,
            value: Some(ValueSource::Constant(Value::Bool(false))),
        },
        condition: None,
        disabled: false,
    });
    c.scenes[0].slides[2]
        .objects
        .push(tr_button("btn-ready", "Ready"));
    c.scenes[0].slides[2].triggers.push(Trigger {
        when: Event::Click {
            object: "btn-ready".into(),
        },
        action: Action::SetVariable {
            variable: "ready".into(),
            op: coursecraft_course::VarOp::Assign,
            value: Some(ValueSource::Constant(Value::Bool(true))),
        },
        condition: None,
        disabled: false,
    });
    c.tracking = TrackingSettings {
        mode: TrackingMode::All,
        slides_viewed: None,
        quiz: Some(QuizTracking {
            slide: Some("results".into()),
        }),
        variable: Some(Condition::Compare {
            variable: "ready".into(),
            op: CmpOp::Eq,
            value: ValueSource::Constant(Value::Bool(true)),
        }),
    };

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit-q2"));
    p.handle(&Input::Next); // ready == true -> reports Passed
    assert_eq!(
        p.tracking_status().quiz,
        Some(crate::QuizRuleStatus::Reported(CompletionStatus::Passed))
    );

    // Retry, turn ready off, fail, enter results (holds Failed), turn ready back on.
    p.handle(&click("btn-retry"));
    p.handle(&click("btn-unready"));
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q1"));
    p.handle(&Input::Next);
    p.handle(&Input::SelectChoice { choice: "b".into() });
    p.handle(&click("submit-q2"));
    p.handle(&Input::Next); // holds Failed
    assert_eq!(
        p.tracking_status().quiz,
        Some(crate::QuizRuleStatus::Held(CompletionStatus::Failed))
    );
    p.handle(&click("btn-ready")); // releases Failed
    assert_eq!(
        p.tracking_status().quiz,
        Some(crate::QuizRuleStatus::Reported(CompletionStatus::Passed)),
        "last_reported_quiz_status must not downgrade from Passed to Failed"
    );
}

#[test]
fn m112_f1_extra_pinned_build_video_layout_resets_only_slide_watched() {
    let mut c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));
    c.build_id = Some("pinned-video-build".into());
    c.scenes[0].slides[1].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "v2",
            "kind": { "type": "video", "src": "assets/v2.mp4", "autoplay": true },
            "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
        }))
        .expect("v2"),
    );
    c.variables.push(coursecraft_course::VariableDef {
        name: "note".into(),
        value: Value::Text("keep".into()),
        random_start: None,
        empty_when_zero: false,
    });

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let mut st = p.state().clone();
    st.visited.insert("s2".into());
    st.slide = 1;
    st.variables
        .insert("note".into(), Value::Text("saved".into()));
    st.videos_watched
        .entry("s1".into())
        .or_default()
        .insert("v1".into());
    st.videos_watched
        .entry("s2".into())
        .or_default()
        .insert("v2".into());
    let saved = encode_suspend(&c, &st);

    // Same pinned build_id, only s1's video src changed.
    let mut c_changed = c;
    if let coursecraft_course::ObjectKind::Video { src, .. } =
        &mut c_changed.scenes[0].slides[0].objects[0].kind
    {
        *src = "assets/v1-replaced.mp4".into();
    }
    let decoded = decode_suspend(&c_changed, &saved)
        .expect("changed video layout under pinned build must keep other progress");
    assert_eq!(decoded.slide, 1);
    assert!(decoded.visited.contains("s1"));
    assert!(decoded.visited.contains("s2"));
    assert_eq!(
        decoded.variables.get("note"),
        Some(&Value::Text("saved".into()))
    );
    assert!(!decoded.videos_watched.contains_key("s1"));
    assert!(
        decoded
            .videos_watched
            .get("s2")
            .is_some_and(|set| set.contains("v2"))
    );
}

#[test]
fn m112_f2_1_overstated_duration_and_trim_end_unlock_on_natural_end() {
    // 1. Overstated container duration (10s reported, actual EOF at 8s) unlocks on natural end.
    let c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    for t in (1000..=8000).step_by(1000) {
        p.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: t as f64,
            duration_ms: Some(10_000),
            since_ms: Some(1000),
        });
    }
    assert!(!p.can_next(), "at 8s of stated 10s, still locked");
    p.handle(&Input::MediaEnded {
        object: "v1".into(),
        since_ms: Some(16),
        duration_ms: Some(10_000),
    });
    assert!(
        p.can_next(),
        "natural EOF while at frontier must unlock even when container duration overstates length"
    );

    // 2. Trim end past actual file EOF unlocks on natural end while at frontier.
    let c_trim = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": {
            "type": "video",
            "src": "assets/v1.mp4",
            "autoplay": true,
            "trim": { "start_ms": 0, "end_ms": 12_000 }
        },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));
    let mut pt = Player::new(&c_trim).expect("player");
    pt.handle(&Input::Start);
    for t in (1000..=6000).step_by(1000) {
        pt.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: t as f64,
            duration_ms: None,
            since_ms: Some(1000),
        });
    }
    pt.handle(&Input::MediaEnded {
        object: "v1".into(),
        since_ms: Some(16),
        duration_ms: None,
    });
    assert!(
        pt.can_next(),
        "natural EOF at frontier unlocks trimmed video"
    );

    // 3. Jump straight to end followed by MediaEnded must NOT unlock.
    let mut pj = Player::new(&c).expect("player");
    pj.handle(&Input::Start);
    pj.handle(&Input::VideoSeek {
        object: "v1".into(),
        ms: 10_000,
        duration_ms: Some(10_000),
    });
    pj.handle(&Input::MediaEnded {
        object: "v1".into(),
        since_ms: Some(16),
        duration_ms: Some(10_000),
    });
    assert!(
        !pj.can_next(),
        "jump straight to end followed by MediaEnded must stay locked"
    );
}

#[test]
fn m112_f2_2_lowering_speed_after_hidden_tab_keeps_peak_speed() {
    let mut c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));
    c.player.show_speed = true;
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SetSpeed { rate: 2.0 });
    for t in (1000..=10_000).step_by(1000) {
        p.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: t as f64,
            duration_ms: Some(60_000),
            since_ms: Some(500),
        });
    }
    // Learner returns from hidden tab (10 s real time at 2x = 20 s clip) and lowers speed
    // to 0.5x BEFORE MediaTime arrives.
    p.handle(&Input::SetSpeed { rate: 0.5 });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 30_000.0,
        duration_ms: Some(60_000),
        since_ms: Some(10_000),
    });
    assert!(
        p.state().video_watch_progress["s1"]["v1"].at_frontier,
        "lowering speed before report must preserve peak 2.0x speed for that interval"
    );
    // Continue to EOF at 0.5x (30 s clip = 60 s wall).
    for step in 1..=30 {
        p.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: 30_000.0 + step as f64 * 1000.0,
            duration_ms: Some(60_000),
            since_ms: Some(2000),
        });
    }
    assert!(p.can_next(), "watching rest at 0.5x must unlock Next");
}

#[test]
fn m112_f2_3_base_video_hidden_by_visible_layer_does_not_hold_next() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m112-f2-3",
        "title": "Hidden Base Video",
        "player": { "seekbar": "locked", "next_requires": { "kind": "videos_watched" } },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "S1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "v1",
                    "kind": { "type": "video", "src": "assets/v1.mp4", "controls": "always" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                }],
                "layers": [
                    {
                        "id": "cover_all",
                        "name": "Cover All",
                        "hide_base_objects": true,
                        "duration_ms": 5000,
                        "objects": []
                    },
                    {
                        "id": "cover_one",
                        "name": "Cover One",
                        "hidden_base_objects": ["v1"],
                        "duration_ms": 5000,
                        "objects": []
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "key_pressed", "key": "a" },
                        "action": { "action": "show_layer", "layer": "cover_all" }
                    },
                    {
                        "when": { "event": "key_pressed", "key": "b" },
                        "action": { "action": "hide_layer", "layer": "cover_all" }
                    },
                    {
                        "when": { "event": "key_pressed", "key": "c" },
                        "action": { "action": "show_layer", "layer": "cover_one" }
                    },
                    {
                        "when": { "event": "key_pressed", "key": "d" },
                        "action": { "action": "hide_layer", "layer": "cover_one" }
                    }
                ]
            }]
        }]
    });
    let c = Course::from_json(&json.to_string()).expect("course");
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert!(!p.can_next(), "exposed base video holds Next");

    p.handle(&Input::KeyPressed { key: "a".into() });
    assert!(
        p.can_next(),
        "hide_base_objects releases Next while visible"
    );
    p.handle(&Input::KeyPressed { key: "b".into() });
    assert!(!p.can_next(), "hiding cover_all re-locks Next");

    p.handle(&Input::KeyPressed { key: "c".into() });
    assert!(
        p.can_next(),
        "hidden_base_objects releases Next while visible"
    );
    p.handle(&Input::KeyPressed { key: "d".into() });
    assert!(!p.can_next(), "hiding cover_one re-locks Next");
}

#[test]
fn m112_f2_4_revisit_resume_restarts_unwatched_autoplay_video_at_furthest() {
    let make_course = |locked: bool| {
        let mut json = serde_json::json!({
            "schema_version": 1,
            "id": "m112-f2-4",
            "title": "Resume Autoplay",
            "player": {
                "navigation": "free",
                "next_requires": { "kind": if locked { "videos_watched" } else { "nothing" } }
            },
            "scenes": [{
                "id": "sc1",
                "title": "Main",
                "slides": [
                    {
                        "id": "s1",
                        "title": "S1",
                        "revisit": "resume",
                        "duration_ms": 10_000,
                        "objects": [{
                            "id": "v1",
                            "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
                            "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
                        }]
                    },
                    { "id": "s2", "title": "S2", "duration_ms": 1000, "objects": [] }
                ]
            }]
        });
        if !locked {
            json["player"]["next_requires"] = serde_json::json!({ "kind": "nothing" });
        }
        Course::from_json(&json.to_string()).expect("course")
    };

    // Guarded slide: leaving at 2s and returning resumes v1 at furthest (2000ms).
    let c_locked = make_course(true);
    let mut p = Player::new(&c_locked).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::Tick { ms: 2000 });
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 2000.0,
        duration_ms: Some(10_000),
        since_ms: Some(2000),
    });
    p.handle(&Input::GoTo { slide: "s2".into() });
    let fx = p.handle(&Input::GoTo { slide: "s1".into() });
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::Media { object, op: MediaOp::Play } if object == "v1")),
        "guarded resume slide must restart unwatched autoplay video: {fx:?}"
    );
    assert!(
        fx.iter()
            .any(|e| matches!(e, Effect::MediaSeek { object, ms: 2000 } if object == "v1")),
        "guarded resume slide must seek autoplay video to furthest point: {fx:?}"
    );

    // Unlocked slide: existing behaviour unchanged (does NOT emit Play on return).
    let c_free = make_course(false);
    let mut pf = Player::new(&c_free).expect("player");
    pf.handle(&Input::Start);
    pf.handle(&Input::Tick { ms: 2000 });
    pf.handle(&Input::GoTo { slide: "s2".into() });
    let fx_free = pf.handle(&Input::GoTo { slide: "s1".into() });
    assert!(
        !fx_free
            .iter()
            .any(|e| matches!(e, Effect::Media { object, op: MediaOp::Play } if object == "v1")),
        "unlocked resume slide must keep existing behaviour: {fx_free:?}"
    );
}

#[test]
fn m112_f2_7_smooth_seekbar_drag_cannot_bypass_video_guard() {
    let c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true, "controls": "always" },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));

    // Smoothly drag VideoSeek +250 ms every 16 ms frame across a 60 s video (~15.6x speed).
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    for step in 1..=240 {
        let target = step * 250;
        p.handle(&Input::VideoSeek {
            object: "v1".into(),
            ms: target,
            duration_ms: Some(60_000),
        });
        p.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: target as f64,
            duration_ms: Some(60_000),
            since_ms: Some(16),
        });
    }
    assert!(
        !p.can_next(),
        "smoothly dragging VideoSeek at +250ms/frame must not bypass video guard"
    );

    // Smoothly drag PlayerSeek +250 ms every 16 ms frame.
    let mut p2 = Player::new(&c).expect("player");
    p2.handle(&Input::Start);
    for step in 1..=40 {
        let target = step * 250;
        p2.handle(&Input::PlayerSeek { ms: target });
        p2.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: target as f64,
            duration_ms: Some(60_000),
            since_ms: Some(16),
        });
    }
    assert!(
        !p2.can_next(),
        "smoothly dragging PlayerSeek at +250ms/frame must not bypass video guard"
    );
}

#[test]
fn m112_f2_8_repeated_1400ms_jumps_exhaust_single_session_slack() {
    let c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));

    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    for step in 1..=43 {
        p.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: (step * 1400) as f64,
            duration_ms: Some(60_000),
            since_ms: Some(16),
        });
    }
    assert!(
        !p.can_next(),
        "repeated +1400ms jumps in 16ms frames must exhaust the single session slack"
    );
    assert!(
        !p.state().video_watch_progress["s1"]["v1"].at_frontier,
        "second +1400ms jump must clear at_frontier"
    );

    // Unused budget must not pile up across long stationary/replay intervals.
    let mut p2 = Player::new(&c).expect("player");
    p2.handle(&Input::Start);
    for _ in 0..1000 {
        p2.handle(&Input::MediaTime {
            object: "v1".into(),
            at_ms: 0.0,
            duration_ms: Some(60_000),
            since_ms: Some(16),
        });
    }
    p2.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 5_000.0,
        duration_ms: Some(60_000),
        since_ms: Some(16),
    });
    assert!(
        !p2.state().video_watch_progress["s1"]["v1"].at_frontier,
        "unused budget must be capped and must not bank 16s for a later jump"
    );
}

#[test]
fn m112_f2_9_short_clip_does_not_unlock_at_zero() {
    let c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));

    // 400 ms clip at at_ms = 0.0 stays locked.
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 0.0,
        duration_ms: Some(400),
        since_ms: Some(0),
    });
    assert!(!p.can_next(), "400 ms clip must not unlock at 0.0 ms");

    // Playing to 350 ms (tol = min(500, 80) = 80 ms, 350 + 80 >= 400) unlocks.
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 350.0,
        duration_ms: Some(400),
        since_ms: Some(350),
    });
    assert!(p.can_next(), "400 ms clip at 350 ms must unlock");

    // Zero-length clip counts as watched immediately.
    let mut pz = Player::new(&c).expect("player");
    pz.handle(&Input::Start);
    pz.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 0.0,
        duration_ms: Some(0),
        since_ms: Some(0),
    });
    assert!(pz.can_next(), "zero-length clip must count as watched");
}

#[test]
fn m112_f2_10_free_seekbar_past_window_or_exit_keeps_next_locked() {
    let make = |seekbar: &str, exit: bool| {
        let mut obj = serde_json::json!({
            "id": "v1",
            "timing": { "start_ms": 0, "end_ms": 5000 },
            "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
            "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
        });
        if exit {
            obj["timing"]["end_ms"] = serde_json::json!(10_000);
            obj["exit"] = serde_json::json!({ "effect": { "type": "fade" }, "duration_ms": 500 });
        }
        let json = serde_json::json!({
            "schema_version": 1,
            "id": "m112-f2-10",
            "title": "Seek Back Rule",
            "player": {
                "seekbar": seekbar,
                "next_requires": { "kind": "videos_watched" }
            },
            "scenes": [{
                "id": "sc1",
                "title": "Main",
                "slides": [{
                    "id": "s1",
                    "title": "S1",
                    "duration_ms": 10_000,
                    "objects": [obj]
                }]
            }]
        });
        Course::from_json(&json.to_string()).expect("course")
    };

    // Free seekbar + passed window: learner can seek back, Next stays locked.
    let c_free = make("free", false);
    let mut pf = Player::new(&c_free).expect("player");
    pf.handle(&Input::Start);
    pf.handle(&Input::PlayerSeek { ms: 5000 });
    assert!(
        !pf.can_next(),
        "scrubbing free seekbar past end_ms must not unlock Next"
    );

    // Free seekbar + finished exit: Next stays locked.
    let c_free_exit = make("free", true);
    let mut pfe = Player::new(&c_free_exit).expect("player");
    pfe.handle(&Input::Start);
    pfe.handle(&Input::PlayerSeek { ms: 10_000 });
    assert!(
        !pfe.can_next(),
        "scrubbing free seekbar past exit must not unlock Next"
    );

    // Locked seekbar + passed window: cannot seek back, releases Next.
    let c_locked = make("locked", false);
    let mut pl = Player::new(&c_locked).expect("player");
    pl.handle(&Input::Start);
    pl.handle(&Input::Tick { ms: 5000 });
    assert!(pl.can_next(), "unseekable passed window releases Next");
}

#[test]
fn m112_f2_16_resume_resets_wall_since_report_ms() {
    let c = m112_s3_video_course(serde_json::json!({
        "id": "v1",
        "kind": { "type": "video", "src": "assets/v1.mp4", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    // Accumulate 5s of wall time, pause, then resume -> wall_since_report_ms must be 0.
    p.handle(&Input::Tick { ms: 5000 });
    p.handle(&Input::PlayerPause);
    p.handle(&Input::PlayerResume);
    assert_eq!(
        p.state().video_watch_progress["s1"]["v1"].wall_since_report_ms,
        0.0,
        "resuming from PlayerPause must reset wall_since_report_ms"
    );
    // Jumping 5s right after resume must fail.
    p.handle(&Input::MediaTime {
        object: "v1".into(),
        at_ms: 5000.0,
        duration_ms: Some(10_000),
        since_ms: None,
    });
    assert!(
        !p.state().video_watch_progress["s1"]["v1"].at_frontier,
        "pre-pause tick must not leak across PlayerResume"
    );
}

#[test]
fn m112_f2_cc3_video_layout_key_separator_and_duplicate_slide_rejected() {
    // 1. Separator between id and src distinguishes ("ab","c") from ("a","bc").
    let mut c1 = m112_s3_video_course(serde_json::json!({
        "id": "ab",
        "kind": { "type": "video", "src": "c", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));
    c1.scenes[0].slides[0].triggers.clear();
    let mut c2 = m112_s3_video_course(serde_json::json!({
        "id": "a",
        "kind": { "type": "video", "src": "bc", "autoplay": true },
        "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
    }));
    c2.scenes[0].slides[0].triggers.clear();
    let mut p1 = Player::new(&c1).expect("p1");
    p1.handle(&Input::Start);
    let mut st = p1.state().clone();
    st.videos_watched
        .entry("s1".into())
        .or_default()
        .insert("ab".into());
    let saved = encode_suspend(&c1, &st);
    let decoded = decode_suspend(&c2, &saved).expect("decode cross-course");
    assert!(
        !decoded.videos_watched.contains_key("s1"),
        "id='ab',src='c' must not collide with id='a',src='bc' in video_layout_key"
    );

    // 2. Hostile cc3: section 12 with the same slide index twice is rejected.
    let mut c_two = c1.clone();
    c_two.scenes[0].slides[1].objects.push(
        serde_json::from_value(serde_json::json!({
            "id": "v2",
            "kind": { "type": "video", "src": "v2.mp4", "autoplay": true },
            "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 }
        }))
        .expect("v2"),
    );
    let mut p_two = Player::new(&c_two).expect("p_two");
    p_two.handle(&Input::Start);
    let mut st_two = p_two.state().clone();
    st_two
        .videos_watched
        .entry("s1".into())
        .or_default()
        .insert("ab".into());
    let valid_cc3 = encode_suspend(&c_two, &st_two);
    let b64 = valid_cc3.strip_prefix("cc3:").expect("cc3 prefix");
    let mut bytes = crate::suspend::decode_base64url_for_test(b64);
    // Last 6 bytes are section 12: [count=1, slide=0, key_lo, key_hi, byte_len=1, mask=1].
    let entry_start = bytes.len() - 5;
    let count_pos = bytes.len() - 6;
    assert_eq!(bytes[count_pos], 1, "expected 1 watched slide entry");
    bytes[count_pos] = 2;
    let dup_entry = bytes[entry_start..].to_vec();
    bytes.extend_from_slice(&dup_entry);
    let tampered = format!("cc3:{}", crate::suspend::encode_base64url_for_test(&bytes));
    assert!(
        matches!(
            decode_suspend(&c_two, &tampered),
            Err(crate::SuspendError::CorruptData)
        ),
        "duplicate slide index in cc3 section 12 must be rejected as CorruptData"
    );
}
