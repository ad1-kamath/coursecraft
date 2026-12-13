//! M85 step s7: `ObjectKind::Video::new_window` serialization and validation warnings.

use crate::{Course, Group, Object, ObjectKind, Rect, Timing};

fn video_object(id: &str, new_window: bool, decorative: bool, group: Option<&str>) -> Object {
    Object {
        button_set: None,
        id: id.into(),
        name: id.into(),
        kind: ObjectKind::Video {
            src: "clip.mp4".into(),
            autoplay: false,
            captions: None,
            volume: 1.0,
            trim: None,
            cues: Vec::new(),
            poster: None,
            compression: None,
            new_window,
            fade_in_ms: 0,
            fade_out_ms: 0,
        },
        frame: Rect {
            x: 20.0,
            y: 20.0,
            w: 320.0,
            h: 180.0,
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
        decorative,
        description: None,
        group: group.map(str::to_owned),
        panel: None,
        rotation: 0.0,
        flip_h: false,
        flip_v: false,
        opacity: 1.0,
        shadow: None,
        glow: None,
        drag: None,
        locked: false,
        editor_hidden: false,
        placeholder: None,
    }
}

fn minimal_course_with(objects: Vec<Object>, groups: Vec<Group>) -> Course {
    let mut course = Course::from_json(
        r#"{
            "schema_version": 1,
            "id": "m85-s7",
            "title": "M85 s7",
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{ "id": "s1", "title": "Slide 1", "objects": [] }]
            }]
        }"#,
    )
    .expect("minimal course");
    course.scenes[0].slides[0].objects = objects;
    course.scenes[0].slides[0].groups = groups;
    course
}

#[test]
fn m85_s7_video_new_window_serde_and_warnings() {
    // 1. `new_window: false` is omitted from JSON; `new_window: true` round-trips.
    let c_false = minimal_course_with(vec![video_object("v1", false, false, None)], Vec::new());
    let json_false = c_false.to_json().expect("serialize false");
    assert!(
        !json_false.contains("new_window"),
        "false new_window should be omitted: {json_false}"
    );
    let restored_false = Course::from_json(&json_false).expect("deserialize false");
    assert_eq!(restored_false, c_false);

    let c_true = minimal_course_with(vec![video_object("v1", true, false, None)], Vec::new());
    let json_true = c_true.to_json().expect("serialize true");
    assert!(
        json_true.contains("\"new_window\": true"),
        "true new_window should be serialized: {json_true}"
    );
    let restored_true = Course::from_json(&json_true).expect("deserialize true");
    assert_eq!(restored_true, c_true);

    // Normal `new_window: true` video produces no validation error or new-window warning.
    let issues_ok = c_true.validate();
    assert!(
        !issues_ok
            .iter()
            .any(|i| i.message.contains("v1") || i.message.contains("new window")),
        "expected no v1/new-window warning: {issues_ok:?}"
    );

    // 2. Decorative `new_window: true` video warns.
    let c_deco = minimal_course_with(vec![video_object("v_deco", true, true, None)], Vec::new());
    let issues_deco = c_deco.validate();
    assert!(
        issues_deco
            .iter()
            .any(|i| i.message.contains("v_deco") && i.message.contains("decorative")),
        "expected decorative warning: {issues_deco:?}"
    );

    // 3. `new_window: true` video inside an interactive group warns.
    let c_grp = minimal_course_with(
        vec![video_object("v_grp", true, false, Some("grp"))],
        vec![Group {
            id: "grp".into(),
            name: "Group".into(),
            interactive: true,
            initial_state: "normal".into(),
            focus_order: None,
            description: None,
            entrance: None,
            exit: None,
            emphasis: Vec::new(),
        }],
    );
    let issues_grp = c_grp.validate();
    assert!(
        issues_grp
            .iter()
            .any(|i| i.message.contains("v_grp") && i.message.contains("interactive group")),
        "expected interactive group warning: {issues_grp:?}"
    );
}
