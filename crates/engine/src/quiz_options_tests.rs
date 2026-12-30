//! Commands for quiz options: draws, quizzes with their own results slide, settings and
//! defaults for new questions.

use serde_json::{Value as Json, json};

use crate::Session;

fn session() -> Session {
    let question = |id: &str| {
        json!({ "id": id, "title": id, "objects": [],
            "question": { "kind": "multiple_choice", "prompt": "P", "points": 10,
                "choices": [{ "id": "a", "text": "A", "correct": true },
                    { "id": "b", "text": "B" }] } })
    };
    let course = json!({ "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "Sc",
            "slides": [question("a1"), question("a2"), question("a3")] }],
        "banks": [
            { "id": "bank", "title": "Bank",
              "slides": [question("q1"), question("q2"), question("q3")] },
            { "id": "other", "title": "Other", "slides": [question("o1")] }] });
    let mut session = Session::blank("C");
    session.course = serde_json::from_value(course).expect("course");
    session
}

#[track_caller]
fn ok(s: &mut Session, id: &str, params: Json) -> Json {
    s.execute(id, &params)
        .unwrap_or_else(|error| panic!("{id}: {error}"))
}

#[track_caller]
fn refused(s: &mut Session, id: &str, params: Json) {
    let before = s.course.clone();
    assert!(s.execute(id, &params).is_err(), "{id} {params}");
    assert_eq!(s.course, before, "{id} left a change behind");
}

