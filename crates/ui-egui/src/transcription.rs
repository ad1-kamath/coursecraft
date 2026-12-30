//! Offline transcription model manager and Transcribe dialog (M101 part 2).
//!
//! Wasm-safe view types and UI only: the desktop app owns the model files,
//! the downloads and the inference, and talks to this module through
//! [`EditorRequest`]s and the `set_transcribe_*` setters. This module never
//! depends on the transcription crate or any inference library.

use std::sync::Arc;

use coursecraft_course::{ObjectKind, Transcript};
use egui::RichText;

use crate::dialog::{Action, Actions, Dialog, check_help, check_row, help, section};
use crate::properties::inspector_row;
use crate::{Editor, EditorRequest};

/// Most models the host may hand the editor at once (hostile-input cap).
const MAX_TRANSCRIBE_MODELS: usize = 64;
/// Most transcript-cache entries kept at once.
const MAX_TRANSCRIPT_CACHE: usize = 512;
/// Cap on any host-supplied display string.
const MAX_MODEL_TEXT_CHARS: usize = 512;

/// Where a clip-transcription model stands on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum TranscribeModelInstall {
    /// Not asked yet.
    #[default]
    Unknown,
    /// Not downloaded. `partial` bytes from a stopped download are kept for resume.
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
    /// Downloaded and ready to run.
    Ready,
}

/// One offline transcription model as the host describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscribeModelInfo {
    /// Registry id, e.g. `whisper-small-en`.
    pub id: String,
    /// Name shown to the author.
    pub display_name: String,
    /// Group heading, e.g. `Whisper`, `Parakeet`, `Cohere`, `Word-timing helper`.
    pub family_label: String,
    /// True for the wav2vec2 word-timing helper itself.
    pub is_aligner: bool,
    /// True when word times are sharpened by the helper (Whisper models).
    pub requires_aligner: bool,
    /// True when it transcribes the course's language; false when it knows English only.
    pub several_languages: bool,
    /// Total download size in bytes.
    pub size_bytes: u64,
    /// Licence name shown to the author.
    pub licence: String,
    /// Credit line the licence asks for.
    pub credit: String,
    /// Official model page (Hugging Face), empty when unknown.
    pub model_page_url: String,
    /// One-line speed and accuracy note.
    pub speed_accuracy_note: String,
    /// Whether the model is on this computer.
    pub install: TranscribeModelInstall,
}

/// Where an optional script hint comes from when transcribing a clip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScriptHintSource {
    /// Audio only; the model transcribes whatever it hears.
    #[default]
    None,
    /// Align the slide's text boxes.
    SlideText,
    /// Align the slide's notes.
    SlideNotes,
}

/// A clip transcription running on the desktop host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveTranscribeJob {
    /// The slide that owns the clip.
    pub slide_id: String,
    /// The audio or video object being transcribed.
    pub object_id: String,
    /// The media key of the clip.
    pub media_src: String,
    /// The model running.
    pub model_id: String,
    /// Course generation the job started in; late answers for another course are dropped.
    pub course_epoch: u64,
    /// Chunks finished so far.
    pub done_chunks: usize,
    /// Chunks in all (0 until the host first reports progress).
    pub total_chunks: usize,
}

/// The download confirmation waiting for an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadPromptState {
    /// The model about to be downloaded.
    pub model_id: String,
    /// Whether the word-timing helper comes with it.
    pub include_aligner: bool,
}

/// The Transcribe dialog's choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscribeDialogState {
    /// The slide that owns the clip.
    pub slide_id: String,
    /// The audio or video object to transcribe.
    pub object_id: String,
    /// The media key of the clip.
    pub media_src: String,
    /// The chosen model id (empty until an installed model exists).
    pub model_id: String,
    /// Where the optional alignment script comes from.
    pub script_hint: ScriptHintSource,
}

/// Everything the transcription UI shows. Set by the desktop host.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TranscriptionUiState {
    /// Every model the host knows, grouped by `family_label` in list order.
    pub models: Vec<TranscribeModelInfo>,
    /// Whether the host has been asked to check the models yet.
    pub checked: bool,
    /// The author's default transcription model id.
    pub default_model: String,
    /// The last download or transcription problem, as a plain sentence.
    pub error: Option<String>,
    /// Model id waiting for a Remove confirmation, if any.
    pub confirm_remove: Option<String>,
    /// The download confirmation dialog, while open.
    pub download_dialog: Option<DownloadPromptState>,
    /// The Transcribe dialog, while open.
    pub transcribe_dialog: Option<TranscribeDialogState>,
    /// The clip transcription running now, if any.
    pub active_job: Option<ActiveTranscribeJob>,
    /// A cancelled or replaced clip transcription whose host worker has not
    /// yet reported completion; late results matching it are dropped and new
    /// starts wait until it drains.
    pub(crate) draining_job: Option<ActiveTranscribeJob>,
}

impl TranscriptionUiState {
    /// Reset course-scoped clip dialog and job state while keeping model
    /// preferences and download state.
    pub(crate) fn reset_course_state(&mut self) {
        self.transcribe_dialog = None;
        self.active_job = None;
        self.draining_job = None;
    }
}

/// Megabytes for display, rounded without overflow.
#[must_use]
pub fn megabytes(bytes: u64) -> u64 {
    let whole = bytes / 1_000_000;
    let rem = bytes % 1_000_000;
    if rem >= 500_000 { whole + 1 } else { whole }
}

/// A byte size as the author reads it, e.g. `531 MB`.
#[must_use]
pub fn format_model_size(bytes: u64) -> String {
    craft_i18n::fmt(tl!("{size} MB"), &[("size", &megabytes(bytes).to_string())])
}

