//! GitHub #39: a picture, sound, video or animation you insert or drop goes
//! straight onto the slide, selected, instead of waiting for a click.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::test_harness::TestHarness;
use crate::{PendingImagePick, PlacementTool};
use coursecraft_course::{Course, ObjectKind, Rect};
use egui::pos2;

fn hello() -> Course {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&json).expect("valid course")
}

fn png() -> Vec<u8> {
    let pixels = [
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ];
    coursecraft_media::encode_png_rgba(2, 2, &pixels).expect("png")
}

/// A 100 x 50 SVG, so pictures have a known size.
fn svg() -> Vec<u8> {
    br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50" viewBox="0 0 100 50"><rect width="100" height="50" fill="#00aa00"/></svg>"##.to_vec()
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new_with_size(hello(), (1280.0, 800.0));
    h.idle_frame();
    h
}

fn object_count(h: &TestHarness) -> usize {
    h.editor
        .session
        .course
        .slide(&h.editor.selection.slide)
        .expect("slide")
        .objects
        .len()
}

/// Id and frame of the newest object whose kind matches `want`.
fn last_frame(h: &TestHarness, want: impl Fn(&ObjectKind) -> bool) -> (String, Rect) {
    let slide = h
        .editor
        .session
        .course
        .slide(&h.editor.selection.slide)
        .expect("slide");
    let object = slide
        .objects
        .iter()
        .rev()
        .find(|o| want(&o.kind))
        .expect("placed object");
    (object.id.clone(), object.frame)
}

fn is_image(kind: &ObjectKind) -> bool {
    matches!(kind, ObjectKind::Image { .. })
}

fn assert_centre(frame: Rect, x: f32, y: f32) {
    let (cx, cy) = (frame.x + frame.w / 2.0, frame.y + frame.h / 2.0);
    assert!((cx - x).abs() <= 1.0, "centre x {cx} vs {x}");
    assert!((cy - y).abs() <= 1.0, "centre y {cy} vs {y}");
}

fn centre_of_slide(h: &TestHarness) -> (f32, f32) {
    let size = h.editor.session.course.slide_size;
    (size.w as f32 / 2.0, size.h as f32 / 2.0)
}

#[test]
fn gh39_picture_lands_on_the_slide_centred_selected_and_undoes_once() {
    let mut h = harness();
    let before = object_count(&h);
    let src = h.editor.import_image("logo.svg", &svg()).expect("imports");
    assert!(h.editor.ui.placement_tool.is_none());
    assert_eq!(object_count(&h), before + 1);
    let (id, frame) = last_frame(
        &h,
        |k| matches!(k, ObjectKind::Image { src: s, .. } if *s == src),
    );
    assert_eq!((frame.w, frame.h), (100.0, 50.0));
    let (cx, cy) = centre_of_slide(&h);
    assert_centre(frame, cx, cy);
    assert_eq!(h.editor.selected_object_ids(), vec![id]);

    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(object_count(&h), before);
}

