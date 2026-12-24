//! M109 step s3: runtime behaviour of a clip with removed parts.
//! See "Removed parts" in docs/spec/triggers.md.

#![allow(clippy::cast_precision_loss)]

use coursecraft_course::{ClipMap, Course, MediaCut, Trim, Value};
use serde_json::{Value as Json, json};

use crate::{
    Effect, Input, MediaOp, Player, decode_suspend, encode_suspend, media_fade_gain_for_object,
};

fn course(slides: Json) -> Course {
    let raw = json!({
        "schema_version": 1,
        "id": "m109-s3",
        "title": "M109 s3",
        "variables": [
            { "name": "hits", "value": 0 },
            { "name": "ended", "value": 0 }
        ],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
    });
    Course::from_json(&raw.to_string()).expect("valid course")
}

fn video_kind(
    autoplay: bool,
    trim: Option<(u64, u64)>,
    cuts: &[(u64, u64)],
    cues: &[(&str, u64, bool)],
) -> Json {
    let mut kind = json!({
        "type": "video",
        "src": "clip.mp4",
        "autoplay": autoplay,
        "controls": "always"
    });
    if let Some((start_ms, end_ms)) = trim {
        kind["trim"] = json!({ "start_ms": start_ms, "end_ms": end_ms });
    }
    if !cuts.is_empty() {
        kind["cuts"] = json!(
            cuts.iter()
                .map(|(start_ms, end_ms)| json!({ "start_ms": start_ms, "end_ms": end_ms }))
                .collect::<Vec<_>>()
        );
    }
    if !cues.is_empty() {
        kind["cues"] = json!(
            cues.iter()
                .map(|(id, at_ms, pause)| {
                    json!({ "id": id, "at_ms": *at_ms as f64, "name": id, "pause": pause })
                })
                .collect::<Vec<_>>()
        );
    }
    kind
}

fn slide_with(kind: Json, object_id: &str, mut triggers: Vec<Json>) -> Json {
    triggers.push(json!({
        "when": { "event": "media_ends", "object": object_id },
        "action": { "action": "set_variable", "variable": "ended", "op": "add", "value": 1 }
    }));
    json!([{
        "id": "s1",
        "title": "S1",
        "duration_ms": 60000,
        "objects": [{
            "id": object_id,
            "kind": kind,
            "frame": { "x": 10, "y": 10, "w": 320, "h": 180 }
        }],
        "triggers": triggers
    }, {
        "id": "s2",
        "title": "S2",
        "duration_ms": 5000,
        "objects": [],
        "triggers": []
    }])
}

fn cue_triggers(object_id: &str, ids: &[&str]) -> Vec<Json> {
    ids.iter()
        .map(|id| {
            json!({
                "when": { "event": "cue_reached", "object": object_id, "cue": id },
                "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 }
            })
        })
        .collect()
}

fn started(c: &Course) -> Player<'_> {
    let mut p = Player::new(c).expect("player");
    p.handle(&Input::Start);
    p
}

fn var(p: &Player<'_>, name: &str) -> f64 {
    match p.variable(name) {
        Some(Value::Number(n)) => *n,
        other => panic!("{name} is {other:?}"),
    }
}

fn media_time(p: &mut Player<'_>, object: &str, at_ms: f64) -> Vec<Effect> {
    p.handle(&Input::MediaTime {
        object: object.into(),
        at_ms,
    })
}

fn seek_ms(fx: &[Effect], object: &str) -> Vec<u64> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::MediaSeek { object: o, ms } if o == object => Some(*ms),
            _ => None,
        })
        .collect()
}

fn cue_ids(fx: &[Effect]) -> Vec<String> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::CueReached { cue, .. } => Some(cue.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn m109_s3_report_inside_cut_seeks_once_and_resends_after_250ms() {
    // Trimmed [1000, 11000), removed [3000, 5000).
    let c = course(slide_with(
        video_kind(true, Some((1000, 11000)), &[(3000, 5000)], &[]),
        "vid",
        vec![],
    ));
    let mut p = started(&c);

    // Hostile reports warn and change nothing.
    for bad in [f64::NAN, f64::INFINITY, -1.0] {
        let fx = media_time(&mut p, "vid", bad);
        assert!(
            fx.iter().any(|e| matches!(e, Effect::Warning { .. })),
            "hostile at_ms {bad} must warn: {fx:?}"
        );
        assert!(seek_ms(&fx, "vid").is_empty());
        assert!(p.is_media_playing("vid"));
    }

    let fx = media_time(&mut p, "vid", 3100.0);
    assert_eq!(
        seek_ms(&fx, "vid"),
        vec![5000],
        "first report in the cut: {fx:?}"
    );

    // Late reports from before the seek landed do not resend every tick.
    for at_ms in [3116.0, 3200.0, 3349.0] {
        let fx = media_time(&mut p, "vid", at_ms);
        assert!(
            seek_ms(&fx, "vid").is_empty(),
            "report at {at_ms} must not resend: {fx:?}"
        );
    }
    // Advancing 250 ms past the first send does resend (the seek was lost).
    let fx = media_time(&mut p, "vid", 3350.0);
    assert_eq!(
        seek_ms(&fx, "vid"),
        vec![5000],
        "resend after 250 ms: {fx:?}"
    );
    let fx = media_time(&mut p, "vid", 3400.0);
    assert!(seek_ms(&fx, "vid").is_empty(), "no third send yet: {fx:?}");

    // Leaving the cut clears the record; going back in sends again.
    let fx = media_time(&mut p, "vid", 5000.0);
    assert!(seek_ms(&fx, "vid").is_empty());
    let fx = media_time(&mut p, "vid", 3200.0);
    assert_eq!(
        seek_ms(&fx, "vid"),
        vec![5000],
        "re-entry sends again: {fx:?}"
    );

    // Stop clears the record, and replay starts it fresh.
    let fx = p.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Pause
    }));
    let fx = p.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Play
    }));
    let fx = media_time(&mut p, "vid", 3300.0);
    assert_eq!(
        seek_ms(&fx, "vid"),
        vec![5000],
        "a fresh play inside the cut seeks again: {fx:?}"
    );
}