#[test]
fn a_draw_takes_and_forgets_its_lists() {
    let mut s = session();
    let id = ok(
        &mut s,
        "draw.insert",
        json!({ "bank": "bank", "count": 2, "always": ["q1"] }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let draw = |s: &Session| {
        s.course
            .slide(&id)
            .and_then(|sl| sl.draw.clone())
            .expect("draw")
    };
    ok(
        &mut s,
        "draw.update",
        json!({ "slide": id, "never": ["q2"] }),
    );
    assert_eq!(draw(&s).always, ["q1"]);
    assert_eq!(draw(&s).never, ["q2"]);
    s.undo().expect("undo");
    assert!(draw(&s).never.is_empty());
    s.redo().expect("redo");
    // A bank slide that goes is forgotten by the draw.
    ok(&mut s, "draw.update", json!({ "slide": id, "count": 1 }));
    ok(&mut s, "bank.remove_slide", json!({ "slide": "q2" }));
    assert!(draw(&s).never.is_empty());
    // Another bank has other questions.
    ok(
        &mut s,
        "draw.update",
        json!({ "slide": id, "bank": "other" }),
    );
    assert!(draw(&s).always.is_empty());
    refused(
        &mut s,
        "draw.insert",
        json!({ "bank": "bank", "count": 1, "always": ["nope"] }),
    );
}

#[test]
fn quiz_settings_change_one_at_a_time() {
    let mut s = session();
    refused(&mut s, "course.set_quiz", json!({ "time_limit_s": 60 }));
    ok(
        &mut s,
        "course.set_quiz",
        json!({ "passing_percent": 70, "time_limit_s": 600, "review_hide_correct": true }),
    );
    ok(&mut s, "course.set_quiz", json!({ "passing_percent": 60 }));
    let quiz = s.course.quiz.expect("quiz");
    assert_eq!(quiz.passing_percent, 60);
    assert_eq!(quiz.time_limit_s, Some(600));
    assert!(quiz.review_hide_correct);
    ok(&mut s, "course.set_quiz", json!({ "time_limit_s": null }));
    assert_eq!(s.course.quiz.expect("quiz").time_limit_s, None);
    refused(&mut s, "course.set_quiz", json!({ "time_limit_s": 5 }));
    refused(&mut s, "course.set_quiz", json!({ "passing_percent": 101 }));
}

#[test]
fn a_results_slide_gets_its_own_quiz() {
    let mut s = session();
    let made = ok(
        &mut s,
        "results.insert",
        json!({ "after": "a2", "questions": ["a1", "a2"], "title": "First",
            "passing_percent": 50 }),
    );
    let quiz = made["quiz"].as_str().expect("quiz").to_owned();
    let slide = made["slide"].as_str().expect("slide").to_owned();
    assert_eq!(s.course.quiz, None, "the course-wide quiz is not touched");
    let set = s.course.quiz_set(&quiz).expect("set").clone();
    assert_eq!(set.slide, slide);
    assert_eq!(set.settings.passing_percent, 50);
    let text = serde_json::to_string(s.course.slide(&slide).expect("slide")).expect("json");
    assert!(text.contains("%Quiz.ScorePercent%"), "{text}");
    assert!(!text.contains("%Course.Score"), "{text}");

    refused(
        &mut s,
        "quiz.insert",
        json!({ "slide": slide, "questions": ["a3"] }),
    );
    ok(
        &mut s,
        "quiz.update",
        json!({ "quiz": quiz, "questions": ["a1"], "review_only_wrong": true }),
    );
    refused(
        &mut s,
        "quiz.update",
        json!({ "quiz": quiz, "questions": [] }),
    );
    refused(
        &mut s,
        "quiz.update",
        json!({ "quiz": quiz, "questions": [slide] }),
    );
    let set = s.course.quiz_set(&quiz).expect("set").clone();
    assert_eq!(set.questions, ["a1"]);
    assert_eq!(set.settings.passing_percent, 50);
    assert!(set.settings.review_only_wrong);
    // Deleting its results slide deletes the quiz, and undo brings both back.
    ok(&mut s, "slide.delete", json!({ "slide": slide }));
    assert!(s.course.quizzes.is_empty());
    s.undo().expect("undo");
    assert_eq!(s.course.quizzes.len(), 1);
    ok(&mut s, "quiz.delete", json!({ "quiz": quiz }));
    assert!(s.course.quizzes.is_empty());
    refused(&mut s, "quiz.delete", json!({ "quiz": quiz }));
}

#[test]
fn new_questions_start_with_the_course_defaults() {
    let mut s = session();
    ok(
        &mut s,
        "course.set_question_defaults",
        json!({ "points": 4, "penalty": 1, "attempts": 3, "shuffle": true }),
    );
    let id = ok(&mut s, "bank.add_question", json!({ "bank": "bank" }))["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let q = s
        .course
        .slide(&id)
        .and_then(|sl| sl.question.clone())
        .expect("question");
    assert_eq!(
        (q.points, q.penalty, q.attempts, q.shuffle),
        (4, 1, 3, true)
    );
    // A survey has no score and no choices to shuffle.
    let id = ok(
        &mut s,
        "bank.add_question",
        json!({ "bank": "bank", "kind": "essay" }),
    )["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let q = s
        .course
        .slide(&id)
        .and_then(|sl| sl.question.clone())
        .expect("question");
    assert_eq!((q.penalty, q.shuffle), (0, false));
    ok(
        &mut s,
        "course.set_question_defaults",
        json!({ "points": null, "penalty": null, "attempts": null, "shuffle": null }),
    );
    assert!(s.course.question_defaults.is_default());
    refused(
        &mut s,
        "course.set_question_defaults",
        json!({ "penalty": 1001 }),
    );
}

#[test]
fn converted_and_outlined_questions_take_the_course_defaults() {
    let mut s = Session::blank("C");
    ok(
        &mut s,
        "course.set_question_defaults",
        json!({ "points": 4, "penalty": 1, "attempts": 3, "shuffle": true }),
    );
    ok(
        &mut s,
        "question.convert_slide",
        json!({ "slide": "slide1", "type": "custom" }),
    );
    let q = s
        .course
        .slide("slide1")
        .and_then(|sl| sl.question.clone())
        .expect("question");
    // A custom question has no choices to shuffle.
    assert_eq!(
        (q.points, q.penalty, q.attempts, q.shuffle),
        (4, 1, 3, false)
    );

    ok(
        &mut s,
        "course.import_outline",
        json!({ "outline": { "scenes": [{ "title": "S", "slides": [{ "title": "Quiz",
            "question": { "prompt": "P", "choices": [
                { "text": "A", "correct": true }, { "text": "B" }] } }] }] } }),
    );
    let q = s
        .course
        .slides()
        .filter_map(|sl| sl.question.as_ref())
        .find(|q| q.prompt == "P")
        .expect("question");
    assert_eq!(
        (q.points, q.penalty, q.attempts, q.shuffle),
        (4, 1, 3, true)
    );
}

fn many_session() -> Session {
    let choice_question = |extra: Json| {
        let mut question = json!({ "kind": "multiple_choice", "prompt": "P", "points": 10,
            "choices": [{ "id": "a", "text": "A", "correct": true },
                { "id": "b", "text": "B" }] });
        if let Some(extra) = extra.as_object()
            && let Some(question) = question.as_object_mut()
        {
            for (key, value) in extra {
                question.insert(key.clone(), value.clone());
            }
        }
        question
    };
    let slide = |id: &str, question: Json| json!({ "id": id, "title": id, "objects": [], "question": question });
    let course = json!({
        "schema_version": 1, "id": "c", "title": "C",
        "scenes": [{ "id": "sc", "title": "Sc", "slides": [
            slide("a1", choice_question(json!({}))),
            slide("a2", choice_question(json!({}))),
            slide("essay1", json!({ "kind": "essay", "prompt": "E", "choices": [] })),
            slide("practice1", choice_question(json!({ "practice": true }))),
            { "id": "plain", "title": "Plain", "objects": [] },
        ] }],
        "banks": [{ "id": "bank", "title": "Bank", "slides": [
            slide("b1", choice_question(json!({}))),
            slide("b2", choice_question(json!({})))
        ] }]
    });
    let mut session = Session::blank("C");
    session.course = serde_json::from_value(course).expect("course");
    session
}

#[test]
fn many_questions_change_together_in_one_undo_step_and_report_skips() {
    let mut s = many_session();
    let before = s.course.clone();
    let depth = s.undo_len();
    let result = ok(
        &mut s,
        "question.set_many",
        json!({
            "slides": ["a1", "a2", "essay1", "practice1", "plain", "b1"],
            "points": 5,
            "penalty": 2,
            "attempts": 3,
            "shuffle": true,
            "time_limit_s": 90,
        }),
    );
    assert_eq!(result["changed"], json!(5));
    let skipped = result["skipped"].as_array().expect("skipped array");
    assert_eq!(skipped.len(), 11, "{skipped:?}");
    assert!(skipped.iter().all(|entry| {
        entry["slide"].is_string()
            && entry["setting"].is_string()
            && entry["reason"]
                .as_str()
                .is_some_and(|reason| !reason.is_empty())
    }));
    let has_skip = |slide: &str, setting: &str| {
        skipped
            .iter()
            .any(|entry| entry["slide"] == slide && entry["setting"] == setting)
    };
    for setting in ["points", "penalty", "attempts", "shuffle"] {
        assert!(has_skip("essay1", setting), "essay1 {setting}");
    }
    for setting in ["points", "penalty"] {
        assert!(has_skip("practice1", setting), "practice1 {setting}");
    }
    for setting in ["points", "penalty", "attempts", "shuffle", "time_limit_s"] {
        assert!(has_skip("plain", setting), "plain {setting}");
    }
    for id in ["a1", "a2", "b1"] {
        let q = s
            .course
            .play_slide(id)
            .and_then(|slide| slide.question.as_ref())
            .expect("question");
        assert_eq!(
            (q.points, q.penalty, q.attempts, q.shuffle, q.time_limit_s),
            (5, 2, 3, true, Some(90)),
            "{id}"
        );
    }
    let essay = s
        .course
        .play_slide("essay1")
        .and_then(|slide| slide.question.as_ref())
        .expect("essay");
    assert_eq!(
        (
            essay.points,
            essay.penalty,
            essay.attempts,
            essay.shuffle,
            essay.time_limit_s
        ),
        (10, 0, 1, false, Some(90))
    );
    let practice = s
        .course
        .play_slide("practice1")
        .and_then(|slide| slide.question.as_ref())
        .expect("practice");
    assert_eq!(
        (
            practice.points,
            practice.penalty,
            practice.attempts,
            practice.shuffle,
            practice.time_limit_s
        ),
        (10, 0, 3, true, Some(90))
    );
    let b2 = s
        .course
        .play_slide("b2")
        .and_then(|slide| slide.question.as_ref())
        .expect("b2");
    assert_eq!((b2.points, b2.attempts, b2.time_limit_s), (10, 1, None));
    assert_eq!(s.undo_len(), depth + 1, "one undo step");
    s.undo().expect("undo");
    assert_eq!(s.course, before, "undo restores every slide exactly");
    s.redo().expect("redo");
    assert_eq!(
        s.course
            .play_slide("b1")
            .and_then(|slide| slide.question.as_ref())
            .map(|q| (q.points, q.penalty, q.attempts, q.shuffle, q.time_limit_s)),
        Some((5, 2, 3, true, Some(90)))
    );
}

#[test]
fn many_questions_refuse_bad_input_without_changing_anything() {
    let mut s = many_session();
    for params in [
        json!({ "slides": ["a1", "nope"], "points": 3 }),
        json!({ "slides": ["a1"] }),
        json!({ "slides": [], "points": 3 }),
        json!({ "slides": "a1", "points": 3 }),
        json!({ "slides": ["a1"], "points": null }),
        json!({ "slides": ["a1"], "points": -1 }),
        json!({ "slides": ["a1"], "points": 1.5 }),
        json!({ "slides": ["a1"], "points": "5" }),
        json!({ "slides": ["a1"], "points": 1_000_001 }),
        json!({ "slides": ["a1"], "penalty": 1001 }),
        json!({ "slides": ["a1"], "penalty": null }),
        json!({ "slides": ["a1"], "attempts": 101 }),
        json!({ "slides": ["a1"], "attempts": null }),
        json!({ "slides": ["a1"], "shuffle": "yes" }),
        json!({ "slides": ["a1"], "shuffle": null }),
        json!({ "slides": ["a1"], "time_limit_s": 9 }),
        json!({ "slides": ["a1"], "time_limit_s": 86_401 }),
        json!({ "slides": ["a1"], "time_limit_s": "60" }),
    ] {
        refused(&mut s, "question.set_many", params);
    }
}

#[test]
fn many_questions_accept_limits_and_write_nothing_when_unchanged() {
    let mut s = many_session();
    let result = ok(
        &mut s,
        "question.set_many",
        json!({
            "slides": ["a1", "a1"],
            "points": 1_000_000,
            "penalty": 1000,
            "attempts": 100,
            "shuffle": true,
            "time_limit_s": 86_400,
        }),
    );
    assert_eq!(result["changed"], json!(1));
    assert_eq!(result["skipped"], json!([]));
    let q = s
        .course
        .play_slide("a1")
        .and_then(|slide| slide.question.as_ref())
        .expect("a1");
    assert_eq!(
        (q.points, q.penalty, q.attempts, q.shuffle, q.time_limit_s),
        (1_000_000, 1000, 100, true, Some(86_400))
    );
    assert!(s.course.first_error().is_none());
    ok(
        &mut s,
        "question.set_many",
        json!({ "slides": ["a1"], "time_limit_s": 10, "attempts": 0 }),
    );
    let q = s
        .course
        .play_slide("a1")
        .and_then(|slide| slide.question.as_ref())
        .expect("a1");
    assert_eq!((q.attempts, q.time_limit_s), (0, Some(10)));
    ok(
        &mut s,
        "question.set_many",
        json!({ "slides": ["a1"], "time_limit_s": null }),
    );
    assert_eq!(
        s.course
            .play_slide("a1")
            .and_then(|slide| slide.question.as_ref())
            .and_then(|q| q.time_limit_s),
        None
    );
    let depth = s.undo_len();
    let result = ok(
        &mut s,
        "question.set_many",
        json!({ "slides": ["a1"], "points": 1_000_000, "shuffle": true }),
    );
    assert_eq!(result["changed"], json!(0));
    assert_eq!(s.undo_len(), depth, "no change makes no undo step");
    let result = ok(
        &mut s,
        "question.set_many",
        json!({ "slides": ["plain", "essay1"], "points": 4 }),
    );
    assert_eq!(result["changed"], json!(0));
    assert_eq!(result["skipped"].as_array().map(Vec::len), Some(2));
    assert_eq!(s.undo_len(), depth, "only skipped changes nothing");
}

#[test]
fn many_questions_skips_points_on_per_answer_questions_but_keeps_penalty() {
    let mut s = many_session();
    {
        let q = s
            .course
            .slide_mut("a2")
            .and_then(|slide| slide.question.as_mut())
            .expect("a2");
        q.set_scoring(coursecraft_course::Scoring::PerAnswer);
    }
    let result = ok(
        &mut s,
        "question.set_many",
        json!({ "slides": ["a1", "a2"], "points": 25 }),
    );
    assert_eq!(result["changed"], json!(1));
    let skipped = result["skipped"].as_array().expect("skipped");
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert_eq!(skipped[0]["slide"], json!("a2"));
    assert_eq!(skipped[0]["setting"], json!("points"));
    assert_eq!(
        s.course
            .play_slide("a1")
            .and_then(|slide| slide.question.as_ref())
            .map(|q| q.points),
        Some(25)
    );
    assert_eq!(
        s.course
            .play_slide("a2")
            .and_then(|slide| slide.question.as_ref())
            .map(|q| q.points),
        Some(10),
        "per-answer question points stay untouched"
    );
    let result = ok(
        &mut s,
        "question.set_many",
        json!({ "slides": ["a1", "a2"], "penalty": 3 }),
    );
    assert_eq!(result["changed"], json!(2));
    assert_eq!(result["skipped"], json!([]));
    assert_eq!(
        s.course
            .play_slide("a2")
            .and_then(|slide| slide.question.as_ref())
            .map(|q| q.penalty),
        Some(3),
        "per-answer questions still take a penalty"
    );
}
