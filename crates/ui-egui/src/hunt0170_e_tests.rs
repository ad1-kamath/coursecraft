//! Bug hunt area E (0.17.0): M102 s4/s5 and #60 probes.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::test_harness::TestHarness;
use crate::{BottomTab, EditorRequest, canvas_fit_rect, canvas_rect};
use coursecraft_course::Course;
use coursecraft_render::SlideTransform;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use std::sync::Arc;

fn title_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "hunt-e-title",
            "title": "Original Title",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 5000,
                    "objects": [
                        {
                            "id": "txt1",
                            "name": "Body text",
                            "kind": { "type": "text", "text": "Hello world" },
                            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("title course")
}

fn open_publish(harness: &mut TestHarness) {
    harness.editor.set_publish_available(true);
    harness.editor.open_publish_dialog();
    harness.idle_frame();
    harness.idle_frame();
}

fn replace_title(harness: &mut TestHarness, text: &str) {
    let field_pos = harness
        .find_text_last("Original Title")
        .expect("course title field content");
    harness.click_at(field_pos);
    harness.idle_frame();
    harness.press(Key::A, Modifiers::COMMAND);
    harness.type_text(text);
    harness.idle_frame();
}

fn click_for_requests(harness: &mut TestHarness, pos: Pos2) -> Vec<EditorRequest> {
    let mut out = harness.frame(vec![Event::PointerMoved(pos)]);
    out.extend(harness.frame(vec![Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    }]));
    out.extend(harness.frame(vec![Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    }]));
    out
}

#[test]
fn hunt0170_e_publish_cancel_after_title_edit_does_not_commit_title() {
    let mut h = TestHarness::new_with_size(title_course(), (1280.0, 1200.0));
    h.editor.selection.slide = "s1".to_owned();
    open_publish(&mut h);

    let undo_before = h.editor.session.undo_len();
    replace_title(&mut h, "Cancelled Draft Title");
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(h.editor.ui.publish.title_buf, "Cancelled Draft Title");

    let cancel = h.find_text_last("Cancel").expect("Cancel button");
    let _ = click_for_requests(&mut h, cancel);
    h.idle_frame();

    assert!(
        !h.editor.ui.publish.open,
        "Cancel closes the Publish dialog"
    );
    assert!(
        h.editor.session.course.title == "Original Title"
            && h.editor.session.undo_len() == undo_before,
        "Cancel must not commit the drafted title or add an undo step: title={:?}, undo_len={} (before {})",
        h.editor.session.course.title,
        h.editor.session.undo_len(),
        undo_before
    );
}

#[test]
fn hunt0170_e_publish_title_x_close_does_not_commit_title() {
    let mut h = TestHarness::new_with_size(title_course(), (1280.0, 1200.0));
    h.editor.selection.slide = "s1".to_owned();
    open_publish(&mut h);

    let undo_before = h.editor.session.undo_len();
    replace_title(&mut h, "Closed Draft Title");
    h.press(Key::Enter, Modifiers::NONE);
    assert_eq!(h.editor.ui.publish.title_buf, "Closed Draft Title");

    // Clicking outside the dialog / onto the dialog scrim closes it via open=false in dialog.
    // Use Escape only after unfocusing the field by clicking the non-text dialog title area is
    // hard to hit; instead drive the dialog close via its open flag as the X does.
    h.editor.ui.publish.open = false;
    h.idle_frame();

    assert_eq!(
        h.editor.session.course.title, "Original Title",
        "closing the dialog must not commit an uncommitted title"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before,
        "closing the dialog must not add an undo step"
    );
}

#[test]
fn hunt0170_e_publish_cancel_then_undo_restores_title_cleanly() {
    let mut h = TestHarness::new_with_size(title_course(), (1280.0, 1200.0));
    h.editor.selection.slide = "s1".to_owned();
    open_publish(&mut h);

    replace_title(&mut h, "Draft To Undo");
    let cancel = h.find_text_last("Cancel").expect("Cancel button");
    let _ = click_for_requests(&mut h, cancel);
    h.idle_frame();
    h.idle_frame();

    // One undo after closing must restore the original title.
    h.press(Key::Z, Modifiers::COMMAND);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.title, "Original Title",
        "undo after closing the Publish dialog restores the original title"
    );
}

