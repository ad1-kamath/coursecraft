//! M109 s7: cutting audio/video on the timeline — split lines and join
//! marks, selecting parts and ranges, Remove/Restore, dragging a
//! removed part's edge, and the waveform following the kept parts.

use crate::test_harness::TestHarness;
use crate::timeline::cuts::{MediaEdge, MediaSelectionKind, audio_waveform_segments};
use coursecraft_course::{Course, MediaCut, ObjectKind, Trim};
use egui::{Key, Modifiers, Pos2, pos2, vec2};

/// Slide 10000 ms. `vid`: file 10000 ms probed, trim start 1000, one
/// removed part [4000, 6000), splits at 2500 and 8000, bar 1000..8000
/// (clip time 7000). Cues at file 2000 (kept), 5000 (removed) and 6500
/// (kept). `tiny`: a 100 ms bar.
/// `lv` on layer `l1`: a plain clip for the layer test.
fn cut_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m109-s7-cuts",
        "title": "M109 s7 cuts",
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
                            "splits": [2500, 8000],
                            "cues": [
                                { "id": "cue-kept", "at_ms": 2000, "name": "Kept" },
                                { "id": "cue-removed", "at_ms": 5000, "name": "Removed" },
                                { "id": "cue-join", "at_ms": 6500, "name": "Join" }
                            ]
                        },
                        "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                        "timing": { "start_ms": 1000, "end_ms": 8000 }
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
                ],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "duration_ms": 10000,
                    "objects": [{
                        "id": "lv",
                        "name": "Layer Vid",
                        "kind": {
                            "type": "video",
                            "src": "clip.mp4",
                            "autoplay": false,
                            "cuts": [{ "start_ms": 4000, "end_ms": 6000 }]
                        },
                        "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                        "timing": { "start_ms": 0, "end_ms": 10000 }
                    }]
                }]
            }]
        }]
    }))
    .expect("valid cut course")
}

fn harness() -> TestHarness {
    // Wide enough for the timeline header's Split/Remove buttons.
    let mut h = TestHarness::new_with_size(cut_course(), (1600.0, 900.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    if let Ok(mut durations) = h.editor.video_durations.lock() {
        durations.insert("clip.mp4".to_owned(), Some(10_000));
    }
    h.idle_frame();
    h.idle_frame();
    h
}

/// X on `h`'s timeline for a slide time on `vid`'s bar (1000..8000).
fn x_at_slide_ms(h: &TestHarness, slide_ms: f32) -> f32 {
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    bar.min.x + ((slide_ms - 1000.0) / 7000.0) * bar.width()
}

fn bar_pos_at_slide_ms(h: &TestHarness, slide_ms: f32) -> Pos2 {
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    pos2(x_at_slide_ms(h, slide_ms), bar.center().y)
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

fn vid_splits(h: &TestHarness) -> Vec<u64> {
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
        ObjectKind::Video { splits, .. } => splits.clone(),
        other => panic!("vid is not video: {other:?}"),
    }
}

fn undo(h: &mut TestHarness) {
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
    h.idle_frame();
}

#[test]
fn m109_s7_split_button_says_why_it_is_disabled_then_splits_and_undoes() {
    let mut h = harness();
    let rect = h
        .editor
        .ui
        .timeline
        .media_split_button_rect
        .expect("split button rect");
    // Nothing selected: disabled, and the tooltip says why.
    let tip = h.probe_tooltip(rect.center()).unwrap_or_default();
    assert!(
        tip.contains("Select a clip"),
        "disabled Split tooltip explains itself, got {tip:?}"
    );

    // Select the clip and put the playhead over file 2700 ms.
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
    assert_eq!(
        vid_splits(&h),
        vec![2500, 2700, 8000],
        "split at the playhead"
    );
    undo(&mut h);
    assert_eq!(
        vid_splits(&h),
        vec![2500, 8000],
        "one undo removes the split"
    );
}

#[test]
fn m109_s7_split_in_bar_context_menu() {
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.editor.ui.timeline.playhead_ms = 3200;
    h.idle_frame();
    h.right_click_at(bar_pos_at_slide_ms(&h, 3000.0));
    h.idle_frame();
    let item = h
        .find_text_last("Split at playhead")
        .expect("Split at playhead menu item");
    h.click_at(item);
    assert_eq!(vid_splits(&h), vec![2500, 3200, 8000]);
}

#[test]
fn m109_s7_click_part_selects_it_and_delete_removes_the_part_not_the_object() {
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    let selection = h
        .editor
        .ui
        .timeline
        .media_selection
        .clone()
        .expect("part selected by clicking the bar");
    assert_eq!(selection.kind, MediaSelectionKind::KeptPart);
    assert_eq!(
        (selection.start_file_ms, selection.end_file_ms),
        (1000, 2500),
        "split at 2500 subdivides the first kept part"
    );
    assert!(
        h.editor.selection.contains("vid"),
        "object stays selected too"
    );

    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor
            .session
            .course
            .slide("s1")
            .expect("slide")
            .object("vid")
            .is_some(),
        "Delete removed the part, not the object"
    );
    assert_eq!(
        vid_cuts(&h),
        vec![
            MediaCut {
                start_ms: 1000,
                end_ms: 2500
            },
            MediaCut {
                start_ms: 4000,
                end_ms: 6000
            }
        ],
        "only the clicked split part was removed"
    );
    undo(&mut h);
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }]
    );
}

