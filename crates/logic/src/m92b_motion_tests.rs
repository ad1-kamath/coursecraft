use coursecraft_course::{Course, Easing, MotionPath, MotionPathRestart, Point, Rect};

use crate::animation::timeline_path_pose;
use crate::{Input, Player, Value, decode_suspend, encode_suspend};

fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn path(id: &str, points: Vec<Point>, restart: MotionPathRestart) -> MotionPath {
    MotionPath {
        clock: Default::default(),
        id: id.into(),
        points,
        controls: Vec::new(),
        start_ms: None,
        duration_ms: 1000,
        easing: Easing::Linear,
        relative: true,
        orient: false,
        reverse: false,
        auto_reverse: false,
        restart,
        repeat: 1,
        speed_px_s: None,
    }
}

fn near(a: (f32, f32), b: (f32, f32), tol: f32) -> bool {
    (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol
}

fn offset(player: &Player<'_>, id: &str) -> (f32, f32) {
    player.sample_object(id).map_or((0.0, 0.0), |s| s.offset)
}

fn course_with_paths(paths: &[MotionPath]) -> Course {
    let mut paths = paths.to_vec();
    if !paths.iter().any(|p| p.id == "p2") {
        paths.push(path(
            "p2",
            vec![pt(0.0, 0.0), pt(0.0, 0.0)],
            MotionPathRestart::Stay,
        ));
    }
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m92b-motion",
        "title": "M92b motion",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [{ "name": "done", "value": 0.0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 60000,
                    "objects": [
                        {
                            "id": "o",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                            "frame": { "x": 200.0, "y": 200.0, "w": 100.0, "h": 100.0 },
                            "motion_paths": paths
                        },
                        { "id": "go", "kind": { "type": "button", "label": "Go" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } },
                        { "id": "go2", "kind": { "type": "button", "label": "Go 2" }, "frame": { "x": 10, "y": 60, "w": 100, "h": 40 } },
                        { "id": "next", "kind": { "type": "button", "label": "Next" }, "frame": { "x": 10, "y": 110, "w": 100, "h": 40 } },
                        { "id": "lb", "kind": { "type": "button", "label": "Box" }, "frame": { "x": 10, "y": 160, "w": 100, "h": 40 } }
                    ],
                    "triggers": [
                        { "when": { "event": "click", "object": "go" }, "action": { "action": "move_on_path", "object": "o", "path": "p" } },
                        { "when": { "event": "click", "object": "go2" }, "action": { "action": "move_on_path", "object": "o", "path": "p2" } },
                        { "when": { "event": "click", "object": "next" }, "action": { "action": "jump_to_slide", "target": { "id": "s2" } } },
                        { "when": { "event": "click", "object": "lb" }, "action": { "action": "lightbox_slide", "slide": "s-box" } },
                        {
                            "when": { "event": "animation_completes", "object": "o", "path": "p" },
                            "action": { "action": "set_variable", "variable": "done", "op": "add", "value": 1.0 }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "objects": [
                        { "id": "back", "kind": { "type": "button", "label": "Back" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } }
                    ],
                    "triggers": [
                        { "when": { "event": "click", "object": "back" }, "action": { "action": "jump_to_slide", "target": { "id": "s1" } } }
                    ]
                },
                { "id": "s-box", "title": "Box" }
            ]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

#[test]
fn m92b_t1_stay_ignores_starts_after_end_and_fires_no_completion() {
    let p = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::Stay,
    );
    let c = course_with_paths(&[p]);
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);

    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(near(offset(&player, "o"), (100.0, 0.0), 0.01));
    assert_eq!(player.variable("done"), Some(&Value::Number(1.0)));

    // Further starts after end are ignored: no movement, no running path, no completion event.
    for _ in 0..3 {
        player.handle(&Input::Click {
            object: "go".into(),
        });
        assert!(player.state().running_paths.is_empty());
        player.handle(&Input::Tick { ms: 1000 });
        assert!(near(offset(&player, "o"), (100.0, 0.0), 0.01));
        assert_eq!(player.variable("done"), Some(&Value::Number(1.0)));
    }
}

#[test]
fn m92b_t1_start_over_runs_from_home_with_same_end_every_time() {
    let p = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 50.0)],
        MotionPathRestart::StartOver,
    );
    let c = course_with_paths(&[p]);
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);

    for i in 1..=4 {
        player.handle(&Input::Click {
            object: "go".into(),
        });
        assert!(near(offset(&player, "o"), (0.0, 0.0), 0.01));
        player.handle(&Input::Tick { ms: 1000 });
        assert!(near(offset(&player, "o"), (100.0, 50.0), 0.01));
        assert_eq!(player.variable("done"), Some(&Value::Number(f64::from(i))));
    }
}

