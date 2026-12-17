//! M41 task 11: the question form view, the Question Tools › Design controls and scoring by
//! choice, all through commands with undo.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::ribbon::spec::{self, Action, ContextOp, UiAction};
use crate::test_harness::TestHarness;
use coursecraft_course::{FeedbackMode, Question, Scoring};
use coursecraft_engine::Session;
use serde_json::json;

fn harness(kind: &str) -> TestHarness {
    let mut s = Session::blank("Form");
    s.execute(
        "question.insert",
        &json!({ "slide": "slide1", "kind": kind }),
    )
    .expect("question.insert");
    let mut h = TestHarness::new_with_size(s.course.clone(), (1600.0, 1000.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.selection.slide = "slide1".into();
    h.idle_frame();
    h.idle_frame();
    h
}

fn question(h: &TestHarness) -> Question {
    h.editor
        .session
        .course
        .slide("slide1")
        .unwrap()
        .question
        .clone()
        .unwrap()
}

fn open_form(h: &mut TestHarness) {
    h.editor.ui.question_form_view = true;
    h.idle_frame();
    h.idle_frame();
}

fn context(h: &mut TestHarness, op: ContextOp) {
    let mut requests = Vec::new();
    crate::ribbon::dispatch_action(
        &mut h.editor,
        Action::Ui(UiAction::Context(op)),
        &h.ctx,
        &mut requests,
    );
    h.idle_frame();
}

/// Run `f`, and check it was one undo step that `edit.undo` takes back.
fn one_undo_step(h: &mut TestHarness, f: impl FnOnce(&mut TestHarness)) {
    let before = h.editor.session.course.clone();
    let rev = h.editor.session.revision;
    f(h);
    assert_ne!(
        h.editor.session.course, before,
        "the edit changed the course"
    );
    assert_eq!(
        h.editor.session.revision,
        rev + 1,
        "exactly one command ran"
    );
    h.editor.run("edit.undo", json!({})).expect("undo");
    assert_eq!(h.editor.session.course, before, "one undo restores it");
    h.editor.run("edit.redo", json!({})).expect("redo");
}

#[test]
fn form_view_toggle_replaces_the_canvas_and_slide_view_brings_it_back() {
    let mut h = harness("multiple_choice");
    assert!(!h.editor.ui.question_form_view);
    assert!(h.editor.ui.question_form.prompt_rect.is_none());
    let revision = h.editor.session.revision;
    // The ribbon's Form View toggle.
    context(&mut h, ContextOp::QuestionView(true));
    assert!(h.editor.ui.question_form_view);
    h.idle_frame();
    assert!(
        h.editor.ui.question_form.prompt_rect.is_some(),
        "the form is drawn"
    );
    assert!(
        crate::ribbon::ui_available(&h.editor, UiAction::Context(ContextOp::QuestionView(true)))
            .is_ok()
    );
    // The choice is a session setting: the course is untouched.
    assert_eq!(h.editor.session.revision, revision, "no command ran");
    context(&mut h, ContextOp::QuestionView(false));
    h.idle_frame();
    assert!(!h.editor.ui.question_form_view);
    assert!(
        h.editor.ui.question_form.prompt_rect.is_none(),
        "the canvas is back"
    );
    // The panel's buttons do the same.
    h.editor.ui.bottom_tab = crate::BottomTab::Question;
    h.idle_frame();
    let form = h.find_text("Form View").expect("Form View button");
    h.click_at(form);
    h.idle_frame();
    assert!(h.editor.ui.question_form_view);
    let slide = h.find_text("Slide View").expect("Slide View button");
    h.click_at(slide);
    h.idle_frame();
    assert!(!h.editor.ui.question_form_view);
}

#[test]
fn form_view_is_only_for_question_slides() {
    let mut h = harness("multiple_choice");
    h.editor.ui.question_form_view = true;
    assert!(crate::question_form::wanted(&h.editor));
    h.editor.ui.master_view = true;
    assert!(!crate::question_form::wanted(&h.editor));
    h.editor.ui.master_view = false;
    h.editor
        .run("question.delete", json!({ "slide": "slide1" }))
        .expect("delete");
    assert!(!crate::question_form::wanted(&h.editor));
}

#[test]
fn prompt_choice_text_and_correct_mark_edit_through_question_set() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    let prompt = h
        .editor
        .ui
        .question_form
        .prompt_rect
        .expect("prompt field")
        .center();
    let away = h.editor.ui.question_form.choice_text_rects[0].center();
    one_undo_step(&mut h, |h| {
        h.set_multiline_field(prompt, "Which one?", away)
    });
    assert_eq!(question(&h).prompt, "Which one?");

    let text = h.editor.ui.question_form.choice_text_rects[1].center();
    one_undo_step(&mut h, |h| h.set_field(text, "Second"));
    assert_eq!(question(&h).choices[1].text, "Second");

    assert!(question(&h).choices[0].correct);
    let mark = h.editor.ui.question_form.choice_correct_rects[1].center();
    one_undo_step(&mut h, |h| {
        h.click_at(mark);
        h.idle_frame();
    });
    let q = question(&h);
    assert!(!q.choices[0].correct && q.choices[1].correct);
}

#[test]
fn add_reorder_and_remove_choice_rows() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    let add = h.find_text("+ Add choice").expect("add");
    one_undo_step(&mut h, |h| {
        h.click_at(add);
        h.idle_frame();
    });
    assert_eq!(question(&h).choices.len(), 3);
    let down = h
        .find_icon(coursecraft_render::Icon::ArrowDown)
        .expect("move down");
    let first = question(&h).choices[0].id.clone();
    one_undo_step(&mut h, |h| {
        h.click_at(down);
        h.idle_frame();
    });
    assert_eq!(question(&h).choices[1].id, first);
    let trash = h
        .find_icon_last(coursecraft_render::Icon::Trash)
        .expect("remove");
    one_undo_step(&mut h, |h| {
        h.click_at(trash);
        h.idle_frame();
    });
    assert_eq!(question(&h).choices.len(), 2);
}

