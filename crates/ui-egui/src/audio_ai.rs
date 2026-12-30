//! Captions from audio and narration from text (§ M9 step 6).
//!
//! Both windows send one request at a time through the app's `AiClient`. The
//! request and response code lives in `coursecraft-ai`; this module only shows
//! what will be sent and reviews the answer. Nothing changes until the author
//! presses `Use these captions` or `Add to slide`, and each of those is one
//! ordinary engine command, so one undo reverses it.
//!
//! A binary answer never goes through text: speech is kept as bytes until it is
//! stored as an ordinary MP3 in the media library.

use crate::dialog::{Action, Actions, Dialog, Form};
use std::collections::VecDeque;
use std::sync::Arc;

use coursecraft_ai::{
    AiConfig, AiReply, MAX_AUDIO_UPLOAD, MAX_SPEECH_CHARS, check_audio_config, endpoint_host,
    endpoint_is_local,
};
use coursecraft_media::parse_webvtt;
use coursecraft_playback::{MediaBackend, MediaKind};
use coursecraft_render::{Icon, SIZE_BODY, SIZE_SMALL, palette};
use egui::{Button, Id, RichText, TextEdit};

use crate::elevenlabs::{
    SpeechSource, commit_pasted_voice as commit_pasted_elevenlabs_voice,
    push_save as push_elevenlabs_save, request_models as request_elevenlabs_models,
    request_voices as request_elevenlabs_voices,
};
use crate::system_voice::{self, VoicePlatform};
use crate::{AiPurpose, Editor, EditorRequest};

/// Where an audio request has got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioPhase {
    /// Waiting for the author.
    #[default]
    Idle,
    /// One request is in flight.
    Running,
    /// An answer is ready to review.
    Ready,
}

/// The Captions from Audio window.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CaptionsState {
    /// Whether the window is open.
    pub open: bool,
    /// The slide that owns the object.
    pub slide: String,
    /// The audio or video object.
    pub object: String,
    /// The media key, shown in the consent line and used for the VTT name.
    pub file_name: String,
    /// Size of the file in bytes.
    pub size: usize,
    /// Request state.
    pub phase: AudioPhase,
    /// The answer, once it parsed as timed captions.
    pub vtt: Option<String>,
    /// Number of cues in the answer.
    pub cue_count: usize,
    /// The first few cue texts, for the read-only preview.
    pub preview: Vec<String>,
    /// Whether the object already had captions when the window opened.
    pub had_captions: bool,
    /// A plain error or notice.
    pub error: Option<String>,
    /// Editor course epoch when the request started.
    pub course_epoch: u64,
}

impl CaptionsState {
    /// True while a request is in flight.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.phase == AudioPhase::Running
    }
}

/// Object id used for the narration audio being previewed in the window.
const PREVIEW_OBJECT: &str = "speech-narration-preview";

/// The Narration from Text window.
#[derive(Default)]
pub struct SpeechState {
    /// Whether the window is open.
    pub open: bool,
    /// The slide the audio will be added to.
    pub slide: String,
    /// The narration this audio replaces; none adds a new one.
    pub object: Option<String>,
    /// The voice of the AI provider to use instead of the one in AI Settings.
    pub ai_voice: Option<String>,
    /// What the audio is being made with, kept with the clip.
    pub made_with: Option<coursecraft_course::Narration>,
    /// The editable text.
    pub text: String,
    /// Request state.
    pub phase: AudioPhase,
    /// The MP3 answer, as raw bytes.
    pub mp3: Option<Vec<u8>>,
    /// Transcript sidecar bytes carried with timed local speech, if any.
    pub transcript_json: Option<Vec<u8>>,
    /// A plain error or notice.
    pub error: Option<String>,
    /// Whether the generated audio is playing.
    pub playing: bool,
    /// Finished chunks (WAV bytes) of a running Kokoro narration, in
    /// order, waiting to be previewed while the rest is made.
    pub preview_chunks: VecDeque<Vec<u8>>,
    /// The author stopped the chunk preview for this run; no more
    /// chunks start playing until the next Generate.
    pub preview_suppressed: bool,
    /// Playback backend created while the window is open.
    pub player: Option<Box<dyn MediaBackend>>,
    /// Editor course epoch when the request started.
    pub course_epoch: u64,
}

impl SpeechState {
    /// True while a request is in flight.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.phase == AudioPhase::Running
    }
}

/// Why a command that opens an audio window is disabled.
pub(crate) const AUDIO_WINDOW_OPEN: &str = "Close the audio window that is open first";

/// Draw rows that open an audio window, disabled with the reason while one is open.
pub(crate) fn while_no_audio_window<R>(
    ui: &mut egui::Ui,
    audio_window_open: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    if audio_window_open {
        let shown = ui.add_enabled_ui(false, add);
        shown
            .response
            .on_disabled_hover_text(crate::tl!(AUDIO_WINDOW_OPEN));
        shown.inner
    } else {
        add(ui)
    }
}

impl Editor {
    /// Offer one finished chunk of the running Kokoro narration to the
    /// preview player. Chunks are only kept while a narration is being
    /// made and the author has not stopped the preview; stale chunks
    /// from a finished or cancelled run are dropped.
    pub fn queue_speech_preview_chunk(&mut self, bytes: Vec<u8>) {
        let state = &mut self.ui.speech;
        if !state.open
            || state.phase != AudioPhase::Running
            || state.preview_suppressed
            || bytes.is_empty()
            || state.preview_chunks.len() >= 1024
        {
            return;
        }
        state.preview_chunks.push_back(bytes);
    }

    /// Open the caption window for an audio or video object.
    ///
    /// Returns false when the object is not media, its file is missing, or the
    /// file is over the upload limit (the inspector hides the button then).
    pub fn open_captions_dialog(&mut self, slide_id: &str, object_id: &str) -> bool {
        if self.ui.captions.is_running() || self.ui.master_view {
            return false;
        }
        let Some(slide) = self.session.course.slide(slide_id) else {
            return false;
        };
        let Some((object, _)) = slide.object(object_id) else {
            return false;
        };
        let (src, captions) = match &object.kind {
            coursecraft_course::ObjectKind::Audio { src, captions, .. }
            | coursecraft_course::ObjectKind::Video { src, captions, .. } => {
                (src.clone(), captions.clone())
            }
            _ => return false,
        };
        let Some(size) = media_size(&self.media, &src) else {
            return false;
        };
        if size > MAX_AUDIO_UPLOAD {
            return false;
        }
        self.ui.captions = CaptionsState {
            open: true,
            slide: slide_id.to_string(),
            object: object_id.to_string(),
            file_name: src,
            size,
            had_captions: captions.is_some(),
            ..CaptionsState::default()
        };
        true
    }