fn cap_text(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

fn sanitize_model(mut model: TranscribeModelInfo) -> TranscribeModelInfo {
    model.id = cap_text(model.id.trim(), 128);
    model.display_name = cap_text(model.display_name.trim(), MAX_MODEL_TEXT_CHARS);
    model.family_label = cap_text(model.family_label.trim(), MAX_MODEL_TEXT_CHARS);
    model.licence = cap_text(model.licence.trim(), MAX_MODEL_TEXT_CHARS);
    model.credit = cap_text(model.credit.trim(), MAX_MODEL_TEXT_CHARS);
    model.model_page_url = cap_text(model.model_page_url.trim(), MAX_MODEL_TEXT_CHARS);
    model.speed_accuracy_note = cap_text(model.speed_accuracy_note.trim(), MAX_MODEL_TEXT_CHARS);
    model
}

fn model_display_name(model: &TranscribeModelInfo) -> String {
    if model.is_aligner {
        tl!("Word-timing helper (wav2vec2)").to_owned()
    } else {
        model.display_name.clone()
    }
}

fn localized_model_note(note: &str) -> String {
    note.lines()
        .map(|line| tl!(line).to_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

fn localized_transcribe_error(error: &str) -> String {
    for (prefix, template) in [
        ("Model error: ", "Model error: {detail}"),
        ("Audio error: ", "Audio error: {detail}"),
        ("Transcription failed: ", "Transcription failed: {detail}"),
        ("Not supported: ", "Not supported: {detail}"),
    ] {
        if let Some(detail) = error.strip_prefix(prefix) {
            return crate::i18n::translate_with(template, &[("detail", &craft_i18n::ltr(detail))]);
        }
    }
    tl!(error).to_owned()
}

/// The word-timing helper in the list, if the host listed it.
#[must_use]
pub fn aligner_model(models: &[TranscribeModelInfo]) -> Option<TranscribeModelInfo> {
    models.iter().find(|m| m.is_aligner).cloned()
}

/// Whether the word-timing helper is downloaded and ready.
#[must_use]
pub fn aligner_ready(state: &TranscriptionUiState) -> bool {
    state
        .models
        .iter()
        .any(|m| m.is_aligner && m.install == TranscribeModelInstall::Ready)
}

/// Whether `model` can transcribe right now: installed, not the helper itself,
/// and its required word-timing helper (if any) is also installed.
#[must_use]
pub fn model_runnable(model: &TranscribeModelInfo, helper_ready: bool) -> bool {
    !model.is_aligner
        && model.install == TranscribeModelInstall::Ready
        && (!model.requires_aligner || helper_ready)
}

/// Installed models that can transcribe right now (everything except the
/// helper, excluding models whose required word-timing helper is missing).
#[must_use]
pub fn installed_transcribers(state: &TranscriptionUiState) -> Vec<TranscribeModelInfo> {
    let helper_ready = aligner_ready(state);
    state
        .models
        .iter()
        .filter(|m| model_runnable(m, helper_ready))
        .cloned()
        .collect()
}

fn models_missing_required_helper(state: &TranscriptionUiState) -> Vec<TranscribeModelInfo> {
    if aligner_ready(state) {
        return Vec::new();
    }
    state
        .models
        .iter()
        .filter(|m| {
            !m.is_aligner && m.requires_aligner && m.install == TranscribeModelInstall::Ready
        })
        .cloned()
        .collect()
}

fn revalidate_selection(state: &mut TranscriptionUiState) {
    let installed = installed_transcribers(state);
    if !installed.iter().any(|m| m.id == state.default_model) {
        state.default_model = installed.first().map_or_else(String::new, |m| m.id.clone());
    }
    if let Some(dialog) = &mut state.transcribe_dialog
        && !installed.iter().any(|m| m.id == dialog.model_id)
    {
        dialog.model_id = if installed.iter().any(|m| m.id == state.default_model) {
            state.default_model.clone()
        } else {
            installed.first().map_or_else(String::new, |m| m.id.clone())
        };
    }
}

/// The media `src` of an audio or video object, if it has one.
#[must_use]
pub fn media_src_for_object(editor: &Editor, slide_id: &str, object_id: &str) -> Option<String> {
    let (object, _) = editor.session.course.slide(slide_id)?.object(object_id)?;
    match &object.kind {
        ObjectKind::Audio { src, .. } | ObjectKind::Video { src, .. } if !src.trim().is_empty() => {
            Some(src.clone())
        }
        _ => None,
    }
}

/// The clips of the slide or layer being edited, as `(object id, media src)`.
fn clips_in_view(editor: &Editor) -> Vec<(String, String)> {
    let Some(slide) = editor.session.course.slide(&editor.selection.slide) else {
        return Vec::new();
    };
    let objects = match editor.selection.layer.as_deref() {
        Some(id) => slide.layer(id).map_or(&[][..], |layer| &layer.objects),
        None => &slide.objects,
    };
    objects
        .iter()
        .filter_map(|object| {
            media_src_for_object(editor, &editor.selection.slide, &object.id)
                .map(|src| (object.id.clone(), src))
        })
        .collect()
}

/// The selected clip, or the only one of `clips` when no clip is selected.
fn pick_clip(
    editor: &Editor,
    mut clips: Vec<(String, String)>,
) -> Result<(String, String), &'static str> {
    if let Some(selected) = editor.selection.object.as_ref()
        && let Some(index) = clips.iter().position(|(id, _)| id == selected)
    {
        return Ok(clips.swap_remove(index));
    }
    if clips.len() > 1 {
        return Err("Select an audio or video clip first");
    }
    clips
        .pop()
        .ok_or("Insert an audio or video clip on this slide first")
}

fn has_transcript_file(editor: &Editor, src: &str) -> bool {
    coursecraft_course::transcript_sidecar_src(src).is_some_and(|key| editor.media_contains(&key))
}

/// The clip AI › Transcribe acts on, or why it cannot.
pub(crate) fn ribbon_clip(editor: &Editor) -> Result<(String, String), &'static str> {
    if !editor.transcription_available {
        return Err("Transcription needs the desktop app");
    }
    let clip = pick_clip(editor, clips_in_view(editor))?;
    if editor.media_contains(&clip.1) {
        Ok(clip)
    } else {
        Err("Media file not found in the media library")
    }
}

/// The clip AI › Captions from Transcript acts on, or why it cannot.
pub(crate) fn ribbon_transcribed_clip(editor: &Editor) -> Result<(String, String), &'static str> {
    let clip = pick_clip(editor, clips_in_view(editor))?;
    if has_transcript_file(editor, &clip.1) {
        Ok(clip)
    } else {
        Err("Transcribe the clip first")
    }
}

