//! Headless tests for A10: Question editor reachable in the right side panel.

use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use serde_json::json;

fn many_questions_course() -> Course {
    let question = |id: &str, question: serde_json::Value| json!({ "id": id, "title": id, "objects": [], "question": question });
    let course = json!({
        "schema_version": 1,
        "id": "many",
        "title": "Many questions",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "scene1", "title": "Scene 1", "slides": [
            question("q1", json!({
                "kind": "multiple_choice", "prompt": "First?",
                "points": 10, "attempts": 1,
                "choices": [
                    { "id": "a", "text": "Yes", "correct": true },
                    { "id": "b", "text": "No" }
                ]
            })),
            question("q2", json!({
                "kind": "multiple_choice", "prompt": "Second?",
                "points": 20, "attempts": 2,
                "choices": [
                    { "id": "a", "text": "Yes", "correct": true },
                    { "id": "b", "text": "No" }
                ]
            })),
            question("q3", json!({
                "kind": "fill_in", "prompt": "Third?",
                "points": 10, "attempts": 1, "choices": [], "accepted": ["answer"]
            }))
        ] }]
    });
    Course::from_json(&course.to_string()).expect("valid course")
}

fn hello() -> Course {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&json).expect("valid course")
}

#[test]
fn right_panel_shows_question_editor_for_question_slide_and_edits_prompt() {
    let mut harness = TestHarness::new(hello());
    harness.editor.selection.slide = "s-quiz".into();
    harness.editor.selection.object = None;
    harness.show_question_panel();

    let panel = harness.right_panel_rect();
    let prompt_pos = harness
        .scroll_right_panel_to("You see a spill in the corridor. What do you do first?")
        .expect("question prompt field should be visible in the right panel");
    let click_away = harness.find_text_in("Prompt", panel).expect("Prompt label");
    harness.set_multiline_field(prompt_pos, "Updated spill prompt", click_away);

    let prompt = harness
        .editor
        .session
        .course
        .slide("s-quiz")
        .and_then(|s| s.question.as_ref())
        .map(|q| q.prompt.as_str())
        .expect("question on s-quiz");
    assert_eq!(prompt, "Updated spill prompt");
}

#[test]
fn right_panel_shows_question_editor_for_question_object_and_hides_otherwise() {
    let mut harness = TestHarness::new(hello());

    // Non-question slide: no Question section in the right panel.
    harness.editor.selection.slide = "s-intro".into();
    harness.editor.selection.object = None;
    harness.idle_frame();
    harness.idle_frame();
    assert!(
        harness
            .find_text_in("Question", harness.right_panel_rect())
            .is_none(),
        "non-question slide should not show Question section"
    );

    // Non-question object on non-question slide: no Question section.
    harness.editor.selection.object = Some("btn-start".into());
    harness.idle_frame();
    harness.idle_frame();
    assert!(
        harness
            .find_text_in("Question", harness.right_panel_rect())
            .is_none(),
        "non-question object should not show Question section"
    );

    // Question-related object (btn-submit has SubmitQuestion trigger): Format tab shows Question section.
    harness.editor.selection.slide = "s-quiz".into();
    harness.editor.selection.object = Some("btn-submit".into());
    harness.idle_frame();
    harness.idle_frame();

    // The section names the kind and leads to the panel where the question is edited.
    let edit = harness
        .scroll_right_panel_to("Edit question")
        .expect("question-related object shows the Question section");
    assert!(
        harness.find_text("Prompt").is_none(),
        "the question is edited in one place"
    );
    harness.click_at(edit);
    harness.idle_frame();
    harness.idle_frame();
    assert_eq!(harness.editor.ui.bottom_tab, crate::BottomTab::Question);
    assert!(harness.find_text("Prompt").is_some());
}

