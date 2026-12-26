//! M76: the Triggers and States panels work in Master view, and the preview "Why?" links map
//! back to the authored owner of a trigger (a master or a slide).

use crate::BottomTab;
use crate::preview_why::{TriggerLink, authored_trigger_link};
use crate::test_harness::TestHarness;
use crate::triggers::{ActionTag, EventKindTag};
use coursecraft_course::Course;
use egui::{Key, Modifiers};

const COURSE_JSON: &str = r##"{
    "schema_version": 1,
    "id": "m76-panels",
    "title": "M76 panels",
    "slide_size": { "w": 1280, "h": 720 },
    "scenes": [{
        "id": "sc-1",
        "title": "Main",
        "slides": [{
            "id": "s-1",
            "title": "Slide 1",
            "duration_ms": 5000,
            "master": "m-1",
            "objects": [{
                "id": "slide-btn",
                "name": "Slide button",
                "kind": { "type": "button", "label": "Go" },
                "frame": { "x": 10, "y": 10, "w": 100, "h": 40 }
            }],
            "triggers": [
                { "when": { "event": "timeline_starts" },
                  "action": { "action": "set_variable", "variable": "Score", "op": "assign", "value": 2 } },
                { "when": { "event": "click", "object": "slide-btn" },
                  "action": { "action": "set_variable", "variable": "Score", "op": "assign", "value": 3 } }
            ]
        }]
    }],
    "variables": [{ "name": "Score", "value": 0 }],
    "masters": [{
        "id": "m-1",
        "title": "Master",
        "duration_ms": 5000,
        "objects": [{
            "id": "master-btn",
            "name": "Master button",
            "kind": { "type": "button", "label": "Menu" },
            "frame": { "x": 20, "y": 20, "w": 100, "h": 40 }
        }],
        "triggers": [
            { "when": { "event": "timeline_starts" },
              "action": { "action": "set_variable", "variable": "Score", "op": "assign", "value": 1 } }
        ]
    }]
}"##;

fn course() -> Course {
    Course::from_json(COURSE_JSON).expect("valid course")
}

/// Master view on `m-1`, master has no trigger yet when `clear` is set.
fn master_view_harness(clear: bool) -> TestHarness {
    let mut c = course();
    if clear {
        c.masters[0].triggers.clear();
    }
    let mut h = TestHarness::new(c);
    h.editor.enter_master_view();
    h.idle_frame();
    h
}

#[test]
fn master_view_shows_triggers_panel_and_adds_a_trigger() {
    let mut h = master_view_harness(true);
    assert_eq!(h.editor.selection.slide, "m-1");
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("Slide masters have no triggers.").is_none());
    let add = h.find_text("+ Add trigger").expect("add trigger button");
    h.click_at(add);
    {
        let form = h.editor.ui.trigger_form.as_mut().expect("form opens");
        assert_eq!(form.owner_slide, "m-1");
        form.event_tag = EventKindTag::Click;
        form.event_object = "master-btn".to_owned();
        form.action_tag = ActionTag::ChangeState;
        form.change_state_object = "master-btn".to_owned();
        form.change_state_state = "hidden".to_owned();
    }
    h.press(Key::Enter, Modifiers::COMMAND);
    h.idle_frame();
    assert!(h.editor.ui.trigger_form.is_none(), "form committed");
    assert_eq!(h.editor.session.course.masters[0].triggers.len(), 1);
    assert!(
        h.editor
            .session
            .course
            .slide("s-1")
            .is_some_and(|s| s.triggers.len() == 2)
    );
}

#[test]
fn master_view_keeps_the_triggers_tab_and_lists_master_triggers() {
    let mut h = master_view_harness(false);
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.bottom_tab, BottomTab::Triggers, "not reset");
    assert!(h.find_text("Slide masters have no triggers.").is_none());
    assert!(h.find_text("+ Add trigger").is_some());
}

#[test]
fn master_view_states_tab_is_available() {
    let mut h = master_view_harness(false);
    h.editor.selection.object = Some("master-btn".to_owned());
    h.editor.ui.bottom_tab = BottomTab::States;
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.bottom_tab, BottomTab::States, "not reset");
    assert!(h.find_text("Slide masters have no states.").is_none());
    assert!(
        h.editor.ui.timeline.tab_rects.contains_key("States"),
        "States tab drawn in the strip"
    );
}

#[test]
fn master_view_tab_strip_offers_states_and_triggers_but_no_question() {
    let mut h = master_view_harness(false);
    h.editor.ui.dock.enabled = false;
    h.idle_frame();
    h.idle_frame();
    let tabs = &h.editor.ui.timeline.tab_rects;
    assert!(tabs.contains_key("States"));
    assert!(tabs.contains_key("Triggers"));
    assert!(tabs.contains_key("Variables"));
    assert!(!tabs.contains_key("Question"));
}

