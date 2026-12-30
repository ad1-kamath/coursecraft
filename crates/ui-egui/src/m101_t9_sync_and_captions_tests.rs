//! M101 t9: Sync to narration (fuzzy match, flagged rows, editable times,
//! one-undo apply) and Captions from transcript (pre-filled editor, save in
//! one undo step).

use std::sync::Arc;

use coursecraft_course::{
    Course, ObjectKind, Sequence, Transcript, TranscriptWord, to_transcript_json,
};
use egui::epaint::ClippedShape;
use egui::{Key, LayerId, Modifiers, Rect};
use serde_json::json;

use crate::test_harness::{TestHarness, capture_layers, window_rects};
use crate::transcription::{
    ActiveTranscribeJob, DownloadPromptState, TranscribeModelInfo, TranscribeModelInstall,
};

fn transcript() -> Transcript {
    let words = [
        "Welcome",
        "to",
        "the",
        "course",
        "today",
        "Please",
        "do",
        "not",
        "rush",
        "Read",
        "each",
        "question",
        "carefully",
        "Answer",
        "at",
        "your",
        "own",
        "pace.",
    ];
    Transcript {
        schema_version: 1,
        model: "whisper-small-en".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: (words.len() as u64) * 300,
        words: words
            .iter()
            .enumerate()
            .map(|(i, text)| TranscriptWord {
                text: (*text).to_owned(),
                start_ms: (i as u64) * 300,
                end_ms: ((i + 1) as u64) * 300,
                confidence: Some(0.95),
            })
            .collect(),
    }
}

fn course_with(objects: serde_json::Value) -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "m101-t9",
            "title": "Sync and Captions Test",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 12000,
                    "objects": objects
                }]
            }]
        })
        .to_string(),
    )
    .expect("t9 course")
}

fn audio_object(id: &str, captions: Option<&str>) -> serde_json::Value {
    let mut kind = json!({ "type": "audio", "src": "narration.wav", "autoplay": false });
    if let Some(cap) = captions {
        kind["captions"] = json!(cap);
    }
    json!({
        "id": id,
        "name": "Narration clip",
        "kind": kind,
        "frame": { "x": 80.0, "y": 200.0, "w": 48.0, "h": 48.0 },
        "timing": { "start_ms": 0, "end_ms": 6000 }
    })
}

fn seed_transcript_media(h: &mut TestHarness) {
    h.editor
        .media
        .push("narration.wav".to_owned(), vec![7_u8; 2048].into());
    let bytes = to_transcript_json(&transcript()).expect("transcript json");
    h.editor
        .media
        .push("narration.wav.transcript.json".to_owned(), bytes.into());
}

fn sync_course() -> Course {
    course_with(json!([
        {
            "id": "txt1",
            "name": "Greeting",
            "kind": { "type": "text", "text": "Welcome to course" },
            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 },
            "timing": { "start_ms": 8000 }
        },
        {
            "id": "txt2",
            "name": "Absent text",
            "kind": { "type": "text", "text": "Quantum baking frogs orbit silently" },
            "frame": { "x": 80.0, "y": 160.0, "w": 400.0, "h": 60.0 },
            "timing": { "start_ms": 7000 }
        },
        {
            "id": "txt3",
            "name": "Instructions",
            "kind": {
                "type": "text",
                "text": "Please don't rush\nRead each question carefully\nAnswer at your own pace"
            },
            "frame": { "x": 80.0, "y": 240.0, "w": 480.0, "h": 140.0 },
            "timing": { "start_ms": 9000 }
        },
        audio_object("aud1", None)
    ]))
}

fn timing_start(h: &TestHarness, object_id: &str) -> u32 {
    h.editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object(object_id))
        .map_or(u32::MAX, |(obj, _)| obj.timing.start_ms)
}

fn capture_frame_layers(h: &mut TestHarness) -> Vec<(LayerId, Vec<ClippedShape>)> {
    let raw = h.next_raw_input(Vec::new());
    let mut layers = Vec::new();
    let output = h.ctx.run_ui(raw, |ui| {
        let _ = h.editor.show(ui);
        layers = capture_layers(ui.ctx());
    });
    output.drop_without_applying_deltas();
    layers
}

#[test]
fn m101_t9_sync_to_narration_matches_slightly_different_wording_and_flags_unmatched() {
    let mut h = TestHarness::new_with_size(sync_course(), (1280.0, 900.0));
    seed_transcript_media(&mut h);

    h.editor.open_sync_to_narration(Some("aud1"));
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.sync_narration.open, "sync dialog opens");
    let rows = h.editor.ui.sync_narration.rows.clone();
    // Slightly reworded greeting (missing "the") still matches at 0 ms.
    let greeting = rows
        .iter()
        .find(|r| r.object_id == "txt1")
        .expect("greeting row");
    assert_eq!(greeting.proposed_ms, Some(0));
    assert!(greeting.include && !greeting.flagged, "greeting proposed");
    // The absent text is flagged and unchecked.
    let absent = rows
        .iter()
        .find(|r| r.object_id == "txt2")
        .expect("absent row");
    assert!(
        absent.flagged && !absent.include,
        "absent text flagged+unchecked"
    );
    assert!(h.find_text("Not matched").is_some(), "warning badge shown");
    // Bullets match, including the contraction the narration spells out.
    let bullets: Vec<&crate::sync_narration::SyncNarrationRow> =
        rows.iter().filter(|r| r.object_id == "txt3").collect();
    assert_eq!(bullets.len(), 3, "three bullet rows: {rows:?}");
    assert_eq!(bullets[0].proposed_ms, Some(1500));
    assert_eq!(bullets[1].proposed_ms, Some(2700));
    assert_eq!(bullets[2].proposed_ms, Some(3900));
    assert!(bullets.iter().all(|r| r.include && !r.flagged));
    assert!(bullets.iter().all(|r| r.enable_by_paragraph));

    let rev_before = h.editor.session.revision;
    let apply = h.find_text_last("Apply").expect("Apply button");
    h.click_at(apply);
    h.idle_frame();
    assert!(
        !h.editor.ui.sync_narration.open,
        "dialog closes after Apply"
    );
    assert_eq!(h.editor.session.revision, rev_before + 1, "one undo step");
    assert_eq!(timing_start(&h, "txt1"), 0);
    assert_eq!(timing_start(&h, "txt2"), 7000, "unmatched object untouched");
    assert_eq!(timing_start(&h, "txt3"), 1500);
    {
        let slide = h.editor.session.course.slide("s1").expect("s1");
        let (obj, _) = slide.object("txt3").expect("txt3");
        let anim = obj.entrance.as_ref().expect("by-paragraph entrance");
        assert_eq!(anim.sequence, Sequence::ByParagraph);
        assert_eq!(
            anim.paragraph_starts_ms.as_deref(),
            Some(&[0, 1200, 2400][..])
        );
    }

    // One undo reverts every synced object and bullet.
    h.editor.run("edit.undo", json!({})).expect("undo sync");
    assert_eq!(timing_start(&h, "txt1"), 8000);
    assert_eq!(timing_start(&h, "txt3"), 9000);
    let slide = h.editor.session.course.slide("s1").expect("s1");
    let (obj, _) = slide.object("txt3").expect("txt3");
    assert!(obj.entrance.is_none(), "entrance removed by the one undo");
}

