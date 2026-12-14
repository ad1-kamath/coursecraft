//! M92 step s7: Per-video player controls runtime semantics (docs/spec/triggers.md).

use coursecraft_course::{Course, Value};
use serde_json::{Value as Json, json};

use crate::{Effect, Input, MediaOp, Player};

fn course_with(slides: Json) -> Course {
    let course = json!({
        "schema_version": 1,
        "id": "m92-t4",
        "title": "M92 T4",
        "variables": [{ "name": "hits", "value": 0 }],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    });
    Course::from_json(&course.to_string()).expect("valid course")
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
fn m92_t4_video_play_pause_matches_click_and_resumes_held_cue() {
    let c = course_with(json!([
        {
            "id": "s1",
            "title": "S1",
            "duration_ms": 10000,
            "objects": [
                {
                    "id": "vid",
                    "kind": {
                        "type": "video",
                        "src": "clip.mp4",
                        "autoplay": false,
                        "controls": "always",
                        "trim": { "start_ms": 1000, "end_ms": 9000 },
                        "cues": [{ "id": "c1", "at_ms": 3000.0, "name": "PauseHere", "pause": true }]
                    },
                    "frame": { "x": 10, "y": 10, "w": 320, "h": 180 }
                },
                {
                    "id": "vid_trig",
                    "kind": {
                        "type": "video",
                        "src": "clip2.mp4",
                        "autoplay": false,
                        "controls": "on_hover"
                    },
                    "frame": { "x": 350, "y": 10, "w": 320, "h": 180 }
                }
            ],
            "triggers": [
                {
                    "when": { "event": "click", "object": "vid_trig" },
                    "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 }
                }
            ]
        }
    ]));
    let mut p = started(&c);

    // Bar Play starts trimmed video at trim.start_ms.
    let fx = p.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Play,
    }));
    assert!(fx.contains(&Effect::MediaSeek {
        object: "vid".into(),
        ms: 1000,
    }));
    assert!(p.is_media_playing("vid"));

    // Crossing the pausing cue holds the video at 3000 ms.
    let fx = p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 3100.0,
    });
    assert!(fx.contains(&Effect::CueReached {
        object: "vid".into(),
        cue: "c1".into(),
    }));
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Pause,
    }));
    assert!(!p.is_media_playing("vid"));

    // Bar Play resumes from the held cue without re-firing it.
    let fx = p.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });
    assert!(fx.contains(&Effect::MediaSeek {
        object: "vid".into(),
        ms: 3000,
    }));
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Play,
    }));
    assert!(!fx.iter().any(|e| matches!(e, Effect::CueReached { .. })));

    // Bar Pause pauses, and resuming a Paused trimmed clip keeps its paused position.
    let fx = p.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Pause,
    }));
    let fx = p.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Play,
    }));
    assert!(
        !fx.iter().any(|e| matches!(e, Effect::MediaSeek { .. })),
        "resuming a Paused trimmed clip must keep its paused position: {fx:?}"
    );

    // Frame click on `vid_trig` runs author click trigger; bar Play/Pause still toggles playback.
    p.handle(&Input::Click {
        object: "vid_trig".into(),
    });
    assert_eq!(hits(&p), 1);
    assert!(!p.is_media_playing("vid_trig"));

    p.handle(&Input::VideoPlayPause {
        object: "vid_trig".into(),
    });
    assert!(p.is_media_playing("vid_trig"));
    assert_eq!(hits(&p), 1);
}

#[test]
fn m92_t4_video_seek_trimmed_clamps_handles_cues_and_never_moves_slide() {
    let c = course_with(json!([
        {
            "id": "s1",
            "title": "S1",
            "duration_ms": 10000,
            "objects": [
                {
                    "id": "vid",
                    "kind": {
                        "type": "video",
                        "src": "clip.mp4",
                        "autoplay": false,
                        "controls": "always",
                        "trim": { "start_ms": 2000, "end_ms": 8000 },
                        "cues": [
                            { "id": "c1", "at_ms": 3000.0, "name": "Cue1", "pause": false },
                            { "id": "c2", "at_ms": 5000.0, "name": "Cue2", "pause": false }
                        ]
                    },
                    "frame": { "x": 10, "y": 10, "w": 320, "h": 180 }
                }
            ],
            "triggers": [
                {
                    "when": { "event": "cue_reached", "object": "vid", "cue": "c1" },
                    "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 }
                },
                {
                    "when": { "event": "cue_reached", "object": "vid", "cue": "c2" },
                    "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 10 }
                }
            ]
        }
    ]));
    let mut p = started(&c);
    p.handle(&Input::Tick { ms: 1234 });
    let clock_before = p.state().base.ms;

    // Hostile seek < trim.start_ms clamps to 2000; slide clock never moves.
    let fx = p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 100,
        duration_ms: Some(12000),
    });
    assert!(fx.contains(&Effect::MediaSeek {
        object: "vid".into(),
        ms: 2000,
    }));
    assert_eq!(p.state().base.ms, clock_before);

    // Hostile seek > trim.end_ms clamps to 8000 (and fires media_ends at clip_end).
    // Forward seek over c1 (3000) and c2 (5000) marks them fired without firing them.
    let fx = p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 99_999,
        duration_ms: Some(12000),
    });
    assert!(fx.contains(&Effect::MediaSeek {
        object: "vid".into(),
        ms: 8000,
    }));
    assert!(!fx.iter().any(|e| matches!(e, Effect::CueReached { .. })));
    assert_eq!(hits(&p), 0);

    // Start playing, seek forward past c1 (3000) to 4000 (marks c1 fired, not c2),
    // then seek backward to 2500 (re-arms c1), then play and report MediaTime 3500 -> c1 fires!
    p.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });
    p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 4000,
        duration_ms: Some(12000),
    });
    assert_eq!(hits(&p), 0);

    p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 2500,
        duration_ms: Some(12000),
    });
    p.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 3500.0,
    });
    assert_eq!(hits(&p), 1);
    assert_eq!(p.state().base.ms, clock_before);
}