#[test]
fn master_trigger_target_list_has_only_master_objects() {
    let mut h = master_view_harness(true);
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();
    let add = h.find_text("+ Add trigger").expect("add trigger button");
    h.click_at(add);
    h.idle_frame();
    h.idle_frame();
    let form = h.editor.ui.trigger_form.as_ref().expect("form opens");
    assert_eq!(form.owner_slide, "m-1");
    assert_eq!(form.event_object, "", "nothing is chosen for the author");
    let master_slide = h.editor.session.course.slide("m-1").expect("master");
    let offered: Vec<String> = crate::triggers_inline::collect_object_choices(
        master_slide,
        &h.editor.session.course,
        crate::triggers_inline::ObjectFilter::AllWithGroups,
    )
    .into_iter()
    .map(|(id, _)| id)
    .collect();
    assert!(offered.contains(&"master-btn".to_owned()), "{offered:?}");
    assert!(!offered.contains(&"slide-btn".to_owned()), "{offered:?}");
    let master = h.editor.session.course.slide("m-1").expect("master");
    assert!(master.layers.is_empty(), "no layer actions to offer");
    assert!(master.objects.iter().all(|o| o.id != "slide-btn"));
    let master_actions = ActionTag::options(true);
    assert!(!master_actions.contains(&ActionTag::ShowLayer));
    assert!(!master_actions.contains(&ActionTag::HideLayer));
    assert!(ActionTag::options(false).contains(&ActionTag::ShowLayer));
    assert_eq!(master_actions.len(), ActionTag::ALL.len() - 2);
}

fn link(slide: &str, object: Option<&str>, index: usize) -> TriggerLink {
    TriggerLink {
        slide_id: slide.to_owned(),
        layer_id: None,
        object_id: object.map(str::to_owned),
        trigger_index: index,
    }
}

#[test]
fn why_link_on_a_resolved_slide_maps_to_the_authored_slide_trigger() {
    let c = course();
    // The resolved slide is [master trigger 0, slide trigger 0, slide trigger 1].
    let l = authored_trigger_link(&c, &link("s-1", None, 2));
    assert_eq!(l.slide_id, "s-1");
    assert_eq!(l.trigger_index, 1);
    let l = authored_trigger_link(&c, &link("s-1", None, 1));
    assert_eq!((l.slide_id.as_str(), l.trigger_index), ("s-1", 0));
}

#[test]
fn why_link_on_a_master_trigger_maps_to_the_master() {
    let c = course();
    let l = authored_trigger_link(&c, &link("s-1", None, 0));
    assert_eq!(l.slide_id, "m-1");
    assert_eq!(l.trigger_index, 0);
}

#[test]
fn why_link_is_unchanged_when_the_slide_has_no_master_triggers() {
    let mut c = course();
    c.masters[0].triggers.clear();
    let l = authored_trigger_link(&c, &link("s-1", None, 1));
    assert_eq!((l.slide_id.as_str(), l.trigger_index), ("s-1", 1));
}

#[test]
fn why_link_to_a_layer_trigger_is_unchanged() {
    let c = course();
    let mut l = link("s-1", None, 0);
    l.layer_id = Some("lay".to_owned());
    let mapped = authored_trigger_link(&c, &l);
    assert_eq!(mapped, l);
}

#[test]
fn opening_a_slide_trigger_link_selects_the_right_authored_object() {
    let mut h = TestHarness::new(course());
    // A click trigger carries its object; a timeline trigger carries none and is looked up.
    let slide_trigger = link("s-1", None, 2);
    h.editor.open_trigger_link(&slide_trigger);
    assert_eq!(h.editor.selection.slide, "s-1");
    assert!(!h.editor.ui.master_view);
    assert_eq!(h.editor.selection.object.as_deref(), Some("slide-btn"));
}

#[test]
fn opening_a_master_trigger_link_switches_to_master_view() {
    let mut h = TestHarness::new(course());
    h.editor.open_trigger_link(&link("s-1", None, 0));
    assert!(h.editor.ui.master_view);
    assert_eq!(h.editor.selection.slide, "m-1");
    assert_eq!(h.editor.ui.bottom_tab, BottomTab::Triggers);
    assert_eq!(h.editor.ui.master_view_return_slide.as_deref(), Some("s-1"));
}

#[test]
fn master_trigger_form_resets_a_layer_action() {
    let mut h = master_view_harness(true);
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    h.idle_frame();
    let add = h.find_text("+ Add trigger").expect("add trigger button");
    h.click_at(add);
    h.editor.ui.trigger_form.as_mut().expect("form").action_tag = ActionTag::ShowLayer;
    h.idle_frame();
    h.idle_frame();
    let tag = h.editor.ui.trigger_form.as_ref().expect("form").action_tag;
    assert!(!matches!(tag, ActionTag::ShowLayer | ActionTag::HideLayer));
}

#[test]
fn why_link_skips_a_master_lightbox_of_the_slide_itself() {
    let mut c = course();
    let mut lightbox = c.masters[0].triggers[0].clone();
    lightbox.action = coursecraft_course::Action::LightboxSlide {
        slide: "s-1".to_owned(),
    };
    c.masters[0].triggers.insert(0, lightbox);
    // The resolved s-1 is [master trigger 1, slide trigger 0, slide trigger 1].
    let l = authored_trigger_link(&c, &link("s-1", None, 0));
    assert_eq!((l.slide_id.as_str(), l.trigger_index), ("m-1", 1));
    let l = authored_trigger_link(&c, &link("s-1", None, 1));
    assert_eq!((l.slide_id.as_str(), l.trigger_index), ("s-1", 0));
}
