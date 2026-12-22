//! Properties › Object › Table (`docs/ui/panels.md`): the Table settings panel's rows
//! moved into the Table section. Common rows: rows, columns and the cell; More… adds
//! Style, Layout and Borders. Table Tools launchers and editing a table cell open it.

use crate::PropertiesTab;
use crate::dock::{self, Panel};
use crate::panels::{self, Section};
use crate::ribbon::spec::{self, Action, UiAction};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn harness(docked: bool) -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.dock.enabled = docked;
    h.editor.ui.ribbon.visible = true;
    frames(&mut h, 3);
    h
}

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

/// Open Properties at Object › Table, as a launcher does, and return its rectangle.
fn open_table(h: &mut TestHarness) -> egui::Rect {
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectTable));
    frames(h, 4);
    properties_rect(h)
}

/// The label's position, scrolling the right column to it when it is below the fold.
fn row(h: &mut TestHarness, label: &str) -> Option<egui::Pos2> {
    h.scroll_right_panel_to(label)
}

/// A harness with a table inserted and selected, its first cell selected.
fn table_harness() -> (TestHarness, String) {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    h.editor.ui.table_cell = Some((0, 0));
    (h, id)
}

fn table_kind(h: &TestHarness, id: &str) -> coursecraft_course::ObjectKind {
    h.editor
        .session
        .course
        .slide("s-intro")
        .expect("slide")
        .object(id)
        .expect("table")
        .0
        .kind
        .clone()
}

fn table_launchers() -> Vec<(&'static str, Action)> {
    let mut found = Vec::new();
    for tab in ["table_design", "table_layout"] {
        let tab = spec::CONTEXT_TABS
            .iter()
            .find(|c| c.tab.id == tab)
            .map(|c| &c.tab)
            .expect("table tab");
        for group in tab.groups {
            if let Some(action) = group.launcher {
                found.push((group.id, action));
            }
        }
    }
    found
}

#[test]
fn table_tools_launchers_open_properties_at_object_table_with_more_open() {
    let launchers = table_launchers();
    assert!(launchers.len() >= 4, "Table Tools groups: {launchers:?}");
    for (id, action) in launchers {
        assert_eq!(
            action,
            Action::Ui(UiAction::PanelAt(
                Panel::Properties,
                Some(Section::ObjectTable)
            )),
            "{id}"
        );
        let (mut h, _) = table_harness();
        h.editor
            .ui
            .panels
            .sections
            .set_more_open(Section::ObjectTable, false);
        h.editor
            .ui
            .panels
            .sections
            .set_collapsed(Section::ObjectTable, true);
        h.editor.ui.properties_tab = PropertiesTab::Slide;
        let mut requests = Vec::new();
        crate::ribbon::dispatch_action(&mut h.editor, action, &h.ctx, &mut requests);
        frames(&mut h, 4);
        assert!(dock::is_open(&h.editor, Panel::Properties), "{id}");
        assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object, "{id}");
        let sections = &h.editor.ui.panels.sections;
        assert!(!sections.is_collapsed(Section::ObjectTable), "{id}");
        assert!(sections.is_more_open(Section::ObjectTable), "{id}");
        assert!(row(&mut h, "Header row").is_some(), "{id}: a More-only row");
    }
}

#[test]
fn table_more_rows_drawn_once() {
    let (mut h, _) = table_harness();
    open_table(&mut h);
    for label in ["Header row", "Merge right", "Pen colour"] {
        assert!(row(&mut h, label).is_some(), "{label} drawn");
        assert_eq!(h.find_texts(label).len(), 1, "{label} drawn once");
    }
}

#[test]
fn table_more_closed_hides_style_layout_and_borders() {
    let (mut h, _) = table_harness();
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectTable));
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::ObjectTable, false);
    frames(&mut h, 4);
    assert!(row(&mut h, "Insert above").is_some(), "common rows drawn");
    for label in ["Header row", "Merge right", "Pen colour"] {
        assert!(h.find_texts(label).is_empty(), "{label} only under More…");
    }
}

