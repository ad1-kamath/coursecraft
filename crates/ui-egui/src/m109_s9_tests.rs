//! M109 step s9 tests: Properties removed-parts rows, captions editor,
//! transcript word strip, Sync to narration, destructive editors, and
//! replacing a clip's file.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use coursecraft_course::{
    Course, MediaCut, ObjectKind, Transcript, TranscriptWord, to_transcript_json,
};
use coursecraft_playback::NullBackend;
use egui::{Key, Modifiers};
use serde_json::json;

use crate::captions_editor::{
    CaptionRow, CaptionsEditorState, save_captions_editor, start_playback, tick_playback,
};
use crate::test_harness::TestHarness;
use crate::timeline_transcript::build_word_strip_items_with_cuts;

fn media_course(objects: serde_json::Value) -> Course {
    Course::from_json(
        &json!({
            "schema_version": 1,
            "id": "m109-s9",
            "title": "S9 test",
            "slide_size": { "w": 1280, "h": 720 },
            "scenes": [{
                "id": "scene1",
                "title": "Scene",
                "slides": [{
                    "id": "s1",
                    "title": "One",
                    "duration_ms": 40000,
                    "objects": objects
                }]
            }]
        })
        .to_string(),
    )
    .expect("s9 course")
}

fn audio_with_cuts() -> serde_json::Value {
    json!({
        "id": "aud",
        "name": "Narration",
        "kind": {
            "type": "audio", "src": "note.wav",
            "trim": { "start_ms": 0, "end_ms": 10000 },
            "cuts": [{ "start_ms": 2000, "end_ms": 4000 }]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 48.0, "h": 48.0 }
    })
}

fn select(h: &mut TestHarness, object: &str) {
    h.editor.selection.slide = "s1".into();
    h.editor.selection.set_many([object]);
    h.idle_frame();
}

fn cuts_of(h: &TestHarness, object: &str) -> Vec<MediaCut> {
    let slide = h.editor.session.course.slide("s1").expect("slide");
    let (obj, _) = slide.object(object).expect("object");
    match &obj.kind {
        ObjectKind::Audio { cuts, .. } | ObjectKind::Video { cuts, .. } => cuts.clone(),
        other => panic!("expected media, got {other:?}"),
    }
}

#[test]
fn m109_s9_properties_lists_removed_parts_with_exact_times_and_length() {
    let mut h = TestHarness::new(media_course(json!([audio_with_cuts()])));
    select(&mut h, "aud");
    assert!(h.scroll_right_panel_to("Removed parts").is_some());
    assert!(h.find_text("Removed parts").is_some());
    let row_rect = h
        .editor
        .ui
        .properties
        .media_cut_row_rects
        .first()
        .map(|(_, rect)| *rect)
        .expect("cut row laid out");
    assert!(h.find_text_in("0:02.0", row_rect).is_some());
    assert!(h.find_text_in("0:04.0", row_rect).is_some());
    assert!(h.find_text_in("Restore", row_rect).is_some());
    assert!(h.find_text("Restore all").is_some());
    // New length: trim window 10000 minus the 2000 ms removed part.
    h.scroll_right_panel_to("Restore all");
    assert!(h.find_text("New length 0:08.0").is_some());
}

#[test]
fn m109_s9_properties_cut_fields_commit_like_trim_and_keep_bad_text() {
    let mut h = TestHarness::new(media_course(json!([audio_with_cuts()])));
    select(&mut h, "aud");
    h.scroll_right_panel_to("Removed parts");
    let row_rect = h
        .editor
        .ui
        .properties
        .media_cut_row_rects
        .first()
        .map(|(_, rect)| *rect)
        .expect("cut row laid out");
    let start_field = h.find_text_in("0:02.0", row_rect).expect("start field");
    h.click_at(start_field);
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("0:03.0");
    h.press(Key::Tab, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        cuts_of(&h, "aud"),
        vec![MediaCut {
            start_ms: 3000,
            end_ms: 4000
        }]
    );

    // Text that is not a time is never lost: it stays in the field and
    // the stored cut is unchanged.
    let row_rect = h
        .editor
        .ui
        .properties
        .media_cut_row_rects
        .first()
        .map(|(_, rect)| *rect)
        .expect("cut row laid out after commit");
    let end_field = h.find_text_in("0:04.0", row_rect).expect("end field");
    h.click_at(end_field);
    h.press(Key::A, Modifiers::COMMAND);
    h.type_text("abc");
    h.press(Key::Tab, Modifiers::NONE);
    h.idle_frame();
    assert_eq!(
        cuts_of(&h, "aud"),
        vec![MediaCut {
            start_ms: 3000,
            end_ms: 4000
        }]
    );
    assert_eq!(
        h.editor.ui.properties.media_cut_edits[&0].1, "abc",
        "typed text is kept, not rewritten"
    );
}

#[test]
fn m109_s9_properties_restore_one_and_restore_all() {
    let mut h = TestHarness::new(media_course(json!([audio_with_cuts()])));
    select(&mut h, "aud");
    h.scroll_right_panel_to("Removed parts");
    let row_rect = h
        .editor
        .ui
        .properties
        .media_cut_row_rects
        .first()
        .map(|(_, rect)| *rect)
        .expect("cut row laid out");
    let restore = h.find_text_in("Restore", row_rect).expect("Restore button");
    h.click_at(restore);
    h.idle_frame();
    assert!(
        cuts_of(&h, "aud").is_empty(),
        "one Restore brings the part back"
    );

    // With no cuts the list is hidden behind the hint.
    h.scroll_right_panel_to("Trim end");
    assert!(h.find_text("No removed parts. Use Split at playhead on the timeline, then Remove, to cut this clip.").is_some());

    // Cut again through the command, then Restore all.
    h.editor
        .run(
            "media.cut",
            json!({ "slide": "s1", "object": "aud", "start_ms": 1000, "end_ms": 3000 }),
        )
        .expect("cut again");
    h.idle_frame();
    h.scroll_right_panel_to("Restore all");
    let restore_all = h.find_text("Restore all").expect("Restore all button");
    h.click_at(restore_all);
    h.idle_frame();
    assert!(
        cuts_of(&h, "aud").is_empty(),
        "Restore all clears every part"
    );
}

