//! Tests for timeline slide cue points, cue snapping, and audio waveform caching.

use crate::test_harness::TestHarness;
use coursecraft_course::Course;
use egui::{Event, Key, Modifiers};

fn hello() -> Course {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    Course::from_json(&json).expect("valid course")
}

fn playing_timeline() -> TestHarness {
    let mut harness = crate::tests::timeline_harness_with_fake();
    harness.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    harness.idle_frame();
    harness.editor.ui.timeline.playhead_ms = 2500;
    let button = harness.editor.ui.timeline.play_button_rect.unwrap();
    harness.click_at(button.center());
    harness.idle_frame();
    assert!(harness.editor.timeline_playback.is_playing());
    harness
}

#[test]
fn m100_50_full_reporter_flow_cues_during_playback_and_seek() {
    use crate::timeline_playback::{TimelinePlayback, tests::FakeTimelineMedia};
    use coursecraft_logic::{Input, Player};

    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1, "id": "course", "title": "Course",
            "slide_size": {"w": 1280, "h": 720},
            "scenes": [{"id": "scene", "title": "Scene", "slides": [{
                "id": "slide", "title": "Slide", "duration_ms": 10000,
                "objects": [{
                    "id": "audio", "kind": {"type": "audio", "src": "voice.wav", "autoplay": true},
                    "frame": {"x": 20, "y": 20, "w": 48, "h": 48}
                }, {
                    "id": "bullets", "name": "Bullet list",
                    "kind": {"type": "text", "text": "First\nSecond\nThird"},
                    "frame": {"x": 80, "y": 20, "w": 300, "h": 100},
                    "entrance": {"effect": {"type": "fade"}, "sequence": "by_paragraph",
                        "duration_ms": 400, "easing": "linear"}
                }]
            }]}]
        })
        .to_string(),
    )
    .unwrap();
    let mut h = TestHarness::new(course);
    h.editor
        .media
        .set_all(vec![("voice.wav".into(), vec![2u8; 64].into())]);
    h.editor
        .set_timeline_playback(TimelinePlayback::with_backend(Box::new(
            FakeTimelineMedia::new(),
        )));
    h.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    h.idle_frame();
    h.click_at(h.editor.ui.timeline.play_button_rect.unwrap().center());
    h.idle_frame();
    let backend_calls = h.editor.timeline_playback.backend_calls_for_test();
    assert!(
        backend_calls
            .iter()
            .any(|call| call == "play:audio:voice.wav")
    );
    let cue_times = [1500, 3800, 6400];
    for ms in cue_times {
        assert!(h.editor.timeline_playback.is_playing());
        h.editor
            .timeline_playback
            .set_position_for_test("audio", u64::from(ms));
        h.press(Key::C, Modifiers::NONE);
        h.idle_frame();
        assert!(h.editor.timeline_playback.is_playing());
        assert_eq!(h.editor.ui.timeline.playhead_ms, ms);
        assert_eq!(
            h.editor.timeline_playback.backend_calls_for_test(),
            backend_calls
        );
    }
    let slide = h.editor.session.course.slide("slide").unwrap();
    assert_eq!(
        slide
            .cue_points
            .iter()
            .map(|cue| cue.at_ms)
            .collect::<Vec<_>>(),
        cue_times
    );

    let row = h.editor.ui.timeline.object_row_rects["bullets"];
    h.right_click_at(row.left_center() + egui::vec2(55.0, 0.0));
    let align = h.find_text("Align bullets to cues").unwrap();
    h.click_at(align);
    h.idle_frame();
    let course = &h.editor.session.course;
    let starts = course
        .slide("slide")
        .unwrap()
        .object("bullets")
        .unwrap()
        .0
        .entrance
        .as_ref()
        .unwrap()
        .custom_paragraph_starts();
    assert_eq!(starts, Some(cue_times.as_slice()));

    let mut player = Player::new(course).unwrap();
    player.handle(&Input::Start);
    let opacities = |player: &Player<'_>| {
        player
            .sample_object_parts("bullets", 3)
            .unwrap()
            .into_iter()
            .map(|sample| sample.opacity)
            .collect::<Vec<_>>()
    };
    let mut previous = 0;
    for (ms, expected) in [
        (1400, [0.0, 0.0, 0.0]),
        (1600, [0.25, 0.0, 0.0]),
        (2000, [1.0, 0.0, 0.0]),
        (3900, [1.0, 0.25, 0.0]),
        (6500, [1.0, 1.0, 0.25]),
        (7000, [1.0, 1.0, 1.0]),
    ] {
        player.handle(&Input::Tick { ms: ms - previous });
        assert_eq!(opacities(&player), expected, "at {ms} ms");
        previous = ms;
    }
    player.handle(&Input::PlayerSeek { ms: 1000 });
    assert_eq!(opacities(&player), [0.0, 0.0, 0.0]);
    previous = 1000;
    for (index, ms) in cue_times.into_iter().enumerate() {
        player.handle(&Input::Tick {
            ms: ms - 1 - previous,
        });
        assert_eq!(opacities(&player)[index], 0.0);
        player.handle(&Input::Tick { ms: 1 });
        // A fade starts at zero opacity. Reduced motion reveals the exact start boundary.
        assert_eq!(opacities(&player)[index], 0.0);
        player.set_reduced_motion(true);
        assert_eq!(opacities(&player)[index], 1.0, "at cue {ms} ms");
        player.set_reduced_motion(false);
        player.handle(&Input::Tick { ms: 1 });
        assert!(opacities(&player)[index] > 0.0);
        previous = ms + 1;
    }
}

