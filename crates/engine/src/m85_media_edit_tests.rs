//! Step s2 tests for `media.apply_edits` and `media_edit` helpers.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashSet;

use coursecraft_codecs::Pcm;
use coursecraft_codecs::edit::encode_pcm_wav;
use coursecraft_course::{CropRect, MediaEdit, ObjectKind, Trim};
use serde_json::json;

use crate::{EngineError, Session, edited_asset_name, render_audio_edits};

fn add_audio_and_video(s: &mut Session) {
    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "aud1",
            "kind": {
                "type": "audio",
                "src": "media/voice.wav",
                "trim": { "start_ms": 100, "end_ms": 1500 }
            },
            "frame": { "x": 20, "y": 20, "w": 40, "h": 40 }
        }),
    )
    .expect("add audio");

    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "vid1",
            "kind": {
                "type": "video",
                "src": "media/clip.mp4",
                "trim": { "start_ms": 200, "end_ms": 1800 }
            },
            "frame": { "x": 100, "y": 20, "w": 320, "h": 180 }
        }),
    )
    .expect("add video");

    s.execute(
        "object.add",
        &json!({
            "slide": "slide1",
            "id": "txt1",
            "kind": { "type": "text", "text": "Hello" },
            "frame": { "x": 20, "y": 240, "w": 200, "h": 40 }
        }),
    )
    .expect("add text");
}

fn media_src_and_trim(s: &Session, id: &str) -> (String, Option<Trim>) {
    let obj = &s.course.slide("slide1").unwrap().object(id).unwrap().0;
    match &obj.kind {
        ObjectKind::Audio { src, trim, .. } | ObjectKind::Video { src, trim, .. } => {
            (src.clone(), *trim)
        }
        other => panic!("expected audio/video, got {other:?}"),
    }
}

#[test]
fn m85_s2_apply_edits_swaps_src_clears_trim_and_undoes_redoes() {
    let mut s = Session::blank("Media Edit");
    add_audio_and_video(&mut s);

    // Edit audio object.
    let res = s
        .execute(
            "media.apply_edits",
            &json!({
                "slide": "slide1",
                "object": "aud1",
                "src": "media/voice-edit-1.m4a",
                "duration_ms": 3000,
                "edits": [
                    { "op": "keep_range", "start_ms": 100, "end_ms": 2000 },
                    { "op": "fade_in", "start_ms": 0, "end_ms": 300 }
                ]
            }),
        )
        .expect("apply audio edits");
    assert_eq!(
        res,
        json!({ "old_src": "media/voice.wav", "src": "media/voice-edit-1.m4a" })
    );
    assert_eq!(
        media_src_and_trim(&s, "aud1"),
        ("media/voice-edit-1.m4a".to_owned(), None)
    );

    // Edit video object.
    let res = s
        .execute(
            "media.apply_edits",
            &json!({
                "slide": "slide1",
                "object": "vid1",
                "src": "media/clip-edit-1.mp4",
                "duration_ms": 3000,
                "edits": [
                    { "op": "keep_range", "start_ms": 200, "end_ms": 1800 },
                    { "op": "crop", "rect": { "x": 0.1, "y": 0.1, "w": 0.8, "h": 0.8 } }
                ]
            }),
        )
        .expect("apply video edits");
    assert_eq!(
        res,
        json!({ "old_src": "media/clip.mp4", "src": "media/clip-edit-1.mp4" })
    );
    assert_eq!(
        media_src_and_trim(&s, "vid1"),
        ("media/clip-edit-1.mp4".to_owned(), None)
    );

    // Undo video edit -> restores original src and trim.
    s.execute("edit.undo", &json!({})).expect("undo video");
    assert_eq!(
        media_src_and_trim(&s, "vid1"),
        (
            "media/clip.mp4".to_owned(),
            Some(Trim {
                start_ms: 200,
                end_ms: Some(1800)
            })
        )
    );

    // Undo audio edit -> restores original src and trim.
    s.execute("edit.undo", &json!({})).expect("undo audio");
    assert_eq!(
        media_src_and_trim(&s, "aud1"),
        (
            "media/voice.wav".to_owned(),
            Some(Trim {
                start_ms: 100,
                end_ms: Some(1500)
            })
        )
    );

    // Redo both -> restores baked src and cleared trim.
    s.execute("edit.redo", &json!({})).expect("redo audio");
    assert_eq!(
        media_src_and_trim(&s, "aud1"),
        ("media/voice-edit-1.m4a".to_owned(), None)
    );
    s.execute("edit.redo", &json!({})).expect("redo video");
    assert_eq!(
        media_src_and_trim(&s, "vid1"),
        ("media/clip-edit-1.mp4".to_owned(), None)
    );
}

