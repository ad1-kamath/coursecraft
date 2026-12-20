//! M102 s4: global `C` cue key during playback, numbered ruler cues, and the
//! vertical snap guide.

use coursecraft_course::{Course, Transcript, TranscriptWord, to_transcript_json};
use coursecraft_render::{ThemeMode, contrast_ratio, palette};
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

    // Playing again, entering inline text edit: C must be blocked on the very
    // first frame after double-click (before the TextEdit acquires egui focus)
    // as well as once focused.
    h.editor.toggle_timeline_playback(10_000);
    assert!(h.editor.timeline_playback.is_playing(), "playback resumed");
    h.editor.ui.timeline.focused = false;
    h.idle_frame();
    let title_pos = h
        .find_text_in("Hello title", h.central_panel_rect())
        .expect("title visible on canvas");
    h.advance_time(0.5);
    h.double_click_at(title_pos);
    assert!(
        h.editor.ui.inline_edit.is_some(),
        "double-click enters inline text edit immediately"
    );
    let undo_before = h.editor.session.undo_len();
    press_c(&mut h);
    assert_eq!(
        cue_times(&h),
        cues_after,
        "C on the first frame of inline edit adds no cue"
    );
    assert_eq!(h.editor.session.undo_len(), undo_before);

    h.idle_frame();
    press_c(&mut h);
    h.idle_frame();
    assert_eq!(
        cue_times(&h),
        cues_after,
        "C inside a focused text field adds no cue"
    );
    assert_eq!(h.editor.session.undo_len(), undo_before);
}

fn text_shape_color(t: &egui::epaint::TextShape) -> Option<egui::Color32> {
    t.override_text_color
        .or_else(|| t.galley.job.sections.first().map(|s| s.format.color))
}

#[test]
fn m102_s4_ruler_cue_markers_paint_sequential_numbers() {
    // Store cues out of chronological order in JSON to verify the ruler sorts
    // them before numbering 1, 2, 3.
    let unsorted_course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m102-s4-unsorted",
            "title": "Unsorted Cues",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "cue_points": [
                        { "id": "cue-c", "name": "Third", "at_ms": 4000 },
                        { "id": "cue-a", "name": "First", "at_ms": 1000 },
                        { "id": "cue-b", "name": "Second", "at_ms": 2500 }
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
    .expect("unsorted cues course");

    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        let mut h =
            TestHarness::new_with_config(unsorted_course.clone(), (1280.0, 720.0), mode, 1.0, true);
        h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
        h.editor.ui.timeline.panel_height = 320.0;
        // Select cue-b so we check contrast for both unselected (p.accent) and
        // selected (p.text) badges in each theme.
        h.editor.ui.timeline.slide_cue_selected = Some((None, "cue-b".to_owned()));
        h.idle_frame();
        h.idle_frame();

        let p = palette(&h.ctx);
        let shapes = h.frame_shapes(Vec::new());
        let rects = h.editor.ui.timeline.slide_cue_rects.clone();
        assert_eq!(
            rects.len(),
            3,
            "three slide cue markers ({mode:?}): {rects:?}"
        );

        let texts_in = |rect: egui::Rect| -> Vec<(String, egui::Color32)> {
            shapes
                .iter()
                .filter_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if rect.contains(t.visual_bounding_rect().center()) => {
                        Some((
                            t.galley.text().to_owned(),
                            text_shape_color(t).expect("cue number has ink color"),
                        ))
                    }
                    _ => None,
                })
                .collect()
        };

        // Chronological order: cue-a (1000) -> 1, cue-b (2500) -> 2, cue-c (4000) -> 3.
        for (cue_id, expected, selected) in [
            ("cue-a", "1", false),
            ("cue-b", "2", true),
            ("cue-c", "3", false),
        ] {
            let rect = rects.get(cue_id).expect("cue marker rect");
            assert!(
                rect.height() <= crate::timeline::TIME_RULER_HEIGHT,
                "marker {cue_id} fits inside the ruler height ({mode:?}): {rect:?}"
            );
            let texts = texts_in(*rect);
            let (_, ink) = texts
                .iter()
                .find(|(t, _)| t == expected)
                .unwrap_or_else(|| {
                    panic!(
                        "marker {cue_id} paints chronological number {expected} ({mode:?}), found {texts:?} in {rect:?}"
                    )
                });
            let bg = if selected { p.text } else { p.accent };
            let cr = contrast_ratio(*ink, bg);
            assert!(
                cr >= 4.5,
                "marker {cue_id} ({mode:?}, selected={selected}) ink {ink:?} on {bg:?} must meet WCAG AA (4.5:1), got {cr:.2}"
            );
        }
    }
}

