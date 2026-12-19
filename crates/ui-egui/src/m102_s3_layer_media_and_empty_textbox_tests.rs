//! M102 s3: placing longer audio/video on a slide layer lengthens that
//! layer (not the base slide) in one undo step, and a newly placed text box
//! left blank is discarded with no undo step.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::test_harness::TestHarness;
use crate::{PlacementTool, canvas_fit_rect, canvas_rect};
use coursecraft_course::{Course, ObjectKind};
use coursecraft_playback::MediaKind;
use coursecraft_render::SlideTransform;
use egui::{Key, Modifiers, Pos2, pos2, vec2};
use std::sync::Arc;

fn course_with_layer() -> Course {
    serde_json::from_value(serde_json::json!({
        "schema_version": 1,
        "id": "m102-s3-test",
        "title": "M102 S3 Test",
        "slide_size": { "w": 1280, "h": 720 },
        "theme": {
            "accent": "#1166CC",
            "text": "#222222",
            "background": "#FFFFFF",
            "font": "Inter"
        },
        "scenes": [{
            "id": "sc1",
            "title": "Main",
            "slides": [{
                "id": "s1",
                "title": "Slide 1",
                "duration_ms": 5000,
                "objects": [],
                "layers": [{
                    "id": "l1",
                    "name": "Layer 1",
                    "duration_ms": 5000,
                    "objects": []
                }]
            }]
        }]
    }))
    .expect("valid course")
}

/// 16-bit mono PCM WAV, 8 kHz, `ms` long.
fn wav_bytes(ms: u32) -> Vec<u8> {
    let rate: u32 = 8000;
    let samples = rate * ms / 1000;
    let data_len = samples * 2;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    b.resize(b.len() + data_len as usize, 0);
    b
}

fn harness() -> TestHarness {
    let mut h = TestHarness::new(course_with_layer());
    h.editor.selection.slide = "s1".to_owned();
    h.idle_frame();
    h
}

fn slide_duration(h: &TestHarness) -> u32 {
    h.editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .duration_ms
}

fn layer_duration(h: &TestHarness) -> u32 {
    h.editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .layers
        .iter()
        .find(|l| l.id == "l1")
        .expect("layer l1")
        .duration_ms
}

fn layer_has_audio(h: &TestHarness, src: &str) -> bool {
    h.editor
        .session
        .course
        .slide("s1")
        .expect("slide")
        .layers
        .iter()
        .find(|l| l.id == "l1")
        .expect("layer l1")
        .objects
        .iter()
        .any(|o| matches!(&o.kind, ObjectKind::Audio { src: s, .. } if s == src))
}

fn slide_transform(h: &TestHarness) -> SlideTransform {
    SlideTransform::fit(
        canvas_fit_rect(canvas_rect(h.central_panel_rect())),
        h.editor.session.course.slide_size,
    )
    .expect("slide transform")
}

fn screen_pos(h: &TestHarness, slide_pt: Pos2) -> Pos2 {
    slide_transform(h).to_screen_pos(slide_pt)
}

/// Place a text box by clicking, returning its object id. The new box must
/// start empty.
fn place_text_by_click(h: &mut TestHarness) -> String {
    h.editor.ui.placement_tool = Some(PlacementTool::TextBox);
    h.idle_frame();
    h.click_at(screen_pos(h, pos2(300.0, 220.0)));
    h.idle_frame();
    let edit = h
        .editor
        .ui
        .inline_edit
        .as_ref()
        .expect("clicking TextBox must enter inline edit")
        .clone();
    assert_eq!(edit.buffer, "", "a new text box starts empty");
    edit.object
}

fn click_away(h: &mut TestHarness) {
    h.click_at(screen_pos(h, pos2(950.0, 620.0)));
    h.idle_frame();
    h.idle_frame();
}

fn text_object(h: &TestHarness, id: &str) -> Option<String> {
    let slide = h.editor.session.course.slide("s1")?;
    let (object, _) = slide.object(id)?;
    match &object.kind {
        ObjectKind::Text { text, .. } => Some(text.clone()),
        _ => None,
    }
}

fn assert_discarded(h: &TestHarness, id: &str, undo_before: usize) {
    assert!(
        text_object(h, id).is_none(),
        "blank new text box {id} must be discarded"
    );
    assert_eq!(h.editor.selection.object, None);
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before,
        "discarding a blank text box leaves no undo step"
    );
}

