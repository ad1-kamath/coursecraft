//! M109 s8: trim grips on the timeline, keyboard use of parts, joins
//! and grips, and screen-reader names, roles, values and announcements.

use crate::test_harness::TestHarness;
use crate::timeline::cuts::{
    MediaEdge, MediaFocusKind, MediaFocusTarget, clamped_trim_file_ms, trim_file_after_delta_ms,
};
use coursecraft_course::{ClipMap, Course, MediaCut, ObjectKind, Trim};
use egui::{Color32, Event, Key, Modifiers, Pos2, pos2, vec2};

/// Slide 10000 ms. `vid`: file 10000 probed, trim start 1000, removed
/// [4000, 6000), splits at 2500 and 8000, bar 1000..8000 (clip 7000).
/// `aud`: audio, file 10000 probed, no trim, removed [2000, 3000),
/// bar 0..9000. `tiny`: a 100 ms bar.
fn trim_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m109-s8-trim",
        "title": "M109 s8 trim",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "One",
                "duration_ms": 10000,
                "objects": [
                    {
                        "id": "vid",
                        "name": "Vid",
                        "kind": {
                            "type": "video",
                            "src": "clip.mp4",
                            "autoplay": false,
                            "trim": { "start_ms": 1000 },
                            "cuts": [{ "start_ms": 4000, "end_ms": 6000 }],
                            "splits": [2500, 8000]
                        },
                        "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                        "timing": { "start_ms": 1000, "end_ms": 8000 }
                    },
                    {
                        "id": "aud",
                        "name": "Aud",
                        "kind": {
                            "type": "audio",
                            "src": "clip.mp3",
                            "trim": { "start_ms": 500 },
                            "cuts": [{ "start_ms": 2000, "end_ms": 3000 }]
                        },
                        "frame": { "x": 0, "y": 400, "w": 640, "h": 36 },
                        "timing": { "start_ms": 0, "end_ms": 9000 }
                    },
                    {
                        "id": "tiny",
                        "name": "Tiny",
                        "kind": {
                            "type": "video",
                            "src": "clip.mp4",
                            "autoplay": false,
                            "cuts": [{ "start_ms": 50, "end_ms": 60 }]
                        },
                        "frame": { "x": 0, "y": 400, "w": 64, "h": 36 },
                        "timing": { "start_ms": 0, "end_ms": 100 }
                    }
                ]
            }]
        }]
    }))
    .expect("valid trim course")
}

/// A clip whose trim start sits after its removed part, for trimming
/// back out over the part: file 10000, trim start 6500, removed
/// [4000, 6000), bar 1000..4500 (clip 3500).
fn backed_out_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m109-s8-backed-out",
        "title": "M109 s8 backed out",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "One",
                "duration_ms": 10000,
                "objects": [{
                    "id": "vid",
                    "name": "Vid",
                    "kind": {
                        "type": "video",
                        "src": "clip.mp4",
                        "autoplay": false,
                        "trim": { "start_ms": 6500 },
                        "cuts": [{ "start_ms": 4000, "end_ms": 6000 }]
                    },
                    "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                    "timing": { "start_ms": 1000, "end_ms": 4500 }
                }]
            }]
        }]
    }))
    .expect("valid backed-out course")
}

fn harness() -> TestHarness {
    harness_with(trim_course(), (1600.0, 900.0))
}

fn harness_with(course: Course, size: (f32, f32)) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, size);
    h.editor.selection.slide = "s1".to_owned();
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    if let Ok(mut durations) = h.editor.video_durations.lock() {
        durations.insert("clip.mp4".to_owned(), Some(10_000));
    }
    h.editor
        .audio_durations
        .insert("clip.mp3".to_owned(), Some(10_000));
    h.idle_frame();
    h.idle_frame();
    h
}

fn vid_bar(h: &TestHarness) -> egui::Rect {
    h.editor.ui.timeline.object_bar_rects["vid"]
}

fn bar_pos_at_slide_ms(h: &TestHarness, slide_ms: f32) -> Pos2 {
    let bar = vid_bar(h);
    let x = bar.min.x + ((slide_ms - 1000.0) / 7000.0) * bar.width();
    pos2(x, bar.center().y)
}