#[test]
fn table_more_row_dispatches_set_options_and_undoes() {
    let (mut h, id) = table_harness();
    let rect = open_table(&mut h);
    let header = |h: &TestHarness| match table_kind(h, &id) {
        coursecraft_course::ObjectKind::Table { header_row, .. } => header_row,
        other => panic!("expected table, got {other:?}"),
    };
    let before = header(&h);
    let label = row(&mut h, "Header row").expect("Header row");
    h.click_at(egui::pos2(rect.min.x + 145.0, label.y));
    frames(&mut h, 2);
    assert_eq!(header(&h), !before, "Header row toggled");
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    assert_eq!(header(&h), before, "undo restores Header row");
}

#[test]
fn table_launcher_with_nothing_selected_shows_the_hint() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    frames(&mut h, 2);
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectTable));
    frames(&mut h, 3);
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
    assert!(dock::is_open(&h.editor, Panel::Properties));
    assert!(
        h.find_text_containing("Select a table").is_some(),
        "hint shown"
    );
    assert!(h.find_texts("Header row").is_empty(), "no Table section");
}

#[test]
fn table_launcher_with_another_object_selected_shows_the_hint() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some("title".into());
    frames(&mut h, 2);
    panels::open_at(&mut h.editor, Panel::Properties, Some(Section::ObjectTable));
    frames(&mut h, 3);
    assert!(
        h.find_text_containing("Select a table").is_some(),
        "hint shown"
    );
    assert!(h.find_texts("Header row").is_empty(), "no Table section");
}

fn start_editing_cell(h: &mut TestHarness, table_id: &str) {
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: table_id.to_owned(),
        buffer: String::new(),
        original: String::new(),
        is_button: false,
        is_shape: false,
        cell: Some((0, 0)),
        just_entered: true,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: 0,
        state_name: None,
        extra_id: None,
    });
}

#[test]
fn editing_table_cell_opens_object_table() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    dock::set_open(&mut h.editor, Panel::Properties, false);
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::ObjectTable, false);
    h.editor
        .ui
        .panels
        .sections
        .set_collapsed(Section::ObjectTable, true);
    frames(&mut h, 2);
    start_editing_cell(&mut h, &table_id);
    assert_eq!(
        panels::wanted(&h.editor),
        Some((Panel::Properties, Some(Section::ObjectTable)))
    );
    frames(&mut h, 3);
    assert!(dock::is_open(&h.editor, Panel::Properties));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
    assert!(h.editor.ui.dock.rect(Panel::Properties).is_some());
    let sections = &h.editor.ui.panels.sections;
    assert!(!sections.is_collapsed(Section::ObjectTable), "expanded");
    assert!(
        !sections.is_more_open(Section::ObjectTable),
        "the work never opens More… (rule 10)"
    );
}

#[test]
fn closed_properties_stays_closed_until_the_next_cell_edit_starts() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    start_editing_cell(&mut h, &table_id);
    frames(&mut h, 3);
    assert!(dock::is_open(&h.editor, Panel::Properties));
    panels::close(&mut h.editor, Panel::Properties);
    frames(&mut h, 3);
    assert!(
        !dock::is_open(&h.editor, Panel::Properties),
        "closing while editing sticks"
    );
    h.editor.ui.inline_edit = None;
    frames(&mut h, 2);
    start_editing_cell(&mut h, &table_id);
    frames(&mut h, 3);
    assert!(
        dock::is_open(&h.editor, Panel::Properties),
        "the next edit reopens it"
    );
}

#[test]
fn table_section_reachable_on_laptop_sizes() {
    let base_course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    for (w, h_px) in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = TestHarness::new_with_size(base_course.clone(), (w, h_px));
        h.editor.ui.dock.enabled = true;
        h.editor.ui.ribbon.visible = true;
        h.editor.selection = crate::Selection::new("s-intro");
        frames(&mut h, 2);
        crate::toolbar::insert_table(&mut h.editor);
        frames(&mut h, 2);
        h.editor.ui.table_cell = Some((0, 0));
        let panel_rect = open_table(&mut h);
        for label in [
            "Row",
            "Insert above",
            "Column",
            "Header row",
            "Plain header",
            "Banded rows",
            "Total row",
            "First column",
            "Last column",
            "Banded columns",
            "Merge right",
            "Pen colour",
            "All",
            "Outer",
        ] {
            let pos = row(&mut h, label).unwrap_or_else(|| panic!("{label} missing at {w}x{h_px}"));
            assert!(
                panel_rect.contains(pos),
                "{label} at {pos:?} outside {panel_rect:?} at {w}x{h_px}"
            );
        }
    }
}

