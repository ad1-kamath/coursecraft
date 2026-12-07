//! M78 step 1: runtime fixes from the Savant audit (scene of a drawn question,
//! marker close that jumps, one "question is on screen" check for every answer
//! input, hidden hotspot image).

use coursecraft_course::Course;
use serde_json::{Value as Json, json};

use crate::{Effect, Input, Player};

fn click(o: &str) -> Input {
    Input::Click { object: o.into() }
}

fn course_of(scenes: Json, extra: Json) -> Course {
    let mut course =
        json!({ "schema_version": 1, "id": "m78a", "title": "M78a", "scenes": scenes });
    if let (Some(map), Some(extra)) = (course.as_object_mut(), extra.as_object()) {
        for (k, v) in extra {
            map.insert(k.clone(), v.clone());
        }
    }
    Course::from_json(&course.to_string()).expect("valid course")
}

fn plain(id: &str) -> Json {
    json!({ "id": id, "title": id, "objects": [] })
}

fn quiz_slide(id: &str) -> Json {
    json!({ "id": id, "title": id, "objects": [],
        "question": { "kind": "multiple_choice", "prompt": "P", "points": 10, "attempts": 2,
            "choices": [{ "id": "a", "text": "A", "correct": true }, { "id": "b", "text": "B" }] } })
}

// ---------------------------------------------------------------- R1-1

#[test]
fn a_question_drawn_at_the_start_of_a_scene_belongs_to_that_scene() {
    let c = course_of(
        json!([
            { "id": "sc1", "title": "One", "slides": [plain("s1"), plain("s2")] },
            { "id": "sc2", "title": "Two", "slides": [
                { "id": "draw", "title": "Draw", "objects": [],
                  "draw": { "bank": "bank", "count": 2 } },
                plain("s3")] }
        ]),
        json!({ "banks": [{ "id": "bank", "title": "Bank",
            "slides": [quiz_slide("bq1"), quiz_slide("bq2"), quiz_slide("bq3")] }] }),
    );
    let mut p = Player::new(&c).expect("player");
    let ids: Vec<String> = p.play_order().iter().map(|s| s.id.clone()).collect();
    assert_eq!(ids.len(), 5, "{ids:?}");
    assert_eq!(p.play_scene_of(1), Some(0));
    assert_eq!(p.play_scene_of(2), Some(1), "first drawn question: {ids:?}");
    assert_eq!(p.play_scene_of(3), Some(1));
    assert_eq!(p.play_scene_of(4), Some(1));
    p.handle(&Input::Start);
    p.handle(&Input::GoTo {
        slide: ids.get(2).cloned().unwrap_or_default(),
    });
    assert_eq!(
        p.value("Scene.Number"),
        Some(crate::Value::Number(2.0)),
        "Scene.Number on the first drawn question"
    );
    assert_eq!(
        p.value("Scene.SlideNumber"),
        Some(crate::Value::Number(1.0))
    );
}

// ---------------------------------------------------------------- R1-2