#[test]
fn m109_s7_alt_drag_selects_a_range_and_header_remove_cuts_it() {
    let mut h = harness();
    let from = bar_pos_at_slide_ms(&h, 2300.0);
    let to = bar_pos_at_slide_ms(&h, 5000.0);
    h.drag_by(from, to - from, 5, Modifiers::ALT);
    h.idle_frame();
    let selection = h
        .editor
        .ui
        .timeline
        .media_selection
        .clone()
        .expect("range selected by Alt+drag");
    assert_eq!(selection.kind, MediaSelectionKind::Range);
    // Slide 2300 is clip 1300 = file 2300; slide 5000 is clip 4000 = file 7000.
    assert_eq!(
        (selection.start_file_ms, selection.end_file_ms),
        (2300, 7000)
    );

    let rect = h
        .editor
        .ui
        .timeline
        .media_remove_button_rect
        .expect("remove button rect");
    h.click_at(rect.center());
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 2300,
            end_ms: 7000
        }]
    );
    undo(&mut h);
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }]
    );
}

#[test]
fn m109_s7_mark_start_and_mark_end_at_the_playhead_select_a_range() {
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 1500.0));
    h.editor.ui.timeline.playhead_ms = 2000;
    h.idle_frame();
    h.right_click_at(bar_pos_at_slide_ms(&h, 3000.0));
    h.idle_frame();
    let item = h.find_text_last("Mark start").expect("Mark start item");
    h.click_at(item);

    h.editor.ui.timeline.playhead_ms = 5500;
    h.idle_frame();
    h.right_click_at(bar_pos_at_slide_ms(&h, 3000.0));
    h.idle_frame();
    let item = h.find_text_last("Mark end").expect("Mark end item");
    h.click_at(item);

    let selection = h
        .editor
        .ui
        .timeline
        .media_selection
        .clone()
        .expect("range from the two marks");
    assert_eq!(selection.kind, MediaSelectionKind::Range);
    assert_eq!(
        (selection.start_file_ms, selection.end_file_ms),
        (2000, 7500)
    );
}

