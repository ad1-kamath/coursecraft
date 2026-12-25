//! Regression tests for M52 B-03 (Part 2): flush buffered Question and States
//! edits on slide/object switch, dock tab switch, and `Editor::flush_pending_edits`.

use crate::BottomTab;
use crate::dock::{self, Panel};
use crate::properties::PropertiesTab;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use craft_ui::docking::Action as DockAction;
use serde_json::json;

fn question_and_states_course() -> Course {
    let raw = json!({
        "schema_version": 1,
        "id": "m52-b03-p2",
        "title": "M52 B-03 Part 2",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{ "id": "m1", "title": "Default", "objects": [] }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Question Slide",
                    "notes": "Initial notes",
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Original prompt",
                        "choices": [
                            { "id": "c1", "text": "A", "correct": true },
                            { "id": "c2", "text": "B", "correct": false }
                        ],
                        "points": 10,
                        "attempts": 1
                    },
                    "objects": [
                        {
                            "id": "btn1",
                            "name": "Button A",
                            "frame": { "x": 40, "y": 40, "w": 200, "h": 60 },
                            "kind": {
                                "type": "button",
                                "label": "Click me"
                            },
                            "states": [
                                {
                                    "name": "visited",
                                    "fill": "#112233",
                                    "text": "Visited"
                                }
                            ]
                        },
                        {
                            "id": "btn2",
                            "name": "Button B",
                            "frame": { "x": 40, "y": 140, "w": 200, "h": 60 },
                            "kind": {
                                "type": "button",
                                "label": "Other"
                            }
                        }
                    ]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "notes": "Slide 2 notes",
                    "objects": []
                }
            ]
        }]
    });
    serde_json::from_value(raw).expect("valid course")
}

#[test]
fn m52_b03_question_prompt_preserved_when_switching_slides() {
    let mut h = TestHarness::new(question_and_states_course());
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    h.editor.selection.slide = "s1".to_owned();
    h.show_question_panel();

    assert_eq!(h.editor.ui.question.last_synced_slide, "s1");
    h.editor.ui.question.prompt = "Edited prompt before slide switch".to_owned();

    h.editor.selection.slide = "s2".to_owned();
    h.editor.selection.object = None;
    h.frame(vec![]);

    let slide1 = h.editor.session.course.slide("s1").expect("slide 1");
    let q1 = slide1.question.as_ref().expect("question on s1");
    assert_eq!(q1.prompt, "Edited prompt before slide switch");
}

#[test]
fn m52_b03_states_buffer_preserved_when_selecting_another_object() {
    let mut h = TestHarness::new(question_and_states_course());
    h.editor.ui.bottom_tab = BottomTab::States;
    dock::request_bottom_tab(&mut h.editor, BottomTab::States);
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.object = Some("btn1".to_owned());
    h.frame(vec![]);

    assert_eq!(
        h.editor.ui.states.last_synced_selection.object.as_deref(),
        Some("btn1")
    );
    let buf = h
        .editor
        .ui
        .states
        .edit_buffers
        .get_mut("visited")
        .expect("visited buffer");
    buf.fill_hex = "#445566".to_owned();
    buf.text_override = "Done!".to_owned();

    // Switch selection to btn2 without blurring the state fields.
    h.editor.selection.object = Some("btn2".to_owned());
    h.frame(vec![]);

    let slide1 = h.editor.session.course.slide("s1").expect("slide 1");
    let (btn1, _) = slide1.object("btn1").expect("btn1");
    let visited = btn1
        .states
        .iter()
        .find(|s| s.name == "visited")
        .expect("visited state");
    assert_eq!(visited.fill.as_ref().map(|c| c.0.as_str()), Some("#445566"));
    assert_eq!(visited.text.as_deref(), Some("Done!"));
}

#[test]
fn m52_b03_dock_tab_switch_flushes_dirty_notes_and_question() {
    let mut h = TestHarness::new(question_and_states_course());
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    h.editor.selection.slide = "s1".to_owned();
    h.editor.ui.dock.enabled = true;
    h.frame(vec![]);
    h.show_question_panel();

    h.editor.ui.properties.slide_notes = "Buffered notes before dock switch".to_owned();
    h.editor.ui.question.prompt = "Buffered prompt before dock switch".to_owned();

    dock::apply(
        &mut h.editor,
        vec![DockAction::Activate {
            panel: Panel::Timeline,
        }],
    );

    let slide1 = h.editor.session.course.slide("s1").expect("slide 1");
    assert_eq!(slide1.notes, "Buffered notes before dock switch");
    assert_eq!(
        slide1.question.as_ref().map(|q| q.prompt.as_str()),
        Some("Buffered prompt before dock switch")
    );
}

