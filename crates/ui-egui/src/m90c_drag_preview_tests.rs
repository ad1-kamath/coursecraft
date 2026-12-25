//! Live drag-preview tests for M90c (`drag_preview`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};
use coursecraft_render::{Hit, Visual};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};

fn minimal_course() -> Course {
    coursecraft_engine::Session::new_course("M90c Drag Preview").course
}

fn add_text_and_select(h: &mut TestHarness, text: &str, size: f32) -> String {
    let slide_id = h.editor.selection.slide.clone();
    let res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "kind": {
                    "type": "text",
                    "text": text,
                    "style": {
                        "font": "Inter",
                        "size": size,
                        "color": "#111111"
                    }
                },
                "frame": { "x": 100.0, "y": 100.0, "w": 300.0, "h": 120.0 }
            }),
        )
        .expect("add text object");
    let obj_id = res["id"].as_str().expect("object id").to_owned();
    h.editor.selection.object = Some(obj_id.clone());
    h.idle_frame();
    h.idle_frame();
    obj_id
}

fn add_shape_with_shadow_outline_and_select(h: &mut TestHarness) -> String {
    let slide_id = h.editor.selection.slide.clone();
    let res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "kind": {
                    "type": "shape",
                    "shape": "rectangle",
                    "fill": "#3B82F6",
                    "outline": {
                        "color": "#1E293B",
                        "width": 2.0
                    }
                },
                "frame": { "x": 120.0, "y": 120.0, "w": 200.0, "h": 120.0 }
            }),
        )
        .expect("add shape object");
    let obj_id = res["id"].as_str().expect("object id").to_owned();
    h.editor
        .run(
            "object.set_shadow",
            serde_json::json!({
                "slide": slide_id,
                "object": obj_id,
                "shadow": {
                    "color": "#00000044",
                    "offset_x": 4.0,
                    "offset_y": 4.0,
                    "blur": 6.0
                }
            }),
        )
        .expect("set shadow");
    h.editor.selection.object = Some(obj_id.clone());
    h.idle_frame();
    h.idle_frame();
    obj_id
}

fn field_pos_in_inspector(h: &mut TestHarness, label: &str) -> Pos2 {
    let panel = h.right_panel_rect();
    // Scrolled clear of the panel's edges, so the drag lands on the field.
    match h.scroll_right_panel_to(label) {
        Some(label_pos) => pos2(panel.min.x + 150.0, label_pos.y),
        None => panic!("label '{label}' not found in inspector"),
    }
}

fn begin_drag_without_release(h: &mut TestHarness, start: Pos2, dx: f32, steps: usize) -> Pos2 {
    let steps = steps.max(1);
    h.frame(vec![Event::PointerMoved(start)]);
    h.frame(vec![Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    let mut current = start;
    for step in 1..=steps {
        let t = step as f32 / steps as f32;
        current = pos2(start.x + dx * t, start.y);
        h.frame(vec![Event::PointerMoved(current)]);
    }
    h.idle_frame();
    h.idle_frame();
    current
}

fn release_drag(h: &mut TestHarness, pos: Pos2) {
    h.frame(vec![Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();
    h.idle_frame();
}

fn drawn_text_item(h: &TestHarness, obj_id: &str) -> (f32, f32, f32) {
    h.editor
        .ui
        .canvas_compose_cache
        .items()
        .iter()
        .find_map(|item| match (&item.hit, &item.visual) {
            (
                Hit::Object(id),
                Visual::Text {
                    runs, paragraphs, ..
                },
            ) if id == obj_id => {
                let size = runs.first().map(|r| r.size).unwrap_or(0.0);
                let spacing = runs.first().map(|r| r.letter_spacing).unwrap_or(0.0);
                let space_before = paragraphs.first().map(|p| p.space_before).unwrap_or(0.0);
                Some((size, spacing, space_before))
            }
            _ => None,
        })
        .expect("drawn text item in canvas_compose_cache")
}

fn drawn_shape_outline_and_shadow_blur(h: &TestHarness, obj_id: &str) -> (f32, f32) {
    h.editor
        .ui
        .canvas_compose_cache
        .items()
        .iter()
        .find_map(|item| match (&item.hit, &item.visual) {
            (Hit::Object(id), Visual::Shape { outline, .. }) if id == obj_id => {
                let width = outline.as_ref().map(|o| o.width).unwrap_or(0.0);
                let blur = item.shadow.as_ref().map(|s| s.blur).unwrap_or(0.0);
                Some((width, blur))
            }
            _ => None,
        })
        .expect("drawn shape item in canvas_compose_cache")
}

#[test]
fn m90c_s2_font_size_drag_previews_live_commits_once_and_escape_restores() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let obj_id = add_text_and_select(&mut h, "Hello", 20.0);
    let field = field_pos_in_inspector(&mut h, "Font size");

    let rev_before = h.editor.session.revision;
    let undo_before = h.editor.session.undo_len();
    let (size_before, _, _) = drawn_text_item(&h, &obj_id);
    assert!((size_before - 20.0).abs() < 1e-3);

    // Drag mid-flight without releasing pointer.
    let end_pos = begin_drag_without_release(&mut h, field, 24.0, 6);
    assert_eq!(
        h.editor.session.revision, rev_before,
        "live drag preview must not mutate session revision"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before,
        "live drag preview must not push undo entry before release"
    );
    let (size_mid, _, _) = drawn_text_item(&h, &obj_id);
    assert!(
        size_mid > size_before + 1.0,
        "canvas must reflect live font size mid-drag: before={size_before}, mid={size_mid}"
    );

    // Release commits exactly 1 undo step.
    release_drag(&mut h, end_pos);
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before + 1,
        "releasing drag must commit exactly 1 undo step"
    );
    let (size_committed, _, _) = drawn_text_item(&h, &obj_id);
    assert!((size_committed - size_mid).abs() < 1e-3);

    // Second drag cancelled by Escape restores pre-drag value and adds 0 undo steps.
    let undo_after_commit = h.editor.session.undo_len();
    let end_pos_2 = begin_drag_without_release(&mut h, field, 20.0, 6);
    let (size_mid_2, _, _) = drawn_text_item(&h, &obj_id);
    assert!(
        size_mid_2 > size_committed + 1.0,
        "second drag should preview live before Escape"
    );
    h.press(Key::Escape, Modifiers::NONE);
    release_drag(&mut h, end_pos_2);

    assert_eq!(
        h.editor.session.undo_len(),
        undo_after_commit,
        "Escape must not add an undo step"
    );
    assert_eq!(
        h.editor.selection.object.as_deref(),
        Some(obj_id.as_str()),
        "Escape cancelling drag preview must keep object selected"
    );
    let (size_restored, _, _) = drawn_text_item(&h, &obj_id);
    assert!(
        (size_restored - size_committed).abs() < 1e-3,
        "Escape must restore pre-drag drawn size {size_committed}, got {size_restored}"
    );
    assert!(
        (h.editor.ui.properties.text_size - size_committed).abs() < 1e-3,
        "Escape must restore props.text_size"
    );
}

#[test]
fn m90c_s2_letter_spacing_drag_previews_live_commits_once_and_escape_restores() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let obj_id = add_text_and_select(&mut h, "Letters", 20.0);
    let field = field_pos_in_inspector(&mut h, "Spacing");

    let undo_before = h.editor.session.undo_len();
    let (_, spacing_before, _) = drawn_text_item(&h, &obj_id);

    let end_pos = begin_drag_without_release(&mut h, field, 30.0, 6);
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let (_, spacing_mid, _) = drawn_text_item(&h, &obj_id);
    assert!(
        spacing_mid > spacing_before + 0.2,
        "canvas must reflect live letter_spacing mid-drag: before={spacing_before}, mid={spacing_mid}"
    );

    release_drag(&mut h, end_pos);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let (_, spacing_committed, _) = drawn_text_item(&h, &obj_id);
    assert!((spacing_committed - spacing_mid).abs() < 1e-3);

    // Second drag + Escape restore.
    let end_pos_2 = begin_drag_without_release(&mut h, field, 30.0, 6);
    let (_, spacing_mid_2, _) = drawn_text_item(&h, &obj_id);
    assert!(spacing_mid_2 > spacing_committed + 0.2);
    h.press(Key::Escape, Modifiers::NONE);
    release_drag(&mut h, end_pos_2);

    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let (_, spacing_restored, _) = drawn_text_item(&h, &obj_id);
    assert!(
        (spacing_restored - spacing_committed).abs() < 1e-3,
        "Escape must restore letter_spacing to {spacing_committed}, got {spacing_restored}"
    );
}

#[test]
fn m90c_s2_text_panel_space_before_live_preview() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let obj_id = add_text_and_select(&mut h, "Paragraph", 20.0);
    // The Text panel's Space before is a row of Properties › Object › Text › More….
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Properties,
        Some(crate::panels::Section::ObjectText),
    );
    h.idle_frame();
    h.idle_frame();
    h.idle_frame();

    let label_pos = h
        .scroll_right_panel_to("Space before")
        .expect("Space before label in Properties › Object › Text");
    let field = pos2(label_pos.x + 120.0, label_pos.y);
    let undo_before = h.editor.session.undo_len();
    let (_, _, sb_before) = drawn_text_item(&h, &obj_id);

    let end_pos = begin_drag_without_release(&mut h, field, 24.0, 6);
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let (_, _, sb_mid) = drawn_text_item(&h, &obj_id);
    assert!(
        sb_mid > sb_before + 1.0,
        "Text panel Space before must preview live: before={sb_before}, mid={sb_mid}"
    );

    release_drag(&mut h, end_pos);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let (_, _, sb_after) = drawn_text_item(&h, &obj_id);
    assert!((sb_after - sb_mid).abs() < 1e-3);
}

