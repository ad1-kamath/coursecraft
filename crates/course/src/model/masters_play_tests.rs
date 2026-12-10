use std::borrow::Cow;

use serde_json::json;

use crate::{Course, Object, Slide, Trigger};

const HELLO: &str = include_str!("../../../../examples/hello-course/course.json");

fn object(v: serde_json::Value) -> Object {
    serde_json::from_value(v).expect("object json")
}

fn text(id: &str) -> Object {
    object(json!({"id": id, "kind": {"type": "text", "text": "x"},
        "frame": {"x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0}}))
}

fn button(id: &str) -> Object {
    object(json!({"id": id, "kind": {"type": "button", "label": "Go"},
        "frame": {"x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0}}))
}

fn trigger(id: &str) -> Trigger {
    serde_json::from_value(json!({
        "when": {"event": "timeline_starts"},
        "action": {"action": "set_variable", "variable": id, "value": true}
    }))
    .expect("trigger json")
}

fn with_master(c: &mut Course, id: &str) -> usize {
    let mut m: Slide = c.scenes[0].slides[0].clone();
    m.id = id.into();
    m.triggers.clear();
    m.layers.clear();
    m.question = None;
    m.objects.clear();
    m.background = None;
    m.master = None;
    c.masters.push(m);
    c.masters.len() - 1
}

fn hello() -> Course {
    Course::from_json(HELLO).expect("hello")
}

fn use_master(c: &mut Course, slide: usize, master: &str) {
    let s = &mut c.scenes[0].slides[slide];
    s.master = Some(master.into());
    s.objects.clear();
    s.triggers.clear();
    s.groups.clear();
}

#[test]
fn no_master_play_content_borrows() {
    let c = hello();
    assert!(matches!(c.for_play(), Cow::Borrowed(_)));
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    c.masters[m].objects.push(text("t"));
    assert!(!c.masters_need_play());
    assert!(matches!(c.for_play(), Cow::Borrowed(_)));
}

#[test]
fn master_triggers_prepend_to_each_using_slide() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    c.masters[m].triggers.push(trigger("T"));
    use_master(&mut c, 0, "m1");
    c.scenes[0].slides[0].triggers.push(trigger("U"));
    c.scenes[0].slides[1].master = None;
    let before = c.scenes[0].slides[1].clone();
    let p = c.for_play();
    assert_eq!(
        p.scenes[0].slides[0].triggers,
        vec![trigger("T"), trigger("U")]
    );
    assert_eq!(p.scenes[0].slides[1], before);
    assert!(p.masters[0].triggers.is_empty());
}

#[test]
fn playing_master_objects_move_static_ones_stay() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    c.masters[m].objects = vec![text("t"), button("b")];
    use_master(&mut c, 0, "m1");
    // A full-slide background object stays first.
    c.scenes[0].slides[0].objects.push(text("background-0"));
    c.scenes[0].slides[0].objects.push(text("own"));
    let p = c.for_play();
    let ids: Vec<&str> = p.scenes[0].slides[0]
        .objects
        .iter()
        .map(|o| o.id.as_str())
        .collect();
    assert_eq!(ids, ["background-0", "b", "own"]);
    let master_ids: Vec<&str> = p.masters[0].objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(master_ids, ["t"]);
    // Without a background the playing object goes first.
    use_master(&mut c, 0, "m1");
    c.scenes[0].slides[0].objects.push(text("own"));
    let p = c.for_play();
    assert_eq!(p.scenes[0].slides[0].objects[0].id, "b");
}

#[test]
fn trigger_named_object_moves() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    c.masters[m].objects = vec![text("t"), text("named")];
    c.masters[m].triggers.push(
        serde_json::from_value(json!({
            "when": {"event": "timeline_starts"},
            "action": {"action": "change_state", "object": "named", "state": "hidden"}
        }))
        .expect("trigger"),
    );
    use_master(&mut c, 0, "m1");
    let p = c.for_play();
    let ids: Vec<&str> = p.scenes[0].slides[0]
        .objects
        .iter()
        .map(|o| o.id.as_str())
        .collect();
    assert_eq!(ids, ["named"]);
}

#[test]
fn group_member_closure_moves_whole_group() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    let mut a = object(json!({"id": "a", "kind": {"type": "text", "text": "a"},
        "frame": {"x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0},
        "states": [{"name": "glow"}], "group": "g"}));
    a.group = Some("g".into());
    let mut cc = text("c");
    cc.group = Some("g".into());
    c.masters[m].objects = vec![a, cc, text("keep")];
    c.masters[m].groups = vec![serde_json::from_value(json!({"id": "g"})).expect("group")];
    use_master(&mut c, 0, "m1");
    let p = c.for_play();
    let s = &p.scenes[0].slides[0];
    let ids: Vec<&str> = s.objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["a", "c"]);
    assert_eq!(s.groups.len(), 1);
    assert_eq!(s.groups[0].id, "g");
    assert!(p.masters[0].groups.is_empty());
    assert_eq!(p.masters[0].objects.len(), 1);
}

#[test]
fn bank_slides_are_resolved_too() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    c.masters[m].triggers.push(trigger("T"));
    let mut bank_slide = c.scenes[0].slides[0].clone();
    bank_slide.id = "bq1".into();
    bank_slide.master = Some("m1".into());
    bank_slide.triggers.clear();
    c.banks.push(crate::QuestionBank {
        id: "bank1".into(),
        title: "Bank".into(),
        slides: vec![bank_slide],
    });
    let p = c.for_play();
    assert_eq!(p.banks[0].slides[0].triggers, vec![trigger("T")]);
}

#[test]
fn resolution_is_idempotent() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    c.masters[m].triggers.push(trigger("T"));
    c.masters[m].objects = vec![text("t"), button("b")];
    use_master(&mut c, 0, "m1");
    let once = c.for_play().into_owned();
    assert!(!once.masters_need_play());
    assert!(matches!(once.for_play(), Cow::Borrowed(_)));
}

fn errors(c: &Course) -> Vec<String> {
    c.validate()
        .into_iter()
        .filter(|i| i.severity == crate::Severity::Error)
        .map(|i| format!("{}: {}", i.path, i.message))
        .collect()
}

#[test]
fn panel_draggable_and_timer_variable_closure_keeps_resolution_valid() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    let mut member = button("in-panel");
    member.panel = Some("panel".into());
    let panel = object(
        json!({"id": "panel", "kind": {"type": "scroll_panel", "content_height": 900},
        "frame": {"x": 0.0, "y": 0.0, "w": 100.0, "h": 100.0}}),
    );
    let mut drag = text("drag");
    drag.drag = Some(crate::DragSpec {
        targets: vec!["drop".into()],
        ..crate::DragSpec::default()
    });
    let timer = object(
        json!({"id": "t1", "kind": {"type": "timer", "duration_ms": 1000},
        "frame": {"x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0}}),
    );
    c.masters[m].objects = vec![panel, member, drag, text("drop"), timer, text("static")];
    c.masters[m].triggers.push(
        serde_json::from_value(json!({
            "when": {"event": "variable_changes", "variable": "Timer.t1.Remaining"},
            "action": {"action": "pause_timeline"}
        }))
        .expect("trigger json"),
    );
    use_master(&mut c, 0, "m1");
    let moving = c.masters[m].master_playing_objects();
    for id in ["panel", "in-panel", "drag", "drop", "t1"] {
        assert!(moving.contains(id), "{id} moves");
    }
    assert!(!moving.contains("static"));
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
    let p = c.for_play();
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
}

/// M79-6: colliding master object id is renamed (`_m`, `_m2`) and master trigger refs are rewritten.
#[test]
fn m79_master_object_collision_with_slide_object_renames_object_and_trigger_targets() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    let master_btn = object(json!({
        "id": "btn",
        "kind": {"type": "button", "label": "Master"},
        "frame": {"x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0},
        "states": [{"name": "active"}]
    }));
    c.masters[m].objects = vec![master_btn];
    c.masters[m].triggers.push(
        serde_json::from_value(json!({
            "when": {"event": "click", "object": "btn"},
            "condition": {"object_state": {"object": "btn", "state": "normal"}},
            "action": {"action": "change_state", "object": "btn", "state": "active"}
        }))
        .expect("trigger json"),
    );

    // Case 1: slide already has "btn" -> master copy becomes "btn_m".
    use_master(&mut c, 0, "m1");
    c.scenes[0].slides[0].layers.clear();
    c.scenes[0].slides[0].objects.push(button("btn"));
    let p = c.for_play();
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    let s = &p.scenes[0].slides[0];
    let ids: Vec<&str> = s.objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["btn_m", "btn"]);
    assert_eq!(
        s.objects[1].kind,
        button("btn").kind,
        "slide's own btn is untouched"
    );
    let t = &s.triggers[0];
    assert_eq!(
        t.when,
        crate::Event::Click {
            object: "btn_m".into()
        }
    );
    assert_eq!(
        t.condition,
        Some(crate::Condition::ObjectState {
            object: "btn_m".into(),
            state: "normal".into(),
            is: true,
        })
    );
    assert_eq!(
        t.action,
        crate::Action::ChangeState {
            object: "btn_m".into(),
            state: "active".into(),
        }
    );

    // Case 2: slide has both "btn" and "btn_m" -> master copy becomes "btn_m2".
    c.scenes[0].slides[0].objects.push(button("btn_m"));
    let p = c.for_play();
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    let s = &p.scenes[0].slides[0];
    let ids: Vec<&str> = s.objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(ids, ["btn_m2", "btn", "btn_m"]);
    let t = &s.triggers[0];
    assert_eq!(
        t.when,
        crate::Event::Click {
            object: "btn_m2".into()
        }
    );
    assert_eq!(
        t.condition,
        Some(crate::Condition::ObjectState {
            object: "btn_m2".into(),
            state: "normal".into(),
            is: true,
        })
    );
    assert_eq!(
        t.action,
        crate::Action::ChangeState {
            object: "btn_m2".into(),
            state: "active".into(),
        }
    );
}

/// M79-6: colliding master object id against a slide layer object is renamed cleanly.
#[test]
fn m79_master_object_collision_with_layer_object_renames_cleanly() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    let master_badge = object(json!({
        "id": "badge",
        "kind": {"type": "shape", "shape": "rectangle", "fill": "#336699"},
        "frame": {"x": 0.0, "y": 0.0, "w": 20.0, "h": 20.0},
        "states": [{"name": "lit"}]
    }));
    c.masters[m].objects = vec![master_badge];
    c.masters[m].triggers.push(
        serde_json::from_value(json!({
            "when": {"event": "timeline_starts"},
            "action": {"action": "change_state", "object": "badge", "state": "lit"}
        }))
        .expect("trigger json"),
    );

    use_master(&mut c, 0, "m1");
    c.scenes[0].slides[0].layers = vec![
        serde_json::from_value(json!({
            "id": "l1",
            "name": "Layer",
            "objects": [{
                "id": "badge",
                "kind": {"type": "text", "text": "layer badge"},
                "frame": {"x": 10.0, "y": 10.0, "w": 30.0, "h": 20.0}
            }]
        }))
        .expect("layer json"),
    ];

    let p = c.for_play();
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    let s = &p.scenes[0].slides[0];
    assert_eq!(s.objects[0].id, "badge_m");
    assert_eq!(s.layers[0].objects[0].id, "badge");
    assert_eq!(
        s.triggers[0].action,
        crate::Action::ChangeState {
            object: "badge_m".into(),
            state: "lit".into(),
        }
    );
}

/// M79-6: colliding master group id renames the group record, member `group` fields, and triggers.
#[test]
fn m79_master_group_collision_renames_group_members_and_triggers() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    let mut m_btn = button("m-btn");
    m_btn.group = Some("nav".into());
    let mut m_lbl = text("m-lbl");
    m_lbl.group = Some("nav".into());
    c.masters[m].objects = vec![m_btn, m_lbl];
    c.masters[m].groups = vec![
        serde_json::from_value(json!({"id": "nav", "interactive": true})).expect("group json"),
    ];
    c.masters[m].triggers.push(
        serde_json::from_value(json!({
            "when": {"event": "click", "object": "nav"},
            "action": {"action": "set_variable", "variable": "tabs_seen", "value": 1}
        }))
        .expect("trigger json"),
    );

    use_master(&mut c, 0, "m1");
    c.scenes[0].slides[0].layers.clear();
    let mut s_item = text("s-item");
    s_item.group = Some("nav".into());
    c.scenes[0].slides[0].objects.push(s_item);
    c.scenes[0].slides[0].groups =
        vec![serde_json::from_value(json!({"id": "nav"})).expect("group json")];

    let p = c.for_play();
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    let s = &p.scenes[0].slides[0];
    let group_ids: Vec<&str> = s.groups.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(group_ids, ["nav", "nav_m"]);
    let m_btn_after = s.objects.iter().find(|o| o.id == "m-btn").expect("m-btn");
    let m_lbl_after = s.objects.iter().find(|o| o.id == "m-lbl").expect("m-lbl");
    let s_item_after = s.objects.iter().find(|o| o.id == "s-item").expect("s-item");
    assert_eq!(m_btn_after.group.as_deref(), Some("nav_m"));
    assert_eq!(m_lbl_after.group.as_deref(), Some("nav_m"));
    assert_eq!(s_item_after.group.as_deref(), Some("nav"));
    assert_eq!(
        s.triggers[0].when,
        crate::Event::Click {
            object: "nav_m".into()
        }
    );
}

/// M79-6: colliding master timer renames timer object, `Timer.<id>.Remaining` refs, and timer triggers.
#[test]
fn m79_master_timer_collision_renames_timer_remaining_variables() {
    let mut c = hello();
    c.variables
        .push(serde_json::from_value(json!({"name": "x", "value": 0})).expect("var json"));
    let m = with_master(&mut c, "m1");
    let timer = object(json!({
        "id": "clock",
        "kind": {"type": "timer", "duration_ms": 5000},
        "frame": {"x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0}
    }));
    c.masters[m].objects = vec![timer];
    c.masters[m].triggers = vec![
        serde_json::from_value(json!({
            "when": {"event": "timeline_starts"},
            "action": {"action": "start_timer", "timer": "clock"}
        }))
        .expect("t1"),
        serde_json::from_value(json!({
            "when": {"event": "variable_changes", "variable": "Timer.clock.Remaining"},
            "condition": {
                "compare": {
                    "variable": "Timer.clock.Remaining",
                    "op": "gt",
                    "value": {"variable": "Timer.clock.Remaining"}
                }
            },
            "action": {
                "action": "set_variable",
                "variable": "x",
                "value": {"variable": "Timer.clock.Remaining"}
            }
        }))
        .expect("t2"),
        serde_json::from_value(json!({
            "when": {"event": "timer_ends", "timer": "clock"},
            "action": {"action": "pause_timeline"}
        }))
        .expect("t3"),
    ];

    use_master(&mut c, 0, "m1");
    c.scenes[0].slides[0].layers.clear();
    c.scenes[0].slides[0].objects.push(text("clock"));

    let p = c.for_play();
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    let s = &p.scenes[0].slides[0];
    assert_eq!(s.objects[0].id, "clock_m");
    assert_eq!(
        s.triggers[0].action,
        crate::Action::StartTimer {
            timer: "clock_m".into()
        }
    );
    assert_eq!(
        s.triggers[1].when,
        crate::Event::VariableChanges {
            variable: "Timer.clock_m.Remaining".into()
        }
    );
    assert_eq!(
        s.triggers[1].condition,
        Some(crate::Condition::Compare {
            variable: "Timer.clock_m.Remaining".into(),
            op: crate::CmpOp::Gt,
            value: crate::ValueSource::Variable {
                variable: "Timer.clock_m.Remaining".into()
            },
        })
    );
    assert_eq!(
        s.triggers[1].action,
        crate::Action::SetVariable {
            variable: "x".into(),
            op: crate::VarOp::Assign,
            value: Some(crate::ValueSource::Variable {
                variable: "Timer.clock_m.Remaining".into()
            }),
        }
    );
    assert_eq!(
        s.triggers[2].when,
        crate::Event::TimerEnds {
            timer: "clock_m".into()
        }
    );
}

/// M79-6: `fresh_master_id` caps renamed ids at 128 characters even when `_m` is already taken.
#[test]
fn m79_fresh_master_id_respects_128_char_limit() {
    let long_id = "a".repeat(128);
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    c.masters[m].objects = vec![button(&long_id)];

    // Case 1: truncated `_m` candidate is free.
    use_master(&mut c, 0, "m1");
    c.scenes[0].slides[0].layers.clear();
    c.scenes[0].slides[0].objects.push(button(&long_id));
    let p = c.for_play();
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    let renamed = p.scenes[0].slides[0].objects[0].id.clone();
    assert!(renamed.len() <= 128);
    assert!(renamed.ends_with("_m"));
    assert_ne!(renamed, long_id);

    // Case 2: truncated `_m` candidate is already taken on the slide -> `_m2` is chosen.
    c.scenes[0].slides[0].objects.push(button(&renamed));
    let p2 = c.for_play();
    assert!(errors(&p2).is_empty(), "{:?}", errors(&p2));
    let renamed2 = &p2.scenes[0].slides[0].objects[0].id;
    assert!(renamed2.len() <= 128);
    assert!(renamed2.ends_with("_m2"));
    assert_ne!(renamed2, &long_id);
    assert_ne!(renamed2, &renamed);
}

/// M79-6: a master `lightbox_slide` targeting a slide is omitted on that slide and kept on others.
#[test]
fn m79_master_lightbox_to_own_slide_is_omitted_on_that_slide_only() {
    let mut c = hello();
    c.scenes[0].slides[0].id = "s1".into();
    c.scenes[0].slides[1].id = "s2".into();
    let m = with_master(&mut c, "m1");
    c.masters[m].objects = vec![button("help")];
    c.masters[m].triggers.push(
        serde_json::from_value(json!({
            "when": {"event": "click", "object": "help"},
            "action": {"action": "lightbox_slide", "slide": "s1"}
        }))
        .expect("trigger json"),
    );

    use_master(&mut c, 0, "m1");
    use_master(&mut c, 1, "m1");
    c.scenes[0].slides[0].layers.clear();
    c.scenes[0].slides[1].layers.clear();

    let p = c.for_play();
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    assert!(
        p.scenes[0].slides[0].triggers.is_empty(),
        "self-targeting lightbox trigger omitted on s1"
    );
    assert_eq!(p.scenes[0].slides[1].triggers.len(), 1);
    assert_eq!(
        p.scenes[0].slides[1].triggers[0].action,
        crate::Action::LightboxSlide { slide: "s1".into() }
    );
}

/// M79-6: a master video cue past a using slide's shorter timeline is a validation error.
#[test]
fn m79_master_video_cue_past_short_slide_is_validation_error() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    c.masters[m].duration_ms = 10_000;
    c.masters[m].objects = vec![object(json!({
        "id": "mv",
        "kind": {
            "type": "video",
            "src": "assets/clip.mp4",
            "cues": [{"id": "c1", "name": "Cue 1", "at_ms": 6000.0}]
        },
        "frame": {"x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0}
    }))];

    use_master(&mut c, 0, "m1");
    c.scenes[0].slides[0].layers.clear();
    c.scenes[0].slides[0].duration_ms = 3_000;

    let errs = errors(&c);
    assert!(
        errs.iter()
            .any(|e| e.contains("cue") && e.contains("s-intro") && e.contains("3000")),
        "expected validation error for master video cue on short slide, got {errs:?}"
    );

    c.scenes[0].slides[0].duration_ms = 10_000;
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
    assert!(
        errors(&c.for_play()).is_empty(),
        "{:?}",
        errors(&c.for_play())
    );
}

#[test]
fn hide_master_graphics_defaults_false_and_is_omitted_when_false() {
    let mut c = hello();
    let slide = &c.scenes[0].slides[0];
    assert!(!slide.hide_master_graphics);
    let value = serde_json::to_value(slide).expect("slide json");
    assert!(value.get("hide_master_graphics").is_none());

    c.scenes[0].slides[0].hide_master_graphics = true;
    let value = serde_json::to_value(&c.scenes[0].slides[0]).expect("slide json");
    assert_eq!(value["hide_master_graphics"], json!(true));
    let back: Slide = serde_json::from_value(value).expect("slide round-trips");
    assert!(back.hide_master_graphics);
}

/// M41: a slide that hides its master's graphics takes none of the master's
/// objects and none of the master triggers that name a master object or group
/// (as event, action target, condition, or group); a slide-level master trigger
/// naming no master object still plays there. The master's background still
/// applies, and validation accepts the authored and the resolved course.
#[test]
fn hidden_slide_gets_no_master_objects_or_object_triggers_but_keeps_slide_level_ones() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    let mut grouped = text("gtext");
    grouped.group = Some("g".into());
    let mut btn = button("b");
    btn.group = Some("g".into());
    c.masters[m].objects = vec![text("t"), btn, grouped];
    c.masters[m].groups =
        vec![serde_json::from_value(json!({"id": "g", "interactive": true})).expect("group json")];
    c.masters[m].background = Some(crate::Color("#112233".into()));
    c.masters[m].background_fill = serde_json::from_value(json!({
        "type": "linear",
        "angle": 0,
        "stops": [
            {"color": "#FF0000", "position": 0},
            {"color": "#0000FF", "position": 1}
        ]
    }))
    .expect("fill json");
    let slide_level: Trigger = serde_json::from_value(json!({
        "when": {"event": "timeline_starts"},
        "action": {"action": "set_variable", "variable": "tabs_seen", "value": 1}
    }))
    .expect("slide-level trigger");
    let click_trigger: Trigger = serde_json::from_value(json!({
        "when": {"event": "click", "object": "b"},
        "action": {"action": "set_variable", "variable": "tabs_seen", "value": 2}
    }))
    .expect("click trigger");
    let action_trigger: Trigger = serde_json::from_value(json!({
        "when": {"event": "timeline_starts"},
        "action": {"action": "change_state", "object": "b", "state": "hidden"}
    }))
    .expect("action trigger");
    let condition_trigger: Trigger = serde_json::from_value(json!({
        "when": {"event": "timeline_starts"},
        "condition": {"object_state": {"object": "b", "state": "normal"}},
        "action": {"action": "set_variable", "variable": "tabs_seen", "value": 3}
    }))
    .expect("condition trigger");
    let group_trigger: Trigger = serde_json::from_value(json!({
        "when": {"event": "click", "object": "g"},
        "action": {"action": "set_variable", "variable": "tabs_seen", "value": 4}
    }))
    .expect("group trigger");
    c.masters[m].triggers = vec![
        slide_level.clone(),
        click_trigger.clone(),
        action_trigger.clone(),
        condition_trigger.clone(),
        group_trigger.clone(),
    ];

    use_master(&mut c, 0, "m1");
    c.scenes[0].slides[0].hide_master_graphics = true;
    use_master(&mut c, 1, "m1");

    // The master's background still applies to the hiding slide.
    let hiding = &c.scenes[0].slides[0];
    assert_eq!(c.slide_background(hiding).0, "#112233");
    assert!(c.slide_background_fill(hiding).is_some());

    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
    let p = c.for_play();
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));

    let hidden = &p.scenes[0].slides[0];
    assert!(hidden.objects.is_empty(), "no master objects move");
    assert!(hidden.groups.is_empty());
    assert_eq!(
        hidden.triggers,
        vec![slide_level.clone()],
        "only the slide-level master trigger plays on a hiding slide"
    );

    let shown = &p.scenes[0].slides[1];
    let shown_ids: Vec<&str> = shown.objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(shown_ids, ["b", "gtext"]);
    assert_eq!(shown.groups.len(), 1);
    assert_eq!(
        shown.triggers,
        vec![
            slide_level.clone(),
            click_trigger,
            action_trigger,
            condition_trigger,
            group_trigger
        ]
    );
    let master_ids: Vec<&str> = p.masters[0].objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(master_ids, ["t"], "the static master object stays");
    assert!(p.masters[0].triggers.is_empty());
    assert!(!p.masters_need_play());
}

