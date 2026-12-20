//! M104 s9: a mixed-script stress test edited through the engine.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Course, ObjectKind, ParagraphDirection, Severity};
use coursecraft_engine::Session;
use serde_json::json;

/// Latin, Arabic-Indic digits, Hebrew, Hindi, Chinese, Japanese, Thai and
/// an emoji in one paragraph.
const MIXED: &str =
    "Hello ١٢٣ مرحبا שלום עולם नमस्ते दुनिया 你好，世界。 こんにちは世界。 สวัสดีชาวโลก 😀";

fn ok(session: &mut Session, id: &str, params: serde_json::Value) -> serde_json::Value {
    session
        .execute(id, &params)
        .unwrap_or_else(|e| panic!("{id} failed: {e}"))
}

fn mixed_text(session: &Session) -> String {
    let slide = session.course.slide("slide1").expect("slide1");
    let (object, _) = slide.object("mixed").expect("mixed object");
    let ObjectKind::Text { text, .. } = &object.kind else {
        panic!("mixed object must be text");
    };
    text.clone()
}

fn mixed_direction(session: &Session) -> ParagraphDirection {
    let slide = session.course.slide("slide1").expect("slide1");
    let (object, _) = slide.object("mixed").expect("mixed object");
    let ObjectKind::Text { paragraphs, .. } = &object.kind else {
        panic!("mixed object must be text");
    };
    paragraphs
        .first()
        .map_or(ParagraphDirection::Auto, |p| p.direction)
}

#[test]
fn m104_s9_mixed_script_stress_through_engine() {
    let mut session = Session::blank("Mixed scripts");
    ok(
        &mut session,
        "object.add",
        json!({
            "slide": "slide1",
            "id": "mixed",
            "frame": { "x": 0.0, "y": 0.0, "w": 1120.0, "h": 300.0 },
            "kind": { "type": "text", "text": MIXED }
        }),
    );
    assert_eq!(mixed_text(&session), MIXED);
    assert_eq!(mixed_direction(&session), ParagraphDirection::Auto);

    // Insert Arabic text at the end, through the engine.
    let inserted = format!("{MIXED} إضافة جديدة");
    ok(
        &mut session,
        "text.set",
        json!({ "slide": "slide1", "object": "mixed", "text": inserted }),
    );
    assert_eq!(mixed_text(&session), inserted);

    // Delete the last character (one whole letter, never part of a cluster
    // boundary the editor would produce), through the engine.
    let mut deleted = inserted.clone();
    assert!(deleted.pop().is_some(), "inserted text is not empty");
    ok(
        &mut session,
        "text.set",
        json!({ "slide": "slide1", "object": "mixed", "text": deleted }),
    );
    assert_eq!(mixed_text(&session), deleted);

    // Change the paragraph direction, through the engine.
    ok(
        &mut session,
        "text.set_paragraphs",
        json!({ "slide": "slide1", "object": "mixed", "direction": "rtl" }),
    );
    assert_eq!(mixed_direction(&session), ParagraphDirection::Rtl);

    // Undo and redo the direction change twenty times: no panics, and the
    // text and direction come back exactly each time.
    for cycle in 0..20 {
        session.undo().expect("undo must succeed");
        assert_eq!(
            mixed_direction(&session),
            ParagraphDirection::Auto,
            "cycle {cycle}: undo restores the previous direction"
        );
        assert_eq!(
            mixed_text(&session),
            deleted,
            "cycle {cycle}: undo keeps the text"
        );
        session.redo().expect("redo must succeed");
        assert_eq!(
            mixed_direction(&session),
            ParagraphDirection::Rtl,
            "cycle {cycle}: redo restores rtl"
        );
        assert_eq!(
            mixed_text(&session),
            deleted,
            "cycle {cycle}: redo keeps the text"
        );
    }

    // Undo all three edits, then redo them all.
    for _ in 0..3 {
        session.undo().expect("undo must succeed");
    }
    assert_eq!(
        mixed_text(&session),
        MIXED,
        "undoing every edit restores the start text"
    );
    assert_eq!(mixed_direction(&session), ParagraphDirection::Auto);
    for _ in 0..3 {
        session.redo().expect("redo must succeed");
    }
    assert_eq!(mixed_text(&session), deleted);
    assert_eq!(mixed_direction(&session), ParagraphDirection::Rtl);

    // Direction back the other way, again through the engine.
    ok(
        &mut session,
        "text.set_paragraphs",
        json!({ "slide": "slide1", "object": "mixed", "direction": "ltr" }),
    );
    assert_eq!(mixed_direction(&session), ParagraphDirection::Ltr);
    ok(
        &mut session,
        "text.set_paragraphs",
        json!({ "slide": "slide1", "object": "mixed", "direction": "auto" }),
    );
    assert_eq!(mixed_direction(&session), ParagraphDirection::Auto);

    // The course still validates and its JSON round-trips byte for byte
    // through save and load.
    let errors: Vec<String> = session
        .course
        .validate()
        .iter()
        .filter(|i| i.severity == Severity::Error)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect();
    assert!(errors.is_empty(), "stress course must validate: {errors:?}");
    let saved = session.course.to_json().expect("course serialises");
    let reparsed = Course::from_json(&saved).expect("saved course reloads");
    let resaved = reparsed.to_json().expect("reparsed course serialises");
    assert_eq!(resaved, saved, "course JSON must round-trip exactly");
    assert_eq!(reparsed, session.course);
}