/// Whether a clip in view has a transcript to sync text to.
pub(crate) fn ribbon_any_transcript(editor: &Editor) -> Result<(), &'static str> {
    if clips_in_view(editor)
        .iter()
        .any(|(_, src)| has_transcript_file(editor, src))
    {
        Ok(())
    } else {
        Err("Transcribe an audio or video clip on this slide first.")
    }
}

/// The script text for a hint source: slide text boxes or the slide's notes.
#[must_use]
pub fn script_hint_text(
    editor: &Editor,
    slide_id: &str,
    source: ScriptHintSource,
) -> Option<String> {
    let slide = editor.session.course.slide(slide_id)?;
    let text = match source {
        ScriptHintSource::None => return None,
        ScriptHintSource::SlideText => {
            let mut parts: Vec<String> = Vec::new();
            let mut collect = |objects: &[coursecraft_course::Object]| {
                for object in objects {
                    if matches!(&object.kind, ObjectKind::Text { .. })
                        && let Some(text) = object.kind.paragraph_animation_text()
                        && !text.trim().is_empty()
                    {
                        parts.push(text.trim().to_owned());
                    }
                }
            };
            collect(&slide.objects);
            for layer in &slide.layers {
                collect(&layer.objects);
            }
            parts.join("\n")
        }
        ScriptHintSource::SlideNotes => slide.notes.trim().to_owned(),
    };
    let text = text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_owned())
    }
}

/// Open the Transcribe dialog for one audio or video clip.
pub fn open_transcribe_dialog(
    editor: &mut Editor,
    slide_id: &str,
    object_id: &str,
    media_src: &str,
) {
    let installed = installed_transcribers(&editor.transcription);
    let model_id = if installed
        .iter()
        .any(|m| m.id == editor.transcription.default_model)
    {
        editor.transcription.default_model.clone()
    } else {
        installed.first().map_or_else(String::new, |m| m.id.clone())
    };
    editor.transcription.transcribe_dialog = Some(TranscribeDialogState {
        slide_id: slide_id.to_owned(),
        object_id: object_id.to_owned(),
        media_src: media_src.to_owned(),
        model_id,
        script_hint: ScriptHintSource::None,
    });
}

impl Editor {
    /// Set whether the host can transcribe offline (false on the web, set true by the desktop app).
    pub fn set_transcription_available(&mut self, available: bool) {
        self.transcription_available = available;
    }

    /// Hand the editor the host's model list (sizes, licences, credits, install state).
    pub fn set_transcribe_models(&mut self, mut models: Vec<TranscribeModelInfo>) {
        models.truncate(MAX_TRANSCRIBE_MODELS);
        let models: Vec<TranscribeModelInfo> = models.into_iter().map(sanitize_model).collect();
        let state = &mut self.transcription;
        state.models = models;
        state.checked = true;
        revalidate_selection(state);
    }

    /// Update one model's download progress bar.
    pub fn set_transcribe_download_progress(&mut self, model_id: &str, done: u64, total: u64) {
        for model in &mut self.transcription.models {
            if model.id == model_id {
                model.install = TranscribeModelInstall::Downloading { done, total };
                break;
            }
        }
        revalidate_selection(&mut self.transcription);
    }

    /// Show (or clear) the last transcription problem.
    pub fn set_transcribe_error(&mut self, error: Option<String>) {
        self.transcription.error =
            error.map(|e| localized_transcribe_error(&cap_text(&e, MAX_MODEL_TEXT_CHARS)));
    }

    /// Remember the default transcription model.
    pub fn set_default_transcribe_model(&mut self, model_id: &str) {
        self.transcription.default_model = cap_text(model_id.trim(), 128);
        if !self.transcription.models.is_empty() {
            revalidate_selection(&mut self.transcription);
        }
    }

    /// Update the running clip transcription's progress (`Part {done} of {total}`).
    pub fn set_transcribe_progress(&mut self, done_chunks: usize, total_chunks: usize) {
        let total_chunks = total_chunks.min(1_000_000);
        let done_chunks = done_chunks.min(1_000_000);
        if let Some(job) = &mut self.transcription.active_job {
            job.total_chunks = total_chunks;
            job.done_chunks = if total_chunks > 0 {
                done_chunks.min(total_chunks)
            } else {
                done_chunks
            };
        }
    }