#[test]
fn m90c_s2_shadow_blur_and_outline_width_live_preview_and_escape() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1600.0));
    let obj_id = add_shape_with_shadow_outline_and_select(&mut h);

    // 1) Outline width
    let width_field = field_pos_in_inspector(&mut h, "Width");
    let undo_before = h.editor.session.undo_len();
    let (w_before, blur_before) = drawn_shape_outline_and_shadow_blur(&h, &obj_id);

    let end_w = begin_drag_without_release(&mut h, width_field, 24.0, 6);
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let (w_mid, _) = drawn_shape_outline_and_shadow_blur(&h, &obj_id);
    assert!(
        w_mid > w_before + 0.5,
        "outline width must preview live: before={w_before}, mid={w_mid}"
    );
    release_drag(&mut h, end_w);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let (w_committed, _) = drawn_shape_outline_and_shadow_blur(&h, &obj_id);

    // 2) Shadow blur + Escape restore
    let blur_field = field_pos_in_inspector(&mut h, "Blur");
    let end_blur = begin_drag_without_release(&mut h, blur_field, 24.0, 6);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let (_, blur_mid) = drawn_shape_outline_and_shadow_blur(&h, &obj_id);
    assert!(
        blur_mid > blur_before + 0.5,
        "shadow blur must preview live: before={blur_before}, mid={blur_mid}"
    );
    h.press(Key::Escape, Modifiers::NONE);
    release_drag(&mut h, end_blur);

    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let (w_after, blur_after) = drawn_shape_outline_and_shadow_blur(&h, &obj_id);
    assert!((w_after - w_committed).abs() < 1e-3);
    assert!(
        (blur_after - blur_before).abs() < 1e-3,
        "Escape must restore shadow blur to {blur_before}, got {blur_after}"
    );
}