#[test]
fn table_section_banded_rows_margins_borders_and_merge_split() {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    h.editor.ui.table_cell = Some((0, 0));

    let get_table = |h: &TestHarness| -> coursecraft_course::ObjectKind {
        h.editor
            .session
            .course
            .slide("s-intro")
            .expect("slide")
            .object(&table_id)
            .expect("table")
            .0
            .kind
            .clone()
    };

    let panel_rect = open_table(&mut h);
    let banded_label = row(&mut h, "Banded rows").expect("Banded rows label");
    let banded_pos = egui::pos2(panel_rect.min.x + 145.0, banded_label.y);
    h.click_at(banded_pos);
    frames(&mut h, 2);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { banded_rows, .. } => {
            assert!(!banded_rows, "clicking Banded rows toggles it off");
        }
        other => panic!("expected table, got {other:?}"),
    }
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { banded_rows, .. } => {
            assert!(banded_rows, "undo restores Banded rows");
        }
        other => panic!("expected table, got {other:?}"),
    }

    let panel_rect = open_table(&mut h);
    let margin_label = row(&mut h, "Margin top").expect("Margin top label");
    let margin_pos = egui::pos2(panel_rect.min.x + 145.0, margin_label.y);
    h.set_field(margin_pos, "14");
    frames(&mut h, 2);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            let m = rows[0].cells[0].margins.expect("cell margins set");
            assert!((m.top - 14.0).abs() < 0.01);
        }
        other => panic!("expected table, got {other:?}"),
    }
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert!(rows[0].cells[0].margins.is_none());
        }
        other => panic!("expected table, got {other:?}"),
    }

    let merge_pos = row(&mut h, "Merge right").expect("Merge right button");
    h.click_at(merge_pos);
    frames(&mut h, 2);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert_eq!(rows[0].cells[0].col_span, 2);
        }
        other => panic!("expected table, got {other:?}"),
    }

    let split_pos = row(&mut h, "Split cell").expect("Split cell button");
    h.click_at(split_pos);
    frames(&mut h, 2);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert_eq!(rows[0].cells[0].col_span, 1);
        }
        other => panic!("expected table, got {other:?}"),
    }
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert_eq!(rows[0].cells[0].col_span, 2);
        }
        other => panic!("expected table, got {other:?}"),
    }

    open_table(&mut h);
    let all_borders_pos = row(&mut h, "All").expect("All quick border button");
    h.click_at(all_borders_pos);
    frames(&mut h, 2);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert!(rows[0].cells[0].borders.top.is_some());
        }
        other => panic!("expected table, got {other:?}"),
    }
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    match get_table(&h) {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert!(rows[0].cells[0].borders.top.is_none());
        }
        other => panic!("expected table, got {other:?}"),
    }
}

#[test]
fn table_section_toggles_total_first_last_banded_columns_and_undoes() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    h.editor.ui.table_cell = Some((0, 0));

    let read_flags = |h: &TestHarness| -> (bool, bool, bool, bool) {
        match &h
            .editor
            .session
            .course
            .slide("s-intro")
            .expect("slide")
            .object(&table_id)
            .expect("table")
            .0
            .kind
        {
            coursecraft_course::ObjectKind::Table {
                total_row,
                first_column,
                last_column,
                banded_columns,
                ..
            } => (*total_row, *first_column, *last_column, *banded_columns),
            other => panic!("expected table, got {other:?}"),
        }
    };

    let panel_rect = open_table(&mut h);

    assert_eq!(read_flags(&h), (false, false, false, false));

    let cases = [
        ("Total row", (true, false, false, false)),
        ("First column", (false, true, false, false)),
        ("Last column", (false, false, true, false)),
        ("Banded columns", (false, false, false, true)),
    ];

    for (label, expected) in cases {
        let label_pos = row(&mut h, label).unwrap_or_else(|| panic!("{label} label missing"));
        h.click_at(egui::pos2(panel_rect.min.x + 145.0, label_pos.y));
        frames(&mut h, 2);
        assert_eq!(read_flags(&h), expected, "toggling {label}");

        assert!(h.editor.session.undo().is_ok());
        frames(&mut h, 1);
        assert_eq!(
            read_flags(&h),
            (false, false, false, false),
            "undo restores {label}"
        );
    }

    assert!(
        h.editor
            .run(
                "object.add_state",
                serde_json::json!({
                    "slide": "s-intro",
                    "object": table_id,
                    "state": { "name": "Hover" },
                }),
            )
            .is_some()
    );
    h.editor.ui.editing_state = Some(crate::StateEditSession {
        slide_id: "s-intro".into(),
        object_id: table_id.clone(),
        state_name: "Hover".into(),
        selected_extra: None,
    });
    frames(&mut h, 3);
    assert!(
        row(&mut h, crate::STATE_LOCK_TOOLTIP).is_some(),
        "Edit-State Mode note must be shown in Table section"
    );
    for (label, _) in cases {
        let label_pos = row(&mut h, label)
            .unwrap_or_else(|| panic!("{label} label missing in Edit-State Mode"));
        let pos = egui::pos2(panel_rect.min.x + 145.0, label_pos.y);
        assert!(
            h.last_widgets
                .iter()
                .any(|w| w.bounds.contains(pos) && w.disabled),
            "{label} checkbox must be disabled in Edit-State Mode"
        );
        h.click_at(pos);
        frames(&mut h, 2);
        assert_eq!(
            read_flags(&h),
            (false, false, false, false),
            "clicking disabled {label} in Edit-State Mode must not mutate table"
        );
    }
}