fn vid_trim(h: &TestHarness) -> Option<Trim> {
    match &h
        .editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .object("vid")
        .expect("vid")
        .0
        .kind
    {
        ObjectKind::Video { trim, .. } => *trim,
        other => panic!("vid is not video: {other:?}"),
    }
}

fn vid_cuts(h: &TestHarness) -> Vec<MediaCut> {
    match &h
        .editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .object("vid")
        .expect("vid")
        .0
        .kind
    {
        ObjectKind::Video { cuts, .. } => cuts.clone(),
        other => panic!("vid is not video: {other:?}"),
    }
}

fn vid_timing(h: &TestHarness) -> coursecraft_course::Timing {
    h.editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .object("vid")
        .expect("vid")
        .0
        .timing
}

fn undo(h: &mut TestHarness) {
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    h.idle_frame();
}

fn status(h: &TestHarness) -> String {
    h.editor
        .ui
        .status_message
        .as_ref()
        .map_or_else(String::new, |(message, _)| message.clone())
}

fn key_event(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: pressed,
        modifiers,
    }
}

#[test]
fn m109_s8_trim_grips_only_on_selected_wide_bar_separate_from_bar_edges() {
    let mut h = harness();
    let bar = vid_bar(&h);
    assert!(
        h.editor.ui.timeline.media_trim_grip_rects.is_empty(),
        "no grips before a clip is selected"
    );

    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    let grips = &h.editor.ui.timeline.media_trim_grip_rects;
    let start_grip = grips[&("vid".to_owned(), MediaEdge::Start)];
    let end_grip = grips[&("vid".to_owned(), MediaEdge::End)];
    assert!(
        start_grip.min.x >= bar.min.x + 9.0,
        "start grip sits inside the bar, clear of its resize handle: {start_grip:?}"
    );
    assert!(
        end_grip.max.x <= bar.max.x - 9.0,
        "end grip sits inside the bar, clear of its resize handle: {end_grip:?}"
    );
    let left_handle = h.editor.ui.timeline.object_left_handle_rects["vid"];
    let right_handle = h.editor.ui.timeline.object_right_handle_rects["vid"];
    assert!(
        start_grip.min.x > left_handle.max.x,
        "grips and handles do not overlap"
    );
    assert!(
        end_grip.max.x < right_handle.min.x,
        "grips and handles do not overlap"
    );

    // The first probe can miss the tooltip delay; probe once more.
    let mut tip = h.probe_tooltip(start_grip.center()).unwrap_or_default();
    if tip.is_empty() {
        tip = h.probe_tooltip(start_grip.center()).unwrap_or_default();
    }
    assert!(
        tip.contains("Trim start, 0:01.0"),
        "start grip tooltip names the trim start time, got {tip:?}"
    );
    let tip = h.probe_tooltip(end_grip.center()).unwrap_or_default();
    assert!(
        tip.contains("Trim end, 0:10.0"),
        "end grip tooltip names the trim end time, got {tip:?}"
    );

    // The audio clip gets grips too when selected.
    let aud_bar = h.editor.ui.timeline.object_bar_rects["aud"];
    h.click_at(pos2(
        aud_bar.min.x + aud_bar.width() * 0.3,
        aud_bar.center().y,
    ));
    h.idle_frame();
    assert!(
        h.editor
            .ui
            .timeline
            .media_trim_grip_rects
            .contains_key(&("aud".to_owned(), MediaEdge::Start)),
        "audio clip shows trim grips when selected"
    );

    // A short bar leaves the grips off: no room to move and resize it.
    let row = h.editor.ui.timeline.object_row_rects["tiny"];
    h.click_at(pos2(row.min.x + 8.0, row.center().y));
    h.idle_frame();
    assert!(
        h.editor
            .ui
            .timeline
            .media_trim_grip_rects
            .keys()
            .all(|(id, _)| id != "tiny"),
        "tiny bar has no trim grips"
    );

    // The bar's own left edge still means "start later" (timing), and
    // does not touch the trim.
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    let handle = h.editor.ui.timeline.object_left_handle_rects["vid"];
    let dx = vid_bar(&h).width() * (700.0 / 7000.0);
    h.drag_by(handle.center(), vec2(-dx, 0.0), 5, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_timing(&h).start_ms,
        300,
        "left handle moved the bar start"
    );
    assert_eq!(
        vid_trim(&h).expect("trim").start_ms,
        1000,
        "bar resize did not change the trim"
    );
}

