//! Home › Font and Home › Paragraph on the ribbon, through `text_format`.

use crate::ribbon::spec::{self, Action, TextOp};
use crate::test_harness::TestHarness;
use crate::text_format::{self, Change, Scope};
use coursecraft_course::{Align, Course, ListKind, ObjectKind};

const HELLO_COURSE: &str = include_str!("../../../examples/hello-course/course.json");

fn harness() -> TestHarness {
    let course = Course::from_json(HELLO_COURSE).expect("hello course parses");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection = crate::Selection::new("s-intro");
    h.editor.selection.object = Some("title".into());
    h.idle_frame();
    h
}

fn title(
    h: &TestHarness,
) -> (
    coursecraft_course::TextStyle,
    Vec<coursecraft_course::TextRun>,
) {
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    let (obj, _) = slide.object("title").expect("title");
    match &obj.kind {
        ObjectKind::Text { style, runs, .. } => (style.clone(), runs.clone()),
        _ => panic!("title is text"),
    }
}

fn edit_title(h: &mut TestHarness, buffer: &str, range: Option<(usize, usize)>, caret: usize) {
    let original = "Workplace Safety Basics".to_owned();
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: "title".into(),
        buffer: buffer.into(),
        original,
        is_button: false,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: 0,
        state_name: None,
        extra_id: None,
    });
    h.editor.ui.inline_edit_selection = Some(("s-intro".into(), "title".into(), range, caret));
}

#[test]
fn every_font_and_paragraph_control_with_a_feature_is_wired() {
    let home = spec::tab("home").expect("home tab");
    for id in ["font", "paragraph"] {
        let group = home.groups.iter().find(|g| g.id == id).expect("group");
        for item in group.items {
            assert!(
                !matches!(item.action, Action::NotYet(spec::WIRING_FORMAT)),
                "{} still waits for wiring",
                item.id
            );
        }
    }
    let bold = home
        .groups
        .iter()
        .flat_map(|g| g.items.iter())
        .find(|i| i.id == "font.bold")
        .expect("bold");
    assert_eq!(bold.action, Action::Text(TextOp::Bold));
}

#[test]
fn a_selected_text_box_is_formatted_whole_in_one_undo_step() {
    let mut h = harness();
    assert_eq!(
        text_format::targets(&h.editor).map(|t| t[0].scope),
        Ok(Scope::Whole)
    );
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.bold),
        Some(true)
    );
    assert!(text_format::apply(&mut h.editor, &Change::Bold));
    let now = |h: &TestHarness| text_format::state(&h.editor).unwrap_or_default();
    assert_eq!(now(&h).bold, Some(false), "bold toggles off");
    assert!(text_format::apply(&mut h.editor, &Change::Grow));
    assert_eq!(now(&h).size, Some(54.0), "48 grows to 54");
    assert!(text_format::apply(
        &mut h.editor,
        &Change::Align(Align::Center)
    ));
    assert_eq!(title(&h).0.align, Align::Center);
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(title(&h).0.align, Align::Left, "one step undone");
    assert_eq!(now(&h).size, Some(54.0));
}

#[test]
fn the_ribbon_shows_the_state_and_says_why_when_it_cannot_act() {
    let mut h = harness();
    assert_eq!(
        h.editor.ui.ribbon.text.as_ref().map(|s| s.bold),
        Ok(Some(true))
    );
    h.editor.selection = crate::Selection::new("s-intro");
    h.idle_frame();
    let reason = crate::ribbon::availability(&h.editor, Action::Text(TextOp::Bold), None);
    assert_eq!(
        reason,
        Err("Select a text box, button, or shape that holds text".to_owned())
    );
    h.editor.selection.object = Some("btn-start".into());
    h.idle_frame();
    assert_eq!(
        crate::ribbon::availability(&h.editor, Action::Text(TextOp::Bold), None),
        Ok(()),
        "a button supports Bold"
    );
    for op in [
        TextOp::Bullets,
        TextOp::Highlight,
        TextOp::Shadow,
        TextOp::TextStyles,
        TextOp::LineSpacing,
    ] {
        assert_eq!(
            crate::ribbon::availability(&h.editor, Action::Text(op), None),
            Err("Not available on buttons".to_owned()),
            "{op:?} should be disabled on buttons"
        );
    }
    h.editor
        .run(
            "object.add",
            serde_json::json!({
                "id": "pic",
                "slide": "s-intro",
                "kind": { "type": "image", "src": "hero.png" },
                "frame": { "x": 100, "y": 100, "w": 100, "h": 100 }
            }),
        )
        .expect("image added");
    h.editor.selection.set_many(["pic"]);
    h.idle_frame();
    assert_eq!(
        crate::ribbon::availability(&h.editor, Action::Text(TextOp::Bold), None),
        Err("Select a text box, button, or shape that holds text".to_owned())
    );
}

