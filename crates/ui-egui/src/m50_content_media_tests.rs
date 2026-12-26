//! Milestone 50 step 5: Content and media quick-fix regression tests.

use std::sync::Arc;

use coursecraft_course::{Course, ObjectKind};
use coursecraft_playback::record::Recording;
use egui::{Rect, pos2};

use crate::audio_ai::AudioPhase;
use crate::media_library::{MediaKindFilter, kind_for};
use crate::test_harness::TestHarness;
use crate::{BottomTab, EditorRequest};

fn blank_harness() -> (TestHarness, String) {
    let json = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/hello-course/course.json"
    ))
    .expect("hello course");
    let course = Course::from_json(&json).expect("valid course");
    let mut h = TestHarness::new(course);
    let scene_id = h.editor.session.course.scenes[0].id.clone();
    let res = h
        .editor
        .run(
            "slide.add",
            serde_json::json!({ "scene": scene_id, "title": "Blank" }),
        )
        .expect("add blank slide");
    let slide_id = res["id"].as_str().expect("slide id").to_owned();
    h.editor.selection.slide = slide_id.clone();
    (h, slide_id)
}

fn minimal_wav_bytes(sample_rate: u32, num_samples: u32) -> Vec<u8> {
    let data_bytes = num_samples * 2;
    let file_size = 36 + data_bytes;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    out.resize(44 + data_bytes as usize, 0);
    out
}

