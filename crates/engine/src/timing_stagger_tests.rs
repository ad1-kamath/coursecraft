//! Tests for `timing.stagger`: objects and groups one after another.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{ObjectKind, Timing};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn shape(id: &str, x: f32, y: f32) -> Json {
    json!({
        "slide": "slide1",
        "id": id,
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
        "frame": { "x": x, "y": y, "w": 80.0, "h": 40.0 }
    })
}

fn add(s: &mut Session, id: &str, x: f32, y: f32, timing: Json) {
    let mut params = shape(id, x, y);
    params["timing"] = timing;
    ok(s, "object.add", params);
}

fn timing(s: &Session, id: &str) -> Timing {
    s.course
        .slide("slide1")
        .unwrap()
        .object(id)
        .unwrap()
        .0
        .timing
}

fn start_of(result: &Json, object: &str) -> u32 {
    result["starts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["object"] == object)
        .and_then(|entry| entry["start_ms"].as_u64())
        .map(|ms| u32::try_from(ms).unwrap())
        .unwrap_or_else(|| panic!("no start for {object}: {result}"))
}

#[test]
fn stagger_starts_in_given_order_keeps_lengths_and_grows_the_slide() {
    let mut s = Session::blank("Stagger");
    s.course.scenes[0].slides[0].duration_ms = 1000;
    let mut s = Session::new(s.course);
    add(
        &mut s,
        "a",
        100.0,
        100.0,
        json!({ "start_ms": 100, "end_ms": 600 }),
    );
    add(&mut s, "b", 200.0, 100.0, json!({ "start_ms": 400 }));
    add(
        &mut s,
        "c",
        300.0,
        100.0,
        json!({ "start_ms": 300, "end_ms": 900 }),
    );
    let before = s.course.clone();
    let history = s.undo_len();

    let result = ok(
        &mut s,
        "timing.stagger",
        json!({
            "slide": "slide1",
            "objects": ["c", "a", "b"],
            "gap_ms": 500
        }),
    );
    // Earliest start is 100, so c starts there, then a and b half a second apart.
    assert_eq!(start_of(&result, "c"), 100);
    assert_eq!(start_of(&result, "a"), 600);
    assert_eq!(start_of(&result, "b"), 1100);
    assert_eq!(
        timing(&s, "c"),
        Timing {
            start_ms: 100,
            end_ms: Some(700)
        }
    );
    assert_eq!(
        timing(&s, "a"),
        Timing {
            start_ms: 600,
            end_ms: Some(1100)
        }
    );
    assert_eq!(
        timing(&s, "b"),
        Timing {
            start_ms: 1100,
            end_ms: None
        }
    );
    // The bar lengths stay the same.
    assert_eq!(
        timing(&s, "a").end_ms.unwrap() - timing(&s, "a").start_ms,
        500
    );
    // b has no end, so the timeline holds at least the shortest bar after its start.
    assert_eq!(s.course.slide("slide1").unwrap().duration_ms, 1200);
    assert_eq!(result["duration_ms"], json!(1200));
    assert_eq!(result["left_out"], json!([]));

    // One undo step puts everything back.
    assert_eq!(s.undo_len(), history + 1);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
}

#[test]
fn stagger_uses_explicit_start_and_gap() {
    let mut s = Session::blank("Stagger");
    add(
        &mut s,
        "a",
        0.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 400 }),
    );
    add(
        &mut s,
        "b",
        0.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 400 }),
    );
    let result = ok(
        &mut s,
        "timing.stagger",
        json!({
            "slide": "slide1",
            "objects": ["a", "b"],
            "gap_ms": 250,
            "start_ms": 1000,
            "order": "given"
        }),
    );
    assert_eq!(start_of(&result, "a"), 1000);
    assert_eq!(start_of(&result, "b"), 1250);
    assert_eq!(
        timing(&s, "a"),
        Timing {
            start_ms: 1000,
            end_ms: Some(1400)
        }
    );
    assert_eq!(
        timing(&s, "b"),
        Timing {
            start_ms: 1250,
            end_ms: Some(1650)
        }
    );
}

