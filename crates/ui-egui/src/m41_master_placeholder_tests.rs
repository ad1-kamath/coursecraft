//! M41 task 8: editor fill flow for master placeholders, the Master View
//! dashed hints, and the masters panel's preserve lock and delete-unused flow.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::test_harness::TestHarness;
use crate::{EditorRequest, PendingImagePick};
use coursecraft_course::{Course, ObjectKind, PlaceholderKind};
use egui::pos2;
use serde_json::json;

fn png(w: u32, h: u32) -> Vec<u8> {
    let pixels = vec![200u8; (w as usize) * (h as usize) * 4];
    coursecraft_media::encode_png_rgba(w, h, &pixels).expect("png encodes")
}

/// One slide using master `m1`, which holds text, picture, media and two
/// content placeholders at known frames.
fn course() -> Course {
    serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m41-ph",
        "title": "Placeholders",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1", "title": "Master 1",
            "objects": [
                { "id": "ph_text", "placeholder": "text",
                  "kind": { "type": "text", "text": "",
                            "style": { "font": "Inter", "size": 31, "color": "#FF0000", "bold": true } },
                  "frame": { "x": 100, "y": 120, "w": 400, "h": 90 } },
                { "id": "ph_pic", "placeholder": "picture",
                  "kind": { "type": "image", "src": "", "alt": "" },
                  "frame": { "x": 700, "y": 120, "w": 300, "h": 300 } },
                { "id": "ph_media", "placeholder": "media",
                  "kind": { "type": "video", "src": "" },
                  "frame": { "x": 100, "y": 450, "w": 300, "h": 200 } },
                { "id": "ph_content", "placeholder": "content",
                  "kind": { "type": "text", "text": "" },
                  "frame": { "x": 500, "y": 450, "w": 400, "h": 150 } },
                { "id": "ph_content2", "placeholder": "content",
                  "kind": { "type": "text", "text": "" },
                  "frame": { "x": 950, "y": 450, "w": 250, "h": 150 } }
            ]
        }],
        "scenes": [{
            "id": "sc1", "title": "Scene 1",
            "slides": [{ "id": "s1", "title": "Hello Title", "master": "m1", "objects": [] }]
        }]
    }))
    .expect("valid course")
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(course(), (1600.0, 1000.0));
    h.editor.ui.ribbon.visible = true;
    h.idle_frame();
    h
}

/// Screen position of the centre of slide-space point `(x, y)`.
fn slide_point(h: &TestHarness, x: f32, y: f32) -> egui::Pos2 {
    let rect = h.editor.ui.last_slide_rect.expect("slide rect");
    pos2(
        rect.min.x + x * rect.width() / 1280.0,
        rect.min.y + y * rect.height() / 720.0,
    )
}

#[test]
fn m100_s15c_right_click_delete_and_restore_on_canvas() {
    let mut h = harness();
    h.right_click_at(slide_point(&h, 300.0, 165.0));
    h.idle_frame();
    assert_eq!(h.editor.ui.context_placeholder.as_deref(), Some("ph_text"));
    let delete = h.find_text_last("Delete").expect("placeholder menu");
    h.click_at(delete);
    h.idle_frame();
    assert_eq!(
        h.editor.session.course.scenes[0].slides[0].hidden_placeholders,
        ["ph_text"]
    );
    // Stay clear of the empty slide's central quick-insert buttons.
    h.right_click_at(slide_point(&h, 1100.0, 390.0));
    h.idle_frame();
    assert_eq!(h.editor.ui.context_placeholder, None);
    let restore = h
        .find_text("Restore placeholders")
        .expect("background menu");
    h.click_at(restore);
    h.idle_frame();
    assert!(
        h.editor.session.course.scenes[0].slides[0]
            .hidden_placeholders
            .is_empty()
    );
}

