//! Headless UI tests for M90c status bar preview buttons and dialogs.

use crate::test_harness::TestHarness;
use crate::{EditorRequest, STATUS_BAR_HEIGHT};
use coursecraft_course::Course;
use coursecraft_render::ThemeMode;
use egui::{Id, Rect, pos2};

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

fn named_dialog_rect(h: &mut TestHarness, title: &str) -> Rect {
    let id = Id::unique(("coursecraft_dialog", title));
    h.ctx
        .memory(|m| m.area_rect(id))
        .unwrap_or_else(|| panic!("dialog '{title}' area_rect missing"))
}

#[test]
fn m90c_s5_slide_size_dialog_never_collapses_across_20_frames_at_1024x600() {
    let size = (1024.0, 600.0);
    let mut h = TestHarness::new_with_size(multi_slide_course(), size);
    h.idle_frame();

    let pill = h
        .find_text_in("1280 × 720 px", status_bar_rect(size))
        .expect("slide size pill in status bar");
    h.click_at(pill);
    for _ in 0..3 {
        h.idle_frame();
    }

    let rect_f3 = named_dialog_rect(&mut h, "Slide size");
    let cancel_f3 = h
        .find_text_in("Cancel", rect_f3)
        .expect("Cancel button at frame 3");
    let apply_f3 = h
        .find_text_in("Apply", rect_f3)
        .expect("Apply button at frame 3");

    for _ in 0..17 {
        h.idle_frame();
    }

    let rect_f20 = named_dialog_rect(&mut h, "Slide size");
    let cancel_f20 = h
        .find_text_in("Cancel", rect_f20)
        .expect("Cancel button at frame 20");
    let apply_f20 = h
        .find_text_in("Apply", rect_f20)
        .expect("Apply button at frame 20");

    assert!(
        (rect_f20.height() - rect_f3.height()).abs() <= 2.0,
        "Slide size dialog height drifted: frame 3 = {:?}, frame 20 = {:?}",
        rect_f3,
        rect_f20
    );
    assert!(
        rect_f20.height() >= 320.0,
        "Slide size dialog collapsed: {rect_f20:?}"
    );
    assert!(
        (cancel_f20.y - cancel_f3.y).abs() <= 2.0 && (apply_f20.y - apply_f3.y).abs() <= 2.0,
        "Cancel/Apply drifted vertically: cancel {cancel_f3:?}->{cancel_f20:?}, apply {apply_f3:?}->{apply_f20:?}"
    );
    assert!(
        rect_f20.max.y - cancel_f20.y <= 60.0 && rect_f20.max.y - apply_f20.y <= 60.0,
        "Cancel/Apply should sit near bottom of {rect_f20:?}: cancel={cancel_f20:?}, apply={apply_f20:?}"
    );
    assert!(
        h.find_text_in("Preset", rect_f20).is_some(),
        "Preset label missing from Slide size dialog"
    );
    assert!(
        h.find_text_in("Existing content", rect_f20).is_some(),
        "Existing content label missing from Slide size dialog"
    );

    let report = h.layout_report(4);
    assert!(
        report.findings.is_empty(),
        "layout findings for Slide size dialog:\n{}",
        report.findings.join("\n")
    );
}

#[test]
fn m90c_s5_slide_size_dialog_identical_across_entry_points() {
    let size = (1024.0, 600.0);
    let mut rects = Vec::new();

    // (a) Status bar pill
    {
        let mut h = TestHarness::new_with_size(multi_slide_course(), size);
        h.editor.ui.ribbon.visible = true;
        h.idle_frame();
        let pill = h
            .find_text_in("1280 × 720 px", status_bar_rect(size))
            .expect("slide size pill");
        h.click_at(pill);
        for _ in 0..10 {
            h.idle_frame();
        }
        let r = named_dialog_rect(&mut h, "Slide size");
        assert!(h.find_text_in("Cancel", r).is_some());
        assert!(h.find_text_in("Apply", r).is_some());
        rects.push(("status_bar", r));
    }

    // (b) Design tab Slide Size button
    {
        let mut h = TestHarness::new_with_size(multi_slide_course(), size);
        h.editor.ui.ribbon.visible = true;
        h.idle_frame();
        let design = h.find_text("Design").expect("Design tab");
        h.click_at(design);
        h.idle_frame();
        let btn = h
            .find_text("Slide\nSize")
            .or_else(|| h.find_text("Slide Size"))
            .expect("Design > Slide Size");
        h.click_at(btn);
        for _ in 0..10 {
            h.idle_frame();
        }
        let r = named_dialog_rect(&mut h, "Slide size");
        assert!(h.find_text_in("Cancel", r).is_some());
        assert!(h.find_text_in("Apply", r).is_some());
        rects.push(("design_tab", r));
    }

    // (c) Course settings Change… button
    {
        let mut h = TestHarness::new_with_size(multi_slide_course(), size);
        h.editor.ui.ribbon.visible = true;
        h.editor.ui.show_course_settings_window = true;
        h.idle_frame();
        h.idle_frame();
        let cs_rect = named_dialog_rect(&mut h, "Course settings");
        let change = h
            .find_text_in("Change…", cs_rect)
            .expect("Change… button in Course settings");
        h.click_at(change);
        for _ in 0..10 {
            h.idle_frame();
        }
        let r = named_dialog_rect(&mut h, "Slide size");
        assert!(h.find_text_in("Cancel", r).is_some());
        assert!(h.find_text_in("Apply", r).is_some());
        rects.push(("course_settings", r));
    }

    let (base_name, base) = rects[0];
    for (name, r) in &rects[1..] {
        assert!(
            (r.width() - base.width()).abs() <= 2.0 && (r.height() - base.height()).abs() <= 2.0,
            "Slide size dialog differed between {base_name} ({base:?}) and {name} ({r:?})"
        );
    }
}

#[test]
fn m90c_s5_import_report_dialog_footer_stable_across_20_frames() {
    let size = (1024.0, 600.0);
    let mut h = TestHarness::new_with_size(multi_slide_course(), size);
    h.editor.ui.pptx_import_report = Some("Imported 3 slides.".to_owned());
    for _ in 0..3 {
        h.idle_frame();
    }

    let rect_f3 = named_dialog_rect(&mut h, "Import report");
    let dismiss_f3 = h
        .find_text_in("Dismiss", rect_f3)
        .expect("Dismiss button at frame 3");

    for _ in 0..17 {
        h.idle_frame();
    }

    let rect_f20 = named_dialog_rect(&mut h, "Import report");
    let dismiss_f20 = h
        .find_text_in("Dismiss", rect_f20)
        .expect("Dismiss button at frame 20");

    assert!(
        (rect_f20.height() - rect_f3.height()).abs() <= 2.0,
        "Import report dialog height drifted: frame 3 = {rect_f3:?}, frame 20 = {rect_f20:?}"
    );
    assert!(
        rect_f20.height() >= 120.0,
        "Import report dialog collapsed: {rect_f20:?}"
    );
    assert!(
        (dismiss_f20.y - dismiss_f3.y).abs() <= 2.0,
        "Dismiss button drifted vertically: {dismiss_f3:?} -> {dismiss_f20:?}"
    );

    let report = h.layout_report(4);
    assert!(
        report.findings.is_empty(),
        "layout findings for Import report dialog:\n{}",
        report.findings.join("\n")
    );
}
