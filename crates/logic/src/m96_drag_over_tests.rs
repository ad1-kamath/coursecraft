//! M96 T8: `drag_over` built-in state on drop targets for graded and freeform drags.

use coursecraft_course::Course;
use serde_json::json;

use crate::{Effect, Input, Player, decode_suspend, encode_suspend};

fn graded_drag_drop_course() -> Course {
    let c = json!({
        "schema_version": 1,
        "id": "m96t8-graded",
        "title": "T8 Graded",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "revisit": "resume",
                "objects": [
                    {
                        "id": "item1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                        "frame": { "x": 20, "y": 20, "w": 60, "h": 40 },
                        "states": [
                            { "name": "drop_correct", "fill": "#11AA44" },
                            { "name": "drop_incorrect", "fill": "#CC3333" }
                        ],
                        "initial_state": "normal"
                    },
                    {
                        "id": "t1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#DDDDDD" },
                        "frame": { "x": 200, "y": 20, "w": 120, "h": 80 },
                        "states": [
                            { "name": "drag_over", "fill": "#DDEEFF" },
                            { "name": "visited", "fill": "#CCCCCC" }
                        ],
                        "initial_state": "normal"
                    },
                    {
                        "id": "t2",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#DDDDDD" },
                        "frame": { "x": 400, "y": 20, "w": 120, "h": 80 },
                        "states": [
                            { "name": "drag_over", "fill": "#DDEEFF" }
                        ],
                        "initial_state": "normal"
                    },
                    {
                        "id": "t_no_state",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" },
                        "frame": { "x": 200, "y": 140, "w": 120, "h": 80 },
                        "initial_state": "normal"
                    },
                    {
                        "id": "t_disabled",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" },
                        "frame": { "x": 400, "y": 140, "w": 120, "h": 80 },
                        "states": [
                            { "name": "drag_over", "fill": "#DDEEFF" },
                            { "name": "disabled", "fill": "#999999" }
                        ],
                        "initial_state": "disabled"
                    },
                    {
                        "id": "t_hidden",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#EEEEEE" },
                        "frame": { "x": 600, "y": 140, "w": 120, "h": 80 },
                        "states": [
                            { "name": "drag_over", "fill": "#DDEEFF" }
                        ],
                        "initial_state": "hidden"
                    }
                ],
                "question": {
                    "kind": "drag_drop",
                    "prompt": "Match",
                    "choices": [],
                    "drag_items": [
                        { "item": "item1", "target": "t1" }
                    ],
                    "drop_targets": ["t1", "t2", "t_no_state", "t_disabled", "t_hidden"]
                },
                "triggers": [{
                    "when": { "event": "click", "object": "t1" },
                    "action": { "action": "change_state", "object": "t1", "state": "visited" }
                }]
            }, {
                "id": "s2",
                "title": "Slide 2",
                "objects": []
            }]
        }]
    });
    Course::from_json(&c.to_string()).expect("valid graded drag_drop course")
}

fn freeform_drag_course() -> Course {
    let c = json!({
        "schema_version": 1,
        "id": "m96t8-freeform",
        "title": "T8 Freeform",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [
                    {
                        "id": "box",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                        "frame": { "x": 20, "y": 20, "w": 60, "h": 40 },
                        "drag": { "targets": ["t1", "t2"] }
                    },
                    {
                        "id": "t1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#DDDDDD" },
                        "frame": { "x": 200, "y": 20, "w": 120, "h": 80 },
                        "states": [{ "name": "drag_over", "fill": "#DDEEFF" }],
                        "initial_state": "normal"
                    },
                    {
                        "id": "t2",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#DDDDDD" },
                        "frame": { "x": 400, "y": 20, "w": 120, "h": 80 },
                        "states": [{ "name": "drag_over", "fill": "#DDEEFF" }],
                        "initial_state": "normal"
                    },
                    {
                        "id": "other",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" },
                        "frame": { "x": 600, "y": 20, "w": 120, "h": 80 },
                        "states": [{ "name": "drag_over", "fill": "#DDEEFF" }],
                        "initial_state": "normal"
                    }
                ]
            }]
        }]
    });
    Course::from_json(&c.to_string()).expect("valid freeform drag course")
}

