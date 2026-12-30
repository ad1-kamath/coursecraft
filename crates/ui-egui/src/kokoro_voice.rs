//! The "Kokoro (offline)" source of the Narration from Text window.
//!
//! Kokoro is a free, natural-sounding voice that runs on this computer. It is
//! not part of the installer: the author clicks Download once (about 330 MB)
//! and the app keeps the files. This module owns the state and the card the
//! window draws; it never touches the network or the disk. The desktop app
//! checks, downloads and removes the files and makes the audio, and answers
//! through the `set_kokoro_*` methods and the ordinary speech result.

use coursecraft_ai::MAX_SPEECH_CHARS;
use coursecraft_render::{SIZE_SMALL, palette};
use egui::RichText;

use crate::{AiPurpose, Editor, EditorRequest};

/// The model page the card links to.
pub const MODEL_PAGE_URL: &str = "https://huggingface.co/hexgrad/Kokoro-82M";

/// Slowest and fastest speed the slider offers.
pub const SPEED_RANGE: std::ops::RangeInclusive<f32> = 0.6..=1.4;

/// Most voices the window keeps.
pub const MAX_KOKORO_VOICES: usize = 100;

/// Whether the voice files are on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum KokoroInstall {
    /// Not asked yet.
    #[default]
    Unknown,
    /// Not downloaded. `partial` bytes from an earlier, stopped download are
    /// kept, so the next click resumes.
    Missing {
        /// Bytes already on disk from a stopped download.
        partial: u64,
    },
    /// Downloading now.
    Downloading {
        /// Bytes in place.
        done: u64,
        /// Bytes in all.
        total: u64,
    },
    /// Ready to use.
    Ready,
}

/// One voice in the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KokoroVoiceChoice {
    /// The id the app passes to the engine.
    pub id: String,
    /// The name shown.
    pub label: String,
    /// The model card's grade for the voice.
    pub grade: String,
}

/// The window's Kokoro state.
#[derive(Debug, Clone, PartialEq)]
pub struct KokoroState {
    /// Installed or not.
    pub install: KokoroInstall,
    /// The check request is in flight.
    pub checking: bool,
    /// Voices the app found.
    pub voices: Vec<KokoroVoiceChoice>,
    /// The chosen voice id.
    pub voice: String,
    /// Speed, 1.0 is normal.
    pub speed: f32,
    /// A plain sentence about the last download or remove.
    pub error: Option<String>,
    /// Generation progress: chunks done and chunks in all.
    pub progress: Option<(usize, usize)>,
    /// The Remove button asked "are you sure".
    pub confirm_remove: bool,
}

impl Default for KokoroState {
    fn default() -> Self {
        Self {
            install: KokoroInstall::Unknown,
            checking: false,
            voices: Vec::new(),
            voice: String::new(),
            speed: 1.0,
            error: None,
            progress: None,
            confirm_remove: false,
        }
    }
}

/// What the author clicked this frame.
#[derive(Debug, Default)]
pub struct KokoroActions {
    /// Download.
    pub download: bool,
    /// Cancel the download.
    pub cancel_download: bool,
    /// Remove the files.
    pub remove: bool,
    /// A new voice id.
    pub voice: Option<String>,
    /// The speed changed and the slider was released.
    pub speed_committed: bool,
}

/// Megabytes for display, rounded.
#[must_use]
pub fn megabytes(bytes: u64) -> u64 {
    (bytes + 500_000) / 1_000_000
}

/// Why Generate is unavailable for Kokoro, or `None` when it is ready.
#[must_use]
pub fn generate_problem(editor: &Editor, characters: usize) -> Option<String> {
    let state = &editor.ui.kokoro;
    if state.install != KokoroInstall::Ready {
        return Some(crate::tl!("Download the Kokoro voice first.").to_string());
    }
    if !state.voices.iter().any(|v| v.id == state.voice) {
        return Some(crate::tl!("Choose a voice.").to_string());
    }
    if editor.ui.speech.text.trim().is_empty() {
        return Some(crate::tl!("Type the words to speak.").to_string());
    }
    if characters > MAX_SPEECH_CHARS {
        return Some(crate::tl!("Shorten the text to fit the character limit").to_string());
    }
    None
}

/// Start making audio with Kokoro.
pub fn start_speech(editor: &mut Editor, requests: &mut Vec<EditorRequest>) -> bool {
    let characters = editor.ui.speech.text.chars().count();
    if let Some(problem) = generate_problem(editor, characters) {
        editor.ui.speech.error = Some(problem);
        return false;
    }
    let purpose = AiPurpose::Speech {
        slide: editor.ui.speech.slide.clone(),
    };
    editor.ui.speech.course_epoch = editor.course_epoch;
    editor.ui.speech.phase = crate::audio_ai::AudioPhase::Running;
    editor.ui.kokoro.progress = None;
    requests.push(EditorRequest::SpeakWithKokoro {
        purpose,
        text: editor.ui.speech.text.clone(),
        voice: editor.ui.kokoro.voice.clone(),
        speed: editor.ui.kokoro.speed,
    });
    true
}