    /// The word-timed transcript beside `media_src`, parsed and cached.
    ///
    /// Reads `<media_src>.transcript.json` from the media store once per
    /// `media_src` until the cache is invalidated; a missing or invalid
    /// sidecar reads as `None`.
    pub fn transcript_for(&mut self, media_src: &str) -> Option<Arc<Transcript>> {
        if let Some(cached) = self.transcript_cache.get(media_src) {
            return cached.clone();
        }
        let parsed = coursecraft_course::transcript_sidecar_src(media_src)
            .and_then(|key| self.media.get(&key).cloned())
            .and_then(|bytes| coursecraft_course::parse_transcript(&bytes).ok())
            .map(Arc::new);
        if self.transcript_cache.len() >= MAX_TRANSCRIPT_CACHE {
            self.transcript_cache.clear();
        }
        self.transcript_cache
            .insert(media_src.to_owned(), parsed.clone());
        self.transcript_cache_gen = self.transcript_cache_gen.wrapping_add(1);
        parsed
    }

    /// Clear every cached transcript (hits and misses) and bump the generation.
    pub(crate) fn clear_transcript_cache(&mut self) {
        self.transcript_cache.clear();
        self.transcript_cache_gen = self.transcript_cache_gen.wrapping_add(1);
    }

    /// Remove one cached transcript entry (hit or miss) and bump the generation.
    pub(crate) fn invalidate_transcript_cache(&mut self, media_src: &str) {
        self.transcript_cache.remove(media_src);
        self.transcript_cache_gen = self.transcript_cache_gen.wrapping_add(1);
    }

    /// Cancel the active clip transcription and hold its identity while the
    /// host worker drains so late results are ignored and retries stay safe.
    pub(crate) fn cancel_transcribe_clip(&mut self) {
        if let Some(job) = self.transcription.active_job.take() {
            self.transcription.draining_job = Some(job);
            self.request(EditorRequest::CancelTranscribeClip);
        }
    }

    pub(crate) fn cancel_transcribe_clip_into(&mut self, requests: &mut Vec<EditorRequest>) {
        if let Some(job) = self.transcription.active_job.take() {
            self.transcription.draining_job = Some(job);
            requests.push(EditorRequest::CancelTranscribeClip);
        }
    }

    /// Drop any transcript beside `media_src` (the clip file was replaced) and
    /// invalidate any in-flight transcription running on the replaced bytes.
    pub(crate) fn discard_transcript_sidecar(&mut self, media_src: &str) {
        if let Some(sidecar) = coursecraft_course::transcript_sidecar_src(media_src)
            && self.media.contains(&sidecar)
        {
            self.media.retain(|(name, _)| name != &sidecar);
        }
        self.invalidate_transcript_cache(media_src);
        if self
            .transcription
            .active_job
            .as_ref()
            .is_some_and(|job| job.media_src == media_src)
        {
            self.cancel_transcribe_clip();
        }
    }

    /// Take the host's answer for one clip transcription.
    ///
    /// On success the transcript is validated against the sidecar reader's
    /// limits and saved beside its clip as `<media_src>.transcript.json`;
    /// answers from an older course generation, a cancelled/replaced job, an
    /// unmatched clip, or a clip object that no longer exists are dropped
    /// without saving a sidecar.
    pub fn finish_transcribe_clip(
        &mut self,
        slide: &str,
        object: &str,
        media_src: &str,
        course_epoch: u64,
        result: Result<Transcript, String>,
    ) {
        if course_epoch != self.course_epoch() {
            return;
        }
        let matches_key = |job: &ActiveTranscribeJob| {
            job.slide_id == slide
                && job.object_id == object
                && job.media_src == media_src
                && job.course_epoch == course_epoch
        };
        if self
            .transcription
            .draining_job
            .as_ref()
            .is_some_and(matches_key)
        {
            self.transcription.draining_job = None;
            return;
        }
        if !self
            .transcription
            .active_job
            .as_ref()
            .is_some_and(matches_key)
        {
            return;
        }
        self.transcription.active_job = None;
        let clip_exists = self
            .session
            .course
            .slide(slide)
            .and_then(|s| s.object(object))
            .is_some();
        if !clip_exists {
            let dialog_matches =
                self.transcription
                    .transcribe_dialog
                    .as_ref()
                    .is_some_and(|dialog| {
                        dialog.slide_id == slide
                            && dialog.object_id == object
                            && dialog.media_src == media_src
                    });
            if dialog_matches {
                self.transcription.transcribe_dialog = None;
            }
            return;
        }
        match result {
            Ok(transcript) => {
                let Some(sidecar) = coursecraft_course::transcript_sidecar_src(media_src) else {
                    let msg = tl!("That clip cannot hold a transcript.").to_owned();
                    self.transcription.error = Some(msg.clone());
                    self.set_status(msg);
                    return;
                };
                if transcript.words.len() > coursecraft_course::MAX_TRANSCRIPT_WORDS {
                    let msg = tl!(
                        "The transcript has too many words to save. The previous transcript was kept."
                    )
                    .to_owned();
                    self.transcription.error = Some(msg.clone());
                    self.set_status(msg);
                    return;
                }
                let bytes = match coursecraft_course::to_transcript_json(&transcript) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        let msg = match error {
                            coursecraft_course::TranscriptError::TooLarge => tl!("The transcript is too large to save (over 4 MB). The previous transcript was kept.").to_owned(),
                            _ => crate::i18n::translate_with("Could not save the transcript: {detail}", &[("detail", &error.to_string())]),
                        };
                        self.transcription.error = Some(msg.clone());
                        self.set_status(msg);
                        return;
                    }
                };
                let parsed = match coursecraft_course::parse_transcript(&bytes) {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        let msg = error.to_string();
                        self.transcription.error = Some(msg.clone());
                        self.set_status(msg);
                        return;
                    }
                };
                let words = parsed.words.len();
                if self.media.contains(&sidecar) {
                    self.media.replace(&sidecar, bytes.into());
                } else {
                    self.media.push(sidecar, bytes.into());
                }
                self.invalidate_transcript_cache(media_src);
                let dialog_matches =
                    self.transcription
                        .transcribe_dialog
                        .as_ref()
                        .is_some_and(|dialog| {
                            dialog.slide_id == slide
                                && dialog.object_id == object
                                && dialog.media_src == media_src
                        });
                if dialog_matches {
                    self.transcription.transcribe_dialog = None;
                }
                self.transcription.error = None;
                self.mark_media_changed();
                self.set_status(craft_i18n::fmt(
                    tl!("Transcript saved for “{src}” ({words} words)."),
                    &[
                        ("src", &craft_i18n::ltr(media_src)),
                        ("words", &words.to_string()),
                    ],
                ));
            }
            Err(message) => {
                let message = localized_transcribe_error(&cap_text(&message, MAX_MODEL_TEXT_CHARS));
                self.transcription.error = Some(message.clone());
                self.set_status(message);
            }
        }
    }

    /// Open the Transcribe dialog for one clip on the current slide.
    pub fn open_transcribe_dialog(&mut self, slide_id: &str, object_id: &str, media_src: &str) {
        open_transcribe_dialog(self, slide_id, object_id, media_src);
    }
}

