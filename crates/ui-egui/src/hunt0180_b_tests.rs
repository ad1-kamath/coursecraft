#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Hunt 0.18.0 area B: editing text on the canvas in every script.

use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Event, Key, Modifiers, pos2};
use serde_json::json;

const SIZE: (f32, f32) = (1280.0, 800.0);
const THAI: &str = "สวัสดีชาวโลกนี่คือการทดสอบการตัดคำ";
const JAPANESE: &str = "こんにちは世界。";

fn single_text_course(text: &str) -> Course {
    let val = json!({
        "schema_version": 1, "id": "hunt0180-b", "title": "Hunt 0.18.0 B",
        "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [{
            "id": "s1", "title": "Slide 1",
            "objects": [{
                "id": "t1",
                "frame": { "x": 200.0, "y": 200.0, "w": 420.0, "h": 120.0 },
                "kind": {
                    "type": "text",
                    "text": text,
                    "style": { "size": 24.0, "color": "#000000" }
                }
            }]
        }] }]
    });
    Course::from_json(&val.to_string()).expect("valid course json")
}

fn two_slide_text_course(text: &str) -> Course {
    let val = json!({
        "schema_version": 1, "id": "hunt0180-b2", "title": "Hunt 0.18.0 B2",
        "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [{
            "id": "s1", "title": "Slide 1",
            "objects": [{
                "id": "t1",
                "frame": { "x": 200.0, "y": 200.0, "w": 420.0, "h": 120.0 },
                "kind": {
                    "type": "text",
                    "text": text,
                    "style": { "size": 24.0, "color": "#000000" }
                }
            }]
        }, { "id": "s2", "title": "Slide 2", "objects": [] }] }]
    });
    Course::from_json(&val.to_string()).expect("valid course json")
}

fn multiline_text_course(text: &str, paragraphs: serde_json::Value) -> Course {
    let val = json!({
        "schema_version": 1, "id": "hunt0180-b", "title": "Hunt 0.18.0 B",
        "scenes": [{ "id": "sc1", "title": "Scene 1", "slides": [{
            "id": "s1", "title": "Slide 1",
            "objects": [{
                "id": "t1",
                "frame": { "x": 200.0, "y": 200.0, "w": 420.0, "h": 120.0 },
                "kind": {
                    "type": "text",
                    "text": text,
                    "style": { "size": 24.0, "color": "#000000" },
                    "paragraphs": paragraphs
                }
            }]
        }] }]
    });
    Course::from_json(&val.to_string()).expect("valid course json")
}

fn slide_point(h: &TestHarness, sx: f32, sy: f32) -> egui::Pos2 {
    let slide = h.editor.ui.last_slide_rect.expect("slide rect");
    let scale = slide.width() / h.editor.session.course.slide_size.w as f32;
    pos2(slide.min.x + sx * scale, slide.min.y + sy * scale)
}

fn edit_id() -> egui::Id {
    egui::Id::unique(("canvas_inline_edit", "s1", "t1"))
}

/// Open the inline editor on the single text box and let it settle.
fn open_inline_edit(h: &mut TestHarness) {
    h.advance_time(0.5);
    h.idle_frame();
    h.idle_frame();
    let p = slide_point(h, 300.0, 240.0);
    h.click_at(p);
    h.double_click_at(p);
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.inline_edit.is_some(), "inline edit should open");
    assert!(
        h.ctx.memory(|m| m.has_focus(edit_id())),
        "inline editor should hold keyboard focus"
    );
}

fn set_caret(h: &mut TestHarness, char_index: usize) {
    let mut state = egui::TextEdit::load_state(&h.ctx, edit_id()).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text_selection::CCursorRange::one(
            egui::text::CCursor::new(char_index),
        )));
    state.store(&h.ctx, edit_id());
    h.idle_frame();
}

fn recorded_caret(h: &TestHarness) -> usize {
    h.editor
        .ui
        .inline_edit_selection
        .as_ref()
        .map(|sel| sel.3)
        .unwrap_or(usize::MAX)
}

fn buffer(h: &TestHarness) -> String {
    h.editor
        .ui
        .inline_edit
        .as_ref()
        .expect("inline edit open")
        .buffer
        .clone()
}

#[test]
fn hunt0180_b_thai_option_backspace_deletes_only_one_dictionary_word() {
    let mut h = TestHarness::new_with_size(single_text_course(THAI), SIZE);
    open_inline_edit(&mut h);
    set_caret(&mut h, THAI.chars().count());
    h.press(Key::Backspace, Modifiers::ALT);
    h.idle_frame();
    let expected = THAI.strip_suffix("คำ").expect("last word");
    assert_eq!(
        buffer(&h),
        expected,
        "Option+Backspace in Thai must delete one dictionary word, not several"
    );
}

#[test]
fn m106_s4_thai_alt_delete_deletes_only_one_dictionary_word() {
    let mut h = TestHarness::new_with_size(single_text_course(THAI), SIZE);
    open_inline_edit(&mut h);
    set_caret(&mut h, 0);
    h.press(Key::Delete, Modifiers::ALT);
    h.idle_frame();
    let expected = THAI.strip_prefix("สวัสดี").expect("first word");
    assert_eq!(
        buffer(&h),
        expected,
        "Alt+Delete in Thai must delete one dictionary word, not several"
    );
}

