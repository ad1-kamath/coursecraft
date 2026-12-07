//! Spotlight engine commands: add, link, style, and the places that keep targets consistent
//! (delete, ungroup, paste, duplicate, move).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{ObjectKind, Rect, ShapeKind, SpotlightHole};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn add_box(s: &mut Session, id: &str, x: f32, y: f32, w: f32, h: f32) {
    ok(
        s,
        "object.add",
        json!({
            "slide": "slide1", "id": id,
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
            "frame": { "x": x, "y": y, "w": w, "h": h }
        }),
    );
}

fn session() -> Session {
    let mut s = Session::blank("Spotlight");
    add_box(&mut s, "a", 100.0, 100.0, 200.0, 100.0);
    add_box(&mut s, "b", 400.0, 300.0, 100.0, 50.0);
    s
}

fn add_spotlight(s: &mut Session, targets: &[&str]) -> String {
    ok(
        s,
        "object.add",
        json!({ "slide": "slide1", "kind": { "type": "spotlight", "targets": targets } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn spot(s: &Session, id: &str) -> coursecraft_course::Object {
    s.course
        .slide("slide1")
        .unwrap()
        .object(id)
        .unwrap()
        .0
        .clone()
}

fn targets_of(s: &Session, id: &str) -> Vec<String> {
    match spot(s, id).kind {
        ObjectKind::Spotlight { targets, .. } => targets,
        other => panic!("not a spotlight: {other:?}"),
    }
}

fn err_text(s: &mut Session, id: &str, p: Json) -> String {
    s.execute(id, &p).expect_err("should fail").to_string()
}

const ALL: Rect = Rect {
    x: 100.0,
    y: 100.0,
    w: 400.0,
    h: 250.0,
};
const B: Rect = Rect {
    x: 400.0,
    y: 300.0,
    w: 100.0,
    h: 50.0,
};

#[test]
fn add_linked_spotlight_sets_frame_and_timing() {
    let mut s = session();
    ok(
        &mut s,
        "object.update",
        json!({ "slide": "slide1", "object": "b", "timing": { "start_ms": 1500 } }),
    );
    let id = add_spotlight(&mut s, &["a", "b"]);
    let o = spot(&s, &id);
    assert_eq!(o.frame, ALL);
    assert_eq!(o.timing.start_ms, 0);
    assert_eq!(o.timing.end_ms, None);
    assert!(o.decorative);
    for anim in [o.entrance.as_ref().unwrap(), o.exit.as_ref().unwrap()] {
        assert_eq!(anim.effect.id, "fade");
        assert_eq!(anim.duration_ms, 500);
    }
    // Only b: the earliest target start is 1500.
    let id2 = add_spotlight(&mut s, &["b"]);
    assert_eq!(spot(&s, &id2).timing.start_ms, 1500);
}

#[test]
fn add_standalone_requires_shape() {
    let mut s = session();
    let err = err_text(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "kind": { "type": "spotlight" },
            "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 100.0 }
        }),
    );
    assert!(err.contains("shape"), "{err}");
    let id = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "kind": { "type": "spotlight", "shape": "ellipse" },
            "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 100.0 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(spot(&s, &id).decorative);
    let err = err_text(
        &mut s,
        "object.add",
        json!({ "slide": "slide1", "kind": { "type": "spotlight", "shape": "ellipse" } }),
    );
    assert!(err.contains("frame"), "{err}");
}

#[test]
fn set_targets_refuses_spotlight_target() {
    let mut s = session();
    let other = add_spotlight(&mut s, &["a"]);
    let id = add_spotlight(&mut s, &["b"]);
    let err = err_text(
        &mut s,
        "spotlight.set_targets",
        json!({ "slide": "slide1", "object": id, "targets": [other.clone()] }),
    );
    assert!(err.contains(&other), "{err}");
    assert_eq!(targets_of(&s, &id), vec!["b".to_owned()]);
}

#[test]
fn set_targets_refuses_other_layer_and_scroll_panel() {
    let mut s = session();
    ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "id": "l1", "name": "L" }),
    );
    let id = add_spotlight(&mut s, &["a"]);
    let err = err_text(
        &mut s,
        "spotlight.set_targets",
        json!({ "slide": "slide1", "object": id, "targets": ["a", "ghost"] }),
    );
    assert!(err.contains("ghost"), "{err}");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "panel1",
            "kind": { "type": "scroll_panel", "content_height": 600.0 },
            "frame": { "x": 0.0, "y": 0.0, "w": 300.0, "h": 200.0 }
        }),
    );
    ok(
        &mut s,
        "object.set_panel",
        json!({ "slide": "slide1", "object": "b", "panel": "panel1" }),
    );
    let err = err_text(
        &mut s,
        "spotlight.set_targets",
        json!({ "slide": "slide1", "object": id, "targets": ["b"] }),
    );
    assert!(err.contains("\"b\""), "{err}");
    // A target on a layer other than the spotlight's.
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "layer": "l1", "id": "c",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
            "frame": { "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0 }
        }),
    );
    let err = err_text(
        &mut s,
        "spotlight.set_targets",
        json!({ "slide": "slide1", "object": id, "targets": ["c"] }),
    );
    assert!(err.contains("\"c\""), "{err}");
}

