//! Hunt M109 area A: adversarial tests for cutting clips on the timeline.

use crate::test_harness::TestHarness;
use crate::timeline::cuts::{MediaEdge, MediaFocusKind, remove_state};
use coursecraft_course::{Course, MediaCut, ObjectKind};
use egui::{Key, Modifiers, Pos2, pos2};

/// Slide 10000 ms. `vid`: file 10000 probed, trim start 1000, one
/// removed part [4000, 6000), splits at 2500 and 8000, bar 1000..8000.
fn cut_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "huntm109-a-cuts",
        "title": "Hunt M109 A",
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
                                { "id": "cue-kept", "at_ms": 2000, "name": "Kept" }
                            ]
                        },
                        "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                        "timing": { "start_ms": 1000, "end_ms": 8000 }
                    }
                ]
            }]
        }]
    }))
    .expect("valid cut course")
}

fn harness_with(course: Course) -> TestHarness {
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    if let Ok(mut durations) = h.editor.video_durations.lock() {
        durations.insert("clip.mp4".to_owned(), Some(10_000));
    }
    h.idle_frame();
    h.idle_frame();
    h
}

fn harness() -> TestHarness {
    harness_with(cut_course())
}

fn bar_pos_at_slide_ms(h: &TestHarness, slide_ms: f32) -> Pos2 {
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    let x = bar.min.x + ((slide_ms - 1000.0) / 7000.0) * bar.width();
    pos2(x, bar.center().y)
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

fn vid_trim(h: &TestHarness) -> Option<coursecraft_course::Trim> {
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

fn vid_cues(h: &TestHarness) -> Vec<coursecraft_course::Cue> {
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
        ObjectKind::Video { cues, .. } => cues.clone(),
        other => panic!("vid is not video: {other:?}"),
    }
}

/// Hunt A1: Delete must not cut a clip that has been locked.
#[test]
fn huntm109_a_delete_cuts_locked_clip() {
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    assert!(
        h.editor.ui.timeline.media_selection.is_some(),
        "a part is selected on the clip"
    );
    assert!(
        h.editor
            .run(
                "object.lock",
                serde_json::json!({ "slide": "s1", "object": "vid", "locked": true })
            )
            .is_some(),
        "clip locked through the Properties Lock toggle"
    );
    h.idle_frame();
    assert!(
        remove_state(&h.editor).is_err(),
        "header Remove button is disabled for the locked clip"
    );

    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }],
        "Delete must not cut a locked clip"
    );
}

/// Same clip with no cuts, for creating one through the timeline.
fn plain_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "huntm109-a-plain",
        "title": "Hunt M109 A plain",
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
                        "trim": { "start_ms": 1000 }
                    },
                    "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                    "timing": { "start_ms": 1000, "end_ms": 8000 }
                }]
            }]
        }]
    }))
    .expect("valid plain course")
}