#[test]
fn selected_characters_being_edited_are_formatted_alone() {
    let mut h = harness();
    edit_title(&mut h, "Workplace Safety Basics", Some((0, 9)), 0);
    assert!(text_format::apply(&mut h.editor, &Change::Italic));
    let (style, runs) = title(&h);
    assert!(!style.italic, "the object's style is unchanged");
    let first = runs.first().expect("runs");
    assert_eq!(first.text, "Workplace");
    assert_eq!(first.italic, Some(true));
    assert!(runs.iter().skip(1).all(|r| r.italic != Some(true)));
}

#[test]
fn typed_text_is_committed_with_the_change() {
    let mut h = harness();
    edit_title(&mut h, "Safety", Some((0, 6)), 0);
    assert!(text_format::apply(&mut h.editor, &Change::Underline));
    let (_, runs) = title(&h);
    let text: String = runs.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(text, "Safety");
    assert!(runs.iter().all(|r| r.underline == Some(true)));
    assert_eq!(
        h.editor
            .ui
            .inline_edit
            .as_ref()
            .map(|e| e.original.as_str()),
        Some("Safety")
    );
}

#[test]
fn a_style_picked_at_the_caret_waits_for_typing() {
    let mut h = harness();
    edit_title(&mut h, "Workplace Safety Basics", None, 4);
    let before = h.editor.session.revision;
    assert!(text_format::apply(&mut h.editor, &Change::Strikethrough));
    assert_eq!(h.editor.session.revision, before, "nothing run yet");
    let pending = h
        .editor
        .ui
        .properties
        .pending_caret_style
        .as_ref()
        .expect("pending");
    assert_eq!(pending.cursor, 4);
    assert_eq!(pending.patch.strikethrough, Some(true));
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.strikethrough),
        Some(true),
        "the toggle shows on"
    );
}

#[test]
fn bullets_toggle_and_indent_steps_on_the_paragraphs() {
    let mut h = harness();
    assert!(text_format::apply(
        &mut h.editor,
        &Change::List(ListKind::Bullet)
    ));
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.list),
        Some(ListKind::Bullet)
    );
    assert!(text_format::apply(&mut h.editor, &Change::Indent(1)));
    assert_eq!(text_format::state(&h.editor).and_then(|s| s.level), Some(1));
    assert!(text_format::apply(
        &mut h.editor,
        &Change::List(ListKind::Bullet)
    ));
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.list),
        Some(ListKind::None),
        "a second click turns bullets off"
    );
}

#[test]
fn several_selected_text_boxes_change_together() {
    let mut h = harness();
    // A second text box on the same slide.
    h.editor
        .run(
            "object.add",
            serde_json::json!({
                "id": "note",
                "slide": "s-intro",
                "kind": { "type": "text", "text": "Note" },
                "frame": { "x": 80, "y": 300, "w": 400, "h": 60 }
            }),
        )
        .expect("added");
    h.editor.selection.set_many(["title", "note"]);
    h.idle_frame();
    assert_eq!(text_format::targets(&h.editor).map(|t| t.len()), Ok(2));
    assert!(text_format::apply(
        &mut h.editor,
        &Change::Font("Georgia".into())
    ));
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.font),
        Some("Georgia".to_owned())
    );
}

#[test]
fn clicking_bold_on_the_ribbon_keeps_the_text_being_edited_open() {
    let mut h = harness();
    edit_title(&mut h, "Workplace Safety Basics", Some((10, 16)), 10);
    h.idle_frame();
    h.editor.ui.inline_edit_selection =
        Some(("s-intro".into(), "title".into(), Some((10, 16)), 10));
    let bold = h
        .find_icon(coursecraft_render::Icon::TextB)
        .expect("the ribbon's Bold");
    assert!(h.editor.ui.ribbon.rect.contains(bold));
    h.click_at(bold);
    assert!(h.editor.ui.inline_edit.is_some(), "still editing");
}

