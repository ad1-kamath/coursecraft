//! M100 s14b: Check Course off-slide notes, per-object jumps and canvas scroll.

use crate::EditorRequest;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::Pos2;
use serde_json::json;

fn off_slide_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "m100-s14b-ui",
            "title": "Off-slide notes UI",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "background": "#FFFFFF",
                    "objects": [
                        {
                            "id": "base_off",
                            "name": "Base Draft",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
                            "frame": { "x": -900, "y": 100, "w": 100, "h": 100 }
                        },
                        {
                            "id": "inside",
                            "name": "Inside",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
                            "frame": { "x": 100, "y": 100, "w": 100, "h": 80 }
                        }
                    ],
                    "layers": [{
                        "id": "layer1",
                        "name": "Layer 1",
                        "objects": [{
                            "id": "layer_off",
                            "name": "Layer Draft",
                            "kind": { "type": "shape", "shape": "rectangle", "fill": "#00AA00" },
                            "frame": { "x": 2200, "y": 100, "w": 100, "h": 100 }
                        }]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid off-slide course")
}

fn object_screen_center(h: &TestHarness, slide_id: &str, object_id: &str) -> Pos2 {
    let slide_rect = h.editor.ui.last_slide_rect.expect("slide rect");
    let size = h.editor.session.course.slide_size;
    let frame = h
        .editor
        .session
        .course
        .slide(slide_id)
        .and_then(|slide| slide.object(object_id))
        .expect("object")
        .0
        .frame;
    let scale_x = slide_rect.width() / size.w as f32;
    let scale_y = slide_rect.height() / size.h as f32;
    Pos2::new(
        slide_rect.min.x + (frame.x + frame.w * 0.5) * scale_x,
        slide_rect.min.y + (frame.y + frame.h * 0.5) * scale_y,
    )
}

fn settle_frames(h: &mut TestHarness) {
    for _ in 0..80 {
        h.idle_frame();
    }
}

#[test]
fn m100_s14b_check_course_shows_one_note_with_jump_buttons_and_scrolls_to_each_object() {
    let mut h = TestHarness::new(off_slide_course());
    h.editor.selection.slide = "s1".to_owned();
    h.editor.refresh_validate_only();
    assert_eq!(h.editor.ui.validation_errors, 0);
    let warning_count = h
        .editor
        .ui
        .validation_issues
        .iter()
        .filter(|issue| issue.severity == "warning")
        .count();
    assert_eq!(
        h.editor.ui.validation_warnings, warning_count,
        "notes must not increment validation_warnings"
    );
    let notes: Vec<_> = h
        .editor
        .ui
        .validation_issues
        .iter()
        .filter(|issue| issue.severity == "note")
        .collect();
    assert_eq!(notes.len(), 1, "one validation note: {notes:#?}");
    assert!(notes[0].message.contains("2 objects are off the slide"));
    assert_eq!(notes[0].objects, vec!["base_off", "layer_off"]);

    h.editor.ui.show_validation_window = true;
    h.idle_frame();
    h.idle_frame();

    let course = &h.editor.session.course;
    let message = "2 objects are off the slide and can still be read by screen readers, reached by keyboard, or play sound: \"Base Draft\", \"Layer Draft\".";
    let validation_label = format!(
        "{} — {message}",
        crate::status::format_issue_path(course, "/scenes/0/slides/0")
    );
    assert!(
        h.find_text(&validation_label).is_some(),
        "validation section shows the once-per-slide note"
    );
    let audit_label = format!("note [2.4.3] — {message}");
    assert!(
        h.find_text(&audit_label).is_some(),
        "accessibility section shows the once-per-slide note"
    );

    let dialog_clip = h
        .find_texts_clipped(&validation_label)
        .first()
        .map(|(_, clip)| *clip)
        .expect("Check Course note clip rect");
    let jump_positions = |h: &mut TestHarness, label: &str| -> Vec<Pos2> {
        h.find_texts_clipped(label)
            .into_iter()
            .filter(|(_, clip)| *clip == dialog_clip)
            .map(|(pos, _)| pos)
            .collect()
    };

    // Each section renders one jump button per object (two occurrences each
    // inside the Check Course window; the timeline also draws object names).
    assert_eq!(
        jump_positions(&mut h, "Base Draft").len(),
        2,
        "validation and accessibility each have a Base Draft jump button"
    );
    assert_eq!(
        jump_positions(&mut h, "Layer Draft").len(),
        2,
        "validation and accessibility each have a Layer Draft jump button"
    );

    // Click every jump button: each switches slide/layer, selects the object,
    // sets scroll_to_object, and the next frames bring it into the canvas.
    for (label, object_id, layer_id, audit_index) in [
        ("Base Draft", "base_off", None, 0usize),
        ("Layer Draft", "layer_off", Some("layer1"), 0usize),
        ("Base Draft", "base_off", None, 1usize),
        ("Layer Draft", "layer_off", Some("layer1"), 1usize),
    ] {
        let positions = jump_positions(&mut h, label);
        assert_eq!(positions.len(), 2, "{label} jump buttons");
        h.editor.selection.slide = "s1".to_owned();
        h.editor.selection.layer = None;
        h.editor.selection.object = None;
        h.click_at(positions[audit_index]);
        assert_eq!(h.editor.selection.slide, "s1");
        assert_eq!(h.editor.selection.layer.as_deref(), layer_id);
        assert_eq!(h.editor.selection.object.as_deref(), Some(object_id));
        settle_frames(&mut h);
        let centre = object_screen_center(&h, "s1", object_id);
        let canvas = h.editor.ui.last_canvas_rect.expect("canvas rect");
        assert!(
            canvas.contains(centre),
            "{object_id} scrolled into the visible canvas: {centre:?} in {canvas:?}"
        );
    }

    // Closing Check Course and opening Publish: the note never blocks publishing.
    h.editor.ui.show_validation_window = false;
    h.idle_frame();
    assert_eq!(h.editor.ui.validation_errors, 0);
    h.editor.set_publish_available(true);
    h.editor.open_publish_dialog();
    h.idle_frame();
    assert!(
        h.find_text_containing("problem(s) to fix before publishing")
            .is_none(),
        "off-slide notes must not block the Publish dialog"
    );
    let publish_btn = h.find_text_last("Publish").expect("Publish button");
    let requests = h.click_at_requests(publish_btn);
    assert!(
        requests
            .iter()
            .any(|request| matches!(request, EditorRequest::Publish { .. })),
        "Publish button stays enabled with off-slide notes: {requests:?}"
    );
}

#[test]
fn m100_s14b_check_course_many_off_slide_objects_scroll_areas_have_unique_ids() {
    let mut objects = vec![json!({
        "id": "inside",
        "name": "Inside",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
        "frame": { "x": 100, "y": 100, "w": 100, "h": 80 }
    })];
    for idx in 1..=15 {
        objects.push(json!({
            "id": format!("off_{idx:02}"),
            "name": format!("Off-slide Draft Item {idx:02}"),
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#EF4444" },
            "frame": { "x": -900 - idx * 120, "y": 100, "w": 100, "h": 100 }
        }));
    }
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "m100-s14b-many",
            "title": "Many off-slide objects",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene 1",
                "slides": [{
                    "id": "s1",
                    "title": "Slide 1",
                    "background": "#FFFFFF",
                    "objects": objects
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course with 15 off-slide objects");

    let mut h = TestHarness::new(course);
    h.editor.selection.slide = "s1".to_owned();
    h.editor.refresh_validate_only();
    h.editor.ui.show_validation_window = true;
    h.idle_frame();
    h.idle_frame();

    // Egui debug builds paint an ID clash warning if two ScrollAreas share an ID.
    assert!(
        h.find_text_containing("ID clash").is_none() && h.find_text_containing("same id").is_none(),
        "Validation and Accessibility jump-button scroll areas must not collide in egui IDs"
    );

    // Find the two jump buttons for "Off-slide Draft Item 01" inside the Check Course window
    // (one in Validation, one in Accessibility), excluding the timeline by matching the
    // dialog's x range.
    let note_pos = h
        .find_text_containing("15 objects are off the slide")
        .expect("off-slide note in Check Course");
    let dialog_buttons = |h: &mut TestHarness, label: &str| -> Vec<Pos2> {
        let mut pts: Vec<Pos2> = h
            .find_texts(label)
            .into_iter()
            .filter(|p| (p.x - note_pos.x).abs() < 300.0 && p.y > note_pos.y - 20.0)
            .collect();
        pts.sort_by(|a, b| a.y.total_cmp(&b.y));
        pts
    };

    let before = dialog_buttons(&mut h, "Off-slide Draft Item 01");
    assert_eq!(
        before.len(),
        2,
        "both Validation and Accessibility render Off-slide Draft Item 01 jump buttons: {before:?}"
    );
    let val_btn_before = before[0];
    let audit_btn_before = before[1];
    assert!(
        audit_btn_before.y > val_btn_before.y + 20.0,
        "Accessibility scroll area lies below Validation scroll area: {before:?}"
    );

    // Scroll only the Validation jump-button ScrollArea down via mouse wheel.
    // If both ScrollAreas shared an ID, the Accessibility ScrollArea would move in lockstep.
    h.scroll_over(val_btn_before, -40.0);

    let after = dialog_buttons(&mut h, "Off-slide Draft Item 01");
    assert!(
        after.iter().any(|p| (p.y - audit_btn_before.y).abs() < 0.5),
        "Accessibility scroll area must stay unmoved when Validation scroll area scrolls: before={before:?}, after={after:?}"
    );
    assert!(
        !after.iter().any(|p| (p.y - val_btn_before.y).abs() < 0.5),
        "Validation scroll area should have scrolled away from its initial y: before={before:?}, after={after:?}"
    );

    // Click a jump button in the Accessibility section (unscrolled Off-slide Draft Item 01)
    // and one visible in the Validation section (Off-slide Draft Item 05).
    h.editor.selection.object = None;
    h.click_at(audit_btn_before);
    assert_eq!(h.editor.selection.slide, "s1");
    assert_eq!(h.editor.selection.object.as_deref(), Some("off_01"));

    let val_fifth = dialog_buttons(&mut h, "Off-slide Draft Item 05")
        .into_iter()
        .find(|p| p.y < audit_btn_before.y)
        .expect("visible Off-slide Draft Item 05 button in Validation scroll area");
    h.editor.selection.object = None;
    h.click_at(val_fifth);
    assert_eq!(h.editor.selection.slide, "s1");
    assert_eq!(h.editor.selection.object.as_deref(), Some("off_05"));
}