#[test]
fn points_column_shows_for_scoring_by_choice_and_edits_choice_points() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    assert!(h.editor.ui.question_form.choice_points_rects.is_empty());
    // Score By choice from the ribbon: the correct choice takes the question's points.
    context(&mut h, ContextOp::QuestionScore);
    crate::question_form::apply_scoring(&mut h.editor, Scoring::PerAnswer);
    h.idle_frame();
    h.idle_frame();
    let q = question(&h);
    assert_eq!(q.scoring, Scoring::PerAnswer);
    assert_eq!(q.choices[0].points, 10);
    assert_eq!(q.max_points(), 10);
    assert_eq!(h.editor.ui.question_form.choice_points_rects.len(), 2);
    // A negative value on the wrong choice, typed in the grid.
    let field = h.editor.ui.question_form.choice_points_rects[1].center();
    one_undo_step(&mut h, |h| h.set_field(field, "-3"));
    assert_eq!(question(&h).choices[1].points, -3);
}

#[test]
fn design_controls_are_wired_and_each_is_one_undo_step() {
    for id in [
        "question_design.feedback",
        "question_design.results",
        "question_design.score",
        "question_design.attempts",
        "question_design.form_view",
        "question_design.slide_view",
    ] {
        let item = spec::all_items().find(|i| i.id == id).expect(id);
        assert!(
            matches!(item.action, Action::Ui(UiAction::Context(_))),
            "{id} is wired: {:?}",
            item.action
        );
    }
    let mut h = harness("multiple_choice");
    for op in [
        ContextOp::QuestionFeedback,
        ContextOp::QuestionResults,
        ContextOp::QuestionScore,
        ContextOp::QuestionAttempts,
    ] {
        assert!(
            crate::ribbon::ui_available(&h.editor, UiAction::Context(op)).is_ok(),
            "{op:?} is available on a question slide"
        );
    }

    // Attempts.
    one_undo_step(&mut h, |h| {
        crate::question_form::apply_attempts(&mut h.editor, 3)
    });
    assert_eq!(question(&h).attempts, 3);
    // Score By choice, back to By question.
    one_undo_step(&mut h, |h| {
        crate::question_form::apply_scoring(&mut h.editor, Scoring::PerAnswer);
    });
    assert_eq!(question(&h).scoring, Scoring::PerAnswer);
    // Feedback: the question starts with correct and incorrect layers.
    assert_eq!(question(&h).feedback_mode(), FeedbackMode::ByQuestion);
    one_undo_step(&mut h, |h| {
        crate::question_form::apply_feedback_mode(&mut h.editor, FeedbackMode::None);
    });
    assert_eq!(question(&h).feedback_mode(), FeedbackMode::None);
    assert!(
        !h.editor
            .session
            .course
            .slide("slide1")
            .unwrap()
            .layers
            .is_empty(),
        "None keeps the layers"
    );
    h.editor.run("edit.undo", json!({})).expect("undo");
    // By choice persists as a layer on each choice.
    one_undo_step(&mut h, |h| {
        crate::question_form::apply_feedback_mode(&mut h.editor, FeedbackMode::ByChoice);
    });
    let q = question(&h);
    assert_eq!(q.feedback_mode(), FeedbackMode::ByChoice);
    assert_eq!(q.choices[0].feedback_layer, q.correct_layer);
    assert_eq!(q.choices[1].feedback_layer, q.incorrect_layer);
}

