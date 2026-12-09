//! M41 task 9: course-wide feedback layouts. Generation from a layout, reset, apply with undo,
//! hostile input, and the layouts never reaching a published course.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use coursecraft_course::{Course, FEEDBACK_LAYOUTS_ID, FeedbackKind, ObjectKind};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn with_question() -> Session {
    let mut s = Session::blank("Feedback");
    ok(
        &mut s,
        "question.insert",
        json!({ "slide": "slide1", "kind": "multiple_choice" }),
    );
    s
}

fn text_of(layer: &coursecraft_course::Layer) -> String {
    layer
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// Make the layouts and change the Correct layout's text to `text`.
fn customise_correct(s: &mut Session, text: &str) {
    ok(s, "feedback_layouts.init", json!({}));
    let object = s
        .course
        .feedback_layout(FeedbackKind::Correct)
        .and_then(|l| l.objects.first())
        .map(|o| o.id.clone())
        .expect("a correct layout object");
    ok(
        s,
        "text.set",
        json!({ "slide": FEEDBACK_LAYOUTS_ID, "layer": "correct", "object": object, "text": text }),
    );
}

#[test]
fn no_layouts_is_omitted_from_json() {
    let s = Session::blank("Plain");
    let json = s.course.to_json().unwrap();
    assert!(!json.contains("feedback_layouts"));
}

#[test]
fn init_makes_three_default_layers_and_is_undoable() {
    let mut s = Session::blank("Init");
    let r = ok(&mut s, "feedback_layouts.init", json!({}));
    assert_eq!(r["created"], json!(true));
    let layouts = s.course.feedback_layouts.clone().expect("layouts");
    assert_eq!(layouts.id, FEEDBACK_LAYOUTS_ID);
    let ids: Vec<&str> = layouts.layers.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, ["correct", "incorrect", "try_again"]);
    assert!(s.course.first_error().is_none());
    // A second init changes nothing and adds no undo step.
    let r = ok(&mut s, "feedback_layouts.init", json!({}));
    assert_eq!(r["created"], json!(false));
    ok(&mut s, "edit.undo", json!({}));
    assert!(s.course.feedback_layouts.is_none());
    ok(&mut s, "edit.redo", json!({}));
    assert!(s.course.feedback_layouts.is_some());
}

#[test]
fn layouts_never_change_the_course_list_or_validation() {
    let mut s = Session::blank("Hidden");
    let slides_before: Vec<String> = s.course.slides().map(|x| x.id.clone()).collect();
    let warnings_before = s.course.validate().len();
    ok(&mut s, "feedback_layouts.init", json!({}));
    let slides_after: Vec<String> = s.course.slides().map(|x| x.id.clone()).collect();
    assert_eq!(slides_before, slides_after);
    assert!(s.course.play_slide(FEEDBACK_LAYOUTS_ID).is_none());
    assert!(s.course.masters.is_empty());
    assert_eq!(s.course.validate().len(), warnings_before);
}

#[test]
fn generation_without_layouts_is_the_built_in_default() {
    let s = with_question();
    let slide = s.course.slide("slide1").unwrap();
    let correct = slide.layers.iter().find(|l| l.name == "Correct").unwrap();
    assert_eq!(text_of(correct), "Correct!");
    assert_eq!(correct.id, "Correct1");
}

#[test]
fn new_questions_copy_the_layout_with_fresh_ids() {
    let mut s = Session::blank("Gen");
    customise_correct(&mut s, "Well done!");
    ok(
        &mut s,
        "question.insert",
        json!({ "slide": "slide1", "kind": "multiple_choice" }),
    );
    let slide = s.course.slide("slide1").unwrap();
    let correct = slide.layers.iter().find(|l| l.name == "Correct").unwrap();
    assert_eq!(text_of(correct), "Well done!");
    // Ids are unique on the slide and not the layout's ids.
    let mut ids: Vec<&str> = slide.local_ids().collect();
    let total = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), total);
    // The question points at the generated layer.
    let q = slide.question.as_ref().unwrap();
    assert_eq!(q.correct_layer.as_deref(), Some(correct.id.as_str()));
    // The other kind keeps the default design.
    let incorrect = slide.layers.iter().find(|l| l.name == "Incorrect").unwrap();
    assert_eq!(text_of(incorrect), "Not quite.");
    assert!(s.course.first_error().is_none());
}

