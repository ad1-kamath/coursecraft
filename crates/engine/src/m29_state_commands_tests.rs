use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, cmd: &str, params: Json) -> Json {
    s.execute(cmd, &params)
        .unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
}

fn add_button(s: &mut Session, id: &str) {
    ok(
        s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": id,
            "kind": { "type": "button", "label": "Go" },
            "frame": { "x": 40, "y": 40, "w": 160, "h": 48 }
        }),
    );
}

#[test]
fn duplicate_state_clones_overrides_after_source_and_numbers_copies() {
    let mut s = Session::blank("Dup State");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": { "name": "hover", "fill": "#112233", "text": "Hovered" }
        }),
    );
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": { "name": "visited", "fill": "#445566" }
        }),
    );

    let r1 = ok(
        &mut s,
        "object.duplicate_state",
        json!({ "slide": "slide1", "object": "btn", "name": "hover" }),
    );
    assert_eq!(r1["name"], "hover copy");

    let r2 = ok(
        &mut s,
        "object.duplicate_state",
        json!({ "slide": "slide1", "object": "btn", "name": "hover" }),
    );
    assert_eq!(r2["name"], "hover copy 2");

    let (obj, _) = s.course.slide("slide1").unwrap().object("btn").unwrap();
    let names: Vec<&str> = obj.states.iter().map(|st| st.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["hover", "hover copy 2", "hover copy", "visited"]
    );
    assert_eq!(obj.states[1].fill.as_ref().unwrap().0, "#112233");
    assert_eq!(obj.states[1].text.as_deref(), Some("Hovered"));
}

#[test]
fn duplicate_state_undo_and_redo_restore_exact_course() {
    let mut s = Session::blank("Dup Undo");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": { "name": "hover", "fill": "#112233" }
        }),
    );
    let before = s.course.clone();
    ok(
        &mut s,
        "object.duplicate_state",
        json!({ "slide": "slide1", "object": "btn", "name": "hover" }),
    );
    let after = s.course.clone();
    assert_ne!(before, after);

    s.undo().unwrap();
    assert_eq!(s.course, before);

    s.redo().unwrap();
    assert_eq!(s.course, after);
}

#[test]
fn duplicate_state_refuses_when_at_max_states() {
    let mut s = Session::blank("Max States");
    add_button(&mut s, "btn");
    for i in 0..coursecraft_course::MAX_STATES_PER_OBJECT {
        ok(
            &mut s,
            "object.add_state",
            json!({
                "slide": "slide1",
                "object": "btn",
                "state": { "name": format!("s{i}") }
            }),
        );
    }
    assert!(
        s.execute(
            "object.duplicate_state",
            &json!({ "slide": "slide1", "object": "btn", "name": "s0" })
        )
        .is_err()
    );
}

#[test]
fn rename_state_rewrites_initial_triggers_conditions_and_correct_when() {
    let mut s = Session::blank("Rename State");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": { "name": "active", "fill": "#224466" }
        }),
    );
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": "slide1",
            "object": "btn",
            "initial_state": "active"
        }),
    );

    // Base trigger: Event::StateChanges + nested Condition::All([Not(ObjectState)])
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": "slide1",
            "trigger": {
                "when": { "event": "state_changes", "object": "btn", "to": "active" },
                "action": { "action": "pause_timeline" },
                "condition": {
                    "all": [{
                        "not": {
                            "object_state": { "object": "btn", "state": "active", "is": false }
                        }
                    }]
                }
            }
        }),
    );

    // Layer trigger: Action::ChangeState
    ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "id": "layer1", "title": "L1" }),
    );
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": "slide1",
            "layer": "layer1",
            "trigger": {
                "when": { "event": "timeline_starts" },
                "action": { "action": "change_state", "object": "btn", "state": "active" }
            }
        }),
    );

    // Freeform question with correct_when referencing ObjectState
    ok(
        &mut s,
        "question.set",
        json!({
            "slide": "slide1",
            "question": {
                "kind": "freeform",
                "prompt": "Make btn active",
                "choices": [],
                "correct_when": { "object_state": { "object": "btn", "state": "active", "is": true } }
            }
        }),
    );

    let before = s.course.clone();
    ok(
        &mut s,
        "object.rename_state",
        json!({ "slide": "slide1", "object": "btn", "from": "active", "to": "chosen" }),
    );

    let issues = s.course.validate();
    assert!(
        issues
            .iter()
            .all(|i| i.severity != coursecraft_course::Severity::Error),
        "renamed course must validate cleanly: {issues:?}"
    );

    let sl = s.course.slide("slide1").unwrap();
    let (obj, _) = sl.object("btn").unwrap();
    assert_eq!(obj.states[0].name, "chosen");
    assert_eq!(obj.initial_state, "chosen");

    let after = s.course.clone();
    s.undo().unwrap();
    assert_eq!(s.course, before);

    s.redo().unwrap();
    assert_eq!(s.course, after);
}

#[test]
fn rename_state_refuses_reserved_empty_too_long_or_duplicate_names() {
    let mut s = Session::blank("Rename Refusals");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": { "name": "active", "fill": "#112233" }
        }),
    );
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": { "name": "hover", "fill": "#445566" }
        }),
    );
    let before = s.course.clone();
    let long = "x".repeat(coursecraft_course::MAX_STATE_NAME_CHARS + 1);
    for bad_to in ["normal", "hidden", "", "   ", long.as_str(), "hover"] {
        assert!(
            s.execute(
                "object.rename_state",
                &json!({ "slide": "slide1", "object": "btn", "from": "active", "to": bad_to })
            )
            .is_err(),
            "should reject renaming to {bad_to:?}"
        );
        assert_eq!(s.course, before);
    }
}

