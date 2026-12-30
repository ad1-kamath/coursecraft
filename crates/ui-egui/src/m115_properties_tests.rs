//! Tests for the ribbon, the Properties panel, the question form and the trigger lists: what a
//! control acts on when several slides, cells or answers share it, and what the lists show.

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind, Value as CourseValue};
use egui::{pos2, vec2};
use serde_json::{Value, json};

/// A course of two slides; `objects` and `triggers` are on the first.
fn course(objects: Value, triggers: Value, variables: Value) -> Course {
    serde_json::from_value(json!({
        "schema_version": 1, "id": "test", "title": "Test",
        "slide_size": {"w": 1280, "h": 720},
        "variables": variables,
        "scenes": [{"id": "scene", "title": "Scene", "slides": [
            {"id": "one", "title": "First", "duration_ms": 5000,
             "objects": objects, "triggers": triggers},
            {"id": "two", "title": "Second", "duration_ms": 5000, "objects": []}
        ]}]
    }))
    .expect("course")
}

fn harness(objects: Value, triggers: Value) -> TestHarness {
    let mut h = TestHarness::new(course(objects, triggers, json!([])));
    h.editor.selection.slide = "one".into();
    h.idle_frame();
    h.idle_frame();
    h
}

fn background(h: &TestHarness, slide: &str) -> Option<String> {
    h.editor
        .session
        .course
        .slide(slide)
        .and_then(|s| s.background.as_ref())
        .map(|c| c.0.clone())
}

#[test]
fn a_background_style_reaches_every_selected_slide_in_one_step() {
    let mut h = harness(json!([]), json!([]));
    h.editor.selection.also_slides = vec!["two".into()];
    crate::ribbon::style_menus::set_background(&mut h.editor, Some("#112233"));
    assert_eq!(background(&h, "one").as_deref(), Some("#112233"));
    assert_eq!(background(&h, "two").as_deref(), Some("#112233"));
    h.editor.run("edit.undo", json!({})).expect("undo");
    assert_eq!(background(&h, "one"), None);
    assert_eq!(background(&h, "two"), None);
}

#[test]
fn text_controls_act_on_every_selected_table_cell() {
    let mut h = harness(json!([]), json!([]));
    crate::toolbar::insert_table(&mut h.editor);
    h.idle_frame();
    h.editor.ui.table_cell = Some((0, 0));
    h.editor.ui.table_cell_focus = Some((1, 1));
    let mut cells: Vec<_> = crate::text_format::targets(&h.editor)
        .expect("targets")
        .into_iter()
        .filter_map(|t| t.cell)
        .collect();
    cells.sort_unstable();
    assert_eq!(cells, [(0, 0), (0, 1), (1, 0), (1, 1)]);
}

#[test]
fn a_symbol_replaces_the_words_still_shown_as_selected() {
    let text = json!([{
        "id": "text", "name": "Text",
        "kind": {"type": "text", "text": "one two three"},
        "frame": {"x": 100.0, "y": 100.0, "w": 400.0, "h": 100.0}
    }]);
    let mut h = harness(text, json!([]));
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "one".into(),
        object: "text".into(),
        buffer: "one two three".into(),
        original: "one two three".into(),
        is_button: false,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: h.editor.session.revision,
        state_name: None,
        extra_id: None,
    });
    h.editor.ui.inline_edit_selection = Some(("one".into(), "text".into(), Some((4, 7)), 7));
    assert!(crate::insert_text::insert_text(&mut h.editor, "©"));
    let ctx = egui::Context::default();
    let mut buffer = "one two three".to_owned();
    crate::insert_text::apply_pending_inline(
        &mut h.editor,
        &ctx,
        egui::Id::unique("field"),
        &mut buffer,
    );
    assert_eq!(buffer, "one © three");
}

#[test]
fn renaming_the_starting_radio_option_moves_the_start_value() {
    let c = course(
        json!([{
            "id": "radio", "name": "Radio",
            "kind": {"type": "radio_group", "variable": "pick", "options": [
                {"label": "A", "value": "a"}, {"label": "B", "value": "b"}
            ]},
            "frame": {"x": 100.0, "y": 100.0, "w": 300.0, "h": 100.0}
        }]),
        json!([]),
        json!([{ "name": "pick", "value": "a" }]),
    );
    assert_eq!(c.variables[0].value, CourseValue::Text("a".into()));
    let (object, _) = c
        .slide("one")
        .and_then(|s| s.object("radio"))
        .expect("radio");
    let ObjectKind::RadioGroup { options, .. } = &object.kind else {
        panic!("radio group");
    };
    let mut renamed = options.clone();
    renamed[0].value = "first".into();
    assert_eq!(
        crate::properties::renamed_start_value(&c, &object.kind, &renamed),
        Some(("pick".to_owned(), "first".to_owned()))
    );
    let mut other = options.clone();
    other[1].value = "second".into();
    assert_eq!(
        crate::properties::renamed_start_value(&c, &object.kind, &other),
        None
    );
}