#[test]
fn m50_s5_right_click_cue_opens_menu_without_silent_delete_and_confirms_wired_delete() {
    let (mut h, slide_id) = blank_harness();

    // 1. Slide cue wired to a trigger.
    let cue_res = h
        .editor
        .run(
            "slide.add_cue",
            serde_json::json!({ "slide": slide_id, "at_ms": 1000, "name": "IntroCue" }),
        )
        .expect("add slide cue");
    let slide_cue_id = cue_res["cue"]
        .as_str()
        .or_else(|| cue_res["id"].as_str())
        .expect("cue id")
        .to_owned();
    h.editor
        .run(
            "trigger.add",
            serde_json::json!({
                "slide": slide_id,
                "trigger": {
                    "when": { "event": "timeline_reaches", "ms": 1000, "cue": slide_cue_id },
                    "action": { "action": "jump_to_slide", "target": "next" }
                }
            }),
        )
        .expect("add slide cue trigger");

    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.idle_frame();
    h.idle_frame();

    let cue_rect = *h
        .editor
        .ui
        .timeline
        .slide_cue_rects
        .get(&slide_cue_id)
        .expect("slide cue rect");
    h.right_click_at(cue_rect.center());

    // Cue must NOT be silently deleted on right-click.
    assert!(
        h.editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .cue_points
            .iter()
            .any(|c| c.id == slide_cue_id),
        "right-clicking a slide cue must not silently delete it"
    );
    assert!(h.find_text("Jump to cue").is_some());
    assert!(h.find_text("Rename").is_some());
    // Jump to cue seeks the timeline playhead to the cue's timestamp.
    let jump_pos = h
        .find_text_last("Jump to cue")
        .expect("Jump to cue menu item");
    h.click_at(jump_pos);
    assert_eq!(h.editor.ui.timeline.playhead_ms, 1000);

    // Re-open the slide cue context menu and delete (wired -> confirmation dialog).
    h.right_click_at(cue_rect.center());
    let del_pos = h
        .find_text_last("Delete cue")
        .expect("Delete cue menu item");
    h.click_at(del_pos);
    assert!(
        h.editor.ui.timeline.pending_delete_cue.is_some(),
        "deleting a cue used by a trigger must ask for confirmation"
    );
    // Switching away from Timeline while the confirmation is open must NOT orphan the dialog.
    h.editor.ui.bottom_tab = BottomTab::Triggers;
    h.idle_frame();
    assert!(
        h.find_text_last("Delete cue?").is_some(),
        "confirmation dialog must stay visible even when Timeline tab is not active"
    );
    h.editor.ui.bottom_tab = BottomTab::Timeline;
    h.idle_frame();
    assert!(
        h.editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .cue_points
            .iter()
            .any(|c| c.id == slide_cue_id)
    );
    let confirm_pos = h
        .find_text_last("Delete cue")
        .expect("Delete confirm button");
    h.click_at(confirm_pos);
    assert!(h.editor.ui.timeline.pending_delete_cue.is_none());
    assert!(
        !h.editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .cue_points
            .iter()
            .any(|c| c.id == slide_cue_id),
        "confirming deletion should remove the slide cue"
    );

    // 1b. Unwired slide cue (0 triggers) deletes directly without opening confirmation.
    let unwired_res = h
        .editor
        .run(
            "slide.add_cue",
            serde_json::json!({ "slide": slide_id, "at_ms": 2000, "name": "UnwiredCue" }),
        )
        .expect("add unwired slide cue");
    let unwired_id = unwired_res["cue"]
        .as_str()
        .or_else(|| unwired_res["id"].as_str())
        .expect("unwired cue id")
        .to_owned();
    h.idle_frame();
    h.idle_frame();
    let unwired_rect = *h
        .editor
        .ui
        .timeline
        .slide_cue_rects
        .get(&unwired_id)
        .expect("unwired slide cue rect");
    h.right_click_at(unwired_rect.center());
    let del_unwired = h
        .find_text_last("Delete cue")
        .expect("Delete cue menu item");
    h.click_at(del_unwired);
    assert!(
        h.editor.ui.timeline.pending_delete_cue.is_none(),
        "deleting an unwired cue must not ask for confirmation"
    );
    assert!(
        !h.editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .cue_points
            .iter()
            .any(|c| c.id == unwired_id),
        "unwired cue should be deleted directly"
    );

    // 2. Video cue wired to a trigger.
    let vid_res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "kind": { "type": "video", "src": "media/clip.mp4", "autoplay": false },
                "frame": { "x": 100.0, "y": 100.0, "w": 320.0, "h": 180.0 }
            }),
        )
        .expect("add video");
    let vid_id = vid_res["id"].as_str().expect("vid id").to_owned();
    let vcue_res = h
        .editor
        .run(
            "video.add_cue",
            serde_json::json!({
                "slide": slide_id,
                "object": vid_id,
                "at_ms": 1500.0,
                "name": "VideoPoint"
            }),
        )
        .expect("add video cue");
    let vcue_id = vcue_res["cue"].as_str().expect("video cue id").to_owned();
    h.editor
        .run(
            "trigger.add",
            serde_json::json!({
                "slide": slide_id,
                "trigger": {
                    "when": { "event": "cue_reached", "object": vid_id, "cue": vcue_id },
                    "action": { "action": "pause_media", "object": vid_id }
                }
            }),
        )
        .expect("add video cue trigger");

    h.idle_frame();
    h.idle_frame();

    let vcue_rect = *h
        .editor
        .ui
        .timeline
        .cue_marker_rects
        .get(&(vid_id.clone(), vcue_id.clone()))
        .expect("video cue marker rect");
    assert_eq!(
        h.editor
            .session
            .course
            .slide(&slide_id)
            .expect("slide")
            .triggers
            .len(),
        1,
        "video cue trigger must exist before right-click"
    );
    h.right_click_at(vcue_rect.center());

    let slide = h.editor.session.course.slide(&slide_id).expect("slide");
    let (vid_obj, _) = slide.object(&vid_id).expect("video object");
    let ObjectKind::Video { cues, .. } = &vid_obj.kind else {
        panic!("expected video");
    };
    assert!(
        cues.iter().any(|c| c.id == vcue_id),
        "right-clicking a video cue must not silently delete it"
    );
    assert!(h.find_text("Jump to cue").is_some());
    assert!(
        h.find_text("Duplicate").is_none(),
        "right-clicking a video cue must open the cue menu, not the object row menu"
    );
    let del_pos = h
        .find_text_last("Delete cue")
        .expect("Delete cue menu item");
    h.click_at(del_pos);
    let slide_after = h.editor.session.course.slide(&slide_id).expect("slide");
    let (vid_after, _) = slide_after.object(&vid_id).expect("video object");
    let ObjectKind::Video {
        cues: cues_after, ..
    } = &vid_after.kind
    else {
        panic!("expected video");
    };
    let triggers_dbg = slide_after.triggers.clone();
    assert!(
        cues_after.iter().any(|c| c.id == vcue_id),
        "video cue should not be deleted without confirmation (vid={vid_id}, cue={vcue_id}, triggers={triggers_dbg:?})"
    );
    assert!(
        h.editor.ui.timeline.pending_delete_cue.is_some(),
        "pending_delete_cue should be Some after clicking Delete cue at {del_pos:?}"
    );
    let confirm_pos = h
        .find_text_last("Delete cue")
        .expect("Delete confirm button");
    h.click_at(confirm_pos);
    assert!(h.editor.ui.timeline.pending_delete_cue.is_none());

    let slide = h.editor.session.course.slide(&slide_id).expect("slide");
    let (vid_obj, _) = slide.object(&vid_id).expect("video object");
    let ObjectKind::Video { cues, .. } = &vid_obj.kind else {
        panic!("expected video");
    };
    assert!(!cues.iter().any(|c| c.id == vcue_id));
}