#[test]
fn stagger_moves_effects_and_keeps_video_cues_with_their_clip() {
    let mut s = Session::blank("Stagger");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "vid",
            "kind": {
                "type": "video",
                "src": "clip.mp4",
                "cues": [{ "id": "c1", "at_ms": 500, "name": "Cue" }]
            },
            "frame": { "x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0 },
            "timing": { "start_ms": 100, "end_ms": 1000 }
        }),
    );
    ok(
        &mut s,
        "object.set_animation",
        json!({
            "slide": "slide1", "object": "vid", "which": "entrance",
            "animation": { "effect": { "type": "fade" }, "duration_ms": 400 }
        }),
    );
    ok(
        &mut s,
        "object.add_motion_path",
        json!({ "slide": "slide1", "object": "vid", "start_ms": 200, "duration_ms": 300 }),
    );
    ok(
        &mut s,
        "object.add_motion_path",
        json!({ "slide": "slide1", "object": "vid", "start_ms": 400, "duration_ms": 300, "clock": "slide" }),
    );
    ok(
        &mut s,
        "object.add_emphasis",
        json!({ "slide": "slide1", "object": "vid", "effect": "pulse", "start_ms": 300, "duration_ms": 200 }),
    );
    add(
        &mut s,
        "other",
        0.0,
        0.0,
        json!({ "start_ms": 500, "end_ms": 900 }),
    );

    let result = ok(
        &mut s,
        "timing.stagger",
        json!({
            "slide": "slide1",
            "objects": ["other", "vid"],
            "gap_ms": 500
        }),
    );
    assert_eq!(start_of(&result, "other"), 100);
    assert_eq!(start_of(&result, "vid"), 600);
    assert_eq!(
        timing(&s, "other"),
        Timing {
            start_ms: 100,
            end_ms: Some(500)
        }
    );
    assert_eq!(
        timing(&s, "vid"),
        Timing {
            start_ms: 600,
            end_ms: Some(1500)
        }
    );
    let vid = s.course.slide("slide1").unwrap().object("vid").unwrap().0;
    assert_eq!(vid.entrance.as_ref().unwrap().duration_ms, 400);
    assert_eq!(vid.motion_paths[0].start_ms, Some(700));
    assert_eq!(vid.motion_paths[1].start_ms, Some(400));
    assert_eq!(vid.emphasis[0].start_ms, 800);
    match &vid.kind {
        ObjectKind::Video { cues, .. } => {
            assert_eq!(cues.len(), 1);
            assert_eq!(cues[0].at_ms, 500.0);
        }
        other => panic!("not a video: {other:?}"),
    }
}

#[test]
fn stagger_treats_a_group_as_one_item_and_preserves_its_differences() {
    let mut s = Session::blank("Stagger");
    add(
        &mut s,
        "x",
        0.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 1000 }),
    );
    add(
        &mut s,
        "y",
        0.0,
        0.0,
        json!({ "start_ms": 400, "end_ms": 900 }),
    );
    add(
        &mut s,
        "z",
        0.0,
        0.0,
        json!({ "start_ms": 200, "end_ms": 700 }),
    );
    let grouped = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["x", "y"] }),
    );
    let gid = grouped["group"].as_str().unwrap().to_owned();
    ok(
        &mut s,
        "object.add_emphasis",
        json!({ "slide": "slide1", "object": gid, "effect": "pulse", "start_ms": 0, "duration_ms": 200 }),
    );
    let result = ok(
        &mut s,
        "timing.stagger",
        json!({
            "slide": "slide1",
            "objects": ["z", "x", "y"],
            "gap_ms": 500
        }),
    );
    assert_eq!(
        result["starts"].as_array().unwrap().len(),
        3,
        "z plus both group members"
    );
    assert_eq!(start_of(&result, "z"), 0);
    assert_eq!(start_of(&result, "x"), 500);
    assert_eq!(start_of(&result, "y"), 900);
    assert_eq!(
        timing(&s, "z"),
        Timing {
            start_ms: 0,
            end_ms: Some(500)
        }
    );
    assert_eq!(
        timing(&s, "x"),
        Timing {
            start_ms: 500,
            end_ms: Some(1500)
        }
    );
    assert_eq!(
        timing(&s, "y"),
        Timing {
            start_ms: 900,
            end_ms: Some(1400)
        }
    );
    let group = s
        .course
        .slide("slide1")
        .unwrap()
        .groups
        .iter()
        .find(|group| group.id == gid)
        .unwrap();
    assert_eq!(group.emphasis[0].start_ms, 500);
}