#[test]
fn set_targets_updates_frame_and_empty_goes_standalone() {
    let mut s = session();
    let id = add_spotlight(&mut s, &["a"]);
    ok(
        &mut s,
        "spotlight.set_targets",
        json!({ "slide": "slide1", "object": id, "targets": ["a", "b"] }),
    );
    assert_eq!(spot(&s, &id).frame, ALL);
    ok(
        &mut s,
        "spotlight.set_targets",
        json!({ "slide": "slide1", "object": id, "targets": [] }),
    );
    let o = spot(&s, &id);
    assert_eq!(o.frame, ALL);
    let ObjectKind::Spotlight { targets, shape, .. } = o.kind else {
        panic!()
    };
    assert!(targets.is_empty());
    assert_eq!(shape, Some(ShapeKind::RoundedRectangle));
}

#[test]
fn set_style_clamps() {
    let mut s = session();
    let id = add_spotlight(&mut s, &["a"]);
    ok(
        &mut s,
        "spotlight.set_style",
        json!({
            "slide": "slide1", "object": id, "veil": "#112233", "opacity": 3.0,
            "padding": 999.0, "hole": "ellipse"
        }),
    );
    let ObjectKind::Spotlight {
        veil,
        opacity,
        padding,
        hole,
        ..
    } = spot(&s, &id).kind
    else {
        panic!()
    };
    assert_eq!(veil.0, "#112233");
    assert!((opacity - 1.0).abs() < f32::EPSILON);
    assert!((padding - 200.0).abs() < f32::EPSILON);
    assert_eq!(hole, SpotlightHole::Ellipse);
    ok(
        &mut s,
        "spotlight.set_style",
        json!({ "slide": "slide1", "object": id, "opacity": -1.0, "padding": -5.0 }),
    );
    let ObjectKind::Spotlight {
        opacity, padding, ..
    } = spot(&s, &id).kind
    else {
        panic!()
    };
    assert!(opacity.abs() < f32::EPSILON && padding.abs() < f32::EPSILON);
    let err = err_text(
        &mut s,
        "spotlight.set_style",
        json!({ "slide": "slide1", "object": id, "veil": "red" }),
    );
    assert!(err.contains("veil"), "{err}");
    let err = err_text(
        &mut s,
        "spotlight.set_style",
        json!({ "slide": "slide1", "object": "a", "opacity": 0.5 }),
    );
    assert!(err.contains("\"a\""), "{err}");
}

#[test]
fn delete_target_prunes_and_undo_restores() {
    let mut s = session();
    let id = add_spotlight(&mut s, &["a", "b"]);
    let before = s.course.clone();
    let depth = s.undo_len();
    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": "a" }),
    );
    assert_eq!(s.undo_len(), depth + 1);
    assert_eq!(targets_of(&s, &id), vec!["b".to_owned()]);
    assert_eq!(spot(&s, &id).frame, B);
    s.undo().unwrap();
    assert_eq!(s.course, before);
    assert_eq!(targets_of(&s, &id), vec!["a".to_owned(), "b".to_owned()]);
}

