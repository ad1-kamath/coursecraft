//! M41 task 12: answer pictures — model, validation and media.

use crate::{ChoicePicture, Course, Severity};

fn course(kind: &str, picture: serde_json::Value) -> Course {
    let json = serde_json::json!({
        "schema_version": 1, "id": "cp", "title": "Pictures",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "s1", "title": "Scene", "slides": [{
            "id": "slide1", "title": "Slide", "duration_ms": 5000,
            "question": {
                "kind": kind,
                "prompt": "Which one?",
                "choices": [
                    { "id": "a", "text": "Alpha", "correct": true, "picture": picture },
                    { "id": "b", "text": "Beta" }
                ]
            }
        }] }]
    });
    Course::from_json(&json.to_string()).expect("course parses")
}

fn errors(c: &Course) -> Vec<String> {
    c.validate()
        .into_iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect()
}

fn ok_picture() -> serde_json::Value {
    serde_json::json!({ "src": "apple.png", "alt": "A red apple" })
}

#[test]
fn an_answer_picture_is_omitted_when_unset_and_round_trips_when_set() {
    let c = course("multiple_choice", ok_picture());
    let q = c.scenes[0].slides[0].question.as_ref().expect("question");
    assert_eq!(
        q.choices[0].picture,
        Some(ChoicePicture {
            src: "apple.png".into(),
            alt: "A red apple".into()
        })
    );
    assert!(q.choices[1].picture.is_none());
    let saved = serde_json::to_value(&q.choices[1]).expect("choice json");
    assert!(saved.get("picture").is_none(), "{saved}");
    let back = Course::from_json(&c.to_json().expect("json")).expect("round-trips");
    assert_eq!(back, c);
    assert_eq!(errors(&c), Vec::<String>::new());
    // The alt text may be left out.
    let parsed: ChoicePicture =
        serde_json::from_value(serde_json::json!({ "src": "a.png" })).expect("alt defaults");
    assert_eq!(parsed.alt, "");
    // Unknown fields are refused.
    assert!(
        serde_json::from_value::<ChoicePicture>(serde_json::json!({ "src": "a.png", "x": 1 }))
            .is_err()
    );
}

#[test]
fn answer_picture_validation_rejects_bad_input() {
    for (src, needle) in [
        ("../evil.png", "not a safe relative media path"),
        ("/abs.png", "not a safe relative media path"),
        ("", "not a safe relative media path"),
        ("notes.txt", "must be an image file"),
        ("clip.mp4", "must be an image file"),
    ] {
        let c = course(
            "multiple_choice",
            serde_json::json!({ "src": src, "alt": "" }),
        );
        let errs = errors(&c);
        assert!(
            errs.iter().any(|e| e.contains(needle)),
            "{src:?} should error ({needle:?}); got {errs:?}"
        );
    }
    let long = "x".repeat(crate::CHOICE_PICTURE_MAX_ALT + 1);
    let c = course(
        "multiple_choice",
        serde_json::json!({ "src": "a.png", "alt": long }),
    );
    assert!(errors(&c).iter().any(|e| e.contains("alt text is longer")));
    // SVG in any case is an image.
    let c = course(
        "multiple_choice",
        serde_json::json!({ "src": "Art/A.SVG", "alt": "" }),
    );
    assert_eq!(errors(&c), Vec::<String>::new());
}

#[test]
fn answer_pictures_only_apply_to_the_kinds_with_answer_rows() {
    for kind in ["multiple_response", "likert"] {
        let c = course(kind, ok_picture());
        let errs = errors(&c);
        assert!(
            !errs.iter().any(|e| e.contains("picture")),
            "{kind}: {errs:?}"
        );
    }
    let c = course("sequence", ok_picture());
    assert!(
        errors(&c)
            .iter()
            .any(|e| e.contains("picture") && e.contains("only applies")),
        "{:?}",
        errors(&c)
    );
}

#[test]
fn an_answer_picture_is_a_media_reference_that_is_kept_and_packaged() {
    let c = course("multiple_choice", ok_picture());
    let refs = crate::media_references(&c);
    let found = refs
        .iter()
        .find(|r| r.src == "apple.png")
        .expect("answer picture is a media reference");
    assert_eq!(found.place, "Slide 1 ▸ Answer picture");
    assert_eq!(found.slide.as_deref(), Some("slide1"));
    assert!(found.object.is_none());
    // Save prunes by this set.
    let (files, _) = crate::referenced_media_keys(&c);
    assert!(files.contains("apple.png"));
    // The web player prefetches it like a picture.
    assert!(crate::MediaRole::ChoicePicture.is_player_image());
    // Without a picture nothing is referenced.
    let none = course("multiple_choice", serde_json::Value::Null);
    assert!(crate::media_references(&none).is_empty());
}

#[test]
fn answer_picture_alt_text_is_walked_replaced_and_audited() {
    let c = course("multiple_choice", ok_picture());
    let items = crate::course_strings(&c);
    let item = items
        .iter()
        .find(|i| i.location.field == "question/choice/a/picture/alt")
        .expect("picture alt is walked");
    assert_eq!(item.text, "A red apple");
    assert_eq!(item.location.slide.as_deref(), Some("slide1"));
    let (hits, _) = crate::find_in_course(&c, "red apple", false, false);
    assert!(
        hits.iter()
            .any(|h| h.field == "question/choice/a/picture/alt"),
        "{hits:?}"
    );
    // Replacement through the location lands on the picture's alt.
    let mut edited = c.clone();
    let target = crate::string_mut(&mut edited, &item.location).expect("alt target");
    let outcome = crate::replace_in_target(target, "red apple", "green pear", false, false, 500);
    assert_eq!(outcome.replaced, 1);
    assert_eq!(
        edited.scenes[0].slides[0]
            .question
            .as_ref()
            .expect("question")
            .choices[0]
            .picture
            .as_ref()
            .expect("picture")
            .alt,
        "A green pear"
    );
    // The alt-text audit flags a drawn answer picture with no alt text.
    let blank = course(
        "multiple_choice",
        serde_json::json!({ "src": "apple.png", "alt": "" }),
    );
    assert!(
        blank
            .audit()
            .findings
            .iter()
            .any(|f| f.check == "alt-text" && f.message.contains("Alpha")),
        "{:?}",
        blank.audit().findings
    );
    assert!(
        !c.audit().findings.iter().any(|f| f.check == "alt-text"),
        "{:?}",
        c.audit().findings
    );
}

#[test]
fn changing_the_kind_drops_answer_pictures() {
    let mut c = course("multiple_choice", ok_picture());
    let slide = &mut c.scenes[0].slides[0];
    let q = slide.question.as_mut().expect("question");
    crate::scaffold::apply_question_kind(
        &[],
        &std::collections::BTreeSet::new(),
        q,
        crate::QuestionKind::Sequence,
    )
    .expect("kind changes");
    assert!(q.choices.iter().all(|c| c.picture.is_none()));
}
