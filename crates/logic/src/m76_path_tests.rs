//! M76: curved motion paths, orient, reverse and auto-reverse in the runtime.

use crate::{Input, PathPose, Player, resting_pose, sample_motion_path, sample_motion_pose};
use coursecraft_course::{Course, Easing, MotionPath, Point, Rect, Value};

const FRAME: Rect = Rect {
    x: 200.0,
    y: 200.0,
    w: 100.0,
    h: 100.0,
};

fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn path(points: Vec<Point>) -> MotionPath {
    MotionPath {
        clock: Default::default(),
        start_ms: None,
        id: "p".into(),
        points,
        controls: Vec::new(),
        duration_ms: 1000,
        easing: Easing::Linear,
        relative: true,
        orient: false,
        reverse: false,
        auto_reverse: false,
        restart: Default::default(),
        repeat: 1,
        speed_px_s: None,
    }
}

/// A quarter circle from (0, 0) to (100, 100) around (0, 100), heading right, then down.
fn quarter_circle() -> MotionPath {
    let k = 55.228_47;
    let mut p = path(vec![pt(0.0, 0.0), pt(100.0, 100.0)]);
    p.controls = vec![Some([pt(k, 0.0), pt(100.0, 100.0 - k)])];
    p
}

fn right_then_down() -> MotionPath {
    path(vec![pt(0.0, 0.0), pt(100.0, 0.0), pt(100.0, 100.0)])
}

fn pose(p: &MotionPath, ms: u32) -> PathPose {
    sample_motion_pose(p, ms, (0.0, 0.0), 0.0, FRAME)
}

fn near(a: (f32, f32), b: (f32, f32), tol: f32) -> bool {
    (a.0 - b.0).abs() <= tol && (a.1 - b.1).abs() <= tol
}

fn course(paths: &[MotionPath]) -> Course {
    // The `go2` trigger needs a `p2` path: a still one unless the test brings its own.
    let mut paths = paths.to_vec();
    if !paths.iter().any(|p| p.id == "p2") {
        let mut p2 = path(vec![pt(0.0, 0.0), pt(0.0, 0.0)]);
        p2.id = "p2".into();
        paths.push(p2);
    }
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m76-paths",
        "title": "M76 paths",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [{ "name": "n", "value": 0.0 }],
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
                        { "id": "lb", "kind": { "type": "button", "label": "Box" }, "frame": { "x": 10, "y": 110, "w": 100, "h": 40 } }
                    ],
                    "triggers": [
                        { "when": { "event": "click", "object": "go" }, "action": { "action": "move_on_path", "object": "o", "path": "p" } },
                        { "when": { "event": "click", "object": "go2" }, "action": { "action": "move_on_path", "object": "o", "path": "p2" } },
                        { "when": { "event": "click", "object": "lb" }, "action": { "action": "lightbox_slide", "slide": "s-box" } },
                        {
                            "when": { "event": "animation_completes", "object": "o", "path": "p" },
                            "action": { "action": "set_variable", "variable": "n", "op": "add", "value": 1.0 }
                        }
                    ]
                },
                { "id": "s2", "title": "Slide 2" },
                { "id": "s-box", "title": "Box" }
            ]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn started(course: &Course) -> Player<'_> {
    let mut p = Player::new(course).expect("player");
    let _ = p.handle(&Input::Start);
    p
}

fn rotation(p: &Player<'_>) -> f32 {
    p.sample_object("o").map_or(f32::NAN, |s| s.rotation_deg)
}

fn n<'a>(p: &'a Player<'_>) -> Option<&'a Value> {
    p.variable("n")
}

fn tick(p: &mut Player<'_>, ms: u32) {
    let _ = p.handle(&Input::Tick { ms });
}

