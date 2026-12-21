//! M105 s9: comment pins keep their spot when the slide size changes.

use serde_json::json;

use crate::Session;

fn session_with_pin() -> Session {
    let mut s = Session::blank("Review Course");
    s.execute(
        "comment.add",
        &json!({
            "id": "c1", "slide_id": "slide1", "x": 640, "y": 360,
            "time_ms": 1500, "reviewer": "Sam", "text": "pin spot",
        }),
    )
    .expect("add pin comment");
    s
}

#[test]
fn m105_s9_slide_size_scale_moves_pin_by_geometry_only() {
    let mut s = session_with_pin();
    let (old_w, old_h) = (s.course.slide_size.w, s.course.slide_size.h);
    assert_eq!((old_w, old_h), (1280, 720), "blank course size");
    s.execute(
        "course.set_slide_size",
        &json!({ "w": 640, "h": 360, "mode": "scale" }),
    )
    .expect("scale slide");
    let pin = s.course.comment("c1").expect("pin comment");
    assert_eq!(pin.x, Some(320.0), "x scales with the slide");
    assert_eq!(pin.y, Some(180.0), "y scales with the slide");
    assert_eq!(pin.time_ms, Some(1500), "the time does not move");
    assert_eq!(pin.text, "pin spot", "the text never changes");
    // The resize (and the pin move with it) is one undo step back.
    s.undo().expect("undo resize");
    let pin = s.course.comment("c1").expect("pin comment");
    assert_eq!(pin.x, Some(640.0));
    assert_eq!(pin.y, Some(360.0));
}

#[test]
fn m105_s9_slide_size_fill_centres_pin_and_keep_leaves_it() {
    let mut s = session_with_pin();
    s.course.comments[0].x = Some(320.0);
    s.course.comments[0].y = Some(180.0);
    // Fill 1280x720 -> 1280x1280: factor 16/9 with a negative x offset, so
    // the scaled content overhangs the same-width slide on both sides.
    s.execute(
        "course.set_slide_size",
        &json!({ "w": 1280, "h": 1280, "mode": "fill" }),
    )
    .expect("fill slide");
    let pin = s.course.comment("c1").expect("pin comment");
    let x = pin.x.expect("pin x");
    let y = pin.y.expect("pin y");
    let expect_x = 320.0 * 16.0 / 9.0 - (1280.0 * 16.0 / 9.0 - 1280.0) / 2.0;
    assert!((x - expect_x).abs() < 0.01, "fill x: {x} != {expect_x}");
    assert!((y - 320.0).abs() < 0.01, "fill y: {y}");

    let mut s = session_with_pin();
    s.execute(
        "course.set_slide_size",
        &json!({ "w": 640, "h": 360, "mode": "keep" }),
    )
    .expect("keep slide");
    let pin = s.course.comment("c1").expect("pin comment");
    assert_eq!(pin.x, Some(640.0), "keep mode never moves a pin");
    assert_eq!(pin.y, Some(360.0));
}

#[test]
fn m105_s9_slide_size_scale_clamps_hostile_pin_positions() {
    let mut s = session_with_pin();
    s.course.comments[0].x = Some(1.0e30);
    s.course.comments[0].y = Some(-1.0e30);
    s.execute(
        "course.set_slide_size",
        &json!({ "w": 2560, "h": 1440, "mode": "scale" }),
    )
    .expect("scale slide");
    let pin = s.course.comment("c1").expect("pin comment");
    let x = pin.x.expect("pin x");
    let y = pin.y.expect("pin y");
    assert!(x.is_finite() && x <= 100_000.0, "x clamped: {x}");
    assert!(y.is_finite() && y >= -100_000.0, "y clamped: {y}");
    assert_eq!(pin.text, "pin spot");
}