    /// Open the narration window with an empty field.
    pub fn open_speech_dialog(&mut self) {
        if self.ui.master_view {
            self.set_status(crate::tl!("Not available in slide masters"));
            return;
        }
        self.ui.speech = SpeechState {
            open: true,
            slide: self.selection.slide.clone(),
            ..SpeechState::default()
        };
    }

    /// Whether a window that records, makes, edits or transcribes sound is open.
    pub(crate) fn audio_window_open(&self) -> bool {
        let ui = &self.ui;
        ui.speech.open
            || ui.record_narration.open
            || ui.narration_again.open
            || ui.audio_editor.open
            || ui.captions_editor.open
            || ui.captions.open
            || ui.sync_narration.open
            || self.transcription.transcribe_dialog.is_some()
    }

    /// One audio window at a time: the command that opens another waits for this one.
    pub(crate) fn audio_window_free(&self) -> Result<(), &'static str> {
        if self.audio_window_open() {
            Err(AUDIO_WINDOW_OPEN)
        } else {
            Ok(())
        }
    }

    /// Open the narration window filled with a slide's notes.
    pub fn open_narration_from_notes(&mut self, slide_id: &str) {
        if self.ui.master_view {
            self.set_status(crate::tl!("Not available in slide masters"));
            return;
        }
        // The notes may still be in their field, half typed.
        self.flush_panel_edits();
        let Some(slide) = self.session.course.slide(slide_id) else {
            return;
        };
        self.ui.speech = SpeechState {
            open: true,
            slide: slide_id.to_string(),
            text: slide.notes.clone(),
            ..SpeechState::default()
        };
    }

    /// Hand a finished captions or speech request to its window.
    pub fn set_audio_result(&mut self, purpose: AiPurpose, result: Result<AiReply, String>) {
        match purpose {
            AiPurpose::Captions { object, slide } => {
                set_captions_result(self, &object, &slide, result);
            }
            AiPurpose::Speech { slide } if crate::narration_again::is_running(self, &slide) => {
                crate::narration_again::take_result(self, result);
            }
            AiPurpose::Speech { slide } => set_speech_result(self, &slide, result),
            _ => {}
        }
    }

    /// Forget an in-flight audio request after Cancel.
    pub fn set_audio_cancelled(&mut self, purpose: AiPurpose) {
        match purpose {
            AiPurpose::Captions { object, slide } => {
                let state = &mut self.ui.captions;
                if state.open && state.object == object && state.slide == slide {
                    state.phase = AudioPhase::Idle;
                    state.error = None;
                }
            }
            AiPurpose::Speech { slide } if crate::narration_again::is_running(self, &slide) => {
                crate::narration_again::cancel(self);
            }
            AiPurpose::Speech { slide } => {
                let state = &mut self.ui.speech;
                if state.open && state.slide == slide {
                    state.phase = AudioPhase::Idle;
                    state.error = None;
                }
            }
            _ => {}
        }
    }

    /// Save a generated VTT in the media store and point the object at it, in
    /// one undo step. Returns the media key.
    pub fn set_generated_captions(
        &mut self,
        slide_id: &str,
        object_id: &str,
        file_name_hint: &str,
        vtt: &str,
    ) -> Option<String> {
        let name = crate::sanitize_media_src(file_name_hint, &self.media);
        self.media.push(name.clone(), Arc::from(vtt.as_bytes()));
        let result = self.run(
            "object.set_captions",
            serde_json::json!({
                "slide": slide_id,
                "object": object_id,
                "captions": name,
            }),
        );
        if result.is_none() {
            self.media.retain(|(key, _)| key != &name);
            return None;
        }
        Some(name)
    }

    /// Save an MP3 in the media store and add it to a slide as an autoplaying
    /// audio object in the bottom-right corner, in one undo step. Returns the
    /// new object id.
    pub fn add_narration_audio(&mut self, slide_id: &str, mp3: &[u8]) -> Option<String> {
        self.add_narration_audio_with_extension(slide_id, mp3, "mp3")
    }

    /// Save an audio file in the media store and add it to a slide as an
    /// autoplaying audio object in the bottom-right corner, in one undo step.
    /// Returns the new object id.
    ///
    /// Narration from text keeps its `narration.mp3` key; a recorded take uses
    /// `narration-N.<extension>` so each take is a file of its own.
    pub fn add_narration_audio_with_extension(
        &mut self,
        slide_id: &str,
        audio: &[u8],
        extension: &str,
    ) -> Option<String> {
        self.add_audio_made_with(slide_id, audio, extension, None)
    }

    /// [`Self::add_narration_audio_with_extension`], with what the audio was made from.
    fn add_audio_made_with(
        &mut self,
        slide_id: &str,
        audio: &[u8],
        extension: &str,
        made_with: Option<coursecraft_course::Narration>,
    ) -> Option<String> {
        let _ = self.session.course.slide(slide_id)?;
        let name = narration_file_name(extension, &self.media);
        self.media.push(name.clone(), Arc::from(audio));
        let slide_size = self.session.course.slide_size;
        let width = 48.0_f32;
        let height = 48.0_f32;
        let margin = 16.0_f32;
        let x = (slide_size.w as f32 - width - margin).max(0.0);
        let y = (slide_size.h as f32 - height - margin).max(0.0);
        let mut add = serde_json::json!({
            "slide": slide_id,
            "kind": {
                "type": "audio",
                "src": name,
                "autoplay": true,
            },
            "frame": { "x": x, "y": y, "w": width, "h": height },
            "name": "Narration",
        });
        if let Some(made_with) = made_with
            && let Some(kind) = add
                .pointer_mut("/kind")
                .and_then(serde_json::Value::as_object_mut)
        {
            kind.insert("narration".into(), serde_json::json!(made_with));
        }
        // A slide shorter than the narration grows to fit it.
        let fit = self.media_fit_step(
            slide_id,
            None,
            coursecraft_playback::MediaKind::Audio,
            &name,
        );
        let mut steps = vec![("object.add".to_owned(), add)];
        if let Some((step, _)) = &fit {
            steps.push(step.clone());
        }
        let Some(results) = self.run_batch(&steps) else {
            self.media.retain(|(key, _)| key != &name);
            return None;
        };
        if let Some((_, duration_ms)) = fit {
            self.note_slide_fitted(coursecraft_playback::MediaKind::Audio, duration_ms);
        }
        results
            .first()
            .and_then(|value| value.get("id"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
    }
}

/// Media key for a new narration file. Speech keeps `narration.mp3`; recorded
/// takes are numbered from `narration-1.<extension>`.
pub(crate) fn narration_file_name(extension: &str, existing: &[(String, Arc<[u8]>)]) -> String {
    if extension == "mp3" {
        return crate::sanitize_media_src("narration.mp3", existing);
    }
    let clean_extension: String = extension
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    let extension = if clean_extension.is_empty() {
        "wav"
    } else {
        clean_extension.as_str()
    };
    let mut counter = 1_u32;
    loop {
        let candidate = format!("narration-{counter}.{extension}");
        if !existing.iter().any(|(src, _)| src == &candidate) {
            return candidate;
        }
        counter = counter.saturating_add(1);
    }
}

fn set_captions_result(
    editor: &mut Editor,
    object: &str,
    slide: &str,
    result: Result<AiReply, String>,
) {
    let course_epoch = editor.course_epoch;
    let state = &mut editor.ui.captions;
    if !state.open
        || state.object != object
        || state.slide != slide
        || !state.is_running()
        || state.course_epoch != course_epoch
    {
        return;
    }
    state.phase = AudioPhase::Idle;
    match result {
        Ok(AiReply::Captions(vtt)) => match parse_webvtt(vtt.as_bytes()) {
            Ok(cues) if !cues.is_empty() => {
                state.cue_count = cues.len();
                state.preview = cues.iter().take(3).map(|cue| cue.text.clone()).collect();
                state.vtt = Some(vtt);
                state.error = None;
                state.phase = AudioPhase::Ready;
            }
            _ => {
                state.vtt = None;
                state.error = Some("The server didn't return timed captions.".to_string());
            }
        },
        Ok(_) => {
            state.error = Some("The endpoint returned the wrong kind of answer.".to_string());
        }
        Err(message) => state.error = Some(message),
    }
}

fn set_speech_result(editor: &mut Editor, slide: &str, result: Result<AiReply, String>) {
    let course_epoch = editor.course_epoch;
    let state = &mut editor.ui.speech;
    if !state.open
        || state.slide != slide
        || !state.is_running()
        || state.course_epoch != course_epoch
    {
        return;
    }
    state.phase = AudioPhase::Idle;
    match result {
        Ok(AiReply::TimedSpeech {
            audio,
            transcript_json,
        }) if !audio.is_empty()
            && coursecraft_course::parse_transcript(&transcript_json).is_ok() =>
        {
            state.mp3 = Some(audio);
            state.transcript_json = Some(transcript_json);
            state.error = None;
            state.phase = AudioPhase::Ready;
        }
        Ok(AiReply::Speech(bytes)) if !bytes.is_empty() => {
            state.mp3 = Some(bytes);
            state.transcript_json = None;
            state.error = None;
            state.phase = AudioPhase::Ready;
        }
        Ok(_) => {
            state.mp3 = None;
            state.transcript_json = None;
            state.preview_chunks.clear();
            state.error = Some("The server didn't return audio.".to_string());
        }
        Err(message) => {
            state.mp3 = None;
            state.transcript_json = None;
            state.preview_chunks.clear();
            state.error = Some(message);
        }
    }
}

/// What the footer of the narration dialog offers.
enum SpeechFooter {
    /// The voice source is not set up yet.
    Close,
    /// Generate: whether it can run, and why not.
    Generate(bool, String),
    /// The audio is ready.
    Add,
}

/// Draw the Captions from Audio window when it is open.
pub fn show_captions_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.captions.open {
        return;
    }

    let config = editor.ui.ai.config.clone();
    let model = config.speech_to_text_model.clone();
    let problem = feature_problem(&config, &model, "Speech-to-text");
    let agent_source = editor.ui.ai.source.is_agent();
    let ready = !agent_source && problem.is_none();

    let mut open = true;
    let mut close_clicked = false;
    let mut generate = false;
    let mut cancel = false;
    let mut use_captions = false;
    let mut open_settings = false;

    let replace = editor.ui.captions.had_captions;

    Dialog::new(
        crate::tl!("Generate captions"),
        Id::unique(("generate_captions_dialog", 0_u64)),
    )
    .width(crate::dialog::DIALOG_MEDIUM)
        .open(&mut open)
        .close_on_escape(!editor.ui.captions.is_running())
        .show_with_footer(ctx, |dialog| {
            let p = palette(ctx);
            dialog.body(|ui| {
                ui.label(
                    RichText::new(crate::tl!(
                        "CourseCraft sends the file as it is and turns the answer into WebVTT captions. Nothing changes until you use them."
                    ))
                    .size(SIZE_SMALL)
                    .color(p.text_secondary),
                );
                ui.add_space(6.0);
                if agent_source {
                    ui.label(
                        RichText::new(crate::tl!("Captions need an API endpoint"))
                            .color(p.text_secondary),
                    );
                    ui.add_space(8.0);
                    if crate::primary_button(ui, crate::tl!("Open AI settings")).clicked() {
                        open_settings = true;
                    }
                    return;
                }
                ui.label(
                    RichText::new(consent_line(editor))
                        .size(SIZE_BODY)
                        .color(p.text_secondary),
                );
                ui.add_space(6.0);

                if !ready {
                    ui.label(RichText::new(problem.unwrap_or_default()).color(p.danger));
                    ui.add_space(8.0);
                    if crate::primary_button(ui, crate::tl!("Open AI settings")).clicked() {
                        open_settings = true;
                    }
                    return;
                }

                match editor.ui.captions.phase {
                    AudioPhase::Running => {
                        ui.horizontal(|ui| {
                            crate::widgets::spinner(ui);
                            ui.label(crate::tl!("Transcribing…"));
                            if ui.button(crate::tl!("Cancel")).clicked() {
                                cancel = true;
                            }
                        });
                    }
                    AudioPhase::Ready => {
                        let count = editor.ui.captions.cue_count;
                        ui.label(
                            RichText::new(crate::i18n::trn_count(
                                count,
                                "Found {n} cue.",
                                "Found {n} cues.",
                            ))
                            .strong(),
                        );
                        let preview = preview_text(&editor.ui.captions.preview);
                        let mut shown = preview;
                        crate::widgets::text_field(ui, TextEdit::multiline(&mut shown)
                                .id_salt("captions_preview")
                                .desired_rows(4)
                                .interactive(false),
                        );
                    }
                    AudioPhase::Idle => {}
                }

                if let Some(error) = &editor.ui.captions.error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(error).color(p.danger));
                }
            });

            let phase = editor.ui.captions.phase;
            let actions = Actions::new().cancel(crate::tl!("Close"));
            let actions = if !ready {
                Actions::close()
            } else if phase == AudioPhase::Ready {
                actions.primary(if replace {
                    crate::tl!("Replace captions")
                } else {
                    crate::tl!("Use these captions")
                })
            } else {
                actions.primary_enabled(
                    crate::tl!("Generate"),
                    phase == AudioPhase::Idle,
                    crate::tl!("Wait for the transcription to finish"),
                )
            };
            match dialog.actions(actions) {
                Some(Action::Primary) if ready && phase == AudioPhase::Ready => use_captions = true,
                Some(Action::Primary) if ready => generate = true,
                Some(_) => close_clicked = true,
                None => {}
            }

            // Dialog::open handles Escape (popup-first, disabled while running) and sets `open = false`.
        });

    if !open {
        close_clicked = true;
    }
    if open_settings {
        if editor.ui.captions.is_running() {
            requests.push(EditorRequest::CancelAi(AiPurpose::Captions {
                object: editor.ui.captions.object.clone(),
                slide: editor.ui.captions.slide.clone(),
            }));
        }
        editor.ui.captions = CaptionsState::default();
        editor.open_ai_settings();
        return;
    }
    if cancel {
        let purpose = AiPurpose::Captions {
            object: editor.ui.captions.object.clone(),
            slide: editor.ui.captions.slide.clone(),
        };
        editor.ui.captions.phase = AudioPhase::Idle;
        requests.push(EditorRequest::CancelAi(purpose));
        return;
    }
    if generate {
        start_captions(editor, requests);
        return;
    }
    if use_captions {
        apply_captions(editor);
        return;
    }
    if close_clicked {
        if editor.ui.captions.is_running() {
            requests.push(EditorRequest::CancelAi(AiPurpose::Captions {
                object: editor.ui.captions.object.clone(),
                slide: editor.ui.captions.slide.clone(),
            }));
        }
        editor.ui.captions = CaptionsState::default();
    }
}