#[test]
fn m109_s9_properties_no_cuts_shows_hint_only() {
    let mut h = TestHarness::new(media_course(json!([{
        "id": "aud",
        "name": "Narration",
        "kind": { "type": "audio", "src": "note.wav" },
        "frame": { "x": 40.0, "y": 40.0, "w": 48.0, "h": 48.0 }
    }])));
    select(&mut h, "aud");
    h.scroll_right_panel_to("Trim end");
    assert!(
        h.find_text("No removed parts. Use Split at playhead on the timeline, then Remove, to cut this clip.")
            .is_some()
    );
    assert!(h.find_text("Removed parts").is_none());
    assert!(h.editor.ui.properties.media_cut_edits.is_empty());
}

#[test]
fn m109_s9_properties_cue_in_removed_part_is_marked() {
    let mut h = TestHarness::new(media_course(json!([{
        "id": "vid",
        "name": "Clip",
        "kind": {
            "type": "video", "src": "clip.mp4",
            "trim": { "start_ms": 0, "end_ms": 90000 },
            "cuts": [{ "start_ms": 10000, "end_ms": 32700 }],
            "cues": [
                { "id": "gone", "at_ms": 20000, "name": "Gone" },
                { "id": "late", "at_ms": 45000, "name": "Late" }
            ]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 320.0, "h": 180.0 }
    }])));
    select(&mut h, "vid");
    h.scroll_right_panel_to("Restore all");
    // New length: 90000 - 22700 = 67300 -> 1:07.3.
    assert!(h.find_text("New length 1:07.3").is_some());
    h.scroll_right_panel_to("Cues");
    h.scroll_right_panel_to("Removed part");
    assert!(h.find_text("Removed part").is_some());
    // File 45000 is clip 22300 after the 22700 ms removal: the cue
    // editor keeps both cues at their file times.
    let edits = &h.editor.ui.properties.cue_edits;
    assert_eq!(edits["gone"].at_ms, 20000.0);
    assert_eq!(edits["late"].at_ms, 45000.0);
}

fn word(text: &str, start_ms: u64, end_ms: u64) -> TranscriptWord {
    TranscriptWord {
        text: text.to_owned(),
        start_ms,
        end_ms,
        confidence: None,
    }
}

#[test]
fn m109_s9_word_strip_hides_removed_words_and_places_the_rest_at_clip_time() {
    let transcript = Transcript {
        schema_version: 1,
        model: "test".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 10_000,
        words: vec![
            word("one", 0, 900),
            word("gone", 1500, 2400),
            word("two", 3000, 3900),
            word("three", 4000, 4900),
        ],
    };
    let cuts = [MediaCut {
        start_ms: 1000,
        end_ms: 3000,
    }];
    // Clip starts at slide 5000. "gone" is inside the removed part;
    // "two" starts exactly at its end and sits at the join (clip 1000).
    let items = build_word_strip_items_with_cuts(&transcript, 5000, 9000, None, &cuts, 120.0);
    let summary: Vec<(&str, u32, u32, usize)> = items
        .iter()
        .map(|i| (i.label.as_str(), i.start_ms, i.end_ms, i.word_index))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("one", 5000, 5900, 0),
            ("two", 6000, 6900, 2),
            ("three", 7000, 7900, 3)
        ]
    );
    // Hostile cuts (0, reversed, past the end, unsorted) do not panic
    // and still hide what they cover.
    let hostile = [
        MediaCut {
            start_ms: 0,
            end_ms: 0,
        },
        MediaCut {
            start_ms: 5000,
            end_ms: 1000,
        },
        MediaCut {
            start_ms: 1000,
            end_ms: u64::MAX,
        },
    ];
    let items = build_word_strip_items_with_cuts(&transcript, 5000, 9000, None, &hostile, 120.0);
    assert_eq!(
        items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
        vec!["one"]
    );
}

fn sync_transcript() -> Transcript {
    Transcript {
        schema_version: 1,
        model: "test".to_owned(),
        aligner: None,
        language: "en".to_owned(),
        duration_ms: 8000,
        words: vec![
            word("before", 1000, 1800),
            word("removed", 3000, 3600),
            word("words", 3800, 4400),
            word("here", 4600, 5200),
            word("after", 6500, 7000),
            word("the", 7100, 7300),
            word("join", 7400, 8000),
        ],
    }
}

