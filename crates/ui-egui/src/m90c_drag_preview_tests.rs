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
    for _ in 0..8 {
        if let Some(label_pos) = h.find_text_in(label, panel) {
            return pos2(panel.min.x + 150.0, label_pos.y);
        }
        h.scroll_over(panel.center(), -200.0);
        h.idle_frame();
    }
    panic!("label '{label}' not found in inspector");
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
    let obj_id = add_text_and_select(&mut h, "Spacing", 20.0);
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
    crate::panels::open_at(
        &mut h.editor,
        crate::dock::Panel::Text,
        Some(crate::panels::Section::Paragraph),
    );
    h.idle_frame();
    h.idle_frame();
    h.idle_frame();

    let label_pos = h
        .find_text("Space before")
        .expect("Space before label in Text panel");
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