#[test]
fn delete_last_target_makes_standalone_rounded() {
    let mut s = session();
    let id = add_spotlight(&mut s, &["b"]);
    let before = s.course.clone();
    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": "b" }),
    );
    let o = spot(&s, &id);
    assert_eq!(o.frame, B);
    let ObjectKind::Spotlight { targets, shape, .. } = o.kind else {
        panic!()
    };
    assert!(targets.is_empty());
    assert_eq!(shape, Some(ShapeKind::RoundedRectangle));
    assert!(s.course.first_error().is_none());
    s.undo().unwrap();
    assert_eq!(s.course, before);
}

#[test]
fn ungroup_expands_group_target_and_undo_restores() {
    let mut s = session();
    let gid = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["a", "b"] }),
    )["group"]
        .as_str()
        .unwrap()
        .to_owned();
    let id = add_spotlight(&mut s, &[&gid]);
    let before = s.course.clone();
    let depth = s.undo_len();
    ok(
        &mut s,
        "object.ungroup",
        json!({ "slide": "slide1", "objects": ["a"] }),
    );
    assert_eq!(s.undo_len(), depth + 1);
    assert_eq!(targets_of(&s, &id), vec!["a".to_owned(), "b".to_owned()]);
    s.undo().unwrap();
    assert_eq!(s.course, before);
    assert_eq!(targets_of(&s, &id), vec![gid]);
}

#[test]
fn set_animation_spotlight_registry() {
    let mut s = session();
    let id = add_spotlight(&mut s, &["a"]);
    let set = |s: &mut Session, obj: &str, effect: &str| {
        s.execute(
            "object.set_animation",
            &json!({
                "slide": "slide1", "object": obj, "which": "entrance",
                "animation": { "effect": { "type": effect }, "duration_ms": 400 }
            }),
        )
    };
    assert!(set(&mut s, &id, "wipe").is_err());
    assert!(set(&mut s, "a", "shrink").is_err());
    set(&mut s, &id, "grow").expect("grow on a spotlight");
    set(&mut s, &id, "shrink").expect("shrink on a spotlight");
    assert_eq!(spot(&s, &id).entrance.unwrap().effect.id, "shrink");
}

