//! M102 s5: live crop `W × H` pixel readout while dragging crop handles, and
//! an editable course title in the Publish dialog.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::canvas::{clamp_dimension_pill_origin, draw_dimension_pill};
use crate::test_harness::TestHarness;
use crate::{EditorRequest, canvas_fit_rect, canvas_rect};
use coursecraft_course::Course;
use coursecraft_render::SlideTransform;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, pos2, vec2};
use std::sync::Arc;

fn title_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m102-s5",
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
    .expect("s5 title course")
}

fn image_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m102-s5-crop",
            "title": "Crop Readout",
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
                            "id": "img1",
                            "name": "Photo",
                            "kind": { "type": "image", "src": "photo.png", "alt": "Photo" },
                            "frame": { "x": 100.0, "y": 100.0, "w": 400.0, "h": 300.0 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("s5 crop course")
}

fn png_400x300() -> Vec<u8> {
    let mut pixels = vec![0u8; 400 * 300 * 4];
    for (i, px) in pixels.chunks_mut(4).enumerate() {
        px[0] = (i % 251) as u8;
        px[1] = 128;
        px[2] = 200;
        px[3] = 255;
    }
    coursecraft_media::encode_png_rgba(400, 300, &pixels).expect("encode 400x300 png")
}

fn slide_transform(h: &TestHarness) -> SlideTransform {
    SlideTransform::fit(
        canvas_fit_rect(canvas_rect(h.central_panel_rect())),
        h.editor.session.course.slide_size,
    )
    .expect("slide transform")
}

fn texts_in(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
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
fn dimension_pills(shapes: &[egui::epaint::ClippedShape]) -> Vec<(f32, f32)> {
    texts_in(shapes)
        .iter()
        .filter_map(|t| {
            let (w, h) = t.split_once(" × ")?;
            Some((w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?))
        })
        .collect()
}

fn click_for_requests(harness: &mut TestHarness, pos: Pos2) -> Vec<EditorRequest> {
    harness.frame(vec![Event::PointerMoved(pos)]);
    harness.frame(vec![Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    }]);
    harness.frame(vec![Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Default::default(),
    }])
}

fn open_publish(harness: &mut TestHarness) {
    harness.editor.set_publish_available(true);
    harness.editor.open_publish_dialog();
    harness.idle_frame();
    harness.idle_frame();
}

/// Focus the Publish dialog's Title field and replace its contents with `text`.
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

