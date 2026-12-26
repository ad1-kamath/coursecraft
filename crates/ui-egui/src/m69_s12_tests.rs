//! M69 Step S12 Part A and Part B (item 40) tests: inspector overflow at
//! 260 px (Item 34), unified duration units in seconds with u32 ms storage
//! (Item 37), and Step S12 Part B UI/UX polish fixes (Item 40).

use crate::properties::{
    PropertiesTab, format_duration_secs, parse_duration_secs, secs_to_clamped_ms,
};
use crate::test_harness::{TestHarness, capture_layers, check_layout};
use coursecraft_course::Course;
use egui::epaint::Shape;
use egui::{Rect, pos2};

fn s12_course() -> Course {
    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "c-m69-s12a",
        "title": "M69 S12a Test",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "layers": [{
                    "id": "layer1",
                    "name": "Layer 1",
                    "duration_ms": 5000,
                    "objects": []
                }],
                "objects": [
                    {
                        "id": "obj_video",
                        "name": "Video 1",
                        "frame": { "x": 40.0, "y": 40.0, "w": 240.0, "h": 135.0 },
                        "kind": { "type": "video", "src": "media/vid.mp4" }
                    },
                    {
                        "id": "obj_web",
                        "name": "Web 1",
                        "frame": { "x": 300.0, "y": 40.0, "w": 240.0, "h": 135.0 },
                        "kind": { "type": "web", "source": { "type": "url", "url": "https://example.com" } }
                    },
                    {
                        "id": "obj_timer",
                        "name": "Timer 1",
                        "frame": { "x": 40.0, "y": 200.0, "w": 140.0, "h": 44.0 },
                        "kind": { "type": "timer", "duration_ms": 5000 }
                    }
                ]
            }]
        }]
    });
    serde_json::from_value(raw).expect("valid course")
}

/// Docks the inspector in a 260 px column (its minimum width) and returns
/// that column's rect.
fn shrink_inspector_to_260(h: &mut TestHarness) -> Rect {
    use craft_ui::docking::Node;
    use craft_ui::layout::SplitSize;
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.editor.ui.dock.enabled = true;
    let mut layout = crate::dock::default_layout();
    if let Some(Node::Split { second, .. }) = layout.root.as_mut()
        && let Node::Split { size, .. } = second.as_mut()
    {
        *size = SplitSize::FixedSecond(260.0);
    }
    h.editor.ui.dock.workspace = craft_ui::docking::Workspace::new(layout);
    h.inspectors_take_the_right_column();
    h.idle_frame();
    h.idle_frame();
    let screen = h.screen_rect;
    Rect::from_min_max(
        pos2(screen.max.x - 260.0, screen.min.y),
        pos2(screen.max.x, screen.max.y),
    )
}

/// No layout findings in the frame, and no text on the item 34 rows (the rows
/// whose label or message is in `rows`) runs past the inspector's right edge.
/// Other rows follow the inspector's general rule that a control too wide for
/// its row is cut at the row edge; `check_layout` covers those.
fn assert_panel_no_clipping(h: &mut TestHarness, label: &str, panel_rect: Rect, rows: &[&str]) {
    let layers = capture_layers(&h.ctx);
    let findings = check_layout(&layers, h.screen_rect, &[], &[]).findings;
    let bad: Vec<_> = findings
        .into_iter()
        .filter(|f| {
            f.starts_with("clipped:")
                || f.starts_with("overlap:")
                || f.starts_with("clipped-widget:")
        })
        .collect();
    assert!(
        bad.is_empty(),
        "{label} at 260px had layout findings: {bad:#?}"
    );
    let mut bands = Vec::new();
    for row in rows {
        let pos = h.find_text_in(row, panel_rect);
        assert!(pos.is_some(), "{label}: row {row:?} not shown");
        if let Some(pos) = pos {
            bands.push(pos.y);
        }
    }
    let mut overflows = Vec::new();
    for cs in h.frame_shapes(Vec::new()) {
        if let Shape::Text(t) = cs.shape
            && panel_rect.contains(t.pos)
            // A text field clips its own long text inside its box: only text
            // that the panel edge cuts is an overflow.
            && cs.clip_rect.right() >= panel_rect.right() - 1.0
        {
            let mid_y = t.pos.y + t.galley.size().y * 0.5;
            let on_row = bands.iter().any(|y| (mid_y - y).abs() < 12.0);
            let right = t.pos.x + t.galley.size().x;
            if on_row && right > panel_rect.right() + 1.0 {
                overflows.push(format!("{:?} ends at {right}", t.galley.text()));
            }
        }
    }
    assert!(
        overflows.is_empty(),
        "{label}: text overflowed the {} px right edge: {overflows:#?}",
        panel_rect.right()
    );
}