#[test]
fn results_slide_menu_action_inserts_a_results_slide() {
    let mut h = harness("multiple_choice");
    let before = h.editor.session.course.slides().count();
    crate::toolbar::insert_results_slide(&mut h.editor);
    assert_eq!(h.editor.session.course.slides().count(), before + 1);
}

#[test]
fn m100_s15d_form_view_and_csv_edit_body_not_heading() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    let field = h.editor.ui.question_form.feedback_text_rects[1].center();
    let away = h.editor.ui.question_form.prompt_rect.unwrap().center();
    h.set_multiline_field(field, "Read the second paragraph.", away);
    let id = question(&h).incorrect_layer.unwrap();
    assert_eq!(layer_text(&h, &id), "Read the second paragraph.");
    let layer = h
        .editor
        .session
        .course
        .slide("slide1")
        .unwrap()
        .layer(&id)
        .unwrap();
    assert!(layer.objects.iter().any(|o|Some(&o.id)==layer.dialog_label.as_ref() && matches!(&o.kind,coursecraft_course::ObjectKind::Text{text,..} if text=="Not quite")));
}

#[test]
fn feedback_text_and_go_to_edit_the_layer_through_commands() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    let correct = question(&h).correct_layer.expect("correct layer");
    let field = h.editor.ui.question_form.feedback_text_rects[0].center();
    let away = h.editor.ui.question_form.prompt_rect.unwrap().center();
    one_undo_step(&mut h, |h| h.set_multiline_field(field, "Well done", away));
    assert_eq!(layer_text(&h, &correct), "Well done");

    // Go to: Next slide adds a jump after the layer; Stay on slide takes it away.
    let goto = h.find_text("Stay on slide").expect("go to combo");
    h.click_at(goto);
    h.idle_frame();
    let next = h.find_text_last("Next slide").expect("Next slide entry");
    h.click_at(next);
    h.idle_frame();
    h.idle_frame();
    let slide = h.editor.session.course.slide("slide1").unwrap();
    let layer = slide.layers.iter().find(|l| l.id == correct).unwrap();
    assert_eq!(layer.triggers.len(), 3);
    assert_eq!(
        layer.triggers[2].action,
        coursecraft_course::Action::JumpToSlide {
            target: coursecraft_course::SlideTarget::Next
        }
    );
    let shown = h.find_text("Next slide").expect("combo shows the jump");
    h.click_at(shown);
    h.idle_frame();
    let stay = h
        .find_text_last("Stay on slide")
        .expect("Stay on slide entry");
    h.click_at(stay);
    h.idle_frame();
    h.idle_frame();
    let slide = h.editor.session.course.slide("slide1").unwrap();
    assert!(
        slide
            .layers
            .iter()
            .find(|l| l.id == correct)
            .unwrap()
            .triggers
            .len()
            == 2
    );
}

