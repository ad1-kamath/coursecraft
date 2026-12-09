//! Tests for timeline Stop, the Timing dialog, and the timing and fit math (M42 steps 1 and 2).

use crate::test_harness::TestHarness;
use crate::timeline_timing::*;
use coursecraft_course::{Course, Timing};

fn hello() -> Course {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&json).expect("valid course")
}

fn t(start: u32, end: Option<u32>) -> Timing {
    Timing {
        start_ms: start,
        end_ms: end,
    }
}

fn items(list: &[Timing]) -> Vec<(String, Timing)> {
    list.iter()
        .enumerate()
        .map(|(i, timing)| (format!("o{i}"), *timing))
        .collect()
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new(hello());
    h.editor
        .set_timeline_playback(crate::timeline_playback::TimelinePlayback::with_backend(
            Box::new(Box::new(coursecraft_playback::NullBackend::new())
                as Box<dyn coursecraft_playback::MediaBackend>),
        ));
    h.editor.selection.slide = "s-intro".into();
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.idle_frame();
    h.idle_frame();
    h
}

fn timing_of(h: &TestHarness, id: &str) -> Timing {
    h.editor
        .session
        .course
        .slide("s-intro")
        .and_then(|s| s.object(id))
        .map(|(o, _)| o.timing)
        .expect("object")
}

#[test]
fn stop_returns_the_playhead_to_where_play_started() {
    let mut h = harness();
    h.editor.ui.timeline.playhead_ms = 1500;
    let play = h.editor.ui.timeline.play_button_rect.expect("play");
    h.click_at(play.center());
    h.idle_frame();
    assert!(h.editor.timeline_playback.is_playing());
    assert_eq!(h.editor.ui.timeline.play_origin_ms, 1500);
    h.editor.ui.timeline.playhead_ms = 3000;
    let stop = h.editor.ui.timeline.stop_button_rect.expect("stop");
    h.click_at(stop.center());
    h.idle_frame();
    assert!(!h.editor.timeline_playback.is_playing());
    assert_eq!(h.editor.ui.timeline.playhead_ms, 1500);
}

#[test]
fn stop_after_pause_goes_back_and_is_then_disabled() {
    let mut h = harness();
    assert_eq!(h.editor.ui.timeline.playhead_ms, 0);
    let play = h.editor.ui.timeline.play_button_rect.expect("play");
    h.click_at(play.center());
    h.idle_frame();
    h.click_at(play.center());
    h.editor.ui.timeline.playhead_ms = 2000;
    h.idle_frame();
    assert!(!h.editor.timeline_playback.is_playing());
    h.editor.stop_timeline_playback(4000);
    assert_eq!(h.editor.ui.timeline.playhead_ms, 0);
    // Nothing plays and the playhead is at the start: Stop does nothing.
    let stop = h.editor.ui.timeline.stop_button_rect.expect("stop");
    h.editor.ui.timeline.playhead_ms = 0;
    h.click_at(stop.center());
    assert_eq!(h.editor.ui.timeline.playhead_ms, 0);
}

#[test]
fn stop_writes_no_undo_entries() {
    let mut h = harness();
    let before = h.editor.undo_len_for_test();
    h.editor.toggle_timeline_playback(4000);
    h.editor.stop_timeline_playback(4000);
    assert_eq!(h.editor.undo_len_for_test(), before);
}

#[test]
fn mixed_selection_shows_empty_fields() {
    let (start, duration, mode) = common_fields(&[t(1000, Some(3000)), t(1000, Some(3000))]);
    assert_eq!(start, Some(1000));
    assert_eq!(duration, Some(2000));
    assert_eq!(mode, Some(EndMode::Custom));
    let (start, duration, mode) = common_fields(&[t(1000, Some(3000)), t(0, None)]);
    assert_eq!((start, duration, mode), (None, None, None));
}

#[test]
fn timing_math_clamps_to_the_slide() {
    let list = items(&[t(0, Some(1000))]);
    let edit = TimingEdit {
        start_ms: Some(3900),
        duration_ms: Some(5000),
        mode: None,
    };
    let plan = plan_timing(&list, 4000, edit, false);
    assert_eq!(plan.owner_ms, None);
    // Start stays 100 ms inside the slide; the end stops at the slide's end.
    assert_eq!(plan.changes[0].1, t(3900, Some(4000)));
    let plan = plan_timing(&list, 4000, edit, true);
    assert_eq!(plan.changes[0].1, t(3900, Some(8900)));
    assert_eq!(plan.owner_ms, Some(8900));
}