#[test]
fn duration_round_trip_and_clamping() {
    assert_eq!(format_duration_secs(0.25), "0.25 s");
    assert_eq!(format_duration_secs(5.0), "5.0 s");
    assert_eq!(format_duration_secs(0.5), "0.5 s");
    assert_eq!(format_duration_secs(0.0), "0.0 s");

    let ms_250 = secs_to_clamped_ms(0.25, 1..=60_000);
    assert_eq!(ms_250, 250);
    assert_eq!(format_duration_secs(f64::from(ms_250) / 1000.0), "0.25 s");

    let ms_5000 = secs_to_clamped_ms(5.0, 100..=86_400_000);
    assert_eq!(ms_5000, 5000);
    assert_eq!(format_duration_secs(f64::from(ms_5000) / 1000.0), "5.0 s");

    assert_eq!(secs_to_clamped_ms(-10.0, 100..=86_400_000), 100);
    assert_eq!(secs_to_clamped_ms(100_000.0, 100..=86_400_000), 86_400_000);
    assert_eq!(secs_to_clamped_ms(f64::NAN, 100..=86_400_000), 100);
    assert_eq!(secs_to_clamped_ms(f64::INFINITY, 1..=60_000), 60_000);
    assert_eq!(secs_to_clamped_ms(f64::MAX, 1..=60_000), 60_000);
    assert_eq!(secs_to_clamped_ms(f64::NEG_INFINITY, 1..=60_000), 1);

    assert_eq!(parse_duration_secs("0.25 s"), Some(0.25));
    assert_eq!(parse_duration_secs("5.0"), Some(5.0));
    assert_eq!(parse_duration_secs("NaN"), None);
    assert_eq!(parse_duration_secs("inf"), None);
}

#[test]
fn inspector_at_260px_keeps_media_url_error_trim_and_timer_inside_clip_rect() {
    let mut h = TestHarness::new_with_size(s12_course(), (1024.0, 720.0));
    let panel_rect = shrink_inspector_to_260(&mut h);
    assert!(
        panel_rect.width() <= 262.0,
        "expected 260px inspector, got {}",
        panel_rect.width()
    );

    // The media, web and timer rows: the sections above them are collapsed.
    h.collapse_sections_except(&[
        crate::panels::Section::ObjectVideo,
        crate::panels::Section::ObjectKind,
        crate::panels::Section::ObjectText,
    ]);
    // Trim is a More… row.
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(crate::panels::Section::ObjectVideo, true);
    // 1. Video with empty src -> "Required" on indented row, plus Trim start / Trim end.
    h.editor.selection.set_many(["obj_video"]);
    h.idle_frame();
    h.editor.ui.properties.media_src.clear();
    h.idle_frame();
    assert!(h.find_text_in("Required", panel_rect).is_some());
    assert_panel_no_clipping(
        &mut h,
        "video_required",
        panel_rect,
        &["Required", "Volume"],
    );
    // Trim sits under More…, below the fold at this height.
    assert!(h.scroll_right_panel_to("Trim end").is_some());
    assert!(h.find_text_in("Trim start", panel_rect).is_some());
    assert!(h.find_text_in("Trim end", panel_rect).is_some());
    assert_panel_no_clipping(
        &mut h,
        "video_trim",
        panel_rect,
        &["Trim start", "Trim end"],
    );

    // 2. Web with non-https URL -> "Must start with https://" on indented row.
    h.editor.selection.set_many(["obj_web"]);
    h.idle_frame();
    h.editor.ui.properties.web_url = "http://example.com".to_owned();
    h.idle_frame();
    assert!(
        h.find_text_in("Must start with https://", panel_rect)
            .is_some()
    );
    assert_panel_no_clipping(
        &mut h,
        "web_url_error",
        panel_rect,
        &["Must start with https://", "Source", "URL"],
    );

    // 3. Timer -> Style and Size on separate rows, duration in seconds ("5.0 s").
    h.editor.selection.set_many(["obj_timer"]);
    h.idle_frame();
    assert!(h.find_text_in("Style", panel_rect).is_some());
    assert!(h.find_text_in("Size", panel_rect).is_some());
    assert!(h.find_text_in("5.0 s", panel_rect).is_some());
    assert_panel_no_clipping(&mut h, "timer_rows", panel_rect, &["Style", "Size"]);
}