#[test]
fn the_question_panel_edits_undoes_and_redoes_a_prompt() {
    let mut harness = TestHarness::new(hello());
    harness.editor.selection.slide = "s-quiz".into();
    harness.editor.selection.object = None;
    harness.show_question_panel();
    let before = "You see a spill in the corridor. What do you do first?";
    let prompt_now = |h: &TestHarness| {
        h.editor
            .session
            .course
            .slide("s-quiz")
            .and_then(|s| s.question.as_ref())
            .map(|q| q.prompt.clone())
            .unwrap_or_default()
    };
    let prompt = harness.scroll_right_panel_to(before).expect("prompt");
    let away = harness.find_text("Prompt").expect("Prompt label");
    harness.set_multiline_field(prompt, "Edited in the panel", away);
    assert_eq!(prompt_now(&harness), "Edited in the panel");

    harness.editor.session.undo().expect("undo");
    harness.idle_frame();
    harness.idle_frame();
    assert_eq!(prompt_now(&harness), before);
    assert!(harness.find_text(before).is_some(), "the panel follows");

    harness.editor.session.redo().expect("redo");
    harness.idle_frame();
    harness.idle_frame();
    assert_eq!(prompt_now(&harness), "Edited in the panel");
    assert!(harness.find_text("Edited in the panel").is_some());
}

#[test]
fn several_question_slides_share_only_the_settings_they_touch() {
    let mut harness = TestHarness::new(many_questions_course());
    harness.editor.selection.slide = "q1".into();
    harness.editor.selection.also_slides = vec!["q2".into(), "q3".into()];
    harness.show_question_panel();
    let depth = harness.editor.session.undo_len();
    let revision = harness.editor.session.revision;
    for _ in 0..3 {
        harness.idle_frame();
    }
    assert_eq!(
        harness.editor.session.revision, revision,
        "opening writes nothing"
    );
    assert_eq!(
        harness.editor.session.undo_len(),
        depth,
        "opening adds no undo step"
    );
    assert!(harness.find_text("3 questions selected").is_some());
    assert!(harness.find_text("Prompt").is_none());
    assert!(harness.find_text("Kind").is_none());
    assert!(harness.scroll_right_panel_to("Points").is_some());
    assert!(
        harness
            .scroll_right_panel_to("Points off when wrong")
            .is_some()
    );
    assert!(
        harness
            .scroll_right_panel_to("Attempts (0 = unlimited)")
            .is_some()
    );
    assert!(harness.scroll_right_panel_to("Shuffle").is_some());
    assert!(harness.scroll_right_panel_to("Limit the time").is_some());
    assert!(
        harness.find_text("Applies to 2 of 3").is_some(),
        "shuffle only applies to the two multiple choice questions"
    );
    assert!(
        harness.find_text("Mixed").is_some(),
        "differing points and attempts show Mixed"
    );

    let shuffle = harness
        .scroll_right_panel_to("Shuffle")
        .expect("Shuffle control");
    let before = harness.editor.session.course.clone();
    harness.click_at(shuffle);
    harness.idle_frame();
    let q1 = harness
        .editor
        .session
        .course
        .slide("q1")
        .and_then(|slide| slide.question.as_ref())
        .expect("q1");
    let q2 = harness
        .editor
        .session
        .course
        .slide("q2")
        .and_then(|slide| slide.question.as_ref())
        .expect("q2");
    let q3 = harness
        .editor
        .session
        .course
        .slide("q3")
        .and_then(|slide| slide.question.as_ref())
        .expect("q3");
    assert!(q1.shuffle && q2.shuffle, "shuffle turns on for both");
    assert_eq!((q1.points, q2.points), (10, 20), "points are untouched");
    assert_eq!((q1.attempts, q2.attempts), (1, 2), "attempts are untouched");
    assert_eq!((q3.points, q3.attempts, q3.shuffle), (10, 1, false));
    assert_eq!(
        harness.editor.session.undo_len(),
        depth + 1,
        "one undo step for both slides"
    );
    harness.editor.session.undo().expect("undo");
    assert_eq!(harness.editor.session.course, before);
}