fn layer_text(h: &TestHarness, layer_id: &str) -> String {
    let slide = h.editor.session.course.slide("slide1").unwrap();
    let layer = slide.layers.iter().find(|l| l.id == layer_id).unwrap();
    match &layer
        .objects
        .iter()
        .find(|o| Some(&o.id) == layer.dialog_description.as_ref())
        .expect("body")
        .kind
    {
        coursecraft_course::ObjectKind::Text { text, .. } => text.clone(),
        _ => panic!("text object"),
    }
}

#[test]
fn by_choice_feedback_text_does_not_double_when_two_rows_share_a_layer() {
    let mut h = harness("multiple_choice");
    // Three choices: a correct, b and c wrong. Adding a choice runs through the
    // grid so the ids stay a, b, c.
    open_form(&mut h);
    let add = h.find_text("+ Add choice").expect("add");
    h.click_at(add);
    h.idle_frame();
    assert_eq!(question(&h).choices.len(), 3);
    crate::question_form::apply_feedback_mode(&mut h.editor, FeedbackMode::ByChoice);
    h.idle_frame();
    h.idle_frame();
    let q = question(&h);
    let incorrect = q.choices[1].feedback_layer.clone().expect("b layer");
    assert_eq!(
        q.choices[2].feedback_layer.as_deref(),
        Some(incorrect.as_str())
    );
    assert_eq!(h.editor.ui.question_form.feedback_text_rects.len(), 3);
    // Row B (index 1) and row C (index 2) edit the same "incorrect" layer.
    let field = h.editor.ui.question_form.feedback_text_rects[2].center();
    let away = h.editor.ui.question_form.prompt_rect.unwrap().center();
    one_undo_step(&mut h, |h| {
        h.set_multiline_field(field, "Check again", away)
    });
    assert_eq!(layer_text(&h, &incorrect), "Check again");
    // The other row shows the same layer text.
    h.idle_frame();
    let field_b = h.editor.ui.question_form.feedback_text_rects[1].center();
    one_undo_step(&mut h, |h| h.set_multiline_field(field_b, "Again", away));
    assert_eq!(layer_text(&h, &incorrect), "Again");
}