#[test]
fn add_state_refuses_reserved_empty_too_long_duplicate_master_or_over_limit() {
    let mut s = Session::blank("Add Refusals");
    add_button(&mut s, "btn");
    let long = "x".repeat(coursecraft_course::MAX_STATE_NAME_CHARS + 1);
    for bad_name in ["normal", "hidden", "", "   ", long.as_str()] {
        assert!(
            s.execute(
                "object.add_state",
                &json!({ "slide": "slide1", "object": "btn", "state": { "name": bad_name } })
            )
            .is_err(),
            "add_state should reject {bad_name:?}"
        );
    }

    // Masters take states since M76
    let m_id = ok(&mut s, "master.add", json!({ "title": "M" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let m_obj = ok(
        &mut s,
        "object.add",
        json!({
            "slide": m_id,
            "kind": { "type": "button", "label": "M" },
            "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "object.add_state",
        json!({ "slide": m_id, "object": m_obj, "state": { "name": "hover" } }),
    );

    // Limit refusal (> 32)
    for i in 0..coursecraft_course::MAX_STATES_PER_OBJECT {
        ok(
            &mut s,
            "object.add_state",
            json!({
                "slide": "slide1",
                "object": "btn",
                "state": { "name": format!("s{i}") }
            }),
        );
    }
    assert!(
        s.execute(
            "object.add_state",
            &json!({ "slide": "slide1", "object": "btn", "state": { "name": "s_extra" } })
        )
        .is_err()
    );
}

#[test]
fn reorder_state_moves_state_and_undoes_redoes() {
    let mut s = Session::blank("Reorder State");
    add_button(&mut s, "btn");
    for name in ["a", "b", "c"] {
        ok(
            &mut s,
            "object.add_state",
            json!({ "slide": "slide1", "object": "btn", "state": { "name": name } }),
        );
    }
    let before = s.course.clone();
    ok(
        &mut s,
        "object.reorder_state",
        json!({ "slide": "slide1", "object": "btn", "name": "c", "index": 0 }),
    );
    let after = s.course.clone();
    let (obj, _) = s.course.slide("slide1").unwrap().object("btn").unwrap();
    let names: Vec<&str> = obj.states.iter().map(|st| st.name.as_str()).collect();
    assert_eq!(names, vec!["c", "a", "b"]);

    s.undo().unwrap();
    assert_eq!(s.course, before);

    s.redo().unwrap();
    assert_eq!(s.course, after);
}

#[test]
fn reorder_state_refuses_out_of_range_or_unknown_state() {
    let mut s = Session::blank("Reorder Refusals");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({ "slide": "slide1", "object": "btn", "state": { "name": "a" } }),
    );
    assert!(
        s.execute(
            "object.reorder_state",
            &json!({ "slide": "slide1", "object": "btn", "name": "a", "index": 1 })
        )
        .is_err()
    );
    assert!(
        s.execute(
            "object.reorder_state",
            &json!({ "slide": "slide1", "object": "btn", "name": "missing", "index": 0 })
        )
        .is_err()
    );
}

#[test]
fn paste_onto_master_keeps_states_and_initial_state() {
    let mut s = Session::blank("Master Paste");
    let m_id = ok(&mut s, "master.add", json!({ "title": "M" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let pasted = ok(
        &mut s,
        "object.paste",
        json!({
            "slide": m_id,
            "objects": [{
                "id": "btn_src",
                "name": "Button",
                "kind": { "type": "button", "label": "Hi" },
                "frame": { "x": 10, "y": 10, "w": 120, "h": 40 },
                "initial_state": "active",
                "states": [{ "name": "active", "fill": "#112233" }]
            }]
        }),
    );
    let new_id = pasted["id"].as_str().unwrap();
    let master = s.course.master(&m_id).unwrap();
    let (obj, _) = master.object(new_id).unwrap();
    assert_eq!(obj.states.len(), 1);
    assert_eq!(obj.initial_state, "active");
}

#[test]
fn patch_state_partial_set_preserves_other_fields() {
    let mut s = Session::blank("Patch State");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": { "name": "hover", "text": "Keep me" }
        }),
    );

    ok(
        &mut s,
        "object.patch_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "name": "hover",
            "patch": {
                "fill_style": {
                    "type": "linear",
                    "angle": 90.0,
                    "stops": [
                        { "color": "#112233", "position": 0.0 },
                        { "color": "#445566", "position": 1.0 }
                    ]
                },
                "glow": { "color": "#2F6FEB", "size": 12.0 }
            }
        }),
    );

    let (obj, _) = s.course.slide("slide1").unwrap().object("btn").unwrap();
    let st = &obj.states[0];
    assert_eq!(st.text.as_deref(), Some("Keep me"));
    assert!(st.fill_style.is_some());
    assert_eq!(st.glow.as_ref().unwrap().size, 12.0);
}

#[test]
fn patch_state_clear_flag_and_null_reset_to_inherit() {
    let mut s = Session::blank("Patch Clear");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": {
                "name": "hover",
                "outline": { "color": "#000000", "width": 2.0 },
                "glow": { "color": "#2F6FEB", "size": 8.0 }
            }
        }),
    );

    ok(
        &mut s,
        "object.patch_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "name": "hover",
            "patch": {
                "clear_outline": true,
                "glow": null
            }
        }),
    );

    let (obj, _) = s.course.slide("slide1").unwrap().object("btn").unwrap();
    let st = &obj.states[0];
    assert!(st.outline.is_none());
    assert!(st.clear_outline);
    assert!(st.glow.is_none());

    // Setting outline: null clears clear_outline back to Inherit.
    ok(
        &mut s,
        "object.patch_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "name": "hover",
            "patch": { "outline": null }
        }),
    );
    let (obj, _) = s.course.slide("slide1").unwrap().object("btn").unwrap();
    assert!(!obj.states[0].clear_outline);
    assert!(obj.states[0].outline.is_none());
}