/// M41: a master video that would play on a hiding slide is never copied there,
/// so its cues past that slide's timeline are no validation error.
#[test]
fn hidden_slide_is_exempt_from_master_video_cue_past_its_timeline() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    c.masters[m].duration_ms = 10_000;
    c.masters[m].objects = vec![object(json!({
        "id": "mv",
        "kind": {
            "type": "video",
            "src": "assets/clip.mp4",
            "cues": [{"id": "c1", "name": "Cue 1", "at_ms": 6000.0}]
        },
        "frame": {"x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0}
    }))];

    use_master(&mut c, 0, "m1");
    c.scenes[0].slides[0].layers.clear();
    c.scenes[0].slides[0].duration_ms = 3_000;
    assert!(
        !errors(&c).is_empty(),
        "without hiding, the cue past the slide is an error"
    );

    c.scenes[0].slides[0].hide_master_graphics = true;
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));
    let p = c.for_play();
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
    assert!(p.scenes[0].slides[0].objects.is_empty());
}

/// M41 task 8: `preserve` on a master and `placeholder` on an object both omit
/// from JSON when unset, round-trip when set, and a placeholder picture/media
/// object with an empty `src` is valid only because it is a placeholder.
#[test]
fn preserve_and_placeholder_serde_and_master_validation() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    c.masters[m].preserve = true;
    let mut pic = object(json!({
        "id": "ph_pic",
        "kind": {"type": "image", "src": "", "alt": ""},
        "frame": {"x": 0.0, "y": 0.0, "w": 100.0, "h": 80.0}
    }));
    pic.placeholder = Some(crate::PlaceholderKind::Picture);
    let mut vid = object(json!({
        "id": "ph_media",
        "kind": {"type": "video", "src": ""},
        "frame": {"x": 0.0, "y": 0.0, "w": 100.0, "h": 80.0}
    }));
    vid.placeholder = Some(crate::PlaceholderKind::Media);
    c.masters[m].objects = vec![pic, vid];
    use_master(&mut c, 0, "m1");
    assert!(errors(&c).is_empty(), "{:?}", errors(&c));

    let value = serde_json::to_value(&c.masters[m]).expect("master json");
    assert_eq!(value["preserve"], json!(true));
    assert_eq!(value["objects"][0]["placeholder"], json!("picture"));
    assert_eq!(value["objects"][1]["placeholder"], json!("media"));
    let back: Slide = serde_json::from_value(value).expect("master round-trips");
    assert!(back.preserve);
    assert_eq!(
        back.objects[0].placeholder,
        Some(crate::PlaceholderKind::Picture)
    );

    // Unset: both fields omitted, so old courses stay byte-identical.
    let plain = text("t");
    let value = serde_json::to_value(&plain).expect("object json");
    assert!(value.get("placeholder").is_none());
    assert_eq!(crate::PlaceholderKind::from_id("chart"), None);
    assert_eq!(
        crate::PlaceholderKind::from_id("title"),
        Some(crate::PlaceholderKind::Title)
    );
}