#[test]
fn m92b_t1_mid_trip_restart_returns_to_home_no_drift_relative_and_absolute() {
    // Relative path with orient: true.
    let mut rel = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0), pt(100.0, 100.0)],
        MotionPathRestart::Stay,
    );
    rel.orient = true;
    let c = course_with_paths(&[rel]);
    let rel_obj = c.slide("s1").and_then(|s| s.object("o")).expect("o").0;
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);

    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 750 });
    let mid = player.motion_pose(rel_obj);
    assert!(mid.offset.0 > 90.0 && mid.offset.1 > 40.0);
    assert!((mid.rotation_deg - 90.0).abs() < 0.01);

    // Mid-trip restart returns to home (0, 0) with rotation 0, not drifting from mid-trip pose.
    player.handle(&Input::Click {
        object: "go".into(),
    });
    let pose = player.motion_pose(rel_obj);
    assert!(near(pose.offset, (0.0, 0.0), 0.01));
    assert!(pose.rotation_deg.abs() < 0.01);

    player.handle(&Input::Tick { ms: 1000 });
    let final_rel = player.motion_pose(rel_obj);
    assert!(near(final_rel.offset, (100.0, 100.0), 0.01));
    assert!((final_rel.rotation_deg - 90.0).abs() < 0.01);
    assert_eq!(player.variable("done"), Some(&Value::Number(1.0)));

    // Absolute path (relative: false) with orient: true also restarts from home cleanly.
    let mut abs = path(
        "p",
        vec![pt(200.0, 200.0), pt(400.0, 200.0), pt(400.0, 300.0)],
        MotionPathRestart::StartOver,
    );
    abs.relative = false;
    abs.orient = true;
    let c_abs = course_with_paths(&[abs]);
    let abs_obj = c_abs.slide("s1").and_then(|s| s.object("o")).expect("o").0;
    let mut p_abs = Player::new(&c_abs).expect("player abs");
    p_abs.handle(&Input::Start);
    p_abs.handle(&Input::Click {
        object: "go".into(),
    });
    p_abs.handle(&Input::Tick { ms: 700 });
    let mid_abs = p_abs.motion_pose(abs_obj);
    assert!((mid_abs.rotation_deg - 90.0).abs() < 0.01);

    p_abs.handle(&Input::Click {
        object: "go".into(),
    });
    let restart_abs = p_abs.motion_pose(abs_obj);
    assert!(near(restart_abs.offset, (0.0, 0.0), 0.01));
    assert!(restart_abs.rotation_deg.abs() < 0.01);

    p_abs.handle(&Input::Tick { ms: 1000 });
    let final_abs = p_abs.motion_pose(abs_obj);
    assert!(near(final_abs.offset, (200.0, 100.0), 0.01));
    assert!((final_abs.rotation_deg - 90.0).abs() < 0.01);
    assert_eq!(p_abs.variable("done"), Some(&Value::Number(1.0)));
}

#[test]
fn m92b_t1_twenty_fast_restarts_end_exact_with_zero_drift() {
    for restart in [MotionPathRestart::Stay, MotionPathRestart::StartOver] {
        let p = path("p", vec![pt(0.0, 0.0), pt(120.0, 40.0)], restart);
        let c = course_with_paths(&[p]);
        let mut player = Player::new(&c).expect("player");
        player.handle(&Input::Start);

        for _ in 0..20 {
            player.handle(&Input::Click {
                object: "go".into(),
            });
            player.handle(&Input::Tick { ms: 150 });
        }
        player.handle(&Input::Tick { ms: 1000 });
        assert!(
            near(offset(&player, "o"), (120.0, 40.0), 1e-4),
            "restart {restart:?} drifted: {:?}",
            offset(&player, "o")
        );
        assert_eq!(player.variable("done"), Some(&Value::Number(1.0)));
    }
}

