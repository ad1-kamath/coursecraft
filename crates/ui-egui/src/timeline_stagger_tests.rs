//! Tests for the One after another dialog, its timeline menu entry and ribbon control.

use crate::test_harness::TestHarness;
use crate::timeline_stagger::{apply_stagger_dialog, open_stagger_dialog};
use coursecraft_course::Course;
use coursecraft_engine::timing::StaggerOrder;
use egui::{Key, Modifiers};

fn course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "stagger-ui",
        "title": "Stagger UI",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene",
            "title": "Scene",
            "slides": [{
                "id": "s1",
                "title": "Slide",
                "duration_ms": 4000,
                "objects": [
                    {
                        "id": "a", "name": "Alpha",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233" },
                        "frame": { "x": 40, "y": 100, "w": 100, "h": 60 },
                        "timing": { "start_ms": 0, "end_ms": 500 }
                    },
                    {
                        "id": "b", "name": "Beta",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#445566" },
                        "frame": { "x": 300, "y": 100, "w": 100, "h": 60 },
                        "timing": { "start_ms": 0, "end_ms": 500 }
                    },
                    {
                        "id": "c", "name": "Gamma",
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#778899" },
                        "frame": { "x": 40, "y": 20, "w": 100, "h": 60 },
                        "timing": { "start_ms": 0, "end_ms": 500 }
                    },
                    {
                        "id": "locked", "name": "Locked", "locked": true,
                        "kind": { "type": "shape", "shape": "rectangle", "fill": "#AABBCC" },
                        "frame": { "x": 300, "y": 20, "w": 100, "h": 60 },
                        "timing": { "start_ms": 0, "end_ms": 500 }
                    }
                ]
            }]
        }]
    }))
    .expect("stagger course")
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new(course());
    h.editor
        .set_timeline_playback(crate::timeline_playback::TimelinePlayback::with_backend(
            Box::new(Box::new(coursecraft_playback::NullBackend::new())
                as Box<dyn coursecraft_playback::MediaBackend>),
        ));
    h.editor.selection.slide = "s1".into();
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.idle_frame();
    h.idle_frame();
    h
}

fn timing_of(h: &TestHarness, id: &str) -> coursecraft_course::Timing {
    h.editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(id)
        .unwrap()
        .0
        .timing
}

fn entrance_of(h: &TestHarness, id: &str) -> Option<String> {
    h.editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object(id)
        .unwrap()
        .0
        .entrance
        .as_ref()
        .map(|a| a.effect.id.clone())
}