/// M41 task 8: placeholders are master-only (a validation error on a slide or a
/// layer), `preserve` is master-only, a master holds at most one title
/// placeholder, the placeholder kind must match the object kind, and no master
/// trigger may name a placeholder.
#[test]
fn placeholder_placement_and_title_rules_are_validation_errors() {
    // On a scene slide.
    let mut c = hello();
    let mut ph = text("ph");
    ph.placeholder = Some(crate::PlaceholderKind::Text);
    c.scenes[0].slides[0].objects.push(ph);
    assert!(
        errors(&c).iter().any(|e| e.contains("placeholder")),
        "{:?}",
        errors(&c)
    );

    // On a slide layer.
    let mut c = hello();
    let mut ph = text("ph");
    ph.placeholder = Some(crate::PlaceholderKind::Text);
    c.scenes[0].slides[0].layers[0].objects.push(ph);
    assert!(
        errors(&c).iter().any(|e| e.contains("placeholder")),
        "{:?}",
        errors(&c)
    );

    // preserve on a slide.
    let mut c = hello();
    c.scenes[0].slides[0].preserve = true;
    assert!(
        errors(&c).iter().any(|e| e.contains("preserve")),
        "{:?}",
        errors(&c)
    );

    // Two title placeholders on one master.
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    let mut t1 = text("t1");
    t1.placeholder = Some(crate::PlaceholderKind::Title);
    let mut t2 = text("t2");
    t2.placeholder = Some(crate::PlaceholderKind::Title);
    c.masters[m].objects = vec![t1, t2];
    assert!(
        errors(&c).iter().any(|e| e.contains("title placeholder")),
        "{:?}",
        errors(&c)
    );

    // Kind mismatch: a picture placeholder holding a text box.
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    let mut bad = text("bad");
    bad.placeholder = Some(crate::PlaceholderKind::Picture);
    c.masters[m].objects = vec![bad];
    assert!(
        errors(&c).iter().any(|e| e.contains("placeholder")),
        "{:?}",
        errors(&c)
    );

    // A master trigger naming a placeholder.
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    let mut ph = text("ph");
    ph.placeholder = Some(crate::PlaceholderKind::Text);
    c.masters[m].objects = vec![ph];
    c.masters[m].triggers.push(
        serde_json::from_value(json!({
            "when": {"event": "click", "object": "ph"},
            "action": {"action": "set_variable", "variable": "V", "value": true}
        }))
        .expect("trigger"),
    );
    assert!(
        errors(&c).iter().any(|e| e.contains("placeholder")),
        "{:?}",
        errors(&c)
    );
}

