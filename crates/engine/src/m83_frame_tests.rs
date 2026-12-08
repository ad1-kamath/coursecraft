//! `frame` through `image.set_style`.

use coursecraft_course::{FrameKind, ObjectKind, PictureFrame};
use serde_json::{Value as Json, json};

use crate::Session;

fn session() -> Session {
    let mut s = Session::blank("Frames");
    for id in ["a", "b"] {
        s.execute(
            "object.add",
            &json!({
                "slide": "slide1", "id": id,
                "kind": { "type": "image", "src": "media/pic.png", "alt": "A picture" },
                "frame": { "x": 10, "y": 20, "w": 200, "h": 100 }
            }),
        )
        .expect("add");
    }
    s
}

fn frame(s: &Session, id: &str) -> Option<PictureFrame> {
    match &s.course.slide("slide1")?.object(id)?.0.kind {
        ObjectKind::Image { frame, .. } => frame.clone(),
        _ => None,
    }
}

fn run(s: &mut Session, p: Json) -> Result<Json, crate::EngineError> {
    s.execute("image.set_style", &p)
}

#[test]
fn a_frame_is_set_cleared_and_undone_in_one_step_for_many_pictures() {
    let mut s = session();
    run(
        &mut s,
        json!({ "slide": "slide1", "objects": ["a", "b"],
                "frame": { "kind": "gallery_mat", "accent": "#FF8800", "thickness": 9.0 } }),
    )
    .expect("set");
    for id in ["a", "b"] {
        let f = frame(&s, id).expect("frame");
        assert_eq!(f.kind, FrameKind::GalleryMat);
        assert!((f.thickness - 3.0).abs() < 1e-6, "thickness is capped");
    }
    s.undo().expect("undo");
    assert!(frame(&s, "a").is_none() && frame(&s, "b").is_none());
    s.redo().expect("redo");
    run(
        &mut s,
        json!({ "slide": "slide1", "object": "a", "frame": null }),
    )
    .expect("clear");
    assert!(frame(&s, "a").is_none());
    assert!(frame(&s, "b").is_some());
}

#[test]
fn a_frame_keeps_the_other_style_fields_and_refuses_bad_colours() {
    let mut s = session();
    run(
        &mut s,
        json!({ "slide": "slide1", "object": "a", "soft_edge": 12 }),
    )
    .expect("soft edge");
    run(
        &mut s,
        json!({ "slide": "slide1", "object": "a", "frame": { "kind": "neon" } }),
    )
    .expect("frame");
    match &s
        .course
        .slide("slide1")
        .expect("s")
        .object("a")
        .expect("a")
        .0
        .kind
    {
        ObjectKind::Image {
            soft_edge, frame, ..
        } => {
            assert_eq!(*soft_edge, Some(12.0));
            assert!(frame.is_some());
        }
        _ => panic!("image"),
    }
    let bad = run(
        &mut s,
        json!({ "slide": "slide1", "object": "a", "frame": { "kind": "neon", "color": "red" } }),
    );
    assert!(bad.is_err());
    assert!(
        run(
            &mut s,
            json!({ "slide": "slide1", "object": "a", "frame": { "kind": "x" } })
        )
        .is_err()
    );
}
