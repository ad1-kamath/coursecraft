//! M108 b12: a media end that arrives while a hold (the learner's pause, the
//! author's timeline, the video window, or the author's own `pause_media`)
//! keeps the object from playing is kept and takes effect when the hold
//! releases, instead of being dropped so the resume restarts the clip.

use coursecraft_course::{Course, Value};
use serde_json::json;

use crate::{Effect, Input, MediaOp, MediaPlaybackState, Player, decode_suspend, encode_suspend};

fn click(o: &str) -> Input {
    Input::Click { object: o.into() }
}

fn fx_has(fx: &[Effect], e: &Effect) -> bool {
    fx.iter().any(|x| x == e)
}

fn media_fx(object: &str, op: MediaOp) -> Effect {
    Effect::Media {
        object: object.into(),
        op,
    }
}

fn warned(fx: &[Effect]) -> bool {
    fx.iter().any(|e| matches!(e, Effect::Warning { .. }))
}

fn var(p: &Player<'_>, name: &str) -> i64 {
    match p.variable(name) {
        Some(Value::Number(n)) => *n as i64,
        other => panic!("{name} = {other:?}"),
    }
}

fn ended(object: &str) -> Input {
    Input::MediaEnded {
        object: object.into(),
    }
}

/// One slide with a video, a plain audio, a looping trimmed audio, buttons
/// for the media actions, a layer with its own autoplay audio, and a layer
/// that holds the base timeline. `media_ends` triggers count into `hits`:
/// vid +1, aud +10, loopaud +100 (never), aud_layer +1000, background +10000.
fn course(bg_loop: Option<bool>) -> Course {
    let mut root = json!({
        "schema_version": 1,
        "id": "m108-b12",
        "title": "Held ends",
        "variables": [{ "name": "hits", "value": 0 }],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [
            {
                "id": "s1",
                "title": "One",
                "duration_ms": 5000,
                "objects": [
                    { "id": "vid", "kind": { "type": "video", "src": "clip.mp4", "autoplay": false },
                      "frame": { "x": 0, "y": 0, "w": 320, "h": 180 } },
                    { "id": "vidwin", "kind": { "type": "video", "src": "win.mp4", "autoplay": false, "new_window": true },
                      "frame": { "x": 0, "y": 200, "w": 320, "h": 180 } },
                    { "id": "aud", "kind": { "type": "audio", "src": "a.mp3", "autoplay": false },
                      "frame": { "x": 340, "y": 0, "w": 48, "h": 48 } },
                    { "id": "loopaud", "kind": { "type": "audio", "src": "loop.mp3", "autoplay": false, "loop": true,
                      "trim": { "start_ms": 500 } },
                      "frame": { "x": 340, "y": 60, "w": 48, "h": 48 } },
                    { "id": "btn_play_vid", "kind": { "type": "button", "label": "Play vid" },
                      "frame": { "x": 0, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_play_aud", "kind": { "type": "button", "label": "Play aud" },
                      "frame": { "x": 110, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_pause_aud", "kind": { "type": "button", "label": "Pause aud" },
                      "frame": { "x": 220, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_play_loop", "kind": { "type": "button", "label": "Play loop" },
                      "frame": { "x": 330, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_stop_vid", "kind": { "type": "button", "label": "Stop vid" },
                      "frame": { "x": 440, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_layer", "kind": { "type": "button", "label": "Layer" },
                      "frame": { "x": 550, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_hold", "kind": { "type": "button", "label": "Hold" },
                      "frame": { "x": 660, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_unhold", "kind": { "type": "button", "label": "Unhold" },
                      "frame": { "x": 770, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_pause_bg", "kind": { "type": "button", "label": "Pause bg" },
                      "frame": { "x": 880, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_play_bg", "kind": { "type": "button", "label": "Play bg" },
                      "frame": { "x": 880, "y": 450, "w": 100, "h": 40 } },
                    { "id": "btn_restart", "kind": { "type": "button", "label": "Restart" },
                      "frame": { "x": 990, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_next", "kind": { "type": "button", "label": "Next" },
                      "frame": { "x": 990, "y": 450, "w": 100, "h": 40 } }
                ],
                "layers": [
                    { "id": "l1", "name": "Media layer", "duration_ms": 3000,
                      "objects": [
                          { "id": "aud_layer", "kind": { "type": "audio", "src": "layer.mp3", "autoplay": true },
                            "frame": { "x": 0, "y": 500, "w": 48, "h": 48 } }
                      ] },
                    { "id": "l_hold", "name": "Holder", "duration_ms": 3000,
                      "pause_base_timeline": true, "hide_other_layers": false,
                      "objects": [] }
                ],
                "triggers": [
                    { "when": { "event": "click", "object": "btn_play_vid" },
                      "action": { "action": "play_media", "object": "vid" } },
                    { "when": { "event": "click", "object": "btn_play_aud" },
                      "action": { "action": "play_media", "object": "aud" } },
                    { "when": { "event": "click", "object": "btn_pause_aud" },
                      "action": { "action": "pause_media", "object": "aud" } },
                    { "when": { "event": "click", "object": "btn_play_loop" },
                      "action": { "action": "play_media", "object": "loopaud" } },
                    { "when": { "event": "click", "object": "btn_stop_vid" },
                      "action": { "action": "stop_media", "object": "vid" } },
                    { "when": { "event": "click", "object": "btn_layer" },
                      "action": { "action": "show_layer", "layer": "l1" } },
                    { "when": { "event": "click", "object": "btn_hold" },
                      "action": { "action": "show_layer", "layer": "l_hold" } },
                    { "when": { "event": "click", "object": "btn_unhold" },
                      "action": { "action": "hide_layer", "layer": "l_hold" } },
                    { "when": { "event": "click", "object": "btn_pause_bg" },
                      "action": { "action": "pause_media", "object": "Course.BackgroundAudio" } },
                    { "when": { "event": "click", "object": "btn_play_bg" },
                      "action": { "action": "play_media", "object": "Course.BackgroundAudio" } },
                    { "when": { "event": "click", "object": "btn_restart" },
                      "action": { "action": "restart_course" } },
                    { "when": { "event": "click", "object": "btn_next" },
                      "action": { "action": "jump_to_slide", "target": { "id": "s2" } } },
                    { "when": { "event": "media_ends", "object": "vid" },
                      "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 } },
                    { "when": { "event": "media_ends", "object": "aud" },
                      "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 10 } },
                    { "when": { "event": "media_ends", "object": "loopaud" },
                      "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 100 } },
                    { "when": { "event": "media_ends", "object": "aud_layer" },
                      "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1000 } },
                    { "when": { "event": "media_ends", "object": "Course.BackgroundAudio" },
                      "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 10000 } }
                ]
            },
            { "id": "s2", "title": "Two", "duration_ms": 5000, "objects": [] }
        ] }]
    });
    if let Some(looping) = bg_loop {
        root["background_audio"] = json!({ "src": "bg.mp3", "volume": 0.5, "loop": looping });
    } else if let Some(triggers) = root["scenes"][0]["slides"][0]["triggers"].as_array_mut() {
        triggers.retain(|t| !t.to_string().contains("Course.BackgroundAudio"));
    }
    Course::from_json(&root.to_string()).expect("valid course")
}

fn started(c: &Course) -> Player<'_> {
    let mut p = Player::new(c).expect("player");
    p.handle(&Input::Start);
    p
}

#[test]
fn m108_b12_end_while_player_paused_fires_once_on_resume_without_play() {
    let c = course(None);
    let mut p = started(&c);
    p.handle(&click("btn_play_vid"));
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::Playing));

    let fx = p.handle(&Input::PlayerPause);
    assert!(fx_has(&fx, &media_fx("vid", MediaOp::Pause)));

    // The end arrives after the pause took effect: kept, not dropped, and
    // nothing fires while paused.
    let fx = p.handle(&ended("vid"));
    assert!(fx.is_empty(), "nothing fires while paused: {fx:?}");
    assert_eq!(var(&p, "hits"), 0);
    assert_eq!(
        p.media_state("vid"),
        Some(MediaPlaybackState::PausedByPlayer)
    );

    // A duplicate end while still paused does not double-fire later.
    assert!(p.handle(&ended("vid")).is_empty());

    let fx = p.handle(&Input::PlayerResume);
    assert!(
        !fx_has(&fx, &media_fx("vid", MediaOp::Play)),
        "resume must not replay a clip that already ended: {fx:?}"
    );
    assert_eq!(var(&p, "hits"), 1, "media_ends fires once on resume");
    assert_eq!(p.media_state("vid"), None);

    // The held end is spent: pausing and resuming again does nothing.
    assert!(p.handle(&Input::PlayerPause).is_empty());
    let fx = p.handle(&Input::PlayerResume);
    assert!(!fx_has(&fx, &media_fx("vid", MediaOp::Play)));
    assert_eq!(var(&p, "hits"), 1);

    // An intentional replay still plays.
    let fx = p.handle(&click("btn_play_vid"));
    assert!(fx_has(&fx, &media_fx("vid", MediaOp::Play)));
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::Playing));
}

#[test]
fn m108_b12_looping_audio_end_while_paused_starts_next_round_on_resume() {
    let c = course(None);
    let mut p = started(&c);
    p.handle(&click("btn_play_loop"));
    p.handle(&Input::PlayerPause);
    assert!(p.handle(&ended("loopaud")).is_empty());

    let fx = p.handle(&Input::PlayerResume);
    assert!(fx_has(&fx, &media_fx("loopaud", MediaOp::Play)), "{fx:?}");
    assert!(
        fx_has(
            &fx,
            &Effect::MediaSeek {
                object: "loopaud".into(),
                ms: 500
            }
        ),
        "the next round starts at the trim start: {fx:?}"
    );
    assert_eq!(p.media_state("loopaud"), Some(MediaPlaybackState::Playing));
    assert_eq!(var(&p, "hits"), 0, "a looping clip never fires media_ends");
}

#[test]
fn m108_b12_seeking_back_while_paused_cancels_the_kept_end() {
    let c = course(None);
    let mut p = started(&c);
    p.handle(&click("btn_play_vid"));
    p.handle(&Input::PlayerPause);
    assert!(p.handle(&ended("vid")).is_empty());

    // Seeking the (ended) element back inside the clip cancels the kept end:
    // the element is no longer at its end.
    let fx = p.handle(&Input::VideoSeek {
        object: "vid".into(),
        ms: 0,
        duration_ms: Some(4000),
    });
    assert!(
        fx_has(
            &fx,
            &Effect::MediaSeek {
                object: "vid".into(),
                ms: 0
            }
        ),
        "{fx:?}"
    );

    let fx = p.handle(&Input::PlayerResume);
    assert!(
        fx_has(&fx, &media_fx("vid", MediaOp::Play)),
        "resume plays the seeked-back clip: {fx:?}"
    );
    assert_eq!(var(&p, "hits"), 0);
    assert_eq!(p.media_state("vid"), Some(MediaPlaybackState::Playing));
}

#[test]
fn m108_b12_end_under_author_pause_applies_instead_of_the_next_play() {
    // The author's own Pause Media holds the clip; an end that raced it is
    // kept the same way. The next Play Media applies the end (firing
    // media_ends) instead of silently restarting the clip; a further Play
    // Media then plays it afresh.
    let c = course(None);
    let mut p = started(&c);
    p.handle(&click("btn_play_aud"));
    p.handle(&click("btn_pause_aud"));
    assert_eq!(p.media_state("aud"), Some(MediaPlaybackState::Paused));

    assert!(p.handle(&ended("aud")).is_empty());
    assert_eq!(var(&p, "hits"), 0);

    let fx = p.handle(&click("btn_play_aud"));
    assert!(
        !fx_has(&fx, &media_fx("aud", MediaOp::Play)),
        "the first Play applies the kept end, it does not restart: {fx:?}"
    );
    assert_eq!(var(&p, "hits"), 10);
    assert_eq!(p.media_state("aud"), None);

    let fx = p.handle(&click("btn_play_aud"));
    assert!(fx_has(&fx, &media_fx("aud", MediaOp::Play)));
    assert_eq!(p.media_state("aud"), Some(MediaPlaybackState::Playing));
}

#[test]
fn m108_b12_held_end_passes_from_player_pause_to_timeline_hold_to_resume() {
    let c = course(None);
    let mut p = started(&c);
    p.handle(&click("btn_play_vid"));
    p.handle(&Input::PlayerPause);
    assert!(p.handle(&ended("vid")).is_empty());

    // The author's holder layer takes over while the learner is paused.
    p.handle(&click("btn_hold"));
    let fx = p.handle(&Input::PlayerResume);
    assert!(
        !fx_has(&fx, &media_fx("vid", MediaOp::Play)),
        "the author hold still wins over the learner resume: {fx:?}"
    );
    assert_eq!(var(&p, "hits"), 0, "nothing fires while any hold remains");
    assert_eq!(
        p.media_state("vid"),
        Some(MediaPlaybackState::PausedByTimeline)
    );

    // Releasing the timeline hold applies the kept end.
    let fx = p.handle(&click("btn_unhold"));
    assert!(!fx_has(&fx, &media_fx("vid", MediaOp::Play)), "{fx:?}");
    assert_eq!(var(&p, "hits"), 1);
    assert_eq!(p.media_state("vid"), None);
}

#[test]
fn m108_b12_layer_media_end_while_paused_applies_on_resume() {
    let c = course(None);
    let mut p = started(&c);
    p.handle(&click("btn_layer"));
    assert_eq!(
        p.media_state("aud_layer"),
        Some(MediaPlaybackState::Playing)
    );
    p.handle(&Input::PlayerPause);
    assert_eq!(
        p.media_state("aud_layer"),
        Some(MediaPlaybackState::PausedByPlayer)
    );
    assert!(p.handle(&ended("aud_layer")).is_empty());

    let fx = p.handle(&Input::PlayerResume);
    assert!(
        !fx_has(&fx, &media_fx("aud_layer", MediaOp::Play)),
        "{fx:?}"
    );
    assert_eq!(var(&p, "hits"), 1000);
    assert_eq!(p.media_state("aud_layer"), None);
}

#[test]
fn m108_b12_stop_slide_change_and_restart_drop_the_kept_end() {
    let c = course(None);

    // Stop while paused.
    let mut p = started(&c);
    p.handle(&click("btn_play_vid"));
    p.handle(&Input::PlayerPause);
    assert!(p.handle(&ended("vid")).is_empty());
    let fx = p.handle(&click("btn_stop_vid"));
    assert!(fx_has(&fx, &media_fx("vid", MediaOp::Stop)), "{fx:?}");
    let fx = p.handle(&Input::PlayerResume);
    assert!(!fx_has(&fx, &media_fx("vid", MediaOp::Play)));
    assert_eq!(var(&p, "hits"), 0);

    // Slide change while paused.
    let mut p = started(&c);
    p.handle(&click("btn_play_vid"));
    p.handle(&Input::PlayerPause);
    assert!(p.handle(&ended("vid")).is_empty());
    p.handle(&click("btn_next"));
    let fx = p.handle(&Input::PlayerResume);
    assert!(!fx_has(&fx, &media_fx("vid", MediaOp::Play)), "{fx:?}");
    assert_eq!(var(&p, "hits"), 0);

    // Restart while paused.
    let mut p = started(&c);
    p.handle(&click("btn_play_vid"));
    p.handle(&Input::PlayerPause);
    assert!(p.handle(&ended("vid")).is_empty());
    p.handle(&click("btn_restart"));
    assert_eq!(p.media_state("vid"), None);
    let fx = p.handle(&Input::PlayerResume);
    assert!(!fx_has(&fx, &media_fx("vid", MediaOp::Play)), "{fx:?}");
    assert_eq!(var(&p, "hits"), 0);
}

#[test]
fn m108_b12_video_window_close_applies_a_held_end_without_play() {
    let c = course(None);
    let mut p = started(&c);
    p.handle(&click("btn_play_aud"));
    // Opening the modal video window pauses the slide audio.
    let fx = p.handle(&click("vidwin"));
    assert_eq!(p.video_window_object(), Some("vidwin"));
    assert!(fx_has(&fx, &media_fx("aud", MediaOp::Pause)), "{fx:?}");
    assert_eq!(
        p.media_state("aud"),
        Some(MediaPlaybackState::PausedByVideoWindow)
    );

    assert!(p.handle(&ended("aud")).is_empty());
    let fx = p.handle(&Input::CloseVideoWindow);
    assert!(
        !fx_has(&fx, &media_fx("aud", MediaOp::Play)),
        "closing the window must not replay a clip that already ended: {fx:?}"
    );
    assert_eq!(var(&p, "hits"), 10);
    assert_eq!(p.media_state("aud"), None);
}

#[test]
fn m108_b12_background_audio_keeps_playing_under_player_pause() {
    // The learner's pause does not pause the background track, so its end
    // applies at once, pause or not.
    let c = course(Some(false));
    let mut p = started(&c);
    assert!(p.is_media_playing("Course.BackgroundAudio"));
    p.handle(&Input::PlayerPause);
    let fx = p.handle(&ended("Course.BackgroundAudio"));
    assert!(!warned(&fx), "{fx:?}");
    assert_eq!(var(&p, "hits"), 10000);
    assert!(!p.is_media_playing("Course.BackgroundAudio"));
}

#[test]
fn m108_b12_background_end_held_by_author_pause_applies_on_next_play() {
    // Looping: the next play starts the next round (and fires media_ends).
    let c = course(Some(true));
    let mut p = started(&c);
    p.handle(&Input::Tick { ms: 100 });
    p.handle(&click("btn_pause_bg"));
    assert!(!p.is_media_playing("Course.BackgroundAudio"));
    assert!(p.handle(&ended("Course.BackgroundAudio")).is_empty());
    assert_eq!(var(&p, "hits"), 0);

    let fx = p.handle(&click("btn_play_bg"));
    assert!(
        fx_has(&fx, &media_fx("Course.BackgroundAudio", MediaOp::Play)),
        "looping background starts its next round: {fx:?}"
    );
    assert_eq!(var(&p, "hits"), 10000);
    assert!(p.is_media_playing("Course.BackgroundAudio"));

    // Non-looping: the next play applies the end instead of restarting.
    let c = course(Some(false));
    let mut p = started(&c);
    p.handle(&Input::Tick { ms: 100 });
    p.handle(&click("btn_pause_bg"));
    assert!(p.handle(&ended("Course.BackgroundAudio")).is_empty());
    let fx = p.handle(&click("btn_play_bg"));
    assert!(
        !fx_has(&fx, &media_fx("Course.BackgroundAudio", MediaOp::Play)),
        "{fx:?}"
    );
    assert_eq!(var(&p, "hits"), 10000);
    assert!(!p.is_media_playing("Course.BackgroundAudio"));
}

#[test]
fn m108_b12_stale_end_for_a_never_played_object_still_warns() {
    let c = course(None);
    let mut p = started(&c);
    let fx = p.handle(&ended("vid"));
    assert!(warned(&fx), "a stale end is still reported: {fx:?}");

    // And it holds nothing back: a later play, pause and resume behave.
    p.handle(&click("btn_play_vid"));
    p.handle(&Input::PlayerPause);
    let fx = p.handle(&Input::PlayerResume);
    assert!(fx_has(&fx, &media_fx("vid", MediaOp::Play)));
    assert_eq!(var(&p, "hits"), 0);
}

#[test]
fn m108_b12_suspend_keeps_its_format_with_a_kept_end_pending() {
    let c = course(None);
    let mut p = started(&c);
    p.handle(&click("btn_play_vid"));
    p.handle(&Input::PlayerPause);
    assert!(p.handle(&ended("vid")).is_empty());

    // The kept end is runtime-only: the saved form is unchanged and an
    // older (cc1) save still resumes.
    let saved = encode_suspend(&c, p.state());
    assert!(saved.starts_with("cc2:"), "{saved}");
    let state = decode_suspend(&c, &saved).expect("decode");
    let mut q = Player::resume(&c, state).expect("resume");
    assert_eq!(q.media_state("vid"), None);
    let fx = q.handle(&Input::PlayerResume);
    assert!(!fx_has(&fx, &media_fx("vid", MediaOp::Play)), "{fx:?}");
}

/// Course builder for re-entrant `media_ends` tests: slide `s1` has two base
/// media objects (`a_vid`, `b_vid`), a video window (`vidwin`), two holding
/// layers (`l_hold`, `l_hold2`), and buttons to play both, hold/unhold, jump
/// to `s2`, open lightbox `s2`, or exit; slides `s2` and `s3` are targets.
fn reentrant_course(
    trigger_object: &str,
    trigger_action: serde_json::Value,
    bg_loop: Option<bool>,
) -> Course {
    let mut root = json!({
        "schema_version": 1,
        "id": "m108-b12-reentrant",
        "title": "Reentrant held ends",
        "variables": [{ "name": "hits", "value": 0 }],
        "scenes": [{ "id": "sc", "title": "Scene", "slides": [
            {
                "id": "s1",
                "title": "One",
                "duration_ms": 5000,
                "objects": [
                    { "id": "a_vid", "kind": { "type": "video", "src": "a.mp4", "autoplay": false },
                      "frame": { "x": 0, "y": 0, "w": 320, "h": 180 } },
                    { "id": "b_vid", "kind": { "type": "video", "src": "b.mp4", "autoplay": false },
                      "frame": { "x": 340, "y": 0, "w": 320, "h": 180 } },
                    { "id": "vidwin", "kind": { "type": "video", "src": "win.mp4", "autoplay": false, "new_window": true },
                      "frame": { "x": 0, "y": 200, "w": 320, "h": 180 } },
                    { "id": "btn_play_both", "kind": { "type": "button", "label": "Play both" },
                      "frame": { "x": 0, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_hold", "kind": { "type": "button", "label": "Hold" },
                      "frame": { "x": 110, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_unhold", "kind": { "type": "button", "label": "Unhold" },
                      "frame": { "x": 220, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_next", "kind": { "type": "button", "label": "Next" },
                      "frame": { "x": 330, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_lightbox", "kind": { "type": "button", "label": "Lightbox" },
                      "frame": { "x": 440, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_pause_bg", "kind": { "type": "button", "label": "Pause bg" },
                      "frame": { "x": 550, "y": 400, "w": 100, "h": 40 } },
                    { "id": "btn_exit", "kind": { "type": "button", "label": "Exit" },
                      "frame": { "x": 660, "y": 400, "w": 100, "h": 40 } }
                ],
                "layers": [
                    { "id": "l_hold", "name": "Holder 1", "duration_ms": 3000,
                      "pause_base_timeline": true, "hide_other_layers": false,
                      "objects": [] },
                    { "id": "l_hold2", "name": "Holder 2", "duration_ms": 3000,
                      "pause_base_timeline": true, "hide_other_layers": false,
                      "objects": [] }
                ],
                "triggers": [
                    { "when": { "event": "click", "object": "btn_play_both" },
                      "action": { "action": "play_media", "object": "a_vid" } },
                    { "when": { "event": "click", "object": "btn_play_both" },
                      "action": { "action": "play_media", "object": "b_vid" } },
                    { "when": { "event": "click", "object": "btn_hold" },
                      "action": { "action": "show_layer", "layer": "l_hold" } },
                    { "when": { "event": "click", "object": "btn_unhold" },
                      "action": { "action": "hide_layer", "layer": "l_hold" } },
                    { "when": { "event": "click", "object": "btn_next" },
                      "action": { "action": "jump_to_slide", "target": { "id": "s2" } } },
                    { "when": { "event": "click", "object": "btn_lightbox" },
                      "action": { "action": "lightbox_slide", "slide": "s2" } },
                    { "when": { "event": "timeline_reaches", "ms": 200 },
                      "action": { "action": "lightbox_slide", "slide": "s2" } },
                    { "when": { "event": "click", "object": "btn_pause_bg" },
                      "action": { "action": "pause_media", "object": "Course.BackgroundAudio" } },
                    { "when": { "event": "click", "object": "btn_exit" },
                      "action": { "action": "exit_course" } },
                    { "when": { "event": "media_ends", "object": "a_vid" },
                      "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 } },
                    { "when": { "event": "media_ends", "object": trigger_object },
                      "action": trigger_action }
                ]
            },
            { "id": "s2", "title": "Two", "duration_ms": 5000, "objects": [] },
            { "id": "s3", "title": "Three", "duration_ms": 5000, "objects": [] }
        ] }]
    });
    if let Some(looping) = bg_loop {
        root["background_audio"] = json!({ "src": "bg.mp3", "volume": 0.5, "loop": looping });
    } else if let Some(triggers) = root["scenes"][0]["slides"][0]["triggers"].as_array_mut() {
        triggers.retain(|t| !t.to_string().contains("Course.BackgroundAudio"));
    }
    Course::from_json(&root.to_string()).expect("valid course")
}

#[test]
fn m108_b12_player_resume_aborts_when_held_end_exits_or_jumps() {
    // Exit: b_vid must never play after Effect::Exit.
    let c = reentrant_course("a_vid", json!({ "action": "exit_course" }), None);
    let mut p = started(&c);
    p.handle(&click("btn_play_both"));
    p.handle(&Input::PlayerPause);
    assert!(p.handle(&ended("a_vid")).is_empty());

    let fx = p.handle(&Input::PlayerResume);
    assert!(fx_has(&fx, &Effect::Exit), "{fx:?}");
    assert!(
        !fx_has(&fx, &media_fx("b_vid", MediaOp::Play)),
        "b_vid must not play after Exit: {fx:?}"
    );

    // Jump: b_vid must not play after jumping away from s1.
    let c = reentrant_course(
        "a_vid",
        json!({ "action": "jump_to_slide", "target": { "id": "s2" } }),
        None,
    );
    let mut p = started(&c);
    p.handle(&click("btn_play_both"));
    p.handle(&Input::PlayerPause);
    assert!(p.handle(&ended("a_vid")).is_empty());

    let fx = p.handle(&Input::PlayerResume);
    assert!(
        fx_has(&fx, &Effect::SlideEntered { slide: "s2".into() }),
        "{fx:?}"
    );
    assert!(
        !fx_has(&fx, &media_fx("b_vid", MediaOp::Play)),
        "b_vid must not play after jumping to s2: {fx:?}"
    );
}

#[test]
fn m108_b12_timeline_unhold_aborts_when_held_end_pauses_timeline_or_exits() {
    // Showing a second pause_base_timeline layer on a_vid's held end keeps
    // b_vid paused by timeline instead of playing it over l_hold2.
    let c = reentrant_course(
        "a_vid",
        json!({ "action": "show_layer", "layer": "l_hold2" }),
        None,
    );
    let mut p = started(&c);
    p.handle(&click("btn_play_both"));
    p.handle(&click("btn_hold"));
    assert!(p.handle(&ended("a_vid")).is_empty());

    let fx = p.handle(&click("btn_unhold"));
    assert!(
        !fx_has(&fx, &media_fx("b_vid", MediaOp::Play)),
        "b_vid must not play over the newly shown l_hold2: {fx:?}"
    );
    assert_eq!(
        p.media_state("b_vid"),
        Some(MediaPlaybackState::PausedByTimeline)
    );

    // Exiting on a_vid's held end must not emit Media { b_vid, Play }.
    let c = reentrant_course("a_vid", json!({ "action": "exit_course" }), None);
    let mut p = started(&c);
    p.handle(&click("btn_play_both"));
    p.handle(&click("btn_hold"));
    assert!(p.handle(&ended("a_vid")).is_empty());

    let fx = p.handle(&click("btn_unhold"));
    assert!(fx_has(&fx, &Effect::Exit), "{fx:?}");
    assert!(
        !fx_has(&fx, &media_fx("b_vid", MediaOp::Play)),
        "b_vid must not play after Exit: {fx:?}"
    );
}

#[test]
fn m108_b12_video_window_close_orders_closed_effect_and_stops_on_exit_jump_or_hold() {
    // Exit: VideoWindowClosed precedes Exit, and neither b_vid nor background plays.
    let c = reentrant_course("a_vid", json!({ "action": "exit_course" }), Some(true));
    let mut p = started(&c);
    p.handle(&Input::Tick { ms: 50 });
    p.handle(&click("btn_play_both"));
    p.handle(&click("vidwin"));
    assert!(p.handle(&ended("a_vid")).is_empty());

    let fx = p.handle(&Input::CloseVideoWindow);
    let closed_idx = fx
        .iter()
        .position(|e| {
            *e == Effect::VideoWindowClosed {
                object: "vidwin".into(),
            }
        })
        .expect("VideoWindowClosed emitted");
    let exit_idx = fx
        .iter()
        .position(|e| *e == Effect::Exit)
        .expect("Exit emitted");
    assert!(
        closed_idx < exit_idx,
        "VideoWindowClosed must precede Exit: {fx:?}"
    );
    assert!(
        !fx_has(&fx, &media_fx("b_vid", MediaOp::Play)),
        "b_vid must not play after Exit: {fx:?}"
    );
    assert!(
        !fx_has(&fx, &media_fx("Course.BackgroundAudio", MediaOp::Play)),
        "background audio must not resume after Exit: {fx:?}"
    );

    // Jump: VideoWindowClosed precedes SlideEntered("s2"), and b_vid does not play.
    let c = reentrant_course(
        "a_vid",
        json!({ "action": "jump_to_slide", "target": { "id": "s2" } }),
        None,
    );
    let mut p = started(&c);
    p.handle(&click("btn_play_both"));
    p.handle(&click("vidwin"));
    assert!(p.handle(&ended("a_vid")).is_empty());

    let fx = p.handle(&Input::CloseVideoWindow);
    let closed_idx = fx
        .iter()
        .position(|e| {
            *e == Effect::VideoWindowClosed {
                object: "vidwin".into(),
            }
        })
        .expect("VideoWindowClosed emitted");
    let entered_idx = fx
        .iter()
        .position(|e| *e == Effect::SlideEntered { slide: "s2".into() })
        .expect("SlideEntered emitted");
    assert!(
        closed_idx < entered_idx,
        "VideoWindowClosed must precede SlideEntered: {fx:?}"
    );
    assert!(
        !fx_has(&fx, &media_fx("b_vid", MediaOp::Play)),
        "b_vid must not play after jump: {fx:?}"
    );

    // Show pause_base_timeline layer: b_vid transitions to PausedByTimeline without Play.
    let c = reentrant_course(
        "a_vid",
        json!({ "action": "show_layer", "layer": "l_hold2" }),
        None,
    );
    let mut p = started(&c);
    p.handle(&click("btn_play_both"));
    p.handle(&click("vidwin"));
    assert!(p.handle(&ended("a_vid")).is_empty());

    let fx = p.handle(&Input::CloseVideoWindow);
    assert!(
        !fx_has(&fx, &media_fx("b_vid", MediaOp::Play)),
        "b_vid must not play over l_hold2: {fx:?}"
    );
    assert_eq!(
        p.media_state("b_vid"),
        Some(MediaPlaybackState::PausedByTimeline)
    );
}

#[test]
fn m108_b12_background_held_end_on_slide_change_and_lightbox_respects_exit_and_jump() {
    // Exit triggered by held background end when navigating Next to s2.
    let c = reentrant_course(
        "Course.BackgroundAudio",
        json!({ "action": "exit_course" }),
        Some(false),
    );
    let mut p = started(&c);
    p.handle(&Input::Tick { ms: 50 });
    p.handle(&click("vidwin"));
    assert!(p.handle(&ended("Course.BackgroundAudio")).is_empty());

    let fx = p.handle(&Input::Next);
    assert!(fx_has(&fx, &Effect::Exit), "{fx:?}");
    assert!(
        !fx.iter().any(|e| matches!(e, Effect::SlideEntered { .. })),
        "no SlideEntered may follow Exit: {fx:?}"
    );
    assert!(!p.state().background.ended_while_held);

    // Jump to s3 triggered by held background end when navigating Next to s2.
    let c = reentrant_course(
        "Course.BackgroundAudio",
        json!({ "action": "jump_to_slide", "target": { "id": "s3" } }),
        Some(false),
    );
    let mut p = started(&c);
    p.handle(&Input::Tick { ms: 50 });
    p.handle(&click("vidwin"));
    assert!(p.handle(&ended("Course.BackgroundAudio")).is_empty());

    let fx = p.handle(&Input::Next);
    assert!(
        fx_has(&fx, &Effect::SlideEntered { slide: "s3".into() }),
        "{fx:?}"
    );
    assert!(
        !fx_has(&fx, &Effect::SlideEntered { slide: "s2".into() }),
        "destination s2 must not clobber jump to s3: {fx:?}"
    );
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s3"));

    // Same guards when a trigger opens a lightbox while the video window is open.
    let c = reentrant_course(
        "Course.BackgroundAudio",
        json!({ "action": "exit_course" }),
        Some(false),
    );
    let mut p = started(&c);
    p.handle(&Input::Tick { ms: 50 });
    p.handle(&click("vidwin"));
    assert!(p.handle(&ended("Course.BackgroundAudio")).is_empty());

    let fx = p.handle(&Input::Tick { ms: 200 });
    assert!(fx_has(&fx, &Effect::Exit), "{fx:?}");
    assert!(
        !fx.iter()
            .any(|e| matches!(e, Effect::LightboxOpened { .. })),
        "no LightboxOpened may follow Exit: {fx:?}"
    );

    let c = reentrant_course(
        "Course.BackgroundAudio",
        json!({ "action": "jump_to_slide", "target": { "id": "s3" } }),
        Some(false),
    );
    let mut p = started(&c);
    p.handle(&Input::Tick { ms: 50 });
    p.handle(&click("vidwin"));
    assert!(p.handle(&ended("Course.BackgroundAudio")).is_empty());

    let fx = p.handle(&Input::Tick { ms: 200 });
    assert!(
        fx_has(&fx, &Effect::SlideEntered { slide: "s3".into() }),
        "{fx:?}"
    );
    assert!(
        !fx.iter()
            .any(|e| matches!(e, Effect::LightboxOpened { .. })),
        "lightbox must not open after jump to s3: {fx:?}"
    );
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s3"));

    // ExitCourse clears ended_while_held and stops background audio.
    let c = reentrant_course(
        "a_vid",
        json!({ "action": "set_variable", "variable": "hits", "op": "add", "value": 0 }),
        Some(false),
    );
    let mut p = started(&c);
    p.handle(&Input::Tick { ms: 50 });
    p.handle(&click("btn_pause_bg"));
    assert!(p.handle(&ended("Course.BackgroundAudio")).is_empty());
    assert!(p.state().background.ended_while_held);

    let fx = p.handle(&click("btn_exit"));
    assert!(
        fx_has(&fx, &media_fx("Course.BackgroundAudio", MediaOp::Stop)),
        "ExitCourse must stop held background audio: {fx:?}"
    );
    assert!(fx_has(&fx, &Effect::Exit), "{fx:?}");
    assert!(!p.state().background.ended_while_held);
}

#[test]
fn m108_b12_lightbox_paused_base_media_end_fires_on_close_without_play() {
    // A base-slide video paused by opening a lightbox keeps a racing end
    // without warning and applies it on CloseLightbox instead of restarting.
    let c = reentrant_course(
        "b_vid",
        json!({ "action": "set_variable", "variable": "hits", "op": "add", "value": 10 }),
        None,
    );
    let mut p = started(&c);
    p.handle(&click("btn_play_both"));
    let fx = p.handle(&click("btn_lightbox"));
    assert!(
        fx_has(&fx, &Effect::LightboxOpened { slide: "s2".into() }),
        "{fx:?}"
    );
    assert!(fx_has(&fx, &media_fx("a_vid", MediaOp::Pause)), "{fx:?}");

    let fx = p.handle(&ended("a_vid"));
    assert!(
        !warned(&fx) && fx.is_empty(),
        "racing end for lightbox-paused base media must not warn or fire early: {fx:?}"
    );
    assert_eq!(var(&p, "hits"), 0);

    let fx = p.handle(&Input::CloseLightbox);
    assert!(
        !fx_has(&fx, &media_fx("a_vid", MediaOp::Play)),
        "closing lightbox must not restart an ended base clip: {fx:?}"
    );
    assert!(
        fx_has(&fx, &media_fx("b_vid", MediaOp::Play)),
        "unended base clip still resumes: {fx:?}"
    );
    assert_eq!(var(&p, "hits"), 1);
    assert_eq!(p.media_state("a_vid"), None);
    assert_eq!(p.media_state("b_vid"), Some(MediaPlaybackState::Playing));

    // When a lightbox-paused base clip's held end calls exit_course on close,
    // subsequent base clips must not play after Exit.
    let c = reentrant_course("a_vid", json!({ "action": "exit_course" }), None);
    let mut p = started(&c);
    p.handle(&click("btn_play_both"));
    p.handle(&click("btn_lightbox"));
    assert!(p.handle(&ended("a_vid")).is_empty());

    let fx = p.handle(&Input::CloseLightbox);
    assert!(fx_has(&fx, &Effect::Exit), "{fx:?}");
    assert!(
        !fx_has(&fx, &media_fx("b_vid", MediaOp::Play)),
        "b_vid must not play after Exit during CloseLightbox: {fx:?}"
    );
}