#[test]
fn m90c_s2_typing_number_and_arrow_keys_keep_working() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let obj_id = add_text_and_select(&mut h, "Keyboard", 20.0);
    let slide_id = h.editor.selection.slide.clone();
    let field = field_pos_in_inspector(&mut h, "Font size");

    let undo_before = h.editor.session.undo_len();
    h.type_field_then_enter(field, "36");
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let size_after_type = match &h
        .editor
        .session
        .course
        .slide(&slide_id)
        .and_then(|s| s.object(&obj_id))
        .expect("object")
        .0
        .kind
    {
        ObjectKind::Text { style, runs, .. } => {
            runs.first().and_then(|r| r.size).unwrap_or(style.size)
        }
        _ => panic!("expected text object"),
    };
    assert!(
        (size_after_type - 36.0).abs() < 1e-3,
        "expected typed size 36.0, got {size_after_type}"
    );

    // Click Font size and press ArrowUp + Enter.
    h.click_at(field);
    h.idle_frame();
    h.press(Key::ArrowUp, Modifiers::NONE);
    h.idle_frame();
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(h.editor.session.undo_len(), undo_before + 2);
    let size_after_arrow = match &h
        .editor
        .session
        .course
        .slide(&slide_id)
        .and_then(|s| s.object(&obj_id))
        .expect("object")
        .0
        .kind
    {
        ObjectKind::Text { style, runs, .. } => {
            runs.first().and_then(|r| r.size).unwrap_or(style.size)
        }
        _ => panic!("expected text object"),
    };
    assert!(
        size_after_arrow > size_after_type,
        "ArrowUp + Enter must increment font size above {size_after_type}, got {size_after_arrow}"
    );
}

fn drawn_table_cell_size(h: &TestHarness, obj_id: &str, row: usize, col: usize) -> f32 {
    h.editor
        .ui
        .canvas_compose_cache
        .items()
        .iter()
        .find_map(|item| match (&item.hit, &item.visual) {
            (Hit::Object(id), Visual::Table(table)) if id == obj_id => table
                .rows
                .get(row)
                .and_then(|r| r.cells.get(col))
                .and_then(|c| c.text.runs.first())
                .map(|run| run.size),
            _ => None,
        })
        .expect("drawn table cell in canvas_compose_cache")
}

fn drawn_text_paragraph(
    h: &TestHarness,
    obj_id: &str,
) -> (
    f32,
    Option<coursecraft_course::LineHeight>,
    coursecraft_course::ListKind,
    Option<u32>,
) {
    h.editor
        .ui
        .canvas_compose_cache
        .items()
        .iter()
        .find_map(|item| match (&item.hit, &item.visual) {
            (Hit::Object(id), Visual::Text { paragraphs, .. }) if id == obj_id => {
                let p = paragraphs.first();
                Some((
                    p.map_or(1.0, |p| p.line_spacing),
                    p.and_then(|p| p.line_height),
                    p.map_or(coursecraft_course::ListKind::None, |p| p.list),
                    p.and_then(|p| p.start_at),
                ))
            }
            _ => None,
        })
        .expect("drawn text paragraph in canvas_compose_cache")
}

#[test]
fn m90c_s2_table_cell_font_size_drag_previews_live_and_commits_once() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let slide_id = h.editor.selection.slide.clone();
    let res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "kind": {
                    "type": "table",
                    "columns": [0.5, 0.5],
                    "rows": [
                        {
                            "height": 0.5,
                            "cells": [
                                { "text": "Cell A" },
                                { "text": "Cell B" }
                            ]
                        },
                        {
                            "height": 0.5,
                            "cells": [
                                { "text": "Cell C" },
                                { "text": "Cell D" }
                            ]
                        }
                    ]
                },
                "frame": { "x": 100.0, "y": 100.0, "w": 400.0, "h": 200.0 }
            }),
        )
        .expect("add table object");
    let tbl_id = res["id"].as_str().expect("table id").to_owned();
    h.editor.selection.object = Some(tbl_id.clone());
    h.editor.ui.table_cell = Some((0, 0));
    h.idle_frame();
    h.idle_frame();

    let field = field_pos_in_inspector(&mut h, "Font size");
    let undo_before = h.editor.session.undo_len();
    let size_before = drawn_table_cell_size(&h, &tbl_id, 0, 0);

    let end_pos = begin_drag_without_release(&mut h, field, 24.0, 6);
    assert!(
        h.editor.ui.drag_preview.is_active(),
        "table cell drag preview must be active mid-drag"
    );
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let size_mid = drawn_table_cell_size(&h, &tbl_id, 0, 0);
    assert!(
        size_mid > size_before + 1.0,
        "table cell run size must update live mid-drag: before={size_before}, mid={size_mid}"
    );

    release_drag(&mut h, end_pos);
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before + 1,
        "releasing table cell drag must commit exactly once"
    );
    let size_after = drawn_table_cell_size(&h, &tbl_id, 0, 0);
    assert!((size_after - size_mid).abs() < 1e-3);
}

#[test]
fn m90c_s2_custom_line_spacing_escape_restores_without_commit() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let obj_id = add_text_and_select(&mut h, "Line one\nLine two", 20.0);
    let slide_id = h.editor.selection.slide.clone();

    let panel = h.right_panel_rect();
    let combo = (0..8)
        .find_map(|_| {
            if let Some(p) = h.find_text_in("1.00x", panel) {
                Some(p)
            } else {
                h.scroll_over(panel.center(), -200.0);
                h.idle_frame();
                None
            }
        })
        .expect("line spacing combo in inspector");
    h.click_at(combo);
    h.idle_frame();
    h.idle_frame();

    let custom = h
        .find_text_containing("custom")
        .expect("custom line spacing drag field in popup");
    let undo_before = h.editor.session.undo_len();
    let (ls_before, _, _, _) = drawn_text_paragraph(&h, &obj_id);

    let end_pos = begin_drag_without_release(&mut h, custom, 30.0, 6);
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let (ls_mid, _, _, _) = drawn_text_paragraph(&h, &obj_id);
    assert!(
        ls_mid > ls_before + 0.05,
        "custom line spacing must preview live: before={ls_before}, mid={ls_mid}"
    );

    h.press(Key::Escape, Modifiers::NONE);
    release_drag(&mut h, end_pos);

    assert_eq!(
        h.editor.session.undo_len(),
        undo_before,
        "Escape while dragging custom line spacing must not commit"
    );
    assert!(
        (h.editor.ui.properties.line_spacing_custom - ls_before).abs() < 1e-3,
        "props.line_spacing_custom must restore to {ls_before}, got {}",
        h.editor.ui.properties.line_spacing_custom
    );
    let course_ls = match &h
        .editor
        .session
        .course
        .slide(&slide_id)
        .and_then(|s| s.object(&obj_id))
        .expect("text object")
        .0
        .kind
    {
        ObjectKind::Text { paragraphs, .. } => {
            paragraphs.first().map(|p| p.line_spacing).unwrap_or(1.0)
        }
        _ => panic!("expected text object"),
    };
    assert!(
        (course_ls - ls_before).abs() < 1e-3,
        "course line_spacing must stay {ls_before}, got {course_ls}"
    );
    let (ls_after, _, _, _) = drawn_text_paragraph(&h, &obj_id);
    assert!(
        (ls_after - ls_before).abs() < 1e-3,
        "canvas line_spacing must restore to {ls_before}, got {ls_after}"
    );
}