fn marker_jump_course() -> Course {
    course_of(
        json!([{ "id": "sc", "title": "Sc", "slides": [
            { "id": "s1", "title": "One",
              "objects": [
                { "id": "m1", "name": "One", "kind": { "type": "marker", "title": "One" },
                  "frame": { "x": 10.0, "y": 10.0, "w": 32.0, "h": 32.0 } },
                { "id": "m2", "name": "Two", "kind": { "type": "marker", "title": "Two" },
                  "frame": { "x": 60.0, "y": 10.0, "w": 32.0, "h": 32.0 } },
                { "id": "btn", "kind": { "type": "button", "label": "Go" },
                  "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 40.0 } }],
              "triggers": [
                { "action": { "action": "jump_to_slide", "target": { "id": "s2" } },
                  "when": { "event": "marker_closed", "object": "m1" } },
                { "action": { "action": "set_variable", "variable": "hit", "value": true },
                  "when": { "event": "click", "object": "btn" } }] },
            { "id": "s2", "title": "s2",
              "objects": [{ "id": "btn", "kind": { "type": "button", "label": "Go" },
                "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 40.0 } }],
              "triggers": [{ "action": { "action": "set_variable", "variable": "hit", "value": true },
                "when": { "event": "click", "object": "btn" } }] }] }]),
        json!({ "variables": [{ "name": "hit", "value": false }] }),
    )
}

#[test]
fn closing_a_marker_that_jumps_ends_the_marker_toggle() {
    let c = marker_jump_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::MarkerToggled {
        object: "m1".into(),
    });
    assert_eq!(p.marker_open(), Some("m1"));
    let fx = p.handle(&Input::MarkerToggled {
        object: "m2".into(),
    });
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
    assert_eq!(p.marker_open(), None, "the new marker must not open");
    assert!(
        !fx.contains(&Effect::MarkerOpened {
            object: "m2".into()
        }),
        "{fx:?}"
    );
}

#[test]
fn closing_a_marker_that_jumps_ends_the_click() {
    let c = marker_jump_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::MarkerToggled {
        object: "m1".into(),
    });
    p.handle(&click("btn"));
    assert_eq!(p.current_slide().map(|s| s.id.as_str()), Some("s2"));
    assert_eq!(
        p.variable("hit"),
        Some(&crate::Value::Bool(false)),
        "the click must not reach the new slide's object"
    );
}

// ---------------------------------------------------------------- question on screen

const LATE_MS: u32 = 5000;

/// One slide whose question appears at `LATE_MS`. Every input in `inputs` must
/// change nothing before then and do something after.
fn assert_waits_for_timing(question: Json, extra: Json, inputs: &[Input]) {
    let mut question = question;
    if let Some(map) = question.as_object_mut() {
        map.insert("timing".into(), json!({ "start_ms": LATE_MS }));
    }
    let slide = json!({ "id": "s", "title": "S", "objects": extra, "question": question });
    let c = course_of(
        json!([{ "id": "sc", "title": "Sc", "slides": [slide] }]),
        json!({}),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let before = p.state().clone();
    for input in inputs {
        let fx = p.handle(input);
        assert!(
            !fx.iter().any(|e| !matches!(e, Effect::Warning { .. })),
            "{input:?} before the question appears: {fx:?}"
        );
        assert_eq!(p.state(), &before, "{input:?} changed state too early");
    }
    p.handle(&Input::Tick { ms: LATE_MS });
    let after_tick = p.state().clone();
    for input in inputs {
        p.handle(input);
    }
    assert_ne!(
        p.state(),
        &after_tick,
        "inputs work once the question shows"
    );
}

#[test]
fn answer_inputs_wait_for_the_question_timing() {
    assert_waits_for_timing(
        json!({ "kind": "fill_in", "prompt": "P", "points": 10, "attempts": 2,
            "choices": [], "accepted": ["Paris"] }),
        json!([]),
        &[Input::TextEntered {
            text: "Paris".into(),
        }],
    );
    assert_waits_for_timing(
        json!({ "kind": "likert", "prompt": "P", "points": 0, "attempts": 1,
            "choices": [{ "id": "a", "text": "A" }, { "id": "b", "text": "B" }] }),
        json!([]),
        &[Input::SelectChoice { choice: "a".into() }],
    );
    assert_waits_for_timing(
        json!({ "kind": "sequence", "prompt": "P", "points": 10, "attempts": 2,
            "choices": [{ "id": "a", "text": "a" }, { "id": "b", "text": "b" }, { "id": "c", "text": "c" }] }),
        json!([]),
        &[Input::SequenceMoved {
            choice: "a".into(),
            to: 0,
        }],
    );
    assert_waits_for_timing(
        json!({ "kind": "matching", "prompt": "P", "points": 10, "attempts": 2,
            "choices": [], "pairs": [
                { "id": "p1", "left": "Sun", "right": "Star" },
                { "id": "p2", "left": "Moon", "right": "Satellite" }] }),
        json!([]),
        &[Input::MatchSelected {
            left: "p1".into(),
            right: Some("p2".into()),
        }],
    );
}

fn hotspot_question() -> Json {
    json!({ "kind": "hotspot", "prompt": "P", "points": 10, "attempts": 2,
        "choices": [], "hotspot_image": "photo", "markers": 2,
        "regions": [{ "id": "r", "shape": "rect", "x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0, "correct": true }] })
}

fn photo(extra: Json) -> Json {
    let mut photo = json!({ "id": "photo", "kind": { "type": "image", "src": "x.png", "alt": "x" },
        "frame": { "x": 0.0, "y": 0.0, "w": 500.0, "h": 500.0 } });
    if let (Some(map), Some(extra)) = (photo.as_object_mut(), extra.as_object()) {
        for (k, v) in extra {
            map.insert(k.clone(), v.clone());
        }
    }
    photo
}

#[test]
fn hotspot_and_drag_inputs_wait_for_the_question_timing() {
    assert_waits_for_timing(
        hotspot_question(),
        json!([photo(json!({}))]),
        &[Input::HotspotClicked { x: 10.0, y: 10.0 }],
    );
    assert_waits_for_timing(
        json!({ "kind": "drag_drop", "prompt": "P", "points": 10, "attempts": 2,
            "choices": [], "drag_items": [{ "item": "card", "target": "box" }],
            "drop_targets": ["box"] }),
        json!([
            { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
              "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
            { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
              "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 } }
        ]),
        &[Input::DragDropped {
            item: "card".into(),
            target: Some("box".into()),
            x: 210.0,
            y: 10.0,
        }],
    );
}

#[test]
fn a_hidden_hotspot_image_ignores_clicks() {
    let slide = json!({ "id": "s", "title": "S",
        "objects": [photo(json!({ "initial_state": "hidden" }))],
        "question": hotspot_question() });
    let c = course_of(
        json!([{ "id": "sc", "title": "Sc", "slides": [slide] }]),
        json!({}),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::HotspotClicked { x: 10.0, y: 10.0 });
    assert!(
        !fx.iter().any(|e| matches!(e, Effect::HotspotMarked { .. })),
        "{fx:?}"
    );
    assert!(p.state().hotspot_markers.is_empty());
}

// ---------------------------------------------------------------- media start positions

use crate::MediaOp;

fn audio(autoplay: bool, start_ms: u32, trim: Json) -> Json {
    let mut kind = json!({ "type": "audio", "src": "a.mp3", "autoplay": autoplay });
    if let (Some(map), false) = (kind.as_object_mut(), trim.is_null()) {
        map.insert("trim".into(), trim);
    }
    json!({ "id": "aud", "kind": kind,
        "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 },
        "timing": { "start_ms": start_ms } })
}

fn media_course(objects: Json, layers: Json, triggers: Json) -> Course {
    course_of(
        json!([{ "id": "sc", "title": "Sc", "slides": [
            { "id": "s", "title": "S", "duration_ms": 10000, "objects": objects,
              "layers": layers, "triggers": triggers }] }]),
        json!({}),
    )
}

fn play_of(object: &str) -> Effect {
    Effect::Media {
        object: object.into(),
        op: MediaOp::Play,
    }
}

fn seek_of(object: &str, ms: u64) -> Effect {
    Effect::MediaSeek {
        object: object.into(),
        ms,
    }
}

#[test]
fn autoplay_started_during_a_learner_pause_keeps_its_trim_start_on_resume() {
    // A layer shown by a click while the learner has paused autoplays its audio.
    let mut layer_audio = audio(true, 0, json!({ "start_ms": 1000, "end_ms": 6000 }));
    if let Some(map) = layer_audio.as_object_mut() {
        map.insert("id".into(), json!("laud"));
    }
    let c = media_course(
        json!([{ "id": "btn", "kind": { "type": "button", "label": "Open" },
            "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 40.0 } }]),
        json!([{ "id": "l", "name": "L", "objects": [layer_audio] }]),
        json!([{ "action": { "action": "show_layer", "layer": "l" },
            "when": { "event": "click", "object": "btn" } }]),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerPause);
    let fx = p.handle(&click("btn"));
    assert!(!fx.contains(&play_of("laud")), "{fx:?}");
    let fx = p.handle(&Input::PlayerResume);
    let play = fx.iter().position(|e| e == &play_of("laud"));
    let seek = fx.iter().position(|e| e == &seek_of("laud", 1000));
    assert!(play.is_some() && seek.is_some() && play < seek, "{fx:?}");
}

#[test]
fn media_played_by_a_trigger_during_a_learner_pause_keeps_its_trim_start() {
    let c = media_course(
        json!([
            audio(false, 0, json!({ "start_ms": 2000, "end_ms": 6000 })),
            { "id": "btn", "kind": { "type": "button", "label": "Play" },
              "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 40.0 } }]),
        json!([]),
        json!([{ "action": { "action": "play_media", "object": "aud" },
            "when": { "event": "click", "object": "btn" } }]),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerPause);
    let fx = p.handle(&click("btn"));
    assert!(!fx.contains(&play_of("aud")), "{fx:?}");
    let fx = p.handle(&Input::PlayerResume);
    let play = fx.iter().position(|e| e == &play_of("aud"));
    let seek = fx.iter().position(|e| e == &seek_of("aud", 2000));
    assert!(play.is_some() && seek.is_some() && play < seek, "{fx:?}");
}

#[test]
fn a_long_tick_seeks_untrimmed_autoplay_audio_to_the_elapsed_time() {
    let c = media_course(json!([audio(true, 500, Json::Null)]), json!([]), json!([]));
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    let fx = p.handle(&Input::Tick { ms: 2000 });
    let play = fx.iter().position(|e| e == &play_of("aud"));
    let seek = fx.iter().position(|e| e == &seek_of("aud", 1500));
    assert!(play.is_some() && seek.is_some() && play < seek, "{fx:?}");
}

#[test]
fn autoplay_held_by_the_timeline_pause_keeps_its_trim_start() {
    // A layer that pauses the base timeline opens at the start; the audio
    // starts at 0 and is held by it.
    let c = media_course(
        json!([audio(true, 0, json!({ "start_ms": 1000, "end_ms": 6000 }))]),
        json!([{ "id": "hold", "name": "Hold", "pause_base_timeline": true, "objects": [
            { "id": "close", "kind": { "type": "button", "label": "Close" },
              "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 40.0 } }],
            "triggers": [{ "action": { "action": "hide_layer", "layer": "hold" },
                "when": { "event": "click", "object": "close" } }] }]),
        json!([{ "action": { "action": "show_layer", "layer": "hold" },
            "when": { "event": "timeline_starts" } }]),
    );
    let mut p = Player::new(&c).expect("player");
    let fx = p.handle(&Input::Start);
    let held = p.media_state("aud") == Some(crate::MediaPlaybackState::PausedByTimeline);
    if !held {
        // Autoplay ran before the layer opened: nothing to hold, so the test
        // cannot reach the path.
        panic!(
            "expected PausedByTimeline, got {:?} {fx:?}",
            p.media_state("aud")
        );
    }
    let fx = p.handle(&click("close"));
    let play = fx.iter().position(|e| e == &play_of("aud"));
    let seek = fx.iter().position(|e| e == &seek_of("aud", 1000));
    assert!(play.is_some() && seek.is_some() && play < seek, "{fx:?}");
}

// ---------------------------------------------------------------- lightbox pause and review seek

fn lightbox_course() -> Course {
    course_of(
        json!([{ "id": "sc", "title": "Sc", "slides": [
            { "id": "base", "title": "Base", "duration_ms": 10000,
              "objects": [
                { "id": "open", "kind": { "type": "button", "label": "Open" },
                  "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
                audio(true, 0, json!({ "start_ms": 1000, "end_ms": 6000 }))],
              "triggers": [{ "action": { "action": "lightbox_slide", "slide": "box" },
                  "when": { "event": "click", "object": "open" } }] },
            { "id": "box", "title": "Box", "duration_ms": 5000, "objects": [] }] }]),
        json!({}),
    )
}

#[test]
fn opening_a_lightbox_clears_the_learner_pause() {
    let c = lightbox_course();
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerPause);
    assert!(p.state().player_paused);
    p.handle(&click("open"));
    assert!(p.lightbox_open());
    assert!(
        !p.state().player_paused,
        "the pause belonged to the base slide"
    );
    p.handle(&Input::Tick { ms: 500 });
    assert_eq!(p.state().base.ms, 500, "the lightbox clock runs");
    // Closing resumes the base audio the learner's pause was holding.
    let fx = p.handle(&Input::CloseLightbox);
    assert!(fx.contains(&play_of("aud")), "{fx:?}");
}

#[test]
fn seek_is_ignored_while_reviewing() {
    let slide = json!({ "id": "q", "title": "Q", "duration_ms": 5000,
        "objects": [
            { "id": "submit", "kind": { "type": "button", "label": "Submit" },
              "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
            { "id": "review", "kind": { "type": "button", "label": "Review" },
              "frame": { "x": 0.0, "y": 60.0, "w": 40.0, "h": 40.0 } }],
        "triggers": [
            { "action": { "action": "submit_question" },
              "when": { "event": "click", "object": "submit" } },
            { "action": { "action": "review_quiz" },
              "when": { "event": "click", "object": "review" } }],
        "question": { "kind": "multiple_choice", "prompt": "P", "points": 10, "attempts": 1,
            "choices": [{ "id": "a", "text": "A", "correct": true }, { "id": "b", "text": "B" }] } });
    let c = course_of(
        json!([{ "id": "sc", "title": "Sc", "slides": [slide] }]),
        json!({}),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::SelectChoice { choice: "a".into() });
    p.handle(&click("submit"));
    p.handle(&click("review"));
    assert!(p.is_reviewing());
    let before = p.state().clone();
    let fx = p.handle(&Input::PlayerSeek { ms: 3000 });
    assert!(fx.is_empty(), "{fx:?}");
    assert_eq!(p.state(), &before);
    assert!(!p.seek_allowed());
    assert!(!p.seek_info().seek_allowed);
}

// ---------------------------------------------------------------- separate links

#[test]
fn separate_links_with_one_address_are_separate_focus_stops() {
    let link = json!({ "type": "url", "url": "https://example.com/same" });
    let c = course_of(
        json!([{ "id": "sc", "title": "Sc", "slides": [{ "id": "s", "title": "S", "objects": [
            { "id": "t1", "kind": { "type": "text", "text": "A and B", "runs": [
                { "text": "A", "link": link }, { "text": " and " }, { "text": "B", "link": link }] },
              "frame": { "x": 0.0, "y": 0.0, "w": 400.0, "h": 60.0 } },
            // One link split by formatting stays one stop.
            { "id": "t2", "kind": { "type": "text", "text": "AB", "runs": [
                { "text": "A", "link": link }, { "text": "B", "bold": true, "link": link }] },
              "frame": { "x": 0.0, "y": 100.0, "w": 400.0, "h": 60.0 } },
            // Links in two table cells are two stops.
            { "id": "tbl", "kind": { "type": "table", "columns": [0.5, 0.5], "rows": [{ "height": 1.0,
                "cells": [
                  { "text": "A", "runs": [{ "text": "A", "link": link }] },
                  { "text": "B", "runs": [{ "text": "B", "link": link }] }] }] },
              "frame": { "x": 0.0, "y": 200.0, "w": 400.0, "h": 60.0 } }
        ] }] }]),
        json!({}),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    assert_eq!(p.object_links("t1").len(), 2);
    assert_eq!(p.object_links("t2").len(), 1);
    assert_eq!(p.object_links("tbl").len(), 2);
}

// ---------------------------------------------------------------- drop states

fn drag_states_course(states: Json) -> Course {
    let slide = json!({ "id": "q", "title": "Q", "duration_ms": 5000,
        "objects": [
            { "id": "card", "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
              "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 }, "states": states },
            { "id": "box", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
              "frame": { "x": 200.0, "y": 0.0, "w": 80.0, "h": 80.0 } },
            { "id": "decoy", "kind": { "type": "shape", "shape": "rectangle", "fill": "#334455" },
              "frame": { "x": 400.0, "y": 0.0, "w": 80.0, "h": 80.0 } },
            { "id": "retry", "kind": { "type": "button", "label": "Retry" },
              "frame": { "x": 0.0, "y": 300.0, "w": 80.0, "h": 40.0 } }],
        "triggers": [{ "action": { "action": "retry_quiz" },
            "when": { "event": "click", "object": "retry" } }],
        "question": { "kind": "drag_drop", "prompt": "P", "points": 10, "attempts": 2,
            "choices": [], "drag_items": [{ "item": "card", "target": "box" }],
            "drop_targets": ["box", "decoy"] } });
    course_of(
        json!([{ "id": "sc", "title": "Sc", "slides": [slide] }]),
        json!({}),
    )
}

fn drop_on(p: &mut Player<'_>, target: &str, x: f32) {
    p.handle(&Input::DragDropped {
        item: "card".into(),
        target: Some(target.into()),
        x,
        y: 10.0,
    });
}

#[test]
fn a_wrong_drop_clears_the_only_drop_state_an_item_has() {
    let c = drag_states_course(json!([{ "name": "drop_correct" }]));
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    drop_on(&mut p, "box", 210.0);
    assert_eq!(p.object_state("card"), Some("drop_correct"));
    drop_on(&mut p, "decoy", 410.0);
    assert_eq!(p.object_state("card"), Some("normal"));

    let c = drag_states_course(json!([{ "name": "drop_incorrect" }]));
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    drop_on(&mut p, "decoy", 410.0);
    assert_eq!(p.object_state("card"), Some("drop_incorrect"));
    drop_on(&mut p, "box", 210.0);
    assert_eq!(p.object_state("card"), Some("normal"));
}

#[test]
fn retry_clears_the_drop_states_of_quiz_drag_items() {
    let c = drag_states_course(json!([{ "name": "drop_correct" }, { "name": "drop_incorrect" }]));
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    drop_on(&mut p, "box", 210.0);
    assert_eq!(p.object_state("card"), Some("drop_correct"));
    p.handle(&click("retry"));
    assert!(p.state().drops.is_empty());
    assert_eq!(p.object_state("card"), Some("normal"));
}

#[test]
fn a_stale_held_seek_is_not_replayed_after_the_media_was_started_again() {
    let c = media_course(
        json!([
            audio(false, 0, json!({ "start_ms": 2000, "end_ms": 6000 })),
            { "id": "play", "kind": { "type": "button", "label": "Play" },
              "frame": { "x": 100.0, "y": 100.0, "w": 80.0, "h": 40.0 } },
            { "id": "pause", "kind": { "type": "button", "label": "Pause" },
              "frame": { "x": 200.0, "y": 100.0, "w": 80.0, "h": 40.0 } }]),
        json!([]),
        json!([
            { "action": { "action": "play_media", "object": "aud" },
              "when": { "event": "click", "object": "play" } },
            { "action": { "action": "pause_media", "object": "aud" },
              "when": { "event": "click", "object": "pause" } }]),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerPause);
    p.handle(&click("play")); // held, remembers the trim start
    p.handle(&click("pause")); // the author's pause takes over
    p.handle(&Input::PlayerResume);
    p.handle(&click("play")); // starts for real, seeks to the trim start
    assert!(p.is_media_playing("aud"));
    p.handle(&Input::PlayerPause);
    let fx = p.handle(&Input::PlayerResume);
    assert!(fx.contains(&play_of("aud")), "{fx:?}");
    assert!(
        !fx.iter().any(|e| matches!(e, Effect::MediaSeek { .. })),
        "a plain resume must not jump back: {fx:?}"
    );
}

#[test]
fn closing_a_lightbox_keeps_the_authors_hold_on_media_the_learner_had_paused() {
    let c = course_of(
        json!([{ "id": "sc", "title": "Sc", "slides": [
            { "id": "base", "title": "Base", "duration_ms": 10000,
              "objects": [
                { "id": "hold", "kind": { "type": "button", "label": "Hold" },
                  "frame": { "x": 0.0, "y": 0.0, "w": 40.0, "h": 40.0 } },
                audio(true, 0, json!({ "start_ms": 1000, "end_ms": 6000 }))],
              "layers": [{ "id": "held", "name": "Held", "pause_base_timeline": true,
                "objects": [{ "id": "open", "kind": { "type": "button", "label": "Open" },
                  "frame": { "x": 0.0, "y": 100.0, "w": 40.0, "h": 40.0 } }],
                "triggers": [{ "action": { "action": "lightbox_slide", "slide": "box" },
                  "when": { "event": "click", "object": "open" } }] }],
              "triggers": [{ "action": { "action": "show_layer", "layer": "held" },
                  "when": { "event": "click", "object": "hold" } }] },
            { "id": "box", "title": "Box", "duration_ms": 5000, "objects": [] }] }]),
        json!({}),
    );
    let mut p = Player::new(&c).expect("player");
    p.handle(&Input::Start);
    p.handle(&Input::PlayerPause);
    p.handle(&click("hold"));
    p.handle(&click("open"));
    assert!(p.lightbox_open());
    let fx = p.handle(&Input::CloseLightbox);
    assert!(
        !fx.contains(&play_of("aud")),
        "the layer still holds the slide: {fx:?}"
    );
    assert_eq!(
        p.media_state("aud"),
        Some(crate::MediaPlaybackState::PausedByTimeline)
    );
}