fn start_captions(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    let course_epoch = editor.course_epoch;
    let config = editor.ui.ai.config.clone();
    let state = &mut editor.ui.captions;
    state.phase = AudioPhase::Idle;
    state.error = None;
    state.vtt = None;
    let Some(bytes) = media_bytes(&editor.media, &state.file_name) else {
        state.error = Some(crate::tl!("The file is missing.").to_string());
        return;
    };
    let model = config.speech_to_text_model.trim().to_string();
    if let Err(message) = check_audio_config(&config, &model) {
        state.error = Some(message.to_string());
        return;
    }
    let purpose = AiPurpose::Captions {
        object: state.object.clone(),
        slide: state.slide.clone(),
    };
    let file_name = state.file_name.clone();
    state.course_epoch = course_epoch;
    state.phase = AudioPhase::Running;
    requests.push(EditorRequest::AiTranscribe {
        purpose,
        model,
        file_name,
        bytes: bytes.to_vec(),
    });
}

fn apply_captions(editor: &mut Editor) {
    let state = editor.ui.captions.clone();
    let Some(vtt) = state.vtt.clone() else {
        return;
    };
    let file_name = captions_name(&state.file_name);
    let Some(saved) = editor.set_generated_captions(&state.slide, &state.object, &file_name, &vtt)
    else {
        editor.ui.captions.error =
            Some(crate::tl!("Couldn't save the captions. Nothing was changed.").to_string());
        return;
    };
    editor.set_status(crate::i18n::translate_with(
        "Saved captions as “{saved}”.",
        &[("saved", &crate::i18n::ltr(&saved))],
    ));
    editor.ui.captions = CaptionsState::default();
}

