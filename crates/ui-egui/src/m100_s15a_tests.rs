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

fn to_canvas_screen(h: &TestHarness, slide_pos: egui::Pos2) -> egui::Pos2 {
    let rect = h.editor.ui.last_slide_rect.expect("slide rect");
    let scale = rect.width() / h.editor.session.course.slide_size.w as f32;
    rect.min + egui::vec2(slide_pos.x * scale, slide_pos.y * scale)
}

#[test]
fn m100_s15a_canvas_question_items_match_wrapped_prompt_layout() {
    let long_prompt = "This is a very long question prompt that wraps across many lines in the standard slide width so that the editor canvas must shift unplaced choices downward and hit-test them at their shifted rects rather than the raw unadjusted layout.";
    let course = Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "m100-s15a-canvas-qi",
            "title": "Canvas Question Items",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "Long Q",
                    "objects": [],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": long_prompt,
                        "choices": [
                            { "id": "a", "text": "Alpha", "correct": true },
                            { "id": "b", "text": "Beta", "correct": false },
                            { "id": "c", "text": "Gamma", "correct": false }
                        ]
                    }
                }]
            }]
        })
        .to_string(),
    )
    .expect("valid course");

    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    h.idle_frame();
    h.idle_frame();

    let (prompt_rect, choice_a_rect) = {
        let slide = h
            .editor
            .session
            .course
            .slide(&h.editor.selection.slide)
            .expect("slide");
        let mut composed =
            coursecraft_render::compose_authoring(&h.editor.session.course, slide, None);
        coursecraft_render::adjust_question_prompt_layout(
            &h.ctx,
            &mut composed,
            slide,
            Some(&h.editor.session.course.theme),
            h.editor.session.course.slide_size,
        );
        let prompt = composed
            .iter()
            .find(|it| matches!(it.visual, coursecraft_render::Visual::Prompt { .. }))
            .expect("prompt item")
            .rect;
        let choice_a = composed
            .iter()
            .find(|it| {
                matches!(it.visual, coursecraft_render::Visual::ChoiceRow { .. })
                    && matches!(
                        &it.hit,
                        coursecraft_render::Hit::QuestionChrome(id)
                            | coursecraft_render::Hit::Choice(id)
                            if id == "a"
                    )
            })
            .expect("choice a item")
            .rect;
        (prompt, choice_a)
    };
    assert!(
        prompt_rect.height() > 80.0 && choice_a_rect.min.y > 160.0,
        "expected wrapped prompt ({prompt_rect:?}) to shift choice a ({choice_a_rect:?})"
    );

    // Clicking the center of the shifted choice A row must select `qi:choice:a`.
    h.click_at(to_canvas_screen(&h, choice_a_rect.center()));
    h.idle_frame();
    assert_eq!(
        h.editor.ui.question.selected_item.as_deref(),
        Some("qi:choice:a"),
        "clicking shifted choice row must select qi:choice:a"
    );

    // Clicking near the bottom of the grown prompt (which used to be choice A's
    // unadjusted top) must select `qi:prompt`.
    let grown_prompt_pos = egui::pos2(prompt_rect.center().x, prompt_rect.max.y - 6.0);
    assert!(
        grown_prompt_pos.y > 140.0,
        "grown prompt bottom should extend past default 140: {prompt_rect:?}"
    );
    h.click_at(to_canvas_screen(&h, grown_prompt_pos));
    h.idle_frame();
    assert_eq!(
        h.editor.ui.question.selected_item.as_deref(),
        Some("qi:prompt"),
        "clicking wrapped prompt extension must select qi:prompt"
    );
}

fn find_text_fonts_in_shapes(
    shapes: &[egui::epaint::ClippedShape],
    needle: &str,
) -> Vec<egui::FontId> {
    fn walk(shape: &egui::epaint::Shape, needle: &str, out: &mut Vec<egui::FontId>) {
        match shape {
            egui::epaint::Shape::Text(text) => {
                if text.galley.text().contains(needle)
                    && let Some(section) = text.galley.job.sections.first()
                {
                    out.push(section.format.font_id.clone());
                }
            }
            egui::epaint::Shape::Vec(children) => {
                for child in children {
                    walk(child, needle, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for cs in shapes {
        walk(&cs.shape, needle, &mut out);
    }
    out
}

#[test]
fn m100_s15a_form_view_other_kinds_use_theme_body_font() {
    let cases = [
        (
            "sequence",
            json!({
                "kind": "sequence",
                "prompt": "Order these",
                "choices": [
                    { "id": "s1", "text": "SeqFirstUnique", "correct": true },
                    { "id": "s2", "text": "SeqSecondUnique", "correct": false }
                ]
            }),
            vec!["SeqFirstUnique"],
        ),
        (
            "matching",
            json!({
                "kind": "matching",
                "prompt": "Match these",
                "choices": [],
                "pairs": [
                    { "id": "p1", "left": "MatchLeftUnique", "right": "MatchRightUnique" },
                    { "id": "p2", "left": "Left2", "right": "Right2" }
                ]
            }),
            vec!["MatchLeftUnique", "MatchRightUnique"],
        ),
        (
            "fill_in",
            json!({
                "kind": "fill_in",
                "prompt": "Fill it",
                "choices": [],
                "accepted": ["FillAnswerUnique"]
            }),
            vec!["FillAnswerUnique"],
        ),
        (
            "word_bank",
            json!({
                "kind": "word_bank",
                "prompt": "Complete sentence",
                "choices": [],
                "word_bank_text": "SentenceUnique {blank}",
                "word_bank_distractors": ["DistractorUnique"]
            }),
            vec!["SentenceUnique", "DistractorUnique"],
        ),
    ];

    for (name, question, needles) in cases {
        let course = Course::from_json(
            &json!({
                "schema_version": 1,
                "id": format!("m100-s15a-fv-{name}"),
                "title": "Form View Fonts",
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
                        "title": "Q",
                        "objects": [],
                        "question": question
                    }]
                }]
            })
            .to_string(),
        )
        .expect("valid course");

        let mut h = TestHarness::new_with_size(course, (1280.0, 800.0));
        h.editor.ui.question_form_view = true;
        h.idle_frame();
        let shapes = h.frame_shapes(Vec::new());
        let expected_body = coursecraft_render::font::question_body_font(
            &h.ctx,
            Some(&h.editor.session.course.theme),
            14.0,
        );
        for needle in needles {
            let actual = find_text_fonts_in_shapes(&shapes, needle);
            assert!(
                actual.contains(&expected_body),
                "{name}: expected {needle:?} in Form View to use theme body font {expected_body:?}, got {actual:?}"
            );
        }
    }
}
