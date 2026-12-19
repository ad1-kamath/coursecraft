//! M101 t7: Timeline word strip (zoom levels, click-to-seek, snap to word starts).

use coursecraft_course::{Course, Transcript, TranscriptWord, Trim, to_transcript_json};
use egui::{Event, Key, Modifiers};

use crate::test_harness::TestHarness;
use crate::timeline_transcript::{
    WordStripZoom, build_word_strip_items, collect_word_snap_ms, zoom_mode,
};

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
            ("sentence", 2500, 2600, 5),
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
        (2100, 2600, 4)
    );

    // Zoomed out: first 2-3 words of each sentence plus an ellipsis.
    let items = build_word_strip_items(&transcript, 1000, 3000, trim, 10.0);
    assert_eq!(
        items
            .iter()
            .map(|i| (i.label.as_str(), i.full_text.as_str(), i.end_ms))
            .collect::<Vec<_>>(),
        vec![
            ("to the lesson.", "to the lesson.", 2100),
            ("Next sentence", "Next sentence", 2600),
        ]
    );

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

#[test]
fn m101_t7_scrolled_word_strip_stays_inside_row_viewport_and_clips_to_duration() {
    // 1. Short timeline with enough objects to scroll a transcribed clip off the
    // bottom initially and scroll the top transcribed clip behind the ruler.
    let mut objects = vec![serde_json::json!({
        "id": "aud_bottom",
        "name": "Bottom audio",
        "kind": { "type": "audio", "src": "narration.wav", "autoplay": false },
        "frame": { "x": 80.0, "y": 200.0, "w": 48.0, "h": 48.0 },
        "timing": { "start_ms": 1000, "end_ms": 9000 }
    })];
    for idx in 0..8 {
        objects.push(serde_json::json!({
            "id": format!("spacer_{idx}"),
            "name": format!("Spacer {idx}"),
            "kind": { "type": "text", "text": "Spacer" },
            "frame": { "x": 80.0, "y": 80.0, "w": 200.0, "h": 40.0 }
        }));
    }
    objects.push(serde_json::json!({
        "id": "aud_top",
        "name": "Top audio",
        "kind": { "type": "audio", "src": "narration.wav", "autoplay": false },
        "frame": { "x": 80.0, "y": 260.0, "w": 48.0, "h": 48.0 },
        "timing": { "start_ms": 1000, "end_ms": 9000 }
    }));

    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m101-t7-scroll",
            "title": "Word Strip Scroll Test",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "objects": objects
                }]
            }]
        })
        .to_string(),
    )
    .expect("scroll course");

    let transcript = sample_transcript();
    let bytes = to_transcript_json(&transcript).expect("transcript json");
    let mut h = TestHarness::new(course);
    h.editor.set_media(vec![
        ("narration.wav".into(), vec![3u8; 64].into()),
        ("narration.wav.transcript.json".into(), bytes.clone().into()),
    ]);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 160.0;
    h.idle_frame();
    h.idle_frame();

    // Unscrolled: row 0 starts at row_area.min.y (right below the time ruler),
    // and the horizontal scrollbar sits directly below row_area.max.y.
    let top_row = *h
        .editor
        .ui
        .timeline
        .object_row_rects
        .get("aud_top")
        .expect("aud_top row");
    let row_area_top = top_row.min.y;
    let hscroll_thumb = h
        .editor
        .ui
        .timeline
        .hscroll_thumb_rect
        .expect("hscroll thumb rect");
    let hscroll_top =
        hscroll_thumb.center().y - crate::timeline_bars::TIMELINE_HSCROLL_HEIGHT * 0.5;
    assert!(
        hscroll_top > row_area_top,
        "row viewport must have positive height: top={row_area_top}, hscroll_top={hscroll_top}"
    );

    // Before scrolling: aud_top chips are visible and inside row_area;
    // aud_bottom is scrolled off below hscroll_top and must produce no chips.
    assert!(
        h.editor
            .ui
            .timeline
            .word_chip_rects
            .iter()
            .any(|(id, _, _)| id == "aud_top"),
        "top audio word strip should be visible"
    );
    assert!(
        !h.editor
            .ui
            .timeline
            .word_chip_rects
            .iter()
            .any(|(id, _, _)| id == "aud_bottom"),
        "off-screen bottom audio word strip must not emit chips"
    );
    for (id, idx, rect) in &h.editor.ui.timeline.word_chip_rects {
        assert!(
            rect.min.y >= row_area_top - 0.5 && rect.max.y <= hscroll_top + 0.5,
            "chip ({id}, {idx}) {rect:?} escaped row viewport [{row_area_top}, {hscroll_top}]"
        );
    }

    // Scroll down so aud_top's transcript row moves behind the time ruler and
    // aud_bottom's transcript row scrolls into view.
    let scroll_pos = egui::pos2(top_row.center().x, (row_area_top + hscroll_top) * 0.5);
    for _ in 0..6 {
        h.scroll_over(scroll_pos, -120.0);
    }
    assert!(
        !h.editor
            .ui
            .timeline
            .word_chip_rects
            .iter()
            .any(|(id, _, _)| id == "aud_top"),
        "scrolled-off top audio word strip must not emit chips behind the ruler"
    );
    assert!(
        h.editor
            .ui
            .timeline
            .word_chip_rects
            .iter()
            .any(|(id, _, _)| id == "aud_bottom"),
        "bottom audio word strip should be visible after scrolling down"
    );
    for (id, idx, rect) in &h.editor.ui.timeline.word_chip_rects {
        assert!(
            rect.min.y >= row_area_top - 0.5 && rect.max.y <= hscroll_top + 0.5,
            "after scroll, chip ({id}, {idx}) {rect:?} escaped row viewport [{row_area_top}, {hscroll_top}]"
        );
    }

    // 2. Clips whose timing.end_ms (or timing.start_ms) exceeds slide duration_ms
    // must clamp snap targets and rendered chips to duration_ms.
    let short_course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m101-t7-short-dur",
            "title": "Short Duration Test",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 2500,
                    "objects": [
                        {
                            "id": "aud_over",
                            "name": "Overlong clip",
                            "kind": { "type": "audio", "src": "narration.wav", "autoplay": false },
                            "frame": { "x": 80.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 1000, "end_ms": 9000 }
                        },
                        {
                            "id": "aud_past",
                            "name": "Past end clip",
                            "kind": { "type": "audio", "src": "narration.wav", "autoplay": false },
                            "frame": { "x": 140.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                            "timing": { "start_ms": 3000, "end_ms": 5000 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("short course");
    let mut h_short = TestHarness::new(short_course);
    h_short.editor.set_media(vec![
        ("narration.wav".into(), vec![3u8; 64].into()),
        ("narration.wav.transcript.json".into(), bytes.into()),
    ]);
    h_short.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h_short.idle_frame();
    h_short.idle_frame();

    let cached = std::sync::Arc::clone(&h_short.editor.ui.timeline.cached_objects);
    let snaps = collect_word_snap_ms(&mut h_short.editor, &cached, 2500);
    // Words mapped with start_ms=1000: 1000, 1400, 1800, 2100, 2500, (2900, 3300, 3700 dropped).
    assert_eq!(snaps, vec![1000, 1400, 1800, 2100, 2500]);
    assert!(
        !h_short
            .editor
            .ui
            .timeline
            .word_chip_rects
            .iter()
            .any(|(id, idx, _)| id == "aud_past" || *idx > 4),
        "chips past slide duration_ms must not render: {:?}",
        h_short.editor.ui.timeline.word_chip_rects
    );
}

#[test]
fn m101_t7_row_reorder_accounts_for_transcript_subrow() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m101-t7-reorder",
            "title": "Word Strip Reorder Test",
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
                            "kind": { "type": "text", "text": "Title" },
                            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 }
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("reorder course");
    let bytes = to_transcript_json(&sample_transcript()).expect("transcript json");
    let mut h = TestHarness::new(course);
    h.editor.set_media(vec![
        ("narration.wav".into(), vec![3u8; 64].into()),
        ("narration.wav.transcript.json".into(), bytes.into()),
    ]);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 280.0;
    h.idle_frame();
    h.idle_frame();

    let order = |h: &TestHarness| -> Vec<String> {
        h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .objects
            .iter()
            .map(|o| o.id.clone())
            .collect()
    };
    // Display order is txt1 (row 0), aud1 (row 1), aud1's Transcript (row 2).
    assert_eq!(order(&h), vec!["aud1", "txt1"]);

    let txt_row = *h
        .editor
        .ui
        .timeline
        .object_row_rects
        .get("txt1")
        .expect("txt1 row");
    let aud_row = *h
        .editor
        .ui
        .timeline
        .object_row_rects
        .get("aud1")
        .expect("aud1 row");
    // Grab txt1 in its name header (clear of eye/lock icons on the right of the header).
    let grab = egui::pos2(txt_row.min.x + 30.0, txt_row.center().y);

    // Dragging near the bottom of aud1's main row (still above the 2-row
    // midpoint of aud1 + its Transcript sub-row) must NOT jump past aud1 yet.
    let upper_half_y = aud_row.max.y - 4.0;
    h.drag_by(
        grab,
        egui::vec2(0.0, upper_half_y - grab.y),
        6,
        Modifiers::NONE,
    );
    h.idle_frame();
    assert_eq!(
        order(&h),
        vec!["aud1", "txt1"],
        "dragging within the upper half of (aud1 + Transcript) must keep txt1 above aud1"
    );

    // Dragging across aud1's Transcript sub-row reorders txt1 below aud1.
    let transcript_mid_y = aud_row.max.y + crate::timeline::OBJECT_ROW_HEIGHT * 0.5;
    h.drag_by(
        grab,
        egui::vec2(0.0, transcript_mid_y - grab.y),
        8,
        Modifiers::NONE,
    );
    h.idle_frame();
    assert_eq!(
        order(&h),
        vec!["txt1", "aud1"],
        "dragging across the Transcript sub-row must reorder txt1 below aud1"
    );
}

#[test]
fn m101_t7_large_transcript_snap_cap_and_zoomed_in_culling() {
    let words: Vec<TranscriptWord> = (0..25_000u64)
        .map(|i| word("w", i * 5, i * 5 + 4))
        .collect();
    let transcript = Transcript {
        schema_version: 1,
        model: "test".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 125_000,
        words,
    };
    let bytes = to_transcript_json(&transcript).expect("large transcript json");
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "m101-t7-large",
            "title": "Large Transcript Test",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 125000,
                    "objects": [{
                        "id": "aud_big",
                        "name": "Long narration",
                        "kind": { "type": "audio", "src": "long.wav", "autoplay": false },
                        "frame": { "x": 80.0, "y": 200.0, "w": 48.0, "h": 48.0 },
                        "timing": { "start_ms": 0, "end_ms": 125000 }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("large course");

    let mut h = TestHarness::new(course);
    h.editor.set_media(vec![
        ("long.wav".into(), vec![3u8; 64].into()),
        ("long.wav.transcript.json".into(), bytes.into()),
    ]);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.zoom = 20.0;
    h.editor.ui.timeline.scroll_x = 0.0;
    h.idle_frame();
    h.idle_frame();

    let cached = std::sync::Arc::clone(&h.editor.ui.timeline.cached_objects);
    let snaps = collect_word_snap_ms(&mut h.editor, &cached, 125_000);
    assert_eq!(snaps.len(), 10_000, "snap targets must be capped at 10_000");
    assert!(
        snaps.windows(2).all(|w| w[0] < w[1]),
        "snap targets must be strictly sorted and deduplicated"
    );

    let chips = &h.editor.ui.timeline.word_chip_rects;
    assert!(
        !chips.is_empty(),
        "zoomed-in large transcript must render visible word chips"
    );
    assert!(
        chips.len() < 3_000,
        "zoomed-in culling should only emit visible subset, got {} of 25_000",
        chips.len()
    );
}
