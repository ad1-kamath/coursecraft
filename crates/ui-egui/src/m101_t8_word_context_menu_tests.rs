//! M101 t8: right-click (and Shift+F10) menu on Timeline word-strip chips.

use coursecraft_course::{Course, Timing, Transcript, TranscriptWord, to_transcript_json};

use crate::test_harness::TestHarness;
use crate::timeline_timing::{MIN_BAR_MS, plan_end_at};

fn word(text: &str, start_ms: u64, end_ms: u64) -> TranscriptWord {
    TranscriptWord {
        text: text.to_owned(),
        start_ms,
        end_ms,
        confidence: None,
    }
}

/// "safety" is media 1400..1800; with the clip starting at 1000 ms its slide
/// time is 2400..2800 (word index 3).
fn sample_transcript() -> Transcript {
    Transcript {
        schema_version: 1,
        model: "test".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 3100,
        words: vec![
            word("Welcome", 0, 400),
            word("to", 400, 800),
            word("the", 800, 1100),
            word("safety", 1400, 1800),
            word("lesson.", 1800, 2200),
        ],
    }
}

const SAFETY_INDEX: usize = 3;
const SAFETY_START_MS: u32 = 2400;
const SAFETY_END_MS: u32 = 2800;

fn base_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m101-t8",
            "title": "Word Menu Test",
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
                            "name": "Headline",
                            "kind": { "type": "text", "text": "Headline" },
                            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 }
                        },
                        {
                            "id": "late",
                            "name": "Late note",
                            "kind": { "type": "text", "text": "Late" },
                            "frame": { "x": 80.0, "y": 160.0, "w": 400.0, "h": 60.0 },
                            "timing": { "start_ms": 5000, "end_ms": 9000 }
                        },
                        {
                            "id": "bullets",
                            "name": "Bullet list",
                            "kind": { "type": "text", "text": "Alpha\nBeta\nGamma" },
                            "frame": { "x": 80.0, "y": 300.0, "w": 400.0, "h": 100.0 },
                            "timing": { "start_ms": 1000, "end_ms": 9000 },
                            "entrance": { "effect": { "type": "fade" }, "sequence": "by_paragraph",
                                "duration_ms": 3000, "easing": "linear" }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("base course")
}

fn layer_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m101-t8-layer",
            "title": "Word Menu Layer Test",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "layers": [{
                        "id": "lay1",
                        "name": "Narration layer",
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
                                "name": "Headline",
                                "kind": { "type": "text", "text": "Headline" },
                                "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 }
                            }
                        ]
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("layer course")
}

fn harness(course: Course, layer: Option<&str>) -> TestHarness {
    let bytes = to_transcript_json(&sample_transcript()).expect("transcript json");
    let mut h = TestHarness::new(course);
    h.editor.set_media(vec![
        ("narration.wav".into(), vec![3u8; 64].into()),
        ("narration.wav.transcript.json".into(), bytes.into()),
    ]);
    if let Some(layer) = layer {
        h.editor.selection.layer = Some(layer.to_owned());
    }
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 420.0;
    h.editor
        .ui
        .timeline
        .expanded_bullets
        .insert("bullets".to_owned());
    h.idle_frame();
    h.idle_frame();
    h
}

fn safety_chip(h: &TestHarness) -> egui::Rect {
    h.editor
        .ui
        .timeline
        .word_chip_rects
        .iter()
        .find(|(_, index, _)| *index == SAFETY_INDEX)
        .expect("safety chip")
        .2
}

fn undo(h: &mut TestHarness) {
    assert!(h.editor.run("edit.undo", serde_json::json!({})).is_some());
}

fn timing_of(h: &TestHarness, id: &str) -> Timing {
    h.editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object(id))
        .map(|(o, _)| o.timing)
        .expect("object")
}

fn open_safety_menu(h: &mut TestHarness) {
    h.right_click_at(safety_chip(h).center());
    h.idle_frame();
}