#[test]
fn animation_effects_lists_spotlight() {
    let mut s = session();
    let out = ok(&mut s, "animation.effects", json!({}));
    let ids: Vec<&str> = out["spotlight"]
        .as_array()
        .expect("spotlight list")
        .iter()
        .map(|e| e["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, vec!["appear", "fade", "grow", "shrink"]);
}

#[test]
fn paste_with_targets_remaps_ids() {
    let mut s = session();
    let id = add_spotlight(&mut s, &["a"]);
    let objects = vec![spot(&s, "a"), spot(&s, &id)];
    let out = ok(
        &mut s,
        "object.paste",
        json!({ "slide": "slide1", "objects": objects }),
    );
    let ids = out["ids"].as_array().unwrap();
    let new_a = ids[0].as_str().unwrap();
    let new_spot = ids[1].as_str().unwrap();
    assert_ne!(new_a, "a");
    assert_eq!(targets_of(&s, new_spot), vec![new_a.to_owned()]);
    assert_eq!(targets_of(&s, &id), vec!["a".to_owned()]);
}

#[test]
fn paste_alone_keeps_ids() {
    let mut s = session();
    let id = add_spotlight(&mut s, &["a"]);
    let objects = vec![spot(&s, &id)];
    let out = ok(
        &mut s,
        "object.paste",
        json!({ "slide": "slide1", "objects": objects }),
    );
    let new_spot = out["id"].as_str().unwrap();
    assert_eq!(targets_of(&s, new_spot), vec!["a".to_owned()]);
}

#[test]
fn duplicate_with_targets_remaps_and_alone_keeps() {
    let mut s = session();
    let id = add_spotlight(&mut s, &["a"]);
    let out = ok(
        &mut s,
        "object.duplicate",
        json!({ "slide": "slide1", "objects": ["a", id.clone()] }),
    );
    let ids = out["ids"].as_array().unwrap();
    let (new_a, new_spot) = (ids[0].as_str().unwrap(), ids[1].as_str().unwrap());
    assert_eq!(targets_of(&s, new_spot), vec![new_a.to_owned()]);
    let out = ok(
        &mut s,
        "object.duplicate",
        json!({ "slide": "slide1", "object": id }),
    );
    assert_eq!(
        targets_of(&s, out["id"].as_str().unwrap()),
        vec!["a".to_owned()]
    );
}

#[test]
fn move_target_updates_spotlight_frame() {
    let mut s = session();
    let id = add_spotlight(&mut s, &["a"]);
    let depth = s.undo_len();
    ok(
        &mut s,
        "object.set_frame",
        json!({ "slide": "slide1", "object": "a", "frame": { "x": 150.0, "y": 120.0, "w": 250.0, "h": 100.0 } }),
    );
    assert_eq!(s.undo_len(), depth + 1);
    assert_eq!(
        spot(&s, &id).frame,
        Rect {
            x: 150.0,
            y: 120.0,
            w: 250.0,
            h: 100.0
        }
    );
    s.undo().unwrap();
    assert_eq!(
        spot(&s, &id).frame,
        Rect {
            x: 100.0,
            y: 100.0,
            w: 200.0,
            h: 100.0
        }
    );
}

#[test]
fn regrouping_a_target_group_keeps_the_link() {
    let mut s = session();
    add_box(&mut s, "c", 10.0, 10.0, 20.0, 20.0);
    let gid = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["a", "b"] }),
    )["group"]
        .as_str()
        .unwrap()
        .to_owned();
    let id = add_spotlight(&mut s, &[&gid]);
    let merged = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["a", "c"] }),
    )["group"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(targets_of(&s, &id), vec![merged]);
    assert!(s.course.first_error().is_none());
}

#[test]
fn delete_member_of_target_group() {
    let mut s = session();
    let gid = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["a", "b"] }),
    )["group"]
        .as_str()
        .unwrap()
        .to_owned();
    let id = add_spotlight(&mut s, &[&gid]);
    let before = s.course.clone();
    let depth = s.undo_len();
    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": "a" }),
    );
    assert_eq!(s.undo_len(), depth + 1);
    assert_eq!(targets_of(&s, &id), vec!["b".to_owned()]);
    assert_eq!(spot(&s, &id).frame, B);
    assert!(s.course.first_error().is_none());
    s.undo().unwrap();
    assert_eq!(s.course, before);
    assert_eq!(targets_of(&s, &id), vec![gid]);
}

#[test]
fn group_pulls_member_from_target_group() {
    let mut s = session();
    add_box(&mut s, "c", 10.0, 10.0, 20.0, 20.0);
    let gid = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["a", "b"] }),
    )["group"]
        .as_str()
        .unwrap()
        .to_owned();
    let id = add_spotlight(&mut s, &[&gid]);
    let merged = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["a", "c"] }),
    )["group"]
        .as_str()
        .unwrap()
        .to_owned();
    // Grouping takes the whole of a's old group, so the spotlight follows the merged group.
    assert_eq!(targets_of(&s, &id), vec![merged]);
    assert_eq!(
        spot(&s, &id).frame,
        Rect {
            x: 10.0,
            y: 10.0,
            w: 490.0,
            h: 340.0
        }
    );
}

#[test]
fn set_targets_refuses_group_inside_scroll_panel() {
    let mut s = session();
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "panel1",
            "kind": { "type": "scroll_panel", "content_height": 600.0 },
            "frame": { "x": 0.0, "y": 0.0, "w": 300.0, "h": 200.0 }
        }),
    );
    let gid = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["a", "b"] }),
    )["group"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "object.set_panel",
        json!({ "slide": "slide1", "object": "a", "panel": "panel1" }),
    );
    let id = add_spotlight(&mut s, &["b"]);
    let err = err_text(
        &mut s,
        "spotlight.set_targets",
        json!({ "slide": "slide1", "object": id, "targets": [gid.clone()] }),
    );
    assert!(err.contains(&gid), "{err}");
}