/// Hunt A3: undoing the cut that created a removed part while its edge
/// handle is being dragged must not resurrect a cut on release.
#[test]
fn huntm109_a_undo_during_edge_drag_resurrects_cut() {
    let mut h = harness_with(plain_course());
    let from = bar_pos_at_slide_ms(&h, 2300.0);
    let to = bar_pos_at_slide_ms(&h, 7000.0);
    h.drag_by(from, to - from, 5, Modifiers::ALT);
    h.idle_frame();
    let remove = h
        .editor
        .ui
        .timeline
        .media_remove_button_rect
        .expect("remove button");
    h.click_at(remove.center());
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 2300,
            end_ms: 7000
        }]
    );

    // Select the removed part by clicking its join (one undo step: the cut).
    let join = h
        .editor
        .ui
        .timeline
        .media_join_rects
        .get(&("vid".to_owned(), 2300))
        .copied()
        .expect("join rect");
    h.click_at(join.center());
    h.idle_frame();
    let handle = h
        .editor
        .ui
        .timeline
        .media_edge_handle_rects
        .get(&("vid".to_owned(), 2300, MediaEdge::Start))
        .copied()
        .expect("start edge handle rect");

    // Press the handle and drag it right, keeping the pointer down.
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    let dx = bar.width() * (500.0 / 7000.0);
    h.frame(vec![egui::Event::PointerMoved(handle.center())]);
    h.frame(vec![egui::Event::PointerButton {
        pos: handle.center(),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    h.frame(vec![egui::Event::PointerMoved(
        handle.center() + egui::vec2(dx, 0.0),
    )]);
    assert!(
        h.editor.ui.timeline.media_edge_drag.is_some(),
        "edge drag running"
    );
    // Undo the cut while the drag is still running.
    h.press(Key::Z, Modifiers::COMMAND);
    // Release the pointer where the drag was.
    h.frame(vec![egui::Event::PointerButton {
        pos: handle.center() + egui::vec2(dx, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();
    assert!(
        vid_cuts(&h).is_empty(),
        "the cut stays undone after releasing an interrupted drag, got {:?}",
        vid_cuts(&h)
    );
}

/// Slide with one clip whose removed part touches a clip edge.
fn edge_cut_course(cut: MediaCut, timing_end: u32) -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "huntm109-a-edge-cut",
        "title": "Hunt M109 A edge cut",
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
                        "cuts": [{ "start_ms": cut.start_ms, "end_ms": cut.end_ms }]
                    },
                    "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                    "timing": { "start_ms": 0, "end_ms": timing_end }
                }]
            }]
        }]
    }))
    .expect("valid edge cut course")
}

/// Hunt A2: moving the start edge of a leading removed part right one
/// step must move it right by 100 ms, never restore the removed start.
#[test]
fn huntm109_a_leading_cut_edge_right_restores_removed_media() {
    let mut h = harness_with(edge_cut_course(
        MediaCut {
            start_ms: 0,
            end_ms: 2000,
        },
        8000,
    ));
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    h.click_at(pos2(bar.min.x + bar.width() * 0.3, bar.center().y));
    h.idle_frame();
    // Left walks onto the join (and selects the removed part), Right
    // walks to its start edge grip.
    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Join { start_file_ms: 0 })
    );
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Edge {
            removed_start_file_ms: 0,
            edge: MediaEdge::Start
        })
    );
    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 0,
            end_ms: 2000
        }],
        "Left at window start stays at 0"
    );
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 100,
            end_ms: 2000
        }],
        "Right on the start edge moves it right 100 ms"
    );
    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 0,
            end_ms: 2000
        }],
        "Left returns the leading cut start edge to 0"
    );
}

/// Hunt A2b: moving the end edge of a trailing removed part right one
/// step must never shrink it to 100 ms and restore the removed tail.
#[test]
fn huntm109_a_trailing_cut_edge_right_restores_removed_media() {
    let mut h = harness_with(edge_cut_course(
        MediaCut {
            start_ms: 5000,
            end_ms: 10000,
        },
        5000,
    ));
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    h.click_at(pos2(bar.min.x + bar.width() * 0.3, bar.center().y));
    h.idle_frame();
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Join {
            start_file_ms: 5000
        })
    );
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Edge {
            removed_start_file_ms: 5000,
            edge: MediaEdge::Start
        })
    );
    // Down moves to the end edge grip.
    h.press(Key::ArrowDown, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.media_focus.clone().map(|f| f.kind),
        Some(MediaFocusKind::Edge {
            removed_start_file_ms: 5000,
            edge: MediaEdge::End
        })
    );
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 5000,
            end_ms: 10000
        }],
        "Right on the end edge at the file end cannot restore the removed tail"
    );
    assert_eq!(vid_trim(&h), None);
    h.press(Key::ArrowLeft, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 5000,
            end_ms: 9900
        }],
        "Left on the trailing end edge moves it left 100 ms"
    );
    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 5000,
            end_ms: 10000
        }],
        "Right returns the trailing cut end edge to 10000"
    );
    assert_eq!(vid_trim(&h), None);
}

