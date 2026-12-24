//! M110 s2: Apply Layout in the editor moves content into the layout's places.

use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use serde_json::{Value, json};

/// A course with a picture-less layout `words` and slide1 holding a title and a picture.
fn harness() -> (TestHarness, String) {
    let mut s = coursecraft_engine::Session::blank("Course");
    let mut run = |id: &str, params: Value| {
        s.execute(id, &params)
            .unwrap_or_else(|e| panic!("{id}: {e}"))
    };
    run("master.add", json!({ "title": "Base" }));
    run(
        "master.add_layout",
        json!({ "master": "master1", "id": "words" }),
    );
    run(
        "object.add",
        json!({ "slide": "slide1", "id": "head", "kind": { "type": "text", "text": "Heading" },
                "frame": { "x": 10, "y": 10, "w": 200, "h": 60 } }),
    );
    run(
        "object.add",
        json!({ "slide": "slide1", "id": "photo",
                "kind": { "type": "image", "src": "media/p.png", "alt": "A picture" },
                "frame": { "x": 10, "y": 300, "w": 200, "h": 200 } }),
    );
    run(
        "master.add_placeholder",
        json!({ "master": "words", "kind": "title", "id": "name",
                "frame": { "x": 80, "y": 40, "w": 900, "h": 90 } }),
    );
    let mut course: Course = s.course.clone();
    // A layout with a title place and nothing else.
    if let Some(layout) = course.masters.iter_mut().find(|m| m.id == "words") {
        layout.objects.retain(|o| o.id == "name");
    }
    let parent = course
        .masters
        .iter()
        .find(|m| m.master.is_none())
        .map(|m| m.id.clone())
        .unwrap_or_default();
    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "slide1".into();
    h.idle_frame();
    (h, parent)
}

#[test]
fn m110_s2_apply_layout_keeps_what_does_not_fit_and_says_so() {
    let (mut h, _) = harness();
    crate::slides::apply_layout(&mut h.editor, "words");
    let slide = h.editor.session.course.play_slide("slide1");
    let slide = slide.unwrap_or_else(|| panic!("slide1"));
    assert_eq!(slide.master.as_deref(), Some("words"));
    let head = slide.objects.iter().find(|o| o.id == "head");
    assert!(head.is_some_and(|o| o.place.is_some() && o.frame.y != 10.0));
    let photo = slide.objects.iter().find(|o| o.id == "photo");
    assert!(photo.is_some_and(|o| o.place.as_deref() == Some("") && o.frame.y == 300.0));
    let status = h.editor.ui.status_message.as_ref().map(|(m, _)| m.as_str());
    assert_eq!(
        status,
        Some("1 object has no place in this layout and stayed where it was")
    );
}

#[test]
fn m110_s2_apply_layout_still_applies_a_top_level_master() {
    let (mut h, parent) = harness();
    crate::slides::apply_layout(&mut h.editor, &parent);
    let slide = h.editor.session.course.play_slide("slide1");
    assert_eq!(
        slide.and_then(|s| s.master.as_deref()),
        Some(parent.as_str())
    );
}