#[test]
fn m100_s15c_ui_border_click_selects_inside_click_types_and_delete_removes() {
    let mut h = TestHarness::new_with_size(course(), (1280.0, 720.0));
    h.idle_frame();
    let menu = |h: &mut TestHarness, navigator: bool| {
        if navigator {
            let pos = h
                .last_widgets
                .iter()
                .find(|w| {
                    w.label
                        .as_deref()
                        .is_some_and(|l| l.contains("Slide Hello Title"))
                })
                .unwrap()
                .bounds
                .center();
            h.right_click_at(pos);
        } else {
            h.editor.ui.last_active_area = crate::ActiveArea::Canvas;
            h.press(egui::Key::F10, egui::Modifiers::SHIFT);
        }
        h.idle_frame();
        let expected = if navigator {
            "Reset slide"
        } else {
            "Insert Picture…"
        };
        assert!(h.find_text(expected).is_some(), "missing {expected}");
        h.find_text("Restore placeholders")
    };
    for navigator in [false, true] {
        assert!(menu(&mut h, navigator).is_none());
        h.press(egui::Key::Escape, egui::Modifiers::NONE);
        h.idle_frame();
    }
    h.click_at(slide_point(&h, 102.0, 165.0));
    assert_eq!(h.editor.ui.selected_placeholder.as_deref(), Some("ph_text"));
    assert!(h.editor.ui.inline_edit.is_none());
    h.press(egui::Key::Delete, egui::Modifiers::NONE);
    for navigator in [false, true] {
        h.idle_frame();
        assert_eq!(
            h.editor.session.course.scenes[0].slides[0].hidden_placeholders,
            ["ph_text"]
        );
        let restore = menu(&mut h, navigator)
            .unwrap_or_else(|| panic!("missing restore, navigator={navigator}"));
        h.click_at(restore);
        h.idle_frame();
        assert!(
            h.editor.session.course.scenes[0].slides[0]
                .hidden_placeholders
                .is_empty()
        );
        h.editor.session.execute("edit.undo", &json!({})).unwrap();
    }
    h.editor.session.execute("edit.undo", &json!({})).unwrap();
    h.idle_frame();
    h.click_at(slide_point(&h, 300.0, 165.0));
    assert!(h.editor.ui.inline_edit.is_some());
}

#[test]
fn m100_s15c_edit_state_mode_suppresses_placeholder_hover_and_click() {
    let mut h = harness();
    h.editor
        .session
        .execute(
            "object.add",
            &json!({
                "slide": "s1",
                "id": "btn1",
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#2F6FEB" },
                "frame": { "x": 1000, "y": 40, "w": 180, "h": 60 }
            }),
        )
        .expect("add button");
    h.editor
        .session
        .execute(
            "object.add_state",
            &json!({ "slide": "s1", "object": "btn1", "state": { "name": "hover", "fill": "#FFAA00" } }),
        )
        .expect("add hover state");
    h.idle_frame();

    let border_pos = slide_point(&h, 102.0, 165.0);
    // Outside Edit-State Mode, hovering the unfilled placeholder shows its help tooltip.
    let outside_tip = h.probe_tooltip(border_pos);
    assert!(
        outside_tip
            .as_deref()
            .is_some_and(|t| t.contains("Unfilled placeholders are never shown to learners")),
        "expected placeholder hover tooltip outside Edit-State Mode, got {outside_tip:?}"
    );

    // Move away briefly so the tooltip closes, then enter Edit-State Mode.
    h.hover_at(slide_point(&h, 1100.0, 390.0));
    h.editor.enter_edit_state("s1", "btn1", "hover");
    assert!(h.editor.is_editing_custom_state());
    h.idle_frame();

    let edit_state_tip = h.probe_tooltip(border_pos);
    assert!(
        !edit_state_tip
            .as_deref()
            .is_some_and(|t| t.contains("Unfilled placeholders are never shown to learners")),
        "placeholder hover tooltip must not appear in Edit-State Mode, got {edit_state_tip:?}"
    );

    h.click_at(border_pos);
    h.idle_frame();
    assert_eq!(h.editor.ui.selected_placeholder, None);
}

