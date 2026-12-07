//! M76: master triggers and interactive master objects play on every slide using the master.

use coursecraft_course::{Course, Value};

use crate::{Effect, Input, Player, PlayerState, decode_suspend, encode_suspend};

/// s1 and s2 use master `m1`; s3 has no master. `revisit` applies to s1.
fn course(revisit: &str) -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "m76-masters",
        "title": "Interactive masters",
        "slide_size": { "w": 1280, "h": 720 },
        "variables": [
            { "name": "Section", "value": 0 },
            { "name": "Title", "value": "Start" }
        ],
        "masters": [{
            "id": "m1",
            "title": "Master",
            "duration_ms": 5000,
            "objects": [
                { "id": "logo", "kind": { "type": "text", "text": "Logo" },
                  "frame": { "x": 0.0, "y": 0.0, "w": 100.0, "h": 40.0 } },
                { "id": "next_btn", "kind": { "type": "button", "label": "Next" },
                  "frame": { "x": 1100.0, "y": 640.0, "w": 120.0, "h": 50.0 } },
                { "id": "icon", "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                  "frame": { "x": 1100.0, "y": 20.0, "w": 40.0, "h": 40.0 },
                  "states": [{ "name": "done" }] }
            ],
            "triggers": [
                { "when": { "event": "timeline_starts" },
                  "action": { "action": "set_variable", "variable": "Title", "value": "Indice" },
                  "condition": { "compare": { "variable": "Section", "op": "eq", "value": 1 } } },
                { "when": { "event": "click", "object": "next_btn" },
                  "action": { "action": "jump_to_slide", "target": "next" } },
                { "when": { "event": "click", "object": "icon" },
                  "action": { "action": "change_state", "object": "icon", "state": "done" } }
            ]
        }],
        "scenes": [{
            "id": "sc1",
            "title": "Scene",
            "slides": [
                {
                    "id": "s1", "title": "One", "duration_ms": 5000, "master": "m1",
                    "revisit": revisit,
                    "objects": [],
                    "triggers": [
                        { "when": { "event": "timeline_starts" },
                          "action": { "action": "set_variable", "variable": "Title", "value": "Own" } }
                    ]
                },
                {
                    "id": "s2", "title": "Two", "duration_ms": 5000, "master": "m1",
                    "objects": [
                        { "id": "back_btn", "kind": { "type": "button", "label": "Back" },
                          "frame": { "x": 20.0, "y": 640.0, "w": 120.0, "h": 50.0 } }
                    ],
                    "triggers": [
                        { "when": { "event": "click", "object": "back_btn" },
                          "action": { "action": "jump_to_slide", "target": { "id": "s1" } } }
                    ]
                },
                { "id": "s3", "title": "Three", "duration_ms": 5000, "objects": [] }
            ]
        }]
    });
    Course::from_json(&json.to_string()).expect("course json")
}

fn click(o: &str) -> Input {
    Input::Click { object: o.into() }
}

fn entered(fx: &[Effect], id: &str) -> bool {
    fx.contains(&Effect::SlideEntered { slide: id.into() })
}

fn slide_id<'a>(p: &'a Player<'_>) -> &'a str {
    p.current_slide().map_or("", |s| s.id.as_str())
}

fn text(s: &str) -> Value {
    Value::Text(s.into())
}

fn icon_state<'a>(p: &'a Player<'_>) -> &'a str {
    p.object_state("icon").unwrap_or("normal")
}

#[test]
fn m76_unresolved_course_is_refused() {
    let c = course("auto");
    assert!(c.masters_need_play());
    let Err(issues) = Player::new(&c) else {
        panic!("an unresolved course must be refused");
    };
    assert!(issues.iter().any(|i| i.message.contains("for_play")));
    let Err(issues) = Player::resume(&c, PlayerState::default()) else {
        panic!("resume of an unresolved course must be refused");
    };
    assert!(issues.iter().any(|i| i.message.contains("for_play")));
    let play = c.for_play();
    assert!(Player::new(&play).is_ok());
}

#[test]
fn m76_master_timeline_trigger_runs_before_slide_triggers_on_every_slide() {
    let mut c = course("auto");
    c.variables[0].value = Value::Number(1.0);
    let play = c.for_play();
    let mut p = Player::new(&play).expect("player");
    p.handle(&Input::Start);
    assert_eq!(slide_id(&p), "s1");
    // Master ran first, then the slide's own trigger overwrote it.
    assert_eq!(p.variable("Title"), Some(&text("Own")));
    assert!(entered(&p.handle(&click("next_btn")), "s2"));
    assert_eq!(p.variable("Title"), Some(&text("Indice")));
    p.st.variables.insert("Title".into(), text("Reset"));
    assert!(entered(&p.handle(&click("next_btn")), "s3"));
    assert_eq!(p.variable("Title"), Some(&text("Reset")));

    // Section 0: the master's condition fails, so it does nothing.
    let c = course("auto");
    let play = c.for_play();
    let mut p = Player::new(&play).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("next_btn"));
    assert_eq!(slide_id(&p), "s2");
    assert_eq!(p.variable("Title"), Some(&text("Own")));
}

#[test]
fn m76_master_button_click_navigates() {
    let c = course("auto");
    let play = c.for_play();
    let mut p = Player::new(&play).expect("player");
    p.handle(&Input::Start);
    assert!(entered(&p.handle(&click("next_btn")), "s2"));
    assert!(entered(&p.handle(&click("next_btn")), "s3"));
    // s3 has no master: the master button is not there.
    assert_eq!(slide_id(&p), "s3");
    assert!(!entered(&p.handle(&click("next_btn")), "s1"));
    assert_eq!(slide_id(&p), "s3");
}