#[test]
fn m109_s7_join_is_marked_clickable_and_restore_brings_the_part_back() {
    let mut h = harness();
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    let join = h
        .editor
        .ui
        .timeline
        .media_join_rects
        .get(&("vid".to_owned(), 4000))
        .copied()
        .expect("join hit rect laid out");
    assert!(
        join.min.x >= bar.min.x + 8.0 && join.max.x <= bar.max.x - 8.0,
        "join mark stays clear of the resize areas: {join:?} on {bar:?}"
    );
    let tip = h.probe_tooltip(join.center()).unwrap_or_default();
    assert!(
        tip.contains("Removed part, 0:02.0"),
        "join hover shows how much was removed, got {tip:?}"
    );

    h.click_at(join.center());
    let selection = h
        .editor
        .ui
        .timeline
        .media_selection
        .clone()
        .expect("removed part selected by clicking the join");
    assert_eq!(selection.kind, MediaSelectionKind::RemovedPart);
    assert_eq!(
        (selection.start_file_ms, selection.end_file_ms),
        (4000, 6000)
    );
    assert!(h.editor.selection.contains("vid"));

    h.right_click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    let item = h.find_text_last("Restore").expect("Restore menu item");
    h.click_at(item);
    assert!(vid_cuts(&h).is_empty(), "Restore brought the part back");
    undo(&mut h);
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }]
    );
}

#[test]
fn m109_s7_edge_drag_applies_on_release_as_one_undo_step_and_escape_cancels() {
    let mut h = harness();
    let join = h
        .editor
        .ui
        .timeline
        .media_join_rects
        .get(&("vid".to_owned(), 4000))
        .copied()
        .expect("join hit rect");
    h.click_at(join.center());
    h.idle_frame();

    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    let end_handle = h
        .editor
        .ui
        .timeline
        .media_edge_handle_rects
        .get(&("vid".to_owned(), 4000, MediaEdge::End))
        .copied()
        .expect("end edge handle laid out");
    // Drag the removed part's end edge 1000 ms later: [4000, 6000) -> [4000, 7000).
    let dx = bar.width() * (1000.0 / 7000.0);
    h.drag_by(end_handle.center(), vec2(dx, 0.0), 5, Modifiers::NONE);
    h.idle_frame();
    let applied = vid_cuts(&h);
    assert_eq!(applied.len(), 1, "edge applied on release: {applied:?}");
    assert_eq!(applied[0].start_ms, 4000);
    assert!(
        (7000..=7200).contains(&applied[0].end_ms),
        "end edge moved about 1000 ms later (handle centre offset included): {applied:?}"
    );
    assert!(h.editor.ui.timeline.media_edge_drag.is_none());
    undo(&mut h);
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }],
        "one undo step reverts the whole edge drag"
    );

    // Escape cancels a fresh drag without touching the course.
    let join = h
        .editor
        .ui
        .timeline
        .media_join_rects
        .get(&("vid".to_owned(), 4000))
        .copied()
        .expect("join hit rect again");
    h.click_at(join.center());
    h.idle_frame();
    h.editor.ui.timeline.media_edge_drag = Some(crate::timeline::cuts::MediaEdgeDrag {
        object_id: "vid".to_owned(),
        orig_removed: MediaCut {
            start_ms: 4000,
            end_ms: 6000,
        },
        edge: MediaEdge::End,
        press_pointer_x: end_handle.center().x,
        current_file_ms: 6500,
        track_x: bar.min.x,
        track_width: bar.width(),
        duration_ms: 10_000,
        timing_start_ms: 1000,
    });
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor.ui.timeline.media_edge_drag.is_none(),
        "Escape cancelled"
    );
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }],
        "cancelled drag changed nothing"
    );
}

#[test]
fn m109_s7_plain_drag_still_moves_the_bar() {
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    assert!(h.editor.ui.timeline.media_selection.is_some());
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    let dx = bar.width() * (700.0 / 7000.0);
    h.drag_by(
        bar_pos_at_slide_ms(&h, 3300.0),
        vec2(dx, 0.0),
        5,
        Modifiers::NONE,
    );
    h.idle_frame();
    let timing = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .object("vid")
        .expect("vid")
        .0
        .timing;
    assert_eq!(timing.start_ms, 1700, "plain drag moved the bar by 700 ms");
    assert_eq!(timing.end_ms, Some(8700));
    assert!(
        h.editor.ui.timeline.media_selection.is_none(),
        "a drag that moved was not a part click"
    );
    undo(&mut h);
    let timing = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .object("vid")
        .expect("vid")
        .0
        .timing;
    assert_eq!(timing.start_ms, 1000);
}

