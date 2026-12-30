//! Regression tests for M52 B-01: preserve full `ObjectKind` fields on
//! inspector media/image updates, Replace image/media, and AI Alt text apply.

use crate::properties::PropertiesTab;
use crate::test_harness::TestHarness;
use crate::{AiPurpose, MediaKind, PendingImagePick};
use coursecraft_ai::{AiConfig, ChatReply};
use coursecraft_course::{Course, CropRect, Cue, DashStyle, LineJoin, ObjectKind, ShapeKind, Trim};
use serde_json::json;

fn png_bytes() -> Vec<u8> {
    let pixels = vec![200_u8; 8 * 8 * 4];
    coursecraft_media::encode_png_rgba(8, 8, &pixels).expect("png")
}

fn minimal_course(objects_json: serde_json::Value) -> Course {
    let raw = json!({
        "schema_version": 1,
        "id": "m52-b01",
        "title": "M52 B-01",
        "slide_size": { "w": 1280, "h": 720 },
        "masters": [{ "id": "m1", "title": "Default", "objects": [] }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "objects": objects_json,
                "layers": [{
                    "id": "lay1",
                    "name": "Layer 1",
                    "objects": [{
                        "id": "layer_img",
                        "frame": { "x": 40, "y": 40, "w": 120, "h": 90 },
                        "kind": {
                            "type": "image",
                            "src": "media/old-layer.png",
                            "alt": "Layer photo",
                            "crop": { "x": 0.1, "y": 0.2, "w": 0.7, "h": 0.6 },
                            "outline": { "color": "#112233", "width": 3.0 },
                            "shape": "ellipse"
                        }
                    }]
                }]
            }]
        }]
    });
    serde_json::from_value(raw).expect("valid course")
}

fn find_widget_on_row(
    h: &mut TestHarness,
    row_label: &str,
    role: egui::accesskit::Role,
) -> egui::Pos2 {
    let label_y = h
        .scroll_right_panel_to(row_label)
        .or_else(|| h.find_text(row_label))
        .unwrap_or_else(|| panic!("row label '{row_label}' not found"))
        .y;
    h.last_widgets
        .iter()
        .find(|w| w.role == role && (w.bounds.center().y - label_y).abs() < 14.0)
        .map(|w| w.bounds.center())
        .unwrap_or_else(|| panic!("widget {role:?} on row '{row_label}' not found"))
}

#[test]
fn m52_b01_video_autoplay_and_src_preserve_cues_captions_trim_volume_poster() {
    let course = minimal_course(json!([{
        "id": "vid1",
        "frame": { "x": 40, "y": 40, "w": 320, "h": 180 },
        "kind": {
            "type": "video",
            "src": "media/clip.mp4",
            "autoplay": false,
            "captions": "media/clip.vtt",
            "volume": 0.65,
            "trim": { "start_ms": 500, "end_ms": 4500 },
            "cues": [{ "id": "cue1", "name": "Cue 1", "at_ms": 1500.0 }],
            "poster": "media/poster.png"
        }
    }]));

    let mut h = TestHarness::new_with_size(course, (1280.0, 1200.0));
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.editor.selection.set_many(["vid1"]);
    h.idle_frame();

    // Toggle Autoplay checkbox
    let autoplay_pos = find_widget_on_row(&mut h, "Autoplay", egui::accesskit::Role::CheckBox);
    h.click_at(autoplay_pos);
    h.idle_frame();

    // Edit Src text field and commit with Enter
    let src_pos = find_widget_on_row(&mut h, "File", egui::accesskit::Role::TextInput);
    h.type_field_then_enter(src_pos, "media/clip-v2.mp4");
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("vid1")
        .unwrap();
    let ObjectKind::Video {
        src,
        autoplay,
        captions,
        volume,
        trim,
        cuts: _,
        splits: _,
        cues,
        poster,
        compression,
        new_window,
        fade_in_ms,
        fade_out_ms,
        controls: _,
        rate: _,
        loop_playback: _,
        caption_tracks: _,
    } = &obj.kind
    else {
        panic!("expected Video");
    };
    assert_eq!(*compression, None);
    assert!(!*new_window);
    assert_eq!((*fade_in_ms, *fade_out_ms), (0, 0));
    assert_eq!(src, "media/clip-v2.mp4");
    assert!(*autoplay);
    assert_eq!(captions.as_deref(), Some("media/clip.vtt"));
    assert!((*volume - 0.65).abs() < 1e-5);
    assert_eq!(
        *trim,
        Some(Trim {
            start_ms: 500,
            end_ms: Some(4500),
        })
    );
    assert_eq!(
        cues.as_slice(),
        &[Cue {
            id: "cue1".to_owned(),
            name: "Cue 1".to_owned(),
            at_ms: 1500.0,
            pause: false,
        }]
    );
    assert_eq!(poster.as_deref(), Some("media/poster.png"));
}

