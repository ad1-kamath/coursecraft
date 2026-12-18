//! M100 s17a: `next_wake_ms` / `next_wake_ms_with` wake scheduling for
//! timeline-started motion paths, question timing/entrance, watched clock
//! built-ins, and reduced-motion emphasis pruning.

use crate::{Input, Player};
use coursecraft_course::{Course, Value};

fn started(course: &Course) -> Player<'_> {
    let mut p = Player::new(course).expect("player");
    let _ = p.handle(&Input::Start);
    p
}

fn tick(p: &mut Player<'_>, ms: u32) {
    let _ = p.handle(&Input::Tick { ms });
}

fn offset_x(p: &Player<'_>, id: &str) -> f32 {
    p.sample_object(id).map_or(f32::NAN, |s| s.offset.0)
}

fn drive_by_wake_until<F>(p: &mut Player<'_>, max_steps: usize, mut stop: F) -> Vec<(u32, f32)>
where
    F: FnMut(&Player<'_>) -> bool,
{
    let mut trace = Vec::new();
    for _ in 0..max_steps {
        if stop(p) {
            break;
        }
        let Some(wake) = p.next_wake_ms() else {
            break;
        };
        let dt = if wake == 0 { 16 } else { wake };
        tick(p, dt);
        trace.push((p.state().base.ms, offset_x(p, "o")));
    }
    trace
}

fn base_motion_course(
    show_seekbar: bool,
    show_speed: bool,
    start_ms: u32,
    duration_ms: u32,
    auto_reverse: bool,
    extra_objects: Vec<serde_json::Value>,
) -> Course {
    let mut objects = vec![serde_json::json!({
        "id": "o",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
        "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
        "motion_paths": [{
            "id": "p",
            "start_ms": start_ms,
            "points": [{ "x": 0.0, "y": 0.0 }, { "x": 200.0, "y": 0.0 }],
            "duration_ms": duration_ms,
            "easing": "linear",
            "relative": true,
            "auto_reverse": auto_reverse
        }]
    })];
    objects.extend(extra_objects);

    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m100-s17a",
        "title": "M100 s17a",
        "slide_size": { "w": 1280, "h": 720 },
        "player": {
            "show_seekbar": show_seekbar,
            "show_speed": show_speed
        },
        "variables": [{ "name": "done", "value": 0.0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "objects": objects,
                "triggers": [{
                    "when": { "event": "animation_completes", "object": "o", "path": "p" },
                    "action": { "action": "set_variable", "variable": "done", "op": "add", "value": 1.0 }
                }]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

#[test]
fn m100_s17a_wake_at_zero_is_exact_start_with_and_without_other_timed_objects() {
    let c1 = base_motion_course(false, false, 2000, 1000, false, vec![]);
    let p1 = started(&c1);
    assert_eq!(p1.next_wake_ms(), Some(2000));

    let c2 = base_motion_course(
        false,
        false,
        2000,
        1000,
        false,
        vec![serde_json::json!({
            "id": "late",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#00FF00" },
            "frame": { "x": 10.0, "y": 10.0, "w": 40.0, "h": 40.0 },
            "timing": { "start_ms": 5000 }
        })],
    );
    let p2 = started(&c2);
    assert_eq!(p2.next_wake_ms(), Some(2000));

    let c3 = base_motion_course(
        false,
        false,
        2000,
        1000,
        false,
        vec![serde_json::json!({
            "id": "early",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#0000FF" },
            "frame": { "x": 10.0, "y": 10.0, "w": 40.0, "h": 40.0 },
            "timing": { "start_ms": 1000 }
        })],
    );
    let mut p3 = started(&c3);
    assert_eq!(p3.next_wake_ms(), Some(1000));
    tick(&mut p3, 1000);
    assert_eq!(p3.next_wake_ms(), Some(1000));

    // With seekbar visible, wake at t = 1950 is exact 50 ms (not rounded to 100 ms).
    let c_seek = base_motion_course(true, false, 2000, 1000, false, vec![]);
    let mut p_seek = started(&c_seek);
    tick(&mut p_seek, 1950);
    assert_eq!(p_seek.next_wake_ms(), Some(50));
}

#[test]
fn m100_s17a_wake_driven_loop_moves_smoothly_from_start_to_end() {
    let c = base_motion_course(false, false, 2000, 1000, false, vec![]);
    let mut p = started(&c);

    // Drive purely by next_wake_ms() until the motion path completes (t >= 3000).
    let trace = drive_by_wake_until(&mut p, 200, |p| p.state().base.ms >= 3000);
    assert!(
        trace.iter().any(|&(t, x)| t == 2000 && x == 0.0),
        "expected wake right at 2000 ms with object still at 0: {trace:?}"
    );
    let mid: Vec<(u32, f32)> = trace
        .iter()
        .copied()
        .filter(|&(t, _)| t > 2000 && t < 3000)
        .collect();
    assert!(
        mid.len() >= 10,
        "expected many smooth intermediate frames, got {mid:?}"
    );
    for w in mid.windows(2) {
        assert!(w[1].1 > w[0].1, "expected monotonic motion: {w:?}");
    }
    assert!(
        (offset_x(&p, "o") - 200.0).abs() < 0.01,
        "expected exact end pose 200.0, got {}",
        offset_x(&p, "o")
    );
    assert_eq!(p.variable("done"), Some(&Value::Number(1.0)));
    assert_eq!(p.next_wake_ms(), Some(60000 - p.state().base.ms));

    // auto_reverse: true stays Some(0) for the full 2 * duration_ms = 2000 ms.
    let c_rev = base_motion_course(false, false, 2000, 1000, true, vec![]);
    let mut p_rev = started(&c_rev);
    tick(&mut p_rev, 2000);
    assert_eq!(p_rev.next_wake_ms(), Some(0));
    tick(&mut p_rev, 1500);
    assert_eq!(p_rev.next_wake_ms(), Some(0));
    assert!(offset_x(&p_rev, "o") > 50.0);
    tick(&mut p_rev, 500);
    assert!(offset_x(&p_rev, "o").abs() < 0.01);
    assert_eq!(p_rev.variable("done"), Some(&Value::Number(1.0)));
    assert_eq!(p_rev.next_wake_ms(), Some(56000));

    // start_ms: Some(0) requests Some(0) immediately at t = 0.
    let c_zero = base_motion_course(false, false, 0, 1000, false, vec![]);
    let p_zero = started(&c_zero);
    assert_eq!(p_zero.next_wake_ms(), Some(0));

    // duration_ms: 1 (minimum valid) wakes at start_ms, finishes on next tick, then stops returning Some(0).
    let c_jump = base_motion_course(false, false, 2000, 1, false, vec![]);
    let mut p_jump = started(&c_jump);
    assert_eq!(p_jump.next_wake_ms(), Some(2000));
    tick(&mut p_jump, 2000);
    assert_eq!(p_jump.next_wake_ms(), Some(0));
    tick(&mut p_jump, 16);
    assert!((offset_x(&p_jump, "o") - 200.0).abs() < 0.01);
    assert_eq!(p_jump.variable("done"), Some(&Value::Number(1.0)));
    assert_eq!(p_jump.next_wake_ms(), Some(60000 - 2016));
}

#[test]
fn m100_s17a_reduced_motion_still_wakes_motion_path() {
    let c = base_motion_course(false, false, 2000, 1000, false, vec![]);
    let mut p = started(&c);
    p.set_reduced_motion(true);
    assert_eq!(p.next_wake_ms(), Some(2000));
    let trace = drive_by_wake_until(&mut p, 200, |p| p.state().base.ms >= 3100);
    assert!(
        trace.iter().filter(|&&(t, _)| t > 2000 && t < 3000).count() >= 10,
        "expected smooth motion under reduced_motion: {trace:?}"
    );
    assert!((offset_x(&p, "o") - 200.0).abs() < 0.01);

    // Moving-only emphasis ("spin") does NOT return Some(0) under reduced_motion,
    // while motion-free emphasis ("color_pulse") still wakes for one pass.
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m100-s17a-emph",
        "title": "Emphasis",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_seekbar": false },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 10000,
                "objects": [
                    {
                        "id": "spin_obj",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": 10.0, "y": 10.0, "w": 50.0, "h": 50.0 },
                        "emphasis": [{
                            "effect": { "type": "spin" },
                            "start_ms": 1000,
                            "duration_ms": 500,
                            "repeat": 2
                        }]
                    },
                    {
                        "id": "pulse_obj",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#00FF00" },
                        "frame": { "x": 80.0, "y": 10.0, "w": 50.0, "h": 50.0 },
                        "emphasis": [{
                            "effect": { "type": "color_pulse" },
                            "start_ms": 3000,
                            "duration_ms": 500,
                            "repeat": 3
                        }]
                    }
                ]
            }]
        }]
    });
    let c_emph = Course::from_json(&json.to_string()).expect("valid course");
    let mut p_emph = started(&c_emph);
    p_emph.set_reduced_motion(true);
    assert_eq!(p_emph.next_wake_ms(), Some(3000));
    tick(&mut p_emph, 1200);
    assert_ne!(p_emph.next_wake_ms(), Some(0));
    tick(&mut p_emph, 1800);
    assert_eq!(p_emph.next_wake_ms(), Some(0));
    // After one pass (3500 ms), reduced motion suppresses repeats 2 & 3.
    tick(&mut p_emph, 500);
    assert_eq!(p_emph.next_wake_ms(), Some(6500));
}

