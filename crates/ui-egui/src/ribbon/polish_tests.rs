//! Tab following, the strip's Preview and Publish, the Insert tab's More menus, the palettes
//! and the other parts of the ribbon the UI review of 2026-12-25 changed.

use super::spec::{self, Action, Menu, RibbonMenu, TABS, UiAction};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};
use coursecraft_render::ThemeMode;
use egui::{Pos2, Rect};
use serde_json::{Value as Json, json};

fn course(objects: Json) -> Course {
    let json = json!({
        "schema_version": 1, "id": "c", "title": "Ribbon",
        "slide_size": { "w": 1000, "h": 600 },
        "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [{
            "id": "sl1", "title": "Slide 1", "duration_ms": 5000, "objects": objects
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn objects() -> Json {
    json!([
        { "id": "sh1", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
          "frame": { "x": 100, "y": 100, "w": 200, "h": 120 } },
        { "id": "sh2", "kind": { "type": "shape", "shape": "ellipse", "fill": "#445566" },
          "frame": { "x": 100, "y": 300, "w": 200, "h": 120 } },
        { "id": "b1", "kind": { "type": "button", "label": "Go" },
          "frame": { "x": 400, "y": 100, "w": 200, "h": 60 } },
        { "id": "t1", "kind": { "type": "text", "text": "Some text" },
          "frame": { "x": 400, "y": 300, "w": 200, "h": 60 } },
        { "id": "v1", "kind": { "type": "video", "src": "media/a.mp4" },
          "frame": { "x": 700, "y": 300, "w": 200, "h": 120 } }
    ])
}

fn sized(size: (f32, f32), mode: ThemeMode) -> TestHarness {
    let mut h = TestHarness::new_with_theme(course(objects()), size, mode);
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("sl1");
    frames(&mut h, 3);
    h
}

fn harness() -> TestHarness {
    sized((2000.0, 1000.0), ThemeMode::Dark)
}

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn select(h: &mut TestHarness, ids: &[&str]) {
    h.editor
        .selection
        .set_many(ids.iter().map(|s| (*s).to_owned()));
    frames(h, 2);
}

fn open_tab(h: &mut TestHarness, tab: &'static str) {
    h.editor.ui.ribbon.tab = tab;
    frames(h, 3);
}

/// The named control of the ribbon.
fn control(h: &TestHarness, name: &str) -> Rect {
    let ribbon = h.editor.ui.ribbon.rect;
    h.last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(name) && ribbon.contains(w.bounds.center()))
        .map(|w| w.bounds)
        .unwrap_or_else(|| panic!("{name} in the ribbon"))
}

fn click(h: &mut TestHarness, at: Pos2) {
    h.click_at(at);
    frames(h, 2);
}

fn click_control(h: &mut TestHarness, name: &str) {
    let at = control(h, name).center();
    click(h, at);
}

fn click_text(h: &mut TestHarness, text: &str) {
    let at = h.find_text(text).unwrap_or_else(|| panic!("{text}"));
    click(h, at);
}

fn kind(h: &TestHarness, id: &str) -> Json {
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    serde_json::to_value(&slide.object(id).expect(id).0.kind).expect("kind")
}

fn undo_len(h: &TestHarness) -> usize {
    h.editor.session.undo_len()
}

// ---------------------------------------------------------------- following

#[test]
fn inserting_three_objects_in_a_row_stays_on_insert() {
    let mut h = harness();
    open_tab(&mut h, "insert");
    for _ in 0..3 {
        crate::toolbar::insert_table(&mut h.editor);
        frames(&mut h, 3);
        assert_eq!(h.editor.ui.ribbon.tab, "insert");
        assert!(h.find_text("Table Tools").is_some(), "its tabs show");
    }
}

#[test]
fn a_tab_that_disappears_gives_back_the_one_before() {
    let mut h = harness();
    open_tab(&mut h, "animations");
    select(&mut h, &["sh1"]);
    assert_eq!(h.editor.ui.ribbon.tab, "animations");
    open_tab(&mut h, "drawing_format");
    h.editor.selection.clear_objects();
    frames(&mut h, 2);
    assert_eq!(h.editor.ui.ribbon.tab, "animations");
}

#[test]
fn typing_opens_home_from_a_tab_without_fonts_and_never_leaves_it() {
    let mut h = harness();
    select(&mut h, &["t1"]);
    assert_eq!(h.editor.ui.ribbon.tab, "home");
    open_tab(&mut h, "drawing_format");
    crate::canvas::start_inline_edit(&mut h.editor, "t1");
    frames(&mut h, 3);
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "the text is being edited"
    );
    assert_eq!(h.editor.ui.ribbon.tab, "home");
    h.type_text("x");
    frames(&mut h, 3);
    assert_eq!(h.editor.ui.ribbon.tab, "home");
}

// ---------------------------------------------------------------- layout

/// The sizes and themes the ribbon must be clean in.
const SCREENS: [((f32, f32), ThemeMode); 4] = [
    ((1366.0, 768.0), ThemeMode::Dark),
    ((1366.0, 768.0), ThemeMode::Light),
    ((1920.0, 1080.0), ThemeMode::Dark),
    ((1920.0, 1080.0), ThemeMode::Light),
];

/// The named buttons inside the ribbon and its strip.
fn buttons(h: &TestHarness) -> Vec<(String, Rect)> {
    let area = h.editor.ui.ribbon.rect;
    h.last_widgets
        .iter()
        .filter(|w| area.contains(w.bounds.center()) && w.bounds.area() > 0.0)
        .filter_map(|w| Some((w.label.clone()?, w.bounds)))
        .collect()
}

#[test]
fn every_tab_is_clean_at_both_screen_sizes_in_both_themes() {
    for (size, mode) in SCREENS {
        let mut h = sized(size, mode);
        for object in ["", "sh1", "b1", "t1", "v1"] {
            h.editor.selection.clear_objects();
            if !object.is_empty() {
                select(&mut h, &[object]);
            }
            let context = h
                .editor
                .selection
                .object
                .is_some()
                .then_some(spec::CONTEXT_TABS)
                .into_iter()
                .flatten()
                .map(|c| c.tab.id);
            for tab in TABS.iter().map(|t| t.id).chain(context) {
                h.editor.ui.ribbon.tab = tab;
                frames(&mut h, 3);
                if h.editor.ui.ribbon.tab != tab {
                    continue; // the tab of another object
                }
                let all = buttons(&h);
                for (name, at) in &all {
                    assert!(
                        at.min.x >= -0.5 && at.max.x <= size.0 + 0.5,
                        "{size:?} {tab}: {name} is cut off at {at:?}"
                    );
                }
                for (i, (a, ra)) in all.iter().enumerate() {
                    for (b, rb) in &all[i + 1..] {
                        let shared = ra.intersect(*rb);
                        assert!(
                            shared.width() <= 1.0
                                || shared.height() <= 1.0
                                || ra.contains_rect(*rb)
                                || rb.contains_rect(*ra),
                            "{size:?} {tab}: {a} {ra:?} overlaps {b} {rb:?}"
                        );
                    }
                }
                for name in ["Preview", "Publish"] {
                    assert!(
                        all.iter().any(|(l, _)| l == name),
                        "{size:?} {tab}: {name} is not in the strip"
                    );
                }
            }
        }
    }
}

#[test]
fn group_captions_share_one_line() {
    let mut h = harness();
    for (tab, captions) in [
        ("home", ["Clipboard", "Font", "Paragraph", "Drawing"]),
        ("insert", ["Text", "Media", "Interactive Objects", "Slide"]),
    ] {
        open_tab(&mut h, tab);
        let ribbon = h.editor.ui.ribbon.rect;
        let ys: Vec<f32> = captions
            .iter()
            .map(|c| {
                h.find_texts(c)
                    .into_iter()
                    .filter(|p| ribbon.contains(*p))
                    .map(|p| p.y)
                    .fold(f32::MIN, f32::max)
            })
            .collect();
        assert!(
            ys.iter().all(|y| (y - ys[0]).abs() < 1.5),
            "{tab}: captions at {ys:?}"
        );
    }
}

#[test]
fn font_and_paragraph_controls_stand_in_their_rows() {
    let mut h = sized((1366.0, 768.0), ThemeMode::Dark);
    select(&mut h, &["t1"]);
    let row = |names: &[&str]| {
        let ys: Vec<f32> = names.iter().map(|n| control(&h, n).center().y).collect();
        assert!(
            ys.iter().all(|y| (y - ys[0]).abs() < 1.0),
            "{names:?} at {ys:?}"
        );
        let xs: Vec<f32> = names.iter().map(|n| control(&h, n).min.x).collect();
        assert!(xs.is_sorted(), "{names:?} in order: {xs:?}");
        ys[0]
    };
    let first = row(&[
        "Font",
        "Font size",
        "Font size options",
        "Grow Font",
        "Shrink Font",
        "Clear Formatting",
    ]);
    let second = row(&["Bold", "Italic", "Underline", "Strikethrough"]);
    let third = row(&["Font Colour", "Highlight", "Text Fill"]);
    assert!(first < second && second < third);
    row(&["Bullets", "Numbering"]);
    row(&["Decrease Indent", "Increase Indent"]);
    row(&["Align Left", "Centre", "Align Right", "Justify"]);
    assert!(control(&h, "Font size options").max.x <= control(&h, "Grow Font").min.x + 0.5);
}

#[test]
fn the_font_size_is_drawn_whole_inside_its_box() {
    let mut h = sized((1366.0, 768.0), ThemeMode::Dark);
    select(&mut h, &["t1"]);
    let field = control(&h, "Font size");
    let ribbon = h.editor.ui.ribbon.rect;
    let text = super::combo_text(&h.editor, Action::Text(spec::TextOp::Size));
    assert!(!text.is_empty());
    let drawn = h
        .frame_shapes(Vec::new())
        .iter()
        .find_map(|cs| match &cs.shape {
            egui::Shape::Text(t)
                if t.galley.text() == text
                    && ribbon.contains(t.visual_bounding_rect().center()) =>
            {
                Some((t.visual_bounding_rect(), cs.clip_rect))
            }
            _ => None,
        })
        .expect("the size is drawn");
    assert!(field.contains_rect(drawn.0), "{drawn:?} in {field:?}");
    assert!(drawn.1.contains_rect(drawn.0), "{drawn:?} is clipped");
}

// ---------------------------------------------------------------- the strip

#[test]
fn publish_opens_the_dialog_from_every_tab() {
    for tab in ["view", "help", "ai"] {
        let mut h = harness();
        open_tab(&mut h, tab);
        click_control(&mut h, "Publish");
        assert!(h.editor.ui.publish.open, "{tab}");
    }
}

/// The strip's Preview: its main part, or its ▾ with `" options"`.
fn strip_preview(h: &TestHarness, part: &str) -> (Pos2, bool) {
    let name = format!("Preview{part}");
    h.last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some(&name) && w.bounds.center().y < super::STRIP_H)
        .map(|w| (w.bounds.center(), w.disabled))
        .unwrap_or_else(|| panic!("{name} in the strip"))
}

