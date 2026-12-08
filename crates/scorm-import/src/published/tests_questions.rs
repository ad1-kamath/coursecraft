//! Questions, question banks and random draws of published slides (M83 Task 7). Every package
//! is built by the test code; nothing comes from a sample.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::{Value, json};

use super::tests_course::{course_json, data, encode, file, import, notes, rec, scene};
use super::tests_objects::{rect_node, shape, with};
use crate::Imported;

/// Import one scene of `(record, file)` slides, with `quizzes` and a `slideBank`.
fn run(slides: Vec<(Value, Value)>, quizzes: Value, bank: Vec<(Value, Value)>) -> Imported {
    run_with(slides, quizzes, bank, json!([]))
}

fn run_with(
    slides: Vec<(Value, Value)>,
    quizzes: Value,
    bank: Vec<(Value, Value)>,
    draws: Value,
) -> Imported {
    let recs: Vec<Value> = slides.iter().map(|(r, _)| r.clone()).collect();
    let mut sc = scene("6SceneAbcde", "Scene1", recs);
    sc["slidedraws"] = draws;
    let mut d = data(vec![sc]);
    d["quizzes"] = quizzes;
    d["slideBank"] = json!({ "slides": bank.iter().map(|(r, _)| r.clone()).collect::<Vec<_>>() });
    let files: Vec<Value> = slides.into_iter().chain(bank).map(|(_, f)| f).collect();
    let lib = json!({ "commandset-1": rect_node("#FF0000") });
    let paths = encode("paths", &json!({ "Lib": lib, "common": {} }));
    let i = import(&d, &files, &[("html5/data/js/paths.js", paths)]);
    assert!(
        notes(&i)[0].starts_with("Rebuilt from a package published from Storyline"),
        "fell back: {:#?}",
        notes(&i)
    );
    i
}

/// A choice object `id`: a radio shape with a Selected state, in `group`.
fn choice(id: &str, y: i64, group: &str) -> Value {
    let o = shape(id, (0, y, 200, 40), 1);
    let o = with(o, "accType", json!("radio"));
    let o = with(o, "radioGroup", json!(group));
    with(
        o,
        "states",
        json!([{ "kind": "state", "name": "_default_Selected", "data": {} }]),
    )
}

/// A Submit button that runs the evaluation of `iid`, and starts disabled.
fn submit(id: &str, iid: &str) -> Value {
    let o = shape(id, (400, 600, 100, 40), 1);
    let o = with(
        o,
        "states",
        json!([{ "kind": "state", "name": "_default_Disabled", "data": {} }]),
    );
    let o = with(
        o,
        "variables",
        json!([{ "kind": "variable", "name": "_disabled", "type": "boolean", "value": true }]),
    );
    with(
        o,
        "events",
        json!([{ "kind": "onrelease", "actions": [{ "kind": "eval_interaction", "id": iid }] }]),
    )
}

fn layer(id: &str) -> Value {
    json!({ "kind": "slidelayer", "id": id, "objects": [], "timeline": { "duration": 1000 } })
}

/// A slide file `id` with base `objects` and the layers `layers`.
fn slide_file(id: &str, objects: Vec<Value>, layers: &[&str]) -> Value {
    let mut f = file(id);
    f["slideLayers"][0]["objects"] = Value::Array(objects);
    for l in layers {
        f["slideLayers"].as_array_mut().unwrap().push(layer(l));
    }
    f
}

fn record(id: &str, interaction: Value) -> Value {
    with(rec(id, "Q"), "interactions", json!([interaction]))
}

fn show_layer(id: &str, hide: &str) -> Value {
    json!({ "kind": "show_slidelayer", "hideOthers": hide, "transition": "appear",
            "objRef": { "type": "string", "value": id } })
}

fn attempt_if(iid: &str, op: &str, n: f64, then: Vec<Value>) -> Value {
    json!({ "kind": "if_action", "condition": { "statement": { "kind": "compare", "operator": op,
        "valuea": format!("{iid}.$AttemptCount"), "typea": "property", "valueb": n,
        "typeb": "number" } }, "thenActions": then })
}

fn equals(choice: &str) -> Value {
    json!({ "kind": "equals", "choiceid": format!("choices.choice_{choice}"), "ignorecase": false })
}