#[test]
fn m109_s3_cues_in_cut_never_fire_and_boundaries_hold() {
    // Trimmed [1000, 11000), removed [3000, 5000).
    let cues = [
        ("before", 2000, false),
        ("at_start", 3000, false),
        ("inside", 4000, false),
        ("at_end", 5000, false),
        ("after", 6000, false),
    ];
    let c = course(slide_with(
        video_kind(true, Some((1000, 11000)), &[(3000, 5000)], &cues),
        "vid",
        cue_triggers("vid", &["before", "at_start", "inside", "at_end", "after"]),
    ));
    let mut p = started(&c);
    let mut seen: Vec<String> = Vec::new();
    for at_ms in [1500.0, 2500.0, 3100.0, 5100.0, 6100.0] {
        seen.extend(cue_ids(&media_time(&mut p, "vid", at_ms)));
    }
    assert_eq!(seen, vec!["before", "at_end", "after"]);
    assert_eq!(var(&p, "hits"), 3.0);

    // Seeking the slide clock back and replaying fires the kept cues
    // again and still never the removed ones.
    p.handle(&Input::PlayerSeek { ms: 0 });
    let mut replayed: Vec<String> = Vec::new();
    for at_ms in [2500.0, 3200.0, 5100.0] {
        replayed.extend(cue_ids(&media_time(&mut p, "vid", at_ms)));
    }
    assert_eq!(replayed, vec!["before", "at_end"]);
}

#[test]
fn m109_s3_one_report_jumping_over_a_cut_fires_kept_cues_on_both_sides() {
    let cues = [
        ("before", 2000, false),
        ("inside", 4000, false),
        ("at_end", 5000, false),
        ("after", 6000, false),
    ];
    let c = course(slide_with(
        video_kind(true, Some((1000, 11000)), &[(3000, 5000)], &cues),
        "vid",
        cue_triggers("vid", &["before", "inside", "at_end", "after"]),
    ));
    let mut p = started(&c);
    media_time(&mut p, "vid", 1500.0);
    let fx = media_time(&mut p, "vid", 6500.0);
    assert_eq!(cue_ids(&fx), vec!["before", "at_end", "after"], "{fx:?}");
    assert!(
        seek_ms(&fx, "vid").is_empty(),
        "the report landed past the cut, so no skip seek: {fx:?}"
    );
}

#[test]
fn m109_s3_pausing_cue_before_a_cut_holds_and_resumes_as_a_trimmed_clip() {
    let cues = [("hold", 2000, true), ("after", 6000, false)];
    let c = course(slide_with(
        video_kind(true, Some((1000, 11000)), &[(3000, 5000)], &cues),
        "vid",
        cue_triggers("vid", &["hold", "after"]),
    ));
    let mut p = started(&c);
    let fx = media_time(&mut p, "vid", 2500.0);
    assert_eq!(cue_ids(&fx), vec!["hold"]);
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Pause
    }));
    assert!(!p.is_media_playing("vid"));

    // Resume from the held cue plays again without refiring it.
    let fx = p.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });
    assert_eq!(seek_ms(&fx, "vid"), vec![2000], "{fx:?}");
    assert!(p.is_media_playing("vid"));

    // Then the cut is skipped and the later cue fires.
    let fx = media_time(&mut p, "vid", 3100.0);
    assert_eq!(seek_ms(&fx, "vid"), vec![5000], "{fx:?}");
    let fx = media_time(&mut p, "vid", 6100.0);
    assert_eq!(cue_ids(&fx), vec!["after"]);
    assert_eq!(var(&p, "hits"), 2.0);
}

#[test]
fn m109_s3_trailing_cut_ends_the_clip_once_at_its_start() {
    // Trimmed [1000, 9000), removed [7000, 9000): the clip ends at 7000.
    let cues = [("kept", 6000, false), ("at_start", 7000, false)];
    let c = course(slide_with(
        video_kind(true, Some((1000, 9000)), &[(7000, 9000)], &cues),
        "vid",
        cue_triggers("vid", &["kept", "at_start"]),
    ));
    let mut p = started(&c);
    let fx = media_time(&mut p, "vid", 6500.0);
    assert_eq!(cue_ids(&fx), vec!["kept"]);
    assert!(p.is_media_playing("vid"));

    let fx = media_time(&mut p, "vid", 7100.0);
    assert_eq!(
        cue_ids(&fx),
        Vec::<String>::new(),
        "no cue from the cut: {fx:?}"
    );
    assert!(
        seek_ms(&fx, "vid").is_empty(),
        "no seek into the end: {fx:?}"
    );
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Stop
    }));
    assert!(!p.is_media_playing("vid"));
    assert_eq!(var(&p, "ended"), 1.0);

    // Later position reports and a late natural end do not end it again.
    let fx = media_time(&mut p, "vid", 7200.0);
    assert!(cue_ids(&fx).is_empty());
    let fx = p.handle(&Input::MediaEnded {
        object: "vid".into(),
    });
    assert!(fx.iter().any(|e| matches!(e, Effect::Warning { .. })));
    assert_eq!(var(&p, "ended"), 1.0);

    // A report far past the end ends a fresh play the same way, once.
    let mut p2 = started(&c);
    let fx = media_time(&mut p2, "vid", f64::from(u32::MAX));
    assert!(!cue_ids(&fx).contains(&"at_start".to_owned()));
    assert_eq!(var(&p2, "ended"), 1.0, "{fx:?}");
}

#[test]
fn m109_s3_leading_cut_starts_playback_at_the_first_kept_position() {
    // Trimmed [1000, 11000), removed [0, 3000): first kept file time 3000.
    let c = course(slide_with(
        video_kind(true, Some((1000, 11000)), &[(0, 3000)], &[]),
        "vid",
        vec![],
    ));
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    assert!(p.is_media_playing("vid"));
    assert_eq!(seek_ms(&fx, "vid"), vec![3000], "autoplay at entry: {fx:?}");

    let c2 = course(slide_with(
        video_kind(false, Some((1000, 11000)), &[(0, 3000)], &[]),
        "vid",
        vec![],
    ));
    let mut p2 = started(&c2);
    let fx = p2.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });
    assert_eq!(seek_ms(&fx, "vid"), vec![3000], "fresh play: {fx:?}");
}

#[test]
fn m109_s3_autoplay_long_tick_player_seek_and_layer_resume_use_clip_time() {
    // Kept parts [1000, 6000) and [9000, 21000): clip 7000 is file 11000.
    let kind = video_kind(true, Some((1000, 21000)), &[(6000, 9000)], &[]);
    let obj = json!({
        "id": "vid",
        "kind": kind,
        "frame": { "x": 10, "y": 10, "w": 320, "h": 180 },
        "timing": { "start_ms": 2000 }
    });
    // A single long tick crossing the start lands by clip time.
    let slide = json!([{
        "id": "s1", "title": "S1", "duration_ms": 60000,
        "objects": [obj],
        "triggers": []
    }]);
    let c = course(slide);
    let mut p = started(&c);
    let fx = p.handle(&Input::Tick { ms: 9000 });
    assert_eq!(seek_ms(&fx, "vid"), vec![11000], "long tick: {fx:?}");

    // player_seek to slide clock 9000 (clip 7000) repositions to file 11000.
    let fx = p.handle(&Input::PlayerSeek { ms: 9000 });
    assert_eq!(seek_ms(&fx, "vid"), vec![11000], "player_seek: {fx:?}");
    // And back to clock 4000 (clip 2000), still in the first kept part.
    let fx = p.handle(&Input::PlayerSeek { ms: 4000 });
    assert_eq!(seek_ms(&fx, "vid"), vec![3000], "backward seek: {fx:?}");
}

