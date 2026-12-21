#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! M104 s6: inline editing in right-to-left, mixed-direction, Thai and CJK
//! text — visual arrow motion, dictionary word motion, the IME caret rect,
//! and the character-counted byte-limit warning.

use crate::test_harness::TestHarness;
use coursecraft_course::{Course, ObjectKind};
use egui::{Key, Modifiers, Rect, pos2};
use serde_json::json;

const SIZE: (f32, f32) = (1280.0, 800.0);
const ARABIC: &str = "مرحبا بالعالم";
const THAI: &str = "สวัสดีชาวโลกนี่คือการทดสอบการตัดคำ";
const JAPANESE: &str = "こんにちは世界。";

fn single_text_course(text: &str) -> Course {
    let val = json!({
        "schema_version": 1, "id": "m104-s6", "title": "M104 s6",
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

/// Place the caret (char index) in the open inline editor.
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

#[test]
fn m104_s6_rtl_right_arrow_moves_caret_visually_right_in_inline_edit() {
    let mut h = TestHarness::new_with_size(single_text_course(ARABIC), SIZE);
    open_inline_edit(&mut h);
    // Caret just after the first letter in logical order (second from the
    // right on screen): ArrowRight must move it visually right, back to
    // logical index 0, one grapheme.
    set_caret(&mut h, 1);
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        recorded_caret(&h),
        0,
        "Right arrow in RTL text moves the caret visually right"
    );
    // And ArrowLeft moves it back one grapheme.
    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(recorded_caret(&h), 1, "Left arrow moves visually left");
    // Shift+ArrowRight extends the selection visually right (logical back).
    h.press(Key::ArrowRight, Modifiers::SHIFT);
    h.idle_frame();
    let sel = h
        .editor
        .ui
        .inline_edit_selection
        .clone()
        .expect("selection recorded");
    assert_eq!(
        sel.2,
        Some((0, 1)),
        "Shift+Right in RTL selects the grapheme to the visual right"
    );
}

#[test]
fn m104_s6_thai_option_arrow_moves_one_dictionary_word() {
    let mut h = TestHarness::new_with_size(single_text_course(THAI), SIZE);
    open_inline_edit(&mut h);
    set_caret(&mut h, 0);
    h.press(Key::ArrowRight, Modifiers::ALT);
    h.idle_frame();
    // สวัสดี is 6 chars: egui's UAX #29 motion would jump the whole
    // unspaced sentence, the dictionary boundary stops at the first word.
    assert_eq!(
        recorded_caret(&h),
        "สวัสดี".chars().count(),
        "Option+Right in Thai text moves one dictionary word"
    );
    h.press(Key::ArrowRight, Modifiers::ALT);
    h.idle_frame();
    assert_eq!(
        recorded_caret(&h),
        "สวัสดีชาว".chars().count(),
        "Option+Right again moves the next Thai word"
    );
    h.press(Key::ArrowLeft, Modifiers::ALT);
    h.idle_frame();
    assert_eq!(
        recorded_caret(&h),
        "สวัสดี".chars().count(),
        "Option+Left returns one Thai word"
    );
}

fn option_right() -> egui::Event {
    egui::Event::Key {
        key: Key::ArrowRight,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::ALT,
    }
}

#[test]
fn m104_s6_dictionary_moves_and_typing_in_one_frame() {
    let mut h = TestHarness::new_with_size(single_text_course(THAI), SIZE);
    open_inline_edit(&mut h);
    set_caret(&mut h, 0);
    h.frame(vec![option_right(), option_right()]);
    assert_eq!(recorded_caret(&h), "สวัสดีชาว".chars().count());

    set_caret(&mut h, 0);
    h.frame(vec![option_right(), egui::Event::Text("!".into())]);
    assert_eq!(
        h.editor.ui.inline_edit.as_ref().unwrap().buffer,
        THAI.replacen("สวัสดี", "สวัสดี!", 1)
    );
    assert_eq!(recorded_caret(&h), "สวัสดี!".chars().count());
}

#[test]
fn m104_s6_inspector_arrow_leaves_inline_caret_alone() {
    let mut h = TestHarness::new_with_size(single_text_course(THAI), SIZE);
    open_inline_edit(&mut h);
    set_caret(&mut h, 0);
    let panel = h.right_panel_rect();
    let field = h
        .last_widgets
        .iter()
        .find(|w| {
            panel.contains(w.bounds.center())
                && !w.disabled
                && w.role == egui::accesskit::Role::TextInput
        })
        .expect("inspector text field")
        .id;
    h.editor.ui.inline_edit_yielded_to_panel = true;
    h.frame(vec![egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Focus,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: field,
            data: None,
        },
    )]);
    let focused = h.ctx.memory(|m| m.focused()).expect("inspector focus");
    assert_eq!(focused.accesskit_id(), field);
    h.frame(vec![option_right()]);
    assert!(h.editor.ui.inline_edit.is_some());
    let state = egui::TextEdit::load_state(&h.ctx, edit_id()).unwrap();
    assert_eq!(state.cursor.char_range().unwrap().primary.index.0, 0);
}

