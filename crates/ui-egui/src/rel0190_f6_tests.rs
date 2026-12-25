//! Release 0.19.0 step f6: colour wheel drag, locked objects, translated labels.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::PropertiesTab;
use crate::dock::Panel;
use crate::panels::{self, Section};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};
use egui::{Event, Key, Modifiers, PointerButton};

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn course(locked_text: bool, locked_path: bool) -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "f6-lock",
        "title": "F6 Lock",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [
                    {
                        "id": "txt1",
                        "locked": locked_text,
                        "frame": { "x": 100.0, "y": 80.0, "w": 400.0, "h": 80.0 },
                        "kind": { "type": "text", "text": "Original words", "fill": "#FF0000" }
                    },
                    {
                        "id": "path1",
                        "locked": locked_path,
                        "frame": { "x": 100.0, "y": 200.0, "w": 200.0, "h": 120.0 },
                        "kind": {
                            "type": "path",
                            "points": [{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 0.0 }, { "x": 0.5, "y": 1.0 }],
                            "closed": true,
                            "outline": { "color": "#000000", "width": 2.0 }
                        }
                    }
                ]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid f6 course")
}

fn harness(locked_text: bool, locked_path: bool, object: &str) -> TestHarness {
    let mut h = TestHarness::new_with_size(course(locked_text, locked_path), (1600.0, 1000.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some(object.to_owned());
    h.inspectors_take_the_right_column();
    frames(&mut h, 3);
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectStyle));
    h.editor
        .ui
        .panels
        .sections
        .set_collapsed(Section::ObjectText, false);
    frames(&mut h, 3);
    h
}

fn text_fill(h: &TestHarness) -> Option<String> {
    match &h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("txt1")
        .expect("text")
        .0
        .kind
    {
        ObjectKind::Text { fill, .. } => fill.as_ref().map(|c| c.0.clone()),
        other => panic!("expected text, got {other:?}"),
    }
}

fn text_body(h: &TestHarness) -> String {
    match &h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("txt1")
        .expect("text")
        .0
        .kind
    {
        ObjectKind::Text { text, .. } => text.clone(),
        other => panic!("expected text, got {other:?}"),
    }
}

