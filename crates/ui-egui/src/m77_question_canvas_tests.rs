//! Free question layout in the editor: drag and resize the prompt and answers on the canvas,
//! Reset layout, and the "Use text box…" picker.

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, Slide};
use egui::{Pos2, vec2};
use serde_json::json;

fn hello() -> Course {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&json).expect("valid course")
}

/// A harness on a fresh, empty slide that holds a multiple choice question.
fn harness() -> (TestHarness, String) {
    let mut h = TestHarness::new(hello());
    let sid = h
        .editor
        .run("slide.add", json!({ "title": "Quiz" }))
        .and_then(|v| v["id"].as_str().map(str::to_owned))
        .expect("slide");
    h.editor.run(
        "question.insert",
        json!({ "slide": sid, "kind": "multiple_choice" }),
    );
    h.editor.selection.slide = sid.clone();
    h.editor.selection.object = None;
    h.idle_frame();
    h.idle_frame();
    (h, sid)
}

fn question_of(h: &TestHarness, sid: &str) -> coursecraft_course::Question {
    h.editor
        .session
        .course
        .slide(sid)
        .and_then(|s| s.question.clone())
        .expect("question")
}

fn to_screen(h: &TestHarness, slide_pos: Pos2) -> Pos2 {
    let rect = h.editor.ui.last_slide_rect.expect("slide rect");
    let scale = rect.width() / h.editor.session.course.slide_size.w as f32;
    rect.min + vec2(slide_pos.x * scale, slide_pos.y * scale)
}

fn scale(h: &TestHarness) -> f32 {
    let rect = h.editor.ui.last_slide_rect.expect("slide rect");
    rect.width() / h.editor.session.course.slide_size.w as f32
}

#[test]
fn dragging_an_answer_row_sets_its_frame_in_one_undo_step() {
    let (mut h, sid) = harness();
    let before = h.editor.session.course.clone();
    let steps = h.editor.session.undo_len();
    // The first automatic row is at (80, 160) and 900 by 56.
    let start = to_screen(&h, Pos2::new(300.0, 188.0));
    let dy = 120.0 * scale(&h);
    h.drag_by(start, vec2(0.0, dy), 4, egui::Modifiers::NONE);
    h.idle_frame();
    let q = question_of(&h, &sid);
    let frame = q.choices[0].frame.expect("the row has its own frame now");
    assert!(
        (frame.y - 280.0).abs() <= 2.0,
        "moved down by about 120: {frame:?}"
    );
    assert_eq!((frame.w, frame.h), (900.0, 56.0));
    assert!(q.choices[1].frame.is_none(), "the other rows stay put");
    assert_eq!(h.editor.session.undo_len(), steps + 1, "one undo step");
    h.editor.run("edit.undo", json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn dragging_the_prompt_sets_the_prompt_frame() {
    let (mut h, sid) = harness();
    // The prompt is at (80, 60) and 1120 by 80.
    let start = to_screen(&h, Pos2::new(400.0, 100.0));
    let dx = 60.0 * scale(&h);
    h.drag_by(start, vec2(dx, 0.0), 4, egui::Modifiers::NONE);
    h.idle_frame();
    let q = question_of(&h, &sid);
    let frame = q.prompt_frame.expect("prompt frame");
    assert!((frame.x - 140.0).abs() <= 2.0, "{frame:?}");
}

#[test]
fn resizing_a_picked_row_by_its_handle_sets_a_smaller_frame() {
    let (mut h, sid) = harness();
    // Pick the row with a click, then pull its right edge in.
    h.click_at(to_screen(&h, Pos2::new(300.0, 188.0)));
    h.idle_frame();
    assert!(h.editor.ui.question.selected_item.is_some());
    let right_middle = to_screen(&h, Pos2::new(980.0, 188.0));
    h.drag_by(
        right_middle,
        vec2(-300.0 * scale(&h), 0.0),
        4,
        egui::Modifiers::NONE,
    );
    h.idle_frame();
    let frame = question_of(&h, &sid).choices[0].frame.expect("frame");
    assert!(frame.w < 700.0 && frame.w > 500.0, "{frame:?}");
}

#[test]
fn reset_layout_is_offered_once_something_moved_and_clears_it() {
    let (mut h, sid) = harness();
    // Nothing has been moved: the narrow panel does not offer it.
    h.show_question_panel();
    assert!(h.find_text("Reset layout").is_none());
    h.editor.run(
        "question.set_choice_frame",
        json!({ "slide": sid, "choice": "a", "frame": { "x": 10, "y": 10, "w": 200, "h": 40 } }),
    );
    h.idle_frame();
    h.idle_frame();
    let at = h
        .scroll_right_panel_to("Reset layout")
        .expect("Reset layout button");
    h.click_at(at);
    h.idle_frame();
    let q = question_of(&h, &sid);
    assert!(q.choices.iter().all(|c| c.frame.is_none()));
    h.editor.run("edit.undo", json!({}));
    assert!(question_of(&h, &sid).choices[0].frame.is_some());
}

fn slide_with_boxes() -> (TestHarness, String, String, String) {
    let (mut h, sid) = harness();
    let add = |h: &mut TestHarness, kind: serde_json::Value| -> String {
        h.editor
            .run(
                "object.add",
                json!({ "slide": sid, "kind": kind,
                        "frame": { "x": 100, "y": 400, "w": 300, "h": 50 } }),
            )
            .and_then(|v| v["id"].as_str().map(str::to_owned))
            .expect("object")
    };
    let text = add(&mut h, json!({ "type": "text", "text": "Mine" }));
    let shape = add(
        &mut h,
        json!({ "type": "shape", "shape": "rectangle", "fill": "#FF0000" }),
    );
    (h, sid, text, shape)
}

fn slide_of<'a>(h: &'a TestHarness, sid: &str) -> &'a Slide {
    h.editor.session.course.slide(sid).expect("slide")
}

