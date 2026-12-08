//! M83 step C commands: Zoom Picture (`image.set_style` `zoomable`), button icons and
//! button sets. One undo step each; bad input changes nothing.

use coursecraft_course::ObjectKind;
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn with_image() -> Session {
    let mut s = Session::blank("Zoom");
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1", "id": "pic",
            "kind": { "type": "image", "src": "media/pic.png", "alt": "A picture" },
            "frame": { "x": 10, "y": 20, "w": 200, "h": 100 }
        }),
    );
    s
}

fn zoomable(s: &Session) -> bool {
    match &s
        .course
        .slide("slide1")
        .expect("slide")
        .object("pic")
        .expect("pic")
        .0
        .kind
    {
        ObjectKind::Image { zoomable, .. } => *zoomable,
        _ => panic!("not an image"),
    }
}

#[test]
fn zoom_picture_toggles_with_one_undo_step() {
    let mut s = with_image();
    let before = s.course.clone();
    assert!(!zoomable(&s));
    let r = ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "zoomable": true }),
    );
    assert_eq!(r["changed"], 1);
    assert!(zoomable(&s));
    // Setting it again changes nothing and leaves no undo step.
    let steps = s.undo_len();
    let r = ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "zoomable": true }),
    );
    assert_eq!(r["changed"], 0);
    assert_eq!(s.undo_len(), steps);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    ok(&mut s, "edit.redo", json!({}));
    assert!(zoomable(&s));
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "zoomable": false }),
    );
    assert!(!zoomable(&s));
}

#[test]
fn zoomable_is_saved_and_omitted_when_false() {
    let mut s = with_image();
    let off = s.course.to_json().expect("json");
    assert!(!off.contains("zoomable"), "omitted when false");
    ok(
        &mut s,
        "image.set_style",
        json!({ "slide": "slide1", "object": "pic", "zoomable": true }),
    );
    let on = s.course.to_json().expect("json");
    assert!(on.contains("\"zoomable\": true") || on.contains("\"zoomable\":true"));
    let back = coursecraft_course::Course::from_json(&on).expect("reload");
    assert_eq!(back, s.course);
}
