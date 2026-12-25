//! The "This computer" source of the Narration from Text window.
//!
//! The voices already installed in the operating system make a plain, robotic
//! narration with no account and no internet. This module owns the state, the
//! voice list, the per-platform licence line and the settings row. It never
//! runs a process or calls an operating-system API: the desktop app lists the
//! voices and makes the audio, and answers through
//! [`Editor::set_system_voices_result`] and the ordinary speech result.

use coursecraft_ai::MAX_SPEECH_CHARS;
use coursecraft_render::{Icon, SIZE_SMALL, palette};
use egui::{RichText, TextEdit};

use crate::{AiPurpose, Editor, EditorRequest, SpeechSource};

/// Most voices the window keeps, so a hostile list cannot grow the state.
pub const MAX_SYSTEM_VOICES: usize = 1_000;

/// One voice installed on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemVoice {
    /// What the app passes to the speech program to select the voice.
    pub id: String,
    /// The name shown in the list.
    pub label: String,
    /// The language and region, such as `en_US`. May be empty.
    pub locale: String,
}

/// The operating system the licence line is written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoicePlatform {
    /// macOS, voices run through the built-in `say` program.
    Mac,
    /// Windows, voices run through System.Speech.
    Windows,
    /// Linux, voices run through `espeak-ng`.
    Linux,
}

impl VoicePlatform {
    /// The platform this build runs on.
    #[must_use]
    pub fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// The voice list and the author's choice.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SystemVoicesState {
    /// Voices found on this computer.
    pub voices: Vec<SystemVoice>,
    /// The list request has finished (successfully or not).
    pub loaded: bool,
    /// The list request is in flight.
    pub running: bool,
    /// Why the voices are unavailable, as a plain sentence.
    pub error: Option<String>,
    /// The chosen voice's id. Empty until one is chosen or found.
    pub selected: String,
    /// Filter text above the list.
    pub filter: String,
}

impl SystemVoicesState {
    /// The chosen voice, when it is in the list.
    #[must_use]
    pub fn selected_voice(&self) -> Option<&SystemVoice> {
        self.voices.iter().find(|voice| voice.id == self.selected)
    }

    /// The text shown in the closed voice picker.
    #[must_use]
    pub fn selected_label(&self) -> String {
        match self.selected_voice() {
            Some(voice) => voice.label.clone(),
            None if self.selected.is_empty() => String::new(),
            None => self.selected.clone(),
        }
    }
}

/// The sources the segmented control offers. The web editor has no way to save
/// the browser's speech to a file, so it does not offer "This computer".
#[must_use]
pub fn offered_sources(web: bool) -> Vec<SpeechSource> {
    SpeechSource::ALL
        .iter()
        .copied()
        .filter(|source| {
            !(web && matches!(source, SpeechSource::ThisComputer | SpeechSource::Kokoro))
        })
        .collect()
}

/// The "Commercial use" line shown under the source control.
#[must_use]
pub fn commercial_use_line(source: SpeechSource, platform: VoicePlatform) -> String {
    match source {
        SpeechSource::AiProvider => {
            crate::tl!("Commercial use: Depends on your provider's terms").to_string()
        }
        SpeechSource::ElevenLabs => {
            crate::tl!("Commercial use: Depends on your ElevenLabs plan").to_string()
        }
        SpeechSource::Kokoro => crate::tl!("Commercial use: Yes").to_string(),
        SpeechSource::ThisComputer => match platform {
            VoicePlatform::Mac => crate::tl!(
                "Commercial use: No — Apple allows system voices for personal, non-commercial \
                 use only"
            )
            .to_string(),
            VoicePlatform::Windows => {
                crate::tl!("Commercial use: Check Microsoft's terms before publishing").to_string()
            }
            VoicePlatform::Linux => crate::tl!("Commercial use: Yes").to_string(),
        },
    }
}

