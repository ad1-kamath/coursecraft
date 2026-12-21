//! M41 task 6: Slide Properties mouse cursor row and the Mouse dialog.

use crate::PendingImagePick;
use crate::properties::PropertiesTab;
use crate::test_harness::TestHarness;
use coursecraft_course::{BuiltinCursor, Course, SlideCursor};
use serde_json::json;

fn png(w: u32, h: u32) -> Vec<u8> {
    let pixels = vec![200u8; (w as usize) * (h as usize) * 4];
    coursecraft_media::encode_png_rgba(w, h, &pixels).expect("png encodes")
}

fn course(cursor: serde_json::Value) -> Course {
    serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m41-cursor",
        "title": "M41 cursor",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene-1", "title": "Scene 1",
            "slides": [{ "id": "s1", "title": "Slide 1", "cursor": cursor, "objects": [] }]
        }]
    }))
    .expect("valid course")
}

#[test]
fn slide_properties_mouse_cursor_row_opens_dialog_and_picks_builtin() {
    let mut h = TestHarness::new_with_size(course(json!(null)), (1280.0, 1000.0));
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    h.frame(vec![]);
    // The row sits below the notes (so Narrate stays in the first
    // screenful); scroll the inspector until it paints.
    let inspector = h.right_panel_rect();
    for _ in 0..8 {
        if h.find_text_in("Mouse cursor", inspector).is_some() {
            break;
        }
        h.scroll_over(inspector.center(), -200.0);
        h.idle_frame();
    }
    assert!(
        h.find_text_in("Mouse cursor", inspector).is_some(),
        "Slide Properties shows a Mouse cursor row"
    );
    let change = h.find_text("Change…").expect("Change… button");
    h.click_at(change);
    h.idle_frame();
    assert!(
        h.editor.ui.show_cursor_window,
        "Change… opens the Mouse dialog"
    );

    let crosshair = h.find_text("Crosshair").expect("Crosshair choice");
    h.click_at(crosshair);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.scenes[0].slides[0].cursor,
        Some(SlideCursor::Builtin {
            kind: BuiltinCursor::Crosshair
        })
    );
    assert!(!h.editor.ui.show_cursor_window, "picking a built-in closes");

    h.editor.run("edit.undo", json!({})).expect("undo");
    assert!(h.editor.session.course.scenes[0].slides[0].cursor.is_none());
}

#[test]
fn mouse_dialog_hotspot_picker_sets_and_applies_hotspot() {
    let mut h = TestHarness::new_with_size(
        course(json!({ "type": "picture", "src": "cursor.png", "hotspot_x": 0, "hotspot_y": 0 })),
        (1280.0, 800.0),
    );
    h.editor
        .add_raw_media("cursor.png".to_owned(), png(40, 20).into());
    crate::cursor_dialog::open_cursor_dialog(&mut h.editor);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor.ui.cursor_dialog.preview_texture_size,
        Some((40, 20)),
        "preview loaded the cursor picture"
    );
    let rect = h
        .editor
        .ui
        .cursor_dialog
        .preview_rect
        .expect("preview rect painted");
    let pos = egui::pos2(
        rect.min.x + rect.width() * 0.75,
        rect.min.y + rect.height() * 0.5,
    );
    h.click_at(pos);
    h.idle_frame();
    assert_eq!(
        (
            h.editor.ui.cursor_dialog.hotspot_x,
            h.editor.ui.cursor_dialog.hotspot_y
        ),
        (30, 10),
        "clicking the preview moves the hotspot"
    );

    let apply = h.find_text("Apply hotspot").expect("Apply hotspot button");
    h.click_at(apply);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.scenes[0].slides[0].cursor,
        Some(SlideCursor::Picture {
            src: "cursor.png".into(),
            hotspot_x: 30,
            hotspot_y: 10,
        })
    );
    h.editor.run("edit.undo", json!({})).expect("undo");
    assert_eq!(
        h.editor.session.course.scenes[0].slides[0].cursor,
        Some(SlideCursor::Picture {
            src: "cursor.png".into(),
            hotspot_x: 0,
            hotspot_y: 0,
        })
    );
}

