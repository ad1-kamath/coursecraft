//! Audio/video fade gain and audio loop runtime tests (M91 T2).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use coursecraft_course::{Course, Value};
use serde_json::json;

use crate::{Effect, Input, MediaOp, Player, WakeOptions, media_fade_gain};

fn approx_eq(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-4, "expected {b}, got {a}");
}

#[test]
fn m91_t2_fade_gain_at_zero_half_and_full_fade_time() {
    // Untrimmed 10_000 ms clip with 1_000 ms fade-in and 2_000 ms fade-out.
    approx_eq(media_fade_gain(0, 0, Some(10_000), 1_000, 2_000), 0.0);
    approx_eq(media_fade_gain(500, 0, Some(10_000), 1_000, 2_000), 0.5);
    approx_eq(media_fade_gain(1_000, 0, Some(10_000), 1_000, 2_000), 1.0);
    approx_eq(media_fade_gain(5_000, 0, Some(10_000), 1_000, 2_000), 1.0);
    approx_eq(media_fade_gain(9_000, 0, Some(10_000), 1_000, 2_000), 0.5);
    approx_eq(media_fade_gain(10_000, 0, Some(10_000), 1_000, 2_000), 0.0);

    // Trimmed [2_000, 12_000) with 1_000 ms fade-in and 2_000 ms fade-out.
    approx_eq(
        media_fade_gain(2_000, 2_000, Some(12_000), 1_000, 2_000),
        0.0,
    );
    approx_eq(
        media_fade_gain(2_500, 2_000, Some(12_000), 1_000, 2_000),
        0.5,
    );
    approx_eq(
        media_fade_gain(3_000, 2_000, Some(12_000), 1_000, 2_000),
        1.0,
    );
    approx_eq(
        media_fade_gain(11_000, 2_000, Some(12_000), 1_000, 2_000),
        0.5,
    );
    approx_eq(
        media_fade_gain(12_000, 2_000, Some(12_000), 1_000, 2_000),
        0.0,
    );

    // Unknown duration applies fade-in only.
    approx_eq(media_fade_gain(2_500, 2_000, None, 1_000, 2_000), 0.5);
    approx_eq(media_fade_gain(5_000, 2_000, None, 1_000, 2_000), 1.0);
}

#[test]
fn m91_t2_fade_gain_clamps_when_longer_than_kept_clip() {
    // Kept clip is 1_000 ms; fade_in = 3_000 ms, fade_out = 1_000 ms.
    // Effective fade_in = 1_000, fade_out = 1_000; sum = 2_000 > 1_000 -> scaled by 0.5:
    // fi_f = 500, fo_f = 500.
    approx_eq(media_fade_gain(0, 0, Some(1_000), 3_000, 1_000), 0.0);
    approx_eq(media_fade_gain(250, 0, Some(1_000), 3_000, 1_000), 0.5);
    approx_eq(media_fade_gain(500, 0, Some(1_000), 3_000, 1_000), 1.0);
    approx_eq(media_fade_gain(750, 0, Some(1_000), 3_000, 1_000), 0.5);
    approx_eq(media_fade_gain(1_000, 0, Some(1_000), 3_000, 1_000), 0.0);

    // Zero-length kept clip returns 0.0 without panicking.
    approx_eq(media_fade_gain(500, 500, Some(500), 1_000, 1_000), 0.0);

    // Hostile u64::MAX fades still trigger proportional scaling instead of saturating.
    approx_eq(
        media_fade_gain(0, 0, Some(u64::MAX), u64::MAX, u64::MAX),
        0.0,
    );
    approx_eq(
        media_fade_gain(u64::MAX / 2, 0, Some(u64::MAX), u64::MAX, u64::MAX),
        1.0,
    );
    approx_eq(
        media_fade_gain(u64::MAX, 0, Some(u64::MAX), u64::MAX, u64::MAX),
        0.0,
    );
}