#[test]
fn m109_s3_resumed_layer_autoplay_resumes_at_the_mapped_file_position() {
    // Kept parts [1000, 6000) and [9000, 21000).
    let kind = video_kind(true, Some((1000, 21000)), &[(6000, 9000)], &[]);
    let c = course(json!([{
        "id": "s1", "title": "S1", "duration_ms": 60000,
        "objects": [
            { "id": "show_btn", "kind": { "type": "button", "label": "Show" },
              "frame": { "x": 10, "y": 10, "w": 80, "h": 40 } },
            { "id": "hide_btn", "kind": { "type": "button", "label": "Hide" },
              "frame": { "x": 100, "y": 10, "w": 80, "h": 40 } }
        ],
        "triggers": [
            { "when": { "event": "click", "object": "show_btn" },
              "action": { "action": "show_layer", "layer": "l1" } },
            { "when": { "event": "click", "object": "hide_btn" },
              "action": { "action": "hide_layer", "layer": "l1" } }
        ],
        "layers": [{
            "id": "l1", "name": "Clip layer", "duration_ms": 30000, "revisit": "resume",
            "objects": [{
                "id": "vid", "kind": kind,
                "frame": { "x": 10, "y": 10, "w": 320, "h": 180 }
            }]
        }]
    }]));
    let mut p = started(&c);
    let fx = p.handle(&Input::Click {
        object: "show_btn".into(),
    });
    assert_eq!(seek_ms(&fx, "vid"), vec![1000], "first show: {fx:?}");
    p.handle(&Input::Tick { ms: 7000 });
    let fx = p.handle(&Input::Click {
        object: "hide_btn".into(),
    });
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Stop
    }));
    // Resumed at layer clock 7000: clip 7000 maps to file 11000.
    let fx = p.handle(&Input::Click {
        object: "show_btn".into(),
    });
    assert_eq!(seek_ms(&fx, "vid"), vec![11000], "resumed layer: {fx:?}");
    assert!(p.is_media_playing("vid"));
}

#[test]
fn m109_s3_video_seek_snaps_out_of_cuts_and_ends_at_a_trailing_cut() {
    let cues = [
        ("c1", 2000, false),
        ("gone", 4000, false),
        ("c2", 5000, false),
    ];
    let c = course(slide_with(
        video_kind(false, Some((1000, 11000)), &[(3000, 5000)], &cues),
        "vid",
        cue_triggers("vid", &["c1", "gone", "c2"]),
    ));
    let mut p = started(&c);
    p.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });

    // A target inside the cut snaps to the next kept position (5000).
    let fx = p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 4000,
        duration_ms: Some(20_000),
    });
    assert_eq!(seek_ms(&fx, "vid"), vec![5000], "{fx:?}");
    assert_eq!(var(&p, "ended"), 0.0);
    // Cues at or before 5000 are marked passed by the seek, not fired.
    let fx = media_time(&mut p, "vid", 5100.0);
    assert!(cue_ids(&fx).is_empty(), "{fx:?}");

    // Seeking back before the clip rearms the kept cue before the cut.
    let fx = p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 0,
        duration_ms: None,
    });
    assert_eq!(
        seek_ms(&fx, "vid"),
        vec![1000],
        "clamped to trim start: {fx:?}"
    );
    let fx = media_time(&mut p, "vid", 2500.0);
    assert_eq!(cue_ids(&fx), vec!["c1"], "{fx:?}");

    // Seeking past the end ends the clip once.
    let fx = p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: u64::MAX,
        duration_ms: Some(20_000),
    });
    assert_eq!(seek_ms(&fx, "vid"), vec![11000], "{fx:?}");
    assert_eq!(var(&p, "ended"), 1.0);
    assert!(!p.is_media_playing("vid"));

    // A target in a trailing cut ends the clip at the effective end.
    let c2 = course(slide_with(
        video_kind(false, Some((1000, 9000)), &[(7000, 9000)], &[]),
        "vid",
        vec![],
    ));
    let mut p2 = started(&c2);
    p2.handle(&Input::VideoPlayPause {
        object: "vid".into(),
    });
    let fx = p2.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 8000,
        duration_ms: Some(9000),
    });
    assert_eq!(seek_ms(&fx, "vid"), vec![7000], "{fx:?}");
    assert_eq!(var(&p2, "ended"), 1.0, "{fx:?}");
}

#[test]
fn m109_s3_audio_loop_restarts_at_the_first_kept_position() {
    let audio = |trim: (u64, u64), cuts: &[(u64, u64)]| {
        let mut kind = json!({ "type": "audio", "src": "a.mp3", "autoplay": true, "loop": true });
        kind["trim"] = json!({ "start_ms": trim.0, "end_ms": trim.1 });
        kind["cuts"] = json!(
            cuts.iter()
                .map(|(s, e)| json!({ "start_ms": s, "end_ms": e }))
                .collect::<Vec<_>>()
        );
        kind
    };
    // Middle cut: loop by media_time at the effective end and by a
    // natural end both restart at 1000 without firing media_ends.
    let c = course(slide_with(
        audio((1000, 11000), &[(3000, 5000)]),
        "aud",
        vec![],
    ));
    let mut p = started(&c);
    let fx = media_time(&mut p, "aud", 11_000.0);
    assert_eq!(seek_ms(&fx, "aud"), vec![1000], "{fx:?}");
    assert_eq!(var(&p, "ended"), 0.0);
    assert!(p.is_media_playing("aud"));
    let fx = p.handle(&Input::MediaEnded {
        object: "aud".into(),
    });
    assert_eq!(seek_ms(&fx, "aud"), vec![1000], "{fx:?}");
    assert_eq!(var(&p, "ended"), 0.0);

    // Leading cut: the restart position is the first kept position.
    let c2 = course(slide_with(
        audio((1000, 11000), &[(0, 3000)]),
        "aud",
        vec![],
    ));
    let mut p2 = started(&c2);
    let fx = p2.handle(&Input::MediaEnded {
        object: "aud".into(),
    });
    assert_eq!(seek_ms(&fx, "aud"), vec![3000], "{fx:?}");
    assert!(p2.is_media_playing("aud"));
}

