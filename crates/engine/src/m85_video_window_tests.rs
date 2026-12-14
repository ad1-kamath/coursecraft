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

#[test]
fn m91_t2_set_media_fades_loop_and_undo() {
    let mut s = Session::blank("M91 T2");
    let aud = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": { "type": "audio", "src": "voice.wav", "autoplay": false },
            "frame": { "x": 10, "y": 10, "w": 48, "h": 48 }
        }),
    )["id"]
        .as_str()
        .expect("aud id")
        .to_owned();
    let vid = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": { "type": "video", "src": "clip.mp4", "autoplay": false },
            "frame": { "x": 80, "y": 10, "w": 320, "h": 180 }
        }),
    )["id"]
        .as_str()
        .expect("vid id")
        .to_owned();

    // Set fade_in_ms, fade_out_ms, loop, and autoplay on Audio in one step.
    let res = ok(
        &mut s,
        "object.set_media",
        json!({
            "slide": "slide1",
            "object": aud,
            "fade_in_ms": 500,
            "fade_out_ms": 800,
            "loop": true,
            "autoplay": true
        }),
    );
    assert_eq!(res["changed"], 4);
    let slide = s.course.slide("slide1").expect("slide1");
    let ObjectKind::Audio {
        fade_in_ms,
        fade_out_ms,
        loop_playback,
        autoplay,
        ..
    } = &slide.object(&aud).expect("aud").0.kind
    else {
        panic!("expected audio");
    };
    assert_eq!(
        (*fade_in_ms, *fade_out_ms, *loop_playback, *autoplay),
        (500, 800, true, true)
    );

    // Undo restores all four fields in one step.
    ok(&mut s, "edit.undo", json!({}));
    let slide = s.course.slide("slide1").expect("slide1");
    let ObjectKind::Audio {
        fade_in_ms,
        fade_out_ms,
        loop_playback,
        autoplay,
        ..
    } = &slide.object(&aud).expect("aud").0.kind
    else {
        panic!("expected audio");
    };
    assert_eq!(
        (*fade_in_ms, *fade_out_ms, *loop_playback, *autoplay),
        (0, 0, false, false)
    );

    // Video accepts fade_in_ms, fade_out_ms, autoplay, and rejects loop.
    let res = ok(
        &mut s,
        "object.set_media",
        json!({
            "slide": "slide1",
            "object": vid,
            "fade_in_ms": 300,
            "fade_out_ms": 400,
            "autoplay": true
        }),
    );
    assert_eq!(res["changed"], 3);
    let err = s
        .execute(
            "object.set_media",
            &json!({ "slide": "slide1", "object": vid, "loop": true }),
        )
        .expect_err("video must refuse loop");
    assert!(
        matches!(err, EngineError::BadParams { ref message, .. } if message.contains("loop") && message.contains("audio")),
        "unexpected error: {err}"
    );
}

fn video_controls(s: &Session, id: &str) -> coursecraft_course::VideoControls {
    let slide = s.course.slide("slide1").expect("slide1");
    match &slide.object(id).expect("video object").0.kind {
        ObjectKind::Video { controls, .. } => *controls,
        other => panic!("expected video, got {other:?}"),
    }
}

#[test]
fn m92_t4_set_media_controls_video_ok_audio_image_err_and_undo() {
    let reg_entry = crate::registry()
        .iter()
        .find(|c| c.id == "object.set_media")
        .expect("object.set_media in registry");
    assert!(
        reg_entry.params.contains("\"controls\"?:"),
        "registry params must document controls: {}",
        reg_entry.params
    );

    let mut s = Session::blank("M92 T4");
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
    let img = ok(
        &mut s,
        "object.add",
        json!({
            "slide": "slide1",
            "kind": { "type": "image", "src": "pic.png", "alt": "pic" },
            "frame": { "x": 350, "y": 10, "w": 100, "h": 100 }
        }),
    )["id"]
        .as_str()
        .expect("img id")
        .to_owned();

    assert_eq!(
        video_controls(&s, &vid),
        coursecraft_course::VideoControls::None
    );

    let res = ok(
        &mut s,
        "object.set_media",
        json!({ "slide": "slide1", "object": vid, "controls": "on_hover" }),
    );
    assert_eq!(res["changed"], 1);
    assert_eq!(
        video_controls(&s, &vid),
        coursecraft_course::VideoControls::OnHover
    );

    let res = ok(
        &mut s,
        "object.set_media",
        json!({ "slide": "slide1", "object": vid, "controls": "always" }),
    );
    assert_eq!(res["changed"], 1);
    assert_eq!(
        video_controls(&s, &vid),
        coursecraft_course::VideoControls::Always
    );

    // Undo restores `on_hover` in one step; undo again restores `none`.
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(
        video_controls(&s, &vid),
        coursecraft_course::VideoControls::OnHover
    );
    ok(&mut s, "edit.undo", json!({}));
    assert_eq!(
        video_controls(&s, &vid),
        coursecraft_course::VideoControls::None
    );
    ok(&mut s, "edit.redo", json!({}));
    assert_eq!(
        video_controls(&s, &vid),
        coursecraft_course::VideoControls::OnHover
    );

    let res = ok(
        &mut s,
        "object.set_media",
        json!({ "slide": "slide1", "object": vid, "controls": "none" }),
    );
    assert_eq!(res["changed"], 1);
    assert_eq!(
        video_controls(&s, &vid),
        coursecraft_course::VideoControls::None
    );

    // Audio and Image refuse `controls`.
    for (id, label) in [(&aud, "audio"), (&img, "image")] {
        let err = s
            .execute(
                "object.set_media",
                &json!({ "slide": "slide1", "object": id, "controls": "always" }),
            )
            .err()
            .unwrap_or_else(|| panic!("{label} must return Err"));
        assert!(
            matches!(err, EngineError::BadParams { ref message, .. } if message.contains("controls") && message.contains("video")),
            "{label}: unexpected error: {err}"
        );
    }
}