#[test]
fn m90c_s2_ribbon_paragraph_preview_mixed_selection_and_layer() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1600.0, 1200.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    let slide_id = h.editor.selection.slide.clone();
    let text_id = add_text_and_select(&mut h, "Mixed line 1\nMixed line 2", 20.0);
    let shape_id = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#3B82F6" },
                "frame": { "x": 450.0, "y": 100.0, "w": 140.0, "h": 80.0 }
            }),
        )
        .expect("add textless shape")["id"]
        .as_str()
        .expect("shape id")
        .to_owned();

    // Multi-select text box + textless shape.
    h.editor.selection.object = Some(text_id.clone());
    h.editor.selection.also = vec![shape_id];
    h.idle_frame();
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();

    // The button is drawn by hand, so it is found by its name instead of its glyph.
    let ls_btn = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Line Spacing"))
        .map(|w| w.bounds.center())
        .expect("Line Spacing ribbon button");
    h.click_at(ls_btn);
    h.idle_frame();
    h.idle_frame();

    let exactly_label = h
        .find_text("Exactly")
        .expect("Exactly label in ribbon menu");
    let exactly_field = pos2(exactly_label.x + 60.0, exactly_label.y);
    let undo_before = h.editor.session.undo_len();
    let end_pos = begin_drag_without_release(&mut h, exactly_field, 24.0, 6);
    assert!(
        h.editor.ui.drag_preview.is_active(),
        "ribbon Exactly preview must stay active on mixed selection"
    );
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let (_, lh_mid, _, _) = drawn_text_paragraph(&h, &text_id);
    assert!(
        matches!(lh_mid, Some(coursecraft_course::LineHeight::Exactly(v)) if v > 25.0),
        "mixed selection must preview line_height on text box, got {lh_mid:?}"
    );
    release_drag(&mut h, end_pos);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);

    // Now test a text box on a slide layer.
    let layer_id = h
        .editor
        .run(
            "layer.add",
            serde_json::json!({ "slide": slide_id, "name": "Layer 1" }),
        )
        .expect("add layer")["id"]
        .as_str()
        .expect("layer id")
        .to_owned();
    let layer_text_id = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "layer": layer_id,
                "kind": {
                    "type": "text",
                    "text": "Layer text\nSecond line",
                    "style": { "font": "Inter", "size": 20.0, "color": "#111111" }
                },
                "frame": { "x": 100.0, "y": 260.0, "w": 260.0, "h": 100.0 }
            }),
        )
        .expect("add layer text")["id"]
        .as_str()
        .expect("layer text id")
        .to_owned();
    h.editor.selection.layer = Some(layer_id);
    h.editor.selection.object = Some(layer_text_id.clone());
    h.editor.selection.also.clear();
    h.idle_frame();
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();

    let ls_btn = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Line Spacing"))
        .map(|w| w.bounds.center())
        .expect("Line Spacing ribbon button");
    h.click_at(ls_btn);
    h.idle_frame();
    h.idle_frame();

    let exactly_label = h
        .find_text("Exactly")
        .expect("Exactly label in ribbon menu");
    let exactly_field = pos2(exactly_label.x + 60.0, exactly_label.y);
    let undo_layer_before = h.editor.session.undo_len();
    let end_layer = begin_drag_without_release(&mut h, exactly_field, 24.0, 6);
    assert!(
        h.editor.ui.drag_preview.is_active(),
        "ribbon Exactly preview must work on slide layer text object"
    );
    assert_eq!(h.editor.session.undo_len(), undo_layer_before);
    let (_, layer_lh_mid, _, _) = drawn_text_paragraph(&h, &layer_text_id);
    assert!(
        matches!(layer_lh_mid, Some(coursecraft_course::LineHeight::Exactly(v)) if v > 25.0),
        "layer text box must preview line_height, got {layer_lh_mid:?}"
    );
    release_drag(&mut h, end_layer);
}

#[test]
fn m90c_s2_ribbon_numbering_escape_discards_temp_value() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1600.0, 1200.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    let obj_id = add_text_and_select(&mut h, "Item A\nItem B", 20.0);
    h.editor.ui.ribbon.tab = "home";
    h.idle_frame();

    let num_icon = h
        .find_icon_last(coursecraft_render::Icon::ListNumbers)
        .expect("Numbering ribbon button");
    let arrow = pos2(num_icon.x + 18.0, num_icon.y);
    h.click_at(arrow);
    h.idle_frame();
    h.idle_frame();

    let start_label = h.find_text("Start at").expect("Start at label in menu");
    let start_field = pos2(start_label.x + 60.0, start_label.y);
    let undo_before = h.editor.session.undo_len();

    let end_pos = begin_drag_without_release(&mut h, start_field, 40.0, 6);
    assert!(h.editor.ui.drag_preview.is_active());
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let (_, _, list_mid, start_mid) = drawn_text_paragraph(&h, &obj_id);
    assert_eq!(list_mid, coursecraft_course::ListKind::Number);
    assert!(
        start_mid.is_some_and(|n| n > 1),
        "Start at drag must preview start_at > 1, got {start_mid:?}"
    );

    h.press(Key::Escape, Modifiers::NONE);
    release_drag(&mut h, end_pos);
    assert_eq!(h.editor.session.undo_len(), undo_before);

    // Reopen the Numbering menu and verify the stale dragged value was discarded.
    h.click_at(arrow);
    h.idle_frame();
    h.idle_frame();
    let start_label_2 = h
        .find_text("Start at")
        .expect("Start at label after reopen");
    let field_rect = egui::Rect::from_min_max(
        pos2(start_label_2.x + 20.0, start_label_2.y - 14.0),
        pos2(start_label_2.x + 140.0, start_label_2.y + 14.0),
    );
    assert!(
        h.find_text_in("1", field_rect).is_some(),
        "reopened Start at field must show original value 1, not the cancelled drag value"
    );
    // Clicking in and away must not commit the cancelled value.
    h.click_at(pos2(start_label_2.x + 60.0, start_label_2.y));
    h.idle_frame();
    h.click_at(pos2(20.0, 20.0));
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before,
        "blurring reopened Start at field without editing must not commit"
    );
}

