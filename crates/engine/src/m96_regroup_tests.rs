//! Regroup engine command tests (`object.regroup` and `Object.former_group`, M96 T1).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn add_rect(s: &mut Session, slide: &str, id: &str, x: f32) {
    ok(
        s,
        "object.add",
        json!({
            "slide": slide,
            "id": id,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
            "frame": { "x": x, "y": 40.0, "w": 80.0, "h": 60.0 }
        }),
    );
}

#[test]
fn m96_t1_regroup_round_trip() {
    let mut s = Session::blank("Regroup");
    add_rect(&mut s, "slide1", "r1", 20.0);
    add_rect(&mut s, "slide1", "r2", 120.0);
    add_rect(&mut s, "slide1", "r3", 220.0);

    let grouped = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["r1", "r2", "r3"] }),
    );
    let gid = grouped["group"].as_str().unwrap().to_owned();

    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": ["r1", "r2", "r3"] }),
    );
    let slide = s.course.slide("slide1").unwrap();
    for id in ["r1", "r2", "r3"] {
        let (obj, _) = slide.object(id).unwrap();
        assert!(obj.group.is_none());
        assert_eq!(obj.former_group.as_deref(), Some(gid.as_str()));
    }

    // Passing just one former member regroups all 3 with the former group's id.
    let regrouped = ok(
        &mut s,
        "object.regroup",
        json!({ "slide": "slide1", "object": "r2" }),
    );
    assert_eq!(regrouped["group"], gid);
    assert_eq!(regrouped["objects"], 3);

    let slide = s.course.slide("slide1").unwrap();
    for id in ["r1", "r2", "r3"] {
        let (obj, _) = slide.object(id).unwrap();
        assert_eq!(obj.group.as_deref(), Some(gid.as_str()));
        assert!(obj.former_group.is_none());
    }
}

#[test]
fn m96_t1_regroup_partial_members() {
    let mut s = Session::blank("Regroup partial");
    add_rect(&mut s, "slide1", "r1", 20.0);
    add_rect(&mut s, "slide1", "r2", 120.0);
    add_rect(&mut s, "slide1", "r3", 220.0);

    let grouped = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["r1", "r2", "r3"] }),
    );
    let gid = grouped["group"].as_str().unwrap().to_owned();
    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": ["r1"] }),
    );
    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": "r2" }),
    );

    let regrouped = ok(
        &mut s,
        "object.regroup",
        json!({ "slide": "slide1", "object": "r1" }),
    );
    assert_eq!(regrouped["group"], gid);
    assert_eq!(regrouped["objects"], 2);

    let slide = s.course.slide("slide1").unwrap();
    assert_eq!(
        slide.object("r1").unwrap().0.group.as_deref(),
        Some(gid.as_str())
    );
    assert_eq!(
        slide.object("r3").unwrap().0.group.as_deref(),
        Some(gid.as_str())
    );
    assert!(slide.object("r2").is_none());
}