#[test]
fn m50_s5_rerecord_stops_playback_and_use_take_reuses_wav() {
    let (mut h, slide_id) = blank_harness();
    let custom_wav = minimal_wav_bytes(8000, 8000);

    h.editor.ui.record_narration.open = true;
    h.editor.ui.record_narration.take = Some(Recording {
        sample_rate: 8000,
        channels: 1,
        samples: vec![0; 100],
        truncated: false,
    });
    h.editor.ui.record_narration.wav = Some(custom_wav.clone());
    let backend = coursecraft_playback::NullBackend::new();
    h.editor.ui.record_narration.player = Some(Box::new(backend.clone()));
    h.idle_frame();

    // Start preview playback so the backend is actively playing before Re-record.
    let play_pos = h.find_text("Play").expect("Play button");
    h.click_at(play_pos);
    assert!(h.editor.ui.record_narration.playing);
    assert!(
        backend.is_playing("record-narration-preview"),
        "preview backend should be playing before Re-record"
    );

    let rerecord_pos = h.find_text("Re-record").expect("Re-record button");
    h.click_at(rerecord_pos);
    assert!(!h.editor.ui.record_narration.playing);
    assert!(
        !backend.is_playing("record-narration-preview"),
        "Re-record must stop active preview playback on the backend"
    );
    assert!(
        backend.recorded_calls().iter().any(|c| c == "stop_all"),
        "Re-record must invoke stop_all() on the playback backend"
    );
    assert!(h.editor.ui.record_narration.take.is_none());
    assert!(h.editor.ui.record_narration.wav.is_none());

    // Now test Use recording reuses pre-encoded `state.wav` without re-encoding `take`.
    h.editor.ui.record_narration.take = Some(Recording {
        sample_rate: 8000,
        channels: 1,
        samples: vec![0; 100],
        truncated: false,
    });
    h.editor.ui.record_narration.wav = Some(custom_wav.clone());
    h.idle_frame();

    let use_pos = h.find_text("Use recording").expect("Use recording button");
    h.click_at(use_pos);

    let slide = h.editor.session.course.slide(&slide_id).expect("slide");
    let audio_src = slide
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            ObjectKind::Audio { src, .. } => Some(src.clone()),
            _ => None,
        })
        .expect("inserted narration audio");
    let stored = h.editor.media_get(&audio_src).expect("stored wav");
    assert_eq!(
        stored.as_ref(),
        custom_wav.as_slice(),
        "use_take must reuse the already-encoded state.wav"
    );
}

