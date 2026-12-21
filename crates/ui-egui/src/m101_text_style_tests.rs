//! Properties › Object › Text and Object › Style (`docs/ui/panels.md`): the Text and
//! Shape Style settings panels' rows moved into these sections. Text: Common rows are
//! font, weight, size, style, colour, alignment and the text; More… adds the Font,
//! Paragraph and Text Box rows. Style: Common rows are the shape, fill and outline;
//! More… adds gradient and picture fills, dashes and corners, a picture's frame and
//! shape, and the effects. Their launchers, and editing text, open them.

use crate::PropertiesTab;
use crate::dock::{self, Panel};
use crate::panels::{self, Section};
use crate::ribbon::spec::{self, Action, UiAction};
use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};

fn course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "ts", "title": "Text and style",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc1", "title": "Scene", "slides": [{
            "id": "sl1", "title": "Slide", "duration_ms": 5000,
            "objects": [
                { "id": "txt", "kind": { "type": "text", "text": "One\nTwo" },
                  "frame": { "x": 80, "y": 80, "w": 400, "h": 120 } },
                { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233",
                    "outline": { "color": "#000000", "width": 2.0 } },
                  "frame": { "x": 600, "y": 80, "w": 200, "h": 120 } },
                { "id": "btn", "kind": { "type": "button", "label": "Go",
                    "outline": { "color": "#000000", "width": 2.0 } },
                  "frame": { "x": 80, "y": 400, "w": 200, "h": 60 } },
                { "id": "pic", "kind": { "type": "image", "src": "media/pic.png" },
                  "frame": { "x": 600, "y": 400, "w": 200, "h": 120 } }
            ]
        }] }]
    });
    Course::from_json(&json.to_string()).expect("valid course")
}

fn harness() -> TestHarness {
    harness_sized((1600.0, 900.0))
}

/// A window tall enough for a whole section with its More… rows: a label drawn off
/// screen is not painted, so counting needs every row on screen at once.
fn tall_harness() -> TestHarness {
    harness_sized((1600.0, 4000.0))
}

fn harness_sized(size: (f32, f32)) -> TestHarness {
    let mut h = TestHarness::new_with_size(course(), size);
    h.editor.ui.dock.enabled = true;
    h.editor.ui.ribbon.visible = true;
    h.inspectors_take_the_right_column();
    h.editor.selection = crate::Selection::new("sl1");
    frames(&mut h, 3);
    h
}

fn frames(h: &mut TestHarness, n: usize) {
    for _ in 0..n {
        h.idle_frame();
    }
}

fn select(h: &mut TestHarness, id: &str) {
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.object = Some(id.into());
    frames(h, 2);
}

fn properties_rect(h: &TestHarness) -> egui::Rect {
    h.editor
        .ui
        .dock
        .rect(Panel::Properties)
        .expect("Properties drawn")
}

/// Open Properties at `section`, as a launcher does, with only that section expanded.
fn open(h: &mut TestHarness, section: Section) -> egui::Rect {
    panels::open_at(&mut h.editor, Panel::Properties, Some(section));
    h.collapse_sections_except(&[section]);
    frames(h, 4);
    properties_rect(h)
}

/// The label's position, scrolling the right column to it when it is below the fold.
fn row(h: &mut TestHarness, label: &str) -> Option<egui::Pos2> {
    h.scroll_right_panel_to(label)
}

/// How many times `label` is drawn inside Properties (in a [`tall_harness`], where the
/// open section fits on screen).
fn count_in_properties(h: &mut TestHarness, label: &str) -> usize {
    let rect = properties_rect(h);
    for _ in 0..10 {
        h.scroll_over(rect.center(), 2000.0);
    }
    h.find_texts(label)
        .into_iter()
        .filter(|p| rect.contains(*p))
        .count()
}

fn group_launcher(tab_id: &str, group_id: &str) -> Action {
    let tab = spec::TABS
        .iter()
        .find(|t| t.id == tab_id)
        .or_else(|| {
            spec::CONTEXT_TABS
                .iter()
                .map(|c| &c.tab)
                .find(|t| t.id == tab_id)
        })
        .expect("tab");
    tab.groups
        .iter()
        .find(|g| g.id == group_id)
        .and_then(|g| g.launcher)
        .expect("launcher")
}

fn dispatch(h: &mut TestHarness, action: Action) {
    let mut requests = Vec::new();
    crate::ribbon::dispatch_action(&mut h.editor, action, &h.ctx, &mut requests);
    frames(h, 4);
}

