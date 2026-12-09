//! Tests for Milestone 50 step s4: Quiz and publishing fixes.

use crate::status::format_issue_path;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

fn has_text_containing(h: &mut TestHarness, needle: &str) -> bool {
    fn walk(shape: &egui::epaint::Shape, needle: &str) -> bool {
        match shape {
            egui::epaint::Shape::Text(t) => t.galley.text().contains(needle),
            egui::epaint::Shape::Vec(v) => v.iter().any(|s| walk(s, needle)),
            _ => false,
        }
    }
    let shapes = h.frame_shapes(Vec::new());
    shapes.iter().any(|cs| walk(&cs.shape, needle))
}

fn question_with_disabled_submit_course() -> Course {
    let mut course = Course::from_json(
        r##"{
            "schema_version": 1,
            "id": "m50_s4_q",
            "title": "M50 S4 Question",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "sc1",
                "title": "Main",
                "slides": [{
                    "id": "s1",
                    "title": "Quiz Slide",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "btn1",
                        "name": "Submit Button",
                        "frame": { "x": 100.0, "y": 500.0, "w": 140.0, "h": 44.0 },
                        "kind": { "type": "button", "label": "Submit" }
                    }],
                    "question": {
                        "kind": "multiple_choice",
                        "prompt": "2 + 2?",
                        "choices": [
                            { "id": "a", "text": "3", "correct": false },
                            { "id": "b", "text": "4", "correct": true }
                        ]
                    }
                }]
            }]
        }"##,
    )
    .expect("valid course");
    course.scenes[0].slides[0]
        .triggers
        .push(coursecraft_course::Trigger {
            action: coursecraft_course::Action::SubmitQuestion,
            when: coursecraft_course::Event::Click {
                object: "btn1".into(),
            },
            condition: None,
            disabled: true,
        });
    course
}

#[test]
fn m50_s4_disabled_submit_trigger_still_warns_in_question_panel() {
    let mut h = TestHarness::new(question_with_disabled_submit_course());
    h.editor.ui.bottom_tab = crate::BottomTab::Question;
    h.frame(Vec::new());
    assert!(
        has_text_containing(
            &mut h,
            "No control on this slide submits the question: add a Submit button"
        ),
        "expected Submit warning when only Submit trigger is disabled"
    );
}

#[test]
fn m50_s4_check_course_shows_readable_slide_titles_instead_of_json_pointers() {
    let course = question_with_disabled_submit_course();
    let q_label = format_issue_path(&course, "/scenes/0/slides/0/question");
    assert_eq!(q_label, "Slide 1 (Quiz Slide) › Question");
    assert!(!q_label.contains("/scenes/"));

    let obj_label = format_issue_path(&course, "/scenes/0/slides/0/objects/0");
    assert_eq!(obj_label, "Slide 1 (Quiz Slide) › Submit Button");

    // Hostile usize::MAX indices must not overflow or panic.
    let max_trigger = format!("/scenes/0/slides/0/triggers/{}", usize::MAX);
    assert_eq!(
        format_issue_path(&course, &max_trigger),
        format!("Slide 1 (Quiz Slide) › Trigger {}", usize::MAX)
    );
    let max_cue = format!("/scenes/0/slides/0/cue_points/{}", usize::MAX);
    assert_eq!(
        format_issue_path(&course, &max_cue),
        format!("Slide 1 (Quiz Slide) › Cue {}", usize::MAX)
    );

    // Multi-scene courses use global play-order slide numbers, and blank cue names fall back cleanly.
    let mut multi = course.clone();
    multi.scenes[0].slides[0]
        .cue_points
        .push(coursecraft_course::SlideCue {
            id: "c1".into(),
            name: "   ".into(),
            at_ms: 1000,
        });
    assert_eq!(
        format_issue_path(&multi, "/scenes/0/slides/0/cue_points/0"),
        "Slide 1 (Quiz Slide) › Cue 1"
    );
    multi.scenes.push(coursecraft_course::Scene {
        id: "sc2".into(),
        title: "Part 2".into(),
        start_slide: None,
        slides: vec![coursecraft_course::Slide {
            id: "s2".into(),
            title: "Summary".into(),
            ..multi.scenes[0].slides[0].clone()
        }],
    });
    assert_eq!(
        format_issue_path(&multi, "/scenes/1/slides/0/question"),
        "Slide 2 (Summary) › Question"
    );

    // Open Check Course UI and confirm readable titles appear instead of raw JSON pointers.
    let mut h = TestHarness::new(course);
    h.editor.ui.show_validation_window = true;
    h.frame(Vec::new());
    assert!(
        has_text_containing(&mut h, "Slide 1 (Quiz Slide) › Question"),
        "Check Course window should display readable slide title"
    );
    assert!(
        !has_text_containing(&mut h, "/scenes/0/slides/0/question"),
        "Check Course window must not display raw JSON pointer"
    );
}

#[test]
fn m50_s4_translate_dialog_has_no_stale_latin_only_disclaimer_and_allows_cyrillic() {
    let mut h = TestHarness::new(question_with_disabled_submit_course());
    h.editor.set_ai_config(Some(coursecraft_ai::AiConfig {
        base_url: "http://localhost:1234/v1".to_owned(),
        model: "test-model".to_owned(),
        api_key: String::new(),
        speech_to_text_model: "whisper-1".to_owned(),
        text_to_speech_model: "tts-1".to_owned(),
        voice: "alloy".to_owned(),
    }));
    h.editor.ui.translate.open = true;
    h.editor.ui.translate.target_language = "ru".to_owned();
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(
        !has_text_containing(
            &mut h,
            "The bundled font is Latin only; non-Latin scripts aren't drawn yet."
        ),
        "stale Latin-only disclaimer must be removed"
    );
    assert!(
        !has_text_containing(
            &mut h,
            "This language uses a script the bundled font may not draw."
        ),
        "Cyrillic (ru) should not trigger missing-glyph warning"
    );
    assert!(
        has_text_containing(
            &mut h,
            "Bundled fonts cover Latin, Greek, and Cyrillic; other scripts can embed a font."
        ),
        "expected updated font coverage note"
    );
}