#[test]
fn the_ribbon_font_box_opens_the_inspectors_font_picker() {
    let mut h = harness();
    let st = text_format::state(&h.editor).expect("the title has text state");
    let font = st.font.expect("the title has one font");
    let ribbon = h.editor.ui.ribbon.rect;
    let combo = h
        .find_text_in(
            &crate::font_picker::displayed_font_with_weight(&font, st.weight),
            ribbon,
        )
        .expect("the Font box");
    h.click_at(combo);
    h.idle_frame();
    assert!(
        h.find_text("Search fonts").is_some(),
        "the picker's search field"
    );
    assert!(
        h.find_text("Add font…").is_some(),
        "the picker's Add font… button"
    );
}

#[test]
fn the_ribbon_font_color_opens_the_full_colour_picker() {
    let mut h = harness();
    // The main part applies the colour in its bar; the ▾ opens the picker.
    let arrow = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Font Colour options"))
        .map(|w| w.bounds.center())
        .expect("the ribbon's Font Colour ▾");
    h.click_at(arrow);
    h.idle_frame();
    assert!(
        h.find_text_containing("Eyedropper").is_some(),
        "the picker's eyedropper"
    );
    assert!(h.find_text("Theme").is_some(), "the theme swatches");
}

#[test]
fn ribbon_font_box_shows_inter_for_the_legacy_default_font() {
    let mut h = harness();
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    let (obj, _) = slide.object("title").expect("title");
    let ObjectKind::Text { style, .. } = &obj.kind else {
        panic!("title is text");
    };
    assert!(
        style.font.eq_ignore_ascii_case("Open Sans"),
        "the hello course title uses the legacy default font"
    );
    h.idle_frame();
    assert_eq!(
        crate::ribbon::combo_text(&h.editor, Action::Text(TextOp::Font)),
        "Inter Bold",
        "the ribbon Font box agrees with the inspector (title is bold)"
    );
}

fn button_kind(h: &TestHarness) -> (&str, Option<&coursecraft_course::TextStyle>) {
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    let (obj, _) = slide.object("btn-start").expect("btn-start");
    match &obj.kind {
        ObjectKind::Button { label, style, .. } => (label.as_str(), style.as_ref()),
        _ => panic!("btn-start is a button"),
    }
}

#[test]
fn m66_ribbon_enables_supported_ops_and_disables_unsupported_on_button() {
    let mut h = harness();
    h.editor.selection.set_many(["btn-start"]);
    h.idle_frame();

    let state = h.editor.ui.ribbon.text.as_ref().expect("button text state");
    assert_eq!(state.font.as_deref(), Some("Inter"));
    assert_eq!(state.size, Some(20.0));
    assert_eq!(state.align, Some(Align::Center));
    assert_eq!(state.valign, Some(coursecraft_course::VAlign::Middle));
    assert_eq!(state.wrap, Some(true));

    for op in [
        TextOp::Font,
        TextOp::Size,
        TextOp::Grow,
        TextOp::Shrink,
        TextOp::Bold,
        TextOp::Italic,
        TextOp::Underline,
        TextOp::Strikethrough,
        TextOp::Color,
        TextOp::Spacing,
        TextOp::Case,
        TextOp::ClearFormatting,
        TextOp::AlignLeft,
        TextOp::AlignCenter,
        TextOp::AlignRight,
        TextOp::Justify,
        TextOp::AlignText,
        TextOp::WrapText,
        TextOp::Direction,
    ] {
        assert_eq!(
            crate::ribbon::availability(&h.editor, Action::Text(op), None),
            Ok(()),
            "{op:?} should be enabled on a button"
        );
    }

    for op in [
        TextOp::TextStyles,
        TextOp::Shadow,
        TextOp::Highlight,
        TextOp::Bullets,
        TextOp::Numbering,
        TextOp::IndentLess,
        TextOp::IndentMore,
        TextOp::LineSpacing,
    ] {
        assert_eq!(
            crate::ribbon::availability(&h.editor, Action::Text(op), None),
            Err("Not available on buttons".to_owned()),
            "{op:?} should be disabled on a button"
        );
    }
}