#[test]
fn m92b_t1_chaining_two_different_paths_still_continues() {
    let p1 = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::Stay,
    );
    let p2 = path(
        "p2",
        vec![pt(0.0, 0.0), pt(0.0, 80.0)],
        MotionPathRestart::Stay,
    );
    let c = course_with_paths(&[p1, p2]);
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);

    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(near(offset(&player, "o"), (100.0, 0.0), 0.01));

    // Different path `p2` records its own home at (100, 0) and continues from there.
    player.handle(&Input::Click {
        object: "go2".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(near(offset(&player, "o"), (100.0, 80.0), 0.01));

    // Re-triggering `p` or `p2` under `Stay` is ignored.
    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Click {
        object: "go2".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(near(offset(&player, "o"), (100.0, 80.0), 0.01));
}

#[test]
fn m92b_t1_auto_reverse_with_stay_runs_round_trip_every_time() {
    let mut p = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::Stay,
    );
    p.auto_reverse = true;
    let c = course_with_paths(&[p]);
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);

    for i in 1..=3 {
        player.handle(&Input::Click {
            object: "go".into(),
        });
        player.handle(&Input::Tick { ms: 1000 });
        assert!(near(offset(&player, "o"), (100.0, 0.0), 0.01));
        player.handle(&Input::Tick { ms: 1000 });
        assert!(near(offset(&player, "o"), (0.0, 0.0), 0.01));
        assert_eq!(player.variable("done"), Some(&Value::Number(f64::from(i))));
    }
}

#[test]
fn m92b_t1_continue_keeps_legacy_behaviour() {
    let p = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::Continue,
    );
    let c = course_with_paths(&[p]);
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);

    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(near(offset(&player, "o"), (100.0, 0.0), 0.01));

    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(near(offset(&player, "o"), (200.0, 0.0), 0.01));
}

#[test]
fn m92b_t1_slide_reentry_resets_home_and_finished_marks() {
    let p = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::Stay,
    );
    let c = course_with_paths(&[p]);
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);

    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert_eq!(player.variable("done"), Some(&Value::Number(1.0)));

    player.handle(&Input::Click {
        object: "next".into(),
    });
    player.handle(&Input::Click {
        object: "back".into(),
    });
    assert!(player.state().path_homes.is_empty());
    assert!(player.state().finished_paths.is_empty());

    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(near(offset(&player, "o"), (100.0, 0.0), 0.01));
    assert_eq!(player.variable("done"), Some(&Value::Number(2.0)));
}

#[test]
fn m92b_t1_lightbox_round_trip_saves_and_restores_home_and_finished() {
    let p = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::Stay,
    );
    let c = course_with_paths(&[p]);
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);

    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(!player.state().path_homes.is_empty());
    assert!(!player.state().finished_paths.is_empty());

    player.handle(&Input::Click {
        object: "lb".into(),
    });
    assert!(player.state().path_homes.is_empty());
    assert!(player.state().finished_paths.is_empty());

    player.handle(&Input::CloseLightbox);
    assert!(!player.state().path_homes.is_empty());
    assert!(!player.state().finished_paths.is_empty());

    // After closing lightbox, `p` is still marked finished under Stay.
    player.handle(&Input::Click {
        object: "go".into(),
    });
    assert!(player.state().running_paths.is_empty());
    assert_eq!(player.variable("done"), Some(&Value::Number(1.0)));
}

#[test]
fn m92b_t1_suspend_data_excludes_path_homes_and_finished_paths() {
    let p = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::Stay,
    );
    let c = course_with_paths(&[p]);
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(!player.state().path_homes.is_empty());
    assert!(!player.state().finished_paths.is_empty());

    let encoded = encode_suspend(&c, player.state());
    assert!(!encoded.contains("path_homes"));
    assert!(!encoded.contains("finished_paths"));

    let decoded = decode_suspend(&c, &encoded).expect("decode suspend");
    assert!(decoded.path_homes.is_empty());
    assert!(decoded.finished_paths.is_empty());
}