fn install_status(model: &TranscribeModelInfo, helper_ready: bool) -> String {
    match model.install {
        TranscribeModelInstall::Unknown => tl!("Not checked yet").to_owned(),
        TranscribeModelInstall::Missing { partial } if partial > 0 => {
            tl!("Partially downloaded").to_owned()
        }
        TranscribeModelInstall::Missing { .. } => tl!("Not downloaded").to_owned(),
        TranscribeModelInstall::Downloading { .. } => tl!("Downloading…").to_owned(),
        TranscribeModelInstall::Ready if model.requires_aligner && !helper_ready => {
            tl!("Installed (word-timing helper required)").to_owned()
        }
        TranscribeModelInstall::Ready => tl!("Installed").to_owned(),
    }
}

/// Preferences › Transcription: every offline model, with its size, licence,
/// credit, model page, speed note and Download / Resume / Cancel / Remove.
pub fn show_transcription_settings(
    editor: &mut Editor,
    ui: &mut egui::Ui,
    requests: &mut Vec<EditorRequest>,
) {
    if !editor.transcription.checked {
        editor.transcription.checked = true;
        requests.push(EditorRequest::TranscribeCheckModels);
    }
    let p = coursecraft_render::palette(ui.ctx());
    section(ui, tl!("Offline transcription models"));
    help(
        ui,
        tl!(
            "Models download once from huggingface.co and run on this computer. No user data is sent."
        ),
    );
    if let Some(error) = editor.transcription.error.clone() {
        ui.colored_label(p.danger, error);
    }
    let mut force_cpu = editor.ui.prefs.force_cpu_speech;
    if check_row(ui, &mut force_cpu, tl!("Use CPU for speech models"))
        .on_hover_text(tl!(
            "Runs the offline speech models on the CPU instead of the graphics processor. Automatic is faster on most Macs."
        ))
        .changed()
    {
        editor.ui.prefs.force_cpu_speech = force_cpu;
        requests.push(EditorRequest::SetForceCpuSpeech(force_cpu));
    }
    check_help(
        ui,
        tl!(
            "Applies to the transcription models below and the Kokoro voice. Takes effect the next time a model is loaded."
        ),
    );

    let helper_ready = aligner_ready(&editor.transcription);
    let models = editor.transcription.models.clone();
    let mut previous_family = String::new();
    for model in &models {
        if model.family_label != previous_family {
            previous_family.clone_from(&model.family_label);
            section(
                ui,
                if model.is_aligner {
                    tl!("Word-timing helper")
                } else {
                    &model.family_label
                },
            );
        }
        ui.scope(|ui| {
        // The lines about one model belong together.
        ui.spacing_mut().item_spacing.y = coursecraft_render::SPACE_SM;
        ui.label(RichText::new(model_display_name(model)).strong());
        ui.label(
            RichText::new(format!(
                "{} · {} · {}",
                install_status(model, helper_ready),
                format_model_size(model.size_bytes),
                model.licence
            ))
            .small()
            .color(p.text_secondary),
        );
        if !model.credit.is_empty() {
            ui.label(
                RichText::new(model.credit.clone())
                    .small()
                    .color(p.text_tertiary),
            );
        }
        if !model.speed_accuracy_note.is_empty() {
            ui.label(
                RichText::new(localized_model_note(&model.speed_accuracy_note))
                    .small()
                    .color(p.text_secondary),
            );
        }
        if !model.model_page_url.is_empty() {
            ui.hyperlink_to(tl!("Model page"), &model.model_page_url);
        }

        let id = model.id.clone();
        match model.install {
            TranscribeModelInstall::Downloading { done, total } => {
                let fraction = if total == 0 {
                    0.0
                } else {
                    (done.min(total) as f32 / total as f32).clamp(0.0, 1.0)
                };
                ui.add(egui::ProgressBar::new(fraction).text(craft_i18n::fmt(
                    tl!("{done} of {total} MB"),
                    &[
                        ("done", &megabytes(done).to_string()),
                        ("total", &megabytes(total).to_string()),
                    ],
                )));
                if ui.button(tl!("Cancel download")).clicked() {
                    requests.push(EditorRequest::TranscribeCancelDownload { model_id: id });
                }
            }
            TranscribeModelInstall::Ready => {
                if !model.is_aligner {
                    if model_runnable(model, helper_ready) {
                        let is_default = editor.transcription.default_model == id;
                        if crate::widgets::radio(ui, is_default, tl!("Default")).clicked()
                            && !is_default
                        {
                            editor.transcription.default_model.clone_from(&id);
                            requests.push(EditorRequest::SetDefaultTranscribeModel(id.clone()));
                        }
                    } else {
                        ui.label(
                            RichText::new(tl!(
                                "Download the word-timing helper (wav2vec2) below to use this model."
                            ))
                            .small()
                            .color(p.text_secondary),
                        );
                    }
                }
                if editor.transcription.confirm_remove.as_deref() == Some(id.as_str()) {
                    ui.label(tl!("Delete the downloaded model files?"));
                    ui.horizontal(|ui| {
                        if ui.button(tl!("Delete")).clicked() {
                            editor.transcription.confirm_remove = None;
                            requests.push(EditorRequest::TranscribeRemoveModel { model_id: id });
                        }
                        if ui.button(tl!("Keep")).clicked() {
                            editor.transcription.confirm_remove = None;
                        }
                    });
                } else if ui.button(tl!("Remove")).clicked() {
                    editor.transcription.confirm_remove = Some(id);
                }
            }
            TranscribeModelInstall::Unknown | TranscribeModelInstall::Missing { .. } => {
                let partial = match model.install {
                    TranscribeModelInstall::Missing { partial } => partial,
                    _ => 0,
                };
                let label = if partial > 0 {
                    tl!("Resume download")
                } else {
                    tl!("Download")
                };
                if ui.button(label).clicked() {
                    editor.transcription.download_dialog = Some(DownloadPromptState {
                        model_id: id,
                        include_aligner: false,
                    });
                }
            }
        }
        });
        ui.add_space(crate::dialog::ROW_GAP);
    }
}