#[test]
fn stagger_leaves_locked_objects_out_and_reports_them() {
    let mut s = Session::blank("Stagger");
    add(
        &mut s,
        "a",
        0.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 500 }),
    );
    add(
        &mut s,
        "locked",
        0.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 500 }),
    );
    add(
        &mut s,
        "c",
        0.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 500 }),
    );
    ok(
        &mut s,
        "object.lock",
        json!({ "slide": "slide1", "object": "locked", "locked": true }),
    );
    let result = ok(
        &mut s,
        "timing.stagger",
        json!({
            "slide": "slide1",
            "objects": ["a", "locked", "c"],
            "gap_ms": 300
        }),
    );
    assert_eq!(start_of(&result, "a"), 0);
    assert_eq!(start_of(&result, "c"), 300);
    assert_eq!(
        result["left_out"],
        json!([{ "object": "locked", "reason": "locked" }])
    );
    assert_eq!(
        timing(&s, "locked"),
        Timing {
            start_ms: 0,
            end_ms: Some(500)
        }
    );

    let before = s.course.clone();
    let history = s.undo_len();
    let result = ok(
        &mut s,
        "timing.stagger",
        json!({ "slide": "slide1", "objects": ["locked"], "gap_ms": 100 }),
    );
    assert_eq!(result["starts"], json!([]));
    assert_eq!(
        result["left_out"],
        json!([{ "object": "locked", "reason": "locked" }])
    );
    assert_eq!(s.course, before);
    assert_eq!(s.undo_len(), history, "nothing to undo");
}

#[test]
fn stagger_grows_a_layer_without_changing_the_base_slide() {
    let mut s = Session::blank("Stagger");
    let layer_id = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Layer" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "layer.update",
        json!({ "slide": "slide1", "layer": layer_id, "duration_ms": 1000 }),
    );
    let mut p = shape("l1", 0.0, 0.0);
    p["layer"] = json!(layer_id);
    p["timing"] = json!({ "start_ms": 500, "end_ms": 800 });
    ok(&mut s, "object.add", p);
    let mut p = shape("l2", 100.0, 0.0);
    p["layer"] = json!(layer_id);
    p["timing"] = json!({ "start_ms": 500, "end_ms": 800 });
    ok(&mut s, "object.add", p);
    let result = ok(
        &mut s,
        "timing.stagger",
        json!({
            "slide": "slide1",
            "layer": layer_id,
            "objects": ["l1", "l2"],
            "gap_ms": 1000
        }),
    );
    assert_eq!(result["duration_ms"], json!(1800));
    let slide = s.course.slide("slide1").unwrap();
    assert_eq!(slide.duration_ms, 5000);
    assert_eq!(slide.layer(&layer_id).unwrap().duration_ms, 1800);
    let layer = slide.layer(&layer_id).unwrap();
    let l1 = layer.objects.iter().find(|o| o.id == "l1").unwrap();
    let l2 = layer.objects.iter().find(|o| o.id == "l2").unwrap();
    assert_eq!(l1.timing.start_ms, 500);
    assert_eq!(l2.timing.start_ms, 1500);
}

