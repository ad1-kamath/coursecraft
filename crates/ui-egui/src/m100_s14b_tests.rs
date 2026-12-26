//! M100 s14b: Check Course off-slide notes, per-object jumps and canvas scroll.

use crate::EditorRequest;
use crate::status::CheckTab;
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
    let audit_label = format!("note [2.4.3] — {message}");

    // Problems and Accessibility each show the note once, with one jump button per object.
    // Every button switches slide/layer, selects the object, sets scroll_to_object, and the
    // next frames bring it into the canvas.
    for (tab, note) in [
        (CheckTab::Problems, &validation_label),
        (CheckTab::Accessibility, &audit_label),
    ] {
        h.editor.ui.check_tab = tab;
        h.idle_frame();
        h.idle_frame();
        assert_eq!(h.find_texts(note).len(), 1, "{tab:?} shows the note once");
        let dialog_clip = h
            .find_texts_clipped(note)
            .first()
            .map(|(_, clip)| *clip)
            .expect("Check Course note clip rect");
        for (label, object_id, layer_id) in [
            ("Base Draft", "base_off", None),
            ("Layer Draft", "layer_off", Some("layer1")),
        ] {
            // The timeline also draws object names, outside the dialog's clip.
            let positions: Vec<Pos2> = h
                .find_texts_clipped(label)
                .into_iter()
                .filter(|(_, clip)| *clip == dialog_clip)
                .map(|(pos, _)| pos)
                .collect();
            assert_eq!(positions.len(), 1, "{tab:?}: one {label} jump button");
            h.editor.selection.slide = "s1".to_owned();
            h.editor.selection.layer = None;
            h.editor.selection.object = None;
            h.click_at(positions[0]);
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

    // The jump buttons for `label` in the open category, without the timeline's names.
    let dialog_buttons = |h: &mut TestHarness, label: &str| -> Vec<Pos2> {
        let note = h
            .find_text_containing("15 objects are off the slide")
            .expect("off-slide note in Check Course");
        h.find_texts(label)
            .into_iter()
            .filter(|p| (p.x - note.x).abs() < 300.0 && p.y > note.y - 20.0)
            .collect()
    };
    let show = |h: &mut TestHarness, tab: CheckTab| {
        h.editor.ui.check_tab = tab;
        h.idle_frame();
        h.idle_frame();
        // Egui debug builds paint an ID clash warning if two ScrollAreas share an ID.
        assert!(
            h.find_text_containing("ID clash").is_none()
                && h.find_text_containing("same id").is_none(),
            "{tab:?}: jump-button scroll areas must not collide in egui IDs"
        );
    };

    show(&mut h, CheckTab::Accessibility);
    let audit_before = dialog_buttons(&mut h, "Off-slide Draft Item 01");
    assert_eq!(audit_before.len(), 1, "one button in Accessibility");
    show(&mut h, CheckTab::Problems);
    let problem_before = dialog_buttons(&mut h, "Off-slide Draft Item 01");
    assert_eq!(problem_before.len(), 1, "one button in Problems");

    // Scrolling the list in Problems moves that list only.
    h.scroll_over(problem_before[0], -40.0);
    let problem_after = dialog_buttons(&mut h, "Off-slide Draft Item 01");
    assert!(
        !problem_after
            .iter()
            .any(|p| (p.y - problem_before[0].y).abs() < 0.5),
        "the Problems list scrolled: {problem_before:?} -> {problem_after:?}"
    );
    let fifth = dialog_buttons(&mut h, "Off-slide Draft Item 05");
    assert_eq!(fifth.len(), 1, "item 05 is in view after scrolling");
    h.editor.selection.object = None;
    h.click_at(fifth[0]);
    assert_eq!(h.editor.selection.slide, "s1");
    assert_eq!(h.editor.selection.object.as_deref(), Some("off_05"));

    show(&mut h, CheckTab::Accessibility);
    let audit_after = dialog_buttons(&mut h, "Off-slide Draft Item 01");
    assert_eq!(audit_after.len(), 1);
    assert!(
        (audit_after[0].y - audit_before[0].y).abs() < 0.5,
        "the Accessibility list stayed where it was: {audit_before:?} -> {audit_after:?}"
    );
    h.editor.selection.object = None;
    h.click_at(audit_after[0]);
    assert_eq!(h.editor.selection.slide, "s1");
    assert_eq!(h.editor.selection.object.as_deref(), Some("off_01"));
}