fn answer(status: &str, points: f64, statements: Vec<Value>, actions: Vec<Value>) -> Value {
    json!({ "kind": "answer", "id": "6AnswerAbcd", "status": status, "points": points,
            "evaluate": { "statements": statements }, "actions": actions })
}

fn interaction(iid: &str, ty: &str, choices: &[&str], answers: Vec<Value>) -> Value {
    let choices: Vec<Value> = choices
        .iter()
        .map(|c| json!({ "kind": "choice", "id": format!("choice_{c}"), "lmstext": format!("Text {c}") }))
        .collect();
    json!({ "kind": "interaction", "id": iid, "type": ty, "lmstext": "Pick one", "maxpoints": 10,
            "issurvey": false, "choices": choices, "answers": answers })
}

fn slide_n(i: &Imported, n: usize) -> Value {
    course_json(i)["scenes"][0]["slides"][n].clone()
}

fn all_triggers(s: &Value) -> Vec<Value> {
    let mut out: Vec<Value> = s["triggers"].as_array().cloned().unwrap_or_default();
    for l in s["layers"].as_array().into_iter().flatten() {
        out.extend(l["triggers"].as_array().cloned().unwrap_or_default());
    }
    out
}

fn has_note(i: &Imported, text: &str) -> bool {
    notes(i).iter().any(|n| n.contains(text))
}

/// A pick-one question on objects `6ChoiceOne1`, `6ChoiceTwo2`, `6ChoiceTri3` (the third is
/// right), with a Submit button and feedback layers.
fn pick_one(feedback: Vec<Value>, wrong: Vec<Value>) -> (Value, Value) {
    let iid = "6Interact01";
    let objects = vec![
        choice("6ChoiceOne1", 100, "Pick One"),
        choice("6ChoiceTwo2", 200, "Pick One"),
        choice("6ChoiceTri3", 300, "Pick One"),
        submit("6SubmitBtn1", iid),
    ];
    let f = slide_file(
        "6SlideQuest",
        objects,
        &["6LayerRight", "6LayerAgain", "6LayerWrong"],
    );
    let it = interaction(
        iid,
        "multiplechoice",
        &["6ChoiceOne1", "6ChoiceTwo2", "6ChoiceTri3"],
        vec![
            answer("incorrect", 0.0, vec![equals("6ChoiceOne1")], wrong.clone()),
            answer("incorrect", 0.0, vec![equals("6ChoiceTwo2")], wrong),
            answer("correct", 10.0, vec![equals("6ChoiceTri3")], feedback),
        ],
    );
    (record("6SlideQuest", it), f)
}

#[test]
fn choices_that_are_objects_grade_a_freeform_question_by_their_selected_state() {
    let (r, f) = pick_one(vec![], vec![]);
    let i = run(vec![(r, f)], json!([]), vec![]);
    let s = slide_n(&i, 0);
    let q = &s["question"];
    assert_eq!(q["kind"], "freeform");
    assert_eq!(q["choices"], json!([]));
    let sel = |o: &str, is: bool| json!({ "object_state": { "object": o, "state": "selected", "is": is } });
    assert_eq!(
        q["correct_when"],
        json!({ "all": [sel("6ChoiceOne1", false), sel("6ChoiceTwo2", false), sel("6ChoiceTri3", true)] })
    );
    assert_eq!(q["points"], 10);
    let ts = all_triggers(&s);
    // Submit where Storyline evaluated, and a disabled Submit enabled by a choice click.
    assert!(
        ts.contains(&json!({ "action": { "action": "submit_question" },
        "when": { "event": "click", "object": "6SubmitBtn1" } }))
    );
    assert!(ts.contains(&json!({
        "action": { "action": "change_state", "object": "6SubmitBtn1", "state": "normal" },
        "when": { "event": "click", "object": "6ChoiceOne1" },
        "condition": { "object_state": { "object": "6SubmitBtn1", "state": "disabled", "is": true } } })));
    // Radio buttons: a click selects the choice (3) and clears the other selected choices of
    // the group (6).
    let radio: Vec<&Value> = ts
        .iter()
        .filter(|t| t["condition"]["object_state"]["state"] == "selected")
        .collect();
    assert_eq!(radio.len(), 9);
    assert!(ts.contains(&json!({
        "action": { "action": "change_state", "object": "6ChoiceTwo2", "state": "normal" },
        "when": { "event": "click", "object": "6ChoiceOne1" },
        "condition": { "object_state": { "object": "6ChoiceTwo2", "state": "selected", "is": true } } })));
    assert!(has_note(
        &i,
        "became freeform questions graded by which of those objects are selected"
    ));
}

