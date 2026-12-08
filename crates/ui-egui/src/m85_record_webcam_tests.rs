//! Step s10 tests for the Record Webcam dialog, ribbon wiring, and macOS plist.

use coursecraft_course::Course;
#[cfg(not(target_arch = "wasm32"))]
use coursecraft_course::ObjectKind;
#[cfg(not(target_arch = "wasm32"))]
use coursecraft_playback::camera::{
    AudioSettings, CameraBackend, CameraError, CameraFrame, encode_take,
};
#[cfg(not(target_arch = "wasm32"))]
use coursecraft_playback::record::Recording;
use coursecraft_render::ThemeMode;
#[cfg(not(target_arch = "wasm32"))]
use egui::{Key, Modifiers};

use crate::record_webcam::{RecordWebcamState, WebcamPhase};
use crate::ribbon::spec::UiAction;
use crate::test_harness::TestHarness;

fn webcam_course() -> Course {
    let json = serde_json::json!({
        "schema_version": 1,
        "id": "record-webcam-ui",
        "title": "Record Webcam UI",
        "scenes": [{
            "id": "sc-one",
            "title": "Scene",
            "slides": [{
                "id": "s-one",
                "title": "Slide",
                "objects": [],
            }],
        }],
    });
    Course::from_json(&json.to_string()).expect("valid record webcam course")
}