#[test]
fn m96_t8_drag_over_enter_and_leave_graded() {
    let course = graded_drag_drop_course();
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);

    // Enter drag_over on t1 from normal.
    let enter = p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t1".into()),
    });
    assert!(enter.iter().any(|e| matches!(
        e,
        Effect::StateChanged { object, state } if object == "t1" && state == "drag_over"
    )));
    assert_eq!(p.object_state("t1"), Some("drag_over"));

    // Leave returns t1 to normal.
    let leave = p.handle(&Input::DragOver {
        item: "item1".into(),
        target: None,
    });
    assert!(leave.iter().any(|e| matches!(
        e,
        Effect::StateChanged { object, state } if object == "t1" && state == "normal"
    )));
    assert_eq!(p.object_state("t1"), Some("normal"));

    // Setting t1 to visited via click trigger, then dragging over and leaving restores visited.
    p.handle(&Input::Click {
        object: "t1".into(),
    });
    assert_eq!(p.object_state("t1"), Some("visited"));
    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t1".into()),
    });
    assert_eq!(p.object_state("t1"), Some("drag_over"));
    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: None,
    });
    assert_eq!(p.object_state("t1"), Some("visited"));
}

#[test]
fn m96_t8_drag_over_drop_restores_before_drop_correct_and_incorrect() {
    let course = graded_drag_drop_course();
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);

    // Correct target drop: t1 leaves drag_over BEFORE item1 becomes drop_correct.
    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t1".into()),
    });
    assert_eq!(p.object_state("t1"), Some("drag_over"));

    let drop_correct = p.handle(&Input::DragDropped {
        item: "item1".into(),
        target: Some("t1".into()),
        x: 220.0,
        y: 30.0,
    });
    let state_changes: Vec<(&str, &str)> = drop_correct
        .iter()
        .filter_map(|e| match e {
            Effect::StateChanged { object, state } => Some((object.as_str(), state.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        state_changes,
        vec![("t1", "normal"), ("item1", "drop_correct")]
    );
    assert_eq!(p.object_state("t1"), Some("normal"));
    assert_eq!(p.object_state("item1"), Some("drop_correct"));

    // Incorrect target drop: t2 leaves drag_over BEFORE item1 becomes drop_incorrect.
    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t2".into()),
    });
    assert_eq!(p.object_state("t2"), Some("drag_over"));

    let drop_incorrect = p.handle(&Input::DragDropped {
        item: "item1".into(),
        target: Some("t2".into()),
        x: 420.0,
        y: 30.0,
    });
    let state_changes: Vec<(&str, &str)> = drop_incorrect
        .iter()
        .filter_map(|e| match e {
            Effect::StateChanged { object, state } => Some((object.as_str(), state.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        state_changes,
        vec![("t2", "normal"), ("item1", "drop_incorrect")]
    );
    assert_eq!(p.object_state("t2"), Some("normal"));
    assert_eq!(p.object_state("item1"), Some("drop_incorrect"));
}

#[test]
fn m96_t8_drag_over_switches_between_two_targets() {
    let course = graded_drag_drop_course();
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);

    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t1".into()),
    });
    assert_eq!(p.object_state("t1"), Some("drag_over"));
    assert_eq!(p.object_state("t2"), Some("normal"));

    let switch = p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t2".into()),
    });
    let state_changes: Vec<(&str, &str)> = switch
        .iter()
        .filter_map(|e| match e {
            Effect::StateChanged { object, state } => Some((object.as_str(), state.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(state_changes, vec![("t1", "normal"), ("t2", "drag_over")]);
    assert_eq!(p.object_state("t1"), Some("normal"));
    assert_eq!(p.object_state("t2"), Some("drag_over"));

    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: None,
    });
    assert_eq!(p.object_state("t2"), Some("normal"));
}

#[test]
fn m96_t8_drag_over_freeform_draggable_object() {
    let course = freeform_drag_course();
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);

    p.handle(&Input::DragOver {
        item: "box".into(),
        target: Some("t1".into()),
    });
    assert_eq!(p.object_state("t1"), Some("drag_over"));

    p.handle(&Input::DragOver {
        item: "box".into(),
        target: Some("t2".into()),
    });
    assert_eq!(p.object_state("t1"), Some("normal"));
    assert_eq!(p.object_state("t2"), Some("drag_over"));

    // Non-target is ignored and clears active drag_over.
    p.handle(&Input::DragOver {
        item: "box".into(),
        target: Some("other".into()),
    });
    assert_eq!(p.object_state("t2"), Some("normal"));
    assert_eq!(p.object_state("other"), Some("normal"));

    // Drag over t1 again and drop: t1 clears drag_over on ObjectDropped.
    p.handle(&Input::DragOver {
        item: "box".into(),
        target: Some("t1".into()),
    });
    assert_eq!(p.object_state("t1"), Some("drag_over"));
    p.handle(&Input::ObjectDropped {
        object: "box".into(),
        x: 210.0,
        y: 30.0,
    });
    assert_eq!(p.object_state("t1"), Some("normal"));
}