/// The download confirmation: exact licence, credit, model page, speed note,
/// the combined Whisper + helper size, or the optional helper offer.
pub fn show_download_dialog(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    let Some(prompt) = editor.transcription.download_dialog.clone() else {
        return;
    };
    let Some(model) = editor
        .transcription
        .models
        .iter()
        .find(|m| m.id == prompt.model_id)
        .cloned()
    else {
        editor.transcription.download_dialog = None;
        return;
    };
    let aligner = aligner_model(&editor.transcription.models);
    let helper_ready = aligner_ready(&editor.transcription);
    let whisper_needs_helper = model.requires_aligner && !helper_ready && !model.is_aligner;
    let offer_helper =
        !model.is_aligner && !model.requires_aligner && !helper_ready && aligner.is_some();

    let mut working = prompt.clone();
    let mut open = true;
    let mut confirm = false;
    let mut cancel = false;
    let p = coursecraft_render::palette(ctx);
    let title = craft_i18n::fmt(
        tl!("Download {name}"),
        &[("name", &model_display_name(&model))],
    );
    Dialog::new(title, egui::Id::unique(("coursecraft_dialog", "TranscribeDownload")))
        .open(&mut open)
        .width(crate::dialog::DIALOG_MEDIUM)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                ui.label(RichText::new(model_display_name(&model)).strong());
                ui.label(
                    RichText::new(format!(
                        "{} · {}",
                        format_model_size(model.size_bytes),
                        model.licence
                    ))
                    .small()
                    .color(p.text_secondary),
                );
                if !model.credit.is_empty() {
                    ui.label(RichText::new(&model.credit).small().color(p.text_tertiary));
                }
                if !model.speed_accuracy_note.is_empty() {
                    ui.label(RichText::new(localized_model_note(&model.speed_accuracy_note)).small());
                }
                if whisper_needs_helper
                    && let Some(helper) = &aligner
                {
                    let combined = model.size_bytes.saturating_add(helper.size_bytes);
                    ui.add_space(6.0);
                    ui.label(tl!(
                        "The word-timing helper is included, so word times are sharpened automatically."
                    ));
                    ui.label(
                        craft_i18n::fmt(
                            tl!("Combined download: {size} ({model} + word-timing helper)"),
                            &[
                                ("size", &format_model_size(combined)),
                                ("model", &model.display_name),
                            ],
                        )
                        ,
                    );
                } else if offer_helper
                    && let Some(helper) = &aligner
                {
                    let offered = craft_i18n::fmt(
                        tl!(
                            "Also download word-timing helper (about {size}) for Sync to narration with a script"
                        ),
                        &[("size", &format_model_size(helper.size_bytes))],
                    )
                    ;
                    ui.add_space(6.0);
                    crate::widgets::checkbox(ui, &mut working.include_aligner, offered);
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tl!(
                        "Files download once from huggingface.co. No user data is sent."
                    ))
                    .small()
                    .color(p.text_secondary),
                );
                if !model.model_page_url.is_empty() {
                    ui.hyperlink_to(tl!("Model page"), &model.model_page_url);
                }
            });
            match dialog.actions(Actions::cancel_and(tl!("Download"))) {
                Some(Action::Primary) => confirm = true,
                Some(_) => cancel = true,
                None => {}
            }
        });
    if confirm {
        let include_aligner = if model.is_aligner {
            false
        } else if whisper_needs_helper {
            true
        } else {
            working.include_aligner && offer_helper
        };
        editor.transcription.download_dialog = None;
        requests.push(EditorRequest::TranscribeDownloadModel {
            model_id: model.id.clone(),
            include_aligner,
        });
    } else if cancel || !open {
        editor.transcription.download_dialog = None;
    } else {
        editor.transcription.download_dialog = Some(working);
    }
}

