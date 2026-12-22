//! Hunt 0191 area B (tables) proof tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::dock::Panel;
use crate::panels::{self, Section};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};
use egui::{Key, Modifiers, pos2};

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn table_course(rows: usize, cols: usize) -> Course {
    let rows_json: Vec<serde_json::Value> = (0..rows)
        .map(|r| {
            let cells: Vec<serde_json::Value> = (0..cols)
                .map(|c| {
                    serde_json::json!({
                        "text": format!("{}", (b'A' + (r * cols + c) as u8) as char)
                    })
                })
                .collect();
            serde_json::json!({ "height": 1.0 / rows as f32, "cells": cells })
        })
        .collect();
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "hunt0191-b",
        "title": "Hunt tables",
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
                        "columns": vec![1.0 / cols as f32; cols],
                        "rows": rows_json,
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

fn harness_from(course: Course) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, (1600.0, 1000.0));
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some("tbl1".to_owned());
    h.inspectors_take_the_right_column();
    frames(&mut h, 3);
    h
}

fn open_table(h: &mut TestHarness) -> egui::Rect {
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectTable));
    frames(h, 8);
    h.editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn")
}

/// Scroll the Properties panel to `label` and wait for the scroll to settle,
/// then click the drawn control text inside `panel`.
fn click_control(h: &mut TestHarness, panel: egui::Rect, label: &str) {
    let _ = h.scroll_right_panel_to(label);
    frames(h, 15);
    let pos = h
        .find_texts(label)
        .into_iter()
        .find(|p| panel.contains(*p))
        .unwrap_or_else(|| panic!("control {label:?} drawn inside Properties"));
    h.click_at(pos);
    frames(h, 2);
}

fn find_in_panel(h: &mut TestHarness, panel: egui::Rect, label: &str) -> Option<egui::Pos2> {
    h.find_texts(label).into_iter().find(|p| panel.contains(*p))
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
        ObjectKind::Table { rows, .. } => rows.clone(),
        other => panic!("expected table, got {other:?}"),
    }
}

/// Finding: the Properties Object › Table Rows/Columns buttons only act on the
/// anchor row/column, ignoring a multi-cell range selection, while Table Tools
/// and docs/ui/feature-parity.md say the Table section inserts and deletes on
/// the selected range.
#[test]
#[ignore = "M108 Part B b5: break-it hunt finding B1"]
fn hunt0191_b_properties_delete_row_ignores_selected_range() {
    let mut h = harness_from(table_course(4, 3));
    h.editor.ui.set_table_cell(Some((1, 0)));
    h.editor.ui.table_cell_focus = Some((2, 0));
    frames(&mut h, 2);
    let panel = open_table(&mut h);
    click_control(&mut h, panel, "Delete row");
    let rows = table_rows(&h);
    assert_eq!(
        rows.len(),
        2,
        "Delete row on a 2-row range must delete both rows; got {}",
        rows.len()
    );
}

#[test]
#[ignore = "M108 Part B b5: break-it hunt finding B1"]
fn hunt0191_b_properties_insert_above_ignores_selected_range() {
    let mut h = harness_from(table_course(3, 3));
    h.editor.ui.set_table_cell(Some((1, 0)));
    h.editor.ui.table_cell_focus = Some((2, 0));
    frames(&mut h, 2);
    let panel = open_table(&mut h);
    click_control(&mut h, panel, "Insert above");
    let rows = table_rows(&h);
    assert_eq!(
        rows.len(),
        5,
        "Insert above on a 2-row range must insert two rows; got {}",
        rows.len()
    );
}

/// Finding: the Properties Cell Fill control edits only the anchor cell of a
/// selected range, while Table Tools Shading and the Table section's Layout and
/// Borders controls act on the whole range.
#[test]
#[ignore = "M108 Part B b5: break-it hunt finding B2"]
fn hunt0191_b_properties_cell_fill_ignores_selected_range() {
    let mut h = harness_from(table_course(3, 3));
    h.editor.ui.set_table_cell(Some((0, 0)));
    h.editor.ui.table_cell_focus = Some((1, 1));
    frames(&mut h, 2);
    let panel = open_table(&mut h);
    let _ = h.scroll_right_panel_to("Fill");
    frames(&mut h, 15);
    h.editor.ui.panels.focus = None;
    frames(&mut h, 2);
    let pos = find_in_panel(&mut h, panel, "#FFFFFF").expect("Cell Fill colour field");
    h.set_field(pos, "#00FF00");
    frames(&mut h, 2);
    let rows = table_rows(&h);
    for (r, c) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        assert_eq!(
            rows[r].cells[c].fill.as_ref().map(|f| f.0.as_str()),
            Some("#00FF00"),
            "cell {r},{c} is inside the selected 2x2 range and must take the fill"
        );
    }
}