#[test]
fn m92b_t1_timeline_start_and_timeline_path_pose_follow_restart_rule() {
    let mut p1 = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::Stay,
    );
    p1.start_ms = Some(0);
    p1.duration_ms = 500;
    let mut p2 = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::Stay,
    );
    p2.start_ms = Some(1000);
    p2.duration_ms = 500;

    let frame = Rect {
        x: 200.0,
        y: 200.0,
        w: 100.0,
        h: 100.0,
    };
    let pose_at_1250 = timeline_path_pose(&[p1.clone(), p2], 1250, frame);
    assert!(near(pose_at_1250.offset, (100.0, 0.0), 0.01));

    // Also test StartOver on timeline: p2 restarts from p1's home (0, 0) instead of continuing to 200.
    let mut p1_so = p1.clone();
    p1_so.restart = MotionPathRestart::StartOver;
    let mut p2_so = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::StartOver,
    );
    p2_so.start_ms = Some(1000);
    p2_so.duration_ms = 500;
    let pose_so_1250 = timeline_path_pose(&[p1_so, p2_so], 1250, frame);
    assert!(near(pose_so_1250.offset, (50.0, 0.0), 0.01));

    // Layer hide + reset-revisit with timeline_path_pose agreement.
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m92b-layer",
        "title": "Layer timeline",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [{ "name": "done", "value": 0.0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    { "id": "show", "kind": { "type": "button", "label": "Show" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } },
                    { "id": "hide", "kind": { "type": "button", "label": "Hide" }, "frame": { "x": 10, "y": 60, "w": 100, "h": 40 } }
                ],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "duration_ms": 5000,
                    "revisit": "reset",
                    "objects": [{
                        "id": "lo",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#00FF00" },
                        "frame": { "x": 200.0, "y": 200.0, "w": 100.0, "h": 100.0 },
                        "motion_paths": [p1.clone()]
                    }]
                }],
                "triggers": [
                    { "when": { "event": "click", "object": "show" }, "action": { "action": "show_layer", "layer": "l1" } },
                    { "when": { "event": "click", "object": "hide" }, "action": { "action": "hide_layer", "layer": "l1" } },
                    {
                        "when": { "event": "animation_completes", "object": "lo", "path": "p" },
                        "action": { "action": "set_variable", "variable": "done", "op": "add", "value": 1.0 }
                    }
                ]
            }]
        }]
    });
    let c = Course::from_json(&json.to_string()).expect("valid layer course");
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Click {
        object: "show".into(),
    });
    player.handle(&Input::Tick { ms: 250 });
    let expected_mid = timeline_path_pose(&[p1.clone()], 250, frame);
    assert!(near(expected_mid.offset, (50.0, 0.0), 0.01));
    assert!(near(offset(&player, "lo"), expected_mid.offset, 0.01));

    player.handle(&Input::Tick { ms: 350 });
    assert!(near(offset(&player, "lo"), (100.0, 0.0), 0.01));
    assert_eq!(player.variable("done"), Some(&Value::Number(1.0)));

    // Hide and re-show with revisit: reset — `finished_paths` still marks "p" as finished on this
    // slide visit, so `Stay` ignores the timeline start and does not restart or re-fire completion.
    player.handle(&Input::Click {
        object: "hide".into(),
    });
    player.handle(&Input::Click {
        object: "show".into(),
    });
    player.handle(&Input::Tick { ms: 250 });
    assert!(player.state().running_paths.is_empty());
    assert!(near(offset(&player, "lo"), (100.0, 0.0), 0.01));

    player.handle(&Input::Tick { ms: 350 });
    assert!(near(offset(&player, "lo"), (100.0, 0.0), 0.01));
    assert_eq!(player.variable("done"), Some(&Value::Number(1.0)));
}