#[test]
fn straight_path_samples_as_before() {
    let p = right_then_down();
    let expected = [
        (0, (0.0, 0.0)),
        (250, (50.0, 0.0)),
        (500, (100.0, 0.0)),
        (1000, (100.0, 100.0)),
    ];
    for (ms, want) in expected {
        assert_eq!(sample_motion_path(&p, ms, (0.0, 0.0), FRAME), want, "{ms}");
        assert_eq!(pose(&p, ms).offset, want, "{ms}");
        assert_eq!(pose(&p, ms).rotation_deg, 0.0, "no orient, no rotation");
    }
    // Absolute paths still subtract the frame.
    let mut abs = p.clone();
    abs.relative = false;
    assert_eq!(
        sample_motion_path(&abs, 250, (7.0, 7.0), FRAME),
        (50.0 - 200.0, -200.0)
    );
}

#[test]
fn curved_path_passes_the_curve_midpoint() {
    let p = quarter_circle();
    // The quarter circle's point at half its length: 45° round from the start.
    let half = std::f32::consts::FRAC_1_SQRT_2 * 100.0;
    let want = (half, 100.0 - half);
    let got = pose(&p, 500).offset;
    assert!(near(got, want, 1.0), "{got:?} vs {want:?}");
    assert_eq!(pose(&p, 1000).offset, (100.0, 100.0));
    assert_eq!(pose(&p, 0).offset, (0.0, 0.0));
}

#[test]
fn reverse_starts_at_the_last_point() {
    let mut p = right_then_down();
    p.reverse = true;
    assert_eq!(pose(&p, 0).offset, (100.0, 100.0));
    assert_eq!(pose(&p, 250).offset, (100.0, 50.0));
    assert_eq!(pose(&p, 1000).offset, (0.0, 0.0));
    let rest = resting_pose(&p, (0.0, 0.0), 0.0, FRAME);
    assert_eq!(rest.offset, (0.0, 0.0));
}

#[test]
fn auto_reverse_returns_and_completes_after_twice_the_duration() {
    let mut p = right_then_down();
    p.auto_reverse = true;
    assert_eq!(pose(&p, 1000).offset, (100.0, 100.0));
    assert_eq!(pose(&p, 1500).offset, (100.0, 0.0));
    assert_eq!(pose(&p, 2000).offset, (0.0, 0.0));
    assert_eq!(resting_pose(&p, (0.0, 0.0), 0.0, FRAME).offset, (0.0, 0.0));

    let c = course(&[p]);
    let mut player = started(&c);
    let _ = player.handle(&Input::Click {
        object: "go".into(),
    });
    tick(&mut player, 1000);
    assert_eq!(
        n(&player),
        Some(&Value::Number(0.0)),
        "not done at the far end"
    );
    assert!(player.state().running_paths.contains_key("o"));
    tick(&mut player, 999);
    assert_eq!(n(&player), Some(&Value::Number(0.0)));
    tick(&mut player, 1);
    assert_eq!(
        n(&player),
        Some(&Value::Number(1.0)),
        "done after the return"
    );
    assert!(player.state().running_paths.is_empty());
    assert_eq!(player.state().object_offsets.get("o"), Some(&(0.0, 0.0)));
    tick(&mut player, 3000);
    assert_eq!(n(&player), Some(&Value::Number(1.0)), "fires once");
}

#[test]
fn orient_turns_with_the_tangent() {
    let mut p = right_then_down();
    p.orient = true;
    assert_eq!(pose(&p, 0).rotation_deg, 0.0);
    assert!((pose(&p, 250).rotation_deg).abs() < 1e-3);
    assert!((pose(&p, 750).rotation_deg - 90.0).abs() < 1e-3);
    assert!((pose(&p, 1000).rotation_deg - 90.0).abs() < 1e-3);
    // It starts from the rotation the object had.
    let from = sample_motion_pose(&p, 1000, (0.0, 0.0), 30.0, FRAME);
    assert!((from.rotation_deg - 120.0).abs() < 1e-3);
    // Reverse travels up then left: the turn is the other way, and it starts unturned.
    p.reverse = true;
    assert!((pose(&p, 0).rotation_deg).abs() < 1e-3);
    assert!((pose(&p, 1000).rotation_deg + 90.0).abs() < 1e-3);
}

