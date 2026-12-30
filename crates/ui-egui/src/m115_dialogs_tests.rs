//! M115: the box that translates a text on the canvas, the list of languages to add, and
//! what the status bar counts.

#![allow(clippy::unwrap_used)]

use coursecraft_course::{Course, known_languages, language_english_name};
use egui::{Key, Modifiers};
use serde_json::json;

use crate::languages::language_matches;
use crate::test_harness::TestHarness;

fn course(object: serde_json::Value) -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1, "id": "c", "title": "C", "language": "en",
            "scenes": [{ "id": "sc", "title": "S", "slides": [
                { "id": "s1", "title": "First", "objects": [object] }
            ] }]
        })
        .to_string(),
    )
    .unwrap()
}

#[test]
fn the_translation_box_has_the_cursor_and_the_slide_gets_no_keys() {
    let words = json!({ "id": "t", "kind": { "type": "text", "text": "Good morning" },
        "frame": { "x": 300, "y": 300, "w": 400, "h": 80 } });
    let mut h = TestHarness::new(course(words));
    h.editor
        .run("language.add", json!({ "language": "it" }))
        .unwrap();
    h.editor.show_canvas_language(Some("it"));
    h.idle_frame();
    crate::canvas::start_inline_edit(&mut h.editor, "t");
    assert!(h.editor.edit_keys_blocked(), "from the first frame");
    for _ in 0..4 {
        h.idle_frame();
    }
    h.type_text("Buongiorno");
    h.press(Key::Delete, Modifiers::NONE);
    h.press(Key::ArrowRight, Modifiers::COMMAND);
    assert!(h.find_text("Buongiorno").is_some(), "typed without a click");
    let slide = h.editor.session.course.slide("s1").unwrap();
    let (object, _) = slide.object("t").unwrap();
    assert!((object.frame.x - 300.0).abs() < f32::EPSILON);
    assert!((object.frame.w - 400.0).abs() < f32::EPSILON);
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(!h.editor.edit_keys_blocked());
}

#[test]
fn languages_are_found_by_own_name_english_name_and_tag() {
    assert!(known_languages().all(|(tag, _)| language_english_name(tag).is_some()));
    for typed in ["日本", "japan", "JA", ""] {
        assert!(language_matches(typed, "ja", "日本語"), "{typed}");
    }
    assert!(!language_matches("french", "ja", "日本語"));
}

#[test]
fn a_language_comes_before_its_regional_forms() {
    let tags: Vec<&str> = known_languages().map(|(tag, _)| tag).collect();
    for (at, tag) in tags.iter().enumerate() {
        if let Some((base, _)) = tag.split_once('-')
            && let Some(first) = tags.iter().position(|known| *known == base)
        {
            assert!(first < at, "{base} comes after {tag}");
        }
    }
}

#[test]
fn the_status_bar_counts_accessibility_findings() {
    let picture = json!({ "id": "p", "kind": { "type": "image", "src": "a.png", "alt": "" },
        "frame": { "x": 0, "y": 0, "w": 100, "h": 100 } });
    let mut h = TestHarness::new(course(picture));
    h.editor.refresh_validation();
    let findings = &h.editor.ui.audit_findings;
    let notes = findings.iter().filter(|f| f.severity == "note").count();
    let wrong = findings.len() - notes;
    assert!(wrong > 0);
    let count = crate::status::things_to_check(&h.editor);
    assert!(count >= wrong);
    // A note only asks for a look: it adds nothing to the count.
    let mut note = findings[0].clone();
    "note".clone_into(&mut note.severity);
    h.editor.ui.audit_findings.push(note);
    assert_eq!(crate::status::things_to_check(&h.editor), count);
}

#[test]
fn messages_built_while_the_program_runs_are_translated_with_their_parts() {
    use crate::i18n::{I18N, Lang, set_current, t_msg};
    set_current(I18N.from_code("it").unwrap());
    let stuck = t_msg("Pass failed: Reached total step cap (9).");
    let why = t_msg("not (Score >= 3) (Score is 5)");
    let contrast = t_msg(
        "Text \"Hello\" colour has 2.1:1 contrast against its background; 4.5:1 is the minimum here.",
    );
    set_current(Lang::EN);
    assert_eq!(
        stuck,
        "Superamento: non riuscito, Raggiunto il limite totale di passi (9)."
    );
    assert_eq!(why, "non (Score >= 3) (Score è 5)");
    assert!(contrast.starts_with("Testo \"Hello\": "), "{contrast}");
}