#[test]
fn m100_s17a_layer_master_and_grouped_motion_paths_wake_on_time() {
    // 1. Layer clock motion path
    let layer_json = serde_json::json!({
        "schema_version": 1,
        "id": "m100-s17a-layer",
        "title": "Layer",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_seekbar": false },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "triggers": [{
                    "when": { "event": "timeline_reaches", "ms": 500 },
                    "action": { "action": "show_layer", "layer": "l1" }
                }],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "duration_ms": 10000,
                    "objects": [{
                        "id": "lo",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
                        "motion_paths": [{
                            "id": "lp",
                            "start_ms": 1200,
                            "points": [{ "x": 0.0, "y": 0.0 }, { "x": 100.0, "y": 0.0 }],
                            "duration_ms": 500,
                            "easing": "linear",
                            "relative": true
                        }]
                    }]
                }]
            }]
        }]
    });
    let c_layer = Course::from_json(&layer_json.to_string()).expect("valid course");
    let mut p_layer = started(&c_layer);
    assert_eq!(p_layer.next_wake_ms(), Some(500));
    tick(&mut p_layer, 500);
    assert!(p_layer.state().visible_layers.iter().any(|l| l == "l1"));
    assert_eq!(p_layer.next_wake_ms(), Some(1200));
    tick(&mut p_layer, 1200);
    assert_eq!(p_layer.next_wake_ms(), Some(0));
    tick(&mut p_layer, 250);
    assert!((offset_x(&p_layer, "lo") - 50.0).abs() < 0.01);
    assert_eq!(p_layer.next_wake_ms(), Some(0));
    tick(&mut p_layer, 250);
    assert!((offset_x(&p_layer, "lo") - 100.0).abs() < 0.01);
    assert_ne!(p_layer.next_wake_ms(), Some(0));

    // 2. Master object motion path (resolved via Course::for_play())
    let master_json = serde_json::json!({
        "schema_version": 1,
        "id": "m100-s17a-master",
        "title": "Master",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_seekbar": false },
        "masters": [{
            "id": "m1",
            "title": "Master 1",
            "duration_ms": 60000,
            "objects": [{
                "id": "mo",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
                "motion_paths": [{
                    "id": "mp",
                    "start_ms": 2000,
                    "points": [{ "x": 0.0, "y": 0.0 }, { "x": 150.0, "y": 0.0 }],
                    "duration_ms": 1000,
                    "easing": "linear",
                    "relative": true
                }]
            }]
        }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "master": "m1",
                "duration_ms": 60000
            }]
        }]
    });
    let c_master_raw = Course::from_json(&master_json.to_string()).expect("valid course");
    let c_master = c_master_raw.for_play();
    let mut p_master = started(&c_master);
    assert_eq!(p_master.next_wake_ms(), Some(2000));
    tick(&mut p_master, 2000);
    assert_eq!(p_master.next_wake_ms(), Some(0));
    tick(&mut p_master, 500);
    assert!((offset_x(&p_master, "mo") - 75.0).abs() < 0.01);

    // 3. Grouped object motion path
    let group_json = serde_json::json!({
        "schema_version": 1,
        "id": "m100-s17a-group",
        "title": "Group",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_seekbar": false },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "groups": [{ "id": "g1" }],
                "objects": [{
                    "id": "go",
                    "group": "g1",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 80.0 },
                    "motion_paths": [{
                        "id": "gp",
                        "start_ms": 2000,
                        "points": [{ "x": 0.0, "y": 0.0 }, { "x": 120.0, "y": 0.0 }],
                        "duration_ms": 1000,
                        "easing": "linear",
                        "relative": true
                    }]
                }]
            }]
        }]
    });
    let c_group = Course::from_json(&group_json.to_string()).expect("valid course");
    let mut p_group = started(&c_group);
    assert_eq!(p_group.next_wake_ms(), Some(2000));
    tick(&mut p_group, 2000);
    assert_eq!(p_group.next_wake_ms(), Some(0));
    tick(&mut p_group, 500);
    assert!((offset_x(&p_group, "go") - 60.0).abs() < 0.01);
}