#[test]
fn m109_s3_fades_use_clip_time_and_the_kept_length() {
    // Kept length 6000 (window 10000 minus a 4000 cut). Fades of
    // 4000/4000 exceed it, so they scale to 3000/3000 over the kept
    // clip; over the whole 10000 window they would not scale at all.
    let raw = json!({
        "id": "aud",
        "kind": {
            "type": "audio", "src": "a.mp3",
            "trim": { "start_ms": 1000, "end_ms": 11000 },
            "cuts": [{ "start_ms": 3000, "end_ms": 7000 }],
            "fade_in_ms": 4000, "fade_out_ms": 4000
        },
        "frame": { "x": 0, "y": 0, "w": 10, "h": 10 }
    });
    let course_one = course(json!([{
        "id": "s1", "title": "S1", "duration_ms": 60000,
        "objects": [raw.clone()], "triggers": []
    }]));
    let obj = &course_one.scenes[0].slides[0].objects[0];
    // File 2500 is clip 1500 of a 3000 fade-in: half gain. File-time
    // arithmetic over the window would give 1500/4000.
    let gain = media_fade_gain_for_object(obj, 2500, Some(11_000));
    assert!((gain - 0.5).abs() < 1e-4, "gain at file 2500 is {gain}");
    // File 10000 is clip 5000, 1000 ms from the kept end: a third gain.
    let gain = media_fade_gain_for_object(obj, 10_000, Some(11_000));
    assert!(
        (gain - (1.0 / 3.0)).abs() < 1e-4,
        "gain at file 10000 is {gain}"
    );
    // Inside the cut the position snaps to the next kept clip position
    // (clip 2000 of the 3000 fade-in).
    let gain = media_fade_gain_for_object(obj, 5000, Some(11_000));
    assert!(
        (gain - (2.0 / 3.0)).abs() < 1e-4,
        "gain inside the cut is {gain}"
    );
    // At the effective ends the gain is 0.
    assert_eq!(media_fade_gain_for_object(obj, 1000, Some(11_000)), 0.0);
    assert_eq!(media_fade_gain_for_object(obj, 11000, Some(11_000)), 0.0);
}

#[test]
fn m109_s3_lightbox_video_window_pause_and_saved_progress_keep_cut_behaviour() {
    // Base video with a cut, a button opening a lightbox over s2.
    let kind = video_kind(true, Some((1000, 11000)), &[(3000, 5000)], &[]);
    let c = course(json!([{
        "id": "s1", "title": "S1", "duration_ms": 60000,
        "objects": [
            { "id": "vid", "kind": kind, "frame": { "x": 10, "y": 10, "w": 320, "h": 180 } },
            { "id": "open_btn", "kind": { "type": "button", "label": "Open" },
              "frame": { "x": 400, "y": 10, "w": 80, "h": 40 } }
        ],
        "triggers": [{
            "when": { "event": "click", "object": "open_btn" },
            "action": { "action": "lightbox_slide", "slide": "s2" }
        }]
    }, {
        "id": "s2", "title": "S2", "duration_ms": 5000, "objects": [], "triggers": []
    }]));
    let mut p = started(&c);
    let fx = media_time(&mut p, "vid", 3100.0);
    assert_eq!(seek_ms(&fx, "vid"), vec![5000]);

    // Saved progress never carries the cut-seek record.
    assert!(!p.state().media_cut_seek.is_empty());
    let saved = encode_suspend(&c, p.state());
    let decoded = decode_suspend(&c, &saved).expect("decode");
    assert!(decoded.media_cut_seek.is_empty());
    let resumed = Player::resume(&c, decoded).expect("resume");
    assert_eq!(resumed.media_state("vid"), None);

    // A lightbox round trip pauses and resumes the base clip; the
    // 250 ms resend window survives it.
    p.handle(&Input::Click {
        object: "open_btn".into(),
    });
    p.handle(&Input::CloseLightbox);
    assert!(p.is_media_playing("vid"));
    let fx = media_time(&mut p, "vid", 3200.0);
    assert!(
        seek_ms(&fx, "vid").is_empty(),
        "still in the window: {fx:?}"
    );
    let fx = media_time(&mut p, "vid", 3400.0);
    assert_eq!(seek_ms(&fx, "vid"), vec![5000], "{fx:?}");

    // The learner's pause holds the clip the same way; playback speed
    // changes nothing about reported positions.
    p.handle(&Input::SetSpeed { rate: 2.0 });
    let fx = p.handle(&Input::PlayerPause);
    assert!(fx.contains(&Effect::Media {
        object: "vid".into(),
        op: MediaOp::Pause
    }));
    let fx = media_time(&mut p, "vid", 3600.0);
    assert!(
        seek_ms(&fx, "vid").is_empty(),
        "paused reports do nothing: {fx:?}"
    );
    p.handle(&Input::PlayerResume);
    let fx = media_time(&mut p, "vid", 3650.0);
    assert_eq!(
        seek_ms(&fx, "vid"),
        vec![5000],
        "advance past 250 ms resends: {fx:?}"
    );
}

#[test]
fn m109_s3_video_window_starts_at_the_first_kept_position() {
    let mut kind = video_kind(false, Some((1000, 11000)), &[(0, 3000)], &[]);
    kind["new_window"] = json!(true);
    let c = course(slide_with(kind, "vid", vec![]));
    let mut p = started(&c);
    let fx = p.handle(&Input::Click {
        object: "vid".into(),
    });
    assert!(fx.contains(&Effect::VideoWindowOpened {
        object: "vid".into()
    }));
    assert_eq!(seek_ms(&fx, "vid"), vec![3000], "{fx:?}");
    // The window video follows the same cut skipping.
    let fx = media_time(&mut p, "vid", 4000.0);
    assert!(seek_ms(&fx, "vid").is_empty(), "4000 is kept here: {fx:?}");
    let fx = p.handle(&Input::CloseVideoWindow);
    assert!(fx.contains(&Effect::VideoWindowClosed {
        object: "vid".into()
    }));
    assert!(!p.is_media_playing("vid"));
}