#[test]
fn patch_state_reset_all_clears_overrides_and_undoes_in_one_step() {
    let mut s = Session::blank("Patch Reset All");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": {
                "name": "hover",
                "fill": "#112233",
                "text": "Hover",
                "opacity": 0.5,
                "clear_shadow": true
            }
        }),
    );
    let before = s.course.clone();
    ok(
        &mut s,
        "object.patch_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "name": "hover",
            "reset_all": true,
            "patch": {}
        }),
    );
    let (obj, _) = s.course.slide("slide1").unwrap().object("btn").unwrap();
    assert_eq!(obj.states[0].name, "hover");
    assert!(obj.states[0].fill.is_none());
    assert!(obj.states[0].text.is_none());
    assert!(obj.states[0].opacity.is_none());
    assert!(!obj.states[0].clear_shadow);

    s.undo().unwrap();
    assert_eq!(s.course, before);
}

#[test]
fn b01_patch_state_reset_all_preserves_state_extras_and_undoes_cleanly() {
    let mut s = Session::blank("Reset All Preserves Extras");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": {
                "name": "hover",
                "fill": "#112233",
                "glow": { "color": "#FFAA00", "size": 8.0 },
                "clear_shadow": true,
                "extras": [
                    {
                        "id": "ex1",
                        "name": "Badge",
                        "kind": { "type": "shape", "shape": "ellipse", "fill": "#FF0000" },
                        "frame": { "x": 10.0, "y": -10.0, "w": 24.0, "h": 24.0 }
                    },
                    {
                        "id": "ex2",
                        "name": "Tag",
                        "kind": { "type": "text", "text": "New" },
                        "frame": { "x": 40.0, "y": 0.0, "w": 50.0, "h": 20.0 }
                    }
                ]
            }
        }),
    );
    let before = s.course.clone();
    ok(
        &mut s,
        "object.patch_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "name": "hover",
            "reset_all": true,
            "patch": {}
        }),
    );
    let (obj, _) = s.course.slide("slide1").unwrap().object("btn").unwrap();
    let hover = &obj.states[0];
    assert_eq!(hover.name, "hover");
    assert!(hover.fill.is_none());
    assert!(hover.glow.is_none());
    assert!(!hover.clear_shadow);
    assert_eq!(hover.extras.len(), 2);
    assert_eq!(hover.extras[0].id, "ex1");
    assert_eq!(hover.extras[1].id, "ex2");

    s.undo().unwrap();
    assert_eq!(s.course, before);
}

#[test]
fn patch_state_rejects_unknown_key_and_mutual_exclusion_without_mutating_course() {
    let mut s = Session::blank("Patch Refusal");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": { "name": "hover", "fill": "#112233" }
        }),
    );
    let before = s.course.clone();

    let err_unknown = s
        .execute(
            "object.patch_state",
            &json!({
                "slide": "slide1",
                "object": "btn",
                "name": "hover",
                "patch": { "unknown_field": 42 }
            }),
        )
        .unwrap_err();
    assert!(err_unknown.to_string().contains("unknown"), "{err_unknown}");
    assert_eq!(s.course, before);

    let err_mutex = s
        .execute(
            "object.patch_state",
            &json!({
                "slide": "slide1",
                "object": "btn",
                "name": "hover",
                "patch": {
                    "outline": { "color": "#000000", "width": 2.0 },
                    "clear_outline": true
                }
            }),
        )
        .unwrap_err();
    assert!(
        err_mutex.to_string().contains("clear_outline"),
        "{err_mutex}"
    );
    assert_eq!(s.course, before);
}

#[test]
fn state_add_extra_adds_all_four_kinds_with_auto_id_and_undoes_redoes() {
    let mut s = Session::blank("Add Extra");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": { "name": "hover" }
        }),
    );

    let before = s.course.clone();
    let r1 = ok(
        &mut s,
        "object.state_add_extra",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": "hover",
            "extra": {
                "kind": { "type": "shape", "shape": "ellipse", "fill": "#22AA44" },
                "frame": { "x": -8.0, "y": -8.0, "w": 24.0, "h": 24.0 }
            }
        }),
    );
    assert_eq!(r1["id"], "extra_1");

    let r2 = ok(
        &mut s,
        "object.state_add_extra",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": "hover",
            "extra": {
                "kind": { "type": "image", "src": "check.png", "alt": "Done" },
                "frame": { "x": 10.0, "y": 10.0, "w": 16.0, "h": 16.0 }
            }
        }),
    );
    assert_eq!(r2["id"], "extra_2");

    let r3 = ok(
        &mut s,
        "object.state_add_extra",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": "hover",
            "extra": {
                "id": "custom_txt",
                "kind": { "type": "text", "text": "New!" },
                "frame": { "x": 0.0, "y": 30.0, "w": 50.0, "h": 20.0 }
            }
        }),
    );
    assert_eq!(r3["id"], "custom_txt");

    let r4 = ok(
        &mut s,
        "object.state_add_extra",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": "hover",
            "extra": {
                "kind": {
                    "type": "path",
                    "points": [{"x": 0.0, "y": 0.0}, {"x": 1.0, "y": 1.0}],
                    "outline": { "color": "#000000", "width": 2.0 }
                },
                "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }
            }
        }),
    );
    assert_eq!(r4["id"], "extra_3");

    let after = s.course.clone();
    let (obj, _) = s.course.slide("slide1").unwrap().object("btn").unwrap();
    assert_eq!(obj.states[0].extras.len(), 4);

    for _ in 0..4 {
        s.undo().unwrap();
    }
    assert_eq!(s.course, before);

    for _ in 0..4 {
        s.redo().unwrap();
    }
    assert_eq!(s.course, after);
}

