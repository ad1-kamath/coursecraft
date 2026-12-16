use coursecraft_course::{
    Course, Layer, ObjectKind, Rect, Severity, clamp_slider_handle_size, clamp_state_frame,
};
use serde_json::{Value, json};

fn make_object(id: &str, extra: Value) -> Value {
    let mut object = json!({
        "id": id,
        "kind": {"type": "button", "label": "B"},
        "frame": {"x": 10, "y": 10, "w": 120, "h": 40}
    });
    object
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    object
}

fn course_json(slides: Value, masters: Value) -> String {
    json!({
        "schema_version": 1,
        "id": "c",
        "title": "C",
        "variables": [{"name": "v", "value": 0}],
        "tracking": {"slides_viewed": {"mode": "all"}},
        "scenes": [{"id": "scene", "title": "Scene", "slides": slides}],
        "masters": masters
    })
    .to_string()
}

fn slide_with_layer(layer: Value) -> Value {
    let layer_id = layer["id"].as_str().unwrap().to_owned();
    json!({
        "id": "s",
        "title": "S",
        "triggers": [{
            "when": {"event": "timeline_starts"},
            "action": {"action": "show_layer", "layer": layer_id}
        }],
        "layers": [layer]
    })
}

fn load(extra: Value) -> Course {
    let object = make_object("b", extra);
    Course::from_json(&course_json(
        json!([{"id": "s", "title": "S", "objects": [object]}]),
        json!([]),
    ))
    .unwrap()
}

fn warns(c: &Course, suffix: &str) {
    let issues = c.validate();
    assert!(
        issues.iter().all(|i| i.severity != Severity::Error),
        "{issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i.severity == Severity::Warning && i.path.ends_with(suffix)),
        "{suffix}: {issues:?}"
    );
}

#[test]
fn l4_state_frame_overflow_and_bounds_clamp_warn_and_roundtrip() {
    let cases = [
        (
            json!({"x": 1e39, "y": -1e39, "w": 1e39, "h": -1e39}),
            [100_000.0, -100_000.0, 100_000.0, 1.0],
        ),
        (
            json!({"x": 1e38, "y": -1e38, "w": 1e38, "h": 0}),
            [100_000.0, -100_000.0, 100_000.0, 1.0],
        ),
        (
            json!({"x": 10, "y": 20, "w": 0, "h": -5}),
            [10.0, 20.0, 1.0, 1.0],
        ),
    ];

    for (frame_json, expected) in cases {
        let state_extra = json!({"states": [{"name": "big", "frame": frame_json}]});

        // Base slide object
        let c = load(state_extra.clone());
        let f = c.scenes[0].slides[0].objects[0].states[0].frame.unwrap();
        assert_eq!([f.x, f.y, f.w, f.h], expected);
        warns(&c, "/states/0/frame");
        let reloaded = Course::from_json(&c.to_json().unwrap()).unwrap();
        assert_eq!(c, reloaded);
        assert!(reloaded.validate().is_empty(), "{:?}", reloaded.validate());

        // Layer object
        let layer_obj = make_object("lb", state_extra.clone());
        let c_layer = Course::from_json(&course_json(
            json!([slide_with_layer(
                json!({"id": "l1", "name": "L1", "objects": [layer_obj]})
            )]),
            json!([]),
        ))
        .unwrap();
        let f = c_layer.scenes[0].slides[0].layers[0].objects[0].states[0]
            .frame
            .unwrap();
        assert_eq!([f.x, f.y, f.w, f.h], expected);
        warns(&c_layer, "/layers/0/objects/0/states/0/frame");
        let reloaded = Course::from_json(&c_layer.to_json().unwrap()).unwrap();
        assert_eq!(c_layer, reloaded);
        assert!(reloaded.validate().is_empty(), "{:?}", reloaded.validate());

        // Master object
        let master_obj = make_object("mb", state_extra);
        let c_master = Course::from_json(&course_json(
            json!([{"id": "s", "title": "S"}]),
            json!([{"id": "m1", "title": "M1", "objects": [master_obj]}]),
        ))
        .unwrap();
        let f = c_master.masters[0].objects[0].states[0].frame.unwrap();
        assert_eq!([f.x, f.y, f.w, f.h], expected);
        warns(&c_master, "/masters/0/objects/0/states/0/frame");
        let reloaded = Course::from_json(&c_master.to_json().unwrap()).unwrap();
        assert_eq!(c_master, reloaded);
        assert!(reloaded.validate().is_empty(), "{:?}", reloaded.validate());
    }

    // In-memory invalid state frames remain validation errors.
    for bad in [
        Rect {
            x: f32::INFINITY,
            y: 0.0,
            w: 10.0,
            h: 10.0,
        },
        Rect {
            x: 0.0,
            y: f32::NAN,
            w: 10.0,
            h: 10.0,
        },
        Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 10.0,
        },
    ] {
        let mut c = load(json!({"states": [{"name": "big"}]}));
        c.scenes[0].slides[0].objects[0].states[0].frame = Some(bad);
        let issues = c.validate();
        assert!(
            issues
                .iter()
                .any(|i| i.severity == Severity::Error && i.path.ends_with("/states/0/frame")),
            "expected error for {bad:?}, got {issues:?}"
        );
    }

    // Direct clamp_state_frame edge values.
    let nan_rect = clamp_state_frame(Rect {
        x: f32::NAN,
        y: f32::NAN,
        w: f32::NAN,
        h: f32::NAN,
    });
    assert_eq!(
        [nan_rect.x, nan_rect.y, nan_rect.w, nan_rect.h],
        [0.0, 0.0, 1.0, 1.0]
    );

    // Hostile duplicate object ids preserve load-clamp warnings from both entries.
    let dup_slider = make_object(
        "dup",
        json!({"kind": {"type": "slider", "variable": "v", "min": 0, "max": 10, "step": 1, "handle_size": 1e39}}),
    );
    let dup_state = make_object(
        "dup",
        json!({"states": [{"name": "big", "frame": {"x": 1e39, "y": 0, "w": 10, "h": 10}}]}),
    );
    let c_dup = Course::from_json(&course_json(
        json!([{"id": "s", "title": "S", "objects": [dup_slider, dup_state]}]),
        json!([]),
    ))
    .unwrap();
    let issues = c_dup.validate();
    assert!(
        issues
            .iter()
            .any(|i| i.severity == Severity::Warning
                && i.path.ends_with("/objects/0/kind/handle_size")),
        "expected handle_size warning preserved on duplicate id: {issues:?}"
    );
    assert!(
        issues
            .iter()
            .any(|i| i.severity == Severity::Warning
                && i.path.ends_with("/objects/1/states/0/frame")),
        "expected state frame warning preserved on duplicate id: {issues:?}"
    );
}