#[test]
fn m76_master_object_state_is_per_slide_and_follows_revisit() {
    for (revisit, expected) in [("reset", "normal"), ("resume", "done")] {
        let c = course(revisit);
        let play = c.for_play();
        let mut p = Player::new(&play).expect("player");
        p.handle(&Input::Start);
        p.handle(&click("icon"));
        assert_eq!(icon_state(&p), "done", "{revisit}");
        p.handle(&click("next_btn"));
        assert_eq!(slide_id(&p), "s2");
        // Per-slide instance: s2's copy of the master icon is untouched.
        assert_eq!(icon_state(&p), "normal", "{revisit}");
        p.handle(&click("back_btn"));
        assert_eq!(slide_id(&p), "s1");
        assert_eq!(icon_state(&p), expected, "{revisit}");
    }
}

#[test]
fn m76_suspend_resume_keeps_master_object_state() {
    let c = course("auto");
    let play = c.for_play();
    let mut p = Player::new(&play).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("icon"));
    assert_eq!(icon_state(&p), "done");
    let saved = serde_json::to_string(p.state()).expect("state json");
    let state: PlayerState = serde_json::from_str(&saved).expect("state back");
    let q = Player::resume(&play, state).expect("resume");
    assert_eq!(slide_id(&q), "s1");
    assert_eq!(icon_state(&q), "done");
    // The SCORM suspend string keeps it too, encoded against the resolved course.
    let text = encode_suspend(&play, p.state());
    let state = decode_suspend(&play, &text).expect("decode");
    let q = Player::resume(&play, state).expect("resume");
    assert_eq!(slide_id(&q), "s1");
    assert_eq!(icon_state(&q), "done");
}

/// M79-6: colliding master object plays under its renamed id (`_m`) and saves it in progress.
#[test]
fn m79_master_collision_plays_and_saves_renamed_id_in_progress() {
    let mut c = course("auto");
    let slide_icon = serde_json::from_value(serde_json::json!({
        "id": "icon",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#993333" },
        "frame": { "x": 100.0, "y": 20.0, "w": 40.0, "h": 40.0 },
        "states": [{ "name": "done" }]
    }))
    .expect("slide icon");
    c.scenes[0].slides[0].objects.push(slide_icon);

    let play = c.for_play();
    let mut p = Player::new(&play).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("icon_m"));

    assert_eq!(p.object_state("icon_m"), Some("done"));
    assert_eq!(p.object_state("icon"), Some("normal"));
    assert_eq!(
        p.state()
            .object_states
            .get("s1")
            .and_then(|s| s.get("icon_m"))
            .map(String::as_str),
        Some("done")
    );
}

/// M79-6: master self-targeting lightbox does nothing on the target slide and opens on other slides.
#[test]
fn m79_master_self_lightbox_does_nothing_on_target_slide_and_opens_on_other_slide() {
    let mut c = course("auto");
    let help_btn = serde_json::from_value(serde_json::json!({
        "id": "help_btn",
        "kind": { "type": "button", "label": "Help" },
        "frame": { "x": 900.0, "y": 640.0, "w": 120.0, "h": 50.0 }
    }))
    .expect("help button");
    c.masters[0].objects.push(help_btn);
    c.masters[0].triggers.push(
        serde_json::from_value(serde_json::json!({
            "when": { "event": "click", "object": "help_btn" },
            "action": { "action": "lightbox_slide", "slide": "s1" }
        }))
        .expect("lightbox trigger"),
    );

    let play = c.for_play();
    let mut p = Player::new(&play).expect("player");
    p.handle(&Input::Start);
    assert_eq!(slide_id(&p), "s1");

    // On s1, self-targeting lightbox is omitted and does not open.
    let fx_s1 = p.handle(&click("help_btn"));
    assert!(
        !fx_s1
            .iter()
            .any(|e| matches!(e, Effect::LightboxOpened { .. })),
        "self-lightbox must not open on s1, got {fx_s1:?}"
    );
    assert!(p.state().lightbox.is_none());

    // On s2, clicking the master button opens lightbox s1.
    assert!(entered(&p.handle(&click("next_btn")), "s2"));
    let fx_s2 = p.handle(&click("help_btn"));
    assert!(
        fx_s2
            .iter()
            .any(|e| matches!(e, Effect::LightboxOpened { slide } if slide == "s1")),
        "expected LightboxOpened(s1) on s2, got {fx_s2:?}"
    );
    assert_eq!(p.state().lightbox.as_ref().map(|lb| lb.slide), Some(0));
    assert_eq!(slide_id(&p), "s1");
}

/// M79-6: resume ignores unknown object ids in saved `object_states` without failing.
#[test]
fn m79_resume_ignores_unknown_object_ids_in_saved_progress() {
    let c = course("auto");
    let play = c.for_play();
    let mut p = Player::new(&play).expect("player");
    p.handle(&Input::Start);
    p.handle(&click("icon"));
    assert_eq!(icon_state(&p), "done");

    let mut state = p.state().clone();
    state
        .object_states
        .entry("s1".into())
        .or_default()
        .insert("deleted_master_obj".into(), "done".into());

    let mut q = Player::resume(&play, state).expect("resume with unknown object id");
    assert_eq!(slide_id(&q), "s1");
    assert_eq!(icon_state(&q), "done");

    let _ = q.handle(&Input::Tick { ms: 100 });
    assert!(entered(&q.handle(&click("next_btn")), "s2"));
}
