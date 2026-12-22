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
