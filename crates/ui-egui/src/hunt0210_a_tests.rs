//! Hunt 0210 area A: switching and working in another language.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::BottomTab;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use coursecraft_engine::Session;
use egui::{Id, Modifiers, vec2};
use serde_json::json;

fn hello() -> Course {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&text).expect("valid course")
}

#[test]
fn hunt0210_a_course_settings_dialog_forgets_place_on_language_switch() {
    let mut h = TestHarness::new_with_size(hello(), (1280.0, 900.0));
    h.editor.ui.show_course_settings_window = true;
    h.idle_frame();
    h.idle_frame();
    let en_id = Id::unique(("coursecraft_dialog", "Course settings"));
    let before = h
        .ctx
        .memory(|m| m.area_rect(en_id))
        .expect("English Course settings dialog");
    let title = h.find_text_in("Course Info", before).expect("dialog title");
    h.drag_by(title, vec2(-140.0, -90.0), 4, Modifiers::NONE);
    h.idle_frame();
    let moved = h.ctx.memory(|m| m.area_rect(en_id)).expect("moved dialog");
    assert!(
        (moved.min.x - before.min.x).abs() > 40.0 && (moved.min.y - before.min.y).abs() > 20.0,
        "the test moved the dialog: before {before:?}, moved {moved:?}"
    );

    h.editor.set_language("de");
    h.idle_frame();
    h.idle_frame();
    let after = h
        .ctx
        .memory(|m| m.area_rect(en_id))
        .expect("Course settings dialog keeps its fixed English id in German");
    assert!(
        (after.min.x - moved.min.x).abs() < 8.0 && (after.min.y - moved.min.y).abs() < 8.0,
        "Course settings jumped from moved {moved:?} to {after:?} after switching to German"
    );
}

#[test]
fn hunt0210_a_question_panel_buttons_are_not_localized() {
    let mut s = Session::blank("Course");
    s.execute(
        "question.set",
        &json!({
            "slide": "slide1",
            "question": {
                "kind": "multiple_choice",
                "prompt": "Q?",
                "choices": [
                    { "id": "a", "text": "A", "correct": true },
                    { "id": "b", "text": "B" }
                ]
            }
        }),
    )
    .expect("question.set");
    let mut h = TestHarness::new_with_size(s.course.clone(), (1600.0, 1000.0));
    h.editor.selection.slide = "slide1".into();
    h.editor.ui.bottom_tab = BottomTab::Question;
    h.editor.set_language("pseudo");
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("⟦Remove question⟧").is_some(),
        "Remove question should be drawn through tl! in pseudo"
    );
    assert!(
        h.find_text("Remove question").is_none(),
        "Remove question is drawn in plain English in pseudo"
    );
    assert!(
        h.find_text("⟦Add Submit button⟧").is_some(),
        "Add Submit button should be drawn through tl! in pseudo"
    );
    assert!(
        h.find_text("Add Submit button").is_none(),
        "Add Submit button is drawn in plain English in pseudo"
    );
}

#[test]
fn hunt0210_a_new_slide_layout_menu_labels_are_not_localized() {
    let mut h = TestHarness::new(Session::blank("Course").course);
    h.editor.set_language("pseudo");
    h.idle_frame();
    let caret = h
        .find_icon(coursecraft_render::Icon::CaretDown)
        .expect("toolbar caret");
    h.click_at(caret);
    h.idle_frame();
    assert!(
        h.find_text("⟦Blank⟧").is_some(),
        "Blank layout entry should be drawn through tl! in pseudo"
    );
    assert!(
        h.find_text("Blank").is_none(),
        "Blank layout entry is drawn in plain English in pseudo"
    );
}

#[test]
fn hunt0210_a_layer_settings_dialog_labels_are_not_localized() {
    let mut h = TestHarness::new(hello());
    h.editor.selection.slide = "s-intro".into();
    h.editor.set_language("pseudo");
    h.idle_frame();
    crate::layers::open_layer_settings(&mut h.editor, "s-intro", "about");
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("Layer settings: About").is_none(),
        "Layer settings title stays plain English in pseudo"
    );
    assert!(
        h.find_text("OK").is_none(),
        "Layer settings OK button stays plain English in pseudo"
    );
}