#[test]
fn m52_b01_audio_autoplay_and_src_preserve_captions_trim_volume() {
    let course = minimal_course(json!([{
        "id": "aud1",
        "frame": { "x": 40, "y": 40, "w": 48, "h": 48 },
        "kind": {
            "type": "audio",
            "src": "media/narration.mp3",
            "autoplay": false,
            "captions": "media/narration.vtt",
            "volume": 0.4,
            "trim": { "start_ms": 200, "end_ms": 3000 }
        }
    }]));

    let mut h = TestHarness::new_with_size(course, (1280.0, 1200.0));
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.editor.selection.set_many(["aud1"]);
    h.idle_frame();

    let autoplay_pos = find_widget_on_row(&mut h, "Autoplay", egui::accesskit::Role::CheckBox);
    h.click_at(autoplay_pos);
    h.idle_frame();

    let src_pos = find_widget_on_row(&mut h, "File", egui::accesskit::Role::TextInput);
    h.type_field_then_enter(src_pos, "media/narration-v2.mp3");
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("aud1")
        .unwrap();
    let ObjectKind::Audio {
        src,
        autoplay,
        captions,
        volume,
        trim,
        cuts: _,
        splits: _,
        compression,
        fade_in_ms,
        fade_out_ms,
        loop_playback,
        ..
    } = &obj.kind
    else {
        panic!("expected Audio");
    };
    assert_eq!(*compression, None);
    assert_eq!((*fade_in_ms, *fade_out_ms), (0, 0));
    assert!(!*loop_playback);
    assert_eq!(src, "media/narration-v2.mp3");
    assert!(*autoplay);
    assert_eq!(captions.as_deref(), Some("media/narration.vtt"));
    assert!((*volume - 0.4).abs() < 1e-5);
    assert_eq!(
        *trim,
        Some(Trim {
            start_ms: 200,
            end_ms: Some(3000),
        })
    );
}

