//! M85 step s7: Video in a new window runtime semantics (docs/spec/triggers.md).

use coursecraft_course::{BACKGROUND_AUDIO_ID, Course, Value};
use serde_json::{Value as Json, json};

use crate::{Effect, Input, MediaOp, MediaPlaybackState, Player};

fn click(o: &str) -> Input {
    Input::Click { object: o.into() }
}

fn course_with(slides: Json, bg_audio: bool) -> Course {
    let mut course = json!({
        "schema_version": 1,
        "id": "m85-s7",
        "title": "M85 s7",
        "variables": [{ "name": "hits", "value": 0 }],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    });
    if bg_audio {
        course["background_audio"] = json!({ "src": "bg.mp3", "volume": 0.4, "loop": true });
    }
    Course::from_json(&course.to_string()).expect("valid course")
}

fn video_nw(id: &str, trim: Option<(u64, Option<u64>)>) -> Json {
    let mut kind = json!({
        "type": "video",
        "src": "clip.mp4",
        "new_window": true
    });
    if let Some((start_ms, end_ms)) = trim {
        kind["trim"] = match end_ms {
            Some(end_ms) => json!({ "start_ms": start_ms, "end_ms": end_ms }),
            None => json!({ "start_ms": start_ms }),
        };
    }
    json!({
        "id": id,
        "kind": kind,
        "frame": { "x": 100, "y": 100, "w": 320, "h": 180 }
    })
}

fn btn(id: &str, y: u32) -> Json {
    json!({
        "id": id,
        "kind": { "type": "button", "label": id },
        "frame": { "x": 10, "y": y, "w": 80, "h": 30 }
    })
}

fn hits(p: &Player<'_>) -> i64 {
    match p.variable("hits") {
        Some(Value::Number(n)) => *n as i64,
        other => panic!("hits is {other:?}"),
    }
}

fn started(c: &Course) -> Player<'_> {
    let mut p = Player::new(c).expect("player");
    p.handle(&Input::Start);
    p
}

#[test]
fn m85_s7_open_and_close_via_input_and_escape() {
    let c = course_with(
        json!([
            {
                "id": "s1",
                "title": "One",
                "objects": [
                    video_nw("vid", Some((1500, Some(8000)))),
                    {
                        "id": "deco_vid",
                        "decorative": true,
                        "kind": { "type": "video", "src": "d.mp4", "new_window": true },
                        "frame": { "x": 0, "y": 0, "w": 40, "h": 40 }
                    },
                    btn("open_box", 400)
                ],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "vid" },
                        "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 }
                    },
                    {
                        "when": { "event": "click", "object": "open_box" },
                        "action": { "action": "lightbox_slide", "slide": "box" }
                    }
                ]
            },
            {
                "id": "box",
                "title": "Box",
                "objects": [video_nw("box_vid", None)]
            }
        ]),
        false,
    );
    let mut p = started(&c);
    assert_eq!(p.video_window_object(), None);
    let stops = p.keyboard_objects();
    assert!(stops.contains(&"vid".to_owned()), "{stops:?}");
    assert!(!stops.contains(&"deco_vid".to_owned()), "{stops:?}");

    // Decorative video does not open.
    p.handle(&click("deco_vid"));
    assert_eq!(p.video_window_object(), None);

    // Clicking opens after click triggers, emits VideoWindowOpened, Media Play, and MediaSeek for trim.
    let fx = p.handle(&click("vid"));
    assert_eq!(p.video_window_object(), Some("vid"));
    assert_eq!(hits(&p), 1);
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::Playing));
    assert_eq!(
        fx,
        vec![
            Effect::VariableChanged {
                variable: "hits".into(),
                value: Value::Number(1.0),
            },
            Effect::VideoWindowOpened {
                object: "vid".into(),
            },
            Effect::Media {
                object: "vid".into(),
                op: MediaOp::Play,
            },
            Effect::MediaSeek {
                object: "vid".into(),
                ms: 1500,
            },
        ]
    );

    // CloseVideoWindow stops video and emits VideoWindowClosed; repeating is silent.
    let fx = p.handle(&Input::CloseVideoWindow);
    assert_eq!(p.video_window_object(), None);
    assert_eq!(p.media_state("vid"), None);
    assert_eq!(
        fx,
        vec![
            Effect::Media {
                object: "vid".into(),
                op: MediaOp::Stop,
            },
            Effect::VideoWindowClosed {
                object: "vid".into(),
            },
        ]
    );
    assert!(p.handle(&Input::CloseVideoWindow).is_empty());

    // Escape closes video window; inside a lightbox Escape closes video window before lightbox.
    p.handle(&click("open_box"));
    assert!(p.lightbox_open());
    p.handle(&click("box_vid"));
    assert_eq!(p.video_window_object(), Some("box_vid"));

    let fx = p.handle(&Input::KeyPressed {
        key: "Escape".into(),
    });
    assert_eq!(p.video_window_object(), None);
    assert!(p.lightbox_open(), "first Escape closed only video window");
    assert_eq!(
        fx,
        vec![
            Effect::Media {
                object: "box_vid".into(),
                op: MediaOp::Stop,
            },
            Effect::VideoWindowClosed {
                object: "box_vid".into(),
            },
        ]
    );

    p.handle(&Input::KeyPressed {
        key: "Escape".into(),
    });
    assert!(!p.lightbox_open());
}

