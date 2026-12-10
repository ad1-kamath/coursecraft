//! M41 task 10: `question.convert_slide` turns a slide's own objects into a graded question.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use coursecraft_course::{ObjectKind, QuestionKind};
use coursecraft_logic::{Input, Player};
use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn add(s: &mut Session, kind: Json, x: f64, y: f64) -> String {
    ok(
        s,
        "object.add",
        json!({ "slide": "slide1", "kind": kind, "frame": { "x": x, "y": y, "w": 200, "h": 60 } }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned()
}

fn text(s: &mut Session, label: &str, y: f64) -> String {
    add(s, json!({ "type": "text", "text": label }), 100.0, y)
}

fn convert(s: &mut Session, mut p: Json) -> crate::Result<Json> {
    p["slide"] = json!("slide1");
    s.execute("question.convert_slide", &p)
}

/// Grade the converted slide by playing `inputs`, then pressing the Submit button.
fn grade(s: &Session, button: &str, inputs: &[Input]) -> Option<bool> {
    let mut player = Player::new(&s.course).expect("a converted course plays");
    player.handle(&Input::Start);
    for input in inputs {
        player.handle(input);
    }
    player.handle(&Input::Click {
        object: button.to_owned(),
    });
    player.state().answers.get("slide1").map(|a| a.correct)
}

fn button(r: &Json) -> String {
    r["button"].as_str().expect("a submit button").to_owned()
}

fn question(s: &Session) -> coursecraft_course::Question {
    s.course.slide("slide1").unwrap().question.clone().unwrap()
}

fn select(c: &str) -> Input {
    Input::SelectChoice {
        choice: c.to_owned(),
    }
}

#[test]
fn pick_one_uses_the_objects_in_place_and_grades() {
    let mut s = Session::blank("C");
    let a = text(&mut s, "Paris", 100.0);
    let b = text(&mut s, "Rome", 200.0);
    let before = s.course.slide("slide1").unwrap().objects.clone();
    let r = convert(
        &mut s,
        json!({ "type": "pick_one", "answers": [a, b], "correct": [a] }),
    )
    .unwrap();
    let q = question(&s);
    assert_eq!(q.kind, QuestionKind::MultipleChoice);
    assert_eq!(q.choices[0].object.as_deref(), Some(a.as_str()));
    assert_eq!(q.choices[0].text, "Paris");
    assert!(q.choices[0].correct && !q.choices[1].correct);
    // Nothing moved or restyled; only the Submit button is new.
    let after = &s.course.slide("slide1").unwrap().objects;
    assert_eq!(&after[..before.len()], &before[..]);
    assert_eq!(after.len(), before.len() + 1);
    assert!(q.correct_layer.is_some() && q.incorrect_layer.is_some());
    let btn = button(&r);
    assert_eq!(grade(&s, &btn, &[select("c1")]), Some(true));
    assert_eq!(grade(&s, &btn, &[select("c2")]), Some(false));
}

#[test]
fn pick_many_grades_the_set() {
    let mut s = Session::blank("C");
    let ids: Vec<String> = (0..3)
        .map(|i| text(&mut s, &format!("Opt {i}"), 100.0 + 80.0 * f64::from(i)))
        .collect();
    let r = convert(
        &mut s,
        json!({ "type": "pick_many", "answers": ids, "correct": [ids[0], ids[2]] }),
    )
    .unwrap();
    assert_eq!(question(&s).kind, QuestionKind::MultipleResponse);
    let btn = button(&r);
    assert_eq!(grade(&s, &btn, &[select("c1"), select("c3")]), Some(true));
    assert_eq!(grade(&s, &btn, &[select("c1")]), Some(false));
}

#[test]
fn drag_drop_grades_by_target() {
    let mut s = Session::blank("C");
    let item = text(&mut s, "Cat", 100.0);
    let good = add(
        &mut s,
        json!({ "type": "shape", "shape": "rectangle", "fill": "#00AA00" }),
        500.0,
        100.0,
    );
    let other = add(
        &mut s,
        json!({ "type": "shape", "shape": "rectangle", "fill": "#AA0000" }),
        500.0,
        300.0,
    );
    let r = convert(
        &mut s,
        json!({ "type": "drag_drop", "items": [{ "item": item, "target": good }], "targets": [other] }),
    )
    .unwrap();
    let q = question(&s);
    assert_eq!(q.kind, QuestionKind::DragDrop);
    assert_eq!(q.drop_targets, vec![good.clone(), other.clone()]);
    let btn = button(&r);
    let drop = |t: &str| Input::DragDropped {
        item: item.clone(),
        target: Some(t.to_owned()),
        x: 500.0,
        y: 100.0,
    };
    assert_eq!(grade(&s, &btn, &[drop(&good)]), Some(true));
    assert_eq!(grade(&s, &btn, &[drop(&other)]), Some(false));
}

#[test]
fn hotspot_sets_kind_and_picture_with_a_starting_region() {
    let mut s = Session::blank("C");
    let pic = add(
        &mut s,
        json!({ "type": "image", "src": "map.png" }),
        300.0,
        200.0,
    );
    let r = convert(&mut s, json!({ "type": "hotspot", "picture": pic })).unwrap();
    let q = question(&s);
    assert_eq!(q.kind, QuestionKind::Hotspot);
    assert_eq!(q.hotspot_image.as_deref(), Some(pic.as_str()));
    assert_eq!(q.regions.len(), 1);
    let btn = button(&r);
    // The starting region is centred on the picture (300,200, 200 by 60).
    let inside = Input::HotspotClicked { x: 400.0, y: 230.0 };
    assert_eq!(grade(&s, &btn, &[inside]), Some(true));
    let outside = Input::HotspotClicked { x: 305.0, y: 205.0 };
    assert_eq!(grade(&s, &btn, &[outside]), Some(false));
}

fn type_into(s: &Session, button: &str, object: &str, value: &str) -> Option<bool> {
    let mut player = Player::new(&s.course).expect("a converted course plays");
    player.handle(&Input::Start);
    player.handle(&Input::SetInputValue {
        object: object.to_owned(),
        value: coursecraft_course::Value::Text(value.to_owned()),
    });
    player.handle(&Input::Click {
        object: button.to_owned(),
    });
    player.state().answers.get("slide1").map(|a| a.correct)
}

#[test]
fn text_entry_is_graded_by_what_the_learner_types() {
    let mut s = Session::blank("C");
    ok(
        &mut s,
        "variable.add",
        json!({ "name": "ans", "value": "" }),
    );
    let input = add(
        &mut s,
        json!({ "type": "text_entry", "variable": "ans" }),
        100.0,
        200.0,
    );
    let r = convert(
        &mut s,
        json!({ "type": "text_entry", "input": input.clone(), "accepted": ["Paris", " lutetia "] }),
    )
    .unwrap();
    // Bound fill-in: the typed text in the input object is the answer.
    let q = question(&s);
    assert_eq!(q.kind, QuestionKind::FillIn);
    assert_eq!(q.input_object.as_deref(), Some(input.as_str()));
    assert_eq!(q.accepted, ["Paris", "lutetia"]);
    assert!(q.correct_when.is_none());
    let btn = button(&r);
    assert_eq!(type_into(&s, &btn, &input, "paris"), Some(true));
    assert_eq!(type_into(&s, &btn, &input, "Lutetia"), Some(true));
    assert_eq!(
        type_into(&s, &btn, &input, "  Paris  "),
        Some(true),
        "trimmed"
    );
    assert_eq!(type_into(&s, &btn, &input, "Rome"), Some(false));

    // A blank submission asks for an answer and consumes no attempt.
    let mut player = Player::new(&s.course).expect("plays");
    player.handle(&Input::Start);
    let fx = player.handle(&Input::Click {
        object: btn.clone(),
    });
    assert!(
        fx.iter()
            .any(|e| matches!(e, coursecraft_logic::Effect::AnswerRequired)),
        "{fx:?}"
    );
    assert!(!player.state().answers.contains_key("slide1"));

    // The learner's typed text is the reported response.
    let mut player = Player::new(&s.course).expect("plays");
    player.handle(&Input::Start);
    player.handle(&Input::SetInputValue {
        object: input.clone(),
        value: coursecraft_course::Value::Text("  Paris ".to_owned()),
    });
    player.handle(&Input::Click {
        object: btn.clone(),
    });
    assert_eq!(
        player.state().last_response,
        Some(coursecraft_logic::LearnerResponse::Text("Paris".to_owned()))
    );

    // Once graded, the bound entry no longer takes typed text.
    player.handle(&Input::SetInputValue {
        object: input.clone(),
        value: coursecraft_course::Value::Text("Rome".to_owned()),
    });
    assert_eq!(
        player.variable("ans"),
        Some(&coursecraft_course::Value::Text("  Paris ".to_owned()))
    );

    let mut t = Session::blank("C2");
    ok(
        &mut t,
        "variable.add",
        json!({ "name": "ans", "value": "" }),
    );
    let i2 = add(
        &mut t,
        json!({ "type": "text_entry", "variable": "ans" }),
        100.0,
        200.0,
    );
    let r2 = convert(
        &mut t,
        json!({ "type": "text_entry", "input": i2.clone(), "accepted": ["Paris"], "case_sensitive": true }),
    )
    .unwrap();
    assert_eq!(type_into(&t, &button(&r2), &i2, "Paris"), Some(true));
    assert_eq!(type_into(&t, &button(&r2), &i2, "paris"), Some(false));
}

#[test]
fn custom_is_freeform_with_a_starting_condition() {
    let mut s = Session::blank("C");
    text(&mut s, "Anything", 100.0);
    let r = convert(&mut s, json!({ "type": "custom" })).unwrap();
    let q = question(&s);
    assert_eq!(q.kind, QuestionKind::Freeform);
    assert!(q.correct_when.is_some());
    assert_eq!(grade(&s, &button(&r), &[]), Some(true));
}

#[test]
fn one_undo_step_restores_the_slide_exactly() {
    let mut s = Session::blank("C");
    let a = text(&mut s, "A", 100.0);
    let b = text(&mut s, "B", 200.0);
    let before = s.course.clone();
    let steps = s.undo_len();
    convert(
        &mut s,
        json!({ "type": "pick_one", "answers": [a, b], "correct": [b] }),
    )
    .unwrap();
    assert_eq!(s.undo_len(), steps + 1);
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    assert_eq!(s.course.to_json().unwrap(), before.to_json().unwrap());
}

#[test]
fn feedback_and_submit_button_are_optional() {
    let mut s = Session::blank("C");
    let a = text(&mut s, "A", 100.0);
    let b = text(&mut s, "B", 200.0);
    let n = s.course.slide("slide1").unwrap().objects.len();
    let r = convert(
        &mut s,
        json!({ "type": "pick_one", "answers": [a, b], "correct": [a], "feedback": false, "submit_button": false }),
    )
    .unwrap();
    assert!(r["button"].is_null());
    let slide = s.course.slide("slide1").unwrap();
    assert_eq!(slide.objects.len(), n);
    assert!(slide.layers.is_empty());
    assert!(slide.question.as_ref().unwrap().correct_layer.is_none());
}

#[test]
fn feedback_follows_the_course_layout() {
    let mut s = Session::blank("C");
    ok(&mut s, "feedback_layouts.init", json!({}));
    ok(
        &mut s,
        "object.add",
        json!({
            "slide": coursecraft_course::FEEDBACK_LAYOUTS_ID, "layer": "correct",
            "kind": { "type": "text", "text": "Layout says well done" },
            "frame": { "x": 10, "y": 10, "w": 300, "h": 50 }
        }),
    );
    let a = text(&mut s, "A", 100.0);
    let b = text(&mut s, "B", 200.0);
    convert(
        &mut s,
        json!({ "type": "pick_one", "answers": [a, b], "correct": [a] }),
    )
    .unwrap();
    let slide = s.course.slide("slide1").unwrap();
    let id = slide
        .question
        .as_ref()
        .unwrap()
        .correct_layer
        .clone()
        .unwrap();
    let layer = slide.layers.iter().find(|l| l.id == id).unwrap();
    assert!(layer.objects.iter().any(|o| matches!(
        &o.kind,
        ObjectKind::Text { text, .. } if text == "Layout says well done"
    )));
}

#[test]
fn the_prompt_object_supplies_the_prompt() {
    let mut s = Session::blank("C");
    let q = text(&mut s, "Capital of France?", 20.0);
    let a = text(&mut s, "Paris", 100.0);
    let b = text(&mut s, "Rome", 200.0);
    convert(
        &mut s,
        json!({ "type": "pick_one", "prompt_object": q, "answers": [a, b], "correct": [a] }),
    )
    .unwrap();
    let qn = question(&s);
    assert_eq!(qn.prompt, "Capital of France?");
    assert_eq!(qn.prompt_object.as_deref(), Some(q.as_str()));
}

#[test]
fn hostile_and_wrong_input_is_refused_without_changing_anything() {
    let mut s = Session::blank("C");
    let a = text(&mut s, "A", 100.0);
    let b = text(&mut s, "B", 200.0);
    let shape = add(
        &mut s,
        json!({ "type": "shape", "shape": "rectangle", "fill": "#00AA00" }),
        500.0,
        100.0,
    );
    let btn = add(
        &mut s,
        json!({ "type": "button", "label": "Go" }),
        500.0,
        300.0,
    );
    ok(
        &mut s,
        "trigger.add",
        json!({ "slide": "slide1", "trigger": {
            "when": { "event": "click", "object": btn },
            "action": { "action": "exit_course" }
        } }),
    );
    ok(
        &mut s,
        "layer.add",
        json!({ "slide": "slide1", "name": "Pop" }),
    );
    let layer = s.course.slide("slide1").unwrap().layers[0].id.clone();
    let on_layer = ok(
        &mut s,
        "object.add",
        json!({ "slide": "slide1", "layer": layer,
            "kind": { "type": "text", "text": "L" },
            "frame": { "x": 0, "y": 0, "w": 50, "h": 20 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let before = s.course.clone();
    let steps = s.undo_len();
    let cases = [
        json!({ "type": "pick_one", "answers": [a, "ghost"], "correct": [a] }),
        json!({ "type": "pick_one", "answers": [a, on_layer], "correct": [a] }),
        json!({ "type": "pick_one", "answers": [a, shape], "correct": [a] }),
        json!({ "type": "pick_one", "answers": [a, btn], "correct": [a] }),
        json!({ "type": "pick_one", "answers": [a, a], "correct": [a] }),
        json!({ "type": "pick_one", "answers": [a, b], "correct": [a, b] }),
        json!({ "type": "pick_one", "answers": [a, b], "correct": ["zzz"] }),
        json!({ "type": "pick_one", "answers": [a], "correct": [a] }),
        json!({ "type": "pick_one", "prompt_object": a, "answers": [a, b], "correct": [b] }),
        json!({ "type": "pick_many", "answers": [a, b], "correct": [] }),
        json!({ "type": "drag_drop", "items": [{ "item": a, "target": a }] }),
        json!({ "type": "drag_drop", "items": [{ "item": a, "target": b }, { "item": b, "target": shape }] }),
        json!({ "type": "drag_drop", "items": [{ "item": btn, "target": shape }] }),
        json!({ "type": "drag_drop", "items": [] }),
        json!({ "type": "hotspot", "picture": a }),
        json!({ "type": "hotspot" }),
        json!({ "type": "text_entry", "input": a, "accepted": ["x"] }),
        json!({ "type": "nonsense" }),
        json!({ "type": "custom", "condition": { "compare": { "variable": "nope", "op": "eq", "value": { "number": 1 } } } }),
        json!({ "type": "pick_one", "answers": vec!["a"; 100], "correct": [a] }),
    ];
    for case in cases {
        assert!(convert(&mut s, case.clone()).is_err(), "{case}");
        assert_eq!(s.course, before, "{case}");
        assert_eq!(s.undo_len(), steps, "{case}");
    }
    // Wrong slides.
    for bad in ["ghost", "master1"] {
        let r = s.execute(
            "question.convert_slide",
            &json!({ "slide": bad, "type": "custom" }),
        );
        assert!(r.is_err(), "{bad}");
    }
    assert_eq!(s.course, before);
}

#[test]
fn a_slide_with_a_question_masters_templates_and_layouts_are_refused() {
    let mut s = Session::blank("C");
    ok(&mut s, "question.insert", json!({ "slide": "slide1" }));
    assert!(convert(&mut s, json!({ "type": "custom" })).is_err());

    let mut s = Session::blank("C");
    ok(&mut s, "master.add", json!({ "title": "M" }));
    let master = s.course.masters[0].id.clone();
    ok(&mut s, "feedback_layouts.init", json!({}));
    ok(&mut s, "template.save", json!({ "slide": "slide1" }));
    let template = s.course.templates[0].id.clone();
    ok(&mut s, "bank.create", json!({ "title": "Bank" }));
    let bank = s.course.banks[0].id.clone();
    let bank_slide = ok(&mut s, "bank.add_question", json!({ "bank": bank }))["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // A draw slide, built from that bank.
    ok(&mut s, "draw.insert", json!({ "bank": bank, "count": 1 }));
    let draw_slide = s
        .course
        .slides()
        .find(|slide| slide.draw.is_some())
        .map(|slide| slide.id.clone())
        .expect("a draw slide");
    let before = s.course.clone();
    for id in [
        master.as_str(),
        coursecraft_course::FEEDBACK_LAYOUTS_ID,
        template.as_str(),
        bank_slide.as_str(),
        draw_slide.as_str(),
    ] {
        let r = s.execute(
            "question.convert_slide",
            &json!({ "slide": id, "type": "custom" }),
        );
        assert!(r.is_err(), "{id}");
    }
    assert_eq!(s.course, before);
}

#[test]
fn drag_drop_sharing_a_target_clears_one_per_target_and_grades() {
    let mut s = Session::blank("C");
    let a = text(&mut s, "A", 100.0);
    let b = text(&mut s, "B", 200.0);
    let bx = add(
        &mut s,
        json!({ "type": "shape", "shape": "rectangle", "fill": "#00AA00" }),
        500.0,
        100.0,
    );
    let r = convert(
        &mut s,
        json!({ "type": "drag_drop", "items": [{ "item": a, "target": bx }, { "item": b, "target": bx }] }),
    )
    .unwrap();
    let q = question(&s);
    assert!(!q.one_per_target, "two items share the target");
    assert!(
        !s.course
            .validate()
            .iter()
            .any(|i| i.message.contains("only one item can stay")),
        "{:?}",
        s.course.validate()
    );
    let btn = button(&r);
    let drop = |item: &str| Input::DragDropped {
        item: item.to_owned(),
        target: Some(bx.clone()),
        x: 500.0,
        y: 100.0,
    };
    assert_eq!(grade(&s, &btn, &[drop(&a), drop(&b)]), Some(true));
}

#[test]
fn drop_targets_in_interactive_groups_are_refused() {
    let mut s = Session::blank("C");
    let a = text(&mut s, "A", 100.0);
    let target = add(
        &mut s,
        json!({ "type": "shape", "shape": "rectangle", "fill": "#00AA00" }),
        500.0,
        100.0,
    );
    let partner = text(&mut s, "Partner", 300.0);
    let grouped = ok(
        &mut s,
        "object.group",
        json!({ "slide": "slide1", "objects": [target.clone(), partner] }),
    );
    let gid = grouped["group"].as_str().unwrap().to_owned();
    ok(
        &mut s,
        "group.set_interactive",
        json!({ "slide": "slide1", "group": gid, "interactive": true }),
    );
    let before = s.course.clone();
    let steps = s.undo_len();
    for p in [
        json!({ "type": "drag_drop", "items": [{ "item": a.clone(), "target": target.clone() }] }),
        json!({ "type": "drag_drop", "items": [{ "item": a.clone(), "target": partner.clone() }], "targets": [target.clone()] }),
    ] {
        assert!(convert(&mut s, p.clone()).is_err(), "{p}");
        assert_eq!(s.course, before, "{p}");
        assert_eq!(s.undo_len(), steps, "{p}");
    }
}

#[test]
fn rich_text_runs_supply_the_converted_text() {
    let mut s = Session::blank("C");
    let rich = ok(
        &mut s,
        "object.add",
        json!({ "slide": "slide1", "kind": { "type": "text", "text": "", "runs": [{ "text": "Paris", "bold": true }] },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 60 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let plain = text(&mut s, "Rome", 200.0);
    convert(
        &mut s,
        json!({ "type": "pick_one", "prompt_object": rich.clone(), "answers": [rich, plain.clone()], "correct": [plain] }),
    )
    .unwrap_err();
    // The prompt object cannot also be an answer; use it only as the prompt.
    let mut s = Session::blank("C");
    let prompt_obj = ok(
        &mut s,
        "object.add",
        json!({ "slide": "slide1", "kind": { "type": "text", "text": "", "runs": [{ "text": "Capital?", "bold": true }] },
            "frame": { "x": 100, "y": 20, "w": 300, "h": 60 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let rich_answer = ok(
        &mut s,
        "object.add",
        json!({ "slide": "slide1", "kind": { "type": "text", "text": "", "runs": [{ "text": "Paris", "bold": true }] },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 60 } }),
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let plain = text(&mut s, "Rome", 200.0);
    convert(
        &mut s,
        json!({ "type": "pick_one", "prompt_object": prompt_obj, "answers": [rich_answer, plain.clone()], "correct": [plain] }),
    )
    .unwrap();
    let q = question(&s);
    assert_eq!(q.prompt, "Capital?");
    assert_eq!(q.choices[0].text, "Paris");
}