#[test]
fn m109_s7_cue_markers_sit_at_clip_time_and_removed_ones_are_not_drawn() {
    let h = harness();
    let rects = &h.editor.ui.timeline.cue_marker_rects;
    let kept = rects
        .get(&("vid".to_owned(), "cue-kept".to_owned()))
        .expect("kept cue drawn");
    // File 2000 with trim start 1000 is clip 1000, at slide 2000.
    assert!(
        (kept.center().x - x_at_slide_ms(&h, 2000.0)).abs() < 2.0,
        "kept cue at its clip time: {kept:?} at x {}",
        x_at_slide_ms(&h, 2000.0)
    );
    let join = rects
        .get(&("vid".to_owned(), "cue-join".to_owned()))
        .expect("kept cue after the join is drawn");
    // File 6500 is clip 3500, at slide 4500.
    assert!((join.center().x - x_at_slide_ms(&h, 4500.0)).abs() < 2.0);
    assert!(
        !rects.contains_key(&("vid".to_owned(), "cue-removed".to_owned())),
        "a cue inside the removed part is not drawn on the bar"
    );
}

#[test]
fn m109_s7_short_bar_has_no_join_hit_rects() {
    let h = harness();
    let tiny_bar = h.editor.ui.timeline.object_bar_rects["tiny"];
    assert!(
        tiny_bar.width() < 24.0,
        "tiny bar is short ({} px)",
        tiny_bar.width()
    );
    assert!(
        h.editor
            .ui
            .timeline
            .media_join_rects
            .keys()
            .all(|(id, _)| id != "tiny"),
        "no join marks cover a short bar's move and resize areas"
    );
}

#[test]
fn m109_s7_clip_on_a_layer_cuts_from_its_timeline() {
    let mut h = harness();
    h.editor.selection.layer = Some("l1".to_owned());
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();
    h.idle_frame();
    let bar = h
        .editor
        .ui
        .timeline
        .object_bar_rects
        .get("lv")
        .copied()
        .expect("layer clip bar laid out");
    // Click the layer clip's first part (file 0..10000 is one part; use
    // its left third) and delete it: the layer object must survive.
    h.click_at(pos2(bar.min.x + bar.width() * 0.2, bar.center().y));
    h.idle_frame();
    let selection = h
        .editor
        .ui
        .timeline
        .media_selection
        .clone()
        .expect("layer clip part selected");
    assert_eq!(selection.object_id, "lv");
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    let layer = h
        .editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .layer("l1")
        .expect("layer");
    let lv = layer
        .objects
        .iter()
        .find(|object| object.id == "lv")
        .expect("layer object still there");
    match &lv.kind {
        ObjectKind::Video { cuts, .. } => assert!(
            cuts.iter()
                .any(|cut| cut.start_ms == 0 && cut.end_ms == 6000),
            "Delete on the layer timeline removed the first part: {cuts:?}"
        ),
        other => panic!("lv is not video: {other:?}"),
    }
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }],
        "the base slide clip was not touched"
    );
}

#[test]
fn m109_s7_delete_with_no_part_selected_still_deletes_the_object() {
    let mut h = harness();
    // Select through the name column: no part is selected.
    let row = h.editor.ui.timeline.object_row_rects["vid"];
    h.click_at(pos2(row.min.x + 8.0, row.center().y));
    h.idle_frame();
    assert!(h.editor.selection.contains("vid"));
    assert!(h.editor.ui.timeline.media_selection.is_none());
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor
            .session
            .course
            .slide("s1")
            .expect("slide")
            .object("vid")
            .is_none(),
        "with no part selected Delete does what it did before"
    );
}