#[test]
fn svg_cursor_preview_uses_natural_pixels_not_the_raster_target() {
    let mut h = TestHarness::new_with_size(
        course(json!({ "type": "picture", "src": "cursor.svg", "hotspot_x": 0, "hotspot_y": 0 })),
        (1280.0, 800.0),
    );
    h.editor.add_raw_media(
        "cursor.svg".to_owned(),
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"32\" height=\"32\" viewBox=\"0 0 32 32\"><rect width=\"32\" height=\"32\" fill=\"#336699\"/></svg>"
            .to_vec()
            .into(),
    );
    crate::cursor_dialog::open_cursor_dialog(&mut h.editor);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor.ui.cursor_dialog.preview_texture_size,
        Some((32, 32)),
        "an SVG preview reports its natural 32x32, not the 256x256 raster target"
    );
    let rect = h
        .editor
        .ui
        .cursor_dialog
        .preview_rect
        .expect("preview rect painted");
    h.click_at(rect.center());
    h.idle_frame();
    assert_eq!(
        (
            h.editor.ui.cursor_dialog.hotspot_x,
            h.editor.ui.cursor_dialog.hotspot_y
        ),
        (16, 16),
        "clicking the centre records the centre hotspot in natural pixels"
    );
}

#[test]
fn long_cursor_filename_keeps_the_change_button_inside_slide_properties() {
    let mut h = TestHarness::new_with_size(
        course(json!({
            "type": "picture",
            "src": "cursors/very-long-custom-pointer-name.png",
            "hotspot_x": 0, "hotspot_y": 0
        })),
        (1280.0, 1000.0),
    );
    h.editor.ui.properties_tab = PropertiesTab::Slide;
    h.frame(vec![]);
    let inspector = h.right_panel_rect();
    for _ in 0..8 {
        if h.find_text_in("Mouse cursor", inspector).is_some() {
            break;
        }
        h.scroll_over(inspector.center(), -200.0);
        h.idle_frame();
    }
    assert!(h.find_text_in("Mouse cursor", inspector).is_some());
    let change = h
        .find_text_in("Change…", inspector)
        .expect("Change… stays inside the inspector despite the long filename");
    h.click_at(change);
    h.idle_frame();
    assert!(
        h.editor.ui.show_cursor_window,
        "Change… opens the Mouse dialog"
    );
}

#[test]
fn importing_a_new_cursor_picture_clears_stale_dialog_hotspot_and_preview() {
    let mut h = TestHarness::new(course(json!({
        "type": "picture", "src": "a.png", "hotspot_x": 30, "hotspot_y": 10
    })));
    h.editor
        .add_raw_media("a.png".to_owned(), png(40, 20).into());
    crate::cursor_dialog::open_cursor_dialog(&mut h.editor);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        (
            h.editor.ui.cursor_dialog.hotspot_x,
            h.editor.ui.cursor_dialog.hotspot_y
        ),
        (30, 10),
        "the dialog opens on the slide's hotspot"
    );
    assert_eq!(
        h.editor.ui.cursor_dialog.preview_texture_size,
        Some((40, 20))
    );

    h.editor.pending_image_pick = Some(PendingImagePick::SlideCursor {
        slide: "s1".to_owned(),
    });
    let src = h
        .editor
        .import_image("b.png", &png(24, 24))
        .expect("new cursor picture imports");
    assert_eq!(src, "b.png");
    assert_eq!(
        (
            h.editor.ui.cursor_dialog.hotspot_x,
            h.editor.ui.cursor_dialog.hotspot_y
        ),
        (0, 0),
        "the dialog's hotspot resets to the new picture's, not the old (30, 10)"
    );
    assert!(
        h.editor.ui.cursor_dialog.preview_texture_size.is_none(),
        "the previous picture's preview size does not describe the new one"
    );
    assert_eq!(
        h.editor.session.course.scenes[0].slides[0].cursor,
        Some(SlideCursor::Picture {
            src: "b.png".into(),
            hotspot_x: 0,
            hotspot_y: 0,
        })
    );
}

#[test]
fn importing_a_picture_sets_the_slide_cursor() {
    let mut h = TestHarness::new(course(json!(null)));
    h.editor.pending_image_pick = Some(PendingImagePick::SlideCursor {
        slide: "s1".to_owned(),
    });
    let src = h
        .editor
        .import_image("new cursor.png", &png(40, 20))
        .expect("cursor picture imports");
    assert_eq!(
        h.editor.session.course.scenes[0].slides[0].cursor,
        Some(SlideCursor::Picture {
            src: src.clone(),
            hotspot_x: 0,
            hotspot_y: 0,
        })
    );
    assert!(
        h.editor.media_get(&src).is_some(),
        "picture stored in media"
    );
    h.editor.run("edit.undo", json!({})).expect("undo");
    assert!(h.editor.session.course.scenes[0].slides[0].cursor.is_none());
}
