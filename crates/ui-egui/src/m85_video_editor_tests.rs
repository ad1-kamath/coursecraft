//! Step s4 tests for the Video Editor modal window and Video Tools wiring.

use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use coursecraft_course::ObjectKind;
use coursecraft_course::{CropRect, MediaEdit};
use coursecraft_engine::Session;
use coursecraft_render::ThemeMode;
#[cfg(not(target_arch = "wasm32"))]
use egui::{Key, Modifiers};

use crate::ribbon::contextual;
use crate::ribbon::spec::ContextOp;
use crate::test_harness::TestHarness;
#[cfg(not(target_arch = "wasm32"))]
use crate::video_editor::close_video_editor;
use crate::video_editor::{
    AspectPreset, MIN_CROP_SIZE, VideoEditorState, constrain_crop, crop_from_drag,
    effective_duration_ms, pick_strip_tick_ms,
};

fn harness_with_video_size(
    src: &str,
    bytes: Option<Vec<u8>>,
    file_ops: bool,
    viewport: (f32, f32),
) -> (TestHarness, String, String) {
    let course = Session::blank("Video Editor Test").course;
    let mut h = TestHarness::new_with_config(course, viewport, ThemeMode::Dark, 1.0, file_ops);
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
                "kind": { "type": "video", "src": src },
                "frame": { "x": 40.0, "y": 40.0, "w": 320.0, "h": 180.0 }
            }),
        )
        .expect("add video object");
    let obj_id = added["id"].as_str().expect("object id").to_owned();
    h.editor.selection.set_many([obj_id.as_str()]);
    (h, slide_id, obj_id)
}

#[cfg(not(target_arch = "wasm32"))]
fn harness_with_video(
    src: &str,
    bytes: Option<Vec<u8>>,
    file_ops: bool,
) -> (TestHarness, String, String) {
    harness_with_video_size(src, bytes, file_ops, (1280.0, 800.0))
}

#[cfg(not(target_arch = "wasm32"))]
struct TempFileGuard(std::path::PathBuf);

#[cfg(not(target_arch = "wasm32"))]
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn build_synthetic_mp4_bytes(width: u32, height: u32, fps: u32, secs: u32) -> Vec<u8> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use coursecraft_video::mp4::{AudioSettings, Mp4Settings, Mp4Writer};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let path =
        std::env::temp_dir().join(format!("coursecraft-m85-s4-test-{pid}-{nanos}-{seq}.mp4"));
    let _guard = TempFileGuard(path.clone());

    let settings = Mp4Settings {
        width,
        height,
        fps,
        audio: Some(AudioSettings {
            sample_rate: 48_000,
            channels: 1,
        }),
        video_bitrate_bps: 1_500_000,
    };
    let mut writer = Mp4Writer::create(&path, settings).expect("create Mp4Writer");
    let total_frames = fps * secs;
    let samples_per_frame = 48_000 / fps as usize;
    for i in 0..total_frames {
        let pts_ms = u64::from(i) * 1000 / u64::from(fps);
        let audio: Vec<i16> = (0..samples_per_frame)
            .map(|k| {
                let idx = i as usize * samples_per_frame + k;
                let t = idx as f64 / 48_000.0;
                ((std::f64::consts::TAU * 880.0 * t).sin() * 10_000.0) as i16
            })
            .collect();
        writer.write_audio(&audio, pts_ms).expect("write audio");

        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let r = if x < width / 2 { 220 } else { 30 };
                let g = if y < height / 2 { 200 } else { 40 };
                let b = ((i * 7) % 255) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        writer.write_frame(&rgba, pts_ms).expect("write frame");
    }
    writer.finish().expect("finish mp4");
    std::fs::read(&path).expect("read synthetic mp4")
}

