//! M102 s4: global `C` cue key during playback, numbered ruler cues, and the
//! vertical snap guide.

use coursecraft_course::{Course, Transcript, TranscriptWord, to_transcript_json};
use egui::{Event, Key, Modifiers, PointerButton, pos2};

use crate::test_harness::TestHarness;

fn course_with_cues() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m102-s4",
            "title": "Cues and Snap Guide",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "cue_points": [
                        { "id": "cue-a", "name": "First", "at_ms": 1000 },
                        { "id": "cue-b", "name": "Second", "at_ms": 2500 },
                        { "id": "cue-c", "name": "Third", "at_ms": 4000 }
                    ],
                    "objects": [
                        {
                            "id": "txt1",
                            "name": "Title text",
                            "kind": { "type": "text", "text": "Hello title" },
                            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("s4 course")
}

fn cue_times(h: &TestHarness) -> Vec<u32> {
    h.editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .cue_points
        .iter()
        .map(|cue| cue.at_ms)
        .collect()
}

fn press_c(h: &mut TestHarness) {
    h.press(Key::C, Modifiers::NONE);
}

#[test]
fn m102_s4_c_adds_cue_during_playback_without_timeline_focus_and_blocks_in_text_input() {
    let mut h = TestHarness::new(course_with_cues());
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 320.0;
    h.editor.ui.timeline.focused = false;
    h.idle_frame();
    h.idle_frame();

    // Start playback, seek to about 1500 ms, keep Timeline unfocused.
    h.editor.toggle_timeline_playback(10_000);
    assert!(h.editor.timeline_playback.is_playing(), "playback started");
    h.editor.ui.timeline.playhead_ms = 1500;
    let now = h.editor.timeline_mono_ms;
    h.editor.timeline_playback.seek_to(1500, 10_000, now);
    h.editor.ui.timeline.focused = false;

    let undo_before = h.editor.session.undo_len();
    let cues_before = cue_times(&h);
    press_c(&mut h);
    h.idle_frame();
    assert!(
        h.editor.timeline_playback.is_playing(),
        "playback keeps running after adding a cue"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before + 1,
        "adding a cue during playback is one undo step"
    );
    let cues_after = cue_times(&h);
    assert_eq!(cues_after.len(), cues_before.len() + 1);
    let added = cues_after
        .iter()
        .copied()
        .find(|ms| !cues_before.contains(ms))
        .expect("a new cue was added");
    assert!(
        (1400..=1700).contains(&added),
        "cue added at about the 1500 ms playhead, got {added}"
    );

    // Paused with Timeline unfocused: C adds nothing.
    h.editor.toggle_timeline_playback(10_000);
    assert!(!h.editor.timeline_playback.is_playing(), "playback paused");
    h.editor.ui.timeline.focused = false;
    h.editor.ui.timeline.playhead_ms = 2500;
    let undo_before = h.editor.session.undo_len();
    press_c(&mut h);
    h.idle_frame();
    assert_eq!(
        cue_times(&h),
        cues_after,
        "C while paused and unfocused adds no cue"
    );
    assert_eq!(h.editor.session.undo_len(), undo_before);

    // Playing again, but a text field (inline edit) has focus: C adds nothing.
    h.editor.toggle_timeline_playback(10_000);
    assert!(h.editor.timeline_playback.is_playing(), "playback resumed");
    h.editor.ui.timeline.focused = false;
    h.idle_frame();
    let title_pos = h
        .find_text_in("Hello title", h.central_panel_rect())
        .expect("title visible on canvas");
    h.advance_time(0.5);
    h.double_click_at(title_pos);
    h.idle_frame();
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "double-click enters inline text edit"
    );
    let undo_before = h.editor.session.undo_len();
    press_c(&mut h);
    h.idle_frame();
    assert_eq!(
        cue_times(&h),
        cues_after,
        "C inside a text field adds no cue"
    );
    assert_eq!(h.editor.session.undo_len(), undo_before);
}