#[test]
fn m101_t9_sync_time_field_accepts_character_by_character_typing() {
    let course = course_with(json!([
        {
            "id": "txt1",
            "name": "Greeting",
            "kind": { "type": "text", "text": "Welcome to the course" },
            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 },
            "timing": { "start_ms": 8000 }
        },
        audio_object("aud1", None)
    ]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 720.0));
    seed_transcript_media(&mut h);
    h.editor.open_sync_to_narration(Some("aud1"));
    h.idle_frame();
    h.idle_frame();

    // Focus the row's Start field (the last "Start" label is the dialog's).
    let starts = h.find_texts("Start");
    let start_label = starts.last().copied().expect("dialog Start label");
    h.click_at(egui::pos2(start_label.x + 60.0, start_label.y));
    h.idle_frame();
    h.press(Key::A, Modifiers::COMMAND);
    let typed = "0:04.567";
    for (n, ch) in typed.chars().enumerate() {
        h.type_text(&ch.to_string());
        // Mid-typing the buffer keeps exactly the prefix typed so far.
        let expected: String = typed.chars().take(n + 1).collect();
        assert_eq!(
            h.editor.ui.sync_narration.rows[0].time_input,
            expected,
            "buffer holds the typed prefix after {} chars",
            n + 1
        );
    }
    assert_eq!(
        h.editor.ui.sync_narration.rows[0].time_input, "0:04.567",
        "typing one character per frame is kept verbatim"
    );
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(h.editor.ui.sync_narration.rows[0].proposed_ms, Some(4567));
    assert!(h.editor.ui.sync_narration.rows[0].include);

    let apply = h.find_text_last("Apply").expect("Apply button");
    h.click_at(apply);
    h.idle_frame();
    assert_eq!(timing_start(&h, "txt1"), 4567, "Apply writes 4567 ms");
}

#[test]
fn m101_t9_sync_dialog_fits_1280x720_and_1366x768() {
    for size in [(1280.0, 720.0), (1366.0, 768.0), (1536.0, 864.0)] {
        let mut h = TestHarness::new_with_size(sync_course(), size);
        seed_transcript_media(&mut h);
        h.editor.open_sync_to_narration(Some("aud1"));
        h.idle_frame();
        h.idle_frame();
        h.idle_frame();

        let screen: Rect = h.screen_rect;
        let layers = capture_frame_layers(&mut h);
        let wins = window_rects(&h.ctx, &layers);
        let target_id = egui::Id::unique("sync_to_narration_dialog");
        let (_, rect) = wins
            .iter()
            .find(|(l, _)| l.id == target_id)
            .copied()
            .unwrap_or_else(|| panic!("sync dialog window at {size:?}"));
        assert!(
            rect.min.x >= screen.min.x - 1.0
                && rect.min.y >= screen.min.y - 1.0
                && rect.max.x <= screen.max.x + 1.0
                && rect.max.y <= screen.max.y + 1.0,
            "dialog {rect:?} inside viewport {screen:?} at {size:?}"
        );
        for label in ["Sync to narration", "Apply", "Cancel"] {
            let pos = h
                .find_text_last(label)
                .unwrap_or_else(|| panic!("{label} visible at {size:?}"));
            assert!(
                screen.contains(pos),
                "{label} at {pos:?} inside {screen:?} at {size:?}"
            );
        }
    }
}