/// Why Generate is unavailable for "This computer", or `None` when it is ready.
#[must_use]
pub fn generate_problem(editor: &Editor, characters: usize) -> Option<String> {
    let state = &editor.ui.system_voices;
    if let Some(error) = &state.error {
        return Some(error.clone());
    }
    if !state.loaded || state.running {
        return Some(crate::tl!("Looking for the voices on this computer…").to_string());
    }
    if state.voices.is_empty() {
        return Some(crate::tl!("No voices are installed on this computer.").to_string());
    }
    if state.selected_voice().is_none() {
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

/// Ask the app for the voice list, once per window unless refreshed.
pub fn request_voices(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    let state = &mut editor.ui.system_voices;
    if state.running {
        return;
    }
    state.running = true;
    state.error = None;
    requests.push(EditorRequest::ListSystemVoices);
}

/// Start making audio with the chosen voice.
pub fn start_speech(editor: &mut Editor, requests: &mut Vec<EditorRequest>) -> bool {
    let characters = editor.ui.speech.text.chars().count();
    if let Some(problem) = generate_problem(editor, characters) {
        editor.ui.speech.error = Some(problem);
        return false;
    }
    let voice = editor.ui.system_voices.selected.clone();
    let purpose = AiPurpose::Speech {
        slide: editor.ui.speech.slide.clone(),
    };
    editor.ui.speech.course_epoch = editor.course_epoch;
    editor.ui.speech.phase = crate::audio_ai::AudioPhase::Running;
    requests.push(EditorRequest::SpeakWithSystemVoice {
        purpose,
        text: editor.ui.speech.text.clone(),
        voice,
    });
    true
}

impl Editor {
    /// Set the remembered voice from the app at start-up.
    pub fn set_system_voice(&mut self, voice: &str) {
        self.ui.system_voices.selected = voice.trim().to_string();
    }

    /// Hand the finished voice list (or a plain reason there is none) to the window.
    pub fn set_system_voices_result(&mut self, result: Result<Vec<SystemVoice>, String>) {
        let state = &mut self.ui.system_voices;
        state.running = false;
        state.loaded = true;
        match result {
            Ok(mut voices) => {
                voices.truncate(MAX_SYSTEM_VOICES);
                voices.sort_by(|a, b| {
                    a.label
                        .to_lowercase()
                        .cmp(&b.label.to_lowercase())
                        .then_with(|| a.id.cmp(&b.id))
                });
                state.voices = voices;
                state.error = None;
                if state.selected_voice().is_none() {
                    // Prefer an English voice, else the first one.
                    let pick = state
                        .voices
                        .iter()
                        .find(|voice| voice.locale.to_lowercase().starts_with("en"))
                        .or_else(|| state.voices.first())
                        .map(|voice| voice.id.clone());
                    state.selected = pick.unwrap_or_default();
                }
            }
            Err(message) => {
                state.voices.clear();
                state.error = Some(message);
            }
        }
    }
}

/// Draw the voice row for "This computer". Sets `voice_selected` when the
/// author picks another voice and `refresh` when they ask for a new list.
pub fn show_settings(
    ui: &mut egui::Ui,
    editor: &mut Editor,
    voice_selected: &mut Option<String>,
    refresh: &mut bool,
) {
    let p = palette(ui.ctx());
    let state = &mut editor.ui.system_voices;
    if let Some(error) = &state.error {
        ui.label(RichText::new(error).color(p.danger));
    }
    if state.voices.len() > 12 {
        ui.horizontal(|ui| {
            ui.label(crate::tl!("Filter"));
            crate::widgets::text_field(
                ui,
                TextEdit::singleline(&mut state.filter)
                    .align(egui::Align2::LEFT_CENTER)
                    .id_salt("system_voice_filter")
                    .hint_text(crate::tl!("Filter voices"))
                    .desired_width(220.0),
            );
        });
    }
    let filter = state.filter.trim().to_lowercase();
    let shown: Vec<(String, String)> = state
        .voices
        .iter()
        .filter(|voice| {
            filter.is_empty()
                || voice.label.to_lowercase().contains(&filter)
                || voice.locale.to_lowercase().contains(&filter)
        })
        .map(|voice| {
            let label = if voice.locale.is_empty() {
                voice.label.clone()
            } else {
                format!("{} · {}", voice.label, voice.locale)
            };
            (voice.id.clone(), label)
        })
        .collect();
    ui.horizontal(|ui| {
        ui.label(crate::tl!("Voice"));
        let selected = state.selected_label();
        crate::widgets::styled_combo(ui, "system_voice", 260.0)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for (id, label) in &shown {
                    let is_selected = *id == state.selected;
                    if ui.selectable_label(is_selected, label).clicked() && !is_selected {
                        *voice_selected = Some(id.clone());
                    }
                }
            });
        if crate::widgets::icon_button(ui, Icon::ArrowClockwise, crate::tl!("Refresh voices"))
            .clicked()
        {
            *refresh = true;
        }
    });
    ui.label(
        RichText::new(
            crate::tl!("Best for drafts. For published courses use a voice you have rights to.")
                .to_string(),
        )
        .size(SIZE_SMALL)
        .color(p.text_tertiary),
    );
    ui.add_space(8.0);
}