/// Draw the Narration from Text window when it is open.
pub fn show_speech_window(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.ui.speech.open {
        return;
    }

    let config = editor.ui.ai.config.clone();
    let model = config.text_to_speech_model.clone();
    let problem = feature_problem(&config, &model, "Text-to-speech");
    let agent_source = editor.ui.ai.source.is_agent();
    let ready = !agent_source && problem.is_none();

    let mut open = true;
    let mut close_clicked = false;
    let mut play = false;
    let mut stop_playback = false;
    let mut stop_preview = false;
    let mut generate = false;
    let mut cancel = false;
    let mut add_to_slide = false;
    let mut open_settings = false;
    let mut source_changed = false;
    let mut key_committed = false;
    let mut refresh_voices = false;
    let mut paste_committed = false;
    let mut model_selected: Option<String> = None;
    let mut voice_selected: Option<(String, String)> = None;
    let mut system_voice_selected: Option<String> = None;
    let mut refresh_system_voices = false;
    let mut kokoro_actions = crate::kokoro_voice::KokoroActions::default();
    let replaces = editor.ui.speech.object.is_some();
    let source = editor.ui.speech_source;

    if let Some(player) = editor.ui.speech.player.as_mut()
        && player
            .take_ended()
            .iter()
            .any(|object| object == PREVIEW_OBJECT)
    {
        editor.ui.speech.playing = false;
    }
    advance_speech_preview(editor);

    Dialog::new(
        crate::tl!("Narration from text"),
        Id::unique(("narration_from_text_dialog", 0_u64)),
    )
    .width(crate::dialog::DIALOG_MEDIUM)
    .open(&mut open)
    .close_on_escape(!editor.ui.speech.is_running())
    .show_with_footer(ctx, |dialog| {
        let p = palette(ctx);
        let mut footer = SpeechFooter::Close;
        dialog.body(|ui| {
            crate::narration_again::show_what_is_lost(ui, editor);
            let form = Form::new(ui, &[crate::tl!("Voice source")]);
            form.row(ui, crate::tl!("Voice source"), |ui, _| {
                    for option in system_voice::offered_sources(cfg!(target_arch = "wasm32")) {
                        let selected = editor.ui.speech_source == option;
                        if ui
                            .selectable_label(selected, crate::tl!(option.label()))
                            .clicked()
                            && !selected
                        {
                            editor.ui.speech_source = option;
                            source_changed = true;
                        }
                    }
                });
                ui.label(
                    RichText::new(system_voice::commercial_use_line(
                        source,
                        VoicePlatform::current(),
                    ))
                    .size(SIZE_SMALL)
                    .color(p.text_tertiary),
                );
                ui.add_space(6.0);

                if source == SpeechSource::AiProvider {
                    if agent_source {
                        ui.label(
                            RichText::new(crate::tl!(
                                "Narration needs an API endpoint or ElevenLabs"
                            ))
                            .color(p.text_secondary),
                        );
                        ui.add_space(8.0);
                        if crate::primary_button(ui, crate::tl!("Open AI settings")).clicked() {
                            open_settings = true;
                        }
                        return;
                    }
                    if !ready {
                        ui.label(
                            RichText::new(problem.clone().unwrap_or_default()).color(p.danger),
                        );
                        ui.add_space(8.0);
                        if crate::primary_button(ui, crate::tl!("Open AI settings")).clicked() {
                            open_settings = true;
                        }
                        return;
                    }
                } else if source == SpeechSource::Kokoro {
                    if !crate::kokoro_voice::show_settings(ui, editor, &mut kokoro_actions) {
                        return;
                    }
                } else if source == SpeechSource::ThisComputer {
                    system_voice::show_settings(
                        ui,
                        editor,
                        &mut system_voice_selected,
                        &mut refresh_system_voices,
                    );
                } else {
                    show_elevenlabs_settings(
                        ui,
                        editor,
                        &mut key_committed,
                        &mut refresh_voices,
                        &mut paste_committed,
                        &mut model_selected,
                        &mut voice_selected,
                    );
                }

                let characters = editor.ui.speech.text.chars().count();
                let limit = match source {
                    SpeechSource::ElevenLabs => editor.ui.elevenlabs.max_chars(),
                    SpeechSource::AiProvider
                    | SpeechSource::ThisComputer
                    | SpeechSource::Kokoro => MAX_SPEECH_CHARS,
                };
                crate::widgets::text_field(ui, TextEdit::multiline(&mut editor.ui.speech.text)
                        .id_salt("narration_text")
                        .desired_rows(6)
                        .hint_text(crate::tl!("Type the words to speak")));
                let count_color = if characters > limit {
                    p.danger
                } else {
                    p.text_secondary
                };
                ui.label(
                    RichText::new(crate::i18n::translate_with(
                        "{characters} of {limit} characters",
                        &[
                            ("characters", &crate::i18n::format_integer(characters)),
                            ("limit", &crate::i18n::format_integer(limit)),
                        ],
                    ))
                    .size(SIZE_SMALL)
                    .color(count_color),
                );
                if has_variable_reference(&editor.ui.speech.text) {
                    ui.label(
                        RichText::new(crate::tl!(
                            "%name% references are read aloud literally, because speech is made once."
                        ))
                        .size(SIZE_SMALL)
                        .color(p.warning),
                    );
                }
                ui.add_space(6.0);
                let consent = match source {
                    SpeechSource::ElevenLabs => Some(crate::i18n::translate_with(
                        "This sends {characters} characters to ElevenLabs, which uses your account's credits.",
                        &[("characters", &crate::i18n::format_integer(characters))],
                    )),
                    SpeechSource::AiProvider => Some(speech_consent_line(editor, characters)),
                    // Nothing leaves this computer.
                    SpeechSource::ThisComputer | SpeechSource::Kokoro => None,
                };
                if let Some(consent) = consent {
                    ui.label(
                        RichText::new(consent)
                            .size(SIZE_BODY)
                            .color(p.text_secondary),
                    );
                    ui.label(
                        RichText::new(crate::tl!(
                            "Tell your learners this voice is AI-generated, if your provider's terms require it."
                        ))
                        .size(SIZE_SMALL)
                        .color(p.text_tertiary),
                    );
                }
                ui.add_space(8.0);

                let elevenlabs_problem = match source {
                    SpeechSource::ElevenLabs => elevenlabs_generate_problem(editor, characters),
                    SpeechSource::ThisComputer => {
                        system_voice::generate_problem(editor, characters)
                    }
                    SpeechSource::Kokoro => {
                        crate::kokoro_voice::generate_problem(editor, characters)
                    }
                    SpeechSource::AiProvider => None,
                };
                let can_generate = match source {
                    SpeechSource::ElevenLabs
                    | SpeechSource::ThisComputer
                    | SpeechSource::Kokoro => elevenlabs_problem.is_none(),
                    SpeechSource::AiProvider => {
                        !editor.ui.speech.text.trim().is_empty() && characters <= MAX_SPEECH_CHARS
                    }
                };
                let disabled_reason = if source != SpeechSource::AiProvider {
                    elevenlabs_problem.as_deref().unwrap_or("")
                } else if editor.ui.speech.text.trim().is_empty() {
                    crate::tl!("Type the words to speak first")
                } else {
                    crate::tl!("Shorten the text to fit the character limit")
                };

                footer = match editor.ui.speech.phase {
                    AudioPhase::Ready => SpeechFooter::Add,
                    AudioPhase::Idle => {
                        SpeechFooter::Generate(can_generate, disabled_reason.to_owned())
                    }
                    AudioPhase::Running => SpeechFooter::Generate(
                        false,
                        crate::tl!("Wait for the narration to finish").to_owned(),
                    ),
                };
                match editor.ui.speech.phase {
                    AudioPhase::Running => {
                        ui.horizontal(|ui| {
                            crate::widgets::spinner(ui);
                            ui.label(crate::kokoro_voice::running_label(editor, source));
                            if editor.ui.speech.playing
                                && ui.button(crate::tl!("Stop preview")).clicked()
                            {
                                stop_preview = true;
                            }
                            if ui.button(crate::tl!("Cancel")).clicked() {
                                cancel = true;
                            }
                        });
                    }
                    AudioPhase::Ready => {
                        let size = editor.ui.speech.mp3.as_ref().map_or(0, |bytes| bytes.len());
                        ui.label(
                            RichText::new(crate::i18n::translate_with(
                                "Audio is ready ({size} KB).",
                                &[(
                                    "size",
                                    &crate::i18n::ltr(&format!("{:.1}", size as f64 / 1024.0)),
                                )],
                            ))
                            .strong(),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if editor.ui.speech.playing {
                                if ui.button(crate::tl!("Stop playback")).clicked() {
                                    stop_playback = true;
                                }
                            } else if ui.button(crate::tl!("Play")).clicked() {
                                play = true;
                            }
                            if ui
                                .add_enabled(can_generate, Button::new(crate::tl!("Regenerate")))
                                .on_disabled_hover_text(disabled_reason)
                                .clicked()
                            {
                                generate = true;
                            }
                        });
                    }
                    AudioPhase::Idle => {
                        if let Some(reason) = elevenlabs_problem {
                            ui.label(
                                RichText::new(reason)
                                    .size(SIZE_SMALL)
                                    .color(p.text_secondary),
                            );
                        }
                    }
                }

                if let Some(error) = &editor.ui.speech.error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(crate::tl!(error.as_str())).color(p.danger));
                }
            });

            let actions = match &footer {
                SpeechFooter::Close => Actions::close(),
                SpeechFooter::Generate(enabled, reason) => Actions::new()
                    .cancel(crate::tl!("Close"))
                    .primary_enabled(crate::tl!("Generate"), *enabled, reason),
                SpeechFooter::Add => Actions::new()
                    .cancel(crate::tl!("Close"))
                    .primary(if replaces {
                        crate::tl!("Replace narration")
                    } else {
                        crate::tl!("Add to slide")
                    }),
            };
            match (dialog.actions(actions), &footer) {
                (Some(Action::Primary), SpeechFooter::Generate(..)) => generate = true,
                (Some(Action::Primary), SpeechFooter::Add) => add_to_slide = true,
                (Some(_), _) => close_clicked = true,
                (None, _) => {}
            }

            // Dialog::open handles Escape (popup-first, disabled while running) and sets `open = false`.
        });

    if !open {
        close_clicked = true;
    }

    if source_changed {
        push_elevenlabs_save(editor, requests);
    }
    if let Some(id) = model_selected {
        editor.ui.elevenlabs.config.model_id = id;
        editor.ui.elevenlabs.saved = editor.ui.elevenlabs.config.clone();
        let config = editor.ui.elevenlabs.config.clone();
        requests.push(EditorRequest::SaveElevenLabs(Some(config)));
    }
    if let Some((id, name)) = voice_selected {
        editor.ui.elevenlabs.config.voice_id = id.clone();
        editor.ui.elevenlabs.config.voice_name = name;
        editor.ui.elevenlabs.pasted_id = id;
        editor.ui.elevenlabs.paste_error = None;
        editor.ui.elevenlabs.paste_warning = None;
        editor.ui.elevenlabs.saved = editor.ui.elevenlabs.config.clone();
        let config = editor.ui.elevenlabs.config.clone();
        requests.push(EditorRequest::SaveElevenLabs(Some(config)));
    }
    if let Some(id) = system_voice_selected {
        editor.ui.system_voices.selected = id.clone();
        requests.push(EditorRequest::SaveSystemVoice(id));
    }
    if source == SpeechSource::Kokoro {
        crate::kokoro_voice::apply_actions(editor, kokoro_actions, requests);
    }
    if source == SpeechSource::ThisComputer {
        let state = &editor.ui.system_voices;
        if refresh_system_voices || (!state.loaded && !state.running) {
            system_voice::request_voices(editor, requests);
        }
    }
    if key_committed {
        push_elevenlabs_save(editor, requests);
        request_elevenlabs_models(editor, requests);
    } else if editor.ui.speech_source == crate::elevenlabs::SpeechSource::ElevenLabs
        && !editor.ui.elevenlabs.config.api_key.trim().is_empty()
        && !editor.ui.elevenlabs.models_loaded
        && !editor.ui.elevenlabs.listing_running
        && !editor.ui.speech.is_running()
    {
        // A key saved in an earlier session: fill the lists once, unprompted.
        // A failed load also sets `models_loaded`, so this never repeats.
        request_elevenlabs_models(editor, requests);
    }
    if refresh_voices {
        if editor.ui.elevenlabs.models_loaded {
            request_elevenlabs_voices(editor, requests);
        } else {
            request_elevenlabs_models(editor, requests);
        }
    }
    if paste_committed {
        let _ = commit_pasted_elevenlabs_voice(editor, requests);
    }
    // A commit already started a call; let the author press Generate again
    // rather than queueing speech behind a list or lookup.
    if key_committed || refresh_voices || paste_committed {
        generate = false;
    }

    if open_settings {
        if editor.ui.speech.is_running() {
            requests.push(EditorRequest::CancelAi(AiPurpose::Speech {
                slide: editor.ui.speech.slide.clone(),
            }));
        }
        close_speech_window(editor);
        editor.open_ai_settings();
        return;
    }
    if cancel {
        stop_speech_playback(editor);
        let purpose = AiPurpose::Speech {
            slide: editor.ui.speech.slide.clone(),
        };
        editor.ui.speech.phase = AudioPhase::Idle;
        requests.push(EditorRequest::CancelAi(purpose));
        return;
    }
    if stop_preview {
        stop_speech_playback(editor);
        return;
    }
    if generate {
        start_speech(editor, requests);
        return;
    }
    if add_to_slide {
        apply_speech(editor);
        return;
    }
    if !open || close_clicked {
        if editor.ui.speech.is_running() {
            requests.push(EditorRequest::CancelAi(AiPurpose::Speech {
                slide: editor.ui.speech.slide.clone(),
            }));
        }
        close_speech_window(editor);
        return;
    }
    if play {
        play_speech(editor);
    }
    if stop_playback {
        stop_speech_playback(editor);
    }
    if editor.ui.speech.open && editor.ui.speech.playing {
        ctx.request_repaint();
    }
}