#[test]
fn m85_s7_pauses_and_resumes_slide_media() {
    let c = course_with(
        json!([
            {
                "id": "s1",
                "title": "One",
                "duration_ms": 10000,
                "objects": [
                    { "id": "aud_auto", "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                      "frame": { "x": 0, "y": 0, "w": 32, "h": 32 } },
                    { "id": "aud_paused", "kind": { "type": "audio", "src": "b.mp3", "autoplay": true },
                      "frame": { "x": 0, "y": 40, "w": 32, "h": 32 } },
                    video_nw("vid", None),
                    btn("pause_author", 350)
                ],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "pause_author" },
                        "action": { "action": "pause_media", "object": "aud_paused" }
                    }
                ]
            }
        ]),
        true,
    );
    let mut p = started(&c);
    assert!(p.is_media_playing("aud_auto"));
    assert!(p.is_media_playing("aud_paused"));
    assert!(p.is_media_playing(BACKGROUND_AUDIO_ID));

    // Author pauses `aud_paused` explicitly.
    p.handle(&click("pause_author"));
    assert_eq!(
        p.media_state("aud_paused"),
        Some(MediaPlaybackState::Paused)
    );

    // Opening video window pauses playing slide audio + background audio, leaves author-paused alone.
    let fx = p.handle(&click("vid"));
    assert_eq!(
        p.media_state("aud_auto"),
        Some(MediaPlaybackState::PausedByVideoWindow)
    );
    assert_eq!(
        p.media_state("aud_paused"),
        Some(MediaPlaybackState::Paused)
    );
    assert!(!p.is_media_playing(BACKGROUND_AUDIO_ID));
    assert!(fx.contains(&Effect::Media {
        object: "aud_auto".into(),
        op: MediaOp::Pause,
    }));
    assert!(fx.contains(&Effect::Media {
        object: BACKGROUND_AUDIO_ID.into(),
        op: MediaOp::Pause,
    }));
    assert!(!fx.iter().any(|e| matches!(
        e,
        Effect::Media { object, .. } if object == "aud_paused"
    )));

    // Closing video window resumes `aud_auto` and background audio, keeps `aud_paused` paused.
    let fx = p.handle(&Input::CloseVideoWindow);
    assert!(p.is_media_playing("aud_auto"));
    assert_eq!(
        p.media_state("aud_paused"),
        Some(MediaPlaybackState::Paused)
    );
    assert!(p.is_media_playing(BACKGROUND_AUDIO_ID));
    assert!(fx.contains(&Effect::Media {
        object: "aud_auto".into(),
        op: MediaOp::Play,
    }));
    assert!(fx.contains(&Effect::Media {
        object: BACKGROUND_AUDIO_ID.into(),
        op: MediaOp::Play,
    }));
    assert!(!fx.iter().any(|e| matches!(
        e,
        Effect::Media { object, .. } if object == "aud_paused"
    )));

    // If `player_paused` is set when closing, `aud_auto` moves to `PausedByPlayer` without Play.
    p.handle(&click("vid"));
    assert_eq!(
        p.media_state("aud_auto"),
        Some(MediaPlaybackState::PausedByVideoWindow)
    );
    p.handle(&Input::PlayerPause);
    let fx = p.handle(&Input::CloseVideoWindow);
    assert_eq!(
        p.media_state("aud_auto"),
        Some(MediaPlaybackState::PausedByPlayer)
    );
    assert!(
        !fx.contains(&Effect::Media {
            object: "aud_auto".into(),
            op: MediaOp::Play,
        }),
        "player_paused must suppress Play on close: {fx:?}"
    );
    // PlayerResume then starts `aud_auto`.
    let fx = p.handle(&Input::PlayerResume);
    assert!(fx.contains(&Effect::Media {
        object: "aud_auto".into(),
        op: MediaOp::Play,
    }));
}