#[test]
fn m96_t8_drag_over_skips_missing_state_disabled_hidden_and_clears_on_slide_change() {
    let course = graded_drag_drop_course();
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);

    // Target without drag_over state stays unchanged.
    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t_no_state".into()),
    });
    assert_eq!(p.object_state("t_no_state"), Some("normal"));

    // Disabled target stays disabled.
    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t_disabled".into()),
    });
    assert_eq!(p.object_state("t_disabled"), Some("disabled"));

    // Hidden target stays hidden.
    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t_hidden".into()),
    });
    assert_eq!(p.object_state("t_hidden"), Some("hidden"));

    // Jump to another slide mid-drag clears drag_over silently so revisiting restores normal.
    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t1".into()),
    });
    assert_eq!(p.object_state("t1"), Some("drag_over"));
    p.handle(&Input::Jump { slide: "s2".into() });
    assert!(p.state().drag_over.is_none());
    p.handle(&Input::Jump { slide: "s1".into() });
    assert_eq!(p.object_state("t1"), Some("normal"));
}

#[test]
fn m96_t8_drag_over_never_written_to_suspend_data() {
    let course = graded_drag_drop_course();
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);

    // Mid-drag from normal: suspend_data matches pre-drag save and decodes to normal.
    let before = encode_suspend(&course, p.state());
    let before_v1 = crate::suspend::encode_suspend_v1(&course, p.state());
    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t1".into()),
    });
    assert_eq!(p.object_state("t1"), Some("drag_over"));
    let mid = encode_suspend(&course, p.state());
    let mid_v1 = crate::suspend::encode_suspend_v1(&course, p.state());
    assert_eq!(mid, before);
    assert_eq!(mid_v1, before_v1);
    let restored = decode_suspend(&course, &mid).expect("decode mid-drag");
    assert_eq!(
        restored
            .object_states
            .get("s1")
            .and_then(|m| m.get("t1"))
            .map(String::as_str),
        Some("normal")
    );

    // Leave, move t1 to durable "visited", then drag over t1: suspend_data preserves "visited".
    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: None,
    });
    p.handle(&Input::Click {
        object: "t1".into(),
    });
    assert_eq!(p.object_state("t1"), Some("visited"));
    let visited_save = encode_suspend(&course, p.state());
    let visited_save_v1 = crate::suspend::encode_suspend_v1(&course, p.state());

    p.handle(&Input::DragOver {
        item: "item1".into(),
        target: Some("t1".into()),
    });
    assert_eq!(p.object_state("t1"), Some("drag_over"));
    let mid_visited = encode_suspend(&course, p.state());
    let mid_visited_v1 = crate::suspend::encode_suspend_v1(&course, p.state());
    assert_eq!(mid_visited, visited_save);
    assert_eq!(mid_visited_v1, visited_save_v1);

    let restored_visited = decode_suspend(&course, &mid_visited).expect("decode mid-drag visited");
    assert_eq!(
        restored_visited
            .object_states
            .get("s1")
            .and_then(|m| m.get("t1"))
            .map(String::as_str),
        Some("visited")
    );
}

#[test]
fn m96_t8_drag_over_freeform_interactive_group_target_clears_on_slide_change_and_suspend() {
    let c = json!({
        "schema_version": 1,
        "id": "m96t8-group-target",
        "title": "T8 Group Target",
        "scenes": [{
            "id": "sc",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "revisit": "resume",
                "groups": [{ "id": "g1", "interactive": true }],
                "objects": [
                    {
                        "id": "box",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                        "frame": { "x": 20, "y": 20, "w": 60, "h": 40 },
                        "drag": { "targets": ["t1"] }
                    },
                    {
                        "id": "t1",
                        "group": "g1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#DDDDDD" },
                        "frame": { "x": 200, "y": 20, "w": 120, "h": 80 },
                        "states": [{ "name": "drag_over", "fill": "#DDEEFF" }],
                        "initial_state": "normal"
                    },
                    {
                        "id": "t1_label",
                        "group": "g1",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#CCCCCC" },
                        "frame": { "x": 210, "y": 30, "w": 80, "h": 30 },
                        "initial_state": "normal"
                    }
                ]
            }, {
                "id": "s2",
                "title": "Slide 2",
                "objects": []
            }]
        }]
    });
    let course = Course::from_json(&c.to_string()).expect("valid group target course");
    let mut p = Player::new(&course).expect("player");
    p.handle(&Input::Start);

    let before = encode_suspend(&course, p.state());
    p.handle(&Input::DragOver {
        item: "box".into(),
        target: Some("t1".into()),
    });
    assert_eq!(p.object_state("t1"), Some("drag_over"));
    assert_eq!(p.object_state("g1"), Some("drag_over"));

    // Suspend while dragging over an interactive-group target must not encode drag_over.
    let mid = encode_suspend(&course, p.state());
    assert_eq!(mid, before);
    let restored = decode_suspend(&course, &mid).expect("decode mid-drag group");
    assert_eq!(
        restored
            .object_states
            .get("s1")
            .and_then(|m| m.get("g1"))
            .map(String::as_str),
        Some("normal")
    );

    // Leaving the slide mid-drag clears the group's drag_over silently so revisiting restores normal.
    p.handle(&Input::Jump { slide: "s2".into() });
    assert!(p.state().drag_over.is_none());
    p.handle(&Input::Jump { slide: "s1".into() });
    assert_eq!(p.object_state("t1"), Some("normal"));
    assert_eq!(p.object_state("g1"), Some("normal"));
}

