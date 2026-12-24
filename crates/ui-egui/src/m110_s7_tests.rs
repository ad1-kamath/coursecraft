//! M110 s7: copied slides bring their layout to another course.

use serde_json::json;

use crate::{Editor, clipboard};
use coursecraft_course::Course;

fn editor(with_layout: bool) -> Editor {
    let mut course = json!({
        "schema_version": 1, "id": "course", "title": "Course",
        "scenes": [{ "id": "sc", "title": "S", "slides": [{ "id": "s1", "title": "One" }] }]
    });
    if with_layout {
        course["masters"] = json!([
            { "id": "m1", "title": "Mine" },
            { "id": "l1", "title": "Mine wide", "master": "m1" }
        ]);
        course["scenes"][0]["slides"][0]["master"] = json!("l1");
    }
    Editor::new(Course::from_json(&course.to_string()).expect("course"))
}

fn copy_text(source: &mut Editor) -> String {
    let payload = clipboard::copy_slide(source).expect("slide copies");
    clipboard::write(source, payload, String::new());
    source.ui.clipboard_text.clone().unwrap_or_default()
}

#[test]
fn m110_s7_a_slide_pasted_into_another_course_brings_its_layout() {
    let text = copy_text(&mut editor(true));
    let mut target = editor(false);
    clipboard::paste_text(&mut target, &text);
    clipboard::paste_text(&mut target, &text);
    let course = &target.session.course;
    assert_eq!(course.masters.len(), 2);
    assert_eq!(
        course
            .slides()
            .filter(|s| s.master.as_deref() == Some("l1"))
            .count(),
        2
    );
}

#[test]
fn m110_s7_pasting_back_after_editing_the_layout_makes_no_second_layout() {
    let mut source = editor(true);
    let text = copy_text(&mut source);
    source
        .session
        .execute(
            "object.add",
            &json!({ "slide": "l1", "id": "added", "kind": { "type": "text", "text": "New" },
                     "frame": { "x": 1, "y": 1, "w": 100, "h": 40 } }),
        )
        .expect("edit layout");
    clipboard::paste_text(&mut source, &text);
    let course = &source.session.course;
    assert_eq!(course.masters.len(), 2);
    assert_eq!(course.slides().count(), 2);
    assert!(course.slides().all(|s| s.master.as_deref() == Some("l1")));
}