#[test]
fn table_section_switching_cells_does_not_overwrite_new_cell_margins() {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");

    assert!(
        h.editor
            .run(
                "table.format_cells",
                serde_json::json!({
                    "slide": "s-intro",
                    "object": table_id,
                    "row": 0,
                    "column": 0,
                    "rows": 1,
                    "columns": 1,
                    "margins": { "left": 6.0, "top": 14.0, "right": 6.0, "bottom": 6.0 },
                }),
            )
            .is_some()
    );
    h.editor.ui.table_cell = Some((0, 0));

    let panel_rect = open_table(&mut h);
    let margin_label = row(&mut h, "Margin top").expect("Margin top label");
    let margin_pos = egui::pos2(panel_rect.min.x + 145.0, margin_label.y);

    // Focus Margin top on (0, 0) (which holds 14.0), then switch to (0, 1) and blur.
    h.click_at(margin_pos);
    h.idle_frame();
    h.editor.ui.table_cell = Some((0, 1));
    h.click_at(margin_label);
    frames(&mut h, 3);

    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    match &slide.object(&table_id).expect("table").0.kind {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            assert!(
                rows[0].cells[1].margins.is_none(),
                "switching cells must not overwrite (0, 1) margins, got {:?}",
                rows[0].cells[1].margins
            );
            let m0 = rows[0].cells[0].margins.expect("(0, 0) keeps its margin");
            assert!((m0.top - 14.0).abs() < 0.01);
        }
        other => panic!("expected table, got {other:?}"),
    }
}

#[test]
fn table_section_disabled_in_edit_state_mode() {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    h.editor.ui.table_cell = Some((0, 0));
    assert!(
        h.editor
            .run(
                "object.add_state",
                serde_json::json!({
                    "slide": "s-intro",
                    "object": table_id,
                    "state": { "name": "Hover" },
                }),
            )
            .is_some()
    );
    h.editor.ui.editing_state = Some(crate::StateEditSession {
        slide_id: "s-intro".into(),
        object_id: table_id.clone(),
        state_name: "Hover".into(),
        selected_extra: None,
    });

    let panel_rect = open_table(&mut h);
    assert!(
        row(&mut h, crate::STATE_LOCK_TOOLTIP).is_some(),
        "Edit-State Mode note must be shown in Table section"
    );
    let banded_label = row(&mut h, "Banded rows").expect("Banded rows label");
    h.click_at(egui::pos2(panel_rect.min.x + 145.0, banded_label.y));
    frames(&mut h, 2);

    let panel_rect = open_table(&mut h);
    h.scroll_over(panel_rect.center(), -200.0);
    frames(&mut h, 2);
    let merge_pos = row(&mut h, "Merge right").expect("Merge right button");
    h.click_at(merge_pos);
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    match &slide.object(&table_id).expect("table").0.kind {
        coursecraft_course::ObjectKind::Table {
            banded_rows, rows, ..
        } => {
            assert!(
                *banded_rows,
                "Banded rows must stay unchanged in state mode"
            );
            assert_eq!(
                rows[0].cells[0].col_span, 1,
                "Merge right must stay unchanged in state mode"
            );
        }
        other => panic!("expected table, got {other:?}"),
    }
}