#[test]
fn m101_t9_captions_from_transcript_fills_editor_and_saves_one_undo() {
    let course = course_with(json!([audio_object("aud1", Some("old.vtt"))]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    seed_transcript_media(&mut h);
    h.editor.media.push(
        "old.vtt".to_owned(),
        Arc::from(b"WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nOld caption\n\n".as_slice()),
    );
    let captions_of = |h: &TestHarness| -> Option<String> {
        let slide = h.editor.session.course.slide("s1")?;
        let (obj, _) = slide.object("aud1")?;
        match &obj.kind {
            ObjectKind::Audio { captions, .. } => captions.clone(),
            _ => None,
        }
    };
    assert_eq!(captions_of(&h).as_deref(), Some("old.vtt"));

    // "Captions from transcript…" opens the editor pre-filled, course untouched.
    h.editor.open_captions_editor_from_transcript("s1", "aud1");
    h.idle_frame();
    assert!(h.editor.ui.captions_editor.open);
    let cues = &h.editor.ui.captions_editor.cues;
    assert!(!cues.is_empty(), "editor pre-filled from transcript");
    assert!(cues[0].text.contains("Welcome"), "first cue: {:?}", cues[0]);
    assert_eq!(captions_of(&h).as_deref(), Some("old.vtt"), "not saved yet");
    assert!(h.find_text("Fill from transcript").is_some());

    // The toolbar Fill button also regenerates the rows.
    h.editor.ui.captions_editor.cues.clear();
    h.idle_frame();
    h.idle_frame();
    let fill = h.find_text("Fill from transcript").expect("Fill button");
    h.click_at(fill);
    h.idle_frame();
    assert!(!h.editor.ui.captions_editor.cues.is_empty());

    let rev_before = h.editor.session.revision;
    let save = h.find_text_last("Save").expect("Save button");
    h.click_at(save);
    h.idle_frame();
    assert!(
        !h.editor.ui.captions_editor.open,
        "editor closes after Save"
    );
    assert_eq!(h.editor.session.revision, rev_before + 1, "one undo step");
    let saved_src = captions_of(&h).expect("saved captions src");
    assert!(
        saved_src.ends_with(".vtt") && saved_src != "old.vtt",
        "{saved_src}"
    );
    assert!(h.editor.media_contains(&saved_src));
    let bytes = h.editor.media_get(&saved_src).expect("vtt bytes");
    let parsed = coursecraft_media::parse_webvtt(bytes).expect("valid WebVTT");
    assert!(!parsed.is_empty());
    assert!(parsed[0].text.contains("Welcome"));

    h.editor.run("edit.undo", json!({})).expect("undo save");
    assert_eq!(captions_of(&h).as_deref(), Some("old.vtt"));
}

#[test]
fn m101_t9_sync_respects_clip_timing_start_and_trim() {
    let course = course_with(json!([
        {
            "id": "txt_before",
            "name": "Trimmed intro",
            "kind": { "type": "text", "text": "Welcome to" },
            "frame": { "x": 80.0, "y": 40.0, "w": 400.0, "h": 50.0 },
            "timing": { "start_ms": 8000 }
        },
        {
            "id": "txt_visible",
            "name": "Visible line",
            "kind": { "type": "text", "text": "Please do not rush" },
            "frame": { "x": 80.0, "y": 110.0, "w": 400.0, "h": 50.0 },
            "timing": { "start_ms": 9000 }
        },
        {
            "id": "txt_after",
            "name": "Trimmed outro",
            "kind": { "type": "text", "text": "Answer at your own pace" },
            "frame": { "x": 80.0, "y": 180.0, "w": 400.0, "h": 50.0 },
            "timing": { "start_ms": 9500 }
        },
        {
            "id": "aud1",
            "name": "Trimmed narration",
            "kind": {
                "type": "audio",
                "src": "narration.wav",
                "autoplay": false,
                "trim": { "start_ms": 613, "end_ms": 3600 }
            },
            "frame": { "x": 80.0, "y": 260.0, "w": 48.0, "h": 48.0 },
            "timing": { "start_ms": 2047, "end_ms": 6000 }
        }
    ]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    seed_transcript_media(&mut h);

    h.editor.open_sync_to_narration(Some("aud1"));
    h.idle_frame();
    h.idle_frame();

    let rows = h.editor.ui.sync_narration.rows.clone();
    let before = rows
        .iter()
        .find(|r| r.object_id == "txt_before")
        .expect("trimmed intro row");
    assert!(
        before.flagged && !before.include,
        "words before trim.start_ms must be trimmed out: {before:?}"
    );
    let after = rows
        .iter()
        .find(|r| r.object_id == "txt_after")
        .expect("trimmed outro row");
    assert!(
        after.flagged && !after.include,
        "words at/after trim.end_ms must be trimmed out: {after:?}"
    );
    let visible = rows
        .iter()
        .find(|r| r.object_id == "txt_visible")
        .expect("visible line row");
    // "Please" is at 1500 ms media time -> 2047 + (1500 - 613) = 2934 ms.
    assert_eq!(visible.proposed_ms, Some(2934));
    assert_eq!(visible.effective_ms(), Some(2934));
    assert!(visible.include && !visible.flagged);

    let apply = h.find_text_last("Apply").expect("Apply button");
    h.click_at(apply);
    h.idle_frame();
    assert_eq!(timing_start(&h, "txt_visible"), 2934);
    assert_eq!(timing_start(&h, "txt_before"), 8000);
    assert_eq!(timing_start(&h, "txt_after"), 9500);
}

#[test]
fn m101_t9_unchecked_row_stays_unchecked_on_blur_and_controls_are_labelled() {
    let course = course_with(json!([
        {
            "id": "txt1",
            "name": "Greeting",
            "kind": { "type": "text", "text": "Welcome to the course" },
            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 },
            "timing": { "start_ms": 8000 }
        },
        {
            "id": "txt2",
            "name": "Absent text",
            "kind": { "type": "text", "text": "Quantum baking frogs orbit silently" },
            "frame": { "x": 80.0, "y": 160.0, "w": 400.0, "h": 60.0 },
            "timing": { "start_ms": 7000 }
        },
        audio_object("aud1", None)
    ]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    seed_transcript_media(&mut h);
    h.editor.open_sync_to_narration(Some("aud1"));
    h.idle_frame();
    h.idle_frame();

    // Check accessible names on checkboxes and Start inputs.
    let greeting_cb = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::CheckBox && w.label.as_deref() == Some("Greeting")
        })
        .cloned()
        .expect("Greeting checkbox with accessible name");
    assert!(
        h.last_widgets.iter().any(|w| {
            w.role == egui::accesskit::Role::CheckBox && w.label.as_deref() == Some("Absent text")
        }),
        "Absent text checkbox must have accessible name"
    );
    let greeting_start = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::TextInput
                && w.label.as_deref() == Some("Start time for Greeting")
        })
        .cloned()
        .expect("Greeting Start input with accessible name");
    let absent_start = h
        .last_widgets
        .iter()
        .find(|w| {
            w.role == egui::accesskit::Role::TextInput
                && w.label.as_deref() == Some("Start time for Absent text")
        })
        .cloned()
        .expect("Absent text Start input with accessible name");

    // Uncheck the matched row, then focus and blur its Start field without editing.
    assert!(h.editor.ui.sync_narration.rows[0].include);
    h.click_at(greeting_cb.bounds.center());
    h.idle_frame();
    assert!(!h.editor.ui.sync_narration.rows[0].include);

    h.click_at(greeting_start.bounds.center());
    h.idle_frame();
    let title = h.find_text_last("Sync to narration").expect("dialog title");
    h.click_at(title);
    h.idle_frame();
    assert!(
        !h.editor.ui.sync_narration.rows[0].include,
        "blurring an unchanged Start field must not re-check an unchecked row"
    );

    // Entering a new time on an unmatched flagged row DOES auto-include it.
    assert!(!h.editor.ui.sync_narration.rows[1].include);
    h.click_at(absent_start.bounds.center());
    h.idle_frame();
    h.type_text("0:03.234");
    h.click_at(title);
    h.idle_frame();
    assert_eq!(h.editor.ui.sync_narration.rows[1].proposed_ms, Some(3234));
    assert!(
        h.editor.ui.sync_narration.rows[1].include,
        "entering a valid time into an unmatched row auto-checks include"
    );

    let apply = h.find_text_last("Apply").expect("Apply button");
    h.click_at(apply);
    h.idle_frame();
    assert_eq!(
        timing_start(&h, "txt1"),
        8000,
        "unchecked row left untouched"
    );
    assert_eq!(timing_start(&h, "txt2"), 3234, "manually timed row applied");
}

#[test]
fn m101_t9_clip_picker_switches_proposals_and_empty_state_error_not_duplicated() {
    // 1. Slide with no transcribed clip shows only the clip-first error, not
    //    the contradictory "No text on this slide to sync." message.
    let no_clip_course = course_with(json!([
        {
            "id": "txt1",
            "name": "Greeting",
            "kind": { "type": "text", "text": "Welcome to the course" },
            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 },
            "timing": { "start_ms": 8000 }
        }
    ]));
    let mut h_empty = TestHarness::new_with_size(no_clip_course, (1280.0, 900.0));
    h_empty.editor.open_sync_to_narration(None);
    h_empty.idle_frame();
    h_empty.idle_frame();
    assert!(
        h_empty
            .find_text("Transcribe an audio or video clip on this slide first.")
            .is_some(),
        "missing-clip error shown"
    );
    assert!(
        h_empty
            .find_text("No text on this slide to sync.")
            .is_none(),
        "contradictory no-text message must not appear when no clip is transcribed"
    );

    // 2. Slide with a transcribed clip but no text shows the message only once.
    let no_text_course = course_with(json!([audio_object("aud1", None)]));
    let mut h_notext = TestHarness::new_with_size(no_text_course, (1280.0, 900.0));
    seed_transcript_media(&mut h_notext);
    h_notext.editor.open_sync_to_narration(Some("aud1"));
    h_notext.idle_frame();
    h_notext.idle_frame();
    assert_eq!(
        h_notext.find_texts("No text on this slide to sync.").len(),
        1,
        "no-text error must not be duplicated"
    );

    // 3. Slide with two transcribed clips marks the active clip selected and
    //    recomputes proposals when switched.
    let two_clip_course = course_with(json!([
        {
            "id": "txt1",
            "name": "Greeting",
            "kind": { "type": "text", "text": "Welcome to the course" },
            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 },
            "timing": { "start_ms": 8000 }
        },
        audio_object("aud1", None),
        {
            "id": "aud2",
            "name": "Second narration",
            "kind": { "type": "audio", "src": "narration2.wav", "autoplay": false },
            "frame": { "x": 160.0, "y": 200.0, "w": 48.0, "h": 48.0 },
            "timing": { "start_ms": 0, "end_ms": 9000 }
        }
    ]));
    let mut h = TestHarness::new_with_size(two_clip_course, (1280.0, 900.0));
    seed_transcript_media(&mut h);
    let mut t2 = transcript();
    for w in &mut t2.words {
        w.start_ms += 4200;
        w.end_ms += 4200;
    }
    t2.duration_ms += 4200;
    h.editor
        .media
        .push("narration2.wav".to_owned(), vec![9_u8; 2048].into());
    h.editor.media.push(
        "narration2.wav.transcript.json".to_owned(),
        to_transcript_json(&t2).expect("t2 json").into(),
    );

    h.editor.open_sync_to_narration(Some("aud1"));
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.sync_narration.clip_object_id, "aud1");
    assert_eq!(h.editor.ui.sync_narration.rows[0].proposed_ms, Some(0));

    // Open the Clip picker combo.
    let combo_pos = h
        .find_text_last("Narration clip")
        .expect("clip picker combo");
    h.click_at(combo_pos);
    h.idle_frame();
    assert!(
        h.last_widgets.iter().any(|w| {
            w.label.as_deref() == Some("Narration clip")
                && w.toggled == Some(egui::accesskit::Toggled::True)
        }),
        "active clip must be marked selected in the clip picker"
    );

    let second = h
        .find_text_last("Second narration")
        .expect("Second narration option");
    h.click_at(second);
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.sync_narration.clip_object_id, "aud2");
    assert_eq!(
        h.editor.ui.sync_narration.rows[0].proposed_ms,
        Some(4200),
        "switching clips recomputes proposed times from the second transcript"
    );
}

