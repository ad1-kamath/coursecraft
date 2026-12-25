//! Headless UI tests for M90c status bar preview buttons and dialogs.

use crate::STATUS_BAR_HEIGHT;
use crate::test_harness::TestHarness;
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

/// The preview buttons left the bar for the fixed Preview at the top of the window; the zoom
/// controls stay and fit.
#[test]
fn status_bar_holds_the_whole_zoom_control_and_no_preview_buttons() {
    let showcase = Course::from_json(SHOWCASE).expect("valid showcase course");
    for size in [(1024.0, 600.0), (1366.0, 768.0), (1920.0, 1080.0)] {
        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            let mut h = TestHarness::new_with_theme(showcase.clone(), size, mode);
            let report = h.layout_report(4);
            h.idle_frame();
            let bar = status_bar_rect(size);
            for gone in ["Preview slide", "Preview course", "Automation on"] {
                assert!(h.find_text_in(gone, bar).is_none(), "{gone:?} at {size:?}");
            }
            assert!(h.find_text_in("Fit", bar).is_some(), "Fit at {size:?}");
            for label in ["Zoom out", "Zoom in"] {
                let button = h
                    .last_widgets
                    .iter()
                    .find(|w| w.label.as_deref() == Some(label) && w.bounds.center().y >= bar.min.y)
                    .unwrap_or_else(|| panic!("{label} at {size:?}"));
                assert!(
                    h.screen_rect.expand(1.0).contains_rect(button.bounds),
                    "{label} {size:?} {:?}",
                    button.bounds
                );
            }
            assert!(
                report.findings.is_empty(),
                "layout findings at {size:?} {mode:?}:\n{}",
                report.findings.join("\n")
            );
        }
    }
}

#[test]
fn status_bar_zoom_buttons_step_the_slide_zoom() {
    let size = (1440.0, 900.0);
    let mut h = TestHarness::new_with_size(multi_slide_course(), size);
    h.editor.ui.zoom = crate::ZoomLevel::Percent100;
    h.idle_frame();
    h.idle_frame();
    let bar = status_bar_rect(size);
    let at = |h: &TestHarness, label: &str| {
        h.last_widgets
            .iter()
            .find(|w| w.label.as_deref() == Some(label) && w.bounds.center().y >= bar.min.y)
            .map(|w| w.bounds.center())
            .expect("zoom button")
    };
    let zoom_in = at(&h, "Zoom in");
    h.click_at(zoom_in);
    h.idle_frame();
    assert!(h.editor.effective_zoom_percent() > 100);
    let zoom_out = at(&h, "Zoom out");
    h.click_at(zoom_out);
    h.click_at(zoom_out);
    h.idle_frame();
    assert!(h.editor.effective_zoom_percent() < 100);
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