#[test]
fn stagger_unknown_or_other_layer_objects_fail_and_change_nothing() {
    let mut s = Session::blank("Stagger");
    let layer_id = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Layer" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    add(
        &mut s,
        "base",
        0.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 500 }),
    );
    let mut p = shape("on_layer", 0.0, 0.0);
    p["layer"] = json!(layer_id);
    ok(&mut s, "object.add", p);
    add(
        &mut s,
        "base2",
        100.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 500 }),
    );
    let before = s.course.clone();
    let history = s.undo_len();
    for params in [
        json!({ "slide": "slide1", "objects": ["on_layer"], "gap_ms": 100 }),
        json!({ "slide": "slide1", "layer": layer_id, "objects": ["base"], "gap_ms": 100 }),
        json!({ "slide": "slide1", "objects": ["missing"], "gap_ms": 100 }),
        json!({ "slide": "slide1", "layer": "missing", "objects": ["base"], "gap_ms": 100 }),
        json!({ "slide": "slide1", "objects": ["base", "base2"], "gap_ms": 100, "order": "sideways" }),
        json!({ "slide": "slide1", "objects": [], "gap_ms": 100 }),
        json!({ "slide": "missing", "objects": ["base"], "gap_ms": 100 }),
        json!({ "slide": "slide1", "objects": ["base", "base2"], "gap_ms": -1 }),
    ] {
        assert!(s.execute("timing.stagger", &params).is_err(), "{params}");
        assert_eq!(s.course, before, "{params}");
        assert_eq!(s.undo_len(), history, "{params}");
    }
}

#[test]
fn stagger_orders_by_layout_and_stacking() {
    let build = |language: Option<&str>| {
        let mut s = Session::blank("Stagger");
        s.course.language = language.map(str::to_owned);
        let mut s = Session::new(s.course);
        add(
            &mut s,
            "a",
            300.0,
            100.0,
            json!({ "start_ms": 0, "end_ms": 500 }),
        );
        add(
            &mut s,
            "b",
            50.0,
            100.0,
            json!({ "start_ms": 0, "end_ms": 500 }),
        );
        add(
            &mut s,
            "c",
            50.0,
            10.0,
            json!({ "start_ms": 0, "end_ms": 500 }),
        );
        s
    };
    let mut ltr = build(None);
    let result = ok(
        &mut ltr,
        "timing.stagger",
        json!({ "slide": "slide1", "objects": ["a", "b", "c"], "gap_ms": 100, "order": "layout" }),
    );
    assert_eq!(
        result["starts"],
        json!([
            { "object": "c", "start_ms": 0 },
            { "object": "b", "start_ms": 100 },
            { "object": "a", "start_ms": 200 }
        ])
    );

    let mut rtl = build(Some("ar"));
    let result = ok(
        &mut rtl,
        "timing.stagger",
        json!({ "slide": "slide1", "objects": ["a", "b", "c"], "gap_ms": 100, "order": "layout" }),
    );
    assert_eq!(
        result["starts"],
        json!([
            { "object": "c", "start_ms": 0 },
            { "object": "a", "start_ms": 100 },
            { "object": "b", "start_ms": 200 }
        ])
    );

    let mut stacked = build(None);
    let result = ok(
        &mut stacked,
        "timing.stagger",
        json!({ "slide": "slide1", "objects": ["c", "b", "a"], "gap_ms": 100, "order": "stacking" }),
    );
    assert_eq!(
        result["starts"],
        json!([
            { "object": "a", "start_ms": 0 },
            { "object": "b", "start_ms": 100 },
            { "object": "c", "start_ms": 200 }
        ])
    );
}

