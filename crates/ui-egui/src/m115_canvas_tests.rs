//! Tests for canvas, timeline and keyboard behaviour: the selection box, paragraph marks, the
//! timeline's fixed scale, resizing with the keyboard and typing straight into objects.

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, Object, ObjectKind};
use egui::{Event, Key, Modifiers, Pos2, vec2};
use serde_json::{Value, json};

/// A course of one slide holding `objects`.
fn course(objects: Value) -> Course {
    serde_json::from_value(json!({
        "schema_version": 1, "id": "test", "title": "Test",
        "slide_size": {"w": 1280, "h": 720},
        "scenes": [{"id": "scene", "title": "Scene", "slides": [{
            "id": "slide", "title": "Slide", "duration_ms": 5000, "objects": objects
        }]}]
    }))
    .expect("course")
}

fn rectangle(id: &str, x: f32, y: f32, w: f32, h: f32) -> Value {
    json!({
        "id": id, "name": id,
        "kind": {"type": "shape", "shape": "rectangle", "fill": "#336699"},
        "frame": {"x": x, "y": y, "w": w, "h": h}
    })
}

fn harness(objects: Value) -> TestHarness {
    let mut h = TestHarness::new(course(objects));
    h.editor.selection.slide = "slide".into();
    h.idle_frame();
    h.idle_frame();
    h
}

/// The screen position of a point on the slide.
fn at(h: &TestHarness, x: f32, y: f32) -> Pos2 {
    let slide = h.editor.ui.last_slide_rect.expect("slide rect");
    slide.min + vec2(x, y) * (slide.width() / 1280.0)
}

fn object<'a>(h: &'a TestHarness, id: &str) -> &'a Object {
    h.editor
        .session
        .course
        .slide("slide")
        .and_then(|slide| slide.object(id))
        .map(|(object, _)| object)
        .expect("object")
}

fn size(h: &TestHarness, id: &str) -> (f32, f32) {
    let frame = object(h, id).frame;
    (frame.w, frame.h)
}

#[test]
fn a_selection_box_drawn_upwards_takes_only_what_is_inside() {
    let mut h = harness(json!([
        rectangle("inside", 200.0, 200.0, 100.0, 100.0),
        rectangle("touched", 500.0, 200.0, 400.0, 100.0),
    ]));
    let (top, bottom) = (at(&h, 150.0, 150.0), at(&h, 600.0, 400.0));
    h.drag_by(top, bottom - top, 4, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.selection.contains("inside"));
    assert!(
        h.editor.selection.contains("touched"),
        "down: touched is enough"
    );

    h.drag_by(bottom, top - bottom, 4, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.selection.contains("inside"));
    assert!(
        !h.editor.selection.contains("touched"),
        "up: fully inside only"
    );

    // Only up and down count, not left and right.
    let (left, right) = (at(&h, 150.0, 400.0), at(&h, 600.0, 150.0));
    h.drag_by(right, left - right, 4, Modifiers::NONE);
    h.idle_frame();
    assert!(h.editor.selection.contains("touched"));
}

fn timeline_harness(objects: Value) -> TestHarness {
    let mut h = harness(objects);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.idle_frame();
    h.idle_frame();
    h
}

#[test]
fn the_fixed_scale_keeps_a_second_as_long_on_every_slide() {
    let mut h = timeline_harness(json!([rectangle("a", 100.0, 100.0, 200.0, 100.0)]));
    h.press(Key::Num1, Modifiers::ALT);
    h.idle_frame();
    assert!(h.editor.ui.timeline_scale.fixed);
    let five_s = h.editor.ui.timeline.object_bar_rects["a"].width();
    assert!(
        (five_s - 500.0).abs() < 2.0,
        "100 points a second: {five_s}"
    );
    h.editor
        .run(
            "slide.update",
            json!({"slide": "slide", "duration_ms": 2000}),
        )
        .expect("shorter");
    h.idle_frame();
    h.idle_frame();
    let two_s = h.editor.ui.timeline.object_bar_rects["a"].width();
    assert!((two_s - 200.0).abs() < 2.0, "{two_s}");
    assert_eq!(h.editor.ui.timeline.scroll_x, 0.0);

    // Zooming out goes past the whole slide, and is asked to be kept once it rests.
    let bar = h.editor.ui.timeline.object_bar_rects["a"].center();
    h.frame(vec![Event::PointerMoved(bar)]);
    h.frame(vec![Event::Zoom(0.5)]);
    let requests = h.idle_frame();
    assert!((h.editor.ui.timeline_scale.points_per_s - 50.0).abs() < 1.0);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, crate::EditorRequest::SetTimelineScale(scale) if scale.fixed))
    );

    h.press(Key::Num0, Modifiers::ALT);
    h.idle_frame();
    assert!(!h.editor.ui.timeline_scale.fixed);
    assert_eq!(h.editor.ui.timeline.zoom, 1.0);
}