/// Close Properties' sections and More… links and switch tab, so a launcher has
/// everything to reveal.
fn hide_section(h: &mut TestHarness, section: Section) {
    let sections = &mut h.editor.ui.panels.sections;
    sections.set_more_open(section, false);
    sections.set_collapsed(section, true);
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    frames(h, 1);
}

fn assert_revealed(h: &mut TestHarness, section: Section, more_label: &str, what: &str) {
    assert!(dock::is_open(&h.editor, Panel::Properties), "{what}");
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object, "{what}");
    let sections = &h.editor.ui.panels.sections;
    assert!(!sections.is_collapsed(section), "{what}: expanded");
    assert!(sections.is_more_open(section), "{what}: More… open");
    assert!(
        row(h, more_label).is_some(),
        "{what}: the More-only row {more_label} is drawn"
    );
}

fn text_paragraphs(h: &TestHarness) -> Vec<coursecraft_course::Paragraph> {
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    match &slide.object("txt").expect("txt").0.kind {
        ObjectKind::Text { paragraphs, .. } => paragraphs.clone(),
        other => panic!("expected text, got {other:?}"),
    }
}

fn shape_glow(h: &TestHarness) -> bool {
    let slide = h.editor.session.course.slide("sl1").expect("slide");
    slide.object("box").expect("box").0.glow.is_some()
}

fn start_editing_text(h: &mut TestHarness) {
    select(h, "txt");
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "sl1".into(),
        object: "txt".into(),
        buffer: "One\nTwo".into(),
        original: "One\nTwo".into(),
        is_button: false,
        is_shape: false,
        cell: None,
        just_entered: true,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: 0,
        state_name: None,
        extra_id: None,
    });
}

#[test]
fn font_and_paragraph_launchers_open_properties_at_object_text_with_more_open() {
    for group in ["font", "paragraph"] {
        let action = group_launcher("home", group);
        assert_eq!(
            action,
            Action::Ui(UiAction::PanelAt(
                Panel::Properties,
                Some(Section::ObjectText)
            )),
            "{group}"
        );
        let mut h = harness();
        select(&mut h, "txt");
        hide_section(&mut h, Section::ObjectText);
        dispatch(&mut h, action);
        assert_revealed(&mut h, Section::ObjectText, "Space before", group);
    }
}

#[test]
fn view_text_opens_properties_at_object_text() {
    let item = spec::TABS
        .iter()
        .flat_map(|t| t.groups.iter())
        .flat_map(|g| g.items.iter())
        .find(|i| i.id == "view.panel_text")
        .expect("View › Text");
    let mut h = harness();
    select(&mut h, "txt");
    hide_section(&mut h, Section::ObjectText);
    dispatch(&mut h, item.action);
    assert_revealed(&mut h, Section::ObjectText, "Tab stops", "View › Text");
}

#[test]
fn style_launchers_open_properties_at_object_style_with_more_open() {
    for (tab, group, object) in [
        ("home", "drawing", "box"),
        ("drawing_format", "shape_styles", "box"),
        ("button_format", "button_styles", "btn"),
        ("picture_format", "picture_styles", "pic"),
    ] {
        let action = group_launcher(tab, group);
        assert_eq!(
            action,
            Action::Ui(UiAction::PanelAt(
                Panel::Properties,
                Some(Section::ObjectStyle)
            )),
            "{group}"
        );
        let mut h = harness();
        select(&mut h, object);
        hide_section(&mut h, Section::ObjectStyle);
        dispatch(&mut h, action);
        assert_revealed(&mut h, Section::ObjectStyle, "Glow", group);
    }
}

#[test]
fn shape_fill_outline_and_effect_open_object_style() {
    let mut h = harness();
    select(&mut h, "box");
    for id in [
        "drawing_fmt.fill",
        "drawing_fmt.outline",
        "drawing_fmt.effect",
    ] {
        let item = spec::CONTEXT_TABS
            .iter()
            .flat_map(|c| c.tab.groups.iter())
            .flat_map(|g| g.items.iter())
            .find(|i| i.id == id)
            .expect("item");
        hide_section(&mut h, Section::ObjectStyle);
        let action = if id == "drawing_fmt.effect" {
            assert_eq!(item.action, Action::Ui(UiAction::EffectOptions));
            item.action
        } else {
            item.action
        };
        dispatch(&mut h, action);
        assert_revealed(&mut h, Section::ObjectStyle, "Glow", id);
    }
}