fn show_elevenlabs_settings(
    ui: &mut egui::Ui,
    editor: &mut Editor,
    key_committed: &mut bool,
    refresh_voices: &mut bool,
    paste_committed: &mut bool,
    model_selected: &mut Option<String>,
    voice_selected: &mut Option<(String, String)>,
) {
    let p = palette(ui.ctx());
    let state = &mut editor.ui.elevenlabs;

    ui.horizontal(|ui| {
        ui.label(crate::tl!("API key"));
        let response = crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut state.config.api_key)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt("elevenlabs_api_key")
                .password(!state.show_key)
                .desired_width(260.0),
        );
        let label = if state.show_key {
            crate::tl!("Hide")
        } else {
            crate::tl!("Show")
        };
        if ui.button(label).clicked() {
            state.show_key = !state.show_key;
        }
        if response.lost_focus() && state.config.api_key != state.saved.api_key {
            *key_committed = true;
        }
    });
    ui.horizontal(|ui| {
        ui.hyperlink_to(
            crate::tl!("Get a key"),
            "https://elevenlabs.io/app/settings/api-keys",
        );
    });
    if let Some(error) = &state.models_error {
        ui.label(RichText::new(error).color(p.warning));
    }

    ui.horizontal(|ui| {
        ui.label(crate::tl!("Model"));
        let selected = state.model_label();
        crate::widgets::styled_combo(ui, "elevenlabs_model", 260.0)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for model in &state.models {
                    let is_selected = model.id == state.model_id();
                    if ui.selectable_label(is_selected, &model.name).clicked() && !is_selected {
                        *model_selected = Some(model.id.clone());
                    }
                }
            });
    });

    let voice_count = state.voices.len();
    if voice_count > 12 {
        ui.horizontal(|ui| {
            ui.label(crate::tl!("Filter"));
            crate::widgets::text_field(
                ui,
                TextEdit::singleline(&mut state.voice_filter)
                    .align(egui::Align2::LEFT_CENTER)
                    .id_salt("elevenlabs_voice_filter")
                    .hint_text(crate::tl!("Filter voices"))
                    .desired_width(220.0),
            );
        });
    }
    let voices: Vec<(String, String, String)> = state
        .sorted_voices()
        .into_iter()
        .map(|voice| (voice.id.clone(), voice.name.clone(), voice.category.clone()))
        .collect();
    ui.horizontal(|ui| {
        ui.label(crate::tl!("Voice"));
        let selected = state.voice_label();
        crate::widgets::styled_combo(ui, "elevenlabs_voice", 260.0)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for (id, name, category) in &voices {
                    let label = if category.is_empty() {
                        name.clone()
                    } else {
                        format!("{name} · {category}")
                    };
                    let is_selected = *id == state.config.voice_id;
                    if ui.selectable_label(is_selected, label).clicked() && !is_selected {
                        *voice_selected = Some((id.clone(), name.clone()));
                    }
                }
            });
        if crate::widgets::icon_button(ui, Icon::ArrowClockwise, crate::tl!("Refresh voices"))
            .clicked()
        {
            *refresh_voices = true;
        }
    });
    if state.voices_loaded && state.voices.is_empty() {
        ui.label(
            RichText::new(crate::tl!("No voices came back. Paste a voice ID instead."))
                .size(SIZE_SMALL)
                .color(p.text_secondary),
        );
    }
    if let Some(error) = &state.voices_error {
        ui.label(RichText::new(error).color(p.danger));
    }

    ui.horizontal(|ui| {
        ui.label(crate::tl!("Or paste a voice ID"));
        let response = crate::widgets::text_field(
            ui,
            TextEdit::singleline(&mut state.pasted_id)
                .align(egui::Align2::LEFT_CENTER)
                .id_salt("elevenlabs_pasted_voice")
                .hint_text(crate::tl!("From your ElevenLabs voice library"))
                .desired_width(300.0),
        );
        if response.lost_focus()
            && !state.pasted_id.trim().is_empty()
            && state.pasted_id.trim() != state.config.voice_id
        {
            *paste_committed = true;
        }
    });
    if let Some(warning) = &state.paste_warning {
        ui.label(RichText::new(warning).color(p.warning));
    }
    if let Some(error) = &state.paste_error {
        ui.label(RichText::new(error).color(p.danger));
    }
    ui.add_space(8.0);
}