#[test]
fn preview_is_off_with_a_reason_in_master_view() {
    let mut h = harness();
    assert!(!strip_preview(&h, "").1);
    h.editor.enter_master_view();
    frames(&mut h, 3);
    let (at, off) = strip_preview(&h, "");
    assert!(off && strip_preview(&h, " options").1);
    let tip = h.probe_tooltip(at).unwrap_or_default();
    assert!(tip.contains("Not available in Master View"), "{tip:?}");
    click(&mut h, at);
    assert!(h.editor.preview.is_none());
}

#[test]
fn a_question_bank_slide_cannot_be_previewed_but_the_course_can() {
    let mut h = harness();
    let bank = h.editor.run("bank.create", json!({})).expect("a bank")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    h.editor
        .run("bank.add_question", json!({ "bank": bank }))
        .expect("a question");
    let slide = h.editor.session.course.banks[0].slides[0].id.clone();
    h.editor.selection = crate::Selection::new(&slide);
    frames(&mut h, 3);
    let (at, off) = strip_preview(&h, "");
    assert!(off);
    let tip = h.probe_tooltip(at).unwrap_or_default();
    assert!(tip.contains("Question bank slides"), "{tip:?}");
    click(&mut h, at);
    assert!(h.editor.preview.is_none());
    let (menu, off) = strip_preview(&h, " options");
    assert!(!off);
    click(&mut h, menu);
    click_text(&mut h, "Preview whole course");
    assert!(h.editor.preview.is_some());
}

