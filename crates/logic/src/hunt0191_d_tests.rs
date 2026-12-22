//! Break-it hunt M108 Area D: motion paths, effects and animations.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::Course;

use crate::{Input, Player, timeline_path_pose, timeline_triggered_paths};

/// An object with a `start_ms` path and a `timeline_reaches` trigger at the same
/// moment starting another path on it: the runtime starts the `start_ms` path
/// first and then processes the trigger, so the trigger path wins. The editor
/// timeline resolves the trigger before the `start_ms` path, so the start_ms
/// path wins and the editor shows a different pose from the player.
#[test]
fn hunt0191_d_timeline_trigger_and_start_path_same_time_pose_differs() {
    let course = Course::from_json(
        r##"{
          "schema_version": 1, "id": "c", "title": "C",
          "slide_size": { "w": 1000, "h": 600 },
          "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s", "title": "S", "duration_ms": 5000,
            "objects": [{
              "id": "a",
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
              "frame": { "x": 200, "y": 200, "w": 100, "h": 100 },
              "motion_paths": [
                { "id": "p_start", "start_ms": 1000, "duration_ms": 1000,
                  "easing": "linear", "points": [{ "x": 0, "y": 0 }, { "x": 100, "y": 0 }] },
                { "id": "p_trig", "duration_ms": 1000,
                  "easing": "linear", "points": [{ "x": 0, "y": 0 }, { "x": 0, "y": 100 }] }
              ]
            }],
            "triggers": [{
              "when": { "event": "timeline_reaches", "ms": 1000 },
              "action": { "action": "move_on_path", "object": "a", "path": "p_trig" }
            }]
          }] }]
        }"##,
    )
    .expect("course");
    let slide = course.slide("s").expect("slide").clone();
    let obj = slide.object("a").expect("object").0.clone();

    let paths = timeline_triggered_paths(&slide);
    let editor_paths = paths.get("a").unwrap_or(&obj.motion_paths);
    let editor_pose_1500 = timeline_path_pose(editor_paths, 1500, obj.frame);
    let editor_pose_2000 = timeline_path_pose(editor_paths, 2000, obj.frame);

    // Coarse ticks: Tick(1000) + Tick(500) + Tick(500).
    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 1000 });
    assert_eq!(
        player
            .state()
            .running_paths
            .get("a")
            .map(|r| r.path.id.as_str()),
        Some("p_trig"),
        "the player has the trigger path running at 1000 ms"
    );
    player.handle(&Input::Tick { ms: 500 });
    let player_pose_1500 = player.motion_pose(&obj);
    assert_eq!(
        editor_pose_1500.offset,
        (0.0, 50.0),
        "editor timeline at 1500 ms must follow p_trig"
    );
    assert_eq!(
        editor_pose_1500.offset, player_pose_1500.offset,
        "editor timeline ({:?}) must match the player ({:?}) at 1500 ms",
        editor_pose_1500.offset, player_pose_1500.offset
    );

    player.handle(&Input::Tick { ms: 500 });
    let player_pose_2000 = player.motion_pose(&obj);
    assert_eq!(
        editor_pose_2000.offset,
        (0.0, 100.0),
        "editor timeline at 2000 ms must follow p_trig"
    );
    assert_eq!(
        editor_pose_2000.offset, player_pose_2000.offset,
        "editor timeline ({:?}) must match the player ({:?}) at 2000 ms",
        editor_pose_2000.offset, player_pose_2000.offset
    );

    // Fine ticks: 10 x Tick(50) after 1000 ms (and another 10 x Tick(50) to 2000 ms).
    let mut fine = Player::new(&course).expect("player");
    fine.handle(&Input::Start);
    for _ in 0..20 {
        fine.handle(&Input::Tick { ms: 50 });
    }
    for _ in 0..10 {
        fine.handle(&Input::Tick { ms: 50 });
    }
    assert_eq!(
        fine.motion_pose(&obj).offset,
        editor_pose_1500.offset,
        "fine-tick player must match editor at 1500 ms"
    );
    for _ in 0..10 {
        fine.handle(&Input::Tick { ms: 50 });
    }
    assert_eq!(
        fine.motion_pose(&obj).offset,
        editor_pose_2000.offset,
        "fine-tick player must match editor at 2000 ms"
    );
}