#[test]
fn slide_canvas_click_fills_text_placeholder_and_selects_it() {
    let mut h = harness();
    assert!(
        h.find_text("Click to add text").is_some(),
        "the unfilled text placeholder shows its hint"
    );
    h.click_at(slide_point(&h, 300.0, 165.0));
    h.idle_frame();
    let slide = h.editor.session.course.play_slide("s1").expect("slide");
    let object = slide
        .object("ph_text")
        .expect("filled object on the slide")
        .0;
    assert_eq!(object.placeholder, None);
    assert_eq!(object.frame.x, 100.0);
    match &object.kind {
        ObjectKind::Text { style, .. } => {
            assert_eq!(style.size, 31.0);
            assert_eq!(style.color.0, "#FF0000");
        }
        other => panic!("filled kind is {other:?}"),
    }
    assert_eq!(h.editor.selection.object.as_deref(), Some("ph_text"));
    assert!(
        h.find_text("Click to add text").is_none(),
        "a filled placeholder shows no hint"
    );

    h.editor.run("edit.undo", json!({})).expect("undo");
    assert!(
        h.editor
            .session
            .course
            .play_slide("s1")
            .expect("slide")
            .object("ph_text")
            .is_none()
    );
}

#[test]
fn slide_canvas_click_picture_placeholder_picks_then_fills() {
    let mut h = harness();
    let requests = h.click_at_requests(slide_point(&h, 850.0, 270.0));
    h.idle_frame();
    assert!(
        requests.contains(&EditorRequest::PickImage),
        "clicking asks for a picture: {requests:?}"
    );
    assert_eq!(
        h.editor.pending_image_pick,
        Some(PendingImagePick::PlaceholderFill {
            slide: "s1".into(),
            placeholder: "ph_pic".into(),
            video: false,
        })
    );
    let src = h
        .editor
        .import_image("photo.png", &png(60, 40))
        .expect("import fills");
    let object = h
        .editor
        .session
        .course
        .play_slide("s1")
        .expect("slide")
        .object("ph_pic")
        .expect("filled picture")
        .0;
    match &object.kind {
        ObjectKind::Image { src: got, .. } => assert_eq!(*got, src),
        other => panic!("filled kind is {other:?}"),
    }
    assert_eq!(object.frame.w, 300.0, "at the placeholder's frame");
    assert!(h.editor.pending_image_pick.is_none());
}

#[test]
fn slide_canvas_click_media_placeholder_picks_video_then_fills() {
    let mut h = harness();
    let requests = h.click_at_requests(slide_point(&h, 250.0, 550.0));
    h.idle_frame();
    assert!(requests.contains(&EditorRequest::PickVideo), "{requests:?}");
    assert_eq!(
        h.editor.pending_image_pick,
        Some(PendingImagePick::PlaceholderFill {
            slide: "s1".into(),
            placeholder: "ph_media".into(),
            video: true,
        })
    );
    let src = h
        .editor
        .import_video("movie.mp4", b"not a real mp4")
        .expect("video import fills");
    let object = h
        .editor
        .session
        .course
        .play_slide("s1")
        .expect("slide")
        .object("ph_media")
        .expect("filled video")
        .0;
    match &object.kind {
        ObjectKind::Video { src: got, .. } => assert_eq!(*got, src),
        other => panic!("filled kind is {other:?}"),
    }
}

