use coursecraft_course::{Color, MAX_STATES_PER_OBJECT, ObjectKind, Rect, default_selected_state};
use coursecraft_engine::Session;
use serde_json::json;

fn setup() -> Session {
    let mut s = Session::blank("Test");
    s.execute(
        "object.add",
        &json!({
            "slide":"slide1", "id":"btn", "kind":{"type":"button","label":"B"},
            "frame":{"x":0,"y":0,"w":100,"h":40}
        }),
    )
    .unwrap();
    s
}

#[test]
fn l4_state_frame_commands_reject_overflow_and_clamp_finite_consistently() {
    let mut s = setup();
    s.execute(
        "object.add_state",
        &json!({"slide":"slide1","object":"btn","state":{"name":"existing"}}),
    )
    .unwrap();
    s.execute(
        "object.add_state",
        &json!({"slide":"slide1","object":"btn","state":{"name":"for_patch"}}),
    )
    .unwrap();

    for axis in ["x", "y", "w", "h"] {
        for bad in [1e39_f64, -1e39_f64, 1e300_f64] {
            let mut frame = json!({"x":0,"y":0,"w":100,"h":30});
            frame[axis] = json!(bad);

            assert!(
                s.execute(
                    "object.add_state",
                    &json!({"slide":"slide1","object":"btn","state":{"name":"big","frame":frame}})
                )
                .is_err(),
                "object.add_state should reject {axis}={bad}"
            );
            assert!(
                s.execute(
                    "object.update_state",
                    &json!({"slide":"slide1","object":"btn","state":{"name":"existing","frame":frame}})
                )
                .is_err(),
                "object.update_state should reject {axis}={bad}"
            );
            assert!(
                s.execute(
                    "object.patch_state",
                    &json!({
                        "slide":"slide1","object":"btn","name":"existing","patch":{"frame":frame}
                    })
                )
                .is_err(),
                "object.patch_state should reject {axis}={bad}"
            );
            assert!(
                s.execute(
                    "object.add",
                    &json!({
                        "slide":"slide1","id":"other","kind":{"type":"button","label":"B"},
                        "frame":{"x":0,"y":0,"w":100,"h":40},
                        "states":[{"name":"big","frame":frame}]
                    })
                )
                .is_err(),
                "object.add should reject {axis}={bad}"
            );
        }
    }

    // `object.add_state` also runs full `StateDef` validation even when the course is invalid.
    let mut invalid_course = s.course.clone();
    invalid_course.scenes[0].slides[0].objects[0].initial_state = "missing_state".to_owned();
    assert!(!invalid_course.is_playable());
    let mut invalid_session = Session::new(invalid_course);
    assert!(
        invalid_session
            .execute(
                "object.add_state",
                &json!({
                    "slide":"slide1","object":"btn",
                    "state":{"name":"bad_color","fill":"not-a-color"}
                })
            )
            .is_err()
    );

    let finite_oob = json!({"x":1e38,"y":-1e38,"w":0,"h":-5});
    let expected = Some(Rect {
        x: 100_000.0,
        y: -100_000.0,
        w: 1.0,
        h: 1.0,
    });

    s.execute(
        "object.add_state",
        &json!({"slide":"slide1","object":"btn","state":{"name":"from_add_state","frame":finite_oob}}),
    )
    .unwrap();
    s.execute(
        "object.update_state",
        &json!({"slide":"slide1","object":"btn","state":{"name":"existing","frame":finite_oob}}),
    )
    .unwrap();
    s.execute(
        "object.patch_state",
        &json!({
            "slide":"slide1","object":"btn","name":"for_patch","patch":{"frame":finite_oob}
        }),
    )
    .unwrap();
    s.execute(
        "object.add",
        &json!({
            "slide":"slide1","id":"with_states","kind":{"type":"button","label":"B"},
            "frame":{"x":0,"y":0,"w":100,"h":40},
            "states":[{"name":"from_object_add","frame":finite_oob}]
        }),
    )
    .unwrap();

    let btn = s.course.slide("slide1").unwrap().object("btn").unwrap().0;
    for name in ["from_add_state", "existing", "for_patch"] {
        let state = btn.states.iter().find(|st| st.name == name).unwrap();
        assert_eq!(state.frame, expected, "state {name} should clamp cleanly");
    }
    let with_states = s
        .course
        .slide("slide1")
        .unwrap()
        .object("with_states")
        .unwrap()
        .0;
    assert_eq!(with_states.states[0].frame, expected);
}

fn slider_handle_size(s: &Session, id: &str) -> Option<f32> {
    let obj = s.course.slide("slide1").unwrap().object(id).unwrap().0;
    match &obj.kind {
        ObjectKind::Slider { handle_size, .. } => *handle_size,
        other => panic!("expected slider, got {other:?}"),
    }
}