#[test]
fn m85_s4_crop_and_aspect_ratio_math() {
    // 1. Free crop clamps to 0..=1 and enforces minimum size 0.05.
    let clamped = constrain_crop(
        CropRect {
            x: -0.2,
            y: 0.98,
            w: 0.01,
            h: 0.4,
        },
        1280,
        720,
        AspectPreset::Free,
    );
    assert!((clamped.x - 0.0).abs() < 1e-5);
    assert!((clamped.w - MIN_CROP_SIZE).abs() < 1e-5);
    assert!((clamped.h - 0.4).abs() < 1e-5);
    assert!((clamped.y - 0.6).abs() < 1e-5);
    assert!(clamped.is_valid());

    // Non-finite input sanitizes cleanly.
    let nan_safe = constrain_crop(
        CropRect {
            x: f32::NAN,
            y: f32::INFINITY,
            w: f32::NEG_INFINITY,
            h: 0.5,
        },
        1280,
        720,
        AspectPreset::Free,
    );
    assert!(nan_safe.is_valid());

    // 2. Aspect ratios in pixel space on 1280x720.
    let r16_9 = constrain_crop(CropRect::FULL, 1280, 720, AspectPreset::Widescreen16x9);
    assert!((r16_9.w - 1.0).abs() < 1e-5);
    assert!((r16_9.h - 1.0).abs() < 1e-5);

    let r4_3 = constrain_crop(CropRect::FULL, 1280, 720, AspectPreset::Standard4x3);
    let px_ratio_4_3 = (r4_3.w * 1280.0) / (r4_3.h * 720.0);
    assert!((px_ratio_4_3 - 4.0 / 3.0).abs() < 1e-4);

    let r1_1 = constrain_crop(CropRect::FULL, 1280, 720, AspectPreset::Square1x1);
    let px_ratio_1_1 = (r1_1.w * 1280.0) / (r1_1.h * 720.0);
    assert!((px_ratio_1_1 - 1.0).abs() < 1e-4);

    // 3. Aspect ratios on 640x480.
    let r16_9_sd = constrain_crop(CropRect::FULL, 640, 480, AspectPreset::Widescreen16x9);
    let px_ratio_sd = (r16_9_sd.w * 640.0) / (r16_9_sd.h * 480.0);
    assert!((px_ratio_sd - 16.0 / 9.0).abs() < 1e-4);
    assert!((r16_9_sd.w - 1.0).abs() < 1e-4);
    assert!((r16_9_sd.h - 0.75).abs() < 1e-4);

    let r1_1_sd = constrain_crop(CropRect::FULL, 640, 480, AspectPreset::Square1x1);
    let px_ratio_1_1_sd = (r1_1_sd.w * 640.0) / (r1_1_sd.h * 480.0);
    assert!((px_ratio_1_1_sd - 1.0).abs() < 1e-4);

    // 4. Tiny drag enforces min size >= 0.05 while keeping target aspect.
    let tiny = crop_from_drag(
        (0.5, 0.5),
        (0.505, 0.505),
        1280,
        720,
        AspectPreset::Standard4x3,
    );
    assert!(tiny.w >= MIN_CROP_SIZE - 1e-5);
    assert!(tiny.h >= MIN_CROP_SIZE - 1e-5);
    let tiny_ratio = (tiny.w * 1280.0) / (tiny.h * 720.0);
    assert!((tiny_ratio - 4.0 / 3.0).abs() < 1e-4);

    // 5. Reverse drag anchors at start_uv and stays in 0..=1.
    let rev = crop_from_drag((0.8, 0.8), (0.2, 0.2), 640, 480, AspectPreset::Square1x1);
    assert!(rev.is_valid());
    assert!((rev.x + rev.w - 0.8).abs() < 1e-4);
    assert!((rev.y + rev.h - 0.8).abs() < 1e-4);
}

fn sample_video_state() -> VideoEditorState {
    let mut st = VideoEditorState::default();
    st.open = true;
    st.video_size = (1280, 720);
    st.original_duration_ms = 5_000;
    st.has_audio = true;
    st
}