#[test]
fn m109_s8_trim_start_drag_applies_on_release_once_and_keeps_bar_left() {
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    let bar = vid_bar(&h);
    let grip = h.editor.ui.timeline.media_trim_grip_rects[&("vid".to_owned(), MediaEdge::Start)];
    let dx = bar.width() * (1000.0 / 7000.0);

    // Press and move: only the marker shows; the course is untouched.
    h.frame(vec![Event::PointerMoved(grip.center())]);
    h.frame(vec![Event::PointerButton {
        pos: grip.center(),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    h.frame(vec![Event::PointerMoved(grip.center() + vec2(dx, 0.0))]);
    h.idle_frame();
    assert!(
        h.editor.ui.timeline.media_trim_drag.is_some(),
        "trim drag is running"
    );
    assert_eq!(
        vid_trim(&h).expect("trim").start_ms,
        1000,
        "trim unchanged until release"
    );

    // Release dispatches once; the bar's left end stays at 1000 while
    // its right end follows the shorter clip (it matched its end).
    h.frame(vec![Event::PointerButton {
        pos: grip.center() + vec2(dx, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();
    assert_eq!(
        vid_trim(&h),
        Some(Trim {
            start_ms: 2000,
            end_ms: None
        }),
        "trim start moved 1000 ms later in file time"
    );
    assert_eq!(vid_timing(&h).start_ms, 1000, "bar left end did not move");
    assert_eq!(
        vid_timing(&h).end_ms,
        Some(7000),
        "bar end followed the clip"
    );
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }],
        "cuts unchanged"
    );
    undo(&mut h);
    assert_eq!(
        vid_trim(&h),
        Some(Trim {
            start_ms: 1000,
            end_ms: None
        }),
        "one undo step reverts the whole drag"
    );
    assert_eq!(vid_timing(&h).end_ms, Some(8000));
}

#[test]
fn m109_s8_trim_end_drag_past_removed_part_and_never_leaves_nothing() {
    // End grip 1000 ms earlier in clip time: file 10000 -> 9000.
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    let bar = vid_bar(&h);
    let grip = h.editor.ui.timeline.media_trim_grip_rects[&("vid".to_owned(), MediaEdge::End)];
    let dx = bar.width() * (1000.0 / 7000.0);
    h.drag_by(grip.center(), vec2(-dx, 0.0), 5, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_trim(&h),
        Some(Trim {
            start_ms: 1000,
            end_ms: Some(9000)
        }),
        "trim end moved earlier in file time"
    );

    // Start grip past the removed part (3500 clip ms > the 3000 ms
    // first kept part): the new trim start lands after the cut.
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    let bar = vid_bar(&h);
    let grip = h.editor.ui.timeline.media_trim_grip_rects[&("vid".to_owned(), MediaEdge::Start)];
    let dx = bar.width() * (3500.0 / 7000.0);
    h.drag_by(grip.center(), vec2(dx, 0.0), 5, Modifiers::NONE);
    h.idle_frame();
    let trim = vid_trim(&h).expect("trim");
    assert_eq!(
        trim.start_ms, 6500,
        "trim start jumped over the removed part"
    );
    let map = ClipMap::new(Some(trim), &vid_cuts(&h), Some(10_000));
    assert!(!map.kept_parts().is_empty(), "something is still kept");
    assert_eq!(map.clip_length_ms(), Some(3500));

    // A huge drag toward the end still leaves a kept part.
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    let bar = vid_bar(&h);
    let grip = h.editor.ui.timeline.media_trim_grip_rects[&("vid".to_owned(), MediaEdge::Start)];
    h.drag_by(
        grip.center(),
        vec2(bar.width() * 3.0, 0.0),
        5,
        Modifiers::NONE,
    );
    h.idle_frame();
    let trim = vid_trim(&h).expect("trim");
    let map = ClipMap::new(Some(trim), &vid_cuts(&h), Some(10_000));
    assert!(
        map.clip_length_ms().is_some_and(|len| len >= 100),
        "huge drag never leaves nothing: trim {trim:?} len {:?}",
        map.clip_length_ms()
    );
}

#[test]
fn m109_s8_keyboard_arrows_move_focus_and_trim_with_burst_undo() {
    let mut h = harness();
    // Clicking the bar selects its first part and focuses it.
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone(),
        Some(MediaFocusTarget {
            object_id: "vid".to_owned(),
            kind: MediaFocusKind::Part {
                start_file_ms: 1000
            }
        })
    );

    // Right moves focus along the clip: split part 1 -> split part 2 -> join -> ...
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Part {
            start_file_ms: 2500
        }),
        "Right moved focus to the second split part"
    );
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Join {
            start_file_ms: 4000
        }),
        "Right moved focus to the join"
    );
    // Down walks the join's edge grips, then the next split parts, then the grips.
    h.press(Key::ArrowDown, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Edge {
            removed_start_file_ms: 4000,
            edge: MediaEdge::Start
        }),
        "Down moved focus to the removed part's start grip"
    );
    h.press(Key::ArrowDown, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Edge {
            removed_start_file_ms: 4000,
            edge: MediaEdge::End
        })
    );
    h.press(Key::ArrowDown, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Part {
            start_file_ms: 6000
        }),
        "Down moved focus to the next part"
    );
    h.press(Key::ArrowDown, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Part {
            start_file_ms: 8000
        }),
        "Down moved focus to the last split part"
    );
    h.press(Key::ArrowDown, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Trim {
            edge: MediaEdge::Start
        }),
        "Down moved focus to the trim start grip"
    );

    // Left/Right move the grip: 100 ms, and 1000 ms with Shift.
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(vid_trim(&h).expect("trim").start_ms, 1100);
    h.press(Key::ArrowRight, Modifiers::SHIFT);
    h.idle_frame();
    assert_eq!(vid_trim(&h).expect("trim").start_ms, 2100);

    // A held key's repeats are one undo step, like canvas nudging.
    for _ in 0..3 {
        h.frame(vec![key_event(Key::ArrowRight, true, Modifiers::NONE)]);
    }
    h.idle_frame();
    assert_eq!(
        vid_trim(&h).expect("trim").start_ms,
        2400,
        "three held-key repeats moved 300 ms"
    );
    h.frame(vec![key_event(Key::ArrowRight, false, Modifiers::NONE)]);
    h.idle_frame();
    undo(&mut h);
    assert_eq!(
        vid_trim(&h).expect("trim").start_ms,
        2100,
        "one undo reverts the whole held-key burst"
    );

    // A later press is its own undo step again.
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(vid_trim(&h).expect("trim").start_ms, 2200);
    undo(&mut h);
    assert_eq!(vid_trim(&h).expect("trim").start_ms, 2100);
}