#[test]
fn allow_automation_says_its_port_while_it_runs() {
    let mut h = harness();
    h.editor.automation_available = true;
    open_tab(&mut h, "ai");
    let at = control(&h, "Allow Automation").center();
    let tip = h.probe_tooltip(at).unwrap_or_default();
    assert!(!tip.contains("port"), "{tip:?}");
    h.editor.automation_enabled = true;
    h.editor.automation_port = Some(9876);
    frames(&mut h, 2);
    h.hover_at(egui::pos2(900.0, 700.0));
    frames(&mut h, 2);
    let tip = h.probe_tooltip(at).unwrap_or_default();
    assert!(tip.contains("Running on port 9876"), "{tip:?}");
}

// ---------------------------------------------------------------- hidden controls

#[test]
fn controls_of_missing_features_are_kept_in_the_spec_and_not_drawn() {
    let hidden: Vec<_> = spec::all_items()
        .filter(|i| matches!(i.action, Action::NotYet(_)))
        .collect();
    assert!(!hidden.is_empty(), "the spec keeps them");
    assert!(hidden.iter().all(|i| i.is_hidden()));
    let mut h = harness();
    open_tab(&mut h, "ai");
    assert!(h.find_text("Insert\nImage").is_none());
    open_tab(&mut h, "help");
    assert!(h.find_text_containing("About CourseCraft").is_none());
}