#[cfg(not(target_arch = "wasm32"))]
fn synthetic_frame(width: u32, height: u32, pts_ms: u64, tint: u8) -> CameraFrame {
    let mut rgba = Vec::with_capacity((width as usize) * (height as usize) * 4);
    for y in 0..height {
        for x in 0..width {
            let r = if x < width / 2 { 190 } else { 50 };
            let g = if y < height / 2 { 160 } else { 70 };
            rgba.extend_from_slice(&[r, g, tint, 255]);
        }
    }
    CameraFrame {
        width,
        height,
        rgba,
        pts_ms,
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct FakeCamera {
    frames: Vec<CameraFrame>,
    recording: bool,
    elapsed_ms: u64,
}

#[cfg(not(target_arch = "wasm32"))]
impl FakeCamera {
    fn tiny_clip() -> Self {
        let frames = (0..6)
            .map(|i| synthetic_frame(64, 48, i * 33, ((i * 35) % 250) as u8))
            .collect();
        Self {
            frames,
            recording: false,
            elapsed_ms: 500,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl CameraBackend for FakeCamera {
    fn latest_frame(&self) -> Option<CameraFrame> {
        self.frames.first().cloned()
    }

    fn start_recording_with_audio(
        &mut self,
        _audio: Option<AudioSettings>,
    ) -> Result<(), CameraError> {
        self.recording = true;
        Ok(())
    }

    fn is_recording(&self) -> bool {
        self.recording
    }

    fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms
    }

    fn truncated(&self) -> bool {
        false
    }

    fn stop_recording_with_audio(
        &mut self,
        audio: Option<&Recording>,
    ) -> Result<Vec<u8>, CameraError> {
        self.recording = false;
        encode_take(&self.frames, audio, 30)
    }

    fn stop(self: Box<Self>) {}
}

#[test]
fn m85_s10_state_machine_countdown_record_review_retake() {
    let mut state = RecordWebcamState {
        open: true,
        ..RecordWebcamState::default()
    };
    assert_eq!(state.phase, WebcamPhase::Idle);
    assert!(state.include_audio);

    assert!(state.begin_countdown(10.0));
    assert_eq!(
        state.phase,
        WebcamPhase::Countdown {
            remaining_secs: 3,
            started_at: 10.0,
        }
    );
    assert!(!state.tick_countdown(10.5));
    assert_eq!(
        state.phase,
        WebcamPhase::Countdown {
            remaining_secs: 3,
            started_at: 10.0,
        }
    );
    assert!(!state.tick_countdown(11.1));
    assert_eq!(
        state.phase,
        WebcamPhase::Countdown {
            remaining_secs: 2,
            started_at: 10.0,
        }
    );
    assert!(!state.tick_countdown(12.2));
    assert_eq!(
        state.phase,
        WebcamPhase::Countdown {
            remaining_secs: 1,
            started_at: 10.0,
        }
    );
    assert!(state.tick_countdown(13.0));
    assert_eq!(state.phase, WebcamPhase::Recording);

    state.finish_take(vec![1, 2, 3, 4], 1500);
    assert_eq!(state.phase, WebcamPhase::Review);
    assert_eq!(state.recorded_mp4.as_deref(), Some(&[1, 2, 3, 4][..]));
    assert_eq!(state.recorded_ms, 1500);

    state.retake();
    assert_eq!(state.phase, WebcamPhase::Idle);
    assert!(state.recorded_mp4.is_none());
    assert_eq!(state.recorded_ms, 0);
}

#[test]
fn m85_s10_no_camera_and_access_denied_show_message_and_leave_course_untouched() {
    let mut h = TestHarness::new(webcam_course());
    let rev_before = h.editor.session.revision;
    let media_before = h.editor.media().len();

    h.editor.ui.record_webcam.open = true;

    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::record_webcam::start_camera_with_error(&mut h.editor, CameraError::NoCamera);
        h.idle_frame();
        assert!(
            h.editor
                .ui
                .record_webcam
                .error
                .as_deref()
                .is_some_and(|msg| msg.contains("No camera found")),
            "expected NoCamera message, got {:?}",
            h.editor.ui.record_webcam.error
        );
        assert!(
            h.find_text("No camera found. Connect a camera and try again.")
                .is_some()
        );

        crate::record_webcam::start_camera_with_error(&mut h.editor, CameraError::AccessDenied);
        h.idle_frame();
        assert!(
            h.editor
                .ui
                .record_webcam
                .error
                .as_deref()
                .is_some_and(|msg| msg.contains("Camera access was denied")),
            "expected AccessDenied message, got {:?}",
            h.editor.ui.record_webcam.error
        );
        assert!(
            h.find_text(
                "Camera access was denied. Allow camera access in your system settings and try again."
            )
            .is_some()
        );
    }

    assert_eq!(h.editor.session.revision, rev_before);
    assert_eq!(h.editor.media().len(), media_before);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m85_s10_insert_synthetic_recording_is_one_undo_step() {
    let mut h = TestHarness::new(webcam_course());
    h.editor.ui.record_webcam.open = true;
    crate::record_webcam::start_camera_with(&mut h.editor, Box::new(FakeCamera::tiny_clip()));
    h.idle_frame();

    // Start recording through UI Record button -> countdown -> Recording -> Stop -> Review.
    let record_btn = h.find_text("Record").expect("Record button");
    h.click_at(record_btn);
    h.idle_frame();
    assert!(matches!(
        h.editor.ui.record_webcam.phase,
        WebcamPhase::Countdown { .. }
    ));

    // Advance simulated harness clock past the 3-second countdown.
    h.time += 3.5;
    h.idle_frame();
    assert_eq!(h.editor.ui.record_webcam.phase, WebcamPhase::Recording);

    let stop_btn = h.find_text("Stop").expect("Stop button");
    h.click_at(stop_btn);
    h.idle_frame();
    assert_eq!(h.editor.ui.record_webcam.phase, WebcamPhase::Review);
    assert!(
        h.editor
            .ui
            .record_webcam
            .recorded_mp4
            .as_ref()
            .is_some_and(|bytes| !bytes.is_empty())
    );

    // Retake works from Review and returns to Idle; re-record via synthetic encode_take for Insert.
    let retake_btn = h.find_text("Retake").expect("Retake button");
    h.click_at(retake_btn);
    h.idle_frame();
    assert_eq!(h.editor.ui.record_webcam.phase, WebcamPhase::Idle);
    assert!(h.editor.ui.record_webcam.recorded_mp4.is_none());

    let frames: Vec<CameraFrame> = (0..6)
        .map(|i| synthetic_frame(64, 48, i * 33, ((i * 35) % 250) as u8))
        .collect();
    let mp4 = encode_take(&frames, None, 30).expect("encode synthetic MP4");
    h.editor.ui.record_webcam.finish_take(mp4, 500);
    h.idle_frame();

    let undo_before = h.editor.undo_len_for_test();
    let insert_btn = h.find_text_last("Insert").expect("Insert button");
    h.click_at(insert_btn);
    h.idle_frame();

    assert!(!h.editor.ui.record_webcam.open);
    assert_eq!(h.editor.undo_len_for_test(), undo_before + 1);
    assert!(
        h.editor
            .media()
            .iter()
            .any(|(name, bytes)| name == "webcam-1.mp4" && !bytes.is_empty()),
        "expected webcam-1.mp4 in media store"
    );

    let slide = h.editor.session.course.slide("s-one").expect("slide");
    let placed = slide.objects.iter().find(|obj| {
        matches!(
            &obj.kind,
            ObjectKind::Video { src, .. } if src == "webcam-1.mp4"
        )
    });
    let obj = placed.expect("Video object placed on slide");
    assert_eq!(obj.frame.w, 640.0);
    assert_eq!(obj.frame.h, 360.0);

    // One undo removes the video object.
    h.editor.run("edit.undo", serde_json::json!({}));
    let slide = h.editor.session.course.slide("s-one").expect("slide");
    assert!(
        !slide.objects.iter().any(|o| matches!(
            &o.kind,
            ObjectKind::Video { src, .. } if src == "webcam-1.mp4"
        )),
        "one edit.undo must remove the webcam video object"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m85_s10_escape_closes_record_webcam_and_stops_camera() {
    let mut h = TestHarness::new(webcam_course());
    h.editor.ui.record_webcam.open = true;
    crate::record_webcam::start_camera_with(&mut h.editor, Box::new(FakeCamera::tiny_clip()));
    h.idle_frame();

    h.press(Key::Escape, Modifiers::NONE);
    assert!(!h.editor.ui.record_webcam.open);
    assert!(h.editor.ui.record_webcam.camera.is_none());
}

#[test]
fn m85_s10_web_mode_disables_record_webcam_with_reason() {
    let webcam_item = crate::ribbon::spec::all_items()
        .find(|item| item.id == "video.webcam")
        .expect("video.webcam ribbon item");
    assert_eq!(webcam_item.label, "Record Webcam…");
    assert!(matches!(
        webcam_item.action,
        crate::ribbon::spec::Action::Ui(UiAction::RecordWebcam)
    ));

    let mut h = TestHarness::new_with_config(
        webcam_course(),
        (1280.0, 800.0),
        ThemeMode::Dark,
        1.0,
        false,
    );

    assert_eq!(
        crate::ribbon::ui_available(&h.editor, UiAction::RecordWebcam),
        Err("Webcam recording needs the desktop app")
    );

    h.editor.open_record_webcam();
    assert!(!h.editor.ui.record_webcam.open);

    // On desktop, Course Map and Master View also disable RecordWebcam with clear reasons.
    h.editor.set_file_ops_available(true);
    h.editor.ui.story_view = true;
    assert_eq!(
        crate::ribbon::ui_available(&h.editor, UiAction::RecordWebcam),
        Err("Open a slide first")
    );

    h.editor.ui.story_view = false;
    h.editor.ui.master_view = true;
    assert_eq!(
        crate::ribbon::ui_available(&h.editor, UiAction::RecordWebcam),
        Err("Not available in slide masters")
    );

    h.editor.ui.master_view = false;
    assert_eq!(
        crate::ribbon::ui_available(&h.editor, UiAction::RecordWebcam),
        Ok(())
    );
}

#[test]
fn m85_s10_macos_plist_includes_camera_and_microphone_usage() {
    let script = include_str!("../../../scripts/package-macos.sh");
    assert!(
        script.contains("<key>NSCameraUsageDescription</key>"),
        "scripts/package-macos.sh must declare NSCameraUsageDescription"
    );
    assert!(
        script.contains("<key>NSMicrophoneUsageDescription</key>"),
        "scripts/package-macos.sh must keep NSMicrophoneUsageDescription"
    );
}