/// The Transcribe dialog for one clip: model and script choices, then
/// progress with Cancel while the host is working.
pub fn show_transcribe_dialog(
    editor: &mut Editor,
    ctx: &egui::Context,
    requests: &mut Vec<EditorRequest>,
) {
    let Some(state) = editor.transcription.transcribe_dialog.clone() else {
        return;
    };
    let installed = installed_transcribers(&editor.transcription);
    let missing_helper = models_missing_required_helper(&editor.transcription);
    let helper_ready = aligner_ready(&editor.transcription);
    let matches_this_clip = |job: &ActiveTranscribeJob| {
        job.slide_id == state.slide_id
            && job.object_id == state.object_id
            && job.media_src == state.media_src
    };
    let active_job = editor
        .transcription
        .active_job
        .clone()
        .filter(matches_this_clip);
    let other_job = editor
        .transcription
        .active_job
        .clone()
        .filter(|job| !matches_this_clip(job));
    let draining = editor.transcription.draining_job.is_some();
    let blocked_by_busy = other_job.is_some() || draining;

    let mut working = state.clone();
    if !installed.iter().any(|m| m.id == working.model_id) {
        working.model_id = if installed
            .iter()
            .any(|m| m.id == editor.transcription.default_model)
        {
            editor.transcription.default_model.clone()
        } else {
            installed.first().map_or_else(String::new, |m| m.id.clone())
        };
    }
    let mut open = true;
    let mut close_requested = false;
    let mut start = false;
    let mut cancel_job = false;
    let mut open_prefs = false;
    let p = coursecraft_render::palette(ctx);
    let course_language = {
        let tag = editor.session.course.main_language();
        coursecraft_course::language_own_name(tag).map_or_else(|| tag.to_owned(), str::to_owned)
    };
    let in_progress = active_job.is_some();
    Dialog::new(tl!("Transcribe…"), egui::Id::unique(("coursecraft_dialog", "TranscribeClip")))
        .open(&mut open)
        .width(crate::dialog::DIALOG_MEDIUM)
        .show_with_footer(ctx, |dialog| {
            dialog.body(|ui| {
                if let Some(error) = &editor.transcription.error {
                    ui.colored_label(p.danger, error);
                }
                if let Some(job) = &active_job {
                    let fraction = if job.total_chunks == 0 {
                        0.0
                    } else {
                        (job.done_chunks.min(job.total_chunks) as f32 / job.total_chunks as f32)
                            .clamp(0.0, 1.0)
                    };
                    ui.add(egui::ProgressBar::new(fraction).text(craft_i18n::fmt(
                        tl!("Part {done} of {total}"),
                        &[
                            ("done", &job.done_chunks.to_string()),
                            ("total", &job.total_chunks.to_string()),
                        ],
                    )));
                    ui.label(
                        RichText::new(tl!("Transcribing on this computer…"))
                            .small()
                            .color(p.text_secondary),
                    );
                } else if installed.is_empty() && !helper_ready {
                    if !missing_helper.is_empty() {
                        ui.label(tl!(
                            "Installed Whisper models need the word-timing helper (wav2vec2)."
                        ));
                        ui.label(
                            RichText::new(tl!(
                                "Open Preferences › Transcription and download the word-timing helper to use them again."
                            ))
                            .small()
                            .color(p.text_secondary),
                        );
                    } else {
                        ui.label(tl!("No transcription model is installed yet."));
                        ui.label(
                            RichText::new(tl!(
                                "Download a model once; transcription then runs offline on this computer."
                            ))
                            .small()
                            .color(p.text_secondary),
                        );
                        ui.label(
                            RichText::new(tl!(
                                "Whisper Large v3 Turbo and the Cohere models follow the course's language. The other models understand English only."
                            ))
                            .small()
                            .color(p.text_secondary),
                        );
                    }
                } else {
                    if let Some(other) = &other_job {
                        ui.label(
                            RichText::new(craft_i18n::fmt(
                                tl!("Another clip (“{src}”) is currently being transcribed. Wait for it to finish or cancel it first."),
                                &[("src", &craft_i18n::ltr(&other.media_src))],
                            ))
                            .small()
                            .color(p.text_secondary),
                        );
                        ui.add_space(4.0);
                    } else if draining {
                        ui.label(
                            RichText::new(tl!(
                                "Stopping the previous transcription… Wait for it to finish before starting another."
                            ))
                            .small()
                            .color(p.text_secondary),
                        );
                        ui.add_space(4.0);
                    }
                    crate::dialog::section(ui, tl!("Model"));
                    if installed.is_empty() {
                        ui.label(tl!("The word-timing helper can align a script. Download a transcription model for audio-only transcription."));
                        if ui.button(tl!("Open Preferences › Transcription")).clicked() {
                            open_prefs = true;
                        }
                    }
                    for model in &installed {
                        crate::widgets::radio_value(ui,
                            &mut working.model_id,
                            model.id.clone(),
                            model.display_name.clone(),
                        );
                    }
                    if let Some(model) = installed.iter().find(|m| m.id == working.model_id) {
                        ui.add_space(4.0);
                        let note = if model.several_languages {
                            craft_i18n::fmt(
                                tl!("This model follows the course's language ({language})."),
                                &[("language", &course_language)],
                            )
                        } else {
                            tl!("This model understands English only.").to_owned()
                        };
                        ui.label(RichText::new(note).small().color(p.text_secondary));
                    }
                    if !missing_helper.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(tl!(
                                "Whisper models need the word-timing helper (wav2vec2). Download it in Preferences › Transcription to use them."
                            ))
                            .small()
                            .color(p.text_secondary),
                        );
                    }
                    crate::dialog::section(ui, tl!("Script alignment"));
                    ui.label(
                        RichText::new(tl!("The word-timing helper knows English only."))
                            .small()
                            .color(p.text_secondary),
                    );
                    crate::widgets::radio_value(
                        ui,
                        &mut working.script_hint,
                        ScriptHintSource::None,
                        tl!("Audio only"),
                    );
                    ui.add_enabled_ui(helper_ready, |ui| {
                        crate::widgets::radio_value(ui,
                            &mut working.script_hint,
                            ScriptHintSource::SlideText,
                            tl!("Align to slide text"),
                        );
                        crate::widgets::radio_value(ui,
                            &mut working.script_hint,
                            ScriptHintSource::SlideNotes,
                            tl!("Align to slide notes"),
                        );
                    })
                    .response
                    .on_disabled_hover_text(tl!(
                        "Download the word-timing helper first (Preferences › Transcription)"
                    ));
                }
            });
            let actions = Actions::new().cancel(tl!("Cancel"));
            if in_progress {
                cancel_job = dialog.actions(actions).is_some();
                return;
            }
            let nothing_installed = installed.is_empty() && !helper_ready;
            let actions = if nothing_installed {
                actions.primary(tl!("Open Preferences › Transcription"))
            } else {
                let model_ready = if working.script_hint == ScriptHintSource::None {
                    !installed.is_empty()
                } else {
                    helper_ready
                };
                let reason = if other_job.is_some() {
                    tl!("Wait for the current transcription to finish or cancel it first")
                } else if draining {
                    tl!("Wait for the cancelled transcription to stop first")
                } else {
                    tl!("Download a transcription model first (Preferences › Transcription)")
                };
                actions.primary_enabled(
                    tl!("Transcribe"),
                    !blocked_by_busy && model_ready,
                    reason,
                )
            };
            match dialog.actions(actions) {
                Some(Action::Primary) if nothing_installed => open_prefs = true,
                Some(Action::Primary) => start = true,
                Some(_) => close_requested = true,
                None => {}
            }
        });

    if open_prefs {
        editor.transcription.transcribe_dialog = None;
        editor.open_transcription_preferences();
        return;
    }
    if cancel_job {
        editor.cancel_transcribe_clip_into(requests);
    }
    if !open || close_requested {
        editor.transcription.transcribe_dialog = None;
        return;
    }
    editor.transcription.transcribe_dialog = Some(working.clone());
    if start {
        if editor.transcription.active_job.is_some() || editor.transcription.draining_job.is_some()
        {
            return;
        }
        if working.script_hint == ScriptHintSource::None
            && !installed.iter().any(|m| m.id == working.model_id)
        {
            editor.transcription.error =
                Some(tl!("Choose a transcription model first.").to_owned());
            return;
        }
        let Some(bytes) = editor.media.get(&working.media_src).cloned() else {
            editor.transcription.error =
                Some(tl!("Media file not found in the media library.").to_owned());
            return;
        };
        if working.script_hint != ScriptHintSource::None && !helper_ready {
            editor.transcription.error =
                Some(tl!("Download the word-timing helper first.").to_owned());
            return;
        }
        let script_hint = script_hint_text(editor, &working.slide_id, working.script_hint);
        if working.script_hint != ScriptHintSource::None && script_hint.is_none() {
            editor.transcription.error = Some(tl!("The selected script is empty.").to_owned());
            return;
        }
        editor.transcription.error = None;
        editor.transcription.active_job = Some(ActiveTranscribeJob {
            slide_id: working.slide_id.clone(),
            object_id: working.object_id.clone(),
            media_src: working.media_src.clone(),
            model_id: working.model_id.clone(),
            course_epoch: editor.course_epoch(),
            done_chunks: 0,
            total_chunks: 0,
        });
        requests.push(EditorRequest::TranscribeClip {
            slide: working.slide_id.clone(),
            object: working.object_id.clone(),
            media_src: working.media_src.clone(),
            model_id: working.model_id.clone(),
            script_hint,
            bytes,
        });
    }
}

