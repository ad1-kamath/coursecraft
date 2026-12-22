//! Release 0.19.0 step f5: Properties panel tables, size, pictures and undo.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::PropertiesTab;
use crate::dock::Panel;
use crate::panels::{self, Section};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, VAlign};
use egui::{Event, Key, Modifiers, PointerButton};

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn properties_rect(h: &TestHarness) -> egui::Rect {
    h.editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn")
}

fn table_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "f5-table",
        "title": "F5 Table",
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
                    "states": [{ "name": "Hover" }],
                    "kind": {
                        "type": "table",
                        "columns": [0.33333334, 0.33333334, 0.33333334],
                        "rows": [
                            { "height": 0.33333, "cells": [
                                { "text": "A", "col_span": 2 },
                                { "text": "C" }
                            ] },
                            { "height": 0.33333, "cells": [
                                { "text": "D" }, { "text": "E" }, { "text": "F" }
                            ] },
                            { "height": 0.33334, "cells": [
                                { "text": "G" }, { "text": "H" }, { "text": "I" }
                            ] }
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
    Course::from_json(&json.to_string()).expect("valid table course")
}

fn table_harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(table_course(), (1600.0, 1000.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("tbl1".to_owned());
    h.editor.ui.table_cell = Some((0, 0));
    h.inspectors_take_the_right_column();
    frames(&mut h, 3);
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectTable));
    frames(&mut h, 3);
    h
}

fn table_rows(h: &TestHarness) -> Vec<coursecraft_course::TableRow> {
    match &h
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
        coursecraft_course::ObjectKind::Table { rows, .. } => rows.clone(),
        other => panic!("expected table, got {other:?}"),
    }
}

/// C4: a selected cell's vertical alignment shows in Layout, Middle applies
/// to the whole selected range, and Top can be chosen again afterwards.
#[test]
fn rel0190_f5_table_valign_applies_to_range_and_returns_to_top() {
    let mut h = table_harness();
    h.editor.ui.table_cell_focus = Some((1, 1));
    frames(&mut h, 2);
    let rect = properties_rect(&h);
    assert!(
        h.scroll_right_panel_to("Vertical align").is_some(),
        "Vertical align is shown with a cell selected"
    );
    let middle = h
        .find_text_in("Middle", rect)
        .expect("Middle vertical align button");
    h.click_at(middle);
    frames(&mut h, 2);
    let rows = table_rows(&h);
    // Grid (0,0) is the merged owner, (0,1) is covered by it, (1,0) and
    // (1,1) are plain cells; rows[0].cells[1] is the cell at grid (0,2),
    // outside the range, and must stay Top.
    assert_eq!(
        rows[0].cells[0].valign,
        VAlign::Middle,
        "owner (0,0) is Middle"
    );
    for c in 0..2 {
        assert_eq!(
            rows[1].cells[c].valign,
            VAlign::Middle,
            "cell (1,{c}) is Middle"
        );
    }
    assert_eq!(rows[0].cells[1].valign, VAlign::Top, "cell (0,2) untouched");
    let _ = h.scroll_right_panel_to("Vertical align");
    let top = h
        .find_text_in("Top", rect)
        .expect("Top vertical align button");
    h.click_at(top);
    frames(&mut h, 2);
    let rows = table_rows(&h);
    assert_eq!(
        rows[0].cells[0].valign,
        VAlign::Top,
        "owner (0,0) back to Top"
    );
    for c in 0..2 {
        assert_eq!(
            rows[1].cells[c].valign,
            VAlign::Top,
            "cell (1,{c}) back to Top"
        );
    }
}

/// C13: Cell Fill edits the merged owner cell, not the covered cell the
/// canvas selection points at.
#[test]
fn rel0190_f5_table_cell_fill_edits_merged_owner() {
    let mut h = table_harness();
    h.editor.ui.table_cell = Some((0, 1));
    frames(&mut h, 3);
    let rect = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Fill");
    frames(&mut h, 4);
    h.editor.ui.panels.focus = None;
    frames(&mut h, 2);
    let pos = h
        .find_text_in("#FFFFFF", rect)
        .expect("Cell Fill colour field");
    h.set_field(pos, "#00FF00");
    frames(&mut h, 2);
    let rows = table_rows(&h);
    let owner_fill = rows[0].cells[0].fill.as_ref().map(|f| f.0.clone());
    assert_eq!(
        owner_fill.as_deref(),
        Some("#00FF00"),
        "owner cell fill updated"
    );
}