#[test]
fn a_choice_object_without_a_selected_state_gets_one() {
    let (r, mut f) = pick_one(vec![], vec![]);
    f["slideLayers"][0]["objects"][0]
        .as_object_mut()
        .unwrap()
        .remove("states");
    let i = run(vec![(r, f)], json!([]), vec![]);
    let s = slide_n(&i, 0);
    let o = s["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == "6ChoiceOne1")
        .unwrap();
    assert!(
        o["states"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "selected")
    );
}

#[test]
fn choices_not_on_the_slide_keep_their_kind_and_text() {
    let f = slide_file("6SlideQuest", vec![], &[]);
    let mc = interaction(
        "6Interact01",
        "multipleresponse",
        &["6NotHere001", "6NotHere002", "6NotHere003"],
        vec![answer(
            "correct",
            10.0,
            vec![equals("6NotHere001"), equals("6NotHere003")],
            vec![],
        )],
    );
    let tf = interaction(
        "6Interact02",
        "truefalse",
        &["6NotHere004", "6NotHere005"],
        vec![answer("correct", 10.0, vec![equals("6NotHere005")], vec![])],
    );
    let mut f2 = f.clone();
    f2["id"] = json!("6SlideQues2");
    let i = run(
        vec![
            (record("6SlideQuest", mc), f),
            (record("6SlideQues2", tf), f2),
        ],
        json!([]),
        vec![],
    );
    let q = &slide_n(&i, 0)["question"];
    assert_eq!(q["kind"], "multiple_response");
    assert_eq!(q["prompt"], "Pick one");
    assert_eq!(
        q["choices"],
        json!([
            { "id": "c1", "text": "Text 6NotHere001", "correct": true },
            { "id": "c2", "text": "Text 6NotHere002", "correct": false },
            { "id": "c3", "text": "Text 6NotHere003", "correct": true },
        ])
    );
    let q = &slide_n(&i, 1)["question"];
    assert_eq!(q["kind"], "true_false");
    assert_eq!(q["choices"][1]["correct"], true);
}

fn statements(ids: &[&str]) -> Value {
    Value::Array(
        ids.iter()
            .map(|s| json!({ "kind": "statement", "id": format!("statement_{s}"), "lmstext": format!("Target {s}") }))
            .collect(),
    )
}

fn pair(c: &str, s: &str) -> Value {
    json!({ "kind": "pair", "choiceid": format!("choices.choice_{c}"),
            "statementid": format!("statements.statement_{s}") })
}

fn matching_question(objects: bool) -> (Value, Value) {
    let mut it = interaction(
        "6Interact01",
        "matching",
        &["6DragOne001", "6DragTwo002"],
        vec![
            answer(
                "correct",
                10.0,
                vec![
                    pair("6DragOne001", "6DropOne001"),
                    pair("6DragTwo002", "6DropTwo002"),
                ],
                vec![],
            ),
            answer("incorrect", 0.0, vec![json!({ "kind": "other" })], vec![]),
        ],
    );
    it["statements"] = statements(&["6DropOne001", "6DropTwo002"]);
    let objs = if objects {
        let drag = |id: &str, y: i64, target: &str| {
            with(
                shape(id, (0, y, 100, 40), 1),
                "events",
                json!([{ "kind": "ondragconnect", "actions": [{ "kind": "if_action",
                    "condition": { "statement": { "kind": "compare", "operator": "eq",
                        "valuea": "$DropTargetId", "typea": "property", "valueb": target,
                        "typeb": "string" } },
                    "thenActions": [{ "kind": "hide", "objRef": { "type": "string", "value": id } }] }] }]),
            )
        };
        vec![
            drag("6DragOne001", 0, "6DropOne001"),
            drag("6DragTwo002", 100, "6DropTwo002"),
            shape("6DropOne001", (500, 0, 100, 40), 1),
            shape("6DropTwo002", (500, 100, 100, 40), 1),
        ]
    } else {
        vec![]
    };
    (
        record("6SlideQuest", it),
        slide_file("6SlideQuest", objs, &[]),
    )
}

#[test]
fn matching_without_objects_keeps_its_pairs() {
    let (r, f) = matching_question(false);
    let i = run(vec![(r, f)], json!([]), vec![]);
    let q = &slide_n(&i, 0)["question"];
    assert_eq!(q["kind"], "matching");
    assert_eq!(
        q["pairs"],
        json!([
            { "id": "p1", "left": "Text 6DragOne001", "right": "Target 6DropOne001" },
            { "id": "p2", "left": "Text 6DragTwo002", "right": "Target 6DropTwo002" },
        ])
    );
}

#[test]
fn matching_on_objects_becomes_drag_and_drop() {
    let (r, f) = matching_question(true);
    let quiz = json!([{ "kind": "quiz", "id": "q", "passPercent": 70, "scoretype": "partial",
        "sliderefs": [{ "kind": "slideref", "id": "_player.6SceneAbcde.6SlideQuest" }] }]);
    let i = run(vec![(r, f)], quiz, vec![]);
    let s = slide_n(&i, 0);
    let q = &s["question"];
    assert_eq!(q["kind"], "drag_drop");
    assert_eq!(
        q["drag_items"],
        json!([
            { "item": "6DragOne001", "target": "6DropOne001" },
            { "item": "6DragTwo002", "target": "6DropTwo002" },
        ])
    );
    assert_eq!(q["drop_targets"], json!(["6DropOne001", "6DropTwo002"]));
    // Partial scoring where the kind supports it, and the drag items carry no drag spec.
    assert_eq!(q["scoring"], "partial");
    assert!(
        s["objects"]
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o.get("drag").is_none())
    );
    // The drop triggers fire for question items, so no note about waiting drops.
    assert!(!has_note(&i, "drop triggers"));
    assert!(!has_note(&i, "M83 T7"));
}