#[test]
fn m96_t1_regroup_skips_other_layer_or_re_grouped() {
    let mut s = Session::blank("Regroup layer/re-grouped");
    add_rect(&mut s, "slide1", "r1", 20.0);
    add_rect(&mut s, "slide1", "r2", 120.0);
    add_rect(&mut s, "slide1", "r3", 220.0);
    add_rect(&mut s, "slide1", "r4", 320.0);
    add_rect(&mut s, "slide1", "r_layer", 420.0);
    ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "id": "layer1", "name": "Overlay" }),
    );

    let grouped = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["r1", "r2", "r3", "r_layer"] }),
    );
    let gid = grouped["group"].as_str().unwrap().to_owned();
    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": ["r1"] }),
    );
    // Move one former member onto another layer with the same former_group.
    {
        let slide = s.course.slide_mut("slide1").unwrap();
        let pos = slide
            .objects
            .iter()
            .position(|o| o.id == "r_layer")
            .unwrap();
        let moved = slide.objects.remove(pos);
        slide.layers[0].objects.push(moved);
    }
    // Re-group r3 with r4 so r3 is no longer ungrouped.
    ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["r3", "r4"] }),
    );

    let regrouped = ok(
        &mut s,
        "object.regroup",
        json!({ "slide": "slide1", "object": "r1" }),
    );
    assert_eq!(regrouped["objects"], 2);
    let slide = s.course.slide("slide1").unwrap();
    let r1_group = slide.object("r1").unwrap().0.group.clone();
    assert!(r1_group.is_some());
    assert_eq!(slide.object("r2").unwrap().0.group, r1_group);
    assert_ne!(slide.object("r3").unwrap().0.group, r1_group);
    let (other_layer_obj, owner) = slide.object("r_layer").unwrap();
    assert_eq!(owner, Some("layer1"));
    assert!(other_layer_obj.group.is_none());
    assert_eq!(other_layer_obj.former_group.as_deref(), Some(gid.as_str()));

    // If only 1 surviving ungrouped member remains on the base layer (even while
    // another former member with the same former_group sits on layer1), regroup fails.
    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": ["r1"] }),
    );
    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": "r2" }),
    );
    let err = s
        .execute(
            "object.regroup",
            &json!({ "slide": "slide1", "object": "r1" }),
        )
        .expect_err("single surviving member on base layer cannot regroup across layers");
    assert!(err.to_string().contains("at least 2"), "{err}");
}

#[test]
fn m96_t1_regroup_replaces_memory_on_new_group_and_ungroup() {
    let mut s = Session::blank("Regroup memory");
    add_rect(&mut s, "slide1", "a", 20.0);
    add_rect(&mut s, "slide1", "b", 120.0);
    add_rect(&mut s, "slide1", "c", 220.0);

    ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["a", "b"] }),
    );
    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": ["a"] }),
    );
    // Now group b+c and ungroup them; b's former_group must now point to b+c's group.
    let bc = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["b", "c"] }),
    );
    let bc_gid = bc["group"].as_str().unwrap().to_owned();
    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": ["b"] }),
    );

    let regrouped = ok(
        &mut s,
        "object.regroup",
        json!({ "slide": "slide1", "object": "b" }),
    );
    assert_eq!(regrouped["group"], bc_gid);
    assert_eq!(regrouped["objects"], 2);
    let slide = s.course.slide("slide1").unwrap();
    assert!(slide.object("a").unwrap().0.group.is_none());
    assert_eq!(
        slide.object("b").unwrap().0.group.as_deref(),
        Some(bc_gid.as_str())
    );
    assert_eq!(
        slide.object("c").unwrap().0.group.as_deref(),
        Some(bc_gid.as_str())
    );
}

#[test]
fn m96_t1_regroup_single_undo_step() {
    let mut s = Session::blank("Regroup undo");
    add_rect(&mut s, "slide1", "r1", 20.0);
    add_rect(&mut s, "slide1", "r2", 120.0);

    let grouped = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["r1", "r2"] }),
    );
    let gid = grouped["group"].as_str().unwrap().to_owned();
    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": ["r1"] }),
    );

    ok(
        &mut s,
        "object.regroup",
        json!({ "slide": "slide1", "object": "r1" }),
    );
    assert_eq!(
        s.course
            .slide("slide1")
            .unwrap()
            .object("r1")
            .unwrap()
            .0
            .group
            .as_deref(),
        Some(gid.as_str())
    );

    assert!(s.undo().is_ok());
    let slide = s.course.slide("slide1").unwrap();
    for id in ["r1", "r2"] {
        let (obj, _) = slide.object(id).unwrap();
        assert!(obj.group.is_none());
        assert_eq!(obj.former_group.as_deref(), Some(gid.as_str()));
    }

    assert!(s.redo().is_ok());
    let slide = s.course.slide("slide1").unwrap();
    for id in ["r1", "r2"] {
        let (obj, _) = slide.object(id).unwrap();
        assert_eq!(obj.group.as_deref(), Some(gid.as_str()));
        assert!(obj.former_group.is_none());
    }
}