#[test]
fn stagger_caps_hostile_numbers_and_a_no_op_keeps_no_undo_step() {
    let mut s = Session::blank("Stagger");
    add(
        &mut s,
        "a",
        0.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 100 }),
    );
    add(
        &mut s,
        "b",
        0.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 100 }),
    );
    let result = ok(
        &mut s,
        "timing.stagger",
        json!({
            "slide": "slide1",
            "objects": ["a", "b"],
            "gap_ms": u32::MAX,
            "start_ms": u32::MAX
        }),
    );
    for object in ["a", "b"] {
        let start = start_of(&result, object);
        assert!(start <= coursecraft_course::MAX_TIMELINE_DURATION_MS);
        let timing = timing(&s, object);
        assert!(timing.start_ms <= coursecraft_course::MAX_TIMELINE_DURATION_MS);
        assert!(timing.end_ms.unwrap() <= coursecraft_course::MAX_TIMELINE_DURATION_MS);
    }
    assert!(
        result["duration_ms"].as_u64().unwrap()
            <= u64::from(coursecraft_course::MAX_TIMELINE_DURATION_MS)
    );

    let mut quiet = Session::blank("Stagger");
    add(
        &mut quiet,
        "a",
        0.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 500 }),
    );
    add(
        &mut quiet,
        "b",
        0.0,
        0.0,
        json!({ "start_ms": 500, "end_ms": 900 }),
    );
    let history = quiet.undo_len();
    let result = ok(
        &mut quiet,
        "timing.stagger",
        json!({ "slide": "slide1", "objects": ["a", "b"], "gap_ms": 500 }),
    );
    assert_eq!(start_of(&result, "a"), 0);
    assert_eq!(start_of(&result, "b"), 500);
    assert_eq!(quiet.undo_len(), history, "already in place: no undo step");
}

#[test]
fn stagger_works_on_slide_masters_and_question_bank_slides_in_one_undo_step() {
    let mut s = Session::blank("MasterAndBank");
    let master_id = ok(&mut s, "master.add", json!({ "title": "Main Master" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": master_id, "id": "m1",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
            "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 },
            "timing": { "start_ms": 0, "end_ms": 500 }
        }),
    );
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": master_id, "id": "m2",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#445566" },
            "frame": { "x": 100.0, "y": 10.0, "w": 80.0, "h": 40.0 },
            "timing": { "start_ms": 0, "end_ms": 500 }
        }),
    );
    let before_master = s.course.clone();
    let history = s.undo_len();
    let result = ok(
        &mut s,
        "timing.stagger",
        json!({ "slide": master_id, "objects": ["m1", "m2"], "gap_ms": 600 }),
    );
    assert_eq!(start_of(&result, "m1"), 0);
    assert_eq!(start_of(&result, "m2"), 600);
    assert_eq!(s.undo_len(), history + 1);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before_master);

    // Question bank slide.
    let bank_id = ok(&mut s, "bank.create", json!({ "title": "Bank" }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let bank_slide = ok(
        &mut s,
        "bank.add_question",
        json!({ "bank": bank_id, "title": "Q1" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for id in ["b1", "b2"] {
        ok(
            &mut s,
            "object.add",
            json!({
                "slide": bank_slide, "id": id,
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#223344" },
                "frame": { "x": 10.0, "y": 10.0, "w": 80.0, "h": 40.0 },
                "timing": { "start_ms": 100, "end_ms": 600 }
            }),
        );
    }
    let before_bank = s.course.clone();
    let history = s.undo_len();
    let result = ok(
        &mut s,
        "timing.stagger",
        json!({ "slide": bank_slide, "objects": ["b2", "b1"], "gap_ms": 400 }),
    );
    assert_eq!(start_of(&result, "b2"), 100);
    assert_eq!(start_of(&result, "b1"), 500);
    assert_eq!(s.undo_len(), history + 1);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before_bank);
}

#[test]
fn stagger_skips_group_with_locked_member_and_moves_hidden_objects() {
    let mut s = Session::blank("LockedGroupAndHidden");
    add(
        &mut s,
        "g1",
        0.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 400 }),
    );
    add(
        &mut s,
        "g2",
        80.0,
        0.0,
        json!({ "start_ms": 100, "end_ms": 500 }),
    );
    add(
        &mut s,
        "hid",
        160.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 400 }),
    );
    add(
        &mut s,
        "vis",
        240.0,
        0.0,
        json!({ "start_ms": 0, "end_ms": 400 }),
    );
    ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["g1", "g2"] }),
    );
    ok(
        &mut s,
        "object.lock",
        json!({ "slide": "slide1", "object": "g2", "locked": true }),
    );
    ok(
        &mut s,
        "object.hide_in_editor",
        json!({ "slide": "slide1", "object": "hid", "hidden": true }),
    );

    // Passing only the unlocked member g1 still leaves the whole group out and reports both.
    let result = ok(
        &mut s,
        "timing.stagger",
        json!({ "slide": "slide1", "objects": ["g1", "hid", "vis"], "gap_ms": 500 }),
    );
    assert_eq!(start_of(&result, "hid"), 0);
    assert_eq!(start_of(&result, "vis"), 500);
    assert_eq!(
        result["left_out"],
        json!([
            { "object": "g1", "reason": "group has a locked object" },
            { "object": "g2", "reason": "locked" }
        ])
    );
    assert_eq!(timing(&s, "g1").start_ms, 0);
    assert_eq!(timing(&s, "g2").start_ms, 100);
    assert_eq!(timing(&s, "hid").start_ms, 0);
    assert_eq!(timing(&s, "vis").start_ms, 500);
}

