//! Animation and Transition settings panels (M42 step 5).

use crate::dock::Panel;
use crate::panels;
use crate::ribbon::spec::{Action, UiAction, tab};
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

fn harness() -> TestHarness {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    let mut h = TestHarness::new(Course::from_json(&json).expect("valid course"));
    h.editor.selection.slide = "s-intro".into();
    h.editor.selection.set_many(["title"]);
    h.editor.ui.dock.enabled = true;
    for _ in 0..3 {
        h.idle_frame();
    }
    h
}

fn launcher(tab_id: &str, group: &str) -> Option<Action> {
    tab(tab_id)
        .and_then(|t| t.groups.iter().find(|g| g.id == group))
        .and_then(|g| g.launcher)
}

#[test]
fn the_launchers_open_the_two_panels() {
    for group in [
        "animations.advanced",
        "animations.entrance",
        "animations.exit",
        "animations.emphasis",
        "animations.motion",
    ] {
        assert_eq!(
            launcher("animations", group),
            Some(Action::Ui(UiAction::PanelAt(Panel::Animation, None))),
            "{group}"
        );
    }
    assert_eq!(
        launcher("transitions", "transitions.timing"),
        Some(Action::Ui(UiAction::PanelAt(Panel::Transition, None)))
    );
}

#[test]
fn the_animation_panel_opens_and_shows_the_object_cards() {
    let mut h = harness();
    panels::open_at(&mut h.editor, Panel::Animation, None);
    for _ in 0..3 {
        h.idle_frame();
    }
    let rect = h.editor.ui.dock.rect(Panel::Animation).expect("drawn");
    assert!(h.find_text_in("Animations", rect).is_some());
    assert!(h.find_text_in("Entrance animation", rect).is_some());
    assert!(h.find_text_in("Exit animation", rect).is_some());
    // The slide's transition is the other panel's.
    assert!(h.find_text_in("Transition", rect).is_none());
    assert_eq!(h.editor.undo_len_for_test(), 0);
}

#[test]
fn the_transition_panel_opens_and_sets_the_transition_like_the_inspector() {
    let mut h = harness();
    panels::open_at(&mut h.editor, Panel::Transition, None);
    for _ in 0..3 {
        h.idle_frame();
    }
    let rect = h.editor.ui.dock.rect(Panel::Transition).expect("drawn");
    assert!(h.find_text_in("Effect", rect).is_some());
    assert!(h.find_text_in("Animations", rect).is_none());
    // Pick Fade from the panel's Effect list: the same transition command the inspector runs.
    let effect = h.find_text_in("Effect", rect).expect("Effect row");
    h.click_at(effect + egui::vec2(140.0, 0.0));
    for _ in 0..2 {
        h.idle_frame();
    }
    let fade = h.find_text("Fade").expect("Fade in the list");
    h.click_at(fade);
    for _ in 0..3 {
        h.idle_frame();
    }
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    let transition = slide.transition.as_ref().expect("a transition is set");
    assert_eq!(
        serde_json::to_value(transition).expect("json")["type"],
        "fade"
    );
    assert_eq!(h.editor.undo_len_for_test(), 1);
}

#[test]
fn both_panels_are_in_view_panels_and_close() {
    let mut h = harness();
    assert!(Panel::ALL.contains(&Panel::Animation));
    assert!(Panel::ALL.contains(&Panel::Transition));
    panels::open_at(&mut h.editor, Panel::Animation, None);
    assert!(panels::is_shown(&h.editor, Panel::Animation));
    panels::close(&mut h.editor, Panel::Animation);
    assert!(!panels::is_shown(&h.editor, Panel::Animation));
}

#[test]
fn with_docking_off_the_launcher_floats_the_panel() {
    let mut h = harness();
    h.editor.ui.dock.enabled = false;
    h.idle_frame();
    panels::open_at(&mut h.editor, Panel::Transition, None);
    h.idle_frame();
    assert!(panels::is_shown(&h.editor, Panel::Transition));
}