#[test]
fn orient_keeps_forward_direction_on_the_way_back() {
    for reverse in [false, true] {
        let mut p = quarter_circle();
        p.orient = true;
        p.auto_reverse = true;
        p.reverse = reverse;
        let mut last = pose(&p, 0).rotation_deg;
        assert!(last.abs() < 1e-3);
        let mut ms = 0;
        while ms < 2100 {
            ms += 16;
            let now = pose(&p, ms).rotation_deg;
            assert!(
                (now - last).abs() <= 10.0,
                "reverse {reverse}: jump {last} -> {now} at {ms} ms"
            );
            last = now;
        }
        let far = pose(&p, 1000).rotation_deg;
        assert!(far.abs() > 80.0, "turned at the far end: {far}");
        assert!(pose(&p, 2000).rotation_deg.abs() < 4.0, "back at the start");
    }
}

#[test]
fn orient_rotation_rests_after_the_end_and_clears_on_slide_entry() {
    let mut p = right_then_down();
    p.orient = true;
    let c = course(&[p]);
    let mut player = started(&c);
    assert_eq!(rotation(&player), 0.0);
    let _ = player.handle(&Input::Click {
        object: "go".into(),
    });
    tick(&mut player, 750);
    assert!((rotation(&player) - 90.0).abs() < 1e-3);
    tick(&mut player, 750);
    assert!(player.state().running_paths.is_empty());
    assert_eq!(player.state().object_rotations.get("o"), Some(&90.0));
    assert!((rotation(&player) - 90.0).abs() < 1e-3, "rotation stays");
    let obj = c.slide("s1").and_then(|s| s.object("o")).map(|(o, _)| o);
    let rest = obj.map(|o| player.motion_pose(o));
    assert_eq!(
        rest,
        Some(PathPose {
            offset: (100.0, 100.0),
            rotation_deg: 90.0
        })
    );

    let _ = player.handle(&Input::Next);
    assert!(player.state().object_rotations.is_empty());
    let _ = player.handle(&Input::Previous);
    assert!(player.state().object_rotations.is_empty());
    assert_eq!(rotation(&player), 0.0, "cleared on slide entry");
}

#[test]
fn lightbox_restores_path_rotation() {
    let mut p = right_then_down();
    p.orient = true;
    let c = course(&[p]);
    let mut player = started(&c);
    let _ = player.handle(&Input::Click {
        object: "go".into(),
    });
    tick(&mut player, 1000);
    assert_eq!(player.state().object_rotations.get("o"), Some(&90.0));
    let _ = player.handle(&Input::Click {
        object: "lb".into(),
    });
    assert!(player.lightbox_open());
    assert!(player.state().object_rotations.is_empty());
    let _ = player.handle(&Input::CloseLightbox);
    assert!(!player.lightbox_open());
    assert_eq!(player.state().object_rotations.get("o"), Some(&90.0));
    assert!((rotation(&player) - 90.0).abs() < 1e-3);
}

#[test]
fn next_path_starts_from_rested_rotation() {
    let mut p = right_then_down();
    p.orient = true;
    let mut p2 = path(vec![pt(0.0, 0.0), pt(-50.0, 0.0)]);
    p2.id = "p2".into();
    let c = course(&[p, p2]);
    let mut player = started(&c);
    let _ = player.handle(&Input::Click {
        object: "go".into(),
    });
    tick(&mut player, 1000);
    let _ = player.handle(&Input::Click {
        object: "go2".into(),
    });
    let running = player.state().running_paths.get("o");
    assert_eq!(running.map(|r| r.from_rotation), Some(90.0));
    assert_eq!(running.map(|r| r.from), Some((100.0, 100.0)));
    tick(&mut player, 500);
    assert!((rotation(&player) - 90.0).abs() < 1e-3, "kept while moving");
    tick(&mut player, 500);
    assert!(player.state().running_paths.is_empty());
    assert_eq!(player.state().object_rotations.get("o"), Some(&90.0));
    assert_eq!(player.state().object_offsets.get("o"), Some(&(50.0, 100.0)));
}