#[test]
fn state_add_extra_rejects_over_limit_and_unsafe_image_src() {
    let mut s = Session::blank("Add Extra Refusal");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": { "name": "hover" }
        }),
    );

    let before_unsafe = s.course.clone();
    assert!(
        s.execute(
            "object.state_add_extra",
            &json!({
                "slide": "slide1",
                "object": "btn",
                "state": "hover",
                "extra": {
                    "kind": { "type": "image", "src": "../secret.png" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 20.0, "h": 20.0 }
                }
            })
        )
        .is_err()
    );
    assert_eq!(s.course, before_unsafe);

    for _ in 0..coursecraft_course::MAX_STATE_EXTRAS {
        ok(
            &mut s,
            "object.state_add_extra",
            json!({
                "slide": "slide1",
                "object": "btn",
                "state": "hover",
                "extra": {
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
                }
            }),
        );
    }

    let before_17th = s.course.clone();
    assert!(
        s.execute(
            "object.state_add_extra",
            &json!({
                "slide": "slide1",
                "object": "btn",
                "state": "hover",
                "extra": {
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
                }
            })
        )
        .is_err()
    );
    assert_eq!(s.course, before_17th);
}

#[test]
fn state_update_extra_patches_fields_clears_shadow_and_undoes_redoes() {
    let mut s = Session::blank("Update Extra");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({ "slide": "slide1", "object": "btn", "state": { "name": "hover" } }),
    );
    ok(
        &mut s,
        "object.state_add_extra",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": "hover",
            "extra": {
                "id": "badge",
                "kind": { "type": "shape", "shape": "ellipse", "fill": "#22AA44" },
                "frame": { "x": 0.0, "y": 0.0, "w": 20.0, "h": 20.0 },
                "shadow": { "color": "#000000", "blur": 4.0, "offset_x": 1.0, "offset_y": 1.0 }
            }
        }),
    );

    let before = s.course.clone();
    ok(
        &mut s,
        "object.state_update_extra",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": "hover",
            "extra": "badge",
            "patch": {
                "name": "Star",
                "frame": { "x": -4.0, "y": -4.0, "w": 30.0, "h": 30.0 },
                "rotation": 30.0,
                "opacity": 0.75,
                "flip_h": true,
                "kind": { "type": "shape", "shape": "star_5", "fill": "#FFCC00" },
                "shadow": null
            }
        }),
    );
    let after = s.course.clone();
    let (obj, _) = s.course.slide("slide1").unwrap().object("btn").unwrap();
    let ex = &obj.states[0].extras[0];
    assert_eq!(ex.name, "Star");
    assert_eq!(ex.frame.x, -4.0);
    assert_eq!(ex.frame.w, 30.0);
    assert_eq!(ex.rotation, 30.0);
    assert_eq!(ex.opacity, 0.75);
    assert!(ex.flip_h);
    assert!(ex.shadow.is_none());

    s.undo().unwrap();
    assert_eq!(s.course, before);

    s.redo().unwrap();
    assert_eq!(s.course, after);
}

#[test]
fn state_update_extra_rejects_unknown_key_and_invalid_frame_without_mutating() {
    let mut s = Session::blank("Update Extra Refusal");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({ "slide": "slide1", "object": "btn", "state": { "name": "hover" } }),
    );
    ok(
        &mut s,
        "object.state_add_extra",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": "hover",
            "extra": {
                "id": "badge",
                "kind": { "type": "shape", "shape": "ellipse", "fill": "#22AA44" },
                "frame": { "x": 0.0, "y": 0.0, "w": 20.0, "h": 20.0 }
            }
        }),
    );

    let before = s.course.clone();
    let err_unknown = s
        .execute(
            "object.state_update_extra",
            &json!({
                "slide": "slide1",
                "object": "btn",
                "state": "hover",
                "extra": "badge",
                "patch": { "bogus": 1 }
            }),
        )
        .unwrap_err();
    assert!(err_unknown.to_string().contains("unknown"), "{err_unknown}");
    assert_eq!(s.course, before);

    assert!(
        s.execute(
            "object.state_update_extra",
            &json!({
                "slide": "slide1",
                "object": "btn",
                "state": "hover",
                "extra": "badge",
                "patch": { "frame": { "x": 0.0, "y": 0.0, "w": -10.0, "h": 20.0 } }
            })
        )
        .is_err()
    );
    assert_eq!(s.course, before);
}

#[test]
fn state_delete_extra_and_reorder_extra_mutate_error_and_undo_redo() {
    let mut s = Session::blank("Delete & Reorder Extra");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({ "slide": "slide1", "object": "btn", "state": { "name": "hover" } }),
    );
    for id in ["e0", "e1", "e2"] {
        ok(
            &mut s,
            "object.state_add_extra",
            json!({
                "slide": "slide1",
                "object": "btn",
                "state": "hover",
                "extra": {
                    "id": id,
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                    "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
                }
            }),
        );
    }

    // Reorder 0 -> 2
    let before_reorder = s.course.clone();
    ok(
        &mut s,
        "object.state_reorder_extra",
        json!({ "slide": "slide1", "object": "btn", "state": "hover", "extra": "e0", "index": 2 }),
    );
    let after_reorder = s.course.clone();
    let (obj, _) = s.course.slide("slide1").unwrap().object("btn").unwrap();
    let ids: Vec<&str> = obj.states[0].extras.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, vec!["e1", "e2", "e0"]);

    // Out-of-bounds index errors without mutating
    assert!(
        s.execute(
            "object.state_reorder_extra",
            &json!({ "slide": "slide1", "object": "btn", "state": "hover", "extra": "e1", "index": 3 })
        )
        .is_err()
    );
    assert_eq!(s.course, after_reorder);

    s.undo().unwrap();
    assert_eq!(s.course, before_reorder);
    s.redo().unwrap();
    assert_eq!(s.course, after_reorder);

    // Delete missing ID errors without mutating
    assert!(
        s.execute(
            "object.state_delete_extra",
            &json!({ "slide": "slide1", "object": "btn", "state": "hover", "extra": "missing" })
        )
        .is_err()
    );
    assert_eq!(s.course, after_reorder);

    // Delete e2 and undo/redo
    ok(
        &mut s,
        "object.state_delete_extra",
        json!({ "slide": "slide1", "object": "btn", "state": "hover", "extra": "e2" }),
    );
    let after_delete = s.course.clone();
    let (obj, _) = s.course.slide("slide1").unwrap().object("btn").unwrap();
    let ids: Vec<&str> = obj.states[0].extras.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, vec!["e1", "e0"]);

    s.undo().unwrap();
    assert_eq!(s.course, after_reorder);
    s.redo().unwrap();
    assert_eq!(s.course, after_delete);
}