#[test]
fn hunt0210_a_template_picker_buttons_are_not_localized() {
    let course =
        crate::welcome::template_course(crate::welcome::TemplateId::Blank).expect("blank template");
    let mut h = TestHarness::new(course);
    h.editor.ui.show_welcome = false;
    h.editor.set_library_templates_available(true);
    h.editor
        .set_library_templates(vec![crate::LibraryTemplateEntry {
            id: "intro-card".to_owned(),
            title: "Intro Card".to_owned(),
        }]);
    let slide = h.editor.session.course.scenes[0].slides[0].id.clone();
    h.editor
        .run(
            "template.save",
            json!({ "slide": slide, "title": "Course Tpl" }),
        )
        .expect("template saved");
    h.editor.ui.ribbon.visible = true;
    h.editor.set_language("pseudo");
    h.idle_frame();
    h.idle_frame();
    // Click the New Slide split button's caret on the ribbon (its options button).
    let ribbon = h.editor.ui.ribbon.rect;
    let new_slide_lbl = crate::tl!("New Slide");
    let new_slide_arrow = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::Role::Button
                && ribbon.contains(w.bounds.center())
                && w.label
                    .as_deref()
                    .is_some_and(|l| l.contains("New Slide") && l.contains("options"))
        })
        .map(|w| w.bounds.center())
        .or_else(|| {
            h.find_text_in(new_slide_lbl, ribbon)
                .map(|p| egui::pos2(p.x, p.y + 20.0))
        })
        .expect("New Slide options caret on ribbon");
    h.click_at(new_slide_arrow);
    h.idle_frame();
    // "Save to my library" lives inside the "My templates" submenu of New Slide.
    let my_templates = h
        .find_text_last("⟦My templates⟧")
        .expect("My templates submenu in New Slide menu");
    h.hover_at(my_templates);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.find_text("⟦Save to my library⟧").is_some(),
        "Save to my library should be drawn through tl! in pseudo"
    );
    assert!(
        h.find_text("Save to my library").is_none(),
        "Save to my library is drawn in plain English in pseudo"
    );
}

#[test]
fn hunt0210_a_rtl_trigger_row_hover_shifts_sentence_and_clicks_wrong_value() {
    let json = json!({
        "schema_version": 1,
        "id": "rtl-trigger",
        "title": "RTL trigger",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [{
                    "id": "btn1",
                    "name": "Button 1",
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#2563EB" },
                    "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 }
                }],
                "triggers": [{
                    "when": { "event": "click", "object": "btn1" },
                    "action": { "action": "jump_to_slide", "target": "next" }
                }]
            }]
        }]
    });
    let course: Course = serde_json::from_value(json).expect("course");
    let mut h = TestHarness::new_with_size(course, (1280.0, 720.0));
    h.editor.selection.slide = "s1".into();
    h.editor.selection.layer = None;
    h.editor.selection.object = None;
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.editor.set_language("ar");
    h.idle_frame();
    h.idle_frame();
    let before = *h
        .editor
        .ui
        .triggers
        .inline_token_rects
        .get(&(0, 0))
        .expect("action slide token");
    h.frame(vec![egui::Event::PointerMoved(before.center())]);
    let after = *h
        .editor
        .ui
        .triggers
        .inline_token_rects
        .get(&(0, 0))
        .expect("action slide token after hover");
    // The click is aimed at the action slide value the reader saw before hovering.
    h.click_at(before.center());
    let picker = h
        .editor
        .ui
        .triggers
        .inline_picker
        .as_ref()
        .expect("clicking the visible action slide value opens a picker");
    assert_eq!(
        picker.slot,
        crate::triggers_inline::InlineSlotKind::ActionSlide,
        "hovering shifted the sentence ({before:?} -> {after:?}), so the click hit another token"
    );
}

#[test]
fn hunt0210_a_publish_missing_player_notice_is_not_localized() {
    let mut h = TestHarness::new_with_size(hello(), (1280.0, 900.0));
    h.editor.set_publish_available(false);
    h.editor.set_language("pseudo");
    h.editor.open_publish_dialog();
    for _ in 0..3 {
        h.idle_frame();
    }
    assert!(
        h.find_text(
            "⟦This build doesn't include the player. Run cargo xtask build-player and rebuild.⟧"
        )
        .is_some(),
        "the missing-player notice should be drawn through tl! in pseudo"
    );
    assert!(
        h.find_text(
            "This build doesn't include the player. Run cargo xtask build-player and rebuild."
        )
        .is_none(),
        "the missing-player notice is drawn in plain English in pseudo"
    );
}
