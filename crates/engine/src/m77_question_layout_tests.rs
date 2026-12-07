//! Free question layout commands: each one undo step, bad input refused, links cleared on delete.

use serde_json::{Value as Json, json};

use crate::Session;

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn session() -> (Session, String, String) {
    let mut s = Session::blank("Layout");
    ok(
        &mut s,
        "question.insert",
        json!({ "slide": "slide1", "kind": "multiple_choice" }),
    );
    let text = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": { "type": "text", "text": "Alpha" },
            "frame": { "x": 100, "y": 300, "w": 400, "h": 60 }
        }),
    )["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let shape = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": { "type": "shape", "shape": "rectangle", "fill": "#FF0000" },
            "frame": { "x": 10, "y": 10, "w": 100, "h": 80 }
        }),
    )["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    (s, text, shape)
}

fn question(s: &Session) -> coursecraft_course::Question {
    s.course
        .slide("slide1")
        .and_then(|sl| sl.question.clone())
        .expect("question")
}

fn first_choice(s: &Session) -> String {
    question(s).choices[0].id.clone()
}

#[test]
fn set_choice_frame_is_one_undo_step_and_null_clears_it() {
    let (mut s, _, _) = session();
    let id = first_choice(&s);
    let before = s.course.clone();
    let steps = s.undo_len();
    ok(
        &mut s,
        "question.set_choice_frame",
        json!({ "slide": "slide1", "choice": id, "frame": { "x": 50, "y": 60, "w": 300, "h": 40 } }),
    );
    assert_eq!(s.undo_len(), steps + 1);
    let f = question(&s).choices[0].frame.expect("frame");
    assert_eq!((f.x, f.y, f.w, f.h), (50.0, 60.0, 300.0, 40.0));
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
    ok(
        &mut s,
        "question.set_choice_frame",
        json!({ "slide": "slide1", "choice": id, "frame": { "x": 50, "y": 60, "w": 300, "h": 40 } }),
    );
    ok(
        &mut s,
        "question.set_choice_frame",
        json!({ "slide": "slide1", "choice": id, "frame": null }),
    );
    assert!(question(&s).choices[0].frame.is_none());
}

#[test]
fn bad_frames_and_unknown_choices_are_refused() {
    let (mut s, _, _) = session();
    let id = first_choice(&s);
    let before = s.course.clone();
    for frame in [
        json!({ "x": 0, "y": 0, "w": 0, "h": 40 }),
        json!({ "x": 1e9, "y": 0, "w": 10, "h": 40 }),
        json!({ "x": 0, "y": 0, "w": -5, "h": 40 }),
    ] {
        assert!(
            s.execute(
                "question.set_choice_frame",
                &json!({ "slide": "slide1", "choice": id, "frame": frame })
            )
            .is_err()
        );
    }
    assert!(
        s.execute(
            "question.set_choice_frame",
            &json!({ "slide": "slide1", "choice": "nope", "frame": { "x": 0, "y": 0, "w": 10, "h": 10 } })
        )
        .is_err()
    );
    assert_eq!(s.course, before);
}

#[test]
fn set_prompt_frame_round_trips_through_undo() {
    let (mut s, _, _) = session();
    let before = s.course.clone();
    ok(
        &mut s,
        "question.set_prompt_frame",
        json!({ "slide": "slide1", "frame": { "x": 20, "y": 30, "w": 500, "h": 70 } }),
    );
    assert!(question(&s).prompt_frame.is_some());
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
}

#[test]
fn set_choice_object_takes_text_and_button_only_and_not_twice() {
    let (mut s, text, shape) = session();
    let id = first_choice(&s);
    let second = question(&s).choices[1].id.clone();
    assert!(
        s.execute(
            "question.set_choice_object",
            &json!({ "slide": "slide1", "choice": id, "object": shape })
        )
        .is_err()
    );
    assert!(
        s.execute(
            "question.set_choice_object",
            &json!({ "slide": "slide1", "choice": id, "object": "missing" })
        )
        .is_err()
    );
    let before = s.course.clone();
    ok(
        &mut s,
        "question.set_choice_object",
        json!({ "slide": "slide1", "choice": id, "object": text }),
    );
    assert_eq!(
        question(&s).choices[0].object.as_deref(),
        Some(text.as_str())
    );
    // The same object on a second choice breaks validation, so it is refused.
    assert!(
        s.execute(
            "question.set_choice_object",
            &json!({ "slide": "slide1", "choice": second, "object": text })
        )
        .is_err()
    );
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, before);
}

#[test]
fn reset_layout_clears_everything_in_one_step() {
    let (mut s, text, _) = session();
    let id = first_choice(&s);
    ok(
        &mut s,
        "question.set_choice_frame",
        json!({ "slide": "slide1", "choice": id, "frame": { "x": 50, "y": 60, "w": 300, "h": 40 } }),
    );
    ok(
        &mut s,
        "question.set_prompt_frame",
        json!({ "slide": "slide1", "frame": { "x": 20, "y": 30, "w": 500, "h": 70 } }),
    );
    ok(
        &mut s,
        "question.set_choice_object",
        json!({ "slide": "slide1", "choice": id, "object": text }),
    );
    let placed = s.course.clone();
    ok(
        &mut s,
        "question.reset_layout",
        json!({ "slide": "slide1" }),
    );
    let q = question(&s);
    assert!(q.prompt_frame.is_none());
    assert!(
        q.choices
            .iter()
            .all(|c| c.frame.is_none() && c.object.is_none())
    );
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, placed);
}

#[test]
fn deleting_a_choice_object_clears_the_link_in_the_same_step() {
    let (mut s, text, _) = session();
    let id = first_choice(&s);
    ok(
        &mut s,
        "question.set_choice_object",
        json!({ "slide": "slide1", "choice": id, "object": text }),
    );
    let linked = s.course.clone();
    ok(
        &mut s,
        "object.delete",
        json!({ "slide": "slide1", "object": text }),
    );
    assert!(question(&s).choices[0].object.is_none());
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(s.course, linked);
}

#[test]
fn duplicating_a_slide_follows_the_choice_object_to_its_copy() {
    let (mut s, text, _) = session();
    let id = first_choice(&s);
    ok(
        &mut s,
        "question.set_choice_object",
        json!({ "slide": "slide1", "choice": id, "object": text }),
    );
    let copy = ok(&mut s, "slide.duplicate", json!({ "slide": "slide1" }));
    let copy_id = copy["id"].as_str().unwrap_or_default().to_owned();
    let slide = s.course.slide(&copy_id).expect("copy");
    let object = slide
        .question
        .as_ref()
        .and_then(|q| q.choices[0].object.clone())
        .expect("object kept");
    assert!(
        slide.object(&object).is_some(),
        "points at the copy's own object"
    );
}

#[test]
fn layout_commands_refuse_a_question_without_choices_to_place() {
    let mut s = Session::blank("Fill");
    ok(
        &mut s,
        "question.insert",
        json!({ "slide": "slide1", "kind": "fill_in" }),
    );
    assert!(
        s.execute(
            "question.set_prompt_frame",
            &json!({ "slide": "slide1", "frame": { "x": 0, "y": 0, "w": 10, "h": 10 } })
        )
        .is_err()
    );
}