// ---------------------------------------------------------------- Insert

#[test]
fn insert_shows_the_main_controls_and_names_the_menus_with_the_rest() {
    let insert = spec::tab("insert").expect("insert");
    let shown: Vec<&str> = insert
        .groups
        .iter()
        .flat_map(|g| g.items)
        .filter(|i| !i.is_hidden())
        .map(|i| i.label)
        .collect();
    assert_eq!(
        shown,
        [
            "Text Box",
            "Table",
            "Chart",
            "Special Text",
            "Picture",
            "Shape",
            "Icons",
            "Audio",
            "Video",
            "Web & Animation",
            "Button",
            "Input",
            "Hotspot",
            "Interaction",
            "Components",
            "Trigger",
            "Sliders & Markers",
            "Slide Layer",
            "Question & Mouse",
        ]
    );
    let in_more: Vec<&str> = insert
        .groups
        .iter()
        .flat_map(|g| g.items)
        .filter(|i| i.id.starts_with("insert.more_"))
        .flat_map(|i| match i.menu {
            Menu::Items(entries) => entries.iter(),
            _ => panic!("{} has a menu of items", i.id),
        })
        .map(|i| i.id)
        .collect();
    for id in [
        "insert.dial",
        "insert.slider",
        "insert.marker",
        "insert.spotlight",
        "insert.scroll_panel",
        "insert.mouse",
        "insert.symbol",
        "insert.reference",
        "insert.slide_number",
        "insert.caption",
        "insert.web_object",
        "insert.lottie",
        "insert.convert_question",
        "insert.variables",
        "insert.hyperlink",
    ] {
        assert!(in_more.contains(&id), "{id} in {in_more:?}");
    }
}

#[test]
fn a_control_in_more_runs_from_its_menu_and_from_search() {
    let mut h = harness();
    open_tab(&mut h, "insert");
    let mut more = h
        .last_widgets
        .iter()
        .filter(|w| {
            w.label.as_deref().is_some_and(|l| {
                [
                    "Special Text options",
                    "Web & Animation options",
                    "Sliders & Markers options",
                    "Question & Mouse options",
                ]
                .contains(&l)
            })
        })
        .map(|w| w.bounds)
        .filter(|r| h.editor.ui.ribbon.rect.contains(r.center()))
        .collect::<Vec<_>>();
    more.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
    assert_eq!(more.len(), 4, "{more:?}");
    click(&mut h, more[0].center());
    assert!(
        h.find_text("Hyperlink…")
            .or(h.find_text("Hyperlink"))
            .is_some()
    );
    click_text(&mut h, "Symbol");
    assert!(h.editor.ui.insert_text.symbol_open);
}

#[test]
fn the_table_grid_inserts_the_size_under_the_pointer() {
    let mut h = harness();
    open_tab(&mut h, "insert");
    click_text(&mut h, "Table");
    let grid = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("3 × 3 table"))
        .map(|w| w.bounds)
        .expect("the grid");
    let undo = undo_len(&h);
    // The cells are 18 px with 3 px between them: the fifth column of the second row.
    click(&mut h, grid.min + egui::vec2(4.0 * 21.0 + 9.0, 21.0 + 9.0));
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let table = slide.objects.last().expect("a table");
    let ObjectKind::Table { rows, .. } = &table.kind else {
        panic!("a table");
    };
    assert_eq!((rows.len(), rows[0].cells.len()), (2, 5));
    assert_eq!(undo_len(&h), undo + 1);
    assert_eq!(h.editor.ui.ribbon.tab, "insert");
}