/// C6: in Edit-State Mode the Common table rows must not mutate the base table.
#[test]
fn rel0190_f5_table_common_rows_locked_in_edit_state_mode() {
    let mut h = table_harness();
    h.editor.enter_edit_state("sl1", "tbl1", "Hover");
    h.editor.ui.table_cell = Some((0, 0));
    frames(&mut h, 3);
    let before = table_rows(&h).len();
    let _ = h.scroll_right_panel_to("Insert below");
    frames(&mut h, 3);
    let below = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Insert below"))
        .map(|w| w.bounds.center())
        .expect("Insert below button widget");
    h.frame(vec![
        Event::PointerMoved(below),
        Event::PointerButton {
            pos: below,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos: below,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    frames(&mut h, 2);
    assert_eq!(
        table_rows(&h).len(),
        before,
        "Insert below must not change the base table in Edit-State Mode"
    );
}

fn png_bytes(w: u32, h: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for px in pixels.chunks_mut(4) {
        px[0] = 200;
        px[1] = 80;
        px[2] = 40;
        px[3] = 255;
    }
    coursecraft_media::encode_png_rgba(w, h, &pixels).expect("encode png")
}

fn picture_course(locked: bool) -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "f5-pic",
        "title": "F5 Picture",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "img1",
                    "locked": locked,
                    "frame": { "x": 100.0, "y": 80.0, "w": 200.0, "h": 150.0 },
                    "kind": {
                        "type": "image",
                        "src": "media/pic.png",
                        "alt": "pic",
                        "crop": { "x": 0.0, "y": 0.0, "w": 0.5, "h": 1.0 }
                    }
                }]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid picture course")
}

fn picture_harness(locked: bool) -> TestHarness {
    let mut h = TestHarness::new_with_size(picture_course(locked), (1600.0, 1000.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor
        .set_media(vec![("media/pic.png".to_owned(), png_bytes(64, 64).into())]);
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("img1".to_owned());
    h.inspectors_take_the_right_column();
    frames(&mut h, 3);
    panels::open_at(
        &mut h.editor,
        Panel::Properties,
        Some(Section::ObjectPicture),
    );
    frames(&mut h, 3);
    h
}

fn pic_frame(h: &TestHarness) -> coursecraft_course::Rect {
    h.editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("img1")
        .expect("image")
        .0
        .frame
}

/// C5: a locked picture cannot be reset or cropped from Properties.
#[test]
fn rel0190_f5_locked_picture_cannot_reset_or_crop() {
    let mut h = picture_harness(true);
    let reset = h
        .scroll_right_panel_to("Reset to natural size")
        .expect("Reset to natural size button");
    h.click_at(reset);
    frames(&mut h, 2);
    let frame = pic_frame(&h);
    assert!(
        (frame.w - 200.0).abs() < 0.5 && (frame.h - 150.0).abs() < 0.5,
        "locked picture frame unchanged by reset: {frame:?}"
    );
    let crop = h.scroll_right_panel_to("Crop").expect("Crop button");
    h.click_at(crop);
    frames(&mut h, 2);
    assert!(
        h.editor.ui.crop_edit.is_none(),
        "locked picture must not enter crop mode"
    );
    assert!(
        !h.editor.start_crop("img1"),
        "start_crop refuses a locked picture"
    );
}

/// C5 (restore): Reset to original size is crop-aware, slide-fitting and centred.
#[test]
fn rel0190_f5_picture_reset_is_crop_aware_and_centred() {
    let mut h = picture_harness(false);
    let reset = h
        .scroll_right_panel_to("Reset to natural size")
        .expect("Reset to natural size button");
    h.click_at(reset);
    frames(&mut h, 2);
    let frame = pic_frame(&h);
    // Natural 64x64 narrowed by the kept half (0.5) is 32x64, centred on the
    // old centre (200, 155): x = 184, y = 123.
    assert!(
        (frame.w - 32.0).abs() < 0.5 && (frame.h - 64.0).abs() < 0.5,
        "crop-aware reset size: {frame:?}"
    );
    assert!(
        (frame.x - 184.0).abs() < 1.0 && (frame.y - 123.0).abs() < 1.0,
        "centred reset position: {frame:?}"
    );
}

fn shape_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "f5-size",
        "title": "F5 Size",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "sl1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "transition": { "type": "fade", "duration_ms": 800 },
                "objects": [
                    {
                        "id": "thin",
                        "frame": { "x": 100.0, "y": 100.0, "w": 200.0, "h": 2.0 },
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" }
                    },
                    {
                        "id": "vid1",
                        "frame": { "x": 320.0, "y": 80.0, "w": 240.0, "h": 135.0 },
                        "kind": {
                            "type": "video",
                            "src": "media/clip.mp4",
                            "cues": [{ "id": "cue1", "name": "Point", "at_ms": 1000, "pause": true }]
                        }
                    }
                ]
            }]
        }]
    });
    Course::from_json(&json.to_string()).expect("valid size course")
}

