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

#[test]
fn dialog_preview_names_plain_and_named_groups_without_raw_ids() {
    let mut h = harness();
    let grouped = h
        .editor
        .run(
            "object.group",
            serde_json::json!({ "slide": "s1", "objects": ["a", "b"] }),
        )
        .expect("group");
    let gid = grouped["group"].as_str().unwrap().to_owned();
    h.editor.selection.set_many(["a", "b", "c"]);
    open_stagger_dialog(&mut h.editor);
    h.idle_frame();
    assert!(
        h.find_text(&gid).is_none(),
        "preview must not show raw group id {gid:?}"
    );
    assert!(
        h.find_text("Group (2)").is_some(),
        "unnamed plain group should show as Group (2)"
    );

    // Give the plain (non-interactive) group a Group record with a name and reopen.
    h.editor.ui.timeline.stagger_dialog = None;
    h.editor
        .run(
            "object.set_animation",
            serde_json::json!({
                "slide": "s1",
                "object": gid,
                "which": "entrance",
                "animation": { "effect": { "type": "fade" } }
            }),
        )
        .expect("group record");
    h.editor
        .run(
            "group.update",
            serde_json::json!({ "slide": "s1", "group": gid, "name": "Callout" }),
        )
        .expect("rename group");
    open_stagger_dialog(&mut h.editor);
    h.idle_frame();
    assert!(
        h.find_text(&gid).is_none(),
        "preview must not show raw group id after rename"
    );
    assert!(
        h.find_text("Callout").is_some(),
        "named plain group should show its author name"
    );
}

#[test]
fn additive_clicking_a_group_preserves_selection_click_order() {
    let mut h = harness();
    h.editor.run(
        "object.group",
        serde_json::json!({ "slide": "s1", "objects": ["a", "b"] }),
    );
    // Click Gamma first, then additive-click the group (Alpha + Beta).
    h.editor.select_object_group("c");
    h.editor.toggle_object_group("a");
    open_stagger_dialog(&mut h.editor);
    assert!(apply_stagger_dialog(&mut h.editor));
    // Gamma was clicked first so it starts at 0; the group starts at 500.
    assert_eq!(timing_of(&h, "c").start_ms, 0);
    assert_eq!(timing_of(&h, "a").start_ms, 500);
    assert_eq!(timing_of(&h, "b").start_ms, 500);
}

#[test]
fn dialog_apply_grows_slide_even_when_only_duration_changes() {
    let mut c = course();
    let slide = &mut c.scenes[0].slides[0];
    slide.duration_ms = 1000;
    slide.objects[0].timing = coursecraft_course::Timing {
        start_ms: 950,
        end_ms: None,
    };
    slide.objects[1].timing = coursecraft_course::Timing {
        start_ms: 950,
        end_ms: None,
    };
    let mut h = TestHarness::new(c);
    h.editor.selection.slide = "s1".into();
    h.editor.selection.set_many(["a", "b"]);
    open_stagger_dialog(&mut h.editor);
    h.editor.ui.timeline.stagger_dialog.as_mut().unwrap().gap = "0".into();
    assert!(apply_stagger_dialog(&mut h.editor));
    assert_eq!(
        h.editor.session.course.slide("s1").unwrap().duration_ms,
        1050
    );
}

#[test]
fn dialog_disables_apply_when_all_selected_objects_are_locked() {
    let mut c = course();
    c.scenes[0].slides[0].objects[0].locked = true;
    c.scenes[0].slides[0].objects[1].locked = true;
    let mut h = TestHarness::new(c);
    h.editor.selection.slide = "s1".into();
    h.editor.selection.set_many(["a", "b"]);
    open_stagger_dialog(&mut h.editor);
    h.idle_frame();
    h.idle_frame();
    assert!(h.find_text("No objects can move.").is_some());
    let apply = h.find_text_last("Apply").expect("Apply button");
    h.click_at(apply);
    h.idle_frame();
    assert!(
        h.editor.ui.timeline.stagger_dialog.is_some(),
        "clicking disabled Apply must keep the dialog open"
    );
    assert!(
        !apply_stagger_dialog(&mut h.editor),
        "apply_stagger_dialog must refuse when no objects can move"
    );
}