#[test]
fn ctrl_arrows_resize_every_selected_object_in_one_undo_step() {
    let mut h = harness(json!([
        rectangle("a", 100.0, 100.0, 200.0, 100.0),
        rectangle("b", 500.0, 100.0, 5.0, 100.0),
        rectangle("locked", 700.0, 100.0, 50.0, 50.0),
    ]));
    h.editor.run(
        "object.lock",
        json!({"slide": "slide", "object": "locked", "locked": true}),
    );
    h.editor.selection.set_many(["a", "b", "locked"]);
    h.idle_frame();
    let undo = h.editor.session.undo_len();
    h.press(Key::ArrowRight, Modifiers::COMMAND);
    assert_eq!(size(&h, "a"), (201.0, 100.0));
    assert_eq!(size(&h, "b"), (6.0, 100.0));
    assert_eq!(size(&h, "locked"), (50.0, 50.0));
    assert_eq!(h.editor.session.undo_len(), undo + 1);
    h.idle_frame();
    h.press(Key::ArrowDown, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(size(&h, "a"), (201.0, 110.0));
    h.idle_frame();
    h.press(Key::ArrowLeft, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(size(&h, "a"), (191.0, 110.0));
    assert_eq!(size(&h, "b"), (4.0, 110.0), "never under the least size");
    let frame = object(&h, "a").frame;
    assert_eq!((frame.x, frame.y), (100.0, 100.0), "the corner stays");
}

fn text_box(id: &str, text: &str) -> Value {
    json!({
        "id": id, "name": id, "kind": {"type": "text", "text": text},
        "frame": {"x": 100, "y": 100, "w": 600, "h": 80}
    })
}

fn style_of(h: &TestHarness, id: &str) -> coursecraft_course::TextStyle {
    match &object(h, id).kind {
        ObjectKind::Text { style, runs, .. } => {
            let mut style = style.clone();
            style.bold |= !runs.is_empty() && runs.iter().all(|run| run.bold == Some(true));
            style
        }
        _ => panic!("a text box"),
    }
}

#[test]
fn ctrl_b_on_a_selected_text_box_makes_all_its_text_bold() {
    let mut h = harness(json!([text_box("t", "Some words")]));
    h.editor.selection.set_many(["t"]);
    h.editor.ui.last_active_area = crate::ActiveArea::Canvas;
    h.idle_frame();
    h.press(Key::B, Modifiers::COMMAND);
    assert!(style_of(&h, "t").bold);
    assert!(h.editor.ui.inline_edit.is_none());
}

#[test]
fn ctrl_k_while_typing_keeps_the_text_and_opens_the_search() {
    let mut h = harness(json!([text_box("t", "Some words")]));
    crate::canvas::start_inline_edit(&mut h.editor, "t");
    h.idle_frame();
    h.idle_frame();
    h.press(Key::Home, Modifiers::NONE);
    h.press(Key::K, Modifiers::COMMAND);
    h.idle_frame();
    assert!(h.editor.ui.command_search.open);
    assert!(h.editor.ui.inline_edit.is_none());
    assert!(matches!(&object(&h, "t").kind, ObjectKind::Text { text, .. } if text == "Some words"));
}

fn table(style: Value) -> Value {
    let cell = |text: &str| json!({"text": text});
    json!({
        "id": "t", "name": "Table",
        "kind": {
            "type": "table", "columns": [300, 300], "header_row": true, "style": style,
            "rows": [
                {"height": 60, "cells": [cell("One"), cell("Two")]},
                {"height": 60, "cells": [cell("Three"), cell("Four")]}
            ]
        },
        "frame": {"x": 100, "y": 100, "w": 600, "h": 120}
    })
}

fn cell_text(h: &TestHarness, row: usize, column: usize) -> String {
    match &object(h, "t").kind {
        ObjectKind::Table { rows, .. } => rows[row].cells[column].text.clone(),
        _ => panic!("a table"),
    }
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn typing_around_tab_in_one_frame_loses_no_letter() {
    let mut h = harness(json!([table(Value::Null)]));
    h.editor.selection.set_many(["t"]);
    h.editor.ui.set_table_cell(Some((0, 0)));
    h.editor.ui.last_active_area = crate::ActiveArea::Canvas;
    h.idle_frame();
    // Typing fills the highlighted cell, and no letter acts as a shortcut.
    h.frame(vec![Event::Text("c".into())]);
    assert!(h.editor.ui.inline_edit.is_some());
    h.frame(vec![
        Event::Text("d".into()),
        key(Key::Tab),
        Event::Text("e".into()),
    ]);
    h.frame(vec![Event::Text("f".into()), key(Key::Tab)]);
    h.frame(vec![Event::Text("g".into())]);
    h.idle_frame();
    crate::canvas::commit_inline_edit(&mut h.editor);
    assert_eq!(cell_text(&h, 0, 0), "cd");
    assert_eq!(cell_text(&h, 0, 1), "ef");
    assert_eq!(cell_text(&h, 1, 0), "g");
    assert_eq!(cell_text(&h, 1, 1), "Four");
}

#[test]
fn typing_goes_into_a_shape_just_drawn() {
    let mut h = timeline_harness(json!([]));
    h.editor.ui.placement_tool = Some(crate::PlacementTool::Shape(
        coursecraft_course::ShapeKind::Rectangle,
    ));
    h.idle_frame();
    let start = at(&h, 200.0, 200.0);
    let delta = at(&h, 600.0, 400.0) - start;
    h.drag_by(start, delta, 4, Modifiers::NONE);
    h.idle_frame();
    let id = h.editor.selection.object.clone().expect("the new shape");
    for letter in ["F", " ", "c", "?"] {
        h.frame(vec![Event::Text(letter.into())]);
    }
    crate::canvas::commit_inline_edit(&mut h.editor);
    let text = match &object(&h, &id).kind {
        ObjectKind::Shape { text, .. } => text.as_ref().map(|t| t.text.clone()),
        _ => None,
    };
    assert_eq!(text.as_deref(), Some("F c?"));
    assert!(!h.editor.ui.show_shortcuts_dialog);
}

#[test]
fn a_double_click_on_a_curve_adds_the_point_between_its_neighbours() {
    let mut h = harness(json!([{
        "id": "p", "name": "Curve",
        "kind": {"type": "path", "outline": {"color": "#000000", "width": 2.0},
            "points": [{"x": 0, "y": 0}, {"x": 0.3, "y": 1}, {"x": 0.7, "y": 0}, {"x": 1, "y": 1}],
            "style": "curved"
        },
        "frame": {"x": 200, "y": 200, "w": 600, "h": 200}
    }]));
    crate::canvas::start_path_edit(&mut h.editor, "p");
    h.idle_frame();
    let middle = at(&h, 500.0, 300.0);
    h.double_click_at(middle);
    h.idle_frame();
    let ObjectKind::Path { path, .. } = &object(&h, "p").kind else {
        panic!("a path");
    };
    assert_eq!(path.points.len(), 5);
    assert!((path.points[2].x - 0.5).abs() < 0.05, "{:?}", path.points);
}

#[test]
fn the_shortcuts_list_has_every_shortcut() {
    let listed: Vec<String> = crate::shortcuts::build_shortcut_groups()
        .iter()
        .flat_map(|group| group.items.iter())
        .flat_map(|row| {
            row.shortcut
                .split(" / ")
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    for shortcut in [
        "Ctrl+M",
        "Ctrl+W",
        "Ctrl+B",
        "Ctrl+I",
        "Ctrl+U",
        "Space",
        "Ctrl+Shift+Z",
        "Alt+0",
        "Alt+1",
        "Ctrl+arrow keys",
    ] {
        assert!(
            listed.iter().any(|s| s == shortcut),
            "{shortcut}: {listed:?}"
        );
    }
}