#[test]
fn table_section_covered_cell_targets_merge_owner() {
    let mut h = harness(true);
    h.inspectors_take_the_right_column();
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");

    assert!(
        h.editor
            .run(
                "table.merge",
                serde_json::json!({
                    "slide": "s-intro",
                    "object": table_id,
                    "row": 0,
                    "column": 0,
                    "rows": 1,
                    "columns": 2,
                }),
            )
            .is_some()
    );
    // Point selection at the covered cell (0, 1) inside the merged (0, 0)..=(0, 1) span.
    h.editor.ui.table_cell = Some((0, 1));

    let panel_rect = open_table(&mut h);
    let margin_label = row(&mut h, "Margin top").expect("Margin top label");
    h.set_field(egui::pos2(panel_rect.min.x + 145.0, margin_label.y), "12");
    frames(&mut h, 2);

    open_table(&mut h);
    let all_borders_pos = row(&mut h, "All").expect("All quick border button");
    h.click_at(all_borders_pos);
    frames(&mut h, 2);

    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    match &slide.object(&table_id).expect("table").0.kind {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            let m = rows[0].cells[0]
                .margins
                .expect("owner (0, 0) receives margin update");
            assert!((m.top - 12.0).abs() < 0.01);
            assert!(
                rows[0].cells[0].borders.top.is_some(),
                "owner (0, 0) receives border preset"
            );
        }
        other => panic!("expected table, got {other:?}"),
    }
}

#[test]
fn table_section_pen_and_style_color_normalize_short_and_padded_hex() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    h.editor.ui.table_cell = Some((0, 0));

    // 1. Pen colour accepts trimmed 3-digit hex and dispatches canonical #RRGGBB.
    let panel_rect = open_table(&mut h);
    let pen_label = row(&mut h, "Pen colour").expect("Pen colour label");
    h.set_field(egui::pos2(panel_rect.min.x + 170.0, pen_label.y), " #f00 ");
    frames(&mut h, 2);
    assert_eq!(h.editor.ui.table_pen.color, "#FF0000");

    let all_borders_pos = row(&mut h, "All").expect("All quick border button");
    h.click_at(all_borders_pos);
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    match &slide.object(&table_id).expect("table").0.kind {
        coursecraft_course::ObjectKind::Table { rows, .. } => {
            let border = rows[0].cells[0]
                .borders
                .top
                .as_ref()
                .expect("border applied");
            assert_eq!(border.color.0, "#FF0000");
        }
        other => panic!("expected table, got {other:?}"),
    }

    // 2. Style colour also normalizes 3-digit padded hex for table.set_style.
    assert!(
        h.editor
            .run(
                "table.set_style",
                serde_json::json!({
                    "slide": "s-intro",
                    "object": table_id,
                    "style": { "preset": "grid", "color": "#112233" },
                }),
            )
            .is_some()
    );
    let panel_rect = open_table(&mut h);
    let style_color_label = row(&mut h, "Style colour").expect("Style colour label");
    h.set_field(
        egui::pos2(panel_rect.min.x + 170.0, style_color_label.y),
        " #0f0 ",
    );
    frames(&mut h, 2);
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    match &slide.object(&table_id).expect("table").0.kind {
        coursecraft_course::ObjectKind::Table { style, .. } => {
            let style = style.as_ref().expect("table style set");
            assert_eq!(style.color.0, "#00FF00");
        }
        other => panic!("expected table, got {other:?}"),
    }
}