#[test]
fn m66_ribbon_applies_font_size_align_and_clear_formatting_to_button() {
    let mut h = harness();
    h.editor.selection.set_many(["btn-start"]);
    h.idle_frame();

    let changes = [
        Change::Font("Georgia".into()),
        Change::Size(24.0),
        Change::Bold,
        Change::Color("#112233".into()),
        Change::Align(Align::Left),
        Change::VAlign(coursecraft_course::VAlign::Top),
        Change::Wrap,
        Change::ClearFormatting,
    ];
    let mut history = Vec::new();
    for change in &changes {
        history.push(button_kind(&h).1.cloned());
        assert!(
            text_format::apply(&mut h.editor, change),
            "{change:?} should apply to button"
        );
    }
    assert!(
        button_kind(&h).1.is_none(),
        "ClearFormatting resets button style to None"
    );
    let styled = history.last().and_then(|s| s.as_ref()).expect("styled");
    assert_eq!(styled.font, "Georgia");
    assert_eq!(styled.size, 24.0);
    assert!(styled.bold);
    assert_eq!(styled.color.0, "#112233");
    assert_eq!(styled.align, Align::Left);
    assert_eq!(styled.valign, coursecraft_course::VAlign::Top);
    assert!(!styled.wrap);

    for expected in history.into_iter().rev() {
        h.editor.run("edit.undo", serde_json::json!({}));
        assert_eq!(button_kind(&h).1.cloned(), expected);
    }
}

#[test]
fn m66_ribbon_mixed_selection_text_box_and_button() {
    let mut h = harness();
    h.editor.selection.set_many(["title", "btn-start"]);
    h.idle_frame();

    // Mixed selection enables button-unsupported ops for the text box.
    for op in [TextOp::Bullets, TextOp::Highlight, TextOp::Shadow] {
        assert_eq!(
            crate::ribbon::availability(&h.editor, Action::Text(op), None),
            Ok(()),
            "{op:?} should remain enabled on mixed text box + button selection"
        );
    }

    // Bold is mixed (title is bold, button is not) -> applies bold: true to both;
    // toggling again turns bold: false on both.
    assert!(text_format::apply(&mut h.editor, &Change::Bold));
    assert_eq!(
        text_format::state(&h.editor).and_then(|s| s.bold),
        Some(true)
    );
    assert_eq!(button_kind(&h).1.map(|s| s.bold), Some(true));
    assert!(text_format::apply(&mut h.editor, &Change::Bold));
    let (_, title_runs) = title(&h);
    assert!(
        !title_runs.is_empty() && title_runs.iter().all(|r| r.bold == Some(false)),
        "second Bold toggle turns title runs off too"
    );
    assert_eq!(button_kind(&h).1.map(|s| s.bold), Some(false));

    // Reset button to unstyled so we can verify unsupported ops don't materialise or fail.
    h.editor.run("edit.undo", serde_json::json!({}));
    h.editor.run("edit.undo", serde_json::json!({}));
    assert!(button_kind(&h).1.is_none());

    assert!(text_format::apply(
        &mut h.editor,
        &Change::List(ListKind::Bullet)
    ));
    assert!(button_kind(&h).1.is_none(), "Bullets skips button");
    let title_list = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object("title"))
        .and_then(|(o, _)| match &o.kind {
            ObjectKind::Text { paragraphs, .. } => paragraphs.first().map(|p| p.list),
            _ => None,
        });
    assert_eq!(
        title_list,
        Some(ListKind::Bullet),
        "Bullets still applies to the text box"
    );

    assert!(text_format::apply(
        &mut h.editor,
        &Change::Highlight(Some("#FFFF00".into()))
    ));
    assert!(button_kind(&h).1.is_none(), "Highlight skips button");
    let (_, runs) = title(&h);
    assert!(
        !runs.is_empty()
            && runs
                .iter()
                .all(|r| r.highlight.as_ref().map(|c| c.0.as_str()) == Some("#FFFF00")),
        "Highlight still applies to the text box"
    );

    assert!(text_format::apply(&mut h.editor, &Change::Shadow));
    assert!(button_kind(&h).1.is_none(), "Shadow skips button");
    let (_, runs) = title(&h);
    assert!(
        !runs.is_empty() && runs.iter().all(|r| r.shadow == Some(true)),
        "Shadow still applies to the text box"
    );
}

#[test]
fn m66_ribbon_disables_text_ops_when_editing_button_state() {
    let mut h = harness();
    h.editor
        .run(
            "object.add_state",
            serde_json::json!({
                "slide": "s-intro",
                "object": "btn-start",
                "state": { "name": "Hover" }
            }),
        )
        .expect("Hover state added");
    h.editor.selection.set_many(["btn-start"]);
    h.editor.ui.editing_state = Some(crate::ui_state::StateEditSession {
        slide_id: "s-intro".into(),
        object_id: "btn-start".into(),
        state_name: "Hover".into(),
        selected_extra: None,
    });
    h.idle_frame();

    assert_eq!(
        text_format::targets(&h.editor),
        Err("Button text style is shared by all states")
    );
    assert_eq!(
        crate::ribbon::availability(&h.editor, Action::Text(TextOp::Bold), None),
        Err("Button text style is shared by all states".to_owned())
    );
}

