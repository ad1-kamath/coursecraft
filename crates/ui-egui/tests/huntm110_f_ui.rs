//! Break-it hunt (Area F): UI editor clipboard + theme packs + designs.

use coursecraft_course::Course;
use coursecraft_engine::Session;
use coursecraft_ui_egui::{Editor, clipboard};
use serde_json::json;

/// End-user UI flow: copy a slide that uses a built-in design from a course styled with the
/// Atlas theme pack, and paste it into a course styled with the Harbour theme pack.
/// `clipboard::copy_slide` bundles the Atlas `layouts`, but `slide.paste` discards them because
/// `builtin_designs::design_of("design-cover-block").is_some()`, silently re-skinning the pasted
/// slide to Harbour instead of bringing Atlas's layout.
#[test]
fn huntm110_f_ui_clipboard_paste_atlas_slide_into_harbour_loses_layout() {
    // Source course with Atlas pack and slide on `builtin:cover-block`.
    let mut sa = Session::blank("Atlas Course");
    let s1 = sa.course.scenes[0].slides[0].id.clone();
    let atlas = coursecraft_engine::builtin_theme_pack("builtin:atlas").unwrap();
    sa.execute(
        "theme.apply_pack",
        &json!({ "description": atlas.description, "course": atlas.course }),
    )
    .unwrap();
    sa.execute(
        "slide.set_design",
        &json!({ "slides": [s1], "design": "builtin:cover-block", "leftovers": "keep" }),
    )
    .unwrap();
    let expected_bg = sa
        .course
        .master(
            sa.course
                .play_slide(&s1)
                .unwrap()
                .master
                .as_deref()
                .unwrap(),
        )
        .unwrap()
        .background
        .clone();
    let mut src_editor = Editor::new(sa.course);
    let payload = clipboard::copy_slide(&src_editor).expect("copy slide");
    assert!(
        !payload.layouts.is_empty(),
        "clipboard should include layouts"
    );
    clipboard::write(&mut src_editor, payload, String::new());
    let clip_text = src_editor.ui.clipboard_text.clone().unwrap();

    // Target course with Harbour pack.
    let mut sb = Session::blank("Harbour Course");
    let harbour = coursecraft_engine::builtin_theme_pack("builtin:harbour").unwrap();
    sb.execute(
        "theme.apply_pack",
        &json!({ "description": harbour.description, "course": harbour.course }),
    )
    .unwrap();
    let mut dst_editor = Editor::new(sb.course);
    let before_count = dst_editor.session.course.slides().count();
    clipboard::paste_text(&mut dst_editor, &clip_text);
    assert_eq!(dst_editor.session.course.slides().count(), before_count + 1);
    let pasted_id = dst_editor.selection.slide.clone();
    let pasted_master = dst_editor
        .session
        .course
        .play_slide(&pasted_id)
        .unwrap()
        .master
        .clone()
        .unwrap();
    let got_bg = dst_editor
        .session
        .course
        .master(&pasted_master)
        .unwrap()
        .background
        .clone();
    assert_eq!(
        got_bg, expected_bg,
        "pasting an Atlas cover-block slide into Harbour via UI clipboard dropped Atlas's layout (got bg {got_bg:?}, expected Atlas bg {expected_bg:?})"
    );
    let _ = Course::from_json;
}
