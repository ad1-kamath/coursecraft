//! Record Narration window (§ M14 step 2).
//!
//! The desktop editor records from the microphone through
//! `coursecraft_playback::record`, previews the take through the ordinary media
//! backend, and adds it as one engine command. The web editor shows the window
//! but cannot record. Everything that touches the microphone is compiled out on
//! wasm.

#[cfg(not(target_arch = "wasm32"))]
use crate::dialog::Action;
use crate::dialog::{Actions, Dialog};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use coursecraft_render::palette;
#[cfg(not(target_arch = "wasm32"))]
use egui::{Button, Color32, CornerRadius, Rect, RichText, Sense, vec2};
use egui::{Id, Key, Modifiers};

#[cfg(not(target_arch = "wasm32"))]
use coursecraft_playback::record::{
    self, RecordError, RecorderBackend, Recording, downmix_to_mono, encode_wav,
};
#[cfg(not(target_arch = "wasm32"))]
use coursecraft_playback::{MediaBackend, MediaKind};

use crate::Editor;

/// Object id used for the take being previewed in the window.
#[cfg(not(target_arch = "wasm32"))]
const PREVIEW_OBJECT: &str = "record-narration-preview";

/// The Record Narration window.
#[derive(Default)]
pub struct RecordNarrationState {
    /// Whether the window is open.
    pub open: bool,
    /// Microphone names from `input_devices()`.
    pub devices: Vec<String>,
    /// The chosen device, or `None` for the system default.
    pub device: Option<String>,
    /// Live recorder while a take is in progress.
    #[cfg(not(target_arch = "wasm32"))]
    pub recorder: Option<Box<dyn RecorderBackend>>,
    /// The finished take, before it is added to the slide.
    #[cfg(not(target_arch = "wasm32"))]
    pub take: Option<Recording>,
    /// The take encoded as a mono WAV, for the size line and playback.
    #[cfg(not(target_arch = "wasm32"))]
    pub wav: Option<Vec<u8>>,
    /// A plain error or notice.
    pub error: Option<String>,
    /// Whether the take is playing.
    pub playing: bool,
    /// Playback backend created while the window is open.
    #[cfg(not(target_arch = "wasm32"))]
    pub player: Option<Box<dyn MediaBackend>>,
}

impl RecordNarrationState {
    /// True when a recording is in progress or a recorded take has not been inserted yet.
    #[must_use]
    pub(crate) fn has_unsaved_take(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.take.is_some() || self.recorder.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }
}

impl Editor {
    /// Open the Record Narration window and refresh the microphone list.
    pub fn open_record_narration(&mut self) {
        if self.ui.master_view {
            self.set_status(tl!("Not available in slide masters"));
            return;
        }
        close_record_narration(self);
        // The notes to read may still be in their field, half typed.
        self.flush_panel_edits();
        self.ui.record_narration = RecordNarrationState {
            open: true,
            ..RecordNarrationState::default()
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.ui.record_narration.devices = record::input_devices();
        }
    }
}

/// Start recording with a backend. Tests inject a fake through this seam.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn start_with(editor: &mut Editor, backend: Box<dyn RecorderBackend>) {
    apply_start(editor, Ok(backend));
}

/// Show the error a failed start would show. Tests use this for `NoDevice`.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn start_with_error(editor: &mut Editor, error: RecordError) {
    apply_start(editor, Err(error));
}

#[cfg(not(target_arch = "wasm32"))]
fn apply_start(editor: &mut Editor, result: Result<Box<dyn RecorderBackend>, RecordError>) {
    let state = &mut editor.ui.record_narration;
    state.error = None;
    state.take = None;
    state.wav = None;
    state.playing = false;
    if let Some(mut player) = state.player.take() {
        player.stop_all();
    }
    match result {
        Ok(backend) => state.recorder = Some(backend),
        Err(error) => state.error = Some(start_error_message(&error)),
    }
}

/// The line shown when the microphone cannot start.
#[cfg(not(target_arch = "wasm32"))]
fn start_error_message(error: &RecordError) -> String {
    match error {
        RecordError::NoDevice => tl!("No microphone found").to_owned(),
        other => other.to_string(),
    }
}

/// Close the window, ending any capture and playback.
pub fn close_record_narration(editor: &mut Editor) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(recorder) = editor.ui.record_narration.recorder.take() {
            let _ = recorder.stop();
        }
        if let Some(mut player) = editor.ui.record_narration.player.take() {
            player.stop_all();
        }
        editor.ui.record_narration.take = None;
        editor.ui.record_narration.wav = None;
    }
    editor.ui.record_narration.open = false;
    editor.ui.record_narration.playing = false;
}

/// Escape closes the window before the canvas sees the key.
pub fn consume_escape(editor: &mut Editor, ctx: &egui::Context) {
    if editor.ui.record_narration.open
        && !egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
    {
        close_record_narration(editor);
    }
}