/// Finding: Properties Delete row does not update or clear `ui.table_cell`, so
/// deleting the selected cell's row leaves the hidden selection index past the
/// end of the table (and Shift+Arrow then nudges the whole table instead of
/// extending cells).
#[test]
#[ignore = "M108 Part B b5: break-it hunt finding B3"]
fn hunt0191_b_properties_delete_row_leaves_stale_out_of_bounds_cell() {
    let mut h = harness_from(table_course(2, 2));
    h.editor.ui.set_table_cell(Some((1, 0)));
    frames(&mut h, 2);
    let panel = open_table(&mut h);
    click_control(&mut h, panel, "Delete row");
    let rows = table_rows(&h);
    assert_eq!(rows.len(), 1, "row deleted");
    assert!(
        h.editor.ui.table_cell == Some((0, 0)) || h.editor.ui.table_cell.is_none(),
        "cell selection after deleting row 1 must be moved or cleared; got {:?} for {} rows",
        h.editor.ui.table_cell,
        rows.len()
    );
}

#[test]
#[ignore = "M108 Part B b5: break-it hunt finding B3"]
fn hunt0191_b_shift_arrow_with_stale_cell_nudges_table() {
    let mut h = harness_from(table_course(3, 3));
    h.editor.ui.set_table_cell(Some((2, 0)));
    frames(&mut h, 2);
    assert!(
        h.editor
            .run(
                "table.delete_row",
                serde_json::json!({ "slide": "sl1", "object": "tbl1", "index": 2 }),
            )
            .is_some()
    );
    frames(&mut h, 2);
    let before = h
        .editor
        .session
        .course
        .slide("sl1")
        .unwrap()
        .object("tbl1")
        .unwrap()
        .0
        .frame;
    h.press(Key::ArrowRight, Modifiers::SHIFT);
    frames(&mut h, 2);
    let after = h
        .editor
        .session
        .course
        .slide("sl1")
        .unwrap()
        .object("tbl1")
        .unwrap()
        .0
        .frame;
    assert_eq!(
        before, after,
        "Shift+Arrow must not nudge the table by 10 px"
    );
}

/// Finding: in Edit-State Mode on a table's custom state, double-clicking a
/// cell opens the inline editor on the base table and commits base cell text,
/// bypassing the state-mode lock that disables the Table section.
#[test]
#[ignore = "M108 Part B b5: break-it hunt finding B4"]
fn hunt0191_b_inline_cell_edit_mutates_base_table_in_edit_state_mode() {
    let mut h = harness_from(table_course(2, 2));
    assert!(
        h.editor
            .run(
                "object.add_state",
                serde_json::json!({
                    "slide": "sl1", "object": "tbl1",
                    "state": { "name": "Hover" }
                }),
            )
            .is_some()
    );
    h.editor.enter_edit_state("sl1", "tbl1", "Hover");
    frames(&mut h, 3);
    let slide = h.editor.ui.last_slide_rect.expect("slide rect");
    let scale = slide.width() / h.editor.session.course.slide_size.w as f32;
    // Cell (0,0) is 300x150 slide px at (100,100); centre (200,175).
    let cell = pos2(slide.min.x + 200.0 * scale, slide.min.y + 175.0 * scale);
    h.click_at(cell);
    frames(&mut h, 1);
    h.double_click_at(cell);
    frames(&mut h, 2);
    let opened = h.editor.ui.inline_edit.as_ref().and_then(|e| e.cell);
    if opened.is_some() {
        h.press(Key::A, Modifiers::COMMAND);
        h.type_text("X");
        h.press(Key::Tab, Modifiers::NONE);
        frames(&mut h, 2);
    }
    let rows = table_rows(&h);
    assert_eq!(
        rows[0].cells[0].text, "A",
        "Edit-State Mode must not edit the base table's cells (opened cell edit: {opened:?})"
    );
}

/// Finding: the Borders diagram exposes Inside horizontal / Inside vertical
/// controls for a single merged cell, where they can never draw anything.
#[test]
#[ignore = "M108 Part B b5: break-it hunt finding B6"]
fn hunt0191_b_border_controls_offer_inside_edges_for_a_single_merged_cell() {
    let mut h = harness_from(table_course(3, 3));
    assert!(
        h.editor
            .run(
                "table.merge",
                serde_json::json!({
                    "slide": "sl1", "object": "tbl1",
                    "row": 0, "column": 0, "rows": 2, "columns": 2
                }),
            )
            .is_some()
    );
    h.editor.ui.set_table_cell(Some((0, 0)));
    frames(&mut h, 2);
    let _ = open_table(&mut h);
    assert!(
        h.scroll_right_panel_to("Inside horizontal").is_none(),
        "a single merged cell has no inside horizontal edge"
    );
}