#[test]
fn try_again_layer_repoints_its_trigger_to_the_copied_button() {
    let mut s = with_question();
    ok(&mut s, "feedback_layouts.init", json!({}));
    ok(
        &mut s,
        "question.add_try_again_layer",
        json!({ "slide": "slide1" }),
    );
    let slide = s.course.slide("slide1").unwrap();
    let layer = slide.layers.iter().find(|l| l.name == "Try Again").unwrap();
    assert_eq!(layer.triggers.len(), 1);
    let button = layer
        .objects
        .iter()
        .find(|o| matches!(o.kind, ObjectKind::Button { .. }))
        .expect("button");
    let json = serde_json::to_string(&layer.triggers).unwrap();
    assert!(
        json.contains(&button.id),
        "trigger names {}: {json}",
        button.id
    );
    assert!(!json.contains("try_again_button1\"") || button.id == "try_again_button1");
    assert!(s.course.first_error().is_none());
}

#[test]
fn editing_or_deleting_a_layout_leaves_existing_slides_alone() {
    let mut s = with_question();
    let before = s.course.slide("slide1").cloned().unwrap();
    customise_correct(&mut s, "Changed");
    ok(
        &mut s,
        "layer.delete",
        json!({ "slide": FEEDBACK_LAYOUTS_ID, "layer": "incorrect" }),
    );
    assert_eq!(s.course.slide("slide1").cloned().unwrap(), before);
    // A missing kind falls back to the built-in default.
    ok(
        &mut s,
        "question.add_feedback_layers",
        json!({ "slide": "slide1" }),
    );
    let slide = s.course.slide("slide1").unwrap();
    let inc = slide
        .layers
        .iter()
        .rev()
        .find(|l| l.name == "Incorrect")
        .unwrap();
    assert_eq!(text_of(inc), "Not quite.");
}

#[test]
fn reset_restores_one_kind_and_recreates_a_deleted_one() {
    let mut s = Session::blank("Reset");
    customise_correct(&mut s, "Custom");
    ok(
        &mut s,
        "feedback_layouts.reset",
        json!({ "kind": "correct" }),
    );
    assert_eq!(
        text_of(s.course.feedback_layout(FeedbackKind::Correct).unwrap()),
        "Correct!"
    );
    ok(
        &mut s,
        "layer.delete",
        json!({ "slide": FEEDBACK_LAYOUTS_ID, "layer": "incorrect" }),
    );
    ok(
        &mut s,
        "feedback_layouts.reset",
        json!({ "kind": "incorrect" }),
    );
    let ids: Vec<&str> = s
        .course
        .feedback_layouts
        .as_ref()
        .unwrap()
        .layers
        .iter()
        .map(|l| l.id.as_str())
        .collect();
    assert_eq!(ids, ["correct", "incorrect", "try_again"]);
    // Reset with nothing to reset is not an undo step.
    let depth = s.undo_len();
    ok(
        &mut s,
        "feedback_layouts.reset",
        json!({ "kind": "correct" }),
    );
    assert_eq!(s.undo_len(), depth);
}

#[test]
fn apply_replaces_every_questions_layer_in_one_undo_step() {
    let mut s = with_question();
    ok(&mut s, "slide.add", json!({ "scene": "scene1" }));
    ok(&mut s, "bank.create", json!({ "title": "Bank" }));
    let bank = s.course.banks[0].id.clone();
    ok(&mut s, "bank.add_question", json!({ "bank": bank }));
    let new_slide = s.course.slides().nth(1).unwrap().id.clone();
    ok(&mut s, "question.insert", json!({ "slide": new_slide }));
    customise_correct(&mut s, "Applied");
    let before = s.course.clone();
    let depth = s.undo_len();
    let r = ok(
        &mut s,
        "feedback_layouts.apply",
        json!({ "kind": "correct" }),
    );
    assert_eq!(r["changed"], json!(3), "two slides and a bank slide");
    assert_eq!(s.undo_len(), depth + 1);
    for slide in s.course.slides().chain(s.course.banks[0].slides.iter()) {
        let q = slide.question.as_ref().unwrap();
        let layer = slide
            .layers
            .iter()
            .find(|l| Some(l.id.as_str()) == q.correct_layer.as_deref())
            .unwrap();
        assert_eq!(text_of(layer), "Applied");
        assert_eq!(layer.name, "Correct");
    }
    assert!(s.course.first_error().is_none());
    // Incorrect layers are untouched.
    let q1 = s.course.slide("slide1").unwrap();
    assert_eq!(
        q1.layers.iter().find(|l| l.name == "Incorrect"),
        before
            .slide("slide1")
            .unwrap()
            .layers
            .iter()
            .find(|l| l.name == "Incorrect")
    );
    // Applying again changes nothing and adds no undo step.
    let depth = s.undo_len();
    let r = ok(
        &mut s,
        "feedback_layouts.apply",
        json!({ "kind": "correct" }),
    );
    assert_eq!(r["changed"], json!(0));
    assert_eq!(s.undo_len(), depth);
    // One undo restores the course exactly.
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    assert_eq!(
        crate::feedback_apply_count(&s.course, FeedbackKind::Correct),
        3
    );
}