#[test]
fn m100_s17a_playback_speed_scales_motion_path_wake() {
    let c = base_motion_course(false, true, 2000, 1000, false, vec![]);

    let mut p2 = started(&c);
    let _ = p2.handle(&Input::SetSpeed { rate: 2.0 });
    assert_eq!(p2.next_wake_ms(), Some(1000));
    tick(&mut p2, 1000);
    assert_eq!(p2.state().base.ms, 2000);
    assert_eq!(p2.next_wake_ms(), Some(0));
    tick(&mut p2, 250);
    assert!((offset_x(&p2, "o") - 100.0).abs() < 0.01);

    let mut p_half = started(&c);
    let _ = p_half.handle(&Input::SetSpeed { rate: 0.5 });
    assert_eq!(p_half.next_wake_ms(), Some(4000));
    tick(&mut p_half, 4000);
    assert_eq!(p_half.state().base.ms, 2000);
    assert_eq!(p_half.next_wake_ms(), Some(0));
}

#[test]
fn m100_s17a_question_timing_and_entrance_wake_without_seekbar() {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m100-s17a-q",
        "title": "Question",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_seekbar": false },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "question": {
                    "kind": "multiple_choice",
                    "prompt": "Pick one",
                    "choices": [
                        { "id": "a", "text": "A", "correct": true },
                        { "id": "b", "text": "B", "correct": false }
                    ],
                    "timing": { "start_ms": 1500 },
                    "entrance": { "effect": { "type": "fade" }, "duration_ms": 500 }
                }
            }]
        }]
    });
    let c = Course::from_json(&json.to_string()).expect("valid course");
    let mut p = started(&c);
    assert_eq!(p.next_wake_ms(), Some(1500));
    tick(&mut p, 1500);
    assert_eq!(p.next_wake_ms(), Some(0));
    tick(&mut p, 250);
    assert_eq!(p.next_wake_ms(), Some(0));
    tick(&mut p, 250);
    assert_eq!(p.next_wake_ms(), Some(58000));
}

