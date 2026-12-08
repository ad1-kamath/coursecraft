//! Step s3 tests for the Audio Editor modal window and Audio Tools wiring.

use std::sync::Arc;

use coursecraft_codecs::Pcm;
use coursecraft_codecs::edit::encode_pcm_wav;
use coursecraft_course::ObjectKind;
use coursecraft_engine::Session;
use egui::{Rect, pos2, vec2};

use crate::audio_editor::{
    AudioEditorState, MAX_ZOOM, MIN_ZOOM, ms_to_x, normalised_selection, pcm_duration_ms,
    save_audio_editor, x_to_ms,
};
use crate::ribbon::contextual;
use crate::ribbon::spec::ContextOp;
use crate::test_harness::TestHarness;

fn synthetic_wav(sample_rate: u32, duration_ms: u64, amplitude: f32) -> Vec<u8> {
    let frames = (u128::from(sample_rate) * u128::from(duration_ms) / 1000) as usize;
    let mut samples = Vec::with_capacity(frames);
    for i in 0..frames {
        let phase = (i as f32 / sample_rate as f32) * 440.0 * std::f32::consts::TAU;
        samples.push(phase.sin() * amplitude);
    }
    let pcm = Pcm {
        sample_rate,
        channels: 1,
        samples,
    };
    encode_pcm_wav(&pcm).expect("encode synthetic wav")
}

fn harness_with_audio(src: &str, bytes: Option<Vec<u8>>) -> (TestHarness, String, String) {
    let mut h = TestHarness::new(Session::blank("Audio Editor Test").course);
    let slide_id = h.editor.session.course.scenes[0].slides[0].id.clone();
    h.editor.selection.slide = slide_id.clone();

    if let Some(raw) = bytes {
        h.editor.media.push(src.to_owned(), Arc::from(raw));
    }

    let added = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "kind": { "type": "audio", "src": src },
                "frame": { "x": 40.0, "y": 40.0, "w": 64.0, "h": 64.0 }
            }),
        )
        .expect("add audio object");
    let obj_id = added["id"].as_str().expect("object id").to_owned();
    h.editor.selection.set_many([obj_id.as_str()]);
    (h, slide_id, obj_id)
}

#[test]
fn m85_s3_selection_and_zoom_math() {
    assert_eq!(normalised_selection(2_000, 500), Some((500, 2_000)));
    assert_eq!(normalised_selection(500, 2_000), Some((500, 2_000)));
    assert_eq!(normalised_selection(750, 750), None);

    let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(500.0, 120.0));
    let dur = 10_000;

    // Unzoomed round-trip.
    let x = ms_to_x(2_500, rect, dur, 1.0, 0.0);
    assert!((x - 135.0).abs() < 0.01);
    assert_eq!(x_to_ms(x, rect, dur, 1.0, 0.0), 2_500);

    // Zoomed 4x, scrolled 25% -> visible [0.1875, 0.4375] = [1875ms, 4375ms].
    let x_zoomed = ms_to_x(3_000, rect, dur, 4.0, 0.25);
    assert!((x_zoomed - 235.0).abs() < 0.01);
    assert_eq!(x_to_ms(x_zoomed, rect, dur, 4.0, 0.25), 3_000);

    // Clamping outside rect.
    assert_eq!(x_to_ms(rect.min.x - 50.0, rect, dur, 1.0, 0.0), 0);
    assert_eq!(x_to_ms(rect.max.x + 50.0, rect, dur, 1.0, 0.0), dur);

    // Zoom clamping.
    let mut state = AudioEditorState::default();
    assert_eq!(state.zoom, MIN_ZOOM);
    state.zoom_out();
    assert_eq!(state.zoom, MIN_ZOOM);
    for _ in 0..10 {
        state.zoom_in();
    }
    assert_eq!(state.zoom, MAX_ZOOM);
    for _ in 0..10 {
        state.zoom_out();
    }
    assert_eq!(state.zoom, MIN_ZOOM);
    assert_eq!(state.scroll_frac, 0.0);
}