#[test]
fn hunt0170_e_publish_long_title_blocks_publish_with_inline_feedback() {
    let mut h = TestHarness::new_with_size(title_course(), (1280.0, 1200.0));
    h.editor.selection.slide = "s1".to_owned();
    open_publish(&mut h);

    replace_title(&mut h, &"A".repeat(5000));
    h.editor
        .run(
            "course.set_publish_settings",
            serde_json::json!({"lms_status": "passed_failed"}),
        )
        .unwrap();
    h.idle_frame();
    assert_eq!(h.editor.ui.publish.title_buf.len(), 5000);

    let publish = h.find_text_last("Publish").expect("Publish button");
    let requests = click_for_requests(&mut h, publish);
    h.idle_frame();

    assert_eq!(
        h.editor.session.course.title, "Original Title",
        "an over-long title is not committed"
    );
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r, EditorRequest::Publish { .. })),
        "Publish is blocked for an over-long title"
    );
    assert!(
        h.editor.ui.publish.title_error.is_some(),
        "the user sees an inline title error for an over-long title (last_error={:?})",
        h.editor.ui.last_error
    );
}

#[test]
fn hunt0170_e_publish_title_with_newline_or_control_is_rejected_or_kept_single_line() {
    let mut h = TestHarness::new_with_size(title_course(), (1280.0, 1200.0));
    h.editor.selection.slide = "s1".to_owned();
    open_publish(&mut h);

    replace_title(&mut h, "Line One");
    // Paste text with a newline and a control character into the single-line field.
    h.paste_text("Line One\nLine Two\u{0007}");
    h.idle_frame();
    assert!(
        !h.editor.ui.publish.title_buf.contains('\n')
            && !h.editor.ui.publish.title_buf.contains('\u{0007}'),
        "single-line course title field accepted newline/control chars: {:?}",
        h.editor.ui.publish.title_buf
    );
}

#[test]
fn hunt0170_e_publish_invisible_control_char_title_is_rejected_not_committed() {
    let mut h = TestHarness::new_with_size(title_course(), (1280.0, 1200.0));
    h.editor.selection.slide = "s1".to_owned();
    open_publish(&mut h);

    let field_pos = h
        .find_text_last("Original Title")
        .expect("course title field content");
    h.click_at(field_pos);
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    h.paste_text("\u{0007}");
    h.idle_frame();
    assert_eq!(
        h.editor.ui.publish.title_buf, "",
        "control characters are removed from the single-line Title field, so a control-only paste leaves it empty"
    );

    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor.session.course.title != "\u{0007}",
        "an invisible control-only title must be rejected like an empty title, not committed: {:?}",
        h.editor.session.course.title
    );
    assert!(
        h.editor.ui.publish.title_error.is_some(),
        "an invisible control-only title shows the empty-title error"
    );
}

#[test]
fn hunt0170_e_c_key_is_blocked_while_publish_dialog_is_open_during_playback() {
    let mut h = TestHarness::new(title_course());
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 320.0;
    h.editor.ui.timeline.focused = false;
    h.idle_frame();
    h.idle_frame();
    h.editor.toggle_timeline_playback(5000);
    assert!(h.editor.timeline_playback.is_playing());
    let now = h.editor.timeline_mono_ms;
    h.editor.timeline_playback.seek_to(1000, 5000, now);
    h.editor.ui.timeline.playhead_ms = 1000;
    open_publish(&mut h);

    let before: Vec<u32> = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("s1")
        .cue_points
        .iter()
        .map(|c| c.at_ms)
        .collect();
    h.press(Key::C, Modifiers::NONE);
    h.idle_frame();
    let after: Vec<u32> = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("s1")
        .cue_points
        .iter()
        .map(|c| c.at_ms)
        .collect();
    assert_eq!(
        after, before,
        "C during playback behind an open Publish dialog must not add a cue"
    );
}