#[test]
fn m90c_s2_drag_back_to_original_clears_stale_preview() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let obj_id = add_text_and_select(&mut h, "Return to origin", 20.0);
    let field = field_pos_in_inspector(&mut h, "Font size");

    let (size_before, _, _) = drawn_text_item(&h, &obj_id);
    assert!((size_before - 20.0).abs() < 1e-3);

    // Drag right to > 25 without releasing.
    let mid_pos = begin_drag_without_release(&mut h, field, 24.0, 6);
    let (size_mid, _, _) = drawn_text_item(&h, &obj_id);
    assert!(
        size_mid > 25.0,
        "expected dragged font size > 25, got {size_mid}"
    );
    assert!(h.editor.ui.drag_preview.is_active());

    // Drag back without releasing until props.text_size returns to 20.0.
    let mut cur_x = mid_pos.x;
    for _ in 0..80 {
        let diff = h.editor.ui.properties.text_size - 20.0;
        if diff.abs() < 1e-3 {
            break;
        }
        cur_x -= diff.signum() * diff.abs().min(1.0);
        h.frame(vec![Event::PointerMoved(pos2(cur_x, field.y))]);
    }
    h.idle_frame();

    assert!(
        (h.editor.ui.properties.text_size - 20.0).abs() < 1e-3,
        "expected props.text_size back at 20.0, got {}",
        h.editor.ui.properties.text_size
    );
    let (size_back, _, _) = drawn_text_item(&h, &obj_id);
    assert!(
        (size_back - 20.0).abs() < 1e-3,
        "dragging back to original must immediately clear stale preview: expected 20.0, got {size_back}"
    );
    assert!(
        !h.editor.ui.drag_preview.is_active(),
        "drag preview must clear when value returns to original"
    );

    release_drag(&mut h, pos2(cur_x, field.y));
}

fn drawn_item(h: &TestHarness, obj_id: &str) -> coursecraft_render::DrawItem {
    h.editor
        .ui
        .canvas_compose_cache
        .items()
        .iter()
        .find(|item| matches!(&item.hit, Hit::Object(id) if id == obj_id))
        .cloned()
        .expect("drawn item in canvas_compose_cache")
}

fn add_image_and_select(h: &mut TestHarness) -> String {
    h.editor.media.push(
        "assets/photo.png".to_owned(),
        std::sync::Arc::from([0_u8; 4]),
    );
    let slide_id = h.editor.selection.slide.clone();
    let res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "kind": {
                    "type": "image",
                    "src": "assets/photo.png",
                    "alt": "Photo"
                },
                "frame": { "x": 100.0, "y": 100.0, "w": 240.0, "h": 160.0 }
            }),
        )
        .expect("add image object");
    let obj_id = res["id"].as_str().expect("object id").to_owned();
    h.editor.selection.object = Some(obj_id.clone());
    h.idle_frame();
    h.idle_frame();
    obj_id
}

#[test]
fn m90c_s3_frame_xywh_drag_previews_live_commits_once_and_escape_restores() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let obj_id = add_shape_with_shadow_outline_and_select(&mut h);
    let _ = field_pos_in_inspector(&mut h, "Position");
    let field = h
        .editor
        .ui
        .properties
        .frame_x_rect
        .expect("frame_x_rect")
        .center();

    let x_before = drawn_item(&h, &obj_id).rect.min.x;
    assert!((x_before - 120.0).abs() < 1e-3);
    let undo_before = h.editor.session.undo_len();

    let end_pos = begin_drag_without_release(&mut h, field, 30.0, 6);
    assert!(h.editor.ui.drag_preview.is_active());
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let x_mid = drawn_item(&h, &obj_id).rect.min.x;
    assert!(
        x_mid > x_before + 1.0,
        "Frame X drag must shift DrawItem.rect.min.x before release: before={x_before}, mid={x_mid}"
    );

    release_drag(&mut h, end_pos);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let x_committed = drawn_item(&h, &obj_id).rect.min.x;
    assert!((x_committed - x_mid).abs() < 1.5);

    // Second drag + Escape must restore and add 0 undo steps.
    let undo_after_commit = h.editor.session.undo_len();
    let esc_end = begin_drag_without_release(&mut h, field, 25.0, 5);
    assert!(drawn_item(&h, &obj_id).rect.min.x > x_committed + 1.0);
    h.press(Key::Escape, Modifiers::NONE);
    release_drag(&mut h, esc_end);
    assert_eq!(h.editor.session.undo_len(), undo_after_commit);
    assert!((drawn_item(&h, &obj_id).rect.min.x - x_committed).abs() < 1e-3);
}

