//! M41 task 6: `slide.update {cursor}` set, clear and undo.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::Session;
use coursecraft_course::{BuiltinCursor, SlideCursor};
use serde_json::{Value as Json, json};

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

#[test]
fn slide_update_cursor_sets_builtin_and_picture_in_one_undo_step_each() {
    let mut s = Session::blank("M41 cursor");
    let before = s.course.clone();

    ok(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "cursor": { "type": "builtin", "kind": "crosshair" } }),
    );
    assert_eq!(
        s.course.scenes[0].slides[0].cursor,
        Some(SlideCursor::Builtin {
            kind: BuiltinCursor::Crosshair
        })
    );
    s.undo().unwrap();
    assert_eq!(s.course, before, "one undo restores the previous cursor");
    s.redo().unwrap();
    assert_eq!(
        s.course.scenes[0].slides[0].cursor,
        Some(SlideCursor::Builtin {
            kind: BuiltinCursor::Crosshair
        })
    );

    ok(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "cursor": { "type": "picture", "src": "cursor.png", "hotspot_x": 3, "hotspot_y": 1 } }),
    );
    assert_eq!(
        s.course.scenes[0].slides[0].cursor,
        Some(SlideCursor::Picture {
            src: "cursor.png".into(),
            hotspot_x: 3,
            hotspot_y: 1,
        })
    );
    s.undo().unwrap();
    assert_eq!(
        s.course.scenes[0].slides[0].cursor,
        Some(SlideCursor::Builtin {
            kind: BuiltinCursor::Crosshair
        }),
        "undo returns to the built-in cursor"
    );
}

#[test]
fn slide_update_cursor_null_clears_and_absent_keeps() {
    let mut s = Session::blank("M41 cursor");
    ok(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "cursor": { "type": "builtin", "kind": "none" } }),
    );
    // Absent keeps it.
    ok(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "title": "Renamed" }),
    );
    assert_eq!(
        s.course.scenes[0].slides[0].cursor,
        Some(SlideCursor::Builtin {
            kind: BuiltinCursor::None
        })
    );
    // Null clears it in one undo step.
    let before_clear = s.course.clone();
    ok(
        &mut s,
        "slide.update",
        json!({ "slide": "slide1", "cursor": null }),
    );
    assert!(s.course.scenes[0].slides[0].cursor.is_none());
    s.undo().unwrap();
    assert_eq!(s.course, before_clear);
}

#[test]
fn slide_update_cursor_rejects_bad_values_without_changing() {
    let mut s = Session::blank("M41 cursor");
    let before = s.course.clone();
    for params in [
        json!({ "slide": "slide1", "cursor": { "type": "builtin", "kind": "banana" } }),
        json!({ "slide": "slide1", "cursor": { "type": "picture", "src": "../evil.png" } }),
        json!({ "slide": "slide1", "cursor": { "type": "picture", "src": "cursor.jpg" } }),
        json!({ "slide": "slide1", "cursor": { "type": "picture", "src": "cursor.png", "hotspot_x": 99999 } }),
        json!({ "slide": "slide1", "cursor": "crosshair" }),
    ] {
        let err = s.execute("slide.update", &params).unwrap_err().to_string();
        assert!(err.contains("cursor"), "{params} -> {err}");
        assert_eq!(s.course, before, "{params} must not change the course");
    }
}