/// Two ordinary `start_ms` paths at the same moment must not have their
/// displacements summed by `timeline_path_pose`: the second path replaces the
/// first at elapsed 0, so at 2000 ms only the second path's displacement applies.
#[test]
fn hunt0191_d_simultaneous_start_ms_paths_do_not_sum_in_timeline_path_pose() {
    let course = Course::from_json(
        r##"{
          "schema_version": 1, "id": "c", "title": "C",
          "slide_size": { "w": 1000, "h": 600 },
          "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s", "title": "S", "duration_ms": 5000,
            "objects": [{
              "id": "a",
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
              "frame": { "x": 200, "y": 200, "w": 100, "h": 100 },
              "motion_paths": [
                { "id": "p1", "start_ms": 1000, "duration_ms": 1000,
                  "easing": "linear", "points": [{ "x": 0, "y": 0 }, { "x": 100, "y": 0 }] },
                { "id": "p2", "start_ms": 1000, "duration_ms": 1000,
                  "easing": "linear", "points": [{ "x": 0, "y": 0 }, { "x": 0, "y": 100 }] }
              ]
            }]
          }] }]
        }"##,
    )
    .expect("course");
    let slide = course.slide("s").expect("slide");
    let obj = slide.object("a").expect("object").0;

    let pose = timeline_path_pose(&obj.motion_paths, 2000, obj.frame);
    assert_eq!(
        pose.offset,
        (0.0, 100.0),
        "simultaneous start_ms paths must not sum displacements: {:?}",
        pose.offset
    );
}

/// A trigger on an entrance completion starts a path at the end of the slide.
/// An object whose timing starts after the slide ends never enters and the
/// player never fires that completion; the timeline walk still fires it at the
/// slide duration and shows the triggered path.
#[test]
fn hunt0191_d_timeline_invented_entrance_completion_after_slide_end() {
    let course = Course::from_json(
        r##"{
          "schema_version": 1, "id": "c", "title": "C",
          "slide_size": { "w": 1000, "h": 600 },
          "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s", "title": "S", "duration_ms": 1000,
            "objects": [
              { "id": "late",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                "frame": { "x": 200, "y": 200, "w": 100, "h": 100 },
                "timing": { "start_ms": 5000 },
                "entrance": { "effect": { "type": "fade" }, "duration_ms": 500, "easing": "linear" } },
              { "id": "mover",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#445566" },
                "frame": { "x": 400, "y": 200, "w": 100, "h": 100 },
                "motion_paths": [{ "id": "p", "duration_ms": 1000,
                  "easing": "linear", "points": [{ "x": 0, "y": 0 }, { "x": 100, "y": 0 }] }] }
            ],
            "triggers": [{
              "when": { "event": "animation_completes", "object": "late" },
              "action": { "action": "move_on_path", "object": "mover", "path": "p" }
            }]
          }] }]
        }"##,
    )
    .expect("course");
    let slide = course.slide("s").expect("slide").clone();

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 1000 });
    assert!(
        player.state().running_paths.is_empty(),
        "the player never fires the completion of an object that starts at 5000 ms: {:?}",
        player.state().running_paths
    );

    let paths = timeline_triggered_paths(&slide);
    assert!(
        !paths.contains_key("mover"),
        "the editor timeline fires the never-starting entrance completion and starts `p`: {:?}",
        paths.get("mover")
    );
}

/// A motion path whose `start_ms` is the timeline's last millisecond never starts in
/// the player (`start_ms` at the duration is never reached), but the editor's
/// `timeline_path_pose` includes any path with `start_ms <= clock_ms`, so at the end
/// of the timeline the editor shows the object at the path's first point.
#[test]
fn hunt0191_d_timeline_path_starting_at_duration_moves_object_in_editor_only() {
    let course = Course::from_json(
        r##"{
          "schema_version": 1, "id": "c", "title": "C",
          "slide_size": { "w": 1000, "h": 600 },
          "scenes": [{ "id": "sc", "title": "S", "slides": [{
            "id": "s", "title": "S", "duration_ms": 1000,
            "objects": [{
              "id": "a",
              "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
              "frame": { "x": 200, "y": 200, "w": 100, "h": 100 },
              "motion_paths": [{
                "id": "p", "start_ms": 1000, "duration_ms": 1000, "easing": "linear",
                "points": [{ "x": 100, "y": 0 }, { "x": 0, "y": 0 }]
              }]
            }]
          }] }]
        }"##,
    )
    .expect("course");
    let slide = course.slide("s").expect("slide").clone();
    let obj = slide.object("a").expect("object").0.clone();

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 1000 });
    assert_eq!(
        player.motion_pose(&obj).offset,
        (0.0, 0.0),
        "the player never starts a path whose start_ms is the slide duration"
    );

    let editor = timeline_path_pose(&obj.motion_paths, 1000, obj.frame);
    assert_eq!(
        editor.offset,
        (0.0, 0.0),
        "the editor timeline starts the path at the slide end: {:?}",
        editor.offset
    );
}