#[test]
fn m90c_s3_rotation_and_opacity_drag_previews_live_commits_once_and_escape_restores() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let obj_id = add_shape_with_shadow_outline_and_select(&mut h);

    // Opacity slider drag -> live preview -> commit once -> Escape restores.
    let _ = field_pos_in_inspector(&mut h, "Opacity");
    let op_rect = h.editor.ui.properties.opacity_rect.expect("opacity_rect");
    let op_start = pos2(op_rect.min.x + 24.0, op_rect.center().y);
    let undo_before_op = h.editor.session.undo_len();

    let end_op = begin_drag_without_release(&mut h, op_start, 20.0, 6);
    assert!(
        h.editor.ui.drag_preview.is_active(),
        "Opacity drag_preview not active; op_rect={op_rect:?}, panel={:?}",
        h.right_panel_rect()
    );
    assert_eq!(h.editor.session.undo_len(), undo_before_op);
    let op_mid = drawn_item(&h, &obj_id).opacity;
    assert!(
        op_mid < 0.99,
        "Opacity drag must reduce DrawItem.opacity before release, got {op_mid}"
    );

    release_drag(&mut h, end_op);
    assert_eq!(h.editor.session.undo_len(), undo_before_op + 1);
    let op_committed = drawn_item(&h, &obj_id).opacity;

    let esc_op = begin_drag_without_release(&mut h, end_op, 15.0, 5);
    h.press(Key::Escape, Modifiers::NONE);
    release_drag(&mut h, esc_op);
    assert_eq!(h.editor.session.undo_len(), undo_before_op + 1);
    assert!((drawn_item(&h, &obj_id).opacity - op_committed).abs() < 1e-3);

    let _ = field_pos_in_inspector(&mut h, "Rotation");
    let rot_field = h
        .editor
        .ui
        .properties
        .rotation_rect
        .expect("rotation_rect")
        .center();

    let undo_before = h.editor.session.undo_len();
    let end_rot = begin_drag_without_release(&mut h, rot_field, 30.0, 6);
    assert!(h.editor.ui.drag_preview.is_active());
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let rot_mid = drawn_item(&h, &obj_id).rotation;
    assert!(
        rot_mid > 1.0,
        "Rotation drag must update DrawItem.rotation before release, got {rot_mid}"
    );

    release_drag(&mut h, end_rot);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);

    // Drag Rotation again and press Escape -> restores committed rotation.
    let rot_committed = drawn_item(&h, &obj_id).rotation;
    let esc_rot = begin_drag_without_release(&mut h, rot_field, 25.0, 5);
    assert!(drawn_item(&h, &obj_id).rotation > rot_committed + 1.0);
    h.press(Key::Escape, Modifiers::NONE);
    release_drag(&mut h, esc_rot);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    assert!((drawn_item(&h, &obj_id).rotation - rot_committed).abs() < 1e-3);
}

#[test]
fn m90c_s3_size_panel_width_and_scale_live_preview() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        docked: true,
        ..Default::default()
    });
    let obj_id = add_shape_with_shadow_outline_and_select(&mut h);
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Properties,
        Some(crate::panels::Section::ObjectSize),
    );
    h.idle_frame();
    h.idle_frame();

    let rect = h
        .editor
        .ui
        .dock
        .rect(crate::dock::Panel::Properties)
        .expect("Properties panel rect");
    let w_label = h.scroll_right_panel_to("W").expect("W label");
    assert!(rect.contains(w_label));
    let w_field = pos2(w_label.x + 45.0, w_label.y);
    let w_before = drawn_item(&h, &obj_id).rect.width();
    let undo_before = h.editor.session.undo_len();

    let end_w = begin_drag_without_release(&mut h, w_field, 30.0, 6);
    assert!(h.editor.ui.drag_preview.is_active());
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let w_mid = drawn_item(&h, &obj_id).rect.width();
    assert!(
        w_mid > w_before + 1.0,
        "Size and Position width drag must widen DrawItem.rect before release: before={w_before}, mid={w_mid}"
    );
    release_drag(&mut h, end_w);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
}

#[test]
fn m90c_s3_size_panel_scale_live_preview() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        docked: true,
        ..Default::default()
    });
    let obj_id = add_shape_with_shadow_outline_and_select(&mut h);
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Properties,
        Some(crate::panels::Section::ObjectSize),
    );
    h.idle_frame();
    h.idle_frame();

    let rect = h
        .editor
        .ui
        .dock
        .rect(crate::dock::Panel::Properties)
        .expect("Properties panel rect");
    let sw_label = h
        .scroll_right_panel_to("Scale width")
        .expect("Scale width label");
    let sw_field = pos2(rect.min.x + 150.0, sw_label.y);
    let w_before = drawn_item(&h, &obj_id).rect.width();
    let undo_before_scale = h.editor.session.undo_len();

    let end_sw = begin_drag_without_release(&mut h, sw_field, 30.0, 6);
    assert!(h.editor.ui.drag_preview.is_active());
    assert_eq!(h.editor.session.undo_len(), undo_before_scale);
    let w_scale_mid = drawn_item(&h, &obj_id).rect.width();
    assert!(
        w_scale_mid > w_before + 1.0,
        "Scale width drag must widen DrawItem.rect before release: before={w_before}, mid={w_scale_mid}"
    );
    release_drag(&mut h, end_sw);
    assert_eq!(h.editor.session.undo_len(), undo_before_scale + 1);
}

#[test]
fn m90c_s3_picture_brightness_and_3d_tilt_live_preview() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let obj_id = add_image_and_select(&mut h);

    let bright_field = field_pos_in_inspector(&mut h, "Brightness");
    let undo_before = h.editor.session.undo_len();
    let end_b = begin_drag_without_release(&mut h, bright_field, 25.0, 5);
    assert!(h.editor.ui.drag_preview.is_active());
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let visual_mid = drawn_item(&h, &obj_id).visual;
    let has_adjust = matches!(
        visual_mid,
        Visual::Image {
            adjust: Some(_),
            ..
        }
    );
    assert!(
        has_adjust,
        "Brightness drag must update Visual::Image.adjust before release, got {visual_mid:?}"
    );
    release_drag(&mut h, end_b);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);

    let tilt_field = field_pos_in_inspector(&mut h, "3-D tilt");
    let undo_before_tilt = h.editor.session.undo_len();
    let end_t = begin_drag_without_release(&mut h, tilt_field, 20.0, 5);
    assert!(h.editor.ui.drag_preview.is_active());
    assert_eq!(h.editor.session.undo_len(), undo_before_tilt);
    let tilt_mid = match drawn_item(&h, &obj_id).visual {
        Visual::Image {
            effect_3d: Some(e), ..
        } => e.rot_x,
        _ => 0.0,
    };
    assert!(
        tilt_mid > 0.5,
        "3-D tilt drag must update Visual::Image.effect_3d.rot_x before release, got {tilt_mid}"
    );

    h.press(Key::Escape, Modifiers::NONE);
    release_drag(&mut h, end_t);
    assert_eq!(h.editor.session.undo_len(), undo_before_tilt);
    let tilt_after_esc = match drawn_item(&h, &obj_id).visual {
        Visual::Image {
            effect_3d: Some(e), ..
        } => e.rot_x,
        _ => 0.0,
    };
    assert!(
        tilt_after_esc.abs() < 1e-3,
        "Escape must restore 3-D tilt to 0.0, got {tilt_after_esc}"
    );
}