#[test]
fn m109_s3_hostile_cuts_are_tolerated_without_panicking() {
    // Overlapping and reversed cuts, a cut past the end, and an empty
    // cut: the map merges and clamps them. Validation would refuse this
    // course, so it is played unvalidated, as a hostile file would be.
    let raw = json!({
        "schema_version": 1,
        "id": "m109-s3-hostile",
        "title": "Hostile",
        "variables": [{ "name": "ended", "value": 0 }],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
            "id": "s1", "title": "S1", "duration_ms": 60000,
            "objects": [{
                "id": "vid",
                "kind": {
                    "type": "video", "src": "clip.mp4", "autoplay": true,
                    "trim": { "start_ms": 0, "end_ms": 20000 },
                    "cuts": [
                        { "start_ms": 5000, "end_ms": 7000 },
                        { "start_ms": 3000, "end_ms": 6000 },
                        { "start_ms": 15000, "end_ms": u64::MAX },
                        { "start_ms": 9000, "end_ms": 9000 },
                        { "start_ms": 12000, "end_ms": 1000 }
                    ],
                    "cues": [{ "id": "c1", "at_ms": 4000.0, "name": "gone" }]
                },
                "frame": { "x": 10, "y": 10, "w": 320, "h": 180 }
            }],
            "triggers": []
        }] }]
    });
    let c = Course::from_json(&raw.to_string()).expect("parses");
    let mut p = Player::new_unvalidated(&c);
    p.handle(&Input::Start);
    assert!(p.is_media_playing("vid"));
    // The two overlapping cuts merge to [3000, 7000).
    let fx = media_time(&mut p, "vid", 5500.0);
    assert_eq!(seek_ms(&fx, "vid"), vec![7000], "{fx:?}");
    assert!(cue_ids(&fx).is_empty(), "cue inside the merged cut: {fx:?}");
    // A report past every end ends the clip once, never panicks.
    let fx = media_time(&mut p, "vid", f64::from(u32::MAX));
    assert!(!p.is_media_playing("vid"), "{fx:?}");
    // VideoSeek with hostile values on a fresh play never panics.
    let fx = p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: u64::MAX,
        duration_ms: Some(u64::MAX),
    });
    assert!(!seek_ms(&fx, "vid").is_empty());
}

/// Tiny seeded generator (xorshift64) for the random comparison.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, bound: u64) -> u64 {
        if bound == 0 { 0 } else { self.next() % bound }
    }
}

/// Play the cut course with a host that advances in file time by the
/// given steps and applies every seek the runtime sends. Returns the
/// cue ids fired, in order, and how often `media_ends` fired.
fn simulate_cut(
    trim: Trim,
    cuts: &[MediaCut],
    cue_specs: &[(&str, u64)],
    steps: &[u64],
) -> (Vec<String>, f64) {
    let cut_pairs: Vec<(u64, u64)> = cuts.iter().map(|c| (c.start_ms, c.end_ms)).collect();
    let cue_list: Vec<(&str, u64, bool)> =
        cue_specs.iter().map(|(id, at)| (*id, *at, false)).collect();
    let c = course(slide_with(
        video_kind(
            true,
            Some((trim.start_ms, trim.end_ms.expect("finite trim"))),
            &cut_pairs,
            &cue_list,
        ),
        "vid",
        cue_triggers(
            "vid",
            &cue_specs.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
        ),
    ));
    let map = ClipMap::new(Some(trim), cuts, trim.end_ms);
    let end_file = map.effective_end_ms().expect("finite end") as f64;
    let mut p = started(&c);
    let mut pos = map.effective_start_ms() as f64;
    let mut fired: Vec<String> = Vec::new();
    for &step in steps {
        if pos >= end_file || var(&p, "ended") > 0.0 {
            break;
        }
        pos += step as f64;
        let fx = media_time(&mut p, "vid", pos);
        fired.extend(cue_ids(&fx));
        if let Some(ms) = seek_ms(&fx, "vid").first() {
            pos = *ms as f64;
        }
    }
    (fired, var(&p, "ended"))
}

/// Play the hand-made equivalent: a plain clip whose cues sit at the
/// clip-time positions the map gives the kept cues.
fn simulate_equivalent(
    trim: Trim,
    cuts: &[MediaCut],
    cue_specs: &[(&str, u64)],
    steps: &[u64],
) -> (Vec<String>, f64) {
    let map = ClipMap::new(Some(trim), cuts, trim.end_ms);
    let kept_cues: Vec<(&str, u64, bool)> = cue_specs
        .iter()
        .filter_map(|(id, at)| {
            map.file_to_clip_ms(*at)
                .filter(|clip_ms| {
                    map.removed_at(*at).is_none()
                        && *clip_ms < map.clip_length_ms().expect("finite")
                })
                .map(|clip_ms| (*id, clip_ms, false))
        })
        .collect();
    let ids: Vec<&str> = kept_cues.iter().map(|(id, _, _)| *id).collect();
    // The equivalent file is the kept clip on its own: trimmed to its
    // kept length, so a report at its end ends it like the cut clip.
    let length_ms = map.clip_length_ms().expect("finite");
    let c = course(slide_with(
        video_kind(true, Some((0, length_ms)), &[], &kept_cues),
        "vid",
        cue_triggers("vid", &ids),
    ));
    let length = length_ms as f64;
    let mut p = started(&c);
    let mut pos = 0.0f64;
    let mut fired: Vec<String> = Vec::new();
    for &step in steps {
        if pos >= length || var(&p, "ended") > 0.0 {
            break;
        }
        pos += step as f64;
        fired.extend(cue_ids(&media_time(&mut p, "vid", pos)));
    }
    (fired, var(&p, "ended"))
}

#[test]
fn m109_s3_tick_sizes_1_16_250_5000_give_the_same_events() {
    let trim = Trim {
        start_ms: 1000,
        end_ms: Some(15000),
    };
    let cuts = [MediaCut {
        start_ms: 4000,
        end_ms: 6000,
    }];
    let cues: [(&str, u64); 5] = [
        ("a", 2000),
        ("gone", 5000),
        ("b", 6000),
        ("c", 9000),
        ("d", 14000),
    ];
    let mut reference: Option<(Vec<String>, f64)> = None;
    for step in [1u64, 16, 250, 5000] {
        let steps = vec![step; 40_000];
        let got = simulate_cut(trim, &cuts, &cues, &steps);
        assert_eq!(got.1, 1.0, "step {step} must end once: {got:?}");
        assert_eq!(
            got.0,
            vec![
                "a".to_string(),
                "b".to_string(),
                "c".to_string(),
                "d".to_string()
            ],
            "step {step}"
        );
        if let Some(expected) = &reference {
            assert_eq!(&got, expected, "step {step} differs");
        } else {
            reference = Some(got);
        }
    }
}