fn looping_audio_course(trim: Option<serde_json::Value>) -> Course {
    let mut kind = json!({
        "type": "audio",
        "src": "loop.mp3",
        "autoplay": true,
        "loop": true
    });
    if let Some(t) = trim {
        kind.as_object_mut().unwrap().insert("trim".into(), t);
    }
    let raw = json!({
        "schema_version": 1,
        "id": "m91t2",
        "title": "Looping Audio",
        "slide_size": { "w": 800, "h": 600 },
        "variables": [{ "name": "ended_count", "value": 0.0 }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [
                {
                    "id": "s1",
                    "title": "Slide 1",
                    "duration_ms": 5000,
                    "objects": [{
                        "id": "aud1",
                        "name": "Loop",
                        "kind": kind,
                        "frame": { "x": 10.0, "y": 10.0, "w": 40.0, "h": 40.0 }
                    }],
                    "triggers": [{
                        "when": { "event": "media_ends", "object": "aud1" },
                        "action": { "action": "set_variable", "variable": "ended_count", "op": "add", "value": 1 }
                    }]
                },
                {
                    "id": "s2",
                    "title": "Slide 2",
                    "duration_ms": 5000,
                    "objects": [],
                    "triggers": []
                }
            ]
        }]
    });
    Course::from_json(&raw.to_string()).expect("valid course")
}

#[test]
fn m91_t2_looping_audio_restarts_at_trim_start_without_media_ends() {
    // 1. Natural MediaEnded with trim.start_ms = 1200 restarts at 1200 and emits no MediaEnds.
    let course = looping_audio_course(Some(json!({ "start_ms": 1200, "end_ms": 4000 })));
    let mut player = Player::new(&course).expect("player");
    let start_fx = player.handle(&Input::Start);
    assert!(start_fx.contains(&Effect::Media {
        object: "aud1".into(),
        op: MediaOp::Play,
    }));

    let fx = player.handle(&Input::MediaEnded {
        object: "aud1".into(),
    });
    assert!(fx.contains(&Effect::Media {
        object: "aud1".into(),
        op: MediaOp::Play,
    }));
    assert!(fx.contains(&Effect::MediaSeek {
        object: "aud1".into(),
        ms: 1200,
    }));
    assert!(player.is_media_playing("aud1"));
    assert_eq!(player.variable("ended_count"), Some(&Value::Number(0.0)));

    // 2. MediaTime reaching trim.end_ms (4000) restarts at trim.start_ms (1200) without Stop or MediaEnds.
    let fx = player.handle(&Input::MediaTime {
        object: "aud1".into(),
        at_ms: 4000.0,
    });
    assert!(fx.contains(&Effect::MediaSeek {
        object: "aud1".into(),
        ms: 1200,
    }));
    assert!(!fx.iter().any(|e| matches!(
        e,
        Effect::Media {
            object,
            op: MediaOp::Stop
        } if object == "aud1"
    )));
    assert!(player.is_media_playing("aud1"));
    assert_eq!(player.variable("ended_count"), Some(&Value::Number(0.0)));

    // 3. Pause / resume and seek keep working.
    let fx = player.handle(&Input::PlayerPause);
    assert!(fx.contains(&Effect::Media {
        object: "aud1".into(),
        op: MediaOp::Pause,
    }));
    assert!(!player.is_media_playing("aud1"));
    let fx = player.handle(&Input::PlayerResume);
    assert!(fx.contains(&Effect::Media {
        object: "aud1".into(),
        op: MediaOp::Play,
    }));
    assert!(player.is_media_playing("aud1"));

    let fx = player.handle(&Input::PlayerSeek { ms: 1000 });
    assert!(fx.contains(&Effect::MediaSeek {
        object: "aud1".into(),
        ms: 2200,
    }));
    assert!(player.is_media_playing("aud1"));
    assert_eq!(player.variable("ended_count"), Some(&Value::Number(0.0)));

    // 4. Slide exit stops looping audio, and revisit restarts it.
    let fx = player.handle(&Input::Next);
    assert!(fx.contains(&Effect::Media {
        object: "aud1".into(),
        op: MediaOp::Stop,
    }));
    let fx = player.handle(&Input::Previous);
    assert!(fx.contains(&Effect::Media {
        object: "aud1".into(),
        op: MediaOp::Play,
    }));
    assert!(player.is_media_playing("aud1"));

    // 5. Untrimmed looping audio restarts on MediaEnded without MediaSeek or MediaEnds.
    let untrimmed_course = looping_audio_course(None);
    let mut untrimmed_player = Player::new(&untrimmed_course).expect("player");
    let start_fx = untrimmed_player.handle(&Input::Start);
    assert!(start_fx.contains(&Effect::Media {
        object: "aud1".into(),
        op: MediaOp::Play,
    }));
    let fx = untrimmed_player.handle(&Input::MediaEnded {
        object: "aud1".into(),
    });
    assert!(fx.contains(&Effect::Media {
        object: "aud1".into(),
        op: MediaOp::Play,
    }));
    assert!(!fx.iter().any(|e| matches!(
        e,
        Effect::MediaSeek { object, .. } if object == "aud1"
    )));
    assert!(untrimmed_player.is_media_playing("aud1"));
    assert_eq!(
        untrimmed_player.variable("ended_count"),
        Some(&Value::Number(0.0))
    );
}