#[test]
fn m52_b01_image_alt_and_shape_preserve_crop_and_outline() {
    let course = minimal_course(json!([{
        "id": "img1",
        "frame": { "x": 40, "y": 40, "w": 200, "h": 150 },
        "kind": {
            "type": "image",
            "src": "media/photo.png",
            "alt": "Initial alt",
            "crop": { "x": 0.1, "y": 0.15, "w": 0.75, "h": 0.65 },
            "outline": { "color": "#224466", "width": 2.5, "dash": "dash", "join": "round" },
            "shape": "rounded_rectangle"
        }
    }]));

    let mut h = TestHarness::new_with_size(course, (1280.0, 1200.0));
    h.editor.ui.properties_tab = PropertiesTab::Object;
    h.editor.selection.set_many(["img1"]);
    h.idle_frame();

    // Edit Alt text
    let label = h.scroll_right_panel_to("Alt").expect("Alt row");
    let alt_pos = h
        .last_widgets
        .iter()
        .filter(|w| {
            matches!(
                w.role,
                egui::accesskit::Role::TextInput | egui::accesskit::Role::MultilineTextInput
            ) && w.bounds.center().y > label.y
                && w.bounds.x_range().contains(label.x)
        })
        .min_by(|a, b| a.bounds.min.y.total_cmp(&b.bounds.min.y))
        .map(|w| w.bounds.center())
        .expect("Alt field");
    h.type_field_then_enter(alt_pos, "Updated alt");
    h.idle_frame();

    // Pick a different Image shape
    h.pick_combo("Rounded rectangle", "Ellipse");
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("img1")
        .unwrap();
    let ObjectKind::Image {
        src,
        alt,
        crop,
        outline,
        shape,
        ..
    } = &obj.kind
    else {
        panic!("expected Image");
    };
    assert_eq!(src, "media/photo.png");
    assert_eq!(alt, "Updated alt");
    assert_eq!(*shape, Some(ShapeKind::Ellipse));
    assert_eq!(
        *crop,
        Some(CropRect {
            x: 0.1,
            y: 0.15,
            w: 0.75,
            h: 0.65,
        })
    );
    let outline = outline.as_ref().expect("outline preserved");
    assert_eq!(outline.color.0.as_str(), "#224466");
    assert!((outline.width - 2.5).abs() < 1e-5);
    assert_eq!(outline.dash, DashStyle::Dash);
    assert_eq!(outline.join, LineJoin::Round);

    // Clear Image shape back to Rectangle (None) and verify crop/outline/alt stay intact
    h.pick_combo("Ellipse", "Rectangle");
    h.idle_frame();

    let (obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("img1")
        .unwrap();
    let ObjectKind::Image {
        alt,
        crop,
        outline,
        shape,
        ..
    } = &obj.kind
    else {
        panic!("expected Image");
    };
    assert_eq!(alt, "Updated alt");
    assert_eq!(*shape, None);
    assert!(crop.is_some());
    assert!(outline.is_some());
}

#[test]
fn m52_b01_replace_image_media_and_ai_alt_preserve_fields() {
    let course = minimal_course(json!([
        {
            "id": "img_alt",
            "name": "Hero Image",
            "frame": { "x": 40, "y": 40, "w": 200, "h": 150 },
            "kind": {
                "type": "image",
                "src": "media/hero.png",
                "alt": "",
                "crop": { "x": 0.05, "y": 0.1, "w": 0.8, "h": 0.8 },
                "outline": { "color": "#AA2200", "width": 2.0 },
                "shape": "diamond"
            }
        },
        {
            "id": "vid_rep",
            "frame": { "x": 40, "y": 220, "w": 320, "h": 180 },
            "kind": {
                "type": "video",
                "src": "media/old-vid.mp4",
                "autoplay": true,
                "captions": "media/vid.vtt",
                "volume": 0.5,
                "trim": { "start_ms": 100, "end_ms": 2000 },
                "cues": [{ "id": "c1", "name": "Mid", "at_ms": 900.0 }],
                "poster": "media/vid-poster.png"
            }
        }
    ]));

    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    h.editor.set_ai_config(Some(AiConfig {
        base_url: "http://localhost:1234/v1".to_owned(),
        model: "test-model".to_owned(),
        api_key: String::new(),
        speech_to_text_model: "whisper-1".to_owned(),
        text_to_speech_model: "tts-1".to_owned(),
        voice: "alloy".to_owned(),
    }));
    h.editor.set_media(vec![(
        "media/hero.png".to_owned(),
        std::sync::Arc::from(png_bytes().as_slice()),
    )]);

    // 1. ReplaceObject via import_image on a slide layer object
    h.editor.pending_image_pick = Some(PendingImagePick::ReplaceObject("layer_img".to_owned()));
    let new_img_src = h
        .editor
        .import_image("new-layer.png", &png_bytes())
        .expect("import_image succeeds");
    // A square picture in a 4:3 frame asks first; crop it to fit.
    let expected_crop = h
        .editor
        .ui
        .replace_crop
        .as_ref()
        .map(|pending| pending.crop)
        .expect("another shape opens the Replace picture dialog");
    crate::replace_crop::resolve(&mut h.editor, crate::replace_crop::ReplaceChoice::CropToFit);
    let (layer_obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("layer_img")
        .unwrap();
    let ObjectKind::Image {
        src,
        alt,
        crop,
        outline,
        shape,
        ..
    } = &layer_obj.kind
    else {
        panic!("expected layer Image");
    };
    assert_eq!(src, &new_img_src);
    assert_eq!(alt, "Layer photo");
    assert_eq!(*crop, Some(expected_crop));
    assert!(outline.is_some());
    assert_eq!(*shape, Some(ShapeKind::Ellipse));

    // 2. ReplaceObject via import_media on a video
    h.editor.pending_image_pick = Some(PendingImagePick::ReplaceObject("vid_rep".to_owned()));
    let new_vid_src = h
        .editor
        .import_media(MediaKind::Video, "new-vid.mp4", b"fake-mp4-bytes")
        .expect("import_media succeeds");
    let (vid_obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("vid_rep")
        .unwrap();
    let ObjectKind::Video {
        src,
        autoplay,
        captions,
        volume,
        trim,
        cuts: _,
        splits: _,
        cues,
        poster,
        compression,
        new_window,
        fade_in_ms,
        fade_out_ms,
        controls: _,
        rate: _,
        loop_playback: _,
        caption_tracks: _,
    } = &vid_obj.kind
    else {
        panic!("expected Video");
    };
    assert_eq!(*compression, None);
    assert!(!*new_window);
    assert_eq!((*fade_in_ms, *fade_out_ms), (0, 0));
    assert_eq!(src, &new_vid_src);
    assert!(*autoplay);
    assert_eq!(captions.as_deref(), Some("media/vid.vtt"));
    assert!((*volume - 0.5).abs() < 1e-5);
    assert_eq!(
        *trim,
        Some(Trim {
            start_ms: 100,
            end_ms: Some(2000),
        })
    );
    assert_eq!(cues.len(), 1);
    assert_eq!(poster.as_deref(), Some("media/vid-poster.png"));

    // 3. AI Alt Text apply_checked preserves crop, outline, shape
    h.editor.open_alt_text_dialog();
    h.idle_frame();
    let suggest_pos = h.find_text("Suggest").expect("Suggest button");
    h.click_at(suggest_pos);
    h.idle_frame();
    h.editor.set_ai_result(
        AiPurpose::AltText {
            src: "media/hero.png".to_owned(),
        },
        Ok(ChatReply {
            text: "A hero banner.".to_owned(),
            truncated: false,
        }),
    );
    h.idle_frame();
    for row in &mut h.editor.ui.alt.rows {
        row.ticked = row.object == "img_alt";
    }
    let apply_pos = h.find_text("Apply").expect("Apply button");
    h.click_at(apply_pos);
    h.idle_frame();

    let (hero_obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("img_alt")
        .unwrap();
    let ObjectKind::Image {
        alt,
        crop,
        outline,
        shape,
        ..
    } = &hero_obj.kind
    else {
        panic!("expected Image");
    };
    assert_eq!(alt, "A hero banner.");
    assert_eq!(
        *crop,
        Some(CropRect {
            x: 0.05,
            y: 0.1,
            w: 0.8,
            h: 0.8,
        })
    );
    let outline = outline.as_ref().expect("outline preserved");
    assert_eq!(outline.color.0.as_str(), "#AA2200");
    assert!((outline.width - 2.0).abs() < 1e-5);
    assert_eq!(*shape, Some(ShapeKind::Diamond));

    // 4. ReplaceObject via import_image on a non-Image object must not corrupt Video::src
    h.editor.pending_image_pick = Some(PendingImagePick::ReplaceObject("vid_rep".to_owned()));
    let replaced_src = h
        .editor
        .import_image("replacement.png", &png_bytes())
        .expect("import_image succeeds");
    let (replaced_obj, _) = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("vid_rep")
        .unwrap();
    assert!(
        matches!(&replaced_obj.kind, ObjectKind::Image { src, .. } if src == &replaced_src),
        "import_image ReplaceObject must produce Image kind, not patch a non-Image kind"
    );
}
