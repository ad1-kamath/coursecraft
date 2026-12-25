//! Record Webcam dialog (M85 step s10).
//!
//! Desktop-only webcam capture with camera & microphone selection, live preview,
//! 3-2-1 countdown, recording into an H.264 + AAC MP4 via
//! `coursecraft_playback::camera`, review playback through `MediaBackend`, and
//! one-command insertion onto the current slide. Disabled on web.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use coursecraft_playback::camera::{
    self, AudioSettings, CameraBackend, CameraError, MAX_WEBCAM_MS,
};
#[cfg(not(target_arch = "wasm32"))]
use coursecraft_playback::record::{self, RecordError, RecorderBackend, Recording};
#[cfg(not(target_arch = "wasm32"))]
use coursecraft_playback::{MediaBackend, MediaKind};
#[cfg(not(target_arch = "wasm32"))]
use coursecraft_render::palette;
#[cfg(not(target_arch = "wasm32"))]
use egui::{Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, pos2, vec2};
use egui::{Id, Key, Modifiers};

use crate::Editor;
use crate::dialog::Dialog;

/// Object id used for previewing the recorded MP4 in Review phase.
#[cfg(not(target_arch = "wasm32"))]
const PREVIEW_OBJECT: &str = "record-webcam-preview";

/// Countdown duration before recording starts, in seconds.
pub const COUNTDOWN_SECS: u8 = 3;

/// One selectable camera device in the Record Webcam dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraChoice {
    /// Backend camera identifier.
    pub id: String,
    /// Human-readable device name.
    pub name: String,
}

/// Phase of the Record Webcam dialog state machine.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum WebcamPhase {
    /// Selecting camera and microphone, with live camera preview when open.
    #[default]
    Idle,
    /// 3-2-1 countdown before recording begins.
    Countdown {
        /// Remaining whole seconds shown on the preview overlay.
        remaining_secs: u8,
        /// UI clock time when the countdown started.
        started_at: f64,
    },
    /// Capturing video frames and optional microphone audio.
    Recording,
    /// Finalising the MP4 container after stopping capture.
    Encoding,
    /// Reviewing the recorded MP4 before inserting or retaking.
    Review,
}

/// Persistent state for the Record Webcam dialog.
pub struct RecordWebcamState {
    /// Whether the dialog window is open.
    pub open: bool,
    /// Current phase of the capture workflow.
    pub phase: WebcamPhase,
    /// Discovered camera choices.
    pub cameras: Vec<CameraChoice>,
    /// Selected camera id, if any.
    pub selected_camera: Option<String>,
    /// Discovered microphone names.
    pub mics: Vec<String>,
    /// Selected microphone name, or `None` for the system default.
    pub selected_mic: Option<String>,
    /// Whether to capture microphone audio alongside webcam video.
    pub include_audio: bool,
    /// Encoded MP4 bytes from the finished take.
    pub recorded_mp4: Option<Vec<u8>>,
    /// Duration of the finished take in milliseconds.
    pub recorded_ms: u64,
    /// Whether review playback is currently active.
    pub playing: bool,
    /// Plain-language error message, if any.
    pub error: Option<String>,
    /// Non-fatal note shown when microphone capture fell back to video-only.
    pub audio_skipped_notice: Option<String>,
    /// True if capture hit `MAX_WEBCAM_MS` and auto-stopped.
    pub truncated_notice: bool,
    /// Dimensions `(width, height)` of the most recent preview/review frame.
    pub preview_size: (u32, u32),
    /// Active desktop camera backend.
    #[cfg(not(target_arch = "wasm32"))]
    pub camera: Option<Box<dyn CameraBackend>>,
    /// Active desktop microphone recorder while recording.
    #[cfg(not(target_arch = "wasm32"))]
    pub mic_recorder: Option<Box<dyn RecorderBackend>>,
    /// Uploaded RGBA texture for live preview or review playback.
    #[cfg(not(target_arch = "wasm32"))]
    pub preview_texture: Option<egui::TextureHandle>,
    /// Review playback backend.
    #[cfg(not(target_arch = "wasm32"))]
    pub player: Option<Box<dyn MediaBackend>>,
    /// Timestamp of the last uploaded preview frame, to skip duplicate uploads.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) last_preview_pts_ms: Option<u64>,
    /// Test guard to avoid opening real OS microphone hardware during camera tests.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) skip_real_mic_open: bool,
}