#[test]
fn slide_and_layer_durations_display_in_seconds() {
    let mut h = TestHarness::new_with_size(s12_course(), (1280.0, 800.0));
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    h.idle_frame();
    let panel_rect = h.right_panel_rect();
    assert!(
        h.find_text_in("5.0 s", panel_rect).is_some(),
        "Slide Duration should display '5.0 s'"
    );

    crate::layers::open_layer_settings(&mut h.editor, "s1", "layer1");
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("5.0 s").is_some(),
        "Layer Settings Duration should display '5.0 s'"
    );
}

#[test]
fn dock_mode_draws_no_bottom_tab_frame() {
    let mut h = TestHarness::new_with_size(s12_course(), (1280.0, 800.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.dock.workspace = craft_ui::docking::Workspace::new(crate::dock::default_layout());
    h.idle_frame();
    assert!(
        h.editor.ui.timeline.tab_rects.is_empty(),
        "dock mode must not lay out duplicate bottom-tab buttons"
    );
    let play_rect = h
        .editor
        .ui
        .timeline
        .play_button_rect
        .expect("timeline play button rect");
    let p = coursecraft_render::palette(&h.ctx);
    let shapes = h.frame_shapes(Vec::new());
    let stray_pill = shapes.iter().any(|cs| {
        if let Shape::Rect(r) = &cs.shape {
            let near_play = (r.rect.center().y - play_rect.center().y).abs() < 16.0
                && r.rect.left() < play_rect.left()
                && r.rect.right() > play_rect.left() - 40.0;
            near_play
                && r.rect.width() <= 8.0
                && r.rect.height() <= 8.0
                && (r.fill == p.hover || r.fill == p.input)
        } else {
            false
        }
    });
    assert!(
        !stray_pill,
        "dock mode must not paint a 4x4 bottom-tab frame next to the Play button"
    );
}

#[test]
fn validation_chip_reflects_show_validation_window() {
    let mut h = TestHarness::new_with_size(s12_course(), (1280.0, 800.0));
    h.idle_frame();
    let chip = h
        .last_widgets
        .iter()
        .find(|w| {
            w.label
                .as_deref()
                .is_some_and(|l| l == "No problems" || l.contains("to check"))
        })
        .expect("validation chip widget")
        .bounds;

    let p = coursecraft_render::palette(&h.ctx);
    let has_accent_pill = |h: &mut TestHarness| {
        h.frame_shapes(Vec::new()).iter().any(|cs| {
            if let Shape::Rect(r) = &cs.shape {
                (r.rect.center() - chip.center()).length() < 2.0
                    && (r.rect.width() - chip.width()).abs() < 2.0
                    && r.fill == p.accent_subtle
                    && r.stroke.color == p.accent
            } else {
                false
            }
        })
    };

    assert!(!h.editor.ui.show_validation_window);
    assert!(
        !has_accent_pill(&mut h),
        "closed validation chip should not use accent_subtle fill"
    );

    h.editor.ui.show_validation_window = true;
    h.idle_frame();
    assert!(
        has_accent_pill(&mut h),
        "open validation chip should use accent_subtle fill and accent border"
    );
}

#[test]
fn export_banner_dismiss_clears_export_status() {
    let mut h = TestHarness::new_with_size(s12_course(), (1280.0, 800.0));
    h.editor.ui.export_status = Some("Exported out.mp4".to_owned());
    h.idle_frame();
    let dismiss = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Dismiss"))
        .expect("Dismiss icon button on export banner")
        .bounds
        .center();
    h.click_at(dismiss);
    assert!(
        h.editor.ui.export_status.is_none(),
        "clicking Dismiss must clear export_status"
    );
}

#[test]
fn invalid_variable_rename_sets_error() {
    let mut h = TestHarness::new_with_size(s12_course(), (1280.0, 800.0));
    h.editor.run(
        "variable.add",
        serde_json::json!({ "name": "score", "value": 0 }),
    );
    h.editor.ui.bottom_tab = crate::BottomTab::Variables;
    h.editor.ui.variables.renaming = Some(("score".to_owned(), "bad name!".to_owned()));
    h.editor.ui.variables.rename_focus = true;
    h.idle_frame();
    // Click outside the rename TextEdit so it loses focus and commits.
    h.click_at(pos2(10.0, 10.0));
    assert!(
        h.editor.ui.last_error.is_some(),
        "invalid variable rename must set an error instead of reverting silently"
    );
    assert!(
        h.editor
            .session
            .course
            .variables
            .iter()
            .any(|v| v.name == "score"),
        "original variable name must be preserved on invalid rename"
    );
}

#[test]
fn eyedropper_requests_one_screenshot_across_idle_frames_and_cancels_on_right_click() {
    let mut h = TestHarness::new_with_size(s12_course(), (1280.0, 800.0));
    h.editor.selection.set_many(["obj_video"]);
    h.idle_frame();
    crate::eyedropper::start_pick(&h.ctx, "test_field".to_owned());
    for _ in 0..5 {
        h.idle_frame();
    }
    assert!(crate::eyedropper::is_active(&h.ctx));
    assert_eq!(
        crate::eyedropper::screenshot_request_count(&h.ctx),
        1,
        "eyedropper must request only 1 screenshot across 5 idle frames"
    );

    let empty = pos2(400.0, 400.0);
    let selection_before = h.editor.selection.clone();
    h.frame(vec![
        egui::Event::PointerMoved(empty),
        egui::Event::PointerButton {
            pos: empty,
            button: egui::PointerButton::Secondary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
    ]);
    assert!(
        !crate::eyedropper::is_active(&h.ctx),
        "right-click must cancel eyedropper pick mode"
    );
    assert!(
        crate::eyedropper::swallows_canvas_input(&h.ctx),
        "eyedropper must keep swallowing canvas input across the trailing right-button release"
    );
    h.frame(vec![egui::Event::PointerButton {
        pos: empty,
        button: egui::PointerButton::Secondary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    h.idle_frame();
    assert!(
        !egui::Popup::is_any_open(&h.ctx),
        "right-click release after eyedropper cancel must not open a context menu"
    );
    assert_eq!(
        h.editor.selection, selection_before,
        "right-click cancel must not change selection"
    );

    for _ in 0..5 {
        if !crate::eyedropper::swallows_canvas_input(&h.ctx) {
            break;
        }
        h.idle_frame();
    }
    assert!(
        !crate::eyedropper::swallows_canvas_input(&h.ctx),
        "eyedropper must release canvas input after the swallow window"
    );
    h.right_click_at(empty);
    h.idle_frame();
    assert!(
        egui::Popup::is_any_open(&h.ctx),
        "normal right-click on empty canvas after swallow window must open context menu"
    );
    assert!(
        h.editor.selection.object.is_none(),
        "normal right-click on empty canvas must clear object selection"
    );
}

#[test]
fn toolbar_carets_disabled_in_master_view() {
    let mut h = TestHarness::new_with_size(s12_course(), (1280.0, 800.0));
    h.editor.ui.master_view = true;
    h.idle_frame();
    let disabled_carets: Vec<_> = h
        .last_widgets
        .iter()
        .filter(|w| {
            w.disabled
                && w.bounds.width() <= 22.0
                && w.label
                    .as_deref()
                    .is_some_and(|l| l == "More slide options" || l == "More preview options")
        })
        .collect();
    assert!(
        disabled_carets.len() >= 2,
        "expected both New Slide and Preview carets disabled in Master View, got {}",
        disabled_carets.len()
    );
}

#[test]
fn table_inspector_no_cell_disables_row_col_controls_and_hides_3_of_3() {
    let raw = serde_json::json!({
        "schema_version": 1,
        "id": "c-m69-s12b-table",
        "title": "Table Test",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": [{
                    "id": "obj_table",
                    "name": "Table 1",
                    "frame": { "x": 40.0, "y": 40.0, "w": 300.0, "h": 180.0 },
                    "kind": {
                        "type": "table",
                        "columns": [100.0, 100.0, 100.0],
                        "rows": [
                            { "height": 60.0, "cells": [{ "text": "a" }, { "text": "b" }, { "text": "c" }] },
                            { "height": 60.0, "cells": [{ "text": "d" }, { "text": "e" }, { "text": "f" }] },
                            { "height": 60.0, "cells": [{ "text": "g" }, { "text": "h" }, { "text": "i" }] }
                        ]
                    }
                }]
            }]
        }]
    });
    let course: Course = serde_json::from_value(raw).expect("valid table course");
    let mut h = TestHarness::new_with_size(course, (1280.0, 800.0));
    h.editor.selection.set_many(["obj_table"]);
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.collapse_sections_except(&[crate::panels::Section::ObjectTable]);
    h.idle_frame();

    let panel_rect = h.right_panel_rect();
    assert!(
        h.find_text_in("3 of 3", panel_rect).is_none(),
        "Table inspector with no selected cell must not show '3 of 3'"
    );
    assert!(
        h.find_text_in("—", panel_rect).is_some(),
        "Table inspector with no selected cell must show '—'"
    );
    for label in [
        "Insert above",
        "Insert below",
        "Delete row",
        "Insert left",
        "Insert right",
        "Delete column",
    ] {
        let w = h
            .last_widgets
            .iter()
            .find(|w| w.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("missing table button {label:?}"));
        assert!(
            w.disabled,
            "{label} must be disabled when no table cell is selected"
        );
    }
}