#[test]
fn m109_s3_random_cut_clips_match_their_hand_made_equivalents() {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    for case in 0..40 {
        let window_start = rng.below(4) * 1000;
        let window_end = window_start + 20_000;
        let trim = Trim {
            start_ms: window_start,
            end_ms: Some(window_end),
        };
        // One to three cuts with kept parts of at least 2000 ms between.
        let mut cuts: Vec<MediaCut> = Vec::new();
        let mut cursor = window_start + 3000;
        for _ in 0..1 + rng.below(3) {
            let start = cursor + rng.below(3000);
            let end = start + 1000 + rng.below(3000);
            if end + 2000 >= window_end {
                break;
            }
            cuts.push(MediaCut {
                start_ms: start,
                end_ms: end,
            });
            cursor = end + 2000;
        }
        assert!(!cuts.is_empty(), "case {case} needs a cut");
        let map = ClipMap::new(Some(trim), &cuts, Some(window_end));
        // Cues: two inside each kept part, one inside each cut, and one
        // exactly at each cut start.
        let mut cues: Vec<(String, u64)> = Vec::new();
        let mut n = 0;
        for part in map.kept_parts() {
            let end = part.end_ms.expect("finite kept part");
            cues.push((format!("c{n}"), part.start_ms + 500));
            n += 1;
            if end > part.start_ms + 1500 {
                cues.push((format!("c{n}"), end - 500));
                n += 1;
            }
        }
        for cut in &cuts {
            cues.push((format!("c{n}"), cut.start_ms));
            n += 1;
            cues.push((format!("c{n}"), cut.start_ms + 500));
            n += 1;
        }
        cues.sort_by_key(|(_, at)| *at);
        let cue_specs: Vec<(&str, u64)> = cues.iter().map(|(id, at)| (id.as_str(), *at)).collect();
        let steps: Vec<u64> = (0..600).map(|_| 1 + rng.below(4000)).collect();

        let (cut_cues, cut_ended) = simulate_cut(trim, &cuts, &cue_specs, &steps);
        let (eq_cues, eq_ended) = simulate_equivalent(trim, &cuts, &cue_specs, &steps);
        assert_eq!(cut_cues, eq_cues, "case {case} trim {trim:?} cuts {cuts:?}");
        assert_eq!(cut_ended, 1.0, "case {case} cut clip must end once");
        assert_eq!(eq_ended, 1.0, "case {case} equivalent must end once");
        assert!(!cut_cues.is_empty(), "case {case} must fire kept cues");
    }
}

#[test]
fn m109_s3_player_seek_to_start_restarts_stopped_untrimmed_cut_clip_with_seek() {
    // Untrimmed autoplay video with a middle cut [3000, 5000): effective start is 0.
    let c = course(slide_with(
        video_kind(true, None, &[(3000, 5000)], &[]),
        "vid",
        vec![],
    ));
    let mut p = started(&c);
    p.handle(&Input::MediaEnded {
        object: "vid".into(),
    });
    assert!(!p.is_media_playing("vid"));
    p.handle(&Input::Tick { ms: 2000 });
    let fx = p.handle(&Input::PlayerSeek { ms: 0 });
    let play_pos = fx.iter().position(|e| {
        matches!(
            e,
            Effect::Media {
                object,
                op: MediaOp::Play
            } if object == "vid"
        )
    });
    let seek_pos = fx
        .iter()
        .position(|e| matches!(e, Effect::MediaSeek { object, ms: 0 } if object == "vid"));
    assert!(
        matches!((play_pos, seek_pos), (Some(a), Some(b)) if a < b),
        "expected Media(Play) then MediaSeek(0) for stopped untrimmed cut clip, got {fx:?}"
    );
}

mod huntm109_d_tests {
    // Area D break-it hunt (M109): playing cut clips.

    #![allow(clippy::cast_precision_loss)]

    use coursecraft_course::{Course, Value};
    use serde_json::{Value as Json, json};

    use crate::{Effect, Input, MediaOp, Player};

    fn course(slides: Json) -> Course {
        let raw = json!({
            "schema_version": 1,
            "id": "hunt-d",
            "title": "Hunt D",
            "variables": [
                { "name": "hits", "value": 0 },
                { "name": "ended", "value": 0 }
            ],
            "scenes": [{ "id": "sc", "title": "Scene", "slides": slides }]
        });
        Course::from_json(&raw.to_string()).expect("valid course")
    }

    fn video_kind(
        autoplay: bool,
        trim: Option<(u64, u64)>,
        cuts: &[(u64, u64)],
        cues: &[(&str, u64, bool)],
    ) -> Json {
        let mut kind = json!({
            "type": "video",
            "src": "clip.mp4",
            "autoplay": autoplay,
            "controls": "always"
        });
        if let Some((start_ms, end_ms)) = trim {
            kind["trim"] = json!({ "start_ms": start_ms, "end_ms": end_ms });
        }
        if !cuts.is_empty() {
            kind["cuts"] = json!(
                cuts.iter()
                    .map(|(start_ms, end_ms)| json!({ "start_ms": start_ms, "end_ms": end_ms }))
                    .collect::<Vec<_>>()
            );
        }
        if !cues.is_empty() {
            kind["cues"] = json!(
                cues.iter()
                    .map(|(id, at_ms, pause)| {
                        json!({ "id": id, "at_ms": *at_ms as f64, "name": id, "pause": pause })
                    })
                    .collect::<Vec<_>>()
            );
        }
        kind
    }

    fn slide_with(kind: Json, object_id: &str, mut triggers: Vec<Json>) -> Json {
        triggers.push(json!({
            "when": { "event": "media_ends", "object": object_id },
            "action": { "action": "set_variable", "variable": "ended", "op": "add", "value": 1 }
        }));
        json!([{
            "id": "s1",
            "title": "S1",
            "duration_ms": 60000,
            "objects": [{
                "id": object_id,
                "kind": kind,
                "frame": { "x": 10, "y": 10, "w": 320, "h": 180 }
            }],
            "triggers": triggers
        }])
    }

    fn cue_triggers(object_id: &str, ids: &[&str]) -> Vec<Json> {
        ids.iter()
            .map(|id| {
                json!({
                    "when": { "event": "cue_reached", "object": object_id, "cue": id },
                    "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 }
                })
            })
            .collect()
    }