// ------------------------------------------------- copies of whole slides and layers

/// Session with `a`, `b`, a group `g` of `c` and `d`, and two spotlights: one on `a`, one on
/// `g`. Returns the group id.
fn linked_slide(s: &mut Session) -> String {
    add_box(s, "c", 10.0, 400.0, 50.0, 50.0);
    add_box(s, "d", 100.0, 400.0, 50.0, 50.0);
    let gid = ok(
        s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["c", "d"] }),
    )["group"]
        .as_str()
        .unwrap()
        .to_owned();
    // A group record, so the copy gives the group a fresh id.
    let record: coursecraft_course::Group =
        serde_json::from_value(json!({ "id": gid, "name": "G" })).unwrap();
    s.course.slide_mut("slide1").unwrap().groups.push(record);
    add_spotlight(s, &["a"]);
    add_spotlight(s, &[&gid]);
    gid
}

/// Every spotlight on `copy` targets the copies of what the matching spotlight on `src`
/// targets: objects and groups map by position.
fn assert_copy_linked(src: &coursecraft_course::Slide, copy: &coursecraft_course::Slide) {
    let mut map: std::collections::BTreeMap<&str, &str> = src
        .objects
        .iter()
        .zip(&copy.objects)
        .map(|(a, b)| (a.id.as_str(), b.id.as_str()))
        .collect();
    // Groups: a member's group in the source maps to the same member's group in the copy.
    map.extend(
        src.objects
            .iter()
            .zip(&copy.objects)
            .filter_map(|(a, b)| Some((a.group.as_deref()?, b.group.as_deref()?))),
    );
    let mut checked = 0;
    for (a, b) in src.objects.iter().zip(&copy.objects) {
        let (ObjectKind::Spotlight { targets: ta, .. }, ObjectKind::Spotlight { targets: tb, .. }) =
            (&a.kind, &b.kind)
        else {
            continue;
        };
        let want: Vec<String> = ta.iter().map(|t| map[t.as_str()].to_owned()).collect();
        assert_eq!(tb, &want, "spotlight {} -> {}", a.id, b.id);
        assert!(want.iter().all(|t| !ta.contains(t)), "fresh ids: {want:?}");
        checked += 1;
    }
    assert_eq!(checked, 2);
}