#[test]
fn content_placeholder_offers_text_or_picture() {
    let mut h = harness();
    h.click_at(slide_point(&h, 700.0, 525.0));
    h.idle_frame();
    assert!(
        h.editor.ui.placeholder_choice.is_some(),
        "clicking content opens its choice"
    );
    let add_text = h.find_text("Add text").expect("Add text choice");
    h.click_at(add_text);
    h.idle_frame();
    let slide = h.editor.session.course.play_slide("s1").expect("slide");
    assert!(matches!(
        slide.object("ph_content").expect("filled text").0.kind,
        ObjectKind::Text { .. }
    ));

    // The second content placeholder, filled with a picture instead.
    h.click_at(slide_point(&h, 1075.0, 525.0));
    h.idle_frame();
    assert!(h.editor.ui.placeholder_choice.is_some());
    let add_pic = h.find_text("Add picture").expect("Add picture choice");
    h.click_at(add_pic);
    h.idle_frame();
    assert_eq!(
        h.editor.pending_image_pick,
        Some(PendingImagePick::PlaceholderFill {
            slide: "s1".into(),
            placeholder: "ph_content2".into(),
            video: false,
        })
    );
    h.editor
        .import_image("pic2.png", &png(20, 20))
        .expect("picture fills content");
    let slide = h.editor.session.course.play_slide("s1").expect("slide");
    assert!(matches!(
        slide.object("ph_content2").expect("filled").0.kind,
        ObjectKind::Image { .. }
    ));
}

#[test]
fn master_view_placeholder_shows_label_and_stays_selectable() {
    let mut h = harness();
    h.editor.enter_master_view();
    h.idle_frame();
    h.editor.selection.slide = "m1".into();
    h.idle_frame();
    assert!(
        h.find_text("Text placeholder").is_some(),
        "Master View labels the placeholder by kind"
    );
    h.click_at(slide_point(&h, 300.0, 165.0));
    h.idle_frame();
    assert_eq!(
        h.editor.selection.object.as_deref(),
        Some("ph_text"),
        "a placeholder is selectable in Master View"
    );
    // Clicking it there does not fill anything on the master.
    let master = h.editor.session.course.master("m1").expect("master");
    assert_eq!(master.objects.len(), 5);
    assert!(master.objects.iter().all(|o| o.placeholder.is_some()));
}

#[test]
fn ribbon_preserve_and_title_toggles_act_on_the_master() {
    let mut h = harness();
    h.editor.enter_master_view();
    h.idle_frame();
    h.editor.selection.slide = "m1".into();
    h.idle_frame();

    let preserve = h.find_text("Preserve").expect("Preserve toggle");
    h.click_at(preserve);
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor
            .session
            .course
            .master("m1")
            .expect("master")
            .preserve
    );

    let title = h
        .find_texts("Title")
        .into_iter()
        .next()
        .expect("Title checkbox");
    h.click_at(title);
    h.idle_frame();
    let master = h.editor.session.course.master("m1").expect("master");
    assert!(
        master
            .objects
            .iter()
            .any(|o| o.placeholder == Some(PlaceholderKind::Title))
    );

    let title = h
        .find_texts("Title")
        .into_iter()
        .next()
        .expect("Title checkbox");
    h.click_at(title);
    h.idle_frame();
    let master = h.editor.session.course.master("m1").expect("master");
    assert!(
        master
            .objects
            .iter()
            .all(|o| o.placeholder != Some(PlaceholderKind::Title))
    );
}

#[test]
fn ribbon_insert_placeholder_menu_adds_the_picked_kind() {
    let mut h = harness();
    h.editor.enter_master_view();
    h.idle_frame();
    h.editor.selection.slide = "m1".into();
    h.idle_frame();

    let button = h
        .find_text("Insert\nPlaceholder")
        .or_else(|| h.find_text("Insert Placeholder"))
        .expect("Insert Placeholder split button");
    h.click_at(button);
    h.idle_frame();
    let media = h.find_text("Media").expect("Media menu entry");
    h.click_at(media);
    h.idle_frame();
    let master = h.editor.session.course.master("m1").expect("master");
    assert!(
        master
            .objects
            .iter()
            .any(|o| o.placeholder == Some(PlaceholderKind::Media)
                && matches!(o.kind, ObjectKind::Video { .. }))
    );
    let added = master
        .objects
        .iter()
        .filter(|o| o.placeholder == Some(PlaceholderKind::Media))
        .count();
    assert_eq!(added, 2, "the menu added a second media placeholder");
}