#[test]
fn m102_s4_ruler_cue_markers_paint_sequential_numbers() {
    let mut h = TestHarness::new(course_with_cues());
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 320.0;
    h.idle_frame();
    h.idle_frame();

    let shapes = h.frame_shapes(Vec::new());
    let rects = h.editor.ui.timeline.slide_cue_rects.clone();
    assert_eq!(rects.len(), 3, "three slide cue markers: {rects:?}");

    let texts_in = |rect: egui::Rect| -> Vec<String> {
        shapes
            .iter()
            .filter_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if rect.contains(t.visual_bounding_rect().center()) => {
                    Some(t.galley.text().to_owned())
                }
                _ => None,
            })
            .collect()
    };

    // Chronological order: cue-a (1000), cue-b (2500), cue-c (4000).
    for (cue_id, expected) in [("cue-a", "1"), ("cue-b", "2"), ("cue-c", "3")] {
        let rect = rects.get(cue_id).expect("cue marker rect");
        assert!(
            rect.height() <= crate::timeline::TIME_RULER_HEIGHT,
            "marker {cue_id} fits inside the ruler height: {rect:?}"
        );
        let texts = texts_in(*rect);
        assert!(
            texts.iter().any(|t| t == expected),
            "marker {cue_id} paints its number {expected}, found {texts:?} in {rect:?}"
        );
    }
}

/// Whether any (possibly nested) shape is a vertical line segment at `x`
/// spanning a tall range.
fn has_vertical_line_at(shapes: &[egui::epaint::ClippedShape], x: f32) -> bool {
    fn shape_hit(shape: &egui::Shape, x: f32) -> bool {
        match shape {
            egui::Shape::Vec(parts) => parts.iter().any(|s| shape_hit(s, x)),
            egui::Shape::LineSegment { points, stroke: _ } => {
                (points[0].x - x).abs() <= 1.5
                    && (points[1].x - x).abs() <= 1.5
                    && (points[1].y - points[0].y).abs() > 40.0
            }
            _ => false,
        }
    }
    shapes.iter().any(|cs| shape_hit(&cs.shape, x))
}

