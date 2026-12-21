#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::ObjectKind;
use coursecraft_engine::Session;
use serde_json::json;

use crate::properties::PropertiesTab;
use crate::ribbon::contextual;
use crate::ribbon::spec::{Action, CONTEXT_TABS, Context, ContextOp, Menu, UiMenu};
use crate::test_harness::TestHarness;

fn video_new_window(h: &TestHarness, id: &str) -> bool {
    let slide = h
        .editor
        .session
        .course
        .slide(&h.editor.selection.slide)
        .unwrap();
    let (obj, _) = slide.object(id).unwrap();
    match &obj.kind {
        ObjectKind::Video { new_window, .. } => *new_window,
        other => panic!("expected Video, got {other:?}"),
    }
}

fn find_checkbox_on_row(h: &mut TestHarness, row_label: &str) -> egui::Pos2 {
    let label_y = h
        .scroll_right_panel_to(row_label)
        .or_else(|| h.find_text(row_label))
        .unwrap_or_else(|| panic!("row label '{row_label}' not found"))
        .y;
    h.last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::CheckBox
                && (w.bounds.center().y - label_y).abs() < 14.0
        })
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| panic!("checkbox on row '{row_label}' not found"))
}

#[test]
fn m85_s8_ribbon_show_video_mode_and_inspector_toggle() {
    let tab = CONTEXT_TABS
        .iter()
        .find(|t| t.context == Context::Video)
        .expect("Video context tab");
    let item = tab
        .tab
        .groups
        .iter()
        .flat_map(|g| g.items.iter())
        .find(|i| i.id == "video_opt.show")
        .expect("video_opt.show missing");
    assert!(
        !matches!(item.action, Action::NotYet(_) | Action::NotPlanned(_)),
        "video_opt.show still disabled in spec"
    );
    assert!(matches!(item.menu, Menu::Ui(UiMenu::VideoShowMode)));

    let mut h =
        TestHarness::new_with_size(Session::blank("Video Window UI").course, (2400.0, 900.0));
    h.editor.ui.ribbon.visible = true;
    let slide_id = h.editor.session.course.scenes[0].slides[0].id.clone();
    h.editor.selection = crate::Selection::new(slide_id.clone());

    h.editor
        .run(
            "object.add",
            json!({
                "slide": slide_id,
                "id": "aud1",
                "kind": { "type": "audio", "src": "voice.wav" },
                "frame": { "x": 40, "y": 40, "w": 48, "h": 48 }
            }),
        )
        .expect("add audio");
    h.editor
        .run(
            "object.add",
            json!({
                "slide": slide_id,
                "id": "vid1",
                "kind": { "type": "video", "src": "clip.mp4" },
                "frame": { "x": 120, "y": 40, "w": 320, "h": 180 }
            }),
        )
        .expect("add video");

    // Empty or audio selection -> unavailable.
    h.editor.selection.set_many(std::iter::empty::<&str>());
    assert!(contextual::available(&h.editor, ContextOp::VideoShowMode).is_err());
    h.editor.selection.set_many(["aud1"]);
    assert!(contextual::available(&h.editor, ContextOp::VideoShowMode).is_err());

    // Select video -> open Video Tools › Options -> Show Video menu -> pick In new window.
    h.editor.selection.set_many(["vid1"]);
    h.editor.ui.ribbon.tab = "video_options";
    h.idle_frame();
    assert!(contextual::available(&h.editor, ContextOp::VideoShowMode).is_ok());
    assert!(!video_new_window(&h, "vid1"));

    let show_pos = h
        .find_text_in("Show Video", h.editor.ui.ribbon.rect)
        .expect("Show Video ribbon button");
    h.click_at(show_pos);
    h.idle_frame();
    assert!(h.find_text("On slide").is_some());
    assert!(h.find_text("✓").is_some());
    let in_new_window = h
        .find_text("In new window")
        .expect("In new window menu item");
    h.click_at(in_new_window);
    h.idle_frame();
    assert!(video_new_window(&h, "vid1"));

    // Re-open menu and switch back to On slide.
    let show_pos = h
        .find_text_in("Show Video", h.editor.ui.ribbon.rect)
        .expect("Show Video ribbon button");
    h.click_at(show_pos);
    h.idle_frame();
    let on_slide = h.find_text("On slide").expect("On slide menu item");
    h.click_at(on_slide);
    h.idle_frame();
    assert!(!video_new_window(&h, "vid1"));

    // Format inspector checkbox toggles new_window via object.set_media and supports undo.
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.idle_frame();
    let cb_pos = find_checkbox_on_row(&mut h, "Show in new window");
    h.click_at(cb_pos);
    h.idle_frame();
    assert!(video_new_window(&h, "vid1"));

    let cb_pos = find_checkbox_on_row(&mut h, "Show in new window");
    h.click_at(cb_pos);
    h.idle_frame();
    assert!(!video_new_window(&h, "vid1"));

    h.editor
        .session
        .execute("edit.undo", &json!({}))
        .expect("undo");
    assert!(video_new_window(&h, "vid1"));
}
