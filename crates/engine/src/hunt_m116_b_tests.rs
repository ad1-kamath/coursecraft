//! Break-it hunt for M116 area B (engine side).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

#[test]
fn hunt_e_stagger_keeps_bar_length_when_capped_at_24_hours() {
    let mut s = Session::blank("StaggerCap");
    for id in ["a", "b"] {
        ok(
            &mut s,
            "object.add",
            json!({
                "slide": "slide1",
                "id": id,
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 40.0 },
                "timing": { "start_ms": 0, "end_ms": 500 }
            }),
        );
    }
    let result = ok(
        &mut s,
        "timing.stagger",
        json!({
            "slide": "slide1",
            "objects": ["a", "b"],
            "gap_ms": coursecraft_course::MAX_TIMELINE_DURATION_MS
        }),
    );
    let start_ms = |id: &str| {
        result["starts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["object"] == id)
            .and_then(|entry| entry["start_ms"].as_u64())
            .unwrap()
    };
    for id in ["a", "b"] {
        let timing = s
            .course
            .slide("slide1")
            .unwrap()
            .object(id)
            .unwrap()
            .0
            .timing;
        let length = timing.end_ms.unwrap() - timing.start_ms;
        assert_eq!(
            length,
            500,
            "{id} keeps its 500 ms bar even at the 24 h cap (start {:?}, timing {:?})",
            start_ms(id),
            timing
        );
    }
    let b_timing = s
        .course
        .slide("slide1")
        .unwrap()
        .object("b")
        .unwrap()
        .0
        .timing;
    assert_eq!(
        b_timing.end_ms,
        Some(coursecraft_course::MAX_TIMELINE_DURATION_MS),
        "capped bar ends at 24 h"
    );
    assert_eq!(
        b_timing.start_ms,
        coursecraft_course::MAX_TIMELINE_DURATION_MS - 500,
        "capped bar starts earlier so its length stays 500 ms"
    );
}

#[test]
fn hunt_e_stagger_group_keeps_member_lengths_and_offsets_at_24_hours() {
    let mut s = Session::blank("StaggerGroupCap");
    for (id, start, end) in [("a", 0, 500), ("g1", 0, 400), ("g2", 300, 1000)] {
        ok(
            &mut s,
            "object.add",
            json!({
                "slide": "slide1",
                "id": id,
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                "frame": { "x": 0.0, "y": 0.0, "w": 80.0, "h": 40.0 },
                "timing": { "start_ms": start, "end_ms": end }
            }),
        );
    }
    ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": ["g1", "g2"] }),
    );
    let before = s.course.clone();
    let depth = s.undo_len();
    ok(
        &mut s,
        "timing.stagger",
        json!({
            "slide": "slide1",
            "objects": ["a", "g1"],
            "gap_ms": coursecraft_course::MAX_TIMELINE_DURATION_MS
        }),
    );
    let cap = coursecraft_course::MAX_TIMELINE_DURATION_MS;
    let g1 = s
        .course
        .slide("slide1")
        .unwrap()
        .object("g1")
        .unwrap()
        .0
        .timing;
    let g2 = s
        .course
        .slide("slide1")
        .unwrap()
        .object("g2")
        .unwrap()
        .0
        .timing;
    assert_eq!(g1.start_ms, cap - 1000);
    assert_eq!(g1.end_ms, Some(cap - 600));
    assert_eq!(g2.start_ms, cap - 700);
    assert_eq!(g2.end_ms, Some(cap));
    assert_eq!(g2.start_ms - g1.start_ms, 300, "group internal offset kept");
    assert_eq!(s.undo_len(), depth + 1, "one undo step");
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
}