#[test]
fn masters_panel_delete_unused_asks_with_the_count_then_deletes() {
    let mut c = course();
    let mut unused = c.masters[0].clone();
    unused.id = "m_unused".into();
    unused.title = "Unused".into();
    unused.preserve = false;
    c.masters.push(unused);
    let mut kept = c.masters[0].clone();
    kept.id = "m_kept".into();
    kept.title = "Kept".into();
    kept.preserve = true;
    c.masters.push(kept);

    let mut h = TestHarness::new_with_size(c, (1280.0, 1000.0));
    h.idle_frame();
    h.editor.enter_master_view();
    h.idle_frame();
    h.editor.selection.slide = "m1".into();
    h.idle_frame();

    let button = h
        .find_text("Delete unused masters (1)")
        .expect("Delete unused masters button with its count");
    h.click_at(button);
    h.idle_frame();
    assert!(
        h.editor.ui.pending_delete_unused_masters,
        "the panel action asks first"
    );
    assert!(
        h.find_text_containing("1 unused master(s)").is_some(),
        "the confirmation lists how many"
    );
    // Nothing deleted yet.
    assert!(h.editor.session.course.master("m_unused").is_some());

    let confirm = h
        .find_text_last("Delete unused masters")
        .expect("confirmation button");
    h.click_at(confirm);
    h.idle_frame();
    assert!(h.editor.session.course.master("m_unused").is_none());
    assert!(h.editor.session.course.master("m_kept").is_some());
    assert!(h.editor.session.course.master("m1").is_some());
}

/// A master with a full-slide background shape *behind* a text placeholder.
fn master_with_background_shape_course() -> Course {
    serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m41-ph-z",
        "title": "Placeholders Z",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1", "title": "Master 1",
            "objects": [
                { "id": "bg", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                  "frame": { "x": 0, "y": 0, "w": 1280, "h": 720 } },
                { "id": "ph_text", "placeholder": "text",
                  "kind": { "type": "text", "text": "" },
                  "frame": { "x": 100, "y": 120, "w": 400, "h": 90 } }
            ]
        }],
        "scenes": [{
            "id": "sc1", "title": "Scene 1",
            "slides": [{ "id": "s1", "title": "Hello", "master": "m1", "objects": [] }]
        }]
    }))
    .expect("valid course")
}

