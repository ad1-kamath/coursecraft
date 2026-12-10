//! M88: slide layouts inside masters (a master whose `master` names a top-level parent).

use serde_json::json;

use crate::{Color, Course, Object, Severity, Slide, Trigger};

const HELLO: &str = include_str!("../../../../examples/hello-course/course.json");

fn object(v: serde_json::Value) -> Object {
    let mut full = json!({"frame": {"x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0},
        "kind": {"type": "text", "text": "x"}});
    if let Some(over) = v.as_object() {
        for (k, val) in over {
            full[k] = val.clone();
        }
    }
    serde_json::from_value(full).expect("object json")
}

fn text(id: &str) -> Object {
    object(json!({"id": id}))
}

fn button(id: &str) -> Object {
    object(json!({"id": id, "kind": {"type": "button", "label": "Go"}}))
}

fn trigger(id: &str) -> Trigger {
    serde_json::from_value(json!({
        "when": {"event": "timeline_starts"},
        "action": {"action": "set_variable", "variable": id, "value": true}
    }))
    .expect("trigger json")
}

fn master(c: &mut Course, id: &str, parent: Option<&str>) -> usize {
    let mut m: Slide = c.scenes[0].slides[0].clone();
    m.id = id.into();
    m.triggers.clear();
    m.layers.clear();
    m.question = None;
    m.objects.clear();
    m.groups.clear();
    m.background = None;
    m.master = parent.map(str::to_owned);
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

fn ids(s: &Slide) -> Vec<&str> {
    s.objects.iter().map(|o| o.id.as_str()).collect()
}

/// parent "p" with layout "l".
fn family() -> Course {
    let mut c = hello();
    master(&mut c, "p", None);
    master(&mut c, "l", Some("p"));
    c
}

#[test]
fn chain_is_parent_then_layout_and_one_level_only() {
    let mut c = family();
    let chain: Vec<&str> = c.master_chain("l").iter().map(|m| m.id.as_str()).collect();
    assert_eq!(chain, ["p", "l"]);
    assert!(c.is_layout("l") && !c.is_layout("p"));
    assert_eq!(c.layouts_of("p").count(), 1);
    // A layout under a layout is not one level: the deeper link is ignored.
    master(&mut c, "deep", Some("l"));
    assert!(!c.is_layout("deep"));
    let chain: Vec<&str> = c
        .master_chain("deep")
        .iter()
        .map(|m| m.id.as_str())
        .collect();
    assert_eq!(chain, ["deep"]);
    // The middle one is a parent with a parent of its own: no longer a valid layout either.
    assert_eq!(c.layouts_of("l").count(), 0);
}

#[test]
fn cycles_and_self_links_resolve_without_looping() {
    let mut c = hello();
    master(&mut c, "a", Some("b"));
    master(&mut c, "b", Some("a"));
    master(&mut c, "s", Some("s"));
    master(&mut c, "gone", Some("nowhere"));
    for id in ["a", "b", "s", "gone"] {
        let chain = c.master_chain(id);
        assert_eq!(chain.len(), 1, "{id}");
        assert_eq!(chain[0].id, id);
        assert!(!c.is_layout(id));
    }
    use_master(&mut c, 0, "a");
    c.masters[0].objects.push(button("ba"));
    c.masters[1].objects.push(button("bb"));
    // Resolution terminates and only the named master plays.
    let p = c.for_play();
    assert_eq!(ids(&p.scenes[0].slides[0]), ["ba"]);
    let issues = c.validate();
    for path in [
        "/masters/0/master",
        "/masters/1/master",
        "/masters/2/master",
        "/masters/3/master",
    ] {
        assert!(
            issues
                .iter()
                .any(|i| i.severity == Severity::Warning && i.path == path),
            "warning at {path}: {issues:?}"
        );
    }
    assert!(
        issues.iter().all(|i| i.severity != Severity::Error),
        "{issues:?}"
    );
}

#[test]
fn deep_chain_warns_on_the_deeper_link_only() {
    let mut c = family();
    master(&mut c, "deep", Some("l"));
    let issues = c.validate();
    let warns: Vec<&str> = issues
        .iter()
        .filter(|i| i.severity == Severity::Warning && i.path.ends_with("/master"))
        .map(|i| i.path.as_str())
        .collect();
    assert_eq!(warns, ["/masters/2/master"], "{issues:?}");
}

#[test]
fn valid_layout_has_no_link_warning() {
    let c = family();
    assert!(
        c.validate()
            .iter()
            .all(|i| !(i.severity == Severity::Warning && i.path.ends_with("/master"))),
        "{:?}",
        c.validate()
    );
}

#[test]
fn shared_object_id_between_layout_and_parent_warns() {
    let mut c = family();
    c.masters[0].objects.push(text("same"));
    c.masters[1].objects.push(text("same"));
    let issues = c.validate();
    assert!(issues.iter().any(|i| i.severity == Severity::Warning
        && i.message.contains("both have an object or group \"same\"")));
}

#[test]
fn playing_objects_come_from_parent_then_layout() {
    let mut c = family();
    c.masters[0].objects = vec![text("static_p"), button("bp")];
    c.masters[1].objects = vec![text("static_l"), button("bl")];
    use_master(&mut c, 0, "l");
    c.scenes[0].slides[0].objects.push(text("background-0"));
    c.scenes[0].slides[0].objects.push(text("own"));
    let p = c.for_play();
    // Parent under layout under the slide's own objects (background stays first).
    assert_eq!(
        ids(&p.scenes[0].slides[0]),
        ["background-0", "bp", "bl", "own"]
    );
    // Static objects stay on their masters for drawing.
    assert_eq!(ids(&p.masters[0]), ["static_p"]);
    assert_eq!(ids(&p.masters[1]), ["static_l"]);
}

#[test]
fn triggers_come_from_parent_first_then_layout_then_slide() {
    let mut c = family();
    c.masters[0].triggers.push(trigger("P"));
    c.masters[1].triggers.push(trigger("L"));
    use_master(&mut c, 0, "l");
    c.scenes[0].slides[0].triggers.push(trigger("S"));
    let p = c.for_play();
    assert_eq!(
        p.scenes[0].slides[0].triggers,
        vec![trigger("P"), trigger("L"), trigger("S")]
    );
    assert!(p.masters.iter().all(|m| m.triggers.is_empty()));
}

#[test]
fn a_slide_on_the_parent_gets_nothing_from_its_layouts() {
    let mut c = family();
    c.masters[0].triggers.push(trigger("P"));
    c.masters[1].triggers.push(trigger("L"));
    use_master(&mut c, 0, "p");
    let p = c.for_play();
    assert_eq!(p.scenes[0].slides[0].triggers, vec![trigger("P")]);
}

#[test]
fn clashing_copied_ids_are_renamed_for_the_parent_copy() {
    let mut c = family();
    c.masters[0].objects = vec![button("go")];
    c.masters[1].objects = vec![button("go")];
    use_master(&mut c, 0, "l");
    let p = c.for_play();
    let got = ids(&p.scenes[0].slides[0]);
    assert_eq!(got.len(), 2);
    assert_ne!(got[0], got[1]);
}

#[test]
fn layout_hide_flag_drops_the_parent_but_slide_flag_drops_both() {
    let mut c = family();
    c.masters[0].objects = vec![button("bp")];
    c.masters[1].objects = vec![button("bl")];
    c.masters[0].triggers.push(trigger("P"));
    c.masters[1].triggers.push(trigger("L"));
    use_master(&mut c, 0, "l");
    c.masters[1].hide_master_graphics = true;
    let p = c.for_play();
    assert_eq!(ids(&p.scenes[0].slides[0]), ["bl"]);
    // Triggers that name no hidden object still play.
    assert_eq!(p.scenes[0].slides[0].triggers.len(), 2);
    assert_eq!(c.slide_masters(&c.scenes[0].slides[0]).len(), 1);

    c.masters[1].hide_master_graphics = false;
    c.scenes[0].slides[0].hide_master_graphics = true;
    let p = c.for_play();
    assert!(ids(&p.scenes[0].slides[0]).is_empty());
    assert!(c.slide_masters(&c.scenes[0].slides[0]).is_empty());
}

#[test]
fn hidden_parent_drops_triggers_that_name_its_objects() {
    let mut c = family();
    c.masters[0].objects = vec![button("bp")];
    let named: Trigger = serde_json::from_value(json!({
        "when": {"event": "click", "object": "bp"},
        "action": {"action": "set_variable", "variable": "V", "value": true}
    }))
    .expect("trigger");
    c.masters[0].triggers = vec![named, trigger("free")];
    use_master(&mut c, 0, "l");
    c.masters[1].hide_master_graphics = true;
    let p = c.for_play();
    assert_eq!(p.scenes[0].slides[0].triggers, vec![trigger("free")]);
    assert_eq!(c.kept_master_triggers(&c.scenes[0].slides[0]).len(), 1);
}

#[test]
fn background_falls_back_slide_then_layout_then_parent_then_theme() {
    let mut c = family();
    use_master(&mut c, 0, "l");
    let theme = c.theme.background.clone();
    assert_eq!(c.slide_background(&c.scenes[0].slides[0]), &theme);
    c.masters[0].background = Some(Color("#111111".into()));
    assert_eq!(c.slide_background(&c.scenes[0].slides[0]).0, "#111111");
    c.masters[1].background = Some(Color("#222222".into()));
    assert_eq!(c.slide_background(&c.scenes[0].slides[0]).0, "#222222");
    c.scenes[0].slides[0].background = Some(Color("#333333".into()));
    assert_eq!(c.slide_background(&c.scenes[0].slides[0]).0, "#333333");
}

#[test]
fn background_fill_falls_back_layout_then_parent_and_a_colour_hides_lower_fills() {
    let mut c = family();
    use_master(&mut c, 0, "l");
    let fill = crate::FillStyle::Linear {
        angle: 0.0,
        stops: Vec::new(),
    };
    c.masters[0].background_fill = Some(fill.clone());
    // The parent's fill shows through a bare layout.
    assert!(c.slide_background_fill(&c.scenes[0].slides[0]).is_some());
    // A colour on the layout hides the parent's fill, like a colour on a slide.
    c.masters[1].background = Some(Color("#222222".into()));
    assert!(c.slide_background_fill(&c.scenes[0].slides[0]).is_none());
    // A layout fill wins over everything below it.
    c.masters[1].background_fill = Some(fill);
    assert!(c.slide_background_fill(&c.scenes[0].slides[0]).is_some());
}

#[test]
fn unused_layout_is_listed_and_a_used_layout_keeps_its_parent() {
    let mut c = family();
    assert_eq!(c.unused_master_ids(), ["p", "l"]);
    use_master(&mut c, 0, "l");
    assert!(c.unused_master_ids().is_empty());
}

#[test]
fn layout_text_and_media_are_walked_like_any_master() {
    let mut c = family();
    c.masters[1].objects.push(object(json!({
        "id": "hello_l", "kind": {"type": "text", "text": "Layout words"}
    })));
    c.masters[1].objects.push(object(json!({
        "id": "pic_l", "kind": {"type": "image", "src": "media/layout.png", "alt": "A layout picture"}
    })));
    let strings = crate::course_strings(&c);
    let item = strings
        .iter()
        .find(|s| s.text == "Layout words")
        .expect("layout text is a string");
    assert!(item.label.starts_with("Layout \""), "{}", item.label);
    assert_eq!(item.location.slide.as_deref(), Some("l"));
    let refs = crate::media_references(&c);
    assert!(
        refs.iter()
            .any(|r| r.src == "media/layout.png" && r.slide.as_deref() == Some("l")),
        "{refs:?}"
    );
}
