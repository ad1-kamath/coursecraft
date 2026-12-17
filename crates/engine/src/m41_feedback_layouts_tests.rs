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
        .filter(|o| Some(&o.id) == layer.dialog_description.as_ref())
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
        .and_then(|l| {
            l.objects
                .iter()
                .find(|o| Some(&o.id) == l.dialog_description.as_ref())
        })
        .map(|o| o.id.clone())
        .expect("a correct layout object");
    ok(
        s,
        "text.set",
        json!({ "slide": FEEDBACK_LAYOUTS_ID, "layer": "correct", "object": object, "text": text }),
    );
}

#[test]
fn m100_s15d_feedback_layouts_init_apply_by_choice_and_old_course_unchanged() {
    let mut s = with_question();
    let slide = s.course.slide_mut("slide1").unwrap();
    slide.layers.clear();
    let q = slide.question.as_mut().unwrap();
    q.correct_layer = None;
    q.incorrect_layer = None;
    ok(
        &mut s,
        "question.set_feedback_mode",
        json!({"slide":"slide1","mode":"by_choice"}),
    );
    let slide = s.course.slide_mut("slide1").unwrap();
    assert_eq!(slide.layers.len(), 2);
    assert!(
        slide
            .layers
            .iter()
            .all(|l| l.is_dialog() && l.objects.len() == 5)
    );
    // Recreate a saved question with a separate one-message layer for choice A.
    for layer in &mut slide.layers {
        layer.presentation = coursecraft_course::LayerPresentation::Standard;
        layer.pause_base_timeline = false;
        layer.prevent_base_clicks = false;
        layer
            .objects
            .retain(|o| Some(&o.id) == layer.dialog_description.as_ref());
        if let ObjectKind::Text { text, .. } = &mut layer.objects[0].kind {
            *text = if layer.name == "Correct" {
                "Correct!"
            } else {
                "Not quite."
            }
            .into();
        }
        layer.dialog_label = None;
        layer.dialog_description = None;
        layer.triggers.clear();
    }
    let mut extra = slide.layers[0].clone();
    extra.id = "choice_a".into();
    extra.name = "Choice A".into();
    extra.objects[0].id = "old_message".into();
    slide.question.as_mut().unwrap().choices[0].feedback_layer = Some(extra.id.clone());
    slide.layers.push(extra);
    let saved = s.course.clone();
    s.course = Course::from_json(&saved.to_json().unwrap()).unwrap();
    assert_eq!(s.course, saved);
    ok(&mut s, "feedback_layouts.init", json!({}));
    assert!(
        s.course
            .feedback_layouts
            .as_ref()
            .unwrap()
            .layers
            .iter()
            .all(|l| l.is_dialog() && l.objects.len() == 5)
    );
    assert_eq!(s.course.slide("slide1"), saved.slide("slide1"));
    let before = s.course.clone();
    let applied = ok(&mut s, "feedback_layouts.apply", json!({"kind":"correct"}));
    assert_eq!(applied["changed"], 2);
    assert!(s.course.first_error().is_none());
    let slide = s.course.slide("slide1").unwrap();
    for layer in [&slide.layers[0], &slide.layers[2]] {
        assert!(layer.is_dialog());
        assert_eq!(layer.triggers.len(), 2);
        assert_eq!(text_of(layer), "That's the right answer.");
    }
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    ok(&mut s, "edit.redo", json!({}));
    ok(&mut s, "question.delete", json!({"slide":"slide1"}));
    let layers = &s.course.slide("slide1").unwrap().layers;
    assert_eq!(layers.len(), 1);
    assert_eq!(layers[0].name, "Choice A");
}