#[test]
fn timing_math_survives_hostile_values() {
    let list = items(&[t(u32::MAX, Some(u32::MAX)), t(5, Some(5))]);
    let edit = TimingEdit {
        start_ms: Some(u32::MAX),
        duration_ms: Some(u32::MAX),
        mode: Some(EndMode::Custom),
    };
    for extend in [false, true] {
        let plan = plan_timing(&list, 0, edit, extend);
        for (_, timing) in &plan.changes {
            assert!(timing.start_ms < timing.end_ms.expect("end"));
            assert!(timing.end_ms.expect("end") <= coursecraft_course::MAX_TIMELINE_DURATION_MS);
        }
    }
    let plan = plan_align(&list, 0, u32::MAX, true);
    assert!(
        plan.owner_ms
            .is_none_or(|ms| ms <= coursecraft_course::MAX_TIMELINE_DURATION_MS)
    );
}

#[test]
fn modes_set_show_until_end_and_always() {
    let list = items(&[t(500, Some(900)), t(0, None)]);
    let until = plan_timing(
        &list,
        4000,
        TimingEdit {
            mode: Some(EndMode::UntilEnd),
            ..TimingEdit::default()
        },
        false,
    );
    assert_eq!(until.changes, vec![("o0".to_owned(), t(500, None))]);
    let always = plan_timing(
        &list,
        4000,
        TimingEdit {
            mode: Some(EndMode::Always),
            ..TimingEdit::default()
        },
        false,
    );
    assert_eq!(always.changes, vec![("o0".to_owned(), t(0, None))]);
}

#[test]
fn align_keeps_length_and_cuts_at_the_end() {
    let list = items(&[t(0, Some(1000)), t(200, None)]);
    let plan = plan_align(&list, 4000, 3500, false);
    assert_eq!(plan.changes[0].1, t(3500, Some(4000)));
    assert_eq!(plan.changes[1].1, t(3500, None));
    let plan = plan_align(&list, 4000, 3500, true);
    assert_eq!(plan.changes[0].1, t(3500, Some(4500)));
    assert_eq!(plan.owner_ms, Some(4500));
    // A cue point past the end is cut to the slide.
    let plan = plan_align(&list, 4000, 9000, false);
    assert_eq!(plan.changes[0].1, t(3900, Some(4000)));
}

#[test]
fn fit_uses_ends_media_and_the_last_cue() {
    let item = |timing, media| FitItem {
        timing,
        media_len_ms: media,
    };
    assert_eq!(fit_duration_ms(&[], 0), None);
    assert_eq!(fit_duration_ms(&[item(t(0, None), None)], 9000), None);
    assert_eq!(
        fit_duration_ms(
            &[
                item(t(0, Some(2500)), None),
                item(t(1000, None), Some(2000))
            ],
            0
        ),
        Some(3000)
    );
    assert_eq!(
        fit_duration_ms(&[item(t(0, Some(2500)), None)], 4000),
        Some(4000)
    );
    assert_eq!(
        fit_duration_ms(&[item(t(0, None), Some(u32::MAX))], 0),
        Some(coursecraft_course::MAX_TIMELINE_DURATION_MS)
    );
}

#[test]
fn seconds_fields_parse_and_format() {
    assert_eq!(parse_seconds_field(""), Ok(None));
    assert_eq!(parse_seconds_field(" 1,5 "), Ok(Some(1500)));
    assert_eq!(parse_seconds_field("-3"), Ok(Some(0)));
    assert_eq!(parse_seconds_field("abc"), Err(NotANumber));
    assert_eq!(parse_seconds_field("NaN"), Err(NotANumber));
    assert_eq!(
        parse_seconds_field("1e12"),
        Ok(Some(coursecraft_course::MAX_TIMELINE_DURATION_MS))
    );
    assert_eq!(format_seconds_field(1234), "1.234");
    assert_eq!(format_seconds_field(2000), "2");
}

#[test]
fn timing_dialog_applies_to_every_selected_object_as_one_undo_step() {
    let mut h = harness();
    h.editor.selection.set_many(["title", "btn-start"]);
    let before = h.editor.undo_len_for_test();
    open_timing_dialog(&mut h.editor);
    let dialog = h.editor.ui.timeline.timing_dialog.clone().expect("open");
    assert_eq!(dialog.objects.len(), 2);
    assert_eq!(dialog.start, "", "mixed starts show empty");
    {
        let d = h.editor.ui.timeline.timing_dialog.as_mut().expect("open");
        d.start = "2".into();
        d.duration = "5".into();
        d.extend = true;
    }
    assert!(apply_timing_dialog(&mut h.editor));
    assert_eq!(timing_of(&h, "title"), t(2000, Some(7000)));
    assert_eq!(timing_of(&h, "btn-start"), t(2000, Some(7000)));
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    assert_eq!(slide.duration_ms, 7000, "slide extended");
    assert_eq!(h.editor.undo_len_for_test(), before + 1);
    h.editor.run("edit.undo", serde_json::json!({}));
    assert_eq!(timing_of(&h, "title"), t(0, None));
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    assert_eq!(slide.duration_ms, 4000);
}