fn shape_harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(shape_course(), (1600.0, 1000.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("thin".to_owned());
    h.inspectors_take_the_right_column();
    h.editor
        .ui
        .panels
        .sections
        .set_collapsed(Section::ObjectSize, false);
    frames(&mut h, 3);
    h
}

fn shape_frame(h: &TestHarness) -> coursecraft_course::Rect {
    h.editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("thin")
        .expect("shape")
        .0
        .frame
}

/// C10: moving X on a thin object keeps its 2 px height; -45 degrees
/// normalizes to 315.
#[test]
fn rel0190_f5_thin_object_keeps_height_and_negative_rotation() {
    let mut h = shape_harness();
    let rect = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Position");
    h.idle_frame();
    let x = h
        .find_text_in("100 px", rect)
        .or_else(|| h.find_text_in("100", rect))
        .expect("the X field");
    h.set_field(x, "120");
    frames(&mut h, 2);
    let frame = shape_frame(&h);
    assert!((frame.x - 120.0).abs() < 0.5, "x moved: {frame:?}");
    assert!((frame.h - 2.0).abs() < 0.01, "height kept at 2: {frame:?}");
    assert!((frame.w - 200.0).abs() < 0.01, "width kept: {frame:?}");

    let rot_label = h.scroll_right_panel_to("Rotation").expect("Rotation row");
    let rot_pos = egui::pos2(rect.min.x + 150.0, rot_label.y);
    h.set_field(rot_pos, "-45");
    frames(&mut h, 2);
    let rot = h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("thin")
        .expect("shape")
        .0
        .rotation;
    assert!(
        (rot - 315.0).abs() < 0.5,
        "rotation -45 normalized to 315, got {rot}"
    );
}

/// C11: a Name edit committed by clicking Lock in the same frame as the
/// Lock click must not be dropped.
#[test]
fn rel0190_f5_name_edit_and_lock_click_same_frame_both_apply() {
    let mut h = shape_harness();
    // Collapse everything but Size and Position so the Name field and the
    // Lock checkbox are both in the panel's viewport at once.
    h.collapse_sections_except(&[Section::ObjectSize]);
    h.editor
        .ui
        .panels
        .sections
        .set_collapsed(Section::ObjectSize, false);
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::ObjectSize, true);
    h.editor.ui.panels.focus = None;
    frames(&mut h, 4);
    let rect = properties_rect(&h);
    let lock_pos = h.find_text_in("Lock", rect).expect("Lock row");
    let name_row = h.find_text_in("Name", rect).expect("Name row");
    let name_pos = egui::pos2(rect.min.x + 160.0, name_row.y);
    h.click_at(name_pos);
    h.frame(vec![
        Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        },
        Event::Text("Renamed".to_owned()),
    ]);
    // Press and release Lock in a single frame: the Name field loses focus
    // (committing) on the press and the Lock checkbox clicks on the release.
    h.frame(vec![
        Event::PointerMoved(lock_pos),
        Event::PointerButton {
            pos: lock_pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos: lock_pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]);
    frames(&mut h, 3);
    let obj = h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("thin")
        .expect("shape")
        .0
        .clone();
    assert_eq!(obj.name.trim(), "Renamed", "Name edit took effect");
    assert!(obj.locked, "Lock click took effect");
}