#[test]
fn m101_t9_partial_bullet_sync_preserves_unchecked_bullets() {
    let course = course_with(json!([
        {
            "id": "txt3",
            "name": "Instructions",
            "kind": {
                "type": "text",
                "text": "Please don't rush\nRead each question carefully\nAnswer at your own pace"
            },
            "frame": { "x": 80.0, "y": 240.0, "w": 480.0, "h": 140.0 },
            "timing": { "start_ms": 500 },
            "entrance": {
                "effect": { "type": "fade" },
                "duration_ms": 500,
                "sequence": "by_paragraph",
                "paragraph_starts_ms": [0, 1000, 5000]
            }
        },
        audio_object("aud1", None)
    ]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    seed_transcript_media(&mut h);

    h.editor.open_sync_to_narration(Some("aud1"));
    h.idle_frame();
    h.idle_frame();
    assert_eq!(h.editor.ui.sync_narration.rows.len(), 3);
    assert_eq!(h.editor.ui.sync_narration.rows[0].proposed_ms, Some(1500));
    assert_eq!(h.editor.ui.sync_narration.rows[1].proposed_ms, Some(2700));
    assert_eq!(h.editor.ui.sync_narration.rows[2].proposed_ms, Some(3900));

    // Uncheck bullets 0 and 2 so only bullet 1 is synced to 2700 ms.
    h.editor.ui.sync_narration.rows[0].include = false;
    h.editor.ui.sync_narration.rows[2].include = false;

    let apply = h.find_text_last("Apply").expect("Apply button");
    h.click_at(apply);
    h.idle_frame();
    assert!(!h.editor.ui.sync_narration.open);

    assert_eq!(
        timing_start(&h, "txt3"),
        500,
        "unchecked bullet 0 preserves object.timing.start_ms"
    );
    let slide = h.editor.session.course.slide("s1").expect("s1");
    let (obj, _) = slide.object("txt3").expect("txt3");
    let anim = obj.entrance.as_ref().expect("by-paragraph entrance");
    assert_eq!(anim.sequence, Sequence::ByParagraph);
    assert_eq!(
        anim.paragraph_starts_ms.as_deref(),
        Some(&[0, 2200, 5000][..]),
        "unchecked bullets 0 and 2 keep their existing starts while bullet 1 moves to 2700 ms"
    );

    // Hostile part index (usize::MAX) must return Err instead of overflowing/OOMing.
    h.editor.open_sync_to_narration(Some("aud1"));
    h.editor
        .ui
        .sync_narration
        .rows
        .push(crate::sync_narration::SyncNarrationRow {
            object_id: "txt3".to_owned(),
            object_name: "Instructions".to_owned(),
            part: Some(usize::MAX),
            item_text: "Hostile".to_owned(),
            matched_phrase: String::new(),
            proposed_ms: Some(1000),
            time_input: "0:01.0".to_owned(),
            include: true,
            score: 1.0,
            flagged: false,
            enable_by_paragraph: false,
        });
    assert!(
        h.editor.sync_entries().is_err(),
        "hostile part index >= MAX_PARAGRAPH_STARTS must be rejected cleanly"
    );
}

#[test]
fn m101_final_partial_sync_keeps_implicit_starts_and_exact_milliseconds() {
    let course = course_with(json!([
        {"id":"txt3","name":"Instructions","kind":{"type":"text","text":"Please don't rush\nRead each question carefully\nAnswer at your own pace"},"frame":{"x":80,"y":240,"w":480,"h":140},"timing":{"start_ms":500},"entrance":{"effect":{"type":"fade"},"duration_ms":600,"sequence":"by_paragraph"}},
        audio_object("aud1", None)
    ]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    seed_transcript_media(&mut h);
    h.editor.open_sync_to_narration(Some("aud1"));
    let rows = &mut h.editor.ui.sync_narration.rows;
    assert_eq!(rows.len(), 3);
    rows[0].include = false;
    rows[2].include = false;
    rows[1].time_input = "0:00.803".to_owned();
    assert!(rows[1].commit_time_input());
    assert_eq!(rows[1].effective_ms(), Some(803));
    let entries = h.editor.sync_entries().unwrap();
    assert_eq!(entries[0]["paragraph_starts_ms"], json!([0, 303, 400]));
    let before = h.editor.session.course.clone();
    assert!(h.editor.apply_sync_to_narration());
    assert_eq!(
        h.editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .object("txt3")
            .unwrap()
            .0
            .entrance
            .as_ref()
            .unwrap()
            .paragraph_starts_ms
            .as_deref(),
        Some(&[0, 303, 400][..])
    );
    assert!(h.editor.run("edit.undo", json!({})).is_some());
    assert_eq!(before, h.editor.session.course);
    h.editor.open_sync_to_narration(Some("aud1"));
    let rows = &mut h.editor.ui.sync_narration.rows;
    rows[0].include = false;
    rows[2].include = false;
    rows[1].time_input = "0:01.001".to_owned();
    assert!(
        h.editor.sync_entries().is_err(),
        "unchecked third bullet cannot be silently moved"
    );
    assert!(
        h.editor
            .run(
                "object.set_paragraph_starts",
                json!({"slide":"s1","object":"txt3","starts_ms":[0,200]})
            )
            .is_some()
    );
    h.editor.open_sync_to_narration(Some("aud1"));
    let rows = &mut h.editor.ui.sync_narration.rows;
    rows[0].include = false;
    rows[2].include = false;
    rows[1].time_input = "0:00.803".to_owned();
    let entries = h.editor.sync_entries().unwrap();
    assert_eq!(
        entries[0]["paragraph_starts_ms"],
        json!([0, 303, 800]),
        "preserve the runtime-derived third start from a short explicit list"
    );
    h.editor.ui.sync_narration.rows[0].include = true;
    h.editor.ui.sync_narration.rows[0].time_input = "0:01.200".to_owned();
    assert!(
        h.editor.sync_entries().is_err(),
        "reject conflicting checked starts"
    );
}

#[test]
fn hunt0170_sync_narration_modal_blocks_delete() {
    let mut h = TestHarness::new_with_size(sync_course(), (1280.0, 900.0));
    seed_transcript_media(&mut h);
    h.editor.selection.set_many(["txt1"]);
    h.editor.open_sync_to_narration(Some("aud1"));
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.ui.sync_narration.open);
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    let exists = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("txt1"))
        .is_some();
    assert!(
        exists,
        "Delete must not delete the selected object behind the modal Sync to narration dialog"
    );
    check_dialog_shortcuts(&mut h);
}

#[test]
fn hunt0170_transcribe_modal_blocks_delete() {
    let course = course_with(json!([audio_object("aud1", None)]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    h.editor.selection.set_many(["aud1"]);
    h.editor
        .open_transcribe_dialog("s1", "aud1", "narration.wav");
    h.idle_frame();
    h.idle_frame();
    assert!(h.editor.transcription.transcribe_dialog.is_some());
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    let exists = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("aud1"))
        .is_some();
    assert!(
        exists,
        "Delete must not delete the clip behind the Transcribe dialog"
    );
    check_dialog_shortcuts(&mut h);
}

fn tiny_model(install: TranscribeModelInstall) -> TranscribeModelInfo {
    TranscribeModelInfo {
        id: "whisper-tiny-en".to_owned(),
        display_name: "Whisper Tiny (English)".to_owned(),
        family_label: "Whisper".to_owned(),
        is_aligner: false,
        requires_aligner: true,
        several_languages: false,
        size_bytes: 75_000_000,
        licence: "MIT".to_owned(),
        credit: String::new(),
        model_page_url: String::new(),
        speed_accuracy_note: String::new(),
        install,
    }
}

fn check_dialog_shortcuts(h: &mut TestHarness) {
    h.editor.set_file_ops_available(true);
    for blocked in [true, false] {
        assert_eq!(h.editor.modal_dialog_open(), blocked);
        for shift in [false, true] {
            assert!(h.ctx.memory(|m| m.focused()).is_none());
            let modifiers = Modifiers {
                shift,
                ..Modifiers::COMMAND
            };
            let key = |pressed| egui::Event::Key {
                key: Key::S,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            };
            let requests = h.frame(vec![egui::Event::ModifiersChanged(modifiers), key(true)]);
            h.frame(vec![
                key(false),
                egui::Event::ModifiersChanged(Modifiers::NONE),
            ]);
            assert_eq!(
                requests
                    .iter()
                    .any(|r| matches!(r, crate::EditorRequest::Save)),
                !blocked && !shift
            );
            assert_eq!(
                requests
                    .iter()
                    .any(|r| matches!(r, crate::EditorRequest::SaveAs)),
                !blocked && shift
            );
        }
        h.press(Key::Comma, Modifiers::COMMAND);
        assert_eq!(h.editor.ui.prefs.open, !blocked);
        if blocked {
            h.editor.ui.sync_narration.open = false;
            h.editor.transcription.transcribe_dialog = None;
            h.editor.transcription.download_dialog = None;
            h.idle_frame();
        }
    }
}

#[test]
fn m103_s1_model_download_dialog_blocks_delete() {
    let course = course_with(json!([audio_object("aud1", None)]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    h.editor.selection.set_many(["aud1"]);
    h.editor.transcription.models =
        vec![tiny_model(TranscribeModelInstall::Missing { partial: 0 })];
    h.editor.transcription.download_dialog = Some(DownloadPromptState {
        model_id: "whisper-tiny-en".to_owned(),
        include_aligner: false,
    });
    h.idle_frame();
    h.idle_frame();
    assert!(
        h.editor.transcription.download_dialog.is_some(),
        "download prompt stays open"
    );
    assert!(
        h.editor.modal_dialog_open(),
        "download prompt owns the keyboard"
    );
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    let exists = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("aud1"))
        .is_some();
    assert!(
        exists,
        "Delete must not delete the selected object behind the model download prompt"
    );
    check_dialog_shortcuts(&mut h);
}

#[test]
fn m103_s1_remove_model_confirm_blocks_delete() {
    let course = course_with(json!([audio_object("aud1", None)]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    h.editor.selection.set_many(["aud1"]);
    h.editor.set_transcription_available(true);
    h.editor
        .set_transcribe_models(vec![tiny_model(TranscribeModelInstall::Ready)]);
    h.editor.open_transcription_preferences();
    h.idle_frame();
    h.idle_frame();
    // The last match: the timeline behind the window has its own Remove.
    let remove = h.find_text_last("Remove").unwrap();
    h.click_at(remove);
    assert!(
        h.find_text_containing("Delete the downloaded model files?")
            .is_some()
    );
    h.idle_frame();
    assert!(
        h.editor.modal_dialog_open(),
        "remove-model confirmation owns the keyboard"
    );
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    let exists = h
        .editor
        .session
        .course
        .slide("s1")
        .and_then(|s| s.object("aud1"))
        .is_some();
    assert!(
        exists,
        "Delete must not delete the selected object behind the remove-model confirmation"
    );
    let close = h.find_text_last("Close").unwrap();
    h.click_at(close);
    h.idle_frame();
    assert!(!h.editor.ui.prefs.open);
    assert!(h.editor.transcription.confirm_remove.is_none());
    assert!(!h.editor.modal_dialog_open());
    h.press(Key::Delete, Modifiers::NONE);
    let slide = h.editor.session.course.slide("s1").unwrap();
    assert!(slide.object("aud1").is_none());
}

#[test]
fn m103_s1_finish_transcribe_skips_missing_clip() {
    let course = course_with(json!([audio_object("aud1", None)]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    h.editor.selection.set_many(["aud1"]);
    let epoch = h.editor.course_epoch();
    h.editor.transcription.active_job = Some(ActiveTranscribeJob {
        slide_id: "s1".to_owned(),
        object_id: "aud1".to_owned(),
        media_src: "narration.wav".to_owned(),
        model_id: "whisper-tiny-en".to_owned(),
        course_epoch: epoch,
        done_chunks: 0,
        total_chunks: 0,
    });

    // The clip is deleted while its transcription is still running.
    h.press(Key::Delete, Modifiers::NONE);
    h.idle_frame();
    assert!(
        h.editor
            .session
            .course
            .slide("s1")
            .and_then(|s| s.object("aud1"))
            .is_none(),
        "precondition: the clip object is gone"
    );

    h.editor
        .finish_transcribe_clip("s1", "aud1", "narration.wav", epoch, Ok(transcript()));
    assert!(
        !h.editor.media.contains("narration.wav.transcript.json"),
        "no transcript sidecar is saved for a clip that no longer exists"
    );
    assert!(
        h.editor.transcript_for("narration.wav").is_none(),
        "no transcript is served for the deleted clip"
    );
}

#[test]
fn hunt0170_slide_cue_drag_from_badge_edge_uses_pointer_travel() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "hunt-cue-drag",
            "title": "Cue Drag Grab",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene-1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 10000,
                    "cue_points": [{ "id": "c1", "name": "One", "at_ms": 2000 }],
                    "objects": [{
                        "id": "txt1",
                        "name": "Title text",
                        "kind": { "type": "text", "text": "Hello title" },
                        "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 }
                    }]
                }]
            }]
        })
        .to_string(),
    )
    .expect("cue drag course");
    let mut h = TestHarness::new(course);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 420.0;
    h.idle_frame();
    h.idle_frame();

    let marker = *h
        .editor
        .ui
        .timeline
        .slide_cue_rects
        .get("c1")
        .expect("numbered cue marker");
    let bar = *h
        .editor
        .ui
        .timeline
        .object_bar_rects
        .get("txt1")
        .expect("object bar");
    let px_per_ms = bar.width() / 10_000.0;
    // Grab the badge near its left edge (inside the 16 px numbered badge).
    let start = egui::pos2(marker.min.x + 1.0, marker.center().y);
    h.drag_by(
        start,
        egui::vec2(1500.0 * px_per_ms, 0.0),
        6,
        Modifiers::NONE,
    );
    h.idle_frame();
    let at = h
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .cue_points
        .iter()
        .find(|c| c.id == "c1")
        .unwrap()
        .at_ms;
    assert_eq!(
        at, 3500,
        "dragging a numbered cue from its left edge must travel with the pointer, not jump by the centre offset"
    );
}