impl Default for RecordWebcamState {
    fn default() -> Self {
        Self {
            open: false,
            phase: WebcamPhase::Idle,
            cameras: Vec::new(),
            selected_camera: None,
            mics: Vec::new(),
            selected_mic: None,
            include_audio: true,
            recorded_mp4: None,
            recorded_ms: 0,
            playing: false,
            error: None,
            audio_skipped_notice: None,
            truncated_notice: false,
            preview_size: (1280, 720),
            #[cfg(not(target_arch = "wasm32"))]
            camera: None,
            #[cfg(not(target_arch = "wasm32"))]
            mic_recorder: None,
            #[cfg(not(target_arch = "wasm32"))]
            preview_texture: None,
            #[cfg(not(target_arch = "wasm32"))]
            player: None,
            #[cfg(not(target_arch = "wasm32"))]
            last_preview_pts_ms: None,
            #[cfg(all(test, not(target_arch = "wasm32")))]
            skip_real_mic_open: false,
        }
    }
}

impl RecordWebcamState {
    /// Enter the 3-2-1 countdown from `Idle`.
    pub fn begin_countdown(&mut self, now: f64) -> bool {
        if !matches!(self.phase, WebcamPhase::Idle) {
            return false;
        }
        let started_at = if now.is_finite() { now } else { 0.0 };
        self.error = None;
        self.audio_skipped_notice = None;
        self.truncated_notice = false;
        self.phase = WebcamPhase::Countdown {
            remaining_secs: COUNTDOWN_SECS,
            started_at,
        };
        true
    }

    /// Advance the countdown using current clock time `now`.
    ///
    /// Returns `true` when the countdown finishes and transitions into
    /// [`WebcamPhase::Recording`].
    pub fn tick_countdown(&mut self, now: f64) -> bool {
        let WebcamPhase::Countdown {
            remaining_secs,
            started_at,
        } = &mut self.phase
        else {
            return false;
        };
        let elapsed = if now.is_finite() && started_at.is_finite() {
            (now - *started_at).max(0.0)
        } else {
            0.0
        };
        let total = f64::from(COUNTDOWN_SECS);
        if elapsed >= total {
            self.phase = WebcamPhase::Recording;
            return true;
        }
        let secs_left = (total - elapsed).ceil();
        let clamped = if secs_left.is_finite() {
            (secs_left as u8).clamp(1, COUNTDOWN_SECS)
        } else {
            1
        };
        *remaining_secs = clamped;
        false
    }

    /// Cancel an active countdown and return to [`WebcamPhase::Idle`].
    pub fn cancel_countdown(&mut self) {
        if matches!(self.phase, WebcamPhase::Countdown { .. }) {
            self.phase = WebcamPhase::Idle;
        }
    }

    /// Transition from [`WebcamPhase::Recording`] to [`WebcamPhase::Encoding`].
    pub fn begin_encoding(&mut self) {
        if matches!(self.phase, WebcamPhase::Recording) {
            self.phase = WebcamPhase::Encoding;
        }
    }

    /// Store a finished MP4 take and enter [`WebcamPhase::Review`].
    pub fn finish_take(&mut self, mp4: Vec<u8>, duration_ms: u64) {
        self.recorded_mp4 = Some(mp4);
        self.recorded_ms = duration_ms;
        self.playing = false;
        self.error = None;
        self.phase = WebcamPhase::Review;
    }

    /// Discard the recorded take and return to [`WebcamPhase::Idle`].
    pub fn retake(&mut self) {
        self.recorded_mp4 = None;
        self.recorded_ms = 0;
        self.playing = false;
        self.error = None;
        self.audio_skipped_notice = None;
        self.truncated_notice = false;
        self.phase = WebcamPhase::Idle;
    }
}

impl Editor {
    /// Open the Record Webcam dialog, list cameras/microphones, and start live preview.
    pub fn open_record_webcam(&mut self) {
        if self.ui.master_view {
            self.set_status(tl!("Not available in slide masters"));
            return;
        }
        if cfg!(target_arch = "wasm32") || !self.file_ops_available {
            self.set_status(tl!("Webcam recording needs the desktop app"));
            return;
        }
        close_record_webcam(self);
        self.ui.record_webcam = RecordWebcamState {
            open: true,
            ..RecordWebcamState::default()
        };
        #[cfg(not(target_arch = "wasm32"))]
        refresh_devices_and_open_preview(self);
    }
}

/// Inject a camera backend for live preview and recording in tests.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn start_camera_with(editor: &mut Editor, backend: Box<dyn CameraBackend>) {
    stop_active_backends(&mut editor.ui.record_webcam);
    let state = &mut editor.ui.record_webcam;
    state.error = None;
    state.recorded_mp4 = None;
    state.recorded_ms = 0;
    state.playing = false;
    state.truncated_notice = false;
    state.audio_skipped_notice = None;
    state.phase = WebcamPhase::Idle;
    state.last_preview_pts_ms = None;
    state.preview_texture = None;
    if state.cameras.is_empty() {
        state.cameras.push(CameraChoice {
            id: "test-camera".to_owned(),
            name: "Test Camera".to_owned(),
        });
        state.selected_camera = Some("test-camera".to_owned());
    }
    state.camera = Some(backend);
    state.skip_real_mic_open = true;
}

