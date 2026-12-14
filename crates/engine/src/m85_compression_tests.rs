#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use coursecraft_course::{MediaCompression, ObjectKind};
use serde_json::json;

use crate::Session;

fn compression_of(s: &Session, id: &str) -> Option<MediaCompression> {
    let obj = s.course.slide("slide1").unwrap().object(id).unwrap().0;
    match &obj.kind {
        ObjectKind::Image { compression, .. }
        | ObjectKind::Audio { compression, .. }
        | ObjectKind::Video { compression, .. } => *compression,
        other => panic!("expected image/audio/video, got {other:?}"),
    }
}

#[test]
fn m85_s5_set_media_compression_sets_clears_and_undoes() {
    let mut s = Session::blank("Compression");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "aud1",
            "kind": { "type": "audio", "src": "voice.wav" },
            "frame": { "x": 10, "y": 10, "w": 40, "h": 40 }
        }),
    )
    .expect("add audio");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "vid1",
            "kind": { "type": "video", "src": "clip.mp4" },
            "frame": { "x": 60, "y": 10, "w": 160, "h": 90 }
        }),
    )
    .expect("add video");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "txt1",
            "kind": { "type": "text", "text": "Hi" },
            "frame": { "x": 10, "y": 120, "w": 100, "h": 30 }
        }),
    )
    .expect("add text");

    assert_eq!(compression_of(&s, "aud1"), None);
    assert_eq!(compression_of(&s, "vid1"), None);

    // Set compression on audio and video.
    for (val, expected) in [
        ("original", Some(MediaCompression::Original)),
        ("high", Some(MediaCompression::High)),
        ("standard", Some(MediaCompression::Standard)),
        ("light", Some(MediaCompression::Light)),
    ] {
        let res = s
            .execute(
                "object.set_media",
                &json!({ "slide": "slide1", "object": "aud1", "compression": val }),
            )
            .expect("set audio compression");
        assert_eq!(res["changed"], 1);
        assert_eq!(compression_of(&s, "aud1"), expected);

        let res = s
            .execute(
                "object.set_media",
                &json!({ "slide": "slide1", "object": "vid1", "compression": val }),
            )
            .expect("set video compression");
        assert_eq!(res["changed"], 1);
        assert_eq!(compression_of(&s, "vid1"), expected);
    }

    // No-op when value already matches sets changed=0 and skips undo.
    let history_before = s.undo_names().len();
    let res = s
        .execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "aud1", "compression": "light" }),
        )
        .expect("noop compression");
    assert_eq!(res["changed"], 0);
    assert_eq!(s.undo_names().len(), history_before);

    // Clear with "course" and with null.
    let res = s
        .execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "aud1", "compression": "course" }),
        )
        .expect("clear audio compression");
    assert_eq!(res["changed"], 1);
    assert_eq!(compression_of(&s, "aud1"), None);

    let res = s
        .execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "vid1", "compression": null }),
        )
        .expect("clear video compression");
    assert_eq!(res["changed"], 1);
    assert_eq!(compression_of(&s, "vid1"), None);

    // Undo restores Light, redo clears back to None.
    s.execute("edit.undo", &json!({})).expect("undo vid");
    assert_eq!(compression_of(&s, "vid1"), Some(MediaCompression::Light));
    s.execute("edit.undo", &json!({})).expect("undo aud");
    assert_eq!(compression_of(&s, "aud1"), Some(MediaCompression::Light));
    s.execute("edit.redo", &json!({})).expect("redo aud");
    assert_eq!(compression_of(&s, "aud1"), None);

    // Invalid compression values and non-media objects are rejected without mutating state.
    let snapshot = s.course.clone();
    assert!(
        s.execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "aud1", "compression": "ultra" }),
        )
        .is_err()
    );
    assert!(
        s.execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "aud1", "compression": 42 }),
        )
        .is_err()
    );
    assert!(
        s.execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "txt1", "compression": "light" }),
        )
        .is_err()
    );
    assert_eq!(s.course, snapshot);
}

#[test]
fn m92_t2_set_media_compression_on_image_and_undo() {
    let mut s = Session::blank("ImageCompression");
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "img1",
            "kind": { "type": "image", "src": "pic.png", "alt": "Pic" },
            "frame": { "x": 10, "y": 10, "w": 120, "h": 80 }
        }),
    )
    .expect("add image");
    assert_eq!(compression_of(&s, "img1"), None);

    // Set all four variants on Image.
    for (val, expected) in [
        ("original", Some(MediaCompression::Original)),
        ("high", Some(MediaCompression::High)),
        ("standard", Some(MediaCompression::Standard)),
        ("light", Some(MediaCompression::Light)),
    ] {
        let res = s
            .execute(
                "object.set_media",
                &json!({ "slide": "slide1", "object": "img1", "compression": val }),
            )
            .expect("set image compression");
        assert_eq!(res["changed"], 1);
        assert_eq!(compression_of(&s, "img1"), expected);
    }

    // No-op when value already matches skips undo.
    let history_before = s.undo_names().len();
    let res = s
        .execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "img1", "compression": "light" }),
        )
        .expect("noop");
    assert_eq!(res["changed"], 0);
    assert_eq!(s.undo_names().len(), history_before);

    // Clear with "course" and then set + clear with null.
    let res = s
        .execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "img1", "compression": "course" }),
        )
        .expect("clear with course");
    assert_eq!(res["changed"], 1);
    assert_eq!(compression_of(&s, "img1"), None);

    s.execute(
        "object.set_media",
        &json!({ "slide": "slide1", "object": "img1", "compression": "high" }),
    )
    .expect("set high");
    assert_eq!(compression_of(&s, "img1"), Some(MediaCompression::High));

    let res = s
        .execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": "img1", "compression": null }),
        )
        .expect("clear with null");
    assert_eq!(res["changed"], 1);
    assert_eq!(compression_of(&s, "img1"), None);

    // Undo and redo in one step.
    s.execute("edit.undo", &json!({})).expect("undo null");
    assert_eq!(compression_of(&s, "img1"), Some(MediaCompression::High));
    s.execute("edit.redo", &json!({})).expect("redo null");
    assert_eq!(compression_of(&s, "img1"), None);

    // Audio/video-only options are refused on an image without mutating state.
    let snapshot = s.course.clone();
    for bad_params in [
        json!({ "slide": "slide1", "object": "img1", "volume": 0.5 }),
        json!({ "slide": "slide1", "object": "img1", "trim": { "start_ms": 0, "end_ms": 100 } }),
        json!({ "slide": "slide1", "object": "img1", "trim": null }),
        json!({ "slide": "slide1", "object": "img1", "loop": true }),
        json!({ "slide": "slide1", "object": "img1", "new_window": true }),
        json!({ "slide": "slide1", "object": "img1", "fade_in_ms": 250 }),
        json!({ "slide": "slide1", "object": "img1", "fade_out_ms": 250 }),
        json!({ "slide": "slide1", "object": "img1", "autoplay": true }),
    ] {
        assert!(
            s.execute("object.set_media", &bad_params).is_err(),
            "expected error for {bad_params}"
        );
    }
    assert_eq!(s.course, snapshot);
}