fn sync_harness() -> TestHarness {
    let course = media_course(json!([
        {
            "id": "aud",
            "name": "Narration",
            "kind": {
                "type": "audio", "src": "narration.wav",
                "cuts": [{ "start_ms": 2000, "end_ms": 6000 }]
            },
            "frame": { "x": 80.0, "y": 200.0, "w": 48.0, "h": 48.0 },
            "timing": { "start_ms": 5000, "end_ms": 20000 }
        },
        {
            "id": "txt1",
            "name": "Bullets",
            "kind": { "type": "text", "text": "before\nremoved words here\nafter the join" },
            "frame": { "x": 80.0, "y": 80.0, "w": 400.0, "h": 60.0 },
            "timing": { "start_ms": 8000 }
        }
    ]));
    let mut h = TestHarness::new_with_size(course, (2400.0, 1400.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor
        .media
        .push("narration.wav".to_owned(), vec![7_u8; 2048].into());
    let bytes = to_transcript_json(&sync_transcript()).expect("transcript json");
    h.editor
        .media
        .push("narration.wav.transcript.json".to_owned(), bytes.into());
    h
}

#[test]
fn m109_s9_sync_to_narration_ignores_removed_words_and_uses_join_times() {
    let mut h = sync_harness();
    h.editor.open_sync_to_narration(Some("aud"));
    let rows = &h.editor.ui.sync_narration.rows;
    assert_eq!(rows.len(), 3, "{rows:?}");
    // before: file 1000 = clip 1000, clip starts at 5000.
    assert_eq!(rows[0].proposed_ms, Some(6000), "{rows:?}");
    // The bullet spoken only inside the removed part is not matched.
    assert_eq!(rows[1].proposed_ms, None, "{rows:?}");
    assert!(rows[1].matched_phrase.is_empty(), "{rows:?}");
    assert!(rows[1].flagged, "{rows:?}");
    // after: file 6500 = clip 2500, planned at 7500, right after the join.
    assert_eq!(rows[2].proposed_ms, Some(7500), "{rows:?}");
    assert!(!rows[2].flagged, "{rows:?}");
}

#[test]
fn m109_s9_captions_rows_in_removed_parts_are_marked() {
    let mut state = CaptionsEditorState::default();
    state.cuts = vec![MediaCut {
        start_ms: 2000,
        end_ms: 4000,
    }];
    let row = |start: &str, end: &str| CaptionRow {
        start: start.to_owned(),
        end: end.to_owned(),
        text: "x".to_owned(),
    };
    assert!(state.row_removed(&row("00:02.500", "00:03.500")));
    // Exactly at the cut's end is kept.
    assert!(!state.row_removed(&row("00:04.000", "00:05.000")));
    // Exactly at the cut's start is removed (half-open).
    assert!(state.row_removed(&row("00:02.000", "00:02.500")));
    // Hostile text never panics and is not marked.
    assert!(!state.row_removed(&row("abc", "def")));
    state.cuts.clear();
    assert!(!state.row_removed(&row("00:02.500", "00:03.500")));
}

fn captions_harness() -> (TestHarness, String, String) {
    let course = media_course(json!([{
        "id": "aud",
        "name": "Narration",
        "kind": {
            "type": "audio", "src": "voice.wav",
            "captions": "voice.vtt",
            "cuts": [{ "start_ms": 500, "end_ms": 1500 }]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 48.0, "h": 48.0 }
    }]));
    let mut h = TestHarness::new_with_size(course, (2400.0, 1400.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor
        .media
        .push("voice.wav".to_owned(), Arc::from(b"RIFFfakewav".as_slice()));
    h.editor
        .media
        .push("voice.vtt".to_owned(), Arc::from(b"WEBVTT\n\n00:00.500 --> 00:01.500\nGone words\n\n00:02.000 --> 00:03.000\nKept words\n".as_slice()));
    let slide_id = h.editor.selection.slide.clone();
    (h, slide_id, "aud".to_owned())
}

#[test]
fn m109_s9_captions_editor_keeps_file_times_and_cuts_on_save() {
    let (mut h, slide_id, obj_id) = captions_harness();
    h.editor.open_captions_editor(&slide_id, &obj_id);
    let state = &h.editor.ui.captions_editor;
    assert_eq!(
        state.cuts,
        vec![MediaCut {
            start_ms: 500,
            end_ms: 1500
        }]
    );
    // Rows load at their stored file times; the first is in the cut.
    assert_eq!(state.cues.len(), 2);
    assert_eq!(state.cues[0].start, "00:00.500");
    assert!(state.row_removed(&state.cues[0]));
    assert!(!state.row_removed(&state.cues[1]));

    assert!(save_captions_editor(&mut h.editor));
    // Cuts survive the save, and the stored caption file keeps file
    // times (the removed row is still there, in file time).
    assert_eq!(
        cuts_of(&h, &obj_id),
        vec![MediaCut {
            start_ms: 500,
            end_ms: 1500
        }]
    );
    let slide = h.editor.session.course.slide(&slide_id).unwrap();
    let (obj, _) = slide.object(&obj_id).unwrap();
    let captured = match &obj.kind {
        ObjectKind::Audio { captions, .. } => captions.clone().expect("captions set"),
        other => panic!("audio, got {other:?}"),
    };
    assert_ne!(captured, "voice.vtt", "save writes a fresh asset");
    assert!(cuts_of(&h, &obj_id).len() == 1);
}

#[test]
fn m109_s9_captions_playback_follows_the_cuts() {
    let (mut h, slide_id, obj_id) = captions_harness();
    h.editor.open_captions_editor(&slide_id, &obj_id);
    let backend = NullBackend::new();
    h.editor.ui.captions_editor.player = Some(Box::new(backend.clone()));
    start_playback(&mut h.editor, 10.0);
    assert!(h.editor.ui.captions_editor.playing);
    // One second in, wall-clock lands inside the removed part
    // [500, 1500): playback seeks to its end instead of playing
    // through it.
    tick_playback(&mut h.editor.ui.captions_editor, 11.0);
    assert_eq!(h.editor.ui.captions_editor.playhead_ms, 1500);
    assert!(
        backend
            .recorded_calls()
            .iter()
            .any(|c| c == "seek:captions-editor-preview:1500"),
        "{:?}",
        backend.recorded_calls()
    );
}

#[test]
fn m109_s9_generated_captions_keep_the_cuts() {
    let (mut h, slide_id, obj_id) = captions_harness();
    let saved = h
        .editor
        .set_generated_captions(
            &slide_id,
            &obj_id,
            "gen.vtt",
            "WEBVTT\n\n00:00.000 --> 00:01.000\nHi\n",
        )
        .expect("generated captions saved");
    assert!(!saved.is_empty());
    assert_eq!(
        cuts_of(&h, &obj_id),
        vec![MediaCut {
            start_ms: 500,
            end_ms: 1500
        }]
    );
}

#[test]
fn m109_s9_audio_editor_explains_cuts_become_permanent() {
    use coursecraft_codecs::Pcm;
    use coursecraft_codecs::edit::encode_pcm_wav;
    let samples: Vec<f32> = (0..32_000).map(|i| ((i % 100) as f32) / 100.0).collect();
    let wav = encode_pcm_wav(&Pcm {
        sample_rate: 16_000,
        channels: 1,
        samples,
    })
    .expect("wav");
    let course = media_course(json!([{
        "id": "aud",
        "name": "Narration",
        "kind": {
            "type": "audio", "src": "tone.wav",
            "cuts": [{ "start_ms": 500, "end_ms": 1000 }]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 48.0, "h": 48.0 }
    }]));
    let mut h = TestHarness::new_with_size(course, (2400.0, 1400.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.media.push("tone.wav".to_owned(), Arc::from(wav));
    h.editor.open_audio_editor("s1", "aud");
    let state = &h.editor.ui.audio_editor;
    assert!(state.open);
    assert_eq!(
        state.cuts,
        vec![MediaCut {
            start_ms: 500,
            end_ms: 1000
        }]
    );
    // The removed part starts the edit stack, so the preview (and the
    // saved result) matches what the timeline showed: 2000 - 500.
    assert!(crate::audio_editor::edits_include_cuts(
        &state.edits,
        state.trim,
        &state.cuts,
        Some(2000),
    ));
    assert_eq!(state.duration_ms(), 1500);
    h.idle_frame();
    assert!(h.find_text("This clip has removed parts. Applying edits makes those cuts permanent in the new file; the result matches what the timeline showed.").is_some());
}

#[test]
fn m109_s9_video_editor_seeds_cuts_as_edits() {
    let course = media_course(json!([{
        "id": "vid",
        "name": "Clip",
        "kind": {
            "type": "video", "src": "clip.mp4",
            "cuts": [{ "start_ms": 500, "end_ms": 1000 }]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 320.0, "h": 180.0 }
    }]));
    let mut h = TestHarness::new_with_size(course, (2400.0, 1400.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.open_video_editor("s1", "vid");
    let state = &h.editor.ui.video_editor;
    assert!(state.open);
    assert_eq!(
        state.cuts,
        vec![MediaCut {
            start_ms: 500,
            end_ms: 1000
        }]
    );
    assert!(crate::video_editor::edits_include_cuts(
        &state.edits,
        state.trim,
        &state.cuts,
        None,
    ));
}

#[test]
fn m109_s9_captions_playback_reanchors_after_cut_and_throttles_seek() {
    use coursecraft_playback::{MediaBackend, MediaKind};
    use std::sync::Mutex;

    struct FakeCaptionsBackend {
        pos: Arc<Mutex<Option<u64>>>,
        seeks: Arc<Mutex<Vec<u64>>>,
    }
    impl MediaBackend for FakeCaptionsBackend {
        fn play(&mut self, _: &str, _: &str, _: MediaKind, _: Arc<[u8]>) {}
        fn pause(&mut self, _: &str) {}
        fn stop(&mut self, _: &str) {}
        fn stop_all(&mut self) {}
        fn seek(&mut self, _: &str, ms: u64) {
            self.seeks.lock().unwrap().push(ms);
        }
        fn set_volume(&mut self, _: f32) {}
        fn take_ended(&mut self) -> Vec<String> {
            Vec::new()
        }
        fn position_ms(&self, _: &str) -> Option<u64> {
            *self.pos.lock().unwrap()
        }
        fn layout_video(&mut self, _: &str, _: Option<[f32; 4]>) {}
    }

    // (a) Wall-clock fallback (position_ms == None): entering [500, 1500)
    // seeks once to 1500 and re-anchors so the next tick advances past 1500.
    let (mut h, slide_id, obj_id) = captions_harness();
    h.editor.open_captions_editor(&slide_id, &obj_id);
    let pos = Arc::new(Mutex::new(None));
    let seeks = Arc::new(Mutex::new(Vec::new()));
    h.editor.ui.captions_editor.player = Some(Box::new(FakeCaptionsBackend {
        pos: Arc::clone(&pos),
        seeks: Arc::clone(&seeks),
    }));
    start_playback(&mut h.editor, 10.0);
    tick_playback(&mut h.editor.ui.captions_editor, 11.0);
    assert_eq!(h.editor.ui.captions_editor.playhead_ms, 1500);
    tick_playback(&mut h.editor.ui.captions_editor, 11.2);
    assert_eq!(h.editor.ui.captions_editor.playhead_ms, 1700);
    assert_eq!(*seeks.lock().unwrap(), vec![1500]);

    // (b) Async backend still reporting a lagging position inside the cut:
    // resend is throttled for 250 ms so every repaint does not spam seek.
    seeks.lock().unwrap().clear();
    start_playback(&mut h.editor, 20.0);
    *pos.lock().unwrap() = Some(600);
    tick_playback(&mut h.editor.ui.captions_editor, 20.6);
    assert_eq!(*seeks.lock().unwrap(), vec![1500]);
    *pos.lock().unwrap() = Some(700);
    tick_playback(&mut h.editor.ui.captions_editor, 20.7);
    assert_eq!(
        *seeks.lock().unwrap(),
        vec![1500],
        "must not re-send seek while lagging position moved < 250 ms"
    );
    *pos.lock().unwrap() = Some(900);
    tick_playback(&mut h.editor.ui.captions_editor, 20.9);
    assert_eq!(
        *seeks.lock().unwrap(),
        vec![1500, 1500],
        "resends seek once lagging position advances >= 250 ms"
    );
}

#[test]
fn m109_s9_captions_playback_stops_at_effective_end_ms() {
    let course = media_course(json!([{
        "id": "aud",
        "name": "Narration",
        "kind": {
            "type": "audio", "src": "voice.wav",
            "trim": { "start_ms": 0, "end_ms": 4000 },
            "cuts": [{ "start_ms": 3000, "end_ms": 4000 }]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 48.0, "h": 48.0 }
    }]));
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor
        .media
        .push("voice.wav".to_owned(), Arc::from(b"RIFFfakewav".as_slice()));
    h.editor.open_captions_editor("s1", "aud");
    let backend = NullBackend::new();
    h.editor.ui.captions_editor.player = Some(Box::new(backend.clone()));
    start_playback(&mut h.editor, 10.0);
    assert!(h.editor.ui.captions_editor.playing);

    // Effective end is 3000 ms (trailing cut [3000, 4000) touches trim.end_ms).
    tick_playback(&mut h.editor.ui.captions_editor, 13.2);
    assert!(
        !h.editor.ui.captions_editor.playing,
        "playback stopped at effective_end_ms"
    );
    assert_eq!(h.editor.ui.captions_editor.playhead_ms, 3000);
    assert!(
        !backend
            .recorded_calls()
            .iter()
            .any(|c| c.contains("seek:captions-editor-preview:4000")),
        "must not seek past effective_end_ms: {:?}",
        backend.recorded_calls()
    );

    // Also stops on a trailing cut against probed file_duration_ms with no trim.end_ms.
    let mut state = CaptionsEditorState::default();
    let backend2 = NullBackend::new();
    state.cuts = vec![MediaCut {
        start_ms: 3000,
        end_ms: 5000,
    }];
    state.file_duration_ms = Some(5000);
    state.playing = true;
    state.play_started_at = 0.0;
    state.player = Some(Box::new(backend2.clone()));
    tick_playback(&mut state, 3.1);
    assert!(!state.playing);
    assert_eq!(state.playhead_ms, 3000);
    assert!(
        !backend2
            .recorded_calls()
            .iter()
            .any(|c| c.contains("seek:captions-editor-preview:5000")),
        "must not seek to file end past trailing cut: {:?}",
        backend2.recorded_calls()
    );
}

#[test]
fn m109_s9_captions_removed_row_remove_button_stays_inside_dialog() {
    let (mut h, slide_id, obj_id) = captions_harness();
    h.editor.open_captions_editor(&slide_id, &obj_id);
    h.idle_frame();
    h.idle_frame();
    let save_top = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Save"))
        .expect("Save button in dialog")
        .bounds
        .min
        .y;
    let dialog_min_x = (2400.0 - crate::dialog::DIALOG_LARGE) * 0.5;
    let dialog_max_x = (2400.0 + crate::dialog::DIALOG_LARGE) * 0.5;
    assert!(
        h.find_text("Removed part").is_some(),
        "removed row displays 'Removed part'"
    );
    let remove_buttons: Vec<egui::Rect> = h
        .last_widgets
        .iter()
        .filter(|w| {
            w.label.as_deref() == Some("Remove")
                && w.bounds.min.x >= dialog_min_x - 1.0
                && w.bounds.max.y <= save_top
        })
        .map(|w| w.bounds)
        .collect();
    assert_eq!(remove_buttons.len(), 2, "two cue rows have Remove buttons");
    for rect in &remove_buttons {
        assert!(
            rect.max.x <= dialog_max_x + 1.0,
            "Remove button overflowed dialog right edge ({dialog_max_x}): {rect:?}"
        );
    }
    // Both rows' Remove buttons align cleanly inside the dialog (not pushed right).
    assert!(
        (remove_buttons[0].max.x - remove_buttons[1].max.x).abs() < 24.0,
        "removed-row Remove button should align with kept-row Remove button: {remove_buttons:?}"
    );
}

#[test]
fn m109_s9_audio_and_video_editors_seed_trim_and_cuts_through_clip_map() {
    use coursecraft_codecs::Pcm;
    use coursecraft_codecs::edit::encode_pcm_wav;
    use coursecraft_course::{ClipMap, Trim};

    // 4 s WAV at 8 kHz (fast to encode/decode in tests).
    let samples: Vec<f32> = (0..32_000).map(|i| ((i % 100) as f32) / 100.0).collect();
    let wav = encode_pcm_wav(&Pcm {
        sample_rate: 8_000,
        channels: 1,
        samples,
    })
    .expect("wav");

    // Trim [800, 3200) + cut [1600, 2400) on 4000 ms file -> kept length 1600 ms.
    let trim = Some(Trim {
        start_ms: 800,
        end_ms: Some(3200),
    });
    let cuts = vec![MediaCut {
        start_ms: 1600,
        end_ms: 2400,
    }];
    let expected_len = ClipMap::new(trim, &cuts, Some(4000))
        .clip_length_ms()
        .expect("finite clip length");
    assert_eq!(expected_len, 1600);

    let course = media_course(json!([{
        "id": "aud",
        "name": "Narration",
        "kind": {
            "type": "audio", "src": "tone.wav",
            "trim": { "start_ms": 800, "end_ms": 3200 },
            "cuts": [{ "start_ms": 1600, "end_ms": 2400 }]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 48.0, "h": 48.0 }
    }]));
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor
        .media
        .push("tone.wav".to_owned(), Arc::from(wav.clone()));
    h.editor.open_audio_editor("s1", "aud");
    let state = &h.editor.ui.audio_editor;
    assert!(state.open);
    assert_eq!(
        state.duration_ms(),
        expected_len,
        "preview duration must equal ClipMap::clip_length_ms()"
    );
    assert!(crate::audio_editor::edits_include_cuts(
        &state.edits,
        state.trim,
        &state.cuts,
        Some(4000),
    ));

    // Overlapping cuts [500, 1500) + [1000, 2000) on 4000 ms file -> merged [500, 2000), kept 2500 ms.
    let overlap_course = media_course(json!([{
        "id": "aud",
        "name": "Narration",
        "kind": {
            "type": "audio", "src": "tone.wav",
            "cuts": [
                { "start_ms": 500, "end_ms": 1500 },
                { "start_ms": 1000, "end_ms": 2000 }
            ]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 48.0, "h": 48.0 }
    }]));
    let mut h2 = TestHarness::new_with_size(overlap_course, (1600.0, 900.0));
    h2.editor.selection.slide = "s1".to_owned();
    h2.editor.media.push("tone.wav".to_owned(), Arc::from(wav));
    h2.editor.open_audio_editor("s1", "aud");
    assert_eq!(
        h2.editor.ui.audio_editor.duration_ms(),
        2500,
        "overlapping cuts must merge through ClipMap and not over-cut kept audio"
    );

    // Video editor seeded edits for trim [2000, 8000) + cuts [4000, 6000) on 10 s file.
    let v_trim = Some(Trim {
        start_ms: 2000,
        end_ms: Some(8000),
    });
    let v_cuts = vec![MediaCut {
        start_ms: 4000,
        end_ms: 6000,
    }];
    let v_edits = crate::video_editor::cut_edits(v_trim, &v_cuts, Some(10_000));
    assert_eq!(
        crate::video_editor::effective_duration_ms(10_000, &v_edits),
        ClipMap::new(v_trim, &v_cuts, Some(10_000))
            .clip_length_ms()
            .expect("video clip length")
    );
    assert!(crate::video_editor::edits_include_cuts(
        &v_edits,
        v_trim,
        &v_cuts,
        Some(10_000),
    ));
}

#[test]
fn m109_s9_replacing_the_file_tells_the_author_its_removed_parts_were_cleared() {
    let course = media_course(json!([audio_with_cuts()]));
    let mut h = TestHarness::new_with_size(course, (2400.0, 1400.0));
    select(&mut h, "aud");
    h.editor.pending_image_pick = Some(crate::PendingImagePick::ReplaceObject("aud".to_owned()));
    let wav: Vec<u8> = vec![82, 73, 70, 70, 0, 0, 0, 0, 87, 65, 86, 69];
    let _ = h.editor.import_audio("fresh.wav", &wav);
    assert!(
        cuts_of(&h, "aud").is_empty(),
        "the engine clears the old cuts"
    );
    let status = h
        .editor
        .ui
        .status_message
        .as_ref()
        .map(|(message, _)| message.clone())
        .unwrap_or_default();
    assert!(status.contains("removed parts were cleared"), "{status:?}");
}

#[test]
fn huntm109_e_audio_editor_save_retimes_captions_to_clip_time() {
    use coursecraft_codecs::Pcm;
    use coursecraft_codecs::edit::encode_pcm_wav;
    // 10 s mono WAV at 8 kHz.
    let samples: Vec<f32> = (0..80_000).map(|i| ((i % 100) as f32) / 100.0).collect();
    let wav = encode_pcm_wav(&Pcm {
        sample_rate: 8_000,
        channels: 1,
        samples,
    })
    .expect("wav");
    let course = media_course(json!([{
        "id": "aud",
        "name": "Narration",
        "kind": {
            "type": "audio", "src": "tone.wav",
            "captions": "tone.vtt",
            "trim": { "start_ms": 1000, "end_ms": 8000 },
            "cuts": [{ "start_ms": 2000, "end_ms": 4000 }]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 48.0, "h": 48.0 }
    }]));
    let mut h = TestHarness::new_with_size(course, (2400.0, 1400.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.media.push("tone.wav".to_owned(), Arc::from(wav));
    h.editor.media.push(
        "tone.vtt".to_owned(),
        Arc::from(b"WEBVTT\n\n00:05.000 --> 00:06.000\nKept caption\n".as_slice()),
    );
    h.editor.open_audio_editor("s1", "aud");
    assert!(
        crate::audio_editor::save_audio_editor(&mut h.editor),
        "save with seeded trim and cut edits succeeds"
    );
    let slide = h.editor.session.course.slide("s1").unwrap();
    let (obj, _) = slide.object("aud").unwrap();
    let (src, trim, cuts, captions) = match &obj.kind {
        ObjectKind::Audio {
            src,
            trim,
            cuts,
            captions,
            ..
        } => (src.clone(), *trim, cuts.clone(), captions.clone()),
        _ => panic!("audio"),
    };
    assert!(trim.is_none() && cuts.is_empty());
    assert_ne!(src, "tone.wav");
    // The new file is clip time: file 5000 in the original is clip
    // 5000 - 1000 (trim start) - 2000 (removed part) = 2000. The
    // caption file attached to the clip must be retimed to match.
    let cap_src = captions.expect("captions remain attached");
    let bytes = h.editor.media_get(&cap_src).expect("caption asset");
    let vtt = String::from_utf8_lossy(bytes);
    assert!(
        vtt.contains("00:02.000 --> 00:03.000"),
        "captions must be retimed to clip time after the editor renders trim and cuts out; got {vtt:?}"
    );
}

#[test]
fn huntm109_e_editor_undo_seed_then_save_does_not_fail_with_internal_error() {
    use coursecraft_codecs::Pcm;
    use coursecraft_codecs::edit::encode_pcm_wav;
    let samples: Vec<f32> = (0..32_000).map(|i| ((i % 100) as f32) / 100.0).collect();
    let wav = encode_pcm_wav(&Pcm {
        sample_rate: 8_000,
        channels: 1,
        samples,
    })
    .expect("wav");
    let course = media_course(json!([{
        "id": "aud",
        "name": "Narration",
        "kind": {
            "type": "audio", "src": "tone.wav",
            "cuts": [
                { "start_ms": 1000, "end_ms": 2000 },
                { "start_ms": 3000, "end_ms": 4000 }
            ]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 48.0, "h": 48.0 }
    }]));
    let mut h = TestHarness::new_with_size(course, (2400.0, 1400.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.media.push("tone.wav".to_owned(), Arc::from(wav));
    h.editor.open_audio_editor("s1", "aud");
    // Undo one seeded cut edit and apply a fade on the remaining clip.
    assert!(h.editor.ui.audio_editor.undo_edit());
    assert!(h.editor.ui.audio_editor.fade_in().is_ok());
    assert!(
        crate::audio_editor::save_audio_editor(&mut h.editor),
        "save after an undo inside the editor must not fail with an internal command message: {:?}",
        h.editor.ui.audio_editor.error
    );
}

#[test]
fn huntm109_e_replace_file_shorter_clears_cuts_that_no_longer_fit() {
    use coursecraft_codecs::Pcm;
    use coursecraft_codecs::edit::encode_pcm_wav;
    let long: Vec<f32> = (0..32_000).map(|i| ((i % 100) as f32) / 100.0).collect();
    let long_wav = encode_pcm_wav(&Pcm {
        sample_rate: 8_000,
        channels: 1,
        samples: long,
    })
    .expect("long wav");
    let short: Vec<f32> = (0..12_000).map(|i| ((i % 100) as f32) / 100.0).collect();
    let short_wav = encode_pcm_wav(&Pcm {
        sample_rate: 8_000,
        channels: 1,
        samples: short,
    })
    .expect("short wav");
    let course = media_course(json!([audio_with_cuts()]));
    let mut h = TestHarness::new_with_size(course, (2400.0, 1400.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor
        .media
        .push("note.wav".to_owned(), Arc::from(long_wav));
    assert!(
        h.editor.replace_media_bytes("note.wav", &short_wav),
        "media library Replace file replaces the bytes"
    );
    // Replacing the file with a 1500 ms one should clear the cut
    // [2000, 4000) that no longer fits and say so (as the Replace
    // media picker and media.set_media do).
    assert!(
        cuts_of(&h, "aud").is_empty(),
        "cuts past the new shorter file must be cleared, got {:?}",
        cuts_of(&h, "aud")
    );
}

#[test]
fn huntm109_e_properties_removed_part_times_follow_the_trim_window() {
    let course = media_course(json!([{
        "id": "aud",
        "name": "Narration",
        "kind": {
            "type": "audio", "src": "note.wav",
            "trim": { "start_ms": 3000, "end_ms": 9000 },
            "cuts": [{ "start_ms": 2000, "end_ms": 4000 }]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 48.0, "h": 48.0 }
    }]));
    let mut h = TestHarness::new_with_size(course, (2400.0, 1400.0));
    select(&mut h, "aud");
    h.scroll_right_panel_to("Removed parts");
    let row_rect = h
        .editor
        .ui
        .properties
        .media_cut_row_rects
        .first()
        .map(|(_, rect)| *rect)
        .expect("cut row laid out");
    // Trim starts at 3 s, so the removed part that matters is
    // [3000, 4000), not the stored [2000, 4000) that the row shows.
    assert!(
        h.find_text_in("0:03.0", row_rect).is_some(),
        "Removed-part row should show the 0:03.0 start actually removed inside the trim window"
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn synthetic_mp4_bytes(secs: u32) -> Vec<u8> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use coursecraft_video::mp4::{AudioSettings, Mp4Settings, Mp4Writer};

    struct Guard(std::path::PathBuf);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    static SEQ: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("coursecraft-m109-s9-{pid}-{nanos}-{seq}.mp4"));
    let _guard = Guard(path.clone());

    let (width, height, fps) = (64, 48, 10);
    let settings = Mp4Settings {
        width,
        height,
        fps,
        audio: Some(AudioSettings {
            sample_rate: 48_000,
            channels: 1,
        }),
        video_bitrate_bps: 300_000,
    };
    let mut writer = Mp4Writer::create(&path, settings).expect("create Mp4Writer");
    let total_frames = fps * secs;
    let samples_per_frame = 48_000 / fps as usize;
    let audio = vec![0i16; samples_per_frame];
    let rgba = vec![128u8; (width * height * 4) as usize];
    for i in 0..total_frames {
        let pts_ms = u64::from(i) * 1000 / u64::from(fps);
        writer.write_audio(&audio, pts_ms).expect("write audio");
        writer.write_frame(&rgba, pts_ms).expect("write frame");
    }
    writer.finish().expect("finish mp4");
    std::fs::read(&path).expect("read synthetic mp4")
}

#[test]
fn m109_s9_audio_editor_undo_all_seeded_edits_saves_and_clears_cuts() {
    use coursecraft_codecs::Pcm;
    use coursecraft_codecs::edit::encode_pcm_wav;

    let samples: Vec<f32> = (0..40_000).map(|i| ((i % 100) as f32) / 100.0).collect();
    let wav = encode_pcm_wav(&Pcm {
        sample_rate: 8_000,
        channels: 1,
        samples,
    })
    .expect("wav");
    let course = media_course(json!([{
        "id": "aud",
        "name": "Narration",
        "kind": {
            "type": "audio", "src": "tone.wav",
            "cuts": [{ "start_ms": 2000, "end_ms": 4000 }]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 48.0, "h": 48.0 }
    }]));
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.media.push("tone.wav".to_owned(), Arc::from(wav));
    h.editor.open_audio_editor("s1", "aud");
    assert_eq!(h.editor.ui.audio_editor.edits.len(), 1);

    assert!(h.editor.ui.audio_editor.undo_edit());
    assert!(h.editor.ui.audio_editor.edits.is_empty());

    // Render dialog and verify Save is enabled, then click Save.
    h.idle_frame();
    h.idle_frame();
    let save_widget = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Save"))
        .expect("Save button in Audio Editor");
    assert!(
        !save_widget.disabled,
        "Save must stay enabled after undoing all seeded edits"
    );
    let undo_before = h.editor.session.undo_len();
    h.click_at(save_widget.bounds.center());
    h.idle_frame();

    assert!(!h.editor.ui.audio_editor.open, "dialog closed on save");
    let slide = h.editor.session.course.slide("s1").expect("slide");
    let (obj, _) = slide.object("aud").expect("aud");
    match &obj.kind {
        ObjectKind::Audio {
            src, trim, cuts, ..
        } => {
            assert_eq!(src, "tone.wav", "original file kept intact");
            assert!(trim.is_none());
            assert!(cuts.is_empty(), "cuts cleared on save: {cuts:?}");
        }
        other => panic!("expected audio: {other:?}"),
    }
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before + 1,
        "clearing seeded edits is one undo step"
    );
    assert!(h.editor.run("edit.undo", json!({})).is_some());
    assert_eq!(
        cuts_of(&h, "aud"),
        vec![MediaCut {
            start_ms: 2000,
            end_ms: 4000,
        }],
        "one Undo restores the original cut"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m109_s9_video_editor_undo_all_seeded_edits_saves_and_clears_cuts() {
    let mp4 = synthetic_mp4_bytes(5);
    let course = media_course(json!([{
        "id": "vid",
        "name": "Clip",
        "kind": {
            "type": "video", "src": "clip.mp4",
            "cuts": [{ "start_ms": 2000, "end_ms": 4000 }]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 320.0, "h": 180.0 }
    }]));
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor.media.push("clip.mp4".to_owned(), Arc::from(mp4));
    h.editor.open_video_editor("s1", "vid");
    assert!(h.editor.ui.video_editor.open);
    assert_eq!(h.editor.ui.video_editor.edits.len(), 1);

    assert!(h.editor.ui.video_editor.undo_edit());
    assert!(h.editor.ui.video_editor.edits.is_empty());

    h.idle_frame();
    h.idle_frame();
    let save_widget = h
        .last_widgets
        .iter()
        .find(|w| w.label.as_deref() == Some("Save"))
        .expect("Save button in Video Editor");
    assert!(
        !save_widget.disabled,
        "Video Editor Save must stay enabled after undoing all seeded edits"
    );
    let undo_before = h.editor.session.undo_len();
    assert!(crate::video_editor::start_video_save(&mut h.editor));
    assert!(!h.editor.ui.video_editor.open, "dialog closed on save");

    let slide = h.editor.session.course.slide("s1").expect("slide");
    let (obj, _) = slide.object("vid").expect("vid");
    match &obj.kind {
        ObjectKind::Video {
            src, trim, cuts, ..
        } => {
            assert_eq!(src, "clip.mp4", "original video file kept intact");
            assert!(trim.is_none());
            assert!(cuts.is_empty(), "cuts cleared on save: {cuts:?}");
        }
        other => panic!("expected video: {other:?}"),
    }
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);
    assert!(h.editor.run("edit.undo", json!({})).is_some());
    assert_eq!(
        cuts_of(&h, "vid"),
        vec![MediaCut {
            start_ms: 2000,
            end_ms: 4000,
        }],
        "one Undo restores the original cut"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m109_s9_replace_media_bytes_invalidates_cached_video_duration() {
    let short_mp4 = synthetic_mp4_bytes(2);
    let course = media_course(json!([{
        "id": "vid",
        "name": "Clip",
        "kind": {
            "type": "video", "src": "clip.mp4",
            "cuts": [{ "start_ms": 3000, "end_ms": 5000 }]
        },
        "frame": { "x": 40.0, "y": 40.0, "w": 320.0, "h": 180.0 }
    }]));
    let mut h = TestHarness::new_with_size(course, (1600.0, 900.0));
    h.editor.selection.slide = "s1".to_owned();
    h.editor
        .media
        .push("clip.mp4".to_owned(), Arc::from(b"old-video".as_slice()));
    if let Ok(mut durations) = h.editor.video_durations.lock() {
        durations.insert("clip.mp4".to_owned(), Some(10_000));
    }
    assert_eq!(
        crate::timeline::cuts::probed_file_ms(&h.editor, true, "clip.mp4"),
        Some(10_000)
    );

    assert!(h.editor.replace_media_bytes("clip.mp4", &short_mp4));
    let probed = crate::timeline::cuts::probed_file_ms(&h.editor, true, "clip.mp4");
    assert_ne!(
        probed,
        Some(10_000),
        "video_durations cache must not retain stale 10000 ms duration"
    );
    assert!(
        probed.is_some_and(|ms| (1_500..=2_500).contains(&ms)),
        "probed duration should reflect the new 2 s video, got {probed:?}"
    );
    assert!(
        cuts_of(&h, "vid").is_empty(),
        "cuts past the shorter replacement video were cleared"
    );
}