/// Hunt A1b: a removed part selected before locking can still be dragged
/// by its edge handle on the locked clip.
#[test]
fn huntm109_a_edge_drag_cuts_locked_clip() {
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
    assert!(
        h.editor
            .run(
                "object.lock",
                serde_json::json!({ "slide": "s1", "object": "vid", "locked": true })
            )
            .is_some(),
        "clip locked through the Properties Lock toggle"
    );
    h.idle_frame();
    let handle = h
        .editor
        .ui
        .timeline
        .media_edge_handle_rects
        .iter()
        .find(|((oid, _start, edge), _)| oid == "vid" && *edge == MediaEdge::Start)
        .map(|(_, rect)| *rect);
    if let Some(handle) = handle {
        let bar = h.editor.ui.timeline.object_bar_rects["vid"];
        let dx = bar.width() * (500.0 / 7000.0);
        h.drag_by(handle.center(), egui::vec2(dx, 0.0), 5, Modifiers::NONE);
        h.idle_frame();
    }
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }],
        "a locked clip's removed part must not move by edge drag"
    );
}

/// Slide 10000 ms with a clip whose bar ends at 5000 ms while its media
/// runs to 10000 ms (clip time 0..9000).
fn short_bar_course() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "huntm109-a-short-bar",
        "title": "Hunt M109 A short bar",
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
                        "trim": { "start_ms": 1000 }
                    },
                    "frame": { "x": 0, "y": 0, "w": 640, "h": 360 },
                    "timing": { "start_ms": 1000, "end_ms": 5000 }
                }]
            }]
        }]
    }))
    .expect("valid short bar course")
}

/// Hunt A5: Mark start / Mark end at playheads past the clip's bar must
/// not select a range that Delete then cuts in the clip's hidden tail.
#[test]
fn huntm109_a_marks_past_bar_end_cut_hidden_clip_tail() {
    let mut h = harness_with(short_bar_course());
    let bar = h.editor.ui.timeline.object_bar_rects["vid"];
    h.click_at(pos2(bar.min.x + bar.width() * 0.3, bar.center().y));
    h.idle_frame();
    // Both playheads are past the bar's end (5000 ms).
    h.editor.ui.timeline.playhead_ms = 7000;
    h.idle_frame();
    h.right_click_at(pos2(bar.min.x + bar.width() * 0.3, bar.center().y));
    h.idle_frame();
    let item = h.find_text_last("Mark start").expect("Mark start item");
    h.click_at(item);
    h.idle_frame();
    h.editor.ui.timeline.playhead_ms = 7500;
    h.idle_frame();
    h.right_click_at(pos2(bar.min.x + bar.width() * 0.3, bar.center().y));
    h.idle_frame();
    let item = h.find_text_last("Mark end").expect("Mark end item");
    h.click_at(item);
    h.idle_frame();
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    assert!(
        vid_cuts(&h).is_empty(),
        "marks placed past the clip's bar must not cut the clip, got {:?}",
        vid_cuts(&h)
    );
}

/// Hunt A4: after selecting a part and then a cue marker on the same
/// clip, arrow keys must not resurrect the part selection, and Delete
/// must remove the selected cue rather than cutting the clip.
#[test]
fn huntm109_a_cue_selected_arrow_delete_removes_cue_not_part() {
    let mut h = harness();
    h.click_at(bar_pos_at_slide_ms(&h, 2300.0));
    h.idle_frame();
    let cue_rect = h
        .editor
        .ui
        .timeline
        .cue_marker_rects
        .get(&("vid".to_owned(), "cue-kept".to_owned()))
        .copied()
        .expect("cue marker rect");
    h.click_at(cue_rect.center());
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.cue_selected,
        Some(("vid".to_owned(), "cue-kept".to_owned())),
        "cue selected"
    );
    assert!(h.editor.ui.timeline.media_selection.is_none());

    h.press(Key::ArrowRight, Modifiers::NONE);
    h.idle_frame();
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    assert!(
        vid_cues(&h).is_empty(),
        "Delete removed the selected cue, not a clip part"
    );
    assert_eq!(
        vid_cuts(&h),
        vec![MediaCut {
            start_ms: 4000,
            end_ms: 6000
        }],
        "clip cuts unchanged"
    );
}