/// Draw the Record Narration window when it is open.
pub fn show_record_narration_window(editor: &mut Editor, ctx: &egui::Context) {
    if !editor.ui.record_narration.open {
        return;
    }

    let mut open = true;
    let mut close = false;
    Dialog::new(
        tl!("Record narration"),
        Id::unique(("record_narration_dialog", 0_u64)),
    )
    .width(crate::dialog::DIALOG_MEDIUM)
    .open(&mut open)
    .show_with_footer(ctx, |dialog| {
        #[cfg(not(target_arch = "wasm32"))]
        {
            dialog.body(|ui| desktop_contents(editor, ui));
            let state = &editor.ui.record_narration;
            let has_take = state.recorder.is_none() && state.take.is_some();
            match dialog.actions(Actions::new().cancel(tl!("Cancel")).primary_enabled(
                tl!("Use recording"),
                has_take,
                tl!("Record something first"),
            )) {
                Some(Action::Primary) => close = use_take(editor),
                Some(_) => close = true,
                None => {}
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            dialog.body(|ui| ui.label(tl!("Recording works in the desktop app.")));
            close = dialog.actions(Actions::close()).is_some();
        }
    });

    if !open || close {
        close_record_narration(editor);
    }

    #[cfg(not(target_arch = "wasm32"))]
    if editor.ui.record_narration.open
        && (editor.ui.record_narration.recorder.is_some() || editor.ui.record_narration.playing)
    {
        ctx.request_repaint();
    }
}

/// How tall the notes may grow before they scroll.
#[cfg(not(target_arch = "wasm32"))]
const NOTES_HEIGHT: f32 = 220.0;

/// The slide's notes, large enough to read aloud from while recording.
#[cfg(not(target_arch = "wasm32"))]
fn notes_to_read(editor: &Editor, ui: &mut egui::Ui) {
    let p = palette(ui.ctx());
    let slide = editor.session.course.slide(&editor.selection.slide);
    let notes = slide.map_or("", |slide| slide.notes.trim());
    if notes.is_empty() {
        ui.label(
            RichText::new(tl!(
                "This slide has no notes. Text written in its notes shows here, to read while recording."
            ))
            .size(coursecraft_render::SIZE_SMALL)
            .color(p.text_secondary),
        );
    } else {
        ui.label(RichText::new(tl!("Notes")).color(p.text_secondary));
        egui::Frame::new()
            .fill(p.input)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("record_narration_notes")
                    .max_height(NOTES_HEIGHT)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(notes).size(16.0)).wrap());
                    });
            });
    }
    ui.add_space(8.0);
}

