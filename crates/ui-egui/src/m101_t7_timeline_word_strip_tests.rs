//! M101 t7: Timeline word strip (zoom levels, click-to-seek, snap to word starts).

use coursecraft_course::{Course, Transcript, TranscriptWord, Trim, to_transcript_json};
use egui::{Event, Key, Modifiers};

use crate::test_harness::TestHarness;
use crate::timeline_transcript::{WordStripZoom, build_word_strip_items, zoom_mode};

fn word(text: &str, start_ms: u64, end_ms: u64) -> TranscriptWord {
    TranscriptWord {
        text: text.to_owned(),
        start_ms,
        end_ms,
        confidence: None,
    }
}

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
            word("lesson.", 1100, 1500),
            word("Next", 1500, 1900),
            word("sentence", 1900, 2300),
            word("here.", 2300, 2700),
            word("Extra", 2700, 3100),
        ],
    }
}

#[test]
fn m101_t7_word_strip_zoom_modes_and_trim_mapping() {
    assert_eq!(zoom_mode(120.0), WordStripZoom::Words);
    assert_eq!(zoom_mode(80.0), WordStripZoom::Words);
    assert_eq!(zoom_mode(45.0), WordStripZoom::Sentences);
    assert_eq!(zoom_mode(25.0), WordStripZoom::Sentences);
    assert_eq!(zoom_mode(10.0), WordStripZoom::SentenceStarts);
    assert_eq!(zoom_mode(0.0), WordStripZoom::SentenceStarts);

    let transcript = sample_transcript();
    let trim = Some(Trim {
        start_ms: 400,
        end_ms: Some(2000),
    });

    // Zoomed in: one item per visible word, mapped through trim + clip start.
    // Visible media starts are 400..2000 -> slide 1000..2600.
    let items = build_word_strip_items(&transcript, 1000, 3000, trim, 120.0);
    let summary: Vec<(&str, u32, u32, usize)> = items
        .iter()
        .map(|i| (i.label.as_str(), i.start_ms, i.end_ms, i.word_index))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("to", 1000, 1400, 1),
            ("the", 1400, 1700, 2),
            ("lesson.", 1700, 2100, 3),
            ("Next", 2100, 2500, 4),
            ("sentence", 2500, 2900, 5),
        ]
    );

    // Mid zoom: one item per sentence over the visible words.
    let items = build_word_strip_items(&transcript, 1000, 3000, trim, 45.0);
    assert_eq!(items.len(), 2, "{items:?}");
    assert_eq!(items[0].full_text, "to the lesson.");
    assert_eq!(items[0].label, "to the lesson.");
    assert_eq!(
        (items[0].start_ms, items[0].end_ms, items[0].word_index),
        (1000, 2100, 1)
    );
    assert_eq!(items[1].full_text, "Next sentence");
    assert_eq!(
        (items[1].start_ms, items[1].end_ms, items[1].word_index),
        (2100, 2900, 4)
    );

    // Zoomed out: first 2-3 words of each sentence plus an ellipsis.
    let items = build_word_strip_items(&transcript, 1000, 3000, trim, 10.0);
    assert_eq!(items.len(), 2, "{items:?}");
    assert_eq!(items[0].label, "to the lesson.");
    assert_eq!(items[0].full_text, "to the lesson.");
    assert_eq!(items[1].label, "Next sentence");
    assert_eq!(items[1].full_text, "Next sentence");

    // No trim, clip window cuts the tail: words past clip_end are dropped.
    let items = build_word_strip_items(&transcript, 1000, 2000, None, 120.0);
    assert_eq!(
        items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
        vec!["Welcome", "to", "the"]
    );
    assert_eq!(items[0].start_ms, 1000);
    assert_eq!(items[2].start_ms, 1800);

    // Zoomed out without trim: a 4-word sentence previews as 3 words + "…".
    let items = build_word_strip_items(&transcript, 0, 10_000, None, 10.0);
    assert_eq!(items[0].label, "Welcome to the …");
    assert_eq!(items[0].full_text, "Welcome to the lesson.");

    // Hostile zoom values fall back to sentence starts without panicking.
    let items = build_word_strip_items(&transcript, 0, 10_000, None, f32::NAN);
    assert!(!items.is_empty());
}

