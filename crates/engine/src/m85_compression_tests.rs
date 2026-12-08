#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use coursecraft_course::{MediaCompression, ObjectKind};
use serde_json::json;

use crate::Session;

fn compression_of(s: &Session, id: &str) -> Option<MediaCompression> {
    let obj = s.course.slide("slide1").unwrap().object(id).unwrap().0;
    match &obj.kind {
        ObjectKind::Audio { compression, .. } | ObjectKind::Video { compression, .. } => {
            *compression
        }
        other => panic!("expected audio/video, got {other:?}"),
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