#[test]
fn master_view_click_picks_the_placeholder_above_the_background_shape() {
    let mut h = TestHarness::new_with_size(master_with_background_shape_course(), (1600.0, 1000.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.enter_master_view();
    h.idle_frame();
    h.editor.selection.slide = "m1".into();
    h.idle_frame();

    // Inside the placeholder (and inside the full-slide shape behind it):
    // the placeholder is on top in the master's own order and must win.
    h.click_at(slide_point(&h, 300.0, 165.0));
    h.idle_frame();
    assert_eq!(
        h.editor.selection.object.as_deref(),
        Some("ph_text"),
        "the placeholder above the shape is picked, not the shape behind it"
    );

    // The selected placeholder shows resize handles: dragging the
    // bottom-right corner grows its frame.
    let corner = slide_point(&h, 500.0, 210.0);
    let delta = slide_point(&h, 560.0, 240.0) - corner;
    h.drag_by(corner, delta, 4, egui::Modifiers::NONE);
    h.idle_frame();
    let master = h.editor.session.course.master("m1").expect("master");
    let ph = master
        .objects
        .iter()
        .find(|o| o.id == "ph_text")
        .expect("ph_text");
    assert!(
        ph.frame.w > 400.0,
        "resize handle grew the placeholder: {:?}",
        ph.frame
    );
    assert!(
        ph.frame.h > 90.0,
        "resize handle grew the placeholder: {:?}",
        ph.frame
    );
}

#[test]
fn master_view_hidden_placeholder_is_not_drawn_or_picked() {
    let mut c = master_with_background_shape_course();
    c.masters[0]
        .objects
        .iter_mut()
        .find(|o| o.id == "ph_text")
        .expect("ph_text")
        .editor_hidden = true;
    let mut h = TestHarness::new_with_size(c, (1600.0, 1000.0));
    h.editor.ui.ribbon.visible = true;
    h.editor.enter_master_view();
    h.idle_frame();
    h.editor.selection.slide = "m1".into();
    h.idle_frame();
    assert!(
        h.find_text("Text placeholder").is_none(),
        "an editor-hidden placeholder draws no hint"
    );
    h.click_at(slide_point(&h, 300.0, 165.0));
    h.idle_frame();
    assert_ne!(
        h.editor.selection.object.as_deref(),
        Some("ph_text"),
        "an editor-hidden placeholder is not picked"
    );
}

#[test]
fn placeholder_hints_stay_off_the_canvas_while_editing_a_layer() {
    let mut h = harness();
    let layer_id = h
        .editor
        .run(
            "layer.add",
            serde_json::json!({ "slide": "s1", "name": "Feedback" }),
        )
        .expect("layer added")["id"]
        .as_str()
        .expect("layer id")
        .to_owned();
    h.editor.selection.layer = Some(layer_id.clone());
    h.idle_frame();
    assert!(
        h.find_text("Click to add text").is_none(),
        "no placeholder hint paints over a layer being edited"
    );
    h.click_at(slide_point(&h, 300.0, 165.0));
    h.idle_frame();
    let slide = h.editor.session.course.play_slide("s1").expect("slide");
    assert!(
        slide.object("ph_text").is_none(),
        "clicking through a layer must not fill the base placeholder"
    );
    assert_eq!(h.editor.selection.layer.as_deref(), Some(layer_id.as_str()));
}

#[test]
fn content_choice_closes_when_master_graphics_are_hidden() {
    let mut h = harness();
    h.click_at(slide_point(&h, 700.0, 525.0));
    h.idle_frame();
    assert!(h.editor.ui.placeholder_choice.is_some(), "choice menu open");
    h.editor
        .run(
            "slide.update",
            serde_json::json!({ "slide": "s1", "hide_master_graphics": true }),
        )
        .expect("hide master graphics");
    h.idle_frame();
    assert!(
        h.editor.ui.placeholder_choice.is_none(),
        "the choice popup closes with the hints it belongs to"
    );
}

#[test]
fn audio_import_is_not_swallowed_by_a_pending_video_placeholder_fill() {
    let mut h = harness();
    h.click_at(slide_point(&h, 250.0, 550.0));
    h.idle_frame();
    assert_eq!(
        h.editor.pending_image_pick,
        Some(PendingImagePick::PlaceholderFill {
            slide: "s1".into(),
            placeholder: "ph_media".into(),
            video: true,
        })
    );
    // Cancelling the video picker and importing audio instead must not be
    // consumed (and deleted) by the pending video fill.
    let src = h
        .editor
        .import_audio("sound.mp3", b"not a real mp3")
        .expect("audio import succeeds");
    assert!(!src.is_empty());
    assert_eq!(
        h.editor.pending_image_pick,
        Some(PendingImagePick::PlaceholderFill {
            slide: "s1".into(),
            placeholder: "ph_media".into(),
            video: true,
        }),
        "the pending video fill is left for a video pick"
    );
    let slide = h.editor.session.course.play_slide("s1").expect("slide");
    assert!(slide.object("ph_media").is_none(), "nothing was filled");
}

#[test]
fn m90b_5_placeholder_prompt_uses_style_size_and_muted_colour() {
    use crate::canvas::placeholder_prompt_style;
    use coursecraft_course::Object;

    let title_obj: Object = serde_json::from_value(json!({
        "id": "ph_title",
        "placeholder": "title",
        "kind": { "type": "text", "text": "",
                  "style": { "font": "Inter", "size": 36.0, "color": "#112233", "bold": true } },
        "frame": { "x": 60, "y": 40, "w": 1160, "h": 100 }
    }))
    .expect("title object");

    let body_obj: Object = serde_json::from_value(json!({
        "id": "ph_body",
        "placeholder": "text",
        "kind": { "type": "text", "text": "",
                  "style": { "font": "Inter", "size": 20.0, "color": "#112233", "bold": false } },
        "frame": { "x": 60, "y": 160, "w": 1160, "h": 400 }
    }))
    .expect("body object");

    let mut bad_obj = body_obj.clone();
    if let ObjectKind::Text { style, .. } = &mut bad_obj.kind {
        style.size = f32::NAN;
    }

    let fallback = egui::Color32::from_rgb(20, 20, 20);
    let title_style = placeholder_prompt_style(&title_obj, 1.0, fallback);
    let title_half = placeholder_prompt_style(&title_obj, 0.5, fallback);
    let body_style = placeholder_prompt_style(&body_obj, 1.0, fallback);
    let bad_style = placeholder_prompt_style(&bad_obj, f32::NAN, fallback);

    assert!(
        title_style.px > body_style.px,
        "title prompt ({}) should be larger than body prompt ({})",
        title_style.px,
        body_style.px
    );
    assert!(
        title_style.px > coursecraft_render::SIZE_BODY * 2.0,
        "title prompt ({}) should be much larger than UI body size ({})",
        title_style.px,
        coursecraft_render::SIZE_BODY
    );
    assert!(
        (title_half.px - title_style.px * 0.5).abs() < 0.01,
        "prompt size should scale with zoom: half={} full={}",
        title_half.px,
        title_style.px
    );
    assert_eq!(title_style.weight, 700, "bold title uses weight 700");
    assert_eq!(body_style.weight, 400, "regular body uses weight 400");
    assert!(
        title_style.color.a() < 255,
        "prompt colour should be muted (alpha < 255), got {}",
        title_style.color.a()
    );
    assert!(
        bad_style.px.is_finite() && bad_style.px >= 6.0,
        "non-finite inputs must produce a safe positive font size, got {}",
        bad_style.px
    );
}

#[test]
fn m90b_5_title_placeholder_prompt_renders_larger_and_clipped_on_canvas() {
    let c: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m90b-5-canvas",
        "title": "Prompt Size",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1", "title": "Master 1",
            "objects": [
                { "id": "ph_title", "placeholder": "title",
                  "kind": { "type": "text", "text": "",
                            "style": { "font": "Inter", "size": 44, "color": "#111111", "bold": true } },
                  "frame": { "x": 80, "y": 60, "w": 1120, "h": 110 } },
                { "id": "ph_text", "placeholder": "text",
                  "kind": { "type": "text", "text": "",
                            "style": { "font": "Inter", "size": 20, "color": "#111111", "bold": false } },
                  "frame": { "x": 80, "y": 200, "w": 1120, "h": 420 } }
            ]
        }],
        "scenes": [{
            "id": "sc1", "title": "Scene 1",
            "slides": [{ "id": "s1", "title": "Slide 1", "master": "m1", "objects": [] }]
        }]
    }))
    .expect("valid course");

    let mut h = TestHarness::new_with_size(c, (1600.0, 1000.0));
    h.idle_frame();
    let shapes = h.frame_shapes(vec![]);

    let find_text_shape = |needle: &str| -> Option<(f32, u8, egui::Rect)> {
        for cs in &shapes {
            if let egui::Shape::Text(ts) = &cs.shape
                && ts.galley.text() == needle
                && let Some(sec) = ts.galley.job.sections.first()
            {
                return Some((sec.format.font_id.size, sec.format.color.a(), cs.clip_rect));
            }
        }
        None
    };

    let (title_px, title_alpha, title_clip) =
        find_text_shape("Click to add title").expect("title prompt painted");
    let (body_px, _body_alpha, _body_clip) =
        find_text_shape("Click to add text").expect("body prompt painted");

    assert!(
        title_px > body_px * 1.5,
        "title prompt ({title_px} px) should be substantially larger than body prompt ({body_px} px)"
    );
    assert!(
        title_alpha < 255,
        "title prompt alpha ({title_alpha}) should be muted"
    );

    let title_min = slide_point(&h, 80.0, 60.0);
    let title_max = slide_point(&h, 1200.0, 170.0);
    let title_screen_rect = egui::Rect::from_min_max(title_min, title_max);
    assert!(
        title_clip.min.x >= title_screen_rect.min.x - 0.5
            && title_clip.min.y >= title_screen_rect.min.y - 0.5
            && title_clip.max.x <= title_screen_rect.max.x + 0.5
            && title_clip.max.y <= title_screen_rect.max.y + 0.5,
        "title prompt clip rect {title_clip:?} must stay within placeholder rect {title_screen_rect:?}"
    );
}

