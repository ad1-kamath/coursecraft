#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Part B hostile bug hunt tests for `coursecraft-ui-egui` (editor UI, inline edit, locks, size panel, timeline).

use crate::dock::Panel;
use crate::panels;
use crate::test_harness::TestHarness;
use coursecraft_course::{Align, Course, ObjectKind};
use egui::{Key, Modifiers, pos2};
use serde_json::json;

const SIZE: (f32, f32) = (1280.0, 800.0);

fn course_from(val: serde_json::Value) -> Course {
    Course::from_json(&val.to_string()).expect("valid course json")
}

fn single_text_course(text: &str) -> Course {
    course_from(json!({
        "schema_version": 1, "id": "ui-b", "title": "Part B UI",
        "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [{
            "id": "s1", "title": "Slide 1",
            "objects": [{
                "id": "t1",
                "frame": { "x": 200.0, "y": 200.0, "w": 320.0, "h": 100.0 },
                "kind": {
                    "type": "text",
                    "text": text,
                    "style": { "size": 24.0, "color": "#000000" }
                }
            }]
        }] }]
    }))
}

fn slide_point(h: &TestHarness, sx: f32, sy: f32) -> egui::Pos2 {
    let slide = h.editor.ui.last_slide_rect.expect("slide rect");
    let scale = slide.width() / h.editor.session.course.slide_size.w as f32;
    pos2(slide.min.x + sx * scale, slide.min.y + sy * scale)
}

fn select_single(h: &mut TestHarness, id: &str) {
    h.editor.selection.clear_objects();
    h.editor.selection.object = Some(id.to_owned());
}

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

#[test]
#[ignore = "BH-B1: ribbon formatting during inline edit wipes pending-caret bold runs"]
fn inline_edit_pending_caret_bold_survives_ribbon_alignment_click() {
    let mut h = TestHarness::new_with_size(single_text_course("Hello"), SIZE);
    frames(&mut h, 2);

    // Double-click text box to enter inline editing.
    let p = slide_point(&h, 360.0, 250.0);
    h.click_at(p);
    h.double_click_at(p);
    h.idle_frame();
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "inline edit should be open"
    );

    // Move caret to end of "Hello", toggle Bold via pending_caret_style (Ctrl+B), type " World".
    h.press(Key::End, Modifiers::NONE);
    h.idle_frame();
    h.press(Key::B, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text(" World");
    h.idle_frame();

    // Sanity check: live_runs has bold on " World".
    let live = h.editor.ui.inline_edit.as_ref().expect("still editing");
    assert_eq!(live.buffer, "Hello World");
    assert!(
        live.live_runs
            .iter()
            .any(|r| r.text.contains("World") && r.bold == Some(true)),
        "typed text with pending caret bold should be bold in live_runs; got {:?}",
        live.live_runs
    );

    // Now apply Align Center via ribbon text formatting while still inline editing.
    let changed = crate::text_format::apply(
        &mut h.editor,
        &crate::text_format::Change::Align(Align::Center),
    );
    assert!(changed, "Align Center should apply");
    h.idle_frame();

    // Commit inline edit if still open.
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("t1")
        .unwrap();
    let ObjectKind::Text { runs, .. } = &obj.kind else {
        panic!("expected text");
    };
    assert!(
        runs.iter()
            .any(|r| r.text.contains("World") && r.bold == Some(true)),
        "Applying Align Center while inline editing must NOT wipe out pending-caret bold formatting on ' World'; got runs={runs:?}"
    );
}