#[test]
fn copy_paste_duplicate_and_template_preserve_state_extras() {
    let mut s = Session::blank("E15 Extras");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({ "slide": "slide1", "object": "btn", "state": { "name": "hover" } }),
    );
    ok(
        &mut s,
        "object.state_add_extra",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": "hover",
            "extra": {
                "id": "badge",
                "name": "Badge",
                "kind": { "type": "shape", "shape": "ellipse", "fill": "#22AA44" },
                "frame": { "x": -6.0, "y": -6.0, "w": 20.0, "h": 20.0 }
            }
        }),
    );

    // 1. object.duplicate
    let dup = ok(
        &mut s,
        "object.duplicate",
        json!({ "slide": "slide1", "object": "btn" }),
    );
    let dup_id = dup["id"].as_str().unwrap().to_owned();
    let (dup_obj, _) = s.course.slide("slide1").unwrap().object(&dup_id).unwrap();
    assert_eq!(dup_obj.states[0].extras.len(), 1);
    assert_eq!(dup_obj.states[0].extras[0].id, "badge");

    // 2. slide.duplicate
    let sdup = ok(&mut s, "slide.duplicate", json!({ "slide": "slide1" }));
    let sdup_id = sdup["id"].as_str().unwrap().to_owned();
    let sdup_obj = s
        .course
        .slide(&sdup_id)
        .unwrap()
        .objects
        .iter()
        .find(|o| o.states.iter().any(|st| st.extras.len() == 1))
        .expect("duplicated slide object should preserve extras");
    assert_eq!(sdup_obj.states[0].extras[0].id, "badge");

    // 3. layer.duplicate
    let layer = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "L1" }),
    );
    let layer_id = layer["id"].as_str().unwrap().to_owned();
    let btn = s
        .course
        .slide("slide1")
        .unwrap()
        .object("btn")
        .unwrap()
        .0
        .clone();
    let paste_layer = ok(
        &mut s,
        "object.paste",
        json!({ "slide": "slide1", "layer": layer_id, "objects": [btn] }),
    );
    let pasted_id = paste_layer["ids"][0].as_str().unwrap().to_owned();
    let ldup = ok(
        &mut s,
        "layer.duplicate",
        json!({ "slide": "slide1", "layer": layer_id }),
    );
    let ldup_id = ldup["id"].as_str().unwrap().to_owned();
    let ldup_layer = s
        .course
        .slide("slide1")
        .unwrap()
        .layers
        .iter()
        .find(|l| l.id == ldup_id)
        .unwrap();
    let ldup_obj = ldup_layer
        .objects
        .iter()
        .find(|o| o.states.iter().any(|st| st.extras.len() == 1))
        .expect("duplicated layer object should preserve extras");
    assert_eq!(ldup_obj.states[0].extras[0].id, "badge");
    assert!(!pasted_id.is_empty());

    // 4. template.save / template.add_slide
    let tpl = ok(
        &mut s,
        "template.save",
        json!({ "slide": "slide1", "title": "Rich Template" }),
    );
    let tpl_id = tpl["id"].as_str().unwrap().to_owned();
    let from_tpl = ok(
        &mut s,
        "template.add_slide",
        json!({ "template": tpl_id, "scene": "scene1" }),
    );
    let from_tpl_id = from_tpl["id"].as_str().unwrap().to_owned();
    let tpl_obj = s
        .course
        .slide(&from_tpl_id)
        .unwrap()
        .objects
        .iter()
        .find(|o| o.states.iter().any(|st| st.extras.len() == 1))
        .expect("template slide object should preserve extras");
    assert_eq!(tpl_obj.states[0].extras[0].id, "badge");

    // 5. object.paste onto a master keeps states (including extras) since M76
    let master = ok(&mut s, "master.add", json!({ "title": "M" }));
    let master_id = master["id"].as_str().unwrap().to_owned();
    let btn = s
        .course
        .slide("slide1")
        .unwrap()
        .object("btn")
        .unwrap()
        .0
        .clone();
    let master_paste = ok(
        &mut s,
        "object.paste",
        json!({ "slide": master_id, "objects": [btn] }),
    );
    let mp_id = master_paste["ids"][0].as_str().unwrap().to_owned();
    let (mp_obj, _) = s.course.slide(&master_id).unwrap().object(&mp_id).unwrap();
    assert_eq!(mp_obj.states.len(), 1);
    assert_eq!(mp_obj.states[0].extras.len(), 1);
}