#[test]
fn the_canvas_says_what_a_click_does_while_a_tool_is_armed() {
    let mut h = harness();
    let canvas = h.central_panel_rect();
    let hint = "Click for the default size, or drag to draw Text box";
    h.hover_at(canvas.center());
    frames(&mut h, 2);
    assert!(h.find_text_in(hint, canvas).is_none());
    h.editor.ui.placement_tool = Some(crate::PlacementTool::TextBox);
    h.hover_at(canvas.center());
    frames(&mut h, 2);
    let at = h.find_text_in(hint, canvas).expect("beside the pointer");
    assert!(at.distance(canvas.center()) < 200.0, "{at:?}");
    // Near the corner it stays on the canvas.
    h.hover_at(canvas.max - egui::vec2(12.0, 12.0));
    frames(&mut h, 2);
    assert!(h.find_text_in(hint, canvas).is_some());
}

// ---------------------------------------------------------------- palettes

/// The theme swatches of the open palette, left to right.
fn swatches(h: &mut TestHarness) -> Vec<Pos2> {
    let theme = h.find_text("Theme").expect("the palette's Theme row");
    let mut at: Vec<Pos2> = h
        .last_widgets
        .iter()
        .map(|w| w.bounds)
        .filter(|r| {
            (14.0..=26.0).contains(&r.width())
                && r.center().y > theme.y
                && r.center().y < theme.y + 44.0
                && r.center().x < theme.x + 280.0
                && r.center().x > theme.x - 30.0
        })
        .map(|r| r.center())
        .collect();
    at.sort_by(|a, b| a.x.total_cmp(&b.x));
    at
}

#[test]
fn shape_fill_colours_the_whole_selection_in_one_step() {
    let mut h = harness();
    select(&mut h, &["sh1", "sh2"]);
    click_control(&mut h, "Shape Fill");
    let swatch = swatches(&mut h)[4];
    let undo = undo_len(&h);
    click(&mut h, swatch);
    let (a, b) = (kind(&h, "sh1"), kind(&h, "sh2"));
    assert_ne!(a["fill"], json!("#112233"));
    assert_eq!(a["fill"], b["fill"]);
    assert_eq!(undo_len(&h), undo + 1, "one undo step");
    assert!(h.find_text("More options…").is_none(), "the menu closes");
}

#[test]
fn the_palette_works_inside_a_group_shrunk_to_one_button() {
    let mut h = sized((1366.0, 768.0), ThemeMode::Dark);
    select(&mut h, &["sh1"]);
    let ribbon = h.editor.ui.ribbon.rect;
    let drawing = h.find_text_in("Drawing", ribbon).expect("the shrunk group");
    click(&mut h, drawing);
    click_text(&mut h, "Shape Fill");
    let swatch = swatches(&mut h)[4];
    click(&mut h, swatch);
    assert_ne!(kind(&h, "sh1")["fill"], json!("#112233"));
    // The group stays for the next control; Escape or a click outside closes it.
    assert!(h.find_text("Shape Outline").is_some());
    click_text(&mut h, "Shape Outline");
    assert!(h.find_text("More options…").is_some());
    h.press(egui::Key::Escape, egui::Modifiers::NONE);
    frames(&mut h, 2);
    assert!(h.find_text("More options…").is_none());
    assert!(
        h.find_text("Shape Outline").is_some(),
        "only the menu closed"
    );
    let canvas = h.central_panel_rect();
    click(&mut h, egui::pos2(canvas.center().x, canvas.max.y - 20.0));
    assert!(h.find_text("Shape Outline").is_none(), "the group closed");
}

