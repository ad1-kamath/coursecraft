//! M69 S14 item 44: the ribbon text state is cached and every input invalidates it.

use crate::test_harness::TestHarness;
use crate::text_format::{self, Change};
use coursecraft_course::Course;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn harness() -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some("title".into());
    h.idle_frame();
    h
}

const SENTINEL: &str = "sentinel";

/// Plant a marker, refresh, and report whether the state was recomputed.
fn recomputed(h: &mut TestHarness) -> bool {
    h.editor.ui.ribbon.text = Err(SENTINEL);
    crate::ribbon::refresh_text_state(&mut h.editor);
    h.editor.ui.ribbon.text != Err(SENTINEL)
}

fn open_edit(h: &mut TestHarness, buffer: &str, caret: usize) {
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: "title".into(),
        buffer: buffer.into(),
        original: "Workplace Safety Basics".into(),
        is_button: false,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: 0,
        state_name: None,
        extra_id: None,
    });
    h.editor.ui.inline_edit_selection = Some(("s-intro".into(), "title".into(), None, caret));
}

#[test]
fn idle_frames_reuse_the_cached_state() {
    let mut h = harness();
    crate::ribbon::refresh_text_state(&mut h.editor);
    assert!(!recomputed(&mut h));
    assert!(!recomputed(&mut h));
}

#[test]
fn a_course_edit_recomputes() {
    let mut h = harness();
    crate::ribbon::refresh_text_state(&mut h.editor);
    assert!(text_format::apply(&mut h.editor, &Change::Bold));
    assert!(recomputed(&mut h));
    assert_eq!(
        h.editor.ui.ribbon.text.as_ref().map(|s| s.bold),
        Ok(Some(false))
    );
}

#[test]
fn undo_and_redo_recompute() {
    let mut h = harness();
    assert!(text_format::apply(&mut h.editor, &Change::Bold));
    crate::ribbon::refresh_text_state(&mut h.editor);
    h.editor.run("edit.undo", serde_json::json!({}));
    assert!(recomputed(&mut h));
    assert_eq!(
        h.editor.ui.ribbon.text.as_ref().map(|s| s.bold),
        Ok(Some(true))
    );
    h.editor.run("edit.redo", serde_json::json!({}));
    assert!(recomputed(&mut h));
    assert_eq!(
        h.editor.ui.ribbon.text.as_ref().map(|s| s.bold),
        Ok(Some(false))
    );
}

#[test]
fn a_selection_change_recomputes() {
    let mut h = harness();
    crate::ribbon::refresh_text_state(&mut h.editor);
    h.editor.selection.object = None;
    assert!(recomputed(&mut h));
    assert!(h.editor.ui.ribbon.text.is_err());
}

#[test]
fn a_new_course_recomputes() {
    let mut h = harness();
    crate::ribbon::refresh_text_state(&mut h.editor);
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    h.editor.replace_course(course);
    // `replace_course` resets the selection; restore it, so only the epoch differs.
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some("title".into());
    assert!(recomputed(&mut h));
}

#[test]
fn story_view_and_state_editing_recompute() {
    let mut h = harness();
    crate::ribbon::refresh_text_state(&mut h.editor);
    h.editor.ui.story_view = true;
    assert!(recomputed(&mut h));
    assert!(h.editor.ui.ribbon.text.is_err());
    h.editor.ui.story_view = false;
    assert!(recomputed(&mut h));
    h.editor.ui.editing_state = Some(crate::ui_state::StateEditSession {
        slide_id: "s-intro".into(),
        object_id: "title".into(),
        state_name: "hover".into(),
        selected_extra: None,
    });
    assert!(recomputed(&mut h));
    assert!(h.editor.ui.ribbon.text.is_ok());
    h.editor.ui.editing_state = Some(crate::ui_state::StateEditSession {
        slide_id: "s-intro".into(),
        object_id: "title".into(),
        state_name: "hover".into(),
        selected_extra: Some("extra-1".into()),
    });
    assert!(recomputed(&mut h));
    assert!(h.editor.ui.ribbon.text.is_err());
}

#[test]
fn inline_edit_text_and_caret_changes_are_never_stale() {
    let mut h = harness();
    crate::ribbon::refresh_text_state(&mut h.editor);
    open_edit(&mut h, "Workplace", 3);
    assert!(recomputed(&mut h), "opening an edit recomputes");
    assert!(
        recomputed(&mut h),
        "an open edit is never served from cache"
    );
    h.editor.ui.inline_edit_selection = Some(("s-intro".into(), "title".into(), Some((0, 4)), 4));
    assert!(recomputed(&mut h));
    // Closing the edit must not serve the state computed during it.
    h.editor.ui.inline_edit = None;
    h.editor.ui.inline_edit_selection = None;
    assert!(recomputed(&mut h));
    assert!(!recomputed(&mut h));
}

#[test]
fn a_pending_caret_style_recomputes() {
    let mut h = harness();
    crate::ribbon::refresh_text_state(&mut h.editor);
    h.editor.ui.properties.pending_caret_style = Some(crate::properties::PendingCaretStyle {
        slide: "s-intro".into(),
        object: "title".into(),
        cell: None,
        cursor: 2,
        patch: coursecraft_course::TextRunPatch::default(),
    });
    assert!(recomputed(&mut h));
}