#[test]
fn m109_s7_waveform_segments_show_only_kept_parts_at_real_scale() {
    let trim = Some(Trim {
        start_ms: 1000,
        end_ms: None,
    });
    let segments = audio_waveform_segments(
        10_000,
        7000,
        trim,
        &[MediaCut {
            start_ms: 4000,
            end_ms: 6000,
        }],
    );
    assert_eq!(segments.len(), 2, "one segment per kept part: {segments:?}");
    let approx = |a: f32, b: f32| (a - b).abs() < 1e-5;
    assert!(approx(segments[0].0, 0.1) && approx(segments[0].1, 0.4));
    assert!(approx(segments[0].2, 0.0) && approx(segments[0].3, 3000.0 / 7000.0));
    assert!(approx(segments[1].0, 0.6) && approx(segments[1].1, 1.0));
    assert!(approx(segments[1].2, 3000.0 / 7000.0));
    assert!(approx(segments[1].3, 4000.0 / 7000.0));

    // A bar shorter than the clip shows only the first kept part.
    let short = audio_waveform_segments(
        10_000,
        2000,
        trim,
        &[MediaCut {
            start_ms: 4000,
            end_ms: 6000,
        }],
    );
    assert_eq!(short.len(), 1);
    assert!(approx(short[0].1, 0.3), "file 1000..3000: {:?}", short[0]);

    // Hostile input: no segments, no panic.
    assert!(audio_waveform_segments(0, 7000, None, &[]).is_empty());
    assert!(audio_waveform_segments(10_000, 0, None, &[]).is_empty());
    let hostile = audio_waveform_segments(
        10_000,
        10_000,
        None,
        &[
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
    );
    assert_eq!(hostile.len(), 2, "merged hostile cuts: {hostile:?}");
    assert!(approx(hostile[0].0, 0.0) && approx(hostile[0].1, 0.2));
    assert!(approx(hostile[1].0, 0.35) && approx(hostile[1].1, 0.8));
    assert!(approx(hostile[1].2, 0.2) && approx(hostile[1].3, 0.45));
}

#[test]
fn m109_s7_split_plain_clip_selects_middle_part_and_deletes_in_one_undo() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m109-s7-plain-split",
        "title": "Plain split",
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
                        "autoplay": false
                    },
                    "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                    "timing": { "start_ms": 0, "end_ms": 10000 }
                }]
            }]
        }]
    }))
    .expect("plain course");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    if let Ok(mut durations) = h.editor.video_durations.lock() {
        durations.insert("clip.mp4".to_owned(), Some(10_000));
    }
    h.idle_frame();
    h.idle_frame();

    // Select the clip and split at 3 s and 6 s.
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    h.click_at(pos2(bar.min.x + bar.width() * 0.15, bar.center().y));
    h.editor.ui.timeline.playhead_ms = 3000;
    h.idle_frame();
    let split_btn = h
        .editor
        .ui
        .timeline
        .media_split_button_rect
        .expect("split button");
    h.click_at(split_btn.center());
    h.editor.ui.timeline.playhead_ms = 6000;
    h.idle_frame();
    let split_btn = h
        .editor
        .ui
        .timeline
        .media_split_button_rect
        .expect("split button");
    h.click_at(split_btn.center());
    h.idle_frame();
    assert_eq!(vid_splits(&h), vec![3000, 6000]);

    // Accessibility tree exposes all 3 split parts.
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

    // Click the middle part (4.5 s) -> selects (3000, 6000), Delete removes it.
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    h.click_at(pos2(bar.min.x + bar.width() * 0.45, bar.center().y));
    let sel = h
        .editor
        .ui
        .timeline
        .media_selection
        .clone()
        .expect("middle split part selected");
    assert_eq!(sel.kind, MediaSelectionKind::KeptPart);
    assert_eq!((sel.start_file_ms, sel.end_file_ms), (3000, 6000));

    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 3000,
            end_ms: 6000
        }],
        "Delete removed only the middle split part"
    );
    undo(&mut h);
    assert!(vid_cuts(&h).is_empty(), "one undo restores the middle part");
}

