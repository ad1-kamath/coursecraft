//! M85 step s7: `object.set_media` `new_window` parameter, audio refusal, and undo/redo.

use coursecraft_course::ObjectKind;
use serde_json::json;

use crate::{EngineError, Session};

fn ok(s: &mut Session, cmd: &str, params: serde_json::Value) -> serde_json::Value {
    s.execute(cmd, &params)
        .unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
}

fn video_new_window(s: &Session, id: &str) -> bool {
    let slide = s.course.slide("slide1").expect("slide1");
    match &slide.object(id).expect("video object").0.kind {
        ObjectKind::Video { new_window, .. } => *new_window,
        other => panic!("expected video, got {other:?}"),
    }
}

#[test]
fn m85_s7_set_media_new_window_video_ok_audio_err_and_undo() {
    let reg_entry = crate::registry()
        .iter()
        .find(|c| c.id == "object.set_media")
        .expect("object.set_media in registry");
    assert!(
        reg_entry.params.contains("\"new_window\"?: bool"),
        "registry params must document new_window: {}",
        reg_entry.params
    );

    let mut s = Session::blank("M85 s7");
    let vid = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": { "type": "video", "src": "clip.mp4", "autoplay": false },
            "frame": { "x": 10, "y": 10, "w": 320, "h": 180 }
        }),
    )["id"]
        .as_str()
        .expect("vid id")
        .to_owned();
    let aud = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": { "type": "audio", "src": "voice.wav", "autoplay": false },
            "frame": { "x": 10, "y": 220, "w": 48, "h": 48 }
        }),
    )["id"]
        .as_str()
        .expect("aud id")
        .to_owned();

    assert!(!video_new_window(&s, &vid));

    let res = ok(
        &mut s,
        "object.set_media",
        json!({ "slide": "slide1", "object": vid, "new_window": true }),
    );
    assert_eq!(res["changed"], 1);
    assert!(video_new_window(&s, &vid));

    // Repeating the same value skips undo and reports changed == 0.
    let no_op = ok(
        &mut s,
        "object.set_media",
        json!({ "slide": "slide1", "object": vid, "new_window": true }),
    );
    assert_eq!(no_op["changed"], 0);

    // Undo restores `false` in one step (no-op didn't add an undo entry).
    ok(&mut s, "edit.undo", json!({}));
    assert!(!video_new_window(&s, &vid));

    // Redo restores `true`.
    ok(&mut s, "edit.redo", json!({}));
    assert!(video_new_window(&s, &vid));

    // Explicit false clears it back to false.
    let res = ok(
        &mut s,
        "object.set_media",
        json!({ "slide": "slide1", "object": vid, "new_window": false }),
    );
    assert_eq!(res["changed"], 1);
    assert!(!video_new_window(&s, &vid));

    // Audio refuses `new_window`.
    let err = s
        .execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": aud, "new_window": true }),
        )
        .expect_err("audio must refuse new_window");
    assert!(
        matches!(err, EngineError::BadParams { ref message, .. } if message.contains("new_window") && message.contains("video")),
        "unexpected error: {err}"
    );
}