#[test]
fn m102_s3_audio_placed_on_layer_extends_layer_duration_in_one_undo() {
    let mut h = harness();
    h.editor.selection.layer = Some("l1".to_owned());
    h.idle_frame();
    let undo_before = h.editor.session.undo_len();

    let src = h
        .editor
        .import_audio("long-talk.wav", &wav_bytes(8000))
        .expect("audio imports");
    h.idle_frame();

    assert!(
        layer_has_audio(&h, &src),
        "the sound lands on the selected layer"
    );
    assert!(
        layer_duration(&h) >= 8000,
        "layer lengthens to fit the 8 s sound, got {}",
        layer_duration(&h)
    );
    assert_eq!(
        slide_duration(&h),
        5000,
        "the base slide keeps its own duration"
    );
    assert_eq!(
        h.editor.session.undo_len(),
        undo_before + 1,
        "placing the sound and lengthening the layer is one undo step"
    );

    h.editor.run("edit.undo", serde_json::json!({}));
    assert!(
        !layer_has_audio(&h, &src),
        "one undo removes the sound from the layer"
    );
    assert_eq!(layer_duration(&h), 5000, "and restores the layer duration");
    assert_eq!(slide_duration(&h), 5000);
}

#[test]
fn m102_s3_media_library_and_question_media_extend_layer_not_base_slide() {
    let mut h = harness();
    h.editor
        .media
        .push("clip.wav".to_owned(), Arc::from(wav_bytes(8000)));

    // The fit step for a layer names `layer.update`, never the base slide.
    let (step, needed) = h
        .editor
        .media_fit_step("s1", Some("l1"), MediaKind::Audio, "clip.wav")
        .expect("an 8 s clip does not fit a 5 s layer");
    assert_eq!(step.0, "layer.update");
    assert_eq!(step.1["slide"], "s1");
    assert_eq!(step.1["layer"], "l1");
    assert!(needed >= 8000, "needed duration covers the clip: {needed}");

    // Placing question-form media on the layer extends the layer only.
    let undo_before = h.editor.session.undo_len();
    assert!(crate::question_media::place(
        &mut h.editor,
        "s1",
        Some("l1"),
        crate::question_media::FormMediaKind::Audio,
        "clip.wav",
    ));
    assert!(layer_has_audio(&h, "clip.wav"));
    assert!(
        layer_duration(&h) >= 8000,
        "question media lengthens the layer, got {}",
        layer_duration(&h)
    );
    assert_eq!(slide_duration(&h), 5000, "base slide duration is unchanged");
    assert_eq!(h.editor.session.undo_len(), undo_before + 1);

    // Once the layer is long enough, no further fit step is emitted.
    assert!(
        h.editor
            .media_fit_step("s1", Some("l1"), MediaKind::Audio, "clip.wav")
            .is_none(),
        "a layer that already fits the clip needs no lengthening"
    );
}

#[test]
fn m102_s3_blank_new_text_box_click_and_drag_auto_discard_with_no_undo_step() {
    let mut h = harness();

    // Click point text, left empty, clicked away.
    let undo_before = h.editor.session.undo_len();
    let id = place_text_by_click(&mut h);
    click_away(&mut h);
    assert_discarded(&h, &id, undo_before);

    // Click point text, only whitespace typed, clicked away.
    let undo_before = h.editor.session.undo_len();
    let id = place_text_by_click(&mut h);
    h.type_text("   ");
    h.idle_frame();
    click_away(&mut h);
    assert_discarded(&h, &id, undo_before);

    // Click point text, left empty, Escape.
    let undo_before = h.editor.session.undo_len();
    let id = place_text_by_click(&mut h);
    h.press(Key::Escape, Modifiers::NONE);
    h.idle_frame();
    h.idle_frame();
    assert_discarded(&h, &id, undo_before);

    // Drag area text, left empty, clicked away.
    let undo_before = h.editor.session.undo_len();
    h.editor.ui.snap_to_guides = false;
    h.editor.ui.placement_tool = Some(PlacementTool::TextBox);
    h.idle_frame();
    let scale = slide_transform(&h).scale();
    let start = screen_pos(&h, pos2(120.0, 120.0));
    h.drag_by(start, vec2(260.0 * scale, 80.0 * scale), 4, Modifiers::NONE);
    h.idle_frame();
    let edit = h
        .editor
        .ui
        .inline_edit
        .as_ref()
        .expect("dragging TextBox enters inline edit")
        .clone();
    assert_eq!(edit.buffer, "", "a dragged new text box starts empty");
    click_away(&mut h);
    assert_discarded(&h, &edit.object, undo_before);
}

#[test]
fn m102_s3_typed_new_text_box_commits_normally_and_survives_click_away() {
    let mut h = harness();
    let undo_before = h.editor.session.undo_len();
    let id = place_text_by_click(&mut h);
    h.type_text("Welcome");
    h.press(Key::Enter, Modifiers::COMMAND);
    h.idle_frame();
    h.idle_frame();

    assert_eq!(
        text_object(&h, &id).as_deref(),
        Some("Welcome"),
        "typed text is kept on the slide"
    );
    assert!(
        h.editor.session.undo_len() > undo_before,
        "a kept text box is a normal undoable placement"
    );
}