#[test]
fn hunt0170_e_c_key_on_zero_duration_slide_while_playing_does_not_error_without_cue() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "hunt-e-zero",
            "title": "Zero Duration",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 0,
                    "objects": []
                }]
            }]
        })
        .to_string(),
    )
    .expect("zero duration course");
    let mut h = TestHarness::new(course);
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 320.0;
    h.editor.ui.timeline.focused = true;
    h.idle_frame();
    h.idle_frame();
    h.editor.toggle_timeline_playback(0);
    h.idle_frame();
    h.press(Key::C, Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor.ui.last_error.is_none(),
        "pressing C on a 0-duration slide surfaced an error: {:?}",
        h.editor.ui.last_error
    );
}

#[test]
fn hunt0170_e_c_key_on_playing_short_layer_clamps_playhead_and_adds_cue() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "hunt-e-layer-cue",
            "title": "Layer Cue",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 5000,
                    "layers": [{
                        "id": "lyr",
                        "name": "Short Layer",
                        "duration_ms": 2000,
                        "objects": []
                    }],
                    "objects": []
                }]
            }]
        })
        .to_string(),
    )
    .expect("layer cue course");
    let mut h = TestHarness::new(course);
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 320.0;
    h.editor.selection.layer = Some("lyr".to_owned());
    h.idle_frame();
    h.idle_frame();
    h.editor.toggle_timeline_playback(2000);
    assert!(h.editor.timeline_playback.is_playing());
    h.editor.ui.timeline.playhead_ms = 1950;
    let now = h.editor.timeline_mono_ms;
    h.editor.timeline_playback.seek_to(1950, 2000, now);
    h.advance_time(0.2);
    h.idle_frame();
    assert!(
        h.editor.timeline_playback.is_playing(),
        "short layer playback is still running on the 5000 ms slide"
    );
    h.editor.ui.timeline.focused = false;
    h.press(Key::C, Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor.ui.last_error.is_none(),
        "C while playing a short layer surfaced an error: {:?}",
        h.editor.ui.last_error
    );
    let cues: Vec<u32> = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.layer("lyr"))
        .map(|l| l.cue_points.iter().map(|c| c.at_ms).collect())
        .unwrap_or_default();
    assert_eq!(
        cues,
        vec![2000],
        "C adds a cue at the layer end (2000 ms), not past it"
    );
}

#[test]
fn hunt0170_e_cue_numbering_after_delete_and_undo_renumbers_chronologically() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "hunt-e-cues",
            "title": "Cues",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "cue_points": [
                        { "id": "cue-c", "name": "Third", "at_ms": 4000 },
                        { "id": "cue-a", "name": "First", "at_ms": 1000 },
                        { "id": "cue-b", "name": "Second", "at_ms": 2500 }
                    ],
                    "objects": []
                }]
            }]
        })
        .to_string(),
    )
    .expect("cue course");
    let mut h = TestHarness::new(course);
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 320.0;
    h.idle_frame();
    h.idle_frame();

    // Delete cue-b via the engine as the UI's Delete key does.
    h.editor
        .run(
            "slide.remove_cue",
            serde_json::json!({ "slide": "s1", "cue": "cue-b" }),
        )
        .expect("remove cue-b");
    h.idle_frame();
    let remaining: Vec<(String, u32)> = h
        .editor
        .ui
        .timeline
        .cached_slide_cues
        .iter()
        .map(|c| (c.id.clone(), c.at_ms))
        .collect();
    assert_eq!(
        remaining,
        vec![("cue-a".to_owned(), 1000), ("cue-c".to_owned(), 4000)],
        "remaining cached cues are chronological after delete"
    );
    // Undo brings cue-b back in chronological position.
    h.editor.session.undo().expect("undo delete");
    h.idle_frame();
    let restored: Vec<(String, u32)> = h
        .editor
        .ui
        .timeline
        .cached_slide_cues
        .iter()
        .map(|c| (c.id.clone(), c.at_ms))
        .collect();
    assert_eq!(
        restored,
        vec![
            ("cue-a".to_owned(), 1000),
            ("cue-b".to_owned(), 2500),
            ("cue-c".to_owned(), 4000)
        ],
        "cues re-sort chronologically after undo"
    );
}