#[test]
fn hunt0180_b_japanese_option_backspace_keeps_the_rest_of_the_sentence() {
    let mut h = TestHarness::new_with_size(single_text_course(JAPANESE), SIZE);
    open_inline_edit(&mut h);
    set_caret(&mut h, JAPANESE.chars().count());
    h.press(Key::Backspace, Modifiers::ALT);
    h.idle_frame();
    let after = buffer(&h);
    assert!(
        after.starts_with("こんにちは"),
        "Option+Backspace in Japanese must not delete the whole unspaced sentence; got {after:?}"
    );
}

#[test]
fn hunt0180_b_thai_word_motion_in_rtl_paragraph_moves_visually_right() {
    // A right-to-left paragraph (Arabic first strong char) containing a Thai
    // word. Inside the Thai (LTR) run, visual right is logical forward.
    let text = "مرحبا สวัสดีชาวโลก";
    let mut h = TestHarness::new_with_size(single_text_course(text), SIZE);
    open_inline_edit(&mut h);
    let thai_start = "مرحبا ".chars().count();
    set_caret(&mut h, thai_start);
    h.press(Key::ArrowRight, Modifiers::ALT);
    h.idle_frame();
    let first_thai_word = "สวัสดี".chars().count();
    assert_eq!(
        recorded_caret(&h),
        thai_start + first_thai_word,
        "Option+Right in an RTL paragraph must move visually right into the Thai word"
    );
}

#[test]
fn hunt0180_b_ime_escape_cancel_keeps_caret_for_the_next_typed_character() {
    let mut h = TestHarness::new_with_size(single_text_course(JAPANESE), SIZE);
    open_inline_edit(&mut h);
    set_caret(&mut h, 2);
    #[allow(deprecated)]
    h.frame(vec![Event::Ime(egui::ImeEvent::Enabled)]);
    h.frame(vec![Event::Ime(egui::ImeEvent::Preedit {
        text: "にほん".into(),
        active_range_chars: None,
    })]);
    h.idle_frame();
    assert_eq!(buffer(&h), "こんにほんにちは世界。");
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(buffer(&h), JAPANESE, "Escape cancels the preedit");
    h.type_text("X");
    h.idle_frame();
    assert_eq!(
        buffer(&h),
        "こんXにちは世界。",
        "typing after cancelling preedit must not replace existing characters \
         (stale selection left after Escape)"
    );
}

#[test]
fn hunt0180_b_over_limit_inline_edit_does_not_stay_attached_to_the_old_slide() {
    let mut h = TestHarness::new_with_size(two_slide_text_course("Hello"), SIZE);
    open_inline_edit(&mut h);
    h.paste_text(&"A".repeat(5000));
    h.idle_frame();
    assert!(
        h.editor.ui.inline_edit.as_ref().unwrap().buffer.len() > 4096,
        "pasted over-limit text is in the edit buffer"
    );
    // Switch to slide 2 while the over-limit edit is open (e.g. click its
    // thumbnail). The edit cannot commit, but it must not stay open for a
    // slide that is no longer shown: every frame retries the failed commit and
    // returns before painting or handling Escape.
    h.editor.selection.slide = "s2".into();
    h.idle_frame();
    h.idle_frame();
    if let Some(edit) = h.editor.ui.inline_edit.as_ref() {
        assert_eq!(
            edit.slide, h.editor.selection.slide,
            "an open inline edit must belong to the slide on screen (invisible edit trap: {edit:?})"
        );
    }
}

#[test]
fn hunt0180_b_open_inline_edit_on_multiline_explicit_direction_paragraph_does_not_panic() {
    // A two-paragraph text box whose first paragraph has an explicit reading
    // direction. Opening the inline editor must lay it out, not panic.
    let mut h = TestHarness::new_with_size(
        multiline_text_course(
            "Hello\nWorld",
            json!([{ "direction": "rtl" }, { "direction": "ltr" }]),
        ),
        SIZE,
    );
    h.advance_time(0.5);
    h.idle_frame();
    h.idle_frame();
    let p = slide_point(&h, 300.0, 240.0);
    h.click_at(p);
    h.double_click_at(p);
    h.idle_frame();
    let edit = h.editor.ui.inline_edit.clone().expect("inline edit open");
    assert_eq!(edit.buffer, "Hello\nWorld");
    h.idle_frame();
}

#[test]
fn hunt0180_b_change_paragraph_direction_while_editing_multiline_does_not_panic() {
    let mut h = TestHarness::new_with_size(single_text_course("Hello\nWorld"), SIZE);
    open_inline_edit(&mut h);
    // Apply Reading direction: Right to left to the first paragraph while the
    // canvas inline editor is open, exactly as the ribbon/inspector does.
    h.editor.run(
        "text.set_paragraphs",
        json!({ "slide": "s1", "object": "t1", "start": 0, "end": 1, "direction": "rtl" }),
    );
    h.idle_frame();
    assert!(h.editor.ui.inline_edit.is_some());
}