#[test]
fn m92b_t2_hover_start_stay_and_hover_end_move_to_start_never_drifts() {
    let p = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 40.0)],
        MotionPathRestart::Stay,
    );
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m92b-t2-hover",
        "title": "Hover",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "objects": [{
                    "id": "o",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                    "frame": { "x": 200.0, "y": 200.0, "w": 100.0, "h": 100.0 },
                    "motion_paths": [p]
                }],
                "triggers": [
                    { "when": { "event": "hover_start", "object": "o" }, "action": { "action": "move_on_path", "object": "o", "path": "p" } },
                    { "when": { "event": "hover_end", "object": "o" }, "action": { "action": "move_to_start", "object": "o", "duration_ms": 400, "easing": "linear" } }
                ]
            }]
        }]
    });
    let c = Course::from_json(&json.to_string()).expect("valid course");
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);

    // Full hover cycles.
    for _ in 0..5 {
        player.handle(&Input::HoverStart { object: "o".into() });
        player.handle(&Input::Tick { ms: 1000 });
        assert!(near(offset(&player, "o"), (100.0, 40.0), 0.01));
        player.handle(&Input::HoverEnd { object: "o".into() });
        player.handle(&Input::Tick { ms: 400 });
        assert!(near(offset(&player, "o"), (0.0, 0.0), 0.01));
    }

    // Fast mid-trip hovers interrupting both forward and return glides.
    for _ in 0..10 {
        player.handle(&Input::HoverStart { object: "o".into() });
        player.handle(&Input::Tick { ms: 250 });
        player.handle(&Input::HoverEnd { object: "o".into() });
        player.handle(&Input::Tick { ms: 120 });
    }
    // Finish with a full hover and return: still lands at exact path end and exact (0, 0).
    player.handle(&Input::HoverStart { object: "o".into() });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(near(offset(&player, "o"), (100.0, 40.0), 0.01));
    player.handle(&Input::HoverEnd { object: "o".into() });
    player.handle(&Input::Tick { ms: 400 });
    assert!(near(offset(&player, "o"), (0.0, 0.0), 0.01));
}

#[test]
fn m92b_t2_move_to_start_mid_trip_glides_offset_and_orient_rotation_to_zero() {
    let mut p = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0), pt(100.0, 100.0)],
        MotionPathRestart::Stay,
    );
    p.orient = true;
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m92b-t2-orient",
        "title": "Orient return",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "objects": [
                    {
                        "id": "o",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": 200.0, "y": 200.0, "w": 100.0, "h": 100.0 },
                        "motion_paths": [p]
                    },
                    { "id": "go", "kind": { "type": "button", "label": "Go" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } },
                    { "id": "ret", "kind": { "type": "button", "label": "Ret" }, "frame": { "x": 10, "y": 60, "w": 100, "h": 40 } }
                ],
                "triggers": [
                    { "when": { "event": "click", "object": "go" }, "action": { "action": "move_on_path", "object": "o", "path": "p" } },
                    { "when": { "event": "click", "object": "ret" }, "action": { "action": "move_to_start", "object": "o", "duration_ms": 500, "easing": "linear" } }
                ]
            }]
        }]
    });
    let c = Course::from_json(&json.to_string()).expect("valid course");
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Click {
        object: "go".into(),
    });
    // 750ms along a 2-leg 1000ms path: halfway down second leg (100, 50), rotated +90 deg.
    player.handle(&Input::Tick { ms: 750 });
    let mid = player.sample_object("o").expect("sample");
    assert!(near(mid.offset, (100.0, 50.0), 0.1));
    assert!((mid.rotation_deg - 90.0).abs() <= 0.5);

    player.handle(&Input::Click {
        object: "ret".into(),
    });
    assert!(player.state().running_paths.is_empty());
    assert!(player.state().running_returns.contains_key("o"));

    player.handle(&Input::Tick { ms: 250 });
    let half = player.sample_object("o").expect("sample half return");
    assert!(near(half.offset, (50.0, 25.0), 0.1));
    assert!((half.rotation_deg - 45.0).abs() <= 0.5);

    player.handle(&Input::Tick { ms: 250 });
    let end = player.sample_object("o").expect("sample end return");
    assert!(near(end.offset, (0.0, 0.0), 0.01));
    assert!(end.rotation_deg.abs() <= 0.01);
    assert!(player.state().running_returns.is_empty());
    assert!(player.state().object_offsets.is_empty());
    assert!(player.state().object_rotations.is_empty());
    assert!(player.state().path_homes.is_empty());
}