#[test]
fn m100_s17a_watched_clock_builtin_wakes_each_second_without_seekbar() {
    // 1. Slide.ElapsedMs at 1x and 2x
    let elapsed_json = serde_json::json!({
        "schema_version": 1,
        "id": "m100-s17a-elapsed",
        "title": "Elapsed",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_seekbar": false, "show_speed": true },
        "variables": [{ "name": "hits", "value": 0.0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "triggers": [{
                    "when": { "event": "variable_changes", "variable": "Slide.ElapsedMs" },
                    "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1.0 }
                }]
            }]
        }]
    });
    let c_elapsed = Course::from_json(&elapsed_json.to_string()).expect("valid course");
    let mut p = started(&c_elapsed);
    assert_eq!(p.next_wake_ms(), Some(1000));
    tick(&mut p, 1000);
    assert_eq!(p.variable("hits"), Some(&Value::Number(1.0)));

    let mut p2x = started(&c_elapsed);
    let _ = p2x.handle(&Input::SetSpeed { rate: 2.0 });
    assert_eq!(p2x.next_wake_ms(), Some(500));
    tick(&mut p2x, 500);
    assert_eq!(p2x.variable("hits"), Some(&Value::Number(1.0)));

    // 2. Slide.TimeSpentMs at 1x and 2x
    let spent_json = serde_json::json!({
        "schema_version": 1,
        "id": "m100-s17a-spent",
        "title": "Spent",
        "slide_size": { "w": 1280, "h": 720 },
        "player": { "show_seekbar": false, "show_speed": true },
        "variables": [{ "name": "hits", "value": 0.0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 60000,
                "triggers": [{
                    "when": { "event": "variable_changes", "variable": "Slide.TimeSpentMs" },
                    "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1.0 }
                }]
            }]
        }]
    });
    let c_spent = Course::from_json(&spent_json.to_string()).expect("valid course");
    let mut ps = started(&c_spent);
    assert_eq!(ps.next_wake_ms(), Some(1000));
    tick(&mut ps, 1000);
    assert_eq!(ps.variable("hits"), Some(&Value::Number(1.0)));

    let mut ps2x = started(&c_spent);
    let _ = ps2x.handle(&Input::SetSpeed { rate: 2.0 });
    assert_eq!(ps2x.next_wake_ms(), Some(500));
    tick(&mut ps2x, 500);
    assert_eq!(ps2x.variable("hits"), Some(&Value::Number(1.0)));
}