#[test]
fn the_text_box_picker_lists_only_usable_objects() {
    let (mut h, sid, text, shape) = slide_with_boxes();
    let listed = |h: &TestHarness, choice: &str| -> Vec<String> {
        crate::question::choice_object_candidates(slide_of(h, &sid), choice)
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    };
    let for_a = listed(&h, "a");
    assert!(for_a.contains(&text), "a text box is offered");
    assert!(!for_a.contains(&shape), "a shape is not");
    // Once answer b uses the text box, answer a no longer lists it, but b still does.
    h.editor.run(
        "question.set_choice_object",
        json!({ "slide": sid, "choice": "b", "object": text }),
    );
    assert!(!listed(&h, "a").contains(&text));
    assert!(listed(&h, "b").contains(&text));
}

#[test]
fn picking_a_text_box_in_the_panel_links_it_and_none_clears_it() {
    let (mut h, sid, text, _) = slide_with_boxes();
    h.editor.selection.slide = sid.clone();
    h.editor.selection.object = None;
    h.idle_frame();
    h.idle_frame();
    h.show_question_panel();
    let folded = h
        .scroll_right_panel_to("Answers from text boxes")
        .expect("the text boxes' heading");
    h.click_at(folded);
    h.idle_frame();
    h.scroll_right_panel_to("Use text box… None");
    let combos = h.find_texts("Use text box… None");
    assert!(!combos.is_empty(), "a picker per answer");
    h.click_at(combos[0]);
    h.idle_frame();
    let name = slide_of(&h, &sid)
        .object(&text)
        .map(|(o, _)| {
            if o.name.is_empty() {
                o.id.clone()
            } else {
                o.name.clone()
            }
        })
        .expect("object");
    let item = h.find_text_last(&name).expect("the text box is listed");
    h.click_at(item);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        question_of(&h, &sid).choices[0].object.as_deref(),
        Some(text.as_str())
    );
    h.editor.run(
        "question.set_choice_object",
        json!({ "slide": sid, "choice": "a", "object": null }),
    );
    assert!(question_of(&h, &sid).choices[0].object.is_none());
}