/// Ask the app whether the files are there, once.
pub fn request_check(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    let state = &mut editor.ui.kokoro;
    if state.checking || state.install != KokoroInstall::Unknown {
        return;
    }
    state.checking = true;
    requests.push(EditorRequest::KokoroCheck);
}

impl Editor {
    /// Set the remembered voice and speed from the app at start-up.
    pub fn set_kokoro_settings(&mut self, voice: &str, speed: f32) {
        self.ui.kokoro.voice = voice.trim().to_string();
        self.ui.kokoro.speed = if speed.is_finite() {
            speed.clamp(*SPEED_RANGE.start(), *SPEED_RANGE.end())
        } else {
            1.0
        };
    }

    /// Hand the install state (and the voices when ready) to the window.
    pub fn set_kokoro_status(
        &mut self,
        install: KokoroInstall,
        mut voices: Vec<KokoroVoiceChoice>,
    ) {
        let state = &mut self.ui.kokoro;
        state.checking = false;
        state.confirm_remove = false;
        voices.truncate(MAX_KOKORO_VOICES);
        if install == KokoroInstall::Ready {
            if !voices.iter().any(|v| v.id == state.voice) {
                state.voice = voices.first().map(|v| v.id.clone()).unwrap_or_default();
            }
            state.voices = voices;
        } else {
            state.voices.clear();
        }
        state.install = install;
    }

    /// Update the download bar.
    pub fn set_kokoro_download_progress(&mut self, done: u64, total: u64) {
        self.ui.kokoro.install = KokoroInstall::Downloading { done, total };
    }

    /// Show why a download or remove failed (a plain sentence).
    pub fn set_kokoro_error(&mut self, message: Option<String>) {
        self.ui.kokoro.error = message;
    }

    /// Update the generation progress (chunks done, chunks in all).
    pub fn set_kokoro_progress(&mut self, progress: Option<(usize, usize)>) {
        self.ui.kokoro.progress = progress;
    }

    /// True while the voice is being downloaded.
    #[must_use]
    pub fn kokoro_downloading(&self) -> bool {
        matches!(self.ui.kokoro.install, KokoroInstall::Downloading { .. })
    }
}

/// Draw the Kokoro card or settings. Returns `true` when the rest of the
/// window (text box, Generate) should be drawn.
pub fn show_settings(ui: &mut egui::Ui, editor: &mut Editor, actions: &mut KokoroActions) -> bool {
    let p = palette(ui.ctx());
    let busy = editor.ui.speech.is_running();
    let (install, error) = (
        editor.ui.kokoro.install.clone(),
        editor.ui.kokoro.error.clone(),
    );
    if let Some(error) = &error {
        ui.label(RichText::new(error).color(p.danger));
    }
    match install {
        KokoroInstall::Unknown => {
            ui.label(
                RichText::new(crate::tl!("Looking for the Kokoro voice…").to_string())
                    .color(p.text_secondary),
            );
            false
        }
        KokoroInstall::Missing { partial } => {
            show_card(ui);
            ui.add_space(8.0);
            let label = if partial > 0 {
                crate::tl!("Resume download of the Kokoro voice (about 330 MB)").to_string()
            } else {
                crate::tl!("Download Kokoro voice (about 330 MB)").to_string()
            };
            if crate::primary_button(ui, &label).clicked() {
                actions.download = true;
            }
            ui.label(
                RichText::new(
                    crate::tl!(
                        "Downloads once from huggingface.co and is kept on this computer. Nothing is sent \
                         except the request for the files."
                    )
                    .to_string(),
                )
                .size(SIZE_SMALL)
                .color(p.text_tertiary),
            );
            false
        }
        KokoroInstall::Downloading { done, total } => {
            show_card(ui);
            ui.add_space(8.0);
            let fraction = if total == 0 {
                0.0
            } else {
                (done as f32 / total as f32).clamp(0.0, 1.0)
            };
            ui.add(egui::ProgressBar::new(fraction).text(craft_i18n::fmt(
                crate::tl!("{done} of {total} MB"),
                &[
                    ("done", &megabytes(done).to_string()),
                    ("total", &megabytes(total).to_string()),
                ],
            )));
            if ui.button(crate::tl!("Cancel download")).clicked() {
                actions.cancel_download = true;
            }
            false
        }
        KokoroInstall::Ready => {
            ui.label(
                RichText::new(crate::tl!("Kokoro-82M · Apache 2.0").to_string())
                    .size(SIZE_SMALL)
                    .color(p.text_tertiary),
            );
            show_voice_row(ui, editor, actions);
            ui.horizontal(|ui| {
                let confirming = editor.ui.kokoro.confirm_remove;
                if confirming {
                    ui.label(crate::tl!("Delete the Kokoro voice files (about 330 MB)?"));
                    if ui
                        .add_enabled(!busy, egui::Button::new(crate::tl!("Delete")))
                        .on_disabled_hover_text(crate::tl!("Wait for the audio to finish first"))
                        .clicked()
                    {
                        actions.remove = true;
                    }
                    if ui.button(crate::tl!("Keep")).clicked() {
                        editor.ui.kokoro.confirm_remove = false;
                    }
                } else if ui
                    .add_enabled(!busy, egui::Button::new(crate::tl!("Remove voice files")))
                    .on_disabled_hover_text(crate::tl!("Wait for the audio to finish first"))
                    .clicked()
                {
                    editor.ui.kokoro.confirm_remove = true;
                }
            });
            ui.add_space(6.0);
            true
        }
    }
}