#[test]
fn m104_s6_ime_caret_rect_is_inside_the_text_box() {
    let mut h = TestHarness::new_with_size(single_text_course(JAPANESE), SIZE);
    open_inline_edit(&mut h);
    set_caret(&mut h, 2);
    #[allow(deprecated)]
    h.frame(vec![egui::Event::Ime(egui::ImeEvent::Enabled)]);
    let raw = h.next_raw_input(vec![egui::Event::Ime(egui::ImeEvent::Preedit {
        text: "にほん".into(),
        active_range_chars: None,
    })]);
    let output = h.ctx.run_ui(raw, |ui| {
        let _ = h.editor.show(ui);
    });
    let ime = output.platform_output.ime.as_ref().expect("platform IME");
    assert_eq!(ime.owner, edit_id());
    let ime_rect = ime.cursor_rect;
    let composed = output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "こんにほんにちは世界。" => {
                Some(t)
            }
            _ => None,
        })
        .expect("preedit painted at the caret");
    let state = egui::TextEdit::load_state(&h.ctx, edit_id()).unwrap();
    let caret = composed
        .galley
        .pos_from_cursor(state.cursor.char_range().unwrap().primary)
        .translate(composed.pos.to_vec2());
    assert!(ime_rect.center().distance(caret.center()) < 1.0);
    output.drop_without_applying_deltas();
    // The text input widget's screen bounds on the canvas.
    let central = h.central_panel_rect();
    let widget = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::MultilineTextInput
                && central.contains(w.bounds.center())
        })
        .map(|w| w.bounds);
    let box_rect = widget.unwrap_or(Rect::from_min_size(
        slide_point(&h, 200.0, 200.0),
        egui::vec2(420.0, 120.0),
    ));
    assert!(
        box_rect.intersects(ime_rect),
        "IME caret rect {ime_rect:?} must lie inside the text box {box_rect:?}"
    );
    assert!(
        ime_rect.min.x >= box_rect.min.x - 2.0
            && ime_rect.max.x <= box_rect.max.x + 2.0
            && ime_rect.min.y >= box_rect.min.y - 2.0
            && ime_rect.max.y <= box_rect.max.y + 2.0,
        "IME caret rect {ime_rect:?} must be within the text box {box_rect:?}"
    );
}

#[test]
fn m104_s6_over_limit_warning_counts_characters_not_bytes() {
    let mut h = TestHarness::new_with_size(single_text_course("Hello"), SIZE);
    h.idle_frame();
    h.idle_frame();
    // 2,000 four-byte emoji: 8,000 bytes but only 2,000 characters.
    let buffer: String = "🎉".repeat(2000);
    assert!(buffer.len() > 4096 && buffer.chars().count() == 2000);
    h.editor.ui.inline_edit = Some(crate::canvas::InlineEdit {
        slide: "s1".into(),
        object: "t1".into(),
        original: "Hello".into(),
        buffer: buffer.clone(),
        is_button: false,
        is_shape: false,
        cell: None,
        just_entered: false,
        live_runs: Vec::new(),
        live_paragraphs: Vec::new(),
        last_revision: h.editor.session.revision,
        state_name: None,
        extra_id: None,
    });
    crate::canvas::commit_inline_edit(&mut h.editor);
    // The edit is refused (nothing is cut, least of all mid-emoji or
    // mid-grapheme) and the editor reopens with the typed text intact.
    let edit = h
        .editor
        .ui
        .inline_edit
        .as_ref()
        .expect("over-limit edit must be kept open");
    assert_eq!(
        edit.buffer, buffer,
        "typed text survives the refused commit"
    );
    let message = h
        .editor
        .ui
        .last_error
        .as_ref()
        .map(|(message, _)| message.as_str())
        .unwrap_or_default();
    assert!(
        message.contains("2000 characters"),
        "warning must count characters, got: {message}"
    );
    // The stored object still holds the original text.
    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .object("t1")
        .expect("text box");
    let ObjectKind::Text { text, .. } = &obj.kind else {
        panic!("expected text box");
    };
    assert_eq!(text, "Hello", "refused commit must not save the long text");
}

#[test]
fn m104_s6_paste_truncation_never_splits_a_grapheme() {
    // 4094 ASCII bytes, then a Hindi conjunct straddling the 4096 limit:
    // the pasted text box must end before the conjunct, on a cluster edge.
    let mut payload = "a".repeat(4094);
    payload.push_str("क्षत्रिय");
    payload.push_str(&"b".repeat(100));
    let mut h = TestHarness::new_with_size(single_text_course("Hello"), SIZE);
    h.idle_frame();
    h.paste_text(&payload);
    h.idle_frame();
    let new_id = h.editor.selection.object.clone().expect("pasted box");
    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .object(&new_id)
        .expect("pasted text box");
    let ObjectKind::Text { text, .. } = &obj.kind else {
        panic!("expected text box");
    };
    assert!(text.len() <= 4096, "pasted text within the byte limit");
    assert_eq!(
        text,
        &"a".repeat(4094),
        "the conjunct straddling the limit is left out whole, not split"
    );
}