#[test]
fn m85_s7_new_window_video_does_not_autoplay_inline() {
    let c = course_with(
        json!([
            {
                "id": "s1",
                "title": "One",
                "duration_ms": 6000,
                "objects": [
                    {
                        "id": "v_entry",
                        "kind": {
                            "type": "video",
                            "src": "a.mp4",
                            "autoplay": true,
                            "new_window": true
                        },
                        "frame": { "x": 10, "y": 10, "w": 160, "h": 90 }
                    },
                    {
                        "id": "v_later",
                        "timing": { "start_ms": 1000 },
                        "kind": {
                            "type": "video",
                            "src": "b.mp4",
                            "autoplay": true,
                            "new_window": true
                        },
                        "frame": { "x": 200, "y": 10, "w": 160, "h": 90 }
                    }
                ]
            }
        ]),
        false,
    );
    let mut p = Player::new(&c).expect("player");
    let fx_start = p.handle(&Input::Start);
    assert!(
        !fx_start.iter().any(|e| matches!(e, Effect::Media { .. })),
        "new_window video must not autoplay on entry: {fx_start:?}"
    );

    let fx_tick = p.handle(&Input::Tick { ms: 2000 });
    assert!(
        !fx_tick.iter().any(|e| matches!(e, Effect::Media { .. })),
        "new_window video must not autoplay when crossing start_ms: {fx_tick:?}"
    );

    let fx_seek = p.handle(&Input::PlayerSeek { ms: 1500 });
    assert!(
        !fx_seek
            .iter()
            .any(|e| matches!(e, Effect::Media { .. } | Effect::MediaSeek { .. })),
        "new_window video must not autoplay or seek on timeline seek: {fx_seek:?}"
    );
    assert_eq!(p.media_state("v_entry"), None);
    assert_eq!(p.media_state("v_later"), None);
}