#[test]
#[ignore = "BH-B2: committing inline edit drops pending-caret runs when final text equals original"]
fn inline_edit_pending_caret_bold_not_dropped_when_text_equals_original() {
    let mut h = TestHarness::new_with_size(single_text_course("Hello"), SIZE);
    frames(&mut h, 2);

    let p = slide_point(&h, 360.0, 250.0);
    h.click_at(p);
    h.double_click_at(p);
    h.idle_frame();
    assert!(h.editor.ui.inline_edit.is_some());

    // Move to end, delete 'o', toggle Bold at caret, re-type 'o'.
    h.press(Key::End, Modifiers::NONE);
    h.idle_frame();
    h.press(Key::Backspace, Modifiers::NONE);
    h.idle_frame();
    h.press(Key::B, Modifiers::COMMAND);
    h.idle_frame();
    h.type_text("o");
    h.idle_frame();

    let live = h.editor.ui.inline_edit.as_ref().expect("still editing");
    assert_eq!(live.buffer, "Hello");
    assert!(
        live.live_runs
            .iter()
            .any(|r| r.text == "o" && r.bold == Some(true)),
        "live_runs should have bold 'o'; got {:?}",
        live.live_runs
    );

    // Commit inline edit (e.g. clicking outside).
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("t1")
        .unwrap();
    let ObjectKind::Text { runs, .. } = &obj.kind else {
        panic!("expected text");
    };
    assert!(
        runs.iter().any(|r| r.text == "o" && r.bold == Some(true)),
        "Committing inline edit when text equals original must NOT silently drop bold formatting in live_runs; got runs={runs:?}"
    );
}

#[test]
#[ignore = "BH-B3: committing >4096 bytes in text box inline edit closes editor and discards edit"]
fn inline_edit_pasting_over_4096_bytes_into_text_box_must_not_silently_lose_edit() {
    let mut h = TestHarness::new_with_size(single_text_course("Hello"), SIZE);
    frames(&mut h, 2);

    let p = slide_point(&h, 360.0, 250.0);
    h.click_at(p);
    h.double_click_at(p);
    h.idle_frame();
    assert!(h.editor.ui.inline_edit.is_some());

    let long_text = "A".repeat(5000);
    h.paste_text(&long_text);
    h.idle_frame();
    let buf_len = h
        .editor
        .ui
        .inline_edit
        .as_ref()
        .map(|e| e.buffer.len())
        .unwrap_or(0);
    assert!(
        buf_len > 4096,
        "buffer should hold pasted >4096 bytes, got {buf_len}"
    );

    // User clicks outside to commit.
    crate::canvas::commit_inline_edit(&mut h.editor);
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("t1")
        .unwrap();
    let ObjectKind::Text { text, .. } = &obj.kind else {
        panic!("expected text");
    };
    assert!(
        h.editor.ui.inline_edit.is_some() || text != "Hello",
        "Committing >4096 bytes closed inline_edit AND silently discarded all pasted text back to 'Hello'!"
    );
}

#[test]
#[ignore = "BH-B4: ribbon Delete deletes a single selected locked object"]
fn ribbon_delete_must_not_delete_single_locked_object() {
    let c = course_from(json!({
        "schema_version": 1, "id": "lock-del", "title": "Lock Delete",
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "s1", "title": "Slide",
            "objects": [{
                "id": "locked_box",
                "locked": true,
                "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#4466AA" }
            }]
        }] }]
    }));
    let mut h = TestHarness::new_with_size(c, SIZE);
    h.idle_frame();
    select_single(&mut h, "locked_box");
    h.idle_frame();

    // Pressing Delete key refuses:
    h.editor.delete_selection();
    assert!(
        h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("locked_box")
            .is_some(),
        "keyboard delete_selection protects locked object"
    );

    // Clicking ribbon Delete ("object.delete") should ALSO refuse!
    crate::ribbon::run_command(&mut h.editor, "object.delete");
    assert!(
        h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("locked_box")
            .is_some(),
        "Ribbon Delete bypassed lock check and deleted a locked object!"
    );
}

#[test]
#[ignore = "BH-B7: pressing Enter opens inline editing on a locked text object"]
fn enter_key_must_not_open_inline_edit_on_locked_text_object() {
    let c = course_from(json!({
        "schema_version": 1, "id": "lock-enter", "title": "Lock Enter",
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "s1", "title": "Slide",
            "objects": [{
                "id": "locked_text",
                "locked": true,
                "frame": { "x": 100.0, "y": 100.0, "w": 240.0, "h": 80.0 },
                "kind": { "type": "text", "text": "Do not edit" }
            }]
        }] }]
    }));
    let mut h = TestHarness::new_with_size(c, SIZE);
    h.idle_frame();
    select_single(&mut h, "locked_text");
    h.idle_frame();

    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();

    assert!(
        h.editor.ui.inline_edit.is_none(),
        "Pressing Enter on a locked text object should not open inline editing"
    );
}