/// Inject a camera open/capture error for UI tests without real hardware.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn start_camera_with_error(editor: &mut Editor, error: CameraError) {
    stop_active_backends(&mut editor.ui.record_webcam);
    let state = &mut editor.ui.record_webcam;
    state.phase = WebcamPhase::Idle;
    state.recorded_mp4 = None;
    state.recorded_ms = 0;
    state.playing = false;
    state.last_preview_pts_ms = None;
    state.preview_texture = None;
    state.error = Some(camera_error_message(&error));
}

#[cfg(not(target_arch = "wasm32"))]
fn stop_active_backends(state: &mut RecordWebcamState) {
    if let Some(cam) = state.camera.take() {
        cam.stop();
    }
    if let Some(rec) = state.mic_recorder.take() {
        let _ = rec.stop();
    }
    if let Some(mut player) = state.player.take() {
        player.stop_all();
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn refresh_devices_and_open_preview(editor: &mut Editor) {
    let cameras: Vec<CameraChoice> = camera::list_cameras()
        .into_iter()
        .map(|info| CameraChoice {
            id: info.id,
            name: info.name,
        })
        .collect();
    let mics = record::input_devices();
    let state = &mut editor.ui.record_webcam;
    state.mics = mics;
    if cameras.is_empty() {
        state.cameras.clear();
        state.selected_camera = None;
        state.error = Some(if camera::find_ffmpeg().is_none() {
            tl!("Install ffmpeg to record from a webcam.").to_owned()
        } else {
            tl!("No camera found. Connect a camera and try again.").to_owned()
        });
        return;
    }
    let first_id = cameras[0].id.clone();
    state.cameras = cameras;
    state.selected_camera = Some(first_id.clone());
    open_preview_camera(editor, Some(&first_id));
}

#[cfg(not(target_arch = "wasm32"))]
fn open_preview_camera(editor: &mut Editor, device_id: Option<&str>) {
    let state = &mut editor.ui.record_webcam;
    if let Some(cam) = state.camera.take() {
        cam.stop();
    }
    state.preview_texture = None;
    state.last_preview_pts_ms = None;
    match camera::open_camera(device_id) {
        Ok(cam) => {
            state.camera = Some(cam);
            state.error = None;
        }
        Err(err) => {
            state.camera = None;
            state.error = Some(camera_error_message(&err));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn camera_error_message(error: &CameraError) -> String {
    match error {
        CameraError::NoCamera => tl!("No camera found. Connect a camera and try again.").to_owned(),
        CameraError::AccessDenied => tl!(
            "Camera access was denied. Allow camera access in your system settings and try again."
        )
        .to_owned(),
        CameraError::BackendUnavailable(msg) => {
            if msg.trim().is_empty() {
                tl!("Install ffmpeg to record from a webcam.").to_owned()
            } else {
                msg.clone()
            }
        }
        CameraError::Device(msg) => craft_i18n::fmt(tl!("Camera error: {msg}"), &[("msg", msg)]),
        CameraError::Stream(msg) => {
            craft_i18n::fmt(tl!("Camera stream error: {msg}"), &[("msg", msg)])
        }
        CameraError::Encode(msg) => {
            craft_i18n::fmt(tl!("Video encoding error: {msg}"), &[("msg", msg)])
        }
        CameraError::Empty => tl!("No video frames were captured.").to_owned(),
    }
}

/// Close the Record Webcam dialog, stopping camera preview, mic capture, and playback.
pub fn close_record_webcam(editor: &mut Editor) {
    #[cfg(not(target_arch = "wasm32"))]
    stop_active_backends(&mut editor.ui.record_webcam);
    editor.ui.record_webcam = RecordWebcamState::default();
}

/// Escape closes the Record Webcam dialog before canvas shortcuts run.
pub fn consume_escape(editor: &mut Editor, ctx: &egui::Context) {
    if editor.ui.record_webcam.open
        && !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
    {
        close_record_webcam(editor);
    }
}

/// Draw the Record Webcam dialog when it is open.
pub fn show_record_webcam_window(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.record_webcam.open {
        return;
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let now = ctx.input(|i| i.time);
        if editor.ui.record_webcam.tick_countdown(now) {
            start_capture(editor);
        }
        sync_webcam_textures(editor, ctx);
        if matches!(editor.ui.record_webcam.phase, WebcamPhase::Recording)
            && editor
                .ui
                .record_webcam
                .camera
                .as_ref()
                .is_some_and(|cam| cam.truncated() || cam.elapsed_ms() >= MAX_WEBCAM_MS)
        {
            stop_capture(editor);
        }
    }

    let mut open = true;
    let mut close = false;
    Dialog::new(tl!("Record webcam"))
        .id(Id::unique(("record_webcam_dialog", 0_u64)))
        .width(crate::dialog::DIALOG_MEDIUM)
        .open(&mut open)
        .show_with_footer(ctx, |dialog| {
            #[cfg(not(target_arch = "wasm32"))]
            {
                close = desktop_contents(editor, dialog);
            }
            #[cfg(target_arch = "wasm32")]
            {
                dialog.body(|ui| ui.label(tl!("Webcam recording needs the desktop app")));
                close = dialog.actions(crate::dialog::Actions::close()).is_some();
            }
        });

    if !open || close {
        close_record_webcam(editor);
    }

    #[cfg(not(target_arch = "wasm32"))]
    if editor.ui.record_webcam.open
        && (editor.ui.record_webcam.camera.is_some()
            || editor.ui.record_webcam.playing
            || matches!(
                editor.ui.record_webcam.phase,
                WebcamPhase::Countdown { .. } | WebcamPhase::Recording | WebcamPhase::Encoding
            ))
    {
        ctx.request_repaint();
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct WebcamActions {
    choose_camera: Option<String>,
    choose_mic: Option<Option<String>>,
    include_audio: Option<bool>,
    start_countdown: bool,
    cancel_countdown: bool,
    stop: bool,
    play: bool,
    stop_playback: bool,
    retake: bool,
    insert: bool,
}

#[cfg(not(target_arch = "wasm32"))]
fn desktop_contents(editor: &mut Editor, dialog: &mut crate::dialog::DialogUi<'_>) -> bool {
    let mut actions = WebcamActions::default();
    dialog.body(|ui| {
        let p = palette(ui.ctx());
        let state = &mut editor.ui.record_webcam;
        draw_preview_box(ui, state, &p);
        ui.add_space(8.0);

        match state.phase {
            WebcamPhase::Idle => draw_idle_controls(ui, state, &mut actions),
            WebcamPhase::Countdown { remaining_secs, .. } => {
                let msg = craft_i18n::fmt(
                    tl!("Starting in {secs}…"),
                    &[("secs", &remaining_secs.to_string())],
                );
                ui.label(RichText::new(msg).strong());
            }
            WebcamPhase::Recording => draw_recording_controls(ui, state, &p),
            WebcamPhase::Encoding => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tl!("Finishing video…"));
                });
            }
            WebcamPhase::Review => draw_review_controls(ui, state, &p, &mut actions),
        }

        if let Some(note) = &state.audio_skipped_notice {
            ui.add_space(4.0);
            ui.label(
                RichText::new(note)
                    .size(coursecraft_render::SIZE_SMALL)
                    .color(p.warning),
            );
        }
        if let Some(error) = &state.error {
            ui.add_space(6.0);
            ui.colored_label(p.danger, error);
        }
    });
    let close = webcam_footer(dialog, &editor.ui.record_webcam, &mut actions);
    let now = dialog.ui().input(|i| i.time);
    apply_desktop_actions(editor, now, actions) || close
}

/// The footer for the current step. Returns whether the way out was clicked.
#[cfg(not(target_arch = "wasm32"))]
fn webcam_footer(
    dialog: &mut crate::dialog::DialogUi<'_>,
    state: &RecordWebcamState,
    actions: &mut WebcamActions,
) -> bool {
    use crate::dialog::{Action, Actions};
    let close = Actions::new().cancel(tl!("Close"));
    match state.phase {
        WebcamPhase::Idle => {
            let buttons = close.primary_enabled(
                tl!("Record"),
                state.camera.is_some(),
                tl!("No camera available"),
            );
            let clicked = dialog.actions(buttons);
            actions.start_countdown = clicked == Some(Action::Primary);
            clicked == Some(Action::Cancel)
        }
        WebcamPhase::Countdown { .. } => {
            let buttons = Actions::new().cancel(tl!("Cancel"));
            actions.cancel_countdown = dialog.actions(buttons).is_some();
            false
        }
        WebcamPhase::Recording => {
            let buttons = Actions::new().primary(tl!("Stop"));
            actions.stop = dialog.actions(buttons).is_some();
            false
        }
        WebcamPhase::Encoding => {
            let buttons =
                Actions::new().primary_enabled(tl!("Insert"), false, tl!("Finishing video…"));
            dialog.actions(buttons);
            false
        }
        WebcamPhase::Review => {
            let buttons = close.other(tl!("Retake")).primary(tl!("Insert"));
            let clicked = dialog.actions(buttons);
            actions.retake = clicked == Some(Action::Other(0));
            actions.insert = clicked == Some(Action::Primary);
            clicked == Some(Action::Cancel)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn draw_preview_box(ui: &mut egui::Ui, state: &RecordWebcamState, p: &coursecraft_render::Palette) {
    let preview_w = ui.available_width().clamp(240.0, 480.0);
    let preview_h = (preview_w * 9.0 / 16.0).round();
    let (outer_rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), preview_h), Sense::hover());
    let rect = Rect::from_center_size(outer_rect.center(), vec2(preview_w, preview_h));
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::same(2), Color32::BLACK);

    if let Some(tex) = state.preview_texture.as_ref() {
        let fit = fit_aspect_rect(rect, state.preview_size.0, state.preview_size.1);
        painter.image(
            tex.id(),
            fit,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        let label = if state.camera.is_some() {
            tl!("Starting camera preview…")
        } else {
            tl!("No camera preview")
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(coursecraft_render::SIZE_BODY),
            p.text_tertiary,
        );
    }

    match state.phase {
        WebcamPhase::Countdown { remaining_secs, .. } => {
            let badge_center = rect.center();
            painter.circle_filled(
                badge_center,
                40.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, 175),
            );
            painter.text(
                badge_center,
                Align2::CENTER_CENTER,
                remaining_secs.to_string(),
                FontId::proportional(44.0),
                Color32::WHITE,
            );
        }
        WebcamPhase::Recording => {
            let elapsed_ms = state.camera.as_ref().map_or(0, |cam| cam.elapsed_ms());
            let pill =
                Rect::from_min_size(pos2(rect.min.x + 10.0, rect.min.y + 10.0), vec2(78.0, 24.0));
            painter.rect_filled(
                pill,
                CornerRadius::same(12),
                Color32::from_rgba_unmultiplied(0, 0, 0, 180),
            );
            painter.circle_filled(pos2(pill.min.x + 14.0, pill.center().y), 5.0, p.danger);
            painter.text(
                pos2(pill.min.x + 26.0, pill.center().y),
                Align2::LEFT_CENTER,
                mmss(elapsed_ms),
                FontId::monospace(coursecraft_render::SIZE_SMALL),
                Color32::WHITE,
            );
        }
        _ => {}
    }

    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, p.border),
        egui::StrokeKind::Inside,
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn draw_idle_controls(ui: &mut egui::Ui, state: &RecordWebcamState, actions: &mut WebcamActions) {
    crate::dialog::Form::new(ui, &[tl!("Camera"), tl!("Microphone")]).row(
        ui,
        tl!("Camera"),
        |ui, width| {
            let selected = state
                .selected_camera
                .as_deref()
                .and_then(|id| state.cameras.iter().find(|c| c.id == id))
                .map(|c| c.name.as_str())
                .unwrap_or_else(|| tl!("No camera"))
                .to_owned();
            crate::widgets::styled_combo(ui, "record_webcam_camera", width)
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    if state.cameras.is_empty() {
                        let _ = ui.selectable_label(false, tl!("No camera"));
                    } else {
                        for cam in &state.cameras {
                            if ui
                                .selectable_label(
                                    state.selected_camera.as_deref() == Some(cam.id.as_str()),
                                    &cam.name,
                                )
                                .clicked()
                            {
                                actions.choose_camera = Some(cam.id.clone());
                            }
                        }
                    }
                });
        },
    );
    ui.add_space(4.0);

    let mut include_audio = state.include_audio;
    if ui
        .checkbox(&mut include_audio, tl!("Include microphone audio"))
        .changed()
    {
        actions.include_audio = Some(include_audio);
    }

    if include_audio {
        ui.add_space(4.0);
        crate::dialog::Form::new(ui, &[tl!("Camera"), tl!("Microphone")]).row(
            ui,
            tl!("Microphone"),
            |ui, width| {
                let selected = state
                    .selected_mic
                    .as_deref()
                    .unwrap_or_else(|| tl!("Default"))
                    .to_owned();
                crate::widgets::styled_combo(ui, "record_webcam_mic", width)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(state.selected_mic.is_none(), tl!("Default"))
                            .clicked()
                        {
                            actions.choose_mic = Some(None);
                        }
                        for name in &state.mics {
                            if ui
                                .selectable_label(
                                    state.selected_mic.as_deref() == Some(name.as_str()),
                                    name,
                                )
                                .clicked()
                            {
                                actions.choose_mic = Some(Some(name.clone()));
                            }
                        }
                    });
            },
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn draw_recording_controls(
    ui: &mut egui::Ui,
    state: &RecordWebcamState,
    p: &coursecraft_render::Palette,
) {
    let elapsed_ms = state.camera.as_ref().map_or(0, |cam| cam.elapsed_ms());
    ui.horizontal(|ui| {
        if let Some(recorder) = state.mic_recorder.as_ref() {
            level_meter(ui, recorder.level(), p);
        }
        ui.label(RichText::new(mmss(elapsed_ms)).monospace());
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn draw_review_controls(
    ui: &mut egui::Ui,
    state: &RecordWebcamState,
    p: &coursecraft_render::Palette,
    actions: &mut WebcamActions,
) {
    let take_label = craft_i18n::fmt(tl!("Take: {time}"), &[("time", &mmss(state.recorded_ms))]);
    ui.label(RichText::new(take_label).strong());

    let size = state.recorded_mp4.as_ref().map_or(0, Vec::len);
    let size_label = format_byte_size(size);
    ui.label(
        RichText::new(size_label)
            .size(coursecraft_render::SIZE_SMALL)
            .color(p.text_secondary),
    );
    if state.truncated_notice {
        ui.label(
            RichText::new(tl!("Recording stopped at the 30-minute limit."))
                .size(coursecraft_render::SIZE_SMALL)
                .color(p.warning),
        );
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if state.playing {
            if ui.button(tl!("Stop playback")).clicked() {
                actions.stop_playback = true;
            }
        } else if ui.button(tl!("Play")).clicked() {
            actions.play = true;
        }
    });
}

#[cfg(not(target_arch = "wasm32"))]
fn apply_desktop_actions(editor: &mut Editor, now: f64, actions: WebcamActions) -> bool {
    if let Some(cam_id) = actions.choose_camera {
        editor.ui.record_webcam.selected_camera = Some(cam_id.clone());
        open_preview_camera(editor, Some(&cam_id));
    }
    if let Some(mic) = actions.choose_mic {
        editor.ui.record_webcam.selected_mic = mic;
    }
    if let Some(include_audio) = actions.include_audio {
        editor.ui.record_webcam.include_audio = include_audio;
    }
    if actions.start_countdown {
        editor.ui.record_webcam.begin_countdown(now);
    }
    if actions.cancel_countdown {
        editor.ui.record_webcam.cancel_countdown();
    }
    if actions.stop {
        stop_capture(editor);
    }
    if actions.play {
        play_review_take(editor);
    }
    if actions.stop_playback {
        stop_review_playback(editor);
    }
    if actions.retake {
        stop_review_playback(editor);
        editor.ui.record_webcam.retake();
    }
    if actions.insert {
        return insert_webcam_take(editor);
    }
    false
}

#[cfg(not(target_arch = "wasm32"))]
fn start_capture(editor: &mut Editor) {
    let (include_audio, selected_mic) = {
        let state = &editor.ui.record_webcam;
        (state.include_audio, state.selected_mic.clone())
    };
    #[cfg(test)]
    let skip_real_mic = editor.ui.record_webcam.skip_real_mic_open;
    #[cfg(not(test))]
    let skip_real_mic = false;

    let mut started_mic: Option<Box<dyn RecorderBackend>> = None;
    let mut audio_notice: Option<String> = None;

    if include_audio {
        if let Some(existing) = editor.ui.record_webcam.mic_recorder.take() {
            started_mic = Some(existing);
        } else if !skip_real_mic {
            match record::Recorder::start(selected_mic.as_deref()) {
                Ok(rec) => started_mic = Some(rec),
                Err(err) => {
                    audio_notice = Some(mic_unavailable_note(&err));
                }
            }
        }
    }

    let audio_settings = started_mic.as_ref().map(|rec| AudioSettings {
        sample_rate: rec.sample_rate().clamp(8000, 96_000),
        channels: rec.channels().clamp(1, 2),
    });

    let state = &mut editor.ui.record_webcam;
    let Some(cam) = state.camera.as_mut() else {
        if let Some(rec) = started_mic {
            let _ = rec.stop();
        }
        state.phase = WebcamPhase::Idle;
        state.error = Some(tl!("No camera found. Connect a camera and try again.").to_owned());
        return;
    };

    if let Err(err) = cam.start_recording_with_audio(audio_settings) {
        if let Some(rec) = started_mic {
            let _ = rec.stop();
        }
        state.phase = WebcamPhase::Idle;
        state.error = Some(camera_error_message(&err));
        return;
    }

    state.mic_recorder = started_mic;
    state.audio_skipped_notice = audio_notice;
    state.error = None;
    state.phase = WebcamPhase::Recording;
}

#[cfg(not(target_arch = "wasm32"))]
fn stop_capture(editor: &mut Editor) {
    let state = &mut editor.ui.record_webcam;
    let mic_recording: Option<Recording> = if let Some(recorder) = state.mic_recorder.take() {
        match recorder.stop() {
            Ok(rec) => Some(rec),
            Err(RecordError::Empty) => None,
            Err(err) => {
                state.audio_skipped_notice = Some(mic_unavailable_note(&err));
                None
            }
        }
    } else {
        None
    };

    let Some(cam) = state.camera.as_mut() else {
        state.phase = WebcamPhase::Idle;
        state.error = Some(tl!("No camera found. Connect a camera and try again.").to_owned());
        return;
    };

    let elapsed_ms = cam.elapsed_ms();
    let truncated = cam.truncated();
    match cam.stop_recording_with_audio(mic_recording.as_ref()) {
        Ok(mp4) => {
            let mic_ms = mic_recording.as_ref().map_or(0, recording_ms);
            let duration_ms = elapsed_ms.max(mic_ms).min(MAX_WEBCAM_MS);
            state.truncated_notice = truncated;
            state.finish_take(mp4, duration_ms);
        }
        Err(err) => {
            state.phase = WebcamPhase::Idle;
            state.error = Some(camera_error_message(&err));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn sync_webcam_textures(editor: &mut Editor, ctx: &egui::Context) {
    let state = &mut editor.ui.record_webcam;
    match state.phase {
        WebcamPhase::Idle | WebcamPhase::Countdown { .. } | WebcamPhase::Recording => {
            let Some(frame) = state.camera.as_ref().and_then(|cam| cam.latest_frame()) else {
                return;
            };
            if state.last_preview_pts_ms == Some(frame.pts_ms) && state.preview_texture.is_some() {
                return;
            }
            if upload_rgba_frame(
                &mut state.preview_texture,
                &mut state.preview_size,
                ctx,
                frame.width,
                frame.height,
                &frame.rgba,
            ) {
                state.last_preview_pts_ms = Some(frame.pts_ms);
            }
        }
        WebcamPhase::Review => {
            if let Some(player) = state.player.as_mut() {
                if player
                    .take_ended()
                    .iter()
                    .any(|object| object == PREVIEW_OBJECT)
                {
                    state.playing = false;
                } else if state.playing
                    && let Some(frame) = player.video_frame(PREVIEW_OBJECT)
                {
                    upload_rgba_frame(
                        &mut state.preview_texture,
                        &mut state.preview_size,
                        ctx,
                        frame.width,
                        frame.height,
                        &frame.rgba,
                    );
                }
            }
        }
        WebcamPhase::Encoding => {}
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn upload_rgba_frame(
    slot: &mut Option<egui::TextureHandle>,
    size_out: &mut (u32, u32),
    ctx: &egui::Context,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> bool {
    let Ok(w) = usize::try_from(width) else {
        return false;
    };
    let Ok(h) = usize::try_from(height) else {
        return false;
    };
    if w == 0 || h == 0 {
        return false;
    }
    let Some(expected) = w.checked_mul(h).and_then(|px| px.checked_mul(4)) else {
        return false;
    };
    if rgba.len() != expected {
        return false;
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([w, h], rgba);
    match slot.as_mut() {
        Some(tex) => tex.set(image, egui::TextureOptions::LINEAR),
        None => {
            *slot = Some(ctx.load_texture(
                "record_webcam_preview",
                image,
                egui::TextureOptions::LINEAR,
            ));
        }
    }
    *size_out = (width, height);
    true
}

#[cfg(not(target_arch = "wasm32"))]
fn play_review_take(editor: &mut Editor) {
    let state = &mut editor.ui.record_webcam;
    let Some(mp4) = state.recorded_mp4.clone() else {
        return;
    };
    let player = state
        .player
        .get_or_insert_with(coursecraft_playback::create_default_backend);
    player.play(
        PREVIEW_OBJECT,
        "webcam-preview.mp4",
        MediaKind::Video,
        Arc::from(mp4),
    );
    state.playing = true;
}

#[cfg(not(target_arch = "wasm32"))]
fn stop_review_playback(editor: &mut Editor) {
    let state = &mut editor.ui.record_webcam;
    if let Some(player) = state.player.as_mut() {
        player.stop_all();
    }
    state.playing = false;
}

/// Insert the recorded MP4 onto the current slide in one undo step.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn insert_webcam_take(editor: &mut Editor) -> bool {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return false;
    }
    let slide_id = editor.selection.slide.clone();
    if slide_id.is_empty() || editor.session.course.slide(&slide_id).is_none() {
        editor.set_status(tl!("Select a slide first"));
        return false;
    }
    let Some(mp4) = editor.ui.record_webcam.recorded_mp4.clone() else {
        return false;
    };
    if mp4.is_empty() {
        editor.ui.record_webcam.error = Some(tl!("Could not encode the recording.").to_owned());
        return false;
    }

    stop_review_playback(editor);

    let name = webcam_file_name(&editor.media);
    editor.media.push(name.clone(), Arc::from(mp4));

    let slide_size = editor.session.course.slide_size;
    let slide_w = slide_size.w.max(1) as f32;
    let slide_h = slide_size.h.max(1) as f32;
    let mut width = 640.0_f32;
    let mut height = 360.0_f32;
    if width > slide_w || height > slide_h {
        let scale = (slide_w / width).min(slide_h / height);
        width = (width * scale).round().max(1.0);
        height = (height * scale).round().max(1.0);
    }
    let x = ((slide_w - width) * 0.5).max(0.0).round();
    let y = ((slide_h - height) * 0.5).max(0.0).round();
    let obj_name = crate::toolbar::next_object_name(editor, "Webcam");

    let add = serde_json::json!({
        "slide": slide_id,
        "layer": editor.selection.layer,
        "kind": {
            "type": "video",
            "src": name,
            "autoplay": false,
        },
        "frame": { "x": x, "y": y, "w": width, "h": height },
        "name": obj_name,
    });

    let fit = editor.media_fit_step(
        &slide_id,
        editor.selection.layer.as_deref(),
        MediaKind::Video,
        &name,
    );
    let mut steps = vec![("object.add".to_owned(), add)];
    if let Some((step, _)) = &fit {
        steps.push(step.clone());
    }
    let Some(results) = editor.run_batch(&steps) else {
        editor.media.retain(|(key, _)| key != &name);
        editor.ui.record_webcam.error =
            Some(tl!("Could not add the recording to the slide.").to_owned());
        return false;
    };
    if let Some(id) = results
        .first()
        .and_then(|value| value.get("id"))
        .and_then(serde_json::Value::as_str)
    {
        editor.selection.set_many([id.to_owned()]);
    }
    close_record_webcam(editor);
    editor.set_status(tl!("Webcam video added"));
    true
}

/// Unique media key for a webcam take, numbered `webcam-1.mp4`, `webcam-2.mp4`, …
#[cfg(not(target_arch = "wasm32"))]
fn webcam_file_name(existing: &[(String, Arc<[u8]>)]) -> String {
    let mut counter = 1_u32;
    loop {
        let candidate = format!("webcam-{counter}.mp4");
        if !existing.iter().any(|(src, _)| src == &candidate) {
            return candidate;
        }
        counter = counter.saturating_add(1);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn mic_unavailable_note(error: &RecordError) -> String {
    match error {
        RecordError::NoDevice => tl!("No microphone found; recording video only.").to_owned(),
        _ => tl!("Microphone unavailable; recording video only.").to_owned(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn fit_aspect_rect(bounds: Rect, src_w: u32, src_h: u32) -> Rect {
    if src_w == 0 || src_h == 0 || bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return bounds;
    }
    let src_aspect = src_w as f32 / src_h as f32;
    let dst_aspect = bounds.width() / bounds.height();
    let (w, h) = if dst_aspect > src_aspect {
        (bounds.height() * src_aspect, bounds.height())
    } else {
        (bounds.width(), bounds.width() / src_aspect)
    };
    Rect::from_center_size(bounds.center(), vec2(w, h))
}

#[cfg(not(target_arch = "wasm32"))]
fn level_meter(ui: &mut egui::Ui, level: f32, p: &coursecraft_render::Palette) {
    let level = if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (rect, _) = ui.allocate_exact_size(vec2(220.0, 10.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), p.input);
    let width = rect.width() * level;
    if width > 0.0 {
        let fill = Rect::from_min_size(rect.min, vec2(width, rect.height()));
        let colour = if level > 0.9 { p.danger } else { p.accent };
        painter.rect_filled(fill, CornerRadius::same(2), colour);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn mmss(ms: u64) -> String {
    let total_seconds = ms / 1000;
    format!("{}:{:02}", total_seconds / 60, total_seconds % 60)
}

#[cfg(not(target_arch = "wasm32"))]
fn format_byte_size(bytes: usize) -> String {
    if bytes >= 1024 * 1024 {
        craft_i18n::fmt(
            tl!("{mb} MB"),
            &[("mb", &format!("{:.1}", bytes as f64 / (1024.0 * 1024.0)))],
        )
    } else {
        craft_i18n::fmt(
            tl!("{kb} KB"),
            &[("kb", &format!("{:.1}", bytes as f64 / 1024.0))],
        )
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn recording_ms(take: &Recording) -> u64 {
    let per_second = u64::from(take.sample_rate).saturating_mul(u64::from(take.channels));
    if per_second == 0 {
        return 0;
    }
    u64::try_from(take.samples.len())
        .unwrap_or(u64::MAX)
        .saturating_mul(1000)
        / per_second
}