fn elevenlabs_generate_problem(editor: &Editor, characters: usize) -> Option<String> {
    let state = &editor.ui.elevenlabs;
    if state.config.api_key.trim().is_empty() {
        return Some("Enter your ElevenLabs API key.".to_string());
    }
    if let Err(error) = coursecraft_ai::check_voice_id(&state.config.voice_id) {
        return Some(error.to_string());
    }
    if editor.ui.speech.text.trim().is_empty() {
        return Some("Type the words to speak.".to_string());
    }
    let limit = state.max_chars();
    if characters > limit {
        return Some(format!(
            "That's too much text for this model ({characters} of {limit} characters)."
        ));
    }
    None
}

fn start_speech(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    stop_speech_playback(editor);
    editor.ui.speech.preview_suppressed = false;
    editor.ui.speech.phase = AudioPhase::Idle;
    editor.ui.speech.error = None;
    editor.ui.speech.mp3 = None;
    editor.ui.speech.transcript_json = None;
    // Whether these are the words of the notes is settled now: the notes can change meanwhile.
    let slide = editor.ui.speech.slide.clone();
    let made_with = crate::narration_again::chosen_narration(editor);
    editor.ui.speech.made_with = Some(crate::narration_again::follows_notes(
        editor, &slide, made_with,
    ));
    match editor.ui.speech_source {
        SpeechSource::ElevenLabs => {
            start_elevenlabs_speech(editor, requests);
            return;
        }
        SpeechSource::ThisComputer => {
            system_voice::start_speech(editor, requests);
            return;
        }
        SpeechSource::Kokoro => {
            crate::kokoro_voice::start_speech(editor, requests);
            return;
        }
        SpeechSource::AiProvider => {}
    }
    let config = editor.ui.ai.config.clone();
    let model = config.text_to_speech_model.trim().to_string();
    if let Err(message) = check_audio_config(&config, &model) {
        editor.ui.speech.error = Some(message.to_string());
        return;
    }
    let text = editor.ui.speech.text.clone();
    let purpose = AiPurpose::Speech {
        slide: editor.ui.speech.slide.clone(),
    };
    let voice = editor.ui.speech.ai_voice.clone();
    let voice = voice.unwrap_or_else(|| config.voice.clone());
    editor.ui.speech.course_epoch = editor.course_epoch;
    editor.ui.speech.phase = AudioPhase::Running;
    requests.push(EditorRequest::AiSpeech {
        purpose,
        model,
        voice,
        text,
    });
}