#[test]
fn m50_s2_rename_state_on_interactive_group_member_rewrites_group_refs() {
    let mut s = Session::blank("Group State Rename");
    add_button(&mut s, "btn1");
    add_button(&mut s, "btn2");
    let grp = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["btn1", "btn2"] }),
    );
    let gid = grp["group"].as_str().unwrap().to_owned();
    ok(
        &mut s,
        "group.set_interactive",
        json!({ "slide": "slide1", "group": gid, "interactive": true, "name": "Card" }),
    );

    ok(
        &mut s,
        "object.add_state",
        json!({ "slide": "slide1", "object": "btn1", "state": { "name": "active" } }),
    );
    ok(
        &mut s,
        "group.update",
        json!({ "slide": "slide1", "group": gid, "initial_state": "active" }),
    );
    ok(
        &mut s,
        "trigger.add",
        json!({
            "slide": "slide1",
            "trigger": {
                "when": { "event": "click", "object": "btn2" },
                "action": { "action": "change_state", "object": gid, "state": "active" }
            }
        }),
    );

    ok(
        &mut s,
        "object.rename_state",
        json!({ "slide": "slide1", "object": "btn1", "from": "active", "to": "selected_card" }),
    );

    let slide = s.course.slide("slide1").unwrap();
    let (group, _) = slide.interactive_group(&gid).unwrap();
    assert_eq!(group.initial_state, "selected_card");
    assert_eq!(
        slide.triggers[0].action,
        coursecraft_course::Action::ChangeState {
            object: gid,
            state: "selected_card".to_owned(),
        }
    );
}

// ---------------------------------------------------------------------------
// M69 S5: state commands validate their input themselves
// ---------------------------------------------------------------------------

fn add_hover_state(s: &mut Session) {
    ok(
        s,
        "object.add_state",
        json!({ "slide": "slide1", "object": "btn", "state": { "name": "hover" } }),
    );
}

/// Break the course on purpose so `keep_valid` stops checking.
fn make_course_invalid(s: &mut Session) {
    s.course.scenes[0].slides[0].objects[0].initial_state = "ghost".to_owned();
    s.revision += 1;
    assert!(!s.is_playable(), "the course must be invalid for this test");
}

fn extra_json(id: Option<&str>) -> Json {
    let mut extra = json!({
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
        "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
    });
    if let (Some(id), Some(map)) = (id, extra.as_object_mut()) {
        map.insert("id".into(), json!(id));
    }
    extra
}

#[test]
fn m69_delete_state_refuses_master_slides() {
    let mut s = Session::blank("Delete Master State");
    add_button(&mut s, "btn");
    add_hover_state(&mut s);
    let master = ok(&mut s, "master.add", json!({ "title": "M" }));
    let master_id = master["id"].as_str().unwrap().to_owned();
    let before = s.course.clone();
    let err = s
        .execute(
            "object.delete_state",
            &json!({ "slide": master_id, "object": "btn", "name": "hover" }),
        )
        .expect_err("master states are refused");
    assert!(err.to_string().contains("master"), "{err}");
    assert_eq!(s.course, before);
}

#[test]
fn m69_state_add_extra_rejects_bad_and_duplicate_ids_even_on_an_invalid_course() {
    let mut s = Session::blank("Add Extra Ids");
    add_button(&mut s, "btn");
    add_hover_state(&mut s);
    ok(
        &mut s,
        "object.state_add_extra",
        json!({ "slide": "slide1", "object": "btn", "state": "hover", "extra": extra_json(Some("badge")) }),
    );
    make_course_invalid(&mut s);
    let before = s.course.clone();
    for id in ["badge", "has space", "bad/id"] {
        assert!(
            s.execute(
                "object.state_add_extra",
                &json!({ "slide": "slide1", "object": "btn", "state": "hover", "extra": extra_json(Some(id)) }),
            )
            .is_err(),
            "extra id {id:?} must be refused"
        );
        assert_eq!(s.course, before);
    }
    // Empty id still gets an automatic id.
    ok(
        &mut s,
        "object.state_add_extra",
        json!({ "slide": "slide1", "object": "btn", "state": "hover", "extra": extra_json(None) }),
    );
}