#[test]
fn m66_inline_button_edit_commits_with_enter_and_preserves_style() {
    let mut h = harness();
    h.editor.selection.set_many(["btn-start"]);
    assert!(text_format::apply(
        &mut h.editor,
        &Change::Font("Georgia".into())
    ));
    assert!(text_format::apply(&mut h.editor, &Change::Size(16.0)));
    let expected_insets = coursecraft_course::TextInsets {
        left: 12.0,
        right: 14.0,
        top: 6.0,
        bottom: 8.0,
    };
    h.editor
        .run(
            "text.set_paragraph",
            serde_json::json!({
                "slide": "s-intro",
                "object": "btn-start",
                "insets": expected_insets
            }),
        )
        .expect("insets set");
    // Even if a button state carries a legacy text_style, inline edit ignores it.
    h.editor
        .run(
            "object.add_state",
            serde_json::json!({
                "slide": "s-intro",
                "object": "btn-start",
                "state": {
                    "name": "Hover",
                    "text_style": { "font": "Courier New", "size": 40.0 }
                }
            }),
        )
        .expect("Hover state added");
    let btn_obj = h
        .editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object("btn-start"))
        .expect("btn-start")
        .0
        .clone();
    let (edit_style, edit_insets) =
        crate::canvas::inline_button_style_for_test(&btn_obj, None).expect("button edit props");
    assert_eq!(edit_style.font, "Georgia");
    assert_eq!(edit_style.size, 16.0);
    assert_eq!(edit_insets, Some(expected_insets));
    let (state_edit_style, state_edit_insets) =
        crate::canvas::inline_button_style_for_test(&btn_obj, Some("Hover"))
            .expect("button state edit props");
    assert_eq!(state_edit_style.font, "Georgia");
    assert_eq!(state_edit_style.size, 16.0);
    assert_eq!(state_edit_insets, Some(expected_insets));

    // Open inline edit on the styled button and type new label.
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: "btn-start".into(),
        buffer: "Launch".into(),
        original: button_kind(&h).0.to_owned(),
        is_button: true,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: 0,
        state_name: None,
        extra_id: None,
    });
    // While yielded to a side panel, bare Enter must not steal focus or commit.
    h.editor.ui.inline_edit_yielded_to_panel = true;
    h.idle_frame();
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "Enter while yielded to side panel must not commit button inline edit"
    );

    h.editor.ui.inline_edit_yielded_to_panel = false;
    h.idle_frame();
    h.press(egui::Key::Enter, egui::Modifiers::NONE);

    assert!(h.editor.ui.inline_edit.is_none(), "Enter commits edit");
    let (label, style) = button_kind(&h);
    assert_eq!(label, "Launch");
    assert!(!label.contains('\n'), "Enter must not insert a newline");
    let style = style.expect("styled button keeps its style");
    assert_eq!(style.font, "Georgia");
    assert_eq!(style.size, 16.0);
    assert_eq!(style.insets, Some(expected_insets));

    // Unstyled button stays at style: None after inline edit commit.
    assert!(text_format::apply(&mut h.editor, &Change::ClearFormatting));
    assert!(button_kind(&h).1.is_none());
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: "btn-start".into(),
        buffer: "Begin".into(),
        original: "Launch".into(),
        is_button: true,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: 0,
        state_name: None,
        extra_id: None,
    });
    h.idle_frame();
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    let (label, style) = button_kind(&h);
    assert_eq!(label, "Begin");
    assert!(style.is_none(), "unstyled button stays unstyled");
}