/// C9: dragging in the colour wheel for a Text Box Fill keeps the dragged
/// colour on release instead of reverting to the frame-local buffer.
#[test]
fn rel0190_f6_text_fill_colour_wheel_drag_applies_dragged_colour() {
    let mut h = harness(false, false, "txt1");
    // The Fill row's swatch is the colour well nearest the "Fill" label.
    let panel = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");
    let fill_y = h
        .scroll_right_panel_to("Fill")
        .expect("Fill row in Properties");
    frames(&mut h, 2);
    let swatch = h
        .last_widgets
        .iter()
        .filter(|w| w.role == egui::accesskit::Role::ColorWell && panel.contains(w.bounds.center()))
        .min_by_key(|w| ((w.bounds.center().y - fill_y.y).abs() * 100.0) as i32)
        .map(|w| w.bounds.center())
        .expect("Fill colour swatch");
    let undo_before = h.editor.undo_len_for_test();
    h.click_at(swatch);
    frames(&mut h, 2);
    assert_eq!(
        h.editor.undo_len_for_test(),
        undo_before,
        "opening the picker changes nothing"
    );
    // The spectrum folds under More colours, its square right below that line. The taller
    // popup may move, so the line is found again.
    let line = "More colours";
    let more = h.find_text_containing(line).expect("More colours");
    h.click_at(more);
    frames(&mut h, 2);
    let more = h.find_text_containing(line).expect("More colours");
    let start = more + egui::vec2(20.0, 40.0);
    let end = more + egui::vec2(110.0, 100.0);
    h.frame(vec![Event::PointerMoved(start)]);
    h.frame(vec![Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    h.frame(vec![Event::PointerMoved(end)]);
    h.idle_frame();
    assert_eq!(
        h.editor.undo_len_for_test(),
        undo_before,
        "nothing is committed while the pointer is down"
    );
    h.frame(vec![Event::PointerButton {
        pos: end,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    frames(&mut h, 3);
    let fill = text_fill(&h);
    assert!(
        fill.is_some() && fill.as_deref() != Some("#FF0000"),
        "dragged colour applied on release, got {fill:?} (was #FF0000)"
    );
    let _ = panel;
}

fn table_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "f6-table",
        "title": "F6 Table",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "tbl1",
                    "frame": { "x": 100.0, "y": 100.0, "w": 600.0, "h": 300.0 },
                    "kind": {
                        "type": "table",
                        "columns": [0.5, 0.5],
                        "rows": [
                            { "height": 0.5, "cells": [{ "text": "A" }, { "text": "B" }] },
                            { "height": 0.5, "cells": [{ "text": "C" }, { "text": "D" }] }
                        ],
                        "borders": {
                            "outer": { "color": "#1F1F1F", "width": 1 },
                            "inner": { "color": "#1F1F1F", "width": 1 }
                        }
                    }
                }]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid f6 table course")
}

/// C20: the table hint draws through `tl!` under the pseudo locale.
#[test]
fn rel0190_f6_table_hint_draws_through_tl_in_pseudo_locale() {
    let mut h = TestHarness::new_with_size(table_course(), (1600.0, 1000.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("tbl1".to_owned());
    h.inspectors_take_the_right_column();
    h.collapse_sections_except(&[Section::ObjectTable]);
    h.editor.set_language("pseudo");
    frames(&mut h, 3);
    let panel = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");
    assert!(
        h.scroll_right_panel_to("⟦Click a cell to edit its text and fill⟧")
            .is_some(),
        "hint draws through tl! in pseudo locale"
    );
    assert!(
        h.find_text_in("Click a cell to edit its text and fill", panel)
            .is_none(),
        "hint must not stay in English under pseudo locale"
    );
}

/// C20: the Resources editor's Add button draws through `tl!`.
#[test]
fn rel0190_f6_add_resource_draws_through_tl_in_pseudo_locale() {
    let mut h = harness(false, false, "txt1");
    h.editor.selection.object = None;
    h.collapse_sections_except(&[Section::CourseResources]);
    h.editor.set_language("pseudo");
    h.editor.ui.properties_tab = crate::PropertiesTab::Course;
    frames(&mut h, 3);
    panels::open_at(
        &mut h.editor,
        Panel::Properties,
        Some(Section::CourseResources),
    );
    frames(&mut h, 3);
    assert!(
        h.scroll_right_panel_to("⟦Add resource⟧").is_some(),
        "Add resource draws through tl! in pseudo locale"
    );
}

/// C14: a locked text box's text cannot be edited in Properties, and a
/// locked path's Edit points does not enter point editing.
#[test]
fn rel0190_f6_locked_text_and_edit_points_are_disabled() {
    let mut h = harness(true, true, "txt1");
    let panel = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");
    let label = h
        .scroll_right_panel_to("Text content")
        .expect("Text content row");
    frames(&mut h, 2);
    let field = egui::pos2(panel.min.x + 160.0, label.y + 20.0);
    let away = egui::pos2(panel.min.x + 20.0, panel.min.y + 16.0);
    h.set_multiline_field(field, "Changed words", away);
    frames(&mut h, 3);
    assert_eq!(
        text_body(&h),
        "Original words",
        "locked text body must not change from Properties"
    );

    h.editor.selection.object = Some("path1".to_owned());
    frames(&mut h, 3);
    let edit_points = h
        .scroll_right_panel_to("Edit points")
        .expect("Edit points button");
    h.click_at(edit_points);
    frames(&mut h, 3);
    assert!(
        h.editor.ui.path_edit.is_none(),
        "locked path must not enter point editing"
    );
}

#[test]
fn rel0190_f6_locked_table_cell_text_is_disabled_in_properties() {
    let mut course = table_course();
    course.slide_mut("sl1").expect("slide").objects[0].locked = true;
    let mut h = TestHarness::new_with_size(course, (1600.0, 1000.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("tbl1".to_owned());
    h.editor.ui.table_cell = Some((0, 0));
    h.inspectors_take_the_right_column();
    h.collapse_sections_except(&[Section::ObjectTable]);
    frames(&mut h, 3);
    let panel = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");
    let label = h
        .scroll_right_panel_to("Text content")
        .expect("Text content row in Properties > Object > Table");
    frames(&mut h, 2);
    let field = h
        .last_widgets
        .iter()
        .filter(|w| {
            w.role == egui::accesskit::Role::MultilineTextInput && panel.contains(w.bounds.center())
        })
        .min_by_key(|w| ((w.bounds.center().y - label.y).abs() * 100.0) as i32)
        .map(|w| w.bounds.center())
        .expect("Text content multiline field");
    h.set_multiline_field(field, "Changed cell", label);
    frames(&mut h, 3);
    let cell_text = match &h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("tbl1")
        .expect("table")
        .0
        .kind
    {
        ObjectKind::Table { rows, .. } => rows[0].cells[0].text.clone(),
        other => panic!("expected table, got {other:?}"),
    };
    assert_eq!(
        cell_text, "A",
        "locked table cell text must not change from Properties"
    );

    // Sanity check: unlocking lets the same Properties field edit the cell.
    // (The earlier Cmd+A while the field was disabled ran Select All on the
    // canvas, which skips locked objects, so re-select the table and cell.)
    h.editor
        .session
        .course
        .slide_mut("sl1")
        .expect("slide")
        .objects[0]
        .locked = false;
    h.editor.selection.object = Some("tbl1".to_owned());
    h.editor.ui.table_cell = Some((0, 0));
    frames(&mut h, 3);
    let unlocked_label = h
        .scroll_right_panel_to("Text content")
        .expect("Text content row after unlocking");
    frames(&mut h, 2);
    let unlocked_field = h
        .last_widgets
        .iter()
        .filter(|w| {
            w.role == egui::accesskit::Role::MultilineTextInput && panel.contains(w.bounds.center())
        })
        .min_by_key(|w| ((w.bounds.center().y - unlocked_label.y).abs() * 100.0) as i32)
        .map(|w| w.bounds.center())
        .expect("unlocked Text content multiline field");
    h.set_multiline_field(unlocked_field, "Changed cell", unlocked_label);
    frames(&mut h, 3);
    let unlocked_text = match &h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("tbl1")
        .expect("table")
        .0
        .kind
    {
        ObjectKind::Table { rows, .. } => rows[0].cells[0].text.clone(),
        other => panic!("expected table, got {other:?}"),
    };
    assert_eq!(
        unlocked_text, "Changed cell",
        "unlocked table cell text must be editable via the same Properties field"
    );
}

/// C11 follow-up: show_slide_options_controls still has a single-slot
/// action_to_run, so a Slide title edit committed by clicking another control
/// in the same frame (Hide slide from navigation) is silently dropped.
#[test]
fn hunt0191_f_slide_title_blur_and_hide_checkbox_same_frame_both_apply() {
    let mut h = harness(true, false, "txt1");
    h.editor.selection.clear_objects();
    h.editor.ui.feedback_layouts_view = false;
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    h.editor.ui.dock.shown_inspector = PropertiesTab::Slide;
    h.collapse_sections_except(&[Section::SlideGeneral]);
    h.editor
        .ui
        .panels
        .sections
        .set_collapsed(Section::SlideGeneral, false);
    h.editor.ui.panels.focus = None;
    frames(&mut h, 4);
    let panel = h
        .editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn");
    let title_row = h
        .find_text_in("Slide title", panel)
        .expect("Slide title row");
    let hide_pos = h
        .find_text_in("Hide slide from navigation", panel)
        .expect("Hide slide checkbox");
    h.click_at(egui::pos2(panel.min.x + 180.0, title_row.y));
    h.frame(vec![
        Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        Event::Text("Renamed slide".to_owned()),
    ]);
    // Press and release the checkbox in one frame: the title field loses
    // focus (committing) on the press while the checkbox toggles on release.
    h.frame(vec![
        Event::PointerMoved(hide_pos),
        Event::PointerButton {
            pos: hide_pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos: hide_pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    frames(&mut h, 3);
    let slide = h.editor.session.course.slide("sl1").expect("slide sl1");
    assert!(
        slide.hide_from_menu,
        "Hide slide from navigation click took effect"
    );
    assert_eq!(
        slide.title.trim(),
        "Renamed slide",
        "Slide title edit took effect"
    );
}