#[test]
fn m52_b03_inspector_edit_state_flush_not_overwritten_by_states_panel() {
    let mut h = TestHarness::new(question_and_states_course());
    h.editor.ui.bottom_tab = BottomTab::States;
    dock::request_bottom_tab(&mut h.editor, BottomTab::States);
    h.editor.enter_edit_state("s1", "btn1", "visited");
    h.frame(vec![]);

    // Both Inspector (Format) and States are synced at the same revision.
    // Edit the state's fill and label in the Inspector without touching States.
    h.editor.ui.properties.button_fill = "#AABBCC".to_owned();
    h.editor.ui.properties.button_label = "Inspector text".to_owned();

    h.editor.flush_pending_edits();

    let slide1 = h.editor.session.course.slide("s1").expect("slide 1");
    let (btn1, _) = slide1.object("btn1").expect("btn1");
    let visited = btn1
        .states
        .iter()
        .find(|s| s.name == "visited")
        .expect("visited state");
    assert_eq!(visited.fill.as_ref().map(|c| c.0.as_str()), Some("#AABBCC"));
    assert_eq!(visited.text.as_deref(), Some("Inspector text"));
}

#[test]
fn m52_b03_states_rename_flush_preserves_edit_buffer_fill_and_text() {
    let mut h = TestHarness::new(question_and_states_course());
    h.editor.ui.bottom_tab = BottomTab::States;
    dock::request_bottom_tab(&mut h.editor, BottomTab::States);
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.object = Some("btn1".to_owned());
    h.editor.ui.preview_state = Some("visited".to_owned());
    h.frame(vec![]);

    // Buffer an inline rename of "visited" -> "done", then flush (e.g. Ctrl+S).
    h.editor.ui.states.renaming_state = Some("visited".to_owned());
    h.editor.ui.states.rename_buffer = "done".to_owned();
    h.editor.flush_pending_edits();

    // Render another frame on the same object, confirm the built-in rename modal,
    // then switch away to btn2.
    h.frame(vec![]);
    h.press(egui::Key::Enter, egui::Modifiers::NONE);
    h.frame(vec![]);
    h.editor.selection.object = Some("btn2".to_owned());
    h.frame(vec![]);

    let slide1 = h.editor.session.course.slide("s1").expect("slide 1");
    let (btn1, _) = slide1.object("btn1").expect("btn1");
    let done = btn1
        .states
        .iter()
        .find(|s| s.name == "done")
        .expect("renamed state");
    assert_eq!(done.fill.as_ref().map(|c| c.0.as_str()), Some("#112233"));
    assert_eq!(done.text.as_deref(), Some("Visited"));
}

#[test]
fn m52_b03_question_and_states_undo_does_not_recommit_stale_buffers() {
    let mut h = TestHarness::new(question_and_states_course());
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    h.editor.ui.bottom_tab = BottomTab::States;
    dock::request_bottom_tab(&mut h.editor, BottomTab::States);
    h.editor.selection.slide = "s1".to_owned();
    h.editor.selection.object = Some("btn1".to_owned());
    h.frame(vec![]);

    h.editor.ui.question.prompt = "Stale prompt".to_owned();
    h.editor
        .ui
        .states
        .edit_buffers
        .get_mut("visited")
        .expect("visited buffer")
        .text_override = "Stale text".to_owned();

    // External command advances revision (e.g. Undo/Redo or script edit).
    h.editor.run(
        "slide.update",
        json!({ "slide": "s1", "title": "Updated title" }),
    );
    h.editor.flush_pending_edits();

    let slide1 = h.editor.session.course.slide("s1").expect("slide 1");
    assert_eq!(
        slide1.question.as_ref().map(|q| q.prompt.as_str()),
        Some("Original prompt")
    );
    let (btn1, _) = slide1.object("btn1").expect("btn1");
    let visited = btn1
        .states
        .iter()
        .find(|s| s.name == "visited")
        .expect("visited state");
    assert_eq!(visited.text.as_deref(), Some("Visited"));
}