fn hover_first_target(p: &mut Player<'_>, item: &str) {
    p.handle(&Input::DragOver {
        item: item.into(),
        target: Some("t1".into()),
    });
    assert_eq!(p.object_state("t1"), Some("drag_over"));
}

fn drop_on_first_target(item: &str) -> Input {
    if item == "box" {
        Input::ObjectDropped {
            object: item.into(),
            x: 230.0,
            y: 40.0,
        }
    } else {
        Input::DragDropped {
            item: item.into(),
            target: Some("t1".into()),
            x: 230.0,
            y: 40.0,
        }
    }
}

fn check_refused_drop(mut course: Course, item: &str, state: &str) {
    let slide = &mut course.scenes[0].slides[0];
    if state == "disabled" {
        slide.objects[0]
            .states
            .push(serde_json::from_value(json!({"name":"disabled"})).unwrap());
    }
    slide.triggers.push(
        serde_json::from_value(json!({
            "when": {"event":"state_changes", "object":"t1", "to":"drag_over"},
            "action": {"action":"change_state", "object":item, "state":state}
        }))
        .unwrap(),
    );
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    hover_first_target(&mut p, item);
    assert_eq!(p.object_state(item), Some(state));
    let effects = p.handle(&drop_on_first_target(item));
    assert_eq!(p.object_state("t1"), Some("normal"));
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::ObjectMoved { .. } | Effect::ItemDropped { .. }))
    );
}

#[test]
fn disabled_item_release_clears_drag_over() {
    check_refused_drop(freeform_drag_course(), "box", "disabled");
    check_refused_drop(graded_drag_drop_course(), "item1", "disabled");
}

#[test]
fn hidden_item_release_clears_drag_over() {
    check_refused_drop(freeform_drag_course(), "box", "hidden");
    check_refused_drop(graded_drag_drop_course(), "item1", "hidden");
}

#[test]
fn submitted_question_release_clears_drag_over() {
    let mut course = graded_drag_drop_course();
    course.scenes[0].slides[0].triggers.push(
        serde_json::from_value(json!({
            "when": {"event":"submit"}, "action": {"action":"submit_question"}
        }))
        .unwrap(),
    );
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    p.handle(&drop_on_first_target("item1"));
    hover_first_target(&mut p, "item1");
    p.handle(&Input::Submit);
    assert!(p.question_locked());
    p.handle(&drop_on_first_target("item1"));
    assert_eq!(p.object_state("t1"), Some("normal"));
}

#[test]
fn blocked_release_clears_drag_over() {
    let mut course = freeform_drag_course();
    let slide = &mut course.scenes[0].slides[0];
    slide.layers.push(
        serde_json::from_value(json!({
            "id":"block", "name":"Block", "prevent_base_clicks":true, "objects":[]
        }))
        .unwrap(),
    );
    slide.triggers.push(
        serde_json::from_value(json!({
            "when":{"event":"state_changes","object":"t1","to":"drag_over"},
            "action":{"action":"show_layer","layer":"block"}
        }))
        .unwrap(),
    );
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    hover_first_target(&mut p, "box");
    let effects = p.handle(&drop_on_first_target("box"));
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::ObjectMoved { .. }))
    );
    assert_eq!(p.object_state("t1"), Some("normal"));
}