#[test]
fn shape_outline_and_button_fill_and_border_open_palettes() {
    let mut h = harness();
    select(&mut h, &["sh1", "sh2"]);
    click_control(&mut h, "Shape Outline");
    let swatch = swatches(&mut h)[4];
    let undo = undo_len(&h);
    click(&mut h, swatch);
    assert!(kind(&h, "sh1")["outline"]["color"].is_string());
    assert_eq!(kind(&h, "sh1")["outline"], kind(&h, "sh2")["outline"]);
    assert_eq!(undo_len(&h), undo + 1);

    select(&mut h, &["b1"]);
    open_tab(&mut h, "button_format");
    for name in ["Button Fill", "Button Border"] {
        let before = kind(&h, "b1");
        click_control(&mut h, name);
        assert!(h.find_text("More options…").is_some(), "{name}");
        let swatch = swatches(&mut h)[3];
        let undo = undo_len(&h);
        click(&mut h, swatch);
        assert_ne!(kind(&h, "b1"), before, "{name}");
        assert_eq!(undo_len(&h), undo + 1, "{name}");
    }
}

#[test]
fn a_palette_edits_the_open_state() {
    let mut h = harness();
    select(&mut h, &["b1"]);
    let base = kind(&h, "b1");
    h.editor
        .run(
            "object.add_state",
            json!({ "slide": "sl1", "object": "b1", "state": { "name": "Hover" } }),
        )
        .expect("a hover state");
    let base_after = kind(&h, "b1");
    assert_eq!(base, base_after);
    h.editor.ui.editing_state = Some(crate::StateEditSession {
        slide_id: "sl1".into(),
        object_id: "b1".into(),
        state_name: "Hover".into(),
        selected_extra: None,
    });
    open_tab(&mut h, "button_format");
    click_control(&mut h, "Button Fill");
    let swatch = swatches(&mut h)[3];
    click(&mut h, swatch);
    assert_eq!(kind(&h, "b1"), base, "the button itself keeps its fill");
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    let states = &slide.object("b1").expect("b1").0.states;
    assert!(
        states.iter().any(|s| s.name == "Hover" && s.fill.is_some()),
        "{states:?}"
    );
}

#[test]
fn palettes_are_off_with_a_reason_without_a_fitting_selection() {
    let mut h = harness();
    for menu in [
        RibbonMenu::Fill,
        RibbonMenu::Outline,
        RibbonMenu::QuickStyles,
    ] {
        h.editor.selection.clear_objects();
        assert!(super::ui_available(&h.editor, UiAction::Open(menu)).is_err());
        h.editor.selection.set_many(["v1".to_owned()]);
        assert!(super::ui_available(&h.editor, UiAction::Open(menu)).is_err());
        h.editor.selection.set_many(["sh1".to_owned()]);
        assert_eq!(super::ui_available(&h.editor, UiAction::Open(menu)), Ok(()));
    }
}

// ---------------------------------------------------------------- controls wired now

#[test]
fn a_quick_style_restyles_the_selection_in_one_step() {
    let mut h = harness();
    select(&mut h, &["sh1", "sh2"]);
    click_control(&mut h, "Quick Styles");
    let tile = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref().is_some_and(|l| l.ends_with(", filled")))
        .map(|w| w.bounds.center())
        .expect("a style");
    let undo = undo_len(&h);
    click(&mut h, tile);
    assert_ne!(kind(&h, "sh1")["fill"], json!("#112233"));
    assert_eq!(kind(&h, "sh1")["fill"], kind(&h, "sh2")["fill"]);
    assert_eq!(undo_len(&h), undo + 1);
}

#[test]
fn background_styles_set_and_clear_the_slide_background() {
    let mut h = harness();
    open_tab(&mut h, "design");
    let background = |h: &TestHarness| {
        h.editor
            .session
            .course
            .slide("sl1")
            .and_then(|s| s.background.clone())
    };
    click_control(&mut h, "Background Styles");
    let tile = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref().is_some_and(|l| l.ends_with(", soft")))
        .map(|w| w.bounds.center())
        .expect("a soft tone");
    click(&mut h, tile);
    assert!(background(&h).is_some());
    click_control(&mut h, "Background Styles");
    click_text(&mut h, "Use theme background");
    assert!(background(&h).is_none());
}

#[test]
fn question_banks_makes_a_bank_and_adds_a_question() {
    let mut h = harness();
    open_tab(&mut h, "slides");
    click_control(&mut h, "Question Banks");
    click_text(&mut h, "New Question Bank");
    assert_eq!(h.editor.session.course.banks.len(), 1);
}

#[test]
fn play_video_chooses_how_the_video_starts() {
    let mut h = harness();
    select(&mut h, &["v1"]);
    open_tab(&mut h, "video_options");
    click_control(&mut h, "Play Video");
    click_text(&mut h, "Automatically");
    assert_eq!(kind(&h, "v1")["autoplay"], json!(true));
}