/// M41 task 8: placeholders never play. Even a media placeholder (a video, which
/// would play by itself) is not copied onto a using slide, a trigger naming a
/// placeholder does not copy either, and the resolved course validates cleanly.
#[test]
fn placeholders_never_play_and_never_move_onto_slides() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    let mut vid = object(json!({
        "id": "ph_media",
        "kind": {"type": "video", "src": "assets/clip.mp4"},
        "frame": {"x": 0.0, "y": 0.0, "w": 320.0, "h": 180.0}
    }));
    vid.placeholder = Some(crate::PlaceholderKind::Media);
    // A playing object alongside, so resolution runs.
    c.masters[m].objects = vec![vid, button("b")];
    c.masters[m].triggers.push(
        serde_json::from_value(json!({
            "when": {"event": "click", "object": "ph_media"},
            "action": {"action": "set_variable", "variable": "V", "value": true}
        }))
        .expect("trigger"),
    );
    use_master(&mut c, 0, "m1");
    // The authored course is invalid (trigger names a placeholder), but the
    // resolved play course drops it and keeps only the playing button copy.
    let p = c.for_play();
    let ids: Vec<&str> = p.scenes[0].slides[0]
        .objects
        .iter()
        .map(|o| o.id.as_str())
        .collect();
    assert_eq!(ids, ["b"], "the placeholder stays on the master only");
    assert!(p.scenes[0].slides[0].triggers.is_empty());
    let master_ids: Vec<&str> = p.masters[0].objects.iter().map(|o| o.id.as_str()).collect();
    assert_eq!(master_ids, ["ph_media"]);
    assert!(errors(&p).is_empty(), "{:?}", errors(&p));
}

