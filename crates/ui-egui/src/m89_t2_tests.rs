//! M89 T2: autosave includes the text an author is still typing.

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};
use egui::vec2;

fn hello() -> Course {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&json).expect("valid course")
}

fn text_of(course: &Course, slide: &str, object: &str) -> String {
    match &course
        .slide(slide)
        .and_then(|s| s.object(object))
        .map(|(o, _)| &o.kind)
    {
        Some(ObjectKind::Text { text, .. }) => text.clone(),
        other => panic!("not a text object: {other:?}"),
    }
}

/// A harness with the intro title open in the inline editor and `typed` in its buffer.
fn typing(typed: &str) -> TestHarness {
    let mut h = TestHarness::new(hello());
    h.editor.selection.slide = "s-intro".into();
    h.editor.selection.object = Some("title".into());
    h.idle_frame();
    h.idle_frame();
    let slide_rect = h.editor.ui.last_slide_rect.expect("slide rect");
    let scale = slide_rect.width() / h.editor.session.course.slide_size.w as f32;
    let frame = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object("title"))
        .map(|(o, _)| o.frame)
        .expect("title");
    let centre = slide_rect.min
        + vec2(
            (frame.x + frame.w * 0.5) * scale,
            (frame.y + frame.h * 0.5) * scale,
        );
    h.click_at(centre);
    h.click_at(centre);
    h.idle_frame();
    h.editor
        .ui
        .inline_edit
        .as_mut()
        .expect("inline edit")
        .buffer = typed.to_owned();
    h
}

#[test]
fn the_autosave_snapshot_includes_text_still_being_typed() {
    let mut h = typing("Typed but not committed");
    let revision = h.editor.session.revision;
    let undo = h.editor.session.undo_len();
    let original = text_of(&h.editor.session.course, "s-intro", "title");
    assert_ne!(original, "Typed but not committed");

    let snapshot = h.editor.course_for_autosave();

    assert_eq!(
        text_of(&snapshot, "s-intro", "title"),
        "Typed but not committed",
        "the autosave must hold the typed text"
    );
    // The live editor is untouched: still typing, nothing committed, no new undo step.
    assert_eq!(
        text_of(&h.editor.session.course, "s-intro", "title"),
        original
    );
    assert_eq!(h.editor.session.revision, revision);
    assert_eq!(h.editor.session.undo_len(), undo);
    let edit = h.editor.ui.inline_edit.as_ref().expect("still editing");
    assert_eq!(edit.buffer, "Typed but not committed");
    assert!(h.editor.ui.last_error.is_none());
}

#[test]
fn pending_inline_text_counts_as_an_unsaved_change() {
    let mut h = typing("Typed but not committed");
    assert!(h.editor.pending_inline_stamp().is_some());
    let first = h.editor.pending_inline_stamp();
    h.editor
        .ui
        .inline_edit
        .as_mut()
        .expect("edit")
        .buffer
        .push('!');
    assert_ne!(
        h.editor.pending_inline_stamp(),
        first,
        "more typing is a new stamp"
    );
    let original = h
        .editor
        .ui
        .inline_edit
        .as_ref()
        .expect("edit")
        .original
        .clone();
    h.editor.ui.inline_edit.as_mut().expect("edit").buffer = original;
    assert_eq!(
        h.editor.pending_inline_stamp(),
        None,
        "no change, nothing pending"
    );
}

#[test]
fn without_an_inline_edit_the_snapshot_is_just_the_course() {
    let mut h = TestHarness::new(hello());
    assert!(h.editor.pending_inline_stamp().is_none());
    let snapshot = h.editor.course_for_autosave();
    assert_eq!(snapshot, h.editor.session.course);
}

#[test]
fn m89_fix_the_autosave_snapshot_does_not_open_document_tabs() {
    let mut h = typing("Typed but not committed");
    h.editor.ui.ribbon.visible = true;
    h.editor.ui.doc_tabs.open.clear();
    h.editor.ui.doc_tabs.preview = None;
    let _ = h.editor.course_for_autosave();
    assert!(
        h.editor.ui.doc_tabs.open.is_empty(),
        "an autosave tick must not pin a tab: {:?}",
        h.editor.ui.doc_tabs.open
    );
    assert!(h.editor.ui.doc_tabs.preview.is_none());
}