#[test]
fn mixed_points_and_time_limit_change_every_selected_question() {
    let mut harness = TestHarness::new(many_questions_course());
    harness.editor.selection.slide = "q1".into();
    harness.editor.selection.also_slides = vec!["q2".into(), "q3".into()];
    harness.show_question_panel();
    let field = harness
        .find_text_containing(" pts")
        .expect("mixed points field shows the first value");
    harness.set_field(field, "25");
    harness.idle_frame();
    for id in ["q1", "q2", "q3"] {
        let q = harness
            .editor
            .session
            .course
            .slide(id)
            .and_then(|slide| slide.question.as_ref())
            .expect("question");
        assert_eq!(q.points, 25, "{id} points");
    }
    let q1 = harness
        .editor
        .session
        .course
        .slide("q1")
        .and_then(|slide| slide.question.as_ref())
        .expect("q1");
    let q2 = harness
        .editor
        .session
        .course
        .slide("q2")
        .and_then(|slide| slide.question.as_ref())
        .expect("q2");
    assert_eq!((q1.attempts, q2.attempts), (1, 2), "attempts stay mixed");

    let limit = harness
        .scroll_right_panel_to("Limit the time")
        .expect("Limit the time checkbox");
    harness.click_at(limit);
    harness.idle_frame();
    for id in ["q1", "q2", "q3"] {
        let q = harness
            .editor
            .session
            .course
            .slide(id)
            .and_then(|slide| slide.question.as_ref())
            .expect("question");
        assert_eq!(q.time_limit_s, Some(60), "{id} time limit");
    }
}

#[test]
fn pending_one_question_text_is_saved_before_the_multi_selection_panel() {
    let mut harness = TestHarness::new(many_questions_course());
    harness.editor.selection.slide = "q1".into();
    harness.show_question_panel();
    let prompt = harness
        .scroll_right_panel_to("First?")
        .expect("prompt field");
    harness.click_at(prompt);
    harness.idle_frame();
    harness.press(egui::Key::A, egui::Modifiers::COMMAND);
    harness.type_text("Saved before the panel changed");
    harness.idle_frame();
    harness.editor.selection.also_slides = vec!["q2".into()];
    harness.idle_frame();
    harness.idle_frame();
    let q1 = harness
        .editor
        .session
        .course
        .slide("q1")
        .and_then(|slide| slide.question.as_ref())
        .expect("q1");
    assert_eq!(q1.prompt, "Saved before the panel changed");
    assert!(harness.find_text("2 questions selected").is_some());
}

#[test]
fn slide_context_menu_opens_question_settings_for_several_questions() {
    let mut harness = TestHarness::new(many_questions_course());
    harness.editor.selection.slide = "q1".into();
    harness.editor.selection.also_slides = vec!["q2".into()];
    harness.idle_frame();
    harness.idle_frame();
    let rect = crate::slide_thumbnail_rect(
        &harness.editor.session.course,
        harness.left_panel_rect(),
        "q1",
    )
    .expect("q1 thumbnail");
    harness.right_click_at(rect.center());
    harness.idle_frame();
    harness.idle_frame();
    let item = harness
        .find_text_last("Question settings…")
        .expect("Question settings… in the slide context menu");
    harness.click_at(item);
    harness.idle_frame();
    harness.idle_frame();
    assert_eq!(harness.editor.ui.bottom_tab, crate::BottomTab::Question);
    assert!(harness.find_text("2 questions selected").is_some());
}