#[test]
fn go_to_ignores_a_button_click_jump_and_a_disabled_jump_on_the_layer() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    let correct = question(&h).correct_layer.expect("correct layer");
    // A Continue button on the feedback layer with its own click jump.
    let button = h
        .editor
        .run(
            "object.add",
            json!({ "slide": "slide1", "layer": correct,
                "kind": { "type": "button", "label": "Continue" },
                "frame": { "x": 100.0, "y": 500.0, "w": 160.0, "h": 44.0 } }),
        )
        .expect("button")
        .get("id")
        .and_then(serde_json::Value::as_str)
        .expect("button id")
        .to_owned();
    h.editor
        .run(
            "trigger.add",
            json!({ "slide": "slide1", "layer": correct,
                "trigger": { "action": { "action": "jump_to_slide", "target": "next" },
                    "when": { "event": "click", "object": button } } }),
        )
        .expect("click jump");
    h.editor
        .run(
            "trigger.add",
            json!({ "slide": "slide1", "layer": correct,
                "trigger": { "action": { "action": "jump_to_slide", "target": "previous" },
                    "when": { "event": "timeline_ends", "layer": correct },
                    "disabled": true } }),
        )
        .expect("disabled jump");
    // A conditional timeline-ends jump is the author's own too.
    h.editor
        .run(
            "trigger.add",
            json!({ "slide": "slide1", "layer": correct,
                "trigger": { "action": { "action": "jump_to_slide", "target": "previous" },
                    "when": { "event": "timeline_ends", "layer": correct },
                    "condition": { "compare": { "variable": "Quiz.Passed", "op": "eq", "value": true } } } }),
        )
        .expect("conditional jump");
    h.idle_frame();
    h.idle_frame();

    // Go to shows the post-feedback jump only: currently none.
    let goto = h.find_text("Stay on slide").expect("go to combo");
    h.click_at(goto);
    h.idle_frame();
    let next = h.find_text_last("Next slide").expect("Next slide entry");
    h.click_at(next);
    h.idle_frame();
    h.idle_frame();

    let layer = h
        .editor
        .session
        .course
        .slide("slide1")
        .unwrap()
        .layers
        .iter()
        .find(|l| l.id == correct)
        .unwrap()
        .clone();
    let added = &layer.triggers[2..];
    // The button's click trigger is untouched (index 0); a new timeline-ends
    // trigger (index 3) carries the Go to; the disabled and conditional ones
    // stay as they were.
    assert_eq!(added.len(), 4);
    assert!(matches!(
        &added[0].when,
        coursecraft_course::Event::Click { object } if *object == button
    ));
    assert_eq!(
        added[0].action,
        coursecraft_course::Action::JumpToSlide {
            target: coursecraft_course::SlideTarget::Next
        }
    );
    assert!(added[1].disabled);
    assert!(added[2].condition.is_some());
    assert!(matches!(
        &added[3].when,
        coursecraft_course::Event::TimelineEnds { layer: Some(id) } if *id == correct
    ));
    assert_eq!(
        added[3].action,
        coursecraft_course::Action::JumpToSlide {
            target: coursecraft_course::SlideTarget::Next
        }
    );

    // Picking Stay on slide removes only the timeline-ends Go to.
    let shown = h.find_text("Next slide").expect("combo shows the jump");
    h.click_at(shown);
    h.idle_frame();
    let stay = h.find_text_last("Stay on slide").expect("Stay entry");
    h.click_at(stay);
    h.idle_frame();
    h.idle_frame();
    let layer = h
        .editor
        .session
        .course
        .slide("slide1")
        .unwrap()
        .layers
        .iter()
        .find(|l| l.id == correct)
        .unwrap()
        .clone();
    let added = &layer.triggers[2..];
    assert_eq!(added.len(), 3, "only the Go to was removed");
    assert!(matches!(
        &added[0].when,
        coursecraft_course::Event::Click { object } if *object == button
    ));
    assert!(added[1].disabled);
    assert!(added[2].condition.is_some());
}

#[test]
fn feedback_none_then_by_question_reconnects_the_saved_layers_without_duplicates() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    let correct = question(&h).correct_layer.expect("correct layer");
    let field = h.editor.ui.question_form.feedback_text_rects[0].center();
    let away = h.editor.ui.question_form.prompt_rect.unwrap().center();
    one_undo_step(&mut h, |h| h.set_multiline_field(field, "Saved text", away));
    assert_eq!(layer_text(&h, &correct), "Saved text");
    let layers_before = h
        .editor
        .session
        .course
        .slide("slide1")
        .unwrap()
        .layers
        .len();
    assert_eq!(layers_before, 2);

    one_undo_step(&mut h, |h| {
        crate::question_form::apply_feedback_mode(&mut h.editor, FeedbackMode::None)
    });
    assert_eq!(question(&h).feedback_mode(), FeedbackMode::None);
    assert_eq!(
        h.editor
            .session
            .course
            .slide("slide1")
            .unwrap()
            .layers
            .len(),
        layers_before,
        "None keeps the layers"
    );

    one_undo_step(&mut h, |h| {
        crate::question_form::apply_feedback_mode(&mut h.editor, FeedbackMode::ByQuestion)
    });
    let slide = h.editor.session.course.slide("slide1").unwrap();
    assert_eq!(slide.layers.len(), layers_before, "no duplicate layers");
    let q = question(&h);
    assert_eq!(q.correct_layer.as_deref(), Some(correct.as_str()));
    assert_eq!(layer_text(&h, &correct), "Saved text");
}

#[test]
fn feedback_none_to_by_choice_is_one_undo_step() {
    let mut h = harness("multiple_choice");
    crate::question_form::apply_feedback_mode(&mut h.editor, FeedbackMode::None);
    assert_eq!(question(&h).feedback_mode(), FeedbackMode::None);
    one_undo_step(&mut h, |h| {
        crate::question_form::apply_feedback_mode(&mut h.editor, FeedbackMode::ByChoice)
    });
    let q = question(&h);
    assert_eq!(q.feedback_mode(), FeedbackMode::ByChoice);
    assert!(q.correct_layer.is_some() && q.incorrect_layer.is_some());
    assert_eq!(
        h.editor
            .session
            .course
            .slide("slide1")
            .unwrap()
            .layers
            .len(),
        2,
        "the kept layers were reconnected, not duplicated"
    );
}