#[test]
fn dialog_defaults_apply_in_selected_order_as_one_undo_step() {
    let mut h = harness();
    h.editor.selection.set_many(["b", "a"]);
    open_stagger_dialog(&mut h.editor);
    let dialog = h.editor.ui.timeline.stagger_dialog.clone().expect("open");
    assert_eq!(dialog.gap, "0.5");
    assert_eq!(dialog.order, StaggerOrder::Given);
    assert!(!dialog.add_fade);
    h.idle_frame();
    for label in [
        "One after another",
        "Time between them",
        "Order I selected them",
        "Top to bottom, as you read",
        "Back to front",
        "Give those without one an entrance: Fade",
        "Order and start times",
        "Apply",
    ] {
        assert!(h.find_text(label).is_some(), "dialog shows {label}");
    }
    let before = h.editor.session.course.clone();
    let history = h.editor.undo_len_for_test();
    assert!(apply_stagger_dialog(&mut h.editor));
    // Click order: b first, then a half a second later.
    assert_eq!(timing_of(&h, "b").start_ms, 0);
    assert_eq!(timing_of(&h, "a").start_ms, 500);
    assert_eq!(h.editor.undo_len_for_test(), history + 1);
    assert!(h.editor.ui.timeline.stagger_dialog.is_none());
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn dialog_order_gap_and_fade_controls_change_preview_and_apply() {
    let mut h = harness();
    h.editor.selection.set_many(["a", "b", "c"]);
    open_stagger_dialog(&mut h.editor);
    h.idle_frame();
    // Change the reading order by clicking its choice.
    h.idle_frame();
    h.idle_frame();
    let layout = h
        .find_text_last("Top to bottom, as you read")
        .expect("layout choice");
    h.click_at(layout);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.stagger_dialog.as_ref().unwrap().order,
        StaggerOrder::Layout
    );
    // Change the gap in seconds.
    let field = h.find_text("0.5").expect("gap field");
    h.click_at(field);
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("1");
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.stagger_dialog.as_ref().unwrap().gap,
        "1"
    );
    // Preview shows the new order and times before applying.
    assert!(
        h.find_text("0:01.0").is_some(),
        "preview shows the new gap time"
    );
    assert!(
        h.find_text("0:02.0").is_some(),
        "preview shows the second gap time"
    );
    let fade = h
        .find_text_last("Give those without one an entrance: Fade")
        .expect("fade checkbox");
    h.click_at(fade);
    h.idle_frame();
    assert!(
        h.editor
            .ui
            .timeline
            .stagger_dialog
            .as_ref()
            .unwrap()
            .add_fade
    );
    let before = h.editor.session.course.clone();
    let history = h.editor.undo_len_for_test();
    let apply = h.find_text_last("Apply").expect("Apply button");
    h.click_at(apply);
    h.idle_frame();
    // Reading order: c (top), a (left), b (right), one second apart.
    assert_eq!(timing_of(&h, "c").start_ms, 0);
    assert_eq!(timing_of(&h, "a").start_ms, 1000);
    assert_eq!(timing_of(&h, "b").start_ms, 2000);
    assert_eq!(entrance_of(&h, "a").as_deref(), Some("fade"));
    assert_eq!(entrance_of(&h, "b").as_deref(), Some("fade"));
    assert_eq!(entrance_of(&h, "c").as_deref(), Some("fade"));
    assert_eq!(h.editor.undo_len_for_test(), history + 1);
    assert!(h.editor.ui.timeline.stagger_dialog.is_none());
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn dialog_fade_skips_objects_that_already_have_an_entrance_and_locked_ones() {
    let mut h = harness();
    h.editor.run(
        "object.set_animation",
        serde_json::json!({
            "slide": "s1", "object": "a", "which": "entrance",
            "animation": { "effect": { "type": "fly_in" }, "duration_ms": 700 }
        }),
    );
    h.editor.selection.set_many(["a", "b", "locked"]);
    open_stagger_dialog(&mut h.editor);
    h.editor
        .ui
        .timeline
        .stagger_dialog
        .as_mut()
        .unwrap()
        .add_fade = true;
    h.idle_frame();
    assert!(h.find_text("Locked objects stay where they are.").is_some());
    let before = h.editor.session.course.clone();
    let history = h.editor.undo_len_for_test();
    assert!(apply_stagger_dialog(&mut h.editor));
    assert_eq!(entrance_of(&h, "a").as_deref(), Some("fly_in"));
    assert_eq!(entrance_of(&h, "b").as_deref(), Some("fade"));
    assert_eq!(entrance_of(&h, "locked"), None);
    assert_eq!(h.editor.undo_len_for_test(), history + 1);
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn dialog_fade_applies_in_one_step_even_when_no_time_moves() {
    let mut h = harness();
    h.editor.selection.set_many(["a", "b"]);
    open_stagger_dialog(&mut h.editor);
    {
        let dialog = h.editor.ui.timeline.stagger_dialog.as_mut().unwrap();
        dialog.gap = "0".into();
        dialog.add_fade = true;
    }
    let before = h.editor.session.course.clone();
    let history = h.editor.undo_len_for_test();
    assert!(apply_stagger_dialog(&mut h.editor));
    assert_eq!(timing_of(&h, "a").start_ms, 0);
    assert_eq!(timing_of(&h, "b").start_ms, 0);
    assert_eq!(entrance_of(&h, "a").as_deref(), Some("fade"));
    assert_eq!(entrance_of(&h, "b").as_deref(), Some("fade"));
    assert_eq!(h.editor.undo_len_for_test(), history + 1);
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn timeline_menu_lists_one_after_another_and_disables_it_below_two_items() {
    let mut h = harness();
    h.editor.selection.set_many(["a"]);
    h.idle_frame();
    let row = h
        .editor
        .ui
        .timeline
        .object_row_rects
        .get("a")
        .copied()
        .expect("row");
    h.right_click_at(row.center());
    h.idle_frame();
    let entry = h.find_text("One after another…").expect("menu entry");
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.disabled && w.label.as_deref() == Some("One after another…")),
        "menu entry is disabled with one item selected"
    );
    h.click_at(entry);
    h.idle_frame();
    assert!(h.editor.ui.timeline.stagger_dialog.is_none());

    h.press(Key::Escape, Modifiers::NONE);
    h.editor.selection.set_many(["a", "b"]);
    h.idle_frame();
    h.right_click_at(row.center());
    h.idle_frame();
    let entry = h.find_text("One after another…").expect("menu entry");
    h.click_at(entry);
    h.idle_frame();
    assert!(h.editor.ui.timeline.stagger_dialog.is_some());
}

#[test]
fn ribbon_control_is_on_the_animations_tab_and_opens_the_dialog() {
    let mut h = TestHarness::new_with_size(course(), (1600.0, 900.0));
    h.editor.selection.slide = "s1".into();
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.idle_frame();
    h.idle_frame();
    h.editor.ui.ribbon.visible = true;
    h.editor.ui.ribbon.tab = "animations";
    h.editor.selection.set_many(["a"]);
    h.idle_frame();
    let item = crate::ribbon::spec::all_items()
        .find(|item| item.id == "animations.stagger")
        .expect("animations.stagger in spec");
    assert_eq!(
        crate::ribbon::availability(
            &h.editor,
            crate::ribbon::spec::Action::Ui(crate::ribbon::spec::UiAction::Stagger),
            None,
        ),
        Err("Select two or more objects first".to_owned())
    );
    assert!(item.label.contains("One after another"));
    h.idle_frame();
    h.idle_frame();
    let pos = h
        .find_text("One after\nanother…")
        .or_else(|| h.find_text(item.label))
        .expect("ribbon control drawn");
    h.click_at(pos);
    h.idle_frame();
    assert!(h.editor.ui.timeline.stagger_dialog.is_none());

    h.editor.selection.set_many(["a", "b"]);
    h.idle_frame();
    assert_eq!(
        crate::ribbon::availability(
            &h.editor,
            crate::ribbon::spec::Action::Ui(crate::ribbon::spec::UiAction::Stagger),
            None,
        ),
        Ok(())
    );
    h.idle_frame();
    let pos = h
        .find_text("One after\nanother…")
        .or_else(|| h.find_text(item.label))
        .expect("ribbon control drawn with a selection");
    h.click_at(pos);
    h.idle_frame();
    assert!(h.editor.ui.timeline.stagger_dialog.is_some());
}