#[test]
fn m85_s7_modal_blocks_clicks_and_keys_and_slide_change_closes_without_resuming_old_media() {
    let c = course_with(
        json!([
            {
                "id": "s1",
                "title": "One",
                "duration_ms": 10000,
                "objects": [
                    { "id": "aud", "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                      "frame": { "x": 0, "y": 0, "w": 32, "h": 32 } },
                    video_nw("vid", None),
                    btn("other", 320),
                    {
                        "id": "link_box",
                        "kind": {
                            "type": "text",
                            "text": "Go",
                            "runs": [{ "text": "Go", "link": { "type": "slide", "slide": "s2" } }]
                        },
                        "frame": { "x": 10, "y": 360, "w": 80, "h": 30 }
                    }
                ],
                "triggers": [
                    {
                        "when": { "event": "click", "object": "other" },
                        "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 10 }
                    },
                    {
                        "when": { "event": "hover_start", "object": "other" },
                        "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 100 }
                    },
                    {
                        "when": { "event": "hover_end", "object": "other" },
                        "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1000 }
                    },
                    {
                        "when": { "event": "key_pressed", "key": "x" },
                        "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 10000 }
                    },
                    {
                        "when": { "event": "timeline_reaches", "ms": 3000 },
                        "action": { "action": "change_state", "object": "vid", "state": "hidden" }
                    }
                ]
            },
            { "id": "s2", "title": "Two", "objects": [] }
        ]),
        true,
    );
    let mut p = started(&c);
    p.handle(&click("vid"));
    assert_eq!(p.video_window_object(), Some("vid"));
    assert!(p.keyboard_objects().is_empty());

    // Blocked while open: Click, LinkClicked, HoverStart, HoverEnd, non-Escape KeyPressed.
    p.handle(&click("other"));
    p.handle(&Input::LinkClicked {
        object: "link_box".into(),
        link: coursecraft_course::Link::Slide { slide: "s2".into() },
    });
    p.handle(&Input::HoverStart {
        object: "other".into(),
    });
    p.handle(&Input::HoverEnd {
        object: "other".into(),
    });
    p.handle(&Input::KeyPressed { key: "x".into() });
    assert_eq!(hits(&p), 0);
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s1"));
    assert_eq!(p.video_window_object(), Some("vid"));

    // Hiding the video on the timeline closes the video window and resumes media.
    let fx_hide = p.handle(&Input::Tick { ms: 3500 });
    assert_eq!(p.video_window_object(), None);
    assert!(fx_hide.contains(&Effect::VideoWindowClosed {
        object: "vid".into(),
    }));
    assert!(p.is_media_playing("aud"));

    // Restore state on s2/s1 jump test: jump while open closes without resuming old slide media.
    let mut p2 = started(&c);
    p2.handle(&click("vid"));
    let fx_jump = p2.handle(&Input::Next);
    assert_eq!(p2.current_slide().map(|s| s.id.as_str()), Some("s2"));
    assert_eq!(p2.video_window_object(), None);
    assert!(fx_jump.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Stop,
    }));
    assert!(fx_jump.contains(&Effect::VideoWindowClosed {
        object: "vid".into(),
    }));
    assert!(
        !fx_jump.contains(&Effect::Media {
            object: "aud".into(),
            op: MediaOp::Play,
        }),
        "slide change must not resume old slide media: {fx_jump:?}"
    );
    // Background audio is course-wide and resumes on the next slide.
    assert!(p2.is_media_playing(BACKGROUND_AUDIO_ID));
}

#[test]
fn m85_s7_suspend_data_omits_video_window() {
    let c = course_with(
        json!([
            {
                "id": "s1",
                "title": "One",
                "objects": [video_nw("vid", None)]
            }
        ]),
        true,
    );
    let mut p = started(&c);
    let before = crate::encode_suspend(&c, p.state());
    p.handle(&click("vid"));
    assert_eq!(p.video_window_object(), Some("vid"));
    assert_eq!(crate::encode_suspend(&c, p.state()), before);

    let json_state = serde_json::to_value(p.state()).expect("serialize state");
    assert!(json_state.get("video_window").is_none());
    assert!(json_state.get("video_window_paused_bg").is_none());
}