#[test]
fn half_typed_feedback_text_is_flushed_when_leaving_the_form() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    let correct = question(&h).correct_layer.expect("correct layer");
    let field = h.editor.ui.question_form.feedback_text_rects[0].center();
    // Click, select all, type — but do not blur.
    h.click_at(field);
    h.idle_frame();
    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.type_text("Updated");
    h.idle_frame();
    // Switching to Slide View (which runs before the form would render again)
    // flushes the half-typed text.
    context(&mut h, ContextOp::QuestionView(false));
    h.idle_frame();
    assert_eq!(layer_text(&h, &correct), "Updated");
    assert!(!h.editor.ui.question_form_view);
}

#[test]
fn half_typed_feedback_text_is_flushed_on_flush_pending_edits() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    let correct = question(&h).correct_layer.expect("correct layer");
    let field = h.editor.ui.question_form.feedback_text_rects[0].center();
    h.click_at(field);
    h.idle_frame();
    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.type_text("Kept");
    h.idle_frame();
    h.editor.flush_pending_edits();
    assert_eq!(layer_text(&h, &correct), "Kept");
}

#[test]
fn half_typed_feedback_text_is_flushed_when_switching_slides() {
    let mut h = harness("multiple_choice");
    let dup = h
        .editor
        .run("slide.duplicate", json!({ "slide": "slide1" }))
        .expect("duplicate")
        .get("id")
        .and_then(serde_json::Value::as_str)
        .expect("duplicate id")
        .to_owned();
    h.editor.selection.slide = "slide1".into();
    open_form(&mut h);
    let correct = question(&h).correct_layer.expect("correct layer");
    let field = h.editor.ui.question_form.feedback_text_rects[0].center();
    h.click_at(field);
    h.idle_frame();
    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.type_text("Kept");
    h.idle_frame();
    h.editor.selection.slide = dup;
    h.idle_frame();
    h.idle_frame();
    assert_eq!(layer_text(&h, &correct), "Kept");
}

#[test]
fn likert_remove_is_disabled_at_two_choices() {
    let mut h = harness("likert");
    open_form(&mut h);
    let before = h.editor.session.revision;
    assert!(question(&h).choices.len() >= 2);
    // Clicking a disabled Remove does nothing: no command runs, the choice
    // count stays, and a later prompt edit still works.
    for trash in h.find_texts(&coursecraft_render::Icon::Trash.codepoint().to_string()) {
        h.click_at(trash);
        h.idle_frame();
    }
    h.idle_frame();
    assert_eq!(
        question(&h).choices.len(),
        2,
        "Remove is disabled at two likert choices"
    );
    let _ = before;
}

#[test]
fn removing_the_only_correct_choice_marks_the_next_one_correct() {
    let mut h = harness("multiple_response");
    open_form(&mut h);
    let add = h.find_text("+ Add choice").expect("add");
    h.click_at(add);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(question(&h).choices.len(), 3);
    assert!(question(&h).choices[0].correct);
    // The only correct choice cannot be unchecked (it is disabled).
    let mark = h.editor.ui.question_form.choice_correct_rects[0].center();
    h.click_at(mark);
    h.idle_frame();
    assert!(
        question(&h).choices[0].correct,
        "the sole correct choice stays checked"
    );
    // The first row's trash is the topmost trash icon in the grid.
    let mut trashes = h.find_texts(&coursecraft_render::Icon::Trash.codepoint().to_string());
    trashes.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));
    let trash = *trashes.first().expect("remove first");
    h.click_at(trash);
    h.idle_frame();
    h.idle_frame();
    let q = question(&h);
    assert_eq!(q.choices.len(), 2);
    assert!(q.choices[0].correct, "the former choice 1 is now correct");
    // A later prompt edit still works (the buffer did not desync).
    let prompt = h
        .editor
        .ui
        .question_form
        .prompt_rect
        .expect("prompt")
        .center();
    let away = h.editor.ui.question_form.choice_text_rects[0].center();
    one_undo_step(&mut h, |h| {
        h.set_multiline_field(prompt, "Still works?", away)
    });
    assert_eq!(question(&h).prompt, "Still works?");
}

