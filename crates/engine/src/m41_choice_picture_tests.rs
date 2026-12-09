//! M41 task 12: `question.set_choice_picture` set, clear, undo and hostile input.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::Session;
use coursecraft_course::ChoicePicture;
use serde_json::{Value as Json, json};

fn ok(s: &mut Session, id: &str, p: Json) -> Json {
    s.execute(id, &p)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn session(kind: &str) -> Session {
    let mut s = Session::blank("M41 pictures");
    let choices = if kind == "true_false" {
        json!([
            { "id": "t", "text": "True", "correct": true },
            { "id": "f", "text": "False" }
        ])
    } else {
        json!([
            { "id": "a", "text": "Alpha", "correct": true },
            { "id": "b", "text": "Beta" }
        ])
    };
    ok(
        &mut s,
        "question.set",
        json!({ "slide": "slide1", "question": {
            "kind": kind, "prompt": "Which?", "choices": choices, "points": 1
        } }),
    );
    s
}

fn picture(s: &Session, index: usize) -> Option<ChoicePicture> {
    s.course.scenes[0].slides[0]
        .question
        .as_ref()
        .expect("question")
        .choices[index]
        .picture
        .clone()
}

#[test]
fn set_choice_picture_sets_clears_and_undoes_in_one_step_each() {
    let mut s = session("multiple_choice");
    let before = s.course.clone();
    ok(
        &mut s,
        "question.set_choice_picture",
        json!({ "slide": "slide1", "choice": "a", "src": "apple.png", "alt": "A red apple" }),
    );
    assert_eq!(
        picture(&s, 0),
        Some(ChoicePicture {
            src: "apple.png".into(),
            alt: "A red apple".into()
        })
    );
    assert!(picture(&s, 1).is_none());
    s.undo().unwrap();
    assert_eq!(s.course, before, "one undo restores the course");
    s.redo().unwrap();
    assert!(picture(&s, 0).is_some());

    // A new alt text keeps the picture; the alt defaults to empty.
    ok(
        &mut s,
        "question.set_choice_picture",
        json!({ "slide": "slide1", "choice": "a", "src": "apple.png", "alt": "Green" }),
    );
    assert_eq!(picture(&s, 0).expect("picture").alt, "Green");
    ok(
        &mut s,
        "question.set_choice_picture",
        json!({ "slide": "slide1", "choice": "b", "src": "pear.svg" }),
    );
    assert_eq!(picture(&s, 1).expect("picture").alt, "");

    // null clears.
    ok(
        &mut s,
        "question.set_choice_picture",
        json!({ "slide": "slide1", "choice": "a", "src": null }),
    );
    assert!(picture(&s, 0).is_none());
    s.undo().unwrap();
    assert_eq!(picture(&s, 0).expect("picture").alt, "Green");
}

#[test]
fn set_choice_picture_refuses_hostile_input_and_leaves_the_course_alone() {
    let mut s = session("multiple_choice");
    let before = s.course.clone();
    let long = "x".repeat(coursecraft_course::CHOICE_PICTURE_MAX_ALT + 1);
    for params in [
        json!({ "slide": "slide1", "choice": "a", "src": "../evil.png" }),
        json!({ "slide": "slide1", "choice": "a", "src": "/abs.png" }),
        json!({ "slide": "slide1", "choice": "a", "src": "dir\\x.png" }),
        json!({ "slide": "slide1", "choice": "a", "src": "" }),
        json!({ "slide": "slide1", "choice": "a", "src": "   " }),
        json!({ "slide": "slide1", "choice": "a", "src": "notes.txt" }),
        json!({ "slide": "slide1", "choice": "a", "src": "a.png", "alt": long }),
        json!({ "slide": "slide1", "choice": "a", "alt": "orphan alt" }),
        json!({ "slide": "slide1", "choice": "a" }),
        json!({ "slide": "slide1", "choice": "a", "src": 7 }),
        json!({ "slide": "slide1", "choice": "nope", "src": "a.png" }),
        json!({ "slide": "nope", "choice": "a", "src": "a.png" }),
        json!({ "slide": "slide1", "src": "a.png" }),
        json!({ "choice": "a", "src": "a.png" }),
    ] {
        assert!(
            s.execute("question.set_choice_picture", &params).is_err(),
            "{params} should be refused"
        );
        assert_eq!(s.course, before, "{params} changed the course");
    }
}

#[test]
fn set_choice_picture_works_for_true_false_and_is_refused_for_other_kinds() {
    let mut s = session("true_false");
    ok(
        &mut s,
        "question.set_choice_picture",
        json!({ "slide": "slide1", "choice": "t", "src": "yes.png", "alt": "Tick" }),
    );
    assert!(picture(&s, 0).is_some());

    let mut s = session("multiple_choice");
    ok(
        &mut s,
        "question.set_kind",
        json!({ "slide": "slide1", "kind": "sequence" }),
    );
    let before = s.course.clone();
    assert!(
        s.execute(
            "question.set_choice_picture",
            &json!({ "slide": "slide1", "choice": "a", "src": "a.png" })
        )
        .is_err()
    );
    assert_eq!(s.course, before);
}

#[test]
fn changing_to_a_kind_without_answer_rows_drops_the_pictures_in_the_same_undo_step() {
    let mut s = session("multiple_choice");
    ok(
        &mut s,
        "question.set_choice_picture",
        json!({ "slide": "slide1", "choice": "a", "src": "apple.png", "alt": "Apple" }),
    );
    ok(
        &mut s,
        "question.set_kind",
        json!({ "slide": "slide1", "kind": "sequence" }),
    );
    assert!(picture(&s, 0).is_none());
    s.undo().unwrap();
    assert!(picture(&s, 0).is_some(), "undo brings the picture back");
}