#[test]
fn slide_duplicate_links_spotlights_to_copies() {
    let mut s = session();
    linked_slide(&mut s);
    let new_id = ok(&mut s, "slide.duplicate", json!({ "slide": "slide1" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let src = s.course.slide("slide1").unwrap();
    let copy = s.course.slide(&new_id).unwrap();
    assert_copy_linked(src, copy);
    assert!(s.course.first_error().is_none());
}

#[test]
fn slide_paste_links_spotlights_to_copies() {
    let mut s = session();
    linked_slide(&mut s);
    let src = s.course.slide("slide1").unwrap().clone();
    let new_id = ok(&mut s, "slide.paste", json!({ "slide": src }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_copy_linked(&src, s.course.slide(&new_id).unwrap());
}

#[test]
fn template_add_slide_links_spotlights_to_copies() {
    let mut s = session();
    linked_slide(&mut s);
    let tid = ok(&mut s, "template.save", json!({ "slide": "slide1" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let new_id = ok(&mut s, "template.add_slide", json!({ "template": tid }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let template = s.course.template(&tid).unwrap();
    assert_copy_linked(template, s.course.slide(&new_id).unwrap());
}

#[test]
fn layer_duplicate_links_spotlights_to_copies() {
    let mut s = session();
    let lid = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "L" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (id, x) in [("la", 10.0), ("lc", 100.0), ("ld", 200.0)] {
        ok(
            &mut s,
            "object.add",
            json!({
                "slide": "slide1", "layer": lid, "id": id,
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                "frame": { "x": x, "y": 10.0, "w": 50.0, "h": 50.0 }
            }),
        );
    }
    let gid = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["lc", "ld"] }),
    )["group"]
        .as_str()
        .unwrap()
        .to_owned();
    for targets in [json!(["la"]), json!([gid])] {
        ok(
            &mut s,
            "object.add",
            json!({ "slide": "slide1", "layer": lid, "kind": { "type": "spotlight", "targets": targets } }),
        );
    }
    let new_lid = ok(
        &mut s,
        "layer.duplicate",
        json!({ "slide": "slide1", "layer": lid }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let slide = s.course.slide("slide1").unwrap();
    let src = slide.layer(&lid).unwrap();
    let copy = slide.layer(&new_lid).unwrap();
    let as_slide = |layer: &coursecraft_course::Layer| {
        let mut sl = slide.clone();
        sl.objects = layer.objects.clone();
        sl.groups = layer.groups.clone();
        sl
    };
    assert_copy_linked(&as_slide(src), &as_slide(copy));
    assert!(s.course.first_error().is_none());
}

// ------------------------------------------------- masters

fn add_master(s: &mut Session) -> String {
    ok(s, "master.add", json!({ "title": "Look" }))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn master_refuses_spotlight_on_add() {
    let mut s = session();
    let master = add_master(&mut s);
    let err = err_text(
        &mut s,
        "object.add",
        json!({
            "slide": master, "kind": { "type": "spotlight", "shape": "ellipse" },
            "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 100.0 }
        }),
    );
    assert!(err.contains("master"), "{err}");
}

#[test]
fn master_refuses_spotlight_on_update_and_paste() {
    let mut s = session();
    let master = add_master(&mut s);
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": master, "id": "m1",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
            "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 100.0 }
        }),
    );
    let err = err_text(
        &mut s,
        "object.update",
        json!({
            "slide": master, "object": "m1",
            "kind": { "type": "spotlight", "shape": "ellipse" }
        }),
    );
    assert!(err.contains("master"), "{err}");
    let id = add_spotlight(&mut s, &["a"]);
    let objects = vec![spot(&s, &id)];
    let err = err_text(
        &mut s,
        "object.paste",
        json!({ "slide": master, "objects": objects }),
    );
    assert!(err.contains("master"), "{err}");
}

// ------------------------------------------------- object.update

#[test]
fn update_to_spotlight_clamps_checks_targets_and_syncs_frame() {
    let mut s = session();
    let id = add_spotlight(&mut s, &["a"]);
    ok(
        &mut s,
        "object.update",
        json!({
            "slide": "slide1", "object": id,
            "kind": { "type": "spotlight", "targets": ["b"], "opacity": 3.0, "padding": 900.0 }
        }),
    );
    let o = spot(&s, &id);
    assert_eq!(o.frame, B, "frame follows the new target");
    let ObjectKind::Spotlight {
        opacity, padding, ..
    } = o.kind
    else {
        panic!("not a spotlight");
    };
    assert!((opacity - 1.0).abs() < 1e-6, "{opacity}");
    assert!((padding - 200.0).abs() < 1e-6, "{padding}");
    // A target that is another spotlight is refused.
    let other = add_spotlight(&mut s, &["a"]);
    let err = err_text(
        &mut s,
        "object.update",
        json!({
            "slide": "slide1", "object": id,
            "kind": { "type": "spotlight", "targets": [other] }
        }),
    );
    assert!(err.contains("spotlight"), "{err}");
    // An unknown target is refused.
    let err = err_text(
        &mut s,
        "object.update",
        json!({
            "slide": "slide1", "object": id,
            "kind": { "type": "spotlight", "targets": ["nope"] }
        }),
    );
    assert!(err.contains("nope"), "{err}");
}

// ------------------------------------------------- effect options

#[test]
fn spotlight_effect_refuses_options() {
    let mut s = session();
    let id = add_spotlight(&mut s, &["a"]);
    let err = err_text(
        &mut s,
        "object.set_animation",
        json!({
            "slide": "slide1", "object": id, "which": "entrance",
            "animation": { "effect": { "type": "fade", "from": "left" }, "duration_ms": 400 }
        }),
    );
    assert!(err.contains("option"), "{err}");
}