#[test]
fn drops_outside_a_question_make_their_objects_draggable() {
    let (_, f) = matching_question(true);
    let i = run(vec![(rec("6SlideQuest", "T"), f)], json!([]), vec![]);
    let s = slide_n(&i, 0);
    let o = s["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == "6DragOne001")
        .unwrap();
    assert_eq!(o["drag"], json!({ "targets": ["6DropOne001"] }));
    assert!(!has_note(&i, "drop triggers"));
}

#[test]
fn other_types_are_graded_by_their_correct_answer() {
    let mut it = interaction(
        "6Interact01",
        "hotspot",
        &["6ChoiceOne1"],
        vec![answer("correct", 10.0, vec![equals("6ChoiceOne1")], vec![])],
    );
    it["maxpoints"] = json!(4.6);
    let f = slide_file("6SlideQuest", vec![choice("6ChoiceOne1", 0, "")], &[]);
    let i = run(vec![(record("6SlideQuest", it), f)], json!([]), vec![]);
    let q = &slide_n(&i, 0)["question"];
    assert_eq!(q["kind"], "freeform");
    assert_eq!(
        q["correct_when"],
        json!({ "object_state": { "object": "6ChoiceOne1", "state": "selected", "is": true } })
    );
    assert_eq!(q["points"], 5);
    // An unknown type whose answer names nothing on the slide is noted.
    let it = interaction(
        "6Interact01",
        "fillin",
        &[],
        vec![answer("correct", 10.0, vec![], vec![])],
    );
    let f = slide_file("6SlideQuest", vec![], &[]);
    let i = run(vec![(record("6SlideQuest", it), f)], json!([]), vec![]);
    assert!(slide_n(&i, 0).get("question").is_none());
    assert!(has_note(
        &i,
        "The question was not rebuilt: its type (fillin) has no CourseCraft match"
    ));
}

#[test]
fn feedback_layers_and_attempts_come_from_the_answers() {
    let iid = "6Interact01";
    // Three attempts: below 3 the try-again layer, from 3 on the incorrect layer.
    let wrong = vec![
        attempt_if(
            iid,
            "lt",
            3.0,
            vec![show_layer("6LayerAgain", "oncomplete")],
        ),
        attempt_if(
            iid,
            "gte",
            3.0,
            vec![show_layer("6LayerWrong", "oncomplete")],
        ),
    ];
    let right = vec![attempt_if(
        iid,
        "lte",
        3.0,
        vec![show_layer("6LayerRight", "never")],
    )];
    let (r, f) = pick_one(right, wrong);
    let i = run(vec![(r, f)], json!([]), vec![]);
    let s = slide_n(&i, 0);
    let q = &s["question"];
    assert_eq!(q["attempts"], 3);
    assert_eq!(q["correct_layer"], "6LayerRight");
    assert_eq!(q["try_again_layer"], "6LayerAgain");
    assert_eq!(q["incorrect_layer"], "6LayerWrong");
    let layer = |id: &str| {
        s["layers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["id"] == id)
            .cloned()
            .unwrap()
    };
    // `hideOthers: never` keeps the other layers up.
    assert_eq!(layer("6LayerRight")["hide_other_layers"], false);
    assert_ne!(layer("6LayerWrong")["hide_other_layers"], false);
    // Every feedback layer is now shown by the question.
    let warns: Vec<String> = i
        .course
        .validate()
        .into_iter()
        .map(|w| w.message)
        .filter(|m| m.contains("never shown"))
        .collect();
    assert!(warns.is_empty(), "{warns:?}");

    // 10000 means unlimited attempts.
    let wrong = vec![
        attempt_if(
            iid,
            "lt",
            10000.0,
            vec![show_layer("6LayerAgain", "oncomplete")],
        ),
        attempt_if(
            iid,
            "gte",
            10000.0,
            vec![show_layer("6LayerWrong", "oncomplete")],
        ),
    ];
    let (r, f) = pick_one(vec![], wrong);
    let i = run(vec![(r, f)], json!([]), vec![]);
    assert_eq!(slide_n(&i, 0)["question"]["attempts"], 0);

    // Only a final layer: one attempt, the incorrect layer.
    let wrong = vec![attempt_if(
        iid,
        "gte",
        1.0,
        vec![show_layer("6LayerWrong", "oncomplete")],
    )];
    let (r, f) = pick_one(vec![], wrong);
    let i = run(vec![(r, f)], json!([]), vec![]);
    let q = slide_n(&i, 0)["question"].clone();
    assert_eq!(q["attempts"], 1);
    assert_eq!(q["incorrect_layer"], "6LayerWrong");
    assert!(q.get("try_again_layer").is_none());
}

#[test]
fn surveys_and_slides_outside_the_quiz_are_not_scored() {
    let (r, f) = pick_one(vec![], vec![]);
    let (mut r2, mut f2) = pick_one(vec![], vec![]);
    r2["id"] = json!("6SlideQues2");
    r2["html5url"] = json!("html5/data/js/6SlideQues2.js");
    f2["id"] = json!("6SlideQues2");
    let (mut r3, mut f3) = pick_one(vec![], vec![]);
    r3["id"] = json!("6SlideQues3");
    r3["html5url"] = json!("html5/data/js/6SlideQues3.js");
    r3["interactions"][0]["issurvey"] = json!(true);
    f3["id"] = json!("6SlideQues3");
    let quiz = json!([{ "kind": "quiz", "id": "q", "passPercent": 70, "scoretype": "all",
        "sliderefs": [
            { "kind": "slideref", "id": "_player.6SceneAbcde.6SlideQuest" },
            { "kind": "slideref", "id": "_player.6SceneAbcde.6SlideQues3" },
        ] }]);
    let i = run(vec![(r, f), (r2, f2), (r3, f3)], quiz, vec![]);
    assert!(slide_n(&i, 0)["question"].get("practice").is_none());
    assert_eq!(slide_n(&i, 1)["question"]["practice"], true);
    assert_eq!(slide_n(&i, 2)["question"]["practice"], true);
    assert_eq!(course_json(&i)["quiz"]["passing_percent"], 70);
    assert!(has_note(
        &i,
        "Questions: 3 on scene slides and 0 in question banks (3 freeform)"
    ));
}

#[test]
fn the_pass_mark_is_dropped_when_no_question_was_built() {
    let f = slide_file("6SlideQuest", vec![], &[]);
    let quiz = json!([{ "kind": "quiz", "id": "q", "passPercent": 70 }]);
    let i = run(vec![(rec("6SlideQuest", "T"), f)], quiz, vec![]);
    assert!(course_json(&i).get("quiz").is_none());
    assert!(has_note(
        &i,
        "The package sets a pass mark of 70%, but no questions were imported"
    ));
}

/// A bank slide `id` with a pick-one question on its own objects.
fn bank_slide(id: &str) -> (Value, Value) {
    let (mut r, mut f) = pick_one(vec![], vec![]);
    r["id"] = json!(id);
    r["html5url"] = json!(format!("html5/data/js/{id}.js"));
    f["id"] = json!(id);
    (r, f)
}

#[test]
fn a_slide_draw_becomes_a_random_draw_over_a_question_bank() {
    let content = (
        rec("6SlideFirst", "T"),
        slide_file("6SlideFirst", vec![], &[]),
    );
    let after = (
        rec("6SlideAfter", "T"),
        slide_file("6SlideAfter", vec![], &[]),
    );
    let bank = vec![
        bank_slide("6BankOne001"),
        bank_slide("6BankTwo002"),
        bank_slide("6BankTri003"),
        // A bank slide whose question cannot be rebuilt is left out.
        (
            rec("6BankNone04", "T"),
            slide_file("6BankNone04", vec![], &[]),
        ),
    ];
    let mut none = bank[3].0.clone();
    none["interactions"] = json!([interaction("6Interact09", "fillin", &[], vec![])]);
    let mut bank = bank;
    bank[3].0 = none;
    let draws = json!([{ "kind": "slidedraw", "id": "6DrawAbcdef", "shuffle": true,
        "shufflecount": 9, "slideNumberInScene": 2,
        "exitaction": { "kind": "gotoplay", "objRef": { "type": "string",
            "value": "_player.6SceneAbcde.6SlideAfter" } },
        "sliderefs": [
            { "kind": "slideref", "id": "6BankOne001" },
            { "kind": "slideref", "id": "6BankTwo002" },
            { "kind": "slideref", "id": "6BankNone04" },
        ] }]);
    let quiz = json!([{ "kind": "quiz", "id": "q", "passPercent": 50,
        "sliderefs": [{ "kind": "slideref", "id": "_player.6SceneAbcde.6DrawAbcdef" }] }]);
    let i = run_with(vec![content, after], quiz, bank, draws);
    let c = course_json(&i);
    let slides = c["scenes"][0]["slides"].as_array().unwrap();
    assert_eq!(slides.len(), 3);
    assert_eq!(slides[1]["id"], "draw-1");
    // The count is at most the questions the bank kept.
    assert_eq!(slides[1]["draw"], json!({ "bank": "bank-1", "count": 2 }));
    let banks = c["banks"].as_array().unwrap();
    assert_eq!(banks.len(), 2);
    assert_eq!(banks[0]["slides"].as_array().unwrap().len(), 2);
    // The slide no draw names goes to a bank of its own.
    assert_eq!(banks[1]["slides"].as_array().unwrap().len(), 1);
    // The drawn questions are in the quiz through their draw; the undrawn bank is not.
    assert!(banks[0]["slides"][0]["question"].get("practice").is_none());
    assert_eq!(banks[1]["slides"][0]["question"]["practice"], true);
    assert!(has_note(
        &i,
        "Questions: 0 on scene slides and 3 in question banks"
    ));
    assert!(has_note(&i, "1 question bank slides have no question"));
    assert!(!has_note(&i, "jump elsewhere"));
}

#[test]
fn a_draw_with_no_bank_left_is_an_empty_slide() {
    let draws = json!([{ "kind": "slidedraw", "id": "6DrawAbcdef", "shuffle": false,
        "sliderefs": [{ "kind": "slideref", "id": "6Missing001" }] }]);
    let content = (
        rec("6SlideFirst", "T"),
        slide_file("6SlideFirst", vec![], &[]),
    );
    let i = run_with(vec![content], json!([]), vec![], draws);
    let c = course_json(&i);
    let slides = c["scenes"][0]["slides"].as_array().unwrap();
    assert_eq!(slides.len(), 2);
    assert!(slides[1].get("draw").is_none());
    assert!(has_note(&i, "1 random draws have no question bank slide"));
}

#[test]
fn hostile_questions_never_break_the_course() {
    // Too many choices, unknown answers, numbers that are not numbers, a layer that is missing.
    let many: Vec<String> = (0..70).map(|n| format!("6Choice{n:04}")).collect();
    let refs: Vec<&str> = many.iter().map(String::as_str).collect();
    let big = interaction("6Interact01", "multiplechoice", &refs, vec![]);
    let mut odd = interaction(
        "6Interact02",
        "multiplechoice",
        &["6ChoiceOne1", "6ChoiceTwo2"],
        vec![answer(
            "correct",
            f64::MAX,
            vec![equals("6ChoiceNone"), json!(7), json!({ "kind": "equals" })],
            vec![
                attempt_if(
                    "6Interact02",
                    "lt",
                    -5.0,
                    vec![show_layer("6NoSuchLyr", "never")],
                ),
                json!("x"),
            ],
        )],
    );
    odd["maxpoints"] = json!("NaN");
    odd["answers"].as_array_mut().unwrap().push(json!(3));
    let survey = with(
        interaction(
            "6Interact03",
            "multiplechoice",
            &["6ChoiceOne1", "6ChoiceTwo2"],
            vec![],
        ),
        "issurvey",
        json!(true),
    );
    let objs = || {
        vec![
            choice("6ChoiceOne1", 0, "A"),
            choice("6ChoiceTwo2", 100, "B"),
        ]
    };
    let mut slides = Vec::new();
    for (n, it) in [big, odd, survey].into_iter().enumerate() {
        let id = format!("6SlideQue{n:02}");
        let mut r = record(&id, it);
        r["interactions"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "type": 5 }));
        slides.push((r, slide_file(&id, objs(), &[])));
    }
    let i = run(
        slides,
        json!([{ "scoretype": 4, "sliderefs": "x" }]),
        vec![],
    );
    let c = course_json(&i);
    assert!(c["scenes"][0]["slides"][0].get("question").is_none());
    assert!(has_note(&i, "it has more than 64 choices"));
    assert!(
        c["scenes"][0]["slides"][1].get("question").is_some() || has_note(&i, "was not rebuilt")
    );
    // A survey with no correct answer is answered by picking anything, and is not scored.
    let q = &c["scenes"][0]["slides"][2]["question"];
    assert_eq!(q["practice"], true);
    assert!(q["correct_when"]["any"].is_array());
    assert!(has_note(&i, "questions past the first on the slide"));
}

