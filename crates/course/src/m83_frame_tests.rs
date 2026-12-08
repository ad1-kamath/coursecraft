//! `Image.frame`: round trip, defaults, caps and validation.

use crate::{Color, Course, FRAME_THICKNESS_RANGE, FrameKind, ObjectKind, PictureFrame};
use serde_json::{Value, json};

fn course_with(frame: Value) -> String {
    let mut kind = json!({ "type": "image", "src": "media/pic.png", "alt": "A picture" });
    if !frame.is_null() {
        kind["frame"] = frame;
    }
    json!({
        "schema_version": 1, "id": "c-frame", "title": "Frames",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "s1", "title": "One",
            "objects": [{ "id": "pic", "frame": { "x": 0, "y": 0, "w": 200, "h": 100 }, "kind": kind }]
        }] }]
    })
    .to_string()
}

fn frame_of(course: &Course) -> Option<PictureFrame> {
    match &course.slide("s1")?.object("pic")?.0.kind {
        ObjectKind::Image { frame, .. } => frame.clone(),
        _ => None,
    }
}

#[test]
fn every_kind_round_trips_by_its_id() {
    for kind in FrameKind::ALL {
        let c = Course::from_json(&course_with(json!({ "kind": kind.id() }))).expect("loads");
        assert_eq!(frame_of(&c), Some(PictureFrame::new(kind)), "{kind:?}");
        let saved = c.to_json().expect("saves");
        assert!(saved.contains(kind.id()));
        assert_eq!(Course::from_json(&saved).expect("reloads"), c);
    }
    assert_eq!(FrameKind::ALL.len(), 18);
}

#[test]
fn unset_frame_and_default_thickness_are_omitted() {
    let plain = Course::from_json(&course_with(Value::Null)).expect("loads");
    assert!(frame_of(&plain).is_none());
    assert!(
        !plain
            .to_json()
            .expect("saves")
            .contains("\"frame\":{\"kind\"")
    );
    let framed = Course::from_json(&course_with(json!({ "kind": "neon" }))).expect("loads");
    let saved = framed.to_json().expect("saves");
    assert!(!saved.contains("thickness"), "{saved}");
}

#[test]
fn colours_and_thickness_round_trip() {
    let c = Course::from_json(&course_with(json!({
        "kind": "gallery_mat", "color": "#112233", "accent": "#FF8800", "thickness": 2.0
    })))
    .expect("loads");
    let frame = frame_of(&c).expect("frame");
    assert_eq!(frame.color, Some(Color("#112233".into())));
    assert_eq!(frame.accent, Some(Color("#FF8800".into())));
    assert!((frame.thickness - 2.0).abs() < 1e-6);
    let saved = c.to_json().expect("saves");
    assert_eq!(Course::from_json(&saved).expect("reloads"), c);
}

#[test]
fn hostile_thickness_is_clamped_on_load() {
    for (given, want) in [
        (json!(100.0), FRAME_THICKNESS_RANGE.1),
        (json!(-5.0), FRAME_THICKNESS_RANGE.0),
        (json!(0.0), FRAME_THICKNESS_RANGE.0),
    ] {
        let c = Course::from_json(&course_with(json!({ "kind": "stamp", "thickness": given })))
            .expect("loads");
        let t = frame_of(&c).expect("frame").thickness;
        assert!((t - want).abs() < 1e-6, "{given} -> {t}");
    }
}

#[test]
fn an_unknown_kind_or_field_is_refused_and_a_bad_colour_is_reported() {
    assert!(Course::from_json(&course_with(json!({ "kind": "wobbly" }))).is_err());
    assert!(Course::from_json(&course_with(json!({ "kind": "neon", "extra": 1 }))).is_err());
    let c =
        Course::from_json(&course_with(json!({ "kind": "neon", "accent": "red" }))).expect("loads");
    let issues = c.validate();
    assert!(
        issues.iter().any(|i| i.path.contains("accent")),
        "{issues:?}"
    );
}
