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
    let typed = "0:04.5";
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
        h.editor.ui.sync_narration.rows[0].time_input, "0:04.5",
        "typing one character per frame is kept verbatim"
    );
    h.press(Key::Enter, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(h.editor.ui.sync_narration.rows[0].proposed_ms, Some(4500));
    assert!(h.editor.ui.sync_narration.rows[0].include);

    let apply = h.find_text_last("Apply").expect("Apply button");
    h.click_at(apply);
    h.idle_frame();
    assert_eq!(timing_start(&h, "txt1"), 4500, "Apply writes 4500 ms");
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