#[test]
fn table_wide_vertical_align_shows_only_with_no_cell_selected() {
    let (mut h, id) = table_harness();
    h.editor.ui.table_cell = None;
    let rect = open_table(&mut h);
    assert!(row(&mut h, "Vertical align").is_some(), "row drawn");
    assert_eq!(h.find_texts("Vertical align").len(), 1, "drawn once");
    let bottom = row(&mut h, "Bottom").expect("Bottom");
    assert!(rect.contains(bottom));
    h.click_at(bottom);
    frames(&mut h, 2);
    let all_bottom = |h: &TestHarness| match table_kind(h, &id) {
        coursecraft_course::ObjectKind::Table { rows, .. } => rows
            .iter()
            .flat_map(|r| r.cells.iter())
            .all(|c| c.valign == coursecraft_course::VAlign::Bottom),
        other => panic!("expected table, got {other:?}"),
    };
    assert!(all_bottom(&h), "every cell aligned to the bottom");
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    assert!(!all_bottom(&h), "undo restores the alignment");

    h.editor.ui.table_cell = Some((0, 0));
    frames(&mut h, 3);
    h.scroll_over(rect.center(), -5000.0);
    frames(&mut h, 2);
    // Finding C4: the Layout "Vertical align" row is drawn with a cell
    // selected too (reading the cell's own valign, applying across the
    // range), and the Cell controls no longer draw a duplicate "VAlign"
    // row beside it. (This test's name keeps the old expectation.)
    assert!(
        row(&mut h, "Vertical align").is_some(),
        "Vertical align row with a cell selected"
    );
    assert_eq!(h.find_texts("Vertical align").len(), 1, "drawn once");
    assert!(h.find_texts("VAlign").is_empty(), "no duplicate VAlign row");
}

/// Insert a table, open Properties › Object › Table at its Borders and return the table id and the
/// border diagram's square (the widget inset by the diagram margin).
fn border_diagram_setup(cell: Option<(usize, usize)>) -> (TestHarness, String, egui::Rect) {
    let (mut h, table_id) = table_harness();
    h.editor.ui.table_cell = cell;
    open_table(&mut h);
    let caption = if cell.is_some() {
        "Selected cell: click an edge to add or remove it"
    } else {
        "Whole table: click an edge to add or remove it"
    };
    row(&mut h, caption).expect("border diagram caption");
    // Bring the diagram, drawn just under the caption, fully into view.
    let center = properties_rect(&h).center();
    h.scroll_over(center, -200.0);
    frames(&mut h, 2);
    let square = border_diagram_square(&h);
    (h, table_id, square)
}

fn border_diagram_square(h: &TestHarness) -> egui::Rect {
    let square = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(crate::properties::table_chart::DIAGRAM_LABEL))
        .map(|w| w.bounds.shrink(9.0))
        .expect("border diagram drawn");
    assert!(
        properties_rect(h).contains_rect(square),
        "border diagram is on screen: {square:?}"
    );
    square
}

fn table_rows(h: &TestHarness, table_id: &str) -> Vec<coursecraft_course::TableRow> {
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    match &slide.object(table_id).expect("table").0.kind {
        coursecraft_course::ObjectKind::Table { rows, .. } => rows.clone(),
        other => panic!("expected table, got {other:?}"),
    }
}

#[test]
fn table_border_diagram_click_on_a_drawn_edge_clears_it() {
    let (mut h, table_id, square) = border_diagram_setup(Some((0, 0)));
    assert!(
        h.editor
            .run(
                "table.format_cells",
                serde_json::json!({
                    "slide": "s-intro",
                    "object": table_id,
                    "row": 0,
                    "column": 0,
                    "border": "top",
                    "line": { "color": "#000000", "width": 1.0 },
                }),
            )
            .is_some()
    );
    frames(&mut h, 2);
    let top = egui::pos2(square.left() + square.width() * 0.25, square.top());
    let tip = h.probe_tooltip(top).expect("edge tooltip");
    assert!(
        tip.contains("Top: 1 px #000000, solid"),
        "tooltip names the edge and its line, got {tip:?}"
    );

    h.click_at(top);
    frames(&mut h, 2);
    assert!(
        table_rows(&h, &table_id)[0].cells[0].borders.top.is_none(),
        "clicking a drawn edge clears it"
    );
    assert!(h.editor.session.undo().is_ok());
    assert!(
        table_rows(&h, &table_id)[0].cells[0].borders.top.is_some(),
        "one undo step brings the line back"
    );

    frames(&mut h, 1);
    h.hover_at(square.center() + egui::vec2(0.0, 200.0));
    let left = egui::pos2(square.left(), square.top() + square.height() * 0.25);
    let tip = h.probe_tooltip(left).expect("edge tooltip");
    assert!(
        tip.contains("Left: 2 px #FFFFFF, solid (from the table style)"),
        "an edge the style draws is reported as drawn, got {tip:?}"
    );
}

