//! Headless UI tests for M90c status bar preview buttons and dialogs.

use crate::test_harness::TestHarness;
use crate::{EditorRequest, STATUS_BAR_HEIGHT};
use coursecraft_course::Course;
use coursecraft_render::ThemeMode;
use egui::{Rect, pos2};

const SHOWCASE: &str = include_str!("../../../examples/showcase/course.json");

fn multi_slide_course() -> Course {
    let json = r#"{
        "schema_version": 1,
        "id": "m90c-status-test",
        "title": "Status Test",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [
            {
                "id": "sc-1",
                "title": "Main",
                "slides": [
                    { "id": "s-1", "title": "Slide 1", "objects": [], "triggers": [] },
                    { "id": "s-2", "title": "Slide 2", "objects": [], "triggers": [] }
                ]
            }
        ],
        "banks": [
            {
                "id": "bank-1",
                "title": "Bank 1",
                "slides": [
                    { "id": "bs-1", "title": "Bank Q1", "objects": [], "triggers": [] }
                ]
            }
        ],
        "masters": [
            {
                "id": "m-1",
                "title": "Master",
                "objects": []
            }
        ]
    }"#;
    Course::from_json(json).expect("valid course")
}

fn status_bar_rect(size: (f32, f32)) -> Rect {
    Rect::from_min_max(
        pos2(0.0, size.1 - STATUS_BAR_HEIGHT - 2.0),
        pos2(size.0, size.1),
    )
}

#[test]
fn m90c_s4_status_bar_preview_slide_opens_single_slide_preview() {
    let size = (1440.0, 900.0);
    let mut h = TestHarness::new_with_size(multi_slide_course(), size);
    h.editor.selection.slide = "s-2".to_owned();
    h.idle_frame();

    let pos = h
        .find_text_in("Preview slide", status_bar_rect(size))
        .expect("Preview slide button in status bar");
    let reqs = h.click_at_requests(pos);

    let preview = h
        .editor
        .preview
        .as_ref()
        .expect("preview window should open");
    assert!(
        preview.is_partial_preview(),
        "Preview slide should open a single-slide partial preview"
    );
    assert!(
        reqs.iter()
            .any(|r| matches!(r, EditorRequest::Preview { slide } if slide == "s-2")),
        "expected EditorRequest::Preview for s-2, got {reqs:?}"
    );
}

#[test]
fn m90c_s4_status_bar_preview_course_opens_full_course_preview() {
    let size = (1440.0, 900.0);
    let mut h = TestHarness::new_with_size(multi_slide_course(), size);
    h.editor.selection.slide = "s-2".to_owned();
    h.idle_frame();

    let pos = h
        .find_text_in("Preview course", status_bar_rect(size))
        .expect("Preview course button in status bar");
    let reqs = h.click_at_requests(pos);

    let preview = h
        .editor
        .preview
        .as_ref()
        .expect("preview window should open");
    assert!(
        !preview.is_partial_preview(),
        "Preview course should open a full-course preview"
    );
    assert!(
        reqs.iter()
            .any(|r| matches!(r, EditorRequest::Preview { slide } if slide.is_empty())),
        "expected EditorRequest::Preview with empty slide id, got {reqs:?}"
    );
}

#[test]
fn m90c_s4_status_bar_preview_buttons_disabled_in_master_view_and_bank_slide() {
    let size = (1440.0, 900.0);
    let mut h = TestHarness::new_with_size(multi_slide_course(), size);
    let bar = status_bar_rect(size);

    // Master view: both Preview slide and Preview course are disabled.
    h.editor.ui.master_view = true;
    h.idle_frame();

    let slide_pos = h
        .find_text_in("Preview slide", bar)
        .expect("Preview slide in master view");
    let course_pos = h
        .find_text_in("Preview course", bar)
        .expect("Preview course in master view");

    let slide_tip = h.probe_tooltip(slide_pos).unwrap_or_default();
    assert!(
        slide_tip.contains("slide masters"),
        "expected master disabled tooltip for Preview slide, got {slide_tip:?}"
    );
    let course_tip = h.probe_tooltip(course_pos).unwrap_or_default();
    assert!(
        course_tip.contains("slide masters"),
        "expected master disabled tooltip for Preview course, got {course_tip:?}"
    );

    h.click_at(slide_pos);
    assert!(
        h.editor.preview.is_none(),
        "Preview slide should not open in master view"
    );
    h.click_at(course_pos);
    assert!(
        h.editor.preview.is_none(),
        "Preview course should not open in master view"
    );

    // Question bank slide: Preview slide is disabled, Preview course is enabled.
    let mut h = TestHarness::new_with_size(multi_slide_course(), size);
    h.editor.selection.slide = "bs-1".to_owned();
    h.idle_frame();

    let slide_pos = h
        .find_text_in("Preview slide", bar)
        .expect("Preview slide on bank slide");
    let course_pos = h
        .find_text_in("Preview course", bar)
        .expect("Preview course on bank slide");

    let bank_tip = h.probe_tooltip(slide_pos).unwrap_or_default();
    assert!(
        bank_tip.contains("Question bank"),
        "expected bank disabled tooltip for Preview slide, got {bank_tip:?}"
    );

    h.click_at(slide_pos);
    assert!(
        h.editor.preview.is_none(),
        "Preview slide should not open on a question bank slide"
    );

    h.click_at(course_pos);
    let preview = h
        .editor
        .preview
        .as_ref()
        .expect("Preview course should still open on a question bank slide");
    assert!(!preview.is_partial_preview());
}

#[test]
fn m90c_s4_status_bar_preview_buttons_clean_at_1024x600() {
    let showcase = Course::from_json(SHOWCASE).expect("valid showcase course");
    for size in [(1024.0, 600.0), (1440.0, 900.0)] {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let mut h = TestHarness::new_with_theme(showcase.clone(), size, mode);
            let report = h.layout_report(4);
            let bar = status_bar_rect(size);
            assert!(
                h.find_text_in("Preview slide", bar).is_some(),
                "Preview slide missing in status bar at {size:?} {mode:?}"
            );
            assert!(
                h.find_text_in("Preview course", bar).is_some(),
                "Preview course missing in status bar at {size:?} {mode:?}"
            );
            assert!(
                report.findings.is_empty(),
                "layout findings at {size:?} {mode:?}:\n{}",
                report.findings.join("\n")
            );
        }
    }
}