#[test]
fn freeform_drop_uses_enlarged_drag_over_frame() {
    let mut course = freeform_drag_course();
    course.scenes[0].slides[0].objects[1].states[0].frame = Some(coursecraft_course::Rect {
        x: 150.0,
        y: 0.0,
        w: 300.0,
        h: 300.0,
    });
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    hover_first_target(&mut p, "box");
    let effects = p.handle(&Input::ObjectDropped {
        object: "box".into(),
        x: 330.0,
        y: 150.0,
    });
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::ObjectDropped { target, .. } if target == "t1"))
    );
    assert_eq!(p.object_state("t1"), Some("normal"));
}

#[test]
fn snap_centres_the_resulting_drop_state_frame() {
    let mut course = graded_drag_drop_course();
    let slide = &mut course.scenes[0].slides[0];
    slide.question.as_mut().unwrap().snap_to_center = true;
    for (state, w) in slide.objects[0].states.iter_mut().zip([20., 40.]) {
        state.frame = Some(coursecraft_course::Rect {
            x: 30.,
            y: 10.,
            w,
            h: 20.,
        });
    }
    let mut p = Player::new(&course).unwrap();
    p.handle(&Input::Start);
    for (target, cx) in [("t1", 260.), ("t2", 460.)] {
        p.handle(&Input::DragDropped {
            item: "item1".into(),
            target: Some(target.into()),
            x: 0.,
            y: 0.,
        });
        let r = p.object_current_bounds("item1").unwrap();
        assert_eq!((r.x + r.w / 2., r.y + r.h / 2.), (cx, 60.));
    }
}

#[test]
fn freeform_drag_ignores_itself_as_a_target() {
    let mut course = freeform_drag_course();
    let objects = &mut course.scenes[0].slides[0].objects;
    objects[0].states = objects[1].states.clone();
    let drag = objects[0].drag.as_mut().unwrap();
    drag.return_on_miss = false;
    drag.targets.insert(0, "box".into());
    let mut p = Player::new_unvalidated(&course);
    p.handle(&Input::Start);
    p.handle(&Input::DragOver {
        item: "box".into(),
        target: Some("box".into()),
    });
    assert_ne!(p.object_state("box"), Some("drag_over"));
    let effects = p.handle(&Input::ObjectDropped {
        object: "box".into(),
        x: 21.,
        y: 20.,
    });
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::ObjectDropped { target, .. } if target == "box"))
    );
    assert_eq!(p.dropped_target("box"), None);
}

#[test]
fn mlowa_l1_delayed_drop_state_recentres_snapped_item() {
    let mut course = graded_drag_drop_course();
    let slide = &mut course.scenes[0].slides[0];
    slide.triggers.push(
        serde_json::from_value(json!({
            "when": {"event": "submit"},
            "action": {"action": "submit_question"}
        }))
        .unwrap(),
    );
    let q = slide.question.as_mut().unwrap();
    q.snap_to_center = true;
    q.drop_states_on_submit = true;
    slide.objects[0].states[0].frame = Some(coursecraft_course::Rect {
        x: 35.0,
        y: 10.0,
        w: 20.0,
        h: 16.0,
    });
    slide.objects[0].states[1].frame = Some(coursecraft_course::Rect {
        x: 5.0,
        y: 30.0,
        w: 40.0,
        h: 24.0,
    });

    for (target, expected_state, cx) in [
        ("t1", "drop_correct", 260.0),
        ("t2", "drop_incorrect", 460.0),
    ] {
        let mut p = Player::new(&course).unwrap();
        p.handle(&Input::Start);
        p.handle(&Input::DragDropped {
            item: "item1".into(),
            target: Some(target.into()),
            x: 0.0,
            y: 0.0,
        });
        assert_eq!(p.object_state("item1"), Some("normal"));
        let before = p.object_current_bounds("item1").unwrap();
        assert_eq!(
            (before.x + before.w / 2.0, before.y + before.h / 2.0),
            (cx, 60.0)
        );

        let effects = p.handle(&Input::Submit);
        assert!(
            !effects
                .iter()
                .any(|e| matches!(e, Effect::ItemDropped { .. })),
            "submit should not emit fake ItemDropped effects"
        );
        assert_eq!(p.object_state("item1"), Some(expected_state));
        let after = p.object_current_bounds("item1").unwrap();
        assert_eq!(
            (after.x + after.w / 2.0, after.y + after.h / 2.0),
            (cx, 60.0)
        );
        let snap_offset = p
            .state()
            .review_answers
            .get("s1")
            .and_then(|s| s.drop_offsets.get("item1"))
            .copied();
        assert_eq!(
            snap_offset,
            p.state().object_offsets.get("item1").copied(),
            "review snapshot should store the re-centred drop offset"
        );
    }
}