#[test]
fn an_answer_can_stop_sharing_its_feedback_text() {
    let mut h = harness(json!([]), json!([]));
    let slide = "one".to_owned();
    h.editor
        .run(
            "question.insert",
            json!({ "slide": slide, "kind": "multiple_choice" }),
        )
        .expect("question");
    h.editor.selection.slide = slide.clone();
    crate::question_form::apply_feedback_mode(
        &mut h.editor,
        coursecraft_course::FeedbackMode::ByChoice,
    );
    let layer = |h: &TestHarness, i: usize| {
        h.editor
            .session
            .course
            .slide(&slide)
            .and_then(|s| s.question.as_ref())
            .and_then(|q| q.choices.get(i))
            .and_then(|c| c.feedback_layer.clone())
    };
    let before = layer(&h, 1).expect("feedback layer");
    crate::question_form::split_choice_feedback(&mut h.editor, 1);
    assert_ne!(layer(&h, 1).expect("own layer"), before);
    h.editor.run("edit.undo", json!({})).expect("undo");
    assert_eq!(layer(&h, 1), Some(before), "one undo step");
}

#[test]
fn a_trigger_link_selects_its_row() {
    let click = |to: &str| {
        json!({ "when": {"event": "click", "object": "box"},
                "action": {"action": "jump_to_slide", "target": {"id": to}} })
    };
    let mut h = harness(
        json!([{
            "id": "box", "name": "Box",
            "kind": {"type": "shape", "shape": "rectangle", "fill": "#336699"},
            "frame": {"x": 100.0, "y": 100.0, "w": 100.0, "h": 100.0}
        }]),
        json!([click("one"), click("two")]),
    );
    h.editor.selection.slide = "two".into();
    h.editor
        .open_trigger_link(&crate::preview_why::TriggerLink {
            slide_id: "one".into(),
            layer_id: None,
            object_id: Some("box".into()),
            trigger_index: 1,
        });
    assert_eq!(h.editor.selection.slide, "one");
    assert!(h.editor.selection.contains("box"));
    let rows: Vec<usize> = h.editor.ui.triggers.selected_rows.iter().copied().collect();
    assert_eq!(rows, [1]);
}

#[test]
fn saving_a_slide_as_a_template_says_so() {
    let mut h = harness(json!([]), json!([]));
    h.editor
        .run(
            "template.save",
            json!({ "slide": "one", "title": "Opening" }),
        )
        .expect("template");
    let status = h.editor.ui.status_message.as_ref().map(|(m, _)| m.as_str());
    assert_eq!(status, Some("Slide saved as a template"));
}

#[test]
fn slide_lists_show_the_number_and_the_title() {
    let mut c = course(json!([]), json!([]), json!([]));
    assert_eq!(crate::triggers::slide_label(&c, "two"), "1.2 Second");
    c.scenes[0].slides[1].title = " ".into();
    assert_eq!(
        crate::triggers::slide_label(&c, "two"),
        "1.2 Untitled slide"
    );
}

#[test]
fn comment_dates_read_as_dates() {
    // 2026-12-21 10:00:00
    assert_eq!(
        crate::comments_panel::readable_date(1_797_847_200),
        "21 Dec 2026, 10:00"
    );
    assert_eq!(crate::comments_panel::readable_date(0), "1 Jan 1970, 00:00");
}

#[test]
fn trigger_times_are_in_seconds() {
    assert_eq!(crate::triggers::seconds_text(1500), "1.5 s");
    assert_eq!(crate::triggers::seconds_text(0), "0 s");
}

#[test]
fn an_open_gallery_keeps_off_the_animated_object() {
    use crate::ribbon::gallery::beside_object;
    let screen = egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 900.0));
    let gallery = egui::Rect::from_min_size(pos2(500.0, 120.0), vec2(400.0, 400.0));
    let far = egui::Rect::from_min_size(pos2(1000.0, 300.0), vec2(200.0, 100.0));
    assert_eq!(beside_object(gallery, far, screen), (500.0, f32::INFINITY));
    let under = egui::Rect::from_min_size(pos2(600.0, 300.0), vec2(200.0, 100.0));
    let (left, room) = beside_object(gallery, under, screen);
    let moved = egui::Rect::from_min_size(pos2(left, 120.0), gallery.size());
    assert!(!moved.intersects(under) && screen.contains_rect(moved));
    assert_eq!(room, f32::INFINITY);
    // No room beside it: the gallery is shorter instead.
    let wide = egui::Rect::from_min_size(pos2(100.0, 400.0), vec2(1400.0, 200.0));
    let (left, room) = beside_object(gallery, wide, screen);
    assert_eq!(left, 500.0);
    assert!(room < 280.0);
}