fn verify_undo_redo_cycle(st: &mut VideoEditorState) {
    assert!(st.undo_edit());
    assert!(st.undo_edit());
    assert!(st.undo_edit());
    assert!(st.undo_edit());
    assert!(st.crop.is_none());
    assert_eq!(st.edits.len(), 2);
    assert_eq!(st.redo_edits.len(), 4);
    assert_eq!(st.duration_ms(), 3_000);

    assert!(st.undo_edit());
    assert_eq!(st.duration_ms(), 4_000);

    assert!(st.redo_edit());
    assert_eq!(st.duration_ms(), 3_000);
    assert!(st.redo_edit());
    assert!(st.crop.is_some());
}

#[test]
fn m85_s4_range_math_and_op_list_undo_redo() {
    let ops = [
        MediaEdit::KeepRange {
            start_ms: 500,
            end_ms: 4_500,
        },
        MediaEdit::CutRange {
            start_ms: 1_000,
            end_ms: 2_000,
        },
        MediaEdit::Crop {
            rect: CropRect {
                x: 0.1,
                y: 0.1,
                w: 0.8,
                h: 0.8,
            },
        },
        MediaEdit::Volume {
            start_ms: None,
            end_ms: None,
            gain: 0.5,
        },
        MediaEdit::FadeIn {
            start_ms: 0,
            end_ms: 500,
        },
        MediaEdit::FadeOut {
            start_ms: 2_500,
            end_ms: 3_000,
        },
    ];
    assert_eq!(effective_duration_ms(5_000, &ops), 3_000);

    let mut st = sample_video_state();

    st.selection = Some((500, 4_500));
    st.trim_to_selection().expect("trim to selection");
    assert_eq!(st.duration_ms(), 4_000);

    st.selection = Some((1_000, 2_000));
    st.delete_selection().expect("delete selection");
    assert_eq!(st.duration_ms(), 3_000);

    st.set_aspect(AspectPreset::Square1x1);
    st.set_crop(CropRect::FULL);
    let crop = st.crop.expect("active crop");
    assert!(((crop.w * 1280.0) / (crop.h * 720.0) - 1.0).abs() < 1e-4);
    assert_eq!(st.edits.len(), 3);

    st.selection = None;
    st.volume_percent = 50.0;
    st.apply_volume().expect("apply volume");
    st.fade_in().expect("fade in");
    st.fade_out().expect("fade out");
    assert_eq!(st.edits.len(), 6);

    verify_undo_redo_cycle(&mut st);

    st.reset_crop();
    assert!(st.crop.is_none());
    assert!(!st.edits.iter().any(|e| matches!(e, MediaEdit::Crop { .. })));

    // Video without audio rejects audio edits.
    st.has_audio = false;
    assert!(st.apply_volume().is_err());
    assert!(st.fade_in().is_err());
    assert!(st.fade_out().is_err());
}

#[test]
fn m85_s4_web_mode_disables_video_editor_with_reason() {
    let (mut h, _, _) = harness_with_video_size(
        "media/clip.mp4",
        Some(vec![1, 2, 3]),
        false,
        (1280.0, 1600.0),
    );

    assert_eq!(
        contextual::available(&h.editor, ContextOp::VideoEditor),
        Err("Video editing needs the desktop app")
    );

    contextual::run(&mut h.editor, ContextOp::VideoEditor, &mut Vec::new());
    assert!(
        !h.editor.ui.video_editor.open,
        "Video Editor must not open in web mode"
    );

    // Inspector "Edit video…" button is disabled with the exact reason tooltip.
    h.editor.ui.properties_tab = crate::PropertiesTab::Object;
    h.editor.ui.ribbon.visible = true;
    h.editor.ui.ribbon.tab = "video_options";
    h.ctx.all_styles_mut(|s| s.interaction.tooltip_delay = 0.0);
    h.idle_frame();
    h.idle_frame();
    let ribbon = h.editor.ui.ribbon.rect;
    let ribbon_pos = h
        .find_text_in("Video\nEditor", ribbon)
        .or_else(|| h.find_text_in("Video Editor", ribbon))
        .expect("Video Editor button on Video Tools ribbon");
    let ribbon_tip = h.probe_tooltip(ribbon_pos);
    assert!(
        ribbon_tip
            .as_deref()
            .is_some_and(|t| t.contains("Video editing needs the desktop app")),
        "disabled Video Editor ribbon button must show 'Video editing needs the desktop app' tooltip, got {ribbon_tip:?}"
    );

    let edit_pos = h
        .scroll_right_panel_to("Edit video…")
        .expect("Edit video… button in inspector");
    let edit_tip = h.probe_tooltip(edit_pos);
    assert!(
        edit_tip
            .as_deref()
            .is_some_and(|t| t.contains("Video editing needs the desktop app")),
        "disabled Edit video… button must show 'Video editing needs the desktop app' tooltip, got {edit_tip:?}"
    );
    h.click_at(edit_pos);
    h.idle_frame();
    assert!(!h.editor.ui.video_editor.open);
}