#[test]
fn m66_inline_button_edit_shortcuts_commit_and_format_in_one_undo_step() {
    let mut h = harness();
    h.editor.selection.set_many(["btn-start"]);
    let original_label = button_kind(&h).0.to_owned();

    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: "btn-start".into(),
        buffer: "Go Now".into(),
        original: original_label.clone(),
        is_button: true,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: 0,
        state_name: None,
        extra_id: None,
    });
    h.idle_frame();
    h.press(egui::Key::B, egui::Modifiers::COMMAND);

    let (label, style) = button_kind(&h);
    assert_eq!(label, "Go Now", "dirty text committed");
    assert_eq!(style.map(|s| s.bold), Some(true), "whole label bolded");

    // One undo step reverts both the text edit and the bold style.
    h.editor.run("edit.undo", serde_json::json!({}));
    let (label, style) = button_kind(&h);
    assert_eq!(label, original_label);
    assert!(style.is_none());

    // Inside a button state, Ctrl+B must not write state.text_style.
    h.editor
        .run(
            "object.add_state",
            serde_json::json!({
                "slide": "s-intro",
                "object": "btn-start",
                "state": { "name": "Hover" }
            }),
        )
        .expect("Hover state added");
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s-intro".into(),
        object: "btn-start".into(),
        buffer: "Hover Go".into(),
        original: original_label,
        is_button: true,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: 0,
        state_name: Some("Hover".into()),
        extra_id: None,
    });
    h.idle_frame();
    h.press(egui::Key::B, egui::Modifiers::COMMAND);

    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    let (obj, _) = slide.object("btn-start").expect("btn-start");
    let hover = obj
        .states
        .iter()
        .find(|s| s.name == "Hover")
        .expect("Hover");
    assert!(
        hover.text_style.is_none(),
        "Ctrl+B inside a button state must not write state.text_style"
    );
    assert!(
        hover.runs.is_none(),
        "Ctrl+B inside a button state must not write state.runs"
    );
    assert!(
        button_kind(&h).1.is_none(),
        "Ctrl+B inside a button state must not style the base button"
    );
}

#[test]
fn m101_59_mixed_selections_keep_mixed_state() {
    let mut h = harness();
    // Add a second text box on s-intro.
    h.editor
        .run(
            "object.add",
            serde_json::json!({
                "id": "t-second",
                "slide": "s-intro",
                "frame": { "x": 100, "y": 300, "w": 300, "h": 80 },
                "kind": {
                    "type": "text",
                    "text": "Second box",
                    "style": { "font": "Montserrat", "weight": 600, "bold": true, "size": 24 }
                }
            }),
        )
        .expect("add second text box");

    // Case A: Different families ("Open Sans" -> "Inter" vs "Montserrat"), same SemiBold (600).
    h.editor
        .run(
            "text.style_range",
            serde_json::json!({
                "slide": "s-intro",
                "object": "title",
                "start": 0,
                "end": 0,
                "font": "Open Sans",
                "weight": 600,
                "bold": true,
            }),
        )
        .expect("set title to SemiBold");
    h.editor.selection.set_many(["title", "t-second"]);
    h.editor.ui.properties_tab = crate::properties::PropertiesTab::Object;
    h.idle_frame();
    h.idle_frame();

    assert_eq!(
        crate::ribbon::combo_text(&h.editor, Action::Text(TextOp::Font)),
        "",
        "ribbon Font combo stays blank when families are mixed"
    );
    let panel = h.right_panel_rect();
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.label.as_deref() == Some("Font Mixed") && panel.contains(w.bounds.center())),
        "Format Inspector must show 'Font Mixed', never 'Mixed SemiBold'"
    );
    assert!(
        h.find_text_in("Mixed SemiBold", panel).is_none(),
        "Format Inspector must never show 'Mixed SemiBold'"
    );
    assert!(
        h.find_text_in("Semibold (600)", panel).is_some(),
        "Weight combo still shows uniform Semibold (600)"
    );

    // Case B: Same family ("Inter"), different weights (400 vs 600).
    h.editor
        .run(
            "text.style_range",
            serde_json::json!({
                "slide": "s-intro",
                "object": "title",
                "start": 0,
                "end": 0,
                "font": "Inter",
                "weight": 400,
                "bold": false,
            }),
        )
        .expect("set title to Inter 400");
    h.editor
        .run(
            "text.style_range",
            serde_json::json!({
                "slide": "s-intro",
                "object": "t-second",
                "start": 0,
                "end": 0,
                "font": "Inter",
                "weight": 600,
                "bold": true,
            }),
        )
        .expect("set t-second to Inter 600");
    h.editor.selection.set_many(["title", "t-second"]);
    h.idle_frame();
    h.idle_frame();

    assert_eq!(
        crate::ribbon::combo_text(&h.editor, Action::Text(TextOp::Font)),
        "Inter",
        "ribbon shows plain family when weights are mixed"
    );
    let panel = h.right_panel_rect();
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.label.as_deref() == Some("Font Inter") && panel.contains(w.bounds.center())),
        "Format Inspector Font picker shows plain 'Inter' when weights are mixed"
    );
    assert!(
        h.find_text_in("Mixed", panel).is_some(),
        "Weight combo shows 'Mixed' when weights differ"
    );
}