#[test]
fn m109_s7_edge_drag_shrinks_removed_part_from_start_and_end_in_one_undo() {
    let mut h = harness();
    let join = h.editor.ui.timeline.media_join_rects[&("vid".to_owned(), 4000)];
    h.click_at(join.center());
    h.idle_frame();

    // Drag Start right by 500 ms: [4000, 6000) -> [4500, 6000).
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    let start_handle =
        h.editor.ui.timeline.media_edge_handle_rects[&("vid".to_owned(), 4000, MediaEdge::Start)];
    let dx_500 = bar.width() * (500.0 / 7000.0);
    h.drag_by(start_handle.center(), vec2(dx_500, 0.0), 5, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4500,
            end_ms: 6000
        }],
        "dragging Start right shrank the removed part by 500 ms"
    );
    undo(&mut h);
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }],
        "one undo reverted Start shrink"
    );

    // Re-select the join and drag End left by 500 ms: [4000, 6000) -> [4000, 5500).
    let join = h.editor.ui.timeline.media_join_rects[&("vid".to_owned(), 4000)];
    h.click_at(join.center());
    h.idle_frame();
    let end_handle =
        h.editor.ui.timeline.media_edge_handle_rects[&("vid".to_owned(), 4000, MediaEdge::End)];
    h.drag_by(end_handle.center(), vec2(-dx_500, 0.0), 5, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 5500
        }],
        "dragging End left shrank the removed part by 500 ms"
    );
    undo(&mut h);
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }],
        "one undo reverted End shrink"
    );
}

#[test]
fn m109_s7_cmd_deselect_shift_multiselect_double_click_and_fractional_cues() {
    // (a) Cmd/Ctrl+click deselecting a clip clears media_selection and Delete does not cut it.
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    assert!(h.editor.ui.timeline.media_selection.is_some());
    h.click_at_with(bar_pos_at_slide_ms(&h, 2300.0), Modifiers::COMMAND);
    h.idle_frame();
    assert!(!h.editor.selection.contains("vid"), "clip deselected");
    assert!(
        h.editor.ui.timeline.media_selection.is_none(),
        "deselecting clears media_selection"
    );
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }],
        "Delete did not cut the deselected clip"
    );

    // (b) Shift+click multi-selecting clears media_selection so Delete deletes the objects.
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    assert!(h.editor.ui.timeline.media_selection.is_some());
    let tiny_row = h.editor.ui.timeline.object_row_rects["tiny"];
    h.click_at_with(
        pos2(tiny_row.min.x + 8.0, tiny_row.center().y),
        Modifiers::SHIFT,
    );
    h.idle_frame();
    assert!(h.editor.selection.is_multi());
    assert!(
        h.editor.ui.timeline.media_selection.is_none(),
        "multi-select clears media_selection"
    );
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    let slide = h.editor.session.course.slide("s1").expect("slide");
    assert!(slide.object("vid").is_none(), "vid deleted");
    assert!(slide.object("tiny").is_none(), "tiny deleted");

    // (c) Double-clicking a clip bar still opens Timing...
    let mut h = harness();
    assert!(h.editor.ui.timeline.timing_dialog.is_none());
    h.double_click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    assert!(
        h.editor.ui.timeline.timing_dialog.is_some(),
        "double-clicking a clip bar opens Timing dialog"
    );

    // (d) Fractional cues at 3999.7 (kept) and 5999.7 (removed) respect [4000, 6000).
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m109-s7-frac-cues",
        "title": "Fractional cues",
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
                        "cuts": [{ "start_ms": 4000, "end_ms": 6000 }],
                        "cues": [
                            { "id": "cue-before", "at_ms": 3999.7, "name": "Before" },
                            { "id": "cue-inside", "at_ms": 5999.7, "name": "Inside" }
                        ]
                    },
                    "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                    "timing": { "start_ms": 0, "end_ms": 8000 }
                }]
            }]
        }]
    }))
    .expect("fractional cue course");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    if let Ok(mut durations) = h.editor.video_durations.lock() {
        durations.insert("clip.mp4".to_owned(), Some(10_000));
    }
    h.idle_frame();
    h.idle_frame();
    let rects = &h.editor.ui.timeline.cue_marker_rects;
    assert!(
        rects.contains_key(&("vid".to_owned(), "cue-before".to_owned())),
        "kept fractional cue at 3999.7 is drawn"
    );
    assert!(
        !rects.contains_key(&("vid".to_owned(), "cue-inside".to_owned())),
        "removed fractional cue at 5999.7 is hidden"
    );
}