#[test]
fn l13_slider_handle_size_commands_reject_overflow_clamp_and_normalize_default() {
    let mut s = setup();
    s.execute("variable.add", &json!({"name":"v","value":0}))
        .unwrap();

    let slider_kind = |size: serde_json::Value| json!({"type":"slider","variable":"v","min":0,"max":10,"step":1,"handle_size":size});

    // object.add: reject overflow, clamp 0 -> 8 and 120 -> 96, normalize 20 -> None.
    for bad in [1e39_f64, -1e39_f64] {
        assert!(
            s.execute(
                "object.add",
                &json!({
                    "slide":"slide1","id":"bad_sl",
                    "kind":slider_kind(json!(bad)),
                    "frame":{"x":0,"y":0,"w":100,"h":40}
                })
            )
            .is_err(),
            "object.add should reject handle_size={bad}"
        );
    }
    s.execute(
        "object.add",
        &json!({
            "slide":"slide1","id":"sl_min",
            "kind":slider_kind(json!(0)),
            "frame":{"x":0,"y":0,"w":100,"h":40}
        }),
    )
    .unwrap();
    assert_eq!(slider_handle_size(&s, "sl_min"), Some(8.0));

    s.execute(
        "object.add",
        &json!({
            "slide":"slide1","id":"sl_max",
            "kind":slider_kind(json!(120)),
            "frame":{"x":0,"y":50,"w":100,"h":40}
        }),
    )
    .unwrap();
    assert_eq!(slider_handle_size(&s, "sl_max"), Some(96.0));

    s.execute(
        "object.add",
        &json!({
            "slide":"slide1","id":"sl_def",
            "kind":slider_kind(json!(20)),
            "frame":{"x":0,"y":100,"w":100,"h":40}
        }),
    )
    .unwrap();
    assert_eq!(slider_handle_size(&s, "sl_def"), None);

    // object.update: same reject, clamp, and normalize rules.
    for bad in [1e39_f64, -1e39_f64] {
        assert!(
            s.execute(
                "object.update",
                &json!({"slide":"slide1","object":"sl_min","kind":slider_kind(json!(bad))})
            )
            .is_err(),
            "object.update should reject handle_size={bad}"
        );
    }
    s.execute(
        "object.update",
        &json!({"slide":"slide1","object":"sl_min","kind":slider_kind(json!(120))}),
    )
    .unwrap();
    assert_eq!(slider_handle_size(&s, "sl_min"), Some(96.0));

    s.execute(
        "object.update",
        &json!({"slide":"slide1","object":"sl_min","kind":slider_kind(json!(0))}),
    )
    .unwrap();
    assert_eq!(slider_handle_size(&s, "sl_min"), Some(8.0));

    s.execute(
        "object.update",
        &json!({"slide":"slide1","object":"sl_min","kind":slider_kind(json!(20))}),
    )
    .unwrap();
    assert_eq!(slider_handle_size(&s, "sl_min"), None);

    // object.set_input: same reject, clamp, and normalize rules.
    for bad in [1e39_f64, -1e39_f64] {
        assert!(
            s.execute(
                "object.set_input",
                &json!({"slide":"slide1","object":"sl_min","patch":{"handle_size":bad}})
            )
            .is_err(),
            "object.set_input should reject handle_size={bad}"
        );
    }
    s.execute(
        "object.set_input",
        &json!({"slide":"slide1","object":"sl_min","patch":{"handle_size":0}}),
    )
    .unwrap();
    assert_eq!(slider_handle_size(&s, "sl_min"), Some(8.0));

    s.execute(
        "object.set_input",
        &json!({"slide":"slide1","object":"sl_min","patch":{"handle_size":120}}),
    )
    .unwrap();
    assert_eq!(slider_handle_size(&s, "sl_min"), Some(96.0));

    s.execute(
        "object.set_input",
        &json!({"slide":"slide1","object":"sl_min","patch":{"handle_size":20}}),
    )
    .unwrap();
    assert_eq!(slider_handle_size(&s, "sl_min"), None);

    // slide.fill_placeholder also rejects overflowing handle_size early.
    for bad in [1e39_f64, -1e39_f64] {
        let err = s
            .execute(
                "slide.fill_placeholder",
                &json!({
                    "slide":"slide1","placeholder":"ph1","kind":slider_kind(json!(bad))
                }),
            )
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("handle_size must be finite"),
            "unexpected error for handle_size={bad}: {err}"
        );
    }
}