/// The inspector's Transcript row for an audio or video object: word count
/// and Transcribe…, or progress and Cancel while this clip runs.
#[allow(clippy::too_many_arguments)]
pub fn show_transcript_row(
    ui: &mut egui::Ui,
    word_count: Option<usize>,
    active: Option<(usize, usize)>,
    transcription_available: bool,
    media_present: bool,
    open_requested: &mut bool,
    cancel_requested: &mut bool,
    sync_requested: &mut bool,
    captions_requested: &mut bool,
) {
    inspector_row(ui, "Transcript", |ui| {
        if let Some((done, total)) = active {
            let fraction = if total == 0 {
                0.0
            } else {
                (done.min(total) as f32 / total as f32).clamp(0.0, 1.0)
            };
            let avail = ui.available_width().max(40.0);
            ui.vertical(|ui| {
                ui.add(egui::ProgressBar::new(fraction).desired_width(avail).text(
                    craft_i18n::fmt(
                        tl!("Part {done} of {total}"),
                        &[("done", &done.to_string()), ("total", &total.to_string())],
                    ),
                ));
                if ui.button(tl!("Cancel")).clicked() {
                    *cancel_requested = true;
                }
            });
            return;
        }
        ui.horizontal_wrapped(|ui| {
            match word_count {
                Some(words) => {
                    ui.label(craft_i18n::fmt(
                        tl!("{words} words"),
                        &[("words", &words.to_string())],
                    ));
                }
                None => {
                    ui.label(tl!("None"));
                }
            }
            let enabled = transcription_available && media_present;
            let label = if word_count.is_some() {
                tl!("Re-transcribe…")
            } else {
                tl!("Transcribe…")
            };
            let response = ui.add_enabled(enabled, egui::Button::new(label));
            if response.clicked() {
                *open_requested = true;
            }
            if !transcription_available {
                response.on_disabled_hover_text(tl!("Transcription needs the desktop app"));
            } else if !media_present {
                response.on_disabled_hover_text(tl!("Media file not found in the media library"));
            }
            if word_count.is_some() {
                if ui.button(tl!("Sync…")).clicked() {
                    *sync_requested = true;
                }
                if ui.button(tl!("Captions…")).clicked() {
                    *captions_requested = true;
                }
            }
        });
    });
}