#[test]
fn m85_s7_video_window_holds_autoplay_and_player_resume_handovers() {
    // 1. Autoplay crossing while a modal video window is open is held as PausedByVideoWindow
    //    and starts (with its pending seek) only when the window closes.
    let c_auto = course_with(
        json!([
            {
                "id": "s1",
                "title": "Autoplay",
                "duration_ms": 10000,
                "objects": [
                    video_nw("vid", None),
                    {
                        "id": "aud_late",
                        "timing": { "start_ms": 1000 },
                        "kind": { "type": "audio", "src": "late.mp3", "autoplay": true },
                        "frame": { "x": 0, "y": 0, "w": 32, "h": 32 }
                    }
                ]
            }
        ]),
        false,
    );
    let mut p = started(&c_auto);
    p.handle(&click("vid"));
    assert_eq!(p.video_window_object(), Some("vid"));

    let fx_tick = p.handle(&Input::Tick { ms: 1500 });
    assert_eq!(
        p.media_state("aud_late"),
        Some(MediaPlaybackState::PausedByVideoWindow)
    );
    assert!(
        !fx_tick.contains(&Effect::Media {
            object: "aud_late".into(),
            op: MediaOp::Play,
        }),
        "autoplay must not play over open video window: {fx_tick:?}"
    );

    let fx_close = p.handle(&Input::CloseVideoWindow);
    assert_eq!(p.media_state("aud_late"), Some(MediaPlaybackState::Playing));
    assert!(fx_close.contains(&Effect::Media {
        object: "aud_late".into(),
        op: MediaOp::Play,
    }));
    assert!(fx_close.contains(&Effect::MediaSeek {
        object: "aud_late".into(),
        ms: 500,
    }));

    // 2. PlayerPause -> open vid -> PlayerResume hands PausedByPlayer and PausedAtCue media
    //    over to PausedByVideoWindow instead of playing over the open video window.
    let c_player = course_with(
        json!([
            {
                "id": "s1",
                "title": "Player pause handover",
                "duration_ms": 10000,
                "objects": [
                    {
                        "id": "aud",
                        "kind": { "type": "audio", "src": "a.mp3", "autoplay": true },
                        "frame": { "x": 0, "y": 0, "w": 32, "h": 32 }
                    },
                    {
                        "id": "v_cue",
                        "kind": {
                            "type": "video",
                            "src": "c.mp4",
                            "autoplay": true,
                            "cues": [{ "id": "c1", "name": "C1", "at_ms": 500.0, "pause": true }]
                        },
                        "frame": { "x": 0, "y": 40, "w": 80, "h": 45 }
                    },
                    video_nw("vid", None)
                ]
            }
        ]),
        false,
    );
    let mut p = started(&c_player);
    assert!(p.is_media_playing("aud"));
    assert!(p.is_media_playing("v_cue"));
    p.handle(&Input::MediaTime {
        object: "v_cue".into(),
        at_ms: 500.0,
    });
    assert_eq!(
        p.media_state("v_cue"),
        Some(MediaPlaybackState::PausedAtCue)
    );
    p.handle(&Input::PlayerPause);
    assert_eq!(
        p.media_state("aud"),
        Some(MediaPlaybackState::PausedByPlayer)
    );

    p.handle(&click("vid"));
    assert_eq!(p.video_window_object(), Some("vid"));
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::Playing));

    let fx_resume = p.handle(&Input::PlayerResume);
    assert_eq!(
        p.media_state("aud"),
        Some(MediaPlaybackState::PausedByVideoWindow)
    );
    assert_eq!(
        p.media_state("v_cue"),
        Some(MediaPlaybackState::PausedByVideoWindow)
    );
    assert!(
        !fx_resume.contains(&Effect::Media {
            object: "aud".into(),
            op: MediaOp::Play,
        }),
        "PlayerResume must not play aud over open video window: {fx_resume:?}"
    );
    assert!(
        !fx_resume.contains(&Effect::Media {
            object: "v_cue".into(),
            op: MediaOp::Play,
        }),
        "PlayerResume must not play PausedAtCue video over open video window: {fx_resume:?}"
    );

    let fx_close = p.handle(&Input::CloseVideoWindow);
    assert!(fx_close.contains(&Effect::Media {
        object: "aud".into(),
        op: MediaOp::Play,
    }));
    assert!(fx_close.contains(&Effect::Media {
        object: "v_cue".into(),
        op: MediaOp::Play,
    }));
}