#[test]
fn m109_s8_keyboard_tab_focus_lands_on_trim_grip_and_arrows_move_it() {
    let mut h = harness();
    // Select through the name column: no part focus yet, grips shown.
    let row = h.editor.ui.timeline.object_row_rects["vid"];
    h.click_at(pos2(row.min.x + 8.0, row.center().y));
    h.idle_frame();
    assert!(h.editor.selection.contains("vid"));
    assert!(h.editor.ui.timeline.media_focus.is_none());

    // Keyboard focus lands on the trim grip (as Tab would put it there).
    let grip_id = h.editor.ui.timeline.media_trim_grip_ids[&("vid".to_owned(), MediaEdge::End)];
    h.ctx.memory_mut(|memory| memory.request_focus(grip_id));
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Trim {
            edge: MediaEdge::End
        }),
        "focus landed on the trim end grip"
    );
    assert_eq!(h.editor.ui.timeline.media_focus_id, Some(grip_id));

    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_trim(&h),
        Some(Trim {
            start_ms: 1000,
            end_ms: Some(9900)
        }),
        "Left moved the trim end 100 ms earlier"
    );
    undo(&mut h);
    assert_eq!(vid_trim(&h).expect("trim").end_ms, None);
}

#[test]
fn m109_s8_keyboard_join_edge_and_range_move() {
    let mut h = harness();
    let join = h.editor.ui.timeline.media_join_rects[&("vid".to_owned(), 4000)];
    h.click_at(join.center());
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Join {
            start_file_ms: 4000
        })
    );

    // Right from the join focuses its start edge grip; Right moves it.
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Edge {
            removed_start_file_ms: 4000,
            edge: MediaEdge::Start
        })
    );
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4100,
            end_ms: 6000
        }],
        "edge grip moved the removed part's start"
    );
    h.press(Key::ArrowRight, Modifiers::SHIFT);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 5100,
            end_ms: 6000
        }],
        "Shift moved it by the larger step"
    );
    undo(&mut h);
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4100,
            end_ms: 6000
        }],
        "each press is one undo step"
    );

    // A selected range's end moves with the arrows.
    let mut h = harness();
    let from = bar_pos_at_slide_ms(&h, 2300.0);
    let to = bar_pos_at_slide_ms(&h, 5000.0);
    h.drag_by(from, to - from, 5, Modifiers::ALT);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Range),
        "the Alt+drag range holds focus"
    );
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    let selection = h
        .editor
        .ui
        .timeline
        .media_selection
        .clone()
        .expect("range still selected");
    assert_eq!(
        (selection.start_file_ms, selection.end_file_ms),
        (2300, 7100),
        "Right extended the range end by 100 clip ms"
    );
    h.press(Key::ArrowLeft, Modifiers::SHIFT);
    h.idle_frame();
    let selection = h
        .editor
        .ui
        .timeline
        .media_selection
        .clone()
        .expect("range still selected");
    assert_eq!(
        selection.end_file_ms, 6100,
        "Shift+Left moved the end back 1000 clip ms (just past the join at file 6000)"
    );
}