#[test]
fn m100_s15d_form_view_and_csv_edit_body_not_heading() {
    let mut s = Session::blank("Question");
    ok(
        &mut s,
        "question.insert",
        json!({"slide":"slide1","correct_feedback":"Draft body"}),
    );
    let csv = "type,question,correct,choice1,choice2,feedback_correct\nmultiple_choice,Capital?,1,Paris,Rome,CSV body\n";
    let r = ok(&mut s, "bank.import_csv", json!({"csv":csv}));
    for (slide, body) in [
        (s.course.slide("slide1").unwrap(), "Draft body"),
        (
            s.course
                .bank_slide(r["slides"][0].as_str().unwrap())
                .unwrap(),
            "CSV body",
        ),
    ] {
        let layer = slide
            .layer(
                slide
                    .question
                    .as_ref()
                    .unwrap()
                    .correct_layer
                    .as_deref()
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(text_of(layer), body);
        assert!(
            layer
                .objects
                .iter()
                .any(|o| Some(&o.id) == layer.dialog_label.as_ref()
                    && matches!(&o.kind,ObjectKind::Text{text,..} if text=="Correct!"))
        );
    }
    let strings = coursecraft_course::course_strings(&s.course);
    let xliff = coursecraft_format::xliff::export_xliff(&s.course, "fr").unwrap();
    for value in ["Correct!", "Draft body", "Continue", "CSV body"] {
        assert!(strings.iter().any(|item| item.text == value), "{value}");
        assert!(xliff.contains(value), "{value}");
    }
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
    assert_eq!(text_of(correct), "That's the right answer.");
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
    assert_eq!(text_of(incorrect), "That isn't the right answer.");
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
    assert_eq!(text_of(inc), "That isn't the right answer.");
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
        "That's the right answer."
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
        .is_err(),
        "adding a fourth layouts layer must be refused, not silently ignored"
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

#[test]
fn apply_removes_triggers_that_named_the_replaced_layers_objects() {
    let mut s = with_question();
    // A base-slide trigger aimed at an object on the Correct feedback layer.
    let slide = s.course.slide("slide1").unwrap();
    let target = slide
        .layers
        .iter()
        .find(|l| l.name == "Correct")
        .and_then(|l| l.objects.first())
        .map(|o| o.id.clone())
        .expect("a correct-layer object");
    ok(
        &mut s,
        "trigger.add",
        json!({ "slide": "slide1", "trigger": {
            "when": { "event": "timeline_starts" },
            "action": { "action": "change_state", "object": target, "state": "normal" }
        } }),
    );
    customise_correct(&mut s, "Applied");
    let before = s.course.clone();
    let triggers_before = s.course.slide("slide1").unwrap().triggers.len();
    ok(
        &mut s,
        "feedback_layouts.apply",
        json!({ "kind": "correct" }),
    );
    assert!(
        s.course.first_error().is_none(),
        "{:?}",
        s.course.validate()
    );
    let slide = s.course.slide("slide1").unwrap();
    assert_eq!(
        slide.triggers.len(),
        triggers_before - 1,
        "the dangling trigger goes with the layer it named"
    );
    let triggers_json = serde_json::to_string(&slide.triggers).unwrap();
    assert!(!triggers_json.contains(&target), "{triggers_json}");
    // One undo restores both the layer and the trigger.
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
}

#[test]
fn apply_drops_copied_triggers_whose_cross_layer_cue_is_missing() {
    let mut s = with_question();
    ok(&mut s, "feedback_layouts.init", json!({}));
    // Layout "correct" has a trigger on a cue of layout "incorrect".
    {
        let layouts = s.course.feedback_layouts.as_mut().unwrap();
        let incorrect = layouts
            .layers
            .iter_mut()
            .find(|l| l.id == "incorrect")
            .unwrap();
        incorrect.cue_points.push(coursecraft_course::SlideCue {
            id: "c1".to_owned(),
            name: "Cue".to_owned(),
            at_ms: 100,
        });
    }
    ok(
        &mut s,
        "trigger.add",
        json!({ "slide": FEEDBACK_LAYOUTS_ID, "layer": "correct", "trigger": {
            "when": { "event": "timeline_reaches", "ms": 100, "layer": "incorrect", "cue": "c1" },
            "action": { "action": "pause_timeline" }
        } }),
    );
    assert!(s.course.first_error().is_none());
    // The question's Incorrect layer has no "c1" cue, so the copied trigger
    // must be dropped rather than make the whole course invalid.
    ok(
        &mut s,
        "feedback_layouts.apply",
        json!({ "kind": "correct" }),
    );
    assert!(
        s.course.first_error().is_none(),
        "{:?}",
        s.course.validate()
    );
    let slide = s.course.slide("slide1").unwrap();
    let correct = slide.layers.iter().find(|l| l.name == "Correct").unwrap();
    assert!(
        correct.triggers.len() == 2
            && correct
                .triggers
                .iter()
                .all(|t| matches!(t.when, coursecraft_course::Event::Click { .. })),
        "{:?}",
        correct.triggers
    );
}

fn plain_group_ids(slide: &coursecraft_course::Slide) -> Vec<String> {
    let mut ids: Vec<String> = slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
        .filter_map(|o| o.group.clone())
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

fn add_text_on(s: &mut Session, slide: &str, layer: Option<&str>, label: &str) -> String {
    let mut p = json!({
        "slide": slide,
        "kind": { "type": "text", "text": label },
        "frame": { "x": 10, "y": 10, "w": 120, "h": 40 }
    });
    if let Some(layer) = layer {
        p["layer"] = json!(layer);
    }
    ok(s, "object.add", p)["id"].as_str().unwrap().to_owned()
}

#[test]
fn copied_plain_groups_do_not_collide_across_layers() {
    let mut s = Session::blank("Groups");
    ok(&mut s, "feedback_layouts.init", json!({}));
    // A plain group on the base layer.
    let a = add_text_on(&mut s, "slide1", None, "A");
    let b = add_text_on(&mut s, "slide1", None, "B");
    ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": [a, b] }),
    );
    // A plain group on two layouts.
    for layer in ["correct", "incorrect"] {
        let x = add_text_on(&mut s, FEEDBACK_LAYOUTS_ID, Some(layer), "X");
        let y = add_text_on(&mut s, FEEDBACK_LAYOUTS_ID, Some(layer), "Y");
        ok(
            &mut s,
            "object.group",
            json!({ "slide": FEEDBACK_LAYOUTS_ID, "objects": [x, y] }),
        );
    }
    ok(
        &mut s,
        "question.insert",
        json!({ "slide": "slide1", "kind": "multiple_choice" }),
    );
    assert!(
        s.course.first_error().is_none(),
        "{:?}",
        s.course.validate()
    );
    let slide = s.course.slide("slide1").unwrap();
    // Three groups (base, Correct, Incorrect), two members each: each id
    // appears exactly twice and no id is shared between groups.
    let mut every: Vec<String> = slide
        .objects
        .iter()
        .chain(slide.layers.iter().flat_map(|l| l.objects.iter()))
        .filter_map(|o| o.group.clone())
        .collect();
    every.sort();
    assert_eq!(every.len(), 6, "{every:?}");
    let distinct = plain_group_ids(slide);
    assert_eq!(
        distinct.len(),
        3,
        "base, Correct and Incorrect groups: {distinct:?}"
    );
    for id in &distinct {
        assert_eq!(
            every.iter().filter(|g| *g == id).count(),
            2,
            "group {id} is shared between layers"
        );
    }
}

#[test]
fn copied_spotlight_follows_its_plain_group() {
    let mut s = Session::blank("Spot");
    ok(&mut s, "feedback_layouts.init", json!({}));
    let panel = add_text_on(&mut s, FEEDBACK_LAYOUTS_ID, Some("correct"), "Card");
    let caption = add_text_on(&mut s, FEEDBACK_LAYOUTS_ID, Some("correct"), "Caption");
    ok(
        &mut s,
        "object.group",
        json!({ "slide": FEEDBACK_LAYOUTS_ID, "objects": [panel, caption] }),
    );
    // Name the plain group, as an authored course might.
    {
        let layouts = s.course.feedback_layouts.as_mut().unwrap();
        let correct = layouts
            .layers
            .iter_mut()
            .find(|l| l.id == "correct")
            .unwrap();
        for object in &mut correct.objects {
            if object.id == panel || object.id == caption {
                object.group = Some("g_card".to_owned());
            }
        }
    }
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": FEEDBACK_LAYOUTS_ID, "layer": "correct",
            "kind": { "type": "spotlight", "targets": ["g_card"] },
            "frame": { "x": 10, "y": 10, "w": 200, "h": 100 }
        }),
    );
    ok(
        &mut s,
        "question.insert",
        json!({ "slide": "slide1", "kind": "multiple_choice" }),
    );
    let slide = s.course.slide("slide1").unwrap();
    let correct = slide.layers.iter().find(|l| l.name == "Correct").unwrap();
    let copied_group = correct
        .objects
        .iter()
        .find(|o| matches!(&o.kind, ObjectKind::Text { text, .. } if text == "Card"))
        .and_then(|o| o.group.clone());
    let spotlight = correct
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Spotlight { targets, .. } => Some(targets.clone()),
            _ => None,
        })
        .expect("a copied spotlight");
    assert_eq!(spotlight.len(), 1);
    assert_ne!(
        spotlight[0], "g_card",
        "the target follows the copied group"
    );
    assert_eq!(Some(spotlight[0].clone()), copied_group);
    assert!(
        !s.course
            .validate()
            .iter()
            .any(|i| i.message.contains("its hole is skipped")),
        "{:?}",
        s.course.validate()
    );
    assert!(s.course.first_error().is_none());
}

