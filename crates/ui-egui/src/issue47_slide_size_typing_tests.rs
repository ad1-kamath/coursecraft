//! #47: typing a width (or height) into Design › Slide size changed the number while typing.
//! The fields applied the aspect lock and the size limits on every keystroke, so the
//! first digit was clamped up to the minimum before the rest arrived.

use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Key, Modifiers};

fn course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1, "id": "c47", "title": "C47",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{ "id": "sc1", "title": "S", "slides": [{ "id": "s1", "title": "1", "duration_ms": 5000 }] }]
    }))
    .expect("valid course")
}

/// Click the field after the `label` ("W" or "H"), select all, then type `typed` one
/// character per frame (as a person types) and press Enter.
fn type_into_field(h: &mut TestHarness, label: &str, typed: &str) {
    let at = h
        .find_text(label)
        .unwrap_or_else(|| panic!("{label} label"));
    h.click_at(egui::pos2(at.x + 40.0, at.y));
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    for ch in typed.chars() {
        h.type_text(&ch.to_string());
    }
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
}

#[test]
fn issue47_typing_a_width_keeps_it_and_the_locked_height_follows() {
    let mut h = TestHarness::new_with_size(course(), (1280.0, 900.0));
    h.editor.open_slide_size_dialog();
    h.idle_frame();
    assert!(h.editor.ui.slide_size_dialog.lock_aspect);
    type_into_field(&mut h, "W", "1920");
    let d = &h.editor.ui.slide_size_dialog;
    assert_eq!(
        (d.w, d.h),
        (1920, 1080),
        "typed width kept, height follows 16:9"
    );
}

#[test]
fn issue47_typing_a_height_keeps_it_and_the_locked_width_follows() {
    let mut h = TestHarness::new_with_size(course(), (1280.0, 900.0));
    h.editor.open_slide_size_dialog();
    h.idle_frame();
    type_into_field(&mut h, "H", "540");
    let d = &h.editor.ui.slide_size_dialog;
    assert_eq!(
        (d.w, d.h),
        (960, 540),
        "typed height kept, width follows 16:9"
    );
}

#[test]
fn issue47_typing_a_width_with_the_lock_off_changes_only_the_width() {
    let mut h = TestHarness::new_with_size(course(), (1280.0, 900.0));
    h.editor.open_slide_size_dialog();
    h.editor.ui.slide_size_dialog.lock_aspect = false;
    h.idle_frame();
    type_into_field(&mut h, "W", "1000");
    let d = &h.editor.ui.slide_size_dialog;
    assert_eq!((d.w, d.h), (1000, 720));
}