#[test]
fn dialog_preview_mirrors_in_rtl_and_keeps_times_visible_with_long_names_on_narrow_window() {
    let mut c = course();
    c.scenes[0].slides[0].objects[0].name =
        "A very long heading text box name that would overflow a small dialog if not truncated"
            .into();
    let mut h = TestHarness::new_with_size(c, (460.0, 520.0));
    h.editor.selection.slide = "s1".into();
    h.editor.selection.set_many(["a", "b"]);
    open_stagger_dialog(&mut h.editor);
    h.idle_frame();
    h.idle_frame();
    let time_pos = h
        .find_text_last("0:00.5")
        .expect("second start time visible");
    let beta_pos = h.find_text_last("Beta").expect("Beta visible");
    assert!(
        time_pos.x > beta_pos.x,
        "in LTR, start time ({time_pos:?}) is to the right of the name ({beta_pos:?})"
    );
    let first_time = h
        .find_text_last("0:00.0")
        .expect("first start time visible");
    assert!(
        (first_time.x - time_pos.x).abs() < 4.0,
        "long name must not push its start time ({first_time:?}) off column ({time_pos:?})"
    );

    // Switch interface to Arabic (RTL): start time moves to the left (trailing) side.
    h.editor.language = "ar".into();
    h.idle_frame();
    h.idle_frame();
    let rtl_time = h.find_text_last("0:00.5").expect("RTL start time visible");
    let rtl_beta = h.find_text_last("Beta").expect("RTL Beta visible");
    assert!(
        (rtl_time.y - rtl_beta.y).abs() < 6.0,
        "start time ({rtl_time:?}) and name ({rtl_beta:?}) share a row"
    );
    assert!(
        rtl_time.x < rtl_beta.x,
        "in RTL, start time ({rtl_time:?}) must be on the trailing (left) side of the name ({rtl_beta:?})"
    );
}

#[test]
fn dialog_applies_stagger_and_fade_to_group_on_layer_in_one_undo_step() {
    let mut h = harness();
    let layer_id = h
        .editor
        .run(
            "layer.add",
            serde_json::json!({ "slide": "s1", "name": "Overlay" }),
        )
        .expect("layer")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for id in ["lx", "ly", "lz"] {
        h.editor
            .run(
                "object.add",
                serde_json::json!({
                    "slide": "s1",
                    "layer": layer_id,
                    "id": id,
                    "kind": { "type": "shape", "shape": "rectangle", "fill": "#224466" },
                    "frame": { "x": 10.0, "y": 10.0, "w": 60.0, "h": 40.0 },
                    "timing": { "start_ms": 0, "end_ms": 500 }
                }),
            )
            .expect("layer object");
    }
    let gid = h
        .editor
        .run(
            "object.group",
            serde_json::json!({ "slide": "s1", "objects": ["lx", "ly"] }),
        )
        .expect("group")["group"]
        .as_str()
        .unwrap()
        .to_owned();
    h.editor.selection.layer = Some(layer_id.clone());
    h.editor.selection.set_many(["lz", "lx", "ly"]);
    open_stagger_dialog(&mut h.editor);
    h.editor
        .ui
        .timeline
        .stagger_dialog
        .as_mut()
        .unwrap()
        .add_fade = true;
    let before = h.editor.session.course.clone();
    let history = h.editor.undo_len_for_test();
    assert!(apply_stagger_dialog(&mut h.editor));
    let layer = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .layer(&layer_id)
        .unwrap();
    assert_eq!(
        layer
            .objects
            .iter()
            .find(|o| o.id == "lz")
            .unwrap()
            .timing
            .start_ms,
        0
    );
    assert_eq!(
        layer
            .objects
            .iter()
            .find(|o| o.id == "lx")
            .unwrap()
            .timing
            .start_ms,
        500
    );
    assert_eq!(
        layer
            .objects
            .iter()
            .find(|o| o.id == "ly")
            .unwrap()
            .timing
            .start_ms,
        500
    );
    assert_eq!(
        layer
            .objects
            .iter()
            .find(|o| o.id == "lz")
            .unwrap()
            .entrance
            .as_ref()
            .map(|a| a.effect.id.as_str()),
        Some("fade")
    );
    assert_eq!(
        layer
            .groups
            .iter()
            .find(|g| g.id == gid)
            .unwrap()
            .entrance
            .as_ref()
            .map(|a| a.effect.id.as_str()),
        Some("fade")
    );
    assert_eq!(h.editor.undo_len_for_test(), history + 1);
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(h.editor.session.course, before);
}

#[test]
fn ribbon_disabled_reason_matches_docs_with_empty_selection() {
    let h = harness();
    assert_eq!(
        crate::ribbon::availability(
            &h.editor,
            crate::ribbon::spec::Action::Ui(crate::ribbon::spec::UiAction::Stagger),
            None,
        ),
        Err("Select two or more objects first".to_owned())
    );
}