#[test]
fn m92b_t2_zero_duration_jumps_immediately_and_allows_stay_rerun() {
    let p = path(
        "p",
        vec![pt(0.0, 0.0), pt(80.0, 0.0)],
        MotionPathRestart::Stay,
    );
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m92b-t2-zero",
        "title": "Zero duration",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "objects": [
                    {
                        "id": "o",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": 200.0, "y": 200.0, "w": 100.0, "h": 100.0 },
                        "motion_paths": [p]
                    },
                    { "id": "go", "kind": { "type": "button", "label": "Go" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } },
                    { "id": "ret", "kind": { "type": "button", "label": "Ret" }, "frame": { "x": 10, "y": 60, "w": 100, "h": 40 } }
                ],
                "triggers": [
                    { "when": { "event": "click", "object": "go" }, "action": { "action": "move_on_path", "object": "o", "path": "p" } },
                    { "when": { "event": "click", "object": "ret" }, "action": { "action": "move_to_start", "object": "o", "duration_ms": 0 } }
                ]
            }]
        }]
    });
    let c = Course::from_json(&json.to_string()).expect("valid course");
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);

    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(near(offset(&player, "o"), (80.0, 0.0), 0.01));
    assert!(player.state().finished_paths.contains_key("o"));

    // Stay ignores another start before move_to_start.
    player.handle(&Input::Click {
        object: "go".into(),
    });
    assert!(player.state().running_paths.is_empty());

    // Zero-duration move_to_start jumps immediately and clears finished_paths.
    player.handle(&Input::Click {
        object: "ret".into(),
    });
    assert!(near(offset(&player, "o"), (0.0, 0.0), 0.01));
    assert!(player.state().running_returns.is_empty());
    assert!(!player.state().finished_paths.contains_key("o"));

    // Now the stay path can run again.
    player.handle(&Input::Click {
        object: "go".into(),
    });
    assert!(player.state().running_paths.contains_key("o"));
    player.handle(&Input::Tick { ms: 1000 });
    assert!(near(offset(&player, "o"), (80.0, 0.0), 0.01));
}

#[test]
fn m92b_t2_fires_no_animation_completes_event() {
    let p = path(
        "p",
        vec![pt(0.0, 0.0), pt(80.0, 0.0)],
        MotionPathRestart::Stay,
    );
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m92b-t2-no-event",
        "title": "No event",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [{ "name": "fired", "value": 0.0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "objects": [
                    {
                        "id": "o",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": 200.0, "y": 200.0, "w": 100.0, "h": 100.0 },
                        "motion_paths": [p]
                    },
                    { "id": "go", "kind": { "type": "button", "label": "Go" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } },
                    { "id": "ret", "kind": { "type": "button", "label": "Ret" }, "frame": { "x": 10, "y": 60, "w": 100, "h": 40 } }
                ],
                "triggers": [
                    { "when": { "event": "click", "object": "go" }, "action": { "action": "move_on_path", "object": "o", "path": "p" } },
                    { "when": { "event": "click", "object": "ret" }, "action": { "action": "move_to_start", "object": "o", "duration_ms": 200 } },
                    {
                        "when": { "event": "animation_completes", "object": "o" },
                        "action": { "action": "set_variable", "variable": "fired", "op": "add", "value": 1.0 }
                    }
                ]
            }]
        }]
    });
    let c = Course::from_json(&json.to_string()).expect("valid course");
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert_eq!(
        player.variable("fired"),
        Some(&Value::Number(0.0)),
        "path: None only matches entrance animations, not motion paths"
    );

    player.handle(&Input::Click {
        object: "ret".into(),
    });
    player.handle(&Input::Tick { ms: 200 });
    assert!(near(offset(&player, "o"), (0.0, 0.0), 0.01));
    assert_eq!(
        player.variable("fired"),
        Some(&Value::Number(0.0)),
        "move_to_start must not fire animation_completes"
    );
}