#[test]
fn m90c_s3_state_scale_and_multi_select_rotation_live_preview() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    h.editor.set_layout_prefs(&crate::dock::LayoutPrefs {
        docked: true,
        ..Default::default()
    });
    let slide_id = h.editor.selection.slide.clone();
    let obj_id = add_shape_with_shadow_outline_and_select(&mut h);
    h.editor
        .run(
            "object.add_state",
            serde_json::json!({
                "slide": slide_id,
                "object": obj_id,
                "state": { "name": "Hover" }
            }),
        )
        .expect("add Hover state");
    h.editor.enter_edit_state(&slide_id, &obj_id, "Hover");
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Properties,
        Some(crate::panels::Section::ObjectSize),
    );
    h.idle_frame();
    h.idle_frame();

    let rect = h
        .editor
        .ui
        .dock
        .rect(crate::dock::Panel::Properties)
        .expect("Properties panel rect");
    let scale_label = h.scroll_right_panel_to("Scale").expect("State Scale label");
    let scale_field = pos2(rect.min.x + 150.0, scale_label.y);
    let w_before = drawn_item(&h, &obj_id).rect.width();
    let undo_before = h.editor.session.undo_len();

    let end_scale = begin_drag_without_release(&mut h, scale_field, 25.0, 5);
    assert!(h.editor.ui.drag_preview.is_active());
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let w_mid = drawn_item(&h, &obj_id).rect.width();
    assert!(
        w_mid > w_before + 1.0,
        "State Scale drag must scale DrawItem.rect before release: before={w_before}, mid={w_mid}"
    );
    release_drag(&mut h, end_scale);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);

    h.editor.exit_edit_state();
    let obj_id_2 = add_shape_with_shadow_outline_and_select(&mut h);
    h.editor.selection.object = Some(obj_id.clone());
    h.editor.selection.also = vec![obj_id_2.clone()];
    h.idle_frame();
    h.idle_frame();

    let rot_field = field_pos_in_inspector(&mut h, "Rotation");
    let undo_before_multi = h.editor.session.undo_len();
    let end_rot = begin_drag_without_release(&mut h, rot_field, 25.0, 5);
    assert!(h.editor.ui.drag_preview.is_active());
    assert_eq!(h.editor.session.undo_len(), undo_before_multi);
    assert!(drawn_item(&h, &obj_id).rotation > 1.0);
    assert!(drawn_item(&h, &obj_id_2).rotation > 1.0);
    release_drag(&mut h, end_rot);
    assert_eq!(h.editor.session.undo_len(), undo_before_multi + 1);
}

#[cfg(debug_assertions)]
#[test]
fn m90c_s3_live_drag_preview_does_zero_full_course_clones() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let _ = h
        .editor
        .run("slide.add", serde_json::json!({ "title": "Slide 2" }));
    let _ = h
        .editor
        .run("slide.add", serde_json::json!({ "title": "Slide 3" }));
    let obj_id = add_shape_with_shadow_outline_and_select(&mut h);
    let _ = field_pos_in_inspector(&mut h, "Position");
    let field = h
        .editor
        .ui
        .properties
        .frame_x_rect
        .expect("frame_x_rect")
        .center();

    let clones_before = coursecraft_engine::test_counts::full_course_clones();
    let end_pos = begin_drag_without_release(&mut h, field, 30.0, 5);
    assert!(h.editor.ui.drag_preview.is_active());
    assert!(drawn_item(&h, &obj_id).rect.min.x > 120.0);
    let clones_during = coursecraft_engine::test_counts::full_course_clones();
    assert_eq!(
        clones_during - clones_before,
        0,
        "live drag preview must do 0 full-course clones"
    );
    release_drag(&mut h, end_pos);
}

#[test]
fn m90c_s3_multi_select_mixed_text_size_escape_restores_mixed_state() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let id_a = add_text_and_select(&mut h, "Small", 16.0);
    let id_b = add_text_and_select(&mut h, "Large", 32.0);
    h.editor.selection.object = Some(id_a.clone());
    h.editor.selection.also = vec![id_b.clone()];
    h.idle_frame();
    h.idle_frame();

    assert!(
        h.editor.ui.properties.multi_text_size_mixed,
        "expected mixed text size state before drag"
    );
    assert!(h.editor.ui.properties.multi_text_size.is_empty());

    let panel = h.right_panel_rect();
    let style_pos = h
        .find_text_in("Style", panel)
        .expect("Style label in multi-select Text section");
    let text_section = egui::Rect::from_min_max(pos2(panel.min.x, style_pos.y + 8.0), panel.max);
    let size_pos = h
        .find_text_in("Size", text_section)
        .expect("Text Size label in multi-select Text section");
    let field = pos2(panel.min.x + 150.0, size_pos.y);
    let undo_before = h.editor.session.undo_len();

    let end_pos = begin_drag_without_release(&mut h, field, 24.0, 6);
    assert!(h.editor.ui.drag_preview.is_active());
    assert_eq!(h.editor.session.undo_len(), undo_before);

    h.press(Key::Escape, Modifiers::NONE);
    release_drag(&mut h, end_pos);

    assert_eq!(h.editor.session.undo_len(), undo_before);
    assert!(
        h.editor.ui.properties.multi_text_size_mixed,
        "Escape must restore multi_text_size_mixed = true"
    );
    assert!(
        h.editor.ui.properties.multi_text_size.is_empty(),
        "Escape must restore empty multi_text_size buffer, got {:?}",
        h.editor.ui.properties.multi_text_size
    );
    let (size_a, _, _) = drawn_text_item(&h, &id_a);
    let (size_b, _, _) = drawn_text_item(&h, &id_b);
    assert!((size_a - 16.0).abs() < 1e-3, "got {size_a}");
    assert!((size_b - 32.0).abs() < 1e-3, "got {size_b}");
}