#[test]
fn l5_freeform_self_target_warns_at_target_index() {
    // Self-target at index 0
    let c0 = load(json!({"drag": {"targets": ["b"]}}));
    warns(&c0, "/drag/targets/0");
    assert!(c0.first_error().is_none());

    // Self-target at index 1 alongside a valid target
    let other = make_object("other", json!({}));
    let b = make_object("b", json!({"drag": {"targets": ["other", "b"]}}));
    let c1 = Course::from_json(&course_json(
        json!([{"id": "s", "title": "S", "objects": [other, b]}]),
        json!([]),
    ))
    .unwrap();
    warns(&c1, "/objects/1/drag/targets/1");
    assert!(c1.first_error().is_none());

    // Self-target on a layer object
    let lb = make_object("lb", json!({"drag": {"targets": ["lb"]}}));
    let cl = Course::from_json(&course_json(
        json!([slide_with_layer(
            json!({"id": "l1", "name": "L1", "objects": [lb]})
        )]),
        json!([]),
    ))
    .unwrap();
    warns(&cl, "/layers/0/objects/0/drag/targets/0");
    assert!(cl.first_error().is_none());
}

#[test]
fn l6_lookalike_builtin_control_and_invisible_state_names_warn() {
    for name in [
        "drag_over\u{200b}",
        "drag_\u{200b}over",
        "DRAG_OVER",
        "Hover",
        "ho ver",
        "normal\u{200b}",
        "hidden\u{200b}",
        "\u{0000}",
        "custom\0",
        "foo\nbar",
        "\u{200b}",
    ] {
        let c = load(json!({"states": [{"name": "hover"}, {"name": name}]}));
        warns(&c, "/states/1/name");
        assert!(c.first_error().is_none(), "expected no error for {name:?}");
    }

    // Exact automatic states and normal custom names produce 0 warnings.
    assert!(
        load(json!({"states": [{"name": "hover"}, {"name": "drag_over"}, {"name": "My State"}]}))
            .validate()
            .is_empty()
    );

    // Exact "normal" errors once with no duplicate look-alike warning.
    let c_normal = load(json!({"states": [{"name": "normal"}]}));
    let normal_issues = c_normal.validate();
    assert_eq!(normal_issues.len(), 1, "{normal_issues:?}");
    assert_eq!(normal_issues[0].severity, Severity::Error);

    // Exact "hidden" warns once with no duplicate look-alike warning.
    let c_hidden = load(json!({"states": [{"name": "hidden"}]}));
    let hidden_issues = c_hidden.validate();
    assert_eq!(hidden_issues.len(), 1, "{hidden_issues:?}");
    assert_eq!(hidden_issues[0].severity, Severity::Warning);
}

