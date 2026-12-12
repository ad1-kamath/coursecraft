//! Bug hunt Part A (States, Layers, Gradients) — engine command proofs.

use crate::Session;
use coursecraft_course::Course;
use serde_json::json;

fn basic_session() -> Session {
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "bh_a",
            "title": "Bug hunt A",
            "scenes": [{
                "id": "sc1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "objects": [
                        {
                            "id": "shp1",
                            "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#3B82F6",
                                "text": { "text": "Hello" }
                            }
                        },
                        {
                            "id": "shp2",
                            "frame": { "x": 350.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                            "kind": {
                                "type": "shape",
                                "shape": "rectangle",
                                "fill": "#10B981"
                            }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");
    Session::new(course)
}

#[test]
#[ignore = "BH-A20: layer.add accepts empty and whitespace-only layer names"]
fn layer_add_accepts_empty_and_whitespace_names() {
    let mut s = basic_session();
    let res_empty = s.execute("layer.add", &json!({ "slide": "s1", "name": "" }));
    let res_ws = s.execute("layer.add", &json!({ "slide": "s1", "name": "   " }));
    assert!(
        res_empty.is_err() && res_ws.is_err(),
        "layer.add should reject empty/whitespace names like layer.update does; got empty={res_empty:?}, ws={res_ws:?}"
    );
}

#[test]
#[ignore = "BH-A16: duplicating one member of an interactive group creates a 1-member interactive group"]
fn duplicate_single_member_of_interactive_group_creates_single_member_group() {
    let mut s = basic_session();
    let grouped = s
        .execute(
            "object.group",
            &json!({ "slide": "s1", "objects": ["shp1", "shp2"] }),
        )
        .expect("group");
    let gid = grouped["group"].as_str().expect("group id").to_owned();
    s.execute(
        "group.set_interactive",
        &json!({ "slide": "s1", "group": gid, "interactive": true }),
    )
    .expect("interactive");

    let dup = s
        .execute(
            "object.duplicate",
            &json!({ "slide": "s1", "object": "shp1" }),
        )
        .expect("duplicate succeeds");
    let new_id = dup["id"].as_str().expect("new id");
    let slide = s.course.slide("s1").unwrap();
    let (new_obj, _) = slide.object(new_id).unwrap();
    assert!(
        new_obj.group.is_none(),
        "duplicating a single member of an interactive group should not leave a 1-member interactive group; group={:?}, slide.groups={:?}",
        new_obj.group,
        slide.groups
    );
}

#[test]
fn gradient_angle_360_rejected_by_fill_style_and_state_and_background_commands() {
    let mut s = basic_session();
    let grad_360 = json!({
        "type": "linear",
        "angle": 360.0,
        "stops": [
            { "color": "#FF0000", "position": 0.0 },
            { "color": "#0000FF", "position": 1.0 }
        ]
    });

    let r_obj = s.execute(
        "object.set_fill_style",
        &json!({ "slide": "s1", "object": "shp1", "fill_style": grad_360 }),
    );
    s.execute(
        "object.add_state",
        &json!({ "slide": "s1", "object": "shp1", "state": { "name": "hover" } }),
    )
    .expect("add hover");
    let r_state = s.execute(
        "object.patch_state",
        &json!({
            "slide": "s1",
            "object": "shp1",
            "name": "hover",
            "patch": { "fill_style": grad_360 }
        }),
    );
    let r_bg = s.execute(
        "slide.set_background",
        &json!({ "slide": "s1", "fill_style": grad_360 }),
    );

    assert!(
        r_obj.is_ok() && r_state.is_ok() && r_bg.is_ok(),
        "360° gradient angle (produced by the UI Angle slider 0..=360) should be normalised to 0°; got obj={r_obj:?}, state={r_state:?}, bg={r_bg:?}"
    );
}

#[test]
#[ignore = "BH-A19: state commands accept case-variant built-in names 'Normal' and 'Hidden'"]
fn state_commands_accept_case_variant_builtin_names_normal_and_hidden() {
    let mut s = basic_session();
    let r_normal = s.execute(
        "object.add_state",
        &json!({ "slide": "s1", "object": "shp1", "state": { "name": "Normal" } }),
    );
    let r_hidden = s.execute(
        "object.add_state",
        &json!({ "slide": "s1", "object": "shp1", "state": { "name": "Hidden" } }),
    );
    assert!(
        r_normal.is_err() && r_hidden.is_err(),
        "object.add_state should reject case variants of built-in states 'Normal'/'Hidden' just as the UI does; got Normal={r_normal:?}, Hidden={r_hidden:?}"
    );
}

#[test]
#[ignore = "BH-A17: object.set_fill_style rejects closed Path objects"]
fn object_set_fill_style_rejects_closed_path() {
    let mut s = basic_session();
    s.execute(
        "object.add",
        &json!({
            "slide": "s1",
            "id": "p1",
            "frame": { "x": 100.0, "y": 250.0, "w": 120.0, "h": 120.0 },
            "kind": {
                "type": "path",
                "points": [
                    { "x": 0.0, "y": 0.0 },
                    { "x": 1.0, "y": 0.0 },
                    { "x": 0.5, "y": 1.0 }
                ],
                "closed": true,
                "fill": "#3B82F6",
                "outline": { "color": "#000000", "width": 2.0 }
            }
        }),
    )
    .expect("add closed path");

    let res = s.execute(
        "object.set_fill_style",
        &json!({
            "slide": "s1",
            "object": "p1",
            "fill_style": {
                "type": "linear",
                "angle": 45.0,
                "stops": [
                    { "color": "#FF0000", "position": 0.0 },
                    { "color": "#0000FF", "position": 1.0 }
                ]
            }
        }),
    );
    assert!(
        res.is_ok(),
        "closed path supports fill_style in model and renderer, so object.set_fill_style should accept it; got: {res:?}"
    );
}

#[test]
#[ignore = "BH-A21: object.patch_state with rotation -1e-20 fails validation after normalize_rotation rounds to 360.0"]
fn patch_state_tiny_negative_rotation_fails_validation() {
    let mut s = basic_session();
    s.execute(
        "object.add_state",
        &json!({ "slide": "s1", "object": "shp1", "state": { "name": "hover" } }),
    )
    .expect("add hover");
    let res = s.execute(
        "object.patch_state",
        &json!({
            "slide": "s1",
            "object": "shp1",
            "name": "hover",
            "patch": { "rotation": -1e-20 }
        }),
    );
    assert!(
        res.is_ok(),
        "patch_state with finite rotation -1e-20 should normalise to a valid angle in 0..360, got: {res:?}"
    );
}

#[test]
fn state_and_layer_undo_redo_regression() {
    let mut s = basic_session();
    s.execute(
        "object.add_state",
        &json!({ "slide": "s1", "object": "shp1", "state": { "name": "custom_a", "fill": "#FF0000" } }),
    )
    .expect("add state");
    s.execute(
        "object.rename_state",
        &json!({ "slide": "s1", "object": "shp1", "from": "custom_a", "to": "custom_b" }),
    )
    .expect("rename");
    assert!(
        s.course
            .slide("s1")
            .unwrap()
            .object("shp1")
            .unwrap()
            .0
            .has_state("custom_b")
    );
    assert!(s.undo().is_ok());
    assert!(
        s.course
            .slide("s1")
            .unwrap()
            .object("shp1")
            .unwrap()
            .0
            .has_state("custom_a")
    );
    assert!(s.redo().is_ok());
    assert!(
        s.course
            .slide("s1")
            .unwrap()
            .object("shp1")
            .unwrap()
            .0
            .has_state("custom_b")
    );

    s.execute(
        "layer.add",
        &json!({ "slide": "s1", "id": "l1", "name": "Layer 1" }),
    )
    .expect("add l1");
    s.execute(
        "layer.add",
        &json!({ "slide": "s1", "id": "l2", "name": "Layer 2" }),
    )
    .expect("add l2");
    s.execute(
        "layer.move",
        &json!({ "slide": "s1", "layer": "l2", "to": 0 }),
    )
    .expect("move");
    assert_eq!(s.course.slide("s1").unwrap().layers[0].id, "l2");
    assert!(s.undo().is_ok());
    assert_eq!(s.course.slide("s1").unwrap().layers[0].id, "l1");
}