fn start_elevenlabs_speech(editor: &mut Editor, requests: &mut Vec<EditorRequest>) {
    stop_speech_playback(editor);
    let characters = editor.ui.speech.text.chars().count();
    if let Some(problem) = elevenlabs_generate_problem(editor, characters) {
        editor.ui.speech.error = Some(problem);
        return;
    }
    let text = editor.ui.speech.text.clone();
    let purpose = AiPurpose::Speech {
        slide: editor.ui.speech.slide.clone(),
    };
    editor.ui.speech.course_epoch = editor.course_epoch;
    editor.ui.speech.phase = AudioPhase::Running;
    requests.push(EditorRequest::ElevenLabsSpeech { purpose, text });
}

fn play_speech(editor: &mut Editor) {
    let state = &mut editor.ui.speech;
    let Some(mp3) = state.mp3.clone() else {
        return;
    };
    // The whole file replaces any chunk-by-chunk preview still queued.
    state.preview_chunks.clear();
    play_preview_bytes(editor, mp3);
}

fn play_preview_bytes(editor: &mut Editor, bytes: Vec<u8>) {
    let state = &mut editor.ui.speech;
    let player = state
        .player
        .get_or_insert_with(coursecraft_playback::create_default_backend);
    let preview_name = format!("narration-preview.{}", audio_extension(&bytes));
    player.play(
        PREVIEW_OBJECT,
        &preview_name,
        MediaKind::Audio,
        Arc::from(bytes),
    );
    state.playing = true;
}