fn show_card(ui: &mut egui::Ui) {
    let p = palette(ui.ctx());
    ui.label(
        RichText::new(crate::tl!("Kokoro-82M · Apache 2.0 · Commercial use: Yes").to_string())
            .strong(),
    );
    ui.label(
        RichText::new(
            crate::tl!(
                "A free, natural-sounding voice that runs on this computer, with no account and no internet \
                 once downloaded. It makes audio slower than real time."
            )
            .to_string(),
        )
        .size(SIZE_SMALL)
        .color(p.text_secondary),
    );
    ui.label(
        RichText::new(
            crate::tl!(
                "The following CC BY audio was part of the dataset used to train Kokoro v1.0: Koniwa tnc \
                 (CC BY 3.0) and SIWIS (CC BY 4.0)."
            )
            .to_string(),
        )
        .size(SIZE_SMALL)
        .color(p.text_tertiary),
    );
    ui.hyperlink_to(crate::tl!("Kokoro-82M model page"), MODEL_PAGE_URL);
}

fn show_voice_row(ui: &mut egui::Ui, editor: &mut Editor, actions: &mut KokoroActions) {
    let state = &mut editor.ui.kokoro;
    ui.horizontal(|ui| {
        ui.label(crate::tl!("Voice"));
        let selected = state
            .voices
            .iter()
            .find(|v| v.id == state.voice)
            .map(|v| format!("{} · {}", v.label, v.grade))
            .unwrap_or_default();
        crate::widgets::styled_combo(ui, "kokoro_voice", 260.0)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for voice in &state.voices {
                    let is_selected = voice.id == state.voice;
                    let label = format!("{} · {}", voice.label, voice.grade);
                    if ui.selectable_label(is_selected, label).clicked() && !is_selected {
                        actions.voice = Some(voice.id.clone());
                    }
                }
            });
    });
    ui.horizontal(|ui| {
        ui.label(crate::tl!("Speed"));
        let response = crate::widgets::with_slider_rail(ui, |ui| {
            ui.add(
                egui::Slider::new(&mut state.speed, SPEED_RANGE)
                    .step_by(0.05)
                    .custom_formatter(|v, _| format!("{v:.2}×")),
            )
        });
        if response.drag_stopped() || (response.changed() && !response.dragged()) {
            actions.speed_committed = true;
        }
    });
}

/// Turn the author's clicks into requests and state changes.
pub fn apply_actions(
    editor: &mut Editor,
    actions: KokoroActions,
    requests: &mut Vec<EditorRequest>,
) {
    if actions.download {
        editor.ui.kokoro.error = None;
        editor.set_kokoro_download_progress(0, 0);
        requests.push(EditorRequest::KokoroDownload);
    }
    if actions.cancel_download {
        requests.push(EditorRequest::KokoroCancelDownload);
    }
    if actions.remove {
        requests.push(EditorRequest::KokoroRemove);
    }
    let voice_picked = actions.voice.is_some();
    if let Some(id) = actions.voice {
        editor.ui.kokoro.voice = id;
    }
    if actions.speed_committed || voice_picked {
        requests.push(EditorRequest::SaveKokoroSettings {
            voice: editor.ui.kokoro.voice.clone(),
            speed: editor.ui.kokoro.speed,
        });
    }
    request_check(editor, requests);
}

/// The line shown while audio is being made.
#[must_use]
pub fn running_label(editor: &Editor, source: crate::SpeechSource) -> String {
    match editor.ui.kokoro.progress {
        Some((done, total)) if source == crate::SpeechSource::Kokoro && total > 0 => {
            craft_i18n::fmt(
                crate::tl!("Making audio… part {done} of {total}"),
                &[
                    ("done", &(done + 1).min(total).to_string()),
                    ("total", &total.to_string()),
                ],
            )
            .to_string()
        }
        _ => "Making audio…".to_string(),
    }
}