#[test]
fn m85_s2_apply_edits_rejects_non_media_and_hostile_edits() {
    let mut s = Session::blank("Hostile Media Edit");
    add_audio_and_video(&mut s);
    let baseline = s.course.clone();
    let baseline_undo = s.undo_len();

    let bad_cases = [
        // Text object
        json!({
            "slide": "slide1",
            "object": "txt1",
            "src": "media/txt-edit-1.m4a",
            "edits": [{ "op": "volume", "gain": 0.5 }]
        }),
        // Crop on audio
        json!({
            "slide": "slide1",
            "object": "aud1",
            "src": "media/voice-edit-1.m4a",
            "edits": [{ "op": "crop", "rect": { "x": 0.0, "y": 0.0, "w": 0.5, "h": 0.5 } }]
        }),
        // Insert silence on video
        json!({
            "slide": "slide1",
            "object": "vid1",
            "src": "media/clip-edit-1.mp4",
            "edits": [{ "op": "insert_silence", "at_ms": 100, "duration_ms": 500 }]
        }),
        // Traversal path
        json!({
            "slide": "slide1",
            "object": "vid1",
            "src": "../evil.mp4",
            "edits": [{ "op": "volume", "gain": 0.5 }]
        }),
        // Leading slash path
        json!({
            "slide": "slide1",
            "object": "vid1",
            "src": "/evil.mp4",
            "edits": [{ "op": "volume", "gain": 0.5 }]
        }),
        // Control char in path
        json!({
            "slide": "slide1",
            "object": "vid1",
            "src": "media/bad\u{0000}.mp4",
            "edits": [{ "op": "volume", "gain": 0.5 }]
        }),
        // Empty path
        json!({
            "slide": "slide1",
            "object": "vid1",
            "src": "   ",
            "edits": [{ "op": "volume", "gain": 0.5 }]
        }),
        // Empty edits list
        json!({
            "slide": "slide1",
            "object": "aud1",
            "src": "media/voice-edit-1.m4a",
            "edits": []
        }),
        // Range past declared duration_ms
        json!({
            "slide": "slide1",
            "object": "aud1",
            "src": "media/voice-edit-1.m4a",
            "duration_ms": 500,
            "edits": [{ "op": "keep_range", "start_ms": 0, "end_ms": 1000 }]
        }),
    ];

    for params in bad_cases {
        let err = s
            .execute("media.apply_edits", &params)
            .expect_err("hostile edit must fail");
        assert!(
            matches!(err, EngineError::Invalid(_) | EngineError::BadParams { .. }),
            "unexpected error variant: {err:?} for {params}"
        );
        assert_eq!(s.course, baseline, "course changed after error: {params}");
        assert_eq!(s.undo_len(), baseline_undo, "undo pushed after error");
    }
}