#[test]
fn table_border_diagram_click_on_an_empty_edge_applies_the_pen_with_its_dash() {
    let (mut h, table_id, square) = border_diagram_setup(Some((0, 0)));
    h.editor.ui.table_pen.color = "#FF0000".into();
    h.editor.ui.table_pen.width = 2.0;
    h.editor.ui.table_pen.dash = coursecraft_course::DashStyle::Dash;
    frames(&mut h, 2);

    let left = egui::pos2(square.left(), square.top() + square.height() * 0.25);
    h.click_at(left);
    frames(&mut h, 2);
    let rows = table_rows(&h, &table_id);
    let line = rows[0].cells[0].borders.left.as_ref().expect("pen applied");
    assert_eq!(line.color.0, "#FF0000");
    assert!((line.width - 2.0).abs() < f32::EPSILON);
    assert_eq!(line.dash, coursecraft_course::DashStyle::Dash);
    assert!(
        rows[0].cells[0].borders.top.is_none() && rows[0].cells[0].borders.right.is_none(),
        "only the clicked edge changes"
    );
    assert!(h.editor.session.undo().is_ok());
    assert!(
        table_rows(&h, &table_id)[0].cells[0].borders.left.is_none(),
        "one click is one undo step"
    );
}

#[test]
fn table_border_diagram_without_a_cell_targets_the_whole_table() {
    let (mut h, table_id, square) = border_diagram_setup(None);
    let rows_before = table_rows(&h, &table_id);
    assert!(rows_before.len() >= 2, "inserted table has several rows");
    let last = rows_before.len() - 1;

    let bottom = egui::pos2(square.left() + square.width() * 0.25, square.bottom());
    h.click_at(bottom);
    frames(&mut h, 2);
    let rows = table_rows(&h, &table_id);
    assert!(
        rows[last].cells.iter().all(|c| c.borders.bottom.is_some()),
        "the bottom edge of the whole table gets the pen"
    );
    assert!(
        rows[0].cells.iter().all(|c| c.borders.bottom.is_none()),
        "inner rows are untouched by the bottom edge"
    );

    let inside_h = egui::pos2(square.left() + square.width() * 0.25, square.center().y);
    h.click_at(inside_h);
    frames(&mut h, 2);
    let rows = table_rows(&h, &table_id);
    assert!(
        rows[0].cells.iter().all(|c| c.borders.bottom.is_some())
            && rows[last].cells.iter().all(|c| c.borders.top.is_some()),
        "the inside horizontal edge draws between every row"
    );
    assert!(
        rows[0].cells.iter().all(|c| c.borders.top.is_none()),
        "the table's top edge stays empty"
    );

    // Clicking it again clears the lines between rows.
    h.click_at(inside_h);
    frames(&mut h, 2);
    let rows = table_rows(&h, &table_id);
    assert!(rows[0].cells.iter().all(|c| c.borders.bottom.is_none()));
    assert!(rows[last].cells.iter().all(|c| c.borders.bottom.is_some()));
}

#[test]
fn table_section_plain_header_keeps_the_header_and_drops_its_default_look() {
    let mut h = harness(true);
    h.editor.selection = crate::Selection::new("s-intro");
    crate::toolbar::insert_table(&mut h.editor);
    frames(&mut h, 2);
    let table_id = h
        .editor
        .selection
        .object
        .clone()
        .expect("inserted table selected");
    h.editor.ui.table_cell = Some((0, 0));
    let read = |h: &TestHarness| -> (bool, bool) {
        match &h
            .editor
            .session
            .course
            .slide("s-intro")
            .expect("slide")
            .object(&table_id)
            .expect("table")
            .0
            .kind
        {
            coursecraft_course::ObjectKind::Table {
                header_row,
                plain_header,
                ..
            } => (*header_row, *plain_header),
            other => panic!("expected table, got {other:?}"),
        }
    };
    let panel_rect = open_table(&mut h);
    let before = read(&h);
    let pos = row(&mut h, "Plain header").expect("Plain header row");
    h.click_at(egui::pos2(panel_rect.min.x + 145.0, pos.y));
    frames(&mut h, 2);
    assert_eq!(read(&h), (before.0, true), "header kept, plain look on");
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    assert_eq!(read(&h), before);
}