#[test]
fn m85_s3_edit_ops_and_internal_undo_redo() {
    let wav = synthetic_wav(16_000, 2_000, 0.5);
    let (mut h, slide_id, obj_id) = harness_with_audio("media/tone.wav", Some(wav));

    h.editor.open_audio_editor(&slide_id, &obj_id);
    assert!(h.editor.ui.audio_editor.open);
    assert_eq!(h.editor.ui.audio_editor.duration_ms(), 2_000);
    assert!(!h.editor.ui.audio_editor.waveform_peaks.is_empty());

    // Delete selection [500, 1000] -> 1500 ms.
    {
        let st = &mut h.editor.ui.audio_editor;
        st.selection = Some((500, 1_000));
        st.delete_selection().expect("delete selection");
        assert_eq!(st.duration_ms(), 1_500);
        assert_eq!(st.edits.len(), 1);
    }

    // Insert 0.5 s silence at 200 ms -> 2000 ms.
    {
        let st = &mut h.editor.ui.audio_editor;
        st.playhead_ms = 200;
        st.silence_secs = 0.5;
        st.insert_silence().expect("insert silence");
        assert_eq!(st.duration_ms(), 2_000);
        assert_eq!(st.edits.len(), 2);
    }

    // Fade in + fade out + volume on selection.
    {
        let st = &mut h.editor.ui.audio_editor;
        st.selection = Some((0, 500));
        st.fade_in().expect("fade in");
        st.selection = Some((1_500, 2_000));
        st.fade_out().expect("fade out");
        st.selection = Some((500, 1_500));
        st.volume_percent = 50.0;
        st.apply_volume().expect("apply volume");
        assert_eq!(st.edits.len(), 5);
    }

    // Keep selection [200, 1200] -> 1000 ms.
    {
        let st = &mut h.editor.ui.audio_editor;
        st.selection = Some((200, 1_200));
        st.keep_selection().expect("keep selection");
        assert_eq!(st.duration_ms(), 1_000);
        assert_eq!(st.edits.len(), 6);
    }

    // Internal undo & redo update preview_pcm and edits.
    {
        let st = &mut h.editor.ui.audio_editor;
        assert!(st.undo_edit());
        assert_eq!(st.edits.len(), 5);
        assert_eq!(st.redo_edits.len(), 1);
        assert_eq!(st.duration_ms(), 2_000);

        assert!(st.redo_edit());
        assert_eq!(st.edits.len(), 6);
        assert!(st.redo_edits.is_empty());
        assert_eq!(st.duration_ms(), 1_000);

        // Undo all 6 edits restores original duration & PCM.
        for _ in 0..6 {
            assert!(st.undo_edit());
        }
        assert!(!st.undo_edit());
        assert!(st.edits.is_empty());
        assert_eq!(st.redo_edits.len(), 6);
        assert_eq!(st.preview_pcm.as_ref().map(pcm_duration_ms), Some(2_000));
    }
}

#[test]
fn m85_s3_save_is_one_undo_step_and_restores_original_asset() {
    let wav = synthetic_wav(16_000, 2_000, 0.4);
    let (mut h, slide_id, obj_id) = harness_with_audio("media/clip.wav", Some(wav.clone()));
    let rev_before = h.editor.session.revision;

    h.editor.open_audio_editor(&slide_id, &obj_id);
    h.editor.ui.audio_editor.selection = Some((0, 500));
    h.editor
        .ui
        .audio_editor
        .delete_selection()
        .expect("cut range");
    h.editor.ui.audio_editor.selection = Some((0, 400));
    h.editor.ui.audio_editor.fade_in().expect("fade in");

    assert!(save_audio_editor(&mut h.editor));
    assert!(!h.editor.ui.audio_editor.open);
    assert_eq!(
        h.editor.session.revision,
        rev_before + 1,
        "saving multiple audio edits must be one engine command"
    );

    let new_src = {
        let slide = h.editor.session.course.slide(&slide_id).expect("slide");
        let (obj, _) = slide.object(&obj_id).expect("obj");
        match &obj.kind {
            ObjectKind::Audio { src, .. } => src.clone(),
            other => panic!("expected audio object, got {other:?}"),
        }
    };
    assert_ne!(new_src, "media/clip.wav");
    assert!(
        h.editor.media_contains("media/clip.wav"),
        "original asset must stay in editor.media for undo"
    );
    let edited_bytes = h.editor.media_get(&new_src).expect("edited media bytes");
    let decoded = coursecraft_codecs::decode_pcm(edited_bytes, Some("m4a"))
        .expect("edited asset should decode");
    assert!(pcm_duration_ms(&decoded) > 0);
    assert!(pcm_duration_ms(&decoded) < 2_000);

    // One edit.undo restores the original src.
    h.editor
        .run("edit.undo", serde_json::json!({}))
        .expect("undo media.apply_edits");
    let restored_src = {
        let slide = h.editor.session.course.slide(&slide_id).expect("slide");
        let (obj, _) = slide.object(&obj_id).expect("obj");
        match &obj.kind {
            ObjectKind::Audio { src, .. } => src.clone(),
            other => panic!("expected audio object, got {other:?}"),
        }
    };
    assert_eq!(restored_src, "media/clip.wav");
    assert_eq!(
        h.editor.media_get("media/clip.wav").map(AsRef::as_ref),
        Some(wav.as_slice())
    );
}

