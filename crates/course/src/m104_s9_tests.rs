//! M104 s9: the language sample courses load, validate and round-trip.

use crate::{
    Course, ListKind, ObjectKind, Paragraph, ParagraphDirection, QuestionKind, Severity,
    language_is_right_to_left,
};

const ARABIC_JSON: &str = include_str!("../../../examples/languages-arabic/course.json");
const HINDI_JSON: &str = include_str!("../../../examples/languages-hindi/course.json");
const JAPANESE_JSON: &str = include_str!("../../../examples/languages-japanese/course.json");

fn load(json: &str, label: &str) -> Course {
    Course::from_json(json).unwrap_or_else(|e| panic!("{label} must load: {e}"))
}

/// The `(text, paragraphs)` of one text object on one slide (base layer).
fn text_object(course: &Course, slide_id: &str, object_id: &str) -> (String, Vec<Paragraph>) {
    let slide = course
        .slide(slide_id)
        .unwrap_or_else(|| panic!("slide {slide_id} must exist"));
    let (object, _) = slide
        .object(object_id)
        .unwrap_or_else(|| panic!("object {object_id} must exist"));
    let ObjectKind::Text {
        text, paragraphs, ..
    } = &object.kind
    else {
        panic!("object {object_id} must be text");
    };
    (text.clone(), paragraphs.clone())
}

#[test]
fn m104_s9_samples_validate_without_errors_or_warnings_and_round_trip() {
    for (json, label, language) in [
        (ARABIC_JSON, "arabic", "ar"),
        (HINDI_JSON, "hindi", "hi"),
        (JAPANESE_JSON, "japanese", "ja"),
    ] {
        let course = load(json, label);
        assert_eq!(course.language.as_deref(), Some(language), "{label}");
        let issues = course.validate();
        let errors: Vec<String> = issues
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .map(|i| format!("{}: {}", i.path, i.message))
            .collect();
        assert!(errors.is_empty(), "{label} must have no errors: {errors:?}");
        let warnings: Vec<String> = issues
            .iter()
            .filter(|i| i.severity == Severity::Warning)
            .map(|i| format!("{}: {}", i.path, i.message))
            .collect();
        assert!(
            warnings.is_empty(),
            "{label} must have no warnings: {warnings:?}"
        );
        // JSON round trip: parse, save, parse again, and the courses match.
        let saved = course
            .to_json()
            .unwrap_or_else(|e| panic!("{label} must serialise: {e}"));
        let reparsed = load(&saved, label);
        assert_eq!(reparsed, course, "{label} must round-trip through JSON");
    }
}

#[test]
fn m104_s9_arabic_sample_has_rtl_bullets_and_a_multiple_choice_question() {
    let course = load(ARABIC_JSON, "arabic");
    assert!(language_is_right_to_left("ar"));
    let (title, title_paragraphs) = text_object(&course, "s-intro", "title");
    assert_eq!(title, "أساسيات السلامة في مكان العمل");
    assert_eq!(
        title_paragraphs.first().map(|p| p.direction),
        Some(ParagraphDirection::Rtl)
    );

    let (habits, paragraphs) = text_object(&course, "s-list", "habits");
    assert_eq!(habits.matches('\n').count(), 2, "three bulleted lines");
    assert_eq!(paragraphs.len(), 3);
    for paragraph in &paragraphs {
        assert_eq!(paragraph.direction, ParagraphDirection::Rtl);
        assert_eq!(paragraph.list, ListKind::Bullet);
    }

    let slide = course.slide("s-quiz").expect("quiz slide");
    let question = slide.question.as_ref().expect("a question");
    assert_eq!(question.kind, QuestionKind::MultipleChoice);
    assert!(
        question.prompt.contains("الممر"),
        "Arabic prompt: {}",
        question.prompt
    );
    assert_eq!(
        question.choices.iter().filter(|c| c.correct).count(),
        1,
        "exactly one correct choice"
    );
    assert!(
        course
            .slide("s-intro")
            .is_some_and(|s| s.objects.iter().any(|o| o.id == "btn-start"))
    );
}

#[test]
fn m104_s9_hindi_sample_has_numbered_list_with_conjuncts() {
    let course = load(HINDI_JSON, "hindi");
    assert!(!language_is_right_to_left("hi"));
    let (steps, paragraphs) = text_object(&course, "s-list", "steps");
    // Devanagari conjuncts (क्ष in सुरक्षा / क्षेत्र / क्षति) must survive intact.
    assert!(steps.contains("क्ष"), "conjuncts present: {steps}");
    assert!(steps.contains("सुरक्षा"), "safety word present: {steps}");
    assert_eq!(paragraphs.len(), 3);
    for paragraph in &paragraphs {
        assert_eq!(paragraph.list, ListKind::Number);
        assert_eq!(paragraph.direction, ParagraphDirection::Auto);
    }
}

#[test]
fn m104_s9_japanese_sample_has_long_kinsoku_paragraph_and_fill_in_question() {
    let course = load(JAPANESE_JSON, "japanese");
    assert!(!language_is_right_to_left("ja"));
    let (long_text, _) = text_object(&course, "s-paragraph", "long-text");
    assert!(long_text.contains('。'), "sentence punctuation present");
    assert!(long_text.contains('、'), "comma punctuation present");
    assert!(
        long_text.chars().count() > 100,
        "a long paragraph that wraps"
    );

    let slide = course.slide("s-quiz").expect("quiz slide");
    let question = slide.question.as_ref().expect("a question");
    assert_eq!(question.kind, QuestionKind::FillIn);
    assert!(
        question.accepted.iter().any(|a| a == "標識"),
        "accepted Japanese answer: {:?}",
        question.accepted
    );
}
