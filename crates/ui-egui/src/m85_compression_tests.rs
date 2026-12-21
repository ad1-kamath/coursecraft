#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{MediaCompression, ObjectKind};
use coursecraft_engine::Session;
use serde_json::json;

use crate::ribbon::contextual;
use crate::ribbon::spec::{Action, CONTEXT_TABS, Context, ContextOp, UiMenu};
use crate::test_harness::TestHarness;

fn compression_of(h: &TestHarness, id: &str) -> Option<MediaCompression> {
    let slide = h.editor.session.course.slide(&h.editor.selection.slide)?;
    let (obj, _) = slide.object(id)?;
    match &obj.kind {
        ObjectKind::Audio { compression, .. } | ObjectKind::Video { compression, .. } => {
            *compression
        }
        _ => None,
    }
}

#[test]
fn m85_s5_ribbon_compression_menu_dispatches_set_media() {
    for (ctx_kind, id) in [
        (Context::Video, "video_opt.compression"),
        (Context::Audio, "audio_opt.compression"),
    ] {
        let tab = CONTEXT_TABS
            .iter()
            .find(|t| t.context == ctx_kind)
            .expect("context tab");
        let item = tab
            .tab
            .groups
            .iter()
            .flat_map(|g| g.items.iter())
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("{id} missing"));
        assert!(
            !matches!(item.action, Action::NotYet(_) | Action::NotPlanned(_)),
            "{id} still disabled in spec"
        );
        assert!(matches!(
            item.menu,
            crate::ribbon::spec::Menu::Ui(UiMenu::MediaCompression)
        ));
    }

    let mut h =
        TestHarness::new_with_size(Session::blank("Compression UI").course, (2400.0, 900.0));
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

    // Nothing selected -> unavailable.
    h.editor.selection.set_many(std::iter::empty::<&str>());
    assert!(contextual::available(&h.editor, ContextOp::MediaCompression).is_err());

    // Select audio, open Audio Tools › Options, open Compression menu, click Light.
    h.editor.selection.set_many(["aud1"]);
    h.editor.ui.ribbon.tab = "audio_options";
    h.idle_frame();
    assert!(contextual::available(&h.editor, ContextOp::MediaCompression).is_ok());

    let comp_pos = h
        .find_text_in("Compression", h.editor.ui.ribbon.rect)
        .expect("Audio Compression button");
    h.click_at(comp_pos);
    h.idle_frame();
    assert!(h.find_text("Course setting (default)").is_some());
    assert!(h.find_text("Original").is_some());
    assert!(h.find_text("High").is_some());
    assert!(h.find_text("Standard").is_some());
    let light_pos = h.find_text("Light").expect("Light menu item");
    h.click_at(light_pos);
    h.idle_frame();
    assert_eq!(compression_of(&h, "aud1"), Some(MediaCompression::Light));

    // Select video, open Video Tools › Options, open Compression menu, click Original.
    h.editor.selection.set_many(["vid1"]);
    h.editor.ui.ribbon.tab = "video_options";
    h.idle_frame();
    assert!(contextual::available(&h.editor, ContextOp::MediaCompression).is_ok());

    let comp_pos = h
        .find_text_in("Compression", h.editor.ui.ribbon.rect)
        .expect("Video Compression button");
    h.click_at(comp_pos);
    h.idle_frame();
    let orig_pos = h.find_text("Original").expect("Original menu item");
    h.click_at(orig_pos);
    h.idle_frame();
    assert_eq!(compression_of(&h, "vid1"), Some(MediaCompression::Original));

    // Re-open menu and verify checkmark is shown on the current value, then reset to Course setting.
    let comp_pos = h
        .find_text_in("Compression", h.editor.ui.ribbon.rect)
        .expect("Video Compression button");
    h.click_at(comp_pos);
    h.idle_frame();
    assert!(h.find_text("✓").is_some(), "active value shows checkmark");
    let course_pos = h
        .find_text("Course setting (default)")
        .expect("Course setting menu item");
    h.click_at(course_pos);
    h.idle_frame();
    assert_eq!(compression_of(&h, "vid1"), None);

    // Format inspector shows Compression combo for both audio and video and updates the model.
    h.editor.ui.properties_tab = crate::properties::PropertiesTab::Object;
    h.editor.selection.set_many(["aud1"]);
    // Compression is a More… row of the Audio section.
    h.editor
        .ui
        .panels
        .sections
        .set_more_open(crate::panels::Section::ObjectAudio, true);
    h.idle_frame();
    h.scroll_right_panel_to("Compression");
    h.pick_combo("Light", "High");
    h.idle_frame();
    assert_eq!(compression_of(&h, "aud1"), Some(MediaCompression::High));
}