/// Whether a vertical dashed snap guide (multiple short `accent` dashes
/// spanning > 40 px) is painted at `x`.
fn has_dashed_snap_guide_at(
    shapes: &[egui::epaint::ClippedShape],
    x: f32,
    accent: egui::Color32,
) -> bool {
    fn collect(
        shape: &egui::Shape,
        x: f32,
        accent: egui::Color32,
        count: &mut usize,
        min_y: &mut f32,
        max_y: &mut f32,
    ) {
        match shape {
            egui::Shape::Vec(parts) => {
                for s in parts {
                    collect(s, x, accent, count, min_y, max_y);
                }
            }
            egui::Shape::LineSegment { points, stroke }
                if stroke.color == accent && (stroke.width - 1.5).abs() < 0.25 =>
            {
                let [a, b] = *points;
                let dy = (b.y - a.y).abs();
                if (a.x - x).abs() <= 1.5 && (b.x - x).abs() <= 1.5 && (1.0..=6.0).contains(&dy) {
                    *count += 1;
                    *min_y = min_y.min(a.y.min(b.y));
                    *max_y = max_y.max(a.y.max(b.y));
                }
            }
            _ => {}
        }
    }
    let mut count = 0usize;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for cs in shapes {
        collect(&cs.shape, x, accent, &mut count, &mut min_y, &mut max_y);
    }
    count >= 4 && (max_y - min_y) > 40.0
}