#[test]
fn l13_slider_handle_size_overflow_and_bounds_clamp_warn_and_roundtrip() {
    let clamped_cases = [
        (1e39_f64, 96.0_f32),
        (-1e39_f64, 8.0_f32),
        (0.0_f64, 8.0_f32),
        (7.99_f64, 8.0_f32),
        (100.0_f64, 96.0_f32),
    ];

    for (raw, expected) in clamped_cases {
        let slider_extra = json!({
            "kind": {"type": "slider", "variable": "v", "min": 0, "max": 10, "step": 1, "handle_size": raw}
        });

        // Base slider
        let c = load(slider_extra.clone());
        let ObjectKind::Slider { handle_size, .. } = &c.scenes[0].slides[0].objects[0].kind else {
            panic!("expected slider");
        };
        assert_eq!(*handle_size, Some(expected));
        warns(&c, "/kind/handle_size");
        let reloaded = Course::from_json(&c.to_json().unwrap()).unwrap();
        assert_eq!(c, reloaded);
        assert!(reloaded.validate().is_empty(), "{:?}", reloaded.validate());

        // Layer slider
        let layer_slider = make_object("lsl", slider_extra);
        let c_layer = Course::from_json(&course_json(
            json!([slide_with_layer(
                json!({"id": "l1", "name": "L1", "objects": [layer_slider]})
            )]),
            json!([]),
        ))
        .unwrap();
        let ObjectKind::Slider { handle_size, .. } =
            &c_layer.scenes[0].slides[0].layers[0].objects[0].kind
        else {
            panic!("expected layer slider");
        };
        assert_eq!(*handle_size, Some(expected));
        warns(&c_layer, "/layers/0/objects/0/kind/handle_size");
        let reloaded = Course::from_json(&c_layer.to_json().unwrap()).unwrap();
        assert_eq!(c_layer, reloaded);
        assert!(reloaded.validate().is_empty(), "{:?}", reloaded.validate());
    }

    // Valid default 20 produces no warning on base or layer slider.
    let valid_extra = json!({
        "kind": {"type": "slider", "variable": "v", "min": 0, "max": 10, "step": 1, "handle_size": 20}
    });
    assert!(load(valid_extra.clone()).validate().is_empty());
    let valid_layer = Course::from_json(&course_json(
        json!([slide_with_layer(
            json!({"id": "l1", "name": "L1", "objects": [make_object("lsl", valid_extra)]})
        )]),
        json!([]),
    ))
    .unwrap();
    assert!(valid_layer.validate().is_empty());

    // Direct clamp_slider_handle_size edge values.
    assert_eq!(clamp_slider_handle_size(f32::NAN), 20.0);
    assert_eq!(clamp_slider_handle_size(f32::INFINITY), 96.0);
    assert_eq!(clamp_slider_handle_size(f32::NEG_INFINITY), 8.0);

    // In-memory invalid handle_size remains a validation error.
    for bad in [f32::INFINITY, f32::NAN, 0.0] {
        let mut c = load(json!({
            "kind": {"type": "slider", "variable": "v", "min": 0, "max": 10, "step": 1}
        }));
        if let ObjectKind::Slider { handle_size, .. } = &mut c.scenes[0].slides[0].objects[0].kind {
            *handle_size = Some(bad);
        }
        let issues = c.validate();
        assert!(
            issues
                .iter()
                .any(|i| i.severity == Severity::Error && i.path.ends_with("/kind/handle_size")),
            "expected error for handle_size {bad:?}, got {issues:?}"
        );
    }
}

#[test]
fn l23_null_layer_fields_load_as_default_and_invalid_values_still_fail() {
    let default_course = Course::from_json(&course_json(
        json!([slide_with_layer(json!({"id": "l", "name": "L"}))]),
        json!([]),
    ))
    .unwrap();
    let default_layer: &Layer = &default_course.scenes[0].slides[0].layers[0];

    for field in [
        "presentation",
        "allow_seek",
        "revisit",
        "pause_base_timeline",
    ] {
        let mut layer = json!({"id": "l", "name": "L"});
        layer[field] = Value::Null;
        let c =
            Course::from_json(&course_json(json!([slide_with_layer(layer)]), json!([]))).unwrap();
        assert_eq!(&c.scenes[0].slides[0].layers[0], default_layer, "{field}");
        assert!(c.validate().is_empty(), "{field}: {:?}", c.validate());
    }

    // Invalid non-null values still fail to load.
    for (field, bad_value) in [
        ("presentation", json!("Dialog")),
        ("presentation", json!("modal")),
        ("presentation", json!(5)),
        ("allow_seek", json!("bogus")),
        ("pause_base_timeline", json!("yes")),
    ] {
        let mut layer = json!({"id": "l", "name": "L"});
        layer[field] = bad_value.clone();
        let res = Course::from_json(&course_json(
            json!([{"id": "s", "title": "S", "layers": [layer]}]),
            json!([]),
        ));
        assert!(
            res.is_err(),
            "expected load error for {field}={bad_value}, got Ok"
        );
    }
}