#[test]
fn m100_49_c_key_and_menu_keep_playback_running() {
    let mut harness = playing_timeline();
    let calls = harness.editor.timeline_playback.backend_calls_for_test();
    assert!(calls.iter().any(|call| call == "play:aud:note.wav"));
    for position in [700, 1300, 1900] {
        harness.editor.ui.timeline.focused = true;
        harness
            .editor
            .timeline_playback
            .set_position_for_test("aud", position);
        harness.frame(vec![Event::Key {
            key: Key::C,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        harness.frame(vec![Event::Key {
            key: Key::C,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        assert!(harness.editor.timeline_playback.is_playing());
    }
    let cues = &harness
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .cue_points;
    assert_eq!(
        cues.iter().map(|cue| cue.at_ms).collect::<Vec<_>>(),
        [2700, 3300, 3900]
    );
    let cue = cues[0].id.clone();
    let marker = harness.editor.ui.timeline.slide_cue_rects[&cue].center();
    harness.advance_time(0.5);
    harness.double_click_at(marker);
    harness.idle_frame();
    harness
        .editor
        .ui
        .timeline
        .slide_cue_rename
        .as_mut()
        .unwrap()
        .text = "Verse".into();
    let rename = harness.find_texts("Rename").into_iter().last().unwrap();
    harness.click_at(rename);
    harness
        .editor
        .timeline_playback
        .set_position_for_test("aud", 2000);
    harness.idle_frame();
    assert_eq!(
        harness
            .editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .cue_points[0]
            .name,
        "Verse"
    );
    assert_eq!(harness.editor.ui.timeline.playhead_ms, 4000);
    assert!(harness.editor.timeline_playback.is_playing());

    let audio_bar = harness.editor.ui.timeline.object_bar_rects["aud"];
    // The audio bar spans 6000 ms. Drag the cue 500 ms to the left.
    harness.drag_by(
        marker,
        egui::vec2(-audio_bar.width() / 12.0, 0.0),
        6,
        Modifiers::NONE,
    );
    harness
        .editor
        .timeline_playback
        .set_position_for_test("aud", 2100);
    harness.idle_frame();
    assert_eq!(
        harness
            .editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .cue_points[0]
            .at_ms,
        2200
    );
    assert_eq!(harness.editor.ui.timeline.playhead_ms, 4100);
    assert!(harness.editor.timeline_playback.is_playing());

    let marker = harness.editor.ui.timeline.slide_cue_rects[&cue].center();
    harness.click_at(marker);
    harness.press(Key::Delete, Modifiers::NONE);
    harness
        .editor
        .timeline_playback
        .set_position_for_test("aud", 2200);
    harness.idle_frame();
    assert_eq!(harness.editor.ui.timeline.playhead_ms, 4200);
    let empty_track = harness.editor.ui.timeline.empty_track_rect.unwrap();
    harness.right_click_at(empty_track.center());
    harness.idle_frame();
    let add = harness.find_text("Add Cue Point at Playhead").unwrap();
    harness.click_at(add);
    harness
        .editor
        .timeline_playback
        .set_position_for_test("aud", 2300);
    harness.idle_frame();
    let cues = &harness
        .editor
        .session
        .course
        .slide("s1")
        .unwrap()
        .cue_points;
    assert_eq!(
        cues.iter().map(|cue| cue.at_ms).collect::<Vec<_>>(),
        [3300, 3900, 4200]
    );
    assert_eq!(harness.editor.ui.timeline.playhead_ms, 4300);
    crate::timeline_menu::clear_cues(&mut harness.editor, "s1", None);
    harness
        .editor
        .timeline_playback
        .set_position_for_test("aud", 2400);
    harness.idle_frame();
    assert!(
        harness
            .editor
            .session
            .course
            .slide("s1")
            .unwrap()
            .cue_points
            .is_empty()
    );
    assert!(harness.editor.timeline_playback.is_playing());
    assert_eq!(harness.editor.ui.timeline.playhead_ms, 4400);
    assert_eq!(
        harness.editor.timeline_playback.backend_calls_for_test(),
        calls
    );
}

#[test]
fn m100_49_other_edit_same_frame_and_undo_pause_playback() {
    let mut harness = playing_timeline();
    crate::timeline_menu::add_cue_at_playhead(&mut harness.editor);
    harness
        .editor
        .run(
            "slide.update",
            serde_json::json!({
                "slide": "s1", "title": "Renamed"
            }),
        )
        .unwrap();
    harness.idle_frame();
    assert!(!harness.editor.timeline_playback.is_playing());

    let mut harness = playing_timeline();
    crate::timeline_menu::add_cue_at_playhead(&mut harness.editor);
    harness.idle_frame();
    assert!(harness.editor.timeline_playback.is_playing());
    harness.editor.session.undo().unwrap();
    harness.idle_frame();
    assert!(!harness.editor.timeline_playback.is_playing());
}

#[test]
fn add_move_rename_delete_slide_cue_and_undo() {
    let mut harness = TestHarness::new(hello());
    harness.editor.selection.slide = "s-intro".into();
    harness.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    harness.idle_frame();

    // Focus the timeline by clicking inside its panel rect, then press C at playhead 1500ms.
    let panel_center = harness
        .editor
        .ui
        .timeline
        .panel_rect
        .expect("timeline panel rect")
        .center();
    harness.click_at(panel_center);
    harness.editor.ui.timeline.playhead_ms = 1500;
    harness.frame(vec![Event::Key {
        key: Key::C,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);

    let cues = &harness
        .editor
        .session
        .course
        .slide("s-intro")
        .unwrap()
        .cue_points;
    assert_eq!(cues.len(), 1);
    assert_eq!(cues[0].at_ms, 1500);
    let cue_id = cues[0].id.clone();
    let orig_name = cues[0].name.clone();

    // Move cue to 2500ms.
    harness.editor.run(
        "slide.set_cue",
        serde_json::json!({
            "slide": "s-intro",
            "cue": cue_id,
            "patch": { "at_ms": 2500 },
        }),
    );
    assert_eq!(
        harness
            .editor
            .session
            .course
            .slide("s-intro")
            .unwrap()
            .cue_points[0]
            .at_ms,
        2500
    );

    // Rename cue.
    harness.editor.run(
        "slide.set_cue",
        serde_json::json!({
            "slide": "s-intro",
            "cue": cue_id,
            "patch": { "name": "Verse 1" },
        }),
    );
    assert_eq!(
        harness
            .editor
            .session
            .course
            .slide("s-intro")
            .unwrap()
            .cue_points[0]
            .name,
        "Verse 1"
    );

    // Delete cue via Delete key while selected.
    harness.editor.ui.timeline.slide_cue_selected = Some((None, cue_id.clone()));
    harness.frame(vec![Event::Key {
        key: Key::Delete,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(
        harness
            .editor
            .session
            .course
            .slide("s-intro")
            .unwrap()
            .cue_points
            .is_empty()
    );

    // Undo delete -> cue is back with renamed name at 2500ms.
    harness.editor.session.undo().unwrap();
    let cues = &harness
        .editor
        .session
        .course
        .slide("s-intro")
        .unwrap()
        .cue_points;
    assert_eq!(cues.len(), 1);
    assert_eq!(cues[0].name, "Verse 1");
    assert_eq!(cues[0].at_ms, 2500);

    // Undo rename -> original name.
    harness.editor.session.undo().unwrap();
    assert_eq!(
        harness
            .editor
            .session
            .course
            .slide("s-intro")
            .unwrap()
            .cue_points[0]
            .name,
        orig_name
    );

    // Undo move -> back to 1500ms.
    harness.editor.session.undo().unwrap();
    assert_eq!(
        harness
            .editor
            .session
            .course
            .slide("s-intro")
            .unwrap()
            .cue_points[0]
            .at_ms,
        1500
    );

    // Undo add -> empty again.
    harness.editor.session.undo().unwrap();
    assert!(
        harness
            .editor
            .session
            .course
            .slide("s-intro")
            .unwrap()
            .cue_points
            .is_empty()
    );
}

#[test]
fn object_drag_snaps_to_slide_cue_point() {
    let mut harness = TestHarness::new(hello());
    harness.editor.selection.slide = "s-intro".into();
    harness.editor.ui.bottom_tab = crate::BottomTab::Timeline;
    harness.editor.run(
        "slide.add_cue",
        serde_json::json!({
            "slide": "s-intro",
            "at_ms": 2450,
            "name": "SnapTarget",
        }),
    );
    harness.idle_frame();

    let bar_rect = *harness
        .editor
        .ui
        .timeline
        .object_bar_rects
        .get("btn-start")
        .expect("btn-start bar rect");
    let right_handle = *harness
        .editor
        .ui
        .timeline
        .object_right_handle_rects
        .get("btn-start")
        .expect("btn-start right handle");

    // Drag right handle to ~2450ms (slide duration is 5000ms).
    let track_width = bar_rect.width();
    let target_x = bar_rect.min.x + (2450.0 / 5000.0) * track_width;
    let start_pos = right_handle.center();
    let end_pos = egui::pos2(target_x, start_pos.y);

    harness.frame(vec![
        Event::PointerMoved(start_pos),
        Event::PointerButton {
            pos: start_pos,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
    ]);
    harness.frame(vec![Event::PointerMoved(end_pos)]);
    harness.frame(vec![Event::PointerButton {
        pos: end_pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    }]);

    let (obj, _) = harness
        .editor
        .session
        .course
        .slide("s-intro")
        .unwrap()
        .object("btn-start")
        .unwrap();
    assert_eq!(obj.timing.end_ms, Some(2450));
}

#[test]
fn audio_waveform_is_cached_on_import() {
    let mut harness = TestHarness::new(hello());
    // Minimal 16-bit mono PCM WAV (0.5s @ 8kHz)
    let sample_rate: u32 = 8_000;
    let num_samples: usize = 4_000;
    let data_bytes = (num_samples * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..num_samples {
        let phase = std::f64::consts::TAU * 440.0 * i as f64 / f64::from(sample_rate);
        let s = (phase.sin() * 30_000.0) as i16;
        wav.extend_from_slice(&s.to_le_bytes());
    }

    let src = harness
        .editor
        .import_audio("sine.wav", &wav)
        .expect("import_audio");
    harness.editor.finish_audio_analysis();
    let cached = harness
        .editor
        .audio_waveforms
        .get(&src)
        .expect("waveform should be cached by media id")
        .as_ref()
        .expect("synthetic WAV should decode to peaks");
    assert!(!cached.is_empty() && cached.len() <= coursecraft_playback::MAX_WAVEFORM_PEAKS);
    assert!(cached.iter().all(|p| (0.0..=1.0).contains(p)));
}

#[test]
fn waveform_is_requested_once_and_filled_later() {
    let mut harness = TestHarness::new(hello());
    let sample_rate: u32 = 8_000;
    let num_samples = sample_rate / 2;
    let data_bytes = num_samples * 2;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..num_samples {
        let phase = std::f64::consts::TAU * 220.0 * f64::from(i) / f64::from(sample_rate);
        let s = (phase.sin() * 20_000.0) as i16;
        wav.extend_from_slice(&s.to_le_bytes());
    }

    let src = harness
        .editor
        .import_audio("tone.wav", &wav)
        .expect("import_audio");
    // The import starts one decode off the UI thread and does not wait for it. A
    // very fast decode may already be collected, so accept either state.
    assert!(
        harness.editor.audio_analysis_jobs.len() == 1
            || harness.editor.audio_waveforms.contains_key(&src),
        "one job pending or its result already in"
    );
    // Asking again while it runs never starts a second job for the same src.
    let _ = harness.editor.ensure_audio_waveform(&src);
    let _ = harness.editor.ensure_audio_waveform(&src);
    assert!(harness.editor.audio_analysis_jobs.len() <= 1);

    // Frames poll the job; the result fills the caches when it arrives.
    for _ in 0..500 {
        if harness.editor.audio_analysis_jobs.is_empty() {
            break;
        }
        harness.idle_frame();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(
        harness.editor.audio_analysis_jobs.is_empty(),
        "decode finished"
    );
    let peaks = harness
        .editor
        .audio_waveforms
        .get(&src)
        .and_then(|p| p.as_ref())
        .expect("peaks filled after the job finished");
    assert!(!peaks.is_empty());
    let duration = harness.editor.audio_durations.get(&src).copied().flatten();
    assert!(
        duration.is_some_and(|ms| (400..=600).contains(&ms)),
        "{duration:?}"
    );
    // Cached now: no new job.
    assert!(harness.editor.ensure_audio_waveform(&src).is_some());
    assert!(harness.editor.audio_analysis_jobs.is_empty());
}