/// Finding: the Borders diagram's tooltip ignores the table style's edges, so
/// a Medium 2 table's visible white 2 px header edge reads "Top: none".
#[test]
#[ignore = "M108 Part B b5: break-it hunt finding B7"]
fn hunt0191_b_border_diagram_ignores_style_edges() {
    let mut h = harness_from(table_course(2, 2));
    assert!(
        h.editor
            .run(
                "table.set_style",
                serde_json::json!({
                    "slide": "sl1", "object": "tbl1",
                    "style": { "preset": "medium2", "color": "#2F6FEB" }
                }),
            )
            .is_some()
    );
    h.editor.ui.set_table_cell(Some((0, 0)));
    frames(&mut h, 2);
    let panel = open_table(&mut h);
    let _ = h.scroll_right_panel_to("Selected cell: click an edge to add or remove it");
    frames(&mut h, 15);
    h.scroll_over(panel.center(), -120.0);
    frames(&mut h, 15);
    let square = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(crate::properties::table_chart::DIAGRAM_LABEL))
        .map(|w| w.bounds.shrink(9.0))
        .expect("border diagram drawn");
    let top = pos2(square.left() + square.width() * 0.25, square.top());
    h.hover_at(top);
    frames(&mut h, 3);
    let tip = h.probe_tooltip(top).expect("edge tooltip");
    assert!(
        !tip.starts_with("Top: none"),
        "the Medium 2 style draws a white 2 px top edge; tooltip must not say none: {tip:?}"
    );
}

/// Sanity baseline: the Table Tools ribbon Delete Row does delete every row of
/// the selected range, so Properties differs from its own documented contract.
#[test]
fn hunt0191_b_delete_row_via_ribbon_on_range_works_baseline() {
    let mut h = harness_from(table_course(4, 3));
    h.editor.ui.set_table_cell(Some((1, 0)));
    h.editor.ui.table_cell_focus = Some((2, 0));
    frames(&mut h, 2);
    crate::ribbon::contextual::run(
        &mut h.editor,
        crate::ribbon::spec::ContextOp::TableDeleteRow,
        &mut Vec::new(),
    );
    frames(&mut h, 2);
    assert_eq!(table_rows(&h).len(), 2, "ribbon deletes both selected rows");
}

/// Finding: Properties › Object › Table › Merge right merges only the anchor cell
/// with one neighbour even when a multi-cell range is selected, instead of
/// merging the selected range.
#[test]
#[ignore = "M108 Part B b5: break-it hunt finding B1"]
fn hunt0191_b_properties_merge_right_ignores_selected_range() {
    let mut h = harness_from(table_course(3, 3));
    h.editor.ui.set_table_cell(Some((0, 0)));
    h.editor.ui.table_cell_focus = Some((1, 1));
    frames(&mut h, 2);
    let panel = open_table(&mut h);
    click_control(&mut h, panel, "Merge right");
    let rows = table_rows(&h);
    assert_eq!(
        (rows[0].cells[0].row_span, rows[0].cells[0].col_span),
        (2, 2),
        "Merge right on a selected 2x2 range must merge the range; got {}x{}",
        rows[0].cells[0].row_span,
        rows[0].cells[0].col_span
    );
}

/// Finding: Table Tools › Borders › No Border (and the Borders quick "None")
/// only clears cell borders; a table style's edges reappear whenever no table
/// borders exist, so on the default Medium 2 table (which starts with a style
/// and no borders) No Border changes nothing that is drawn.
#[test]
#[ignore = "M108 Part B b5: break-it hunt finding B5"]
fn hunt0191_b_no_border_leaves_table_style_edges() {
    let mut h = harness_from(table_course(2, 2));
    assert!(
        h.editor
            .run(
                "table.set_style",
                serde_json::json!({
                    "slide": "sl1", "object": "tbl1",
                    "style": { "preset": "medium2", "color": "#2F6FEB" }
                }),
            )
            .is_some()
    );
    h.editor.ui.set_table_cell(Some((0, 0)));
    frames(&mut h, 2);
    h.editor.ui.table_pen.last_border = "none".into();
    crate::ribbon::contextual::run(
        &mut h.editor,
        crate::ribbon::spec::ContextOp::TableBorders,
        &mut Vec::new(),
    );
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("sl1").expect("slide").clone();
    let items = coursecraft_render::compose_authoring(&h.editor.session.course, &slide, None);
    let table = items
        .iter()
        .find_map(|item| match &item.visual {
            coursecraft_render::Visual::Table(table) => Some(table),
            _ => None,
        })
        .expect("table composed");
    let drawn_edges: usize = table
        .rows
        .iter()
        .flat_map(|row| row.cells.iter())
        .map(|cell| cell.edges.iter().filter(|edge| edge.is_some()).count())
        .sum();
    assert_eq!(
        drawn_edges, 0,
        "No Border must clear the borders drawn for the table (style edges still drawn: {drawn_edges})"
    );
}