#[test]
fn m85_s7_video_window_base_timeline_pause_and_resume_handover() {
    // Base-timeline PauseTimeline while base `vid` is open does not pause `vid`, and
    // releasing a PausedByTimeline base audio while a layer `vid_lyr` is open hands it
    // to PausedByVideoWindow instead of playing over `vid_lyr`.
    let c_tl = course_with(
        json!([
            {
                "id": "s1",
                "title": "Timeline pause handover",
                "duration_ms": 10000,
                "objects": [
                    video_nw("vid", None),
                    {
                        "id": "aud_base",
                        "kind": { "type": "audio", "src": "base.mp3", "autoplay": true },
                        "frame": { "x": 0, "y": 0, "w": 32, "h": 32 }
                    },
                    btn("show_lyr", 350)
                ],
                "triggers": [
                    {
                        "when": { "event": "timeline_reaches", "ms": 1000 },
                        "action": { "action": "pause_timeline" }
                    },
                    {
                        "when": { "event": "click", "object": "show_lyr" },
                        "action": { "action": "show_layer", "layer": "lyr" }
                    }
                ],
                "layers": [
                    {
                        "id": "lyr",
                        "name": "Layer",
                        "duration_ms": 5000,
                        "objects": [video_nw("vid_lyr", None)],
                        "triggers": [
                            {
                                "when": { "event": "timeline_reaches", "layer": "lyr", "ms": 1000 },
                                "action": { "action": "resume_timeline", "timeline": "slide" }
                            }
                        ]
                    }
                ]
            }
        ]),
        false,
    );
    let mut p = started(&c_tl);
    p.handle(&click("vid"));
    let fx_pause_tl = p.handle(&Input::Tick { ms: 1000 });
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::Playing));
    assert!(
        !fx_pause_tl.contains(&Effect::Media {
            object: "vid".into(),
            op: MediaOp::Pause,
        }),
        "base-timeline pause must not pause open modal video: {fx_pause_tl:?}"
    );

    // Close base vid: aud_base was paused by video window and base timeline is now paused,
    // so aud_base moves to PausedByTimeline.
    p.handle(&Input::CloseVideoWindow);
    assert_eq!(
        p.media_state("aud_base"),
        Some(MediaPlaybackState::PausedByTimeline)
    );

    // Show layer and open its video window; layer's timeline_reaches 1000 ms resumes base timeline.
    p.handle(&click("show_lyr"));
    p.handle(&click("vid_lyr"));
    assert_eq!(p.video_window_object(), Some("vid_lyr"));

    let fx_resume_tl = p.handle(&Input::Tick { ms: 1000 });
    assert!(
        fx_resume_tl.contains(&Effect::TimelineResumed { layer: None }),
        "layer trigger should resume base timeline: {fx_resume_tl:?}"
    );
    assert_eq!(
        p.media_state("aud_base"),
        Some(MediaPlaybackState::PausedByVideoWindow)
    );
    assert!(
        !fx_resume_tl.contains(&Effect::Media {
            object: "aud_base".into(),
            op: MediaOp::Play,
        }),
        "resuming base timeline must not play aud_base over open layer video window: {fx_resume_tl:?}"
    );

    let fx_close_lyr = p.handle(&Input::CloseVideoWindow);
    assert!(fx_close_lyr.contains(&Effect::Media {
        object: "aud_base".into(),
        op: MediaOp::Play,
    }));
}

#[test]
fn m85_s7_exit_course_stops_background_audio_paused_by_video_window() {
    let c = course_with(
        json!([
            {
                "id": "s1",
                "title": "Exit on media end",
                "objects": [video_nw("vid", None)],
                "triggers": [
                    {
                        "when": { "event": "media_ends", "object": "vid" },
                        "action": { "action": "exit_course" }
                    }
                ]
            }
        ]),
        true,
    );
    let mut p = started(&c);
    assert!(p.is_media_playing(BACKGROUND_AUDIO_ID));

    p.handle(&click("vid"));
    assert_eq!(p.video_window_object(), Some("vid"));
    assert!(!p.is_media_playing(BACKGROUND_AUDIO_ID));
    assert!(p.state().video_window_paused_bg);

    let fx = p.handle(&Input::MediaEnded {
        object: "vid".into(),
    });
    let stop_pos = fx.iter().position(|e| {
        matches!(
            e,
            Effect::Media {
                object,
                op: MediaOp::Stop
            } if object == BACKGROUND_AUDIO_ID
        )
    });
    let exit_pos = fx.iter().position(|e| matches!(e, Effect::Exit));
    assert!(
        matches!((stop_pos, exit_pos), (Some(s), Some(e)) if s < e),
        "ExitCourse must stop background audio paused by video window before Exit: {fx:?}"
    );
    assert!(!p.state().video_window_paused_bg);
}