#[test]
fn gh39_audio_video_and_animation_land_on_the_slide_selected() {
    let mut h = harness();
    let before = object_count(&h);
    let (cx, cy) = centre_of_slide(&h);

    let wav = coursecraft_playback::tiny_wav_bytes();
    let audio = h.editor.import_audio("voice.wav", &wav).expect("audio");
    assert!(h.editor.ui.placement_tool.is_none());
    let (id, frame) = last_frame(
        &h,
        |k| matches!(k, ObjectKind::Audio { src, .. } if *src == audio),
    );
    assert_eq!((frame.w, frame.h), (48.0, 48.0));
    assert_centre(frame, cx, cy);
    assert_eq!(h.editor.selected_object_ids(), vec![id]);

    let video = h
        .editor
        .import_video("intro.mp4", &[0u8; 1024])
        .expect("video");
    assert!(h.editor.ui.placement_tool.is_none());
    let (id, frame) = last_frame(
        &h,
        |k| matches!(k, ObjectKind::Video { src, .. } if *src == video),
    );
    assert_eq!((frame.w, frame.h), (640.0, 360.0));
    assert_centre(frame, cx, cy);
    assert_eq!(h.editor.selected_object_ids(), vec![id]);

    let lottie = r#"{"v":"5.5.7","fr":30,"ip":0,"op":30,"w":100,"h":100,"nm":"t","ddd":0,"assets":[],
      "layers":[{"ddd":0,"ind":1,"ty":4,"nm":"R","sr":1,
      "ks":{"a":{"a":0,"k":[0,0]},"p":{"a":0,"k":[50,50]},"s":{"a":0,"k":[100,100]},
            "r":{"a":0,"k":0},"o":{"a":0,"k":100}},"ao":0,
      "shapes":[{"ty":"gr","it":[
        {"ty":"rc","d":1,"s":{"a":0,"k":[40,40]},"p":{"a":0,"k":[0,0]},"r":{"a":0,"k":0}},
        {"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100},"r":1},
        {"ty":"tr","p":{"a":0,"k":[0,0]},"a":{"a":0,"k":[0,0]},
         "s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}}]}],
      "ip":0,"op":30,"st":0,"bm":0}]}"#;
    let anim = h
        .editor
        .import_lottie("motion.json", lottie.as_bytes())
        .expect("lottie");
    assert!(h.editor.ui.placement_tool.is_none());
    let (id, frame) = last_frame(
        &h,
        |k| matches!(k, ObjectKind::Lottie { src, .. } if *src == anim),
    );
    assert_eq!((frame.w, frame.h), (100.0, 100.0));
    assert_centre(frame, cx, cy);
    assert_eq!(h.editor.selected_object_ids(), vec![id]);
    assert!(object_count(&h) >= before + 3);
}

#[test]
fn gh39_a_drop_point_on_the_slide_sets_the_centre_and_stays_inside() {
    let mut h = harness();
    h.editor.ui.media_drop_point = Some(pos2(300.0, 200.0));
    h.editor.import_image("a.svg", &svg()).expect("imports");
    let (_, frame) = last_frame(&h, is_image);
    assert_centre(frame, 300.0, 200.0);

    // A drop at the very corner keeps the whole picture on the slide.
    h.editor.ui.media_drop_point = Some(pos2(0.0, 0.0));
    h.editor.import_image("b.svg", &svg()).expect("imports");
    let (_, frame) = last_frame(&h, is_image);
    assert!(frame.x >= 0.0 && frame.y >= 0.0, "{frame:?}");

    // A point outside the slide falls back to the middle when work-area drops are hidden.
    h.editor.set_show_off_slide_objects(false);
    h.editor.ui.media_drop_point = Some(pos2(-50.0, 99999.0));
    h.editor.import_image("c.svg", &svg()).expect("imports");
    let (_, frame) = last_frame(&h, is_image);
    let (cx, cy) = centre_of_slide(&h);
    assert_centre(frame, cx, cy);
}

#[test]
fn gh39_window_drop_converts_the_pointer_to_slide_space() {
    let mut h = harness();
    let size = h.editor.session.course.slide_size;
    let rect = egui::Rect::from_min_size(pos2(100.0, 50.0), egui::vec2(640.0, 360.0));
    h.editor.ui.last_slide_rect = Some(rect);
    h.editor
        .begin_media_drop(Some(pos2(100.0 + 160.0, 50.0 + 90.0)));
    let point = h.editor.ui.media_drop_point.expect("point");
    assert!((point.x - 160.0 / 640.0 * size.w as f32).abs() < 0.01);
    assert!((point.y - 90.0 / 360.0 * size.h as f32).abs() < 0.01);

    // Off the slide, or no pointer: the middle of the slide.
    let middle = Some(pos2(size.w as f32 / 2.0, size.h as f32 / 2.0));
    h.editor.begin_media_drop(Some(pos2(5.0, 5.0)));
    assert_eq!(h.editor.ui.media_drop_point, middle);
    h.editor.begin_media_drop(None);
    assert_eq!(h.editor.ui.media_drop_point, middle);
    h.editor.end_media_drop();
    assert_eq!(h.editor.ui.media_drop_point, None);
}

#[test]
fn gh39_two_files_in_one_drop_cascade_by_twenty() {
    let mut h = harness();
    h.editor.ui.media_drop_point = Some(pos2(400.0, 300.0));
    h.editor.import_image("one.svg", &svg()).expect("imports");
    let (_, first) = last_frame(&h, is_image);
    h.editor.import_image("two.svg", &svg()).expect("imports");
    let (_, second) = last_frame(&h, is_image);
    assert_eq!((second.x - first.x, second.y - first.y), (20.0, 20.0));
    h.editor.end_media_drop();
    assert_eq!(h.editor.ui.media_drop_point, None);

    // Without a drop (Insert menu) a file goes to the middle every time.
    h.editor.import_image("three.svg", &svg()).expect("imports");
    let (_, third) = last_frame(&h, is_image);
    let (cx, cy) = centre_of_slide(&h);
    assert_centre(third, cx, cy);
}

#[test]
fn gh39_replace_pick_still_replaces_and_places_nothing() {
    let mut h = harness();
    h.editor.import_image("first.svg", &svg()).expect("imports");
    let (id, _) = last_frame(&h, is_image);
    let before = object_count(&h);
    h.editor.pending_image_pick = Some(PendingImagePick::ReplaceObject(id.clone()));
    let second = h
        .editor
        .import_image("second.svg", &svg())
        .expect("imports");
    assert_eq!(object_count(&h), before);
    assert!(h.editor.ui.placement_tool.is_none());
    let slide = h
        .editor
        .session
        .course
        .slide(&h.editor.selection.slide)
        .expect("slide");
    let object = slide.objects.iter().find(|o| o.id == id).expect("object");
    assert!(matches!(&object.kind, ObjectKind::Image { src, .. } if *src == second));
}

#[test]
fn gh39_media_library_add_stores_files_without_placing_them() {
    let mut h = harness();
    let before = object_count(&h);
    h.editor.add_media_bytes("lib.svg", &svg());
    assert_eq!(object_count(&h), before);
    assert!(h.editor.ui.placement_tool.is_none());
    assert!(h.editor.ui.place_imported_media);
}

#[test]
fn gh39_pasting_a_picture_still_adds_exactly_one_object() {
    let mut h = harness();
    let before = object_count(&h);
    assert!(h.editor.paste_image_png(&png()));
    assert_eq!(object_count(&h), before + 1);
    assert!(h.editor.ui.placement_tool.is_none());
}

#[test]
fn gh39_the_armed_tool_is_kept_when_placing_is_off() {
    let mut h = harness();
    h.editor.ui.place_imported_media = false;
    let before = object_count(&h);
    h.editor.import_image("x.svg", &svg()).expect("imports");
    assert_eq!(object_count(&h), before);
    assert!(matches!(
        h.editor.ui.placement_tool,
        Some(PlacementTool::Image { .. })
    ));
}