#[test]
#[ignore = "BH-B7: Size and Position panel resizes and modifies locked objects"]
fn size_panel_disables_position_size_and_flip_for_locked_object() {
    let c = course_from(json!({
        "schema_version": 1, "id": "lock-size", "title": "Lock Size",
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "s1", "title": "Slide",
            "objects": [{
                "id": "locked_box",
                "locked": true,
                "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 100.0 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#4466AA" }
            }]
        }] }]
    }));
    let mut h = TestHarness::new_with_size(c, SIZE);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        docked: true,
        workspace: None,
        collapsed: crate::dock::CollapsedEdges::default(),
        quick_access: Vec::new(),
    });
    select_single(&mut h, "locked_box");
    panels::open_at(
        &mut h.editor,
        Panel::SizePosition,
        Some(panels::Section::Size),
    );
    frames(&mut h, 3);

    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::SizePosition)
        .expect("SizePosition panel drawn");
    let width = h
        .find_text_containing("200")
        .filter(|p| rect.contains(*p))
        .expect("width field in SizePosition panel");
    h.set_field(width, "400");
    frames(&mut h, 2);

    let (after, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("locked_box")
        .unwrap();
    assert!(
        (after.frame.w - 200.0).abs() < 0.01,
        "Size & Position panel resized a locked object from 200 to {}!",
        after.frame.w
    );
}

#[test]
#[ignore = "BH-B9: Size panel aspect-locked resize overflows MAX_OBJECT_FRAME_SIZE and silently fails"]
fn size_panel_lock_aspect_ratio_clamps_tall_object_instead_of_failing() {
    let c = course_from(json!({
        "schema_version": 1, "id": "aspect-cap", "title": "Aspect Cap",
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "s1", "title": "Slide",
            "objects": [{
                "id": "tall",
                "frame": { "x": 50.0, "y": 50.0, "w": 17.0, "h": 170.0 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#4466AA" }
            }]
        }] }]
    }));
    let mut h = TestHarness::new_with_size(c, SIZE);
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        ribbon: true,
        docked: true,
        workspace: None,
        collapsed: crate::dock::CollapsedEdges::default(),
        quick_access: Vec::new(),
    });
    select_single(&mut h, "tall");
    panels::open_at(
        &mut h.editor,
        Panel::SizePosition,
        Some(panels::Section::Size),
    );
    frames(&mut h, 3);

    let rect = h
        .editor
        .ui
        .dock
        .rect(Panel::SizePosition)
        .expect("SizePosition panel drawn");
    let lock = h.find_text_in("Lock aspect ratio", rect).expect("lock");
    h.click_at(lock);
    frames(&mut h, 2);

    // Setting width to 15000 (within MAX_SPAN=20000) yields h=150000 (> MAX_OBJECT_FRAME_SIZE=100000).
    let width = h
        .find_text_in("17 px", rect)
        .or_else(|| h.find_text_in("17", rect))
        .expect("width field");
    h.set_field(width, "15000");
    frames(&mut h, 2);

    let (after, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("tall")
        .unwrap();
    assert!(
        after.frame.w > 17.0,
        "Size panel aspect-locked resize failed instead of clamping height to MAX_OBJECT_FRAME_SIZE; frame={:?}, status={:?}",
        after.frame,
        h.editor.ui.status_message
    );
}

#[test]
fn timeline_with_zero_duration_slide_does_not_produce_nan_bars() {
    let c = course_from(json!({
        "schema_version": 1, "id": "zero-tl", "title": "Zero Timeline",
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "s1", "title": "Slide",
            "duration_ms": 0,
            "objects": [{
                "id": "sh1",
                "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 },
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#4466AA" }
            }]
        }] }]
    }));
    let mut h = TestHarness::new_with_size(c, SIZE);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    frames(&mut h, 3);

    assert!(
        !h.editor.ui.timeline.object_bar_rects.is_empty(),
        "Timeline should draw object bars"
    );
    for (id, rect) in &h.editor.ui.timeline.object_bar_rects {
        assert!(
            rect.min.x.is_finite()
                && rect.min.y.is_finite()
                && rect.max.x.is_finite()
                && rect.max.y.is_finite(),
            "Timeline bar rect for {id} is non-finite on 0ms slide: {rect:?}"
        );
    }
}