#[test]
fn stagger_shifts_group_emphasis_on_a_layer_and_keeps_audio_clip_settings() {
    let mut s = Session::blank("LayerGroupAndAudio");
    let layer_id = ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Layer" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (id, start, end) in [("lg1", 0, 500), ("lg2", 200, 700)] {
        let mut p = shape(id, 0.0, 0.0);
        p["layer"] = json!(layer_id);
        p["timing"] = json!({ "start_ms": start, "end_ms": end });
        ok(&mut s, "object.add", p);
    }
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "layer": layer_id,
            "id": "aud",
            "kind": {
                "type": "audio",
                "src": "voice.mp3",
                "trim": { "start_ms": 100, "end_ms": 2100 },
                "rate": 1.25
            },
            "frame": { "x": 0.0, "y": 0.0, "w": 48.0, "h": 48.0 },
            "timing": { "start_ms": 0, "end_ms": 1600 }
        }),
    );
    let gid = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["lg1", "lg2"] }),
    )["group"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        &mut s,
        "object.add_emphasis",
        json!({ "slide": "slide1", "object": gid, "effect": "pulse", "start_ms": 100, "duration_ms": 200 }),
    );
    let result = ok(
        &mut s,
        "timing.stagger",
        json!({
            "slide": "slide1",
            "layer": layer_id,
            "objects": ["aud", "lg1"],
            "gap_ms": 1000
        }),
    );
    assert_eq!(start_of(&result, "aud"), 0);
    assert_eq!(start_of(&result, "lg1"), 1000);
    assert_eq!(start_of(&result, "lg2"), 1200);
    let layer = s.course.slide("slide1").unwrap().layer(&layer_id).unwrap();
    let group = layer.groups.iter().find(|g| g.id == gid).unwrap();
    assert_eq!(group.emphasis[0].start_ms, 1100);
    let aud = layer.objects.iter().find(|o| o.id == "aud").unwrap();
    assert_eq!(
        aud.timing,
        Timing {
            start_ms: 0,
            end_ms: Some(1600)
        }
    );
    match &aud.kind {
        ObjectKind::Audio { trim, rate, .. } => {
            assert_eq!(trim.unwrap().start_ms, 100);
            assert_eq!(trim.unwrap().end_ms, Some(2100));
            assert!((rate - 1.25).abs() < 0.001);
        }
        other => panic!("not audio: {other:?}"),
    }
}