#[test]
fn m109_s8_trim_back_out_over_removed_part_by_keyboard() {
    let mut h = harness_with(backed_out_course(), (1600.0, 900.0));
    let bar = vid_bar(&h);
    h.click_at(pos2(bar.min.x + bar.width() * 0.3, bar.center().y));
    h.idle_frame();
    // Focus the trim start grip by keyboard focus landing on it.
    let grip_id = h.editor.ui.timeline.media_trim_grip_ids[&("vid".to_owned(), MediaEdge::Start)];
    h.ctx.memory_mut(|memory| memory.request_focus(grip_id));
    h.idle_frame();
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Trim {
            edge: MediaEdge::Start
        })
    );

    // One larger step back lands before the removed part: the part
    // before the cut becomes kept again and the clip grows.
    h.press(Key::ArrowLeft, Modifiers::SHIFT);
    h.idle_frame();
    let trim = vid_trim(&h).expect("trim");
    assert_eq!(trim.start_ms, 3500, "trim start backed out over the cut");
    let map = ClipMap::new(Some(trim), &vid_cuts(&h), Some(10_000));
    assert_eq!(
        map.clip_length_ms(),
        Some(4500),
        "the backed-out part plays again"
    );
}

#[test]
fn m109_s8_accessibility_tree_names_roles_and_values() {
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    let widget = |h: &TestHarness, label: &str| {
        h.last_widgets
            .iter()
            .find(|node| node.label.as_deref() == Some(label))
            .unwrap_or_else(|| {
                panic!(
                    "no widget labelled {label:?}; have {:?}",
                    h.last_widgets
                        .iter()
                        .filter_map(|node| node.label.as_deref())
                        .collect::<Vec<_>>()
                )
            })
            .clone()
    };
    let part1 = widget(&h, "Part 1 of 4, 0:00.0 to 0:01.5");
    assert_eq!(part1.role, egui::accesskit::Role::Button);
    let part2 = widget(&h, "Part 2 of 4, 0:01.5 to 0:03.0");
    assert_eq!(part2.role, egui::accesskit::Role::Button);
    let part3 = widget(&h, "Part 3 of 4, 0:03.0 to 0:05.0");
    assert_eq!(part3.role, egui::accesskit::Role::Button);
    let part4 = widget(&h, "Part 4 of 4, 0:05.0 to 0:07.0");
    assert_eq!(part4.role, egui::accesskit::Role::Button);
    let join = widget(&h, "Removed part, 0:02.0");
    assert_eq!(join.role, egui::accesskit::Role::Button);
    let trim_start = widget(&h, "Trim start, 0:01.0");
    assert_eq!(trim_start.role, egui::accesskit::Role::Slider);
    let trim_end = widget(&h, "Trim end, 0:10.0");
    assert_eq!(trim_end.role, egui::accesskit::Role::Slider);

    // The raw tree carries numeric values for the grips.
    let output = {
        let editor = &mut h.editor;
        h.ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(h.screen_rect),
                time: Some(h.time),
                ..Default::default()
            },
            |ui| {
                let _ = editor.show(ui);
            },
        )
    };
    let update = output
        .platform_output
        .accesskit_update
        .as_ref()
        .expect("accesskit update");
    let numeric = |label: &str| {
        update
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.label() == Some(label)).then(|| {
                    (
                        node.numeric_value(),
                        node.min_numeric_value(),
                        node.max_numeric_value(),
                    )
                })
            })
            .unwrap_or_else(|| panic!("no numeric node for {label:?}"))
    };
    assert_eq!(
        numeric("Trim start, 0:01.0"),
        (Some(1000.0), Some(0.0), Some(10_000.0))
    );
    assert_eq!(
        numeric("Trim end, 0:10.0"),
        (Some(10_000.0), Some(1000.0), Some(10_000.0))
    );
    output.drop_without_applying_deltas();
}