#[test]
fn m96_t1_regroup_avoids_duplicate_paste_and_fallback_collisions() {
    let mut s = Session::blank("Regroup duplicate collision");
    add_rect(&mut s, "slide1", "a", 20.0);
    add_rect(&mut s, "slide1", "b", 120.0);
    add_rect(&mut s, "slide1", "c", 220.0);
    add_rect(&mut s, "slide1", "d", 320.0);

    let ab = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["a", "b"] }),
    );
    let gid_ab = ab["group"].as_str().unwrap().to_owned();
    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": ["a", "b"] }),
    );

    // Duplicating an ungrouped member clears former_group so the copy is not pulled into regroup.
    let dup_a = ok(
        &mut s,
        "object.duplicate",
        json!({ "slide": "slide1", "object": "a" }),
    );
    let dup_a_id = dup_a["id"].as_str().unwrap().to_owned();
    assert!(
        s.course
            .slide("slide1")
            .unwrap()
            .object(&dup_a_id)
            .unwrap()
            .0
            .former_group
            .is_none()
    );

    // Duplicating another group must not reuse gid_ab (held in a/b's former_group).
    ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["c", "d"] }),
    );
    let dup_cd = ok(
        &mut s,
        "object.duplicate",
        json!({ "slide": "slide1", "objects": ["c", "d"] }),
    );
    let dup_cd_ids: Vec<String> = dup_cd["ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    let dup_cd_group = s
        .course
        .slide("slide1")
        .unwrap()
        .object(&dup_cd_ids[0])
        .unwrap()
        .0
        .group
        .clone()
        .unwrap();
    assert_ne!(dup_cd_group, gid_ab);

    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": dup_cd_ids }),
    );

    // Pasting a grouped pair also must not reuse gid_ab.
    let paste_payload: Vec<_> = ["c", "d"]
        .iter()
        .map(|id| {
            s.course
                .slide("slide1")
                .unwrap()
                .object(id)
                .unwrap()
                .0
                .clone()
        })
        .collect();
    let pasted = ok(
        &mut s,
        "object.paste",
        json!({
            "slide": "slide1",
            "objects": paste_payload,
            "source_slide": "slide1"
        }),
    );
    let pasted_ids: Vec<String> = pasted["ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    let pasted_group = s
        .course
        .slide("slide1")
        .unwrap()
        .object(&pasted_ids[0])
        .unwrap()
        .0
        .group
        .clone()
        .unwrap();
    assert_ne!(pasted_group, gid_ab);
    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": pasted_ids }),
    );

    // Regrouping a must regroup only a and b (not dup_a, dup_cd, or pasted copies).
    let regrouped = ok(
        &mut s,
        "object.regroup",
        json!({ "slide": "slide1", "object": "a" }),
    );
    assert_eq!(regrouped["group"], gid_ab);
    assert_eq!(regrouped["objects"], 2);
    let slide = s.course.slide("slide1").unwrap();
    assert_eq!(
        slide.object("a").unwrap().0.group.as_deref(),
        Some(gid_ab.as_str())
    );
    assert_eq!(
        slide.object("b").unwrap().0.group.as_deref(),
        Some(gid_ab.as_str())
    );
    assert!(slide.object(&dup_a_id).unwrap().0.group.is_none());
    for id in dup_cd_ids.iter().chain(pasted_ids.iter()) {
        assert!(slide.object(id).unwrap().0.group.is_none());
    }

    // Regroup fallback must also avoid colliding with another set's former_group.
    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": ["a"] }),
    );
    add_rect(&mut s, "slide1", &gid_ab, 520.0);
    let fallback = ok(
        &mut s,
        "object.regroup",
        json!({ "slide": "slide1", "object": "a" }),
    );
    let fallback_gid = fallback["group"].as_str().unwrap().to_owned();
    assert_ne!(fallback_gid, gid_ab);
    assert_ne!(fallback_gid, dup_cd_group);
    assert_ne!(fallback_gid, pasted_group);
    assert_eq!(fallback["objects"], 2);
}