#[test]
fn m50_s5_reset_to_style_clears_inline_run_overrides() {
    let (mut h, slide_id) = blank_harness();
    let text_res = h
        .editor
        .run(
            "object.add",
            serde_json::json!({
                "slide": slide_id,
                "kind": { "type": "text", "text": "Hello link" },
                "frame": { "x": 40.0, "y": 40.0, "w": 300.0, "h": 60.0 }
            }),
        )
        .expect("add text");
    let oid = text_res["id"].as_str().expect("oid").to_owned();
    let style_res = h
        .editor
        .run(
            "text_style.create",
            serde_json::json!({
                "name": "Body",
                "from_object": { "slide": slide_id, "object": oid }
            }),
        )
        .expect("create text style");
    let style_id = style_res["id"].as_str().expect("style id").to_owned();
    h.editor
        .run(
            "text_style.apply",
            serde_json::json!({ "id": style_id, "slide": slide_id, "objects": [oid] }),
        )
        .expect("apply text style");

    // Add inline overrides (bold, color, size) AND a link on a run.
    h.editor
        .run(
            "text.set",
            serde_json::json!({
                "slide": slide_id,
                "object": oid,
                "text": "Hello link",
                "runs": [
                    { "text": "Hello ", "bold": true, "size": 32.0, "color": "#FF0000" },
                    { "text": "link" }
                ]
            }),
        )
        .expect("set inline overrides");
    h.editor
        .run(
            "text.set_link",
            serde_json::json!({
                "slide": slide_id,
                "object": oid,
                "start": 6,
                "end": 10,
                "link": { "type": "url", "url": "https://example.com" }
            }),
        )
        .expect("set link");

    h.editor.selection.set_many([oid.clone()]);
    h.idle_frame();
    if h.find_text("Text style").is_none() {
        h.scroll_over(pos2(h.screen_rect.max.x - 100.0, 300.0), -400.0);
        h.idle_frame();
    }
    let style_label_pos = h
        .scroll_right_panel_to("Text style")
        .expect("Text style row");
    let dots = h
        .find_icon_last(coursecraft_render::Icon::DotsThree)
        .filter(|p| (p.y - style_label_pos.y).abs() < 24.0)
        .or_else(|| h.find_icon(coursecraft_render::Icon::DotsThree))
        .expect("Text style options button");
    h.click_at(dots);
    h.idle_frame();
    let reset_pos = h
        .find_text("Reset to style")
        .expect("Reset to style menu item");
    h.click_at(reset_pos);

    let slide = h.editor.session.course.slide(&slide_id).expect("slide");
    let (obj, _) = slide.object(&oid).expect("text object");
    let ObjectKind::Text { runs, .. } = &obj.kind else {
        panic!("expected text object");
    };
    assert!(
        runs.iter()
            .all(|r| r.bold.is_none() && r.size.is_none() && r.color.is_none()),
        "Reset to style must clear inline run overrides: {runs:?}"
    );
    assert!(
        runs.iter().any(|r| r.link.is_some()),
        "Reset to style must preserve links: {runs:?}"
    );
}

#[test]
fn m50_s5_ai_dialogs_captions_hint_regenerate_button_and_var_scan() {
    let (mut h, _) = blank_harness();

    // 1. Captions dialog hint does not mention ElevenLabs.
    h.editor.ui.ai.source = coursecraft_ai::AiSource::ClaudeCode;
    h.editor.ui.captions.open = true;
    h.idle_frame();
    assert!(
        h.find_text_containing("Captions need an API endpoint")
            .is_some(),
        "expected accurate API endpoint hint in Captions dialog"
    );
    assert!(
        h.find_text_containing("ElevenLabs").is_none(),
        "Captions dialog must not mention ElevenLabs"
    );
    h.editor.ui.captions.open = false;

    // 2. Speech dialog in Ready phase shows Regenerate and dispatches a speech request.
    h.editor.ui.ai.source = coursecraft_ai::AiSource::Endpoint;
    h.editor.ui.ai.config = coursecraft_ai::AiConfig {
        base_url: "https://api.example.com/v1".to_owned(),
        api_key: "sk-test".to_owned(),
        text_to_speech_model: "tts-1".to_owned(),
        ..coursecraft_ai::AiConfig::default()
    };
    h.editor.ui.speech.open = true;
    h.editor.ui.speech.phase = AudioPhase::Ready;
    h.editor.ui.speech.text = "Updated narration script".to_owned();
    h.editor.ui.speech.mp3 = Some(vec![1, 2, 3, 4]);
    h.idle_frame();

    let regen_pos = h.find_text("Regenerate").expect("Regenerate button");
    let requests = h.click_at_requests(regen_pos);
    assert!(
        requests
            .iter()
            .any(|r| matches!(r, EditorRequest::AiSpeech { .. })),
        "clicking Regenerate must dispatch a speech AI request"
    );

    // 3. Shared variable scanner ignores percentages and escaped double-percents.
    assert!(!crate::audio_ai::has_variable_reference("50%/50%"));
    assert!(!crate::audio_ai::has_variable_reference("%%score%%"));
    assert!(crate::audio_ai::has_variable_reference("Hi %name%"));
}