#[test]
fn m109_s8_announcements_after_split_remove_and_restore() {
    // Split at the playhead.
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.editor.ui.timeline.playhead_ms = 2700;
    h.idle_frame();
    let rect = h
        .editor
        .ui
        .timeline
        .media_split_button_rect
        .expect("split button rect");
    h.click_at(rect.center());
    let message = status(&h);
    assert!(
        message.contains("Split at 0:02.7") && message.contains("clip length 0:07.0"),
        "split announcement names the point and new length, got {message:?}"
    );

    // Remove the selected part.
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    let message = status(&h);
    assert!(
        message.contains("Part removed") && message.contains("clip length 0:05.5"),
        "remove announcement names the new length, got {message:?}"
    );

    // Restore the removed part.
    let mut h = harness();
    let join = h.editor.ui.timeline.media_join_rects[&("vid".to_owned(), 4000)];
    h.click_at(join.center());
    h.idle_frame();
    let bar = vid_bar(&h);
    h.right_click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    let item = h.find_text_last("Restore").expect("Restore menu item");
    h.click_at(item);
    let message = status(&h);
    assert!(
        message.contains("Part restored") && message.contains("clip length 0:09.0"),
        "restore announcement names the new length, got {message:?} (bar {bar:?})"
    );
}

#[test]
fn m109_s8_grips_respect_reduced_motion_contrast_themes_and_small_window() {
    for mode in [
        coursecraft_render::ThemeMode::Dark,
        coursecraft_render::ThemeMode::Light,
    ] {
        let mut h = TestHarness::new_with_theme(trim_course(), (1280.0, 720.0), mode);
        h.editor.selection.slide = "s1".to_owned();
        h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
        if let Ok(mut durations) = h.editor.video_durations.lock() {
            durations.insert("clip.mp4".to_owned(), Some(10_000));
        }
        h.editor.set_reduced_motion(true);
        h.idle_frame();
        h.idle_frame();
        h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
        h.idle_frame();
        let grips = h.editor.ui.timeline.media_trim_grip_rects.clone();
        assert!(
            grips.contains_key(&("vid".to_owned(), MediaEdge::Start)),
            "grips show in a 1280x720 window in {mode:?} (bar {:?})",
            vid_bar(&h)
        );
        let bar = vid_bar(&h);
        assert!(
            h.screen_rect.contains(bar.min) && h.screen_rect.contains(bar.max),
            "bar inside the window in {mode:?}"
        );
        // Reduced motion: nothing animates, so the grips sit still.
        h.idle_frame();
        assert_eq!(
            h.editor.ui.timeline.media_trim_grip_rects, grips,
            "grips do not move between frames under reduced motion in {mode:?}"
        );

        let p = coursecraft_render::Palette::for_mode(mode);
        assert!(
            coursecraft_render::contrast_ratio(Color32::WHITE, p.accent) >= 4.5,
            "grip ink on the selected bar passes AA in {mode:?}: {}",
            coursecraft_render::contrast_ratio(Color32::WHITE, p.accent)
        );
        assert!(
            coursecraft_render::contrast_ratio(p.accent_text, p.panel) >= 4.5,
            "focus ring ink passes AA in {mode:?}"
        );
        assert!(
            coursecraft_render::contrast_ratio(p.text, p.panel) >= 4.5,
            "grip outline ink passes AA in {mode:?}"
        );
    }
}