#[test]
fn hunt0170_captions_from_transcript_hostile_long_time_is_saveable() {
    let course = course_with(json!([audio_object("aud1", None)]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    h.editor
        .media
        .push("narration.wav".to_owned(), vec![7_u8; 2048].into());
    let transcript = Transcript {
        schema_version: 1,
        model: "m".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 400_001_000,
        words: vec![
            TranscriptWord {
                text: "Hello".to_owned(),
                start_ms: 400_000_000,
                end_ms: 400_000_400,
                confidence: None,
            },
            TranscriptWord {
                text: "world.".to_owned(),
                start_ms: 400_000_400,
                end_ms: 400_000_800,
                confidence: None,
            },
        ],
    };
    let bytes = to_transcript_json(&transcript).expect("transcript json");
    h.editor
        .media
        .push("narration.wav.transcript.json".to_owned(), bytes.into());
    h.editor.open_captions_editor_from_transcript("s1", "aud1");
    h.idle_frame();
    assert!(h.editor.ui.captions_editor.open);
    assert!(
        h.editor.ui.captions_editor.error.is_none(),
        "unexpected load error: {:?}",
        h.editor.ui.captions_editor.error
    );
    assert!(h.editor.ui.captions_editor.note.is_some());
    assert!(h.editor.ui.captions_editor.cues.is_empty());
    let built = h.editor.ui.captions_editor.build_cues();
    assert!(
        built.is_ok(),
        "cues pre-filled from a transcript must be saveable without manual repair: {:?}",
        built.err()
    );
}

#[test]
fn caption_crossing_limit_is_shortened_with_a_note() {
    let mut transcript = transcript();
    transcript.duration_ms = 360_000_500;
    transcript.words.truncate(1);
    transcript.words[0].start_ms = 359_999_500;
    transcript.words[0].end_ms = transcript.duration_ms;
    let mut state = crate::captions_editor::CaptionsEditorState::default();
    crate::captions_editor::fill_state_from_transcript(&mut state, &transcript);
    let cues = state.build_cues().unwrap();
    assert_eq!(cues.len(), 1);
    assert_eq!(cues[0].end_ms, 360_000_000);
    assert!(state.note.is_some());
}

#[test]
fn hunt0170_word_menu_start_does_not_move_locked_object() {
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1,
            "id": "hunt-locked-word",
            "title": "Locked Word Menu",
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
                            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 },
                            "locked": true
                        }
                    ]
                }]
            }]
        })
        .to_string(),
    )
    .expect("locked course");
    let transcript = Transcript {
        schema_version: 1,
        model: "test".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 3100,
        words: vec![
            TranscriptWord {
                text: "Welcome".to_owned(),
                start_ms: 0,
                end_ms: 400,
                confidence: None,
            },
            TranscriptWord {
                text: "to".to_owned(),
                start_ms: 400,
                end_ms: 800,
                confidence: None,
            },
            TranscriptWord {
                text: "the".to_owned(),
                start_ms: 800,
                end_ms: 1100,
                confidence: None,
            },
            TranscriptWord {
                text: "safety".to_owned(),
                start_ms: 1400,
                end_ms: 1800,
                confidence: None,
            },
            TranscriptWord {
                text: "lesson.".to_owned(),
                start_ms: 1800,
                end_ms: 2200,
                confidence: None,
            },
        ],
    };
    let bytes = to_transcript_json(&transcript).expect("transcript json");
    let mut h = TestHarness::new(course);
    h.editor.set_media(vec![
        ("narration.wav".into(), vec![3u8; 64].into()),
        ("narration.wav.transcript.json".into(), bytes.into()),
    ]);
    h.editor.selection.set_many(["txt1"]);
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.editor.ui.timeline.panel_height = 420.0;
    h.idle_frame();
    h.idle_frame();
    let chip = h
        .editor
        .ui
        .timeline
        .word_chip_rects
        .iter()
        .find(|(_, index, _)| *index == 3)
        .expect("safety chip")
        .2;
    h.right_click_at(chip.center());
    h.idle_frame();
    let item = h
        .find_text("Start \"Headline\" here")
        .expect("word menu start entry");
    h.click_at(item);
    h.idle_frame();
    let start = h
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
    assert_eq!(
        start, 0,
        "word menu Start here must not move a locked object"
    );
}