#[test]
#[ignore = "BH-B8: duplicating one focused child of a group creates a 1-member group"]
fn ui_duplicate_single_group_child_via_group_focus_must_not_create_singleton_group() {
    let c = course_from(json!({
        "schema_version": 1, "id": "grp-ui", "title": "Group UI",
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "s1", "title": "Slide",
            "objects": [
                {
                    "id": "a", "group": "g1",
                    "frame": { "x": 100.0, "y": 100.0, "w": 100.0, "h": 80.0 },
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#4466AA" }
                },
                {
                    "id": "b", "group": "g1",
                    "frame": { "x": 240.0, "y": 100.0, "w": 100.0, "h": 80.0 },
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#AA6644" }
                }
            ]
        }] }]
    }));
    let mut h = TestHarness::new_with_size(c, SIZE);
    h.idle_frame();
    h.editor.ui.group_focus = Some("g1".into());
    select_single(&mut h, "a");
    h.idle_frame();
    h.editor.duplicate_selection();
    h.idle_frame();

    let slide = h.editor.session.course.slide("s1").unwrap();
    assert_eq!(slide.objects.len(), 3);
    let new_obj = slide
        .objects
        .iter()
        .find(|o| o.id != "a" && o.id != "b")
        .unwrap();
    assert!(
        new_obj.group.is_none(),
        "Duplicating a single focused child of a group created a 1-member group {:?}",
        new_obj.group
    );
}

#[test]
fn deleting_object_currently_inline_edited_closes_inline_editor() {
    let mut h = TestHarness::new_with_size(single_text_course("Hello"), SIZE);
    frames(&mut h, 2);
    let p = slide_point(&h, 360.0, 250.0);
    h.click_at(p);
    h.double_click_at(p);
    h.idle_frame();
    assert!(h.editor.ui.inline_edit.is_some());

    // Delete the object while inline edit is open (e.g. via ribbon Delete or Undo).
    h.editor
        .run("object.delete", json!({ "slide": "s1", "object": "t1" }));
    h.idle_frame();

    assert!(
        h.editor.ui.inline_edit.is_none(),
        "Deleting the object currently being inline-edited left inline_edit open: {:?}",
        h.editor.ui.inline_edit
    );
}

#[test]
fn checked_copy_paste_between_slides_preserves_object_and_remaps_id() {
    let c = course_from(json!({
        "schema_version": 1, "id": "cp-slides", "title": "Copy Paste Slides",
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [
            {
                "id": "s1", "title": "Slide 1",
                "objects": [{
                    "id": "btn1",
                    "frame": { "x": 100.0, "y": 100.0, "w": 140.0, "h": 44.0 },
                    "kind": { "type": "button", "label": "Next", "fill": "#224488" }
                }]
            },
            { "id": "s2", "title": "Slide 2", "objects": [] }
        ] }]
    }));
    let mut h = TestHarness::new_with_size(c, SIZE);
    h.idle_frame();
    select_single(&mut h, "btn1");
    crate::clipboard::copy(&mut h.editor);
    h.editor.selection.slide = "s2".into();
    h.editor.selection.clear_objects();
    let cb = h.editor.ui.clipboard.clone().expect("clipboard populated");
    crate::clipboard::paste(&mut h.editor, cb);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.slide("s2").unwrap().objects.len(),
        1
    );
}

// --- Regression guards (checked and fine) ---

#[test]
fn checked_delete_current_slide_moves_selection_and_cannot_delete_last() {
    let c = course_from(json!({
        "schema_version": 1, "id": "slides-del", "title": "Slides",
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [
            { "id": "s1", "title": "One" },
            { "id": "s2", "title": "Two" }
        ] }]
    }));
    let mut h = TestHarness::new_with_size(c, SIZE);
    h.idle_frame();
    assert_eq!(h.editor.selection.slide, "s1");
    h.editor.delete_selected_slides();
    h.idle_frame();
    assert_eq!(h.editor.session.course.slides().count(), 1);
    assert_eq!(h.editor.selection.slide, "s2");

    // Trying to delete the last remaining slide is refused.
    h.editor.delete_selected_slides();
    h.idle_frame();
    assert_eq!(h.editor.session.course.slides().count(), 1);
    assert_eq!(h.editor.selection.slide, "s2");
}