#[test]
fn m91_t2_next_wake_wakes_smoothly_for_fading_web_video_and_captioned_audio() {
    let raw = json!({
        "schema_version": 1,
        "id": "m91t2-wake-fade",
        "title": "Wake Fade",
        "slide_size": { "w": 960, "h": 540 },
        "scenes": [{
            "id": "sc1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 10000,
                "objects": [
                    {
                        "id": "vid-plain",
                        "kind": { "type": "video", "src": "plain.mp4", "autoplay": false },
                        "frame": { "x": 10.0, "y": 10.0, "w": 100.0, "h": 60.0 }
                    },
                    {
                        "id": "vid-fade",
                        "kind": { "type": "video", "src": "fade.mp4", "autoplay": false, "fade_in_ms": 500 },
                        "frame": { "x": 120.0, "y": 10.0, "w": 100.0, "h": 60.0 }
                    },
                    {
                        "id": "aud-plain",
                        "kind": { "type": "audio", "src": "plain.mp3", "autoplay": false, "captions": "plain.vtt" },
                        "frame": { "x": 230.0, "y": 10.0, "w": 48.0, "h": 48.0 }
                    },
                    {
                        "id": "aud-fade",
                        "kind": { "type": "audio", "src": "fade.mp3", "autoplay": false, "captions": "fade.vtt", "fade_out_ms": 800 },
                        "frame": { "x": 290.0, "y": 10.0, "w": 48.0, "h": 48.0 }
                    }
                ],
                "triggers": [
                    { "when": { "event": "click", "object": "vid-plain" }, "action": { "action": "play_media", "object": "vid-plain" } },
                    { "when": { "event": "click", "object": "vid-fade" }, "action": { "action": "play_media", "object": "vid-fade" } },
                    { "when": { "event": "click", "object": "aud-plain" }, "action": { "action": "play_media", "object": "aud-plain" } },
                    { "when": { "event": "click", "object": "aud-fade" }, "action": { "action": "play_media", "object": "aud-fade" } }
                ]
            }]
        }]
    });
    let mut course = Course::from_json(&raw.to_string()).expect("valid course");
    course.player.show_seekbar = false;

    let mut player = Player::new(&course).expect("player");
    player.handle(&Input::Start);
    player.handle(&Input::Tick { ms: 10_000 });

    let web_opts = WakeOptions {
        video_painted_on_canvas: false,
        captions_on: true,
        lottie_handles_own_wake: true,
    };
    let click = |id: &str| Input::Click {
        object: id.to_owned(),
    };

    // Non-fading web video and captioned audio keep their 150 ms cadence.
    player.handle(&click("vid-plain"));
    assert_eq!(player.next_wake_ms_with(web_opts), Some(150));
    player.handle(&Input::MediaEnded {
        object: "vid-plain".into(),
    });

    player.handle(&click("aud-plain"));
    assert_eq!(player.next_wake_ms_with(web_opts), Some(150));
    player.handle(&Input::MediaEnded {
        object: "aud-plain".into(),
    });

    // Fading web video wakes smoothly (<= 20 ms) to feed the 15 ms Web Audio ramp.
    player.handle(&click("vid-fade"));
    let vid_wake = player
        .next_wake_ms_with(web_opts)
        .expect("fading web video wake");
    assert!(vid_wake <= 20, "expected <= 20 ms, got {vid_wake}");
    player.handle(&Input::MediaEnded {
        object: "vid-fade".into(),
    });

    // Fading captioned audio also wakes smoothly (<= 20 ms).
    player.handle(&click("aud-fade"));
    let aud_wake = player
        .next_wake_ms_with(web_opts)
        .expect("fading captioned audio wake");
    assert!(aud_wake <= 20, "expected <= 20 ms, got {aud_wake}");
    player.handle(&Input::MediaEnded {
        object: "aud-fade".into(),
    });
    assert_eq!(player.next_wake_ms_with(web_opts), None);
}