#[test]
fn hunt0170_e_c_key_blocked_on_first_frame_of_timeline_object_rename_during_playback() {
    let mut h = TestHarness::new(title_course());
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 320.0;
    h.idle_frame();
    h.idle_frame();
    h.editor.toggle_timeline_playback(5000);
    assert!(h.editor.timeline_playback.is_playing());
    let now = h.editor.timeline_mono_ms;
    h.editor.timeline_playback.seek_to(1200, 5000, now);
    h.editor.ui.timeline.playhead_ms = 1200;
    h.idle_frame();

    let row = *h
        .editor
        .ui
        .timeline
        .object_row_rects
        .get("txt1")
        .expect("txt1 timeline row");
    let name_pos = h
        .find_text_in("Body text", row)
        .expect("object name in row");
    h.double_click_at(name_pos);
    assert!(
        h.editor.ui.timeline.object_rename.is_some(),
        "double-click started object rename"
    );
    // No idle frame: the rename TextEdit has not requested focus yet.
    h.editor.ui.timeline.focused = false;
    assert!(
        h.editor.timeline_playback.is_playing(),
        "playback still running"
    );

    let before: Vec<u32> = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("s1")
        .cue_points
        .iter()
        .map(|c| c.at_ms)
        .collect();
    h.frame(vec![
        egui::Event::Key {
            key: Key::C,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        egui::Event::Text("c".into()),
    ]);
    h.type_text("at");
    h.press(Key::Enter, Modifiers::NONE);
    let slide = h.editor.session.course.slide("s1").unwrap();
    assert_eq!(slide.object("txt1").unwrap().0.name, "cat");
    let after: Vec<u32> = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("s1")
        .cue_points
        .iter()
        .map(|c| c.at_ms)
        .collect();
    assert_eq!(
        after, before,
        "the first C typed into the just-opened timeline object rename must not add a cue"
    );
}

#[test]
fn hunt0170_e_snap_guide_not_shown_for_cue_that_clamp_prevented_snapping_to() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "hunt-e-snap-clamp",
            "title": "Snap Clamp",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "cue_points": [
                        { "id": "cue-mid", "name": "Mid", "at_ms": 5000 }
                    ],
                    "objects": [
                        {
                            "id": "txt1",
                            "name": "Long bar",
                            "kind": { "type": "text", "text": "Long" },
                            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 },
                            "timing": { "start_ms": 0, "end_ms": 8000 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("snap clamp course");
    let mut h = TestHarness::new(course);
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 320.0;
    h.idle_frame();
    h.idle_frame();

    let bar = *h
        .editor
        .ui
        .timeline
        .object_bar_rects
        .get("txt1")
        .expect("txt1 bar");
    // The bar spans timing 0..8000 ms, so its width covers 8000 ms of the 10000 ms track.
    let px_per_ms = bar.width() / 8000.0;
    let x_at = |ms: f32| bar.min.x + ms * px_per_ms;
    // Grab the middle of the 8000 ms bar (Move) and drag it right so its start
    // tries to sit on the 5000 ms cue. The start cannot go past duration - length
    // = 2000 ms, so the object clamps to 2000..10000 and never lands on the cue.
    let grab = pos2(x_at(4000.0), bar.center().y);
    h.frame(vec![Event::PointerMoved(grab)]);
    h.frame(vec![Event::PointerButton {
        pos: grab,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    let target = pos2(x_at(9000.0), bar.center().y);
    h.frame(vec![Event::PointerMoved(target)]);
    h.frame(vec![Event::PointerMoved(target)]);
    let drag = h
        .editor
        .ui
        .timeline
        .active_drag
        .as_ref()
        .expect("active drag");
    assert_eq!(drag.op, crate::timeline::TimelineDragOp::Move, "move drag");
    assert_eq!(
        drag.current_start_ms, 2000,
        "object start clamps to 2000 ms (10000 - 8000)"
    );
    assert_eq!(
        h.editor.ui.timeline.active_snap_ms, None,
        "no snap to the 5000 ms cue is active when clamping put the start at 2000 ms"
    );
}

fn image_course(rotation: f32, flip_h: bool, flip_v: bool) -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "hunt-e-crop",
            "title": "Crop Hunt",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "img1",
                        "name": "Photo",
                        "kind": { "type": "image", "src": "photo.png", "alt": "Photo" },
                        "frame": { "x": 100.0, "y": 100.0, "w": 400.0, "h": 300.0 },
                        "rotation": rotation,
                        "flip_h": flip_h,
                        "flip_v": flip_v
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("crop hunt course")
}

fn png_rgba(w: u32, h: u32) -> Vec<u8> {
    let pixels = vec![128u8; (w * h * 4) as usize];
    coursecraft_media::encode_png_rgba(w, h, &pixels).expect("encode png")
}

fn all_texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
            egui::Shape::Vec(parts) => {
                for s in parts {
                    walk(s, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for cs in shapes {
        walk(&cs.shape, &mut out);
    }
    out
}

/// Dimension pill texts like `"400 × 300"`, parsed as `(width, height)`.
fn numeric_pills(shapes: &[egui::epaint::ClippedShape]) -> Vec<(f32, f32)> {
    all_texts(shapes)
        .iter()
        .filter_map(|t| {
            let (w, h) = t.split_once(" × ")?;
            Some((w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?))
        })
        .collect()
}

#[test]
fn hunt0170_e_crop_pill_on_rotated_flipped_and_tiny_picture_is_finite() {
    for (rotation, flip_h, flip_v) in [
        (90.0_f32, true, false),
        (45.0, true, true),
        (0.0, true, true),
    ] {
        let course = image_course(rotation, flip_h, flip_v);
        let mut h = TestHarness::new(course);
        h.editor.set_media(vec![(
            "photo.png".to_owned(),
            Arc::from(png_rgba(400, 300)),
        )]);
        h.editor.selection.slide = "s1".to_owned();
        h.idle_frame();
        h.idle_frame();
        assert!(
            h.editor.start_crop("img1"),
            "crop opens at rotation {rotation}"
        );
        let t = SlideTransform::fit(
            canvas_fit_rect(canvas_rect(h.central_panel_rect())),
            h.editor.session.course.slide_size,
        )
        .expect("transform");
        let center = t.to_screen_pos(pos2(300.0, 250.0));
        h.frame(vec![Event::PointerMoved(center)]);
        h.frame(vec![Event::PointerButton {
            pos: center,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        }]);
        assert!(
            h.editor.ui.crop_drag.is_some(),
            "press inside rotated picture starts a crop drag (rot={rotation})"
        );
        let moved = pos2(center.x + 20.0, center.y + 12.0);
        h.frame(vec![Event::PointerMoved(moved)]);
        let shapes = h.frame_shapes(vec![Event::PointerMoved(moved)]);
        let pills = numeric_pills(&shapes);
        assert!(
            !pills.is_empty(),
            "rotated/flipped crop drag shows a numeric W x H pill, got {:?}",
            all_texts(&shapes)
        );
        assert!(
            pills
                .iter()
                .all(|&(w, hh)| w.is_finite() && hh.is_finite() && w > 0.0 && hh > 0.0),
            "rotated/flipped dimension pill is invalid: {pills:?}"
        );
        assert!(
            pills
                .iter()
                .any(|&(w, hh)| (w - 400.0).abs() < 1.5 && (hh - 300.0).abs() < 1.5),
            "rotated/flipped crop pill shows the 400 x 300 frame, got {pills:?}"
        );
        h.editor.cancel_crop();
    }
}

#[test]
fn hunt0170_e_crop_pill_on_1x1_picture_after_full_handle_drag_is_finite() {
    let course = image_course(0.0, false, false);
    let mut h = TestHarness::new(course);
    h.editor
        .set_media(vec![("photo.png".to_owned(), Arc::from(png_rgba(1, 1)))]);
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.start_crop("img1"), "crop opens for 1x1 picture");
    let frame = h.editor.ui.crop_edit.as_ref().expect("crop").edit.frame;
    let t = SlideTransform::fit(
        canvas_fit_rect(canvas_rect(h.central_panel_rect())),
        h.editor.session.course.slide_size,
    )
    .expect("transform");
    let right_handle = t.to_screen_pos(pos2(frame.max.x, frame.center().y));
    h.frame(vec![Event::PointerMoved(right_handle)]);
    h.frame(vec![Event::PointerButton {
        pos: right_handle,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        h.editor.ui.crop_drag.is_some(),
        "right handle press starts crop drag"
    );
    // Drag far past the left edge (pointer far outside the canvas).
    let far_left = pos2(right_handle.x - 5000.0, right_handle.y);
    h.frame(vec![Event::PointerMoved(far_left)]);
    let shapes = h.frame_shapes(vec![Event::PointerMoved(far_left)]);
    let pills = numeric_pills(&shapes);
    assert!(
        !pills.is_empty(),
        "1x1 crop drag shows a numeric W x H pill, got {:?}",
        all_texts(&shapes)
    );
    assert!(
        pills
            .iter()
            .all(|&(w, hh)| w.is_finite() && hh.is_finite() && w > 0.0 && hh > 0.0),
        "1x1 crop drag pill has invalid dimensions: {pills:?}"
    );
}

#[test]
fn hunt0170_e_numbered_ruler_cue_at_start_and_end_is_not_clipped() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "hunt-e-edge-cues",
            "title": "Edge Cues",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "cue_points": [
                        { "id": "cue-start", "name": "Start", "at_ms": 0 },
                        { "id": "cue-end", "name": "End", "at_ms": 10000 }
                    ],
                    "objects": []
                }]
            }]
        })
        .to_string(),
    )
    .expect("edge cue course");
    let mut h = TestHarness::new(course);
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 320.0;
    h.idle_frame();
    let shapes = h.frame_shapes(Vec::new());
    let rects = h.editor.ui.timeline.slide_cue_rects.clone();
    for (cue_id, number) in [("cue-start", "1"), ("cue-end", "2")] {
        let marker = rects.get(cue_id).copied().expect("cue marker rect");
        let mut found = None;
        fn walk(
            shape: &egui::Shape,
            clip: egui::Rect,
            marker: egui::Rect,
            number: &str,
            found: &mut Option<(egui::Rect, egui::Rect)>,
        ) {
            match shape {
                egui::Shape::Text(t)
                    if t.galley.text() == number
                        && marker.contains(t.visual_bounding_rect().center()) =>
                {
                    *found = Some((clip, t.visual_bounding_rect()));
                }
                egui::Shape::Vec(parts) => {
                    for s in parts {
                        walk(s, clip, marker, number, found);
                    }
                }
                _ => {}
            }
        }
        for cs in &shapes {
            walk(&cs.shape, cs.clip_rect, marker, number, &mut found);
        }
        let (clip, text_rect) = found.unwrap_or_else(|| {
            panic!("cue {cue_id} number {number} was not painted in marker {marker:?}")
        });
        assert!(
            clip.contains_rect(text_rect),
            "cue {cue_id} number {number} is clipped by the ruler clip: marker {marker:?}, text {text_rect:?}, clip {clip:?}"
        );
    }
}

