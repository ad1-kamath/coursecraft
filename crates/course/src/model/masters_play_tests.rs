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