fn click_menu(h: &mut TestHarness, label: &str) {
    let pos = h.find_text(label).expect(label);
    h.click_at(pos);
    h.idle_frame();
}

#[test]
fn m101_t8_right_click_word_keeps_selection_and_starts_object_in_one_undo() {
    let mut h = harness(base_course(), None);
    h.editor.selection.set_many(["txt1"]);
    h.editor.ui.timeline.focused_bullet = Some(("bullets".to_owned(), 1));
    let before = h.editor.undo_len_for_test();
    open_safety_menu(&mut h);
    assert!(
        h.editor.selection.contains("txt1"),
        "right-clicking a word must keep the selected object: {:?}",
        h.editor.selection.ids()
    );
    assert!(
        !h.editor.selection.contains("aud1"),
        "right-clicking a word must not select its clip"
    );
    assert_eq!(
        h.editor.ui.timeline.focused_bullet,
        Some(("bullets".to_owned(), 1)),
        "right-clicking a word must not clear the focused bullet"
    );
    assert_eq!(
        h.editor.undo_len_for_test(),
        before,
        "opening the menu edits nothing"
    );
    click_menu(&mut h, "Start \"Headline\" here");
    assert_eq!(
        timing_of(&h, "txt1").start_ms,
        SAFETY_START_MS,
        "object starts at the word start"
    );
    assert_eq!(h.editor.undo_len_for_test(), before + 1, "one undo step");
    undo(&mut h);
    assert_eq!(
        timing_of(&h, "txt1").start_ms,
        0,
        "one undo restores the start"
    );

    // The same menu opens from the keyboard with Shift+F10 after tabbing to the chip.
    let mut h = harness(base_course(), None);
    h.editor.selection.set_many(["txt1"]);
    let safety_node_id = h
        .last_widgets
        .iter()
        .find(|w| {
            w.label
                .as_deref()
                .is_some_and(|label| label.starts_with("safety ("))
        })
        .expect("safety word widget")
        .id;
    let mut reached_safety = false;
    for _ in 0..300 {
        h.press(egui::Key::Tab, egui::Modifiers::NONE);
        if h.ctx.memory(|m| {
            m.focused()
                .is_some_and(|id| id.accesskit_id() == safety_node_id)
        }) {
            reached_safety = true;
            break;
        }
    }
    assert!(reached_safety, "Tab should focus the safety word chip");
    h.press(egui::Key::F10, egui::Modifiers::SHIFT);
    h.idle_frame();
    assert!(
        h.find_text("Start \"Headline\" here").is_some(),
        "Shift+F10 opens the word menu"
    );
    click_menu(&mut h, "Start \"Headline\" here");
    assert_eq!(timing_of(&h, "txt1").start_ms, SAFETY_START_MS);
}