/// A choice card drawn as a `stategroup` of two shapes (an interactive group).
fn card(id: &str, y: i64) -> Value {
    json!({ "kind": "stategroup", "id": id, "xPos": 100, "yPos": y, "width": 200, "height": 50,
        "actionstates": [{ "kind": "state", "name": "_default" }],
        "objects": [shape(&format!("{id}a"), (0, 0, 200, 50), 1),
                    shape(&format!("{id}b"), (0, 0, 20, 20), 1)] })
}

#[test]
fn drag_cards_that_cannot_be_dragged_give_way_to_a_matching_list_in_their_place() {
    let (r, mut f) = matching_question(false);
    f["slideLayers"][0]["objects"] = json!([
        card("6DragOne001", 100),
        card("6DragTwo002", 200),
        shape("6DropOne001", (600, 100, 100, 40), 1),
        shape("6DropTwo002", (600, 200, 100, 40), 1),
    ]);
    let i = run(vec![(r, f)], json!([]), vec![]);
    let s = slide_n(&i, 0);
    let q = &s["question"];
    assert_eq!(q["kind"], "matching");
    // The list sits where the cards were, with no prompt of its own (the slide shows it).
    assert_eq!(
        q["frame"],
        json!({ "x": 100.0, "y": 100.0, "w": 200.0, "h": 150.0 })
    );
    assert_eq!(q["prompt"], "");
    // The cards start hidden; the drop targets stay as labels.
    let groups = s["groups"].as_array().unwrap();
    for g in ["6DragOne001", "6DragTwo002"] {
        let rec = groups.iter().find(|r| r["id"] == g).unwrap();
        assert_eq!(rec["initial_state"], "hidden", "{rec}");
    }
    let drop = s["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == "6DropOne001")
        .unwrap();
    assert_ne!(drop["initial_state"], "hidden");
    assert!(has_note(
        &i,
        "the items are hidden and the player shows a matching list in their place"
    ));
}

#[test]
fn a_radio_choice_clicked_again_stays_selected() {
    let (r, f) = pick_one(vec![], vec![]);
    let i = run(vec![(r, f)], json!([]), vec![]);
    let ts = all_triggers(&slide_n(&i, 0));
    let sel = |o: &str, is: bool| json!({ "object_state": { "object": o, "state": "selected", "is": is } });
    // A click selects the choice first, then clears the others.
    let first = ts
        .iter()
        .position(|t| {
            t["when"] == json!({ "event": "click", "object": "6ChoiceOne1" })
                && t["action"]["object"] == "6ChoiceOne1"
        })
        .unwrap();
    let clear = ts
        .iter()
        .position(|t| {
            t["when"] == json!({ "event": "click", "object": "6ChoiceOne1" })
                && t["action"]["object"] == "6ChoiceTwo2"
        })
        .unwrap();
    assert!(first < clear);
    assert_eq!(ts[first]["condition"], sel("6ChoiceOne1", false));
    assert!(ts.contains(&json!({
        "action": { "action": "change_state", "object": "6ChoiceOne1", "state": "selected" },
        "when": { "event": "state_changes", "object": "6ChoiceOne1", "to": "normal" },
        "condition": { "all": [sel("6ChoiceTwo2", false), sel("6ChoiceTri3", false)] } })));
}

#[test]
fn submit_is_kept_when_the_slide_is_near_the_trigger_limit() {
    let (r, mut f) = pick_one(vec![], vec![]);
    // 1,995 triggers of the author's own on the Submit button's neighbour.
    let hides: Vec<Value> = (0..1_995)
        .map(|_| json!({ "kind": "hide", "objRef": { "type": "string", "value": "6ChoiceOne1" } }))
        .collect();
    let busy = with(
        shape("6BusyButton", (700, 0, 50, 50), 1),
        "events",
        json!([{ "kind": "onrelease", "actions": hides }]),
    );
    f["slideLayers"][0]["objects"]
        .as_array_mut()
        .unwrap()
        .push(busy);
    let i = run(vec![(r, f)], json!([]), vec![]);
    let ts = all_triggers(&slide_n(&i, 0));
    assert_eq!(ts.len(), 2_000);
    assert!(
        ts.iter()
            .any(|t| t["action"]["action"] == "submit_question")
    );
    assert!(has_note(&i, "question triggers were left out"));
}

#[test]
fn lte_attempts_and_surveys_drawn_by_the_player() {
    let iid = "6Interact01";
    let wrong = vec![
        attempt_if(
            iid,
            "lte",
            1.0,
            vec![show_layer("6LayerAgain", "oncomplete")],
        ),
        attempt_if(
            iid,
            "gt",
            1.0,
            vec![show_layer("6LayerWrong", "oncomplete")],
        ),
    ];
    let (r, f) = pick_one(vec![], wrong);
    let i = run(vec![(r, f)], json!([]), vec![]);
    // `lte 1` is `lt 2`: two attempts.
    assert_eq!(slide_n(&i, 0)["question"]["attempts"], 2);

    let survey = |ty: &str| {
        with(
            interaction("6Interact02", ty, &["6NotHere001", "6NotHere002"], vec![]),
            "issurvey",
            json!(true),
        )
    };
    let f1 = slide_file("6SlideQuest", vec![], &[]);
    let f2 = slide_file("6SlideQues2", vec![], &[]);
    let i = run(
        vec![
            (record("6SlideQuest", survey("multiplechoice")), f1),
            (record("6SlideQues2", survey("multipleresponse")), f2),
        ],
        json!([]),
        vec![],
    );
    let q = &slide_n(&i, 0)["question"];
    assert_eq!(q["kind"], "likert");
    let q = &slide_n(&i, 1)["question"];
    assert_eq!(q["kind"], "multiple_response");
    assert_eq!(q["practice"], true);
    assert!(
        q["choices"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["correct"] == true)
    );
}