#[test]
fn hunt0170_sync_command_shifts_group_emphasis_like_timing_updates() {
    let course = course_with(json!([
        {
            "id": "a",
            "group": "g1",
            "name": "A",
            "kind": { "type": "text", "text": "Alpha" },
            "frame": { "x": 80.0, "y": 80.0, "w": 200.0, "h": 60.0 }
        },
        {
            "id": "b",
            "group": "g1",
            "name": "B",
            "kind": { "type": "text", "text": "Beta" },
            "frame": { "x": 80.0, "y": 160.0, "w": 200.0, "h": 60.0 }
        },
        {
            "id": "src",
            "name": "Source",
            "kind": { "type": "text", "text": "Source" },
            "frame": { "x": 80.0, "y": 240.0, "w": 200.0, "h": 60.0 }
        }
    ]));
    let mut h = TestHarness::new_with_size(course, (1280.0, 900.0));
    let gid = h
        .editor
        .run(
            "object.group",
            json!({ "slide": "s1", "objects": ["a", "b"] }),
        )
        .and_then(|v| {
            v.get("group")
                .and_then(|g| g.as_str())
                .map(ToOwned::to_owned)
        })
        .expect("group created");
    assert!(
        h.editor
            .run(
                "object.add_emphasis",
                json!({ "slide": "s1", "object": "src", "effect": "pulse", "start_ms": 2000, "duration_ms": 400 })
            )
            .is_some()
    );
    assert!(
        h.editor
            .run(
                "object.copy_animation",
                json!({ "slide": "s1", "from": "src", "objects": [gid] })
            )
            .is_some()
    );
    assert!(
        h.editor
            .run(
                "slide.sync_to_transcript",
                json!({
                    "slide": "s1",
                    "entries": [
                        { "object": "a", "start_ms": 4000 },
                        { "object": "b", "start_ms": 4000 }
                    ]
                })
            )
            .is_some()
    );
    let slide = h.editor.session.course.slide("s1").expect("slide");
    let group = slide.groups.iter().find(|g| g.id == gid).expect("group");
    assert_eq!(
        group.emphasis[0].start_ms, 6000,
        "moving the whole group from 0 to 4000 with slide.sync_to_transcript must shift its group emphasis by +4000"
    );
}

