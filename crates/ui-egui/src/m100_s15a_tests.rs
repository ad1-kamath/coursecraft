//! M100 s15a: Preview shows and clears `answerRequired` notice, and Form View
//! renders with custom theme fonts.

use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use serde_json::json;

fn s15a_question_course() -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "m100-s15a-ui",
            "title": "S15a UI",
            "slide_size": { "w": 1280, "h": 720 },
            "theme": {
                "font": "Inter",
                "font_weight": 500,
                "heading_font": "Inter",
                "heading_font_weight": 800
            },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Question",
                    "objects": [{
                        "id": "submit_btn",
                        "name": "Submit",
                        "kind": { "type": "button", "label": "Submit" },
                        "frame": { "x": 1000, "y": 620, "w": 180, "h": 48 }
                    }],
                    "triggers": [{
                        "when": { "event": "click", "object": "submit_btn" },
                        "action": { "action": "submit_question" }
                    }],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "Pick one",
                        "choices": [
                            { "id": "a", "text": "Alpha", "correct": true },
                            { "id": "b", "text": "Beta", "correct": false }
                        ]
                    }
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course")
}

#[test]
fn m100_s15a_preview_and_form_view_question_fonts_and_notice() {
    let mut h = TestHarness::new_with_size(s15a_question_course(), (1280.0, 800.0));

    // Open Form View and render a couple of frames with custom theme fonts.
    h.editor.ui.question_form_view = true;
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.question_form.prompt_rect.is_some());

    // Switch back to Slide View and open Preview.
    h.editor.ui.question_form_view = false;
    h.idle_frame();
    h.editor.open_preview_at(None);
    for _ in 0..3 {
        h.idle_frame();
    }

    let preview = h.editor.preview.as_ref().expect("preview");
    assert!(preview.frame.answer_required_rect().is_none());

    // Click Submit button with nothing selected.
    let submit_pos = {
        let preview = h.editor.preview.as_ref().expect("preview");
        let t = preview.view.last_transform().expect("transform");
        t.to_screen_rect(egui::Rect::from_min_size(
            egui::pos2(1000.0, 620.0),
            egui::vec2(180.0, 48.0),
        ))
        .center()
    };
    h.click_at(submit_pos);
    h.idle_frame();
    h.idle_frame();

    let preview = h.editor.preview.as_ref().expect("preview");
    assert!(
        preview.frame.answer_required_rect().is_some(),
        "answer_required_rect should be visible after empty Submit"
    );

    // Click first choice row to select it and clear the notice.
    let choice_pos = {
        let preview = h.editor.preview.as_ref().expect("preview");
        let t = preview.view.last_transform().expect("transform");
        let choice = preview
            .view
            .last_items()
            .iter()
            .find(|it| matches!(it.visual, coursecraft_render::Visual::ChoiceRow { .. }))
            .expect("choice row");
        t.to_screen_rect(choice.rect).center()
    };
    h.click_at(choice_pos);
    h.idle_frame();
    h.idle_frame();

    let preview = h.editor.preview.as_ref().expect("preview");
    assert!(
        preview.frame.answer_required_rect().is_none(),
        "answer_required_rect should clear after selecting a choice"
    );
}