#[cfg(not(target_arch = "wasm32"))]
fn desktop_contents(editor: &mut Editor, ui: &mut egui::Ui) {
    notes_to_read(editor, ui);
    let p = palette(ui.ctx());
    let mut start = false;
    let mut stop = false;
    let mut play = false;
    let mut stop_playback = false;
    let mut rerecord = false;
    let mut choose_device: Option<Option<String>> = None;

    {
        let state = &mut editor.ui.record_narration;

        if let Some(player) = state.player.as_mut()
            && player
                .take_ended()
                .iter()
                .any(|object| object == PREVIEW_OBJECT)
        {
            state.playing = false;
        }

        crate::dialog::Form::new(ui, &[tl!("Microphone")]).row(
            ui,
            tl!("Microphone"),
            |ui, width| {
                let selected = state
                    .device
                    .as_deref()
                    .unwrap_or_else(|| tl!("Default"))
                    .to_owned();
                crate::widgets::styled_combo(ui, "record_narration_device", width)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(state.device.is_none(), tl!("Default"))
                            .clicked()
                        {
                            choose_device = Some(None);
                        }
                        for name in &state.devices {
                            if ui
                                .selectable_label(
                                    state.device.as_deref() == Some(name.as_str()),
                                    name,
                                )
                                .clicked()
                            {
                                choose_device = Some(Some(name.clone()));
                            }
                        }
                    });
            },
        );
        ui.add_space(6.0);

        if state.recorder.is_some() {
            if let Some(recorder) = state.recorder.as_ref() {
                level_meter(ui, recorder.level(), &p);
                ui.label(RichText::new(mmss(recorder.elapsed_ms())).monospace());
            }
            ui.add_space(4.0);
            if ui.button(tl!("Stop")).clicked() {
                stop = true;
            }
        } else if let Some(take) = &state.take {
            let take_label =
                craft_i18n::fmt(tl!("Take: {time}"), &[("time", &mmss(recording_ms(take)))]);
            ui.label(RichText::new(take_label).strong());
            let size = state.wav.as_ref().map_or(0, Vec::len);
            let kb_label = craft_i18n::fmt(
                tl!("{kb} KB"),
                &[("kb", &format!("{:.1}", size as f64 / 1024.0))],
            );
            ui.label(
                RichText::new(kb_label)
                    .size(coursecraft_render::SIZE_SMALL)
                    .color(p.text_secondary),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if state.playing {
                    if ui.button(tl!("Stop playback")).clicked() {
                        stop_playback = true;
                    }
                } else if ui.button(tl!("Play")).clicked() {
                    play = true;
                }
                if ui.button(tl!("Re-record")).clicked() {
                    rerecord = true;
                }
            });
        } else {
            if state.devices.is_empty() {
                ui.label(
                    RichText::new(tl!(
                        "No microphone detected. Connect a microphone and reopen this window."
                    ))
                    .size(coursecraft_render::SIZE_SMALL)
                    .color(p.warning),
                );
                ui.add_space(4.0);
            }
            ui.label(
                RichText::new(tl!(
                    "Records from the microphone into this slide as narration."
                ))
                .color(p.text_secondary),
            );
            ui.add_space(6.0);
            // The danger token is light in the dark theme, so pick the label
            // ink (white or the app background) with the better contrast.
            let record_ink = if coursecraft_render::contrast_ratio(Color32::WHITE, p.danger)
                >= coursecraft_render::contrast_ratio(p.app, p.danger)
            {
                Color32::WHITE
            } else {
                p.app
            };
            let record = Button::new(RichText::new(tl!("Record")).color(record_ink)).fill(p.danger);
            if ui.add(record).clicked() {
                start = true;
            }
        }

        if let Some(error) = &state.error {
            ui.add_space(6.0);
            ui.colored_label(p.danger, error);
        }
    }

    if let Some(device) = choose_device {
        editor.ui.record_narration.device = device;
    }
    if start {
        let device = editor.ui.record_narration.device.clone();
        let result = record::Recorder::start(device.as_deref());
        apply_start(editor, result);
    }
    if stop {
        stop_take(editor);
    }
    if play {
        play_take(editor);
    }
    if stop_playback {
        stop_take_playback(editor);
    }
    if rerecord {
        stop_take_playback(editor);
        let state = &mut editor.ui.record_narration;
        state.take = None;
        state.wav = None;
        state.error = None;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn stop_take(editor: &mut Editor) {
    let Some(recorder) = editor.ui.record_narration.recorder.take() else {
        return;
    };
    match recorder.stop() {
        Ok(recording) => {
            let wav = encode_wav(&downmix_to_mono(&recording));
            let state = &mut editor.ui.record_narration;
            state.take = Some(recording);
            state.wav = Some(wav);
            state.error = None;
            state.playing = false;
        }
        Err(error) => {
            let state = &mut editor.ui.record_narration;
            state.take = None;
            state.wav = None;
            state.error = Some(start_error_message(&error));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn play_take(editor: &mut Editor) {
    let state = &mut editor.ui.record_narration;
    let Some(wav) = state.wav.clone() else {
        return;
    };
    let player = state
        .player
        .get_or_insert_with(coursecraft_playback::create_default_backend);
    player.play(
        PREVIEW_OBJECT,
        "narration-preview.wav",
        MediaKind::Audio,
        Arc::from(wav),
    );
    state.playing = true;
}

#[cfg(not(target_arch = "wasm32"))]
fn stop_take_playback(editor: &mut Editor) {
    let state = &mut editor.ui.record_narration;
    if let Some(player) = state.player.as_mut() {
        player.stop_all();
    }
    state.playing = false;
}

#[cfg(not(target_arch = "wasm32"))]
fn use_take(editor: &mut Editor) -> bool {
    if editor.ui.master_view {
        editor.set_status(tl!("Not available in slide masters"));
        return false;
    }
    let slide = editor.selection.slide.clone();
    if slide.is_empty() || editor.session.course.slide(&slide).is_none() {
        editor.set_status(tl!("Select a slide first"));
        return false;
    }
    let wav = if let Some(wav) = editor.ui.record_narration.wav.clone() {
        wav
    } else {
        let Some(take) = editor.ui.record_narration.take.clone() else {
            return false;
        };
        encode_wav(&downmix_to_mono(&take))
    };
    if wav.is_empty() {
        editor.ui.record_narration.error = Some(tl!("Could not encode the recording.").to_owned());
        return false;
    }
    if editor
        .add_narration_audio_with_extension(&slide, &wav, "wav")
        .is_none()
    {
        editor.ui.record_narration.error =
            Some(tl!("Could not add the recording to the slide.").to_owned());
        return false;
    }
    editor.set_status(tl!("Narration added"));
    true
}

#[cfg(not(target_arch = "wasm32"))]
fn level_meter(ui: &mut egui::Ui, level: f32, p: &coursecraft_render::Palette) {
    let level = if level.is_finite() {
        level.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (rect, _) = ui.allocate_exact_size(vec2(240.0, 10.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), p.input);
    let width = rect.width() * level;
    if width > 0.0 {
        let fill = Rect::from_min_size(rect.min, vec2(width, rect.height()));
        let colour = if level > 0.9 { p.danger } else { p.accent };
        painter.rect_filled(fill, CornerRadius::same(2), colour);
    }
}

/// Format milliseconds as `m:ss`.
#[cfg(not(target_arch = "wasm32"))]
fn mmss(ms: u64) -> String {
    let total_seconds = ms / 1000;
    format!("{}:{:02}", total_seconds / 60, total_seconds % 60)
}

/// Length of a take in milliseconds.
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