fn ribbon_state(h: &TestHarness, action: crate::ribbon::spec::UiAction) -> Result<(), String> {
    crate::ribbon::availability(&h.editor, crate::ribbon::spec::Action::Ui(action), None)
}

fn ribbon_run(h: &mut TestHarness, action: crate::ribbon::spec::UiAction) {
    let ctx = h.ctx.clone();
    crate::ribbon::dispatch_action(
        &mut h.editor,
        crate::ribbon::spec::Action::Ui(action),
        &ctx,
        &mut Vec::new(),
    );
}

#[test]
fn ai_tab_opens_transcribe_captions_sync_and_models() {
    use crate::ribbon::spec::UiAction as U;
    let mut h = TestHarness::new_with_size(sync_course(), (1280.0, 900.0));
    // The browser editor cannot transcribe.
    assert!(ribbon_state(&h, U::Transcribe).is_err());
    assert!(ribbon_state(&h, U::SpeechModels).is_err());

    h.editor.set_transcription_available(true);
    h.editor
        .media
        .push("narration.wav".to_owned(), vec![7_u8; 2048].into());
    // The slide's only clip needs no selection; the other two wait for a transcript.
    assert_eq!(ribbon_state(&h, U::Transcribe), Ok(()));
    assert_eq!(
        ribbon_state(&h, U::CaptionsFromTranscript),
        Err("Transcribe the clip first".to_owned())
    );
    assert!(ribbon_state(&h, U::SyncToNarration).is_err());
    ribbon_run(&mut h, U::Transcribe);
    let dialog = h.editor.transcription.transcribe_dialog.take();
    assert_eq!(dialog.map(|d| d.object_id), Some("aud1".to_owned()));

    seed_transcript_media(&mut h);
    h.editor.clear_transcript_cache();
    assert_eq!(ribbon_state(&h, U::CaptionsFromTranscript), Ok(()));
    assert_eq!(ribbon_state(&h, U::SyncToNarration), Ok(()));
    ribbon_run(&mut h, U::SyncToNarration);
    assert!(h.editor.ui.sync_narration.open);
    assert_eq!(h.editor.ui.sync_narration.clip_object_id, "aud1");
    crate::sync_narration::close_sync_narration(&mut h.editor);
    ribbon_run(&mut h, U::CaptionsFromTranscript);
    assert!(h.editor.ui.captions_editor.open);
    assert!(!h.editor.ui.captions_editor.cues.is_empty());
    crate::captions_editor::close_captions_editor(&mut h.editor);

    ribbon_run(&mut h, U::SpeechModels);
    assert!(h.editor.ui.prefs.open);
    assert_eq!(
        h.editor.ui.prefs.tab,
        crate::preferences::PrefsTab::Transcription
    );
}

#[test]
fn ai_tab_asks_which_clip_when_there_are_several() {
    use crate::ribbon::spec::UiAction as U;
    let mut h = TestHarness::new_with_size(
        course_with(json!([
            audio_object("aud1", None),
            audio_object("aud2", None)
        ])),
        (1280.0, 900.0),
    );
    h.editor.set_transcription_available(true);
    seed_transcript_media(&mut h);
    assert_eq!(
        ribbon_state(&h, U::Transcribe),
        Err("Select an audio or video clip first".to_owned())
    );
    h.editor.selection.object = Some("aud2".to_owned());
    assert_eq!(ribbon_state(&h, U::Transcribe), Ok(()));
    ribbon_run(&mut h, U::Transcribe);
    let dialog = h.editor.transcription.transcribe_dialog.take();
    assert_eq!(dialog.map(|d| d.object_id), Some("aud2".to_owned()));
}