#[test]
fn tabbing_or_cancelling_a_mixed_field_leaves_questions_alone() {
    let mut course = many_questions_course();
    course
        .slide_mut("q1")
        .and_then(|s| s.question.as_mut())
        .expect("q1")
        .time_limit_s = Some(90);
    course
        .slide_mut("q2")
        .and_then(|s| s.question.as_mut())
        .expect("q2")
        .time_limit_s = Some(120);
    let mut harness = TestHarness::new(course);
    harness.editor.selection.slide = "q1".into();
    harness.editor.selection.also_slides = vec!["q2".into()];
    harness.show_question_panel();
    let depth = harness.editor.session.undo_len();

    // Click the mixed Points field and Tab away without typing anything.
    let points_field = harness
        .find_text_containing(" pts")
        .expect("mixed points field");
    harness.click_at(points_field);
    harness.idle_frame();
    harness.press(egui::Key::Tab, egui::Modifiers::NONE);
    harness.idle_frame();
    assert_eq!(
        harness
            .editor
            .session
            .course
            .slide("q1")
            .and_then(|s| s.question.as_ref())
            .map(|q| q.points),
        Some(10)
    );
    assert_eq!(
        harness
            .editor
            .session
            .course
            .slide("q2")
            .and_then(|s| s.question.as_ref())
            .map(|q| q.points),
        Some(20),
        "tabbing out of a mixed field must not overwrite q2"
    );
    assert_eq!(harness.editor.session.undo_len(), depth);

    // Click the mixed Points field, type a new number, then press Escape to cancel.
    let points_field = harness
        .find_text_containing(" pts")
        .expect("mixed points field");
    harness.click_at(points_field);
    harness.idle_frame();
    harness.press(egui::Key::A, egui::Modifiers::COMMAND);
    harness.type_text("99");
    harness.idle_frame();
    harness.press(egui::Key::Escape, egui::Modifiers::NONE);
    harness.idle_frame();
    assert_eq!(
        harness
            .editor
            .session
            .course
            .slide("q2")
            .and_then(|s| s.question.as_ref())
            .map(|q| q.points),
        Some(20),
        "pressing Escape must not commit a mixed field"
    );
    assert_eq!(harness.editor.session.undo_len(), depth);

    // Tabbing from mixed minutes to seconds must not clobber q2's time limit.
    let min_field = harness
        .find_text_containing(" min")
        .expect("mixed minutes field");
    harness.click_at(min_field);
    harness.idle_frame();
    harness.press(egui::Key::Tab, egui::Modifiers::NONE);
    harness.idle_frame();
    assert_eq!(
        harness
            .editor
            .session
            .course
            .slide("q2")
            .and_then(|s| s.question.as_ref())
            .and_then(|q| q.time_limit_s),
        Some(120),
        "tabbing out of mixed minutes must not overwrite q2's time limit"
    );
    assert_eq!(harness.editor.session.undo_len(), depth);

    // Explicitly typing the first slide's value (10) into the mixed Points field DOES apply to all.
    let points_field = harness
        .find_text_containing(" pts")
        .expect("mixed points field");
    let before_set = harness.editor.session.undo_len();
    harness.set_field(points_field, "10");
    harness.idle_frame();
    let q1_after = harness
        .editor
        .session
        .course
        .slide("q1")
        .and_then(|s| s.question.as_ref())
        .expect("q1");
    let q2_after = harness
        .editor
        .session
        .course
        .slide("q2")
        .and_then(|s| s.question.as_ref())
        .expect("q2");
    assert_eq!(
        q2_after.points, 10,
        "typing the first slide's value into a mixed field should apply it to every question"
    );
    assert_eq!(
        (q1_after.time_limit_s, q2_after.time_limit_s),
        (Some(90), Some(120)),
        "time limits must remain untouched (before_set={before_set}, undo_len={})",
        harness.editor.session.undo_len()
    );
    assert_eq!(harness.editor.session.undo_len(), depth + 1);
}