#[test]
fn effect_options_unavailable_while_editing_a_state() {
    let mut h = harness();
    select(&mut h, "box");
    assert!(crate::ribbon::ui_available(&h.editor, UiAction::EffectOptions).is_ok());
    let fill = UiAction::PanelAt(Panel::Properties, Some(Section::ObjectStyle));
    h.editor.ui.editing_state = Some(crate::StateEditSession {
        slide_id: "sl1".to_owned(),
        object_id: "box".to_owned(),
        state_name: "hover".to_owned(),
        selected_extra: None,
    });
    assert!(crate::ribbon::ui_available(&h.editor, UiAction::EffectOptions).is_err());
    assert!(
        crate::ribbon::ui_available(&h.editor, fill).is_ok(),
        "the fill launcher edits the state's fill"
    );
}

#[test]
fn text_rows_drawn_once() {
    let mut h = tall_harness();
    select(&mut h, "txt");
    open(&mut h, Section::ObjectText);
    // "Font" is both a row and the first More… sub-heading, so it is not counted.
    for label in [
        "Weight",
        "Font size",
        "Align",
        "Space before",
        "Tab stops",
        "Columns",
        "Caps",
        "Underline",
        "Autofit",
    ] {
        assert!(row(&mut h, label).is_some(), "{label} drawn");
        assert_eq!(count_in_properties(&mut h, label), 1, "{label} drawn once");
    }
}

#[test]
fn text_more_closed_shows_only_the_common_rows() {
    let mut h = harness();
    select(&mut h, "txt");
    open(&mut h, Section::ObjectText);
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::ObjectText, false);
    frames(&mut h, 3);
    for label in ["Font", "Weight", "Font size", "Align"] {
        assert!(row(&mut h, label).is_some(), "{label} is a Common row");
    }
    for label in ["Space before", "Tab stops", "Columns", "Caps", "Autofit"] {
        assert!(h.find_texts(label).is_empty(), "{label} only under More…");
    }
}

#[test]
fn style_rows_drawn_once() {
    for (object, labels) in [
        (
            "box",
            &[
                "Shape",
                "Fill",
                "Outline",
                "Dash",
                "Corners",
                "Shadow",
                "Glow",
                "Soft edge",
            ][..],
        ),
        ("btn", &["Fill", "Outline", "Dash", "Glow", "Soft edge"][..]),
        (
            "pic",
            &["Outline", "Image shape", "Glow", "Soft edge", "Reflection"][..],
        ),
    ] {
        let mut h = tall_harness();
        select(&mut h, object);
        open(&mut h, Section::ObjectStyle);
        for label in labels {
            assert!(row(&mut h, label).is_some(), "{object}: {label} drawn");
            assert_eq!(
                count_in_properties(&mut h, label),
                1,
                "{object}: {label} drawn once"
            );
        }
    }
}

#[test]
fn picture_shape_and_effects_moved_from_picture_to_style() {
    let mut h = harness();
    select(&mut h, "pic");
    open(&mut h, Section::ObjectPicture);
    for label in ["Soft edge", "Reflection", "Glow"] {
        assert!(
            h.find_texts(label).is_empty(),
            "{label} is a Style row, not a Picture one"
        );
    }
}

#[test]
fn style_more_closed_hides_dashes_and_effects() {
    let mut h = harness();
    select(&mut h, "box");
    open(&mut h, Section::ObjectStyle);
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::ObjectStyle, false);
    frames(&mut h, 3);
    for label in ["Shape", "Fill", "Outline"] {
        assert!(row(&mut h, label).is_some(), "{label} is a Common row");
    }
    for label in ["Dash", "Corners", "Glow", "Soft edge"] {
        assert!(h.find_texts(label).is_empty(), "{label} only under More…");
    }
}

#[test]
fn text_more_space_before_dispatches_set_paragraphs_and_undoes() {
    let mut h = harness();
    select(&mut h, "txt");
    let rect = open(&mut h, Section::ObjectText);
    let before = text_paragraphs(&h);
    let first_before = before.first().map_or(0.0, |p| p.space_before);
    let label = row(&mut h, "Space before").expect("Space before");
    let undo_before = h.editor.session.undo_len();
    h.drag_value_by(egui::pos2(rect.min.x + 160.0, label.y), 40.0, 6);
    let after = text_paragraphs(&h);
    let first_after = after.first().map_or(0.0, |p| p.space_before);
    assert!(
        first_after > first_before,
        "Space before grew: {first_before} -> {first_after}"
    );
    assert_eq!(h.editor.session.undo_len(), undo_before + 1, "one step");
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    assert_eq!(text_paragraphs(&h), before, "undo restores the paragraphs");
}