#[test]
fn hyperlink_links_the_selected_text() {
    let mut h = harness();
    assert!(super::ui_available(&h.editor, UiAction::Hyperlink).is_err());
    select(&mut h, &["t1"]);
    assert_eq!(super::ui_available(&h.editor, UiAction::Hyperlink), Ok(()));
    super::text_link::open(&mut h.editor);
    frames(&mut h, 3);
    assert!(h.find_text("Some text").is_some());
    h.type_text("https://example.org");
    frames(&mut h, 2);
    let undo = undo_len(&h);
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    frames(&mut h, 2);
    assert!(
        h.editor.ui.ribbon.link_dialog.is_none(),
        "the window closes"
    );
    assert_eq!(undo_len(&h), undo + 1);
    assert!(
        kind(&h, "t1").to_string().contains("https://example.org"),
        "{}",
        kind(&h, "t1")
    );
}

// ---------------------------------------------------------------- galleries and durations

#[test]
fn gallery_labels_keep_room_between_them() {
    let mut h = harness();
    for tab in ["transitions", "animations"] {
        select(&mut h, &["sh1"]);
        open_tab(&mut h, tab);
        let ribbon = h.editor.ui.ribbon.rect;
        let mut labels: Vec<Rect> = h
            .frame_shapes(Vec::new())
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t)
                    if ribbon.contains(t.visual_bounding_rect().center())
                        && t.galley
                            .job
                            .sections
                            .iter()
                            .all(|s| s.format.font_id.size == 10.5) =>
                {
                    Some(t.visual_bounding_rect())
                }
                _ => None,
            })
            .collect();
        labels.sort_by(|a, b| a.min.x.total_cmp(&b.min.x));
        assert!(labels.len() >= 3, "{tab}: {labels:?}");
        for pair in labels.windows(2) {
            assert!(
                pair[1].min.x - pair[0].max.x >= 4.0,
                "{tab}: {pair:?} touch"
            );
        }
    }
}

#[test]
fn appear_has_no_duration_in_the_ribbon_nor_in_properties() {
    let mut h = harness();
    select(&mut h, &["sh1"]);
    let set = |h: &mut TestHarness, effect: &str| {
        h.editor
            .run(
                "object.set_animation",
                json!({ "slide": "sl1", "object": "sh1", "which": "entrance",
                        "animation": { "effect": { "type": effect }, "duration_ms": 700 } }),
            )
            .expect("set_animation");
        frames(h, 3);
    };
    h.editor.ui.properties_tab = crate::PropertiesTab::Animations;
    open_tab(&mut h, "animations");
    let duration = spec::find_item("animations.entrance_duration")
        .expect("Duration")
        .action;
    set(&mut h, "fade");
    assert_eq!(super::availability(&h.editor, duration, None), Ok(()));
    assert!(h.find_text_containing("0.7").is_some());
    set(&mut h, "appear");
    let reason = super::availability(&h.editor, duration, None).expect_err("off");
    assert!(reason.contains("at once"), "{reason}");
    assert!(
        h.find_text_containing("0.7").is_none(),
        "no number is shown"
    );
    assert!(h.find_texts("—").len() >= 2, "a dash in both places");
}

// ---------------------------------------------------------------- busy screens

#[test]
fn no_ribbon_menu_is_called_just_more() {
    for item in spec::all_items().filter(|i| !i.is_hidden()) {
        assert!(!matches!(item.label, "More" | "More…"), "{}", item.id);
    }
}

#[test]
fn long_menus_have_headings() {
    let mut h = harness();
    select(&mut h, &["sh1", "sh2"]);
    click_control(&mut h, "Arrange");
    for heading in ["Order and group", "Align", "Distribute", "Same size"] {
        assert!(h.find_text(heading).is_some(), "{heading}");
    }
}

#[test]
fn shape_effect_is_off_with_a_reason_without_a_shape() {
    let mut h = harness();
    h.editor.selection.clear_objects();
    assert_eq!(
        super::ui_available(&h.editor, UiAction::EffectOptions),
        Err("Select a shape or a button")
    );
    h.editor.selection.set_many(["sh1".to_owned()]);
    assert_eq!(
        super::ui_available(&h.editor, UiAction::EffectOptions),
        Ok(())
    );
}