fn strip_course() -> Course {
    Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m101-t7",
            "title": "Word Strip Test",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "cue_points": [{ "id": "cue1", "name": "Cue1", "at_ms": 500 }],
                    "objects": [
                        {
                            "id": "aud1",
                            "name": "Narration clip",
                            "kind": { "type": "audio", "src": "narration.wav", "autoplay": false },
                            "frame": { "x": 80.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 1000, "end_ms": 9000 }
                        },
                        {
                            "id": "bullets",
                            "name": "Bullet list",
                            "kind": { "type": "text", "text": "Alpha\nBeta\nGamma" },
                            "frame": { "x": 80.0, "y": 300.0, "w": 400.0, "h": 100.0 },
                            "entrance": { "effect": { "type": "fade" }, "sequence": "by_paragraph",
                                "duration_ms": 3000, "easing": "linear" }
                        },
                        {
                            "id": "txt1",
                            "name": "Title text",
                            "kind": { "type": "text", "text": "Title" },
                            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("strip course")
}

/// Words mapped with clip start 1000: Welcome 1000, to 1400, the 1800,
/// lesson. 2100, Next 2500, sentence 2950, here. 3400, Extra 3700.
fn harness_with_transcript() -> TestHarness {
    let mut transcript = sample_transcript();
    // Make "sentence" start at media 1950 so its slide start (2950) is not a
    // multiple of 100 and snapping is distinguishable from the 100 ms grid.
    transcript.words[5] = word("sentence", 1950, 2350);
    transcript.words[6] = word("here.", 2350, 2750);
    transcript.words[7] = word("Extra", 2750, 3150);
    let bytes = to_transcript_json(&transcript).expect("transcript json");
    let mut h = TestHarness::new(strip_course());
    h.editor.set_media(vec![
        ("narration.wav".into(), vec![3u8; 64].into()),
        ("narration.wav.transcript.json".into(), bytes.into()),
    ]);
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

#[test]
fn m101_t7_clicking_word_seeks_playhead_and_keeps_selection() {
    let mut h = harness_with_transcript();
    assert!(
        !h.editor.ui.timeline.word_chip_rects.is_empty(),
        "transcribed clip shows word chips"
    );
    // Select the text box, then click the "sentence" chip (word index 5).
    h.editor.selection.set_many(["txt1"]);
    h.editor.ui.timeline.playhead_ms = 0;
    h.idle_frame();
    let chip = h
        .editor
        .ui
        .timeline
        .word_chip_rects
        .iter()
        .find(|(_, index, _)| *index == 5)
        .expect("sentence chip")
        .2;
    h.click_at(chip.center());
    h.idle_frame();
    assert_eq!(
        h.editor.ui.timeline.playhead_ms, 2950,
        "seeked to the word start"
    );
    assert!(
        h.editor.selection.contains("txt1"),
        "selection unchanged by word click: {:?}",
        h.editor.selection.ids()
    );
    assert!(
        !h.editor.selection.contains("aud1"),
        "clicking a word must not select its clip"
    );
}

#[test]
fn m101_t7_object_bullet_and_cue_drags_snap_to_word_starts_and_shift_bypasses() {
    // Target: word "sentence" starts at slide 2950 ms. Drags aim at 2937 ms,
    // within PLAYHEAD_SNAP_PX of 2950 at this track width but off the 100 ms
    // grid (100 ms grid would give 2900; Shift's 10 ms grid gives 2930).
    let mut h = harness_with_transcript();
    let bar = *h
        .editor
        .ui
        .timeline
        .object_bar_rects
        .get("txt1")
        .expect("txt bar");
    let px_per_ms = bar.width() / 10_000.0;
    let x_at = |ms: f32| bar.min.x + ms * px_per_ms;

    // 1. Object left-edge (start) drag snaps to the word start.
    let left_handle = *h
        .editor
        .ui
        .timeline
        .object_left_handle_rects
        .get("txt1")
        .expect("txt left handle");
    h.drag_by(
        left_handle.center(),
        egui::vec2(x_at(2937.0) - left_handle.center().x, 0.0),
        6,
        Modifiers::NONE,
    );
    h.idle_frame();
    let txt_start = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("txt1")
        .unwrap()
        .0
        .timing
        .start_ms;
    assert_eq!(txt_start, 2950, "object start snapped to word start");

    // 2. Bullet start drag snaps: the last bullet starts at offset 2000 ms
    // (earlier bullets are clamped by their successor); move it near 2950 ms.
    h.idle_frame();
    let bullet_bar = *h
        .editor
        .ui
        .timeline
        .bullet_bar_rects
        .get(&("bullets".to_owned(), 2usize))
        .expect("bullet 2 bar");
    h.drag_by(
        bullet_bar.center(),
        egui::vec2((2950.0 - 2000.0 - 13.0) * px_per_ms, 0.0),
        6,
        Modifiers::NONE,
    );
    h.idle_frame();
    let starts = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("bullets")
        .unwrap()
        .0
        .entrance
        .as_ref()
        .unwrap()
        .custom_paragraph_starts()
        .unwrap_or(&[]);
    assert!(
        starts.contains(&2950),
        "bullet start snapped to word start, starts={starts:?}"
    );

    // 3. Slide cue drag snaps to the word start.
    let marker = *h
        .editor
        .ui
        .timeline
        .slide_cue_rects
        .get("cue1")
        .expect("cue marker");
    h.drag_by(
        marker.center(),
        egui::vec2(x_at(2937.0) - marker.center().x, 0.0),
        6,
        Modifiers::NONE,
    );
    h.idle_frame();
    let cue_at = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .cue_points
        .iter()
        .find(|cue| cue.id == "cue1")
        .map(|cue| cue.at_ms);
    assert_eq!(cue_at, Some(2950), "slide cue snapped to word start");

    // Shift bypasses word snapping for the object start drag.
    let mut h = harness_with_transcript();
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
    h.drag_by(
        left_handle.center(),
        egui::vec2(x_at(2937.0) - left_handle.center().x, 0.0),
        6,
        Modifiers::SHIFT,
    );
    h.idle_frame();
    let txt_start = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .object("txt1")
        .unwrap()
        .0
        .timing
        .start_ms;
    assert_ne!(txt_start, 2950, "Shift must bypass word snapping");
    assert!(
        (2800..2950).contains(&txt_start),
        "Shift drag lands near the pointer without snapping to the word, got {txt_start}"
    );
}

#[test]
fn m101_t7_c_shortcut_still_adds_cue_with_word_strip_visible() {
    let mut h = harness_with_transcript();
    assert!(
        !h.editor.ui.timeline.word_chip_rects.is_empty(),
        "word strip visible for this regression test"
    );
    h.editor.ui.timeline.focused = true;
    h.editor.ui.timeline.playhead_ms = 4200;
    h.frame(vec![Event::Key {
        key: Key::C,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    h.frame(vec![Event::Key {
        key: Key::C,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    let times: Vec<u32> = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .cue_points
        .iter()
        .map(|cue| cue.at_ms)
        .collect();
    assert!(
        times.contains(&4200),
        "C added a cue at the playhead: {times:?}"
    );
}