#[test]
fn m85_s2_render_audio_edits_invalid_bytes_returns_err_and_changes_nothing() {
    let valid_ops = [
        MediaEdit::KeepRange {
            start_ms: 100,
            end_ms: 900,
        },
        MediaEdit::FadeIn {
            start_ms: 0,
            end_ms: 200,
        },
        MediaEdit::Volume {
            start_ms: None,
            end_ms: None,
            gain: 0.75,
        },
    ];

    // Corrupt and empty bytes return Err cleanly.
    let err = render_audio_edits(b"not valid audio", Some("wav"), &valid_ops)
        .expect_err("corrupt audio must fail");
    assert!(matches!(err, EngineError::Invalid(_)));

    let err_empty =
        render_audio_edits(b"", Some("mp3"), &valid_ops).expect_err("empty audio must fail");
    assert!(matches!(err_empty, EngineError::Invalid(_)));

    // Valid WAV bytes render to M4A cleanly.
    let pcm = Pcm {
        sample_rate: 44_100,
        channels: 1,
        samples: vec![0.25; 44_100],
    };
    let wav = encode_pcm_wav(&pcm).expect("encode wav");
    let encoded = render_audio_edits(&wav, Some("wav"), &valid_ops).expect("render valid wav");
    assert_eq!(encoded.ext, "m4a");
    assert!(!encoded.bytes.is_empty());

    // Incompatible op (crop on audio) fails before decoding.
    let err_crop = render_audio_edits(
        &wav,
        Some("wav"),
        &[MediaEdit::Crop {
            rect: CropRect {
                x: 0.0,
                y: 0.0,
                w: 0.5,
                h: 0.5,
            },
        }],
    )
    .expect_err("crop on audio must fail");
    assert!(matches!(err_crop, EngineError::Invalid(_)));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m85_s2_render_video_edits_tiny_mp4_and_bad_bytes_error() {
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use coursecraft_video::VideoFile;
    use coursecraft_video::mp4::{AudioSettings, Mp4Settings, Mp4Writer};

    struct TempCleanup(PathBuf);
    impl Drop for TempCleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    static SEQ: AtomicU64 = AtomicU64::new(0);
    let make_temp = |tag: &str| {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("cc-m85-s2-{}-{tag}-{id}.mp4", std::process::id()))
    };

    let input_path = make_temp("in");
    let _in_guard = TempCleanup(input_path.clone());
    let width = 160;
    let height = 120;
    let fps = 25;
    let mut writer = Mp4Writer::create(
        &input_path,
        Mp4Settings {
            width,
            height,
            fps,
            audio: Some(AudioSettings {
                sample_rate: 48_000,
                channels: 1,
            }),
            video_bitrate_bps: 1_000_000,
        },
    )
    .expect("create synthetic mp4");

    let samples_per_frame = 48_000 / fps as usize;
    for i in 0..fps {
        let pts_ms = u64::from(i) * 1000 / u64::from(fps);
        let audio = vec![8_000_i16; samples_per_frame];
        writer.write_audio(&audio, pts_ms).expect("write audio");
        let rgba = vec![128_u8; (width * height * 4) as usize];
        writer.write_frame(&rgba, pts_ms).expect("write frame");
    }
    writer.finish().expect("finish mp4");

    let input_bytes = std::fs::read(&input_path).expect("read input mp4");
    let edits = [
        MediaEdit::KeepRange {
            start_ms: 100,
            end_ms: 800,
        },
        MediaEdit::Crop {
            rect: CropRect {
                x: 0.0,
                y: 0.0,
                w: 0.5,
                h: 0.5,
            },
        },
        MediaEdit::Volume {
            start_ms: None,
            end_ms: None,
            gain: 0.5,
        },
    ];

    let last_progress = Cell::new(0.0_f32);
    let out_bytes = crate::render_video_edits(
        &input_bytes,
        Some("mp4"),
        &edits,
        &|p| last_progress.set(p),
        &|| false,
    )
    .expect("render video edits");
    assert_eq!(last_progress.get(), 1.0);

    let output_path = make_temp("out");
    let _out_guard = TempCleanup(output_path.clone());
    std::fs::write(&output_path, &out_bytes).expect("write edited mp4");
    let reopened = VideoFile::open(&output_path).expect("reopen edited mp4");
    assert_eq!(reopened.width(), 80);
    assert_eq!(reopened.height(), 60);

    // Cancellation preserves "cancelled".
    let cancelled = crate::render_video_edits(&input_bytes, Some("mp4"), &edits, &|_| {}, &|| true)
        .expect_err("cancelled edit must fail");
    assert_eq!(cancelled, EngineError::Invalid("cancelled".to_owned()));

    // Bad bytes fail cleanly.
    let bad = crate::render_video_edits(b"not a video", Some("mp4"), &edits, &|_| {}, &|| false)
        .expect_err("bad bytes must fail");
    assert!(matches!(bad, EngineError::Invalid(_)));

    // Audio-only op fails validation.
    let bad_op = crate::render_video_edits(
        &input_bytes,
        Some("mp4"),
        &[MediaEdit::InsertSilence {
            at_ms: 0,
            duration_ms: 200,
        }],
        &|_| {},
        &|| false,
    )
    .expect_err("insert_silence on video must fail");
    assert!(matches!(bad_op, EngineError::Invalid(_)));
}

#[test]
fn m85_s2_edited_asset_name_avoids_collisions() {
    let mut store: HashSet<String> = HashSet::from([
        "media/clip.mp3".to_owned(),
        "media/clip-edit-1.m4a".to_owned(),
        "clip-edit-1.mp4".to_owned(),
    ]);

    let first = edited_asset_name("media/clip.mp3", "m4a", |k| store.contains(k));
    assert_eq!(first, "media/clip-edit-2.m4a");
    store.insert(first);

    let next = edited_asset_name("media/clip-edit-1.m4a", "m4a", |k| store.contains(k));
    assert_eq!(next, "media/clip-edit-3.m4a");

    let video = edited_asset_name("clip.mp4", ".mp4", |k| store.contains(k));
    assert_eq!(video, "clip-edit-2.mp4");

    // Never returns old_src even if exists() returns false for everything.
    let never_same = edited_asset_name("clip-edit-1.m4a", "m4a", |_| false);
    assert_ne!(never_same, "clip-edit-1.m4a");
    assert_eq!(never_same, "clip-edit-2.m4a");

    // Handles stem with no extension and empty input.
    assert_eq!(
        edited_asset_name("voice", "m4a", |_| false),
        "voice-edit-1.m4a"
    );
    assert_eq!(edited_asset_name("", "m4a", |_| false), "media-edit-1.m4a");
}