#[test]
fn m69_update_state_rejects_conflicting_fields_bad_colors_and_duplicate_extras_on_an_invalid_course()
 {
    let mut s = Session::blank("Update State Checks");
    add_button(&mut s, "btn");
    add_hover_state(&mut s);
    make_course_invalid(&mut s);
    let before = s.course.clone();
    let fill_style = json!({ "type": "linear", "angle": 0.0, "stops": [
        { "offset": 0.0, "color": "#000000" }, { "offset": 1.0, "color": "#FFFFFF" }
    ] });
    let bad_states = [
        json!({ "name": "hover", "fill_style": fill_style, "clear_fill_style": true }),
        json!({ "name": "hover", "fill": "not-a-color" }),
        json!({ "name": "hover", "extras": [
            { "id": "a", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
              "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 } },
            { "id": "a", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
              "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 } }
        ] }),
    ];
    for state in bad_states {
        assert!(
            s.execute(
                "object.update_state",
                &json!({ "slide": "slide1", "object": "btn", "state": state }),
            )
            .is_err(),
            "{state} must be refused"
        );
        assert_eq!(s.course, before);
    }
}

#[test]
fn m69_update_state_accepts_a_100_char_extra_id_and_a_hidden_named_state() {
    let mut s = Session::blank("Long Extra Id");
    add_button(&mut s, "btn");
    add_hover_state(&mut s);
    let long_id = "x".repeat(100);
    let state = json!({ "name": "hover", "extras": [{
        "id": long_id,
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
        "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
    }] });
    ok(
        &mut s,
        "object.update_state",
        json!({ "slide": "slide1", "object": "btn", "state": state }),
    );
    // 129 characters is over the limit `validate` uses.
    let too_long = json!({ "name": "hover", "extras": [{
        "id": "x".repeat(129),
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
        "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
    }] });
    assert!(
        s.execute(
            "object.update_state",
            &json!({ "slide": "slide1", "object": "btn", "state": too_long }),
        )
        .is_err()
    );
    // `validate` only warns about `hidden`, so the command check allows it.
    s.course.scenes[0].slides[0].objects[0]
        .states
        .push(coursecraft_course::StateDef {
            name: "hidden".to_owned(),
            ..Default::default()
        });
    s.revision += 1;
    ok(
        &mut s,
        "object.update_state",
        json!({ "slide": "slide1", "object": "btn", "state": { "name": "hidden", "fill": "#112233" } }),
    );
}

#[test]
fn m87_patch_state_sets_clamps_and_resets_scale_with_undo() {
    let mut s = Session::blank("Scale State");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({ "slide": "slide1", "object": "btn", "state": { "name": "hover" } }),
    );
    let scale_of = |s: &Session| {
        s.course
            .slide("slide1")
            .unwrap()
            .object("btn")
            .unwrap()
            .0
            .states[0]
            .scale
    };
    ok(
        &mut s,
        "object.patch_state",
        json!({ "slide": "slide1", "object": "btn", "name": "hover", "patch": { "scale": 1.25 } }),
    );
    assert_eq!(scale_of(&s), Some(1.25));
    ok(
        &mut s,
        "object.patch_state",
        json!({ "slide": "slide1", "object": "btn", "name": "hover", "patch": { "scale": 99.0 } }),
    );
    assert_eq!(scale_of(&s), Some(5.0));
    s.undo().unwrap();
    assert_eq!(scale_of(&s), Some(1.25));
    ok(
        &mut s,
        "object.patch_state",
        json!({ "slide": "slide1", "object": "btn", "name": "hover", "patch": { "scale": null } }),
    );
    assert_eq!(scale_of(&s), None);
    assert!(
        s.execute(
            "object.patch_state",
            &json!({ "slide": "slide1", "object": "btn", "name": "hover", "patch": { "scale": "big" } }),
        )
        .is_err()
    );
}

#[test]
fn m87_set_state_transition_clamps_and_undoes() {
    let mut s = Session::blank("Transition");
    add_button(&mut s, "btn");
    let ms_of = |s: &Session| {
        s.course
            .slide("slide1")
            .unwrap()
            .object("btn")
            .unwrap()
            .0
            .state_transition_ms
    };
    assert_eq!(ms_of(&s), 0);
    ok(
        &mut s,
        "object.set_state_transition",
        json!({ "slide": "slide1", "object": "btn", "ms": 300 }),
    );
    assert_eq!(ms_of(&s), 300);
    ok(
        &mut s,
        "object.set_state_transition",
        json!({ "slide": "slide1", "objects": ["btn"], "ms": 99999 }),
    );
    assert_eq!(ms_of(&s), 2000);
    s.undo().unwrap();
    assert_eq!(ms_of(&s), 300);
    // Setting the same value is not an undo step.
    let depth = s.undo_len();
    ok(
        &mut s,
        "object.set_state_transition",
        json!({ "slide": "slide1", "object": "btn", "ms": 300 }),
    );
    assert_eq!(s.undo_len(), depth);
    assert!(
        s.execute(
            "object.set_state_transition",
            &json!({ "slide": "slide1", "object": "btn", "ms": -5 }),
        )
        .is_err()
    );
}

#[test]
fn m93_t4_patch_state_sets_clamps_resets_and_undoes_frame() {
    let mut s = Session::blank("Frame State");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": {
                "name": "expanded",
                "extras": [{
                    "id": "badge",
                    "kind": { "type": "shape", "shape": "ellipse", "fill": "#FF0000" },
                    "frame": { "x": 0, "y": 0, "w": 16, "h": 16 }
                }]
            }
        }),
    );
    let frame_of = |s: &Session| {
        s.course
            .slide("slide1")
            .unwrap()
            .object("btn")
            .unwrap()
            .0
            .states[0]
            .frame
    };

    ok(
        &mut s,
        "object.patch_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "name": "expanded",
            "patch": { "frame": { "x": 80.0, "y": 60.0, "w": 300.0, "h": 120.0 } }
        }),
    );
    assert_eq!(
        frame_of(&s),
        Some(coursecraft_course::Rect {
            x: 80.0,
            y: 60.0,
            w: 300.0,
            h: 120.0,
        })
    );

    ok(
        &mut s,
        "object.patch_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "name": "expanded",
            "patch": { "frame": { "x": 10.0, "y": 20.0, "w": 0.0, "h": -5.0 } }
        }),
    );
    assert_eq!(
        frame_of(&s),
        Some(coursecraft_course::Rect {
            x: 10.0,
            y: 20.0,
            w: coursecraft_course::MIN_STATE_FRAME_SIZE,
            h: coursecraft_course::MIN_STATE_FRAME_SIZE,
        })
    );

    s.undo().unwrap();
    assert_eq!(
        frame_of(&s),
        Some(coursecraft_course::Rect {
            x: 80.0,
            y: 60.0,
            w: 300.0,
            h: 120.0,
        })
    );
    s.redo().unwrap();
    assert_eq!(
        frame_of(&s),
        Some(coursecraft_course::Rect {
            x: 10.0,
            y: 20.0,
            w: coursecraft_course::MIN_STATE_FRAME_SIZE,
            h: coursecraft_course::MIN_STATE_FRAME_SIZE,
        })
    );

    ok(
        &mut s,
        "object.patch_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "name": "expanded",
            "patch": { "frame": null }
        }),
    );
    assert_eq!(frame_of(&s), None);

    ok(
        &mut s,
        "object.patch_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "name": "expanded",
            "patch": { "frame": { "x": 12.0, "y": 24.0, "w": 200.0, "h": 80.0 } }
        }),
    );
    let expected_before_invalid = Some(coursecraft_course::Rect {
        x: 12.0,
        y: 24.0,
        w: 200.0,
        h: 80.0,
    });
    assert_eq!(frame_of(&s), expected_before_invalid);

    let course_before_invalid = s.course.clone();
    for bad_frame in [
        json!({ "x": 1e39, "y": 0.0, "w": 100.0, "h": 50.0 }),
        json!({ "x": 0.0, "y": -1e39, "w": 100.0, "h": 50.0 }),
        json!({ "x": 0.0, "y": 0.0, "w": 1e39, "h": 50.0 }),
        json!({ "x": 0.0, "y": 0.0, "w": 100.0, "h": -1e39 }),
    ] {
        let err = s
            .execute(
                "object.patch_state",
                &json!({
                    "slide": "slide1",
                    "object": "btn",
                    "name": "expanded",
                    "patch": { "frame": bad_frame }
                }),
            )
            .unwrap_err();
        assert!(
            err.to_string().contains("finite"),
            "expected finiteness error for {bad_frame}, got: {err}"
        );
        assert_eq!(frame_of(&s), expected_before_invalid);
        assert_eq!(s.course, course_before_invalid);
    }

    ok(
        &mut s,
        "object.patch_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "name": "expanded",
            "reset_all": true
        }),
    );
    assert_eq!(frame_of(&s), None);
    assert_eq!(
        s.course
            .slide("slide1")
            .unwrap()
            .object("btn")
            .unwrap()
            .0
            .states[0]
            .extras
            .len(),
        1
    );

    let course_after_reset = s.course.clone();
    assert!(
        s.execute(
            "object.patch_state",
            &json!({
                "slide": "slide1",
                "object": "btn",
                "name": "expanded",
                "patch": { "frame": "invalid" }
            }),
        )
        .is_err()
    );
    assert_eq!(s.course, course_after_reset);
}