#[test]
fn m85_s3_corrupt_audio_shows_error_and_leaves_course_unchanged() {
    // 1. Corrupt bytes in media store.
    let (mut h, slide_id, obj_id) =
        harness_with_audio("media/bad.wav", Some(b"not a valid audio file".to_vec()));
    let course_before = h.editor.session.course.clone();
    let rev_before = h.editor.session.revision;

    h.editor.open_audio_editor(&slide_id, &obj_id);
    assert!(h.editor.ui.audio_editor.open);
    assert!(h.editor.ui.audio_editor.original_pcm.is_none());
    assert!(h.editor.ui.audio_editor.preview_pcm.is_none());
    assert!(h.editor.ui.audio_editor.error.is_some());
    assert_eq!(h.editor.session.course, course_before);
    assert_eq!(h.editor.session.revision, rev_before);

    // Drawing a frame does not crash and shows the dialog + error cleanly.
    h.idle_frame();
    assert!(h.find_text("Audio editor").is_some());

    // 2. Missing media bytes.
    let (mut h2, slide2, obj2) = harness_with_audio("media/missing.wav", None);
    let course2_before = h2.editor.session.course.clone();
    let rev2_before = h2.editor.session.revision;

    h2.editor.open_audio_editor(&slide2, &obj2);
    assert!(h2.editor.ui.audio_editor.open);
    assert!(h2.editor.ui.audio_editor.original_pcm.is_none());
    assert!(h2.editor.ui.audio_editor.error.is_some());
    assert_eq!(h2.editor.session.course, course2_before);
    assert_eq!(h2.editor.session.revision, rev2_before);
}

#[test]
fn m85_s3_ribbon_audio_editor_availability() {
    let wav = synthetic_wav(16_000, 1_000, 0.3);
    let (mut h, slide_id, obj_id) = harness_with_audio("media/ok.wav", Some(wav));

    assert_eq!(
        contextual::available(&h.editor, ContextOp::AudioEditor),
        Ok(())
    );

    // Running via contextual::run opens the Audio Editor.
    contextual::run(&mut h.editor, ContextOp::AudioEditor, &mut Vec::new());
    assert!(h.editor.ui.audio_editor.open);
    assert_eq!(h.editor.ui.audio_editor.object_id, obj_id);

    // Missing file disables AudioEditor.
    let (mut h_missing, _, _) = harness_with_audio("media/absent.wav", None);
    assert!(contextual::available(&h_missing.editor, ContextOp::AudioEditor).is_err());

    // Non-audio object disables AudioEditor.
    let shape = h_missing
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": h_missing.editor.selection.slide,
                "kind": { "type": "shape", "shape": "rectangle", "fill": "#336699" },
                "frame": { "x": 100.0, "y": 100.0, "w": 120.0, "h": 80.0 }
            }),
        )
        .expect("add shape");
    let shape_id = shape["id"].as_str().expect("shape id");
    h_missing.editor.selection.set_many([shape_id]);
    assert!(contextual::available(&h_missing.editor, ContextOp::AudioEditor).is_err());

    let _ = slide_id;
}