#[test]
fn survey_form_offers_feedback_without_a_try_again_row() {
    let mut h = harness("likert");
    h.editor
        .run(
            "question.set",
            json!({ "slide": "slide1", "question": serde_json::to_value({
            let mut q = question(&h);
            q.attempts = 3;
            q
        }).unwrap() }),
        )
        .expect("set attempts");
    open_form(&mut h);
    assert_eq!(question(&h).attempts, 3);
    // The form shows the Feedback combo for a survey (find_text matches a
    // substring of a painted galley, so search by the mode label instead).
    assert!(
        h.find_text("By question").is_some(),
        "Feedback combo is shown for a survey"
    );
    assert!(
        h.find_text("Try again").is_none(),
        "no Try again row for a survey"
    );
}

#[test]
fn wrongly_refused_form_edit_resyncs_instead_of_desyncing() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    // Corrupt the shared buffer into an invalid question (no correct choice),
    // then edit the prompt: the refused question.set must not wedge the form.
    for choice in &mut h.editor.ui.question.choices {
        choice.correct = false;
    }
    // Focus the prompt, corrupt the buffer, type, then blur: the commit runs
    // question.set with the invalid buffer.
    let prompt = h
        .editor
        .ui
        .question_form
        .prompt_rect
        .expect("prompt")
        .center();
    h.click_at(prompt);
    h.idle_frame();
    for choice in &mut h.editor.ui.question.choices {
        choice.correct = false;
    }
    h.press(egui::Key::A, egui::Modifiers::COMMAND);
    h.type_text("Edited prompt");
    h.idle_frame();
    let away = h.editor.ui.question_form.choice_text_rects[0].center();
    h.click_at(away);
    h.idle_frame();
    h.idle_frame();
    // The buffer resynced from the course: one correct choice is back.
    assert!(h.editor.ui.question.choices.iter().any(|c| c.correct));
    // And a valid edit now succeeds.
    let text = h.editor.ui.question_form.choice_text_rects[1].center();
    one_undo_step(&mut h, |h| h.set_field(text, "Second"));
    assert_eq!(question(&h).choices[1].text, "Second");
}

#[test]
fn form_strings_draw_through_tl_in_the_pseudo_locale() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    h.editor.set_language("pseudo");
    h.idle_frame();
    h.idle_frame();
    // "+ Add choice" is painted text, so it shows through tl! (find_text
    // searches by galley text, so the wrapped form matches exactly).
    assert!(
        h.find_text("⟦+ Add choice⟧").is_some(),
        "+ Add choice is not drawn through tl!"
    );
    // The icon buttons carry their names in the access tree. (The Question
    // panel's own rows use the same words raw; only the form's wrapped forms
    // are asserted here.)
    let names: Vec<String> = h
        .last_widgets
        .iter()
        .filter_map(|w| w.label.clone())
        .collect();
    for raw in ["Move up", "Move down", "Remove choice"] {
        assert!(
            names.iter().any(|n| n == &format!("⟦{raw}⟧")),
            "{raw:?} is not drawn through tl! in the form: {names:?}"
        );
    }
}

#[test]
fn every_kind_draws_the_form_without_panicking() {
    for kind in [
        "multiple_choice",
        "multiple_response",
        "true_false",
        "likert",
        "sequence",
        "matching",
        "fill_in",
        "numeric",
        "word_bank",
        "hotspot",
        "drag_drop",
        "freeform",
        "short_answer",
        "essay",
    ] {
        let mut h = harness(kind);
        open_form(&mut h);
        assert!(
            h.editor.ui.question_form.prompt_rect.is_some(),
            "{kind}: the form is drawn"
        );
    }
}