/// M41 task 8: `Course::master_used` counts scene slides, bank slides and
/// templates (what `master.delete_unused` keeps).
#[test]
fn master_used_counts_scene_bank_and_template_slides() {
    let mut c = hello();
    let m = with_master(&mut c, "m1");
    c.masters[m].objects.clear();
    assert!(!c.master_used("m1"));
    c.scenes[0].slides[0].master = Some("m1".into());
    assert!(c.master_used("m1"));

    let mut c = hello();
    let _ = with_master(&mut c, "m1");
    let mut template = c.scenes[0].slides[0].clone();
    template.id = "tpl".into();
    template.master = Some("m1".into());
    c.templates.push(template);
    assert!(c.master_used("m1"));

    let mut c = hello();
    let _ = with_master(&mut c, "m1");
    let mut bank_slide = c.scenes[0].slides[0].clone();
    bank_slide.id = "bank_q".into();
    bank_slide.master = Some("m1".into());
    c.banks.push(crate::QuestionBank {
        id: "bank1".into(),
        title: "Bank".into(),
        slides: vec![bank_slide],
    });
    assert!(c.master_used("m1"));
}

#[test]
fn templates_are_validated_for_preserve_and_placeholders() {
    // `preserve` is master-only, and placeholders live only on a master:
    // templates get the same errors slides get.
    let mut c = hello();
    let mut preserved = c.scenes[0].slides[0].clone();
    preserved.id = "tpl_preserve".into();
    preserved.preserve = true;
    c.templates.push(preserved);
    let mut with_ph = c.scenes[0].slides[0].clone();
    with_ph.id = "tpl_ph".into();
    let mut ph = text("ph");
    ph.placeholder = Some(crate::PlaceholderKind::Text);
    with_ph.objects.push(ph);
    let mut layer_ph = text("ph_layer");
    layer_ph.placeholder = Some(crate::PlaceholderKind::Picture);
    if let Some(layer) = with_ph.layers.first_mut() {
        layer.objects.push(layer_ph);
    }
    c.templates.push(with_ph);
    let errors = c.validate();
    assert!(
        errors
            .iter()
            .any(|i| i.path.contains("/templates/0/preserve")),
        "{errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|i| i.path.contains("/templates/1/objects/4/placeholder")
                || (i.path.contains("/templates/1/") && i.message.contains("placeholder"))),
        "{errors:?}"
    );
    assert!(
        errors.iter().any(|i| i.path.contains("/layers/")
            && i.path.contains("/objects/")
            && i.message.contains("placeholder")),
        "{errors:?}"
    );
}