#[test]
fn publish_keeps_draft_across_status_change() {
    let mut h = TestHarness::new_with_size(title_course(), (1280.0, 1200.0));
    open_publish(&mut h);
    replace_title(&mut h, "Draft");
    h.press(Key::Enter, Modifiers::NONE);
    h.editor
        .run(
            "course.set_publish_settings",
            serde_json::json!({"lms_status": "passed_failed"}),
        )
        .unwrap();
    h.idle_frame();
    let publish = h.find_text_last("Publish").unwrap();
    let _ = click_for_requests(&mut h, publish);
    assert_eq!(h.editor.session.course.title, "Draft");
}

#[test]
fn disabled_publish_is_localized() {
    let mut h = TestHarness::new_with_size(title_course(), (1280.0, 1200.0));
    h.editor.set_language("pseudo");
    h.editor.open_publish_dialog();
    h.editor.set_publish_available(false);
    h.idle_frame();
    h.idle_frame();
    let button = h
        .last_widgets
        .iter()
        .find(|w| w.disabled && w.label.as_deref() == Some("⟦Publish⟧"))
        .unwrap();
    let pos = button.bounds.center();
    assert_eq!(
        h.probe_tooltip(pos).as_deref(),
        Some("⟦Player bundle is not available in this build⟧")
    );
}