/// C18: toggling Autoplay dispatches object.set_media ("Set media options").
#[test]
fn rel0190_f5_video_autoplay_uses_set_media() {
    let mut h = shape_harness();
    h.editor.selection.object = Some("vid1".to_owned());
    frames(&mut h, 3);
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectVideo));
    frames(&mut h, 3);
    let rect = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Autoplay");
    frames(&mut h, 12);
    h.editor.ui.panels.focus = None;
    frames(&mut h, 3);
    let label = h.find_text_in("Autoplay", rect).expect("Autoplay row");
    h.idle_frame();
    let pos = h
        .last_widgets
        .iter()
        .filter(|w| {
            rect.contains(w.bounds.center())
                && (w.bounds.center().y - label.y).abs() < 8.0
                && w.bounds.min.x > rect.min.x + 80.0
        })
        .min_by(|a, b| a.bounds.min.x.total_cmp(&b.bounds.min.x))
        .map(|w| w.bounds.center())
        .expect("Autoplay checkbox widget");
    h.click_at(pos);
    frames(&mut h, 2);
    let obj = h
        .editor
        .session
        .course
        .slide("sl1")
        .expect("slide")
        .object("vid1")
        .expect("video")
        .0
        .clone();
    match &obj.kind {
        coursecraft_course::ObjectKind::Video { autoplay, .. } => {
            assert!(*autoplay, "Autoplay toggled on");
        }
        other => panic!("expected video, got {other:?}"),
    }
    let names = h.editor.session.undo_names();
    assert_eq!(
        names.first().copied(),
        Some("Set media options"),
        "Autoplay must dispatch object.set_media, undo names: {names:?}"
    );
}

/// C19: focusing and blurring a video cue without changing it adds no undo step.
#[test]
fn rel0190_f5_video_cue_blur_unchanged_adds_no_undo() {
    let mut h = shape_harness();
    h.editor.selection.object = Some("vid1".to_owned());
    frames(&mut h, 3);
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectVideo));
    frames(&mut h, 3);
    let rect = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Point");
    h.idle_frame();
    let cue_name = h.find_text_in("Point", rect).expect("cue name field");
    let before = h.editor.session.revision;
    let undo_before = h.editor.undo_len_for_test();
    h.click_at(cue_name);
    frames(&mut h, 1);
    // Click away: the field loses focus with its text unchanged.
    let away = egui::pos2(rect.min.x + 20.0, rect.min.y + 30.0);
    h.click_at(away);
    frames(&mut h, 2);
    assert_eq!(
        h.editor.session.revision, before,
        "unchanged cue blur must not bump the revision"
    );
    assert_eq!(h.editor.undo_len_for_test(), undo_before);
}

/// C19: re-entering the current transition duration adds no undo step.
#[test]
fn rel0190_f5_transition_duration_unchanged_adds_no_undo() {
    let mut h = shape_harness();
    frames(&mut h, 2);
    h.editor.ui.properties_tab = PropertiesTab::Animations;
    frames(&mut h, 3);
    for section in [
        Section::AnimEntrance,
        Section::AnimEmphasis,
        Section::AnimExit,
        Section::AnimMotionPaths,
    ] {
        h.editor.ui.panels.sections.set_collapsed(section, true);
        h.editor.ui.panels.sections.set_more_open(section, false);
    }
    h.editor
        .ui
        .panels
        .sections
        .set_collapsed(Section::Transition, false);
    frames(&mut h, 3);
    let rect = properties_rect(&h);
    let _ = h.scroll_right_panel_to("Duration");
    h.idle_frame();
    let label = h
        .find_text_in("Duration", rect)
        .expect("Transition Duration field");
    let before = h.editor.session.revision;
    let undo_before = h.editor.undo_len_for_test();
    // The Duration field reads in seconds: 800 ms is shown as 0.8.
    h.set_field(egui::pos2(rect.min.x + 150.0, label.y), "0.8");
    frames(&mut h, 2);
    assert_eq!(
        h.editor.session.revision, before,
        "unchanged transition duration must not bump the revision"
    );
    assert_eq!(h.editor.undo_len_for_test(), undo_before);
}

/// C12: with a 2x2 range selected, Inside horizontal / Inside vertical are
/// offered and toggle only those edges for the range.
#[test]
fn rel0190_f5_table_border_range_inside_edges_toggle() {
    let mut h = table_harness();
    h.editor.ui.table_cell = Some((1, 0));
    h.editor.ui.table_cell_focus = Some((2, 1));
    frames(&mut h, 3);
    let inside_h = h
        .scroll_right_panel_to("Inside horizontal")
        .expect("Inside horizontal edge control");
    h.click_at(inside_h);
    frames(&mut h, 2);
    let rows = table_rows(&h);
    let line = rows[1].cells[0]
        .borders
        .bottom
        .clone()
        .or_else(|| rows[2].cells[0].borders.top.clone());
    assert!(
        line.is_some(),
        "inside horizontal border drawn for the 2x2 range"
    );
}