#[test]
fn m109_split_and_remove_stay_in_the_header_at_laptop_sizes() {
    for size in [(1280.0, 720.0), (1440.0, 900.0), (1920.0, 1080.0)] {
        let mut h = TestHarness::new_with_size(cut_course(), size);
        h.editor.ui.dock.enabled = true;
        h.idle_frame();
        h.idle_frame();
        let t = &h.editor.ui.timeline;
        let split = t.media_split_button_rect.expect("split button");
        let remove = t.media_remove_button_rect.expect("remove button");
        let duration = t.duration_edit_rect.expect("duration field");
        assert!(
            split.max.x <= remove.min.x,
            "{size:?}: {split:?} {remove:?}"
        );
        assert!(
            remove.max.x <= duration.min.x,
            "{size:?}: Remove {remove:?} runs into the duration field {duration:?}"
        );
        // The short label keeps the full name for screen readers.
        assert!(
            h.last_widgets
                .iter()
                .any(|node| node.label.as_deref() == Some("Split at playhead")),
            "{size:?}: Split has no accessible name"
        );
    }
}

#[test]
fn m109_cut_marks_contrast_with_the_bar_of_a_selected_clip() {
    let mut h = harness();
    let p = coursecraft_render::palette(&h.ctx);
    assert_eq!(
        crate::timeline::cuts::mark_ink(&h.editor, "vid", &p),
        p.text_secondary
    );
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    assert_eq!(
        crate::timeline::cuts::mark_ink(&h.editor, "vid", &p),
        egui::Color32::WHITE
    );
}

#[test]
fn m109_s7_edge_edit_uses_visible_index_with_pre_trim_hidden_cut() {
    let course: Course = serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m109-s7-hidden-cut-index",
        "title": "Hidden cut before trim",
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
                        "trim": { "start_ms": 2000, "end_ms": 10000 },
                        "cuts": [
                            { "start_ms": 500, "end_ms": 1500 },
                            { "start_ms": 4000, "end_ms": 6000 }
                        ]
                    },
                    "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                    "timing": { "start_ms": 0, "end_ms": 6000 }
                }]
            }]
        }]
    }))
    .expect("valid course");
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    if let Ok(mut durations) = h.editor.video_durations.lock() {
        durations.insert("clip.mp4".to_owned(), Some(10_000));
    }
    h.idle_frame();
    h.idle_frame();

    let join = h
        .editor
        .ui
        .timeline
        .media_join_rects
        .get(&("vid".to_owned(), 4000))
        .copied()
        .expect("visible join rect at 4000");
    h.click_at(join.center());
    h.idle_frame();

    // Right moves focus from join to its Start edge grip; another Right moves it by +100 ms.
    let undo_before = h.editor.session.undo_len();
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();

    let cuts = match &h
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
        other => panic!("expected video: {other:?}"),
    };
    assert_eq!(
        cuts,
        vec![
            MediaCut {
                start_ms: 500,
                end_ms: 1500,
            },
            MediaCut {
                start_ms: 4100,
                end_ms: 6000,
            },
        ],
        "visible cut [4000, 6000) moved to [4100, 6000) while preserving hidden [500, 1500)"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before + 1,
        "edge edit applies in one undo step"
    );
}
