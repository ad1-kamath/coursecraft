//! Animations › Path Options (M42 step 3): enabled state and the command each row sends.

use crate::ribbon::gallery::effect_available;
use crate::ribbon::path_options::{PathOption, available, command, toggle};
use crate::ribbon::spec::EffectOp;
use crate::test_harness::TestHarness;
use coursecraft_course::Course;

fn hello() -> Course {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&json).expect("valid course")
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new(hello());
    h.editor.selection.slide = "s-intro".into();
    h.editor.selection.set_many(["title"]);
    h.idle_frame();
    h
}

fn paths(h: &TestHarness) -> Vec<coursecraft_course::MotionPath> {
    h.editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object("title"))
        .map(|(o, _)| o.motion_paths.clone())
        .expect("object")
}

fn add_path(h: &mut TestHarness) {
    h.editor.run(
        "object.add_motion_path",
        serde_json::json!({"slide": "s-intro", "object": "title"}),
    );
}

#[test]
fn disabled_without_a_motion_path_and_says_why() {
    let h = harness();
    assert_eq!(
        available(&h.editor),
        Err("Select an object with a motion path")
    );
    assert_eq!(
        effect_available(&h.editor, EffectOp::PathOptions),
        Err("Select an object with a motion path")
    );
    assert!(command(&h.editor, PathOption::Reverse, true).is_none());
}

#[test]
fn enabled_with_a_path_and_each_row_sends_its_command() {
    let mut h = harness();
    add_path(&mut h);
    assert_eq!(available(&h.editor), Ok(()));
    let path_id = paths(&h)[0].id.clone();
    for (option, key) in [
        (PathOption::Relative, "relative"),
        (PathOption::Orient, "orient"),
        (PathOption::Reverse, "reverse"),
        (PathOption::PlayBack, "auto_reverse"),
    ] {
        let (id, params) = command(&h.editor, option, true).expect("command");
        assert_eq!(id, "object.update_motion_path");
        assert_eq!(params["slide"], "s-intro");
        assert_eq!(params["object"], "title");
        assert_eq!(params["path"], path_id.as_str());
        assert_eq!(params[key], true);
    }
}

#[test]
fn rows_toggle_the_first_path_only() {
    let mut h = harness();
    add_path(&mut h);
    add_path(&mut h);
    assert_eq!(paths(&h).len(), 2);
    let before = paths(&h);
    toggle(&mut h.editor, PathOption::Reverse);
    toggle(&mut h.editor, PathOption::PlayBack);
    toggle(&mut h.editor, PathOption::Relative);
    let after = paths(&h);
    assert_eq!(after[0].reverse, !before[0].reverse);
    assert_eq!(after[0].auto_reverse, !before[0].auto_reverse);
    assert_eq!(after[0].relative, !before[0].relative);
    assert_eq!(after[1], before[1]);
    toggle(&mut h.editor, PathOption::Reverse);
    assert_eq!(paths(&h)[0].reverse, before[0].reverse);
}

#[test]
fn the_ribbon_has_the_control() {
    let found = crate::ribbon::spec::TABS.iter().any(|tab| {
        tab.groups
            .iter()
            .flat_map(|g| g.items.iter())
            .any(|item| item.id == "animations.path_options")
    });
    assert!(found);
}