#[test]
fn csv_feedback_reaches_the_text_behind_a_shape() {
    let mut s = Session::blank("Csv");
    ok(&mut s, "feedback_layouts.init", json!({}));
    // A background shape in front of the correct layout's text object.
    let shape = ok(
        &mut s,
        "object.add",
        json!({
            "slide": FEEDBACK_LAYOUTS_ID, "layer": "correct",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
            "frame": { "x": 0, "y": 0, "w": 300, "h": 100 }
        }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    {
        let layouts = s.course.feedback_layouts.as_mut().unwrap();
        let correct = layouts
            .layers
            .iter_mut()
            .find(|l| l.id == "correct")
            .unwrap();
        let shape_object = correct.objects.iter().position(|o| o.id == shape).unwrap();
        let object = correct.objects.remove(shape_object);
        correct.objects.insert(0, object);
    }
    let csv = "type,question,correct,choice1,choice2,feedback_correct,feedback_incorrect\n\
               multiple_choice,Capital?,1,Paris,Rome,Well done from csv,Not quite from csv\n";
    let r = ok(&mut s, "bank.import_csv", json!({ "csv": csv }));
    let slide_id = r["slides"][0].as_str().unwrap();
    let slide = s.course.bank_slide(slide_id).unwrap();
    let q = slide.question.as_ref().unwrap();
    let correct = slide
        .layers
        .iter()
        .find(|l| Some(l.id.as_str()) == q.correct_layer.as_deref())
        .unwrap();
    assert!(
        correct.objects.iter().any(|o| matches!(
            &o.kind,
            ObjectKind::Text { text, .. } if text == "Well done from csv"
        )),
        "{:?}",
        correct.objects
    );
    let incorrect = slide
        .layers
        .iter()
        .find(|l| Some(l.id.as_str()) == q.incorrect_layer.as_deref())
        .unwrap();
    assert!(text_of(incorrect) == "Not quite from csv");
}

#[test]
fn question_insert_takes_drafted_feedback_text() {
    let mut s = Session::blank("Draft");
    ok(&mut s, "feedback_layouts.init", json!({}));
    ok(
        &mut s,
        "question.insert",
        json!({
            "slide": "slide1", "kind": "multiple_choice",
            "correct_feedback": "Drafted right", "incorrect_feedback": "Drafted wrong"
        }),
    );
    let slide = s.course.slide("slide1").unwrap();
    let correct = slide.layers.iter().find(|l| l.name == "Correct").unwrap();
    assert_eq!(text_of(correct), "Drafted right");
    let incorrect = slide.layers.iter().find(|l| l.name == "Incorrect").unwrap();
    assert_eq!(text_of(incorrect), "Drafted wrong");
    assert!(s.course.first_error().is_none());
}