#[test]
fn m101_t8_word_menu_end_here_sets_end_and_disables_before_start() {
    // The pure plan refuses an end that would make a bar shorter than MIN_BAR_MS.
    let late = [(
        "late".to_owned(),
        Timing {
            start_ms: 5000,
            end_ms: Some(9000),
        },
    )];
    assert_eq!(plan_end_at(&late, 10_000, SAFETY_END_MS, true), None);
    let early = [(
        "txt1".to_owned(),
        Timing {
            start_ms: 0,
            end_ms: None,
        },
    )];
    let plan = plan_end_at(&early, 10_000, SAFETY_END_MS, true).expect("valid end");
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(plan.changes[0].1.end_ms, Some(SAFETY_END_MS));
    assert_eq!(
        plan_end_at(&[], 10_000, SAFETY_END_MS, true),
        None,
        "nothing selected, nothing to end"
    );

    let mut h = harness(base_course(), None);
    h.editor.selection.set_many(["txt1"]);
    let before = h.editor.undo_len_for_test();
    open_safety_menu(&mut h);
    click_menu(&mut h, "End here");
    assert_eq!(
        timing_of(&h, "txt1").end_ms,
        Some(SAFETY_END_MS),
        "object ends at the word end"
    );
    assert_eq!(h.editor.undo_len_for_test(), before + 1, "one undo step");
    undo(&mut h);
    assert_eq!(
        timing_of(&h, "txt1").end_ms,
        None,
        "one undo restores the end"
    );

    // Disabled (with its reason) when the word ends before start + MIN_BAR_MS.
    let mut h = harness(base_course(), None);
    h.editor.selection.set_many(["late"]);
    let before = h.editor.undo_len_for_test();
    open_safety_menu(&mut h);
    let end_pos = h.find_text("End here").expect("End here entry");
    assert!(
        h.last_widgets
            .iter()
            .any(|w| w.disabled && w.label.as_deref() == Some("End here")),
        "End here is disabled when the word ends at {} < 5000 + {MIN_BAR_MS}",
        SAFETY_END_MS
    );
    h.hover_at(end_pos);
    h.advance_time(1.0);
    h.idle_frame();
    h.idle_frame();
    let tip = h.probe_tooltip(end_pos);
    assert!(
        h.find_text("End here").is_some(),
        "menu is still open after hovering End here (tip={tip:?})"
    );
    assert!(
        h.find_text("Word ends before the selected object starts")
            .is_some(),
        "disabled reason explains the refusal (tip={tip:?})"
    );
    h.click_at(end_pos);
    h.idle_frame();
    assert_eq!(
        timing_of(&h, "late").end_ms,
        Some(9000),
        "disabled entry changes nothing"
    );
    assert_eq!(h.editor.undo_len_for_test(), before);
}

#[test]
fn m101_t8_word_menu_start_this_bullet_here_sets_paragraph_start_in_one_undo() {
    let mut h = harness(base_course(), None);
    h.editor.selection.set_many(["bullets"]);
    h.editor.ui.timeline.focused_bullet = Some(("bullets".to_owned(), 1));
    let before = h.editor.undo_len_for_test();
    open_safety_menu(&mut h);
    assert_eq!(
        h.editor.ui.timeline.focused_bullet,
        Some(("bullets".to_owned(), 1)),
        "right-clicking a word keeps the focused bullet"
    );
    assert!(h.editor.selection.contains("bullets"));
    click_menu(&mut h, "Start this bullet here");
    let starts = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("bullets"))
        .and_then(|(o, _)| o.entrance.as_ref())
        .and_then(|e| e.custom_paragraph_starts())
        .map(<[u32]>::to_vec)
        .expect("custom paragraph starts");
    assert_eq!(
        starts.get(1),
        Some(&(SAFETY_START_MS - 1000)),
        "bullet 2 starts at word start minus the object start: {starts:?}"
    );
    assert_eq!(h.editor.undo_len_for_test(), before + 1, "one undo step");
    undo(&mut h);
    let reverted = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("bullets"))
        .and_then(|(o, _)| o.entrance.as_ref())
        .and_then(|e| e.custom_paragraph_starts());
    assert_eq!(reverted, None, "one undo reverts to even spacing");
}