#[test]
fn m92_t4_video_seek_to_end_fires_media_ends_exactly_once() {
    let c = course_with(json!([
        {
            "id": "s1",
            "title": "S1",
            "duration_ms": 10000,
            "objects": [
                {
                    "id": "vid",
                    "kind": {
                        "type": "video",
                        "src": "clip.mp4",
                        "autoplay": false,
                        "controls": "always",
                        "trim": { "start_ms": 1000, "end_ms": 5000 }
                    },
                    "frame": { "x": 10, "y": 10, "w": 320, "h": 180 }
                }
            ],
            "triggers": [
                {
                    "when": { "event": "media_ends", "object": "vid" },
                    "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 }
                }
            ]
        }
    ]));
    let mut p = started(&c);
    p.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });

    // Seeking to clip_end stops and fires media_ends once.
    let fx = p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 5000,
        duration_ms: Some(10000),
    });
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Stop,
    }));
    assert_eq!(hits(&p), 1);

    // Second seek to clip_end and trailing MediaEnded do NOT fire media_ends again.
    p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 5000,
        duration_ms: Some(10000),
    });
    p.handle(&Input::MediaEnded {
        object: "vid".into(),
    });
    assert_eq!(hits(&p), 1);

    // Seeking strictly before clip_end re-arms media_ends; seeking to clip_end fires it again.
    p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 3000,
        duration_ms: Some(10000),
    });
    p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 5000,
        duration_ms: Some(10000),
    });
    assert_eq!(hits(&p), 2);
}

#[test]
fn m92_t4_video_toggle_mute_emits_effect_and_resets_on_slide_change() {
    let c = course_with(json!([
        {
            "id": "s1",
            "title": "S1",
            "duration_ms": 5000,
            "objects": [
                {
                    "id": "vid",
                    "kind": {
                        "type": "video",
                        "src": "clip.mp4",
                        "autoplay": false,
                        "controls": "always"
                    },
                    "frame": { "x": 10, "y": 10, "w": 320, "h": 180 }
                }
            ]
        },
        {
            "id": "s2",
            "title": "S2",
            "duration_ms": 5000,
            "objects": [
                {
                    "id": "vid",
                    "kind": {
                        "type": "video",
                        "src": "clip2.mp4",
                        "autoplay": false,
                        "controls": "always"
                    },
                    "frame": { "x": 10, "y": 10, "w": 320, "h": 180 }
                },
                {
                    "id": "restart_btn",
                    "kind": { "type": "button", "label": "Restart" },
                    "frame": { "x": 10, "y": 210, "w": 80, "h": 30 }
                }
            ],
            "triggers": [
                {
                    "when": { "event": "click", "object": "restart_btn" },
                    "action": { "action": "restart_course" }
                }
            ]
        }
    ]));
    let mut p = started(&c);
    assert!(!p.is_video_muted("vid"));

    let fx = p.handle(&Input::VideoToggleMute {
        object: "vid".into(),
    });
    assert!(fx.contains(&Effect::MediaMute {
        object: "vid".into(),
        muted: true,
    }));
    assert!(p.is_video_muted("vid"));

    let fx = p.handle(&Input::VideoToggleMute {
        object: "vid".into(),
    });
    assert!(fx.contains(&Effect::MediaMute {
        object: "vid".into(),
        muted: false,
    }));
    assert!(!p.is_video_muted("vid"));

    // Mute again, then navigate to s2 -> per-video mute resets.
    p.handle(&Input::VideoToggleMute {
        object: "vid".into(),
    });
    assert!(p.is_video_muted("vid"));
    p.handle(&Input::Next);
    assert!(!p.is_video_muted("vid"));

    // Mute on s2, then restart -> per-video mute resets.
    p.handle(&Input::VideoToggleMute {
        object: "vid".into(),
    });
    assert!(p.is_video_muted("vid"));
    p.handle(&Input::Click {
        object: "restart_btn".into(),
    });
    assert!(!p.is_video_muted("vid"));
}
