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
fn feedback_text_and_go_to_edit_the_layer_through_commands() {
    let mut h = harness("multiple_choice");
    open_form(&mut h);
    let correct = question(&h).correct_layer.expect("correct layer");
    let field = h.editor.ui.question_form.feedback_text_rects[0].center();
    let away = h.editor.ui.question_form.prompt_rect.unwrap().center();
    one_undo_step(&mut h, |h| h.set_multiline_field(field, "Well done", away));
    let text = |h: &TestHarness| -> String {
        let slide = h.editor.session.course.slide("slide1").unwrap();
        let layer = slide.layers.iter().find(|l| l.id == correct).unwrap();
        match &layer.objects[0].kind {
            coursecraft_course::ObjectKind::Text { text, .. } => text.clone(),
            _ => panic!("text object"),
        }
    };
    assert_eq!(text(&h), "Well done");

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
    assert_eq!(layer.triggers.len(), 1);
    assert_eq!(
        layer.triggers[0].action,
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
            .is_empty()
    );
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