#[test]
fn m93_t4_add_and_update_state_with_frame() {
    let mut s = Session::blank("Add Update Frame");
    add_button(&mut s, "btn");
    ok(
        &mut s,
        "object.add_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": {
                "name": "tall",
                "frame": { "x": 40.0, "y": 40.0, "w": 160.0, "h": 120.0 }
            }
        }),
    );
    let frame_of = |s: &Session| {
        s.course
            .slide("slide1")
            .unwrap()
            .object("btn")
            .unwrap()
            .0
            .states[0]
            .frame
    };
    assert_eq!(
        frame_of(&s),
        Some(coursecraft_course::Rect {
            x: 40.0,
            y: 40.0,
            w: 160.0,
            h: 120.0,
        })
    );

    assert!(
        s.execute(
            "object.add_state",
            &json!({
                "slide": "slide1",
                "object": "btn",
                "state": {
                    "name": "bad_add",
                    "frame": { "x": "bad", "y": 0, "w": 100, "h": 50 }
                }
            }),
        )
        .is_err()
    );
    assert_eq!(
        s.course
            .slide("slide1")
            .unwrap()
            .object("btn")
            .unwrap()
            .0
            .states
            .len(),
        1
    );

    ok(
        &mut s,
        "object.update_state",
        json!({
            "slide": "slide1",
            "object": "btn",
            "state": {
                "name": "tall",
                "frame": { "x": 50.0, "y": 70.0, "w": 220.0, "h": 90.0 }
            }
        }),
    );
    assert_eq!(
        frame_of(&s),
        Some(coursecraft_course::Rect {
            x: 50.0,
            y: 70.0,
            w: 220.0,
            h: 90.0,
        })
    );

    assert!(
        s.execute(
            "object.update_state",
            &json!({
                "slide": "slide1",
                "object": "btn",
                "state": {
                    "name": "tall",
                    "frame": { "x": "bad", "y": 0, "w": 100, "h": 50 }
                }
            }),
        )
        .is_err()
    );
    assert_eq!(
        frame_of(&s),
        Some(coursecraft_course::Rect {
            x: 50.0,
            y: 70.0,
            w: 220.0,
            h: 90.0,
        })
    );

    // Direct in-memory checks on `validate_state_def` (deserializing `StateDef`
    // clamps hostile numbers before `validate_state_def` runs).
    let valid_def = coursecraft_course::StateDef {
        name: "tall".to_owned(),
        frame: Some(coursecraft_course::Rect {
            x: -100_000.0,
            y: 100_000.0,
            w: coursecraft_course::MIN_STATE_FRAME_SIZE,
            h: 100_000.0,
        }),
        ..Default::default()
    };
    crate::commands::validate_state_def("object.update_state", &valid_def).unwrap();

    for bad_rect in [
        coursecraft_course::Rect {
            x: f32::NAN,
            y: 0.0,
            w: 100.0,
            h: 50.0,
        },
        coursecraft_course::Rect {
            x: 0.0,
            y: f32::INFINITY,
            w: 100.0,
            h: 50.0,
        },
        coursecraft_course::Rect {
            x: 100_001.0,
            y: 0.0,
            w: 100.0,
            h: 50.0,
        },
        coursecraft_course::Rect {
            x: 0.0,
            y: -100_001.0,
            w: 100.0,
            h: 50.0,
        },
        coursecraft_course::Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 50.0,
        },
        coursecraft_course::Rect {
            x: 0.0,
            y: 0.0,
            w: 0.5,
            h: 50.0,
        },
        coursecraft_course::Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100_001.0,
        },
        coursecraft_course::Rect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: f32::NEG_INFINITY,
        },
    ] {
        let bad_def = coursecraft_course::StateDef {
            name: "tall".to_owned(),
            frame: Some(bad_rect),
            ..Default::default()
        };
        let err = crate::commands::validate_state_def("object.update_state", &bad_def).unwrap_err();
        assert!(
            err.to_string().contains("frame"),
            "expected frame error for {bad_rect:?}, got: {err}"
        );
    }
}