#[test]
fn media_delete_toast_includes_count() {
    let mut h = TestHarness::new_with_size(s12_course(), (1280.0, 800.0));
    let bytes: std::sync::Arc<[u8]> = vec![0u8; 4].into();
    h.editor.add_raw_media("a.png".to_owned(), bytes.clone());
    h.editor.add_raw_media("b.png".to_owned(), bytes.clone());
    h.editor.add_raw_media("c.png".to_owned(), bytes);

    h.editor.ui.show_media_library = true;
    h.editor.ui.media_library.confirm = Some(crate::media_library::DeleteTarget::Selected(
        "a.png".to_owned(),
    ));
    h.idle_frame();
    h.idle_frame();
    let del_pos = h
        .find_texts("Delete file")
        .into_iter()
        .last()
        .expect("Delete confirm button");
    h.click_at(del_pos);
    h.idle_frame();
    assert!(
        h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("Deleted 1 file.")),
        "single delete toast must say 'Deleted 1 file.', got {:?}",
        h.editor.ui.status_message
    );

    h.editor.ui.media_library.confirm = Some(crate::media_library::DeleteTarget::Unused);
    h.idle_frame();
    h.idle_frame();
    let del_pos = h
        .find_texts("Delete files")
        .into_iter()
        .last()
        .expect("Delete confirm button for 2 files");
    h.click_at(del_pos);
    h.idle_frame();
    assert!(
        h.editor
            .ui
            .status_message
            .as_ref()
            .is_some_and(|(s, _)| s.contains("Deleted 2 files.")),
        "multi delete toast must say 'Deleted 2 files.', got {:?}",
        h.editor.ui.status_message
    );
}

#[test]
fn floating_panel_respects_min_width() {
    let mut h = TestHarness::new_with_size(s12_course(), (1280.0, 800.0));
    h.editor.ui.dock.enabled = false;
    h.editor.ui.panels.floating = vec![crate::dock::Panel::GridGuides];
    h.idle_frame();
    let id = egui::Id::unique(("settings_panel", crate::dock::Panel::GridGuides.label()));
    let area_rect = h
        .ctx
        .memory(|m| m.area_rect(id))
        .expect("floating panel area rect");
    assert!(
        area_rect.width() >= 240.0,
        "floating panel width {} must be >= 240.0",
        area_rect.width()
    );
    assert!(
        area_rect.height() >= 160.0,
        "floating panel height {} must be >= 160.0",
        area_rect.height()
    );
}