#[test]
fn m109_s8_trim_clamp_tolerates_hostile_input() {
    use crate::timeline::cuts::MediaClipInfo;
    let make_info = |trim: Option<Trim>, cuts: Vec<MediaCut>, file_ms: Option<u64>| MediaClipInfo {
        object_id: "vid".to_owned(),
        trim,
        cuts,
        splits: Vec::new(),
        timing: coursecraft_course::Timing {
            start_ms: 0,
            end_ms: Some(10_000),
        },
        locked: false,
        file_ms,
    };
    let plain = make_info(None, Vec::new(), Some(10_000));
    // Huge deltas clamp to the last valid kept part, never past the file.
    assert_eq!(
        trim_file_after_delta_ms(&plain, MediaEdge::Start, i64::MAX, 10_000),
        9900,
        "start pushed to the end leaves the minimum kept part"
    );
    assert_eq!(
        trim_file_after_delta_ms(&plain, MediaEdge::End, i64::MIN, 10_000),
        100,
        "end pulled to the start leaves the minimum kept part"
    );
    assert_eq!(
        trim_file_after_delta_ms(&plain, MediaEdge::Start, i64::MIN, 10_000),
        0,
        "start backed out stops at the file start"
    );
    assert_eq!(
        trim_file_after_delta_ms(&plain, MediaEdge::End, i64::MAX, 10_000),
        10_000,
        "end pushed out stops at the file end"
    );

    // Hostile courses: unsorted, overlapping, reversed and huge cuts,
    // extreme trims, unknown lengths. Nothing panics or overflows, and
    // every answer is a position the candidate check accepts or the
    // current edge itself.
    let hostile = make_info(
        Some(Trim {
            start_ms: u64::MAX,
            end_ms: Some(u64::MAX),
        }),
        vec![
            MediaCut {
                start_ms: 8000,
                end_ms: u64::MAX,
            },
            MediaCut {
                start_ms: 2500,
                end_ms: 3500,
            },
            MediaCut {
                start_ms: 2000,
                end_ms: 3000,
            },
            MediaCut {
                start_ms: 0,
                end_ms: 0,
            },
            MediaCut {
                start_ms: 5000,
                end_ms: 4000,
            },
        ],
        Some(10_000),
    );
    for edge in [MediaEdge::Start, MediaEdge::End] {
        for delta in [0, 100, -100, 1_000_000, -1_000_000, i64::MAX, i64::MIN] {
            let got = trim_file_after_delta_ms(&hostile, edge, delta, 10_000);
            assert!(got <= coursecraft_course::MAX_TRIM_MS, "got {got}");
            let _ = clamped_trim_file_ms(&hostile, edge, got, 10_000);
        }
    }
    let open = make_info(None, Vec::new(), None);
    for edge in [MediaEdge::Start, MediaEdge::End] {
        for delta in [0, 100, -100, i64::MAX, i64::MIN] {
            let got = trim_file_after_delta_ms(&open, edge, delta, 0);
            assert!(got <= coursecraft_course::MAX_TRIM_MS, "got {got}");
            let got = trim_file_after_delta_ms(&open, edge, delta, u32::MAX);
            assert!(got <= coursecraft_course::MAX_TRIM_MS, "got {got}");
        }
    }
    let zero_file = make_info(None, Vec::new(), Some(0));
    for edge in [MediaEdge::Start, MediaEdge::End] {
        let got = trim_file_after_delta_ms(&zero_file, edge, 100, 10_000);
        assert!(got <= coursecraft_course::MAX_TRIM_MS, "got {got}");
    }
}

#[test]
fn m109_s8_split_parts_keyboard_navigation_and_accessibility() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m109-s8-split-nav",
        "title": "Split nav",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "One",
                "duration_ms": 10000,
                "objects": [{
                    "id": "vid",
                    "name": "Vid",
                    "kind": {
                        "type": "video",
                        "src": "clip.mp4",
                        "autoplay": false,
                        "splits": [3000, 6000]
                    },
                    "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                    "timing": { "start_ms": 0, "end_ms": 10000 }
                }]
            }]
        }]
    }))
    .expect("split nav course");
    let mut h = harness_with(course, (1600.0, 900.0));
    let bar = vid_bar(&h);
    h.click_at(pos2(bar.min.x + bar.width() * 0.15, bar.center().y));
    h.idle_frame();

    for expected in [
        "Part 1 of 3, 0:00.0 to 0:03.0",
        "Part 2 of 3, 0:03.0 to 0:06.0",
        "Part 3 of 3, 0:06.0 to 0:10.0",
    ] {
        assert!(
            h.last_widgets
                .iter()
                .any(|node| node.label.as_deref() == Some(expected)),
            "missing a11y label {expected:?}"
        );
    }

    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Part { start_file_ms: 0 })
    );
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Part {
            start_file_ms: 3000
        })
    );
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Part {
            start_file_ms: 6000
        })
    );
    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Part {
            start_file_ms: 3000
        })
    );
}