#[test]
fn m102_s4_vertical_snap_guide_appears_when_snapping_to_cue_or_transcript_word_and_clears_with_shift()
 {
    // Part A: snapping an object start to a slide cue at an off-grid time (2300 ms).
    let mut course = course_with_cues();
    if let Some(slide) = course.slide_mut("s1") {
        slide.cue_points = vec![coursecraft_course::SlideCue {
            id: "cue-snap".to_owned(),
            name: "Snap target".to_owned(),
            at_ms: 2300,
        }];
    }
    let mut h = TestHarness::new(course);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 320.0;
    h.idle_frame();
    h.idle_frame();

    let accent = palette(&h.ctx).accent;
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
    let target = pos2(x_at(2300.0), left_handle.center().y);
    let shapes = h.frame_shapes(vec![Event::PointerMoved(target)]);
    assert_eq!(
        h.editor.ui.timeline.active_snap_ms,
        Some(2300),
        "object start snapped to the cue at 2300 ms"
    );
    let guide_x = h
        .editor
        .ui
        .timeline
        .snap_guide_x
        .expect("snap guide painted while snapped to a cue");
    assert!(
        (guide_x - x_at(2300.0)).abs() <= 1.5,
        "guide at the cue x, got {guide_x} want {}",
        x_at(2300.0)
    );
    assert!(
        has_dashed_snap_guide_at(&shapes, guide_x, accent),
        "a dashed vertical snap guide is painted at the cue x"
    );

    // Holding Shift mid-drag bypasses snapping and clears the guide.
    h.frame(vec![Event::ModifiersChanged(Modifiers::SHIFT)]);
    let shift_shapes = h.frame_shapes(vec![Event::PointerMoved(target)]);
    assert_eq!(
        h.editor.ui.timeline.active_snap_ms, None,
        "Shift bypasses cue snapping"
    );
    assert_eq!(
        h.editor.ui.timeline.snap_guide_x, None,
        "guide clears while Shift is held"
    );
    assert!(
        !has_dashed_snap_guide_at(&shift_shapes, guide_x, accent),
        "dashed snap guide shape disappears while Shift is held"
    );
    h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);

    // Releasing the drag clears the guide immediately on the release frame.
    let release_shapes = h.frame_shapes(vec![Event::PointerButton {
        pos: target,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    assert_eq!(
        h.editor.ui.timeline.active_snap_ms, None,
        "active_snap_ms clears on release"
    );
    assert_eq!(
        h.editor.ui.timeline.snap_guide_x, None,
        "guide clears on release"
    );
    assert!(
        !has_dashed_snap_guide_at(&release_shapes, guide_x, accent),
        "dashed snap guide shape disappears on release"
    );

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

    let accent = palette(&h.ctx).accent;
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
    let word_shapes = h.frame_shapes(vec![Event::PointerMoved(target)]);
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
    assert!(
        has_dashed_snap_guide_at(&word_shapes, guide_x, accent),
        "a dashed vertical snap guide is painted at the transcript word x"
    );
    let word_release_shapes = h.frame_shapes(vec![Event::PointerButton {
        pos: target,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    assert_eq!(h.editor.ui.timeline.active_snap_ms, None);
    assert_eq!(h.editor.ui.timeline.snap_guide_x, None);
    assert!(
        !has_dashed_snap_guide_at(&word_release_shapes, guide_x, accent),
        "word snap guide disappears immediately on release"
    );
}

#[test]
fn m102_s4_bullet_drag_snap_guide_clears_immediately_on_release() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m102-s4-bullets",
            "title": "Bullet Snap Guide",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 5000,
                    "cue_points": [
                        { "id": "cue-snap", "name": "Snap target", "at_ms": 2300 }
                    ],
                    "objects": [
                        {
                            "id": "bullets",
                            "name": "Bullet list",
                            "kind": { "type": "text", "text": "First\nSecond\nThird" },
                            "frame": { "x": 80.0, "y": 80.0, "w": 300.0, "h": 140.0 },
                            "timing": { "start_ms": 500, "end_ms": 4500 },
                            "entrance": {
                                "effect": { "type": "fade" },
                                "sequence": "by_paragraph",
                                "duration_ms": 1800
                            }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("bullet course");

    let mut h = TestHarness::new(course);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 360.0;
    h.idle_frame();
    h.idle_frame();

    let toggle = h.editor.ui.timeline.bullet_toggle_rects["bullets"];
    h.click_at(toggle.center());
    h.idle_frame();

    let accent = palette(&h.ctx).accent;
    let obj_bar = h.editor.ui.timeline.object_bar_rects["bullets"];
    // Object timing is 500..4500 (4000 ms wide).
    let px_per_ms = obj_bar.width() / 4000.0;
    let track_min_x = obj_bar.min.x - 500.0 * px_per_ms;
    let x_at = |ms: f32| track_min_x + ms * px_per_ms;

    // Drag bullet 2 (starts at 500 + 1200 = 1700 ms, unclamped up to 4500 ms)
    // onto the cue at 2300 ms.
    let bullet_rect = h.editor.ui.timeline.bullet_bar_rects[&("bullets".into(), 2)];
    let start = bullet_rect.center();
    let delta_x = x_at(2300.0) - x_at(1700.0);
    let target = pos2(start.x + delta_x, start.y);

    h.frame(vec![Event::PointerMoved(start)]);
    h.frame(vec![Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    // First move starts the drag in render_bullet_row; the next drag frame runs
    // bullets::handle_drag and engages snapping.
    h.frame(vec![Event::PointerMoved(target)]);
    let drag_shapes = h.frame_shapes(vec![Event::PointerMoved(target)]);
    assert_eq!(
        h.editor.ui.timeline.active_snap_ms,
        Some(2300),
        "bullet drag snapped to cue at 2300 ms"
    );
    let guide_x = h
        .editor
        .ui
        .timeline
        .snap_guide_x
        .expect("snap guide painted while dragging bullet onto cue");
    assert!(
        has_dashed_snap_guide_at(&drag_shapes, guide_x, accent),
        "dashed snap guide is painted while dragging bullet"
    );

    // Release on the cue: the guide must clear on THIS exact release frame
    // (before any extra idle frame).
    let release_shapes = h.frame_shapes(vec![Event::PointerButton {
        pos: target,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    assert_eq!(
        h.editor.ui.timeline.active_snap_ms, None,
        "bullet release frame must not set active_snap_ms"
    );
    assert_eq!(
        h.editor.ui.timeline.snap_guide_x, None,
        "bullet release frame must not paint snap guide"
    );
    assert!(
        !has_dashed_snap_guide_at(&release_shapes, guide_x, accent),
        "dashed snap guide shape must be absent on the bullet release frame"
    );

    // Now drag bullet 2 while it already sits on 2300 ms (move away then back
    // to the same snapped offset so preview_ms == original and no command runs):
    // guide must still clear immediately on the release frame.
    h.idle_frame();
    let bullet_rect = h.editor.ui.timeline.bullet_bar_rects[&("bullets".into(), 2)];
    let same_pos = bullet_rect.center();
    let away_pos = pos2(same_pos.x + 20.0, same_pos.y);
    h.frame(vec![Event::PointerMoved(same_pos)]);
    h.frame(vec![Event::PointerButton {
        pos: same_pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    }]);
    h.frame(vec![Event::PointerMoved(away_pos)]);
    h.frame(vec![Event::PointerMoved(same_pos)]);
    assert_eq!(h.editor.ui.timeline.active_snap_ms, Some(2300));
    let undo_before = h.editor.session.undo_len();
    let noop_release_shapes = h.frame_shapes(vec![Event::PointerButton {
        pos: same_pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before,
        "releasing at the same snapped offset commits no command"
    );
    assert_eq!(h.editor.ui.timeline.active_snap_ms, None);
    assert_eq!(h.editor.ui.timeline.snap_guide_x, None);
    assert!(
        !has_dashed_snap_guide_at(&noop_release_shapes, guide_x, accent),
        "no-op bullet release on cue must not leave snap guide painted"
    );
}