#[test]
fn timing_dialog_does_not_apply_a_field_that_is_not_a_number() {
    let mut h = harness();
    h.editor.selection.set_many(["title"]);
    open_timing_dialog(&mut h.editor);
    h.editor
        .ui
        .timeline
        .timing_dialog
        .as_mut()
        .expect("open")
        .start = "soon".into();
    assert!(!apply_timing_dialog(&mut h.editor));
    assert!(h.editor.ui.timeline.timing_dialog.is_some());
}

#[test]
fn fit_to_longest_sets_the_slide_duration_in_one_undo_step() {
    let mut h = harness();
    h.editor.run(
        "object.update",
        serde_json::json!({"slide": "s-intro", "object": "title",
            "timing": {"start_ms": 0, "end_ms": 2500}}),
    );
    h.editor.run(
        "object.update",
        serde_json::json!({"slide": "s-intro", "object": "btn-start",
            "timing": {"start_ms": 1000, "end_ms": 3200}}),
    );
    let before = h.editor.undo_len_for_test();
    assert_eq!(fit_target_ms(&h.editor), Some(3200));
    fit_to_longest(&mut h.editor);
    let slide = h.editor.session.course.slide("s-intro").expect("slide");
    assert_eq!(slide.duration_ms, 3200);
    assert_eq!(h.editor.undo_len_for_test(), before + 1);
}

#[test]
fn row_menu_aligns_to_the_playhead_and_to_a_cue_point() {
    let mut h = harness();
    h.editor.run(
        "slide.add_cue",
        serde_json::json!({"slide": "s-intro", "at_ms": 2400, "name": "Mid"}),
    );
    h.editor.selection.set_many(["btn-start"]);
    h.editor.ui.timeline.playhead_ms = 1800;
    let at = h.editor.ui.timeline.playhead_ms;
    align_selection(&mut h.editor, at);
    assert_eq!(timing_of(&h, "btn-start"), t(1800, None));
    let cue = crate::timeline_menu::owner_cues(&h.editor);
    assert_eq!(cue.len(), 1);
    align_selection(&mut h.editor, cue[0].2);
    assert_eq!(timing_of(&h, "btn-start"), t(2400, None));
    set_mode(&mut h.editor, EndMode::Always);
    assert_eq!(timing_of(&h, "btn-start"), t(0, None));
}

#[test]
fn right_click_menu_lists_the_timing_entries() {
    let mut h = harness();
    h.editor.selection.set_many(["btn-start"]);
    h.idle_frame();
    let row = h
        .editor
        .ui
        .timeline
        .object_row_rects
        .get("btn-start")
        .copied()
        .expect("row");
    h.right_click_at(row.center());
    h.idle_frame();
    for label in [
        "Timing…",
        "Align to Playhead",
        "Align to Cue Point",
        "Reset Timing",
        "Show Until End",
        "Show Always",
        "Cut",
        "Duplicate",
        "Delete",
    ] {
        assert!(h.find_text(label).is_some(), "menu lists {label}");
    }
    let timing = h.find_text("Timing…").expect("timing entry");
    h.click_at(timing);
    h.idle_frame();
    assert!(h.editor.ui.timeline.timing_dialog.is_some());
}

#[test]
fn empty_track_menu_adds_and_clears_cue_points_with_a_confirm() {
    let mut h = harness();
    h.idle_frame();
    let empty = h.editor.ui.timeline.empty_track_rect.expect("empty area");
    h.editor.ui.timeline.playhead_ms = 1000;
    h.right_click_at(empty.center());
    h.idle_frame();
    for label in [
        "Fit to Longest",
        "Add Cue Point at Playhead",
        "Remove All Cue Points",
    ] {
        assert!(h.find_text(label).is_some(), "menu lists {label}");
    }
    let add = h.find_text("Add Cue Point at Playhead").expect("add");
    h.click_at(add);
    h.idle_frame();
    assert_eq!(crate::timeline_menu::owner_cues(&h.editor).len(), 1);
    h.editor.run(
        "slide.add_cue",
        serde_json::json!({"slide": "s-intro", "at_ms": 2000}),
    );
    crate::timeline_menu::ask_clear_cues(&mut h.editor);
    let pending = h
        .editor
        .ui
        .timeline
        .pending_clear_cues
        .clone()
        .expect("confirm");
    assert_eq!(pending.cues, 2);
    // Nothing is removed until the author confirms.
    assert_eq!(crate::timeline_menu::owner_cues(&h.editor).len(), 2);
    let before = h.editor.undo_len_for_test();
    crate::timeline_menu::clear_cues(&mut h.editor, "s-intro", None);
    assert!(crate::timeline_menu::owner_cues(&h.editor).is_empty());
    assert_eq!(h.editor.undo_len_for_test(), before + 1, "one undo step");
}