#[test]
fn m102_s5_crop_drag_paints_live_pixel_dimensions_and_hides_when_idle() {
    let mut h = TestHarness::new(image_course());
    h.editor
        .set_media(vec![("photo.png".to_owned(), Arc::from(png_400x300()))]);
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor.loaded_image_size("photo.png"),
        Some((400.0, 300.0))
    );

    assert!(h.editor.start_crop("img1"), "crop mode opens");
    let frame = h
        .editor
        .ui
        .crop_edit
        .as_ref()
        .expect("crop session")
        .edit
        .frame;
    assert!(
        (frame.width() - 400.0).abs() < 0.5 && (frame.height() - 300.0).abs() < 0.5,
        "kept frame starts at 400x300, got {frame:?}"
    );
    assert!(h.editor.ui.crop_drag.is_none(), "idle before dragging");

    // Idle: no dimension pill is painted.
    let idle_shapes = h.frame_shapes(Vec::new());
    assert!(
        dimension_pills(&idle_shapes).is_empty(),
        "no W x H pill while idle, got {:?}",
        dimension_pills(&idle_shapes)
    );
    assert!(
        !texts_in(&idle_shapes).iter().any(|t| t == "400 × 300"),
        "idle frame must not paint the 400 x 300 pill"
    );

    // Drag the right crop handle inward by 100 slide pixels.
    let t = slide_transform(&h);
    let right_handle = t.to_screen_pos(pos2(frame.max.x, frame.center().y));
    let target_slide = pos2(frame.max.x - 100.0, frame.center().y);
    let target = t.to_screen_pos(target_slide);

    h.frame(vec![Event::PointerMoved(right_handle)]);
    h.frame(vec![Event::PointerButton {
        pos: right_handle,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        h.editor.ui.crop_drag.is_some(),
        "pressing the right handle starts a crop drag"
    );

    let drag_shapes = h.frame_shapes(vec![Event::PointerMoved(target)]);
    assert!(
        h.editor.ui.crop_drag.is_some(),
        "still dragging before release"
    );
    let pills = dimension_pills(&drag_shapes);
    assert!(
        pills
            .iter()
            .any(|&(w, hh)| w < 380.0 && (hh - 300.0).abs() < 0.5),
        "live pill shows a shrunk W x 300 while dragging, got {pills:?} \
         remaining frame {:?}",
        h.editor.ui.crop_edit.as_ref().map(|s| s.edit.frame.width())
    );

    // Release: the pill disappears.
    let release_shapes = h.frame_shapes(vec![Event::PointerButton {
        pos: target,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        h.editor.ui.crop_drag.is_none(),
        "release ends the crop drag"
    );
    assert!(
        dimension_pills(&release_shapes).is_empty(),
        "pill disappears on release, got {:?}",
        dimension_pills(&release_shapes)
    );
}

#[test]
fn m102_s5_publish_dialog_edits_course_title_in_one_undo_and_commits_on_publish() {
    let mut h = TestHarness::new_with_size(title_course(), (1280.0, 1200.0));
    h.editor.selection.slide = "s1".to_owned();
    open_publish(&mut h);

    replace_title(&mut h, "Short Publish Title");
    assert_eq!(
        h.editor.session.course.title, "Original Title",
        "typing alone does not commit the title"
    );
    assert_eq!(h.editor.ui.publish.title_buf, "Short Publish Title");

    let undo_before = h.editor.session.undo_len();
    let publish_btn = h.find_text_last("Publish").expect("Publish button");
    // Click Publish directly, without blurring the field first.
    let requests = click_for_requests(&mut h, publish_btn);

    assert_eq!(
        h.editor.session.course.title, "Short Publish Title",
        "publishing commits the edited title"
    );
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::Publish { .. })),
        "EditorRequest::Publish was emitted, got {requests:?}"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before + 1,
        "the title update is exactly one undo step"
    );

    h.editor.session.undo().expect("undo the title update");
    assert_eq!(
        h.editor.session.course.title, "Original Title",
        "one undo restores the original title"
    );
}

#[test]
fn m102_s5_publish_dialog_rejects_empty_title_and_accepts_character_by_character_typing() {
    let mut h = TestHarness::new_with_size(title_course(), (1280.0, 1200.0));
    h.editor.selection.slide = "s1".to_owned();
    open_publish(&mut h);

    // Clear the title to whitespace and try to publish: blocked, title unchanged.
    replace_title(&mut h, "   ");
    let undo_before = h.editor.session.undo_len();
    let publish_btn = h.find_text_last("Publish").expect("Publish button");
    let requests = click_for_requests(&mut h, publish_btn);
    h.idle_frame();

    assert_eq!(
        h.editor.session.course.title, "Original Title",
        "an empty title is not committed"
    );
    assert!(
        h.editor.ui.publish.title_error.is_some(),
        "an inline error is shown for an empty title"
    );
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r, EditorRequest::Publish { .. })),
        "no Publish request is emitted for an empty title, got {requests:?}"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before,
        "rejecting an empty title adds no undo step"
    );

    // Focus the field again and type "Module 1" one character per frame.
    let label_pos = h.find_text_last("Title").expect("Title label");
    let field_pos = pos2(label_pos.x + 160.0, label_pos.y);
    h.click_at(field_pos);
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    for ch in "Module 1".chars() {
        h.type_text(&ch.to_string());
    }
    h.idle_frame();
    assert_eq!(h.editor.ui.publish.title_buf, "Module 1");

    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();

    assert_eq!(
        h.editor.session.course.title, "Original Title",
        "Enter accepts the draft without saving"
    );
    assert!(
        h.editor.ui.publish.title_error.is_none(),
        "the error clears once a valid title is accepted"
    );
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let publish = h.find_text_last("Publish").unwrap();
    let _ = click_for_requests(&mut h, publish);
    assert_eq!(h.editor.session.course.title, "Module 1");
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
}

