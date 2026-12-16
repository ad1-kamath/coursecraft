//! #46: changing font styles on an empty layout placeholder in Master View had no effect.
//! `text.style_range` only styled characters, and an empty placeholder has none.

use coursecraft_course::{Course, ObjectKind};
use serde_json::json;

use crate::Session;

fn session_with_layouts() -> (Session, String, String) {
    let course = Course::from_json(
        &json!({"schema_version": 1, "id": "c", "title": "C", "scenes": [{"id": "sc1", "title": "S",
            "slides": [{"id": "s1", "title": "1", "duration_ms": 5000}]}]})
        .to_string(),
    )
    .expect("valid course");
    let mut s = Session::new(course);
    let master = s.execute("master.add", &json!({})).expect("master.add");
    let mid = master["id"].as_str().expect("master id").to_owned();
    s.execute("master.add_standard_layouts", &json!({ "master": mid }))
        .expect("standard layouts");
    let layout = s
        .course
        .masters
        .iter()
        .find(|m| m.title == "Title Slide")
        .expect("Title Slide layout");
    let title = layout
        .objects
        .iter()
        .find(|o| o.placeholder.is_some())
        .expect("title placeholder");
    let ids = (layout.id.clone(), title.id.clone());
    (s, ids.0, ids.1)
}

fn placeholder_style(
    s: &Session,
    layout: &str,
    object: &str,
) -> (String, f32, String, bool, String) {
    let obj = s
        .course
        .masters
        .iter()
        .find(|m| m.id == layout)
        .and_then(|m| m.objects.iter().find(|o| o.id == object))
        .expect("placeholder");
    let ObjectKind::Text { text, style, .. } = &obj.kind else {
        panic!("placeholder is not text");
    };
    (
        style.font.clone(),
        style.size,
        style.color.0.clone(),
        style.italic,
        text.clone(),
    )
}

#[test]
fn issue46_font_size_colour_and_italic_apply_to_an_empty_layout_placeholder() {
    let (mut s, layout, object) = session_with_layouts();
    let before = placeholder_style(&s, &layout, &object);
    assert!(before.4.is_empty(), "layout placeholders start empty");
    s.execute(
        "text.style_range",
        &json!({"slide": layout, "object": object, "start": 0, "end": 0,
            "font": "Georgia", "size": 60, "color": "#AA2200", "italic": true}),
    )
    .expect("style_range on an empty placeholder");
    let after = placeholder_style(&s, &layout, &object);
    assert_eq!(after.0, "Georgia");
    assert!((after.1 - 60.0).abs() < f32::EPSILON, "size {}", after.1);
    assert_eq!(after.2.to_ascii_uppercase(), "#AA2200");
    assert!(after.3, "italic");
    assert!(after.4.is_empty(), "no text was added");

    s.undo().expect("undo");
    assert_eq!(
        placeholder_style(&s, &layout, &object),
        before,
        "one undo step restores it"
    );
}

#[test]
fn issue46_empty_text_box_on_a_slide_keeps_a_whole_text_style_change() {
    let (mut s, _, _) = session_with_layouts();
    let added = s
        .execute(
            "object.add",
            &json!({"slide": "s1", "kind": {"type": "text", "text": ""},
                "frame": {"x": 10, "y": 10, "w": 200, "h": 40}}),
        )
        .expect("add empty text box");
    let id = added["id"].as_str().expect("id").to_owned();
    s.execute(
        "text.style_range",
        &json!({"slide": "s1", "object": id, "start": 0, "end": 0, "size": 33}),
    )
    .expect("style");
    let obj = s
        .course
        .slide("s1")
        .and_then(|sl| sl.object(&id))
        .map(|(o, _)| o)
        .expect("object");
    let ObjectKind::Text { style, runs, .. } = &obj.kind else {
        panic!("text");
    };
    assert!(
        (style.size - 33.0).abs() < f32::EPSILON,
        "size {}",
        style.size
    );
    assert!(runs.is_empty());
}