#[test]
fn m109_s8_trim_grip_mouse_drag_past_bar_ends() {
    // (a) On backed_out_course(), drag Trim start left across [4000, 6000)
    // so trim.start_ms moves from 6500 back to 3500.
    let mut h = harness_with(backed_out_course(), (1600.0, 900.0));
    let bar = vid_bar(&h);
    h.click_at(pos2(bar.min.x + bar.width() * 0.4, bar.center().y));
    h.idle_frame();
    let grip = h.editor.ui.timeline.media_trim_grip_rects[&("vid".to_owned(), MediaEdge::Start)];
    // Bar is 3500 ms wide on a 10000 ms slide, so 1000 ms = bar.width() * (1000 / 3500).
    let dx_1000 = bar.width() * (1000.0 / 3500.0);
    h.drag_by(grip.center(), vec2(-dx_1000, 0.0), 5, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_trim(&h),
        Some(Trim {
            start_ms: 3500,
            end_ms: None
        }),
        "mouse drag of Trim start left backed out over [4000, 6000)"
    );

    // (b) Same on a clip starting at timing.start_ms == 0 (dragging past track_x).
    let mut at_zero = backed_out_course();
    at_zero.scenes[0].slides[0].objects[0].timing = coursecraft_course::Timing {
        start_ms: 0,
        end_ms: Some(3500),
    };
    let mut h = harness_with(at_zero, (1600.0, 900.0));
    let bar = vid_bar(&h);
    h.click_at(pos2(bar.min.x + bar.width() * 0.4, bar.center().y));
    h.idle_frame();
    let grip = h.editor.ui.timeline.media_trim_grip_rects[&("vid".to_owned(), MediaEdge::Start)];
    let dx_1000 = bar.width() * (1000.0 / 3500.0);
    h.drag_by(grip.center(), vec2(-dx_1000, 0.0), 5, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_trim(&h),
        Some(Trim {
            start_ms: 3500,
            end_ms: None
        }),
        "mouse drag of Trim start left works even when timing.start_ms == 0"
    );

    // (c) Dragging Trim end right on a clip whose bar ends at duration_ms (10000 ms).
    let at_end: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m109-s8-at-end",
        "title": "At end",
        "slide_size": { "w": 1280, "h": 720 },
        "scenes": [{
            "id": "scene1",
            "title": "Scene 1",
            "slides": [{
                "id": "s1",
                "title": "One",
                "duration_ms": 10000,
                "objects": [{
                    "id": "vid",
                    "name": "Vid",
                    "kind": {
                        "type": "video",
                        "src": "clip.mp4",
                        "autoplay": false,
                        "trim": { "start_ms": 0, "end_ms": 7000 }
                    },
                    "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                    "timing": { "start_ms": 3000, "end_ms": 10000 }
                }]
            }]
        }]
    }))
    .expect("at-end course");
    let mut h = harness_with(at_end, (1600.0, 900.0));
    let bar = vid_bar(&h);
    h.click_at(pos2(bar.min.x + bar.width() * 0.4, bar.center().y));
    h.idle_frame();
    let grip = h.editor.ui.timeline.media_trim_grip_rects[&("vid".to_owned(), MediaEdge::End)];
    // Bar is 7000 ms wide; drag right by 1500 ms past duration_ms.
    let dx_1500 = bar.width() * (1500.0 / 7000.0);
    h.drag_by(grip.center(), vec2(dx_1500, 0.0), 5, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_trim(&h),
        Some(Trim {
            start_ms: 0,
            end_ms: Some(8500)
        }),
        "mouse drag of Trim end right extends past slide end"
    );
}