#[test]
fn m102_s5_publish_dialog_escape_reverts_title_without_closing_dialog() {
    let mut h = TestHarness::new_with_size(title_course(), (1280.0, 1200.0));
    h.editor.selection.slide = "s1".to_owned();
    open_publish(&mut h);

    let undo_before = h.editor.session.undo_len();
    replace_title(&mut h, "Accidental Draft");
    assert_eq!(h.editor.ui.publish.title_buf, "Accidental Draft");

    // Escape while editing reverts the buffer and keeps the dialog open.
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    assert!(
        h.editor.ui.publish.open,
        "Escape while editing Title must not close the Publish dialog"
    );
    assert_eq!(
        h.editor.session.course.title, "Original Title",
        "Escape must not commit the drafted title"
    );
    assert_eq!(
        h.editor.ui.publish.title_buf, "Original Title",
        "Escape reverts the title buffer to the committed course title"
    );
    assert!(
        h.editor.ui.publish.title_error.is_none(),
        "title_error stays clear after Escape"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before,
        "Escape adds no undo entry"
    );

    // Trigger an inline empty-title error, then refocus the field and press Escape.
    replace_title(&mut h, "   ");
    let label_pos = h.find_text_last("Title").expect("Title label");
    h.click_at(label_pos);
    h.idle_frame();
    assert!(
        h.editor.ui.publish.title_error.is_some(),
        "blurring a blank title sets title_error"
    );

    let field_pos = pos2(label_pos.x + 160.0, label_pos.y);
    h.click_at(field_pos);
    h.idle_frame();
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();

    assert!(
        h.editor.ui.publish.open,
        "Escape after refocusing an errored Title field keeps the dialog open"
    );
    assert_eq!(h.editor.session.course.title, "Original Title");
    assert_eq!(
        h.editor.ui.publish.title_buf, "Original Title",
        "Escape reverts the blank buffer back to the course title"
    );
    assert!(
        h.editor.ui.publish.title_error.is_none(),
        "Escape clears the inline title_error"
    );

    // Pressing Escape again while the Title field is unfocused closes the dialog.
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(
        !h.editor.ui.publish.open,
        "Escape while unfocused still closes the Publish dialog"
    );
}

#[test]
fn m102_s5_dimension_pill_clamp_never_panics_on_tight_or_non_finite_clip() {
    // Classic f32 rounding case where clip.width() >= size.x is true,
    // yet clip.max.x - size.x < clip.min.x would panic in f32::clamp.
    let tight_clip = Rect::from_min_max(pos2(0.1, 0.1), pos2(100.1, 100.1));
    let size = vec2(100.0, 100.0);
    assert!(tight_clip.width() >= size.x);
    assert!(tight_clip.max.x - size.x < tight_clip.min.x);

    let anchor = Rect::from_min_max(pos2(10.0, 10.0), pos2(120.0, 120.0));
    let pos = clamp_dimension_pill_origin(anchor, size, tight_clip)
        .expect("tight clip returns a finite origin without panicking");
    assert!(pos.x.is_finite() && pos.y.is_finite());

    // Non-finite clip bounds (Rect::EVERYTHING) must skip clamping without panicking.
    let everything_pos = clamp_dimension_pill_origin(anchor, size, Rect::EVERYTHING)
        .expect("Rect::EVERYTHING returns a finite origin");
    assert!(everything_pos.x.is_finite() && everything_pos.y.is_finite());

    // Non-finite size or anchor must return None cleanly.
    assert!(clamp_dimension_pill_origin(anchor, vec2(f32::INFINITY, 12.0), tight_clip).is_none());
    assert!(clamp_dimension_pill_origin(Rect::NAN, size, tight_clip).is_none());

    // Non-finite dimensions passed to draw_dimension_pill must paint nothing and not panic.
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let painter = ui.painter();
        draw_dimension_pill(painter, ui, anchor, f32::INFINITY, 300.0);
        draw_dimension_pill(painter, ui, anchor, 400.0, f32::NAN);
    });
    out.textures_delta.clear();
    assert!(
        texts_in(&out.shapes).is_empty(),
        "non-finite dimensions must not paint a dimension pill"
    );
}