#[test]
fn l20_object_update_button_set_matches_set_button_set() {
    let mut s = setup();

    // Joining adds default_selected_state once.
    for _ in 0..2 {
        s.execute(
            "object.update",
            &json!({"slide":"slide1","object":"btn","button_set":"tabs"}),
        )
        .unwrap();
    }
    let btn = s.course.slide("slide1").unwrap().object("btn").unwrap().0;
    assert_eq!(btn.button_set.as_deref(), Some("tabs"));
    assert_eq!(
        btn.states,
        vec![default_selected_state(&s.course.theme, &btn.kind)]
    );

    // Leaving with null or "" keeps the existing `selected` state.
    s.execute(
        "object.update",
        &json!({"slide":"slide1","object":"btn","button_set":null}),
    )
    .unwrap();
    let btn = s.course.slide("slide1").unwrap().object("btn").unwrap().0;
    assert_eq!(btn.button_set, None);
    assert_eq!(btn.states.len(), 1);
    assert_eq!(btn.states[0].name, "selected");

    s.execute(
        "object.update",
        &json!({"slide":"slide1","object":"btn","button_set":"tabs"}),
    )
    .unwrap();
    s.execute(
        "object.update",
        &json!({"slide":"slide1","object":"btn","button_set":""}),
    )
    .unwrap();
    let btn = s.course.slide("slide1").unwrap().object("btn").unwrap().0;
    assert_eq!(btn.button_set, None);
    assert_eq!(btn.states.len(), 1);

    // Undoes both `button_set` and the added `selected` state in one step.
    s.execute(
        "object.add",
        &json!({
            "slide":"slide1","id":"undo_btn","kind":{"type":"button","label":"U"},
            "frame":{"x":120,"y":0,"w":100,"h":40}
        }),
    )
    .unwrap();
    s.execute(
        "object.update",
        &json!({"slide":"slide1","object":"undo_btn","button_set":"tabs"}),
    )
    .unwrap();
    s.undo().unwrap();
    let undo_btn = s
        .course
        .slide("slide1")
        .unwrap()
        .object("undo_btn")
        .unwrap()
        .0;
    assert_eq!(undo_btn.button_set, None);
    assert!(undo_btn.states.is_empty());

    // Does not overwrite an existing custom `selected` state.
    s.execute(
        "object.add",
        &json!({
            "slide":"slide1","id":"custom_btn","kind":{"type":"button","label":"C"},
            "frame":{"x":240,"y":0,"w":100,"h":40},
            "states":[{"name":"selected","fill":"#112233","opacity":0.5}]
        }),
    )
    .unwrap();
    s.execute(
        "object.update",
        &json!({"slide":"slide1","object":"custom_btn","button_set":"tabs"}),
    )
    .unwrap();
    let custom_btn = s
        .course
        .slide("slide1")
        .unwrap()
        .object("custom_btn")
        .unwrap()
        .0;
    assert_eq!(custom_btn.button_set.as_deref(), Some("tabs"));
    assert_eq!(custom_btn.states.len(), 1);
    assert_eq!(custom_btn.states[0].fill, Some(Color("#112233".to_owned())));
    assert_eq!(custom_btn.states[0].opacity, Some(0.5));

    // Respects MAX_STATES_PER_OBJECT: joins set without adding a 33rd state.
    let full_states: Vec<_> = (0..MAX_STATES_PER_OBJECT)
        .map(|i| json!({"name": format!("s{i}")}))
        .collect();
    s.execute(
        "object.add",
        &json!({
            "slide":"slide1","id":"full_btn","kind":{"type":"button","label":"F"},
            "frame":{"x":360,"y":0,"w":100,"h":40},
            "states":full_states
        }),
    )
    .unwrap();
    s.execute(
        "object.update",
        &json!({"slide":"slide1","object":"full_btn","button_set":"tabs"}),
    )
    .unwrap();
    let full_btn = s
        .course
        .slide("slide1")
        .unwrap()
        .object("full_btn")
        .unwrap()
        .0;
    assert_eq!(full_btn.button_set.as_deref(), Some("tabs"));
    assert_eq!(full_btn.states.len(), MAX_STATES_PER_OBJECT);
    assert!(!full_btn.states.iter().any(|st| st.name == "selected"));

    // Updating `kind` and `button_set` together derives `selected` from the new `kind`.
    s.execute(
        "object.add",
        &json!({
            "slide":"slide1","id":"rekind_btn",
            "kind":{"type":"button","label":"Old","fill":"#112233"},
            "frame":{"x":480,"y":0,"w":100,"h":40}
        }),
    )
    .unwrap();
    let old_kind = s
        .course
        .slide("slide1")
        .unwrap()
        .object("rekind_btn")
        .unwrap()
        .0
        .kind
        .clone();
    s.execute(
        "object.update",
        &json!({
            "slide":"slide1","object":"rekind_btn",
            "kind":{"type":"button","label":"New","fill":"#CC3344"},
            "button_set":"tabs"
        }),
    )
    .unwrap();
    let rekind = s
        .course
        .slide("slide1")
        .unwrap()
        .object("rekind_btn")
        .unwrap()
        .0;
    assert_eq!(rekind.button_set.as_deref(), Some("tabs"));
    let expected_new = default_selected_state(&s.course.theme, &rekind.kind);
    let expected_old = default_selected_state(&s.course.theme, &old_kind);
    assert_ne!(expected_new, expected_old);
    assert_eq!(rekind.states, vec![expected_new]);
}