#[test]
fn hostile_input_is_refused() {
    let mut s = with_question();
    for (cmd, p) in [
        ("feedback_layouts.reset", json!({ "kind": "bogus" })),
        ("feedback_layouts.reset", json!({})),
        ("feedback_layouts.apply", json!({ "kind": 7 })),
        ("feedback_layouts.apply", json!({ "kind": "correct" })),
    ] {
        assert!(s.execute(cmd, &p).is_err(), "{cmd} {p}");
    }
    ok(&mut s, "feedback_layouts.init", json!({}));
    // Only the three layer ids are valid on the layouts slide.
    assert!(
        s.execute(
            "layer.add",
            &json!({ "slide": FEEDBACK_LAYOUTS_ID, "name": "Extra", "id": "extra" })
        )
        .is_err()
            || s.course
                .feedback_layouts
                .as_ref()
                .unwrap()
                .layers
                .iter()
                .all(|l| FeedbackKind::from_layer_id(&l.id).is_some())
    );
    assert!(s.course.first_error().is_none());
}

#[test]
fn validation_rules_for_the_layouts_slide() {
    let mut s = Session::blank("Rules");
    ok(&mut s, "feedback_layouts.init", json!({}));
    let good = s.course.clone();
    let mut bad = good.clone();
    bad.feedback_layouts.as_mut().unwrap().layers[0].id = "other".into();
    assert!(bad.first_error().is_some());
    let mut bad = good.clone();
    bad.feedback_layouts.as_mut().unwrap().layers[1].id = "correct".into();
    assert!(bad.first_error().is_some());
    let mut bad = good.clone();
    bad.feedback_layouts.as_mut().unwrap().id = "x".into();
    assert!(bad.first_error().is_some());
    let mut bad = good.clone();
    let layouts = bad.feedback_layouts.as_mut().unwrap();
    layouts.objects = layouts.layers[0].objects.clone();
    assert!(bad.first_error().is_some());
    let mut bad = good.clone();
    bad.feedback_layouts.as_mut().unwrap().question =
        Some(coursecraft_course::scaffold::default_multiple_choice_question());
    assert!(bad.first_error().is_some());
    // The unknown-field rule still applies.
    let json = good.to_json().unwrap();
    assert!(Course::from_json(&json).is_ok());
    let spoiled = json.replace("\"feedback_layouts\"", "\"feedback_layout\"");
    assert!(Course::from_json(&spoiled).is_err());
}

#[test]
fn editing_the_layouts_uses_the_ordinary_object_commands_with_undo() {
    let mut s = Session::blank("Edit");
    ok(&mut s, "feedback_layouts.init", json!({}));
    let r = ok(
        &mut s,
        "object.add",
        json!({
            "slide": FEEDBACK_LAYOUTS_ID,
            "layer": "correct",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#00AA00" },
            "frame": { "x": 10, "y": 10, "w": 100, "h": 80 }
        }),
    );
    let id = r["id"].as_str().unwrap().to_owned();
    assert!(
        s.course
            .feedback_layout(FeedbackKind::Correct)
            .unwrap()
            .objects
            .iter()
            .any(|o| o.id == id)
    );
    ok(&mut s, "edit.undo", json!({}));
    assert!(
        !s.course
            .feedback_layout(FeedbackKind::Correct)
            .unwrap()
            .objects
            .iter()
            .any(|o| o.id == id)
    );
}

#[test]
fn the_player_never_plays_or_lists_the_layouts() {
    let mut s = with_question();
    customise_correct(&mut s, "Hidden text");
    let player = coursecraft_logic::Player::new(&s.course).expect("a valid course plays");
    assert!(
        player
            .play_order()
            .iter()
            .all(|slide| slide.id != FEEDBACK_LAYOUTS_ID)
    );
    assert!(player.slide_position(FEEDBACK_LAYOUTS_ID).is_none());
    let map = coursecraft_course::course_map(&s.course);
    let json = serde_json::to_string(
        &map.scenes
            .iter()
            .map(|sc| sc.slides.len())
            .collect::<Vec<_>>(),
    )
    .unwrap();
    assert_eq!(json, "[1]");
    // Jumping to the layouts slide is not a valid target.
    let mut bad = s.course.clone();
    let slide = &mut bad.scenes[0].slides[0];
    slide.triggers.push(coursecraft_course::Trigger {
        when: coursecraft_course::Event::TimelineEnds { layer: None },
        action: coursecraft_course::Action::JumpToSlide {
            target: coursecraft_course::SlideTarget::Id(FEEDBACK_LAYOUTS_ID.to_owned()),
        },
        condition: None,
        disabled: false,
    });
    assert!(bad.first_error().is_some());
}