#[test]
fn draw_or_plain_primary_slide_still_shows_multi_question_panel() {
    let course_json = json!({
        "schema_version": 1,
        "id": "draw_multi",
        "title": "Draw multi",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "scene1", "title": "Scene 1", "slides": [
            { "id": "draw1", "title": "Draw", "objects": [], "draw": { "bank": "bank1", "count": 1 } },
            { "id": "plain1", "title": "Plain", "objects": [] },
            { "id": "q1", "title": "Q1", "objects": [], "question": {
                "kind": "multiple_choice", "prompt": "First?", "points": 10, "attempts": 1,
                "choices": [{ "id": "a", "text": "Yes", "correct": true }, { "id": "b", "text": "No" }]
            }},
            { "id": "q2", "title": "Q2", "objects": [], "question": {
                "kind": "multiple_choice", "prompt": "Second?", "points": 20, "attempts": 2,
                "choices": [{ "id": "a", "text": "Yes", "correct": true }, { "id": "b", "text": "No" }]
            }}
        ]}],
        "banks": [{ "id": "bank1", "title": "Bank 1", "slides": [
            { "id": "b1", "title": "B1", "objects": [], "question": {
                "kind": "multiple_choice", "prompt": "Bank?", "points": 10, "attempts": 1,
                "choices": [{ "id": "a", "text": "Yes", "correct": true }, { "id": "b", "text": "No" }]
            }}
        ]}]
    });
    let course = Course::from_json(&course_json.to_string()).expect("valid course");
    let mut harness = TestHarness::new(course);
    harness.editor.selection.slide = "draw1".into();
    harness.editor.selection.also_slides = vec!["q1".into(), "q2".into()];
    harness.show_question_panel();
    harness.idle_frame();
    assert!(
        crate::timeline::bottom_tab_unavailable(&harness.editor, crate::BottomTab::Question)
            .is_none(),
        "Question tab should be available when 2+ question slides are selected alongside a draw slide"
    );
    assert!(
        harness.find_text("2 questions selected").is_some(),
        "multi-question panel should show even when the primary slide is a draw slide"
    );

    // Selecting a plain primary slide + 2 question slides keeps the Question panel open.
    harness.editor.selection.slide = "plain1".into();
    harness.editor.selection.also_slides = vec!["q1".into(), "q2".into()];
    harness.idle_frame();
    harness.idle_frame();
    assert!(
        crate::dock::is_open(&harness.editor, crate::dock::Panel::Question),
        "follow_question must not hide Question panel when 2+ question slides are selected"
    );
    assert!(harness.find_text("2 questions selected").is_some());
}

#[test]
fn clicking_mixed_shuffle_turns_it_on_regardless_of_selection_order() {
    let mut course = many_questions_course();
    course
        .slide_mut("q1")
        .and_then(|s| s.question.as_mut())
        .expect("q1")
        .shuffle = true;
    course
        .slide_mut("q2")
        .and_then(|s| s.question.as_mut())
        .expect("q2")
        .shuffle = false;
    let mut harness = TestHarness::new(course);
    harness.editor.selection.slide = "q1".into();
    harness.editor.selection.also_slides = vec!["q2".into()];
    harness.show_question_panel();
    let shuffle = harness
        .scroll_right_panel_to("Shuffle")
        .expect("Shuffle checkbox");
    harness.click_at(shuffle);
    harness.idle_frame();
    let q1 = harness
        .editor
        .session
        .course
        .slide("q1")
        .and_then(|s| s.question.as_ref())
        .expect("q1");
    let q2 = harness
        .editor
        .session
        .course
        .slide("q2")
        .and_then(|s| s.question.as_ref())
        .expect("q2");
    assert!(
        q1.shuffle && q2.shuffle,
        "clicking an indeterminate Shuffle checkbox should turn Shuffle on for all"
    );
}

#[test]
fn narrow_multi_question_panel_wraps_mixed_rows_inside_panel_width() {
    use coursecraft_render::ThemeMode;
    use egui::{Context, RawInput, Rect, pos2, vec2};

    let mut course = many_questions_course();
    course
        .slide_mut("q1")
        .and_then(|s| s.question.as_mut())
        .expect("q1")
        .penalty = 1;
    course
        .slide_mut("q2")
        .and_then(|s| s.question.as_mut())
        .expect("q2")
        .penalty = 2;

    let ctx = Context::default();
    coursecraft_render::apply_style(&ctx, ThemeMode::Light);
    let mut editor = crate::Editor::new(course);
    editor.selection.slide = "q1".into();
    editor.selection.also_slides = vec!["q2".into()];

    let panel_width = 240.0_f32;
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(panel_width, 600.0));
    let mut last_mixed_max_x = 0.0_f32;
    for frame in 0..3 {
        let raw = RawInput {
            screen_rect: Some(screen),
            time: Some(f64::from(frame) / 60.0),
            ..Default::default()
        };
        let mut actions = Vec::new();
        let output = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                crate::question::show_question_tab(&mut editor, ui, &mut actions);
            });
        });
        last_mixed_max_x = 0.0;
        for clipped in &output.shapes {
            if let egui::Shape::Text(text) = &clipped.shape
                && text.galley.text() == "Mixed"
            {
                let max_x = text.pos.x + text.galley.size().x;
                last_mixed_max_x = last_mixed_max_x.max(max_x);
            }
        }
        output.drop_without_applying_deltas();
    }
    assert!(
        last_mixed_max_x > 0.0 && last_mixed_max_x <= panel_width,
        "Mixed label should stay inside the {panel_width}px panel, reached x={last_mixed_max_x}"
    );
}

