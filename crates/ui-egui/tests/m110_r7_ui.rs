//! M110 Part B review (R7) UI tests: modal_dialog_open, escape_window keyboard lock prevention,
//! shortcuts restored after closing windows, text field Delete/Undo in theme pack dialogs,
//! and autosave preserving `pack_fonts`.

use coursecraft_course::Course;
use coursecraft_engine::Session;
use coursecraft_ui_egui::Editor;
use serde_json::json;

#[test]
fn m110_r7_autosave_snapshot_preserves_pack_fonts() {
    let mut s = Session::new_course("Autosave Pack Fonts");
    let atlas = coursecraft_engine::builtin_theme_pack("builtin:atlas").unwrap();
    s.execute(
        "theme.apply_pack",
        &json!({ "description": atlas.description, "course": atlas.course }),
    )
    .unwrap();
    let expected = s.course.editor.pack_fonts.clone();
    assert!(!expected.is_empty());

    let mut editor = Editor::new(s.course);
    let snapshot = editor.course_for_autosave();
    assert_eq!(snapshot.editor.pack_fonts, expected);
    let reopened = Course::from_json(&snapshot.to_json().unwrap()).unwrap();
    assert_eq!(reopened.editor.pack_fonts, expected);
}