// Motion paths that start by themselves on the object's timeline (`start_ms`).

fn offset(p: &Player<'_>) -> (f32, f32) {
    p.sample_object("o")
        .map_or((f32::NAN, f32::NAN), |s| s.offset)
}

#[test]
fn a_timeline_path_starts_at_its_start_time_and_fires_its_completion() {
    let mut mp = path(vec![pt(0.0, 0.0), pt(100.0, 0.0)]);
    mp.start_ms = Some(1000);
    let c = course(&[mp]);
    let mut p = started(&c);
    tick(&mut p, 500);
    assert!(near(offset(&p), (0.0, 0.0), 0.01), "still before its start");
    tick(&mut p, 1000);
    // 1500 ms on the clock: half-way.
    assert!(near(offset(&p), (50.0, 0.0), 0.5), "{:?}", offset(&p));
    tick(&mut p, 600);
    assert!(near(offset(&p), (100.0, 0.0), 0.01), "rests at the end");
    assert_eq!(
        n(&p),
        Some(&Value::Number(1.0)),
        "animation_completes fired once"
    );
    tick(&mut p, 5000);
    assert_eq!(n(&p), Some(&Value::Number(1.0)), "and only once");
}

#[test]
fn a_timeline_path_at_zero_starts_with_the_slide_and_chains_with_the_next() {
    let mut a = path(vec![pt(0.0, 0.0), pt(100.0, 0.0)]);
    a.start_ms = Some(0);
    let mut b = path(vec![pt(0.0, 0.0), pt(0.0, 100.0)]);
    b.id = "p2".into();
    b.start_ms = Some(2000);
    let c = course(&[a.clone(), b.clone()]);
    let mut p = started(&c);
    tick(&mut p, 250);
    assert!(near(offset(&p), (25.0, 0.0), 0.5), "{:?}", offset(&p));
    tick(&mut p, 2250);
    // 2500 ms: the second path is half-way, from where the first left the object.
    assert!(near(offset(&p), (100.0, 50.0), 0.5), "{:?}", offset(&p));
    // The editor's stateless pose agrees with the player at the same clock.
    let pose = crate::timeline_path_pose(&[a, b], 2500, FRAME);
    assert!(near(pose.offset, (100.0, 50.0), 0.5), "{:?}", pose.offset);
}

#[test]
fn a_path_without_a_start_waits_for_its_trigger() {
    let c = course(&[path(vec![pt(0.0, 0.0), pt(100.0, 0.0)])]);
    let mut p = started(&c);
    tick(&mut p, 5000);
    assert!(near(offset(&p), (0.0, 0.0), 0.01));
    assert!(
        crate::timeline_path_pose(&c.scenes[0].slides[0].objects[0].motion_paths, 5000, FRAME)
            .offset
            == (0.0, 0.0)
    );
}

#[test]
fn a_chained_timeline_path_is_drawn_from_where_the_one_before_leaves_the_object() {
    let mut a = path(vec![pt(0.0, 0.0), pt(100.0, 0.0)]);
    a.start_ms = Some(0);
    let mut b = path(vec![pt(0.0, 0.0), pt(0.0, 100.0)]);
    b.id = "p2".into();
    b.start_ms = Some(2000);
    let trigger_only = path(vec![pt(0.0, 0.0), pt(50.0, 0.0)]);
    let paths = [b, a, trigger_only];
    assert!(near(
        crate::timeline_path_from(&paths, 1, FRAME).offset,
        (0.0, 0.0),
        0.01
    ));
    assert!(near(
        crate::timeline_path_from(&paths, 0, FRAME).offset,
        (100.0, 0.0),
        0.01
    ));
    assert!(near(
        crate::timeline_path_from(&paths, 2, FRAME).offset,
        (0.0, 0.0),
        0.01
    ));
    assert!(near(
        crate::timeline_path_from(&paths, 9, FRAME).offset,
        (0.0, 0.0),
        0.01
    ));
}