#[test]
fn m92b_t2_drag_offsets_preserved_unless_moved_by_path() {
    // 1. Freeform draggable keeps `object_positions`, only motion offset returns.
    let p = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::Stay,
    );
    let freeform_json = serde_json::json!({
        "schema_version": 1,
        "id": "m92b-t2-freeform",
        "title": "Freeform drag",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "objects": [
                    {
                        "id": "d",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 100.0, "h": 100.0 },
                        "drag": { "targets": ["t"], "snap": false, "return_on_miss": false },
                        "motion_paths": [p.clone()]
                    },
                    {
                        "id": "t",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#0000FF" },
                        "frame": { "x": 400.0, "y": 100.0, "w": 100.0, "h": 100.0 }
                    },
                    { "id": "go", "kind": { "type": "button", "label": "Go" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } },
                    { "id": "ret", "kind": { "type": "button", "label": "Ret" }, "frame": { "x": 10, "y": 60, "w": 100, "h": 40 } }
                ],
                "triggers": [
                    { "when": { "event": "click", "object": "go" }, "action": { "action": "move_on_path", "object": "d", "path": "p" } },
                    { "when": { "event": "click", "object": "ret" }, "action": { "action": "move_to_start", "object": "d", "duration_ms": 0 } }
                ]
            }]
        }]
    });
    let fc = Course::from_json(&freeform_json.to_string()).expect("valid freeform");
    let mut fp = Player::new(&fc).expect("player");
    fp.handle(&Input::Start);
    fp.handle(&Input::ObjectDropped {
        object: "d".into(),
        x: 420.0,
        y: 120.0,
    });
    let drag_pos = fp
        .state()
        .object_positions
        .get("d")
        .copied()
        .expect("drag_pos");
    fp.handle(&Input::Click {
        object: "go".into(),
    });
    fp.handle(&Input::Tick { ms: 1000 });
    assert!(near(
        offset(&fp, "d"),
        (drag_pos.0 + 100.0, drag_pos.1),
        0.01
    ));
    fp.handle(&Input::Click {
        object: "ret".into(),
    });
    assert!(near(offset(&fp, "d"), drag_pos, 0.01));
    assert!(!fp.state().object_offsets.contains_key("d"));
    assert_eq!(
        fp.state().object_positions.get("d").copied(),
        Some(drag_pos)
    );

    // 2. Graded drag-and-drop: drop-only item keeps its dropped `object_offsets`, whereas
    //    a graded drop item moved by a path returns to (0, 0) while keeping `drops`.
    let graded_json = serde_json::json!({
        "schema_version": 1,
        "id": "m92b-t2-graded",
        "title": "Graded drag",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "objects": [
                    {
                        "id": "card1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 }
                    },
                    {
                        "id": "card2",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#00FF00" },
                        "frame": { "x": 100.0, "y": 220.0, "w": 80.0, "h": 80.0 },
                        "motion_paths": [p]
                    },
                    {
                        "id": "box",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#0000FF" },
                        "frame": { "x": 500.0, "y": 100.0, "w": 120.0, "h": 120.0 }
                    },
                    { "id": "go2", "kind": { "type": "button", "label": "Go2" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } },
                    { "id": "ret1", "kind": { "type": "button", "label": "Ret1" }, "frame": { "x": 10, "y": 60, "w": 100, "h": 40 } },
                    { "id": "ret2", "kind": { "type": "button", "label": "Ret2" }, "frame": { "x": 10, "y": 110, "w": 100, "h": 40 } }
                ],
                "question": {
                    "kind": "drag_drop",
                    "prompt": "Match",
                    "choices": [],
                    "drag_items": [
                        { "item": "card1", "target": "box" },
                        { "item": "card2", "target": "box" }
                    ],
                    "drop_targets": ["box"],
                    "one_per_target": false
                },
                "triggers": [
                    { "when": { "event": "click", "object": "go2" }, "action": { "action": "move_on_path", "object": "card2", "path": "p" } },
                    { "when": { "event": "click", "object": "ret1" }, "action": { "action": "move_to_start", "object": "card1", "duration_ms": 0 } },
                    { "when": { "event": "click", "object": "ret2" }, "action": { "action": "move_to_start", "object": "card2", "duration_ms": 0 } }
                ]
            }]
        }]
    });
    let gc = Course::from_json(&graded_json.to_string()).expect("valid graded");
    let mut gp = Player::new(&gc).expect("player");
    gp.handle(&Input::Start);
    gp.handle(&Input::DragDropped {
        item: "card1".into(),
        target: Some("box".into()),
        x: 510.0,
        y: 110.0,
    });
    gp.handle(&Input::DragDropped {
        item: "card2".into(),
        target: Some("box".into()),
        x: 510.0,
        y: 110.0,
    });
    let card1_drop_offset = offset(&gp, "card1");
    assert_ne!(card1_drop_offset, (0.0, 0.0));

    // card1 was never moved by a path: move_to_start leaves its dropped offset and drop intact.
    gp.handle(&Input::Click {
        object: "ret1".into(),
    });
    assert!(near(offset(&gp, "card1"), card1_drop_offset, 0.01));
    assert_eq!(
        gp.state().drops.get("card1").map(String::as_str),
        Some("box")
    );

    // card2 was moved by a path: move_to_start returns its motion offset to (0, 0) while keeping drops.
    gp.handle(&Input::Click {
        object: "go2".into(),
    });
    gp.handle(&Input::Tick { ms: 1000 });
    gp.handle(&Input::Click {
        object: "ret2".into(),
    });
    assert!(near(offset(&gp, "card2"), (0.0, 0.0), 0.01));
    assert_eq!(
        gp.state().drops.get("card2").map(String::as_str),
        Some("box")
    );
}

