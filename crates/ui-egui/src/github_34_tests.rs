//! GitHub #34: clicking a placeholder on a new course must not put text in it by itself.

use crate::test_harness::TestHarness;
use coursecraft_course::ObjectKind;
use egui::pos2;

fn harness() -> TestHarness {
    let course = coursecraft_engine::Session::new_course("New").course;
    let mut h = TestHarness::new_with_size(course, (1280.0, 800.0));
    h.idle_frame();
    h.idle_frame();
    h
}

fn slide_point(h: &TestHarness, x: f32, y: f32) -> egui::Pos2 {
    let slide = h.editor.ui.last_slide_rect.expect("slide rect");
    let s = slide.width() / 1280.0;
    pos2(slide.min.x + x * s, slide.min.y + y * s)
}

/// The centre of the slide's title placeholder hint, in slide coordinates.
fn title_hint(h: &TestHarness) -> (String, egui::Pos2) {
    let course = &h.editor.session.course;
    let slide = course.slides().next().expect("slide");
    let ph = course
        .slide_placeholders(slide)
        .into_iter()
        .find(|o| o.placeholder == Some(coursecraft_course::PlaceholderKind::Title))
        .expect("title placeholder");
    (
        ph.id.clone(),
        pos2(ph.frame.x + ph.frame.w / 2.0, ph.frame.y + ph.frame.h / 2.0),
    )
}

#[test]
fn gh34_clicking_the_title_placeholder_starts_typing_with_no_text() {
    let mut h = harness();
    let (id, at) = title_hint(&h);
    h.click_at(slide_point(&h, at.x, at.y));
    h.idle_frame();
    let edit = h
        .editor
        .ui
        .inline_edit
        .as_ref()
        .expect("typing in the title");
    assert_eq!(edit.object, id);
    assert_eq!(edit.buffer, "", "the slide name is not put in the title");
}

#[test]
fn gh34_leaving_a_clicked_placeholder_empty_puts_the_prompt_back() {
    let mut h = harness();
    let undo_before = h.editor.session.undo_len();
    let (id, at) = title_hint(&h);
    h.click_at(slide_point(&h, at.x, at.y));
    h.idle_frame();
    // Click empty slide space far from the placeholders to stop typing.
    h.click_at(slide_point(&h, 1270.0, 710.0));
    h.idle_frame();
    h.idle_frame();
    let slide = h.editor.session.course.slides().next().expect("slide");
    assert!(
        slide.object(&id).is_none(),
        "the placeholder is unfilled again"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before,
        "no undo step left behind"
    );
    assert!(
        h.editor.session.redo_names().is_empty(),
        "no redo step either"
    );
    assert!(
        h.find_text("Click to add title").is_some(),
        "the prompt shows again"
    );
}

#[test]
fn gh34_typing_in_a_clicked_placeholder_keeps_the_text() {
    let mut h = harness();
    let (id, at) = title_hint(&h);
    h.click_at(slide_point(&h, at.x, at.y));
    h.idle_frame();
    if let Some(edit) = h.editor.ui.inline_edit.as_mut() {
        edit.buffer = "Welcome".into();
    }
    h.click_at(slide_point(&h, 1270.0, 710.0));
    h.idle_frame();
    h.idle_frame();
    let slide = h.editor.session.course.slides().next().expect("slide");
    let (object, _) = slide.object(&id).expect("filled");
    let ObjectKind::Text { text, .. } = &object.kind else {
        panic!("text box");
    };
    assert_eq!(text, "Welcome");
}