#[test]
fn m102_s4_vertical_snap_guide_appears_when_snapping_to_cue_or_transcript_word_and_clears_with_shift()
 {
    // Part A: snapping an object start to a slide cue at 2000 ms.
    let mut course = course_with_cues();
    if let Some(slide) = course.slide_mut("s1") {
        slide.cue_points = vec![coursecraft_course::SlideCue {
            id: "cue-snap".to_owned(),
            name: "Snap target".to_owned(),
            at_ms: 2000,
        }];
    }
    let mut h = TestHarness::new(course);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 320.0;
    h.idle_frame();
    h.idle_frame();

    let bar = *h
        .editor
        .ui
        .timeline
        .object_bar_rects
        .get("txt1")
        .expect("txt bar");
    let px_per_ms = bar.width() / 10_000.0;
    let x_at = |ms: f32| bar.min.x + ms * px_per_ms;
    let left_handle = *h
        .editor
        .ui
        .timeline
        .object_left_handle_rects
        .get("txt1")
        .expect("txt left handle");

    h.frame(vec![Event::PointerMoved(left_handle.center())]);
    h.frame(vec![Event::PointerButton {
        pos: left_handle.center(),
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    let target = pos2(x_at(2000.0), left_handle.center().y);
    let shapes = h.frame_shapes(vec![Event::PointerMoved(target)]);
    assert_eq!(
        h.editor.ui.timeline.active_snap_ms,
        Some(2000),
        "object start snapped to the cue at 2000 ms"
    );
    let guide_x = h
        .editor
        .ui
        .timeline
        .snap_guide_x
        .expect("snap guide painted while snapped to a cue");
    assert!(
        (guide_x - x_at(2000.0)).abs() <= 1.5,
        "guide at the cue x, got {guide_x} want {}",
        x_at(2000.0)
    );
    assert!(
        has_vertical_line_at(&shapes, guide_x),
        "a vertical guide shape is painted at the snap x"
    );

    // Holding Shift mid-drag bypasses snapping and clears the guide.
    h.frame(vec![Event::ModifiersChanged(Modifiers::SHIFT)]);
    h.frame(vec![Event::PointerMoved(target)]);
    assert_eq!(
        h.editor.ui.timeline.active_snap_ms, None,
        "Shift bypasses cue snapping"
    );
    assert_eq!(
        h.editor.ui.timeline.snap_guide_x, None,
        "guide clears while Shift is held"
    );
    h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);

    // Releasing the drag clears the guide too.
    h.frame(vec![Event::PointerButton {
        pos: target,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.snap_guide_x, None,
        "guide clears on release"
    );
    assert_eq!(h.editor.ui.timeline.active_snap_ms, None);

    // Part B: snapping an object start to a transcript word start at 1400 ms.
    let transcript = Transcript {
        schema_version: 1,
        model: "test".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 3000,
        words: vec![
            TranscriptWord {
                text: "Alpha".to_owned(),
                start_ms: 0,
                end_ms: 400,
                confidence: None,
            },
            TranscriptWord {
                text: "beta".to_owned(),
                start_ms: 400,
                end_ms: 1500,
                confidence: None,
            },
            TranscriptWord {
                text: "gamma".to_owned(),
                start_ms: 1500,
                end_ms: 3000,
                confidence: None,
            },
        ],
    };
    let bytes = to_transcript_json(&transcript).expect("transcript json");
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m102-s4-word",
            "title": "Word Snap Guide",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "objects": [
                        {
                            "id": "aud1",
                            "name": "Narration clip",
                            "kind": { "type": "audio", "src": "narration.wav", "autoplay": false },
                            "frame": { "x": 80.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 1000, "end_ms": 9000 }
                        },
                        {
                            "id": "txt1",
                            "name": "Title text",
                            "kind": { "type": "text", "text": "Hello title" },
                            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("word snap course");
    let mut h = TestHarness::new(course);
    h.editor.set_media(vec![
        ("narration.wav".into(), vec![3u8; 64].into()),
        ("narration.wav.transcript.json".into(), bytes.into()),
    ]);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 420.0;
    h.idle_frame();
    h.idle_frame();

    let bar = *h
        .editor
        .ui
        .timeline
        .object_bar_rects
        .get("txt1")
        .expect("txt bar");
    let px_per_ms = bar.width() / 10_000.0;
    let x_at = |ms: f32| bar.min.x + ms * px_per_ms;
    let left_handle = *h
        .editor
        .ui
        .timeline
        .object_left_handle_rects
        .get("txt1")
        .expect("txt left handle");

    h.frame(vec![Event::PointerMoved(left_handle.center())]);
    h.frame(vec![Event::PointerButton {
        pos: left_handle.center(),
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    // "beta" starts at media 400 ms; the clip starts at 1000 ms on the slide,
    // so the word start is at 1400 ms on the slide.
    let target = pos2(x_at(1400.0), left_handle.center().y);
    let _shapes = h.frame_shapes(vec![Event::PointerMoved(target)]);
    assert_eq!(
        h.editor.ui.timeline.active_snap_ms,
        Some(1400),
        "object start snapped to the transcript word start at 1400 ms"
    );
    let guide_x = h
        .editor
        .ui
        .timeline
        .snap_guide_x
        .expect("snap guide painted while snapped to a word start");
    assert!(
        (guide_x - x_at(1400.0)).abs() <= 1.5,
        "guide at the word start x, got {guide_x} want {}",
        x_at(1400.0)
    );
    h.frame(vec![Event::PointerButton {
        pos: target,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    h.idle_frame();
}