#[test]
fn m50_s5_media_library_aspect_ratio_ttc_otc_fonts_and_media_fit() {
    // 1. Font collection extensions.
    assert_eq!(kind_for("font.ttc"), MediaKindFilter::Fonts);
    assert_eq!(kind_for("font.otc"), MediaKindFilter::Fonts);

    // 2. Wide image thumbnail in Media Library keeps its 2:1 aspect ratio instead of stretching 40x40.
    let (mut h, slide_id) = blank_harness();
    let wide_svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100"><rect width="200" height="100" fill="#ff0000"/></svg>"##;
    h.editor.media.push(
        "media/wide_banner.svg".to_owned(),
        Arc::from(wide_svg.as_slice()),
    );
    h.editor.ui.show_media_library = true;
    h.idle_frame();
    let shapes = h.frame_shapes(Vec::new());
    let mut image_rects: Vec<Rect> = Vec::new();
    fn collect_image_meshes(shape: &egui::epaint::Shape, out: &mut Vec<Rect>) {
        match shape {
            egui::epaint::Shape::Mesh(mesh) if mesh.texture_id != egui::TextureId::Managed(0) => {
                out.push(mesh.calc_bounds());
            }
            egui::epaint::Shape::Vec(v) => {
                for s in v {
                    collect_image_meshes(s, out);
                }
            }
            _ => {}
        }
    }
    for clipped in &shapes {
        collect_image_meshes(&clipped.shape, &mut image_rects);
    }
    assert!(
        image_rects
            .iter()
            .any(|r| { (r.width() - 40.0).abs() < 1.0 && (r.height() - 20.0).abs() < 1.0 }),
        "expected wide_banner.svg thumbnail to paint at ~40x20 (2:1), got rects: {image_rects:?}"
    );

    // 3. Inserting long audio from Media Library lengthens base slide in one undo step.
    let orig_duration = h
        .editor
        .session
        .course
        .slide(&slide_id)
        .expect("slide")
        .duration_ms;
    let long_wav = minimal_wav_bytes(8000, 8000 * 10); // 10 seconds > 5s default
    let src = "media/long_narration.wav".to_owned();
    h.editor.media.push(src.clone(), Arc::from(long_wav));
    h.editor.ui.show_media_library = true;
    h.editor.ui.media_library.selected = Some(src);
    h.idle_frame();

    let undo_before = h.editor.session.undo_names().len();
    let insert_pos = h
        .find_text("Insert on slide")
        .expect("Insert on slide button");
    h.click_at(insert_pos);

    let new_duration = h
        .editor
        .session
        .course
        .slide(&slide_id)
        .expect("slide")
        .duration_ms;
    assert!(
        new_duration >= 10_000 && new_duration > orig_duration,
        "expected slide duration to lengthen from {orig_duration} to >= 10000, got {new_duration}"
    );
    assert_eq!(
        h.editor.session.undo_names().len(),
        undo_before + 1,
        "object insert and slide duration fit must be a single undo step"
    );
}