#[test]
fn style_more_glow_dispatches_and_undoes() {
    let mut h = harness();
    select(&mut h, "box");
    let rect = open(&mut h, Section::ObjectStyle);
    assert!(!shape_glow(&h));
    let label = row(&mut h, "Glow").expect("Glow");
    h.click_at(egui::pos2(rect.min.x + 145.0, label.y));
    frames(&mut h, 2);
    assert!(shape_glow(&h), "Glow turned on");
    assert!(h.editor.session.undo().is_ok());
    frames(&mut h, 1);
    assert!(!shape_glow(&h), "undo turns it off");
}

#[test]
fn text_launcher_with_a_picture_selected_shows_the_hint() {
    let mut h = harness();
    select(&mut h, "pic");
    dispatch(&mut h, group_launcher("home", "font"));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
    assert!(dock::is_open(&h.editor, Panel::Properties));
    assert!(
        h.find_text_containing("to change its text").is_some(),
        "hint shown"
    );
    assert!(h.find_texts("Space before").is_empty(), "no Text section");
}

#[test]
fn style_launcher_with_nothing_selected_shows_the_hint() {
    let mut h = harness();
    dispatch(&mut h, group_launcher("home", "drawing"));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
    assert!(dock::is_open(&h.editor, Panel::Properties));
    assert!(
        h.find_text_containing("to change its style").is_some(),
        "hint shown"
    );
    assert!(h.find_texts("Glow").is_empty(), "no Style section");
}

#[test]
fn editing_text_opens_object_text() {
    let mut h = harness();
    dock::set_open(&mut h.editor, Panel::Properties, false);
    // The harness opens More… for Text; close it: the work must leave it closed.
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(Section::ObjectText, false);
    frames(&mut h, 2);
    start_editing_text(&mut h);
    assert_eq!(
        panels::wanted(&h.editor),
        Some((Panel::Properties, Some(Section::ObjectText)))
    );
    frames(&mut h, 3);
    assert!(dock::is_open(&h.editor, Panel::Properties));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
    let sections = &h.editor.ui.panels.sections;
    assert!(!sections.is_collapsed(Section::ObjectText));
    assert!(
        !sections.is_more_open(Section::ObjectText),
        "the work never opens More… (rule 10); launchers do"
    );
}

#[test]
fn closed_properties_reopens_only_on_next_text_edit() {
    let mut h = harness();
    start_editing_text(&mut h);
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
    assert!(
        !dock::is_open(&h.editor, Panel::Properties),
        "ending the edit does not reopen it"
    );
    start_editing_text(&mut h);
    frames(&mut h, 3);
    assert!(
        dock::is_open(&h.editor, Panel::Properties),
        "the next edit reopens it"
    );
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
}

#[test]
fn launcher_hint_with_nothing_selected_replaces_the_empty_state_line() {
    let mut h = harness();
    dispatch(&mut h, group_launcher("home", "font"));
    assert!(
        h.find_text_containing("to change its text").is_some(),
        "hint shown"
    );
    assert!(
        h.find_text_containing("Select an object on the slide to edit it")
            .is_none(),
        "the empty-state line does not repeat the hint"
    );
}

#[test]
fn style_launcher_with_a_multi_selection_shows_no_single_object_hint() {
    let mut h = harness();
    h.editor.selection = crate::Selection::new("sl1");
    h.editor.selection.set_many(["txt", "box"]);
    frames(&mut h, 2);
    assert!(h.editor.selection.is_multi());
    dispatch(&mut h, group_launcher("home", "drawing"));
    assert_eq!(h.editor.ui.properties_tab, PropertiesTab::Object);
    assert!(
        h.find_text_containing("to change its style").is_none(),
        "no hint above the multi-selection rows"
    );
}

#[test]
fn a_launcher_focus_that_did_not_apply_is_dropped_with_the_selection() {
    let mut h = harness();
    select(&mut h, "pic");
    dispatch(&mut h, group_launcher("home", "font"));
    assert_eq!(h.editor.ui.panels.hint, Some(Section::ObjectText));
    assert_eq!(
        h.editor.ui.panels.focus,
        Some(Section::ObjectText),
        "Text is not drawn for a picture, so the scroll waits"
    );
    select(&mut h, "txt");
    frames(&mut h, 4);
    assert_eq!(h.editor.ui.panels.hint, None, "hint dropped");
    assert_eq!(h.editor.ui.panels.focus, None, "focus dropped");
    assert_eq!(h.editor.ui.panels.flash, None, "no late flash");
}