#[test]
fn m92b_t2_next_wake_ms_and_pause_and_lightbox_and_suspend_for_return() {
    let p = path(
        "p",
        vec![pt(0.0, 0.0), pt(100.0, 0.0)],
        MotionPathRestart::Stay,
    );
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m92b-t2-wake",
        "title": "Wake Pause Lightbox Suspend",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 60000,
                    "objects": [
                        {
                            "id": "o",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                            "frame": { "x": 200.0, "y": 200.0, "w": 100.0, "h": 100.0 },
                            "motion_paths": [p]
                        },
                        { "id": "go", "kind": { "type": "button", "label": "Go" }, "frame": { "x": 10, "y": 10, "w": 100, "h": 40 } },
                        { "id": "ret", "kind": { "type": "button", "label": "Ret" }, "frame": { "x": 10, "y": 60, "w": 100, "h": 40 } },
                        { "id": "pause", "kind": { "type": "button", "label": "Pause" }, "frame": { "x": 10, "y": 110, "w": 100, "h": 40 } },
                        { "id": "resume", "kind": { "type": "button", "label": "Resume" }, "frame": { "x": 10, "y": 160, "w": 100, "h": 40 } },
                        { "id": "lb", "kind": { "type": "button", "label": "Box" }, "frame": { "x": 10, "y": 210, "w": 100, "h": 40 } }
                    ],
                    "triggers": [
                        { "when": { "event": "click", "object": "go" }, "action": { "action": "move_on_path", "object": "o", "path": "p" } },
                        { "when": { "event": "click", "object": "ret" }, "action": { "action": "move_to_start", "object": "o", "duration_ms": 400, "easing": "linear" } },
                        { "when": { "event": "click", "object": "pause" }, "action": { "action": "pause_timeline" } },
                        { "when": { "event": "click", "object": "resume" }, "action": { "action": "resume_timeline" } },
                        { "when": { "event": "click", "object": "lb" }, "action": { "action": "lightbox_slide", "slide": "s-box" } }
                    ]
                },
                { "id": "s-box", "title": "Box" }
            ]
        }]
    });
    let c = Course::from_json(&json.to_string()).expect("valid course");
    let mut player = Player::new(&c).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Click {
        object: "go".into(),
    });
    player.handle(&Input::Tick { ms: 1000 });
    assert!(near(offset(&player, "o"), (100.0, 0.0), 0.01));

    // Start return glide: next_wake_ms requests immediate frames (`Some(0)`).
    player.handle(&Input::Click {
        object: "ret".into(),
    });
    assert_eq!(player.next_wake_ms(), Some(0));

    // Pause timeline: return glide holds and next_wake_ms stops requesting immediate frames.
    player.handle(&Input::Click {
        object: "pause".into(),
    });
    player.handle(&Input::Tick { ms: 200 });
    assert!(near(offset(&player, "o"), (100.0, 0.0), 0.01));
    assert_ne!(player.next_wake_ms(), Some(0));

    // Resume and advance halfway.
    player.handle(&Input::Click {
        object: "resume".into(),
    });
    assert_eq!(player.next_wake_ms(), Some(0));
    player.handle(&Input::Tick { ms: 200 });
    assert!(near(offset(&player, "o"), (50.0, 0.0), 0.01));

    // Suspend data never stores running_returns.
    let encoded = encode_suspend(&c, player.state());
    let decoded = decode_suspend(&c, &encoded).expect("decode suspend");
    assert!(decoded.running_returns.is_empty());

    // Lightbox round trip saves and restores running_returns.
    player.handle(&Input::Click {
        object: "lb".into(),
    });
    assert!(player.state().running_returns.is_empty());
    player.handle(&Input::CloseLightbox);
    assert!(player.state().running_returns.contains_key("o"));
    assert!(near(offset(&player, "o"), (50.0, 0.0), 0.01));

    // Finish return glide.
    player.handle(&Input::Tick { ms: 200 });
    assert!(near(offset(&player, "o"), (0.0, 0.0), 0.01));
    assert!(player.state().running_returns.is_empty());
}