#[cfg(not(target_arch = "wasm32"))]
fn wait_for_video_save(h: &mut TestHarness) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        if !h.editor.ui.video_editor.open && h.editor.ui.video_editor.save_job.is_none() {
            return true;
        }
        if let Some(res) = crate::video_editor::poll_video_save(&mut h.editor) {
            return res;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "background video save timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn video_src(h: &TestHarness, slide_id: &str, obj_id: &str) -> String {
    let slide = h.editor.session.course.slide(slide_id).expect("slide");
    let (obj, _) = slide.object(obj_id).expect("obj");
    match &obj.kind {
        ObjectKind::Video { src, .. } => src.clone(),
        other => panic!("expected video object, got {other:?}"),
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m85_s4_tiny_generated_video_end_to_end_save_and_undo() {
    let mp4_bytes = build_synthetic_mp4_bytes(160, 120, 25, 2);
    let (mut h, slide_id, obj_id) =
        harness_with_video("media/clip.mp4", Some(mp4_bytes.clone()), true);
    let rev_before = h.editor.session.revision;

    h.editor.open_video_editor(&slide_id, &obj_id);
    assert!(h.editor.ui.video_editor.open);
    assert_eq!(h.editor.ui.video_editor.video_size, (160, 120));
    assert!(h.editor.ui.video_editor.original_duration_ms >= 1500);
    assert!(h.editor.ui.video_editor.has_audio);
    assert!(h.editor.ui.video_editor.has_preview_decoder());
    let temp_path = h
        .editor
        .ui
        .video_editor
        .temp_video_path()
        .expect("temp video path while editor is open");
    assert!(temp_path.exists(), "temp video file must exist while open");

    h.editor.ui.video_editor.selection = Some((200, 1_200));
    h.editor
        .ui
        .video_editor
        .trim_to_selection()
        .expect("keep range");
    h.editor.ui.video_editor.set_crop(CropRect {
        x: 0.0,
        y: 0.0,
        w: 0.5,
        h: 0.5,
    });
    h.idle_frame();
    for label in [
        "Video editor",
        "Trim to selection",
        "Reset crop",
        "Fade in",
        "Save",
    ] {
        assert!(h.find_text(label).is_some(), "missing {label:?} in dialog");
    }
    // The dialog covers the timeline header, so its buttons show no tooltip.
    let mut tooltip_findings = h.check_tooltips_and_disabled();
    tooltip_findings.retain(|f| !f.contains("\"Split at playhead\"") && !f.contains("\"Remove\""));
    assert!(
        tooltip_findings.is_empty(),
        "Video Editor dialog tooltip findings: {tooltip_findings:?}"
    );

    assert!(crate::video_editor::start_video_save(&mut h.editor));
    h.idle_frame();
    let finished = wait_for_video_save(&mut h);
    assert!(
        finished,
        "video save failed: {:?}",
        h.editor.ui.video_editor.error
    );
    assert!(!h.editor.ui.video_editor.open);
    assert!(!h.editor.ui.video_editor.has_preview_decoder());
    assert!(h.editor.ui.video_editor.temp_video_path().is_none());
    let cleanup_deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while temp_path.exists() && std::time::Instant::now() < cleanup_deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        !temp_path.exists(),
        "temp video file {temp_path:?} must be removed after closing Video Editor"
    );
    assert_eq!(
        h.editor.session.revision,
        rev_before + 1,
        "saving multiple video edits must be one engine command"
    );

    let new_src = video_src(&h, &slide_id, &obj_id);
    assert_ne!(new_src, "media/clip.mp4");
    assert!(
        h.editor.media_contains("media/clip.mp4"),
        "original asset must remain in editor.media for undo"
    );

    let saved_bytes = h.editor.media_get(&new_src).expect("saved video bytes");
    let out_path = std::env::temp_dir().join(format!(
        "coursecraft-m85-s4-verify-{}.mp4",
        std::process::id()
    ));
    let _guard = TempFileGuard(out_path.clone());
    std::fs::write(&out_path, saved_bytes).expect("write saved mp4");
    let file = coursecraft_video::VideoFile::open(&out_path).expect("open saved mp4");
    assert_eq!(file.width(), 80);
    assert_eq!(file.height(), 60);
    assert!(
        (700..=1300).contains(&file.duration_ms()),
        "expected ~1000 ms trimmed duration, got {} ms",
        file.duration_ms()
    );

    // One edit.undo restores the original src.
    h.editor
        .run("edit.undo", serde_json::json!({}))
        .expect("undo media.apply_edits");
    assert_eq!(video_src(&h, &slide_id, &obj_id), "media/clip.mp4");
    assert_eq!(
        h.editor.media_get("media/clip.mp4").map(AsRef::as_ref),
        Some(mp4_bytes.as_slice())
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m85_s4_corrupt_video_and_cancel_save() {
    // 1. Corrupt bytes leave course and media unchanged and show error.
    let (mut h_bad, slide_bad, obj_bad) =
        harness_with_video("media/bad.mp4", Some(b"not a real mp4".to_vec()), true);
    let course_before = h_bad.editor.session.course.clone();
    let rev_before = h_bad.editor.session.revision;

    h_bad.editor.open_video_editor(&slide_bad, &obj_bad);
    assert!(h_bad.editor.ui.video_editor.open);
    assert!(h_bad.editor.ui.video_editor.error.is_some());
    assert_eq!(h_bad.editor.ui.video_editor.original_duration_ms, 0);
    assert_eq!(h_bad.editor.session.course, course_before);
    assert_eq!(h_bad.editor.session.revision, rev_before);

    h_bad.idle_frame();
    assert!(h_bad.find_text("Video editor").is_some());
    h_bad.press(Key::Escape, Modifiers::NONE);
    h_bad.idle_frame();
    assert!(!h_bad.editor.ui.video_editor.open);

    // 2. Cancelling a save job keeps the dialog open with status "Cancelled" and course unchanged.
    let mp4_bytes = build_synthetic_mp4_bytes(160, 120, 25, 2);
    let (mut h, slide_id, obj_id) = harness_with_video("media/cancel.mp4", Some(mp4_bytes), true);
    let rev_orig = h.editor.session.revision;

    h.editor.open_video_editor(&slide_id, &obj_id);
    h.editor.ui.video_editor.set_crop(CropRect {
        x: 0.0,
        y: 0.0,
        w: 0.5,
        h: 0.5,
    });
    assert!(crate::video_editor::start_video_save(&mut h.editor));
    if let Some(job) = h.editor.ui.video_editor.save_job.as_ref() {
        job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let res = loop {
        if let Some(res) = crate::video_editor::poll_video_save(&mut h.editor) {
            break res;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "cancelled video save timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert!(!res);
    assert!(h.editor.ui.video_editor.open);
    assert!(h.editor.ui.video_editor.save_job.is_none());
    assert_eq!(h.editor.session.revision, rev_orig);
    assert_eq!(
        h.editor
            .ui
            .status_message
            .as_ref()
            .map(|(msg, _)| msg.as_str()),
        Some("Cancelled")
    );
    close_video_editor(&mut h.editor);
}

fn count_ruler_ticks(dur_ms: u64) -> usize {
    let step = pick_strip_tick_ms(dur_ms);
    let mut tick = 0_u64;
    let mut count = 0_usize;
    while tick <= dur_ms {
        count += 1;
        tick = match tick.checked_add(step) {
            Some(next) if next > tick => next,
            _ => break,
        };
        assert!(
            count <= 32,
            "ruler tick loop exceeded bound for {dur_ms} ms"
        );
    }
    count
}

#[test]
fn m85_s4_hostile_duration_ruler_ticks_bounded() {
    for dur in [
        100,
        5_000,
        coursecraft_course::MAX_MEDIA_EDIT_DURATION_MS,
        10_000_000_000_000,
        u64::MAX,
    ] {
        let ticks = count_ruler_ticks(dur);
        assert!(
            (1..=16).contains(&ticks),
            "expected 1..=16 ticks for {dur} ms, got {ticks}"
        );
    }

    // Rendering the Video Editor dialog with u64::MAX duration completes cleanly without hanging.
    let (mut h, _, _) = harness_with_video_size("media/huge.mp4", None, false, (1280.0, 800.0));
    h.editor.ui.video_editor.open = true;
    h.editor.ui.video_editor.video_size = (1280, 720);
    h.editor.ui.video_editor.original_duration_ms = u64::MAX;
    h.idle_frame();
    assert!(h.find_text("Video editor").is_some());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m85_s4_hostile_duration_rejected_and_close_removes_temp_file() {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use coursecraft_video::mp4::{Mp4Settings, Mp4Writer};

    // 1. Craft a tiny 2-frame MP4 whose duration exceeds MAX_MEDIA_EDIT_DURATION_MS.
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "coursecraft-m85-s4-overdur-{pid}-{nanos}-{seq}.mp4"
    ));
    let _guard = TempFileGuard(path.clone());

    let settings = Mp4Settings {
        width: 64,
        height: 64,
        fps: 25,
        audio: None,
        video_bitrate_bps: 500_000,
    };
    let mut writer = Mp4Writer::create(&path, settings).expect("create Mp4Writer");
    let frame = vec![128_u8; 64 * 64 * 4];
    writer.write_frame(&frame, 0).expect("write first frame");
    writer
        .write_frame(
            &frame,
            coursecraft_course::MAX_MEDIA_EDIT_DURATION_MS + 60_000,
        )
        .expect("write second frame past max duration");
    writer.finish().expect("finish over-duration mp4");
    let bytes = std::fs::read(&path).expect("read over-duration mp4");

    let (mut h, slide_id, obj_id) = harness_with_video("media/too-long.mp4", Some(bytes), true);
    h.editor.open_video_editor(&slide_id, &obj_id);
    assert!(h.editor.ui.video_editor.open);
    assert_eq!(
        h.editor.ui.video_editor.original_duration_ms, 0,
        "over-duration video must not be accepted for editing"
    );
    assert!(
        h.editor
            .ui
            .video_editor
            .error
            .as_deref()
            .is_some_and(|msg| msg.contains("maximum editable duration")),
        "expected max duration error, got {:?}",
        h.editor.ui.video_editor.error
    );
    assert!(!h.editor.ui.video_editor.has_preview_decoder());
    assert!(h.editor.ui.video_editor.temp_video_path().is_none());
    close_video_editor(&mut h.editor);

    // 2. Explicit close_video_editor drops preview_decoder and removes the temp file.
    let valid_bytes = build_synthetic_mp4_bytes(160, 120, 25, 1);
    let (mut h2, slide2, obj2) =
        harness_with_video("media/close-test.mp4", Some(valid_bytes), true);
    h2.editor.open_video_editor(&slide2, &obj2);
    assert!(h2.editor.ui.video_editor.has_preview_decoder());
    let temp_path = h2
        .editor
        .ui
        .video_editor
        .temp_video_path()
        .expect("temp video path");
    assert!(temp_path.exists());

    close_video_editor(&mut h2.editor);
    assert!(!h2.editor.ui.video_editor.open);
    assert!(!h2.editor.ui.video_editor.has_preview_decoder());
    assert!(h2.editor.ui.video_editor.temp_video_path().is_none());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while temp_path.exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        !temp_path.exists(),
        "close_video_editor must remove temp file {temp_path:?}"
    );
}