#[test]
fn m101_t8_word_menu_add_cue_here_adds_cue_at_word_start_in_one_undo() {
    // Base slide.
    let mut h = harness(base_course(), None);
    let before = h.editor.undo_len_for_test();
    open_safety_menu(&mut h);
    click_menu(&mut h, "Add cue here");
    let slide = h.editor.session.course.slide("s1").expect("slide");
    assert!(
        slide.cue_points.iter().any(|c| c.at_ms == SAFETY_START_MS),
        "cue added at the word start: {:?}",
        slide.cue_points
    );
    assert_eq!(h.editor.undo_len_for_test(), before + 1, "one undo step");
    undo(&mut h);
    let slide = h.editor.session.course.slide("s1").expect("slide");
    assert!(
        slide.cue_points.iter().all(|c| c.at_ms != SAFETY_START_MS),
        "one undo removes the cue"
    );

    // Layer being edited: the cue lands on the layer, not the base slide.
    let mut h = harness(layer_course(), Some("lay1"));
    let before = h.editor.undo_len_for_test();
    open_safety_menu(&mut h);
    click_menu(&mut h, "Add cue here");
    let slide = h.editor.session.course.slide("s1").expect("slide");
    let layer = slide.layer("lay1").expect("layer");
    assert!(
        layer.cue_points.iter().any(|c| c.at_ms == SAFETY_START_MS),
        "layer cue added at the word start: {:?}",
        layer.cue_points
    );
    assert!(
        slide.cue_points.iter().all(|c| c.at_ms != SAFETY_START_MS),
        "the base slide gets no cue"
    );
    assert_eq!(h.editor.undo_len_for_test(), before + 1, "one undo step");
    undo(&mut h);
    let slide = h.editor.session.course.slide("s1").expect("slide");
    let layer = slide.layer("lay1").expect("layer");
    assert!(
        layer.cue_points.iter().all(|c| c.at_ms != SAFETY_START_MS),
        "one undo removes the layer cue"
    );
}

#[test]
fn m101_t8_clicking_word_preserves_space_play_and_c_cue_shortcuts() {
    let mut h = harness(base_course(), None);
    h.editor
        .set_timeline_playback(crate::timeline_playback::TimelinePlayback::with_backend(
            Box::new(Box::new(coursecraft_playback::NullBackend::new())
                as Box<dyn coursecraft_playback::MediaBackend>),
        ));
    h.editor.ui.timeline.focused = true;
    h.editor.ui.timeline.focused_bullet = Some(("bullets".to_owned(), 1));

    // Left-clicking a word chip seeks the playhead without trapping egui focus.
    h.click_at(safety_chip(&h).center());
    h.idle_frame();
    assert_eq!(h.editor.ui.timeline.playhead_ms, SAFETY_START_MS);
    assert!(
        h.ctx.memory(|m| m.focused().is_none()),
        "clicking a word chip must not trap egui focus"
    );

    // C still adds a cue point at the playhead.
    h.press(egui::Key::C, egui::Modifiers::NONE);
    h.idle_frame();
    let slide = h.editor.session.course.slide("s1").expect("slide");
    assert!(
        slide.cue_points.iter().any(|c| c.at_ms == SAFETY_START_MS),
        "C must add a cue at the word playhead after clicking a word: {:?}",
        slide.cue_points
    );

    // Space still toggles timeline playback on and off.
    h.press(egui::Key::Space, egui::Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor.timeline_playback.is_playing(),
        "Space must start playback after clicking a word"
    );
    h.press(egui::Key::Space, egui::Modifiers::NONE);
    h.idle_frame();
    assert!(
        !h.editor.timeline_playback.is_playing(),
        "Space must pause playback on second press"
    );

    // Focused bullet arrow nudging still works after clicking a word chip.
    let before_starts = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("bullets"))
        .and_then(|(o, _)| o.entrance.as_ref())
        .and_then(|e| e.custom_paragraph_starts())
        .map(<[u32]>::to_vec);
    h.press(egui::Key::ArrowRight, egui::Modifiers::NONE);
    h.idle_frame();
    let after_starts = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("bullets"))
        .and_then(|(o, _)| o.entrance.as_ref())
        .and_then(|e| e.custom_paragraph_starts())
        .map(<[u32]>::to_vec);
    assert_ne!(
        after_starts, before_starts,
        "ArrowRight must still nudge the focused bullet after clicking a word"
    );
    assert!(
        after_starts
            .as_ref()
            .and_then(|starts| starts.get(1))
            .is_some_and(|&ms| ms > 1000),
        "bullet 2 should nudge forward from its 1000 ms even offset: {after_starts:?}"
    );
}
