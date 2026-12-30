//! M115: chart headings, the Accessibility page, and what each output warns about.

#![allow(clippy::unwrap_used)]

use coursecraft_course::{Course, Theme};
use serde_json::json;

use crate::chart_data::ChartDataEditor;
use crate::test_harness::TestHarness;

fn grid() -> ChartDataEditor {
    let kind = serde_json::from_value(json!({
        "type": "chart", "chart_kind": "bar", "categories": ["One", "Two"],
        "series": [{ "name": "S", "values": [1.0, 2.0] }]
    }))
    .unwrap();
    ChartDataEditor::from_object("s1".into(), "c1".into(), &kind).unwrap()
}

#[test]
fn a_table_pasted_among_the_values_keeps_its_headings() {
    let mut grid = grid();
    let table = "\tNorth\tSouth\nJan\t5\t6\nFeb\t7\t8";
    grid.paste_cells(1, 1, table, false, &Theme::default());
    assert_eq!(grid.categories, ["Jan", "Feb"]);
    let names: Vec<&str> = grid.series.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["North", "South"]);
    assert_eq!(grid.series[1].cells, ["6", "8"]);
}

#[test]
fn numbers_alone_spread_from_the_field() {
    let mut grid = grid();
    grid.paste_cells(2, 1, "8\t9", false, &Theme::default());
    assert_eq!(grid.categories, ["One", "Two"]);
    assert_eq!(grid.series[0].cells, ["1", "8"]);
    assert_eq!(grid.series[1].cells, ["", "9"]);
}

#[test]
fn accessibility_findings_stand_under_their_slide() {
    let picture = json!({ "id": "p", "kind": { "type": "image", "src": "a.png", "alt": "" },
        "frame": { "x": 0, "y": 0, "w": 100, "h": 100 } });
    let course = Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "C",
            "scenes": [{ "id": "sc", "title": "S", "slides": [
                { "id": "s1", "title": "First" },
                { "id": "s2", "title": "Second\nslide", "objects": [picture] }
            ] }]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = TestHarness::new(course);
    h.editor.ui.show_validation_window = true;
    h.editor.ui.check_tab = crate::status::CheckTab::Accessibility;
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text_containing(" Second slide").is_some());
}