#[test]
fn choice_buttons_sit_on_the_choice_s_row_in_narrow_and_wide_panels() {
    use coursecraft_render::ThemeMode;
    use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};

    const LONG_CHOICE: &str = "Stand up, stretch and look at something far away for a minute";

    fn course_with_long_choice() -> Course {
        let mut course = hello();
        let quiz = course
            .slide_mut("s-quiz")
            .and_then(|s| s.question.as_mut())
            .expect("s-quiz question");
        assert!(
            quiz.choices.len() >= 3,
            "hello course s-quiz should have at least 3 choices"
        );
        quiz.choices[0].text = LONG_CHOICE.to_owned();
        course
    }

    struct PanelRunner {
        ctx: Context,
        editor: crate::Editor,
        screen: Rect,
        time: f64,
    }

    impl PanelRunner {
        fn new(width: f32, height: f32) -> Self {
            let ctx = Context::default();
            ctx.enable_accesskit();
            coursecraft_render::apply_style(&ctx, ThemeMode::Light);
            let mut style = (*ctx.global_style()).clone();
            style.animation_time = 0.0;
            ctx.set_global_style(style);

            let mut editor = crate::Editor::new(course_with_long_choice());
            editor.selection.slide = "s-quiz".into();
            editor.selection.object = None;
            Self {
                ctx,
                editor,
                screen: Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height)),
                time: 0.0,
            }
        }

        fn frame(&mut self, events: Vec<Event>) -> Option<egui::accesskit::TreeUpdate> {
            let time = self.time;
            self.time += 1.0 / 60.0;
            let raw = RawInput {
                screen_rect: Some(self.screen),
                time: Some(time),
                events,
                ..Default::default()
            };
            let mut actions = Vec::new();
            let output = self.ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    crate::question::show_question_tab(&mut self.editor, ui, &mut actions);
                });
            });
            for (cmd, params) in actions {
                let _ = self.editor.run(cmd, params);
            }
            let update = output.platform_output.accesskit_update.clone();
            output.drop_without_applying_deltas();
            update
        }

        fn click(&mut self, pos: Pos2) {
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ]);
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ]);
            self.frame(Vec::new());
        }
    }

    fn choice_text_rect(update: &egui::accesskit::TreeUpdate, text: &str) -> Rect {
        use egui::accesskit::Role;
        update
            .nodes
            .iter()
            .find_map(|(_, node)| {
                let is_input = matches!(node.role(), Role::TextInput | Role::MultilineTextInput);
                if is_input && node.value() == Some(text) {
                    let b = node.bounds()?;
                    Some(Rect::from_min_max(
                        pos2(b.x0 as f32, b.y0 as f32),
                        pos2(b.x1 as f32, b.y1 as f32),
                    ))
                } else {
                    None
                }
            })
            .expect("choice text input node")
    }

    fn buttons_named(update: &egui::accesskit::TreeUpdate, name: &str) -> Vec<(Rect, bool)> {
        let mut out: Vec<(Rect, bool)> = crate::test_harness::extract_widget_nodes(Some(update))
            .into_iter()
            .filter(|n| n.role == egui::accesskit::Role::Button && n.label.as_deref() == Some(name))
            .map(|n| (n.bounds, n.disabled))
            .collect();
        out.sort_by(|a, b| a.0.min.y.total_cmp(&b.0.min.y));
        out
    }

    // 1. Narrow (320 pt, the right column) panel: the buttons stand after the choice's text
    // on its own row, inside the panel, and Move up / Move down / Remove choice are clickable.
    let mut narrow = PanelRunner::new(320.0, 900.0);
    narrow.frame(Vec::new());
    let update = narrow.frame(Vec::new()).expect("accesskit update");

    let text_rect = choice_text_rect(&update, LONG_CHOICE);
    assert!(
        text_rect.width() >= 140.0,
        "choice text field in 320 pt panel must be >= 140 pt wide, got {}",
        text_rect.width()
    );

    let ups = buttons_named(&update, "Move up");
    let downs = buttons_named(&update, "Move down");
    let removes = buttons_named(&update, "Remove choice");
    assert_eq!(ups.len(), 3, "Move up button for every choice");
    assert_eq!(downs.len(), 3, "Move down button for every choice");
    assert_eq!(removes.len(), 3, "Remove choice button for every choice");

    let (up0, up0_disabled) = ups[0];
    let (down0, down0_disabled) = downs[0];
    let (remove0, remove0_disabled) = removes[0];
    assert!(up0_disabled, "first choice Move up is disabled");
    assert!(!down0_disabled, "first choice Move down is enabled");
    assert!(!remove0_disabled, "Remove choice is enabled with 3 choices");

    for (label, rect) in [
        ("Move up", up0),
        ("Move down", down0),
        ("Remove choice", remove0),
    ] {
        assert!(
            rect.min.x >= text_rect.max.x - 1.0
                && rect.max.x <= 320.0
                && text_rect.y_range().contains(rect.center().y),
            "{label} should sit on the choice's row ({rect:?} vs {text_rect:?})"
        );
    }

    // Click Move down on choice 0 -> long choice moves to index 1.
    narrow.click(down0.center());
    let texts = |r: &PanelRunner| -> Vec<String> {
        r.editor
            .session
            .course
            .slide("s-quiz")
            .and_then(|s| s.question.as_ref())
            .map(|q| q.choices.iter().map(|c| c.text.clone()).collect())
            .unwrap_or_default()
    };
    assert_eq!(
        texts(&narrow)[1],
        LONG_CHOICE,
        "Move down swapped choice 0 to 1"
    );

    // Click Move up on choice 1 -> long choice moves back to index 0.
    let update = narrow
        .frame(Vec::new())
        .expect("accesskit update after move down");
    let (up1, up1_disabled) = buttons_named(&update, "Move up")[1];
    assert!(!up1_disabled, "second choice Move up is enabled");
    narrow.click(up1.center());
    assert_eq!(
        texts(&narrow)[0],
        LONG_CHOICE,
        "Move up swapped choice 1 back to 0"
    );

    // Click Remove choice on choice 0 -> choice count drops from 3 to 2.
    let update = narrow
        .frame(Vec::new())
        .expect("accesskit update after move up");
    let (rem0, rem0_disabled) = buttons_named(&update, "Remove choice")[0];
    assert!(!rem0_disabled);
    narrow.click(rem0.center());
    assert_eq!(texts(&narrow).len(), 2, "Remove choice deleted choice 0");

    // 2. Wide (900 pt) panel: single-row layout preserved exactly as before.
    let mut wide = PanelRunner::new(900.0, 400.0);
    wide.frame(Vec::new());
    let wide_update = wide.frame(Vec::new()).expect("wide accesskit update");

    let wide_text = choice_text_rect(&wide_update, LONG_CHOICE);
    let wide_up0 = buttons_named(&wide_update, "Move up")[0].0;
    let wide_down0 = buttons_named(&wide_update, "Move down")[0].0;
    let wide_rem0 = buttons_named(&wide_update, "Remove choice")[0].0;
    for (label, rect) in [
        ("Move up", wide_up0),
        ("Move down", wide_down0),
        ("Remove choice", wide_rem0),
    ] {
        assert!(
            rect.min.x >= wide_text.max.x - 1.0,
            "at 900 pt {label} should sit to the right of choice text ({rect:?} vs {wide_text:?})"
        );
        assert!(
            (rect.center().y - wide_text.center().y).abs() <= 8.0,
            "at 900 pt {label} should sit on the same row as choice text ({rect:?} vs {wide_text:?})"
        );
    }
}
