//! Issue #43. Keep input and commit in separate frames to catch lost drafts.
use crate::{properties::PropertiesTab, test_harness::TestHarness};
use coursecraft_course::{Course, ObjectKind};
use egui::{Key, Modifiers, Pos2};
use serde_json::json;

const ORIGINAL: &str = "#315779";
const NEW: &str = "#12AB34";

fn selected(kind: serde_json::Value) -> (TestHarness, Pos2) {
    let mut course = Course::from_json(include_str!("../../../examples/hello-course/course.json"))
        .expect("hello course");
    course.scenes[0].slides[0].objects[0].kind = serde_json::from_value(kind).expect("test object");
    let objects = &mut course.scenes[0].slides[0].objects;
    let mut other = objects[0].clone();
    other.id = "other".into();
    objects.push(other);
    let mut h = TestHarness::new_with_size(course, (1440.0, 1500.0));
    h.editor.selection.slide = "s-intro".into();
    h.editor.selection.set_many(["title"]);
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.idle_frame();
    h.idle_frame();
    let field = h
        .find_text_in(ORIGINAL, h.right_panel_rect())
        .expect("hex field");
    (h, field)
}

fn shape() -> (TestHarness, Pos2) {
    selected(json!({
        "type": "shape", "shape": "rounded_rectangle", "fill": "#FFFFFF",
        "text": {"text": "Hello", "style": {"color": ORIGINAL}}
    }))
}

fn kind(h: &TestHarness) -> &ObjectKind {
    &h.editor.session.course.scenes[0].slides[0].objects[0].kind
}

fn text_color(h: &TestHarness) -> &str {
    let ObjectKind::Shape {
        text: Some(text), ..
    } = kind(h)
    else {
        panic!("expected shape with text");
    };
    // text.style_range stores the whole-text override on a run.
    match text.runs.as_slice() {
        [] => &text.style.color.0,
        [run] => {
            assert_eq!(run.text, text.text);
            &run.color.as_ref().unwrap_or(&text.style.color).0
        }
        _ => panic!("expected a uniform colour across the shape text"),
    }
}

#[test]
fn shape_text_color_commits_once_on_enter() {
    let (mut h, field) = shape();
    h.type_field_then_enter(field, NEW);
    assert_eq!(text_color(&h), NEW);
    assert_eq!(h.editor.session.undo_len(), 1);
    h.editor.session.undo().expect("undo colour");
    assert_eq!(text_color(&h), ORIGINAL);
    assert!(h.find_text_in(ORIGINAL, h.right_panel_rect()).is_some());
}

#[test]
fn cleared_field_stays_empty_while_focused() {
    let (mut h, field) = shape();
    h.click_at(field);
    h.press(Key::A, Modifiers::COMMAND);
    h.press(Key::Backspace, Modifiers::NONE);
    h.idle_frame();
    assert!(h.ctx.memory(|m| m.focused().is_some()));
    assert!(h.find_text_in(ORIGINAL, h.right_panel_rect()).is_none());
    assert_eq!(text_color(&h), ORIGINAL);
    assert_eq!(h.editor.session.undo_len(), 0);
}

#[test]
fn invalid_color_stays_visible_without_committing() {
    let (mut h, field) = shape();
    h.type_field_then_enter(field, "#XYZ");
    assert!(h.find_text_in("#XYZ", h.right_panel_rect()).is_some());
    assert_eq!(text_color(&h), ORIGINAL);
    assert_eq!(h.editor.session.undo_len(), 0);
}

#[test]
fn text_border_color_commits_once_on_enter() {
    let (mut h, field) = selected(json!({
        "type": "text", "text": "Hello", "style": {},
        "outline": {"width": 2.0, "color": ORIGINAL}
    }));
    h.type_field_then_enter(field, NEW);
    let ObjectKind::Text {
        outline: Some(border),
        ..
    } = kind(&h)
    else {
        panic!("expected text with border");
    };
    assert_eq!(border.color.0, NEW);
    assert_eq!(h.editor.session.undo_len(), 1);
}

#[test]
fn pasted_color_commits_on_focus_loss() {
    let (mut h, field) = shape();
    h.click_at(field);
    h.press(Key::A, Modifiers::COMMAND);
    h.paste_text(NEW);
    h.idle_frame();
    assert_eq!(h.editor.session.undo_len(), 0);
    let label = h
        .find_text_in("Colour", h.right_panel_rect())
        .expect("row label");
    h.click_at(label);
    h.idle_frame();
    assert_eq!(text_color(&h), NEW);
    assert_eq!(h.editor.session.undo_len(), 1);
}

#[test]
fn changing_object_discards_draft_even_with_same_color() {
    let (mut h, field) = shape();
    h.type_field_then_enter(field, "#XYZ");
    assert!(h.find_text_in("#XYZ", h.right_panel_rect()).is_some());
    h.editor.selection.set_many(["other"]);
    h.idle_frame();
    assert!(h.find_text_in(ORIGINAL, h.right_panel_rect()).is_some());
}

#[test]
fn changing_text_range_discards_draft_even_with_same_color() {
    let (mut h, field) = shape();
    h.type_field_then_enter(field, "#XYZ");
    assert!(h.find_text_in("#XYZ", h.right_panel_rect()).is_some());
    let id = egui::Id::unique(("prop_text_body", "shape"));
    let mut state = egui::TextEdit::load_state(&h.ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(1),
            egui::text::CCursor::new(3),
        )));
    state.store(&h.ctx, id);
    assert!(h.find_text_in(ORIGINAL, h.right_panel_rect()).is_some());
}