#[test]
fn m90c_s3_path_dash_length_drag_previews_live_and_escape_restores() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let slide_id = h.editor.selection.slide.clone();
    let res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "kind": {
                    "type": "path",
                    "points": [
                        { "x": 0.0, "y": 0.5 },
                        { "x": 1.0, "y": 0.5 }
                    ],
                    "outline": {
                        "color": "#1E293B",
                        "width": 4.0,
                        "dash": "dash"
                    }
                },
                "frame": { "x": 100.0, "y": 150.0, "w": 240.0, "h": 40.0 }
            }),
        )
        .expect("add dashed path");
    let path_id = res["id"].as_str().expect("path id").to_owned();
    h.editor.selection.object = Some(path_id.clone());
    h.idle_frame();
    h.idle_frame();

    let drawn_dash_len = |h: &TestHarness| -> f32 {
        match drawn_item(h, &path_id).visual {
            Visual::Path(p) => p
                .outline
                .as_ref()
                .and_then(|o| o.dash_pattern.as_ref())
                .and_then(|pat| pat.first().copied())
                .unwrap_or(3.0),
            other => panic!("expected Visual::Path, got {other:?}"),
        }
    };

    let field = field_pos_in_inspector(&mut h, "Dash length");
    let dash_before = drawn_dash_len(&h);
    let undo_before = h.editor.session.undo_len();

    let end_pos = begin_drag_without_release(&mut h, field, 30.0, 6);
    assert!(
        h.editor.ui.drag_preview.is_active(),
        "Path Dash length drag must activate live drag preview"
    );
    assert_eq!(h.editor.session.undo_len(), undo_before);
    let dash_mid = drawn_dash_len(&h);
    assert!(
        dash_mid > dash_before + 0.5,
        "Path Dash length must update drawn dash pattern before release: before={dash_before}, mid={dash_mid}"
    );

    release_drag(&mut h, end_pos);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let dash_committed = drawn_dash_len(&h);
    assert!((dash_committed - dash_mid).abs() < 1e-3);

    let esc_end = begin_drag_without_release(&mut h, field, 30.0, 6);
    assert!(drawn_dash_len(&h) > dash_committed + 0.5);
    h.press(Key::Escape, Modifiers::NONE);
    release_drag(&mut h, esc_end);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    let dash_restored = drawn_dash_len(&h);
    assert!(
        (dash_restored - dash_committed).abs() < 1e-3,
        "Escape must restore Path dash length to {dash_committed}, got {dash_restored}"
    );
}

#[test]
fn m90c_s3_contextual_table_size_single_row_does_not_push_noop_undo() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1600.0, 1200.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    let slide_id = h.editor.selection.slide.clone();
    let res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "kind": {
                    "type": "table",
                    "columns": [0.5, 0.5],
                    "rows": [
                        {
                            "height": 1.0,
                            "cells": [
                                { "text": "A" },
                                { "text": "B" }
                            ]
                        }
                    ]
                },
                "frame": { "x": 100.0, "y": 100.0, "w": 300.0, "h": 80.0 }
            }),
        )
        .expect("add 1-row table");
    let tbl_id = res["id"].as_str().expect("table id").to_owned();
    h.editor.selection.object = Some(tbl_id);
    h.editor.ui.table_cell = Some((0, 0));
    h.idle_frame();
    h.editor.ui.ribbon.tab = "table_layout";
    h.idle_frame();
    h.idle_frame();

    let ribbon_rect = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1600.0, 180.0));
    let height_label = h
        .find_text_in("Height", ribbon_rect)
        .expect("Height label in Table Tools Layout ribbon");
    let field = pos2(height_label.x + 48.0, height_label.y);
    let undo_before = h.editor.session.undo_len();

    let end_pos = begin_drag_without_release(&mut h, field, 24.0, 5);
    assert!(
        !h.editor.ui.drag_preview.is_active(),
        "1-row table Height drag must not activate preview"
    );
    release_drag(&mut h, end_pos);
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before,
        "1-row table Height drag must not push a no-op undo entry"
    );
    assert!(!h.editor.ui.drag_preview.is_active());

    // Sanity check: the 2-column Width field in the same group still previews and commits.
    let width_label = h
        .find_text_in("Width", ribbon_rect)
        .expect("Width label in Table Tools Layout ribbon");
    let width_field = pos2(width_label.x + 48.0, width_label.y);
    let end_w = begin_drag_without_release(&mut h, width_field, 24.0, 5);
    assert!(
        h.editor.ui.drag_preview.is_active(),
        "2-column table Width drag must activate live preview"
    );
    release_drag(&mut h, end_w);
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
}

#[test]
fn m90c_s3_drag_back_to_original_clears_preview_and_avoids_noop_commit() {
    let mut h = TestHarness::new_with_size(minimal_course(), (1280.0, 1400.0));
    let id_a = add_shape_with_shadow_outline_and_select(&mut h);
    let id_b = add_shape_with_shadow_outline_and_select(&mut h);
    h.editor.selection.object = Some(id_a.clone());
    h.editor.selection.also = vec![id_b.clone()];
    h.idle_frame();
    h.idle_frame();

    let rot_field = field_pos_in_inspector(&mut h, "Rotation");
    let undo_before = h.editor.session.undo_len();

    // Drag right away from 0° without releasing.
    let mid_pos = begin_drag_without_release(&mut h, rot_field, 25.0, 5);
    assert!(h.editor.ui.drag_preview.is_active());
    assert!(drawn_item(&h, &id_a).rotation > 1.0);
    assert!(drawn_item(&h, &id_b).rotation > 1.0);

    // Drag back to 0° without releasing.
    let mut cur_x = mid_pos.x;
    for _ in 0..80 {
        if h.editor.ui.properties.rotation.abs() < 1e-3 {
            break;
        }
        cur_x -= 1.0;
        h.frame(vec![Event::PointerMoved(pos2(cur_x, rot_field.y))]);
    }
    h.idle_frame();

    assert!(
        h.editor.ui.properties.rotation.abs() < 1e-3,
        "expected rotation back at 0.0, got {}",
        h.editor.ui.properties.rotation
    );
    assert!(
        !h.editor.ui.drag_preview.is_active(),
        "dragging back to original must clear live preview"
    );
    assert!(drawn_item(&h, &id_a).rotation.abs() < 1e-3);
    assert!(drawn_item(&h, &id_b).rotation.abs() < 1e-3);

    release_drag(&mut h, pos2(cur_x, rot_field.y));
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before,
        "releasing after dragging back to original must not push a no-op undo step"
    );
}