#[test]
fn m90b_5_zoomed_placeholder_prompt_stays_clipped_to_canvas_viewport() {
    let c: Course = serde_json::from_value(json!({
        "schema_version": 1,
        "id": "m90b-5-zoom-clip",
        "title": "Zoomed Prompt Clip",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{
            "id": "m1", "title": "Master 1",
            "objects": [
                { "id": "ph_title", "placeholder": "title",
                  "kind": { "type": "text", "text": "",
                            "style": { "font": "Inter", "size": 44, "color": "#111111", "bold": true } },
                  "frame": { "x": 80, "y": 60, "w": 1120, "h": 110 } },
                { "id": "ph_offscreen", "placeholder": "text",
                  "kind": { "type": "text", "text": "",
                            "style": { "font": "Inter", "size": 20, "color": "#111111", "bold": false } },
                  "frame": { "x": 1000, "y": 580, "w": 240, "h": 100 } }
            ]
        }],
        "scenes": [{
            "id": "sc1", "title": "Scene 1",
            "slides": [{ "id": "s1", "title": "Slide 1", "master": "m1", "objects": [] }]
        }]
    }))
    .expect("valid course");

    let mut h = TestHarness::new_with_size(c, (1600.0, 1000.0));
    h.editor.ui.zoom = crate::ZoomLevel::Percent200;
    h.idle_frame();
    h.idle_frame();
    let shapes = h.frame_shapes(vec![]);

    let title_clip = shapes
        .iter()
        .find_map(|cs| {
            if let egui::Shape::Text(ts) = &cs.shape
                && ts.galley.text() == "Click to add title"
            {
                Some(cs.clip_rect)
            } else {
                None
            }
        })
        .expect("title prompt painted at 200% zoom");

    let title_min = slide_point(&h, 80.0, 60.0);
    let title_max = slide_point(&h, 1200.0, 170.0);
    let title_screen_rect = egui::Rect::from_min_max(title_min, title_max);
    let zoom_hud = h
        .editor
        .ui
        .last_zoom_hud_rect
        .expect("canvas zoom HUD rect recorded");
    let viewport_right = zoom_hud.max.x + 9.0;

    assert!(
        title_screen_rect.max.x > viewport_right + 100.0,
        "at 200% zoom the placeholder ({title_screen_rect:?}) should overflow the canvas viewport right edge ({viewport_right})"
    );
    assert!(
        title_clip.min.x >= title_screen_rect.min.x - 0.5
            && title_clip.min.y >= title_screen_rect.min.y - 0.5
            && title_clip.max.x <= title_screen_rect.max.x + 0.5
            && title_clip.max.y <= title_screen_rect.max.y + 0.5,
        "zoomed prompt clip rect {title_clip:?} must stay within placeholder rect {title_screen_rect:?}"
    );
    assert!(
        title_clip.max.x <= viewport_right,
        "zoomed prompt clip rect {title_clip:?} must stay within the canvas viewport right edge ({viewport_right}) instead of bleeding over panels"
    );

    let offscreen_emitted = shapes.iter().any(
        |cs| matches!(&cs.shape, egui::Shape::Text(ts) if ts.galley.text() == "Click to add text"),
    );
    assert!(
        !offscreen_emitted,
        "a placeholder completely outside the canvas viewport should not emit a prompt text shape"
    );
}