/// Start the next queued chunk preview, if one is waiting and nothing
/// is playing. Called once a frame from the speech window, so the first
/// chunk starts playing as soon as it is made and each following chunk
/// starts when the previous one ends.
fn advance_speech_preview(editor: &mut Editor) {
    let state = &mut editor.ui.speech;
    if state.playing
        || state.preview_suppressed
        || !matches!(state.phase, AudioPhase::Running | AudioPhase::Ready)
    {
        return;
    }
    let Some(bytes) = state.preview_chunks.pop_front() else {
        return;
    };
    play_preview_bytes(editor, bytes);
}

fn stop_speech_playback(editor: &mut Editor) {
    let state = &mut editor.ui.speech;
    if let Some(player) = state.player.as_mut() {
        player.stop_all();
    }
    state.playing = false;
    state.preview_chunks.clear();
    state.preview_suppressed = true;
}

fn close_speech_window(editor: &mut Editor) {
    stop_speech_playback(editor);
    editor.ui.speech = SpeechState::default();
}

fn apply_speech(editor: &mut Editor) {
    stop_speech_playback(editor);
    let slide = editor.ui.speech.slide.clone();
    let Some(mp3) = editor.ui.speech.mp3.clone() else {
        return;
    };
    let transcript_json = editor.ui.speech.transcript_json.clone();
    let made_with = editor.ui.speech.made_with.clone();
    if let (Some(object), Some(made_with)) = (editor.ui.speech.object.clone(), made_with.clone()) {
        if crate::narration_again::replace_narration(
            editor,
            &slide,
            &object,
            &mp3,
            transcript_json,
            made_with,
        ) {
            editor.set_status(crate::tl!("The narration was replaced."));
            editor.ui.speech = SpeechState::default();
        } else {
            editor.ui.speech.error =
                Some("Couldn't add the audio. Nothing was changed.".to_string());
        }
        return;
    }
    let extension = audio_extension(&mp3);
    let made_with =
        made_with.map(|made| crate::narration_again::follows_notes(editor, &slide, made));
    let Some(added_id) = editor.add_audio_made_with(&slide, &mp3, extension, made_with) else {
        editor.ui.speech.error = Some("Couldn't add the audio. Nothing was changed.".to_string());
        return;
    };
    // Timed local speech (Kokoro) carries its exact word timings: save the
    // sidecar beside the new audio now, so the Timeline word strip and
    // everything built on it work with no transcription step.
    if let Some(bytes) = transcript_json {
        let src = editor
            .session
            .course
            .slide(&slide)
            .and_then(|slide| slide.object(&added_id))
            .and_then(|(object, _)| match &object.kind {
                coursecraft_course::ObjectKind::Audio { src, .. } => Some(src.clone()),
                _ => None,
            });
        if let Some(src) = src {
            save_speech_words(editor, &src, bytes);
        }
    }
    editor.set_status(crate::tl!("Added the narration to the slide."));
    editor.ui.speech = SpeechState::default();
}

/// Save the word times of made speech beside its file `src`.
pub(crate) fn save_speech_words(editor: &mut Editor, src: &str, bytes: Vec<u8>) {
    let Some(sidecar) = coursecraft_course::transcript_sidecar_src(src) else {
        return;
    };
    if editor.media.contains(&sidecar) {
        editor.media.replace(&sidecar, bytes.into());
    } else {
        editor.media.push(sidecar, bytes.into());
    }
    editor.invalidate_transcript_cache(src);
    editor.mark_media_changed();
}

/// `wav` for a RIFF/WAVE file (the "This computer" source), otherwise `mp3`.
pub(crate) fn audio_extension(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        "wav"
    } else {
        "mp3"
    }
}

fn feature_problem(config: &AiConfig, model: &str, label: &str) -> Option<String> {
    if model.trim().is_empty() {
        return Some(crate::i18n::translate_with(
            "{feature} model isn't set.",
            &[("feature", crate::tl!(label))],
        ));
    }
    check_audio_config(config, model)
        .err()
        .map(|error| crate::tl!(error.to_string().as_str()).to_owned())
}

fn consent_line(editor: &Editor) -> String {
    let state = &editor.ui.captions;
    let size = format!("{:.1} MB", state.size as f64 / (1024.0 * 1024.0));
    let host = endpoint_host(&editor.ui.ai.config);
    let local = endpoint_is_local(&editor.ui.ai.config);
    match host {
        Some(host) if local => format!(
            "This sends {} ({size}) to {host}, on this computer.",
            state.file_name
        ),
        Some(host) => format!("This sends {} ({size}) to {host}.", state.file_name),
        None => format!(
            "This sends {} ({size}) to the AI endpoint.",
            state.file_name
        ),
    }
}

fn speech_consent_line(editor: &Editor, characters: usize) -> String {
    let host = endpoint_host(&editor.ui.ai.config);
    let local = endpoint_is_local(&editor.ui.ai.config);
    match host {
        Some(host) if local => {
            format!("This sends {characters} characters of text to {host}, on this computer.")
        }
        Some(host) => format!("This sends {characters} characters of text to {host}."),
        None => format!("This sends {characters} characters of text to the AI endpoint."),
    }
}

fn preview_text(cues: &[String]) -> String {
    cues.join("\n")
}

/// True when the text contains a `%name%` reference, which speech reads out.
pub(crate) fn has_variable_reference(text: &str) -> bool {
    !coursecraft_course::variable_reference_spans(text).is_empty()
}

fn captions_name(file_name: &str) -> String {
    let stem = std::path::Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.trim().is_empty())
        .unwrap_or("captions");
    format!("{stem}.vtt")
}

fn media_size(media: &[(String, Arc<[u8]>)], src: &str) -> Option<usize> {
    media
        .iter()
        .find(|(name, _)| name == src)
        .map(|(_, bytes)| bytes.len())
}

fn media_bytes<'a>(media: &'a [(String, Arc<[u8]>)], src: &str) -> Option<&'a [u8]> {
    media
        .iter()
        .find(|(name, _)| name == src)
        .map(|(_, bytes)| bytes.as_ref())
}