    fn started(c: &Course) -> Player<'_> {
        let mut p = Player::new(c).expect("player");
        p.handle(&Input::Start);
        p
    }

    fn media_time(p: &mut Player<'_>, object: &str, at_ms: f64) -> Vec<Effect> {
        p.handle(&Input::MediaTime {
            object: object.into(),
            at_ms,
        })
    }

    fn seek_ms(fx: &[Effect], object: &str) -> Vec<u64> {
        fx.iter()
            .filter_map(|e| match e {
                Effect::MediaSeek { object: o, ms } if o == object => Some(*ms),
                _ => None,
            })
            .collect()
    }

    fn cue_ids(fx: &[Effect]) -> Vec<String> {
        fx.iter()
            .filter_map(|e| match e {
                Effect::CueReached { cue, .. } => Some(cue.clone()),
                _ => None,
            })
            .collect()
    }

    fn var(p: &Player<'_>, name: &str) -> f64 {
        match p.variable(name) {
            Some(Value::Number(n)) => *n,
            other => panic!("{name} is {other:?}"),
        }
    }

    fn media_ended(p: &mut Player<'_>, object: &str) -> Vec<Effect> {
        p.handle(&Input::MediaEnded {
            object: object.into(),
        })
    }

    /// A trigger-started cut video without cues: a timeline seek must clear the
    /// removed-part skip record like any other seek.
    #[test]
    fn huntm109_d_player_seek_clears_cut_record_for_trigger_video_without_cues() {
        let c = course(slide_with(
            video_kind(false, Some((1000, 11000)), &[(3000, 5000)], &[]),
            "vid",
            vec![],
        ));
        let mut p = started(&c);
        p.handle(&Input::VideoPlayPause {
            object: "vid".into(),
        });
        let fx = media_time(&mut p, "vid", 3100.0);
        assert_eq!(seek_ms(&fx, "vid"), vec![5000], "{fx:?}");
        // A slide timeline seek happens while the video is still in its cut.
        p.handle(&Input::PlayerSeek { ms: 1000 });
        // A fresh report inside the cut must seek again: the seek cleared the
        // record.
        let fx = media_time(&mut p, "vid", 3120.0);
        assert_eq!(seek_ms(&fx, "vid"), vec![5000], "{fx:?}");
    }

    /// A trimmed clip with cuts whose trim start is 0: fresh play still emits the
    /// trim-start seek like a plain trimmed clip does.
    #[test]
    fn huntm109_d_trimmed_cut_clip_with_zero_trim_start_emits_start_seek() {
        let c = course(slide_with(
            video_kind(false, Some((0, 10_000)), &[(3000, 5000)], &[]),
            "vid",
            vec![],
        ));
        let mut p = started(&c);
        let fx = p.handle(&Input::VideoPlayPause {
            object: "vid".into(),
        });
        assert!(
            fx.contains(&Effect::Media {
                object: "vid".into(),
                op: MediaOp::Play
            }),
            "{fx:?}"
        );
        assert_eq!(
            seek_ms(&fx, "vid"),
            vec![0],
            "trimmed clip emits trim start: {fx:?}"
        );
    }

    /// A pausing cue before the trim start is outside the clip (validation warns
    /// it can never fire), but the runtime's cue scan starts from file time 0,
    /// so the first report inside the kept clip fires it and seeks the video back
    /// to the trimmed-out lead-in, playing content the author trimmed away.
    #[test]
    fn huntm109_d_pausing_cue_before_trim_start_fires_and_plays_trimmed_lead_in() {
        let cues = [("early", 500, true)];
        let c = course(slide_with(
            video_kind(true, Some((1000, 5000)), &[(3000, 4000)], &cues),
            "vid",
            cue_triggers("vid", &["early"]),
        ));
        let mut p = started(&c);
        let fx = media_time(&mut p, "vid", 1100.0);
        assert!(
            cue_ids(&fx).is_empty(),
            "a cue before trim start must not fire: {fx:?}"
        );
        assert_eq!(seek_ms(&fx, "vid"), Vec::<u64>::new(), "{fx:?}");
        assert_eq!(
            p.media_state("vid"),
            Some(crate::MediaPlaybackState::Playing)
        );
    }

    /// A cue at the very end of an uncut trimmed video: the host reports
    /// up to 4500 and then ends without a position at 5000, so the end
    /// fires the cues in the last 1000 ms before `media_ends`.
    #[test]
    fn m109_b5_media_ended_fires_cues_in_last_window_of_uncut_clip() {
        let cues = [("near", 4800, false), ("at_end", 5000, false)];
        let c = course(slide_with(
            video_kind(true, Some((0, 5000)), &[], &cues),
            "vid",
            cue_triggers("vid", &["near", "at_end"]),
        ));
        let mut p = started(&c);
        media_time(&mut p, "vid", 4500.0);
        let fx = media_ended(&mut p, "vid");
        assert_eq!(cue_ids(&fx), vec!["near", "at_end"], "{fx:?}");
        assert_eq!(var(&p, "hits"), 2.0);
        assert_eq!(var(&p, "ended"), 1.0);
    }

    /// Without a known effective end the window is still 1000 ms past
    /// the last report: a cue 1100 ms past it does not fire.
    #[test]
    fn m109_b5_media_ended_window_is_1000ms_without_known_end() {
        let cues = [("in", 2900, false), ("out", 3100, false)];
        let c = course(slide_with(
            video_kind(true, None, &[], &cues),
            "vid",
            cue_triggers("vid", &["in", "out"]),
        ));
        let mut p = started(&c);
        media_time(&mut p, "vid", 2000.0);
        let fx = media_ended(&mut p, "vid");
        assert_eq!(cue_ids(&fx), vec!["in"], "{fx:?}");
        assert_eq!(var(&p, "hits"), 1.0);
    }

    /// A missing file: the host reports the end for a clip that never
    /// reported a position and never started late, so no cue fires even
    /// one inside the first second.
    #[test]
    fn m109_b5_media_ended_without_report_or_late_start_fires_no_cues() {
        let cues = [("early", 500, false), ("also", 900, false)];
        let c = course(slide_with(
            video_kind(true, Some((0, 5000)), &[], &cues),
            "vid",
            cue_triggers("vid", &["early", "also"]),
        ));
        let mut p = started(&c);
        let fx = media_ended(&mut p, "vid");
        assert!(cue_ids(&fx).is_empty(), "{fx:?}");
        assert_eq!(var(&p, "hits"), 0.0);
        assert_eq!(var(&p, "ended"), 1.0);
    }

    /// A late start before the effective end: the end fires only the
    /// cues after the file position the runtime started the clip at,
    /// within 1000 ms of it. Cues behind that position never played.
    #[test]
    fn m109_b5_media_ended_after_late_start_fires_only_after_start_window() {
        let cues = [
            ("a", 1500, false),
            ("b", 2600, false),
            ("e", 4100, false),
            ("f", 5200, false),
            ("g", 5600, false),
        ];
        let mut slides = slide_with(
            video_kind(true, Some((1000, 9000)), &[(3000, 4000)], &cues),
            "vid",
            cue_triggers("vid", &["a", "b", "e", "f", "g"]),
        );
        slides[0]["objects"][0]["timing"] = json!({ "start_ms": 2000 });
        let c = course(slides);
        let mut p = started(&c);
        let fx = p.handle(&Input::Tick { ms: 4500 });
        assert_eq!(
            seek_ms(&fx, "vid"),
            vec![4500],
            "late start lands at file 4500: {fx:?}"
        );
        let fx = media_ended(&mut p, "vid");
        assert_eq!(cue_ids(&fx), vec!["f"], "{fx:?}");
        assert_eq!(var(&p, "hits"), 1.0);
        assert_eq!(var(&p, "ended"), 1.0);
    }

    /// A late start at the effective end: every cue an ordinary late
    /// report would have fired fires, including those behind the start
    /// position, before the end.
    #[test]
    fn m109_b5_media_ended_after_late_start_at_end_fires_every_kept_cue() {
        let cues = [
            ("a", 1500, false),
            ("b", 3000, false),
            ("c", 4000, false),
            ("d", 5000, false),
        ];
        let mut slides = slide_with(
            video_kind(true, Some((1000, 5000)), &[(2000, 3000)], &cues),
            "vid",
            cue_triggers("vid", &["a", "b", "c", "d"]),
        );
        slides[0]["objects"][0]["timing"] = json!({ "start_ms": 5000 });
        let c = course(slides);
        let mut p = started(&c);
        let fx = p.handle(&Input::Tick { ms: 10_000 });
        assert_eq!(seek_ms(&fx, "vid"), vec![5000], "{fx:?}");
        let fx = media_ended(&mut p, "vid");
        assert_eq!(cue_ids(&fx), vec!["a", "b", "c", "d"], "{fx:?}");
        assert_eq!(var(&p, "hits"), 4.0);
        assert_eq!(var(&p, "ended"), 1.0);
    }

    /// A learner seek marks the cues it passes as already fired, so the
    /// end after it never fires them; a cue after the seek position in
    /// the final window still fires.
    #[test]
    fn m109_b5_learner_seek_skipped_cues_do_not_fire_on_media_ended() {
        let cues = [("a", 1500, false), ("b", 2500, false), ("c", 3000, false)];
        let c = course(slide_with(
            video_kind(true, Some((0, 6000)), &[], &cues),
            "vid",
            cue_triggers("vid", &["a", "b", "c"]),
        ));
        let mut p = started(&c);
        media_time(&mut p, "vid", 1000.0);
        p.handle(&Input::VideoSeek {
            object: "vid".into(),
            ms: 2600,
            duration_ms: Some(6000),
        });
        let fx = media_ended(&mut p, "vid");
        assert_eq!(cue_ids(&fx), vec!["c"], "{fx:?}");
        assert_eq!(var(&p, "hits"), 1.0);
    }

    /// A pausing cue in the final window fires, later cues in the same
    /// stretch do not, and the clip still ends without emitting a stale
    /// `MediaSeek` / `Pause` or leaving stale `cue_layers`.
    #[test]
    fn m109_b5_pausing_cue_in_final_window_fires_and_clip_still_ends() {
        let cues = [("a", 4800, true), ("b", 4900, false), ("c", 5000, false)];
        let mut triggers = cue_triggers("vid", &["a", "b", "c"]);
        triggers.push(json!({
            "when": { "event": "cue_reached", "object": "vid", "cue": "a" },
            "action": { "action": "show_layer", "layer": "cue_layer" }
        }));
        let mut slides = slide_with(
            video_kind(true, Some((0, 5000)), &[], &cues),
            "vid",
            triggers,
        );
        slides[0]["layers"] = json!([{
            "id": "cue_layer",
            "name": "Cue Layer",
            "duration_ms": 5000,
            "objects": []
        }]);
        let c = course(slides);
        let mut p = started(&c);
        media_time(&mut p, "vid", 4500.0);
        let fx = media_ended(&mut p, "vid");
        assert_eq!(cue_ids(&fx), vec!["a"], "{fx:?}");
        assert!(
            seek_ms(&fx, "vid").is_empty(),
            "ending clip must not emit stale MediaSeek for final pausing cue: {fx:?}"
        );
        assert!(
            !fx.contains(&Effect::Media {
                object: "vid".into(),
                op: MediaOp::Pause
            }),
            "ending clip must not emit Media::Pause for final pausing cue: {fx:?}"
        );
        assert_eq!(var(&p, "hits"), 1.0);
        assert_eq!(var(&p, "ended"), 1.0);
        assert_eq!(p.media_state("vid"), None);
        assert!(
            p.state().visible_layers.contains(&"cue_layer".to_owned()),
            "pausing cue trigger must still open its layer"
        );
        assert!(
            p.state().cue_layers.is_empty(),
            "ended video must not leave stale cue_layers: {:?}",
            p.state().cue_layers
        );
    }

    /// An end kept while the clip is held behaves as before: it applies
    /// on the next play with no final-window cues.
    #[test]
    fn m109_b5_media_ended_kept_while_paused_fires_no_final_cues() {
        let cues = [("at_end", 5000, false)];
        let c = course(slide_with(
            video_kind(true, Some((0, 5000)), &[], &cues),
            "vid",
            cue_triggers("vid", &["at_end"]),
        ));
        let mut p = started(&c);
        media_time(&mut p, "vid", 4500.0);
        p.handle(&Input::VideoPlayPause {
            object: "vid".into(),
        });
        let fx = media_ended(&mut p, "vid");
        assert!(cue_ids(&fx).is_empty(), "{fx:?}");
        assert_eq!(var(&p, "ended"), 0.0);
        p.handle(&Input::VideoPlayPause {
            object: "vid".into(),
        });
        assert_eq!(var(&p, "hits"), 0.0);
        assert_eq!(var(&p, "ended"), 1.0);
    }

    /// A stop before the end drops the known position with the cue
    /// progress: a late end for the stopped clip fires nothing.
    #[test]
    fn m109_b5_stop_before_media_ended_fires_no_final_cues() {
        let cues = [("at_end", 5000, false)];
        let mut triggers = cue_triggers("vid", &["at_end"]);
        triggers.push(json!({
            "when": { "event": "click", "object": "vid" },
            "action": { "action": "stop_media", "object": "vid" }
        }));
        let c = course(slide_with(
            video_kind(true, Some((0, 5000)), &[], &cues),
            "vid",
            triggers,
        ));
        let mut p = started(&c);
        media_time(&mut p, "vid", 4500.0);
        p.handle(&Input::Click {
            object: "vid".into(),
        });
        let fx = media_ended(&mut p, "vid");
        assert!(cue_ids(&fx).is_empty(), "{fx:?}");
        assert_eq!(var(&p, "hits"), 0.0);
        assert_eq!(var(&p, "ended"), 0.0);
    }

    /// Leaving the slide stops the clip and drops its known position:
    /// a late end on the next slide fires nothing.
    #[test]
    fn m109_b5_leaving_slide_before_media_ended_fires_no_final_cues() {
        let cues = [("at_end", 5000, false)];
        let mut slides = slide_with(
            video_kind(true, Some((0, 5000)), &[], &cues),
            "vid",
            cue_triggers("vid", &["at_end"]),
        );
        if let Json::Array(ref mut slides) = slides {
            slides.push(json!({
                "id": "s2", "title": "S2", "duration_ms": 5000,
                "objects": [], "triggers": []
            }));
        }
        let c = course(slides);
        let mut p = started(&c);
        media_time(&mut p, "vid", 4500.0);
        p.handle(&Input::GoTo { slide: "s2".into() });
        let fx = media_ended(&mut p, "vid");
        assert!(cue_ids(&fx).is_empty(), "{fx:?}");
        assert_eq!(var(&p, "hits"), 0.0);
        assert_eq!(var(&p, "ended"), 0.0);
    }
}
